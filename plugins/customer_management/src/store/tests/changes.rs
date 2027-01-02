//! Making, changing, linking, merging and removing.
use super::*;

#[test]
fn one_address_one_record() {
    let d = desk();
    let c = d.add("contact", json!({ "first": "유진", "email": "Yujin@dawn.example" }));
    d.go("address", json!({ "id": c, "op": "add", "value": "oh@dawn.example" }));
    let dup = |v: &str| d.go("rec.add", json!({ "kind": "contact", "v": { "email": v } }))["dup"].clone();
    assert_eq!((&dup("yujin@DAWN.example")["id"], &dup("oh@dawn.example")["trashed"]), (&json!(c), &json!(false)));
    let other = d.add("contact", json!({ "first": "다른" }));
    assert_eq!(d.go("rec.edit", json!({ "id": other, "set": { "email": "oh@dawn.example" } }))["dup"]["name"], "유진");
    d.go("rec.trash", json!({ "ids": [c] }));
    assert_eq!(dup("oh@dawn.example")["trashed"], true);
    d.add("company", json!({ "name": "새벽", "domain": "dawn.example" }));
    assert!(d.go("rec.add", json!({ "kind": "company", "v": { "name": "또", "website": "https://www.dawn.example" } }))["dup"].is_object());
}

#[test]
fn addresses_have_one_main() {
    let d = desk();
    let c = d.add("contact", json!({ "email": "a@dawn.example" }));
    let go = |op: &str, value: &str| d.go("address", json!({ "id": c, "op": op, "value": value }));
    go("add", "b@dawn.example");
    assert_eq!(go("main", "b@dawn.example")["rec"]["v"]["email"], "b@dawn.example");
    let rec = go("remove", "b@dawn.example")["rec"].clone();
    assert_eq!((&rec["v"]["email"], rec["emails"].as_array().unwrap().len()), (&json!("a@dawn.example"), 1));
    assert_eq!(go("remove", "a@dawn.example")["bad"][0]["error"], "bad.name_or_email");
    assert_eq!(go("add", "no mail")["bad"][0]["error"], "bad.email");
}

#[test]
fn refuses_values_that_do_not_fit() {
    let d = desk();
    let deal = d.add("deal", json!({ "name": "가" }));
    let bad = |set: Value| d.go("rec.edit", json!({ "id": deal, "set": set }))["bad"][0]["error"].clone();
    let cases = [
        (json!({ "amount": -1 }), "bad.amount"),
        (json!({ "amount": 9_999_900_000_001_i64 }), "bad.amount"),
        (json!({ "amount": "많이" }), "bad.number"),
        (json!({ "amount": 1.5 }), "bad.number"),
        (json!({ "prob": 101 }), "bad.percent"),
        (json!({ "close": "2027-02-30" }), "bad.date"),
        (json!({ "priority": "urgent" }), "bad.choice"),
        (json!({ "stage": 999 }), "bad.stage"),
        (json!({ "name": "  " }), "bad.empty"),
        (json!({ "name": "가".repeat(301) }), "bad.long"),
        (json!({ "weighted": 1 }), "bad.field"),
        (json!({ "nothing": {} }), "bad.field"),
        (json!({ "descr": [1] }), "bad.choice"),
    ];
    for (set, want) in cases {
        assert_eq!(bad(set.clone()), want, "{set}");
    }
    assert_eq!(d.rec(deal)["v"]["name"], "가");
    d.go("rec.edit", json!({ "id": deal, "set": { "amount": 9_999_900_000_000_i64 } }));
    assert_eq!(d.go("rec.add", json!({ "kind": "contact", "v": { "job": "대표" } }))["bad"][0]["error"], "bad.name_or_email");
    let c = d.go("rec.add", json!({ "kind": "company", "v": { "name": "가", "website": "javascript:alert(1)", "phone": "전화" } }));
    assert_eq!(c["bad"].as_array().unwrap().len(), 2);
}

