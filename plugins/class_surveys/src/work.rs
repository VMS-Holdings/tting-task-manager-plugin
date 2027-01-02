//! What a person or an assistant changes. Each function checks everything first and answers `{bad}`, `{ask}` or `{conflict}`
//! instead of writing; `App::write` keeps nothing of a change that was answered like that.
use crate::dates::{self, Day, add};
use crate::rpc::{Out, Rpc, user};
use crate::rules::{self, Terms};
use crate::store::{Booking, Cert, Change, Fleet, Item, Port, Rec, Vessel, get, json_day, rows};
use crate::{db, names};
use rusqlite::params;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashSet};

/// Files of one certificate.
pub const FILES_MAX: usize = 20;
const PREP_MAX: usize = 100;
const MOST_IDS: usize = 1000;

/// Over twice the largest ship afloat: more is a slip of the finger.
pub const GT_TOP: i64 = 1_000_000;

/// Whether an answer says that nothing was saved.
pub fn refused(v: &Value) -> bool {
    ["bad", "ask", "conflict", "taken"]
        .iter()
        .any(|k| !v[*k].is_null())
}

fn bad(field: &str, key: &str) -> Value {
    json!({ "bad": [{ "field": field, "key": key }] })
}

/// Reads the fields of one record and collects what is wrong with them.
struct Form<'a> {
    of: &'a Value,
    bad: Vec<Value>,
}

impl<'a> Form<'a> {
    fn new(of: &'a Value) -> Self {
        Form { of, bad: vec![] }
    }

    fn no(&mut self, field: &str, key: &str) {
        if !self.bad.iter().any(|b| b["field"] == field) {
            self.bad.push(json!({ "field": field, "key": key }));
        }
    }

    fn text(&mut self, k: &str, max: usize) -> String {
        let text = match &self.of[k] {
            Value::String(s) => s.replace('\0', "").trim().to_string(),
            Value::Number(n) => n.to_string(),
            _ => String::new(),
        };
        if text.chars().count() > max {
            self.no(k, "bad.too_long");
        }
        text
    }

    fn some_text(&mut self, k: &str, max: usize) -> Option<String> {
        Some(self.text(k, max)).filter(|s| !s.is_empty())
    }

    fn day(&mut self, k: &str) -> Option<Day> {
        let text = match &self.of[k] {
            Value::Null => return None,
            Value::String(s) => s.trim(),
            _ => "?",
        };
        if text.is_empty() {
            return None;
        }
        let day = dates::read(text);
        if day.is_none() {
            self.no(k, "bad.date");
        }
        day
    }

    /// A whole number, typed or not.
    fn number(&mut self, k: &str, range: std::ops::RangeInclusive<i64>, key: &str) -> Option<i64> {
        let n = match &self.of[k] {
            Value::Null => return None,
            Value::String(s) if s.trim().is_empty() => return None,
            Value::String(s) => s.replace([',', ' '], "").parse().ok(),
            v => v.as_i64(),
        };
        let n = n.filter(|n| range.contains(n));
        if n.is_none() {
            self.no(k, key);
        }
        n
    }

    fn one_of(&mut self, k: &str, all: &[&'static str], default: &'static str) -> &'static str {
        match &self.of[k] {
            Value::Null => default,
            v => all.iter().find(|x| v == **x).copied().unwrap_or_else(|| {
                self.no(k, "bad.choice");
                default
            }),
        }
    }

    fn answer(self) -> Option<Value> {
        (!self.bad.is_empty()).then(|| json!({ "bad": self.bad }))
    }
}

fn is_sure(args: &Value) -> bool {
    args["sure"] == true
}

fn questions(args: &Value, asks: Vec<Value>) -> Option<Value> {
    (!is_sure(args) && !asks.is_empty()).then(|| json!({ "ask": asks }))
}

/// The fields a record has now, with the sent ones over them, so that a caller may send only what it changes.
fn over(now: Value, args: &Value) -> Value {
    let mut out = now;
    for (k, v) in args.as_object().into_iter().flatten() {
        out[k] = v.clone();
    }
    out
}

enum Held<T> {
    New,
    Here(T),
    Stop(Value),
}

/// The record that `id` names, if it is still the one the caller read.
fn held<T: Rec>(x: &Change, args: &Value, closed: impl FnOnce() -> Out<bool>) -> Out<Held<T>> {
    let id = match &args["id"] {
        Value::Null => return Ok(Held::New),
        v => v.as_i64().ok_or_else(|| user("error.gone"))?,
    };
    let Some(found) = get::<T>(x.c, id)? else {
        return Ok(Held::Stop(
            json!({ "conflict": { "gone": true, "closed": closed()? } }),
        ));
    };
    if args["rev"].as_i64() != Some(found.rev()) {
        return Ok(Held::Stop(
            json!({ "conflict": { "now": shown(x, T::TABLE, id)? } }),
        ));
    }
    Ok(Held::Here(found))
}

/// A record as its own screen reads it.
fn shown(x: &Change, table: &str, id: i64) -> Rpc {
    let b = x.book()?;
    let gone = || user("error.gone");
    Ok(match table {
        "vessels" => b.vessel_json(b.vessels.get(&id).ok_or_else(gone)?),
        "certs" => b.cert_full(b.certs.get(&id).ok_or_else(gone)?),
        "items" => b.item_full(b.items.get(&id).ok_or_else(gone)?),
        "bookings" => b.booking_full(b.bookings.get(&id).ok_or_else(gone)?),
        "ports" => b.port_json(b.ports.iter().find(|p| p.id == id).ok_or_else(gone)?),
        _ => b.fleet_json(b.fleets.iter().find(|f| f.id == id).ok_or_else(gone)?),
    })
}

/// What `closed` means for a new record of a vessel: with the vessel gone there is nowhere to add it again.
fn owner_gone(x: &Change, args: &Value) -> Out<bool> {
    match args["vessel"].as_i64() {
        Some(v) => Ok(get::<Vessel>(x.c, v)?.is_none()),
        None => Ok(false),
    }
}

/// `null` and `"company"` are the company. Not saying whose it is, is a mistake.
fn owner(x: &Change, args: &Value) -> Out<Result<Option<i64>, Value>> {
    let v = match args.get("vessel") {
        None => return Ok(Err(bad("vessel", "bad.vessel_empty"))),
        Some(Value::Null) => return Ok(Ok(None)),
        Some(v) if v == "company" => return Ok(Ok(None)),
        Some(v) => v.as_i64(),
    };
    match v {
        Some(id) if get::<Vessel>(x.c, id)?.is_some() => Ok(Ok(Some(id))),
        Some(_) => Ok(Err(json!({ "conflict": { "gone": true, "closed": true } }))),
        None => Ok(Err(bad("vessel", "bad.vessel_empty"))),
    }
}

fn save(x: &Change, table: &'static str, id: Option<i64>, cols: &[(&str, Value)]) -> Out<i64> {
    match id {
        Some(id) => x.update(table, id, cols).map(|()| id),
        None => x.insert(table, cols),
    }
}

