//! Made-up contracts to look around with. Their days are counted from the day they are put in.
use crate::app::Cx;
use crate::contracts::{self, Val};
use crate::db::{all as rows, count, one};
use crate::rpc::{Out, Rpc, s, user};
use crate::{LANGS, alerts, dates, doc, drafts, fields, files, forms, review, works};
use chrono::{Datelike, NaiveDate};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

const SAMPLE: &str = include_str!("sample.json");

/// `@-359`, `@5+2m-12m+1`, `@m0+4`: days and months from today, or from the first of a month, one step after another.
fn walk(today: NaiveDate, text: &str) -> Option<NaiveDate> {
    let mut rest = text.strip_prefix('@')?;
    let mut day = today;
    let mut month_end = None;
    if let Some(r) = rest.strip_prefix('m') {
        let end = r.find(['+', '-']).unwrap_or(r.len());
        day = dates::add_months(today.with_day(1)?, r[..end].parse().ok()?)?;
        month_end = Some(dates::month_ends(day.year(), day.month())?.1);
        rest = &r[end..];
    }
    while !rest.is_empty() {
        let end = rest[1..].find(['+', '-']).map_or(rest.len(), |n| n + 1);
        let step = &rest[..end];
        // Only a first step of days stays inside the month.
        let last = month_end.take();
        day = match step.strip_suffix('m') {
            Some(n) => dates::add_months(day, n.parse().ok()?)?,
            None => {
                let to = dates::add_days(day, step.parse().ok()?)?;
                last.map_or(to, |l| to.min(l))
            }
        };
        rest = &rest[end..];
    }
    Some(day)
}

fn day(today: NaiveDate, text: &str) -> Option<String> {
    let out = if let Some((a, b)) = text.split_once('<') {
        walk(today, a)?.min(walk(today, b)?)
    } else if let Some((a, b)) = text.split_once('>') {
        walk(today, a)?.max(walk(today, b)?)
    } else {
        walk(today, text)?
    };
    Some(dates::iso(out))
}

/// Puts words, days and what differs by language in place.
fn solve(x: &Cx, v: &Value) -> Value {
    match v {
        Value::String(t) if t.starts_with('$') => json!(x.t(&format!("sample.{}", &t[1..]), &[])),
        Value::String(t) if t.starts_with('@') => day(x.today, t).map_or(v.clone(), Value::from),
        Value::Array(list) => list.iter().map(|v| solve(x, v)).collect(),
        Value::Object(m) if m.contains_key("*") && m.keys().all(|k| k == "*" || LANGS.contains(&k.as_str())) => solve(x, m.get(&x.env.lang).unwrap_or(&m["*"])),
        Value::Object(m) => m.iter().map(|(k, v)| (k.clone(), solve(x, v))).collect::<Map<_, _>>().into(),
        _ => v.clone(),
    }
}

/// The answers with both parties in them. We are `a` unless the sample says `b`.
fn answers(all: &Value, item: &Value) -> Value {
    let us_first = item["us"] != "b";
    let mut out = Map::new();
    let them = item["party"].as_str().map(|p| &all["parties"][p]);
    for (side, who) in [("a", us_first), ("b", !us_first)] {
        let Some(who) = (if who { Some(&all["us"]) } else { them }) else { continue };
        for part in ["name", "rep", "addr"] {
            out.insert(format!("{side}_{part}"), who[part].clone());
        }
    }
    out.extend(item["answers"].as_object().cloned().unwrap_or_default());
    out.into()
}

