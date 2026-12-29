//! What the records of one habit come to: the days it was planned, the four values of a week, how much was kept and how long it
//! lasted. Knows nothing of the database.
use crate::day::{Ctx, shift, weekday};
use crate::model::{Freq, Mark};
use chrono::NaiveDate;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub struct Rec {
    pub amount: i64,
    /// The goal of the day it was written.
    pub goal: i64,
    pub mark: Mark,
    pub note: String,
    pub ver: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Done,
    Partial,
    Missed,
    Skipped,
    Empty,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Done => "done",
            State::Partial => "partial",
            State::Missed => "missed",
            State::Skipped => "skipped",
            State::Empty => "empty",
        }
    }
}

impl Rec {
    pub fn state(&self) -> State {
        match self.mark {
            Mark::Missed => State::Missed,
            Mark::Skipped => State::Skipped,
            Mark::None if self.amount >= self.goal => State::Done,
            Mark::None if self.amount > 0 => State::Partial,
            Mark::None => State::Empty,
        }
    }
}

/// All of one habit that counting needs.
#[derive(Debug, Clone)]
pub struct Life {
    pub start: NaiveDate,
    /// From which day each frequency holds, in order. The first has none: from the beginning. An interval has its base here.
    pub freqs: Vec<(Option<NaiveDate>, Freq)>,
    /// Archived from the first day to the last.
    pub pauses: Vec<(NaiveDate, Option<NaiveDate>)>,
    pub records: BTreeMap<NaiveDate, Rec>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Week {
    /// The share: what the week asks for.
    pub t: i64,
    pub d: i64,
    pub l: i64,
    /// Days really done, with those above the share.
    pub days: i64,
    pub current: bool,
}

impl Week {
    pub fn left(&self) -> i64 {
        self.t - self.d - self.l
    }

    pub fn rate(&self) -> Option<i64> {
        rate(self.d, self.d + self.l)
    }

    pub fn json(&self) -> Value {
        json!({ "t": self.t, "d": self.d, "l": self.l, "left": self.left(), "rate": self.rate(), "days": self.days, "current": self.current })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Streak {
    pub now: i64,
    pub best: i64,
    pub per_week: bool,
}

impl Streak {
    pub fn per(&self) -> &'static str {
        if self.per_week { "week" } else { "day" }
    }

    pub fn json(&self) -> Value {
        json!({ "now": self.now, "best": self.best, "per": self.per() })
    }

    /// It grew and is now the longest there was.
    pub fn new_best(&self, before: &Streak) -> bool {
        self.now > before.now && self.now >= self.best && self.now >= 2
    }
}

/// Where a habit stands on a day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Todo,
    /// The share of the week is done, on other days.
    Full,
    Resting,
}

/// Percent, halves up. 100 and 0 only when it is all and nothing.
pub fn rate(done: i64, of: i64) -> Option<i64> {
    if of <= 0 {
        return None;
    }
    Some(match (200 * done + of) / (2 * of) {
        100.. if done < of => 99,
        0 if done > 0 => 1,
        n => n,
    })
}

pub fn sum(weeks: impl IntoIterator<Item = Week>) -> Week {
    weeks.into_iter().fold(Week::default(), |a, w| Week { t: a.t + w.t, d: a.d + w.d, l: a.l + w.l, days: a.days + w.days, current: w.current || a.current })
}

impl Life {
    /// Days to come count as empty, whatever is written there.
    pub fn state(&self, ctx: &Ctx, day: NaiveDate) -> State {
        self.records.get(&day).filter(|_| day <= ctx.today()).map_or(State::Empty, Rec::state)
    }

    pub fn past(&self, ctx: &Ctx) -> impl DoubleEndedIterator<Item = (NaiveDate, &Rec)> {
        self.records.range(..=ctx.today()).map(|(d, r)| (*d, r))
    }

    /// The first day there is anything to show.
    pub fn begin(&self) -> NaiveDate {
        self.records.keys().next().map_or(self.start, |d| self.start.min(*d))
    }

    /// The frequency of the week that begins at `first`: the latest one that started by its last day.
    pub fn freq(&self, first: NaiveDate) -> &Freq {
        let last = shift(first, 6);
        self.freqs.iter().rev().find(|(since, _)| since.is_none_or(|d| d <= last)).map_or(&crate::model::DAILY, |x| &x.1)
    }