// ---------- vessels, fleets, ports ----------
pub fn vessel(x: &Change, args: &Value) -> Rpc {
    let old: Option<Vessel> = match held(x, args, || Ok(false))? {
        Held::New => None,
        Held::Here(v) => Some(v),
        Held::Stop(v) => return Ok(v),
    };
    let a = match &old {
        Some(v) => over(shown(x, "vessels", v.id)?, args),
        None => args.clone(),
    };
    let mut f = Form::new(&a);
    let name = f.text("name", 80);
    if name.is_empty() {
        f.no("name", "bad.name_empty");
    }
    let imo = f.some_text("imo", 40).map(|s| {
        s.to_uppercase()
            .replace("IMO", "")
            .replace([' ', '.', ':', '-'], "")
    });
    if let Some(n) = &imo {
        let same = "SELECT count(*) FROM vessels WHERE imo = ?1 AND id IS NOT ?2";
        if n.len() != 7 || !n.bytes().all(|b| b.is_ascii_digit()) {
            f.no("imo", "bad.imo_shape");
        } else if !rules::imo_ok(n) {
            f.no("imo", "bad.imo_check");
        } else if db::count(x.c, same, params![n, old.as_ref().map(|v| v.id)])? > 0 {
            f.no("imo", "bad.imo_taken");
        }
    }
    let kind = f.one_of("kind", &rules::VESSEL_KINDS, "other");
    let class = f.some_text("class", 60);
    let flag = f.some_text("flag", 60);
    let built = f.day("built");
    let gt = f.number("gt", 1..=i64::MAX, "bad.gt");
    if gt.is_some_and(|n| n > GT_TOP) {
        f.no("gt", "bad.gt_big");
    }
    let note = f.text("note", 1000);
    if let Some(no) = f.answer() {
        return Ok(no);
    }
    let id = old.as_ref().map(|v| v.id);
    let renamed = old.as_ref().is_none_or(|v| v.name != name);
    let mut asks = vec![];
    if renamed
        && rows::<Vessel>(x.c, "WHERE id IS NOT ?1", [id])?
            .iter()
            .any(|v| v.name.to_lowercase() == name.to_lowercase())
    {
        asks.push(json!({ "key": "ask.same_name", "vars": { "name": name } }));
    }
    if let Some(ask) = questions(args, asks) {
        return Ok(ask);
    }
    let flag_changed = old
        .as_ref()
        .and_then(|v| v.flag.as_ref())
        .is_some_and(|was| {
            flag.as_ref()
                .is_some_and(|now| now.to_lowercase() != was.to_lowercase())
        });
    let id = save(
        x,
        "vessels",
        id,
        &[
            ("name", json!(name)),
            ("imo", json!(imo)),
            ("kind", json!(kind)),
            ("class", json!(class)),
            ("flag", json!(flag)),
            ("built", json_day(built)),
            ("gt", json!(gt)),
            ("note", json!(note)),
        ],
    )?;
    Ok(json!({ "id": id, "flag_changed": flag_changed }))
}

fn ids(v: &Value) -> Vec<i64> {
    let set: BTreeSet<i64> = v
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_i64)
        .collect();
    set.into_iter().collect()
}

pub fn fleet(x: &Change, args: &Value) -> Rpc {
    let old: Option<Fleet> = match held(x, args, || Ok(false))? {
        Held::New => None,
        Held::Here(v) => Some(v),
        Held::Stop(v) => return Ok(v),
    };
    let a = match &old {
        Some(v) => over(shown(x, "fleets", v.id)?, args),
        None => args.clone(),
    };
    let mut f = Form::new(&a);
    let name = f.text("name", 40);
    let id = old.map(|v| v.id);
    if name.is_empty() {
        f.no("name", "bad.name_empty");
    } else if rows::<Fleet>(x.c, "WHERE id IS NOT ?1", [id])?
        .iter()
        .any(|v| v.name.to_lowercase() == name.to_lowercase())
    {
        f.no("name", "bad.name_taken");
    }
    if let Some(no) = f.answer() {
        return Ok(no);
    }
    let have: HashSet<i64> = rows::<Vessel>(x.c, "", [])?.iter().map(|v| v.id).collect();
    let mut vessels = ids(&a["vessels"]);
    vessels.retain(|v| have.contains(v));
    let id = save(
        x,
        "fleets",
        id,
        &[("name", json!(name)), ("vessels", json!(vessels))],
    )?;
    Ok(json!({ "id": id }))
}

pub fn port(x: &Change, args: &Value) -> Rpc {
    let old: Option<Port> = match held(x, args, || owner_gone(x, args))? {
        Held::New => None,
        Held::Here(v) => Some(v),
        Held::Stop(v) => return Ok(v),
    };
    let a = match &old {
        Some(v) => over(shown(x, "ports", v.id)?, args),
        None => args.clone(),
    };
    let vessel = match &old {
        Some(p) => p.vessel,
        None => match owner(x, &a)? {
            Ok(Some(v)) => v,
            Ok(None) => return Ok(bad("vessel", "bad.vessel_empty")),
            Err(no) => return Ok(no),
        },
    };
    let mut f = Form::new(&a);
    let port = f.text("port", 80);
    if port.is_empty() {
        f.no("port", "bad.port_empty");
    }
    let arrive = f.day("arrive");
    if arrive.is_none() {
        f.no("arrive", "bad.arrive_empty");
    }
    let depart = f.day("depart").or(arrive);
    if depart < arrive {
        f.no("depart", "bad.depart_order");
    }
    let note = f.text("note", 1000);
    if !f.bad.is_empty() {
        return Ok(json!({ "bad": f.bad }));
    }
    let id = old.map(|v| v.id);
    let (Some(arrive), Some(depart)) = (arrive, depart) else {
        return Err(user("error.failed"));
    };
    let others: Vec<Port> = rows(
        x.c,
        "WHERE vessel_id = ?1 AND id IS NOT ?2",
        params![vessel, id],
    )?;
    let clash = others
        .iter()
        .find(|p| p.arrive <= depart && arrive <= p.depart);
    let asks = clash.map(|p| json!({ "key": "ask.port_overlap", "vars": { "port": p.port } }));
    if let Some(ask) = questions(args, asks.into_iter().collect()) {
        return Ok(ask);
    }
    let id = save(
        x,
        "ports",
        id,
        &[
            ("vessel_id", json!(vessel)),
            ("port", json!(port)),
            ("arrive", json_day(Some(arrive))),
            ("depart", json_day(Some(depart))),
            ("note", json!(note)),
        ],
    )?;
    Ok(json!({ "id": id }))
}

// ---------- certificates ----------
pub fn cert(x: &Change, args: &Value) -> Rpc {
    cert_after(x, args, None)
}

