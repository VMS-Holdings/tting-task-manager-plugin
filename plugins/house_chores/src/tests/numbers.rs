use crate::clean::{base, due_day, floor, hours, need, once_period, pct, share, state, weekly};
use crate::time::{HOUR, moment, month_end, plus, read_day};
use chrono::{NaiveDate, NaiveTime};

fn day(text: &str) -> NaiveDate {
    read_day(text).unwrap()
}

fn when(d: &str, h: u32) -> i64 {
    moment(day(d), NaiveTime::from_hms_opt(h, 0, 0).unwrap())
}

#[test]
fn counts_a_period_in_whole_days() {
    let days = |n, unit| hours(n, unit) / 24;
    assert_eq!([1, 2, 3, 6, 12].map(|n| days(n, "month")), [30, 61, 91, 183, 365]);
    assert_eq!((days(1, "year"), days(2, "week"), days(5, "day")), (365, 14, 5));
    assert_eq!(plus(day("2027-01-31"), days(1, "month")), day("2027-03-02"));
    assert_eq!(plus(day("2028-01-31"), days(1, "month")), day("2028-03-01"));
}

#[test]
fn cleanness_falls_with_time() {
    let at = |gone: f64, days: i64| pct((gone * 24.0) as i64 * HOUR, days * 24 * HOUR);
    assert_eq!([at(1.0, 2), at(1.0, 1), at(1.0, 91), at(3.5, 7)], [60, 20, 99, 60]);
    assert_eq!([at(0.0, 7), at(9.0, 7), at(-1.0, 7), at(100_000.0, 1)], [100, 0, 100, 0]);
}

#[test]
fn a_task_to_do_once_wears_down_to_its_day() {
    let made = when("2026-12-30", 11);
    let at = |now: i64, due: &str| pct(now - made, once_period(made, day(due)));
    assert_eq!((at(made, "2026-12-30"), at(when("2026-12-30", 18), "2026-12-30")), (100, 57));
    assert_eq!(at(when("2027-01-01", 11), "2027-01-03"), 65);
    assert_eq!(at(when("2027-01-20", 11), "2027-01-03"), 0);
    let late = made + 12 * HOUR + HOUR / 2;
    assert_eq!(once_period(late, day("2026-12-30")), HOUR);
}

#[test]
fn the_bar_of_the_form_sets_the_last_time() {
    let now = when("2026-12-30", 11);
    let two = 48 * HOUR;
    assert_eq!(base(now, 0.5, two), when("2026-12-29", 11));
    let of = |s: f64, p: i64| pct(now - base(now, s, p), p);
    assert_eq!([of(0.5, two), of(0.0, two), of(1.0, two)], [60, 20, 100]);
    assert_eq!(crate::time::day_of(base(now, 0.5, 91 * 24 * HOUR)), day("2026-11-14"));
    assert_eq!([state(HOUR, 2 * HOUR), state(9 * HOUR, HOUR), state(-HOUR, HOUR)], [0.5, 0.0, 1.0]);
}

#[test]
fn a_week_needs_so_much_effort() {
    let of = |list: &[(i64, i64, Option<usize>)]| need(list.iter().map(|(h, e, d)| weekly(*h, *e, *d)));
    assert_eq!(of(&[(48, 1, None), (24, 3, None)]), 25);
    assert_eq!(of(&[(24, 2, Some(3))]), 6);
    assert_eq!(of(&[(504, 3, None)]), 1);
    assert_eq!(of(&[]), 0);
    assert_eq!(of(&[(72, 3, None); 3]), 21);
    assert_eq!((floor(3, 2), floor(0, 2), floor(4, 2)), (2, 0, 2));
    assert_eq!((share(9, 13), share(0, 0), share(5, 5)), (69, 0, 100));
}

#[test]
fn a_chosen_weekday_moves_the_due_day() {
    let of = |last: &str, days: i64, chosen: &[usize]| due_day(day(last), days, Some(chosen)).to_string();
    // Late on a Sunday: the next Saturday is a day early.
    assert_eq!(of("2026-12-27", 7, &[5]), "2027-01-02");
    assert_eq!(of("2026-12-20", 7, &[5]), "2026-12-26");
    // Due Wednesday, with Tuesday and Thursday chosen: the earlier one, unless that is the last time itself.
    assert_eq!(of("2026-12-23", 7, &[1, 3]), "2026-12-29");
    assert_eq!(of("2026-12-29", 1, &[1, 3]), "2026-12-31");
    assert_eq!(of("2026-12-30", 1, &[2]), "2027-01-06");
    assert_eq!(due_day(day("2026-12-30"), 1, None).to_string(), "2026-12-31");
}

#[test]
fn days_are_read_strictly() {
    for bad in ["2027-02-29", "2026-2-3", "2026-13-01", "", "+026-01-01", "2026-12-30T"] {
        assert_eq!(read_day(bad), None, "{bad}");
    }
    assert_eq!((month_end(day("2026-12-30")), month_end(day("2028-02-01"))), (day("2026-12-31"), day("2028-02-29")));
}