#[test]
fn never_panics_on_odd_input() {
    let d = desk();
    let c = d.add("contact", json!({ "first": "가" }));
    let odd = [Value::Null, json!([]), json!("x"), json!(-1), json!(1e300), json!({ "id": c }), json!([null, "9", {}])];
    for method in READS_AND_WRITES.iter().flat_map(|m| m.iter()) {
        for v in &odd {
            for key in ["id", "ids", "kind", "v", "set", "links", "stages", "filter", "task", "all", "value", "batch", "a", "keep"] {
                let _ = local(&d.0, How::Person, method, &json!({ key: v, "kind": "deal", "type": "task", "title": "t" }));
                let _ = local(&d.0, How::Person, method, &json!({ "id": c, "ids": [c], "a": c, "b": [c], "type": "call", key: v }));
            }
        }
    }
}

const READS_AND_WRITES: [&[&str]; 2] = [crate::store::READS, crate::store::WRITES];

#[test]
fn a_value_that_changed_meanwhile_is_not_overwritten() {
    let d = desk();
    let deal = d.add("deal", json!({ "name": "가", "amount": 100 }));
    let save = |field: &str, was: Value, new: Value| d.go("rec.edit", json!({ "id": deal, "set": { field: new }, "was": { field: was } }));
    save("amount", json!(100), json!(200));
    let clash = save("amount", json!(100), json!(300))["clash"].clone();
    assert_eq!(clash, json!({ "field": "amount", "now": 200, "now_text": "200원" }));
    assert!(save("name", json!("가"), json!("나"))["clash"].is_null());
    let note = d.act("note", json!({ "body": "처음" }), &[deal]);
    d.go("act.edit", json!({ "id": note, "set": { "body": "둘째" }, "was": { "body": "처음" } }));
    let clash = d.go("act.edit", json!({ "id": note, "set": { "body": "셋째" }, "was": { "body": "처음" } }))["clash"].clone();
    assert_eq!(clash["now"], "둘째");
    let moved = d.go("deal.move", json!({ "ids": [deal], "stage": d.stage(2), "was": d.stage(1) }));
    assert_eq!(moved["clash"]["now_text"], "첫 상담");
}

#[test]
fn says_what_became_of_a_record() {
    let d = desk();
    let (a, b) = (d.add("contact", json!({ "first": "가" })), d.add("contact", json!({ "first": "나" })));
    let edit = |id: i64| d.go("rec.edit", json!({ "id": id, "set": { "first": "다" } }));
    d.go("rec.trash", json!({ "ids": [a] }));
    assert_eq!(edit(a)["gone"], "trash");
    d.go("rec.restore", json!({ "ids": [a] }));
    d.go("merge", json!({ "keep": a, "drop": b, "take": {} }));
    assert_eq!(edit(b), json!({ "gone": "merged", "into": a }));
    assert_eq!(d.go("record", json!({ "id": b })), json!({ "gone": "merged", "into": a }));
    d.go("rec.trash", json!({ "ids": [a] }));
    d.go("rec.purge", json!({ "ids": [a] }));
    assert_eq!((edit(a)["gone"].clone(), d.go("record", json!({ "id": a }))["gone"].clone()), (json!("purged"), json!("purged")));
    // An id is never given out again.
    assert!(d.add("contact", json!({ "first": "라" })) > b);
}

#[test]
fn a_stage_asks_for_its_fields() {
    let d = desk();
    let lost = d.stage(LOST);
    let deals = [d.add("deal", json!({ "name": "가" })), d.add("deal", json!({ "name": "나" }))];
    let ask = d.go("deal.move", json!({ "ids": deals, "stage": lost }));
    assert_eq!(ask, json!({ "missing": ["lost_reason"], "stage": lost }));
    assert_eq!(d.rec(deals[0])["v"]["stage"], d.stage(0));
    assert_eq!(d.go("rec.add", json!({ "kind": "deal", "v": { "name": "다", "stage": lost } }))["missing"], json!(["lost_reason"]));
    d.go("deal.move", json!({ "ids": deals, "stage": lost, "fill": { "lost_reason": "예산" } }));
    assert_eq!(d.rec(deals[1])["v"]["lost_reason"], "예산");
    d.go("stages.save", json!({ "stages": stages_with(&d, 1, json!({ "required": ["company", "amount"] })) }));
    let co = d.add("company", json!({ "name": "새벽" }));
    let deal = d.add_to("deal", json!({ "name": "라" }), &[co]);
    assert_eq!(d.go("rec.edit", json!({ "id": deal, "set": { "stage": d.stage(1) } }))["missing"], json!(["amount"]));
    assert!(d.go("rec.edit", json!({ "id": deal, "set": { "stage": d.stage(1), "amount": 0 } }))["rec"].is_object());
    assert!(
        d.go("rec.add", json!({ "kind": "deal", "v": { "name": "마", "stage": d.stage(1), "amount": 1 }, "new_company": "처음 상사" }))["id"]
            .is_i64()
    );
    assert!(d.go("rec.add", json!({ "kind": "deal", "v": { "name": "바", "stage": d.stage(1) }, "incomplete": true }))["id"].is_i64());
}

