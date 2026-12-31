use crate::app;
use crate::common::{DAY, HOUR};
use crate::tests_works::Bench;
use plugin_kit::db;
use plugin_kit::serde_json::{Value, json};

fn loaded() -> Bench {
    let b = Bench::new();
    b.put("sample.load", json!({}));
    b
}

fn list<'a>(state: &'a Value, key: &str) -> &'a Vec<Value> {
    state[key].as_array().unwrap()
}

fn row(state: &Value, key: &str, name: &str) -> Value {
    list(state, key).iter().find(|r| r["name"] == name || r["title"] == name).unwrap_or_else(|| panic!("{name}")).clone()
}

fn left(b: &Bench) -> Value {
    app::read(&b.x(), "sample.count", &json!({})).unwrap()
}

#[test]
fn shows_a_factory_in_the_middle_of_its_work() {
    let b = loaded();
    let s = b.state();
    let sizes = ["assets", "requests", "works", "parts", "orders", "meters", "alerts"].map(|k| list(&s, k).len());
    assert_eq!(sizes, [8, 6, 24, 10, 3, 3, 2]);
    let count = |key: &str, field: &str, is: &str| list(&s, key).iter().filter(|r| r[field] == is).count();
    assert_eq!((count("requests", "status", "pending"), count("orders", "status", "waiting"), count("orders", "status", "partial"), count("orders", "status", "done")), (3, 1, 1, 1));
    assert_eq!((count("alerts", "status", "review"), count("alerts", "status", "solved"), count("meters", "state", "calm")), (1, 1, 2));
    assert_eq!(list(&s, "assets").iter().filter(|a| a["parent"].is_i64()).count(), 2);
    let sum = |sql: &str| db::count(&b.c, sql, []).unwrap();
    assert!((28..=36).contains(&sum("SELECT COUNT(*) FROM asset_status")), "{}", sum("SELECT COUNT(*) FROM asset_status"));
    assert_eq!((sum("SELECT COUNT(*) FROM causes"), sum("SELECT COUNT(*) FROM rules"), sum("SELECT COUNT(*) FROM names WHERE list = 'vendors'")), (2, 1, 3));
    assert_eq!(sum("SELECT COUNT(*) FROM parts p WHERE stock <> (SELECT SUM(delta) FROM stock_log WHERE part_id = p.id) OR stock < 0"), 0);
    assert_eq!(sum("SELECT COUNT(*) FROM works w WHERE updated > 1 + (SELECT MAX(at) FROM story WHERE kind = 'work' AND of_id = w.id)"), 0);
    let all = s.to_string();
    assert!(!all.contains("sample.") && !all.contains("record."), "a text is missing");
    let first = list(&s, "works").iter().map(|w| w["created"].as_i64().unwrap()).min().unwrap();
    assert!(b.now.get() - first > 170 * DAY);
}

#[test]
fn has_work_for_me_and_two_requests_alike() {
    let b = loaded();
    let s = b.state();
    let me = s["prefs"]["me"].clone();
    let open = |w: &&Value| ["open", "hold", "doing"].contains(&w["status"].as_str().unwrap());
    assert!(list(&s, "works").iter().filter(open).filter(|w| w["assignees"].as_array().unwrap().contains(&me)).count() >= 3);
    assert_eq!((&row(&s, "requests", "컨베이어 2호 벨트에서 소리")["similar"], &s["counts"]["late"]), (&json!(1), &json!(1)));
}

#[test]
fn finds_the_warm_compressor_by_itself() {
    let b = loaded();
    let s = b.state();
    let alert = list(&s, "alerts").iter().find(|a| a["status"] == "review").unwrap();
    assert_eq!((&alert["kinds"], &alert["high"], &alert["asset"]), (&json!(["shift"]), &json!(true), &row(&s, "assets", "공기압축기")["id"]));
    let a = b.get("alert", alert["id"].as_i64().unwrap());
    assert_eq!((&a["finds"][0]["m"], &a["gone"]), (&json!(62.0), &json!(false)));
    let hours = b.get("meter", row(&s, "meters", "공기압축기 사용 시간")["id"].as_i64().unwrap());
    assert_eq!(hours["rules"][0]["log"].as_array().unwrap().iter().filter(|l| l["outcome"] == "made").count(), 2);
}

