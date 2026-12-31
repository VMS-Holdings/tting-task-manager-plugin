//! Every line of the table of rules in the spec, with its example and its edges.
use super::*;
use crate::store::calc::{DAY, weighted};
use crate::store::dups::{bare_company, phone_tail};
use crate::store::tasks::{guess_task_type, is_late};

#[test]
fn weighted_amount_rounds_each_deal() {
    let cases = [(12_500_000, 40, 5_000_000), (999, 33, 330), (1, 50, 1), (1, 20, 0), (0, 50, 0)];
    cases.iter().for_each(|(amount, prob, out)| assert_eq!(weighted(*amount, *prob), *out));
    let d = desk();
    let rec = d.rec(d.add("deal", json!({ "name": "빈 금액" })));
    assert!(rec["calc"]["weighted"].is_null());
}

#[test]
fn lane_adds_up_deals_not_the_stage() {
    let d = desk();
    d.go("stages.save", json!({ "stages": [{ "id": d.stage(0), "prob": 10 }] }));
    d.add("deal", json!({ "name": "가", "amount": 10_000 }));
    d.add("deal", json!({ "name": "나", "amount": 10_000, "prob": 20 }));
    d.add("deal", json!({ "name": "다" }));
    let lanes = d.go("board", json!({}))["lanes"].clone();
    assert_eq!((&lanes[0]["count"], &lanes[0]["total"], &lanes[0]["weighted"]), (&json!(3), &json!(20_000), &json!(3_000)));
    assert_eq!((&lanes[1]["count"], &lanes[1]["total"], &lanes[1]["weighted"]), (&json!(0), &json!(0), &json!(0)));
    let found = d.go("board", json!({ "q": "나" }))["lanes"][0].clone();
    assert_eq!((&found["count"], &found["weighted"]), (&json!(1), &json!(2_000)));
}

#[test]
fn own_chance_stays_through_stages() {
    let d = desk();
    let deal = d.add("deal", json!({ "name": "가", "amount": 100, "prob": 35 }));
    let prob = |d: &Desk| d.rec(deal)["calc"]["prob"].clone();
    for (stage, want) in [(1, 35), (WON, 100), (LOST, 0), (2, 35)] {
        d.move_to(deal, d.stage(stage));
        assert_eq!(prob(&d), want);
    }
    d.go("rec.edit", json!({ "id": deal, "set": { "prob": null } }));
    assert_eq!(prob(&d), 60);
}

#[test]
fn closes_at_the_end_of_the_month() {
    let d = desk();
    for (today, want) in [("2026-03-07", "2026-03-31"), ("2027-01-31", "2027-01-31"), ("2028-02-01", "2028-02-29")] {
        clock(today, "09:00");
        assert_eq!(d.rec(d.add("deal", json!({ "name": today })))["v"]["close"], want);
    }
    for (rule, want) in [("next_month_end", json!("2027-02-28")), ("days", json!("2027-02-10")), ("none", Value::Null)] {
        clock("2027-01-31", "09:00");
        d.go("settings.save", json!({ "close_rule": { "how": rule, "days": 10 } }));
        assert_eq!(d.rec(d.add("deal", json!({ "name": rule })))["v"]["close"], want);
    }
    d.go("settings.save", json!({ "close_rule": { "how": "month_end" } }));
    assert!(d.rec(d.add("deal", json!({ "name": "비움", "close": null })))["v"]["close"].is_null());
}

#[test]
fn ending_a_deal_closes_it_today() {
    let d = desk();
    let deal = d.add("deal", json!({ "name": "가", "close": "2027-02-01" }));
    let close = |d: &Desk| d.rec(deal)["v"]["close"].clone();
    d.move_to(deal, d.stage(WON));
    assert_eq!(close(&d), "2026-12-30");
    clock("2027-01-02", "10:00");
    d.move_to(deal, d.stage(LOST));
    assert_eq!(close(&d), "2027-01-02");
    clock("2027-01-05", "10:00");
    d.move_to(deal, d.stage(0));
    assert_eq!(close(&d), "2027-01-02");
    let won = d.stage(WON);
    assert_eq!(d.rec(d.add("deal", json!({ "name": "나", "stage": won })))["v"]["close"], "2027-01-05");
    assert_eq!(d.rec(d.add("deal", json!({ "name": "다", "stage": won, "close": "2026-11-11" })))["v"]["close"], "2026-11-11");
}

