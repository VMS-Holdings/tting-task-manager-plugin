//! Documents, payments, customers and reports, by the examples of the plugin's description.
use crate::app::This;
use crate::{dates, docs, money, recurring, report, store};
use plugin_kit::rpc::Fault;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, db};
use std::sync::Arc;
use std::time::Instant;

fn app_in(lang: &str) -> Arc<App> {
    let app = App::test(This, env!("CARGO_MANIFEST_DIR"), lang);
    app.call("state", &json!({})).unwrap();
    app
}

fn app() -> Arc<App> {
    app_in("ko")
}

fn call(app: &App, method: &str, a: Value) -> Value {
    app.call(method, &a).unwrap_or_else(|e| panic!("{method} {a}: {e:?}"))
}

fn refused(app: &App, method: &str, a: Value) -> String {
    match app.call(method, &a) {
        Err(Fault(_, key)) => key,
        Ok(out) => panic!("{method} went through: {out}"),
    }
}

/// Every key of a problem, and each must have a text.
fn problems(app: &App, out: &Value) -> Vec<String> {
    out["problems"].as_array().into_iter().flatten().map(|p| {
        let key = p["key"].as_str().unwrap();
        assert_ne!(app.t(key, &[]), key);
        format!("{}:{key}", p["field"].as_str().unwrap())
    }).collect()
}

fn id(out: &Value) -> i64 {
    assert_eq!(out["ok"], true, "{out}");
    out["id"].as_i64().unwrap()
}

fn day(plus: i64) -> String {
    dates::text(dates::plus(dates::today(), plus))
}

fn customer(app: &App, name: &str) -> i64 {
    id(&call(app, "customers.save", json!({ "customer": { "display": name } })))
}

fn line(name: &str, qty: &str, price: &str) -> Value {
    json!({ "name": name, "qty": qty, "price": price })
}

fn draft(kind: &str, customer: i64, date: &str, due: &str, lines: Value) -> Value {
    json!({ "kind": kind, "customer": customer, "date": date, "due": due, "terms": "own", "lines": lines })
}

fn save(app: &App, doc: Value) -> i64 {
    id(&call(app, "docs.save", json!({ "doc": doc })))
}

/// An invoice that was sent, with one line and no tax.
fn invoice(app: &App, customer: i64, date: &str, due: &str, amount: i64) -> i64 {
    let id = save(app, draft("invoice", customer, date, due, json!([line("A", "1", &amount.to_string())])));
    call(app, "docs.status", json!({ "ids": [id], "to": "sent" }));
    id
}

fn pay(app: &App, customer: i64, date: &str, amount: i64, allocs: Value) -> i64 {
    id(&call(app, "pays.save", json!({ "payment": { "customer": customer, "amount": amount.to_string(), "date": date, "allocs": allocs } })))
}

fn doc(app: &App, id: i64) -> Value {
    call(app, "docs.get", json!({ "id": id }))
}

fn status(app: &App, id: i64) -> String {
    doc(app, id)["status"].as_str().unwrap().to_string()
}

fn at(day: &str) -> chrono::NaiveDate {
    dates::parse(day).unwrap()
}

fn vat(app: &App) -> i64 {
    call(app, "state", json!({}))["taxes"][0]["id"].as_i64().unwrap()
}

#[test]
fn the_sample_has_every_state_and_goes_away_whole() {
    let app = app();
    assert_eq!(call(&app, "state", json!({}))["sample_ok"], true);
    call(&app, "sample.load", json!({}));
    let state = call(&app, "state", json!({}));
    assert_eq!(state["counts"], json!({ "quote": 6, "delivery": 4, "invoice": 10, "recurring": 1, "payment": 6, "customer": 5, "item": 8 }));
    assert_eq!((state["sample"].clone(), state["settings"]["company"]["sample"].clone(), state["settings"]["currency"]["why"].clone()), (json!(true), json!(true), json!("prefs.currency_sample")));
    let states = |kind: &str| {
        let rows = call(&app, "docs.list", json!({ "kind": kind }));
        let mut found: Vec<String> = rows["rows"].as_array().unwrap().iter().map(|r| r["status"].as_str().unwrap().to_string()).collect();
        found.sort();
        found.dedup();
        found
    };
    assert_eq!(states("quote"), ["accepted", "declined", "draft", "expired", "invoiced", "sent"]);
    assert_eq!(states("delivery"), ["draft", "invoiced", "issued", "void"]);
    assert_eq!(states("invoice"), ["draft", "overdue", "paid", "partial", "sent", "void", "written_off"]);
    let summary = call(&app, "summary", json!({}));
    assert_eq!([&summary["overdue"], &summary["today"], &summary["soon"], &summary["credit"]], [&json!(5_478_000), &json!(3_080_000), &json!(2_940_000), &json!(417_403)]);
    let slow = call(&app, "todos", json!({}))["todo"][0].clone();
    assert_eq!([&slow["kind"], &slow["days"], &slow["more_days"], &slow["amount"]], [&json!("slower"), &json!(14), &json!(9), &json!(4_620_000)]);
    for text in ["request", "bank"] {
        let text = state["sample_texts"][text].as_str().unwrap();
        assert!(!text.is_empty() && !text.contains(['{', '}']), "{text}");
    }
    assert_eq!(refused(&app, "sample.load", json!({})), "error.sample_used");
    assert_eq!(call(&app, "sample.clear", json!({}))["kept"], 0);
    let state = call(&app, "state", json!({}));
    assert_eq!(state["counts"], json!({ "quote": 0, "delivery": 0, "invoice": 0, "recurring": 0, "payment": 0, "customer": 0, "item": 0 }));
    assert_eq!((state["settings"]["numbers"]["invoice"]["next"].clone(), state["sample_ok"].clone()), (json!(1), json!(true)));
}

#[test]
fn the_sample_works_in_every_language() {
    for (lang, code) in [("en", "USD"), ("ja", "JPY"), ("zh-Hans", "CNY"), ("es", "EUR"), ("fr", "EUR"), ("pt-BR", "BRL")] {
        let app = app_in(lang);
        call(&app, "sample.load", json!({}));
        let state = call(&app, "state", json!({}));
        assert_eq!((state["settings"]["currency"]["code"].clone(), state["counts"]["invoice"].clone()), (json!(code), json!(10)), "{lang}");
    }
}

#[test]
fn what_uses_the_sample_keeps_it() {
    let app = app();
    call(&app, "sample.load", json!({}));
    let rows = call(&app, "customers.list", json!({ "q": "" }))["rows"].clone();
    let mine = rows[0]["id"].as_i64().unwrap();
    let item = call(&app, "items.list", json!({}))["rows"][0]["id"].as_i64().unwrap();
    save(&app, draft("invoice", mine, &day(0), &day(0), json!([{ "item": item, "name": "x", "qty": "1", "price": "10" }])));
    let open = call(&app, "docs.list", json!({ "kind": "invoice", "view": "today" }))["rows"][0].clone();
    pay(&app, open["customer"].as_i64().unwrap(), &day(0), 100, json!({ open["id"].to_string(): "100" }));
    let held = open["id"].as_i64().unwrap();
    // The two customers, the item, the invoice that took money and what is written in it.
    let kept = call(&app, "sample.clear", json!({}))["kept"].as_i64().unwrap();
    assert!(kept >= 4, "{kept}");
    let state = call(&app, "state", json!({}));
    assert_eq!((state["sample"].clone(), state["counts"]["invoice"].clone(), state["counts"]["payment"].clone(), state["counts"]["quote"].clone()), (json!(false), json!(2), json!(1), json!(0)));
    assert_eq!((doc(&app, held)["paid"].clone(), state["settings"]["numbers"]["quote"]["next"].clone()), (json!(100), json!(1)));
}

#[test]
fn the_first_values_follow_the_country_then_the_language() {
    let first = |lang: &str, country: Option<&'static str>| {
        let app = App::test(This, env!("CARGO_MANIFEST_DIR"), lang);
        if let Some(country) = country {
            app.host.stand_in(move |_, _| Ok(json!({ "country": country })));
        }
        let state = app.call("state", &json!({})).unwrap();
        (state["settings"]["currency"]["code"].as_str().unwrap().to_string(), state["taxes"].as_array().unwrap().iter().map(|t| t["rate"].as_str().unwrap().to_string()).collect::<Vec<_>>(), state["settings"]["company"]["paper"].as_str().unwrap().to_string())
    };
    assert_eq!(first("ko", None), ("KRW".into(), vec!["10".into()], "A4".into()));
    assert_eq!(first("ko", Some("JP")), ("JPY".into(), vec!["10".into(), "8".into()], "A4".into()));
    assert_eq!(first("en", Some("US")), ("USD".into(), vec![], "letter".into()));
    assert_eq!(first("fr", None).0, "EUR");
}

