use crate::app::App;
use crate::mcp::Server;
use crate::rpc::lock;
use crate::{amount, day, find_app_env, tools};
use serde_json::{Value, json};
use std::sync::Arc;

const TODAY: &str = "2026-12-28";

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn state(app: &App, month: &str) -> Value {
    call(app, "state", json!({ "month": month }))
}

/// `month day type amount category method memo`
fn item(date: &str, kind: &str, amount: i64, category: &str, method: &str, memo: &str) -> Value {
    json!({ "type": kind, "date": format!("2026-{date}"), "amount": amount, "category": category, "method": method, "memo": memo })
}

/// The table of the spec.
fn book() -> Arc<App> {
    let app = App::test("ko", TODAY);
    let items = [
        item("12-28", "expense", 12000, "food", "cash", "점심"),
        item("12-28", "expense", 8000, "food", "card", "저녁"),
        item("12-28", "expense", 5000, "transport", "card", "버스"),
        item("12-28", "refund", 3000, "food", "cash", "점심값 받음"),
        item("12-28", "income", 3_000_000, "salary", "bank", "급여"),
        item("12-28", "expense", 4000, "food", "card", "커피"),
        item("12-28", "expense", 500, "other", "bank", "인출 수수료"),
        item("12-27", "expense", 15000, "transport", "cash", "택시"),
        item("12-20", "expense", 23500, "grocery", "card", "별마트"),
        item("11-20", "expense", 50000, "grocery", "card", "별마트"),
    ];
    call(&app, "entries.add", json!({ "items": items }));
    call(&app, "budgets.save", json!({ "items": { "total": "100,000", "food": "2만", "transport": "50000" } }));
    app
}

fn id_of(s: &Value, memo: &str) -> i64 {
    s["entries"].as_array().unwrap().iter().find(|e| e["memo"] == memo).unwrap()["id"].as_i64().unwrap()
}

fn answers(app: &App, answer: Value) {
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| Ok(json!({ "value": answer }))));
}

#[test]
fn works_out_the_month_of_the_spec() {
    let app = book();
    let m = &state(&app, "2026-12")["month"];
    assert_eq!((&m["spend"], &m["income"], &m["net"]), (&json!(65000), &json!(3_000_000), &json!(2_935_000)));
    let cats: Vec<(&str, i64, i64)> =
        m["cats"].as_array().unwrap().iter().map(|c| (c["id"].as_str().unwrap(), c["amount"].as_i64().unwrap(), c["percent"].as_i64().unwrap())).collect();
    assert_eq!(cats, [("grocery", 23500, 36), ("food", 21000, 32), ("transport", 20000, 31), ("other", 500, 1)]);
    let bars: Vec<(&str, i64, i64, bool)> = m["bars"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| (b["target"].as_str().unwrap(), b["percent"].as_i64().unwrap(), b["left"].as_i64().unwrap(), b["over"].as_bool().unwrap()))
        .collect();
    assert_eq!(bars, [("total", 65, 35000, false), ("food", 105, -1000, true), ("transport", 40, 30000, false)]);
    assert_eq!(m["now"], json!({ "day": 28, "days": 31, "percent": 90 }));
    assert_eq!(m["compare"], json!({ "before": 50000, "diff": 15000, "percent": 30, "same_days": true }));
    assert_eq!((&m["forecast"], &m["a_day"]), (&json!(71964), &json!(11666)));
}

#[test]
fn works_everything_out_again_after_a_change() {
    let app = book();
    let s = state(&app, "2026-12");
    call(&app, "entries.update", json!({ "id": id_of(&s, "버스"), "item": item("12-28", "expense", 7000, "transport", "card", "버스") }));
    assert_eq!(state(&app, "2026-12")["month"]["spend"], 67000);
    call(&app, "entries.delete", json!({ "ids": [id_of(&s, "저녁")] }));
    let m = &state(&app, "2026-12")["month"];
    let bar = |i: usize| (m["bars"][i]["target"].as_str().unwrap(), m["bars"][i]["spent"].as_i64().unwrap(), m["bars"][i]["percent"].as_i64().unwrap());
    assert_eq!([bar(0), bar(1), bar(2)], [("total", 59000, 59), ("food", 13000, 65), ("transport", 22000, 44)]);
    assert_eq!(m["compare"]["diff"], 9000);
    let november = state(&app, "2026-11");
    call(&app, "entries.delete", json!({ "ids": [id_of(&november, "별마트")] }));
    assert_eq!(state(&app, "2026-12")["month"]["compare"], Value::Null);
}

#[test]
fn compares_without_a_percent_when_the_month_before_was_not_above_zero() {
    let app = App::test("ko", TODAY);
    call(&app, "entries.add", json!({ "items": [item("11-20", "refund", 5000, "food", "", "환불"), item("12-01", "expense", 1000, "food", "", "빵")] }));
    assert_eq!(state(&app, "2026-12")["month"]["compare"], json!({ "before": -5000, "diff": 6000, "percent": null, "same_days": true }));
    let past = &state(&app, "2026-11")["month"];
    assert_eq!((&past["cats"][0]["percent"], &past["forecast"], &past["now"]), (&Value::Null, &Value::Null, &Value::Null));
}

#[test]
fn compares_short_months_until_their_last_day() {
    let app = App::test("ko", "2026-03-30");
    let of = |date: &str, amount: i64| item(date, "expense", amount, "food", "", "빵");
    call(&app, "entries.add", json!({ "items": [of("02-28", 1000), of("03-30", 3000)] }));
    assert_eq!(state(&app, "2026-03")["month"]["compare"]["before"], 1000);
    call(&app, "clock.set", json!({ "date": "2026-03-02" }));
    let m = &state(&app, "2026-03")["month"];
    assert_eq!((&m["compare"]["before"], &m["forecast"]), (&json!(0), &Value::Null));
}

