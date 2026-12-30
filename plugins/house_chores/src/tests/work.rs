use super::*;
use crate::notices;

const TODAY: &str = "2026-12-30";
const TOMORROW: &str = "2026-12-31";

fn points(h: &Home, span: &str) -> Vec<(i64, i64, i64)> {
    let rows = h.call("board", json!({ "span": span }))["rows"].clone();
    rows.as_array().unwrap().iter().map(|r| (r["member"].as_i64().unwrap(), r["rank"].as_i64().unwrap(), r["points"].as_i64().unwrap())).collect()
}

fn told(h: &Home) -> Value {
    h.app.write(None, |d| Ok(notices::due(d)?.into_iter().map(|(key, vars)| json!([key, vars])).collect())).unwrap()
}

#[test]
fn starts_empty_and_makes_one_leader() {
    let app = App::test("ko");
    let s = state(&app);
    assert_eq!((&s["me"], &s["need"], &s["floor"], s["tasks"].as_array().unwrap().len()), (&Value::Null, &json!(0), &json!(0), 0));
    assert_eq!(call(&app, "day", json!({}))["points"], json!({ "done": 0, "total": 0, "pct": 0 }));
    assert_eq!(error(&app, "room.add", json!({ "kind": "kitchen", "name": "주방" })), "error.member");
    assert_eq!(error(&app, "start", json!({ "name": "  " })), "error.name");
    let one = call(&app, "start", json!({ "name": " Ana " }));
    assert_eq!(call(&app, "start", json!({ "name": "Ana" })), one);
    let s = state(&app);
    assert_eq!((&s["me"], &s["members"][0]["role"], &s["members"][0]["name"]), (&one["id"], &json!("leader"), &json!("Ana")));
    assert_eq!(s["members"][0]["points"], json!([5, 5, 5, 5, 5, 5, 5]));
}

#[test]
fn checks_what_people_type() {
    let h = home();
    let add = |t: Value| h.error("task.add", json!({ "room": h.room, "task": t }));
    let good = json!({ "name": "a", "type": "repeat", "every": 1, "unit": "day", "effort": 1 });
    let with = |k: &str, v: Value| {
        let mut t = good.clone();
        t[k] = v;
        t
    };
    for bad in [json!(0), json!(-1), json!(1000), Value::Null, json!(1.5)] {
        assert_eq!(add(with("every", bad)), "error.every");
    }
    assert_eq!(add(with("unit", json!("hour"))), "error.every");
    assert_eq!(add(with("name", json!(" "))), "error.name");
    assert_eq!(add(with("name", json!("a".repeat(61)))), "error.name_long");
    assert_eq!(add(with("effort", json!(4))), "error.effort");
    assert_eq!(add(with("memo", json!("가".repeat(501)))), "error.memo");
    assert_eq!(add(with("days", json!([]))), "error.days");
    assert_eq!(add(with("days", json!([7]))), "error.days");
    assert_eq!(add(with("months", json!([]))), "error.months");
    assert_eq!(add(with("members", json!([99]))), "error.member");
    for due in ["2026-12-29", "2027-02-30", ""] {
        assert_eq!(add(json!({ "name": "a", "type": "once", "due": due, "effort": 1 })), "error.due");
    }
    assert_eq!(h.error("task.add", json!({ "room": 99, "task": good })), "error.room");
    assert_eq!(h.error("room.add", json!({ "kind": "attic", "name": "x" })), "error.room");
    assert_eq!(h.error("member.add", json!({ "name": "ana" })), "error.name_taken");
    assert_eq!(h.error("member.add", json!({ "name": "a".repeat(21) })), "error.name_long");
    assert_eq!(h.error("member.add", json!({ "name": "D", "photo": "https://example.com/a.png" })), "error.image");
    assert_eq!(h.error("member.points", json!({ "id": h.ana, "weekday": 0, "points": 100 })), "error.points");
    // One bad task of several saves none.
    let two = json!({ "room": h.room, "tasks": [good, with("effort", json!(0))] });
    assert_eq!(h.error("task.add", two), "error.effort");
    assert_eq!(state(&h.app)["tasks"], json!([]));
}

#[test]
fn limits_the_size_of_the_house() {
    let h = home();
    for n in 4..=20 {
        h.call("member.add", json!({ "name": format!("M{n}") }));
    }
    assert_eq!(h.error("member.add", json!({ "name": "M21" })), "error.many_members");
    for n in 2..=60 {
        h.call("room.add", json!({ "kind": "custom", "name": format!("R{n}") }));
    }
    assert_eq!(h.error("room.add", json!({ "kind": "custom", "name": "R61" })), "error.many_rooms");
    let tasks: Vec<Value> = (0..1000).map(|n| json!({ "name": format!("T{n}"), "type": "demand", "effort": 1 })).collect();
    h.call("task.add", json!({ "room": h.room, "tasks": tasks }));
    assert_eq!(h.error("task.add", json!({ "room": h.room, "task": tasks[0] })), "error.many_tasks");
}

