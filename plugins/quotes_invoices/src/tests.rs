use crate::app::{App, METHODS};
use crate::calc::{self, short, text, totals, units};
use crate::mcp::Server;
use crate::rpc::{NOT_FOUND, lock, s};
use crate::{docs, find_app_env, report, tools};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{Duration, Instant};

// ---------- helpers ----------
fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn fails(app: &App, method: &str, args: Value) -> String {
    app.call(method, &args).expect_err(method).1
}

/// The first thing that stopped a save: its field and key.
fn stopped(out: &Value) -> (String, String) {
    assert_eq!(out["ok"], false, "{out}");
    (s(&out["problems"][0], "field"), s(&out["problems"][0], "key"))
}

fn set_day(app: &App, day: &str) {
    *lock(&app.day) = Some(day.into());
}

fn contact(app: &App, name: &str) -> i64 {
    call(app, "contact.save", json!({ "contact": { "company": name, "emails": ["a@example.com"] } }))["id"].as_i64().unwrap()
}

fn line(name: &str, qty: &str, rate: &str) -> Value {
    json!({ "kind": "item", "name": name, "qty": qty, "rate": rate, "disc": "0", "disc_kind": "pct" })
}

fn save(app: &App, doc: &Value) -> Value {
    call(app, "doc.save", json!({ "doc": doc, "then": "draft" }))
}

/// An invoice of one line, sent.
fn invoice(app: &App, contact: i64, date: &str, due: &str, rate: &str) -> i64 {
    let mut doc = call(app, "doc.new", json!({ "kind": "invoice", "contact_id": contact }));
    doc["date"] = json!(date);
    doc["due"] = json!(due);
    doc["terms"] = json!("custom");
    doc["lines"] = json!([line("work", "1", rate)]);
    let id = save(app, &doc)["id"].as_i64().unwrap_or_else(|| panic!("{}", save(app, &doc)));
    call(app, "doc.mark", json!({ "ids": [id], "to": "sent" }));
    id
}

fn pay(app: &App, doc: i64, date: &str, amount: &str) -> Value {
    call(app, "payment.save", json!({ "payment": { "doc_id": doc, "date": date, "amount": amount } }))
}

fn get(app: &App, id: i64) -> Value {
    call(app, "doc.get", json!({ "id": id }))
}

fn list(app: &App, kind: &str, filter: &str) -> Vec<String> {
    let found = call(app, "docs.list", json!({ "kind": kind, "filter": filter }));
    found["rows"].as_array().unwrap().iter().map(|r| s(r, "number")).collect()
}

// ---------- the table of sums ----------
fn form(lines: Value, more: Value) -> Value {
    let mut doc = json!({ "lines": lines });
    for (k, v) in more.as_object().unwrap() {
        doc[k] = v.clone();
    }
    doc
}

fn taxed(name: &str, rate: &str) -> Value {
    json!({ "name": name, "rate": rate, "parts": [] })
}

fn row(qty: &str, rate: &str, disc: &str, kind: &str, tax: Value) -> Value {
    json!({ "kind": "item", "qty": qty, "rate": rate, "disc": disc, "disc_kind": kind, "tax": tax })
}

/// Subtotal, discount, taxes, rounding, total.
fn adds(doc: &Value, digits: u32) -> (String, String, Vec<String>, String, String) {
    let t = totals(doc, digits);
    let m = |n| text(n, digits);
    assert!(t.problems.is_empty(), "{:?}", t.problems);
    (m(t.subtotal), m(t.discount), t.taxes.iter().map(|x| m(x.2)).collect(), m(t.rounding), m(t.total))
}

fn problems(doc: &Value, digits: u32) -> Vec<(String, String)> {
    totals(doc, digits).problems.iter().map(|p| (s(p, "field"), s(p, "key"))).collect()
}

#[test]
fn reads_and_writes_decimal_text() {
    assert_eq!((units("199.99", 2), units("", 2), units("-5.25", 3), units(".5", 1), units("5.", 0)), (Ok(19999), Ok(0), Ok(-5250), Ok(5), Ok(5)));
    assert_eq!((units("1.234", 2), units("1.500", 1), units("1,000", 0), units("1e3", 0), units("-", 0)), (Err("bad.decimals"), Ok(15), Err("bad.number"), Err("bad.number"), Err("bad.number")));
    assert_eq!((units("9999999999999999999", 0), units("٣", 0)), (Err("bad.range"), Err("bad.number")));
    assert_eq!((text(-525, 2), text(5, 2), text(1_835_500, 0), short(5500, 3), short(0, 2)), ("-5.25".into(), "0.05".into(), "1835500".into(), "5.5".into(), "0".into()));
    assert_eq!((calc::over(5, 2), calc::over(-5, 2), calc::over(7, 3), calc::over(-1, 3)), (3, -3, 2, 0));
}

#[test]
fn adds_up_as_the_observed_values() {
    // 1 to 7, with three decimals and rounding to 1.
    let tax = taxed("VAT", "10");
    let lines = json!([row("3", "1000.55", "10", "pct", tax.clone()), row("2.5", "199.99", "50", "amt", Value::Null)]);
    let more = json!({ "shipping": "20", "adjust": "-5.25" });
    let t = totals(&form(lines.clone(), more), 3);
    assert_eq!(t.lines.iter().map(|n| text(*n, 3)).collect::<Vec<_>>(), ["2701.485", "449.975"]);
    assert_eq!(adds(&form(lines.clone(), json!({ "shipping": "20", "adjust": "-5.25" })), 3), ("3151.460".into(), "0.000".into(), vec!["270.149".into()], "0.000".into(), "3436.359".into()));
    let rounded = adds(&form(lines.clone(), json!({ "shipping": "20", "adjust": "-5.25", "round_to": 1 })), 3);
    assert_eq!((rounded.3, rounded.4), ("-0.359".into(), "3436.000".into()));
    assert_eq!(short(t.qty, 3), "5.5");
    let included = adds(&form(json!([row("3", "1000.55", "10", "pct", tax)]), json!({ "inclusive": true })), 3);
    assert_eq!((included.2, included.4), (vec!["245.590".into()], "2701.485".into()));
}

#[test]
fn rounds_the_total_to_a_step() {
    let of = |step: i64| {
        let r = adds(&form(json!([row("1", "1835167", "0", "pct", Value::Null)]), json!({ "round_to": step })), 0);
        (r.3, r.4)
    };
    assert_eq!(of(1000), ("-167".into(), "1835000".into()));
    assert_eq!((of(0), of(10)), (("0".into(), "1835167".into()), ("3".into(), "1835170".into())));
    let small = form(json!([row("1", "499", "0", "pct", Value::Null)]), json!({ "round_to": 1000 }));
    assert_eq!(adds(&small, 0).4, "0");
}

fn won(more: Value) -> Value {
    let tax = taxed("부가세", "10");
    form(json!([row("1", "1200000", "0", "pct", tax.clone()), row("3", "150000", "10", "pct", tax), row("2", "35000", "0", "pct", Value::Null)]), more)
}

#[test]
fn a_discount_of_the_whole_lowers_the_tax() {
    let of = |more: Value| {
        let r = adds(&won(more), 0);
        (r.1, r.2[0].clone(), r.4)
    };
    let is = |d: &str, t: &str, sum: &str| (d.to_string(), t.to_string(), sum.to_string());
    assert_eq!(adds(&won(json!({})), 0).0, "1675000");
    assert_eq!(of(json!({})), is("0", "160500", "1835500"));
    assert_eq!(of(json!({ "disc": "10" })), is("167500", "144450", "1651950"));
    assert_eq!(of(json!({ "disc": "75000", "disc_kind": "amt" })), is("75000", "153313", "1753313"));
    assert_eq!(of(json!({ "disc": "100" })), is("1675000", "0", "0"));
    // 8-1: with the tax in the rates.
    assert_eq!(of(json!({ "inclusive": true })), is("0", "145909", "1675000"));
    assert_eq!(of(json!({ "inclusive": true, "disc": "10" })), is("167500", "131318", "1507500"));
    // 9: after the tax, which stays.
    assert_eq!(of(json!({ "disc": "10", "disc_after_tax": true })), is("183550", "160500", "1651950"));
    assert_eq!(problems(&won(json!({ "disc": "1675001", "disc_kind": "amt" })), 0), [("disc".into(), "bad.disc_big".into())]);
    assert!(problems(&won(json!({ "disc": "1835500", "disc_kind": "amt", "disc_after_tax": true })), 0).is_empty());
    assert_eq!(problems(&won(json!({ "disc": "1835501", "disc_kind": "amt", "disc_after_tax": true })), 0)[0].1, "bad.disc_big");
}

#[test]
fn a_group_is_taxed_part_by_part() {
    let group = json!({ "name": "A+B", "rate": "7.5", "parts": [{ "name": "A", "rate": "5" }, { "name": "B", "rate": "2.5" }] });
    let r = adds(&form(json!([row("1", "449.98", "0", "pct", group.clone())]), json!({})), 2);
    assert_eq!((r.2, r.4), (vec!["22.50".into(), "11.25".into()], "483.73".into()));
    let r = adds(&form(json!([row("1", "107.50", "0", "pct", group.clone())]), json!({ "inclusive": true })), 2);
    assert_eq!((r.2, r.4), (vec!["5.00".into(), "2.50".into()], "107.50".into()));
    // The same tax alone and in a group is one line on the paper.
    let r = adds(&form(json!([row("1", "107.50", "0", "pct", group), row("1", "105", "0", "pct", taxed("A", "5"))]), json!({ "inclusive": true })), 2);
    assert_eq!(r.2, ["10.00", "2.50"]);
}

