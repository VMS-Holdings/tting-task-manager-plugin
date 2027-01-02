//! What the screen reads, as JSON. Nothing here changes anything.
use crate::app::App;
use crate::calc::{self, DayCheck, Issue, Rule, Spans};
use crate::db;
use crate::rpc::{Out, Rpc, user};
use crate::store::{self, Assignment, Book, Cause, Rules, Schedule, State};
use crate::text::Texts;
use crate::time::{self, CELLS, Day, Now};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The most people one screen shows together.
pub const TOGETHER: usize = 15;

pub const RANKS: [(&str, &str); 16] = [
    ("master", "deck"),
    ("chief_officer", "deck"),
    ("second_officer", "deck"),
    ("third_officer", "deck"),
    ("bosun", "deck"),
    ("able_seaman", "deck"),
    ("ordinary_seaman", "deck"),
    ("chief_engineer", "engine"),
    ("first_engineer", "engine"),
    ("second_engineer", "engine"),
    ("third_engineer", "engine"),
    ("oiler_foreman", "engine"),
    ("oiler", "engine"),
    ("chief_cook", "catering"),
    ("messman", "catering"),
    ("cadet", "deck"),
];

/// What a person was doing, and the group that says what can be done about it.
pub const ACTIVITIES: [(&str, &str); 19] = [
    ("arrival", "operation"),
    ("berthing", "operation"),
    ("unberthing", "operation"),
    ("anchoring", "operation"),
    ("watch", "operation"),
    ("navigation", "operation"),
    ("cargo", "cargo"),
    ("cleaning", "cargo"),
    ("bunkering", "supply"),
    ("stores", "supply"),
    ("maintenance", "engine"),
    ("repair", "engine"),
    ("drill", "safety"),
    ("emergency", "safety"),
    ("medical", "safety"),
    ("inspection", "admin"),
    ("crew_change", "admin"),
    ("mistake", "record"),
    ("other", "other"),
];

/// The actions an activity can have. None for an activity there is not.
pub fn actions(activity: &str) -> &'static [&'static str] {
    match ACTIVITIES.iter().find(|(id, _)| *id == activity).map(|(_, group)| *group) {
        Some("operation") => &["comp_rest", "relief", "next_watch", "extra_hand"],
        Some("cargo" | "engine") => &["comp_rest", "relief", "postpone", "extra_hand"],
        Some("supply") => &["comp_rest", "relief", "postpone"],
        Some("safety") => &["comp_rest"],
        Some("admin") => &["comp_rest", "postpone", "relief"],
        Some("record") => &["fix_record"],
        Some(_) => &["comp_rest", "relief", "next_watch", "extra_hand", "postpone", "fix_record"],
        None => &[],
    }
}

// ---------- pieces ----------

pub fn date_arg(v: &Value) -> Option<Day> {
    v.as_str().and_then(time::parse)
}

pub fn year_ago(today: Day) -> Day {
    time::months_on(today, -12)
}

pub fn rule_json(r: &Rule) -> Value {
    json!({ "id": r.id, "key": r.key, "name": r.name, "about": r.about, "basis": if r.rest { "rest" } else { "work" }, "cont": r.cont, "day": r.day, "week": r.week, "split": r.split,
        "opa": r.opa, "opa_day": r.opa_day, "opa_three": r.opa_three, "ex_day": r.ex_day, "ex_week": r.ex_week, "rev": r.rev })
}

pub fn issue_json(i: &Issue) -> Value {
    json!({ "kind": i.kind.id(), "from": i.from, "to": i.to, "level": if i.amber { "amber" } else { "red" }, "limit": i.limit, "worst": i.worst, "used": i.used, "carried": i.carried })
}

/// `{ crew_id, name, rank }`, with the rank of that day.
pub fn who(b: &Book, d: Day) -> Value {
    let rank = b.on(d).or_else(|| b.main()).map_or("", |a| &a.rank);
    json!({ "crew_id": b.crew.id, "name": b.crew.name, "rank": rank })
}

