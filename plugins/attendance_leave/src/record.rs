//! When one person came and went on one day. Times are minutes from midnight of that day: 1440 and more is the next day.
use crate::book::date_at;
use crate::day::{self, DAY};
use crate::form::{self, Bad, bad};
use crate::words;
use crate::{db, rpc::Out};
use chrono::{NaiveDate, NaiveDateTime};
use rusqlite::{Connection, Row};
use serde_json::{Value, json};
use std::collections::HashMap;

pub const NOTE: usize = 200;

#[derive(Clone, PartialEq, Hash, Debug)]
pub struct Rec {
    pub staff: i64,
    pub day: NaiveDate,
    pub came: Option<i64>,
    pub went: Option<i64>,
    pub rest: Option<i64>,
    pub note: String,
    pub sample: bool,
}

/// What is written about a day. What is left out is not known.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Given {
    pub came: Option<i64>,
    /// 1440 and more: on the next day.
    pub went: Option<i64>,
    /// `went` was said not to be on the next day.
    pub same_day: bool,
    pub rest: Option<i64>,
    pub note: String,
}

impl Rec {
    fn row(r: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Rec { staff: r.get(0)?, day: date_at(r, 1)?, came: r.get(2)?, went: r.get(3)?, rest: r.get(4)?, note: r.get(5)?, sample: r.get(6)? })
    }

    pub fn json(&self) -> Value {
        let mut v = json!({ "staff": self.staff, "day": day::write(self.day) });
        for (k, x) in self.times().as_object().into_iter().flatten() {
            v[k] = x.clone();
        }
        v
    }

    pub fn times(&self) -> Value {
        let next = self.went.is_some_and(|w| w >= DAY);
        json!({ "came": self.came.map(day::write_time), "went": self.went.map(day::write_time), "next": next, "rest": self.rest, "note": self.note })
    }

    /// As it is kept for taking back.
    pub fn raw(&self) -> Value {
        json!({ "staff": self.staff, "day": day::write(self.day), "came": self.came, "went": self.went, "rest": self.rest, "note": self.note, "sample": self.sample })
    }

    pub fn from_raw(v: &Value) -> Option<Self> {
        let r = Rec {
            staff: v["staff"].as_i64()?,
            day: form::date(&v["day"])?,
            came: v["came"].as_i64(),
            went: v["went"].as_i64(),
            rest: v["rest"].as_i64(),
            note: v["note"].as_str().unwrap_or_default().into(),
            sample: v["sample"] == true,
        };
        (r.came.is_some() || r.went.is_some()).then_some(r)
    }
}

/// Reads the four fields. A field that is wrong is named; the others are still read.
pub fn read_fields(v: &Value) -> (Given, Bad) {
    let mut wrong = Bad::new();
    let mut time = |k: &str| match form::given(v, k) {
        None => None,
        Some(x) => {
            let t = x.as_str().and_then(words::time).filter(|t| k == "went" || *t < DAY);
            if t.is_none() {
                wrong.extend(bad(k, "bad.time"));
            }
            t
        }
    };
    let (came, went) = (time("came"), time("went"));
    let rest = form::given(v, "rest").and_then(|x| {
        let n = x.as_i64().or_else(|| words::length(x.as_str()?)).filter(|n| *n >= 0);
        if n.is_none() {
            wrong.extend(bad("rest", "bad.rest"));
        }
        n
    });
    let went = went.map(|w| if v["next"] == true && w < DAY { w + DAY } else { w });
    let same_day = v["next"] == false && went.is_some_and(|w| w < DAY);
    (Given { came, went, same_day, rest, note: v["note"].as_str().unwrap_or_default().trim().to_string() }, wrong)
}

/// Puts going after coming, on the next day unless it was said not to be, and names what cannot be. The same time twice is
/// one stamp in both columns, not a whole day.
pub fn settle(mut r: Rec, same_day: bool) -> Result<Rec, Bad> {
    if r.came.is_none() && r.went.is_none() {
        return Err(bad("came", "bad.no_times"));
    }
    if let (Some(came), Some(went)) = (r.came, r.went) {
        if went == came || (went < came && same_day) {
            return Err(bad("went", "bad.went_early"));
        }
        let went = if went < came { went + DAY } else { went };
        r.went = Some(went);
        if went - came > DAY {
            return Err(bad("went", "bad.stay_long"));
        }
    }
    let stay = r.came.zip(r.went).map_or(DAY, |(came, went)| went - came);
    if r.rest.is_some_and(|rest| rest >= stay) {
        return Err(bad("rest", "bad.rest_long"));
    }
    Ok(r)
}

/// The whole day as the person wrote it.
pub fn read(staff: i64, v: &Value, now: NaiveDateTime) -> Result<Rec, Bad> {
    let (g, mut wrong) = read_fields(v);
    let on = read_day(&v["day"], now).map_err(|b| wrong.extend(b)).ok();
    if g.note.chars().count() > NOTE {
        wrong.extend(bad("note", "bad.note_long"));
    }
    match on {
        Some(on) if wrong.is_empty() => settle(Rec { staff, day: on, came: g.came, went: g.went, rest: g.rest, note: g.note, sample: false }, g.same_day),
        _ => Err(wrong),
    }
}

