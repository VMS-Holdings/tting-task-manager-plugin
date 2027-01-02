use super::*;
use crate::tools;

type Answer = Result<Value, String>;

/// Own records of 11-20 and 12-29: 1,000,000 became 1,500,000.
fn two_records() -> Arc<App> {
    let app = App::test("ko", "2026-11-20");
    call(&app, "item.save", json!({ "item": cash("통장", "1,000,000") }));
    call(&app, "clock.set", json!({ "date": TODAY }));
    call(&app, "item.save", json!({ "id": id(&app, "통장"), "item": cash("통장", "1,500,000") }));
    app
}

fn sums(income: i64, expense: i64, entries: i64, cur: &str) -> Answer {
    Ok(json!({ "summary": "", "result": { "from": "2026-11-21", "to": TODAY, "currency": cur, "income": income, "expense": expense, "entries": entries } }))
}

fn late() -> Answer {
    Err("host.plugins.call timed out".into())
}

/// The other plugin answers with this, and the model with `said`.
fn others(app: &App, budget: Answer, said: Value) -> Arc<std::sync::Mutex<Vec<Value>>> {
    let asked = Arc::new(std::sync::Mutex::new(vec![]));
    let log = asked.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |p| {
        lock(&log).push(p.clone());
        if p["method"] == "household_budget_period_total" { budget.clone() } else { Ok(json!({ "value": said })) }
    }));
    asked
}

fn read_budget(app: &App, answer: Answer) -> Value {
    others(app, answer, Value::Null);
    call(app, "budget.read", json!({}))["budget"].clone()
}

#[test]
fn shows_the_same_days_and_adds_nothing() {
    let app = two_records();
    let before = state(&app);
    let asked = others(&app, sums(3_200_000, 2_450_000, 9, "KRW"), Value::Null);
    let seen = call(&app, "budget.read", json!({}));
    assert_eq!(seen, json!({ "a": "2026-11-20", "b": TODAY, "budget": { "from": "2026-11-21", "to": TODAY, "income": 3_200_000, "expense": 2_450_000, "left": 750_000, "read_on": null } }));
    assert_eq!(*lock(&asked), [json!({ "id": "household_budget", "method": "household_budget_period_total", "args": { "from": "2026-11-21", "to": TODAY } })]);
    let after = state(&app);
    for k in ["sum", "mix", "items", "records", "changes"] {
        assert_eq!(after[k], before[k], "{k}");
    }
    let r = tools::call(&app, "net_worth_changes", &json!({}), None, false).unwrap()["result"].clone();
    assert_eq!(r["household_budget"], json!({ "from": "2026-11-21", "to": TODAY, "income": 3_200_000, "expense": 2_450_000, "left": 750_000, "read_on": null }));
    assert_eq!((&r["difference"], r["parts"].as_array().unwrap().len()), (&json!(500_000), 1));
}

#[test]
fn shows_nothing_without_entries_or_in_another_currency() {
    let app = two_records();
    for nothing in [sums(0, 0, 0, "KRW"), sums(3_200, 2_450, 9, "USD"), Ok(json!({ "value": 1 })), late()] {
        assert_eq!(read_budget(&app, nothing.clone()), Value::Null, "{nothing:?}");
    }
    assert_eq!(read_budget(&app, sums(0, 40_000, 1, "KRW"))["left"], -40_000);
    let one = App::test("ko", TODAY);
    call(&one, "item.save", json!({ "item": cash("통장", "1") }));
    let asked = others(&one, sums(1, 0, 1, "KRW"), Value::Null);
    assert_eq!(call(&one, "budget.read", json!({})), Value::Null);
    let sample = sampled("ko");
    *lock(&sample.host.stand_in) = lock(&one.host.stand_in).clone();
    assert_eq!(call(&sample, "budget.read", json!({})), Value::Null);
    assert!(lock(&asked).is_empty(), "one record or made-up items: nothing is asked");
}