fn with(mut a: Value, b: Value) -> Value {
    if let (Some(a), Value::Object(b)) = (a.as_object_mut(), b) {
        a.extend(b);
    }
    a
}

/// A reason is kept, but not shown while nothing is wrong with the day.
fn cause_json(b: &Book, d: Day, check: &DayCheck) -> Value {
    b.cause(d).filter(|_| !check.red.is_empty()).map_or(Value::Null, Cause::json)
}

pub fn day_json(b: &Book, d: Day, today: Day) -> Value {
    let (here, spans, plan, check) = (b.on(d), b.spans(d), b.plan(d), b.check(d));
    let state = match here {
        None => "off",
        Some(_) if d > time::far(today) => "far",
        Some(_) => "open",
    };
    let watch = if here.is_some_and(|a| a.watch) { calc::common(&spans, plan.as_deref().unwrap_or_default()) } else { vec![] };
    let work = calc::sum(&spans);
    // How far the work at midnight goes on.
    let into = b.spans(d + 1).first().filter(|x| x.0 == 0 && spans.last().is_some_and(|y| y.1 == CELLS)).map_or(0, |x| x.1);
    json!({
        "date": time::text(d), "state": state, "edited": here.is_some() && b.written(d).is_some(), "work": work, "rest": CELLS - work, "watch": watch, "spans": spans, "into": into, "plan": plan,
        "note": b.note(d), "rev": b.rev(d), "rule_id": b.rule(d).id, "issues": check.issues.iter().map(issue_json).collect::<Vec<_>>(), "red_q": calc::sum(&check.red),
        "cause": cause_json(b, d, &check), "missing": b.missing(d, today), "red": check.red, "amber": check.amber,
    })
}

/// 34 → 8 hours 30 minutes, in words.
pub fn long(texts: &Texts, lang: &str, q: i32) -> String {
    let (h, m) = (q / 4, q % 4 * 15);
    let key = if h > 0 && m > 0 { "time.hm" } else if m > 0 { "time.m" } else { "time.h" };
    texts.t(lang, key, &[("h", h.to_string()), ("m", m.to_string())])
}

/// 휴식이 24시간에 10시간보다 적음
pub fn issue_text(texts: &Texts, lang: &str, i: &Issue) -> String {
    texts.t(lang, &format!("issue.{}", i.kind.id()), &[("limit", long(texts, lang, i.limit))])
}

/// The seven days of a schedule, each with the same week before it. No exception helps a schedule.
pub fn week_check(week: &[Spans], r: &Rule) -> Vec<Vec<Issue>> {
    let day = CELLS as usize;
    let mut cells = vec![false; 14 * day];
    for (i, part) in cells.chunks_mut(day).enumerate() {
        calc::paint(part, &week[i % 7]);
    }
    (0..7).map(|i| calc::check(&cells[i * day..(i + 8) * day], r, None).issues).collect()
}

pub fn checks_json(week: &[Spans], r: &Rule) -> Vec<Value> {
    week_check(week, r).iter().map(|issues| json!({ "n": issues.len(), "issues": issues.iter().map(issue_json).collect::<Vec<_>>() })).collect()
}

fn point((d, cell): (Day, i32)) -> Value {
    json!({ "date": time::text(d), "cell": cell })
}

fn status(s: &State) -> &'static str {
    match (s.bad, s.working) {
        (false, _) => "ok",
        (true, true) => "bad_work",
        (true, false) => "bad_rest",
    }
}

fn state_json(b: &Book, s: &State) -> Value {
    json!({ "status": status(s), "state": if s.working { "work" } else { "rest" }, "since": s.since, "exception": s.exception, "work_until": s.work_until.map(point), "rest_until": s.rest_until.map(point), "clock": b.clock })
}

fn drafted(c: &Connection, crew_id: i64, args: &Value) -> Out<Book> {
    let mut one = [store::book(c, crew_id)?];
    store::put_drafts(&mut one, &args["drafts"]);
    let [b] = one;
    Ok(b)
}

