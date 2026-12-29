use super::*;
use crate::sales::{Sums, sum};
use crate::{customers, day, items};

fn set_day(app: &Arc<App>, date: &str) {
    call(app, "clock.set", json!({ "date": date }));
}

fn sale(app: &Arc<App>, id: i64) -> Value {
    call(app, "sale.get", json!({ "id": id }))
}

fn sums(supply: i64, tax: i64, total: i64) -> Sums {
    Sums { supply, tax, total }
}

/// Untaxed, so that an amount is what it says.
fn flat(app: &Arc<App>) {
    call(app, "settings.save", json!({ "tax_mode": "none" }));
}

fn sample() -> Arc<App> {
    let app = ko();
    call(&app, "sample.load", json!({}));
    app
}

#[test]
fn line_amounts() {
    let ex = |q: i64, p| sum(q * 1000, won(p), "excluded", 1000, false);
    let mut all = ex(10, 10_000);
    all.add(&ex(20, 30_000));
    all.add(&ex(10, 50_000));
    assert_eq!(all, sums(1_200_000, 120_000, 1_320_000));
    assert_eq!(sum(11_000, won(10_000), "included", 1000, false), sums(100_000, 10_000, 110_000));
    assert_eq!((ex(1, 105), ex(-1, 105)), (sums(105, 11, 116), sums(-105, -11, -116)));
    assert_eq!(sum(1500, won(3), "excluded", 1000, false), sums(5, 1, 6));
    assert_eq!(sum(10_000, won(100), "none", 1000, false), sums(1000, 0, 1000));
    for mode in ["excluded", "included"] {
        assert_eq!(sum(10_000, won(100), mode, 1000, true), sums(1000, 0, 1000));
        for price in 1..400 {
            let (a, b) = (sum(1333, won(price), mode, 750, false), sum(-1333, won(price), mode, 750, false));
            assert_eq!((a.supply + b.supply, a.tax + b.tax, a.total + b.total), (0, 0, 0));
        }
    }
}

/// Asked for by the review: 12.5 and 9,090.909091 must be taken, shown and written as they were typed.
#[test]
fn prices_keep_their_decimals() {
    let fine = |text: &str| crate::money::exact(text, crate::money::FINE).unwrap();
    assert_eq!(sum(1_000_000, fine("12.5"), "excluded", 1000, false), sums(12_500, 1_250, 13_750));
    assert_eq!(sum(11_000, fine("9090.909091"), "excluded", 1000, false), sums(100_000, 10_000, 110_000));

    let app = ko();
    let c = customer(&app, json!({ "name": "A" }));
    let i = call(&app, "item.save", json!({ "name": "컵", "price": fine("12.5") }))["id"].clone();
    let auto = |mode: &str, item: &Value| call(&app, "sale.check", json!({ "customer_id": c, "date": TODAY, "tax_mode": mode, "lines": [{ "item_id": item, "name": "컵", "qty": 1000, "price": null, "by": "auto" }] }))["lines"][0]["price"].clone();
    assert_eq!((auto("excluded", &i), auto("included", &i)), (json!(fine("12.5")), json!(fine("13.75"))));

    let id = sell(&app, c, "2026-12-28", json!([{ "item_id": i, "qty": 11_000, "price": fine("9090.909091"), "by": "hand" }]));
    assert_eq!((auto("excluded", &i), &call(&app, "price.history", json!({ "customer_id": c, "item_id": i }))["here"][0]["price"]), (json!(fine("9090.909091")), &json!(fine("9090.909091"))));
    assert_eq!(call(&app, "sale.form", json!({ "as": "edit", "id": id }))["lines"][0]["price"], json!(fine("9090.909091")));
    let made = call(&app, "statement", json!({ "ids": [id] }));
    assert!(made["html"].as_str().unwrap().contains(">9,090.909091<") && made["text"].as_str().unwrap().contains("9,090.909091"), "{made}");
    // The highest price still fits.
    let top = call(&app, "sale.save", json!({ "customer_id": c, "date": TODAY, "tax_mode": "none", "lines": [line("x", 1, crate::money::TOP)] }));
    assert_eq!(sale(&app, top["id"].as_i64().unwrap())["sale"]["supply"], json!(crate::money::TOP));
}

#[test]
fn discount_line() {
    let app = ko();
    let c = customer(&app, json!({ "name": "A" }));
    let id = sell(&app, c, TODAY, json!([line("x", 10, 10_000), { "discount": true, "price": won(10_000) }]));
    let got = sale(&app, id);
    assert_eq!((&got["sale"]["supply"], &got["sale"]["tax"]), (&json!(90_000), &json!(9_000)));
    assert_eq!((&got["sale"]["lines"][1]["name"], &got["sale"]["lines"][1]["qty"]), (&json!("할인"), &json!(1000)));

    // Taken back whole: the discount turns into money added.
    let back = call(&app, "sale.form", json!({ "as": "return", "id": id }));
    let back = call(&app, "sale.save", back);
    assert_eq!(sale(&app, back["id"].as_i64().unwrap())["sale"]["total"], json!(-99_000));
    let last = call(&app, "sale.form", json!({ "as": "last", "customer_id": c }));
    assert_eq!((last["lines"].as_array().unwrap().len(), &last["date"], &last["id"]), (1, &json!(TODAY), &json!(null)));
}

