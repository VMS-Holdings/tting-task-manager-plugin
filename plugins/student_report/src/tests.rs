use crate::app::App;
use crate::mcp::Server;
use crate::reports::{self, Facts};
use crate::rpc::{Rpc, lock};
use crate::store::{self, average, clean, num, tenths};
use crate::{LANGS, db, files, find_app_env, sample, tools};
use base64::Engine;
use chrono::{Local, NaiveDate, TimeZone};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

const EDIT: &str = "student_report_edit";

fn call(app: &Arc<App>, name: &str, args: Value) -> Value {
    app.call(name, &args).unwrap_or_else(|e| panic!("{name}: {}", e.1))
}

fn fault(answer: Rpc) -> String {
    answer.unwrap_err().1
}

/// A class with students: (class, students in the order given).
fn class(app: &Arc<App>, name: &str, kids: &[&str]) -> (i64, Vec<i64>) {
    let id = call(app, "class.add", json!({ "name": name }))["id"].as_i64().unwrap();
    call(app, "students.add", json!({ "class_id": id, "names": kids }));
    let rows = call(app, "students", json!({ "class_id": id }))["rows"].clone();
    let of = |name: &&str| rows.as_array().unwrap().iter().find(|r| r["name"] == **name).unwrap()["id"].as_i64().unwrap();
    (id, kids.iter().map(of).collect())
}

fn mark(app: &Arc<App>, student: i64, day: &str, word: &str) {
    let (state, tag) = store::unword(word).unwrap();
    app.write(|c| store::put_mark(c, student, day, state, tag)).unwrap();
}

/// An exam with a score for each student. `null`: did not take it.
fn exam(app: &Arc<App>, class: i64, day: &str, full: i64, scores: &[(i64, Value)]) -> i64 {
    let students: Vec<Value> = scores.iter().map(|(id, s)| json!({ "student_id": id, "name": "", "on": !s.is_null(), "score": s, "comment": "" })).collect();
    let form = json!({ "class_id": class, "day": day, "kind": "quiz", "name": format!("시험 {day}"), "full": full, "students": students });
    call(app, "exam.save", json!({ "exam": form }))["id"].as_i64().unwrap()
}

fn form(app: &Arc<App>, class: i64, start: &str, end: &str) -> Value {
    let mut f = reports::new_form(&app.db().unwrap(), class, start, end).unwrap().json();
    f["name"] = json!("12월 리포트");
    f["with_marks"] = json!(true);
    f["with_scores"] = json!(true);
    f["exams"] = call(app, "material", json!({ "class_id": class, "start": start, "end": end }))["exams"].as_array().unwrap().iter().map(|e| e["id"].clone()).collect();
    f
}

fn save(app: &Arc<App>, form: &Value, finish: bool) -> Value {
    call(app, "report.save", json!({ "form": form, "finish": finish }))
}

fn at(day: &str) -> i64 {
    let day: NaiveDate = day.parse().unwrap();
    Local.from_local_datetime(&day.and_hms_opt(12, 0, 0).unwrap()).unwrap().timestamp_millis()
}

fn stand_in(app: &Arc<App>, answer: impl Fn(&Value) -> Result<Value, String> + Send + Sync + 'static) {
    let f = move |p: &Value| answer(&serde_json::from_str(p["input"].as_str().unwrap()).unwrap()).map(|v| json!({ "value": v }));
    *lock(&app.host.stand_in) = Some(Arc::new(f));
}

fn finished(app: &Arc<App>, job: &Value) -> Vec<Value> {
    let began = Instant::now();
    loop {
        let p = call(app, "drafts.poll", json!({ "job": job["job"] }));
        if p["finished"] == true {
            return p["items"].as_array().unwrap().clone();
        }
        assert!(began.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(10));
    }
}

// ---------- numbers ----------

#[test]
fn averages_round_a_half_up_to_two_decimals() {
    let avg = |scores: &[f64]| average(scores.iter().map(|s| tenths(&json!(s)).unwrap()).sum(), scores.len() as i64).map(|a| num(a, 100));
    assert_eq!(avg(&[60.0, 50.0, 80.0]), Some(json!(63.33)));
    assert_eq!(avg(&[66.7, 66.6, 66.6]), Some(json!(66.63)));
    assert_eq!(avg(&[88.0, 92.0, 75.5, 60.0]), Some(json!(78.88)));
    assert_eq!(avg(&[0.0, 0.0]), Some(json!(0)));
    assert_eq!(avg(&[]), None);
}

#[test]
fn cuts_a_score_after_the_first_decimal() {
    let cut = |v: Value| tenths(&v);
    assert_eq!((cut(json!(87.56)), cut(json!("87.56")), cut(json!(0)), cut(json!(8.2))), (Some(875), Some(875), Some(0), Some(82)));
    assert_eq!((cut(json!(-1)), cut(json!("")), cut(Value::Null), cut(json!("없음"))), (None, None, None, None));
}

#[test]
fn cleans_names() {
    assert_eq!(clean("  김  민지\t2 \n", 40), "김 민지 2");
    assert_eq!(clean("가나다라", 2), "가나");
    assert_eq!(files::safe("../a/b:c?.png"), "b_c_.png");
    assert_eq!(files::safe(".."), "file");
}

#[test]
fn counts_attendance_with_late_and_makeup_inside_present() {
    let app = App::test("ko");
    let (c, kids) = class(&app, "A", &["하나", "둘"]);
    let words = ["present", "present", "present", "present", "present", "present", "present", "late", "late", "makeup", "early", "absent"];
    for (n, w) in words.iter().enumerate() {
        mark(&app, kids[0], &format!("2026-12-{:02}", n + 1), w);
    }
    mark(&app, kids[0], "2026-12-30", "present");
    mark(&app, kids[0], "2026-11-30", "present");
    let tally = |start: &str, end: &str| call(&app, "material", json!({ "class_id": c, "start": start, "end": end }))["students"].as_array().unwrap().iter().find(|s| s["student_id"] == kids[0]).unwrap()["marks"].clone();
    assert_eq!(tally("2026-12-01", "2026-12-12"), json!({ "present": 10, "late": 2, "makeup": 1, "early": 1, "absent": 1 }));
    assert_eq!(tally("2026-12-01", "2026-12-30")["present"], 11);
    assert_eq!(tally("2026-11-30", "2026-12-01")["present"], 2);
    let paper = call(&app, "paper", json!({ "form": form(&app, c, "2026-12-01", "2026-12-12"), "student_id": kids[0] }));
    let days = paper["marks"]["days"].as_array().unwrap();
    assert_eq!((days.len(), &days[0]["day"], &days[7]["tag"]), (12, &json!("2026-12-01"), &json!("late")));
}

