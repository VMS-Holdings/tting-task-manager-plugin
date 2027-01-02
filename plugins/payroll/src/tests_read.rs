//! Reading a chat, a table and a list of employees, up to what is kept in the ledger.
use crate::app::App;
use crate::item::Kind;
use crate::rpc::lock;
use crate::table::{lengths, numbers, read_day, read_value};
use crate::tests::{call, company, fails, item, put, sheet};
use base64::Engine;
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const M: &str = "2026-12";
const CHAT: &str = "곽민재: 12월 연장근무 총 8시간입니다 (9일 3시간, 16일 5시간)\n하윤슬: 지난 토요일 배포 때문에 출근해서 6시간 일했어요\n표건우: 저도 이번 달 야근했는데 시간은 확인해서 다시 알려드릴게요\n\
    대표: 남지후 팀장 프로젝트 포상 50만 원 이번 급여에 같이 넣어 주세요\n총무: 표건우 님 경조금 2만 원은 이번 급여에서 빼 주세요\n총무: 심예나 님 식대 인상은 내년에 다시 이야기하기로 했습니다";

fn draft(app: &App) -> Value {
    call(app, "state", json!({ "month": M }))["ledger"]["draft"].clone()
}

fn net(app: &App) -> i64 {
    sheet(app, M).totals().net
}

fn row(app: &App, n: usize) -> Value {
    draft(app)["rows"][n].clone()
}

fn set(app: &App, id: &Value, change: Value) -> Result<Value, String> {
    let mut v = change;
    (v["month"], v["id"]) = (json!(M), id.clone());
    app.call("draft.row", &v).map_err(|e| e.1)
}

fn found(name: &str, staff: Value, item: i64, value: Value, quote: &str) -> Value {
    json!({ "name": name, "staff": staff, "item": item, "value": value, "quote": quote })
}

fn answers(app: &App, entries: Value) {
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| Ok(json!({ "value": { "entries": entries.clone() } }))));
}