#[test]
fn fills_prices() {
    let app = ko();
    let i = item(&app, "컵", Some(10_000));
    let c = customer(&app, json!({ "name": "A", "discount": 1000 }));
    let ask = |mode: &str, no_tax: bool| {
        let form = json!({ "customer_id": c, "date": TODAY, "tax_mode": mode, "lines": [{ "item_id": i, "name": "컵", "qty": 70_000, "price": null, "by": "auto", "no_tax": no_tax }] });
        call(&app, "sale.check", form)
    };
    let got = ask("excluded", false);
    assert_eq!((&got["lines"][0]["price"], &got["lines"][0]["from"], &got["supply"]), (&json!(won(9000)), &json!({ "kind": "base", "rate": 1000 }), &json!(630_000)));
    assert_eq!((&ask("included", false)["lines"][0]["price"], &ask("included", true)["lines"][0]["price"]), (&json!(won(9900)), &json!(won(9000))));

    let at = |date: &str, price: i64, qty: i64| sell(&app, c, date, json!([{ "item_id": i, "qty": qty, "price": won(price), "by": "hand" }]));
    at("2026-12-01", 8000, 1000);
    let newest = at("2026-12-24", 8500, 1000);
    at("2026-12-10", 8200, 1000);
    at("2026-12-25", 1, -1000);
    let got = ask("excluded", false);
    assert_eq!((&got["lines"][0]["price"], &got["lines"][0]["from"]), (&json!(won(8500)), &json!({ "kind": "last", "date": "2026-12-24" })));
    assert_eq!(ask("included", false)["lines"][0]["from"]["kind"], json!("base"));
    let own = call(&app, "sale.check", json!({ "id": newest, "lines": [{ "item_id": i, "qty": 1000, "by": "auto" }] }));
    assert_eq!(own["lines"][0]["price"], json!(won(8200)));

    let bare = item(&app, "끈", None);
    let form = json!({ "customer_id": c, "date": TODAY, "lines": [{ "item_id": bare, "qty": 1000, "by": "auto" }] });
    assert_eq!(call(&app, "sale.check", form.clone())["lines"][0]["from"]["kind"], json!("none"));
    assert_eq!(wrong(&app, "sale.save", form, "line.0.price"), "bad.price");

    let other = customer(&app, json!({ "name": "B" }));
    sell(&app, other, "2026-12-02", json!([{ "item_id": i, "qty": 1000, "price": won(9500), "by": "hand" }]));
    let seen = call(&app, "price.history", json!({ "customer_id": c, "item_id": i }));
    let prices = |k: &str| seen[k].as_array().unwrap().iter().map(|p| p["price"].as_i64().unwrap() / won(1)).collect::<Vec<_>>();
    assert_eq!((prices("here"), prices("others")), (vec![8500, 8200, 8000], vec![9500]));
    assert_eq!((&seen["here"][0]["number"], &seen["others"][0]["customer"]), (&json!("2026-12-24-1"), &json!("B")));
}

#[test]
fn due_days() {
    let d = |s: &str| day::read(s).unwrap();
    assert_eq!(day::due(d("2026-12-09"), "next_month_end", 0), d("2027-01-31"));
    assert_eq!(day::due(d("2027-01-31"), "next_month_end", 0), d("2027-02-28"));
    assert_eq!(day::due(d("2023-06-22"), "days", 90), d("2023-09-20"));
}

#[test]
fn overdue_starts_the_day_after() {
    let app = ko();
    flat(&app);
    let c = customer(&app, json!({ "name": "A", "term": { "kind": "days", "days": 90 } }));
    sell(&app, c, "2023-06-22", json!([line("x", 1, 4_175_400)]));
    sell(&app, c, "2023-08-01", json!([line("x", 1, 1_000_000)]));
    pay(&app, c, "2023-08-10", 1_140_400);
    set_day(&app, "2023-09-20");
    assert_eq!(named(&app, "customers", "A")["overdue"], json!(0));
    set_day(&app, "2023-09-21");
    let a = named(&app, "customers", "A");
    assert_eq!((&a["overdue"], &a["overdue_days"], &a["balance"]), (&json!(3_035_000), &json!(1), &json!(4_035_000)));
}

#[test]
fn ledger_order_and_carry() {
    let app = ko();
    flat(&app);
    let c = customer(&app, json!({ "name": "A", "opening": 7_605_200, "opening_date": "2026-01-01" }));
    sell(&app, c, "2026-02-01", json!([line("x", 1, 40_000)]));
    // Typed before the sales of its day, and still counted after them.
    pay(&app, c, "2026-02-02", 7_645_200);
    for (date, amount) in [("2026-02-03", 1_650_000), ("2026-02-04", 825_000), ("2026-02-05", 33_000), ("2026-02-05", 38_500)] {
        sell(&app, c, date, json!([line("x", 1, amount)]));
    }
    let balances = |v: &Value| v["rows"].as_array().unwrap().iter().map(|r| r["balance"].as_i64().unwrap()).collect::<Vec<_>>();
    let all = call(&app, "ledger", json!({ "customer_id": c }));
    assert_eq!(balances(&all), [7_605_200, 7_645_200, 0, 1_650_000, 2_475_000, 2_508_000, 2_546_500]);
    assert_eq!((&all["carry"], &all["end"], &all["rows"][0]["kind"]), (&json!(0), &json!(2_546_500), &json!("opening")));
    let part = call(&app, "ledger", json!({ "customer_id": c, "from": "2026-02-04", "to": "2026-02-04" }));
    assert_eq!((&part["carry"], balances(&part), &part["sale"], &part["end"]), (&json!(1_650_000), vec![2_475_000], &json!(825_000), &json!(2_475_000)));
    pay(&app, c, "2026-02-03", 1000);
    let kinds: Vec<Value> = call(&app, "ledger", json!({ "customer_id": c, "from": "2026-02-03", "to": "2026-02-03" }))["rows"].as_array().unwrap().iter().map(|r| r["kind"].clone()).collect();
    assert_eq!(kinds, ["sale", "payment"]);
}

#[test]
fn money_fills_the_oldest_first() {
    let app = ko();
    flat(&app);
    let c = customer(&app, json!({ "name": "A", "opening": 100, "opening_date": "2026-10-01" }));
    let (one, two) = (sell(&app, c, "2026-11-01", json!([line("x", 1, 1000)])), sell(&app, c, "2026-12-01", json!([line("x", 1, 500)])));
    let state = |id: i64| {
        let s = sale(&app, id);
        (s["sale"]["paid"]["state"].as_str().unwrap().to_string(), s["sale"]["paid"]["left"].as_i64().unwrap())
    };
    let linked = call(&app, "payment.save", json!({ "customer_id": c, "date": "2026-12-10", "amount": 600, "sale_id": two }))["id"].clone();
    // 500 stay with the sale it was meant for, 100 go to what is oldest.
    assert_eq!((state(one), state(two)), (("open".into(), 1000), ("paid".into(), 0)));
    pay(&app, c, "2026-12-12", 300);
    assert_eq!(state(one), ("part".into(), 700));
    assert_eq!(sale(&app, one)["filled_by"][0]["amount"], json!(300));
    assert_eq!(sale(&app, two)["filled_by"], json!([{ "payment_id": linked, "date": "2026-12-10", "amount": 500, "method": "bank" }]));
    let owed = call(&app, "payment.check", json!({ "customer_id": c, "date": TODAY, "amount": 900 }));
    assert_eq!((&owed["balance"], &owed["after"], &owed["prepaid"], owed["open"].as_array().unwrap().len()), (&json!(700), &json!(-200), &json!(200), 1));
    pay(&app, c, TODAY, 900);
    let top = call(&app, "state", json!({}))["top"].clone();
    assert_eq!((&top["receivable"], &top["prepaid"]), (&json!(0), &json!(200)));
    let next = sell(&app, c, TODAY, json!([line("x", 1, 1000)]));
    assert_eq!(state(next), ("part".into(), 800));
}