#[test]
fn a_page_shows_the_exams_a_student_took() {
    let app = App::test("ko");
    let (c, k) = class(&app, "A", &["가", "나", "다"]);
    let first = exam(&app, c, "2026-12-05", 100, &[(k[0], json!(60)), (k[1], json!(50)), (k[2], json!(80))]);
    let second = exam(&app, c, "2026-12-05", 20, &[(k[1], json!(18))]);
    exam(&app, c, "2026-11-30", 100, &[(k[0], json!(1))]);
    let mut f = form(&app, c, "2026-12-01", "2026-12-30");
    assert_eq!(f["exams"], json!([first, second]));
    // A student left out of the report still counts in the average.
    f["students"].as_array_mut().unwrap().retain(|s| s["student_id"] == k[0]);
    let paper = |f: &Value| call(&app, "paper", json!({ "form": f, "student_id": k[0] }));
    let exams = paper(&f)["scores"]["exams"].clone();
    assert_eq!((exams.as_array().unwrap().len(), &exams[0]["score"], &exams[0]["average"]), (1, &json!(60), &json!(63.33)));
    f["with_average"] = json!(false);
    assert_eq!(paper(&f)["scores"]["exams"][0]["average"], Value::Null);
    f["with_scores"] = json!(false);
    f["with_marks"] = json!(false);
    assert_eq!((&paper(&f)["scores"], &paper(&f)["marks"]), (&Value::Null, &Value::Null));
}

#[test]
fn last_month_is_whole() {
    let last = |d: &str| {
        let (a, b) = reports::last_month(d.parse().unwrap());
        (a.to_string(), b.to_string())
    };
    let days = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(last("2026-12-30"), days("2026-11-01", "2026-11-30"));
    assert_eq!(last("2027-01-05"), days("2026-12-01", "2026-12-31"));
    assert_eq!(last("2028-03-31"), days("2028-02-01", "2028-02-29"));
    assert_eq!(reports::this_month("2026-12-30"), days("2026-12-01", "2026-12-30"));
}

// ---------- exams ----------

#[test]
fn an_exam_tells_the_first_thing_missing() {
    let app = App::test("ko");
    let bad = |e: &Value| fault(app.call("exam.save", &json!({ "exam": e })));
    let mut e = json!({ "class_id": 99, "day": "", "kind": "", "name": " ", "full": 0, "students": [] });
    assert_eq!(bad(&e), "bad.exam_class");
    let empty = call(&app, "class.add", json!({ "name": "빈 반" }))["id"].clone();
    e["class_id"] = empty;
    assert_eq!(bad(&e), "bad.exam_empty_class");
    let (c, k) = class(&app, "A", &["가", "나"]);
    e["class_id"] = json!(c);
    e["students"] = json!([{ "student_id": k[0], "on": true, "score": null }, { "student_id": k[1], "on": false, "score": 500 }]);
    for (key, field, value) in [("bad.exam_day", "day", json!("2026-12-05")), ("bad.exam_full", "full", json!(50)), ("bad.exam_kind", "kind", json!("quiz")), ("bad.exam_name", "name", json!("쪽지"))] {
        assert_eq!(bad(&e), key);
        e[field] = value;
    }
    assert_eq!(bad(&e), "bad.exam_score");
    e["students"][0]["score"] = json!(80);
    assert_eq!(bad(&e), "bad.exam_over");
    e["students"][0]["score"] = json!(0);
    let id = call(&app, "exam.save", json!({ "exam": e }))["id"].clone();
    let saved = call(&app, "exam", json!({ "id": id }));
    assert_eq!((&saved["average"], &saved["students"][0]["on"], &saved["students"][1]["on"]), (&json!(0), &json!(true), &json!(false)));
}

#[test]
fn an_exam_without_scores_keeps_comments() {
    let app = App::test("ko");
    let (c, k) = class(&app, "A", &["가"]);
    let e = json!({ "class_id": c, "day": "2026-12-05", "kind": "other", "name": "발표", "graded": false, "scope": ["a", " ", "b", "c", "d", "e", "f"],
        "students": [{ "student_id": k[0], "on": true, "score": 5, "comment": "또렷해요" }] });
    let id = call(&app, "exam.save", json!({ "exam": e }))["id"].clone();
    let saved = call(&app, "exam", json!({ "id": id }));
    assert_eq!((&saved["students"][0]["score"], &saved["students"][0]["comment"], &saved["average"]), (&Value::Null, &json!("또렷해요"), &Value::Null));
    assert_eq!(saved["scope"], json!(["a", "b", "c", "d", "e"]));
}

#[test]
fn an_exam_changed_elsewhere_is_not_written_over() {
    let app = App::test("ko");
    let (c, k) = class(&app, "A", &["가", "나"]);
    let id = exam(&app, c, "2026-12-05", 100, &[(k[0], json!(60)), (k[1], json!(70))]);
    let mut mine = call(&app, "exam", json!({ "id": id }));
    let mut other = mine.clone();
    other["note"] = json!("다른 곳");
    call(&app, "exam.save", json!({ "exam": other }));
    assert_eq!(call(&app, "exam.save", json!({ "exam": mine })), json!({ "conflict": "changed" }));
    call(&app, "student.delete", json!({ "id": k[1] }));
    mine["name"] = json!("내 것");
    let saved = call(&app, "exam.save", json!({ "exam": mine, "force": true }));
    assert_eq!((&saved["id"], &saved["dropped"]), (&json!(id), &json!(["나"])));
    call(&app, "exam.delete", json!({ "id": id }));
    assert_eq!(call(&app, "exam.save", json!({ "exam": mine })), json!({ "conflict": "gone" }));
    mine["id"] = Value::Null;
    assert_ne!(call(&app, "exam.save", json!({ "exam": mine }))["id"], json!(id));
}

// ---------- attendance ----------

