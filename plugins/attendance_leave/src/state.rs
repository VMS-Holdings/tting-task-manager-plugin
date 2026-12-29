//! Everything the screen shows, for one month and one day the annual leave is looked at on.
use crate::accrual::Balance;
use crate::app::App;
use crate::book::{Book, Leave, Stage};
use crate::issue;
use crate::judge::{self, Month};
use crate::record::Records;
use crate::rpc::{Out, Rpc};
use crate::{day, db, draft, form, reader, review, sample, staff};
use chrono::{NaiveDate, NaiveDateTime};
use rusqlite::Connection;
use serde_json::{Value, json};

/// The month asked for, else this one, or the last one while only that has records.
pub fn month(c: &Connection, asked: Option<&str>, now: NaiveDateTime) -> Out<NaiveDate> {
    if let Some(m) = asked.and_then(day::read_month) {
        return Ok(m);
    }
    let this = day::month_start(now.date());
    let last = day::add_months(this, -1);
    let has = |m: NaiveDate| db::count(c, "SELECT count(*) FROM records WHERE day BETWEEN ?1 AND ?2", (day::write(m), day::write(day::month_end(m)))).map(|n| n > 0);
    Ok(if !has(this)? && has(last)? { last } else { this })
}

/// What waits first, then the latest.
pub fn leaves(b: &Book) -> Vec<&Leave> {
    let mut out: Vec<&Leave> = b.leaves.iter().collect();
    out.sort_by_key(|l| (l.stage != Stage::Pending, std::cmp::Reverse((l.first, l.id))));
    out
}

pub fn holidays(b: &Book) -> Vec<Value> {
    b.holidays.iter().map(|(d, (name, sample))| json!({ "day": day::write(*d), "name": name, "sample": sample })).collect()
}

pub fn balances(b: &Book, as_of: NaiveDate) -> Vec<Value> {
    b.staff.iter().map(|s| Balance::of(b, s, as_of).json(b.rules.basis)).collect()
}

pub fn read(app: &App, v: &Value, now: NaiveDateTime) -> Rpc {
    let mut c = app.db()?;
    // One view of the data: a change in between would mix two.
    c.set_transaction_behavior(rusqlite::TransactionBehavior::Deferred);
    let c = c.transaction()?;
    let today = now.date();
    let month = month(&c, v["month"].as_str(), now)?;
    let as_of = form::date(&v["as_of"]).unwrap_or(today);
    let b = Book::load(&c)?;
    let r: Records = judge::records(&c, &b, month)?;
    let m = Month::of(&b, &r, month, now);
    let last = day::month_end(month);
    let days: Vec<Value> = day::each(month, last).map(|d| json!({ "day": day::write(d), "weekday": day::weekday(d), "holiday": b.holidays.get(&d).map(|h| &h.0), "today": d == today })).collect();
    let input = db::setting(&c, reader::INPUT)?;
    let text = input["text"].as_str().unwrap_or_default();
    Ok(json!({
        "rev": db::rev(&c)?, "today": day::write(today), "month": day::write_month(month), "months": { "first": r.months().first().map(|m| day::write_month(*m)) },
        "sample": sample::there(&c)?, "settings": b.rules.json(), "staff": b.staff.iter().map(|s| staff::json(&c, &b, s, now)).collect::<Out<Vec<Value>>>()?, "holidays": holidays(&b),
        "days": days, "until": r.judged(month, today).map(|x| day::write(x.1)), "records": r.each().filter(|x| month <= x.day && x.day <= last).count(),
        "rows": m.json(&b), "issues": issue::list(&b, &r, &m, now),
        "as_of": day::write(as_of), "balances": balances(&b, as_of), "leaves": leaves(&b).into_iter().map(|l| b.leave_json(l)).collect::<Vec<_>>(),
        "input": { "text": text, "base": input["base"], "sample": reader::is_sample(&c, text)? }, "reading": reader::json(app, &c)?, "draft": draft::json(&c, &b, now)?, "undo": draft::can_undo(&c)?,
        "review": review::kept(&c, &b, &r, month)?, "reviewing": review::json(app, month),
    }))
}
