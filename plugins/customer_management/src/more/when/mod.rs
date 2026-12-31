//! What day and hour a piece of text means. The model only copies the words; the day is worked out here, so that it and the rules
//! read them the same way.
mod scan;
#[cfg(test)]
mod tests;
mod words;

use super::plain;
use crate::cx;
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime};
use scan::{Fact, Near, Part, Scan, Unit};

/// Whether the text tells what happened or what is to come: it decides which Friday and which year.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Lean {
    Past,
    Ahead,
}

/// The moment the text was written, where the person is.
#[derive(Clone, Copy)]
pub struct Base<'a> {
    pub now: NaiveDateTime,
    pub lang: &'a str,
}

impl<'a> Base<'a> {
    pub fn at(ms: i64, lang: &'a str) -> Self {
        Base { now: cx::local(ms).naive_local(), lang }
    }
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct When {
    pub day: Option<NaiveDate>,
    pub time: Option<NaiveTime>,
    pub until: Option<NaiveDateTime>,
    pub minutes: Option<i64>,
    /// The person has to look: a day that does not exist, or one that is not clear.
    pub doubt: bool,
}

impl When {
    pub fn starts(&self) -> Option<i64> {
        Some(cx::moment(self.day?, self.time?))
    }

    /// The end that was written, or the start and how long it takes.
    pub fn ends(&self) -> Option<i64> {
        let written = self.until.map(|t| cx::moment(t.date(), t.time()));
        written.or_else(|| Some(self.starts()? + self.minutes? * 60_000))
    }
}

pub fn read(text: &str, base: Base, lean: Lean) -> When {
    let folded = plain::fold(text);
    let facts = Scan::all(&folded, base.lang);
    if let Some(n) = facts.iter().find_map(|f| if let Fact::Away(Unit::Minute, n) = f { Some(*n) } else { None }) {
        let at = base.now + Duration::minutes(n);
        return When { day: Some(at.date()), time: at.time().with_nanosecond_zero(), ..When::default() };
    }
    let (day, mut doubt) = Days { facts: &facts, today: base.now.date(), lean }.read();
    let hours = Hours::read(&facts);
    let mut out = When { day, minutes: facts.iter().find_map(|f| if let Fact::Length(n) = f { Some(*n) } else { None }), ..When::default() };
    if let Some(h) = hours {
        let said = day.or((!doubt).then_some(base.now.date()));
        let late = |d: NaiveDate| NaiveDateTime::new(d, h.start) > base.now;
        out.day = said.map(|d| if h.next_day && !(day.is_none() && lean == Lean::Past) { d + Duration::days(1) } else { d });
        doubt |= day.is_none() && lean == Lean::Past && out.day.is_some_and(late);
        out.time = Some(h.start);
        out.until = out.day.zip(h.end).map(|(d, end)| NaiveDateTime::new(if end <= h.start { d + Duration::days(1) } else { d }, end));
    }
    out.doubt = doubt;
    out
}

/// A day with its year, for a cell of a table.
pub fn full_date(text: &str, lang: &str) -> Option<NaiveDate> {
    let text = text.trim();
    if text.len() == 8 && text.bytes().all(|b| b.is_ascii_digit()) {
        return cx::day(&format!("{}-{}-{}", &text[..4], &text[4..6], &text[6..]));
    }
    let folded = plain::fold(text);
    let facts = Scan::all(&folded, lang);
    let year = facts.iter().find_map(|f| if let Fact::Year(y) = f { Some(*y) } else { None });
    facts.iter().find_map(|f| match *f {
        Fact::Date { year: own, month, day } => dated(own.or(year)?, month, day),
        _ => None,
    })
}

/// For each day the text names, every day it can mean.
pub fn days(text: &str, base: Base) -> Vec<Vec<NaiveDate>> {
    let folded = plain::fold(text);
    let facts = Scan::all(&folded, base.lang);
    let shift = facts.iter().copied().find(|f| matches!(f, Fact::Shift(..)));
    let named = |f: &&Fact| matches!(f, Fact::Date { .. } | Fact::Day(_) | Fact::MonthEnd | Fact::Weekday(..) | Fact::Away(Unit::Day | Unit::Week | Unit::Month | Unit::Year, _));
    let read = |f: &Fact| {
        let one: Vec<Fact> = shift.into_iter().chain([*f]).collect();
        [Lean::Past, Lean::Ahead].into_iter().filter_map(|lean| Days { facts: &one, today: base.now.date(), lean }.read().0).collect()
    };
    facts.iter().filter(named).map(read).collect()
}

trait WholeMinute {
    fn with_nanosecond_zero(self) -> Option<NaiveTime>;
}

impl WholeMinute for NaiveTime {
    fn with_nanosecond_zero(self) -> Option<NaiveTime> {
        use chrono::Timelike;
        NaiveTime::from_hms_opt(self.hour(), self.minute(), 0)
    }
}

/// Day 0 is the last one.
fn dated(year: i32, month: u32, day: u32) -> Option<NaiveDate> {
    if day == 0 { NaiveDate::from_ymd_opt(year, month, 1).map(cx::month_end) } else { NaiveDate::from_ymd_opt(year, month, day) }
}

struct Days<'a> {
    facts: &'a [Fact],
    today: NaiveDate,
    lean: Lean,
}

