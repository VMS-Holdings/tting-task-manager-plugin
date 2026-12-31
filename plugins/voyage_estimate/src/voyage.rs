//! A voyage under way: what was recorded, what is still missing, and how far it is from its estimate.
use crate::brief;
use crate::calc::{Calc, Real, calc};
use crate::ctx::{By, Ctx};
use crate::pnl;
use crate::shape::{self, OFFHIRE, Reading};
use crate::store::{self, Doc, What, parse};
use crate::val::{DAY, find, find_mut, list_mut, money, n, rows, text};
use crate::{diff, edit, offhire};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::params;
use plugin_kit::serde_json::{Value, json};

pub fn offhires(x: &Ctx, voyage: i64) -> Out<Vec<Value>> {
    Ok(db::all(x.c, "SELECT id, body FROM offhires WHERE voyage_id = ?1 AND deleted_at IS NULL ORDER BY json_extract(body, '$.from'), id", [voyage], |r| {
        let mut o = parse(r.get(1)?);
        o["id"] = json!(r.get::<_, i64>(0)?);
        Ok(o)
    })?)
}

pub fn first(x: &Ctx, id: i64) -> Out<Value> {
    db::one(x.c, "SELECT first FROM voyages WHERE id = ?1", [id], |r| r.get(0))?.map(parse).ok_or_else(|| user("error.gone"))
}

/// Whether an amount that can be recorded is settled.
fn settled(e: &Value) -> bool {
    e["state"] == "none" || (e["state"] == "done" && !e["amount"].is_null())
}

/// What is still to be recorded, in the order of the route.
pub fn left(b: &Value) -> Vec<Value> {
    let mut out = vec![];
    for (i, l) in rows(&b["legs"]).iter().enumerate() {
        let rec = &l["record"];
        let kind = text(&l["type"]);
        let rob = |k: &str| rec[k].as_object().is_some_and(|r| !r.is_empty()) || rec["skip"][k] == true;
        let port = kind != "pass";
        let work = kind == "load" || kind == "discharge";
        let need = [
            ("arrived", i > 0 && rec["arrived"].is_null()),
            ("rob_in", i > 0 && port && !rob("rob_in")),
            ("sailed", rec["sailed"].is_null()),
            ("rob_out", port && !rob("rob_out")),
            ("charge", i > 0 && port && !settled(&rec["charge"])),
            ("dem", i > 0 && work && !settled(&rec["dem"])),
            ("des", i > 0 && work && !settled(&rec["des"])),
        ];
        out.extend(need.iter().filter(|(_, missing)| *missing).map(|(what, _)| json!({ "leg": l["id"], "port": l["port"], "what": what, "path": format!("legs/{}/record/{what}", text(&l["id"])) })));
    }
    out
}

/// Where the ship is, and what she does next there.
pub fn place(b: &Value) -> (Value, Option<&'static str>) {
    let legs = rows(&b["legs"]);
    let last = legs.iter().rposition(|l| !l["record"]["arrived"].is_null() || !l["record"]["sailed"].is_null());
    match last {
        None => (legs[0]["id"].clone(), Some("sailed")),
        Some(i) if legs[i]["record"]["sailed"].is_null() => (legs[i]["id"].clone(), Some("sailed")),
        Some(i) if i + 1 < legs.len() => (legs[i + 1]["id"].clone(), Some("arrived")),
        Some(i) => (legs[i]["id"].clone(), None),
    }
}

pub fn before(first: &Value, kind: &str) -> Calc {
    calc(first, kind, None)
}

fn brief_of(d: &Doc, first_profit: f64, k: &Calc) -> Value {
    let b = &d.body;
    let legs = rows(&b["legs"]);
    let (at, next) = place(b);
    let mut v = brief::option(b, k);
    let more = json!({
        "done": legs.iter().filter(|l| !l["record"]["sailed"].is_null()).count(), "ports": legs.len(), "first": first_profit, "final": k.profit, "gap": k.profit - first_profit,
        "start": k.legs.first().and_then(|l| l.sail), "end": k.legs.last().and_then(|l| l.sail), "next": next.and_then(|_| find(&b["legs"], text(&at)).map(|l| l["port"].clone())),
        "live": d.offhires.iter().any(|o| o["to"].is_null()),
    });
    if let (Some(o), Some(m)) = (v.as_object_mut(), more.as_object()) {
        o.extend(m.clone());
    }
    v
}

