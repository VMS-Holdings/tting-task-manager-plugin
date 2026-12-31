use super::{Rig, call, day, open, person, sample, wrong};
use crate::store::{self, From};
use crate::{catalog, checks};
use plugin_kit::serde_json::{Value, json};

#[test]
fn values_that_are_refused() {
    for (key, v, bad) in [
        ("finance.sales", json!(-1), "bad.negative"), ("finance.sales", json!("1"), "bad.amount"), ("company.cert_date", json!("2025-02-30"), "bad.date"), ("company.cert_type", json!("x"), "bad.choice"),
        ("company.name", json!("a".repeat(101)), "bad.too_long"), ("company.biz_no", json!("123"), "bad.biz_no"), ("doc.plan", json!("none"), "bad.must_doc"), ("x.y", json!(1), "error.no_field"),
    ] {
        assert_eq!(catalog::clean_field(key, &v).unwrap_err().1, bad, "{key} {v}");
    }
    assert_eq!(catalog::clean_field("company.biz_no", &json!("1234567890")).unwrap(), "123-45-67890");
    assert_eq!(catalog::clean_field("finance.tax", &json!(-5)).unwrap(), -5);
    for (kind, v, bad) in [
        ("owner", json!({}), "error.empty_line"), ("staff", json!({ "name": "a", "joined": "2025-02-02", "left": "2025-02-01" }), "bad.left_before"), ("staff", json!({}), "bad.staff_name"),
        ("service", json!({ "name": "a", "from": "2024-01-01", "to": "2024-12-31" }), "bad.other_year"), ("service", json!({ "name": "a", "from": "2025-02-02", "to": "2025-02-01" }), "bad.order"),
        ("meeting", json!({ "date": "2024-12-31" }), "bad.other_year"), ("article", json!({ "changed": "2025-12-02" }), "bad.future"),
        ("article", json!({ "changed": "2025-03-02", "reported": true, "reported_on": "2025-03-01" }), "bad.reported_before"),
    ] {
        assert_eq!(catalog::clean_line(kind, &v, 2025, day("2025-12-01")).unwrap_err().1, bad, "{kind} {v}");
    }
}

#[test]
fn a_field_changed_by_another() {
    let r = Rig::new();
    let set = |was: Value, v: Value| call(&r.app, "field.set", json!({ "id": r.id, "key": "finance.sales", "was": was, "value": v }));
    assert_eq!(set(Value::Null, json!(5))["value"], 5);
    assert_eq!(set(Value::Null, json!(6))["clash"], 5);
    assert_eq!(set(Value::Null, json!(5))["value"], 5, "the same value is no clash");
    assert_eq!(set(json!(5), json!(6))["value"], 6);
    assert_eq!(call(&r.app, "field.set", json!({ "id": r.id, "key": "finance.sales", "value": null }))["value"], Value::Null);
    r.set("finance.sales", json!(10));
    assert_eq!(wrong(&r.app, "field.set", json!({ "id": r.id, "key": "finance.mixed_support", "value": 11 })), "bad.more_than_sales");
}

#[test]
fn sales_never_go_below_the_support_in_them() {
    let r = Rig::new();
    let set = |key: &str, v: Value| json!({ "id": r.id, "key": key, "value": v });
    call(&r.app, "field.set", set("finance.sales", json!(300)));
    call(&r.app, "field.set", set("finance.mixed_support", json!(200)));
    assert_eq!(wrong(&r.app, "field.set", set("finance.sales", json!(150))), "bad.less_than_support");
    assert_eq!(r.book().n("finance.sales"), Some(300));
    call(&r.app, "field.set", set("finance.sales", Value::Null));
    call(&r.app, "field.set", set("finance.mixed_support", json!(400)));
    assert_eq!(wrong(&r.app, "field.set", set("finance.sales", json!(300))), "bad.less_than_support");
}

#[test]
fn a_new_body_comes_with_its_meeting_or_not_at_all() {
    let r = Rig::new();
    let meeting = |date: &str| json!({ "id": r.id, "kind": "meeting", "body": { "kind": "other", "name": "b" }, "data": { "date": date, "people": [] } });
    assert_eq!(wrong(&r.app, "line.add", meeting("2024-01-01")), "bad.other_year");
    assert_eq!(r.book().of("body").count(), 0);
    let m = call(&r.app, "line.add", meeting("2025-01-01"));
    assert_eq!((r.book().of("body").count(), &m["data"]["body"]), (1, &json!(r.book().of("body").next().unwrap().id)));
    let change = |rev: i64, date: &str| json!({ "line": m["id"], "rev": rev, "body": { "kind": "board", "name": null }, "data": { "date": date, "people": [] } });
    assert_eq!(wrong(&r.app, "line.set", change(1, "2024-01-01")), "bad.other_year");
    assert!(call(&r.app, "line.set", change(9, "2025-01-02"))["clash"].is_object());
    assert_eq!(r.book().of("body").count(), 1);
    assert_eq!(call(&r.app, "line.set", change(1, "2025-01-02"))["rev"], 2);
    assert_eq!(r.book().of("body").count(), 2);
}

