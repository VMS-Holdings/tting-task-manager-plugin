//! What was found in a line a person wrote, before and while it is saved: lines of the same day put together, what each would
//! change, and saving them all or none.
use crate::app::App;
use crate::calc::{Life, Rec, State, Streak};
use crate::day::{self, Ctx};
use crate::habits::{self, Kept, Wrong};
use crate::model::{AMOUNT_MAX, Action, Did, Found, FoundRow, Habit, Loose, Mark, NOTE_MAX, Set, TEXT_MAX, clip, hundredths, num};
use crate::records::{self, Act, become_of, blocked, read_amount, read_note, same};
use crate::rpc::{Rpc, s, user};
use crate::undo::Batch;
use crate::{amount, db, reader, view};
use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// A line of the screen.
struct Line {
    on: bool,
    row: FoundRow,
    ver: i64,
    habit_ver: i64,
    bad: Vec<Wrong>,
}

impl Line {
    fn read(v: &Value) -> Self {
        let mut bad: Vec<Wrong> = vec![];
        let action = Action::of(&s(v, "action")).unwrap_or(Action::Done);
        let date = day::read(&s(v, "date"));
        if date.is_none() {
            bad.push(("date", "bad.date"));
        }
        let amount = if matches!(action, Action::Add | Action::Total) { read_amount(&v["amount"]).map_err(|k| bad.push(("amount", k))).ok() } else { None };
        let amount = amount.filter(|n| *n > 0 || action == Action::Total);
        let note = read_note(&v["note"]).map_err(|k| bad.push(("note", k))).unwrap_or_default().unwrap_or_default();
        let row = FoundRow {
            habit_id: v["habit_id"].as_i64().unwrap_or_default(),
            date: date.unwrap_or_default(),
            action,
            amount,
            note,
            quote: String::new(),
            guess: vec![],
            check: vec![],
            offer_yesterday: false,
        };
        let n = |k: &str| v[k].as_i64().unwrap_or_default();
        Line { on: v["on"] != false, row, ver: n("ver"), habit_ver: n("habit_ver"), bad }
    }
}

fn joined(of: impl Iterator<Item = String>, by: &str) -> String {
    let mut seen: Vec<String> = vec![];
    for x in of.filter(|x| !x.is_empty()) {
        if !seen.contains(&x) {
            seen.push(x);
        }
    }
    seen.join(by)
}

fn union(of: impl Iterator<Item = &'static str>) -> Vec<&'static str> {
    let mut seen = vec![];
    of.for_each(|x| if !seen.contains(&x) { seen.push(x) });
    seen
}

/// Lines of one habit and one day as one: amounts add up, the last total stands for them all, and having done it beats not having.
fn merge(rows: &[&FoundRow]) -> FoundRow {
    let did: Vec<&FoundRow> = rows.iter().copied().filter(|r| matches!(r.action, Action::Add | Action::Total | Action::Done)).collect();
    let of = if did.is_empty() { rows } else { &did[..] };
    let last = |a: Action| of.iter().rfind(|r| r.action == a).copied();
    let used: Vec<&FoundRow> = last(Action::Total).or_else(|| last(Action::Done)).map_or_else(|| if did.is_empty() { of[of.len() - 1..].to_vec() } else { did.clone() }, |r| vec![r]);
    let amounts: Option<Vec<i64>> = used.iter().map(|r| r.amount).collect();
    FoundRow {
        amount: amounts.map(|a| a.iter().sum()),
        note: clip(&joined(rows.iter().map(|r| r.note.clone()), ", "), NOTE_MAX),
        quote: joined(rows.iter().map(|r| r.quote.clone()), " / "),
        guess: union(used.iter().flat_map(|r| r.guess.iter().copied())),
        check: union(used.iter().flat_map(|r| r.check.iter().copied())),
        offer_yesterday: used.iter().any(|r| r.offer_yesterday),
        ..used[0].clone()
    }
}

/// Which lines share a habit and a day, in the order they were written.
fn groups(rows: &[&FoundRow]) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = vec![];
    for (n, r) in rows.iter().enumerate() {
        match out.iter_mut().find(|g| (rows[g[0]].habit_id, rows[g[0]].date) == (r.habit_id, r.date)) {
            Some(g) => g.push(n),
            None => out.push(vec![n]),
        }
    }
    out
}

fn merged(rows: &[&FoundRow]) -> Vec<FoundRow> {
    groups(rows).iter().map(|g| merge(&g.iter().map(|n| rows[*n]).collect::<Vec<_>>())).collect()
}

