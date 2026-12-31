use crate::app::App;
use crate::dates::{self, Day, Mode};
use crate::mcp::Server;
use crate::rpc::lock;
use crate::{LANGS, body, day, find, find_app_env, organize, tools};
use serde_json::{Value, json};
use std::sync::Arc;

const TODAY: &str = "2026-12-29";

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn fails(app: &App, method: &str, args: Value) -> String {
    app.call(method, &args).expect_err(method).1
}

fn state(app: &App) -> Value {
    call(app, "state", json!({}))
}

fn answers(app: &App, answer: Value) {
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| Ok(json!({ "value": answer }))));
}

fn sample() -> Arc<App> {
    let app = App::test("ko", TODAY);
    assert_eq!(call(&app, "sample.load", json!({})), json!({ "added": true }));
    app
}

/// One field of every row.
fn all(rows: &Value, k: &str) -> Vec<Value> {
    rows.as_array().unwrap_or_else(|| panic!("no list: {rows}")).iter().map(|r| r[k].clone()).collect()
}

fn id_of(rows: &Value, k: &str, is: &str) -> i64 {
    rows.as_array().unwrap().iter().find(|r| r[k] == is).unwrap_or_else(|| panic!("no {is}"))["id"].as_i64().unwrap()
}

fn note_id(app: &App, title: &str) -> i64 {
    id_of(&state(app)["notes"]["rows"], "title", title)
}

fn task_id(app: &App, text: &str) -> i64 {
    id_of(&state(app)["tasks"]["rows"], "text", text)
}

// ---------- days ----------

fn on(s: &str) -> Day {
    Day::On(day::read(s).unwrap())
}

fn read_day(words: &str, mode: Mode, lang: &str) -> Day {
    dates::read(words, day::read(TODAY).unwrap(), mode, lang)
}

#[test]
fn reads_the_days_of_the_spec() {
    for (words, is) in [
        ("오늘", "2026-12-29"), ("내일", "2026-12-30"), ("모레", "2026-12-31"), ("어제", "2026-12-28"), ("금요일", "2027-01-01"), ("금요일까지", "2027-01-01"), ("화요일", "2026-12-29"),
        ("이번 주 금요일", "2027-01-01"), ("다음 주 금요일", "2027-01-08"), ("이번 주까지", "2027-01-03"), ("주말까지", "2027-01-03"), ("월말", "2026-12-31"), ("이달 말", "2026-12-31"),
        ("3일 뒤", "2027-01-01"), ("2주 뒤", "2027-01-12"), ("2027-01-08", "2027-01-08"), ("2027년 1월 8일", "2027-01-08"), ("2027.1.8", "2027-01-08"), ("1/8", "2027-01-08"),
        ("1월 8일", "2027-01-08"), ("12/20", "2026-12-20"), ("1/8(금)까지", "2027-01-08"), ("다음 달 말", "2027-01-31"), ("이번주금요일까지", "2027-01-01"), ("5일까지", "2027-01-05"),
        ("열흘 뒤", "2027-01-08"),
    ] {
        assert_eq!(read_day(words, Mode::Due, "ko"), on(is), "{words}");
    }
    assert_eq!((read_day("12/28", Mode::Note, "ko"), read_day("1/3", Mode::Note, "ko")), (on("2026-12-28"), on("2027-01-03")));
    for words in ["다음 회의", "다음 회의에서", "조만간", "봄", "나중에", "내년 봄"] {
        assert_eq!(read_day(words, Mode::Due, "ko"), Day::NoDay, "{words}");
    }
    for words in ["2/30", "2월 30일", "설 전날", "1/5~1/8", "다음 달", "행사 3일 전", "안내일정"] {
        assert_eq!(read_day(words, Mode::Due, "ko"), Day::Unread, "{words}");
    }
}

#[test]
fn reads_the_same_days_in_every_language() {
    let days = ["2026-12-29", "2026-12-30", "2026-12-31", "2026-12-28", "2027-01-01", "2027-01-01", "2027-01-08", "2027-01-03", "2026-12-31", "2027-01-01", "2027-01-12", "2027-01-08"];
    let table = [
        ("en", ["today", "tomorrow", "the day after tomorrow", "yesterday", "by Friday", "Friday this week", "Friday next week", "this week", "end of the month", "in 3 days", "in two weeks", "January 8"]),
        ("ja", ["今日", "明日", "明後日", "昨日", "金曜日まで", "今週の金曜日", "来週の金曜日", "今週中", "月末", "3日後", "2週間後", "1月8日"]),
        ("zh-Hans", ["今天", "明天", "后天", "昨天", "周五前", "本周五", "下周五", "本周内", "月底", "3天后", "两周后", "1月8号"]),
        ("ko", ["오늘", "내일", "모레", "어제", "금요일까지", "이번 주 금요일", "다음 주 금요일", "이번 주까지", "월말", "3일 뒤", "2주 뒤", "1월 8일"]),
        ("es", ["hoy", "mañana", "pasado mañana", "ayer", "para el viernes", "viernes de esta semana", "el viernes de la próxima semana", "esta semana", "fin de mes", "en 3 días", "en dos semanas", "8 de enero"]),
        ("fr", ["aujourd’hui", "demain", "après-demain", "hier", "pour vendredi", "vendredi de cette semaine", "vendredi de la semaine prochaine", "cette semaine", "fin du mois", "dans 3 jours", "dans deux semaines", "8 janvier"]),
        ("pt-BR", ["hoje", "amanhã", "depois de amanhã", "ontem", "até sexta-feira", "sexta desta semana", "sexta da próxima semana", "esta semana", "fim do mês", "em 3 dias", "em duas semanas", "8 de janeiro"]),
    ];
    for (lang, words) in table {
        for (words, is) in words.iter().zip(days) {
            assert_eq!(read_day(words, Mode::Due, lang), on(is), "{lang}: {words}");
            // Read by another app language only when the word is not ambiguous there.
            if !words.contains("sexta d") {
                assert_eq!(read_day(words, Mode::Due, if lang == "ko" { "en" } else { "ko" }), on(is), "{lang} words in another app language: {words}");
            }
        }
        let slash = if ["es", "fr", "pt-BR"].contains(&lang) { "8/1" } else { "1/8" };
        assert_eq!((read_day(slash, Mode::Due, lang), read_day("29/12", Mode::Due, lang)), (on("2027-01-08"), on("2026-12-29")), "{lang}");
    }
    for (lang, words) in [("en", "next meeting"), ("ja", "次の会議"), ("zh-Hans", "下次会议"), ("es", "la próxima reunión"), ("fr", "à la prochaine réunion"), ("pt-BR", "na próxima reunião")] {
        assert_eq!(read_day(words, Mode::Due, lang), Day::NoDay, "{words}");
    }
    assert_eq!((read_day("por la mañana", Mode::Due, "es"), read_day("mañana por la mañana", Mode::Due, "es")), (Day::Unread, on("2026-12-30")));
    assert_eq!((read_day("sat", Mode::Due, "en"), read_day("next Friday", Mode::Due, "en")), (on("2027-01-02"), on("2027-01-08")));
}