#[test]
fn shows_a_task_as_it_stands() {
    let h = home();
    let two = h.task("two", json!({ "every": 2 }));
    let four = h.task("four", json!({ "every": 2, "state": 0 }));
    let rest = h.task("rest", json!({ "months": [2, 4] }));
    let once = h.task("once", json!({ "type": "once", "due": "2027-01-03", "rotate": true, "days": [1] }));
    let demand = h.task("demand", json!({ "type": "demand", "must": true }));
    let t = h.get(two);
    assert_eq!((&t["clean"], &t["last_day"], &t["state"], &t["late"]), (&json!(60), &json!("2026-12-29"), &json!(0.5), &json!(false)));
    assert_eq!(h.get(four)["clean"], 20);
    let t = h.get(rest);
    assert_eq!((&t["paused"], &t["resumes"], &t["clean"]), (&json!(true), &json!(2), &Value::Null));
    let t = h.get(once);
    assert_eq!((&t["type"], &t["clean"], &t["rotate"], &t["days"], &t["last"]), (&json!("once"), &json!(100), &json!(false), &Value::Null, &Value::Null));
    let t = h.get(demand);
    assert_eq!((&t["type"], &t["clean"], &t["must"]), (&json!("demand"), &Value::Null, &json!(false)));
    // The average of 60, 20 and 100. What rests or is done when needed does not count.
    let room = &state(&h.app)["rooms"][0];
    assert_eq!((&room["clean"], &room["count"]), (&json!(60), &json!(5)));
    at(&h.app, "2027-01-02T11:00");
    // Due on the 30th: three days late.
    assert_eq!(h.get(four)["late"], true);
    assert_eq!(h.get(two)["late"], false);
}

#[test]
fn adds_up_what_a_week_needs() {
    let h = home();
    h.task("a", json!({ "every": 2 }));
    h.task("b", json!({ "effort": 3 }));
    h.task("c", json!({ "months": [6] }));
    h.task("d", json!({ "type": "once", "due": TODAY, "effort": 3 }));
    let s = state(&h.app);
    assert_eq!([&s["need"], &s["have"], &s["short"], &s["floor"]], [25, 105, 0, 1]);
    for m in [h.ana, h.bo, h.cy] {
        for day in 0..7 {
            h.call("member.points", json!({ "id": m, "weekday": day, "points": if m == h.ana { 2 } else { 1 } }));
        }
    }
    // 4 a week for 28 points, so 3 are left over: nothing is missing.
    assert_eq!((&state(&h.app)["have"], &state(&h.app)["short"]), (&json!(28), &json!(0)));
    h.call("member.points", json!({ "id": h.ana, "weekday": 0, "points": 0 }));
    h.call("member.points", json!({ "id": h.ana, "weekday": 1, "points": 0 }));
    h.call("member.points", json!({ "id": h.ana, "weekday": 2, "points": 0 }));
    h.call("member.points", json!({ "id": h.bo, "weekday": 2, "points": 0 }));
    assert_eq!(state(&h.app)["short"], 4);
}

#[test]
fn points_make_the_plan_again_at_the_next_look() {
    let h = home();
    let t = h.task("a", json!({ "members": [h.ana] }));
    assert_eq!(h.lines(TODAY), [(t, h.ana)]);
    h.call("member.points", json!({ "id": h.ana, "weekday": 2, "points": 0 }));
    let before = h.call("rev", json!({}))["rev"].as_i64().unwrap();
    assert_eq!(h.lines(TODAY), []);
    assert_eq!(h.call("rev", json!({}))["rev"], before);
    for day in 0..7 {
        h.call("member.points", json!({ "id": h.ana, "weekday": day, "points": 0 }));
    }
    assert_eq!(h.call("day", json!({}))["zero"], true);
}

#[test]
fn done_moves_the_last_time_the_points_and_the_plan() {
    let h = home();
    let t = h.task("a", json!({ "every": 7, "effort": 3, "state": 0, "members": [h.ana] }));
    assert_eq!(h.lines(TODAY), [(t, h.ana)]);
    // Somebody else does it: it leaves Ana's day and the points are Bo's.
    h.me(h.bo);
    assert_eq!(h.call("done", json!({ "task": t }))["points"], 3);
    let day = h.call("day", json!({ "all": true }));
    assert_eq!((&day["rows"], &day["did"][0]["member"], &day["points"]), (&json!([]), &json!(h.bo), &json!({ "done": 3, "total": 3, "pct": 100 })));
    assert_eq!((&day["loads"][h.bo.to_string()], &day["loads"][h.ana.to_string()]), (&json!({ "used": 3, "cap": 5 }), &json!({ "used": 0, "cap": 5 })));
    assert_eq!((&h.get(t)["clean"], &h.get(t)["done_today"]), (&json!(100), &json!(true)));
    assert_eq!(points(&h, "week"), [(h.bo, 1, 3), (h.ana, 2, 0), (h.cy, 2, 0)]);
    // Once more only when asked for.
    assert_eq!(h.call("done", json!({ "task": t })), json!({ "again": true, "day": TODAY }));
    h.call("done", json!({ "task": t, "again": true }));
    assert_eq!(points(&h, "all")[0], (h.bo, 1, 6));
    assert_eq!(h.error("done", json!({ "task": 99 })), "error.gone");
}