/// The day once a line is saved. A note there already stays, the new one follows it.
fn after(h: &Habit, was: Option<&Rec>, r: &FoundRow) -> Result<Option<Rec>, &'static str> {
    let act = match r.action {
        Action::Done => Act::Done,
        _ if !h.set.counts && matches!(r.action, Action::Add | Action::Total) => Act::Done,
        Action::Add => Act::Add(r.amount.ok_or("bad.no_amount")?),
        Action::Total => Act::Total(r.amount.ok_or("bad.no_amount")?),
        Action::Missed => Act::Missed,
        Action::Skipped => Act::Skipped,
    };
    let had = was.map_or("", |r| r.note.as_str());
    let note = if had.contains(&r.note) { had.to_string() } else { clip(&joined([had.to_string(), r.note.clone()].into_iter(), ", "), NOTE_MAX) };
    become_of(h, was, act, Some(&note))
}

fn look(ctx: &Ctx, all: &[Kept], lines: &[(bool, &FoundRow)], n: usize) -> Value {
    let (on, row) = lines[n];
    let Some(k) = all.iter().find(|k| k.habit.id == row.habit_id && !k.habit.archived) else {
        let none = json!({ "habit_id": row.habit_id, "date": day::write(row.date), "amount": 0, "goal": 1, "mark": "", "note": "", "state": "empty", "ver": 0 });
        let streak = json!({ "now": 0, "best": 0, "per": "day" });
        return json!({ "was": none, "now": none, "streak_was": streak, "streak": streak, "blocked": "gone", "already": false, "ver": 0, "habit_ver": 0 });
    };
    // A line that is off shows what it alone would do.
    let with: Vec<&FoundRow> = if on { lines.iter().filter(|x| x.0 && x.1.habit_id == row.habit_id).map(|x| x.1).collect() } else { vec![row] };
    let was = k.life.records.get(&row.date);
    let mut then = k.clone();
    let mut already = false;
    for r in merged(&with).iter().filter(|r| blocked(ctx, r.date).is_none()) {
        let was = k.life.records.get(&r.date);
        let Ok(rec) = after(&k.habit, was, r) else { continue };
        if r.date == row.date {
            let did = r.action != Action::Missed && r.action != Action::Skipped;
            let total = r.action == Action::Total && was.is_some_and(|w| Some(w.amount) == r.amount && w.amount > 0);
            already = same(was, rec.as_ref()) || total || (!k.habit.set.counts && did && was.is_some_and(|w| w.state() == State::Done));
        }
        match rec {
            Some(rec) => then.life.records.insert(r.date, rec),
            None => then.life.records.remove(&r.date),
        };
    }
    json!({
        "was": k.record(row.date), "now": then.record(row.date), "streak_was": k.life.streak(ctx).json(), "streak": then.life.streak(ctx).json(),
        "blocked": blocked(ctx, row.date), "already": already, "ver": was.map_or(0, |r| r.ver), "habit_ver": k.habit.ver,
    })
}

/// `read`: asks the model with the database let go, then sets what it found against what is saved.
pub fn read(app: &App, args: &Value) -> Rpc {
    let text = s(args, "text");
    if text.is_empty() {
        return Err(user("error.nothing"));
    }
    if text.chars().count() > TEXT_MAX {
        return Err(user("error.too_long"));
    }
    let (ctx, active) = app.look(|c, ctx| Ok((ctx.clone(), habits::active(c)?)))?;
    let of: Vec<Habit> = active.into_iter().map(|k| k.habit).collect();
    let found = reader::read(app, &ctx, &of, &text);
    app.look(|c, ctx| offer(c, ctx, &found))
}

/// What was done, as a line of a habit that is there: its amount in the unit of that habit.
fn line_of(h: &Habit, did: &Did, action: Action, unit: &str, quote: &str) -> FoundRow {
    let (mut guess, mut check) = (did.guess.clone(), did.check.clone());
    guess.retain(|g| *g != "amount");
    let (action, amount) = match action {
        Action::Missed | Action::Skipped => (action, None),
        _ if !h.set.counts => (Action::Done, None),
        _ => {
            let action = if action == Action::Total { action } else { Action::Add };
            let amount = match did.amount {
                Some(n) => amount::named(n as f64 / 100.0, unit, &h.set),
                None if check.is_empty() => {
                    guess.push("amount");
                    Some(h.set.step)
                }
                None => None,
            };
            if amount.is_none() && check.is_empty() {
                check.push("amount");
            }
            (action, amount)
        }
    };
    if amount.is_none() && matches!(action, Action::Done | Action::Missed | Action::Skipped) {
        check.clear();
    }
    FoundRow { habit_id: h.id, date: did.date, action, amount, note: String::new(), quote: quote.into(), guess, check, offer_yesterday: did.offer_yesterday }
}

