use crate::app::{App, METHODS};
use crate::board::HOUR;
use crate::net::{Fail, Http};
use crate::rpc::lock;
use crate::store::{self, Measure};
use crate::{find_app_env, insta, tools};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

const NOW: i64 = 1_798_534_800_000;
const DAY: i64 = 24 * HOUR;
const TOKEN: &str = "made-up-token-for-tests";

/// Answers from a function and keeps what was asked.
type Answer = Box<dyn Fn(&str) -> (u16, Value) + Send + Sync>;
struct Mock(Answer, Asked);

impl Http for Mock {
    fn get(&self, url: &str) -> Result<(u16, Vec<u8>), Fail> {
        lock(&self.1).push(url.into());
        let (status, body) = (self.0)(url);
        if status == 0 { Err(Fail::Network) } else { Ok((status, body.to_string().into_bytes())) }
    }
}

type Asked = Arc<Mutex<Vec<String>>>;

fn with(answer: impl Fn(&str) -> (u16, Value) + Send + Sync + 'static) -> (Arc<App>, Asked) {
    let asked = Arc::new(Mutex::new(vec![]));
    (App::test("ko", NOW, Box::new(Mock(Box::new(answer), asked.clone()))), asked)
}

fn new() -> Arc<App> {
    with(|_| (0, Value::Null)).0
}

fn tour() -> Arc<App> {
    let app = new();
    call(&app, "sample.load", json!({}));
    app
}

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn fails(app: &App, method: &str, args: Value) -> String {
    app.call(method, &args).unwrap_err().1
}

fn state(app: &App) -> Value {
    call(app, "state", json!({}))
}

/// The model gives this answer, and what it was asked is kept.
fn answers(app: &App, answer: Value) -> Arc<Mutex<Vec<Value>>> {
    let asked = Arc::new(Mutex::new(vec![]));
    let kept = asked.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |method, params| {
        assert_eq!(method, "host.model_json");
        lock(&kept).push(params.clone());
        if answer.is_null() { Err("no answer".into()) } else { Ok(json!({ "value": answer })) }
    }));
    asked
}

fn ago(ms: i64) -> String {
    store::write_time(NOW - ms)
}

/// A reel with its numbers as they were `(age, views, shares and saves)`.
fn reel(app: &App, title: &str, posted: i64, trial: bool, numbers: &[(i64, i64, i64)]) -> i64 {
    let id = call(app, "reel.save", json!({ "item": { "title": title, "hook": format!("{title} 훅"), "posted_at": ago(posted), "trial": trial } }))["id"].as_i64().unwrap();
    let c = app.db().unwrap();
    let at = store::reels(&c).unwrap().into_iter().find(|r| r.id == id).unwrap().posted_at;
    for (age, views, score) in numbers {
        store::add_measure(&c, id, &Measure { at: at + age, views: Some(*views), saves: Some(*score), ..Measure::default() }).unwrap();
    }
    id
}

/// How long ago it was posted, whether as a trial reel, and its numbers.
type Posted<'a> = (i64, bool, &'a [(i64, i64, i64)]);

fn version(app: &App, base: i64, text: &str, posted: Option<Posted>) -> i64 {
    let id = call(app, "idea.save", json!({ "reel_id": base, "part": "hook", "text": text }))["id"].as_i64().unwrap();
    if let Some((at, trial, numbers)) = posted {
        let r = reel(app, text, at, trial, numbers);
        call(app, "idea.link", json!({ "id": id, "reel_id": r, "trial": trial }));
    }
    id
}

fn verdict(app: &App) -> Value {
    json!([state(app)["trials"][0]["verdict"], state(app)["trials"][0]["lead"]])
}

fn keys(v: &Value) -> Vec<String> {
    v.as_array().unwrap().iter().map(|x| x["key"].as_str().unwrap().to_string()).collect()
}

// ---------- what the numbers say ----------

#[test]
fn counts_the_tour() {
    let app = tour();
    let s = state(&app);
    let name = |id: &Value| s["reels"].as_array().unwrap().iter().find(|r| r["id"] == *id).unwrap()["title"].clone();
    assert_eq!(s["winners"].as_array().unwrap().iter().map(name).collect::<Vec<_>>(), ["두부 한 모로 저녁 세 가지", "라면 물로 만드는 파스타"]);
    assert_eq!(s["usual"], json!({ "n": 7, "enough": 4, "views": 11_400, "score": 135, "rate": 12.804878048780488 }));
    assert_eq!(s["refs"].as_array().unwrap().iter().map(|r| r["hit"].as_bool().unwrap()).collect::<Vec<_>>(), [true, true, true, false]);
    assert_eq!(s["refs"][0]["times"], 30.0);
    let t = &s["trials"][0];
    assert_eq!((t["verdict"].as_str(), s["trials"].as_array().unwrap().len(), t["rows"].as_array().unwrap().len()), (Some("lead"), 1, 4));
    assert_eq!(t["lead"], t["rows"][1]["idea_id"]);
    assert_eq!(t["rows"].as_array().unwrap().iter().map(|r| r["state"].as_str().unwrap()).collect::<Vec<_>>(), ["ready", "ready", "ready", "todo"]);
    assert_eq!(keys(&s["next"]), ["why", "trial", "idea"]);
    assert_eq!(s["formats"].as_array().unwrap().iter().map(|f| (f["name"].as_str().unwrap(), f["n"].as_i64().unwrap(), f["views"].as_i64().unwrap())).collect::<Vec<_>>(), [("AI 영상", 2, 58_750), ("자막만", 3, 11_400), ("얼굴 보며 말하기", 2, 7_550)]);
}

#[test]
fn removes_the_tour_but_not_what_was_changed() {
    let app = tour();
    assert_eq!(fails(&app, "sample.load", json!({})), "error.not_empty");
    let id = state(&app)["refs"][0]["id"].clone();
    call(&app, "ref.save", json!({ "id": id, "item": { "note": "내 메모" } }));
    call(&app, "sample.clear", json!({}));
    let s = state(&app);
    assert_eq!((s["refs"].as_array().unwrap().len(), s["reels"].as_array().unwrap().len(), s["ideas"].as_array().unwrap().len(), &s["aim"], &s["sample"]), (1, 0, 0, &json!(""), &json!(0)));
    let app = tour();
    call(&app, "aim.set", json!({ "aim": "내 방향" }));
    call(&app, "sample.clear", json!({}));
    assert_eq!(state(&app)["aim"], "내 방향");
    let app = tour();
    call(&app, "formats.set", json!({ "add": "내 형식" }));
    call(&app, "account.set", json!({ "followers": 90 }));
    call(&app, "sample.clear", json!({}));
    let s = state(&app);
    assert_eq!((&s["aim"], s["formats"].as_array().unwrap().len(), &s["account"]["followers"]), (&json!(""), 4, &json!(90)));
    let app = tour();
    call(&app, "sample.clear", json!({}));
    assert_eq!((state(&app)["formats"].clone(), state(&app)["account"]["followers"].clone()), (json!([]), Value::Null));
}