pub fn crew_id(args: &Value) -> i64 {
    args["crew_id"].as_i64().unwrap_or(0)
}

// ---------- the frame ----------

fn crew_line(b: &Book) -> Value {
    let today = b.now.day;
    let a = b.main();
    let on = b.on(today).is_some();
    let next = !on && b.assignments.iter().any(|a| a.start > today);
    let bad = b.boarded(time::month(today).0, today).filter(|d| !b.check(*d).red.is_empty()).count();
    json!({
        "id": b.crew.id, "name": b.crew.name, "dept": b.crew.dept, "sample": b.crew.sample, "rank": a.map(|a| &a.rank), "start": a.map(|a| time::text(a.start)), "end": a.and_then(|a| a.end).map(time::text),
        "watch": a.is_some_and(|a| a.watch), "rule_id": a.map(|a| b.rules.of(&a.rank, today).id), "on": on, "past": !on && !next && a.is_some(), "next": next, "month_bad": bad,
    })
}

/// The ranks that come with the plugin, and every other one in use.
fn ranks(c: &Connection) -> Out<Vec<Value>> {
    let mut out: Vec<Value> = RANKS.iter().map(|(id, dept)| json!({ "rank": format!("#{id}"), "dept": dept })).collect();
    let sql = "SELECT a.rank, c.dept FROM assignments a JOIN crew c ON c.id = a.crew_id WHERE a.rank NOT LIKE '#%'
        UNION ALL SELECT rank, 'other' FROM rule_use WHERE rank <> '' AND rank NOT LIKE '#%'";
    let mut own: BTreeMap<String, String> = BTreeMap::new();
    for (rank, dept) in db::all(c, sql, [], |r| Ok((r.get(0)?, r.get(1)?)))? {
        own.entry(rank).or_insert(dept);
    }
    out.extend(own.into_iter().map(|(rank, dept)| json!({ "rank": rank, "dept": dept })));
    Ok(out)
}

/// The people last chosen to be seen together, or else the first ones on board that day.
pub fn team_ids(c: &Connection, books: &[Book], d: Day) -> Out<Vec<i64>> {
    let kept = db::setting(c, "team")?;
    let chosen = store::ids(&kept);
    let ids: Vec<i64> = books.iter().map(|b| b.crew.id).filter(|id| chosen.contains(id)).collect();
    if kept.is_array() && (chosen.is_empty() || !ids.is_empty()) {
        return Ok(ids);
    }
    Ok(books.iter().filter(|b| b.on(d).is_some()).map(|b| b.crew.id).take(TOGETHER).collect())
}

pub fn boot(c: &Connection) -> Rpc {
    let (books, now) = (store::books(c)?, time::now());
    let missing: Vec<Day> = books.iter().flat_map(|b| b.all_missing(year_ago(now.day), now.day)).collect();
    let activities: Vec<Value> = ACTIVITIES.iter().map(|(id, group)| json!({ "id": id, "group": group, "actions": actions(id) })).collect();
    Ok(json!({
        "rev": db::rev(c)?, "today": time::text(now.day), "cell": now.cell, "far": time::text(time::far(now.day)), "ship": store::ship(c)?, "sample": books.iter().any(|b| b.crew.sample),
        "crew": books.iter().map(crew_line).collect::<Vec<_>>(), "ranks": ranks(c)?, "rules": store::rules(c)?.list.iter().map(rule_json).collect::<Vec<_>>(), "activities": activities,
        "missing": { "n": missing.len(), "from": missing.iter().min().map(|d| time::text(*d)) }, "team": team_ids(c, &books, now.day)?,
    }))
}

// ---------- now ----------

