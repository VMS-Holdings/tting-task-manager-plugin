use crate::calc::{Life, Rec, State, Streak, Week, rate};
use crate::day::{self, Ctx};
use crate::model::{DAILY, Freq, Mark};
use crate::text::{Texts, fill, number};
use chrono::{NaiveDate, NaiveTime};
use std::collections::BTreeMap;

fn d(text: &str) -> NaiveDate {
    day::read(text).unwrap()
}

fn at(today: &str) -> Ctx {
    Ctx { now: d(today).and_time(NaiveTime::default()), lang: "en".into(), texts: Texts::default(), sunday_first: false }
}

/// A habit done on `days` of a month.
fn life(freq: Freq, start: &str, month: &str, days: &[u32]) -> Life {
    let done = Rec { amount: 100, goal: 100, mark: Mark::None, note: String::new(), ver: 1 };
    let records: BTreeMap<_, _> = days.iter().map(|n| (d(&format!("{month}-{n:02}")), done.clone())).collect();
    Life { start: d(start), freqs: vec![(None, freq)], pauses: vec![], records }
}

fn mark(life: &mut Life, on: &str, mark: Mark) {
    life.records.insert(d(on), Rec { amount: 0, goal: 100, mark, note: String::new(), ver: 1 });
}

fn week(life: &Life, ctx: &Ctx) -> (i64, i64, i64, i64, Option<i64>) {
    let w: Week = life.week(ctx, ctx.today());
    (w.t, w.d, w.l, w.left(), w.rate())
}

fn streak(life: &Life, ctx: &Ctx) -> (i64, i64) {
    let Streak { now, best, .. } = life.streak(ctx);
    (now, best)
}

/// Goal 5 times. Done on 23, 24, 25 and 27, 6 times on 28, 3 times on 26, once on 29.
fn exercise(freq: Freq) -> Life {
    let mut x = life(freq, "2026-12-01", "2026-12", &[23, 24, 25, 26, 27, 28, 29]);
    for (on, r) in &mut x.records {
        r.goal = 500;
        r.amount = match day::write(*on).as_str() {
            "2026-12-26" => 300,
            "2026-12-28" => 600,
            "2026-12-29" => 100,
            _ => 500,
        };
    }
    x
}

#[test]
fn rounds_rates_without_claiming_all_or_nothing() {
    for (done, of, want) in [(5, 7, 71), (2, 3, 67), (7, 10, 70), (19, 28, 68), (299, 300, 99), (1, 300, 1), (0, 5, 0), (5, 5, 100), (1, 8, 13)] {
        assert_eq!(rate(done, of), Some(want), "{done}/{of}");
    }
    assert_eq!(rate(0, 0), None);
}

#[test]
fn counts_days_in_a_row() {
    let ctx = at("2026-12-29");
    let daily = exercise(DAILY);
    assert_eq!(daily.total(&ctx), 5);
    assert_eq!(daily.past(&ctx).map(|(_, r)| r.amount).sum::<i64>(), 3000);
    assert_eq!(daily.state(&ctx, d("2026-12-26")), State::Partial);
    assert_eq!(streak(&daily, &ctx).0, 2);
    assert_eq!(streak(&exercise(Freq::Days(0b101_1111)), &ctx).0, 5);
    assert_eq!(streak(&exercise(Freq::Interval { n: 2, base: None }), &ctx).0, 5);
    let mut missed = daily;
    mark(&mut missed, "2026-12-29", Mark::Missed);
    assert_eq!(streak(&missed, &ctx).0, 2);
    assert_eq!(streak(&missed, &at("2026-12-30")).0, 0);
    assert_eq!(streak(&life(DAILY, "2026-12-29", "2026-12", &[]), &ctx), (0, 0));
    let april = life(DAILY, "2026-04-03", "2026-04", &[3, 4, 5, 6, 8, 9, 10, 12, 13, 14, 15, 18, 19, 21, 22]);
    assert_eq!((april.total(&at("2026-04-23")), streak(&april, &at("2026-04-23"))), (15, (2, 4)));
}

#[test]
fn days_off_do_not_break_a_streak() {
    let ctx = at("2026-12-29");
    let mut x = life(DAILY, "2026-12-20", "2026-12", &[24, 25, 28]);
    assert_eq!(streak(&x, &ctx), (1, 2));
    mark(&mut x, "2026-12-26", Mark::Skipped);
    x.pauses.push((d("2026-12-27"), Some(d("2026-12-27"))));
    assert_eq!(streak(&x, &ctx), (3, 3));
}

#[test]
fn counts_weeks_in_a_row() {
    let days = [1, 2, 3, 6, 8, 10, 14, 16, 20, 22, 24, 26, 27, 29];
    let x = life(Freq::Weekly(3), "2026-12-01", "2026-12", &days);
    let sunday = |today: &str| Ctx { sunday_first: true, ..at(today) };
    assert_eq!(streak(&x, &sunday("2026-12-29")), (1, 2));
    assert_eq!(streak(&x, &sunday("2026-12-10")).0, 2);
    assert!(x.streak(&sunday("2026-12-29")).per_week);
}

