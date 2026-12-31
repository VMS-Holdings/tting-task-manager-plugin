use crate::app::This;
use crate::util::Ctx;
use plugin_kit::mcp::Server;
use plugin_kit::rpc::Fault;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, LANGS};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

fn open(lang: &str) -> Arc<App> {
    App::test(This, env!("CARGO_MANIFEST_DIR"), lang)
}

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn error(app: &App, method: &str, args: Value) -> String {
    match app.call(method, &args) {
        Err(Fault(_, key)) => key,
        Ok(v) => panic!("{method} went through: {v}"),
    }
}

fn list(v: &Value) -> &Vec<Value> {
    v.as_array().unwrap_or_else(|| panic!("no list: {v}"))
}

fn find<'a>(all: &'a Value, key: &str, value: impl Into<Value>) -> &'a Value {
    let value = value.into();
    list(all).iter().find(|r| r[key] == value).unwrap_or_else(|| panic!("no {key} {value} in {all}"))
}

fn sample(app: &App) -> i64 {
    call(app, "sample.load", json!({}))["id"].as_i64().unwrap()
}

fn tally(app: &App, m: i64) -> Value {
    call(app, "check", json!({ "meeting": m }))["tally"].clone()
}

/// Members with a vote, needed, sure, most, open.
fn numbers(app: &App, m: i64) -> [i64; 5] {
    let t = tally(app, m);
    ["voters", "need", "sure", "most", "open"].map(|k| t[k].as_i64().unwrap_or(-1))
}

fn member(app: &App, m: i64, no: &str) -> i64 {
    find(&call(app, "members.list", json!({ "meeting": m }))["rows"], "no", no)["id"].as_i64().unwrap()
}

/// The proxy a member gave, or the line of the attendance list with this name.
fn proxy(app: &App, m: i64, no: &str) -> i64 {
    find(&call(app, "records.list", json!({ "meeting": m }))["proxies"], "principal_no", no)["id"].as_i64().unwrap()
}

fn attend(app: &App, m: i64, name: &str) -> i64 {
    find(&call(app, "records.list", json!({ "meeting": m }))["attends"], "name", name)["id"].as_i64().unwrap()
}

fn review(app: &App, m: i64, target: &str, id: i64) -> Value {
    let all = call(app, "check", json!({ "meeting": m }))["reviews"].take();
    list(&all).iter().find(|r| r["target"] == target && r["id"] == id).unwrap_or_else(|| panic!("no review of {target} {id} in {all}")).clone()
}

fn reasons(r: &Value) -> Vec<&str> {
    list(&r["reasons"]).iter().filter_map(Value::as_str).collect()
}

fn choice<'a>(r: &'a Value, code: &str) -> &'a Value {
    find(&r["choices"], "code", code)
}

fn decide(app: &App, m: i64, target: &str, id: i64, more: Value) -> Value {
    let mut args = json!({ "meeting": m, "target": target, "id": id, "seen": review(app, m, target, id)["seen"] });
    for (k, v) in more.as_object().unwrap() {
        args[k] = v.clone();
    }
    call(app, "decide", args)
}

fn names(app: &App) -> Vec<String> {
    app.t("sample.members", &[]).split('|').map(|s| s.trim().to_string()).collect()
}

/// Settles everything of the sample the way its story goes: nine are present.
fn settle(app: &App, m: i64) {
    let n = names(app);
    decide(app, m, "proxy", proxy(app, m, "002"), json!({ "choice": "direct" }));
    decide(app, m, "attend", attend(app, m, &n[3]), json!({ "choice": "person", "member": member(app, m, "004") }));
    decide(app, m, "attend", attend(app, m, &n[12]), json!({ "choice": "guest" }));
    decide(app, m, "proxy", proxy(app, m, "007"), json!({ "choice": "accept" }));
    for no in ["008", "010"] {
        // The holder has one already by now, so that is settled by itself or has to be refused.
        let of = proxy(app, m, no);
        if list(&call(app, "check", json!({ "meeting": m }))["reviews"]).iter().any(|r| r["target"] == "proxy" && r["id"] == of) {
            decide(app, m, "proxy", of, json!({ "choice": "reject" }));
        }
    }
    decide(app, m, "proxy", proxy(app, m, "011"), json!({ "choice": "accept", "memo": "seen on paper" }));
}

fn meeting(app: &App, kind: &str) -> i64 {
    let row = json!({ "kind": kind, "name": "M", "date": "2026-03-21", "time": "14:00", "base_date": "2026-03-01", "notice_date": "2026-03-10", "chair": "A1" });
    call(app, "meeting.save", row)["id"].as_i64().unwrap()
}

fn add(app: &App, m: i64, what: &str, rows: Value) -> Value {
    call(app, "import.save", json!({ "what": what, "meeting": m, "mode": "add", "rows": rows }))
}

/// Members A1 to An with numbers 1 to n.
fn roster(app: &App, m: i64, n: usize) {
    add(app, m, "member", (1..=n).map(|i| json!({ "no": i.to_string(), "name": format!("A{i}"), "joined": "2020-01-01" })).collect());
}

fn come(app: &App, m: i64, n: impl IntoIterator<Item = usize>) {
    add(app, m, "attend", n.into_iter().map(|i| json!({ "name": format!("A{i}"), "no": i.to_string() })).collect());
}

// ---------- the sample ----------
#[test]
fn counts_the_sample_as_its_story_says() {
    for lang in LANGS {
        let app = open(lang);
        let m = sample(&app);
        assert_eq!(numbers(&app, m), [12, 7, 5, 10, 7], "{lang}");
        let t = tally(&app, m);
        assert_eq!((&t["direct"], &t["proxy"], &t["state"]), (&json!(3), &json!(2), &json!("open")));
        decide(&app, m, "proxy", proxy(&app, m, "002"), json!({ "choice": "direct" }));
        assert_eq!(numbers(&app, m), [12, 7, 6, 10, 6], "{lang}");
        let app = open(lang);
        let m = sample(&app);
        settle(&app, m);
        assert_eq!(numbers(&app, m), [12, 7, 9, 9, 0], "{lang}");
        let t = tally(&app, m);
        assert_eq!((&t["direct"], &t["proxy"], &t["state"]), (&json!(5), &json!(4), &json!("met")));
        assert_eq!(call(&app, "sample.load", json!({})), json!({ "added": false, "id": m }));
    }
}

#[test]
fn another_base_date_changes_who_votes() {
    let app = open("ko");
    let m = sample(&app);
    call(&app, "meeting.save", json!({ "id": m, "base_date": "2026-03-10" }));
    assert_eq!(numbers(&app, m), [13, 7, 6, 11, 6]);
    call(&app, "meeting.save", json!({ "id": m, "base_date": null }));
    let t = tally(&app, m);
    assert_eq!((&t["ready"], &t["why"], &t["need"]), (&json!(false), &json!("base"), &Value::Null));
}

#[test]
fn a_member_who_holds_one_proxy_cannot_take_another() {
    let app = open("ko");
    let m = sample(&app);
    decide(&app, m, "proxy", proxy(&app, m, "002"), json!({ "choice": "proxy" }));
    let r = review(&app, m, "proxy", proxy(&app, m, "011"));
    let accept = choice(&r, "accept");
    assert_eq!(accept["blocked"], "holder_full");
    assert_eq!(accept["blocked_by"], names(&app)[2].as_str());
    let args = json!({ "meeting": m, "target": "proxy", "id": r["id"], "choice": "accept", "memo": "x", "seen": r["seen"] });
    assert_eq!(error(&app, "decide", args), "error.choice");
}

#[test]
fn items_come_out_as_voted() {
    let app = open("ko");
    let m = sample(&app);
    let results = |app: &App| -> Vec<String> { list(&call(app, "agenda.list", json!({ "meeting": m }))["items"]).iter().map(|i| i["result"].as_str().unwrap().into()).collect() };
    assert_eq!(results(&app), ["report", "open", "open", "open", "open"]);
    settle(&app, m);
    assert_eq!(results(&app), ["report", "pass", "pass", "fail", "pass"]);
    let items = call(&app, "agenda.list", json!({ "meeting": m }))["items"].take();
    let got: Vec<[&Value; 2]> = list(&items).iter().skip(1).map(|i| [&i["present"], &i["need"]]).collect();
    assert_eq!(json!(got), json!([[9, 5], [9, 6], [9, 5], [8, 5]]));
    // More votes than people.
    let second = &items[1];
    assert_eq!(error(&app, "row.save", json!({ "what": "item", "meeting": m, "id": second["id"], "row": { "yes": 9, "no_": 1, "abstain": 0 } })), "error.votes_over");
    let saved = call(&app, "row.save", json!({ "what": "item", "meeting": m, "id": second["id"], "row": { "yes": 4, "no_": 4, "abstain": 1 } }));
    assert_eq!(results(&app)[1], "fail");
    call(&app, "undo", json!({ "undo": saved["undo"] }));
    assert_eq!(results(&app)[1], "pass");
}

#[test]
fn the_board_of_the_sample_is_signed() {
    let app = open("en");
    sample(&app);
    let state = call(&app, "state", json!({}));
    let board = find(&state["meetings"], "kind", "board");
    assert_eq!((&board["status"], &board["signed"]), (&json!("signed"), &json!({ "n": 3, "of": 3 })));
    let of = board["id"].as_i64().unwrap();
    // Five vote: the auditor came and does not count.
    assert_eq!(numbers(&app, of), [5, 3, 3, 3, 0]);
    let attends = call(&app, "records.list", json!({ "meeting": of }))["attends"].take();
    assert_eq!(list(&attends).iter().filter(|a| a["state"] == "auditor").count(), 1);
    let item = call(&app, "agenda.list", json!({ "meeting": of }))["items"][0].take();
    assert_eq!((&item["present"], &item["need"], &item["result"]), (&json!(3), &json!(2), &json!("pass")));
    assert_eq!(state["sample"], true);
    assert_eq!(call(&app, "sample.clear", json!({}))["n"], 2);
    assert_eq!(list(&call(&app, "state", json!({}))["meetings"]).len(), 0);
}

