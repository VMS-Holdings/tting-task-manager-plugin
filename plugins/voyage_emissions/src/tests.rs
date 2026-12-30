use crate::book::{Book, FuelEu};
use crate::model::{built_in, penalty};
use crate::ports::Port;
use crate::store::{Offhire, Report, Ship, Use};
use crate::time::{self, DAY, HOUR};
use crate::{checks, view};
use std::collections::HashSet;

fn at(text: &str) -> i64 {
    let n: Vec<i64> = text.split(['-', ' ', ':']).map(|x| x.parse().unwrap()).collect();
    time::at(n[0], n[1], n[2], n[3], n[4]).unwrap()
}

fn ship(kind: &str, gt: i64, dwt: i64) -> Ship {
    Ship { id: 1, name: "Test".into(), kind: kind.into(), gt, dwt: Some(dwt), rev: 1, ..Ship::default() }
}

fn rep(when: &str, kind: &str, port: &str, miles: i64, used: &[(&str, &str, f64)]) -> Report {
    let used = used.iter().map(|(f, m, t)| Use { fuel: f.to_string(), machine: m.to_string(), kg: t * 1000.0 }).collect();
    Report { ship: 1, at: at(when), kind: kind.into(), port: Port::by_code(port), dist: (miles > 0).then_some(miles * 10), used, rev: 1, ..Report::default() }
}

fn book(ship: Ship, list: Vec<Report>) -> Book {
    let list = list.into_iter().enumerate().map(|(n, r)| Report { id: n as i64 + 1, ..r }).collect();
    Book::new(ship, built_in(), list, vec![], vec![])
}

#[track_caller]
fn near(a: f64, b: f64, digits: i32) {
    assert!((a - b).abs() <= 0.5001 * 10f64.powi(-digits), "{a} is not {b}");
}

/// Example A and B of the plan: Busan to Rotterdam, then the stay there.
fn a_and_b(year: i64, ice: &str) -> Book {
    let s = Ship { ice: ice.into(), ..ship("bulk", 43_000, 82_000) };
    book(s, vec![
        rep(&format!("{year}-08-01 00:00"), "dep", "KRPUS", 0, &[]),
        rep(&format!("{year}-09-05 00:00"), "arr", "NLRTM", 10_988, &[("HFO", "main", 800.0), ("MGO", "aux", 20.0)]),
        rep(&format!("{year}-09-09 00:00"), "dep", "NLRTM", 0, &[("MGO", "aux", 15.0)]),
    ])
}

fn whole(b: &Book, year: i64) -> crate::book::Tally {
    b.sum(&b.pieces(time::start(year), time::start(year + 1)))
}

#[test]
fn counts_eu_allowances_by_year() {
    let b = a_and_b(2026, "");
    let v = &b.voyages[0];
    let parts: Vec<f64> = b.pieces(v.start, v.end).iter().map(|p| b.tally(p).burn.eua).collect();
    near(parts[0], 1297.791, 3);
    near(parts[1], 48.8265, 4);
    near(whole(&b, 2026).burn.eua, 1346.6175, 4);
    near(whole(&b, 2026).burn.co2, 2555.320 + 48.090, 3);
    near(whole(&a_and_b(2025, ""), 2025).burn.eua, 928.025, 3);
    near(whole(&a_and_b(2024, ""), 2024).burn.eua, 530.300, 3);
    near(b.pieces(v.start, v.end).iter().map(|p| b.tally(p).burn.co2e).sum(), 2595.582 + 48.8265, 3);
    let ice = a_and_b(2026, "IA");
    near(ice.tally(&ice.pieces(v.start, v.end)[0]).burn.eua, 1232.901, 3);
}

#[test]
fn counts_fueleu_by_voyage_and_by_year() {
    let b = a_and_b(2026, "");
    let t = whole(&b, 2026);
    let f = FuelEu::of(t.energy, t.grams, 2026);
    near(f.energy, 17_267_500.0, 0);
    near(f.ghg.unwrap(), 91.6838, 4);
    near(f.balance, -40.527, 3);
    near(penalty(f.balance, f.ghg.unwrap(), 1), 25_874.97, 2);
    let y = b.fueleu_year(&t, 2026);
    near(y.ghg.unwrap(), 91.6597, 4);
    near(y.balance, -40.110, 3);
    near(penalty(y.balance, y.ghg.unwrap(), 1), 25_615.43, 1);
    near(penalty(y.balance, y.ghg.unwrap(), 3), 30_738.51, 1);
}

