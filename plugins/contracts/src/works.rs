//! Contracts that wait to be renewed or ended, and what was decided about them.
use crate::app::Cx;
use crate::contracts::{self, Contract, Val};
use crate::db::{all, count, one};
use crate::doc::{Block, Doc};
use crate::rpc::{Fault, Out, Rpc, s, user};
use crate::{alerts, dates, files, filter, rules};
use chrono::NaiveDate;
use rusqlite::Row;
use serde_json::{Value, json};

const TITLE: usize = 120;
const BODY: usize = 12_000;

pub struct Work {
    pub id: i64,
    pub contract: i64,
    /// 0: a rule that was deleted.
    rule: Option<i64>,
    rule_name: String,
    pub kind: String,
    due: String,
    opinion: Value,
    pub state: String,
    way: String,
    by: String,
    title: String,
    body: String,
    old_end: String,
    new_end: String,
    at: i64,
}

const COLS: &str = "SELECT id, contract, rule, rule_name, kind, due, opinion, state, way, by, title, body, old_end, new_end, at FROM works";

fn view(r: &Row<'_>) -> rusqlite::Result<Work> {
    let opinion: String = r.get(6)?;
    Ok(Work {
        id: r.get(0)?,
        contract: r.get(1)?,
        rule: r.get(2)?,
        rule_name: r.get(3)?,
        kind: r.get(4)?,
        due: r.get(5)?,
        opinion: serde_json::from_str(&opinion).unwrap_or_default(),
        state: r.get(7)?,
        way: r.get(8)?,
        by: r.get(9)?,
        title: r.get(10)?,
        body: r.get(11)?,
        old_end: r.get(12)?,
        new_end: r.get(13)?,
        at: r.get(14)?,
    })
}

pub fn get(x: &Cx, id: i64) -> Out<Work> {
    one(x.c, &format!("{COLS} WHERE id = ?1"), [id], view)?.ok_or_else(|| user("error.gone"))
}

fn value<'a>(c: &'a Contract, key: &str) -> &'a str {
    c.vals.get(key).map_or("", |v| v.value.as_str())
}

/// The last day to act: the day for notice when it renews by itself, else the end.
pub fn due_of(c: &Contract) -> Option<NaiveDate> {
    let notice = (value(c, "auto") == "1").then(|| alerts::date_of(c, "notice")).flatten();
    notice.or_else(|| alerts::date_of(c, "ends"))
}

impl Work {
    /// While a renewal waits, its day follows the contract.
    fn due(&self, c: &Contract) -> String {
        if self.state == "wait" && self.kind == "renew" { due_of(c).map(dates::iso).unwrap_or_default() } else { self.due.clone() }
    }

    fn about(&self, x: &Cx, c: &Contract, about: &str) -> String {
        if !about.is_empty() || self.kind != "renew" || self.state != "wait" {
            return about.to_string();
        }
        let Some(due) = due_of(c) else { return x.t("srv3.about.none", &[]) };
        let what = if value(c, "auto") == "1" && alerts::date_of(c, "notice").is_some() { "notice" } else { "end" };
        x.t(&format!("srv3.about.{what}{}", if due < x.today { "_past" } else { "" }), &[])
    }

    fn json(&self, x: &Cx, c: &Contract, rules: &[rules::Rule]) -> Value {
        let rule = self.rule.and_then(|id| rules.iter().find(|r| r.id == id));
        let name = match (self.rule, rule) {
            (_, Some(r)) => r.name.clone(),
            (Some(0), _) => x.t("srv3.rule_gone", &[]),
            _ => self.rule_name.clone(),
        };
        let due = self.due(c);
        let old_end = if self.state == "wait" { value(c, "ends") } else { &self.old_end };
        json!({ "id": self.id, "contract": c.id, "name": c.name, "folder": c.folder, "kind": self.kind, "rule": rule.map(|r| r.id), "rule_name": name,
            "due": due, "dleft": dates::parse(&due).map(|d| dates::left(x.today, d)), "about": self.about(x, c, &rule.map(|r| s(&r.plan, "about")).unwrap_or_default()),
            "state": self.state, "way": self.way, "by": self.by, "at": self.at, "old_end": old_end, "new_end": self.new_end, "title": self.title, "body": self.body })
    }
}

