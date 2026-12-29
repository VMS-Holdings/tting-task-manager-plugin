use crate::app::{App, METHODS};
use crate::book::{Attrs, Book, Kind, Move, Org, Person, Ref, Set, Status};
use crate::day::{self, Day};
use crate::rpc::{Fault, NOT_FOUND, lock};
use crate::{edit, find_app_env, sample};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn d(s: &str) -> Day {
    day::read(s).unwrap()
}

fn org(id: i64, name: &str, parent: Option<i64>) -> Org {
    Org { id, name: name.into(), parent, about: String::new(), starts: None, ends: None, pos: id, batch: None, sample: false }
}

fn person(id: i64, name: &str, joined: &str, org: i64, lead: bool, rank: &str) -> Person {
    Person {
        id, name: name.into(), number: None, joined: d(joined), base: Attrs { org: Some(org), lead, rank: rank.into(), ..Attrs::default() },
        email: String::new(), phone: String::new(), probation: None, contract: None, memo: String::new(), labels: vec![], quote: String::new(),
        edited: false, batch: None, sample: false,
    }
}

fn mv(id: i64, person: i64, kind: Kind, date: &str, set: Set) -> Move {
    Move {
        id, batch: 1, person, kind, date: d(date), set, leave: "child".into(), until: None, reason: String::new(), title: String::new(),
        body: String::new(), labels: vec![], quote: String::new(), edited: false, canceled: false,
    }
}

fn book(people: Vec<Person>, moves: Vec<Move>) -> Book {
    let mut b = Book::default();
    (b.orgs, b.people, b.moves) = (vec![org(1, "Co", None), org(2, "Dev", Some(1)), org(3, "Design", Some(1)), org(4, "Web", Some(2))], people, moves);
    b.index();
    b
}

fn codes(b: &Book, fresh: &[Ref]) -> Vec<(&'static str, Ref)> {
    b.check(&HashSet::from_iter(fresh.iter().copied())).into_iter().map(|p| (p.code, p.by)).collect()
}

fn rank(r: &str) -> Set {
    Set { rank: Some(r.into()), ..Set::default() }
}

fn to(org: i64) -> Set {
    Set { org: Some(Some(org)), ..Set::default() }
}

#[test]
fn the_value_before_a_move_follows_what_is_put_in_or_taken_out() {
    let late = mv(1, 1, Kind::Change, "2026-04-29", rank("senior"));
    let mut b = book(vec![person(1, "Ana", "2024-08-20", 2, false, "junior")], vec![late.clone(), mv(2, 1, Kind::Change, "2026-03-01", rank("mid"))]);
    let p = b.people[0].clone();
    assert_eq!(b.attrs(&p, d("2026-04-28")).rank, "mid");
    assert_eq!(b.attrs(&p, d("2026-04-29")).rank, "senior");
    assert_eq!(b.around(&late).0.rank, "mid");
    b.moves[1].canceled = true;
    b.index();
    assert_eq!(b.around(&late).0.rank, "junior");
}

#[test]
fn service_counts_whole_months() {
    let b = book(vec![], vec![]);
    let t = |joined: &str, on: &str| b.tenure(&person(1, "Ana", joined, 2, false, ""), d(on));
    assert_eq!(t("2025-03-10", "2026-12-09"), Some(20));
    assert_eq!(t("2025-03-10", "2026-12-10"), Some(21));
    assert_eq!(t("2026-01-31", "2026-02-28"), Some(1));
    assert_eq!(t("2026-12-01", "2026-12-29"), None);
    let left = person(1, "Ana", "2025-01-01", 2, false, "");
    let b = book(vec![left.clone()], vec![mv(1, 1, Kind::Exit, "2025-12-31", Set::default())]);
    assert_eq!(b.tenure(&left, d("2026-12-29")), Some(12));
}

#[test]
fn the_last_day_of_work_still_counts() {
    let p = person(1, "Ana", "2025-01-01", 4, false, "");
    let b = book(vec![p.clone()], vec![mv(1, 1, Kind::Exit, "2027-01-31", Set::default())]);
    assert_eq!((b.status(&p, d("2027-01-31")), b.status(&p, d("2027-02-01"))), (Status::Active, Status::Left));
    assert_eq!((b.crowd(Some(2), d("2027-01-31")).len(), b.crowd(Some(2), d("2027-02-01")).len()), (1, 0));
    assert_eq!(b.dates(d("2026-12-29")), [(d("2027-02-01"), 1)]);
}

#[test]
fn a_leave_ends_by_its_last_day_a_return_or_the_exit() {
    let p = person(1, "Ana", "2025-01-01", 2, false, "");
    let mut leave = mv(1, 1, Kind::Leave, "2026-01-01", Set::default());
    leave.until = Some(d("2026-06-30"));
    let b = book(vec![p.clone()], vec![leave.clone()]);
    assert_eq!(b.returns(1), [(d("2026-07-01"), 1)]);
    let b = book(vec![p.clone()], vec![leave.clone(), mv(2, 1, Kind::Return, "2026-04-01", Set::default())]);
    assert_eq!((b.status(&p, d("2026-03-31")).id(), b.status(&p, d("2026-04-01")).id(), b.returns(1).len()), ("leave", "active", 0));
    let b = book(vec![p.clone()], vec![leave, mv(2, 1, Kind::Exit, "2026-04-01", Set::default())]);
    assert!(b.returns(1).is_empty() && b.check(&HashSet::new()).is_empty());
}

#[test]
fn rules_blame_what_is_new() {
    let people = || vec![person(1, "Ana", "2025-01-01", 2, true, ""), person(2, "Bo", "2025-01-01", 3, false, "")];
    let lead = Set { lead: Some(true), ..to(2) };
    let b = book(people(), vec![mv(1, 2, Kind::Change, "2026-01-01", lead)]);
    let found = b.check(&HashSet::from([Ref::Move(1)]));
    assert_eq!((found[0].code, found[0].by, found[0].fix), ("two_leads", Ref::Move(1), Some((1, d("2026-01-01")))));
    let exit = mv(1, 1, Kind::Exit, "2026-01-31", Set::default());
    let after = mv(2, 1, Kind::Change, "2026-02-01", rank("x"));
    assert_eq!(codes(&book(people(), vec![exit.clone(), after.clone()]), &[Ref::Move(2)]), [("after_exit", Ref::Move(2))]);
    assert_eq!(codes(&book(people(), vec![exit.clone(), after]), &[Ref::Move(1)]), [("exit_has_later", Ref::Move(1))]);
    assert_eq!(codes(&book(people(), vec![exit, mv(2, 1, Kind::Exit, "2026-03-01", Set::default())]), &[Ref::Move(2)]), [("exit_twice", Ref::Move(2))]);
    let on = |k, date: &str| mv(3, 1, k, date, Set::default());
    assert_eq!(codes(&book(people(), vec![on(Kind::Return, "2026-01-01")]), &[Ref::Move(3)]), [("not_on_leave", Ref::Move(3))]);
    assert_eq!(codes(&book(people(), vec![on(Kind::Leave, "2024-12-31")]), &[Ref::Move(3)]), [("before_joined", Ref::Move(3))]);
    let twice = vec![mv(1, 1, Kind::Leave, "2026-01-01", Set::default()), on(Kind::Leave, "2026-02-01")];
    assert_eq!(codes(&book(people(), twice), &[Ref::Move(3)]), [("leave_open", Ref::Move(3))]);
    assert_eq!(codes(&book(people(), vec![mv(1, 2, Kind::Change, "2026-01-01", to(3))]), &[Ref::Move(1)]), [("no_change", Ref::Move(1))]);
    // The same thing saved earlier is left alone.
    assert!(codes(&book(people(), vec![mv(1, 2, Kind::Change, "2026-01-01", to(3))]), &[]).is_empty());
}