#[test]
fn a_mark_is_written_only_over_what_the_screen_showed() {
    let app = App::test("ko");
    let (c, k) = class(&app, "A", &["가", "나"]);
    let day = "2026-12-05";
    let put = |state: Value, tag: &str, was: Value| call(&app, "mark", json!({ "student_id": k[0], "day": day, "state": state, "tag": tag, "was": was }));
    let blank = json!({ "state": null, "tag": "" });
    assert_eq!(put(json!("present"), "late", blank.clone()), json!({ "ok": true }));
    assert_eq!(put(json!("absent"), "", blank.clone()), json!({ "conflict": true, "state": "present", "tag": "late" }));
    let all = call(&app, "mark.all", json!({ "class_id": c, "day": day }));
    assert_eq!(all["n"], 2);
    let rows = || call(&app, "day", json!({ "class_id": c, "day": day }))["rows"].clone();
    assert_eq!((&rows()[0]["tag"], &rows()[1]["state"]), (&json!(""), &json!("present")));
    call(&app, "mark.restore", json!({ "day": day, "undo": all["undo"] }));
    assert_eq!((&rows()[0]["tag"], &rows()[1]["state"]), (&json!("late"), &Value::Null));
    assert_eq!(put(Value::Null, "", json!({ "state": "present", "tag": "late" })), json!({ "ok": true }));
    assert_eq!(rows()[0]["state"], Value::Null);
}

// ---------- reports ----------

#[test]
fn a_report_tells_the_first_thing_missing() {
    let app = App::test("ko");
    let (c, _) = class(&app, "A", &["가"]);
    let students = form(&app, c, "2026-12-01", "2026-12-30")["students"].clone();
    let mut f = json!({ "class_id": 99, "name": " ", "start": "", "end": "", "students": [] });
    let steps = [
        ("bad.class", "class_id", json!(c)),
        ("bad.start", "start", json!("2026-12-10")),
        ("bad.end", "end", json!("2026-12-09")),
        ("bad.order", "end", json!("2026-12-10")),
        ("bad.name", "name", json!("리포트")),
        ("bad.nobody", "students", students),
    ];
    for (key, field, value) in steps {
        for finish in [false, true] {
            assert_eq!(fault(app.call("report.save", &json!({ "form": f, "finish": finish }))), key);
        }
        f[field] = value;
    }
    assert!(save(&app, &f, false)["id"].is_i64());
}

#[test]
fn a_draft_keeps_words_and_follows_the_class() {
    let app = App::test("ko");
    let (c, k) = class(&app, "A", &["가", "나", "다"]);
    let e = exam(&app, c, "2026-12-05", 100, &[(k[0], json!(60))]);
    let mut f = form(&app, c, "2026-12-01", "2026-12-30");
    f["students"][2]["on"] = json!(false);
    f["students"][1]["opinion"] = json!("잘했어요");
    f["writer"] = json!("한서진");
    call(&app, "form.keep", json!({ "form": f }));
    assert_eq!(call(&app, "state", json!({}))["form"]["name"], "12월 리포트");
    let id = save(&app, &f, false)["id"].clone();
    let state = call(&app, "state", json!({}));
    assert_eq!((&state["form"], &state["writer"], &state["empty"]), (&Value::Null, &json!("한서진"), &json!(false)));

    // Never chosen: not in the report, so the student is one who can be added.
    let open = || call(&app, "report", json!({ "id": id }));
    assert_eq!(open()["missing"], json!([{ "student_id": k[2], "name": "다" }]));
    let mut f = open()["form"].clone();
    f["students"][1]["on"] = json!(false);
    save(&app, &f, false);
    let line = open()["form"]["students"][1].clone();
    assert_eq!((&line["on"], &line["opinion"]), (&json!(false), &json!("잘했어요")));

    // An exam that leaves the period leaves the draft, a new one comes unchecked, and names follow.
    let mut moved = call(&app, "exam", json!({ "id": e }));
    moved["day"] = json!("2026-11-05");
    call(&app, "exam.save", json!({ "exam": moved }));
    let fresh = exam(&app, c, "2026-12-06", 100, &[(k[0], json!(60))]);
    call(&app, "class.rename", json!({ "id": c, "name": "B" }));
    call(&app, "student.rename", json!({ "id": k[0], "name": "하" }));
    let now = open();
    assert_eq!((&now["form"]["exams"], &now["material"]["exams"][0]["id"], &now["form"]["class"]), (&json!([]), &json!(fresh), &json!("B")));
    assert!(now["form"]["students"].as_array().unwrap().iter().any(|s| s["name"] == "하"));

    call(&app, "student.delete", json!({ "id": k[1] }));
    assert_eq!(open()["form"]["students"].as_array().unwrap().len(), 1);
}

#[test]
fn a_finished_report_stays_as_it_was() {
    let app = App::test("ko");
    let (c, k) = class(&app, "A", &["가", "나"]);
    mark(&app, k[0], "2026-12-01", "late");
    let e = exam(&app, c, "2026-12-05", 100, &[(k[0], json!(60)), (k[1], json!(80))]);
    let id = save(&app, &form(&app, c, "2026-12-01", "2026-12-30"), true)["id"].clone();
    let open = || call(&app, "report", json!({ "id": id }));
    let before = open();
    let row = before["form"]["students"][0]["row"].clone();
    let paper = || call(&app, "paper", json!({ "id": id, "row": row }));
    let page = paper();
    assert_eq!((&page["class"], &page["scores"]["exams"][0]["average"], &page["marks"]["late"]), (&json!("A"), &json!(70), &json!(1)));
    assert!(before["form"]["done_at"].is_string());

    mark(&app, k[0], "2026-12-01", "absent");
    call(&app, "exam.delete", json!({ "id": e }));
    call(&app, "class.rename", json!({ "id": c, "name": "B" }));
    call(&app, "student.rename", json!({ "id": k[1], "name": "다른" }));
    call(&app, "student.delete", json!({ "id": k[0] }));
    call(&app, "students.add", json!({ "class_id": c, "names": ["새로"] }));
    let after = open();
    assert_eq!(paper(), page);
    assert_eq!((&after["form"]["class"], &after["form"]["exams"], &after["missing"]), (&json!("A"), &json!([e]), &json!([])));
    assert_eq!((&after["form"]["students"][0]["name"], &after["form"]["students"][0]["student_id"]), (&json!("가"), &Value::Null));
    assert_eq!((&after["material"]["students"][0]["marks"]["late"], &after["material"]["students"][0]["student_id"]), (&json!(1), &Value::Null));
    assert_eq!(after["form"]["students"][1]["name"], "나");

    assert_eq!(call(&app, "report.save", json!({ "form": before["form"], "force": true })), json!({ "conflict": "done" }));
    assert_eq!(fault(app.call("report.delete", &json!({ "id": id }))), "error.done");
    call(&app, "class.delete", json!({ "id": c }));
    assert_eq!(fault(app.call("report", &json!({ "id": id }))), "error.gone");
}