/// `after`: the certificate this one takes the place of. Without it the one of the same kind is looked for.
fn cert_after(x: &Change, args: &Value, after: Option<i64>) -> Rpc {
    let old: Option<Cert> = match held(x, args, || owner_gone(x, args))? {
        Held::New => None,
        Held::Here(v) => Some(v),
        Held::Stop(v) => return Ok(v),
    };
    let a = match &old {
        Some(v) => over(shown(x, "certs", v.id)?, args),
        None => args.clone(),
    };
    let vessel = match &old {
        Some(c) => c.vessel,
        None => match owner(x, &a)? {
            Ok(v) => v,
            Err(no) => return Ok(no),
        },
    };
    let mut f = Form::new(&a);
    let kinds: Vec<&'static str> = rules::KINDS.iter().map(|k| k.code).collect();
    if a["kind"].is_null() {
        f.no("kind", "bad.choice");
    }
    let kind = f.one_of("kind", &kinds, "other");
    let custom = if kind == "other" {
        f.some_text("custom", 80)
    } else {
        None
    };
    if kind == "other" && custom.is_none() {
        f.no("custom", "bad.name_empty");
    }
    if vessel.is_none() && !rules::COMPANY_KINDS.contains(&kind) {
        f.no("kind", "bad.company_kind");
    }
    let form = f.one_of("form", &rules::FORMS, rules::default_form(kind));
    let number = f.text("number", 60);
    let issuer = f.text("issuer", 60);
    let note = f.text("note", 1000);
    let issued = f.day("issued");
    let endless = form == "none";
    let expires = if endless { None } else { f.day("expires") };
    let extended = if endless { None } else { f.day("extended") };
    let mut terms = Terms {
        kind: kind.into(),
        form: form.into(),
        issued,
        expires,
        cycle: None,
        extended,
    };
    let mut asks = vec![];
    if let Some(e) = expires {
        if issued.is_some_and(|i| i >= e) {
            f.no("expires", "bad.expires_order");
        }
        let term = rules::kind(kind).months.filter(|_| form == "full");
        if let (Some(i), Some(m)) = (issued, term)
            && e > add(i, m + 3)
        {
            asks.push(json!({ "key": "ask.long_term", "vars": {} }));
        }
        if extended.is_some_and(|x| x <= e) {
            f.no("extended", "bad.extended_order");
        } else if extended.is_some_and(|x| x > add(e, 3)) {
            asks.push(json!({ "key": "ask.extended_long", "vars": {} }));
        }
    } else if !endless {
        f.no("expires", "bad.expires_empty");
    }
    if terms.cycle_shown() {
        terms.cycle = f.day("cycle").filter(|c| Some(*c) != terms.auto_cycle());
        // The panel sends back the day the rule had filled in before the other dates were changed.
        if old
            .as_ref()
            .is_some_and(|o| !o.cycle_manual && o.cycle == terms.cycle)
        {
            terms.cycle = None;
        }
        if let (Some(c), Some(e)) = (terms.cycle, expires)
            && (c >= e || c < add(e, -64))
        {
            f.no("cycle", "bad.date");
        }
    }
    let past = past_days(x, &mut f);
    if let Some(no) = f.answer() {
        return Ok(no);
    }
    if let Some(ask) = questions(args, asks) {
        return Ok(ask);
    }
    let moved = old.as_ref().is_none_or(|o| o.terms() != terms);
    let cols = [
        ("vessel_id", json!(vessel)),
        ("kind", json!(kind)),
        ("custom", json!(custom)),
        ("form", json!(form)),
        ("number", json!(number)),
        ("issuer", json!(issuer)),
        ("issued", json_day(issued)),
        ("expires", json_day(expires)),
        ("cycle", json_day(terms.cycle())),
        ("cycle_manual", json!(terms.cycle.is_some())),
        ("extended", json_day(extended)),
        ("note", json!(note)),
    ];
    let id = save(x, "certs", old.as_ref().map(|o| o.id), &cols)?;
    if moved {
        reshape(x, id, vessel, &terms)?;
    }
    record_past(x, id, &past)?;
    if old.is_none() {
        link(x, id, after)?;
    }
    if moved && let Some(v) = vessel {
        bottoms(x, v)?;
    }
    Ok(json!({ "id": id }))
}

/// `[{key, done_on}]`: the days of surveys that were done before the certificate was written down.
fn past_days(x: &Change, f: &mut Form) -> Vec<(String, Day)> {
    let mut out = vec![];
    for p in f.of["past"].as_array().into_iter().flatten() {
        let day = match &p["done_on"] {
            Value::Null => continue,
            Value::String(s) if s.trim().is_empty() => continue,
            v => v.as_str().and_then(|s| dates::read(s.trim())),
        };
        match day {
            None => f.no("past", "bad.date"),
            Some(d) if d > x.today => f.no("past", "bad.done_future"),
            Some(d) => out.push((p["key"].as_str().unwrap_or_default().to_string(), d)),
        }
    }
    out
}

fn record_past(x: &Change, cert: i64, past: &[(String, Day)]) -> Out<()> {
    let items: Vec<Item> = rows(x.c, "WHERE cert_id = ?1 AND handled = 'norecord'", [cert])?;
    let given = |i: &Item| past.iter().find(|(k, _)| *k == i.key()).map(|(_, d)| *d);
    for i in &items {
        if let Some(d) = given(i) {
            x.update(
                "items",
                i.id,
                &[("handled", json!("done")), ("done_on", json_day(Some(d)))],
            )?;
        }
    }
    for i in items.iter().filter(|i| i.is_mid()) {
        if let Some(d) = given(i) {
            cover(x, i, d)?;
        }
    }
    Ok(())
}

/// Brings the items of a certificate in line with its dates. What was done, changed by hand or asked for stays as it is.
fn reshape(x: &Change, cert: i64, vessel: Option<i64>, terms: &Terms) -> Out<()> {
    let mut drafts = terms.drafts();
    let closed = |due: Option<Day>| due.is_some_and(|d| d < x.today);
    for i in rows::<Item>(x.c, "WHERE cert_id = ?1 ORDER BY id", [cert])? {
        let at = drafts
            .iter()
            .position(|d| d.kind == i.kind && d.nth == i.nth);
        let draft = at.map(|at| drafts.swap_remove(at));
        let kept = i.manual
            || !matches!(&*i.handled, "open" | "norecord")
            || open_booking(x, i.id)?.is_some();
        match draft {
            Some(d) if !kept => {
                let handled = match (closed(Some(d.due)), &*i.handled) {
                    (true, "norecord") => "norecord",
                    // The window was still open by the old dates, so nobody missed it: the dates were wrong.
                    (true, _) if d.kind != "renewal" && !closed(i.due) => "norecord",
                    _ => "open",
                };
                let mut cols = draft_cols(&d);
                cols.push(("handled", json!(handled)));
                x.update("items", i.id, &cols)?;
            }
            None if !kept => x.delete("items", i.id)?,
            d => {
                let same = d.is_some_and(|d| {
                    (Some(d.opens), Some(d.base), Some(d.due), d.gap)
                        == (i.opens, i.base, i.due, i.gap)
                });
                if !same {
                    x.update("items", i.id, &[("recheck", json!(true))])?;
                }
            }
        }
    }
    drafts.sort_by_key(|d| (d.due, d.kind == "renewal"));
    for d in drafts {
        let handled = if closed(Some(d.due)) && d.kind != "renewal" {
            "norecord"
        } else {
            "open"
        };
        let mut cols = draft_cols(&d);
        cols.extend([
            ("vessel_id", json!(vessel)),
            ("cert_id", json!(cert)),
            ("kind", json!(d.kind)),
            ("nth", json!(d.nth)),
            ("handled", json!(handled)),
        ]);
        x.insert("items", &cols)?;
    }
    Ok(())
}

fn draft_cols(d: &rules::Draft) -> Vec<(&'static str, Value)> {
    vec![
        ("opens", json_day(Some(d.opens))),
        ("base", json_day(Some(d.base))),
        ("due", json_day(Some(d.due))),
        ("gap_from", json_day(d.gap.map(|g| g.0))),
        ("gap_to", json_day(d.gap.map(|g| g.1))),
        ("manual", json!(false)),
        ("recheck", json!(false)),
    ]
}

/// Puts a new certificate before or after the one of the same kind, so that only one of them counts.
fn link(x: &Change, id: i64, after: Option<i64>) -> Out<()> {
    let Some(new) = get::<Cert>(x.c, id)? else {
        return Ok(());
    };
    if let Some(old) = after.map(|a| get::<Cert>(x.c, a)).transpose()?.flatten() {
        x.update("certs", id, &[("newer_id", json!(old.newer))])?;
        return x.update("certs", old.id, &[("newer_id", json!(id))]);
    }
    let same = |c: &Cert| {
        let name = |c: &Cert| c.custom.as_deref().unwrap_or_default().to_lowercase();
        // The person's own company certificate must not hang on the made-up one, which goes away with the sample.
        c.kind == new.kind
            && name(c) == name(&new)
            && (c.vessel.is_some() || c.sample == new.sample)
    };
    let others: Vec<Cert> = rows(
        x.c,
        "WHERE vessel_id IS ?1 AND newer_id IS NULL AND id <> ?2 ORDER BY id",
        params![new.vessel, id],
    )?;
    for cur in others.iter().filter(|c| same(c)) {
        let older = match (new.expires, cur.expires) {
            (Some(n), Some(c)) => n < c,
            _ => new.issued.zip(cur.issued).is_some_and(|(n, c)| n < c),
        };
        if older {
            return x.update("certs", id, &[("newer_id", json!(cur.id))]);
        }
        x.update("certs", cur.id, &[("newer_id", json!(id))])?;
    }
    Ok(())
}

