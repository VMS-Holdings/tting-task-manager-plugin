use crate::calc::{self, Ex, Issue, Kind, Rule, Spans, check, exceptions, least_rest, rest_left, work_left};
use crate::find_app_env;
use crate::time;

type Hours = &'static [(f32, f32)];

pub fn rule(rest: bool, cont: Option<i32>, day: i32, week: Option<i32>, split: Option<i32>) -> Rule {
    Rule { id: 1, key: None, name: String::new(), about: String::new(), rest, cont, day: Some(day), week, split, opa: false, opa_day: 60, opa_three: 144, ex_day: false, ex_week: false, rev: 1 }
}
fn stcw() -> Rule {
    rule(true, Some(24), 40, Some(308), Some(40))
}
fn mlc_work() -> Rule {
    rule(false, Some(24), 56, Some(288), Some(40))
}
fn usc() -> Rule {
    rule(false, None, 48, None, None)
}

fn spans(h: Hours) -> Spans {
    h.iter().map(|(a, b)| ((a * 4.0) as i32, (b * 4.0) as i32)).collect()
}
/// `days` after a week of rest.
fn cells(days: &[Hours]) -> Vec<bool> {
    let mut out = vec![false; 7 * 96];
    for d in days {
        let mut day = vec![false; 96];
        calc::paint(&mut day, &spans(d));
        out.extend(day);
    }
    out
}
/// What is wrong with the last day.
fn last(days: &[Hours], r: &Rule) -> Vec<(Kind, String)> {
    let c = cells(days);
    let said = |i: &Issue| (i.kind, format!("{}-{}", time::clock(i.from), time::clock(i.to)));
    check(&c[c.len() - 768..], r, None).issues.iter().map(said).collect()
}
fn each(n: usize, h: Hours) -> Vec<Hours> {
    vec![h; n]
}
fn then(n: usize, h: Hours, more: &[Hours]) -> Vec<Hours> {
    [each(n, h), more.to_vec()].concat()
}
fn want(list: &[(Kind, &str)]) -> Vec<(Kind, String)> {
    list.iter().map(|(k, s)| (*k, s.to_string())).collect()
}

#[test]
fn finds_what_breaks_the_rest_limits() {
    let s = stcw();
    assert_eq!(last(&then(7, &[(8.0, 17.0)], &[&[(8.0, 24.0)]]), &s), want(&[(Kind::Rest24, "22:00-24:00")]));
    assert_eq!(last(&each(8, &[(8.0, 17.0)]), &s), []);
    assert_eq!(last(&[&[]], &s), []);
    assert_eq!(last(&[&[(12.0, 24.0)], &[(0.0, 6.0)]], &s), want(&[(Kind::Rest24, "02:00-06:00")]));
    let pieces = then(7, &[(8.0, 17.0)], &[&[(6.0, 12.0), (13.0, 19.0), (20.0, 23.0)]]);
    assert_eq!(last(&pieces, &s), want(&[(Kind::Rest24, "22:00-23:00"), (Kind::Split, "21:00-22:00")]));
    assert_eq!(last(&each(8, &[(6.0, 12.0), (13.0, 20.25)]), &s), want(&[(Kind::Rest7, "06:00-12:00"), (Kind::Rest7, "13:00-20:15")]));
    assert_eq!(last(&each(8, &[(6.0, 12.0), (13.0, 20.0)]), &s), []);
    assert_eq!(last(&[&[(0.0, 24.0)]], &s), want(&[(Kind::Cont, "18:00-24:00"), (Kind::Rest24, "14:00-24:00")]));
}

