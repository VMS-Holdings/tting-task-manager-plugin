//! Running hours: the readings of each counter, and what they say about a day.
use crate::app::{App, Who};
use crate::book::Book;
use crate::calc::{self, Date, num, round1};
use crate::db::{all, one};
use crate::rpc::{Out, Rpc, user};
use crate::store::{self, About, day, id};
use rusqlite::Connection;
use serde_json::{Value, json};

/// Something that cannot be saved: the words for it, the field, and what the words need.
pub type Bad = (&'static str, &'static str, Value);

pub fn list(app: &App, a: &Value) -> Rpc {
    let b = app.book()?;
    let v = b.vessel(id(a, "vessel")?).ok_or(user("error.gone"))?;
    let row = |p: &&crate::book::Part| {
        let r = b.readings_of(p.id);
        json!({ "component": p.id, "name": p.name, "hours": r.last().map(|r| num(r.hours)), "per_day": calc::per_day(r).map(num), "on": r.last().map(|r| r.on) })
    };
    Ok(json!({ "rows": b.tree(Some(v.id), None).iter().filter(|p| p.counter).map(row).collect::<Vec<_>>() }))
}

pub fn get(app: &App, a: &Value) -> Rpc {
    let (b, c) = (app.book()?, app.db()?);
    let p = b.parts.get(&id(a, "component")?).ok_or(user("error.gone"))?;
    let rows = all(&c, "SELECT id, day, hours, by, at FROM readings WHERE component = ?1 ORDER BY day", [p.id], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, f64>(2)?, r.get::<_, String>(3)?, r.get::<_, i64>(4)?))
    })?;
    let mut out: Vec<Value> = vec![];
    for (i, (id, on, hours, by, at)) in rows.iter().enumerate() {
        let before = i.checked_sub(1).map(|i| &rows[i]);
        let more = before.map(|b| hours - b.2);
        let days = before.and_then(|b| Some((calc::day(on)? - calc::day(&b.1)?).num_days()));
        let rate = more.zip(days).map(|(more, days)| num(more / days.max(1) as f64));
        out.push(json!({ "id": id, "on": on, "hours": num(*hours), "by": by, "at": at, "more": more.map(num), "per_day": rate }));
    }
    out.reverse();
    Ok(json!({ "component": p.id, "name": p.name, "rows": out }))
}

pub fn monthly(app: &App, a: &Value) -> Rpc {
    let b = app.book()?;
    let year = a["year"].as_i64().and_then(|y| i32::try_from(y).ok()).filter(|y| (1971..=2199).contains(y)).ok_or(user("error.date"))?;
    let mut rows = vec![];
    for v in b.vessels.iter().filter(|v| a["vessel"].as_i64().is_none_or(|x| x == v.id)) {
        for p in b.tree(Some(v.id), None).iter().filter(|p| p.counter) {
            let months = calc::monthly(b.readings_of(p.id), year);
            let total = months.as_ref().filter(|m| m.iter().any(Option::is_some)).map(|m| num(m.iter().flatten().sum()));
            rows.push(json!({ "component": p.id, "name": p.name, "vessel": v.id, "months": months.map(|m| m.into_iter().map(|n| n.map(num)).collect::<Vec<_>>()), "total": total }));
        }
    }
    Ok(json!({ "year": year, "rows": rows }))
}

const MOST: f64 = 10_000_000.0;

/// Hours no counter can show: the words for it and what the words need.
pub fn out_of_range(hours: f64) -> Option<(&'static str, Value)> {
    match hours {
        h if h < 0.0 => Some(("bad.negative", json!({}))),
        h if h > MOST => Some(("bad.too_big", json!({ "max": num(MOST) }))),
        _ => None,
    }
}

/// Whether a value fits between the readings before and after that day.
pub fn fits(c: &Connection, counter: i64, on: Date, hours: f64) -> Out<Option<Bad>> {
    let side = |sql: &str| Ok::<_, rusqlite::Error>(one(c, sql, (counter, on.to_string()), |r| r.get::<_, Option<f64>>(0))?.flatten());
    let low = side("SELECT max(hours) FROM readings WHERE component = ?1 AND day < ?2")?;
    let high = side("SELECT min(hours) FROM readings WHERE component = ?1 AND day > ?2")?;
    if low.is_none_or(|l| hours >= l) && high.is_none_or(|h| hours <= h) {
        return Ok(None);
    }
    let key = match (low, high) {
        (Some(_), Some(_)) => "bad.hours_range",
        (Some(_), None) => "bad.hours_low",
        _ => "bad.hours_high",
    };
    Ok(Some((key, "hours", json!({ "min": low.map(num), "max": high.map(num) }))))
}

/// Growing by more than 24 hours a day since the reading before, or until the one after.
fn too_fast(c: &Connection, counter: i64, on: Date, hours: f64) -> Out<bool> {
    let near = |sql: &str| one(c, sql, (counter, on.to_string()), |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?)));
    let sides = [
        near("SELECT day, hours FROM readings WHERE component = ?1 AND day < ?2 ORDER BY day DESC LIMIT 1")?,
        near("SELECT day, hours FROM readings WHERE component = ?1 AND day > ?2 ORDER BY day LIMIT 1")?,
    ];
    let fast = |(d, h): &(String, f64)| calc::day(d).is_some_and(|d| (hours - h).abs() > 24.0 * (on - d).num_days().abs() as f64);
    Ok(sides.iter().flatten().any(fast))
}

