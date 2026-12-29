//! Reading, checking and changing habits. The screen, the line a person wrote and the tools all go through here.
use crate::calc::{Life, Rec, State};
use crate::day::{self, Ctx, shift};
use crate::model::{self, BACK, EMOJI, Freq, GOAL_MAX, Habit, MOTTO_MAX, Mark, NAME_MAX, SLOTS, Set, UNIT_MAX, UNITS, hundredths, num};
use crate::rpc::{Out, Rpc, s, user};
use crate::undo::Batch;
use crate::db;
use chrono::{NaiveDate, NaiveTime};
use rusqlite::{Connection, Row};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub const ACTIVE_MAX: usize = 50;
pub const HABITS_MAX: usize = 200;
const AHEAD: i64 = 365;
const REMINDERS_MAX: usize = 4;

/// A field and the locale key of what is wrong with it.
pub type Wrong = (&'static str, &'static str);

pub fn wrongs(of: &[Wrong]) -> Value {
    json!({ "saved": false, "wrong": of.iter().map(|(field, key)| json!({ "field": field, "key": key })).collect::<Vec<_>>() })
}

#[derive(Debug, Clone)]
pub struct Kept {
    pub habit: Habit,
    pub life: Life,
}

impl Kept {
    pub fn json(&self) -> Value {
        let (h, n) = (&self.habit, self.life.records.len());
        let mut v = h.set.json();
        for (k, x) in [("id", json!(h.id)), ("archived", json!(h.archived)), ("sample", json!(h.sample)), ("ver", json!(h.ver)), ("records", json!(n)), ("locked", json!(n > 0))] {
            v[k] = x;
        }
        v
    }

    /// A day as it would be shown, written or not.
    pub fn record(&self, on: NaiveDate) -> Value {
        record_json(&self.habit, on, self.life.records.get(&on))
    }
}

pub fn record_json(h: &Habit, on: NaiveDate, rec: Option<&Rec>) -> Value {
    let state = rec.map_or(State::Empty, Rec::state);
    let goal = rec.filter(|_| state != State::Empty).map_or(h.set.goal, |r| r.goal);
    json!({
        "habit_id": h.id, "date": day::write(on), "amount": num(rec.map_or(0, |r| r.amount)), "goal": num(goal), "mark": rec.map_or("", |r| r.mark.as_str()),
        "note": rec.map_or("", |r| r.note.as_str()), "state": state.as_str(), "ver": rec.map_or(0, |r| r.ver),
    })
}

fn date(text: &str) -> NaiveDate {
    day::read(text).unwrap_or_default()
}

/// `amount, goal, mark, note, ver`.
pub fn rec(r: &Row<'_>) -> rusqlite::Result<Rec> {
    Ok(Rec { amount: r.get(0)?, goal: r.get(1)?, mark: Mark::of(&r.get::<_, String>(2)?), note: r.get(3)?, ver: r.get(4)? })
}

/// In the order they were made.
pub fn all(c: &Connection) -> Out<Vec<Kept>> {
    load(c, None)
}

pub fn one(c: &Connection, id: i64) -> Out<Option<Kept>> {
    Ok(load(c, Some(id))?.pop())
}

pub fn active(c: &Connection) -> Out<Vec<Kept>> {
    Ok(all(c)?.into_iter().filter(|k| !k.habit.archived).collect())
}

