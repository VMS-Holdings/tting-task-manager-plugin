use crate::app::This;
use crate::books::{READS, clock};
use crate::num;
use plugin_kit::App;
use plugin_kit::serde_json::{Value, json};
use std::sync::Arc;

/// An empty plugin on this day.
fn open_on(day: &str) -> Arc<App> {
    clock::STOPPED.set(clock::day(day));
    App::test(This, env!("CARGO_MANIFEST_DIR"), "ko")
}

fn open() -> Arc<App> {
    open_on("2026-12-31")
}

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args)
        .unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

/// The key of the error, and its values when it has some.
fn fails(app: &App, method: &str, args: Value) -> String {
    match app.call(method, &args) {
        Ok(v) => panic!("{method} worked: {v}"),
        Err(e) => e.1,
    }
}

fn id(v: &Value) -> i64 {
    v["id"].as_i64().unwrap_or_else(|| panic!("no id in {v}"))
}

fn ship(app: &App, name: &str) -> i64 {
    id(&call(
        app,
        "ships.save",
        json!({ "fields": { "name": name } }),
    ))
}

fn supplier(app: &App, name: &str, currency: &str) -> i64 {
    id(&call(
        app,
        "suppliers.save",
        json!({ "fields": { "name": name, "currency": currency } }),
    ))
}

fn part(app: &App, fields: Value) -> i64 {
    id(&call(app, "part.save", json!({ "fields": fields })))
}

fn line(name: &str, qty: i64) -> Value {
    json!({ "name": name, "unit": "EA", "qty": qty })
}

fn draft(app: &App, ship: i64, lines: Value) -> Value {
    call(
        app,
        "requests.save",
        json!({ "fields": { "ship_id": ship, "title": "정비" }, "lines": lines }),
    )
}

fn approved(app: &App, ship: i64, lines: Value) -> i64 {
    let r = id(&draft(app, ship, lines));
    call(app, "requests.submit", json!({ "id": r }));
    assert_eq!(
        call(app, "requests.approve", json!({ "ids": [r], "by": "가" }))["done"],
        json!([r])
    );
    r
}

fn order(app: &App, ship: i64, supplier: i64, lines: Value) -> Value {
    call(
        app,
        "orders.save",
        json!({ "fields": { "ship_id": ship, "supplier_id": supplier }, "lines": lines }),
    )
}

/// Sent and confirmed.
fn ordered(app: &App, ship: i64, supplier: i64, lines: Value) -> i64 {
    let o = id(&order(app, ship, supplier, lines));
    call(app, "orders.send", json!({ "id": o }));
    call(app, "orders.answer", json!({ "id": o, "kind": "accept" }));
    o
}

fn came(app: &App, order: i64, qty: Value) -> Value {
    let l = call(app, "orders.get", json!({ "id": order }))["lines"][0]["id"].clone();
    call(
        app,
        "deliveries.save",
        json!({ "order_id": order, "fields": {}, "lines": [{ "order_line_id": l, "received": qty }] }),
    )
}

fn stock_of(app: &App, part: i64) -> Value {
    call(app, "part.get", json!({ "id": part }))["stock"][0]["qty"].clone()
}

// ---------- numbers ----------

fn price(s: &str) -> i64 {
    num::parse(s, num::PRICE).unwrap()
}

fn qty(s: &str) -> i64 {
    num::parse(s, num::QTY).unwrap()
}

fn pct(s: &str) -> i64 {
    num::parse(s, num::PCT).unwrap()
}

#[test]
fn a_line_is_quantity_times_price_after_its_discount() {
    let of = |q, p, off: Option<&str>, by: Option<&str>, cur| {
        num::line(qty(q), price(p), off.map(price), by.map(pct), cur).unwrap()
    };
    assert_eq!(of("50", "12000", None, None, "KRW"), 600_000);
    assert_eq!(of("3", "33.335", None, None, "USD"), 10_001);
    assert_eq!(of("4", "0", None, None, "KRW"), 0);
    assert_eq!(of("2", "100", None, Some("5"), "USD"), 19_000);
    assert_eq!(of("2", "100", None, Some("100"), "USD"), 0);
    assert_eq!(of("2", "100", Some("100"), None, "USD"), 0);
    assert_eq!(
        of("4", "102000", None, None, "KRW") + of("1", "65000", None, None, "KRW"),
        473_000
    );
    assert_eq!(
        num::line(num::QTY_TOP, num::PRICE_TOP, None, None, "USD"),
        None
    );
}

#[test]
fn halves_go_away_from_zero() {
    assert_eq!(
        [
            num::div(5, 10),
            num::div(-5, 10),
            num::div(4, 10),
            num::div(-14, 10)
        ],
        [1, -1, 0, -1]
    );
    assert_eq!(num::share(1_242_000, pct("3")), 37_260);
    assert_eq!(num::share(0, pct("3")), 0);
}

#[test]
fn money_changes_its_currency() {
    assert_eq!(
        num::exchange(12_800, "USD", 1400 * num::ONE, "KRW"),
        Some(179_200)
    );
    assert_eq!(
        num::exchange(142_700, "USD", 1400 * num::ONE, "KRW"),
        Some(1_997_800)
    );
    assert_eq!(
        num::exchange(1_000, "KRW", num::ONE / 1000, "USD"),
        Some(100)
    );
}

#[test]
fn a_price_carries_its_share_of_the_charges() {
    let of = |p, off: Option<&str>, sums, rate| {
        num::compared(price(p), None, off.map(pct), sums, rate * num::ONE).unwrap()
    };
    let a = of("185000", None, Some((1_912_000, 1_852_000)), 1);
    assert_eq!(
        num::text(num::div(a, num::ten(num::FINE - 2)), 2),
        "190993.52"
    );
    assert_eq!(num::shown(a, "KRW"), "190994");
    let krw = |p, sums, rate| num::shown(of(p, None, sums, rate), "KRW");
    let (a, b, c) = (
        Some((1_912_000, 1_852_000)),
        Some((142_700, 133_700)),
        Some((1_234_740, 1_242_000)),
    );
    assert_eq!([krw("92000", a, 1), krw("28000", a, 1)], ["94981", "28907"]);
    assert_eq!(
        [
            krw("128", b, 1400),
            krw("71.5", b, 1400),
            krw("19.8", b, 1400)
        ],
        ["191263", "106838", "29586"]
    );
    assert_eq!(
        [krw("178000", c, 1), krw("26500", c, 1)],
        ["176960", "26345"]
    );
    assert_eq!(krw("19.8", None, 1400), "27720");
    // Nothing to share by: the price stays as it is.
    assert_eq!(krw("100", Some((500, 0)), 1), "100");
}

#[test]
fn a_cost_is_spread_without_losing_a_unit() {
    assert_eq!(num::spread(70, &[600, 400]), [42, 28]);
    assert_eq!(num::spread(100, &[333, 333, 334]), [33, 33, 34]);
    assert_eq!(num::spread(-50, &[600, 400]), [-30, -20]);
    assert_eq!(num::spread(1, &[1, 1, 1]), [1, 0, 0]);
    assert_eq!(num::spread(70, &[0, 0]), [0, 0]);
}

#[test]
fn numbers_are_read_and_written_exactly() {
    assert_eq!(num::parse("0.1", 3), Some(100));
    assert_eq!(num::parse("1.2345", 3), None);
    assert_eq!(
        [
            num::parse("", 3),
            num::parse("1e3", 3),
            num::parse("abc", 3)
        ],
        [None, None, None]
    );
    assert_eq!(
        [
            num::text(198_000, 4),
            num::text(-50, 2),
            num::text(1_780_000_000, 4)
        ],
        ["19.8", "-0.5", "178000"]
    );
    assert_eq!(num::stars(4 + 5 + 2, 3).as_deref(), Some("3.7"));
    assert_eq!(num::stars(0, 0), None);
}

// ---------- days ----------

#[test]
fn days_are_counted_by_the_calendar() {
    let day = |s| clock::day(s).unwrap();
    let plus = |s, n| clock::plus(day(s), n).to_string();
    assert_eq!(plus("2026-12-28", 7), "2027-01-04");
    assert_eq!(plus("2026-12-28", 0), "2026-12-28");
    assert_eq!(plus("2028-02-27", 3), "2028-03-01");
    assert_eq!(plus("2027-01-31", 30), "2027-03-02");
    assert_eq!(clock::late(Some("2026-12-28"), day("2026-12-31")), 3);
    assert_eq!(
        [
            clock::late(Some("2026-12-31"), day("2026-12-31")),
            clock::late(None, day("2026-12-31"))
        ],
        [0, 0]
    );
    assert_eq!(
        clock::year_before(day("2026-12-31")).to_string(),
        "2025-12-31"
    );
    assert_eq!(
        clock::year_before(day("2028-02-29")).to_string(),
        "2027-02-28"
    );
    assert_eq!(
        [
            clock::day("2026-02-30"),
            clock::day("26-1-1"),
            clock::day("")
        ],
        [None, None, None]
    );
}

#[test]
fn a_planned_day_meets_the_stay_in_port() {
    let fit = |due, eta, etd| clock::fit(due, eta, etd);
    let (eta, etd) = (Some("2027-01-05"), Some("2027-01-07"));
    assert_eq!(fit(Some("2027-01-07"), eta, etd), Some("fits"));
    assert_eq!(fit(Some("2027-01-05"), eta, etd), Some("fits"));
    assert_eq!(fit(Some("2027-01-08"), eta, etd), Some("after_departure"));
    assert_eq!(fit(Some("2027-01-04"), eta, etd), Some("needs_storage"));
    assert_eq!(
        [
            fit(Some("2027-01-08"), eta, None),
            fit(Some("2027-01-04"), None, etd)
        ],
        [None, None]
    );
    assert_eq!(
        [fit(None, eta, etd), fit(Some("2027-01-04"), None, None)],
        [None, None]
    );
}

// ---------- stock ----------

#[test]
fn stock_changes_only_by_moves() {
    let app = open();
    let (s, p) = (
        ship(&app, "하나호"),
        part(
            &app,
            json!({ "name": "밸브", "unit": "EA", "min": 5, "max": 10 }),
        ),
    );
    call(
        &app,
        "stock.count",
        json!({ "part_id": p, "ship_id": s, "qty": 2, "seen": 0 }),
    );
    let low =
        |app: &App| call(app, "stock.list", json!({ "ship": s, "low": true }))["total"].clone();
    assert_eq!(low(&app), 1);
    let short = fails(
        &app,
        "stock.use",
        json!({ "part_id": p, "ship_id": s, "qty": 3 }),
    );
    assert_eq!(short, r#"error.stock_short|{"qty":"2 EA"}"#);
    assert_eq!(
        call(
            &app,
            "stock.count",
            json!({ "part_id": p, "ship_id": s, "qty": 5, "seen": 1 })
        ),
        json!({ "moved": { "qty": 2 } })
    );
    call(
        &app,
        "stock.count",
        json!({ "part_id": p, "ship_id": s, "qty": 5, "seen": 2 }),
    );
    assert_eq!(low(&app), 0, "as many as the least is enough");
    call(
        &app,
        "stock.count",
        json!({ "part_id": p, "ship_id": s, "qty": 5, "seen": 5 }),
    );
    call(
        &app,
        "stock.use",
        json!({ "part_id": p, "ship_id": s, "qty": 0.5, "used_for": "보기" }),
    );
    let rows = call(&app, "stock.history", json!({ "part_id": p }))["rows"].clone();
    let seen: Vec<_> = rows
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["kind"].as_str().unwrap(), r["delta"].as_f64().unwrap()))
        .collect();
    assert_eq!(
        seen,
        [
            ("use", -0.5),
            ("count", 0.0),
            ("count", 3.0),
            ("first", 2.0)
        ]
    );
    assert_eq!(stock_of(&app, p), 4.5);
    assert_eq!(
        fails(&app, "part.delete", json!({ "id": p })),
        "error.part_used"
    );
}

#[test]
fn a_ship_has_its_own_limits() {
    let app = open();
    let (s, p) = (
        ship(&app, "하나호"),
        part(&app, json!({ "name": "밸브", "unit": "EA", "min": 6 })),
    );
    let set = |min: Value| {
        call(
            &app,
            "stock.set",
            json!({ "part_id": p, "ship_id": s, "min": min }),
        )["stock"][0]
            .clone()
    };
    assert_eq!(set(json!(3))["use_min"], 3);
    assert_eq!(
        (
            set(Value::Null)["use_min"].clone(),
            set(json!(0))["use_min"].clone()
        ),
        (json!(6), json!(0))
    );
    assert_eq!(set(json!(0))["low"], false);
    assert_eq!(
        fails(
            &app,
            "stock.set",
            json!({ "part_id": p, "ship_id": s, "min": 5, "max": 4 })
        ),
        "bad.min_over_max"
    );
    let unit = call(
        &app,
        "part.save",
        json!({ "id": p, "ver": 1, "fields": { "unit": "SET" } }),
    );
    assert_eq!(unit["stock"][0]["unit_check"], true);
    assert_eq!(
        call(
            &app,
            "stock.count",
            json!({ "part_id": p, "ship_id": s, "qty": 1 })
        )["stock"][0]["unit_check"],
        false
    );
}

#[test]
fn parts_alike_hidden_and_from_elsewhere() {
    let app = open();
    let one =
        json!({ "name": "밸브", "number": "V-1", "maker": "가", "unit": "EA", "from_item": "77" });
    let p = part(&app, one.clone());
    assert_eq!(
        call(&app, "part.save", json!({ "fields": one }))["same"]["id"],
        p
    );
    part_same_ok(&app, &one);
    call(
        &app,
        "part.save",
        json!({ "id": p, "ver": 1, "fields": { "hidden": true } }),
    );
    let n = |args: Value| call(&app, "stock.list", args)["total"].clone();
    assert_eq!(
        [
            n(json!({})),
            n(json!({ "hidden": true })),
            n(json!({ "hidden": true, "text": "V-1" }))
        ],
        [1, 1, 1]
    );
    let kept = app
        .db()
        .unwrap()
        .query_row(
            "SELECT from_plugin || from_id FROM parts WHERE id = ?1",
            [p],
            |r| r.get::<_, String>(0),
        )
        .unwrap();
    assert_eq!(kept, "inventory77");
}

