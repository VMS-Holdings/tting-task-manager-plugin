//! What a person puts in, changes and takes out by hand. A wrong field is told, never thrown; every change goes through the journal.
use crate::book::Book;
use crate::checks;
use crate::model::{self, Fuel};
use crate::parse;
use crate::ports::{Port, REGIONS, plain};
use crate::rpc::{Out, Rpc, s, user};
use crate::sample::remove_ship;
use crate::store::{self, Journal, Offhire, Party, Report, Ship, Use};
use crate::time::{self, DAY, HOUR};
use crate::{db, view};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap};
use std::ops::RangeInclusive;

pub const NAME_MAX: usize = 60;
pub const NOTE_MAX: usize = 300;
pub const VOYAGE_NO_MAX: usize = 40;
pub const MILES: RangeInclusive<f64> = 0.0..=30_000.0;
pub const TONNES: RangeInclusive<f64> = 0.0..=20_000.0;
pub const CARGO: RangeInclusive<f64> = 0.0..=1_000_000.0;
pub const SHORE: RangeInclusive<f64> = 0.0..=100_000_000.0;
/// Lines of fuel in one list.
const LINES: usize = 200;
/// Reports in one go, from a text or a tool.
const ROWS: usize = 500;

/// The wrong fields: `[{ field, key, vars? }]` with a locale key under `bad`.
#[derive(Default)]
pub struct Wrong(Vec<Value>);

impl Wrong {
    pub fn add(&mut self, field: impl Into<String>, key: &str) {
        self.0.push(json!({ "field": field.into(), "key": key }));
    }

    fn vars(&mut self, field: impl Into<String>, key: &str, vars: Value) {
        self.0.push(json!({ "field": field.into(), "key": key, "vars": vars }));
    }