fn load(c: &Connection, only: Option<i64>) -> Out<Vec<Kept>> {
    let of = |column: &str| only.map_or(String::new(), |id| format!("WHERE {column} = {id}"));
    let mut found = db::all(
        c,
        &format!("SELECT id, name, emoji, motto, kind, goal, unit, unit_name, step, start, slot, reminders, archived, sample, ver FROM habits {} ORDER BY id", of("id")),
        [],
        |r| {
            let start = date(&r.get::<_, String>(9)?);
            let set = Set {
                name: r.get(1)?,
                emoji: r.get(2)?,
                motto: r.get(3)?,
                counts: r.get::<_, String>(4)? == "amount",
                goal: r.get(5)?,
                unit: r.get(6)?,
                unit_name: r.get(7)?,
                step: r.get(8)?,
                freq: model::DAILY,
                start,
                slot: r.get(10)?,
                reminders: serde_json::from_str(&r.get::<_, String>(11)?).unwrap_or_default(),
            };
            let habit = Habit { id: r.get(0)?, set, archived: r.get(12)?, sample: r.get(13)?, ver: r.get(14)? };
            Ok(Kept { habit, life: Life { start, freqs: vec![], pauses: vec![], records: BTreeMap::new() } })
        },
    )?;
    let at: BTreeMap<i64, usize> = found.iter().enumerate().map(|(n, k)| (k.habit.id, n)).collect();
    let freqs = db::all(c, &format!("SELECT habit_id, since, type, days, n, base FROM freqs {} ORDER BY since", of("habit_id")), [], |r| {
        let (kind, base) = (r.get::<_, String>(2)?, r.get::<_, String>(5)?);
        let freq = match kind.as_str() {
            "days" => Freq::Days(r.get::<_, i64>(3)? as u8),
            "weekly" => Freq::Weekly(r.get(4)?),
            _ => Freq::Interval { n: r.get(4)?, base: day::read(&base) },
        };
        Ok((r.get::<_, i64>(0)?, day::read(&r.get::<_, String>(1)?), freq))
    })?;
    for (id, since, freq) in freqs {
        let k = &mut found[at[&id]];
        k.habit.set.freq = freq.clone();
        k.life.freqs.push((since, freq));
    }
    let pauses = db::all(c, &format!("SELECT habit_id, from_day, to_day FROM pauses {}", of("habit_id")), [], |r| {
        Ok((r.get::<_, i64>(0)?, date(&r.get::<_, String>(1)?), r.get::<_, Option<String>>(2)?.map(|d| date(&d))))
    })?;
    for (id, from, to) in pauses {
        found[at[&id]].life.pauses.push((from, to));
    }
    let records = db::all(c, &format!("SELECT amount, goal, mark, note, ver, habit_id, day FROM records {}", of("habit_id")), [], |r| {
        Ok((r.get::<_, i64>(5)?, date(&r.get::<_, String>(6)?), rec(r)?))
    })?;
    for (id, on, rec) in records {
        found[at[&id]].life.records.insert(on, rec);
    }
    Ok(found)
}

fn plain(name: &str) -> String {
    name.split_whitespace().collect::<String>().to_lowercase()
}

/// Another habit with the same name, archived ones too.
pub fn same_name<'a>(all: &'a [Kept], name: &str, but: Option<i64>) -> Option<&'a Kept> {
    all.iter().find(|k| Some(k.habit.id) != but && plain(&k.habit.set.name) == plain(name))
}

