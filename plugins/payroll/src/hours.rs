//! What the Attendance and leave plugin counted for a month, as rows to check. Only what means the same there and here becomes a
//! row: work past the planned hours of a workday is overtime, work on a day off is holiday work. The rest is only told.
use crate::app::App;
use crate::book::Book;
use crate::draft::{self, Draft, Row, quote};
use crate::link::{self, Link};
use crate::rpc::{Out, Rpc, s, user};
use crate::say::Say;
use crate::{day, db, hr, ledger};
use rusqlite::Connection;
use serde_json::{Value, json};

pub const PLUGIN: &str = "attendance_leave";
const TOOL: &str = "attendance_leave_month_work";
const KEY: &str = "attendance";
/// Holiday work past this many minutes of one day has its own item.
const LONG: i64 = 480;
/// What a person is told about and no item holds.
const TOLD: [&str; 6] = ["leave", "other_leave", "absent", "leave_worked", "nights", "missing"];

fn list(answer: &Value) -> &[Value] {
    answer["people"].as_array().map_or(&[], Vec::as_slice)
}

/// Null when there is nothing to read for a ledger that can be filled in. With `old` the other plugin has to be updated first.
pub fn read(app: &App, v: &Value) -> Rpc {
    let month = s(v, "month");
    if ledger::find(&app.db()?, &month)?.is_none_or(|l| l.closed()) {
        return Ok(Value::Null);
    }
    let Some(seen) = hr::ask(app, PLUGIN, TOOL, json!({ "month": month }), KEY)? else { return Ok(Value::Null) };
    let n = if seen.answer["until"].is_null() { 0 } else { list(&seen.answer).len() };
    Ok(if n == 0 && !seen.old { Value::Null } else { json!({ "people": n, "read_on": seen.read_on, "old": seen.old }) })
}

/// Who it is here, once the person said so: by the id there, or because both are matched to the same person in HR records.
fn who(p: &Value, own: &[Link], by_hr: &[Link]) -> Option<i64> {
    let found = |links: &[Link], id: &Value, name: &Value| links.iter().find(|l| *id == l.theirs && *name == l.name).map(|l| l.staff);
    found(own, &p["id"], &p["name"]).or_else(|| found(by_hr, &p["from"]["id"], &p["from"]["name"]).filter(|_| p["from"]["plugin"] == hr::PLUGIN))
}

fn rows(c: &Connection, seen: &Value, say: &Say) -> Out<Vec<Row>> {
    let book = Book::load(c)?;
    let (own, by_hr) = (link::all(c, PLUGIN)?, link::all(c, hr::PLUGIN)?);
    let source = say.t("hours.source", &[]);
    let mut out = vec![];
    for p in list(seen) {
        let days = |k: &str, of: &dyn Fn(i64) -> i64| -> Vec<(String, i64)> {
            let one = |d: &Value| Some((d["day"].as_str()?.get(5..)?.to_string(), of(d["minutes"].as_i64()?)));
            p[k].as_array().into_iter().flatten().filter_map(one).filter(|(_, n)| *n > 0).collect()
        };
        let staff = who(p, &own, &by_hr);
        for (code, days) in [("overtime", days("overtime", &|n| n)), ("holiday", days("day_off_work", &|n| n.min(LONG))), ("holiday_over", days("day_off_work", &|n| n - LONG))] {
            let minutes: i64 = days.iter().map(|(_, n)| n).sum();
            if minutes == 0 {
                continue;
            }
            let told: Vec<String> = days.iter().map(|(d, n)| format!("{d} {}:{:02}", n / 60, n % 60)).collect();
            out.push(Row {
                said: s(p, "name"),
                theirs: s(p, "id"),
                staff,
                item: book.code(code).filter(|i| i.active).map(|i| i.id),
                value: Some((minutes * 100 + 59) / 60),
                quotes: vec![quote(&format!("{source}: {}", told.join(", ")))],
                ..Row::default()
            });
        }
    }
    Ok(out)
}

/// What was read last for the month, as rows and as what is only told.
pub fn kept(c: &Connection, month: &str, say: &Say) -> Out<(Vec<Row>, Value)> {
    let kept = db::setting(c, KEY)?;
    let seen = &kept["answer"];
    if kept["args"]["month"] != month || list(seen).is_empty() {
        return Err(user("error.no_attendance"));
    }
    let told = |p: &&Value| TOLD.iter().any(|k| p[*k].as_f64().is_some_and(|n| n > 0.0));
    let person = |p: &Value| {
        let mut v = json!({ "name": p["name"], "worked": p["worked"] });
        TOLD.iter().for_each(|k| v[*k] = p[*k].clone());
        v
    };
    let end = day::last(month).map(day::write).unwrap_or_default();
    let until = seen["until"].as_str().filter(|d| *d < end.as_str());
    let read_on = kept["late"].as_bool().and(kept["read_on"].as_str());
    Ok((rows(c, seen, say)?, json!({ "until": until, "read_on": read_on, "people": list(seen).iter().filter(told).map(person).collect::<Vec<_>>() })))
}

/// Puts the rows up to be checked. Nothing is in the ledger until they are applied.
pub fn take(c: &Connection, v: &Value, say: &Say) -> Rpc {
    let month = s(v, "month");
    ledger::open(c, &month)?;
    let (rows, notes) = kept(c, &month, say)?;
    let n = rows.len();
    draft::keep(c, &month, &Draft { notes, ..Draft::new("attendance", "", rows) })?;
    Ok(json!({ "n": n }))
}

/// Remembers who a person of the attendance is here.
pub fn matched(c: &Connection, theirs: &str, name: &str, staff: i64) -> Rpc {
    Book::load(c)?.person(staff).ok_or_else(|| user("error.no_staff"))?;
    link::put(c, PLUGIN, theirs, name, staff)?;
    Ok(json!({ "ok": true }))
}