#[test]
fn a_document_is_worked_out_as_the_description_says() {
    let app = app();
    let (who, tax) = (customer(&app, "A"), vat(&app));
    let calc = |more: Value| {
        let mut d = draft("invoice", who, "2026-12-29", "", json!([{ "name": "a", "qty": "12", "price": "4500" }, { "name": "b", "qty": "1", "price": "6186", "tax": tax }, { "name": "c", "qty": "1", "price": "9802", "tax": tax }]));
        for (k, v) in more.as_object().unwrap() {
            d[k] = v.clone();
        }
        call(&app, "docs.calc", json!({ "doc": d }))
    };
    let mut lines = calc(json!({}))["doc"]["lines"].clone();
    lines[0]["discount"] = json!("5");
    let by_line = calc(json!({ "lines": lines }));
    assert_eq!((by_line["doc"]["lines"][0]["amount"].clone(), by_line["doc"]["totals"]["total"].clone()), (json!(51_300), json!(68_887)));
    lines[0] = json!({ "name": "a", "qty": "1", "price": "51300" });
    for (when, tax, discount) in [("before", 1_439, 6_729), ("after", 1_599, 6_889)] {
        let out = calc(json!({ "lines": lines, "discount_place": "doc", "discount_when": when, "discount": "10" }));
        let t = &out["doc"]["totals"];
        assert_eq!([&t["tax"], &t["discount"], &t["total"]], [&json!(tax), &json!(discount), &json!(61_998)]);
    }
    let own = calc(json!({ "lines": lines, "tax_own": "1598" }));
    assert_eq!((own["doc"]["totals"]["total"].clone(), own["tax_reset"].clone()), (json!(68_886), json!(false)));
    let mut changed = own["doc"].clone();
    changed["lines"][1]["qty"] = json!("2");
    let reset = call(&app, "docs.calc", json!({ "doc": changed }));
    assert_eq!((reset["tax_reset"].clone(), reset["doc"]["tax_own"].clone(), reset["doc"]["totals"]["tax"].clone()), (json!(true), json!(""), json!(2_217)));
    let terms = |terms: &str| calc(json!({ "terms": terms }))["doc"]["due"].clone();
    assert_eq!([terms("15"), terms("now"), terms("month_end"), terms("next_month_end")], [json!("2027-01-13"), json!("2026-12-29"), json!("2026-12-31"), json!("2027-01-31")]);
    let sum = calc(json!({ "lines": [{ "name": "a", "qty": "2", "price": "4500*0.9" }, {}, { "part": true, "name": "h" }] }));
    assert_eq!((sum["doc"]["lines"][0]["price"].clone(), sum["doc"]["lines"].as_array().unwrap().len(), sum["problems"].clone()), (json!("4050"), 3, json!([])));
}

#[test]
fn wrong_values_are_named_and_never_break_it() {
    let app = app();
    let who = customer(&app, "A");
    let tried = |more: Value| {
        let mut d = draft("invoice", who, "2026-12-29", "2026-12-30", json!([line("a", "1", "100")]));
        for (k, v) in more.as_object().unwrap() {
            d[k] = v.clone();
        }
        let out = call(&app, "docs.save", json!({ "doc": d }));
        call(&app, "docs.calc", json!({ "doc": d }));
        problems(&app, &out)
    };
    assert_eq!(tried(json!({ "customer": null, "lines": [] })), ["customer:bad.need", "lines:bad.need_line"]);
    assert_eq!(tried(json!({ "due": "2026-12-28" })), ["due:bad.due_before"]);
    assert_eq!(tried(json!({ "date": "2026-02-30" })), ["date:bad.date"]);
    assert_eq!(tried(json!({ "adjust": "-101" })), ["total:bad.total_negative"]);
    assert_eq!(tried(json!({ "lines": [line("a", "", "")] })), ["qty:bad.need", "price:bad.need"]);
    assert_eq!(tried(json!({ "lines": [line("a", "1.23456", "-1")] })), ["qty:bad.decimals", "price:bad.price"]);
    assert_eq!(tried(json!({ "lines": [{ "name": "a", "qty": "-1", "price": "100", "discount_kind": "amount", "discount": "10" }, line("b", "5", "100")] })), ["discount:bad.discount_return"]);
    assert_eq!(tried(json!({ "lines": [line("a", "999999999", "899999999999999")] })), ["price:bad.total_top"]);
    assert_eq!(tried(json!({ "lines": (0..201).map(|n| line(&n.to_string(), "1", "1")).collect::<Vec<_>>() })), ["lines:bad.lines_many"]);
    assert_eq!(tried(json!({ "notes": "x".repeat(5001) })), ["notes:bad.long"]);
    for odd in [json!({ "lines": "x", "who": 3, "fields": [], "from": {}, "discount": {}, "round_to": -5 }), json!({ "lines": [null, 3, []], "totals": 1, "shipping": "9e99", "adjust": "1/0", "tax_own": "((((" })] {
        assert!(!tried(odd).is_empty());
    }
    assert_eq!(call(&app, "state", json!({}))["counts"]["invoice"], 0);
    assert_eq!(refused(&app, "docs.calc", json!({ "doc": { "kind": "x" } })), "bad.kind");
}

#[test]
fn a_price_list_leaves_the_prices_a_person_typed() {
    let app = app();
    let item = |name: &str, price: &str| id(&call(&app, "items.save", json!({ "item": { "name": name, "price": price } })));
    let (a, b) = (item("a", "12500"), item("b", "1000"));
    let percent = id(&call(&app, "prices.save", json!({ "list": { "name": "less", "mode": "percent", "percent": "-7" } })));
    let each = id(&call(&app, "prices.save", json!({ "list": { "name": "each", "mode": "items", "items": [{ "item": b, "price": "900" }] } })));
    let who = id(&call(&app, "customers.save", json!({ "customer": { "display": "A", "price_list": percent } })));
    let lines = call(&app, "docs.pick", json!({ "customer": who, "price_list": percent, "items": [{ "id": a, "qty": "2" }, { "id": b, "qty": "1" }] }))["lines"].clone();
    assert_eq!((lines[0]["price"].clone(), lines[0]["amount"].clone(), lines[1]["price"].clone()), (json!("11625"), json!(23_250), json!("930")));
    let mut d = call(&app, "docs.blank", json!({ "kind": "quote", "customer": who }));
    assert_eq!(d["price_list"], percent);
    d["lines"] = lines;
    d["lines"][0]["price_own"] = json!(true);
    let out = call(&app, "docs.prices", json!({ "doc": d, "price_list": each }));
    assert_eq!((out["changed"].clone(), out["doc"]["lines"][0]["price"].clone(), out["doc"]["lines"][1]["price"].clone()), (json!(1), json!("11625"), json!("900")));
    d["customer"] = json!(customer(&app, "B"));
    let moved = call(&app, "docs.calc", json!({ "doc": d }))["doc"].clone();
    assert_eq!((moved["who"]["name"].clone(), moved["price_list"].clone(), moved["lines"][1]["price"].clone()), (json!("B"), Value::Null, json!("1000")));
    let saved = save(&app, d);
    assert_eq!(call(&app, "prices.delete", json!({ "id": percent }))["customers"], 1);
    assert_eq!(doc(&app, saved)["lines"][0]["price"], "11625");
    assert_eq!(call(&app, "items.delete", json!({ "ids": [a] }))["used"], json!([a]));
}

#[test]
fn numbers_go_on_and_are_not_used_twice() {
    let app = app();
    let who = customer(&app, "A");
    let form = |number: &str, auto: bool| { let mut d = draft("invoice", who, &day(0), "", json!([line("a", "1", "1")])); d["number"] = json!(number); d["number_auto"] = json!(auto); json!({ "doc": d }) };
    assert_eq!(call(&app, "docs.blank", json!({ "kind": "invoice" }))["number"], "INV-0001");
    let first = call(&app, "docs.save", form("INV-0001", true));
    let second = call(&app, "docs.save", form("INV-0001", true));
    assert_eq!((second["number"].clone(), second["renumbered"].clone(), first["renumbered"].clone()), (json!("INV-0002"), json!(true), json!(false)));
    assert_eq!(problems(&app, &call(&app, "docs.save", form("INV-0002", false))), ["number:bad.number_used"]);
    assert_eq!(call(&app, "docs.save", form("INV-9999", false))["ok"], true);
    assert_eq!(call(&app, "docs.save", form("", true))["number"], "INV-10000");
    call(&app, "docs.delete", json!({ "ids": [second["id"]] }));
    call(&app, "settings.save", json!({ "patch": { "numbers": { "invoice": { "next": 1 } } } }));
    assert_eq!(call(&app, "docs.save", form("", true))["number"], "INV-0003");
    assert_eq!(call(&app, "docs.save", form("INV-0002", true))["renumbered"], true);
    call(&app, "settings.save", json!({ "patch": { "numbers": { "invoice": { "prefix": "A-" } } } }));
    let numbers = call(&app, "state", json!({}))["settings"]["numbers"].clone();
    assert_eq!((numbers["invoice"].clone(), numbers["quote"]["next"].clone()), (json!({ "prefix": "A-", "next": 5 }), json!(1)));
}