/// Reads a whole `Set`. What is missing gets its default, except the name and the goal. `old`: the habit it changes.
pub fn check(ctx: &Ctx, v: &Value, old: Option<&Kept>) -> Result<Set, Vec<Wrong>> {
    let mut bad: Vec<Wrong> = vec![];
    let mut test = |ok: bool, field: &'static str, key: &'static str| {
        if !ok {
            bad.push((field, key));
        }
        ok
    };
    let line = |k: &str| s(v, k).split_whitespace().collect::<Vec<_>>().join(" ");
    let or = |k: &str, or: &str| if v[k].is_null() { or.to_string() } else { s(v, k) };
    let (name, motto, emoji) = (line("name"), line("motto"), or("emoji", "⭐"));
    if test(!name.is_empty(), "name", "bad.name") {
        test(name.chars().count() <= NAME_MAX, "name", "bad.name_long");
    }
    test(motto.chars().count() <= MOTTO_MAX, "motto", "bad.motto_long");
    test(emoji.is_empty() || EMOJI.contains(&emoji.as_str()), "emoji", "bad.emoji");
    let counts = v["kind"] == "amount";
    let (mut goal, mut step, mut unit, mut unit_name) = (100, 100, "times".to_string(), String::new());
    if counts {
        unit = or("unit", "times");
        test(UNITS.contains(&unit.as_str()), "unit", "bad.unit");
        if unit == "custom" {
            unit_name = line("unit_name");
            test((1..=UNIT_MAX).contains(&unit_name.chars().count()), "unit_name", "bad.unit");
        }
        let read = hundredths(&v["goal"]).filter(|n| (1..=GOAL_MAX).contains(n));
        if test(read.is_some(), "goal", "bad.goal") {
            goal = read.unwrap_or(goal);
            let given = if v["step"].is_null() { Some(model::default_step(&unit, goal)) } else { hundredths(&v["step"]) };
            // A lower goal takes a step the person did not touch down with it.
            let given = given.map(|n| if old.is_some_and(|k| k.habit.set.step == n && k.habit.set.goal != goal) { n.min(goal) } else { n });
            test(given.is_some_and(|n| (1..=goal).contains(&n)), "step", "bad.step");
            step = given.unwrap_or(step);
        }
    }
    if let Some(k) = old.filter(|k| !k.life.records.is_empty()) {
        test(counts == k.habit.set.counts, "kind", "bad.locked");
        if counts && k.habit.set.counts {
            test(unit == k.habit.set.unit, "unit", "bad.locked");
            test(unit != k.habit.set.unit || unit_name == k.habit.set.unit_name, "unit_name", "bad.locked");
        }
    }
    let freq = if v["freq"].is_null() { Some(model::DAILY) } else { Freq::read(&v["freq"]) };
    let freq_key = match v["freq"]["type"].as_str() {
        Some("weekly") => "bad.weekly",
        Some("interval") => "bad.interval",
        _ => "bad.days",
    };
    test(freq.is_some(), "freq", freq_key);
    let start = if v["start"].is_null() { Some(ctx.today()) } else { day::read(&s(v, "start")) };
    let near = |d: NaiveDate| (-BACK..=AHEAD).contains(&(d - ctx.today()).num_days()) || old.is_some_and(|k| k.habit.set.start == d);
    test(start.is_some_and(near), "start", "bad.start");
    let slot = Some(s(v, "slot")).filter(|x| SLOTS.contains(&x.as_str())).unwrap_or_else(|| "any".into());
    let mut reminders: Vec<String> = v["reminders"].as_array().into_iter().flatten().map(|x| x.as_str().unwrap_or_default().to_string()).collect();
    reminders.sort();
    reminders.dedup();
    test(reminders.len() <= REMINDERS_MAX && reminders.iter().all(|t| t.len() == 5 && NaiveTime::parse_from_str(t, "%H:%M").is_ok()), "reminders", "bad.reminders");
    if !bad.is_empty() {
        return Err(bad);
    }
    Ok(Set { name, emoji, motto, counts, goal, unit, unit_name, step, freq: freq.unwrap_or(model::DAILY), start: start.unwrap_or_default(), slot, reminders })
}

/// Room for `new` more habits.
pub fn room(all: &[Kept], new: usize) -> Out<()> {
    if all.len() + new > HABITS_MAX {
        return Err(user("error.habits_full"));
    }
    if all.iter().filter(|k| !k.habit.archived).count() + new > ACTIVE_MAX {
        return Err(user("error.active_full"));
    }
    Ok(())
}

fn put_freq(c: &Connection, id: i64, since: &str, freq: &Freq, base: &str) -> Out<()> {
    let (kind, days, n) = match freq {
        Freq::Days(bits) => ("days", i64::from(*bits), 0),
        Freq::Weekly(n) => ("weekly", 0, *n),
        Freq::Interval { n, .. } => ("interval", 0, *n),
    };
    c.execute("INSERT INTO freqs (habit_id, since, type, days, n, base) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", (id, since, kind, days, n, base))?;
    Ok(())
}

fn put_set(c: &Connection, id: i64, set: &Set, archived: bool, ver: i64) -> Out<()> {
    c.execute(
        "UPDATE habits SET name = ?2, emoji = ?3, motto = ?4, kind = ?5, goal = ?6, unit = ?7, unit_name = ?8, step = ?9, start = ?10, slot = ?11, reminders = ?12,
         archived = ?13, ver = ?14 WHERE id = ?1",
        rusqlite::params![
            id, set.name, set.emoji, set.motto, if set.counts { "amount" } else { "check" }, set.goal, set.unit, set.unit_name, set.step, day::write(set.start), set.slot,
            json!(set.reminders).to_string(), archived, ver
        ],
    )?;
    Ok(())
}

