//! What the screens and the tools read: the numbers of a year, of a ship and of a voyage.
use crate::book::{Book, FuelEu, GT_LINE, Leg, Piece, State, Tally, UK_START};
use crate::checks::{self, Check};
use crate::model::{by_dwt, cii_cut, cii_line, penalty};
use crate::ports::Port;
use crate::rpc::{Out, Rpc, user};
use crate::store::{self, Ship};
use crate::time::{self, DAY};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::HashSet;

/// Fewer days than this say nothing about the whole year.
const ENOUGH_DAYS: f64 = 30.0;

pub struct Looked {
    pub book: Book,
    pub checks: Vec<Check>,
}

pub fn look(c: &Connection, ship: i64) -> Out<Looked> {
    let book = Book::load(c, ship)?;
    let confirmed: HashSet<String> = store::confirms(c, ship)?.into_iter().map(|(k, _)| k).collect();
    let checks = checks::run(&book, &confirmed, time::now());
    Ok(Looked { book, checks })
}

/// What the year comes to if the rest goes on like the part reported so far. Err: a locale key under `end` that says why not.
fn expect(so_far: f64, first: i64, last: i64, year: i64) -> Result<f64, &'static str> {
    if year != time::year(time::now()) {
        return Err("past");
    }
    let gone = (last - first) as f64 / DAY as f64;
    if gone < ENOUGH_DAYS {
        return Err("early");
    }
    Ok(project(so_far, gone, (time::start(year + 1) - last) as f64 / DAY as f64))
}

pub fn project(so_far: f64, gone: f64, left: f64) -> f64 {
    so_far + so_far / gone * left
}

pub struct Cii {
    pub value: Option<f64>,
    pub required: Option<f64>,
    pub bounds: Option<[f64; 4]>,
    pub grade: Option<char>,
    /// A locale key under `cii`: what is missing or why there is no grade.
    pub why: Option<&'static str>,
}

pub fn cii(ship: &Ship, year: i64, co2_t: f64, miles: f64) -> Cii {
    let none = |why| Cii { value: None, required: None, bounds: None, grade: None, why: Some(why) };
    if by_dwt(&ship.kind) && ship.dwt.is_none() && ship.kind != "other" {
        return none("need_dwt");
    }
    let Some(line) = cii_line(&ship.kind, ship.gt as f64, ship.dwt.unwrap_or(0) as f64) else { return none("no_kind") };
    if miles <= 0.0 {
        return none("no_distance");
    }
    // The 65,000 t and 279,000 t of the table are for the reference line; the attained value takes the ship's own size.
    let size = if by_dwt(&ship.kind) { ship.dwt.unwrap_or(0) } else { ship.gt } as f64;
    let value = co2_t * 1e6 / (size * miles);
    let Some(cut) = cii_cut(year) else { return Cii { value: Some(value), why: Some("no_year"), ..none("") } };
    if ship.gt < GT_LINE {
        return Cii { value: Some(value), why: Some("too_small"), ..none("") };
    }
    let required = line.a * line.capacity.powf(-line.c) * (1.0 - cut);
    let bounds = line.d.map(|d| d * required);
    let grade = b"ABCDE"[bounds.iter().filter(|b| value > **b).count()] as char;
    Cii { value: Some(value), required: Some(required), bounds: Some(bounds), grade: Some(grade), why: None }
}

impl Cii {
    pub fn json(&self) -> Value {
        json!({ "value": self.value, "required": self.required, "bounds": self.bounds, "grade": self.grade.map(String::from), "why": self.why })
    }
}

/// One ship's year. Everything the overview, the ship's screen, the annual report and the tools say about a year.
pub struct Year {
    pub year: i64,
    pub pieces: Vec<Piece>,
    pub tally: Tally,
    pub fueleu: FuelEu,
    /// What the voyages' own balances add up to.
    pub by_voyage: f64,
    pub carry: f64,
    pub deficits: i64,
    pub carry_rev: i64,
    pub balance: f64,
    pub penalty: f64,
    pub cii: Cii,
    pub eu_end: Result<f64, &'static str>,
    pub uk_end: Result<f64, &'static str>,
}