pub struct Moved {
    pub from: f64,
    pub to: f64,
}

/// Whether the profit went further than the person wants to hear of from what was last told.
pub fn moved(told: f64, now: f64, alert: f64) -> Option<Moved> {
    (alert > 0.0 && (now - told).abs() > alert).then_some(Moved { from: told, to: now })
}

pub fn save(x: &Ctx, d: &mut Doc) -> Out<()> {
    let first_profit = before(&first(x, d.id)?, &d.kind).profit;
    let k = d.calc(x.now);
    if d.state != "done" {
        d.state = if left(&d.body).is_empty() { "ready" } else { "open" }.into();
    }
    let (told, alert) = db::one(x.c, "SELECT told, alert FROM voyages WHERE id = ?1", [d.id], |r| Ok((r.get::<_, Option<f64>>(0)?, r.get::<_, Option<String>>(1)?)))?.unwrap_or_default();
    let told = told.unwrap_or(first_profit);
    let news = moved(told, k.profit, n(&x.settings()?["alert"]));
    let shown = match (&news, alert) {
        // One the person has not closed yet keeps where it began.
        (Some(m), old) => Some(json!({ "from": old.map(parse).map_or(m.from, |o| n(&o["from"])), "to": m.to }).to_string()),
        (None, old) => old,
    };
    x.c.execute(
        "UPDATE voyages SET body = ?2, brief = ?3, seq = ?4, state = ?5, told = ?6, alert = ?7, sample = CASE sample WHEN 0 THEN 0 ELSE 2 END, updated_at = ?8 WHERE id = ?1",
        params![d.id, d.body.to_string(), brief_of(d, first_profit, &k).to_string(), d.seq, d.state, if news.is_some() { k.profit } else { told }, shown, x.now],
    )?;
    if let Some(m) = news.filter(|_| x.by == By::Tool) {
        tell(d, &m);
    }
    Ok(())
}

/// Tells of voyages whose result moves by itself: a stop that is still going on costs more every day.
pub fn watch(x: &Ctx) -> Out<()> {
    let live = db::all(x.c, "SELECT id, told FROM voyages WHERE json_extract(brief, '$.live') = 1", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<f64>>(1)?)))?;
    let alert = n(&x.settings()?["alert"]);
    for (id, told) in live {
        let d = store::open(x, &format!("voyage:{id}"))?;
        let k = d.calc(x.now);
        if let Some(m) = told.and_then(|t| moved(t, k.profit, alert)) {
            x.c.execute("UPDATE voyages SET told = ?2, alert = ?3 WHERE id = ?1", params![id, m.to, json!({ "from": m.from, "to": m.to }).to_string()])?;
            tell(&d, &m);
            db::bump(x.c)?;
        }
    }
    Ok(())
}

fn tell(d: &Doc, m: &Moved) {
    crate::app::notify("notice.profit_moved", json!({ "vessel": d.body["vessel"]["name"], "no": d.name, "from": money(m.from, 2), "to": money(m.to, 2) }));
}

/// The person closed the band about the result.
pub fn seen(x: &Ctx, id: i64) -> Out<()> {
    x.c.execute("UPDATE voyages SET alert = NULL WHERE id = ?1", [id])?;
    Ok(db::bump(x.c)?)
}

/// Takes a voyage away for good, with everything recorded on it.
pub fn delete(x: &Ctx, id: i64) -> Rpc {
    let d = store::open(x, &format!("voyage:{id}"))?;
    if d.state == "done" {
        return Err(user("error.done_voyage"));
    }
    erase(x, id)?;
    db::bump(x.c)?;
    Ok(json!({}))
}