#[test]
fn needs_enough_reels_before_one_can_win() {
    let app = new();
    for n in 0..3 {
        reel(&app, &format!("보통 {n}"), 10 * DAY, false, &[(5 * DAY, 10_000, 100)]);
    }
    assert_eq!(state(&app)["winners"], json!([]));
    let best = reel(&app, "최고", 9 * DAY, false, &[(5 * DAY, 20_000, 400)]);
    assert_eq!(state(&app)["winners"], json!([best]));
    // Seen by many and shared by few.
    let seen = reel(&app, "많이 봄", 9 * DAY, false, &[(5 * DAY, 900_000, 210)]);
    // Only people who do not follow saw this one.
    reel(&app, "파일럿", 9 * DAY, true, &[(5 * DAY, 20_000, 900)]);
    // Up for less than a day.
    reel(&app, "방금", 5 * HOUR, false, &[(4 * HOUR, 20_000, 900)]);
    let s = state(&app);
    assert_eq!(s["winners"], json!([best]), "{seen}");
    assert_eq!(s["usual"]["n"], 5);
}

#[test]
fn compares_versions_at_the_same_age() {
    let app = new();
    let base = reel(&app, "원본", 20 * DAY, false, &[(2 * DAY, 10_000, 200), (19 * DAY, 90_000, 1_800)]);
    version(&app, base, "첫째", None);
    assert_eq!(verdict(&app), json!(["todo", null]));
    let a = version(&app, base, "둘째", Some((3 * DAY, true, &[(12 * HOUR, 900, 9)])));
    assert_eq!(verdict(&app), json!(["waiting", null]));
    let c = app.db().unwrap();
    let add = |id: i64, age: i64, views: i64, score: i64| {
        let r = store::ideas(&c).unwrap().into_iter().find(|i| i.id == id).unwrap().reel_id.unwrap();
        let at = store::reels(&c).unwrap().into_iter().find(|x| x.id == r).unwrap().posted_at;
        store::add_measure(&c, r, &Measure { at: at + age, views: Some(views), saves: Some(score), ..Measure::default() }).unwrap();
    };
    add(a, 2 * DAY, 20_000, 500);
    // Followers saw the original.
    assert_eq!(verdict(&app), json!(["mixed", null]));
    assert_eq!(state(&app)["trials"][0]["rows"][0]["views"], 10_000, "the original as old as the version, not as it is now");
    let b = version(&app, base, "셋째", Some((3 * DAY, true, &[(2 * DAY, 17_000, 400)])));
    assert_eq!(verdict(&app), json!(["close", null]));
    add(b, 2 * DAY + 6 * HOUR, 40_000, 1_200);
    assert_eq!(verdict(&app), json!(["close", null]), "the other one has no numbers of that age yet");
    add(a, 2 * DAY + 6 * HOUR, 21_000, 520);
    assert_eq!(verdict(&app), json!(["lead", b]));
    assert_eq!(state(&app)["trials"][0]["rows"].as_array().unwrap().iter().map(|r| r["left_out"].clone()).collect::<Vec<_>>(), [json!("followers"), Value::Null, Value::Null, Value::Null], "the original has more views, but it is not compared");
    // More views, but fewer of them shared it.
    add(a, 2 * DAY + 9 * HOUR, 22_000, 540);
    add(b, 2 * DAY + 9 * HOUR, 40_000, 300);
    assert_eq!(verdict(&app), json!(["close", null]));
}

#[test]
fn does_not_compare_what_cannot_be() {
    let app = new();
    let base = reel(&app, "원본", 30 * DAY, false, &[(25 * DAY, 90_000, 1_800)]);
    version(&app, base, "하나", Some((3 * DAY, false, &[(2 * DAY, 20_000, 500)])));
    assert_eq!(verdict(&app), json!(["apart", null]));
    let app = new();
    let base = reel(&app, "원본", 5 * DAY, true, &[(2 * DAY, 80, 1)]);
    version(&app, base, "하나", Some((3 * DAY, true, &[(2 * DAY, 150, 9)])));
    assert_eq!(verdict(&app), json!(["few", null]));
    let app = new();
    let base = reel(&app, "원본", 5 * DAY, true, &[(2 * DAY, 9_000, 100)]);
    version(&app, base, "하나", Some((3 * DAY, true, &[(2 * DAY, 3_000, 20)])));
    assert_eq!(verdict(&app), json!(["lead", null]), "the original leads");
}

#[test]
fn tells_what_to_do_next() {
    let app = new();
    assert!(state(&app)["empty"].as_bool().unwrap());
    call(&app, "aim.set", json!({ "aim": "  퇴근하고   10분 저녁 " }));
    let s = state(&app);
    assert_eq!((s["aim"].as_str(), keys(&s["next"])), (Some("퇴근하고 10분 저녁"), vec!["collect".to_string(), "formats".into()]));
    assert_eq!(s["next"][0]["n"], 3);
    call(&app, "ref.save", json!({ "item": { "creator": "밤열시", "views": "120만", "usual": "4만", "hook": "두부 한 모뿐이라면" } }));
    let blank = reel(&app, "숫자 없는 릴스", 2 * DAY, false, &[]);
    let s = state(&app);
    assert_eq!(keys(&s["next"]), ["numbers", "idea", "collect"]);
    assert_eq!((s["next"][0]["id"].as_i64(), s["next"][1]["name"].as_str(), s["next"][2]["n"].as_i64()), (Some(blank), Some("밤열시"), Some(2)));
}

#[test]
fn knows_who_can_use_trial_reels() {
    let app = new();
    let trial = |p: Value, n: Value| {
        call(&app, "account.set", json!({ "professional": p, "followers": n }));
        state(&app)["account"]["trial"].clone()
    };
    assert_eq!([trial(json!(true), json!("199")), trial(json!(true), json!(200)), trial(json!(false), json!("999")), trial(json!(false), json!("1천")), trial(json!(null), json!(5000)), trial(json!(true), json!(""))], [json!(false), json!(true), json!(false), json!(true), json!(null), json!(null)]);
    assert_eq!(call(&app, "account.set", json!({ "followers": "많음" }))["wrong"][0]["key"], "bad.number");
}

// ---------- writing ----------

#[test]
fn tells_which_box_is_wrong() {
    let app = new();
    let wrong = |method: &str, item: Value| {
        let r = call(&app, method, json!({ "item": item }));
        r["wrong"].as_array().unwrap_or_else(|| panic!("{r}")).iter().map(|b| format!("{} {}", b["field"].as_str().unwrap(), b["key"].as_str().unwrap())).collect::<Vec<_>>()
    };
    assert_eq!(wrong("ref.save", json!({ "views": "많이", "usual": "50만~60만", "url": "그냥 글" })), ["url bad.url", "views bad.number", "usual bad.number"]);
    assert_eq!(wrong("ref.save", json!({ "note": "메모만" })), ["hook bad.ref_empty"]);
    assert_eq!(wrong("reel.save", json!({ "posted_at": ago(DAY) })), ["title bad.title"]);
    assert_eq!(wrong("reel.save", json!({ "title": "제목" })), ["posted_at bad.time"]);
    assert_eq!(wrong("reel.save", json!({ "title": "제목", "posted_at": ago(-DAY) })), ["posted_at bad.later"]);
    assert_eq!(wrong("idea.save", json!({ "title": " " })), ["title bad.title"]);
    let base = reel(&app, "원본", DAY, false, &[]);
    assert_eq!(call(&app, "idea.save", json!({ "reel_id": base, "part": "hook", "text": " " }))["wrong"][0]["key"], "bad.version_empty");
    assert_eq!(fails(&app, "idea.save", json!({ "reel_id": base, "part": "views", "text": "x" })), "error.part");
    assert_eq!(state(&app)["refs"], json!([]), "nothing wrong is kept");
}