#[test]
fn refunds() {
    let app = ko();
    flat(&app);
    let c = customer(&app, json!({ "name": "A" }));
    let id = sell(&app, c, "2026-12-01", json!([line("x", 1, 1000)]));
    pay(&app, c, "2026-12-02", 700);
    pay(&app, c, "2026-12-03", 300);
    pay(&app, c, "2026-12-04", -400);
    // What was given back comes off the latest payment first.
    let got = sale(&app, id);
    assert_eq!((&got["sale"]["paid"]["left"], got["filled_by"].as_array().unwrap().len(), &got["filled_by"][0]["amount"]), (&json!(400), 1, &json!(600)));
    pay(&app, c, "2026-12-05", -900);
    let a = call(&app, "ledger", json!({ "customer_id": c }));
    let refund = &a["open"][1];
    assert_eq!((&refund["kind"], &refund["left"], &refund["due"], &refund["overdue_days"]), (&json!("refund"), &json!(300), &json!("2026-12-05"), &json!(24)));
    assert_eq!((&a["customer"]["balance"], &a["customer"]["overdue"]), (&json!(1300), &json!(300)));
}

#[test]
fn left_less_prepaid_is_the_balance() {
    let app = ko();
    flat(&app);
    let c = customer(&app, json!({ "name": "A", "opening": -250, "opening_date": "2026-01-01" }));
    let mut seed = 7_i64;
    let mut roll = |n: i64| {
        seed = (seed * 48271) % 2_147_483_647;
        seed % n
    };
    let mut sold = vec![];
    for _ in 0..60 {
        let date = format!("2026-{:02}-{:02}", roll(12) + 1, roll(28) + 1);
        let link = (roll(3) == 0 && !sold.is_empty()).then(|| sold[roll(sold.len() as i64) as usize]);
        match roll(4) {
            0 | 1 => sold.push(sell(&app, c, &date, json!([line("x", 1, roll(900) + 1)]))),
            2 => {
                call(&app, "sale.save", json!({ "customer_id": c, "date": date, "origin_id": link, "lines": [line("x", -1, roll(300) + 1)] }));
            }
            _ => {
                call(&app, "payment.save", json!({ "customer_id": c, "date": date, "amount": roll(1500) - 500, "sale_id": link }));
            }
        }
        let shown = call(&app, "ledger", json!({ "customer_id": c }));
        let left: i64 = shown["open"].as_array().unwrap().iter().map(|o| o["left"].as_i64().unwrap()).sum();
        let balance = app.read(None, |cx| crate::owed::balance(cx, c)).unwrap();
        let book = app.read(None, |cx| crate::owed::book(cx, c, None)).unwrap();
        assert_eq!((left - book.prepaid, book.balance, &shown["end"]), (balance, balance, &json!(balance)));
    }
}

#[test]
fn limit() {
    let app = ko();
    flat(&app);
    let c = customer(&app, json!({ "name": "A", "limit": 1_000_000 }));
    let form = |amount: i64| json!({ "customer_id": c, "date": TODAY, "lines": [line("x", 1, amount)] });
    assert_eq!(call(&app, "sale.save", form(5_000_000)), json!({ "over": 4_000_000 }));
    assert_eq!(call(&app, "sales.list", json!({}))["count"], json!(0));
    let id = sell(&app, c, TODAY, json!([line("x", 1, 5_000_000)]));
    pay(&app, c, TODAY, 4_500_000);
    let shown = call(&app, "ledger", json!({ "customer_id": c }));
    assert_eq!((&shown["customer"]["balance"], &shown["room"]), (&json!(500_000), &json!(500_000)));
    assert_eq!(call(&app, "sale.check", form(500_000))["over"], json!(0));
    assert_eq!(call(&app, "sale.check", form(500_001))["over"], json!(1));
    // Over already, but this change makes it less.
    customer(&app, json!({ "id": c, "limit": 100_000 }));
    assert_eq!(call(&app, "sale.check", json!({ "id": id, "lines": [line("x", 1, 4_900_000)] }))["over"], json!(0));
    assert_eq!(call(&app, "sale.check", json!({ "id": id, "lines": [line("x", 1, 5_100_000)] }))["over"], json!(500_000));
}

#[test]
fn returns() {
    let app = ko();
    let c = customer(&app, json!({ "name": "A" }));
    let id = sell(&app, c, "2026-12-01", json!([line("컵", 10, 105), line("끈", 1, 105)]));
    // The rate of the day it was sold takes back what was sold.
    call(&app, "settings.save", json!({ "tax_rate": 2000 }));
    let mut form = call(&app, "sale.form", json!({ "as": "return", "id": id }));
    assert_eq!((&form["origin_id"], &form["date"], &form["lines"][0]["qty"]), (&json!(id), &json!(TODAY), &json!(-10_000)));
    assert_eq!(call(&app, "sale.check", form.clone())["return_over"], json!([]));
    let back = call(&app, "sale.save", form.clone())["id"].as_i64().unwrap();
    let got = sale(&app, id);
    assert_eq!((&got["returns"][0]["id"], &got["sale"]["paid"]["left"], &got["filled_other"]), (&json!(back), &json!(0), &got["sale"]["total"]));
    let got = sale(&app, back);
    assert_eq!((&got["sale"]["paid"]["state"], &got["sale"]["is_return"], &got["sale"]["origin"]["number"], &got["after"]), (&json!("return"), &json!(true), &json!("2026-12-01-1"), &json!(0)));
    form["lines"][0]["qty"] = json!(-1000);
    form["lines"].as_array_mut().unwrap().pop();
    assert_eq!(call(&app, "sale.check", form)["return_over"], json!(["컵"]));

    let going = call(&app, "sale.delete_check", json!({ "ids": [id] }));
    assert_eq!((&going["returns"], &going["customers"][0]["before"], &going["customers"][0]["after"]), (&json!(1), &json!(0), &json!(-1271)));
    call(&app, "sale.delete", json!({ "ids": [id] }));
    let got = sale(&app, back);
    assert_eq!((&got["sale"]["origin"], &got["sale"]["is_return"]), (&json!(null), &json!(true)));
    assert_eq!(call(&app, "sales.list", json!({ "status": "return" }))["count"], json!(1));
}

