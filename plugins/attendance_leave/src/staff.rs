//! The people whose days are counted.
use crate::accrual;
use crate::book::{Book, Staff};
use crate::day::{self, DAY};
use crate::form::{self, Bad, bad, given, number};
use crate::rpc::{Out, Rpc, user};
use crate::words;
use chrono::NaiveDateTime;
use rusqlite::Connection;
use serde_json::{Value, json};

const NAME: usize = 40;

/// What can be changed of a person: `old` fills in what is left out.
pub fn read(b: &Book, old: Option<&Staff>, v: &Value) -> Result<Staff, Bad> {
    let mut wrong = Bad::new();
    let blank = Staff::new(0, "", chrono::NaiveDate::default());
    let base = old.unwrap_or(&blank);
    let left_out = |k: &str| old.is_some() && v.get(k).is_none();
    let name = if left_out("name") { base.name.clone() } else { form::line(v["name"].as_str().unwrap_or_default()) };
    if name.is_empty() {
        wrong.extend(bad("name", "bad.name_empty"));
    } else if name.chars().count() > NAME {
        wrong.extend(bad("name", "bad.name_long"));
    } else if b.staff.iter().any(|s| s.id != base.id && words::key(&s.name) == words::key(&name)) {
        wrong.extend(bad("name", "bad.name_taken"));
    }
    let joined = if left_out("joined") { Some(base.joined) } else { form::date(&v["joined"]) };
    if joined.is_none() {
        wrong.extend(bad("joined", "bad.day"));
    }
    let last = if left_out("last_day") { base.last } else { form::date(&v["last_day"]) };
    if last.is_none() && given(v, "last_day").is_some() {
        wrong.extend(bad("last_day", "bad.day"));
    } else if last.zip(joined).is_some_and(|(last, joined)| last < joined) {
        wrong.extend(bad("last_day", "bad.last_before_joined"));
    }
    let weekdays = match v["weekdays"].as_array() {
        None => base.weekdays.clone(),
        Some(list) => (1..=7).filter(|n| list.contains(&json!(n))).map(|n: i64| n.to_string()).collect(),
    };
    if weekdays.is_empty() {
        wrong.extend(bad("weekdays", "bad.weekdays"));
    }
    let mut time = |k: &str, before: i64| match given(v, k) {
        None if v.get(k).is_none() => before,
        x => x.and_then(Value::as_str).and_then(words::time).filter(|t| *t < DAY).unwrap_or_else(|| {
            wrong.extend(bad(k, "bad.time"));
            before
        }),
    };
    let (starts, ends) = (time("starts", base.starts), time("ends", base.ends.rem_euclid(DAY)));
    if !wrong.is_empty() {
        return Err(wrong);
    }
    let ends = if ends <= starts { ends + DAY } else { ends };
    Ok(Staff { id: base.id, name, joined: joined.unwrap_or_default(), last, weekdays, starts, ends, sample: base.sample })
}

/// Adds the person, or changes the one with this id.
pub fn put(c: &Connection, s: &Staff) -> Out<i64> {
    let (joined, last) = (day::write(s.joined), s.last.map(day::write));
    if s.id > 0 {
        c.execute(
            "UPDATE staff SET name = ?2, key = ?3, joined = ?4, last_day = ?5, weekdays = ?6, starts = ?7, ends = ?8 WHERE id = ?1",
            (s.id, &s.name, words::key(&s.name), joined, last, &s.weekdays, s.starts, s.ends),
        )?;
        return Ok(s.id);
    }
    c.execute(
        "INSERT INTO staff (name, key, joined, last_day, weekdays, starts, ends, sample) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        (&s.name, words::key(&s.name), joined, last, &s.weekdays, s.starts, s.ends, s.sample),
    )?;
    Ok(c.last_insert_rowid())
}

/// `note` is written on the days a new person has already used.
pub fn save(c: &Connection, v: &Value, now: NaiveDateTime, note: &str) -> Rpc {
    let b = Book::load(c)?;
    let old = match v["id"].as_i64() {
        Some(id) => Some(b.person(id).ok_or(user("error.gone"))?),
        None => None,
    };
    let used = match given(v, "used").filter(|_| old.is_none()) {
        None => Ok(0),
        Some(x) => form::hundredths(x).filter(|n| (0..=36500).contains(n)).ok_or_else(|| bad("used", "bad.days")),
    };
    let (person, used) = match (read(&b, old, v), used) {
        (Ok(s), Ok(used)) => (s, used),
        (s, used) => {
            let mut wrong = s.err().unwrap_or_default();
            wrong.extend(used.err().unwrap_or_default());
            return Ok(json!({ "bad": wrong }));
        }
    };
    if v["dry"] == true {
        let mut after = b.clone();
        after.staff.iter_mut().filter(|s| s.id == person.id).for_each(|s| *s = person.clone());
        return Ok(json!({ "changes": accrual::changes(&b, &after, now.date()) }));
    }
    let id = put(c, &person)?;
    if used > 0 {
        c.execute("INSERT INTO adjustments (staff, sign, days, day, note) VALUES (?1, 'used', ?2, ?3, ?4)", (id, used, day::write(now.date()), note))?;
    }
    Ok(json!({ "id": id }))
}

pub fn peek(c: &Connection, v: &Value, now: NaiveDateTime) -> Rpc {
    let b = Book::load(c)?;
    let last = given(v, "last_day").map(|_| form::date(&v["last_day"]));
    let granted = form::date(&v["joined"]).filter(|_| last != Some(None)).map(|joined| accrual::granted(joined, last.flatten(), &b.rules, now.date()));
    Ok(json!({ "granted": granted.map(number) }))
}

/// Records, leaves and adjustments kept for a person.
pub fn holds(c: &Connection, id: i64) -> Out<(i64, i64, i64)> {
    let n = |table: &str| crate::db::count(c, &format!("SELECT count(*) FROM {table} WHERE staff = ?1"), [id]);
    Ok((n("records")?, n("leaves")?, n("adjustments")?))
}

pub fn delete(c: &Connection, id: i64) -> Rpc {
    if c.execute("DELETE FROM staff WHERE id = ?1", [id])? == 0 {
        return Err(user("error.gone"));
    }
    Ok(json!({ "ok": true }))
}

pub fn json(c: &Connection, b: &Book, s: &Staff, now: NaiveDateTime) -> Rpc {
    let (records, leaves, adjustments) = holds(c, s.id)?;
    Ok(json!({
        "id": s.id, "name": s.name, "joined": day::write(s.joined), "last_day": s.last.map(day::write), "weekdays": s.weekday_list(), "starts": day::write_time(s.starts), "ends": day::write_time(s.ends),
        "sample": s.sample, "gone": b.gone(s, now), "granted": number(accrual::Balance::of(b, s, now.date()).granted), "n": { "records": records, "leaves": leaves, "adjustments": adjustments },
    }))
}