#[test]
fn a_quote_becomes_an_invoice() {
    let app = app();
    let who = customer(&app, "A");
    let quote = save(&app, draft("quote", who, &day(0), &day(5), json!([line("a", "2", "50")])));
    call(&app, "docs.status", json!({ "ids": [quote], "to": "accepted" }));
    let mut d = call(&app, "docs.blank", json!({ "kind": "invoice", "from": quote }));
    assert_eq!((d["totals"]["total"].clone(), d["billed"].clone(), d["who"]["name"].clone(), d["due"].clone()), (json!(100), Value::Null, json!("A"), json!(day(0))));
    d["number"] = json!("");
    let made = save(&app, d);
    assert_eq!(status(&app, quote), "invoiced");
    assert_eq!(call(&app, "docs.blank", json!({ "kind": "invoice", "from": quote }))["billed"], "INV-0001");
    call(&app, "docs.status", json!({ "ids": [made], "to": "void", "reason": "x" }));
    assert_eq!(status(&app, quote), "accepted");
    let copy = call(&app, "docs.blank", json!({ "kind": "quote", "copy": quote }));
    assert_eq!((copy["from"].clone(), copy["number"].clone(), copy["id"].clone()), (json!([]), json!("EST-0002"), Value::Null));
}

#[test]
fn delivery_notes_are_billed_together() {
    let app = app();
    let who = customer(&app, "A");
    let note = |more: Value| {
        let mut d = draft("delivery", who, &day(0), "", json!([line("a", "3", "100"), line("b", "-1", "100")]));
        for (k, v) in more.as_object().unwrap() {
            d[k] = v.clone();
        }
        let id = save(&app, d);
        call(&app, "docs.status", json!({ "ids": [id], "to": "issued" }));
        id
    };
    let (a, b) = (note(json!({ "discount_place": "doc", "discount_kind": "amount", "discount": "100" })), note(json!({ "shipping": "30" })));
    assert_eq!(call(&app, "docs.deliveries", json!({ "customer": who }))["rows"].as_array().unwrap().len(), 2);
    let d = call(&app, "docs.blank", json!({ "kind": "invoice", "customer": who, "deliveries": [a, b] }));
    assert_eq!((d["lines"].as_array().unwrap().len(), d["totals"]["total"].clone()), (6, json!(100 + 230)));
    assert_eq!(call(&app, "docs.calc", json!({ "doc": { "kind": "invoice", "customer": who, "from": [a], "lines": [] } }))["deliveries"], 1);
    save(&app, d);
    assert_eq!([status(&app, a), status(&app, b)], ["invoiced", "invoiced"]);
    assert!(call(&app, "docs.deliveries", json!({ "customer": who }))["rows"].as_array().unwrap().is_empty());
}

#[test]
fn an_invoice_with_money_on_it_is_held() {
    let app = app();
    let (who, other) = (customer(&app, "A"), customer(&app, "B"));
    let one = invoice(&app, who, &day(-3), &day(10), 1_000);
    let money = pay(&app, who, &day(0), 600, json!({ one.to_string(): "600" }));
    assert_eq!((status(&app, one), doc(&app, one)["left"].clone()), ("partial".into(), json!(400)));
    for to in ["draft", "void"] {
        assert_eq!(refused(&app, "docs.status", json!({ "ids": [one], "to": to, "reason": "x" })), "bad.paid_first");
    }
    let blocked = call(&app, "docs.delete", json!({ "ids": [one] }))["blocked"][0].clone();
    assert_eq!((blocked["number"].clone(), blocked["payments"][0]["id"].clone()), (json!("INV-0001"), json!(money)));
    let mut d = doc(&app, one);
    d["customer"] = json!(other);
    d["lines"][0]["price"] = json!("599");
    let out = call(&app, "docs.save", json!({ "doc": d }));
    assert_eq!((problems(&app, &out), out["payments"][0]["number"].clone()), (vec!["customer:bad.paid_customer".into(), "total:bad.paid_total".into()], json!("PAY-0001")));
    d["customer"] = json!(who);
    d["lines"][0]["price"] = json!("600");
    save(&app, d);
    assert_eq!(status(&app, one), "paid");
    let free = invoice(&app, who, &day(0), &day(0), 0);
    assert_eq!(status(&app, free), "paid");
}

#[test]
fn money_given_up_leaves_what_is_owed() {
    let app = app();
    let who = customer(&app, "A");
    let one = invoice(&app, who, &day(-20), &day(-10), 1_000);
    pay(&app, who, &day(-5), 300, json!({ one.to_string(): "300" }));
    assert_eq!(refused(&app, "docs.lose", json!({ "id": one, "reason": "" })), "bad.need_reason");
    call(&app, "docs.lose", json!({ "id": one, "date": day(0), "reason": "gone" }));
    let d = doc(&app, one);
    assert_eq!((d["status"].clone(), d["left"].clone(), d["lost"]["amount"].clone(), d["why"]["edit"].clone()), (json!("written_off"), json!(0), json!(700), json!("bad.lost_first")));
    assert_eq!(call(&app, "summary", json!({}))["receivable"], 0);
    assert_eq!(problems(&app, &call(&app, "docs.save", json!({ "doc": d }))), ["total:bad.lost_first"]);
    let undo = call(&app, "docs.unlose", json!({ "id": one }))["undo"].clone();
    assert_eq!((status(&app, one), call(&app, "summary", json!({}))["overdue"].clone()), ("overdue".into(), json!(700)));
    call(&app, "undo", json!({ "token": undo }));
    assert_eq!(status(&app, one), "written_off");
}

#[test]
fn a_payment_is_shared_out_from_the_oldest() {
    let app = app();
    let who = customer(&app, "A");
    let (a, b, c) = (invoice(&app, who, "2026-10-01", "2026-12-31", 48_674), invoice(&app, who, "2026-10-02", "2026-10-03", 767_007), invoice(&app, who, "2026-11-01", "2026-11-01", 49_791));
    let calc = |more: Value, how: &str| {
        let mut p = json!({ "customer": who, "date": day(0) });
        for (k, v) in more.as_object().unwrap() {
            p[k] = v.clone();
        }
        call(&app, "pays.calc", json!({ "payment": p, "how": how }))
    };
    let out = calc(json!({ "amount": "500000" }), "auto");
    assert_eq!((out["payment"]["allocs"].clone(), out["spread"].clone(), out["left"].clone()), (json!({ a.to_string(): "48674", b.to_string(): "451326" }), json!(true), json!(0)));
    assert_eq!(calc(json!({ "amount": "900000" }), "auto")["left"], 34_528);
    let full = calc(json!({}), "full");
    assert_eq!((full["amount"].clone(), full["payment"]["allocs"][c.to_string()].clone()), (json!(865_472), json!("49791")));
    assert_eq!(calc(json!({ "withheld": "5472" }), "full")["amount"], 860_000);
    let held = calc(json!({ "amount": "967000", "withheld": "33000", "fee": "500" }), "auto");
    assert_eq!([&held["bank"], &held["used"], &held["left"]], [&json!(966_500), &json!(865_472), &json!(134_528)]);
    let touched = call(&app, "pays.calc", json!({ "payment": { "customer": who, "amount": "10", "allocs": { c.to_string(): "20" } }, "how": "auto", "touched": true }));
    assert_eq!((touched["over"].clone(), problems(&app, &touched)), (json!(10), vec!["alloc:bad.alloc_over".to_string()]));
    let days = call(&app, "pays.calc", json!({ "payment": { "customer": who, "amount": "900000", "allocs": { a.to_string(): "1" } }, "how": "again", "from": "2026-10-02", "to": "2026-10-31" }));
    assert_eq!((days["open"].as_array().unwrap().len(), days["payment"]["allocs"].clone()), (1, json!({ b.to_string(): "767007" })));
    let only = call(&app, "pays.calc", json!({ "payment": { "customer": who, "amount": "60000" }, "how": "auto", "only": c }));
    assert_eq!((only["payment"]["allocs"].clone(), only["left"].clone()), (json!({ c.to_string(): "49791" }), json!(10_209)));
    let tried = |p: Value| { let mut p = p; p["customer"] = json!(who); p["date"] = json!(day(0)); problems(&app, &call(&app, "pays.save", json!({ "payment": p }))) };
    assert_eq!(tried(json!({ "amount": "0" })), ["amount:bad.amount"]);
    assert_eq!(tried(json!({ "amount": "100", "fee": "101" })), ["fee:bad.fee"]);
    assert_eq!(tried(json!({ "amount": "100", "withheld": "10" })), ["withheld:bad.withheld"]);
    assert_eq!(tried(json!({ "amount": "50000", "allocs": { a.to_string(): "48675" } })), ["alloc:bad.alloc_left"]);
}

