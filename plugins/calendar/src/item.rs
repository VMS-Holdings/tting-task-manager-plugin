//! One line on the calendar: an occurrence of the person's own event, or a date of another place.
use crate::book::Event;
use crate::day;
use crate::others::{Dated, SOURCES};
use chrono::NaiveDate;
use serde_json::{Value, json};
use std::cmp::Ordering;

pub const DAY: i64 = 1440;

#[derive(Debug, Clone)]
pub struct Item {
    pub key: String,
    /// `mine`, or the id of another place.
    pub source: &'static str,
    pub kind: &'static str,
    pub deadline: bool,
    pub id: Option<i64>,
    pub list: Option<i64>,
    pub title: String,
    pub amount: Option<i64>,
    pub currency: Option<String>,
    pub start: NaiveDate,
    pub end: NaiveDate,
    /// Minutes from midnight of `start` and of `end`.
    pub time: Option<(i64, i64)>,
    pub at: Option<i64>,
    pub place: String,
    pub repeat: bool,
    pub sample: bool,
    pub prepares: Option<String>,
    pub open: Value,
}

impl Item {
    pub fn own(e: &Event, start: NaiveDate) -> Self {
        Item {
            key: format!("e{}:{}", e.id, day::write(start)),
            source: "mine",
            kind: "event",
            deadline: false,
            id: Some(e.id),
            list: Some(e.list),
            title: e.title.clone(),
            amount: None,
            currency: None,
            start,
            end: day::plus(start, day::days(e.start, e.end)),
            time: e.time,
            at: None,
            place: e.place.clone(),
            repeat: e.repeat.is_some(),
            sample: e.sample,
            prepares: e.prepares.clone(),
            open: Value::Null,
        }
    }

    pub fn other(source: &'static str, d: Dated, sample: bool) -> Self {
        Item {
            key: format!("{source}|{}", d.key),
            source,
            kind: d.kind,
            deadline: d.deadline,
            id: None,
            list: None,
            title: d.title,
            amount: d.amount,
            currency: d.currency,
            start: d.date,
            end: d.date,
            time: d.time,
            at: d.at,
            place: d.place,
            repeat: false,
            sample,
            prepares: None,
            open: if sample { Value::Null } else { d.open },
        }
    }

    pub fn json(&self) -> Value {
        json!({
            "key": self.key, "source": self.source, "kind": self.kind, "deadline": self.deadline, "id": self.id, "list": self.list, "title": self.title,
            "amount": self.amount, "currency": self.currency, "start": day::write(self.start), "end": day::write(self.end),
            "start_time": self.time.map(|t| day::write_time(t.0)), "end_time": self.time.map(|t| day::write_time(t.1)), "at": self.at.map(day::write_time),
            "place": self.place, "repeat": self.repeat, "sample": self.sample, "prepares": self.prepares, "open": self.open,
        })
    }

    /// The last day it takes any of. An end at 00:00 takes nothing of its day.
    pub fn last(&self) -> NaiveDate {
        match self.time {
            Some((_, 0)) if self.end > self.start => day::plus(self.end, -1),
            _ => self.end,
        }
    }

    pub fn touches(&self, d: NaiveDate) -> bool {
        self.start <= d && d <= self.last()
    }

    /// Start and end in minutes from midnight of `base`, when it has them.
    pub fn span(&self, base: NaiveDate) -> Option<(i64, i64)> {
        self.time.map(|(a, b)| (day::days(base, self.start) * DAY + a, day::days(base, self.end) * DAY + b))
    }

    /// A bar over several days. One night past midnight is not.
    pub fn long(&self) -> bool {
        self.last() > self.start && self.span(self.start).is_none_or(|(a, b)| b - a >= DAY)
    }

    /// Its place in a day: several days, all day, other places without a start and an end, then by the clock.
    fn rank(&self, on: NaiveDate) -> (u8, i64, i64) {
        let place = SOURCES.iter().position(|x| x.id == self.source);
        match (self.time, place) {
            _ if self.long() => (0, day::days(on, self.start), -day::days(self.start, self.last())),
            (Some((from, _)), _) => (3, if self.start < on { 0 } else { from }, 0),
            (None, None) => (1, 0, 0),
            (None, Some(n)) => (2, n as i64, self.at.unwrap_or(-1)),
        }
    }

    pub fn order(&self, with: &Item, on: NaiveDate) -> Ordering {
        self.rank(on).cmp(&with.rank(on)).then_with(|| self.title.cmp(&with.title)).then_with(|| self.key.cmp(&with.key))
    }
}
