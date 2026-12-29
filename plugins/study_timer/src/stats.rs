//! What a period adds up to. Only entries that are over count, each on the day it started.
use crate::clock::{self, Ctx, MINUTE};
use crate::entries::{self, Entry};
use crate::rpc::{Rpc, Wrong, ids, s, wrong};
use crate::subjects::{self, Subject};
use crate::{db, review};
use chrono::{Datelike, Months, NaiveDate};
use rusqlite::Connection;
use serde_json::{Value, json};

pub const PERIODS: [&str; 6] = ["today", "last7", "week", "last_week", "month", "custom"];
const YEAR: i64 = 366;
/// More days than this get one bar a week.
const DAY_BARS: i64 = 31;

pub struct Period {
    name: String,
    offset: i64,
    pub from: NaiveDate,
    pub to: NaiveDate,
}

impl Period {
    /// `offset` 0 is the period with today, -1 the one before. Days chosen by hand have no neighbors.
    pub fn read(ctx: &Ctx, args: &Value) -> Result<Self, Wrong> {
        let name = args["period"].as_str().filter(|p| PERIODS.contains(p)).unwrap_or("last7").to_string();
        let offset = if name == "custom" { 0 } else { args["offset"].as_i64().unwrap_or(0).clamp(-10_000, 0) };
        let today = ctx.today();
        let days = |from: NaiveDate, n: i64| {
            let from = clock::shift(from, n * offset);
            (from, clock::shift(from, n - 1))
        };
        let (from, to) = match name.as_str() {
            "today" => days(today, 1),
            "week" => days(ctx.week_from(today), 7),
            "last_week" => days(clock::shift(ctx.week_from(today), -7), 7),
            "month" => {
                let first = today.with_day(1).unwrap_or(today);
                let first = first.checked_sub_months(Months::new(offset.unsigned_abs() as u32)).unwrap_or(first);
                (first, first.checked_add_months(Months::new(1)).map_or(first, |next| clock::shift(next, -1)))
            }
            "custom" => {
                let from = clock::read_day(&s(args, "from")).ok_or(("from", "bad.date"))?;
                let to = clock::read_day(&s(args, "to")).ok_or(("to", "bad.date"))?;
                match (to - from).num_days() {
                    n if n < 0 => return Err(("from", "bad.range")),
                    n if n >= YEAR => return Err(("to", "bad.range_long")),
                    _ => (from, to),
                }
            }
            _ => days(clock::shift(today, -6), 7),
        };
        Ok(Period { name, offset, from, to })
    }

    pub fn days(&self) -> i64 {
        (self.to - self.from).num_days() + 1
    }

    fn holds(&self, day: NaiveDate) -> bool {
        (self.from..=self.to).contains(&day)
    }
}

fn sum<'a>(of: impl Iterator<Item = &'a Entry>) -> i64 {
    of.map(|e| e.secs(0)).sum()
}

/// Whole percents that add up to 100: what is missing goes to the largest remainders.
pub fn percents(of: &[i64]) -> Vec<i64> {
    let total: i64 = of.iter().sum();
    if total == 0 {
        return vec![0; of.len()];
    }
    let mut out: Vec<i64> = of.iter().map(|n| n * 100 / total).collect();
    let mut order: Vec<usize> = (0..of.len()).collect();
    order.sort_by_key(|i| -(of[*i] * 100 % total));
    let missing = 100 - out.iter().sum::<i64>();
    for i in order.into_iter().take(missing as usize) {
        out[i] += 1;
    }
    out
}

/// Time by subject, the longest first.
pub fn by_subject(of: &[Entry]) -> Vec<(Option<i64>, i64)> {
    let mut sums: Vec<(Option<i64>, i64)> = vec![];
    for e in of {
        match sums.iter_mut().find(|(id, _)| *id == e.subject_id) {
            Some((_, n)) => *n += e.secs(0),
            None => sums.push((e.subject_id, e.secs(0))),
        }
    }
    sums.sort_by_key(|(id, n)| (-n, *id));
    sums
}

fn by_json(of: &[(Option<i64>, i64)]) -> Value {
    of.iter().map(|(id, secs)| json!({ "subject_id": id, "secs": secs })).collect()
}

fn goal(p: &Period, today: NaiveDate, s: &Subject, secs: i64) -> Value {
    let Some(min) = s.goal_min.filter(|_| matches!(p.name.as_str(), "last7" | "week" | "last_week")) else { return Value::Null };
    let left = (min * MINUTE - secs).max(0);
    json!({ "min": min, "percent": secs * 100 / (min * MINUTE), "left": left, "done": left == 0, "past": p.to < today })
}