/// The first cell within seven days that begins to break a rule.
fn next_bad(b: &Book, now: Now) -> Option<(Day, i32)> {
    let mut open = b.check(now.day - 1).red.last().is_some_and(|(_, to)| *to == CELLS);
    for d in now.day..=now.day + 7 {
        let red = b.check(d).red;
        for (from, _) in &red {
            let goes_on = *from == 0 && open;
            let ahead = (d - now.day) * CELLS + from - now.cell;
            if ahead > 0 && !goes_on {
                return (ahead <= 7 * CELLS).then_some((d, *from));
            }
        }
        open = red.last().is_some_and(|(_, to)| *to == CELLS);
    }
    None
}

pub fn now(c: &Connection) -> Rpc {
    let (books, now) = (store::books(c)?, time::now());
    let on: Vec<&Book> = books.iter().filter(|b| b.on(now.day).is_some()).collect();
    let mut rows: Vec<(State, &Book)> = on.iter().map(|b| (b.state(), *b)).collect();
    rows.sort_by_key(|(s, _)| (!s.bad, !s.working && s.bad, s.work_until.unwrap_or((Day::MAX, 0))));
    let count = |name: &str| rows.iter().filter(|(s, _)| status(s) == name).count();
    let hours = |b: &Book| b.crew.touched_at.map_or(i64::MAX, |at| (now.ms - at) / 3_600_000);
    let row = |(s, b): &(State, &Book)| {
        let fresh = match hours(b) {
            ..24 => "high",
            24..72 => "mid",
            _ => "low",
        };
        let more = json!({ "dept": b.crew.dept, "rule_id": b.rule(now.day).id, "rank_rule": b.rank_rule(now.day), "left": s.left, "fresh": fresh, "edited_at": b.crew.touched_at, "day": day_json(b, now.day, now.day) });
        with(with(who(b, now.day), more), state_json(b, s))
    };
    Ok(json!({
        "at": now.ms, "today": time::text(now.day), "cell": now.cell, "counts": { "ok": count("ok"), "bad_work": count("bad_work"), "bad_rest": count("bad_rest") },
        "next_bad": on.iter().filter_map(|b| next_bad(b, now)).min().map(point), "rows": rows.iter().map(row).collect::<Vec<_>>(),
    }))
}

// ---------- one person ----------

/// The day on board nearest to `d` that is not before `from` nor after `to`.
fn nearest(b: &Book, d: Day, from: Day, to: Day) -> Option<Day> {
    let inside = b.assignments.iter().filter_map(|a| {
        let (lo, hi) = (a.start.max(from), a.end.unwrap_or(Day::MAX).min(to));
        (lo <= hi).then(|| d.clamp(lo, hi))
    });
    inside.min_by_key(|x| (x - d).abs())
}