#[test]
fn fills_the_sample_as_the_spec_says() {
    let app = App::test("ko", TODAY);
    call(&app, "sample.load", json!({}));
    let s = state(&app, "2026-12");
    let m = &s["month"];
    assert_eq!(s["entries"].as_array().unwrap().len(), 22);
    assert_eq!((&m["income"], &m["spend"], &m["net"], &m["forecast"], &m["a_day"]), (&json!(2_800_000), &json!(1_015_700), &json!(1_784_300), &json!(1_059_704), &json!(28100)));
    assert_eq!((&m["compare"]["before"], &m["compare"]["diff"]), (&json!(949_000), &json!(66_700)));
    let bars: Vec<(&str, i64, i64)> = m["bars"].as_array().unwrap().iter().map(|b| (b["target"].as_str().unwrap(), b["percent"].as_i64().unwrap(), b["left"].as_i64().unwrap())).collect();
    assert_eq!(bars, [("total", 92, 84300), ("food", 110, -13400), ("transport", 94, 5200), ("grocery", 66, 41000)]);
    let facts = tools::call(&app, "household_budget_month", &json!({}), None, false).unwrap()["result"]["facts"].clone();
    let of = |id: &str, k: &str| facts.as_array().unwrap().iter().find(|f| f["id"] == id).unwrap_or_else(|| panic!("{id} in {facts}"))[k].clone();
    assert_eq!(facts.as_array().unwrap().iter().map(|f| f["kind"].as_str().unwrap()).collect::<Vec<_>>(), ["category_over", "category_rise", "frequent", "no_budget", "pace_ok"]);
    assert_eq!((of("category_over:food", "over"), of("category_rise:food", "rise")), (json!(13400), json!(63500)));
    assert_eq!((of("frequent", "count"), of("frequent", "sum"), of("no_budget:home", "suggest"), of("pace_ok", "left")), (json!(4), json!(18000), json!(620_000), json!(40296)));

    let early = App::test("ko", "2026-12-15");
    call(&early, "sample.load", json!({}));
    let s = state(&early, "2026-12");
    assert_eq!((s["entries"].as_array().unwrap().len(), &s["month"]["spend"], &s["month"]["forecast"]), (12, &json!(783_500), &json!(973_900)));
}

#[test]
fn clears_the_sample_and_keeps_what_a_person_wrote_or_changed() {
    let app = App::test("en", TODAY);
    call(&app, "budgets.save", json!({ "items": { "food": "99" } }));
    call(&app, "sample.load", json!({}));
    assert_eq!(call(&app, "sample.load", json!({}))["added"], false);
    let s = state(&app, "2026-12");
    assert_eq!((&s["currency"], &s["month"]["spend"]), (&json!("USD"), &json!(101_570)));
    call(&app, "entries.add", json!({ "items": [item("12-28", "expense", 5, "food", "", "Tea")] }));
    call(&app, "entries.update", json!({ "id": id_of(&s, "Winter gloves"), "item": item("12-20", "expense", 30, "shopping", "", "Winter gloves") }));
    call(&app, "budgets.save", json!({ "items": { "total": "1,200", "grocery": "120.00" } }));
    call(&app, "sample.clear", json!({}));
    let s = state(&app, "2026-12");
    assert_eq!(s["entries"].as_array().unwrap().iter().map(|e| e["memo"].as_str().unwrap()).collect::<Vec<_>>(), ["Tea", "Winter gloves"]);
    let left: Vec<(&str, i64)> = s["month"]["bars"].as_array().unwrap().iter().map(|b| (b["target"].as_str().unwrap(), b["budget"].as_i64().unwrap())).collect();
    assert_eq!(left, [("total", 120_000), ("food", 9900)]);
}

#[test]
fn saves_all_rows_or_none() {
    let app = App::test("ko", TODAY);
    let r = call(&app, "entries.add", json!({ "items": [item("12-28", "expense", 1000, "food", "", "빵"), { "type": "income", "date": "2026-02-30", "amount": "", "category": "food" }] }));
    assert_eq!(r["wrong"], json!([{ "row": 1, "bad": [{ "field": "amount", "key": "bad.amount" }, { "field": "date", "key": "bad.date" }, { "field": "category", "key": "bad.category" }] }]));
    assert_eq!(state(&app, "2026-12")["empty"], true);
    let r = call(&app, "entries.add", json!({ "items": [item("12-28", "expense", 1000, "food", "", "빵"), item("12-28", "expense", 2000, "food", "", "우유")] }));
    assert_eq!(state(&app, "2026-12")["month"]["spend"], 3000);
    call(&app, "entries.undo", json!({ "batch": r["batch"] }));
    assert_eq!(state(&app, "2026-12")["empty"], true);
}

#[test]
fn lists_the_newest_first() {
    let app = App::test("ko", TODAY);
    let at = |time: Value, memo: &str| json!({ "type": "expense", "date": TODAY, "time": time, "amount": 1, "category": "food", "memo": memo });
    call(&app, "entries.add", json!({ "items": [at(Value::Null, "c"), at(json!("09:00"), "b"), at(json!("18:00"), "a"), at(Value::Null, "d"), item("12-29", "expense", 1, "food", "", "z")] }));
    assert_eq!(state(&app, "2026-12")["entries"].as_array().unwrap().iter().map(|e| e["memo"].as_str().unwrap()).collect::<String>(), "zabdc");
}

#[test]
fn keeps_the_currency_once_there_is_money_in_it() {
    let app = App::test("ja", TODAY);
    assert_eq!(state(&app, "2026-12")["currency"], "JPY");
    call(&app, "currency.set", json!({ "currency": "EUR" }));
    call(&app, "entries.add", json!({ "items": [{ "type": "expense", "date": TODAY, "amount": "12.50", "category": "food" }] }));
    assert_eq!(state(&app, "2026-12")["entries"][0]["amount"], 1250);
    assert_eq!(app.call("currency.set", &json!({ "currency": "USD" })).unwrap_err().1, "error.currency_fixed");
}

// ---------- reading a text ----------

fn read(app: &App, text: &str) -> Value {
    call(app, "read", json!({ "text": text }))["preview"].clone()
}

fn model_item(line: i64, date: &str, amount: f64, category: &str, memo: &str) -> Value {
    json!({ "line": line, "kind": "expense", "refund": false, "date": date, "time": null, "amount": amount, "category": category, "method": null, "memo": memo, "guessed": [] })
}

#[test]
fn reads_by_simple_rules_without_the_model() {
    let app = App::test("ko", TODAY);
    let p = read(&app, "어제 택시 15000원 카드, 영화 14,000원 현금\n월급 250만원 계좌\n12/20 18:20 별마트 3만5천원\n산책함\n커피 4000");
    assert_eq!((&p["by"], &p["unread"]), (&json!("rules"), &json!(["산책함"])));
    let rows: Vec<(&str, &str, &str, i64, &str, &str)> = p["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            let t = |k: &str| r[k].as_str().unwrap_or("-");
            (t("date"), t("type"), t("memo"), r["amount"].as_i64().unwrap(), t("category"), t("method"))
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("2026-12-27", "expense", "택시", 15000, "other", "card"),
            ("2026-12-27", "expense", "영화", 14000, "other", "cash"),
            ("2026-12-28", "income", "월급", 2_500_000, "salary", "bank"),
            ("2026-12-20", "expense", "별마트", 35000, "other", "-"),
            ("2026-12-28", "expense", "커피", 4000, "other", "-"),
        ]
    );
    assert_eq!((&p["rows"][0]["guessed"], &p["rows"][4]["guessed"], &p["rows"][3]["time"]), (&json!(["category"]), &json!(["date", "category"]), &json!("18:20")));
}

