//! Taking a change back, and what stays because someone went on with it.
use super::*;

/// Everything a person can see of these records.
fn seen(d: &Desk, ids: &[i64]) -> Value {
    ids.iter()
        .map(|id| json!([d.go("record", json!({ "id": id })), d.go("activities", json!({ "id": id })), d.go("history", json!({ "id": id }))]))
        .collect()
}

#[test]
fn a_move_goes_back_whole() {
    let d = desk();
    let co = d.add("company", json!({ "name": "새벽", "lifecycle": "lead" }));
    let deal = d.add_to("deal", json!({ "name": "가", "close": "2027-02-01" }), &[co]);
    let other = d.add("deal", json!({ "name": "나" }));
    let before = seen(&d, &[co, deal, other]);
    clock("2027-01-03", "10:00");
    let moved = d.go("deal.move", json!({ "ids": [deal, other], "stage": d.stage(WON) }));
    assert_eq!((&d.rec(co)["v"]["lifecycle"], &d.rec(deal)["v"]["close"]), (&json!("customer"), &json!("2027-01-03")));
    let undone = d.undo(&moved);
    clock("2026-12-30", "10:00");
    assert_eq!((undone, seen(&d, &[co, deal, other])), (json!({ "n": 3, "kept": 0 }), before));
    assert_eq!(d.undo(&moved), json!({ "n": 0, "kept": 0 }));
}

#[test]
fn each_change_goes_back() {
    let d = desk();
    let [x, y] = ["가", "나"].map(|n| d.add("company", json!({ "name": n })));
    let c = d.add_to("contact", json!({ "first": "유진", "email": "a@a.example" }), &[x, y]);
    d.go("address", json!({ "id": c, "op": "add", "value": "b@a.example" }));
    let deal = d.add("deal", json!({ "name": "거래" }));
    let note = d.act("note", json!({ "body": "메모" }), &[c]);
    let task = d.act("task", json!({ "title": "할 일", "due": "2026-12-30", "repeat": { "every": 1, "unit": "day" } }), &[c]);
    let changes = [
        ("rec.edit", json!({ "id": c, "set": { "email": "c@a.example", "job": "대표" } })),
        ("rec.edit", json!({ "id": deal, "set": { "stage": d.stage(2), "amount": 5 } })),
        ("address", json!({ "id": c, "op": "remove", "value": "a@a.example" })),
        ("address", json!({ "id": c, "op": "main", "value": "b@a.example" })),
        ("link", json!({ "a": c, "b": [x], "on": false })),
        ("link", json!({ "a": deal, "b": [c, y], "on": true })),
        ("link.main", json!({ "id": c, "company": y })),
        ("rec.trash", json!({ "ids": [c, x] })),
        ("rec.bulk", json!({ "ids": [x, y], "field": "city", "value": "서울" })),
        ("act.add", json!({ "type": "call", "links": [c, deal], "body": "통화", "follow": { "due": "2027-01-06" } })),
        ("act.bulk", json!({ "ids": [x, y], "task": { "title": "할 일" } })),
        ("act.edit", json!({ "id": note, "set": { "body": "고침", "links": [deal] } })),
        ("act.edit", json!({ "id": task, "set": { "due": "2027-01-15" } })),
        ("act.done", json!({ "ids": [task], "done": true })),
        ("act.trash", json!({ "ids": [note, task], "series": true })),
        ("rec.add", json!({ "kind": "deal", "v": { "name": "새 거래" }, "links": [c], "recent": true, "new_company": "처음 상사" })),
    ];
    let all = [x, y, c, deal];
    let before = (seen(&d, &all), d.go("tasks", json!({ "tab": "all" })), d.go("boot", json!({}))["counts"].clone());
    for (method, args) in changes {
        let change = d.go(method, args.clone());
        assert!(change["batch"].is_string(), "{method} {args}: {change}");
        assert_ne!((seen(&d, &all), d.go("tasks", json!({ "tab": "all" })), d.go("boot", json!({}))["counts"].clone()), before, "{method} {args}");
        assert_eq!(d.undo(&change)["kept"], 0, "{method}");
        assert_eq!((seen(&d, &all), d.go("tasks", json!({ "tab": "all" })), d.go("boot", json!({}))["counts"].clone()), before, "{method} {args}");
    }
}