/// The stages as they are, with one of them changed.
fn stages_with(d: &Desk, n: usize, change: Value) -> Value {
    let mut all = d.go("boot", json!({}))["stages"].clone();
    change.as_object().unwrap().iter().for_each(|(k, v)| all[n][k] = v.clone());
    all
}

#[test]
fn stages_are_added_and_removed() {
    let d = desk();
    let mut all = d.go("boot", json!({}))["stages"].as_array().unwrap().clone();
    let gone = all.remove(1);
    all.insert(0, json!({ "name": "소개", "prob": 5, "color": 8 }));
    let saved = d.go("stages.save", json!({ "stages": all }))["stages"].clone();
    assert_eq!(names(&saved), ["소개", "첫 상담", "제안", "협의", "계약 검토", "성사", "실패"]);
    let deal = d.add("deal", json!({ "name": "가", "stage": saved[2]["id"] }));
    d.go("rec.trash", json!({ "ids": [deal] }));
    let mut fewer = saved.as_array().unwrap().clone();
    fewer.remove(2);
    assert_eq!(d.go("stages.save", json!({ "stages": fewer }))["blocked"], json!({ "id": saved[2]["id"], "name": "제안", "n": 1 }));
    let error = |v: Value| d.go("stages.save", json!({ "stages": v }))["bad"][0]["error"].clone();
    assert_eq!(error(json!([saved[5], saved[6]])), "bad.stage_count");
    assert_eq!(error(stages_with(&d, 0, json!({ "name": " " }))), "bad.empty");
    assert_eq!(error(stages_with(&d, 0, json!({ "prob": 101 }))), "bad.percent");
    assert_eq!(error(stages_with(&d, 0, json!({ "id": gone["id"] }))), "bad.stage");
    let won = d.go("stages.save", json!({ "stages": stages_with(&d, 5, json!({ "name": "계약", "prob": 10 })) }))["stages"][5].clone();
    assert_eq!((&won["name"], &won["prob"]), (&json!("계약"), &json!(100)));
    d.go("stage.fold", json!({ "id": won["id"], "on": true }));
    assert_eq!(d.go("boot", json!({}))["stages"][5]["folded"], true);
}

#[test]
fn cards_go_where_they_are_put() {
    let d = desk();
    let [a, b, c] = ["가", "나", "다"].map(|n| d.add("deal", json!({ "name": n })));
    let order = |n: usize| names(&d.go("board", json!({}))["lanes"][n]["cards"]).join("");
    assert_eq!(order(0), "다나가");
    d.go("deal.move", json!({ "ids": [c], "stage": d.stage(0), "before": a }));
    assert_eq!(order(0), "나다가");
    d.go("deal.move", json!({ "ids": [c, b], "stage": d.stage(0), "before": null }));
    assert_eq!(order(0), "가다나");
    d.go("deal.move", json!({ "ids": [a], "stage": d.stage(1) }));
    d.go("deal.move", json!({ "ids": [b, c], "stage": d.stage(1), "before": a }));
    assert_eq!((order(0), order(1)), (String::new(), "나다가".into()));
    for _ in 0..60 {
        d.go("deal.move", json!({ "ids": [a], "stage": d.stage(1), "before": c }));
        d.go("deal.move", json!({ "ids": [b], "stage": d.stage(1), "before": c }));
    }
    assert_eq!(order(1), "가나다");
}