/// What is written today is measured by the goal of today.
fn follow_goal(c: &Connection, ctx: &Ctx, id: i64, goal: i64) -> Out<()> {
    c.execute("UPDATE records SET goal = ?3 WHERE habit_id = ?1 AND day >= ?2", (id, day::write(ctx.today()), goal))?;
    Ok(())
}

/// Adds a checked habit. The caller makes sure there is `room`.
pub fn add(c: &Connection, ctx: &Ctx, batch: &mut Batch, set: &Set, sample: bool) -> Out<i64> {
    let ver = batch.ver(c)?;
    c.execute(
        "INSERT INTO habits (name, kind, goal, step, start, sample, ver, created_at) VALUES ('', 'check', 100, 100, '', ?1, ?2, ?3)",
        (sample, ver, day::ms(ctx.now)),
    )?;
    let id = c.last_insert_rowid();
    put_set(c, id, set, false, ver)?;
    put_freq(c, id, "", &set.freq, "")?;
    batch.habit(c, id, None)?;
    Ok(id)
}

/// Changes a habit to a checked `set`. Nothing is written when it is the same.
pub fn change(c: &Connection, ctx: &Ctx, batch: &mut Batch, old: &Kept, set: &Set) -> Out<()> {
    let (id, was) = (old.habit.id, &old.habit.set);
    if set.json() == was.json() {
        return Ok(());
    }
    let ver = batch.ver(c)?;
    batch.habit(c, id, Some(snapshot(c, old)?))?;
    put_set(c, id, set, old.habit.archived, ver)?;
    if set.freq.json() != was.freq.json() {
        let since = day::write(ctx.week_of(ctx.today()));
        c.execute("DELETE FROM freqs WHERE habit_id = ?1 AND since >= ?2", (id, &since))?;
        let base = if matches!(set.freq, Freq::Interval { .. }) { day::write(ctx.today()) } else { String::new() };
        put_freq(c, id, &since, &set.freq, &base)?;
    }
    if set.goal != was.goal {
        follow_goal(c, ctx, id, set.goal)?;
    }
    Ok(())
}

/// `habit.save`: the whole habit as the panel shows it, new without an id.
pub fn save(c: &Connection, ctx: &Ctx, args: &Value) -> Rpc {
    let all = all(c)?;
    let id = args["id"].as_i64();
    let old = all.iter().find(|k| Some(k.habit.id) == id);
    if id.is_some() && old.is_none() {
        return Ok(json!({ "saved": false, "gone": true }));
    }
    let set = match check(ctx, &args["set"], old) {
        Ok(set) => set,
        Err(bad) => return Ok(wrongs(&bad)),
    };
    if let Some(k) = old.filter(|k| args["force"] != true && args["ver"].as_i64() != Some(k.habit.ver)) {
        let (mine, now) = (set.json(), k.habit.set.json());
        let changed: Vec<&String> = now.as_object().into_iter().flatten().filter(|(key, v)| mine[key.as_str()] != **v).map(|x| x.0).collect();
        if !changed.is_empty() {
            return Ok(json!({ "saved": false, "now": k.json(), "changed": changed }));
        }
    }
    let renamed = old.is_none_or(|k| k.habit.set.name != set.name);
    if renamed && args["allow_duplicate"] != true && same_name(&all, &set.name, id).is_some() {
        return Ok(json!({ "saved": false, "duplicate": true }));
    }
    let mut batch = Batch::default();
    let id = match old {
        Some(k) => {
            change(c, ctx, &mut batch, k, &set)?;
            k.habit.id
        }
        None => {
            room(&all, 1)?;
            add(c, ctx, &mut batch, &set, false)?
        }
    };
    Ok(json!({ "saved": true, "id": id, "batch": batch.keep(c)? }))
}

