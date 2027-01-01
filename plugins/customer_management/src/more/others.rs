//! Names other plugins already keep, offered while a person types one. They are only read: a name is saved when the person takes it.
use super::plain;
use crate::cx;
use chrono::NaiveDate;
use plugin_kit::rpc::Rpc;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{App, db};
use std::collections::HashSet;
use std::thread;

/// Where the last answers are kept, by plugin: `{ read_on, rows }`.
const KEPT: &str = "others";
const MOST: usize = 500;
const NAME: usize = 200;

struct Source {
    id: &'static str,
    method: &'static str,
    args: fn(NaiveDate) -> Value,
    /// The rows of an answer as `{ id, name, dept?, left? }`. None when it does not look like an answer.
    read: fn(&Value) -> Option<Vec<Value>>,
}

const SOURCES: [Source; 3] = [
    Source { id: "hr_records", method: "hr_records_own_staff", args: |_| json!({}), read: |v| rows(&v["result"]["people"], staff) },
    Source { id: "sales_ledger", method: "sales_ledger_owed_on_day", args: |today| json!({ "day": cx::iso(today) }), read: |v| rows(&v["result"]["rows"], named) },
    Source { id: "quotes_invoices", method: "quotes_invoices_money_due", args: |_| json!({}), read: |v| rows(&v["result"]["rows"], named) },
];

fn rows(list: &Value, read: impl Fn(&Value) -> Option<Value>) -> Option<Vec<Value>> {
    Some(list.as_array()?.iter().filter_map(read).take(MOST).collect())
}

fn named(v: &Value) -> Option<Value> {
    let id = v["id"].as_str().map(String::from).or_else(|| v["id"].as_i64().map(|n| n.to_string())).filter(|id| !id.is_empty())?;
    let name = plain::clip(v["name"].as_str()?, NAME);
    (!name.is_empty()).then(|| json!({ "id": id, "name": name }))
}

fn staff(v: &Value) -> Option<Value> {
    let mut row = named(v)?;
    row["dept"] = v["dept"].as_str().map_or(Value::Null, |d| json!(plain::clip(d, NAME)));
    row["left"] = v["left"].clone();
    Some(row)
}

/// The last day of a kept row can have passed since it was read.
fn has_left(row: &Value, today: NaiveDate) -> bool {
    row["left"].as_str().and_then(cx::day).is_some_and(|left| left < today)
}

/// What a refusal says when a plugin is not installed, turned off or too old, or when there is no app to ask.
const NOT_THERE: [&str; 6] = ["is not running", "not in the app", "requires.plugins", "is not in range", "does not provide", "method not found"];

enum Heard {
    Rows(Vec<Value>),
    Nobody,
    Late,
}

fn ask(app: &App, source: &Source, today: NaiveDate) -> Heard {
    match app.host.plugin(source.id, source.method, (source.args)(today)) {
        Ok(v) => (source.read)(&v).map_or_else(
            || {
                eprintln!("{}: an answer of another shape", source.id);
                Heard::Late
            },
            Heard::Rows,
        ),
        Err(e) if NOT_THERE.iter().any(|w| e.contains(w)) => Heard::Nobody,
        Err(e) => {
            eprintln!("{} not read: {e}", source.id);
            Heard::Late
        }
    }
}

/// `suggest.names`. All are asked at once, so that together they take no longer than one.
pub fn names(app: &App) -> Rpc {
    let today = cx::day_of(cx::now());
    let heard: Vec<Heard> = thread::scope(|scope| {
        let runs: Vec<_> = SOURCES.iter().map(|s| scope.spawn(move || ask(app, s, today))).collect();
        runs.into_iter().map(|r| r.join().unwrap_or(Heard::Late)).collect()
    });
    let c = app.db()?;
    let kept = db::setting(&c, KEPT)?;
    let mut next = Map::new();
    let mut read_on: Option<String> = None;
    for (source, heard) in SOURCES.iter().zip(heard) {
        let entry = match heard {
            Heard::Rows(rows) => json!({ "read_on": cx::iso(today), "rows": rows }),
            Heard::Nobody => continue,
            Heard::Late if kept[source.id]["rows"].is_array() => {
                let day = kept[source.id]["read_on"].as_str().unwrap_or_default().to_string();
                read_on = Some(read_on.map_or(day.clone(), |d| d.min(day)));
                kept[source.id].clone()
            }
            Heard::Late => continue,
        };
        next.insert(source.id.into(), entry);
    }
    let next = Value::Object(next);
    if next != kept {
        db::put_setting(&c, KEPT, &next)?;
    }
    let owners: HashSet<String> = db::all(&c, "SELECT name FROM owners", [], |r| r.get(0))?.into_iter().collect();
    let taken: HashSet<(String, String)> = db::all(&c, "SELECT s.plugin, s.row_id FROM sources s JOIN records r ON r.id = s.record WHERE r.deleted_at IS NULL", [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
    let mut seen: HashSet<String> = db::all(&c, "SELECT name FROM records WHERE kind = 'company' AND deleted_at IS NULL", [], |r| r.get::<_, Option<String>>(0))?.into_iter().flatten().map(|n| plain::key(&n)).collect();
    let of = |id: &str| next[id]["rows"].as_array().cloned().unwrap_or_default();
    let from = |mut row: Value, plugin: &str| {
        row["plugin"] = json!(plugin);
        row
    };
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let mut staff: Vec<Value> = of("hr_records").into_iter().filter(|r| !owners.contains(&text(&r["name"])) && !has_left(r, today)).map(|r| from(r, "hr_records")).collect();
    staff.iter_mut().filter_map(Value::as_object_mut).for_each(|r| drop(r.remove("left")));
    let mut companies = vec![];
    for plugin in ["sales_ledger", "quotes_invoices"] {
        for row in of(plugin) {
            if !taken.contains(&(plugin.into(), text(&row["id"]))) && seen.insert(plain::key(&text(&row["name"]))) {
                companies.push(from(row, plugin));
            }
        }
    }
    Ok(json!({ "staff": staff, "companies": companies, "read_on": read_on }))
}