#[test]
fn an_org_cannot_close_over_its_people() {
    let mut b = book(vec![person(1, "Ana", "2025-01-01", 4, false, "")], vec![]);
    b.orgs[3].ends = Some(d("2026-12-31"));
    assert_eq!(codes(&b, &[Ref::Org(4)]), [("org_people_after", Ref::Org(4))]);
    b.orgs[3].parent = Some(4);
    assert_eq!(codes(&b, &[Ref::Org(4)])[0].0, "org_loop");
}

#[test]
fn reads_the_variables_of_either_app() {
    for prefix in ["TTING_TASK_MANAGER_", "TTING_OS_"] {
        let read = |key: &str| (key == format!("{prefix}PLUGIN_DB")).then(|| prefix.into());
        assert_eq!(find_app_env("PLUGIN_DB", read).as_deref(), Some(prefix));
    }
    assert_eq!(find_app_env("PLUGIN_DB", |_| None), None);
}

#[test]
fn the_storage_starts_with_the_company() {
    let app = App::test("ko");
    let b = app.book(&app.db().unwrap()).unwrap();
    assert_eq!((b.orgs.len(), b.orgs[0].id, b.people.len()), (1, 1, 0));
}

// ---------- the running plugin ----------

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn fails(app: &App, method: &str, args: Value) -> String {
    app.call(method, &args).unwrap_err().1
}

fn state(app: &App, date: &str) -> Value {
    call(app, "state", json!({ "date": date }))
}

fn arr(v: &Value) -> &Vec<Value> {
    v.as_array().unwrap_or_else(|| panic!("not a list: {v}"))
}

fn find<'a>(list: &'a Value, key: &str, value: &str) -> &'a Value {
    arr(list).iter().find(|x| x[key] == value).unwrap_or_else(|| panic!("no {value} in {list}"))
}

fn org_id(app: &App, name: &str) -> i64 {
    find(&state(app, "")["orgs"], "name", name)["id"].as_i64().unwrap()
}

fn id_of(app: &App, name: &str) -> i64 {
    find(&state(app, "")["people"], "name", name)["id"].as_i64().unwrap()
}

/// The `code` of every problem of an answer.
fn why(out: &Value) -> Vec<&str> {
    arr(&out["problems"]).iter().map(|p| p["code"].as_str().unwrap()).collect()
}

/// `f from>to` of every changed value.
fn changes(v: &Value) -> Vec<String> {
    arr(&v["diffs"]).iter().map(|d| format!("{} {}>{}", d["f"].as_str().unwrap(), d["from"].as_str().unwrap(), d["to"].as_str().unwrap())).collect()
}

fn loaded() -> Arc<App> {
    let app = App::test("ko");
    assert_eq!(call(&app, "sample.load", json!({}))["ok"], true);
    app
}

/// What a right reading of the memo gives.
fn memo_rows(app: &App) -> Value {
    let (dev, marketing) = (org_id(app, "개발팀"), org_id(app, "마케팅팀"));
    json!([
        { "kind": "change", "person": id_of(app, "서이안"), "said": "서이안", "date": "2027-01-04", "set": { "org": marketing, "lead": true, "post": "팀장" }, "quote": "서이안 님이" },
        { "kind": "change", "person": id_of(app, "한다솜"), "said": "한다솜", "date": "2027-01-04", "set": { "org": marketing, "job": "콘텐츠 디자인" } },
        { "kind": "hire", "said": "백도담", "name": "백도담", "date": "2027-01-04", "set": { "org": dev, "rank": "사원", "job": "백엔드 개발", "work": "regular" } },
        { "kind": "exit", "person": id_of(app, "조은결"), "said": "조은결", "date": "2027-01-31" },
    ])
}

fn registered() -> (Arc<App>, i64) {
    let app = loaded();
    let rows = memo_rows(&app);
    call(&app, "draft.add", json!({ "rows": rows }));
    let out = call(&app, "draft.commit", json!({}));
    (app, out["batch"].as_i64().unwrap())
}

/// Two orgs and three people of one's own: Ana leads Dev, Bo and Cy are in Design.
fn mine() -> Arc<App> {
    let app = App::test("ko");
    for name in ["Dev", "Design"] {
        assert_eq!(call(&app, "org.add", json!({ "name": name, "parent": 1 }))["ok"], true);
    }
    let hire = |name: &str, org: i64, more: Value| {
        let mut set = json!({ "org": org });
        more.as_object().unwrap().iter().for_each(|(k, v)| set[k] = v.clone());
        json!({ "kind": "hire", "name": name, "date": "2026-01-05", "set": set })
    };
    let rows = json!([hire("Ana", 2, json!({ "lead": true, "post": "Head" })), hire("Bo", 3, json!({})), hire("Cy", 3, json!({}))]);
    assert_eq!(call(&app, "register", json!({ "rows": rows }))["ok"], true);
    app
}

fn on_row<'a>(draft: &'a Value, id: &str) -> &'a Value {
    find(&draft["rows"], "id", id)
}

fn row_codes(draft: &Value, id: &str) -> Vec<String> {
    why(on_row(draft, id)).into_iter().map(String::from).collect()
}

#[test]
fn every_method_of_the_list_is_there() {
    let app = App::test("ko");
    for m in METHODS {
        assert!(!matches!(app.call(m, &json!({})), Err(Fault(NOT_FOUND, _))), "{m}");
    }
    assert!(matches!(app.call("nope", &json!({})), Err(Fault(NOT_FOUND, _))));
}

#[test]
fn the_sample_shows_what_the_spec_says_today() {
    let app = App::test("ko");
    assert_eq!((&state(&app, "")["empty"], &state(&app, "")["orgs"][0]["name"]), (&json!(true), &json!("우리 회사")));
    let out = call(&app, "sample.load", json!({}));
    let memo = "[경영회의 메모] 2026년 12월 29일 화요일\n- 석 달째 비어 있는 마케팅팀 팀장은 서이안 님이 1월 4일자로 맡기로 함\n- 같은 날 한다솜 님은 디자인팀에서 마케팅팀으로 이동. 직무는 콘텐츠 디자인으로 변경\n- 신입 백도담 님 1월 4일 입사. 개발팀, 사원, 백엔드 개발, 정규직\n- 조은결 님은 1월 31일까지 근무하고 퇴사\n- 류지호 님 선임 승진은 다음 분기에 다시 이야기하기로 함";
    assert_eq!(out["memo"], memo);
    let s = state(&app, "");
    assert_eq!((&s["total"], &s["sample"], &s["empty"], &s["input"]["text"], &s["settings"]["company"]), (&json!(14), &json!(true), &json!(false), &json!(memo), &json!("예시 회사")));
    let counts = |k: &str| arr(&s["orgs"]).iter().map(|o| (o["name"].as_str().unwrap(), o[k].as_u64().unwrap())).collect::<Vec<_>>();
    assert_eq!(counts("direct"), [("예시 회사", 1), ("제품본부", 1), ("개발팀", 3), ("디자인팀", 2), ("사업본부", 1), ("영업팀", 2), ("마케팅팀", 2), ("경영지원팀", 2)]);
    assert_eq!(counts("total"), [("예시 회사", 14), ("제품본부", 6), ("개발팀", 3), ("디자인팀", 2), ("사업본부", 5), ("영업팀", 2), ("마케팅팀", 2), ("경영지원팀", 2)]);
    assert_eq!((&s["orgs"][0]["leave"], &s["orgs"][2]["path"], &s["orgs"][6]["lead"]), (&json!(1), &json!("제품본부 > 개발팀"), &Value::Null));
    assert_eq!(arr(&s["people"]).iter().filter(|p| p["status"] == "left").count(), 1);
    let todo: Vec<String> = arr(&s["todo"]).iter().map(|t| format!("{} {} {}", t["kind"].as_str().unwrap(), t["name"].as_str().unwrap(), t["date"])).collect();
    assert_eq!(todo, ["lead 마케팅팀 null", "probation 류지호 \"2027-01-18\""]);
    let coming = arr(&s["coming"]);
    assert_eq!((coming.len(), &coming[0]["kind"], &coming[0]["name"], &coming[0]["years"], &coming[0]["date"]), (1, &json!("anniversary"), &json!("배소민"), &json!(3), &json!("2027-01-10")));
    assert_eq!(s["dates"], json!([]));
    assert_eq!(fails(&app, "sample.load", json!({})), "error.not_empty");
}