#[test]
fn an_older_day_never_moves_the_last_time_back() {
    let h = home();
    let t = h.task("a", json!({ "every": 2, "state": 0 }));
    h.call("done", json!({ "task": t, "day": "2026-12-29" }));
    assert_eq!((&h.get(t)["last_day"], &h.get(t)["done_today"]), (&json!("2026-12-29"), &json!(false)));
    // It is not due today any more, so today's line goes too.
    assert_eq!(h.lines(TODAY), []);
    h.call("done", json!({ "task": t, "day": "2026-12-28" }));
    assert_eq!(h.get(t)["last_day"], "2026-12-29");
    assert_eq!(h.call("done", json!({ "task": t, "day": "2026-12-28" }))["again"], true);
    for day in ["2026-12-31", "2025-12-29", "2026-02-30"] {
        assert_eq!(h.error("done", json!({ "task": t, "day": day })), "error.day");
    }
    h.call("done", json!({ "task": t, "day": "2025-12-30" }));
    let newest = h.call("records", json!({}))["days"][0]["slips"][0]["rooms"][0]["lines"][0]["id"].clone();
    h.call("record.delete", json!({ "id": newest }));
    assert_eq!(h.get(t)["last_day"], "2026-12-28");
}

#[test]
fn a_daily_task_done_late_for_yesterday_stays_on_today() {
    let h = home();
    let t = h.task("a", json!({}));
    h.call("done", json!({ "task": t, "day": "2026-12-29" }));
    assert_eq!(h.lines(TODAY).len(), 1);
}

#[test]
fn done_on_a_later_day_counts_today_and_plans_from_tomorrow() {
    let h = home();
    let weekly = h.task("weekly", json!({ "every": 1, "unit": "week", "state": 0.9, "members": [h.ana] }));
    let other = h.task("other", json!({ "state": 0, "members": [h.ana] }));
    let day = "2027-01-05";
    let before = h.row(TODAY, other);
    assert_ne!(h.row(day, weekly), Value::Null);
    h.call("done", json!({ "task": weekly }));
    assert_eq!(h.row(day, weekly), Value::Null);
    assert_eq!(h.get(weekly)["last_day"], TODAY);
    assert_eq!(h.row(TODAY, other), before);
}

#[test]
fn a_task_to_do_once_leaves_and_comes_back_with_its_record() {
    let h = home();
    let t = h.task("once", json!({ "type": "once", "due": TODAY }));
    let row = h.row(TODAY, t);
    h.call("plan.pin", json!({ "id": row["id"], "pinned": true }));
    let record = h.call("done", json!({ "task": t }))["record"].clone();
    assert_eq!((h.get(t), h.lines(TODAY)), (Value::Null, vec![]));
    assert_eq!(h.call("day", json!({}))["did"][0]["name"], "once");
    assert_eq!(h.error("done", json!({ "task": t })), "error.gone");
    h.call("record.delete", json!({ "id": record }));
    assert_eq!(h.get(t)["name"], "once");
    assert_eq!(h.lines(TODAY).len(), 1);
    assert_eq!(h.error("record.delete", json!({ "id": record })), "error.gone");
}

#[test]
fn a_task_done_when_needed_is_never_planned_by_itself() {
    let h = home();
    let t = h.task("demand", json!({ "type": "demand" }));
    assert!(h.lines(TODAY).is_empty() && h.lines(TOMORROW).is_empty());
    h.call("plan.add", json!({ "day": TODAY, "member": h.bo, "tasks": [t] }));
    assert_eq!(h.lines(TODAY), [(t, h.bo)]);
    h.call("done", json!({ "task": t }));
    assert_eq!((h.lines(TODAY), h.get(t)["done_today"].clone()), (vec![], json!(true)));
    at(&h.app, "2026-12-31T09:00");
    assert_eq!((&h.get(t)["done_today"], &h.get(t)["last_day"]), (&json!(false), &json!(TODAY)));
}