/// The end that bounds the bottom surveys of a vessel, and the day it was extended to.
fn bottom_end(x: &Change, vessel: i64) -> Out<Option<(Day, Option<Day>)>> {
    let list: Vec<Cert> = rows(
        x.c,
        "WHERE vessel_id = ?1 AND newer_id IS NULL AND form = 'full' ORDER BY id",
        [vessel],
    )?;
    let of = |kind: &str| {
        list.iter()
            .find(|c| c.kind == kind)
            .and_then(|c| Some((c.expires?, c.extended)))
    };
    Ok(of("safety_construction").or_else(|| of("class")))
}

/// The bottom surveys follow the certificates of the vessel.
fn bottoms(x: &Change, vessel: i64) -> Out<()> {
    let list: Vec<Item> = rows(
        x.c,
        "WHERE vessel_id = ?1 AND kind = 'bottom' AND handled = 'open'",
        [vessel],
    )?;
    let ends = bottom_end(x, vessel)?;
    for i in list {
        let Some(due) = i.last_on.map(|l| dates::bottom(l, ends)) else {
            continue;
        };
        if i.due == Some(due) {
            continue;
        }
        if i.manual || open_booking(x, i.id)?.is_some() {
            x.update("items", i.id, &[("recheck", json!(true))])?;
        } else {
            x.update(
                "items",
                i.id,
                &[
                    ("due", json_day(Some(due))),
                    ("opens", json_day(Some(rules::own_opens(due, None)))),
                ],
            )?;
        }
    }
    Ok(())
}

/// The whole certificate as it would be saved, for the panel. Called inside a change that is thrown away.
pub fn cert_preview(x: &Change, args: &Value) -> Rpc {
    let mut f = Form::new(args);
    let kinds: Vec<&'static str> = rules::KINDS.iter().map(|k| k.code).collect();
    let kind = f.one_of("kind", &kinds, "other");
    let form = f.one_of("form", &rules::FORMS, rules::default_form(kind));
    let (issued, expires) = (f.day("issued"), f.day("expires"));
    let mut terms = Terms {
        kind: kind.into(),
        form: form.into(),
        issued,
        expires: expires.filter(|_| form != "none"),
        cycle: None,
        extended: f.day("extended"),
    };
    let mut sent = args.clone();
    sent["form"] = json!(form);
    sent["sure"] = json!(true);
    // The name and the text are not checked while the dates are being typed.
    if kind == "other" {
        sent["custom"] = json!("-");
    }
    if let Some(old) = args["id"]
        .as_i64()
        .map(|id| get::<Cert>(x.c, id))
        .transpose()?
        .flatten()
    {
        sent["rev"] = json!(old.rev);
    }
    let kept = db::all(
        x.c,
        "SELECT id FROM items WHERE cert_id = ?1",
        [args["id"].as_i64()],
        |r| r.get::<_, i64>(0),
    )?;
    let saved = cert(x, &sent)?;
    let mut out = json!({ "items": [], "past": [] });
    if let Some(id) = saved["id"].as_i64() {
        let b = x.book()?;
        out["items"] = json!(b.cert_left(id));
        for i in out["items"].as_array_mut().into_iter().flatten() {
            if !i["id"].as_i64().is_some_and(|i| kept.contains(&i)) {
                i["id"] = Value::Null;
            }
        }
        out["past"] = json!(b.past(id));
        terms = b.certs.get(&id).map_or(terms, Cert::terms);
    }
    let months = rules::kind(kind).months.filter(|_| form == "full");
    let guess = || Some(add(issued?, months?));
    out["expires"] = json_day(terms.expires.or_else(guess).filter(|_| form != "none"));
    out["cycle"] = json_day(terms.cycle());
    out["cycle_shown"] = json!(terms.cycle_shown());
    out["short_mid"] = json!(terms.short_mid());
    out["form"] = json!(form);
    Ok(out)
}

// ---------- items ----------
pub fn item(x: &Change, args: &Value) -> Rpc {
    // An item of a certificate comes from its dates, so it cannot be added again by itself.
    let own = matches!(args["kind"].as_str(), Some("bottom" | "other") | None);
    let old: Option<Item> = match held(x, args, || Ok(!own || owner_gone(x, args)?))? {
        Held::New => None,
        Held::Here(v) => Some(v),
        Held::Stop(v) => return Ok(v),
    };
    let a = match &old {
        Some(v) => over(shown(x, "items", v.id)?, args),
        None => args.clone(),
    };
    let vessel = match &old {
        Some(i) => i.vessel,
        None => match owner(x, &a)? {
            Ok(v) => v,
            Err(no) => return Ok(no),
        },
    };
    let mut f = Form::new(&a);
    let kind = match &old {
        Some(i) => i.kind.clone(),
        None => f.one_of("kind", &["bottom", "other"], "other").to_string(),
    };
    if kind == "bottom" && vessel.is_none() {
        f.no("vessel", "bad.vessel_empty");
    }
    let name = if kind == "other" {
        f.some_text("name", 80)
    } else {
        None
    };
    if kind == "other" && name.is_none() {
        f.no("name", "bad.name_empty");
    }
    let last_on = f.day("last_on");
    if last_on.is_some_and(|d| d > x.today) {
        f.no("last_on", "bad.done_future");
    }
    let repeat = if kind == "other" {
        f.number("repeat", 1..=120, "bad.repeat")
    } else {
        None
    };
    let (opens, base, due) = (f.day("opens"), f.day("base"), f.day("due"));
    let gap = (f.day("gap_from"), f.day("gap_to"));
    // What the rule gives, and what was there before: a date that is neither was written by the person.
    let was = old.as_ref();
    let rule_due = match (&*kind, last_on) {
        ("bottom", Some(l)) => Some(dates::bottom(
            l,
            vessel.map(|v| bottom_end(x, v)).transpose()?.flatten(),
        )),
        ("other", Some(l)) => repeat.map(|m| add(l, m as i32)),
        _ => None,
    };
    let auto = was.is_none_or(|i| !i.manual);
    let untouched = was.is_some_and(|i| i.due == due);
    let from_rule = matches!(&*kind, "bottom" | "other") && rule_due.is_some();
    let sources_moved = was.is_some_and(|i| (i.last_on, i.repeat) != (last_on, repeat));
    let due = if from_rule && (due.is_none() || (auto && untouched && sources_moved)) {
        rule_due
    } else {
        due
    };
    let mut manual = was.is_some_and(|i| i.manual);
    let opens = if matches!(&*kind, "bottom" | "other") {
        let rule = due.map(|d| rules::own_opens(d, repeat));
        let kept = was.is_some_and(|i| i.opens == opens && !i.manual);
        if opens.is_none() || kept {
            rule
        } else {
            manual |= opens != rule;
            opens
        }
    } else {
        opens
    };
    if kind == "bottom" && due != rule_due {
        manual = true;
    }
    if let Some(i) = was.filter(|i| i.cert.is_some()) {
        manual |= (i.opens, i.base, i.due, i.gap) != (opens, base, due, gap.0.zip(gap.1));
    }
    if due.is_none() && kind != "bottom" {
        f.no("due", "bad.due_empty");
    }
    if let (Some(o), Some(d)) = (opens, due)
        && d < o
    {
        f.no("due", "bad.due_order");
    }
    match gap {
        (None, None) => {}
        (Some(a), Some(b))
            if a < b && opens.is_none_or(|o| o <= a) && due.is_none_or(|d| b <= d) => {}
        (None, _) => f.no("gap_from", "bad.date"),
        _ => f.no("gap_to", "bad.date"),
    }
    if let Some(no) = f.answer() {
        return Ok(no);
    }
    let cols = [
        ("vessel_id", json!(vessel)),
        ("kind", json!(kind)),
        ("name", json!(name)),
        ("opens", json_day(opens)),
        ("base", json_day(base)),
        ("due", json_day(due)),
        ("gap_from", json_day(gap.0)),
        ("gap_to", json_day(gap.1)),
        ("manual", json!(manual)),
        ("recheck", json!(false)),
        ("repeat_months", json!(repeat)),
        ("last_on", json_day(last_on)),
    ];
    let id = save(x, "items", was.map(|i| i.id), &cols)?;
    Ok(json!({ "id": id }))
}

