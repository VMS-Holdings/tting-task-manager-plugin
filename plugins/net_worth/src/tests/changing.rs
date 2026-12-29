use super::*;

fn boxed(app: &App, name: &str, keys: &[&str]) -> Vec<String> {
    let i = item(app, name);
    keys.iter().map(|k| i["boxes"][*k].as_str().unwrap().to_string()).collect()
}

fn records(app: &App) -> Vec<String> {
    state(app)["records"].as_array().unwrap().iter().map(|r| r["date"].as_str().unwrap().into()).collect()
}

fn holding(name: &str, mode: &str, of: &[(&str, &str)]) -> Value {
    json!({ "item": { "kind": "invest", "name": name, "currency": "KRW", "mode": mode, "boxes": boxes(of) } })
}

fn trade(app: &App, name: &str, side: &str, of: &[(&str, &str)], dry: bool) -> Value {
    let mut v = boxes(of);
    (v["id"], v["side"], v["dry"]) = (json!(id(app, name)), json!(side), json!(dry));
    call(app, "item.trade", v)
}

#[test]
fn buys_and_sells() {
    let app = App::test("ko", TODAY);
    call(&app, "item.save", holding("주식", "units", &[("qty", "10"), ("avg", "70,000"), ("price", "75,000")]));
    call(&app, "item.save", holding("펀드", "total", &[("cost", "6,000,000"), ("value", "6,540,000")]));
    call(&app, "item.save", json!({ "item": { "kind": "loan", "name": "대출", "currency": "KRW", "boxes": { "amount": "45,600,000" } } }));
    call(&app, "clock.set", json!({ "date": "2026-12-30" }));

    let r = trade(&app, "주식", "buy", &[("qty", "10"), ("price", "90,000")], true);
    assert_eq!((&r["boxes"]["qty"], &r["boxes"]["avg"], &r["boxes"]["price"], &r["undo"]), (&json!("20"), &json!("80,000"), &json!("75,000"), &Value::Null));
    assert_eq!(boxed(&app, "주식", &["qty"]), ["10"]);
    trade(&app, "주식", "buy", &[("qty", "20"), ("price", "90,000")], false);
    assert_eq!((boxed(&app, "주식", &["qty", "price"]), &item(&app, "주식")["checked_on"]), (vec!["30".into(), "75,000".into()], &json!(TODAY)));
    let r = trade(&app, "주식", "sell", &[("qty", "31")], true);
    assert_eq!(r["bad"], json!({ "qty": { "key": "bad.too_many", "vars": { "n": "30" } } }));
    trade(&app, "주식", "sell", &[("qty", "10")], false);
    assert_eq!(boxed(&app, "주식", &["qty", "price"]), ["20", "75,000"]);

    trade(&app, "펀드", "buy", &[("amount", "300,000")], false);
    assert_eq!(boxed(&app, "펀드", &["cost", "value"]), ["6,300,000", "6,840,000"]);
    trade(&app, "펀드", "sell", &[("amount", "3,420,000")], false);
    assert_eq!(boxed(&app, "펀드", &["cost", "value"]), ["3,150,000", "3,420,000"]);

    trade(&app, "대출", "minus", &[("amount", "400,000")], false);
    assert_eq!(boxed(&app, "대출", &["amount"]), ["45,200,000"]);
    let r = trade(&app, "대출", "minus", &[("amount", "45,200,001")], true);
    assert_eq!(r["bad"]["amount"], json!({ "key": "bad.too_much", "vars": { "amount": "45,200,000원" } }));
    let r = trade(&app, "대출", "minus", &[("amount", "45,200,000")], false);
    assert_eq!(r["closes"], true);
    let s = state(&app);
    assert_eq!((&s["closed"][0]["name"], &s["closed"][0]["closed_value"], &s["closed"][0]["closed_on"], &s["sum"]["loans"]), (&json!("대출"), &json!(45_200_000), &json!("2026-12-30"), &json!(0)));
}