pub fn year_of(c: &Connection, b: &Book, year: i64) -> Out<Year> {
    let (from, to) = (time::start(year), time::start(year + 1));
    let pieces = b.pieces(from, to);
    let tally = b.sum(&pieces);
    let fueleu = b.fueleu_year(&tally, year);
    let by_voyage = FuelEu::of(tally.energy, tally.grams, year).balance;
    let (carry, deficits, carry_rev) = store::ship_year(c, b.ship.id, year)?;
    let applies = b.fueleu_applies(year);
    let balance = if applies { fueleu.balance + carry } else { 0.0 };
    let (first, last) = (b.reports.first().map_or(from, |r| r.at.max(from)), b.reports.iter().rev().find(|r| r.at <= to).map_or(from, |r| r.at.max(from)));
    let cii = cii(&b.ship, year, tally.burn.imo_co2, tally.dist);
    let eu_end = expect(tally.burn.eua, first, last, year);
    let uk_end = expect(tally.burn.uka, first.max(*UK_START), last, year);
    Ok(Year { year, by_voyage, carry, deficits, carry_rev, balance, penalty: penalty(balance, fueleu.ghg.unwrap_or(0.0), deficits), cii, eu_end, uk_end, pieces, tally, fueleu })
}

impl Year {
    fn fueleu_json(&self, b: &Book) -> Value {
        let mut v = self.fueleu.json();
        v["covered"] = json!(b.fueleu_applies(self.year));
        v["by_voyage"] = json!(self.by_voyage);
        v["carry"] = json!(self.carry);
        v["deficits"] = json!(self.deficits);
        v["rev"] = json!(self.carry_rev);
        v["total"] = json!(self.balance);
        v["penalty"] = json!(self.penalty);
        v
    }
}

fn end_json(e: &Result<f64, &'static str>) -> (Value, Value) {
    match e {
        Ok(v) => (json!(v), Value::Null),
        Err(why) => (Value::Null, json!(why)),
    }
}

/// The voyages of a ship as bands of time, cut to a window.
pub fn track(l: &Looked, from: i64, to: i64, only: Option<usize>) -> Vec<Value> {
    let b = &l.book;
    let mut out = vec![];
    for (n, v) in b.voyages.iter().enumerate().filter(|(n, _)| only.is_none_or(|o| o == *n)) {
        for berth in [false, true] {
            let legs: Vec<&Leg> = v.legs.iter().map(|i| &b.legs[*i]).filter(|x| x.berth == berth).collect();
            let (Some(first), Some(last)) = (legs.first(), legs.last()) else { continue };
            let (a, z) = (first.from.max(from), last.to.min(to));
            if a >= z {
                continue;
            }
            let s = b.scope(n, berth, time::year(a));
            let british = s.uk > 0.0 && s.eu == 0.0 && z > *UK_START;
            let share = if british { s.uk } else { s.eu };
            let checks = checks::within(&l.checks, a, z);
            out.push(json!({ "voyage": v.id, "from": a, "to": z, "berth": berth, "zone": if british { "uk" } else { "eu" }, "scope": s.known.then_some((share * 100.0).round()),
                "open": v.open && !berth, "flag": !checks.is_empty(), "name": name_of(v.from.as_ref()), "to_name": name_of(v.to.as_ref()) }));
        }
    }
    out
}

fn name_of(p: Option<&Port>) -> Value {
    p.map_or(Value::Null, |p| json!(if p.name.is_empty() { &p.code } else { &p.name }))
}

fn count(checks: &[Check]) -> Value {
    let block = checks.iter().filter(|c| c.block).count();
    json!({ "block": block, "confirm": checks.len() - block })
}

pub fn years(c: &Connection) -> Out<(Vec<i64>, i64)> {
    let now = time::year(time::now());
    let ends: Vec<i64> = crate::db::all(c, "SELECT DISTINCT at / 60 / 24 FROM reports", [], |r| r.get(0))?;
    let mut years: Vec<i64> = ends.iter().map(|d| time::date(*d).0).chain([now]).collect();
    years.sort_unstable();
    years.dedup();
    let last = ends.iter().max().map_or(now, |d| time::date(*d).0);
    Ok((years, last))
}

