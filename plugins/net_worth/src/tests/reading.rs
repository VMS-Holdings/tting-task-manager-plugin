use super::*;
use crate::{LANGS, reader};
use std::sync::Mutex;

fn row<'a>(p: &'a Value, name: &str) -> &'a Value {
    p["rows"].as_array().unwrap().iter().find(|r| r["name"] == name).unwrap_or_else(|| panic!("no {name} in {p}"))
}

fn marks(r: &Value) -> Vec<&str> {
    r["marks"].as_array().unwrap().iter().map(|m| m["key"].as_str().unwrap()).collect()
}

fn sample_text(app: &App) -> String {
    call(app, "sample.text", json!({}))["text"].as_str().unwrap().into()
}

/// The table of the spec: name, kind, place, the filled boxes, and the group next to the sample.
fn is_the_table(p: &Value) {
    type Line = (&'static str, &'static str, &'static str, &'static [(&'static str, &'static str)], &'static str);
    let table: [Line; 9] = [
        ("입출금통장", "cash", "구름은행", &[("amount", "3,250,000")], "changed"),
        ("정기예금", "cash", "구름은행", &[("amount", "20,000,000"), ("rate", "3.2"), ("end_date", "2027-01-21")], "same"),
        ("별빛전자", "invest", "새벽증권", &[("qty", "30"), ("avg", "62,000"), ("price", "71,500")], "changed"),
        ("푸른숲바이오", "invest", "새벽증권", &[("qty", "12"), ("avg", "145,000"), ("price", "118,000")], "changed"),
        ("미국 500 ETF", "invest", "새벽증권", &[("qty", "8"), ("avg", "410.00"), ("price", "468.50")], "changed"),
        ("주문 가능 금액", "cash", "새벽증권", &[("amount", "412,000")], "new"),
        ("연금펀드", "invest", "", &[("cost", "6,000,000"), ("value", "6,540,000")], "changed"),
        ("전세보증금", "other", "", &[("amount", "80,000,000")], "same"),
        ("전세대출", "loan", "", &[("amount", "45,600,000"), ("rate", "4.2"), ("end_date", "2028-03-15")], "changed"),
    ];
    assert_eq!(p["rows"].as_array().unwrap().len(), 9, "{p}");
    for (name, kind, place, filled, group) in table {
        let r = row(p, name);
        assert_eq!((&r["kind"], &r["place"], &r["calc"]["group"]), (&json!(kind), &json!(place), &json!(group)), "{r}");
        let there: Vec<(&str, &str)> = r["boxes"].as_object().unwrap().iter().map(|(k, v)| (k.as_str(), v.as_str().unwrap())).filter(|x| !x.1.is_empty()).collect();
        assert_eq!(boxes(&there), boxes(filled), "{name}");
        assert_eq!((marks(r), &r["check"], &r["calc"]["bad"]), (vec![], &json!([]), &json!({})), "{r}");
    }
    let reasons: Vec<&str> = p["dropped"].as_array().unwrap().iter().map(|d| d["reason"].as_str().unwrap()).collect();
    assert_eq!((reasons, &p["unread"], &p["rates"]), (vec!["spending", "total"], &json!([]), &json!([{ "currency": "USD", "value": "1,400" }])));
    assert_eq!(p["net"], json!({ "from": 70_455_200, "to": 73_410_200 }));
}

#[test]
fn reads_the_sample_text_by_plain_rules() {
    let app = sampled("ko");
    let text = sample_text(&app);
    assert!(text.contains("입출금통장 잔액 3,250,000원\n정기예금 20,000,000원 연 3.2% 만기 2027-01-21") && text.contains("주식 평가금액 합계 8,808,200원"), "{text}");
    let p = read(&app, &text);
    is_the_table(&p);
    assert_eq!((&p["by"], &row(&p, "주문 가능 금액")["guessed"], &p["sample"]), (&json!("rules"), &json!(["kind"]), &json!(true)));
    let stock = row(&p, "별빛전자");
    assert_eq!((&stock["calc"]["before"]["boxes"]["price"], &stock["calc"]["changed"], &stock["calc"]["own"]), (&json!("66,000"), &json!(["qty", "avg", "price"]), &json!(2_145_000)));
    assert_eq!(stock["source"], json!(["별빛전자 30주 평균단가 62,000 현재가 71,500 평가금액 2,145,000원 (+15.32%)"]));
    // The same text with nothing there yet.
    let p = read(&App::test("ko", TODAY), &text);
    assert_eq!((&p["net"], p["rows"].as_array().unwrap().iter().filter(|r| r["calc"]["group"] == "new").count()), (&json!({ "from": null, "to": 73_410_200 }), 9));
}

fn model_answer() -> Value {
    let at = |place: &str, more: Value| {
        let mut v = more;
        v["place"] = json!(place);
        v
    };
    json!({ "items": [
        entry(&[2], "cash", "입출금통장", at("구름은행", json!({ "amount": 3_250_000 }))),
        entry(&[3], "cash", "정기예금", at("구름은행", json!({ "amount": 20_000_000, "rate": 3.2, "end_date": "2027-01-21" }))),
        entry(&[7], "invest", "별빛전자", at("새벽증권", json!({ "qty": 30, "avg_price": 62_000, "price": 71_500, "value": 2_145_000, "profit_rate": 15.32 }))),
        entry(&[8], "invest", "푸른숲바이오", at("새벽증권", json!({ "qty": 12, "avg_price": 145_000, "price": 118_000, "value": 1_416_000, "profit_rate": -18.62 }))),
        entry(&[9], "invest", "미국 500 ETF", at("새벽증권", json!({ "currency": "USD", "qty": 8, "avg_price": 410.0, "price": 468.5 }))),
        entry(&[10], "cash", "주문 가능 금액", at("새벽증권", json!({ "amount": 412_000 }))),
        entry(&[14], "invest", "연금펀드", json!({ "cost": 6_000_000, "value": 6_540_000 })),
        entry(&[15], "other", "전세보증금", json!({ "amount": 80_000_000 })),
        entry(&[16], "loan", "전세대출", json!({ "amount": 45_600_000, "rate": 4.2, "end_date": "2028-03-15" })),
    ], "ignored": [{ "line": 4, "reason": "spending" }, { "line": 12, "reason": "total" }], "rates": [{ "line": 11, "currency": "USD", "value": 1400 }] })
}

#[test]
fn reads_the_sample_text_with_the_model() {
    let app = sampled("ko");
    answers(&app, model_answer());
    let p = read(&app, &sample_text(&app));
    is_the_table(&p);
    assert_eq!((&p["by"], &p["rows"][5]["guessed"]), (&json!("model"), &json!([])));
}

/// Fails for a language until its `words.*` and `sample.*` texts are there.
#[test]
fn reads_the_sample_text_in_every_language() {
    let mut wrong = vec![];
    for lang in LANGS {
        let app = sampled(lang);
        let p = read(&app, &sample_text(&app));
        let groups = |g: &str| p["rows"].as_array().unwrap().iter().filter(|r| r["calc"]["group"] == g).count();
        let clean = p["rows"].as_array().unwrap().iter().all(|r| marks(r).is_empty() && r["check"] == json!([]) && r["calc"]["bad"] == json!({}));
        let kinds: String = p["rows"].as_array().unwrap().iter().map(|r| r["kind"].as_str().unwrap().chars().next().unwrap()).collect();
        let found = (groups("changed"), groups("new"), groups("same"), p["dropped"].as_array().unwrap().len(), p["unread"].as_array().unwrap().len(), p["rates"].as_array().unwrap().len(), clean, kinds.as_str());
        if found != (6, 1, 2, 2, 0, 1, true, "cciiiciol") {
            wrong.push(format!("{lang}: {found:?}\n{p}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn reads_what_a_person_says() {
    let (app, _) = saved();
    let one = |text: &str, v: Value| {
        answers(&app, answer(vec![v], json!([])));
        let p = read(&app, text);
        assert_eq!(p["rows"].as_array().unwrap().len(), 1, "{p}");
        p["rows"][0].clone()
    };
    let filled = |r: &Value, of: &[(&str, &str)]| of.iter().for_each(|(k, v)| assert_eq!(r["boxes"][*k], *v, "{k} of {r}"));

    let r = one("별빛전자 10주 74,000원에 더 샀어", entry(&[1], "invest", "별빛전자", json!({ "op": "buy", "qty": 10, "avg_price": 74_000 })));
    filled(&r, &[("qty", "40"), ("avg", "65,000"), ("price", "71,500")]);
    assert_eq!((&r["op"], &r["calc"]["group"], &r["check"]), (&json!("trade"), &json!("changed"), &json!([])));

    let r = one("푸른숲바이오 전부 팔았어", entry(&[1], "invest", "푸른숲바이오", json!({ "op": "sell", "all": true })));
    assert_eq!((&r["calc"]["closes"], &r["calc"]["bad"], &r["calc"]["own"]), (&json!(true), &json!({}), &json!(0)));

    let r = one("전세대출 40만원 갚았어", entry(&[1], "loan", "전세대출", json!({ "op": "minus", "amount": 400_000 })));
    filled(&r, &[("amount", "45,200,000"), ("rate", "4.2")]);

    let r = one("하늘은행 적금 1.2억 연 3%", entry(&[1], "cash", "적금", json!({ "place": "하늘은행", "amount": 120_000_000, "rate": 3 })));
    filled(&r, &[("amount", "120,000,000"), ("rate", "3")]);
    assert_eq!((&r["calc"]["group"], &r["place"], &r["check"]), (&json!("new"), &json!("하늘은행"), &json!([])));

    let r = one("마이너스통장 -3,000,000원", entry(&[1], "loan", "마이너스통장", json!({ "amount": -3_000_000 })));
    filled(&r, &[("amount", "3,000,000")]);
    assert_eq!((&r["kind"], &r["check"]), (&json!("loan"), &json!([])));

    let r = one("달빛전자 0.5주 평가금액 60,000 (+20%)", entry(&[1], "invest", "달빛전자", json!({ "qty": 0.5, "value": 60_000, "profit_rate": 20 })));
    filled(&r, &[("qty", "0.5"), ("price", "120,000"), ("avg", "100,000")]);
    assert_eq!((&r["computed"], &r["check"]), (&json!(["price", "avg"]), &json!([])));

    let r = one("별빛전자 300주 평균단가 62,000 현재가 71,500 평가금액 2,145,000", entry(&[1], "invest", "별빛전자", json!({ "qty": 300, "avg_price": 62_000, "price": 71_500, "value": 2_145_000 })));
    assert_eq!((marks(&r), &r["calc"]["group"], &r["check"]), (vec!["mark.mismatch", "mark.far"], &json!("changed"), &json!(["qty", "price"])));
    assert_eq!(r["marks"][0]["vars"], json!({ "qty": "300", "price": "71,500원", "made": "21,450,000원", "wrote": "2,145,000원" }));

    let r = one("삼촌한테 받을 돈 50만원", entry(&[1], "other", "삼촌한테 받을 돈", json!({ "amount": 500_000 })));
    filled(&r, &[("amount", "500,000")]);

    answers(&app, answer(vec![], json!([{ "line": 1, "reason": "spending" }])));
    let p = read(&app, "어제 점심 9,000원");
    assert_eq!((&p["rows"], &p["dropped"]), (&json!([]), &json!([{ "text": "어제 점심 9,000원", "reason": "spending" }])));
}

#[test]
fn reads_what_a_person_says_by_plain_rules() {
    let (app, _) = saved();
    let one = |text: &str| read(&app, text)["rows"][0].clone();
    for (text, kind, name, place, of) in [
        ("별빛전자 10주 74,000원에 더 샀어", "invest", "별빛전자", "새벽증권", &[("qty", "40"), ("avg", "65,000"), ("price", "71,500")][..]),
        ("전세대출 40만원 갚았어", "loan", "전세대출", "", &[("amount", "45,200,000")]),
        ("하늘은행 적금 1.2억 연 3%", "cash", "적금", "하늘은행", &[("amount", "120,000,000"), ("rate", "3")]),
        ("마이너스통장 -3,000,000원", "loan", "마이너스통장", "", &[("amount", "3,000,000")]),
        ("달빛전자 0.5주 평가금액 60,000 (+20%)", "invest", "달빛전자", "", &[("qty", "0.5"), ("price", "120,000"), ("avg", "100,000")]),
        ("별빛전자 300주 평균단가 62,000 현재가 71,500 평가금액 2,145,000", "invest", "별빛전자", "새벽증권", &[("qty", "300"), ("price", "71,500")]),
        ("삼촌한테 받을 돈 50만원", "other", "삼촌한테 받을 돈", "", &[("amount", "500,000")]),
        ("구름은행 예금 2천만 원", "cash", "예금", "구름은행", &[("amount", "20,000,000")]),
        ("신용대출 1,200만 원 4.5%", "loan", "신용대출", "", &[("amount", "12,000,000"), ("rate", "4.5")]),
        ("별빛전자 10주 평단 7만 원 현재가 8만 원", "invest", "별빛전자", "새벽증권", &[("qty", "10"), ("avg", "70,000"), ("price", "80,000")]),
        ("미국 500 ETF 현재가 470", "invest", "미국 500 ETF", "새벽증권", &[("qty", "8"), ("price", "470.00")]),
    ] {
        let r = one(text);
        assert_eq!((&r["kind"], &r["name"], &r["place"]), (&json!(kind), &json!(name), &json!(place)), "{text}: {r}");
        of.iter().for_each(|(k, v)| assert_eq!(r["boxes"][*k], *v, "{text}: {k} of {r}"));
    }
    assert_eq!(one("푸른숲바이오 전부 팔았어")["calc"]["closes"], true);
    let p = read(&app, "월급 3,000,000원 입금\n산책함\n\n총 자산 1억\n환율 100엔 = 900원");
    assert_eq!((&p["unread"], &p["rates"], p["dropped"].as_array().unwrap().len()), (&json!(["산책함"]), &json!([{ "currency": "JPY", "value": "9" }]), 2));
}

#[test]
fn reads_places_and_verbs_in_front() {
    let app = App::test("es", TODAY);
    let p = read(&app, "Banco Nube Blanca\nCuenta 1.000 €\n\nBanco Nube Blanca depósito 20.000 €");
    let of = |n: usize| (p["rows"][n]["place"].as_str().unwrap(), p["rows"][n]["name"].as_str().unwrap());
    assert_eq!((of(0), of(1)), (("Banco Nube Blanca", "Cuenta"), ("", "Banco Nube Blanca depósito")));
    assert_eq!(read(&app, "Vendí todo Bosque Sereno Biotec")["rows"][0]["read"]["name"], "Bosque Sereno Biotec");
    assert_eq!(read(&App::test("en", TODAY), "Sold all Green Forest Bio")["rows"][0]["read"]["name"], "Green Forest Bio");
}

#[test]
fn ties_a_reading_to_the_item_it_is_about() {
    let app = App::test("ko", TODAY);
    let stock = |name: &str, place: &str| json!({ "item": { "kind": "invest", "name": name, "place": place, "currency": "KRW", "mode": "units", "boxes": { "qty": "10", "avg": "100", "price": "100" } } });
    let ids: Vec<i64> = [("별빛전자", "가증권"), ("별빛전자", "나증권"), ("달빛 전자", ""), ("해솔", "가증권")].iter().map(|(n, p)| call(&app, "item.save", stock(n, p))["id"].as_i64().unwrap()).collect();
    let go = |items: Vec<Value>, lines: usize| {
        answers(&app, answer(items, json!([])));
        read(&app, &vec!["10주 120 5 100"; lines].join("\n"))["rows"].as_array().unwrap().clone()
    };
    let of = |name: &str, more: Value| {
        let mut v = more;
        v["qty"] = json!(10);
        v["price"] = json!(120);
        entry(&[1], "invest", name, v)
    };
    let r = &go(vec![of("별빛전자", json!({ "place": "나 증권" }))], 1)[0];
    assert_eq!((&r["to"], marks(r)), (&json!(ids[1]), vec![]));
    let r = &go(vec![of("별빛전자", json!({}))], 1)[0];
    assert_eq!((&r["to"], marks(r)), (&Value::Null, vec!["mark.same_item"]));
    let r = &go(vec![of("달빛전자", json!({ "place": "나증권" }))], 1)[0];
    assert_eq!((&r["to"], &r["calc"]["changed"]), (&json!(ids[2]), &json!(["place", "price"])));
    let r = &go(vec![of("해솔우", json!({ "match_id": ids[3] }))], 1)[0];
    assert_eq!((&r["to"], &r["name"], marks(r)), (&json!(ids[3]), &json!("해솔"), vec!["mark.same_item"]));
    let r = &go(vec![of("해솔우", json!({ "match_id": ids[3], "place": "나증권" }))], 1)[0];
    assert_eq!(r["to"], Value::Null);
    let two = go(vec![of("해솔", json!({})), of("해솔", json!({}))], 1);
    assert_eq!((&two[0]["to"], &two[1]["to"], marks(&two[1])), (&json!(ids[3]), &Value::Null, vec!["mark.same_item"]));
    let trades = go(vec![of("해솔", json!({ "op": "buy", "avg_price": 100 })), entry(&[2], "invest", "해솔", json!({ "op": "sell", "qty": 5 }))], 2);
    assert_eq!((trades.len(), &trades[0]["boxes"]["qty"], &trades[0]["source"].as_array().unwrap().len()), (1, &json!("15"), &2));
    call(&app, "item.close", json!({ "id": ids[3] }));
    let r = &go(vec![of("해솔", json!({}))], 1)[0];
    assert_eq!((&r["to"], marks(r)), (&Value::Null, vec!["mark.was_closed"]));
    // More shares without an average: the old one stays, and is to be looked at.
    let r = &go(vec![entry(&[1], "invest", "달빛전자", json!({ "qty": 5 }))], 1)[0];
    assert_eq!((&r["boxes"]["qty"], &r["boxes"]["avg"], marks(r), &r["check"]), (&json!("5"), &json!("100"), vec!["mark.avg"], &json!(["avg"])));
}

#[test]
fn asks_which_item_was_sold_and_takes_the_choice() {
    let (app, _) = saved();
    answers(&app, answer(vec![entry(&[1], "loan", "대출", json!({ "op": "minus", "amount": 400_000 }))], json!([])));
    let mut p = read(&app, "대출 40만원 갚았어");
    assert_eq!((&p["rows"][0]["pick"], &p["rows"][0]["calc"]["bad"]["to"]["key"], &p["net"]["to"]), (&json!(true), &json!("bad.pick"), &json!(73_410_200)));
    assert_eq!(call(&app, "preview.save", json!({ "preview": p }))["wrong"]["r1"]["to"]["key"], "bad.pick");
    let loan = id(&app, "전세대출");
    let moved = call(&app, "preview.move", json!({ "preview": p, "row": "r1", "to": loan }));
    assert_eq!((&moved["row"]["boxes"]["amount"], &moved["net"]["to"], &moved["row"]["name"]), (&json!("45,200,000"), &json!(73_810_200), &json!("전세대출")));
    p["rows"][0] = moved["row"].clone();
    let r = saves(&app, &p);
    assert_eq!((net(&app), &r["trade"], &item(&app, "전세대출")["boxes"]["rate"]), (73_810_200, &json!(true), &json!("4.2")));
    // What the row was made from is no longer so.
    call(&app, "undo", json!({ "undo": r["undo"] }));
    call(&app, "item.save", json!({ "id": loan, "item": { "name": "전세대출", "boxes": { "amount": "1,000,000" } } }));
    assert_eq!(call(&app, "preview.save", json!({ "preview": p }))["wrong"]["r1"]["to"]["key"], "bad.changed");
}

#[test]
fn says_when_more_is_sold_than_there_is() {
    let (app, _) = saved();
    answers(&app, answer(vec![entry(&[1], "invest", "별빛전자", json!({ "op": "sell", "qty": 50 }))], json!([])));
    let mut p = read(&app, "별빛전자 50주 팔았어");
    assert_eq!(p["rows"][0]["calc"]["bad"]["qty"], json!({ "key": "bad.too_many", "vars": { "n": "30" } }));
    p["rows"][0]["boxes"]["qty"] = json!("20");
    assert_eq!(call(&app, "preview.calc", json!({ "preview": p }))["rows"]["r1"]["bad"], json!({}));
}

#[test]
fn marks_numbers_that_are_not_in_the_text() {
    let app = App::test("ko", TODAY);
    let mut odd = entry(&[1, 99], "gold", "금", json!({ "amount": 700, "currency": "XXX", "end_date": "2027-02-30" }));
    odd["guessed"] = json!(["place"]);
    let loan = entry(&[2], "loan", "대출", json!({ "amount": 1000, "rate": 130, "end_date": "2027-05-01" }));
    answers(&app, json!({ "items": [odd, loan, entry(&[42], "cash", "없는 줄", json!({ "amount": 5 }))], "ignored": [], "rates": [{ "line": 3, "currency": "USD", "value": 1300 }, { "line": 3, "currency": "KRW", "value": 1400 }] }));
    let p = read(&app, "금 500원\n대출 1,000원 130%\n1달러 1,400원\n");
    assert_eq!((p["rows"].as_array().unwrap().len(), &p["rates"], &p["unread"]), (2, &json!([]), &json!(["1달러 1,400원"])));
    let r = &p["rows"][0];
    assert_eq!((&r["kind"], &r["currency"], &r["guessed"], &r["check"], marks(r)), (&json!("other"), &json!("KRW"), &json!(["place", "kind"]), &json!(["amount"]), vec!["mark.currency"]));
    assert_eq!((&p["rows"][1]["boxes"]["rate"], &p["rows"][1]["check"]), (&json!(""), &json!(["end_date"])));
}

#[test]
fn hides_numbers_before_anything_leaves() {
    let app = App::test("ko", TODAY);
    let seen = Arc::new(Mutex::new(vec![]));
    let log = seen.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |p: &Value| {
        lock(&log).push(p["input"].as_str().unwrap().to_string());
        Err("off".into())
    }));
    let p = read(&app, "구름은행 110-234-567890\n통장 1000000000원 hong@example.com");
    let sent = lock(&seen).join("");
    assert!(!sent.contains("567890") && !sent.contains("hong@") && sent.contains("1000000000원"), "{sent}");
    assert_eq!((&p["rows"][0]["source"], &p["rows"][0]["boxes"]["amount"]), (&json!(["통장 1000000000원 ****"]), &json!("1,000,000,000")));
}

#[test]
fn asks_about_a_long_text_in_parts_that_keep_their_heading() {
    let app = App::test("ko", TODAY);
    let seen = Arc::new(Mutex::new(vec![]));
    let log = seen.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |p: &Value| {
        let input: Value = serde_json::from_str(p["input"].as_str().unwrap()).unwrap();
        assert_eq!(p["timeout_s"], 90);
        lock(&log).push(input.clone());
        let items: Vec<Value> = input["lines"].as_array().unwrap().iter().filter(|l| l["text"].as_str().unwrap().contains('원')).map(|l| entry(&[l["line"].as_i64().unwrap()], "cash", "통장", json!({ "amount": 1000, "place": l["line"].to_string() }))).collect();
        Ok(json!({ "value": answer(items, json!([])) }))
    }));
    let text = format!("[구름은행]\n이름,금액,메모\n{}", vec!["통장 1,000원"; 70].join("\n"));
    let p = read(&app, &text);
    let mut parts = lock(&seen).clone();
    parts.sort_by_key(|p| p["lines"][0]["line"].as_i64());
    assert_eq!((parts.len(), p["rows"].as_array().unwrap().len(), &p["unread"]), (3, 70, &json!([])));
    assert_eq!(parts[1]["first_lines"], json!(["[구름은행]", "이름,금액,메모"]));
    assert_eq!((&parts[0]["above"], &parts[2]["above"]), (&Value::Null, &json!({ "text": "[구름은행]", "empty_line_after": false })));
}

#[test]
fn refuses_more_than_one_reading_takes() {
    let app = App::test("ko", TODAY);
    assert_eq!(fails(&app, "read", json!({ "text": " \n " })), "error.empty");
    assert_eq!(fails(&app, "read", json!({ "text": vec!["통장 1원"; reader::LINES + 1].join("\n") })), "error.too_long");
    assert_eq!(fails(&app, "read", json!({ "text": "가".repeat(reader::LETTERS + 1) })), "error.too_long");
}

#[test]
fn keeps_what_was_being_written_and_drops_a_late_answer() {
    let app = sampled("ko");
    let text = sample_text(&app);
    let other = app.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| {
        assert_eq!(state(&other)["draft"]["reading"], true);
        call(&other, "read.stop", json!({}));
        Ok(json!({ "value": model_answer() }))
    }));
    assert_eq!(call(&app, "read", json!({ "text": text })), json!({ "stopped": true }));
    assert_eq!(state(&app)["draft"], json!({ "text": text, "reading": false, "preview": null }));
    answers(&app, json!({ "items": "no" }));
    let p = read(&app, &text);
    assert_eq!((&p["by"], &state(&app)["draft"]["preview"]), (&json!("rules"), &p));
    call(&app, "draft.save", json!({ "text": "", "preview": null }));
    assert_eq!(state(&app)["draft"], Value::Null);
}