#[test]
fn a_check_ends_what_a_limited_person_did() {
    let h = home();
    let t = h.task("a", json!({ "every": 3, "effort": 2, "state": 0, "members": [h.cy], "rotate": true }));
    let row = h.row(TODAY, t);
    h.me(h.cy);
    let got = h.call("done", json!({ "task": t }));
    assert_eq!(got["wait"], true);
    let x = h.get(t);
    assert_eq!((&x["wait"]["member"], &x["done_today"], &x["clean"]), (&json!(h.cy), &json!(false), &json!(20)));
    let day = h.call("day", json!({}));
    assert_eq!((&day["rows"], &day["did"][0]["waiting"], &day["points"]["pct"]), (&json!([]), &json!(true), &json!(100)));
    assert_eq!(points(&h, "all").iter().map(|p| p.2).sum::<i64>(), 0);
    assert_eq!(h.error("review", json!({ "record": got["record"], "ok": true })), "error.not_allowed");
    h.me(h.ana);
    assert_eq!(h.error("done", json!({ "task": t })), "error.waiting");
    h.call("plan.replan", json!({}));
    assert!(h.lines(TODAY).is_empty() && h.lines(TOMORROW).is_empty());
    assert_eq!(h.call("waiting", json!({}))["rooms"][0]["rows"][0]["name"], "a");
    // Turned down on the same day the line is back, the same as before.
    assert_eq!(h.call("review", json!({ "record": got["record"], "ok": false }))["points"], 0);
    assert_eq!(h.row(TODAY, t)["task"], row["task"]);
    assert_eq!(h.error("review", json!({ "record": got["record"], "ok": true })), "error.handled");
    // Accepted the next day, it counts from when it was done.
    h.me(h.cy);
    let got = h.call("done", json!({ "task": t }));
    at(&h.app, "2026-12-31T09:00");
    h.me(h.bo);
    assert_eq!(h.call("review", json!({ "record": got["record"], "ok": true }))["points"], 2);
    assert_eq!((&h.get(t)["last_day"], &h.get(t)["wait"]), (&json!(TODAY), &Value::Null));
    assert_eq!(h.lines("2027-01-02"), [(t, h.cy)]);
    assert_eq!(h.error("review", json!({ "record": got["record"], "ok": false })), "error.handled");
}

#[test]
fn work_turned_down_a_day_later_is_planned_again() {
    let h = home();
    let t = h.task("a", json!({ "every": 7, "state": 0, "members": [h.cy] }));
    let row = h.row(TODAY, t);
    h.call("plan.pin", json!({ "id": row["id"], "pinned": true }));
    h.me(h.cy);
    let got = h.call("done", json!({ "task": t }));
    at(&h.app, "2026-12-31T09:00");
    h.me(h.ana);
    assert!(h.lines(TOMORROW).is_empty());
    h.call("review", json!({ "record": got["record"], "ok": false }));
    assert_eq!(h.lines(TOMORROW), [(t, h.cy)]);
}

#[test]
fn the_turn_passes_on_and_back() {
    let h = home();
    let t = h.task("a", json!({ "rotate": true }));
    assert_eq!((&h.get(t)["turn"], &h.get(t)["mine"]), (&json!(h.ana), &json!(true)));
    let record = h.call("done", json!({ "task": t }))["record"].clone();
    assert_eq!((&h.get(t)["turn"], &h.get(t)["mine"]), (&json!(h.bo), &json!(false)));
    assert_eq!(h.lines(TOMORROW), [(t, h.bo)]);
    h.call("record.delete", json!({ "id": record }));
    assert_eq!(h.get(t)["turn"], h.ana);
    // Cy does it out of turn: the one after Cy is next. Written down for an older day it changes nothing.
    h.call("task.update", json!({ "id": t, "room": h.room, "task": { "name": "a", "every": 1, "unit": "day", "effort": 1, "rotate": true, "turn": h.cy } }));
    assert_eq!(h.get(t)["turn"], h.cy);
    h.me(h.bo);
    h.call("done", json!({ "task": t }));
    assert_eq!(h.get(t)["turn"], h.cy);
    h.call("done", json!({ "task": t, "day": "2026-12-20" }));
    assert_eq!(h.get(t)["turn"], h.cy);
    // The one whose turn it is leaves.
    h.me(h.ana);
    h.call("member.delete", json!({ "id": h.cy }));
    assert_eq!(h.get(t)["turn"], h.ana);
}