// ---------- counting ----------
#[test]
fn nobody_counts_twice() {
    let app = open("en");
    let m = meeting(&app, "regular");
    roster(&app, m, 5);
    come(&app, m, [1, 1, 2]);
    // A2 came and gave a proxy: one of both, whichever.
    add(&app, m, "proxy", json!([{ "principal": "A2", "principal_no": "2", "holder": "A1", "relation": "member", "paper": true, "given_date": "2026-03-20" }]));
    let [voters, _, sure, most, open] = numbers(&app, m);
    assert_eq!((voters, sure, most, open), (5, 1, 2, 1));
    assert_eq!(reasons(&review(&app, m, "proxy", proxy(&app, m, "2"))), ["also_direct"]);
    decide(&app, m, "proxy", proxy(&app, m, "2"), json!({ "choice": "proxy" }));
    assert_eq!(numbers(&app, m), [5, 3, 2, 2, 0]);
    let people = call(&app, "check", json!({ "meeting": m }))["people"].take();
    assert_eq!(list(&people).len(), 2);
}

#[test]
fn needs_more_than_half_and_exact_shares() {
    let rule = |v: Value| crate::rules::Rule::read(&v).unwrap();
    let half = rule(json!({ "t": "majority" }));
    let two = rule(json!({ "t": "fraction", "a": 2, "b": 3 }));
    assert_eq!([1, 2, 9, 10, 12, 13].map(|n| half.need(n).unwrap()), [1, 2, 5, 6, 7, 7]);
    assert_eq!([1, 3, 9, 10].map(|n| two.need(n).unwrap()), [1, 2, 6, 7]);
    assert_eq!(half.need(0), None);
    assert!(crate::rules::Rule::read(&json!({ "t": "fraction", "a": 3, "b": 2 })).is_err());
    assert!(crate::rules::Rule::read(&json!({ "t": "fraction", "a": 1, "b": 0 })).is_err());
}

#[test]
fn an_even_split_and_a_board_without_an_auditor() {
    let app = open("en");
    let m = meeting(&app, "board");
    let seat = |i: usize, role: &str| json!({ "no": i.to_string(), "name": format!("A{i}"), "role": role });
    add(&app, m, "member", json!([seat(1, "chair"), seat(2, "director"), seat(3, "director"), seat(4, "director")]));
    assert_eq!(error(&app, "row.save", json!({ "what": "member", "meeting": m, "row": { "name": "A9" } })), "error.role");
    come(&app, m, [1, 2]);
    let t = tally(&app, m);
    assert_eq!((&t["voters"], &t["need"], &t["sure"], &t["state"]), (&json!(4), &json!(3), &json!(2), &json!("unmet")));
    come(&app, m, [3, 4]);
    call(&app, "row.save", json!({ "what": "item", "meeting": m, "row": { "title": "T", "kind": "vote", "yes": 2, "no_": 2, "abstain": 0 } }));
    let item = call(&app, "agenda.list", json!({ "meeting": m }))["items"][0].take();
    assert_eq!((&item["need"], &item["result"]), (&json!(3), &json!("fail")));
}

#[test]
fn proxies_are_held_against_the_rules() {
    let app = open("en");
    let m = meeting(&app, "regular");
    roster(&app, m, 9);
    come(&app, m, [1, 2]);
    let p = |who: usize, holder: &str, more: Value| {
        let mut row = json!({ "principal": format!("A{who}"), "principal_no": who.to_string(), "holder": holder, "relation": "member", "paper": true, "given_date": "2026-03-20", "given_time": "10:00" });
        for (k, v) in more.as_object().unwrap() {
            row[k] = v.clone();
        }
        row
    };
    add(&app, m, "proxy", json!([p(3, "A3", json!({})), p(4, "A1", json!({ "given_date": "2026-03-21", "given_time": "14:30" })), p(5, "A8", json!({})), p(6, "A2", json!({ "revoked": true })), p(99, "A2", json!({}))]));
    let why = |no: &str| review(&app, m, "proxy", proxy(&app, m, no));
    assert!(reasons(&why("3")).contains(&"self"));
    assert!(reasons(&why("4")).contains(&"late"));
    assert!(reasons(&why("5")).contains(&"holder_absent"));
    let late = why("4");
    assert_eq!(choice(&late, "accept")["memo"], true);
    assert_eq!(error(&app, "decide", json!({ "meeting": m, "target": "proxy", "id": late["id"], "choice": "accept", "memo": " ", "seen": late["seen"] })), "error.memo");
    assert!(reasons(&why("99")).contains(&"principal_unknown"));
    let records = call(&app, "records.list", json!({ "meeting": m }))["proxies"].take();
    assert_eq!(find(&records, "principal_no", "6")["state"], "revoked");
    assert_eq!(numbers(&app, m)[2], 2);
    // Meetings of the board take no proxies.
    let b = meeting(&app, "board");
    add(&app, b, "member", json!([{ "no": "1", "name": "A1", "role": "chair" }, { "no": "2", "name": "A2", "role": "director" }]));
    come(&app, b, [1]);
    add(&app, b, "proxy", json!([p(2, "A1", json!({}))]));
    assert!(reasons(&review(&app, b, "proxy", proxy(&app, b, "2"))).contains(&"not_allowed"));
}

#[test]
fn a_decision_waits_for_what_was_seen() {
    let app = open("ko");
    let m = sample(&app);
    let of = proxy(&app, m, "011");
    let args = |seen: Value, memo: &str| json!({ "meeting": m, "target": "proxy", "id": of, "choice": "accept", "memo": memo, "seen": seen });
    let seen = review(&app, m, "proxy", of)["seen"].clone();
    assert_eq!(call(&app, "decide", args(json!("older"), "x")), json!({ "changed": true }));
    let done = call(&app, "decide", args(seen, "x"));
    assert_eq!(find(&call(&app, "check", json!({ "meeting": m }))["settled"], "id", of)["memo"], "x");
    call(&app, "undecide", json!({ "meeting": m, "target": "proxy", "id": of }));
    assert_eq!(numbers(&app, m), [12, 7, 5, 10, 7]);
    assert_eq!(error(&app, "undecide", json!({ "meeting": m, "target": "proxy", "id": of })), "error.gone");
    assert_eq!(error(&app, "undo", json!({ "undo": done["undo"] })), "error.undo_gone");
}

#[test]
fn notice_days() {
    let app = open("en");
    let m = meeting(&app, "regular");
    let code = |notice: Value| {
        call(&app, "meeting.save", json!({ "id": m, "notice_date": notice }));
        call(&app, "meeting.open", json!({ "id": m }))["notice"].clone()
    };
    let rules = call(&app, "rules.get", json!({}))["rules"].take();
    let days = rules["notice_days"].as_i64().unwrap();
    let day = |before: i64| json!(crate::dates::from_days(crate::dates::days("2026-03-21").unwrap() - before));
    assert_eq!(code(Value::Null)["code"], "none");
    assert_eq!(code(day(days + 2))["code"], "ok");
    assert_eq!(code(day(days))["code"], "edge");
    assert_eq!(code(day(days - 1))["code"], "short");
    assert_eq!(error(&app, "meeting.save", json!({ "id": m, "notice_date": "2026-03-22" })), "error.notice_late");
    assert_eq!(error(&app, "meeting.save", json!({ "id": m, "base_date": "2026-03-22" })), "error.base_late");
    assert_eq!(error(&app, "meeting.save", json!({ "id": m, "date": "2026-02-30" })), "error.date");
    roster(&app, m, 1);
    assert_eq!(error(&app, "meeting.save", json!({ "id": m, "kind": "board" })), "error.kind_fixed");
}

// ---------- accounts ----------
#[test]
fn compares_two_accounts() {
    let app = open("ko");
    let m = sample(&app);
    let diff = |app: &App| call(app, "accounts.list", json!({ "meeting": m }));
    let all = diff(&app);
    let codes = |v: &Value| -> Vec<String> { list(&v["diff"]).iter().filter(|d| d["code"] != "same").map(|d| format!("{} {} {}", d["code"].as_str().unwrap(), d["item"].as_str().unwrap(), d["change"])).collect() };
    let got = codes(&all);
    assert_eq!(got.len(), 2, "{got:?}");
    assert!(got.iter().any(|c| c.starts_with("changed 수선비 -50000")), "{got:?}");
    assert!(got.iter().any(|c| c.starts_with("added 통신비")), "{got:?}");
    let before = json!(find(&all["before"], "item", "임차료")["id"]);
    call(&app, "row.save", json!({ "what": "account", "meeting": m, "id": find(&all["after"], "item", "임차료")["id"], "row": { "item": "사무실 임차료" } }));
    let now = diff(&app);
    assert!(codes(&now).iter().any(|c| c.starts_with("gone 임차료")));
    let after = json!(find(&now["after"], "item", "사무실 임차료")["id"]);
    call(&app, "accounts.pair", json!({ "meeting": m, "after": after, "before": before }));
    let paired = diff(&app);
    assert!(!codes(&paired).iter().any(|c| c.starts_with("gone")));
    assert_eq!(find(&paired["diff"], "item", "사무실 임차료")["was_item"], "임차료");
}

// ---------- reading ----------
#[test]
fn reads_days_as_they_are_written() {
    let how = |lang: &'static str| crate::dates::How { lang, today: "2026-12-31", year: None };
    let day = |s: &str, lang: &'static str| crate::dates::read(s, how(lang)).map(|x| x.0).unwrap_or_default();
    for s in ["2025-01-05", "2025.1.5", "2025. 1. 5.", "2025/01/05", "2025년 1월 5일", "20250105", "2025年1月5日", "２０２５．１．５"] {
        assert_eq!(day(s, "ko"), "2025-01-05", "{s}");
    }
    assert_eq!(day("05/01/2025", "fr"), "2025-01-05");
    assert_eq!(day("01/05/2025", "en"), "2025-01-05");
    for s in ["2025-02-30", "2025-13-01", "x", ""] {
        assert_eq!(day(s, "ko"), "", "{s}");
    }
}

#[test]
fn reads_amounts_as_they_are_written() {
    let read = |s: &str, unit: i64| crate::table::amount(&crate::table::Cell::text(s), unit);
    for (s, n) in [("1,200,000", 1_200_000), ("△50,000", -50_000), ("▲ 50,000", -50_000), ("(50,000)", -50_000), ("-1", -1), ("₩1,000원", 1000), ("-", 0), ("1.200.000", 1_200_000), ("１，０００", 1000)] {
        assert_eq!(read(s, 1), Some(n), "{s}");
    }
    assert_eq!(read("1,200.5", 1000), Some(1_200_500));
    for s in ["", "1,20", "12a", "1,200.5", "1e5"] {
        assert_eq!(read(s, 1), None, "{s}");
    }
}