#[test]
fn takes_an_address_without_its_beginning() {
    assert_eq!(store::link("instagram.com/reel/AbC").as_deref(), Some("https://instagram.com/reel/AbC"));
    for bad in ["javascript:alert(1)", "ftp://a.com", "https://user@evil.com", "a b.com"] {
        assert_eq!(store::link(bad), None, "{bad}");
    }
    for url in ["https://www.instagram.com/reel/AbC_1/?igsh=x", "https://instagram.com/someone/reel/AbC_1", "https://www.instagram.com/p/AbC_1/"] {
        assert_eq!(store::code(url), Some("AbC_1"), "{url}");
    }
    let app = new();
    call(&app, "reel.save", json!({ "item": { "title": "하나", "posted_at": ago(DAY), "url": "https://www.instagram.com/reel/AbC_1/" } }));
    assert_eq!(call(&app, "reel.save", json!({ "item": { "title": "둘", "posted_at": ago(DAY), "url": "instagram.com/p/AbC_1?x=1" } }))["wrong"][0]["key"], "bad.reel_there");
}

#[test]
fn corrects_numbers_and_keeps_earlier_ones() {
    let app = new();
    let id = call(&app, "reel.save", json!({ "item": { "title": "릴스", "posted_at": ago(3 * DAY), "views": "100만", "saves": "" } }))["id"].clone();
    let measures = || store::reels(&app.db().unwrap()).unwrap()[0].measures.clone();
    call(&app, "clock.set", json!({ "now": NOW + 60_000 }));
    call(&app, "reel.save", json!({ "id": id, "item": { "views": "10만" } }));
    assert_eq!(measures().iter().map(|m| m.views).collect::<Vec<_>>(), [Some(100_000)], "a slip of a minute ago is gone");
    call(&app, "reel.save", json!({ "id": id, "item": { "title": "새 제목", "views": "100,000" } }));
    assert_eq!(measures().len(), 1, "nothing new to keep");
    call(&app, "clock.set", json!({ "now": NOW + DAY }));
    call(&app, "reel.save", json!({ "id": id, "item": { "views": 150_000, "saves": 0 } }));
    assert_eq!(measures().iter().map(|m| (m.views, m.saves)).collect::<Vec<_>>(), [(Some(100_000), None), (Some(150_000), Some(0))]);
}

#[test]
fn gives_a_posted_reel_what_its_idea_says() {
    let app = new();
    let base = call(&app, "reel.save", json!({ "item": { "title": "원본", "hook": "첫 훅", "topic": "두부", "format": "자막만", "place": "부엌", "posted_at": ago(9 * DAY) } }))["id"].as_i64().unwrap();
    let v = version(&app, base, "새 훅", None);
    let posted = call(&app, "reel.save", json!({ "item": { "title": "", "url": "https://www.instagram.com/reel/New1/", "posted_at": ago(DAY), "trial": true }, "idea_id": v }))["id"].clone();
    let s = state(&app);
    let r = s["reels"].as_array().unwrap().iter().find(|r| r["id"] == posted).unwrap();
    assert_eq!([&r["hook"], &r["place"], &r["topic"], &r["format"], &r["title"], &r["trial"]], [&json!("새 훅"), &json!("부엌"), &json!("두부"), &json!("자막만"), &json!("원본"), &json!(true)]);
    assert_eq!(fails(&app, "idea.link", json!({ "id": v, "reel_id": base })), "error.linked", "a version is not its own original");
    let w = version(&app, base, "또 다른 훅", None);
    assert_eq!(fails(&app, "idea.link", json!({ "id": w, "reel_id": posted })), "error.linked");
    call(&app, "idea.link", json!({ "id": v, "reel_id": null }));
    call(&app, "idea.link", json!({ "id": w, "reel_id": posted }));
}

#[test]
fn keeps_at_most_five_formats() {
    let app = new();
    edit(&app, tools::EDIT_DIRECTION, json!({ "action": "set_formats", "formats": [" 자막만 ", "자막만", "", "AI", "ai"] })).unwrap();
    assert_eq!(call(&app, "formats.set", json!({ "add": "상황극" }))["formats"], json!(["자막만", "AI", "상황극"]));
    assert_eq!(call(&app, "formats.set", json!({ "remove": "AI" }))["formats"], json!(["자막만", "상황극"]));
    for name in ["3", "4", "5"] {
        call(&app, "formats.set", json!({ "add": name }));
    }
    assert_eq!(fails(&app, "formats.set", json!({ "add": "6" })), "error.formats");
}

// ---------- the model ----------

const NOTE: &str = "https://www.instagram.com/reel/C99abc123/ @night.table 조회수 120만인데 평소엔 4만쯤. 첫 문장 「냉장고에 두부 한 모뿐이라면」 부엌에서 찍음";

#[test]
fn reads_a_note_and_checks_what_the_model_says() {
    let app = new();
    let asked = answers(&app, json!({ "creator": "@night.table", "views": "120만", "usual": "4만", "hook": "냉장고에 두부 한 모뿐이라면", "place": "부엌", "flow": "", "format": "" }));
    let r = call(&app, "ref.read", json!({ "text": NOTE }));
    assert_eq!(r, json!({ "by": "model", "url": "https://www.instagram.com/reel/C99abc123/", "creator": "@night.table", "views": 1_200_000, "usual": 40_000, "hook": "냉장고에 두부 한 모뿐이라면", "place": "부엌", "flow": "", "format": "", "guess": [] }));
    assert_eq!(lock(&asked)[0]["role"], "batch");
    // Nothing it makes up gets through as if it were in the note.
    answers(&app, json!({ "creator": "@someone", "views": "500만", "usual": "", "hook": "세상에서 가장 쉬운 요리", "place": "", "flow": "", "format": "" }));
    let r = call(&app, "ref.read", json!({ "text": NOTE }));
    assert_eq!([&r["creator"], &r["views"], &r["usual"], &r["guess"]], [&json!("@night.table"), &json!(1_200_000), &json!(40_000), &json!(["hook"])]);
}

