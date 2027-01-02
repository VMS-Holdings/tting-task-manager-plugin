use crate::clock;
use crate::words::{doubt, find_range, number, period, rates, tokens, window};

fn laycan(s: &str, cp: Option<&str>) -> String {
    let t = tokens(s, 0);
    let Some((r, _, _)) = find_range(&t, 0) else { return "none".into() };
    let Some((a, b)) = window(r, cp.and_then(clock::day), clock::day("2026-12-31").unwrap()) else { return "no day".into() };
    format!("{} ~ {}{}", clock::show(a), clock::show(b), doubt(&r).map(|d| format!(" {d}")).unwrap_or_default())
}

#[test]
fn days_as_people_write_them() {
    for (s, want) in [
        ("LAYCAN 15-28 JAN 2027", "2027-01-15 00:00 ~ 2027-01-28 23:59"),
        ("LAYCAN 15/28 JAN", "2027-01-15 00:00 ~ 2027-01-28 23:59"),
        ("15-28 APR", "2027-04-15 00:00 ~ 2027-04-28 23:59"),
        ("15-28 APR 2027 0001-2400", "2027-04-15 00:01 ~ 2027-04-28 23:59"),
        ("15-28 APR 0001 HRS - 2400 HRS LT", "2027-04-15 00:01 ~ 2027-04-28 23:59"),
        ("28 DEC - 05 JAN", "2026-12-28 00:00 ~ 2027-01-05 23:59"),
        ("28 DEC-05 JAN 2027", "2026-12-28 00:00 ~ 2027-01-05 23:59"),
        ("28 DEC 2026 0600 HRS / 05 JAN 2027 1800", "2026-12-28 06:00 ~ 2027-01-05 18:00"),
        ("Jan 15th - 28th, 2027", "2027-01-15 00:00 ~ 2027-01-28 23:59"),
        ("JAN 15 - FEB 02", "2027-01-15 00:00 ~ 2027-02-02 23:59"),
        ("20 JAN 27", "2027-01-20 00:00 ~ 2027-01-20 23:59"),
        ("20-JAN-27 06:00", "2027-01-20 06:00 ~ 2027-01-20 23:59"),
        ("20 JAN 6AM", "2027-01-20 06:00 ~ 2027-01-20 23:59"),
        ("20 JAN 6", "2027-01-20 00:00 ~ 2027-01-20 23:59"),
        ("20 JAN NOON", "2027-01-20 12:00 ~ 2027-01-20 23:59 noon"),
        ("20 JAN MIDNIGHT", "2027-01-20 00:00 ~ 2027-01-20 23:59 noon"),
        ("2027-01-15 ~ 2027-01-28", "2027-01-15 00:00 ~ 2027-01-28 23:59"),
        ("2027.01.15", "2027-01-15 00:00 ~ 2027-01-15 23:59"),
        ("03/04/27", "2027-04-03 00:00 ~ 2027-04-03 23:59 day_order"),
        ("13/04/2027", "2027-04-13 00:00 ~ 2027-04-13 23:59"),
        ("04/13/2027", "2027-04-13 00:00 ~ 2027-04-13 23:59"),
        ("2027년 1월 15일 ~ 28일", "2027-01-15 00:00 ~ 2027-01-28 23:59"),
        ("1월 15일부터", "2027-01-15 00:00 ~ 2027-01-15 23:59"),
        ("31 FEB 2027", "no day"),
        ("HIRE USD 12,500", "none"),
    ] {
        assert_eq!(laycan(s, None), want, "{s}");
    }
}

#[test]
fn a_day_without_a_year_follows_the_charter() {
    assert_eq!(laycan("10 JAN", Some("2025-11-20")), "2026-01-10 00:00 ~ 2026-01-10 23:59");
    assert_eq!(laycan("10 JAN", Some("2027-01-10")), "2027-01-10 00:00 ~ 2027-01-10 23:59");
    assert_eq!(laycan("29 FEB", None), "2028-02-29 00:00 ~ 2028-02-29 23:59");
}

#[test]
fn periods() {
    let p = |s: &str| period(&tokens(s, 0)).map(|(p, _, _)| format!("{}-{} {} {}", p.min, p.max, p.unit, p.margin.unwrap_or_default()));
    assert_eq!(p("PERIOD ABT 5/7 MONTHS 15 DAYS MOL IN CHOPT").as_deref(), Some("5-7 month 15"));
    assert_eq!(p("4-6 MOS").as_deref(), Some("4-6 month "));
    assert_eq!(p("MIN 5 MONTHS / MAX 7 MONTHS").as_deref(), Some("5-7 month "));
    assert_eq!(p("12 months +/- 30 days").as_deref(), Some("12-12 month 30"));
    assert_eq!(p("ABT 45 DAYS").as_deref(), Some("45-45 day "));
    assert_eq!(p("NO PERIOD"), None);
}

#[test]
fn numbers_and_rates() {
    assert_eq!(["12,500", "12.500,50", "28,5", "28.50", "1,2,3"].map(number), [Some("12500".into()), Some("12500.5".into()), Some("28.5".into()), Some("28.5".into()), None]);
    let r = |s: &str| rates(&tokens(s, 0)).into_iter().map(|(r, _, _)| format!("{} {} {}", r.currency.unwrap_or_default(), r.n, r.per.unwrap_or_default())).collect::<Vec<_>>();
    assert_eq!(r("HIRE USD 12,500 PER DAY PAYABLE 15 DAYS IN ADVANCE"), ["USD 12500 day"]);
    assert_eq!(r("US$28.50 PMT, 18,000 PDPR"), ["USD 28.5 ton", " 18000 day"]);
    assert_eq!(r("USD 1,500 PER 30 DAYS"), ["USD 1500 per30"]);
}

#[test]
fn any_text_can_be_read() {
    let parts = ["15", "-", "/", "JAN", "2027", "일", "월", "0600", ":", "USD", ",", ".", "é", "MONTHS", "~", "😀", "99999999999999999999999999999999999999999999", "PER", "30", "DAYS", " ", "NOON", "2400", "'", "3."];
    let mut seed = 7_u64;
    for _ in 0..20_000 {
        let mut s = String::new();
        for _ in 0..(seed % 9) + 1 {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            s += parts[(seed >> 33) as usize % parts.len()];
            if seed >> 60 > 7 {
                s.push(' ');
            }
        }
        let t = tokens(&s, 0);
        t.iter().for_each(|x| assert_eq!(&s[x.at..x.end], x.s));
        laycan(&s, None);
        period(&t);
        rates(&t);
    }
}