#[test]
fn a_finished_report_opens_again_only_for_a_minute() {
    let app = App::test("ko");
    let (c, _) = class(&app, "A", &["가"]);
    let id = save(&app, &form(&app, c, "2026-12-01", "2026-12-30"), true)["id"].as_i64().unwrap();
    let late = app.write(|c| reports::reopen(c, id, store::now() + 61_000)).unwrap_err();
    assert_eq!(late.1, "error.too_late");
    call(&app, "report.reopen", json!({ "id": id }));
    let mut f = call(&app, "report", json!({ "id": id }))["form"].clone();
    assert_eq!((&f["done_at"], &f["class"]), (&Value::Null, &json!("A")));
    f["name"] = json!("고침");
    assert_eq!(save(&app, &f, false)["id"], id);
}

#[test]
fn a_report_changed_elsewhere_is_not_written_over() {
    let app = App::test("ko");
    let (c, k) = class(&app, "A", &["가", "나"]);
    let id = save(&app, &form(&app, c, "2026-12-01", "2026-12-30"), false)["id"].clone();
    let mut mine = call(&app, "report", json!({ "id": id }))["form"].clone();
    save(&app, &mine, false);
    call(&app, "form.keep", json!({ "form": mine }));
    assert_eq!(save(&app, &mine, false), json!({ "conflict": "changed" }));
    assert!(call(&app, "state", json!({}))["form"].is_object());
    call(&app, "student.delete", json!({ "id": k[1] }));
    let saved = call(&app, "report.save", json!({ "form": mine, "force": true }));
    assert_eq!((&saved["id"], &saved["dropped"]), (&id, &json!(["나"])));
    call(&app, "report.delete", json!({ "id": id }));
    assert_eq!(save(&app, &mine, false), json!({ "conflict": "gone" }));
    mine["id"] = Value::Null;
    assert_ne!(save(&app, &mine, false)["id"], id);
}

#[test]
fn lists_reports_by_class_state_and_student() {
    let app = App::test("ko");
    let (a, _) = class(&app, "A", &["김하늘", "박도윤"]);
    let (b, _) = class(&app, "B", &["김하늘"]);
    let mut f = form(&app, a, "2026-12-01", "2026-12-30");
    f["students"][1]["on"] = json!(false);
    save(&app, &f, true);
    for _ in 0..51 {
        save(&app, &form(&app, b, "2026-12-01", "2026-12-30"), false);
    }
    let list = |args: Value| call(&app, "reports", args);
    let first = list(json!({ "status": "all" }));
    assert_eq!((first["rows"].as_array().unwrap().len(), &first["more"]), (50, &json!(true)));
    assert_eq!(list(json!({ "status": "all", "offset": 50 }))["rows"].as_array().unwrap().len(), 2);
    let done = list(json!({ "status": "done" }));
    assert_eq!((done["rows"].as_array().unwrap().len(), &done["rows"][0]["count"], &done["rows"][0]["done"]), (1, &json!(1), &json!(true)));
    assert_eq!(list(json!({ "status": "all", "student": "도윤" }))["rows"], json!([]));
    assert_eq!(list(json!({ "status": "all", "student": "하늘", "class_id": a }))["rows"].as_array().unwrap().len(), 1);
}

#[test]
fn a_number_is_never_given_twice() {
    let app = App::test("ko");
    let (c, k) = class(&app, "A", &["가"]);
    call(&app, "student.delete", json!({ "id": k[0] }));
    assert_eq!(call(&app, "students.add", json!({ "class_id": c, "names": ["나", " 나 ", ""] })), json!({ "added": 1, "skipped": ["나"] }));
    assert_ne!(call(&app, "students", json!({ "class_id": c }))["rows"][0]["id"], k[0]);
    assert_eq!(fault(app.call("class.add", &json!({ "name": " A " }))), "bad.class_same");
}

// ---------- drafts ----------

fn drafting() -> (Arc<App>, Value, Vec<i64>) {
    let app = App::test("ko");
    let (c, k) = class(&app, "A", &["지민", "지민서", "하늘", "도윤", "서아", "유나", "빈칸"]);
    for id in &k[..6] {
        mark(&app, *id, "2026-12-01", "present");
        mark(&app, *id, "2026-12-02", "absent");
    }
    exam(&app, c, "2026-12-05", 100, &k[..6].iter().map(|id| (*id, json!(87.5))).collect::<Vec<_>>());
    let f = form(&app, c, "2026-12-01", "2026-12-30");
    (app, f, k)
}

#[test]
fn drafts_are_checked_against_the_records() {
    let (app, mut f, k) = drafting();
    let touched = f["students"].as_array_mut().unwrap().iter_mut().find(|s| s["student_id"] == k[4]).unwrap();
    touched["touched"] = json!(true);
    touched["phrase"] = json!(9);
    stand_in(&app, |input| {
        let say = |s: &Value| match s["name"].as_str().unwrap() {
            "지민서" => json!("지민서 학생은 2번 중 1번 출석했어요. 87.5점을 받았어요."),
            "지민" => json!("지민서 학생은 잘했어요."),
            "하늘" => json!("이번에 95점을 받았어요."),
            "도윤" => json!(" "),
            _ => json!("꾸준히 했어요."),
        };
        let phrase = |s: &Value| if s["name"] == "하늘" { 40 } else { 3 };
        Ok(json!({ "students": input["students"].as_array().unwrap().iter().filter(|s| s["name"] != "유나").map(|s| json!({ "n": s["n"], "opinion": say(s), "phrase": phrase(s) })).collect::<Vec<_>>() }))
    });
    let job = call(&app, "drafts.start", json!({ "form": f }));
    assert_eq!((&job["total"], &job["skipped"]), (&json!(6), &json!(["빈칸"])));
    let items = finished(&app, &job);
    let of = |n: usize| items.iter().find(|i| i["student_id"] == k[n]).unwrap();
    assert_eq!((&of(1)["draft"], &of(1)["doubt"], &of(1)["phrase"]), (&json!("ai"), &json!(false), &json!(3)));
    assert_eq!((&of(2)["draft"], &of(2)["doubt"], &of(2)["phrase"]), (&json!("ai"), &json!(true), &json!(1)));
    assert_eq!((&of(4)["draft"], &of(4)["phrase"]), (&json!("ai"), &json!(9)));
    for n in [0, 3, 5] {
        assert_eq!((&of(n)["draft"], &of(n)["phrase"]), (&json!("numbers"), &json!(1)), "{n}");
        assert_eq!(of(n)["opinion"], "이번 기간에 2번 중 1번 출석했어요. 시험을 1번 봤고 최근 시험에서는 87.5점 받았어요.");
    }
}