#[test]
fn numbers_are_not_given_twice() {
    let app = ko();
    let c = customer(&app, json!({ "name": "A" }));
    let one = |date: &str| call(&app, "sale.save", json!({ "customer_id": c, "date": date, "lines": [line("x", 1, 1)] }));
    let (a, b) = (one(TODAY), one(TODAY));
    assert_eq!((&a["number"], &b["number"]), (&json!("2026-12-29-1"), &json!("2026-12-29-2")));
    call(&app, "sale.delete", json!({ "ids": [b["id"]] }));
    assert_eq!(one(TODAY)["number"], json!("2026-12-29-3"));
    assert_eq!(call(&app, "sale.save", json!({ "id": a["id"], "memo": "m" }))["number"], a["number"]);
    assert_eq!(call(&app, "sale.save", json!({ "id": a["id"], "date": "2026-12-28" }))["number"], json!("2026-12-28-1"));
    assert_eq!(call(&app, "sale.save", json!({ "id": a["id"], "date": TODAY }))["number"], json!("2026-12-29-4"));
}

#[test]
fn opening() {
    let app = ko();
    flat(&app);
    let c = customer(&app, json!({ "name": "A", "opening": 1_100_000, "opening_date": "2026-09-20" }));
    sell(&app, c, "2026-09-20", json!([line("x", 1, 110_000)]));
    pay(&app, c, "2026-09-21", 150_000);
    let a = named(&app, "customers", "A");
    assert_eq!((&a["balance"], &a["overdue"], &a["deals"]), (&json!(1_060_000), &json!(1_060_000), &json!(2)));
    let early = json!({ "customer_id": c, "date": "2026-09-19", "amount": 1, "lines": [line("x", 1, 1)] });
    for name in ["sale.save", "payment.save"] {
        assert_eq!(call(&app, name, early.clone())["wrong"]["date"], json!({ "key": "bad.date_opening", "vars": { "date": "2026-09-20" } }));
    }
    let save = |args: Value, field: &str| wrong(&app, "customer.save", args, field);
    assert_eq!(save(json!({ "id": c, "opening_date": "2026-09-21" }), "opening_date"), "bad.opening_after");
    assert_eq!(save(json!({ "id": c, "opening_date": "" }), "opening_date"), "bad.opening_date");
    assert_eq!(save(json!({ "id": c, "opening_date": "2026-12-30" }), "opening_date"), "bad.date_late");
    customer(&app, json!({ "id": c, "opening": -50_000 }));
    let b = named(&app, "customers", "A");
    assert_eq!((&b["balance"], &b["opening_date"]), (&json!(-90_000), &json!("2026-09-20")));
    customer(&app, json!({ "id": c, "opening": null }));
    let b = named(&app, "customers", "A");
    assert_eq!((&b["balance"], &b["opening_date"]), (&json!(-40_000), &json!(null)));
}

#[test]
fn same_names() {
    assert_eq!(customers::key("(주)달팽이 카페"), customers::key("달팽이카페"));
    assert_eq!((customers::key("㈜ Snail-Cafe."), customers::key("주식회사 달팽이")), ("snailcafe".into(), "달팽이".into()));
    assert_ne!(items::key("생수 1.5L", ""), items::key("생수 15L", ""));
    assert_eq!(items::key("종이 컵", "1,000 개"), items::key("종이컵", "1,000개"));

    let app = ko();
    let a = customer(&app, json!({ "name": "달팽이 카페", "payers": ["한달팽", "한 달팽"] }));
    assert_eq!(named(&app, "customers", "달팽이 카페")["payers"], json!(["한달팽"]));
    let save = |args: Value, field: &str| wrong(&app, "customer.save", args, field);
    assert_eq!(save(json!({ "name": "㈜달팽이카페" }), "name"), "bad.name_same");
    assert_eq!(save(json!({ "name": "B", "payers": ["한달팽"] }), "payers"), "bad.payer_taken");
    assert_eq!(customer(&app, json!({ "id": a, "name": "달팽이카페" })), a);
    let form = json!({ "customer_name": "달팽이 카페", "date": TODAY, "lines": [line("x", 1, 1)] });
    assert_eq!(wrong(&app, "sale.save", form, "customer"), "bad.name_same");
    item(&app, "컵", None);
    assert_eq!(wrong(&app, "item.save", json!({ "name": "컵 " }), "name"), "bad.name_same");
}

#[test]
fn makes_customer_and_items_while_selling() {
    let app = ko();
    let new = |name: &str| json!({ "name": name, "unit": "박스", "qty": 1000, "price": won(5), "by": "hand", "new_item": true });
    let form = json!({ "customer_name": "새 거래처", "date": TODAY, "lines": [new("컵"), new("컵"), line("그냥", 1, 1)] });
    let out = call(&app, "sale.save", form.clone());
    let got = sale(&app, out["id"].as_i64().unwrap());
    let ids: Vec<&Value> = got["sale"]["lines"].as_array().unwrap().iter().map(|l| &l["item_id"]).collect();
    assert!(ids[0].is_i64() && ids[0] == ids[1] && ids[2].is_null());
    let cup = named(&app, "items", "컵");
    assert_eq!((&cup["price"], &cup["unit"], &cup["deals"]), (&json!(null), &json!("박스"), &json!(1)));

    // One wrong line, and nothing of the form is kept.
    let mut bad = form;
    bad["customer_name"] = json!("또 다른 곳");
    bad["lines"] = json!([new("새것"), line("x", 0, 1)]);
    assert_eq!(wrong(&app, "sale.save", bad, "line.1.qty"), "bad.qty");
    let state = call(&app, "state", json!({}));
    assert_eq!((state["customers"].as_array().unwrap().len(), state["items"].as_array().unwrap().len()), (1, 1));
}