#[test]
fn the_first_company_is_the_primary_one() {
    let d = desk();
    let [x, y] = ["가", "나"].map(|n| d.add("company", json!({ "name": n })));
    let c = d.add_to("contact", json!({ "first": "유진" }), &[x, y]);
    let main = |d: &Desk| d.rec(c)["primary"]["name"].clone();
    assert_eq!(main(&d), "가");
    d.go("link.main", json!({ "id": c, "company": y }));
    assert_eq!(main(&d), "나");
    d.go("link", json!({ "a": c, "b": [y], "on": false }));
    assert_eq!((main(&d), d.go("record", json!({ "id": x }))["ties"]["contact"][0]["id"].clone()), (json!("가"), json!(c)));
    d.go("rec.trash", json!({ "ids": [x] }));
    assert_eq!(main(&d), Value::Null);
    d.go("rec.restore", json!({ "ids": [x] }));
    assert_eq!(main(&d), "가");
    assert_eq!(d.fails("link", json!({ "a": x, "b": [y], "on": true })), "error.same_kind");
}

#[test]
fn a_work_email_finds_the_company() {
    let d = desk();
    let co = d.add("company", json!({ "name": "새벽", "website": "www.dawn.example/kr" }));
    d.add("company", json!({ "name": "메일 회사", "domain": "naver.com" }));
    let company = |email: &str| d.rec(d.add("contact", json!({ "email": email })))["primary"]["id"].clone();
    assert_eq!((company("a@dawn.example"), company("b@naver.com"), company("c@noeul.example")), (json!(co), Value::Null, Value::Null));
    d.go("settings.save", json!({ "auto_link": false }));
    assert_eq!(company("d@dawn.example"), Value::Null);
    use crate::store::check::is_open_mail;
    assert!(["yahoo.co.jp", "web.de", "me.com", "uol.com.br"].iter().all(|m| is_open_mail(m)));
    assert!(["me.dawn.example", "live-music.example", "gmail.example"].iter().all(|m| !is_open_mail(m)));
}

#[test]
fn a_new_deal_can_take_recent_activities() {
    let d = desk();
    let c = d.add("contact", json!({ "first": "가" }));
    let near = d.act("call", json!({ "body": "x", "at": at("2026-12-01", "10:00") }), &[c]);
    let far = d.act("call", json!({ "body": "x", "at": at("2026-11-20", "10:00") }), &[c]);
    let task = d.act("task", json!({ "title": "x" }), &[c]);
    let deal = id(&d.go("rec.add", json!({ "kind": "deal", "v": { "name": "거래" }, "links": [c], "recent": true })));
    assert_eq!([near, far, task].map(|a| d.act_of(deal, a).is_null()), [false, true, true]);
}

#[test]
fn many_at_once() {
    let d = desk();
    let ids = ["가", "나", "다"].map(|n| d.add("deal", json!({ "name": n })));
    let all = json!({ "kind": "deal", "q": "", "filter": {} });
    assert_eq!(d.go("rec.bulk", json!({ "all": all, "field": "priority", "value": "high" }))["n"], 3);
    assert_eq!(d.go("rec.bulk", json!({ "ids": ids, "field": "name", "value": "x" }))["bad"][0]["error"], "bad.field");
    assert_eq!(d.go("rec.bulk", json!({ "ids": ids, "field": "stage", "value": d.stage(LOST) }))["missing"], json!(["lost_reason"]));
    let moved = d.go("rec.bulk", json!({ "ids": ids, "field": "stage", "value": d.stage(1) }));
    assert_eq!((&moved["n"], &d.go("board", json!({}))["lanes"][1]["count"]), (&json!(3), &json!(3)));
    let tasks = d.go("act.bulk", json!({ "ids": ids, "task": { "title": "전화하기", "due": "2027-01-02" } }));
    assert_eq!((&tasks["n"], &d.go("tasks", json!({ "tab": "coming" }))["rows"][0]["task_type"]), (&json!(3), &json!("call")));
}