/// The first day of the term that runs now: the day after the end the last renewal replaced.
fn term_starts(x: &Cx, c: &Contract) -> Out<Option<NaiveDate>> {
    let old: Option<String> =
        one(x.c, "SELECT old_end FROM works WHERE contract = ?1 AND state = 'done' AND way = 'renew' AND old_end <> '' ORDER BY at DESC, id DESC LIMIT 1", [c.id], |r| r.get(0))?;
    Ok(old.and_then(|d| dates::add_days(dates::parse(&d)?, 1)).or_else(|| alerts::date_of(c, "starts")))
}

/// The end after one more term, when it can be worked out.
pub fn suggest(x: &Cx, c: &Contract) -> Out<Option<NaiveDate>> {
    let starts = term_starts(x, c)?;
    Ok(starts.zip(alerts::date_of(c, "ends")).and_then(|(starts, ends)| dates::next_end(starts, ends)))
}

/// "One year more", and one sentence about it.
fn words(x: &Cx, old: Option<NaiveDate>, new: Option<NaiveDate>) -> (String, String) {
    let Some(new) = new else { return (x.t("srv3.renew.title", &[]), String::new()) };
    let Some(old) = old else { return (x.t("srv3.renew.title", &[]), x.t("srv3.renew.body_new", &[("new", dates::iso(new))])) };
    let next = |d: NaiveDate| dates::add_days(d, 1).unwrap_or(d);
    let months = (1..=600).find(|k| dates::add_months(old, *k) == Some(new) || dates::add_months(next(old), *k) == Some(next(new)));
    let (unit, n) = match months {
        Some(k) if k % 12 == 0 => ("year", i64::from(k / 12)),
        Some(k) => ("month", i64::from(k)),
        None => ("day", dates::left(old, new)),
    };
    (alerts::counted(x, &format!("srv3.renew.{unit}"), n), x.t("srv3.renew.body", &[("old", dates::iso(old)), ("new", dates::iso(new))]))
}

// ---------- making ----------

pub fn waiting(x: &Cx) -> Out<usize> {
    Ok(count(x.c, "SELECT count(*) FROM works WHERE state = 'wait'", [])? as usize)
}

/// What waits for this contract, a renewal first.
pub fn waiting_of(x: &Cx, contract: i64) -> Out<Option<i64>> {
    Ok(one(x.c, "SELECT id FROM works WHERE contract = ?1 AND state = 'wait' ORDER BY kind <> 'renew', id LIMIT 1", [contract], |r| r.get(0))?)
}

pub fn waiting_renewal(x: &Cx, contract: i64) -> Out<Option<i64>> {
    Ok(one(x.c, "SELECT id FROM works WHERE contract = ?1 AND state = 'wait' AND kind = 'renew'", [contract], |r| r.get(0))?)
}

/// Only one renewal waits for a contract: when there is one, it is the answer.
pub fn make(x: &Cx, contract: i64, kind: &str, rule: Option<(i64, String)>, due: &str) -> Out<i64> {
    if kind == "renew"
        && let Some(id) = waiting_renewal(x, contract)?
    {
        return Ok(id);
    }
    let (rule, name) = rule.unzip();
    x.c.execute("INSERT INTO works (contract, rule, rule_name, kind, due, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", (contract, rule, name.unwrap_or_default(), kind, due, x.now))?;
    Ok(x.c.last_insert_rowid())
}

fn make_by_hand(x: &Cx, contract: i64) -> Rpc {
    let c = contracts::get(x, contract)?;
    if c.state != "ok" {
        return Err(user("srv3.bad.not_confirmed"));
    }
    let id = match waiting_of(x, contract)? {
        Some(id) => id,
        None => make(x, contract, "renew", None, &due_of(&c).map(dates::iso).unwrap_or_default())?,
    };
    Ok(json!({ "id": id }))
}

// ---------- settling ----------

/// What to do about one contract.
pub struct Way<'a> {
    pub way: &'a str,
    pub new_end: Option<NaiveDate>,
    pub title: String,
    pub body: String,
}