#[test]
fn what_is_paid_ahead_can_be_used_and_given_back() {
    let app = app();
    let who = customer(&app, "A");
    let (a, b) = (invoice(&app, who, &day(-9), &day(9), 500_000), invoice(&app, who, &day(-8), &day(9), 300_000));
    let first = pay(&app, who, &day(-2), 917_403, json!({ a.to_string(): "500000" }));
    pay(&app, who, &day(-1), 1_000, json!({}));
    assert_eq!(doc(&app, b)["credit"], 418_403);
    assert_eq!(call(&app, "pays.list", json!({ "filter": { "kind": "credit" } }))["total"], 1);
    assert_eq!(refused(&app, "credits.use", json!({ "invoice": b, "amount": "300001" })), "bad.credit_over");
    call(&app, "credits.use", json!({ "invoice": b, "amount": "300000" }));
    let d = doc(&app, b);
    assert_eq!((d["status"].clone(), d["credit"].clone(), d["payments"][0]["payment"].clone(), d["payments"][0]["credit"].clone()), (json!("paid"), json!(118_403), json!(first), json!(true)));
    // Saving the payment again as it is keeps what was used from it.
    let p = call(&app, "pays.get", json!({ "id": first }));
    assert_eq!(call(&app, "pays.save", json!({ "payment": p }))["left"], 117_403);
    let alloc = doc(&app, b)["payments"][0].clone();
    assert_eq!(alloc["credit"], true);
    let undo = call(&app, "credits.back", json!({ "alloc": alloc["alloc"] }))["undo"].clone();
    assert_eq!(doc(&app, b)["left"], 300_000);
    call(&app, "undo", json!({ "token": undo }));
    assert_eq!(doc(&app, b)["left"], 0);
    assert_eq!(call(&app, "pays.effect", json!({ "ids": [first] }))["rows"].as_array().unwrap().len(), 2);
    call(&app, "pays.delete", json!({ "ids": [first] }));
    assert_eq!((doc(&app, a)["left"].clone(), doc(&app, b)["left"].clone()), (json!(500_000), json!(300_000)));
}

#[test]
fn a_draft_invoice_is_sent_when_it_is_paid() {
    let app = app();
    let who = customer(&app, "A");
    let one = save(&app, draft("invoice", who, &day(0), &day(0), json!([line("a", "1", "100")])));
    let blank = call(&app, "pays.blank", json!({ "invoice": one }));
    assert_eq!((blank["draft"].clone(), blank["payment"]["amount"].clone(), blank["open"][0]["left"].clone()), (json!(true), json!("100"), json!(100)));
    assert!(call(&app, "pays.blank", json!({ "customer": who }))["open"].as_array().unwrap().is_empty());
    assert_eq!(problems(&app, &call(&app, "pays.save", json!({ "payment": blank["payment"] }))), ["alloc:bad.draft"]);
    assert_eq!(status(&app, one), "draft");
    id(&call(&app, "pays.save", json!({ "payment": blank["payment"], "send_draft": true })));
    assert_eq!(status(&app, one), "paid");
}

#[test]
fn a_change_made_elsewhere_is_not_written_over() {
    let app = app();
    let who = customer(&app, "A");
    let one = invoice(&app, who, &day(0), &day(5), 100);
    let (mine, mut theirs) = (doc(&app, one), doc(&app, one));
    theirs["ref"] = json!("R");
    save(&app, theirs);
    call(&app, "docs.promise", json!({ "id": one, "date": day(3), "note": "" }));
    let out = call(&app, "docs.save", json!({ "doc": mine, "rev": mine["rev"] }));
    assert_eq!((out["ok"].clone(), out["conflict"].clone()), (json!(false), json!({ "changed": ["event.field.ref", "event.field.promise"], "gone": false })));
    id(&call(&app, "docs.save", json!({ "doc": mine, "rev": mine["rev"], "force": true })));
    assert_eq!(doc(&app, one)["ref"], "");
    call(&app, "docs.delete", json!({ "ids": [one] }));
    let gone = call(&app, "docs.save", json!({ "doc": mine, "rev": mine["rev"] }));
    assert_eq!(gone["conflict"]["gone"], true);
    let mut again = mine.clone();
    again["id"] = Value::Null;
    assert_eq!(call(&app, "docs.save", json!({ "doc": again }))["number"], mine["number"]);
    // The payment form saw another amount to come.
    let two = invoice(&app, who, &day(0), &day(5), 100);
    let form = json!({ "customer": who, "amount": "100", "date": day(0), "allocs": { two.to_string(): "100" } });
    pay(&app, who, &day(0), 30, json!({ two.to_string(): "30" }));
    let out = call(&app, "pays.save", json!({ "payment": form, "lefts": { two.to_string(): 100 } }));
    assert_eq!((out["ok"].clone(), out["changed"].clone(), problems(&app, &out)), (json!(false), json!([two]), vec!["alloc:bad.alloc_left".to_string()]));
}

#[test]
fn a_button_pressed_twice_saves_once() {
    let app = app();
    let a = json!({ "doc": draft("quote", customer(&app, "A"), &day(0), "", json!([line("a", "1", "1")])), "once": "k1" });
    assert_eq!(call(&app, "docs.save", a.clone()), call(&app, "docs.save", a));
    assert_eq!(call(&app, "state", json!({}))["counts"]["quote"], 1);
}

#[test]
fn several_are_changed_and_taken_back_together() {
    let app = app();
    let who = customer(&app, "A");
    let ids: Vec<i64> = (0..3).map(|_| save(&app, draft("invoice", who, &day(0), &day(5), json!([line("a", "1", "10")])))).collect();
    call(&app, "docs.status", json!({ "ids": [ids[0]], "to": "void", "reason": "x" }));
    let bulk = call(&app, "docs.bulk", json!({ "ids": ids, "field": "due", "value": day(9) }));
    assert_eq!((bulk["changed"].clone(), bulk["skipped"].clone(), doc(&app, ids[1])["due"].clone()), (json!(2), json!(1), json!(day(9))));
    call(&app, "undo", json!({ "token": bulk["undo"] }));
    assert_eq!(doc(&app, ids[1])["due"], day(5));
    let sent = call(&app, "docs.status", json!({ "ids": ids, "to": "sent" }));
    assert_eq!((sent["changed"].clone(), sent["skipped"].clone()), (json!(2), json!(1)));
    pay(&app, who, &day(0), 5, json!({ ids[2].to_string(): "5" }));
    assert_eq!(refused(&app, "undo", json!({ "token": sent["undo"] })), "error.undo_changed");
    assert_eq!(status(&app, ids[1]), "sent");
    let stale = call(&app, "docs.bulk", json!({ "ids": [ids[1], ids[2]], "field": "ref", "value": "x", "revs": { ids[1].to_string(): 1 } }));
    assert_eq!((stale["changed"].clone(), stale["skipped"].clone()), (json!(1), json!(1)));
}

#[test]
fn bank_lines_are_saved_together_or_not_at_all() {
    let app = app();
    let (who, other) = (customer(&app, "A"), customer(&app, "B"));
    let one = invoice(&app, who, &day(-5), &day(5), 1_000);
    let row = |n: i64, customer: Value, amount: &str, take: &str| json!({ "n": n, "customer": customer, "amount": amount, "date": day(0), "payer": "(주)에이", "learn": true, "allocs": [{ "invoice": one, "amount": take }] });
    let out = call(&app, "pays.batch", json!({ "rows": [row(0, json!(who), "400", "400"), row(4, json!(who), "700", "700")] }));
    assert_eq!((out["ok"].clone(), out["line"].clone(), out["key"].clone()), (json!(false), json!(4), json!("bad.alloc_left")));
    assert_eq!((doc(&app, one)["paid"].clone(), call(&app, "state", json!({}))["counts"]["payment"].clone()), (json!(0), json!(0)));
    assert_eq!(call(&app, "pays.batch", json!({ "rows": [row(2, Value::Null, "1", "1")] }))["key"], "bad.need_customer");
    let out = call(&app, "pays.batch", json!({ "rows": [row(0, json!(who), "400", "400"), row(1, json!(who), "700", "600")] }));
    assert_eq!((out["n"].clone(), status(&app, one)), (json!(2), "paid".into()));
    assert_eq!(call(&app, "customers.get", json!({ "id": who }))["payers"], json!(["(주)에이"]));
    assert_eq!(problems(&app, &call(&app, "customers.save", json!({ "customer": { "display": "C", "payers": ["에이 (주)"] } }))), ["payers:bad.payer_taken"]);
    call(&app, "undo", json!({ "token": out["undo"] }));
    let state = call(&app, "state", json!({}));
    assert_eq!((state["counts"]["payment"].clone(), doc(&app, one)["left"].clone(), call(&app, "customers.get", json!({ "id": who }))["payers"].clone()), (json!(0), json!(1_000), json!([])));
    assert_eq!(call(&app, "customers.delete", json!({ "ids": [who, other] })), json!({ "deleted": 1, "used": [who] }));
}

#[test]
fn days_decide_what_is_late() {
    let app = app();
    let who = customer(&app, "A");
    invoice(&app, who, "2026-12-01", "2026-12-30", 50_000);
    invoice(&app, who, "2026-12-01", "2026-12-31", 7);
    invoice(&app, who, "2026-12-01", "2027-01-30", 100_000);
    invoice(&app, who, "2026-12-01", "2027-01-31", 3);
    let quote = save(&app, draft("quote", who, "2026-12-01", "2026-12-31", json!([line("a", "1", "9")])));
    call(&app, "docs.status", json!({ "ids": [quote], "to": "sent" }));
    let c = app.db().unwrap();
    let s = report::summary_on(&c, at("2026-12-31")).unwrap();
    assert_eq!([&s["receivable"], &s["overdue"], &s["today"], &s["soon"], &s["later"], &s["days"]], [&json!(150_010), &json!(50_000), &json!(7), &json!(100_000), &json!(3), &Value::Null]);
    let late = docs::list_on(&c, at("2026-12-31"), &json!({ "kind": "invoice", "view": "overdue" })).unwrap();
    assert_eq!((late["total"].clone(), late["rows"][0]["late_days"].clone()), (json!(1), json!(1)));
    let quotes = |day: &str| docs::list_on(&c, at(day), &json!({ "kind": "quote" })).unwrap()["rows"][0]["status"].clone();
    assert_eq!([quotes("2026-12-31"), quotes("2027-01-01")], ["sent", "expired"]);
    call(&app, "docs.status", json!({ "ids": [quote], "to": "accepted" }));
    assert_eq!(quotes("2027-01-01"), "accepted");
}