// ---------- the sample and the tables ----------

#[test]
fn fills_the_sample_as_the_spec_says() {
    let app = App::test("ko", TODAY);
    assert_eq!(state(&app)["empty"], true);
    call(&app, "sample.load", json!({}));
    assert_eq!(call(&app, "sample.load", json!({}))["added"], false);
    let s = state(&app);
    assert_eq!((&s["empty"], &s["sample"], &s["notes"]["all"]), (&json!(false), &json!({ "notes": 7, "tasks": 8 }), &json!(7)));
    assert_eq!(
        all(&s["notes"]["rows"], "title"),
        ["거래처 답장과 재고 정리", "선물세트 준비 회의", "상세페이지 문구 고침", "봄에 해 보고 싶은 것", "겨울 행사 돌아보기", "영수증 다시 보내는 방법", "새 직원 첫날 안내"]
    );
    let texts = ["행사 설문 정리하기", "택배사에 다시 전화하기", "문구 맞춤법 다시 보기", "포장 상자 견적 두 곳 더 받기", "상세페이지 사진 다시 찍기", "배송비 알아보기", "새 직원 계정 만들기", "반품 이유 모아 보기"];
    assert_eq!(all(&s["tasks"]["rows"], "text"), texts);
    assert_eq!((&s["tasks"]["sum"], &s["tasks"]["open"]), (&json!({ "n": 8, "done": 2, "percent": 25, "late": 1 }), &json!(6)));
    let meeting = call(&app, "note.get", json!({ "id": note_id(&app, "선물세트 준비 회의") }));
    assert_eq!((&meeting["tasks"], &meeting["links"]), (&json!({ "done": 0, "all": 3 }), &json!([[], [2], [5], [], [5]])));
    assert!(meeting["source"].as_str().unwrap().contains("준호 금요일까지"));
    assert_eq!(meeting["body"].as_str().unwrap().lines().count(), 5);
    assert_eq!(s["tags"][0], json!({ "name": "선물세트", "n": 2 }));

    let view = |notes: Value, tasks: Value| {
        call(&app, "view.set", json!({ "view": { "tab": "tasks", "notes": notes, "tasks": tasks } }));
        let s = state(&app);
        (s["notes"]["rows"].as_array().unwrap().len(), s["notes"]["all"].clone(), all(&s["tasks"]["rows"], "text"), s["tasks"]["sum"].clone())
    };
    assert_eq!(view(json!({ "kind": ["meeting"] }), json!({ "due": "late" })), (2, json!(7), vec![json!("행사 설문 정리하기")], json!({ "n": 1, "done": 0, "percent": 0, "late": 1 })));
    let week = ["택배사에 다시 전화하기", "문구 맞춤법 다시 보기", "포장 상자 견적 두 곳 더 받기"].map(Value::from).to_vec();
    assert_eq!((view(json!({ "tag": ["선물세트"] }), json!({ "due": "week" })).0, view(json!({}), json!({ "due": "week" })).2), (2, week));
    assert_eq!(view(json!({ "tag": ["선물세트", "없는 태그"], "kind": ["meeting"] }), json!({ "owner": [""] })).0, 1);
    assert_eq!(view(json!({ "period": "7" }), json!({ "status": ["doing", "done"], "owner": ["준호", "민지"] })).0, 4);
    assert_eq!(view(json!({ "tag": ["없는 태그"] }), json!({ "status": ["done"], "due": "none" })).3["percent"], Value::Null);
    assert_eq!(state(&app)["view"]["notes"], json!({ "layout": "table", "kind": [], "tag": [], "person": [], "period": "all", "sort": null }));
}

#[test]
fn clears_only_what_the_person_did_not_change() {
    let app = sample();
    call(&app, "note.update", json!({ "id": note_id(&app, "봄에 해 보고 싶은 것"), "set": { "kind": "guide" } }));
    call(&app, "task.update", json!({ "id": task_id(&app, "배송비 알아보기"), "set": { "status": "done" } }));
    assert_eq!(state(&app)["sample"], json!({ "notes": 7, "tasks": 8 }));
    call(&app, "task.update", json!({ "id": task_id(&app, "행사 설문 정리하기"), "set": { "owner": "민지" } }));
    call(&app, "note.update", json!({ "id": note_id(&app, "상세페이지 문구 고침"), "set": { "summary": "줄였다" } }));
    call(&app, "task.add", json!({ "items": [{ "text": "내가 더한 일", "note_id": note_id(&app, "영수증 다시 보내는 방법") }, { "text": "따로 할 일" }] }));
    call(&app, "note.trash", json!({ "ids": [note_id(&app, "새 직원 첫날 안내")] }));
    assert_eq!(state(&app)["sample"], json!({ "notes": 4, "tasks": 7 }));
    assert_eq!(call(&app, "sample.clear", json!({})), json!({ "notes": 4, "tasks": 7 }));
    let s = state(&app);
    assert_eq!(all(&s["notes"]["rows"], "title"), ["상세페이지 문구 고침", "겨울 행사 돌아보기", "영수증 다시 보내는 방법"]);
    assert_eq!((all(&s["tasks"]["rows"], "text"), &s["trash"]), (["행사 설문 정리하기", "내가 더한 일", "따로 할 일"].map(Value::from).to_vec(), &json!(0)));
}