#[test]
fn the_edges_of_a_form() {
    let none = Value::Null;
    assert_eq!(adds(&form(json!([]), json!({})), 0).4, "0");
    assert_eq!(adds(&form(json!([row("", "", "", "pct", none.clone())]), json!({ "disc": "10" })), 0).4, "0");
    assert_eq!(adds(&form(json!([row("1", "100", "0", "pct", taxed("Zero", "0"))]), json!({})), 0).2, ["0"]);
    assert!(adds(&form(json!([row("1", "100", "0", "pct", none.clone())]), json!({})), 0).2.is_empty());
    let one = |r: Value, more: Value| problems(&form(json!([r]), more), 0);
    let is = |f: &str, k: &str| vec![(f.to_string(), k.to_string())];
    assert_eq!(one(row("x", "1", "0", "pct", none.clone()), json!({})), is("lines.0.qty", "bad.number"));
    assert_eq!(one(row("-1", "1", "0", "pct", none.clone()), json!({})), is("lines.0.qty", "bad.range"));
    assert_eq!(one(row("10000000", "0", "0", "pct", none.clone()), json!({})), is("lines.0.qty", "bad.range"));
    assert_eq!(one(row("1", "1.5", "0", "pct", none.clone()), json!({})), is("lines.0.rate", "bad.decimals"));
    assert_eq!(one(row("1", "1", "100.01", "pct", none.clone()), json!({})), is("lines.0.disc", "bad.disc_pct"));
    assert_eq!(one(row("2", "10", "21", "amt", none.clone()), json!({})), is("lines.0.disc", "bad.disc_big"));
    assert_eq!(one(row("1", "10", "0", "pct", none.clone()), json!({ "adjust": "-11" })), is("total", "bad.total_minus"));
    assert_eq!(one(row("1", "10", "0", "pct", none.clone()), json!({ "shipping": "-1" })), is("shipping", "bad.range"));
    assert_eq!(one(row("9999999.999", "999999999999", "0", "pct", none.clone()), json!({})), is("total", "bad.total_big"));
    assert_eq!(one(row("10", "999999999999", "0", "pct", taxed("T", "100")), json!({})), is("total", "bad.total_big"));
    assert_eq!(adds(&form(json!([row("9", "999999999999", "0", "pct", none)]), json!({ "adjust": "999999999999", "shipping": "9" })), 0).4, "9999999999999");
    // A heading holds no money.
    assert_eq!(adds(&form(json!([{ "kind": "header", "name": "h", "qty": "3", "rate": "5" }, row("1", "7", "0", "pct", Value::Null)]), json!({})), 0).4, "7");
}

#[test]
fn a_due_day_follows_the_terms() {
    let all = |day: &str| ["net15", "net30", "net45", "net60", "month_end", "next_month_end"].map(|t| calc::due(day, t).unwrap());
    assert_eq!(all("2026-12-29"), ["2027-01-13", "2027-01-28", "2027-02-12", "2027-02-27", "2026-12-31", "2027-01-31"]);
    assert_eq!((calc::due("2027-01-31", "net30").unwrap(), calc::due("2027-01-31", "next_month_end").unwrap()), ("2027-03-02".into(), "2027-02-28".into()));
    assert_eq!((calc::due("2028-01-31", "next_month_end").unwrap(), calc::due("2026-12-31", "month_end").unwrap()), ("2028-02-29".into(), "2026-12-31".into()));
    assert_eq!((calc::due("2026-12-29", "receipt"), calc::due("2026-12-29", "custom"), calc::due("2026-02-30", "net15")), (Some("2026-12-29".into()), None, None));
}

// ---------- documents ----------
#[test]
fn writes_a_quote_and_makes_its_invoice() {
    let app = App::test("ko");
    let boot = call(&app, "boot", json!({}));
    assert_eq!((&boot["empty"], &boot["settings"]["currency"], &boot["taxes"][0]["name"]), (&json!(true), &json!("KRW"), &json!("부가세")));
    let who = contact(&app, "초록지붕 카페");
    let mut doc = call(&app, "doc.new", json!({ "kind": "quote", "contact_id": who }));
    assert_eq!((&doc["number"], &doc["date"], &doc["due"], &doc["auto_number"]), (&json!("EST-000001"), &json!("2026-12-29"), &json!(""), &json!(true)));
    let mut first = line("로고", "1", "1200000");
    first["tax_id"] = boot["taxes"][0]["id"].clone();
    doc["lines"] = json!([first, { "kind": "header", "name": "덤" }, line("", "1", "0"), line("교정", "2.50", "4000")]);
    doc["note"] = json!("고맙습니다");
    let quote = save(&app, &doc)["id"].as_i64().unwrap();
    let kept = get(&app, quote);
    assert_eq!((&kept["total"], &kept["state"], &kept["next"], &kept["balance"]), (&json!("1330000"), &json!("draft"), &json!(["mail", "mark_sent"]), &json!("")));
    assert_eq!((kept["lines"].as_array().unwrap().len(), &kept["lines"][2]["qty"], &kept["lines"][0]["tax"]["name"]), (3, &json!("2.5"), &json!("부가세")));

    call(&app, "doc.mark", json!({ "ids": [quote], "to": "accepted" }))["skipped"][0]["key"].as_str().filter(|k| *k == "skip.not_sent").unwrap();
    call(&app, "doc.mark", json!({ "ids": [quote], "to": "sent" }));
    call(&app, "doc.mark", json!({ "ids": [quote], "to": "accepted" }));
    let form = call(&app, "doc.new", json!({ "kind": "invoice", "from_quote": quote }));
    assert_eq!((&form["number"], &form["quote_id"], &form["note"], &form["contact_id"], &form["due"]), (&json!("INV-000001"), &json!(quote), &json!("고맙습니다"), &json!(who), &json!("2026-12-29")));
    let made = save(&app, &form)["id"].as_i64().unwrap();
    let now = get(&app, quote);
    assert_eq!((&now["state"], &now["next"], &now["invoice"]["number"]), (&json!("invoiced"), &json!(["open_invoice"]), &json!("INV-000001")));
    assert_eq!(get(&app, made)["quote"]["id"], quote);
    // The second window that tried the same opens the first invoice.
    assert_eq!(save(&app, &form), json!({ "ok": false, "already": made }));
    // Without its invoice the quote is as it was before.
    call(&app, "doc.delete", json!({ "ids": [made] }));
    assert_eq!(get(&app, quote)["state"], "accepted");
    let again = save(&app, &call(&app, "doc.new", json!({ "from_quote": quote })));
    call(&app, "doc.void", json!({ "id": again["id"], "reason": "중복" }));
    assert_eq!(get(&app, quote)["state"], "invoiced");
    call(&app, "doc.delete", json!({ "ids": [quote] }));
    assert_eq!(get(&app, again["id"].as_i64().unwrap())["quote"], Value::Null);
}

#[test]
fn gives_each_number_once() {
    let app = App::test("en");
    let who = contact(&app, "Acme");
    let mut doc = call(&app, "doc.new", json!({ "kind": "invoice", "contact_id": who }));
    doc["lines"] = json!([line("a", "1", "10.00")]);
    let first = save(&app, &doc);
    assert_eq!((&first["number"], &first["renumbered"]), (&json!("INV-000001"), &Value::Null));
    let second = save(&app, &doc);
    assert_eq!((&second["number"], &second["renumbered"]), (&json!("INV-000002"), &json!("INV-000002")));
    doc["auto_number"] = json!(false);
    assert_eq!(stopped(&save(&app, &doc)), ("number".into(), "bad.number_taken".into()));
    // A higher number of the same kind moves the next one; a deleted document does not move it back.
    doc["number"] = json!("INV-999999");
    let high = save(&app, &doc)["id"].clone();
    call(&app, "doc.delete", json!({ "ids": [high] }));
    assert_eq!(call(&app, "doc.new", json!({ "kind": "invoice" }))["number"], "INV-1000000");
    doc["number"] = json!("X-1");
    save(&app, &doc);
    assert_eq!(call(&app, "doc.new", json!({ "kind": "invoice" }))["number"], "INV-1000000");
    // A void one keeps its number, and quotes count apart.
    call(&app, "doc.void", json!({ "id": first["id"], "reason": "x" }));
    doc["number"] = json!("INV-000001");
    assert_eq!(stopped(&save(&app, &doc)).1, "bad.number_taken");
    doc["kind"] = json!("quote");
    assert_eq!(save(&app, &doc)["ok"], true);
}

#[test]
fn refuses_a_form_that_is_not_whole() {
    let app = App::test("ko");
    let who = contact(&app, "A");
    let good = json!({ "kind": "invoice", "number": "N-1", "date": "2026-12-29", "due": "2026-12-29", "terms": "receipt", "contact_id": who, "currency": "KRW", "lines": [line("a", "1", "10")] });
    let with = |k: &str, v: Value| {
        let mut doc = good.clone();
        doc[k] = v;
        stopped(&save(&app, &doc))
    };
    let is = |f: &str, k: &str| (f.to_string(), k.to_string());
    assert_eq!(with("contact_id", Value::Null), is("contact", "bad.contact"));
    assert_eq!(with("number", json!("")), is("number", "bad.number_empty"));
    assert_eq!(with("number", json!("x".repeat(41))), is("number", "bad.number_long"));
    assert_eq!(with("date", json!("2026-02-30")), is("date", "bad.date"));
    assert_eq!(with("due", json!("2026-12-28")), is("due", "bad.due_before"));
    assert_eq!(with("lines", json!([])), is("lines", "bad.no_lines"));
    assert_eq!(with("lines", json!([{ "kind": "header", "name": "only" }])), is("lines", "bad.no_lines"));
    assert_eq!(with("lines", json!([line("a", "1", "1"), line("", "1", "5")])), is("lines.1.name", "bad.line_name"));
    assert_eq!(with("lines", json!(vec![line("a", "1", "1"); 101])), is("lines", "bad.too_many_lines"));
    assert_eq!(with("adjust", json!("-11")), is("total", "bad.total_minus"));
    assert_eq!(with("note", json!("x".repeat(2001))), is("note", "bad.too_long"));
    assert_eq!(list(&app, "invoice", "all").len(), 0);
    assert_eq!(save(&app, &good)["ok"], true);
}

#[test]
fn keeps_what_was_sent_as_it_was() {
    let app = App::test("ko");
    let who = contact(&app, "옛 이름");
    let id = invoice(&app, who, "2026-12-01", "2026-12-31", "1000");
    let draft = save(&app, &json!({ "kind": "invoice", "number": "D", "date": "2026-12-01", "contact_id": who, "currency": "KRW", "lines": [line("a", "1", "1")] }))["id"].as_i64().unwrap();
    call(&app, "contact.save", json!({ "contact": { "id": who, "company": "새 이름" } }));
    call(&app, "settings.save", json!({ "settings": { "me": { "company": "나" }, "look": { "color": "blue" } } }));
    let paper = |id: i64| app.look(|x| crate::prints::printed(x, id)).unwrap();
    assert_eq!((&paper(id)["to"]["company"], &paper(id)["me"]["company"], &paper(id)["look"]["color"]), (&json!("옛 이름"), &json!(""), &json!("black")));
    assert_eq!((&paper(draft)["to"]["company"], &paper(draft)["look"]["color"]), (&json!("새 이름"), &json!("blue")));
    save(&app, &call(&app, "doc.edit", json!({ "id": id })));
    assert_eq!((&paper(id)["to"]["company"], &paper(id)["me"]["company"]), (&json!("새 이름"), &json!("나")));
    assert_eq!(get(&app, id)["state"], "sent");
}