fn read(app: &App, m: i64, what: &str, text: &str) -> Value {
    call(app, "import.read", json!({ "what": what, "meeting": m, "text": text }))
}

#[test]
fn reads_a_pasted_roster() {
    let app = open("ko");
    let m = meeting(&app, "regular");
    let text = "조합원 명부\n조합원번호\t이름\t가입일\t전화번호\t상태\n014\t서지호\t2025-01-05\t010-1234-5678\t완료\n015\t\t2025-02-30\t\t\n014\t남궁민\t3월 2일\t\t탈퇴\n";
    let got = read(&app, m, "member", text);
    assert_eq!(got["skipped"], json!(["전화번호"]));
    assert_eq!(got["columns"], json!([{ "head": "조합원번호", "as": "no" }, { "head": "이름", "as": "name" }, { "head": "가입일", "as": "joined" }, { "head": "상태", "as": "status" }]));
    let rows = list(&got["rows"]);
    assert_eq!((rows[0]["row"]["joined"].as_str(), &rows[0]["issues"]), (Some("2025-01-05"), &json!([])));
    assert!(!got.to_string().contains("1234"), "phones stay out");
    for issue in ["no_name", "bad_date"] {
        assert!(list(&rows[1]["issues"]).contains(&json!(issue)), "{rows:?}");
    }
    for issue in ["no_double", "bad_date"] {
        assert!(list(&rows[2]["issues"]).contains(&json!(issue)), "{rows:?}");
    }
    assert_eq!(got["unread"], 2);
    // What a person chose for the columns holds.
    let again = call(&app, "import.read", json!({ "what": "member", "meeting": m, "text": text, "columns": ["no", "rep", "joined", ""] }));
    assert_eq!(again["rows"][0]["row"]["rep"], "서지호");
    let bare = read(&app, m, "member", "021\t가나다\t2024-02-03\n022\t라마바\t2024-02-04");
    assert_eq!((&bare["rows"][1]["row"]["no"], &bare["rows"][1]["row"]["name"], &bare["rows"][1]["row"]["joined"]), (&json!("022"), &json!("라마바"), &json!("2024-02-04")));
}

#[test]
fn reads_pasted_records() {
    let app = open("ko");
    let m = meeting(&app, "regular");
    let got = read(&app, m, "proxy", "맡긴 사람,대리인,자격,서면,낸 날\n가나다,라마바,동거 가족,있음,3/20\n사아자,차카타,아내,없음,2026-03-19");
    let rows = list(&got["rows"]);
    assert_eq!(rows[0]["row"]["relation"], "family", "{rows:?}");
    assert_eq!((&rows[0]["row"]["paper"], &rows[0]["row"]["given_date"]), (&json!(true), &json!("2026-03-20")));
    assert_eq!((&rows[1]["row"]["relation"], &rows[1]["row"]["memo"], &rows[1]["row"]["paper"]), (&json!("unknown"), &json!("아내"), &json!(false)));
    let got = read(&app, m, "attend", "가나다\n라마바\n");
    assert_eq!(list(&got["rows"]).len(), 2);
    assert_eq!(got["rows"][1]["row"]["name"], "라마바");
    let got = read(&app, m, "account", "(단위: 천원)\n[수입]\n회비 4,800\n사업 수입 12,600\n[비용]\n수선비 △1,150");
    assert_eq!(got["unit"], 1000, "{got}");
    let rows: Vec<String> = list(&got["rows"]).iter().map(|r| format!("{} {} {}", r["row"]["section"].as_str().unwrap(), r["row"]["item"].as_str().unwrap(), r["row"]["amount"])).collect();
    assert_eq!(rows, ["수입 회비 4800000", "수입 사업 수입 12600000", "비용 수선비 -1150000"]);
}

#[test]
fn marks_that_say_no_are_not_yes() {
    let app = open("ko");
    let m = meeting(&app, "regular");
    let text = "맡긴 사람\t대리인\t대리인 자격\t서면\t철회\n".to_string() + &["X\tX", "x\t", "×\t×", "Ｘ\t-", "O\tO", "○\t", "△\t", "\t?"].map(|x| format!("강바\t김가\t조합원\t{x}\n")).concat();
    let got = read(&app, m, "proxy", &text);
    let rows: Vec<Value> = list(&got["rows"]).iter().map(|r| json!([r["row"]["paper"], r["row"]["revoked"], r["issues"]])).collect();
    let no = json!([false, false, []]);
    assert_eq!(rows[..4], [no.clone(), no.clone(), no.clone(), no]);
    assert_eq!(rows[4..], [json!([true, true, []]), json!([true, false, []]), json!([false, false, ["unsure_paper"]]), json!([false, false, ["unsure_revoked"]])]);
}

#[test]
fn who_did_not_come_is_not_counted_silently() {
    let app = open("ko");
    let m = meeting(&app, "regular");
    let brief = |got: &Value| -> Vec<Value> { list(&got["rows"]).iter().map(|r| json!([r["row"]["how"], r["issues"], r["row"]["memo"]])).collect() };
    let hows = ["직접", "", "O", "대신", "대리로", "불참", "결석", "서면결의", "온라인"];
    let got = read(&app, m, "attend", &("이름\t온 방식\n".to_string() + &hows.map(|h| format!("가나다\t{h}\n")).concat()));
    let (direct, proxy) = (json!(["direct", [], ""]), json!(["proxy", [], ""]));
    assert_eq!(brief(&got)[..5], [direct.clone(), direct.clone(), direct.clone(), proxy.clone(), proxy]);
    assert_eq!(brief(&got)[5..7], [json!(["direct", ["absent"], ""]), json!(["direct", ["absent"], ""])]);
    assert_eq!(brief(&got)[7..], [json!(["direct", ["unsure_how"], "서면결의"]), json!(["direct", ["unsure_how"], "온라인"])]);
    let unsigned = json!(["direct", ["no_sign"], ""]);
    for (head, first) in [("번호\t이름\t서명", "1\t"), ("이름\t서명", "")] {
        let got = read(&app, m, "attend", &(head.to_string() + "\n" + &["O", "서지호", "", "X", "불참"].map(|s| format!("{first}가나다\t{s}\n")).concat()));
        assert_eq!(brief(&got), [direct.clone(), direct.clone(), unsigned.clone(), unsigned.clone(), json!(["direct", ["absent"], ""])], "{head}: {got}");
    }
    // The kind of attendance may stand in the column for the seat.
    let got = read(&app, m, "attend", "이름\t구분\n가나다\t불참\n가나다\t대리\n가나다\t배석");
    assert_eq!(brief(&got), [json!(["direct", ["absent"], ""]), json!(["proxy", [], ""]), direct]);
    assert_eq!(got["rows"][2]["row"]["role"], "guest");
}

#[test]
fn a_status_that_is_not_known_is_looked_at() {
    let app = open("ko");
    let m = meeting(&app, "regular");
    let got = read(&app, m, "member", "번호\t이름\t상태\n1\t가나다\t완료\n2\t라마바\t휴면\n3\t사아자\t자격정지\n4\t차카타\t");
    let issues: Vec<&Value> = list(&got["rows"]).iter().map(|r| &r["issues"]).collect();
    assert_eq!(issues, [&json!([]), &json!(["unsure_status"]), &json!(["unsure_status"]), &json!([])]);
}

#[test]
fn reads_lists_without_columns() {
    let app = open("ko");
    let m = meeting(&app, "regular");
    let names = |text: &str| -> Vec<String> { list(&read(&app, m, "attend", text)["rows"]).iter().map(|r| r["row"]["name"].as_str().unwrap().into()).collect() };
    assert_eq!(names("가나다, 라마바, 사아자"), ["가나다", "라마바", "사아자"]);
    assert_eq!(names("가나다, 라마바, 사아자\n차카타"), ["가나다", "라마바", "사아자", "차카타"]);
    assert_eq!(names("가나다,직접\n라마바,대리"), ["가나다", "라마바"]);
    assert_eq!(names("Ana Lopez\nBo Kim"), ["Ana Lopez", "Bo Kim"]);
    let got = read(&app, m, "member", "014 서지호 2025-01-05\n015 남궁민 2025-01-06");
    assert_eq!((&got["rows"][1]["row"]["no"], &got["rows"][1]["row"]["name"], &got["rows"][1]["row"]["joined"]), (&json!("015"), &json!("남궁민"), &json!("2025-01-06")));
    let got = read(&app, m, "member", "014번 서지호 님 2025-01-05 가입\n남궁민");
    assert_eq!(got["rows"][0]["issues"], json!(["no_name"]), "a line that was not split: {got}");
    let got = read(&app, m, "proxy", "가나다 -> 라마바\n사아자 → 차카타");
    assert_eq!((&got["rows"][1]["row"]["principal"], &got["rows"][1]["row"]["holder"]), (&json!("사아자"), &json!("차카타")));
    let money = |text: &str| -> Vec<String> { list(&read(&app, m, "account", text)["rows"]).iter().map(|r| format!("{}|{}|{}", r["row"]["section"].as_str().unwrap(), r["row"]["item"].as_str().unwrap(), r["row"]["amount"])).collect() };
    assert_eq!(money("구분,항목,금액\n수입,회비,4800000\n비용,임차료,-2400"), ["수입|회비|4800000", "비용|임차료|-2400"]);
    assert_eq!(money("구분,항목,금액\n수입,회비,4,800,000\n비용,임차료,2,400"), ["수입|회비|4800000", "비용|임차료|2400"]);
    assert_eq!(money("회비,\"4,800,000\"\n임차료,\"2,400\""), ["|회비|4800000", "|임차료|2400"]);
}

fn bytes(app: &App, made: &Value) -> Vec<u8> {
    std::fs::read(app.env().data.join(made["file"].as_str().unwrap())).unwrap()
}

fn encoded(data: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(data)
}

