//! What happens by itself as time passes: alerts, renewals that come up, holidays of a new year.
use crate::alerts::{self, Known, Notice};
use crate::app::{App, Cx};
use crate::rpc::{Fault, Out, Rpc};
use crate::{contracts, dates, db, holidays, rules, works};
use chrono::Utc;
use serde_json::{Value, json};
use std::sync::Arc;

/// When what came up over night is told, all at once.
const MORNING: &str = "08:00";
const IDLE: i64 = 0;

pub fn tick(app: &Arc<App>) -> Rpc {
    for (key, vars) in run(app, Utc::now().timestamp_millis())? {
        app.host.notify(&key, vars);
    }
    holidays::keep(app);
    Ok(Value::Null)
}

/// Does what is due and gives the notices to show. When nothing is, nothing is saved, so open screens do not read again.
pub fn run(app: &Arc<App>, now: i64) -> Out<Vec<Notice>> {
    let mut notices = vec![];
    let saved = app.write(|x| {
        let (did, told) = at(x, now)?;
        notices = told;
        if did { Ok(Value::Null) } else { Err(Fault(IDLE, String::new())) }
    });
    match saved {
        Err(e) if e.0 != IDLE => return Err(e),
        _ => db::put_setting(&app.db()?, "ticked", &json!(now))?,
    }
    Ok(notices)
}

/// `ticked` is when this ran last: what lies before it is not news, whatever is changed about a contract later.
/// A clock that was turned back starts over from its new time, and `fired` keeps things from going out twice.
pub fn at(x: &Cx, now: i64) -> Out<(bool, Vec<Notice>)> {
    let today = alerts::day_of(now).unwrap_or(x.today);
    let ticked = db::setting(x.c, "ticked")?.as_i64();
    let mut did = drop_lost(x)?;
    did |= rules::raise(x, today, now, &contracts::all(x)?)?;
    did |= works::renew_by_rule(x, today, now)?;
    let (sent, mut notices) = alerts::run(x, ticked, now, &contracts::all(x)?)?;
    did |= sent;
    if let Some(notice) = morning(x, now)? {
        did = true;
        notices.push(notice);
    }
    Ok((did, notices))
}

/// Turns off what points at a field, a folder or a type that was deleted.
fn drop_lost(x: &Cx) -> Out<bool> {
    let known = Known::of(x)?;
    let mut did = false;
    for a in alerts::list(x)?.iter().filter(|a| a.active && a.kind != "event") {
        if let Some(why) = known.lost(&a.plan) {
            did |= x.c.execute("UPDATE alerts SET active = 0, why = ?2 WHERE id = ?1", (a.id, why))? > 0;
        }
    }
    for r in rules::list(x)?.iter().filter(|r| r.active) {
        if let Some(why) = known.lost(&r.plan) {
            did |= x.c.execute("UPDATE rules SET active = 0, why = ?2 WHERE id = ?1", (r.id, why))? > 0;
        }
    }
    Ok(did)
}