/// Back to the dates the rule gives.
pub fn item_reset(x: &Change, args: &Value) -> Rpc {
    let i: Item = match held(x, args, || Ok(true))? {
        Held::New => return Err(user("error.gone")),
        Held::Here(v) => v,
        Held::Stop(v) => return Ok(v),
    };
    let cols = match i.cert.map(|c| get::<Cert>(x.c, c)).transpose()?.flatten() {
        Some(c) => match c
            .terms()
            .drafts()
            .into_iter()
            .find(|d| d.kind == i.kind && d.nth == i.nth)
        {
            Some(d) => draft_cols(&d),
            None => return Err(user("error.no_rule")),
        },
        None => {
            let ends = i.vessel.map(|v| bottom_end(x, v)).transpose()?.flatten();
            let due = match (&*i.kind, i.last_on, i.repeat) {
                ("bottom", Some(l), _) => Some(dates::bottom(l, ends)),
                ("other", Some(l), Some(m)) => Some(add(l, m as i32)),
                ("bottom", None, _) => None,
                _ => i.due,
            };
            let opens = due.map(|d| rules::own_opens(d, i.repeat));
            vec![
                ("due", json_day(due)),
                ("opens", json_day(opens)),
                ("base", Value::Null),
                ("gap_from", Value::Null),
                ("gap_to", Value::Null),
                ("manual", json!(false)),
                ("recheck", json!(false)),
            ]
        }
    };
    x.update("items", i.id, &cols)?;
    Ok(json!({ "id": i.id }))
}

fn open_booking(x: &Change, item: i64) -> Out<Option<i64>> {
    let sql = "SELECT b.id FROM booking_items JOIN bookings b ON b.id = booking_id WHERE item_id = ?1 AND b.status IN ('requested', 'ongoing')";
    Ok(db::one(x.c, sql, [item], |r| r.get(0))?)
}

fn title(x: &Change, i: &Item) -> Out<String> {
    let cert = i.cert.map(|c| get::<Cert>(x.c, c)).transpose()?.flatten();
    let cert = cert.map(|c| names::cert(x.texts, x.lang, &c.kind, c.custom.as_deref()));
    Ok(names::full(
        x.texts,
        x.lang,
        cert.as_deref(),
        &names::item(x.texts, x.lang, &i.kind, i.nth, i.name.as_deref()),
    ))
}

/// The intermediate survey stands in for the annual one whose window it was done in.
pub fn cover(x: &Change, mid: &Item, done: Day) -> Out<()> {
    let list: Vec<Item> = rows(
        x.c,
        "WHERE cert_id IS ?1 AND kind = 'annual' AND nth IN (2, 3) AND handled IN ('open', 'norecord')",
        [mid.cert],
    )?;
    for i in list
        .iter()
        .filter(|i| i.due.is_some() && rules::inside(done, i.opens, i.due, None))
    {
        x.update("items", i.id, &[("handled", json!("covered"))])?;
        leave_booking(x, i.id)?;
    }
    Ok(())
}

/// Takes an item out of its open booking. A booking with nothing left in it is canceled.
fn leave_booking(x: &Change, item: i64) -> Out<()> {
    if let Some(b) = open_booking(x, item)? {
        let row: Option<i64> = db::one(
            x.c,
            "SELECT id FROM booking_items WHERE booking_id = ?1 AND item_id = ?2",
            [b, item],
            |r| r.get(0),
        )?;
        if let Some(row) = row {
            x.delete("booking_items", row)?;
        }
        if db::count(
            x.c,
            "SELECT count(*) FROM booking_items WHERE booking_id = ?1",
            [b],
        )? == 0
        {
            x.update("bookings", b, &[("status", json!("canceled"))])?;
        }
    }
    Ok(())
}

fn warning(i: &Item, date: Day) -> Option<&'static str> {
    if i.kind == "renewal" && i.due.is_some_and(|d| date > d) {
        Some("warn.after_expiry")
    } else if !rules::inside(date, i.opens, i.due, i.gap) {
        Some("warn.outside")
    } else {
        None
    }
}

fn done_day(x: &Change, v: &Value) -> Result<Day, &'static str> {
    match v {
        Value::Null => Err("bad.done_empty"),
        Value::String(s) if s.trim().is_empty() => Err("bad.done_empty"),
        v => match v.as_str().and_then(|s| dates::read(s.trim())) {
            None => Err("bad.date"),
            Some(d) if d > x.today => Err("bad.done_future"),
            Some(d) => Ok(d),
        },
    }
}

/// Writes an item down as done on `date`. `cert` is the new certificate of a renewal; without one the item waits for it.
fn receive(x: &Change, i: &Item, date: &Value, cert: &Value) -> Rpc {
    let date = match done_day(x, date) {
        Ok(d) => d,
        Err(key) => return Ok(bad("date", key)),
    };
    let old = i.cert.map(|c| get::<Cert>(x.c, c)).transpose()?.flatten();
    let warn = warning(i, date);
    let mut handled = "done";
    let was = x.sample.replace(i.sample);
    if let (Some(old), "renewal") = (&old, &*i.kind) {
        if cert.is_object() {
            let mut new = json!({
                "vessel": old.vessel, "kind": old.kind, "custom": old.custom, "form": "full", "number": "", "issuer": old.issuer,
                "issued": dates::write(date), "expires": json_day(old.terms().next_expires(date)), "sure": true
            });
            for k in ["issued", "expires", "number", "issuer"] {
                if !cert[k].is_null() {
                    new[k] = cert[k].clone();
                }
            }
            let made = cert_after(x, &new, Some(old.id))?;
            let Some(id) = made["id"].as_i64() else {
                return Ok(made);
            };
            attach(x, id, &cert["files"])?;
        } else if old.newer.is_none() {
            handled = "waiting";
        }
    }
    x.update(
        "items",
        i.id,
        &[
            ("handled", json!(handled)),
            ("done_on", json_day(Some(date))),
            ("recheck", json!(false)),
        ],
    )?;
    if i.is_mid() {
        cover(x, i, date)?;
    }
    let next = match (&*i.kind, i.vessel, i.repeat) {
        ("bottom", Some(v), _) => Some(dates::bottom(date, bottom_end(x, v)?)),
        ("other", _, Some(m)) => Some(add(date, m as i32)),
        _ => None,
    };
    if let Some(due) = next {
        x.insert(
            "items",
            &[
                ("vessel_id", json!(i.vessel)),
                ("kind", json!(i.kind)),
                ("name", json!(i.name)),
                ("due", json_day(Some(due))),
                ("opens", json_day(Some(rules::own_opens(due, i.repeat)))),
                ("repeat_months", json!(i.repeat)),
                ("last_on", json_day(Some(date))),
            ],
        )?;
    }
    x.sample.set(was);
    Ok(json!({ "id": i.id, "warn": warn }))
}

