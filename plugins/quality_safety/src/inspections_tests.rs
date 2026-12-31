use crate::app::This;
use crate::store::{self, Cx, Rec};
use crate::{actions, checklists, clock, form, inspections, ready};
use plugin_kit::App;
use plugin_kit::serde_json::{Value, json};

/// Noon of a day, on the clock of this computer.
pub fn noon(day: &str) -> i64 {
    clock::typed(&format!("{day}T12:00")).unwrap()
}

pub fn at_noon(day: &str, work: impl FnOnce(&mut Cx)) {
    let app = App::test(This, env!("CARGO_MANIFEST_DIR"), "ko");
    let (c, env) = (app.db().unwrap(), app.env());
    store::put_prefs(&c, &json!({ "me": { "name": "박서진" } })).unwrap();
    work(&mut Cx { c: &c, env: &env, who: "박서진".into(), now: noon(day) });
}

const PNG: &[u8] = b"\x89PNG0";

fn call(cx: &Cx, method: &str, args: Value) -> Value {
    inspections::call(cx, &format!("inspection.{method}"), &args).unwrap()
}

fn fails(cx: &Cx, method: &str, args: Value) -> String {
    inspections::call(cx, &format!("inspection.{method}"), &args).unwrap_err().1
}

fn why(v: &Value) -> &str {
    v["blocked"][0]["why"].as_str().unwrap_or("not blocked")
}

fn choice(id: &str) -> Value {
    json!({ "id": id, "ask": id, "type": "choice", "must": true, "options": [{ "id": "y", "text": "예", "score": 1 }, { "id": "n", "text": "아니요", "flag": true }] })
}

fn size(samples: i64) -> Value {
    json!({ "id": "m", "ask": "지름", "type": "measure", "must": true, "help": "다시 조여요", "samples": samples,
        "spec": { "unit": "mm", "min": 9.5, "low": 9.8, "target": 10, "high": 10.2, "max": 10.5 } })
}

fn list(cx: &Cx, approval: bool, items: Value) -> i64 {
    let args = json!({ "title": "틀", "form": { "approval": approval, "pages": [{ "sections": [{ "items": items }] }] } });
    checklists::call(cx, "checklist.save", &args).unwrap()["record"]["id"].as_i64().unwrap()
}

fn begin(cx: &Cx, checklist: i64) -> i64 {
    call(cx, "start", json!({ "checklist": checklist }))["record"]["id"].as_i64().unwrap()
}

fn say(cx: &Cx, id: i64, item: &str, set: Value) -> Value {
    call(cx, "answer", json!({ "id": id, "item": item, "set": set }))["record"].clone()
}

fn rec(cx: &Cx, id: i64) -> Rec {
    store::get(cx.c, "inspection", id).unwrap()
}

#[test]
fn starts_answers_takes_back_and_finishes() {
    at_noon("2026-12-30", |cx| {
        let id = begin(cx, list(cx, false, json!([choice("a"), choice("b")])));
        let r = inspections::detail(cx, &json!({ "id": id })).unwrap();
        assert_eq!((&r["title"], &r["doc_no"], &r["inspector"]["name"]), (&json!("틀 · 2026-12-30"), &json!("INS-0001"), &json!("박서진")));
        let r = say(cx, id, "a", json!({ "value": "y" }));
        assert_eq!((&r["score"]["pct"], &r["done"], &r["total"]), (&json!(50), &json!(1), &json!(2)));
        assert_eq!(say(cx, id, "a", json!({ "value": null }))["score"]["got"], 0);
        let b = call(cx, "finish", json!({ "id": id }));
        assert_eq!((why(&b), &b["blocked"][0]["vars"]["n"], &b["missing"][0]["why"]), ("block.items", &json!(2), &json!("answer")));
        say(cx, id, "a", json!({ "value": "n", "note": "\n덮개 없음\n둘째 줄" }));
        say(cx, id, "b", json!({ "value": "n" }));
        let old = rec(cx, id).rev - 1;
        assert!(call(cx, "finish", json!({ "id": id, "rev": old, "force": true }))["conflict"].is_object());
        let done = call(cx, "finish", json!({ "id": id, "rev": old + 1 }));
        let f = &done["flags"];
        assert_eq!((&f[0]["title"], &f[0]["priority"], &f[0]["due"], &f[1]["title"]), (&json!("덮개 없음"), &json!("medium"), &json!("2027-01-06"), &json!("b")));
        assert_eq!(why(&call(cx, "answer", json!({ "id": id, "item": "a", "set": { "value": "y" } }))), "block.state");

        let all = json!({ "id": id, "make": [{ "item": "a", "title": "덮개 달기", "priority": "high" }], "skip": ["b"] });
        let made = call(cx, "decide", all.clone());
        assert_eq!((&made["made"][0]["no"], &made["record"]["undecided"], &made["record"]["actions"][0]["due"]), (&json!("AC-0001"), &json!([]), &json!("2027-01-02")));
        assert_eq!(call(cx, "decide", all)["made"], json!([]));
        call(cx, "reopen", json!({ "id": id }));
        assert_eq!(say(cx, id, "b", json!({ "value": "y" }))["answers"]["b"]["skipped"], false);
        let h = store::history(cx.c, id).unwrap();
        assert_eq!((&h[0]["field"], &h[0]["old"], &h[0]["new"]), (&json!("b"), &json!("아니요"), &json!("예")));
    });
}

