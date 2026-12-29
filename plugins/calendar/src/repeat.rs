//! How an event comes round again.
use crate::day;
use chrono::{Datelike, NaiveDate};
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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

    pub fn name(self) -> &'static str {
        match self {
            Unit::Day => "day",
            Unit::Week => "week",
            Unit::Month => "month",
            Unit::Year => "year",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Repeat {
    /// 1 to 99.
    pub every: i64,
    pub unit: Unit,
    /// Only for weeks: 1 is Monday, 7 is Sunday, in order and at least one.
    pub days: Vec<i64>,
    /// The last day it may start on.
    pub until: Option<NaiveDate>,
}

impl Repeat {
    pub fn json(&self) -> Value {
        json!({ "every": self.every, "unit": self.unit.name(), "days": self.days, "until": self.until.map(day::write) })
    }

    /// The days it comes round on, from `from` to `to`, for an event that began on `first`. What comes before `from` is not walked through.
    pub fn starts(&self, first: NaiveDate, from: NaiveDate, to: NaiveDate) -> Vec<NaiveDate> {
        let (from, to) = (from.max(first), self.until.map_or(to, |u| u.min(to)));
        if from > to {
            return vec![];
        }
        let every = self.every.max(1);
        let fits = |d: &NaiveDate| (from..=to).contains(d);
        match self.unit {
            Unit::Day => {
                let skipped = (day::days(first, from) + every - 1) / every * every;
                (0..=(day::days(first, to) - skipped).div_euclid(every)).map(|n| day::plus(first, skipped + n * every)).filter(fits).collect()
            }
            Unit::Week => {
                let base = day::monday(first);
                let weeks = |d| day::days(base, day::monday(d)) / 7;
                let begin = weeks(from) / every * every;
                let mondays = (begin..=weeks(to)).step_by(every as usize).map(|w| day::plus(base, w * 7));
                mondays.flat_map(|m| self.days.iter().map(move |n| day::plus(m, n - 1))).filter(fits).collect()
            }
            Unit::Month | Unit::Year => {
                let step = if self.unit == Unit::Year { every * 12 } else { every };
                let base = day::month_index(first);
                let begin = base + (day::month_index(from) - base) / step * step;
                (begin..=day::month_index(to)).step_by(step as usize).filter_map(|m| day::in_month(m, first.day())).filter(fits).collect()
            }
        }
    }
}