#[test]
fn templates_and_exports_read_back() {
    for lang in LANGS {
        let app = open(lang);
        let m = sample(&app);
        for what in ["member", "proxy", "attend", "account"] {
            let made = call(&app, "template", json!({ "what": what, "meeting": m }));
            let got = call(&app, "import.read", json!({ "what": what, "meeting": m, "name": made["name"], "data": encoded(&bytes(&app, &made)) }));
            let read: Vec<&Value> = list(&got["columns"]).iter().map(|c| &c["as"]).collect();
            // Whether someone signed is read from the lists of others only.
            let own: Vec<&Value> = list(&got["fields"]).iter().filter(|f| **f != "sign").collect();
            assert_eq!(read, own, "{lang} {what}");
            assert_eq!(list(&got["rows"]).len(), 0);
        }
        let made = call(&app, "export", json!({ "what": "members", "meeting": m }));
        let got = call(&app, "import.read", json!({ "what": "member", "meeting": m, "name": "a.xlsx", "data": encoded(&bytes(&app, &made)) }));
        let rows = list(&got["rows"]);
        assert_eq!((rows.len(), &got["unread"]), (13, &json!(0)), "{lang}: {got}");
        assert!(rows.iter().all(|r| r["known"] == true));
        assert_eq!((&rows[11]["row"]["kind"], &rows[0]["row"]["joined"]), (&json!("group"), &json!("2018-01-10")));
    }
}

#[test]
fn reads_old_encodings_and_says_why_not() {
    let app = open("ko");
    let m = meeting(&app, "regular");
    let read = |name: &str, data: &[u8]| app.call("import.read", &json!({ "what": "member", "meeting": m, "name": name, "data": encoded(data) }));
    // `번호,이름` and `1,가나` in CP949.
    let old = [&[0xB9, 0xF8, 0xC8, 0xA3, b',', 0xC0, 0xCC, 0xB8, 0xA7, b'\n', b'1', b','][..], &[0xB0, 0xA1, 0xB3, 0xAA]].concat();
    assert_eq!(read("a.csv", &old).unwrap()["rows"][0]["row"]["name"], "가나");
    let ole = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
    let why = |r: Result<Value, Fault>| r.unwrap_err().1;
    assert_eq!(why(read("a.xlsx", &ole)), "error.file_locked");
    assert_eq!(why(read("a.xls", &ole)), "error.file_type");
    assert_eq!(why(read("a.pdf", b"%PDF-1.7")), "error.file_type");
    assert_eq!(why(read("a.xlsx", b"PK\x03\x04broken")), "error.file_broken");
    assert_eq!(why(read("a.csv", &vec![b'a'; 5 * 1024 * 1024 + 9])), "error.file_big");
    let many: String = (0..10_002).map(|i| format!("{i}\tN{i}\n")).collect();
    assert_eq!(error(&app, "import.read", json!({ "what": "member", "meeting": m, "text": many })), "error.too_many");
    assert_eq!(error(&app, "import.read", json!({ "what": "member", "meeting": m, "text": " " })), "error.nothing");
}

// ---------- changing ----------
#[test]
fn a_change_made_meanwhile_is_not_overwritten() {
    let app = open("en");
    let m = meeting(&app, "regular");
    roster(&app, m, 3);
    let row = call(&app, "members.list", json!({ "meeting": m, "q": "A2" }))["rows"][0].take();
    let save = |v: Value, rep: &str| call(&app, "row.save", json!({ "what": "member", "meeting": m, "id": row["id"], "v": v, "row": { "rep": rep } }));
    assert!(save(row["v"].clone(), "X")["undo"].is_string());
    let late = save(row["v"].clone(), "Y");
    assert_eq!(late["conflict"]["now"]["rep"], "X");
    assert!(save(Value::Null, "Y")["undo"].is_string());
    let gone = call(&app, "rows.remove", json!({ "what": "member", "meeting": m, "ids": [row["id"]] }));
    assert_eq!(save(json!(1), "Z"), json!({ "conflict": { "now": null } }));
    assert_eq!(call(&app, "undo", json!({ "undo": gone["undo"] }))["n"], 1);
    assert_eq!(call(&app, "members.list", json!({ "meeting": m, "q": "A2" }))["rows"][0]["rep"], "Y");
    assert_eq!(error(&app, "undo", json!({ "undo": gone["undo"] })), "error.undo_gone");
    // Undoing would throw away what was written after it.
    let first = save(Value::Null, "Q")["undo"].take();
    save(Value::Null, "R");
    assert_eq!(error(&app, "undo", json!({ "undo": first })), "error.undo_gone");
    let old = call(&app, "meeting.open", json!({ "id": m }))["meeting"]["v"].clone();
    call(&app, "meeting.save", json!({ "id": m, "v": old, "place": "Here" }));
    assert_eq!(call(&app, "meeting.save", json!({ "id": m, "v": old, "place": "There" }))["conflict"]["now"]["place"], "Here");
}

#[test]
fn replacing_a_roster_keeps_who_is_in_both() {
    let app = open("ko");
    let m = sample(&app);
    decide(&app, m, "proxy", proxy(&app, m, "002"), json!({ "choice": "direct" }));
    let (keep, before) = (member(&app, m, "002"), numbers(&app, m));
    let rows = call(&app, "members.list", json!({ "meeting": m }))["rows"].take();
    let done = call(&app, "import.save", json!({ "what": "member", "meeting": m, "mode": "replace", "rows": list(&rows)[..12] }));
    assert_eq!(member(&app, m, "002"), keep);
    assert_eq!(call(&app, "members.list", json!({ "meeting": m }))["all"], 12);
    call(&app, "undo", json!({ "undo": done["undo"] }));
    assert_eq!(call(&app, "members.list", json!({ "meeting": m }))["all"], 13);
    assert_eq!(numbers(&app, m), before);
}

#[test]
fn people_with_one_name_and_no_number_stay_as_many() {
    let app = open("ko");
    let m = meeting(&app, "regular");
    let rows = json!([{ "name": "박지훈" }, { "name": "박지훈" }, { "name": "김가" }]);
    let all = || call(&app, "members.list", json!({ "meeting": m }))["all"].clone();
    for mode in ["replace", "replace", "replace", "add"] {
        call(&app, "import.save", json!({ "what": "member", "meeting": m, "mode": mode, "rows": rows }));
        assert_eq!(all(), 3, "{mode}");
    }
    let done = call(&app, "import.save", json!({ "what": "member", "meeting": m, "mode": "replace", "rows": [{ "name": "박지훈" }] }));
    assert_eq!(all(), 1);
    call(&app, "undo", json!({ "undo": done["undo"] }));
    assert_eq!(all(), 3);
}

#[test]
fn what_was_settled_does_not_pass_to_another_person_with_the_number() {
    for mode in ["replace", "add"] {
        let app = open("ko");
        let m = meeting(&app, "regular");
        let three = |third: &str| json!([{ "no": "001", "name": "가나다" }, { "no": "002", "name": "라마바" }, { "no": "003", "name": third }]);
        add(&app, m, "member", three("박다온"));
        add(&app, m, "attend", json!([{ "name": "이바다", "no": "003" }, { "name": "사아자", "no": "002" }]));
        for (name, no) in [("이바다", "003"), ("사아자", "002")] {
            decide(&app, m, "attend", attend(&app, m, name), json!({ "choice": "person", "member": member(&app, m, no) }));
        }
        let direct = || tally(&app, m)["direct"].clone();
        assert_eq!(direct(), 2);
        let done = call(&app, "import.save", json!({ "what": "member", "meeting": m, "mode": mode, "rows": three("장길산") }));
        assert_eq!(direct(), 1, "{mode}");
        let open: Vec<Value> = list(&call(&app, "check", json!({ "meeting": m }))["reviews"]).iter().map(|r| r["name"].clone()).collect();
        assert_eq!(open, ["이바다"], "{mode}");
        call(&app, "undo", json!({ "undo": done["undo"] }));
        assert_eq!(direct(), 2, "{mode}");
    }
}

/// Takes the settled sample up to the point where its minutes can be final.
fn ready(app: &App, m: i64) {
    settle(app, m);
    let pool = call(app, "sign.get", json!({ "meeting": m }))["pool"].take();
    let need = call(app, "sign.get", json!({ "meeting": m }))["need"].as_u64().unwrap() as usize - 1;
    let ids: Vec<&Value> = list(&pool).iter().take(need).map(|p| &p["id"]).collect();
    call(app, "sign.pick", json!({ "meeting": m, "members": ids }));
    let paras = call(app, "minutes.get", json!({ "meeting": m }))["paras"].take();
    for p in list(&paras).iter().filter(|p| p["blank"] == true) {
        call(app, "minutes.skip", json!({ "meeting": m, "key": p["key"], "on": true }));
    }
    for kind in ["quorum", "sign"] {
        call(app, "confirm", json!({ "meeting": m, "kind": kind, "by": "Q" }));
    }
}

#[test]
fn final_minutes_stay_until_reopened() {
    let app = open("ko");
    let m = sample(&app);
    assert_eq!(error(&app, "finalize", json!({ "meeting": m, "failed": false })), "error.not_ready");
    ready(&app, m);
    let desk = call(&app, "sign.get", json!({ "meeting": m }));
    assert_eq!((&desk["todo"], &desk["can_final"]), (&json!([]), &json!(true)));
    let last = call(&app, "row.save", json!({ "what": "member", "meeting": m, "row": { "name": "New", "joined": "2026-03-11" } }));
    assert_eq!(call(&app, "sign.get", json!({ "meeting": m }))["quorum"]["stale"], false, "who has no vote changes no number");
    call(&app, "finalize", json!({ "meeting": m, "failed": false }));
    let text = call(&app, "minutes.get", json!({ "meeting": m }));
    assert_eq!(text["draft"], false);
    for (method, args) in [
        ("row.save", json!({ "what": "member", "row": { "name": "Z" } })),
        ("rows.remove", json!({ "what": "member", "ids": [1] })),
        ("import.save", json!({ "what": "member", "rows": [{ "name": "Z" }] })),
        ("minutes.save", json!({ "key": "clerk", "text": "x" })),
        ("confirm", json!({ "kind": "sign", "by": "Q" })),
        ("items.defaults", json!({})),
        ("sign.pick", json!({ "members": [] })),
    ] {
        let mut args = args;
        args["meeting"] = json!(m);
        assert_eq!(error(&app, method, args), "error.final", "{method}");
    }
    assert_eq!(error(&app, "undo", json!({ "undo": last["undo"] })), "error.final");
    assert_eq!(error(&app, "meeting.save", json!({ "id": m, "place": "x" })), "error.final");
    let signers = call(&app, "sign.get", json!({ "meeting": m }))["signers"].take();
    for s in list(&signers) {
        call(&app, "sign.mark", json!({ "meeting": m, "id": s["id"], "on": true, "date": "2026-03-22" }));
    }
    assert_eq!(find(&call(&app, "state", json!({}))["meetings"], "id", m)["status"], "signed");
    call(&app, "reopen", json!({ "meeting": m }));
    let desk = call(&app, "sign.get", json!({ "meeting": m }));
    assert_eq!((&desk["final"], &desk["quorum"]["ok"]), (&json!(false), &json!(false)));
    assert!(list(&desk["signers"]).iter().all(|s| s["signed"] == false));
    assert_eq!(call(&app, "minutes.get", json!({ "meeting": m }))["draft"], true);
    call(&app, "undo", json!({ "undo": last["undo"] }));
}

