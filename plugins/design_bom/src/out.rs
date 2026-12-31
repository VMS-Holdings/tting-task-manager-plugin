//! Suppliers, what was sent to them, and what they answered as the person wrote it down.
use crate::app::{Cx, no};
use crate::history::{self, About, Tab, log, stale, touch};
use crate::model::{self, Briefs, day_arg, id, item, on, rows};
use crate::{docs, sheet, words};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};

const REPLY_DAYS: i64 = 7;

// ---------- where a supplier stands ----------
/// One item in a delivery that was sent.
#[derive(Clone, Debug)]
pub struct Sent {
    pub line: i64,
    pub delivery: i64,
    pub rel: i64,
    pub rev: String,
    pub status: String,
    pub due: Option<String>,
    pub day: String,
    pub opened: bool,
    pub confirmed: bool,
}

#[derive(Debug, PartialEq)]
pub struct Standing {
    pub state: &'static str,
    /// The delivery that decides it.
    pub at: Option<usize>,
    pub days_late: i64,
}

/// Where a supplier stands with an item whose last released version is `rev` in `status`. `sent` is in the order of sending.
pub fn standing(rev: &str, status: &str, sent: &[Sent], today: &str) -> Standing {
    let latest = |x: &&Sent| x.rev == rev && x.status == status;
    // A document change sends the same version again: what counts is the newest content that was sent.
    let newest = sent.iter().filter(latest).map(|x| x.rel).max();
    let mine = || sent.iter().enumerate().filter(|(_, x)| Some(x.rel) == newest);
    let Some((last, x)) = mine().next_back() else {
        return Standing { state: if sent.is_empty() { "none" } else { "old" }, at: sent.len().checked_sub(1), days_late: 0 };
    };
    if let Some((at, _)) = mine().rfind(|(_, x)| x.confirmed) {
        return Standing { state: "latest", at: Some(at), days_late: 0 };
    }
    let late = x.due.as_deref().map_or(0, |due| model::days_between(due, today)).max(0);
    let state = if late > 0 {
        "late"
    } else if mine().any(|(_, x)| x.opened) {
        "opened"
    } else {
        "waiting"
    };
    Standing { state, at: Some(last), days_late: late }
}

/// States that wait for the person, the most pressing first.
const PRESSING: [&str; 4] = ["late", "old", "waiting", "opened"];

type Key = (i64, i64);

/// Everything sent, by item and supplier.
fn all_sent(cx: &Cx, part: Option<i64>, supplier: Option<i64>) -> Out<BTreeMap<Key, Vec<Sent>>> {
    let sql = "SELECT l.item, d.supplier, l.id, d.id, l.rel, r.rev, r.status, d.reply_due, max(x.day),
               EXISTS (SELECT 1 FROM acks a WHERE a.line = l.id AND a.undone IS NULL),
               EXISTS (SELECT 1 FROM acks a WHERE a.line = l.id AND a.undone IS NULL AND a.kind = 'confirmed')
               FROM delivery_lines l JOIN deliveries d ON d.id = l.delivery JOIN releases r ON r.id = l.rel JOIN sends x ON x.delivery = d.id
               WHERE (?1 IS NULL OR l.item = ?1) AND (?2 IS NULL OR d.supplier = ?2) GROUP BY l.id ORDER BY min(x.id)";
    let found: Vec<(Key, Sent)> = db::all(cx.c, sql, (part, supplier), |r| {
        let sent = Sent {
            line: r.get(2)?,
            delivery: r.get(3)?,
            rel: r.get(4)?,
            rev: r.get(5)?,
            status: r.get(6)?,
            due: r.get(7)?,
            day: r.get(8)?,
            opened: r.get(9)?,
            confirmed: r.get(10)?,
        };
        Ok(((r.get(0)?, r.get(1)?), sent))
    })?;
    let mut out: BTreeMap<Key, Vec<Sent>> = BTreeMap::new();
    for (key, sent) in found {
        out.entry(key).or_default().push(sent);
    }
    Ok(out)
}

