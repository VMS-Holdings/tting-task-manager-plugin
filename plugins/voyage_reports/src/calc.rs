//! What follows from the reports: speeds, hours, what should be left of a fuel, and what a leg and a voyage add up to.
//! Everything is whole numbers and is rounded once, at the end. An empty field leaves the result empty.
use crate::data::{self, Leg, LegFuel, REPORT, Report, Ship, Total, Used, Voyage};
use crate::model::{self, FIELDS, Kind};
use crate::store;
use crate::value::DAY;
use plugin_kit::db;
use plugin_kit::rpc::{Out, user};
use plugin_kit::rusqlite::Connection;

/// Reports of one number further apart than this belong to two voyages.
pub const YEAR: i64 = 366 * DAY;
/// kg. Two amounts of a fuel this close are the same.
pub const SLACK: i64 = 50;
/// Nobody writes a noon report this soon after leaving.
const JUST_LEFT: i64 = 3 * 60;

/// `num / den`, rounded half away from zero. None below or at 0: a time or a distance of nothing.
fn ratio(num: i128, den: i128) -> Option<i64> {
    if den <= 0 {
        return None;
    }
    let half = if num < 0 { -den / 2 } else { den / 2 };
    i64::try_from((num + half) / den).ok()
}

/// Hundredths of a knot, from tenths of a mile and minutes.
pub fn knots(dist: i64, min: i64) -> Option<i64> {
    ratio(i128::from(dist) * 600, i128::from(min))
}

/// Hundredths of a mile. `pitch` in mm.
pub fn engine_dist(pitch: i64, revs: i64) -> Option<i64> {
    ratio(i128::from(pitch) * i128::from(revs) * 100, 1_852_000)
}

/// Hundredths of a percent.
pub fn slip(dist: i64, pitch: i64, revs: i64) -> Option<i64> {
    let engine = 10 * i128::from(pitch) * i128::from(revs);
    ratio(10_000 * (engine - i128::from(dist) * 1_852_000), engine)
}

/// Hundredths of a turn a minute.
pub fn rpm(revs: i64, min: i64) -> Option<i64> {
    ratio(i128::from(revs) * 100, i128::from(min))
}

/// Hundredths of a knot.
pub fn engine_speed(pitch: i64, revs: i64, min: i64) -> Option<i64> {
    ratio(i128::from(pitch) * i128::from(revs) * 6_000, 1_852_000 * i128::from(min))
}

/// Whole minutes for tenths of a mile at hundredths of a knot.
pub fn sailing(to_go: i64, plan_speed: i64) -> Option<i64> {
    (plan_speed > 0).then(|| to_go * 600 / plan_speed)
}

/// Miles between two positions, the short way round the earth.
pub fn miles(a: (i64, i64), b: (i64, i64)) -> f64 {
    let r = |v: i64| (v as f64 / 600.0).to_radians();
    let ((la, lo), (lb, lp)) = ((r(a.0), r(a.1)), (r(b.0), r(b.1)));
    let h = ((lb - la) / 2.0).sin().powi(2) + la.cos() * lb.cos() * ((lp - lo) / 2.0).sin().powi(2);
    2.0 * h.sqrt().min(1.0).asin().to_degrees() * 60.0
}

/// Without the fields that do not show where the ship is: they stay stored and count for nothing.
pub fn seen(mut r: Report) -> Report {
    let place = r.text("place").to_string();
    let hidden: Vec<&str> = FIELDS.iter().filter(|f| f.is_on(r.kind) && !f.shows(r.kind, &place)).map(|f| f.key).collect();
    let (port, log) = (r.in_port(), r.yes("last_port"));
    r.fields.retain(|k, _| !hidden.contains(&k.as_str()) && !(port && k.ends_with(".sea_me") && k.starts_with("fuel.")) && (log || k != "log_remarks"));
    r
}