/// A record among the files of the contract.
fn record(x: &Cx, contract: i64, way: &str, title: &str, body: &str) -> Out<i64> {
    let lines = body.lines().map(str::trim).filter(|l| !l.is_empty()).map(|l| Block::new("p", l));
    let doc = Doc { b: std::iter::once(Block::new("h1", title)).chain(lines).collect() };
    files::add_doc(x, contract, "renew", title, &x.t(&format!("srv3.label.{way}"), &[]), &doc)
}

pub fn settle_one(x: &Cx, w: &Work, c: &Contract, how: Way, by: &str) -> Out<()> {
    let old = alerts::date_of(c, "ends");
    let (mut title, mut body) = match how.way {
        "renew" => {
            let new = how.new_end.ok_or_else(|| user("error.new_end"))?;
            if old.is_some_and(|old| new <= old) {
                return Err(user("error.new_end"));
            }
            words(x, old, Some(new))
        }
        "end" => (x.t("srv3.end.title", &[]), x.t("srv3.end.body", &[("date", dates::iso(old.unwrap_or(x.today)))])),
        "other" => (x.t("srv3.other.title", &[]), String::new()),
        _ => return Err(user("error.bad_value")),
    };
    if !how.title.is_empty() {
        title = how.title;
    }
    if !how.body.is_empty() {
        body = how.body;
    }
    if title.chars().count() > TITLE || body.chars().count() > BODY {
        return Err(user("error.too_long"));
    }
    let due = w.due(c);
    let ours = |value: String| Val { value, more: json!({}), by: "renew".into(), file: None, quote: String::new(), doubt: false, at: x.now };
    // The person dealt with it, so a made-up contract is theirs now.
    x.c.execute("UPDATE contracts SET ended = ?2, changed = ?3, sample = 0 WHERE id = ?1", (c.id, if how.way == "other" { c.ended } else { how.way == "end" }, x.now))?;
    match how.way {
        "renew" => {
            contracts::put(x, c.id, "ends", &ours(how.new_end.map(dates::iso).unwrap_or_default()))?;
            if notice_lost(c) {
                contracts::put(x, c.id, "notice", &ours(String::new()))?;
            }
        }
        way => contracts::log(x, c.id, by, &x.t(&format!("srv3.log.{way}"), &[]))?,
    }
    record(x, c.id, how.way, &title, &body)?;
    let new_end = if how.way == "renew" { how.new_end.map(dates::iso).unwrap_or_default() } else { String::new() };
    x.c.execute(
        "UPDATE works SET state = 'done', way = ?2, by = ?3, title = ?4, body = ?5, old_end = ?6, new_end = ?7, due = ?8, at = ?9 WHERE id = ?1",
        (w.id, how.way, by, &title, &body, value(c, "ends"), new_end, due, x.now),
    )?;
    Ok(())
}

/// A day for notice that was written as it is cannot be worked out again.
fn notice_lost(c: &Contract) -> bool {
    c.vals.get("notice").is_some_and(|v| !v.value.is_empty() && v.more["n"].is_null())
}

/// All of it or none of it, without giving up what was done before.
pub fn alone(x: &Cx, work: impl FnOnce() -> Out<()>) -> Out<Out<()>> {
    x.c.execute_batch("SAVEPOINT one")?;
    let out = work();
    x.c.execute_batch(if out.is_ok() { "RELEASE one" } else { "ROLLBACK TO one; RELEASE one" })?;
    Ok(out)
}