/// Puts one value into the readings, in place of the one of that day.
pub fn put(c: &Connection, b: &Book, who: &Who, counter: i64, on: Date, hours: f64, batch: Option<&str>) -> Out<i64> {
    let day = on.to_string();
    let had = one(c, "SELECT hours FROM readings WHERE component = ?1 AND day = ?2", (counter, &day), |r| r.get::<_, f64>(0))?;
    c.execute(
        "INSERT INTO readings (component, day, hours, by, at, batch) VALUES (?1,?2,?3,?4,?5,?6)
         ON CONFLICT (component, day) DO UPDATE SET hours = excluded.hours, by = excluded.by, at = excluded.at",
        (counter, &day, hours, &who.name, store::now(), batch),
    )?;
    let id = c.query_row("SELECT id FROM readings WHERE component = ?1 AND day = ?2", (counter, &day), |r| r.get(0))?;
    if had != Some(hours) {
        store::log(c, who, &about(b, counter, id), "hours", &json!(had.map(num)), &num(hours))?;
    }
    Ok(id)
}

fn about(b: &Book, counter: i64, reading: i64) -> About {
    let p = &b.parts[&counter];
    About { target: "hours", id: Some(reading), vessel: p.vessel, component: Some(counter), name: p.name.clone(), sample: b.is_sample(p.vessel) }
}

/// Saves what fits and tells what does not. Nothing stays when anything does not: see `App::write`.
pub fn put_rows<'a>(c: &Connection, b: &Book, who: &Who, rows: impl Iterator<Item = (usize, &'a Value)>, batch: Option<&str>) -> Out<(Vec<Value>, Vec<i64>, usize)> {
    let (mut bad, mut fast, mut n) = (vec![], vec![], 0);
    for (i, row) in rows {
        let part = id(row, "component")?;
        if b.parts.get(&part).is_none_or(|p| p.vessel.is_none()) {
            return Err(user("error.gone"));
        }
        let on = day(&row["on"])?.ok_or(user("error.date"))?;
        let hours = row["hours"].as_f64().map(round1).ok_or(user("error.number"))?;
        let counter = b.counter(part);
        let trouble = match counter {
            None => Some(("due.no_counter", "hours", json!({}))),
            _ if on > b.today => Some(("bad.future", "on", json!({}))),
            _ if out_of_range(hours).is_some() => out_of_range(hours).map(|(key, vars)| (key, "hours", vars)),
            Some(counter) => fits(c, counter, on, hours)?,
        };
        match (trouble, counter) {
            (Some((error, field, vars)), _) => bad.push(json!({ "error": error, "vars": vars, "field": field, "id": part, "i": i })),
            (None, Some(counter)) => {
                if too_fast(c, counter, on, hours)? {
                    fast.push(part);
                }
                put(c, b, who, counter, on, hours, batch)?;
                n += 1;
            }
            _ => {}
        }
    }
    Ok((bad, fast, n))
}

fn rows(a: &Value) -> impl Iterator<Item = (usize, &Value)> {
    a["rows"].as_array().into_iter().flatten().enumerate()
}

pub fn save(app: &App, a: &Value) -> Rpc {
    app.write(a, |c, who| {
        let (bad, fast, n) = put_rows(c, &*app.book_in(c)?, who, rows(a), None)?;
        Ok(if bad.is_empty() { json!({ "saved": n, "fast": fast }) } else { store::bad(bad) })
    })
}

/// The same check without saving, while the person is writing.
pub fn check(app: &App, a: &Value) -> Rpc {
    app.dry(|c, who| {
        let (bad, fast, _) = put_rows(c, &*app.book_in(c)?, who, rows(a), None)?;
        Ok(json!({ "bad": bad, "fast": fast }))
    })
}

/// Takes a reading out with every later one: what came after was counted on top of it.
pub fn delete(app: &App, a: &Value) -> Rpc {
    app.write(a, |c, who| {
        let b = app.book_in(c)?;
        let Some((counter, day)) = one(c, "SELECT component, day FROM readings WHERE id = ?1", [id(a, "id")?], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? else {
            return Ok(json!({ "gone": true }));
        };
        let gone = all(c, "SELECT id, hours FROM readings WHERE component = ?1 AND day >= ?2 ORDER BY day", (counter, &day), |r| Ok((r.get::<_, i64>(0)?, r.get::<_, f64>(1)?)))?;
        for (id, hours) in &gone {
            store::log(c, who, &about(&b, counter, *id), "hours", &num(*hours), &Value::Null)?;
        }
        c.execute("DELETE FROM readings WHERE component = ?1 AND day >= ?2", (counter, &day))?;
        Ok(json!({ "n": gone.len() }))
    })
}

/// The hours a person wrote, or nothing.
pub fn wanted(v: &Value) -> Out<Option<f64>> {
    match v.as_f64() {
        Some(n) => Ok(Some(round1(n))),
        None if v.is_null() || v == "" => Ok(None),
        None => Err(user("error.number")),
    }
}