pub fn complete(x: &Change, args: &Value) -> Rpc {
    let i: Item = match held(x, args, || Ok(true))? {
        Held::New => return Err(user("error.gone")),
        Held::Here(v) => v,
        Held::Stop(v) => return Ok(v),
    };
    if !matches!(&*i.handled, "open" | "waiting" | "norecord") {
        return Ok(bad("date", "bad.item_done"));
    }
    let booking = open_booking(x, i.id)?;
    let out = receive(x, &i, &args["date"], &args["cert"])?;
    if let Some(b) = booking.filter(|_| !refused(&out)) {
        let open = "SELECT count(*) FROM booking_items JOIN items i ON i.id = item_id WHERE booking_id = ?1 AND i.handled = 'open'";
        if db::count(x.c, open, [b])? == 0 {
            x.update("bookings", b, &[("status", json!("done"))])?;
        }
    }
    Ok(out)
}

pub fn complete_preview(x: &Change, args: &Value) -> Rpc {
    let i: Item =
        get(x.c, args["item"].as_i64().unwrap_or(0))?.ok_or_else(|| user("error.gone"))?;
    let date = args["date"].as_str().and_then(|s| dates::read(s.trim()));
    let cert = i
        .cert
        .filter(|_| i.kind == "renewal")
        .map(|c| get::<Cert>(x.c, c))
        .transpose()?
        .flatten();
    let expires = date
        .zip(cert.as_ref())
        .and_then(|(d, c)| c.terms().next_expires(d));
    Ok(
        json!({ "renewal": cert.is_some(), "expires": json_day(expires), "warn": date.and_then(|d| warning(&i, d)), "number": "", "issuer": cert.map(|c| c.issuer).unwrap_or_default() }),
    )
}

// ---------- files ----------
/// `files` are already in the plugin's folder: `[{path, name, size}]`.
pub fn attach(x: &Change, cert: i64, files: &Value) -> Out<()> {
    let files = files.as_array().map_or(&[][..], |f| f);
    let have = db::count(
        x.c,
        "SELECT count(*) FROM cert_files WHERE cert_id = ?1",
        [cert],
    )? as usize;
    if have + files.len() > FILES_MAX {
        return Err(user("bad.file_many"));
    }
    for f in files {
        x.insert(
            "cert_files",
            &[
                ("cert_id", json!(cert)),
                ("name", f["name"].clone()),
                ("path", f["path"].clone()),
                ("size", f["size"].clone()),
            ],
        )?;
    }
    Ok(())
}

// ---------- bookings ----------
pub fn booking(x: &Change, args: &Value) -> Rpc {
    let old: Option<Booking> = match held(x, args, || owner_gone(x, args))? {
        Held::New => None,
        Held::Here(v) => Some(v),
        Held::Stop(v) => return Ok(v),
    };
    let had = match &old {
        Some(b) => db::all(
            x.c,
            "SELECT item_id FROM booking_items WHERE booking_id = ?1",
            [b.id],
            |r| r.get::<_, i64>(0),
        )?,
        None => vec![],
    };
    let a = match &old {
        Some(v) => {
            let mut now = shown(x, "bookings", v.id)?;
            now["items"] = json!(had);
            over(now, args)
        }
        None => args.clone(),
    };
    let vessel = match &old {
        Some(b) => b.vessel,
        None => match owner(x, &a)? {
            Ok(v) => v,
            Err(no) => return Ok(no),
        },
    };
    let mut f = Form::new(&a);
    let texts = [
        ("office", 80),
        ("port", 80),
        ("mail_to", 200),
        ("note", 1000),
        ("subject", 200),
        ("body", 20_000),
    ];
    let mut cols: Vec<(&str, Value)> = texts
        .into_iter()
        .map(|(k, max)| (k, json!(f.text(k, max))))
        .collect();
    let (arrive, depart) = (f.day("arrive"), f.day("depart"));
    let (attend, attend_end) = (f.day("attend"), f.day("attend_end"));
    if depart.zip(arrive).is_some_and(|(d, a)| d < a) {
        f.no("depart", "bad.depart_order");
    }
    if attend_end.zip(attend).is_some_and(|(e, a)| e < a) {
        f.no("attend_end", "bad.end_order");
    }
    let time = f.some_text("time", 5);
    if time.as_deref().is_some_and(|t| !is_time(t)) {
        f.no("time", "bad.time");
    }
    let lang = crate::LANGS
        .into_iter()
        .find(|l| a["letter_lang"] == *l)
        .unwrap_or("en");
    let prep: Vec<Value> = a["prep"].as_array().into_iter().flatten().map(|p| json!({ "text": p["text"].as_str().unwrap_or_default().trim(), "done": p["done"] == true })).filter(|p| p["text"] != "").collect();
    if prep.len() > PREP_MAX
        || prep
            .iter()
            .any(|p| p["text"].as_str().is_some_and(|t| t.chars().count() > 200))
    {
        f.no("prep", "bad.too_long");
    }
    // Once it is over, what it was for stays.
    let open = old.as_ref().is_none_or(Booking::is_open);
    let picked = if open { ids(&a["items"]) } else { had.clone() };
    let mut taken = vec![];
    if picked.is_empty() && open {
        f.no("items", "bad.items_empty");
    }
    for id in picked.iter().filter(|i| !had.contains(i)) {
        match get::<Item>(x.c, *id)? {
            Some(i) if i.vessel == vessel && i.handled == "open" => {
                if open_booking(x, *id)?.is_some() {
                    taken.push((*id, title(x, &i)?));
                }
            }
            Some(i) if i.vessel == vessel => f.no("items", "bad.item_done"),
            _ => f.no("items", "bad.item_gone"),
        }
    }
    if let Some(no) = f.answer() {
        return Ok(no);
    }
    if !taken.is_empty() {
        let (ids, names): (Vec<i64>, Vec<String>) = taken.into_iter().unzip();
        return Ok(json!({ "taken": names, "taken_ids": ids }));
    }
    cols.extend([
        ("vessel_id", json!(vessel)),
        ("arrive", json_day(arrive)),
        ("depart", json_day(depart)),
        ("attend", json_day(attend)),
        ("attend_end", json_day(attend_end)),
        ("time", json!(time)),
        ("letter_lang", json!(lang)),
        ("letter_edited", json!(a["letter_edited"] == true)),
        ("prep", json!(prep)),
    ]);
    let id = save(x, "bookings", old.as_ref().map(|b| b.id), &cols)?;
    if open {
        for i in picked.iter().filter(|i| !had.contains(i)) {
            x.insert(
                "booking_items",
                &[("booking_id", json!(id)), ("item_id", json!(i))],
            )?;
        }
        for i in had.iter().filter(|i| !picked.contains(i)) {
            let row = db::count(
                x.c,
                "SELECT id FROM booking_items WHERE booking_id = ?1 AND item_id = ?2",
                [id, *i],
            )?;
            x.delete("booking_items", row)?;
        }
    }
    Ok(json!({ "id": id }))
}

pub fn is_time(t: &str) -> bool {
    t.len() == 5 && chrono::NaiveTime::parse_from_str(t, "%H:%M").is_ok()
}