fn part_same_ok(app: &App, fields: &Value) {
    assert!(
        call(
            app,
            "part.save",
            json!({ "fields": fields, "same_ok": true })
        )["id"]
            .is_i64()
    );
}

#[test]
fn what_to_fill_leaves_out_what_is_on_its_way() {
    let app = open();
    let (s, by) = (ship(&app, "하나호"), supplier(&app, "공급", "KRW"));
    let p = part(
        &app,
        json!({ "name": "밸브", "unit": "EA", "min": 5, "max": 10 }),
    );
    call(
        &app,
        "stock.count",
        json!({ "part_id": p, "ship_id": s, "qty": 2 }),
    );
    let need = || call(&app, "stock.needs", json!({ "ship": s }))["rows"][0].clone();
    assert_eq!(need()["fill"], 8);
    let o = ordered(
        &app,
        s,
        by,
        json!([{ "part_id": p, "qty": 3, "price": "10" }]),
    );
    assert_eq!(
        (need()["coming"].clone(), need()["fill"].clone()),
        (json!(3), json!(5))
    );
    // 10 asked for, 4 of them ordered: 6 are still only asked for.
    let r = approved(&app, s, json!([{ "part_id": p, "qty": 10 }]));
    assert_eq!(
        (
            need()["asked"].clone(),
            need()["fill"].clone(),
            need()["on"].clone()
        ),
        (json!(10), json!(0), json!(false))
    );
    let of = call(&app, "requests.get", json!({ "id": r }))["lines"][0]["id"].clone();
    let lines = json!([{ "part_id": p, "qty": 4, "price": "10", "request_line_id": of }]);
    let part_of = call(
        &app,
        "orders.save",
        json!({ "fields": { "request_id": r, "supplier_id": by }, "lines": lines }),
    );
    call(&app, "orders.send", json!({ "id": part_of["id"] }));
    assert_eq!(
        (need()["coming"].clone(), need()["asked"].clone()),
        (json!(7), json!(6))
    );
    let rest = call(
        &app,
        "orders.save",
        json!({ "fields": { "request_id": r } }),
    );
    assert_eq!(rest["lines"][0]["qty"], 6);
    assert_eq!(
        fails(
            &app,
            "orders.save",
            json!({ "fields": { "request_id": r } })
        ),
        "error.all_ordered"
    );
    call(
        &app,
        "cases.close",
        json!({ "id": part_of["case"]["id"], "sure": true }),
    );
    assert_eq!(
        (need()["coming"].clone(), need()["asked"].clone()),
        (json!(3), json!(0))
    );
    call(&app, "orders.cancel", json!({ "id": o }));
    ordered(
        &app,
        s,
        by,
        json!([{ "part_id": p, "qty": 3, "unit": "BX", "price": "10" }]),
    );
    assert_eq!(
        (need()["coming"].clone(), need()["coming_unknown"].clone()),
        (json!(0), json!(1))
    );
}

#[test]
fn without_a_most_it_is_filled_to_the_least() {
    let app = open();
    let s = ship(&app, "하나호");
    let p = part(&app, json!({ "name": "밸브", "unit": "EA", "min": 5 }));
    call(
        &app,
        "stock.count",
        json!({ "part_id": p, "ship_id": s, "qty": 2 }),
    );
    assert_eq!(
        call(&app, "stock.needs", json!({ "ship": s }))["rows"][0]["fill"],
        3
    );
    let made = call(
        &app,
        "requests.fill",
        json!({ "ship_id": s, "rows": [{ "part_id": p, "qty": 3 }] }),
    );
    assert_eq!(
        (made["lines"][0]["qty"].clone(), made["state"].clone()),
        (json!(3), json!("draft"))
    );
}

// ---------- requests and numbers ----------

#[test]
fn a_request_goes_its_way() {
    let app = open();
    let s = ship(&app, "하나호");
    let empty = id(&draft(&app, s, json!([])));
    assert_eq!(
        fails(&app, "requests.submit", json!({ "id": empty })),
        "error.no_lines"
    );
    let r = id(&draft(&app, s, json!([line("너트", 2)])));
    assert!(
        fails(
            &app,
            "quotes.save",
            json!({ "fields": { "request_id": r } })
        )
        .starts_with("error.not_approved")
    );
    call(&app, "requests.submit", json!({ "id": r }));
    assert_eq!(
        call(&app, "requests.submit", json!({ "id": r }))["state"],
        "waiting"
    );
    assert_eq!(
        call(
            &app,
            "requests.save",
            json!({ "id": r, "ver": 2, "fields": { "title": "x" } })
        ),
        json!({ "locked": { "state": "waiting" } })
    );
    assert_eq!(
        fails(&app, "requests.delete", json!({ "id": r })),
        "error.not_draft"
    );
    assert_eq!(
        fails(&app, "requests.return", json!({ "id": r })),
        "bad.reason"
    );
    assert_eq!(
        call(
            &app,
            "requests.return",
            json!({ "id": r, "reason": "수량" })
        )["returned_reason"],
        "수량"
    );
    assert_eq!(
        call(
            &app,
            "requests.save",
            json!({ "id": r, "fields": { "title": "다시" } })
        )["state"],
        "draft"
    );
    call(&app, "requests.submit", json!({ "id": r }));
    assert_eq!(
        call(&app, "requests.withdraw", json!({ "id": r }))["state"],
        "draft"
    );
    call(&app, "requests.submit", json!({ "id": r }));
    assert_eq!(
        fails(&app, "requests.approve", json!({ "ids": [r] })),
        "error.approver"
    );
    let many = call(
        &app,
        "requests.approve",
        json!({ "ids": [r, empty], "by": "가" }),
    );
    assert_eq!(
        (many["done"].clone(), many["failed"][0]["number"].clone()),
        (json!([r]), json!("RQ-26-001"))
    );
    assert!(
        many["failed"][0]["why"]
            .as_str()
            .unwrap()
            .starts_with("error.state|")
    );
    call(&app, "requests.unapprove", json!({ "id": r }));
    call(&app, "requests.approve", json!({ "ids": [r], "by": "가" }));
    call(
        &app,
        "quotes.save",
        json!({ "fields": { "request_id": r } }),
    );
    assert_eq!(
        fails(&app, "requests.unapprove", json!({ "id": r })),
        "error.led_on"
    );
}

