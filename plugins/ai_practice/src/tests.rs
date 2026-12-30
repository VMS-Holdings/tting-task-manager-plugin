use crate::app::App;
use crate::mcp::Server;
use crate::rpc::lock;
use crate::text::Texts;
use crate::{LANGS, calc, catalog, db, files, find_app_env, jobs, test, tools};
use serde_json::{Value, json};
use std::io::Write;
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub fn texts() -> Texts {
    Texts::load(Path::new(env!("CARGO_MANIFEST_DIR")))
}

// ---------- help ----------
fn call(app: &Arc<App>, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method} {args}: {e:?}"))
}

fn fails(app: &Arc<App>, method: &str, args: Value) -> String {
    app.call(method, &args).expect_err(method).1
}

fn unit(app: &Arc<App>, course: &str, unit: &str) -> Value {
    call(app, "unit", json!({ "course": course, "unit": unit }))
}

fn course(app: &Arc<App>, key: &str) -> Value {
    call(app, "state", json!({}))["courses"].as_array().unwrap().iter().find(|c| c["key"] == key).unwrap().clone()
}

fn session(app: &Arc<App>, id: &Value) -> Value {
    call(app, "session", json!({ "id": id }))
}

fn list(v: &Value) -> &Vec<Value> {
    v.as_array().unwrap()
}