#[test]
fn history_goes_back() {
    let d = desk();
    let deal = d.add("deal", json!({ "name": "가", "amount": 30_000_000 }));
    d.by(How::Ai, "rec.edit", json!({ "id": deal, "set": { "amount": 32_000_000 } }));
    let line = d.go("history", json!({ "id": deal, "field": "amount" }))["rows"][0].clone();
    assert_eq!((&line["old_text"], &line["new_text"], &line["how"]), (&json!("30,000,000원"), &json!("32,000,000원"), &json!("ai")));
    assert_eq!(d.go("rec.revert", json!({ "history": line["id"] }))["rec"]["v"]["amount"], 30_000_000);
    assert_eq!(d.go("history", json!({ "id": deal }))["rows"].as_array().unwrap().len(), 2);
}

#[test]
fn duplicates_and_why() {
    let d = desk();
    let co = d.add("company", json!({ "name": "(주)한빛상사" }));
    d.add("company", json!({ "name": "한빛 상사", "phone": "02-0000-1234" }));
    d.add("company", json!({ "name": "주식회사 새벽" }));
    d.add("company", json!({ "name": "새벽상사" }));
    let pairs = |kind: &str| d.go("dups", json!({ "kind": kind }))["pairs"].clone();
    assert_eq!(
        (pairs("company").as_array().unwrap().len(), &pairs("company")[0]["a"]["name"], &pairs("company")[0]["why"]),
        (1, &json!("한빛 상사"), &json!(["name"]))
    );
    let add = |v: Value, links: &[i64]| d.add_to("contact", v, links);
    let a = add(json!({ "last": "문", "first": "태오", "phone": "010-0000-1234" }), &[co]);
    add(json!({ "first": "다른", "mobile": "+82 10 0000 1234" }), &[]);
    let same = add(json!({ "last": "문", "first": "태오" }), &[co]);
    add(json!({ "last": "문", "first": "태오", "email": "teo@noeul.example" }), &[]);
    let why: Vec<Value> = pairs("contact").as_array().unwrap().iter().map(|p| p["why"].clone()).collect();
    assert_eq!(why.len(), 2, "{why:?}");
    assert!(why.contains(&json!(["phone"])) && why.contains(&json!(["name", "company"])));
    d.go("not_same", json!({ "a": same, "b": a }));
    assert_eq!(pairs("contact").as_array().unwrap().len(), 1);
}

#[test]
fn merging_keeps_everything() {
    let d = desk();
    let [x, y] = ["가", "나"].map(|n| d.add("company", json!({ "name": n })));
    let old = d.add_to("contact", json!({ "last": "문", "first": "태오", "email": "teo@a.example", "lifecycle": "customer", "job": "팀장" }), &[y]);
    clock("2026-12-31", "10:00");
    let keep = d.add_to("contact", json!({ "last": "문", "email": "teo@b.example", "job": "부장", "lifecycle": "lead" }), &[x]);
    let deal = d.add_to("deal", json!({ "name": "거래" }), &[old]);
    d.go("rec.edit", json!({ "id": keep, "set": { "lifecycle": "lead" } }));
    let both = d.act("call", json!({ "body": "x" }), &[old, keep]);
    let task = d.act("task", json!({ "title": "x" }), &[old]);
    assert_eq!(d.go("merge", json!({ "keep": keep, "drop": old, "take": { "lifecycle": "drop" } })), json!({ "id": keep }));
    let got = d.go("record", json!({ "id": keep }));
    let rec = &got["rec"];
    assert_eq!((&rec["v"]["first"], &rec["v"]["job"], &rec["v"]["lifecycle"]), (&json!("태오"), &json!("부장"), &json!("customer")));
    assert_eq!((&rec["v"]["email"], rec["emails"].as_array().unwrap().len()), (&json!("teo@b.example"), 2));
    assert_eq!((&rec["created_at"], &rec["primary"]["id"]), (&json!(at("2026-12-30", "10:00")), &json!(x)));
    assert_eq!((got["ties"]["company"].as_array().unwrap().len(), &got["ties"]["deal"][0]["id"], &got["total"]), (2, &json!(deal), &json!(2)));
    assert!([both, task].iter().all(|a| d.act_of(keep, *a)["links"].as_array().unwrap().len() == 1));
    assert_eq!(d.go("trash", json!({}))["rows"], json!([]));
    assert_eq!(d.fails("merge", json!({ "keep": keep, "drop": x, "take": {} })), "error.merge_kind");
}