#[test]
fn has_the_sample_in_every_language() {
    for lang in LANGS {
        let app = App::test(lang, "2026-12-30");
        call(&app, "sample.load", json!({}));
        let s = state(&app);
        assert_eq!((s["notes"]["all"].as_i64(), s["tasks"]["all"].as_i64()), (Some(7), Some(8)), "{lang}");
        let shown = format!("{} {}", s["notes"]["rows"], s["tasks"]["rows"]);
        assert!(!shown.contains("sample."), "{lang}: a text is missing in {shown}");
        let meeting = call(&app, "note.get", json!({ "id": s["notes"]["rows"][1]["id"] }));
        assert_eq!(meeting["links"], json!([[], [2], [5], [], [5]]), "{lang}");
        let source = meeting["source"].as_str().unwrap();
        let third = source.lines().nth(2).unwrap();
        assert_eq!(dates::until(third, day::read("2026-12-30").unwrap(), lang), day::read("2027-01-02"), "{lang}: {third}");
    }
}

// ---------- notes, tasks and the trash ----------

#[test]
fn checks_what_is_written() {
    let app = App::test("ko", TODAY);
    let long = |n: usize| "가".repeat(n);
    let note = |set: Value| {
        let mut v = json!({ "title": "제목", "kind": "memo", "date": TODAY, "people": [], "tags": [], "summary": "", "body": "" });
        v.as_object_mut().unwrap().extend(set.as_object().unwrap().clone());
        json!({ "note": v })
    };
    for (set, key) in [
        (json!({ "title": long(61) }), "bad.title"), (json!({ "kind": "plan" }), "bad.kind"), (json!({ "date": "2026-02-30" }), "bad.date"), (json!({ "people": [long(21)] }), "bad.people"),
        (json!({ "tags": (0..11).map(|n| n.to_string()).collect::<Vec<_>>() }), "bad.tags"), (json!({ "summary": long(101) }), "bad.summary"), (json!({ "body": long(50_001) }), "bad.body"),
    ] {
        assert_eq!(fails(&app, "note.add", note(set)), key);
    }
    for (item, key) in [(json!({ "text": " " }), "bad.text"), (json!({ "text": long(81) }), "bad.text"), (json!({ "text": "일", "status": "later" }), "bad.status"), (json!({ "text": "일", "owner": long(21) }), "bad.owner"), (json!({ "text": "일", "due": "내일" }), "bad.due"), (json!({ "text": "일", "note_id": 99 }), "error.gone")] {
        assert_eq!(fails(&app, "task.add", json!({ "items": [{ "text": "앞의 일" }, item] })), key);
    }
    assert_eq!(state(&app)["empty"], true);
    call(&app, "note.add", note(json!({ "tags": ["#Gift", "gift", " "], "people": ["민지", "민지"] })));
    call(&app, "note.add", note(json!({ "tags": ["GIFT"] })));
    let s = state(&app);
    assert_eq!((&s["tags"], &s["people"]), (&json!([{ "name": "Gift", "n": 2 }]), &json!([{ "name": "민지", "n": 1 }])));
}

#[test]
fn saves_all_or_nothing_and_undoes_it() {
    let app = App::test("ko", TODAY);
    let text = "첫 줄\n둘째 줄\n셋째 줄";
    let note = |title: &str, kind: &str| json!({ "title": title, "kind": kind, "date": TODAY, "people": [], "tags": [], "summary": "", "body": "\n# 가\n- 나\n- [x] 끝낸 일\n[ ] 할 일\n[ ]\n- 다", "links": [[], [1], [2, 9], [3], [3], [], [3]],
        "tasks": [{ "text": "전화하기", "owner": "준호", "due": "2027-01-01" }] });
    assert_eq!(fails(&app, "save", json!({ "text": text, "notes": [note("하나", "memo"), note("둘", "nope")], "tasks": [] })), "bad.kind");
    assert_eq!(fails(&app, "save", json!({ "text": text, "notes": [], "tasks": [] })), "error.nothing");
    assert_eq!(state(&app)["empty"], true);
    call(&app, "draft.save", json!({ "text": text, "preview": { "by": "model" } }));
    let made = call(&app, "save", json!({ "text": text, "notes": [note("하나", "memo"), note("둘", "log")], "tasks": [{ "text": "혼자 있는 일" }] }));
    assert_eq!((made["note_ids"].as_array().unwrap().len(), made["task_ids"].as_array().unwrap().len(), &made["moved"]), (2, 7, &json!(4)));
    let n = call(&app, "note.get", json!({ "id": made["note_ids"][0] }));
    assert_eq!((&n["body"], &n["links"], &n["source"]), (&json!("# 가\n- 나\n- 다"), &json!([[1], [2], [3]]), &json!(text)));
    assert_eq!((all(&n["items"], "text"), all(&n["items"], "status")), (["전화하기", "할 일", "끝낸 일"].map(Value::from).to_vec(), ["todo", "todo", "done"].map(Value::from).to_vec()));
    assert_eq!(state(&app)["draft"], Value::Null);
    call(&app, "task.add", json!({ "items": [{ "text": "남을 일" }] }));
    call(&app, "undo", json!({ "batch": made["batch"], "draft": { "text": text, "preview": { "by": "model" } } }));
    let s = state(&app);
    assert_eq!((&s["notes"]["all"], all(&s["tasks"]["rows"], "text"), &s["draft"]), (&json!(0), vec![json!("남을 일")], &json!({ "text": text, "preview": { "by": "model" }, "reading": false })));
    assert_eq!(crate::db::count(&app.db().unwrap(), "SELECT count(*) FROM sources", []).unwrap(), 0);
}

