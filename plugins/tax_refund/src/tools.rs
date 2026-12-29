//! What an assistant can do here: the same data, checks and sums as the screen. No tool asks a model. What cannot be taken back shows
//! a card first; when what it would touch is no longer what the card showed, nothing happens.
use crate::answers::{self, EXPECTED, Say, done, won};
use crate::app::{App, with};
use crate::calc;
use crate::db::{self, Line, Tape};
use crate::fields::*;
use crate::model::*;
use crate::rpc::{Fault, Out, Rpc, s};
use crate::{cards, form, preview, sample, store};
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

/// Records named on a card.
const NAMED: usize = 5;

struct Act {
    name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    /// A person approves it on a card.
    asks: bool,
}

const fn act(name: &'static str, does: &'static str, needs: &'static [&'static str], may: &'static [&'static str]) -> Act {
    Act { name, does, needs, may, asks: false }
}

const ACTS: [Act; 11] = [
    act("add", "Adds 1 to 100 jobs, 3.3% incomes, family members and spendings. Gives their ids and the estimate before and after. One that is there already is left out and named in `already_there`: change that one with `update`.", &["records"], &["allow_duplicate"]),
    act("update", "Changes fields of 1 to 100 records, or ticks the papers the user has ready. Gives the values before and after.", &["changes"], &[]),
    act("answers", "Sets the user's answers about themselves. Never guess one: ask the user.", &["answers"], &["v"]),
    act("note", "Replaces the note `what happened this year`, or adds lines at its end with `append`. Replacing gives back the old text.", &["text"], &["append", "v"]),
    act("dismiss", "Puts a found card away as not true for the user. It is not found again.", &["card"], &[]),
    act("restore", "Brings back something that was dismissed.", &["n"], &[]),
    act("todo_add", "Adds 1 to 50 things to do before the year ends.", &["todos"], &[]),
    act("todo_update", "Changes, finishes or reopens 1 to 50 things to do.", &["todos"], &[]),
    Act { asks: true, ..act("delete", "Removes 1 to 100 records or things to do. Spending for a removed family member stays but no longer counts.", &["ids"], &[]) },
    act("load_sample", "Fills in made-up data to look around. Refused when there is any data.", &[], &[]),
    Act { asks: true, ..act("clear_sample", "Removes the made-up data, also where the user changed it. What the user added stays.", &[], &[]) },
];