#[test]
fn says_what_is_wrong() {
    let app = ko();
    let c = customer(&app, json!({ "name": "A" }));
    let other = customer(&app, json!({ "name": "B" }));
    let theirs = sell(&app, other, TODAY, json!([line("x", 1, 1)]));
    let base = json!({ "customer_id": c, "date": TODAY, "amount": 1, "lines": [line("x", 1, 1)] });
    let with = |field: &str, v: Value| {
        let mut f = base.clone();
        f[field] = v;
        f
    };
    let many: Vec<Value> = (0..51).map(|_| line("x", 1, 1)).collect();
    for (args, field, key) in [
        (with("customer_id", json!(null)), "customer", "bad.customer"),
        (with("date", json!("2026-02-30")), "date", "bad.date"),
        (with("date", json!("2026-12-30")), "date", "bad.date_late"),
        (with("due", json!("2026-12-28")), "due", "bad.due"),
        (with("lines", json!([])), "lines", "bad.lines"),
        (with("lines", json!(many)), "lines", "bad.lines_many"),
        (with("lines", json!([line("", 1, 1)])), "line.0.name", "bad.line_name"),
        (with("lines", json!([line("x", -1, -1)])), "line.0.price", "bad.both_minus"),
        (with("lines", json!([line("x", 1000, 1_000_000_000_000)])), "line.0.price", "bad.too_big"),
        (with("memo", json!("가".repeat(501))), "memo", "bad.too_long"),
    ] {
        assert_eq!(wrong(&app, "sale.save", args, field), key);
    }
    for (args, field, key) in [(with("amount", json!(0)), "amount", "bad.amount"), (with("method", json!("gold")), "method", "bad.method"), (with("sale_id", json!(theirs)), "sale_id", "bad.sale"), (json!({ "date": TODAY, "amount": 1 }), "customer_id", "bad.customer")] {
        assert_eq!(wrong(&app, "payment.save", args, field), key);
    }
    for (args, field, key) in [
        (json!({ "name": "" }), "name", "bad.required"),
        (json!({ "name": "가".repeat(81) }), "name", "bad.too_long"),
        (json!({ "name": "C", "term": { "kind": "days", "days": 366 } }), "term", "bad.term_days"),
        (json!({ "name": "C", "limit": 0 }), "limit", "bad.limit"),
        (json!({ "name": "C", "discount": 10_001 }), "discount", "bad.percent"),
        (json!({ "name": "C", "opening": 1 }), "opening_date", "bad.opening_date"),
        (json!({ "name": "C", "payers": (0..11).map(|n| n.to_string()).collect::<Vec<_>>() }), "payers", "bad.payers_many"),
    ] {
        assert_eq!(wrong(&app, "customer.save", args, field), key);
    }
    assert_eq!(wrong(&app, "settings.save", json!({ "tax_rate": 3001 }), "tax_rate"), "bad.tax_rate");
    assert_eq!(fail(&app, "sale.get", json!({ "id": 99 })), "error.gone");
    assert_eq!(fail(&app, "payment.get", json!({ "id": 99 })), "error.gone");
}

#[test]
fn changing_a_sale() {
    let app = ko();
    let (a, b) = (customer(&app, json!({ "name": "A" })), customer(&app, json!({ "name": "B" })));
    let id = sell(&app, a, "2026-12-01", json!([line("x", 1, 1000)]));
    let p = call(&app, "payment.save", json!({ "customer_id": a, "date": TODAY, "amount": 1100, "sale_id": id }))["id"].clone();
    call(&app, "settings.save", json!({ "tax_rate": 0 }));
    customer(&app, json!({ "id": a, "term": { "kind": "days", "days": 1 } }));
    // The rate and the due day are those of the day it was written.
    let kept = call(&app, "sale.check", json!({ "id": id }));
    assert_eq!((&kept["total"], &kept["due"], &kept["balance"], &kept["after"]), (&json!(1100), &json!("2026-12-31"), &json!(0), &json!(0)));
    assert_eq!(sale(&app, id)["linked_payments"], json!(1));
    call(&app, "sale.save", json!({ "id": id, "customer_id": b }));
    assert_eq!(call(&app, "payment.get", json!({ "id": p }))["sale_id"], json!(null));
    assert_eq!((&named(&app, "customers", "A")["balance"], &named(&app, "customers", "B")["balance"]), (&json!(-1100), &json!(1100)));

    let out = call(&app, "payment.save", json!({ "id": p, "amount": 100 }));
    assert_eq!((&out["before"], &out["after"]), (&json!(-1100), &json!(-100)));
    assert_eq!(call(&app, "payment.check", json!({ "customer_id": a, "date": TODAY, "amount": 100 }))["same"], json!(true));
    let going = call(&app, "payment.delete_check", json!({ "ids": [p] }));
    assert_eq!(going["customers"][0]["after"], json!(0));
    assert_eq!(call(&app, "payment.delete", json!({ "ids": [p] })), json!({ "n": 1 }));
}

#[test]
fn hides_and_deletes() {
    let app = ko();
    let (c, i) = (customer(&app, json!({ "name": "A" })), item(&app, "컵", Some(1)));
    sell(&app, c, TODAY, json!([{ "item_id": i, "qty": 1000, "by": "auto" }]));
    for (kind, id) in [("customer", c), ("item", i)] {
        assert_eq!(call(&app, &format!("{kind}.deals"), json!({ "id": id })), json!({ "deals": 1 }));
        assert_eq!(fail(&app, &format!("{kind}.delete"), json!({ "ids": [id] })), "error.in_use");
        call(&app, &format!("{kind}.hide"), json!({ "ids": [id], "on": true }));
    }
    assert_eq!((&named(&app, "customers", "A")["hidden"], &named(&app, "customers", "A")["balance"]), (&json!(true), &json!(1)));
    let spare = customer(&app, json!({ "name": "B" }));
    // One in use keeps the other from going too.
    assert_eq!(fail(&app, "customer.delete", json!({ "ids": [spare, c] })), "error.in_use");
    assert_eq!(call(&app, "customer.delete", json!({ "ids": [spare] })), json!({ "n": 1 }));
    assert_eq!(fail(&app, "customer.delete", json!({ "ids": [spare] })), "error.gone");
}

#[test]
fn finds_sales() {
    let app = sample();
    let count = |args: Value| call(&app, "sales.list", args)["count"].as_i64().unwrap();
    assert_eq!((count(json!({})), count(json!({ "status": "unpaid" })), count(json!({ "status": "overdue" })), count(json!({ "status": "return" }))), (13, 6, 2, 1));
    assert_eq!((count(json!({ "text": "달팽이카페" })), count(json!({ "text": "냅킨" })), count(json!({ "text": "2026-12-24-1" })), count(json!({ "text": "없는 말" }))), (4, 4, 1, 0));
    assert_eq!(count(json!({ "from": "2026-12-01", "to": "2026-12-31" })), 4);
    let page = call(&app, "sales.list", json!({ "limit": 2, "offset": 1 }));
    let rows = page["rows"].as_array().unwrap();
    assert_eq!((rows.len(), &rows[0]["date"], &page["total"]), (2, &json!("2026-12-20"), &json!(5_005_000)));
    let first = call(&app, "sales.list", json!({ "customer_id": named(&app, "customers", "초록지붕 공방")["id"] }))["rows"][0].clone();
    assert_eq!(first["paid"], json!({ "state": "part", "got": 300_000, "left": 383_100 }));
    assert_eq!((&first["title"], &first["more"], &first["overdue_days"]), (&json!("포장 상자"), &json!(1), &json!(18)));
}