#[test]
fn a_copy_starts_today() {
    let app = App::test("ko");
    let who = contact(&app, "A");
    let mut doc = call(&app, "doc.new", json!({ "kind": "quote", "contact_id": who }));
    doc["date"] = json!("2026-12-01");
    doc["due"] = json!("2026-12-11");
    doc["lines"] = json!([line("a", "1", "10")]);
    let id = save(&app, &doc)["id"].clone();
    call(&app, "doc.mark", json!({ "ids": [id], "to": "sent" }));
    let old = get(&app, id.as_i64().unwrap());
    assert_eq!((&old["state"], &old["next"]), (&json!("expired"), &json!(["extend", "convert"])));
    let copy = call(&app, "doc.new", json!({ "copy_of": id }));
    assert_eq!((&copy["date"], &copy["due"], &copy["status"], &copy["id"], &copy["number"]), (&json!("2026-12-29"), &json!("2027-01-08"), &json!("draft"), &Value::Null, &json!("EST-000002")));
    // Later valid again, and a declined one becomes a draft when it is changed.
    let mut form = call(&app, "doc.edit", json!({ "id": id }));
    form["due"] = json!("2026-12-30");
    save(&app, &form);
    assert_eq!(get(&app, id.as_i64().unwrap())["state"], "sent");
    call(&app, "doc.mark", json!({ "ids": [id], "to": "declined" }));
    save(&app, &call(&app, "doc.edit", json!({ "id": id })));
    assert_eq!(get(&app, id.as_i64().unwrap())["state"], "draft");
}

#[test]
fn tells_two_windows_apart() {
    let app = App::test("ko");
    let who = contact(&app, "A");
    let id = invoice(&app, who, "2026-12-01", "2026-12-31", "1000");
    let mut mine = call(&app, "doc.edit", json!({ "id": id }));
    let mut theirs = mine.clone();
    theirs["note"] = json!("그쪽");
    theirs["lines"][0]["rate"] = json!("3000");
    save(&app, &theirs);
    // A payment alone is no change of the document.
    pay(&app, id, "2026-12-20", "2500");
    mine["ref"] = json!("PO");
    let out = save(&app, &mine);
    assert_eq!((&out["conflict"]["gone"], &out["conflict"]["fields"], &out["conflict"]["current"]["note"]), (&json!(false), &json!(["lines", "note", "total"]), &json!("그쪽")));
    // Mine over theirs goes through the rules again: 1,000 is less than what was paid.
    let force = |doc: &Value| call(&app, "doc.save", json!({ "doc": doc, "force": true }));
    let out = force(&mine);
    assert_eq!((stopped(&out).1.as_str(), &out["problems"][0]["vars"]), ("bad.below_paid", &json!({ "n": "2500", "currency": "KRW" })));
    mine["lines"][0]["rate"] = json!("2500");
    assert_eq!(force(&mine)["ok"], true);
    assert_eq!((&get(&app, id)["state"], &get(&app, id)["ref"]), (&json!("paid"), &json!("PO")));
    let fresh = invoice(&app, who, "2026-12-01", "2026-12-31", "1000");
    let mut form = call(&app, "doc.edit", json!({ "id": fresh }));
    call(&app, "doc.delete", json!({ "ids": [fresh] }));
    assert_eq!(save(&app, &form)["conflict"]["gone"], true);
    form["note"] = json!("다시");
    let again = call(&app, "doc.save", json!({ "doc": form, "as_new": true }));
    assert_eq!((&again["ok"], &get(&app, again["id"].as_i64().unwrap())["note"]), (&json!(true), &json!("다시")));
    let old = call(&app, "contact.get", json!({ "id": who }));
    call(&app, "contact.save", json!({ "contact": { "id": who, "company": "A", "phone": "1", "rev": old["rev"] } }));
    let late = call(&app, "contact.save", json!({ "contact": { "id": who, "company": "B", "rev": old["rev"] } }));
    assert_eq!((&late["conflict"]["fields"], &late["conflict"]["current"]["docs"]), (&json!(["emails", "phone"]), &json!(2)));
    let tax = |tax: Value, force: bool| call(&app, "tax.save", json!({ "tax": tax, "force": force }));
    let id = tax(json!({ "name": "T", "rate": "5" }), false)["id"].clone();
    tax(json!({ "id": id, "name": "T", "rate": "6", "rev": 1 }), false);
    let mine = json!({ "id": id, "name": "U", "rate": "5", "rev": 1 });
    let late = tax(mine.clone(), false);
    assert_eq!((&late["conflict"]["fields"], &late["conflict"]["current"]["rate"]), (&json!(["rate"]), &json!("6")));
    assert_eq!((&tax(mine, true)["ok"], &tax(json!({ "id": 99, "name": "x", "rate": "1" }), false)["conflict"]["gone"]), (&json!(true), &json!(true)));
}

// ---------- money received ----------
#[test]
fn takes_payments_until_nothing_is_left() {
    let app = App::test("ko");
    let who = contact(&app, "A");
    let id = invoice(&app, who, "2026-12-20", "2026-12-31", "1835500");
    assert_eq!(get(&app, id)["actions"], json!(["edit", "mail", "remind", "pdf", "pay", "writeoff", "copy", "void", "delete"]));
    pay(&app, id, "2026-12-21", "1000000");
    let now = get(&app, id);
    assert_eq!((&now["balance"], &now["state"], &now["paid"]), (&json!("835500"), &json!("partial"), &json!("1000000")));
    assert!(!now["actions"].as_array().unwrap().contains(&json!("void")));
    let over = pay(&app, id, "2026-12-22", "835501");
    assert_eq!((stopped(&over).1.as_str(), &over["problems"][0]["vars"]["n"]), ("bad.over_balance", &json!("835500")));
    assert_eq!((stopped(&pay(&app, id, "2026-12-22", "0")).1, stopped(&pay(&app, id, "2026-12-22", "-5")).1), ("bad.above_zero".into(), "bad.above_zero".into()));
    let fee = |fee: &str| call(&app, "payment.save", json!({ "payment": { "doc_id": id, "date": "2026-12-22", "amount": "500", "fee": fee } }));
    assert_eq!((stopped(&fee("501")).1, &fee("500")["ok"]), ("bad.fee".into(), &json!(true)));
    // Money on a day to come: not received yet, but promised.
    pay(&app, id, "2026-12-30", "800000");
    assert_eq!((&get(&app, id)["balance"], stopped(&pay(&app, id, "2026-12-29", "35001")).1), (&json!("835000"), "bad.over_balance".into()));
    let new = call(&app, "payment.new", json!({ "doc_id": id }));
    assert_eq!((&new["balance"], &new["room"], &new["payment"]["amount"], &new["payment"]["no"]), (&json!("835000"), &json!("35000"), &json!("35000"), &json!(4)));
    let off = |date: &str| call(&app, "doc.writeoff", json!({ "id": id, "date": date, "reason": "폐업" }));
    assert_eq!(stopped(&off("2026-12-29")).1, "bad.scheduled_payment");
    set_day(&app, "2026-12-30");
    assert_eq!(get(&app, id)["balance"], "35000");
    assert_eq!((stopped(&off("2026-12-19")).1, stopped(&off("2026-12-31")).1), ("bad.writeoff_date".into(), "bad.writeoff_date".into()));
    assert_eq!(off("2026-12-30")["ok"], true);
    let now = get(&app, id);
    assert_eq!((&now["state"], &now["writeoff"], &now["paid"], &now["actions"]), (&json!("paid"), &json!("35000"), &json!("1800500"), &json!(["edit", "mail", "pdf", "unwriteoff", "copy", "delete"])));
    let mut form = call(&app, "doc.edit", json!({ "id": id }));
    form["note"] = json!("글만");
    assert_eq!(save(&app, &form)["ok"], true);
    let mut form = call(&app, "doc.edit", json!({ "id": id }));
    form["lines"][0]["rate"] = json!("1835501");
    assert_eq!(stopped(&save(&app, &form)).1, "bad.written_off");
    form["currency"] = json!("USD");
    assert_eq!(stopped(&save(&app, &form)).1, "bad.currency_paid");
    call(&app, "doc.unwriteoff", json!({ "id": id }));
    assert_eq!(get(&app, id)["balance"], "35000");
    let out = call(&app, "doc.delete", json!({ "ids": [id] }));
    assert_eq!((&out["done"], &out["skipped"][0]["key"], &out["skipped"][0]["payments"]), (&json!(0), &json!("skip.has_payments"), &json!(3)));
    assert_eq!(stopped(&call(&app, "doc.void", json!({ "id": id, "reason": "x" }))).1, "bad.void_paid");
    // Changing and removing payments count again.
    let all = get(&app, id)["payments"].clone();
    let mut big = all[2].clone();
    big["amount"] = json!("900000");
    assert_eq!(call(&app, "payment.save", json!({ "payment": big }))["ok"], true);
    assert_eq!(get(&app, id)["balance"], "135000");
    assert_eq!(call(&app, "payment.save", json!({ "payment": big }))["conflict"]["fields"], json!(["amount"]));
    let every: Vec<&Value> = all.as_array().unwrap().iter().map(|p| &p["id"]).collect();
    assert_eq!(call(&app, "payment.delete", json!({ "ids": every }))["done"], 3);
    assert_eq!((&get(&app, id)["state"], &get(&app, id)["balance"]), (&json!("sent"), &json!("1835500")));
}

#[test]
fn a_draft_is_sent_before_it_is_paid() {
    let app = App::test("ko");
    let who = contact(&app, "A");
    let mut doc = call(&app, "doc.new", json!({ "kind": "invoice", "contact_id": who }));
    doc["lines"] = json!([line("a", "1", "0")]);
    let free = save(&app, &doc)["id"].as_i64().unwrap();
    call(&app, "doc.mark", json!({ "ids": [free], "to": "sent" }));
    assert_eq!(get(&app, free)["state"], "paid");
    let mut doc = call(&app, "doc.new", json!({ "kind": "invoice", "contact_id": who }));
    doc["lines"] = json!([line("a", "1", "500")]);
    let id = save(&app, &doc)["id"].as_i64().unwrap();
    assert_eq!(call(&app, "payment.new", json!({ "doc_id": id }))["draft"], true);
    assert_eq!(pay(&app, id, "2026-12-29", "500"), json!({ "ok": false, "draft": true }));
    let out = call(&app, "payment.save", json!({ "payment": { "doc_id": id, "date": "2026-12-29", "amount": "500" }, "mark_sent": true }));
    assert_eq!((&out["ok"], &get(&app, id)["state"]), (&json!(true), &json!("paid")));
}