pub fn sheet(c: &Connection, args: &Value) -> Rpc {
    let b = drafted(c, crew_id(args), args)?;
    let today = b.now.day;
    let asked = date_arg(&args["date"]).unwrap_or(today);
    let date = nearest(&b, asked, Day::MIN, Day::MAX).unwrap_or(asked);
    let month = args["month"].as_str().and_then(time::parse_month).unwrap_or(date);
    let (first, last) = time::month(month);
    // The arrows keep the day of the month.
    let base = time::months_on(date, (time::ymd(first).0 - time::ymd(date).0) * 12 + time::ymd(first).1 as i32 - time::ymd(date).1 as i32);
    let begin = first - time::weekday(first) as i32;
    let end = (last + 6 - time::weekday(last) as i32).max(begin + 34);
    let mut counts = [0; 5];
    let mut ahead = 0;
    let days: Vec<Value> = (begin..=end)
        .map(|d| {
            let (inside, edited) = ((first..=last).contains(&d), b.on(d).is_some() && b.written(d).is_some());
            let kind = if b.on(d).is_none() { "off" } else if b.spans(d).is_empty() { "rest" } else { "work" };
            let (bad, missing) = (!b.check(d).red.is_empty(), b.missing(d, today));
            if inside {
                for (n, yes) in counts.iter_mut().zip([kind == "work" && !edited, edited, kind == "rest", bad && d <= today, missing]) {
                    *n += yes as i32;
                }
                ahead += (bad && d > today) as i32;
            }
            json!({ "date": time::text(d), "in": inside, "kind": kind, "edited": edited, "bad": bad, "missing": missing, "far": d > time::far(today) })
        })
        .collect();
    let missing = b.all_missing(year_ago(today), today);
    let a = b.on(date).or_else(|| b.near(date));
    let spill: serde_json::Map<String, Value> = b.drafts().filter(|d| *d != date).map(|d| (time::text(d), day_json(&b, d, today))).collect();
    Ok(json!({
        "crew": { "id": b.crew.id, "name": b.crew.name, "dept": b.crew.dept, "sample": b.crew.sample }, "assignment": a.map(Assignment::json), "rule": a.map(|_| rule_json(b.rule(date))),
        "has_schedule": a.is_some_and(|a| b.schedules.get(&a.id).is_some_and(|s| !s.is_empty())), "date": time::text(date), "month": time::month_text(first),
        "prev": nearest(&b, time::months_on(base, -1), Day::MIN, first - 1).map(time::text), "next": nearest(&b, time::months_on(base, 1), last + 1, Day::MAX).map(time::text), "days": days,
        "counts": { "plan": counts[0], "edited": counts[1], "rest": counts[2], "bad": counts[3], "missing": counts[4] }, "month_bad": counts[3], "ahead_bad": ahead,
        "missing": { "n": missing.len(), "first": missing.iter().min().map(|d| time::text(*d)) }, "day": day_json(&b, date, today), "spill": spill,
        "now": (date == today && b.on(today).is_some()).then(|| with(state_json(&b, &b.state()), json!({ "next_work": next_work(&b) }))),
    }))
}

/// Minutes until the next work begins. None while working, or when there is none within a week.
fn next_work(b: &Book) -> Option<i64> {
    let now = b.now;
    let cells = b.cells(now.day, now.day + 8);
    let at = now.cell as usize;
    let n = cells[at..].iter().take(7 * CELLS as usize).position(|c| *c).filter(|n| *n > 0)?;
    Some(((time::ms(now.day, (at + n) as i32 * 15) - now.ms) / 60_000).max(0))
}

pub fn recent(c: &Connection, args: &Value) -> Rpc {
    let b = store::book(c, crew_id(args))?;
    let now = b.now;
    let cells = b.cells(now.day - 7, now.day + 1);
    let at = 7 * CELLS as usize + now.cell as usize;
    let sums = |n: i32| {
        let work = cells[at - n as usize..at].iter().filter(|c| **c).count() as i32;
        json!({ "work": work, "rest": n - work })
    };
    let days: Vec<Value> = (now.day - 6..=now.day + 7)
        .map(|d| json!({ "date": time::text(d), "work": calc::sum(&b.spans(d)), "bad": calc::sum(&b.check(d).red), "future": d > now.day, "off": b.on(d).is_none() }))
        .collect();
    Ok(json!({ "day": sums(CELLS), "week": b.rule(now.day).week.map(|_| sums(7 * CELLS)), "days": days }))
}

/// Every rule of a month, from the day it holds.
fn month_rules(b: &Book, first: Day, last: Day) -> Vec<Value> {
    let mut out = vec![];
    let mut before = None;
    for d in b.boarded(first, last) {
        let r = b.rule(d);
        if before != Some(r.id) {
            before = Some(r.id);
            out.push(json!({ "from": time::text(d), "rule": rule_json(r) }));
        }
    }
    if out.is_empty() {
        out.push(json!({ "from": time::text(first), "rule": rule_json(b.rule(first)) }));
    }
    out
}

