use super::*;
use crate::changes::{Changes, Part};
use crate::dec::Dec;
use crate::items::{Item, Kind, Mode, Vals};
use crate::records::{Book, Record};
use crate::sums::Rates;
use crate::{day, money, sample, undo};
use std::collections::BTreeMap;

#[test]
fn shows_the_sums_of_the_sample() {
    let app = sampled("ko");
    let s = state(&app);
    let sum = &s["sum"];
    assert_eq!((&sum["net"], &sum["assets"], &sum["loans"]), (&json!(70_455_200), &json!(116_455_200), &json!(46_000_000)));
    assert_eq!(s["mix"], json!([{ "kind": "cash", "sum": 22_480_000, "pct": 19.3 }, { "kind": "invest", "sum": 13_975_200, "pct": 12 }, { "kind": "other", "sum": 80_000_000, "pct": 68.7 }]));
    assert_eq!(sum["gain"], json!({ "amount": 848_800, "pct": 6.47, "skipped": 0, "foreign": true }));
    assert_eq!(sum["interest"], json!({ "month": 161_000, "missing": 0 }));
    let nets: Vec<(&str, i64)> = s["records"].as_array().unwrap().iter().map(|r| (r["date"].as_str().unwrap(), r["net"].as_i64().unwrap())).collect();
    assert_eq!(nets, [("2026-08-29", 67_278_160), ("2026-09-29", 68_619_880), ("2026-10-29", 68_904_320), ("2026-11-29", 70_455_200)]);
    let ch = &s["changes"];
    assert_eq!((&ch["a"], &ch["b"], &ch["diff"]), (&json!("2026-10-29"), &json!("2026-11-29"), &json!(1_550_880)));
    assert_eq!(parts(ch), [("money".into(), 1_130_000), ("price".into(), 457_280), ("fx".into(), -36_400)]);
    assert_eq!((s["items"].as_array().unwrap().len(), &s["empty"], &s["sample"]), (8, &json!(false), &json!({ "items": 8, "records": 4, "try": true, "offer": false })));
    let deposit = item(&app, "정기예금");
    assert_eq!((&deposit["days_left"], &deposit["age"], &deposit["old"], &deposit["boxes"]["rate"]), (&json!(23), &json!(30), &json!(false), &json!("3.2")));
    assert_eq!(fails(&app, "sample.load", json!({})), "error.not_empty");
}

fn parts(ch: &Value) -> Vec<(String, i64)> {
    ch["parts"].as_array().unwrap().iter().map(|p| (p["kind"].as_str().unwrap().to_string(), p["sum"].as_i64().unwrap())).collect()
}

#[test]
fn shows_the_sums_after_the_sample_text() {
    let (app, r) = saved();
    assert_eq!((&r["compare"], &r["trade"]), (&json!(true), &json!(false)));
    let s = state(&app);
    let sum = &s["sum"];
    assert_eq!((&sum["net"], &sum["assets"], &sum["loans"]), (&json!(73_410_200), &json!(119_010_200), &json!(45_600_000)));
    assert_eq!(s["mix"], json!([{ "kind": "cash", "sum": 23_662_000, "pct": 19.9 }, { "kind": "invest", "sum": 15_348_200, "pct": 12.9 }, { "kind": "other", "sum": 80_000_000, "pct": 67.2 }]));
    assert_eq!(sum["gain"], json!({ "amount": 1_156_200, "pct": 8.15, "skipped": 0, "foreign": true }));
    assert_eq!((&sum["interest"]["month"], &sum["delta"]), (&json!(159_600), &json!({ "from": "2026-11-29", "amount": 2_955_000 })));
    let etf = item(&app, "미국 500 ETF");
    assert_eq!((&etf["own"], &etf["base"], &etf["gain"]), (&json!(374_800), &json!(5_247_200), &json!({ "own": 46_800, "base": 655_200, "pct": 14.27 })));
    assert_eq!((&s["sample"]["try"], &s["sample"]["offer"], &s["sample"]["items"]), (&json!(false), &json!(false), &json!(9)));
}