#[test]
fn the_trash_empties_itself() {
    let d = desk();
    let co = d.add("company", json!({ "name": "가" }));
    let c = d.add_to("contact", json!({ "first": "나", "email": "a@a.example" }), &[co]);
    let note = d.act("note", json!({ "body": "x" }), &[c]);
    let task = d.act("task", json!({ "title": "x" }), &[c]);
    d.go("rec.trash", json!({ "ids": [c] }));
    assert_eq!(d.go("tasks", json!({ "tab": "all" }))["counts"]["all"], 0);
    assert_eq!(d.go("record", json!({ "id": co }))["ties"]["contact"], json!([]));
    clock("2027-01-09", "10:00");
    assert_eq!(d.go("trash", json!({}))["rows"][0]["left_days"], 80);
    d.go("rec.restore", json!({ "ids": [c] }));
    assert!(d.act_of(c, note)["body"] == "x" && d.go("tasks", json!({ "tab": "all" }))["rows"][0]["id"] == task);
    d.go("rec.trash", json!({ "ids": [c] }));
    let new = d.add("contact", json!({ "first": "새" }));
    d.go("act.trash", json!({ "ids": [d.act("note", json!({ "body": "y" }), &[new])] }));
    clock("2027-04-08", "10:00");
    d.go("boot", json!({}));
    assert_eq!(d.go("trash", json!({}))["rows"].as_array().unwrap().len(), 2);
    clock("2027-04-10", "10:01");
    assert_eq!(d.go("boot", json!({}))["counts"]["trash"], 0);
    assert_eq!(d.go("record", json!({ "id": c }))["gone"], "purged");
}

#[test]
fn restoring_meets_a_new_owner_of_the_address() {
    let d = desk();
    let c = d.add("contact", json!({ "email": "a@a.example" }));
    let e = d.add("contact", json!({ "first": "가" }));
    d.go("rec.trash", json!({ "ids": [c] }));
    assert_eq!(d.go("rec.edit", json!({ "id": e, "set": { "email": "a@a.example" } }))["dup"]["trashed"], true);
    assert_eq!(d.go("rec.restore", json!({ "ids": [c] })), json!({ "n": 1 }));
}

#[test]
fn activities_need_something_to_say() {
    let d = desk();
    let error = |a: Value| d.go("act.add", a)["bad"][0].clone();
    assert_eq!(error(json!({ "type": "note", "body": " " }))["error"], "bad.empty");
    assert_eq!(error(json!({ "type": "call" }))["field"], "body");
    assert_eq!(error(json!({ "type": "task", "title": "x", "repeat": { "every": 366, "unit": "day" }, "due": "2027-01-01" }))["error"], "bad.repeat");
    assert_eq!(error(json!({ "type": "meeting", "at": 1000, "end_at": 10 }))["field"], "end_at");
    assert_eq!(error(json!({ "type": "note", "body": "x", "outcome": "busy" }))["error"], "bad.field");
    assert_eq!(error(json!({ "type": "note", "body": "가".repeat(20_001) }))["error"], "bad.long");
    let c = d.add("contact", json!({ "first": "가" }));
    let meeting = d.act("meeting", json!({ "body": "x", "at": at("2027-01-05", "14:00") }), &[c]);
    let act = d.go("act.edit", json!({ "id": meeting, "set": { "at": at("2027-01-06", "09:00"), "people": [c] } }))["act"].clone();
    assert_eq!((&act["end_at"], &act["people"][0]["id"]), (&json!(at("2027-01-06", "10:00")), &json!(c)));
    let auto = d.go("activities", json!({ "id": c }))["rows"].as_array().unwrap().iter().find(|a| a["type"] == "auto").map(id).unwrap();
    assert_eq!(d.fails("act.trash", json!({ "ids": [auto] })), "error.auto_line");
}

