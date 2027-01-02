//! One day of one habit: what an act makes of it, and writing it.
use crate::calc::{Rec, State};
use crate::day::{self, Ctx};
use crate::habits::{self, Kept, Wrong, wrongs};
use crate::model::{AMOUNT_MAX, BACK, Habit, Mark, NOTE_MAX, hundredths};
use crate::rpc::{Out, Rpc, s, user};
use crate::undo::Batch;
use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Act {
    Add(i64),
    Total(i64),
    /// A counting habit is filled up to its goal.
    Done,
    Missed,
    Skipped,
    /// The amount and the mark go, the note stays.
    Clear,
}

/// What a day becomes. `note` replaces the note. `Ok(None)`: nothing is left of it. `Err`: a locale key.
pub fn become_of(h: &Habit, was: Option<&Rec>, act: Act, note: Option<&str>) -> Result<Option<Rec>, &'static str> {
    // A day already written keeps its goal; an empty one is filled by the goal of now.
    let goal = was.filter(|r| r.state() != State::Empty).map_or(h.set.goal, |r| r.goal);
    let had = was.map_or(0, |r| r.amount);
    let act = if h.set.counts { act } else { match act { Act::Add(_) | Act::Total(1..) => Act::Done, act => act } };
    let (amount, mark) = match act {
        Act::Add(n) => (had + n, Mark::None),
        Act::Total(n) => (n, Mark::None),
        Act::Done => (had.max(goal), Mark::None),
        Act::Missed => (0, Mark::Missed),
        Act::Skipped => (0, Mark::Skipped),
        Act::Clear => (0, Mark::None),
    };
    if amount > AMOUNT_MAX {
        return Err("error.too_much");
    }
    let note = note.map_or_else(|| was.map(|r| r.note.clone()).unwrap_or_default(), String::from);
    let rec = Rec { amount, goal: if amount == 0 && mark == Mark::None { h.set.goal } else { goal }, mark, note, ver: 0 };
    Ok((rec.amount > 0 || rec.mark != Mark::None || !rec.note.is_empty()).then_some(rec))
}

/// The same to a person, whenever it was written.
pub fn same(a: Option<&Rec>, b: Option<&Rec>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => (a.amount, a.mark, &a.note) == (b.amount, b.mark, &b.note),
        (a, b) => a.is_none() && b.is_none(),
    }
}

/// Why a day cannot be written.
pub fn blocked(ctx: &Ctx, on: NaiveDate) -> Option<&'static str> {
    match (ctx.today() - on).num_days() {
        ..0 => Some("future"),
        n if n > BACK => Some("too_old"),
        _ => None,
    }
}

pub fn read_day(ctx: &Ctx, text: &str) -> Result<NaiveDate, &'static str> {
    let on = day::read(text).ok_or("bad.date")?;
    match blocked(ctx, on) {
        Some("future") => Err("bad.future"),
        Some(_) => Err("bad.too_old"),
        None => Ok(on),
    }
}

pub fn read_amount(v: &Value) -> Result<i64, &'static str> {
    if v.is_null() || v == "" {
        return Err("bad.no_amount");
    }
    hundredths(v).filter(|n| (0..=AMOUNT_MAX).contains(n)).ok_or("bad.amount")
}

/// `None` when no note was given.
pub fn read_note(v: &Value) -> Result<Option<String>, &'static str> {
    let note = v.as_str().map(|t| t.trim().to_string());
    if note.as_ref().is_some_and(|t| t.chars().count() > NOTE_MAX) { Err("bad.note_long") } else { Ok(note) }
}

pub fn find(c: &Connection, id: &Value) -> Out<Kept> {
    id.as_i64().map(|id| habits::one(c, id)).transpose()?.flatten().ok_or_else(|| user("error.habit_gone"))
}

/// Writes a day and tells what came of it.
pub fn put(c: &Connection, ctx: &Ctx, mut kept: Kept, on: NaiveDate, rec: Option<Rec>, batch: &mut Batch) -> Out<Value> {
    let (was, before) = (kept.record(on), kept.life.streak(ctx));
    if !same(kept.life.records.get(&on), rec.as_ref()) {
        batch.record(c, kept.habit.id, on, rec.as_ref())?;
        let ver = batch.ver(c)?;
        match rec {
            Some(r) => kept.life.records.insert(on, Rec { ver, ..r }),
            None => kept.life.records.remove(&on),
        };
    }
    let streak = kept.life.streak(ctx);
    Ok(json!({ "record": kept.record(on), "was": was, "streak": streak.json(), "new_best": streak.new_best(&before) }))
}

/// `record`: one press on the screen.
pub fn press(c: &Connection, ctx: &Ctx, args: &Value) -> Rpc {
    let kept = find(c, &args["habit_id"])?;
    let on = read_day(ctx, &s(args, "date")).map_err(user)?;
    let note = read_note(&args["note"]).map_err(user)?;
    let was = kept.life.records.get(&on);
    let act = match args["op"].as_str().unwrap_or_default() {
        "add" if args["amount"].is_null() => Act::Add(kept.habit.set.step),
        "add" => Act::Add(read_amount(&args["amount"]).map_err(user)?),
        "total" => Act::Total(read_amount(&args["amount"]).map_err(user)?),
        "done" => Act::Done,
        "missed" => Act::Missed,
        "skipped" => Act::Skipped,
        "clear" | "erase" => Act::Clear,
        _ => return Err(user("error.failed")),
    };
    let rec = if args["op"] == "erase" { None } else { become_of(&kept.habit, was, act, note.as_deref()).map_err(user)? };
    let mut batch = Batch::default();
    let mut out = put(c, ctx, kept, on, rec, &mut batch)?;
    out["batch"] = batch.keep(c)?;
    Ok(out)
}

/// `day.save`: the whole day as the window shows it.
pub fn save_day(c: &Connection, ctx: &Ctx, args: &Value) -> Rpc {
    let kept = find(c, &args["habit_id"])?;
    let mut bad: Vec<Wrong> = vec![];
    let on = read_day(ctx, &s(args, "date")).map_err(|k| bad.push(("date", k))).unwrap_or_default();
    let note = read_note(&args["note"]).map_err(|k| bad.push(("note", k))).unwrap_or_default().unwrap_or_default();
    let act = match args["state"].as_str().unwrap_or_default() {
        "missed" => Act::Missed,
        "skipped" => Act::Skipped,
        "empty" => Act::Clear,
        _ if !kept.habit.set.counts => Act::Done,
        _ => {
            let n = read_amount(&args["amount"]).and_then(|n| if n == 0 { Err("bad.no_amount") } else { Ok(n) });
            Act::Total(n.map_err(|k| bad.push(("amount", k))).unwrap_or_default())
        }
    };
    if !bad.is_empty() {
        return Ok(wrongs(&bad));
    }
    let was = kept.life.records.get(&on);
    if args["force"] != true && args["ver"].as_i64().unwrap_or_default() != was.map_or(0, |r| r.ver) {
        return Ok(json!({ "saved": false, "now": kept.record(on) }));
    }
    let rec = become_of(&kept.habit, was, act, Some(&note)).map_err(user)?;
    let mut batch = Batch::default();
    let mut out = put(c, ctx, kept, on, rec, &mut batch)?;
    (out["saved"], out["batch"]) = (json!(true), batch.keep(c)?);
    Ok(out)
}

