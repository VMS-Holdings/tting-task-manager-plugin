//! When a job is next due, and every other number counted from days and running hours. Nothing here reads the database.
use chrono::{Datelike, Days, Months, NaiveDate};
use serde_json::{Value, json};

pub type Date = NaiveDate;

/// Further away than this, a forecast is not a day any more.
const FAR: i64 = 3650;

pub fn day(text: &str) -> Option<Date> {
    let d = Date::parse_from_str(text, "%Y-%m-%d").ok()?;
    (text.len() == 10 && (1970..=2200).contains(&d.year())).then_some(d)
}

pub fn plus(d: Date, days: i64) -> Date {
    let n = Days::new(days.unsigned_abs());
    if days < 0 { d.checked_sub_days(n) } else { d.checked_add_days(n) }.unwrap_or(d)
}

/// The same day `n` months on, or the last day of a month that does not have it.
pub fn months(d: Date, n: i64) -> Date {
    let m = Months::new(n.unsigned_abs() as u32);
    if n < 0 { d.checked_sub_months(m) } else { d.checked_add_months(m) }.unwrap_or(d)
}

pub fn month_end(year: i32, month: u32) -> Date {
    let first = Date::from_ymd_opt(year, month, 1).unwrap_or_default();
    plus(months(first, 1), -1)
}

/// Running hours have one decimal, so they are counted in tenths.
fn tenths(h: f64) -> i64 {
    (h * 10.0).round() as i64
}

pub fn round1(n: f64) -> f64 {
    (n * 10.0).round() / 10.0
}