#[test]
fn a_confirmation_goes_stale_with_its_numbers() {
    let app = open("ko");
    let m = sample(&app);
    ready(&app, m);
    let id = call(&app, "agenda.list", json!({ "meeting": m }))["items"][1]["id"].clone();
    call(&app, "row.save", json!({ "what": "item", "meeting": m, "id": id, "row": { "yes": 7, "no_": 2 } }));
    let desk = call(&app, "sign.get", json!({ "meeting": m }));
    assert_eq!((&desk["quorum"]["ok"], &desk["quorum"]["stale"], &desk["sign"]["ok"]), (&json!(false), &json!(true), &json!(true)));
    assert_eq!(desk["can_final"], false);
}

#[test]
fn a_meeting_that_failed_can_be_closed() {
    let app = open("en");
    let m = meeting(&app, "regular");
    roster(&app, m, 5);
    come(&app, m, [1, 2]);
    for kind in ["quorum", "sign"] {
        call(&app, "confirm", json!({ "meeting": m, "kind": kind, "by": "Q" }));
    }
    let paras = call(&app, "minutes.get", json!({ "meeting": m }))["paras"].take();
    for p in list(&paras).iter().filter(|p| p["blank"] == true) {
        call(&app, "minutes.skip", json!({ "meeting": m, "key": p["key"], "on": true }));
    }
    let desk = call(&app, "sign.get", json!({ "meeting": m }));
    assert_eq!((&desk["can_final"], &desk["can_fail"]), (&json!(false), &json!(true)), "{desk}");
    call(&app, "finalize", json!({ "meeting": m, "failed": true }));
    assert_eq!(call(&app, "meeting.open", json!({ "id": m }))["meeting"]["failed"], true);
}

// ---------- the minutes ----------
#[test]
fn minutes_do_not_say_met_before_all_is_settled() {
    for lang in LANGS {
        let app = open(lang);
        let m = sample(&app);
        let text = |public: bool| call(&app, "minutes.get", json!({ "meeting": m, "public": public }))["text"].as_str().unwrap().to_string();
        // The words of the opening between its names and numbers.
        let vars = ["voters", "present", "need", "chair", "time"].map(|k| (k, "@".to_string()));
        let met = app.t("doc.open_met", &vars);
        let met = met.split('@').max_by_key(|p| p.len()).unwrap().trim().to_string();
        let before = text(false);
        assert!(!before.contains(&met) && before.contains(&app.t("doc.open_wait", &[])), "{lang}: {before}");
        assert!(before.contains(app.t("doc.draft_mark", &[]).trim()));
        settle(&app, m);
        let after = text(false);
        assert!(after.contains(&met), "{lang}: {after}");
        // Sample notes and reasons go through the notes of the person, so the names of members are what must not be there.
        let public = text(true);
        for name in names(&app).iter().chain(&app.t("sample.helpers", &[]).split('|').map(|s| s.trim().to_string()).collect::<Vec<_>>()) {
            assert!(!public.contains(name.as_str()), "{lang}: {name} in {public}");
        }
        assert!(after.contains(&names(&app)[0]));
        assert!(!public.contains(&app.t("sample.memo", &[])), "{lang}: what was said is not published");
    }
}

#[test]
fn paragraphs_can_be_written_skipped_and_taken_back() {
    let app = open("ko");
    let m = sample(&app);
    let get = |app: &App| call(app, "minutes.get", json!({ "meeting": m }));
    let clerk = |app: &App| find(&get(app)["paras"], "key", "clerk").clone();
    let first = clerk(&app);
    let saved = call(&app, "minutes.save", json!({ "meeting": m, "key": "clerk", "text": "서기를 정했다." }));
    assert_eq!((&clerk(&app)["text"], &clerk(&app)["by"]), (&json!("서기를 정했다."), &json!("user")));
    call(&app, "undo", json!({ "undo": saved["undo"] }));
    assert_eq!(clerk(&app), first);
    assert_eq!(error(&app, "minutes.save", json!({ "meeting": m, "key": "present", "text": "x" })), "error.auto");
    let own = call(&app, "minutes.add", json!({ "meeting": m, "after": "clerk", "text": "덧붙임" }));
    let keys: Vec<String> = list(&get(&app)["paras"]).iter().map(|p| p["key"].as_str().unwrap().into()).collect();
    let at = keys.iter().position(|k| k == "clerk").unwrap();
    assert_eq!(keys[at + 1], own["key"].as_str().unwrap());
    call(&app, "minutes.skip", json!({ "meeting": m, "key": own["key"], "on": true }));
    assert_eq!(list(&get(&app)["paras"]).len(), keys.len() - 1);
    let blanks = get(&app)["blanks"].as_i64().unwrap();
    call(&app, "minutes.skip", json!({ "meeting": m, "key": "close", "on": true }));
    assert_eq!(get(&app)["blanks"].as_i64().unwrap(), blanks - 1);
}

#[test]
fn exports_open_again() {
    let app = open("ko");
    let m = sample(&app);
    settle(&app, m);
    for what in ["members", "review", "results"] {
        let made = call(&app, "export", json!({ "what": what, "meeting": m }));
        let crate::table::File::Book(book) = crate::table::file(&bytes(&app, &made), "a.xlsx", None, "ko").unwrap() else { panic!() };
        assert!(book.table.rows.len() > 5, "{what}");
        let all: Vec<&str> = book.table.rows.iter().flat_map(|r| &r.1).map(|c| c.text.as_str()).collect();
        assert!(all.contains(&names(&app)[1].as_str()) || what == "results", "{what}: {all:?}");
        if what == "results" {
            assert!(book.sheets.len() >= 4, "{:?}", book.sheets);
        }
    }
    for public in [false, true] {
        let made = call(&app, "export", json!({ "what": "minutes", "meeting": m, "public": public }));
        assert!(made["name"].as_str().unwrap().ends_with(".docx"));
        let text = crate::table::document(&bytes(&app, &made), "a.docx", "ko").unwrap();
        let shown = call(&app, "minutes.get", json!({ "meeting": m, "public": public }))["text"].take();
        assert_eq!(crate::util::squeeze(&text), crate::util::squeeze(shown.as_str().unwrap()));
        assert_eq!(text.contains(&names(&app)[1]), !public);
    }
    // A name cannot lead out of the folder, and is no formula.
    let odd = call(&app, "meeting.save", json!({ "kind": "regular", "name": "../=1+1/x", "date": "2026-03-21", "base_date": "2026-03-01" }))["id"].clone();
    let made = call(&app, "export", json!({ "what": "members", "meeting": odd }));
    assert!(!made["file"].as_str().unwrap().contains(".."), "{made}");
    bytes(&app, &made);
}

// ---------- the model ----------
/// Answers each question with what `answer` gives for its input.
fn model(app: &App, answer: impl Fn(&Value) -> Result<Value, String> + Send + Sync + 'static) {
    app.host.stand_in(move |method, p| {
        assert_eq!(method, "host.model_json");
        let input: Value = plugin_kit::serde_json::from_str(p["input"].as_str().unwrap()).unwrap();
        answer(&input).map(|v| json!({ "value": v }))
    });
}

const ARTICLES: &str = "제34조(정족수) 총회는 조합원 과반수의 출석으로 개의한다.\n제35조(특별의결) 정관 변경은 출석 조합원 3분의 2 이상의 찬성으로 의결한다.\n제36조(서명) 의사록에는 의장과 조합원 3명이 서명한다.\n제40조(회계) 회계연도는 1월 1일에 시작한다.";

#[test]
fn values_of_the_articles_need_their_sentence() {
    let app = open("ko");
    let one = |key: &str, quote: &str, more: Value| {
        let mut v = json!({ "key": key, "article": "제34조", "quote": quote, "majority": false, "a": null, "b": null, "of_all": false, "number": null, "words": [] });
        for (k, x) in more.as_object().unwrap() {
            v[k] = x.clone();
        }
        v
    };
    let found = json!({ "found": [
        one("quorum", "총회는 조합원 과반수의 출석으로 개의한다.", json!({ "majority": true })),
        one("special", "정관 변경은 출석 조합원 3분의 2 이상의 찬성으로 의결한다.", json!({ "a": 2, "b": 3 })),
        one("sign_members", "의사록에는 의장과 조합원 3명이 서명한다.", json!({ "number": 5 })),
        one("notice_days", "총회 7일 전까지 알린다.", json!({ "number": 7 })),
    ] });
    model(&app, move |_| Ok(found.clone()));
    let got = call(&app, "ai.rules", json!({ "text": ARTICLES }));
    let keys: Vec<&Value> = list(&got["found"]).iter().map(|f| &f["key"]).collect();
    assert_eq!(json!(keys), json!(["quorum", "special"]), "a number and a sentence that are not there are dropped");
    assert_eq!(got["found"][1]["value"], json!({ "t": "fraction", "a": 2, "b": 3, "of": "present" }));
    assert!(list(&got["missing"]).contains(&json!("notice_days")));
    model(&app, |_| Err("down".into()));
    let got = call(&app, "ai.rules", json!({ "text": ARTICLES }));
    assert_eq!((&got["by"], &got["failed_parts"]), (&json!("rules"), &json!(1)));
    assert_eq!(list(&got["clauses"]).len(), 3, "{got}");
    assert_eq!(error(&app, "ai.rules", json!({ "name": "a.pdf", "data": encoded(b"%PDF-1") })), "error.file_doc");
}