#[test]
fn service_and_numbers_of_the_sample() {
    let app = loaded();
    let s = state(&app, "");
    let of = |name: &str, k: &str| find(&s["people"], "name", name)[k].clone();
    assert_eq!([of("윤서하", "tenure"), of("배소민", "tenure"), of("류지호", "tenure"), of("유시온", "tenure")], [json!(75), json!(35), json!(2), json!(34)]);
    assert_eq!((of("배소민", "joined"), of("유시온", "joined"), of("유시온", "exit")), (json!("2024-01-10"), json!("2023-11-25"), json!("2026-09-29")));
    assert_eq!((of("윤서하", "number"), of("배소민", "number"), of("신아라", "number"), of("윤서하", "email")), (json!("2020001"), json!("2024001"), json!("2024003"), json!("yoon.seoha@example.com")));
    assert_eq!((of("신아라", "rank"), of("서이안", "job"), of("권나윤", "status_text")), (json!("선임"), json!("마케팅"), json!("휴직(육아)")));
    let v = call(&app, "person.view", json!({ "id": id_of(&app, "권나윤") }));
    let rows: Vec<(String, Value, Vec<String>)> = arr(&v["history"]).iter().map(|h| (h["date"].as_str().unwrap().into(), h["id"].clone(), changes(h))).collect();
    assert_eq!(rows[2], ("2027-04-30".into(), Value::Null, vec!["status 휴직(육아)>재직".into()]));
    assert_eq!((rows.len(), arr(&v["planned"]).len(), &v["moves"], &v["history"][2]["from_move"]), (3, 1, &json!(1), &rows[1].1));
}

#[test]
fn registering_the_memo_gives_the_table_of_the_spec() {
    let app = loaded();
    let rows = memo_rows(&app);
    let d = call(&app, "draft.add", json!({ "rows": rows }));
    assert_eq!((&d["n"], &d["on"], &d["source"]), (&json!(4), &json!(4), &json!("hand")));
    assert!(d["title"].as_str().unwrap().starts_with("2027년 1월 4일"));
    let got: Vec<Vec<String>> = arr(&d["rows"]).iter().map(changes).collect();
    assert_eq!(got[0], ["lead 아니요>예", "post >팀장"]);
    assert_eq!(got[1], ["org 디자인팀>마케팅팀", "job 제품 디자인>콘텐츠 디자인"]);
    assert_eq!(got[2], ["status >재직 (개발팀, 사원, 백엔드 개발, 정규직)"]);
    assert_eq!(got[3], ["status 재직>퇴직"]);
    assert!(arr(&d["rows"]).iter().all(|r| r["status"] == "new"));

    let out = call(&app, "draft.commit", json!({}));
    assert_eq!((&out["today"], &out["planned"], &out["info"], &out["first"]), (&json!(0), &json!(4), &json!(0), &json!("2027-01-04")));
    assert_eq!(state(&app, "")["draft"]["left"], 0);
    let table = [("2026-12-29", [14, 3, 2, 6, 2, 2, 5], None), ("2027-01-04", [15, 4, 1, 6, 2, 3, 6], Some("서이안")), ("2027-01-31", [15, 4, 1, 6, 2, 3, 6], Some("서이안")), ("2027-02-01", [14, 4, 1, 6, 1, 3, 5], Some("서이안"))];
    for (date, counts, lead) in table {
        let s = state(&app, date);
        let total = |name: &str| find(&s["orgs"], "name", name)["total"].as_i64().unwrap();
        assert_eq!(["예시 회사", "개발팀", "디자인팀", "제품본부", "영업팀", "마케팅팀", "사업본부"].map(total), counts, "{date}");
        assert_eq!(find(&s["orgs"], "name", "마케팅팀")["lead"]["name"].as_str(), lead, "{date}");
    }
    let s = state(&app, "2027-01-04");
    let marketing = find(&s["orgs"], "name", "마케팅팀");
    assert_eq!((&marketing["came"], &marketing["gone"], &marketing["lead_changed"]), (&json!([id_of(&app, "한다솜")]), &json!([]), &json!(true)));
    assert_eq!(find(&s["orgs"], "name", "디자인팀")["gone"], json!([id_of(&app, "한다솜")]));
    assert_eq!(s["dates"], json!([{ "date": "2027-01-04", "n": 3 }, { "date": "2027-02-01", "n": 1 }]));
    assert_eq!((arr(&s["todo"]).len(), &s["total"], &s["total_today"]), (1, &json!(15), &json!(14)));
    assert_eq!(find(&state(&app, "2027-01-31")["people"], "name", "조은결")["marks"], json!([{ "k": "exit_planned", "date": "2027-01-31" }]));
}

#[test]
fn months_are_the_same_before_and_after_registering() {
    let look = |app: &App| {
        let month = |v: &Value| arr(v).iter().map(|m| (m["total"].as_i64().unwrap(), m["came"].clone(), m["left"].clone())).collect::<Vec<_>>();
        let org = |name: &str| month(&call(app, "org.view", json!({ "id": org_id(app, name) }))["months"]);
        (month(&state(app, "")["months"]), org("마케팅팀"), org("영업팀"))
    };
    let (none, sion, ian, jiho) = (json!([]), json!(["유시온"]), json!(["서이안"]), json!(["류지호"]));
    let row = |n: i64, came: &Value, left: &Value| (n, came.clone(), left.clone());
    let quiet = |n: i64| row(n, &none, &none);
    let want = (
        vec![quiet(14), quiet(14), row(13, &none, &sion), row(14, &jiho, &none), quiet(14), quiet(14)],
        vec![row(3, &ian, &none), quiet(3), row(2, &none, &sion), quiet(2), quiet(2), quiet(2)],
        vec![row(2, &none, &ian), quiet(2), quiet(2), quiet(2), quiet(2), quiet(2)],
    );
    assert_eq!(look(&loaded()), want);
    assert_eq!(look(&registered().0), want);
    assert_eq!(state(&loaded(), "")["months"][0]["month"], "2026-07");
}

#[test]
fn the_memo_days_leave_a_week() {
    assert_eq!(sample::days(d("2026-12-29")), (d("2027-01-04"), d("2027-01-31")));
    assert_eq!(sample::days(d("2026-12-25")), (d("2026-12-28"), d("2027-01-31")));
    assert_eq!(sample::days(d("2027-01-15")), (d("2027-01-18"), d("2027-01-31")));
}

#[test]
fn the_sample_holds_on_any_day() {
    for today in ["2028-02-29", "2027-03-31", "2026-05-31", "2027-01-01"] {
        day::TODAY.set(d(today));
        let app = loaded();
        let s = state(&app, "");
        assert_eq!((&s["total"], arr(&s["todo"]).len(), arr(&s["coming"]).len()), (&json!(14), 2, 1), "{today}");
        assert_eq!(find(&s["people"], "name", "윤서하")["tenure"], 75, "{today}");
        assert!(app.book(&app.db().unwrap()).unwrap().check(&HashSet::new()).is_empty());
    }
}

// ---------- the draft ----------