#[test]
fn reads_a_note_by_rules_when_the_model_does_not_answer() {
    let app = new();
    answers(&app, Value::Null);
    let read = |text: &str| {
        let r = call(&app, "ref.read", json!({ "text": text }));
        (r["by"].as_str().unwrap().to_string(), r["creator"].as_str().unwrap().to_string(), r["views"].as_i64(), r["usual"].as_i64(), r["hook"].as_str().unwrap().to_string())
    };
    let is = |creator: &str, views, usual, hook: &str| ("rules".to_string(), creator.to_string(), views, usual, hook.to_string());
    assert_eq!(read(NOTE), is("@night.table", Some(1_200_000), Some(40_000), "냉장고에 두부 한 모뿐이라면"));
    assert_eq!(read("@a.b 1.2M views, usually 40K. “Only tofu left?”"), is("@a.b", Some(1_200_000), Some(40_000), "Only tofu left?"));
    assert_eq!(read("普段は4万再生なのに120万再生。「豆腐しかないなら」"), is("", Some(1_200_000), Some(40_000), "豆腐しかないなら"));
    assert_eq!(read("1,2 M de vues, d'habitude 40 000. « Il ne reste que du tofu ? »"), is("", Some(1_200_000), Some(40_000), "Il ne reste que du tofu ?"));
    assert_eq!(read("평소 1만인데 이번엔 52만, 저장 3,100"), is("", Some(520_000), Some(10_000), ""));
    assert_eq!(read("평균 조회수 4만, 이 영상은 120만"), is("", Some(1_200_000), Some(40_000), ""));
    assert_eq!(read("usually gets 40K views but this one has 1.2M views"), is("", Some(1_200_000), Some(40_000), ""));
    for text in ["1,2 M de visualizaciones (suele tener 40 mil)", "1,2 mi de visualizações (costuma ter 40 mil)", "播放量 120 万（平时 4 万）", "120万再生（普段は4万）"] {
        assert_eq!(read(text), is("", Some(1_200_000), Some(40_000), ""), "{text}");
    }
    assert_eq!(read("재료 3가지로 10분"), is("", None, None, ""));
    assert_eq!(fails(&app, "ref.read", json!({ "text": " " })), "error.nothing");
    assert_eq!(fails(&app, "ref.read", json!({ "text": "가".repeat(4001) })), "error.too_long");
}

fn idea(title: &str, flow: &[&str]) -> Value {
    json!({ "title": title, "hook": format!("{title} 훅"), "place": "부엌", "flow": flow, "format": "자막만" })
}

#[test]
fn drafts_ideas_that_do_not_copy() {
    let app = new();
    let r = call(&app, "ref.save", json!({ "item": { "creator": "밤열시", "hook": "두부 한 모뿐이라면", "flow": "텅 빈 냉장고를 열어 보인다\n두부가 거인처럼 걸어 나온다" } }))["id"].clone();
    answers(&app, json!({ "ideas": [idea("베낀 것", &["텅 빈 냉장고를 열어 보인다", "맛있게 먹는다"]), idea("내 것", &["찬밥을 저울에 올린다", "누룽지를 만든다"]), idea("또 내 것", &["가위로 자른다"])] }));
    call(&app, "ideas.draft", json!({ "ref_id": r }));
    let s = state(&app);
    let ideas = s["ideas"].as_array().unwrap();
    assert_eq!(ideas.iter().map(|i| (i["title"].as_str().unwrap(), i["suggested"].as_bool().unwrap(), i["credit"].as_str().unwrap())).collect::<Vec<_>>(), [("내 것", true, "밤열시"), ("또 내 것", true, "밤열시")]);
    assert_eq!(s["refs"][0]["ideas"], 0, "a suggestion is no idea yet");
    call(&app, "idea.keep", json!({ "ids": [ideas[0]["id"]] }));
    answers(&app, json!({ "ideas": [idea("새로운 것", &["불을 끈다"])] }));
    call(&app, "ideas.draft", json!({ "ref_id": r }));
    let titles: Vec<String> = state(&app)["ideas"].as_array().unwrap().iter().map(|i| i["title"].as_str().unwrap().to_string()).collect();
    assert_eq!(titles, ["새로운 것", "내 것"], "older suggestions make room, kept ones stay");
    answers(&app, Value::Null);
    assert_eq!(fails(&app, "ideas.draft", json!({ "ref_id": r })), "error.model");
    assert_eq!(state(&app)["busy"], json!([]));
    call(&app, "ref.delete", json!({ "ids": [r] }));
    assert_eq!(state(&app)["ideas"].as_array().unwrap().iter().map(|i| i["credit"].as_str().unwrap()).collect::<Vec<_>>(), ["밤열시", "밤열시"], "whose it was stays");
}

#[test]
fn suggests_other_versions_only() {
    let app = new();
    let base = reel(&app, "원본", DAY, false, &[]);
    version(&app, base, "이미 있는 것", None);
    answers(&app, json!({ "options": ["원본 훅!", "이미 있는 것.", "새로운 것", "새로운 것", ""] }));
    assert_eq!(call(&app, "version.suggest", json!({ "reel_id": base, "part": "hook" })), json!({ "options": ["새로운 것"] }));
}

#[test]
fn guesses_why_without_numbers() {
    let app = tour();
    let s = state(&app);
    let (tofu, noodle) = (s["winners"][0].clone(), s["winners"][1].clone());
    let bare = reel(&app, "훅 없는 것", 9 * DAY, false, &[(5 * DAY, 20_000, 900)]);
    call(&app, "reel.save", json!({ "id": bare, "item": { "hook": "" } }));
    answers(&app, json!({ "hook": "\"\"", "topic": "주제", "format": "-", "why": "그런 것 같아요." }));
    call(&app, "reel.why", json!({ "id": bare }));
    let r = state(&app)["reels"].as_array().unwrap().iter().find(|r| r["id"] == bare).unwrap().clone();
    assert_eq!([&r["hook"], &r["topic"], &r["format"]], ["", "주제", ""], "signs alone are nothing");
    answers(&app, json!({ "hook": "다른 훅", "topic": "다른 주제", "format": "다른 형식", "why": "10분이면 된다는 말이 통한 것 같아요. 저장이 3배 늘었어요." }));
    for id in [&tofu, &noodle] {
        call(&app, "reel.why", json!({ "id": id }));
    }
    let s = state(&app);
    let find = |id: &Value| s["reels"].as_array().unwrap().iter().find(|r| r["id"] == *id).unwrap().clone();
    assert_eq!((find(&noodle)["why"].as_str(), find(&noodle)["why_by"].as_str(), find(&noodle)["hook"].as_str()), (Some("10분이면 된다는 말이 통한 것 같아요."), Some("model"), Some("라면 끓이던 물, 버리지 마세요")));
    assert_eq!(find(&tofu)["why_by"], "person", "what the person wrote stays");
}

// ---------- Instagram ----------

fn said(code: i64) -> (u16, Value) {
    (400, json!({ "error": { "message": "no", "code": code } }))
}

/// Two videos and a picture. The first is a week old, the second nine hours.
fn instagram(url: &str) -> (u16, Value) {
    let at = |ms: i64| chrono::DateTime::from_timestamp_millis(NOW - ms).unwrap().format("%Y-%m-%dT%H:%M:%S+0000").to_string();
    if url.contains("/me?") {
        return (200, json!({ "user_id": "17841400000000000", "username": "my.table", "account_type": "Media_Creator", "followers_count": 3480 }));
    }
    if url.contains("/17841400000000000/media?") {
        return (200, json!({ "data": [
            { "id": "902", "media_type": "VIDEO", "permalink": "https://www.instagram.com/reel/New2/", "timestamp": at(9 * HOUR), "like_count": 5, "comments_count": 1 },
            { "id": "903", "media_type": "IMAGE", "permalink": "https://www.instagram.com/p/Pic/", "timestamp": at(DAY) },
            { "id": "901", "media_type": "VIDEO", "permalink": "https://www.instagram.com/reel/Old1/", "timestamp": at(7 * DAY), "caption": "\n두부 한 모로 저녁\n#두부", "like_count": 50, "comments_count": 4 },
            { "id": "900", "media_type": "VIDEO", "permalink": "https://www.instagram.com/reel/Older/", "timestamp": at(200 * DAY) },
        ], "paging": { "cursors": { "after": "QVFI" }, "next": "https://graph.instagram.com/next" } }));
    }
    if url.contains("/901/insights?") {
        let one = |name: &str, n: i64| json!({ "name": name, "values": [{ "value": n }] });
        return (200, json!({ "data": [one("views", 8_000), one("reach", 6_000), one("shares", 40), one("saved", 90)] }));
    }
    if url.contains("/902/insights?") {
        return (200, json!({ "data": [] }));
    }
    said(100)
}

