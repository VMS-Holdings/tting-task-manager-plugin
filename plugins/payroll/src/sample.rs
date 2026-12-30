//! A made-up company of six to look around with: last month closed, this month to fill in.
use crate::book::{self, Book, Settings};
use crate::rpc::{Out, Rpc, user};
use crate::say::Say;
use crate::{calc, day, db, ledger};
use chrono::{Datelike, NaiveDate};
use rusqlite::Connection;
use serde_json::{Value, json};

struct Who {
    /// Months before, and the day.
    came: (i64, u32),
    amounts: &'static [(&'static str, i64)],
    pension: i64,
    family: i64,
    kids: i64,
    infants: i64,
}

const PEOPLE: [Who; 6] = [
    Who { came: (60, 1), amounts: &[("base", 4_200_000), ("position", 300_000), ("meal", 200_000), ("club", 10_000)], pension: 4_500_000, family: 3, kids: 1, infants: 0 },
    Who { came: (40, 1), amounts: &[("base", 3_600_000), ("meal", 200_000), ("club", 10_000)], pension: 3_600_000, family: 1, kids: 0, infants: 0 },
    Who { came: (28, 1), amounts: &[("base", 3_300_000), ("meal", 200_000), ("club", 10_000)], pension: 3_300_000, family: 1, kids: 0, infants: 0 },
    Who { came: (22, 1), amounts: &[("base", 3_000_000), ("meal", 200_000), ("child", 200_000), ("club", 10_000)], pension: 3_000_000, family: 3, kids: 0, infants: 1 },
    Who { came: (15, 1), amounts: &[("base", 2_900_000), ("meal", 200_000), ("car", 200_000), ("club", 10_000)], pension: 2_900_000, family: 2, kids: 0, infants: 0 },
    Who { came: (0, 15), amounts: &[("base", 2_600_000), ("meal", 200_000)], pension: 2_600_000, family: 1, kids: 0, infants: 0 },
];

pub fn here(c: &Connection) -> Out<bool> {
    Ok(db::count(c, "SELECT (SELECT count(*) FROM staff WHERE sample) + (SELECT count(*) FROM ledgers WHERE sample)", [])? > 0)
}

/// The chat to read, with the month in it.
pub fn text(say: &Say, month: &str) -> String {
    let name = say.month(month);
    let short = say.t("sample.month", &[("m", month[5..].trim_start_matches('0').into()), ("name", say.t("common.months", &[]).split('|').nth(month[5..].parse::<usize>().unwrap_or(1) - 1).unwrap_or(&name).into())]);
    say.t("sample.text", &[("month", short)])
}

/// This month from the 20th on, else the last one, and the day it is paid.
fn when(today: NaiveDate) -> (String, String) {
    let this = day::month_of(today);
    let month = if today.day() >= 20 { this } else { day::shift(&this, -1) }.max("2026-02".into());
    let end = day::last(&month).unwrap_or(today);
    (month, day::write(if end >= today { end } else { day::plus(today, 3) }))
}

pub fn load(c: &Connection, say: &Say, today: NaiveDate) -> Rpc {
    let book = Book::load(c)?;
    if !book.staff.is_empty() || ledger::pick(c, "")?.is_some() {
        return Err(user("error.sample_not_empty"));
    }
    let (month, pay_day) = when(today);
    let last = day::shift(&month, -1);
    let id = |code: &str| book.code(code).map_or(0, |i| i.id);
    let words = |key: &str| say.t(key, &[]).split('|').map(|s| s.trim().to_string()).collect::<Vec<_>>();
    let (names, depts, titles) = (words("sample.names"), words("sample.depts"), words("sample.titles"));
    let mut ids = vec![];
    for (n, w) in PEOPLE.iter().enumerate() {
        let since = day::shift(&month, -w.came.0);
        let amounts: serde_json::Map<String, Value> = w.amounts.iter().filter(|(code, _)| id(code) > 0).map(|(code, won)| (id(code).to_string(), json!(won))).collect();
        let word = |of: &[String]| of.get(n).cloned().unwrap_or_default();
        let made = book::save_staff(
            c,
            &json!({ "name": word(&names), "number": format!("E{:03}", n + 1), "dept": word(&depts), "title": word(&titles), "joined": format!("{since}-{:02}", w.came.1),
                "terms": { "since": since, "amounts": amounts, "pension_base": w.pension, "family": w.family, "kids": w.kids, "infants": w.infants } }),
            true,
        )?;
        ids.push(made["id"].as_i64().unwrap_or(0));
    }
    let settings = Settings::load(c)?;
    let company = say.t("sample.company", &[]);
    db::put_setting(c, "before_sample", &json!({ "company": settings.company, "sample": company }))?;
    book::save_settings(c, &json!({ "company": company }))?;
    ledger::create(c, &json!({ "month": last, "pay_day": day::last(&last).map(day::write) }), true)?;
    for (n, hours) in [(2, 4), (4, 6)].into_iter().filter(|_| id("overtime") > 0) {
        ledger::set_record(c, &json!({ "month": last, "staff": ids[n], "item": id("overtime"), "value": hours }))?;
    }
    // With items or rates of the person's own it may not be payable. Then it stays open.
    let _ = ledger::close(c, &json!({ "month": last, "anyway": true }));
    ledger::create(c, &json!({ "month": month, "pay_day": pay_day }), true)?;
    Ok(json!({ "month": month }))
}

/// How many people of the person's own have records in a made-up ledger, and how many made-up ones there are.
pub fn clear_check(c: &Connection) -> Rpc {
    let book = Book::load(c)?;
    let ledgers = db::all(c, "SELECT month FROM ledgers WHERE sample", [], |r| r.get::<_, String>(0))?;
    let mut own: Vec<i64> = vec![];
    for m in &ledgers {
        let l = ledger::get(c, m)?;
        own.extend(calc::members(&book, m, &l.left_out).filter(|p| !p.sample).map(|p| p.id));
    }
    own.sort_unstable();
    own.dedup();
    Ok(json!({ "own": own.len(), "staff": book.staff.iter().filter(|p| p.sample).count(), "ledgers": ledgers.len() }))
}

pub fn clear(c: &Connection) -> Rpc {
    let check = clear_check(c)?;
    c.execute("DELETE FROM ledgers WHERE sample", [])?;
    c.execute("DELETE FROM staff WHERE sample", [])?;
    let before = db::setting(c, "before_sample")?;
    // A name the person has given since then stays.
    if before.is_object() && Settings::load(c)?.company == before["sample"].as_str().unwrap_or_default() {
        book::save_settings(c, &json!({ "company": before["company"] }))?;
    }
    db::put_setting(c, "before_sample", &Value::Null)?;
    db::bump(c)?;
    Ok(check)
}
