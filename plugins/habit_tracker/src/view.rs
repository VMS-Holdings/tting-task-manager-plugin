//! What the screen draws: today, a week, one habit.
use crate::calc::{Life, Place, State, Streak, Week, sum};
use crate::day::{self, Ctx, shift};
use crate::habits::Kept;
use crate::model::{BACK, SLOTS, num};
use crate::rpc::{Out, Rpc, s, user};
use crate::{db, habits};
use chrono::{Datelike, Months, NaiveDate};
use rusqlite::Connection;
use serde_json::{Value, json};

const EIGHT: i64 = 8;

fn cell(ctx: &Ctx, k: &Kept, on: NaiveDate) -> Value {
    let mut v = k.record(on);
    let today = ctx.today();
    v["planned"] = json!(k.life.planned(ctx, on));
    v["future"] = json!(on > today);
    v["editable"] = json!((0..=BACK).contains(&(today - on).num_days()));
    v
}

pub fn total(ctx: &Ctx, all: &[Kept], on: NaiveDate) -> Week {
    Week { current: ctx.week_of(on) == ctx.week_of(ctx.today()), ..sum(all.iter().map(|k| k.life.week(ctx, on))) }
}

/// How many made-up habits there are, and the days written for them.
pub fn samples(all: &[Kept]) -> (usize, usize) {
    all.iter().filter(|k| k.habit.sample).fold((0, 0), |(n, days), k| (n + 1, days + k.life.records.len()))
}

/// The longest one, days before weeks, the first made of equals.
pub fn longest<'a>(of: impl Iterator<Item = (&'a Kept, Streak)>) -> Option<(&'a Kept, Streak)> {
    of.fold(None, |top: Option<(&Kept, Streak)>, x| match top {
        Some(t) if (!t.1.per_week, t.1.now) >= (!x.1.per_week, x.1.now) => Some(t),
        _ => Some(x),
    })
}

fn row(ctx: &Ctx, k: &Kept, on: NaiveDate) -> Value {
    json!({
        "habit": k.json(), "record": k.record(on), "streak": k.life.streak(ctx).json(), "week": k.life.week(ctx, on).json(),
        "starts": (on < k.life.start).then(|| day::write(k.life.start)),
    })
}

pub fn state(c: &Connection, ctx: &Ctx, args: &Value) -> Rpc {
    let all = habits::all(c)?;
    let today = ctx.today();
    let on = day::read(&s(args, "day")).filter(|d| *d <= today).unwrap_or(today);
    let done = |k: &Kept, d: NaiveDate| k.life.state(ctx, d) == State::Done;
    let (archived, active): (Vec<&Kept>, Vec<&Kept>) = all.iter().partition(|k| k.habit.archived);
    let at = |place: Place| active.iter().copied().filter(move |k| k.life.place(ctx, on) == place);
    let mut todo: Vec<&Kept> = at(Place::Todo).collect();
    todo.sort_by_key(|k| done(k, on));
    let rows = |of: Vec<&Kept>| of.into_iter().map(|k| row(ctx, k, on)).collect::<Vec<_>>();
    let groups: Vec<Value> = SLOTS
        .iter()
        .map(|slot| (slot, todo.iter().copied().filter(|k| k.habit.set.slot == *slot).collect::<Vec<_>>()))
        .filter(|(_, of)| !of.is_empty())
        .map(|(slot, of)| json!({ "slot": slot, "rows": rows(of) }))
        .collect();
    let long = longest(active.iter().map(|k| (*k, k.life.streak(ctx))).filter(|x| x.1.now > 0));
    let (habits, records) = samples(&all);
    Ok(json!({
        "rev": db::rev(c)?, "today": day::write(today), "day": day::write(on), "early": ctx.minute() < 240,
        "week_start": if ctx.sunday_first { "sunday" } else { "monday" }, "text": db::setting(c, "text")?.as_str().unwrap_or_default(),
        "active": active.len(), "archived_n": archived.len(), "sample": { "habits": habits, "records": records },
        "total": total(ctx, &all, today).json(), "last_rate": total(ctx, &all, shift(today, -7)).rate(),
        "longest": long.map(|(k, x)| json!({ "id": k.habit.id, "name": k.habit.set.name, "emoji": k.habit.set.emoji, "now": x.now, "per": x.per() })),
        "strip": (0..7).rev().map(|n| shift(today, -n)).map(|d| json!({ "date": day::write(d), "done": all.iter().filter(|k| done(k, d)).count() })).collect::<Vec<_>>(),
        "todo": todo.len(), "done": todo.iter().filter(|k| done(k, on)).count(), "groups": groups,
        "full": rows(at(Place::Full).collect()), "resting": rows(at(Place::Resting).collect()),
        "archived": archived.iter().map(|k| json!({ "id": k.habit.id, "name": k.habit.set.name, "emoji": k.habit.set.emoji, "total": k.life.total(ctx) })).collect::<Vec<_>>(),
    }))
}