type Kept = Arc<Mutex<Option<String>>>;

/// The app's safe for keys.
fn safe(app: &App) -> Kept {
    let kept = Arc::new(Mutex::new(None));
    let safe = kept.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |method, p| {
        assert_eq!(p["key"], "instagram.token");
        Ok(match method {
            "host.set_secret" => {
                *lock(&safe) = p["value"].as_str().map(String::from);
                json!({ "set": true })
            }
            "host.secret" => json!({ "value": *lock(&safe) }),
            _ => panic!("{method}"),
        })
    }));
    kept
}

/// Connected, without the reading that begins by itself.
fn connected(answer: impl Fn(&str) -> (u16, Value) + Send + Sync + 'static) -> (Arc<App>, Asked, Kept) {
    let (app, asked) = with(answer);
    let kept = safe(&app);
    app.syncing.store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(insta::connect(&app, &format!(" {TOKEN}\n")).unwrap()["name"], "my.table");
    std::thread::sleep(std::time::Duration::from_millis(60));
    app.syncing.store(false, std::sync::atomic::Ordering::Relaxed);
    (app, asked, kept)
}

#[test]
fn reads_own_reels_from_instagram() {
    let (app, asked, kept) = connected(instagram);
    assert_eq!(lock(&kept).as_deref(), Some(TOKEN));
    // One of them was written down by hand before.
    let hand = call(&app, "reel.save", json!({ "item": { "title": "내가 쓴 제목", "hook": "내 훅", "posted_at": ago(6 * DAY), "url": "instagram.com/reel/Old1", "views": 10, "follows": 7 } }))["id"].clone();
    assert_eq!(call(&app, "insta.sync", json!({})), json!({ "reels": 2 }));
    let s = state(&app);
    assert_eq!(s["reels"].as_array().unwrap().len(), 2);
    let old = &s["reels"][1];
    assert_eq!([&old["id"], &old["title"], &old["hook"], &old["views"], &old["shares"], &old["saves"], &old["likes"], &old["follows"]], [&hand, &json!("내가 쓴 제목"), &json!("내 훅"), &json!(8_000), &json!(40), &json!(90), &json!(50), &json!(7)]);
    assert_eq!(old["posted"], ago(7 * DAY), "Instagram knows better when");
    assert_eq!((&s["reels"][0]["views"], &s["reels"][0]["hours_left"]), (&Value::Null, &json!(15)));
    assert_eq!((&s["account"]["followers"], &s["account"]["trial"], &s["insta"]["error"], &s["insta"]["synced_at"]), (&json!(3480), &json!(true), &Value::Null, &json!(NOW)));
    let row = |v: Value| call(&app, "reel.save", json!({ "id": hand, "item": v }));
    assert_eq!(row(json!({ "views": 9 }))["wrong"][0]["key"], "bad.from_insta");
    assert_eq!(row(json!({ "follows": "1천" }))["id"], hand);
    assert_eq!(fails(&app, "account.set", json!({ "followers": 1 })), "error.from_insta");
    // The token is in no file of the plugin.
    let file = std::fs::read(app.env().db).unwrap();
    assert!(!file.windows(TOKEN.len()).any(|w| w == TOKEN.as_bytes()));
    assert!(lock(&asked).iter().all(|u| u.starts_with("https://graph.instagram.com/")));
    assert_eq!(lock(&asked).iter().filter(|u| u.contains("/media?")).count(), 1, "stops at reels older than 90 days");
}

#[test]
fn does_not_bring_back_a_reel_that_was_removed() {
    let (app, ..) = connected(instagram);
    call(&app, "insta.sync", json!({}));
    let id = state(&app)["reels"][1]["id"].clone();
    call(&app, "reel.delete", json!({ "ids": [id] }));
    assert_eq!(call(&app, "insta.sync", json!({})), json!({ "reels": 1 }));
    assert_eq!(state(&app)["reels"].as_array().unwrap().len(), 1);
}

#[test]
fn reads_without_captions_when_they_are_refused() {
    let (app, asked, _) = connected(|url| if url.contains("caption") { said(100) } else { instagram(url) });
    assert_eq!(call(&app, "insta.sync", json!({})), json!({ "reels": 2 }));
    assert_eq!(lock(&asked).iter().filter(|u| u.contains("/media?")).count(), 2);
}

#[test]
fn says_when_the_connection_ended() {
    let ended = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let now = ended.clone();
    let (app, _, kept) = connected(move |url| if now.load(std::sync::atomic::Ordering::Relaxed) { said(190) } else { instagram(url) });
    call(&app, "insta.sync", json!({}));
    assert!(!insta::due(&app));
    call(&app, "clock.set", json!({ "now": NOW + 3 * HOUR }));
    assert!(insta::due(&app));
    ended.store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(fails(&app, "insta.sync", json!({})), "error.token");
    let s = state(&app);
    assert_eq!((s["insta"]["error"].as_str(), keys(&s["next"])[0].as_str(), s["reels"].as_array().unwrap().len()), (Some("error.token"), "reconnect", 2));
    call(&app, "clock.set", json!({ "now": NOW + 30 * HOUR }));
    assert!(!insta::due(&app), "it is not asked again until there is a new token");
    call(&app, "insta.disconnect", json!({}));
    assert_eq!((state(&app)["insta"].clone(), lock(&kept).clone()), (Value::Null, None));
    assert_eq!(fails(&app, "insta.sync", json!({})), "error.not_connected");
}

#[test]
fn makes_the_token_last_longer() {
    let (app, asked, kept) = connected(|url| if url.contains("/refresh_access_token?") { (200, json!({ "access_token": "made-up-token-renewed", "expires_in": 5_184_000 })) } else { instagram(url) });
    let renewals = || lock(&asked).iter().filter(|u| u.contains("refresh")).count();
    for (hours, n) in [(20, 0), (26, 1), (26 + 24 * 9, 1), (26 + 24 * 10, 2)] {
        call(&app, "clock.set", json!({ "now": NOW + hours * HOUR }));
        call(&app, "insta.sync", json!({}));
        assert_eq!(renewals(), n, "after {hours} hours");
    }
    assert_eq!(lock(&kept).as_deref(), Some("made-up-token-renewed"));
}

#[test]
fn stays_disconnected_when_a_reading_was_going_on() {
    for step in ["/media?", "/refresh_access_token?"] {
        let ends: Arc<Mutex<Option<Arc<App>>>> = Arc::default();
        let now = ends.clone();
        let (app, _, kept) = connected(move |url| {
            if url.contains(step) && let Some(app) = lock(&now).take() {
                insta::disconnect(&app).unwrap();
            }
            if url.contains("/refresh_access_token?") { (200, json!({ "access_token": "made-up-token-renewed", "expires_in": 5_184_000 })) } else { instagram(url) }
        });
        call(&app, "clock.set", json!({ "now": NOW + 26 * HOUR }));
        *lock(&ends) = Some(app.clone());
        assert_eq!(fails(&app, "insta.sync", json!({})), "error.not_connected", "{step}");
        let s = state(&app);
        assert_eq!((&s["insta"], &s["reels"], lock(&kept).clone()), (&Value::Null, &json!([]), None), "{step}");
    }
}