impl Days<'_> {
    fn first<T>(&self, pick: impl Fn(Fact) -> Option<T>) -> Option<T> {
        self.facts.iter().copied().find_map(pick)
    }

    fn shift(&self, unit: Unit) -> Option<i64> {
        self.first(|f| if let Fact::Shift(u, n) = f { (u == unit).then_some(n) } else { None })
    }

    /// The day, and whether the person has to look.
    fn read(&self) -> (Option<NaiveDate>, bool) {
        let weekday = self.first(|f| if let Fact::Weekday(d, near) = f { Some((d, near)) } else { None });
        let written = self.first(|f| if let Fact::Date { year, month, day } = f { Some((year, month, day)) } else { None });
        let end_of = self.facts.contains(&Fact::EndOf);
        let month_only = self.first(|f| if let Fact::Month(m) = f { Some(m) } else { None });
        if let Some((year, month, day)) = written.or(month_only.filter(|_| end_of).map(|m| (None, m, 0))) {
            let found = dated(self.year(year, month, day), month, day);
            let other = found.zip(weekday).is_some_and(|(d, (w, _))| d.weekday().num_days_from_monday() != w);
            return (found, found.is_none() || other);
        }
        if let Some((unit, n)) = self.first(|f| if let Fact::Away(u, n) = f { Some((u, n)) } else { None }) {
            return (self.away(unit, n), false);
        }
        if self.facts.contains(&Fact::Tonight) {
            return (Some(self.today), false);
        }
        let month_end = self.facts.contains(&Fact::MonthEnd) || (end_of && self.shift(Unit::Month).is_some());
        let day = self.first(|f| if let Fact::Day(d) = f { Some(d) } else { None });
        if let Some(day) = day.or(month_end.then_some(0)) {
            let found = self.of_month(day);
            return (found, found.is_none());
        }
        if let Some((day, near)) = weekday {
            return (Some(self.weekday(day, near)), false);
        }
        (None, month_only.is_some() || [Unit::Week, Unit::Month].iter().any(|u| self.shift(*u).is_some()))
    }

    fn year(&self, own: Option<i32>, month: u32, day: u32) -> i32 {
        let this = self.today.year();
        let named = self.first(|f| if let Fact::Year(y) = f { Some(y) } else { None });
        if let Some(year) = own.or(named).or(self.shift(Unit::Year).map(|n| this + n as i32)) {
            return year;
        }
        let day = if day == 0 { 31 } else { day };
        let today = (self.today.month(), self.today.day());
        match self.lean {
            Lean::Past if (month, day) > today => this - 1,
            Lean::Ahead if (month, day) < today => this + 1,
            _ => this,
        }
    }

    fn away(&self, unit: Unit, n: i64) -> Option<NaiveDate> {
        let months = |n: i64| if n < 0 { self.today.checked_sub_months(chrono::Months::new(n.unsigned_abs() as u32)) } else { Some(cx::months_on(self.today, n as u32)) };
        match unit {
            Unit::Day => self.today.checked_add_signed(Duration::days(n)),
            Unit::Week => self.today.checked_add_signed(Duration::days(n * 7)),
            Unit::Month => months(n),
            Unit::Year => months(n * 12),
            _ => None,
        }
    }

    /// Without a named month: the nearest one that fits.
    fn of_month(&self, day: u32) -> Option<NaiveDate> {
        let first = self.today.with_day(1)?;
        let by = self.shift(Unit::Month).unwrap_or(match self.lean {
            Lean::Past if day > self.today.day() || (day == 0 && cx::month_end(self.today) > self.today) => -1,
            Lean::Ahead if day != 0 && day < self.today.day() => 1,
            _ => 0,
        });
        let month = Days { today: first, ..*self }.away(Unit::Month, by)?;
        dated(month.year(), month.month(), day)
    }

    fn weekday(&self, day: u32, near: Near) -> NaiveDate {
        let monday = cx::monday(self.today);
        let this = monday + Duration::days(day.into());
        if let Some(weeks) = self.shift(Unit::Week) {
            return this + Duration::days(7 * weeks);
        }
        let week = Duration::days(7);
        match (near, self.lean) {
            (Near::NextWeek, _) => this + week,
            (Near::Next, _) => if this > self.today { this } else { this + week },
            (Near::Last, _) | (Near::Plain, Lean::Past) => if this < self.today { this } else { this - week },
            (Near::Plain, Lean::Ahead) => if this >= self.today { this } else { this + week },
        }
    }
}