#[test]
fn keeps_links_of_lines_that_stay_and_asks_when_the_body_changed_meanwhile() {
    let app = sample();
    let id = note_id(&app, "선물세트 준비 회의");
    let was = call(&app, "note.get", json!({ "id": id }))["body"].clone();
    let new = "# 정한 것\n1. 가격은 39,000원\n- 새로 적은 줄\n- 선물세트는 다음 달 첫 주에 연다\n- [ ] 상자 고르기";
    let r = call(&app, "note.update", json!({ "id": id, "set": { "body": new }, "seen": was }));
    assert_eq!((&r["moved"], &r["note"]["links"], &r["note"]["sample"]), (&json!(1), &json!([[], [5], [], [2]]), &json!(false)));
    let r = call(&app, "note.update", json!({ "id": id, "set": { "body": "내 글" }, "seen": was }));
    assert_eq!((&r["conflict"], r["body"].as_str().unwrap().contains("새로 적은 줄")), (&json!(true), true));
    let r = call(&app, "note.update", json!({ "id": id, "set": { "body": "내 글" }, "seen": was, "force": true }));
    assert_eq!((&r["note"]["body"], &r["note"]["links"]), (&json!("내 글"), &json!([[]])));
}

#[test]
fn throws_away_and_brings_back() {
    let app = sample();
    let (meeting, memo) = (note_id(&app, "선물세트 준비 회의"), note_id(&app, "봄에 해 보고 싶은 것"));
    assert_eq!(call(&app, "note.trash", json!({ "ids": [meeting, memo, meeting] }))["n"], 2);
    let s = state(&app);
    assert_eq!((&s["notes"]["all"], &s["tasks"]["all"], &s["trash"], &s["tags"][0]["n"]), (&json!(5), &json!(5), &json!(2), &json!(1)));
    assert_eq!(all(&call(&app, "trash.list", json!({}))["rows"], "id"), [memo, meeting]);
    assert_eq!(fails(&app, "note.update", json!({ "id": memo, "set": { "title": "x" } })), "error.in_trash");
    assert_eq!(call(&app, "find", json!({ "text": "시음" }))["notes"], json!([]));
    call(&app, "clock.set", json!({ "date": "2027-01-27" }));
    call(&app, "note.trash", json!({ "ids": [note_id(&app, "겨울 행사 돌아보기")] }));
    let rows = call(&app, "trash.list", json!({}))["rows"].clone();
    assert_eq!((all(&rows, "left"), &rows[2]["trashed_on"]), ([30, 1, 1].map(Value::from).to_vec(), &json!(TODAY)));
    call(&app, "note.restore", json!({ "ids": [meeting] }));
    assert_eq!(call(&app, "note.get", json!({ "id": meeting }))["tasks"], json!({ "done": 0, "all": 3 }));
    call(&app, "clock.set", json!({ "date": "2027-01-28" }));
    assert_eq!(state(&app)["trash"], 1);
    assert_eq!(fails(&app, "note.get", json!({ "id": memo })), "error.gone");
    assert_eq!(call(&app, "note.purge", json!({ "ids": [meeting] }))["n"], 0);
    assert_eq!(call(&app, "trash.empty", json!({}))["n"], 1);
}

#[test]
fn puts_deleted_tasks_back_as_they_were() {
    let app = sample();
    let before = state(&app);
    let ids = [task_id(&app, "배송비 알아보기"), task_id(&app, "새 직원 계정 만들기")];
    let removed = call(&app, "task.delete", json!({ "ids": ids }))["removed"].clone();
    assert_eq!(state(&app)["tasks"]["all"], 6);
    assert_eq!(call(&app, "task.restore", json!({ "removed": removed }))["ids"], json!(ids));
    let after = state(&app);
    assert_eq!((&after["tasks"], &after["sample"]), (&before["tasks"], &before["sample"]));
    call(&app, "task.update", json!({ "id": ids[1], "set": { "due": null } }));
    assert_eq!(state(&app)["tasks"]["rows"].as_array().unwrap().last().unwrap()["due"], Value::Null);
}

#[test]
fn copies_a_note_as_text() {
    let app = sample();
    let text = call(&app, "note.copy", json!({ "id": note_id(&app, "선물세트 준비 회의") }))["text"].as_str().unwrap().to_string();
    assert!(text.starts_with("선물세트 준비 회의\n\n종류: 회의\n날짜: 2026-12-28\n사람: 민지, 준호, 서연\n"), "{text}");
    assert!(text.contains("\n\n# 정한 것\n- 선물세트는") && text.contains("- [ ] 포장 상자 견적 두 곳 더 받기 (준호, 2027-01-01)\n") && text.ends_with("- [ ] 배송비 알아보기 (민지)"), "{text}");
}

// ---------- organizing ----------

#[test]
fn copies_the_example_by_rules_in_every_language() {
    for lang in LANGS {
        let app = App::test(lang, TODAY);
        let memo = state(&app)["example"].as_str().unwrap().to_string();
        assert!(memo.starts_with(if ["es", "fr", "pt-BR"].contains(&lang) { "29/12 " } else { "12/29 " }), "{lang}: {memo}");
        let p = call(&app, "read", json!({ "text": memo }))["preview"].clone();
        assert_eq!((&p["by"], p["notes"].as_array().unwrap().len()), (&json!("rules"), 1), "{lang}");
        let n = &p["notes"][0];
        assert_eq!((n["title"].as_str(), n["kind"].as_str(), n["date"].as_str()), (memo.lines().next(), Some("meeting"), Some(TODAY)), "{lang}");
        assert_eq!((all(&n["tasks"], "due"), all(&n["tasks"], "lines")), ([json!("2027-01-01"), json!("2027-01-08")].to_vec(), [json!([3]), json!([4])].to_vec()), "{lang}: {}", n["tasks"]);
        let log = memo.split("\n\n").nth(1).unwrap();
        assert_eq!(call(&app, "read", json!({ "text": log }))["preview"]["notes"][0]["kind"], "log", "{lang}: {log}");
        assert_eq!(dates::first_in(log.lines().nth(2).unwrap(), day::read(TODAY).unwrap(), Mode::Due, lang), day::read("2026-12-30"), "{lang}: tomorrow in {log}");
    }
}