#[test]
fn a_row_is_new_there_already_or_to_correct() {
    let (app, _) = registered();
    let rows = memo_rows(&app);
    let d = call(&app, "draft.add", json!({ "rows": rows }));
    assert!(arr(&d["rows"]).iter().all(|r| r["status"] == "same" && r["on"] == false), "{d}");
    assert_eq!((&d["on"], fails(&app, "draft.commit", json!({}))), (&json!(0), "error.none_on".into()));

    let kang = id_of(&app, "강도현");
    let d = call(&app, "draft.add", json!({ "mode": "replace", "rows": [
        { "kind": "change", "said": "아무개", "date": "2027-01-04", "set": { "rank": "선임" } },
        { "kind": "change", "person": kang, "date": null, "set": { "rank": "수석" } },
        { "kind": "change", "person": kang, "date_said": "월말", "set": { "rank": "수석" } },
        { "kind": "change", "person": kang, "date": "2027-01-04", "org_said": "연구팀" },
        { "kind": "change", "person": kang, "date": "2027-01-04", "set": {} },
        { "kind": "change", "person": kang, "date": "2027-01-04", "set": { "rank": "책임" } },
        { "kind": "note", "person": kang, "date": "2027-01-04" },
        { "kind": "info", "person": kang, "info": { "email": "kang", "number": "2020001" } },
        { "kind": "info", "person": kang, "same": true },
        { "kind": "change", "person": kang, "said": "강 팀장", "date": "2026-12-01", "set": { "rank": "수석" }, "flags": ["who_check"] },
    ] }));
    let codes: Vec<Vec<&str>> = arr(&d["rows"]).iter().map(why).collect();
    let want: Vec<Vec<&str>> = vec![vec!["who_unknown"], vec!["date_missing"], vec!["date_bad"], vec!["org_unknown"], vec!["nothing"], vec!["no_change"], vec!["title_missing"], vec!["email_bad"], vec![], vec!["who_check"]];
    assert_eq!(codes, want);
    let ids: Vec<&str> = arr(&d["rows"]).iter().map(|r| r["id"].as_str().unwrap()).collect();
    assert_eq!(d["unknown_orgs"], json!([{ "said": "연구팀", "n": 1 }]));
    assert_eq!((&d["rows"][8]["status"], &d["rows"][9]["notes"]), (&json!("same"), &json!(["past"])));

    let d = call(&app, "draft.row", json!({ "id": ids[7], "patch": { "info": { "email": "kang@example.com" } } }));
    assert_eq!((row_codes(&d, ids[7]), &on_row(&d, ids[7])["problems"][0]["vars"]["name"]), (vec!["number_taken".into()], &json!("윤서하")));
    let d = call(&app, "draft.row", json!({ "id": ids[7], "patch": { "info": { "number": "K-1" } } }));
    assert_eq!((&on_row(&d, ids[7])["status"], changes(on_row(&d, ids[7]))), (&json!("info"), vec!["number 2022002>K-1".to_string(), "email kang.dohyun@example.com>kang@example.com".into()]));
    let d = call(&app, "draft.who", json!({ "id": ids[9], "sure": true }));
    assert_eq!((&on_row(&d, ids[9])["on"], changes(on_row(&d, ids[9]))), (&json!(true), vec!["rank 책임>수석".to_string()]));
    let d = call(&app, "draft.org", json!({ "said": "연구팀", "make": true, "parent": org_id(&app, "제품본부") }));
    assert_eq!((&d["new_orgs"][0]["name"], &d["new_orgs"][0]["n"], &on_row(&d, ids[3])["status"]), (&json!("연구팀"), &json!(1), &json!("new")));
    assert_eq!(changes(on_row(&d, ids[3])), ["org 개발팀>연구팀", "lead 예>아니요", "post 팀장>"]);
    assert_eq!(on_row(&d, ids[3])["diffs"][1]["auto"], true);
}

#[test]
fn a_person_who_joins_in_the_draft_can_be_used_in_it() {
    let app = mine();
    let d = call(&app, "draft.add", json!({ "rows": [
        { "kind": "change", "said": "Dee", "date": "2027-02-01", "set": { "org": 3, "lead": true } },
        { "kind": "change", "said": "Dee", "date": "2027-01-04", "set": { "rank": "junior" } },
    ] }));
    assert_eq!((row_codes(&d, "d1"), row_codes(&d, "d2")), (vec!["who_unknown".into()], vec!["who_unknown".into()]));
    let d = call(&app, "draft.who", json!({ "said": "Dee", "hire": true }));
    assert_eq!((&on_row(&d, "d2")["kind"], &on_row(&d, "d2")["default_work"], &d["on"]), (&json!("hire"), &json!(true), &json!(2)));
    assert_eq!(changes(on_row(&d, "d1")), ["org >Design", "lead 아니요>예"]);
    // Leaving out the joining takes the other row along.
    let d = call(&app, "draft.rows", json!({ "ids": ["d2"], "on": false }));
    assert_eq!((row_codes(&d, "d1"), &d["on"]), (vec!["who_unknown".into()], &json!(0)));
    let d = call(&app, "draft.rows", json!({ "ids": ["d2"], "on": true }));
    assert_eq!(d["on"], 2);
    assert_eq!(call(&app, "draft.commit", json!({}))["ok"], true);
    assert_eq!(find(&state(&app, "2027-02-01")["orgs"], "name", "Design")["lead"]["name"], "Dee");
}

#[test]
fn the_same_name_twice_is_never_chosen_for_the_person() {
    let app = mine();
    call(&app, "register", json!({ "rows": [{ "kind": "hire", "name": "Bo", "date": "2026-02-02", "set": { "org": 2 } }] }));
    let d = call(&app, "draft.add", json!({ "rows": [{ "kind": "exit", "said": "Bo", "date": "2027-01-31" }] }));
    let row = on_row(&d, "d1");
    let ids: Vec<i64> = arr(&row["candidates"]).iter().map(|c| c["id"].as_i64().unwrap()).collect();
    assert_eq!((why(row), ids, &row["candidates"][1]["org_path"]), (vec!["who_many"], vec![2, 4], &json!("Dev")));
    let d = call(&app, "draft.who", json!({ "said": "Bo", "person": 4 }));
    assert_eq!((&d["on"], &on_row(&d, "d1")["person"]), (&json!(1), &json!(4)));
}

#[test]
fn rows_are_judged_together() {
    let app = mine();
    let d = call(&app, "draft.add", json!({ "rows": [{ "kind": "change", "person": 2, "date": "2027-01-04", "set": { "org": 2, "lead": true } }] }));
    let p = &on_row(&d, "d1")["problems"][0];
    assert_eq!((&p["code"], &p["by"], &p["fix"], &p["vars"]["other"]), (&json!("two_leads"), &json!("d1"), &json!({ "person": 1, "date": "2027-01-04" }), &json!("Ana")));
    let d = call(&app, "draft.add", json!({ "mode": "append", "rows": [{ "kind": "change", "person": 1, "date": "2027-01-04", "set": { "lead": false, "post": "" } }] }));
    assert_eq!(d["on"], 2);
    let d = call(&app, "draft.rows", json!({ "ids": ["d2"], "on": false }));
    assert_eq!((&d["on"], row_codes(&d, "d1")), (&json!(0), vec!["two_leads".into()]));
    // One wrong row leaves the right ones chosen.
    let d = call(&app, "draft.add", json!({ "rows": [{ "kind": "exit", "person": 3, "date": "2027-01-31" }, { "kind": "change", "person": 3, "date": "2027-02-05", "set": { "rank": "x" } }] }));
    assert_eq!((&on_row(&d, "d3")["on"], row_codes(&d, "d4")), (&json!(true), vec!["after_exit".into()]));
}