#[test]
fn removing_a_person_keeps_what_they_finished() {
    let h = home();
    let mine = h.task("mine", json!({ "members": [h.bo], "state": 0 }));
    let both = h.task("both", json!({ "members": [h.bo, h.cy], "every": 9, "state": 0 }));
    h.call("room.update", json!({ "id": h.room, "kind": "kitchen", "name": "주방", "members": [h.cy] }));
    h.me(h.bo);
    h.call("done", json!({ "task": mine }));
    h.me(h.cy);
    h.call("done", json!({ "task": both }));
    assert_eq!(state(&h.app)["waiting"], 1);
    assert_eq!(h.error("member.delete", json!({ "id": h.bo })), "error.not_allowed");
    h.me(h.bo);
    assert_eq!(h.error("member.delete", json!({ "id": h.cy })), "error.leader_only");
    h.me(h.ana);
    assert_eq!(h.error("member.delete", json!({ "id": h.ana })), "error.leader_stays");
    h.call("member.delete", json!({ "id": h.bo }));
    h.call("member.delete", json!({ "id": h.cy }));
    let s = state(&h.app);
    assert_eq!((&s["waiting"], &s["rooms"][0]["members"]), (&json!(0), &json!([])));
    assert_eq!((&h.get(mine)["follow"], &h.get(mine)["members"], &h.get(both)["able"]), (&json!(true), &json!([]), &json!([])));
    let slip = h.call("records", json!({}))["days"][0]["slips"][0].clone();
    assert_eq!((&slip["member"], &slip["name"]), (&Value::Null, &json!("Bo")));
    assert_eq!(points(&h, "all"), [(h.ana, 1, 0)]);
    assert_eq!(h.lines(TODAY), [(both, h.ana)]);
    assert_eq!(h.error("member.delete", json!({ "id": h.bo })), "error.gone");
}

#[test]
fn the_screen_falls_back_to_the_leader() {
    let h = home();
    h.me(h.bo);
    assert_eq!(state(&h.app)["me"], h.bo);
    let by_ana = h.app.write(Some(h.ana), |d| crate::app::change(d, "member.delete", &json!({ "id": h.bo })));
    assert!(by_ana.is_ok());
    assert_eq!(state(&h.app)["me"], h.ana);
    assert_eq!(h.error("view.set", json!({ "me": h.bo })), "error.member");
}

#[test]
fn a_limited_person_does_only_their_own_work() {
    let h = home();
    let t = h.task("a", json!({ "members": [h.ana] }));
    let own = h.task("own", json!({ "members": [h.cy] }));
    let row = h.row(TODAY, t)["id"].clone();
    h.me(h.cy);
    let task = json!({ "name": "x", "type": "demand", "effort": 1 });
    for (method, args) in [
        ("room.add", json!({ "kind": "kitchen", "name": "x" })),
        ("room.copy", json!({ "from": h.room, "name": "x" })),
        ("room.update", json!({ "id": h.room, "kind": "kitchen", "name": "x" })),
        ("room.delete", json!({ "id": h.room })),
        ("task.add", json!({ "room": h.room, "task": task })),
        ("task.update", json!({ "id": t, "room": h.room, "task": task })),
        ("task.delete", json!({ "id": t })),
        ("member.add", json!({ "name": "D" })),
        ("member.update", json!({ "id": h.cy, "name": "D" })),
        ("member.delete", json!({ "id": h.bo })),
        ("member.points", json!({ "id": h.cy, "weekday": 0, "points": 0 })),
        ("member.alarm", json!({ "id": h.ana, "alarm": "19:00" })),
        ("plan.give", json!({ "id": row, "to": h.bo })),
        ("plan.add", json!({ "day": TODAY, "member": h.cy, "tasks": [t] })),
        ("plan.remove", json!({ "id": row })),
        ("plan.restore", json!({ "undo": {} })),
        ("plan.pin", json!({ "id": row, "pinned": true })),
        ("plan.remind", json!({ "id": row, "at": "19:00" })),
        ("plan.replan", json!({})),
        ("record.delete", json!({ "id": 1 })),
        ("bulk.read", json!({ "text": "x" })),
        ("bulk.add", json!({ "rows": [task] })),
        ("split.read", json!({})),
        ("split.apply", json!({ "rows": [] })),
        ("tell.read", json!({ "text": "x" })),
        ("tell.apply", json!({ "moves": [], "dones": [] })),
        ("sample.clear", json!({})),
    ] {
        assert_eq!(h.error(method, args), "error.not_allowed", "{method}");
    }
    h.call("member.alarm", json!({ "id": h.cy, "alarm": "19:00" }));
    let day = h.call("day", json!({ "all": true }));
    assert_eq!(day["rows"].as_array().unwrap().iter().map(|r| &r["task"]).collect::<Vec<_>>(), [own]);
    h.call("done", json!({ "task": t }));
    // Anyone else changes only their own name and photo.
    h.me(h.bo);
    h.call("member.update", json!({ "id": h.bo, "name": "Bob", "photo": "face:9", "limited": false, "hint": "" }));
    assert_eq!(h.error("member.update", json!({ "id": h.bo, "name": "Bob", "hint": "x" })), "error.leader_only");
    assert_eq!(h.error("member.update", json!({ "id": h.ana, "name": "A" })), "error.leader_only");
    h.me(h.ana);
    assert_eq!(h.error("member.update", json!({ "id": h.ana, "name": "Ana", "limited": true })), "error.leader_stays");
}