#[test]
fn numbers_of_the_view() {
    let d = desk();
    let none = d.go("numbers", json!({}));
    for key in ["all", "weighted", "open", "won", "fresh", "days"] {
        assert!(none[key]["mean"].is_null(), "{key}");
    }
    d.add("deal", json!({ "name": "가", "amount": 1_000_000, "prob": 20 }));
    d.add("deal", json!({ "name": "나", "amount": 3_000_000, "prob": 60 }));
    d.add("deal", json!({ "name": "다" }));
    let n = d.go("numbers", json!({}));
    assert_eq!((&n["all"]["sum"], &n["all"]["mean"]), (&json!(4_000_000), &json!(2_000_000)));
    let lost = d.add("deal", json!({ "name": "라", "amount": 5_000_000 }));
    d.move_to(lost, d.stage(LOST));
    let n = d.go("numbers", json!({}));
    assert_eq!((&n["weighted"]["sum"], &n["weighted"]["mean"]), (&json!(2_000_000), &json!(1_000_000)));
    assert_eq!((&n["open"]["sum"], &n["open"]["mean"]), (&json!(4_000_000), &json!(2_000_000)));
    assert_eq!((&n["won"]["sum"], &n["won"]["mean"]), (&json!(0), &Value::Null));
    d.add("deal", json!({ "name": "마", "amount": 0 }));
    assert_eq!(d.go("numbers", json!({ "q": "마" }))["all"], json!({ "sum": 0, "mean": 0, "n": 1 }));
}

#[test]
fn new_deals_since_monday() {
    let d = desk();
    // 2026-12-28 is a Monday.
    clock("2026-12-27", "23:59");
    d.add("deal", json!({ "name": "지난주", "amount": 7_000_000 }));
    clock("2026-12-28", "00:00");
    d.add("deal", json!({ "name": "가", "amount": 1_000_000 }));
    clock("2027-01-01", "12:00");
    d.add("deal", json!({ "name": "나" }));
    assert_eq!(d.go("numbers", json!({}))["fresh"], json!({ "sum": 1_000_000, "mean": 500_000, "n": 2 }));
    clock("2027-01-04", "00:00");
    assert_eq!(d.go("numbers", json!({}))["fresh"], json!({ "sum": 0, "mean": null, "n": 0 }));
}

#[test]
fn days_a_deal_takes() {
    let d = desk();
    let won = d.add("deal", json!({ "name": "성사" }));
    clock("2027-01-05", "09:00");
    d.add("deal", json!({ "name": "진행" }));
    clock("2027-01-09", "18:00");
    d.go("rec.edit", json!({ "id": won, "set": { "stage": d.stage(WON), "close": "2027-01-09" } }));
    assert_eq!(d.go("numbers", json!({}))["days"], json!({ "mean": 7.0, "n": 2 }));
    d.go("rec.edit", json!({ "id": won, "set": { "close": "2026-12-01" } }));
    assert_eq!(d.go("numbers", json!({}))["days"]["mean"], 2.0);
}

#[test]
fn last_and_next_activity() {
    let d = desk();
    let c = d.add("contact", json!({ "last": "오", "first": "유진" }));
    let calc = |d: &Desk| d.rec(c)["calc"].clone();
    assert_eq!((&calc(&d)["last_activity"], &calc(&d)["quiet_days"], &calc(&d)["contacts_n"]), (&Value::Null, &json!(0), &json!(0)));
    d.act("call", json!({ "body": "가", "at": at("2026-12-29", "15:00") }), &[c]);
    assert_eq!(calc(&d)["last_activity"], at("2026-12-29", "15:00"));
    let meeting = d.act("meeting", json!({ "body": "나", "at": at("2027-01-01", "09:00") }), &[c]);
    let off = d.act("meeting", json!({ "body": "다", "at": at("2026-12-30", "09:00"), "outcome": "canceled" }), &[c]);
    assert_eq!(calc(&d)["last_activity"], at("2026-12-29", "15:00"));
    d.act("task", json!({ "title": "내일", "due": "2026-12-31" }), &[c]);
    assert_eq!((&calc(&d)["next"]["title"], &calc(&d)["next"]["date"]), (&json!("내일"), &json!("2026-12-31")));
    d.act("task", json!({ "title": "오늘", "due": "2026-12-30" }), &[c]);
    assert_eq!(calc(&d)["next"]["title"], "오늘");
    d.act("task", json!({ "title": "지남", "due": "2026-12-29" }), &[c]);
    assert_eq!((&calc(&d)["next"]["title"], &calc(&d)["late_tasks"]), (&json!("오늘"), &json!(1)));
    clock("2027-01-01", "09:01");
    assert_eq!(calc(&d)["last_activity"], at("2027-01-01", "09:00"));
    d.go("act.edit", json!({ "id": off, "set": { "outcome": "no_show" } }));
    d.go("act.edit", json!({ "id": meeting, "set": { "outcome": "no_show" } }));
    assert_eq!(calc(&d)["last_activity"], at("2026-12-29", "15:00"));
}