struct Hours {
    start: NaiveTime,
    /// 밤 12시 and 24시 belong to the day after.
    next_day: bool,
    end: Option<NaiveTime>,
}

struct Said {
    hour: u32,
    minute: u32,
    exact: bool,
    part: Option<Part>,
    /// Stands after a word such as 부터 or to.
    ends: bool,
}

impl Said {
    /// Without a word for the part of the day, 1 to 6 are in the afternoon and 7 to 11 in the morning.
    fn hour(&self) -> (u32, bool) {
        match (self.part, self.hour) {
            (_, 24) => (0, true),
            (Some(Part::Am | Part::Dawn), 12) => (0, false),
            (Some(Part::Pm), h) if h < 12 => (h + 12, false),
            (Some(Part::Night), 0 | 12) => (0, true),
            (Some(Part::Night), h) if (4..12).contains(&h) => (h + 12, false),
            (None, h) if !self.exact && (1..=6).contains(&h) => (h + 12, false),
            (_, h) => (h, false),
        }
    }

    fn time(&self, hour: u32) -> Option<NaiveTime> {
        NaiveTime::from_hms_opt(hour, self.minute, 0)
    }
}

impl Hours {
    fn read(facts: &[Fact]) -> Option<Hours> {
        let said = Self::said(facts);
        let first = said.first()?;
        let last = said.get(1).filter(|c| c.ends);
        let (mut hour, next_day) = first.hour();
        if first.part.is_none() && !first.exact && last.is_some_and(|l| l.part == Some(Part::Pm) && first.hour + 12 < l.hour().0) {
            hour = first.hour + 12;
        }
        let start = first.time(hour)?;
        Some(Hours { start, next_day, end: last.and_then(|l| Self::end(l, start)) })
    }

    /// Without a word of its own the end is the first such hour after the start.
    fn end(last: &Said, start: NaiveTime) -> Option<NaiveTime> {
        if last.part.is_some() || last.exact {
            return last.time(last.hour().0);
        }
        let (early, late) = (last.time(last.hour)?, last.time((last.hour + 12) % 24)?);
        Some([early, late].into_iter().filter(|t| *t > start).min().unwrap_or(early.min(late)))
    }

    fn said(facts: &[Fact]) -> Vec<Said> {
        let mut all: Vec<Said> = vec![];
        let mut part = None;
        let mut to = false;
        for (i, fact) in facts.iter().enumerate() {
            let clock_next = matches!(facts.get(i + 1), Some(Fact::Clock { .. }));
            match *fact {
                Fact::Said(p) if i > 0 && matches!(facts[i - 1], Fact::Clock { .. }) && all.last().is_some_and(|c| c.part.is_none()) => all.iter_mut().rev().take(1).for_each(|c| c.part = Some(p)),
                Fact::Said(p) => part = Some(p),
                Fact::Tonight => part = Some(Part::Night),
                Fact::Noon if clock_next => part = Some(Part::Pm),
                Fact::Midnight if clock_next => part = Some(Part::Night),
                Fact::Noon => all.push(Said { hour: 12, minute: 0, exact: true, part: None, ends: std::mem::take(&mut to) }),
                Fact::Midnight => all.push(Said { hour: 24, minute: 0, exact: true, part: None, ends: std::mem::take(&mut to) }),
                Fact::Clock { hour, minute, exact } => all.push(Said { hour, minute, exact, part: part.take(), ends: std::mem::take(&mut to) }),
                Fact::To => to = !all.is_empty(),
                _ => {}
            }
        }
        all
    }
}
