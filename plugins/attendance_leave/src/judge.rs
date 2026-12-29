//! What each day of each person comes to: hours, overtime, late, early, absent, a missing time. And the month they add up to.
use crate::book::{Book, Kind, Leave, Stage, Staff};
use crate::day::{self, DAY};
use crate::form::number;
use crate::record::{Rec, Records};
use crate::rpc::Out;
use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use rusqlite::Connection;
use serde_json::{Value, json};

/// The rest that goes with a length of time: half an hour past 4 hours and again past 8, never so that a longer one leaves less.
fn rest_in(minutes: i64) -> i64 {
    match minutes {
        ..=240 => 0,
        241..=270 => minutes - 240,
        271..=510 => 30,
        511..=540 => minutes - 480,
        _ => 60,
    }
}

/// Minutes worked in a stay. Without a written rest, the one of the planned length comes off whole, also when the stay was shorter.
pub fn work(stay: i64, planned: i64, rest: Option<i64>, auto: bool) -> i64 {
    match rest {
        Some(rest) => stay - rest,
        None if !auto => stay,
        None => stay - rest_in(planned).max(rest_in(stay)).min(stay),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    pub from: i64,
    pub to: i64,
    /// Minutes to work.
    pub hours: i64,
}

impl Plan {
    pub fn json(&self) -> Value {
        json!({ "from": day::write_time(self.from), "to": day::write_time(self.to), "next": self.to >= DAY })
    }
}

/// The times of a workday, with half a day off or not.
pub fn plan(s: &Staff, auto: bool, half: Option<Kind>) -> Plan {
    let length = s.ends - s.starts;
    let hours = work(length, length, None, auto);
    match half {
        Some(Kind::Am) => Plan { from: s.ends - hours / 2, to: s.ends, hours: hours / 2 },
        Some(Kind::Pm) => Plan { from: s.starts, to: s.starts + hours / 2, hours: hours / 2 },
        _ => Plan { from: s.starts, to: s.ends, hours },
    }
}

pub struct Cell<'a> {
    pub day: NaiveDate,
    pub state: &'static str,
    pub rec: Option<&'a Rec>,
    pub plan: Option<Plan>,
    pub late: i64,
    pub early: i64,
    pub worked: Option<i64>,
    pub extra: i64,
    /// Times 100, as is `leave`.
    pub absent: i64,
    pub leave: i64,
    /// `no_in` or `no_out`: also on a day off that was worked.
    pub missing: Option<&'static str>,
    pub workday: bool,
    pub leaves: Vec<&'a Leave>,
    pub pending: Vec<&'a Leave>,
}

impl Cell<'_> {
    pub fn json(&self) -> Value {
        let leave = |l: &&Leave| json!({ "id": l.id, "kind": l.kind.name(), "label": l.label });
        let mut v = json!({
            "day": day::write(self.day), "state": self.state, "came": null, "went": null, "next": false, "rest": null, "note": "", "has": self.rec.is_some(), "plan": self.plan.map(|p| p.json()),
            "late": self.late, "early": self.early, "worked": self.worked, "extra": self.extra, "absent": number(self.absent),
            "leaves": self.leaves.iter().map(leave).collect::<Vec<_>>(), "pending": self.pending.iter().map(leave).collect::<Vec<_>>(),
        });
        for (k, x) in self.rec.map(Rec::times).iter().filter_map(Value::as_object).flatten() {
            v[k] = x.clone();
        }
        v
    }
}

pub fn cell<'a>(b: &'a Book, r: &'a Records, s: &Staff, on: NaiveDate, now: NaiveDateTime) -> Cell<'a> {
    let rec = r.get(s.id, on);
    let mut x = Cell { day: on, state: "out", rec, plan: None, late: 0, early: 0, worked: None, extra: 0, absent: 0, leave: 0, missing: None, workday: false, leaves: vec![], pending: vec![] };
    if !s.employed(on) {
        return x;
    }
    x.workday = b.workday(s, on);
    if x.workday {
        x.leaves = b.leaves_on(s.id, on, Stage::Approved);
        x.pending = b.leaves_on(s.id, on, Stage::Pending);
    }
    x.leave = x.leaves.iter().map(|l| l.kind.covers()).sum::<i64>().min(100);
    let full = x.leave == 100;
    let half = x.leaves.first().map(|l| l.kind).filter(|_| !full);
    let times = plan(s, b.rules.auto_rest, half);
    x.plan = (x.workday && !full).then_some(times);
    let (came, went) = (rec.and_then(|r| r.came), rec.and_then(|r| r.went));
    let planned = x.plan.map_or(0, |p| p.to - p.from);
    x.worked = came.zip(went).map(|(came, went)| work(went - came, planned, rec.and_then(|r| r.rest), b.rules.auto_rest));
    let ends = day::plus(on, times.to.div_euclid(DAY)).and_time(NaiveTime::MIN) + chrono::Duration::minutes(times.to.rem_euclid(DAY));
    let working = on == now.date() || now < ends;
    x.missing = match (came, went) {
        (Some(_), None) if !working => Some("no_out"),
        (None, Some(_)) => Some("no_in"),
        _ => None,
    };
    if let Some(p) = x.plan {
        let over = |minutes: i64| if minutes > b.rules.grace { minutes } else { 0 };
        // On a night shift a time after midnight may be written without the next day: coming at 00:10 is late, not early.
        let morning = p.to - DAY;
        let shift = if came.map_or(went.is_some_and(|t| t < p.from && morning > 0), |t| t < morning) { DAY } else { 0 };
        x.late = came.map_or(0, |t| over(t + shift - p.from));
        x.early = went.map_or(0, |t| over(p.to - t - shift));
    }
    x.state = if !x.workday {
        x.extra = x.worked.unwrap_or(0);
        if rec.is_some() { "off_work" } else { "off" }
    } else if full {
        if rec.is_some() { "leave_work" } else { "leave" }
    } else if rec.is_some() {
        x.extra = x.worked.map_or(0, |w| (w - times.hours).max(0));
        x.missing.unwrap_or(if went.is_none() { "working" } else { "done" })
    } else if r.judged(on, now.date()).is_some_and(|(from, to)| from <= on && on <= to) {
        x.absent = 100 - x.leave;
        "absent"
    } else {
        "blank"
    };
    x
}