fn unit_word<'a>(unit: &'a str, name: &'a str) -> &'a str {
    if unit == "custom" { name } else { unit }
}

fn row_json(r: &FoundRow, on: bool, look: Value) -> Value {
    json!({
        "on": on, "habit_id": r.habit_id, "date": day::write(r.date), "action": r.action.as_str(), "amount": r.amount.map(num), "note": r.note, "quote": r.quote,
        "guess": r.guess, "check": r.check, "offer_yesterday": r.offer_yesterday, "ver": look["ver"], "habit_ver": look["habit_ver"], "look": look,
    })
}

fn usable(look: &Value) -> bool {
    look["blocked"].is_null() && look["already"] == false
}

fn loose_json(ctx: &Ctx, x: &Loose) -> Value {
    json!({
        "quote": x.quote, "name": x.name, "action": x.action.map(Action::as_str), "date": day::write(x.date), "amount": x.amount.map(num), "unit": x.unit, "unit_name": x.unit_name,
        "guess": x.guess, "check": x.check, "offer_yesterday": x.offer_yesterday, "blocked": blocked(ctx, x.date),
    })
}

/// `read.pick`: a text no habit fitted, as a line of the habit the person picked for it.
pub fn pick(c: &Connection, ctx: &Ctx, args: &Value) -> Rpc {
    let kept = records::find(c, &args["habit_id"])?;
    let x = &args["from"];
    let fields = |k: &str| ["date", "amount"].into_iter().filter(|f| x[k].as_array().is_some_and(|of| of.iter().any(|g| g == f))).collect::<Vec<_>>();
    let did = Did {
        date: day::read(&s(x, "date")).unwrap_or(ctx.today()),
        amount: hundredths(&x["amount"]).filter(|n| *n > 0),
        guess: fields("guess"),
        check: fields("check"),
        offer_yesterday: x["offer_yesterday"] == true,
    };
    let (unit, name) = (s(x, "unit"), s(x, "unit_name"));
    let row = line_of(&kept.habit, &did, Action::of(&s(x, "action")).unwrap_or(Action::Done), unit_word(&unit, &name), &s(x, "quote"));
    let look = look(ctx, &[kept], &[(false, &row)], 0);
    Ok(row_json(&row, usable(&look), look))
}

/// What is done of a habit in the making: its days with their amounts added up.
fn days_of(set: &Set, did: &[(NaiveDate, Option<i64>)]) -> BTreeMap<NaiveDate, Rec> {
    let mut days = BTreeMap::new();
    for (on, amount) in did {
        let amount = if set.counts { amount.unwrap_or_default() } else { set.goal };
        let rec = days.entry(*on).or_insert(Rec { amount: 0, goal: set.goal, mark: Mark::None, note: String::new(), ver: 0 });
        rec.amount = if set.counts { rec.amount + amount } else { amount };
    }
    days.retain(|_, r| r.amount > 0);
    days
}

/// It starts no later than the first day it was done.
fn started(mut set: Set, days: &BTreeMap<NaiveDate, Rec>) -> Set {
    set.start = days.keys().next().map_or(set.start, |first| set.start.min(*first));
    set
}

fn did_of(v: &Value) -> impl Iterator<Item = &Value> {
    v["did"].as_array().into_iter().flatten()
}

/// What a new habit would show once it is saved.
fn look_new(ctx: &Ctx, v: &Value) -> Value {
    let set = habits::check(ctx, v, None).ok();
    let told: Vec<(bool, Option<NaiveDate>, Option<i64>)> = did_of(v).map(|x| (x["on"] != false, day::read(&s(x, "date")), read_amount(&x["amount"]).ok())).collect();
    let stop = |on: &Option<NaiveDate>| on.and_then(|d| blocked(ctx, d));
    let good: Vec<(NaiveDate, Option<i64>)> = told.iter().filter(|x| x.0 && stop(&x.1).is_none()).filter_map(|x| Some((x.1?, x.2))).collect();
    let days = set.as_ref().map(|set| days_of(set, &good)).unwrap_or_default();
    let did: Vec<Value> = told
        .iter()
        .map(|(on, date, amount)| {
            // A line that is off shows what it alone would do.
            let alone = set.as_ref().zip(*date).map(|(set, d)| days_of(set, &[(d, *amount)])).unwrap_or_default();
            let of = if *on { &days } else { &alone };
            json!({ "state": date.and_then(|d| of.get(&d)).map_or(State::Empty, Rec::state).as_str(), "blocked": stop(date) })
        })
        .collect();
    let streak = set.map(|set| {
        let set = started(set, &days);
        Life { start: set.start, freqs: vec![(None, set.freq)], pauses: vec![], records: days }.streak(ctx).json()
    });
    json!({ "did": did, "streak": streak })
}