#[test]
fn halves_a_fund_as_the_spec_says() {
    let app = App::test("ko", TODAY);
    call(&app, "item.save", holding("펀드", "total", &[("cost", "6,000,000"), ("value", "6,540,000")]));
    trade(&app, "펀드", "sell", &[("amount", "3,270,000")], false);
    assert_eq!(boxed(&app, "펀드", &["cost", "value"]), ["3,000,000", "3,270,000"]);
}

#[test]
fn sells_all_from_a_text_and_opens_it_again() {
    let (app, _) = saved();
    let p = read(&app, "푸른숲바이오 전부 팔았어\n별빛전자 10주 74,000원에 더 샀어\n전세대출 40만원 갚았어");
    let r = saves(&app, &p);
    assert_eq!((&r["n"], &r["trade"]), (&json!(3), &json!(true)));
    let s = state(&app);
    let gone = &s["closed"][0];
    assert_eq!((&gone["name"], &gone["closed_value"], &gone["boxes"]["qty"]), (&json!("푸른숲바이오"), &json!(1_416_000), &json!("12")));
    assert_eq!((boxed(&app, "별빛전자", &["qty", "avg", "price"]), boxed(&app, "전세대출", &["amount"])), (vec!["40".into(), "65,000".into(), "71,500".into()], vec!["45,200,000".into()]));
    call(&app, "item.reopen", json!({ "id": gone["id"] }));
    assert_eq!(boxed(&app, "푸른숲바이오", &["qty", "avg", "price"]), ["12", "145,000", "118,000"]);
}

#[test]
fn takes_a_saved_preview_back() {
    let app = sampled("ko");
    let before = state(&app);
    let text = call(&app, "sample.text", json!({}))["text"].clone();
    let p = call(&app, "read", json!({ "text": text }))["preview"].clone();
    let r = saves(&app, &p);
    assert_eq!((&state(&app)["draft"], records(&app).len()), (&Value::Null, 5));
    // Reading or looking in between is no change.
    call(&app, "look", json!({}));
    let back = call(&app, "undo", json!({ "undo": r["undo"] }));
    assert_eq!(back["draft"], json!({ "text": text, "preview": p }));
    let after = state(&app);
    for k in ["items", "records", "sum", "fx", "sample", "changes"] {
        assert_eq!(after[k], before[k], "{k}");
    }
    assert_eq!(after["draft"]["preview"]["rows"].as_array().unwrap().len(), 9);
    let r = saves(&app, &p);
    call(&app, "item.save", json!({ "item": cash("새 통장", "1") }));
    assert_eq!(fails(&app, "undo", json!({ "undo": r["undo"] })), "error.undo_late");
}

#[test]
fn makes_a_record_only_when_a_value_changes() {
    let app = sampled("ko");
    let bank = id(&app, "입출금통장");
    let edit = |name: &str, amount: &str| json!({ "id": bank, "item": { "name": name, "place": "구름은행", "boxes": { "amount": amount } } });
    call(&app, "item.save", edit("생활비 통장", "2,480,000"));
    assert_eq!((records(&app).len(), &item(&app, "생활비 통장")["checked_on"]), (4, &json!("2026-11-29")));
    call(&app, "item.save", edit("생활비 통장", "2,500,000"));
    assert_eq!((records(&app).last().unwrap().as_str(), &item(&app, "생활비 통장")["checked_on"]), (TODAY, &json!(TODAY)));
    call(&app, "item.save", edit("생활비 통장", "2,600,000"));
    assert_eq!((records(&app).len(), &state(&app)["records"][4]["net"]), (5, &json!(70_575_200)));
    assert_eq!(state(&app)["records"][3]["net"], 70_455_200);
}