#[test]
fn reads_by_simple_rules_in_every_language() {
    for (lang, text) in [
        ("en", "Yesterday taxi $15 card, movie $14 cash"),
        ("ja", "昨日 タクシー 1500円 カード、映画 1800円 現金"),
        ("zh-Hans", "昨天打车 35元 银行卡，电影 50元 现金"),
        ("es", "Ayer taxi 15 € tarjeta, cine 9 € efectivo"),
        ("fr", "Hier taxi 15 € carte, cinéma 11 € espèces"),
        ("pt-BR", "Ontem táxi R$ 25 cartão, cinema R$ 30 dinheiro"),
    ] {
        let p = read(&App::test(lang, TODAY), text);
        let rows = p["rows"].as_array().unwrap();
        let of = |k: &str| rows.iter().map(|r| r[k].as_str().unwrap_or("-")).collect::<Vec<_>>();
        assert_eq!((of("date"), of("method")), (vec!["2026-12-27"; 2], vec!["card", "cash"]), "{lang}: {p}");
        assert!(of("memo").iter().all(|m| !m.is_empty() && !m.contains(|c: char| c.is_ascii_digit() || c == '$' || c == '€')), "{lang}: {p}");
    }
}

#[test]
fn checks_what_the_model_answers() {
    let app = App::test("ko", TODAY);
    let mut wrong = model_item(2, "2026-02-31", 9000.0, "salary", "점심");
    wrong["guessed"] = json!(["method"]);
    let mut none = model_item(3, TODAY, -5.0, "food", "빵");
    none["time"] = json!("25:00");
    answers(
        &app,
        json!({
            "items": [model_item(1, "2026-12-20", 23500.0, "grocery", "별마트"), wrong, none, model_item(4, TODAY, 15000.0, "food", "회식"), model_item(5, "2027-12-20", 5000.0, "food", "떡")],
            "ignored": [{ "line": 1, "text": "누적 412,000원", "reason": "balance" }]
        }),
    );
    let p = read(&app, "하늘카드 승인 23,500원 12/20 별마트 누적 412,000원\n점심 9900원, 커피 4천원\n빵\n4명이 6만원 나눠 냄\n12/20 떡 5000원\n뭔가 다른 줄");
    let r = &p["rows"];
    assert_eq!((&r[0]["check"], &r[0]["amount"]), (&json!(false), &json!(23500)));
    assert_eq!((&r[1]["date"], &r[1]["category"], &r[1]["guessed"], &r[1]["check"]), (&json!(TODAY), &json!("other"), &json!(["method", "date", "category"]), &json!(true)));
    assert_eq!((&r[2]["amount"], &r[2]["time"]), (&Value::Null, &Value::Null));
    assert_eq!((&r[3]["check"], &r[4]["date"]), (&json!(true), &json!("2026-12-20")));
    assert_eq!(p["missed"].as_array().unwrap().iter().map(|m| m["amount"].as_i64().unwrap()).collect::<Vec<_>>(), [9900, 4000]);
    assert_eq!((&p["dropped"][0]["reason"], &p["dropped"][0]["amount"], &p["unread"]), (&json!("balance"), &json!(412_000), &json!(["뭔가 다른 줄"])));
}

#[test]
fn hides_numbers_from_the_model_and_shows_them_to_the_person() {
    let app = App::test("ko", TODAY);
    let sent = Arc::new(std::sync::Mutex::new(String::new()));
    let keep = sent.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |p| {
        *lock(&keep) = p["input"].as_str().unwrap().into();
        Ok(json!({ "value": { "items": [], "ignored": [] } }))
    }));
    let p = read(&app, "110-234-567890 으로 5,000원");
    assert!(lock(&sent).contains("**** 으로 5,000원") && !lock(&sent).contains("567890"));
    assert_eq!(p["unread"], json!(["110-234-567890 으로 5,000원"]));
}

#[test]
fn asks_long_texts_in_parts_and_refuses_too_long_ones() {
    let app = App::test("ko", TODAY);
    *lock(&app.host.stand_in) = Some(Arc::new(|p| {
        let input: Value = serde_json::from_str(p["input"].as_str().unwrap()).unwrap();
        let items: Vec<Value> = input["lines"].as_array().unwrap().iter().map(|l| model_item(l["line"].as_i64().unwrap(), TODAY, 1000.0, "food", "빵")).collect();
        Ok(json!({ "value": { "items": items, "ignored": [] } }))
    }));
    let p = read(&app, &"빵 1000원\n".repeat(100));
    assert_eq!((p["rows"].as_array().unwrap().len(), &p["unread"], &p["by"]), (100, &json!([]), &json!("model")));
    assert_eq!(app.call("read", &json!({ "text": "빵 1000원\n".repeat(101) })).unwrap_err().1, "error.too_long");
    assert_eq!(app.call("read", &json!({ "text": "가".repeat(10_001) })).unwrap_err().1, "error.too_long");
}

#[test]
fn remembers_a_corrected_category_and_knows_what_is_there() {
    let app = App::test("ko", TODAY);
    let mut row = item("12-28", "expense", 4000, "culture", "", "별 카페");
    row["learn"] = json!(true);
    call(&app, "entries.add", json!({ "items": [row] }));
    let mut guess = model_item(1, TODAY, 4000.0, "food", "별  카페");
    guess["guessed"] = json!(["category"]);
    answers(&app, json!({ "items": [guess], "ignored": [] }));
    let r = &read(&app, "별 카페 4000원")["rows"][0];
    assert_eq!((&r["category"], &r["guessed"], &r["there"], &r["on"]), (&json!("culture"), &json!([]), &json!(true), &json!(false)));
}

#[test]
fn keeps_the_draft_and_drops_an_answer_that_comes_too_late() {
    let app = App::test("ko", TODAY);
    let stop = Arc::downgrade(&app);
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| {
        let app = stop.upgrade().unwrap();
        assert_eq!(call(&app, "state", json!({}))["draft"]["reading"], true);
        call(&app, "read.stop", json!({}));
        Ok(json!({ "value": { "items": [], "ignored": [] } }))
    }));
    assert_eq!(call(&app, "read", json!({ "text": "빵 1000원" })), json!({ "stopped": true }));
    assert_eq!(call(&app, "state", json!({}))["draft"], json!({ "text": "빵 1000원" }));
    *lock(&app.host.stand_in) = None;
    read(&app, "빵 1000원");
    assert_eq!(call(&app, "state", json!({}))["draft"]["preview"]["rows"][0]["amount"], 1000);
    call(&app, "entries.add", json!({ "items": [item("12-28", "expense", 1000, "food", "", "빵")], "close_draft": true }));
    assert_eq!(call(&app, "state", json!({}))["draft"], Value::Null);
}