#[test]
fn copies_line_by_line_without_the_model() {
    let app = App::test("ko", TODAY);
    let read = |text: &str| call(&app, "read", json!({ "text": text }))["preview"].clone();
    let p = read("# 반품 안내 12/20\n\n## 순서\n1. 주문번호 받기\n2) 물건 받기\n* 상자\n첫 문단\n둘째 문단\n> 인용\n[ ] 상자 사기\n할 일: 테이프 사기 내일\nTODO 라벨 뽑기");
    let n = &p["notes"][0];
    assert_eq!((&n["title"], &n["kind"], &n["date"]), (&json!("반품 안내 12/20"), &json!("guide"), &json!("2026-12-20")));
    assert_eq!(n["body"], "# 순서\n1. 주문번호 받기\n2. 물건 받기\n- 상자\n첫 문단\n\n둘째 문단\n> 인용");
    assert_eq!(n["links"], json!([[3], [4], [5], [6], [7], [], [8], [9]]));
    assert_eq!((all(&n["tasks"], "text"), all(&n["tasks"], "due")), (["상자 사기", "테이프 사기 내일", "라벨 뽑기"].map(Value::from).to_vec(), vec![Value::Null, json!("2026-12-21"), Value::Null]));
    assert_eq!(read("거래처 이야기")["notes"][0]["kind"], "memo");
    assert_eq!(fails(&app, "read", json!({ "text": " \n" })), "error.nothing");
    assert_eq!(fails(&app, "read", json!({ "text": "가".repeat(10_001) })), "error.too_long");
}

/// `type text lines`
fn b(kind: &str, text: &str, lines: &[i64]) -> Value {
    json!({ "type": kind, "text": text, "lines": lines })
}

fn t(note: Value, text: &str, owner: Value, due_text: Value, due: Value, lines: &[i64]) -> Value {
    json!({ "note": note, "text": text, "owner": owner, "due_text": due_text, "due": due, "lines": lines })
}

#[test]
fn checks_the_answer_of_the_model_against_the_text() {
    let app = App::test("ko", TODAY);
    call(&app, "note.add", json!({ "note": { "title": "앞의 노트", "kind": "memo", "tags": ["Gift"] } }));
    let text = "12/28 주간회의 민지 준호\n가격은 39,000원으로 결정\n견적 받기 준호 금요일까지\n사진은 설 전까지\n내가 배송비 알아보기, 다음 회의까지\n점심 맛있었음\n---\n빠진 줄";
    let answer = json!({
        "notes": [
            { "title": "주간회의", "kind": "meeting", "date_text": "12/28", "date": "2025-12-28", "people": ["민지", "준호", "지어낸이"], "tags": ["#gift", "가격"], "summary": "가격을 40000원으로 정했다",
              "blocks": [b("h", "정한 것", &[]), b("li", "가격은 39000원", &[2, 77]), b("li", "상자는 120개", &[2]), b("p", "앞 문단", &[]), b("p", "뒤 문단", &[2]), b("num", "1. 첫 단계", &[2])] },
            { "title": "빈 노트", "kind": "memo", "date_text": null, "date": TODAY, "people": [], "tags": [], "summary": "", "blocks": [] },
        ],
        "tasks": [
            t(json!(0), "견적 받기", json!("준호"), json!("금요일까지"), json!("2027-01-05"), &[3]), t(json!(0), "사진 찍기", json!("서연"), json!("설 전까지"), json!("2027-02-05"), &[4]),
            t(json!(0), "배송비 알아보기", json!("나"), json!("다음 회의까지"), json!("2027-01-05"), &[5]), t(json!(1), "계약서 3장 보내기", json!("나"), json!("모레"), json!("2026-12-31"), &[3]),
            t(Value::Null, "근거 없는 일", Value::Null, Value::Null, json!("2026-12-31"), &[99]),
        ],
        "ignored": [{ "line": 6, "reason": "chatter" }, { "line": 1, "reason": "chatter" }, { "line": 2, "reason": "repeat" }, { "line": 40, "reason": "repeat" }],
    });
    answers(&app, answer);
    let p = call(&app, "read", json!({ "text": text }))["preview"].clone();
    assert_eq!((&p["by"], p["notes"].as_array().unwrap().len(), &p["same"], &p["text"]), (&json!("model"), 1, &Value::Null, &json!(text)));
    let n = &p["notes"][0];
    assert_eq!((&n["date"], &n["people"], &n["tags"]), (&json!("2026-12-28"), &json!(["민지", "준호"]), &json!(["Gift", "가격"])));
    assert_eq!(n["body"], "# 정한 것\n- 가격은 39000원\n- 상자는 120개\n앞 문단\n\n뒤 문단\n1. 첫 단계");
    assert_eq!(n["links"], json!([[], [2], [2], [], [], [2], [2]]));
    assert_eq!(n["checks"], json!({ "summary": "number", "body": { "2": "number", "3": "no_line" } }));
    // Friday from the day of the note, not from today.
    assert_eq!(
        n["tasks"],
        json!([
            { "text": "견적 받기", "owner": "준호", "due": "2027-01-01", "lines": [3], "check": null }, { "text": "사진 찍기", "owner": "", "due": "2027-02-05", "lines": [4], "check": "date" },
            { "text": "배송비 알아보기", "owner": "나", "due": null, "lines": [5], "check": null },
        ])
    );
    assert_eq!((all(&p["loose"], "check"), all(&p["loose"], "owner"), all(&p["loose"], "due")), (vec![json!("number"), json!("no_line")], vec![json!(""), json!("")], vec![Value::Null, Value::Null]));
    assert_eq!((&p["ignored"], &p["missed"]), (&json!([{ "line": 6, "reason": "chatter" }]), &json!([8])));

    call(&app, "save", json!({ "text": text, "notes": p["notes"], "tasks": p["loose"] }));
    let again = call(&app, "read", json!({ "text": format!("  {}", text.replace('\n', " \n")) }))["preview"].clone();
    assert_eq!(again["same"]["title"], "주간회의");
}

#[test]
fn finds_no_owner_in_a_word_that_starts_the_same() {
    let app = App::test("ko", TODAY);
    answers(&app, json!({ "notes": [], "tasks": [t(Value::Null, "계약서 보내기", json!("나"), json!("내일"), Value::Null, &[1])], "ignored": [] }));
    let p = call(&app, "read", json!({ "text": "내일 준호한테 계약서 보내기" }))["preview"].clone();
    assert_eq!((&p["loose"][0]["owner"], &p["loose"][0]["due"], &p["notes"]), (&json!(""), &json!("2026-12-30"), &json!([])));
    answers(&app, json!({ "notes": [{ "title": "모양이 틀린 답" }] }));
    assert_eq!(call(&app, "read", json!({ "text": "견적" }))["preview"]["by"], "rules");
}