#[test]
fn saves_all_rows_or_none() {
    let app = sampled("ko");
    let mut p = read(&app, "새 통장 1,000원\n다른 통장 2,000원");
    p["rows"][1]["boxes"]["amount"] = json!("");
    let r = call(&app, "preview.save", json!({ "preview": p }));
    assert_eq!((&r, net(&app), records(&app).len()), (&json!({ "wrong": { "r2": { "amount": { "key": "bad.amount", "vars": {} } } } }), 70_455_200, 4));
    p["rows"][1]["on"] = json!(false);
    assert_eq!(saves(&app, &p)["n"], 1);
    assert_eq!((net(&app), &state(&app)["sample"]["offer"]), (70_456_200, &json!(true)));
    call(&app, "sample.keep", json!({}));
    assert_eq!(state(&app)["sample"]["offer"], false);
    p["rows"][0]["on"] = json!(false);
    assert_eq!(fails(&app, "preview.save", json!({ "preview": p })), "error.nothing");
}

#[test]
fn does_not_count_what_was_there_before_as_saved() {
    let app = sampled("ko");
    let mut p = read(&app, "비상금 1,000,000원");
    p["rows"][0]["existing"] = json!(true);
    saves(&app, &p);
    let parts = state(&app)["changes"]["parts"].clone();
    assert_eq!((&parts[0]["kind"], &parts[0]["sum"], parts.as_array().unwrap().len()), (&json!("filled"), &json!(1_000_000), 1));
}

#[test]
fn clears_the_sample_and_keeps_the_rest() {
    let (app, _) = saved();
    call(&app, "item.save", json!({ "item": cash("내 통장", "1,000,000") }));
    call(&app, "look", json!({}));
    call(&app, "sample.clear", json!({}));
    let s = state(&app);
    assert_eq!((s["items"].as_array().unwrap().len(), &s["sum"]["net"], records(&app)), (1, &json!(1_000_000), vec![TODAY.to_string()]));
    assert_eq!((&s["fx"], &s["sample"], &s["look"]), (&json!([]), &json!({ "items": 0, "records": 0, "try": false, "offer": false }), &Value::Null));
    let (app, _) = saved();
    call(&app, "sample.clear", json!({}));
    let s = state(&app);
    assert_eq!((&s["empty"], &s["records"], &s["fx"]), (&json!(true), &json!([]), &json!([])));
}

#[test]
fn deletes_from_every_record_and_closes_from_none() {
    let (app, _) = saved();
    call(&app, "item.delete", json!({ "ids": [id(&app, "전세보증금")] }));
    let nets: Vec<i64> = state(&app)["records"].as_array().unwrap().iter().map(|r| r["net"].as_i64().unwrap()).collect();
    assert_eq!(nets, [-12_721_840, -11_380_120, -11_095_680, -9_544_800, -6_589_800]);
    assert_eq!(state(&app)["changes"]["pct"], Value::Null);
    let ids: Vec<Value> = state(&app)["items"].as_array().unwrap().iter().map(|i| i["id"].clone()).collect();
    ids.iter().for_each(|i| drop(call(&app, "item.close", json!({ "id": i }))));
    let s = state(&app);
    assert_eq!((&s["empty"], &s["sum"]["net"], s["records"].as_array().unwrap().len(), &s["records"][4]["net"]), (&json!(false), &json!(0), 5, &json!(0)));
    call(&app, "item.delete", json!({ "ids": ids }));
    assert_eq!((&state(&app)["empty"], records(&app).len()), (&json!(true), 0));
}

#[test]
fn deletes_a_record_but_not_the_newest() {
    let (app, _) = saved();
    assert_eq!(fails(&app, "record.delete", json!({ "date": TODAY })), "error.last_record");
    call(&app, "record.delete", json!({ "date": "2026-11-29" }));
    let s = state(&app);
    assert_eq!((records(&app).len(), &s["changes"]["a"]), (4, &json!("2026-10-29")));
    assert_eq!(fails(&app, "state", json!({ "a": TODAY, "b": "2026-10-29" })), "error.order");
}