fn wait(app: &App) {
    for _ in 0..500 {
        if app.job("read", Some(M))["busy"] != true {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("still reading");
}

/// Reads a text with the entries as the answer of the model.
fn read(app: &App, text: &str, entries: Value) -> Value {
    answers(app, entries);
    assert_eq!(call(app, "read", json!({ "month": M, "text": text }))["started"], true);
    wait(app);
    draft(app)
}

fn chat(app: &App) -> Value {
    let id = |code: &str| item(app, code);
    let entries = json!([
        found("곽민재", json!(3), id("overtime"), json!(8), "12월 연장근무 총 8시간입니다 (9일 3시간, 16일 5시간)"),
        found("하윤슬", json!(2), id("holiday"), json!(6), "지난 토요일 배포 때문에 출근해서 6시간 일했어요"),
        found("표건우", json!(5), id("overtime"), json!(null), "저도 이번 달 야근했는데 시간은 확인해서 다시 알려드릴게요"),
        found("남지후 팀장", json!(1), id("bonus"), json!(500000.0), "남지후 팀장 프로젝트 포상 50만 원 이번 급여에 같이 넣어 주세요"),
        found("표건우 님", json!(5), id("other"), json!(20000), "표건우 님 경조금 2만 원은 이번 급여에서 빼 주세요"),
    ]);
    read(app, CHAT, entries)
}

fn table(app: &App, text: &str) -> Value {
    assert_eq!(call(app, "read", json!({ "month": M, "text": text }))["started"], false);
    draft(app)
}

fn states(d: &Value) -> Vec<String> {
    d["rows"].as_array().unwrap().iter().map(|r| r["state"].as_str().unwrap().to_string()).collect()
}

fn values(d: &Value) -> Vec<Value> {
    d["rows"].as_array().unwrap().iter().map(|r| r["value"].clone()).collect()
}

// ---------- the chat ----------

#[test]
fn reads_the_chat_applies_it_and_takes_it_back() {
    let app = company("ko");
    let d = chat(&app);
    assert_eq!(states(&d), ["new", "new", "fix", "new", "new"]);
    assert_eq!(d["counts"], json!({ "on": 4, "new": 4, "change": 0, "same": 0, "fix": 1 }));
    assert_eq!((&d["to"], &d["by"], &d["nothing"], &d["columns"]), (&json!(18_638_467), &json!("model"), &json!(false), &json!(null)));
    assert_eq!(d["rows"].as_array().unwrap().iter().map(|r| r["gain"].clone()).collect::<Vec<_>>(), [json!(200_964), json!(163_638), json!(null), json!(500_000), json!(20_000)]);
    assert_eq!(d["rows"][2]["fix"], "몇 시간인지 적어 주세요");
    assert_eq!(net(&app), 17_964_335);

    assert_eq!(call(&app, "draft.apply", json!({ "month": M })), json!({ "n": 4, "from": 17_964_335, "to": 18_638_467 }));
    assert_eq!(net(&app), 18_638_467);
    assert_eq!(sheet(&app, M).line(3).unwrap().cell(item(&app, "overtime")).unwrap().quotes, ["12월 연장근무 총 8시간입니다 (9일 3시간, 16일 5시간)"]);
    let l = call(&app, "state", json!({ "month": M }))["ledger"].clone();
    assert_eq!(l["applied"], json!({ "n": 4, "from": 17_964_335, "to": 18_638_467 }));
    assert_eq!(states(&l["draft"]), ["fix"]);

    // What was changed by hand since stays.
    put(&app, M, 2, "holiday", json!(7));
    assert_eq!(call(&app, "undo", json!({ "month": M })), json!({ "n": 3, "kept": 1 }));
    let s = sheet(&app, M);
    assert_eq!(s.line(2).unwrap().cell(item(&app, "holiday")).unwrap().value, Some(700));
    assert_eq!(s.line(3).unwrap().cell(item(&app, "overtime")).unwrap().value, None);
    assert_eq!(states(&draft(&app)), ["new", "change", "fix", "new", "new"]);
    assert_eq!(fails(&app, "undo", json!({ "month": M })), "error.no_undo");
}

#[test]
fn takes_everything_back() {
    let app = company("ko");
    chat(&app);
    call(&app, "draft.apply", json!({ "month": M }));
    let last = row(&app, 0);
    set(&app, &last["id"], json!({ "value": 5 })).unwrap();
    assert_eq!(call(&app, "draft.apply", json!({ "month": M }))["to"], 18_734_295);
    assert_eq!(draft(&app), Value::Null);
    call(&app, "undo", json!({ "month": M }));
    assert_eq!(net(&app), 18_638_467);
    assert_eq!(row(&app, 0)["value"], 5);
}

#[test]
fn gives_the_model_no_pay() {
    let app = company("ko");
    let seen = Arc::new(std::sync::Mutex::new(Value::Null));
    let to = seen.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |p| {
        *lock(&to) = p.clone();
        Ok(json!({ "value": { "entries": [] } }))
    }));
    call(&app, "read", json!({ "month": M, "text": "점심 뭐 먹을까요" }));
    wait(&app);
    let p = lock(&seen).clone();
    let input: Value = serde_json::from_str(p["input"].as_str().unwrap()).unwrap();
    let keys = |v: &Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    assert_eq!(keys(&input), ["items", "language", "month", "staff", "text", "today"]);
    assert_eq!(keys(&input["staff"][0]), ["dept", "name", "no", "title"]);
    assert_eq!(keys(&input["items"][0]), ["name", "no", "unit"]);
    assert_eq!(input["items"].as_array().unwrap().len(), 8);
    assert_eq!((p["timeout_s"].clone(), p["role"].clone()), (json!(90), json!("batch")));
    assert_eq!(draft(&app)["nothing"], true);
}

