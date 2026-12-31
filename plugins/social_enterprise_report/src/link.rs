//! What other plugins know: people of the personnel records, and the sales of the year. Nothing shows when they do not answer.
use crate::catalog;
use crate::day;
use crate::store::{self, From};
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, db, now_ms};
use std::thread;

const PEOPLE: &str = "hr_records";
const SALES: &str = "sales_ledger";
/// The last answer of the personnel records, in the table `settings`.
const KEPT: &str = "hr_records";
/// The words of a refusal when a plugin is not installed, turned off or of another line of versions.
const NOT_THERE: [&str; 3] = ["is not running", "requires.plugins", "is not in range"];
/// The words of a refusal when an update of the other plugin helps: the app's own, and those of a plugin without the tool.
const TOO_OLD: [&str; 2] = ["does not provide", "method not found"];
const NAME: usize = 60;

fn too_old(e: &str) -> bool {
    TOO_OLD.iter().any(|w| e.contains(w))
}
fn nothing(update: bool) -> Value {
    if update { json!({ "none": true, "update": true }) } else { json!({ "none": true }) }
}

/// `update`: the other plugin has to be updated first. `{ none: true }`, or the people with what would be saved of each. `on`: worked there on the last day of the year.
pub fn staff(app: &App, id: i64) -> Rpc {
    let year = store::report(&app.db()?, id)?.year;
    let answer = app.host.plugin(PEOPLE, "hr_records_own_staff", json!({})).and_then(|v| read(&v["result"]).ok_or_else(|| "not a list of people".to_string()));
    let (kept, old, update) = match answer {
        Ok(people) => {
            let kept = json!({ "at": now_ms(), "people": people });
            db::put_setting(&app.db()?, KEPT, &kept)?;
            (kept, false, false)
        }
        Err(e) if NOT_THERE.iter().any(|w| e.contains(w)) => {
            db::put_setting(&app.db()?, KEPT, &Value::Null)?;
            (Value::Null, false, false)
        }
        Err(e) => {
            eprintln!("{PEOPLE} not read: {e}");
            (db::setting(&app.db()?, KEPT)?, true, too_old(&e))
        }
    };
    let Some(people) = kept["people"].as_array() else { return Ok(nothing(update)) };
    let book = store::book(&app.db()?, id)?;
    let rows: Vec<Value> = people
        .iter()
        .map(|p| {
            let data = line(p);
            let there = book.of("staff").any(|l| (l.outer.is_some() && l.outer.as_deref() == p["outer"].as_str()) || catalog::same_line("staff", &l.data, &data));
            let date = |k: &str| data[k].as_str().and_then(day::parse);
            let worked = date("joined").is_some_and(|d| d <= day::base(year)) && date("left").is_none_or(|d| d > day::base(year));
            json!({ "outer": p["outer"], "name": p["name"], "joined": p["joined"], "last_day": p["last_day"], "left": data["left"], "there": there, "on": worked && !there })
        })
        .collect();
    Ok(json!({ "people": rows, "at": kept["at"], "old": old, "update": update }))
}

/// The people of an answer, without what is not used here.
fn read(v: &Value) -> Option<Vec<Value>> {
    let date = |v: &Value| v.as_str().and_then(day::parse).map(day::write);
    let people = v["people"].as_array()?.iter().filter_map(|p| {
        let name: String = p["name"].as_str()?.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(NAME).collect();
        let outer = p["id"].as_str().filter(|s| !s.is_empty())?;
        (!name.is_empty()).then(|| json!({ "outer": outer, "name": name, "joined": date(&p["joined"]), "last_day": date(&p["left"]) }))
    });
    Some(people.collect())
}
/// What is saved of a person. Group, wage and hours stay empty.
fn line(p: &Value) -> Value {
    let left = p["last_day"].as_str().and_then(day::parse).map(|d| day::write(day::day_after(d)));
    json!({ "name": p["name"], "joined": p["joined"], "left": left })
}

pub fn add_staff(app: &App, id: i64, a: &Value) -> Rpc {
    app.write(|c| add_people(c, id, &a["people"]))
}
/// Adds people of the answer the person saw, so the other plugin is not asked again.
pub fn add_people(c: &Connection, id: i64, picked: &Value) -> Rpc {
    let r = store::report(c, id)?;
    let picked = picked.as_array().map(Vec::as_slice).unwrap_or_default();
    let kept = db::setting(c, KEPT)?;
    let new = kept["people"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| picked.contains(&p["outer"]))
        .map(|p| {
            let from = From { origin: "plugin", outer: p["outer"].as_str().map(String::from), ..From::default() };
            Ok((catalog::clean_line("staff", &line(p), r.year, r.today())?, from))
        })
        .collect::<Out<Vec<_>>>()?;
    if new.is_empty() {
        return Err(user("error.nothing_picked"));
    }
    store::put_lines(c, id, "staff", &new, false)
}

/// `{ sum }` in won, when all twelve months answered, or `{ none: true }`, with `update` as in `staff`.
pub fn sales(app: &App, id: i64) -> Rpc {
    let year = store::report(&app.db()?, id)?.year;
    // At the same time, so that all of them together take no longer than one may.
    let months: Vec<Result<Value, String>> = thread::scope(|scope| {
        let ask = |m: u32| move || app.host.plugin(SALES, "sales_ledger_month_sales", json!({ "month": format!("{year}-{m:02}") }));
        let runs: Vec<_> = (1..=12).map(|m| scope.spawn(ask(m))).collect();
        runs.into_iter().map(|r| r.join().unwrap_or_else(|_| Err("stopped".into()))).collect()
    });
    let update = months.iter().any(|m| m.as_ref().is_err_and(|e| too_old(e)));
    Ok(total(year, &months).map_or_else(|| nothing(update), |sum| json!({ "sum": sum })))
}
fn total(year: i32, months: &[Result<Value, String>]) -> Option<i64> {
    let (mut sum, mut count) = (0_i64, 0);
    for (i, v) in months.iter().enumerate() {
        let v = &v.as_ref().ok()?["result"];
        if v["currency"] != "KRW" || v["month"] != format!("{year}-{:02}", i + 1) {
            return None;
        }
        sum = sum.checked_add(v["supply"].as_i64()?)?;
        count += v["count"].as_i64()?;
    }
    (count > 0 && (0..=catalog::MONEY_TOP).contains(&sum)).then_some(sum)
}