#[test]
fn a_status_goes_one_step_back() {
    let app = App::test("ko");
    let who = contact(&app, "A");
    let ids: Vec<Value> = (0..3)
        .map(|_| {
            let mut doc = call(&app, "doc.new", json!({ "kind": "invoice", "contact_id": who }));
            doc["lines"] = json!([line("a", "1", "500")]);
            save(&app, &doc)["id"].clone()
        })
        .collect();
    call(&app, "doc.mark", json!({ "ids": [ids[0]], "to": "sent" }));
    let out = call(&app, "doc.mark", json!({ "ids": ids, "to": "sent" }));
    assert_eq!((&out["done"], &out["skipped"][0]["key"]), (&json!(2), &json!("skip.not_draft")));
    call(&app, "undo", json!({ "undo": out["undo"] }));
    assert_eq!(list(&app, "invoice", "draft").len(), 2);
    assert_eq!(fails(&app, "undo", json!({ "undo": out["undo"] })), "error.undo_late");
    // Not when money came in between.
    let out = call(&app, "doc.mark", json!({ "ids": [ids[1]], "to": "sent" }));
    pay(&app, ids[1].as_i64().unwrap(), "2026-12-29", "1");
    assert_eq!(fails(&app, "undo", json!({ "undo": out["undo"] })), "error.undo_late");
    call(&app, "doc.void", json!({ "id": ids[2], "reason": "실수" }));
    let gone = get(&app, ids[2].as_i64().unwrap());
    assert_eq!((&gone["state"], &gone["void_reason"], &gone["actions"]), (&json!("void"), &json!("실수"), &json!(["pdf", "unvoid", "copy", "delete"])));
    assert_eq!(stopped(&save(&app, &call(&app, "doc.edit", json!({ "id": ids[2] })))).1, "bad.void_edit");
    call(&app, "doc.mark", json!({ "ids": [ids[2]], "to": "unvoid" }));
    assert_eq!(get(&app, ids[2].as_i64().unwrap())["state"], "draft");
    assert_eq!(fails(&app, "doc.mark", json!({ "ids": (1..=201).collect::<Vec<_>>(), "to": "sent" })), "error.too_many");
}

// ---------- lists and reports ----------
#[test]
fn counts_late_days_by_the_calendar() {
    let app = App::test("ko");
    let who = contact(&app, "A");
    let dues = [("2026-12-28", 1, "b1"), ("2026-12-14", 15, "b1"), ("2026-12-13", 16, "b2"), ("2026-11-29", 30, "b2"), ("2026-11-28", 31, "b3"), ("2026-11-14", 45, "b3"), ("2026-11-13", 46, "b4")];
    for (due, days, _) in dues {
        let row = get(&app, invoice(&app, who, "2026-11-01", due, "100"));
        assert_eq!((&row["state"], &row["days"]), (&json!("overdue"), &json!(days)), "{due}");
    }
    assert_eq!(get(&app, invoice(&app, who, "2026-11-01", "2026-12-29", "100"))["state"], "due_today");
    invoice(&app, who, "2026-11-01", "2026-12-30", "100");
    invoice(&app, who, "2026-11-01", "2027-01-28", "100");
    invoice(&app, who, "2026-11-01", "2027-01-29", "100");
    let found = call(&app, "aging", json!({}));
    assert_eq!(found["sum"], json!({ "current": "400", "b1": "200", "b2": "200", "b3": "200", "b4": "100", "total": "1100" }));
    assert_eq!(found["groups"].as_array().unwrap().iter().map(|g| s(g, "bucket")).collect::<Vec<_>>(), ["b4", "b3", "b2", "b1", "current"]);
    assert_eq!(call(&app, "aging", json!({ "span": 30 }))["sum"]["b1"], "400");
    // From the date of the invoice: 58 days for all of them.
    assert_eq!(call(&app, "aging", json!({ "by": "date" }))["sum"]["b4"], "1100");
    let strip = call(&app, "docs.list", json!({ "kind": "invoice" }))["strip"].clone();
    assert_eq!((&strip["total"], &strip["today"], &strip["soon30"], &strip["overdue"], &strip["average_days"]), (&json!("1100"), &json!("100"), &json!("200"), &json!("700"), &Value::Null));
    let near = |w: &str| call(&app, "docs.list", json!({ "kind": "invoice", "when": w }))["total"].clone();
    assert_eq!((near("today"), near("soon30"), near("overdue")), (json!(1), json!(2), json!(7)));
    set_day(&app, "2026-12-30");
    assert_eq!(list(&app, "invoice", "overdue").len(), 8);
}

#[test]
fn averages_the_wait_and_what_is_usual() {
    let app = App::test("ko");
    let who = contact(&app, "A");
    let done = |date: &str, due: &str, paid: &str| {
        let id = invoice(&app, who, date, due, "100");
        assert_eq!(pay(&app, id, paid, "100")["ok"], true);
    };
    let average = || call(&app, "docs.list", json!({ "kind": "invoice" }))["strip"]["average_days"].clone();
    done("2026-11-01", "2026-11-05", "2026-11-08"); // 7 days, 3 late
    done("2026-11-01", "2026-11-16", "2026-11-21"); // 20 days, 5 late
    let late = invoice(&app, who, "2026-12-01", "2026-12-20", "100"); // 9 late now
    let usual = || {
        app.look(|x| Ok(docs::usual_late(&docs::rows(x, "true", [])?, Some(who), &x.today))).unwrap()
    };
    assert_eq!(usual(), None);
    done("2026-11-01", "2026-11-22", "2026-12-02"); // 31 days, 10 late
    assert_eq!((average(), usual()), (json!(19), Some(6)));
    assert_eq!(get(&app, late)["days"], 9);
    // Paid before it was written: 0 days. Given up and free ones do not count.
    done("2026-12-10", "2026-12-20", "2026-12-01");
    call(&app, "doc.writeoff", json!({ "id": late, "date": "2026-12-29", "reason": "x" }));
    invoice(&app, who, "2026-01-01", "2026-01-01", "0");
    assert_eq!(average(), 15);
}

#[test]
fn looks_back_to_a_day() {
    let app = App::test("ko");
    let who = contact(&app, "A");
    let id = invoice(&app, who, "2026-11-01", "2026-11-14", "100000");
    pay(&app, id, "2026-12-20", "100000");
    invoice(&app, who, "2026-12-15", "2026-12-15", "5");
    let on = |day: &str| call(&app, "aging", json!({ "as_of": day }));
    assert_eq!((&on("2026-12-10")["groups"][0]["rows"][0]["age"], &on("2026-12-10")["sum"]["total"], &on("2026-12-10")["sum"]["b2"]), (&json!(26), &json!("100000"), &json!("100000")));
    assert_eq!((&on("2026-12-29")["sum"]["total"], &on("2030-01-01")["as_of"]), (&json!("5"), &json!("2026-12-29")));
}

#[test]
fn a_statement_runs_from_what_was_open() {
    let app = App::test("ko");
    let who = contact(&app, "A");
    invoice(&app, who, "2026-11-10", "2026-11-30", "300000");
    let id = invoice(&app, who, "2026-12-05", "2026-12-31", "1835500");
    pay(&app, id, "2026-12-05", "1000000");
    pay(&app, id, "2026-12-30", "5");
    let of = |from: &str, to: &str| json!({ "contact_id": who, "from": from, "to": to });
    let found = call(&app, "statement", of("2026-12-01", "2026-12-31"));
    assert_eq!((&found["opening"], &found["invoiced"], &found["received"], &found["closing"]), (&json!("300000"), &json!("1835500"), &json!("1000000"), &json!("1135500")));
    let rows: Vec<(String, String)> = found["rows"].as_array().unwrap().iter().map(|r| (s(r, "what"), s(r, "balance"))).collect();
    assert_eq!(rows, [("invoice".into(), "2135500".into()), ("payment".into(), "1135500".into())]);
    assert_eq!(fails(&app, "statement", of("2026-12-31", "2026-12-01")), "bad.span");
    // Paid in advance.
    let early = invoice(&app, who, "2026-12-20", "2026-12-20", "10");
    pay(&app, early, "2026-10-01", "10");
    assert_eq!(call(&app, "statement", of("2026-10-01", "2026-10-31"))["closing"], "-10");
}

#[test]
fn never_adds_two_currencies() {
    let app = App::test("ko");
    let who = contact(&app, "A");
    invoice(&app, who, "2026-12-01", "2026-12-31", "1000");
    let one = call(&app, "docs.list", json!({ "kind": "invoice" }))["strip"].clone();
    assert_eq!(one["currencies"], json!(["KRW"]));
    let far = call(&app, "contact.save", json!({ "contact": { "name": "Ana", "currency": "usd", "terms": "net15" } }))["id"].clone();
    let mut doc = call(&app, "doc.new", json!({ "kind": "invoice", "contact_id": far }));
    assert_eq!((&doc["currency"], &doc["terms"], &doc["due"]), (&json!("USD"), &json!("net15"), &json!("2027-01-13")));
    doc["lines"] = json!([line("a", "1", "12.5")]);
    let id = save(&app, &doc)["id"].clone();
    call(&app, "doc.mark", json!({ "ids": [id], "to": "sent" }));
    let strip = |c: &str| call(&app, "docs.list", json!({ "kind": "invoice", "currency": c }))["strip"].clone();
    assert_eq!((&strip("")["currencies"], &strip("")["total"], &strip("USD")["total"]), (&json!(["KRW", "USD"]), &json!("1000"), &json!("12.50")));
    assert_eq!(call(&app, "home", json!({ "currency": "USD" }))["aging"]["buckets"]["current"], "12.50");
    assert_eq!(call(&app, "docs.list", json!({ "kind": "invoice", "when": "soon30", "currency": "USD" }))["total"], 1);
}

#[test]
fn finds_sorts_and_filters() {
    let app = App::test("ko");
    let (a, b) = (contact(&app, "Blue Cafe"), contact(&app, "가게"));
    let one = invoice(&app, a, "2026-12-01", "2026-12-10", "300");
    let two = invoice(&app, b, "2026-12-01", "2026-12-31", "100");
    let three = invoice(&app, b, "2026-12-03", "2026-12-31", "200");
    pay(&app, one, "2026-12-02", "1");
    pay(&app, two, "2026-12-02", "100");
    let ids = |args: Value| {
        let mut all = json!({ "kind": "invoice" });
        for (k, v) in args.as_object().unwrap() {
            all[k] = v.clone();
        }
        call(&app, "docs.list", all)["rows"].as_array().unwrap().iter().map(|r| r["id"].as_i64().unwrap()).collect::<Vec<_>>()
    };
    assert_eq!(ids(json!({})), [three, two, one]);
    assert_eq!(ids(json!({ "sort": "date", "dir": "asc" })), [two, one, three]);
    assert_eq!(ids(json!({ "sort": "total", "dir": "asc" })), [two, three, one]);
    assert_eq!((ids(json!({ "filter": "unpaid" })), ids(json!({ "filter": "partial" })), ids(json!({ "filter": "overdue" })), ids(json!({ "filter": "paid" }))), (vec![three, one], vec![one], vec![one], vec![two]));
    assert_eq!((ids(json!({ "q": "bLuE" })), ids(json!({ "q": "inv-000002" })), ids(json!({ "q": "WORK" })).len()), (vec![one], vec![two], 3));
    assert_eq!((ids(json!({ "q": "가게", "filter": "paid" })), ids(json!({ "contact_id": a })), ids(json!({ "q": "없음" })).len()), (vec![two], vec![one], 0));
    let rates = call(&app, "past_rates", json!({ "name": "Work", "contact_id": a }))["rows"].clone();
    assert_eq!((rates.as_array().unwrap().len(), &rates[0]["rate"], &rates[0]["contact"]), (3, &json!("300"), &json!("Blue Cafe")));
}