/// Once a day: what the rules brought up since the last time.
fn morning(x: &Cx, now: i64) -> Out<Option<Notice>> {
    let today = alerts::day_of(now).unwrap_or(x.today);
    if dates::moment(today, MORNING).is_none_or(|at| now < at) {
        return Ok(None);
    }
    let told = db::setting(x.c, "works_told")?.as_i64().unwrap_or(0).min(now);
    let rows: Vec<(String, String)> = db::all(
        x.c,
        "SELECT c.name, w.due FROM works w JOIN contracts c ON c.id = w.contract WHERE w.state = 'wait' AND w.rule IS NOT NULL AND w.at > ?1 AND w.at <= ?2 AND c.sample = 0 ORDER BY w.due = '', w.due, c.name",
        (told, now),
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let Some((name, due)) = rows.first() else { return Ok(None) };
    if x.c.execute("INSERT OR IGNORE INTO fired (what, at) VALUES (?1, ?2)", (format!("morning:{today}"), now))? == 0 {
        return Ok(None);
    }
    db::put_setting(x.c, "works_told", &json!(now))?;
    Ok(Some((alerts::by_count("notice.works", rows.len()), json!({ "n": rows.len(), "name": name, "date": due }))))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::contracts::Val;
    use crate::db::{all, count};

    pub fn time(day: &str, hm: &str) -> i64 {
        dates::moment(dates::parse(day).unwrap(), hm).unwrap()
    }

    /// The first day of the plugin is `day`, whatever the clock says.
    pub fn app(day: &str) -> Arc<App> {
        let app = App::test("ko");
        app.write(|x| {
            crate::settings::first(x)?;
            for t in ["alerts", "rules"] {
                x.c.execute(&format!("UPDATE {t} SET since = ?1"), [time(day, "00:00")])?;
            }
            Ok(Value::Null)
        })
        .unwrap();
        app
    }

    pub fn contract(app: &Arc<App>, name: &str, vals: &[(&str, &str)]) -> i64 {
        let made = app.write(|x| {
            let (folder, kind) = (contracts::basic_folder(x)?, db::one(x.c, "SELECT min(id) FROM types", [], |r| r.get(0))?.unwrap_or(1));
            let id = contracts::add(x, name, folder, kind, "ok")?;
            x.c.execute("UPDATE contracts SET created = ?2 WHERE id = ?1", (id, time("2020-01-01", "00:00")))?;
            for (k, v) in vals {
                let (value, more) = match v.split_once(' ') {
                    Some((n, unit)) => (String::new(), json!({ "n": n.parse::<i64>().unwrap(), "unit": unit })),
                    None => (v.to_string(), json!({})),
                };
                let value = if *k == "notice" && value.is_empty() {
                    let ends = dates::parse(vals.iter().find(|v| v.0 == "ends").unwrap().1).unwrap();
                    dates::iso(dates::notice(ends, more["n"].as_i64().unwrap(), more["unit"].as_str().unwrap()).unwrap())
                } else {
                    value
                };
                contracts::put(x, id, k, &Val { value, more, by: "me".into(), file: None, quote: String::new(), doubt: false, at: x.now })?;
            }
            Ok(json!(id))
        });
        made.unwrap().as_i64().unwrap()
    }

    pub fn call(app: &Arc<App>, name: &str, a: Value) -> Value {
        app.call(name, &a).unwrap_or_else(|e| panic!("{name}: {}", e.1))
    }

    pub fn fails(app: &Arc<App>, name: &str, a: Value) -> String {
        app.call(name, &a).unwrap_err().1
    }

    fn sent(app: &Arc<App>) -> Vec<Value> {
        call(app, "alerts.list", json!({}))["sent"].as_array().unwrap().clone()
    }

    fn since(app: &Arc<App>, table: &str, id: &Value, day: &str) {
        app.db().unwrap().execute(&format!("UPDATE {table} SET since = ?2 WHERE id = ?1"), (id.as_i64(), time(day, "00:00"))).unwrap();
    }

    fn keys(n: &[Notice]) -> Vec<&str> {
        n.iter().map(|n| n.0.as_str()).collect()
    }

    #[test]
    fn tells_once_at_the_moment_and_not_again_when_the_clock_goes_back() {
        let app = app("2026-12-01");
        contract(&app, "새벽 계약", &[("starts", "2026-02-01"), ("ends", "2027-01-31")]);
        app.db().unwrap().execute("DELETE FROM rules", []).unwrap();
        assert!(run(&app, time("2027-01-01", "08:59")).unwrap().is_empty());
        let rev = db::rev(&app.db().unwrap()).unwrap();
        assert!(run(&app, time("2027-01-01", "08:59") + 5).unwrap().is_empty());
        assert_eq!(db::rev(&app.db().unwrap()).unwrap(), rev);
        assert_eq!(run(&app, time("2027-01-01", "09:00")).unwrap(), [("notice.alert_1".into(), json!({ "n": 1, "name": "새벽 계약", "date": "2027-01-31" }))]);
        assert!(run(&app, time("2027-01-01", "09:01")).unwrap().is_empty());
        assert!(run(&app, time("2026-12-20", "09:00")).unwrap().is_empty());
        assert!(run(&app, time("2027-01-01", "09:00")).unwrap().is_empty());
        let one = &sent(&app)[0];
        assert_eq!((sent(&app).len(), &one["title"], &one["late"], &one["groups"][0]["key"], &one["groups"][0]["to"]), (1, &json!("종료일 30일 전"), &json!(false), &json!("30"), &json!(30)));
    }

    #[test]
    fn gathers_what_was_missed_and_only_writes_down_what_is_old() {
        let app = app("2026-12-01");
        app.db().unwrap().execute("DELETE FROM rules", []).unwrap();
        contract(&app, "오래된 것", &[("ends", "2027-01-15")]);
        contract(&app, "가까운 것", &[("ends", "2027-02-04")]);
        contract(&app, "더 먼 것", &[("ends", "2027-02-06")]);
        run(&app, time("2026-12-10", "10:00")).unwrap();
        // 30 days before 01-15 was 12-16; the other two were 01-05 and 01-07; 7 days before 01-15 was 01-08.
        let got = run(&app, time("2027-01-09", "10:00")).unwrap();
        assert_eq!(got, [("notice.late".into(), json!({ "n": 3, "name": "오래된 것", "date": "2027-01-15" }))]);
        assert_eq!(sent(&app).len(), 4);
        assert!(sent(&app).iter().all(|s| s["late"] == true));
    }

    #[test]
    fn leaves_out_what_is_not_registered_ended_or_made_up() {
        let app = app("2026-12-01");
        let ids = ["확인 대기", "종료", "예시"].map(|n| contract(&app, n, &[("ends", "2027-01-31")]));
        let c = app.db().unwrap();
        for (id, set) in ids.iter().zip(["state = 'wait'", "ended = 1", "sample = 1"]) {
            c.execute(&format!("UPDATE contracts SET {set} WHERE id = ?1"), [id]).unwrap();
        }
        assert!(run(&app, time("2027-01-01", "09:00")).unwrap().is_empty());
        assert_eq!(count(&c, "SELECT (SELECT count(*) FROM works) + (SELECT count(*) FROM sent)", []).unwrap(), 0);
    }

    #[test]
    fn a_date_moved_later_does_not_bring_back_days_gone_by() {
        let app = app("2026-12-01");
        app.db().unwrap().execute("DELETE FROM rules", []).unwrap();
        run(&app, time("2027-01-10", "10:00")).unwrap();
        contract(&app, "늦게 넣은 것", &[("ends", "2027-01-16")]);
        assert!(run(&app, time("2027-01-10", "10:01")).unwrap().is_empty());
    }

    #[test]
    fn groups_a_regular_look_without_overlap() {
        let app = app("2026-12-01");
        app.db().unwrap().execute_batch("DELETE FROM rules; DELETE FROM alerts;").unwrap();
        for ends in ["2027-01-04", "2027-01-11", "2027-01-12", "2027-02-03", "2027-04-04", "2027-01-03", "2027-04-05"] {
            contract(&app, ends, &[("ends", ends)]);
        }
        let plan = |within: i64| json!({ "folder": null, "type": null, "filter": null, "key": "ends", "every": "week", "day": 1, "time": "09:00", "within": within, "empty": true });
        let show = |within: i64, day: &str| {
            let id = call(&app, "alerts.save", json!({ "kind": "regular", "plan": plan(within) }))["id"].clone();
            since(&app, "alerts", &id, "2026-12-01");
            app.db().unwrap().execute("DELETE FROM settings WHERE key = 'ticked'", []).unwrap();
            app.db().unwrap().execute("INSERT INTO settings VALUES ('ticked', ?1)", [(time(day, "09:00") - 1).to_string()]).unwrap();
            run(&app, time(day, "09:00")).unwrap();
            let got = sent(&app)[0]["groups"].as_array().unwrap().iter().map(|g| (g["from"].as_i64().unwrap(), g["to"].as_i64().unwrap(), g["rows"].as_array().unwrap().len())).collect::<Vec<_>>();
            call(&app, "alerts.delete", json!({ "id": id }));
            got
        };
        // 2027-01-04 is a Monday.
        assert_eq!(show(90, "2027-01-04"), [(0, 7, 2), (8, 30, 2), (61, 90, 1)]);
        assert_eq!(show(5, "2027-01-04"), [(0, 5, 1)]);
        contract(&app, "45일 안", &[("ends", "2027-02-18")]);
        assert_eq!(show(45, "2027-01-04").last(), Some(&(31, 45, 1)));
    }

    #[test]
    fn tells_every_month_on_the_last_day_when_there_is_no_31st() {
        let app = app("2026-12-01");
        app.db().unwrap().execute_batch("DELETE FROM rules; DELETE FROM alerts;").unwrap();
        let plan = |empty: bool| json!({ "folder": null, "type": null, "filter": null, "key": "ends", "every": "month", "day": 31, "time": "09:00", "within": 90, "empty": empty });
        let id = call(&app, "alerts.save", json!({ "kind": "regular", "plan": plan(true) }))["id"].clone();
        since(&app, "alerts", &id, "2027-02-01");
        assert!(run(&app, time("2027-02-28", "08:00")).unwrap().is_empty());
        assert_eq!(keys(&run(&app, time("2027-02-28", "09:00")).unwrap()), ["notice.none"]);
        call(&app, "alerts.save", json!({ "id": id, "kind": "regular", "plan": plan(false) }));
        since(&app, "alerts", &id, "2027-02-01");
        assert!(run(&app, time("2027-03-31", "09:00")).unwrap().is_empty());
        assert_eq!(sent(&app).len(), 1);
    }

    #[test]
    fn tells_an_event_and_then_it_is_over() {
        let app = app("2026-12-01");
        let id = app.write(|x| Ok(json!(alerts::add_event(x, "보험 서류", "2099-06-26", 1, false)?))).unwrap();
        since(&app, "alerts", &id, "2026-12-01");
        let got = run(&app, time("2099-06-25", "09:00")).unwrap();
        assert!(got.contains(&("notice.event".into(), json!({ "name": "보험 서류", "date": "2099-06-26" }))));
        let past = json!({ "kind": "event", "plan": { "name": "지난 일", "date": "2020-01-01", "points": [{ "n": 0, "side": "on", "time": "09:00" }] } });
        assert_eq!(call(&app, "alerts.preview", past.clone())["past"], json!([0]));
        assert_eq!(fails(&app, "alerts.save", past), "srv3.bad.all_past");
    }

    #[test]
    fn checks_and_keeps_alerts() {
        let app = app("2026-12-01");
        let point = |n: i64, side: &str| json!({ "n": n, "side": side, "time": "9:00" });
        let plan = |points: Vec<Value>| json!({ "kind": "before", "plan": { "folder": null, "type": null, "filter": null, "key": "ends", "points": points } });
        assert_eq!(fails(&app, "alerts.save", plan(vec![])), "srv3.bad.points");
        assert_eq!(fails(&app, "alerts.save", plan(vec![point(0, "before"), point(0, "on")])), "srv3.bad.same_point");
        assert_eq!(fails(&app, "alerts.save", plan(vec![point(181, "before")])), "error.bad_value");
        assert_eq!(fails(&app, "alerts.save", plan((0..6).map(|n| point(n, "after")).collect())), "srv3.bad.points");
        let id = call(&app, "alerts.save", plan(vec![point(3, "on")]))["id"].clone();
        let row = |app: &Arc<App>| call(app, "alerts.list", json!({}))["rows"].as_array().unwrap().last().unwrap().clone();
        assert_eq!(row(&app)["plan"]["points"], json!([{ "n": 3, "side": "before", "time": "09:00" }]));
        let was = row(&app)["plan"].clone();
        let mut edit = plan(vec![point(5, "before")]);
        edit["id"] = id.clone();
        edit["was"] = was.clone();
        call(&app, "alerts.save", edit.clone());
        assert_eq!(call(&app, "alerts.save", edit)["conflict"]["now"]["points"][0]["n"], 5);
        call(&app, "alerts.delete", json!({ "id": id }));
        assert_eq!(fails(&app, "alerts.toggle", json!({ "id": id, "active": true })), "error.gone");
    }

    #[test]
    fn sends_a_test_now() {
        let app = app("2026-12-01");
        assert_eq!(call(&app, "alerts.test", json!({ "id": 1 })), json!({ "n": 0 }));
        contract(&app, "먼 계약", &[("ends", "2099-01-31")]);
        let left = dates::left(chrono::Local::now().date_naive(), dates::parse("2099-01-31").unwrap());
        assert_eq!(call(&app, "alerts.test", json!({ "id": 1 })), json!({ "n": 1 }));
        assert_eq!((&sent(&app)[0]["test"], &sent(&app)[0]["title"], &sent(&app)[0]["groups"][0]["to"]), (&json!(true), &json!("종료일 30일 전, 7일 전"), &json!(left)));
        assert_eq!(call(&app, "alerts.preview", json!({ "kind": "before", "plan": { "key": "ends", "points": [{ "n": 30, "side": "before", "time": "09:00" }] } })), json!({ "dates": ["2099-01-01"], "past": [], "next": "2099-01-01", "count": 1 }));
    }

    fn waiting(app: &Arc<App>) -> Vec<(String, String)> {
        all(&app.db().unwrap(), "SELECT c.name, w.due FROM works w JOIN contracts c ON c.id = w.contract WHERE w.state = 'wait' ORDER BY w.id", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap()
    }

    #[test]
    fn brings_contracts_up_after_midnight_and_tells_at_eight() {
        let app = app("2026-12-01");
        app.db().unwrap().execute("DELETE FROM alerts", []).unwrap();
        contract(&app, "종료일 기준", &[("starts", "2026-02-01"), ("ends", "2027-01-31")]);
        contract(&app, "통지 기준", &[("starts", "2026-05-01"), ("ends", "2027-04-30"), ("auto", "1"), ("notice", "89 d")]);
        contract(&app, "날짜 없음", &[]);
        assert!(run(&app, time("2026-12-31", "23:59")).unwrap().is_empty());
        assert!(run(&app, time("2027-01-01", "00:00")).unwrap().is_empty());
        assert_eq!(waiting(&app), ["종료일 기준", "통지 기준"].map(|n| (n.to_string(), "2027-01-31".to_string())));
        assert!(run(&app, time("2027-01-01", "07:59")).unwrap().is_empty());
        assert_eq!(run(&app, time("2027-01-01", "08:00")).unwrap(), [("notice.works".into(), json!({ "n": 2, "name": "종료일 기준", "date": "2027-01-31" }))]);
        assert!(run(&app, time("2027-01-01", "08:01")).unwrap().is_empty());
        app.db().unwrap().execute("DELETE FROM works", []).unwrap();
        run(&app, time("2027-01-02", "08:00")).unwrap();
        assert!(waiting(&app).is_empty(), "the same date comes up once");
    }

    #[test]
    fn what_is_registered_with_little_time_left_comes_up_at_once() {
        let app = app("2026-12-01");
        app.db().unwrap().execute("UPDATE rules SET since = ?1", [Utc::now().timestamp_millis()]).unwrap();
        let day = |n: i64| dates::iso(dates::add_days(chrono::Local::now().date_naive(), n).unwrap());
        let made = |name: &str, state: &str, vals: &[(&str, String)]| {
            let id = contract(&app, name, &vals.iter().map(|(k, v)| (*k, v.as_str())).collect::<Vec<_>>());
            app.db().unwrap().execute("UPDATE contracts SET state = ?2 WHERE id = ?1", (id, state)).unwrap();
            id
        };
        let near = made("통지가 이틀 뒤", "wait", &[("ends", day(32)), ("auto", "1".into()), ("notice", day(2))]);
        let over = made("이미 끝남", "wait", &[("ends", day(-1))]);
        let far = made("아직 멀다", "wait", &[("ends", day(200))]);
        let out = [near, over, far].map(|id| call(&app, "contracts.confirm", json!({ "id": id }))["work"].is_null());
        assert_eq!(out, [false, true, true]);
        assert_eq!(waiting(&app), [("통지가 이틀 뒤".to_string(), day(2))]);
        let id = call(&app, "contracts.add", json!({ "name": "손으로" }))["id"].clone();
        call(&app, "contracts.set", json!({ "id": id, "key": "ends", "value": day(7) }));
        assert_eq!(waiting(&app).len(), 2);
        let after = Utc::now().timestamp_millis();
        run(&app, after).unwrap();
        assert_eq!(waiting(&app).len(), 2);
    }

    #[test]
    fn leaves_out_days_before_the_rule_and_says_how_many() {
        let app = app("2027-01-05");
        contract(&app, "이미 지난 시점", &[("ends", "2027-01-31")]);
        run(&app, time("2027-01-05", "00:01")).unwrap();
        assert!(waiting(&app).is_empty());
        let today = Utc::now().date_naive();
        let day = |n: i64| dates::iso(dates::add_days(today, n).unwrap());
        contract(&app, "곧", &[("ends", &day(10))]);
        contract(&app, "석 달 안", &[("ends", &day(100))]);
        contract(&app, "아주 멀리", &[("ends", &day(400))]);
        app.db().unwrap().execute("DELETE FROM contracts WHERE name = '이미 지난 시점'", []).unwrap();
        let rule = json!({ "name": "새 규칙", "kind": "renew", "folder": null, "type": null, "filter": null, "key": "due", "n": 30, "side": "before", "about": "", "auto": false });
        assert_eq!(call(&app, "rules.preview", rule.clone()), json!({ "count": 1, "passed": 1 }));
        let made = call(&app, "rules.save", rule.clone());
        assert_eq!(made["passed"], 1);
        assert_eq!(fails(&app, "rules.save", json!({ "name": "", "kind": "do", "key": "ends", "n": 1 })), "error.name_empty");
        assert_eq!(fails(&app, "rules.save", json!({ "name": "x", "kind": "do", "key": "party", "n": 1 })), "srv3.why.field");
        let list = call(&app, "rules.list", json!({}))["rows"].clone();
        assert_eq!((&list[1]["late"], waiting(&app).len()), (&json!(1), 0));
        assert_eq!((call(&app, "rules.bring", json!({ "id": list[1]["id"] })), call(&app, "rules.bring", json!({ "id": list[1]["id"] }))), (json!({ "n": 1 }), json!({ "n": 0 })));
        assert_eq!(waiting(&app), [("곧".to_string(), day(10))]);
        let was = call(&app, "rules.list", json!({}))["rows"][1].clone();
        let mut edit = was.clone();
        edit["n"] = json!(20);
        edit["was"] = was;
        call(&app, "rules.save", edit.clone());
        assert_eq!(call(&app, "rules.save", edit)["conflict"]["now"]["n"], 20);
        for n in 0..48 {
            let mut more = rule.clone();
            more["name"] = json!(format!("규칙 {n}"));
            call(&app, "rules.save", more);
        }
        assert_eq!(fails(&app, "rules.save", rule), "error.too_many");
    }

    #[test]
    fn turns_off_what_points_at_a_deleted_field() {
        let app = app("2026-12-01");
        app.db().unwrap().execute("INSERT INTO fields (id, name, kind, by, scope) VALUES (1, '점검일', 'date', 'me', 'all')", []).unwrap();
        let id = call(&app, "rules.save", json!({ "name": "점검", "kind": "do", "key": "f1", "n": 3, "side": "after" }))["id"].clone();
        app.db().unwrap().execute("DELETE FROM fields", []).unwrap();
        run(&app, time("2027-01-01", "00:00")).unwrap();
        let row = call(&app, "rules.list", json!({}))["rows"][1].clone();
        assert_eq!((&row["id"], &row["active"], &row["why"]), (&id, &json!(false), &json!("srv3.why.field")));
        assert_eq!(fails(&app, "rules.toggle", json!({ "id": id, "active": true })), "srv3.why.field");
    }

    #[test]
    fn writes_down_one_term_by_itself_the_day_after() {
        let app = app("2026-01-01");
        app.db().unwrap().execute("DELETE FROM alerts", []).unwrap();
        let rule = call(&app, "rules.list", json!({}))["rows"][0].clone();
        let mut auto = rule.clone();
        auto["auto"] = json!(true);
        call(&app, "rules.save", auto);
        since(&app, "rules", &rule["id"], "2026-01-01");
        let id = contract(&app, "스스로 이어짐", &[("starts", "2025-07-01"), ("ends", "2026-06-30"), ("auto", "1"), ("notice", "3 m")]);
        let no = contract(&app, "이어지지 않음", &[("starts", "2025-07-01"), ("ends", "2026-06-30"), ("auto", "0")]);
        let end = |id: i64| app.read(|x| Ok(json!(contracts::get(x, id)?.vals["ends"].value))).unwrap();
        run(&app, time("2026-03-30", "12:00")).unwrap();
        assert_eq!(end(id), "2026-06-30");
        run(&app, time("2028-01-01", "00:00")).unwrap();
        assert_eq!((end(id), end(no)), (json!("2027-06-30"), json!("2026-06-30")));
        run(&app, time("2028-01-01", "00:01")).unwrap();
        run(&app, time("2028-01-01", "00:02")).unwrap();
        assert_eq!(end(id), "2027-06-30", "one term at a time");
        let done = call(&app, "works.list", json!({ "tab": "done" }))["rows"][0].clone();
        assert_eq!((&done["by"], &done["way"], &done["new_end"], &done["title"]), (&json!("auto"), &json!("renew"), &json!("2027-06-30"), &json!("1년 연장")));
        assert!(waiting(&app).iter().any(|w| w.0 == "이어지지 않음"));
    }
}