fn bars(ctx: &Ctx, p: &Period, of: &[Entry], order: &[(Option<i64>, i64)]) -> Vec<Value> {
    let weekly = p.days() > DAY_BARS;
    let mut bars = vec![];
    let mut from = p.from;
    while from <= p.to {
        let to = if weekly { clock::shift(ctx.week_from(from), 6).min(p.to) } else { from };
        let here: Vec<Entry> = of.iter().filter(|e| (from..=to).contains(&e.day())).cloned().collect();
        let mut by = by_subject(&here);
        // Every bar is stacked in the order of the table.
        by.sort_by_key(|(id, _)| order.iter().position(|(o, _)| o == id));
        bars.push(json!({ "from": from.to_string(), "to": to.to_string(), "secs": sum(here.iter()), "by": by_json(&by) }));
        from = clock::shift(to, 1);
    }
    bars
}

pub fn stats(c: &Connection, ctx: &Ctx, args: &Value) -> Rpc {
    let p = match Period::read(ctx, args) {
        Ok(p) => p,
        Err(bad) => return Ok(wrong(&[bad])),
    };
    let chosen = ids(args, "subjects");
    let takes = |id: Option<i64>| chosen.is_empty() || chosen.contains(&id.unwrap_or(0));
    let every = entries::between(c, p.from, p.to)?;
    let any = !every.is_empty();
    let found: Vec<Entry> = every.into_iter().filter(|e| takes(e.subject_id)).collect();
    let total = sum(found.iter());
    let today = ctx.today();
    let of = entries::first_day(c)?.map_or(0, |first| (p.to.min(today) - p.from.max(first)).num_days() + 1).max(0);
    let mut studied: Vec<NaiveDate> = found.iter().map(Entry::day).collect();
    studied.dedup();

    let subjects = subjects::list(c, ctx)?;
    let mut sums = by_subject(&found);
    let mut unstudied: Vec<&Subject> = subjects.iter().filter(|s| !s.archived && takes(Some(s.id)) && !goal(&p, today, s, 0).is_null()).collect();
    unstudied.retain(|s| !sums.iter().any(|(id, _)| *id == Some(s.id)));
    sums.extend(unstudied.iter().map(|s| (Some(s.id), 0)));
    let shares = percents(&sums.iter().map(|x| x.1).collect::<Vec<_>>());
    let table: Vec<Value> = sums
        .iter()
        .zip(shares)
        .map(|((id, secs), percent)| {
            let s = subjects.iter().find(|s| Some(s.id) == *id);
            json!({ "subject_id": id, "name": s.map(|s| &s.name), "color": s.map(|s| s.color), "archived": s.is_some_and(|s| s.archived), "secs": secs,
                "percent": percent, "under_one": *secs > 0 && percent == 0, "goal": s.map(|s| goal(&p, today, s, *secs)) })
        })
        .collect();

    let running = entries::running(c)?.filter(|e| p.holds(e.day()) && takes(e.subject_id));
    let one_day = p.days() == 1;
    Ok(json!({
        "period": p.name, "offset": p.offset, "from": p.from.to_string(), "to": p.to.to_string(), "days": p.days(), "can_next": p.offset < 0,
        "total": total, "average": if of > 0 { total / of } else { 0 }, "studied": studied.len(), "of": of, "any": any,
        "running": running.map(|e| e.secs(ctx.now)),
        "unit": match p.days() { 1 => None, n if n > DAY_BARS => Some("week"), _ => Some("day") },
        "bars": if one_day { vec![] } else { bars(ctx, &p, &found, &sums) },
        "subjects": table,
        "entries": if one_day { found.iter().map(|e| e.json(ctx.now)).collect() } else { vec![] },
        "next": subjects::next(c, ctx)?.iter().map(subjects::Next::json).collect::<Vec<_>>(),
        "review": review::kept(c, ctx, &p)?,
        "sample": found.iter().any(|e| e.sample),
        "review_can": match any { _ if p.days() > review::DAYS => "too_long", true => "ok", false => "none" },
    }))
}

/// All that the timer screen shows.
pub fn state(c: &Connection, ctx: &Ctx, args: &Value) -> Rpc {
    let today = ctx.today();
    let week_from = ctx.week_from(today);
    let week = entries::between(c, week_from, today)?;
    let (days, more) = entries::days(c, ctx, args["days"].as_u64().unwrap_or(14) as usize)?;
    let subjects = subjects::list(c, ctx)?;
    let running = entries::running_json(c, ctx)?;
    let empty = subjects.is_empty() && days.is_empty() && running.is_null();
    Ok(json!({
        "rev": db::rev(c)?, "now": ctx.now, "today": today.to_string(), "week_from": week_from.to_string(), "running": running,
        "subjects": subjects.iter().map(Subject::json).collect::<Vec<_>>(),
        "sums": { "sample": week.iter().any(|e| e.sample), "today": sum(week.iter().filter(|e| e.day() == today)), "week": sum(week.iter()), "week_by": by_json(&by_subject(&week)) },
        "days": days, "more": more, "empty": empty, "sample": crate::sample::count(c)?, "draft": crate::draft::json(c, ctx)?, "reviewing": review::writing(c)?,
    }))
}