#[test]
fn the_age_of_what_is_owed() {
    let app = app();
    let who = customer(&app, "A");
    let mut last = 0;
    for due in ["2026-12-31", "2026-12-16", "2026-12-15", "2026-11-16", "2026-11-15"] {
        last = invoice(&app, who, "2026-11-01", due, 100);
    }
    pay(&app, who, "2026-12-20", 100, json!({ last.to_string(): "100" }));
    let c = app.db().unwrap();
    let env = app.env();
    let run = |today: &str, name: &str, params: Value| report::run_on(&c, &env, at(today), &json!({ "name": name, "params": params })).unwrap();
    let cells = |r: Value| ["b0", "b1", "b2", "b3", "b4", "total"].map(|k| r["rows"][0]["cells"][k].as_i64().unwrap());
    let now = run("2026-12-31", "aging", json!({}));
    assert_eq!(now["columns"].as_array().unwrap().len(), 7);
    assert_eq!(cells(now), [100, 100, 100, 100, 0, 400]);
    assert_eq!(cells(run("2027-01-10", "aging", json!({ "at": "2026-12-19", "show": "count" }))), [1, 2, 0, 2, 0, 5]);
    let detail = run("2026-12-31", "aging_detail", json!({ "customer": who, "bucket": 3 }));
    assert_eq!((detail["rows"].as_array().unwrap().len(), detail["rows"][0]["cells"]["days"].clone(), detail["totals"]["left"].clone()), (1, json!(45), json!(100)));
    assert_eq!(refused(&app, "reports.run", json!({ "name": "aging", "params": { "buckets": 9 } })), "bad.buckets");
}

#[test]
fn a_statement_adds_up() {
    let app = app();
    let who = customer(&app, "A");
    invoice(&app, who, "2026-11-20", "2026-11-20", 150_000);
    let one = invoice(&app, who, "2026-12-05", "2026-12-05", 330_000);
    id(&call(&app, "pays.save", json!({ "payment": { "customer": who, "amount": "190000", "withheld": "10000", "date": "2026-12-10", "allocs": { one.to_string(): "200000" } } })));
    let c = app.db().unwrap();
    let env = app.env();
    let run = |more: Value| { let mut a = json!({ "customer": who, "from": "2026-12-01", "to": "2026-12-31" }); a["open"] = more; report::statement_on(&c, &env, at("2026-12-31"), &a).unwrap() };
    let out = run(json!(false));
    assert_eq!([&out["opening"], &out["charged"], &out["received"], &out["closing"]], [&json!(150_000), &json!(330_000), &json!(200_000), &json!(280_000)]);
    assert_eq!(out["rows"].as_array().unwrap().iter().map(|r| r["kind"].as_str().unwrap()).collect::<Vec<_>>(), ["opening", "invoice", "payment", "withheld"]);
    assert_eq!(run(json!(true))["closing"], 280_000);
    pay(&app, who, "2026-12-20", 300_000, json!({}));
    assert_eq!(run(json!(false))["closing"], -20_000);
}

#[test]
fn the_three_sales_reports_come_to_the_same() {
    let app = app();
    let (a, tax) = (customer(&app, "A"), vat(&app));
    let taxed = |name: &str, price: &str| json!({ "name": name, "qty": "1", "price": price, "tax": tax });
    let sell = |lines: Value, more: Value| {
        let mut d = draft("invoice", a, "2026-12-05", "2026-12-05", lines);
        for (k, v) in more.as_object().unwrap() {
            d[k] = v.clone();
        }
        let id = save(&app, d);
        call(&app, "docs.status", json!({ "ids": [id], "to": "sent" }));
        id
    };
    let c = app.db().unwrap();
    let env = app.env();
    let run = |name: &str| report::run_on(&c, &env, at("2026-12-31"), &json!({ "name": name, "params": {} })).unwrap();
    sell(json!([taxed("x", "540000"), taxed("y", "340000"), taxed("z", "80000")]), json!({}));
    let first = run("by_item");
    assert_eq!((first["totals"]["net"].clone(), first["totals"]["with_tax"].clone(), first["rows"][0]["cells"]["share"].clone()), (json!(960_000), json!(1_056_000), json!("56.3")));
    sell(json!([taxed("x", "333"), line("y", "3", "777")]), json!({ "discount_place": "doc", "discount": "7", "discount_when": "before", "shipping": "50", "adjust": "-3", "round_to": 10 }));
    sell(json!([taxed("x", "333"), line("y", "3", "777")]), json!({ "discount_place": "doc", "discount": "7", "discount_when": "after", "tax_mode": "inclusive" }));
    sell(json!([taxed("x", "1001"), taxed("y", "1001")]), json!({ "discount_place": "doc", "discount": "7", "discount_when": "after", "tax_own": "199" }));
    let gone = sell(json!([taxed("x", "9")]), json!({}));
    call(&app, "docs.status", json!({ "ids": [gone], "to": "void", "reason": "x" }));
    let totals = ["by_item", "by_customer", "by_staff"].map(|n| (run(n)["totals"]["net"].clone(), run(n)["totals"]["with_tax"].clone()));
    assert_eq!((&totals[0], &totals[0]), (&totals[1], &totals[2]));
    let staff = run("by_staff");
    assert_eq!((staff["rows"][0]["cells"]["name"].clone(), staff["rows"][0]["cells"]["n"].clone()), (json!(app.t("col.no_staff", &[])), json!(4)));
}

#[test]
fn a_customer_who_pays_late_is_known_by_three_invoices() {
    assert_eq!([report::middle(vec![5, 8, 20, 12]), report::middle(vec![2, 2, 2]), report::middle(vec![])], [10, 2, 0]);
    let app = app();
    let who = customer(&app, "A");
    let c = app.db().unwrap();
    let kinds = || report::todos_on(&c, at("2026-12-31")).unwrap().iter().map(|t| (t["kind"].as_str().unwrap().to_string(), t["more_days"].as_i64().unwrap())).collect::<Vec<_>>();
    invoice(&app, who, "2026-12-01", "2026-12-17", 100);
    for (n, paid) in ["2026-06-11", "2026-06-10", "2026-06-20"].iter().enumerate() {
        assert_eq!(kinds(), [("overdue".to_string(), 0)], "{n}");
        let one = invoice(&app, who, "2026-05-01", "2026-06-01", 10);
        pay(&app, who, paid, 10, json!({ one.to_string(): "10" }));
    }
    assert_eq!(kinds(), [("slower".to_string(), 4)]);
    invoice(&app, who, "2026-12-01", "2027-01-20", 1_000);
    assert_eq!(kinds(), [("slow".to_string(), 0), ("slower".to_string(), 4)]);
    assert_eq!(report::summary_on(&c, at("2026-12-31")).unwrap()["days"], 44);
}

#[test]
fn recurring_invoices_are_made_once_for_each_day() {
    let app = app();
    let who = customer(&app, "A");
    let env = app.env();
    let given = |start: &str, more: Value| {
        let mut r = json!({ "name": "R", "customer": who, "every": "1", "unit": "month", "start": start, "then_do": "sent", "doc": { "terms": "15", "lines": [line("a", "1", "10")] } });
        for (k, v) in more.as_object().unwrap() {
            r[k] = v.clone();
        }
        r
    };
    let on = |today: &str, a: Value| app.write(|c| recurring::save_on(c, &env, at(today), &a)).unwrap();
    let tick = |time: &str| { let mut n = recurring::Made::default(); app.write(|c| { n = recurring::made_on(c, &env, chrono::NaiveDateTime::parse_from_str(time, "%Y-%m-%d %H:%M").unwrap())?; Ok(Value::Null) }).unwrap(); (n.n, n.late) };
    let asked = on("2027-04-01", json!({ "recurring": given("2027-01-31", json!({})) }));
    assert_eq!((asked["ok"].clone(), asked["past"].clone()), (json!(false), json!(3)));
    let one = id(&on("2027-01-31", json!({ "recurring": given("2027-01-31", json!({ "until": "2027-04-30" })) })));
    assert_eq!([tick("2027-01-31 05:59"), tick("2027-01-31 06:00"), tick("2027-01-31 06:01")], [(0, 0), (1, 0), (0, 0)]);
    assert_eq!([tick("2027-02-28 09:00"), tick("2027-05-20 09:00")], [(1, 0), (2, 2)]);
    let made = call(&app, "recurring.get", json!({ "id": one }));
    let days: Vec<(&str, &str)> = made["made"].as_array().unwrap().iter().map(|d| (d["date"].as_str().unwrap(), d["due"].as_str().unwrap())).collect();
    assert_eq!(days, [("2027-04-30", "2027-05-15"), ("2027-03-31", "2027-04-15"), ("2027-02-28", "2027-03-15"), ("2027-01-31", "2027-02-15")]);
    assert_eq!((made["status"].clone(), made["made"][0]["status"].clone(), made["made"][3]["status"] == "draft"), (json!("ended"), json!("draft"), false));
    let past = id(&on("2027-04-01", json!({ "recurring": given("2027-03-01", json!({ "unit": "day", "then_do": "draft" })), "past": true })));
    assert_eq!([tick("2027-04-01 07:00").0, tick("2027-04-01 07:01").0, tick("2027-04-01 07:02").0], [12, 12, 8]);
    call(&app, "recurring.delete", json!({ "ids": [past] }));
    assert_eq!(call(&app, "state", json!({}))["counts"]["invoice"], 36);
    assert_eq!(problems(&app, &on("2027-01-01", json!({ "recurring": given("2027-01-01", json!({ "every": "100", "name": "", "until": "2026-12-31" })) }))), ["name:bad.need", "every:bad.every", "until:bad.until_before"]);
}