#[test]
fn a_line_changed_by_another() {
    let r = Rig::new();
    let id = r.add("support", json!({ "what": "a", "amount": 1 }));
    let set = |rev: i64, n: i64| call(&r.app, "line.set", json!({ "line": id, "rev": rev, "data": { "what": "a", "amount": n } }));
    assert_eq!(set(1, 2)["rev"], 2);
    assert_eq!(set(1, 3)["clash"]["data"]["amount"], 2);
    call(&r.app, "lines.delete", json!({ "id": r.id, "lines": [id] }));
    assert_eq!(set(2, 3)["gone"], true);
}

#[test]
fn one_main_body() {
    let r = Rig::new();
    let mains = |r: &Rig| r.book().of("body").filter(|l| l.data["main"] == true).map(|l| l.id).collect::<Vec<_>>();
    let a = r.add("body", json!({ "kind": "board" }));
    assert_eq!(mains(&r), [a]);
    let b = r.add("body", json!({ "kind": "other", "name": "b", "main": true }));
    assert_eq!(mains(&r), [b]);
    let body = json!({ "id": r.id, "kind": "body", "data": { "kind": "board" } });
    assert_eq!(wrong(&r.app, "line.add", body), "bad.body_twice");
    assert_eq!(wrong(&r.app, "line.add", json!({ "id": r.id, "kind": "meeting", "data": { "body": 999, "date": "2025-01-01" } })), "bad.body");
}

#[test]
fn taking_back() {
    let r = Rig::new();
    let names = |r: &Rig| r.book().of("staff").map(|l| l.s("name").to_string()).collect::<Vec<_>>();
    r.add("staff", person("a", json!({})));
    r.add("staff", person("b", json!({})));
    let gone = call(&r.app, "lines.delete", json!({ "id": r.id, "all": "staff" }));
    assert_eq!((&gone["n"], names(&r).len()), (&json!(2), 0));
    assert_eq!(call(&r.app, "restore", json!({ "token": gone["token"] }))["n"], 2);
    assert_eq!(names(&r), ["a", "b"]);
    assert_eq!(wrong(&r.app, "restore", json!({ "token": gone["token"] })), "error.too_late");

    let new = [(person("c", json!({})), From::hand())];
    let put = store::put_lines(&r.c(), r.id, "staff", &new, true).unwrap();
    assert_eq!(names(&r), ["c"]);
    call(&r.app, "restore", json!({ "token": put["token"] }));
    assert_eq!(names(&r), ["a", "b"]);

    let put = store::put_lines(&r.c(), r.id, "staff", &[(person("a", json!({})), From::hand()), new[0].clone()], false).unwrap();
    assert_eq!((&put["added"], &put["skipped"]), (&json!(1), &json!(1)));
    r.c().execute("UPDATE removed SET at = at - 600001", []).unwrap();
    assert_eq!(wrong(&r.app, "restore", json!({ "token": put["token"] })), "error.too_late");
}

#[test]
fn bodies_come_back_with_their_meetings() {
    let r = Rig::new();
    let a = r.add("body", json!({ "kind": "board" }));
    let b = r.add("body", json!({ "kind": "other", "name": "b" }));
    let m = r.add("meeting", json!({ "body": a, "date": "2025-02-01" }));
    let gone = call(&r.app, "lines.delete", json!({ "id": r.id, "lines": [a] }));
    assert_eq!(gone["n"], 2);
    r.change("body", &json!({ "main": true }));
    call(&r.app, "restore", json!({ "token": gone["token"] }));
    let book = r.book();
    assert_eq!(book.of("meeting").next().unwrap().id, m);
    assert_eq!(book.of("body").filter(|l| l.data["main"] == true).map(|l| l.id).collect::<Vec<_>>(), [b]);

    let first = call(&r.app, "lines.delete", json!({ "id": r.id, "lines": [m] }));
    call(&r.app, "lines.delete", json!({ "id": r.id, "lines": [a] }));
    assert_eq!(wrong(&r.app, "restore", json!({ "token": first["token"] })), "bad.body");
}