#[test]
fn lists_five_thousand_within_a_second() {
    let app = App::test("ko");
    call(&app, "sample.load", json!({}));
    let c = app.db().unwrap();
    c.execute_batch(
        "WITH RECURSIVE n (i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 5000)
         INSERT INTO docs (kind, number, date, due, contact_id, currency, status, total, created, updated)
         SELECT 'invoice', 'N-' || i, date('2026-12-29', '-' || (i % 700) || ' days'), date('2026-12-29', '-' || (i % 600) || ' days'), 1 + i % 4, 'KRW', 'sent', '1000', i, i FROM n;
         INSERT INTO lines (doc_id, pos, name, rate) SELECT docs.id, p.value, 'line ' || p.value, '1000' FROM docs, json_each('[1,2,3,4,5]') p WHERE number LIKE 'N-%';
         INSERT INTO payments (no, doc_id, date, amount, created, updated) SELECT id, id, '2026-12-01', '500', 1, 1 FROM docs WHERE number LIKE 'N-%' AND id % 2 = 0;",
    )
    .unwrap();
    for args in [json!({ "kind": "invoice" }), json!({ "kind": "invoice", "q": "line 5", "sort": "contact" })] {
        let at = Instant::now();
        assert_eq!(call(&app, "docs.list", args)["rows"].as_array().unwrap().len(), 200);
        assert!(at.elapsed() < Duration::from_secs(1), "{:?}", at.elapsed());
    }
    for method in ["boot", "home", "aging", "care.list"] {
        let at = Instant::now();
        call(&app, method, json!({}));
        assert!(at.elapsed() < Duration::from_secs(1), "{method}: {:?}", at.elapsed());
    }
}

// ---------- customers, items, taxes, settings ----------
#[test]
fn keeps_customers_with_documents() {
    let app = App::test("ko");
    let who = contact(&app, "A");
    invoice(&app, who, "2026-12-01", "2026-12-31", "700");
    assert_eq!(call(&app, "contact.save", json!({ "contact": { "name": "a" } }))["same_name"], true);
    assert_eq!(stopped(&call(&app, "contact.save", json!({ "contact": { "phone": "1" } }))).1, "bad.name");
    assert_eq!(stopped(&call(&app, "contact.save", json!({ "contact": { "name": "B", "emails": ["ok@a.kr", "no@"] } }))), ("emails.1".into(), "bad.email".into()));
    let out = call(&app, "contact.delete", json!({ "ids": [who, who + 1] }));
    assert_eq!((&out["done"], &out["skipped"][0]["key"]), (&json!(1), &json!("skip.has_docs")));
    call(&app, "contact.hide", json!({ "ids": [who], "hidden": true }));
    let page = call(&app, "contact.get", json!({ "id": who }));
    assert_eq!((&page["hidden"], &page["unpaid"][0]["amount"], &page["docs"], page["months"].as_array().unwrap().len()), (&json!(true), &json!("700"), &json!(1), 6));
    assert_eq!((&page["months"][5], &page["months_currency"]), (&json!({ "month": "2026-12", "invoiced": "700", "received": "0" }), &json!("KRW")));
}

#[test]
fn a_line_outlives_its_tax_and_item() {
    let app = App::test("ko");
    let who = contact(&app, "A");
    let tax = |name: &str, rate: &str| call(&app, "tax.save", json!({ "tax": { "name": name, "rate": rate } }))["id"].clone();
    let (a, b) = (tax("A", "5"), tax("B", "2.5"));
    let group = |parts: Value| call(&app, "tax.save", json!({ "tax": { "name": "A+B", "parts": parts } }));
    assert_eq!(stopped(&group(json!([a]))).1, "bad.tax_parts");
    let both = group(json!([a, b]))["id"].clone();
    assert_eq!(stopped(&call(&app, "tax.save", json!({ "tax": { "name": "C", "rate": "100.5" } }))).1, "bad.tax_rate");
    let item = call(&app, "item.save", json!({ "item": { "name": "x", "rate": "100", "tax_id": both } }))["id"].clone();
    let mut work = line("x", "1", "1000");
    work["tax_id"] = both.clone();
    work["item_id"] = item.clone();
    let doc = json!({ "kind": "invoice", "number": "1", "date": "2026-12-29", "contact_id": who, "currency": "KRW", "lines": [work] });
    let id = save(&app, &doc)["id"].as_i64().unwrap();
    assert_eq!(get(&app, id)["total"], "1075");
    assert_eq!(call(&app, "tax.delete", json!({ "id": a }))["done"], 2);
    call(&app, "item.delete", json!({ "ids": [item] }));
    let names: Vec<String> = call(&app, "boot", json!({}))["taxes"].as_array().unwrap().iter().map(|t| s(t, "name")).collect();
    assert_eq!(names, ["부가세", "B"]);
    // Saving again keeps the tax that is gone; a new line cannot get it.
    save(&app, &call(&app, "doc.edit", json!({ "id": id })));
    assert_eq!((&get(&app, id)["total"], &get(&app, id)["lines"][0]["item_id"]), (&json!("1075"), &Value::Null));
    let bare = call(&app, "calc", json!({ "doc": { "currency": "KRW", "lines": [{ "qty": "1", "rate": "1000", "tax_id": both }] } }));
    assert_eq!((&bare["total"], &bare["problems"]), (&json!("1000"), &json!([])));
}

#[test]
fn settings_change_part_by_part() {
    let app = App::test("ja");
    let boot = call(&app, "boot", json!({}));
    assert_eq!((&boot["settings"]["currency"], boot["taxes"].as_array().unwrap().len()), (&json!("JPY"), 2));
    let save = |v: Value| call(&app, "settings.save", json!({ "settings": v }));
    let rev = save(json!({ "simple": true }))["settings"]["rev"].clone();
    assert_eq!(rev, 1);
    let now = save(json!({ "me": { "name": "나" }, "rev": rev }))["settings"].clone();
    assert_eq!((&now["me"]["name"], &now["simple"], &now["rev"]), (&json!("나"), &json!(true), &json!(2)));
    assert_eq!(save(json!({ "me": { "name": "너" }, "rev": rev }))["conflict"]["fields"], json!(["me"]));
    assert_eq!(stopped(&save(json!({ "numbers": { "quote": { "prefix": "12345678901" } } }))).1, "bad.prefix_long");
    assert_eq!(stopped(&save(json!({ "numbers": { "quote": { "next": "1a" } } }))).1, "bad.number");
    assert_eq!(fails(&app, "settings.save", json!({ "settings": { "me": { "logo": "data:image/gif;base64,AAAA" } } })), "error.logo_big");
    let png = "data:image/png;base64,iVBORw0KGgo=";
    assert_eq!(save(json!({ "me": { "logo": png } }))["settings"]["me"]["logo"], png);
    assert_eq!(call(&app, "boot", json!({}))["settings"]["me"]["logo"], png);
    // Documents point to the logo and do not carry it.
    assert!(app.look(|x| crate::prints::now_printed(x, None)).unwrap()["me"]["logo"].as_str().unwrap().starts_with('@'));
}

#[test]
fn asks_the_app_where_the_person_lives() {
    for (country, lang, currency) in [("FR", "en", "EUR"), ("", "pt-BR", "BRL"), ("DE", "ko", "USD"), ("", "zh-Hans", "CNY"), ("", "es", "EUR")] {
        let app = App::test(lang);
        *lock(&app.host.stand_in) = Some(Arc::new(move |_| Ok(json!({ "country": country }))));
        assert_eq!(call(&app, "boot", json!({}))["settings"]["currency"], currency, "{country} {lang}");
    }
}

// ---------- notes, files, drafts, sample ----------
#[test]
fn remembers_what_happened() {
    let app = App::test("ko");
    let who = contact(&app, "A");
    let id = invoice(&app, who, "2026-12-01", "2026-12-31", "700");
    call(&app, "note.add", json!({ "doc_id": id, "text": "전화함" }));
    call(&app, "note.add", json!({ "contact_id": who, "text": "단골" }));
    assert_eq!(fails(&app, "note.add", json!({ "doc_id": id, "text": " " })), "error.nothing");
    let expect = |date: &str| call(&app, "doc.expect", json!({ "id": id, "date": date, "note": "월급날", "quiet": true }));
    assert_eq!((stopped(&expect("2026-12-29")).1, &expect("2027-01-02")["ok"]), ("bad.expect_past".into(), &json!(true)));
    call(&app, "doc.reminded", json!({ "id": id }));
    let now = get(&app, id);
    assert_eq!((&now["expect"], &now["reminders"], &now["reminded_on"]), (&json!({ "date": "2027-01-02", "note": "월급날", "quiet": true }), &json!(1), &json!("2026-12-29")));
    set_day(&app, "2027-01-03");
    assert_eq!(get(&app, id)["expect"]["quiet"], false);
    let rows = call(&app, "history", json!({ "doc_id": id }))["rows"].clone();
    let keys: Vec<String> = rows.as_array().unwrap().iter().map(|r| s(r, "key")).collect();
    assert_eq!(keys, ["history.reminded", "history.expect", "", "history.sent", "history.created"]);
    let all = call(&app, "history", json!({ "contact_id": who }))["rows"].as_array().unwrap().len();
    assert_eq!(all, 7);
    // The record stays, a note can go.
    for r in rows.as_array().unwrap() {
        call(&app, "note.delete", json!({ "id": r["id"] }));
    }
    assert_eq!(call(&app, "history", json!({ "doc_id": id }))["rows"].as_array().unwrap().len(), 4);
}

#[test]
fn every_history_and_reason_has_its_text() {
    let texts = App::test("ko").env().texts;
    let src = [include_str!("save.rs"), include_str!("pays.rs"), include_str!("people.rs"), include_str!("notes.rs"), include_str!("settings.rs"), include_str!("report.rs"), include_str!("calc.rs"), include_str!("docs.rs"), include_str!("prints.rs"), include_str!("ask.rs"), include_str!("tools.rs"), include_str!("sample.rs")].concat();
    for word in src.split('"').filter(|w| ["bad.", "error.", "skip.", "card.", "sample."].iter().any(|p| w.starts_with(p)) && w.bytes().all(|b| b.is_ascii_lowercase() || b == b'.' || b == b'_') && !w.ends_with(['.', '_'])) {
        assert_ne!(texts.t("ko", word, &[]), word);
    }
}