#[test]
fn a_form_does_not_write_over_a_newer_one() {
    let h = home();
    let t = h.task("a", json!({ "every": 2, "state": 0.5 }));
    let body = |name: &str| json!({ "name": name, "every": 2, "unit": "day", "effort": 1 });
    let rev = h.get(t)["rev"].clone();
    // Finishing a task and turning the wheel of points leave the number alone.
    h.call("done", json!({ "task": t }));
    h.call("member.points", json!({ "id": h.ana, "weekday": 0, "points": 9 }));
    assert_eq!(h.get(t)["rev"], rev);
    h.call("task.update", json!({ "id": t, "rev": rev, "room": h.room, "task": body("b") }));
    assert_eq!(h.get(t)["clean"], 100);
    assert_eq!(h.error("task.update", json!({ "id": t, "rev": rev, "room": h.room, "task": body("c") })), "error.changed");
    h.call("task.update", json!({ "id": t, "room": h.room, "task": body("c") }));
    assert_eq!(h.get(t)["name"], "c");
    let room = json!({ "id": h.room, "rev": 1, "kind": "bathroom", "name": "욕실" });
    h.call("room.update", room.clone());
    assert_eq!(h.error("room.update", room), "error.changed");
    let bo = json!({ "id": h.bo, "rev": 1, "name": "Bob" });
    h.call("member.update", bo.clone());
    assert_eq!(h.error("member.update", bo), "error.changed");
    h.call("task.delete", json!({ "id": t }));
    assert_eq!(h.error("task.update", json!({ "id": t, "rev": 1, "room": h.room, "task": body("d") })), "error.gone");
}

#[test]
fn the_bar_of_the_form_wins_over_older_records() {
    let h = home();
    let t = h.task("a", json!({ "every": 2 }));
    h.call("done", json!({ "task": t }));
    let body = json!({ "name": "a", "every": 2, "unit": "day", "effort": 1, "state": 0 });
    h.call("task.update", json!({ "id": t, "room": h.room, "task": body }));
    assert_eq!(h.get(t)["clean"], 20);
    h.call("done", json!({ "task": t, "again": true }));
    assert_eq!(h.get(t)["clean"], 100);
}

#[test]
fn a_due_day_that_is_over_can_stay_in_the_form() {
    let h = home();
    let t = h.task("a", json!({ "type": "once", "due": TODAY }));
    at(&h.app, "2027-01-03T11:00");
    let body = |due: &str| json!({ "id": t, "room": h.room, "task": { "name": "b", "due": due, "effort": 1 } });
    h.call("task.update", body(TODAY));
    assert_eq!(h.error("task.update", body("2027-01-02")), "error.due");
    assert_eq!((&h.get(t)["late"], &h.get(t)["type"]), (&json!(true), &json!("once")));
}

#[test]
fn copies_and_removes_a_room() {
    let h = home();
    let t = h.task("a", json!({ "every": 9, "members": [h.bo], "state": 0.2, "memo": "m", "months": [1, 12] }));
    h.call("done", json!({ "task": t, "day": "2026-12-28" }));
    let copy = h.call("room.copy", json!({ "from": h.room, "name": "주방 복사" }));
    let s = state(&h.app);
    let made = s["tasks"].as_array().unwrap().iter().find(|x| x["room"] == copy["id"]).unwrap();
    for k in ["name", "every", "unit", "members", "last_day", "memo", "months", "follow", "effort"] {
        assert_eq!(made[k], h.get(t)[k], "{k}");
    }
    h.call("room.delete", json!({ "id": h.room }));
    let s = state(&h.app);
    assert_eq!((s["rooms"].as_array().unwrap().len(), s["tasks"].as_array().unwrap().len()), (1, 1));
    assert_eq!(points(&h, "week")[0].2, 1);
    assert_eq!(h.call("records", json!({}))["days"][0]["slips"][0]["rooms"][0]["name"], "주방");
}

#[test]
fn lines_move_by_hand_and_back() {
    let h = home();
    let t = h.task("a", json!({ "every": 9, "state": 0, "members": [h.ana] }));
    let row = h.row(TODAY, t);
    let undo = h.call("plan.give", json!({ "id": row["id"], "to": h.bo }))["undo"].clone();
    let moved = h.row(TODAY, t);
    assert_eq!((&moved["member"], &moved["pinned"]), (&json!(h.bo), &json!(true)));
    assert_eq!(h.error("plan.give", json!({ "id": row["id"], "to": h.cy })), "error.moved");
    assert_eq!(h.error("plan.pin", json!({ "id": row["id"], "pinned": true })), "error.moved");
    h.call("plan.restore", json!({ "undo": undo }));
    assert_eq!((&h.row(TODAY, t)["member"], &h.row(TODAY, t)["pinned"]), (&json!(h.ana), &json!(false)));
    // Taken off today it is due tomorrow, and does not come back by itself.
    let undo = h.call("plan.remove", json!({ "id": h.row(TODAY, t)["id"] }))["undo"].clone();
    h.call("plan.replan", json!({}));
    assert_eq!((h.lines(TODAY), h.lines(TOMORROW)), (vec![], vec![(t, h.ana)]));
    h.call("plan.restore", json!({ "undo": undo }));
    assert_eq!((h.lines(TODAY), h.lines(TOMORROW)), (vec![(t, h.ana)], vec![]));
    let undo = h.call("plan.give", json!({ "id": h.row(TODAY, t)["id"], "to": null }))["undo"].clone();
    assert!(h.lines(TODAY).is_empty());
    // The depot puts it back and lifts the mark.
    assert_eq!(h.call("plan.add", json!({ "day": TODAY, "member": h.cy, "tasks": [t] }))["n"], 1);
    assert_eq!(h.lines(TODAY), [(t, h.cy)]);
    h.call("plan.restore", json!({ "undo": undo }));
    assert_eq!(h.lines(TODAY), [(t, h.ana)]);
    assert_eq!(h.error("plan.add", json!({ "day": "2027-01-06", "member": h.cy, "tasks": [t] })), "error.day");
    assert_eq!(h.error("plan.add", json!({ "day": TODAY, "member": h.cy, "tasks": [] })), "error.nothing");
}