#[test]
fn keeps_only_what_the_text_bears_out() {
    let app = company("ko");
    let (over, off, bonus) = (item(&app, "overtime"), item(&app, "holiday"), item(&app, "bonus"));
    let text = "곽민재 연장 8시간\n하윤슬 연장 두 시간 반\n남지후 포상 30만원\n심예나 연장 3시간 표건우 연장 4시간";
    let d = read(&app, text, json!([
        found("곽민재", json!(3), over, json!(9), "곽민재 연장 8시간"),
        found("하윤슬", json!(1), over, json!(2.5), "하윤슬  연장 두 시간 반"),
        found("남지후", json!(99), 999, json!(300000), "남지후 포상 30만원"),
        found("심예나", json!(null), over, json!(3), "심예나 연장 3시간"),
        found("표건우", json!(5), off, json!(4), "표건우 휴일 4시간"),
    ]));
    assert_eq!(d["dropped"], 1);
    let fixes: Vec<&Value> = d["rows"].as_array().unwrap().iter().map(|r| &r["fix"]).collect();
    assert_eq!(fixes, [&json!("숫자를 확인하세요"), &json!("이 사람이 맞나요?"), &json!(null), &json!(null)]);
    assert_eq!(d["rows"][1]["candidates"], json!([1, 2]));
    assert_eq!((&d["rows"][2]["staff"], &d["rows"][2]["item"], &d["rows"][3]["staff"]), (&json!(1), &json!(bonus), &json!(4)));
    // Saying the value or the person again answers the question.
    let ids: Vec<Value> = d["rows"].as_array().unwrap().iter().map(|r| r["id"].clone()).collect();
    assert_eq!(set(&app, &ids[0], json!({ "on": true })), Err("error.fix_first".into()));
    set(&app, &ids[0], json!({ "value": 9 })).unwrap();
    set(&app, &ids[1], json!({ "staff": 2 })).unwrap();
    assert_eq!(states(&draft(&app)), ["new", "new", "new", "new"]);
}

#[test]
fn adds_up_parts_but_not_a_total_with_its_parts() {
    let app = company("ko");
    let over = item(&app, "overtime");
    let text = "곽민재 9일 3시간 야근, 16일 5시간 야근\n하윤슬 연장 총 8시간. 9일 3시간 야근, 16일 5시간 야근";
    let d = read(&app, text, json!([
        found("곽민재", json!(3), over, json!(3), "9일 3시간 야근"),
        found("곽민재", json!(3), over, json!(5), "16일 5시간 야근"),
        found("하윤슬", json!(2), over, json!(8), "연장 총 8시간"),
        found("하윤슬", json!(2), over, json!(3), "9일 3시간 야근"),
        found("하윤슬", json!(2), over, json!(5), "16일 5시간 야근"),
    ]));
    assert_eq!(values(&d), [json!(8), json!(8)]);
    assert_eq!(d["rows"][0]["quotes"], json!(["9일 3시간 야근", "16일 5시간 야근"]));
    assert_eq!(d["rows"][1]["quotes"], json!(["연장 총 8시간"]));
}

#[test]
fn takes_a_long_holiday_as_two_values() {
    let app = company("ko");
    let (off, more, night) = (item(&app, "holiday"), item(&app, "holiday_over"), item(&app, "night"));
    let quote = "일요일에 10시간 근무했습니다";
    let d = read(&app, &format!("하윤슬: {quote}\n곽민재: 밤 10시부터 새벽 1시까지 작업"), json!([
        found("하윤슬", json!(2), off, json!(8), quote),
        found("하윤슬", json!(2), more, json!(2), quote),
        found("곽민재", json!(3), night, json!(3), "밤 10시부터 새벽 1시까지 작업"),
    ]));
    assert_eq!(states(&d), ["new", "new", "new"]);
    let d = read(&app, quote, json!([found("하윤슬", json!(2), off, json!(8), quote), found("하윤슬", json!(2), more, json!(3), quote)]));
    assert_eq!(states(&d), ["fix", "fix"]);
}

#[test]
fn asks_the_model_twice_and_says_when_it_fails() {
    let app = company("ko");
    let n = Arc::new(AtomicUsize::new(0));
    let count = n.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| {
        count.fetch_add(1, Ordering::SeqCst);
        Err("no".into())
    }));
    call(&app, "read", json!({ "month": M, "text": "야근 3시간" }));
    wait(&app);
    assert_eq!(n.load(Ordering::SeqCst), 2);
    assert_eq!(app.job("read", Some(M)), json!({ "busy": false, "error": "error.read" }));
    // A table read after it clears the word.
    table(&app, "이름\t연장\n곽민재\t3");
    assert_eq!(app.job("read", Some(M)), Value::Null);
}