/// The parts of a fuel that show in this report.
pub fn fuel_parts(r: &Report) -> impl Iterator<Item = &'static str> {
    let port = r.in_port();
    model::fuel_parts(r.kind).iter().copied().filter(move |p| !(port && *p == "sea_me"))
}

/// The fuels of the ship, then any other the report holds.
pub fn fuels(ship: &Ship, reports: &[&Report]) -> Vec<String> {
    let mut all = ship.fuels.clone();
    for (name, _) in reports.iter().flat_map(|r| r.fields.keys()).filter_map(|k| model::fuel_of(k)) {
        if !all.iter().any(|f| f == name) {
            all.push(name.to_string());
        }
    }
    all
}

/// The report just before `r` in time, without its hidden fields. The latest one when `r` has no time yet.
pub fn before(c: &Connection, r: &Report) -> Out<Option<Report>> {
    neighbour(c, r, "")
}

/// The departure or arrival before `r`, within a year: a departure when `r` is on a passage.
pub fn turn(c: &Connection, r: &Report) -> Out<Option<Report>> {
    let from = r.base_at.map_or(i64::MIN, |b| b - YEAR);
    neighbour(c, r, &format!("AND kind <> 'noon' AND base_at >= {from}"))
}

fn neighbour(c: &Connection, r: &Report, and: &str) -> Out<Option<Report>> {
    let sql = format!(
        "SELECT {REPORT} FROM reports WHERE ship_id = ?1 AND deleted_at IS NULL AND base_at IS NOT NULL AND (base_at, id) < (?2, ?3) AND id <> ?3 {and}
         ORDER BY base_at DESC, id DESC LIMIT 1"
    );
    Ok(db::one(c, &sql, (r.ship_id, r.base_at.unwrap_or(i64::MAX), r.id), Report::read)?.map(seen))
}

/// Of one report. Minutes, hundredths of the rest.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Run {
    pub min: Option<i64>,
    pub speed: Option<i64>,
    pub rpm: Option<i64>,
    pub slip: Option<i64>,
    pub engine_speed: Option<i64>,
    pub engine_dist: Option<i64>,
}

fn at_sea(r: &Report) -> bool {
    r.kind == Kind::Dep || (r.kind == Kind::Noon && !r.in_port())
}

/// The minutes since the last report, as far as the two reports tell.
pub fn since(r: &Report, last: Option<&Report>) -> Option<i64> {
    let from = last.filter(|l| at_sea(l))?.base_at?;
    match r.kind {
        Kind::Dep => None,
        Kind::Noon if r.in_port() => None,
        Kind::Noon => Some(r.base_at? - from),
        Kind::Arr => {
            let to = r.num("standby")?;
            Some(to - from - within(&anchored(r), from, to))
        }
    }
    .filter(|m| *m >= 0)
}

/// What the numbers say, whatever was written by hand.
pub fn counted(r: &Report, last: Option<&Report>, ship: &Ship) -> Run {
    if r.in_port() || r.kind == Kind::Dep {
        return Run::default();
    }
    let min = r.num("hours").or_else(|| since(r, last));
    let (dist, revs, time) = (r.num("dist"), r.num("revs"), min.filter(|m| *m > 0));
    engine(ship.pitch, dist, revs, time, min)
}

fn engine(pitch: Option<i64>, dist: Option<i64>, revs: Option<i64>, time: Option<i64>, min: Option<i64>) -> Run {
    Run {
        min,
        speed: dist.zip(time).and_then(|(d, t)| knots(d, t)),
        rpm: revs.zip(time).and_then(|(n, t)| rpm(n, t)),
        slip: dist.zip(pitch).zip(revs).and_then(|((d, p), n)| slip(d, p, n)),
        engine_speed: pitch.zip(revs).zip(time).and_then(|((p, n), t)| engine_speed(p, n, t)),
        engine_dist: pitch.zip(revs).and_then(|(p, n)| engine_dist(p, n)),
    }
}

