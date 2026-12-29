//! Everything kept about the staff but their records: read whole for each request, so that every rule works on plain values.
use crate::day;
use crate::db;
use crate::form::number;
use crate::rpc::Out;
use chrono::{NaiveDate, NaiveDateTime};
use rusqlite::{Connection, Row};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Basis {
    Joined,
    Fiscal,
    None,
}

impl Basis {
    pub fn read(s: &str) -> Option<Self> {
        [Basis::Joined, Basis::Fiscal, Basis::None].into_iter().find(|b| b.name() == s)
    }

    pub fn name(self) -> &'static str {
        match self {
            Basis::Joined => "joined",
            Basis::Fiscal => "fiscal",
            Basis::None => "none",
        }
    }
}

#[derive(Clone, PartialEq, Hash, Debug)]
pub struct Rules {
    pub basis: Basis,
    /// The first fiscal year is rounded up to half days.
    pub half: bool,
    pub grace: i64,
    pub auto_rest: bool,
    /// Hours. 0: not watched.
    pub week_limit: i64,
}

impl Rules {
    pub fn of(v: &Value) -> Self {
        Rules {
            basis: v["basis"].as_str().and_then(Basis::read).unwrap_or(Basis::Joined),
            half: v["round"] == "half",
            grace: v["grace"].as_i64().unwrap_or(0),
            auto_rest: v["auto_rest"].as_bool().unwrap_or(true),
            week_limit: v["week_limit"].as_i64().unwrap_or(52),
        }
    }

    pub fn json(&self) -> Value {
        json!({ "basis": self.basis.name(), "round": if self.half { "half" } else { "exact" }, "grace": self.grace, "auto_rest": self.auto_rest, "week_limit": self.week_limit })
    }
}

#[derive(Clone, PartialEq, Hash, Debug)]
pub struct Staff {
    pub id: i64,
    pub name: String,
    pub joined: NaiveDate,
    pub last: Option<NaiveDate>,
    /// 1 is Monday, 7 is Sunday: "12345".
    pub weekdays: String,
    pub starts: i64,
    /// 1440 and more: on the next day.
    pub ends: i64,
    pub sample: bool,
}

impl Staff {
    /// Someone only known by name and first day.
    pub fn new(id: i64, name: &str, joined: NaiveDate) -> Self {
        Staff { id, name: name.into(), joined, last: None, weekdays: "12345".into(), starts: 540, ends: 1080, sample: false }
    }

    /// As it is kept for taking back.
    pub fn raw(&self) -> Value {
        json!({ "id": self.id, "name": self.name, "joined": day::write(self.joined), "last": self.last.map(day::write), "weekdays": self.weekdays, "starts": self.starts, "ends": self.ends })
    }

    pub fn employed(&self, d: NaiveDate) -> bool {
        d >= self.joined && self.last.is_none_or(|l| d <= l)
    }

    pub fn weekday_list(&self) -> Vec<i64> {
        self.weekdays.bytes().map(|b| i64::from(b - b'0')).collect()
    }