#[test]
fn keeps_nothing_after_a_stop_or_a_close() {
    for way in ["read.stop", "ledger.close", "ledger.delete"] {
        let app = company("ko");
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let rx = std::sync::Mutex::new(rx);
        let entries = json!([found("곽민재", json!(3), item(&app, "overtime"), json!(3), "연장 3시간")]);
        *lock(&app.host.stand_in) = Some(Arc::new(move |_| {
            let _ = lock(&rx).recv();
            Ok(json!({ "value": { "entries": entries.clone() } }))
        }));
        call(&app, "read", json!({ "month": M, "text": "곽민재 연장 3시간" }));
        assert_eq!(fails(&app, "read", json!({ "month": M, "text": "곽민재 연장 3시간" })), "error.read_busy");
        call(&app, way, json!({ "month": M, "anyway": true }));
        tx.send(()).unwrap();
        wait(&app);
        std::thread::sleep(std::time::Duration::from_millis(50));
        let kept: Option<String> = app.db().unwrap().query_row("SELECT max(draft) FROM ledgers", [], |r| r.get(0)).unwrap();
        assert_eq!(kept, None, "{way}");
    }
}

#[test]
fn matches_names_with_titles_and_without() {
    let app = company("ko");
    let over = item(&app, "overtime");
    let of = |said: &str, staff: Value| {
        let d = read(&app, "연장 3시간", json!([found(said, staff, over, json!(3), "연장 3시간")]));
        (d["rows"][0]["staff"].clone(), d["rows"][0]["fix"].clone())
    };
    for said in ["곽민재", "곽 민재", "곽민재 님", "곽민재씨", "곽민재 선임님", "개발팀 곽민재 선임", "@곽민재", "곽민재(개발)", "곽민재 과장님"] {
        assert_eq!(of(said, json!(null)), (json!(3), json!(null)), "{said}");
    }
    assert_eq!(of("민재", json!(3)), (json!(3), json!(null)));
    assert_eq!(of("민재", json!(null)), (json!(null), json!("누구인지 골라 주세요")));
    assert_eq!(row(&app, 0)["candidates"], json!([3]));
    assert_eq!(of("총무", json!(3)), (json!(3), json!("이 사람이 맞나요?")));
    call(&app, "staff.save", json!({ "name": "곽민재", "number": "E100", "joined": "2026-01-01" }));
    assert_eq!(of("곽민재", json!(3)), (json!(null), json!("같은 이름이 2명 있어요. 누구인지 골라 주세요")));
    assert_eq!(row(&app, 0)["candidates"], json!([3, 7]));
    call(&app, "staff.save", json!({ "name": "Emma Clark", "joined": "2026-01-01" }));
    call(&app, "staff.save", json!({ "name": "田中 美咲", "joined": "2026-01-01" }));
    for (said, id) in [("Ms. Emma Clark", 8), ("emma", 8), ("田中美咲さん", 9), ("田中さん", 9)] {
        assert_eq!(of(said, json!(id)), (json!(id), json!(null)), "{said}");
    }
    call(&app, "staff.save", json!({ "name": "추가람", "joined": "2020-01-01", "left": "2026-10-31" }));
    assert_eq!(of("추가람", json!(null)).1, "이달 대장에 없는 직원이에요");
}

// ---------- the table to check ----------

#[test]
fn judges_rows_against_what_the_ledger_holds_now() {
    let app = company("ko");
    let d = table(&app, "이름\t연장근로\t상여\n곽민재\t8\t\n표건우\t5\t100,000원\n합계\t13\t100,000");
    assert_eq!((states(&d), &d["by"]), (vec!["new".to_string(), "new".into(), "new".into()], &json!("table")));
    put(&app, M, 3, "overtime", json!(8));
    put(&app, M, 5, "overtime", json!(2));
    let d = draft(&app);
    assert_eq!(states(&d), ["same", "change", "new"]);
    assert_eq!((&d["rows"][1]["was"], &d["rows"][1]["on"], &d["counts"]["on"]), (&json!(2), &json!(false), &json!(1)));
    let id = d["rows"][1]["id"].clone();
    set(&app, &id, json!({ "on": true })).unwrap();
    call(&app, "draft.apply", json!({ "month": M }));
    let value = |staff| sheet(&app, M).line(staff).unwrap().cell(item(&app, "overtime")).unwrap().value;
    assert_eq!((value(5), draft(&app)), (Some(500), Value::Null));
    call(&app, "undo", json!({ "month": M }));
    assert_eq!(value(5), Some(200));
    // What the person turned on stays on, now to be added.
    set(&app, &id, json!({ "how": "add" })).unwrap();
    call(&app, "draft.apply", json!({ "month": M }));
    assert_eq!(value(5), Some(700));
}

