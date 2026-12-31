use crate::app;
use crate::forecast::{Curve, Need, curve, lead_time};
use crate::parts;
use crate::tests_works::{Bench, morning};
use crate::common::{DAY, plus, start_of};
use plugin_kit::serde_json::{Value, json};

fn need(stock: i64, low: Option<i64>, lead: i64, plan: &[(i64, i64)], coming: &[(i64, i64)], used: i64, span: i64) -> Need {
    let hundred = |l: &[(i64, i64)]| l.iter().map(|(k, q)| (*k, q * 100)).collect();
    Need { stock: stock * 100, low: low.map(|l| l * 100), lead, plan: hundred(plan), coming: hundred(coming), used: used * 100, span }
}

fn stock(c: &Curve, day: usize) -> f64 {
    c.rows[day].stock as f64 / c.span as f64 / 100.0
}

#[test]
fn follows_planned_works_and_orders() {
    let c = curve(&need(10, Some(6), 7, &[(3, 3), (8, 4), (15, 5)], &[(20, 10)], 0, 0), 90);
    assert_eq!((c.out, c.below, stock(&c, 15), stock(&c, 30), c.rows[0].risk), (Some(15), Some(8), -2.0, 8.0, "medium"));
}

#[test]
fn counts_usual_use_but_not_twice() {
    let c = curve(&need(10, Some(6), 7, &[], &[], 18, 90), 90);
    assert_eq!((c.below, c.out, stock(&c, 30), c.rows[0].risk), (Some(21), Some(50), 4.0, "low"));
    let c = curve(&need(10, Some(6), 7, &[(3, 3)], &[], 18, 90), 90);
    assert_eq!((c.below, c.out), (Some(21), Some(50)));
    assert_eq!(curve(&need(10, Some(6), 45, &[], &[], 18, 90), 90).rows[0].risk, "high");
}

#[test]
fn names_the_risk_at_the_edges() {
    let risk = |n: Need| curve(&n, 90).rows[0].risk;
    assert_eq!(risk(need(4, Some(2), 7, &[(10, 4)], &[], 0, 0)), "high");
    assert_eq!(risk(need(4, None, 7, &[(7, 4)], &[], 0, 0)), "top");
    assert_eq!(risk(need(4, None, 7, &[(14, 4)], &[], 0, 0)), "high");
    assert_eq!(risk(need(4, None, 7, &[(15, 4)], &[], 0, 0)), "low");
    assert_eq!(risk(need(9, Some(6), 7, &[(14, 4)], &[], 0, 0)), "medium");
    assert_eq!(risk(need(9, Some(6), 7, &[(15, 4)], &[], 0, 0)), "low");
    assert_eq!(risk(need(-2, Some(2), 7, &[], &[], 0, 0)), "top");
    assert_eq!(risk(need(0, None, 7, &[], &[], 0, 0)), "none");
    assert_eq!(risk(need(10, Some(6), 7, &[], &[], 0, 0)), "none");
    let c = curve(&need(0, None, 7, &[], &[], 0, 0), 90);
    assert_eq!(c.out, Some(0));
}

#[test]
fn looks_only_ahead_for_the_risk_of_a_day() {
    let c = curve(&need(3, Some(2), 7, &[(1, 3)], &[(5, 20)], 0, 0), 30);
    assert_eq!((c.rows[1].risk, c.rows[4].risk, c.rows[5].risk), ("top", "top", "none"));
}

#[test]
fn takes_the_lead_time_from_the_best_source() {
    assert_eq!(lead_time(None, &[5, 6, 6], false), (6, "average"));
    assert_eq!(lead_time(None, &[0], true), (0, "average"));
    assert_eq!(lead_time(Some(0), &[5], false), (0, "own"));
    assert_eq!(lead_time(None, &[], false), (7, "default"));
    assert_eq!(lead_time(None, &[], true), (45, "default"));
    let mut past = vec![4; 20];
    past.push(400);
    assert_eq!(lead_time(None, &past, false).0, 4);
}

fn ahead(b: &Bench, part: i64, days: i64) -> Value {
    app::read(&b.x(), "forecast", &json!({ "id": part, "days": days })).unwrap()
}

