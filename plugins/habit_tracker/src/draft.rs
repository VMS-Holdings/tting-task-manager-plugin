//! What was found in a line a person wrote, before and while it is saved: lines of the same day put together, what each would
//! change, and saving them all or none.
use crate::app::App;
use crate::calc::{Rec, State};
use crate::day::{self, Ctx};
use crate::habits::{self, Kept, Wrong};
use crate::model::{Action, Found, FoundRow, Habit, NOTE_MAX, TEXT_MAX, clip, num};
use crate::records::{self, Act, become_of, blocked, read_amount, read_note, same};
use crate::rpc::{Rpc, s, user};
use crate::undo::Batch;
use crate::{db, reader, view};
use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::{Value, json};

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

pub fn offer(c: &Connection, ctx: &Ctx, found: &Found) -> Rpc {
    let all = habits::all(c)?;
    let rows = merged(&found.rows.iter().collect::<Vec<_>>());
    // Whether a line is worth saving is known before the others count with it.
    let good = |r: &FoundRow| {
        let x = look(ctx, &all, &[(false, r)], 0);
        x["blocked"].is_null() && x["already"] == false
    };
    let lines: Vec<(bool, &FoundRow)> = rows.iter().map(|r| (good(r), r)).collect();
    let shown: Vec<Value> = lines
        .iter()
        .enumerate()
        .map(|(n, (on, r))| {
            let look = look(ctx, &all, &lines, n);
            json!({
                "on": on, "habit_id": r.habit_id, "date": day::write(r.date), "action": r.action.as_str(), "amount": r.amount.map(num), "note": r.note, "quote": r.quote,
                "guess": r.guess, "check": r.check, "offer_yesterday": r.offer_yesterday, "ver": look["ver"], "habit_ver": look["habit_ver"], "look": look,
            })
        })
        .collect();
    let new: Vec<Value> = found
        .habits
        .iter()
        .map(|h| {
            let exists = habits::same_name(&all, &h.set.name, None).is_some();
            let mut v = h.set.json();
            (v["on"], v["quote"], v["guess"], v["exists"]) = (json!(!exists), json!(h.quote), json!(h.guess), json!(exists));
            v
        })
        .collect();
    Ok(json!({ "by": if found.by_rules { "rules" } else { "model" }, "rows": shown, "habits": new, "unmatched": found.unmatched, "more": found.more }))
}

/// `read.look`: each line again, after a person changed one.
pub fn look_again(c: &Connection, ctx: &Ctx, args: &Value) -> Rpc {
    let all = habits::all(c)?;
    let lines: Vec<Line> = args["rows"].as_array().into_iter().flatten().map(Line::read).collect();
    let of: Vec<(bool, &FoundRow)> = lines.iter().map(|x| (x.on, &x.row)).collect();
    Ok(json!({ "rows": (0..of.len()).map(|n| look(ctx, &all, &of, n)).collect::<Vec<_>>() }))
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
    let mut new = vec![];
    for (at, v) in args["habits"].as_array().into_iter().flatten().enumerate() {
        match habits::check(ctx, v, None) {
            Ok(set) => new.push(set),
            Err(bad) => tell("habits", at, &bad),
        }
    }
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
    let now = habits::all(c)?;
    let grew = now.iter().filter(|k| touched.contains(&k.habit.id)).filter_map(|k| {
        let (before, streak) = (find(k.habit.id)?.life.streak(ctx), k.life.streak(ctx));
        streak.new_best(&before).then_some((k, streak))
    });
    let best = view::longest(grew).map(|(k, x)| json!({ "name": k.habit.set.name, "now": x.now, "per": x.per() }));
    for set in &new {
        touched.push(habits::add(c, ctx, &mut batch, set, false)?);
    }
    db::put_setting(c, "text", &json!(""))?;
    Ok(json!({ "saved": true, "batch": batch.keep(c)?, "records": writes.len(), "habits": new.len(), "touched": touched, "best": best }))
}
