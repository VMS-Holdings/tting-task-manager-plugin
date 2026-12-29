//! When a payment comes round again, and what it is worth a month.
use crate::day;
use chrono::{Datelike, Duration, Months, NaiveDate};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Unit {
    Day,
    Week,
    Month,
    Year,
}

impl Unit {
    pub const NAMES: [&str; 4] = ["day", "week", "month", "year"];

    pub fn read(s: &str) -> Option<Unit> {
        [Unit::Day, Unit::Week, Unit::Month, Unit::Year].into_iter().find(|u| u.name() == s)
    }

    pub fn name(self) -> &'static str {
        Unit::NAMES[self as usize]
    }

    /// Kept to a day of the month.
    pub fn by_month(self) -> bool {
        matches!(self, Unit::Month | Unit::Year)
    }
}

/// `every` 1 to 99.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Cycle {
    pub every: i64,
    pub unit: Unit,
}

/// The days a payment falls on, counted from `anchor` each time. `day` is the day of the month it was made for: a payment of
/// the 31st falls on the last day of a shorter month and goes back to the 31st after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Days {
    pub anchor: NaiveDate,
    pub day: u32,
    pub cycle: Cycle,
}

impl Days {
    /// `n` may be below zero: the payments before the anchor.
    pub fn nth(&self, n: i64) -> Option<NaiveDate> {
        let by = n * self.cycle.every;
        let months = match self.cycle.unit {
            Unit::Day => return self.anchor.checked_add_signed(Duration::days(by)),
            Unit::Week => return self.anchor.checked_add_signed(Duration::days(by * 7)),
            Unit::Month => by,
            Unit::Year => by * 12,
        };
        let first = self.anchor.with_day(1)?;
        let step = Months::new(u32::try_from(months.abs()).ok()?);
        let first = if months < 0 { first.checked_sub_months(step) } else { first.checked_add_months(step) }?;
        first.with_day(self.day.clamp(1, day::last_of(first).day()))
    }

    /// Near `n` of the last payment before `d`, never past it.
    fn below(&self, d: NaiveDate) -> i64 {
        let days = (d - self.anchor).num_days();
        let long = self.cycle.every
            * match self.cycle.unit {
                Unit::Day => 1,
                Unit::Week => 7,
                Unit::Month => 31,
                Unit::Year => 366,
            };
        if days > 0 { days / long - 1 } else { days / (long * 28 / 31).max(1) - 2 }
    }

    /// The first payment on or after `from`, the anchor being the first of all.
    pub fn next(&self, from: NaiveDate) -> Option<NaiveDate> {
        (self.below(from).max(0)..).map_while(|n| self.nth(n)).find(|d| *d >= from)
    }

    /// The payments from `from` to `to`, both included. `back` also counts the ones before the anchor.
    pub fn between(&self, from: NaiveDate, to: NaiveDate, back: bool) -> Vec<NaiveDate> {
        let start = if back { self.below(from) } else { self.below(from).max(0) };
        (start..).map_while(|n| self.nth(n)).take_while(|d| *d <= to).filter(|d| *d >= from).collect()
    }
}

/// What `amount` every `cycle` is worth a month, before rounding.
pub fn a_month(amount: f64, cycle: Cycle) -> f64 {
    let n = cycle.every as f64;
    match cycle.unit {
        Unit::Day => amount * 30.0 / n,
        Unit::Week => amount * 52.0 / 12.0 / n,
        Unit::Month => amount / n,
        Unit::Year => amount / 12.0 / n,
    }
}

/// Half goes up. The small addition undoes what a sum of thirds loses.
pub fn round(v: f64) -> i64 {
    (v + 0.5 + 1e-6).floor() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn days(anchor: &str, day: u32, every: i64, unit: Unit) -> Days {
        Days { anchor: day::read(anchor).unwrap(), day, cycle: Cycle { every, unit } }
    }

    fn first(d: &Days, n: i64) -> Vec<String> {
        (0..n).map(|n| day::write(d.nth(n).unwrap())).collect()
    }

    #[test]
    fn goes_back_to_its_day_after_a_short_month() {
        assert_eq!(first(&days("2027-01-31", 31, 1, Unit::Month), 4), ["2027-01-31", "2027-02-28", "2027-03-31", "2027-04-30"]);
        assert_eq!(first(&days("2027-02-28", 31, 1, Unit::Month), 2), ["2027-02-28", "2027-03-31"]);
        assert_eq!(first(&days("2028-02-29", 29, 1, Unit::Year), 5)[1..], ["2029-02-28", "2030-02-28", "2031-02-28", "2032-02-29"]);
    }

    #[test]
    fn finds_the_next_and_the_ones_between() {
        let at = |s: &str| day::read(s).unwrap();
        let monthly = days("2026-12-04", 4, 1, Unit::Month);
        assert_eq!(monthly.next(at("2026-12-29")), Some(at("2027-01-04")));
        assert_eq!(monthly.next(at("2027-01-04")), Some(at("2027-01-04")));
        assert_eq!(monthly.next(at("2020-01-01")), Some(at("2026-12-04")));
        for (unit, every) in [(Unit::Day, 1), (Unit::Day, 99), (Unit::Week, 2), (Unit::Month, 1), (Unit::Month, 5), (Unit::Year, 1), (Unit::Year, 3)] {
            let d = days("2027-01-31", 31, every, unit);
            let all: Vec<NaiveDate> = (-2500..2500).filter_map(|n| d.nth(n)).filter(|x| *x >= at("2024-02-10") && *x <= at("2029-03-31")).collect();
            assert_eq!(d.between(at("2024-02-10"), at("2029-03-31"), true), all, "{unit:?} {every}");
            assert_eq!(d.next(at("2028-07-05")), (0..2500).filter_map(|n| d.nth(n)).find(|x| *x >= at("2028-07-05")), "{unit:?} {every}");
        }
        assert!(monthly.between(at("2026-01-01"), at("2026-11-30"), false).is_empty());
        assert_eq!(monthly.between(at("2026-10-01"), at("2026-11-30"), true).len(), 2);
    }

    #[test]
    fn makes_a_month_of_every_cycle() {
        let month = |amount: f64, every, unit| round(a_month(amount, Cycle { every, unit }));
        assert_eq!(month(100.0, 1, Unit::Day), 3000);
        assert_eq!(month(1200.0, 1, Unit::Week), 5200);
        assert_eq!(month(1200.0, 2, Unit::Week), 2600);
        assert_eq!(month(3000.0, 3, Unit::Month), 1000);
        assert_eq!(month(63000.0, 1, Unit::Year), 5250);
        assert_eq!(month(2500.0, 1, Unit::Week), 10833);
        assert_eq!(round(a_month(2500.0, Cycle { every: 1, unit: Unit::Week }) * 12.0), 130000);
    }
}