/// Whole numbers without `.0`.
pub fn num(n: f64) -> Value {
    let n = round1(n);
    if n.fract() == 0.0 && n.abs() < 1e15 { json!(n as i64) } else { json!(n) }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Unit {
    Day,
    Week,
    Month,
    Year,
}

impl Unit {
    pub fn read(s: &str) -> Option<Self> {
        Some(match s {
            "day" => Unit::Day,
            "week" => Unit::Week,
            "month" => Unit::Month,
            "year" => Unit::Year,
            _ => return None,
        })
    }

    pub fn add(self, d: Date, n: i64) -> Date {
        match self {
            Unit::Day => plus(d, n),
            Unit::Week => plus(d, 7 * n),
            Unit::Month => months(d, n),
            Unit::Year => months(d, 12 * n),
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Interval {
    Every { n: i64, unit: Unit, fixed: bool },
    Hours(f64),
    Yearly(Vec<(u32, u32)>),
    Weekday(Vec<u32>),
    Condition { at: u8, n: i64 },
    Once(Date),
    Call,
}

/// How bad a state is. Unknown and good never start a cycle.
pub fn level(condition: &str) -> u8 {
    match condition {
        "fair" => 1,
        "bad" => 2,
        _ => 0,
    }
}

impl Interval {
    pub fn read(v: &Value) -> Option<Self> {
        let whole = |k: &str, least: i64| v[k].as_f64().filter(|n| n.fract() == 0.0 && (least as f64..=1000.0).contains(n)).map(|n| n as i64);
        Some(match v["kind"].as_str()? {
            "every" => Interval::Every { n: whole("n", 1)?, unit: Unit::read(v["unit"].as_str()?)?, fixed: v["base"] == "fixed" },
            "hours" => Interval::Hours(v["n"].as_f64().map(round1).filter(|n| (0.1..=1_000_000.0).contains(n))?),
            "yearly" => {
                // 2028 has a 29 February.
                let mut days: Vec<_> = v["dates"].as_array()?.iter().map(|d| day(&format!("2028-{}", d.as_str()?)).map(|d| (d.month(), d.day()))).collect::<Option<_>>()?;
                days.sort_unstable();
                days.dedup();
                if days.is_empty() {
                    return None;
                }
                Interval::Yearly(days)
            }
            "weekday" => {
                let mut days: Vec<_> = v["days"].as_array()?.iter().map(|d| d.as_u64().filter(|d| (1..=7).contains(d)).map(|d| d as u32)).collect::<Option<_>>()?;
                days.sort_unstable();
                days.dedup();
                if days.is_empty() {
                    return None;
                }
                Interval::Weekday(days)
            }
            "condition" => Interval::Condition { at: Some(level(v["at"].as_str()?)).filter(|l| *l > 0)?, n: whole("n", 0)? },
            "once" => Interval::Once(day(v["on"].as_str()?)?),
            "call" => Interval::Call,
            _ => return None,
        })
    }

    pub fn list(v: &Value) -> Option<Vec<Self>> {
        let list = v.as_array().filter(|l| l.len() <= 4)?;
        list.iter().map(Self::read).collect()
    }

    pub fn json(&self) -> Value {
        match self {
            Interval::Every { n, unit, fixed } => {
                let unit = ["day", "week", "month", "year"][*unit as usize];
                json!({ "kind": "every", "n": n, "unit": unit, "base": if *fixed { "fixed" } else { "done" } })
            }
            Interval::Hours(n) => json!({ "kind": "hours", "n": num(*n) }),
            Interval::Yearly(days) => json!({ "kind": "yearly", "dates": days.iter().map(|(m, d)| format!("{m:02}-{d:02}")).collect::<Vec<_>>() }),
            Interval::Weekday(days) => json!({ "kind": "weekday", "days": days }),
            Interval::Condition { at, n } => json!({ "kind": "condition", "at": if *at == 1 { "fair" } else { "bad" }, "n": n }),
            Interval::Once(on) => json!({ "kind": "once", "on": on }),
            Interval::Call => json!({ "kind": "call" }),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Reading {
    pub on: Date,
    pub hours: f64,
}

#[derive(Clone, Debug)]
pub struct Stay {
    pub id: i64,
    pub kind: String,
    pub place: String,
    pub start: Date,
    pub end: Date,
}

/// The last finished cycle. `due` is the day it was due before any move; it is empty when the person only told when it was last done.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Base {
    pub on: Option<Date>,
    pub hours: Option<f64>,
    pub due: Option<Date>,
}

/// Everything the next day is counted from.
#[derive(Clone)]
pub struct Facts<'a> {
    pub today: Date,
    pub intervals: &'a [Interval],
    pub start: Option<Date>,
    pub base: Base,
    pub created: Date,
    pub created_hours: Option<f64>,
    pub moved_on: Option<Date>,
    pub moved_hours: Option<f64>,
    /// Readings by day of the counter that applies. None: no counter on the part or above it.
    pub readings: Option<&'a [Reading]>,
    pub condition: Option<(u8, Date)>,
    /// By first day.
    pub stays: &'a [Stay],
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Hours {
    pub from: f64,
    pub to: f64,
    pub left: f64,
    pub per_day: Option<f64>,
}

/// What one interval says about the next day. `why` is its kind in `job.why`.
#[derive(Clone, Debug)]
pub struct Turn {
    pub why: &'static str,
    pub on: Option<Date>,
    pub from: Option<Date>,
    pub hours: Option<Hours>,
    pub stay: Option<usize>,
    pub problem: Option<&'static str>,
    /// Past its hours, though no day can be told.
    pub over: bool,
}

impl Turn {
    fn at(why: &'static str, on: Option<Date>, from: Option<Date>) -> Self {
        Turn { why, on, from, hours: None, stay: None, problem: None, over: false }
    }

    fn stuck(problem: &'static str) -> Self {
        Turn { problem: Some(problem), ..Turn::at("problem", None, None) }
    }
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Due {
    pub on: Option<Date>,
    /// The day before it was moved.
    pub planned: Option<Date>,
    pub hours: Option<f64>,
    pub left: Option<f64>,
    /// The day is told from the running hours.
    pub forecast: bool,
    pub over: bool,
    pub problem: Option<&'static str>,
    pub ended: bool,
}

/// Hours per day over the last four readings, as tenths of an hour over days.
fn pace(readings: &[Reading]) -> Option<(i64, i64)> {
    let last = &readings[readings.len().saturating_sub(4)..];
    let (a, b) = (last.first()?, last.last()?);
    let days = (b.on - a.on).num_days();
    (days > 0).then(|| (tenths(b.hours) - tenths(a.hours), days))
}

pub fn per_day(readings: &[Reading]) -> Option<f64> {
    pace(readings).map(|(more, days)| more as f64 / 10.0 / days as f64)
}

/// The value on a day, on the straight line between readings.
pub fn hours_on(readings: &[Reading], on: Date) -> Option<f64> {
    let next = readings.partition_point(|r| r.on <= on);
    let Some(a) = next.checked_sub(1).map(|i| &readings[i]) else { return Some(readings.first()?.hours) };
    let Some(b) = readings.get(next) else { return Some(a.hours) };
    Some(a.hours + (b.hours - a.hours) * (on - a.on).num_days() as f64 / (b.on - a.on).num_days() as f64)
}

/// The first `anchor + k cycles` after a day. Counted from the anchor, so the 31st comes back after a February.
fn on_grid(anchor: Date, n: i64, unit: Unit, after: Date) -> Date {
    let (gap, size) = match unit {
        Unit::Day => ((after - anchor).num_days(), n),
        Unit::Week => ((after - anchor).num_days(), 7 * n),
        _ => (i64::from(after.year() - anchor.year()) * 12 + i64::from(after.month()) - i64::from(anchor.month()), if unit == Unit::Year { 12 * n } else { n }),
    };
    let first = gap.div_euclid(size).max(0);
    (first..).map(|k| unit.add(anchor, k * n)).find(|d| *d > after).unwrap_or(after)
}

fn yearly(days: &[(u32, u32)], after: Date) -> Option<Date> {
    let on = |y: i32, (m, d): (u32, u32)| Date::from_ymd_opt(y, m, d).unwrap_or_else(|| month_end(y, m));
    (after.year()..).take(2).flat_map(|y| days.iter().map(move |d| on(y, *d))).find(|d| *d > after)
}

fn turn(f: &Facts, i: &Interval) -> Turn {
    let last = f.base.on.max(f.base.due);
    let after = last.or(f.start.map(|s| plus(s, -1))).unwrap_or(f.created);
    match i {
        Interval::Every { n, unit, fixed } => match (f.base.on, f.start) {
            (None, Some(start)) => Turn::at("start", Some(start), None),
            (None, None) => Turn::at("first", Some(unit.add(f.created, *n)), Some(f.created)),
            (Some(done), _) if !fixed => Turn::at("every", Some(unit.add(done, *n)), Some(done)),
            (Some(done), start) => {
                let anchor = start.unwrap_or(if f.base.due.is_none() { done } else { f.created });
                Turn::at("fixed", Some(on_grid(anchor, *n, *unit, after)), Some(anchor))
            }
        },
        Interval::Yearly(days) => Turn::at("yearly", yearly(days, after), None),
        Interval::Weekday(days) => Turn::at("weekday", (1..=7).map(|n| plus(after, n)).find(|d| days.contains(&d.weekday().number_from_monday())), None),
        Interval::Once(on) if f.base.due.is_none() => Turn::at("once", Some(*on), None),
        Interval::Once(_) => Turn::stuck("ended"),
        Interval::Condition { at, n } => match f.condition {
            Some((level, since)) if level >= *at => {
                let from = f.base.on.map_or(since, |on| on.max(since));
                Turn::at("condition", Some(plus(from, *n)), Some(from))
            }
            _ => Turn::at("condition", None, None),
        },
        Interval::Call => match f.stays.iter().position(|s| f.base.on.map_or(s.end >= f.created, |on| s.start > on)) {
            Some(at) => Turn { stay: Some(at), ..Turn::at("call", Some(f.stays[at].end), None) },
            None => Turn::stuck("no_call"),
        },
        Interval::Hours(n) => hours_turn(f, *n),
    }
}

fn hours_turn(f: &Facts, n: f64) -> Turn {
    let Some(readings) = f.readings else { return Turn::stuck("no_counter") };
    let Some(now) = readings.last() else { return Turn::stuck("need_hours") };
    let begun = match f.base.on {
        Some(on) => f.base.hours.or_else(|| hours_on(readings, on)),
        None => f.created_hours,
    };
    let from = begun.unwrap_or(readings[0].hours);
    let to = f.moved_hours.unwrap_or(round1(from + n));
    let left = tenths(to) - tenths(now.hours);
    let speed = pace(readings);
    let hours = Some(Hours { from, to, left: left as f64 / 10.0, per_day: per_day(readings) });
    let (on, problem) = match speed {
        _ if left == 0 => (Some(f.today), None),
        None => (None, Some("need_hours")),
        Some((0, _)) => (None, Some("still")),
        Some((more, days)) => match (left * days).div_euclid(more) {
            away if away.abs() > FAR => (None, Some("far")),
            away => (Some(plus(now.on, away)), None),
        },
    };
    let over = left < 0;
    Turn { hours, problem: problem.filter(|_| !over), over, ..Turn::at("hours", on, None) }
}

pub fn turns(f: &Facts) -> Vec<Turn> {
    let mut all: Vec<Turn> = f.intervals.iter().map(|i| turn(f, i)).collect();
    // Nothing of the first cycle is due before the start.
    if let (None, Some(start)) = (f.base.on, f.start) {
        for t in &mut all {
            t.on = t.on.map(|on| on.max(start));
            t.over &= start <= f.today;
        }
    }
    all
}

pub fn due(f: &Facts) -> Due {
    let all = turns(f);
    let hours = all.iter().filter_map(|t| t.hours).min_by_key(|h| tenths(h.left));
    let sooner = all.iter().filter(|t| t.on.is_some()).min_by_key(|t| t.on);
    let mut out = Due {
        on: sooner.and_then(|t| t.on),
        hours: hours.map(|h| h.to),
        left: hours.map(|h| h.left),
        forecast: sooner.is_some_and(|t| t.why == "hours"),
        ..Due::default()
    };
    let unseen = all.iter().any(|t| t.over && t.on.is_none());
    if unseen && out.on.is_some_and(|on| on >= f.today) {
        out.on = None;
        out.forecast = false;
    }
    out.planned = out.on;
    if let Some(on) = f.moved_on {
        out.on = Some(on);
        out.forecast = false;
        out.over = on < f.today;
        return out;
    }
    out.over = unseen || out.on.is_some_and(|on| on < f.today);
    if out.on.is_none() && !out.over {
        out.ended = !all.is_empty() && all.iter().all(|t| t.problem == Some("ended"));
        out.problem = if out.ended { Some("ended") } else { all.iter().filter_map(|t| t.problem).find(|p| *p != "ended") };
    }
    out
}

/// How long before the due day a job counts as coming up.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Warn {
    pub n: f64,
    /// None: running hours.
    pub unit: Option<Unit>,
}

pub fn soon(d: &Due, warn: Warn, today: Date) -> bool {
    let near = match (d.on, warn.unit) {
        (Some(on), Some(unit)) => today >= unit.add(on, -(warn.n as i64)),
        (Some(on), None) => on == today || d.forecast && d.left.is_some_and(|left| left <= warn.n),
        (None, unit) => unit.is_none() && d.left.is_some_and(|left| left <= warn.n),
    };
    near && !d.over
}

/// Each time the job comes up from today until a day, taking each one as done when it is due. What is late is done today.
pub fn ahead(f: &Facts, until: Date, most: usize) -> Vec<Date> {
    let mut f = f.clone();
    let mut out: Vec<Date> = vec![];
    while out.len() < most {
        let next = due(&f);
        let Some(on) = next.on.or(next.over.then_some(f.today)) else { break };
        let on = on.max(f.today);
        let on = out.last().map_or(on, |last| on.max(plus(*last, 1)));
        if on > until {
            break;
        }
        out.push(on);
        let reached = next.hours.filter(|_| next.forecast && next.on == Some(on));
        f.base = Base { on: Some(on), hours: reached.or_else(|| f.readings.and_then(|r| going_on(r, on))), due: next.planned.or(Some(on)) };
        (f.moved_on, f.moved_hours, f.condition) = (None, None, None);
    }
    out
}

/// The value the counter will have on a day after its last reading.
fn going_on(readings: &[Reading], on: Date) -> Option<f64> {
    let last = readings.last()?;
    let days = (on - last.on).num_days().max(0) as f64;
    Some(round1(last.hours + per_day(readings).unwrap_or(0.0) * days))
}

/// The hours of each month of a year. None: one reading says nothing about how fast it goes.
pub fn monthly(readings: &[Reading], year: i32) -> Option<Vec<Option<f64>>> {
    let [first, .., last] = readings else { return None };
    let ends = std::iter::once(month_end(year - 1, 12)).chain((1..=12).map(|m| month_end(year, m)));
    let at: Vec<f64> = ends.filter_map(|d| hours_on(readings, d)).collect();
    // Before the first reading and after the last one nobody knows, which is not the same as 0.
    let known = |m: i32| (first.on.year() * 12 + first.on.month0() as i32..=last.on.year() * 12 + last.on.month0() as i32).contains(&(year * 12 + m));
    Some(at.windows(2).zip(0..).map(|(w, m)| known(m).then(|| round1(w[1] - w[0]))).collect())
}

/// Which of the four weeks of a month a day is in.
pub fn week(d: Date) -> usize {
    ((d.day0() / 7) as usize).min(3)
}

/// `n` jobs in a week, in a year of `total` jobs over 48 weeks.
pub fn week_color(n: i64, total: i64) -> &'static str {
    match n * 48 {
        x if n >= 5 && x >= 3 * total => "red",
        x if n >= 3 && x >= 2 * total => "orange",
        _ => "gray",
    }
}

/// Late jobs per vessel, against the average of all teams.
pub fn team_colors(rates: &[f64]) -> Vec<&'static str> {
    let average = rates.iter().sum::<f64>() / rates.len().max(1) as f64;
    let color = |r: &f64| match *r {
        _ if average == 0.0 => "blue",
        r if r >= average => "red",
        r if r >= average * 0.6 => "orange",
        _ => "blue",
    };
    rates.iter().map(color).collect()
}

pub fn arrow(now: i64, before: Option<i64>) -> &'static str {
    match before {
        Some(b) if now > b => "up",
        Some(b) if now < b => "down",
        _ => "",
    }
}