#[test]
fn fills_the_year_with_the_cleanest_fuel_first() {
    let mut b = a_and_b(2026, "");
    let more = [rep("2026-10-01 00:00", "arr", "USHOU", 5000, &[("LNG", "main", 400.0), ("MGO", "aux", 5.0)])];
    b = book(Ship { lng_main: "otto_ss".into(), ..b.ship }, b.reports.iter().cloned().chain(more).collect());
    // Without the stay in Rotterdam: A and D of the plan.
    b.reports[2].used.clear();
    let y = b.fueleu_year(&whole(&b, 2026), 2026);
    near(y.ghg.unwrap(), 85.1399, 4);
    near(y.balance, 111.444, 3);
    near(penalty(-30.110, 91.6597, 1), 19_229.13, 0);
}

#[test]
fn counts_other_fuels() {
    let co2e = |fuel: &str, t: f64| {
        let b = book(ship("bulk", 43_000, 82_000), vec![rep("2026-08-01 00:00", "dep", "NLRTM", 0, &[]), rep("2026-08-15 00:00", "arr", "DEHAM", 500, &[(fuel, "main", t)])]);
        whole(&b, 2026).burn.co2e
    };
    near(co2e("HFO", 1.0), 3.1631, 4);
    near(co2e("MEOH", 1.0), 1.4241, 4);
    near(co2e("LPG_B", 1.0), 3.0791, 4);
    near(co2e("LPG_P", 1.0), 3.0491, 4);
    near(co2e("BIODIESEL", 100.0), 288.310, 3);
    let mut b = book(ship("bulk", 43_000, 82_000), vec![rep("2026-08-01 00:00", "dep", "NLRTM", 0, &[]), rep("2026-08-15 00:00", "arr", "DEHAM", 500, &[("BIODIESEL", "main", 100.0)])]);
    let f = b.fuels.iter_mut().find(|f| f.id == "BIODIESEL").unwrap();
    (f.certified, f.e) = (true, Some(18.6));
    let t = whole(&b, 2026);
    near(t.burn.eua, 4.910, 3);
    near(FuelEu::of(t.energy, t.grams, 2026).ghg.unwrap(), 20.0835, 4);
}

#[test]
fn takes_shore_power_as_clean_energy() {
    let mut b = a_and_b(2026, "");
    b.reports[2].shore = Some(100_000);
    let t = b.tally(&b.pieces(b.voyages[0].start, b.voyages[0].end)[1]);
    let f = FuelEu::of(t.energy, t.grams, 2026);
    near(f.energy, 1_000_500.0, 0);
    near(f.ghg.unwrap(), 58.1075, 4);
    near(f.balance, 31.245, 3);
}

#[test]
fn matches_the_official_fueleu_example() {
    let b = book(ship("bulk", 43_000, 82_000), vec![rep("2026-01-01 00:00", "dep", "NLRTM", 0, &[]), rep("2026-12-01 00:00", "arr", "DEHAM", 1, &[("HFO", "main", 12_000.0), ("MGO", "aux", 1_400.0)])]);
    let t = whole(&b, 2026);
    let f = FuelEu::of(t.energy, t.grams, 2026);
    near(f.energy, 545_780_000.0, 0);
    near(f.ghg.unwrap(), 91.63722, 4);
    near(f.balance, -1255.52, 2);
    near(penalty(f.balance, f.ghg.unwrap(), 1), 802_008.38, 0);
}