    fn countable(&self, ctx: &Ctx, day: NaiveDate, start: NaiveDate) -> bool {
        let paused = self.pauses.iter().any(|(from, to)| *from <= day && to.is_none_or(|to| day <= to));
        day >= start && !paused && self.state(ctx, day) != State::Skipped
    }

    /// Planned for the day. With a number of times a week, every day that can count.
    pub fn planned(&self, ctx: &Ctx, day: NaiveDate) -> bool {
        self.planned_from(ctx, day, self.start)
    }

    fn planned_from(&self, ctx: &Ctx, day: NaiveDate, start: NaiveDate) -> bool {
        self.countable(ctx, day, start)
            && match self.freq(ctx.week_of(day)) {
                Freq::Days(bits) => bits >> weekday(day) & 1 == 1,
                Freq::Weekly(_) => true,
                Freq::Interval { n, base } => (day - base.unwrap_or(self.start)).num_days().rem_euclid(*n) == 0,
            }
    }

    /// The week that `day` is in.
    pub fn week(&self, ctx: &Ctx, day: NaiveDate) -> Week {
        self.week_from(ctx, day, self.start)
    }

    fn week_from(&self, ctx: &Ctx, day: NaiveDate, start: NaiveDate) -> Week {
        let first = ctx.week_of(day);
        let today = ctx.today();
        let all = || (0..7).map(|n| shift(first, n));
        let planned = all().filter(|d| self.planned_from(ctx, *d, start)).count() as i64;
        let t = match self.freq(first) {
            Freq::Weekly(n) => planned.min(*n),
            _ => planned,
        };
        let days = all().filter(|d| self.state(ctx, *d) == State::Done).count() as i64;
        let d = days.min(t);
        let chances = all().filter(|d| *d >= today && self.planned_from(ctx, *d, start) && !matches!(self.state(ctx, *d), State::Done | State::Missed)).count() as i64;
        Week { t, d, l: (t - d - chances).max(0), days, current: first == ctx.week_of(today) }
    }

    /// The four weeks before this one.
    pub fn four(&self, ctx: &Ctx) -> Week {
        let this = ctx.week_of(ctx.today());
        sum((1..=4).map(|n| self.week(ctx, shift(this, -7 * n))))
    }

    pub fn total(&self, ctx: &Ctx) -> i64 {
        self.past(ctx).filter(|(_, r)| r.state() == State::Done).count() as i64
    }

    /// Days written before the start are held to the frequency too, from the first of them.
    pub fn streak(&self, ctx: &Ctx) -> Streak {
        let today = ctx.today();
        let this = ctx.week_of(today);
        let per_week = self.freq(this).per_week();
        let begin = self.begin();
        // A count of days and a count of weeks do not add up, so it starts anew in the week the unit changed.
        let mut first = this;
        while first > begin && self.freq(shift(first, -7)).per_week() == per_week {
            first = shift(first, -7);
        }
        let (mut now, mut best) = (0, 0);
        if per_week {
            while first <= this {
                // The week of the start asks no more here than what is shown for it.
                let w = self.week_from(ctx, first, if shift(first, 6) < self.start { begin } else { self.start });
                if w.t > 0 && w.days >= w.t {
                    now += 1;
                } else if w.t > 0 && !w.current {
                    now = 0;
                }
                best = best.max(now);
                first = shift(first, 7);
            }
        } else {
            let mut day = first.max(begin);
            while day <= today {
                if self.state(ctx, day) == State::Done {
                    now += 1;
                } else if day < today && self.planned_from(ctx, day, begin) {
                    now = 0;
                }
                best = best.max(now);
                day = shift(day, 1);
            }
        }
        Streak { now, best, per_week }
    }

    pub fn place(&self, ctx: &Ctx, day: NaiveDate) -> Place {
        if !self.planned(ctx, day) {
            return Place::Resting;
        }
        let w = self.week(ctx, day);
        let full = self.freq(ctx.week_of(day)).per_week() && w.d >= w.t && self.state(ctx, day) != State::Done;
        if full { Place::Full } else { Place::Todo }
    }

    /// Still to do today, so a reminder makes sense.
    pub fn waiting(&self, ctx: &Ctx) -> bool {
        let today = ctx.today();
        self.place(ctx, today) == Place::Todo && matches!(self.state(ctx, today), State::Empty | State::Partial)
    }
}
