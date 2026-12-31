use crate::inspections_tests::at_noon;
use crate::store::{self, Cx};
use crate::{actions, clock};
use plugin_kit::serde_json::{Value, json};

fn call(cx: &Cx, method: &str, args: Value) -> Value {
    actions::call(cx, &format!("action.{method}"), &args).unwrap()
}

fn make(cx: &Cx, set: Value) -> Value {
    call(cx, "save", json!({ "set": set }))["record"].clone()
}

fn rows(cx: &Cx, args: Value) -> Vec<String> {
    actions::list(cx, &args).unwrap()["rows"].as_array().unwrap().iter().map(|r| r["title"].as_str().unwrap().to_string()).collect()
}

#[test]
fn due_dates_by_priority() {
    at_noon("2026-12-30", |cx| {
        let due = |set: Value| make(cx, set)["due"].clone();
        assert_eq!(due(json!({ "title": "a", "priority": "high" })), "2027-01-02");
        assert_eq!(due(json!({ "title": "a", "priority": "medium" })), "2027-01-06");
        assert_eq!(due(json!({ "title": "a", "priority": "low" })), "2027-01-13");
        assert_eq!(due(json!({ "title": "a" })), Value::Null);
        assert_eq!(due(json!({ "title": "a", "priority": "high", "due": null })), Value::Null);
        let a = make(cx, json!({ "title": "a", "priority": "high", "due": "2027-03-01" }));
        let b = call(cx, "save", json!({ "id": a["id"], "rev": a["rev"], "set": { "priority": "low" } }));
        assert_eq!(b["record"]["due"], "2027-03-01");
        store::put_prefs(cx.c, &json!({ "due": { "high": 0, "medium": 7, "low": 14 } })).unwrap();
        assert_eq!(due(json!({ "title": "a", "priority": "high" })), "2026-12-30");
    });
}

#[test]
fn late_and_this_week_at_the_edges() {
    at_noon("2026-12-30", |cx| {
        let a = make(cx, json!({ "title": "a", "due": "2026-12-30" }));
        let r = store::get(cx.c, "action", a["id"].as_i64().unwrap()).unwrap();
        let at = |t: &str| clock::typed(t).unwrap();
        assert!(!actions::late(&r, at("2026-12-30T23:59")) && actions::late(&r, at("2026-12-31T00:00")));
        let t = make(cx, json!({ "title": "t", "due": "2026-12-30", "time": "11:59" }));
        assert_eq!((&t["late"], &t["late_days"]), (&json!(true), &json!(0)));
        make(cx, json!({ "title": "in", "due": "2027-01-06" }));
        make(cx, json!({ "title": "out", "due": "2027-01-07" }));
        make(cx, json!({ "title": "none" }));
        assert_eq!(rows(cx, json!({ "f": { "tile": "week" } })), ["a", "in"]);
        assert_eq!(rows(cx, json!({ "f": { "tile": "late" } })), ["t"]);
        assert_eq!(rows(cx, json!({ "f": { "due": "none" } })), ["none"]);
        assert_eq!(rows(cx, json!({})), ["t", "a", "in", "out", "none"]);
        for _ in 0..3 {
            let d = make(cx, json!({ "title": "d" }));
            call(cx, "move", json!({ "id": d["id"], "to": "done" }));
        }
        let c = make(cx, json!({ "title": "c" }));
        call(cx, "move", json!({ "id": c["id"], "to": "cannot" }));
        assert_eq!(call(cx, "archive", json!({ "ids": [c["id"], a["id"]] })), json!({ "n": 1, "failed": [{ "id": a["id"], "no": a["no"] }] }));
        assert_eq!(actions::list(cx, &json!({})).unwrap()["counts"], json!({ "open": 5, "late": 1, "week": 2, "done": 3, "all": 9 }));
    });
}

#[test]
fn next_due_counts_from_the_first() {
    let next = |first: &str, due: &str, today: &str, repeat: &str| {
        let d = |x: &str| clock::date(x).unwrap();
        clock::iso(actions::next_due(d(first), d(due), d(today), repeat))
    };
    assert_eq!(next("2027-01-31", "2027-01-31", "2027-01-30", "month"), "2027-02-28");
    assert_eq!(next("2027-01-31", "2027-02-28", "2027-02-28", "month"), "2027-03-31");
    assert_eq!(next("2028-02-29", "2028-02-29", "2028-02-29", "year"), "2029-02-28");
    assert_eq!(next("2028-02-29", "2031-02-28", "2031-02-28", "year"), "2032-02-29");
    assert_eq!(next("2026-12-28", "2026-12-28", "2027-01-11", "week"), "2027-01-18");
    assert_eq!(next("2026-12-28", "2026-12-28", "2026-12-28", "day"), "2026-12-29");
    assert_eq!(next("2020-01-01", "2020-01-01", "2026-12-30", "day"), "2026-12-31");
}