#[test]
fn applies_all_or_nothing_and_adds_up_rows_made_the_same() {
    let app = company("ko");
    let over = item(&app, "overtime");
    let d = table(&app, "이름,연장\n곽민재,8\n하윤슬,3");
    let id = d["rows"][1]["id"].clone();
    set(&app, &id, json!({ "staff": 3 })).unwrap();
    let to = draft(&app)["to"].clone();
    assert_eq!(call(&app, "draft.apply", json!({ "month": M }))["to"], to);
    assert_eq!(sheet(&app, M).line(3).unwrap().cell(over).unwrap().value, Some(1100));
    call(&app, "undo", json!({ "month": M }));
    let before = net(&app);
    set(&app, &id, json!({ "value": 295 })).unwrap();
    assert_eq!(fails(&app, "draft.apply", json!({ "month": M })), "bad.hours");
    assert_eq!(net(&app), before);
    for r in draft(&app)["rows"].as_array().unwrap() {
        set(&app, &r["id"], json!({ "on": false })).unwrap();
    }
    assert_eq!(fails(&app, "draft.apply", json!({ "month": M })), "error.nothing_on");
    assert_eq!(set(&app, &id, json!({ "value": 301 })), Err("bad.hours".into()));
    assert_eq!(set(&app, &json!("x"), json!({ "value": 1 })), Err("error.no_row".into()));
    set(&app, &id, json!({ "value": "7:30" })).unwrap();
    assert_eq!(row(&app, 1)["value"], 7.5);
    call(&app, "draft.clear", json!({ "month": M }));
    assert_eq!(draft(&app), Value::Null);
    assert_eq!(set(&app, &id, json!({ "value": 1 })), Err("error.no_draft".into()));
}

#[test]
fn finds_the_columns_of_a_table() {
    let app = company("ko");
    let id = |code: &str| item(&app, code).to_string();
    let d = table(&app, "성명;평일 야근;야간;휴일 특근;휴일근로 8시간 초과;연차수당;포상금;경조금;전화\n곽민재;7시간 30분;7:30;8h;2;1.5일;50만;3;010-1234-5678");
    let uses: Vec<&str> = d["columns"].as_array().unwrap().iter().map(|c| c["as"].as_str().unwrap()).collect();
    assert_eq!(uses, ["name", &id("overtime"), &id("night"), &id("holiday"), &id("holiday_over"), &id("leave"), &id("bonus"), ""]);
    assert_eq!(values(&d), [json!(7.5), json!(7.5), json!(8), json!(2), json!(1.5), json!(500_000)]);
    assert_eq!(d["unread"], json!(["경조금", "전화"]));
    assert!(!app.db().unwrap().query_row("SELECT draft FROM ledgers WHERE month = '2026-12'", [], |r| r.get::<_, String>(0)).unwrap().contains("010-1234"));
    call(&app, "draft.columns", json!({ "month": M, "as": { "1": "", "2": id("overtime"), "3": id("overtime"), "8": id("bonus") } }));
    let d = draft(&app);
    assert_eq!(values(&d), [json!(15.5), json!(2), json!(1.5), json!(500_000)]);
    assert_eq!(d["unread"], json!(["평일 야근", "경조금", "전화"]));
}

#[test]
fn moves_the_name_to_the_column_that_was_chosen() {
    let app = company("ko");
    let over = item(&app, "overtime").to_string();
    // The screen sends every column, so the old one still says it is the name.
    for (text, to, other) in [("이름,연장,별명\n곽민재,8,하윤슬", 2, 0), ("별명,연장,이름\n하윤슬,8,곽민재", 0, 2)] {
        table(&app, text);
        call(&app, "draft.columns", json!({ "month": M, "as": { "1": over, "0": "name", "2": "name" } }));
        let d = draft(&app);
        assert_eq!((&d["columns"][to]["as"], &d["columns"][other]["as"]), (&json!("name"), &json!("")), "{text}");
        assert_eq!(d["rows"][0]["staff"], 2);
    }
}

