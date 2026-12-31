//! Tables, finding, filters and views.
use super::*;

fn list(d: &Desk, kind: &str, more: Value) -> Value {
    let mut a = more;
    a["kind"] = json!(kind);
    d.go("list", a)
}

#[test]
fn empty_values_come_last_either_way() {
    let d = desk();
    for (name, amount) in [("나", json!(5)), ("가", json!(5)), ("다", Value::Null), ("라", json!(9))] {
        d.add("deal", json!({ "name": name, "amount": amount }));
    }
    let by = |dir: &str| list(&d, "deal", json!({ "sort": [{ "key": "amount", "dir": dir }] }));
    assert_eq!(names(&by("asc")["rows"]), ["가", "나", "라", "다"]);
    assert_eq!(names(&by("desc")["rows"]), ["라", "가", "나", "다"]);
    let page = list(&d, "deal", json!({ "page": 1, "size": 3 }));
    assert_eq!((&page["total"], page["ids"].as_array().unwrap().len(), names(&page["rows"])), (&json!(4), 4, vec!["라"]));
}

#[test]
fn finds_people_by_name_address_phone_and_company() {
    let d = desk();
    let company = d.add("company", json!({ "name": "한빛 상사", "domain": "https://www.Hanbit.example/about" }));
    d.add_to("contact", json!({ "last": "남궁", "first": "현", "email": "Hyun@hanbit.example", "phone": "+82 10-0000-2203" }), &[company]);
    d.go("address", json!({ "id": d.go("find", json!({ "q": "남궁" }))["contact"][0]["id"], "op": "add", "value": "old@noeul.example" }));
    for q in ["남궁현", "현 남궁", "HYUN@", "0000-2203", "한빛상사", "old@noeul", "남궁 2203"] {
        assert_eq!(d.go("find", json!({ "q": q }))["contact"][0]["name"], "남궁현", "{q}");
    }
    assert_eq!(d.go("find", json!({ "q": "남궁 없는말" }))["contact"], json!([]));
    assert_eq!(d.go("find", json!({ "q": "hanbit.example", "kinds": ["company"] }))["company"][0]["sub"], "hanbit.example");
    d.add("deal", json!({ "name": "선반", "dtype": "existing", "descr": "창고 이전" }));
    for q in ["선반", "첫 상담", "기존", "이전"] {
        assert_eq!(names(&d.go("find", json!({ "q": q }))["deal"]), ["선반"], "{q}");
    }
}

#[test]
fn filters_hold_the_empty_ones_for_not() {
    let d = desk();
    let deal = |name: &str, priority: Value, close: &str| d.add("deal", json!({ "name": name, "priority": priority, "close": close, "amount": 10 }));
    deal("가", json!("high"), "2026-12-30");
    deal("나", json!("low"), "2027-01-04");
    deal("다", Value::Null, "2026-11-30");
    let quick = |cond: Value| list(&d, "deal", json!({ "filter": { "quick": [cond] } }));
    let c = |key: &str, op: &str, value: Value| json!({ "key": key, "op": op, "value": value });
    let cases = [
        (c("priority", "in", json!(["high", "low"])), vec!["가", "나"]),
        (c("priority", "not_in", json!(["high"])), vec!["나", "다"]),
        (c("priority", "unset", Value::Null), vec!["다"]),
        (c("name", "not_has", json!("가")), vec!["나", "다"]),
        (c("close", "during", json!("today")), vec!["가"]),
        (c("close", "during", json!("this_week")), vec!["가"]),
        (c("close", "during", json!("next_week")), vec!["나"]),
        (c("close", "during", json!("last_month")), vec!["다"]),
        (c("close", "during", json!({ "from": "2026-12-30", "to": "2027-01-04" })), vec!["가", "나"]),
        (c("close", "before", json!("2026-12-30")), vec!["다"]),
        (c("close", "after", json!("2026-12-30")), vec!["나"]),
        (c("created", "during", json!("today")), vec!["가", "나", "다"]),
        (c("created", "during", json!("yesterday")), vec![]),
        (c("weighted", "between", json!({ "from": 2, "to": 2 })), vec!["가", "나", "다"]),
        (c("amount", "gte", Value::Null), vec!["가", "나", "다"]),
        (c("stuck", "eq", json!(true)), vec![]),
        (c("last_activity", "unset", Value::Null), vec!["가", "나", "다"]),
    ];
    for (cond, want) in cases {
        assert_eq!(names(&quick(cond.clone())["rows"]), want, "{cond}");
    }
    let any = json!({ "quick": [], "any": [[c("name", "is", json!("가"))], [c("priority", "eq", json!("low")), c("name", "has", json!("나"))]] });
    assert_eq!(names(&list(&d, "deal", json!({ "filter": any }))["rows"]), ["가", "나"]);
    for wrong in [c("nothing", "eq", json!(1)), c("name", "during", json!("today"))] {
        assert_eq!(d.fails("list", json!({ "kind": "deal", "filter": { "quick": [wrong] } })), "error.filter");
    }
}