#[test]
fn drafts_fill_only_blanks_and_can_be_stopped() {
    let (app, mut f, k) = drafting();
    for s in f["students"].as_array_mut().unwrap() {
        s["opinion"] = json!(if s["student_id"] == k[0] { "" } else { "있던 글" });
    }
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    let rx = std::sync::Mutex::new(rx);
    stand_in(&app, move |_| {
        let _ = lock(&rx).recv_timeout(Duration::from_secs(10));
        Err("busy".into())
    });
    let job = call(&app, "drafts.start", json!({ "form": f }));
    assert_eq!(job["total"], 1);
    call(&app, "drafts.stop", json!({ "job": job["job"] }));
    tx.send(()).unwrap();
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(finished(&app, &job).len(), 0);
    tx.send(()).unwrap();
    let one = call(&app, "drafts.start", json!({ "form": f, "only": k[1] }));
    assert_eq!(finished(&app, &one)[0]["student_id"], k[1]);
    f["with_marks"] = json!(false);
    f["with_scores"] = json!(false);
    assert_eq!(call(&app, "drafts.start", json!({ "form": f }))["total"], 0);
}

#[test]
fn the_summary_gets_no_student() {
    let (app, f, _) = drafting();
    stand_in(&app, |input| {
        let sent = input.to_string();
        assert!(!sent.contains("지민") && !sent.contains("\"score\""), "{sent}");
        assert_eq!((&input["exams"][0]["average"], &input["must_say"]), (&json!(87.5), &json!("1월 4일 개강")));
        assert_eq!((&input["exams"][0]["result"], &input["months"]), (&json!("the class knows this well"), &json!(["12월"])));
        assert!(input.get("period").is_none() && input["exams"][0].get("day").is_none(), "the letter names no dates: {sent}");
        Ok(json!({ "text": "잘 마쳤어요." }))
    });
    let ask = |wish: &str| call(&app, "summary.write", json!({ "form": f, "wish": wish }));
    assert_eq!(ask(" 1월 4일  개강"), json!({ "text": "잘 마쳤어요.", "by": "ai" }));
    stand_in(&app, |_| Err("no".into()));
    assert_eq!((ask("1월 4일 개강"), ask("")), (json!({ "text": "1월 4일 개강", "by": "wish" }), json!({ "text": "", "by": "none" })));
}

// ---------- files ----------