pub fn booking_status(x: &Change, args: &Value) -> Rpc {
    let b: Booking = match held(x, args, || Ok(true))? {
        Held::New => return Err(user("error.gone")),
        Held::Here(v) => v,
        Held::Stop(v) => return Ok(v),
    };
    let to = args["status"].as_str().unwrap_or_default();
    let fits = match &*b.status {
        "requested" | "ongoing" => matches!(to, "requested" | "ongoing" | "canceled"),
        "canceled" => matches!(to, "requested" | "canceled"),
        _ => false,
    };
    if !fits {
        return Ok(bad("status", "bad.status"));
    }
    if b.status == "canceled" && to == "requested" {
        let items: Vec<Item> = rows(
            x.c,
            "WHERE id IN (SELECT item_id FROM booking_items WHERE booking_id = ?1)",
            [b.id],
        )?;
        if items.is_empty() {
            return Ok(bad("items", "bad.items_empty"));
        }
        for i in &items {
            if open_booking(x, i.id)?.is_some() {
                return Ok(bad("items", "bad.item_taken"));
            }
        }
        if items.iter().any(|i| i.handled != "open") {
            return Ok(bad("items", "bad.item_done"));
        }
    }
    x.update("bookings", b.id, &[("status", json!(to))])?;
    Ok(json!({ "id": b.id }))
}

/// Ends a booking: what was done is written down, the rest can be asked for again.
pub fn booking_complete(x: &Change, args: &Value) -> Rpc {
    let b: Booking = match held(x, args, || Ok(true))? {
        Held::New => return Err(user("error.gone")),
        Held::Here(v) => v,
        Held::Stop(v) => return Ok(v),
    };
    if !b.is_open() {
        return Ok(bad("status", "bad.status"));
    }
    let mut items: Vec<Item> = rows(
        x.c,
        "WHERE id IN (SELECT item_id FROM booking_items WHERE booking_id = ?1) ORDER BY id",
        [b.id],
    )?;
    let said = |i: &Item| {
        args["items"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|s| s["id"].as_i64() == Some(i.id))
    };
    let took = |i: &Item| said(i).is_some_and(|s| s["took"] == true);
    if !items.iter().any(|i| i.handled != "open" || took(i)) {
        return Ok(bad("items", "bad.all_skipped"));
    }
    // An annual survey that was done itself must not be written down as covered by the intermediate one.
    items.sort_by_key(Item::is_mid);
    let (mut wrong, mut warns) = (vec![], vec![]);
    for i in items.iter().filter(|i| i.handled == "open") {
        let Some(s) = said(i).filter(|_| took(i)) else {
            let row = db::count(
                x.c,
                "SELECT id FROM booking_items WHERE booking_id = ?1 AND item_id = ?2",
                [b.id, i.id],
            )?;
            x.delete("booking_items", row)?;
            continue;
        };
        let out = receive(x, i, &s["date"], &s["cert"])?;
        for one in out["bad"].as_array().into_iter().flatten() {
            wrong.push(json!({ "item": i.id, "field": one["field"], "key": one["key"] }));
        }
        if !out["warn"].is_null() {
            warns.push(json!({ "item": i.id, "key": out["warn"] }));
        }
    }
    if !wrong.is_empty() {
        return Ok(json!({ "bad": wrong }));
    }
    x.update("bookings", b.id, &[("status", json!("done"))])?;
    Ok(json!({ "id": b.id, "warn": warns }))
}

// ---------- deleting ----------
/// Everything that goes when some records go.
#[derive(Default, Debug)]
pub struct Reach {
    pub vessels: BTreeSet<i64>,
    pub certs: BTreeSet<i64>,
    pub items: BTreeSet<i64>,
    pub bookings: BTreeSet<i64>,
    pub ports: BTreeSet<i64>,
    pub fleets: BTreeSet<i64>,
    pub files: BTreeSet<i64>,
}

impl Reach {
    pub fn of(b: &crate::view::Book, what: &str, ids: &[i64]) -> Out<Self> {
        let mut r = Reach::default();
        let ids: BTreeSet<i64> = ids.iter().copied().take(MOST_IDS).collect();
        let (set, known): (&mut BTreeSet<i64>, Vec<i64>) = match what {
            "vessel" => (&mut r.vessels, b.vessels.keys().copied().collect()),
            "cert" => (&mut r.certs, b.certs.keys().copied().collect()),
            "item" => (&mut r.items, b.items.keys().copied().collect()),
            "booking" => (&mut r.bookings, b.bookings.keys().copied().collect()),
            "port" => (&mut r.ports, b.ports.iter().map(|p| p.id).collect()),
            "fleet" => (&mut r.fleets, b.fleets.iter().map(|f| f.id).collect()),
            _ => return Err(user("error.failed")),
        };
        set.extend(known.into_iter().filter(|i| ids.contains(i)));
        if set.is_empty() {
            return Err(user("error.gone"));
        }
        r.spread(b);
        Ok(r)
    }

    /// All that was made up, and what hangs on it.
    pub fn sample(b: &crate::view::Book) -> Self {
        let mut r = Reach {
            vessels: b
                .vessels
                .values()
                .filter(|x| x.sample)
                .map(|x| x.id)
                .collect(),
            certs: b
                .certs
                .values()
                .filter(|x| x.sample)
                .map(|x| x.id)
                .collect(),
            items: b
                .items
                .values()
                .filter(|x| x.sample)
                .map(|x| x.id)
                .collect(),
            bookings: b
                .bookings
                .values()
                .filter(|x| x.sample)
                .map(|x| x.id)
                .collect(),
            ports: b.ports.iter().filter(|x| x.sample).map(|x| x.id).collect(),
            fleets: b.fleets.iter().filter(|x| x.sample).map(|x| x.id).collect(),
            files: BTreeSet::new(),
        };
        r.spread(b);
        r
    }

    fn spread(&mut self, b: &crate::view::Book) {
        let on = |v: Option<i64>, set: &BTreeSet<i64>| v.is_some_and(|v| set.contains(&v));
        self.certs.extend(
            b.certs
                .values()
                .filter(|c| on(c.vessel, &self.vessels))
                .map(|c| c.id),
        );
        self.items.extend(
            b.items
                .values()
                .filter(|i| on(i.vessel, &self.vessels) || on(i.cert, &self.certs))
                .map(|i| i.id),
        );
        self.bookings.extend(
            b.bookings
                .values()
                .filter(|x| on(x.vessel, &self.vessels))
                .map(|x| x.id),
        );
        self.ports.extend(
            b.ports
                .iter()
                .filter(|p| self.vessels.contains(&p.vessel))
                .map(|p| p.id),
        );
        self.files.extend(
            b.files
                .iter()
                .filter(|(c, _)| self.certs.contains(c))
                .flat_map(|(_, f)| f.iter().map(|f| f.id)),
        );
    }

    /// Open bookings that lose something, by name.
    pub fn open(&self, b: &crate::view::Book) -> Vec<String> {
        let hit: BTreeSet<i64> = self
            .items
            .iter()
            .filter_map(|i| b.open_booking(*i))
            .map(|x| x.id)
            .collect();
        hit.iter()
            .map(|id| b.booking_name(&b.bookings[id]))
            .collect()
    }

    pub fn json(&self, b: &crate::view::Book) -> Value {
        json!({
            "vessels": self.vessels.len(), "certs": self.certs.len(), "items": self.items.len(), "bookings": self.bookings.len(), "ports": self.ports.len(),
            "files": self.files.len(), "open": self.open(b)
        })
    }