#[test]
fn views_are_saved_ordered_and_removed() {
    let d = desk();
    let views = |d: &Desk| d.go("boot", json!({}))["views"]["deal"].clone();
    assert_eq!(views(&d).as_array().unwrap().iter().map(|v| v["builtin"].as_str().unwrap()).collect::<Vec<_>>(), ["all", "closing", "stuck"]);
    let own = id(&d.go(
        "view.save",
        json!({ "kind": "deal", "name": "큰 거래", "sort": { "key": "amount", "dir": "desc" }, "columns": ["name", "amount"], "layout": "table" }),
    ));
    d.go("view.order", json!({ "kind": "deal", "ids": [own, views(&d)[0]["id"]] }));
    assert_eq!(
        (&views(&d)[0]["name"], &views(&d)[0]["columns"], &views(&d)[0]["pins"]),
        (&json!("큰 거래"), &json!(["name", "amount"]), &json!(["name"]))
    );
    d.go("view.save", json!({ "id": own, "name": "더 큰 거래" }));
    assert_eq!((&views(&d)[0]["name"], &views(&d)[0]["sort"][0]["key"]), (&json!("더 큰 거래"), &json!("amount")));
    let all = views(&d).as_array().unwrap().iter().find(|v| v["builtin"] == "all").unwrap()["id"].clone();
    assert_eq!(d.fails("view.remove", json!({ "id": all })), "error.view_all");
    d.go("view.remove", json!({ "id": own }));
    assert_eq!(views(&d).as_array().unwrap().len(), 3);
    assert_eq!(d.go("view.save", json!({ "kind": "deal", "name": " " }))["bad"][0]["error"], "bad.empty");
}

#[test]
fn the_stream_puts_the_pinned_one_first() {
    let d = desk();
    let c = d.add("contact", json!({ "first": "가" }));
    let old = d.act("note", json!({ "body": "오래된 메모", "at": at("2026-12-01", "10:00") }), &[c]);
    let new = d.act("call", json!({ "body": "통화" }), &[c]);
    let ids = |a: Value| d.go("activities", a)["rows"].as_array().unwrap().iter().filter(|a| a["type"] != "auto").map(id).collect::<Vec<_>>();
    assert_eq!(ids(json!({ "id": c })), [new, old]);
    d.go("act.pin", json!({ "id": new, "record": c, "on": true }));
    d.go("act.pin", json!({ "id": old, "record": c, "on": true }));
    assert_eq!((ids(json!({ "id": c })), d.act_of(c, new)["pinned"].clone()), (vec![old, new], json!(false)));
    d.go("comment.save", json!({ "activity": new, "body": "설치비 확인" }));
    assert_eq!(ids(json!({ "id": c, "q": "설치비" })), [new]);
    assert_eq!(ids(json!({ "id": c, "types": ["note"], "from": "2026-12-01", "to": "2026-12-01" })), [old]);
    let record = d.go("record", json!({ "id": c }));
    assert_eq!((&record["total"], record["recent"].as_array().unwrap().len()), (&json!(2), 2));
}