/// The run since the last report, with the speed, RPM and slip written by hand in place of the counted ones. An arrival's own speed is
/// that of its engine. What an arrival shows is the whole leg: see [`leg_of`].
pub fn speed(r: &Report, last: Option<&Report>, ship: &Ship) -> Run {
    let mut run = counted(r, last, ship);
    if r.yes("manual") && !r.in_port() {
        let own = r.num("own_speed");
        if r.kind == Kind::Arr {
            run.engine_speed = own.or(run.engine_speed);
        } else {
            run.speed = own.or(run.speed);
        }
        run.rpm = r.num("own_rpm").or(run.rpm);
        run.slip = r.num("own_slip").or(run.slip);
    }
    run
}

/// Only the parts written. None: none was.
pub fn used(r: &Report, fuel: &str, when: &str) -> Used {
    let part = |by: &str| r.fuel(fuel, &format!("{when}_{by}"));
    Used { me: part("me"), ge: part("ge"), bl: part("bl") }
}

/// Everything burnt since the last report.
pub fn burnt(r: &Report, fuel: &str) -> Option<i64> {
    ["port", "sea", "sb"].into_iter().filter_map(|w| used(r, fuel, w).all()).reduce(|a, b| a + b)
}

/// The days without a noon report between `last` and `r`: the first one, and how many.
pub fn skipped(r: &Report, last: Option<&Report>) -> Option<(i64, i64)> {
    let last = last.filter(|l| at_sea(l))?;
    if r.kind == Kind::Dep {
        return None;
    }
    let (from, to) = (last.base_at?, r.base_at?);
    let local = from + last.offset();
    let first = if last.kind == Kind::Dep && local.rem_euclid(DAY) + JUST_LEFT < DAY / 2 { local.div_euclid(DAY) } else { local.div_euclid(DAY) + 1 };
    let mut n = (to + r.offset()).div_euclid(DAY) - first;
    // Westward over the date line a day of the calendar never comes.
    if n > 0 && r.offset() - last.offset() >= DAY / 2 {
        n = if to - from <= 36 * 60 { 0 } else { (n - 1).max(1) };
    }
    (n > 0).then_some((first, n))
}

fn voyage_key(r: &Report) -> String {
    r.text("voyage_no").trim().to_lowercase()
}

/// What should be left of a fuel, or the locale key of why that cannot be said.
pub fn expect(r: &Report, last: Option<&Report>, fuel: &str) -> Result<i64, &'static str> {
    let last = last.ok_or("no_calc.first")?;
    comparable(r, last)?;
    let had = last.fuel(fuel, "rob").ok_or("no_calc.last")?;
    let burnt = burnt(r, fuel).ok_or("no_calc.used")?;
    Ok(had + r.fuel(fuel, "in").unwrap_or(0) - burnt)
}

/// Whether nothing is missing between the two reports.
pub fn comparable(r: &Report, last: &Report) -> Result<(), &'static str> {
    if skipped(r, Some(last)).is_some() {
        return Err("no_calc.gap");
    }
    let (a, b) = (voyage_key(last), voyage_key(r));
    if at_sea(last) && a != b && !a.is_empty() && !b.is_empty() {
        return Err("no_calc.voyage");
    }
    Ok(())
}

/// The times at anchor in an arrival, one after the other. A line without its end counts for nothing.
fn anchored(r: &Report) -> Vec<(i64, i64)> {
    let rows = r.fields.get("anchorages").and_then(|v| v.as_array()).into_iter().flatten().map(|a| (a["down"].as_i64(), a["up"].as_i64()));
    let mut all: Vec<(i64, i64)> = rows.chain([(r.num("anchor_down"), r.num("anchor_up"))]).filter_map(|(d, u)| d.zip(u)).filter(|(d, u)| d < u).collect();
    all.sort_unstable();
    let mut out: Vec<(i64, i64)> = vec![];
    for (from, to) in all {
        match out.last_mut() {
            Some(l) if from <= l.1 => l.1 = l.1.max(to),
            _ => out.push((from, to)),
        }
    }
    out
}