pub fn erase(x: &Ctx, id: i64) -> Out<()> {
    x.c.execute("DELETE FROM edits WHERE doc = 'voyage:' || ?1 OR doc IN (SELECT 'milestone:' || id FROM milestones WHERE voyage_id = ?1)", [id])?;
    for sql in ["DELETE FROM offhires WHERE voyage_id = ?1", "DELETE FROM milestones WHERE voyage_id = ?1", "DELETE FROM voyages WHERE id = ?1"] {
        x.c.execute(sql, [id])?;
    }
    Ok(())
}

/// Something beside the sheet changed: the sample is no longer as it came.
pub fn touch(x: &Ctx, id: i64) -> Out<()> {
    x.c.execute("UPDATE voyages SET sample = CASE sample WHEN 0 THEN 0 ELSE 2 END, updated_at = ?2 WHERE id = ?1", params![id, x.now])?;
    db::bump(x.c)?;
    Ok(())
}

/// A copy of an option to record on. Gives its id and whether the ship has a voyage with this number already.
pub fn begin(x: &Ctx, option: i64, no: &str) -> Out<(i64, bool)> {
    let d = store::open(x, &format!("option:{option}"))?;
    let no: String = no.trim().chars().take(40).collect();
    if no.is_empty() {
        return Err(user("bad.name"));
    }
    let mut body = d.body.clone();
    body["lock"] = Value::Null;
    body["reason"] = json!("");
    list_mut(&mut body, "legs").iter_mut().for_each(|l| l["record"] = Value::Null);
    let same = db::count(x.c, "SELECT count(*) FROM voyages WHERE no = ?1 AND json_extract(body, '$.vessel.name') = ?2", params![no, text(&body["vessel"]["name"])])? > 0;
    let profit = before(&body, &d.kind).profit;
    x.c.execute(
        "INSERT INTO voyages (no, option_id, kind, first, body, told, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4, ?5, ?6, ?6)",
        params![no, option, d.kind, body.to_string(), profit, x.now],
    )?;
    let id = x.c.last_insert_rowid();
    save(x, &mut store::open(x, &format!("voyage:{id}"))?)?;
    db::bump(x.c)?;
    Ok((id, same))
}

pub fn finish(x: &Ctx, id: i64, on: bool) -> Out<()> {
    let mut d = store::open(x, &format!("voyage:{id}"))?;
    if on && !left(&d.body).is_empty() {
        return Err(user("error.has_left"));
    }
    if on && d.offhires.iter().any(|o| o["to"].is_null()) {
        return Err(user("error.offhire_open"));
    }
    d.state = if on { "done" } else { "open" }.into();
    save(x, &mut d)?;
    db::bump(x.c)?;
    Ok(())
}

pub fn list(x: &Ctx, a: &Value) -> Rpc {
    let q = s(a, "q");
    let state = s(a, "state");
    let state = if state == "all" { String::new() } else { state };
    let found = db::all(x.c, "SELECT id, no, state, brief, sample, updated_at FROM voyages WHERE ?1 = '' OR state = ?1 ORDER BY updated_at DESC, id DESC", [&state], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, parse(r.get(3)?), r.get::<_, i64>(4)?, r.get::<_, i64>(5)?))
    })?;
    let mut all = vec![];
    for (id, no, state, mut b, sample, at) in found {
        if !brief::fits(&q, &format!("{} {no}", text(&b["words"]))) {
            continue;
        }
        if b["live"] == true {
            let d = store::open(x, &format!("voyage:{id}"))?;
            b = brief_of(&d, n(&b["first"]), &d.calc(x.now));
        }
        all.push(brief::row(&b, json!({ "id": id, "no": no, "state": state, "sample": sample, "updated_at": at })));
    }
    if let Some(key) = a["sort"].as_str() {
        let key = if key == "updated" { "updated_at" } else { key }.to_string();
        brief::sort(&mut all, |r| r[&key].clone(), a["desc"] == true);
    }
    Ok(brief::page(all, a, 100))
}

