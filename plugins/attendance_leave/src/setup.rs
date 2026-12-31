//! What the counting goes by: days off, corrections of the annual leave, the rules, and what was marked as right.
use crate::accrual;
use crate::book::{Basis, Book, Rules};
use crate::day;
use crate::form::{self, Bad, bad, given};
use crate::issue;
use crate::record::NOTE;
use crate::rpc::{Out, Rpc, user};
use crate::{db, words};
use chrono::{Datelike, NaiveDate, NaiveDateTime};
use rusqlite::Connection;
use serde_json::{Value, json};

/// Characters of the name of a day off.
pub const HOLIDAY: usize = 40;

fn ok() -> Rpc {
    Ok(json!({ "ok": true }))
}

// ---------- corrections ----------

pub fn save_adjustment(c: &Connection, v: &Value) -> Rpc {
    let staff = v["staff"].as_i64().ok_or(user("error.gone"))?;
    if Book::load(c)?.person(staff).is_none() {
        return Err(user("error.gone"));
    }
    let add = v["sign"] == "add";
    let mut wrong = Bad::new();
    let days = form::hundredths(&v["days"]).filter(|n| (1..=36500).contains(n));
    if days.is_none() {
        wrong.extend(bad("days", "bad.days"));
    }
    let on = form::date(&v["day"]);
    if on.is_none() {
        wrong.extend(bad("day", "bad.day"));
    }
    let until = if add && given(v, "until").is_some() { form::date(&v["until"]) } else { on.map(accrual::a_year) }.filter(|_| add);
    if add && until.is_none() && on.is_some() {
        wrong.extend(bad("until", "bad.day"));
    } else if until.zip(on).is_some_and(|(until, on)| until < on) {
        wrong.extend(bad("until", "bad.range"));
    }
    let note = form::line(v["note"].as_str().unwrap_or_default());
    if note.chars().count() > NOTE {
        wrong.extend(bad("note", "bad.note_long"));
    }
    if !wrong.is_empty() {
        return Ok(json!({ "bad": wrong }));
    }
    c.execute(
        "INSERT INTO adjustments (staff, sign, days, day, until, note) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        (staff, if add { "add" } else { "used" }, days, on.map(day::write), until.map(day::write), note),
    )?;
    Ok(json!({ "id": c.last_insert_rowid() }))
}

pub fn delete_adjustment(c: &Connection, id: i64) -> Rpc {
    let b = Book::load(c)?;
    let a = b.adjustments.iter().find(|a| a.id == id).ok_or(user("error.gone"))?;
    c.execute("DELETE FROM adjustments WHERE id = ?1", [id])?;
    let mut removed = a.json();
    removed["staff"] = json!(a.staff);
    Ok(json!({ "removed": removed }))
}

pub fn restore_adjustment(c: &Connection, v: &Value) -> Rpc {
    let days = form::hundredths(&v["days"]).filter(|n| (1..=36500).contains(n)).ok_or(user("error.failed"))?;
    let (staff, on) = v["staff"].as_i64().zip(form::date(&v["day"])).ok_or(user("error.failed"))?;
    if Book::load(c)?.person(staff).is_none() {
        return Err(user("error.gone"));
    }
    let add = v["sign"] == "add";
    let until = form::date(&v["until"]).filter(|_| add).map(day::write);
    // Its old id, unless another has it by now.
    let id = v["id"].as_i64().filter(|id| db::count(c, "SELECT count(*) FROM adjustments WHERE id = ?1", [id]).is_ok_and(|n| n == 0));
    c.execute(
        "INSERT INTO adjustments (id, staff, sign, days, day, until, note, sample) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        (id, staff, if add { "add" } else { "used" }, days, day::write(on), until, form::clip(v["note"].as_str().unwrap_or_default(), NOTE), v["sample"] == true),
    )?;
    ok()
}

// ---------- days off ----------

/// A line of a pasted list: a day, then its name.
fn read_holiday(line: &str, today: NaiveDate, lang: &str) -> Option<(NaiveDate, String)> {
    // A day without a year is in this one.
    let year_end = NaiveDate::from_ymd_opt(today.year(), 12, 31).unwrap_or(today);
    let (d, rest) = words::date_and_rest(line, year_end, lang)?;
    let rest = rest.trim();
    // `(Fri)` after the day is not the name.
    let rest = rest.strip_prefix('(').and_then(|r| r.split_once(')')).map_or(rest, |(_, r)| r);
    Some((d, form::clip(&form::line(rest.trim_matches([',', '\t', ' '])), HOLIDAY)))
}