#[test]
fn drops_an_answer_that_comes_after_a_stop() {
    let app = App::test("ko", TODAY);
    let rev = state(&app)["rev"].clone();
    let inner = app.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| {
        call(&inner, "draft.save", json!({ "text": "메모", "preview": null }));
        assert_eq!(state(&inner)["draft"]["reading"], true);
        call(&inner, "read.stop", json!({}));
        Err("late".into())
    }));
    assert_eq!(call(&app, "read", json!({ "text": "메모" })), json!({ "stopped": true }));
    let s = state(&app);
    assert_eq!((&s["draft"], &s["rev"]), (&json!({ "text": "메모", "preview": null, "reading": false }), &rev));
    *lock(&app.host.stand_in) = None;
    call(&app, "read", json!({ "text": "메모" }));
    assert_eq!(state(&app)["draft"]["preview"]["by"], "rules");
    call(&app, "draft.save", json!({ "text": "", "preview": null }));
    assert_eq!(state(&app)["draft"], Value::Null);
}

// ---------- finding and asking ----------

#[test]
fn finds_words_everywhere_and_the_line_they_are_in() {
    let app = sample();
    let look = |text: &str| call(&app, "find", json!({ "text": text }));
    assert_eq!(find::words("  견적 \"첫 주\" 견적 “Gift Box”"), ["견적", "첫 주", "gift box"]);
    let r = look("영수증 주문번호");
    assert_eq!((all(&r["notes"], "title"), &r["notes"][0]["line"], &r["words"]), (vec![json!("영수증 다시 보내는 방법")], &json!("손님이 영수증을 다시 달라고 할 때"), &json!(["영수증", "주문번호"])));
    let r = look("서연 확정");
    assert_eq!((&r["notes"][0]["line"], &r["notes"][0]["in_source"]), (&json!("선물세트 다음 달 첫 주에 열기로 확정"), &json!(true)));
    assert_eq!(look("견적")["notes"][0]["line"], "포장 상자 견적 두 곳 더 받기 (준호)");
    assert_eq!(all(&look("선물세트")["notes"], "title"), ["선물세트 준비 회의", "상세페이지 문구 고침"]);
    assert_eq!((&look("\"첫 달\"")["notes"], &look("없는말")["notes"], &look(" ")["notes"]), (&json!([]), &json!([]), &json!([])));
    call(&app, "task.add", json!({ "items": [{ "text": "견적서 모으기" }] }));
    assert_eq!(all(&look("견적")["tasks"], "text"), ["견적서 모으기"]);
    let many: Vec<Value> = (0..53).map(|n| json!({ "title": format!("모음 {n}"), "kind": "memo" })).collect();
    call(&app, "save", json!({ "text": "", "notes": many, "tasks": [] }));
    let r = look("모음");
    assert_eq!((r["notes"].as_array().unwrap().len(), &r["more"], &r["notes"][0]["title"]), (50, &json!(3), &json!("모음 52")));
}

#[test]
fn keeps_only_sentences_with_a_place_that_is_there() {
    let app = sample();
    let (how, quotes) = (note_id(&app, "영수증 다시 보내는 방법"), task_id(&app, "포장 상자 견적 두 곳 더 받기"));
    let from = |id: String, quote: &str| json!({ "from": id, "quote": quote });
    answers(
        &app,
        json!({ "sentences": [
            { "text": "주문번호를 받아요.", "cites": [from(format!("n{how}"), "1.  주문번호 받기"), from(format!("n{how}"), "주문번호 받기"), from("n999".into(), "주문번호 받기")] },
            { "text": "지어낸 말이에요.", "cites": [from(format!("n{how}"), "환불은 사흘 안에 해요")] },
            { "text": "견적을 더 받아요.", "cites": [from(format!("t{quotes}"), "")] },
            { "text": "방법이 있어요.", "cites": [from(format!("n{how}"), "영수증 다시 보내는 방법")] },
            { "text": "근거가 없어요.", "cites": [] },
        ] }),
    );
    let r = call(&app, "ask", json!({ "question": "영수증 다시 보내려면?" }));
    assert_eq!((&r["by"], r["sentences"].as_array().unwrap().len()), (&json!("model"), 3));
    assert_eq!(r["sentences"][0]["cites"], json!([{ "note_id": how, "title": "영수증 다시 보내는 방법", "date": "2026-12-09", "quote": "주문번호 받기", "line": 3 }]));
    assert_eq!((&r["sentences"][1]["cites"][0]["task_id"], &r["sentences"][2]["cites"][0]["line"]), (&json!(quotes), &json!(-1)));
    assert_eq!(r["found"]["notes"][0]["title"], "영수증 다시 보내는 방법");
    answers(&app, json!({ "sentences": [] }));
    let r = call(&app, "ask", json!({ "question": "환불 규정이 뭐야?" }));
    assert_eq!((&r["by"], &r["sentences"], &r["found"]["notes"]), (&json!("nothing"), &json!([]), &json!([])));
}

#[test]
fn finds_by_words_when_no_model_answers() {
    let app = App::test("ko", TODAY);
    assert_eq!(call(&app, "ask", json!({ "question": "뭐 해야 해?" }))["by"], "empty");
    call(&app, "sample.load", json!({}));
    let r = call(&app, "ask", json!({ "question": "선물세트 가격은?" }));
    assert_eq!((&r["by"], &r["found"]["notes"][0]["title"], &r["found"]["words"]), (&json!("words"), &json!("선물세트 준비 회의"), &json!(["선물세트", "가격은"])));
    assert_eq!(fails(&app, "ask", json!({ "question": "가".repeat(301) })), "error.question_long");
    assert_eq!(fails(&app, "ask", json!({ "question": " " })), "error.nothing");
    let book = crate::notes::Book::read(&app.db().unwrap(), app.today()).unwrap();
    assert_eq!(find::about(&book, "영수증 다시 보내려면?")[0].title, "영수증 다시 보내는 방법");
}