/// One value of a sample: a word, or `{ v, by, q, doubt, n, unit }`. `q` names the words that show it.
fn value(x: &Cx, v: &Value, by: &str, file: i64) -> Val {
    let Value::Object(m) = v else { return Val { value: v.as_str().unwrap_or_default().into(), ..Val::default() } };
    let q = s(v, "q");
    let by = m.get("by").and_then(Value::as_str).unwrap_or(if q.is_empty() { "me" } else { by });
    let quote = if q.is_empty() { q } else { x.t(&q, &[]) };
    let more: Map<String, Value> = m.iter().filter(|(k, _)| ["n", "unit", "cur"].contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
    Val { value: s(v, "v"), more: more.into(), by: by.into(), file: (!quote.is_empty()).then_some(file), quote, doubt: v["doubt"] == true, at: x.now }
}

fn contract(x: &Cx, all: &Value, item: &Value, folders: &[i64], own: &BTreeMap<String, String>) -> Out<i64> {
    let folder = item["folder"].as_u64().and_then(|n| folders.get(n as usize)).copied().map_or_else(|| contracts::basic_folder(x), Ok)?;
    let name = s(item, "name");
    let id = contracts::add(x, &name, folder, contracts::type_by_key(x, &s(item, "type"))?, "busy")?;
    let filled = forms::fill(x, &s(item, "form"), &answers(all, item))?;
    let file = files::add_doc(x, id, "text", &name, "", &filled.doc)?;
    for f in item["files"].as_array().into_iter().flatten() {
        files::add_doc(x, id, "text", &s(f, "title"), &s(f, "label"), &doc::plain(&s(f, "text")))?;
    }
    let by = s(item, "by");
    let mut vals: BTreeMap<String, Val> = BTreeMap::new();
    for (key, (v, more, quote)) in filled.vals {
        let file = (!quote.is_empty()).then_some(file);
        vals.insert(key, Val { value: v, more, by: by.clone(), file, quote, doubt: false, at: x.now });
    }
    for (key, v) in item["vals"].as_object().into_iter().flatten() {
        vals.insert(key.clone(), value(x, v, &by, file));
    }
    for (key, v) in item["fields"].as_object().into_iter().flatten() {
        if let Some(key) = own.get(key) {
            vals.insert(key.clone(), value(x, v, &by, file));
        }
    }
    // The end and the renewal come before the notice that is counted from them.
    let order = |k: &String| ["starts", "ends", "auto"].iter().position(|f| f == k).unwrap_or(3);
    let mut keys: Vec<String> = vals.keys().cloned().collect();
    keys.sort_by_key(order);
    for key in keys {
        contracts::put(x, id, &key, &vals[&key])?;
    }
    let at = dates::parse(&s(item, "created")).map_or(x.now, |d| x.now - dates::left(d, x.today) * 24 * 60 * 60 * 1000);
    x.c.execute("UPDATE contracts SET state = ?2, created = ?3, changed = ?3, sample = 1 WHERE id = ?1", (id, s(item, "state"), at))?;
    x.c.execute("UPDATE vals SET at = ?2 WHERE contract = ?1", (id, at))?;
    x.c.execute("UPDATE files SET at = ?2 WHERE contract = ?1", (id, at))?;
    x.c.execute("INSERT INTO logs (contract, at, by, what) VALUES (?1, ?2, 'me', ?3)", (id, at, x.t("srv1.log.added", &[])))?;
    Ok(id)
}

fn load(x: &Cx) -> Rpc {
    let review = "SELECT min(id) FROM reviews WHERE sample = 1";
    if count(x.c, "SELECT count(*) FROM contracts WHERE sample = 1", [])? > 0 {
        return Ok(json!({ "review": one(x.c, review, [], |r| r.get::<_, Option<i64>>(0))?.flatten() }));
    }
    let all: Value = serde_json::from_str(SAMPLE).map_err(|_| user("error.failed"))?;
    let all = solve(x, &all);
    let list = |key: &str| all[key].as_array().cloned().unwrap_or_default();
    let mut folders = vec![];
    for name in list("folders") {
        let name = name.as_str().unwrap_or_default().to_string();
        // A folder of that name may be the person's own already.
        let there = one(x.c, "SELECT id FROM folders WHERE name = ?1 AND parent IS NULL", [&name], |r| r.get(0))?;
        folders.push(match there {
            Some(id) => id,
            None => {
                let id = fields::add_folder(x, &name, None)?;
                x.c.execute("UPDATE folders SET sample = 1 WHERE id = ?1", [id])?;
                id
            }
        });
    }
    let mut own = BTreeMap::new();
    for f in list("fields") {
        let (name, scope) = (s(&f, "name"), s(&f, "scope"));
        let scope_id = f["type"].as_str().map(|t| contracts::type_by_key(x, t)).transpose()?;
        let same = fields::all(x)?.into_iter().find(|g| g.name == name && g.kind == s(&f, "kind") && g.scope == scope && g.scope_id == scope_id);
        let key = match same {
            Some(g) => g.key,
            None => {
                let options: Vec<String> = f["options"].as_array().into_iter().flatten().filter_map(|o| o.as_str().map(String::from)).collect();
                let id = fields::insert(x, &name, &s(&f, "kind"), &s(&f, "by"), &s(&f, "about"), (&scope, scope_id), &options)?;
                x.c.execute("UPDATE fields SET sample = 1 WHERE id = ?1", [id])?;
                format!("f{id}")
            }
        };
        own.insert(s(&f, "key"), key);
    }
    let mut made = BTreeMap::new();
    let mut forms_of = BTreeMap::new();
    for c in list("contracts") {
        let id = contract(x, &all, &c, &folders, &own)?;
        made.insert(s(&c, "key"), id);
        forms_of.insert(s(&c, "key"), c);
    }
    for w in list("works") {
        let Some(id) = made.get(&s(&w, "contract")).copied() else { continue };
        if w["state"] == "done" {
            works::settle_sample(x, id, &s(&w, "way"), &s(&w, "old_end"), &s(&w, "new_end"), w["ago"].as_i64().unwrap_or(0))?;
        } else {
            let c = contracts::get(x, id)?;
            let due = if c.val("auto") == "1" && !c.val("notice").is_empty() { c.val("notice") } else { c.val("ends") };
            let rule = one(x.c, "SELECT id, name FROM rules ORDER BY id LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
            works::make(x, id, "renew", rule, due)?;
        }
    }
    // What works wrote on the way does not make a sample the person's own.
    for id in made.values() {
        x.c.execute("UPDATE contracts SET sample = 1 WHERE id = ?1", [id])?;
    }
    let mut first = None;
    for mut r in list("reviews") {
        let key = s(&r, "contract");
        if let Some(c) = forms_of.get(&key).filter(|_| !r["form"].is_string()) {
            for k in ["form", "us", "party", "answers"] {
                r[k] = c[k].clone();
            }
        }
        r["answers"] = answers(&all, &r);
        r["contract"] = json!(made.get(&key));
        let id = review::sample(x, &r)?;
        first = first.or(Some(id));
    }
    for mut d in list("drafts") {
        d["answers"] = answers(&all, &d);
        drafts::sample(x, &d)?;
    }
    let e = &all["event"];
    if e["name"].is_string() {
        alerts::add_event(x, &s(e, "name"), &s(e, "date"), e["days"].as_i64().unwrap_or(7), true)?;
    }
    Ok(json!({ "review": first }))
}

/// What the person made their own stays, with the folder and the fields it uses.
fn clear(x: &Cx) -> Rpc {
    let ids: Vec<i64> = rows(x.c, "SELECT id FROM contracts WHERE sample = 1", [], |r| r.get(0))?;
    let n = contracts::remove(x, &ids)?;
    for table in ["reviews", "drafts", "alerts"] {
        x.c.execute(&format!("DELETE FROM {table} WHERE sample = 1"), [])?;
    }
    for id in rows(x.c, "SELECT id FROM fields WHERE sample = 1", [], |r| r.get::<_, i64>(0))? {
        if count(x.c, "SELECT count(*) FROM vals WHERE key = 'f' || ?1", [id])? == 0 {
            fields::drop_field(x, id)?;
        }
    }
    let used = "SELECT (SELECT count(*) FROM contracts WHERE folder = ?1) + (SELECT count(*) FROM folders WHERE parent = ?1) + (SELECT count(*) FROM fields WHERE scope = 'folder' AND scope_id = ?1)";
    for id in rows(x.c, "SELECT id FROM folders WHERE sample = 1", [], |r| r.get::<_, i64>(0))? {
        if count(x.c, used, [id])? == 0 {
            fields::drop_folder(x, id)?;
        }
    }
    x.c.execute("UPDATE folders SET sample = 0", [])?;
    x.c.execute("UPDATE fields SET sample = 0", [])?;
    Ok(json!({ "n": n }))
}

pub fn call(x: &Cx, name: &str) -> Rpc {
    if name == "sample.load" { load(x) } else { clear(x) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contracts::tests::{app, made};

    #[test]
    fn counts_the_days_of_the_sample() {
        let today = dates::parse("2026-12-30").unwrap();
        for (text, want) in [
            ("@0", "2026-12-30"), ("@-359", "2026-01-05"), ("@5+2m-12m+1", "2026-03-05"), ("@m0", "2026-12-01"), ("@m0+4", "2026-12-05"), ("@m0+99", "2026-12-31"),
            ("@m0+12m-1", "2027-11-30"), ("@m1>@20", "2027-01-19"), ("@6<@m0+99", "2026-12-31"), ("@m1-24m+1>@20-24m+1", "2025-01-20"),
        ] {
            assert_eq!(day(today, text).as_deref(), Some(want), "{text}");
        }
        assert_eq!([day(today, "@"), day(today, "@x"), day(today, "@+")], [Some("2026-12-30".into()), None, None]);
    }

    /// The numbers the sample promises, on whatever day this runs.
    #[test]
    fn fills_the_screens_in_every_language() {
        for lang in LANGS {
            let a = app(lang);
            let first = a.call("sample.load", &json!({})).unwrap()["review"].clone();
            assert!(first.is_i64());
            assert_eq!(a.call("sample.load", &json!({})).unwrap()["review"], first);
            let s = a.call("state", &json!({})).unwrap();
            assert_eq!((&s["sample"], &s["wait"], &s["works"], &s["reviews"], &s["drafts"], s["folders"].as_array().unwrap().len()), (&json!(14), &json!(2), &json!(3), &json!(2), &json!(2), 4));
            let h = a.call("home", &json!({})).unwrap();
            assert_eq!((&h["all"], &h["signed"], &h["ended"], &h["sample_review"]), (&json!(12), &json!(2), &json!(1), &first), "{h}");
            let near = |n: i64| h["soon"].as_array().unwrap().iter().filter(|r| r["dleft"].as_i64().unwrap() <= n).count();
            // On the first day of a month fewer end within 30 days.
            assert!(near(7) == 1 && (1..=3).contains(&near(30)), "{h}");
            let mut parties = a.call("parties", &json!({})).unwrap()["rows"].as_array().unwrap().len();
            let list = |state: &str| a.call("contracts.list", &json!({ "state": state, "size": 100 })).unwrap()["rows"].as_array().unwrap().clone();
            let (ok, wait) = (list("ok"), list("wait"));
            parties = parties.max(ok.iter().chain(&wait).map(|c| c["vals"]["party"]["value"].to_string()).collect::<std::collections::BTreeSet<_>>().len());
            assert_eq!((parties, wait.len()), (9, 2));
            assert_eq!(ok.iter().filter(|c| c["vals"]["auto"]["value"] == "1").count(), 6);
            assert!(ok.iter().all(|c| c["sample"] == true));
            // What the model is said to have read leads to its place in the paper.
            for c in &ok {
                for (key, v) in c["vals"].as_object().unwrap() {
                    if v["quote"] != "" {
                        let at = a.call("files.find", &json!({ "id": v["file"], "quote": v["quote"] })).unwrap();
                        assert!(!at["at"].as_array().unwrap().is_empty(), "{lang} {} {key}", c["name"]);
                    }
                }
            }
        }
    }

    #[test]
    fn what_was_changed_stays_when_the_sample_goes() {
        let a = app("ko");
        made(&a, "내 계약", &[]);
        a.call("sample.load", &json!({})).unwrap();
        let rows = a.call("contracts.list", &json!({ "state": "ok", "size": 100, "sort": [{ "key": "no", "dir": "up" }] })).unwrap()["rows"].clone();
        let design = rows.as_array().unwrap().iter().find(|r| r["vals"].as_object().unwrap().len() > 8 && r["type"] == 2).unwrap().clone();
        let set = a.call("contracts.set", &json!({ "id": design["id"], "key": "party", "value": "내 거래처" })).unwrap();
        assert_eq!(set["contract"]["sample"], false);
        assert_eq!(a.call("sample.clear", &json!({})).unwrap()["n"], 13);
        let s = a.call("state", &json!({})).unwrap();
        assert_eq!((&s["sample"], &s["works"].as_u64().is_some_and(|n| n <= 1), &s["reviews"], &s["drafts"]), (&json!(0), &true, &json!(0), &json!(0)));
        // The folder and the fields it uses stay with it.
        assert_eq!((s["folders"].as_array().unwrap().len(), s["fields"].as_array().unwrap().len()), (2, 10));
        assert_eq!(a.call("contracts.list", &json!({ "state": "ok" })).unwrap()["total"], 2);
        a.call("contracts.delete", &json!({ "ids": [design["id"]] })).unwrap();
        a.call("sample.load", &json!({})).unwrap();
        assert_eq!(a.call("sample.clear", &json!({})).unwrap()["n"], 14);
        assert_eq!(a.call("state", &json!({})).unwrap()["wait"], 0);
    }
}