#[test]
fn lets_lng_slip_by_the_engine_of_each_machine() {
    let s = Ship { lng_main: "otto_ss".into(), ..ship("container", 95_000, 105_000) };
    let d = book(s.clone(), vec![rep("2026-08-01 00:00", "dep", "NLRTM", 0, &[]), rep("2026-08-15 00:00", "arr", "USHOU", 5000, &[("LNG", "main", 400.0), ("MGO", "aux", 5.0)])]);
    let t = whole(&d, 2026);
    near(t.burn.eua, 649.719, 3);
    let f = FuelEu::of(t.energy, t.grams, 2026);
    near(f.ghg.unwrap(), 82.9530, 4);
    near(f.balance, 63.370, 3);
    near(t.by[&("LNG".into(), "main".into())].co2e, 1283.162, 3);
    let boiler = book(s.clone(), vec![rep("2026-08-01 00:00", "dep", "NLRTM", 0, &[]), rep("2026-08-15 00:00", "arr", "USHOU", 5000, &[("LNG", "boiler", 200.0)])]);
    near(whole(&boiler, 2026).burn.co2e, 555.830, 3);
    let aux = book(s, vec![rep("2026-08-01 00:00", "dep", "NLRTM", 0, &[]), rep("2026-08-15 00:00", "arr", "USHOU", 5000, &[("LNG", "aux", 20.0)])]);
    near(whole(&aux, 2026).uncounted, 20.0, 6);
    assert!(checks::run(&aux, &HashSet::new(), at("2026-09-01 00:00")).iter().any(|c| c.kind == "no_engine" && c.block));
}

#[test]
fn counts_uk_allowances_only_inside_the_uk_and_from_july_2026() {
    let run = |month: &str| {
        let b = book(ship("tanker", 62_000, 115_000), vec![
            rep(&format!("2026-{month}-01 00:00"), "dep", "GBLGP", 0, &[]),
            rep(&format!("2026-{month}-03 12:00"), "arr", "GBBEL", 750, &[("MGO", "main", 50.0)]),
            rep(&format!("2026-{month}-05 12:00"), "dep", "GBBEL", 0, &[("MGO", "aux", 6.0)]),
        ]);
        b.pieces(b.voyages[0].start, b.voyages[0].end).iter().map(|p| b.tally(p).burn).collect::<Vec<_>>()
    };
    let after = run("07");
    near(after[0].uka, 81.3775, 4);
    near(after[1].uka, 19.531, 3);
    assert_eq!(after[0].eua, 0.0);
    assert_eq!(run("06")[0].uka, 0.0);
}

#[test]
fn places_ports_under_the_right_rule() {
    let scope = |a: &str, b: &str| crate::ports::at_sea(Port::by_code(a).as_ref(), Port::by_code(b).as_ref(), 2026);
    assert_eq!((scope("NLRTM", "USHOU").eu, scope("NLRTM", "DEHAM").eu, scope("KRPUS", "CNSHA").eu), (0.5, 1.0, 0.0));
    assert_eq!((scope("ESLPA", "ESBCN").eu, scope("ESLPA", "ESBCN").fueleu), (0.0, 0.5));
    assert_eq!(scope("ESLPA", "NLRTM").eu, 1.0);
    assert_eq!((scope("NOBGO", "NLRTM").eu, scope("NOBGO", "NLRTM").fueleu), (1.0, 0.5));
    assert_eq!((scope("GBBEL", "GBLGP").uk, scope("GBSOU", "GBLGP").uk, scope("GBSOU", "NLRTM").uk), (0.5, 1.0, 0.0));
    assert!(!scope("KRPUS", "").known);
}

#[test]
fn grades_cii() {
    let c = view::cii(&ship("bulk", 43_000, 82_000), 2026, 5200.0 * 3.114 + 300.0 * 3.206, 62_000.0);
    near(c.value.unwrap(), 3.3742, 4);
    near(c.required.unwrap(), 3.7088, 4);
    assert_eq!(c.grade, Some('B'));
    let c = view::cii(&ship("tanker", 62_000, 115_000), 2027, 8000.0 * 3.114 + 400.0 * 3.206, 68_000.0);
    near(c.value.unwrap(), 3.3497, 4);
    near(c.required.unwrap(), 3.7091, 4);
    assert_eq!(c.grade, Some('B'));
    assert_eq!(view::cii(&ship("other", 43_000, 82_000), 2026, 1.0, 1.0).why, Some("no_kind"));
}

#[test]
fn cuts_a_leg_over_new_year_by_time() {
    let b = book(ship("bulk", 43_000, 82_000), vec![rep("2025-12-31 12:00", "dep", "KRPUS", 0, &[]), rep("2026-01-01 12:00", "arr", "NLRTM", 300, &[("HFO", "main", 30.0)])]);
    near(whole(&b, 2025).burn.eua, 16.348, 3);
    near(whole(&b, 2026).burn.eua, 23.723, 3);
    assert!(checks::run(&b, &HashSet::new(), at("2026-02-01 00:00")).iter().any(|c| c.kind == "year_end" && !c.block));
}