#[test]
fn tells_why_the_sample_changed() {
    let (app, _) = saved();
    let ch = &state(&app)["changes"];
    assert_eq!((&ch["a_net"], &ch["b_net"], &ch["diff"], &ch["pct"]), (&json!(70_455_200), &json!(73_410_200), &json!(2_955_000), &json!(4.2)));
    assert_eq!(parts(ch), [("money".into(), 2_582_000), ("price".into(), 298_040), ("fx".into(), 74_960)]);
    let rows = |n: usize| ch["parts"][n]["rows"].as_array().unwrap().iter().map(|r| (r["name"].as_str().unwrap(), r["sum"].as_i64().unwrap())).collect::<BTreeMap<_, _>>();
    assert_eq!(rows(0), [("입출금통장", 770_000), ("주문 가능 금액", 412_000), ("별빛전자", 700_000), ("연금펀드", 300_000), ("전세대출", 400_000)].into());
    assert_eq!(rows(1), [("별빛전자", 125_000), ("푸른숲바이오", -96_000), ("미국 500 ETF", 149_040), ("연금펀드", 120_000)].into());
    assert_eq!(rows(2), [("미국 500 ETF", 74_960)].into());
}

fn invest(mode: Mode, of: [Option<i64>; 5]) -> Vals {
    let [qty, avg, price, cost, value] = of;
    let d = |n: Option<i64>| n.map(|n| Dec::new(n, 3));
    if mode == Mode::Units { Vals { mode: Some(mode), qty: d(qty), avg: d(avg), price: d(price), ..Vals::default() } } else { Vals { mode: Some(mode), cost, value, ..Vals::default() } }
}

/// The parts add up for whatever the items are, however they are rounded.
#[test]
fn splits_every_change_without_a_rest() {
    let seed = std::cell::Cell::new(20_261_229_u64);
    let dice = |n: i64| {
        let mut x = seed.get();
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        seed.set(x);
        (x % n as u64) as i64
    };
    for _ in 0..3000 {
        let base = money::CURRENCIES[dice(7) as usize];
        let rates = || Rates { base: base.into(), of: money::CURRENCIES.iter().filter(|c| **c != base && dice(4) > 0).map(|c| (c.to_string(), Dec::new(dice(9_000_000) + 1, 4))).collect() };
        let mut a = Record { date: day::read("2026-11-29").unwrap(), rates: rates(), vals: BTreeMap::new() };
        let mut b = Record { date: day::read(TODAY).unwrap(), rates: rates(), vals: BTreeMap::new() };
        let mut items = vec![];
        for id in 1..=6 {
            let kind = Kind::ALL[dice(4) as usize];
            let vals = || {
                if kind != Kind::Invest {
                    return Vals { amount: Some(dice(90_000_001)), ..Vals::default() };
                }
                let some = |n: i64| (dice(4) > 0).then(|| dice(n) + 1);
                let mut of = [Some(some(90_000).unwrap_or(7)), some(9_000_000), some(9_000_000), some(90_000_000), some(90_000_000)];
                of[2] = of[2].or(if of[1].is_none() { Some(1) } else { None });
                of[4] = of[4].or(if of[3].is_none() { Some(1) } else { None });
                invest(if some(2) == Some(1) { Mode::Units } else { Mode::Total }, of)
            };
            let (was, now) = (vals(), vals());
            let closed = dice(5) == 0;
            if dice(5) > 0 || closed {
                a.vals.insert(id, was.clone());
            }
            if !closed {
                b.vals.insert(id, if dice(5) == 0 { was.clone() } else { now });
            }
            let cur = money::CURRENCIES[dice(7) as usize];
            items.push(Item {
                id, kind, name: "x".into(), place: String::new(), memo: String::new(), cur: cur.into(), vals: was, rate: None, end_date: None, checked_on: b.date, existing: dice(3) == 0,
                closed_on: closed.then_some(b.date), closed_value: closed.then(|| dice(90_000_000)), sample: false,
            });
        }
        let book = Book { items, rates: b.rates.clone(), rates_on: BTreeMap::new() };
        let ch = Changes::new(&book, &a, &b);
        assert_eq!(Part::ALL.iter().map(|p| ch.sum(*p)).sum::<i64>(), ch.diff());
    }
}