fn upload(app: &Arc<App>, name: &str, bytes: &[u8]) -> Value {
    let half = bytes.len() / 2;
    let key = files::key();
    let part = |data: &[u8], last: bool| call(app, "file.part", json!({ "key": key, "name": name, "data": base64::engine::general_purpose::STANDARD.encode(data), "last": last }));
    assert_eq!(part(&bytes[..half], false), json!({}));
    part(&bytes[half..], true)
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n and more";

#[test]
fn keeps_attachments_and_packs_pictures() {
    let app = App::test("ko");
    let data = app.env().data;
    let (c, _) = class(&app, "A", &["가", "가/", "나"]);
    let file = upload(&app, "../오답 노트.pdf", b"0123456789");
    assert_eq!((&file["name"], &file["size"]), (&json!("오답 노트.pdf"), &json!(10)));
    let mut f = form(&app, c, "2026-12-01", "2026-12-30");
    f["name"] = json!("12월: 리포트");
    f["students"][2]["files"] = json!([file, { "id": "../../x", "name": "x", "size": 1 }]);
    let id = save(&app, &f, true)["id"].clone();
    let students = call(&app, "report", json!({ "id": id }))["form"]["students"].clone();
    assert_eq!(students[2]["files"], json!([file]));
    let items: Vec<Value> = students.as_array().unwrap().iter().map(|s| json!({ "row": s["row"], "images": [upload(&app, "a.png", PNG)["id"]] })).collect();
    let made = call(&app, "out.zip", json!({ "report_id": id, "items": items }))["file"].as_str().unwrap().to_string();
    assert!(made.starts_with("out/") && made.ends_with("/12월_ 리포트.zip"), "{made}");
    let mut zip = zip::ZipArchive::new(std::fs::File::open(data.join(&made)).unwrap()).unwrap();
    let names: Vec<String> = (0..zip.len()).map(|n| zip.by_index(n).unwrap().name().unwrap().to_string()).collect();
    assert_eq!(names, ["12월_ 리포트_가.png", "12월_ 리포트_가_.png", "나/12월_ 리포트_나.png", "나/오답 노트.pdf"]);
    assert!(app.call("out.zip", &json!({ "report_id": id, "items": items })).is_err());

    let picture = upload(&app, "a.png", PNG)["id"].clone();
    let out = call(&app, "out.image", json!({ "id": picture, "name": "12월_김하늘.png" }))["file"].as_str().unwrap().to_string();
    assert!(out.ends_with("/12월_김하늘.png") && data.join(out).is_file());
    assert_eq!(fault(app.call("out.image", &json!({ "id": file["id"], "name": "x" }))), "error.failed");

    let loose = upload(&app, "b.txt", b"bb");
    std::fs::create_dir_all(data.join("drops/x")).unwrap();
    std::fs::write(data.join("drops/x/c.csv"), "c").unwrap();
    let taken = call(&app, "file.take", json!({ "path": data.join("drops/x/c.csv"), "name": "출석.csv" }));
    assert_eq!(taken["name"], "출석.csv");
    assert!(app.call("file.take", &json!({ "path": "/etc/hosts", "name": "h" })).is_err());
    files::sweep(&app, store::now()).unwrap();
    assert!(data.join("drops/x").exists() && call(&app, "file.out", json!({ "id": loose["id"] }))["file"].is_string());
    files::sweep(&app, store::now() + 25 * 3_600_000).unwrap();
    assert!(!data.join("drops/x").exists() && !data.join(&made).exists());
    assert_eq!(fault(app.call("file.out", &json!({ "id": loose["id"] }))), "error.gone");
    assert_eq!(call(&app, "file.out", json!({ "id": file["id"] }))["file"], format!("files/{}/오답 노트.pdf", file["id"].as_str().unwrap()));
}

// ---------- the sample ----------

#[test]
fn the_sample_fills_every_screen_on_any_day() {
    for day in ["2026-12-01", "2026-12-04", "2026-12-30", "2027-01-01", "2027-03-01", "2028-03-31"] {
        let app = App::test("ko");
        let e = app.env();
        let now = at(day);
        assert!(app.write(|c| sample::load(c, &e.texts, "ko", now)).unwrap());
        assert!(!app.write(|c| sample::load(c, &e.texts, "ko", now)).unwrap());
        let c = app.db().unwrap();
        let state = call(&app, "state", json!({}));
        assert_eq!((state["classes"].as_array().unwrap().len(), &state["sample"], &state["writer"]), (2, &json!(true), &json!("")));
        let (start, end) = reports::last_month(day.parse().unwrap());
        for class in state["classes"].as_array().unwrap() {
            let facts = Facts::load(&c, class["id"].as_i64().unwrap(), &start.to_string(), &end.to_string()).unwrap();
            assert_eq!(facts.exams.len(), 3, "{day}");
            assert!(facts.kids.iter().all(|(id, _)| facts.tally(*id).present > 4));
            let sum = |of: fn(&reports::Tally) -> i64| facts.kids.iter().map(|(id, _)| of(&facts.tally(*id))).sum::<i64>();
            assert!(sum(|t| t.late) > 0 && sum(|t| t.makeup) > 0 && sum(|t| t.early) > 0 && sum(|t| t.absent) > 0, "{day}");
        }
        assert_eq!(db::count(&c, "SELECT COUNT(*) FROM marks WHERE day > ?1", [day]).unwrap() + db::count(&c, "SELECT COUNT(*) FROM exams WHERE day > ?1", [day]).unwrap(), 0);
        let rows = call(&app, "reports", json!({ "status": "all" }))["rows"].clone();
        assert_eq!((rows.as_array().unwrap().len(), &rows[0]["done"], &rows[1]["done"]), (2, &json!(false), &json!(true)), "{day}");
        let draft = call(&app, "report", json!({ "id": rows[0]["id"] }));
        assert!(!draft["material"]["exams"].as_array().unwrap().is_empty(), "{day}");
        assert!(draft["form"]["students"].as_array().unwrap().iter().any(|s| s["opinion"] == ""));
        assert_eq!(call(&app, "sample.count", json!({}))["extra"], 0);
        call(&app, "students.add", json!({ "class_id": rows[0]["class_id"], "names": ["더한 학생"] }));
        assert_eq!(call(&app, "sample.count", json!({}))["extra"], 1);
        let (mine, _) = class(&app, "내 반", &["나"]);
        call(&app, "sample.clear", json!({}));
        let state = call(&app, "state", json!({}));
        assert_eq!((state["classes"].as_array().unwrap().len(), &state["classes"][0]["id"]), (1, &json!(mine)));
    }
}

#[test]
fn the_example_page_is_full_on_any_day() {
    let app = App::test("ko");
    let e = app.env();
    for day in ["2026-12-01", "2027-03-01", "2026-12-30"] {
        let p = reports::example(&e.texts, "ko", day.parse().unwrap());
        assert_eq!(p["marks"]["days"].as_array().unwrap().len(), 12);
        assert_eq!(p["scores"]["exams"].as_array().unwrap().len(), 4);
        assert!(p["end"].as_str().unwrap() < day);
    }
    assert_eq!(call(&app, "paper", json!({ "example": true }))["student"], "김하늘");
}

// ---------- tools ----------

fn tool(app: &Arc<App>, name: &str, args: Value) -> Value {
    tools::call(app, name, &args, None, false).unwrap_or_else(|e| panic!("{args}: {}", e.1))["result"].clone()
}

fn refuse(app: &Arc<App>, args: Value) -> String {
    fault(tools::call(app, EDIT, &args, None, false))
}

fn approve(app: &Arc<App>, args: &Value) -> Rpc {
    let card = tools::card(app, EDIT, args, "ko")?;
    let lines: usize = card["rows"].as_array().unwrap().iter().map(|r| r["value"].as_str().unwrap().lines().count().max(1)).sum();
    assert!((1..=12).contains(&lines), "{card}");
    assert!(!card.to_string().contains("card."), "{card}");
    tools::call(app, EDIT, args, Some(&card["stamp"]), false)
}

#[test]
fn an_assistant_does_what_the_screen_does() {
    let app = App::test("ko");
    let edit = |args: Value| tool(&app, EDIT, args);
    let made = edit(json!({ "action": "add_class", "name": "수학", "names": ["김민지", "김민지 2", "박도윤", "이서아"] }));
    assert_eq!(made["added"], 4);
    edit(json!({ "action": "add_class", "name": "영어", "names": ["박도윤"] }));
    assert!(refuse(&app, json!({ "action": "rename_student", "student": "박도윤", "name": "박" })).contains("fits 2 students"));
    edit(json!({ "action": "rename_student", "student": "박도윤", "class": "영어", "name": "오은별" }));

    let marked = edit(json!({ "action": "mark", "class": "수학", "day": "2026-12-01", "marks": [{ "student": "김민지", "state": "late" }], "rest": "present" }));
    assert_eq!(marked["marked"], 4);
    let again = edit(json!({ "action": "mark", "class": "수학", "day": "2026-12-01", "marks": [{ "student": "김민지", "state": "absent" }] }));
    assert_eq!((&again["marked"], &again["left"][0]["state"]), (&json!(0), &json!("late")));
    assert!(refuse(&app, json!({ "action": "mark", "class": "수학", "day": "2999-01-01", "rest": "present" })).contains("after today"));
    let found = tool(&app, "student_report_find", json!({ "what": "attendance", "class": "수학", "state": "late" }));
    assert_eq!((found["rows"].as_array().unwrap().len(), &found["rows"][0]["student"]), (1, &json!("김민지")));

    let exam = edit(json!({ "action": "save_exam", "class": "수학", "day": "2026-12-05", "kind": "quiz", "name": "쪽지", "full": 20, "scores": [{ "student": "김민지", "score": 18 }] }));
    edit(json!({ "action": "save_exam", "exam": exam["exam"], "note": "2단원", "scores": [{ "student": "이서아", "score": 13 }] }));
    assert!(refuse(&app, json!({ "action": "save_exam", "exam": exam["exam"], "scores": [{ "student": "이서아", "score": 14 }] })).contains("change_scores"));
    let seen = tool(&app, "student_report_view", json!({ "exam": exam["exam"] }));
    assert_eq!((&seen["average"], &seen["note"]), (&json!(15.5), &json!("2단원")));

    let report = edit(json!({ "action": "save_report", "class": "수학", "name": "12월", "start": "2026-12-01", "end": "2026-12-30", "students": [{ "student": "이서아", "include": false }, { "student": "김민지", "comment": "18점이에요", "phrase": 2 }] }));
    assert_eq!((&report["students"], report["exams"].as_array().unwrap().len()), (&json!(3), 1));
    let id = report["report"].clone();
    let page = tool(&app, "student_report_view", json!({ "report": id, "student": "김민지" }));
    assert_eq!((&page["opinion"], &page["scores"]["exams"][0]["score"], &page["marks"]["late"]), (&json!("18점이에요"), &json!(18), &json!(1)));
    let page = tool(&app, "student_report_view", json!({ "class": "수학", "start": "2026-12-01", "end": "2026-12-30", "student": "이서아" }));
    assert_eq!(page["scores"]["exams"][0]["score"], 13);
    assert_eq!(tool(&app, "student_report_view", json!({ "report": id }))["not_in_report"][0]["name"], "이서아");

    // What the teacher wrote is not written over without being told so.
    let mut f = call(&app, "report", json!({ "id": id }))["form"].clone();
    f["students"][0]["opinion"] = json!("선생님 글");
    f["students"][0]["draft"] = json!("");
    save(&app, &f, false);
    let change = json!({ "action": "save_report", "report": id, "students": [{ "student": "김민지", "comment": "새 글" }] });
    assert!(refuse(&app, change.clone()).contains("replace_text"));
    let mut sure = change;
    sure["replace_text"] = json!(true);
    assert_eq!(edit(sure)["before"][0]["comment"], "선생님 글");

    stand_in(&app, |input| Ok(json!({ "students": input["students"].as_array().unwrap().iter().map(|s| json!({ "n": s["n"], "opinion": "꾸준해요", "phrase": 5 })).collect::<Vec<_>>() })));
    let drafted = edit(json!({ "action": "draft_comments", "report": id }));
    assert_eq!((&drafted["written"], &drafted["left"]), (&json!(2), &json!(0)));
    assert!(call(&app, "report", json!({ "id": id }))["form"]["students"].as_array().unwrap().iter().all(|s| s["draft"] == "ai"));

    let finish = json!({ "action": "finish_report", "report": id });
    let card = tools::card(&app, EDIT, &finish, "ko").unwrap();
    assert_eq!((&card["title"], &card["rows"][3]["value"], &card["rows"][5]["value"]), (&json!("리포트 완료하기"), &json!("3"), &json!("3")));
    approve(&app, &finish).unwrap();
    assert!(fault(tools::card(&app, EDIT, &json!({ "action": "delete_report", "report": id }), "ko")).contains("cannot be removed"));
    assert!(refuse(&app, json!({ "action": "save_picture" })).contains("그림으로 저장"));
}

#[test]
fn a_card_runs_only_while_it_is_true() {
    let app = App::test("ko");
    let (c, k) = class(&app, "수학", &["가", "나", "다", "라", "마", "바", "사"]);
    let id = exam(&app, c, "2026-12-05", 100, &k.iter().map(|k| (*k, json!(60))).collect::<Vec<_>>());
    call(&app, "mark.all", json!({ "class_id": c, "day": "2026-12-05" }));
    let gone = |args: Value, change: &dyn Fn()| {
        assert!(refuse(&app, args.clone()).contains("approval"));
        let card = tools::card(&app, EDIT, &args, "ko").unwrap();
        change();
        assert!(fault(tools::call(&app, EDIT, &args, Some(&card["stamp"]), false)).contains("no longer"), "{args}");
        approve(&app, &args).unwrap();
    };
    let everybody = json!(["가", "나", "다", "라", "마", "바", "사"]);
    let marks: Vec<Value> = everybody.as_array().unwrap().iter().map(|n| json!({ "student": n, "state": "late" })).collect();
    gone(json!({ "action": "change_marks", "class": "수학", "day": "2026-12-05", "marks": marks }), &|| mark(&app, k[0], "2026-12-05", "early"));
    gone(json!({ "action": "clear_marks", "class": "수학", "day": "2026-12-05", "names": everybody }), &|| mark(&app, k[0], "2026-12-05", "absent"));
    assert_eq!(call(&app, "class.count", json!({ "id": c }))["marks"], 0);
    let touch = |note: &str| {
        let mut e = call(&app, "exam", json!({ "id": id }));
        e["note"] = json!(note);
        call(&app, "exam.save", json!({ "exam": e }));
    };
    gone(json!({ "action": "change_scores", "exam": id, "scores": [{ "student": "가", "score": 90 }, { "student": "나", "remove": true }] }), &|| touch("a"));
    assert_eq!(call(&app, "exam", json!({ "id": id }))["average"], 65);
    gone(json!({ "action": "delete_exam", "exam": id }), &|| touch("b"));
    let report = save(&app, &form(&app, c, "2026-12-01", "2026-12-30"), false)["id"].clone();
    gone(json!({ "action": "delete_report", "report": report }), &|| {
        save(&app, &call(&app, "report", json!({ "id": report }))["form"], false);
    });
    gone(json!({ "action": "delete_student", "student": "가" }), &|| mark(&app, k[0], "2026-12-06", "early"));
    gone(json!({ "action": "delete_class", "class": "수학" }), &|| mark(&app, k[1], "2026-12-06", "early"));
    tool(&app, EDIT, json!({ "action": "load_sample" }));
    let first = call(&app, "state", json!({}))["classes"][0]["id"].clone();
    gone(json!({ "action": "clear_sample" }), &|| {
        call(&app, "students.add", json!({ "class_id": first, "names": ["더한"] }));
    });
    assert_eq!(call(&app, "state", json!({}))["empty"], true);
}

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let app = App::test("en");
    let server = Server(app.clone());
    assert!(tools::list(true).iter().all(|t| t["ask"].is_null()));
    let asking = tools::list(false)[3]["ask"].as_array().unwrap().len();
    assert_eq!((tools::list(false).len(), asking), (4, 11));
    let outside = tools::list(true)[3].to_string();
    assert!(!outside.contains("finish_report") && !outside.contains("draft_comments") && !outside.contains("replace_import"));
    let said = server.call(EDIT, &json!({ "action": "add_class", "name": "Math" }));
    assert_eq!(said["content"][0]["text"], "The class was made with 0 students.");
    assert_eq!(server.call(EDIT, &json!({ "action": "delete_class", "class": "Math" }))["isError"], true);
    assert_eq!(server.call("student_report_nothing", &json!({}))["isError"], true);
}