#[test]
fn the_order_of_days() {
    let r = Rig::new();
    let set = |v: Value| r.app.call("report.set", &json!({ "id": r.id, "set": v })).map_err(|e| e.1);
    let missing = || Err("bad.day_missing".to_string());
    let order = || Err("bad.day_order".to_string());
    assert_eq!(set(json!({ "fix_asked": "2026-05-01" })), missing());
    assert_eq!(set(json!({ "approved": true })), missing());
    assert_eq!(set(json!({ "submitted": "2026-04-30" })), Ok(Value::Null));
    assert_eq!(set(json!({ "fixed": "2026-05-09" })), missing());
    assert_eq!(set(json!({ "fix_asked": "2026-04-29" })), order());
    assert_eq!(set(json!({ "fix_asked": "2026-04-30", "fix_due": "2026-04-29" })), order());
    assert_eq!(set(json!({ "fix_asked": "2026-04-30", "fix_due": "2026-05-10", "fixed": "2026-05-11" })), Ok(Value::Null));
    assert_eq!(set(json!({ "submitted": null })), missing());
    assert_eq!(set(json!({ "done": true })), Err("error.blanks".into()));
}

#[test]
fn from_the_year_before() {
    let r = Rig::of(2024);
    r.set("company.name", json!("a"));
    r.set("finance.sales", json!(5));
    r.add("owner", json!({ "name": "a", "share": 10_000 }));
    r.add("service", json!({ "name": "s", "types": ["care"], "from": "2024-01-01", "times": 5, "confirmed": true, "targets": [{ "who": "elder", "n": 1 }] }));
    r.add("staff", person("stays", json!({ "joined": "2023-01-01" })));
    r.add("staff", person("left", json!({ "joined": "2023-01-01", "left": "2024-06-01" })));
    r.add("support", json!({ "what": "a", "amount": 1 }));
    let made = call(&r.app, "create", json!({ "year": 2025 }));
    let id = made["id"].as_i64().unwrap();
    let b = store::book(&r.c(), id).unwrap();
    assert_eq!((b.s("company.name"), b.n("finance.sales")), ("a", None));
    assert!(b.lines.iter().all(|l| l.origin == "last") && b.of("support").next().is_none());
    let s = b.of("service").next().unwrap();
    assert_eq!((&s.data["targets"], &s.data["from"], &s.data["types"]), (&json!([]), &Value::Null, &json!(["care"])));
    assert!(b.of("staff").any(|l| l.s("name") == "stays"));
    assert!(!b.of("staff").any(|l| l.s("name") == "left"));
    assert_eq!(call(&r.app, "create", json!({ "year": 2025 }))["existed"], true);

    let open = |section: &str| checks::run(&r.c(), &store::book(&r.c(), id).unwrap()).unwrap().iter().any(|k| k.key == format!("from_last:{section}"));
    assert!(open("company") && open("staff"));
    call(&r.app, "keep", json!({ "id": id, "section": "company" }));
    assert!(!open("company") && open("staff"));
    let again = call(&r.app, "last", json!({ "id": id, "kind": "staff", "replace": false }));
    assert_eq!((&again["added"], &again["skipped"]), (&json!(0), &json!(1)));
    assert_eq!(wrong(&r.app, "last", json!({ "id": r.id, "kind": "staff" })), "error.no_last");
    let bare = call(&r.app, "create", json!({ "year": 2023, "carry": false }));
    assert!(store::book(&r.c(), bare["id"].as_i64().unwrap()).unwrap().fields.is_empty());
}

#[test]
fn deleting_leaves_nothing() {
    let app = open("en");
    let (id, _) = sample(&app);
    call(&app, "report.delete", json!({ "id": id }));
    let c = app.db().unwrap();
    for table in ["reports", "fields", "lines", "materials", "files", "passed", "remarks"] {
        assert_eq!(plugin_kit::db::count(&c, &format!("SELECT count(*) FROM {table}"), []).unwrap(), 0, "{table}");
    }
}

#[test]
fn clearing_the_sample() {
    let app = open("en");
    let (id, _) = sample(&app);
    let own = call(&app, "create", json!({ "year": 2024 }))["id"].clone();
    assert_eq!(call(&app, "sample.load", json!({}))["added"], false);
    let touched = |app: &plugin_kit::App| store::report(&app.db().unwrap(), id).unwrap().touched;
    assert!(!touched(&app));
    call(&app, "field.set", json!({ "id": id, "key": "company.fax", "value": "1" }));
    assert!(touched(&app));
    call(&app, "sample.clear", json!({}));
    let left = store::reports(&app.db().unwrap()).unwrap();
    assert_eq!(left.iter().map(|r| json!(r.id)).collect::<Vec<_>>(), [own]);
}

#[test]
fn a_number_that_is_gone_is_not_used_again() {
    let r = Rig::new();
    let first = r.add("owner", json!({ "name": "a" }));
    let token = call(&r.app, "lines.delete", json!({ "id": r.id, "lines": [first] }))["token"].clone();
    assert_ne!(r.add("owner", json!({ "name": "b" })), first);
    call(&r.app, "restore", json!({ "token": token }));
    assert_eq!(r.book().of("owner").count(), 2);
}