#[test]
fn an_earlier_answer_stands_in_only_while_the_plugin_is_there() {
    let app = two_records();
    let good = || sums(3_200_000, 2_450_000, 9, "KRW");
    read_budget(&app, good());
    call(&app, "clock.set", json!({ "date": "2026-12-30" }));
    let seen = read_budget(&app, late());
    assert_eq!((&seen["left"], &seen["read_on"]), (&json!(750_000), &json!(TODAY)));
    assert_eq!(read_budget(&app, Err("host.plugins.call: not in the app".into())), seen);
    for gone in ["plugin household_budget is not running", "forbidden: household_budget does not provide household_budget_period_total", "forbidden: household_budget 0.2.0 is not in range \"^0.1\"", "method not found: household_budget_period_total"] {
        read_budget(&app, good());
        assert_eq!(read_budget(&app, Err(gone.into())), Value::Null, "{gone}");
        assert_eq!(read_budget(&app, late()), Value::Null, "nothing is kept after {gone}");
    }
}

#[test]
fn a_look_tells_what_is_written_and_no_amounts() {
    let app = two_records();
    let said = json!({ "headline": "모은 돈으로 늘었어요", "cards": [{ "fact_id": "saved", "sentence": "통장 돈이 늘었어요" }, { "fact_id": "budget", "sentence": "x" }], "household_budget": "가계부에는 지출이 더 많다고 적혀 있어요" });
    let asked = others(&app, sums(2_000_000, 2_450_000, 9, "KRW"), said.clone());
    call(&app, "look", json!({}));
    let look = state(&app)["look"].clone();
    let cards: Vec<_> = look["cards"].as_array().unwrap().iter().map(|c| (c["fact"].as_str().unwrap(), c["sum"].as_i64().unwrap(), c["sentence"].as_str().unwrap())).collect();
    assert_eq!(cards, [("saved", 500_000, "통장 돈이 늘었어요"), ("budget", -450_000, "가계부에는 지출이 더 많다고 적혀 있어요")]);
    let sent = lock(&asked)[1].clone();
    let input: Value = serde_json::from_str(sent["input"].as_str().unwrap()).unwrap();
    assert_eq!((&input["household_budget"], input["facts"].as_array().unwrap().len()), (&json!("more_out"), 1));
    assert!(!sent["input"].as_str().unwrap().contains("450"));

    let told = |app: &App| tools::call(app, "net_worth_changes", &json!({}), None, false).unwrap()["result"]["on_screen"].clone();
    assert_eq!(told(&app), json!({ "headline": "모은 돈으로 늘었어요", "sentences": ["통장 돈이 늘었어요", "가계부에는 지출이 더 많다고 적혀 있어요"], "outdated": false }));

    read_budget(&app, sums(2_000_000, 2_500_000, 10, "KRW"));
    assert_eq!((&state(&app)["look"]["changed"], &told(&app)["outdated"]), (&json!(true), &json!(true)));

    let mut numbered = said;
    numbered["household_budget"] = json!("45만원을 더 썼어요");
    others(&app, sums(2_000_000, 2_450_000, 9, "KRW"), numbered);
    call(&app, "look", json!({}));
    assert_eq!(state(&app)["look"]["cards"][1]["sentence"], "가계부에는 같은 기간에 지출이 수입보다 많다고 적혀 있어요.");
}

#[test]
fn a_look_without_the_plugin_is_as_before() {
    let app = two_records();
    let asked = others(&app, Err("plugin household_budget is not running".into()), json!({ "headline": "늘었어요", "cards": [{ "fact_id": "saved", "sentence": "통장 돈이 늘었어요" }] }));
    call(&app, "look", json!({}));
    assert_eq!(state(&app)["look"]["cards"].as_array().unwrap().len(), 1);
    let sent = lock(&asked)[1].to_string();
    assert!(!sent.contains("household"), "{sent}");
}
