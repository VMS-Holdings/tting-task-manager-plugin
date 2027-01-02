//! The employees of the HR records plugin next to the ones here. Nothing is taken over until the person picks it.
use crate::app::App;
use crate::book::{self, Book, Staff, clip, squeeze};
use crate::link::{self, Link};
use crate::rpc::{Out, Rpc, s, user};
use crate::{day, db, ledger};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::time::Duration;

pub const PLUGIN: &str = "hr_records";
const TOOL: &str = "hr_records_own_staff";
/// The words the app refuses with when the plugin is not there, and when it is an older one without the tool.
const NOT_THERE: [&str; 3] = ["is not running", "requires.plugins", "is not in range"];
const TOO_OLD: [&str; 2] = ["does not provide", "method not found"];
const KEY: &str = "hr";

/// What a plugin answered.
pub struct Seen {
    pub answer: Value,
    /// The day of an earlier answer that stands in for one that did not come.
    pub read_on: Value,
    /// It needs an update before it can be asked again.
    pub old: bool,
}

/// What a tool of a plugin says to `args`, or its earlier answer kept under `key`. None: the plugin is not there.
pub fn ask(app: &App, plugin: &str, tool: &str, args: Value, key: &str) -> Out<Option<Seen>> {
    let answer = app.host.plugin(plugin, tool, args.clone(), Duration::from_secs(5)).and_then(|mut v| Some(v["result"].take()).filter(Value::is_object).ok_or("no `result` in the answer".into()));
    let c = app.db()?;
    let e = match answer {
        Ok(answer) => {
            db::put_setting(&c, key, &json!({ "args": args, "answer": answer, "read_on": day::write(day::today()) }))?;
            return Ok(Some(Seen { answer, read_on: Value::Null, old: false }));
        }
        Err(e) => e,
    };
    let is = |of: &[&str]| of.iter().any(|w| e.contains(w));
    if is(&NOT_THERE) {
        db::put_setting(&c, key, &Value::Null)?;
        return Ok(None);
    }
    eprintln!("{plugin} not read: {e}");
    let (old, mut kept) = (is(&TOO_OLD), db::setting(&c, key)?);
    if kept["args"] == args {
        kept["late"] = json!(true);
        db::put_setting(&c, key, &kept)?;
        return Ok(Some(Seen { answer: kept["answer"].take(), read_on: kept["read_on"].take(), old }));
    }
    // Who took something over before is told why nothing comes any more.
    Ok((old && !kept.is_null()).then_some(Seen { answer: Value::Null, read_on: Value::Null, old }))
}

struct Person {
    id: String,
    name: String,
    dept: String,
    joined: String,
    left: Option<String>,
}

fn people(answer: &Value) -> Vec<Person> {
    let word = |p: &Value, k: &str| clip(p[k].as_str().unwrap_or_default(), 40);
    let date = |p: &Value, k: &str| p[k].as_str().and_then(day::read).map(day::write);
    let one = |p: &Value| Some(Person { id: word(p, "id"), name: word(p, "name"), dept: word(p, "dept"), joined: date(p, "joined")?, left: date(p, "left") });
    answer["people"].as_array().into_iter().flatten().filter_map(one).filter(|p| !p.id.is_empty() && !p.name.is_empty()).collect()
}

fn changes(p: &Person, x: &Staff) -> Vec<Value> {
    let of = |k: &str, from: Option<&String>, to: Option<&String>| (from != to).then(|| json!({ "k": k, "from": from, "to": to }));
    // Without a department there, the one here says more.
    let dept = (!p.dept.is_empty()).then(|| of("dept", Some(&x.dept), Some(&p.dept))).flatten();
    [dept, of("joined", Some(&x.joined), Some(&p.joined)), of("left", x.left.as_ref(), p.left.as_ref())].into_iter().flatten().collect()
}

