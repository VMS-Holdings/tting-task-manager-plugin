//! The employees of the HR records plugin next to the staff here. Nothing is taken over until the person picks it.
use crate::accrual;
use crate::app::App;
use crate::book::{Book, Staff};
use crate::link::{self, Link};
use crate::rpc::{Out, Rpc, user};
use crate::{day, db, form, staff, words};
use chrono::{NaiveDate, NaiveDateTime};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::time::Duration;

pub const PLUGIN: &str = "hr_records";
const METHOD: &str = "hr_records_own_staff";
/// What the app says when the plugin is not there or was not allowed.
const NOT_THERE: [&str; 2] = ["is not running", "requires.plugins"];
/// What it says when one of the two is of a version that does not know the other.
const OLD: [&str; 3] = ["is not in range", "does not provide", "method not found"];
const KEY: &str = "hr";

struct Person {
    id: String,
    name: String,
    dept: String,
    joined: NaiveDate,
    left: Option<NaiveDate>,
}

fn people(answer: &Value) -> Vec<Person> {
    let word = |p: &Value, k: &str| form::line(p[k].as_str().unwrap_or_default());
    let one = |p: &Value| Some(Person { id: word(p, "id"), name: word(p, "name"), dept: word(p, "dept"), joined: form::date(&p["joined"])?, left: form::date(&p["left"]) });
    answer["people"].as_array().into_iter().flatten().filter_map(one).filter(|p| !p.id.is_empty() && !p.name.is_empty()).collect()
}

fn changes(p: &Person, s: &Staff) -> Vec<Value> {
    let of = |k: &str, from: Option<NaiveDate>, to: Option<NaiveDate>| (from != to).then(|| json!({ "k": k, "from": from.map(day::write), "to": to.map(day::write) }));
    [of("joined", Some(s.joined), Some(p.joined)), of("last_day", s.last, p.left)].into_iter().flatten().collect()
}

/// The people who differ from the staff, and how many do not. `new` and `change` say it all; `who` has someone of the name
/// here already, and only the person knows whether it is the same one.
fn compare(b: &Book, links: &[Link], all: &[Person], today: NaiveDate) -> (Vec<Value>, usize) {
    let known = |p: &Person| links.iter().find(|l| l.theirs == p.id && l.name == p.name).and_then(|l| b.person(l.staff));
    let taken: HashSet<i64> = all.iter().filter_map(known).map(|s| s.id).collect();
    let open: Vec<&Person> = all.iter().filter(|p| known(p).is_none()).collect();
    let twins = |p: &Person| open.iter().filter(|x| words::key(&x.name) == words::key(&p.name)).count();
    let mut used: HashSet<String> = b.staff.iter().map(|s| words::key(&s.name)).collect();
    let long_ago = day::add_months(day::month_start(today), -1);
    let (mut rows, mut same) = (vec![], 0);
    for p in all {
        let mut row = json!({ "id": p.id, "name": p.name, "dept": p.dept, "joined": day::write(p.joined), "last_day": p.left.map(day::write) });
        if let Some(s) = known(p) {
            let changes = changes(p, s);
            if changes.is_empty() {
                same += 1;
                continue;
            }
            (row["state"], row["staff"], row["changes"]) = (json!("change"), json!(s.id), json!(changes));
            rows.push(row);
            continue;
        }
        let before = links.iter().find(|l| l.theirs == p.id).map(|l| l.staff);
        let options: Vec<&Staff> = b.staff.iter().filter(|s| !s.sample && !taken.contains(&s.id) && (words::key(&s.name) == words::key(&p.name) || before == Some(s.id))).collect();
        if options.is_empty() && p.left.is_some_and(|l| l < long_ago) {
            continue;
        }
        row["state"] = json!(if options.is_empty() { "new" } else { "who" });
        row["options"] = options.iter().map(|s| json!({ "staff": s.id, "name": s.name, "joined": day::write(s.joined), "last_day": s.last.map(day::write), "changes": changes(p, s) })).collect();
        row["likely"] = json!(matches!(options[..], [s] if s.joined == p.joined && twins(p) == 1));
        if used.contains(&words::key(&p.name)) || twins(p) > 1 {
            let with_dept = (!p.dept.is_empty()).then(|| format!("{} ({})", p.name, p.dept));
            let named = with_dept.into_iter().chain((2..).map(|n| format!("{} {n}", p.name))).find(|n| !used.contains(&words::key(n))).unwrap_or_default();
            used.insert(words::key(&named));
            row["called"] = json!(named);
        }
        rows.push(row);
    }
    (rows, same)
}

fn view(c: &Connection, answer: &Value, today: NaiveDate) -> Out<(Vec<Value>, usize)> {
    Ok(compare(&Book::load(c)?, &link::all(c, PLUGIN)?, &people(answer), today))
}