#[test]
fn a_new_task_can_go_straight_into_a_day() {
    let h = home();
    let task = json!({ "name": "once", "type": "once", "due": "2027-01-02", "effort": 1 });
    let t = id(&h.call("task.add", json!({ "room": h.room, "task": task, "plan": { "day": "2027-01-01", "member": h.bo } })));
    assert_eq!((h.lines("2027-01-01"), h.lines("2027-01-02")), (vec![(t, h.bo)], vec![]));
    assert_eq!(h.row("2027-01-01", t)["pinned"], true);
}

#[test]
fn pins_come_along_when_the_app_was_off_for_days() {
    let h = home();
    let weekly = h.task("weekly", json!({ "every": 9, "state": 0, "members": [h.ana] }));
    let demand = h.task("demand", json!({ "type": "demand" }));
    let daily = h.task("daily", json!({ "members": [h.ana] }));
    h.call("plan.add", json!({ "day": TODAY, "member": h.bo, "tasks": [weekly, demand] }));
    h.call("plan.add", json!({ "day": TOMORROW, "member": h.cy, "tasks": [demand] }));
    h.call("plan.remind", json!({ "id": h.row(TODAY, weekly)["id"], "at": "19:30" }));
    at(&h.app, "2027-01-03T00:05");
    let day = "2027-01-03";
    let mut lines = h.lines(day);
    lines.sort_unstable();
    assert_eq!(lines, [(weekly, h.bo), (demand, h.cy), (daily, h.ana)]);
    assert_eq!((&h.row(day, weekly)["pinned"], &h.row(day, weekly)["remind"]), (&json!(true), &json!("19:30")));
    assert!(h.lines(TODAY).is_empty() && h.lines(TOMORROW).is_empty());
    assert_eq!(h.call("rev", json!({}))["today"], day);
    // One line for a task, and marks of days that are over are gone.
    let c = h.app.db().unwrap();
    assert_eq!(crate::db::count(&c, "SELECT count(*) FROM plan WHERE task = ?1", [demand]).unwrap(), 1);
    assert_eq!(crate::db::count(&c, "SELECT count(*) FROM skips", []).unwrap(), 0);
}

#[test]
fn tells_once_at_the_chosen_time() {
    let h = home();
    let a = h.task("a", json!({ "members": [h.ana], "state": 0 }));
    let b = h.task("b", json!({ "members": [h.ana], "state": 0 }));
    let c = h.task("c", json!({ "members": [h.bo], "state": 0 }));
    let remind = |t: i64, at: Value| h.call("plan.remind", json!({ "id": h.row(TODAY, t)["id"], "at": at }));
    assert_eq!(h.error("plan.remind", json!({ "id": h.row(TODAY, a)["id"], "at": "11:00" })), "error.time");
    remind(a, json!("12:00"));
    assert_eq!(h.row(TODAY, a)["pinned"], true);
    remind(b, json!("12:00"));
    remind(c, json!("12:30"));
    h.call("member.alarm", json!({ "id": h.ana, "alarm": "19:00" }));
    h.call("member.alarm", json!({ "id": h.cy, "alarm": "19:00" }));
    assert_eq!(told(&h), json!([]));
    at(&h.app, "2026-12-30T12:00");
    assert_eq!(told(&h), json!([["notice.tasks", { "name": "Ana", "count": 2 }]]));
    assert_eq!(told(&h), json!([]));
    // An hour late is too late.
    at(&h.app, "2026-12-30T13:30");
    assert_eq!(told(&h), json!([]));
    remind(c, json!("14:00"));
    at(&h.app, "2026-12-30T14:59");
    assert_eq!(told(&h), json!([["notice.task", { "name": "Bo", "task": "c" }]]));
    // Cy has nothing to do, so only Ana hears of the evening.
    h.call("done", json!({ "task": a }));
    at(&h.app, "2026-12-30T19:00");
    assert_eq!(told(&h), json!([["notice.daily", { "name": "Ana", "count": 1 }]]));
    // The pinned line comes along and is told again the next day.
    at(&h.app, "2026-12-31T12:10");
    assert_eq!(told(&h), json!([["notice.task", { "name": "Ana", "task": "b" }]]));
    // A time that is gone starts tomorrow.
    h.call("member.alarm", json!({ "id": h.bo, "alarm": "12:00" }));
    assert_eq!(told(&h), json!([]));
    assert_eq!(h.app.handle("tick", &json!({})), Ok(Value::Null));
}