pub fn widget(x: &Ctx) -> Rpc {
    let all = list(x, &json!({ "sort": "gap", "limit": 500 }))?;
    let keep = |r: &&Value| r["state"] != "done";
    let some = |r: &Value| ["id", "vessel", "no", "final", "gap", "currency", "sample"].iter().map(|k| (k.to_string(), r[*k].clone())).collect::<Value>();
    Ok(json!({ "rows": rows(&all["rows"]).iter().filter(keep).map(some).collect::<Vec<_>>() }))
}

/// The voyage as the stops see it: from its first departure to its last.
pub fn span(k: &Calc) -> (i64, i64) {
    let t0 = k.legs.first().and_then(|l| l.sail);
    (t0.unwrap_or(i64::MIN), t0.map_or(i64::MAX, |t| t + (k.days * DAY).round() as i64))
}

/// What the screen shows beside the sheet of a voyage.
pub fn head(x: &Ctx, d: &Doc, k: &Calc) -> Rpc {
    let id = d.parent;
    let first = first(x, id)?;
    let plan = before(&first, &d.kind);
    let (no, option, state, alert) = db::one(x.c, "SELECT no, option_id, state, alert FROM voyages WHERE id = ?1", [id], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, Option<i64>>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<String>>(3)?))
    })?
    .ok_or_else(|| user("error.gone"))?;
    let stones = db::all(x.c, "SELECT id, name, body, taken_at FROM milestones WHERE voyage_id = ?1 AND deleted_at IS NULL ORDER BY taken_at, id", [id], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, parse(r.get(2)?), r.get::<_, i64>(3)?))
    })?;
    let stones: Vec<Value> = stones
        .iter()
        .map(|(id, name, m, at)| json!({ "id": id, "name": name, "taken_at": at, "profit": calc(&m["body"], &d.kind, Some(&Real { offhires: rows(&m["offhires"]), now: *at })).profit }))
        .collect();
    let lines = pnl::lines(&first, &d.body, &plan, k, state == "done", &d.offhires);
    let (at, next) = place(&d.body);
    Ok(json!({
        "id": id, "no": no, "state": state, "option_id": option, "first": first, "before": plan.json(), "steps": pnl::steps(&lines, &plan, k), "pnl": lines, "left": left(&d.body),
        "offhires": d.offhires.iter().map(|o| offhire::shown(o, &d.body, span(k), x.now)).collect::<Vec<_>>(), "milestones": stones,
        "alert": alert.filter(|_| d.what == What::Voyage).map(parse), "laytime": x.laytime()?, "at": at, "next": next,
    }))
}

// ---------- time off hire ----------

fn leg_tz(b: &Value, leg: &Value) -> String {
    text(&find(&b["legs"], text(leg)).unwrap_or(&b["legs"][0])["tz"]).to_string()
}

type Stopped = (Doc, Vec<Value>, i64);

/// A stop with what was written over it, and what there is to tell.
fn written(d: &Doc, now: &Value, v: &Value) -> Out<(Value, Vec<Value>)> {
    let mut whole = now.clone();
    whole.as_object_mut().map(|o| o.remove("id"));
    for (k, x) in v.as_object().into_iter().flatten().filter(|(k, _)| shape::at(OFFHIRE, k).is_some()) {
        whole[k] = x.clone();
    }
    let tz = leg_tz(&d.body, &whole["leg"]);
    let mut r = Reading { tz: &tz, notes: vec![] };
    Ok((shape::clean(OFFHIRE, &whole, &mut r)?, r.notes))
}

fn new_stop() -> Value {
    let mut o = shape::blank(OFFHIRE);
    o["pct"] = json!(100);
    o
}

/// Whether a stop can stand in this sheet.
fn check_stop(b: &Value, v: &Value) -> Out<()> {
    let from = v["from"].as_i64().ok_or_else(|| user("bad.period"))?;
    if v["to"].as_i64().is_some_and(|to| to <= from) {
        return Err(user("bad.period"));
    }
    if v["pct"].is_null() {
        return Err(user("bad.number"));
    }
    if ["fuel", "extra"].iter().any(|m| v[*m]["cur"].as_str().is_some_and(|c| b["rates"][c].is_null())) {
        return Err(user("bad.no_currency"));
    }
    Ok(())
}