#[test]
fn contacts_and_activities_are_counted_apart() {
    let d = desk();
    let c = d.add("contact", json!({ "first": "가" }));
    d.act("note", json!({ "body": "메모" }), &[c]);
    d.act("call", json!({ "body": "통화" }), &[c]);
    d.act("call", json!({ "outcome": "busy" }), &[c]);
    let task = d.act("task", json!({ "title": "할 일" }), &[c]);
    let calc = d.rec(c)["calc"].clone();
    assert_eq!((&calc["contacts_n"], &calc["activities_n"]), (&json!(2), &json!(4)));
    clock("2026-12-31", "08:00");
    d.go("act.done", json!({ "ids": [task], "done": true }));
    let calc = d.rec(c)["calc"].clone();
    assert_eq!((&calc["last_activity"], &calc["last_contact"]), (&json!(at("2026-12-31", "08:00")), &json!(at("2026-12-30", "10:00"))));
}

#[test]
fn quiet_days_go_by_dates() {
    let d = desk();
    let c = d.add("contact", json!({ "first": "가" }));
    let quiet = |d: &Desk| d.rec(c)["calc"]["quiet_days"].clone();
    clock("2027-01-01", "00:01");
    assert_eq!(quiet(&d), 2);
    d.act("call", json!({ "body": "x", "at": at("2026-12-27", "23:50") }), &[c]);
    clock("2026-12-30", "00:05");
    assert_eq!(quiet(&d), 3);
    clock("2026-12-27", "23:59");
    assert_eq!(quiet(&d), 0);
}

/// Won deals that stayed in the first stage for these many days, all by one owner.
fn won(d: &Desk, owner: &str, days: &[i64]) {
    let start = at("2026-01-05", "00:00");
    for n in days {
        NOW.set(Some(start));
        let deal = d.add("deal", json!({ "name": "성사", "owner": owner }));
        NOW.set(Some(start + n * DAY));
        d.move_to(deal, d.stage(WON));
    }
}

/// Whether a deal of `owner` is stuck after `days` in the first stage.
fn stuck(d: &Desk, owner: &str, days: f64) -> bool {
    let start = at("2026-06-01", "00:00");
    NOW.set(Some(start));
    let deal = d.add("deal", json!({ "name": "진행", "owner": owner }));
    NOW.set(Some(start + (days * DAY as f64) as i64));
    d.rec(deal)["calc"]["stuck"] == true
}

#[test]
fn stuck_is_a_fifth_over_the_usual_time() {
    let d = desk();
    won(&d, "나", &[5, 10]);
    assert!(!stuck(&d, "나", 100.0));
    won(&d, "나", &[15]);
    assert!(!stuck(&d, "나", 12.0));
    assert!(stuck(&d, "나", 12.1));
    // Others have fewer than three of their own, so everyone's count.
    won(&d, "가온", &[40]);
    assert!(!stuck(&d, "가온", 20.0));
    assert!(stuck(&d, "가온", 21.1));
    assert!(stuck(&d, "나", 12.1));
}

#[test]
fn stuck_needs_over_a_day_and_an_open_stage() {
    let d = desk();
    won(&d, "나", &[0, 0, 0]);
    assert!(!stuck(&d, "나", 1.0));
    assert!(stuck(&d, "나", 1.01));
    let deal = d.add("deal", json!({ "name": "끝", "owner": "나", "stage": d.stage(WON) }));
    clock("2027-12-30", "10:00");
    assert_eq!(d.rec(deal)["calc"]["stuck"], false);
}

#[test]
fn visits_to_a_stage_add_up() {
    let d = desk();
    let start = at("2026-01-05", "00:00");
    for _ in 0..3 {
        NOW.set(Some(start));
        let deal = d.add("deal", json!({ "name": "오감", "owner": "나" }));
        for (day, stage) in [(4, 1), (5, 0), (11, WON)] {
            NOW.set(Some(start + day * DAY));
            d.move_to(deal, d.stage(stage));
        }
    }
    assert!(!stuck(&d, "나", 12.0));
    assert!(stuck(&d, "나", 12.1));
}