/// Null when nobody differs. `read_on` is there only when an earlier answer stands in for one that did not come, and `old` when
/// it did not because the versions do not fit: that is told even when nobody differs, as only the person can update them.
pub fn read(app: &App, now: NaiveDateTime) -> Rpc {
    let answer = app.host.plugin(PLUGIN, METHOD, json!({}), Duration::from_secs(5)).map(|mut v| v["result"]["people"].take()).and_then(|v| if v.is_array() { Ok(v) } else { Err("no people in the answer".into()) });
    let c = app.db()?;
    let mut old = false;
    let (seen, read_on) = match answer {
        Ok(people) => {
            db::put_setting(&c, KEY, &json!({ "people": people, "read_on": day::write(now.date()) }))?;
            (json!({ "people": people }), Value::Null)
        }
        Err(e) if NOT_THERE.iter().any(|w| e.contains(w)) => {
            db::put_setting(&c, KEY, &Value::Null)?;
            return Ok(Value::Null);
        }
        Err(e) => {
            eprintln!("{PLUGIN} not read: {e}");
            old = OLD.iter().any(|w| e.contains(w));
            let kept = db::setting(&c, KEY)?;
            let on = kept["read_on"].clone();
            (kept, on)
        }
    };
    let (rows, same) = view(&c, &seen, now.date())?;
    let mut out = json!({ "rows": rows, "same": same, "read_on": read_on });
    if old {
        out["old"] = json!(true);
    }
    Ok(if rows.is_empty() && !old { Value::Null } else { out })
}

/// `rows`: the `id` of each picked person, `as` (a staff id, or `new`), the `fields` to take over, and `name` for a new one.
/// `seen` is the row the person picked from. When one reads differently by now, nothing is taken.
pub fn take(c: &Connection, v: &Value, now: NaiveDateTime) -> Rpc {
    let (rows, _) = view(c, &db::setting(c, KEY)?, now.date())?;
    if v["rows"].as_array().into_iter().flatten().any(|p| p["seen"].is_object() && !rows.contains(&p["seen"])) {
        return Ok(json!({ "stale": true }));
    }
    if v["dry"] == true {
        let before = Book::load(c)?;
        c.execute_batch("SAVEPOINT dry")?;
        let after = keep(c, v, now).and_then(|_| Book::load(c));
        c.execute_batch("ROLLBACK TO dry; RELEASE dry")?;
        return Ok(json!({ "changes": accrual::changes(&before, &after?, now.date()) }));
    }
    keep(c, v, now)
}

fn keep(c: &Connection, v: &Value, now: NaiveDateTime) -> Rpc {
    let (rows, _) = view(c, &db::setting(c, KEY)?, now.date())?;
    let (mut met, mut added, mut changed) = (HashSet::new(), 0, 0);
    for pick in v["rows"].as_array().into_iter().flatten() {
        let gone = || user("error.take");
        let row = rows.iter().find(|r| r["id"] == pick["id"]).filter(|r| met.insert(r["id"].to_string())).ok_or_else(gone)?;
        let whole = if pick["as"] == "new" {
            if row["state"] == "change" {
                return Err(gone());
            }
            added += 1;
            json!({ "name": pick["name"].as_str().or(row["called"].as_str()).or(row["name"].as_str()), "joined": row["joined"], "last_day": row["last_day"] })
        } else {
            let option = row["options"].as_array().into_iter().flatten().chain([row]).find(|o| o["staff"].is_i64() && o["staff"] == pick["as"]).ok_or_else(gone)?;
            let fields = pick["fields"].as_array().map_or(&[][..], Vec::as_slice);
            let mut save = json!({ "id": option["staff"] });
            for k in fields {
                let x = option["changes"].as_array().into_iter().flatten().find(|x| x["k"] == *k).ok_or_else(gone)?;
                save[k.as_str().unwrap_or_default()] = x["to"].clone();
            }
            if fields.is_empty() && row["state"] == "change" {
                return Err(gone());
            }
            changed += usize::from(!fields.is_empty());
            save
        };
        let out = staff::save(c, &whole, now, "")?;
        if let Some(wrong) = out["bad"].as_object().and_then(|b| b.values().next()) {
            return Err(user(wrong["key"].as_str().unwrap_or("error.failed")));
        }
        let word = |k: &str| row[k].as_str().unwrap_or_default();
        link::put(c, PLUGIN, word("id"), word("name"), out["id"].as_i64().unwrap_or(0))?;
    }
    if met.is_empty() { Err(user("error.take")) } else { Ok(json!({ "added": added, "changed": changed, "matched": met.len() })) }
}