/// The people who differ from the ones here, and how many do not. `new` and `change` say it all; `who` has someone of the
/// name here already, and only the person knows whether it is the same one.
fn compare(b: &Book, links: &[Link], all: &[Person], month: &str) -> (Vec<Value>, usize) {
    let known = |p: &Person| links.iter().find(|l| l.theirs == p.id && l.name == p.name).and_then(|l| b.person(l.staff));
    let taken: HashSet<i64> = all.iter().filter_map(known).map(|x| x.id).collect();
    let twins = |p: &Person| all.iter().filter(|x| known(x).is_none() && squeeze(&x.name) == squeeze(&p.name)).count();
    let (mut rows, mut same) = (vec![], 0);
    for p in all {
        let mut row = json!({ "id": p.id, "name": p.name, "dept": p.dept, "joined": p.joined, "left": p.left });
        if let Some(x) = known(p) {
            let changes = changes(p, x);
            if changes.is_empty() {
                same += 1;
                continue;
            }
            (row["state"], row["staff"], row["changes"]) = (json!("change"), json!(x.id), json!(changes));
            rows.push(row);
            continue;
        }
        let before = links.iter().find(|l| l.theirs == p.id).map(|l| l.staff);
        let options: Vec<&Staff> = b.staff.iter().filter(|x| !x.sample && !taken.contains(&x.id) && (squeeze(&x.name) == squeeze(&p.name) || before == Some(x.id))).collect();
        // Nothing is left to pay them.
        if options.is_empty() && p.left.as_deref().is_some_and(|l| l < month) {
            continue;
        }
        row["state"] = json!(if options.is_empty() { "new" } else { "who" });
        row["options"] = options.iter().map(|x| json!({ "staff": x.id, "name": x.name, "number": x.number, "dept": x.dept, "joined": x.joined, "left": x.left, "changes": changes(p, x) })).collect();
        row["likely"] = json!(matches!(options[..], [x] if x.joined == p.joined && twins(p) == 1));
        rows.push(row);
    }
    (rows, same)
}

fn view(c: &Connection, answer: &Value) -> Out<(Vec<Value>, usize)> {
    Ok(compare(&Book::load(c)?, &link::all(c, PLUGIN)?, &people(answer), &ledger::work_month(c)?))
}

/// Null when nobody differs. `read_on` is there only when an earlier answer stands in for one that did not come; `old` when the
/// other plugin has to be updated first.
pub fn read(app: &App) -> Rpc {
    let Some(seen) = ask(app, PLUGIN, TOOL, json!({}), KEY)? else { return Ok(Value::Null) };
    let (rows, same) = view(&app.db()?, &seen.answer)?;
    Ok(if rows.is_empty() && !seen.old { Value::Null } else { json!({ "rows": rows, "same": same, "read_on": seen.read_on, "old": seen.old }) })
}

/// `rows`: the `id` of each picked person, `as` (a staff id, or `new`) and the `fields` to take over.
pub fn take(c: &Connection, v: &Value) -> Rpc {
    let (rows, _) = view(c, &db::setting(c, KEY)?["answer"])?;
    let (mut met, mut added, mut changed) = (HashSet::new(), 0, 0);
    for pick in v["rows"].as_array().into_iter().flatten() {
        let gone = || user("error.take");
        let row = rows.iter().find(|r| r["id"] == pick["id"]).filter(|r| met.insert(r["id"].to_string())).ok_or_else(gone)?;
        let whole = if pick["as"] == "new" {
            if row["state"] == "change" {
                return Err(gone());
            }
            added += 1;
            json!({ "name": row["name"], "dept": row["dept"], "joined": row["joined"], "left": row["left"] })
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
        let id = book::save_staff(c, &whole, false)?["id"].as_i64().unwrap_or(0);
        link::put(c, PLUGIN, &s(row, "id"), &s(row, "name"), id)?;
    }
    if met.is_empty() { Err(user("error.take")) } else { Ok(json!({ "added": added, "changed": changed, "matched": met.len() })) }
}