#[test]
fn relations_only_move_forward() {
    let d = desk();
    let life = |d: &Desk, id: i64| d.rec(id)["v"]["lifecycle"].clone();
    let with = |l: Value| d.add("contact", json!({ "first": "가", "lifecycle": l }));
    let (lead, customer, none, other) = (with(json!("lead")), with(json!("customer")), with(Value::Null), with(json!("other")));
    let deal = d.add_to("deal", json!({ "name": "거래" }), &[lead, customer, none, other]);
    assert_eq!([life(&d, lead), life(&d, customer), life(&d, none), life(&d, other)], ["opportunity", "customer", "opportunity", "other"]);
    d.move_to(deal, d.stage(WON));
    assert_eq!(life(&d, lead), "customer");
    d.move_to(deal, d.stage(0));
    d.go("rec.trash", json!({ "ids": [deal] }));
    assert_eq!(life(&d, lead), "customer");
    let later = with(json!("lead"));
    d.go("rec.add", json!({ "kind": "deal", "v": { "name": "실패", "stage": d.stage(LOST), "lost_reason": "x" }, "links": [later] }));
    assert_eq!(life(&d, later), "lead");
    let how = d.go("history", json!({ "id": lead, "field": "lifecycle" }))["rows"][0]["how"].clone();
    assert_eq!(how, "auto");
}

#[test]
fn an_activity_is_offered_to_what_belongs_together() {
    let d = desk();
    let company = d.add("company", json!({ "name": "새벽물류" }));
    let c = d.add_to("contact", json!({ "first": "유진" }), &[company]);
    let deals: Vec<i64> = (0..6)
        .map(|n| {
            clock("2026-12-30", &format!("10:0{n}"));
            d.add_to("deal", json!({ "name": format!("거래{n}") }), &[c, company])
        })
        .collect();
    let links = |id: i64| d.go("act.links", json!({ "ids": [id] }))["links"].as_array().unwrap().iter().map(super::id).collect::<Vec<_>>();
    assert_eq!(links(c), [c, company, deals[5], deals[4], deals[3], deals[2], deals[1]]);
    assert_eq!(links(company), [company, deals[5], deals[4], deals[3], deals[2], deals[1]]);
    d.move_to(deals[5], d.stage(WON));
    assert_eq!(links(company), [company, deals[4], deals[3], deals[2], deals[1], deals[0]]);
    assert_eq!(links(deals[5]), [deals[5], company]);
}

fn next_due(d: &Desk, task: i64, today: &str) -> (i64, Value) {
    clock(today, "10:00");
    let next = d.go("act.done", json!({ "ids": [task], "done": true }))["next"][0].as_i64().unwrap();
    let rows = d.go("tasks", json!({ "tab": "all" }))["rows"].clone();
    (next, rows.as_array().unwrap().iter().find(|t| t["id"] == next).unwrap()["due"].clone())
}

#[test]
fn repeats_count_from_the_first_day() {
    let d = desk();
    let every = |unit: &str, due: &str| d.act("task", json!({ "title": unit, "due": due, "repeat": { "every": 1, "unit": unit } }), &[]);
    let (feb, due) = next_due(&d, every("month", "2027-01-31"), "2027-01-31");
    assert_eq!(due, "2027-02-28");
    assert_eq!(next_due(&d, feb, "2027-02-28").1, "2027-03-31");
    assert_eq!(next_due(&d, every("year", "2028-02-29"), "2028-02-29").1, "2029-02-28");
    assert_eq!(next_due(&d, every("month", "2026-12-30"), "2026-12-30").1, "2027-01-30");
    // Missed ones are not made up for.
    assert_eq!(next_due(&d, every("week", "2026-12-01"), "2026-12-30").1, "2027-01-05");
}

