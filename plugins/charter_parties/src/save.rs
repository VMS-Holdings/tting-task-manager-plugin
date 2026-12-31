//! Changes to a charter. Only what somebody changed is sent, with what stood there when they began: other changes stay, and the
//! same field changed twice is asked about.
use crate::doc::{self, Bad, Spot, fit, get, put, rows, spot, text};
use crate::store::{self, New, Rec, said};
use crate::view::{self, first_status, steps};
use crate::{check, clock, period, tasks};
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, Env, db};

const NUMBER: usize = 60;

/// Who changes something, and in which language the record is written.
#[derive(Clone)]
pub struct By {
    env: Env,
    pub who: &'static str,
}

impl By {
    pub fn new(app: &App, who: &'static str) -> Self {
        By { env: app.env(), who }
    }

    pub fn t(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.env.texts.t(&self.env.lang, key, vars)
    }

    pub fn status(&self, status: &str) -> String {
        self.t(&format!("status.{status}"), &[])
    }

    pub fn note(&self, c: &Connection, id: i64, what: &str, was: &str, now: &str) -> Out<()> {
        store::note(c, id, self.who, what, was, now)
    }
}

pub fn refused(bad: &[Bad]) -> Value {
    json!({ "bad": bad.iter().map(Bad::json).collect::<Vec<_>>(), "view": null })
}

/// The view after a change that was stored at once, with the call that takes it back.
pub fn with_undo(c: &Connection, id: i64, undo: Value) -> Rpc {
    let mut v = view::of(c, id)?;
    v["undo"] = undo;
    Ok(v)
}

pub fn kind_side(args: &Value) -> Out<(String, String)> {
    let (kind, side) = (s(args, "kind"), s(args, "side"));
    if matches!(kind.as_str(), "tc" | "voyage" | "coa") && matches!(side.as_str(), "in" | "out") { Ok((kind, side)) } else { Err(user("error.failed")) }
}

/// The status that goes with the times that were written.
fn settle(status: &str, doc: &Value) -> &'static str {
    let act = |port: &str| !doc[port]["act"].is_null();
    match (act("delivery"), act("redelivery"), status) {
        (true, true, _) => "redelivered",
        (true, false, _) => "delivered",
        (_, _, "subjects") => "subjects",
        _ => "fixed",
    }
}

/// A date the person wrote is theirs, and one they took away follows the terms again.
fn mark_own(doc: &mut Value, at: &Spot, given: &Value, set: &[Value]) {
    let told = |name: String| set.iter().any(|x| x["at"] == *name);
    match at {
        Spot::Part("period", key @ ("first" | "last")) => {
            if !told(format!("period/{key}_lock")) {
                doc["period"][format!("{key}_lock")] = json!(!doc["period"][*key].is_null());
            }
        }
        Spot::Cell(list @ ("hire" | "extensions"), id, key @ ("from" | "to" | "start" | "end")) => {
            if !told(format!("{list}/{id}/own_{key}")) {
                own(doc, list, id, |r| r[format!("own_{key}")] = json!(!r[*key].is_null()));
            }
        }
        Spot::Row(list @ ("hire" | "extensions"), id) | Spot::Cell(list @ ("hire" | "extensions"), id, _) if given.is_object() => {
            for key in ["from", "to", "start", "end"].into_iter().filter(|k| given[format!("own_{k}")].is_null() && !given[*k].is_null()) {
                own(doc, list, id, |r| r[format!("own_{key}")] = json!(true));
            }
        }
        _ => {}
    }
}

fn own(doc: &mut Value, list: &str, id: &str, change: impl FnOnce(&mut Value)) {
    if let Some(r) = doc[list].as_array_mut().and_then(|a| a.iter_mut().find(|r| r["id"] == *id)) {
        change(r);
    }
}