fn within(all: &[(i64, i64)], from: i64, to: i64) -> i64 {
    all.iter().map(|(a, b)| (b.min(&to) - a.max(&from)).max(0)).sum()
}

/// The reports one leg is made of, in time.
#[derive(Default, Clone)]
struct Parts<'a> {
    /// Noon reports in port before the departure.
    port: Vec<&'a Report>,
    dep: Option<&'a Report>,
    noons: Vec<&'a Report>,
    arr: Option<&'a Report>,
}

fn add_up(ship: &Ship, p: &Parts, prev: Option<&Report>, names: &[String]) -> Leg {
    let time = |r: Option<&Report>, key: &str| r.and_then(|r| r.num(key));
    let span = |from: Option<i64>, to: Option<i64>| from.zip(to).map(|(a, b)| b - a).filter(|m| *m >= 0);
    let anchors = p.arr.map(anchored).unwrap_or_default();
    let (left, first_line, standby) = (time(p.dep, "last_line"), time(p.arr, "first_line"), time(p.arr, "standby"));
    let full_away = time(p.dep, "full_away").or(time(p.arr, "full_away"));
    // Still under way: as far as the last noon.
    let run_end = if p.arr.is_some() { standby } else { p.noons.last().and_then(|n| n.base_at) };
    let held = |from: Option<i64>, to: Option<i64>| from.zip(to).map_or(0, |(a, b)| within(&anchors, a, b));
    let run_min = span(full_away, run_end).map(|m| m - held(full_away, run_end));
    let out = span(left, full_away).map(|m| m - held(left, full_away));
    let inward = span(standby, first_line).map(|m| m - held(standby, first_line));
    let mut leg = Leg {
        port_min: span(time(prev, "first_line"), left),
        sail_min: span(left, first_line),
        run_min,
        sb_min: if p.arr.is_some() { out.zip(inward).map(|(a, b)| a + b) } else { out },
        anchor_min: held(left.or(full_away), first_line),
        ..Leg::default()
    };
    let run: Vec<&Report> = p.noons.iter().copied().chain(p.arr).collect();
    let sum = |key: &str| if run.is_empty() { None } else { run.iter().map(|r| r.num(key)).sum::<Option<i64>>() };
    leg.run_dist = sum("dist");
    leg.revs = sum("revs");
    let ends: Vec<&Report> = p.dep.into_iter().chain(p.arr).collect();
    leg.sb_dist = if p.dep.is_none() { None } else { ends.iter().map(|r| r.num("sb_dist")).sum() };
    let total = |a: Option<i64>, b: Option<i64>| a.zip(b).map(|(a, b)| a + b);
    let e = engine(ship.pitch, leg.run_dist, leg.revs, run_min.filter(|m| *m > 0), run_min);
    leg.run_speed = e.speed;
    leg.avg_speed = total(leg.run_dist, leg.sb_dist).zip(total(run_min, leg.sb_min)).and_then(|(d, m)| knots(d, m));
    (leg.engine_speed, leg.rpm, leg.slip) = (e.engine_speed, e.rpm, e.slip);
    if let Some(a) = p.arr.filter(|a| a.yes("manual")) {
        let own = ["own_speed", "own_rpm", "own_slip"].map(|k| a.num(k));
        leg.by_hand = own.iter().any(Option::is_some);
        leg.engine_speed = own[0].or(leg.engine_speed);
        leg.rpm = own[1].or(leg.rpm);
        leg.slip = own[2].or(leg.slip);
    }
    let all: Vec<&Report> = p.port.iter().copied().chain(p.dep).chain(run.iter().copied()).collect();
    let add = |a: Option<i64>, b: Option<i64>| [a, b].into_iter().flatten().reduce(|a, b| a + b);
    let join = |a: Used, b: Used| Used { me: add(a.me, b.me), ge: add(a.ge, b.ge), bl: add(a.bl, b.bl) };
    leg.fuels = names
        .iter()
        .map(|name| {
            let sea: Vec<Used> = run.iter().map(|r| used(r, name, "sea")).collect();
            let open = |u: &Used| u.all().is_none();
            // A fuel that no report of the leg names was not burnt. One that some name, or a report that names none at all, leaves a gap.
            let silent = run.iter().any(|r| names.iter().all(|n| open(&used(r, n, "sea"))));
            let gap = sea.iter().any(open) && (silent || !sea.iter().all(open));
            // One report without what it burnt would make the sum of the others look like all of it.
            let sea = if sea.iter().any(open) { Used::default() } else { sea.into_iter().fold(Used::default(), join) };
            LegFuel {
                name: name.clone(),
                port: p.port.iter().map(|r| used(r, name, "sea")).chain(p.dep.map(|d| used(d, name, "port"))).fold(Used::default(), join),
                sb: ends.iter().map(|r| used(r, name, "sb")).fold(Used::default(), join),
                sea,
                received: all.iter().filter_map(|r| r.fuel(name, "in")).reduce(|a, b| a + b),
                rob: all.last().and_then(|r| r.fuel(name, "rob")),
                gap,
            }
        })
        .collect();
    leg
}