#[test]
fn a_value_outside_the_limits_goes_step_by_step() {
    at_noon("2026-12-30", |cx| {
        let id = begin(cx, list(cx, false, json!([size(2)])));
        let read = |cx: &Cx, more: Value| {
            let mut args = json!({ "id": id, "item": "m", "sample": 1 });
            more.as_object().unwrap().iter().for_each(|(k, v)| args[k] = v.clone());
            call(cx, "measure", args)
        };
        let bad = read(cx, json!({ "value": 10.6 }));
        assert_eq!((&bad["record"]["measured"]["m"]["verdict"], &bad["record"]["flagged"]), (&json!("critical"), &json!(["m"])));
        assert_eq!(why(&read(cx, json!({ "value": 10 }))), "need.seen");
        let source = json!({ "title": "척", "source": { "kind": "inspection", "id": id, "item": "m" } });
        assert_eq!(why(&actions::call(cx, "action.save", &json!({ "set": source.clone() })).unwrap()), "need.seen");
        say(cx, id, "m", json!({ "seen": true }));
        assert_eq!(why(&read(cx, json!({ "value": 10 }))), "need.note");
        say(cx, id, "m", json!({ "note": "척이 풀림" }));
        assert_eq!(why(&read(cx, json!({ "skip": "바쁨" }))), "block.state");
        let again = read(cx, json!({ "value": 10.3 }));
        assert_eq!(again["record"]["answers"]["m"]["seen"], Value::Null);
        say(cx, id, "m", json!({ "seen": true }));
        let good = read(cx, json!({ "value": 10.1 }));
        assert_eq!((&good["record"]["flagged"], good["record"]["answers"]["m"]["readings"].as_array().unwrap().len()), (&json!([]), 3));
        assert_eq!(fails(cx, "measure", json!({ "id": id, "item": "m", "sample": 3, "value": 1 })), "error.invalid");
        assert_eq!(fails(cx, "measure", json!({ "id": id, "item": "m", "sample": 2, "value": "10,1" })), "error.number");
        assert_eq!(fails(cx, "measure", json!({ "id": id, "item": "m", "sample": 2, "skip": " " })), "error.required");
        assert_eq!(why(&call(cx, "finish", json!({ "id": id }))), "block.items");
        read(cx, json!({ "sample": 2, "skip": "시료가 없음" }));
        assert_eq!(call(cx, "finish", json!({ "id": id }))["record"]["status"], "done");

        let next = begin(cx, rec(cx, id).data["checklist"]["id"].as_i64().unwrap());
        let r = inspections::detail(cx, &json!({ "id": next })).unwrap();
        assert_eq!(r["previous"]["m"]["shown"], "10.1 mm");
    });
}

#[test]
fn a_reading_is_corrected_for_fifteen_minutes() {
    at_noon("2026-12-30", |cx| {
        let id = begin(cx, list(cx, false, json!([size(1)])));
        let r = call(cx, "measure", json!({ "id": id, "item": "m", "sample": 1, "value": 10.1 }));
        let reading = r["record"]["answers"]["m"]["readings"][0]["id"].clone();
        let fix = |cx: &Cx, v: f64| call(cx, "measure", json!({ "id": id, "item": "m", "sample": 1, "reading": reading, "value": v }));
        cx.now += 15 * clock::MINUTE;
        assert_eq!(fix(cx, 10.2)["record"]["measured"]["m"]["verdict"], "in");
        cx.now += 1;
        assert_eq!(why(&fix(cx, 10.0)), "block.reading_locked");
        let r = inspections::detail(cx, &json!({ "id": id })).unwrap();
        assert_eq!(r["answers"]["m"]["readings"][0]["editable"], false);
    });
}