#[test]
fn gathers_works_and_orders_of_a_part() {
    let b = Bench::new();
    let part = b.id("part.save", json!({ "name": "Belt", "stock": 10, "low": 6 }));
    let today = b.x().today();
    let on = |k: i64| start_of(plus(today, k));
    b.id("work.save", json!({ "title": "one", "start": on(3), "due": on(30), "parts": [{ "part": part, "qty": 3 }] }));
    b.id("work.save", json!({ "title": "two", "due": on(8), "parts": [{ "part": part, "qty": 4 }] }));
    b.id("work.save", json!({ "title": "three", "due": on(15), "parts": [{ "part": part, "qty": 5 }] }));
    let order = |due: i64, qty: i64| {
        let id = b.id("order.save", json!({ "due": plus(today, due).to_string(), "items": [{ "part": part, "qty": qty, "price": 1 }] }));
        b.put("order.approve", json!({ "id": id }));
    };
    order(20, 10);
    order(-1, 50);
    b.id("order.save", json!({ "items": [{ "part": part, "qty": 99, "price": 1 }] }));
    let f = ahead(&b, part, 90);
    assert_eq!((&f["out"], &f["below"], &f["order_low"], &f["order_out"]), (&json!("2027-01-14"), &json!("2027-01-07"), &json!("2026-12-31"), &json!("2027-01-07")));
    assert_eq!((&f["risk"], &f["lead"], &f["lead_from"], &f["late_orders"]), (&json!("medium"), &json!(7), &json!("default"), &json!(1)));
    let days = f["days"].as_array().unwrap();
    assert_eq!((days.len(), &days[30]["stock"], &days[8]["last"], &days[3]["works"][0]["title"], &days[20]["order"]), (91, &json!(8.0), &json!(true), &json!("one"), &json!(10)));
    assert_eq!(ahead(&b, part, 5)["out"], Value::Null);
    assert!(app::read(&b.x(), "forecast", &json!({ "id": 999, "days": 90 })).is_err());
}

#[test]
fn puts_work_without_a_day_or_in_the_past_on_today() {
    let b = Bench::new();
    let part = b.id("part.save", json!({ "name": "Belt", "stock": 3 }));
    b.id("work.save", json!({ "title": "none", "parts": [{ "part": part, "qty": 1 }] }));
    b.id("work.save", json!({ "title": "past", "due": b.now.get() - 5 * DAY, "parts": [{ "part": part, "qty": 2 }] }));
    let f = ahead(&b, part, 30);
    assert_eq!((&f["out"], &f["days"][0]["work"], &f["order_out"]), (&json!("2026-12-30"), &json!(3), &json!("2026-12-30")));
    assert_eq!((&f["below"], &f["order_low"]), (&Value::Null, &Value::Null));
}

#[test]
fn needs_thirty_days_to_know_what_is_usual() {
    let used = |age: i64| {
        let b = Bench::new();
        b.now.set(morning() - age * DAY);
        let part = b.id("part.save", json!({ "name": "Belt", "stock": 28, "low": 6 }));
        b.now.set(morning() - 5 * DAY);
        let work = b.id("work.save", json!({ "title": "w", "parts": [{ "part": part, "qty": 18 }] }));
        b.put("work.complete", json!({ "id": work }));
        b.now.set(morning());
        ahead(&b, part, 90)["days"][10]["stock"].as_f64().unwrap()
    };
    assert_eq!((used(29), used(30), used(200)), (10.0, 4.0, 8.0));
}

#[test]
fn suggests_what_is_short_or_soon_out() {
    let b = Bench::new();
    let make = |name: &str, stock: i64, low: i64| b.id("part.save", json!({ "name": name, "stock": stock, "low": low, "high": 10 }));
    let (low, _, zero) = (make("a", 1, 2), make("b", 5, 2), make("c", 0, 0));
    let out = app::read(&b.x(), "suggest", &json!({})).unwrap();
    let rows = out["rows"].as_array().unwrap();
    assert_eq!(rows.iter().map(|r| (r["part"].as_i64().unwrap(), r["qty"].as_i64())).collect::<Vec<_>>(), [(low, Some(9)), (zero, Some(10))]);
    assert_eq!((&rows[0]["risk"], &rows[0]["order_by"]), (&json!("medium"), &json!("2026-12-30")));
}

#[test]
fn stays_quick_with_many_parts() {
    let b = Bench::new();
    b.c.execute_batch(
        "WITH RECURSIVE n (i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 5000)
         INSERT INTO parts (name, location_id, stock, low, created, updated) SELECT 'p' || i, 1, 500, 200, 0, 0 FROM n;
         INSERT INTO works (number, title, status, due, created, updated) SELECT 10000 + id, name, 'open', 1800000000000, 0, 0 FROM parts;
         INSERT INTO work_parts (work_id, part_id, qty) SELECT w.id, p.id, 100 FROM works w JOIN parts p ON p.name = w.title;
         INSERT INTO orders (number, status, approved, done, created, updated) SELECT 'X' || id, CASE WHEN id % 2 THEN 'done' ELSE 'partial' END, 1, 2, 0, 0 FROM parts;
         INSERT INTO order_items (order_id, seq, part_id, qty) SELECT o.id, 0, p.id, 500 FROM orders o JOIN parts p ON o.number = 'X' || p.id;
         INSERT INTO receipts (order_id, at) SELECT id, 3 FROM orders;
         INSERT INTO receipt_items (receipt_id, item_id, qty, price) SELECT r.id, i.id, 100, 1 FROM receipts r JOIN order_items i ON i.order_id = r.order_id;",
    )
    .unwrap();
    let before = std::time::Instant::now();
    assert_eq!(parts::rows(&b.x()).unwrap().len(), 5000);
    // A debug build is many times slower than the one people run.
    assert!(before.elapsed().as_secs() < 5, "{:?}", before.elapsed());
}