pub fn overview(c: &Connection, year: i64) -> Rpc {
    let (from, to) = (time::start(year), time::start(year + 1));
    let (mut eua, mut uka, mut fine) = (0.0, 0.0, 0.0);
    let (mut eu_end, mut uk_end): (Result<f64, &str>, Result<f64, &str>) = (Ok(0.0), Ok(0.0));
    let mut rows = vec![];
    for ship in store::ships(c)? {
        let l = look(c, ship.id)?;
        let b = &l.book;
        let y = year_of(c, b, year)?;
        (eua, uka, fine) = (eua + y.tally.burn.eua, uka + y.tally.burn.uka, fine + y.penalty);
        if !y.pieces.is_empty() {
            eu_end = eu_end.and_then(|a| y.eu_end.map(|x| a + x));
            uk_end = uk_end.and_then(|a| y.uk_end.map(|x| a + x));
        }
        let (end, end_why) = end_json(&y.eu_end);
        rows.push(json!({ "id": ship.id, "name": ship.name, "kind": ship.kind, "gt": ship.gt, "track": track(&l, from, to, None), "covered": ship.gt >= GT_LINE,
            "eua": y.tally.burn.eua, "end": end, "end_why": end_why, "uka": y.tally.burn.uka, "co2e": y.tally.burn.co2e, "unscoped": y.tally.unscoped,
            "fueleu": y.fueleu_json(b), "cii": y.cii.json(), "last": b.reports.last().map(|r| r.at), "checks": count(&l.checks), "reports": b.reports.len() }));
    }
    let ((eu_end, eu_why), (uk_end, uk_why)) = if rows.is_empty() { ((Value::Null, Value::Null), (Value::Null, Value::Null)) } else { (end_json(&eu_end), end_json(&uk_end)) };
    let day = |y: i64, m: i64, d: i64| time::days(y, m, d) * DAY;
    // The UK takes 2026 and 2027 together.
    let uk_due = if year <= 2027 { day(2028, 4, 30) } else { day(year + 1, 4, 30) };
    Ok(json!({ "year": year, "from": from, "to": to, "eua": eua, "end": eu_end, "end_why": eu_why, "uka": uka, "uk_end": uk_end, "uk_why": uk_why, "penalty": fine,
        "due": { "report": day(year + 1, 3, 31), "eu": day(year + 1, 9, 30), "uk": uk_due }, "ships": rows }))
}

pub fn ship(c: &Connection, id: i64, year: i64) -> Rpc {
    let l = look(c, id)?;
    let b = &l.book;
    let y = year_of(c, b, year)?;
    let (from, to) = (time::start(year), time::start(year + 1));
    let (mut eu, mut uk) = (0.0, 0.0);
    let mut points = vec![];
    for p in &y.pieces {
        if points.is_empty() {
            points.push(json!([p.from, 0.0, 0.0]));
        }
        let t = b.tally(p);
        (eu, uk) = (eu + t.burn.eua, uk + t.burn.uka);
        points.push(json!([p.to, eu, uk]));
    }
    let ((eu_end, eu_why), (uk_end, uk_why)) = (end_json(&y.eu_end), end_json(&y.uk_end));
    let first = b.reports.first().filter(|r| !r.used.is_empty()).map(|r| json!({ "report": r.id, "at": r.at, "t": r.used.iter().map(|u| u.kg).sum::<f64>() / 1000.0 }));
    Ok(json!({ "ship": b.ship.json(), "year": year, "from": from, "to": to, "track": track(&l, from, to, None), "covered": b.ship.gt >= GT_LINE, "reports": b.reports.len(), "last": b.reports.last().map(|r| r.at),
        "eu": { "eua": eu, "end": eu_end, "end_why": eu_why, "co2e": y.tally.burn.co2e, "unscoped": y.tally.unscoped }, "uk": { "uka": uk, "end": uk_end, "end_why": uk_why }, "points": points,
        "fueleu": y.fueleu_json(b), "cii": y.cii.json(), "uncounted": y.tally.uncounted, "before_first": first,
        "checks": l.checks.iter().map(Check::json).collect::<Vec<_>>(),
        "offhires": b.offhires.iter().map(store::Offhire::json).collect::<Vec<_>>(), "parties": b.parties.iter().map(store::Party::json).collect::<Vec<_>>() }))
}

/// `(id, no, status, voyage id)` of the statements that are about one voyage.
fn settled(c: &Connection) -> Out<Vec<(i64, String, String, String)>> {
    let list = crate::db::all(c, "SELECT id, no, status, ask FROM statements WHERE kind = 'voyage' AND replaced_by IS NULL ORDER BY id", [], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, String>(3)?))
    })?;
    Ok(list.into_iter().map(|(id, no, status, ask)| (id, no, status, serde_json::from_str::<Value>(&ask).ok().and_then(|a| a["voyage"].as_str().map(String::from)).unwrap_or_default())).collect())
}

/// The index of a voyage by its id.
pub fn find(b: &Book, id: &str) -> Option<usize> {
    b.voyages.iter().position(|v| v.id == id)
}

pub fn ship_of(voyage: &str) -> Out<i64> {
    voyage.split(':').next().and_then(|s| s.parse().ok()).ok_or_else(|| user("error.no_voyage"))
}