#[test]
fn writes_many_values_at_once() {
    let (app, _) = saved();
    call(&app, "clock.set", json!({ "date": "2027-02-10" }));
    assert!(item(&app, "정기예금")["old"] == true && item(&app, "정기예금")["days_left"] == -20);
    let (stock, bank) = (id(&app, "별빛전자"), id(&app, "입출금통장"));
    let rows = json!([{ "id": stock, "text": "300,000" }, { "id": bank, "text": "x" }]);
    let r = call(&app, "bulk.check", json!({ "rows": rows }));
    assert_eq!((&r["rows"][stock.to_string()], &r["rows"][bank.to_string()]["bad"]["key"]), (&json!({ "bad": null, "far": true }), &json!("bad.amount")));
    assert_eq!(call(&app, "bulk.save", json!({ "rows": rows, "touch": true }))["wrong"][bank.to_string()]["key"], "bad.amount");
    let r = call(&app, "bulk.save", json!({ "rows": [{ "id": stock, "text": "72,000" }], "touch": true }));
    assert_eq!((&r["n"], &r["compare"]), (&json!(1), &json!(true)));
    assert_eq!((boxed(&app, "별빛전자", &["qty", "price"]), &item(&app, "정기예금")["age"]), (vec!["30".into(), "72,000".into()], &json!(0)));
    call(&app, "undo", json!({ "undo": r["undo"] }));
    assert_eq!((boxed(&app, "별빛전자", &["price"]), records(&app).len()), (vec!["71,500".into()], 5));
}

#[test]
fn keeps_the_base_currency_once_there_is_an_item() {
    let app = App::test("ja", TODAY);
    assert_eq!(state(&app)["base"], "JPY");
    call(&app, "currency.set", json!({ "currency": "EUR" }));
    let r = call(&app, "item.save", json!({ "item": { "kind": "cash", "name": "x", "currency": "EUR", "boxes": { "amount": "12.50" } } }));
    assert_eq!((net(&app), &r["compare"]), (1250, &json!(false)));
    call(&app, "item.close", json!({ "id": r["id"] }));
    assert_eq!(fails(&app, "currency.set", json!({ "currency": "USD" })), "error.currency_fixed");
}

#[test]
fn tells_what_is_wrong_with_each_box() {
    let app = App::test("ko", TODAY);
    let wrong = |item: Value| {
        let r = call(&app, "item.save", json!({ "item": item }));
        r["wrong"].as_object().unwrap_or_else(|| panic!("{r}")).iter().map(|(k, v)| (k.clone(), v["key"].as_str().unwrap().to_string())).collect::<Vec<_>>()
    };
    let of = |x: &[(&str, &str)]| x.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
    assert_eq!(wrong(json!({ "kind": "cash", "name": " ", "currency": "KRW", "boxes": { "amount": "", "rate": "101", "end_date": "2027-02-30" } })), of(&[("amount", "bad.amount"), ("end_date", "bad.date"), ("name", "bad.name"), ("rate", "bad.rate")]));
    assert_eq!(wrong(json!({ "kind": "x", "name": "a", "currency": "XXX", "boxes": { "amount": "1" } })), of(&[("currency", "bad.currency"), ("kind", "bad.kind")]));
    assert_eq!(wrong(json!({ "kind": "cash", "name": "a", "currency": "KRW", "boxes": { "amount": "10,000,000,000,001" } })), of(&[("amount", "bad.amount_top")]));
    assert_eq!(wrong(holding("a", "units", &[("qty", "0")])["item"].clone()), of(&[("price", "bad.unit_price"), ("qty", "bad.qty")]));
    assert_eq!(wrong(holding("a", "units", &[("qty", "1,000,000,000"), ("price", "1,000,000,000")])["item"].clone()), of(&[("price", "bad.amount_top")]));
    assert_eq!(wrong(holding("a", "total", &[])["item"].clone()), of(&[("value", "bad.worth")]));
    assert_eq!(state(&app)["empty"], true);
}