#[test]
fn notes_are_sorted_word_for_word() {
    let app = open("ko");
    let m = sample(&app);
    let items = call(&app, "agenda.list", json!({ "meeting": m }))["items"].take();
    let second = items[1]["id"].clone();
    let text = "2호 결산 승인\n감사가 결산서를 설명했다.\n찬성 8 반대 1\n점심은 식당에서 했다.";
    let id = second.clone();
    model(&app, move |_| Ok(json!({ "items": [{ "id": id, "lines": [2, 3, 77], "yes": 8, "no": 1, "abstain": 5, "quote": "찬성 8 반대 1" }, { "id": 9999, "lines": [4], "yes": null, "no": null, "abstain": null, "quote": "" }] })));
    let got = call(&app, "ai.notes", json!({ "meeting": m, "text": text }));
    let one = &got["items"][0];
    assert_eq!((&one["id"], &one["memo"]), (&second, &json!("감사가 결산서를 설명했다.\n찬성 8 반대 1")));
    assert_eq!((&one["yes"], &one["no_"], &one["abstain"]), (&json!(8), &json!(1), &Value::Null), "a number the notes do not have");
    assert_eq!((list(&got["items"]).len(), &got["rest"]), (1, &json!("2호 결산 승인\n점심은 식당에서 했다.")));
    model(&app, |_| Err("down".into()));
    let got = call(&app, "ai.notes", json!({ "meeting": m, "text": text }));
    assert_eq!((&got["by"], &got["items"][0]["id"], &got["items"][0]["yes"], &got["items"][0]["no_"]), (&json!("rules"), &second, &json!(8), &json!(1)), "{got}");
}

#[test]
fn drafts_only_say_what_the_notes_do() {
    let app = open("ko");
    let m = sample(&app);
    let items = call(&app, "agenda.list", json!({ "meeting": m }))["items"].take();
    let id = items[1]["id"].as_i64().unwrap();
    call(&app, "items.fill", json!({ "meeting": m, "rows": [{ "id": id, "memo": "감사가 결산서를 설명했다.\n수선비가 줄어든 까닭을 물었다." }] }));
    let key = format!("item:{id}:talk");
    let talk = |app: &App| find(&call(app, "minutes.get", json!({ "meeting": m }))["paras"], "key", key.as_str()).clone();
    let third = names(&app)[2].clone();
    model(&app, move |_| {
        Ok(json!({ "sentences": [
            { "text": "감사가 결산서를 설명하였다.", "lines": [1] }, { "text": "수선비는 50,000원 줄었다.", "lines": [2] },
            { "text": format!("{third} 조합원이 물었다."), "lines": [2] }, { "text": "모두 찬성하였다.", "lines": [] },
        ] }))
    });
    let before = talk(&app);
    let got = call(&app, "ai.minutes", json!({ "meeting": m, "item": id }));
    assert_eq!((&got["by"], &got["stale"], &got["n"], &got["dropped"]), (&json!("model"), &json!(false), &json!(1), &json!(3)));
    call(&app, "undo", json!({ "undo": got["undo"] }));
    assert_eq!((&talk(&app)["text"], &talk(&app)["by"]), (&before["text"], &before["by"]));
    call(&app, "ai.minutes", json!({ "meeting": m, "item": id }));
    assert_eq!((&talk(&app)["text"], &talk(&app)["by"]), (&json!("감사가 결산서를 설명하였다."), &json!("ai")));
    assert!(call(&app, "sign.get", json!({ "meeting": m }))["todo"].to_string().contains("\"ai\""));
    call(&app, "minutes.approve", json!({ "meeting": m, "key": key }));
    assert_eq!(talk(&app)["by"], "user");
    // What a person wrote or read stays.
    assert_eq!(call(&app, "ai.minutes", json!({ "meeting": m, "item": id }))["n"], 0);
    call(&app, "minutes.reset", json!({ "meeting": m, "key": key }));
    // The notes change while the model thinks.
    let slow = app.clone();
    app.host.stand_in(move |_, _| {
        slow.call("items.fill", &json!({ "meeting": m, "rows": [{ "id": id, "memo": "다른 메모" }] })).unwrap();
        Ok(json!({ "value": { "sentences": [{ "text": "감사가 결산서를 설명하였다.", "lines": [1] }] } }))
    });
    let got = call(&app, "ai.minutes", json!({ "meeting": m, "item": id }));
    assert_eq!((&got["stale"], &got["n"], &got["undo"]), (&json!(true), &json!(0), &Value::Null));
    model(&app, |_| Err("down".into()));
    assert_eq!(call(&app, "ai.minutes", json!({ "meeting": m, "item": id }))["by"], "rules");
}

#[test]
fn split_rows_must_stand_in_their_line() {
    let app = open("ko");
    let m = meeting(&app, "regular");
    let row = |line: usize, no: &str, name: &str| json!({ "line": line, "no": no, "name": name, "kind": "", "rep": "", "contact": "", "joined": "", "left": "", "status": "", "role": "" });
    let rows = json!({ "rows": [row(1, "14", "서지호"), row(2, "15", "홍길순"), row(9, "16", "없는줄")] });
    let seen = Arc::new(AtomicUsize::new(0));
    let count = seen.clone();
    model(&app, move |input| {
        assert!(!input.to_string().contains("1234"), "phones do not go out");
        count.fetch_add(1, Ordering::Relaxed);
        Ok(rows.clone())
    });
    let args = json!({ "what": "member", "meeting": m, "text": "14번 서지호 님 010-1234-5678\n15번 남궁민 님\n끝" });
    let got = call(&app, "import.ai", args.clone());
    assert_eq!((&got["by"], seen.load(Ordering::Relaxed)), (&json!("model"), 1));
    let rows = list(&got["rows"]);
    assert_eq!((&rows[0]["row"]["name"], &rows[0]["issues"]), (&json!("서지호"), &json!([])), "{got}");
    assert_eq!((&rows[1]["row"]["name"], &rows[1]["issues"]), (&json!(""), &json!(["no_name"])), "a name that is not in the line");
    assert_eq!((rows.len(), &got["unread"]), (2, &json!(2)));
    // That someone came for another must not get lost when the model leaves it out.
    model(&app, |_| Ok(json!({ "rows": [{ "line": 1, "name": "최라온", "no": "", "how": "", "role": "", "memo": "" }, { "line": 2, "name": "서지호", "no": "", "how": "", "role": "", "memo": "" }] })));
    let came = call(&app, "import.ai", json!({ "what": "attend", "meeting": m, "text": "최라온은 조사랑 대신 왔음\n서지호 님" }));
    assert_eq!((&came["rows"][0]["issues"], &came["rows"][0]["row"]["memo"]), (&json!(["unsure_how"]), &json!("최라온은 조사랑 대신 왔음")));
    assert_eq!((&came["rows"][1]["issues"], &came["unread"]), (&json!([]), &json!(1)));
    model(&app, |_| Err("down".into()));
    let got = call(&app, "import.ai", args);
    assert_eq!((&got["by"], &got["failed"]), (&json!("rules"), &json!(true)));
}

#[test]
fn renamed_accounts_are_only_suggested() {
    let app = open("ko");
    let m = sample(&app);
    let all = call(&app, "accounts.list", json!({ "meeting": m }));
    call(&app, "row.save", json!({ "what": "account", "meeting": m, "id": find(&all["after"], "item", "임차료")["id"], "row": { "item": "사무실 임차료" } }));
    model(&app, |input| Ok(json!({ "pairs": [{ "before_id": input["before"][0]["id"], "after_id": input["after"][0]["id"] }, { "before_id": 999, "after_id": 1 }] })));
    let got = call(&app, "ai.pairs", json!({ "meeting": m }));
    assert_eq!((list(&got["pairs"]).len(), &got["pairs"][0]["before"]), (1, &json!("임차료")));
    assert!(call(&app, "accounts.list", json!({ "meeting": m }))["diff"].to_string().contains("\"gone\""));
}

// ---------- tools ----------
#[test]
fn declares_everything() {
    let app = open("ko");
    assert_eq!(app.problems(), Vec::<String>::new());
    let texts: Value = plugin_kit::serde_json::from_str(include_str!("../locales/ko.json")).unwrap();
    for key in texts["error"].as_object().unwrap().keys().filter(|k| !k.starts_with("file_") && !matches!(k.as_str(), "failed" | "retry")) {
        assert!(crate::tools::advised(key), "no advice for error.{key}");
    }
}

#[test]
fn gives_days_without_samples_and_names() {
    let app = open("en");
    sample(&app);
    let year = json!({ "from": "2026-01-01", "to": "2026-12-31" });
    assert_eq!(call(&app, "coop_meetings_dates", year.clone())["dates"], json!([]));
    let m = meeting(&app, "regular");
    let got = call(&app, "coop_meetings_dates", year);
    assert_eq!(got["dates"], json!([{ "id": m, "kind": "regular", "title": "M", "date": "2026-03-21", "time": "14:00", "place": "" }]));
    assert_eq!(got["result"]["more"], false);
    for (from, to) in [("2026-01-01", "2027-01-02"), ("2026-02-01", "2026-01-01"), ("x", "2026-01-01")] {
        assert!(app.call("coop_meetings_dates", &json!({ "from": from, "to": to })).is_err());
    }
}

#[test]
fn a_card_shows_what_a_decision_does() {
    let app = open("ko");
    let m = sample(&app);
    let args = json!({ "action": "decide", "meeting": m, "target": "proxy", "id": proxy(&app, m, "002"), "choice": "direct" });
    let card = app.card("coop_meetings_decide", &args, "ko").unwrap();
    let rows = card["rows"].to_string();
    assert!(rows.contains("5명에서 6명으로") && rows.contains(&names(&app)[1]), "{rows}");
    // Without the card, with another one, and from outside the app nothing happens.
    assert!(app.tool("coop_meetings_decide", &args, None, false).is_err());
    assert_eq!(Server(app.clone()).call("coop_meetings_decide", &args)["isError"], true);
    decide(&app, m, "attend", attend(&app, m, &names(&app)[12]), json!({ "choice": "guest" }));
    assert_eq!(numbers(&app, m)[2], 5);
    app.tool("coop_meetings_decide", &args, Some(&card["stamp"]), false).unwrap();
    assert_eq!(numbers(&app, m)[2], 6);
    let again = json!({ "action": "undecide", "meeting": m, "target": "proxy", "id": args["id"] });
    let card = app.card("coop_meetings_decide", &again, "en").unwrap();
    decide(&app, m, "attend", attend(&app, m, &names(&app)[3]), json!({ "choice": "person", "member": member(&app, m, "004") }));
    assert!(app.tool("coop_meetings_decide", &again, Some(&card["stamp"]), false).is_err(), "the count on the card is an old one");
}