#[derive(Default, Clone, Debug, PartialEq)]
pub struct Sum {
    pub workdays: i64,
    pub came: i64,
    pub worked: i64,
    pub extra: i64,
    pub late: (i64, i64),
    pub early: (i64, i64),
    pub absent: i64,
    pub missing: i64,
    pub leave: i64,
}

impl Sum {
    pub fn of(cells: &[Cell]) -> Self {
        let mut sum = Sum::default();
        for x in cells.iter().filter(|x| x.state != "out") {
            sum.workdays += i64::from(x.workday);
            sum.came += i64::from(x.rec.is_some());
            sum.worked += x.worked.unwrap_or(0);
            sum.extra += x.extra;
            for (all, minutes) in [(&mut sum.late, x.late), (&mut sum.early, x.early)] {
                all.0 += i64::from(minutes > 0);
                all.1 += minutes;
            }
            sum.absent += x.absent;
            sum.missing += i64::from(x.missing.is_some());
            sum.leave += x.leave;
        }
        sum
    }

    pub fn json(&self) -> Value {
        let times = |(n, min): (i64, i64)| json!({ "n": n, "min": min });
        json!({
            "workdays": self.workdays, "came": self.came, "worked": self.worked, "extra": self.extra, "late": times(self.late), "early": times(self.early),
            "absent": number(self.absent), "missing": self.missing, "leave": number(self.leave),
        })
    }
}

pub struct Week {
    pub from: NaiveDate,
    pub worked: i64,
}

impl Week {
    pub fn to(&self) -> NaiveDate {
        day::plus(self.from, 6)
    }
}

pub struct Line<'a> {
    pub staff: &'a Staff,
    pub cells: Vec<Cell<'a>>,
    pub sum: Sum,
    /// Every week the month touches, whole: also its days in the next month.
    pub weeks: Vec<Week>,
}

/// One month of everyone who worked in it.
pub struct Month<'a> {
    pub first: NaiveDate,
    pub lines: Vec<Line<'a>>,
}

/// The records a month needs, and those on the days of leave that waits.
pub fn records(c: &Connection, b: &Book, month: NaiveDate) -> Out<Records> {
    let waiting = || b.leaves.iter().filter(|l| l.stage == Stage::Pending);
    let from = waiting().map(|l| l.first).chain([day::monday(day::month_start(month))]).min().unwrap_or(month);
    let to = waiting().map(|l| l.last).chain([day::plus(day::month_end(month), 6)]).max().unwrap_or(month);
    Records::load(c, from, to)
}

impl<'a> Month<'a> {
    pub fn of(b: &'a Book, r: &'a Records, month: NaiveDate, now: NaiveDateTime) -> Self {
        let (first, last) = (day::month_start(month), day::month_end(month));
        let here = |s: &&Staff| (s.joined <= last && s.last.is_none_or(|l| l >= first)) || day::each(first, last).any(|d| r.get(s.id, d).is_some());
        let line = |staff: &'a Staff| {
            let cells: Vec<Cell> = day::each(first, last).map(|d| cell(b, r, staff, d, now)).collect();
            let mondays = (0..6).map(|n| day::plus(day::monday(first), 7 * n)).filter(|d| *d <= last);
            let worked = |from: NaiveDate| day::each(from, day::plus(from, 6)).filter_map(|d| cell(b, r, staff, d, now).worked).sum();
            Line { staff, sum: Sum::of(&cells), cells, weeks: mondays.map(|from| Week { from, worked: worked(from) }).collect() }
        };
        Month { first, lines: b.staff.iter().filter(here).map(line).collect() }
    }

    pub fn json(&self, b: &Book) -> Value {
        let limit = b.rules.week_limit * 60;
        let week = |w: &Week| json!({ "from": day::write(w.from), "to": day::write(w.to()), "worked": w.worked, "left": (limit > 0).then_some(limit - w.worked) });
        let line = |l: &Line| {
            json!({ "staff": l.staff.id, "name": l.staff.name, "cells": l.cells.iter().map(Cell::json).collect::<Vec<_>>(), "sum": l.sum.json(), "weeks": l.weeks.iter().map(week).collect::<Vec<_>>() })
        };
        json!(self.lines.iter().map(line).collect::<Vec<_>>())
    }
}