pub fn week(c: &Connection, ctx: &Ctx, args: &Value) -> Rpc {
    let all = habits::all(c)?;
    let this = ctx.week_of(ctx.today());
    let oldest = all.iter().map(|k| ctx.week_of(k.life.begin())).min().unwrap_or(this).min(this);
    let from = day::read(&s(args, "from")).map_or(this, |d| ctx.week_of(d)).clamp(oldest, this);
    let days: Vec<NaiveDate> = (0..7).map(|n| shift(from, n)).collect();
    let shown = |life: &Life| life.week(ctx, from).t > 0 || life.past(ctx).any(|(d, _)| days.contains(&d));
    let rows: Vec<Value> = all
        .iter()
        .filter(|k| shown(&k.life))
        .map(|k| json!({ "habit": k.json(), "cells": days.iter().map(|d| cell(ctx, k, *d)).collect::<Vec<_>>(), "week": k.life.week(ctx, from).json() }))
        .collect();
    let eight: Vec<Value> = (0..EIGHT)
        .rev()
        .map(|n| shift(this, -7 * n))
        .map(|w| (w, total(ctx, &all, w)))
        .map(|(w, t)| json!({ "from": day::write(w), "rate": t.rate(), "current": t.current }))
        .collect();
    Ok(json!({
        "from": day::write(from), "to": day::write(days[6]), "days": days.iter().map(|d| day::write(*d)).collect::<Vec<_>>(), "today": day::write(ctx.today()),
        "current": from == this, "prev": from > oldest, "next": from < this, "rows": rows, "total": total(ctx, &all, from).json(), "eight": eight,
        "week_start": if ctx.sunday_first { "sunday" } else { "monday" },
    }))
}

pub fn habit(c: &Connection, ctx: &Ctx, args: &Value) -> Rpc {
    let k = args["id"].as_i64().map(|id| habits::one(c, id)).transpose()?.flatten().ok_or_else(|| user("error.habit_gone"))?;
    let four = k.life.four(ctx);
    Ok(json!({
        "habit": k.json(), "streak": k.life.streak(ctx).json(), "total": k.life.total(ctx), "week": k.life.week(ctx, ctx.today()).json(), "four": four.rate(),
        "amount_all": num(k.life.past(ctx).map(|(_, r)| r.amount).sum()), "month": month(ctx, &k, &s(args, "month"))?,
    }))
}

fn month(ctx: &Ctx, k: &Kept, asked: &str) -> Out<Value> {
    let first_of = |d: NaiveDate| d.with_day(1).unwrap_or(d);
    let this = first_of(ctx.today());
    let oldest = first_of(k.life.begin()).min(this);
    let first = day::read(&format!("{asked}-01")).unwrap_or(this).clamp(oldest, this);
    let next = first + Months::new(1);
    let days = (0..(next - first).num_days()).map(|n| shift(first, n));
    let written: Vec<_> = k.life.past(ctx).filter(|(d, _)| (first..next).contains(d)).collect();
    let notes = written.iter().rev().filter(|(_, r)| !r.note.is_empty());
    Ok(json!({
        "ym": first.format("%Y-%m").to_string(), "prev": first > oldest, "next": first < this,
        "done": written.iter().filter(|(_, r)| r.state() == State::Done).count(), "amount": num(written.iter().map(|(_, r)| r.amount).sum()),
        "first": (first - ctx.week_of(first)).num_days(), "cells": days.map(|d| cell(ctx, k, d)).collect::<Vec<_>>(),
        "notes": notes.map(|(d, r)| json!({ "date": day::write(*d), "state": r.state().as_str(), "note": r.note })).collect::<Vec<_>>(),
    }))
}