#[test]
fn tools_do_the_work_of_the_screen() {
    let app = open("en");
    let run = |name: &str, args: Value| app.tool(name, &args, None, false).unwrap_or_else(|e| panic!("{name}: {e:?}"))["result"].take();
    let m = run("coop_meetings_edit", json!({ "action": "add", "meeting": { "kind": "regular", "name": "Spring", "date": "2026-03-21", "base_date": "2026-03-01", "chair": "A1" } }))["id"].as_i64().unwrap();
    let rows: Vec<Value> = (1..=3).map(|i| json!({ "no": i.to_string(), "name": format!("A{i}") })).collect();
    let added = run("coop_meetings_edit_member", json!({ "action": "add", "meeting": m, "rows": rows }));
    assert_eq!(added["n"], 3);
    run("coop_meetings_edit_attendance", json!({ "action": "add", "meeting": m, "rows": [{ "name": "A1" }, { "name": "A2" }] }));
    run("coop_meetings_agenda", json!({ "action": "add", "meeting": m, "item": { "title": "Budget", "kind": "vote" } }));
    let got = run("coop_meetings_get", json!({ "meeting": m }));
    assert_eq!((&got["tally"]["sure"], &got["items"][0]["title"]), (&json!(2), &json!("Budget")));
    assert_eq!(run("coop_meetings_roster", json!({ "meeting": m, "q": "a3" }))["total"], 1);
    assert_eq!(run("coop_meetings_check", json!({ "meeting": m, "part": "people" }))["totals"]["people"], 2);
    assert_eq!(list(&run("coop_meetings_list", json!({}))["meetings"]).len(), 1);
    run("coop_meetings_edit_minutes", json!({ "action": "save", "meeting": m, "key": "clerk", "text": "Noted." }));
    assert!(run("coop_meetings_minutes", json!({ "meeting": m }))["text"].as_str().unwrap().contains("Noted."));
    run("coop_meetings_edit_rules", json!({ "action": "change", "name": "Co-op", "rules": { "holder_max": 2 } }));
    let rules = run("coop_meetings_rules", json!({}));
    assert_eq!((&rules["name"], &rules["rules"]["holder_max"]), (&json!("Co-op"), &json!(2)));
    let made = app.tool("coop_meetings_export", &json!({ "what": "minutes", "meeting": m }), None, false).unwrap();
    assert_eq!(made["files"][0], made["result"]["file"]);
    app.tool("coop_meetings_export", &json!({ "what": "template", "list": "member" }), None, false).unwrap();
    // Refusals are for the assistant, not keys.
    for (name, args) in [
        ("coop_meetings_get", json!({ "meeting": 999 })),
        ("coop_meetings_edit_member", json!({ "action": "add", "meeting": m, "rows": [{ "name": "" }] })),
        ("coop_meetings_edit_minutes", json!({ "action": "finalize", "meeting": m })),
        ("coop_meetings_decide", json!({ "action": "decide", "meeting": m, "target": "proxy", "id": 5, "choice": "accept" })),
    ] {
        let said = app.card(name, &args, "en").and(app.tool(name, &args, None, false)).or_else(|_| app.tool(name, &args, None, false)).unwrap_err().1;
        assert!(!said.starts_with("error.") && said.len() > 20, "{name}: {said}");
    }
    let clear = json!({ "action": "delete", "id": m });
    let card = app.card("coop_meetings_edit", &clear, "en").unwrap();
    app.tool("coop_meetings_edit", &clear, Some(&card["stamp"]), false).unwrap();
    assert_eq!(list(&run("coop_meetings_list", json!({}))["meetings"]).len(), 0);
}

/// A tool as the assistant calls it: with its card approved when it has one.
fn use_tool(app: &App, name: &str, args: Value) -> Value {
    let stamp = app.card(name, &args, "en").ok().map(|c| c["stamp"].clone()).filter(|s| s != "");
    app.tool(name, &args, stamp.as_ref(), false).unwrap_or_else(|e| panic!("{name} {args}: {e:?}"))["result"].take()
}

fn refused(app: &App, name: &str, args: Value) -> String {
    let Err(Fault(_, said)) = app.tool(name, &args, None, false) else { panic!("{name} went through: {args}") };
    assert!(!said.starts_with("error."), "{said}");
    said
}

const LISTS: [(&str, &str, &str); 4] = [("coop_meetings_edit_member", "member", "contact"), ("coop_meetings_edit_proxy", "proxy", "memo"), ("coop_meetings_edit_attendance", "attend", "memo"), ("coop_meetings_edit_account", "account", "section")];

/// The four lists of a meeting as they are now.
fn lists(app: &App, m: i64) -> Value {
    let (mut records, accounts) = (call(app, "records.list", json!({ "meeting": m })), call(app, "accounts.list", json!({ "meeting": m })));
    json!({ "member": call(app, "members.list", json!({ "meeting": m }))["rows"], "proxy": records["proxies"].take(), "attend": records["attends"].take(), "account": accounts["before"] })
}

#[test]
fn each_list_has_its_own_tool() {
    let app = open("en");
    let m = meeting(&app, "regular");
    let rows = [json!({ "no": "1", "name": "A1" }), json!({ "principal": "A1", "holder": "A2" }), json!({ "name": "A1" }), json!({ "side": "before", "item": "Rent", "amount": 5 })];
    for ((tool, what, field), row) in LISTS.iter().zip(&rows) {
        use_tool(&app, tool, json!({ "action": "add", "meeting": m, "rows": [row, another(row)] }));
        let made = lists(&app, m)[what].clone();
        let (of, v) = (&made[0]["id"], &made[0]["v"]);
        use_tool(&app, tool, json!({ "action": "change", "meeting": m, "id": of, "v": v, "row": { *field: "x" } }));
        assert_eq!(find(&lists(&app, m)[what], "id", of.clone())[field], "x", "{tool}");
        assert!(refused(&app, tool, json!({ "action": "change", "meeting": m, "id": of, "v": v, "row": { *field: "y" } })).contains("changed since"), "{tool}");
        let full = lists(&app, m)[what].clone();
        let undo = use_tool(&app, tool, json!({ "action": "remove", "meeting": m, "ids": [of] }))["undo"].clone();
        assert_eq!(list(&lists(&app, m)[what]).len(), list(&full).len() - 1, "{tool}");
        use_tool(&app, "coop_meetings_undo", json!({ "action": "undo", "undo": undo }));
        assert_eq!(list(&lists(&app, m)[what]).len(), list(&full).len(), "{tool}");
    }
    let of = lists(&app, m)["proxy"][0]["id"].clone();
    use_tool(&app, "coop_meetings_edit_proxy", json!({ "action": "revoke", "meeting": m, "id": of, "on": "2026-03-20" }));
    assert_eq!(find(&lists(&app, m)["proxy"], "id", of)["revoked"], true);
}

/// A second row of the same kind.
fn another(row: &Value) -> Value {
    let mut out = row.clone();
    for (key, value) in [("no", "2"), ("name", "A2"), ("principal", "A3"), ("item", "Fees")] {
        if !out[key].is_null() {
            out[key] = json!(value);
        }
    }
    out
}

#[test]
fn an_id_of_another_kind_is_refused() {
    let app = open("en");
    let m = sample(&app);
    let before = lists(&app, m);
    let all: Vec<(&str, i64)> = LISTS.iter().map(|(_, what, _)| (*what, before[what][0]["id"].as_i64().unwrap())).collect();
    let item = call(&app, "agenda.list", json!({ "meeting": m }))["items"][0]["id"].as_i64().unwrap();
    for (tool, what, field) in LISTS {
        let own = all.iter().find(|x| x.0 == what).unwrap().1;
        for other in all.iter().filter(|x| x.0 != what).map(|x| x.1).chain([item, m, 99_999]) {
            refused(&app, tool, json!({ "action": "change", "meeting": m, "id": other, "row": { field: "x" } }));
            refused(&app, tool, json!({ "action": "remove", "meeting": m, "ids": [own, other] }));
        }
        refused(&app, tool, json!({ "action": "change", "meeting": m, "id": "x", "row": { field: "x" } }));
    }
    let (person, came) = (all[0].1, all[2].1);
    refused(&app, "coop_meetings_edit_proxy", json!({ "action": "revoke", "meeting": m, "id": came, "on": null }));
    refused(&app, "coop_meetings_edit_account", json!({ "action": "pair", "meeting": m, "after": person, "before": null }));
    refused(&app, "coop_meetings_edit_signer", json!({ "action": "pick", "meeting": m, "members": [came] }));
    assert_eq!(lists(&app, m), before);
}

#[test]
fn a_meeting_is_added_or_changed_never_both() {
    let app = open("en");
    let m = use_tool(&app, "coop_meetings_edit", json!({ "action": "add", "meeting": { "kind": "regular", "name": "Spring" } }))["id"].clone();
    let who = use_tool(&app, "coop_meetings_edit_member", json!({ "action": "add", "meeting": m, "rows": [{ "name": "A1" }] }));
    assert_eq!(who["n"], 1);
    let person = lists(&app, m.as_i64().unwrap())["member"][0]["id"].clone();
    use_tool(&app, "coop_meetings_edit", json!({ "action": "change", "id": m, "meeting": { "place": "Hall" } }));
    for args in [
        json!({ "action": "add", "id": m, "meeting": { "kind": "regular", "name": "Other" } }),
        json!({ "action": "add", "meeting": { "id": m, "kind": "regular", "name": "Other" } }),
        json!({ "action": "change", "meeting": { "kind": "regular", "name": "Other" } }),
        json!({ "action": "change", "id": 999, "meeting": { "kind": "regular", "name": "Other" } }),
        json!({ "action": "change", "id": person, "meeting": { "kind": "regular", "name": "Other" } }),
        json!({ "action": "delete", "id": person }),
    ] {
        refused(&app, "coop_meetings_edit", args);
    }
    let all = call(&app, "state", json!({}))["meetings"].take();
    assert_eq!((list(&all).len(), &all[0]["name"], &all[0]["place"]), (1, &json!("Spring"), &json!("Hall")));
}