#[test]
fn keeps_offhire_out_by_its_fuel_or_by_time() {
    let mut b = a_and_b(2026, "");
    let off = |used: Option<Vec<Use>>, hours: i64| Offhire { id: 1, ship: 1, start: at("2026-08-10 00:00"), stop: at("2026-08-10 00:00") + hours * HOUR, reason: "offhire".into(), used, note: String::new(), sample: false, rev: 1 };
    b.offhires = vec![off(Some(vec![Use { fuel: "MGO".into(), machine: "aux".into(), kg: 12_000.0 }]), 36)];
    let all = b.off(b.voyages[0].start, b.voyages[0].end);
    let eua: f64 = all[0].1.iter().map(|(_, t)| t.burn.eua).sum();
    near(eua, 19.531, 3);
    near((1346.6175 - eua) * 75.0, 99_531.52, 2);
    let mut b = book(ship("bulk", 43_000, 82_000), vec![rep("2026-08-10 00:00", "dep", "KRPUS", 0, &[]), rep("2026-08-11 00:00", "arr", "NLRTM", 300, &[("HFO", "main", 30.0)])]);
    b.offhires = vec![off(None, 6)];
    near(b.off(0, i64::MAX / 4)[0].1[0].1.burn.eua, 11.862, 3);
}

#[test]
fn a_stop_for_bunkers_does_not_end_the_voyage() {
    let mut list = vec![
        rep("2026-08-01 00:00", "dep", "KRPUS", 0, &[]),
        rep("2026-08-10 00:00", "arr", "SGSIN", 2500, &[("HFO", "main", 200.0)]),
        rep("2026-08-11 00:00", "dep", "SGSIN", 0, &[("MGO", "aux", 3.0)]),
        rep("2026-09-05 00:00", "arr", "NLRTM", 8300, &[("HFO", "main", 600.0)]),
    ];
    assert_eq!(book(ship("bulk", 43_000, 82_000), list.clone()).voyages.len(), 2);
    list[1].purpose = "bunkers".into();
    let b = book(ship("bulk", 43_000, 82_000), list);
    assert_eq!(b.voyages.len(), 1);
    assert!(b.missing.is_empty());
    assert_eq!(b.scope(0, false, 2026).eu, 0.5);
}

#[test]
fn expects_the_year_end_from_the_days_so_far() {
    near(view::project(1346.6175, 184.0, 181.0), 2671.279, 3);
}

/// Whatever day the sample is loaded on, only its two mistakes show and the settled voyage stays whole.
#[test]
fn sample_shows_two_mistakes_on_any_day() {
    let c = rusqlite::Connection::open_in_memory().unwrap();
    c.execute_batch(include_str!("../migrations/0001_init.sql")).unwrap();
    for day in (0..420).step_by(7) {
        let now = at("2026-12-30 09:00") + day * DAY;
        assert!(crate::sample::load(&c, now).unwrap());
        let mut kinds = vec![];
        for s in crate::store::ships(&c).unwrap() {
            let b = Book::load(&c, s.id).unwrap();
            assert!(b.reports.last().unwrap().at <= now - DAY && b.reports.last().unwrap().at >= now - 3 * DAY, "{day}");
            kinds.extend(checks::run(&b, &HashSet::new(), now).into_iter().map(|c| c.kind));
            if s.kind == "bulk" {
                let at = |p: &Option<Port>, code: &str| p.as_ref().is_some_and(|p| p.code == code);
                let v = b.voyages.iter().find(|v| at(&v.from, "KRPUS") && at(&v.to, "NLRTM")).unwrap();
                assert_eq!(time::year(v.start), time::year(v.end - 1), "{day}");
                near(b.sum(&b.pieces(v.start, v.end)).burn.eua, 1346.6175, 4);
            }
        }
        assert_eq!(kinds, ["no_fuel", "fast_zero"], "{day}");
        crate::sample::clear(&c).unwrap();
        assert!(crate::store::ships(&c).unwrap().is_empty());
    }
}