fn open_mark(x: &Ctx, a: &Value) -> Out<Doc> {
    let d = store::open(x, text(&a["doc"]))?;
    if d.what != What::Milestone || d.state == "done" {
        return Err(user("error.done_voyage"));
    }
    Ok(d)
}

/// The stops of a kept moment are its own copies.
pub fn save_offhire_of_mark(x: &Ctx, a: &Value) -> Out<(Doc, Vec<Value>)> {
    let mut d = open_mark(x, a)?;
    let now = match a["id"].as_i64() {
        Some(id) => d.offhires.iter().find(|o| o["id"] == id).cloned().ok_or_else(|| user("error.gone"))?,
        None => new_stop(),
    };
    let (mut v, notes) = written(&d, &now, &a["values"])?;
    check_stop(&d.body, &v)?;
    let id = a["id"].as_i64().unwrap_or_else(|| d.offhires.iter().map(|o| n(&o["id"]) as i64).max().unwrap_or(0) + 1);
    v["id"] = json!(id);
    d.offhires.retain(|o| o["id"] != id);
    d.offhires.push(v);
    d.offhires.sort_by_key(|o| o["from"].as_i64());
    edit::check_offhires(&d.offhires)?;
    store::save(x, &mut d)?;
    Ok((d, notes))
}

pub fn drop_offhire_of_mark(x: &Ctx, a: &Value) -> Out<Doc> {
    let mut d = open_mark(x, a)?;
    let there = d.offhires.len();
    d.offhires.retain(|o| o["id"] != a["id"]);
    if d.offhires.len() == there {
        return Err(user("error.gone"));
    }
    store::save(x, &mut d)?;
    Ok(d)
}

/// Gives the notes, or the cells that somebody else changed.
pub fn save_offhire(x: &Ctx, a: &Value) -> Out<Result<Stopped, Vec<Value>>> {
    let mut d = store::open(x, &format!("voyage:{}", n(&a["voyage_id"])))?;
    if d.state == "done" {
        return Err(user("error.done_voyage"));
    }
    let id = a["id"].as_i64();
    let mut now = match id {
        Some(id) => d.offhires.iter().find(|o| o["id"] == id).cloned().ok_or_else(|| user("error.gone"))?,
        None => new_stop(),
    };
    now.as_object_mut().map(|o| o.remove("id"));
    let (mut v, notes) = written(&d, &now, &a["values"])?;
    if a["old"].is_object() {
        let (old, _) = written(&d, &now, &a["old"])?;
        match diff::merge(OFFHIRE, &now, &old, &v) {
            Ok(merged) => v = merged,
            Err(clash) => return Ok(Err(clash)),
        }
    }
    check_stop(&d.body, &v)?;
    let mut all: Vec<Value> = d.offhires.iter().filter(|o| id.is_none() || o["id"] != json!(id)).cloned().collect();
    all.push(v.clone());
    edit::check_offhires(&all)?;
    let id = match id {
        Some(id) => {
            x.c.execute("UPDATE offhires SET body = ?2 WHERE id = ?1", params![id, v.to_string()])?;
            id
        }
        None => {
            x.c.execute("INSERT INTO offhires (voyage_id, body) VALUES (?1, ?2)", params![d.id, v.to_string()])?;
            x.c.last_insert_rowid()
        }
    };
    d.offhires = offhires(x, d.id)?;
    save(x, &mut d)?;
    db::bump(x.c)?;
    Ok(Ok((d, notes, id)))
}