// ---------- a look at the month ----------

#[test]
fn keeps_only_cards_the_entries_bear_out() {
    let app = App::test("ko", TODAY);
    call(&app, "sample.load", json!({}));
    let s = state(&app, "2026-12");
    let (chicken, pizza, taxi) = (id_of(&s, "배달 치킨"), id_of(&s, "배달 피자"), id_of(&s, "택시"));
    answers(
        &app,
        json!({ "cards": [
            { "fact_id": "category_over:food", "sentence": "배달이 잦아서 예산을 넘겼어요.", "group": { "label": "배달", "entry_ids": [chicken, pizza, taxi] }, "action": "budget" },
            { "fact_id": "category_over:food", "sentence": "겹치는 카드", "group": null, "action": null },
            { "fact_id": "made_up", "sentence": "없는 사실", "group": null, "action": null },
            { "fact_id": "category_rise:food", "sentence": "6만원 늘었어요.", "group": { "label": "택시", "entry_ids": [taxi] }, "action": "entries" },
            { "fact_id": "no_budget:home", "sentence": "예산을 정해 두면 좋아요.", "group": null, "action": "budget" },
        ] }),
    );
    call(&app, "look", json!({}));
    let look = state(&app, "2026-12")["look"].clone();
    let cards = look["cards"].as_array().unwrap();
    assert_eq!((&look["by"], &look["changed"], cards.len()), (&json!("model"), &json!(false), 3));
    assert_eq!((&cards[0]["group"]["count"], &cards[0]["group"]["sum"], &cards[0]["action"]), (&json!(2), &json!(42900), &Value::Null));
    assert_eq!((&cards[1]["sentence"], &cards[1]["group"], &cards[1]["action"]), (&Value::Null, &Value::Null, &json!("entries")));
    assert_eq!((&cards[2]["nums"]["suggest"], &cards[2]["action"]), (&json!(620_000), &json!("budget")));

    call(&app, "budgets.save", json!({ "items": { "home": "620000" } }));
    assert_eq!(state(&app, "2026-12")["look"]["changed"], true);
}

#[test]
fn counts_the_entries_of_one_memo_once() {
    let app = App::test("ko", TODAY);
    call(&app, "sample.load", json!({}));
    let cafes: Vec<i64> = state(&app, "2026-12")["entries"].as_array().unwrap().iter().filter(|e| e["memo"] == "카페").map(|e| e["id"].as_i64().unwrap()).collect();
    answers(&app, json!({ "cards": [{ "fact_id": "frequent", "sentence": "카페에 자주 들렀어요.", "group": { "label": "카페", "entry_ids": cafes }, "action": "entries" }] }));
    call(&app, "look", json!({}));
    assert_eq!(state(&app, "2026-12")["look"]["cards"][0]["group"], Value::Null);
}

#[test]
fn looks_without_the_model_and_not_at_a_few_entries() {
    let app = book();
    call(&app, "look", json!({}));
    let look = state(&app, "2026-12")["look"].clone();
    assert_eq!((&look["by"], &look["cards"][0]["kind"], &look["cards"][0]["sentence"]), (&json!("facts"), &json!("category_over"), &Value::Null));
    call(&app, "look", json!({ "month": "2026-11" }));
    let past = state(&app, "2026-11");
    assert_eq!((&past["look"], &past["enough"]), (&Value::Null, &json!(false)));
}

// ---------- the assistant's tools ----------

fn edit(app: &App, args: Value) -> Result<Value, String> {
    tools::call(app, "household_budget_edit", &args, None, false).map(|v| v["result"].clone()).map_err(|e| e.1)
}

#[test]
fn adds_and_corrects_entries_for_an_assistant() {
    let app = App::test("ko", TODAY);
    let lunch = json!({ "date": TODAY, "amount": 9000, "memo": "점심" });
    let back = json!({ "date": TODAY, "amount": -3000, "category": "food", "memo": "점심값 받음" });
    let r = edit(&app, json!({ "action": "add", "entries": [lunch, back] })).unwrap();
    assert_eq!((&r["added"][0]["category"], &r["added"][1]["amount"]), (&json!("other"), &json!(-3000)));
    let again = edit(&app, json!({ "action": "add", "entries": [lunch] })).unwrap();
    assert_eq!((&again["ids"], &again["already_there"][0]["memo"]), (&json!([]), &json!("점심")));
    assert_eq!(edit(&app, json!({ "action": "add", "entries": [lunch], "allow_duplicate": true })).unwrap()["ids"].as_array().unwrap().len(), 1);
    let r = edit(&app, json!({ "action": "update", "id": r["ids"][0], "set": { "kind": "income", "amount": 9500 } })).unwrap();
    assert_eq!((&r["entry"]["category"], &r["entry"]["amount"], &r["before"]["amount"]), (&json!("other_income"), &json!(9500), &json!(9000)));
    for (args, says) in [
        (json!({ "action": "add", "entries": [{ "date": "12/28", "amount": 1 }] }), "YYYY-MM-DD"),
        (json!({ "action": "add", "entries": [{ "date": TODAY, "amount": 1, "category": "coffee" }] }), "food, grocery"),
        (json!({ "action": "add", "entries": [{ "date": TODAY, "amount": 1.5 }] }), "decimals"),
        (json!({ "action": "add", "entries": [{ "date": TODAY, "amount": -1, "kind": "income" }] }), "only an expense"),
        (json!({ "action": "set_budget", "target": "salary", "amount": 1 }), "total or one of"),
        (json!({ "action": "set_currency", "currency": "USD" }), "clear_sample"),
        (json!({ "action": "nope" }), "must be one of"),
    ] {
        let e = edit(&app, args.clone()).unwrap_err();
        assert!(e.contains(says), "{args}: {e}");
    }
    let r = edit(&app, json!({ "action": "set_budget", "target": "food", "amount": 100_000 })).unwrap();
    assert_eq!(r["before"], Value::Null);
    let found = tools::call(&app, "household_budget_entries", &json!({ "text": "점심값", "kind": "expense" }), None, false).unwrap();
    assert_eq!((found["result"]["entries"].as_array().unwrap().len(), &found["result"]["more"]), (1, &json!(0)));
}

