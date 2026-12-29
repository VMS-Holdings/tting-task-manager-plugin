//! What one press changed. It is taken back only where it is still as the press left it.
use crate::calc::Rec;
use crate::day::{self, Ctx};
use crate::model::Mark;
use crate::rpc::{Out, Rpc, user};
use crate::{db, habits};
use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::{Value, json};

const KEPT_MS: i64 = 24 * 60 * 60 * 1000;

#[derive(Default)]
pub struct Batch {
    ver: i64,
    items: Vec<Value>,
}

impl Batch {
    /// The version of everything this press writes.
    pub fn ver(&mut self, c: &Connection) -> Out<i64> {
        if self.ver == 0 {
            self.ver = db::bump(c)?;
        }
        Ok(self.ver)
    }

    /// Writes a day, or removes it.
    pub fn record(&mut self, c: &Connection, habit: i64, on: NaiveDate, rec: Option<&Rec>) -> Out<()> {
        let was = db::one(c, "SELECT amount, goal, mark, note, ver FROM records WHERE habit_id = ?1 AND day = ?2", (habit, day::write(on)), habits::rec)?;
        let ver = self.ver(c)?;
        write(c, habit, on, rec, ver)?;
        let was = was.map(|r| json!({ "amount": r.amount, "goal": r.goal, "mark": r.mark.as_str(), "note": r.note }));
        self.items.push(json!({ "habit": habit, "day": day::write(on), "was": was, "ver": if rec.is_some() { ver } else { 0 } }));
        Ok(())
    }

    /// Notes how a habit was, before it is changed. `None`: it was not there.
    pub fn habit(&mut self, c: &Connection, id: i64, was: Option<Value>) -> Out<()> {
        let ver = self.ver(c)?;
        self.items.push(json!({ "habit": id, "was": was, "ver": ver }));
        Ok(())
    }

    /// The name to take it back by, null when nothing changed.
    pub fn keep(self, c: &Connection) -> Rpc {
        if self.items.is_empty() {
            return Ok(Value::Null);
        }
        let (id, now) = (day::batch(), day::now_ms());
        c.execute("DELETE FROM undo WHERE at < ?1", [now - KEPT_MS])?;
        c.execute("INSERT INTO undo (batch, at, items) VALUES (?1, ?2, ?3)", (&id, now, Value::Array(self.items).to_string()))?;
        Ok(json!(id))
    }
}

fn write(c: &Connection, habit: i64, on: NaiveDate, rec: Option<&Rec>, ver: i64) -> Out<()> {
    let on = day::write(on);
    c.execute("DELETE FROM records WHERE habit_id = ?1 AND day = ?2", (habit, &on))?;
    if let Some(r) = rec {
        c.execute(
            "INSERT INTO records (habit_id, day, amount, goal, mark, note, ver) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            (habit, &on, r.amount, r.goal, r.mark.as_str(), &r.note, ver),
        )?;
    }
    Ok(())
}

pub fn back(c: &Connection, ctx: &Ctx, batch: &str) -> Rpc {
    let items: Option<String> = db::one(c, "SELECT items FROM undo WHERE batch = ?1", [batch], |r| r.get(0))?;
    let items: Vec<Value> = items.and_then(|s| serde_json::from_str(&s).ok()).ok_or_else(|| user("error.nothing_to_undo"))?;
    c.execute("DELETE FROM undo WHERE batch = ?1", [batch])?;
    let ver = db::bump(c)?;
    let (mut undone, mut kept) = (0, 0);
    let (days, whole): (Vec<&Value>, Vec<&Value>) = items.iter().partition(|x| x["day"].is_string());
    // A new habit and the days written with it are one thing: all of it goes or all of it stays.
    let (with_new, days): (Vec<&Value>, Vec<&Value>) = days.into_iter().partition(|x| whole.iter().any(|w| w["was"].is_null() && w["habit"] == x["habit"]));
    for x in days.into_iter().chain(whole) {
        let done = if x["day"].is_string() {
            back_day(c, ctx, x, ver)?
        } else if x["was"].is_null() {
            back_new(c, x, with_new.iter().filter(|d| d["habit"] == x["habit"]).count())?
        } else {
            back_habit(c, ctx, x, ver)?
        };
        if done { undone += 1 } else { kept += 1 }
    }
    Ok(json!({ "undone": undone, "kept": kept }))
}

fn back_day(c: &Connection, ctx: &Ctx, x: &Value, ver: i64) -> Out<bool> {
    let id = x["habit"].as_i64().unwrap_or_default();
    let Some((on, kept)) = day::read(x["day"].as_str().unwrap_or_default()).zip(habits::one(c, id)?) else { return Ok(false) };
    if kept.life.records.get(&on).map_or(0, |r| r.ver) != x["ver"].as_i64().unwrap_or_default() {
        return Ok(false);
    }
    let was = &x["was"];
    let n = |k: &str| was[k].as_i64().unwrap_or_default();
    // The goal of today is always the goal the habit has now.
    let goal = if on >= ctx.today() { kept.habit.set.goal } else { n("goal") };
    let rec = Rec { amount: n("amount"), goal, mark: Mark::of(was["mark"].as_str().unwrap_or_default()), note: was["note"].as_str().unwrap_or_default().into(), ver };
    write(c, id, on, (!was.is_null()).then_some(&rec), ver)?;
    Ok(true)
}

/// `days`: how many were written with it.
fn back_new(c: &Connection, x: &Value, days: usize) -> Out<bool> {
    let Some(kept) = habits::one(c, x["habit"].as_i64().unwrap_or_default())? else { return Ok(false) };
    let own = |ver: i64| Some(ver) == x["ver"].as_i64();
    if !own(kept.habit.ver) || kept.life.records.len() != days || !kept.life.records.values().all(|r| own(r.ver)) {
        return Ok(false);
    }
    habits::delete(c, kept.habit.id)?;
    Ok(true)
}

fn back_habit(c: &Connection, ctx: &Ctx, x: &Value, ver: i64) -> Out<bool> {
    let Some(kept) = habits::one(c, x["habit"].as_i64().unwrap_or_default())? else { return Ok(false) };
    if Some(kept.habit.ver) != x["ver"].as_i64() {
        return Ok(false);
    }
    habits::put_back(c, ctx, kept.habit.id, &x["was"], ver)?;
    Ok(true)
}