#[test]
fn a_row_comes_back_when_what_stood_in_its_way_is_out() {
    let app = mine();
    let d = call(&app, "draft.add", json!({ "rows": [
        // Cannot be: Cy leaves before it. So Bo is the only new lead.
        { "kind": "change", "person": 3, "date": "2027-02-01", "set": { "lead": true } },
        { "kind": "change", "person": 2, "date": "2027-02-02", "set": { "lead": true } },
        { "kind": "exit", "person": 3, "date": "2027-01-15" },
    ] }));
    assert_eq!((row_codes(&d, "d1"), &on_row(&d, "d2")["on"], &on_row(&d, "d3")["on"]), (vec!["after_exit".into()], &json!(true), &json!(true)));
}

#[test]
fn the_draft_is_kept_and_a_table_makes_its_orgs() {
    let app = mine();
    let path = |p: &[&str]| json!({ "kind": "hire", "name": p.last(), "date": "2026-03-02", "org_path": p });
    let d = call(&app, "draft.add", json!({ "rows": [path(&["HQ", "Lab"]), path(&["HQ"]), path(&["Dev", "Web"]), path(&["Design"])] }));
    let orgs: Vec<(&str, &Value)> = arr(&d["new_orgs"]).iter().map(|o| (o["name"].as_str().unwrap(), &o["parent"])).collect();
    assert_eq!(orgs, [("HQ", &json!(1)), ("Lab", &json!("n:HQ")), ("Web", &json!(2))]);
    assert_eq!((&on_row(&d, "d4")["set"]["org"], &d["on"]), (&json!(3), &json!(4)));
    // Another process sees the same.
    let again = App::new(crate::host::Host::new(false));
    again.handle("activate", &json!({ "host": { "data_dir": app.env().db.parent().unwrap(), "db_path": app.env().db, "lang": "ko", "dir": env!("CARGO_MANIFEST_DIR") } })).unwrap();
    assert_eq!(call(&again, "draft.get", json!({})), d);
    call(&again, "draft.rows", json!({ "ids": ["d1"], "on": false }));
    assert_eq!(call(&again, "draft.commit", json!({}))["ok"], true);
    let d = call(&again, "draft.get", json!({}));
    let hq = org_id(&app, "HQ");
    assert_eq!((&d["n"], &d["new_orgs"]), (&json!(1), &json!([{ "key": "n:Lab", "name": "Lab", "parent": hq, "n": 1 }])));
    assert_eq!(find(&state(&app, "")["orgs"], "name", "Web")["path"], "Dev > Web");
    assert_eq!(call(&app, "draft.clear", json!({}))["n"], 0);
}

#[test]
fn a_pasted_table_can_be_mapped_again_until_a_restart() {
    let app = mine();
    let text = "이름\t입사일\t소속\t연봉\t비고\nAna\t2026-01-05\tDev\t1\tx\nEve\t2026-05-06\tOps\t2\ty";
    let d = call(&app, "read", json!({ "text": text }));
    assert_eq!((&d["source"], &d["on"], &d["new_orgs"][0]["name"], &d["table"]["can_map"], &d["table"]["past_note"]), (&json!("table"), &json!(1), &json!("Ops"), &json!(true), &json!(true)));
    assert_eq!((&on_row(&d, "d1")["status"], &d["table"]["columns"][3]["private"], &d["table"]["columns"][3]["sample"]), (&json!("same"), &json!(true), &json!("")));
    assert_eq!(call(&app, "read", json!({ "text": text })), json!({ "waiting": 2 }));
    let d = call(&app, "table.map", json!({ "map": { "2": null, "4": "rank", "3": "job" } }));
    assert_eq!((&d["n"], arr(&d["new_orgs"]).len(), &d["table"]["columns"][4]["sample"]), (&json!(2), 0, &json!("x")));
    assert_eq!((changes(&d["rows"][0]), &d["table"]["columns"][3]["field"]), (vec!["rank >x".to_string()], &Value::Null));
    *lock(&app.table) = None;
    let d = call(&app, "draft.get", json!({}));
    assert_eq!((&d["table"]["can_map"], &d["table"]["columns"][4]["sample"], fails(&app, "table.map", json!({ "map": {} }))), (&json!(false), &json!(""), "error.gone".into()));
}

fn model(app: &App, answer: impl Fn() -> Value + Send + Sync + 'static) {
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| Ok(json!({ "value": answer() }))));
}

fn said(kind: &str, name: &str, quote: &str) -> Value {
    json!({ "kind": kind, "name": name, "person": null, "date": "2027-01-04", "until": null, "org": null, "lead": null, "post": null, "rank": null, "job": null, "work": null, "leave": null, "title": null, "labels": [], "quote": quote })
}

#[test]
fn rows_of_the_sample_memo_are_sample_rows() {
    let app = loaded();
    model(&app, || json!({ "moves": [said("hire", "백도담", "신입 백도담 님")] }));
    let memo = state(&app, "")["input"]["text"].clone();
    let d = call(&app, "read", json!({ "text": memo, "date": "2026-12-29" }));
    assert_eq!((&d["sample"], &d["source"], &d["on"], &d["rows"][0]["quote"]), (&json!(true), &json!("text"), &json!(1), &json!("신입 백도담 님")));
    assert_eq!(call(&app, "draft.commit", json!({}))["sample"], true);
    let d = call(&app, "read", json!({ "text": "신입 백도담 님 이야기", "date": "2026-12-29" }));
    assert_eq!(d["sample"], false);
    assert_eq!(call(&app, "sample.clear", json!({}))["people"], 16);
}