#[test]
fn lets_a_person_say_the_columns_of_a_file() {
    let app = company("ko");
    let file = |name: &str, bytes: &[u8]| json!({ "month": M, "name": name, "data": base64::engine::general_purpose::STANDARD.encode(bytes) });
    let (csv, _, _) = encoding_rs::EUC_KR.encode("담당,이달,비고\n곽민재,8,\"a,\n\"\"b\"\"\"\n모르는이,2,\n표건우,여덟쯤,");
    assert_eq!(call(&app, "read", file("a.csv", &csv))["started"], false);
    let d = draft(&app);
    assert_eq!((&d["nothing"], &d["rows"], &d["columns"][0]["sample"]), (&json!(false), &json!([]), &json!("곽민재")));
    assert_eq!(d["columns"][2]["sample"], "a,\n\"b\"");
    call(&app, "draft.columns", json!({ "month": M, "as": { "0": "name", "1": item(&app, "overtime").to_string() } }));
    let d = draft(&app);
    assert_eq!(states(&d), ["new", "fix", "fix"]);
    assert_eq!((&d["rows"][1]["fix"], &d["rows"][2]["fix"]), (&json!("누구인지 골라 주세요"), &json!("몇 시간인지 적어 주세요")));
    // Without headers the first line is about someone too.
    call(&app, "read", file("b.csv", "곽민재,8\n하윤슬,2".as_bytes()));
    call(&app, "draft.columns", json!({ "month": M, "as": { "0": "name", "1": item(&app, "overtime").to_string() } }));
    assert_eq!(values(&draft(&app)), [json!(8), json!(2)]);
    assert_eq!(fails(&app, "read", file("a.xlsx", b"PK")), "bad.file_kind");
    assert_eq!(fails(&app, "read", file("a.csv", b" \n")), "bad.file_empty");
}