#[test]
fn removes_only_what_the_card_showed() {
    let app = book();
    let s = state(&app, "2026-12");
    let ids: Vec<i64> = s["entries"].as_array().unwrap().iter().take(7).map(|e| e["id"].as_i64().unwrap()).collect();
    let args = json!({ "action": "delete", "ids": ids });
    assert!(edit(&app, args.clone()).unwrap_err().contains("approval"));
    let card = tools::card(&app, "household_budget_edit", &args, "ko").unwrap();
    assert_eq!((&card["rows"][0]["value"], &card["rows"][1]["value"]), (&json!("7건"), &json!("지출 26,500원 · 수입 3,000,000원")));
    let named = card["rows"][2]["value"].as_str().unwrap();
    assert!(named.lines().count() == 6 && named.ends_with("외 2건"), "{named}");
    let with = |stamp: &Value| tools::call(&app, "household_budget_edit", &args, Some(stamp), false);
    let mut bus = item("12-28", "expense", 5500, "transport", "card", "버스");
    let bus_id = id_of(&s, "버스");
    call(&app, "entries.update", json!({ "id": bus_id, "item": bus }));
    assert!(with(&card["stamp"]).unwrap_err().1.contains("changed after"));
    bus["amount"] = json!(5000);
    call(&app, "entries.update", json!({ "id": bus_id, "item": bus }));
    with(&card["stamp"]).unwrap();
    assert_eq!(state(&app, "2026-12")["entries"].as_array().unwrap().len(), 2);
}

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let app = book();
    let server = Server(app);
    let list = server.handle(&json!({ "id": 1, "method": "tools/list" })).unwrap();
    let tools = list["result"]["tools"].as_array().unwrap();
    assert!(tools.iter().all(|t| t["ask"].is_null()));
    assert_eq!(tools[2]["inputSchema"]["properties"]["action"]["enum"], json!(["add", "update", "take_offer", "mark_offers", "set_budget", "set_currency", "load_sample"]));
    assert_eq!(server.call("household_budget_edit", &json!({ "action": "delete", "ids": [1] }))["isError"], true);
    assert!(server.call("household_budget_month", &json!({}))["content"][1]["text"].as_str().unwrap().contains("\"spending\":65000"));
    assert!(server.handle(&json!({ "method": "notifications/initialized" })).is_none());
    let asking = tools::list(false)[2]["ask"].clone();
    assert_eq!(asking, json!(["delete", "remove_budget", "clear_sample"]));
}

#[test]
fn reads_the_variables_of_either_app() {
    for prefix in ["TTING_TASK_MANAGER_", "TTING_OS_"] {
        let read = |key: &str| (key == format!("{prefix}PLUGIN_DB")).then(|| "file".to_string());
        assert_eq!(find_app_env("PLUGIN_DB", read).as_deref(), Some("file"));
    }
    assert_eq!(find_app_env("PLUGIN_DB", |_| Some(String::new())), None);
}

#[test]
fn has_a_currency_and_a_calendar_for_every_language() {
    for lang in crate::LANGS {
        assert!(amount::CURRENCIES.contains(&amount::of_lang(lang)));
    }
    assert_eq!(day::nearest(day::read("2027-02-28").unwrap(), 2, 29), day::read("2024-02-29"));
}

#[test]
fn leaves_out_a_card_bill_but_not_a_purchase_by_card() {
    let app = App::test("ko", TODAY);
    let text = "카드값 50만원 통장에서 빠져나감, 점심 9000원 카드";
    let p = read(&app, text);
    let found = |p: &Value| {
        let rows = p["rows"].as_array().unwrap().iter().map(|r| r["amount"].as_i64().unwrap()).collect::<Vec<_>>();
        (rows, p["dropped"][0]["reason"].as_str().unwrap().to_string(), p["dropped"][0]["amount"].as_i64().unwrap(), p["missed"].as_array().unwrap().len())
    };
    let right = (vec![9000], "card_bill".to_string(), 500_000, 0);
    assert_eq!((&p["by"], found(&p)), (&json!("rules"), right.clone()));
    answers(&app, json!({ "items": [model_item(1, TODAY, 500_000.0, "other", "통장에서 빠져나감"), model_item(1, TODAY, 9000.0, "food", "점심")], "ignored": [] }));
    let p = read(&app, text);
    assert_eq!((&p["by"], found(&p)), (&json!("model"), right));
}

#[test]
fn shares_out_only_the_categories_above_zero() {
    let app = App::test("ko", TODAY);
    call(&app, "entries.add", json!({ "items": [item("12-28", "expense", 47000, "food", "", "장"), item("12-28", "expense", 12000, "transport", "", "버스"), item("12-28", "refund", 12000, "culture", "", "표")] }));
    let m = &state(&app, "2026-12")["month"];
    let cats: Vec<(&str, &Value)> = m["cats"].as_array().unwrap().iter().map(|c| (c["id"].as_str().unwrap(), &c["percent"])).collect();
    assert_eq!((&m["spend"], cats), (&json!(47000), vec![("food", &json!(80)), ("transport", &json!(20)), ("culture", &Value::Null)]));
}

#[test]
fn puts_a_deleted_entry_back_as_it_was() {
    let app = App::test("ko", TODAY);
    call(&app, "sample.load", json!({}));
    let mut mine = item("12-28", "refund", 3000, "food", "cash", "점심값");
    mine["time"] = json!("12:40");
    let id = call(&app, "entries.add", json!({ "items": [mine] }))["ids"][0].clone();
    let before = state(&app, "2026-12");
    for id in [id, before["entries"][3]["id"].clone()] {
        let gone = call(&app, "entries.delete", json!({ "ids": [id] }));
        assert_eq!(state(&app, "2026-12")["entries"].as_array().unwrap().len(), 22);
        assert_eq!(call(&app, "entries.restore", json!({ "removed": gone["removed"] }))["ids"], json!([id]));
        let after = state(&app, "2026-12");
        assert_eq!((&after["entries"], &after["month"], &after["sample"]), (&before["entries"], &before["month"], &before["sample"]));
    }
}

#[test]
fn other_plugins_get_one_month_without_the_sample() {
    let app = book();
    let total = |month: &str| call(&app, "share.month_total", json!({ "month": month }));
    assert_eq!(total("2026-12"), json!({ "month": "2026-12", "currency": "KRW", "income": 3_000_000, "expense": 65_000 }));
    assert_eq!(total("2026-11")["expense"], 50_000);
    assert_eq!(total("2026-10"), json!({ "month": "2026-10", "currency": "KRW", "income": 0, "expense": 0 }));
    call(&app, "sample.load", json!({}));
    assert!(state(&app, "2026-12")["sample"]["entries"].as_i64().unwrap() > 0);
    assert_eq!(total("2026-12")["expense"], 65_000);
    assert!(app.call("share.month_total", &json!({ "month": "12월" })).is_err());
}