pub fn offer(c: &Connection, ctx: &Ctx, found: &Found) -> Rpc {
    let all = habits::all(c)?;
    let mut rows = found.rows.clone();
    let mut new: Vec<Value> = vec![];
    for h in &found.habits {
        let there = habits::same_name(&all, &h.set.name, None);
        if let Some(k) = there.filter(|k| !k.habit.archived && !h.did.is_empty()) {
            let action = |d: &Did| if d.amount.is_some() { Action::Add } else { Action::Done };
            rows.extend(h.did.iter().map(|d| line_of(&k.habit, d, action(d), unit_word(&h.set.unit, &h.set.unit_name), &h.quote)));
            continue;
        }
        let did = h.did.iter().map(|d| {
            let stop = blocked(ctx, d.date);
            json!({
                "on": stop.is_none(), "date": day::write(d.date), "amount": d.amount.map(num), "guess": d.guess, "check": d.check, "offer_yesterday": d.offer_yesterday, "blocked": stop,
            })
        });
        let mut v = h.set.json();
        v["did"] = did.collect();
        (v["on"], v["quote"], v["guess"], v["exists"]) = (json!(there.is_none()), json!(h.quote), json!(h.guess), json!(there.is_some()));
        new.push(v);
    }
    let rows = merged(&rows.iter().collect::<Vec<_>>());
    // Whether a line is worth saving is known before the others count with it.
    let good = |r: &FoundRow| usable(&look(ctx, &all, &[(false, r)], 0));
    let lines: Vec<(bool, &FoundRow)> = rows.iter().map(|r| (good(r), r)).collect();
    let shown: Vec<Value> = lines
        .iter()
        .enumerate()
        .map(|(n, (on, r))| row_json(r, *on, look(ctx, &all, &lines, n)))
        .collect();
    let loose: Vec<Value> = found.unmatched.iter().map(|x| loose_json(ctx, x)).collect();
    Ok(json!({ "by": if found.by_rules { "rules" } else { "model" }, "rows": shown, "habits": new, "unmatched": loose, "more": found.more }))
}

/// `read.look`: each line again, after a person changed one.
pub fn look_again(c: &Connection, ctx: &Ctx, args: &Value) -> Rpc {
    let all = habits::all(c)?;
    let lines: Vec<Line> = args["rows"].as_array().into_iter().flatten().map(Line::read).collect();
    let of: Vec<(bool, &FoundRow)> = lines.iter().map(|x| (x.on, &x.row)).collect();
    let new = args["habits"].as_array().into_iter().flatten().map(|v| look_new(ctx, v));
    Ok(json!({ "rows": (0..of.len()).map(|n| look(ctx, &all, &of, n)).collect::<Vec<_>>(), "habits": new.collect::<Vec<_>>() }))
}