/// What follows from a change without being part of it.
fn tidy(kind: &str, was: &Value, doc: &mut Value, coa: Option<&Value>) {
    if kind != "tc" {
        if doc["max"].as_str().and_then(crate::num::dec).is_some_and(crate::num::Frac::is_zero) {
            doc["max"] = Value::Null;
        }
        // Freight of its own begins as what the contract of affreightment says now.
        if was["use_coa"] == true && doc["use_coa"] == false && rows(doc, "freight").is_empty() && let Some(coa) = coa {
            doc["freight"] = coa["freight"].clone();
        }
        return;
    }
    // The end of an option that was written by hand gives its length in days.
    let exts = period::options(doc, period::span(doc).start);
    for x in exts {
        let Some((a, b)) = x.start.zip(x.end).filter(|(a, b)| a < b) else { continue };
        let old = doc::find(was, "extensions", &x.id);
        own(doc, "extensions", &x.id, |r| {
            if r["own_end"] == true && old.is_none_or(|o| o["end"] != r["end"] || o["own_end"] != true) {
                r["n"] = json!(period::days(a, b).text(period::DAYS));
                r["unit"] = json!("day");
            }
        });
    }
    // Days that no longer follow stay as they are now.
    let span = period::span(was);
    for port in ["delivery", "redelivery"] {
        let (before, now) = (text(&was["follow"], port).to_string(), text(&doc["follow"], port).to_string());
        if before == now || before.is_empty() {
            continue;
        }
        let ids: Vec<String> = rows(doc, "notices").iter().filter(|r| r["at"] == *port && r["sent"].is_null() && !r["days"].is_null()).map(|r| text(r, "id").to_string()).collect();
        for id in ids {
            let day = if now == "off" { doc::find(was, "notices", &id).and_then(|r| period::notice(was, &span, r).0) } else { None };
            own(doc, "notices", &id, |r| r["date"] = json!(day));
        }
    }
}

pub fn save(c: &Connection, args: &Value, by: &By) -> Rpc {
    let Some(id) = args["id"].as_i64() else { return create(c, args, by) };
    let Some(r) = store::get(c, id)? else { return Ok(json!({ "gone": true })) };
    if r.dead() {
        return Err(user("error.cancelled"));
    }
    let empty = vec![];
    let set = args["set"].as_array().unwrap_or(&empty);
    let mut doc = r.doc.clone();
    let mut bad = vec![];
    let mut conflicts = vec![];
    let mut notes = vec![];
    for x in set {
        let at = x["at"].as_str().unwrap_or_default();
        let Some(spot) = spot(&r.kind, at).filter(|p| *p != Spot::Whole) else { return Err(user("error.failed")) };
        let before = get(&r.doc, &spot);
        let there = before.is_some() || get(&doc, &spot).is_some() || matches!(spot, Spot::Add(_));
        let mine = if matches!(spot, Spot::Row(..)) && x["value"].is_null() { Value::Null } else { fit(&r.kind, &spot, &x["value"], at, &mut bad) };
        if !there {
            // A row somebody else removed: removing it again is no conflict.
            if !mine.is_null() || !matches!(spot, Spot::Row(..)) {
                conflicts.push(json!({ "at": at, "now": null, "mine": mine }));
            }
            continue;
        }
        if let Some(now) = &before && now != &mine {
            // Where rows stand is nobody's to lose: a row added meanwhile keeps its place behind.
            let old = x.get("old").filter(|_| !matches!(spot, Spot::Order(_))).map(|old| fit(&r.kind, &spot, old, at, &mut vec![]));
            if old.is_some_and(|old| old != *now) {
                conflicts.push(json!({ "at": at, "now": now, "mine": mine }));
                continue;
            }
        }
        if before.as_ref() == Some(&mine) {
            continue;
        }
        if r.locked() && agreed(&spot) {
            return Err(user("error.locked"));
        }
        if exercised(&r.doc, &spot, &mine) {
            return Err(user("error.option_kept"));
        }
        let was = before.clone().unwrap_or_default();
        let added = put(&r.kind, &mut doc, &spot, mine, &mut bad);
        let at = added.as_ref().map_or_else(|| at.to_string(), |id| at.replace('+', id));
        if let Some(spot) = doc::spot(&r.kind, &at) {
            mark_own(&mut doc, &spot, &x["value"], set);
            notes.push((if x["read"] == true { "read" } else { by.who }, at.clone(), was, get(&doc, &spot).unwrap_or_default()));
        }
    }
    if !conflicts.is_empty() {
        return Ok(json!({ "conflict": conflicts, "gone": false, "view": view::build(c, &r)? }));
    }
    let coa = r.coa.map_or(Ok(None), |id| store::get(c, id))?;
    tidy(&r.kind, &r.doc, &mut doc, coa.as_ref().map(|x| &x.doc));
    let real = r.template.is_none();
    bad.extend(check::all(&r.kind, &doc, real));
    if real && r.status == "subjects" && !doc["delivery"]["act"].is_null() && args["fix"] != true {
        bad.push(Bad::new("delivery/act", "subjects"));
    }
    if !bad.is_empty() {
        return Ok(refused(&bad));
    }
    check::limits(&store::settings(c)?, &r.kind, &doc)?;
    if doc["currency"] != r.doc["currency"] && !store::marks(c, id)?.is_empty() {
        return Err(user("error.currency_kept"));
    }
    let side = args["side"].as_str().filter(|s| matches!(*s, "in" | "out")).unwrap_or(&r.side).to_string();
    if side != r.side {
        if r.locked() {
            return Err(user("error.locked"));
        }
        let word = |side: &str| by.t(&format!("side.{}_{side}", r.kind), &[]);
        by.note(c, id, "side", &word(&r.side), &word(&side))?;
    }
    let no = number(c, &args["no"], Some(id))?.unwrap_or_else(|| r.no.clone());
    let status = if real && r.kind == "tc" { settle(if args["fix"] == true { "fixed" } else { &r.status }, &doc).to_string() } else { r.status.clone() };
    if no != r.no {
        store::take_number(c, &no, id)?;
        by.note(c, id, "no", &r.no, &no)?;
    }
    for (who, at, was, now) in &notes {
        store::note(c, id, who, at, &said(was), &said(now))?;
    }
    if status != r.status {
        by.note(c, id, "status", &by.status(&r.status), &by.status(&status))?;
    }
    store::trim_log(c, id)?;
    if r.kind == "coa" && args["noms_too"] == true && doc["noms"] != r.doc["noms"] {
        tasks::follow(c, &r.doc, &doc, &store::liftings(c, id)?)?;
    }
    if !notes.is_empty() || no != r.no || status != r.status || side != r.side || doc != r.doc {
        store::update(c, &Rec { doc, no, status, side, ..r })?;
    }
    view::of(c, id)
}