fn stopped(cx: &Cx) -> Out<HashSet<Key>> {
    Ok(db::all(cx.c, "SELECT item, supplier FROM stopped", [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect())
}

fn pair_json(cx: &Cx, who: (i64, &str), b: &Value, sent: &[Sent], stopped: bool) -> Value {
    let (rev, status) = (s(&b["last"], "rev"), s(&b["last"], "status"));
    let st = standing(&rev, &status, sent, &cx.today);
    let x = st.at.map(|i| &sent[i]);
    json!({ "supplier": who.0, "supplier_name": who.1, "item": b, "rev": rev, "state": st.state, "sent_rev": x.map(|x| &x.rev), "sent_day": x.map(|x| &x.day),
        "reply_due": x.and_then(|x| x.due.as_ref()), "days_late": st.days_late, "delivery": x.map(|x| x.delivery), "line": x.map(|x| x.line),
        "stopped": stopped, "obsolete": status == "old" })
}

fn active(cx: &Cx) -> Out<Vec<(i64, String)>> {
    Ok(db::all(cx.c, "SELECT id, name FROM suppliers WHERE ended = 0 ORDER BY id", [], |r| Ok((r.get(0)?, r.get(1)?)))?)
}

/// Pairs that wait for the person, the most pressing first.
pub fn pressing(cx: &Cx) -> Out<Vec<Value>> {
    let (briefs, off, who) = (Briefs::new(cx), stopped(cx)?, active(cx)?);
    let mut out = vec![];
    for ((part, supplier), sent) in all_sent(cx, None, None)? {
        let Some((_, name)) = who.iter().find(|x| x.0 == supplier).filter(|_| !off.contains(&(part, supplier))) else { continue };
        let p = pair_json(cx, (supplier, name), &briefs.get(part)?, &sent, false);
        if let Some(rank) = PRESSING.iter().position(|x| p["state"] == *x) {
            out.push((rank, -p["days_late"].as_i64().unwrap_or(0), p));
        }
    }
    out.sort_by_key(|x| (x.0, x.1));
    Ok(out.into_iter().map(|x| x.2).collect())
}

pub fn board(cx: &Cx, a: &Value) -> Rpc {
    let (briefs, off, who) = (Briefs::new(cx), stopped(cx)?, active(cx)?);
    let sent = all_sent(cx, a["item"].as_i64(), None)?;
    let mut parts: Vec<i64> = sent.keys().map(|k| k.0).collect();
    parts.dedup();
    let mut out = vec![];
    for part in parts {
        let b = briefs.get(part)?;
        let one = |(id, name): &(i64, String)| pair_json(cx, (*id, name), &b, sent.get(&(part, *id)).map_or(&[], Vec::as_slice), off.contains(&(part, *id)));
        let pairs: Vec<Value> = who.iter().map(one).collect();
        let waits = |p: &Value| p["stopped"] == false && PRESSING.iter().any(|x| p["state"] == *x);
        if !on(a, "need") || pairs.iter().any(waits) {
            out.push(json!({ "item": b, "pairs": pairs }));
        }
    }
    out.sort_by_key(|r| s(&r["item"], "number"));
    let suppliers: Vec<Value> = who.iter().map(|(id, name)| json!({ "id": id, "name": name })).collect();
    Ok(json!({ "suppliers": suppliers, "rows": out }))
}

pub fn pair(cx: &Cx, a: &Value) -> Rpc {
    let (part, who) = (id(a, "item")?, id(a, "supplier")?);
    let name = supplier(cx, who)?;
    let sent = all_sent(cx, Some(part), Some(who))?.remove(&(part, who)).unwrap_or_default();
    let mut out = pair_json(cx, (who, &name), &model::brief(cx, part)?, &sent, stopped(cx)?.contains(&(part, who)));
    let sql = "SELECT day, time, kind, rev, how, person, note, delivery FROM (
                 SELECT x.day, NULL AS time, 'sent' AS kind, r.rev, x.how, '' AS person, '' AS note, d.id AS delivery, x.at
                   FROM sends x JOIN deliveries d ON d.id = x.delivery JOIN delivery_lines l ON l.delivery = d.id JOIN releases r ON r.id = l.rel WHERE l.item = ?1 AND d.supplier = ?2
                 UNION ALL SELECT k.day, k.time, k.kind, r.rev, NULL, k.person, k.note, d.id, k.at
                   FROM acks k JOIN delivery_lines l ON l.id = k.line JOIN deliveries d ON d.id = l.delivery JOIN releases r ON r.id = l.rel WHERE l.item = ?1 AND d.supplier = ?2
                 UNION ALL SELECT '', NULL, 'undone', r.rev, NULL, k.person, k.kind, d.id, k.undone
                   FROM acks k JOIN delivery_lines l ON l.id = k.line JOIN deliveries d ON d.id = l.delivery JOIN releases r ON r.id = l.rel WHERE l.item = ?1 AND d.supplier = ?2 AND k.undone IS NOT NULL
               ) ORDER BY at DESC, kind";
    let undone = "SELECT k.undone FROM acks k JOIN delivery_lines l ON l.id = k.line JOIN deliveries d ON d.id = l.delivery WHERE l.item = ?1 AND d.supplier = ?2 AND k.undone IS NOT NULL ORDER BY k.undone DESC";
    let mut days = model::ids(cx, undone, &[part.into(), who.into()])?.into_iter();
    let log: Vec<Value> = db::all(cx.c, sql, (part, who), |r| {
        let kind: String = r.get(2)?;
        let day = if kind == "undone" { days.next().map(model::day_of).unwrap_or_default() } else { r.get(0)? };
        Ok(json!({ "day": day, "time": r.get::<_, Option<String>>(1)?, "kind": kind, "rev": r.get::<_, String>(3)?, "how": r.get::<_, Option<String>>(4)?,
            "person": r.get::<_, String>(5)?, "note": r.get::<_, String>(6)?, "delivery": r.get::<_, i64>(7)? }))
    })?;
    out["log"] = json!(log);
    Ok(out)
}

/// The item is not made there any more, so nothing about it is expected.
pub fn stop(cx: &Cx, a: &Value) -> Rpc {
    let (part, who) = (id(a, "item")?, id(a, "supplier")?);
    item(cx, part)?;
    supplier(cx, who)?;
    let sql = if on(a, "on") { "INSERT OR IGNORE INTO stopped (supplier, item) VALUES (?1, ?2)" } else { "DELETE FROM stopped WHERE supplier = ?1 AND item = ?2" };
    cx.c.execute(sql, (who, part))?;
    Ok(json!({}))
}

// ---------- suppliers ----------
/// The name of a supplier that is there.
pub fn supplier(cx: &Cx, id: i64) -> Out<String> {
    db::one(cx.c, "SELECT name FROM suppliers WHERE id = ?1", [id], |r| r.get(0))?.ok_or(user("error.supplier"))
}

/// The same, for something new: nothing goes to a supplier the business with has ended.
pub fn active_supplier(cx: &Cx, id: i64) -> Out<String> {
    let name = supplier(cx, id)?;
    let ended = db::count(cx.c, "SELECT ended FROM suppliers WHERE id = ?1", [id])? > 0;
    if ended { Err(no("supplier_ended", json!({ "name": name }))) } else { Ok(name) }
}

pub fn suppliers(cx: &Cx, _a: &Value) -> Rpc {
    let waiting = pressing(cx)?;
    let sql = "SELECT *, (SELECT count(*) FROM deliveries d WHERE d.supplier = s.id AND EXISTS (SELECT 1 FROM sends x WHERE x.delivery = d.id)) AS sent FROM suppliers s ORDER BY ended, id";
    let rows: Vec<Value> = db::all(cx.c, sql, [], |r| {
        let id: i64 = r.get("id")?;
        Ok(json!({ "id": id, "name": r.get::<_, String>("name")?, "person": r.get::<_, String>("person")?, "mail": r.get::<_, String>("mail")?,
            "phone": r.get::<_, String>("phone")?, "note": r.get::<_, String>("note")?, "ended": r.get::<_, bool>("ended")?, "sample": r.get::<_, bool>("sample")?,
            "v": r.get::<_, i64>("v")?, "sent": r.get::<_, i64>("sent")?, "waiting": waiting.iter().filter(|p| p["supplier"] == id).count() }))
    })?;
    Ok(json!({ "rows": rows }))
}

pub fn save_supplier(cx: &Cx, a: &Value) -> Rpc {
    let old = a["id"].as_i64();
    if let Some(me) = old
        && let Some(conflict) = stale(cx, Tab::Suppliers, me, a)?
    {
        return Ok(conflict);
    }
    if (old.is_none() || a.get("name").is_some()) && s(a, "name").is_empty() {
        return Err(user("error.name"));
    }
    let me = match old {
        Some(me) => me,
        None => {
            cx.c.execute("INSERT INTO suppliers (name, sample, created) VALUES ('', ?1, ?2)", (cx.sample, cx.at))?;
            cx.c.last_insert_rowid()
        }
    };
    for k in ["name", "person", "mail", "phone", "note"].into_iter().filter(|k| a[*k].is_string()) {
        let text: String = s(a, k).chars().take(if k == "note" { 2000 } else { 120 }).collect();
        cx.c.execute(&format!("UPDATE suppliers SET {k} = ?2 WHERE id = ?1"), (me, text))?;
    }
    if a["ended"].is_boolean() {
        cx.c.execute("UPDATE suppliers SET ended = ?2 WHERE id = ?1", (me, on(a, "ended")))?;
    }
    Ok(json!({ "id": me, "v": touch(cx, Tab::Suppliers, me, old.is_none())? }))
}

pub fn delete_supplier(cx: &Cx, a: &Value) -> Rpc {
    let me = id(a, "id")?;
    supplier(cx, me)?;
    if db::count(cx.c, "SELECT count(*) FROM deliveries WHERE supplier = ?1", [me])? > 0 {
        return Err(user("error.supplier_used"));
    }
    cx.c.execute("DELETE FROM suppliers WHERE id = ?1", [me])?;
    Ok(json!({}))
}

// ---------- deliveries ----------
/// A line `l` of a delivery `d` that was sent and still needs an answer: not confirmed, still made there, business not ended.
pub const WAITS: &str = "EXISTS (SELECT 1 FROM sends x WHERE x.delivery = d.id)
  AND NOT EXISTS (SELECT 1 FROM acks k WHERE k.line = l.id AND k.kind = 'confirmed' AND k.undone IS NULL)
  AND NOT EXISTS (SELECT 1 FROM stopped t WHERE t.supplier = d.supplier AND t.item = l.item)
  AND NOT EXISTS (SELECT 1 FROM suppliers e WHERE e.id = d.supplier AND e.ended = 1)";

fn ack_json(cx: &Cx, line: i64, kinds: &str) -> Rpc {
    let sql = format!("SELECT id, day, time, person, note FROM acks WHERE line = ?1 AND undone IS NULL AND kind IN ({kinds}) ORDER BY kind DESC, id LIMIT 1");
    let found = db::one(cx.c, &sql, [line], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "day": r.get::<_, String>(1)?, "time": r.get::<_, Option<String>>(2)?, "person": r.get::<_, String>(3)?, "note": r.get::<_, String>(4)? }))
    })?;
    Ok(found.unwrap_or(Value::Null))
}