#[test]
fn gives_other_plugins_the_sums_between_two_days() {
    let app = book();
    let total = |from: &str, to: &str| call(&app, "share.period_total", json!({ "from": from, "to": to }));
    let of = |from: &str, to: &str, income: i64, expense: i64, entries: i64| json!({ "from": from, "to": to, "currency": "KRW", "income": income, "expense": expense, "entries": entries });
    assert_eq!(total("2026-11-20", "2026-12-28"), of("2026-11-20", "2026-12-28", 3_000_000, 115_000, 10));
    assert_eq!(total("2026-11-21", "2026-12-27"), of("2026-11-21", "2026-12-27", 0, 38_500, 2), "both ends count and nothing outside them");
    assert_eq!(total("2026-10-01", "2026-10-31"), of("2026-10-01", "2026-10-31", 0, 0, 0));
    call(&app, "sample.load", json!({}));
    assert_eq!(total("2026-11-20", "2026-12-28"), of("2026-11-20", "2026-12-28", 3_000_000, 115_000, 10));
    assert_eq!(app.call("share.period_total", &json!({ "from": "2026-12", "to": "2026-12-28" })).unwrap_err().1, "bad.date");
}

#[test]
fn gives_the_same_sums_through_the_tools() {
    let app = book();
    call(&app, "sample.load", json!({}));
    let given = app.handle("activate", &json!({ "host": { "data_dir": app.env().data, "db_path": app.env().db, "lang": "ko" } })).unwrap();
    for name in tools::GIVES {
        assert!(given["methods"].as_array().unwrap().contains(&json!(name)), "{name}");
        let tool = given["tools"].as_array().unwrap().iter().find(|t| t["name"] == name).unwrap();
        assert_eq!(tool["annotations"]["readOnlyHint"], true, "{name}");
    }
    let month = call(&app, "household_budget_month_total", json!({ "month": "2026-12" }));
    assert_eq!(month["result"], call(&app, "share.month_total", json!({ "month": "2026-12" })));
    assert_eq!((&month["result"]["expense"], month["summary"].as_str().unwrap().contains("65,000")), (&json!(65_000), true));
    let days = json!({ "from": "2026-11-20", "to": "2026-12-28" });
    let period = call(&app, "household_budget_period_total", days.clone());
    assert_eq!((&period["result"], &period["result"]["entries"]), (&call(&app, "share.period_total", days), &json!(10)));
    for (name, args, says) in [
        ("household_budget_month_total", json!({ "month": "12월" }), "`month` must be YYYY-MM"),
        ("household_budget_period_total", json!({ "from": "2026-12-01" }), "YYYY-MM-DD"),
        ("household_budget_period_total", json!({ "from": "2026-12-28", "to": "2026-12-01" }), "`from` is after `to`"),
    ] {
        let e = app.call(name, &args).unwrap_err().1;
        assert!(e.contains(says), "{args}: {e}");
    }
}

const SUBS: &str = "subscriptions";
const QUOTES: &str = "quotes_invoices";
const GROCERY: &str = "grocery_list";

/// The other plugins answer with these rows. A text instead of rows is what the app refuses with.
fn others(app: &App, of: &[(&str, Value)]) {
    let of: Vec<(String, Value)> = of.iter().map(|(id, v)| (id.to_string(), v.clone())).collect();
    *lock(&app.host.stand_in) = Some(Arc::new(move |p| {
        let id = p["id"].as_str().unwrap();
        match of.iter().find(|x| x.0 == id).map(|x| &x.1) {
            Some(Value::String(e)) => Err(e.clone()),
            Some(rows) => Ok(json!({ "month": p["args"]["month"], "rows": rows })),
            None => Err(format!("plugin {id} is not running")),
        }
    }));
}

fn due(id: &str, name: &str, amount: i64) -> Value {
    let date = id.split_once(':').unwrap().1;
    json!({ "id": id, "name": name, "date": date, "amount": amount, "currency": "KRW" })
}

fn thing(id: i64, date: &str, name: &str) -> Value {
    json!({ "id": format!("{id}:2026-{date}"), "name": name, "date": format!("2026-{date}") })
}

fn offers(app: &App) -> Value {
    call(app, "offers.read", json!({ "month": "2026-12" }))
}

fn names(o: &Value) -> Vec<&str> {
    o["rows"].as_array().unwrap().iter().map(|r| r["name"].as_str().unwrap()).collect()
}

fn offer_of(o: &Value, name: &str) -> Value {
    o["rows"].as_array().unwrap().iter().find(|r| r["name"] == name).unwrap_or_else(|| panic!("{name} in {o}")).clone()
}

/// Saves an offer the way the panel does.
fn put_in(app: &App, o: &Value, amount: i64) -> Value {
    let item = json!({ "type": o["type"], "date": o["date"], "amount": amount, "category": o["category"], "method": o["method"], "memo": o["memo"], "from": o["from"] });
    call(app, "entries.add", json!({ "items": [item] }))
}

fn everything(app: &App) {
    others(app, &[
        (SUBS, json!([due("1:2026-12-10", "무비나무", 17_000), due("2:2026-12-30", "소리숲", 8_900)])),
        (QUOTES, json!([{ "id": "4-99", "name": "가나상사", "date": "2026-12-15", "amount": 500_000, "currency": "KRW" }])),
        (GROCERY, json!([thing(1, "12-27", "우유"), thing(2, "12-27", "계란"), thing(3, "12-27", "우유")])),
    ]);
}

#[test]
fn offers_what_other_plugins_know_and_saves_nothing_by_itself() {
    let app = book();
    let before = state(&app, "2026-12");
    everything(&app);
    let o = offers(&app);
    assert_eq!(names(&o), ["우유, 계란", "가나상사", "무비나무"], "a payment that is still to come is no entry yet");
    let paid = offer_of(&o, "가나상사");
    assert_eq!((&paid["type"], &paid["category"], &paid["amount"], &paid["method"]), (&json!("income"), &json!("side"), &json!(500_000), &json!("bank")));
    let bought = offer_of(&o, "우유, 계란");
    assert_eq!((&bought["type"], &bought["category"], &bought["amount"], &bought["from"]["rows"].as_array().unwrap().len()), (&json!("expense"), &json!("grocery"), &Value::Null, &3));
    assert_eq!(o["planned"], json!({ "count": 2, "amount": 25_900, "unsure": 0, "unsure_amount": 0, "written": 0, "left": 100_000 - 65_000 - 25_900 }));
    let after = state(&app, "2026-12");
    assert_eq!((&after["entries"], &after["month"], &after["offers"]), (&before["entries"], &before["month"], &o));
}