pub fn record(_app: &App, c: &Connection, args: &Value) -> Rpc {
    let b = store::book(c, crew_id(args))?;
    let today = b.now.day;
    let (first, last) = time::month(args["month"].as_str().and_then(time::parse_month).unwrap_or(today));
    let a = b.assignments.iter().rfind(|a| a.start <= last && a.end.is_none_or(|e| e >= first)).or_else(|| b.near(first));
    let (mut work, mut rest, mut bad_days) = (0, 0, 0);
    let rows: Vec<Value> = (first..=last)
        .map(|d| {
            let (off, future, spans, check) = (b.on(d).is_none(), d > today, b.spans(d), b.check(d));
            let (w, bad) = (calc::sum(&spans), !check.red.is_empty());
            if !off && !future {
                work += w;
                rest += CELLS - w;
                bad_days += bad as i32;
            }
            let (day, week) = calc::least_rest(&b.cells(d - 7, d + 1));
            json!({ "date": time::text(d), "off": off, "future": future, "spans": spans, "rest": CELLS - w, "note": b.note(d), "cause": cause_json(&b, d, &check), "red": check.red, "min24": day, "min7": week, "bad": bad })
        })
        .collect();
    let crew = json!({ "crew_id": b.crew.id, "name": b.crew.name, "rank": a.map_or("", |a| &a.rank) });
    Ok(json!({
        "ship": store::ship(c)?, "crew": crew, "watch": a.is_some_and(|a| a.watch), "start": a.map(|a| time::text(a.start)), "end": a.and_then(|a| a.end).map(time::text),
        "prev": nearest(&b, first - 1, Day::MIN, first - 1).map(time::month_text), "next": nearest(&b, last + 1, last + 1, Day::MAX).map(time::month_text),
        "rules": month_rules(&b, first, last), "rows": rows, "work": work, "rest": rest, "bad_days": bad_days,
    }))
}

// ---------- the schedule ----------

fn schedule_json(list: &[Schedule], i: usize, a: &Assignment) -> Value {
    let to = list.get(i + 1).map(|n| n.from - 1).or(a.end);
    json!({ "id": list[i].id, "from": time::text(list[i].from), "to": to.map(time::text), "week": list[i].week })
}

pub fn schedule(c: &Connection, args: &Value) -> Rpc {
    let b = store::book(c, crew_id(args))?;
    let today = b.now.day;
    let a = b.main();
    // Of an assignment that is over or yet to begin: its last or its first day.
    let at = a.map_or(today, |a| today.clamp(a.start, a.end.unwrap_or(Day::MAX)));
    let rule = a.map_or_else(|| b.rule(today), |a| b.rules.of(&a.rank, at));
    let none = vec![];
    let list = a.and_then(|a| b.schedules.get(&a.id)).unwrap_or(&none);
    let current = list.iter().rposition(|s| s.from <= at);
    let of = |r: std::ops::Range<usize>| -> Vec<Value> { r.filter_map(|i| Some(schedule_json(list, i, a?))).collect() };
    let n = current.map_or(0, |i| i + 1);
    let empty = vec![vec![]; 7];
    Ok(json!({
        "assignment": a.map(Assignment::json), "rule": rule_json(rule), "current": current.map(|i| of(i..i + 1).remove(0)), "next": of(n..list.len()), "past": of(0..current.unwrap_or(0)),
        "checks": checks_json(current.map_or(&empty, |i| &list[i].week), rule), "rev": b.schedule_rev(),
    }))
}

// ---------- several people ----------

pub fn team(c: &Connection, args: &Value) -> Rpc {
    let mut books = store::books(c)?;
    store::put_drafts(&mut books, &args["drafts"]);
    let today = time::now().day;
    let date = date_arg(&args["date"]).unwrap_or(today);
    let ids = if args["crew"].is_array() { store::ids(&args["crew"]) } else { team_ids(c, &books, date)? };
    books.retain(|b| ids.contains(&b.crew.id));
    books.truncate(TOGETHER);
    let strip: Vec<Value> = (date - 14..=date + 14)
        .map(|d| json!({ "date": time::text(d), "bad": books.iter().any(|b| !b.check(d).red.is_empty()), "any": books.iter().any(|b| b.on(d).is_some()) }))
        .collect();
    let row = |b: &Book| with(who(b, date), json!({ "dept": b.crew.dept, "watch": b.on(date).is_some_and(|a| a.watch), "rule_id": b.rule(date).id, "day": day_json(b, date, today) }));
    Ok(json!({ "date": time::text(date), "crew": books.iter().map(|b| b.crew.id).collect::<Vec<_>>(), "strip": strip, "rows": books.iter().map(row).collect::<Vec<_>>() }))
}