#[test]
fn every_note_of_the_record_has_its_text() {
    let texts = App::test("ko").env().texts;
    let src = [include_str!("save.rs"), include_str!("pays.rs"), include_str!("people.rs"), include_str!("notes.rs"), include_str!("sample.rs")].concat();
    let mut n = 0;
    for part in src.split("log(x, ").skip(1).chain(src.split("log_contact(x, ").skip(1)) {
        let call = part.split(['\n', ';']).next().unwrap();
        for word in call.split("json!").next().unwrap().split('"').skip(1).step_by(2).filter(|w| !w.ends_with("id")) {
            assert_ne!(texts.t("ko", &format!("history.{word}"), &[]), format!("history.{word}"));
            n += 1;
        }
    }
    assert!(n > 20, "{n}");
}

#[test]
fn holds_three_files_with_a_document() {
    let app = App::test("ko");
    let who = contact(&app, "A");
    let add = |doc: Value| app.call("file.add", &json!({ "doc_id": doc, "name": "../계약/서.txt", "b64": "bm90ZXM=" }));
    let loose = add(Value::Null).unwrap()["file"].clone();
    assert_eq!((&loose["name"], &loose["size"]), (&json!("서.txt"), &json!(5)));
    let doc = json!({ "kind": "invoice", "number": "1", "date": "2026-12-29", "contact_id": who, "currency": "KRW", "lines": [line("x", "1", "1")], "files": [loose] });
    let id = save(&app, &doc)["id"].clone();
    add(id.clone()).unwrap();
    add(id.clone()).unwrap();
    assert_eq!(add(id.clone()).unwrap_err().1, "error.files_full");
    assert_eq!(get(&app, id.as_i64().unwrap())["files"].as_array().unwrap().len(), 3);
    assert_eq!(call(&app, "docs.list", json!({ "kind": "invoice" }))["rows"][0]["files"], 3);
    let out = call(&app, "file.save", json!({ "id": loose["id"] }));
    assert_eq!(std::fs::read_to_string(app.env().data.join(out["files"][0].as_str().unwrap())).unwrap(), "notes");
    call(&app, "file.remove", json!({ "id": loose["id"] }));
    assert_eq!(fails(&app, "file.save", json!({ "id": loose["id"] })), "error.file_gone");
    let big = "A".repeat(14 * 1024 * 1024);
    assert_eq!(fails(&app, "file.add", json!({ "name": "a", "b64": big })), "error.file_big");
}

#[test]
fn keeps_one_unsaved_form_of_a_kind() {
    let app = App::test("ko");
    call(&app, "draft.keep", json!({ "kind": "quote", "doc": { "note": "1" } }));
    call(&app, "draft.keep", json!({ "kind": "quote", "doc": { "note": "2" } }));
    assert_eq!(call(&app, "draft.get", json!({ "kind": "quote" }))["doc"]["note"], "2");
    assert_eq!(call(&app, "boot", json!({}))["drafts"], json!({ "quote": true, "invoice": false }));
    // Typing does not make other screens read again.
    let rev = call(&app, "rev", json!({}))["rev"].clone();
    call(&app, "draft.drop", json!({ "kind": "quote" }));
    assert_eq!(call(&app, "draft.get", json!({ "kind": "quote" }))["doc"], Value::Null);
    assert_eq!(call(&app, "rev", json!({}))["rev"], rev);
}

#[test]
fn shows_a_sample_and_takes_only_that_away() {
    let app = App::test("ko");
    call(&app, "sample.load", json!({}));
    call(&app, "sample.load", json!({}));
    let boot = call(&app, "boot", json!({}));
    assert_eq!((&boot["sample"], boot["contacts"].as_array().unwrap().len(), boot["items"].as_array().unwrap().len()), (&json!(true), 4, 5));
    let count = |kind: &str| ["all", "draft", "sent", "accepted", "expired", "invoiced", "overdue", "partial", "paid", "unpaid"].map(|f| list(&app, kind, f).len());
    assert_eq!(count("quote"), [5, 1, 1, 1, 1, 1, 0, 0, 0, 0]);
    assert_eq!(count("invoice"), [9, 1, 1, 0, 0, 0, 3, 1, 2, 6]);
    let rows = call(&app, "docs.list", json!({ "kind": "invoice" }));
    let totals: Vec<String> = rows["rows"].as_array().unwrap().iter().map(|r| s(r, "total")).collect();
    assert_eq!(totals, ["1835500", "640000", "330000", "1250000", "2200000", "480000", "960000", "715000", "1100000"]);
    assert_eq!((&rows["strip"]["total"], &rows["strip"]["today"], &rows["strip"]["overdue"]), (&json!("5810500"), &json!("330000"), &json!("2445000")));
    let late: Vec<i64> = rows["rows"].as_array().unwrap().iter().filter(|r| r["state"] == "overdue").map(|r| r["days"].as_i64().unwrap()).collect();
    assert_eq!((late, call(&app, "payments.list", json!({}))["total"].clone()), (vec![6, 22, 52], json!(4)));
    // The stored totals are what the form adds up to.
    for r in rows["rows"].as_array().unwrap() {
        assert_eq!(get(&app, r["id"].as_i64().unwrap())["totals"]["total"], r["total"]);
    }
    assert_eq!(call(&app, "doc.new", json!({ "kind": "invoice" }))["number"], "INV-000001");
    assert_eq!(app.handle("tick", &json!({})).unwrap(), Value::Null);
    let first = boot["contacts"][0]["id"].as_i64().unwrap();
    let mine = invoice(&app, first, "2026-12-01", "2026-12-20", "1250000");
    let sent = rows["rows"][0]["id"].as_i64().unwrap();
    pay(&app, sent, "2026-12-29", "10");
    call(&app, "sample.clear", json!({}));
    let boot = call(&app, "boot", json!({}));
    assert_eq!((boot["contacts"].as_array().unwrap().len(), &boot["contacts"][0]["sample"], &boot["sample"]), (1, &json!(false), &json!(false)));
    assert_eq!((list(&app, "invoice", "all"), call(&app, "payments.list", json!({}))["total"].clone()), (vec![s(&get(&app, mine), "number")], json!(0)));
}

#[test]
fn tells_once_a_day_what_is_late() {
    let app = App::test("ko");
    let who = contact(&app, "A");
    invoice(&app, who, "2026-12-01", "2026-12-20", "1000000");
    let second = invoice(&app, who, "2026-12-01", "2026-12-21", "250000");
    let tick = || app.handle("tick", &json!({})).unwrap();
    assert_eq!(tick(), json!({ "n": 2, "amount": "1,250,000원" }));
    assert_eq!(tick(), Value::Null);
    call(&app, "doc.expect", json!({ "id": second, "date": "2026-12-30", "quiet": true }));
    set_day(&app, "2026-12-30");
    assert_eq!(tick()["n"], 1);
    set_day(&app, "2026-12-31");
    assert_eq!(tick()["n"], 2);
    set_day(&app, "2027-01-01");
    call(&app, "settings.save", json!({ "settings": { "notify": false } }));
    assert_eq!(tick(), Value::Null);
}

#[test]
fn says_whom_to_look_after() {
    let app = App::test("ko");
    call(&app, "sample.load", json!({}));
    let titles = || call(&app, "care.list", json!({}))["rows"].as_array().unwrap().iter().map(|r| s(r, "title")).collect::<Vec<_>>();
    // One line for each customer, by days late times money, and then the quote that ends in two days.
    assert_eq!(titles()[..2], ["초록지붕 카페", "김서윤"]);
    let facts = app.look(|x| report::care_before(x, true)).unwrap().unwrap_err();
    let of = |key: &str| facts.iter().find(|f| s(f, "key").starts_with(key)).unwrap();
    assert_eq!((&facts[0]["title"], &of("quote")["expires_in"], &of("quote")["act"]), (&json!("초록지붕 카페"), &json!(2), &json!("open")));
    let late = facts.iter().find(|f| f["title"] == "초록지붕 카페").unwrap();
    assert_eq!((&late["days"], &late["count"], &late["paid_share"], &late["amount"], &late["usual_over"]), (&json!(52), &json!(2), &json!(0), &json!("1965000"), &Value::Null));
    // Whoever has only invoices that are not due yet is not slow.
    assert!(facts.iter().all(|f| f["title"] != "한빛책방" && f["title"] != "모래시계 스튜디오"), "{facts:#?}");
    call(&app, "care.hide", json!({ "key": late["key"] }));
    assert_eq!(titles()[0], "김서윤");
    // Thought about once a day: an answer that is kept stays until its money comes.
    app.work(false, |x| report::keep_care(x, &facts, &json!({ "by": "model", "rows": [{ "key": of("quote")["key"], "amount": of("quote")["amount"], "title": "Q", "why": "곧 끝나요" }] }))).unwrap();
    assert_eq!((call(&app, "care.list", json!({}))["by"].clone(), call(&app, "care.think", json!({}))["rows"][0]["why"].clone()), (json!("model"), json!("곧 끝나요")));
    // A late invoice written after that shows at once, before what weighs less, and asks no model.
    let late = json!({ "kind": "invoice", "number": "L-1", "date": "2026-11-01", "due": "2026-12-09", "terms": "custom", "contact_id": contact(&app, "늦은 집"), "currency": "KRW", "lines": [line("일", "1", "1881000")] });
    let id = save(&app, &late)["id"].clone();
    call(&app, "doc.mark", json!({ "ids": [id], "to": "sent" }));
    assert_eq!((titles()[0].as_str(), titles()[1].as_str()), ("늦은 집", "Q"));
    call(&app, "doc.mark", json!({ "ids": [of("quote")["doc_id"]], "to": "accepted" }));
    assert!(!titles().contains(&"Q".to_string()));
    set_day(&app, "2026-12-30");
    assert_eq!(titles()[0], "초록지붕 카페");
}

// ---------- paper ----------
#[test]
fn opens_a_page_to_print_for_ten_minutes() {
    let app = App::test("ko");
    let who = contact(&app, "가/나:다");
    let id = invoice(&app, who, "2026-12-01", "2026-12-31", "700");
    let made = call(&app, "pdf", json!({ "ids": [id] }));
    assert_eq!(made["names"], json!(["INV-000001_가_나_다.pdf"]));
    let url = s(&call(&app, "print", json!({ "ids": [id] })), "url");
    let path = url.strip_prefix("http://127.0.0.1/p").unwrap();
    let page = |path: &str| app.handle("page", &json!({ "path": path, "method": "GET" })).unwrap();
    let file = s(&page(path), "file");
    assert!(std::fs::read(&file).unwrap().starts_with(b"%PDF"));
    assert_eq!((page("/print/x"), page("/")), (Value::Null, Value::Null));
    app.close_prints(Duration::ZERO);
    assert_eq!((page(path), std::path::Path::new(&file).exists()), (Value::Null, false));
}