#[test]
fn files_stay_in_the_data_folder() {
    let d = desk();
    let c = d.add("contact", json!({ "first": "가" }));
    let put =
        |name: &str, part: i64, data: &str| json!({ "key": "k-1", "name": name, "size": 5, "part": part, "parts": 2, "data": data, "record": c });
    assert_eq!(d.go("file.put", put("../../a:b.txt", 0, "d29y")), json!({}));
    let file = d.go("file.put", put("../../a:b.txt", 1, "ZHM="))["file"].clone();
    assert_eq!((&file["name"], &file["size"]), (&json!("a_b.txt"), &json!(5)));
    let data = d.0.env().data;
    let out = d.go("file.out", json!({ "id": file["id"] }))["file"].as_str().unwrap().to_string();
    assert_eq!((out.as_str(), std::fs::read_to_string(data.join(&out)).unwrap()), (format!("out/{}/a_b.txt", file["id"]).as_str(), "words".into()));
    assert_eq!(
        d.fails("file.put", json!({ "key": "k", "name": "x", "size": 20 * 1024 * 1024 + 1, "part": 0, "parts": 1, "data": "" })),
        "error.file_big"
    );
    assert_eq!(d.fails("file.put", json!({ "key": "k", "name": "x", "size": 9, "part": 0, "parts": 1, "data": "aGVs" })), "error.file_broken");
    std::fs::write(data.join("dropped.txt"), "x").unwrap();
    for wrong in ["../x", "/etc/hosts", "test.sqlite", "files/../test.sqlite", "none.txt"] {
        assert_eq!(d.fails("file.take", json!({ "paths": [wrong], "record": c })), "error.file_broken", "{wrong}");
    }
    assert_eq!(d.go("file.take", json!({ "paths": ["dropped.txt"], "record": c }))["files"][0]["name"], "dropped.txt");
    let files = || std::fs::read_dir(data.join("files")).unwrap().count();
    assert_eq!((files(), d.go("record", json!({ "id": c }))["files"].as_array().unwrap().len()), (2, 2));
    d.go("file.trash", json!({ "ids": [file["id"]] }));
    d.go("file.purge", json!({ "ids": [file["id"]] }));
    assert_eq!(files(), 1);
    d.go("rec.trash", json!({ "ids": [c] }));
    d.go("rec.purge", json!({ "ids": [c] }));
    assert_eq!(files(), 0);
}

#[test]
fn fifty_files_for_each_record() {
    let d = desk();
    let c = d.add("contact", json!({ "first": "가" }));
    let put = |on: Value| {
        local(&d.0, How::Person, "file.put", &json!({ "key": "k", "name": "x", "size": 1, "part": 0, "parts": 1, "data": "eA==", "record": on }))
    };
    (0..50).for_each(|_| drop(put(json!(c)).unwrap()));
    assert_eq!(put(json!(c)).unwrap_err().1, "error.file_many");
    let loose = put(Value::Null).unwrap()["file"]["id"].clone();
    assert_eq!(d.fails("act.add", json!({ "type": "note", "body": "x", "links": [c], "files": [loose] })), "error.file_many");
    assert_eq!(d.go("file.purge", json!({ "ids": [loose] }))["n"], 1);
    let loose = put(Value::Null).unwrap()["file"]["id"].clone();
    let other = d.add("contact", json!({ "first": "나" }));
    let note = d.act("note", json!({ "body": "x", "files": [loose] }), &[other]);
    assert_eq!(d.act_of(other, note)["files"][0]["id"], loose);
    assert_eq!(d.go("file.purge", json!({ "ids": [loose] }))["n"], 0);
    put(Value::Null).unwrap();
    clock("2027-01-01", "10:00");
    d.go("boot", json!({}));
    assert_eq!(std::fs::read_dir(d.0.env().data.join("files")).unwrap().count(), 51);
    d.go("rec.trash", json!({ "ids": [c] }));
    assert_eq!(d.go("act.add", json!({ "type": "note", "body": "x", "links": [other, c] }))["gone"], "trash");
}