/// `read.save`: all of it or nothing. Nothing when a day or a habit is no longer what the person saw.
pub fn save(c: &Connection, ctx: &Ctx, args: &Value) -> Rpc {
    let all = habits::all(c)?;
    let find = |id: i64| all.iter().find(|k| k.habit.id == id && !k.habit.archived);
    let lines: Vec<Line> = args["rows"].as_array().into_iter().flatten().map(Line::read).collect();
    let mut wrong: Vec<Value> = vec![];
    let mut tell = |part: &str, at: usize, bad: &[Wrong]| wrong.extend(bad.iter().map(|(field, key)| json!({ "in": part, "at": at, "field": field, "key": key })));
    let mut changed: Vec<Value> = vec![];
    for (at, x) in lines.iter().enumerate() {
        let Some(k) = find(x.row.habit_id) else {
            changed.push(json!({ "at": at, "record": null, "habit_changed": false, "gone": true }));
            continue;
        };
        let mut bad = x.bad.clone();
        // What was done or not has no amount to be wrong.
        bad.retain(|b| b.0 != "amount" || k.habit.set.counts);
        if x.row.action == Action::Add && x.row.amount.is_none() && k.habit.set.counts && !bad.iter().any(|b| b.0 == "amount") {
            bad.push(("amount", "bad.no_amount"));
        }
        if !bad.iter().any(|b| b.0 == "date") && let Err(key) = records::read_day(ctx, &day::write(x.row.date)) {
            bad.push(("date", key));
        }
        tell("rows", at, &bad);
        let ver = k.life.records.get(&x.row.date).map_or(0, |r| r.ver);
        let habit_changed = k.habit.ver != x.habit_ver;
        if ver != x.ver || habit_changed {
            changed.push(json!({ "at": at, "record": k.record(x.row.date), "habit_changed": habit_changed, "gone": false }));
        }
    }
    let mut new: Vec<(Set, BTreeMap<NaiveDate, Rec>)> = vec![];
    let mut wrong_did: Vec<Value> = vec![];
    for (at, v) in args["habits"].as_array().into_iter().flatten().enumerate() {
        let set = match habits::check(ctx, v, None) {
            Ok(set) => set,
            Err(bad) => {
                tell("habits", at, &bad);
                continue;
            }
        };
        let mut told = vec![];
        for (did, x) in did_of(v).enumerate() {
            let mut bad = |field: &str, key: &str| wrong_did.push(json!({ "in": "habits", "at": at, "did": did, "field": field, "key": key }));
            let on = records::read_day(ctx, &s(x, "date")).map_err(|key| bad("date", key)).ok();
            let amount = if set.counts { read_amount(&x["amount"]).and_then(|n| if n > 0 { Ok(n) } else { Err("bad.no_amount") }).map_err(|key| bad("amount", key)).ok() } else { None };
            told.extend(on.map(|on| (on, amount)));
        }
        let days = days_of(&set, &told);
        if days.values().any(|r| r.amount > AMOUNT_MAX) {
            wrong_did.push(json!({ "in": "habits", "at": at, "did": 0, "field": "amount", "key": "error.too_much" }));
        }
        new.push((started(set, &days), days));
    }
    wrong.extend(wrong_did);
    let rows: Vec<&FoundRow> = lines.iter().map(|x| &x.row).collect();
    let mut writes: Vec<(&Kept, NaiveDate, Option<Rec>)> = vec![];
    if wrong.is_empty() && changed.is_empty() {
        for g in groups(&rows) {
            let r = merge(&g.iter().map(|n| rows[*n]).collect::<Vec<_>>());
            let Some(k) = find(r.habit_id) else { continue };
            match after(&k.habit, k.life.records.get(&r.date), &r) {
                Ok(rec) => writes.push((k, r.date, rec)),
                Err(key) => wrong.push(json!({ "in": "rows", "at": g[0], "field": "amount", "key": key })),
            }
        }
    }
    if !wrong.is_empty() {
        return Ok(json!({ "saved": false, "wrong": wrong }));
    }
    if !changed.is_empty() {
        return Ok(json!({ "saved": false, "changed": changed }));
    }
    habits::room(&all, new.len())?;
    let mut batch = Batch::default();
    let mut touched: Vec<i64> = vec![];
    for (k, on, rec) in &writes {
        if !same(k.life.records.get(on), rec.as_ref()) {
            batch.record(c, k.habit.id, *on, rec.as_ref())?;
        }
        if !touched.contains(&k.habit.id) {
            touched.push(k.habit.id);
        }
    }
    let (made, mut did) = (new.len(), 0);
    for (set, days) in &new {
        let id = habits::add(c, ctx, &mut batch, set, false)?;
        for (on, rec) in days {
            batch.record(c, id, *on, Some(rec))?;
            did += 1;
        }
        touched.push(id);
    }
    let now = habits::all(c)?;
    let grew = now.iter().filter(|k| touched.contains(&k.habit.id)).filter_map(|k| {
        let (before, streak) = (find(k.habit.id).map_or(Streak::default(), |k| k.life.streak(ctx)), k.life.streak(ctx));
        streak.new_best(&before).then_some((k, streak))
    });
    let best = view::longest(grew).map(|(k, x)| json!({ "name": k.habit.set.name, "now": x.now, "per": x.per() }));
    db::put_setting(c, "text", &json!(""))?;
    Ok(json!({ "saved": true, "batch": batch.keep(c)?, "records": writes.len(), "habits": made, "did": did, "touched": touched, "best": best }))
}