#[test]
fn exports_what_is_filtered() {
    let app = App::test("ko");
    call(&app, "sample.load", json!({}));
    let read = |args: Value| {
        let out = call(&app, "export", args);
        (s(&json!({ "n": out["names"][0] }), "n"), std::fs::read_to_string(app.env().data.join(out["files"][0].as_str().unwrap())).unwrap())
    };
    let (name, text) = read(json!({ "format": "csv", "what": "invoice", "filter": "overdue" }));
    assert_eq!((name.as_str(), text.lines().count()), ("청구_2026-12-29.csv", 4));
    assert!(text.contains("지남"), "{text}");
    for what in ["quote", "payment", "aging_contact", "aging_invoice"] {
        let (_, text) = read(json!({ "format": "csv", "what": what }));
        assert!(text.lines().count() > 4 && !text.contains("col.") && !text.contains("sheet.") && !text.contains("plural"), "{what}: {text}");
    }
    let aging = |more: Value| {
        let mut args = json!({ "format": "csv", "what": "aging_invoice" });
        more.as_object().unwrap().iter().for_each(|(k, v)| args[k] = v.clone());
        read(args).1.lines().count() - 1
    };
    assert_eq!((aging(json!({})), aging(json!({ "bucket": "b1" })), aging(json!({ "contact_id": 4 })), aging(json!({ "contact_id": 4, "bucket": "b2" }))), (6, 1, 2, 0));
    assert!(s(&json!({ "n": call(&app, "export", json!({ "format": "xlsx", "what": "invoice" }))["names"][0] }), "n").ends_with(".xlsx"));
}

// ---------- the bank and messages ----------
#[test]
fn leaves_what_no_longer_fits() {
    let app = App::test("ko");
    let who = contact(&app, "A");
    let id = invoice(&app, who, "2026-12-01", "2026-12-31", "700");
    let row = |amount: &str| json!({ "date": "2026-12-28", "doc_id": id, "amount": amount, "payer": "에이" });
    let out = call(&app, "bank.save", json!({ "rows": [row("500"), row("300"), row("200"), { "date": "2026-12-28", "doc_id": 99, "amount": "1" }] }));
    assert_eq!((&out["done"], &out["left"][0]["index"], &out["left"][0]["vars"]["n"], &out["left"][1]["key"]), (&json!(2), &json!(1), &json!("200"), &json!("bad.not_open")));
    assert_eq!(get(&app, id)["payments"][0]["note"], "에이");
}

#[test]
fn a_message_knows_its_document() {
    let app = App::test("ko");
    let who = contact(&app, "A");
    let id = invoice(&app, who, "2026-12-01", "2026-12-20", "700");
    let out = call(&app, "message", json!({ "doc_id": id, "use": "remind" }));
    assert_eq!((&out["to"], &out["file"], &out["contact"], &out["has_email"]), (&json!(["a@example.com"]), &json!("INV-000001_A.pdf"), &json!("A"), &json!(true)));
    let out = call(&app, "message", json!({ "statement": { "contact_id": who, "from": "2026-12-01", "to": "2026-12-31" }, "use": "statement" }));
    assert_eq!(out["file"], "A_2026-12-01_2026-12-31.pdf");
}

// ---------- the assistant ----------
fn tool(app: &App, name: &str, args: Value, stamp: Option<&Value>) -> Result<Value, String> {
    tools::call(app, &format!("quotes_invoices_{name}"), &args, stamp, false).map(|v| v["result"].clone()).map_err(|e| e.1)
}

fn card(app: &App, name: &str, args: &Value) -> Value {
    tools::card(app, &format!("quotes_invoices_{name}"), args, "ko").unwrap_or_else(|e| panic!("{name}: {e:?}"))
}

/// Allowed on its card.
fn allowed(app: &App, name: &str, args: Value) -> Value {
    let stamp = card(app, name, &args)["stamp"].clone();
    tool(app, name, args, Some(&stamp)).unwrap()
}

#[test]
fn an_assistant_works_from_quote_to_payment() {
    let app = App::test("ko");
    let who = tool(&app, "save_contact", json!({ "company": "초록지붕" }), None).unwrap()["id"].clone();
    let quote = tool(&app, "save_document", json!({ "action": "create", "kind": "quote", "contact_id": who, "lines": [{ "name": "로고", "rate": 1200000 }, { "name": "교정", "qty": 2.5, "rate": "4000" }] }), None).unwrap();
    assert_eq!((&quote["total"], &quote["number"]), (&json!("1210000"), &json!("EST-000001")));
    let err = tool(&app, "save_document", json!({ "action": "create", "kind": "quote", "lines": [] }), None).unwrap_err();
    assert!(err.contains("고객을 골라 주세요."), "{err}");
    let edited = tool(&app, "save_document", json!({ "action": "edit_draft", "id": quote["id"], "rev": quote["rev"], "note": "고맙습니다" }), None).unwrap();
    assert_eq!((&edited["note"], &edited["total"]), (&json!("고맙습니다"), &json!("1210000")));
    assert!(tool(&app, "save_document", json!({ "action": "edit_draft", "id": quote["id"], "rev": quote["rev"], "note": "x" }), None).unwrap_err().contains("changed since"));
    tool(&app, "mark", json!({ "action": "sent", "ids": [quote["id"]] }), None).unwrap();
    let made = tool(&app, "save_document", json!({ "action": "from_quote", "id": quote["id"], "terms": "net15" }), None).unwrap();
    assert_eq!((&made["due"], &made["quote"]["id"], &made["total"]), (&json!("2027-01-13"), &quote["id"], &json!("1210000")));
    assert!(tool(&app, "save_document", json!({ "action": "from_quote", "id": quote["id"] }), None).unwrap_err().contains("already became"));
    let paid = json!({ "payments": [{ "doc_id": made["id"], "amount": "1000000" }] });
    assert!(tools::card(&app, "quotes_invoices_record_payments", &paid, "ko").unwrap_err().1.contains("draft"));
    tool(&app, "mark", json!({ "action": "sent", "ids": [made["id"]] }), None).unwrap();
    let shown = card(&app, "record_payments", &paid);
    assert_eq!((&shown["rows"][0]["value"], &shown["rows"][1]["value"]), (&json!("1"), &json!("INV-000001 초록지붕  1,000,000원  2026. 12. 29.")));
    // Looking at the card wrote nothing down.
    assert_eq!(get(&app, made["id"].as_i64().unwrap())["paid"], "0");
    let done = tool(&app, "record_payments", paid.clone(), Some(&shown["stamp"])).unwrap();
    assert_eq!((&done["payments"][0]["balance"], &done["payments"][0]["state"]), (&json!("210000"), &json!("partial")));
    assert!(tool(&app, "record_payments", paid, Some(&shown["stamp"])).is_err());
    let rows = call(&app, "history", json!({ "doc_id": made["id"] }))["rows"].clone();
    assert!(rows.as_array().unwrap().iter().all(|r| r["ai"] == true));
    let found = tool(&app, "find", json!({ "kind": "invoice", "state": "unpaid", "query": "초록" }), None).unwrap();
    assert_eq!((&found["count"], &found["rows"][0]["balance"]), (&json!(1), &json!("210000")));
    assert_eq!(tool(&app, "unpaid", json!({}), None).unwrap()["sum"]["total"], "210000");
}

#[test]
fn does_only_what_the_card_showed() {
    let app = App::test("ko");
    let who = contact(&app, "A");
    let id = invoice(&app, who, "2026-12-01", "2026-12-20", "700");
    let rev = get(&app, id)["rev"].clone();
    let edit = json!({ "action": "edit_sent", "id": id, "rev": rev, "lines": [{ "name": "work", "rate": "900" }] });
    assert!(tool(&app, "save_document", edit.clone(), None).unwrap_err().contains("approval"));
    let shown = card(&app, "save_document", &edit);
    assert_eq!((&shown["rows"][1]["value"], &shown["rows"][2]["value"], &shown["rows"][3]["value"]), (&json!("700원"), &json!("900원"), &json!("품목")));
    pay(&app, id, "2026-12-29", "100");
    assert!(tool(&app, "save_document", edit.clone(), Some(&shown["stamp"])).unwrap_err().contains("not what the user approved"));
    assert_eq!(get(&app, id)["total"], "700");
    allowed(&app, "save_document", edit);
    assert_eq!(get(&app, id)["balance"], "800");

    let off = json!({ "action": "write_off", "id": id, "reason": "폐업" });
    assert_eq!(card(&app, "close_invoice", &off)["rows"][2]["value"], "800원");
    allowed(&app, "close_invoice", off);
    assert_eq!(get(&app, id)["state"], "paid");
    allowed(&app, "close_invoice", json!({ "action": "undo_write_off", "id": id }));
    assert!(tools::card(&app, "quotes_invoices_close_invoice", &json!({ "action": "void", "id": id, "reason": "x" }), "ko").unwrap_err().1.contains("입금 기록이 1건"));

    let gone = json!({ "what": "document", "ids": [id] });
    assert!(tools::card(&app, "quotes_invoices_remove", &gone, "ko").unwrap_err().1.contains("입금 기록이 있어"));
    let payment = get(&app, id)["payments"][0]["id"].clone();
    allowed(&app, "remove", json!({ "what": "payment", "ids": [payment] }));
    allowed(&app, "remove", gone);
    assert_eq!(list(&app, "invoice", "all").len(), 0);

    let bank = json!({ "me": { "bank": "나은행 1", "name": "나" } });
    let shown = card(&app, "save_settings", &bank);
    assert_eq!((&shown["rows"][0]["value"], &shown["rows"][1]["value"]), (&json!("비어 있음"), &json!("나은행 1")));
    allowed(&app, "save_settings", bank);
    assert_eq!(call(&app, "boot", json!({}))["settings"]["me"]["bank"], "나은행 1");
    tool(&app, "sample", json!({ "action": "load" }), None).unwrap();
    assert!(tool(&app, "sample", json!({ "action": "clear" }), None).is_err());
    assert_eq!(card(&app, "sample", &json!({ "action": "clear" }))["rows"][0]["value"], "14");
    allowed(&app, "sample", json!({ "action": "clear" }));
}