pub fn archive(c: &Connection, ctx: &Ctx, batch: &mut Batch, old: &Kept) -> Out<()> {
    if old.habit.archived {
        return Ok(());
    }
    let ver = batch.ver(c)?;
    batch.habit(c, old.habit.id, Some(snapshot(c, old)?))?;
    put_set(c, old.habit.id, &old.habit.set, true, ver)?;
    c.execute("INSERT OR REPLACE INTO pauses (habit_id, from_day, to_day) VALUES (?1, ?2, NULL)", (old.habit.id, day::write(ctx.today())))?;
    Ok(())
}

pub fn restore(c: &Connection, ctx: &Ctx, batch: &mut Batch, old: &Kept) -> Out<()> {
    if !old.habit.archived {
        return Ok(());
    }
    if active(c)?.len() >= ACTIVE_MAX {
        return Err(user("error.active_full"));
    }
    let ver = batch.ver(c)?;
    batch.habit(c, old.habit.id, Some(snapshot(c, old)?))?;
    put_set(c, old.habit.id, &old.habit.set, false, ver)?;
    let today = day::write(ctx.today());
    c.execute("DELETE FROM pauses WHERE habit_id = ?1 AND to_day IS NULL AND from_day >= ?2", (old.habit.id, &today))?;
    c.execute("UPDATE pauses SET to_day = ?2 WHERE habit_id = ?1 AND to_day IS NULL", (old.habit.id, day::write(shift(ctx.today(), -1))))?;
    Ok(())
}

/// With all its records.
pub fn delete(c: &Connection, id: i64) -> Out<()> {
    c.execute("DELETE FROM habits WHERE id = ?1", [id])?;
    db::bump(c)?;
    Ok(())
}

type FreqRow = (String, String, i64, i64, String);

fn snapshot(c: &Connection, k: &Kept) -> Out<Value> {
    let freqs = db::all(c, "SELECT since, type, days, n, base FROM freqs WHERE habit_id = ?1", [k.habit.id], |r| <FreqRow>::try_from(r))?;
    let pauses = db::all(c, "SELECT from_day, to_day FROM pauses WHERE habit_id = ?1", [k.habit.id], |r| <(String, Option<String>)>::try_from(r))?;
    let mut set = k.habit.set.json();
    // In hundredths, as they are kept.
    (set["goal"], set["step"]) = (json!(k.habit.set.goal), json!(k.habit.set.step));
    Ok(json!({ "set": set, "archived": k.habit.archived, "freqs": freqs, "pauses": pauses }))
}

/// Makes a habit what it was at a snapshot.
pub fn put_back(c: &Connection, ctx: &Ctx, id: i64, was: &Value, ver: i64) -> Out<()> {
    let v = &was["set"];
    let n = |k: &str| v[k].as_i64().unwrap_or(100);
    let set = Set {
        name: s(v, "name"),
        emoji: s(v, "emoji"),
        motto: s(v, "motto"),
        counts: v["kind"] == "amount",
        goal: n("goal"),
        unit: s(v, "unit"),
        unit_name: s(v, "unit_name"),
        step: n("step"),
        freq: model::DAILY,
        start: date(&s(v, "start")),
        slot: s(v, "slot"),
        reminders: serde_json::from_value(v["reminders"].clone()).unwrap_or_default(),
    };
    put_set(c, id, &set, was["archived"] == true, ver)?;
    follow_goal(c, ctx, id, set.goal)?;
    c.execute("DELETE FROM freqs WHERE habit_id = ?1", [id])?;
    for (since, kind, days, n, base) in serde_json::from_value::<Vec<FreqRow>>(was["freqs"].clone()).unwrap_or_default() {
        c.execute("INSERT INTO freqs (habit_id, since, type, days, n, base) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", (id, since, kind, days, n, base))?;
    }
    c.execute("DELETE FROM pauses WHERE habit_id = ?1", [id])?;
    for (from, to) in serde_json::from_value::<Vec<(String, Option<String>)>>(was["pauses"].clone()).unwrap_or_default() {
        c.execute("INSERT INTO pauses (habit_id, from_day, to_day) VALUES (?1, ?2, ?3)", (id, from, to))?;
    }
    Ok(())
}