#[test]
fn views_and_filters_find_the_same() {
    let app = app();
    let (a, b) = (customer(&app, "Alpha"), customer(&app, "50% Beta"));
    for n in 1..=5 {
        invoice(&app, a, &format!("2026-12-0{n}"), &format!("2026-12-1{n}"), n * 100);
    }
    let mine = invoice(&app, b, "2026-12-20", "2099-01-01", 999);
    pay(&app, b, &day(0), 9, json!({ mine.to_string(): "9" }));
    let total = |more: Value| { let mut l = json!({ "kind": "invoice" }); for (k, v) in more.as_object().unwrap() { l[k] = v.clone(); } call(&app, "docs.list", l)["total"].as_i64().unwrap() };
    assert_eq!([total(json!({ "filter": { "min": "200", "max": "400" } })), total(json!({ "filter": { "from": "2026-12-03" } })), total(json!({ "filter": { "status": ["overdue"] } })), total(json!({ "view": "partial" })), total(json!({ "q": "50%" })), total(json!({ "q": "0%" })), total(json!({ "filter": { "customer": a, "item": "A" } }))], [3, 4, 5, 1, 1, 1, 5]);
    let rules = json!([{ "field": "customer", "op": "is", "value": a }, { "field": "total", "op": "from", "value": "300" }, { "field": "status", "op": "not", "value": "paid" }]);
    let view = id(&call(&app, "views.save", json!({ "view": { "kind": "invoice", "name": "Big", "rules": rules, "columns": ["number"] } })));
    assert_eq!(total(json!({ "view": format!("v{view}") })), 3);
    assert_eq!(problems(&app, &call(&app, "views.save", json!({ "view": { "kind": "invoice", "name": "Big", "rules": [{ "field": "x'\"", "op": "is", "value": "1" }] } }))), ["name:bad.name_used", "rules:bad.rule"]);
    call(&app, "views.star", json!({ "kind": "invoice", "view": format!("v{view}"), "on": true }));
    let undo = call(&app, "views.delete", json!({ "id": view }))["undo"].clone();
    assert!(call(&app, "state", json!({}))["stars"].as_array().unwrap().is_empty());
    call(&app, "undo", json!({ "token": undo }));
    let state = call(&app, "state", json!({}));
    assert_eq!((state["views"][0]["name"].clone(), state["stars"][0]["view"].clone()), (json!("Big"), json!(format!("v{view}"))));
    for sort in ["date", "number", "ref", "order_no", "customer", "status", "due", "total", "left", "staff"] {
        total(json!({ "sort": sort, "desc": false }));
    }
    assert_eq!(call(&app, "lookup", json!({ "q": "Beta" }))["docs"][0]["id"], mine);
}

#[test]
fn settings_are_joined_checked_and_taken_back() {
    let app = app();
    let patch = |p: Value| call(&app, "settings.save", json!({ "patch": p }));
    let out = patch(json!({ "company": { "name": "Mine" }, "tax": { "rounding": "down" }, "ui": { "lists": { "quote": { "sort": "due" } } } }));
    assert_eq!((out["settings"]["company"]["name"].clone(), out["settings"]["company"]["paper"].clone(), out["settings"]["tax"].clone()), (json!("Mine"), json!("A4"), json!({ "mode": "exclusive", "rounding": "down" })));
    patch(json!({ "ui": { "slim": true, "lists": { "invoice": { "sort": "date" } } } }));
    assert_eq!(call(&app, "state", json!({}))["settings"]["ui"]["lists"], json!({ "quote": { "sort": "due" }, "invoice": { "sort": "date" } }));
    let bad = patch(json!({ "company": { "name": "Other", "color": "red" }, "numbers": { "quote": { "next": 0 } }, "fields": { "quote": [{ "name": "a" }, { "name": "a" }, { "name": "b" }, { "name": "" }] } }));
    let mut found = problems(&app, &bad);
    found.sort();
    assert_eq!(found, ["company.color:bad.choice", "fields.quote:bad.fields_many", "fields.quote:bad.name_used", "fields.quote:bad.need", "numbers.quote.next:bad.next"]);
    assert_eq!(bad["settings"]["company"]["name"], "Mine");
    let undo = patch(json!({ "currency": { "code": "USD" }, "columns_delivery": [{ "key": "number", "on": false }] }));
    assert_eq!((undo["settings"]["currency"]["digits"].clone(), undo["settings"]["columns_delivery"][0].clone()), (json!(2), json!({ "key": "number", "name": "", "on": true, "fixed": true })));
    call(&app, "undo", json!({ "token": undo["undo"] }));
    customer(&app, "A");
    id(&call(&app, "items.save", json!({ "item": { "name": "a", "price": "1" } })));
    assert_eq!(patch(json!({ "currency": { "code": "USD" } }))["problems"][0]["key"], "prefs.currency_used");
    assert_eq!(patch(json!({ "mail": { "connected": true, "name": "N" } }))["settings"]["mail"], json!({ "connected": false, "address": "", "name": "N", "host": "", "port": 465 }));
    let tax = vat(&app);
    id(&call(&app, "customers.save", json!({ "customer": { "display": "T", "tax": tax } })));
    assert_eq!(call(&app, "lists.delete", json!({ "what": "tax", "id": tax })), json!({ "ok": false, "used": true }));
    assert_eq!(problems(&app, &call(&app, "lists.save", json!({ "what": "tax", "name": "x", "rate": "101" }))), ["rate:bad.percent"]);
}

#[test]
fn a_tax_that_changes_leaves_what_was_saved() {
    let app = app();
    let (who, tax) = (customer(&app, "A"), vat(&app));
    let one = save(&app, draft("invoice", who, &day(0), &day(0), json!([{ "name": "a", "qty": "1", "price": "100", "tax": tax }])));
    id(&call(&app, "lists.save", json!({ "what": "tax", "id": tax, "rate": "20" })));
    call(&app, "settings.save", json!({ "patch": { "company": { "name": "x" } } }));
    let d = doc(&app, one);
    assert_eq!((d["totals"]["tax"].clone(), d["totals"]["total"].clone(), d["lines"][0]["tax_rate"].clone()), (json!(10), json!(110), json!("10")));
    save(&app, d);
    assert_eq!(doc(&app, one)["totals"]["total"], 110);
    assert_eq!(call(&app, "docs.blank", json!({ "kind": "invoice", "copy": one }))["totals"]["total"], 120);
    id(&call(&app, "customers.save", json!({ "customer": { "id": who, "rev": 1, "display": "New", "bill_to": "there" } })));
    assert_eq!((doc(&app, one)["who"]["name"].clone(), doc(&app, one)["customer_name"].clone()), (json!("A"), json!("A")));
}

#[test]
fn files_go_with_what_they_hang_on() {
    let app = app();
    let who = customer(&app, "A");
    let env = app.env();
    let file = |name: &str| {
        std::fs::create_dir_all(env.data.join("files")).unwrap();
        std::fs::write(env.data.join("files").join(name), "x").unwrap();
        let c = app.db().unwrap();
        c.execute("INSERT INTO files (owner, name, path, size, at) VALUES ('doc', ?1, 'files/' || ?1, 1, ?2)", (name, plugin_kit::now_ms())).unwrap();
        c.last_insert_rowid()
    };
    let (a, b) = (file("a"), file("b"));
    let mut d = draft("quote", who, &day(0), "", json!([line("a", "1", "1")]));
    d["files"] = json!([{ "id": a }, { "id": b }]);
    let one = save(&app, d);
    let mut d = doc(&app, one);
    assert_eq!(d["files"].as_array().unwrap().len(), 2);
    d["files"] = json!([{ "id": b }]);
    save(&app, d);
    assert_eq!((env.data.join("files/a").exists(), env.data.join("files/b").exists()), (false, true));
    call(&app, "docs.delete", json!({ "ids": [one] }));
    assert!(!env.data.join("files/b").exists());
    assert_eq!(db::count(&app.db().unwrap(), "SELECT (SELECT count(*) FROM files) + (SELECT count(*) FROM doc_lines) + (SELECT count(*) FROM comments WHERE owner = 'doc')", []).unwrap(), 0);
}