/// A day off that is there keeps its name when none is given, except with `rename`. With `back` it stays as it is.
pub fn save_holidays(c: &Connection, v: &Value, now: NaiveDateTime, lang: &str) -> Rpc {
    let (mut rows, mut unread) = (vec![], vec![]);
    if let Some(text) = v["text"].as_str() {
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            match read_holiday(line, now.date(), lang) {
                Some(x) => rows.push(x),
                None => unread.push(line.trim().to_string()),
            }
        }
        if rows.is_empty() {
            return Ok(json!({ "bad": bad("text", "bad.holiday_text") }));
        }
    } else {
        for r in v["rows"].as_array().into_iter().flatten() {
            let Some(d) = form::date(&r["day"]) else { return Ok(json!({ "bad": bad("day", "bad.day") })) };
            rows.push((d, form::clip(&form::line(r["name"].as_str().unwrap_or_default()), HOLIDAY)));
        }
        if rows.is_empty() {
            return Ok(json!({ "bad": bad("day", "bad.day") }));
        }
    }
    if v["dry"] == true {
        let b = Book::load(c)?;
        let mut after = b.clone();
        after.holidays.extend(rows.iter().map(|(d, name)| (*d, (name.clone(), false))));
        return Ok(json!({ "changes": accrual::changes(&b, &after, now.date()), "n": rows.len(), "unread": unread }));
    }
    for (d, name) in &rows {
        c.execute(
            "INSERT INTO holidays (day, name) VALUES (?1, ?2) ON CONFLICT (day) DO UPDATE SET name = iif(?3 OR excluded.name <> '', excluded.name, name), sample = 0 WHERE NOT ?4",
            (day::write(*d), name, v["rename"] == true, v["back"] == true),
        )?;
    }
    Ok(json!({ "n": rows.len(), "unread": unread }))
}

pub fn delete_holiday(c: &Connection, v: &Value, now: NaiveDateTime) -> Rpc {
    let b = Book::load(c)?;
    let on = form::date(&v["day"]).filter(|d| b.holidays.contains_key(d)).ok_or(user("error.gone"))?;
    if v["dry"] == true {
        let mut after = b.clone();
        after.holidays.remove(&on);
        return Ok(json!({ "changes": accrual::changes(&b, &after, now.date()) }));
    }
    c.execute("DELETE FROM holidays WHERE day = ?1", [day::write(on)])?;
    ok()
}

// ---------- marks and rules ----------

pub fn seen(c: &Connection, id: &str, on: bool) -> Rpc {
    let staff = issue::seen_staff(id).ok_or(user("error.failed"))?;
    if staff.is_some_and(|s| db::count(c, "SELECT count(*) FROM staff WHERE id = ?1", [s]).is_ok_and(|n| n == 0)) {
        return Err(user("error.gone"));
    }
    if on {
        c.execute("INSERT OR IGNORE INTO seen (issue, staff) VALUES (?1, ?2)", (id, staff))?;
    } else {
        c.execute("DELETE FROM seen WHERE issue = ?1", [id])?;
    }
    ok()
}

/// The rules with the given ones in place. What is left out stays.
pub fn read_rules(old: &Rules, v: &Value) -> Result<Rules, Bad> {
    let mut wrong = Bad::new();
    let mut whole = |k: &str, before: i64, most: i64| match given(v, k) {
        None if v.get(k).is_none() => before,
        x => x.and_then(|x| x.as_i64().or_else(|| x.as_f64().filter(|f| f.fract() == 0.0).map(|f| f as i64)).or_else(|| x.as_str()?.trim().parse().ok())).filter(|n| (0..=most).contains(n)).unwrap_or_else(|| {
            wrong.extend(bad(k, &format!("bad.{k}")));
            before
        }),
    };
    let (grace, week_limit) = (whole("grace", old.grace, 120), whole("week_limit", old.week_limit, 168));
    let basis = v["basis"].as_str().and_then(Basis::read).unwrap_or(old.basis);
    let half = v["round"].as_str().map_or(old.half, |r| r == "half");
    if wrong.is_empty() { Ok(Rules { basis, half, grace, auto_rest: v["auto_rest"].as_bool().unwrap_or(old.auto_rest), week_limit }) } else { Err(wrong) }
}

pub fn put_rules(c: &Connection, rules: &Rules) -> Out<()> {
    Ok(db::put_setting(c, "rules", &rules.json())?)
}

pub fn save_rules(c: &Connection, v: &Value, now: NaiveDateTime) -> Rpc {
    let b = Book::load(c)?;
    let rules = match read_rules(&b.rules, v) {
        Ok(r) => r,
        Err(bad) => return Ok(json!({ "bad": bad })),
    };
    if v["dry"] == true {
        let after = Book { rules, ..b.clone() };
        return Ok(json!({ "changes": accrual::changes(&b, &after, now.date()) }));
    }
    put_rules(c, &rules)?;
    ok()
}