pub fn try_hours(c: &Connection, args: &Value) -> Rpc {
    let now = time::now();
    let days = [now.day, now.day + 1];
    let mut rows = vec![];
    for id in store::ids(&args["crew"]).into_iter().take(TOGETHER) {
        let base = store::book(c, id)?;
        let mut one = [base.clone()];
        store::put_drafts(&mut one, &args["drafts"]);
        let [b] = one;
        let last = b.drafts().max();
        let later: Vec<Value> = (now.day + 2..=last.map_or(0, |d| d + 7))
            .filter(|d| !b.check(*d).red.is_empty() && base.check(*d).red.is_empty())
            .map(|d| json!({ "date": time::text(d), "in": d - now.day }))
            .collect();
        let more = json!({ "dept": b.crew.dept, "rule_id": b.rule(now.day).id, "status": status(&b.state()), "base": days.map(|d| base.spans(d)), "days": days.map(|d| day_json(&b, d, now.day)), "later": later });
        rows.push(with(who(&b, now.day), more));
    }
    Ok(json!({ "dates": days.map(time::text), "cell": now.cell, "rows": rows }))
}

// ---------- what broke the rules ----------

pub fn range(args: &Value) -> Out<(Day, Day)> {
    let (Some(from), Some(to)) = (date_arg(&args["from"]), date_arg(&args["to"])) else { return Err(user("error.range")) };
    if from > to || to > time::months_on(from, 12) { Err(user("error.range")) } else { Ok((from, to)) }
}

pub fn violations(_app: &App, c: &Connection, args: &Value) -> Rpc {
    let (from, to) = range(args)?;
    let today = time::now().day;
    let (crew, ranks) = (store::ids(&args["crew"]), args["ranks"].as_array().filter(|r| !r.is_empty()));
    let books: Vec<Book> = store::books(c)?.into_iter().filter(|b| crew.is_empty() || crew.contains(&b.crew.id)).collect();
    let (mut summary, mut detail, mut outside) = (vec![], vec![], vec![]);
    for b in &books {
        let wanted = |d: &Day| ranks.is_none_or(|r| b.on(*d).is_some_and(|a| r.iter().any(|x| *x == a.rank)));
        let red = |d: &Day| calc::sum(&b.check(*d).red);
        let days: Vec<Day> = b.boarded(from, to).filter(wanted).collect();
        detail.extend(days.iter().filter(|d| red(d) > 0).map(|d| (*d, b)));
        let past: Vec<Day> = days.into_iter().filter(|d| *d <= today).collect();
        let missing = b.all_missing(year_ago(today).min(from), today);
        outside.extend(missing.iter().filter(|d| **d >= year_ago(today) && !(from..=to).contains(*d) && wanted(d)));
        let Some(last) = past.iter().max() else { continue };
        let bad = past.iter().filter(|d| red(d) > 0).count();
        let often = b.boarded(today - 29, today).filter(|d| red(d) > 0).count() >= 3;
        let more = json!({ "on": past.len(), "bad": bad, "red_q": past.iter().map(red).sum::<i32>(), "missing": past.iter().filter(|d| missing.contains(d)).count(), "often": often });
        summary.push(with(who(b, *last), more));
    }
    let sum = |k: &str| summary.iter().map(|r| r[k].as_i64().unwrap_or(0)).sum::<i64>();
    let (bad_days, missing) = (sum("bad"), sum("missing"));
    summary.sort_by_key(|r| (-r["bad"].as_i64().unwrap_or(0), -r["red_q"].as_i64().unwrap_or(0)));
    detail.sort_by_key(|(d, _)| (*d > today, -*d));
    Ok(json!({
        "people": summary.len(), "bad_people": summary.iter().filter(|r| r["bad"] != 0).count(), "bad_days": bad_days, "missing": missing,
        "more_missing": { "n": outside.len(), "from": outside.iter().min().map(|d| time::text(*d)) }, "summary": summary,
        "detail": detail.iter().map(|(d, b)| with(who(b, *d), json!({ "day": day_json(b, *d, today), "future": *d > today }))).collect::<Vec<_>>(),
    }))
}