/// The leg an arrival ends, from its departure on. `turn` is what [`turn`] gives.
pub fn leg_of(c: &Connection, r: &Report, turn: Option<&Report>, ship: &Ship) -> Out<(Leg, Vec<Report>)> {
    let dep = turn.filter(|t| t.kind == Kind::Dep);
    let from = turn.map_or((i64::MIN, 0), |t| (t.base_at.unwrap_or(i64::MIN), t.id));
    let sql = format!(
        "SELECT {REPORT} FROM reports WHERE ship_id = ?1 AND deleted_at IS NULL AND base_at IS NOT NULL AND kind = 'noon'
         AND (base_at, id) > (?2, ?3) AND (base_at, id) < (?4, ?5) AND id <> ?5 ORDER BY base_at, id"
    );
    let noons: Vec<Report> = db::all(c, &sql, (r.ship_id, from.0, from.1, r.base_at.unwrap_or(i64::MAX), r.id), Report::read)?.into_iter().map(seen).filter(|n| !n.in_port()).collect();
    let p = Parts { dep, noons: noons.iter().collect(), arr: Some(r), ..Parts::default() };
    let names = fuels(ship, &[r]);
    let mut leg = add_up(ship, &p, None, &names);
    leg.gap = noons.iter().position(|n| n.num("dist").is_none());
    Ok((leg, noons))
}