fn split_of(was: Vals, now: Option<Vals>, closed_value: Option<i64>) -> (i64, i64, bool) {
    let (a, b) = (day::read("2026-11-29").unwrap(), day::read(TODAY).unwrap());
    let record = |date, v: Option<Vals>| Record { date, rates: Rates { base: "KRW".into(), of: BTreeMap::new() }, vals: v.map(|v| (1, v)).into_iter().collect() };
    let i = Item {
        id: 1, kind: Kind::Invest, name: "x".into(), place: String::new(), memo: String::new(), cur: "KRW".into(), vals: was.clone(), rate: None, end_date: None, checked_on: b, existing: false,
        closed_on: now.is_none().then_some(b), closed_value, sample: false,
    };
    let s = crate::changes::split(&i, &record(a, Some(was)), &record(b, now));
    (s.of(Part::Money), s.of(Part::Price), s.unsplit)
}

#[test]
fn tells_money_put_in_from_value_that_moved() {
    let units = |qty: i64, avg: Option<i64>, price: i64| invest(Mode::Units, [Some(qty * 1000), avg.map(|a| a * 1000), Some(price * 1000), None, None]);
    let total = |cost: Option<i64>, value: i64| invest(Mode::Total, [None, None, None, cost, Some(value)]);
    // More with both costs known, more without a cost, fewer, only another average.
    assert_eq!(split_of(units(10, Some(100), 110), Some(units(20, Some(150), 160)), None), (2000, 100, false));
    assert_eq!(split_of(units(10, None, 110), Some(units(20, None, 160)), None), (1600, 500, false));
    assert_eq!(split_of(units(10, Some(100), 110), Some(units(4, Some(100), 120)), None), (-720, 100, false));
    assert_eq!(split_of(units(10, Some(100), 110), Some(units(10, Some(90), 110)), None), (0, 0, false));
    // Closed for more than it was worth.
    assert_eq!(split_of(units(10, Some(100), 110), None, Some(1300)), (-1300, 200, false));
    assert_eq!(split_of(units(10, Some(100), 110), None, None), (-1100, 0, false));
    assert_eq!(split_of(total(Some(1000), 1200), Some(total(Some(1500), 1900)), None), (500, 200, false));
    assert_eq!(split_of(total(None, 1200), Some(total(None, 1900)), None), (0, 700, true));
    assert_eq!(split_of(total(Some(1000), 1200), Some(units(1, Some(1500), 1900)), None), (0, 700, true));
}

#[test]
fn tells_moved_money_apart_from_saved_money() {
    let app = App::test("ko", TODAY);
    call(&app, "item.save", json!({ "item": cash("통장", "3,000,000") }));
    call(&app, "clock.set", json!({ "date": "2026-12-30" }));
    call(&app, "item.save", json!({ "id": id(&app, "통장"), "item": cash("통장", "2,000,000") }));
    call(&app, "item.save", json!({ "item": { "kind": "invest", "name": "주식", "currency": "KRW", "mode": "total", "boxes": { "cost": "1,000,000", "value": "1,000,000" } } }));
    let s = state(&app);
    assert_eq!((&s["changes"]["diff"], &s["changes"]["parts"][0]["sum"], s["changes"]["parts"].as_array().unwrap().len()), (&json!(0), &json!(0), 1));
    call(&app, "look", json!({}));
    let look = &state(&app)["look"];
    assert_eq!((&look["cards"][0]["fact"], &look["cards"][0]["sum"], &look["headline"]), (&json!("moved"), &json!(1_000_000), &json!("순자산은 그대로예요. 안에서 달라진 것은 아래에 있어요.")));
}