// ---------- crew and rules ----------

pub fn crew(c: &Connection, args: &Value) -> Rpc {
    let b = store::book(c, args["id"].as_i64().unwrap_or(0))?;
    let written: Vec<Day> = b.days.iter().filter(|(_, w)| w.spans.is_some()).map(|(d, _)| *d).collect();
    let line = |a: &Assignment| {
        let count = |days: &mut dyn Iterator<Item = &Day>| days.filter(|d| a.holds(**d)).count();
        with(a.json(), json!({ "days": count(&mut written.iter()), "notes": count(&mut b.notes.keys()), "causes": count(&mut b.causes.keys()) }))
    };
    let mut records = written.clone();
    records.extend(b.notes.keys().chain(b.causes.keys()));
    records.sort_unstable();
    records.dedup();
    let lines: Vec<Value> = b.assignments.iter().rev().map(line).collect();
    Ok(json!({ "id": b.crew.id, "name": b.crew.name, "dept": b.crew.dept, "rev": b.crew.rev, "sample": b.crew.sample, "assignments": lines, "records": records.len() }))
}

/// What a rank goes by today, or will first go by, and what comes after that.
fn use_json(uses: &[(Day, Option<i64>)], today: Day, begun: Day) -> Option<Value> {
    let now = uses.iter().rposition(|(from, _)| *from <= today);
    let i = now.filter(|i| uses[*i].1.is_some()).or_else(|| (now.map_or(0, |i| i + 1)..uses.len()).find(|i| uses[*i].1.is_some()))?;
    let next = uses.get(i + 1).map(|(from, id)| json!({ "rule_id": id, "from": time::text(*from) }));
    // The first rule holds from ever: say the day somebody first came on board.
    let from = if uses[i].0 < time::from_ymd(1990, 1, 1).unwrap_or(0) { begun } else { uses[i].0 };
    Some(json!({ "rule_id": uses[i].1, "from": time::text(from), "next": next }))
}

pub fn used(rules: &Rules, id: i64) -> Vec<&str> {
    let mut out: Vec<&str> = rules.uses.iter().filter(|(_, l)| l.iter().any(|(_, r)| *r == Some(id))).map(|(rank, _)| if rank.is_empty() { "ship" } else { rank.as_str() }).collect();
    out.sort_unstable_by_key(|r| (*r != "ship", *r));
    out
}

pub fn rules(c: &Connection) -> Rpc {
    let (books, rules, today) = (store::books(c)?, store::rules(c)?, time::now().day);
    let begun = books.iter().flat_map(|b| &b.assignments).map(|a| a.start).min().unwrap_or(today).min(today);
    let mut names: Vec<&String> = rules.uses.keys().filter(|r| !r.is_empty()).collect();
    names.sort_unstable();
    let ranks: Vec<Value> = names.iter().filter_map(|r| Some(with(json!({ "rank": r }), use_json(&rules.uses[*r], today, begun)?))).collect();
    let people = |id: i64| books.iter().filter(|b| b.on(today).is_some() && b.rule(today).id == id).count();
    let list: Vec<Value> = rules.list.iter().map(|r| with(rule_json(r), json!({ "people": people(r.id), "used": used(&rules, r.id) }))).collect();
    Ok(json!({ "ship": store::ship(c)?, "use": rules.uses.get("").and_then(|u| use_json(u, today, begun)), "ranks": ranks, "rules": list }))
}