#[test]
fn what_was_only_added_is_taken_back() {
    let app = app();
    let who = customer(&app, "A");
    let one = save(&app, draft("quote", who, &day(0), "", json!([line("a", "1", "1")])));
    let made = json!({ "customers": [who], "docs": [one] });
    let token = |made: &Value| app.write(|c| Ok(json!(store::undoable(c, made)?))).unwrap();
    let first = token(&json!({ "customers": [who] }));
    assert_eq!(refused(&app, "undo", json!({ "token": first })), "error.undo_changed");
    call(&app, "undo", json!({ "token": token(&made) }));
    let state = call(&app, "state", json!({}));
    assert_eq!((state["counts"]["customer"].clone(), state["counts"]["quote"].clone()), (json!(0), json!(0)));
    let mut again = draft("quote", customer(&app, "A"), &day(0), "", json!([line("a", "1", "1")]));
    again["number"] = json!("EST-0001");
    save(&app, again);
}

#[test]
fn comments_are_written_by_people_and_history_is_not() {
    let app = app();
    let who = customer(&app, "A");
    let of = json!({ "owner": "customer", "id": who });
    let one = call(&app, "comments.save", json!({ "owner": "customer", "id": who, "text": "**hi**" }))["comment"].clone();
    call(&app, "comments.save", json!({ "comment": one, "text": "ho" }));
    let rows = call(&app, "comments.list", of.clone())["rows"].clone();
    assert_eq!((rows[0]["data"]["what"].clone(), rows[1]["text"].clone()), (json!("created"), json!("ho")));
    assert_eq!(refused(&app, "comments.delete", json!({ "comment": rows[0]["id"] })), "error.gone");
    call(&app, "comments.delete", json!({ "comment": one }));
    assert_eq!(call(&app, "comments.list", of)["rows"].as_array().unwrap().len(), 1);
}

#[test]
fn ten_thousand_invoices_are_listed_within_a_second() {
    let app = app();
    let who = customer(&app, "A");
    let one = invoice(&app, who, "2026-12-01", "2026-12-02", 100);
    app.write(|c| {
        c.execute_batch(&format!(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 10000)
             INSERT INTO docs (kind, number, customer_id, who_name, date, due, currency, status, total, created_at, updated_at)
                 SELECT CASE i % 2 WHEN 0 THEN 'invoice' ELSE 'quote' END, 'X-' || i, {who}, 'A', date('2020-01-01', '+' || (i % 2000) || ' days'), '2026-01-01', 'KRW', 'sent', i, 0, 0 FROM n;
             INSERT INTO docs (kind, number, customer_id, who_name, date, due, currency, status, total, created_at, updated_at)
                 SELECT 'invoice', 'Y-' || number, {who}, 'A', date, due, 'KRW', 'sent', total, 0, 0 FROM docs WHERE kind = 'quote';
             INSERT INTO doc_lines (doc_id, pos, name, amount, net, qty) SELECT id, 0, 'A', total, total, 10000 FROM docs;"
        ))?;
        Ok(Value::Null)
    }).unwrap();
    for (method, a) in [
        ("docs.list", json!({ "kind": "invoice" })), ("docs.list", json!({ "kind": "invoice", "view": "overdue", "sort": "left" })), ("docs.list", json!({ "kind": "quote", "q": "99", "sort": "status" })),
        ("docs.list", json!({ "kind": "invoice", "filter": { "item": "A" }, "offset": 9000 })), ("customers.list", json!({})), ("state", json!({})), ("home", json!({})), ("docs.get", json!({ "id": one })), ("customers.get", json!({ "id": who })), ("pays.blank", json!({ "customer": who })),
    ] {
        let out = call(&app, method, a.clone());
        // The best of a few: another build on the same computer takes time from any one of them.
        let best = (0..4).map(|_| { let start = Instant::now(); call(&app, method, a.clone()); start.elapsed() }).min().unwrap();
        assert!(best.as_millis() < 1000, "{method} {a}: {best:?}");
        if method == "docs.list" {
            assert_eq!(out["rows"].as_array().unwrap().len(), 100);
        }
    }
    assert_eq!(money::text(call(&app, "docs.list", json!({ "kind": "invoice" }))["total"].as_i64().unwrap(), 0), "10001");
}

#[test]
fn only_what_was_chosen_is_listed() {
    let app = app();
    call(&app, "sample.load", json!({}));
    let all = call(&app, "docs.list", json!({ "kind": "invoice" }))["rows"].clone();
    let ids = json!([all[1]["id"], all[3]["id"]]);
    let chosen = call(&app, "docs.list", json!({ "kind": "invoice", "ids": ids }));
    assert_eq!((&chosen["total"], &chosen["rows"][0]["id"], &chosen["rows"][1]["id"]), (&json!(2), &all[1]["id"], &all[3]["id"]));
}

#[test]
fn delivery_notes_keep_their_totals_in_an_invoice_written_another_way() {
    let app = app();
    let (who, tax) = (customer(&app, "A"), vat(&app));
    let note = |price: &str, more: Value| {
        let mut d = draft("delivery", who, &day(0), "", json!([{ "name": "a", "qty": "1", "price": price, "tax": tax }]));
        for (k, v) in more.as_object().unwrap() {
            d[k] = v.clone();
        }
        let id = save(&app, d);
        call(&app, "docs.status", json!({ "ids": [id], "to": "issued" }));
        id
    };
    let take = |ids: Value, more: Value| {
        let mut a = json!({ "kind": "invoice", "customer": who, "deliveries": ids });
        for (k, v) in more.as_object().unwrap() {
            a[k] = v.clone();
        }
        call(&app, "docs.blank", a)
    };
    let seen = |d: &Value| (d["totals"]["total"].as_i64().unwrap(), d["tax_mode"].as_str().unwrap().to_string(), d["discount_place"].as_str().unwrap().to_string());
    let (held, apart) = (note("110000", json!({ "tax_mode": "inclusive" })), note("90000", json!({})));
    assert_eq!(seen(&take(json!([held]), json!({}))), (110_000, "inclusive".into(), "line".into()));
    assert_eq!(seen(&take(json!([held, apart]), json!({}))), (209_000, "inclusive".into(), "line".into()));
    assert_eq!(seen(&take(json!([held, apart]), json!({ "tax_mode": "exclusive" }))), (209_000, "exclusive".into(), "line".into()));
    let off = note("200000", json!({ "tax_mode": "inclusive", "discount_place": "doc", "discount_kind": "amount", "discount": "90000" }));
    assert_eq!(seen(&take(json!([off]), json!({ "tax_mode": "exclusive", "discount_place": "doc", "discount": "0" }))), (110_000, "exclusive".into(), "line".into()));
    assert_eq!(refused(&app, "docs.blank", json!({ "kind": "invoice", "customer": who, "deliveries": [off], "discount_place": "doc", "discount": "5" })), "bad.mixed_discount");
    assert_eq!(seen(&take(json!([apart]), json!({ "discount_place": "doc", "discount": "5" }))).2, "doc");
    // No price without tax comes to 1,006 with it.
    let odd = note("1006", json!({ "tax_mode": "inclusive" }));
    assert_eq!(refused(&app, "docs.blank", json!({ "kind": "invoice", "customer": who, "deliveries": [odd], "tax_mode": "exclusive" })), "bad.mixed_tax");
    let back = note("300", json!({ "lines": [{ "name": "a", "qty": "1", "price": "300", "tax": tax }, { "name": "b", "qty": "-1", "price": "100", "tax": tax }], "discount_place": "doc", "discount_kind": "amount", "discount": "100" }));
    assert_eq!((doc(&app, back)["totals"]["total"].clone(), take(json!([back]), json!({}))["totals"]["total"].clone()), (json!(110), json!(110)));
}

#[test]
fn a_tax_a_person_typed_goes_on_with_the_document() {
    let app = app();
    let (who, tax) = (customer(&app, "A"), vat(&app));
    let mut d = draft("quote", who, &day(0), "", json!([line("a", "1", "51300"), { "name": "b", "qty": "1", "price": "6186", "tax": tax }, { "name": "c", "qty": "1", "price": "9802", "tax": tax }]));
    d["tax_own"] = json!("1598");
    let quote = save(&app, d);
    let total = |a: Value| call(&app, "docs.blank", a)["totals"]["total"].clone();
    for a in [json!({ "kind": "invoice", "from": quote }), json!({ "kind": "delivery", "from": quote }), json!({ "kind": "quote", "copy": quote })] {
        assert_eq!(total(a), 68_886);
    }
    id(&call(&app, "lists.save", json!({ "what": "tax", "id": tax, "rate": "20" })));
    assert_eq!(total(json!({ "kind": "invoice", "from": quote })), 67_288 + 3_198);
}

/// A recurring invoice, and what the clock and the screen do with it.
struct Again {
    app: Arc<App>,
    who: i64,
}

impl Again {
    fn new() -> Self {
        let app = app();
        let who = id(&call(&app, "customers.save", json!({ "customer": { "display": "A", "bill_to": "here", "phone": "1" } })));
        Again { app, who }
    }

    fn form(&self, start: &str, until: Value) -> Value {
        json!({ "name": "R", "customer": self.who, "every": "1", "unit": "month", "start": start, "until": until, "then_do": "draft", "doc": { "terms": "15", "lines": [line("a", "1", "10")] } })
    }