#[test]
fn an_offer_put_in_comes_back_only_when_its_entry_is_gone() {
    let app = book();
    everything(&app);
    let o = offers(&app);
    for (name, amount) in [("가나상사", 500_000), ("우유, 계란", 7_000), ("무비나무", 17_000)] {
        let one = offer_of(&o, name);
        let saved = put_in(&app, &one, amount);
        assert!(!names(&offers(&app)).contains(&name), "{name} once");
        assert_eq!(app.call("entries.add", &json!({ "items": [{ "type": "expense", "date": TODAY, "amount": 1, "category": "food", "from": one["from"] }] })).unwrap_err().1, "error.offer_taken");
        call(&app, "entries.undo", json!({ "batch": saved["batch"] }));
        assert!(names(&offers(&app)).contains(&name), "{name} after the undo");
        let id = put_in(&app, &one, amount)["ids"][0].clone();
        let gone = call(&app, "entries.delete", json!({ "ids": [id] }));
        assert!(names(&offers(&app)).contains(&name), "{name} after deleting");
        call(&app, "entries.restore", json!({ "removed": gone["removed"] }));
        assert!(!names(&offers(&app)).contains(&name), "{name} after putting the entry back");
    }
    let o = offers(&app);
    assert_eq!((&o["planned"]["count"], &o["planned"]["amount"], &o["planned"]["written"]), (&json!(1), &json!(8_900), &json!(1)));
    others(&app, &[(GROCERY, json!([thing(1, "12-27", "우유"), thing(9, "12-27", "두부")]))]);
    assert_eq!(names(&offers(&app)), ["두부"], "only what was bought after that");
}

#[test]
fn an_offer_can_be_put_aside_and_brought_back() {
    let app = book();
    everything(&app);
    let one = offer_of(&offers(&app), "무비나무");
    let mark = |mark: &str| call(&app, "offers.mark", json!({ "offers": [one["from"]], "mark": mark }));
    mark("done");
    let o = offers(&app);
    assert!(!names(&o).contains(&"무비나무"));
    assert_eq!(o["planned"]["amount"], 8_900);
    mark("open");
    assert!(names(&offers(&app)).contains(&"무비나무"));
    assert!(app.call("offers.mark", &json!({ "offers": [{ "plugin": "calendar", "rows": ["1"] }], "mark": "done" })).is_err());
    assert!(app.call("offers.mark", &json!({ "offers": [one["from"]], "mark": "gone" })).is_err());
}

#[test]
fn a_payment_already_written_is_not_counted_twice() {
    let app = App::test("ko", TODAY);
    call(&app, "budgets.save", json!({ "items": { "total": "100000" } }));
    call(&app, "entries.add", json!({ "items": [item("12-11", "expense", 17_000, "culture", "card", "무비나무"), item("12-20", "expense", 8_900, "other", "card", "SORISUP"), item("12-02", "expense", 9_000, "culture", "card", "웹툰")] }));
    others(&app, &[(SUBS, json!([
        due("1:2026-12-10", "무비나무", 17_000),
        due("2:2026-12-21", "소리숲", 8_900),
        due("3:2026-12-30", "웹툰 정기권", 12_000),
        due("4:2026-12-29", "구름서랍", 2_900),
    ]))]);
    let o = offers(&app);
    assert_eq!(o["planned"], json!({ "count": 1, "amount": 2_900, "unsure": 2, "unsure_amount": 20_900, "written": 1, "left": 100_000 - 34_900 - 2_900 }));
    assert_eq!(names(&o), ["웹툰 정기권", "소리숲"], "what is unsure is asked, also before its day");
    assert_eq!(offer_of(&o, "소리숲")["twin"]["memo"], "SORISUP");
    let mark = |name: &str, mark: &str| call(&app, "offers.mark", json!({ "offers": [offer_of(&o, name)["from"]], "mark": mark }));
    mark("소리숲", "done");
    mark("웹툰 정기권", "apart");
    let o = offers(&app);
    assert_eq!((names(&o).len(), &o["planned"]["count"], &o["planned"]["amount"], &o["planned"]["unsure"]), (0, &json!(2), &json!(14_900), &json!(0)));
    call(&app, "entries.add", json!({ "items": [item("12-28", "expense", 2_900, "other", "card", "구름서랍")] }));
    assert_eq!(offers(&app)["planned"]["amount"], 12_000, "written by hand");
}

#[test]
fn one_entry_stands_for_one_payment() {
    let app = App::test("ko", TODAY);
    call(&app, "entries.add", json!({ "items": [item("12-07", "expense", 5_000, "other", "", "주간 과일")] }));
    let weekly = json!([due("1:2026-12-07", "주간 과일", 5_000), due("1:2026-12-14", "주간 과일", 5_000), due("1:2026-12-21", "주간 과일", 5_000)]);
    others(&app, &[(SUBS, weekly)]);
    let o = offers(&app);
    assert_eq!((&o["planned"]["written"], &o["planned"]["count"], &o["planned"]["unsure"]), (&json!(1), &json!(2), &json!(0)));
    let id = put_in(&app, &o["rows"][1], 5_000)["ids"][0].clone();
    others(&app, &[(SUBS, json!([due("1:2026-12-07", "주간 과일", 5_000), due("1:2026-12-15", "주간 과일", 5_000), due("1:2026-12-22", "주간 과일", 5_000)]))]);
    let o = offers(&app);
    assert_eq!((&o["planned"]["written"], &o["planned"]["count"]), (&json!(2), &json!(1)), "entry {id} still stands for the payment whose day was changed");
}

#[test]
fn asks_about_income_and_shopping_that_may_be_written() {
    let app = App::test("ko", TODAY);
    call(&app, "entries.add", json!({ "items": [item("12-16", "income", 500_000, "side", "bank", "입금"), item("12-27", "expense", 23_500, "grocery", "card", "별마트"), item("12-14", "expense", 500_000, "home", "", "수리")] }));
    everything(&app);
    let o = offers(&app);
    assert_eq!((&offer_of(&o, "가나상사")["twin"]["memo"], &offer_of(&o, "우유, 계란")["twin"]["memo"]), (&json!("입금"), &json!("별마트")));
    call(&app, "offers.mark", json!({ "offers": [offer_of(&o, "우유, 계란")["from"]], "mark": "apart" }));
    assert_eq!(offer_of(&offers(&app), "우유, 계란")["twin"], Value::Null);
}