/// Whether a change would part an exercised extension from the row of hire it made.
fn exercised(doc: &Value, at: &Spot, new: &Value) -> bool {
    const HELD: &[&str] = &["n", "unit", "rate", "rate_unit", "start", "end", "own_start", "own_end", "state"];
    let used = |id: &str| doc::find(doc, "extensions", id).filter(|x| x["state"] == "used");
    match at {
        Spot::Row("extensions", id) => used(id).is_some_and(|x| new.is_null() || HELD.iter().any(|k| x[*k] != new[*k])),
        Spot::Cell("extensions", id, key) => HELD.contains(key) && used(id).is_some(),
        _ => false,
    }
}

/// The narrowed laycan is agreed on after the rest.
fn agreed(at: &Spot) -> bool {
    let name = match at {
        Spot::Part("laycan", "narrow_from" | "narrow_to") => return false,
        Spot::Field(n) | Spot::Part(n, _) | Spot::Row(n, _) | Spot::Cell(n, ..) | Spot::Add(n) | Spot::Order(n) => n,
        Spot::Whole => return true,
    };
    view::AGREED.contains(name)
}

/// The number a person gave. None: they gave none.
fn number(c: &Connection, given: &Value, id: Option<i64>) -> Out<Option<String>> {
    let no: String = given.as_str().unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).take(NUMBER).collect();
    if no.is_empty() {
        return Ok(None);
    }
    if store::number_free(c, &no, id)? { Ok(Some(no)) } else { Err(user("error.number_used")) }
}

fn create(c: &Connection, args: &Value, by: &By) -> Rpc {
    let (kind, side) = kind_side(args)?;
    let settings = store::settings(c)?;
    let mut doc = view::blank(&settings, &kind);
    let mut bad = vec![];
    let empty = vec![];
    let set = args["set"].as_array().unwrap_or(&empty);
    for x in set {
        let at = x["at"].as_str().unwrap_or_default();
        let Some(spot) = spot(&kind, at) else { return Err(user("error.failed")) };
        if spot == Spot::Whole {
            doc = doc::whole(&kind, &x["value"], &mut bad);
            own_dates(&mut doc, &x["value"]);
            continue;
        }
        let v = fit(&kind, &spot, &x["value"], at, &mut bad);
        let added = put(&kind, &mut doc, &spot, v, &mut bad);
        let at = added.map_or_else(|| at.to_string(), |id| at.replace('+', &id));
        if let Some(spot) = doc::spot(&kind, &at) {
            mark_own(&mut doc, &spot, &x["value"], set);
        }
    }
    let blank = view::blank(&settings, &kind);
    tidy(&kind, &blank, &mut doc, None);
    let template = args["template"].as_str().map(str::trim).filter(|t| !t.is_empty());
    bad.extend(check::all(&kind, &doc, template.is_none()));
    if kind == "tc" && !doc["delivery"]["act"].is_null() && args["fix"] != true {
        bad.push(Bad::new("delivery/act", "subjects"));
    }
    if !bad.is_empty() {
        return Ok(refused(&bad));
    }
    check::limits(&settings, &kind, &doc)?;
    let who = if text(&doc, "source").is_empty() { by.who } else { "read" };
    let id = if let Some(name) = template {
        store::insert(c, &New { kind: &kind, side: &side, no: "", status: first_status(&kind), template: Some(name), coa: None, firm: true, sample: false, doc: &doc })?
    } else {
        let no = match number(c, &args["no"], None)? {
            Some(no) => no,
            None => store::next_number(c, &kind, &side, text(&doc, "vessel"))?,
        };
        let status = if kind == "tc" { settle(if args["fix"] == true { "fixed" } else { "subjects" }, &doc) } else { first_status(&kind) };
        store::insert(c, &New { kind: &kind, side: &side, no: &no, status, template: None, coa: None, firm: true, sample: false, doc: &doc })?
    };
    let r = store::need(c, id)?;
    store::note(c, id, who, "status", "", &by.status(&r.status))?;
    db::bump(c)?;
    view::of(c, id)
}