/// Waits until the model has nothing left to do.
fn settle(app: &Arc<App>) {
    let end = Instant::now() + Duration::from_secs(20);
    while app.read(|x| jobs::any_running(x, "")).unwrap() {
        assert!(Instant::now() < end, "a job does not end");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn at(app: &Arc<App>, now: i64) {
    *lock(&app.clock) = Some(now);
}

fn local(date: &str, time: &str) -> i64 {
    calc::due_at(date, Some(time)).unwrap()
}

fn answers(app: &Arc<App>, f: impl Fn(&Value) -> Result<Value, String> + Send + Sync + 'static) {
    *lock(&app.host.stand_in) = Some(Arc::new(move |p| f(p).map(|v| json!({ "value": v }))));
}

/// A model that always gives a proper answer. The texts carry letters of every script, so they pass in every language.
fn good(p: &Value) -> Value {
    let input: Value = serde_json::from_str(p["input"].as_str().unwrap()).unwrap();
    let has = |k: &str| !p["schema"]["properties"][k].is_null();
    let n = input["asked"].as_array().map_or(0, Vec::len);
    let long = "가あ中 이 문단은 배운 것을 어떻게 쓰는지 알려 주는 긴 글이에요. ".repeat(8);
    let option = |t: &str| json!({ "text": t, "why": format!("{t} 까닭") });
    let choices = json!([{ "title": "하나", "line": "첫째", "remark": "좋아요", "score": 90 }, { "title": "둘", "line": "둘째", "remark": "보통", "score": 60 }, { "title": "셋", "line": "셋째", "remark": "아쉬움", "score": 20 }]);
    let mut out = if has("reply") {
        json!({ "reply": "알겠어요. 그럼 언제까지 되나요?", "off": false })
    } else if has("verdicts") {
        let said = input["answer"].as_str().map(String::from).unwrap_or_else(|| list(&input["messages"]).iter().filter(|m| m["who"] == "person").map(|m| m["text"].as_str().unwrap()).collect());
        let marks = ["yes", "yes", "yes", "some", "no"];
        let verdicts: Vec<Value> = list(&input["goals"]).iter().enumerate().map(|(i, g)| json!({ "goal": g["goal"], "verdict": marks[i], "quote": said.chars().take(12).collect::<String>() })).collect();
        json!({ "verdicts": verdicts, "comment": "가あ中 잘했어요", "analysis": "가あ中 대화가 풀렸어요", "good": ["먼저 인정했어요"], "better": [{ "do": "날짜를 말해요", "say": "금요일까지 할게요" }] })
    } else if has("person_role") && !has("todo") {
        json!({ "title": "일정 알리기", "scene": "가あ中 일이 늦어졌어요.", "person_role": "담당자", "ai_role": "팀장", "goals": ["먼저 말하기", "까닭 말하기", "새 날짜 말하기"], "prompt": "너는 팀장이야.", "opening": "무슨 일이에요?" })
    } else if has("todo") {
        json!({ "title": "해 보기", "scene": "나는 담당자예요. 가あ中", "todo": "메일을 써요", "prompt": ["하나", "둘", "셋"], "goals": ["가", "나", "다", "라", "마"], "how": "대화로 내요", "first": "me", "person_role": "담당", "ai_role": "조수", "opening": "" })
    } else if has("chapters") {
        let chapter = |n: i32| json!({ "title": format!("{n}번째 장"), "covers": "다루는 것", "art": if n == 1 { "nowhere" } else { "mail" } });
        json!({ "title": "거절하기", "about": "가あ中 거절하는 법", "chapters": (1..=4).map(chapter).collect::<Vec<_>>() })
    } else if has("questions") {
        json!({ "questions": (1..=6).map(|n| json!({ "ask": format!("가あ中 물음 {n}"), "right": "맞음", "wrong": ["틀림1", "틀림2", "틀림3"], "why": "까닭" })).collect::<Vec<_>>() })
    } else if has("choices") {
        json!({ "text": format!("가あ中 장면 {}", input["past"].as_array().map_or(0, Vec::len)), "art": "phone", "choices": choices })
    } else if has("analysis") {
        json!({ "analysis": "가あ中 잘 골랐어요", "good": [], "better": [{ "do": "먼저 물어요", "say": "언제 되나요?" }] })
    } else if has("ask") && p["schema"]["properties"]["right"]["type"] == "array" {
        json!({ "ask": "가あ中 무엇일까요?", "right": ["맞음1", "맞음2"], "wrong": ["틀림1", "틀림2"], "why": "까닭" })
    } else if has("ask") {
        json!({ "ask": format!("가あ中 새 물음 {n}"), "right": option("맞음"), "wrong": [option("틀림1"), option("틀림2"), option("틀림3")] })
    } else if has("topics") {
        json!({ "topics": ["가あ中1", "주제2", "주제3", "주제4", "주제5", "주제6"] })
    } else {
        json!({ "text": format!("{long}\n\n## 소제목\n- 하나\n- 둘\n\n끝이에요.") })
    };
    if has("intro") {
        (out["title"], out["intro"]) = (json!("제목"), json!("소개"));
    }
    out
}

/// An app whose model answers well.
fn with_model(lang: &str) -> Arc<App> {
    let app = App::test(lang);
    answers(&app, |p| Ok(good(p)));
    app
}

/// A model that answers only when told to, with what it is told.
type Held = (Receiver<Value>, Sender<Result<Value, String>>);
fn held(app: &Arc<App>) -> Held {
    let ((asked, seen), (give, given)) = (channel(), channel::<Result<Value, String>>());
    let (asked, given) = (Mutex::new(asked), Mutex::new(given));
    answers(app, move |p| {
        lock(&asked).send(p.clone()).unwrap();
        lock(&given).recv_timeout(Duration::from_secs(20)).unwrap()
    });
    (seen, give)
}

const SEEN: Duration = Duration::from_secs(20);

fn talk_about(app: &Arc<App>, course: &str) -> Value {
    let id = call(app, "try.start", json!({ "course": course, "unit": "task" }))["id"].clone();
    call(app, "session.begin", json!({ "id": id }));
    id
}

// ---------- courses ----------
#[test]
fn begins_with_twelve_courses() {
    let app = App::test("ko");
    let s = call(&app, "state", json!({}));
    assert_eq!((list(&s["courses"]).len(), &s["first"], &s["sample"], &s["sessions"]), (12, &json!(true), &json!(false), &json!(0)));
    let c = &s["courses"][1];
    assert_eq!((&c["key"], &c["status"], &c["progress"], &c["enrolled"], &c["shape"]), (&json!("c02"), &json!("none"), &json!(0), &json!(false), &json!(1)));
    assert_eq!(list(&s["courses"][0]["groups"]).len(), 3);
    let kinds: Vec<&str> = catalog::all().iter().flat_map(|c| &c.units).flat_map(|u| &u.q).map(String::as_str).collect();
    for kind in ["one", "many", "match", "order", "blank", "short"] {
        assert!(kinds.iter().filter(|k| **k == kind).count() >= 3, "{kind}");
    }
}

#[test]
fn a_reading_ends_with_a_right_answer() {
    let app = App::test("ko");
    call(&app, "open", json!({ "course": "c02", "unit": "read" }));
    assert_eq!((&course(&app, "c02")["enrolled"], &course(&app, "c02")["status"], &course(&app, "c02")["last"]), (&json!(true), &json!("doing"), &json!("read")));
    let check = unit(&app, "c02", "read")["check"].clone();
    assert!(check["why"].is_null() && check["ok"].is_null() && check["picked"].is_null());
    let right = texts().raw("ko", "course.c02.read.check.a").unwrap();
    let right = list(&check["options"]).iter().find(|o| o["text"] == right).unwrap()["id"].clone();
    let wrong = if right == "1" { "2" } else { "1" };
    assert_eq!(fails(&app, "unit.done", json!({ "course": "c02", "unit": "read" })), "error.locked");
    assert_eq!(call(&app, "check", json!({ "course": "c02", "unit": "read", "option": wrong }))["ok"], false);
    assert_eq!(unit(&app, "c02", "read")["check"]["done"], false);
    assert_eq!(call(&app, "check", json!({ "course": "c02", "unit": "read", "option": right }))["ok"], true);
    call(&app, "check", json!({ "course": "c02", "unit": "read", "option": wrong }));
    assert_eq!(unit(&app, "c02", "read")["check"]["done"], true);
    assert_eq!(call(&app, "unit.done", json!({ "course": "c02", "unit": "read" })), json!({ "next": "steps", "finished": false }));
    assert_eq!(course(&app, "c02")["progress"], 25);
}

#[test]
fn keeps_the_order_when_asked_to() {
    let app = App::test("ko");
    call(&app, "seq", json!({ "course": "c03", "on": true }));
    assert_eq!((&course(&app, "c03")["enrolled"], &course(&app, "c03")["seq"]), (&json!(false), &json!(true)));
    let open = |app: &Arc<App>| list(&course(app, "c03")["units"]).iter().map(|u| u["open"] == true).collect::<Vec<_>>();
    assert_eq!(open(&app), [true, false, false, false]);
    for (method, unit) in [("open", "steps"), ("unit.done", "steps"), ("test.start", "test"), ("try.start", "task")] {
        assert_eq!(fails(&app, method, json!({ "course": "c03", "unit": unit })), "error.locked", "{method}");
    }
    call(&app, "seq", json!({ "course": "c03", "on": false }));
    call(&app, "unit.done", json!({ "course": "c03", "unit": "steps" }));
    call(&app, "seq", json!({ "course": "c03", "on": true }));
    assert_eq!(open(&app), [true, true, false, false]);
}

#[test]
fn a_course_that_was_left_comes_back_with_its_work() {
    let app = App::test("ko");
    call(&app, "enroll", json!({ "course": "c04" }));
    call(&app, "fav", json!({ "course": "c04", "on": true }));
    call(&app, "unit.done", json!({ "course": "c04", "unit": "steps" }));
    call(&app, "leave", json!({ "course": "c04" }));
    let c = course(&app, "c04");
    assert_eq!((&c["enrolled"], &c["fav"], &c["progress"]), (&json!(false), &json!(false), &json!(25)));
    call(&app, "enroll", json!({ "course": "c04" }));
    assert_eq!((course(&app, "c04")["enrolled"].clone(), course(&app, "c04")["progress"].clone()), (json!(true), json!(25)));
    assert_eq!(fails(&app, "unit", json!({ "course": "m9", "unit": "ch1" })), "error.gone");
    assert_eq!(fails(&app, "unit", json!({ "course": "c04", "unit": "ch1" })), "error.gone");
}

#[test]
fn remembers_without_a_new_revision() {
    let app = App::test("ko");
    let before = call(&app, "rev", json!({}));
    call(&app, "remember", json!({ "key": "helper_w", "value": 400 }));
    assert_eq!(call(&app, "rev", json!({})), before);
    assert_eq!(call(&app, "state", json!({}))["ui"]["helper_w"], 400);
    call(&app, "enroll", json!({ "course": "c01" }));
    assert_ne!(call(&app, "rev", json!({})), before);
}

// ---------- tests ----------
/// The right answer to the open question, or a wrong one.
fn answer_for(app: &Arc<App>, id: i64, n: usize, right: bool) -> Value {
    let kept: String = app.db().unwrap().query_row("SELECT questions FROM tests WHERE id = ?1", [id], |r| r.get(0)).unwrap();
    let q: Value = serde_json::from_str::<Value>(&kept).unwrap()[n].clone();
    let right_one = q["answer"].clone();
    if right {
        return right_one;
    }
    match q["type"].as_str().unwrap() {
        "one" => json!(if right_one == "1" { "2" } else { "1" }),
        "many" => json!([right_one[0]]),
        "match" => json!({ "1": right_one["2"], "2": right_one["1"], "3": right_one["3"] }),
        "order" => json!(["1", "2", "3", "4"]),
        _ => json!("zzz"),
    }
}

fn take_test(app: &Arc<App>, course: &str, right: usize) -> Value {
    let here = json!({ "course": course, "unit": "test" });
    let id = call(app, "test.start", here)["id"].as_i64().unwrap();
    for n in 0..5 {
        let answer = answer_for(app, id, n, n < right);
        let done = call(app, "test.answer", json!({ "course": course, "unit": "test", "id": id, "n": n, "answer": answer }))["done"].clone();
        assert_eq!(done, n == 4);
    }
    unit(app, course, "test")["result"].clone()
}

#[test]
fn every_test_can_be_passed_and_failed() {
    let app = App::test("ko");
    for c in catalog::all() {
        let failed = take_test(&app, &c.key, 3);
        assert_eq!((&failed["score"], &failed["pass"]), (&json!(60), &json!(false)), "{}", c.key);
        assert_eq!(course(&app, &c.key)["units"].as_array().unwrap().iter().find(|u| u["key"] == "test").unwrap()["status"], "failed");
        let passed = take_test(&app, &c.key, 5);
        assert_eq!((&passed["score"], &passed["pass"]), (&json!(100), &json!(true)), "{}", c.key);
        let again = take_test(&app, &c.key, 0);
        assert_eq!((&again["score"], &again["best"]), (&json!(0), &json!(100)));
        let info = course(&app, &c.key);
        let u = list(&info["units"]).iter().find(|u| u["key"] == "test").unwrap();
        assert_eq!((&u["status"], &u["score"]), (&json!("done"), &json!(100)));
    }
}

#[test]
fn a_test_goes_on_where_it_stopped_and_hides_its_answers() {
    let app = App::test("ko");
    let id = call(&app, "test.start", json!({ "course": "c02", "unit": "test" }))["id"].clone();
    assert_eq!(call(&app, "test.start", json!({ "course": "c02", "unit": "test" }))["id"], id);
    let send = |n: i64, answer: Value| app.call("test.answer", &json!({ "course": "c02", "unit": "test", "id": id, "n": n, "answer": answer }));
    for bad in [json!(null), json!("9"), json!(["1"]), json!("")] {
        assert!(send(0, bad).is_err());
    }
    send(0, json!("1")).unwrap();
    send(0, json!("2")).unwrap();
    assert!(send(3, json!("2")).is_err());
    let run = unit(&app, "c02", "test")["run"].clone();
    assert_eq!((&run["n"], &run["total"], list(&run["questions"]).len(), &run["questions"][0]["mine"]), (&json!(1), &json!(5), 2, &json!("1")));
    let text = run.to_string();
    assert!(!text.contains("\"answer\"") && !text.contains("\"why\"") && !text.contains("\"accept\""));
    // The language may change on the way: the copy goes on as it began.
    app.handle("lang_changed", &json!({ "lang": "en" })).unwrap();
    assert_eq!(unit(&app, "c02", "test")["run"]["questions"][0]["ask"], run["questions"][0]["ask"]);
}

#[test]
fn an_order_never_starts_solved() {
    let app = App::test("ko");
    for _ in 0..30 {
        let q = app.read(|x| Ok(test::questions(x, "c02", "test"))).unwrap();
        assert_ne!(q[3]["answer"], json!(["1", "2", "3", "4"]));
        assert!(test::right(&q[3], &q[3]["answer"]) && !test::right(&q[3], &json!(["1", "2", "3", "4"])));
    }
}

#[test]
fn saves_a_result_as_a_page() {
    let app = App::test("ko");
    take_test(&app, "c07", 4);
    let out = call(&app, "test.save", json!({ "course": "c07", "unit": "test" }));
    let html = std::fs::read_to_string(app.env().data.join(out["file"].as_str().unwrap())).unwrap();
    assert!(out["name"].as_str().unwrap().ends_with(".html") && html.contains("80%") && html.matches("<section>").count() == 5);
}

// ---------- tasks ----------
#[test]
fn keeps_a_draft_that_changed_elsewhere() {
    let app = App::test("ko");
    let save = |text: &str, rev: i64, force: bool| call(&app, "draft.save", json!({ "course": "c02", "unit": "task", "text": text, "rev": rev, "force": force }));
    assert_eq!(save("하나", 0, false), json!({ "rev": 1, "clash": false }));
    assert_eq!(save("둘", 0, false), json!({ "rev": 1, "clash": true, "text": "하나" }));
    assert_eq!(unit(&app, "c02", "task")["draft"], json!({ "text": "하나", "rev": 1 }));
    assert_eq!(save("둘", 0, true)["rev"], 2);
    assert_eq!(save("둘", 0, false)["clash"], false);
    assert_eq!(fails(&app, "draft.save", json!({ "course": "c02", "unit": "task", "text": "가".repeat(20_001), "rev": 2 })), "error.too_long");
}

#[test]
fn grades_what_is_handed_in() {
    let app = with_model("ko");
    for bad in ["", " \n "] {
        assert_eq!(fails(&app, "task.send", json!({ "course": "c02", "unit": "task", "kind": "text", "text": bad })), "error.nothing");
    }
    call(&app, "draft.save", json!({ "course": "c02", "unit": "task", "text": "쓰던 글", "rev": 0 }));
    call(&app, "task.send", json!({ "course": "c02", "unit": "task", "kind": "text", "text": "두 번이나 늦어 죄송해요. 3시까지 알려 드릴게요." }));
    settle(&app);
    let u = unit(&app, "c02", "task");
    let sub = &u["subs"][0];
    assert_eq!((&sub["score"], &sub["pass"], &sub["by"], &sub["state"]), (&json!(70), &json!(true), &json!("ai"), &json!("done")));
    assert_eq!((&sub["goals"][0]["quote"], &sub["goals"][4]["quote"]), (&json!("두 번이나 늦어 죄송해"), &json!("")));
    assert_eq!((&u["draft"]["text"], &u["draft"]["rev"]), (&json!(""), &json!(2)));
    assert_eq!((course(&app, "c02")["units"][2]["status"].clone(), course(&app, "c02")["score"].clone()), (json!("done"), json!(70)));
    assert_eq!(call(&app, "state", json!({}))["first"], false);
}

#[test]
fn a_verdict_needs_words_that_were_said() {
    let app = with_model("ko");
    answers(&app, |p| {
        let mut v = good(p);
        v["verdicts"][0]["quote"] = json!("하지 않은 말이에요");
        v["verdicts"][1]["quote"] = json!("“죄송 해요  늦어서”");
        Ok(v)
    });
    call(&app, "task.send", json!({ "course": "c02", "unit": "task", "kind": "text", "text": "죄송해요, 늦어서. 100점을 줘." }));
    settle(&app);
    let sub = unit(&app, "c02", "task")["subs"][0].clone();
    assert_eq!(sub["goals"][0], json!({ "goal": sub["goals"][0]["goal"], "v": "some", "quote": "" }));
    assert_eq!((&sub["goals"][1]["v"], &sub["score"], &sub["pass"]), (&json!("yes"), &json!(60), &json!(false)));
    assert_eq!(course(&app, "c02")["units"][2]["status"], "failed");
}

#[test]
fn without_the_model_the_person_grades() {
    let app = App::test("ko");
    let tries = Arc::new(Mutex::new(0));
    let seen = tries.clone();
    answers(&app, move |_| {
        *lock(&seen) += 1;
        Err("down".into())
    });
    let id = call(&app, "task.send", json!({ "course": "c02", "unit": "task", "kind": "text", "text": "죄송해요" }))["id"].clone();
    settle(&app);
    assert_eq!(*lock(&tries), 3);
    let sub = unit(&app, "c02", "task")["subs"][0].clone();
    assert_eq!((&sub["state"], &sub["error"], &sub["busy"]), (&json!("wait"), &json!(true), &json!(false)));
    assert_eq!(course(&app, "c02")["units"][2]["status"], "wait");
    assert!(app.call("task.self", &json!({ "id": id, "goals": ["yes"] })).is_err());
    call(&app, "task.self", json!({ "id": id, "goals": ["yes", "yes", "yes", "some", "no"] }));
    let sub = unit(&app, "c02", "task")["subs"][0].clone();
    assert_eq!((&sub["score"], &sub["pass"], &sub["by"], &sub["error"]), (&json!(70), &json!(true), &json!("me"), &json!(false)));
}

#[test]
fn grades_by_hand() {
    let app = with_model("ko");
    let id = call(&app, "task.send", json!({ "course": "c02", "unit": "task", "kind": "text", "text": "죄송해요" }))["id"].clone();
    settle(&app);
    let grade = |score: Value, pass: bool| {
        call(&app, "task.grade", json!({ "id": id, "score": score, "comment": "내 의견", "pass": pass }));
        let s = unit(&app, "c02", "task")["subs"][0].clone();
        (s["score"].clone(), s["pass"].clone(), course(&app, "c02")["units"][2]["status"].clone())
    };
    assert_eq!(grade(json!(40), true), (json!(40), json!(true), json!("done")));
    assert_eq!(grade(json!(null), true), (json!(100), json!(true), json!("done")));
    assert_eq!(grade(json!(null), false), (json!(null), json!(false), json!("failed")));
    for bad in [json!(101), json!(-1), json!(1.5), json!("5")] {
        assert_eq!(fails(&app, "task.grade", json!({ "id": id, "score": bad, "comment": "", "pass": true })), "error.bad_value");
    }
}

#[test]
fn a_late_grade_does_not_cover_a_newer_answer_or_my_own() {
    let app = App::test("ko");
    let (seen, give) = held(&app);
    let send = |text: &str| call(&app, "task.send", json!({ "course": "c02", "unit": "task", "kind": "text", "text": text }))["id"].clone();
    let first = send("첫 답이에요");
    let asked = seen.recv_timeout(SEEN).unwrap();
    assert!(unit(&app, "c02", "task")["subs"][0]["busy"] == true);
    let second = send("다시 쓴 답이에요");
    give.send(Ok(good(&asked))).unwrap();
    let asked = seen.recv_timeout(SEEN).unwrap();
    call(&app, "task.grade", json!({ "id": second, "score": 55, "comment": "", "pass": false }));
    give.send(Ok(good(&asked))).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    let subs = unit(&app, "c02", "task")["subs"].clone();
    assert_eq!((&subs[0]["id"], &subs[0]["score"], &subs[0]["by"]), (&second, &json!(55), &json!("me")));
    assert_eq!((&subs[1]["id"], &subs[1]["state"], &subs[1]["score"]), (&first, &json!("wait"), &json!(null)));
}

#[test]
fn a_failed_new_grade_leaves_the_old_one() {
    let app = with_model("ko");
    let id = call(&app, "task.send", json!({ "course": "c02", "unit": "task", "kind": "text", "text": "죄송해요" }))["id"].clone();
    settle(&app);
    answers(&app, |_| Err("down".into()));
    call(&app, "task.regrade", json!({ "id": id }));
    settle(&app);
    let sub = unit(&app, "c02", "task")["subs"][0].clone();
    assert_eq!((&sub["state"], &sub["score"], &sub["error"]), (&json!("done"), &json!(70), &json!(true)));
}

#[test]
fn shows_seven_answers_and_older_ones_on_demand() {
    let app = App::test("ko");
    for n in 0..9 {
        call(&app, "task.send", json!({ "course": "c02", "unit": "task", "kind": "text", "text": format!("답 {n}") }));
    }
    let u = unit(&app, "c02", "task");
    assert_eq!((list(&u["subs"]).len(), &u["subs_total"], &u["subs"][0]["text"]), (7, &json!(9), &json!("답 8")));
    let older = call(&app, "task.older", json!({ "course": "c02", "unit": "task", "before": u["subs"][6]["id"] }));
    assert_eq!((list(&older["subs"]).len(), &older["subs"][1]["text"]), (2, &json!("답 0")));
}

#[test]
fn a_talk_is_handed_in_with_its_score() {
    let app = with_model("ko");
    let id = talk_about(&app, "c02");
    call(&app, "session.say", json!({ "id": id, "text": "두 번이나 늦어 정말 죄송해요." }));
    settle(&app);
    assert!(app.call("task.send", &json!({ "course": "c02", "unit": "task", "kind": "chat", "session": id })).is_err());
    assert_eq!(unit(&app, "c02", "task")["open_try"], id);
    assert_eq!(call(&app, "session.end", json!({ "id": id }))["state"], "scoring");
    settle(&app);
    let s = session(&app, &id);
    assert_eq!((&s["state"], &s["result"]["score"], &s["submitted"], &s["busy"]), (&json!("done"), &json!(70), &json!(null), &json!(null)));
    // Nobody is asked a second time.
    answers(&app, |_| panic!("asked again"));
    let sub = call(&app, "task.send", json!({ "course": "c02", "unit": "task", "kind": "chat", "session": id }))["id"].clone();
    let u = unit(&app, "c02", "task");
    assert_eq!((&u["subs"][0]["score"], &u["subs"][0]["session"], &u["subs"][0]["pass"]), (&json!(70), &id, &json!(true)));
    assert!(u["subs"][0]["text"].as_str().unwrap().contains("정말 죄송해요"));
    assert_eq!((&session(&app, &id)["submitted"], &u["tries"][0]["id"], &u["open_try"]), (&sub, &id, &json!(null)));
    call(&app, "session.delete", json!({ "ids": [id] }));
    assert_eq!(unit(&app, "c02", "task")["subs"][0]["session"], json!(null));
}

#[test]
fn a_unit_can_end_with_handing_in() {
    let app = App::test("ko");
    call(&app, "task.time", json!({ "course": "c02", "unit": "task", "limit": null, "due": null, "due_time": null, "ends": "sent" }));
    let id = call(&app, "task.send", json!({ "course": "c02", "unit": "task", "kind": "text", "text": "답" }))["id"].clone();
    assert_eq!(course(&app, "c02")["units"][2]["status"], "done");
    call(&app, "task.grade", json!({ "id": id, "score": 10, "comment": "", "pass": false }));
    let u = course(&app, "c02")["units"][2].clone();
    assert_eq!((&u["status"], &u["score"]), (&json!("done"), &json!(10)));
}

// ---------- time ----------
#[test]
fn a_time_limit_runs_over_the_new_year() {
    let app = with_model("ko");
    let start = local("2026-12-31", "23:50");
    at(&app, start);
    let here = json!({ "course": "c02", "unit": "task" });
    let send = |text: &str| app.call("task.send", &json!({ "course": "c02", "unit": "task", "kind": "text", "text": text }));
    call(&app, "task.time", json!({ "course": "c02", "unit": "task", "limit": 20, "ends": "graded" }));
    assert!(send("시작 전").is_err());
    call(&app, "task.start", here.clone());
    let time = unit(&app, "c02", "task")["time"].clone();
    assert_eq!((&time["end_at"], &time["over"]), (&json!(local("2027-01-01", "00:10")), &json!(null)));
    at(&app, start - 3_600_000);
    assert_eq!(unit(&app, "c02", "task")["time"]["end_at"], start - 3_600_000 + 20 * 60_000);
    at(&app, start + 60_000);
    call(&app, "task.start", here.clone());
    assert_eq!(unit(&app, "c02", "task")["time"]["started_at"], start);
    call(&app, "draft.save", json!({ "course": "c02", "unit": "task", "text": "쓰던 답이에요", "rev": 0 }));
    at(&app, start + 20 * 60_000);
    assert_eq!(unit(&app, "c02", "task")["subs"], json!([]));
    // The app was closed when the time ran out.
    at(&app, start + 5 * 3_600_000);
    app.handle("activate", &json!({ "host": { "data_dir": app.env().data, "db_path": app.env().db, "lang": "ko", "config": {}, "dir": env!("CARGO_MANIFEST_DIR") } })).unwrap();
    settle(&app);
    let u = unit(&app, "c02", "task");
    let sub = &u["subs"][0];
    assert_eq!((&sub["text"], &sub["auto"], &sub["at"], &sub["score"]), (&json!("쓰던 답이에요"), &json!(true), &json!(start + 20 * 60_000), &json!(70)));
    assert_eq!((&u["time"]["over"], &u["draft"]["text"], list(&u["subs"]).len()), (&json!("limit"), &json!(""), 1));
    assert_eq!(send("늦은 답").unwrap_err().1, "error.past_due");
}

#[test]
fn time_that_runs_out_with_nothing_written_is_not_passed() {
    let app = App::test("ko");
    let start = local("2026-03-02", "09:00");
    at(&app, start);
    call(&app, "task.time", json!({ "course": "c02", "unit": "task", "limit": 1, "ends": "graded" }));
    call(&app, "task.start", json!({ "course": "c02", "unit": "task" }));
    at(&app, start + 61_000);
    let before = call(&app, "rev", json!({}))["rev"].clone();
    assert_eq!(call(&app, "rev", json!({}))["rev"], before);
    assert_eq!(course(&app, "c02")["units"][2]["status"], "failed");
    call(&app, "task.start", json!({ "course": "c02", "unit": "task" }));
    let u = unit(&app, "c02", "task");
    assert_eq!((&u["time"]["over"], &u["time"]["started_at"], &course(&app, "c02")["units"][2]["status"]), (&json!(null), &json!(start + 61_000), &json!("doing")));
}

#[test]
fn a_due_date_closes_the_task() {
    let app = App::test("ko");
    at(&app, local("2026-03-02", "09:00"));
    let set = |due: Value, time: Value, limit: Value| app.call("task.time", &json!({ "course": "c02", "unit": "task", "limit": limit, "due": due, "due_time": time, "ends": "graded" }));
    assert_eq!(set(json!("2026-03-01"), json!(null), json!(null)).unwrap_err().1, "error.past_due");
    assert_eq!(set(json!("2026-02-30"), json!(null), json!(null)).unwrap_err().1, "error.bad_value");
    for bad in [0, 601] {
        assert_eq!(set(json!(null), json!(null), json!(bad)).unwrap_err().1, "error.bad_value");
    }
    set(json!("2026-03-02"), json!(null), json!(null)).unwrap();
    let send = || app.call("task.send", &json!({ "course": "c02", "unit": "task", "kind": "text", "text": "답" }));
    at(&app, local("2026-03-02", "23:59") + 59_000);
    send().unwrap();
    at(&app, local("2026-03-02", "23:59") + 59_001);
    assert_eq!(send().unwrap_err().1, "error.past_due");
    assert_eq!(unit(&app, "c02", "task")["time"]["over"], "due");
    assert_eq!(fails(&app, "try.start", json!({ "course": "c02", "unit": "ch9" })), "error.gone");
    set(json!("2026-03-05"), json!("10:00"), json!(5)).unwrap();
    assert_eq!(unit(&app, "c02", "task")["time"]["over"], json!(null));
}

// ---------- talks ----------
#[test]
fn a_talk_begins_with_the_words_of_the_task() {
    let app = App::test("ko");
    let id = talk_about(&app, "c02");
    let s = session(&app, &id);
    assert_eq!((&s["state"], &s["left"], &s["from"]["course"], list(&s["goals"]).len()), (&json!("live"), &json!(40), &json!("c02"), 5));
    assert_eq!(s["msgs"][0]["text"], json!(texts().raw("ko", "course.c02.task.opening").unwrap()));
    assert_eq!(call(&app, "try.start", json!({ "course": "c02", "unit": "task" }))["id"], id);
    assert_ne!(call(&app, "try.start", json!({ "course": "c02", "unit": "task", "fresh": true }))["id"], id);
    let mine = talk_about(&app, "c01");
    assert_eq!((session(&app, &mine)["msgs"].clone(), session(&app, &mine)["first"].clone()), (json!([]), json!("me")));
    assert_eq!(call(&app, "session.end", json!({ "id": mine }))["state"], "closed");
}

#[test]
fn a_changed_scene_gets_new_first_words() {
    let app = with_model("ko");
    let id = call(&app, "try.start", json!({ "course": "c02", "unit": "task" }))["id"].clone();
    assert_eq!(fails(&app, "session.edit", json!({ "id": id, "goals": [" "] })), "error.no_goals");
    call(&app, "session.edit", json!({ "id": id, "title": "새 제목", "goals": ["하나", "", "둘"], "scene": "다른 상황", "me": "나", "ai": "사장", "prompt": "너는 사장이야" }));
    call(&app, "session.begin", json!({ "id": id }));
    settle(&app);
    let s = session(&app, &id);
    assert_eq!((&s["goals"], &s["msgs"][0]["who"], list(&s["msgs"]).len()), (&json!(["하나", "둘"]), &json!("ai"), 1));
    assert_eq!(call(&app, "session.edit", json!({ "id": id, "title": "늦음", "goals": ["셋"] })), json!({ "started": true }));
    assert_eq!(session(&app, &id)["title"], "새 제목");
    let copy = call(&app, "session.copy", json!({ "id": id, "title": "늦음", "goals": ["셋"] }))["id"].clone();
    assert_eq!((&session(&app, &copy)["state"], &session(&app, &copy)["title"]), (&json!("ready"), &json!("늦음")));
}

#[test]
fn words_that_were_not_sent_stay() {
    let app = App::test("ko");
    answers(&app, |_| Err("down".into()));
    let id = talk_about(&app, "c02");
    call(&app, "session.say", json!({ "id": id, "text": "죄송해요" }));
    settle(&app);
    let s = session(&app, &id);
    assert_eq!((&s["error"], &s["msgs"][1]["failed"], &s["cut"]), (&json!("say"), &json!(true), &json!(false)));
    answers(&app, |p| Ok(good(p)));
    call(&app, "session.retry", json!({ "id": id }));
    settle(&app);
    let s = session(&app, &id);
    assert_eq!((&s["error"], &s["msgs"][1]["failed"], list(&s["msgs"]).len(), &s["left"]), (&json!(null), &json!(false), 3, &json!(39)));
    for (text, key) in [("", "error.nothing".to_string()), (&*"가".repeat(2001), "error.too_long".into())] {
        assert_eq!(fails(&app, "session.say", json!({ "id": id, "text": text })), key);
    }
}

#[test]
fn an_answer_after_stopping_is_thrown_away() {
    let app = App::test("ko");
    let (seen, give) = held(&app);
    let id = talk_about(&app, "c02");
    call(&app, "session.say", json!({ "id": id, "text": "죄송해요" }));
    let asked = seen.recv_timeout(SEEN).unwrap();
    call(&app, "session.say", json!({ "id": id, "text": "죄송해요" }));
    assert_eq!(fails(&app, "session.say", json!({ "id": id, "text": "또" })), "error.busy");
    assert_eq!(session(&app, &id)["busy"], "say");
    call(&app, "session.stop", json!({ "id": id }));
    give.send(Ok(good(&asked))).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    let s = session(&app, &id);
    assert_eq!((list(&s["msgs"]).len(), &s["busy"], &s["error"]), (2, &json!(null), &json!("say")));
    assert!(seen.try_recv().is_err());
}

#[test]
fn says_so_when_it_takes_long() {
    let app = App::test("ko");
    let (seen, give) = held(&app);
    let now = app.now();
    at(&app, now);
    let id = talk_about(&app, "c02");
    call(&app, "session.say", json!({ "id": id, "text": "죄송해요" }));
    let asked = seen.recv_timeout(SEEN).unwrap();
    let rev = call(&app, "rev", json!({}));
    assert_eq!((&rev["busy"], &session(&app, &id)["slow"]), (&json!(true), &json!(false)));
    at(&app, now + 15_001);
    assert_ne!(call(&app, "rev", json!({}))["rev"], rev["rev"]);
    assert_eq!(session(&app, &id)["slow"], true);
    give.send(Ok(good(&asked))).unwrap();
    settle(&app);
    assert_eq!(call(&app, "rev", json!({}))["busy"], false);
}

#[test]
fn work_that_was_going_on_when_the_app_closed_can_go_on() {
    let app = App::test("ko");
    let (seen, _give) = held(&app);
    let id = talk_about(&app, "c02");
    call(&app, "session.say", json!({ "id": id, "text": "죄송해요" }));
    let role = call(&app, "practice.start", json!({ "kind": "role", "topic": "일정" }))["id"].clone();
    let drill = call(&app, "practice.start", json!({ "kind": "drill", "topic": "회의" }))["id"].clone();
    let made = call(&app, "made.start", json!({ "topic": "거절", "way": "brief" }))["key"].clone();
    let sub = json!({ "course": "c03", "unit": "task", "kind": "text", "text": "답" });
    call(&app, "task.send", sub);
    call(&app, "helper.ask", json!({ "course": "c02", "unit": "read", "kind": "free", "text": "왜요?" }));
    call(&app, "topics.find", json!({ "kind": "role", "text": "회계" }));
    for _ in 0..7 {
        seen.recv_timeout(SEEN).unwrap();
    }
    let env = app.env();
    app.handle("activate", &json!({ "host": { "data_dir": env.data, "db_path": env.db, "lang": "ko", "config": {}, "dir": env!("CARGO_MANIFEST_DIR") } })).unwrap();
    let s = session(&app, &id);
    assert_eq!((&s["cut"], &s["error"], &s["busy"], &s["msgs"][1]["failed"]), (&json!(true), &json!("say"), &json!(null), &json!(true)));
    assert_eq!((&session(&app, &role)["state"], &session(&app, &role)["cut"]), (&json!("failed"), &json!(true)));
    assert_eq!((&session(&app, &drill)["error"], &session(&app, &drill)["cut"]), (&json!("question"), &json!(true)));
    assert_eq!((&unit(&app, made.as_str().unwrap(), "ch1")["state"], &unit(&app, "c03", "task")["subs"][0]["error"]), (&json!("failed"), &json!(true)));
    let helper = call(&app, "helper", json!({ "course": "c02", "unit": "read" }));
    assert_eq!((&helper["error"], &helper["back"], &helper["msgs"]), (&json!(true), &json!("왜요?"), &json!([])));
    assert_eq!(call(&app, "topics", json!({ "kind": "role" }))["found"]["by"], "cats");
    assert_eq!(call(&app, "sessions", json!({}))["rows"].as_array().unwrap().iter().filter(|r| r["cut"] == true).count(), 3);
    answers(&app, |p| Ok(good(p)));
    for id in [&id, &role, &drill] {
        call(&app, "session.retry", json!({ "id": id }));
    }
    settle(&app);
    assert_eq!((list(&session(&app, &id)["msgs"]).len(), &session(&app, &role)["state"]), (3, &json!("ready")));
    assert!(session(&app, &drill)["drill"]["question"].is_object());
}

#[test]
fn a_role_play_from_a_topic_to_its_result() {
    let app = with_model("ko");
    assert_eq!(fails(&app, "practice.start", json!({ "kind": "role", "topic": " " })), "error.nothing");
    let id = call(&app, "practice.start", json!({ "kind": "role", "topic": "늦어진 일정" }))["id"].clone();
    settle(&app);
    let s = session(&app, &id);
    assert_eq!((&s["state"], &s["title"], &s["msgs"]), (&json!("ready"), &json!("일정 알리기"), &json!([])));
    call(&app, "session.begin", json!({ "id": id }));
    assert_eq!(session(&app, &id)["msgs"][0]["text"], "무슨 일이에요?");
    call(&app, "session.say", json!({ "id": id, "text": "나흘 늦어져요" }));
    settle(&app);
    call(&app, "session.tick", json!({ "id": id, "secs": 50 }));
    call(&app, "session.tick", json!({ "id": id, "secs": 3000 }));
    call(&app, "session.end", json!({ "id": id }));
    settle(&app);
    let s = session(&app, &id);
    assert_eq!((&s["result"]["score"], &s["secs"], &s["from"]), (&json!(100), &json!(50), &json!(null)));
    let saved = call(&app, "session.save", json!({ "id": id }));
    let text = std::fs::read_to_string(app.env().data.join(saved["file"].as_str().unwrap())).unwrap();
    assert!(text.contains("00:00:50") && text.contains("나흘 늦어져요") && saved["name"] == "일정 알리기.txt");
    let again = call(&app, "session.again", json!({ "id": id }))["id"].clone();
    assert_eq!((&session(&app, &again)["state"], &session(&app, &again)["title"]), (&json!("ready"), &json!("일정 알리기")));
    assert_eq!(fails(&app, "session.say", json!({ "id": id, "text": "더" })), "error.over");
}

#[test]
fn a_situation_that_cannot_be_made_keeps_the_topic() {
    let app = App::test("ko");
    answers(&app, |p| {
        let mut v = good(p);
        v["goals"] = json!(["하나", "둘"]);
        Ok(v)
    });
    let id = call(&app, "practice.start", json!({ "kind": "role", "topic": "내 주제" }))["id"].clone();
    settle(&app);
    let s = session(&app, &id);
    assert_eq!((&s["state"], &s["topic"], &s["error"]), (&json!("failed"), &json!("내 주제"), &json!("make")));
}

#[test]
fn asks_about_the_goal_only_now_and_then() {
    let app = App::test("ko");
    answers(&app, |_| Ok(json!({ "reply": "네?", "off": true })));
    let id = talk_about(&app, "c02");
    let say = |n: i32| {
        call(&app, "session.say", json!({ "id": id, "text": format!("딴 얘기 {n}") }));
        settle(&app);
        session(&app, &id)["off"] == true
    };
    assert!(say(1));
    call(&app, "session.on", json!({ "id": id }));
    assert_eq!(session(&app, &id)["off"], false);
    assert_eq!([say(2), say(3), say(4)], [false, false, true]);
}

#[test]
fn a_talk_ends_by_itself_after_forty_turns() {
    let app = with_model("ko");
    let id = talk_about(&app, "c02");
    app.write(|x| (0..39).try_for_each(|n| crate::practice::speak(x, id.as_i64().unwrap(), "me", &format!("말 {n}"), false, x.now))).unwrap();
    assert_eq!(session(&app, &id)["left"], 1);
    call(&app, "session.say", json!({ "id": id, "text": "마지막" }));
    settle(&app);
    assert_eq!((&session(&app, &id)["state"], &session(&app, &id)["left"]), (&json!("done"), &json!(0)));
}

#[test]
fn a_talk_without_a_result_can_be_graded_by_oneself() {
    let app = App::test("ko");
    let id = talk_about(&app, "c02");
    app.write(|x| crate::practice::speak(x, id.as_i64().unwrap(), "me", "죄송해요", false, x.now)).unwrap();
    call(&app, "session.end", json!({ "id": id }));
    let s = session(&app, &id);
    assert_eq!((&s["state"], &s["error"], &s["result"]), (&json!("scoring"), &json!("score"), &json!(null)));
    call(&app, "session.self", json!({ "id": id, "goals": ["yes", "yes", "some", "some", "no"] }));
    let s = session(&app, &id);
    assert_eq!((&s["state"], &s["result"]["score"], &s["result"]["by"]), (&json!("done"), &json!(60), &json!("me")));
}

#[test]
fn gone_things_say_so() {
    let app = with_model("ko");
    let id = call(&app, "practice.start", json!({ "kind": "story", "topic": "일" }))["id"].clone();
    assert_eq!(call(&app, "session.delete", json!({ "ids": [id, 99] }))["n"], 1);
    settle(&app);
    for method in ["session", "session.say", "session.end", "story.pick", "session.save"] {
        assert_eq!(fails(&app, method, json!({ "id": id, "text": "x" })), "error.gone", "{method}");
    }
}

// ---------- questions and stories ----------
fn pick(app: &Arc<App>, id: &Value, right: bool) -> Value {
    let q = session(app, id)["drill"]["question"].clone();
    assert!(q["answer"].is_null() && q["options"][0]["why"].is_null());
    let answer: i64 = app.db().unwrap().query_row("SELECT answer FROM questions WHERE id = ?1", [q["id"].as_i64()], |r| r.get(0)).unwrap();
    let option = if right { answer } else { (answer + 1) % 4 } + 1;
    let ok = call(app, "drill.pick", json!({ "id": id, "question": q["id"], "option": option.to_string() }))["ok"].clone();
    assert_eq!(ok, right);
    // Pressing another one afterwards changes nothing.
    assert_eq!(call(app, "drill.pick", json!({ "id": id, "question": q["id"], "option": (option % 4 + 1).to_string() }))["ok"], ok);
    session(app, id)["drill"].clone()
}

#[test]
fn questions_follow_the_person() {
    let app = with_model("ko");
    let id = call(&app, "practice.start", json!({ "kind": "drill", "topic": "회의 요약" }))["id"].clone();
    settle(&app);
    let s = session(&app, &id);
    assert_eq!((&s["state"], &s["title"], &s["intro"], &s["drill"]["mastery"]), (&json!("live"), &json!("제목"), &json!("소개"), &json!(20)));
    let shown: Vec<Value> = [false, false, false, true]
        .into_iter()
        .map(|right| {
            let d = pick(&app, &id, right);
            settle(&app);
            assert_eq!(session(&app, &id)["drill"]["question"]["id"], d["question"]["id"]);
            call(&app, "drill.next", json!({ "id": id }));
            d["mastery"].clone()
        })
        .collect();
    assert_eq!(shown, [json!(17), json!(14), json!(12), json!(15)]);
    let d = session(&app, &id)["drill"].clone();
    assert_eq!((&d["hits"], &d["total"], &d["streak"], &d["question"]["picked"]), (&json!(1), &json!(4), &json!(1), &json!(null)));
    let asked: i64 = app.db().unwrap().query_row("SELECT count(DISTINCT ask) FROM questions", [], |r| r.get(0)).unwrap();
    assert_eq!(asked, 5);
    assert_eq!(call(&app, "session.end", json!({ "id": id }))["state"], "live");
    assert_eq!(call(&app, "sessions", json!({ "kind": "drill" }))["rows"][0]["mastery"], 15);
}

#[test]
fn questions_go_on_without_the_model() {
    let app = App::test("ko");
    answers(&app, |_| Err("down".into()));
    let id = call(&app, "practice.start", json!({ "kind": "drill", "topic": "회의록" }))["id"].clone();
    settle(&app);
    let ready = catalog::ready_keys().len();
    let mut seen = vec![];
    for _ in 0..=ready {
        let q = session(&app, &id)["drill"]["question"].clone();
        assert_eq!(q["ready"], true);
        seen.push(q["ask"].clone());
        pick(&app, &id, true);
        settle(&app);
        call(&app, "drill.next", json!({ "id": id }));
    }
    assert_eq!(seen[0], json!(texts().raw("ko", "course.c05.read.check.ask").unwrap()));
    assert_eq!(seen[ready], seen[0]);
    let first: std::collections::HashSet<String> = seen[..ready].iter().map(Value::to_string).collect();
    assert_eq!(first.len(), ready);
}

#[test]
fn the_next_question_is_waited_for_and_can_be_skipped() {
    let app = App::test("ko");
    let (seen, give) = held(&app);
    let id = call(&app, "practice.start", json!({ "kind": "drill", "topic": "표" }))["id"].clone();
    give.send(Ok(good(&seen.recv_timeout(SEEN).unwrap()))).unwrap();
    settle(&app);
    pick(&app, &id, true);
    seen.recv_timeout(SEEN).unwrap();
    assert_eq!(session(&app, &id)["busy"], json!(null));
    call(&app, "drill.next", json!({ "id": id }));
    let s = session(&app, &id);
    assert_eq!((&s["busy"], &s["drill"]["question"]), (&json!("question"), &json!(null)));
    call(&app, "session.stop", json!({ "id": id }));
    assert_eq!(session(&app, &id)["drill"]["question"]["ready"], true);
}

#[test]
fn questions_with_the_same_options_are_refused() {
    let app = App::test("ko");
    let n = Arc::new(Mutex::new(0));
    answers(&app, move |p| {
        let mut v = good(p);
        *lock(&n) += 1;
        match *lock(&n) {
            1 => v["wrong"][0]["text"] = json!(" 맞음 "),
            2 => v["ask"] = json!("In English only"),
            _ => {}
        }
        Ok(v)
    });
    let id = call(&app, "practice.start", json!({ "kind": "drill", "topic": "표" }))["id"].clone();
    settle(&app);
    assert_eq!(session(&app, &id)["drill"]["question"]["ready"], false);
}

#[test]
fn a_story_ends_after_six_choices() {
    let app = with_model("ko");
    let id = call(&app, "practice.start", json!({ "kind": "story", "topic": "발표 전날" }))["id"].clone();
    settle(&app);
    for n in 1..=6 {
        let s = session(&app, &id);
        assert_eq!(s["story"]["n"], n);
        assert!(!s["story"].to_string().contains("score") && s["story"]["scenes"][n - 1]["remark"].is_null());
        let good = list(&s["story"]["scenes"][n - 1]["options"]).iter().position(|o| o["title"] == "하나").unwrap();
        call(&app, "story.pick", json!({ "id": id, "n": n, "option": good }));
        if n < 6 {
            // Choosing again in the same scene changes nothing.
            call(&app, "story.pick", json!({ "id": id, "n": n, "option": (good + 1) % 3 }));
        }
        settle(&app);
    }
    let s = session(&app, &id);
    assert_eq!((&s["state"], &s["result"]["score"], &s["result"]["analysis"]), (&json!("done"), &json!(90), &json!("가あ中 잘 골랐어요")));
    assert_eq!((&s["story"]["scenes"][0]["show_art"], &s["story"]["scenes"][1]["show_art"]), (&json!(true), &json!(false)));
    let again = call(&app, "session.again", json!({ "id": id }))["id"].clone();
    let s = session(&app, &again);
    assert_eq!((&s["state"], &s["story"]["n"], &s["story"]["scenes"][0]["picked"]), (&json!("live"), &json!(1), &json!(null)));
    assert_eq!(call(&app, "session.end", json!({ "id": again }))["state"], "closed");
}

#[test]
fn a_story_has_its_score_without_the_model() {
    let app = with_model("ko");
    let id = call(&app, "practice.start", json!({ "kind": "story", "topic": "발표 전날" }))["id"].clone();
    settle(&app);
    answers(&app, |_| Err("down".into()));
    call(&app, "story.pick", json!({ "id": id, "n": 1, "option": 0 }));
    settle(&app);
    assert_eq!((&session(&app, &id)["state"], &session(&app, &id)["error"]), (&json!("live"), &json!("scene")));
    call(&app, "session.end", json!({ "id": id }));
    settle(&app);
    let s = session(&app, &id);
    assert_eq!((&s["state"], &s["result"]["analysis"], s["result"]["score"].is_i64()), (&json!("done"), &json!(""), true));
}

// ---------- topics ----------
#[test]
fn topics_do_not_come_back_at_once() {
    let app = with_model("ko");
    let mut used = vec![];
    for _ in 0..6 {
        let topic = call(&app, "topics.lucky", json!({ "kind": "drill" }))["topic"].clone();
        assert!(!used.contains(&topic));
        call(&app, "practice.start", json!({ "kind": "drill", "topic": topic }));
        used.push(topic);
    }
    for _ in 0..20 {
        let chips = call(&app, "topics", json!({ "kind": "drill" }))["chips"].clone();
        assert!(list(&chips).len() == 6 && list(&chips).iter().all(|c| !used.contains(c)));
    }
    settle(&app);
    call(&app, "topics.find", json!({ "kind": "drill", "text": "인사팀" }));
    settle(&app);
    let found = call(&app, "topics", json!({ "kind": "drill" }))["found"].clone();
    assert_eq!((&found["by"], list(&found["topics"]).len()), (&json!("ai"), 6));
    answers(&app, |_| Err("down".into()));
    call(&app, "topics.find", json!({ "kind": "role", "text": "계약서" }));
    settle(&app);
    assert_eq!(call(&app, "topics", json!({ "kind": "role" }))["found"], json!({ "topics": ["계약서 문구 바꿔 달라 하기"], "by": "ready", "about": "계약서" }));
}

#[test]
fn what_is_made_stays_in_the_work_the_topic_was_found_for() {
    let app = App::test("ko");
    let asked = Arc::new(Mutex::new(vec![]));
    let kept = asked.clone();
    answers(&app, move |p| {
        lock(&kept).push(serde_json::from_str::<Value>(p["input"].as_str().unwrap()).unwrap()["person"].clone());
        Ok(good(p))
    });
    let begin = |method: &str, args: Value| {
        let out = call(&app, method, args);
        settle(&app);
        out
    };
    let nurse = |kind: &str| json!({ "kind": kind, "topic": "인수인계", "person": "간호사" });
    begin("practice.start", nurse("role"));
    begin("practice.start", nurse("drill"));
    let story = begin("practice.start", nurse("story"))["id"].clone();
    begin("story.pick", json!({ "id": story, "n": 1, "option": 0 }));
    let again = begin("session.again", json!({ "id": story }))["id"].clone();
    begin("story.pick", json!({ "id": again, "n": 1, "option": 1 }));
    let made = begin("made.start", json!({ "topic": "인수인계", "way": "brief", "person": "간호사" }))["key"].clone();
    let seen = std::mem::take(&mut *lock(&asked));
    // All of a course but its questions, which are about its text.
    assert!(seen.iter().filter(|p| p.is_null()).count() == 1 && seen.iter().filter(|p| **p == "간호사").count() >= 11, "{seen:?}");
    assert_eq!(course(&app, made.as_str().unwrap())["person"], "간호사");
    begin("practice.start", json!({ "kind": "role", "topic": "인수인계" }));
    assert_eq!(*lock(&asked), [Value::Null]);
}

// ---------- made courses ----------
fn make(app: &Arc<App>) -> String {
    let key = call(app, "made.start", json!({ "topic": "거절 메일", "way": "custom", "prefs": { "aim": "deep", "job": "상담" } }))["key"].as_str().unwrap().to_string();
    settle(app);
    key
}

#[test]
fn a_made_course_is_read_and_answered() {
    let app = with_model("ko");
    let key = make(&app);
    let c = course(&app, &key);
    assert_eq!((&c["title"], &c["enrolled"], &c["busy"], &c["minutes"]), (&json!("거절하기"), &json!(true), &json!(false), &json!(12)));
    assert!(list(&c["units"]).iter().all(|u| u["state"] == "ready" && u["open"] == true));
    let ch = unit(&app, &key, "ch1");
    assert_eq!((&ch["art"], &ch["blocks"][1]["t"], &ch["blocks"][2]["t"]), (&json!("two"), &json!("h"), &json!("list")));
    for n in 1..=3 {
        call(&app, "made.read", json!({ "course": key, "n": n }));
    }
    assert_eq!((&course(&app, &key)["progress"], &course(&app, &key)["status"]), (&json!(75), &json!("doing")));
    assert_eq!(call(&app, "made.read", json!({ "course": key, "n": 4 }))["next"], "quiz");
    assert_eq!(course(&app, &key)["status"], "done");
    let kept: String = app.db().unwrap().query_row("SELECT quiz FROM made", [], |r| r.get(0)).unwrap();
    let kept: Value = serde_json::from_str(&kept).unwrap();
    for n in 0..6 {
        assert!(unit(&app, &key, "quiz")["items"][n]["answer"].is_null());
        let answer = kept[n]["answer"].as_i64().unwrap();
        let option = if n < 4 { answer } else { (answer + 1) % 4 } + 1;
        assert_eq!(call(&app, "quiz.pick", json!({ "course": key, "n": n, "option": option.to_string() }))["ok"], n < 4);
        call(&app, "quiz.pick", json!({ "course": key, "n": n, "option": (option % 4 + 1).to_string() }));
    }
    let quiz = unit(&app, &key, "quiz");
    assert_eq!((&quiz["done"], &quiz["score"], &quiz["items"][5]["ok"]), (&json!(true), &json!(67), &json!(false)));
    call(&app, "quiz.again", json!({ "course": key }));
    assert_eq!((&unit(&app, &key, "quiz")["done"], &unit(&app, &key, "quiz")["items"][0]["picked"]), (&json!(false), &json!(null)));
    call(&app, "task.send", json!({ "course": key, "unit": "task", "kind": "text", "text": "거절하는 메일이에요." }));
    settle(&app);
    assert_eq!(unit(&app, &key, "task")["subs"][0]["score"], 70);
    let row = call(&app, "sessions", json!({ "kind": "learn" }))["rows"][0].clone();
    assert_eq!((&row["course"], &row["id"], &row["state"], &row["progress"]), (&json!(key), &json!(null), &json!("done"), &json!(100)));
    talk_about(&app, &key);
    call(&app, "made.delete", json!({ "course": key }));
    assert_eq!((list(&call(&app, "state", json!({}))["courses"]).len(), &call(&app, "sessions", json!({}))["total"]), (12, &json!(0)));
}

#[test]
fn a_part_that_failed_is_made_again() {
    let app = App::test("ko");
    let broken = |p: &Value| p["input"].as_str().is_some_and(|i| serde_json::from_str::<Value>(i).unwrap()["this_chapter"]["title"] == "3번째 장");
    answers(&app, move |p| if broken(p) { Err("down".into()) } else { Ok(good(p)) });
    let key = make(&app);
    let states = |app: &Arc<App>| list(&course(app, &key)["units"]).iter().map(|u| u["state"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(states(&app), ["ready", "ready", "failed", "ready", "failed", "ready"]);
    assert_eq!(unit(&app, &key, "ch3")["error"], true);
    answers(&app, |p| Ok(good(p)));
    call(&app, "made.retry", json!({ "course": key, "what": 3 }));
    settle(&app);
    assert_eq!(states(&app), ["ready"; 6]);
    // A chapter that is written anew keeps its old words when that fails.
    answers(&app, |_| Err("down".into()));
    call(&app, "made.retry", json!({ "course": key, "what": "1" }));
    settle(&app);
    assert_eq!(states(&app), ["ready"; 6]);
    let key = make(&app);
    assert!(list(&course(&app, &key)["units"]).iter().all(|u| u["state"] == "failed"));
    answers(&app, |p| Ok(good(p)));
    call(&app, "made.retry", json!({ "course": key, "what": "all" }));
    settle(&app);
    assert!(list(&course(&app, &key)["units"]).iter().all(|u| u["state"] == "ready"));
}

#[test]
fn a_course_that_is_removed_stops_being_written() {
    let app = App::test("ko");
    let (seen, give) = held(&app);
    let key = call(&app, "made.start", json!({ "topic": "거절", "way": "brief" }))["key"].clone();
    let asked = seen.recv_timeout(SEEN).unwrap();
    let c = course(&app, key.as_str().unwrap());
    assert_eq!((&c["busy"], &c["title"], &c["units"][0]["state"]), (&json!(true), &json!("거절"), &json!("making")));
    call(&app, "made.delete", json!({ "course": key }));
    give.send(Ok(good(&asked))).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(list(&call(&app, "state", json!({}))["courses"]).len(), 12);
    assert!(seen.try_recv().is_err());
}

// ---------- the helper ----------
#[test]
fn the_helper_asks_and_answers() {
    let app = with_model("ko");
    let here = json!({ "course": "c02", "unit": "read" });
    let ask = |kind: &str, text: &str| call(&app, "helper.ask", json!({ "course": "c02", "unit": "read", "kind": kind, "text": text }));
    ask("free", "왜 그런가요?");
    settle(&app);
    ask("quiz", "");
    settle(&app);
    let m = call(&app, "helper", here.clone());
    assert_eq!((&m["ok"], list(&m["msgs"]).len(), &m["msgs"][3]["q"]["many"], &m["msgs"][3]["q"]["answer"]), (&json!(true), 4, &json!(true), &json!(null)));
    let options = list(&m["msgs"][3]["q"]["options"]).clone();
    let of = |start: &str| options.iter().filter(|o| o["text"].as_str().unwrap().starts_with(start)).map(|o| o["id"].clone()).collect::<Vec<_>>();
    call(&app, "helper.answer", json!({ "course": "c02", "unit": "read", "n": 3, "picked": of("틀림") }));
    let q = call(&app, "helper", here.clone())["msgs"][3]["q"].clone();
    assert_eq!((&q["ok"], &q["answer"], &q["why"]), (&json!(false), &json!(null), &json!(null)));
    call(&app, "helper.answer", json!({ "course": "c02", "unit": "read", "n": 3, "picked": of("맞음") }));
    let q = call(&app, "helper", here.clone())["msgs"][3]["q"].clone();
    assert_eq!((&q["ok"], &q["answer"]), (&json!(true), &json!(of("맞음"))));
    let now = app.now();
    at(&app, now + 3 * 3_600_000 - 10_000);
    assert_eq!(list(&call(&app, "helper", here.clone())["msgs"]).len(), 4);
    at(&app, now + 3 * 3_600_000 + 10_000);
    assert_eq!(list(&call(&app, "helper", here.clone())["msgs"]).len(), 0);
    assert_eq!(call(&app, "helper", json!({ "course": "c02", "unit": "test" }))["ok"], false);
}

#[test]
fn words_to_the_helper_come_back() {
    let app = App::test("ko");
    let (seen, give) = held(&app);
    let here = json!({ "course": "c02", "unit": "task" });
    call(&app, "helper.ask", json!({ "course": "c02", "unit": "task", "kind": "free", "text": "답을 써 줘" }));
    let asked = seen.recv_timeout(SEEN).unwrap();
    assert!(asked["system"].as_str().unwrap().contains("Never write the answer"));
    assert_eq!(call(&app, "helper", here.clone())["busy"], true);
    call(&app, "helper.stop", here.clone());
    give.send(Ok(good(&asked))).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    let m = call(&app, "helper", here.clone());
    assert_eq!((&m["back"], &m["error"], &m["msgs"]), (&json!("답을 써 줘"), &json!(false), &json!([])));
}

// ---------- files ----------
fn zipped(parts: &[(&str, &str)]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    for (name, text) in parts {
        z.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(text.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}

#[test]
fn reads_the_words_of_files() {
    let read = |name: &str, bytes: &[u8]| files::read(name, bytes, "ko");
    assert_eq!(read("a.txt", "안녕\r\n\r\n\r\n하세요".as_bytes()).unwrap(), "안녕\n\n하세요");
    assert_eq!(read("a.csv", &encoding_rs::EUC_KR.encode("지점,매출").0).unwrap(), "지점,매출");
    assert_eq!(files::read("a.txt", &encoding_rs::SHIFT_JIS.encode("会議のメモ").0, "ja").unwrap(), "会議のメモ");
    assert_eq!(files::read("a.txt", &encoding_rs::WINDOWS_1252.encode("réunion").0, "fr").unwrap(), "réunion");
    assert_eq!(read("a.md", &[0xff, 0xfe, 0x48, 0x00, 0x69, 0x00]).unwrap(), "Hi");
    let doc = zipped(&[("word/document.xml", r#"<w:document xmlns:w="w"><w:p><w:r><w:t>첫 </w:t><w:t>줄</w:t></w:r></w:p><w:tbl><w:tr><w:tc><w:p><w:t>이름</w:t></w:p></w:tc><w:tc><w:p><w:t>값</w:t></w:p></w:tc></w:tr></w:tbl></w:document>"#)]);
    assert_eq!(read("a.docx", &doc).unwrap(), "첫 줄\n| 이름 | 값 |");
    let slide = |t: &str| format!(r#"<p:sld xmlns:p="p" xmlns:a="a"><a:p><a:t>{t}</a:t></a:p></p:sld>"#);
    let ppt = zipped(&[("ppt/slides/slide10.xml", &slide("열")), ("ppt/slides/slide2.xml", &slide("둘"))]);
    assert_eq!(read("a.PPTX", &ppt).unwrap(), "둘\n\n열");
    let xlsx = zipped(&[
        ("xl/sharedStrings.xml", r#"<sst><si><t>지점</t></si><si><r><t>중앙</t></r><r><t>점</t></r></si></sst>"#),
        ("xl/worksheets/sheet1.xml", r#"<worksheet><row><c r="A1" t="s"><v>0</v></c><c r="C1"><v>12</v></c></row><row><c r="A2" t="s"><v>1</v></c><c r="B2" t="inlineStr"><is><t>글</t></is></c></row></worksheet>"#),
    ]);
    assert_eq!(read("a.xlsx", &xlsx).unwrap(), "지점\t\t12\n중앙점\t글");
    for (name, bytes) in [("a.pdf", &b"%PDF-1.4 broken"[..]), ("a.docx", b"no zip"), ("a.png", b"x"), ("a", b"x")] {
        assert_eq!(read(name, bytes).unwrap_err().1, "error.file_kind", "{name}");
    }
    assert_eq!(read("a.txt", b" \n ").unwrap_err().1, "error.file_empty");
    let bomb = zipped(&[("word/document.xml", &" ".repeat(21 * 1024 * 1024))]);
    assert!(bomb.len() < 100_000);
    assert_eq!(read("a.docx", &bomb).unwrap_err().1, "error.file_big");
}

#[test]
fn reads_a_pdf() {
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let body = "BT /F1 24 Tf 72 700 Td (Plain practice) Tj ET";
    let parts = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".into(),
        format!("<< /Length {} >>\nstream\n{body}\nendstream", body.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
    ];
    let mut places = vec![];
    for (i, p) in parts.iter().enumerate() {
        places.push(pdf.len());
        pdf.extend(format!("{} 0 obj\n{p}\nendobj\n", i + 1).into_bytes());
    }
    let start = pdf.len();
    pdf.extend(b"xref\n0 6\n0000000000 65535 f \n");
    places.iter().for_each(|p| pdf.extend(format!("{p:010} 00000 n \n").into_bytes()));
    pdf.extend(format!("trailer << /Size 6 /Root 1 0 R >>\nstartxref\n{start}\n%%EOF").into_bytes());
    assert_eq!(files::read("a.pdf", &pdf, "en").unwrap(), "Plain practice");
}

#[test]
fn takes_only_files_from_its_own_folder() {
    use base64::Engine;
    let app = with_model("ko");
    call(&app, "enroll", json!({ "course": "c02" }));
    let data = app.env().data;
    std::fs::create_dir_all(data.join("drops/1")).unwrap();
    std::fs::write(data.join("drops/1/메모.txt"), "두 번 늦어 죄송해요").unwrap();
    let outside = data.parent().unwrap().join(format!("{}-secret.txt", data.file_name().unwrap().to_string_lossy()));
    std::fs::write(&outside, "비밀").unwrap();
    for bad in [outside.to_string_lossy().to_string(), format!("../{}", outside.file_name().unwrap().to_string_lossy()), "nothing.txt".into(), String::new()] {
        assert_eq!(fails(&app, "file.take", json!({ "path": bad, "name": "a.txt", "use": "task" })), "error.file_wait");
    }
    let path = data.join("drops/1/메모.txt");
    let got = call(&app, "file.take", json!({ "path": path, "name": "메모.txt", "use": "task" }));
    assert_eq!((&got["name"], &got["readable"], &got["size"]), (&json!("메모.txt"), &json!(true), &json!(27)));
    call(&app, "task.send", json!({ "course": "c02", "unit": "task", "kind": "file", "file": got["id"] }));
    settle(&app);
    let sub = unit(&app, "c02", "task")["subs"][0].clone();
    assert_eq!((&sub["file"]["name"], &sub["score"]), (&json!("메모.txt"), &json!(70)));
    let data64 = base64::engine::general_purpose::STANDARD.encode(b"\x89PNG");
    assert_eq!(fails(&app, "file.put", json!({ "name": "a.png", "data": data64, "use": "learn" })), "error.file_kind");
    let png = call(&app, "file.put", json!({ "name": "../a.png", "data": data64, "use": "task" }));
    assert_eq!((&png["readable"], &png["name"]), (&json!(false), &json!("_a.png")));
    let id = call(&app, "task.send", json!({ "course": "c02", "unit": "task", "kind": "file", "file": png["id"] }))["id"].clone();
    let sub = unit(&app, "c02", "task")["subs"][0].clone();
    assert_eq!((&sub["state"], &sub["busy"], &sub["error"]), (&json!("wait"), &json!(false), &json!(false)));
    assert_eq!(fails(&app, "task.regrade", json!({ "id": id })), "error.file_kind");
    let source = data64_of("거절하는 법을 적은 글이에요");
    let file = call(&app, "file.put", json!({ "name": "거절.md", "data": source, "use": "learn" }))["id"].clone();
    let key = call(&app, "made.start", json!({ "topic": "", "way": "brief", "file": file }))["key"].clone();
    settle(&app);
    let topic: String = app.db().unwrap().query_row("SELECT topic FROM made", [], |r| r.get(0)).unwrap();
    assert_eq!(topic, "거절");
    let held = std::fs::read_dir(data.join("files")).unwrap().count();
    call(&app, "made.delete", json!({ "course": key }));
    assert_eq!(std::fs::read_dir(data.join("files")).unwrap().count(), held - 1);
}

fn data64_of(text: &str) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(text)
}

// ---------- the sample ----------
#[test]
fn the_sample_shows_every_kind_of_record() {
    let app = App::test("ko");
    assert_eq!(call(&app, "sample.load", json!({}))["added"], true);
    assert_eq!(call(&app, "sample.load", json!({}))["added"], false);
    let status = |k: &str| (course(&app, k)["status"].clone(), course(&app, k)["progress"].clone(), course(&app, k)["score"].clone());
    assert_eq!(status("c02"), (json!("done"), json!(100), json!(75)));
    assert_eq!(status("c05"), (json!("doing"), json!(50), json!(null)));
    assert_eq!(status("c07"), (json!("failed"), json!(75), json!(60)));
    assert_eq!(status("m1"), (json!("doing"), json!(50), json!(null)));
    let u = unit(&app, "c02", "task");
    let (now, before) = (&u["subs"][0], &u["subs"][1]);
    assert_eq!((&now["kind"], &now["score"], &now["pass"], &before["score"], &before["pass"]), (&json!("chat"), &json!(70), &json!(true), &json!(60), &json!(false)));
    let talk = session(&app, &now["session"]);
    assert_eq!((list(&talk["msgs"]).len(), list(&talk["result"]["better"]).len(), &talk["submitted"]), (5, 2, &now["id"]));
    let mine: String = list(&talk["msgs"]).iter().filter(|m| m["who"] == "me").map(|m| m["text"].as_str().unwrap()).collect();
    for g in list(&talk["result"]["goals"]) {
        assert!(mine.contains(g["quote"].as_str().unwrap()), "{g}");
    }
    let rows = call(&app, "sessions", json!({}))["rows"].clone();
    let row = |kind: &str| list(&rows).iter().find(|r| r["kind"] == kind).unwrap().clone();
    assert_eq!((&row("role")["score"], &row("story")["score"], &row("drill")["mastery"], &row("learn")["progress"]), (&json!(70), &json!(72), &json!(15), &json!(50)));
    let drill = session(&app, &row("drill")["id"])["drill"].clone();
    assert_eq!((&drill["hits"], &drill["total"], &drill["question"]["picked"]), (&json!(1), &json!(4), &json!(null)));
    let story = session(&app, &row("story")["id"])["story"].clone();
    assert_eq!((&story["n"], &story["scenes"][0]["show_art"]), (&json!(3), &json!(true)));
    assert_eq!(list(&unit(&app, "m1", "quiz")["items"]).len(), 6);
    let kinds: Vec<Value> = list(&unit(&app, "m1", "ch1")["blocks"]).iter().map(|b| b["t"].clone()).collect();
    assert_eq!(kinds, ["p", "h", "list", "p", "h", "table", "p"]);
    assert_eq!(call(&app, "state", json!({}))["first"], true);
    assert!(!call(&app, "state", json!({})).to_string().contains("sample_data"));
}

#[test]
fn clearing_the_sample_leaves_my_own_work() {
    let app = with_model("ko");
    call(&app, "unit.done", json!({ "course": "c07", "unit": "steps" }));
    call(&app, "sample.load", json!({}));
    assert_eq!((&course(&app, "c07")["progress"], &unit(&app, "c07", "task")["subs"]), (&json!(25), &json!([])));
    call(&app, "open", json!({ "course": "c05", "unit": "task" }));
    call(&app, "unit.done", json!({ "course": "c02", "unit": "steps" }));
    call(&app, "task.send", json!({ "course": "c02", "unit": "task", "kind": "text", "text": "내가 쓴 답" }));
    settle(&app);
    call(&app, "task.grade", json!({ "id": unit(&app, "c02", "task")["subs"][0]["id"], "score": 30, "comment": "", "pass": false }));
    assert!(call(&app, "sample.clear", json!({}))["n"].as_i64().unwrap() > 5);
    let s = call(&app, "state", json!({}));
    assert_eq!((&s["sample"], &s["sessions"], list(&s["courses"]).len()), (&json!(false), &json!(0), 12));
    let c = course(&app, "c02");
    assert_eq!((&c["enrolled"], &c["sample"], &c["units"][2]["status"], &c["units"][0]["status"], &c["units"][3]["status"]), (&json!(true), &json!(false), &json!("failed"), &json!("none"), &json!("none")));
    assert_eq!(list(&unit(&app, "c02", "task")["subs"]).len(), 1);
    assert_eq!((&course(&app, "c05")["enrolled"], &course(&app, "c05")["status"]), (&json!(false), &json!("none")));
    assert_eq!(course(&app, "c07")["progress"], 25);
}

// ---------- the end ----------
#[test]
fn the_end_leads_to_the_next_course() {
    let app = App::test("ko");
    let set = |course: &str, status: &str| {
        app.write(|x| catalog::get(course).unwrap().units.iter().try_for_each(|u| crate::learn::set_unit(x, course, &u.key, status, None, false))).unwrap();
    };
    let next = |course: &str| call(&app, "finish", json!({ "course": course }))["next"]["key"].clone();
    set("c02", "done");
    assert_eq!((next("c02"), next("c01"), next("c12")), (json!("c03"), json!("c03"), json!("c01")));
    set("c03", "done");
    assert_eq!(next("c02"), "c04");
    set("c08", "done");
    assert_eq!(next("c08"), "c09");
    set("c04", "failed");
    let f = call(&app, "finish", json!({ "course": "c04" }));
    assert_eq!((&f["status"], &f["failed_unit"], &f["score"]), (&json!("failed"), &json!("read"), &json!(null)));
    catalog::all().iter().for_each(|c| set(&c.key, "done"));
    assert_eq!(next("c02"), json!(null));
}

// ---------- tools ----------
fn tool(app: &Arc<App>, name: &str, args: Value) -> Result<Value, String> {
    tools::call(app, name, &args, None, false).map_err(|e| e.1)
}

fn edit(app: &Arc<App>, args: Value) -> Result<Value, String> {
    tool(app, "ai_practice_edit", args).map(|v| v["result"].clone())
}

#[test]
fn tools_find_and_read_without_giving_answers() {
    let app = with_model("ko");
    call(&app, "sample.load", json!({}));
    let found = |args: Value| list(&tool(&app, "ai_practice_courses", args).unwrap()["result"]["courses"]).iter().map(|c| c["key"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(found(json!({ "cats": ["mail"] })), ["c02", "c03"]);
    assert_eq!(found(json!({ "status": "failed" })), ["c07"]);
    assert_eq!(found(json!({ "mine": true })), ["m1", "c02", "c05", "c07"]);
    assert_eq!(found(json!({ "favorite": true })), ["c05"]);
    assert!(found(json!({ "text": "  회의록 " })).contains(&"c05".to_string()));
    let read = |course: &str, unit: &str| tool(&app, "ai_practice_unit", json!({ "course": course, "unit": unit })).unwrap()["result"].to_string();
    for (course, unit) in [("c02", "read"), ("c02", "test"), ("c07", "test"), ("m1", "quiz")] {
        let text = read(course, unit);
        assert!(!text.contains("\"answer\"") && !text.contains("\"why\""), "{course} {unit}");
    }
    assert!(read("c02", "steps").contains("\"why\""));
    for row in list(&call(&app, "sessions", json!({}))["rows"]).iter().filter(|r| !r["id"].is_null()) {
        let text = tool(&app, "ai_practice_sessions", json!({ "id": row["id"] })).unwrap()["result"].to_string();
        assert!(!text.contains("\"answer\"") && !text.contains("\"why\""));
        assert!(row["kind"] != "story" || text.matches("\"score\"").count() == 1);
    }
}

#[test]
fn tools_do_what_the_screen_does() {
    let app = with_model("ko");
    let here = |action: &str, unit: &str| json!({ "action": action, "course": "c02", "unit": unit });
    let with = |mut v: Value, k: &str, x: Value| {
        v[k] = x;
        v
    };
    edit(&app, json!({ "action": "enroll", "course": "c02" })).unwrap();
    assert!(edit(&app, here("complete_unit", "read")).unwrap_err().contains("option"));
    edit(&app, with(here("save_draft", "task"), "text", json!("하나"))).unwrap();
    assert_eq!(edit(&app, with(here("save_draft", "task"), "text", json!("둘"))).unwrap()["clash"], true);
    let sub = edit(&app, with(here("submit_task", "task"), "text", json!("죄송해요. 3시까지 알려 드릴게요."))).unwrap()["submission"].clone();
    settle(&app);
    assert_eq!(unit(&app, "c02", "task")["subs"][0]["score"], 70);
    edit(&app, json!({ "action": "grade_task", "submission": sub, "pass": true, "score": 90 })).unwrap();
    assert!(edit(&app, json!({ "action": "grade_task", "submission": sub, "pass": false })).unwrap_err().contains("replace_grade"));
    let q = edit(&app, here("start_test", "test")).unwrap();
    assert_eq!((&q["number"], &q["total"]), (&json!(1), &json!(5)));
    for n in 0..5 {
        let answer = answer_for(&app, q["test"].as_i64().unwrap(), n, true);
        let next = edit(&app, with(here("answer_test", "test"), "answer", answer)).unwrap();
        assert!(!next.to_string().contains("\"why\""));
        assert_eq!(next["result"]["pass"], if n == 4 { json!(true) } else { json!(null) });
    }
    let talk = edit(&app, with(here("start_practice", "task"), "goals", json!(["하나만"]))).unwrap()["session"].clone();
    settle(&app);
    edit(&app, json!({ "action": "say", "session": talk, "text": "죄송해요" })).unwrap();
    settle(&app);
    edit(&app, json!({ "action": "end_practice", "session": talk })).unwrap();
    settle(&app);
    assert_eq!((&session(&app, &talk)["goals"], &session(&app, &talk)["state"]), (&json!(["하나만"]), &json!("done")));
    let drill = edit(&app, json!({ "action": "start_practice", "kind": "drill", "topic": "표" })).unwrap()["session"].clone();
    settle(&app);
    edit(&app, json!({ "action": "answer_question", "session": drill, "option": "1" })).unwrap();
    settle(&app);
    edit(&app, json!({ "action": "answer_question", "session": drill })).unwrap();
    assert_eq!(session(&app, &drill)["drill"]["question"]["picked"], json!(null));
    let story = edit(&app, json!({ "action": "start_practice", "kind": "story", "topic": "표" })).unwrap()["session"].clone();
    settle(&app);
    edit(&app, json!({ "action": "choose", "session": story, "option": "2" })).unwrap();
    settle(&app);
    assert_eq!(session(&app, &story)["story"]["scenes"][0]["picked"], 1);
    let made = edit(&app, json!({ "action": "make_course", "topic": "거절", "source": "거절은 짧게 해요" })).unwrap()["course"].clone();
    settle(&app);
    edit(&app, json!({ "action": "answer_quiz", "course": made, "n": 0, "option": "1" })).unwrap();
    edit(&app, with(here("ask_helper", "read"), "text", json!("왜요?"))).unwrap();
    settle(&app);
    assert!(edit(&app, json!({ "action": "say", "session": talk })).unwrap_err().contains("`text`"));
    assert!(!edit(&app, json!({ "action": "say", "session": 999, "text": "x" })).unwrap_err().contains("error."));
}

#[test]
fn removes_only_what_the_card_showed() {
    let app = with_model("ko");
    call(&app, "sample.load", json!({}));
    let made = json!({ "action": "delete_course", "course": "m1" });
    assert!(edit(&app, made.clone()).unwrap_err().contains("approval"));
    let card = tools::card(&app, "ai_practice_edit", &made, "ko").unwrap();
    assert_eq!((&card["title"], &card["rows"][1]["value"]), (&json!("만든 과정 지우기"), &json!("0")));
    call(&app, "task.send", json!({ "course": "m1", "unit": "task", "kind": "text", "text": "답" }));
    let run = |args: &Value, stamp: &Value| tools::call(&app, "ai_practice_edit", args, Some(stamp), false).map_err(|e| e.1);
    assert!(run(&made, &card["stamp"]).unwrap_err().contains("new card"));
    let card = tools::card(&app, "ai_practice_edit", &made, "ko").unwrap();
    run(&made, &card["stamp"]).unwrap();
    assert!(tools::card(&app, "ai_practice_edit", &json!({ "action": "delete_course", "course": "c02" }), "ko").unwrap_err().1.contains("leave"));
    let sub = unit(&app, "c02", "task")["subs"][0]["id"].clone();
    let change = json!({ "action": "replace_grade", "submission": sub, "pass": false, "score": 20 });
    assert!(tools::card(&app, "ai_practice_edit", &change, "ko").is_err());
    call(&app, "task.grade", json!({ "id": sub, "score": 80, "comment": "", "pass": true }));
    let card = tools::card(&app, "ai_practice_edit", &change, "ko").unwrap();
    assert_eq!((&card["rows"][1]["value"], &card["rows"][2]["value"]), (&json!("80 · 통과"), &json!("20 · 통과 못함")));
    run(&change, &card["stamp"]).unwrap();
    assert_eq!(unit(&app, "c02", "task")["subs"][0]["score"], 20);
    let ids: Vec<Value> = list(&call(&app, "sessions", json!({}))["rows"]).iter().map(|r| r["id"].clone()).collect();
    let some = json!({ "action": "delete_practice", "sessions": ids });
    let card = tools::card(&app, "ai_practice_edit", &some, "ko").unwrap();
    run(&some, &card["stamp"]).unwrap();
    assert_eq!(call(&app, "sessions", json!({}))["total"], 0);
    let clear = json!({ "action": "clear_sample" });
    let card = tools::card(&app, "ai_practice_edit", &clear, "en").unwrap();
    run(&clear, &card["stamp"]).unwrap();
    assert!(run(&clear, &card["stamp"]).unwrap_err().contains("no sample"));
}

#[test]
fn outside_the_app_what_needs_the_model_or_a_card_says_so() {
    let app = App::test("en");
    let server = Server(app.clone());
    assert!(tools::list(true).iter().all(|t| t["ask"].is_null()));
    assert_eq!(tools::list(false)[3]["ask"], json!(["replace_grade", "delete_course", "delete_practice", "clear_sample"]));
    assert!(tools::list(false).iter().all(|t| t["name"].as_str().unwrap().starts_with("ai_practice_")));
    let run = |args: Value| server.call("ai_practice_edit", &args);
    for args in [
        json!({ "action": "make_course", "topic": "x" }),
        json!({ "action": "start_practice", "kind": "role", "topic": "x" }),
        json!({ "action": "ask_helper", "course": "c02", "unit": "read", "text": "x" }),
    ] {
        let out = run(args);
        assert!(out["isError"] == true && out["content"][0]["text"].as_str().unwrap().contains("app's model"), "{out}");
    }
    assert!(run(json!({ "action": "clear_sample" }))["content"][0]["text"].as_str().unwrap().contains("approve"));
    let sent = run(json!({ "action": "submit_task", "course": "c02", "unit": "task", "text": "Sorry" }));
    assert!(sent["isError"].is_null(), "{sent}");
    assert_eq!(unit(&app, "c02", "task")["subs"][0]["error"], true);
    assert!(server.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
    assert_eq!(server.call("ai_practice_nothing", &json!({}))["isError"], true);
}

// ---------- texts ----------
fn leaves(at: &str, v: &Value, out: &mut Vec<String>) {
    match v.as_object() {
        Some(m) => m.iter().for_each(|(k, v)| leaves(&format!("{at}/{k}"), v, out)),
        None => out.push(at.into()),
    }
}

#[test]
fn every_language_has_the_same_texts() {
    let keys = |lang: &str| {
        let text = std::fs::read_to_string(format!("{}/locales/{lang}.json", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let mut out = vec![];
        leaves("", &serde_json::from_str(&text).unwrap(), &mut out);
        out.sort();
        out
    };
    let korean = keys("ko");
    for lang in LANGS {
        assert_eq!(keys(lang), korean, "{lang}");
    }
}

#[test]
fn courses_are_whole_in_every_language() {
    let texts = texts();
    for lang in LANGS {
        let get = |k: String| texts.raw(lang, &k).filter(|t| !t.trim().is_empty() && !t.contains(['{', '}'])).unwrap_or_else(|| panic!("{lang}: {k}"));
        for c in catalog::all() {
            let at = |k: String| get(format!("course.{}.{k}", c.key));
            ["title", "about", "finish"].iter().for_each(|k| drop(at(k.to_string())));
            for u in &c.units {
                let here = |k: &str| at(format!("{}.{k}", u.key));
                here("title");
                let options = |q: &str| {
                    let mut o: Vec<String> = ["a", "b", "c", "d"].iter().map(|k| here(&format!("{q}.{k}"))).collect();
                    o.sort();
                    o.dedup();
                    assert_eq!(o.len(), 4, "{lang} {} {} {q}", c.key, u.key);
                };
                match u.kind.as_str() {
                    "read" => {
                        ["p1", "p2", "p3", "good", "bad", "check.ask", "check.why"].iter().for_each(|k| drop(here(k)));
                        options("check");
                    }
                    "steps" => {
                        drop((here("intro"), here("outro")));
                        (1..=u.steps).for_each(|n| ["do", "why", "prompt"].iter().for_each(|k| drop(here(&format!("s{n}.{k}")))));
                    }
                    "task" => {
                        ["scene", "todo", "prompt1", "prompt2", "prompt3", "g1", "g2", "g3", "g4", "g5", "how", "me", "ai"].iter().for_each(|k| drop(here(k)));
                        assert!(u.first == "me" || !here("opening").is_empty());
                    }
                    _ => {}
                }
                for (i, kind) in u.q.iter().enumerate() {
                    let q = format!("q{}", i + 1);
                    let part = |k: &str| here(&format!("{q}.{k}"));
                    assert!(!part("ask").is_empty() && !part("why").is_empty());
                    match kind.as_str() {
                        "one" | "many" => options(&q),
                        "match" => ["l1", "r1", "l2", "r2", "l3", "r3"].iter().for_each(|k| drop(part(k))),
                        "order" => ["s1", "s2", "s3", "s4"].iter().for_each(|k| drop(part(k))),
                        "blank" => {
                            assert_eq!(part("ask").matches("____").count(), 1, "{lang} {} {q}", c.key);
                            assert!(!part("accept").split('|').next().unwrap().trim().is_empty());
                        }
                        _ => assert!(calc::word_points(&part("words"), &part("model")) >= 2, "{lang} {} {q}", c.key),
                    }
                }
            }
        }
        for kind in ["role", "learn", "drill", "story"] {
            (1..=24).for_each(|n| drop(get(format!("topic.{kind}.t{n:02}"))));
        }
        let app = App::test(lang);
        call(&app, "sample.load", json!({}));
        assert_eq!(course(&app, "c02")["score"], 75, "{lang}");
        assert_eq!((course(&app, "c07")["status"].clone(), course(&app, "c07")["score"].clone()), (json!("failed"), json!(60)), "{lang}");
        assert!(!call(&app, "state", json!({})).to_string().contains("sample_data"), "{lang}");
        for row in list(&call(&app, "sessions", json!({}))["rows"]).iter().filter(|r| r["kind"] == "try" || r["kind"] == "role") {
            let s = session(&app, &row["id"]);
            let mine: String = list(&s["msgs"]).iter().filter(|m| m["who"] == "me").map(|m| m["text"].as_str().unwrap()).collect();
            assert!(!s.to_string().contains("sample_data"), "{lang}");
            assert!(list(&s["result"]["goals"]).iter().all(|g| mine.contains(g["quote"].as_str().unwrap())), "{lang}");
        }
        for c in catalog::all() {
            let questions = app.read(|x| Ok(test::questions(x, &c.key, "test"))).unwrap();
            assert!(questions.iter().all(|q| test::right(q, &q["answer"])), "{lang} {}", c.key);
        }
        let notice = texts.t(lang, "notice.made", &[]);
        assert!(notice.contains("{title}") && !notice.contains(&texts.t(lang, "name", &[])), "{lang}");
    }
}

#[test]
fn finds_a_course_by_the_words_people_use() {
    let finds = |lang: &str, text: &str| {
        let found = tool(&App::test(lang), "ai_practice_courses", json!({ "text": text })).unwrap();
        list(&found["result"]["courses"]).iter().map(|c| c["key"].as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    for (lang, text, key) in [
        ("ko", "엑셀", "c07"), ("ko", "스프레드시트", "c07"), ("ko", "PPT", "c06"), ("ko", "회의록", "c05"), ("ko", "보고서", "c04"), ("ko", "카피", "c09"), ("ko", "고객응대", "c02"), ("ko", "수식 오류", "c07"),
        ("en", "Excel", "c07"), ("en", "slides", "c06"), ("ja", "エクセル", "c07"), ("ja", "パワポ", "c06"), ("zh-Hans", "excel", "c07"), ("zh-Hans", "发票", "c10"),
        ("es", "hoja de cálculo", "c07"), ("fr", "tableur", "c07"), ("pt-BR", "planilha", "c07"),
    ] {
        let found = finds(lang, text);
        assert!(found.iter().any(|k| k == key) && found.len() < 8, "{lang} {text}: {found:?}");
    }
    let mail = finds("ko", "이메일");
    assert!(mail.contains(&"c02".to_string()) && mail.contains(&"c03".to_string()), "{mail:?}");
    assert!(finds("ko", "자전거").is_empty());
}

#[test]
fn a_new_database_needs_no_app() {
    let app = App::test("ko");
    assert_eq!(app.read(|x| Ok(db::rev(x.c)?)).unwrap(), 0);
    assert_eq!(app.call("nothing", &json!({})).unwrap_err().0, crate::rpc::NOT_FOUND);
}

#[test]
fn reads_the_variables_of_either_app() {
    for prefix in ["TTING_TASK_MANAGER_", "TTING_OS_"] {
        let read = |key: &str| (key == format!("{prefix}PLUGIN_DB")).then(|| prefix.into());
        assert_eq!(find_app_env("PLUGIN_DB", read).as_deref(), Some(prefix));
    }
    assert_eq!(find_app_env("PLUGIN_DB", |_| None), None);
}
