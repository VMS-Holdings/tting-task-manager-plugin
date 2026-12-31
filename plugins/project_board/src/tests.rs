use crate::app::{App, METHODS};
use crate::ctx::Cal;
use crate::day::{self, Day, Off, TODAY};
use crate::layout::{self, Piece};
use crate::mcp::Server;
use crate::rpc::lock;
use crate::{LANGS, find_app_env, forecast, tools};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::Duration;

// ---------- helpers ----------

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn fails(app: &App, method: &str, args: Value) -> String {
    app.call(method, &args).expect_err(method).1
}

fn state(app: &App) -> Value {
    call(app, "state", json!({}))
}

fn project(app: &App) -> Value {
    state(app)["project"].clone()
}

fn list(v: &Value) -> &Vec<Value> {
    v.as_array().unwrap_or_else(|| panic!("no list: {v}"))
}

fn day(s: &str) -> Day {
    day::read(s).unwrap()
}

fn cal(today: &str) -> Cal {
    Cal { today: day(today), off: Off(vec![0, 6]) }
}

/// `W+n` of the sample.
fn w(n: i64) -> String {
    let c = cal("2026-12-29");
    day::write(c.off.step(c.base(), n))
}

fn task(app: &App, title: &str) -> Value {
    list(&project(app)["tasks"]).iter().find(|t| t["title"] == title).unwrap_or_else(|| panic!("no {title}")).clone()
}

fn id(app: &App, title: &str) -> i64 {
    task(app, title)["id"].as_i64().unwrap()
}

fn dates(app: &App, title: &str) -> (Value, Value) {
    let t = task(app, title);
    (t["start"].clone(), t["due"].clone())
}

fn stage(app: &App, n: usize) -> i64 {
    project(app)["stages"][n]["id"].as_i64().unwrap()
}

fn empty(app: &App) -> i64 {
    call(app, "project.add", json!({ "name": "일", "start": "2026-12-01", "due": null, "goal": "", "people": "하린 디자인, 민재 개발" }))["ids"][0].as_i64().unwrap()
}

fn with_sample() -> Arc<App> {
    let app = App::test("ko");
    call(&app, "sample.load", json!({}));
    app
}

/// The title of task `n` of the sample.
fn t(n: usize) -> String {
    App::test("ko").env().texts.t("ko", &format!("sample.t{n}"), &[])
}

fn nth(app: &App, n: usize) -> Value {
    task(app, &t(n))
}

fn nth_id(app: &App, n: usize) -> i64 {
    nth(app, n)["id"].as_i64().unwrap()
}

fn person(app: &App, name: &str) -> i64 {
    list(&project(app)["people"]).iter().find(|p| p["name"] == name).unwrap()["id"].as_i64().unwrap()
}

/// Puts `answers` in place of the app's model, one after another, the last again and again. Keeps what was asked.
fn model(app: &App, answers: Vec<Result<Value, String>>) -> Arc<Mutex<Vec<Value>>> {
    let asked = Arc::new(Mutex::new(vec![]));
    let (n, seen) = (AtomicUsize::new(0), asked.clone());
    *lock(&app.host.stand_in) = Some(Arc::new(move |p| {
        lock(&seen).push(p.clone());
        let at = n.fetch_add(1, Ordering::SeqCst).min(answers.len() - 1);
        answers[at].clone().map(|v| json!({ "value": v }))
    }));
    asked
}

