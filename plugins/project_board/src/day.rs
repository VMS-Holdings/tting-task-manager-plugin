//! Days are written `YYYY-MM-DD` everywhere. Only text for people is written in their language.
#[cfg(not(test))]
use chrono::Local;
use chrono::{Datelike, Days, NaiveDate};

pub type Day = NaiveDate;

#[cfg(test)]
thread_local! {
    /// Tests run side by side, each on its own thread. This day unless one sets another.
    pub static TODAY: std::cell::Cell<Day> = const { std::cell::Cell::new(NaiveDate::from_ymd_opt(2026, 12, 29).unwrap()) };
}

/// This computer's date.
pub fn today() -> Day {
    #[cfg(test)]
    return TODAY.get();
    #[cfg(not(test))]
    Local::now().date_naive()
}

/// `YYYY-MM-DD` only, in the years a project is planned for.
pub fn read(s: &str) -> Option<Day> {
    let d = NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()?;
    (s.len() == 10 && (2000..2200).contains(&d.year())).then_some(d)
}

pub fn write(d: Day) -> String {
    d.format("%Y-%m-%d").to_string()
}

pub fn plus(d: Day, days: i64) -> Day {
    let n = Days::new(days.unsigned_abs());
    (if days < 0 { d.checked_sub_days(n) } else { d.checked_add_days(n) }).unwrap_or(d)
}

/// The days of the week nobody works: 0 is Sunday. At most six, so a working day always comes.
#[derive(Debug, Clone, PartialEq)]
pub struct Off(pub Vec<u32>);

impl Off {
    pub fn rests(&self, d: Day) -> bool {
        self.0.contains(&d.weekday().num_days_from_sunday())
    }

    /// `d`, or the first working day after it.
    pub fn work(&self, mut d: Day) -> Day {
        while self.rests(d) {
            d = plus(d, 1);
        }
        d
    }

    /// The first working day after `d`.
    pub fn next(&self, d: Day) -> Day {
        self.work(plus(d, 1))
    }

    /// Working days from `a` to `b`, both included. None when `b` comes first.
    pub fn between(&self, a: Day, b: Day) -> i64 {
        let days = (b - a).num_days();
        (0..=days).filter(|n| !self.rests(plus(a, *n))).count() as i64
    }

    /// How long a task takes: at least 1.
    pub fn span(&self, start: Day, due: Day) -> i64 {
        self.between(start, due).max(1)
    }

    /// The last day of `n` working days that begin on `start`. A person may begin on a day off, which then counts as nothing.
    pub fn end(&self, start: Day, n: i64) -> Day {
        let mut d = self.work(start);
        for _ in 1..n.max(1) {
            d = self.next(d);
        }
        d
    }

    /// `n` working days after the working day `d`, before it when negative.
    pub fn step(&self, d: Day, n: i64) -> Day {
        let mut d = self.work(d);
        for _ in 0..n.abs() {
            d = plus(d, n.signum());
            while self.rests(d) {
                d = plus(d, n.signum());
            }
        }
        d
    }
}