#[test]
fn approval_is_signed_sent_back_and_undone() {
    at_noon("2026-12-30", |cx| {
        let id = begin(cx, list(cx, true, json!([choice("a")])));
        say(cx, id, "a", json!({ "value": "y" }));
        assert_eq!(call(cx, "finish", json!({ "id": id }))["record"]["status"], "approval");
        assert_eq!(fails(cx, "sendback", json!({ "id": id, "why": "" })), "error.required");
        let back = call(cx, "sendback", json!({ "id": id, "why": "사진이 없어요" }));
        assert_eq!((&back["record"]["status"], &back["record"]["sent_back"]["why"]), (&json!("open"), &json!("사진이 없어요")));
        call(cx, "finish", json!({ "id": id }));
        let ok = |sign: &str, date: &str| json!({ "id": id, "by": { "name": "정예린" }, "date": date, "sign": sign });
        assert_eq!(fails(cx, "approve", ok("none", "2026-12-30")), "error.sign");
        assert_eq!(fails(cx, "approve", ok("none", "2026-12-31")), "error.future");
        let sign = store::put_file(cx, "sign", "s", PNG).unwrap();
        let r = call(cx, "approve", ok(&sign, "2026-12-30"));
        assert_eq!((&r["record"]["status"], &r["record"]["approval"]["name"]), (&json!("done"), &json!("정예린")));
        let r = call(cx, "reopen", json!({ "id": id }));
        assert_eq!((&r["record"]["status"], &r["record"]["approval"]), (&json!("open"), &Value::Null));
    });
}

#[test]
fn a_copy_leaves_proof_behind_and_open_actions_come_back() {
    at_noon("2026-12-30", |cx| {
        let sign = json!({ "id": "s", "ask": "서명", "type": "signature", "must": true });
        let checklist = list(cx, false, json!([choice("a"), size(1), sign]));
        let id = begin(cx, checklist);
        call(cx, "edit", json!({ "id": id, "set": { "place": "창고" } }));
        assert_eq!(fails(cx, "answer", json!({ "id": id, "item": "s", "set": { "value": { "file": "", "name": "박서진" } } })), "error.sign");
        let (file, photo) = (store::put_file(cx, "sign", "s", PNG).unwrap(), store::put_file(cx, "photo", "p", PNG).unwrap());
        say(cx, id, "s", json!({ "value": { "file": file, "name": "박서진" } }));
        say(cx, id, "a", json!({ "value": "n", "photos": [photo] }));
        call(cx, "measure", json!({ "id": id, "item": "m", "sample": 1, "value": 10 }));
        call(cx, "decide", json!({ "id": id, "make": [{ "item": "a", "title": "치우기" }] }));

        cx.now += clock::DAY;
        let c = call(cx, "copy", json!({ "id": id }))["record"].clone();
        let a = &c["answers"];
        assert_eq!((&c["title"], &c["doc_no"], &a["a"]["value"], &a["s"]["value"]), (&json!("틀 · 창고 · 2026-12-31"), &json!("INS-0002"), &json!("n"), &Value::Null));
        assert_eq!((&a["a"]["actions"], &a["m"]["readings"][0]["value"], &a["m"]["readings"][0]["at"]), (&json!([]), &json!(10), &Value::Null));
        assert_eq!(c["older"]["a"][0]["no"], "AC-0001");
        let copy = c["id"].as_i64().unwrap();
        let linked = call(cx, "decide", json!({ "id": copy, "link": [{ "item": "a", "action": c["older"]["a"][0]["id"] }] }));
        assert_eq!((&linked["record"]["older"], &linked["record"]["undecided"], &linked["made"]), (&json!({}), &json!([]), &json!([])));
        let moved = call(cx, "edit", json!({ "id": copy, "set": { "place": "정비동" } }));
        assert_eq!(moved["record"]["older"], json!({}));

        call(cx, "delete", json!({ "ids": [id] }));
        let action = actions::list(cx, &json!({})).unwrap()["rows"][0].clone();
        assert_eq!(action["source"], json!({ "kind": "inspection", "id": null, "gone": true }));
        assert!(store::file(cx.c, &photo).unwrap().is_some() && store::file(cx.c, &file).unwrap().is_none());
    });
}