#[test]
fn finds_what_breaks_the_work_limits() {
    assert_eq!(last(&each(8, &[(6.0, 12.0), (13.0, 20.0)]), &mlc_work()), want(&[(Kind::Work7, "06:00-12:00"), (Kind::Work7, "13:00-20:00")]));
    assert_eq!(last(&each(8, &[(5.0, 19.0)]), &mlc_work()), want(&[(Kind::Work7, "05:00-19:00")]));
    assert_eq!(last(&each(8, &[(5.0, 19.0)]), &usc()), want(&[(Kind::Work24, "05:00-19:00")]));
    assert_eq!(last(&each(8, &[(5.0, 17.0)]), &usc()), []);
    let opa = Rule { opa: true, week: None, ..stcw() };
    assert_eq!(last(&each(8, &[(5.0, 19.0)]), &opa), want(&[(Kind::Opa72, "05:00-19:00")]));
}

#[test]
fn says_the_worst_and_what_came_from_the_day_before() {
    let c = cells(&[&[(12.0, 24.0)], &[(0.0, 6.0)]]);
    let out = check(&c[c.len() - 768..], &stcw(), None);
    assert_eq!((out.issues[0].worst, out.issues[0].limit, out.issues[0].carried), (24, 40, true));
    let c = cells(&then(7, &[(8.0, 17.0)], &[&[(6.0, 12.0), (13.0, 19.0), (20.0, 23.0)]]));
    let out = check(&c[c.len() - 768..], &stcw(), None);
    assert!(!out.issues[0].carried);
    assert_eq!(out.red, [(84, 92)]);
}

#[test]
fn allows_two_days_of_split_rest_in_a_week() {
    let r = Rule { ex_day: true, ..stcw() };
    let day: Hours = &[(0.0, 4.0), (7.0, 11.0), (14.0, 18.0)];
    let c: Vec<bool> = cells(&each(11, day))[672..].to_vec();
    let ex = exceptions(&c, 0, |_| &r);
    let of = |d: usize| -> Vec<(Ex, i32, i32)> {
        let mut out = vec![];
        for state in [Ex::Allowed, Ex::Used] {
            out.extend(calc::runs(96, |i| ex[d - 1][i].0 == state).into_iter().map(|(a, b)| (state, a / 4, b / 4)));
        }
        out
    };
    assert_eq!(of(1), [(Ex::Allowed, 17, 18)]);
    assert_eq!(of(2), [(Ex::Allowed, 0, 4), (Ex::Allowed, 7, 11), (Ex::Allowed, 14, 18)]);
    assert_eq!(of(3), [(Ex::Allowed, 0, 4), (Ex::Allowed, 7, 11), (Ex::Used, 14, 18)]);
    for d in 4..=8 {
        assert!(of(d).iter().all(|x| x.0 == Ex::Used), "day {d}");
    }
    assert_eq!(of(9), [(Ex::Allowed, 14, 18), (Ex::Used, 0, 4), (Ex::Used, 7, 11)]);
}

#[test]
fn allows_two_weeks_of_less_rest_and_then_four_without() {
    let r = Rule { ex_week: true, ..stcw() };
    let first = time::parse("2026-11-01").unwrap();
    let c: Vec<bool> = cells(&each(63, &[(5.0, 19.0)]))[672..].to_vec();
    let ex = exceptions(&c, first, |_| &r);
    let of = |s: &str| ex[(time::parse(s).unwrap() - first) as usize][18 * 4].1;
    assert_eq!(of("2026-11-06"), Ex::No);
    for (day, state) in [("2026-11-07", Ex::Allowed), ("2026-11-14", Ex::Allowed), ("2026-11-15", Ex::Used), ("2026-12-12", Ex::Used), ("2026-12-13", Ex::Allowed), ("2026-12-26", Ex::Allowed), ("2026-12-27", Ex::Used), ("2027-01-01", Ex::Used)] {
        assert_eq!(of(day), state, "{day}");
    }
}

/// The time `n` cells after `at`.
fn after(at: i32, n: Option<i32>) -> String {
    let c = at + n.unwrap();
    format!("{}+{}", time::clock(c % 96), c / 96)
}
/// Cells up to `at` of the last day.
fn upto(days: &[Hours], at: i32) -> Vec<bool> {
    let c = cells(days);
    c[..c.len() - 96 + at as usize].to_vec()
}