#[test]
fn many_calls_are_one_batch() {
    let d = desk();
    let old = d.add("contact", json!({ "first": "가", "email": "a@a.example" }));
    let add = |more: Value| {
        let mut a = more;
        a["batch"] = json!("b-1");
        a
    };
    let run = |method: &str, a: Value| d.by(How::Import, method, add(a));
    let made: Vec<i64> = (0..4).map(|n| id(&run("rec.add", json!({ "kind": "contact", "v": { "first": format!("새{n}") } })))).collect();
    let company = id(&run("rec.add", json!({ "kind": "company", "v": { "name": "회사" } })));
    run("link", json!({ "a": made[0], "b": [company], "on": true }));
    run("rec.edit", json!({ "id": old, "set": { "job": "대표", "city": "서울" } }));
    run("rec.edit", json!({ "id": old, "set": { "job": "이사" } }));
    run("rec.edit", json!({ "id": made[3], "set": { "job": "과장" } }));
    d.go("rec.edit", json!({ "id": old, "set": { "city": "부산" } }));
    d.go("rec.edit", json!({ "id": made[1], "set": { "job": "사원" } }));
    let note = d.act("note", json!({ "body": "x" }), &[made[2]]);
    assert_eq!(d.undo(&json!({ "batch": "b-1" })), json!({ "n": 4, "kept": 3 }));
    let left = d.go("list", json!({ "kind": "contact" }));
    assert_eq!(names(&left["rows"]), ["가", "새1", "새2"]);
    assert_eq!((&d.rec(old)["v"]["job"], &d.rec(old)["v"]["city"]), (&Value::Null, &json!("부산")));
    assert_eq!(d.act_of(made[2], note)["body"], "x");
    assert_eq!(d.go("record", json!({ "id": company }))["gone"], "purged");
}

#[test]
fn what_someone_went_on_with_stays() {
    let d = desk();
    let deal = d.add("deal", json!({ "name": "가" }));
    let first = d.move_to(deal, d.stage(1));
    d.move_to(deal, d.stage(2));
    assert_eq!(d.undo(&first)["kept"], 1);
    assert_eq!(d.rec(deal)["v"]["stage"], d.stage(2));
    clock("2027-01-02", "10:00");
    assert_eq!(d.rec(deal)["calc"]["stage_days"], 3);
    let call = d.go("act.add", json!({ "type": "call", "body": "x", "links": [deal] }));
    d.go("comment.save", json!({ "activity": call["id"], "body": "y" }));
    assert_eq!(d.undo(&call), json!({ "n": 0, "kept": 1 }));
    let c = d.add("contact", json!({ "email": "a@a.example" }));
    let edit = d.go("rec.edit", json!({ "id": c, "set": { "email": "b@a.example" } }));
    d.add("contact", json!({ "email": "a@a.example" }));
    assert_eq!((d.undo(&edit)["kept"].clone(), d.rec(c)["v"]["email"].clone()), (json!(1), json!("b@a.example")));
}

#[test]
fn a_refused_change_leaves_nothing() {
    let d = desk();
    let before = d.go("boot", json!({}))["counts"].clone();
    let twice = json!({ "kind": "contact", "v": { "email": "a@a.example" }, "links": [999] });
    assert_eq!(d.go("rec.add", twice)["gone"], "purged");
    let co = d.go("rec.add", json!({ "kind": "company", "v": { "name": "가" }, "links": [], "main": 77 }));
    assert_eq!(co["gone"], "purged");
    assert_eq!(d.go("boot", json!({}))["counts"], before);
}

#[test]
fn a_stage_that_is_gone_takes_nothing_back() {
    let d = desk();
    let all = d.go("boot", json!({}))["stages"].as_array().unwrap().clone();
    let (first, second) = (all[0]["id"].clone(), all[1]["id"].clone());
    let deal = d.add("deal", json!({ "name": "가", "stage": second }));
    let batch = d.go("deal.move", json!({ "ids": [deal], "stage": first }))["batch"].clone();
    let left: Vec<&Value> = all.iter().filter(|s| s["id"] != second).collect();
    assert!(d.go("stages.save", json!({ "stages": left }))["stages"].is_array());
    let got = d.go("undo", json!({ "batch": batch }));
    assert_eq!(got["kept"], 1);
    assert_eq!(d.rec(deal)["v"]["stage"], first);
}