    pub fn one(field: &str, key: &str) -> Value {
        json!({ "errors": [{ "field": field, "key": key }] })
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn answer(self) -> Value {
        json!({ "errors": self.0 })
    }

    pub fn text(&mut self, field: &str, v: &Value, most: usize) -> String {
        let t = v.as_str().unwrap_or_default().trim().replace("\r\n", "\n").replace('\0', "");
        if t.chars().count() > most {
            self.add(field, "long");
        }
        t
    }

    /// One line of text that has to be there.
    fn name(&mut self, field: &str, v: &Value) -> String {
        let t = v.as_str().unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ");
        if t.is_empty() {
            self.add(field, "need");
        }
        self.text(field, &json!(t), NAME_MAX)
    }

    /// None when empty or wrong.
    pub fn number(&mut self, field: &str, v: &Value, range: RangeInclusive<f64>) -> Option<f64> {
        let n = match v {
            Value::Null => return None,
            Value::String(t) if t.trim().is_empty() => return None,
            Value::String(t) => parse::number(t, parse::Style::default()),
            v => v.as_f64(),
        };
        let Some(n) = n.filter(|n| n.is_finite()) else {
            self.add(field, "number");
            return None;
        };
        if !range.contains(&n) {
            self.add(field, "range");
            return None;
        }
        Some(n)
    }

    fn needed(&mut self, field: &str, v: &Value, range: RangeInclusive<f64>) -> f64 {
        let before = self.0.len();
        let n = self.number(field, v, range);
        if n.is_none() && self.0.len() == before {
            self.add(field, "need");
        }
        n.unwrap_or(0.0)
    }

    pub fn moment(&mut self, field: &str, v: &Value) -> Option<i64> {
        if v.is_null() || v.as_str().is_some_and(|t| t.trim().is_empty()) {
            self.add(field, "need");
            return None;
        }
        let at = v.as_i64().or_else(|| v.as_f64().filter(|f| f.fract() == 0.0).map(|f| f as i64)).filter(|at| known_time(*at));
        if at.is_none() {
            self.add(field, "date");
        }
        at
    }

    /// One of `list`; anything else is wrong.
    pub fn pick(&mut self, field: &str, v: &Value, list: &[&str]) -> String {
        let t = v.as_str().unwrap_or_default().to_string();
        if !list.contains(&t.as_str()) {
            self.add(field, if t.is_empty() { "need" } else { "range" });
        }
        t
    }
}

pub fn known_time(at: i64) -> bool {
    (time::start(1990)..time::start(2100)).contains(&at)
}

pub fn kg(t: f64) -> i64 {
    (t * 1000.0).round() as i64
}

fn done(id: i64, rev: i64, undo: String) -> Value {
    json!({ "ok": true, "id": id, "rev": rev, "undo": undo })
}

/// The form was opened on what is still there, or the person chose to write over it.
fn fresh(a: &Value, given: &Value, rev: i64) -> bool {
    a["force"] == true || given["rev"].as_i64() == Some(rev)
}

fn given_id(v: &Value) -> Option<i64> {
    v["id"].as_i64().filter(|id| *id > 0)
}

// ---------- reports ----------

/// `loose`: a port whose region is not known is taken and shows up among the checks. The form asks for it.
fn port(w: &mut Wrong, field: &str, v: &Value, loose: bool) -> Option<Port> {
    if v.is_null() {
        return None;
    }
    let one_line = |k: &str| s(v, k).split_whitespace().collect::<Vec<_>>().join(" ").chars().take(NAME_MAX).collect::<String>();
    let (code, name, region) = (one_line("code").to_uppercase(), one_line("name"), s(v, "region"));
    if code.is_empty() && name.is_empty() {
        return None;
    }
    if let Some(p) = Port::by_code(&code) {
        // The code decides under which rules a port is.
        return Some(Port { name: if name.is_empty() { p.name } else { name.replace('|', "/") }, ..p });
    }
    if !REGIONS.contains(&region.as_str()) && !(loose && region.is_empty()) {
        w.add(field, "region");
    }
    let name = if name.is_empty() { code } else { name };
    Some(Port { code: String::new(), name: name.replace(['|', '[', ']'], "/"), region })
}

/// Lines without a number are left out. Two lines of the same fuel and machine become one.
fn burnt(w: &mut Wrong, field: &str, v: &Value, fuels: &[Fuel]) -> Vec<Use> {
    let mut out: Vec<Use> = vec![];
    if v.as_array().is_some_and(|l| l.len() > LINES) {
        w.add(field, "long");
    }
    for (n, u) in v.as_array().into_iter().flatten().take(LINES).enumerate() {
        let Some(t) = w.number(&format!("{field}.{n}.t"), &u["t"], TONNES) else { continue };
        let (fuel, machine) = (s(u, "fuel"), Some(s(u, "machine")).filter(|m| !m.is_empty()).unwrap_or_else(|| "none".into()));
        if !fuels.iter().any(|f| f.id == fuel) {
            w.add(format!("{field}.{n}.fuel"), "need");
        }
        if !model::MACHINES.contains(&machine.as_str()) {
            w.add(format!("{field}.{n}.machine"), "need");
        }
        let kg = kg(t) as f64;
        match out.iter_mut().find(|x| x.fuel == fuel && x.machine == machine) {
            Some(x) if x.kg + kg > *TONNES.end() * 1000.0 => w.add(format!("{field}.{n}.t"), "range"),
            Some(x) => x.kg += kg,
            None => out.push(Use { fuel, machine, kg }),
        }
    }
    out
}

fn stock(w: &mut Wrong, field: &str, v: &Value, fuels: &[Fuel]) -> Vec<(String, i64)> {
    let list: Vec<Value> = v.as_array().into_iter().flatten().map(|u| json!({ "fuel": u["fuel"], "machine": "none", "t": u["t"] })).collect();
    burnt(w, field, &Value::Array(list), fuels).into_iter().map(|u| (u.fuel, u.kg as i64)).collect()
}

/// A report as the screen or a tool gives it. `at` goes before the names of its fields.
fn report_of(w: &mut Wrong, at: &str, v: &Value, ship: &Ship, fuels: &[Fuel], loose: bool) -> Report {
    let f = |name: &str| format!("{at}{name}");
    let when = w.moment(&f("at"), &v["at"]).unwrap_or(0);
    let kind = w.pick(&f("kind"), &v["kind"], &model::EVENTS);
    let mut r = Report { id: given_id(v).unwrap_or(0), ship: ship.id, at: when, sample: ship.sample, ..Report::default() };
    r.port = port(w, &f("port"), &v["port"], loose);
    if matches!(kind.as_str(), "dep" | "arr") && r.port.is_none() {
        w.add(f("port"), "port");
    }
    if kind == "dep" {
        r.to_port = port(w, &f("to_port"), &v["to_port"], loose);
    }
    if kind == "arr" && !s(v, "purpose").is_empty() {
        r.purpose = w.pick(&f("purpose"), &v["purpose"], &model::PURPOSES);
    }
    r.dist = w.number(&f("dist"), &v["dist"], MILES).map(|d| (d * 10.0).round() as i64);
    r.cargo = w.number(&f("cargo"), &v["cargo"], CARGO).map(|c| (c * 1000.0).round() / 1000.0);
    r.shore = w.number(&f("shore"), &v["shore"], SHORE).map(|x| x.round() as i64);
    r.voyage_no = w.text(&f("voyage_no"), &v["voyage_no"], VOYAGE_NO_MAX);
    r.note = w.text(&f("note"), &v["note"], NOTE_MAX);
    r.used = burnt(w, &f("used"), &v["used"], fuels);
    r.rob = stock(w, &f("rob"), &v["rob"], fuels);
    r.taken = stock(w, &f("taken"), &v["taken"], fuels);
    r.kind = kind;
    r
}

/// The same report, whatever order its fuels are in and however it came in.
pub fn same(a: &Report, b: &Report) -> bool {
    let sorted = |r: &Report| {
        let mut used: Vec<_> = r.used.iter().map(|u| (u.fuel.clone(), u.machine.clone(), u.kg.round() as i64)).collect();
        let (mut rob, mut taken) = (r.rob.clone(), r.taken.clone());
        used.sort();
        rob.sort();
        taken.sort();
        (used, rob, taken)
    };
    let rest = |r: &Report| (r.ship, r.at, r.kind.clone(), r.port.clone(), r.to_port.clone(), r.purpose.clone(), r.dist, r.cargo, r.shore, r.voyage_no.clone(), r.note.clone());
    rest(a) == rest(b) && sorted(a) == sorted(b)
}

pub fn report_save(c: &Connection, a: &Value, via: &str) -> Rpc {
    let v = &a["report"];
    let Some(ship) = store::ship(c, v["ship"].as_i64().unwrap_or(0))? else { return Ok(Wrong::one("ship", "need")) };
    let was = match given_id(v) {
        None => None,
        Some(id) => match store::report(c, id)? {
            None => return Ok(json!({ "gone": true })),
            Some(r) if !fresh(a, v, r.rev) => return Ok(json!({ "conflict": r.json() })),
            r => r,
        },
    };
    let mut w = Wrong::default();
    let mut r = report_of(&mut w, "", v, &ship, &store::fuels(c)?, false);
    if !w.is_empty() {
        return Ok(w.answer());
    }
    if let Some(there) = store::report_at(c, ship.id, r.at)?.filter(|x| x.id != r.id) {
        return Ok(json!({ "clash": there.json() }));
    }
    let mut j = Journal::default();
    r.via = was.as_ref().map_or(via.to_string(), |w| w.via.clone());
    let (id, rev) = match was {
        Some(w) => {
            j.update(c, "reports", w.id, &store::report_cols(&r))?;
            (w.id, w.rev + 1)
        }
        None => (j.insert(c, "reports", &store::report_cols(&r))?, 1),
    };
    Ok(done(id, rev, j.close(c)?))
}

pub fn report_delete(c: &Connection, id: i64) -> Rpc {
    remove(c, "reports", id)
}

fn remove(c: &Connection, table: &str, id: i64) -> Rpc {
    if store::row(c, table, &id.into())?.is_null() {
        return Ok(json!({ "gone": true }));
    }
    let mut j = Journal::default();
    j.delete(c, table, id)?;
    Ok(json!({ "ok": true, "id": id, "undo": j.close(c)? }))
}

pub fn range(c: &Connection, a: &Value) -> Out<Vec<Report>> {
    let (from, to) = (a["from"].as_i64().unwrap_or(i64::MAX), a["to"].as_i64().unwrap_or(i64::MIN));
    Ok(store::reports(c, a["ship"].as_i64().unwrap_or(0))?.into_iter().filter(|r| from <= r.at && r.at < to).collect())
}

pub fn reports_delete(c: &Connection, ids: &[i64]) -> Rpc {
    let mut j = Journal::default();
    for id in ids {
        j.delete(c, "reports", *id)?;
    }
    Ok(json!({ "ok": true, "n": ids.len(), "undo": j.close(c)? }))
}

/// Puts rows of one ship in and writes over those of the same time. A row's `rev` is that of the report it was shown to write over,
/// 0 for none: when that is no longer so, nothing is saved and the rows come back with what is there now.
pub fn rows_save(c: &Connection, a: &Value, via: &str) -> Rpc {
    let Some(ship) = store::ship(c, a["ship"].as_i64().unwrap_or(0))? else { return Ok(Wrong::one("ship", "need")) };
    let (fuels, mut w) = (store::fuels(c)?, Wrong::default());
    let list = a["rows"].as_array().cloned().unwrap_or_default();
    if list.is_empty() || list.len() > ROWS {
        return Ok(Wrong::one("rows", if list.is_empty() { "need" } else { "long" }));
    }
    let mut rows: Vec<(Report, Option<Report>)> = vec![];
    let mut changed = false;
    for (n, v) in list.iter().enumerate() {
        let before = w.0.len();
        let mut r = report_of(&mut w, &format!("{n}."), v, &ship, &fuels, true);
        r.via = via.into();
        if rows.iter().any(|(x, _)| x.at == r.at) && w.0.len() == before {
            w.add(format!("{n}.at"), "taken");
        }
        let there = store::report_at(c, ship.id, r.at)?;
        changed |= v["rev"].as_i64().is_some_and(|rev| rev != there.as_ref().map_or(0, |t| t.rev));
        rows.push((r, there));
    }
    if !w.is_empty() {
        return Ok(w.answer());
    }
    if changed {
        let shown = |(r, there): &(Report, Option<Report>)| {
            let mut v = r.json();
            (v["id"], v["rev"]) = (json!(0), json!(there.as_ref().map_or(0, |t| t.rev)));
            json!({ "report": v, "marks": {}, "exists": there.as_ref().map(Report::json) })
        };
        return Ok(json!({ "changed": rows.iter().map(shown).collect::<Vec<_>>() }));
    }
    let mut j = Journal::default();
    let ids = put(c, &mut j, &rows)?;
    Ok(json!({ "ok": true, "n": ids.len(), "ids": ids, "undo": j.close(c)? }))
}

pub fn put(c: &Connection, j: &mut Journal, rows: &[(Report, Option<Report>)]) -> Out<Vec<i64>> {
    let mut ids = vec![];
    for (r, there) in rows {
        ids.push(match there {
            Some(t) => {
                j.update(c, "reports", t.id, &store::report_cols(r))?;
                t.id
            }
            None => j.insert(c, "reports", &store::report_cols(r))?,
        });
    }
    Ok(ids)
}

/// A departure and an arrival at once, and the next departure when the ship has left again.
pub fn voyage_save(c: &Connection, a: &Value) -> Rpc {
    let Some(ship) = store::ship(c, a["ship"].as_i64().unwrap_or(0))? else { return Ok(Wrong::one("ship", "need")) };
    let (fuels, mut w) = (store::fuels(c)?, Wrong::default());
    let mut places = vec![];
    for field in ["from", "to"] {
        places.push(port(&mut w, field, &a[field], false));
        if places.last() == Some(&None) {
            w.add(field, "port");
        }
    }
    let to = places.pop().flatten();
    let from = places.pop().flatten();
    let (dep, arr) = (w.moment("dep", &a["dep"]), w.moment("arr", &a["arr"]));
    let left = if a["left_at"].is_null() || a["left_at"] == "" { None } else { w.moment("left_at", &a["left_at"]) };
    if dep.zip(arr).is_some_and(|(d, x)| x <= d) {
        w.add("arr", "order");
    }
    if arr.zip(left).is_some_and(|(x, l)| l <= x) {
        w.add("left_at", "order");
    }
    let dist = w.needed("dist", &a["dist"], MILES);
    let (sea, berth) = (burnt(&mut w, "sea", &a["sea"], &fuels), burnt(&mut w, "berth", &a["berth"], &fuels));
    // Fuel belongs to the report after it, so the stay needs its end.
    if !berth.is_empty() && a["left_at"].is_null() {
        w.add("left_at", "need");
    }
    let cargo = w.number("cargo", &a["cargo"], CARGO);
    let voyage_no = w.text("voyage_no", &a["voyage_no"], VOYAGE_NO_MAX);
    let (true, Some(dep), Some(arr)) = (w.is_empty(), dep, arr) else { return Ok(w.answer()) };
    let blank = Report { ship: ship.id, via: "voyage".into(), sample: ship.sample, ..Report::default() };
    let first = Report { at: dep, kind: "dep".into(), port: from.clone(), to_port: to.clone(), cargo, voyage_no, ..blank.clone() };
    let mut rows = vec![
        (first, None),
        (Report { at: arr, kind: "arr".into(), port: to.clone(), dist: Some((dist * 10.0).round() as i64), used: sea, ..blank.clone() }, None),
    ];
    if let Some(at) = left {
        rows.push((Report { at, kind: "dep".into(), port: to, used: berth, ..blank }, None));
    }
    for there in store::reports(c, ship.id)?.into_iter().filter(|r| dep <= r.at && r.at <= left.unwrap_or(arr)) {
        // The last voyage put in this way ended with this very departure. It only lacks where to.
        let open = there.via == "voyage" && there.kind == "dep" && there.at == dep && there.to_port.is_none() && there.voyage_no.is_empty() && there.cargo.is_none();
        if !open || there.port.as_ref().zip(from.as_ref()).is_none_or(|(x, y)| !x.same(y)) {
            return Ok(json!({ "clash": there.json() }));
        }
        let r = &mut rows[0];
        (r.0.used, r.0.dist, r.0.rob, r.0.taken, r.0.shore, r.0.note) = (there.used.clone(), there.dist, there.rob.clone(), there.taken.clone(), there.shore, there.note.clone());
        r.1 = Some(there);
    }
    let mut j = Journal::default();
    let ids = put(c, &mut j, &rows)?;
    Ok(json!({ "ok": true, "ids": ids, "undo": j.close(c)? }))
}

/// An empty report to fill in, with what most likely comes next.
pub fn blank(c: &Connection, ship: i64) -> Rpc {
    let ship = store::ship(c, ship)?.ok_or_else(|| user("error.no_ship"))?;
    let list = store::reports(c, ship.id)?;
    let prev = list.last();
    let kind = match prev.map(|p| p.kind.as_str()) {
        None | Some("arr") => "dep",
        Some("anchor") => "weigh",
        _ => "noon",
    };
    let now = time::now().div_euclid(HOUR) * HOUR;
    let mut r = Report { ship: ship.id, kind: kind.into(), via: "form".into(), sample: ship.sample, ..Report::default() };
    r.at = prev.map_or(now, |p| if p.at + DAY <= now { p.at + DAY } else { now.max(p.at + HOUR) });
    if prev.is_some_and(|p| p.kind == "arr") {
        r.port = prev.and_then(|p| p.port.clone());
    }
    let mut v = r.json();
    v["used"] = list.iter().rev().find(|p| !p.used.is_empty()).map_or(json!([]), |p| p.used.iter().map(|u| json!({ "fuel": u.fuel, "machine": u.machine, "t": null })).collect());
    Ok(json!({ "report": v, "prev": prev.map(Report::json) }))
}

/// What a report that is still being typed comes to.
pub fn preview(c: &Connection, a: &Value) -> Rpc {
    let v = &a["report"];
    let nothing = json!({ "hours": null, "speed": null, "co2e": null, "state": null, "first": false, "warn": null });
    let Some(ship) = store::ship(c, v["ship"].as_i64().unwrap_or(0))? else { return Ok(nothing) };
    let mut w = Wrong::default();
    let mut r = report_of(&mut w, "", v, &ship, &store::fuels(c)?, true);
    if r.at == 0 || r.kind.is_empty() {
        return Ok(nothing);
    }
    let own = given_id(v);
    // An id no saved report has.
    r.id = own.unwrap_or(-1);
    let (id, at, typed) = (r.id, r.at, r.clone());
    let mut list = store::reports(c, ship.id)?;
    list.retain(|x| x.id != id && x.at != at);
    list.push(r);
    list.sort_by_key(|x| x.at);
    let b = Book::new(ship, store::fuels(c)?, list, store::offhires(c, typed.ship)?, vec![]);
    let Some(leg) = b.legs.iter().find(|l| b.reports[l.end].id == id) else {
        return Ok(json!({ "hours": null, "speed": null, "co2e": null, "state": null, "first": true, "warn": null }));
    };
    let t = b.sum(&b.pieces(leg.from, leg.to));
    let hours = (leg.to - leg.from) as f64 / HOUR as f64;
    let speed = typed.dist.filter(|d| *d > 0 && leg.state == crate::book::State::Sea).map(|d| d as f64 / 10.0 / hours);
    // What is only missing may still be typed.
    let missing = ["no_fuel", "no_port_fuel", "no_distance", "no_region", "no_proof", "no_slip"];
    let warn = checks::run(&b, &Default::default(), time::now()).into_iter().find(|k| k.report == id && !missing.contains(&k.kind));
    Ok(json!({ "hours": hours, "speed": speed, "co2e": (t.uncounted == 0.0).then_some(t.burn.co2e), "state": leg.state.code(), "first": false,
        "warn": warn.map(|k| json!({ "kind": k.kind, "vars": k.vars })) }))
}

// ---------- ships ----------

/// The seven digits of an IMO number, whose last one follows from the others.
pub fn imo(text: &str) -> Option<String> {
    let t = text.trim().to_uppercase();
    let t = t.strip_prefix("IMO").unwrap_or(&t).trim_start_matches([' ', ':', '.']).trim().to_string();
    let d: Vec<u32> = t.chars().map(|c| c.to_digit(10)).collect::<Option<_>>()?;
    (d.len() == 7 && d[..6].iter().zip((2..=7).rev()).map(|(x, k)| x * k).sum::<u32>() % 10 == d[6]).then_some(t)
}

pub fn ship_save(c: &Connection, a: &Value) -> Rpc {
    let v = &a["ship"];
    let all = store::ships(c)?;
    let was = match given_id(v) {
        None => None,
        Some(id) => match all.iter().find(|x| x.id == id) {
            None => return Ok(json!({ "gone": true })),
            Some(x) if !fresh(a, v, x.rev) => return Ok(json!({ "conflict": x.json() })),
            x => x,
        },
    };
    let others = || all.iter().filter(|x| was.is_none_or(|w| w.id != x.id));
    let mut w = Wrong::default();
    let name = w.name("name", &v["name"]);
    if others().any(|x| x.name.to_lowercase() == name.to_lowercase()) {
        w.add("name", "taken");
    }
    let typed = v["imo"].as_i64().map_or_else(|| s(v, "imo"), |n| n.to_string());
    let number = imo(&typed);
    if !typed.is_empty() && number.is_none() {
        w.add("imo", "imo");
    } else if number.is_some() && others().any(|x| x.imo == number) {
        w.add("imo", "taken");
    }
    let kind = w.pick("kind", &v["kind"], &model::KINDS);
    let gt = w.needed("gt", &v["gt"], 1.0..=1_000_000.0).round() as i64;
    let dwt = w.number("dwt", &v["dwt"], 1.0..=1_000_000.0).map(|d| d.round() as i64);
    let ice = if s(v, "ice").is_empty() { String::new() } else { w.pick("ice", &v["ice"], &model::ICES) };
    let engines = model::ENGINES.map(|(e, _)| e);
    let mut engine = |k: &str| if s(v, k).is_empty() { String::new() } else { w.pick(k, &v[k], &engines) };
    let (main, aux) = (engine("lng_main"), engine("lng_aux"));
    if !w.is_empty() {
        return Ok(w.answer());
    }
    let cols = [
        ("name", json!(name)),
        ("imo", json!(number)),
        ("kind", json!(kind)),
        ("gt", json!(gt)),
        ("dwt", json!(dwt)),
        ("ice", json!(ice)),
        ("lng_main", json!(main)),
        ("lng_aux", json!(aux)),
    ];
    let mut j = Journal::default();
    let (id, rev) = keep(c, &mut j, "ships", was.map(|w| (w.id, w.rev)), &cols)?;
    Ok(done(id, rev, j.close(c)?))
}

fn keep(c: &Connection, j: &mut Journal, table: &str, was: Option<(i64, i64)>, cols: &[(&str, Value)]) -> Out<(i64, i64)> {
    Ok(match was {
        Some((id, rev)) => {
            j.update(c, table, id, cols)?;
            (id, rev + 1)
        }
        None => (j.insert(c, table, cols)?, 1),
    })
}

pub fn ship_count(c: &Connection, id: i64) -> Rpc {
    let n = |table: &str| db::count(c, &format!("SELECT count(*) FROM {table} WHERE ship = ?1"), [id]);
    Ok(json!({ "reports": n("reports")?, "offhires": n("offhires")?, "parties": n("parties")? }))
}

pub fn ship_delete(c: &Connection, id: i64) -> Rpc {
    if store::ship(c, id)?.is_none() {
        return Ok(json!({ "gone": true }));
    }
    let mut j = Journal::default();
    remove_ship(c, &mut j, id)?;
    Ok(json!({ "ok": true, "id": id, "undo": j.close(c)? }))
}

pub fn year_save(c: &Connection, a: &Value) -> Rpc {
    let Some(ship) = store::ship(c, a["ship"].as_i64().unwrap_or(0))? else { return Ok(json!({ "gone": true })) };
    let mut w = Wrong::default();
    let year = w.needed("year", &a["year"], 1990.0..=2100.0) as i64;
    let carry = w.number("carry", &a["carry"], -1e7..=1e7).unwrap_or(0.0);
    let deficits = w.number("deficits", &a["deficits"], 1.0..=20.0).unwrap_or(1.0).round() as i64;
    if !w.is_empty() {
        return Ok(w.answer());
    }
    let (had, times, rev) = store::ship_year(c, ship.id, year)?;
    if !fresh(a, a, rev) {
        return Ok(json!({ "conflict": { "carry": had, "deficits": times, "rev": rev } }));
    }
    let mut j = Journal::default();
    let id = format!("{}:{year}", ship.id);
    let cols = [("carry", json!(carry)), ("deficits", json!(deficits))];
    if rev > 0 {
        j.update(c, "ship_years", id, &cols)?;
    } else {
        let more = [("id", json!(id)), ("ship", json!(ship.id)), ("year", json!(year)), ("sample", json!(ship.sample))];
        j.insert(c, "ship_years", &[&cols[..], &more[..]].concat())?;
    }
    Ok(json!({ "ok": true, "rev": rev + 1, "undo": j.close(c)? }))
}

// ---------- offhire and parties ----------

/// Tonnes of each fuel that a span can keep out: all that the reports over it say, less what other spans take from the same reports.
fn free_in(b: &Book, from: i64, to: i64, but: Option<i64>) -> HashMap<String, f64> {
    let mut out: HashMap<String, f64> = HashMap::new();
    let legs: BTreeSet<usize> = b.pieces(from, to).iter().map(|p| p.leg).collect();
    let burnt = |leg: usize| &b.reports[b.legs[leg].end].used;
    for u in legs.iter().flat_map(|n| burnt(*n)) {
        *out.entry(u.fuel.clone()).or_default() += u.kg / 1000.0;
    }
    for o in b.offhires.iter().filter(|o| Some(o.id) != but) {
        let pieces = b.pieces(o.start, o.stop);
        let span: i64 = pieces.iter().map(|p| p.to - p.from).sum();
        for p in pieces.iter().filter(|p| legs.contains(&p.leg)) {
            let (used, share) = o.used.as_ref().map_or_else(|| (burnt(p.leg), p.share), |l| (l, (p.to - p.from) as f64 / span as f64));
            for u in used {
                if let Some(t) = out.get_mut(&u.fuel) {
                    *t = (*t - u.kg / 1000.0 * share).max(0.0);
                }
            }
        }
    }
    out
}

pub fn offhire_save(c: &Connection, a: &Value) -> Rpc {
    let v = &a["offhire"];
    let Some(ship) = store::ship(c, v["ship"].as_i64().unwrap_or(0))? else { return Ok(Wrong::one("ship", "need")) };
    let b = Book::load(c, ship.id)?;
    let was = match given_id(v) {
        None => None,
        Some(id) => match b.offhires.iter().find(|o| o.id == id) {
            None => return Ok(json!({ "gone": true })),
            Some(o) if !fresh(a, v, o.rev) => return Ok(json!({ "conflict": o.json() })),
            o => o,
        },
    };
    let mut w = Wrong::default();
    let (start, stop) = (w.moment("start", &v["start"]), w.moment("stop", &v["stop"]));
    let reason = w.pick("reason", &v["reason"], &model::OFFHIRE_REASONS);
    let used = burnt(&mut w, "used", &v["used"], &b.fuels);
    let note = w.text("note", &v["note"], NOTE_MAX);
    if let Some((start, stop)) = start.zip(stop) {
        if stop <= start {
            w.add("stop", "order");
        } else if b.offhires.iter().any(|o| was.is_none_or(|w| w.id != o.id) && o.start < stop && start < o.stop) {
            w.add("start", "overlap");
        } else {
            let had = free_in(&b, start, stop, was.map(|o| o.id));
            let mut said: HashMap<&str, f64> = HashMap::new();
            for (n, u) in used.iter().enumerate() {
                let sum = said.entry(&u.fuel).or_default();
                *sum += u.kg / 1000.0;
                let there = had.get(&u.fuel).copied().unwrap_or(0.0);
                if *sum > there + 0.0005 {
                    w.vars(format!("used.{n}.t"), "over_used", json!({ "fuel": b.fuel(&u.fuel).map_or(u.fuel.as_str(), |f| &f.name), "n": (there * 1000.0).round() / 1000.0 }));
                }
            }
        }
    }
    if !w.is_empty() {
        return Ok(w.answer());
    }
    let kept = if used.is_empty() { String::new() } else { store::kept_uses(&used) };
    let cols = [
        ("ship", json!(ship.id)),
        ("start", json!(start)),
        ("stop", json!(stop)),
        ("reason", json!(reason)),
        ("used", json!(kept)),
        ("note", json!(note)),
        ("sample", json!(ship.sample)),
    ];
    let mut j = Journal::default();
    let (id, rev) = keep(c, &mut j, "offhires", was.map(|o: &Offhire| (o.id, o.rev)), &cols)?;
    Ok(done(id, rev, j.close(c)?))
}

pub fn offhire_delete(c: &Connection, id: i64) -> Rpc {
    remove(c, "offhires", id)
}

/// The most of a ship that is given out at any one time. `list` holds start, stop and share.
pub fn most_shared(list: &[(i64, Option<i64>, f64)]) -> f64 {
    let at = |t: i64| list.iter().filter(|(a, z, _)| *a <= t && z.is_none_or(|z| t < z)).map(|x| x.2).sum::<f64>();
    list.iter().map(|x| at(x.0)).fold(0.0, f64::max)
}

pub fn party_save(c: &Connection, a: &Value) -> Rpc {
    let v = &a["party"];
    let Some(ship) = store::ship(c, v["ship"].as_i64().unwrap_or(0))? else { return Ok(Wrong::one("ship", "need")) };
    let all = store::parties(c, ship.id)?;
    let was = match given_id(v) {
        None => None,
        Some(id) => match all.iter().find(|p| p.id == id) {
            None => return Ok(json!({ "gone": true })),
            Some(p) if !fresh(a, v, p.rev) => return Ok(json!({ "conflict": p.json() })),
            p => p,
        },
    };
    let mut w = Wrong::default();
    let name = w.name("name", &v["name"]);
    let start = w.moment("start", &v["start"]);
    let stop = if v["stop"].is_null() || v["stop"] == "" { None } else { w.moment("stop", &v["stop"]) };
    if start.zip(stop).is_some_and(|(a, z)| z <= a) {
        w.add("stop", "order");
    }
    let hundredths = (w.needed("share", &v["share"], 0.0..=100.0) * 100.0).round() as i64;
    let settles = ["eu", "uk", "fueleu"].map(|k| v[k] == true);
    if !settles.contains(&true) {
        w.add("settle", "settle");
    }
    if let (true, Some(start)) = (w.is_empty(), start) {
        let mut list: Vec<_> = all.iter().filter(|p| was.is_none_or(|w| w.id != p.id)).map(|p| (p.start, p.stop, p.share)).collect();
        list.push((start, stop, hundredths as f64 / 1e4));
        if most_shared(&list) > 1.0 + 1e-9 {
            w.add("share", "over_share");
        }
    }
    if !w.is_empty() {
        return Ok(w.answer());
    }
    let cols = [
        ("ship", json!(ship.id)),
        ("name", json!(name)),
        ("start", json!(start)),
        ("stop", json!(stop)),
        ("share", json!(hundredths)),
        ("eu", json!(settles[0])),
        ("uk", json!(settles[1])),
        ("fueleu", json!(settles[2])),
        ("sample", json!(ship.sample)),
    ];
    let mut j = Journal::default();
    let (id, rev) = keep(c, &mut j, "parties", was.map(|p: &Party| (p.id, p.rev)), &cols)?;
    Ok(done(id, rev, j.close(c)?))
}

pub fn party_delete(c: &Connection, id: i64) -> Rpc {
    remove(c, "parties", id)
}

// ---------- fuels ----------

pub fn fuel_save(c: &Connection, a: &Value) -> Rpc {
    let v = &a["fuel"];
    let all = store::fuels(c)?;
    let id = s(v, "id");
    let was = all.iter().find(|f| f.id == id);
    if !id.is_empty() {
        match was {
            None => return Ok(json!({ "gone": true })),
            Some(f) if !fresh(a, v, f.rev) => return Ok(json!({ "conflict": f.json() })),
            _ => {}
        }
    }
    let mut w = Wrong::default();
    let slip = w.number("slip", &v["slip"], 0.0..=1.0);
    let mut j = Journal::default();
    if let Some(f) = was.filter(|f| !f.own) {
        if !f.id.starts_with("LPG") {
            return Ok(Wrong::one("name", "range"));
        }
        if !w.is_empty() {
            return Ok(w.answer());
        }
        let there = !store::row(c, "fuels", &f.id.clone().into())?.is_null();
        if there {
            j.update(c, "fuels", f.id.clone(), &[("slip", json!(slip))])?;
        } else {
            // The built-in fuel counts as rev 1, so a form opened before this one is told.
            let cols = [("id", json!(f.id)), ("name", json!(f.name)), ("class", json!(f.class)), ("co2", json!(f.co2)), ("ch4", json!(f.ch4)), ("n2o", json!(f.n2o)), ("slip", json!(slip)), ("lcv", json!(f.lcv)), ("rev", json!(2))];
            j.insert(c, "fuels", &cols)?;
        }
        return Ok(json!({ "ok": true, "id": f.id, "rev": f.rev + 1, "undo": j.close(c)? }));
    }
    let name = w.name("name", &v["name"]);
    let is = |x: &str| plain(x) == plain(&name);
    // Its built-in fuels also go by their ids and by each half of "MGO/MDO". A name kept from an older version stays allowed.
    let like_built_in = |f: &Fuel| !f.own && (is(&f.id) || f.name.split('/').any(is)) && was.is_none_or(|w| !is(&w.name));
    if all.iter().any(|f| f.id != id && (is(&f.name) || like_built_in(f))) {
        w.add("name", "taken");
    }
    let class = w.pick("class", &v["class"], &["fossil", "bio", "synth"]);
    let (co2, ch4, n2o) = (w.needed("co2", &v["co2"], 0.0..=10.0), w.needed("ch4", &v["ch4"], 0.0..=1.0), w.needed("n2o", &v["n2o"], 0.0..=1.0));
    let lcv = w.needed("lcv", &v["lcv"], 0.001..=0.2);
    // A fossil fuel's E is what its making and carrying adds. Without it FuelEU would come out too clean.
    let e = if class == "fossil" { Some(w.needed("e", &v["e"], -500.0..=1000.0)) } else { w.number("e", &v["e"], -500.0..=1000.0) };
    if !w.is_empty() {
        return Ok(w.answer());
    }
    let cols = [
        ("name", json!(name)),
        ("class", json!(class)),
        ("co2", json!(co2)),
        ("ch4", json!(ch4)),
        ("n2o", json!(n2o)),
        ("slip", json!(slip)),
        ("lcv", json!(lcv)),
        ("e", json!(e)),
        ("certified", json!(v["certified"] == true && class != "fossil")),
    ];
    let (id, rev) = match was {
        Some(f) => {
            j.update(c, "fuels", f.id.clone(), &cols)?;
            (f.id.clone(), f.rev + 1)
        }
        None => {
            let id = (1..).map(|n| format!("OWN{n}")).find(|id| all.iter().all(|f| f.id != *id)).unwrap_or_default();
            j.insert(c, "fuels", &[&cols[..], &[("id", json!(id))]].concat())?;
            (id, 1)
        }
    };
    Ok(json!({ "ok": true, "id": id, "rev": rev, "undo": j.close(c)? }))
}

pub fn fuel_used(c: &Connection, id: &str) -> Out<bool> {
    let mark = format!("%\"f\":{}%", json!(id));
    let n = db::count(c, "SELECT (SELECT count(*) FROM reports WHERE used LIKE ?1 OR rob LIKE ?1 OR taken LIKE ?1) + (SELECT count(*) FROM offhires WHERE used LIKE ?1)", [mark])?;
    Ok(n > 0)
}

pub fn fuel_delete(c: &Connection, id: &str) -> Rpc {
    if !store::fuels(c)?.iter().any(|f| f.id == id && f.own) {
        return Ok(json!({ "gone": true }));
    }
    if fuel_used(c, id)? {
        return Ok(json!({ "in_use": true }));
    }
    let mut j = Journal::default();
    j.delete(c, "fuels", id.to_string())?;
    Ok(json!({ "ok": true, "id": id, "undo": j.close(c)? }))
}

// ---------- checks ----------

/// The open check with this key, and the report it is about.
pub fn check(c: &Connection, key: &str) -> Out<Option<(checks::Check, Report)>> {
    let id = key.split(':').nth(1).and_then(|x| x.parse().ok()).unwrap_or(0);
    let Some(r) = store::report(c, id)? else { return Ok(None) };
    Ok(view::look(c, r.ship)?.checks.into_iter().find(|k| k.key == key).map(|k| (k, r)))
}

pub fn check_confirm(c: &Connection, a: &Value) -> Rpc {
    let Some((k, r)) = check(c, &s(a, "key"))? else { return Ok(json!({ "gone": true })) };
    if k.block {
        return Ok(Wrong::one("key", "range"));
    }
    let mut w = Wrong::default();
    let reason = w.text("reason", &a["reason"], NOTE_MAX);
    if !w.is_empty() {
        return Ok(w.answer());
    }
    let mut j = Journal::default();
    j.insert(c, "confirms", &[("id", json!(k.key)), ("ship", json!(r.ship)), ("reason", json!(reason)), ("sample", json!(r.sample))])?;
    Ok(json!({ "ok": true, "undo": j.close(c)? }))
}

pub fn check_fix(c: &Connection, key: &str) -> Rpc {
    let Some((k, r)) = check(c, key)? else { return Ok(json!({ "gone": true })) };
    let Some(("dist", miles)) = k.fix else { return Ok(json!({ "gone": true })) };
    let mut j = Journal::default();
    j.update(c, "reports", r.id, &[("dist", json!((miles * 10.0).round() as i64))])?;
    Ok(done(r.id, r.rev + 1, j.close(c)?))
}