#[test]
fn stops_before_what_is_too_long() {
    let app = company("ko");
    let read = |text: String| fails(&app, "read", json!({ "month": M, "text": text }));
    assert_eq!(read("가".repeat(4_007)), r#"bad.text_long|{"n":7}"#);
    assert_eq!(read(format!("이름\t연장\n{}", "곽민재\t1\n".repeat(1_002))), r#"bad.rows_long|{"n":2}"#);
    assert_eq!(read("a".repeat(2 * 1024 * 1024 + 1_025)), r#"bad.file_big|{"n":2}"#);
    assert_eq!(read(" ".into()), "bad.text_empty");
    assert_eq!(table(&app, &format!("이름\t연장\n{}", "곽민재\t0.25\n".repeat(1_000)))["rows"][0]["value"], 250);
    call(&app, "ledger.close", json!({ "month": M, "anyway": true }));
    assert_eq!(draft(&app), Value::Null);
    assert_eq!(read("이름\t연장\n곽민재\t1".into()), "error.closed");
}

#[test]
fn reads_numbers_as_people_write_them() {
    let of = |s: &str, k| read_value(s, k);
    for (s, n) in [("8", 800), ("7.5", 750), ("7,5", 750), ("7:30", 750), ("7시간 30분", 750), ("7시간30분", 750), ("90분", 150), ("7h30", 750), ("7時間30分", 750), ("2 hours", 200), ("두 시간 반", 250), ("0:20", 33)] {
        assert_eq!(of(s, Kind::Hours), Some(n), "{s}");
    }
    for s in ["8쯤", "약 8시간", "3일", "", "3시간 5시간", "8시"] {
        assert_eq!(of(s, Kind::Hours), None, "{s}");
    }
    for (s, n) in [("500,000", 500_000), ("500,000원", 500_000), ("₩500,000", 500_000), ("50만 원", 500_000), ("1만 5천원", 15_000), ("3만 5000원", 35_000), ("오십만 원", 500_000), ("삼만오천원", 35_000), ("500.000", 500_000), ("1억 2천만", 120_000_000), ("-20,000", -20_000)] {
        assert_eq!(of(s, Kind::Once), Some(n * 100), "{s}");
    }
    assert_eq!((of("1.5일", Kind::Days), of("하루", Kind::Days), of("반차", Kind::Days)), (Some(150), Some(100), Some(50)));
    assert_eq!(lengths(&numbers("12월 9일 3시간, 16일 5시간")), [300, 500]);
    assert_eq!(numbers("경조금 2만 원은 50만 3시간").iter().map(|x| x.n).collect::<Vec<_>>(), [2_000_000, 50_000_000, 300]);
    for s in ["2026-12-24", "2026.12.24", "2026. 12. 24.", "2026/12/24", "20261224", "2026년 12월 24일", "2026-12-24 00:00:00"] {
        assert_eq!(read_day(s, "ko").as_deref(), Some("2026-12-24"), "{s}");
    }
    assert_eq!((read_day("03/04/2026", "en").as_deref(), read_day("03/04/2026", "fr").as_deref(), read_day("03/04/2026", "ko")), (Some("2026-03-04"), Some("2026-04-03"), None));
}

// ---------- the list of employees ----------

fn people(app: &App) -> Value {
    call(app, "people", json!({}))["people"].clone()
}

fn roster(text: &str, more: Value) -> Value {
    let mut v = more;
    (v["text"], v["since"]) = (json!(text), json!(M));
    v
}

/// The file of `export`.
fn exported(app: &App) -> String {
    let v = call(app, "export", json!({ "what": "staff" }));
    std::fs::read_to_string(app.env().data.join(v["files"][0].as_str().unwrap())).unwrap()
}

#[test]
fn takes_its_own_file_back_as_the_same() {
    let app = company("ko");
    call(&app, "staff.save", json!({ "name": "=표시", "dept": "가, \"나\"", "title": "-", "joined": "2026-02-01", "left": "2026-12-15" }));
    let text = exported(&app);
    assert!(text.contains("'=표시"));
    let r = call(&app, "roster.read", roster(&text, json!({})));
    assert_eq!((&r["counts"], &r["unread"]), (&json!({ "new": 0, "change": 0, "same": 7, "fix": 0 }), &json!([])), "{r}");
    assert_eq!(fails(&app, "roster.apply", roster(&text, json!({}))), "error.roster_nothing");
    let text = text.replace("3300000", "3400000");
    let r = call(&app, "roster.read", roster(&text, json!({})));
    let of = |name: &str| r["rows"].as_array().unwrap().iter().find(|x| x["name"] == name).unwrap()["changes"].clone();
    assert_eq!(of("곽민재"), json!([{ "name": "기본급", "from": "3,300,000원", "to": "3,400,000원" }]));
    assert_eq!(call(&app, "roster.apply", roster(&text, json!({}))), json!({ "added": 0, "changed": 1 }));
    let t = people(&app)[2]["terms"].clone();
    assert_eq!((t[0]["amounts"]["1"].clone(), t[1]["amounts"]["1"].clone(), t[1]["pension_base"].clone()), (json!(3_300_000), json!(3_400_000), json!(3_300_000)));
}

#[test]
fn adds_and_changes_people_and_leaves_out_what_to_correct() {
    let app = company("ko");
    let text = "성명\t사원번호\t소속\t직위\t입사일자\t월급\t식대\t이메일\t주민등록번호\n\
        도라온\tE010\t영업팀\t사원\t2026.12.01\t2,500,000원\t20만\ta@b.kr\t900101-1234567\n\
        곽민재\t\t\t책임\t\t\t\t\t\n\
        나새봄\tE011\t\t\t언젠가\t100\t\t\t\n\
        마루한\t\t\t\t2026-12-01\t많이\t\t\t\n\
        도라온\tE010\t\t\t2026-12-01\t\t\t\t\n\
        한소을\tE012\t기획팀\t\t2026-11-03\t\t\t\t\n합계\t\t\t\t\t2500100\t\t\t";
    let r = call(&app, "roster.read", roster(text, json!({})));
    assert_eq!(r["counts"], json!({ "new": 2, "change": 1, "same": 0, "fix": 3 }));
    assert_eq!((&r["unread"], &r["money"]), (&json!(["이메일", "주민등록번호"]), &json!(true)));
    assert_eq!(r["columns"].as_array().unwrap().len(), 7);
    assert!(!r.to_string().contains("900101") && !r.to_string().contains("a@b"));
    let fix = |n: usize| r["rows"][n]["fix"].as_str().unwrap_or_default().to_string();
    assert_eq!((fix(2), fix(3), fix(4)), ("입사일을 2026-12-24처럼 적어 주세요".into(), "금액은 0원에서 10억 원 사이의 원 단위로 적어 주세요.".into(), "1번째 줄과 같은 직원이에요".into()));
    assert_eq!(call(&app, "roster.apply", roster(text, json!({}))), json!({ "added": 2, "changed": 1 }));
    let p = people(&app);
    assert_eq!((&p[2]["title"], &p[2]["dept"], &p[2]["number"]), (&json!("책임"), &json!("개발팀"), &json!("E003")));
    assert_eq!((&p[6]["base"], &p[6]["status"], &p[7]["status"]), (&json!(2_500_000), &json!("here"), &json!("no_terms")));
}

#[test]
fn finds_people_by_number_then_day_then_name() {
    let app = company("ko");
    call(&app, "staff.save", json!({ "name": "곽민재", "number": "E100", "joined": "2026-01-01" }));
    let who = |line: &str| {
        let r = call(&app, "roster.read", roster(&format!("이름,사번,입사일\n{line}"), json!({})));
        (r["rows"][0]["staff"].clone(), r["rows"][0]["state"].clone())
    };
    assert_eq!(who("곽민재,E100,"), (json!(7), json!("same")));
    assert_eq!(who("곽민재,,2026-01-01"), (json!(7), json!("same")));
    assert_eq!(who("곽민재,,"), (json!(null), json!("fix")));
    assert_eq!(who("하 윤슬,,"), (json!(2), json!("change")));
    assert_eq!(who("하윤슬,E002,"), (json!(2), json!("same")));
    // Another number and another first day: somebody else.
    assert_eq!(who("하윤슬,E200,2026-12-01"), (json!(null), json!("new")));
}

#[test]
fn uses_a_yearly_salary_only_when_told() {
    let app = company("ko");
    let text = "이름,입사일,연봉\n도라온,2026-12-01,\"40,000,000\"";
    let r = call(&app, "roster.read", roster(text, json!({})));
    assert_eq!((&r["has_yearly"], &r["yearly"], &r["money"]), (&json!(true), &json!(false), &json!(false)));
    let on = roster(text, json!({ "yearly": true }));
    let r = call(&app, "roster.read", on.clone());
    assert_eq!((&r["yearly"], &r["money"]), (&json!(true), &json!(true)));
    call(&app, "roster.apply", on);
    assert_eq!(people(&app)[6]["base"], 3_333_334);
    let r = call(&app, "roster.read", roster("이름,입사일,연봉(만원)\n도라온,2026-12-01,4800", json!({ "yearly": true })));
    assert_eq!(r["rows"][0]["changes"][0]["to"], "4,000,000원");
}

#[test]
fn checks_families_and_lets_a_person_choose_columns() {
    let app = company("ko");
    let r = call(&app, "roster.read", roster("이름,부양가족 수,8~20세 자녀 수,6세 이하 자녀 수\n하윤슬,2,2,0\n곽민재,3명,1,1\n여은설,1,0,0", json!({})));
    assert_eq!(states(&r), ["fix", "change", "same"]);
    let r = call(&app, "roster.read", roster("누구,얼마,이름\n하윤슬,3700000,x", json!({ "as": { "0": "name", "1": "1" } })));
    assert_eq!((&r["rows"][0]["state"], &r["unread"]), (&json!("change"), &json!(["이름"])));
    assert_eq!(fails(&app, "roster.read", roster("안녕하세요", json!({}))), "bad.not_table");
    let bad = json!({ "text": "이름\n하윤슬", "since": "언제" });
    assert_eq!(fails(&app, "roster.read", bad), "bad.since");
}

#[test]
fn knows_headers_of_other_languages() {
    let app = company("en");
    for heads in ["Name,Employee ID,Department,Hire Date,Base Salary", "氏名,社員番号,部署,入社日,基本給", "姓名,工号,部门,入职日期,基本工资", "Nombre,Matrícula,Departamento,Fecha de ingreso,Salario base", "Nom,Matricule,Service,Date d'embauche,Salaire de base", "Nome,Matrícula,Departamento,Data de admissão,Salário base"] {
        let r = call(&app, "roster.read", roster(&format!("{heads}\nZoe,9,QA,2026-12-01,2500000"), json!({})));
        let uses: Vec<&str> = r["columns"].as_array().unwrap().iter().map(|c| c["as"].as_str().unwrap()).collect();
        assert_eq!(uses, ["name", "number", "dept", "joined", "1"], "{heads}");
    }
}