#[test]
fn refuses_what_is_no_token() {
    let (app, asked) = with(|_| said(190));
    safe(&app);
    for (text, key) in [("", "error.token_shape"), ("https://developers.facebook.com/apps", "error.token_shape"), ("abc&fields=x&access_token=0123456789", "error.token_shape"), (TOKEN, "error.token_new")] {
        assert_eq!(insta::connect(&app, text).unwrap_err().1, key, "{text}");
    }
    assert_eq!(lock(&asked).len(), 1);
    assert_eq!(state(&app)["insta"], Value::Null);
    let (app, _) = with(|_| (0, Value::Null));
    safe(&app);
    assert_eq!(insta::connect(&app, TOKEN).unwrap_err().1, "error.network");
}

// ---------- tools ----------

fn edit(app: &App, tool: &str, args: Value) -> Result<Value, String> {
    tools::call(app, tool, &args, None, false).map(|v| v["result"].clone()).map_err(|e| e.1)
}

fn read(app: &App, name: &str, args: Value) -> Value {
    tools::call(app, name, &args, None, false).unwrap()["result"].clone()
}

#[test]
fn lets_an_assistant_keep_the_loop() {
    let app = new();
    edit(&app, tools::EDIT_DIRECTION, json!({ "action": "set_aim", "aim": "10분 저녁" })).unwrap();
    edit(&app, tools::EDIT_DIRECTION, json!({ "action": "set_formats", "formats": ["자막만", "AI 영상"] })).unwrap();
    edit(&app, tools::EDIT_DIRECTION, json!({ "action": "set_account", "professional": true })).unwrap();
    assert_eq!(edit(&app, tools::EDIT_DIRECTION, json!({ "action": "set_account", "followers": 250 })).unwrap()["trial"], true);
    let r = edit(&app, tools::EDIT_REFERENCE, json!({ "action": "add", "reference": { "creator": "밤열시", "views": 1_200_000, "usual": 40_000, "hook": "두부 한 모뿐이라면" } })).unwrap();
    assert_eq!((r["times"].as_f64(), r["hit"].as_bool()), (Some(30.0), Some(true)));
    edit(&app, tools::EDIT_REFERENCE, json!({ "action": "update", "id": r["id"], "reference": { "place": "부엌" } })).unwrap();
    edit(&app, tools::EDIT_IDEA, json!({ "action": "add", "ideas": [{ "title": "찬밥 저녁" }, { "title": "가위 저녁" }], "reference_id": r["id"] })).unwrap();
    let ideas = read(&app, "marketing_ideas", json!({ "state": "to_film" }));
    assert_eq!(ideas["rows"].as_array().unwrap().iter().map(|i| i["credit"].as_str().unwrap()).collect::<Vec<_>>(), ["밤열시", "밤열시"]);
    let id = ideas["rows"][0]["id"].clone();
    edit(&app, tools::EDIT_IDEA, json!({ "action": "update", "id": id, "idea": { "hook": "칼은 안 꺼냅니다" } })).unwrap();
    let reel = edit(&app, tools::EDIT_REEL, json!({ "action": "add", "reel": { "posted_at": ago(3 * DAY), "views": 9_000, "shares": 20, "saves": 60, "title": "가위 저녁" }, "idea_id": id })).unwrap();
    assert_eq!((reel["score"].as_i64(), reel["rate"].as_f64(), reel["hook"].as_str()), (Some(80), Some(8.9), Some("칼은 안 꺼냅니다")));
    let v = edit(&app, tools::EDIT_IDEA, json!({ "action": "add_version", "reel_id": reel["id"], "part": "hook", "text": "칼 없는 저녁" })).unwrap();
    let other = edit(&app, tools::EDIT_REEL, json!({ "action": "add", "reel": { "posted_at": ago(2 * DAY), "title": "새 판" } })).unwrap();
    assert_eq!(edit(&app, tools::EDIT_IDEA, json!({ "action": "link", "id": v["id"], "reel_id": other["id"], "trial": true })).unwrap()["reel_id"], other["id"]);
    edit(&app, tools::EDIT_IDEA, json!({ "action": "link", "id": v["id"], "reel_id": null })).unwrap();
    let o = read(&app, "marketing_overview", json!({}));
    assert_eq!((o["aim"].as_str(), o["trials"][0]["verdict"].as_str(), o["instagram"]["connected"].as_bool()), (Some("10분 저녁"), Some("todo"), Some(false)));
    assert_eq!(read(&app, "marketing_reels", json!({ "text": "새 판" }))["rows"].as_array().unwrap().len(), 1);
    assert_eq!(read(&app, "marketing_references", json!({ "hits_only": true }))["rows"].as_array().unwrap().len(), 1);
}

#[test]
fn tells_an_assistant_what_is_wrong() {
    let app = new();
    let wrong = |tool: &str, args: Value| edit(&app, tool, args).unwrap_err();
    use tools::{EDIT_DIRECTION as DIRECTION, EDIT_IDEA as IDEA, EDIT_REEL as REEL, EDIT_REFERENCE as REFERENCE, INSTAGRAM};
    assert!(wrong(REEL, json!({ "action": "post" })).starts_with("`action` must be one of: add, update, delete"));
    assert_eq!(wrong("marketing_edit", json!({ "action": "set_aim", "aim": "x" })), "unknown tool: marketing_edit");
    assert_eq!(wrong(DIRECTION, json!({ "action": "set_aim", "aim": " " })), "`set_aim` needs `aim`");
    assert!(wrong(DIRECTION, json!({ "action": "set_aim", "aim": "x", "ids": [1] })).contains("does not take `ids`"));
    assert!(wrong(DIRECTION, json!({ "action": "set_aim", "aim": 10 })).contains("`aim` must be text, not 10"));
    assert!(wrong(DIRECTION, json!({ "action": "set_account", "professional": "yes" })).contains("true or false"));
    assert!(wrong(REEL, json!({ "action": "add", "reel": { "plays": 3 } })).contains("`reel` does not take `plays`"));
    assert!(wrong(REEL, json!({ "action": "add", "reel": { "title": "제목" } })).contains("Ask the user"));
    assert!(wrong(REEL, json!({ "action": "add", "reel": { "title": "제목", "views": "" } })).contains("`views` must be a whole number"));
    assert!(wrong(REFERENCE, json!({ "action": "add", "reference": "@someone" })).contains("must be an object"));
    assert!(wrong(IDEA, json!({ "action": "add_version", "reel_id": 1, "part": "music", "text": "x" })).contains("must be one of hook, place, flow, format"));
    assert_eq!(wrong(IDEA, json!({ "action": "update", "id": 9, "idea": { "title": "x" } })), "No such idea. Take ids from the list tools. Nothing was changed.");
    assert!(wrong(IDEA, json!({ "action": "add", "ideas": [{ "title": "하나" }, { "title": " " }] })).starts_with("Idea 2: "));
    assert_eq!(state(&app)["ideas"], json!([]), "all of them or none");
    assert_eq!(wrong(INSTAGRAM, json!({ "action": "sync" })), "Instagram is not connected.");
    assert_eq!(wrong(INSTAGRAM, json!({ "action": "disconnect" })), "Instagram is not connected.");
    for (tool, args) in [("marketing_reels", json!({ "month": 3 })), ("marketing_references", json!({ "hits_only": "yes" })), ("marketing_ideas", json!({ "state": "done" })), ("marketing_overview", json!({ "text": "x" }))] {
        assert!(tools::call(&app, tool, &args, None, false).is_err(), "{tool}");
    }
    tools::call(&app, "marketing_reels", &json!({ "won_only": null, "text": null }), None, false).unwrap();
}