fn check_owed(app: &Arc<App>, unit: i64) {
    let state = call(app, "state", json!({}));
    let mut got: Vec<(i64, i64, i64)> = state["customers"].as_array().unwrap().iter().map(|c| (c["balance"].as_i64().unwrap(), c["overdue"].as_i64().unwrap(), c["overdue_days"].as_i64().unwrap())).collect();
    got.sort();
    let want = [(165_000, 0, 0), (330_000, 0, 0), (383_100, 383_100, 18), (616_000, 0, 0), (765_600, 484_000, 3)];
    assert_eq!(got, want.map(|(b, o, d)| (b / unit, o / unit, d)));
    let top = &state["top"];
    assert_eq!((&top["receivable"], &top["overdue"], &top["overdue_customers"], &top["prepaid"]), (&json!(2_259_700 / unit), &json!(867_100 / unit), &json!(2), &json!(0)));
}

#[test]
fn sample_is_owed_the_same_on_any_day() {
    for today in [TODAY, "2027-01-01", "2027-03-31", "2028-02-29", "2026-07-15"] {
        let app = App::test("ko", today);
        assert_eq!(call(&app, "sample.load", json!({})), json!({ "added": 30 }));
        check_owed(&app, 1);
    }
}

#[test]
fn sample_in_every_language() {
    for lang in crate::LANGS {
        let app = App::test(lang, TODAY);
        call(&app, "sample.load", json!({}));
        check_owed(&app, if ["ko", "ja"].contains(&lang) { 1 } else { 10 });
        assert!(!call(&app, "sample.text", json!({}))["text"].as_str().unwrap().is_empty());
        let ids: Vec<Value> = call(&app, "sales.list", json!({}))["rows"].as_array().unwrap().iter().map(|r| r["id"].clone()).collect();
        call(&app, "statement", json!({ "ids": [ids[0]] }));
        for what in ["sales", "receivables", "report"] {
            call(&app, "export", json!({ "what": what }));
        }
        call(&app, "sample.clear", json!({}));
        assert_eq!(call(&app, "state", json!({}))["empty"], json!(true));
    }
}

#[test]
fn sample_text() {
    let app = sample();
    let text = call(&app, "sample.text", json!({}))["text"].as_str().unwrap().to_string();
    for part in ["[주문 대화방] 2026년 12월 29일", "솔방울 식당: ", "물결 서점: ", "12/29 10:12 입금 484,000원 달팽이카페", "12/29 11:30 출금 55,000원", "12/29 13:05 입금 165,000원 한노을"] {
        assert!(text.contains(part), "{part} is not in {text}");
    }
    assert!(!text.contains('{'));
}

/// What the text of the sample turns into once read and put in.
fn put_text_in(app: &Arc<App>) -> i64 {
    let id = |name: &str| named(app, "customers", name)["id"].as_i64().unwrap();
    let goods = |name: &str| named(app, "items", name)["id"].as_i64().unwrap();
    let auto = |name: &str, qty: i64| json!({ "item_id": goods(name), "qty": qty * 1000, "by": "auto" });
    let snail = sell(app, id("달팽이 카페"), TODAY, json!([auto("종이컵", 10), auto("냅킨", 3)]));
    let mut again = call(app, "sale.form", json!({ "as": "last", "customer_id": id("솔방울 식당") }));
    assert_eq!(call(app, "sale.save", again.clone()), json!({ "over": 232_000 }));
    again["allow_over"] = json!(true);
    call(app, "sale.save", again);
    pay(app, id("달팽이 카페"), TODAY, 484_000);
    pay(app, id("노을 꽃집"), TODAY, 165_000);
    snail
}

#[test]
fn sample_after_the_text() {
    let app = sample();
    let snail = put_text_in(&app);
    let got = sale(&app, snail);
    assert_eq!((&got["sale"]["supply"], &got["sale"]["total"], &got["before"], &got["after"]), (&json!(392_000), &json!(431_200), &json!(765_600), &json!(1_196_800)));
    let state = call(&app, "state", json!({}));
    let mut balances: Vec<i64> = state["customers"].as_array().unwrap().iter().map(|c| c["balance"].as_i64().unwrap()).collect();
    balances.sort();
    assert_eq!(balances, [0, 330_000, 383_100, 712_800, 1_232_000]);
    let top = &state["top"];
    assert_eq!((&top["receivable"], &top["overdue"], &top["overdue_customers"]), (&json!(2_657_900), &json!(383_100), &json!(1)));
    assert_eq!((&top["month"], &top["month_before"], &top["change"]), (&json!(2_218_000), &json!(1_481_000), &json!(498)));
    assert_eq!((&top["paid"], &top["adjusted"]), (&json!(484_000 + 165_000 + 300_000 + 462_000), &json!(0)));
}

#[test]
fn sample_report() {
    let app = sample();
    let ask = |args: Value| call(&app, "report", args);
    let now = ask(json!({ "period": "this_month", "group": "customer" }));
    assert_eq!((&now["supply"], &now["supply_before"], &now["change"]), (&json!(1_266_000), &json!(1_481_000), &json!(-145)));
    let months: Vec<(i64, bool)> = now["months"].as_array().unwrap().iter().map(|m| (m["supply"].as_i64().unwrap(), m["on"].as_bool().unwrap())).collect();
    assert_eq!(months, [(0, false), (0, false), (440_000, false), (1_363_000, false), (1_481_000, false), (1_266_000, true)]);

    let all = ask(json!({ "group": "customer", "split": "item" }));
    assert_eq!((&all["supply"], &all["returns"], &all["count"], &all["from"]), (&json!(4_110_000), &json!(-30_000), &json!(12), &json!("2026-10-01")));
    let rows = |v: &Value| v["rows"].as_array().unwrap().iter().map(|r| (r["name"].as_str().unwrap().to_string(), r["supply"].as_i64().unwrap())).collect::<Vec<_>>();
    let want = [("달팽이 카페", 1_080_000), ("솔방울 식당", 960_000), ("초록지붕 공방", 945_000), ("물결 서점", 720_000), ("노을 꽃집", 405_000)];
    assert_eq!(rows(&all), want.map(|(n, s)| (n.to_string(), s)));
    assert_eq!(all["rows"][0]["share"], json!(263));
    assert_eq!(all["rows"][0]["parts"][0]["qty"], json!(30_000));

    let goods = ask(json!({ "group": "item" }));
    let want = [("종이컵", 1_440_000, 45_000, "박스"), ("쇼핑백", 1_080_000, 73_000, "묶음"), ("포장 상자", 990_000, 60_000, "묶음"), ("냅킨", 600_000, 25_000, "박스")];
    let got: Vec<_> = goods["rows"].as_array().unwrap().iter().map(|r| (r["name"].as_str().unwrap(), r["supply"].as_i64().unwrap(), r["qty"].as_i64().unwrap(), r["unit"].as_str().unwrap())).collect();
    assert_eq!(got, want);
    // A row opens the sales it was counted from.
    for by in ["customer", "item", "day", "month"] {
        for row in ask(json!({ "group": by }))["rows"].as_array().unwrap() {
            assert_eq!(call(&app, "sales.list", row["filter"].clone())["count"], row["count"], "{row}");
        }
    }
}