#[test]
fn a_passed_day_brings_up_one_next() {
    let d = desk();
    let task = d.act("task", json!({ "title": "재고", "due": "2026-12-30", "repeat": { "every": 1, "unit": "day" } }), &[]);
    let dues = |d: &Desk| {
        d.go("tasks", json!({ "tab": "all" }))["rows"].as_array().unwrap().iter().map(|t| t["due"].as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    d.go("boot", json!({}));
    assert_eq!(dues(&d), ["2026-12-30"]);
    clock("2027-01-10", "10:00");
    let rolled = || crate::store::roll(&cx::Cx::new(&d.0, How::Auto), &d.0.db().unwrap()).unwrap();
    assert_eq!([rolled(), rolled()], [true, false]);
    d.go("boot", json!({}));
    assert_eq!(dues(&d), ["2026-12-30", "2027-01-10"]);
    assert_eq!(d.go("act.done", json!({ "ids": [task], "done": true }))["next"], json!([]));
    d.go("act.done", json!({ "ids": [task], "done": false }));
    assert_eq!(dues(&d).len(), 2);
}

#[test]
fn deleting_one_of_a_series_or_all_that_follow() {
    let d = desk();
    let add = || d.act("task", json!({ "title": "재고", "due": "2026-12-31", "repeat": { "every": 1, "unit": "week" } }), &[]);
    let left = |d: &Desk| d.go("tasks", json!({ "tab": "all" }))["counts"]["all"].clone();
    let one = add();
    d.go("act.trash", json!({ "ids": [one] }));
    assert_eq!(left(&d), 1);
    d.go("act.trash", json!({ "ids": [d.go("tasks", json!({ "tab": "all" }))["rows"][0]["id"]], "series": true }));
    clock("2027-03-01", "10:00");
    d.go("boot", json!({}));
    assert_eq!(left(&d), 0);
}

#[test]
fn follow_up_days() {
    let day = |s: &str| cx::day(s).unwrap();
    assert_eq!(cx::iso(cx::months_on(day("2027-01-31"), 1)), "2027-02-28");
    assert_eq!(cx::iso(cx::months_on(day("2026-12-30"), 1)), "2027-01-30");
    let d = desk();
    let c = d.add("contact", json!({ "last": "오", "first": "유진" }));
    let got = d.go("act.add", json!({ "type": "call", "links": [c], "body": "통화", "follow": { "due": "2027-01-06" } }));
    let task = d.act_of(c, got["task"].as_i64().unwrap());
    assert_eq!((&task["title"], &task["due"], &task["links"][0]["id"]), (&json!("오유진 후속 연락"), &json!("2027-01-06"), &json!(c)));
}

#[test]
fn late_when_the_day_or_the_time_is_over() {
    let now = at("2026-12-30", "15:00");
    assert!(is_late("2026-12-29", None, now));
    assert!(!is_late("2026-12-30", None, at("2026-12-30", "23:59")));
    assert!(is_late("2026-12-30", Some("14:59"), now));
    assert!(!is_late("2026-12-30", Some("15:00"), now));
    let d = desk();
    for (title, due) in [("어제", json!("2026-12-29")), ("오늘", json!("2026-12-30")), ("내일", json!("2026-12-31")), ("언제든", Value::Null)]
    {
        d.act("task", json!({ "title": title, "due": due }), &[]);
    }
    assert_eq!(d.go("tasks", json!({ "tab": "late" }))["counts"], json!({ "all": 4, "today": 1, "late": 1, "coming": 1, "done": 0 }));
}

#[test]
fn kind_of_task_by_its_title() {
    for (title, want) in [
        ("견적 전화하기", "call"),
        ("Call back", "call"),
        ("locally made", "todo"),
        ("메일 보내기", "email"),
        ("E-mail the quote", "email"),
        ("メールを送る", "email"),
        ("给客户打电话", "call"),
        ("Llamar a Eva", "call"),
        ("견본 받기", "todo"),
    ] {
        assert_eq!(guess_task_type(title), want, "{title}");
    }
}

#[test]
fn names_and_phones_that_mean_the_same() {
    assert_eq!(bare_company("(주)한빛상사"), bare_company("한빛 상사"));
    assert_ne!(bare_company("주식회사 새벽"), bare_company("새벽상사"));
    assert_eq!(bare_company("Dawn Co., Ltd."), "dawn");
    assert_eq!(bare_company("㈜"), "");
    assert_eq!(phone_tail("010-0000-1234"), phone_tail("+82 10 0000 1234"));
    assert_eq!(phone_tail("1234"), None);
}

#[test]
fn changing_a_finished_one_leaves_the_series_alone() {
    let d = desk();
    let task = d.act("task", json!({ "title": "연락", "due": "2026-12-30", "repeat": { "every": 1, "unit": "week" } }), &[]);
    let next = d.go("act.done", json!({ "ids": [task], "done": true }))["next"][0].as_i64().unwrap();
    d.go("act.edit", json!({ "id": task, "set": { "due": "2026-12-29" } }));
    let after = d.go("act.done", json!({ "ids": [next], "done": true }))["next"][0].as_i64().unwrap();
    let rows = d.go("tasks", json!({ "tab": "all" }))["rows"].clone();
    let due = rows.as_array().unwrap().iter().find(|t| t["id"] == after).unwrap()["due"].clone();
    assert_eq!(due, "2027-01-13");
}