#[test]
fn a_gate_is_passed_with_a_reason() {
    at_noon("2026-12-30", |cx| {
        let form = json!({ "pages": [{ "sections": [{ "id": "one", "gate": true, "items": [choice("a")] }, { "items": [choice("b")] }] }] });
        let l = checklists::call(cx, "checklist.save", &json!({ "title": "틀", "form": form })).unwrap()["record"]["id"].as_i64().unwrap();
        let id = begin(cx, l);
        say(cx, id, "a", json!({ "value": "n" }));
        assert_eq!(why(&call(cx, "answer", json!({ "id": id, "item": "b", "set": { "value": "y" } }))), "block.locked");
        assert_eq!(fails(cx, "pass", json!({ "id": id, "section": "one", "why": "" })), "error.required");
        assert_eq!(call(cx, "pass", json!({ "id": id, "section": "one", "why": "감시자를 더 세움" }))["record"]["locked"], json!([]));
        assert_eq!(say(cx, id, "b", json!({ "value": "y" }))["done"], 2);
    });
}

#[test]
fn an_inspection_keeps_the_checklist_it_began_with() {
    at_noon("2026-12-30", |cx| {
        let l = list(cx, false, json!([choice("a")]));
        let id = begin(cx, l);
        let more = json!({ "id": l, "rev": 1, "title": "틀", "form": { "pages": [{ "sections": [{ "items": [choice("a"), choice("b")] }] }] } });
        assert_eq!(checklists::call(cx, "checklist.save", &more).unwrap()["record"]["used"], 1);
        assert!(checklists::call(cx, "checklist.save", &more).unwrap()["conflict"].is_object());
        checklists::call(cx, "checklist.delete", &json!({ "ids": [l] })).unwrap();
        assert_eq!(inspections::detail(cx, &json!({ "id": id })).unwrap()["total"], 1);
    });
}

#[test]
fn ready_checklists_are_whole() {
    at_noon("2026-12-30", |cx| {
        let rows = checklists::call(cx, "ready", &json!({})).unwrap()["rows"].clone();
        let n: Vec<i64> = rows.as_array().unwrap().iter().map(|r| r["items"].as_i64().unwrap()).collect();
        assert_eq!(n, [11, 10, 10, 10, 15, 12, 11, 15]);
        for (key, _) in ready::KEYS {
            let f = ready::form(cx, key).unwrap();
            assert!(!f.to_string().contains("ready."), "{key} has a text that is not there");
            assert_eq!(form::check(&f).unwrap().unwrap(), f);
        }
        assert_eq!(ready::form(cx, "incoming").unwrap()["approval"], true);
        let a = call(cx, "start", json!({ "key": "five" }))["record"].clone();
        let b = call(cx, "start", json!({ "key": "five" }))["record"].clone();
        assert_eq!((&a["checklist"], &a["score"]["max"]), (&b["checklist"], &json!(14)));
    });
}

#[test]
fn an_answer_typed_over_another_one_is_not_kept_at_once() {
    at_noon("2026-12-30", |cx| {
        let id = begin(cx, list(cx, false, json!([{ "id": "t", "ask": "본 것", "type": "text" }])));
        let put = |set: Value, was: Value| call(cx, "answer", json!({ "id": id, "item": "t", "set": set, "was": was }));
        assert_eq!(put(json!({ "value": "처음" }), Value::Null)["record"]["answers"]["t"]["value"], "처음");
        let got = put(json!({ "value": "사람" }), Value::Null);
        assert_eq!((&got["conflict"]["answers"]["t"]["value"], &rec(cx, id).data["answers"]["t"]["value"]), (&json!("처음"), &json!("처음")));
        // The same words, and a note beside the answer, take nothing away.
        assert!(put(json!({ "value": "처음", "note": "메모" }), Value::Null)["record"].is_object());
        assert_eq!(put(json!({ "value": "사람" }), json!("처음"))["record"]["answers"]["t"]["value"], "사람");
    });
}