#[test]
fn counts_an_investment_without_a_price_by_its_cost() {
    let app = App::test("ko", TODAY);
    call(&app, "item.save", json!({ "item": { "kind": "invest", "name": "채권", "currency": "KRW", "mode": "total", "boxes": { "cost": "5,000,000" } } }));
    call(&app, "item.save", json!({ "item": { "kind": "invest", "name": "별빛전자", "currency": "KRW", "mode": "units", "boxes": { "qty": "10", "avg": "70,000", "price": "80,000" } } }));
    let s = state(&app);
    assert_eq!((&s["sum"]["assets"], &s["sum"]["no_price"], &s["sum"]["gain"]), (&json!(5_800_000), &json!(1), &json!({ "amount": 100_000, "pct": 14.29, "skipped": 1, "foreign": false })));
    let bond = item(&app, "채권");
    assert_eq!((&bond["gain"], &bond["gain_why"], &bond["own"]), (&Value::Null, &json!("no_price"), &json!(5_000_000)));
    call(&app, "item.save", json!({ "id": id(&app, "별빛전자"), "item": { "name": "별빛전자", "mode": "units", "boxes": { "qty": "10", "price": "80,000" } } }));
    assert_eq!(item(&app, "별빛전자")["gain_why"], "no_cost");
    assert_eq!(state(&app)["sum"]["gain"], json!({ "amount": null, "pct": null, "skipped": 2, "foreign": false }));
    call(&app, "item.save", json!({ "item": { "kind": "loan", "name": "신용대출", "currency": "KRW", "boxes": { "amount": "12,000,000", "rate": "4.5" } } }));
    call(&app, "item.save", json!({ "item": { "kind": "loan", "name": "빌린 돈", "currency": "KRW", "boxes": { "amount": "1,000,000" } } }));
    let sum = &state(&app)["sum"];
    assert_eq!((&sum["interest"], &sum["net"]), (&json!({ "month": 45_000, "missing": 1 }), &json!(-7_200_000)));
}

#[test]
fn leaves_out_what_has_no_rate() {
    let app = App::test("ko", TODAY);
    let usd = json!({ "kind": "cash", "name": "외화통장", "currency": "USD", "boxes": { "amount": "12.50" } });
    assert_eq!(call(&app, "item.check", json!({ "item": usd }))["fx_missing"], true);
    call(&app, "item.save", json!({ "item": usd }));
    let s = state(&app);
    assert_eq!((&s["sum"]["net"], &s["sum"]["no_rate"], &s["items"][0]["own"], &s["items"][0]["base"]), (&json!(0), &json!(1), &json!(1250), &Value::Null));
    call(&app, "clock.set", json!({ "date": "2026-12-30" }));
    assert_eq!(call(&app, "rates.save", json!({ "rates": { "USD": "0" } }))["wrong"]["USD"]["key"], "bad.fx");
    call(&app, "rates.save", json!({ "rates": { "USD": "1,400" } }));
    let s = state(&app);
    assert_eq!((&s["sum"]["net"], parts(&s["changes"])), (&json!(17_500), vec![("filled".into(), 17_500)]));
    assert_eq!(s["fx"], json!([{ "currency": "USD", "value": "1,400", "on": "2026-12-30", "used": true }]));
    call(&app, "rates.save", json!({ "rates": { "USD": "" } }));
    assert_eq!(state(&app)["sum"]["no_rate"], 1);
}

#[test]
fn fills_the_sample_in_every_base_currency() {
    for base in money::CURRENCIES {
        let app = App::test("ko", TODAY);
        call(&app, "currency.set", json!({ "currency": base }));
        call(&app, "sample.load", json!({}));
        let s = state(&app);
        assert_eq!((s["records"].as_array().unwrap().len(), &s["sum"]["no_rate"], &s["records"][3]["net"]), (4, &json!(0), &s["sum"]["net"]), "{base}");
        let p = read(&app, &sample::text(&app.ctx(), base));
        assert_eq!((p["rows"].as_array().unwrap().len(), p["dropped"].as_array().unwrap().len(), p["rates"].as_array().unwrap().len()), (9, 2, 1), "{base}: {p}");
        saves(&app, &p);
        let ch = &state(&app)["changes"];
        assert_eq!(parts(ch).iter().map(|x| x.1).sum::<i64>(), ch["diff"].as_i64().unwrap());
    }
}

#[test]
fn takes_an_undo_only_once() {
    let app = App::test("ko", TODAY);
    let r = call(&app, "item.save", json!({ "item": cash("통장", "1,000") }));
    call(&app, "undo", json!({ "undo": r["undo"] }));
    assert_eq!((&state(&app)["empty"], state(&app)["records"].as_array().unwrap().len()), (&json!(true), 0));
    assert_eq!(undo::back(&app.db().unwrap(), r["undo"].as_str().unwrap()).unwrap_err().1, "error.undo_late");
}