#[test]
fn numbers_follow_the_case_and_never_come_twice() {
    let app = open();
    let s = ship(&app, "하나호");
    let r = approved(&app, s, json!([line("너트", 100)]));
    let of = || {
        call(
            &app,
            "quotes.save",
            json!({ "fields": { "request_id": r } }),
        )
    };
    let first = of();
    assert_eq!(first["number"], "RF-26-001");
    assert_eq!(of()["number"], "RF-26-001-B");
    let third = of();
    assert_eq!(third["number"], "RF-26-001-C");
    call(&app, "quotes.delete", json!({ "id": third["id"] }));
    assert_eq!(of()["number"], "RF-26-001-D");
    for _ in 5..=26 {
        of();
    }
    assert_eq!(of()["number"], "RF-26-001-AA");
    let gone = draft(&app, s, json!([]));
    assert_eq!(gone["number"], "RQ-26-002");
    call(&app, "requests.delete", json!({ "id": gone["id"] }));
    let next = draft(&app, s, json!([]));
    assert_eq!(next["number"], "RQ-26-003");
    let taken = fails(
        &app,
        "requests.save",
        json!({ "id": next["id"], "fields": { "number": "RQ-26-001" } }),
    );
    assert_eq!(taken, r#"error.number_taken|{"number":"RQ-26-001"}"#);
    app.db()
        .unwrap()
        .execute(
            "UPDATE settings SET value = '998' WHERE key = 'seq_2026'",
            [],
        )
        .unwrap();
    assert_eq!(draft(&app, s, json!([]))["number"], "RQ-26-999");
    assert_eq!(draft(&app, s, json!([]))["number"], "RQ-26-1000");
    clock::STOPPED.set(clock::day("2027-01-01"));
    assert_eq!(draft(&app, s, json!([]))["number"], "RQ-27-001");
}

#[test]
fn two_saves_at_once_are_told_apart() {
    let app = open();
    let s = ship(&app, "하나호");
    let r = draft(&app, s, json!([line("너트", 2)]));
    let save = |ver: i64, title: &str| {
        call(
            &app,
            "requests.save",
            json!({ "id": r["id"], "ver": ver, "fields": { "title": title } }),
        )
    };
    assert_eq!(save(1, "먼저")["ver"], 2);
    let stop = save(1, "나중")["conflict"].clone();
    assert_eq!(stop["ver"], 2);
    assert_eq!(
        stop["rows"],
        json!([{ "field": "title", "label": "field.title", "now": "먼저", "mine": "나중" }])
    );
    assert_eq!(save(2, "나중")["title"], "나중");
    call(&app, "requests.delete", json!({ "id": r["id"] }));
    assert_eq!(save(3, "x"), json!({ "gone": true }));
    let o = order(
        &app,
        s,
        supplier(&app, "공급", "KRW"),
        json!([{ "name": "너트", "unit": "EA", "qty": 1, "price": "10" }]),
    );
    call(&app, "orders.send", json!({ "id": o["id"] }));
    let late = call(
        &app,
        "orders.save",
        json!({ "id": o["id"], "ver": 1, "fields": { "memo": "x" } }),
    );
    assert_eq!(late, json!({ "locked": { "state": "sent" } }));
}

#[test]
fn a_deletion_can_be_taken_back_for_ten_minutes() {
    let app = open();
    let s = ship(&app, "하나호");
    let r = draft(&app, s, json!([line("너트", 2), line("볼트", 3)]));
    let token = call(&app, "requests.delete", json!({ "id": r["id"] }))["undo"].clone();
    assert_eq!(call(&app, "requests.list", json!({}))["total"], 0);
    assert_eq!(
        call(&app, "undo", json!({ "token": token }))["place"],
        format!("requests/{}", r["id"])
    );
    assert_eq!(
        call(&app, "requests.get", json!({ "id": r["id"] }))["lines"],
        r["lines"]
    );
    assert_eq!(
        fails(&app, "undo", json!({ "token": token })),
        "error.undo_over"
    );
    let token = call(&app, "requests.delete", json!({ "id": r["id"] }))["undo"].clone();
    app.db()
        .unwrap()
        .execute("UPDATE removed SET at = at - 600001", [])
        .unwrap();
    assert_eq!(
        fails(&app, "undo", json!({ "token": token })),
        "error.undo_over"
    );
    let place = id(&call(
        &app,
        "places.save",
        json!({ "ship_id": s, "name": "창고" }),
    ));
    let p = part(&app, json!({ "name": "밸브", "unit": "EA" }));
    call(
        &app,
        "stock.set",
        json!({ "part_id": p, "ship_id": s, "place_id": place }),
    );
    assert_eq!(
        call(&app, "places.delete", json!({ "id": place })),
        json!({ "used": 1 })
    );
    let token = call(&app, "places.delete", json!({ "id": place, "sure": true }))["undo"].clone();
    call(&app, "undo", json!({ "token": token }));
    assert_eq!(
        call(&app, "part.get", json!({ "id": p }))["stock"][0]["place_id"],
        place
    );
}

#[test]
fn what_is_too_long_or_wrong_is_told_and_not_kept() {
    let app = open();
    let s = ship(&app, "하나호");
    assert_eq!(
        fails(&app, "ships.save", json!({ "fields": { "name": " " } })),
        "bad.name"
    );
    assert_eq!(
        fails(
            &app,
            "ships.save",
            json!({ "fields": { "name": "하나호" } })
        ),
        "error.ship_same"
    );
    assert!(
        fails(
            &app,
            "ships.save",
            json!({ "fields": { "name": "가".repeat(41) } })
        )
        .starts_with("bad.long|")
    );
    assert_eq!(
        fails(
            &app,
            "ships.save",
            json!({ "fields": { "name": "둘", "imo": "123" } })
        ),
        "bad.imo"
    );
    let bad = |l: Value| {
        fails(
            &app,
            "requests.save",
            json!({ "fields": { "ship_id": s }, "lines": [l] }),
        )
    };
    assert_eq!(
        bad(line("너트", 0)),
        r#"bad.line|{"no":1,"why":"수량은 0보다 커야 해요"}"#
    );
    assert!(bad(json!({ "name": "너트", "unit": "EA", "qty": 1.2345 })).contains("소수 3자리"));
    assert!(bad(json!({ "name": "너트", "unit": "12345678901", "qty": 1 })).contains("10자"));
    let many = vec![line("너트", 1); 501];
    assert!(
        fails(
            &app,
            "requests.save",
            json!({ "fields": { "ship_id": s }, "lines": many })
        )
        .starts_with("bad.lines_many")
    );
    let stay = json!({ "ship_id": s, "eta": "2027-01-05", "etd": "2027-01-04" });
    assert_eq!(
        fails(&app, "quotes.save", json!({ "fields": stay })),
        "bad.stay"
    );
    assert!(
        fails(
            &app,
            "quotes.save",
            json!({ "fields": { "ship_id": s, "reply_by": "2027-02-30" } })
        )
        .starts_with("bad.day|")
    );
    let by = supplier(&app, "공급", "KRW");
    assert_eq!(
        fails(&app, "suppliers.rate", json!({ "id": by, "stars": 2 })),
        "bad.stars_reason"
    );
    assert_eq!(call(&app, "requests.list", json!({}))["total"], 0);
}

#[test]
fn a_line_added_later_keeps_the_line_it_comes_from() {
    let app = open();
    let (s, by) = (ship(&app, "하나호"), supplier(&app, "공급", "KRW"));
    let r = approved(&app, s, json!([line("너트", 2), line("볼트", 3)]));
    let other = approved(&app, s, json!([line("와셔", 1)]));
    let lines = |id: i64| call(&app, "requests.get", json!({ "id": id }))["lines"].clone();
    let (nut, bolt, washer) = (
        lines(r)[0]["id"].clone(),
        lines(r)[1]["id"].clone(),
        lines(other)[0]["id"].clone(),
    );
    let from = |name: &str, of: &Value| json!({ "name": name, "unit": "EA", "qty": 1, "request_line_id": of });
    for (method, table, column) in [
        ("quotes.save", "quote_request_lines", "quote_request_id"),
        ("orders.save", "order_lines", "order_id"),
    ] {
        let first = json!({ "fields": { "request_id": r, "supplier_id": by }, "lines": [from("너트", &nut)] });
        let d = call(&app, method, first);
        let kept = json!({ "id": d["lines"][0]["id"], "name": "너트", "unit": "EA", "qty": 2 });
        call(
            &app,
            method,
            json!({ "id": d["id"], "ver": 1, "fields": {}, "lines": [kept, from("볼트", &bolt), from("와셔", &washer)] }),
        );
        let sql = format!(
            "SELECT group_concat(coalesce(request_line_id, '-')) FROM (SELECT * FROM {table} WHERE {column} = ?1 ORDER BY no)"
        );
        let got = app
            .db()
            .unwrap()
            .query_row(&sql, [id(&d)], |r| r.get::<_, String>(0))
            .unwrap();
        assert_eq!(
            got,
            format!("{nut},{bolt},-"),
            "{method}: not a line of another request"
        );
    }
}

#[test]
fn a_list_is_cut_filtered_and_sorted() {
    let app = open();
    let (a, b) = (ship(&app, "가호"), ship(&app, "나호"));
    for i in 0..53 {
        let f = json!({ "ship_id": if i % 2 == 0 { a } else { b }, "title": format!("요청 {i}"), "date": if i < 50 { "2026-12-01" } else { "2026-12-20" } });
        call(
            &app,
            "requests.save",
            json!({ "fields": f, "lines": [line("100%_너트", 1)] }),
        );
    }
    let list = |args: Value| call(&app, "requests.list", args);
    let first = list(json!({}));
    assert_eq!(
        (
            first["rows"].as_array().unwrap().len(),
            first["more"].clone(),
            first["total"].clone()
        ),
        (50, json!(true), json!(53))
    );
    let rest = list(json!({ "offset": 50 }));
    assert_eq!(
        (rest["rows"].as_array().unwrap().len(), rest["more"].clone()),
        (3, json!(false))
    );
    let n = |args: Value| list(args)["total"].clone();
    assert_eq!(
        [
            n(json!({ "ship": a })),
            n(json!({ "from": "2026-12-02" })),
            n(json!({ "to": "2026-12-01" }))
        ],
        [27, 3, 50]
    );
    assert_eq!(
        [
            n(json!({ "text": "0%_" })),
            n(json!({ "text": "0%x" })),
            n(json!({ "text": "요청 52" }))
        ],
        [53, 0, 1]
    );
    assert_eq!(
        list(json!({ "sort": "number", "dir": "asc" }))["rows"][0]["number"],
        "RQ-26-001"
    );
}

// ---------- quotes and their comparison ----------

/// The comparison of the examples: its id and the ids of the suppliers asked.
fn comparison(app: &App) -> (i64, Vec<i64>) {
    call(app, "sample.load", json!({}));
    let rows = call(app, "quotes.list", json!({}))["rows"].clone();
    assert_eq!(rows.as_array().unwrap().len(), 1);
    let doc = call(app, "quotes.get", json!({ "id": rows[0]["id"] }));
    (
        id(&doc),
        doc["asked"].as_array().unwrap().iter().map(id).collect(),
    )
}

fn compare(app: &App, doc: i64, more: Value) -> Value {
    let mut args = more;
    args["id"] = json!(doc);
    call(app, "compare", args)
}

#[test]
fn quotes_are_compared_as_in_the_examples() {
    let app = open();
    let (doc, asked) = comparison(&app);
    let c = compare(&app, doc, json!({ "charges": true, "cheapest": true }));
    let all = |key: &str| -> Vec<Value> {
        c["suppliers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s[key].clone())
            .collect()
    };
    assert_eq!(all("total"), ["1912000", "1427", "1234740"]);
    assert_eq!(all("total_base"), ["1912000", "1997800", "1234740"]);
    assert_eq!(all("rank"), [1, 2, 3]);
    assert_eq!(all("missing"), [0, 0, 1]);
    assert_eq!(all("arrives"), ["2027-01-07", "2027-01-12", "2027-01-05"]);
    let cells: Vec<Vec<Value>> = c["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            l["cells"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x["value"].clone())
                .collect()
        })
        .collect();
    assert_eq!(cells[0], ["190994", "191263", "176960"]);
    assert_eq!(cells[1], [json!("94981"), json!("106838"), Value::Null]);
    assert_eq!(cells[2], ["28907", "29586", "26345"]);
    assert_eq!(c["lines"][1]["cells"][2]["declined"], "no_stock");
    let picks: Vec<i64> = c["picks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["asked_id"].as_i64().unwrap())
        .collect();
    assert_eq!(picks, [asked[2], asked[0], asked[2]]);
    let sum = json!({ "picked": 3, "of": 3, "suppliers": 2, "total_base": "1846740", "one_total": "1912000", "saving": "65260", "freight_note": true });
    assert_eq!(c["sum"], sum);
    assert_eq!(
        c["suppliers"][0]["reasons"][1],
        json!({ "key": "reason.in_time", "vars": { "n": 7 } })
    );
    // Without the charges the filter of B is cheaper than that of A, with them it is not.
    call(
        &app,
        "compare.hide",
        json!({ "asked_id": asked[2], "hidden": true }),
    );
    let filter = |charges: bool| {
        compare(&app, doc, json!({ "charges": charges, "cheapest": true }))["picks"][2]["asked_id"]
            .clone()
    };
    assert_eq!(
        (filter(false), filter(true)),
        (json!(asked[1]), json!(asked[0]))
    );
    assert_eq!(
        compare(&app, doc, json!({}))["suppliers"][2]["rank"],
        Value::Null
    );
}

#[test]
fn a_cheapest_price_has_to_be_fair() {
    let app = open();
    let (s, by) = (
        ship(&app, "하나호"),
        ["가", "나", "다"].map(|n| supplier(&app, n, "KRW")),
    );
    let doc = call(
        &app,
        "quotes.save",
        json!({ "fields": { "ship_id": s, "needed": "2027-01-04" }, "lines": [line("너트", 2)], "suppliers": by }),
    );
    let asked: Vec<i64> = doc["asked"].as_array().unwrap().iter().map(id).collect();
    let l = doc["lines"][0]["id"].clone();
    assert_eq!(
        fails(
            &app,
            "quote.save",
            json!({ "id": asked[0], "fields": {}, "lines": [] })
        ),
        "error.not_sent"
    );
    call(&app, "quotes.send", json!({ "id": doc["id"] }));
    let quote = |i: usize, more: Value, fields: Value| {
        let mut row = json!({ "line_id": l, "price": "10" });
        row.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        let mut f = json!({ "currency": "KRW" });
        f.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        call(
            &app,
            "quote.save",
            json!({ "id": asked[i], "ver": 9, "again": false, "fields": f, "lines": [row] }),
        )
    };
    let best =
        || compare(&app, id(&doc), json!({ "cheapest": true }))["picks"][0]["asked_id"].clone();
    quote(0, json!({ "days": 5 }), json!({}));
    quote(1, json!({ "days": 5 }), json!({}));
    assert_eq!(best(), asked[0], "the left one of equals");
    quote(2, json!({ "days": 4 }), json!({}));
    assert_eq!(best(), asked[2], "the faster one of equals");
    let last = |more: Value, fields: Value| {
        let ver = call(&app, "quote.get", json!({ "id": asked[2] }))["ver"].clone();
        let mut row = json!({ "line_id": l, "price": "1", "days": 4 });
        row.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        call(
            &app,
            "quote.save",
            json!({ "id": asked[2], "ver": ver, "fields": fields, "lines": [row] }),
        );
    };
    last(json!({ "price": "0" }), json!({}));
    assert_eq!(best(), asked[0], "not what is free");
    last(json!({ "unit": "BX" }), json!({}));
    assert_eq!(best(), asked[0], "not in another unit");
    last(
        json!({ "unit": "EA" }),
        json!({ "valid_until": "2026-12-30" }),
    );
    assert_eq!(best(), asked[0], "not out of date");
    last(json!({}), json!({ "valid_until": "2026-12-31" }));
    assert_eq!(best(), asked[2], "good on its last day");
    last(json!({}), json!({ "currency": "USD" }));
    assert_eq!(best(), asked[0], "not without a rate");
    let c = compare(&app, id(&doc), json!({}));
    assert_eq!(
        (
            c["rates"][0]["rate"].clone(),
            c["suppliers"][2]["rank"].clone()
        ),
        (Value::Null, Value::Null)
    );
    assert_eq!(
        fails(
            &app,
            "rates.set",
            json!({ "id": doc["id"], "currency": "USD", "rate": "0" })
        ),
        "bad.rate"
    );
    call(
        &app,
        "rates.set",
        json!({ "id": doc["id"], "currency": "USD", "rate": "2" }),
    );
    assert_eq!(best(), asked[2]);
    let c = compare(&app, id(&doc), json!({}));
    assert_eq!(
        c["suppliers"][0]["reasons"][1],
        json!({ "key": "reason.late", "vars": { "n": 1 } })
    );
    assert_eq!(c["suppliers"][2]["reasons"][1]["key"], "reason.on_the_day");
}

#[test]
fn quotes_are_kept_marked_and_replaced() {
    let app = open();
    let (s, by) = (ship(&app, "하나호"), supplier(&app, "가", "USD"));
    let doc = call(
        &app,
        "quotes.save",
        json!({ "fields": { "ship_id": s }, "lines": [line("너트", 2), line("볼트", 1)], "suppliers": [by, by] }),
    );
    let (d, a) = (id(&doc), id(&doc["asked"][0]));
    assert_eq!(doc["asked"].as_array().unwrap().len(), 1);
    let blank = call(&app, "quote.get", json!({ "id": a }));
    assert_eq!(
        (
            blank["ver"].clone(),
            blank["sum"]["currency"].clone(),
            blank["lines"][0]["qty"].clone()
        ),
        (Value::Null, json!("USD"), json!(2))
    );
    call(&app, "quotes.send", json!({ "id": d }));
    let locked = call(
        &app,
        "quotes.save",
        json!({ "id": d, "ver": 2, "fields": { "title": "x" } }),
    );
    assert_eq!(locked, json!({ "locked": { "state": "sent" } }));
    let more = supplier(&app, "나", "KRW");
    assert_eq!(
        call(
            &app,
            "quotes.save",
            json!({ "id": d, "fields": { "memo": "m" }, "suppliers": [by, more] })
        )["asked"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        fails(
            &app,
            "asked.mark",
            json!({ "id": a, "state": "declined", "reason": "other" })
        ),
        "bad.decline_note"
    );
    assert_eq!(
        call(&app, "asked.mark", json!({ "id": a, "state": "seen" }))["asked"][0]["state"],
        "seen"
    );
    let l = |i: usize| doc["lines"][i]["id"].clone();
    let lines = json!([{ "line_id": l(0), "price": "100", "discount_pct": "5", "qty": 3, "number": "N-9" }, { "line_id": l(1), "declined": "no_stock" }]);
    let extra = json!([{ "name": "와셔", "price": "5", "qty": 1, "unit": "EA" }]);
    let first = json!({ "id": a, "ver": null, "fields": { "currency": "USD", "freight": "1.5" }, "lines": lines, "extra_lines": extra });
    let got = call(&app, "quote.save", first.clone())["asked"][0].clone();
    assert_eq!(
        (
            got["state"].clone(),
            got["missing"].clone(),
            got["sum"]["total"].clone()
        ),
        (json!("quoted"), json!(1), json!("286.5"))
    );
    let q = call(&app, "quote.get", json!({ "id": a }));
    let was = json!([{ "field": "qty", "from": 2, "on": "2026-12-31" }, { "field": "number", "from": "", "on": "2026-12-31" }]);
    assert_eq!(
        (
            q["lines"][0]["was"].clone(),
            q["extra_lines"][0]["name"].clone()
        ),
        (was, json!("와셔"))
    );
    let mut other = first;
    other["fields"]["freight"] = json!("2");
    assert_eq!(
        call(&app, "quote.save", other.clone())["conflict"]["rows"][0]["field"],
        "freight",
        "somebody was faster"
    );
    other["again"] = json!(true);
    other["ver"] = q["ver"].clone();
    assert_eq!(call(&app, "quote.save", other)["asked"][0]["old"], 1);
    assert_eq!(
        call(&app, "quote.get", json!({ "id": a, "old": 1 }))["sum"]["freight"],
        "1.5"
    );
    assert_eq!(
        fails(
            &app,
            "quotes.save",
            json!({ "id": d, "fields": {}, "suppliers": [more] })
        ),
        r#"error.has_quote|{"name":"가"}"#
    );
    let copy = call(&app, "quotes.copy", json!({ "id": d }));
    assert_eq!(
        (copy["number"].clone(), copy["state"].clone()),
        (json!("RF-26-001-B"), json!("draft"))
    );
}

#[test]
fn sums_are_shown_before_anything_is_kept() {
    let app = open();
    let of = |fields: Value, lines: Value| {
        call(
            &app,
            "totals",
            json!({ "fields": fields, "lines": lines, "base": "KRW", "rate": "1400" }),
        )
    };
    let extras = json!([{ "name": "검사", "amount": "20" }]);
    let t = of(
        json!({ "currency": "USD", "discount": "50", "freight": "100", "extras": extras }),
        json!([{ "qty": 10, "price": "100" }]),
    );
    assert_eq!(
        (
            t["sum"]["total"].clone(),
            t["sum"]["total_base"].clone(),
            t["error"].clone()
        ),
        (json!("1070"), json!("1498000"), Value::Null)
    );
    let t = of(
        json!({ "currency": "KRW", "discount": "2000" }),
        json!([{ "qty": 1, "price": "1000" }]),
    );
    assert_eq!(t["error"], "bad.discount_over_total");
    let minus = json!([{ "name": "빼기", "amount": "-1001" }]);
    assert_eq!(
        of(
            json!({ "currency": "KRW", "extras": minus }),
            json!([{ "qty": 1, "price": "1000" }])
        )["error"],
        "bad.total_minus"
    );
    let two = of(
        json!({ "currency": "KRW" }),
        json!([{ "qty": 1, "price": "10", "discount": "1", "discount_pct": "1" }, { "qty": 2, "price": "10" }]),
    );
    assert_eq!(
        (
            two["lines"][0]["error"].clone(),
            two["lines"][1]["amount"].clone()
        ),
        (json!("bad.two_discounts"), json!("20"))
    );
    let over = of(
        json!({ "currency": "KRW" }),
        json!([{ "qty": 1, "price": "10", "discount": "11" }]),
    );
    assert_eq!(over["lines"][0]["error"], "bad.discount_over_price");
}

/// A sent request for two lines, one of each, with the quotes `(head, prices, days)` of as many suppliers.
fn quoted(
    app: &App,
    needed: Value,
    quotes: &[(Value, [Option<&str>; 2], Value)],
) -> (i64, Vec<i64>) {
    let s = ship(app, "하나호");
    let by: Vec<i64> = (0..quotes.len())
        .map(|i| supplier(app, &format!("공급 {i}"), "KRW"))
        .collect();
    let fields = json!({ "ship_id": s, "needed": needed });
    let doc = call(
        app,
        "quotes.save",
        json!({ "fields": fields, "lines": [line("너트", 1), line("볼트", 1)], "suppliers": by }),
    );
    call(app, "quotes.send", json!({ "id": doc["id"] }));
    let asked: Vec<i64> = doc["asked"].as_array().unwrap().iter().map(id).collect();
    for (at, (head, prices, days)) in asked.iter().zip(quotes) {
        let one = |i: usize| match prices[i] {
            Some(p) => json!({ "line_id": doc["lines"][i]["id"], "price": p, "days": days }),
            None => json!({ "line_id": doc["lines"][i]["id"], "declined": "no_stock" }),
        };
        call(
            app,
            "quote.save",
            json!({ "id": at, "fields": head, "lines": [one(0), one(1)] }),
        );
    }
    (id(&doc), asked)
}

#[test]
fn a_part_of_a_quote_carries_its_part_of_the_discount_and_all_of_the_freight() {
    let app = open();
    let krw = |more: Value| {
        let mut f = json!({ "currency": "KRW" });
        f.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        f
    };
    let a = (
        krw(json!({ "discount": "100", "freight": "50" })),
        [Some("600"), Some("400")],
        json!(3),
    );
    let b = (
        krw(json!({ "freight": "500" })),
        [Some("700"), Some("300")],
        json!(3),
    );
    let (doc, asked) = quoted(&app, Value::Null, &[a, b]);
    let lines = compare(&app, doc, json!({}))["lines"].clone();
    let picks = json!([{ "line_id": lines[0]["id"], "asked_id": asked[0] }, { "line_id": lines[1]["id"], "asked_id": asked[1] }]);
    let sum = compare(&app, doc, json!({ "picks": picks }))["sum"].clone();
    // 600 - 60 + 50 and 300 + 500, against 950 from one supplier.
    assert_eq!(
        (
            sum["total_base"].clone(),
            sum["one_total"].clone(),
            sum["saving"].clone()
        ),
        (json!("1390"), json!("950"), json!("-440"))
    );
}

#[test]
fn suppliers_are_ranked_by_lines_then_day_then_total_then_speed() {
    let app = open();
    let head = || json!({ "currency": "KRW" });
    let both = |p: &'static str| [Some(p), Some(p)];
    let quotes = [
        (head(), [Some("1"), None], json!(1)),
        (head(), both("10"), json!(20)),
        (head(), both("20"), Value::Null),
        (head(), both("30"), json!(4)),
        (head(), both("30"), json!(3)),
        (head(), both("30"), json!(3)),
    ];
    let (doc, _) = quoted(&app, json!("2027-01-10"), &quotes);
    let ranks = || -> Vec<Value> {
        compare(&app, doc, json!({}))["suppliers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["rank"].clone())
            .collect()
    };
    assert_eq!(ranks(), [6, 5, 4, 3, 1, 2]);
    app.db()
        .unwrap()
        .execute("UPDATE quote_requests SET needed = NULL", [])
        .unwrap();
    assert_eq!(
        ranks(),
        [6, 1, 2, 5, 3, 4],
        "without a day only the total counts"
    );
    assert_eq!(
        compare(&app, doc, json!({}))["suppliers"][2]["arrives"],
        Value::Null
    );
}

#[test]
fn nobody_quoted_everything_so_there_is_nothing_to_save() {
    let app = open();
    let krw = || json!({ "currency": "KRW" });
    let (doc, asked) = quoted(
        &app,
        Value::Null,
        &[
            (krw(), [Some("5"), None], json!(1)),
            (krw(), [Some("0"), None], json!(1)),
        ],
    );
    let c = compare(&app, doc, json!({ "charges": true, "cheapest": true }));
    assert_eq!(
        (c["sum"]["one_total"].clone(), c["sum"]["saving"].clone()),
        (Value::Null, Value::Null)
    );
    assert_eq!(
        (
            c["picks"].as_array().unwrap().len(),
            c["picks"][0]["asked_id"].clone()
        ),
        (1, json!(asked[0]))
    );
    assert_eq!(c["lines"][0]["cells"][1]["free"], true);
}

#[test]
fn the_edges_of_what_is_low_and_of_what_comes() {
    let app = open();
    let (s, by) = (ship(&app, "하나호"), supplier(&app, "공급", "KRW"));
    let free = part(&app, json!({ "name": "최소 없음", "unit": "EA" }));
    let zero = part(&app, json!({ "name": "최소 영", "unit": "EA", "min": 0 }));
    let p = part(
        &app,
        json!({ "name": "밸브", "unit": "EA", "min": 5, "max": 10 }),
    );
    for part in [free, zero, p] {
        call(
            &app,
            "stock.count",
            json!({ "part_id": part, "ship_id": s, "qty": 0 }),
        );
    }
    assert_eq!(call(&app, "stock.list", json!({}))["low"], 1);
    ordered(
        &app,
        s,
        by,
        json!([{ "part_id": p, "qty": 12, "price": "1" }]),
    );
    let need = call(&app, "stock.needs", json!({ "ship": s }))["rows"][0].clone();
    assert_eq!(
        (need["coming"].clone(), need["fill"].clone()),
        (json!(12), json!(0))
    );
    let lines = json!([{ "name": "가", "unit": "EA", "qty": 5, "price": "102000" }, { "name": "나", "unit": "EA", "qty": 1, "price": "65000" }]);
    let o = ordered(&app, s, by, lines);
    let l = call(&app, "orders.get", json!({ "id": o }))["lines"].clone();
    let came = json!([{ "order_line_id": l[0]["id"], "received": 4 }, { "order_line_id": l[1]["id"], "received": 1 }]);
    assert_eq!(
        call(
            &app,
            "deliveries.count",
            json!({ "order_id": o, "lines": came })
        )["total"],
        "473000"
    );
}

#[test]
fn an_answer_is_late_from_the_third_day_and_a_delivery_after_its_day() {
    let app = open();
    let (s, by) = (ship(&app, "하나호"), supplier(&app, "공급", "KRW"));
    let sent = |on: &str, due: Value| {
        let f = json!({ "ship_id": s, "supplier_id": by, "due": due });
        let o = call(
            &app,
            "orders.save",
            json!({ "fields": f, "lines": [{ "name": "너트", "unit": "EA", "qty": 1, "price": "1" }] }),
        );
        let o = call(&app, "orders.send", json!({ "id": o["id"], "on": on }));
        (
            o["answer_late"].clone(),
            o["late_days"].clone(),
            o["delivery_state"].clone(),
        )
    };
    assert_eq!(
        sent("2026-12-28", json!("2026-12-28")),
        (json!(3), json!(3), json!("waiting"))
    );
    assert_eq!(
        sent("2026-12-29", json!("2026-12-31")),
        (json!(0), json!(0), json!("waiting"))
    );
    assert_eq!(
        sent("2026-12-31", Value::Null),
        (json!(0), json!(0), json!("no_date"))
    );
}

// ---------- orders ----------

#[test]
fn orders_come_from_picked_quotes_once() {
    let app = open();
    let (doc, asked) = comparison(&app);
    let c = compare(&app, doc, json!({ "cheapest": true }));
    let args = json!({ "id": doc, "charges": true, "picks": c["picks"], "stamp": c["stamp"] });
    call(
        &app,
        "prefs.save",
        json!({ "fields": { "limit": "1000000" } }),
    );
    let plan = call(&app, "orders.plan", args.clone());
    let totals: Vec<_> = plan["orders"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| (o["sum"]["total"].clone(), o["needs_approval"].clone()))
        .collect();
    assert_eq!(
        totals,
        [
            (json!("612000"), json!(false)),
            (json!("1234740"), json!(true))
        ]
    );
    let made = call(&app, "orders.from_quotes", args.clone())["orders"].clone();
    assert_eq!(made.as_array().unwrap().len(), 2);
    assert_eq!(
        call(&app, "orders.from_quotes", args.clone())["orders"],
        made,
        "pressed twice"
    );
    let o = call(&app, "orders.get", json!({ "id": made[1] }));
    assert_eq!(
        (
            o["sum"]["total"].clone(),
            o["due"].clone(),
            o["lead_days"].clone()
        ),
        (json!("1234740"), json!("2027-01-05"), json!(5))
    );
    assert_eq!(
        (o["needs_approval"].clone(), o["can"]["send"].clone()),
        (json!(true), json!(false))
    );
    assert_eq!(
        fails(&app, "orders.send", json!({ "id": made[1] })),
        "error.needs_approval"
    );
    call(
        &app,
        "orders.approve",
        json!({ "ids": [made[1]], "by": "가" }),
    );
    let check = call(&app, "orders.send_check", json!({ "id": made[1] }));
    assert_eq!(
        check["others"],
        json!([{ "asked_id": asked[1], "name": "물결마린 상사" }])
    );
    assert_eq!(
        call(&app, "orders.send", json!({ "id": made[1] }))["state"],
        "sent"
    );
    let q = call(&app, "quotes.get", json!({ "id": doc }));
    assert_eq!(
        (
            q["state"].clone(),
            q["asked"][1]["state"].clone(),
            q["asked"][0]["state"].clone()
        ),
        (json!("done"), json!("lost"), json!("quoted"))
    );
    let back = |app: &App| call(app, "quotes.get", json!({ "id": doc }));
    call(
        &app,
        "orders.answer",
        json!({ "id": made[1], "kind": "decline", "reason": "no_stock" }),
    );
    assert_eq!(
        call(&app, "orders.elsewhere", json!({ "id": made[1] })),
        json!({ "quote_request_id": doc })
    );
    let q = back(&app);
    assert_eq!(
        (
            q["state"].clone(),
            q["asked"][1]["state"].clone(),
            q["asked"][2]["hidden"].clone()
        ),
        (json!("sent"), json!("quoted"), json!(true))
    );
}

#[test]
fn a_quote_that_changed_meanwhile_stops_the_orders() {
    let app = open();
    let (doc, asked) = comparison(&app);
    let c = compare(&app, doc, json!({ "cheapest": true }));
    let q = call(&app, "quote.get", json!({ "id": asked[0] }));
    let mut lines = q["lines"].clone();
    lines[1]["price"] = json!("90000");
    lines[1]["was"] = json!([]);
    call(
        &app,
        "quote.save",
        json!({ "id": asked[0], "ver": q["ver"], "fields": {}, "lines": lines }),
    );
    let args = json!({ "id": doc, "picks": c["picks"], "stamp": c["stamp"] });
    assert_eq!(
        call(&app, "orders.from_quotes", args)["changed"],
        json!([c["lines"][1]["id"]])
    );
    let now = compare(&app, doc, json!({}))["stamp"].clone();
    let one = |asked: i64, qty: i64| json!({ "id": doc, "stamp": now, "picks": [{ "line_id": c["lines"][0]["id"], "asked_id": asked, "qty": qty }] });
    call(&app, "orders.from_quotes", one(asked[0], 3));
    assert!(
        fails(&app, "orders.from_quotes", one(asked[1], 2)).starts_with("error.already_ordered|")
    );
    call(&app, "orders.from_quotes", one(asked[1], 1));
}

#[test]
fn the_limit_decides_who_has_to_approve() {
    let app = open();
    let (s, by) = (ship(&app, "하나호"), supplier(&app, "공급", "KRW"));
    let needs = |limit: Value, total: &str| {
        call(&app, "prefs.save", json!({ "fields": { "limit": limit } }));
        order(
            &app,
            s,
            by,
            json!([{ "name": "너트", "unit": "EA", "qty": 1, "price": total }]),
        )["needs_approval"]
            .clone()
    };
    assert_eq!(
        [
            needs(Value::Null, "9999999"),
            needs(json!("0"), "0"),
            needs(json!("1000000"), "1000000")
        ],
        [false, true, false]
    );
    assert_eq!(
        [
            needs(json!("1000000"), "1234740"),
            needs(json!("1000000"), "1000001")
        ],
        [true, true]
    );
    let usd = |rate: Value| {
        let f = json!({ "ship_id": s, "supplier_id": by, "currency": "USD", "rate": rate });
        call(
            &app,
            "orders.save",
            json!({ "fields": f, "lines": [{ "name": "너트", "unit": "EA", "qty": 1, "price": "10" }] }),
        )
    };
    assert_eq!(
        (
            usd(Value::Null)["needs_approval"].clone(),
            usd(json!("1400"))["needs_approval"].clone()
        ),
        (json!(true), json!(false))
    );
    let o = order(
        &app,
        s,
        by,
        json!([{ "name": "너트", "unit": "EA", "qty": 1, "price": "2000000" }]),
    );
    call(
        &app,
        "orders.approve",
        json!({ "ids": [o["id"]], "by": "가" }),
    );
    let memo = call(
        &app,
        "orders.save",
        json!({ "id": o["id"], "fields": { "memo": "그대로" } }),
    );
    assert_eq!(
        (memo["approved_by"].clone(), memo["can"]["send"].clone()),
        (json!("가"), json!(true))
    );
    let more = call(
        &app,
        "orders.save",
        json!({ "id": o["id"], "fields": { "freight": "1" } }),
    );
    assert_eq!(
        (more["approved_by"].clone(), more["needs_approval"].clone()),
        (json!(""), json!(true))
    );
}

#[test]
fn days_of_delivery_fill_the_planned_day() {
    let app = open();
    let (s, by) = (ship(&app, "하나호"), supplier(&app, "공급", "KRW"));
    let o = call(
        &app,
        "orders.save",
        json!({ "fields": { "ship_id": s, "supplier_id": by, "date": "2027-01-31", "lead_days": 30 }, "lines": [line("너트", 1)] }),
    );
    assert_eq!(o["due"], "2027-03-02");
    let save =
        |f: Value| call(&app, "orders.save", json!({ "id": o["id"], "fields": f }))["due"].clone();
    assert_eq!(save(json!({ "lead_days": 1 })), "2027-02-01");
    assert_eq!(save(json!({ "due": "2027-02-10" })), "2027-02-10");
    assert_eq!(save(json!({ "due": null, "lead_days": 2 })), "2027-02-02");
}

#[test]
fn a_record_is_confirmed_at_once() {
    let app = open();
    let (s, by) = (ship(&app, "하나호"), supplier(&app, "공급", "KRW"));
    call(&app, "prefs.save", json!({ "fields": { "limit": "0" } }));
    let f = json!({ "ship_id": s, "supplier_id": by, "date": "2026-11-01", "record_only": true });
    let o = call(
        &app,
        "orders.save",
        json!({ "fields": f, "lines": [{ "name": "너트", "unit": "EA", "qty": 1, "price": "5" }] }),
    );
    assert_eq!(
        (
            o["state"].clone(),
            o["sent_on"].clone(),
            o["needs_approval"].clone()
        ),
        (json!("confirmed"), json!("2026-11-01"), json!(false))
    );
    assert_eq!(
        call(&app, "orders.list", json!({}))["rows"][0]["flags"],
        json!(["record"])
    );
}

#[test]
fn an_answer_is_taken_or_corrected() {
    let app = open();
    let (s, by) = (ship(&app, "하나호"), supplier(&app, "공급", "KRW"));
    let o = order(
        &app,
        s,
        by,
        json!([{ "name": "너트", "unit": "EA", "qty": 10, "price": "100" }]),
    );
    let (n, l) = (id(&o), o["lines"][0]["id"].clone());
    call(&app, "orders.send", json!({ "id": n, "on": "2026-12-27" }));
    assert_eq!(
        call(&app, "orders.send", json!({ "id": n }))["sent_on"],
        "2026-12-27",
        "pressed twice"
    );
    assert_eq!(
        call(&app, "orders.get", json!({ "id": n }))["answer_late"],
        4
    );
    let same = json!({ "id": n, "kind": "change", "lines": [{ "id": l, "qty": 10 }] });
    assert_eq!(fails(&app, "orders.answer", same), "error.nothing_changed");
    let change = json!({ "id": n, "kind": "change", "due": "2027-01-09", "lines": [{ "id": l, "qty": 8, "price": "110" }] });
    let c = call(&app, "orders.answer", change);
    assert_eq!(
        (
            c["state"].clone(),
            c["sum"]["total"].clone(),
            c["due"].clone()
        ),
        (json!("changed"), json!("880"), json!("2027-01-09"))
    );
    assert_eq!(
        c["lines"][0]["was"][1],
        json!({ "field": "price", "from": "100", "on": "2026-12-31" })
    );
    assert_eq!(
        call(&app, "orders.list", json!({}))["rows"][0]["total"],
        "1000",
        "not taken yet"
    );
    let t = call(&app, "orders.take", json!({ "id": n }));
    assert_eq!(
        (
            t["state"].clone(),
            t["lines"][0]["qty"].clone(),
            t["due"].clone()
        ),
        (json!("confirmed"), json!(8), json!("2027-01-09"))
    );
    assert_eq!(
        call(&app, "orders.take", json!({ "id": n }))["ver"],
        t["ver"]
    );
    assert_eq!(
        call(&app, "orders.list", json!({}))["rows"][0]["total"],
        "880"
    );
    let r = call(&app, "orders.revise", json!({ "id": n }));
    assert_eq!(
        (
            r["number"].clone(),
            r["state"].clone(),
            r["replaces"]["id"].clone()
        ),
        (json!("PO-26-001/02"), json!("draft"), json!(n))
    );
    assert_eq!(
        call(&app, "orders.revise", json!({ "id": n }))["id"],
        r["id"],
        "pressed twice"
    );
    let old = call(&app, "orders.get", json!({ "id": n }));
    assert_eq!(
        (old["state"].clone(), old["replaced_by"]["id"].clone()),
        (json!("replaced"), r["id"].clone())
    );
    let undo = call(&app, "orders.delete", json!({ "id": r["id"] }))["undo"].clone();
    assert_eq!(
        call(&app, "orders.get", json!({ "id": n }))["state"],
        "confirmed"
    );
    call(&app, "undo", json!({ "token": undo }));
    assert_eq!(
        call(&app, "orders.get", json!({ "id": n }))["state"],
        "replaced"
    );
    call(&app, "orders.delete", json!({ "id": r["id"] }));
    assert_eq!(
        call(&app, "orders.revise", json!({ "id": n }))["number"],
        "PO-26-001/03",
        "a number never comes twice"
    );
}

#[test]
fn a_corrected_order_holds_what_had_not_come() {
    let app = open();
    let (s, by) = (ship(&app, "하나호"), supplier(&app, "공급", "KRW"));
    let p = part(
        &app,
        json!({ "name": "밸브", "unit": "EA", "min": 20, "max": 30 }),
    );
    let o = ordered(
        &app,
        s,
        by,
        json!([{ "part_id": p, "qty": 10, "price": "100" }]),
    );
    let d = came(&app, o, json!(6));
    assert_eq!(
        fails(&app, "orders.revise", json!({ "id": o })),
        "error.count_first"
    );
    call(&app, "deliveries.confirm", json!({ "id": d["id"] }));
    let coming = || call(&app, "stock.needs", json!({ "ship": s }))["rows"][0]["coming"].clone();
    assert_eq!(coming(), 4);
    let r = call(&app, "orders.revise", json!({ "id": o }));
    assert_eq!(
        (r["lines"][0]["qty"].clone(), coming()),
        (json!(4), json!(0))
    );
    let old = call(&app, "orders.get", json!({ "id": o }));
    assert_eq!(
        (old["state"].clone(), old["lines"][0]["received"].clone()),
        (json!("replaced"), json!(6))
    );
    call(&app, "orders.send", json!({ "id": r["id"] }));
    assert_eq!(coming(), 4);
}

#[test]
fn cancelling_and_finishing() {
    let app = open();
    let (s, by) = (ship(&app, "하나호"), supplier(&app, "공급", "KRW"));
    let lines = json!([{ "name": "너트", "unit": "EA", "qty": 10, "price": "100" }]);
    let a = ordered(&app, s, by, lines.clone());
    assert_eq!(
        fails(&app, "orders.finish", json!({ "id": a })),
        "error.no_delivery"
    );
    let c = call(&app, "orders.cancel", json!({ "id": a, "note": "바꿈" }));
    assert_eq!(
        (c["state"].clone(), c["progress"][0]["kind"].clone()),
        (json!("cancelled"), json!("cancel"))
    );
    assert_eq!(
        call(&app, "orders.cancel", json!({ "id": a }))["progress"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let b = ordered(&app, s, by, lines);
    let d = came(&app, b, json!(6));
    call(&app, "deliveries.confirm", json!({ "id": d["id"] }));
    assert_eq!(
        fails(&app, "orders.cancel", json!({ "id": b })),
        "error.has_delivery"
    );
    assert_eq!(
        call(&app, "orders.get", json!({ "id": b }))["delivery_state"],
        "partly"
    );
    let f = call(&app, "orders.finish", json!({ "id": b }));
    assert_eq!(
        (
            f["delivery_state"].clone(),
            f["lines"][0]["left"].clone(),
            f["can"]["deliver"].clone()
        ),
        (json!("all"), json!(0), json!(false))
    );
}

#[test]
fn progress_moves_the_planned_day() {
    let app = open();
    let (s, by) = (ship(&app, "하나호"), supplier(&app, "공급", "KRW"));
    let o = ordered(
        &app,
        s,
        by,
        json!([{ "name": "너트", "unit": "EA", "qty": 1, "price": "1" }]),
    );
    let add = |more: Value| {
        let mut args = json!({ "order_id": o, "kind": "making_delay" });
        args.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        call(&app, "progress.add", args)
    };
    add(json!({ "due": "2027-01-05" }));
    let v = add(json!({ "due": "2027-01-08", "note": "밀림" }));
    assert_eq!(
        (v["due"].clone(), v["progress"][1]["old_due"].clone()),
        (json!("2027-01-08"), json!("2027-01-05"))
    );
    let e = call(
        &app,
        "progress.edit",
        json!({ "id": v["progress"][1]["id"], "note": "고침" }),
    );
    assert_eq!(e["progress"][1]["note"], "고침");
    let bad = json!({ "order_id": o, "kind": "shipped", "tracking_url": "javascript:x" });
    assert_eq!(fails(&app, "progress.add", bad), "bad.url");
}

#[test]
fn a_day_noted_after_the_answer_stays() {
    let app = open();
    let (s, by) = (ship(&app, "하나호"), supplier(&app, "공급", "KRW"));
    let o = id(&order(
        &app,
        s,
        by,
        json!([{ "name": "너트", "unit": "EA", "qty": 1, "price": "1" }]),
    ));
    call(&app, "orders.send", json!({ "id": o }));
    call(
        &app,
        "orders.answer",
        json!({ "id": o, "kind": "change", "due": "2027-01-10" }),
    );
    let v = call(
        &app,
        "progress.add",
        json!({ "order_id": o, "kind": "making_delay", "due": "2027-02-01" }),
    );
    assert_eq!(
        (&v["due"], &v["progress"][0]["old_due"], &v["answer"]["due"]),
        (
            &json!("2027-02-01"),
            &json!("2027-01-10"),
            &json!("2027-01-10")
        )
    );
    let v = call(&app, "orders.take", json!({ "id": o }));
    assert_eq!(v["due"], "2027-02-01");
}

#[test]
fn what_is_unusual_is_told() {
    let app = open();
    let (s, by) = (ship(&app, "하나호"), supplier(&app, "공급", "KRW"));
    let p = part(&app, json!({ "name": "밸브", "unit": "EA" }));
    let one = |price: &str| json!([{ "part_id": p, "qty": 1, "price": price }]);
    ordered(&app, s, by, one("100"));
    let odd = |price: &str| order(&app, s, by, one(price))["odd"].clone();
    assert_eq!(
        [odd("150"), odd("50"), odd("100")],
        [json!([]), json!([]), json!([])]
    );
    assert_eq!(
        (odd("151")[0]["key"].clone(), odd("49.99")[0]["key"].clone()),
        (json!("odd.price_high"), json!("odd.price_low"))
    );
    let f = json!({ "ship_id": s, "supplier_id": by, "currency": "USD" });
    let usd = call(
        &app,
        "orders.save",
        json!({ "fields": f, "lines": one("999") }),
    )["odd"]
        .clone();
    assert_eq!(
        usd,
        json!([{ "key": "odd.currency", "vars": { "currency": "USD", "usual": "KRW" } }])
    );
}

#[test]
fn prices_of_the_last_year() {
    let app = open();
    let (s, by) = (ship(&app, "하나호"), supplier(&app, "공급", "KRW"));
    let p = part(
        &app,
        json!({ "name": "밸브", "unit": "EA", "number": "V-1", "maker": "가" }),
    );
    let on = |day: &str, line: Value| {
        let f = json!({ "ship_id": s, "supplier_id": by, "date": day, "record_only": true });
        id(&call(
            &app,
            "orders.save",
            json!({ "fields": f, "lines": [line] }),
        ))
    };
    let own = |price: &str| json!({ "part_id": p, "qty": 1, "price": price });
    on("2025-12-30", own("1"));
    on("2025-12-31", own("2"));
    on(
        "2026-03-01",
        json!({ "name": "다른 이름", "number": "v-1", "maker": "가", "unit": "EA", "qty": 1, "price": "3", "discount": "1" }),
    );
    on(
        "2026-03-02",
        json!({ "name": "밸브", "number": "V-1", "maker": "나", "unit": "EA", "qty": 1, "price": "4" }),
    );
    let gone = on("2026-04-01", own("5"));
    call(&app, "orders.cancel", json!({ "id": gone }));
    let prices = |args: Value| -> Vec<Value> {
        call(&app, "prices", args)["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["price"].clone())
            .collect()
    };
    assert_eq!(prices(json!({ "part_id": p })), ["2", "2"]);
    for _ in 0..6 {
        on("2026-05-01", own("7"));
    }
    assert_eq!(prices(json!({ "part_id": p })), ["7"; 5]);
    assert_eq!(prices(json!({ "number": "V-1", "maker": "나" })), ["4"]);
}

#[test]
fn papers_hold_an_order_back() {
    let app = open();
    let (s, by) = (ship(&app, "하나호"), supplier(&app, "공급", "KRW"));
    let o = order(
        &app,
        s,
        by,
        json!([{ "name": "도료", "unit": "LTR", "qty": 1, "price": "1", "hazard": true }]),
    );
    assert_eq!(
        (
            o["papers"]["block"].clone(),
            o["papers"]["says"][0]["key"].clone()
        ),
        (json!(false), json!("papers.none"))
    );
    let sql = "INSERT INTO files (owner, owner_id, line_id, name, kind, size, path, at) VALUES ('order', ?1, ?2, 'x', ?3, 1, 'x', 0)";
    app.db()
        .unwrap()
        .execute(sql, (id(&o), id(&o["lines"][0]), "md"))
        .unwrap();
    assert_eq!(
        fails(&app, "orders.send", json!({ "id": o["id"] })),
        "error.papers"
    );
    app.db()
        .unwrap()
        .execute(sql, (id(&o), id(&o["lines"][0]), "sdoc"))
        .unwrap();
    assert_eq!(
        call(&app, "orders.send", json!({ "id": o["id"] }))["state"],
        "sent"
    );
}

// ---------- deliveries ----------

#[test]
fn what_came_is_counted() {
    let app = open();
    let (s, by) = (ship(&app, "하나호"), supplier(&app, "공급", "KRW"));
    let o = ordered(
        &app,
        s,
        by,
        json!([{ "name": "너트", "unit": "EA", "qty": 10, "price": "102000" }]),
    );
    let l = call(&app, "orders.get", json!({ "id": o }))["lines"][0]["id"].clone();
    let count = |more: Value| {
        let mut row = json!({ "order_line_id": l });
        row.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        call(
            &app,
            "deliveries.count",
            json!({ "order_id": o, "lines": [row] }),
        )["lines"][0]
            .clone()
    };
    let c = count(json!({ "returned": 1, "missing": 5, "by": "other" }));
    assert_eq!(
        (c["received"].clone(), c["amount"].clone()),
        (json!(4), json!("408000"))
    );
    assert_eq!(
        count(json!({ "received": 6, "by": "received" }))["missing"],
        4
    );
    let c = count(json!({ "received": 12, "by": "received" }));
    assert_eq!(
        (c["extra"].clone(), c["missing"].clone()),
        (json!(2), json!(0))
    );
    assert_eq!(
        count(json!({ "returned": 6, "missing": 5, "by": "other" }))["error"],
        "bad.over_asked"
    );
    assert_eq!(
        count(json!({ "received": 0, "by": "received" }))["amount"],
        "0"
    );
    came(&app, o, json!(6));
    let next = call(&app, "deliveries.get", json!({ "order_id": o }));
    assert_eq!(
        (
            next["no"].clone(),
            next["id"].clone(),
            next["lines"][0]["asked"].clone()
        ),
        (json!(2), Value::Null, json!(4))
    );
    came(&app, o, json!(5));
    assert_eq!(
        call(&app, "deliveries.get", json!({ "order_id": o }))["lines"][0]["asked"],
        0
    );
    assert_eq!(
        fails(
            &app,
            "deliveries.save",
            json!({ "order_id": o, "fields": {} })
        ),
        "error.nothing_left"
    );
}

#[test]
fn a_confirmed_delivery_is_in_stock_until_it_is_taken_back() {
    let app = open();
    let (s, by) = (ship(&app, "하나호"), supplier(&app, "공급", "KRW"));
    let p = part(&app, json!({ "name": "밸브", "unit": "EA" }));
    call(
        &app,
        "stock.count",
        json!({ "part_id": p, "ship_id": s, "qty": 2 }),
    );
    let o = ordered(
        &app,
        s,
        by,
        json!([{ "part_id": p, "qty": 4, "price": "100" }]),
    );
    let d = json!({ "id": came(&app, o, json!(4))["id"] });
    assert_eq!(
        call(&app, "orders.get", json!({ "id": o }))["delivery_state"],
        "arrived"
    );
    assert_eq!(stock_of(&app, p), 2);
    call(&app, "deliveries.confirm", d.clone());
    let c = call(&app, "deliveries.confirm", d.clone());
    assert_eq!(
        (stock_of(&app, p), c["can"]["unconfirm"].clone()),
        (json!(6), json!(true)),
        "pressed twice"
    );
    assert_eq!(
        call(
            &app,
            "deliveries.save",
            json!({ "id": d["id"], "fields": {} })
        ),
        json!({ "locked": { "state": "confirmed" } })
    );
    assert_eq!(
        fails(&app, "deliveries.delete", d.clone()),
        "error.confirmed"
    );
    call(
        &app,
        "stock.use",
        json!({ "part_id": p, "ship_id": s, "qty": 5 }),
    );
    assert_eq!(
        fails(&app, "deliveries.unconfirm", d.clone()),
        r#"error.already_used|{"qty":"3 EA"}"#
    );
    call(
        &app,
        "stock.count",
        json!({ "part_id": p, "ship_id": s, "qty": 6 }),
    );
    call(&app, "deliveries.unconfirm", d.clone());
    call(&app, "deliveries.unconfirm", d.clone());
    assert_eq!(stock_of(&app, p), 2);
    let history = call(&app, "stock.history", json!({ "part_id": p }))["rows"].clone();
    assert_eq!(
        (
            history[0]["kind"].clone(),
            history[0]["order"]["id"].clone()
        ),
        (json!("unreceive"), json!(o))
    );
    call(&app, "deliveries.confirm", d.clone());
    assert_eq!(stock_of(&app, p), 6);
    call(&app, "deliveries.unconfirm", d.clone());
    let undo = call(&app, "deliveries.delete", d.clone())["undo"].clone();
    assert_eq!(
        call(&app, "orders.get", json!({ "id": o }))["delivery_state"],
        "no_date"
    );
    call(&app, "undo", json!({ "token": undo }));
    assert_eq!(
        call(&app, "orders.get", json!({ "id": o }))["delivery_state"],
        "arrived"
    );
}

#[test]
fn another_unit_is_counted_by_people_and_a_new_part_is_made() {
    let app = open();
    let (s, by) = (ship(&app, "하나호"), supplier(&app, "공급", "KRW"));
    let p = part(&app, json!({ "name": "밸브", "unit": "EA" }));
    let o = ordered(
        &app,
        s,
        by,
        json!([{ "part_id": p, "unit": "BX", "qty": 2, "price": "100" }]),
    );
    let d = came(&app, o, json!(2));
    assert!(
        fails(&app, "deliveries.confirm", json!({ "id": d["id"] })).starts_with("error.unit_qty|")
    );
    let l = d["lines"][0]["order_line_id"].clone();
    let line = json!({ "order_line_id": l, "received": 2, "stock_qty": 24 });
    call(
        &app,
        "deliveries.save",
        json!({ "id": d["id"], "ver": 1, "fields": {}, "lines": [line] }),
    );
    call(&app, "deliveries.confirm", json!({ "id": d["id"] }));
    assert_eq!(stock_of(&app, p), 24);
    let o = ordered(
        &app,
        s,
        by,
        json!([{ "name": "새 물건", "unit": "EA", "qty": 3, "price": "1" }]),
    );
    let d = came(&app, o, json!(3));
    assert_eq!(d["lines"][0]["make_part"], true);
    call(&app, "deliveries.confirm", json!({ "id": d["id"] }));
    let made = call(&app, "orders.get", json!({ "id": o }))["lines"][0]["part_id"]
        .as_i64()
        .unwrap();
    assert_eq!(stock_of(&app, made), 3);
}

#[test]
fn a_closed_case_is_left_alone() {
    let app = open();
    let (s, by) = (ship(&app, "하나호"), supplier(&app, "공급", "KRW"));
    let o = ordered(
        &app,
        s,
        by,
        json!([{ "name": "너트", "unit": "EA", "qty": 10, "price": "1" }]),
    );
    let case = call(&app, "orders.get", json!({ "id": o }))["case"]["id"].clone();
    assert_eq!(
        call(&app, "cases.close", json!({ "id": case })),
        json!({ "left": { "lines": 1, "drafts": 0 } })
    );
    assert_eq!(
        call(&app, "cases.close", json!({ "id": case, "sure": true })),
        json!({ "closed_on": "2026-12-31" })
    );
    assert_eq!(
        fails(&app, "orders.cancel", json!({ "id": o })),
        "error.case_closed"
    );
    assert_eq!(call(&app, "orders.list", json!({}))["total"], 0);
    assert_eq!(
        call(&app, "orders.list", json!({ "closed": true }))["rows"][0]["closed"],
        true
    );
    let v = call(&app, "orders.get", json!({ "id": o }));
    assert_eq!(
        (
            v["can"]["open"].clone(),
            v["can"]["cancel"].clone(),
            v["lines"][0]["left"].clone()
        ),
        (json!(true), json!(false), json!(0))
    );
    assert_eq!(
        call(&app, "cases.open", json!({ "id": case })),
        json!({ "closed_on": null })
    );
}

#[test]
fn the_steps_of_a_case() {
    let app = open();
    let (s, by) = (ship(&app, "하나호"), supplier(&app, "공급", "KRW"));
    let steps = |v: &Value| -> Vec<String> {
        v["case"]["steps"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["state"].as_str().unwrap().into())
            .collect()
    };
    let r = draft(&app, s, json!([line("너트", 1)]));
    assert_eq!(steps(&r), ["half", "none", "none", "none", "none"]);
    let r = approved(&app, s, json!([line("너트", 1)]));
    let o = call(
        &app,
        "orders.save",
        json!({ "fields": { "request_id": r, "supplier_id": by } }),
    );
    assert_eq!(steps(&o), ["done", "skip", "half", "none", "none"]);
    call(&app, "orders.send", json!({ "id": o["id"] }));
    call(
        &app,
        "orders.answer",
        json!({ "id": o["id"], "kind": "accept" }),
    );
    let d = came(&app, id(&o), json!(1));
    assert_eq!(steps(&d), ["done", "skip", "done", "half", "none"]);
    let d = call(&app, "deliveries.confirm", json!({ "id": d["id"] }));
    assert_eq!(steps(&d), ["done", "skip", "done", "done", "none"]);
    assert_eq!(call(&app, "home", json!({}))["request"]["to_close"], 1);
    call(&app, "cases.close", json!({ "id": d["case"]["id"] }));
    assert_eq!(
        steps(&call(&app, "orders.get", json!({ "id": o["id"] }))),
        ["done", "skip", "done", "done", "done"]
    );
    let alone = order(&app, s, by, json!([line("너트", 1)]));
    assert_eq!(steps(&alone)[0], "skip");
}

// ---------- the examples ----------

#[test]
fn the_examples_show_every_step() {
    let app = open();
    assert_eq!(
        call(&app, "sample.load", json!({})),
        json!({ "added": true })
    );
    assert_eq!(
        call(&app, "sample.load", json!({})),
        json!({ "added": false })
    );
    let f = call(&app, "frame", json!({}));
    assert_eq!(
        (
            f["ships"].as_array().unwrap().len(),
            f["suppliers"].as_array().unwrap().len()
        ),
        (2, 3)
    );
    assert_eq!(
        f["sample"],
        call(&app, "sample.count", json!({}))["documents"]
    );
    let parts = call(&app, "stock.list", json!({}));
    assert_eq!(
        (parts["total"].clone(), parts["low"].clone()),
        (json!(14), json!(4))
    );
    let low = call(&app, "stock.list", json!({ "low": true, "sort": "state" }))["rows"].clone();
    assert_eq!(
        (low[0]["weight"].clone(), low[1]["coming"].clone()),
        (json!("critical"), json!(4))
    );
    let waiting = call(&app, "requests.list", json!({ "state": "waiting" }));
    assert_eq!(
        (
            waiting["total"].clone(),
            waiting["rows"][0]["flags"].clone()
        ),
        (json!(1), json!(["urgent"]))
    );
    let late = call(&app, "orders.list", json!({ "flag": "delivery_late" }));
    assert_eq!(
        (late["total"].clone(), late["rows"][0]["late_days"].clone()),
        (json!(1), json!(3))
    );
    let orders = call(
        &app,
        "orders.list",
        json!({ "closed": true, "sort": "number", "dir": "asc" }),
    );
    assert_eq!(
        (orders["total"].clone(), orders["rows"][0]["closed"].clone()),
        (json!(3), json!(true))
    );
    let partly = call(&app, "orders.get", json!({ "id": orders["rows"][2]["id"] }));
    let l = &partly["lines"][0];
    assert_eq!(
        (l["qty"].clone(), l["received"].clone(), l["left"].clone()),
        (json!(10), json!(6), json!(2))
    );
    let nozzle = low[0]["part_id"].clone();
    assert_eq!(
        call(&app, "prices", json!({ "part_id": nozzle }))["rows"][0]["price"],
        "172000"
    );
    let kinds: Vec<Value> = call(&app, "home", json!({}))["todo"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["kind"].clone())
        .collect();
    assert_eq!(kinds, ["delivery_late", "waiting", "to_pick", "to_count"]);
    let texts = app
        .db()
        .unwrap()
        .query_row("SELECT group_concat(name) FROM parts", [], |r| {
            r.get::<_, String>(0)
        })
        .unwrap();
    assert!(!texts.contains("sample."), "{texts}");
}

#[test]
fn the_numbers_of_the_start_are_those_of_the_lists() {
    let app = open();
    call(&app, "sample.load", json!({}));
    let (s, by) = (ship(&app, "하나호"), supplier(&app, "공급", "KRW"));
    call(&app, "prefs.save", json!({ "fields": { "limit": "100" } }));
    let one = |price: &str| json!([{ "name": "너트", "unit": "EA", "qty": 1, "price": price }]);
    order(&app, s, by, one("5"));
    order(&app, s, by, one("500"));
    let o = order(&app, s, by, one("6"));
    call(
        &app,
        "orders.send",
        json!({ "id": o["id"], "on": "2026-12-28" }),
    );
    let q = call(
        &app,
        "quotes.save",
        json!({ "fields": { "ship_id": s, "reply_by": "2026-12-30" }, "lines": one("1"), "suppliers": [by] }),
    );
    call(&app, "quotes.send", json!({ "id": q["id"] }));
    call(&app, "quotes.save", json!({ "fields": { "ship_id": s } }));
    let done = ordered(&app, s, by, one("7"));
    let d = came(&app, done, json!(1));
    call(&app, "deliveries.confirm", json!({ "id": d["id"] }));
    let h = call(&app, "home", json!({}));
    let n = |list: &str, flag: &str| {
        let l = call(&app, list, json!({ "flag": flag }));
        assert_eq!(l["total"], l["flags"][flag], "{list} {flag}");
        l["total"].clone()
    };
    for (group, list, flags) in [
        ("request", "requests.list", &["urgent", "to_close"][..]),
        (
            "quote",
            "quotes.list",
            &["reply_late", "to_pick", "to_send"][..],
        ),
        (
            "order",
            "orders.list",
            &["needs_approval", "to_send", "answer_late"][..],
        ),
    ] {
        for flag in flags {
            assert_eq!(h[group][*flag], n(list, flag), "{group} {flag}");
        }
    }
    assert_eq!(
        (
            h["quote"]["reply_late"].clone(),
            h["order"]["answer_late"].clone(),
            h["order"]["to_send"].clone()
        ),
        (json!(1), json!(1), json!(1))
    );
    let late = call(&app, "deliveries.list", json!({ "flag": "late" }));
    assert_eq!(
        (
            h["delivery"]["late"].clone(),
            late["due"].as_array().unwrap().len()
        ),
        (late["flags"]["late"].clone(), 1)
    );
    assert_eq!(
        h["delivery"]["to_count"],
        call(&app, "deliveries.list", json!({ "state": "arrived" }))["total"]
    );
}

#[test]
fn clearing_the_examples_leaves_what_is_mine() {
    let app = open();
    let mine = part(&app, json!({ "name": "내 밸브", "unit": "EA" }));
    let (s, by) = (ship(&app, "하나호"), supplier(&app, "공급", "KRW"));
    let own = ordered(
        &app,
        s,
        by,
        json!([{ "part_id": mine, "qty": 1, "price": "1" }]),
    );
    let (doc, asked) = comparison(&app);
    // Made from the examples: it goes with them, and what it brought for my part goes out of the stock again.
    let ships = call(&app, "frame", json!({}))["ships"].clone();
    let sample_ship = ships
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["sample"] == true)
        .unwrap()
        .clone();
    let c = compare(&app, doc, json!({ "cheapest": true }));
    let made = call(
        &app,
        "orders.from_quotes",
        json!({ "id": doc, "picks": c["picks"] }),
    )["orders"][0]
        .clone();
    let lines = json!([{ "part_id": mine, "qty": 5, "price": "1" }]);
    call(
        &app,
        "orders.save",
        json!({ "id": made, "fields": { "freight": "0" }, "lines": lines }),
    );
    call(&app, "orders.send", json!({ "id": made }));
    let d = came(&app, made.as_i64().unwrap(), json!(5));
    call(&app, "deliveries.confirm", json!({ "id": d["id"] }));
    let used = json!({ "part_id": mine, "ship_id": sample_ship["id"], "qty": 2 });
    call(&app, "stock.use", used);
    let nozzle =
        call(&app, "stock.list", json!({ "text": "FN-2208" }))["rows"][0]["part_id"].clone();
    call(
        &app,
        "stock.use",
        json!({ "part_id": nozzle, "ship_id": sample_ship["id"], "qty": 1 }),
    );
    let supplier_kept =
        call(&app, "quotes.get", json!({ "id": doc }))["asked"][0]["supplier"]["id"].clone();
    order(
        &app,
        s,
        supplier_kept.as_i64().unwrap(),
        json!([line("너트", 1)]),
    );
    assert_eq!(asked.len(), 3);
    let n = call(&app, "sample.count", json!({}));
    assert_eq!(n["moves"], 1);
    assert_eq!(call(&app, "sample.clear", json!({}))["n"], n["documents"]);
    assert_eq!(
        call(&app, "sample.count", json!({})),
        json!({ "documents": 0, "moves": 0 })
    );
    assert_eq!(
        call(&app, "orders.list", json!({ "closed": true }))["total"],
        2
    );
    assert_eq!(call(&app, "orders.get", json!({ "id": own }))["id"], own);
    assert_eq!(call(&app, "stock.list", json!({}))["total"], 1);
    let left = call(&app, "part.get", json!({ "id": mine }))["stock"].clone();
    assert!(
        left.as_array().unwrap().iter().all(|s| s["qty"] == 0),
        "{left}"
    );
    let f = call(&app, "frame", json!({}));
    assert_eq!(
        (
            f["suppliers"].as_array().unwrap().len(),
            f["sample"].clone()
        ),
        (2, json!(0))
    );
    assert!(
        f["ships"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["sample"] == false)
    );
    assert_eq!(
        call(&app, "sample.load", json!({})),
        json!({ "added": true }),
        "they can come again"
    );
}

// ---------- speed ----------

#[test]
fn lists_stay_fast_with_thousands() {
    let app = open();
    let s = ship(&app, "하나호");
    let by = supplier(&app, "공급", "KRW");
    let fill = format!(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 5000)
            INSERT INTO parts (id, name, unit, min, max) SELECT i, 'part ' || i, 'EA', 5000, 9000 FROM n;
        INSERT INTO stock (part_id, ship_id, qty) SELECT id, {s}, id FROM parts;
        INSERT INTO cases (id, year, seq, ship_id) SELECT id, 2025, id, {s} FROM parts;
        INSERT INTO requests (case_id, number, date, state) SELECT id, 'RQ-25-' || id, '2025-12-01', 'approved' FROM parts;
        INSERT INTO request_lines (request_id, no, part_id, name, unit, qty) SELECT id, 1, id, 'part', 'EA', 1000 FROM requests;
        INSERT INTO quote_requests (case_id, request_id, number, date, base, state) SELECT case_id, id, 'RF-25-' || id, date, 'KRW', 'sent' FROM requests;
        INSERT INTO asked (quote_request_id, supplier_id, seq, state) SELECT id, {by}, 1, 'quoted' FROM quote_requests;
        INSERT INTO orders (case_id, request_id, number, supplier_id, date, due, currency, base, state, sent_on)
            SELECT case_id, id, 'PO-25-' || id, {by}, date, '2026-01-01', 'KRW', 'KRW', 'sent', date FROM requests;
        INSERT INTO order_lines (order_id, no, request_line_id, part_id, name, unit, qty) SELECT id, 1, id, id, 'part', 'EA', 1000 FROM orders;
        INSERT INTO deliveries (order_id, no, date) SELECT id, 1, date FROM orders;
        INSERT INTO delivery_lines (delivery_id, order_line_id, asked, received) SELECT id, id, 1000, 500 FROM deliveries;"
    );
    app.db().unwrap().execute_batch(&fill).unwrap();
    let mut slowest = 0;
    for method in [
        "frame",
        "home",
        "stock.list",
        "requests.list",
        "quotes.list",
        "orders.list",
        "deliveries.list",
        "suppliers.list",
    ] {
        for args in [
            json!({}),
            json!({ "text": "part 49", "ship": s, "flag": "to_come", "low": true }),
        ] {
            let start = std::time::Instant::now();
            call(&app, method, args.clone());
            let ms = start.elapsed().as_millis();
            println!("{method} {args}: {ms} ms");
            slowest = slowest.max(ms);
        }
    }
    // Only finds what grows with the square of the rows: a busy machine without optimization needs seconds.
    assert!(slowest < 20_000, "{slowest} ms");
}

// ---------- the contract ----------

/// The names of the fields of every answer: `a b(c d)` is `a` and `b` with `c` and `d` in it, or in each of its rows.
const SHAPES: &[(&str, &str)] = &[
    (
        "frame",
        "columns counts(deliveries orders quotes requests stock) currencies(code digits) empty hot(deliveries orders) \
         prefs(address approver base company late_days limit) rev sample ships(hidden id imo memo name places(id name) sample \
         ver) suppliers(currency hidden id name) today units",
    ),
    ("rev", "rev"),
    (
        "home",
        "delivery(late n to_count) half_year(month orders requests) low(min name part_id qty ship(id name) unit weight) low_n \
         month(done due) order(answer_late n needs_approval to_send) quote(n reply_late to_pick to_send) request(n to_close \
         urgent waiting) todo(days kind n number place ship(id name) title) todo_more",
    ),
    (
        "requests.list orders.list",
        "flags more rows(closed currency date flags id late_days number sample ship(id name) state steps supplier title total \
         urgent ver) states total",
    ),
    (
        "requests.get requests.save requests.submit requests.withdraw requests.unapprove requests.return requests.copy \
         requests.fill",
        "approved_by approved_on can(approve close delete edit open order quote submit unapprove withdraw) case(closed_on \
         history(date id kind number state who) id steps(says state step)) class date files id kind lines(gear hazard id maker \
         memo model name no number number_kind ordered part_id qty serial spec unit) memo needed number reason requester \
         returned_reason sample ship(id name) state title urgency ver",
    ),
    (
        "quotes.list",
        "flags more rows(asked(all answered) closed currency date flags id late_days number sample ship(id name) state steps \
         supplier title total urgent ver) states total",
    ),
    (
        "quotes.get quotes.save quotes.send quotes.finish quotes.copy asked.mark quote.save",
        "asked(days decline_note decline_reason expired hidden id late_days missing old order state state_on sum(base currency \
         discount discount_amount discount_pct extras freight packing rate rate_date subtotal total total_base) \
         supplier(contact currency id name) ver) base can(compare copy delete edit finish send) case(closed_on history(date id \
         kind number state who) id steps(says state step)) date eta etd files id lines(gear hazard id maker memo model name no \
         number number_kind part_id qty serial spec unit) memo needed number papers(block says) port reply_by request(id \
         number) sample sent_on ship(id name) state terms terms_place title ver",
    ),
    (
        "quote.get",
        "asked_id date extra_lines lines(amount asked_number asked_qty asked_unit days decline_note declined discount \
         discount_pct line_id memo name no number price qty quality unit was) memo number payment source sum(base currency \
         discount discount_amount discount_pct extras freight packing rate rate_date subtotal total total_base) \
         supplier(contact currency id name) terms valid_until ver",
    ),
    (
        "totals",
        "error lines(amount error) sum(base currency discount discount_amount discount_pct extras freight packing rate \
         rate_date subtotal total total_base)",
    ),
    (
        "compare",
        "base can_order charges id lines(cells(asked_id cheapest currency days declined free price qty quality state unit \
         unit_differs value was) gear id maker name no number part_id qty spec unit) needed number picks(asked_id line_id) \
         rates(by_hand currency date rate) ship(id name) stamp state sum(freight_note of one_total picked saving suppliers \
         total_base) suppliers(arrives asked_id currency days expired hidden missing name rank reasons(key vars) supplier_id \
         total total_base valid_until whole) title",
    ),
    (
        "orders.plan",
        "left_out orders(asked_id lines(amount line_id name price qty unit) needs_approval sum(base currency discount \
         discount_amount discount_pct extras freight packing rate rate_date subtotal total total_base) supplier(contact \
         currency id name))",
    ),
    ("orders.from_quotes", "orders"),
    (
        "orders.get orders.save orders.send orders.answer orders.take orders.revise orders.finish orders.cancel progress.add \
         progress.edit",
        "address answer answer_late answered_on approved_by approved_on can(answer approve cancel close copy delete deliver \
         edit elsewhere finish open progress revise send take) case(closed_on history(date id kind number state who) id \
         steps(says state step)) contact date deliveries delivery_state due eta etd files fit id late_days lead_days \
         lines(amount days discount discount_pct gear hazard id left maker memo model name no number number_kind part_id price \
         qty quality received returned serial spec unit was(field from on)) memo needs_approval number odd papers(block says) \
         payment port progress(date due id kind note old_due shipped_on tracking tracking_url) quote_request record_only \
         replaced_by replaces request(id number) sample sent_on ship(id name) state sum(base currency discount discount_amount \
         discount_pct extras freight packing rate rate_date subtotal total total_base) supplier(contact currency id name) terms \
         terms_place title ver",
    ),
    (
        "orders.send_check",
        "lines odd others(asked_id name) papers(block says) sum(base currency discount discount_amount discount_pct extras \
         freight packing rate rate_date subtotal total total_base) supplier(contact currency id name)",
    ),
    (
        "deliveries.list",
        "due(closed currency date delivery_state due flags id late_days number sample ship(id name) state steps supplier title \
         total urgent ver) flags more rows(closed currency date flags id late_days no number sample ship(id name) state steps \
         supplier title total urgent ver) states total",
    ),
    (
        "deliveries.get deliveries.save deliveries.confirm deliveries.unconfirm",
        "can(confirm delete edit unconfirm) case(closed_on history(date id kind number state who) id steps(says state step)) \
         confirmed_on currency date files id lines(amount asked damaged extra gear make_part maker memo missing name number \
         order_line_id part_id part_unit place_id price received returned short stock_qty to_stock unit) memo no order(due eta \
         etd fit id late_days number port title) places(id name) sample ship(id name) state supplier(id name) total ver",
    ),
    (
        "deliveries.count",
        "lines(amount error extra missing received short) total",
    ),
    (
        "stock.list",
        "gears low more rows(coming coming_unknown gear hazard hidden low low_ships max min name number number_kind part_id \
         place(id name) qty sample ships(low max min place(id name) qty ship(id name) unit_check) spec unit unit_check weight) \
         total",
    ),
    (
        "part.get part.save stock.set stock.use stock.count",
        "class files gear hazard hidden id lead_days maker max memo min model name number number_kind sample serial spec \
         stock(asked coming coming_unknown low max memo min place_id qty ship(id name) unit_check use_max use_min ver) unit \
         used ver weight",
    ),
    (
        "stock.history",
        "more rows(date delta id kind left order(id number) reason ship(id name) used_for)",
    ),
    (
        "stock.needs",
        "rows(asked coming coming_unknown fill max min name number on part_id qty unit weight)",
    ),
    (
        "prices",
        "rows(currency date order_id order_number price qty supplier unit)",
    ),
    (
        "suppliers.list",
        "rows(answered asked contact currency hidden id name orders ratings sample stars)",
    ),
    (
        "suppliers.get suppliers.save suppliers.rate suppliers.unrate",
        "answered asked contact currency email hidden id memo name orders(currency date id number state total) phone \
         ratings(date id reason stars) sample stars used ver",
    ),
    (
        "prefs.save",
        "address approver base company late_days limit",
    ),
    ("columns.save compare.hide", ""),
    ("sample.load", "added"),
    ("sample.count", "documents moves"),
    ("sample.clear", "n"),
    ("undo", "place"),
    ("rates.set", "rates(by_hand currency date rate)"),
    ("ships.save places.save", "id"),
    (
        "ships.delete places.delete part.delete suppliers.delete requests.delete quotes.delete orders.delete deliveries.delete",
        "undo",
    ),
    ("requests.approve orders.approve", "done failed"),
    ("orders.elsewhere", "quote_request_id"),
    ("cases.close cases.open", "closed_on"),
];

/// Fields whose names are data.
const OPEN: &[&str] = &["vars", "columns", "states", "flags"];

/// Reads a shape into `(name, children)`.
fn shape(text: &str) -> Vec<(String, Option<String>)> {
    let (mut out, mut depth, mut name, mut inner) = (vec![], 0, String::new(), String::new());
    for c in format!("{text} ").chars() {
        match c {
            '(' if depth == 0 => depth = 1,
            ')' if depth == 1 => {
                depth = 0;
                out.push((std::mem::take(&mut name), Some(std::mem::take(&mut inner))));
            }
            ' ' if depth == 0 => {
                if !name.is_empty() {
                    out.push((std::mem::take(&mut name), None));
                }
            }
            c if depth == 0 => name.push(c),
            c => {
                depth += i32::from(c == '(') - i32::from(c == ')');
                inner.push(c);
            }
        }
    }
    out
}

fn check(at: &str, want: &str, got: &Value) {
    match got {
        Value::Array(rows) => rows.iter().for_each(|r| check(at, want, r)),
        Value::Object(o) => {
            let want = shape(want);
            let mut names: Vec<&str> = want.iter().map(|w| w.0.as_str()).collect();
            names.sort_unstable();
            let mut have: Vec<&str> = o.keys().map(String::as_str).collect();
            have.sort_unstable();
            assert_eq!(have, names, "{at}");
            for (name, inner) in want.iter().filter(|w| !OPEN.contains(&w.0.as_str())) {
                if let Some(inner) = inner {
                    check(&format!("{at}.{name}"), inner, &o[name]);
                }
            }
        }
        Value::Null => {}
        other => panic!("{at}: {other}"),
    }
}

#[test]
fn every_answer_has_the_fields_of_the_contract() {
    let app = open();
    let mut done: Vec<String> = vec![];
    let mut ask = |method: &str, args: Value| {
        let got = call(&app, method, args);
        let want = SHAPES
            .iter()
            .find(|(names, _)| names.split(' ').any(|n| n == method))
            .unwrap_or_else(|| panic!("no shape of {method}"))
            .1;
        check(method, want, &got);
        done.push(method.into());
        got
    };
    ask("rev", json!({}));
    ask("sample.load", json!({}));
    ask("sample.count", json!({}));
    ask("frame", json!({}));
    ask("home", json!({}));
    let s = ask("ships.save", json!({ "fields": { "name": "하나호" } }))["id"].clone();
    let place = ask("places.save", json!({ "ship_id": s, "name": "창고" }))["id"].clone();
    ask(
        "prefs.save",
        json!({ "fields": { "approver": "가", "limit": "100000000" } }),
    );
    ask(
        "columns.save",
        json!({ "table": "order", "columns": [{ "key": "name", "on": true }] }),
    );
    let p = ask(
        "part.save",
        json!({ "fields": { "name": "밸브", "unit": "EA", "min": 5, "max": 9 } }),
    )["id"]
        .clone();
    ask("part.get", json!({ "id": p }));
    let on = |more: Value| {
        let mut args = json!({ "part_id": p, "ship_id": s });
        args.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        args
    };
    ask("stock.count", on(json!({ "qty": 3 })));
    ask("stock.use", on(json!({ "qty": 1 })));
    ask("stock.set", on(json!({ "place_id": place })));
    ask("stock.list", json!({}));
    ask("stock.needs", json!({ "ship": s }));
    ask("stock.history", json!({ "part_id": p }));
    let by = ask(
        "suppliers.save",
        json!({ "fields": { "name": "공급", "currency": "KRW" } }),
    )["id"]
        .clone();
    let rated = ask("suppliers.rate", json!({ "id": by, "stars": 5 }))["ratings"][0]["id"].clone();
    ask("suppliers.unrate", json!({ "rating_id": rated }));
    ask("suppliers.list", json!({}));
    ask(
        "suppliers.get",
        json!({ "id": call(&app, "frame", json!({}))["suppliers"][0]["id"] }),
    );

    let r = ask(
        "requests.fill",
        json!({ "ship_id": s, "rows": [{ "part_id": p, "qty": 5 }] }),
    )["id"]
        .clone();
    let copy = ask("requests.copy", json!({ "kind": "request", "id": r }))["id"].clone();
    ask(
        "requests.save",
        json!({ "id": r, "ver": 1, "fields": { "title": "가" } }),
    );
    ask("requests.submit", json!({ "id": r }));
    ask("requests.withdraw", json!({ "id": r }));
    ask("requests.submit", json!({ "id": r }));
    ask("requests.approve", json!({ "ids": [r] }));
    ask("requests.unapprove", json!({ "id": r }));
    ask("requests.approve", json!({ "ids": [r, copy] }));
    ask("requests.submit", json!({ "id": copy }));
    ask("requests.return", json!({ "id": copy, "reason": "다시" }));
    ask("requests.get", json!({ "id": r }));
    ask("requests.list", json!({}));
    let undo = ask("requests.delete", json!({ "id": copy }))["undo"].clone();
    ask("undo", json!({ "token": undo }));

    let q = ask(
        "quotes.save",
        json!({ "fields": { "request_id": r }, "suppliers": [by] }),
    );
    let (doc, asked) = (q["id"].clone(), q["asked"][0]["id"].clone());
    ask("quotes.send", json!({ "id": doc }));
    ask("asked.mark", json!({ "id": asked, "state": "seen" }));
    ask("quote.get", json!({ "id": asked }));
    ask(
        "totals",
        json!({ "fields": { "currency": "KRW" }, "lines": [{ "qty": 1, "price": "1" }] }),
    );
    ask(
        "quote.save",
        json!({ "id": asked, "fields": { "currency": "USD" }, "lines": [{ "line_id": q["lines"][0]["id"], "price": "3", "days": 2, "qty": 4 }] }),
    );
    ask("quote.get", json!({ "id": asked }));
    ask(
        "rates.set",
        json!({ "id": doc, "currency": "USD", "rate": "1400" }),
    );
    ask("quotes.get", json!({ "id": doc }));
    ask("quotes.list", json!({}));
    ask(
        "compare.hide",
        json!({ "asked_id": asked, "hidden": false }),
    );
    let c = ask("compare", json!({ "id": doc, "cheapest": true }));
    let picks = json!({ "id": doc, "picks": c["picks"], "stamp": c["stamp"] });
    ask("orders.plan", picks.clone());
    let o = ask("orders.from_quotes", picks)["orders"][0].clone();
    ask(
        "orders.save",
        json!({ "id": o, "fields": { "memo": "가" } }),
    );
    ask("orders.approve", json!({ "ids": [o] }));
    ask("orders.send_check", json!({ "id": o }));
    ask("orders.send", json!({ "id": o }));
    ask(
        "orders.answer",
        json!({ "id": o, "kind": "decline", "reason": "no_stock" }),
    );
    ask("orders.elsewhere", json!({ "id": o }));
    let again = ask("quotes.copy", json!({ "id": doc }))["id"].clone();
    ask("quotes.delete", json!({ "id": again }));
    ask("quotes.finish", json!({ "id": doc }));

    let line = json!([{ "part_id": p, "qty": 4, "price": "10" }]);
    let o = ask(
        "orders.save",
        json!({ "fields": { "ship_id": s, "supplier_id": by }, "lines": line }),
    )["id"]
        .clone();
    ask("orders.send", json!({ "id": o }));
    let l = ask("orders.get", json!({ "id": o }))["lines"][0]["id"].clone();
    ask(
        "orders.answer",
        json!({ "id": o, "kind": "change", "lines": [{ "id": l, "qty": 3 }] }),
    );
    ask("orders.take", json!({ "id": o }));
    let progress =
        ask("progress.add", json!({ "order_id": o, "kind": "ask" }))["progress"][0]["id"].clone();
    ask("progress.edit", json!({ "id": progress, "note": "가" }));
    ask("orders.list", json!({}));
    ask("prices", json!({ "part_id": p }));
    ask("deliveries.get", json!({ "order_id": o }));
    ask(
        "deliveries.count",
        json!({ "order_id": o, "lines": [{ "order_line_id": l, "received": 2 }] }),
    );
    let came = json!([{ "order_line_id": l, "received": 2, "place_id": place }]);
    let d = ask(
        "deliveries.save",
        json!({ "order_id": o, "fields": {}, "lines": came }),
    )["id"]
        .clone();
    ask("deliveries.confirm", json!({ "id": d }));
    ask("deliveries.list", json!({}));
    ask("deliveries.unconfirm", json!({ "id": d }));
    ask("deliveries.get", json!({ "id": d }));
    ask("deliveries.confirm", json!({ "id": d }));
    let new = ask("orders.revise", json!({ "id": o }))["id"].clone();
    ask("orders.send", json!({ "id": new }));
    let l = ask("orders.get", json!({ "id": new }))["lines"][0]["id"].clone();
    ask("orders.cancel", json!({ "id": new }));
    let o = ask(
        "orders.save",
        json!({ "fields": { "ship_id": s, "supplier_id": by }, "lines": line }),
    );
    assert_ne!(o["lines"][0]["id"], l);
    ask("orders.send", json!({ "id": o["id"] }));
    let came = json!([{ "order_line_id": o["lines"][0]["id"], "received": 2 }]);
    let d = ask(
        "deliveries.save",
        json!({ "order_id": o["id"], "fields": {}, "lines": came }),
    )["id"]
        .clone();
    ask("orders.finish", json!({ "id": o["id"] }));
    ask("deliveries.delete", json!({ "id": d }));
    let extra = ask("orders.save", json!({ "fields": { "ship_id": s } }))["id"].clone();
    ask("orders.delete", json!({ "id": extra }));
    ask(
        "cases.close",
        json!({ "id": o["case"]["id"], "sure": true }),
    );
    ask("cases.open", json!({ "id": o["case"]["id"] }));
    ask("places.delete", json!({ "id": place, "sure": true }));
    let spare = call(
        &app,
        "ships.save",
        json!({ "fields": { "name": "두리호" } }),
    )["id"]
        .clone();
    ask("ships.delete", json!({ "id": spare }));
    let spare = call(
        &app,
        "suppliers.save",
        json!({ "fields": { "name": "빈 곳" } }),
    )["id"]
        .clone();
    ask("suppliers.delete", json!({ "id": spare }));
    let spare = call(
        &app,
        "part.save",
        json!({ "fields": { "name": "빈 것", "unit": "EA" } }),
    )["id"]
        .clone();
    ask("part.delete", json!({ "id": spare }));
    ask("sample.clear", json!({}));

    let all = SHAPES.iter().flat_map(|(names, _)| names.split(' '));
    let left: Vec<&str> = all.filter(|m| !done.iter().any(|d| d == m)).collect();
    assert_eq!(left, [""; 0], "never asked");
    assert!(READS.iter().all(|r| done.iter().any(|d| d == r)));
}

#[test]
fn reading_changes_nothing() {
    let app = open();
    let (doc, asked) = comparison(&app);
    let rev = call(&app, "rev", json!({}));
    for (method, args) in [
        ("frame", json!({})),
        ("home", json!({})),
        ("compare", json!({ "id": doc })),
        ("quote.get", json!({ "id": asked[0] })),
    ] {
        call(&app, method, args);
    }
    assert_eq!(call(&app, "rev", json!({})), rev);
    call(
        &app,
        "compare.hide",
        json!({ "asked_id": asked[0], "hidden": true }),
    );
    assert_ne!(call(&app, "rev", json!({})), rev);
}

#[test]
fn a_deleted_document_is_no_longer_marked_and_all_there_is_to_do_can_be_read() {
    let app = open();
    let ship = ship(&app, "가온호");
    let made: Vec<Value> = (0..10)
        .map(|i| {
            let r = call(
                &app,
                "requests.save",
                json!({ "fields": { "ship_id": ship, "title": format!("요청 {i}") }, "lines": [line("너트", 1)] }),
            );
            call(&app, "requests.submit", json!({ "id": r["id"] }));
            r["id"].clone()
        })
        .collect();
    let home = call(&app, "home", json!({}));
    assert_eq!(home["todo"].as_array().unwrap().len(), 8);
    assert_eq!(home["todo_more"], 2);
    let home = call(&app, "home", json!({ "all": true }));
    assert_eq!(home["todo"].as_array().unwrap().len(), 10);
    assert_eq!(home["todo_more"], 0);

    let draft = call(
        &app,
        "requests.save",
        json!({ "fields": { "ship_id": ship }, "lines": [line("너트", 1)] }),
    );
    call(&app, "requests.delete", json!({ "id": draft["id"] }));
    let list = call(
        &app,
        "requests.list",
        json!({ "text": "없는 글", "chosen": [made[0], draft["id"]] }),
    );
    assert_eq!(list["rows"], json!([]));
    assert_eq!(list["chosen"], json!([made[0]]));
}