/// Some assistants send null for every argument they do not mean.
#[test]
fn leaves_what_is_null() {
    let app = new();
    edit(&app, tools::EDIT_DIRECTION, json!({ "action": "set_account", "professional": true, "followers": 250, "aim": null })).unwrap();
    edit(&app, tools::EDIT_DIRECTION, json!({ "action": "set_account", "professional": false, "followers": null })).unwrap();
    assert_eq!(state(&app)["account"]["followers"], 250);
    edit(&app, tools::EDIT_DIRECTION, json!({ "action": "set_account", "unknown": ["followers"] })).unwrap();
    assert_eq!([&state(&app)["account"]["followers"], &state(&app)["account"]["professional"]], [&Value::Null, &json!(false)]);
    let r = edit(&app, tools::EDIT_REFERENCE, json!({ "action": "add", "id": null, "reference": { "creator": "밤열시", "views": 900, "usual": 100, "note": "메모" } })).unwrap();
    let r = edit(&app, tools::EDIT_REFERENCE, json!({ "action": "update", "id": r["id"], "ids": null, "reference": { "creator": null, "views": null, "note": null, "hook": "훅", "unknown": ["usual"] } })).unwrap();
    assert_eq!([&r["creator"], &r["views"], &r["note"], &r["hook"], &r["usual"]], [&json!("밤열시"), &json!(900), &json!("메모"), &json!("훅"), &Value::Null]);
    let reel = edit(&app, tools::EDIT_REEL, json!({ "action": "add", "reel": { "title": "릴스", "posted_at": ago(3 * DAY), "views": 900, "saves": 9, "why": "까닭", "trial": true } })).unwrap();
    let reel = edit(&app, tools::EDIT_REEL, json!({ "action": "update", "id": reel["id"], "idea_id": null, "reel": { "title": "새 제목", "posted_at": null, "views": null, "why": null, "trial": null, "unknown": ["saves"] } })).unwrap();
    assert_eq!([&reel["title"], &reel["views"], &reel["saves"], &reel["why"], &reel["trial"]], [&json!("새 제목"), &json!(900), &Value::Null, &json!("까닭"), &json!(true)]);
    let idea = edit(&app, tools::EDIT_IDEA, json!({ "action": "add", "ideas": [{ "title": "하나", "hook": null }], "reel_id": null, "reference_id": null })).unwrap()["ids"][0].clone();
    edit(&app, tools::EDIT_IDEA, json!({ "action": "link", "id": idea, "reel_id": reel["id"], "trial": null })).unwrap();
    assert!(edit(&app, tools::EDIT_IDEA, json!({ "action": "link", "id": idea })).unwrap_err().contains("needs `reel_id`"));
    assert_eq!(edit(&app, tools::EDIT_IDEA, json!({ "action": "link", "id": idea, "reel_id": null })).unwrap()["reel_id"], Value::Null, "here null takes the link back");
    assert_eq!(edit(&app, tools::EDIT_REFERENCE, json!({ "action": "update", "id": r["id"], "reference": { "views": null } })).unwrap_err(), "`update` needs `reference`");
}

#[test]
fn keeps_the_link_when_the_reel_is_no_number() {
    let app = new();
    let id = edit(&app, tools::EDIT_IDEA, json!({ "action": "add", "ideas": [{ "title": "하나" }] })).unwrap()["ids"][0].clone();
    let reel = edit(&app, tools::EDIT_REEL, json!({ "action": "add", "reel": { "title": "릴스", "posted_at": ago(3 * DAY) } })).unwrap()["id"].clone();
    let link = |to: Value| edit(&app, tools::EDIT_IDEA, json!({ "action": "link", "id": id, "reel_id": to }));
    link(reel.clone()).unwrap();
    for no in [json!("그 릴스"), json!(true), json!([reel]), json!(1.5)] {
        assert!(link(no.clone()).unwrap_err().contains("`reel_id` must be a whole number or null"), "{no}");
        assert_eq!(state(&app)["ideas"][0]["reel_id"], reel, "{no}");
    }
    assert_eq!(link(json!(reel.to_string())).unwrap()["reel_id"], reel);
}

#[test]
fn clears_the_tour_after_its_reel_was_changed() {
    let app = tour();
    let tofu = state(&app)["winners"][0].clone();
    call(&app, "reel.save", json!({ "id": tofu, "item": { "title": "내 두부" } }));
    let card = approve(&app, tools::SAMPLES, &json!({ "action": "clear" }));
    assert_eq!(card["rows"].as_array().unwrap().len(), 1, "no version of the user goes with it: {card}");
    assert_eq!(state(&app)["reels"].as_array().unwrap().len(), 1);
}

#[test]
fn counts_all_when_a_list_is_cut() {
    let app = new();
    let ideas: Vec<Value> = (0..10).map(|n| json!({ "title": format!("아이디어 {n}") })).collect();
    for _ in 0..11 {
        edit(&app, tools::EDIT_IDEA, json!({ "action": "add", "ideas": ideas })).unwrap();
    }
    let v = tools::call(&app, "marketing_ideas", &json!({}), None, false).unwrap();
    assert!(v["summary"].as_str().unwrap().starts_with("110 found. The first 100"), "{}", v["summary"]);
    assert_eq!((v["result"]["rows"].as_array().unwrap().len(), &v["result"]["total"], &v["result"]["more"]), (100, &json!(110), &json!(10)));
}

fn approve(app: &App, tool: &str, args: &Value) -> Value {
    let card = tools::card(app, tool, args, "ko").unwrap();
    tools::call(app, tool, args, Some(&card["stamp"]), false).unwrap();
    card
}