/// Own dates of rows that came as a whole charter.
fn own_dates(doc: &mut Value, given: &Value) {
    for (list, keys) in [("hire", ["from", "to"]), ("extensions", ["start", "end"])] {
        for (r, g) in doc[list].as_array_mut().into_iter().flatten().zip(given[list].as_array().into_iter().flatten()) {
            for key in keys.into_iter().filter(|k| g[format!("own_{k}")].is_null() && !g[*k].is_null()) {
                r[format!("own_{key}")] = json!(true);
            }
        }
    }
    for key in ["first", "last"] {
        if given["period"][format!("{key}_lock")].is_null() && !given["period"][key].is_null() {
            doc["period"][format!("{key}_lock")] = json!(true);
        }
    }
}

// ---------- status ----------
/// Why a charter cannot get this status by hand.
fn status_bad(r: &Rec, status: &str) -> Option<Bad> {
    if r.kind != "tc" {
        return None;
    }
    let act = |port: &str| !r.doc[port]["act"].is_null();
    match status {
        "delivered" if !act("delivery") => Some(Bad::new("delivery/act", "need_act")),
        "redelivered" if !act("redelivery") => Some(Bad::new("redelivery/act", "need_act")),
        "subjects" | "fixed" if act("delivery") => Some(Bad::new("delivery/act", "clear_act")),
        "delivered" if act("redelivery") => Some(Bad::new("redelivery/act", "clear_act")),
        _ => None,
    }
}

pub fn set_status(c: &Connection, id: i64, status: &str, too: bool, back: &Value, by: &By) -> Rpc {
    let r = store::alive(c, id)?;
    if !steps(&r.kind).contains(&status) || r.template.is_some() {
        return Err(user("error.status_kind"));
    }
    if let Some(bad) = status_bad(&r, status) {
        return Ok(refused(&[bad]));
    }
    let mut changed = vec![];
    if r.kind == "coa" {
        let given = |l: &Rec| back.as_array().into_iter().flatten().find(|b| b["id"] == l.id).and_then(|b| b["status"].as_str());
        for l in store::liftings(c, id)?.into_iter().filter(|l| !l.dead()) {
            let to = match given(&l) {
                Some(old) if view::VOYAGE.contains(&old) => old.to_string(),
                None if too && status == "confirmed" && !crate::cargo::settled(&l.status) => "confirmed".into(),
                _ => continue,
            };
            changed.push(json!({ "id": l.id, "status": l.status }));
            move_to(c, l, &to, by)?;
        }
    }
    let was = r.status.clone();
    move_to(c, r, status, by)?;
    with_undo(c, id, json!({ "method": "status", "args": { "id": id, "status": was, "back": changed } }))
}

fn move_to(c: &Connection, r: Rec, status: &str, by: &By) -> Out<()> {
    if r.status == status {
        return Ok(());
    }
    by.note(c, r.id, "status", &by.status(&r.status), &by.status(status))?;
    store::update(c, &Rec { status: status.into(), ..r })
}