fn lines_json(cx: &Cx, delivery: i64) -> Out<Vec<Value>> {
    let sql = "SELECT l.id, l.item, l.rel, r.rev FROM delivery_lines l JOIN releases r ON r.id = l.rel WHERE l.delivery = ?1 ORDER BY l.id";
    let found: Vec<(i64, i64, i64, String)> = db::all(cx.c, sql, [delivery], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
    let one = |(line, part, rel, rev): (i64, i64, i64, String)| {
        // Who confirmed has opened it too.
        Ok(json!({ "id": line, "item": model::brief(cx, part)?, "rel": rel, "rev": rev, "opened": ack_json(cx, line, "'opened', 'confirmed'")?, "confirmed": ack_json(cx, line, "'confirmed'")? }))
    };
    found.into_iter().map(one).collect()
}

pub fn one(cx: &Cx, id: i64) -> Rpc {
    let sql = "SELECT d.*, s.name, s.person, s.mail, s.phone FROM deliveries d JOIN suppliers s ON s.id = d.supplier WHERE d.id = ?1";
    let found = db::one(cx.c, sql, [id], |r| {
        let change: Option<i64> = r.get("change")?;
        let head = json!({ "id": id, "v": r.get::<_, i64>("v")?, "reply_due": r.get::<_, Option<String>>("reply_due")?, "sample": r.get::<_, bool>("sample")?,
            "message": r.get::<_, String>("message")?, "created": r.get::<_, i64>("created")?, "supplier": { "id": r.get::<_, i64>("supplier")?, "name": r.get::<_, String>("name")?,
                "person": r.get::<_, String>("person")?, "mail": r.get::<_, String>("mail")?, "phone": r.get::<_, String>("phone")? } });
        Ok((head, change))
    })?;
    let (mut out, change) = found.ok_or(user("error.gone"))?;
    let lines = lines_json(cx, id)?;
    let sends: Vec<Value> =
        db::all(cx.c, "SELECT day, how FROM sends WHERE delivery = ?1 ORDER BY id", [id], |r| Ok(json!({ "day": r.get::<_, String>(0)?, "how": r.get::<_, String>(1)? })))?;
    let state = if sends.is_empty() {
        "ready"
    } else if lines.iter().all(|l| !l["confirmed"].is_null()) {
        "done"
    } else {
        "sent"
    };
    let waits = db::count(cx.c, &format!("SELECT count(*) FROM delivery_lines l JOIN deliveries d ON d.id = l.delivery WHERE d.id = ?1 AND {WAITS}"), [id])? > 0;
    out["late"] = json!(waits && out["reply_due"].as_str().is_some_and(|d| d < cx.today.as_str()));
    out["change"] = history::change_ref(cx, change)?;
    out["state"] = json!(state);
    out["lines"] = json!(lines);
    out["sends"] = json!(sends);
    Ok(out)
}

pub fn list(cx: &Cx, a: &Value) -> Rpc {
    let (state, who) = (s(a, "state"), a["supplier"].as_i64());
    let sent = "EXISTS (SELECT 1 FROM sends x WHERE x.delivery = d.id)";
    let part = match state.as_str() {
        "ready" => format!("NOT {sent}"),
        "" => "1".into(),
        _ => sent.into(),
    };
    let ids = model::ids(cx, &format!("SELECT id FROM deliveries d WHERE {part} AND (?1 IS NULL OR supplier = ?1) ORDER BY id DESC"), &[who.into()])?;
    let mut out = ids.into_iter().map(|id| one(cx, id)).collect::<Out<Vec<_>>>()?;
    out.retain(|d| state.is_empty() || d["state"] == state.as_str());
    Ok(json!({ "rows": out }))
}

pub fn get(cx: &Cx, a: &Value) -> Rpc {
    one(cx, id(a, "id")?)
}

fn write_lines(cx: &Cx, delivery: i64, lines: &[(i64, i64)]) -> Out<()> {
    cx.c.execute("DELETE FROM delivery_lines WHERE delivery = ?1", [delivery])?;
    for (part, rel) in lines {
        cx.c.execute("INSERT OR IGNORE INTO delivery_lines (delivery, item, rel) VALUES (?1, ?2, ?3)", (delivery, part, rel))?;
    }
    Ok(())
}

/// The items to send with the release of each, which is the last one when none is named.
fn lines_of(cx: &Cx, a: &Value) -> Out<Vec<(i64, i64)>> {
    let one = |r: &Value| {
        let i = item(cx, id(r, "item")?)?;
        let rel = r["rel"].as_i64().or(i.rel).ok_or(user("error.no_release"))?;
        db::one(cx.c, "SELECT 1 FROM releases WHERE id = ?1 AND item = ?2", (rel, i.id), |_| Ok(()))?.ok_or(user("error.no_release"))?;
        Ok((i.id, rel))
    };
    let lines = rows(a, "items").iter().map(one).collect::<Out<Vec<_>>>()?;
    if lines.is_empty() { Err(user("error.no_lines")) } else { Ok(lines) }
}

fn insert(cx: &Cx, supplier: i64, change: Option<i64>, due: Option<String>) -> Out<i64> {
    cx.c.execute(
        "INSERT INTO deliveries (supplier, change, reply_due, sample, created) VALUES (?1, ?2, ?3, ?4, ?5)",
        (supplier, change, due, cx.sample, cx.at),
    )?;
    Ok(cx.c.last_insert_rowid())
}

/// Prepares one delivery for every supplier of an approved change and gives how many.
pub fn prepare(cx: &Cx, change: i64, lines: &[(i64, i64)], sample: bool) -> Out<usize> {
    let who = model::ids(cx, "SELECT supplier FROM change_suppliers x JOIN suppliers s ON s.id = x.supplier WHERE change = ?1 AND s.ended = 0 ORDER BY supplier", &[change.into()])?;
    for supplier in &who {
        let me = insert(cx, *supplier, Some(change), Some(model::plus(&cx.today, REPLY_DAYS)))?;
        cx.c.execute("UPDATE deliveries SET sample = ?2 WHERE id = ?1", (me, sample))?;
        write_lines(cx, me, lines)?;
        // Without its words a delivery can still be sent, and the person can fill them in again.
        let text = words::fill(cx, me, &cx.env.lang).unwrap_or_default();
        cx.c.execute("UPDATE deliveries SET message = ?2 WHERE id = ?1", (me, text))?;
        touch(cx, Tab::Deliveries, me, true)?;
    }
    Ok(who.len())
}

fn times_sent(cx: &Cx, delivery: i64) -> Out<i64> {
    Ok(db::count(cx.c, "SELECT count(*) FROM sends WHERE delivery = ?1", [delivery])?)
}

pub fn save(cx: &Cx, a: &Value) -> Rpc {
    let old = a["id"].as_i64();
    if let Some(me) = old
        && let Some(conflict) = stale(cx, Tab::Deliveries, me, a)?
    {
        return Ok(conflict);
    }
    let due = if a.get("reply_due").is_some() { day_arg(a, "reply_due")? } else { Some(model::plus(&cx.today, REPLY_DAYS)) };
    let me = match old {
        Some(me) => me,
        None => {
            let who = a["supplier"].as_i64().ok_or(user("error.supplier"))?;
            active_supplier(cx, who)?;
            insert(cx, who, None, due.clone())?
        }
    };
    if old.is_none() || a.get("items").is_some() {
        let lines = lines_of(cx, a)?;
        let now: Vec<(i64, i64)> = db::all(cx.c, "SELECT item, rel FROM delivery_lines WHERE delivery = ?1 ORDER BY id", [me], |r| Ok((r.get(0)?, r.get(1)?)))?;
        if lines != now {
            if times_sent(cx, me)? > 0 {
                return Err(user("error.sent_lines"));
            }
            write_lines(cx, me, &lines)?;
        }
    }
    if let Some(who) = a["supplier"].as_i64().filter(|_| old.is_some()) {
        let moved = cx.c.execute("UPDATE deliveries SET supplier = ?2 WHERE id = ?1 AND supplier <> ?2", (me, who))?;
        if moved > 0 {
            active_supplier(cx, who)?;
        }
        if moved > 0 && times_sent(cx, me)? > 0 {
            return Err(user("error.sent_lines"));
        }
    }
    if a.get("change").is_some() {
        let change = a["change"].as_i64();
        if change.is_some() && history::change_ref(cx, change)?.is_null() {
            return Err(user("error.gone"));
        }
        cx.c.execute("UPDATE deliveries SET change = ?2 WHERE id = ?1", (me, change))?;
    }
    if a.get("reply_due").is_some() {
        cx.c.execute("UPDATE deliveries SET reply_due = ?2 WHERE id = ?1", (me, due))?;
    }
    if let Some(text) = a["message"].as_str() {
        cx.c.execute("UPDATE deliveries SET message = ?2 WHERE id = ?1", (me, text.trim()))?;
    }
    Ok(json!({ "id": me, "v": touch(cx, Tab::Deliveries, me, old.is_none())? }))
}

pub fn delete(cx: &Cx, a: &Value) -> Rpc {
    let me = id(a, "id")?;
    one(cx, me)?;
    if times_sent(cx, me)? > 0 {
        return Err(user("error.sent_already"));
    }
    cx.c.execute("DELETE FROM deliveries WHERE id = ?1", [me])?;
    Ok(json!({}))
}

/// Item and version of the first line, and how many more there are.
fn what_of(d: &Value) -> String {
    let lines = rows(d, "lines");
    let first = lines.first().map(|l| format!("{} {}", s(&l["item"], "name"), s(l, "rev"))).unwrap_or_default();
    if lines.len() > 1 { format!("{first} +{}", lines.len() - 1) } else { first }
}

pub fn sent(cx: &Cx, a: &Value) -> Rpc {
    let me = id(a, "id")?;
    if let Some(conflict) = stale(cx, Tab::Deliveries, me, a)? {
        return Ok(conflict);
    }
    let day = model::past_day(cx, a)?;
    let how = Some(s(a, "how")).filter(|h| ["mail", "chat", "hand"].contains(&h.as_str())).unwrap_or_else(|| "other".into());
    let d = one(cx, me)?;
    cx.c.execute("INSERT INTO sends (delivery, day, how, at) VALUES (?1, ?2, ?3, ?4)", (me, day, how, cx.at))?;
    log(cx, "sent", About { delivery: Some(me), name: &s(&d["supplier"], "name"), number: &what_of(&d), ..About::default() })?;
    Ok(json!({ "id": me, "v": touch(cx, Tab::Deliveries, me, false)? }))
}

/// `HH:MM`, or nothing when the time is not known.
fn time_of(r: &Value) -> Out<Option<String>> {
    let t = s(r, "time");
    if t.is_empty() { Ok(None) } else { clock(&t).map(Some).ok_or(user("error.time")) }
}

fn clock(t: &str) -> Option<String> {
    let (h, m) = t.split_once(':')?;
    let ok = |x: &str, most: u32| x.len() <= 2 && x.parse::<u32>().is_ok_and(|n| n <= most);
    (ok(h, 23) && ok(m, 59)).then(|| format!("{h:0>2}:{m:0>2}"))
}

pub fn ack(cx: &Cx, a: &Value) -> Rpc {
    let (mut n, mut skipped) = (0, 0);
    let mut touched = HashSet::new();
    for r in rows(a, "rows") {
        let line = id(r, "line")?;
        let kind = Some(s(r, "kind")).filter(|k| k == "opened" || k == "confirmed").ok_or(user("error.ack_kind"))?;
        let sql = "SELECT l.delivery, i.name || ' ' || v.rev, i.id FROM delivery_lines l JOIN items i ON i.id = l.item JOIN releases v ON v.id = l.rel WHERE l.id = ?1";
        let found: Option<(i64, String, i64)> = db::one(cx.c, sql, [line], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        let (delivery, what, part) = found.ok_or(user("error.gone"))?;
        if times_sent(cx, delivery)? == 0 {
            return Err(user("error.not_sent"));
        }
        let (day, time) = (model::past_day(cx, r)?, time_of(r)?);
        if db::count(cx.c, "SELECT count(*) FROM acks WHERE line = ?1 AND kind = ?2 AND undone IS NULL", (line, &kind))? > 0 {
            skipped += 1;
            continue;
        }
        let note: String = s(r, "note").chars().take(500).collect();
        cx.c.execute(
            "INSERT INTO acks (line, kind, day, time, person, note, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            (line, &kind, day, time, s(r, "person"), &note, cx.at),
        )?;
        let name = s(&one(cx, delivery)?["supplier"], "name");
        log(cx, &kind, About { delivery: Some(delivery), item: Some(part), name: &name, number: &what, memo: &note, ..About::default() })?;
        touched.insert(delivery);
        n += 1;
    }
    for d in touched {
        touch(cx, Tab::Deliveries, d, false)?;
    }
    Ok(json!({ "n": n, "skipped": skipped }))
}

pub fn unack(cx: &Cx, a: &Value) -> Rpc {
    let line = id(a, "line")?;
    let n = cx.c.execute("UPDATE acks SET undone = ?3 WHERE line = ?1 AND kind = ?2 AND undone IS NULL", (line, s(a, "kind"), cx.at))?;
    if let Some(d) = db::one(cx.c, "SELECT delivery FROM delivery_lines WHERE id = ?1", [line], |r| r.get(0))?.filter(|_| n > 0) {
        touch(cx, Tab::Deliveries, d, false)?;
    }
    Ok(json!({ "n": n }))
}

pub fn words(cx: &Cx, a: &Value) -> Rpc {
    let lang = Some(s(a, "lang")).filter(|l| !l.is_empty()).unwrap_or_else(|| cx.env.lang.clone());
    Ok(json!({ "text": words::fill(cx, id(a, "id")?, &lang)? }))
}

// ---------- the bundle ----------
/// Puts a file into the bundle under a name that no other one has.
fn put(files: &mut Vec<(String, Vec<u8>)>, name: &str, bytes: Vec<u8>) {
    let name = docs::safe_name(name);
    if files.iter().any(|f| f.0 == name && f.1 == bytes) {
        return;
    }
    let (stem, ext) = name.rsplit_once('.').map_or((name.clone(), String::new()), |(a, b)| (a.to_string(), format!(".{b}")));
    let taken = |n: &str| files.iter().any(|f| f.0.to_lowercase() == n.to_lowercase());
    let free = (1..).map(|n| if n == 1 { name.clone() } else { format!("{stem} ({n}){ext}") }).find(|n| !taken(n));
    files.push((free.unwrap_or(name), bytes));
}

/// The BOM of a release as rows of `bom.tree`, one level: what is below belongs to the versions named in it.
fn bom_of(briefs: &Briefs, snap: &Value) -> Value {
    let one = |r: &Value| {
        // The version in a bundle is fixed, so it has no `*`.
        json!({ "item": briefs.kept(r["item"].as_i64().unwrap_or(0), r), "qty": r["qty"].as_i64().map(model::qty_text), "seq": r["seq"], "refs": r["refs"], "note": r["note"],
            "pin": r["rel"], "rev": r["rev"], "level": 1 })
    };
    json!({ "rows": rows(snap, "bom").iter().map(one).collect::<Vec<_>>() })
}

pub fn pack(cx: &Cx, a: &Value) -> Rpc {
    let d = one(cx, id(a, "id")?)?;
    let me = d["id"].as_i64().unwrap_or(0);
    let briefs = Briefs::new(cx);
    let mut files: Vec<(String, Vec<u8>)> = vec![];
    for l in rows(&d, "lines") {
        let snap = history::release_snap(cx, l["rel"].as_i64().unwrap_or(0))?;
        let title = format!("{}_{}", s(&snap, "number"), s(l, "rev"));
        let own = [(&snap, title.clone())].into_iter().chain(rows(&snap, "docs").iter().map(|r| (r, format!("{}_{}", s(r, "number"), s(r, "rev")))));
        for (r, title) in own.filter(|(r, _)| !r["file"].is_null()) {
            let name = s(&r["file"], "name");
            let name = if name.starts_with(&title) { name } else { format!("{title}_{name}") };
            put(&mut files, &name, docs::stored(&cx.env, &s(&r["file"], "sha"))?);
        }
        if !rows(&snap, "bom").is_empty() {
            let table = history::bom_sheet(cx, &bom_of(&briefs, &snap), false);
            put(&mut files, &format!("{title}_BOM.xlsx"), sheet::write(&[("BOM".into(), table)])?);
        }
    }
    let facts = words::fill(cx, me, &cx.env.lang)?;
    let message = s(&d, "message");
    let guide = if message.is_empty() || message == facts.trim() { facts } else { format!("{message}\n\n----------\n\n{facts}") };
    put(&mut files, &format!("{}.txt", cx.t("outfile.guide", &[])), guide.into_bytes());
    let from = Some(s(&d["change"], "number")).filter(|n| !n.is_empty()).unwrap_or_else(|| cx.today.clone());
    let name = format!("{from}_{}.zip", s(&d["supplier"], "name"));
    Ok(json!({ "files": [docs::hand_out(&cx.env, &name, &sheet::zip(&files)?)?] }))
}