#[test]
fn says_until_when_a_person_may_work_or_must_rest() {
    let s = stcw();
    assert_eq!(after(66, work_left(&upto(&each(8, &[(4.0, 11.0)]), 66), &s)), "22:00+0");
    assert_eq!(after(67, work_left(&upto(&each(8, &[(4.0, 12.0)]), 67), &usc())), "20:45+0");
    assert_eq!(after(0, work_left(&upto(&each(8, &[]), 0), &s)), "14:00+0");
    assert_eq!(after(96, work_left(&cells(&each(8, &[(8.0, 12.0), (13.0, 17.0)])), &s)), "05:00+1");
    assert_eq!(after(24, rest_left(&upto(&[&[(12.0, 24.0)], &[(0.0, 6.0)]], 24), &s)), "16:00+0");
    assert_eq!(after(76, rest_left(&upto(&each(8, &[(5.0, 19.0)]), 76), &s)), "12:00+1");
    let hardest = rule(true, Some(95), 95, Some(671), Some(95));
    assert_eq!(rest_left(&upto(&each(8, &[(8.0, 17.0)]), 72), &hardest), Some(667));
}

#[test]
fn finds_the_least_rest_of_any_day_and_week() {
    let of = |days: &[Hours]| {
        let c = cells(days);
        let (d, w) = least_rest(&c[c.len() - 768..]);
        (d as f32 / 4.0, w as f32 / 4.0)
    };
    assert_eq!(of(&each(8, &[(8.0, 17.0)])), (15.0, 105.0));
    assert_eq!(of(&then(7, &[(8.0, 17.0)], &[&[(8.0, 24.0)]])), (8.0, 98.0));
    assert_eq!(of(&[&[(12.0, 24.0)], &[(0.0, 6.0)]]), (6.0, 150.0));
    assert_eq!(of(&[&[]]), (24.0, 168.0));
}

#[test]
fn counts_days_and_months() {
    let far = |s: &str| time::text(time::far(time::parse(s).unwrap()));
    assert_eq!([far("2026-12-30"), far("2027-01-31"), far("2028-01-31"), far("2026-01-28")], ["2027-01-30", "2027-02-28", "2028-02-29", "2026-02-28"]);
    assert_eq!(time::weekday(time::parse("2026-12-28").unwrap()), 0);
    assert_eq!([time::parse("2026-02-29"), time::parse("26-1-1"), time::parse("2026-1-01"), time::parse("가나다라마바사아자차")], [None; 4]);
    time::fix("2026-12-30", 16 * 60 + 28);
    let now = time::now();
    assert_eq!((time::text(now.day).as_str(), now.cell, now.next()), ("2026-12-30", 65, 66));
}

#[test]
fn keeps_spans_apart_and_in_order() {
    assert_eq!(calc::join(&[(40, 48), (32, 40), (60, 60), (44, 50)]), [(32, 50)]);
    assert_eq!(calc::cut(&[(0, 96)], &[(10, 20), (90, 100)]), [(0, 10), (20, 90)]);
    assert_eq!(calc::common(&[(0, 16), (48, 64)], &[(8, 50)]), [(8, 16), (48, 50)]);
}

#[test]
fn reads_the_variables_of_either_app() {
    for prefix in ["TTING_TASK_MANAGER_", "TTING_OS_"] {
        let read = |key: &str| (key == format!("{prefix}PLUGIN_DB")).then(|| prefix.into());
        assert_eq!(find_app_env("PLUGIN_DB", read).as_deref(), Some(prefix));
    }
    let empty_first = |key: &str| Some(if key.starts_with("TTING_OS_") { "os" } else { "" }.to_string());
    assert_eq!(find_app_env("PLUGIN_DB", empty_first).as_deref(), Some("os"));
    assert_eq!(find_app_env("PLUGIN_DB", |_| None), None);
}