#[test]
fn plays_the_first_minute() {
    let b = loaded();
    let s = b.state();
    let belt = row(&s, "parts", "평벨트 600mm");
    assert!(["high", "top"].contains(&belt["risk"].as_str().unwrap()), "{belt}");
    let request = row(&s, "requests", "컨베이어 2호 벨트에서 소리");
    let work = b.put("request.approve", json!({ "id": request["id"], "work": {} }))["work"].clone();
    b.put("work.part", json!({ "work": work, "part": belt["id"], "qty": 1 }));
    b.put("work.complete", json!({ "id": work, "up": true }));
    let after = b.state();
    assert_eq!(row(&after, "parts", "평벨트 600mm")["stock"].as_f64().unwrap(), belt["stock"].as_f64().unwrap() - 1.0);
    assert_eq!((&row(&after, "assets", "컨베이어 2호")["state"], &row(&after, "requests", "컨베이어 2호 벨트에서 소리")["status"]), (&json!("up"), &json!("done")));

    let n = left(&b);
    assert_eq!(n["delete"].as_i64().unwrap() + n["keep"].as_i64().unwrap(), after["sample"].as_i64().unwrap());
    b.put("sample.clear", json!({}));
    let s = b.state();
    assert_eq!((list(&s, "works").len(), &s["sample"], &s["prefs"]["me"]), (1, &json!(0), &Value::Null));
    assert_eq!((list(&s, "assets").len(), list(&s, "parts").len(), list(&s, "requests").len()), (1, 1, 0));
    assert_eq!((&s["assets"][0]["name"], &s["parts"][0]["assets"]), (&json!("컨베이어 2호"), &json!([s["assets"][0]["id"]])));
    let kept = ["names", "assets", "requests", "works", "causes", "parts", "orders", "meters", "alerts", "rules"];
    let there: i64 = kept.iter().map(|t| db::count(&b.c, &format!("SELECT COUNT(*) FROM {t}"), []).unwrap()).sum();
    let first = Bench::new();
    let own: i64 = kept.iter().map(|t| db::count(&first.c, &format!("SELECT COUNT(*) FROM {t}"), []).unwrap()).sum();
    assert_eq!(there, own + 1 + n["keep"].as_i64().unwrap());
}

#[test]
fn leaves_nothing_behind() {
    let b = loaded();
    let mine = b.id("asset.save", json!({ "name": "Mine" }));
    b.put("sample.clear", json!({}));
    for table in ["requests", "works", "work_parts", "work_times", "work_costs", "causes", "parts", "stock_log", "orders", "order_items", "receipts", "receipt_items", "meters", "readings", "rules", "rule_log", "alerts", "alert_finds"] {
        assert_eq!(db::count(&b.c, &format!("SELECT COUNT(*) FROM {table}"), []).unwrap(), 0, "{table}");
    }
    assert_eq!(db::count(&b.c, "SELECT COUNT(*) FROM story WHERE kind <> 'asset' OR of_id <> ?1", [mine]).unwrap(), 0);
    b.put("sample.load", json!({}));
    assert_eq!(b.try_do("sample.load", json!({})), Err("error.sample_there".into()));
}

#[test]
fn keeps_my_own_name_and_things() {
    let b = Bench::new();
    let me = b.name("people", "나");
    b.put("prefs.save", json!({ "me": me }));
    b.put("sample.load", json!({}));
    b.now.set(b.now.get() + HOUR);
    let s = b.state();
    let alert = list(&s, "alerts").iter().find(|a| a["status"] == "review").unwrap()["id"].clone();
    let work = b.id("work.save", json!({ "title": "mine", "alert": alert }));
    b.put("sample.clear", json!({}));
    let s = b.state();
    assert_eq!((&s["prefs"]["me"], list(&s, "alerts").len(), list(&s, "meters").len(), list(&s, "assets").len()), (&json!(me), 1, 1, 1));
    assert_eq!((&b.get("work", work)["alert"], &b.get("alert", alert.as_i64().unwrap())["status"]), (&alert, &json!("open")));
}

#[test]
fn works_at_any_hour() {
    for hour in [0, 3, 14, 15] {
        let b = Bench::new();
        b.now.set(b.now.get() - 9 * HOUR + hour * HOUR + HOUR / 3);
        b.put("sample.load", json!({}));
        let s = b.state();
        assert_eq!((list(&s, "works").len(), list(&s, "alerts").len()), (24, 2), "at {hour}");
        assert!(["high", "top"].contains(&row(&s, "parts", "평벨트 600mm")["risk"].as_str().unwrap()));
    }
}