    pub fn remove(&self, x: &Change, b: &crate::view::Book) -> Out<()> {
        let pairs = db::all(
            x.c,
            "SELECT id, booking_id, item_id FROM booking_items",
            [],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            },
        )?;
        let (gone, stay): (Vec<_>, Vec<_>) = pairs
            .into_iter()
            .partition(|(_, k, i)| self.bookings.contains(k) || self.items.contains(i));
        for (row, ..) in &gone {
            x.delete("booking_items", *row)?;
        }
        let touched: BTreeSet<i64> = gone
            .iter()
            .map(|g| g.1)
            .filter(|k| !self.bookings.contains(k))
            .collect();
        for k in touched {
            if b.bookings[&k].is_open() && !stay.iter().any(|s| s.1 == k) {
                x.update("bookings", k, &[("status", json!("canceled"))])?;
            }
        }
        // The version before a deleted one becomes the latest again.
        let mut after = std::collections::BTreeMap::new();
        for c in b.certs.values() {
            let mut newer = c.newer;
            while let Some(n) = newer.filter(|n| self.certs.contains(n)) {
                newer = b.certs.get(&n).and_then(|c| c.newer);
            }
            if newer != c.newer && !self.certs.contains(&c.id) {
                after.insert(c.id, newer);
            }
        }
        for (id, newer) in after {
            x.update("certs", id, &[("newer_id", json!(newer))])?;
        }
        for f in b.fleets.iter().filter(|f| {
            !self.fleets.contains(&f.id) && f.vessels.iter().any(|v| self.vessels.contains(v))
        }) {
            let rest: Vec<i64> = f
                .vessels
                .iter()
                .copied()
                .filter(|v| !self.vessels.contains(v))
                .collect();
            x.update("fleets", f.id, &[("vessels", json!(rest))])?;
        }
        let all = [
            ("cert_files", &self.files),
            ("items", &self.items),
            ("bookings", &self.bookings),
            ("ports", &self.ports),
            ("certs", &self.certs),
            ("fleets", &self.fleets),
            ("vessels", &self.vessels),
        ];
        for (table, set) in all {
            for id in set {
                x.delete(table, *id)?;
            }
        }
        let owners: BTreeSet<i64> = self
            .certs
            .iter()
            .filter_map(|c| b.certs[c].vessel)
            .filter(|v| !self.vessels.contains(v))
            .collect();
        for v in owners {
            bottoms(x, v)?;
        }
        Ok(())
    }
}

pub fn delete(x: &Change, args: &Value) -> Rpc {
    let b = x.book()?;
    let r = Reach::of(
        &b,
        args["what"].as_str().unwrap_or_default(),
        &ids(&args["ids"]),
    )?;
    r.remove(x, &b)?;
    Ok(r.json(&b))
}

// ---------- what was read ----------
/// Saves the rows the person looked over. `files` go to every certificate among them.
pub fn read_save(x: &Change, list: &[Value], files: &Value) -> Rpc {
    let mut wrong = vec![];
    let mut n = 0;
    let mut made: Vec<(String, i64)> = vec![];
    // The certificates first: a survey in the same text may belong to one of them.
    let order = |r: &Value| {
        ["cert", "port", "reply"]
            .iter()
            .position(|t| r["type"] == *t)
            .unwrap_or(3)
    };
    let mut turns: Vec<(usize, &Value)> = list.iter().enumerate().collect();
    turns.sort_by_key(|(_, r)| order(r));
    for (at, r) in turns {
        let out = read_row(x, r, files, &mut made)?;
        if let Some(key) = out["bad"][0]["key"].as_str() {
            wrong.push(json!({ "row": at, "key": key }));
        } else if refused(&out) {
            wrong.push(json!({ "row": at, "key": "error.gone" }));
        } else {
            n += 1;
        }
    }
    if !wrong.is_empty() {
        wrong.sort_by_key(|w| w["row"].as_u64());
        return Ok(json!({ "bad": wrong }));
    }
    Ok(json!({ "n": n }))
}

fn read_row(x: &Change, r: &Value, files: &Value, made: &mut Vec<(String, i64)>) -> Rpc {
    if r["type"] == "reply" {
        return reply(x, &r["reply"]);
    }
    let vessel = if r["company"] == true {
        Value::Null
    } else if r["vessel"].is_i64() {
        r["vessel"].clone()
    } else if let Some(name) = r["new_vessel"]
        .as_str()
        .map(str::trim)
        .filter(|n| !n.is_empty())
    {
        match made.iter().find(|(m, _)| *m == name.to_lowercase()) {
            Some((_, id)) => json!(id),
            None => {
                let ship = &r["ship"];
                let mut new = json!({ "name": name, "sure": true });
                new["imo"] = if ship.is_object() {
                    &ship["imo"]
                } else {
                    &r["imo"]
                }
                .clone();
                for k in ["kind", "class", "flag", "gt"] {
                    new[k] = ship[k].clone();
                }
                let out = self::vessel(x, &new)?;
                let Some(id) = out["id"].as_i64() else {
                    return Ok(out);
                };
                made.push((name.to_lowercase(), id));
                json!(id)
            }
        }
    } else {
        return Ok(bad("vessel", "bad.vessel_empty"));
    };
    match r["type"].as_str() {
        Some("cert") => {
            let c = &r["cert"];
            let mut new = json!({ "vessel": vessel, "sure": true });
            for k in [
                "kind", "custom", "form", "number", "issuer", "issued", "expires", "past",
            ] {
                new[k] = c[k].clone();
            }
            let same = rows::<Cert>(
                x.c,
                "WHERE vessel_id IS ?1 AND kind IS ?2 AND expires IS ?3",
                params![vessel.as_i64(), c["kind"].as_str(), c["expires"].as_str()],
            )?;
            let same = same.into_iter().find(|s| {
                s.number == c["number"].as_str().unwrap_or_default().trim()
                    && s.custom.as_deref().unwrap_or_default()
                        == c["custom"].as_str().unwrap_or_default().trim()
            });
            let id = match same {
                Some(s) => s.id,
                None => {
                    let out = cert(x, &new)?;
                    let Some(id) = out["id"].as_i64() else {
                        return Ok(out);
                    };
                    id
                }
            };
            attach(x, id, files)?;
            Ok(json!({ "id": id }))
        }
        Some("port") => {
            if r["status"] == "same" {
                return Ok(json!({}));
            }
            let mut new = json!({ "vessel": vessel, "sure": true });
            for k in ["port", "arrive", "depart", "note"] {
                new[k] = r["port"][k].clone();
            }
            port(x, &new)
        }
        Some("done") => {
            let on = r["done_on"].as_str();
            // The certificate it belongs to may have come in with the same text.
            let i = match r["item"].as_i64() {
                None => crate::reader::item_for(x.c, vessel.as_i64(), &r["survey"], on)?,
                i => i,
            };
            let Some(i) = i else {
                return Ok(bad("item", "bad.items_empty"));
            };
            let Some(i) = get::<Item>(x.c, i)? else {
                return Ok(bad("item", "bad.item_gone"));
            };
            if i.handled == "done" && i.done_on.map(dates::write).as_deref() == on {
                return Ok(json!({ "id": i.id }));
            }
            complete(
                x,
                &json!({ "id": i.id, "rev": i.rev, "date": r["done_on"] }),
            )
        }
        _ => Err(user("error.failed")),
    }
}

/// The answer of an office changes only what it says something about.
fn reply(x: &Change, r: &Value) -> Rpc {
    let Some(b) = r["booking"]
        .as_i64()
        .map(|id| get::<Booking>(x.c, id))
        .transpose()?
        .flatten()
    else {
        return Ok(bad("booking", "bad.booking_empty"));
    };
    let mut new = json!({ "id": b.id, "rev": b.rev });
    for k in ["office", "attend", "attend_end", "time"] {
        if !r[k].is_null() && r[k] != "" {
            new[k] = r[k].clone();
        }
    }
    // A new day without an end leaves the old end behind it.
    if !new["attend"].is_null() && new["attend_end"].is_null() {
        new["attend_end"] = Value::Null;
    }
    let out = booking(x, &new)?;
    let to = r["status"]
        .as_str()
        .filter(|s| !s.is_empty() && *s != b.status);
    match to {
        Some(to) if !refused(&out) => {
            let rev = get::<Booking>(x.c, b.id)?.map(|b| b.rev);
            booking_status(x, &json!({ "id": b.id, "rev": rev, "status": to }))
        }
        _ => Ok(out),
    }
}