#[test]
fn another_currency_keeps_the_numbers() {
    let d = desk();
    let deal = d.add("deal", json!({ "name": "가", "amount": 1_235 }));
    let amount = |d: &Desk| d.rec(deal)["v"]["amount"].clone();
    d.go("settings.save", json!({ "currency": "USD", "me": "나" }));
    assert_eq!(amount(&d), 123_500);
    d.go("rec.edit", json!({ "id": deal, "set": { "amount": 123_450 } }));
    d.go("settings.save", json!({ "currency": "JPY" }));
    assert_eq!(amount(&d), 1_235);
    let line = d.go("history", json!({ "id": deal, "field": "amount" }))["rows"][0].clone();
    assert_eq!((&line["old_text"], &line["new"]), (&json!("1,235엔"), &json!(1_235)));
    let boot = d.go("boot", json!({}));
    assert_eq!((&boot["settings"]["me"], &boot["owners"][0]["name"]), (&json!("나"), &json!("나")));
    assert_eq!(d.rec(d.add("deal", json!({ "name": "나" })))["v"]["owner"], "나");
    assert_eq!(d.go("owner.remove", json!({ "name": "나" }))["owners"], json!([]));
}

#[test]
fn an_answer_grows_old_with_a_new_activity() {
    use crate::store::{answer, keep_answer};
    let d = desk();
    let c = d.add("contact", json!({ "first": "가" }));
    let db = d.0.db().unwrap();
    assert!(answer(&db, c, "summary").unwrap().is_none());
    keep_answer(&db, c, "summary", &json!({ "by": "model", "says": [] }), 7).unwrap();
    assert_eq!(d.go("record", json!({ "id": c }))["summary"], json!({ "by": "model", "says": [], "at": 7, "stale": false }));
    let note = d.act("note", json!({ "body": "x" }), &[c]);
    assert_eq!(d.go("record", json!({ "id": c }))["summary"]["stale"], true);
    d.go("act.trash", json!({ "ids": [note] }));
    assert_eq!(d.go("record", json!({ "id": c }))["summary"]["stale"], false);
}

#[test]
fn values_read_as_on_the_screen() {
    use crate::store::{similar, value_text};
    let d = desk();
    let db = d.0.db().unwrap();
    let c = d.add("contact", json!({ "last": "오", "first": "유진", "phone": "010-0000-2201" }));
    let cx = crate::cx::Cx::new(&d.0, How::Person);
    let text = |field: &str, v: Value| value_text(&cx, &db, "deal", field, &v);
    assert_eq!(text("amount", json!(1_234_567)), "1,234,567원");
    assert_eq!(
        [text("close", json!("2026-12-31")), text("close", json!("2026-12-01")), text("close", json!("2027-01-09"))],
        ["내일", "12월 1일", "1월 9일"]
    );
    assert_eq!(
        [text("priority", json!("high")), text("stage", json!(d.stage(2))), text("prob", json!(40)), text("owner", Value::Null)],
        ["높음", "제안", "40%", "--"]
    );
    for v in [json!({ "last": "오", "first": "유진" }), json!({ "name": "유진" }), json!({ "phone": "+82 10 0000 2201" })] {
        assert_eq!(similar(&cx, &db, "contact", &v).unwrap()[0]["id"], c, "{v}");
    }
    assert!(similar(&cx, &db, "contact", &json!({ "name": "문태오" })).unwrap().is_empty());
}

#[test]
fn an_empty_text_is_the_same_as_none() {
    let d = desk();
    let deal = d.add("deal", json!({ "name": "가" }));
    let task = d.act("task", json!({ "title": "전화" }), &[deal]);
    let got = d.go("act.edit", json!({ "id": task, "set": { "body": "메모 추가" }, "was": { "body": null } }));
    assert_eq!(got["act"]["body"], "메모 추가");
    let clash = d.go("act.edit", json!({ "id": task, "set": { "body": "다른 메모" }, "was": { "body": null } }));
    assert_eq!(clash["clash"]["now"], "메모 추가");
}

#[test]
fn what_the_person_empties_stays_empty() {
    let d = desk();
    d.go("settings.save", json!({ "me": "이서준" }));
    let deal = d.add("deal", json!({ "name": "가", "close": null, "owner": null }));
    assert_eq!((&d.rec(deal)["v"]["close"], &d.rec(deal)["v"]["owner"]), (&Value::Null, &Value::Null));
}