// ---------- texts, speed ----------

/// The texts the server writes out itself hold only `{name}` places, in every language.
#[test]
fn server_texts_are_plain_in_every_language() {
    let texts = crate::text::Texts::load(Path::new(env!("CARGO_MANIFEST_DIR")));
    let ko: Value = serde_json::from_str(include_str!("../locales/ko.json")).unwrap();
    let cards: Vec<String> = ko["card"].as_object().unwrap().keys().map(|k| format!("card.{k}")).collect();
    let more = ["draft_text.marks", "draft_text.scores", "draft_text.comments", "unit.points", "unit.counts", "sample.report", "mark.none"];
    for lang in LANGS {
        for key in cards.iter().map(String::as_str).chain(more) {
            let text = texts.t(lang, key, &[]);
            assert!(text != key && !text.contains("plural"), "{lang} {key}: {text}");
        }
        let names = |key: &str| texts.t(lang, key, &[]).split('|').map(String::from).collect::<HashSet<_>>().len();
        assert_eq!((names("sample.students_a"), names("sample.students_b"), names("sample.exams_a"), names("sample.exams_b")), (8, 6, 3, 3), "{lang}");
    }
}

#[test]
fn a_year_of_a_big_school_reads_fast() {
    let app = App::test("ko");
    let names: Vec<String> = (0..200).map(|n| format!("학생 {n}")).collect();
    let id = call(&app, "class.add", json!({ "name": "큰 반" }))["id"].as_i64().unwrap();
    call(&app, "students.add", json!({ "class_id": id, "names": names }));
    let kids = store::students(&app.db().unwrap(), id).unwrap();
    let first: NaiveDate = "2026-01-01".parse().unwrap();
    app.write(|c| {
        for day in first.iter_days().take(365).step_by(2) {
            for (kid, _) in &kids {
                store::put_mark(c, *kid, &day.to_string(), "present", "")?;
            }
        }
        for (n, day) in first.iter_days().take(365).step_by(7).enumerate() {
            let students: Vec<Value> = kids.iter().map(|(k, name)| json!({ "student_id": k, "name": name, "on": true, "score": n })).collect();
            store::save_exam(c, &json!({ "class_id": id, "day": day.to_string(), "kind": "weekly", "name": "주간", "full": 100, "students": students }), false)?;
        }
        Ok(())
    })
    .unwrap();
    for _ in 0..30 {
        save(&app, &form(&app, id, "2026-12-01", "2026-12-30"), false);
    }
    // A debug build on a busy machine: generous, but it fails when a query stops using its index.
    let quick = |name: &str, args: Value| {
        let began = Instant::now();
        call(&app, name, args);
        let took = began.elapsed();
        eprintln!("{name}: {took:?}");
        assert!(took < Duration::from_millis(1500), "{name}: {took:?}");
    };
    quick("reports", json!({ "status": "all", "student": "학생 19" }));
    quick("material", json!({ "class_id": id, "start": "2026-01-01", "end": "2026-12-31" }));
    quick("exams", json!({}));
    quick("day", json!({ "class_id": id, "day": "2026-12-01" }));
    quick("report.save", json!({ "form": form(&app, id, "2026-01-01", "2026-12-31"), "finish": true }));
}