#[test]
fn ranks_people_with_the_same_points_the_same() {
    let h = home();
    let t = h.task("a", json!({ "effort": 2 }));
    for (m, day) in [(h.ana, "2026-12-28"), (h.bo, "2026-12-27"), (h.bo, "2026-12-01"), (h.ana, "2026-01-02")] {
        h.me(m);
        h.call("done", json!({ "task": t, "day": day }));
    }
    assert_eq!(points(&h, "week"), [(h.ana, 1, 2), (h.bo, 2, 0), (h.cy, 2, 0)]);
    assert_eq!(points(&h, "month"), [(h.bo, 1, 4), (h.ana, 2, 2), (h.cy, 3, 0)]);
    assert_eq!(points(&h, "year"), [(h.ana, 1, 4), (h.bo, 1, 4), (h.cy, 3, 0)]);
    // On New Year's Day the week reaches back into the old year.
    at(&h.app, "2027-01-01T10:00");
    assert_eq!((points(&h, "year")[0].2, points(&h, "month")[0].2, points(&h, "week")[0].2), (0, 0, 2));
}

#[test]
fn pages_through_the_records() {
    let h = home();
    let t = h.task("a", json!({}));
    for n in 0..35 {
        let day = crate::time::plus(crate::time::read_day(TODAY).unwrap(), -n).to_string();
        h.call("done", json!({ "task": t, "day": day }));
    }
    let first = h.call("records", json!({}));
    assert_eq!((first["days"].as_array().unwrap().len(), &first["next"]), (30, &json!("2026-12-01")));
    let rest = h.call("records", json!({ "before": first["next"] }));
    assert_eq!((rest["days"].as_array().unwrap().len(), &rest["days"][0]["day"], &rest["next"]), (5, &json!("2026-11-30"), &Value::Null));
}

#[test]
fn writes_the_day_as_a_message() {
    let h = home();
    let room = id(&h.call("room.add", json!({ "kind": "bathroom", "name": "욕실" })));
    h.task("설거지", json!({ "members": [h.ana], "state": 0 }));
    h.call("task.add", json!({ "room": room, "task": { "name": "변기 닦기", "type": "repeat", "every": 1, "unit": "day", "state": 0, "members": [h.bo] } }));
    let text = |args: Value| h.call("plan.text", args)["text"].as_str().unwrap().to_string();
    assert_eq!(text(json!({ "day": TODAY })), "Ana의 12월 30일 수요일 할 일\n\n주방\n- 설거지");
    assert_eq!(text(json!({ "day": TODAY, "all": true })), "우리 집 12월 30일 수요일 할 일\n\nAna\n- 설거지 (주방)\n\nBo\n- 변기 닦기 (욕실)");
    h.me(h.cy);
    assert_eq!(text(json!({ "day": TODAY, "all": true })), "Cy의 12월 30일 수요일 할 일\n\n남은 할 일이 없어요");
}

#[test]
fn keeps_what_the_screen_chose() {
    let h = home();
    h.call("view.set", json!({ "room_sort": true, "task_sort": "hard" }));
    h.call("view.set", json!({ "all": true, "mine": true }));
    assert_eq!(state(&h.app)["view"], json!({ "room_sort": true, "task_sort": "hard", "mine": true, "all": true }));
    h.call("view.set", json!({ "task_sort": null }));
    assert_eq!(state(&h.app)["view"]["task_sort"], Value::Null);
}

#[test]
fn every_method_is_there() {
    let h = home();
    for m in crate::app::METHODS {
        if let Err(e) = h.app.call(m, &json!({})) {
            assert!(e.1.starts_with("error."), "{m}: {e:?}");
        }
    }
    assert!(h.app.call("nothing", &json!({})).is_err());
    let suggest = h.call("suggest", json!({}));
    let texts = h.app.env().texts;
    for (kind, list) in suggest.as_object().unwrap() {
        assert!(crate::house::KINDS.contains(&kind.as_str()));
        for x in list.as_array().unwrap() {
            let key = format!("chore.{}", x["key"].as_str().unwrap());
            assert_ne!(texts.t("ko", &key, &[]), key);
        }
    }
}