fn voyage_row(l: &Looked, n: usize, done: &[(i64, String, String, String)]) -> Value {
    let b = &l.book;
    let v = &b.voyages[n];
    let t = b.sum(&b.pieces(v.start, v.end));
    let s = b.scope(n, false, time::year(v.start));
    let stay = b.scope(n, true, time::year(v.end));
    let british = s.uk > 0.0 && s.eu == 0.0;
    let only_berth = v.dep.is_none() && v.legs.iter().all(|i| b.legs[*i].berth);
    let state = if only_berth { "berth" } else if v.open { "open" } else { "done" };
    let own = done.iter().rev().find(|d| d.3 == v.id).map(|d| json!({ "id": d.0, "no": d.1, "status": d.2 }));
    let scope = if only_berth { stay } else { s };
    json!({ "id": v.id, "ship": b.ship.id, "ship_name": b.ship.name, "covered": b.ship.gt >= GT_LINE, "no": v.dep.map(|i| b.reports[i].voyage_no.clone()).unwrap_or_default(),
        "from": v.from.as_ref().map(Port::json), "to": v.to.as_ref().map(Port::json), "dep": v.dep.map(|i| b.reports[i].at), "arr": v.arr.map(|i| b.reports[i].at), "start": v.start, "end": v.end,
        "state": state, "zone": if british { "uk" } else { "eu" }, "scope": scope.known.then_some(((if british { scope.uk } else { scope.eu }) * 100.0).round()), "uk": s.uk > 0.0 || stay.uk > 0.0,
        "eua": t.burn.eua, "uka": t.burn.uka, "co2e": t.burn.co2e, "checks": count(&checks::within(&l.checks, v.start, v.end)), "statement": own,
        "track": track(l, v.start, v.end, Some(n)) })
}

/// `a`: ship, year, q, scope (`100`, `50`, `0`, `uk`), status (`open`, `done`, `fix`, `settled`), sort (`date`, `eua`, `co2e`).
pub fn voyages(c: &Connection, a: &Value) -> Rpc {
    let done = settled(c)?;
    let year = a["year"].as_i64();
    let q = crate::ports::plain(a["q"].as_str().unwrap_or_default());
    let (mut rows, mut all) = (vec![], 0);
    for ship in store::ships(c)?.into_iter().filter(|s| a["ship"].as_i64().is_none_or(|id| id == s.id)) {
        let l = look(c, ship.id)?;
        for (n, v) in l.book.voyages.iter().enumerate() {
            if v.legs.is_empty() && !v.open || year.is_some_and(|y| v.start >= time::start(y + 1) || v.end < time::start(y)) {
                continue;
            }
            all += 1;
            let r = voyage_row(&l, n, &done);
            let text = |p: &Value| format!("{}{}", p["name"].as_str().unwrap_or_default(), p["code"].as_str().unwrap_or_default());
            let words = crate::ports::plain(&format!("{}{}{}{}", ship.name, r["no"].as_str().unwrap_or_default(), text(&r["from"]), text(&r["to"])));
            let scope = match a["scope"].as_str().unwrap_or_default() {
                "" => true,
                "uk" => r["uk"] == true,
                s => r["zone"] == "eu" && r["scope"].as_f64() == s.parse().ok(),
            };
            let status = match a["status"].as_str().unwrap_or_default() {
                "" => true,
                "fix" => r["checks"]["block"].as_i64().unwrap_or(0) + r["checks"]["confirm"].as_i64().unwrap_or(0) > 0,
                "settled" => !r["statement"].is_null(),
                s => r["state"] == s,
            };
            if words.contains(&q) && scope && status {
                rows.push(r);
            }
        }
    }
    let by = match a["sort"].as_str().unwrap_or_default() {
        "eua" => "eua",
        "co2e" => "co2e",
        _ => "start",
    };
    rows.sort_by(|x, y| y[by].as_f64().unwrap_or(0.0).total_cmp(&x[by].as_f64().unwrap_or(0.0)));
    Ok(json!({ "total": all, "rows": rows }))
}

fn part(t: &Tally, year: i64) -> Value {
    let f = FuelEu::of(t.energy, t.grams, year);
    json!({ "co2": t.burn.co2, "ch4": t.burn.ch4, "n2o": t.burn.n2o, "co2e": t.burn.co2e, "eua": t.burn.eua, "uka": t.burn.uka, "dist": t.dist, "hours": t.hours, "shore": t.shore, "fueleu": f.json(), "unscoped": t.unscoped,
        "fuels": t.by.iter().map(|((f, m), b)| json!({ "fuel": f, "machine": m, "t": b.t, "co2e": b.co2e })).collect::<Vec<_>>() })
}