#[test]
fn looks_without_the_model() {
    let (app, _) = saved();
    call(&app, "look", json!({}));
    let look = &state(&app)["look"];
    let cards = look["cards"].as_array().unwrap();
    let of: Vec<(&str, &Value)> = cards.iter().map(|c| (c["fact"].as_str().unwrap(), &c["sum"])).collect();
    assert_eq!((of, &look["by"], &look["changed"]), (vec![("saved", &json!(2_582_000)), ("market", &json!(298_040)), ("maturity", &Value::Null)], &json!("rules"), &json!(false)));
    let ends: Vec<_> = cards[1]["rows"].as_array().unwrap().iter().map(|r| (r["name"].as_str().unwrap(), r["sum"].as_i64().unwrap(), r["role"].as_str().unwrap())).collect();
    assert_eq!(ends, [("미국 500 ETF", 149_040, "best"), ("푸른숲바이오", -96_000, "worst")]);
    assert_eq!((&cards[2]["rows"][0]["name"], &cards[2]["rows"][0]["days"], &cards[2]["action"]["do"]), (&json!("정기예금"), &json!(23), &json!("open")));
    assert_eq!((&look["headline"], &cards[0]["sentence"]), (&json!("순자산이 늘었어요. 모으거나 갚은 돈이 가장 크게 보탰어요."), &json!("모으거나 갚은 돈이 순자산을 늘렸어요.")));
    call(&app, "item.save", json!({ "item": cash("통장", "1") }));
    assert_eq!(state(&app)["look"]["changed"], true);
}

#[test]
fn keeps_of_a_look_only_what_holds() {
    let (app, _) = saved();
    let log = Arc::new(std::sync::Mutex::new(String::new()));
    let seen = log.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |p| {
        *lock(&seen) = p["input"].as_str().unwrap().into();
        Ok(json!({ "value": { "headline": "모은 돈 덕분에 3% 늘었어요", "cards": [{ "fact_id": "market", "sentence": "미국 500 ETF 가 오르고 푸른숲바이오는 내렸어요" }, { "fact_id": "nope", "sentence": "x" },
            { "fact_id": "market", "sentence": "또" }, { "fact_id": "saved", "sentence": "258만원 모았어요" }] } }))
    }));
    call(&app, "look", json!({}));
    let look = state(&app)["look"].clone();
    let said: Vec<&str> = look["cards"].as_array().unwrap().iter().map(|c| c["sentence"].as_str().unwrap()).collect();
    assert_eq!((said, &look["by"]), (vec!["미국 500 ETF 가 오르고 푸른숲바이오는 내렸어요", "모으거나 갚은 돈이 순자산을 늘렸어요."], &json!("model")));
    assert_eq!(look["headline"], "순자산이 늘었어요. 모으거나 갚은 돈이 가장 크게 보탰어요.");
    let sent = lock(&log).replace("미국 500 ETF", "").replace(|c: char| !c.is_ascii_digit(), " ");
    assert!(sent.split_whitespace().all(|n| n.len() == 1), "{sent}");

    let other = app.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| {
        assert_eq!((&state(&other)["looking"], call(&other, "look", json!({}))), (&json!(true), json!({ "running": true })));
        call(&other, "look.stop", json!({}));
        Ok(json!({ "value": { "headline": "늦은 답", "cards": [{ "fact_id": "saved", "sentence": "늦은 답" }] } }))
    }));
    assert_eq!(call(&app, "look", json!({})), json!({ "stopped": true }));
    assert_eq!(state(&app)["look"], look);
}