#[test]
fn reads_the_variables_of_either_app() {
    for prefix in ["TTING_TASK_MANAGER_", "TTING_OS_"] {
        let read = |key: &str| (key == format!("{prefix}PLUGIN_DB")).then(|| prefix.into());
        assert_eq!(find_app_env("PLUGIN_DB", read).as_deref(), Some(prefix));
    }
    let empty_first = |key: &str| Some(if key.starts_with("TTING_OS_") { "os" } else { "" }.to_string());
    assert_eq!(find_app_env("PLUGIN_DB", empty_first).as_deref(), Some("os"));
    assert_eq!(find_app_env("PLUGIN_DB", |_| None), None);
}

#[test]
fn a_table_goes_in_is_written_over_and_taken_back_by_tools() {
    let app = App::test("en");
    let marks = |state: &str| db::count(&app.db().unwrap(), "SELECT count(*) FROM marks WHERE state = ?1", [state]).unwrap();
    let import = |args: Value| tools::call(&app, "student_report_import", &args, None, false).unwrap();
    let text = "Name,2026-12-01,2026-12-02\nAna,present,/\nBo,late,absent";
    let asked = import(json!({ "text": text, "class": "Math", "save": true }));
    assert!(asked["summary"].as_str().unwrap().starts_with("Nothing was saved"), "{asked}");
    assert_eq!(asked["result"]["decide"][0]["signs"][0]["sign"], "/");
    let settle = json!({ "signs": { "/": "absent" } });
    let put = import(json!({ "text": text, "class": "Math", "save": true, "settle": settle }));
    assert_eq!((&put["result"]["saved"], marks("present"), marks("absent")), (&json!(true), 2, 2));

    let other = json!({ "action": "replace_import", "class": "Math", "text": text, "settle": { "signs": { "/": "present" } } });
    assert!(import(json!({ "text": text, "class": "Math", "save": true, "settle": other["settle"] }))["summary"].as_str().unwrap().contains("replace_import"));
    let card = tools::card(&app, "student_report_edit", &other, "en").unwrap();
    tools::call(&app, "student_report_edit", &other, Some(&card["stamp"]), false).unwrap();
    assert_eq!((marks("present"), marks("absent")), (3, 1));

    for left in [(2, 2), (0, 0)] {
        let undo = json!({ "action": "undo_import" });
        let card = tools::card(&app, "student_report_edit", &undo, "en").unwrap();
        tools::call(&app, "student_report_edit", &undo, Some(&card["stamp"]), false).unwrap();
        assert_eq!((marks("present"), marks("absent")), left);
    }
}