#[test]
fn values_of_a_week() {
    // Thursday 2026-12-24, done on Monday and Tuesday.
    assert_eq!(week(&life(DAILY, "2026-12-01", "2026-12", &[21, 22]), &at("2026-12-24")), (7, 2, 1, 4, Some(67)));
    assert_eq!(week(&life(DAILY, "2026-12-01", "2026-12", &[]), &at("2026-12-21")), (7, 0, 0, 7, None));
    let monday = life(Freq::Weekly(3), "2026-12-01", "2026-12", &[21]);
    assert_eq!(week(&monday, &at("2026-12-25")).4, Some(100));
    assert_eq!(week(&monday, &at("2026-12-26")).4, Some(100));
    assert_eq!(week(&monday, &at("2026-12-27")), (3, 1, 1, 1, Some(50)));
    assert_eq!(week(&life(Freq::Weekly(3), "2026-12-26", "2026-12", &[]), &at("2026-12-26")).0, 2);
}

#[test]
fn values_of_a_past_week() {
    let ctx = at("2026-12-29");
    let past = |x: &Life| {
        let w = x.week(&ctx, d("2026-12-23"));
        (w.d, w.t, w.days, w.rate())
    };
    assert_eq!(past(&life(DAILY, "2026-12-01", "2026-12", &[21, 22, 23, 24, 25])), (5, 7, 5, Some(71)));
    assert_eq!(past(&life(Freq::Weekly(3), "2026-12-01", "2026-12", &[21, 22])), (2, 3, 2, Some(67)));
    assert_eq!(past(&life(Freq::Weekly(3), "2026-12-01", "2026-12", &[21, 22, 23, 24])), (3, 3, 4, Some(100)));
    assert_eq!(past(&life(Freq::Days(0b001_0101), "2026-12-01", "2026-12", &[21, 22, 25])), (3, 3, 3, Some(100)));
    let mut off = life(DAILY, "2026-12-01", "2026-12", &[21, 22, 23, 24, 25]);
    mark(&mut off, "2026-12-26", Mark::Skipped);
    mark(&mut off, "2026-12-27", Mark::Skipped);
    assert_eq!(past(&off), (5, 5, 5, Some(100)));
    off.pauses.push((d("2026-12-20"), None));
    assert_eq!(past(&off).3, None);
}

#[test]
fn an_interval_counts_calendar_days() {
    let x = life(Freq::Interval { n: 30, base: Some(d("2027-12-31")) }, "2027-12-01", "2027-12", &[]);
    let ctx = at("2028-05-01");
    let planned: Vec<String> = (0..122).map(|n| day::shift(d("2028-01-01"), n)).filter(|x_day| x.planned(&ctx, *x_day)).map(day::write).collect();
    assert_eq!(planned, ["2028-01-30", "2028-02-29", "2028-03-30", "2028-04-29"]);
    assert!(x.planned(&ctx, d("2027-12-01")));
}

#[test]
fn days_before_the_start_are_held_to_the_frequency() {
    let ctx = at("2026-12-29");
    let made_today = |freq, days: &[u32]| life(freq, "2026-12-29", "2026-12", days);
    assert_eq!(streak(&made_today(DAILY, &[14, 16, 21, 24]), &ctx), (0, 1));
    assert_eq!(streak(&made_today(DAILY, &[28]), &ctx), (1, 1));
    assert_eq!(streak(&made_today(DAILY, &[14, 15, 27, 28, 29]), &ctx), (3, 3));
    let second_day = |days| streak(&made_today(Freq::Interval { n: 2, base: None }, days), &ctx);
    assert_eq!((second_day(&[21, 23, 27]), second_day(&[21, 25, 27])), ((1, 2), (2, 2)));
    let twice = made_today(Freq::Weekly(2), &[14, 16, 21, 24]);
    assert_eq!(streak(&twice, &ctx), (2, 2));
    assert_eq!(streak(&made_today(Freq::Weekly(2), &[7, 9, 14, 21, 24]), &ctx), (1, 1));
    assert_eq!((twice.four(&ctx).t, twice.week(&ctx, d("2026-12-21")).rate()), (0, None));
}

#[test]
fn days_to_come_are_left_out() {
    let x = life(DAILY, "2026-12-20", "2026-12", &[28, 30, 31]);
    let ctx = at("2026-12-29");
    assert_eq!((x.total(&ctx), streak(&x, &ctx), x.week(&ctx, ctx.today()).d), (1, (1, 1), 1));
}

#[test]
fn reads_plurals_of_every_language() {
    let vars = |n: &str| vec![("n", n.to_string()), ("name", "Ana".to_string())];
    let text = "{name}: {n, plural, =0 {none} one {# day} many {# of days} other {# days, {name}}}";
    for (lang, n, want) in [
        ("en", "1", "Ana: 1 day"),
        ("en", "0", "Ana: none"),
        ("en", "1.5", "Ana: 1.5 days, Ana"),
        ("en", "1200", "Ana: 1,200 days, Ana"),
        ("fr", "1.5", "Ana: 1,5 day"),
        ("pt-BR", "1", "Ana: 1 day"),
        ("es", "1.5", "Ana: 1,5 days, Ana"),
        ("es", "1000000", "Ana: 1.000.000 of days"),
        ("ko", "1", "Ana: 1 days, Ana"),
    ] {
        assert_eq!(fill(lang, text, &vars(n), None), want, "{lang} {n}");
    }
    assert_eq!(fill("fr", "l''{name} {other}", &vars("1"), None), "l'Ana {other}");
    assert_eq!((number("es", "1200"), number("fr", "12000.5")), ("1200".into(), "12\u{202f}000,5".into()));
}