pub fn cancel(c: &Connection, id: i64, status: &str, too: bool, by: &By) -> Rpc {
    let r = store::alive(c, id)?;
    if r.template.is_some() || !(status == "cancelled" || (status == "withdrawn" && r.kind == "voyage")) {
        return Err(user("error.status_kind"));
    }
    if r.kind == "coa" && too {
        for l in store::liftings(c, id)?.into_iter().filter(|l| !l.dead() && !crate::cargo::settled(&l.status)) {
            move_to(c, l, "cancelled", by)?;
        }
    }
    move_to(c, r, status, by)?;
    view::of(c, id)
}

/// Whether the liftings of the charters go too; those that stay get the freight they used.
pub fn delete(c: &Connection, ids: &[i64], too: bool) -> Out<usize> {
    let mut all = vec![];
    for id in ids {
        let Some(r) = store::get(c, *id)? else { continue };
        if r.template.is_some() {
            continue;
        }
        all.push(r.id);
        if r.kind != "coa" {
            continue;
        }
        for mut l in store::liftings(c, r.id)?.into_iter().filter(|l| !ids.contains(&l.id)) {
            if too {
                all.push(l.id);
            } else if l.doc["use_coa"] == true {
                l.doc["freight"] = r.doc["freight"].clone();
                l.doc["use_coa"] = json!(false);
                store::update(c, &l)?;
            }
        }
    }
    store::delete(c, &all)?;
    Ok(all.len())
}

pub fn about(c: &Connection, ids: &[i64]) -> Rpc {
    let (mut no, mut n, mut turns, mut notices, mut files, mut lifts) = (Value::Null, 0, 0, 0, 0, 0);
    for id in ids {
        let Some(r) = store::get(c, *id)? else { continue };
        n += 1;
        if no.is_null() {
            no = json!(r.no);
        }
        turns += db::count(c, "SELECT count(*) FROM turns WHERE contract = ?1", [id])?;
        files += db::count(c, "SELECT count(*) FROM files WHERE contract = ?1", [id])?;
        lifts += db::count(c, "SELECT count(*) FROM contracts WHERE coa = ?1 AND template IS NULL", [id])?;
        notices += rows(&r.doc, "notices").len();
    }
    Ok(json!({ "n": n, "no": no, "turns": turns, "notices": notices, "files": files, "liftings": lifts }))
}

pub fn bulk(c: &Connection, args: &Value, by: &By) -> Rpc {
    let mut skipped = vec![];
    let mut back = vec![];
    let changes: Vec<(i64, &Value)> = match args["back"].as_array() {
        Some(rows) => rows.iter().filter_map(|b| b["id"].as_i64().map(|id| (id, b))).collect(),
        None => ids(args).into_iter().map(|id| (id, &args["set"])).collect(),
    };
    for (id, set) in changes {
        let Some(r) = store::get(c, id)?.filter(|r| r.template.is_none()) else {
            skipped.push(json!({ "no": "", "key": "error.gone" }));
            continue;
        };
        let status = set["status"].as_str().unwrap_or(&r.status).to_string();
        let why = if r.dead() {
            Some("error.cancelled")
        } else if status != r.status && r.locked() && args["back"].is_null() {
            Some("error.locked")
        } else if !steps(&r.kind).contains(&status.as_str()) || (status != r.status && status_bad(&r, &status).is_some()) {
            Some("error.status_kind")
        } else {
            None
        };
        if let Some(key) = why {
            skipped.push(json!({ "id": id, "no": r.no, "key": key }));
            continue;
        }
        let mut doc = r.doc.clone();
        let mut old = json!({ "id": id, "status": r.status });
        for key in ["coordinator", "area"] {
            if let Some(ty) = doc::field(&r.kind, key).filter(|_| set[key].is_string()) {
                old[key] = doc[key].clone();
                doc[key] = doc::clean(ty, &set[key], key, &mut vec![]);
                if doc[key] != r.doc[key] {
                    by.note(c, id, key, &said(&r.doc[key]), &said(&doc[key]))?;
                }
            }
        }
        if status != r.status {
            by.note(c, id, "status", &by.status(&r.status), &by.status(&status))?;
        }
        store::update(c, &Rec { doc, status, ..r })?;
        back.push(old);
    }
    Ok(json!({ "n": back.len(), "skipped": skipped, "undo": { "method": "bulk", "args": { "back": back } } }))
}