    fn save(&self, today: &str, a: Value) -> Value {
        let env = self.app.env();
        self.app.write(|c| recurring::save_on(c, &env, at(today), &a)).unwrap()
    }

    fn tick(&self, day: &str) -> recurring::Made {
        let mut n = recurring::Made::default();
        let env = self.app.env();
        self.app.write(|c| { n = recurring::made_on(c, &env, at(day).and_hms_opt(9, 0, 0).unwrap())?; Ok(Value::Null) }).unwrap();
        n
    }

    fn get(&self, id: i64) -> Value {
        call(&self.app, "recurring.get", json!({ "id": id }))
    }
}

#[test]
fn an_end_moved_later_asks_about_the_days_between() {
    let r = Again::new();
    let one = id(&r.save("2026-06-15", json!({ "recurring": r.form("2026-06-15", json!("2026-08-15")) })));
    assert_eq!((r.tick("2026-08-20").n, r.tick("2026-12-20").n), (3, 0));
    let mut f = r.get(one);
    f["until"] = Value::Null;
    let asked = r.save("2026-12-20", json!({ "recurring": f }));
    assert_eq!((asked["ok"].clone(), asked["past"].clone(), r.tick("2026-12-20").n), (json!(false), json!(4), 0));
    let mut all = f.clone();
    all["name"] = json!("S");
    id(&r.save("2026-12-20", json!({ "recurring": f, "past": false })));
    assert_eq!((r.tick("2026-12-20").n, r.get(one)["next"].clone()), (0, json!("2027-01-15")));
    // Nothing of it is past any more, so there is nothing to ask.
    all["rev"] = r.get(one)["rev"].clone();
    all["until"] = json!("2027-06-30");
    id(&r.save("2026-12-20", json!({ "recurring": all })));
    let two = id(&r.save("2026-06-15", json!({ "recurring": r.form("2026-06-15", json!("2026-06-20")) })));
    r.tick("2026-06-16");
    let mut f = r.get(two);
    f["until"] = Value::Null;
    id(&r.save("2026-08-20", json!({ "recurring": f, "past": true })));
    assert_eq!(r.tick("2026-08-20").n, 2);
}

#[test]
fn other_days_count_only_what_was_not_made() {
    let r = Again::new();
    let one = id(&r.save("2026-06-15", json!({ "recurring": r.form("2026-06-15", Value::Null) })));
    assert_eq!(r.tick("2026-08-15").n, 3);
    let mut f = r.get(one);
    f["unit"] = json!("week");
    assert_eq!(r.save("2026-08-31", json!({ "recurring": f }))["past"], 2);
    id(&r.save("2026-08-31", json!({ "recurring": f, "past": true })));
    assert_eq!(r.tick("2026-08-31").n, 3);
}

#[test]
fn a_recurring_invoice_that_cannot_be_made_says_why() {
    let r = Again::new();
    let one = id(&r.save("2026-06-15", json!({ "recurring": r.form("2026-06-15", Value::Null) })));
    call(&r.app, "settings.save", json!({ "patch": { "fields": { "invoice": [{ "name": "Site", "need": true }] } } }));
    let rev = call(&r.app, "rev", json!({}))["rev"].clone();
    let made = r.tick("2026-06-15");
    assert_eq!((made.n, made.stopped), (0, vec![("R".to_string(), "Site".to_string())]));
    assert_ne!(call(&r.app, "rev", json!({}))["rev"], rev);
    let row = call(&r.app, "recurring.list", json!({}))["rows"][0].clone();
    assert_eq!((row["status"].clone(), row["why"].clone(), row["why_vars"].clone()), (json!("paused"), json!("bad.recurring_stopped"), json!({ "field": "Site" })));
    assert_eq!(r.tick("2026-06-15").stopped, []);
    assert_eq!(refused(&r.app, "recurring.run", json!({ "id": one })), "bad.recurring_blocked");
    let mut f = r.get(one);
    f["doc"]["fields"] = json!({ "Site": "x" });
    id(&r.save("2026-06-15", json!({ "recurring": f })));
    let now = r.get(one);
    assert_eq!((now["status"].clone(), now["why"].clone(), r.tick("2026-06-15").n), (json!("active"), Value::Null, 1));
}

#[test]
fn recurring_invoices_go_to_the_customer_as_they_are_now() {
    let r = Again::new();
    let mut own = r.form(&day(1), Value::Null);
    own["doc"]["who"] = json!({ "ship_to": "gate 2" });
    let one = id(&call(&r.app, "recurring.save", json!({ "recurring": own })));
    let who = |a: &Value| ["name", "bill_to", "ship_to"].map(|k| a["who"][k].as_str().unwrap().to_string());
    let made = |_: ()| { let out = call(&r.app, "recurring.run", json!({ "id": one })); doc(&r.app, out["id"].as_i64().unwrap()) };
    assert_eq!(who(&made(())), ["A", "here", "gate 2"]);
    id(&call(&r.app, "customers.save", json!({ "customer": { "id": r.who, "rev": 1, "display": "New", "bill_to": "there" } })));
    assert_eq!(who(&made(())), ["New", "there", "gate 2"]);
    // Saving the form as it opens leaves the customer's own as the customer's.
    let f = r.get(one);
    assert_eq!(who(&f["doc"]), ["New", "there", "gate 2"]);
    id(&call(&r.app, "recurring.save", json!({ "recurring": f })));
    id(&call(&r.app, "customers.save", json!({ "customer": { "id": r.who, "rev": 2, "display": "Newer", "bill_to": "far" } })));
    assert_eq!(who(&made(())), ["Newer", "far", "gate 2"]);
}

#[test]
fn a_recurring_invoice_keeps_the_tax_a_person_typed() {
    let r = Again::new();
    let mut f = r.form(&day(1), Value::Null);
    f["doc"]["lines"] = json!([{ "name": "a", "qty": "1", "price": "100", "tax": vat(&r.app) }]);
    f["doc"]["tax_own"] = json!("9");
    let one = id(&call(&r.app, "recurring.save", json!({ "recurring": f })));
    let out = call(&r.app, "recurring.run", json!({ "id": one }));
    assert_eq!(doc(&r.app, out["id"].as_i64().unwrap())["totals"]["total"], 109);
}

#[test]
fn a_return_leaves_the_shares_out() {
    let app = app();
    let who = customer(&app, "A");
    let one = save(&app, draft("invoice", who, "2026-12-05", "2026-12-05", json!([line("x", "1", "50000"), line("y", "1", "400"), line("z", "-1", "40000")])));
    call(&app, "docs.status", json!({ "ids": [one], "to": "sent" }));
    let run = |name: &str| report::run_on(&app.db().unwrap(), &app.env(), at("2026-12-31"), &json!({ "name": name, "params": {}, "sort": "share" })).unwrap();
    assert!(run("by_item")["rows"].as_array().unwrap().iter().all(|r| r["cells"]["share"].is_null()));
    assert_eq!(run("by_customer")["rows"][0]["cells"]["share"], "100");
}

#[test]
fn a_report_is_sorted_by_mixed_order_numbers() {
    let app = app();
    let who = customer(&app, "A");
    app.write(|c| {
        c.execute_batch(&format!(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 400)
             INSERT INTO docs (kind, number, customer_id, who_name, date, currency, status, total, order_no, created_at, updated_at)
                 SELECT 'invoice', 'X-' || i, {who}, 'A', '2026-12-05', 'KRW', 'sent', i, CASE i % 3 WHEN 0 THEN 7 * i WHEN 1 THEN 5 * i || 'A' ELSE i % 40 || '-B' END, 0, 0 FROM n;"
        ))?;
        Ok(Value::Null)
    }).unwrap();
    let run = |sort: &str, desc: bool| report::run_on(&app.db().unwrap(), &app.env(), at("2026-12-31"), &json!({ "name": "invoices", "params": {}, "sort": sort, "desc": desc })).unwrap()["rows"].as_array().unwrap().iter().map(|r| r["cells"][sort].clone()).collect::<Vec<_>>();
    let orders: Vec<String> = run("order_no", false).iter().map(|v| v.as_str().unwrap().to_lowercase()).collect();
    assert!(orders.is_sorted());
    assert_eq!((run("total", true)[0].clone(), run("total", false)[0].clone()), (json!(400), json!(1)));
}

#[test]
fn a_next_number_a_person_set_outlives_the_sample() {
    let app = app();
    call(&app, "sample.load", json!({}));
    let set = |kind: &str, given: Value| call(&app, "settings.save", json!({ "patch": { "numbers": { kind: given } } }));
    set("quote", json!({ "prefix": "Q-", "next": 500 }));
    let undo = set("delivery", json!({ "next": 90 }))["undo"].clone();
    call(&app, "undo", json!({ "token": undo }));
    set("invoice", json!({ "prefix": "I-", "next": 11 }));
    call(&app, "sample.clear", json!({}));
    let next = |kind: &str| call(&app, "docs.blank", json!({ "kind": kind }))["number"].clone();
    assert_eq!([next("quote"), next("delivery"), next("invoice")], ["Q-0500", "DN-0001", "I-0001"]);
}
