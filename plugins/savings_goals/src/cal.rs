//! Months, the unit of every due date.
use chrono::{Datelike, NaiveDate};

/// Months since year 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Month(pub i32);

impl Month {
    pub fn new(year: i32, month: u32) -> Option<Self> {
        ((1..=9999).contains(&year) && (1..=12).contains(&month)).then(|| Month(year * 12 + month as i32 - 1))
    }

    pub fn of(d: NaiveDate) -> Self {
        Month(d.year() * 12 + d.month0() as i32)
    }

    /// `YYYY-MM` only.
    pub fn read(s: &str) -> Option<Self> {
        let (y, m) = s.split_once('-')?;
        let number = |x: &str, len: usize| (x.len() == len && x.bytes().all(|b| b.is_ascii_digit())).then(|| x.parse::<u32>().ok()).flatten();
        Month::new(number(y, 4)? as i32, number(m, 2)?)
    }

    pub fn year(self) -> i32 {
        self.0.div_euclid(12)
    }

    /// 1 to 12.
    pub fn number(self) -> u32 {
        self.0.rem_euclid(12) as u32 + 1
    }

    pub fn plus(self, months: i64) -> Self {
        Month((i64::from(self.0) + months).clamp(12, 9999 * 12 + 11) as i32)
    }

    /// How many months later than `other`.
    pub fn since(self, other: Month) -> i64 {
        i64::from(self.0 - other.0)
    }

    pub fn first_day(self) -> Option<NaiveDate> {
        NaiveDate::from_ymd_opt(self.year(), self.number(), 1)
    }
}

impl std::fmt::Display for Month {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:04}-{:02}", self.year(), self.number())
    }
}