#[test]
fn compares_with_the_days_before() {
    let span = |today: &str, args: Value| {
        let v = call(&App::test("ko", today), "report", args);
        [&v["from"], &v["to"], &v["before"]["from"], &v["before"]["to"]].map(|d| d.as_str().unwrap().to_string()).join(" ")
    };
    assert_eq!(span("2027-03-31", json!({ "period": "this_month" })), "2027-03-01 2027-03-31 2027-02-01 2027-02-28");
    assert_eq!(span(TODAY, json!({ "period": "last_month" })), "2026-11-01 2026-11-30 2026-10-01 2026-10-31");
    assert_eq!(span(TODAY, json!({ "period": "three_months" })), "2026-10-01 2026-12-29 2026-07-01 2026-09-29");
    assert_eq!(span("2028-02-29", json!({ "period": "year" })), "2028-01-01 2028-02-29 2027-01-01 2027-02-28");
    assert_eq!(span(TODAY, json!({ "period": "custom", "from": "2026-12-11", "to": "2027-05-05" })), "2026-12-11 2026-12-29 2026-11-22 2026-12-10");
    let app = ko();
    assert_eq!(call(&app, "report", json!({ "group": "item" }))["change"], json!(null));
}

#[test]
fn counts_lines_without_an_item_by_name() {
    let app = ko();
    let c = customer(&app, json!({ "name": "A" }));
    sell(&app, c, TODAY, json!([line("배송비", 1, 3000), line("배송비", 1, 2000), line("컵", 1, 100)]));
    let got = call(&app, "report", json!({ "group": "item" }));
    assert_eq!((&got["rows"][0]["name"], &got["rows"][0]["count"], &got["rows"][0]["qty"], &got["rows"][0]["filter"]["item_name"]), (&json!("배송비"), &json!(1), &json!(2000), &json!("배송비")));
}

#[test]
fn clears_the_sample() {
    let app = sample();
    assert_eq!(fail(&app, "sample.load", json!({})), "error.not_empty");
    put_text_in(&app);
    assert_eq!(call(&app, "sample.check", json!({})), json!({ "own": 4 }));
    let mine = customer(&app, json!({ "name": "내 거래처" }));
    let cup = named(&app, "items", "종이컵")["id"].clone();
    sell(&app, mine, TODAY, json!([{ "item_id": cup, "qty": 1000, "by": "auto" }]));
    call(&app, "settings.save", json!({ "us": { "name": "우리 가게" } }));
    call(&app, "sample.clear", json!({}));

    let state = call(&app, "state", json!({}));
    let names = |k: &str| state[k].as_array().unwrap().iter().map(|v| (v["name"].as_str().unwrap().to_string(), v["sample"].as_bool().unwrap())).collect::<Vec<_>>();
    assert_eq!((names("customers"), names("items")), (vec![("내 거래처".into(), false)], vec![("종이컵".into(), false)]));
    assert_eq!((&state["sample"], &state["top"]["receivable"]), (&json!({ "on": false, "own": 0 }), &json!(35_200)));
    assert_eq!((&state["prefs"]["us"]["name"], &state["prefs"]["us"]["account"]), (&json!("우리 가게"), &json!("")));
}

#[test]
fn clears_what_the_sample_text_made() {
    let app = sample();
    let mine = customer(&app, json!({ "name": "새 곳" }));
    let theirs = sell(&app, mine, TODAY, json!([line("x", 1, 1000)]));
    app.write(|cx| {
        cx.c.execute("INSERT INTO drafts (text, state, sample, at) VALUES ('', 'applied', 1, 0)", [])?;
        let draft = cx.c.last_insert_rowid();
        cx.c.execute("UPDATE sales SET draft_id = ?1 WHERE id = ?2", [draft, theirs])?;
        cx.c.execute("UPDATE customers SET draft_id = ?1 WHERE id = ?2", [draft, mine])?;
        Ok(())
    })
    .unwrap();
    assert_eq!(call(&app, "sample.check", json!({})), json!({ "own": 0 }));
    call(&app, "sample.clear", json!({}));
    assert_eq!(app.read(None, |cx| Ok(crate::db::count(cx.c, "SELECT (SELECT count(*) FROM customers) + (SELECT count(*) FROM drafts)", [])?)).unwrap(), 0);
}

#[test]
fn currency() {
    let app = ko();
    assert_eq!(call(&app, "state", json!({}))["currency_open"], json!(true));
    call(&app, "settings.save", json!({ "currency": "USD" }));
    let c = customer(&app, json!({ "name": "A", "limit": 5000 }));
    let state = call(&app, "state", json!({}));
    assert_eq!((&state["currency"], &state["places"], &state["currency_open"]), (&json!("USD"), &json!(2), &json!(false)));
    assert_eq!(wrong(&app, "settings.save", json!({ "currency": "KRW" }), "currency"), "bad.currency");
    let id = sell(&app, c, TODAY, json!([line("cup", 3, 1250)]));
    let text = call(&app, "statement", json!({ "ids": [id] }))["text"].as_str().unwrap().to_string();
    assert!(text.contains("41.25 USD") && text.contains("12.50 = 37.50"), "{text}");
    let made = call(&app, "export", json!({ "what": "sales" }))["text"].as_str().unwrap().to_string();
    assert!(made.contains(",12.50,") && made.contains(",41.25,"), "{made}");
    assert_eq!(call(&App::test("ja", TODAY), "state", json!({}))["currency"], json!("JPY"));
}