#[test]
fn reading_can_be_stopped_and_goes_on_without_a_screen() {
    let app = mine();
    model(&app, || {
        std::thread::sleep(Duration::from_millis(400));
        json!({ "moves": [said("hire", "Eve", "Eve joins")] })
    });
    let read = |app: &Arc<App>| {
        let app = app.clone();
        std::thread::spawn(move || app.call("read", &json!({ "text": "Eve joins", "date": "2026-12-29" })))
    };
    let first = read(&app);
    while call(&app, "rev", json!({}))["reading"] == false {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(fails(&app, "read", json!({ "text": "x" })), "error.busy");
    call(&app, "read.stop", json!({}));
    assert_eq!(first.join().unwrap().unwrap(), json!({ "stopped": true }));
    assert_eq!(state(&app, "")["reading"], false);
    assert_eq!(read(&app).join().unwrap().unwrap()["n"], 1);
    // The stopped answer came too late to be put in.
    std::thread::sleep(Duration::from_millis(450));
    assert_eq!(call(&app, "draft.get", json!({}))["n"], 1);
}

#[test]
fn text_that_cannot_be_read_is_refused() {
    let app = App::test("ko");
    assert_eq!(fails(&app, "read", json!({ "text": " " })), "error.nothing");
    assert_eq!(fails(&app, "read", json!({ "text": "가".repeat(4001) })), "error.too_long");
    assert_eq!(fails(&app, "read", json!({ "file": { "name": "a.xlsx", "data": "" } })), "error.bad_file");
    assert_eq!(fails(&app, "read", json!({ "text": "note" })), "error.ai_failed");
    assert_eq!(state(&app, "")["reading"], false);
}

// ---------- registering and taking back ----------

#[test]
fn everything_is_saved_or_nothing() {
    let app = mine();
    let rev = call(&app, "rev", json!({}))["rev"].clone();
    let rows = json!([{ "kind": "change", "person": 2, "date": "2027-01-04", "set": { "rank": "x" } }, { "kind": "return", "person": 3, "date": "2027-01-04" }]);
    let out = call(&app, "register", json!({ "rows": rows }));
    assert_eq!((&out["ok"], why(&out), &out["problems"][0]["row"]), (&json!(false), vec!["not_on_leave"], &json!(1)));
    let dry = call(&app, "register", json!({ "rows": [rows[0]], "dry": true, "labels": ["a"] }));
    assert_eq!((&dry["ok"], changes(&dry["rows"][0]), &dry["planned"]), (&json!(true), vec!["rank >x".to_string()], &json!(1)));
    assert_eq!((&call(&app, "rev", json!({}))["rev"], arr(&call(&app, "moves", json!({ "state": "planned" }))["batches"]).len()), (&rev, 0));
    assert_eq!(why(&call(&app, "register", json!({ "rows": [rows[0]], "title": "x".repeat(81) }))), ["too_long"]);
    assert_eq!(why(&call(&app, "register", json!({ "rows": [{ "kind": "hire", "name": "Bo", "date": "2026-01-05", "set": { "org": 3 } }] }))), ["no_change"]);
}

#[test]
fn numbers_take_the_smallest_free_one_of_the_year() {
    let app = App::test("ko");
    assert_eq!(fails(&app, "settings.set", json!({ "prefix": "H-R" })), "error.number");
    call(&app, "settings.set", json!({ "prefix": "HR", "company": "Co" }));
    let hire = |name: &str, date: &str, number: &str| json!({ "kind": "hire", "name": name, "date": date, "info": { "number": number } });
    call(&app, "register", json!({ "rows": [hire("a", "2026-03-01", "HR2026001"), hire("b", "2026-05-01", ""), hire("c", "2026-04-01", ""), hire("d", "2025-04-01", "")] }));
    let s = state(&app, "");
    let number = |name: &str| find(&s["people"], "name", name)["number"].as_str().unwrap().to_string();
    assert_eq!(["b", "c", "d"].map(number), ["HR2026003", "HR2026002", "HR2025001"]);
    assert_eq!((&s["settings"]["example"], &s["settings"]["company"]), (&json!("HR2026001"), &json!("Co")));
    call(&app, "settings.set", json!({ "auto": false }));
    call(&app, "register", json!({ "rows": [hire("e", "2026-05-01", "")] }));
    assert_eq!(find(&state(&app, "")["people"], "name", "e")["number"], Value::Null);
    let mut n = edit::Numbers::new("", (1..=999).map(|n| format!("2026{n:03}")));
    assert_eq!((n.give(d("2026-01-01")), n.give(d("2027-01-01")).as_deref()), (None, Some("2027001")));
}

#[test]
fn a_batch_is_taken_back_with_all_it_made() {
    let (app, batch) = registered();
    let dry = call(&app, "cancel", json!({ "batch": batch, "dry": true }));
    assert_eq!((&dry["people"], &dry["orgs"], arr(&dry["effects"]).len(), &state(&app, "2027-01-04")["total"]), (&json!(1), &json!(0), 3, &json!(15)));
    assert_eq!((&dry["effects"][1]["name"], changes(&dry["effects"][1])), (&json!("한다솜"), vec!["org 마케팅팀>디자인팀".to_string(), "job 콘텐츠 디자인>제품 디자인".into()]));
    assert_eq!(changes(find(&dry["effects"], "name", "조은결")), ["status 퇴직>재직"]);
    assert_eq!(call(&app, "cancel", json!({ "batch": batch }))["ok"], true);
    let s = state(&app, "2027-01-04");
    assert_eq!((&s["total"], &s["dates"]), (&json!(14), &json!([])));
    let found = call(&app, "moves", json!({ "state": "canceled" }));
    assert_eq!((&found["total"], &found["batches"][0]["rows"][0]["state"]), (&json!(3), &json!("canceled")));
}

#[test]
fn taking_back_restores_details_orgs_and_order() {
    let app = mine();
    let d = call(&app, "draft.add", json!({ "rows": [
        { "kind": "info", "person": 1, "info": { "number": "2026002", "phone": "1" } },
        { "kind": "info", "person": 2, "info": { "number": "2026001", "joined": "2026-01-02" } },
        { "kind": "change", "person": 3, "date": "2026-12-01", "set": { "org": "n:Lab" } },
    ] }));
    assert_eq!(d["on"], 3, "{d}");
    let out = call(&app, "draft.commit", json!({}));
    assert_eq!((&out["info"], &out["today"], &out["first"]), (&json!(2), &json!(1), &Value::Null));
    let lab = org_id(&app, "Lab");
    call(&app, "register", json!({ "rows": [{ "kind": "change", "person": 2, "date": "2027-01-04", "set": { "org": lab } }] }));
    let held = call(&app, "cancel", json!({ "batch": out["batch"] }));
    assert_eq!((&held["ok"], why(&held)), (&json!(false), vec!["batch_org"]));
    let last = call(&app, "moves", json!({ "state": "planned" }))["batches"][0]["rows"][0]["id"].clone();
    call(&app, "cancel", json!({ "ids": [last] }));
    // Changed since: stays.
    call(&app, "person.edit", json!({ "id": 1, "patch": { "phone": "2" } }));
    assert_eq!(call(&app, "cancel", json!({ "batch": out["batch"] }))["orgs"], 1);
    let s = state(&app, "");
    let of = |n: usize, k: &str| s["people"][n][k].clone();
    assert_eq!((of(0, "number"), of(0, "phone"), of(1, "number"), of(1, "joined"), arr(&s["orgs"]).len()), (json!("2026001"), json!("2"), json!("2026002"), json!("2026-01-05"), 3));
}

#[test]
fn a_batch_stays_when_later_moves_hang_on_its_people() {
    let (app, batch) = registered();
    let new = id_of(&app, "백도담");
    call(&app, "register", json!({ "rows": [{ "kind": "change", "person": new, "date": "2027-03-01", "set": { "rank": "선임" } }] }));
    let out = call(&app, "cancel", json!({ "batch": batch }));
    assert_eq!((why(&out), &out["problems"][0]["vars"]), (vec!["batch_later"], &json!({ "name": "백도담", "date": "2027-03-01" })));
    assert_eq!(call(&app, "person.delete", json!({ "id": new, "dry": true }))["moves"], 1);
    call(&app, "person.delete", json!({ "id": new }));
    assert_eq!(call(&app, "cancel", json!({ "batch": batch }))["ok"], true);
}

#[test]
fn canceling_a_leave_takes_its_return_along() {
    let app = mine();
    call(&app, "register", json!({ "rows": [{ "kind": "leave", "person": 2, "date": "2026-02-02", "leave": "sick" }, { "kind": "return", "person": 2, "date": "2026-03-02" }] }));
    let leave = call(&app, "person.view", json!({ "id": 2 }))["history"][1]["id"].clone();
    assert_eq!(why(&call(&app, "move.edit", json!({ "id": leave, "patch": { "date": "2026-03-02" } }))), ["return_early"]);
    assert_eq!(call(&app, "cancel", json!({ "ids": [leave] }))["moves"], 1);
    assert_eq!(arr(&call(&app, "person.view", json!({ "id": 2 }))["history"]).len(), 1);
}

// ---------- correcting ----------

#[test]
fn putting_a_move_on_another_day_tells_the_day_only() {
    let app = loaded();
    let ara = id_of(&app, "신아라");
    let row = call(&app, "person.view", json!({ "id": ara }))["history"][1].clone();
    let dry = call(&app, "move.edit", json!({ "id": row["id"], "patch": { "date": "2027-01-11" }, "dry": true }));
    let was = day::long("ko", day::read(row["date"].as_str().unwrap()).unwrap());
    assert_eq!(changes(&dry["effects"][0]), [format!("date {was}>2027년 1월 11일")]);
}

#[test]
fn correcting_a_move_tells_what_follows() {
    let app = loaded();
    let ara = id_of(&app, "신아라");
    let moved = call(&app, "person.view", json!({ "id": ara }))["history"][1]["id"].clone();
    // Hired as something else: the later move now starts from it.
    let hire = json!({ "id": format!("h{ara}"), "patch": { "set": { "rank": "주임" } }, "dry": true });
    let dry = call(&app, "move.edit", hire);
    assert_eq!((&dry["later"], changes(&dry["effects"][0])), (&json!(1), vec!["rank 사원>주임".to_string()]));
    let out = call(&app, "move.edit", json!({ "id": moved, "patch": { "set": { "rank": "책임" }, "labels": ["승진", " 승진", "x"] } }));
    assert_eq!((&out["ok"], changes(&out["effects"][0])), (&json!(true), vec!["rank 선임>책임".to_string()]));
    let row = call(&app, "person.view", json!({ "id": ara }))["history"][1].clone();
    assert_eq!((&row["edited"], &row["labels"], changes(&row)), (&json!(true), &json!(["승진", "x"]), vec!["rank 사원>책임".to_string()]));
    assert_eq!(why(&call(&app, "move.edit", json!({ "id": moved, "patch": { "unset": ["rank"] } }))), ["nothing"]);
    assert_eq!(why(&call(&app, "move.edit", json!({ "id": moved, "patch": { "set": { "rank": "사원" } } }))), ["no_change"]);
    assert_eq!(why(&call(&app, "move.edit", json!({ "id": moved, "patch": { "labels": ["y".repeat(21)] } }))), ["too_long"]);
    // Something put in before it may leave it with nothing to change.
    call(&app, "register", json!({ "rows": [{ "kind": "change", "person": ara, "date": "2026-01-05", "set": { "rank": "책임" } }] }));
    let last = call(&app, "person.view", json!({ "id": ara }))["history"][2].clone();
    assert_eq!((&last["id"], &last["noop"]), (&moved, &json!(true)));
    assert_eq!(call(&app, "move.edit", json!({ "id": moved, "patch": { "labels": [] } }))["ok"], true);
}

#[test]
fn moving_to_another_org_ends_the_lead_and_the_post() {
    let app = mine();
    call(&app, "register", json!({ "rows": [{ "kind": "change", "person": 1, "date": "2027-01-04", "set": { "rank": "x" } }] }));
    let id = call(&app, "person.view", json!({ "id": 1 }))["history"][1]["id"].clone();
    call(&app, "move.edit", json!({ "id": id, "patch": { "set": { "org": 3 } } }));
    let row = call(&app, "person.view", json!({ "id": 1 }))["history"][1].clone();
    assert_eq!(changes(&row), ["org Dev>Design", "lead 예>아니요", "post Head>", "rank >x"]);
}

#[test]
fn details_follow_the_rules_of_the_data() {
    let app = mine();
    let edit = |patch: Value| call(&app, "person.edit", json!({ "id": 2, "patch": patch }));
    assert_eq!(why(&edit(json!({ "email": "x" }))), ["email_bad"]);
    assert_eq!(why(&edit(json!({ "number": "2026001" }))), ["number_taken"]);
    assert_eq!(why(&edit(json!({ "probation": "2026-01-01" }))), ["end_before_joined"]);
    assert_eq!(why(&edit(json!({ "phone": "1".repeat(41), "memo": "m".repeat(2001) }))), ["too_long", "too_long"]);
    assert_eq!(fails(&app, "person.edit", json!({ "id": 2, "patch": { "name": " " } })), "error.need");
    assert_eq!(fails(&app, "person.edit", json!({ "id": 99, "patch": {} })), "error.gone");
    let out = edit(json!({ "name": "Bob", "email": "b@x", "contract": "2027-01-10" }));
    assert_eq!(changes(&out["effects"][0]), ["name Bo>Bob", "email >b@x", "contract >2027-01-10"]);
    assert_eq!(find(&state(&app, "")["todo"], "kind", "contract")["name"], "Bob");
    call(&app, "register", json!({ "rows": [{ "kind": "change", "person": 2, "date": "2026-06-01", "set": { "rank": "x" } }] }));
    assert_eq!(why(&edit(json!({ "joined": "2026-07-01" }))), ["before_joined"]);
}

#[test]
fn orgs_are_added_moved_closed_and_deleted() {
    let app = mine();
    let add = |name: &str, parent: i64| call(&app, "org.add", json!({ "name": name, "parent": parent }));
    let web = add("Web", 2)["id"].as_i64().unwrap();
    assert_eq!(why(&add("Web", 2)), ["org_same_name"]);
    assert_eq!(why(&add(&"x".repeat(41), 1)), ["too_long"]);
    let edit = |id: i64, patch: Value| call(&app, "org.edit", json!({ "id": id, "patch": patch }));
    assert_eq!(why(&edit(2, json!({ "parent": web })))[0], "org_loop");
    let out = edit(3, json!({ "ends": "2027-01-31" }));
    assert_eq!((why(&out)[0], &out["people"]), ("org_people_after", &json!([{ "id": 2, "name": "Bo" }, { "id": 3, "name": "Cy" }])));
    assert_eq!(edit(web, json!({ "ends": "2027-01-31", "about": "site" }))["ok"], true);
    assert_eq!(find(&state(&app, "2027-02-01")["orgs"], "name", "Web")["on"], false);
    call(&app, "org.shift", json!({ "id": 3, "by": -1 }));
    let names = |app: &App| arr(&state(app, "")["orgs"]).iter().map(|o| o["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(names(&app), ["우리 회사", "Design", "Dev", "Web"]);
    assert_eq!((&call(&app, "org.delete", json!({ "id": 2 }))["used"], &call(&app, "org.delete", json!({ "id": web }))["ok"]), (&json!(true), &json!(true)));
    assert_eq!(names(&app).len(), 3);
    assert_eq!(fails(&app, "org.edit", json!({ "id": 1, "patch": { "ends": "2027-01-31" } })), "error.failed");
}

#[test]
fn an_org_shows_shares_of_everyone_under_it() {
    let app = loaded();
    let v = call(&app, "org.view", json!({ "id": org_id(&app, "제품본부") }));
    assert_eq!(v["ranks"], json!([{ "name": "선임", "n": 2, "percent": 33 }, { "name": "책임", "n": 2, "percent": 33 }, { "name": "사원", "n": 1, "percent": 17 }, { "name": "수석", "n": 1, "percent": 17 }]));
    assert_eq!((&v["jobs"][0]["name"], &v["jobs"][0]["n"]), (&json!("백엔드 개발"), &json!(2)));
}

#[test]
fn moves_are_listed_by_batch_and_filtered() {
    let (app, batch) = registered();
    let ask = |args: Value| call(&app, "moves", args);
    let all = ask(json!({}));
    let titles: Vec<&str> = arr(&all["batches"]).iter().map(|b| b["title"].as_str().unwrap()).collect();
    // The end of the leave in April is the latest day of all.
    assert_eq!(titles[0], "육아휴직");
    assert_eq!((&all["batches"][1]["id"], arr(&all["batches"][1]["rows"]).len()), (&json!(batch), 4));
    assert_eq!(titles[2..], ["예시 직원 명단", "퇴직 처리", "조직 간 이동", "정기 승진"]);
    assert_eq!((&all["total"], &all["more"]), (&json!(10), &json!(false)));
    let n = |args: Value| ask(args)["total"].as_i64().unwrap();
    assert_eq!([n(json!({ "state": "planned" })), n(json!({ "kind": "exit" })), n(json!({ "label": "승진" })), n(json!({ "find": "다솜" }))], [5, 2, 1, 1]);
    assert_eq!([n(json!({ "org": org_id(&app, "디자인팀") })), n(json!({ "from": "2000-01-01", "kind": "hire" })), n(json!({ "from": "2027-01-01", "to": "2027-01-31" }))], [1, 16, 4]);
    let cut = ask(json!({ "limit": 3 }));
    assert_eq!((arr(&cut["batches"]).len(), &cut["more"]), (2, &json!(true)));
}

#[test]
fn clearing_the_sample_keeps_what_a_person_made() {
    let (app, _) = registered();
    let (dev, sales) = (org_id(&app, "개발팀"), org_id(&app, "영업팀"));
    let mine = call(&app, "org.add", json!({ "name": "Mine", "parent": sales }))["id"].clone();
    call(&app, "org.add", json!({ "name": "Mine", "parent": 1 }));
    let design = call(&app, "org.add", json!({ "name": "Solo", "parent": dev }))["id"].clone();
    call(&app, "register", json!({ "rows": [
        { "kind": "hire", "name": "Ana", "date": "2026-01-05", "set": { "org": mine } },
        { "kind": "hire", "name": "Bo", "date": "2026-01-05", "set": { "org": design, "lead": true } },
        { "kind": "change", "said": "Bo", "date": "2027-01-05", "set": { "org": sales, "lead": false } },
        { "kind": "change", "person": id_of(&app, "노하준"), "date": "2027-01-05", "set": { "rank": "선임" } },
    ] }));
    // Bo, and 백도담, who was registered by hand and not from the memo.
    let want = json!({ "people": 15, "moved": 2, "orgs": 2 });
    assert_eq!(call(&app, "sample.clear", json!({ "dry": true })), want);
    assert_eq!(state(&app, "")["total"], 16);
    assert_eq!(call(&app, "sample.clear", json!({})), want);
    let s = state(&app, "2027-01-05");
    let orgs: Vec<&str> = arr(&s["orgs"]).iter().map(|o| o["path"].as_str().unwrap()).collect();
    assert_eq!(orgs, ["우리 회사", "Mine", "Mine (2)", "Solo"]);
    assert_eq!((&s["sample"], &s["input"], arr(&s["people"]).len(), arr(&s["no_org"]).len()), (&json!(false), &Value::Null, 3, 2));
    assert!(app.book(&app.db().unwrap()).unwrap().check(&HashSet::new()).is_empty());
}

#[test]
fn clearing_leaves_an_empty_company() {
    let app = App::test("ko");
    call(&app, "settings.set", json!({ "company": "Co" }));
    call(&app, "sample.load", json!({}));
    call(&app, "sample.clear", json!({}));
    let s = state(&app, "");
    assert_eq!((&s["empty"], &s["sample"], &s["settings"]["company"], &call(&app, "moves", json!({ "from": "1900-01-01", "state": "live" }))["total"]), (&json!(true), &json!(false), &json!("Co"), &json!(0)));
    assert_eq!(call(&app, "sample.load", json!({}))["ok"], true);
}

#[test]
fn new_leaves_and_exits_take_the_blame_for_later_ones() {
    let p = || vec![person(1, "Ana", "2025-01-01", 2, false, "")];
    let leave = |id, from: &str, until: &str| Move { until: Some(d(until)), ..mv(id, 1, Kind::Leave, from, Set::default()) };
    let b = book(p(), vec![leave(1, "2026-03-01", "2026-04-30"), leave(2, "2026-01-01", "2026-03-31")]);
    let found = b.check(&HashSet::from([Ref::Move(2)]));
    assert_eq!((found[0].code, found[0].by, &found[0].vars[0].1), ("leave_overlap", Ref::Move(2), &"2026-03-01".to_string()));
    let exit = |id, on: &str| mv(id, 1, Kind::Exit, on, Set::default());
    let found = book(p(), vec![exit(1, "2026-06-30"), exit(2, "2026-05-31")]).check(&HashSet::from([Ref::Move(2)]));
    assert_eq!((found.len(), found[0].code, found[0].by, &found[0].vars[0].1), (1, "exit_twice", Ref::Move(2), &"2026-06-30".to_string()));
    let back = |id, on: &str| mv(id, 1, Kind::Return, on, Set::default());
    let b = book(p(), vec![mv(1, 1, Kind::Leave, "2026-01-01", Set::default()), back(2, "2026-05-01"), back(3, "2026-03-01")]);
    assert_eq!(codes(&b, &[Ref::Move(3)]), [("not_on_leave", Ref::Move(3))]);
}

/// 1,000 people in 300 orgs, everyone with a move, and 1,000 rows. The limits hold for the release build.
#[test]
fn a_large_company_stays_quick() {
    let app = App::test("ko");
    let hire = |n: i64| json!({ "kind": "hire", "name": format!("P{n}"), "date": day::write(day::plus(d("2015-01-01"), n * 4)), "org_path": [format!("Div{}", n % 20), format!("Team{}", n % 280)], "set": { "lead": n < 280, "rank": format!("R{}", n % 7) } });
    let out = call(&app, "register", json!({ "rows": (0..1000).map(hire).collect::<Vec<_>>() }));
    assert_eq!(out["ok"], true, "{out}");
    let change = |rank: &str, date: &str| (1..=1000).map(|p| json!({ "kind": "change", "person": p, "date": date, "set": { "rank": rank } })).collect::<Vec<_>>();
    assert_eq!(call(&app, "register", json!({ "rows": change("A", "2026-12-01") }))["ok"], true);
    let time = |what: &str, limit: u64, work: &dyn Fn() -> Value| {
        let t = Instant::now();
        let out = work();
        let took = t.elapsed();
        println!("{what}: {took:?}");
        assert!(took < Duration::from_millis(if cfg!(debug_assertions) { limit * 20 } else { limit }), "{what}: {took:?}");
        out
    };
    let s = time("state", 200, &|| state(&app, "2027-01-04"));
    assert_eq!((&s["total"], arr(&s["orgs"]).len()), (&json!(1000), 301));
    time("draft.add", 1000, &|| call(&app, "draft.add", json!({ "rows": change("B", "2027-01-04") })));
    let d = time("draft.row", 500, &|| call(&app, "draft.row", json!({ "id": "d500", "patch": { "set": { "lead": true } } })));
    assert_eq!((&d["n"], &d["on"]), (&json!(1000), &json!(999)));
    // Every row wrong at once is the most work.
    let broken = |n: i64| json!({ "kind": "change", "person": n, "date": "2027-01-04", "set": { "org": 1, "lead": true } });
    time("draft.add, all wrong", 500, &|| call(&app, "draft.add", json!({ "mode": "replace", "rows": (1..=1000).map(broken).collect::<Vec<_>>() })));
    time("moves", 200, &|| call(&app, "moves", json!({})));
}

#[test]
fn a_row_whose_org_is_deleted_meanwhile_can_be_sent_elsewhere() {
    let app = mine();
    let lab = call(&app, "org.add", json!({ "name": "Lab", "parent": 1 }))["id"].clone();
    call(&app, "draft.add", json!({ "rows": [{ "kind": "change", "person": 2, "date": "2027-01-04", "set": { "org": lab } }] }));
    assert_eq!(call(&app, "org.delete", json!({ "id": lab }))["ok"], true);
    let d = call(&app, "draft.get", json!({}));
    assert_eq!((row_codes(&d, "d1"), &d["on"]), (vec!["org_unknown".into()], &json!(0)));
    let d = call(&app, "draft.org", json!({ "said": "", "use": 2 }));
    assert_eq!((&on_row(&d, "d1")["set"]["org"], &d["on"]), (&json!(2), &json!(1)));
    assert_eq!(fails(&app, "draft.org", json!({ "said": "", "make": true })), "error.need");
    assert_eq!(fails(&app, "draft.who", json!({ "said": "", "person": 2 })), "error.need");
}

#[test]
fn a_corrected_name_is_put_back_with_its_batch() {
    let app = mine();
    let d = call(&app, "draft.add", json!({ "rows": [{ "kind": "info", "person": 2, "info": { "name": "Bob" } }] }));
    assert_eq!(changes(on_row(&d, "d1")), ["name Bo>Bob"]);
    let batch = call(&app, "draft.commit", json!({}))["batch"].clone();
    assert_eq!(id_of(&app, "Bob"), 2);
    call(&app, "cancel", json!({ "batch": batch }));
    assert_eq!(id_of(&app, "Bo"), 2);
}