pub fn voyage(c: &Connection, id: &str) -> Rpc {
    let l = look(c, ship_of(id)?)?;
    let b = &l.book;
    let n = find(b, id).ok_or_else(|| user("error.no_voyage"))?;
    let v = &b.voyages[n];
    let mut out = voyage_row(&l, n, &settled(c)?);
    let pieces = b.pieces(v.start, v.end);
    let berth = |p: &&Piece| b.legs[p.leg].berth;
    let (stay, sea): (Vec<Piece>, Vec<Piece>) = pieces.iter().partition(berth);
    let year = time::year(v.start);
    let mut legs = vec![];
    for i in &v.legs {
        let leg = &b.legs[*i];
        let r = &b.reports[leg.end];
        let own: Vec<&Piece> = pieces.iter().filter(|p| p.leg == *i).collect();
        let t = own.iter().fold(Tally::default(), |mut a, p| {
            a += b.tally(p);
            a
        });
        let s = own.first().map(|p| p.scope).unwrap_or_default();
        let checks: Vec<Value> = l.checks.iter().filter(|c| c.report == r.id).map(Check::json).collect();
        let speed = (leg.state == State::Sea && t.hours > 0.0).then_some(t.dist / t.hours);
        legs.push(json!({ "report": r.id, "kind": r.kind, "from": leg.from, "to": leg.to, "state": leg.state.code(), "berth": leg.berth, "port": r.port.as_ref().map(Port::json), "hours": t.hours,
            "dist": r.dist.map(|d| d as f64 / 10.0), "speed": speed, "used": r.json()["used"], "co2e": t.burn.co2e, "eua": t.burn.eua, "uka": t.burn.uka,
            "scope": s.known.then_some((s.eu * 100.0).round()), "uk_scope": (s.uk * 100.0).round(), "checks": checks }));
    }
    // One line for each year, phase and fuel, with the numbers it was worked out from.
    let mut steps: Vec<Value> = vec![];
    let mut seen: Vec<(i64, bool, String, String, usize)> = vec![];
    for p in &pieces {
        let at_berth = b.legs[p.leg].berth;
        for ((fuel, machine), x) in b.tally(p).by {
            let factor = if x.t > 0.0 { x.co2e / x.t } else { 0.0 };
            let key = (p.year, at_berth, fuel.clone(), format!("{factor:.6}{}", p.from >= *UK_START), 0);
            if let Some(k) = seen.iter().find(|k| (k.0, k.1, &k.2, &k.3) == (key.0, key.1, &key.2, &key.3)) {
                let s = &mut steps[k.4];
                for (name, add) in [("t", x.t), ("co2", x.co2), ("co2e", x.co2e), ("eua", x.eua), ("uka", x.uka)] {
                    s[name] = json!(s[name].as_f64().unwrap_or(0.0) + add);
                }
                continue;
            }
            seen.push((key.0, key.1, key.2, key.3, steps.len()));
            steps.push(json!({ "year": p.year, "berth": at_berth, "fuel": fuel, "machine": machine, "t": x.t, "factor": factor, "co2": x.co2, "co2e": x.co2e, "eua": x.eua, "uka": x.uka,
                "scope": p.scope.known.then_some((p.scope.eu * 100.0).round()), "uk_scope": (p.scope.uk * 100.0).round(), "phase": crate::model::phase_in(p.year) * 100.0, "co2_only": p.year <= 2025 }));
        }
    }
    let in_window = |a: i64, z: i64| a < v.end && z > v.start;
    out["why"] = json!(b.scope(n, false, year).why);
    out["berth_why"] = json!(b.scope(n, true, time::year(v.end)).why);
    out["year"] = json!(year);
    out["totals"] = part(&b.sum(&pieces), year);
    out["sea"] = part(&b.sum(&sea), year);
    out["berth"] = if stay.is_empty() { Value::Null } else { part(&b.sum(&stay), year) };
    out["legs"] = json!(legs);
    out["steps"] = json!(steps);
    out["ship_info"] = b.ship.json();
    out["check_list"] = json!(checks::within(&l.checks, v.start, v.end).iter().map(Check::json).collect::<Vec<_>>());
    out["offhires"] = json!(b.offhires.iter().filter(|o| in_window(o.start, o.stop)).map(store::Offhire::json).collect::<Vec<_>>());
    out["parties"] = json!(b.parties.iter().filter(|p| in_window(p.start, p.stop.unwrap_or(i64::MAX))).map(store::Party::json).collect::<Vec<_>>());
    Ok(out)
}