fn edit(outside: bool) -> Value {
    let acts: Vec<&Act> = ACTS.iter().filter(|a| !outside || !a.asks).collect();
    let ticks = |of: &[&str]| of.iter().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(", ");
    let line = |a: &&Act| {
        let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs {}.", ticks(a.needs)) };
        let may = if a.may.is_empty() { String::new() } else { format!(" May take {}.", ticks(a.may)) };
        format!("- `{}`: {}{needs}{may}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
    };
    let id = number(&format!("From {RECORDS}."));
    let v = number(&format!("The `v` {RECORDS} gave. When it is no longer the same, nothing is changed."));
    let docs = json!({ "type": "object", "additionalProperties": { "type": "boolean" }, "description": format!("Papers the user has ready, by the `paper` {CHECK} gives: true or false.") });
    let mut record = any_fields();
    let set = record.clone();
    record.insert("kind".into(), one_of(&KINDS, "`job`: a salary. `side`: income paid with 3.3% taken off. `family`: a person the user supports, not the user. `spend`: money spent."));
    record.insert("ref".into(), text("Only for family: a word of your own, so that a spending in the same call can name this person."));
    let mut todo = with(fields("todo"), json!({ "id": number("Only for `todo_update`, where it is needed."), "v": v.clone(), "done": { "type": "boolean", "description": "Only for `todo_update`." } }));
    todo["record"] = json!({ "type": "boolean", "description": "With `done` true: also writes the amount down as spent in December. Ask the user whether they really paid it." });
    let all = json!({
        "records": list_of(schema(Value::Object(record), &["kind"]), MOST, "Give what the user told you and leave out what you do not know."),
        "allow_duplicate": { "type": "boolean", "description": "Adds records although the same ones are there." },
        "changes": list_of(schema(json!({ "id": id, "v": v, "set": schema(Value::Object(set), &[]), "docs": docs }), &["id"]), MOST, "Only the fields that change. Null empties a field that may be empty."),
        "answers": with(schema(fields("me"), &[]), json!({ "description": "Only the ones the user told you." })), "v": v,
        "text": text("At most 2,000 characters for the whole note. Without resident registration numbers."), "append": { "type": "boolean", "description": "Adds `text` as new lines at the end. Default: false, the whole note is replaced." },
        "card": text(&format!("The `card` of a found deduction, from {CHECK}.")), "n": number(&format!("The place in `dismissed` of {CHECK}, from 0.")),
        "todos": list_of(schema(todo, &[]), store::TODOS, "`todo_add` needs `text`, `todo_update` needs `id`."), "ids": list_of(json!({ "type": "integer" }), MOST, &format!("Of records or things to do, from {RECORDS}.")),
    });
    let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
    for k in acts.iter().flat_map(|a| a.needs.iter().chain(a.may)) {
        props.insert(k.to_string(), all[*k].clone());
    }
    let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
    let about = format!("Changes what the refund estimate is worked out from. Look with {RECORDS} first, so that a payslip of a company that is there updates it. Several in one call are all changed or none. Amounts are whole won. Never guess an income, a home or a family answer: ask.\n{}", acts.iter().map(line).collect::<Vec<_>>().join("\n"));
    let mut edit = json!({ "name": EDIT, "description": about, "inputSchema": schema(Value::Object(props), &["action"]), "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() } });
    if !asking.is_empty() {
        edit["ask"] = json!(asking);
    }
    edit
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let look = |name: &str, about: &str, props: Value| json!({ "name": name, "description": about, "annotations": { "readOnlyHint": true }, "inputSchema": schema(props, &[]) });
    vec![
        look(SUMMARY, "How much 2026 Korean income tax the user gets back or still has to pay, as an estimate: tax already withheld, the tax of the year, every step of the sum, which of the two ways was better, what the company settles in February and what is filed in May, what was estimated or left out and why, and what the calendar asks for now. `sample` tells whether made-up data is mixed in: say so when it is. Use these figures only and never work out tax yourself.", json!({})),
        look(RECORDS, "Finds what is written: jobs, 3.3% incomes, family, spendings, things to do, the user's answers and the note of what happened this year. Gives `id` and `v` for tax_refund_edit, and why a record does not count.", json!({
            "kinds": { "type": "array", "items": { "type": "string", "enum": ["job", "side", "family", "spend", "todo", "answers", "note"] }, "description": "Default: all." },
            "category": one_of(&cats(), "Only spendings of this category."), "person": number("Only spendings for this person: 0 the user, else the id of a family member."), "text": text("Words in the name."),
            "offset": number("How many to pass over, when `more` said that some were left out."),
        })),
        look(CHECK, "Every deduction and where it stands: `ask` (an answer is missing; the question and what to call for each answer are given), `more` (money put in before the year ends still lowers the tax), `on` (counted now), `no` (written but not counted, with the reason), `none` (nothing written). With the tax it takes off now and could still take off, the papers to get ready, and the cards of missed deductions found on the screen. For `what did I miss?` read the note with tax_refund_records too.", json!({
            "status": { "type": "array", "items": { "type": "string", "enum": ["ask", "more", "on", "no", "none"] }, "description": "Default: all but `none`." },
        })),
        look(SIMULATE, "What more money would change, without saving anything: the estimate before and after, and for each amount alone the tax it saves, the room under the limit and the least that brings the most (`enough`). Pass nothing to see room and `enough` for everything. Do not recommend products or companies.", json!({ "amounts": amounts() })),
        edit(outside),
    ]
}

/// The faults and answers of the screen, in plain English.
fn plain(f: Fault) -> Fault {
    let said = match f.1.as_str() {
        "error.gone" => "There is no such record or card. Take it again from tax_refund_records or tax_refund_check. Nothing was changed.",
        "error.has_data" => "Sample data can be loaded only when nothing is written. Nothing was added.",
        "error.note_long" => "The note can hold 2,000 characters at most. Nothing was changed.",
        "bad.todos_full" => "50 things to do are the most: finish or delete some first. Nothing was changed.",
        "error.storage" => "The data file could not be read or written. Nothing was changed.",
        key if (key.starts_with("error.") || key.starts_with("bad.")) && !key.contains(' ') => "It did not work. Nothing was changed.",
        _ => return f,
    };
    Fault(f.0, said.into())
}

/// What a saving of the screen came to: its answer, or why not.
fn settled(at: &str, kind: &str, out: Value) -> Rpc {
    if out["wrong"].is_object() {
        return Err(refuse(at, kind, &out["wrong"]));
    }
    if out["gone"] == true {
        return Err(tell(format!("{at}there is no such record. Take ids from {RECORDS}. Nothing was changed.")));
    }
    if !out["conflict"].is_null() {
        return Err(tell(format!("{at}it changed since you read it. Nothing was changed. It is now: {}", out["conflict"])));
    }
    Ok(out)
}

fn items<'a>(args: &'a Value, key: &str, most: usize) -> Out<&'a Vec<Value>> {
    args[key].as_array().filter(|l| (1..=most).contains(&l.len())).ok_or_else(|| tell(format!("`{key}` must be a list of 1 to {most}")))
}

fn add(app: &App, c: &Connection, args: &Value) -> Rpc {
    let d = store::load(c)?;
    let mut refs: Map<String, Value> = Map::new();
    let (mut rows, mut there) = (vec![], vec![]);
    let given = items(args, "records", MOST)?;
    for (n, r) in given.iter().enumerate() {
        let (at, kind) = (format!("records[{n}] "), s(r, "kind"));
        if !KINDS.contains(&kind.as_str()) {
            return Err(refuse(&at, "job", &json!({ "kind": "bad.choose" })));
        }
        fits(&at, &kind, r, &["kind", "ref"])?;
        let mut value = r.clone();
        for k in ["kind", "ref"] {
            value.as_object_mut().map(|m| m.remove(k));
        }
        // As it would be saved, so that a month left out is the same as one written down.
        let mut whole = form::look_over(&kind, &d, None, None, &value).0;
        // Someone named by the word of this call is there already, or is new and has no spending yet.
        if let Some(word) = value["person"].as_str().filter(|_| kind == "spend") {
            let new = given.iter().find(|x| x["ref"] == word).map(|x| form::look_over("family", &d, None, None, x).0);
            whole["person"] = json!(new.and_then(|x| preview::twin(&d, "family", &x)));
        }
        let twin = preview::twin(&d, &kind, &whole).filter(|_| args["allow_duplicate"] != true);
        let word = r["ref"].as_str().map_or_else(|| format!("#{n}"), String::from);
        if refs.contains_key(&word) {
            return Err(tell(format!("{at}`ref` must be a word of its own for each family member. Nothing was changed.")));
        }
        if let Some(id) = twin {
            refs.insert(word, json!(id));
            let named = store::rec_of(&d, &kind, id).map(|r| if kind == "spend" { r["title"].clone() } else { r["name"].clone() });
            there.push(json!({ "record": n, "kind": kind, "id": id, "name": named }));
        } else {
            refs.insert(word.clone(), json!(word));
            rows.push((n, json!({ "key": word, "type": kind, "on": true, "value": value })));
        }
    }
    for (_, row) in &mut rows {
        if let Some(who) = row["value"]["person"].as_str().and_then(|w| refs.get(w)) {
            row["value"]["person"] = who.clone();
        }
    }
    let looked = preview::look_at(&d, &rows.iter().map(|r| r.1.clone()).collect::<Vec<_>>(), |d| app.names(d));
    if let Some(((n, row), item)) = rows.iter().zip(&looked.items).find(|(_, item)| item["bad"] != json!({})) {
        return Err(refuse(&format!("records[{n}] "), &s(row, "type"), &item["bad"]));
    }
    let mut tape = Tape::new(c);
    let ids = preview::write(&mut tape, &looked, false).map_err(|_| tell("The data file could not be written. Nothing was changed."))?;
    if !ids.is_empty() {
        tape.finish()?;
    }
    let added: Vec<Value> = ids.iter().filter_map(|(key, id)| Some(json!({ "record": rows.iter().find(|r| r.1["key"] == *key)?.0, "id": id }))).collect();
    let left = if there.is_empty() { String::new() } else { format!(" {} left out: the same is there already (`already_there`).", there.len()) };
    done(format!("{} added.{left}", added.len()), json!({ "added": added, "already_there": there }))
}

fn update(c: &Connection, args: &Value) -> Rpc {
    let mut rows = vec![];
    for (n, change) in items(args, "changes", MOST)?.iter().enumerate() {
        let at = format!("changes[{n}] ");
        let id = change["id"].as_i64().ok_or_else(|| tell(format!("{at}`id` is needed. Nothing was changed.")))?;
        let line = db::line(c, id)?.ok_or_else(|| tell(format!("{at}there is no record {id}. Nothing was changed.")))?;
        if line.kind == "todo" {
            return Err(tell(format!("{at}record {id} is a thing to do: use `todo_update`. Nothing was changed.")));
        }
        let mut body = if change["set"].is_object() { change["set"].clone() } else { json!({}) };
        fits(&at, &line.kind, &body, &[])?;
        body = with(body, docs(&at, &change["docs"], &store::rec(&line)["docs"])?);
        if body == json!({}) {
            return Err(tell(format!("{at}needs `set` or `docs`. Nothing was changed.")));
        }
        let before = store::rec(&line);
        if body["docs"].is_array() && before["docs"].is_null() {
            return Err(tell(format!("{at}a `{}` record has no papers. Nothing was changed.", line.kind)));
        }
        settled(&at, &line.kind, store::save(c, &json!({ "id": id, "v": change["v"], "body": body }))?)?;
        let after = db::line(c, id)?.map(|l| store::rec(&l));
        rows.push(json!({ "id": id, "before": before, "after": after }));
    }
    done(format!("{} changed.", rows.len()), json!({ "changed": rows }))
}

/// The papers ready after ticking some.
fn docs(at: &str, ticks: &Value, have: &Value) -> Rpc {
    let Some(ticks) = ticks.as_object() else { return Ok(json!({})) };
    if let Some((k, _)) = ticks.iter().find(|(k, v)| !form::DOCS.contains(&k.as_str()) || !v.is_boolean()) {
        return Err(tell(format!("{at}`docs.{k}`: papers are {} and each is true or false. Nothing was changed.", form::DOCS.join(", "))));
    }
    let mut have: Vec<&str> = have.as_array().into_iter().flatten().filter_map(Value::as_str).filter(|k| !ticks.contains_key(*k)).collect();
    have.extend(ticks.iter().filter(|(_, on)| **on == true).map(|(k, _)| k.as_str()));
    Ok(json!({ "docs": have }))
}

fn answers(c: &Connection, args: &Value) -> Rpc {
    let given = &args["answers"];
    fits("", "me", given, &["docs"])?;
    let before = store::me(c)?;
    let body = with(given.clone(), docs("", &given["docs"], &before["docs"])?);
    settled("", "me", store::save_me(c, &json!({ "v": args["v"], "body": body }))?)?;
    let after = store::me(c)?;
    let changed: Map<String, Value> = after.as_object().into_iter().flatten().filter(|(k, v)| *k != "v" && before[k.as_str()] != **v).map(|(k, v)| (k.clone(), json!({ "before": before[k.as_str()], "after": v }))).collect();
    done(format!("{} answers changed.", changed.len()), json!({ "changed": changed, "v": after["v"] }))
}

fn note(c: &Connection, args: &Value) -> Rpc {
    let was = store::note(c)?;
    let (old, text) = (was["text"].as_str().unwrap_or_default(), args["text"].as_str().unwrap_or_default());
    let append = args["append"] == true;
    let text = if append && !old.trim().is_empty() { format!("{}\n{text}", old.trim_end()) } else { text.to_string() };
    settled("", "note", store::save_note(c, &json!({ "text": text, "v": args["v"] }))?)?;
    let now = store::note(c)?;
    let mut out = json!({ "text": now["text"], "v": now["v"] });
    if !append {
        out["old_text"] = json!(old);
    }
    done(if append { "Added to the note." } else { "The note was replaced. The old text is in `old_text`." }, out)
}

fn todos(c: &Connection, args: &Value, new: bool) -> Rpc {
    let mut rows = vec![];
    for (n, todo) in items(args, "todos", store::TODOS)?.iter().enumerate() {
        let at = format!("todos[{n}] ");
        fits(&at, "todo", todo, if new { &[] } else { &["id", "v", "done", "record"] })?;
        let mut body = todo.clone();
        for k in ["id", "v", "done", "record"] {
            body.as_object_mut().map(|m| m.remove(k));
        }
        let id = todo["id"].as_i64();
        if !new && id.map(|id| db::line(c, id)).transpose()?.flatten().is_none_or(|l| l.kind != "todo") {
            return Err(tell(format!("{at}`id` must be of a thing to do, from {RECORDS}. Nothing was changed.")));
        }
        let saved = settled(&at, "todo", store::save(c, &json!({ "kind": "todo", "id": id, "v": todo["v"], "body": body }))?)?;
        let id = saved["id"].as_i64().unwrap_or(0);
        let mut row = json!({ "id": id });
        if let Some(on) = todo["done"].as_bool() {
            row["spending"] = store::finish_todo(c, id, on, todo["record"] == true)?["spend"].clone();
        } else if todo["record"] == true {
            return Err(tell(format!("{at}`record` goes with `done` true. Nothing was changed.")));
        }
        row["now"] = json!(db::line(c, id)?.map(|l| store::rec(&l)));
        if todo["record"] == true && row["spending"].is_null() {
            row["not_recorded"] = json!("It has no category or no amount, so no spending was written.");
        }
        rows.push(row);
    }
    done(format!("{} {}.", rows.len(), if new { "added" } else { "changed" }), json!({ "todos": rows }))
}

struct Plan {
    title: String,
    rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    stamp: String,
}

fn stamp(of: impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

/// What a person approves. The card is in `lang`, the language they read.
fn plan(app: &App, c: &Connection, act: &Act, args: &Value, lang: &str) -> Out<Plan> {
    let texts = app.env().texts;
    let say = |key: &str, vars: &[(&str, String)]| texts.t(lang, key, vars);
    if act.name == "clear_sample" {
        let n = sample::count(c)?;
        if n == 0 {
            return Err(tell("There is no sample data to remove."));
        }
        let of: Vec<(i64, i64)> = db::lines(c)?.iter().filter(|l| l.sample).map(|l| (l.id, l.v)).collect();
        let about = (n, of, db::setting(c, "me")?.to_string(), db::setting(c, "note")?.to_string());
        return Ok(Plan { title: say("card.clear_sample", &[]), rows: vec![(say("card.count", &[]), n.to_string())], stamp: stamp(about) });
    }
    let ids = store::ids(args);
    if ids.is_empty() || ids.len() > MOST {
        return Err(tell(format!("`ids` must hold 1 to {MOST} ids")));
    }
    let found = ids.iter().map(|id| db::line(c, *id)?.ok_or_else(|| tell(format!("There is no record {id}. Nothing was removed.")))).collect::<Out<Vec<Line>>>()?;
    let d = store::load(c)?;
    let names = calc::people(&d, &texts, lang);
    let shown = |l: &Line| {
        let (name, amount) = match l.kind.as_str() {
            "job" => (s(&l.body, "name"), Some(calc::job_gross(&of::<Job>(&l.body)))),
            "side" => (s(&l.body, "name"), l.body["gross"].as_i64()),
            "family" => (names.get(&l.id).cloned().unwrap_or_default(), None),
            "spend" => (s(&l.body, "title"), l.body["amount"].as_i64()),
            _ => (s(&l.body, "text"), l.body["amount"].as_i64()),
        };
        let name = match (name.is_empty(), l.kind.as_str()) {
            (true, "spend") => say(&format!("cat.{}", s(&l.body, "category")), &[]),
            (true, _) => say("sub.side", &[]),
            _ => name,
        };
        amount.map_or(name.clone(), |n| format!("{name} {}", won(&texts, lang, n)))
    };
    let mut lines: Vec<String> = found.iter().take(NAMED).map(shown).collect();
    if found.len() > NAMED {
        lines.push(say("card.more", &[("n", (found.len() - NAMED).to_string())]));
    }
    let mut rows = vec![(say("card.count", &[]), found.len().to_string()), (say("card.which", &[]), lines.join("\n"))];
    let left = d.spends.iter().filter(|x| x.body.person != ME && ids.contains(&x.body.person) && !ids.contains(&x.id)).count();
    if found.iter().any(|l| l.kind == "family") {
        rows.push((say("card.spends_left", &[]), left.to_string()));
    }
    let about: Vec<(i64, i64, String)> = found.iter().map(|l| (l.id, l.v, l.body.to_string())).collect();
    Ok(Plan { title: say("card.delete", &[]), rows, stamp: stamp((about, left)) })
}

/// The action a call names, once its arguments fit it.
fn act_of(args: &Value) -> Out<&'static Act> {
    let name = args["action"].as_str().unwrap_or_default();
    let act = ACTS.iter().find(|a| a.name == name).ok_or_else(|| tell(format!("`action` must be one of: {}", ACTS.map(|a| a.name).join(", "))))?;
    let takes: Vec<&str> = act.needs.iter().chain(act.may).copied().collect();
    if let Some((k, _)) = args.as_object().into_iter().flatten().find(|(k, _)| *k != "action" && !takes.contains(&k.as_str())) {
        return Err(tell(if takes.is_empty() { format!("`{name}` takes nothing else, not `{k}`") } else { format!("`{name}` does not take `{k}`. It takes: {}", takes.join(", ")) }));
    }
    match act.needs.iter().find(|k| args[**k].is_null()) {
        Some(k) => Err(tell(format!("`{name}` needs `{k}`"))),
        None => Ok(act),
    }
}

fn change(app: &App, c: &Connection, act: &Act, args: &Value) -> Rpc {
    let e = app.env();
    match act.name {
        "add" => add(app, c, args),
        "update" => update(c, args),
        "answers" => answers(c, args),
        "note" => note(c, args),
        "dismiss" => cards::dismiss(c, &s(args, "card")).and_then(|_| done("Put away. It will not be found again.", json!({}))),
        "restore" => cards::restore(c, args["n"].as_u64().map(|n| n as usize)).and_then(|_| done("Brought back.", json!({}))),
        "todo_add" => todos(c, args, true),
        "todo_update" => todos(c, args, false),
        "delete" => {
            let ids = store::ids(args);
            store::delete(c, &ids)?;
            done(format!("{} removed.", ids.len()), json!({ "removed": ids }))
        }
        "clear_sample" => {
            let n = sample::clear(c, &e.texts)?;
            done("The sample data was removed. What the user added is still there.", json!({ "n": n }))
        }
        _ => {
            sample::load(c, &e.texts, &e.lang)?;
            done("Sample data was filled in. It is made up: say so with every figure.", json!({}))
        }
    }
}

fn edited(app: &App, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let act = act_of(args)?;
    if act.asks && outside {
        return Err(tell(format!("`{}` works only in a conversation inside the app, where the user can approve it", act.name)));
    }
    if act.name == "clear_sample" {
        app.drop_find();
    }
    app.write(|c| {
        if act.asks && given != Some(&json!(plan(app, c, act, args, "en")?.stamp)) {
            return Err(tell(if given.is_some() {
                "What this would remove changed after the user approved it, so nothing was done. Call it again to show a new card."
            } else {
                "This needs the user's approval on a card in the app. Nothing was done."
            }));
        }
        let before = calc::short(&store::load(c)?);
        let mut out = change(app, c, act, args)?;
        out["result"]["estimate"] = json!({ "before": before, "after": calc::short(&store::load(c)?), "about": EXPECTED, "sample_records": sample::count(c)? });
        Ok(out)
    })
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    let say = Say { env: app.env() };
    let state = || app.call("state", &Value::Null);
    match name {
        SUMMARY => state().and_then(|st| answers::summary(&say, &st)),
        RECORDS => state().and_then(|st| answers::records(&say, &st, args)),
        CHECK => state().and_then(|st| answers::check(&say, &st, args)),
        SIMULATE => answers::simulated(app, &say, args),
        EDIT => edited(app, args, stamp, outside),
        _ => Err(tell(format!("unknown tool: {name}"))),
    }
    .map_err(plain)
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let make = || -> Rpc {
        let act = act_of(args)?;
        if name != EDIT || !act.asks {
            return Err(tell(format!("no card for {name}")));
        }
        let plan = plan(app, &app.db()?, act, args, lang)?;
        let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
    };
    make().map_err(plain)
}