    fn row(r: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Staff {
            id: r.get(0)?,
            name: r.get(1)?,
            joined: date_at(r, 2)?,
            last: maybe_date_at(r, 3)?,
            weekdays: r.get(4)?,
            starts: r.get(5)?,
            ends: r.get(6)?,
            sample: r.get(7)?,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    Annual,
    Am,
    Pm,
    Other,
}

impl Kind {
    pub fn read(s: &str) -> Option<Self> {
        [Kind::Annual, Kind::Am, Kind::Pm, Kind::Other].into_iter().find(|k| k.name() == s)
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Annual => "annual",
            Kind::Am => "am",
            Kind::Pm => "pm",
            Kind::Other => "other",
        }
    }

    pub fn whole(self) -> bool {
        matches!(self, Kind::Annual | Kind::Other)
    }

    /// How much of a workday it covers, times 100.
    pub fn covers(self) -> i64 {
        if self.whole() { 100 } else { 50 }
    }

    /// How much of the annual leave a workday of it takes, times 100.
    pub fn takes(self) -> i64 {
        if self == Kind::Other { 0 } else { self.covers() }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Stage {
    Pending,
    Approved,
    Rejected,
    Cancelled,
}

impl Stage {
    pub fn read(s: &str) -> Option<Self> {
        [Stage::Pending, Stage::Approved, Stage::Rejected, Stage::Cancelled].into_iter().find(|k| k.name() == s)
    }

    pub fn name(self) -> &'static str {
        match self {
            Stage::Pending => "pending",
            Stage::Approved => "approved",
            Stage::Rejected => "rejected",
            Stage::Cancelled => "cancelled",
        }
    }

    /// Waiting or approved: it holds its days.
    pub fn holds(self) -> bool {
        matches!(self, Stage::Pending | Stage::Approved)
    }
}

#[derive(Clone, PartialEq, Hash, Debug)]
pub struct Leave {
    pub id: i64,
    pub staff: i64,
    pub kind: Kind,
    pub label: String,
    pub first: NaiveDate,
    pub last: NaiveDate,
    pub reason: String,
    pub stage: Stage,
    pub why: String,
    pub sample: bool,
}

impl Leave {
    pub fn on(&self, d: NaiveDate) -> bool {
        self.first <= d && d <= self.last
    }

    fn row(r: &Row<'_>) -> rusqlite::Result<Self> {
        let (kind, stage): (String, String) = (r.get(2)?, r.get(7)?);
        Ok(Leave {
            id: r.get(0)?,
            staff: r.get(1)?,
            kind: Kind::read(&kind).unwrap_or(Kind::Other),
            label: r.get(3)?,
            first: date_at(r, 4)?,
            last: date_at(r, 5)?,
            reason: r.get(6)?,
            stage: Stage::read(&stage).unwrap_or(Stage::Cancelled),
            why: r.get(8)?,
            sample: r.get(9)?,
        })
    }
}

#[derive(Clone, PartialEq, Hash, Debug)]
pub struct Adjustment {
    pub id: i64,
    pub staff: i64,
    /// Gives days. Otherwise days already used.
    pub add: bool,
    pub days: i64,
    pub day: NaiveDate,
    /// The last day they can be used on.
    pub until: Option<NaiveDate>,
    pub note: String,
    pub sample: bool,
}

impl Adjustment {
    pub fn json(&self) -> Value {
        json!({ "id": self.id, "sign": if self.add { "add" } else { "used" }, "days": number(self.days), "day": day::write(self.day), "until": self.until.map(day::write), "note": self.note, "sample": self.sample })
    }

    fn row(r: &Row<'_>) -> rusqlite::Result<Self> {
        let sign: String = r.get(2)?;
        Ok(Adjustment { id: r.get(0)?, staff: r.get(1)?, add: sign == "add", days: r.get(3)?, day: date_at(r, 4)?, until: maybe_date_at(r, 5)?, note: r.get(6)?, sample: r.get(7)? })
    }
}

pub fn date_at(r: &Row<'_>, i: usize) -> rusqlite::Result<NaiveDate> {
    maybe_date_at(r, i)?.ok_or(rusqlite::Error::InvalidQuery)
}

fn maybe_date_at(r: &Row<'_>, i: usize) -> rusqlite::Result<Option<NaiveDate>> {
    Ok(r.get::<_, Option<String>>(i)?.as_deref().and_then(day::read))
}

#[derive(Clone)]
pub struct Book {
    pub rules: Rules,
    pub staff: Vec<Staff>,
    pub leaves: Vec<Leave>,
    pub adjustments: Vec<Adjustment>,
    /// Name, and whether it came with the sample.
    pub holidays: BTreeMap<NaiveDate, (String, bool)>,
    pub seen: HashSet<String>,
}

impl Book {
    pub fn load(c: &Connection) -> Out<Self> {
        Ok(Book {
            rules: Rules::of(&db::setting(c, "rules")?),
            staff: db::all(c, "SELECT id, name, joined, last_day, weekdays, starts, ends, sample FROM staff ORDER BY id", [], Staff::row)?,
            leaves: db::all(c, "SELECT id, staff, kind, label, first, last, reason, state, why, sample FROM leaves ORDER BY id", [], Leave::row)?,
            adjustments: db::all(c, "SELECT id, staff, sign, days, day, until, note, sample FROM adjustments ORDER BY id", [], Adjustment::row)?,
            holidays: db::all(c, "SELECT day, name, sample FROM holidays", [], |r| Ok((date_at(r, 0)?, (r.get(1)?, r.get(2)?))))?.into_iter().collect(),
            seen: db::all(c, "SELECT issue FROM seen", [], |r| r.get(0))?.into_iter().collect(),
        })
    }

    pub fn person(&self, id: i64) -> Option<&Staff> {
        self.staff.iter().find(|s| s.id == id)
    }

    pub fn name(&self, id: i64) -> &str {
        self.person(id).map_or("", |s| s.name.as_str())
    }

    pub fn workday(&self, s: &Staff, d: NaiveDate) -> bool {
        s.employed(d) && s.weekday_list().contains(&day::weekday(d)) && !self.holidays.contains_key(&d)
    }

    pub fn leaves_on(&self, staff: i64, d: NaiveDate, stage: Stage) -> Vec<&Leave> {
        self.leaves.iter().filter(|l| l.staff == staff && l.stage == stage && l.on(d)).collect()
    }

    /// The workdays a leave falls on.
    pub fn workdays(&self, l: &Leave) -> Vec<NaiveDate> {
        let Some(s) = self.person(l.staff) else { return vec![] };
        day::each(l.first, l.last).filter(|d| self.workday(s, *d)).collect()
    }

    /// Days a leave takes from the annual leave and workdays it covers, times 100.
    pub fn cost(&self, l: &Leave) -> (i64, i64) {
        let n = self.workdays(l).len() as i64;
        (n * l.kind.takes(), n * l.kind.covers())
    }

    pub fn leave_json(&self, l: &Leave) -> Value {
        let (days, workdays) = self.cost(l);
        json!({
            "id": l.id, "staff": l.staff, "name": self.name(l.staff), "kind": l.kind.name(), "label": l.label, "from": day::write(l.first), "to": day::write(l.last),
            "days": number(days), "workdays": number(workdays), "reason": l.reason, "state": l.stage.name(), "why": l.why, "sample": l.sample,
        })
    }

    pub fn gone(&self, s: &Staff, now: NaiveDateTime) -> bool {
        s.last.is_some_and(|l| l < now.date())
    }
}