pub fn read_day(v: &Value, now: NaiveDateTime) -> Result<NaiveDate, Bad> {
    match form::date(v) {
        None => Err(bad("day", "bad.day")),
        Some(d) if d > now.date() => Err(bad("day", "bad.future")),
        Some(d) => Ok(d),
    }
}

/// What the record becomes when what is written goes over it, and whether that is `new`, `fill`, `change` or `same`.
pub fn over(was: Option<&Rec>, staff: i64, on: NaiveDate, g: &Given) -> Result<(&'static str, Rec), Bad> {
    let Some(was) = was else {
        return Ok(("new", settle(Rec { staff, day: on, came: g.came, went: g.went, rest: g.rest, note: g.note.clone(), sample: false }, g.same_day)?));
    };
    if g.came.is_none() && g.went.is_none() && g.rest.is_none() && g.note.is_empty() {
        return Err(bad("came", "bad.no_times"));
    }
    let note = if g.note.is_empty() { was.note.clone() } else { g.note.clone() };
    let after = settle(Rec { came: g.came.or(was.came), went: g.went.or(was.went), rest: g.rest.or(was.rest), note, ..was.clone() }, g.same_day)?;
    let kept = |old: Option<i64>, new: Option<i64>| old.is_none() || old == new;
    // Only the coming tells that a going was on the next day.
    let went = was.went.map(|w| if was.came.is_none() && after.went == Some(w + DAY) { w + DAY } else { w });
    let fills = kept(was.came, after.came) && kept(went, after.went) && kept(was.rest, after.rest) && (was.note.is_empty() || was.note == after.note);
    let state = if after == *was { "same" } else if fills { "fill" } else { "change" };
    Ok((state, after))
}

const COLUMNS: &str = "staff, day, came, went, rest, note, sample";

pub fn get(c: &Connection, staff: i64, on: NaiveDate) -> Out<Option<Rec>> {
    Ok(db::one(c, &format!("SELECT {COLUMNS} FROM records WHERE staff = ?1 AND day = ?2"), (staff, day::write(on)), Rec::row)?)
}

pub fn put(c: &Connection, r: &Rec) -> Out<()> {
    c.execute(
        &format!(
            "INSERT INTO records ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT (staff, day) DO UPDATE SET came = excluded.came, went = excluded.went, rest = excluded.rest, note = excluded.note, sample = excluded.sample"
        ),
        (r.staff, day::write(r.day), r.came, r.went, r.rest, &r.note, r.sample),
    )?;
    Ok(())
}

pub fn delete(c: &Connection, staff: i64, on: NaiveDate) -> Out<()> {
    c.execute("DELETE FROM records WHERE staff = ?1 AND day = ?2", (staff, day::write(on)))?;
    Ok(())
}

/// The records of some days, and the first and last day with a record in every month there is.
pub struct Records {
    by: HashMap<(i64, NaiveDate), Rec>,
    spans: HashMap<i64, (NaiveDate, NaiveDate)>,
}

impl Records {
    pub fn load(c: &Connection, from: NaiveDate, to: NaiveDate) -> Out<Self> {
        Self::read(c, from, to, true)
    }

    /// Without the sample.
    pub fn own(c: &Connection, from: NaiveDate, to: NaiveDate) -> Out<Self> {
        Self::read(c, from, to, false)
    }

    fn read(c: &Connection, from: NaiveDate, to: NaiveDate, sample: bool) -> Out<Self> {
        let rows = db::all(c, &format!("SELECT {COLUMNS} FROM records WHERE day BETWEEN ?1 AND ?2 AND sample <= ?3"), (day::write(from), day::write(to), sample), Rec::row)?;
        let spans = db::all(c, "SELECT min(day), max(day) FROM records WHERE sample <= ?1 GROUP BY substr(day, 1, 7)", [sample], |r| Ok((date_at(r, 0)?, date_at(r, 1)?)))?;
        Ok(Records { by: rows.into_iter().map(|r| ((r.staff, r.day), r)).collect(), spans: spans.into_iter().map(|s| (day::month_index(s.0), s)).collect() })
    }

    pub fn all(c: &Connection) -> Out<Self> {
        let year = |y| NaiveDate::from_ymd_opt(y, 1, 1).unwrap_or_default();
        Self::load(c, year(1900), year(2200))
    }

    pub fn get(&self, staff: i64, on: NaiveDate) -> Option<&Rec> {
        self.by.get(&(staff, on))
    }

    pub fn each(&self) -> impl Iterator<Item = &Rec> {
        self.by.values()
    }

    pub fn months(&self) -> Vec<NaiveDate> {
        let mut out: Vec<NaiveDate> = self.spans.values().map(|s| day::month_start(s.0)).collect();
        out.sort();
        out
    }

    /// The days of a month on which having no record means something: between its first and last record, and before today.
    pub fn judged(&self, d: NaiveDate, today: NaiveDate) -> Option<(NaiveDate, NaiveDate)> {
        let (first, last) = *self.spans.get(&day::month_index(d))?;
        let last = last.min(day::plus(today, -1));
        (first <= last).then_some((first, last))
    }
}