// ---------- the assistant's tools ----------

fn edit(app: &App, args: Value) -> Result<Value, String> {
    tools::call(app, "work_notes_edit", &args, None, false).map(|v| v["result"].clone()).map_err(|e| e.1)
}

fn tool(app: &App, name: &str, args: Value) -> Value {
    tools::call(app, name, &args, None, false).unwrap_or_else(|e| panic!("{name}: {e:?}"))["result"].clone()
}

#[test]
fn adds_and_changes_for_an_assistant() {
    let app = App::test("ko", TODAY);
    let add = json!({ "action": "add_notes", "source": "회의 가격 결정", "notes": [{ "title": "회의", "kind": "meeting", "body": "- 가격 결정", "tasks": [{ "text": "견적 받기", "owner": "준호", "due": "2026-12-20" }] }] });
    let r = edit(&app, add.clone()).unwrap();
    let (id, task) = (r["ids"][0].clone(), r["task_ids"][0].clone());
    let again = edit(&app, add.clone()).unwrap();
    assert_eq!((&again["ids"], &again["already_there"]["id"]), (&json!([]), &id));
    let mut more = add;
    more["allow_duplicate"] = json!(true);
    assert_eq!(edit(&app, more).unwrap()["ids"].as_array().unwrap().len(), 1);
    let r = edit(&app, json!({ "action": "update_note", "id": id, "set": { "title": "가격 회의" }, "append": "끝 문단\n- [ ] 사진 찍기" })).unwrap();
    assert_eq!((&r["note"]["title"], &r["note"]["body"], &r["before"]["body"]), (&json!("가격 회의"), &json!("- 가격 결정\n끝 문단"), &json!("- 가격 결정")));
    let r = edit(&app, json!({ "action": "update_tasks", "tasks": [{ "id": task, "status": "done", "due": null }] })).unwrap();
    assert_eq!(r["before"][0]["due"], "2026-12-20");
    let read = tool(&app, "work_notes_read", json!({ "ids": [id, 99], "source": true }));
    assert_eq!((&read["notes"][0]["source"], read["notes"][0]["tasks"].as_array().unwrap().len(), &read["missing"]), (&json!("회의 가격 결정"), 2, &json!([99])));
    let open = tool(&app, "work_notes_tasks", json!({ "due": "late", "owner": "준호" }));
    assert_eq!((&open["count"], &open["late"]), (&json!(1), &json!(1)));
    let found = tool(&app, "work_notes_find", json!({ "text": "견적", "kind": "meeting" }));
    assert_eq!((found["notes"].as_array().unwrap().len(), &found["notes"][0]["line"], &found["sample"]), (2, &json!("견적 받기 (준호)"), &json!(false)));
    for (args, says) in [
        (json!({ "action": "add_notes", "notes": [{ "title": "x", "kind": "plan", "body": "" }] }), "Note 1: `kind` must be one of: meeting, log"),
        (json!({ "action": "add_notes", "notes": [{ "title": "x", "kind": "memo", "body": "", "owner": "a" }] }), "does not take `owner`"),
        (json!({ "action": "add_tasks", "tasks": [{ "text": "a" }, { "text": "b", "due": "내일" }] }), "Task 2: `due` must be a real day"),
        (json!({ "action": "update_tasks", "tasks": [{ "id": 77, "status": "done" }] }), "no such note or task"),
        (json!({ "action": "update_note", "id": id, "set": { "body": "x" } }), "does not take `body`"),
        (json!({ "action": "update_note", "id": id }), "needs `set`, `append` or both"),
        (json!({ "action": "trash_notes", "ids": (0..21).collect::<Vec<_>>() }), "1 to 20"),
        (json!({ "action": "nope" }), "must be one of"),
    ] {
        let e = edit(&app, args.clone()).unwrap_err();
        assert!(e.contains(says), "{args}: {e}");
    }
    assert_eq!(state(&app)["tasks"]["all"], 3);
}

#[test]
fn does_only_what_the_card_showed() {
    let app = sample();
    let run = |args: &Value, stamp: &Value| tools::call(&app, "work_notes_edit", args, Some(stamp), false);
    let card = |args: &Value| tools::card(&app, "work_notes_edit", args, "ko").unwrap();
    let ids: Vec<Value> = all(&state(&app)["tasks"]["rows"], "id").into_iter().take(7).collect();
    let delete = json!({ "action": "delete_tasks", "ids": ids });
    assert!(edit(&app, delete.clone()).unwrap_err().contains("approval"));
    let shown = card(&delete);
    let lines = shown["rows"][1]["value"].as_str().unwrap().to_string();
    assert!(shown["rows"][0]["value"] == "7" && lines.starts_with("행사 설문 정리하기 · 서연 · 2026-12-27\n") && lines.ends_with("2개 더"), "{shown}");
    call(&app, "task.update", json!({ "id": ids[0], "set": { "status": "doing" } }));
    assert!(run(&delete, &shown["stamp"]).unwrap_err().1.contains("no longer"));
    run(&delete, &card(&delete)["stamp"]).unwrap();
    assert_eq!(state(&app)["tasks"]["all"], 1);

    let id = note_id(&app, "영수증 다시 보내는 방법");
    let replace = json!({ "action": "replace_body", "id": id, "body": "새 본문" });
    let shown = card(&replace);
    assert_eq!((&shown["rows"][0]["value"], &shown["rows"][2]["value"]), (&json!("영수증 다시 보내는 방법"), &json!("새 본문")));
    assert_eq!(shown["rows"][1]["value"].as_str().unwrap().lines().count(), 6);
    let r = run(&replace, &shown["stamp"]).unwrap();
    assert!(r["result"]["before"].as_str().unwrap().contains("주문번호 받기"));
    assert!(run(&replace, &shown["stamp"]).is_err());

    let purge = json!({ "action": "purge_notes", "ids": [id] });
    assert!(tools::card(&app, "work_notes_edit", &purge, "ko").unwrap_err().1.contains("trash_notes"));
    edit(&app, json!({ "action": "trash_notes", "ids": [id] })).unwrap();
    let shown = card(&purge);
    edit(&app, json!({ "action": "restore_notes", "ids": [id] })).unwrap();
    assert!(run(&purge, &shown["stamp"]).is_err());
    let clear = json!({ "action": "clear_sample" });
    run(&clear, &card(&clear)["stamp"]).unwrap();
    assert_eq!(state(&app)["notes"]["all"], 1);
}

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let server = Server(sample());
    let list = server.handle(&json!({ "id": 1, "method": "tools/list" })).unwrap();
    let offered = list["result"]["tools"].as_array().unwrap();
    assert!(offered.iter().all(|t| t["ask"].is_null()));
    assert_eq!(offered[3]["inputSchema"]["properties"]["action"]["enum"], json!(["add_notes", "update_note", "add_tasks", "update_tasks", "trash_notes", "restore_notes", "load_sample"]));
    assert_eq!(server.call("work_notes_edit", &json!({ "action": "clear_sample" }))["isError"], true);
    assert!(server.call("work_notes_tasks", &json!({}))["content"][0]["text"].as_str().unwrap().contains("8 tasks, 2 done, 1 late"));
    assert!(server.handle(&json!({ "method": "notifications/initialized" })).is_none());
    assert_eq!(tools::list(false)[3]["ask"], json!(["replace_body", "delete_tasks", "purge_notes", "clear_sample"]));
}