/// Puts a stop into the trash or takes it out again. Gives its voyage.
pub fn drop_offhire(x: &Ctx, id: i64, back: bool) -> Out<Doc> {
    let voyage: i64 = db::one(x.c, "SELECT voyage_id FROM offhires WHERE id = ?1 AND (deleted_at IS NULL) <> ?2", params![id, back], |r| r.get(0))?.ok_or_else(|| user("error.gone"))?;
    let mut d = store::open(x, &format!("voyage:{voyage}"))?;
    if d.state == "done" {
        return Err(user("error.done_voyage"));
    }
    x.c.execute("UPDATE offhires SET deleted_at = ?2 WHERE id = ?1", params![id, (!back).then_some(x.now)])?;
    d.offhires = offhires(x, voyage)?;
    edit::check_offhires(&d.offhires)?;
    save(x, &mut d)?;
    db::bump(x.c)?;
    Ok(d)
}

// ---------- another currency ----------

/// What a voyage keeps beside its sheet, with what is in the trash: the first estimate, the stops and the moments.
fn beside(x: &Ctx, id: i64) -> Out<Vec<(String, Value)>> {
    let mut out = vec![("first".to_string(), first(x, id)?)];
    for table in ["offhires", "milestones"] {
        out.extend(db::all(x.c, &format!("SELECT id, body FROM {table} WHERE voyage_id = ?1 ORDER BY id"), [id], |r| Ok((format!("{table}:{}", r.get::<_, i64>(0)?), parse(r.get(1)?))))?);
    }
    Ok(out)
}

/// Puts all of that into the currency of a swap, `{ from, to, k, convert, beside }`, and fills in what it did to each.
/// One that is still as this swap left it gets back exactly what it was.
pub fn swap(x: &Ctx, d: &mut Doc, s: &mut Value) -> Out<()> {
    let (to, k, convert) = (text(&s["to"]).to_string(), n(&s["k"]), s["convert"] == true);
    let mut did = vec![];
    for (key, old) in beside(x, d.id)? {
        let known = rows(&s["beside"]).iter().find(|b| b["key"] == key.as_str() && b["old"] == old).map(|b| b["new"].clone());
        let new = match known {
            Some(v) => v,
            None => {
                let mut v = old.clone();
                if key == "first" {
                    edit::change_currency(&mut v, &to, k, convert)?;
                } else if key.starts_with("offhires") {
                    edit::amounts(&mut v, OFFHIRE, &to, k);
                } else {
                    edit::change_currency(&mut v["body"], &to, k, convert)?;
                    list_mut(&mut v, "offhires").iter_mut().for_each(|o| edit::amounts(o, OFFHIRE, &to, k));
                }
                v
            }
        };
        match key.split_once(':') {
            Some((table, id)) => x.c.execute(&format!("UPDATE {table} SET body = ?2 WHERE id = ?1"), params![id, new.to_string()])?,
            None => x.c.execute("UPDATE voyages SET first = ?2 WHERE id = ?1", params![d.id, new.to_string()])?,
        };
        did.push(json!({ "key": key, "old": old, "new": new }));
    }
    s["beside"] = json!(did);
    let (told, alert) = db::one(x.c, "SELECT told, alert FROM voyages WHERE id = ?1", [d.id], |r| Ok((r.get::<_, Option<f64>>(0)?, r.get::<_, Option<String>>(1)?)))?.unwrap_or_default();
    let alert = alert.map(parse).map(|a| json!({ "from": n(&a["from"]) * k, "to": n(&a["to"]) * k }).to_string());
    x.c.execute("UPDATE voyages SET told = ?2, alert = ?3 WHERE id = ?1", params![d.id, told.map(|t| t * k), alert])?;
    d.offhires = offhires(x, d.id)?;
    Ok(())
}

// ---------- milestones ----------

pub fn mark(x: &Ctx, voyage: i64, name: &str) -> Out<i64> {
    let d = store::open(x, &format!("voyage:{voyage}"))?;
    let name: String = name.trim().chars().take(80).collect();
    let name = if name.is_empty() { crate::clock::day(x.now) } else { name };
    let mut offhires = d.offhires.clone();
    // One still going on ends for the copy on the day it is taken.
    offhires.iter_mut().filter(|o| o["to"].is_null()).for_each(|o| o["to"] = json!(x.now.max(o["from"].as_i64().unwrap_or(0) + 1)));
    let body = json!({ "body": d.body, "offhires": offhires });
    x.c.execute("INSERT INTO milestones (voyage_id, name, body, taken_at) VALUES (?1, ?2, ?3, ?4)", params![voyage, name, body.to_string(), x.now])?;
    let id = x.c.last_insert_rowid();
    touch(x, voyage)?;
    Ok(id)
}