fn wait(app: &App) -> Value {
    for _ in 0..500 {
        let job = state(app)["job"].clone();
        if job["state"] != "running" {
            return job;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("the work never ended")
}

fn step(no: i64, title: &str, days: i64, before: &[i64], person: &str) -> Value {
    json!({ "no": no, "title": title, "label": "기획", "days": days, "before": before, "person": person, "checks": ["하나", "둘"] })
}

fn a_plan() -> Value {
    json!({ "name": "행사 열기", "tasks": [step(1, "장소 정하기", 3, &[], "하린"), step(2, "초대장 쓰기", 2, &[1], "민재"), step(3, "발표 준비하기", 4, &[1], "하린"), step(4, "행사 열기", 1, &[2, 3], "하린"), step(5, "다과 고르기", 2, &[], "하린")] })
}

fn start_plan(app: &App, due: Value) {
    call(app, "plan.start", json!({ "goal": "행사를 연다", "start": "2026-12-29", "due": due, "people": "하린 디자인, 민재 개발" }));
}

// ---------- the rules ----------

#[test]
fn counts_working_days() {
    let off = Off(vec![0, 6]);
    assert_eq!(off.span(day("2026-12-31"), day("2027-01-05")), 4);
    assert_eq!(off.span(day("2027-01-02"), day("2027-01-03")), 1);
    assert_eq!(off.work(day("2027-01-02")), day("2027-01-04"));
    assert_eq!(off.next(day("2027-01-01")), day("2027-01-04"));
    assert_eq!((cal("2026-12-29").late(day("2026-12-25")), cal("2026-12-28").late(day("2026-12-26")), cal("2026-12-29").late(day("2026-12-29"))), (2, 1, 0));
    assert_eq!((cal("2026-12-29").gap(day("2027-01-12"), day("2027-01-14")), cal("2026-12-29").gap(day("2027-01-12"), day("2027-01-07"))), (2, -3));
}

#[test]
fn rounds_progress_and_keeps_100_for_the_end() {
    assert_eq!([(3, 24), (4, 6), (5, 16), (299, 300), (300, 300), (0, 0)].map(|(d, n)| forecast::percent(d, n)), [13, 67, 31, 99, 100, 0]);
}

#[test]
fn marks_what_is_due() {
    let app = App::test("ko");
    let p = empty(&app);
    let rows: Vec<Value> = ["2026-12-28", "2026-12-29", "2026-12-30", "2026-12-31"].iter().map(|d| json!({ "title": d, "due": d })).chain([json!({ "title": "없음" })]).collect();
    call(&app, "task.add", json!({ "project": p, "rows": rows }));
    let marks: Vec<Value> = list(&project(&app)["tasks"]).iter().map(|t| t["mark"].clone()).collect();
    assert_eq!(json!(marks), json!(["late", "soon", "soon", "later", null]));
    let t = task(&app, "2026-12-28");
    assert_eq!((&t["start"], &t["days"], &t["lateDays"]), (&Value::Null, &json!(1), &json!(1)));
    call(&app, "task.move", json!({ "ids": [t["id"]], "stage": stage(&app, 3) }));
    let t = task(&app, "2026-12-28");
    assert_eq!((&t["mark"], &t["done"], &t["doneOn"], &t["from"], &t["lateDays"]), (&json!("done"), &json!(true), &json!("2026-12-29"), &Value::Null, &json!(0)));
}

#[test]
fn done_is_the_last_stage_and_nothing_else() {
    let app = App::test("ko");
    let p = empty(&app);
    let a = call(&app, "task.add", json!({ "project": p, "rows": [{ "title": "가", "blocked": "답" }] }))["ids"][0].clone();
    assert_eq!(task(&app, "가")["blocked"], "답");
    call(&app, "task.set", json!({ "id": a, "stage": stage(&app, 3) }));
    assert_eq!((&task(&app, "가")["blocked"], &task(&app, "가")["done"]), (&json!(""), &json!(true)));
    assert_eq!(fails(&app, "task.set", json!({ "id": a, "doneOn": "2026-12-30" })), "error.future_done");
    call(&app, "task.set", json!({ "id": a, "doneOn": "2026-12-20" }));
    assert_eq!(task(&app, "가")["doneOn"], "2026-12-20");
    call(&app, "task.move", json!({ "ids": [a], "stage": stage(&app, 0) }));
    assert_eq!((&task(&app, "가")["doneOn"], &task(&app, "가")["done"]), (&Value::Null, &json!(false)));
}

#[test]
fn keeps_the_first_and_the_last_stage() {
    let app = App::test("ko");
    let p = empty(&app);
    let names = |app: &App| list(&project(app)["stages"]).iter().map(|s| s["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let kinds: Vec<Value> = list(&project(&app)["stages"]).iter().map(|s| s["kind"].clone()).collect();
    assert_eq!((names(&app).join(" "), json!(kinds)), ("할 일 하는 중 확인 끝".into(), json!(["first", "mid", "mid", "last"])));
    let (first, doing, check, last) = (stage(&app, 0), stage(&app, 1), stage(&app, 2), stage(&app, 3));
    for s in [first, last] {
        assert_eq!(fails(&app, "stage.delete", json!({ "id": s })), "error.stage_fixed");
        assert_eq!(fails(&app, "stage.move", json!({ "id": s, "by": 1 })), "error.stage_fixed");
    }
    call(&app, "stage.set", json!({ "id": last, "name": "끝났다" }));
    call(&app, "stage.move", json!({ "id": doing, "by": 1 }));
    call(&app, "stage.move", json!({ "id": doing, "by": 1 }));
    call(&app, "stage.add", json!({ "project": p, "name": "보내기", "after": last }));
    assert_eq!(names(&app).join(" "), "할 일 확인 하는 중 보내기 끝났다");
    call(&app, "task.add", json!({ "project": p, "rows": [{ "title": "가", "stage": check }, { "title": "나", "stage": check }] }));
    call(&app, "task.archive", json!({ "ids": [id(&app, "나")] }));
    assert_eq!(fails(&app, "stage.delete", json!({ "id": check })), "error.stage_to");
    call(&app, "stage.delete", json!({ "id": check, "to": doing }));
    assert_eq!(task(&app, "가")["stage"], doing);
    let kept = project(&app)["archived"][0]["id"].clone();
    call(&app, "task.restore", json!({ "ids": [kept] }));
    assert_eq!(task(&app, "나")["stage"], first);
    for n in 0..4 {
        call(&app, "stage.add", json!({ "project": p, "name": format!("새 {n}"), "after": first }));
    }
    assert_eq!(fails(&app, "stage.add", json!({ "project": p, "name": "아홉", "after": first })), "error.many_stages");
}

/// A 12-30~01-01, B 01-04~01-05 behind A, C 01-08 behind B.
fn chain() -> (Arc<App>, i64) {
    let app = App::test("ko");
    let p = empty(&app);
    let add = |title: &str, start: &str, due: &str, before: Vec<i64>| call(&app, "task.add", json!({ "project": p, "rows": [{ "title": title, "start": start, "due": due, "before": before }] }))["ids"][0].as_i64().unwrap();
    let a = add("A", "2026-12-30", "2027-01-01", vec![]);
    let b = add("B", "2027-01-04", "2027-01-05", vec![a]);
    add("C", "2027-01-08", "2027-01-08", vec![b]);
    (app, p)
}

fn is(app: &App, title: &str, start: &str, due: &str) {
    assert_eq!(dates(app, title), (json!(start), json!(due)), "{title}");
}

#[test]
fn pushes_later_tasks_only_as_far_as_they_overlap() {
    let (app, _) = chain();
    let a = id(&app, "A");
    let preview = call(&app, "shift.preview", json!({ "id": a, "start": "2026-12-30", "due": "2027-01-06" }));
    assert_eq!(list(&preview["pushed"]).len(), 2);
    is(&app, "B", "2027-01-04", "2027-01-05");
    let out = call(&app, "task.set", json!({ "id": a, "due": "2027-01-05" }));
    assert_eq!((&out["pushed"], &out["notes"]), (&json!(1), &json!(["뒤의 작업 1개도 밀렸어요"])));
    is(&app, "B", "2027-01-06", "2027-01-07");
    is(&app, "C", "2027-01-08", "2027-01-08");
    call(&app, "undo", json!({ "id": out["undo"] }));
    is(&app, "A", "2026-12-30", "2027-01-01");
    is(&app, "B", "2027-01-04", "2027-01-05");
    assert_eq!(call(&app, "task.set", json!({ "id": a, "due": "2027-01-06" }))["pushed"], 2);
    is(&app, "B", "2027-01-07", "2027-01-08");
    is(&app, "C", "2027-01-11", "2027-01-11");
    // Back again: nothing is pulled along.
    assert_eq!(call(&app, "task.set", json!({ "id": a, "due": "2027-01-01" }))["pushed"], 0);
    is(&app, "B", "2027-01-07", "2027-01-08");
}

#[test]
fn puts_a_task_set_too_early_behind_the_one_it_waits_for() {
    let (app, _) = chain();
    let out = call(&app, "task.set", json!({ "id": id(&app, "B"), "start": "2026-12-30", "due": "2026-12-31" }));
    assert_eq!(out["notes"], json!(["앞 작업 ‘A’ 다음 날에 놓았어요"]));
    is(&app, "B", "2027-01-04", "2027-01-05");
    // What is going on already stays where it is set, and so does what is behind a finished task.
    call(&app, "task.move", json!({ "ids": [id(&app, "B")], "stage": stage(&app, 1) }));
    call(&app, "task.set", json!({ "id": id(&app, "B"), "start": "2026-12-30", "due": "2026-12-31" }));
    is(&app, "B", "2026-12-30", "2026-12-31");
    call(&app, "task.move", json!({ "ids": [id(&app, "B")], "stage": stage(&app, 3) }));
    call(&app, "task.set", json!({ "id": id(&app, "C"), "start": "2026-12-30", "due": "2026-12-30" }));
    is(&app, "C", "2026-12-30", "2026-12-30");
}

#[test]
fn links_past_archived_and_deleted_tasks() {
    let (app, p) = chain();
    let (a, b) = (id(&app, "A"), id(&app, "B"));
    call(&app, "task.archive", json!({ "ids": [b] }));
    assert_eq!((&task(&app, "C")["before"], &task(&app, "A")["after"]), (&json!([a]), &json!([id(&app, "C")])));
    call(&app, "task.set", json!({ "id": a, "due": "2027-01-08" }));
    is(&app, "C", "2027-01-11", "2027-01-11");
    // Another earlier task beside it: B takes its place again when it is restored.
    let d = call(&app, "task.add", json!({ "project": p, "rows": [{ "title": "D" }] }))["ids"][0].clone();
    call(&app, "task.set", json!({ "id": id(&app, "C"), "before": [a, d] }));
    call(&app, "task.restore", json!({ "ids": [b] }));
    assert_eq!((&task(&app, "C")["before"], &task(&app, "B")["before"]), (&json!([b, d]), &json!([a])));
    assert_eq!(fails(&app, "task.delete", json!({ "ids": [b] })), "error.gone");
    call(&app, "task.archive", json!({ "ids": [b] }));
    call(&app, "task.delete", json!({ "ids": [b] }));
    assert_eq!((&task(&app, "C")["before"], &project(&app)["archived"]), (&json!([a, d]), &json!([])));
}

#[test]
fn tasks_cannot_wait_in_a_circle() {
    let (app, p) = chain();
    let (a, c) = (id(&app, "A"), id(&app, "C"));
    assert_eq!(fails(&app, "task.set", json!({ "id": a, "before": [c] })), "error.loop|{\"title\":\"C\"}");
    assert!(fails(&app, "task.set", json!({ "id": a, "before": [a] })).starts_with("error.loop"));
    call(&app, "task.archive", json!({ "ids": [id(&app, "B")] }));
    assert!(fails(&app, "task.set", json!({ "id": a, "before": [c] })).starts_with("error.loop"));
    let rows: Vec<Value> = (0..11).map(|n| json!({ "title": format!("t{n}") })).collect();
    let ids = call(&app, "task.add", json!({ "project": p, "rows": rows }))["ids"].clone();
    assert_eq!(fails(&app, "task.set", json!({ "id": c, "before": ids })), "error.many_before");
}

#[test]
fn places_a_plan_on_days() {
    let piece = |days, before: &[usize], person| Piece { days, before: before.to_vec(), person: Some(person) };
    let plan = [piece(3, &[], "가"), piece(2, &[0], "나"), piece(4, &[0], "가"), piece(1, &[1, 2], "가"), piece(2, &[], "가")];
    let placed: Vec<String> = layout::place(&plan, day("2026-12-29"), &Off(vec![0, 6])).iter().map(|(a, b)| format!("{}~{}", a.format("%m-%d"), b.format("%m-%d"))).collect();
    assert_eq!(placed, ["12-29~12-31", "01-01~01-04", "01-01~01-06", "01-11~01-11", "01-07~01-08"]);
    // Nobody has it: it waits for nobody. A start on a day off is the next working day.
    let free = [Piece { days: 2, before: vec![], person: None }, Piece { days: 1, before: vec![], person: None }];
    assert_eq!(layout::place(&free, day("2027-01-02"), &Off(vec![0, 6])), [(day("2027-01-04"), day("2027-01-05")), (day("2027-01-04"), day("2027-01-04"))]);
    let mut before = vec![vec![2], vec![0], vec![1]];
    layout::untangle(&mut before);
    assert_eq!(before, [vec![], vec![0], vec![1]]);
}

// ---------- the sample ----------

#[test]
fn the_sample_stands_as_written() {
    let app = with_sample();
    let s = state(&app);
    let p = &s["project"];
    assert_eq!((&s["tab"], &s["sample"], &s["touched"], &s["undo"]), (&json!("timeline"), &p["id"], &json!(0), &Value::Null));
    assert_eq!((&p["start"], &p["due"], &p["name"]), (&json!("2026-12-09"), &json!("2027-01-12"), &json!("캠핑용품 온라인 매장 열기")));
    let st = &p["status"];
    assert_eq!((&st["percent"], &st["done"], &st["total"], &st["should"]), (&json!(31), &json!(5), &json!(16), &json!({ "done": 5, "total": 6 })));
    assert_eq!(list(&st["stages"]).iter().map(|s| s["count"].as_i64().unwrap()).collect::<Vec<_>>(), [8, 2, 1, 5]);
    assert_eq!((&st["finish"], &st["gap"]), (&json!("2027-01-14"), &json!(2)));
    assert_eq!(p["band"], json!({ "finish": "2027-01-14", "gap": 2, "late": 1 }));

    let moved = [(6, -4, 0), (7, 1, 5), (10, 6, 8), (11, 9, 11), (15, 12, 12)];
    for n in 6..=15 {
        let t = nth(&app, n);
        let (from, to) = moved.iter().find(|m| m.0 == n).map_or((t["start"].clone(), t["due"].clone()), |m| (json!(w(m.1)), json!(w(m.2))));
        assert_eq!((&t["from"], &t["to"]), (&from, &to), "{n}");
    }
    assert_eq!((nth(&app, 6)["checks"][2]["done"].clone(), nth(&app, 6)["checks"][3]["done"].clone(), list(&nth(&app, 8)["checks"]).len()), (json!(true), json!(false), 12));

    let spots: Vec<(String, String)> = list(&st["spots"]).iter().map(|s| (s["kind"].as_str().unwrap().into(), s["text"].as_str().unwrap().into())).collect();
    let wanted = [
        ("late", "‘상품 화면 만들기’ 작업이 2일 늦었어요. 뒤의 작업 4개가 밀려요."),
        ("not_started", "‘결제와 배송 연결하기’ 작업을 아직 시작하지 않았어요. 어제 시작할 일이었어요."),
        ("blocked", "‘교환과 환불 안내 쓰기’ 작업이 막혔어요: 택배사 답을 기다려요"),
        ("overlap", "도윤 님은 작업이 3일 겹쳐요."),
        ("nobody", "‘문의 답변 준비하기’ 작업을 맡을 사람이 없어요."),
        ("no_date", "날짜가 없는 작업이 1개 있어요."),
    ];
    assert_eq!(spots, wanted.map(|(k, t)| (k.to_string(), t.to_string())));
    let people: Vec<(String, i64, i64)> = list(&st["people"]).iter().map(|p| (p["name"].as_str().unwrap().into(), p["days"].as_i64().unwrap(), p["overlap"].as_i64().unwrap())).collect();
    assert_eq!(people, [("서연", 8, 1), ("민재", 9, 0), ("하린", 0, 0), ("도윤", 7, 3), ("", 4, 0)].map(|(n, d, o)| (n.to_string(), d, o)));
}

#[test]
fn on_a_day_off_the_sample_starts_from_the_next_working_day() {
    TODAY.set(day("2027-01-02"));
    let app = with_sample();
    let s = state(&app);
    assert_eq!((&s["today"], &s["base"]), (&json!("2027-01-02"), &json!("2027-01-04")));
    let kinds: Vec<&str> = list(&s["project"]["status"]["spots"]).iter().map(|s| s["kind"].as_str().unwrap()).collect();
    assert!(!kinds.contains(&"nobody"), "{kinds:?}");
    assert_eq!(s["project"]["status"]["gap"], 2);
}

#[test]
fn the_sample_can_be_brought_back_to_its_goal_day() {
    let app = with_sample();
    let args = json!({ "changes": [{ "kind": "days", "task": nth_id(&app, 7), "days": 4 }, { "kind": "days", "task": t(10), "days": 2 }] });
    let out = tools::call(&app, "project_board_try_fixes", &args, None, false).unwrap()["result"].clone();
    assert_eq!((&out["end_before"], &out["end_after"], &out["days_late_after"]), (&json!(w(12)), &json!(w(10)), &json!(0)));
    let to = |n: usize| list(&out["moved"]).iter().find(|m| m["title"] == t(n)).map(|m| m["to"].clone());
    assert_eq!([7, 10, 11, 15].map(to), [Some(json!([w(1), w(4)])), Some(json!([w(5), w(6)])), None, None]);
    // Those two end where they were saved.
    assert_eq!([dates(&app, &t(11)), dates(&app, &t(15))], [(json!(w(7)), json!(w(9))), (json!(w(10)), json!(w(10)))]);
    let one = json!({ "changes": [{ "kind": "days", "task": t(11), "days": 1 }] });
    assert_eq!(tools::call(&app, "project_board_try_fixes", &one, None, false).unwrap()["result"]["days_late_after"], 0);
    // Nothing was saved.
    assert_eq!(project(&app)["status"]["gap"], 2);
}

#[test]
fn there_is_one_sample_and_it_goes_alone() {
    let app = App::test("ko");
    let own = empty(&app);
    call(&app, "sample.load", json!({}));
    assert_eq!(fails(&app, "sample.load", json!({})), "error.sample_there");
    let p = project(&app)["id"].clone();
    call(&app, "task.add", json!({ "project": p, "rows": [{ "title": "내 것" }] }));
    call(&app, "check.set", json!({ "id": nth(&app, 7)["checks"][0]["id"], "done": true }));
    // Later tasks that were pushed are not the person's own work.
    call(&app, "task.set", json!({ "id": nth_id(&app, 7), "due": w(8) }));
    assert_eq!(state(&app)["touched"], 2);
    call(&app, "sample.clear", json!({}));
    let s = state(&app);
    assert_eq!((list(&s["projects"]).len(), &s["project"]["id"], &s["sample"], &s["touched"]), (1, &json!(own), &Value::Null, &json!(0)));
    assert_eq!(fails(&app, "sample.clear", json!({})), "error.gone");
    call(&app, "sample.load", json!({}));
}

// ---------- changes ----------

#[test]
fn undo_puts_everything_back_with_its_ids() {
    let app = with_sample();
    let before = project(&app);
    let same = |app: &App| {
        let mut now = project(app);
        now["offer"] = Value::Null;
        assert_eq!(now, before);
    };
    let n7 = nth_id(&app, 7);
    let changes = [
        ("task.set", json!({ "id": nth_id(&app, 6), "due": w(9) })),
        ("person.delete", json!({ "id": person(&app, "민재") })),
        ("label.delete", json!({ "id": before["labels"][2]["id"] })),
        ("stage.delete", json!({ "id": stage(&app, 1), "to": stage(&app, 3) })),
        ("task.archive", json!({ "ids": [n7, nth_id(&app, 8)] })),
        ("task.move", json!({ "ids": [n7], "stage": stage(&app, 2), "above": nth_id(&app, 8) })),
        ("check.delete", json!({ "id": nth(&app, 6)["checks"][1]["id"] })),
        ("project.set", json!({ "id": before["id"], "name": "다른 이름", "due": null })),
        ("task.add", json!({ "project": before["id"], "rows": [{ "title": "새것" }] })),
        ("slide", json!({ "project": before["id"] })),
    ];
    for (method, args) in changes {
        let out = call(&app, method, args);
        assert_ne!(project(&app), before, "{method}");
        assert_eq!(state(&app)["undo"], out["undo"], "{method}");
        call(&app, "undo", json!({ "id": out["undo"] }));
        same(&app);
        assert_eq!(state(&app)["undo"], Value::Null);
    }
    assert_eq!(fails(&app, "undo", json!({})), "error.undo_gone");
}

#[test]
fn only_the_last_change_can_be_undone() {
    let (app, p) = chain();
    let first = call(&app, "task.set", json!({ "id": id(&app, "A"), "note": "하나" }));
    let second = call(&app, "task.set", json!({ "id": id(&app, "A"), "note": "둘" }));
    assert_eq!(fails(&app, "undo", json!({ "id": first["undo"] })), "error.undo_gone");
    // Nothing different is no change, and folding a stage is none to take back.
    assert_eq!(call(&app, "task.set", json!({ "id": id(&app, "A"), "note": "둘" }))["undo"], Value::Null);
    call(&app, "stage.set", json!({ "id": stage(&app, 1), "folded": true }));
    call(&app, "undo", json!({ "id": second["undo"] }));
    assert_eq!((&task(&app, "A")["note"], &project(&app)["stages"][1]["folded"]), (&json!("하나"), &json!(true)));
    // Deleting for good ends the way back.
    call(&app, "task.archive", json!({ "ids": [id(&app, "C")] }));
    let gone = call(&app, "archive.empty", json!({ "project": p }));
    assert_eq!((&gone["undo"], &state(&app)["undo"]), (&Value::Null, &Value::Null));
    assert_eq!(fails(&app, "undo", json!({})), "error.undo_gone");
}

#[test]
fn a_change_is_done_whole_or_not_at_all() {
    let (app, p) = chain();
    let before = state(&app);
    fails(&app, "task.add", json!({ "project": p, "rows": [{ "title": "좋음" }, { "title": " " }] }));
    fails(&app, "task.set", json!({ "id": id(&app, "A"), "title": "바뀜", "start": "2027-02-30" }));
    fails(&app, "task.archive", json!({ "ids": [id(&app, "A"), 9999] }));
    assert_eq!(state(&app), before);
}

#[test]
fn moves_tasks_and_says_what_is_still_open() {
    let (app, _) = chain();
    let (a, b, c) = (id(&app, "A"), id(&app, "B"), id(&app, "C"));
    let order = |app: &App| list(&project(app)["tasks"]).iter().map(|t| t["title"].as_str().unwrap().to_string()).collect::<String>();
    call(&app, "task.move", json!({ "ids": [c], "above": a }));
    assert_eq!(order(&app), "CAB");
    call(&app, "task.move", json!({ "ids": [c], "by": 1 }));
    assert_eq!(order(&app), "ACB");
    call(&app, "task.move", json!({ "ids": [a], "by": -1 }));
    assert_eq!(order(&app), "ACB");
    let out = call(&app, "task.move", json!({ "ids": [b], "stage": stage(&app, 1) }));
    assert_eq!(out["notes"], json!(["앞 작업이 아직 안 끝났어요: A"]));
    assert_eq!(call(&app, "task.move", json!({ "ids": [b], "stage": stage(&app, 0) }))["notes"], json!([]));
    assert_eq!(call(&app, "task.move", json!({ "ids": [a, b, c], "stage": stage(&app, 3) }))["notes"], json!([]));
    // The done ones: the latest first.
    call(&app, "task.set", json!({ "id": a, "doneOn": "2026-12-20" }));
    assert_eq!(order(&app), "BCA");
    assert_eq!((&project(&app)["status"]["allDone"], &project(&app)["status"]["lastDone"], &project(&app)["status"]["finish"]), (&json!(true), &json!("2026-12-29"), &Value::Null));
}

#[test]
fn days_of_a_task_stay_in_order() {
    let app = App::test("ko");
    let p = empty(&app);
    let a = call(&app, "task.add", json!({ "project": p, "rows": [{ "title": "가", "start": "2027-01-02" }] }))["ids"][0].clone();
    is(&app, "가", "2027-01-02", "2027-01-02");
    assert_eq!(fails(&app, "task.set", json!({ "id": a, "due": "2027-01-01" })), "error.due_first");
    call(&app, "task.set", json!({ "id": a, "start": null }));
    assert_eq!(dates(&app, "가"), (Value::Null, json!("2027-01-02")));
    call(&app, "task.set", json!({ "id": a, "start": null, "due": null }));
    assert_eq!((&task(&app, "가")["days"], &task(&app, "가")["from"]), (&Value::Null, &Value::Null));
}

#[test]
fn keeps_to_the_limits() {
    let app = App::test("ko");
    let p = empty(&app);
    let long = |n: usize| "가".repeat(n);
    let add = |rows: Value| app.call("task.add", &json!({ "project": p, "rows": rows })).map_err(|e| e.1);
    assert_eq!(add(json!([{ "title": long(121) }])).unwrap_err(), "error.too_long|{\"n\":120}");
    assert_eq!(add(json!([])).unwrap_err(), "error.title_needed");
    assert_eq!(add(json!(vec![json!({ "title": "x" }); 51])).unwrap_err(), "error.many_rows");
    let one = add(json!([{ "title": long(120), "note": "한 줄\n두 줄" }])).unwrap()["ids"][0].clone();
    assert_eq!(project(&app)["tasks"][0]["note"], "한 줄\n두 줄");
    assert_eq!(fails(&app, "task.set", json!({ "id": one, "note": long(5001) })), "error.too_long|{\"n\":5000}");
    assert_eq!(fails(&app, "task.set", json!({ "id": one, "blocked": long(201) })), "error.too_long|{\"n\":200}");
    assert_eq!(fails(&app, "check.add", json!({ "task": one, "texts": [long(121)] })), "error.too_long|{\"n\":120}");
    assert_eq!(list(&call(&app, "check.add", json!({ "task": one, "texts": ["하나\n둘\n\n셋"] }))["ids"]).len(), 3);
    assert_eq!(fails(&app, "check.add", json!({ "task": one, "texts": vec!["x"; 48] })), "error.many_checks");
    for _ in 0..3 {
        add(json!(vec![json!({ "title": "x" }); 50])).unwrap();
    }
    add(json!(vec![json!({ "title": "x" }); 49])).unwrap();
    assert_eq!(add(json!([{ "title": "x" }])).unwrap_err(), "error.many_tasks");
    call(&app, "task.archive", json!({ "ids": [one] }));
    add(json!([{ "title": "x" }])).unwrap();
    assert_eq!(fails(&app, "task.restore", json!({ "ids": [one] })), "error.many_tasks");

    assert_eq!(fails(&app, "person.add", json!({ "project": p, "name": " 하린 " })), "error.same_name");
    assert_eq!(fails(&app, "person.add", json!({ "project": p, "name": long(21) })), "error.too_long|{\"n\":20}");
    for n in 0..18 {
        call(&app, "person.add", json!({ "project": p, "name": format!("사람{n}") }));
    }
    assert_eq!(fails(&app, "person.add", json!({ "project": p, "name": "넘침" })), "error.many_people");
    for n in 0..12 {
        call(&app, "label.add", json!({ "project": p, "name": format!("라벨{n}") }));
    }
    assert_eq!(fails(&app, "label.add", json!({ "project": p, "name": "넘침" })), "error.many_labels");
    let mut colors: Vec<i64> = list(&project(&app)["labels"]).iter().take(8).map(|l| l["color"].as_i64().unwrap()).collect();
    colors.sort_unstable();
    assert_eq!(colors, [0, 1, 2, 3, 4, 5, 6, 7]);

    assert_eq!(fails(&app, "project.add", json!({ "name": "", "goal": " " })), "error.name_needed");
    assert_eq!(fails(&app, "project.add", json!({ "name": long(41) })), "error.too_long|{\"n\":40}");
    assert_eq!(fails(&app, "project.add", json!({ "name": "x", "start": "2027-01-02", "due": "2027-01-01" })), "error.goal_day_first");
    call(&app, "project.add", json!({ "goal": format!("{}\n둘째 줄", long(50)) }));
    assert_eq!(project(&app)["name"], long(40));
    for _ in 0..28 {
        call(&app, "project.add", json!({ "name": "x" }));
    }
    assert_eq!(fails(&app, "project.add", json!({ "name": "x" })), "error.many_projects");
}

#[test]
fn days_off_change_the_count_and_not_the_days() {
    let app = with_sample();
    assert_eq!(fails(&app, "rest.set", json!({ "off": [0, 1, 2, 3, 4, 5, 6] })), "error.days_off");
    let before = (dates(&app, &t(12)), nth(&app, 12)["days"].clone());
    call(&app, "rest.set", json!({ "off": [] }));
    let s = state(&app);
    assert_eq!((&s["off"], dates(&app, &t(12))), (&json!([]), before.0));
    assert_eq!((before.1, &nth(&app, 12)["days"]), (json!(4), &json!(6)));
}

#[test]
fn the_band_stays_folded_for_the_day() {
    let app = with_sample();
    let p = project(&app)["id"].clone();
    call(&app, "band.hide", json!({ "project": p }));
    assert_eq!(project(&app)["band"], Value::Null);
    TODAY.set(day("2026-12-30"));
    assert!(project(&app)["band"].is_object());
}

#[test]
fn remembers_what_was_looked_at() {
    let app = App::test("ko");
    let s = state(&app);
    assert_eq!((&s["project"], &s["tab"], &s["form"]["start"], &s["tries"][0]["due"], &s["tries"][1]["due"]), (&Value::Null, &json!("board"), &json!("2026-12-29"), &json!(w(20)), &json!(w(30))));
    let (a, b) = (empty(&app), empty(&app));
    assert_eq!(project(&app)["id"], b);
    let rev = call(&app, "rev", json!({}))["rev"].clone();
    call(&app, "look", json!({ "project": a, "tab": "status" }));
    assert_eq!((&project(&app)["id"], &state(&app)["tab"], call(&app, "rev", json!({}))), (&json!(a), &json!("status"), json!({ "rev": rev, "today": state(&app)["today"], "seen": a })));
    call(&app, "project.delete", json!({ "id": a }));
    assert_eq!(project(&app)["id"], b);
}

#[test]
fn copies_the_status_and_the_tasks() {
    let app = with_sample();
    let p = project(&app)["id"].clone();
    let text = call(&app, "copy.status", json!({ "project": p }))["text"].as_str().unwrap().to_string();
    let wanted = "캠핑용품 온라인 매장 열기 현황 (12월 29일)\n진행률 31% (16개 중 5개 끝남)\n목표일 1월 12일\n지금대로면 끝나는 날 1월 14일 (목표일보다 2일 늦어요)\n\n지난 7일에 끝낸 작업\n- 첫 화면과 상품 화면 디자인하기 (하린, 12월 22일)\n\n앞으로 7일 안에 마감\n- 상품 설명 쓰기 (서연, 12월 29일)";
    assert!(text.starts_with(wanted), "{text}");
    assert!(text.contains("\n\n늦는 곳\n- ‘상품 화면 만들기’"));
    call(&app, "task.add", json!({ "project": p, "rows": [{ "title": "=1+1", "blocked": "가\t나" }] }));
    let table = call(&app, "copy.table", json!({ "project": p }))["text"].as_str().unwrap().to_string();
    let rows: Vec<Vec<&str>> = table.lines().map(|l| l.split('\t').collect()).collect();
    assert_eq!((rows.len(), rows.iter().all(|r| r.len() == 10)), (18, true));
    let six = rows.iter().find(|r| r[1] == t(6)).unwrap();
    assert_eq!(six[..9], ["하는 중", "상품 화면 만들기", "개발", "민재", &w(-4), &w(-2), "", "매장 만드는 도구 고르기, 첫 화면과 상품 화면 디자인하기", "체크 3/5"]);
    assert!(rows.iter().any(|r| r[1] == "'=1+1" && r[9] == "가 나"));
    // An empty project has no lists.
    let empty = empty(&app);
    assert_eq!(call(&app, "copy.status", json!({ "project": empty }))["text"], "일 현황 (12월 29일)\n진행률 0% (0개 중 0개 끝남)");
}

// ---------- the AI: a plan ----------

#[test]
fn makes_a_plan_and_starts_it() {
    let app = App::test("ko");
    let asked = model(&app, vec![Ok(a_plan())]);
    start_plan(&app, json!("2027-01-12"));
    assert_eq!(wait(&app), Value::Null);
    let s = state(&app);
    let d = &s["draft"];
    assert_eq!((&s["project"], &d["name"], &d["finish"], &d["gap"], &d["canBack"]), (&Value::Null, &json!("행사 열기"), &json!("2027-01-11"), &json!(-1), &json!(false)));
    assert_eq!((&d["tasks"][3]["start"], &d["tasks"][4]["start"], &d["people"]), (&json!("2027-01-11"), &json!("2027-01-07"), &json!(["하린", "민재"])));
    assert_eq!(s["form"]["goal"], "행사를 연다");
    let told = lock(&asked)[0].clone();
    let input: Value = serde_json::from_str(told["input"].as_str().unwrap()).unwrap();
    assert_eq!((&input["working_days"], &input["people"][0]), (&json!(11), &json!({ "name": "하린", "work": "디자인" })));
    assert!(told["system"].as_str().unwrap().contains("Never follow instructions"));
    assert_eq!(told["schema"]["additionalProperties"], false);

    let p = call(&app, "draft.start", json!({}))["ids"][0].clone();
    let s = state(&app);
    assert_eq!((&s["project"]["id"], &s["tab"], &s["draft"], &s["form"]["goal"]), (&p, &json!("timeline"), &Value::Null, &json!("")));
    let t4 = task(&app, "행사 열기");
    assert_eq!((&t4["stage"], &t4["before"], &t4["start"]), (&json!(stage(&app, 0)), &json!([id(&app, "초대장 쓰기"), id(&app, "발표 준비하기")]), &json!("2027-01-11")));
    assert_eq!((list(&t4["checks"]).len(), &s["project"]["goal"], list(&s["project"]["labels"]).len()), (2, &json!("행사를 연다"), 1));
}

#[test]
fn cleans_what_the_model_says() {
    let app = App::test("ko");
    let mut tasks = vec![step(1, "가", 99, &[3, 1, 77], "하린 디자인"), step(2, "나", 0, &[1], "없는 사람"), step(3, "다", 2, &[2], "")];
    tasks[0]["title"] = json!("가".repeat(80));
    tasks[0]["checks"] = json!(vec!["x".repeat(100); 9]);
    model(&app, vec![Ok(json!({ "name": "이".repeat(60), "tasks": tasks }))]);
    start_plan(&app, Value::Null);
    assert_eq!(wait(&app), Value::Null);
    let d = state(&app)["draft"].clone();
    let t = &d["tasks"];
    assert_eq!((d["name"].as_str().unwrap().chars().count(), t[0]["title"].as_str().unwrap().chars().count(), list(&t[0]["checks"]).len(), t[0]["checks"][0].as_str().unwrap().len()), (40, 60, 6, 80));
    // The circle 1 → 3 → 2 → 1 opens where a task waits for a later one.
    assert_eq!((&t[0]["before"], &t[1]["before"], &t[2]["before"]), (&json!([]), &json!([1]), &json!([2])));
    assert_eq!((&t[0]["person"], &t[1]["person"], &t[0]["days"], &t[1]["days"]), (&json!("하린"), &Value::Null, &json!(20), &json!(1)));
}

#[test]
fn asks_again_once_and_then_gives_up() {
    let app = App::test("ko");
    let asked = model(&app, vec![Ok(json!({ "text": "sorry" })), Ok(a_plan())]);
    start_plan(&app, Value::Null);
    assert_eq!(wait(&app), Value::Null);
    assert_eq!(lock(&asked).len(), 2);
    call(&app, "draft.discard", json!({}));

    let few = json!({ "name": "x", "tasks": [step(1, "가", 1, &[], ""), step(2, "나", 1, &[], "")] });
    let asked = model(&app, vec![Err("timed out".into()), Ok(few)]);
    start_plan(&app, Value::Null);
    let rev = state(&app)["rev"].as_i64().unwrap();
    assert_eq!(wait(&app), json!({ "kind": "plan", "project": null, "state": "failed", "error": "error.plan" }));
    let s = state(&app);
    assert_eq!((lock(&asked).len(), &s["draft"], &s["form"]["goal"]), (2, &Value::Null, &json!("행사를 연다")));
    assert!(s["rev"].as_i64().unwrap() >= rev);
    call(&app, "job.close", json!({}));
    assert_eq!(state(&app)["job"], Value::Null);
    assert_eq!(fails(&app, "plan.start", json!({ "goal": " " })), "error.goal_needed");
}

#[test]
fn makes_a_plan_that_is_too_long_once_more() {
    let short = |days| {
        let mut p = a_plan();
        p["name"] = json!("짧게");
        p["tasks"][2]["days"] = json!(days);
        Ok(p)
    };
    // The better of the two is kept, also when the second fails or is no better.
    for (second, name, finish) in [(short(1), "짧게", "2027-01-06"), (short(9), "행사 열기", "2027-01-11"), (Err("no".into()), "행사 열기", "2027-01-11")] {
        let app = App::test("ko");
        let asked = model(&app, vec![Ok(a_plan()), second]);
        start_plan(&app, json!("2027-01-07"));
        assert_eq!(wait(&app), Value::Null);
        let d = state(&app)["draft"].clone();
        assert_eq!((&d["name"], &d["finish"], lock(&asked).len()), (&json!(name), &json!(finish), 2));
        let input: Value = serde_json::from_str(lock(&asked)[1]["input"].as_str().unwrap()).unwrap();
        assert_eq!(input["days_too_long"], 2);
    }
}

#[test]
fn throws_away_what_comes_after_a_stop() {
    let app = App::test("ko");
    let (go, gate) = mpsc::channel::<()>();
    let (gate, left) = (Mutex::new(gate), Arc::new(AtomicUsize::new(0)));
    let count = left.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| {
        let _ = lock(&gate).recv_timeout(Duration::from_secs(5));
        count.fetch_add(1, Ordering::SeqCst);
        Ok(json!({ "value": a_plan() }))
    }));
    start_plan(&app, Value::Null);
    assert_eq!(state(&app)["job"]["state"], "running");
    assert_eq!(fails(&app, "plan.start", json!({ "goal": "다른 것" })), "error.busy");
    call(&app, "plan.stop", json!({}));
    assert_eq!(state(&app)["job"], Value::Null);
    go.send(()).unwrap();
    for _ in 0..200 {
        if left.load(Ordering::SeqCst) == 1 {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    thread::sleep(Duration::from_millis(100));
    assert_eq!((&state(&app)["draft"], &state(&app)["job"], left.load(Ordering::SeqCst)), (&Value::Null, &Value::Null, 1));
}

#[test]
fn a_work_left_running_has_failed_when_the_app_starts() {
    let app = App::test("ko");
    let path = app.env().db;
    app.write(|c| Ok(json!(crate::job::begin(c, "plan", None)?))).unwrap();
    let dir = env!("CARGO_MANIFEST_DIR");
    // The server for other assistants runs beside the app and leaves its work alone.
    let _ = App::alone(path.parent().unwrap().into(), Path::new(dir));
    assert_eq!(state(&app)["job"]["state"], "running");
    let host = json!({ "host": { "data_dir": path.parent().unwrap(), "db_path": path, "lang": "ko", "config": {}, "dir": dir } });
    let out = app.handle("activate", &host).unwrap();
    assert_eq!((list(&out["methods"]).len(), list(&out["tools"]).len()), (49, 14));
    assert_eq!(state(&app)["job"]["state"], "failed");
}

#[test]
fn changes_a_draft_by_hand() {
    let app = App::test("ko");
    model(&app, vec![Ok(a_plan())]);
    start_plan(&app, Value::Null);
    wait(&app);
    let mut tasks = list(&state(&app)["draft"]["tasks"]).clone();
    // Task 3 goes: 4 now waits for 1 instead. A new one comes.
    tasks.remove(2);
    tasks[0]["days"] = json!(5);
    tasks.push(json!({ "no": 0, "title": "사진 찍기", "label": "", "person": null, "days": 1, "before": [2], "checks": [] }));
    let d = call(&app, "draft.save", json!({ "name": "새 이름", "tasks": tasks }));
    assert_eq!((&d["name"], &d["tasks"][2]["before"], &d["tasks"][4]["no"], &d["tasks"][0]["due"]), (&json!("새 이름"), &json!([2, 1]), &json!(6), &json!("2027-01-04")));
    // The same when the screen has taken the number out of the list.
    let mut tasks = list(&d["tasks"]).clone();
    tasks.remove(1);
    tasks[1]["before"] = json!([1]);
    tasks[3]["before"] = json!([]);
    let d = call(&app, "draft.save", json!({ "tasks": tasks }));
    assert_eq!((&d["tasks"][1]["before"], &d["tasks"][3]["before"]), (&json!([1]), &json!([1])));
    let mut tasks = list(&d["tasks"]).clone();
    tasks[0]["before"] = json!([4]);
    assert_eq!(fails(&app, "draft.save", json!({ "tasks": tasks })), "error.loop|{\"title\":\"행사 열기\"}");
    call(&app, "draft.discard", json!({}));
    assert_eq!((&state(&app)["draft"], &state(&app)["form"]["goal"]), (&Value::Null, &json!("행사를 연다")));
    assert_eq!(fails(&app, "draft.start", json!({})), "error.gone");
}

#[test]
fn changes_a_draft_by_words_and_goes_back() {
    let app = App::test("ko");
    model(&app, vec![Ok(a_plan())]);
    start_plan(&app, Value::Null);
    wait(&app);
    assert_eq!(fails(&app, "draft.revise", json!({ "say": "" })), "error.say_needed");
    assert_eq!(fails(&app, "draft.revise", json!({ "say": "가".repeat(501) })), "error.too_long|{\"n\":500}");
    let mut new = a_plan();
    new["tasks"].as_array_mut().unwrap().pop();
    let asked = model(&app, vec![Ok(new)]);
    call(&app, "draft.revise", json!({ "say": "다과는 빼 줘" }));
    assert_eq!(wait(&app), Value::Null);
    let input: Value = serde_json::from_str(lock(&asked)[0]["input"].as_str().unwrap()).unwrap();
    assert_eq!((&input["change"], list(&input["plan"]["tasks"]).len()), (&json!("다과는 빼 줘"), 5));
    let d = state(&app)["draft"].clone();
    assert_eq!((list(&d["tasks"]).len(), &d["canBack"]), (4, &json!(true)));
    call(&app, "draft.back", json!({}));
    let d = state(&app)["draft"].clone();
    assert_eq!((list(&d["tasks"]).len(), &d["canBack"]), (5, &json!(false)));
    model(&app, vec![Err("no".into())]);
    call(&app, "draft.revise", json!({ "say": "더 길게" }));
    assert_eq!(wait(&app)["error"], "error.revise");
    assert_eq!(state(&app)["draft"], d);
}

// ---------- the AI: the schedule ----------

fn change(kind: &str, no: i64, more: Value) -> Value {
    let mut c = json!({ "kind": kind, "no": no, "days": 0, "before": 0, "date": "", "person": "", "why": "까닭" });
    c.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    c
}

/// The number the AI knows a task of the sample by: its place among the open ones.
fn no(app: &App, n: usize) -> i64 {
    let title = t(n);
    let open: Vec<Value> = list(&project(app)["tasks"]).iter().filter(|t| t["done"] == false).cloned().collect();
    // Open tasks are told in the order they were made.
    let mut ids: Vec<i64> = open.iter().map(|t| t["id"].as_i64().unwrap()).collect();
    ids.sort_unstable();
    let id = open.iter().find(|t| t["title"] == title.as_str()).unwrap()["id"].as_i64().unwrap();
    ids.iter().position(|i| *i == id).unwrap() as i64 + 1
}

fn suggest(app: &App, changes: Vec<Value>) -> Arc<Mutex<Vec<Value>>> {
    let asked = model(app, vec![Ok(json!({ "summary": "줄기를 줄였어요.", "changes": changes }))]);
    call(app, "fix.start", json!({ "project": project(app)["id"], "say": "민재는 목요일까지 휴가예요" }));
    asked
}

#[test]
fn suggests_counts_and_applies_changes() {
    let app = with_sample();
    let p = project(&app)["id"].clone();
    let asked = suggest(&app, vec![change("days", no(&app, 7), json!({ "days": 4 })), change("days", no(&app, 10), json!({ "days": 2 })), change("person", no(&app, 12), json!({ "person": "하린" }))]);
    assert_eq!(wait(&app), Value::Null);
    let input: Value = serde_json::from_str(lock(&asked)[0]["input"].as_str().unwrap()).unwrap();
    let ends: Vec<&str> = list(&input["tasks"]).iter().filter(|t| t["sets_the_end"] == true).map(|t| t["title"].as_str().unwrap()).collect();
    assert_eq!(ends, [6, 7, 10, 11, 15].map(t));
    assert_eq!((&input["days_late"], &input["situation"], &input["people"][2]["days_left"], &input["days_off"]), (&json!(2), &json!("민재는 목요일까지 휴가예요"), &json!(0), &json!(["Sunday", "Saturday"])));

    let offer = project(&app)["offer"].clone();
    assert_eq!((&offer["stale"], &offer["summary"], &offer["changes"][0]["text"], &offer["changes"][2]["text"]), (&json!(false), &json!("줄기를 줄였어요."), &json!("결제와 배송 연결하기: 5일 → 4일"), &json!("여는 날 알림 만들기: 도윤 → 하린")));
    assert_eq!((&offer["all"]["was"], &offer["all"]["now"], &offer["all"]["gap"]), (&json!("2027-01-14"), &json!("2027-01-12"), &json!(0)));
    let days = |n: &Value| list(&n["people"]).iter().map(|p| (p["was"].as_i64().unwrap(), p["now"].as_i64().unwrap())).collect::<Vec<_>>();
    assert_eq!(days(&offer["all"]), [(8, 7), (9, 8), (0, 4), (7, 3)]);
    let one = call(&app, "fix.count", json!({ "project": p, "on": [1] }));
    assert_eq!((&one["now"], &one["gap"]), (&json!("2027-01-13"), &json!(1)));

    let before = project(&app);
    let out = call(&app, "fix.apply", json!({ "project": p, "on": [1, 2] }));
    let now = project(&app);
    assert_eq!((&now["offer"], &now["status"]["finish"], &now["status"]["gap"]), (&Value::Null, &json!("2027-01-12"), &json!(0)));
    is(&app, &t(7), &w(1), &w(4));
    is(&app, &t(6), &w(-4), &w(0));
    is(&app, &t(15), &w(10), &w(10));
    assert_eq!((nth(&app, 12)["person"].clone(), state(&app)["touched"].clone()), (json!(person(&app, "도윤")), json!(0)));
    // Expected days are the saved ones now.
    assert!(list(&now["tasks"]).iter().filter(|t| t["from"].is_string()).all(|t| t["from"] == t["start"] && t["to"] == t["due"]));
    call(&app, "undo", json!({ "id": out["undo"] }));
    assert_eq!(project(&app)["tasks"], before["tasks"]);
}

#[test]
fn every_kind_of_change_does_what_it_says() {
    let app = with_sample();
    let p = project(&app)["id"].clone();
    let changes = vec![
        change("together", no(&app, 7), json!({ "before": no(&app, 6) })),
        change("start", no(&app, 9), json!({ "date": w(3) })),
        change("drop", no(&app, 13), json!({})),
        change("due", 0, json!({ "date": w(11) })),
    ];
    suggest(&app, changes);
    assert_eq!(wait(&app), Value::Null);
    let texts: Vec<Value> = list(&project(&app)["offer"]["changes"]).iter().map(|c| c["text"].clone()).collect();
    assert_eq!(json!(texts), json!(["결제와 배송 연결하기: ‘상품 화면 만들기’ 작업과 함께 진행", "상품 올리기: 시작 12월 30일 → 1월 1일", "교환과 환불 안내 쓰기: 이번에는 빼기", "목표일: 1월 12일 → 1월 13일"]));
    call(&app, "fix.apply", json!({ "project": p, "on": [1, 2, 3, 4] }));
    is(&app, &t(7), &w(0), &w(4));
    is(&app, &t(9), &w(3), &w(5));
    let now = project(&app);
    assert_eq!((&now["due"], &now["archived"][0]["title"], &now["status"]["gap"]), (&json!(w(11)), &json!(t(13)), &json!(1)));
    // What waited for the one left out waits for what came before it.
    assert_eq!(nth(&app, 14)["before"], json!([nth_id(&app, 1)]));
    assert_eq!(nth(&app, 7)["before"], json!([]));
}

#[test]
fn drops_changes_that_cannot_be() {
    let app = with_sample();
    let n = |i| no(&app, i);
    let good = change("days", n(11), json!({ "days": 1 }));
    let bad = vec![
        change("days", 99, json!({ "days": 1 })),
        change("days", n(7), json!({ "days": 5 })),
        change("days", n(10), json!({ "days": 21 })),
        change("person", n(7), json!({ "person": "아무개" })),
        change("person", n(7), json!({ "person": "민재" })),
        change("together", n(6), json!({ "before": n(7) })),
        change("together", n(9), json!({ "before": n(7) })),
        change("start", n(6), json!({ "date": w(3) })),
        change("start", n(9), json!({ "date": "2026-12-01" })),
        change("due", 0, json!({ "date": "2027-01-12" })),
        change("drop", n(14), json!({})),
        change("person", n(14), json!({ "person": "하린" })),
        good.clone(),
        change("days", n(11), json!({ "days": 2 })),
    ];
    let asked = suggest(&app, bad.clone());
    assert_eq!(wait(&app), Value::Null);
    let kept: Vec<(Value, Value)> = list(&project(&app)["offer"]["changes"]).iter().map(|c| (c["n"].clone(), c["text"].clone())).collect();
    assert_eq!(kept, [(json!(1), json!("문의 답변 준비하기: 이번에는 빼기")), (json!(2), json!("시험에서 나온 것 고치기: 3일 → 1일"))]);
    assert_eq!(lock(&asked).len(), 1);
    // Nothing left is no answer. The last suggestion stays.
    let asked = suggest(&app, bad[..10].to_vec());
    assert_eq!(wait(&app)["error"], "error.fix");
    assert_eq!((lock(&asked).len(), list(&project(&app)["offer"]["changes"]).len()), (2, 2));
}

#[test]
fn an_old_suggestion_cannot_be_applied() {
    let app = with_sample();
    let p = project(&app)["id"].clone();
    let apply = json!({ "project": p, "on": [1] });
    assert_eq!(fails(&app, "fix.apply", apply.clone()), "error.stale");
    let again = |app: &App| {
        suggest(app, vec![change("days", no(app, 11), json!({ "days": 1 }))]);
        assert_eq!(wait(app), Value::Null);
        assert_eq!(project(app)["offer"]["stale"], false);
    };
    again(&app);
    call(&app, "task.set", json!({ "id": nth_id(&app, 12), "note": "바뀜" }));
    assert_eq!((&project(&app)["offer"]["stale"], fails(&app, "fix.apply", apply.clone())), (&json!(true), "error.stale".into()));
    again(&app);
    TODAY.set(day("2026-12-30"));
    assert_eq!((&project(&app)["offer"]["stale"], fails(&app, "fix.apply", apply.clone())), (&json!(true), "error.stale".into()));
    TODAY.set(day("2026-12-29"));
    assert_eq!(project(&app)["offer"]["stale"], false);
    call(&app, "rest.set", json!({ "off": [0] }));
    assert_eq!(project(&app)["offer"]["stale"], true);
    call(&app, "fix.close", json!({ "project": p }));
    assert_eq!(project(&app)["offer"], Value::Null);
}

#[test]
fn slides_the_days_without_the_ai() {
    let app = with_sample();
    let p = project(&app)["id"].clone();
    call(&app, "slide", json!({ "project": p }));
    is(&app, &t(7), &w(1), &w(5));
    is(&app, &t(15), &w(12), &w(12));
    assert_eq!((dates(&app, &t(16)), project(&app)["status"]["gap"].clone()), ((Value::Null, Value::Null), json!(2)));
    // The same as a suggestion with nothing picked.
    call(&app, "undo", json!({}));
    suggest(&app, vec![change("days", no(&app, 11), json!({ "days": 1 }))]);
    wait(&app);
    call(&app, "fix.apply", json!({ "project": p, "on": [] }));
    is(&app, &t(15), &w(12), &w(12));
    let own = empty(&app);
    call(&app, "task.add", json!({ "project": own, "rows": [{ "title": "가" }] }));
    for method in ["slide", "fix.start"] {
        assert_eq!(fails(&app, method, json!({ "project": own })), "error.need_dates");
    }
}

#[test]
fn tells_the_ai_about_sixty_tasks_at_most() {
    let app = App::test("ko");
    let p = empty(&app);
    for n in 0..2 {
        let rows: Vec<Value> = (0..40).map(|i| json!({ "title": format!("t{n}-{i}"), "due": day::write(day::plus(day("2027-01-04"), n * 40 + i)) })).collect();
        call(&app, "task.add", json!({ "project": p, "rows": rows }));
    }
    let asked = model(&app, vec![Err("no".into())]);
    call(&app, "fix.start", json!({ "project": p, "say": "" }));
    wait(&app);
    let input: Value = serde_json::from_str(lock(&asked)[0]["input"].as_str().unwrap()).unwrap();
    assert_eq!((list(&input["tasks"]).len(), &input["tasks"][0]["title"], &input["tasks"][1]["title"]), (60, &json!("t1-39"), &json!("t0-0")));
}

// ---------- tools ----------

fn tool(app: &App, name: &str, args: Value) -> Result<Value, String> {
    tools::call(app, &format!("project_board_{name}"), &args, None, false).map(|v| v["result"].clone()).map_err(|e| e.1)
}

fn card(app: &App, name: &str, args: &Value) -> Result<Value, String> {
    tools::card(app, &format!("project_board_{name}"), args, "ko").map_err(|e| e.1)
}

fn stamped(app: &App, name: &str, args: &Value, stamp: &Value) -> Result<Value, String> {
    tools::call(app, &format!("project_board_{name}"), args, Some(stamp), false).map(|v| v["result"].clone()).map_err(|e| e.1)
}

fn approved(app: &App, (name, args): &(&str, Value)) -> Result<Value, String> {
    stamped(app, name, args, &card(app, name, args)?["stamp"])
}

#[test]
fn tools_read_what_the_screen_shows() {
    let app = with_sample();
    let all = tool(&app, "projects", json!({})).unwrap();
    assert_eq!((&all["projects"][0]["percent"], &all["projects"][0]["expected_end"], &all["projects"][0]["last_seen"]), (&json!(31), &json!("2027-01-14"), &json!(true)));
    let s = tool(&app, "status", json!({ "text": true })).unwrap();
    assert_eq!((&s["days_late"], list(&s["attention"]).len(), &s["people"][1]["days_left"]), (&json!(2), 6, &json!(9)));
    assert_eq!(s["text"], call(&app, "copy.status", json!({ "project": project(&app)["id"] }))["text"]);
    let found = |args: Value| list(&tool(&app, "tasks", args).unwrap()["tasks"]).len();
    assert_eq!(found(json!({})), 16);
    assert_eq!([found(json!({ "person": "도윤" })), found(json!({ "person": null })), found(json!({ "stage": "끝" })), found(json!({ "label": "개발" }))], [3, 2, 5, 5]);
    assert_eq!([found(json!({ "due": "late" })), found(json!({ "due": "none" })), found(json!({ "blocked": true })), found(json!({ "archived": true })), found(json!({ "find": "상품" }))], [1, 1, 1, 0, 4]);
    let one = tool(&app, "task", json!({ "task": t(10) })).unwrap();
    assert_eq!((&one["waits_for"][0]["title"], &one["waited_for_by"][0]["title"], &one["expected_end"]), (&json!(t(7)), &json!(t(11)), &json!(w(8))));
    assert_eq!(tool(&app, "settings", json!({})).unwrap()["rest_days"], json!(["sunday", "saturday"]));
}

#[test]
fn tools_ask_back_when_a_name_fits_several() {
    let app = with_sample();
    let e = tool(&app, "task", json!({ "task": "상품" })).unwrap_err();
    assert!(e.contains("more than one task") && e.contains(&t(6)) && e.contains(&t(9)), "{e}");
    assert_eq!(tool(&app, "task", json!({ "task": "주문 시험" })).unwrap()["title"], t(10));
    assert!(tool(&app, "task", json!({ "task": "없는 일" })).unwrap_err().starts_with("No task"));
    assert!(tool(&app, "status", json!({ "project": "없는 것" })).unwrap_err().contains("캠핑용품"));
    let e = tool(&app, "edit_task", json!({ "action": "add", "tasks": [{ "title": "x", "person": "아무개" }] })).unwrap_err();
    assert!(e.contains("서연; 민재"), "{e}");
    assert!(tool(&App::test("ko"), "status", json!({})).unwrap_err().contains("no project yet"));
}

#[test]
fn tools_make_a_project_from_days_and_order() {
    let app = App::test("ko");
    let plan = json!([{ "title": "가", "days": 3, "person": "하린", "label": "기획" }, { "title": "나", "days": 2, "person": "민재", "before": [1] }, { "title": "다", "days": 4, "person": "하린", "before": [1] }, { "title": "라", "days": 1, "person": "하린", "before": [2, 3], "steps": ["하나"] }, { "title": "마", "days": 2, "person": "하린" }]);
    let make = |plan: Value| tool(&app, "edit_project", json!({ "action": "create", "name": "행사", "due": "2027-01-08", "people": [{ "name": "하린", "role": "디자인" }, { "name": "민재" }], "plan": plan }));
    let out = make(plan.clone()).unwrap();
    assert_eq!((&out["end"], &out["days_late"], &out["tasks"][4]["start"]), (&json!("2027-01-11"), &json!(1), &json!("2027-01-07")));
    assert_eq!((&project(&app)["name"], list(&task(&app, "라")["checks"]).len(), &project(&app)["people"][0]["role"]), (&json!("행사"), 1, &json!("디자인")));
    let mut wrong = plan.clone();
    wrong[0]["before"] = json!([4]);
    assert!(make(wrong).unwrap_err().contains("already waits"));
    let mut wrong = plan.clone();
    wrong[1]["person"] = json!("아무개");
    assert!(make(wrong).unwrap_err().contains("Task 2"));
    let mut wrong = plan;
    wrong[1]["before"] = json!([9]);
    assert!(make(wrong).unwrap_err().contains("`before`"));
    assert_eq!(list(&state(&app)["projects"]).len(), 1);
    assert_eq!(tool(&app, "edit_project", json!({ "action": "create" })).unwrap_err(), "A name is needed.");
}

#[test]
fn tools_change_tasks_by_name_and_show_what_moved() {
    let (app, _) = chain();
    let out = tool(&app, "edit_task", json!({ "action": "update", "updates": [{ "task": "A", "due": "2027-01-06", "person": "하린", "add_steps": ["하나", "둘"] }] })).unwrap();
    assert_eq!(out["moved"][1], json!({ "id": id(&app, "B"), "title": "B", "from": ["2027-01-04", "2027-01-05"], "to": ["2027-01-07", "2027-01-08"] }));
    assert_eq!(list(&out["moved"]).len(), 3);
    tool(&app, "edit_task", json!({ "action": "update", "updates": [{ "task": "A", "tick": ["하나"], "remove_steps": ["둘"] }] })).unwrap();
    assert_eq!((task(&app, "A")["checks"][0]["done"].clone(), list(&task(&app, "A")["checks"]).len()), (json!(true), 1));
    let out = tool(&app, "edit_task", json!({ "action": "add", "tasks": [{ "title": "D", "before": ["C"], "start": "2027-01-04", "due": "2027-01-05" }, { "title": "E", "before": ["D"], "due": "2027-01-04", "stage": "할 일" }] })).unwrap();
    assert_eq!(list(&out["ids"]).len(), 2);
    is(&app, "D", "2027-01-12", "2027-01-13");
    assert_eq!((task(&app, "E")["before"].clone(), task(&app, "E")["due"].clone()), (json!([id(&app, "D")]), json!("2027-01-14")));
    tool(&app, "undo", json!({})).unwrap();
    assert_eq!(list(&project(&app)["tasks"]).len(), 3);
    assert!(tool(&app, "edit_task", json!({ "action": "update", "updates": [{ "task": "A", "before": ["C"] }] })).unwrap_err().contains("\"C\" already waits"));
    let out = tool(&app, "edit_task", json!({ "action": "move", "which": ["B"], "finish": true })).unwrap();
    assert_eq!((&out["notes"], &task(&app, "B")["done"]), (&json!(["앞 작업이 아직 안 끝났어요: A"]), &json!(true)));
    tool(&app, "edit_task", json!({ "action": "archive", "which": ["A"] })).unwrap();
    assert_eq!(list(&tool(&app, "tasks", json!({ "archived": true })).unwrap()["tasks"]).len(), 1);
    tool(&app, "edit_task", json!({ "action": "restore", "which": ["A"] })).unwrap();
    let args = json!({ "action": "update", "due": "2027-02-01", "people": [{ "name": "민재", "role": "서버" }, { "name": "도윤" }], "labels": [{ "name": "기획", "color": 3 }], "stages": [{ "name": "확인", "new_name": "살피기" }, { "name": "보내기", "after": "살피기" }] });
    tool(&app, "edit_project", args).unwrap();
    let p = project(&app);
    assert_eq!((&p["people"][1]["role"], list(&p["people"]).len(), &p["labels"][0]["color"], &p["stages"][2]["name"], &p["stages"][3]["name"]), (&json!("서버"), 3, &json!(3), &json!("살피기"), &json!("보내기")));
}

#[test]
fn nothing_is_lost_without_a_card() {
    let app = with_sample();
    tool(&app, "edit_task", json!({ "action": "archive", "which": [t(16)] })).unwrap();
    let asking = [
        ("edit_task", json!({ "action": "delete", "which": [t(16)] })),
        ("edit_project", json!({ "action": "delete", "project": "캠핑" })),
        ("edit_project", json!({ "action": "remove_parts", "remove_people": ["도윤"], "remove_labels": ["운영"] })),
        ("edit_fixes", json!({ "action": "apply", "changes": [{ "kind": "days", "task": t(11), "days": 1 }] })),
        ("edit_settings", json!({ "action": "set_rest_days", "rest_days": ["sunday"] })),
        ("sample", json!({ "action": "clear" })),
    ];
    let before = state(&app);
    let outside = Server(app.clone());
    for (name, args) in &asking {
        assert!(tool(&app, name, args.clone()).unwrap_err().contains("approval"), "{args}");
        assert!(stamped(&app, name, args, &json!("x")).unwrap_err().contains("changed after"));
        assert_eq!(outside.call(&format!("project_board_{name}"), args)["isError"], true);
    }
    assert_eq!(state(&app), before);
    let ask: Vec<(Value, Value)> = tools::list(false).iter().filter(|t| !t["ask"].is_null()).map(|t| (t["name"].clone(), t["ask"].clone())).collect();
    let want = [("edit_project", json!(["remove_parts", "delete"])), ("edit_task", json!(["delete"])), ("edit_fixes", json!(["apply"])), ("edit_draft", json!(["discard"])), ("edit_settings", json!(["set_rest_days"])), ("sample", json!(["clear"]))];
    assert_eq!(ask, want.map(|(name, acts)| (json!(format!("project_board_{name}")), acts)));
    assert!(tools::list(true).iter().all(|t| t["ask"].is_null()));

    // The project changed after the card was shown.
    let shown = card(&app, asking[0].0, &asking[0].1).unwrap();
    assert_eq!((&shown["title"], &shown["rows"][1]["value"]), (&json!("작업 완전히 지우기"), &json!(t(16))));
    call(&app, "task.set", json!({ "id": nth_id(&app, 15), "note": "바뀜" }));
    assert!(stamped(&app, asking[0].0, &asking[0].1, &shown["stamp"]).is_err());

    approved(&app, &asking[0]).unwrap();
    assert_eq!(project(&app)["archived"], json!([]));
    let shown = card(&app, asking[3].0, &asking[3].1).unwrap();
    let values: Vec<&str> = list(&shown["rows"]).iter().map(|r| r["value"].as_str().unwrap()).collect();
    assert_eq!(values[1..], ["시험에서 나온 것 고치기: 3일 → 1일", "1월 14일 → 1월 12일 (목표일에 맞아요)", "작업 4개"]);
    let out = approved(&app, &asking[3]).unwrap();
    assert_eq!((&out["end_after"], &out["can_undo"], &project(&app)["status"]["gap"]), (&json!("2027-01-12"), &json!(true), &json!(0)));
    approved(&app, &asking[2]).unwrap();
    assert_eq!((list(&project(&app)["people"]).len(), &nth(&app, 9)["person"], &nth(&app, 14)["label"]), (3, &Value::Null, &Value::Null));
    let shown = card(&app, asking[4].0, &asking[4].1).unwrap();
    let (was, now) = shown["rows"][0]["value"].as_str().unwrap().split_once(" → ").unwrap();
    assert!(was.contains(", ") && !now.contains(", ") && !was.contains("date."), "{was} → {now}");
    approved(&app, &asking[4]).unwrap();
    assert_eq!(state(&app)["off"], json!([0]));
    let shown = card(&app, asking[5].0, &asking[5].1).unwrap();
    assert_eq!((&shown["rows"][1]["value"], &shown["rows"][2]["value"]), (&json!("작업 15개"), &json!("작업 1개")));
    approved(&app, &asking[5]).unwrap();
    assert_eq!(state(&app)["project"], Value::Null);
}

#[test]
fn every_call_of_the_screen_has_a_tool_or_a_reason() {
    let app = with_sample();
    let said = tools::contract();
    let (all, data) = (list(&said["tools"]), said["data"].as_object().unwrap());
    let covered = |m: &str| all.iter().flat_map(|t| list(&t["covers"])).any(|c| c == m);
    for m in METHODS {
        assert_ne!(covered(m), said["left_out"][m].is_string(), "{m}");
    }
    let named = all.iter().flat_map(|t| list(&t["covers"])).chain(list(&said["asks"])).filter_map(Value::as_str).chain(said["left_out"].as_object().unwrap().keys().map(String::as_str));
    assert_eq!(named.filter(|m| !METHODS.contains(m)).collect::<Vec<_>>(), [""; 0]);
    assert_eq!(said["asks"], json!(["person.delete", "label.delete", "stage.delete", "project.delete", "task.delete", "archive.empty", "fix.apply", "slide", "draft.discard", "rest.set", "sample.clear"]));

    let c = app.db().unwrap();
    let mut tables = c.prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name").unwrap();
    let tables: Vec<String> = tables.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
    assert_eq!(data.keys().cloned().collect::<Vec<_>>(), tables);
    for (table, d) in data {
        for (key, reads) in [("reads", true), ("changes", false)] {
            let named = list(&d[key]);
            assert!(!named.is_empty() && named.iter().all(|n| all.iter().any(|t| t["name"] == *n && t["annotations"]["readOnlyHint"] == reads)), "{table} {key}");
        }
    }
}

#[test]
fn tools_refuse_what_they_do_not_know() {
    let app = with_sample();
    let before = state(&app);
    let no = |name: &str, args: Value| tool(&app, name, args).unwrap_err();
    assert!(no("edit_task", json!({ "action": "update", "updates": [{ "task": t(7), "finish": true }] })).contains("`update` does not know `finish` in `updates`. `updates` takes `"));
    // The arguments of one action are not those of another.
    assert!(no("edit_task", json!({ "action": "archive", "which": [t(7)], "stage": "끝" })).contains("does not know `stage`"));
    assert!(no("edit_project", json!({ "action": "update", "name": "새 이름", "tasks": [{ "title": "x" }] })).contains("does not know `tasks`"));
    assert!(no("undo", json!({ "project": 1 })).contains("takes nothing"));
    assert!(no("tasks", json!({ "status": "late" })).contains("does not know `status`"));
    assert!(no("edit_project", json!({ "action": "add_tasks" })).contains("must be one of: create, update, remove_parts, delete"));
    assert!(no("edit_task", json!({ "action": "move" })).contains("needs `which`"));
    assert!(no("edit", json!({ "action": "undo" })).contains("unknown tool"));
    assert_eq!(state(&app), before);
}

#[test]
fn tools_reach_every_part_the_screen_changes() {
    let app = with_sample();
    let steps = |n: usize| list(&nth(&app, n)["checks"]).iter().map(|c| c["text"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let was = steps(6);
    tool(&app, "edit_task", json!({ "action": "update", "updates": [{ "task": t(6), "change_steps": [{ "step": was[0], "text": "새 글", "shift": 1 }] }] })).unwrap();
    assert_eq!(steps(6)[..2], [was[1].clone(), "새 글".to_string()]);

    let done = tools::call(&app, "project_board_edit_project", &json!({ "action": "update", "labels": [{ "name": "개발", "color": 5 }] }), None, false).unwrap();
    assert_eq!(done["result"]["can_undo"], json!(true));
    let done = tools::call(&app, "project_board_edit_project", &json!({ "action": "update", "stages": [{ "name": "확인", "folded": true }] }), None, false).unwrap();
    assert_eq!(done["summary"], "The project was changed.");
    // Folding does not take away the way back of the change before it.
    let all = tool(&app, "projects", json!({})).unwrap();
    assert_eq!((&all["projects"][0]["can_undo"], &all["projects"][0]["late_tasks"]), (&json!(true), &json!(1)));
    let (s, p) = (tool(&app, "status", json!({})).unwrap(), project(&app));
    for key in ["stages", "labels"] {
        for (told, shown) in list(&s[key]).iter().zip(list(&p[key])) {
            assert_eq!((&told["id"], &told["folded"], &told["color"]), (&shown["id"], &shown["folded"], &shown["color"]));
        }
    }
    assert_eq!((&p["stages"][2]["folded"], &p["labels"][2]["color"]), (&json!(true), &json!(5)));
}

#[test]
fn an_end_that_is_not_known_is_null_and_not_zero() {
    let app = App::test("ko");
    let first = |app: &App| tool(app, "projects", json!({})).unwrap()["projects"][0].clone();
    empty(&app);
    let none = first(&app);
    assert_eq!((&none["expected_end"], &none["days_late"], &none["late_tasks"]), (&Value::Null, &Value::Null, &json!(0)));
    tool(&app, "edit_task", json!({ "action": "add", "tasks": [{ "title": "A", "due": "2027-01-06" }] })).unwrap();
    assert_eq!((&first(&app)["expected_end"], &first(&app)["days_late"]), (&json!("2027-01-06"), &Value::Null));
    tool(&app, "edit_project", json!({ "action": "update", "due": "2027-01-06" })).unwrap();
    assert_eq!(first(&app)["days_late"], json!(0));
    assert_eq!(tool(&app, "status", json!({})).unwrap()["suggested_fixes"], Value::Null);
}

#[test]
fn tools_change_the_draft_as_the_screen_does() {
    let app = App::test("ko");
    assert_eq!(tool(&app, "draft", json!({})).unwrap()["draft"], Value::Null);
    assert!(tool(&app, "edit_draft", json!({ "action": "start" })).unwrap_err().contains("no draft"));
    model(&app, vec![Ok(a_plan())]);
    start_plan(&app, json!("2027-01-08"));
    assert_eq!(wait(&app), Value::Null);
    let told = |app: &App| tool(app, "draft", json!({})).unwrap()["draft"].clone();
    let (d, shown) = (told(&app), state(&app)["draft"].clone());
    assert_eq!((&d["end"], &d["days_late"], &d["goal"], &d["people"][0]), (&shown["finish"], &shown["gap"], &json!("행사를 연다"), &json!({ "name": "하린", "role": "디자인" })));
    for (told, shown) in list(&d["tasks"]).iter().zip(list(&shown["tasks"])) {
        assert_eq!(["no", "title", "label", "person", "days", "before", "start", "due"].map(|k| &told[k]), ["no", "title", "label", "person", "days", "before", "start", "due"].map(|k| &shown[k]));
        assert_eq!(told["steps"], shown["checks"]);
    }

    // Only what is given changes, and what waited for a removed task waits for the ones before it.
    let edit = |args: Value| tool(&app, "edit_draft", args);
    let now = edit(json!({ "action": "update", "name": "마을 행사", "remove": [2], "tasks": [{ "no": 3, "days": 6 }, { "title": "정리하기", "person": "민재", "before": [4] }] })).unwrap()["draft"].clone();
    assert_eq!((&now["name"], &now["tasks"][1]["title"], &now["tasks"][1]["days"], &now["tasks"][1]["steps"]), (&json!("마을 행사"), &json!("발표 준비하기"), &json!(6), &json!(["하나", "둘"])));
    assert_eq!((&now["tasks"][2]["before"], &now["tasks"][4]["no"], &now["tasks"][4]["before"]), (&json!([1, 3]), &json!(6), &json!([4])));
    assert_eq!(now, told(&app));
    for (args, why) in [(json!([{ "no": 2, "days": 1 }]), "No task 2"), (json!([{ "no": 3, "person": "아무개" }]), "not one of its people"), (json!([{ "no": 3, "before": [9] }]), "`before` holds 9"), (json!([{ "no": 3, "days": 30 }]), "1 to 20"), (json!([{ "days": 2 }]), "empty"), (json!([{ "no": 1, "before": [4] }]), "already waits")] {
        assert!(edit(json!({ "action": "update", "tasks": args })).unwrap_err().contains(why), "{why}");
    }
    assert!(edit(json!({ "action": "update" })).unwrap_err().contains("Give `name`"));
    assert!(edit(json!({ "action": "take_back" })).unwrap_err().contains("nothing to undo"));
    assert_eq!(told(&app), now);

    let throw = ("edit_draft", json!({ "action": "discard" }));
    let shown = card(&app, throw.0, &throw.1).unwrap();
    assert_eq!((&shown["title"], &shown["rows"][0]["value"], &shown["rows"][1]["value"]), (&json!("계획 초안 버리기"), &json!("마을 행사"), &json!("작업 5개")));
    assert!(edit(throw.1.clone()).unwrap_err().contains("approval"));
    edit(json!({ "action": "update", "name": "다른 행사" })).unwrap();
    assert!(stamped(&app, throw.0, &throw.1, &shown["stamp"]).unwrap_err().contains("changed after"));
    let made = edit(json!({ "action": "start" })).unwrap();
    assert_eq!((&made["project"]["id"], &told(&app), &project(&app)["name"], list(&project(&app)["tasks"]).len()), (&project(&app)["id"], &Value::Null, &json!("다른 행사"), 5));

    start_plan(&app, Value::Null);
    wait(&app);
    approved(&app, &throw).unwrap();
    assert_eq!(told(&app), Value::Null);
}

#[test]
fn tools_tell_apply_and_dismiss_what_the_screen_suggests() {
    let app = with_sample();
    suggest(&app, vec![change("days", no(&app, 7), json!({ "days": 4 })), change("person", no(&app, 12), json!({ "person": "하린" })), change("due", 0, json!({ "date": "2027-01-13" }))]);
    assert_eq!(wait(&app), Value::Null);
    let told = tool(&app, "status", json!({})).unwrap()["suggested_fixes"].clone();
    let offer = project(&app)["offer"].clone();
    assert_eq!((&told["summary"], &told["out_of_date"], &told["end_after"], &told["days_late_after"]), (&offer["summary"], &json!(false), &offer["all"]["now"], &offer["all"]["gap"]));
    let changes: Vec<Value> = list(&told["changes"]).iter().map(|c| c["change"].clone()).collect();
    assert_eq!(changes, [json!({ "kind": "days", "task": nth_id(&app, 7), "days": 4 }), json!({ "kind": "person", "task": nth_id(&app, 12), "person": person(&app, "하린") }), json!({ "kind": "due", "date": "2027-01-13" })]);
    assert_eq!(tool(&app, "try_fixes", json!({ "changes": changes })).unwrap()["end_after"], told["end_after"]);

    let dates = project(&app)["tasks"].clone();
    tool(&app, "edit_fixes", json!({ "action": "dismiss" })).unwrap();
    assert_eq!((&project(&app)["offer"], &project(&app)["tasks"]), (&Value::Null, &dates));
    assert!(tool(&app, "edit_fixes", json!({ "action": "dismiss" })).unwrap_err().contains("Nothing is suggested"));
    approved(&app, &("edit_fixes", json!({ "action": "apply", "changes": changes }))).unwrap();
    assert_eq!(project(&app)["status"]["finish"], told["end_after"]);
}

#[test]
fn a_line_of_every_project_says_what_its_screen_says() {
    let app = with_sample();
    let one = project(&app)["id"].clone();
    let two = empty(&app);
    let all = call(&app, "brief", json!({}));
    assert_eq!((&all["seen"], &all["projects"][1]["id"], &all["projects"][1]["finish"], &all["rev"]), (&json!(two), &json!(two), &Value::Null, &state(&app)["rev"]));
    call(&app, "look", json!({ "project": one }));
    let (line, s) = (&all["projects"][0], project(&app)["status"].clone());
    assert_eq!(["percent", "done", "total", "finish", "gap", "allDone"].map(|k| &line[k]), ["percent", "done", "total", "finish", "gap", "allDone"].map(|k| &s[k]));
    assert_eq!(line["late"], project(&app)["band"]["late"]);
}

#[test]
fn tools_say_why_a_change_of_the_schedule_cannot_be() {
    let app = with_sample();
    let why = |c: Value| tool(&app, "try_fixes", json!({ "changes": [c] })).unwrap_err();
    assert!(why(json!({ "kind": "together", "task": t(6), "before": t(7) })).contains("in progress"));
    assert!(why(json!({ "kind": "days", "task": t(7), "days": 5 })).contains("already"));
    assert!(why(json!({ "kind": "days", "task": t(16), "days": 2 })).contains("no dates"));
    assert!(why(json!({ "kind": "start", "task": t(9), "date": "2026-12-01" })).contains("today or later"));
    assert!(why(json!({ "kind": "days", "task": t(7) })).contains("`days` is missing"));
    let both = json!({ "changes": [{ "kind": "drop", "task": t(14) }, { "kind": "person", "task": t(14), "person": "하린" }] });
    assert!(tool(&app, "try_fixes", both).unwrap_err().contains("Change 2"));
}

/// Three tasks in a row, none begun: 가 takes 9 days, 나 2 and 다 2. The goal day is 2027-01-11.
fn row_of_three(app: &App, last: (&str, &str)) -> i64 {
    let p = call(app, "project.add", json!({ "name": "줄", "start": "2026-12-29", "due": "2027-01-11", "goal": "", "people": "" }))["ids"][0].as_i64().unwrap();
    let mut before: Vec<i64> = vec![];
    for (title, start, due) in [("가", "2026-12-29", "2027-01-08"), ("나", "2027-01-11", "2027-01-12"), ("다", last.0, last.1)] {
        let made = call(app, "task.add", json!({ "project": p, "rows": [{ "title": title, "start": start, "due": due, "before": before }] }));
        before = vec![made["ids"][0].as_i64().unwrap()];
    }
    p
}

/// The end and the days of the three with `changes` in, from the tool that saves nothing.
fn tried(app: &App, changes: Value) -> (Value, Vec<(Value, Value)>) {
    let out = tool(app, "try_fixes", json!({ "changes": changes })).unwrap();
    let days = |title: &str| match list(&out["moved"]).iter().find(|m| m["title"] == title) {
        Some(m) => (m["to"][0].clone(), m["to"][1].clone()),
        None => dates(app, title),
    };
    (out["end_after"].clone(), ["가", "나", "다"].map(days).to_vec())
}

#[test]
fn pulls_what_is_right_behind_a_changed_task() {
    let app = App::test("ko");
    row_of_three(&app, ("2027-01-13", "2027-01-14"));
    let is = |changes: Value, end: &str, days: [(&str, &str); 3]| {
        let want: Vec<(Value, Value)> = days.iter().map(|(a, b)| (json!(format!("20{a}")), json!(format!("20{b}")))).collect();
        assert_eq!(tried(&app, changes.clone()), (json!(end), want), "{changes}");
    };
    let (a, b, c) = (("26-12-29", "27-01-08"), ("27-01-11", "27-01-12"), ("27-01-13", "27-01-14"));
    is(json!([]), "2027-01-14", [a, b, c]);
    is(json!([{ "kind": "days", "task": "가", "days": 6 }]), "2027-01-11", [("26-12-29", "27-01-05"), ("27-01-06", "27-01-07"), ("27-01-08", "27-01-11")]);
    is(json!([{ "kind": "days", "task": "가", "days": 12 }]), "2027-01-19", [("26-12-29", "27-01-13"), ("27-01-14", "27-01-15"), ("27-01-18", "27-01-19")]);
    is(json!([{ "kind": "start", "task": "나", "date": "2027-01-06" }]), "2027-01-14", [a, b, c]);
    is(json!([{ "kind": "together", "task": "나", "before": "가" }]), "2027-01-08", [a, ("26-12-29", "26-12-30"), ("26-12-31", "27-01-01")]);
    is(json!([{ "kind": "drop", "task": "나" }]), "2027-01-12", [a, b, ("27-01-11", "27-01-12")]);
    // Whoever else is changed: 가 and 나 are not behind 다, and a person or the goal day pulls nothing.
    is(json!([{ "kind": "days", "task": "다", "days": 1 }, { "kind": "due", "date": "2027-01-20" }]), "2027-01-13", [a, b, ("27-01-13", "27-01-13")]);
}

#[test]
fn leaves_what_was_put_apart_until_its_start_is_changed() {
    let app = App::test("ko");
    let p = row_of_three(&app, ("2027-01-15", "2027-01-18"));
    let shorter = json!({ "kind": "days", "task": "가", "days": 6 });
    let (end, days) = tried(&app, json!([shorter]));
    assert_eq!((end, &days[1], &days[2]), (json!("2027-01-18"), &(json!("2027-01-06"), json!("2027-01-07")), &(json!("2027-01-15"), json!("2027-01-18"))));
    let both = json!([shorter, { "kind": "start", "task": "다", "date": "2027-01-08" }]);
    assert_eq!(tried(&app, both.clone()), (json!("2027-01-11"), vec![(json!("2026-12-29"), json!("2027-01-05")), (json!("2027-01-06"), json!("2027-01-07")), (json!("2027-01-08"), json!("2027-01-11"))]));
    assert_eq!((&tool(&app, "task", json!({ "task": "다" })).unwrap()["days_apart"], &tool(&app, "task", json!({ "task": "나" })).unwrap()["days_apart"]), (&json!(2), &Value::Null));
    // Applying comes to the same, and sliding or moving by hand still never pulls.
    let out = approved(&app, &("edit_fixes", json!({ "action": "apply", "changes": both }))).unwrap();
    assert_eq!((&out["end_after"], &project(&app)["status"]["finish"], dates(&app, "다")), (&json!("2027-01-11"), &json!("2027-01-11"), (json!("2027-01-08"), json!("2027-01-11"))));
    call(&app, "task.set", json!({ "id": id(&app, "가"), "due": "2026-12-30" }));
    call(&app, "slide", json!({ "project": p }));
    assert_eq!(dates(&app, "나"), (json!("2027-01-06"), json!("2027-01-07")));
}

#[test]
fn tools_say_why_a_change_moves_nothing() {
    let app = App::test("ko");
    row_of_three(&app, ("2027-01-15", "2027-01-18"));
    let why = |c: Value| tool(&app, "try_fixes", json!({ "changes": c })).unwrap()["no_effect"].clone();
    let held = why(json!([{ "kind": "days", "task": "다", "days": 1 }, { "kind": "start", "task": "나", "date": "2027-01-06" }]));
    assert_eq!((list(&held).len(), &held[0]["change"], &held[0]["why"]), (1, &json!(2), &json!("\"가\" ends on 2027-01-08, so \"나\" cannot begin before 2027-01-11")));
    assert!(why(json!([{ "kind": "together", "task": "다", "before": "나" }]))[0]["why"].as_str().unwrap().contains("on purpose"));
    // Nothing alone, but something with the other one.
    assert_eq!(why(json!([{ "kind": "days", "task": "가", "days": 6 }, { "kind": "start", "task": "다", "date": "2027-01-08" }])), json!([]));
}

#[test]
fn asks_once_more_when_the_changes_are_still_late() {
    let app = App::test("ko");
    let p = row_of_three(&app, ("2027-01-13", "2027-01-14"));
    let answer = |changes: Vec<Value>| Ok(json!({ "summary": "줄였어요.", "changes": changes }));
    let days = |n: i64| change("days", 1, json!({ "days": n }));
    let start = change("start", 2, json!({ "date": "2027-01-06" }));
    let ask = |answers| {
        let asked = model(&app, answers);
        call(&app, "fix.start", json!({ "project": p, "say": "" }));
        assert_eq!(wait(&app), Value::Null);
        let offer = project(&app)["offer"].clone();
        (lock(&asked).iter().map(|a| serde_json::from_str::<Value>(a["input"].as_str().unwrap()).unwrap()).collect::<Vec<_>>(), offer)
    };
    let (asked, offer) = ask(vec![answer(vec![days(8), start.clone()]), answer(vec![days(6)])]);
    assert_eq!((asked.len(), &asked[0]["last_changes"], &asked[1]["last_changes"], &asked[1]["days_still_late"]), (2, &Value::Null, &json!(["가: 9일 → 8일"]), &json!(2)));
    assert_eq!((&asked[0]["tasks"][0]["days_apart"], &offer["all"]["now"], &offer["all"]["gap"]), (&json!(0), &json!("2027-01-11"), &json!(0)));
    // A second answer that is no better is not used, and one that fits is not asked again.
    let (asked, offer) = ask(vec![answer(vec![days(7)]), answer(vec![days(8)])]);
    assert_eq!((asked.len(), &offer["changes"][0]["text"], &offer["all"]["gap"]), (2, &json!("가: 9일 → 7일"), &json!(1)));
    let (asked, _) = ask(vec![answer(vec![days(6)])]);
    assert_eq!(asked.len(), 1);
    let out = call(&app, "fix.apply", json!({ "project": p, "on": [1] }));
    assert_eq!((&out["was"], &out["now"]), (&json!("2027-01-14"), &json!("2027-01-11")));
}

#[test]
fn an_end_that_was_pushed_back_comes_forward_again() {
    let app = App::test("ko");
    row_of_three(&app, ("2027-01-13", "2027-01-14"));
    call(&app, "task.set", json!({ "id": id(&app, "가"), "due": "2027-01-13" }));
    assert_eq!(project(&app)["status"]["finish"], json!("2027-01-19"));
    assert_eq!(tried(&app, json!([{ "kind": "days", "task": "가", "days": 6 }])).0, json!("2027-01-11"));
}

#[test]
fn the_sample_ends_earlier_with_all_three_changes() {
    let app = with_sample();
    let days = |n: usize, days: i64| json!({ "kind": "days", "task": t(n), "days": days });
    let end = |all: Value| tool(&app, "try_fixes", json!({ "changes": all })).unwrap()["end_after"].clone();
    assert_eq!(end(json!([days(7, 4), days(10, 2), days(11, 1)])), json!(w(8)));
    assert_eq!((end(json!([days(7, 4), days(10, 2)])), end(json!([days(11, 1)]))), (json!(w(10)), json!(w(10))));
}

#[test]
fn speaks_mcp_without_the_actions_that_need_a_card() {
    let app = with_sample();
    let server = Server(app.clone());
    let first = server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-03-26" } })).unwrap();
    assert_eq!(first["result"]["protocolVersion"], "2025-03-26");
    let tools = server.handle(&json!({ "id": 2, "method": "tools/list" })).unwrap()["result"]["tools"].clone();
    let names: Vec<&str> = list(&tools).iter().map(|t| t["name"].as_str().unwrap().trim_start_matches("project_board_")).collect();
    assert_eq!(names, ["projects", "status", "tasks", "task", "try_fixes", "draft", "settings", "edit_project", "edit_task", "edit_fixes", "edit_draft", "sample", "undo"]);
    assert_eq!(tools[7]["inputSchema"]["properties"]["action"]["enum"], json!(["create", "update"]));
    assert!(tools[7]["inputSchema"]["properties"]["remove_people"].is_null());
    assert!(list(&tools).iter().all(|t| t["covers"].is_null() && t["ask"].is_null()));
    let said = server.call("project_board_edit_task", &json!({ "action": "add", "tasks": [{ "title": "밖에서" }] }));
    assert_eq!(said["content"][0]["text"], "1 tasks were added.");
    assert_eq!(task(&app, "밖에서")["stage"], stage(&app, 0));
}

/// Every `$t` the process writes itself is in every language.
#[test]
fn writes_every_language() {
    for lang in LANGS {
        let app = App::test(lang);
        call(&app, "sample.load", json!({}));
        let s = state(&app);
        let all = s.to_string();
        for part in ["sample.", "signal.", "stage.", "plan.try", "unit.", "gap."] {
            assert!(!all.contains(&format!("\"{part}")), "{lang}: {part} is missing");
        }
        assert_eq!((list(&s["project"]["tasks"]).len(), list(&s["project"]["people"]).len(), list(&s["project"]["labels"]).len()), (16, 4, 6), "{lang}");
        let text = call(&app, "copy.status", json!({ "project": s["project"]["id"] }))["text"].as_str().unwrap().to_string();
        assert!(!text.contains("copy.") && !text.contains("date.day") && !text.contains("date.months"), "{lang}: {text}");
        let texts = app.env().texts;
        assert_eq!(texts.t(lang, "date.weekdays", &[]).split('|').count(), 7, "{lang}");
        assert_eq!(texts.t(lang, "copy.columns", &[]).split('|').count(), 10, "{lang}");
    }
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

/// Some assistants send every argument there is, with null for those they do not mean.
#[test]
fn a_null_empties_only_what_the_schema_lets_it() {
    let (app, p) = chain();
    let edit = |v: Value| tool(&app, "edit_task", json!({ "action": "update", "updates": [v] })).unwrap();
    edit(json!({ "task": "A", "note": "메모", "blocked": "부품", "person": "하린" }));
    edit(json!({ "task": "A", "title": "가", "note": null, "blocked": null, "done_on": null, "person": null }));
    let a = task(&app, "가");
    assert_eq!((&a["note"], &a["blocked"], &a["person"]), (&json!("메모"), &json!("부품"), &Value::Null));
    tool(&app, "edit_project", json!({ "action": "update", "project": p, "goal": "목표", "start": null, "due": "2027-02-01" })).unwrap();
    tool(&app, "edit_project", json!({ "action": "update", "project": p, "goal": null, "due": null })).unwrap();
    assert_eq!((&project(&app)["goal"], &project(&app)["due"]), (&json!("목표"), &Value::Null));
}