#[test]
fn reads_marks_of_a_body() {
    assert_eq!(["# 가", "- 나", "12. 다", "> **라**", "---", "마 - 바"].map(body::plain), ["가", "나", "다", "라", "", "마 - 바"]);
    assert_eq!((body::todo("- [X] 끝"), body::todo("[ ] 일"), body::todo("[ ]일")), (Some((true, "끝".into())), Some((false, "일".into())), None));
}

#[test]
fn reads_the_variables_of_either_app() {
    for prefix in ["TTING_TASK_MANAGER_", "TTING_OS_"] {
        let read = |key: &str| (key == format!("{prefix}PLUGIN_DB")).then(|| "file".to_string());
        assert_eq!(find_app_env("PLUGIN_DB", read).as_deref(), Some("file"));
    }
    assert_eq!(find_app_env("PLUGIN_DB", |_| Some(String::new())), None);
}

#[test]
fn cuts_a_long_summary_between_words() {
    assert_eq!(organize::cut("short  one", 20), "short one");
    assert_eq!(organize::cut("the courier still has not picked up", 25), "the courier still has…");
    assert_eq!(organize::cut(&"가".repeat(30), 10), format!("{}…", "가".repeat(9)));
}

#[test]
fn finds_for_a_question_what_is_there_now() {
    let app = App::test("ko", "2026-12-29");
    call(&app, "sample.load", json!({}));
    let look = || call(&app, "find", json!({ "text": "영수증 다시 보내려면?", "question": true }))["notes"].clone();
    let id = look()[0]["id"].clone();
    call(&app, "note.update", json!({ "id": id, "set": { "title": "영수증 재발송", "kind": "memo" } }));
    assert_eq!((&look()[0]["title"], &look()[0]["kind"]), (&json!("영수증 재발송"), &json!("memo")));
    call(&app, "note.trash", json!({ "ids": [id] }));
    assert!(look().as_array().unwrap().iter().all(|n| n["id"] != id));
}

#[test]
fn tells_when_a_task_is_no_longer_there() {
    let app = App::test("ko", "2026-12-29");
    let id = call(&app, "task.add", json!({ "items": [{ "text": "전화하기" }] }))["ids"][0].clone();
    assert_eq!(call(&app, "task.get", json!({ "id": id }))["text"], "전화하기");
    call(&app, "task.delete", json!({ "ids": [id] }));
    assert_eq!(app.call("task.get", &json!({ "id": id })).unwrap_err().1, "error.gone");
}

#[test]
fn gives_the_tasks_with_a_due_date_through_the_tool() {
    let app = App::test("ko", TODAY);
    let note = json!({ "title": "회의", "kind": "meeting", "body": "비밀 본문", "tasks": [{ "text": "견적 받기", "owner": "준호", "due": "2026-12-31" }] });
    let trashed = json!({ "title": "버린 것", "kind": "memo", "body": "", "tasks": [{ "text": "버린 일", "due": "2026-12-31" }] });
    call(&app, "note.add", json!({ "note": note }));
    let gone = call(&app, "note.add", json!({ "note": trashed }))["id"].clone();
    call(&app, "note.trash", json!({ "ids": [gone] }));
    call(&app, "task.add", json!({ "items": [{ "text": "늦은 일", "status": "doing", "due": "2026-12-01" }, { "text": "끝난 일", "status": "done", "due": "2026-12-30" }, { "text": "날짜 없음" }] }));
    let of_state: Vec<Value> = state(&app)["tasks"]["rows"].as_array().unwrap().iter().filter(|t| t["status"] != "done" && !t["due"].is_null())
        .map(|t| json!({ "id": t["id"], "text": t["text"], "due": t["due"] })).collect();
    assert_eq!(of_state.iter().map(|t| t["text"].as_str().unwrap()).collect::<Vec<_>>(), ["늦은 일", "견적 받기"]);
    let want = json!({ "summary": "2 tasks.", "result": { "tasks": of_state } });
    assert_eq!(call(&app, "work_notes_due_tasks", json!({})), want);
    call(&app, "sample.load", json!({}));
    call(&app, "view.set", json!({ "view": { "tasks": { "status": ["done"] } } }));
    assert_eq!(call(&app, "work_notes_due_tasks", json!({})), want, "neither the sample nor the filter of the screen changes it");
    assert_eq!(fails(&app, "work_notes_due_tasks", json!({ "due": "late" })), "work_notes_due_tasks takes nothing, not `due`");
    let on = app.handle("activate", &json!({ "host": { "data_dir": app.env().data, "db_path": app.env().db, "dir": env!("CARGO_MANIFEST_DIR") } })).unwrap();
    for name in tools::GIVES {
        assert!(on["methods"].as_array().unwrap().contains(&json!(name)), "{name}");
        let tool = on["tools"].as_array().unwrap().iter().find(|t| t["name"] == name).unwrap();
        assert_eq!(tool["annotations"]["readOnlyHint"], true, "{name}");
    }
}