#[test]
fn a_series_goes_on_once() {
    at_noon("2027-01-31", |cx| {
        assert_eq!(actions::call(cx, "action.save", &json!({ "set": { "title": "a", "repeat": "month" } })).unwrap_err().1, "error.required");
        let a = make(cx, json!({ "title": "a", "repeat": "month", "due": "2027-01-31" }));
        let done = call(cx, "move", json!({ "id": a["id"], "to": "done" }));
        assert_eq!(done["next"]["due"], "2027-02-28");
        call(cx, "move", json!({ "id": a["id"], "to": "todo" }));
        assert!(call(cx, "move", json!({ "id": a["id"], "to": "cannot" })).get("next").is_none());
        call(cx, "delete", json!({ "ids": [done["next"]["id"]] }));
        let left = actions::list(cx, &json!({ "f": { "tile": "open" } })).unwrap()["rows"].clone();
        assert_eq!((left.as_array().unwrap().len(), &left[0]["due"]), (1, &json!("2027-03-31")));
        assert_eq!(call(cx, "delete", json!({ "ids": [a["id"]], "series": true }))["n"], 2);
        assert!(rows(cx, json!({})).is_empty());
    });
}

#[test]
fn evidence_is_new_for_every_move() {
    at_noon("2026-12-30", |cx| {
        let photo = store::put_file(cx, "photo", "p", b"\x89PNG0").unwrap();
        let a = make(cx, json!({ "title": "a", "need": { "done": ["note", "photo"] } }));
        let id = &a["id"];
        call(cx, "comment", json!({ "id": id, "text": "봤어요", "photos": [photo] }));
        let b = call(cx, "move", json!({ "id": id, "to": "done", "note": "고침" }));
        assert_eq!((&b["blocked"][0]["why"], &b["need"]), (&json!("block.evidence"), &json!(["photo"])));
        let ok = json!({ "id": id, "to": "done", "note": "고침", "photos": [photo] });
        assert_eq!(call(cx, "move", ok.clone())["record"]["feed"][1]["move"], "done");
        assert_eq!(call(cx, "effect", json!({ "id": id, "ok": false }))["record"]["effect"], false);
        let back = call(cx, "move", json!({ "id": id, "to": "doing" }));
        assert_eq!((&back["record"]["effect"], &back["record"]["closed"]), (&Value::Null, &Value::Null));
        assert_eq!(call(cx, "effect", json!({ "id": id, "ok": true }))["blocked"][0]["why"], "block.state");
        assert_eq!(call(cx, "move", json!({ "id": id, "to": "done" }))["need"], json!(["note", "photo"]));

        let free = make(cx, json!({ "title": "b" }));
        let many = call(cx, "bulk", json!({ "ids": [id, free["id"]], "to": "done", "assignee": { "name": "윤하람" }, "due": "2027-01-01" }));
        assert_eq!(many, json!({ "n": 1, "failed": [{ "id": id, "no": a["no"] }] }));
        assert_eq!(actions::call(cx, "action.bulk", &json!({ "ids": (1..=101).collect::<Vec<i64>>() })).unwrap_err().1, "error.many");
    });
}

#[test]
fn changes_are_kept_and_do_not_overwrite() {
    at_noon("2026-12-30", |cx| {
        let a = make(cx, json!({ "title": "a", "assignee": { "name": "윤하람" }, "labels": ["기계", " 기계 ", "급함"] }));
        assert_eq!(a["labels"], json!(["기계", "급함"]));
        call(cx, "save", json!({ "id": a["id"], "rev": 1, "set": { "priority": "high", "assignee": null } }));
        let h = store::history(cx.c, a["id"].as_i64().unwrap()).unwrap();
        assert_eq!((h.len(), &h[0]["old"], &h[1]["new"]), (3, &json!("윤하람"), &json!("priority.high")));
        let mine = json!({ "id": a["id"], "rev": 1, "set": { "title": "b" } });
        assert_eq!(call(cx, "save", mine.clone())["conflict"]["rev"], 2);
        let mut force = mine;
        force["force"] = json!(true);
        assert_eq!(call(cx, "save", force)["record"]["title"], "b");
    });
}