fn settle(x: &Cx, a: &Value) -> Rpc {
    let (mut n, mut changed, mut already, mut failed) = (0, vec![], vec![], vec![]);
    for item in a["items"].as_array().into_iter().flatten() {
        let id = item["id"].as_i64().unwrap_or(0);
        let w = match get(x, id) {
            Ok(w) => w,
            Err(Fault(_, why)) => {
                failed.push(json!({ "id": id, "name": "", "why": why }));
                continue;
            }
        };
        if w.state == "done" {
            already.push(id);
            continue;
        }
        let c = contracts::get(x, w.contract)?;
        let ends = value(&c, "ends");
        let given = s(item, "new_end");
        let way = s(item, "way");
        if way != "other" && item["was_end"].as_str().is_some_and(|was| was != ends) {
            changed.push(json!({ "id": id, "ends": ends, "new_end": suggest(x, &c)?.map(dates::iso).unwrap_or_default() }));
            continue;
        }
        let out = alone(x, || {
            let new_end = match given.as_str() {
                "" => suggest(x, &c)?,
                day => Some(dates::parse(day).ok_or_else(|| user("error.date_bad"))?),
            };
            settle_one(x, &w, &c, Way { way: &way, new_end, title: s(item, "title"), body: s(item, "body") }, x.by)
        })?;
        match out {
            Ok(()) => n += 1,
            Err(Fault(_, why)) => failed.push(json!({ "id": id, "name": c.name, "why": why })),
        }
    }
    Ok(json!({ "n": n, "changed": changed, "done_already": already, "failed": failed }))
}

/// Writes down by itself that a contract went on for another term, the day after the last day to act. One term a day at most.
pub fn renew_by_rule(x: &Cx, today: NaiveDate, now: i64) -> Out<bool> {
    let auto: Vec<i64> = rules::list(x)?.iter().filter(|r| r.active && r.renews() && r.plan["auto"] == true).map(|r| r.id).collect();
    let mut did = false;
    for w in all(x.c, &format!("{COLS} WHERE state = 'wait' AND kind = 'renew' ORDER BY id"), [], view)? {
        if !w.rule.is_some_and(|id| auto.contains(&id)) {
            continue;
        }
        let c = contracts::get(x, w.contract)?;
        if c.sample || c.ended || value(&c, "auto") != "1" || due_of(&c).is_none_or(|due| due >= today) {
            continue;
        }
        let Some(new_end) = suggest(x, &c)? else { continue };
        if x.c.execute("INSERT OR IGNORE INTO fired (what, at) VALUES (?1, ?2)", (format!("auto{}:{today}", c.id), now))? == 0 {
            continue;
        }
        did = true;
        if let Err(e) = alone(x, || settle_one(x, &w, &c, Way { way: "renew", new_end: Some(new_end), title: String::new(), body: String::new() }, "auto"))? {
            eprintln!("renewal {}: {}", w.id, e.1);
        }
    }
    Ok(did)
}

/// A settled renewal of the made-up contracts.
pub fn settle_sample(x: &Cx, contract: i64, way: &str, old_end: &str, new_end: &str, days_ago: i64) -> Out<()> {
    let (title, body) = match way {
        "end" => (x.t("srv3.end.title", &[]), x.t("srv3.end.body", &[("date", old_end.to_string())])),
        _ => words(x, dates::parse(old_end), dates::parse(new_end)),
    };
    let at = x.now - days_ago * 86_400_000;
    let file = record(x, contract, way, &title, &body)?;
    x.c.execute("UPDATE files SET at = ?2 WHERE id = ?1", (file, at))?;
    x.c.execute(
        "INSERT INTO works (contract, rule_name, kind, due, state, way, by, title, body, old_end, new_end, at) VALUES (?1, ?2, 'renew', ?3, 'done', ?4, 'me', ?5, ?6, ?3, ?7, ?8)",
        (contract, x.t("base.rule", &[]), old_end, way, title, body, new_end, at),
    )?;
    Ok(())
}

// ---------- reading ----------

fn list(x: &Cx, a: &Value) -> Rpc {
    let rules = rules::list(x)?;
    let every = contracts::all(x)?;
    let of = |w: &Work| every.iter().find(|c| c.id == w.contract);
    let mut rows = all(x.c, &format!("{COLS} ORDER BY id DESC"), [], view)?;
    if let Some(folder) = a["folder"].as_i64() {
        rows.retain(|w| of(w).is_some_and(|c| filter::in_folder(x, Some(folder), c)));
    }
    let done = rows.iter().filter(|w| w.state == "done").count();
    let wait = rows.len() - done;
    let tab = if a["tab"] == "done" { "done" } else { "wait" };
    rows.retain(|w| w.state == tab);
    if a["sort"] == "new" || tab == "done" {
        rows.sort_by_key(|w| std::cmp::Reverse((w.at, w.id)));
    } else {
        rows.sort_by_key(|w| {
            let due = of(w).map(|c| w.due(c)).unwrap_or_default();
            (due.is_empty(), due, w.id)
        });
    }
    let rows: Vec<Value> = rows.iter().filter_map(|w| Some(w.json(x, of(w)?, &rules))).collect();
    Ok(json!({ "rows": rows, "wait": wait, "done": done, "next": rules::next(x)? }))
}