#[test]
fn the_rest_stays_when_a_plugin_is_missing_or_late() {
    let subs = || (SUBS, json!([due("1:2026-12-10", "무비나무", 17_000)]));
    let quotes = || (QUOTES, json!([{ "id": "4-99", "name": "가나상사", "date": "2026-12-15", "amount": 500_000, "currency": "KRW" }]));
    for gone in ["plugin quotes_invoices is not running", "forbidden: quotes_invoices does not provide share.received", "forbidden: quotes_invoices 0.2.0 is not in range \"^0.1\"", "method not found: share.received"] {
        let app = book();
        others(&app, &[subs(), quotes()]);
        assert_eq!(names(&offers(&app)), ["가나상사", "무비나무"]);
        others(&app, &[subs(), (QUOTES, json!(gone))]);
        let o = offers(&app);
        assert_eq!((names(&o), &o["late"]), (vec!["무비나무"], &json!({})), "{gone}");
        others(&app, &[subs(), (QUOTES, json!("host.plugins.call timed out"))]);
        assert_eq!(names(&offers(&app)), ["무비나무"], "nothing is kept after {gone}");
    }
    let app = book();
    others(&app, &[subs(), quotes()]);
    offers(&app);
    call(&app, "clock.set", json!({ "date": "2026-12-29" }));
    for late in [json!("host.plugins.call timed out"), json!({ "not": "rows" })] {
        others(&app, &[subs(), (QUOTES, late)]);
        let o = offers(&app);
        assert_eq!((names(&o), &o["late"]), (vec!["가나상사", "무비나무"], &json!({ "quotes_invoices": TODAY })));
    }
    others(&app, &[subs(), quotes()]);
    assert_eq!(offers(&app)["late"], json!({}));
    *lock(&app.host.stand_in) = None;
    assert_eq!(names(&offers(&app)).len(), 2, "outside the app the last answer stays");
}

#[test]
fn leaves_out_other_currencies_and_rows_that_do_not_fit() {
    let app = book();
    let mut dollars = due("1:2026-12-10", "Cloud", 1_700);
    dollars["currency"] = json!("USD");
    let bad = json!([dollars, due("2:2026-11-10", "지난달", 1_000), due("3:2026-12-10", "영원", 0), { "name": "이름만" }, 7, due("5:2026-12-10", "무비나무", 17_000)]);
    others(&app, &[(SUBS, bad), (QUOTES, json!([{ "id": "1-1", "name": "내일", "date": "2026-12-30", "amount": 5, "currency": "KRW" }]))]);
    let o = offers(&app);
    assert_eq!((names(&o), &o["planned"]["amount"], &o["other"]), (vec!["무비나무"], &json!(17_000), &json!({ "subscriptions": 1 })));
}

#[test]
fn cuts_a_long_shopping_list_between_names() {
    let app = book();
    let many: Vec<Value> = (1..=20).map(|n| thing(n, "12-20", &format!("아주 긴 물건 이름 {n}"))).collect();
    others(&app, &[(GROCERY, json!(many))]);
    let memo = offers(&app)["rows"][0]["memo"].as_str().unwrap().to_string();
    assert!(memo.chars().count() <= 60 && memo.ends_with("이름 4 +16"), "{memo}");
}

#[test]
fn past_and_coming_months_are_worked_out_on_their_own() {
    let app = book();
    others(&app, &[(SUBS, json!([due("1:2026-11-10", "무비나무", 17_000)]))]);
    let o = call(&app, "offers.read", json!({ "month": "2026-11" }));
    assert_eq!((names(&o), &o["planned"]), (vec!["무비나무"], &Value::Null));
    others(&app, &[(SUBS, json!([due("1:2027-01-10", "무비나무", 17_000)]))]);
    let o = call(&app, "offers.read", json!({ "month": "2027-01" }));
    assert_eq!((names(&o).len(), &o["planned"]["left"]), (0, &json!(83_000)));
}

#[test]
fn an_assistant_does_what_the_screen_does_with_offers() {
    let app = book();
    call(&app, "entries.add", json!({ "items": [item("12-27", "expense", 23_500, "grocery", "card", "별마트")] }));
    everything(&app);
    let read = || tools::call(&app, "household_budget_offers", &json!({}), None, false).unwrap()["result"].clone();
    let r = read();
    let id = |name: &str| r["offers"].as_array().unwrap().iter().find(|o| o["name"] == name).unwrap()["id"].clone();
    assert_eq!((&r["planned_subscriptions"]["amount"], id("우유, 계란")), (&json!(25_900), json!("grocery_list|2026-12-27")));
    let paid = edit(&app, json!({ "action": "take_offer", "offer": id("가나상사") })).unwrap();
    assert_eq!((&paid["entry"]["kind"], &paid["entry"]["amount"], &paid["entry"]["category"], &paid["entry"]["memo"]), (&json!("income"), &json!(500_000), &json!("side"), &json!("가나상사")));
    let shop = json!({ "action": "take_offer", "offer": id("우유, 계란") });
    assert!(edit(&app, shop.clone()).unwrap_err().contains("may be the same"));
    let mut apart = shop.clone();
    apart["allow_duplicate"] = json!(true);
    assert!(edit(&app, apart.clone()).unwrap_err().contains("no amount"));
    apart["amount"] = json!(7_000);
    assert_eq!(edit(&app, apart.clone()).unwrap()["entry"]["memo"], "우유, 계란");
    assert!(edit(&app, apart).unwrap_err().contains("no offer"));
    edit(&app, json!({ "action": "mark_offers", "offers": [id("무비나무")], "mark": "done" })).unwrap();
    let r = read();
    assert_eq!((&r["offers"], &r["put_aside"][0]["name"]), (&json!([]), &json!("무비나무")));
    edit(&app, json!({ "action": "mark_offers", "offers": [r["put_aside"][0]["id"]], "mark": "open" })).unwrap();
    assert_eq!(read()["offers"][0]["name"], "무비나무");
}

#[test]
fn a_file_of_the_first_version_keeps_its_entries() {
    let dir = std::env::temp_dir().join(format!("household-budget-old-{}", crate::ledger::batch()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("old.sqlite");
    let old = rusqlite::Connection::open(&file).unwrap();
    old.execute_batch(include_str!("../migrations/0001_init.sql")).unwrap();
    old.execute_batch(
        "INSERT INTO entries (kind, date, amount, category, memo, batch, created_at, updated_at) VALUES ('expense', '2026-12-10', 17000, 'culture', '무비나무', 'b', 1, 1);
         INSERT INTO budgets (target, amount) VALUES ('total', 100000); PRAGMA user_version = 1;",
    )
    .unwrap();
    drop(old);
    for _ in 0..2 {
        let c = crate::db::open(&file).unwrap();
        let count = |sql: &str| crate::db::count(&c, sql, []).unwrap();
        assert_eq!((count("PRAGMA user_version"), count("SELECT sum(amount) FROM entries"), count("SELECT amount FROM budgets"), count("SELECT count(*) FROM offers")), (2, 17_000, 100_000, 0));
    }
}