#[test]
fn statements() {
    let app = sample();
    let snail = put_text_in(&app);
    let one = call(&app, "statement", json!({ "ids": [snail] }));
    let (html, text) = (one["html"].as_str().unwrap(), one["text"].as_str().unwrap());
    for part in ["765,600원", "1,196,800원", "431,200원", "2027-01-28", "예시은행 000-000-000000", "예시포장"] {
        assert!(html.contains(part), "{part}");
    }
    for part in ["2026-12-29-1", "종이컵 10박스 × 32,000 = 320,000", "392,000원", "39,200원", "431,200원", "예시은행"] {
        assert!(text.contains(part), "{part} is not in {text}");
    }
    let name = one["customer"].as_str().unwrap();
    let list = call(&app, "sales.list", json!({ "customer_id": named(&app, "customers", name)["id"] }));
    let ids: Vec<&Value> = list["rows"].as_array().unwrap().iter().map(|r| &r["id"]).collect();
    let many = call(&app, "statement", json!({ "ids": ids }));
    assert_eq!((&many["count"], &many["date"], &many["total"]), (&json!(5), &json!(TODAY), &list["total"]));
    let html = many["html"].as_str().unwrap();
    assert!(many["number"].as_str().unwrap().contains("외 4건") && html.contains("712,800원") && html.contains("오늘 받을 돈") && !html.contains("앞 잔액"));
    let other = call(&app, "sales.list", json!({ "text": "물결 서점" }))["rows"][0]["id"].clone();
    assert_eq!(fail(&app, "statement", json!({ "ids": [snail, other] })), "error.same_customer");

    call(&app, "settings.save", json!({ "show": { "balance": false, "account": false, "due": false } }));
    let html = call(&app, "statement", json!({ "ids": [snail] }))["html"].as_str().unwrap().to_string();
    assert!(["앞 잔액", "예시은행", "결제 기한"].iter().all(|w| !html.contains(w)));
    let draft = call(&app, "statement.sample", json!({ "us": { "name": "새 상호" }, "show": { "balance": true }, "tax_mode": "included" }))["html"].as_str().unwrap().to_string();
    assert!(draft.contains("새 상호") && draft.contains("앞 잔액") && draft.contains("단가(부가세 포함)"));
}

#[test]
fn paper_holds_no_markup_of_others() {
    let app = ko();
    let evil = "<img src=x onerror=alert(1)>\"'&";
    let c = customer(&app, json!({ "name": evil, "address": evil, "reg_no": evil }));
    call(&app, "settings.save", json!({ "us": { "name": evil, "account": evil } }));
    let id = call(&app, "sale.save", json!({ "customer_id": c, "date": TODAY, "memo": evil, "lines": [{ "name": evil, "spec": evil, "unit": "<b>", "qty": 1000, "price": won(1), "note": evil }] }))["id"].clone();
    call(&app, "payment.save", json!({ "customer_id": c, "date": TODAY, "amount": 1, "payer": evil, "memo": evil }));
    let shown = call(&app, "statement", json!({ "ids": [id] }));
    let made = call(&app, "statement.file", json!({ "ids": [id] }));
    let ledger = call(&app, "ledger.file", json!({ "customer_id": c, "from": TODAY }));
    for html in [&shown["html"], &made["text"], &ledger["text"]] {
        let html = html.as_str().unwrap();
        assert!(!html.contains("<img") && !html.contains("<b>\"") && html.contains("&lt;img"));
    }
    assert!(["http:", "https:", "url("].iter().all(|w| !made["text"].as_str().unwrap().contains(w)));
}

#[test]
fn files() {
    let app = sample();
    let c = customer(&app, json!({ "name": "a/b:c" }));
    let id = sell(&app, c, TODAY, json!([line("=1+1", 1, 100), line("a,\"b\"", -1, 100), line("-x", 1, 5)]));
    let made = call(&app, "statement.file", json!({ "ids": [id] }));
    assert_eq!(made["name"], json!("거래명세서_a_b_c_2026-12-29-1.html"));
    let path = app.env().data.join(made["file"].as_str().unwrap());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), made["text"].as_str().unwrap());

    let csv = call(&app, "export", json!({ "what": "sales", "customer_id": c }));
    let text = csv["text"].as_str().unwrap();
    assert!(csv["name"].as_str().unwrap().ends_with(".csv") && text.starts_with('\u{feff}'));
    assert_eq!(text.lines().count(), 4);
    assert!(text.contains(",'=1+1,") && text.contains(",\"a,\"\"b\"\"\",") && text.contains(",-100,") && text.contains(",'-x,"));
    let owed = call(&app, "export", json!({ "what": "receivables" }))["text"].as_str().unwrap().to_string();
    assert!(owed.lines().nth(1).unwrap().starts_with("달팽이 카페,765600,484000,3,"), "{owed}");
    let snail = named(&app, "customers", "달팽이 카페")["id"].clone();
    let one = call(&app, "export", json!({ "what": "receivables", "customer_id": snail }))["text"].as_str().unwrap().to_string();
    assert!(one.lines().count() == 2 && one.contains("달팽이 카페"), "{one}");
    // Found as on the screen, also by what does not count when names are compared.
    call(&app, "sale.save", json!({ "customer_name": "주식회사 별", "date": TODAY, "tax_mode": "none", "lines": [line("별", 1, won(7))] }));
    let some = |text: &str| call(&app, "export", json!({ "what": "receivables", "text": text }))["text"].as_str().unwrap().lines().count() - 1;
    assert_eq!((some("주식회사"), some("달팽이카페"), some("없는 곳")), (1, 1, 0));
    let book = call(&app, "export", json!({ "what": "ledger", "customer_id": snail, "from": "2026-12-01" }))["text"].as_str().unwrap().to_string();
    assert!(book.contains("이월") && book.contains("765600"), "{book}");
    let sums = call(&app, "export", json!({ "what": "report", "group": "customer", "split": "item" }))["text"].as_str().unwrap().to_string();
    assert!(sums.contains("달팽이 카페,종이컵,3,30,박스,960000,96000,1056000,"), "{sums}");
    let twice = call(&app, "export", json!({ "what": "report", "group": "item", "split": "item" }))["text"].clone();
    assert_eq!(twice, call(&app, "export", json!({ "what": "report", "group": "item" }))["text"]);

    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(4000);
    std::fs::File::open(path.parent().unwrap()).unwrap().set_modified(old).unwrap();
    crate::files::sweep(&app.env().data);
    assert!(!path.exists() && app.env().data.join(csv["file"].as_str().unwrap()).exists());
}

#[test]
fn adjustments_stand_apart() {
    let app = ko();
    flat(&app);
    let c = customer(&app, json!({ "name": "A" }));
    sell(&app, c, TODAY, json!([line("x", 1, 1005)]));
    pay(&app, c, TODAY, 1000);
    call(&app, "payment.save", json!({ "customer_id": c, "date": TODAY, "amount": 5, "method": "adjust" }));
    let state = call(&app, "state", json!({}));
    assert_eq!((&state["top"]["paid"], &state["top"]["adjusted"], &state["top"]["receivable"]), (&json!(1000), &json!(5), &json!(0)));
    assert_eq!(state["customers"][0]["last_paid"], json!({ "date": TODAY, "amount": 1000 }));
}