#[test]
fn only_these_actions_show_a_card() {
    let asking: Vec<(&str, &str)> = crate::tools::EDITS.iter().flat_map(|e| e.acts.iter().filter(|a| a.asks).map(|a| (e.name, a.name))).collect();
    assert_eq!(
        asking,
        [
            ("coop_meetings_edit", "delete"),
            ("coop_meetings_sample", "clear"),
            ("coop_meetings_edit_member", "replace"),
            ("coop_meetings_decide", "decide"),
            ("coop_meetings_decide", "undecide"),
            ("coop_meetings_edit_minutes", "finalize"),
            ("coop_meetings_edit_minutes", "reopen"),
            ("coop_meetings_edit_signer", "mark"),
            ("coop_meetings_confirm", "confirm"),
        ]
    );
    let app = open("en");
    let m = use_tool(&app, "coop_meetings_sample", json!({ "action": "load" }))["id"].as_i64().unwrap();
    let new = json!({ "action": "replace", "meeting": m, "rows": [{ "name": "Z" }] });
    for (tool, args) in [("coop_meetings_edit", json!({ "action": "delete", "id": m })), ("coop_meetings_sample", json!({ "action": "clear" })), ("coop_meetings_edit_member", new.clone())] {
        assert!(refused(&app, tool, args).contains("approval"), "{tool}");
    }
    let old = app.card("coop_meetings_edit_member", &new, "en").unwrap();
    use_tool(&app, "coop_meetings_edit_member", json!({ "action": "add", "meeting": m, "rows": [{ "name": "Late" }] }));
    assert!(app.tool("coop_meetings_edit_member", &new, Some(&old["stamp"]), false).is_err(), "the roster is another one than on the card");
    let undo = use_tool(&app, "coop_meetings_edit_member", new)["undo"].clone();
    assert_eq!(list(&lists(&app, m)["member"]).len(), 1);
    use_tool(&app, "coop_meetings_undo", json!({ "action": "undo", "undo": undo }));
    let n = list(&lists(&app, m)["member"]).len();
    let other = meeting(&app, "regular");
    use_tool(&app, "coop_meetings_edit_member", json!({ "action": "copy", "meeting": other, "from": m }));
    assert_eq!(list(&lists(&app, other)["member"]).len(), n);
    use_tool(&app, "coop_meetings_sample", json!({ "action": "clear" }));
    assert_eq!(list(&call(&app, "state", json!({}))["meetings"]).len(), 1);
}

#[test]
fn tools_take_the_minutes_from_draft_to_signed_and_back() {
    let app = open("en");
    let m = sample(&app);
    let (minutes, signer, confirm) = ("coop_meetings_edit_minutes", "coop_meetings_edit_signer", "coop_meetings_confirm");
    let finalize = json!({ "action": "finalize", "meeting": m });
    let said = refused(&app, minutes, finalize.clone());
    for tool in ["coop_meetings_decide", signer, minutes, confirm] {
        assert!(said.contains(tool), "{tool}: {said}");
    }
    let said = refused(&app, confirm, json!({ "action": "confirm", "meeting": m, "kind": "quorum", "by": "Q" }));
    assert!(said.contains("coop_meetings_decide") && !said.contains(confirm), "{said}");
    settle(&app, m);
    let desk = call(&app, "sign.get", json!({ "meeting": m }));
    let ids: Vec<&Value> = list(&desk["pool"]).iter().take(desk["need"].as_u64().unwrap() as usize - 1).map(|p| &p["id"]).collect();
    use_tool(&app, signer, json!({ "action": "pick", "meeting": m, "members": ids }));
    let undo = use_tool(&app, minutes, json!({ "action": "save", "meeting": m, "key": "clerk", "text": "Written." }))["undo"].clone();
    use_tool(&app, "coop_meetings_undo", json!({ "action": "undo", "undo": undo }));
    let text = || call(&app, "minutes.get", json!({ "meeting": m }));
    assert!(!text()["text"].as_str().unwrap().contains("Written."));
    use_tool(&app, minutes, json!({ "action": "add", "meeting": m, "key": "clerk", "text": "Added." }));
    assert!(text()["text"].as_str().unwrap().contains("Added."));
    use_tool(&app, minutes, json!({ "action": "save", "meeting": m, "key": "clerk", "text": "Written." }));
    use_tool(&app, minutes, json!({ "action": "approve", "meeting": m, "key": "clerk" }));
    use_tool(&app, minutes, json!({ "action": "reset", "meeting": m, "key": "clerk" }));
    for p in list(&text()["paras"]).iter().filter(|p| p["blank"] == true) {
        use_tool(&app, minutes, json!({ "action": "skip", "meeting": m, "key": p["key"], "on": true }));
    }
    let nameless = json!({ "action": "confirm", "meeting": m, "kind": "sign", "by": " " });
    assert!(refused(&app, confirm, nameless).contains("Ask the user"));
    for kind in ["quorum", "sign"] {
        let args = json!({ "action": "confirm", "meeting": m, "kind": kind, "by": "Quinn" });
        assert!(app.card(confirm, &args, "en").unwrap()["rows"].to_string().contains("Quinn"));
        assert!(refused(&app, confirm, args.clone()).contains("approval"));
        use_tool(&app, confirm, args);
    }
    let mark = |id: &Value| json!({ "action": "mark", "meeting": m, "id": id, "on": true, "date": "2026-03-22" });
    assert!(refused(&app, signer, mark(&json!(1))).contains("once the minutes are final"));
    assert!(refused(&app, minutes, finalize.clone()).contains("approval"));
    assert!(refused(&app, minutes, json!({ "action": "finalize", "meeting": m, "failed": true })).contains("Leave it out"));
    use_tool(&app, minutes, finalize);
    for (tool, args) in [(minutes, json!({ "action": "save", "meeting": m, "key": "clerk", "text": "x" })), (signer, json!({ "action": "pick", "meeting": m, "members": ids }))] {
        assert!(refused(&app, tool, args).contains("`reopen` of coop_meetings_edit_minutes"));
    }
    let signers = call(&app, "sign.get", json!({ "meeting": m }))["signers"].take();
    for s in list(&signers) {
        assert!(refused(&app, signer, mark(&s["id"])).contains("approval"));
        use_tool(&app, signer, mark(&s["id"]));
    }
    let reopen = json!({ "action": "reopen", "meeting": m });
    let card = app.card(minutes, &reopen, "en").unwrap()["rows"].take();
    assert_eq!(find(&card, "label", "Signature records removed")["value"], list(&signers).len().to_string());
    assert_eq!(find(&card, "label", "Checks removed")["value"], "Quorum checked · Quinn\nSigning rules checked · Quinn");
    use_tool(&app, minutes, reopen);
    let desk = call(&app, "sign.get", json!({ "meeting": m }));
    assert_eq!((&desk["final"], &desk["quorum"]["ok"], &desk["sign"]["ok"]), (&json!(false), &json!(false), &json!(false)));
    assert!(list(&desk["signers"]).iter().all(|s| s["signed"] == false));
}

#[test]
fn every_text_the_server_says_is_there() {
    // Keys that wait for the next change of the texts.
    const TO_COME: [&str; 0] = [];
    let app = open("ko");
    let source: String = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src")).unwrap().flatten().filter(|f| f.file_name() != "tests.rs").map(|f| std::fs::read_to_string(f.path()).unwrap()).collect();
    let contract = app.contract();
    let methods: Vec<&str> = list(&contract["methods"]).iter().filter_map(Value::as_str).collect();
    let heads = ["doc", "sheet", "card", "sample", "defaults", "tally", "member", "record", "account", "item", "check", "error", "result", "reason", "choice"];
    for word in source.split('"').filter(|w| heads.iter().any(|h| w.strip_prefix(h).is_some_and(|r| r.starts_with('.') && r.len() > 1)) && w.bytes().all(|b| b.is_ascii_lowercase() || b"._".contains(&b)) && !w.ends_with('.')) {
        assert!(app.t(word, &[]) != word || TO_COME.contains(&word) || methods.contains(&word), "no text {word}");
    }
}

#[test]
fn the_widget_shows_the_next_meeting() {
    let app = open("ko");
    assert_eq!(call(&app, "widget", json!({}))["meeting"], Value::Null);
    let m = sample(&app);
    let w = call(&app, "widget", json!({}))["meeting"].take();
    assert_eq!((&w["id"], &w["sample"], &w["left"]["code"], &w["left"]["n"]), (&json!(m), &json!(true), &json!("review"), &json!(7)));
    let today = Ctx::new(&app, &app.db().unwrap()).unwrap().today;
    let own = call(&app, "meeting.save", json!({ "kind": "board", "name": "Own", "date": today }))["id"].clone();
    let w = call(&app, "widget", json!({}))["meeting"].take();
    assert_eq!((&w["id"], &w["days"]), (&own, &json!(0)));
}

/// `cargo test --release -- --ignored`
#[test]
#[ignore = "timing"]
fn ten_thousand_members_under_a_second() {
    let app = open("ko");
    let m = meeting(&app, "regular");
    let n = 10_000;
    roster(&app, m, n);
    come(&app, m, 1..=n / 2);
    add(&app, m, "proxy", (n / 2 + 1..=n).map(|i| json!({ "principal": format!("A{i}"), "principal_no": i.to_string(), "holder": format!("A{}", i - n / 2 + usize::from(i % 7 == 0)), "relation": "member", "paper": i % 5 != 0, "given_date": "2026-03-20" })).collect());
    for (method, args) in [("check", json!({ "meeting": m })), ("members.list", json!({ "meeting": m, "q": "A9" })), ("records.list", json!({ "meeting": m })), ("meeting.open", json!({ "id": m }))] {
        let began = std::time::Instant::now();
        let size = call(&app, method, args).to_string().len();
        let took = began.elapsed();
        eprintln!("{method}: {took:?}, {size} bytes");
        assert!(took.as_millis() < 1000, "{method}: {took:?}");
    }
}