/// The leg a departure begins, whatever its voyage number, up to the first report that is still being written.
pub fn leg_from(c: &Connection, ship: &Ship, dep: &Report) -> Out<Voyage> {
    let next: Option<(i64, i64)> = db::one(
        c,
        "SELECT base_at, id FROM reports WHERE ship_id = ?1 AND deleted_at IS NULL AND base_at IS NOT NULL AND (base_at, id) > (?2, ?3)
         AND (kind = 'dep' OR status = 'draft') ORDER BY base_at, id LIMIT 1",
        (ship.id, dep.base_at, dep.id),
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let end = next.unwrap_or((i64::MAX, i64::MAX));
    let sql = format!(
        "SELECT {REPORT} FROM reports WHERE ship_id = ?1 AND deleted_at IS NULL AND (base_at, id) >= (?2, ?3) AND (base_at, id) < (?4, ?5) AND base_at < ?2 + {YEAR}
         ORDER BY base_at, id"
    );
    let mut reports: Vec<Report> = db::all(c, &sql, (ship.id, dep.base_at, dep.id, end.0, end.1), Report::read)?.into_iter().map(seen).collect();
    if let Some(i) = reports.iter().position(|r| r.kind == Kind::Arr) {
        reports.truncate(i + 1);
    }
    let before = turn(c, dep)?.filter(|t| t.kind == Kind::Arr && t.status != "draft");
    let mut waited = vec![];
    if let Some(b) = &before {
        let sql = format!(
            "SELECT {REPORT} FROM reports WHERE ship_id = ?1 AND deleted_at IS NULL AND kind = 'noon' AND status <> 'draft' AND (base_at, id) > (?2, ?3) AND (base_at, id) < (?4, ?5)
             ORDER BY base_at, id"
        );
        waited = db::all(c, &sql, (ship.id, b.base_at, b.id, dep.base_at, dep.id), Report::read)?.into_iter().map(seen).filter(Report::in_port).collect();
    }
    Ok(assemble(ship.clone(), key_text(&reports), reports, before, &waited))
}

/// The voyage `first` belongs to: the reports of its ship with the same number, in time. Noon reports in port after the last arrival
/// count for the leg that leaves that port.
pub fn voyage(c: &Connection, first: i64) -> Out<Voyage> {
    let start = data::report(c, first)?;
    let first = store::voyage_first(c, &start)?.ok_or_else(|| user("error.gone"))?;
    let start = data::report(c, first)?;
    let ship = data::ship(c, start.ship_id)?;
    let key = start.text("voyage_no").trim().to_lowercase();
    let sql = format!(
        "SELECT {REPORT} FROM reports INDEXED BY reports_by_voyage WHERE ship_id = ?1 AND voyage_key = ?2 AND deleted_at IS NULL AND base_at >= ?3 ORDER BY base_at, id"
    );
    let mut stmt = c.prepare_cached(&sql)?;
    let mut rows = stmt.query((ship.id, &key, start.base_at))?;
    let mut reports: Vec<Report> = vec![];
    while let Some(row) = rows.next()? {
        let r = Report::read(row)?;
        if reports.last().and_then(|l| l.base_at).zip(r.base_at).is_some_and(|(a, b)| b - a > YEAR) {
            break;
        }
        reports.push(seen(r));
    }
    let before = turn(c, &reports[0])?.filter(|t| t.kind == Kind::Arr);
    let mut waited = vec![];
    if let Some(b) = &before {
        let sql = format!(
            "SELECT {REPORT} FROM reports WHERE ship_id = ?1 AND deleted_at IS NULL AND kind = 'noon' AND (base_at, id) > (?2, ?3) AND (base_at, id) < (?4, ?5) ORDER BY base_at, id"
        );
        let span = (ship.id, b.base_at, b.id, reports[0].base_at, reports[0].id);
        waited = db::all(c, &sql, span, Report::read)?.into_iter().map(seen).filter(Report::in_port).collect();
    }
    Ok(assemble(ship, key_text(&reports), reports, before, &waited))
}

/// The number as it was written last.
fn key_text(reports: &[Report]) -> String {
    reports.last().map(|r| r.text("voyage_no").trim().to_string()).unwrap_or_default()
}

pub fn assemble(ship: Ship, no: String, reports: Vec<Report>, before: Option<Report>, waited: &[Report]) -> Voyage {
    let names = fuels(&ship, &reports.iter().collect::<Vec<_>>());
    let mut legs: Vec<Leg> = vec![];
    let mut prev: Option<&Report> = before.as_ref();
    let mut p = Parts { port: waited.iter().collect(), ..Parts::default() };
    let mut at = Leg::default();
    let place = |r: &Report| reports.iter().position(|x| x.id == r.id);
    let close = |p: &mut Parts, at: &mut Leg, prev: Option<&Report>, legs: &mut Vec<Leg>| {
        let (done, mark) = (std::mem::take(p), std::mem::take(at));
        if done.dep.is_none() && done.arr.is_none() && done.noons.is_empty() {
            p.port = done.port;
            return;
        }
        let gap = done.noons.iter().copied().chain(done.arr).find(|r| r.num("dist").is_none()).and_then(place);
        legs.push(Leg { dep: mark.dep, noons: mark.noons, arr: mark.arr, gap, ..add_up(&ship, &done, prev, &names) });
    };
    for (i, r) in reports.iter().enumerate() {
        match r.kind {
            Kind::Dep => {
                let left = p.dep.is_some() || !p.noons.is_empty();
                close(&mut p, &mut at, prev, &mut legs);
                if left {
                    // The arrival in between was never written: nobody knows how long the ship lay in port.
                    prev = None;
                }
                (p.dep, at.dep) = (Some(r), Some(i));
            }
            Kind::Noon if r.in_port() => p.port.push(r),
            Kind::Noon => {
                p.noons.push(r);
                at.noons.push(i);
            }
            Kind::Arr => {
                (p.arr, at.arr) = (Some(r), Some(i));
                close(&mut p, &mut at, prev, &mut legs);
                prev = Some(r);
            }
        }
    }
    close(&mut p, &mut at, prev, &mut legs);
    let total = total(&ship, &legs);
    let running = !reports.iter().any(|r| r.kind == Kind::Arr && r.yes("last_port"));
    let line = |r: &Report, key: &str| r.num(key).or(r.base_at);
    let begins = match &before {
        Some(b) => line(b, "first_line"),
        None => reports.iter().find(|r| r.kind == Kind::Dep).map_or(reports.first().and_then(|r| r.base_at), |d| line(d, "last_line")),
    };
    let ends = if running { None } else { reports.iter().rfind(|r| r.kind == Kind::Arr).and_then(|a| line(a, "first_line")) };
    Voyage { ship, no, before, waited: waited.to_vec(), legs, total, begins, ends, running, reports }
}

fn total(ship: &Ship, legs: &[Leg]) -> Total {
    let some = |f: fn(&Leg) -> Option<i64>| legs.iter().filter_map(f).reduce(|a, b| a + b);
    let run: Vec<&Leg> = legs.iter().filter(|l| l.run_dist.is_some() && l.run_min.is_some_and(|m| m > 0)).collect();
    let whole: Vec<&Leg> = run.iter().copied().filter(|l| l.sb_dist.is_some() && l.sb_min.is_some()).collect();
    let sum = |legs: &[&Leg], f: fn(&Leg) -> Option<i64>| legs.iter().filter_map(|l| f(l)).reduce(|a, b| a + b);
    let (run_dist, run_min) = (sum(&run, |l| l.run_dist), sum(&run, |l| l.run_min));
    let (sb_dist, sb_min) = (sum(&run, |l| l.sb_dist), sum(&run, |l| l.sb_min));
    let avg = sum(&whole, |l| Some(l.run_dist? + l.sb_dist?)).zip(sum(&whole, |l| Some(l.run_min? + l.sb_min?)));
    // Turns written by hand would not fit the distance beside them.
    let turned: Vec<&Leg> = run.iter().copied().filter(|l| !l.by_hand && l.revs.is_some()).collect();
    let e = engine(ship.pitch, sum(&turned, |l| l.run_dist), sum(&turned, |l| l.revs), sum(&turned, |l| l.run_min), None);
    Total {
        port_min: some(|l| l.port_min),
        sail_min: some(|l| l.sail_min),
        run_min,
        sb_min,
        anchor_min: legs.iter().map(|l| l.anchor_min).sum(),
        run_dist,
        sb_dist,
        run_speed: run_dist.zip(run_min).and_then(|(d, m)| knots(d, m)),
        avg_speed: avg.and_then(|(d, m)| knots(d, m)),
        engine_speed: e.engine_speed,
        rpm: e.rpm,
        slip: e.slip,
        left_out: legs.iter().enumerate().filter(|(_, l)| !whole.iter().any(|w| std::ptr::eq(*w, *l))).map(|(i, _)| i).collect(),
    }
}