/// The item as a panel that has just opened it holds it.
fn opened(app: &App, name: &str) -> (i64, Value) {
    let i = item(app, name);
    let base = json!({ "name": i["name"], "place": i["place"], "memo": i["memo"], "mode": i["mode"], "boxes": i["boxes"] });
    (i["id"].as_i64().unwrap(), base)
}

/// What the app's AI does with its tool.
fn by_ai(app: &App, args: Value) {
    crate::tools::call(app, "net_worth_edit", &args, None, false).unwrap_or_else(|e| panic!("{e:?}"));
}

#[test]
fn saves_only_what_the_person_changed() {
    let app = sampled("ko");
    let (id, base) = opened(&app, "입출금통장");
    by_ai(&app, json!({ "action": "update", "updates": [{ "id": id, "set": { "amount": 2_000_000 } }] }));
    let mut mine = base.clone();
    mine["name"] = json!("월급 통장 ");
    let shown = call(&app, "item.merge", json!({ "id": id, "item": mine, "base": base }));
    assert_eq!((&shown["item"]["name"], &shown["item"]["boxes"]["amount"], &shown["clash"]), (&json!("월급 통장 "), &json!("2,000,000"), &json!({})));
    call(&app, "item.save", json!({ "id": id, "item": mine, "base": base }));
    let now = item(&app, "월급 통장");
    assert_eq!((&now["boxes"]["amount"], &now["place"]), (&json!("2,000,000"), &json!("구름은행")));
}

#[test]
fn tells_when_both_changed_the_same_box() {
    let app = sampled("ko");
    let (id, base) = opened(&app, "입출금통장");
    by_ai(&app, json!({ "action": "update", "updates": [{ "id": id, "set": { "amount": 2_000_000 } }] }));
    let mut mine = base.clone();
    mine["boxes"]["amount"] = json!("1,700,000");
    let r = call(&app, "item.save", json!({ "id": id, "item": mine, "base": base }));
    assert_eq!((&r["clash"], &item(&app, "입출금통장")["boxes"]["amount"]), (&json!({ "amount": "2,000,000" }), &json!("2,000,000")));
    assert!(call(&app, "item.save", json!({ "id": id, "item": r["item"], "base": r["base"] }))["id"].is_i64());
    assert_eq!(item(&app, "입출금통장")["boxes"]["amount"], "1,700,000");
}

#[test]
fn keeps_the_values_of_one_way_of_counting_together() {
    let app = sampled("ko");
    let (id, base) = opened(&app, "별빛전자");
    let total = json!({ "mode": "total", "boxes": { "cost": "1,000,000", "value": "1,200,000", "end_date": "" } });
    let mut other = base.clone();
    total.as_object().unwrap().iter().for_each(|(k, v)| other[k] = v.clone());
    call(&app, "item.save", json!({ "id": id, "item": other }));
    let mut named = base.clone();
    named["memo"] = json!("메모");
    let shown = call(&app, "item.merge", json!({ "id": id, "item": named, "base": base }));
    assert_eq!((&shown["item"]["mode"], &shown["item"]["boxes"]["value"], &shown["item"]["boxes"]["qty"], &shown["clash"]), (&json!("total"), &json!("1,200,000"), &json!(""), &json!({})));
    let mut priced = base.clone();
    priced["boxes"]["price"] = json!("70,000");
    let shown = call(&app, "item.merge", json!({ "id": id, "item": priced, "base": base }));
    assert_eq!((&shown["item"]["mode"], &shown["item"]["boxes"]["price"], &shown["clash"]), (&json!("units"), &json!("70,000"), &json!({ "mode": "total" })));
}

#[test]
fn an_item_that_is_gone_cannot_be_saved_or_followed() {
    let app = sampled("ko");
    let (id, base) = opened(&app, "입출금통장");
    call(&app, "item.close", json!({ "id": id }));
    for method in ["item.save", "item.merge"] {
        assert_eq!(fails(&app, method, json!({ "id": id, "item": base, "base": base })), "error.gone");
    }
}