#[test]
fn removes_only_what_the_card_showed() {
    let app = tour();
    let ids: Vec<Value> = state(&app)["refs"].as_array().unwrap().iter().take(2).map(|r| r["id"].clone()).collect();
    let args = json!({ "action": "delete", "ids": ids });
    assert!(edit(&app, tools::EDIT_REFERENCE, args.clone()).unwrap_err().contains("approval"));
    let card = tools::card(&app, tools::EDIT_REFERENCE, &args, "ko").unwrap();
    assert_eq!((card["title"].as_str(), card["rows"].as_array().unwrap().len(), card["rows"][1]["value"].as_str()), (Some("모은 영상 지우기"), 3, Some("밤열시식탁")));
    call(&app, "ref.save", json!({ "id": ids[0], "item": { "creator": "다른 이름" } }));
    assert!(tools::call(&app, tools::EDIT_REFERENCE, &args, Some(&card["stamp"]), false).unwrap_err().1.contains("changed after"));
    approve(&app, tools::EDIT_REFERENCE, &args);
    assert_eq!(state(&app)["refs"].as_array().unwrap().len(), 2);
    for (tool, list, title) in [(tools::EDIT_IDEA, "ideas", "아이디어 지우기"), (tools::EDIT_REEL, "reels", "내 릴스를 목록에서 지우기")] {
        assert_eq!(approve(&app, tool, &json!({ "action": "delete", "ids": [state(&app)[list][0]["id"]] }))["title"], title);
    }
    // What was made from a reel goes with it, so the card counts it.
    let tofu = state(&app)["winners"][0].clone();
    let before = state(&app)["ideas"].as_array().unwrap().iter().filter(|i| i["from_id"] == tofu).count();
    let args = json!({ "action": "delete", "ids": [tofu] });
    let card = tools::card(&app, tools::EDIT_REEL, &args, "ko").unwrap();
    assert_eq!(card["rows"][2], json!({ "label": "함께 지울 아이디어와 버전", "value": before.to_string() }));
    let mine = version(&app, tofu.as_i64().unwrap(), "내가 더한 것", None);
    edit(&app, tools::EDIT_IDEA, json!({ "action": "add", "ideas": [{ "title": "다시 찍을 것" }], "reel_id": tofu })).unwrap();
    assert!(tools::call(&app, tools::EDIT_REEL, &args, Some(&card["stamp"]), false).unwrap_err().1.contains("changed after"));
    let card = approve(&app, tools::SAMPLES, &json!({ "action": "clear" }));
    assert_eq!((card["title"].as_str(), &card["rows"][1]["value"]), (Some("예시 지우기"), &json!("2")), "{mine}");
    assert_eq!((&state(&app)["sample"], &state(&app)["ideas"]), (&json!(0), &json!([])));
}

#[test]
fn ends_the_connection_only_on_a_card() {
    let (app, asked, kept) = connected(instagram);
    let args = json!({ "action": "disconnect" });
    assert!(edit(&app, tools::INSTAGRAM, args.clone()).unwrap_err().contains("approval"));
    assert!(lock(&kept).is_some());
    let before = lock(&asked).len();
    let card = approve(&app, tools::INSTAGRAM, &args);
    assert_eq!((card["title"].as_str(), card["rows"][0]["value"].as_str()), (Some("인스타그램 연결을 끊을까요?"), Some("@my.table")));
    assert_eq!((state(&app)["insta"].clone(), lock(&kept).clone(), lock(&asked).len()), (Value::Null, None, before));
}

#[test]
fn offers_nothing_that_needs_the_app_outside_it() {
    let app = new();
    let all = tools::list(true);
    let acts = |name: &str| all.iter().find(|t| t["name"] == name).map(|t| t["inputSchema"]["properties"]["action"]["enum"].clone());
    assert_eq!(acts(tools::EDIT_DIRECTION), Some(json!(["set_aim", "set_formats", "set_account"])));
    assert_eq!(acts(tools::EDIT_REFERENCE), Some(json!(["add", "update"])));
    assert_eq!(acts(tools::EDIT_IDEA), Some(json!(["add", "add_version", "update", "keep", "link"])));
    assert_eq!(acts(tools::EDIT_REEL), Some(json!(["add", "update"])));
    assert_eq!(acts(tools::SAMPLES), Some(json!(["load"])));
    assert_eq!(acts(tools::INSTAGRAM), None);
    assert!(all.iter().all(|t| t["ask"].is_null() && t["covers"].is_null()));
    for (tool, action) in [(tools::INSTAGRAM, "sync"), (tools::INSTAGRAM, "disconnect"), (tools::SAMPLES, "clear")] {
        assert!(tools::call(&app, tool, &json!({ "action": action }), None, true).unwrap_err().1.contains("inside the app"));
    }
    let server = crate::mcp::Server(app);
    let r = server.handle(&json!({ "id": 1, "method": "tools/call", "params": { "name": tools::EDIT_DIRECTION, "arguments": { "action": "set_aim", "aim": "밖에서" } } })).unwrap();
    assert!(r["result"]["isError"].is_null(), "{r}");
    assert_eq!(state(&server.0)["aim"], "밖에서");
}

/// What the screen can do, an assistant can do too, or the answer to `activate` says why not.
#[test]
fn covers_the_screen_with_tools() {
    let (all, left_out, asks) = (tools::list(false), tools::left_out(), tools::asking());
    let covered: Vec<&str> = all.iter().flat_map(|t| t["covers"].as_array().unwrap()).map(|m| m.as_str().unwrap()).collect();
    for m in METHODS {
        assert!(covered.contains(&m) != left_out[m].is_string(), "{m}");
        let known = App::test("en", NOW, Box::new(crate::net::Real)).call(m, &json!({}));
        assert!(m == "insta.connect" || known.map_or_else(|e| e.0 != crate::rpc::NOT_FOUND, |_| true), "{m} is not answered");
    }
    assert!(covered.iter().chain(&asks).all(|m| METHODS.contains(m)));
    assert_eq!(asks, ["ref.delete", "idea.delete", "reel.delete", "insta.disconnect", "sample.clear", "insta.connect"]);
    // Every table, and only tools there are.
    let names: Vec<&Value> = all.iter().map(|t| &t["name"]).collect();
    let data = tools::data();
    let c = new().db().unwrap();
    let tables = crate::db::all(&c, "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'", [], |r| r.get::<_, String>(0)).unwrap();
    assert_eq!(tables.len(), data.as_object().unwrap().len());
    for t in tables {
        for tool in ["reads", "changes"].iter().flat_map(|k| data[&t][k].as_array().unwrap()) {
            assert!(names.contains(&tool), "{t} {tool}");
        }
    }
}

// ---------- languages ----------

#[test]
fn speaks_every_language() {
    let texts = new().env().texts;
    let mut keys: Vec<String> = vec!["card.count".into(), "card.name".into(), "notice.trial".into(), "notice.reconnect".into()];
    for src in [include_str!("app.rs"), include_str!("ai.rs"), include_str!("insta.rs"), include_str!("net.rs"), include_str!("store.rs"), include_str!("tools.rs"), include_str!("rpc.rs"), include_str!("sample.rs")] {
        for part in src.split('"').filter(|p| ["error.", "bad.", "card."].iter().any(|k| p.starts_with(k)) && p.len() > 6 && !p.contains([' ', '`', '{'])) {
            keys.push(part.into());
        }
    }
    for lang in crate::LANGS {
        for k in &keys {
            assert_ne!(&texts.t(lang, k, &[]), k, "{lang} {k}");
            if lang != "en" {
                assert_ne!(texts.t(lang, k, &[]), texts.t("en", k, &[]), "{lang} {k} is not translated");
            }
        }
        let app = App::test(lang, NOW, Box::new(crate::net::Real));
        call(&app, "sample.load", json!({}));
        let s = state(&app).to_string();
        assert!(!s.contains("sample."), "{lang}: {s}");
        assert_eq!(state(&app)["winners"].as_array().unwrap().len(), 2, "{lang}");
        assert_eq!(state(&app)["trials"][0]["verdict"], "lead", "{lang}");
    }
}

#[test]
fn reads_the_variables_of_either_app() {
    let env = |k: &str| match k {
        "TTING_OS_LANG" => Some("ja".to_string()),
        "TTING_TASK_MANAGER_LANG" => Some(String::new()),
        _ => None,
    };
    assert_eq!(find_app_env("LANG", env).as_deref(), Some("ja"));
}