pub fn rename_mark(x: &Ctx, id: i64, name: &str) -> Out<Doc> {
    let name: String = name.trim().chars().take(80).collect();
    if name.is_empty() {
        return Err(user("bad.name"));
    }
    let d = store::open(x, &format!("milestone:{id}"))?;
    x.c.execute("UPDATE milestones SET name = ?2 WHERE id = ?1", params![id, name])?;
    touch(x, d.parent)?;
    Ok(d)
}

pub fn drop_mark(x: &Ctx, id: i64, back: bool) -> Out<i64> {
    let voyage: i64 = db::one(x.c, "SELECT voyage_id FROM milestones WHERE id = ?1 AND (deleted_at IS NULL) <> ?2", params![id, back], |r| r.get(0))?.ok_or_else(|| user("error.gone"))?;
    x.c.execute("UPDATE milestones SET deleted_at = ?2 WHERE id = ?1", params![id, (!back).then_some(x.now)])?;
    touch(x, voyage)?;
    Ok(voyage)
}

/// The states of a voyage side by side: `first`, ids of milestones, `now`.
pub fn compare_marks(x: &Ctx, voyage: i64, ids: &[Value]) -> Rpc {
    let d = store::open(x, &format!("voyage:{voyage}"))?;
    if ids.len() > 8 {
        return Err(user("error.too_many"));
    }
    let row = |id: &Value, name: String, at: i64, k: &Calc| {
        json!({ "id": id, "name": name, "at": at, "days": k.days, "sea": k.sea, "port": k.port, "revenue": k.revenue, "cost": k.cost, "daily": k.daily(), "profit": k.profit })
    };
    let mut out = vec![];
    for id in ids {
        if id == "first" {
            let at = db::count(x.c, "SELECT created_at FROM voyages WHERE id = ?1", [voyage])?;
            out.push(row(id, x.t("mark.first", &[]), at, &before(&first(x, voyage)?, &d.kind)));
        } else if id == "now" {
            out.push(row(id, x.t("mark.now", &[]), x.now, &d.calc(x.now)));
        } else if let Ok(m) = store::open(x, &format!("milestone:{}", id.as_i64().unwrap_or(0))) && m.parent == voyage {
            let at = db::count(x.c, "SELECT taken_at FROM milestones WHERE id = ?1", [m.id])?;
            out.push(row(id, m.name.clone(), at, &m.calc(at)));
        }
    }
    Ok(json!({ "rows": out }))
}

/// Writes a record as it was planned, for the sample.
pub fn as_planned(b: &mut Value, k: &Calc, start: &[(&str, f64)]) {
    let mut tanks: Vec<(String, f64)> = start.iter().map(|(f, q)| (f.to_string(), *q)).collect();
    let none = json!({ "amount": null, "state": "none" });
    let show = |t: &[(String, f64)]| t.iter().map(|(f, q)| (f.clone(), json!(q))).collect::<Value>();
    for l in &k.legs {
        let mut r = shape::blank_record();
        r["sailed"] = json!(l.sail);
        if l.arrive.is_some() {
            r["arrived"] = json!(l.arrive);
            tanks.iter_mut().for_each(|(f, q)| *q -= crate::fuel::of(&l.sea_used, f));
            r["rob_in"] = show(&tanks);
            tanks.iter_mut().for_each(|(f, q)| *q -= crate::fuel::of(&l.port_used, f));
        }
        r["rob_out"] = show(&tanks);
        r["charge"] = if l.charge > 0.0 { json!({ "amount": { "v": l.charge, "cur": null }, "state": "done" }) } else { none.clone() };
        (r["dem"], r["des"]) = (none.clone(), none.clone());
        if let Some(leg) = find_mut(&mut b["legs"], &l.id) {
            leg["record"] = r;
        }
    }
}