pub fn ids(args: &Value) -> Vec<i64> {
    let mut all: Vec<i64> = args["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
    all.sort_unstable();
    all.dedup();
    all
}

// ---------- what is stored at once ----------
/// The laycan as the person saw it when they said it is fine.
pub fn laycan_key(doc: &Value) -> String {
    let (a, b) = crate::cargo::laycan(doc);
    format!("{}|{}", a.map(clock::show).unwrap_or_default(), b.map(clock::show).unwrap_or_default())
}

pub fn laycan_ok(c: &Connection, id: i64, on: bool) -> Rpc {
    let r = store::alive(c, id)?;
    let key = on.then(|| laycan_key(&r.doc));
    store::update(c, &Rec { laycan_ok: key, ..r })?;
    with_undo(c, id, json!({ "method": "laycan.ok", "args": { "id": id, "on": !on } }))
}

/// Changes terms outside the form. `change` gives the new terms, or what to say instead.
pub fn at_once(c: &Connection, id: i64, by: &By, notes: &[(String, String, String)], undo: Value, change: impl FnOnce(&Rec) -> Out<Value>) -> Rpc {
    let r = store::alive(c, id)?;
    let doc = change(&r)?;
    let bad = check::all(&r.kind, &doc, r.template.is_none());
    if !bad.is_empty() {
        return Ok(refused(&bad));
    }
    check::limits(&store::settings(c)?, &r.kind, &doc)?;
    for (what, was, now) in notes {
        by.note(c, id, what, was, now)?;
    }
    store::update(c, &Rec { doc, ..r })?;
    with_undo(c, id, undo)
}

/// `20/10/5` as days. None: something in it is not a number of days.
pub fn notice_days(text: &str) -> Option<Vec<i64>> {
    let mut all = vec![];
    for part in text.split(|c: char| c == '/' || c == ',' || c == '、' || c.is_whitespace()).filter(|p| !p.is_empty()) {
        let n = part.parse::<i64>().ok().filter(|n| (0..=365).contains(n) && part.bytes().all(|b| b.is_ascii_digit()))?;
        if !all.contains(&n) {
            all.push(n);
        }
    }
    (!all.is_empty()).then_some(all)
}

/// Who borrows the ship tells when it comes back, and hears when it comes.
pub fn sends(side: &str, at: &str) -> bool {
    (side == "in") == (at == "redelivery")
}

pub fn make_notices(c: &Connection, id: i64, at: &str, text: &str, send: Option<bool>, by: &By) -> Rpc {
    let r = store::alive(c, id)?;
    if r.kind != "tc" || !["delivery", "redelivery"].contains(&at) {
        return Err(user("error.failed"));
    }
    let days = notice_days(text).ok_or_else(|| user("error.notice_text"))?;
    let new: Vec<i64> = days.into_iter().filter(|n| rows(&r.doc, "notices").iter().all(|x| x["at"] != *at || x["days"] != *n)).collect();
    if new.is_empty() {
        return Ok(refused(&[Bad::new("notices", "same_days")]));
    }
    let mut doc = r.doc.clone();
    let mut added = vec![];
    for n in &new {
        let row = json!({ "at": at, "days": n, "send": send.unwrap_or_else(|| sends(&r.side, at)) });
        if let Some(id) = put("tc", &mut doc, &Spot::Add("notices"), row, &mut vec![]) {
            added.push(id);
        }
    }
    let undo = json!({ "method": "save", "args": { "id": id, "set": added.iter().map(|id| json!({ "at": format!("notices/{id}"), "value": null })).collect::<Vec<_>>() } });
    let said = new.iter().map(i64::to_string).collect::<Vec<_>>().join("/");
    at_once(c, id, by, &[("notices".into(), String::new(), said)], undo, |_| Ok(doc))
}

pub fn notice_sent(c: &Connection, id: i64, notice: &str, on: bool, by: &By) -> Rpc {
    let r = store::alive(c, id)?;
    let span = period::span(&r.doc);
    let row = doc::find(&r.doc, "notices", notice).ok_or_else(|| user("error.row_gone"))?;
    let day = period::notice(&r.doc, &span, row).0;
    let follows = !row["days"].is_null() && text(&r.doc["follow"], text(row, "at")) != "off";
    let sent = on.then(|| clock::show_day(clock::today()));
    let mut doc = r.doc.clone();
    own(&mut doc, "notices", notice, |x| {
        x["sent"] = json!(sent);
        if on {
            x["date"] = json!(day);
        } else if follows {
            x["date"] = Value::Null;
        }
    });
    let notes = [(format!("notices/{notice}/sent"), said(&row["sent"]), sent.clone().unwrap_or_default())];
    at_once(c, id, by, &notes, json!({ "method": "notice.sent", "args": { "id": id, "notice": notice, "on": !on } }), |_| Ok(doc))
}