#[test]
fn every_tool_is_declared_as_the_app_takes_it() {
    let app = App::test("ko");
    let all = tools::list(false);
    assert_eq!(all.len(), 19);
    let actions = |t: &Value| t["inputSchema"]["properties"]["action"]["enum"].as_array().cloned().unwrap_or_default();
    for t in &all {
        let name = s(t, "name");
        assert!(name.len() <= 64 && !name.contains("__") && !s(t, "description").is_empty() && t["inputSchema"]["type"] == "object", "{name}");
        if let Some(asks) = t["ask"].as_array() {
            assert!(asks.iter().all(|a| actions(t).contains(a)), "{name}");
        }
        for a in actions(t) {
            assert!(s(t, "description").contains(&format!("`{}`", a.as_str().unwrap())), "{name}: {a}");
        }
        // Every one of them is wired: a call without arguments fails with a reason or works, but is known.
        let out = tools::call(&app, &name, &json!({}), None, false);
        assert!(out.is_ok_and(|v| v["summary"].is_string()) || !tools::call(&app, &name, &json!({}), None, false).unwrap_err().1.contains("unknown"), "{name}");
    }
    let file = tools::call(&app, "quotes_invoices_make_file", &json!({ "format": "csv", "what": "quote" }), None, false).unwrap();
    assert!(file["files"][0].as_str().unwrap().starts_with("out/"));
}

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let app = App::test("ko");
    let server = Server(app.clone());
    let init = server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } })).unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    assert!(server.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
    let out = tools::list(true);
    assert_eq!(out.len(), 15);
    assert!(out.iter().all(|t| t["ask"].is_null() && !s(t, "description").contains("card")), "{out:?}");
    assert_eq!(server.call("quotes_invoices_sample", &json!({ "action": "load" }))["isError"], Value::Null);
    let id = call(&app, "docs.list", json!({ "kind": "invoice", "filter": "sent" }))["rows"][0]["id"].clone();
    let rev = get(&app, id.as_i64().unwrap())["rev"].clone();
    for (name, args) in [("sample", json!({ "action": "clear" })), ("remove", json!({ "what": "document", "ids": [id] })), ("save_document", json!({ "action": "edit_sent", "id": id, "rev": rev, "note": "x" })), ("nothing", json!({}))] {
        assert_eq!(server.call(&format!("quotes_invoices_{name}"), &args)["isError"], true, "{name}");
    }
    let made = server.call("quotes_invoices_make_file", &json!({ "format": "csv", "what": "invoice" }));
    assert!(made["content"][1]["text"].as_str().unwrap().contains("/out/"), "{made}");
}

// ---------- the app ----------
#[test]
fn knows_every_method_it_names() {
    let app = App::test("ko");
    call(&app, "sample.load", json!({}));
    for name in METHODS {
        if let Err(e) = app.call(name, &json!({})) {
            assert_ne!(e.0, NOT_FOUND, "{name}");
        }
    }
    assert_eq!(app.call("nothing", &json!({})).unwrap_err().0, NOT_FOUND);
}

#[test]
fn starts_with_its_folder_and_pages() {
    let app = App::test("en");
    let data = app.env().data;
    let host = json!({ "data_dir": data, "db_path": data.join("a.sqlite"), "page_base_url": "http://127.0.0.1:1/plugins/x/", "lang": "fr", "dir": env!("CARGO_MANIFEST_DIR"), "config": { "model": "m" } });
    let out = app.handle("activate", &json!({ "host": host })).unwrap();
    assert_eq!((&out["tick"], &out["page"], out["tools"].as_array().unwrap().len()), (&json!(true), &json!(true), 19));
    assert_eq!((app.env().page_base.as_str(), app.model().as_str()), ("http://127.0.0.1:1/plugins/x", "m"));
    assert_eq!(call(&app, "boot", json!({}))["settings"]["currency"], "EUR");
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

#[test]
fn tells_money_given_up_from_money_received() {
    let app = App::test("ko");
    let doc = json!({ "kind": "invoice", "number": "1", "date": "2026-12-01", "contact_id": contact(&app, "A"), "currency": "KRW", "lines": [line("일", "1", "1000")] });
    let id = save(&app, &doc)["id"].as_i64().unwrap();
    // Too much is said before anything is asked about the draft.
    assert_eq!(stopped(&call(&app, "payment.save", json!({ "payment": { "doc_id": id, "date": "2026-12-29", "amount": "1001", "fee": "0" } }))).1, "bad.over_balance");
    assert_eq!(call(&app, "payment.save", json!({ "payment": { "doc_id": id, "date": "2026-12-29", "amount": "1000", "fee": "0" } }))["draft"], true);
    call(&app, "doc.mark", json!({ "ids": [id], "to": "sent" }));
    call(&app, "doc.writeoff", json!({ "id": id, "date": "2026-12-29", "reason": "폐업" }));
    assert_eq!(get(&app, id)["state"], "written_off");
    let found = |filter: &str| call(&app, "docs.list", json!({ "kind": "invoice", "filter": filter }))["total"].clone();
    assert_eq!((found("written_off"), found("paid"), found("unpaid")), (json!(1), json!(0), json!(0)));
    call(&app, "doc.unwriteoff", json!({ "id": id }));
    call(&app, "payment.save", json!({ "payment": { "doc_id": id, "date": "2026-12-29", "amount": "400", "fee": "0" } }));
    call(&app, "doc.writeoff", json!({ "id": id, "date": "2026-12-29", "reason": "폐업" }));
    assert_eq!(get(&app, id)["state"], "paid");
}

#[test]
fn says_what_a_client_would_miss() {
    let app = App::test("ko");
    let who = contact(&app, "A");
    let doc = |kind: &str| json!({ "kind": kind, "number": "1", "date": "2026-12-01", "contact_id": who, "currency": "KRW", "lines": [line("일", "1", "1000")] });
    let (quote, invoice) = (save(&app, &doc("quote"))["id"].clone(), save(&app, &doc("invoice"))["id"].clone());
    let missing = |id: &Value, how: &str| call(&app, "message", json!({ "doc_id": id, "use": how }))["missing"].clone();
    assert_eq!((missing(&quote, "quote"), missing(&invoice, "invoice")), (json!(["who"]), json!(["who", "bank"])));
    call(&app, "settings.save", json!({ "settings": { "me": { "name": "윤하늘" } } }));
    assert_eq!((missing(&quote, "quote"), missing(&invoice, "remind")), (json!([]), json!(["bank"])));
}

#[test]
fn other_plugins_get_the_money_received_in_one_month_without_the_sample() {
    let app = App::test("ko");
    let month = |month: &str| call(&app, "share.received", json!({ "month": month }))["rows"].clone();
    call(&app, "sample.load", json!({}));
    assert_eq!(month("2026-12"), json!([]));
    call(&app, "sample.clear", json!({}));
    let id = invoice(&app, contact(&app, "가나상사"), "2026-11-01", "2026-12-31", "5000");
    pay(&app, id, "2026-11-30", "100");
    pay(&app, id, "2026-12-31", "200");
    call(&app, "payment.save", json!({ "payment": { "doc_id": id, "date": "2026-12-22", "amount": "1000", "fee": "30" } }));
    let rows = month("2026-12");
    assert_eq!(rows.as_array().unwrap().len(), 1, "not what is still to come");
    let digits = crate::fmt::decimals(rows[0]["currency"].as_str().unwrap());
    assert_eq!((&rows[0]["name"], &rows[0]["date"], &rows[0]["amount"]), (&json!("가나상사"), &json!("2026-12-22"), &json!(970 * 10i64.pow(digits))));
    assert_eq!(rows[0].as_object().unwrap().len(), 5);
    let last = call(&app, "payments.list", json!({ "doc_id": id }))["rows"].as_array().unwrap().iter().find(|p| p["fee"] == "30" || p["fee"] == "30.00").unwrap()["id"].clone();
    std::thread::sleep(Duration::from_millis(3));
    call(&app, "payment.delete", json!({ "ids": [last] }));
    pay(&app, id, "2026-12-23", "400");
    assert_ne!(month("2026-12")[0]["id"], rows[0]["id"], "the number of a deleted payment is given again, its id is not");
    assert_eq!(fails(&app, "share.received", json!({ "month": "2026-13" })), "bad.date");
}

#[test]
fn other_plugins_get_what_is_still_to_come_in() {
    let app = App::test("ko");
    let rows = || call(&app, "share.due", json!({}))["rows"].clone();
    call(&app, "sample.load", json!({}));
    assert_eq!(rows(), json!([]));
    call(&app, "sample.clear", json!({}));
    let who = contact(&app, "가나상사");
    let doc = |kind: &str, number: &str| json!({ "kind": kind, "number": number, "date": "2026-12-01", "due": "2027-01-04", "contact_id": who, "currency": "USD", "lines": [line("비밀 일", "1", "1000")] });
    save(&app, &doc("invoice", "초안"));
    let quote = save(&app, &doc("quote", "견적"))["id"].clone();
    call(&app, "doc.mark", json!({ "ids": [quote], "to": "sent" }));
    let sent = |number: &str| {
        let id = save(&app, &doc("invoice", number))["id"].as_i64().unwrap();
        call(&app, "doc.mark", json!({ "ids": [id], "to": "sent" }));
        id
    };
    let (part, paid, void, lost) = (sent("일부"), sent("다"), sent("취소"), sent("포기"));
    pay(&app, part, "2026-12-20", "400");
    pay(&app, part, "2027-01-03", "100");
    pay(&app, paid, "2026-12-20", "1000");
    call(&app, "doc.void", json!({ "id": void, "reason": "잘못 보냄" }));
    call(&app, "doc.writeoff", json!({ "id": lost, "date": "2026-12-29", "reason": "폐업" }));
    let found = rows();
    assert_eq!(found.as_array().unwrap().len(), 1, "{found}");
    assert_eq!(found[0], json!({ "id": found[0]["id"], "name": "가나상사", "date": "2027-01-04", "amount": 60_000, "currency": "USD" }));
    assert!(found[0]["id"].as_str().unwrap().starts_with(&format!("{part}-")));
}

#[test]
fn gives_the_same_through_the_tools() {
    let app = App::test("ko");
    let id = invoice(&app, contact(&app, "가나상사"), "2026-11-01", "2026-12-31", "5000");
    pay(&app, id, "2026-12-22", "1000");
    let given = app.handle("activate", &json!({ "host": { "data_dir": app.env().data, "db_path": app.env().db, "dir": env!("CARGO_MANIFEST_DIR") } })).unwrap();
    for (name, old, args) in [("quotes_invoices_money_due", "share.due", json!({})), ("quotes_invoices_money_received", "share.received", json!({ "month": "2026-12" }))] {
        assert!(tools::GIVES.contains(&name) && given["methods"].as_array().unwrap().contains(&json!(name)), "{name}");
        let t = given["tools"].as_array().unwrap().iter().find(|t| t["name"] == name).unwrap();
        assert_eq!(t["annotations"]["readOnlyHint"], true, "{name}");
        let found = call(&app, name, args.clone());
        assert_eq!(found["result"], call(&app, old, args), "{name}");
        assert_eq!(found["result"]["rows"].as_array().unwrap().len(), 1, "{name}");
        assert!(found["summary"].as_str().unwrap().starts_with("1 "), "{name}");
    }
    for args in [json!({}), json!({ "month": "2026-13" })] {
        assert_eq!(fails(&app, "quotes_invoices_money_received", args), "`month` must be YYYY-MM");
    }
}