fn page(x: &Cx, id: i64) -> Rpc {
    let w = get(x, id)?;
    let c = contracts::get(x, w.contract)?;
    let ends = alerts::date_of(&c, "ends");
    let new = suggest(x, &c)?;
    let (title, body) = words(x, ends, new);
    let mut out = w.json(x, &c, &rules::list(x)?);
    let job: Option<i64> = one(x.c, "SELECT id FROM jobs WHERE ref = ?1 AND state = 'run' AND kind = 'works.opinion' ORDER BY id DESC LIMIT 1", [id], |r| r.get(0))?;
    for (k, v) in [
        ("vals", contracts::row(x, &c)["vals"].take()),
        ("starts", json!(term_starts(x, &c)?.map(dates::iso).unwrap_or_default())),
        ("ends", json!(value(&c, "ends"))),
        ("suggest", json!(new.map(dates::iso).unwrap_or_default())),
        ("suggest_title", json!(title)),
        ("suggest_body", json!(body)),
        ("notice_lost", json!(notice_lost(&c))),
        ("opinion", w.opinion.clone()),
        ("job", json!(job)),
    ] {
        out[k] = v;
    }
    Ok(out)
}

pub fn call(x: &Cx, name: &str, a: &Value) -> Rpc {
    match name {
        "works.list" => list(x, a),
        "works.get" => page(x, a["id"].as_i64().unwrap_or(0)),
        "works.make" => make_by_hand(x, a["contract"].as_i64().unwrap_or(0)),
        "works.settle" => settle(x, a),
        _ => Err(user("error.failed")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::tests::{app, call, contract, fails};
    use crate::db::count;

    fn work(app: &std::sync::Arc<crate::app::App>, contract: i64) -> Value {
        let id = call(app, "works.make", json!({ "contract": contract }))["id"].clone();
        call(app, "works.get", json!({ "id": id }))
    }

    #[test]
    fn renews_and_counts_the_next_term_from_the_last_record() {
        let app = app("2026-12-01");
        let id = contract(&app, "새벽 계약", &[("starts", "2026-01-01"), ("ends", "2026-12-31"), ("auto", "1"), ("notice", "3 m")]);
        let w = work(&app, id);
        assert_eq!((&w["suggest"], &w["suggest_title"], &w["suggest_body"], &w["notice_lost"], &w["due"]), (&json!("2027-12-31"), &json!("1년 연장"), &json!("종료일을 2026-12-31 에서 2027-12-31 로 연장"), &json!(false), &json!("2026-09-30")));
        assert_eq!(work(&app, id)["id"], w["id"], "one waits at a time");
        let out = call(&app, "works.settle", json!({ "items": [{ "id": w["id"], "way": "renew", "new_end": w["suggest"], "title": "", "body": "", "was_end": w["ends"] }] }));
        assert_eq!(out, json!({ "n": 1, "changed": [], "done_already": [], "failed": [] }));
        let next = work(&app, id);
        assert_eq!((&next["starts"], &next["ends"], &next["suggest"], &next["vals"]["notice"]["value"]), (&json!("2027-01-01"), &json!("2027-12-31"), &json!("2028-12-31"), &json!("2027-09-30")));
        assert_eq!(next["vals"]["starts"]["value"], "2026-01-01");
        assert_eq!(next["vals"]["ends"]["by"], "renew");
        assert_eq!(count(&app.db().unwrap(), "SELECT count(*) FROM files WHERE kind = 'renew' AND title = '1년 연장'", []).unwrap(), 1);
    }

    #[test]
    fn clears_a_day_for_notice_that_has_no_terms() {
        let app = app("2026-12-01");
        let id = contract(&app, "날짜만", &[("starts", "2026-01-01"), ("ends", "2026-12-31"), ("auto", "1"), ("notice", "2026-10-01")]);
        let w = work(&app, id);
        assert_eq!(w["notice_lost"], true);
        call(&app, "works.settle", json!({ "items": [{ "id": w["id"], "way": "renew" }] }));
        assert!(work(&app, id)["vals"]["notice"].is_null());
    }

    #[test]
    fn judges_each_one_by_itself() {
        let app = app("2026-12-01");
        let term = [("starts", "2026-01-01"), ("ends", "2026-12-31")];
        let ids = ["바뀐 것", "이미 한 것", "잘못된 날", "끝낼 것", "날짜 없음"].map(|n| contract(&app, n, if n == "날짜 없음" { &[] } else { &term }));
        let w = ids.map(|id| work(&app, id)["id"].clone());
        call(&app, "works.settle", json!({ "items": [{ "id": w[1], "way": "other", "title": "보류" }] }));
        let out = call(&app, "works.settle", json!({ "items": [
            { "id": w[0], "way": "renew", "new_end": "2027-12-31", "was_end": "2026-11-30" },
            { "id": w[1], "way": "renew", "new_end": "2027-12-31", "was_end": "2026-12-31" },
            { "id": w[2], "way": "renew", "new_end": "2026-12-31", "was_end": "2026-12-31" },
            { "id": w[3], "way": "end", "title": "종료", "body": "더 쓰지 않음", "was_end": "2026-12-31" },
            { "id": w[4], "way": "renew", "was_end": "" },
            { "id": 999, "way": "end" },
        ] }));
        assert_eq!(out["n"], 1);
        assert_eq!(out["changed"], json!([{ "id": w[0], "ends": "2026-12-31", "new_end": "2027-12-31" }]));
        assert_eq!(out["done_already"], json!([w[1]]));
        assert_eq!(out["failed"], json!([{ "id": w[2], "name": "잘못된 날", "why": "error.new_end" }, { "id": w[4], "name": "날짜 없음", "why": "error.new_end" }, { "id": 999, "name": "", "why": "error.gone" }]));
        let c = app.db().unwrap();
        assert_eq!(count(&c, "SELECT ended FROM contracts WHERE name = '끝낼 것'", []).unwrap(), 1);
        assert_eq!(count(&c, "SELECT count(*) FROM files f JOIN contracts c ON c.id = f.contract WHERE c.name IN ('바뀐 것', '잘못된 날', '날짜 없음')", []).unwrap(), 0);
        let list = call(&app, "works.list", json!({ "tab": "wait", "folder": null, "sort": "due" }));
        let done = call(&app, "works.list", json!({ "tab": "done", "sort": "due" }));
        let at: Vec<i64> = done["rows"].as_array().unwrap().iter().map(|r| r["at"].as_i64().unwrap()).collect();
        assert!(at.len() == 2 && at[0] >= at[1] && done["rows"][0]["name"] == "끝낼 것", "{done}");
        assert_eq!((&list["wait"], &list["done"], &list["rows"][2]["name"], &list["rows"][2]["due"], &list["rows"][2]["dleft"]), (&json!(3), &json!(2), &json!("날짜 없음"), &json!(""), &Value::Null));
    }

    #[test]
    fn keeps_what_a_deleted_rule_brought_up() {
        let app = app("2026-12-01");
        let id = contract(&app, "규칙이 올린 것", &[("ends", "2026-12-31")]);
        app.write(|x| Ok(json!(make(x, id, "renew", Some((1, "규칙".into())), "2026-12-31")?))).unwrap();
        assert_eq!(call(&app, "works.list", json!({}))["rows"][0]["rule_name"], "만료 전 갱신 확인");
        call(&app, "rules.delete", json!({ "id": 1 }));
        let row = call(&app, "works.list", json!({}))["rows"][0].clone();
        assert_eq!((&row["rule"], &row["rule_name"]), (&Value::Null, &json!("지운 규칙")));
    }

    #[test]
    fn needs_a_registered_contract() {
        let app = app("2026-12-01");
        let id = contract(&app, "대기", &[]);
        app.db().unwrap().execute("UPDATE contracts SET state = 'wait'", []).unwrap();
        assert_eq!(fails(&app, "works.make", json!({ "contract": id })), "srv3.bad.not_confirmed");
    }
}
