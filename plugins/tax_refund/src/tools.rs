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
use std::collections::BTreeSet;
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
    /// The methods of the screen it does the work of.
    covers: &'static [&'static str],
}

const fn act(name: &'static str, does: &'static str, needs: &'static [&'static str], covers: &'static [&'static str]) -> Act {
    Act { name, does, needs, may: &[], asks: false, covers }
}

const fn may(mut a: Act, may: &'static [&'static str]) -> Act {
    a.may = may;
    a
}

const fn asks(mut a: Act) -> Act {
    a.asks = true;
    a
}

/// A tool that changes one kind of thing.
struct Edit {
    name: &'static str,
    /// The tool that gives the ids it takes.
    from: &'static str,
    kinds: &'static [&'static str],
    does: &'static str,
    acts: &'static [Act],
}

const SAVES: &[&str] = &["record.save", "preview.save"];
const CHANGES: &[&str] = &["record.save", "preview.save", "doc.set"];

static EDITS: [Edit; 9] = [
    Edit { name: EDIT_INCOME, from: INCOMES, kinds: &["job", "side"], does: "Changes what the user earned in 2026: jobs with a salary and income paid with 3.3% taken off. Look with tax_refund_incomes first, so that a payslip of a company that is there updates that job. Never guess an income: ask.", acts: &[
        may(act("add", "Adds 1 to 100 incomes and gives their ids. One that is there already is left out and named in `already_there`: change that one with `update`.", &["records"], SAVES), &["allow_duplicate"]),
        act("update", "Changes fields of 1 to 100 incomes, or ticks the papers the user has ready. Gives the values before and after.", &["changes"], CHANGES),
        asks(act("delete", "Removes 1 to 100 incomes.", &["ids"], &["record.delete"])),
    ] },
    Edit { name: EDIT_FAMILY, from: FAMILY, kinds: &["family"], does: "Changes the people the user supports. The user is not one of them: that is tax_refund_edit_answers. Never guess an income or who else claims a person: ask.", acts: &[
        may(act("add", "Adds 1 to 100 people and gives their ids, which tax_refund_edit_spending takes as `person`. One who is there already is left out and named in `already_there`.", &["records"], SAVES), &["allow_duplicate"]),
        act("update", "Changes fields of 1 to 100 people, or ticks the papers the user has ready. Gives the values before and after.", &["changes"], CHANGES),
        asks(act("delete", "Removes 1 to 100 people. Spending written for them stays but no longer counts.", &["ids"], &["record.delete"])),
    ] },
    Edit { name: EDIT_SPENDING, from: SPENDINGS, kinds: &["spend"], does: "Changes the money spent or put in during 2026 that may count for a deduction.", acts: &[
        may(act("add", "Adds 1 to 100 spendings and gives their ids. One that is there already is left out and named in `already_there`: change that one with `update`.", &["records"], SAVES), &["allow_duplicate"]),
        act("update", "Changes fields of 1 to 100 spendings, or ticks the papers the user has ready. Gives the values before and after.", &["changes"], CHANGES),
        asks(act("delete", "Removes 1 to 100 spendings.", &["ids"], &["record.delete"])),
    ] },
    Edit { name: EDIT_ANSWERS, from: ANSWERS, kinds: &[], does: "Changes the user's answers about themselves, such as home, marriage and the expenses of 3.3% income.", acts: &[
        may(act("set", "Sets the answers that are given and leaves the others. Never guess one: ask the user. `unknown` takes an answer back. Gives the values before and after.", &["answers"], &["me.save", "doc.set"]), &["v"]),
    ] },
    Edit { name: EDIT_NOTE, from: NOTE, kinds: &[], does: "Changes the note `what happened this year`, at most 2,000 characters and without resident registration numbers.", acts: &[
        may(act("append", "Adds `text` as new lines at the end.", &["text"], &["note.save"]), &["v"]),
        may(act("replace", "Puts `text` in place of the whole note and gives back the old text. An empty text empties it.", &["text"], &["note.save"]), &["v"]),
    ] },
    Edit { name: EDIT_TODO, from: TODOS, kinds: &["todo"], does: "Changes the things to do for the tax settlement.", acts: &[
        act("add", "Adds 1 to 50 things to do.", &["todos"], &["record.save", "todos.keep"]),
        act("update", "Changes, finishes or reopens 1 to 50 things to do.", &["todos"], &["record.save", "todo.done"]),
        asks(act("delete", "Removes 1 to 100 things to do. A spending written down from one stays.", &["ids"], &["record.delete"])),
    ] },
    Edit { name: EDIT_FOUND, from: CHECK, kinds: &[], does: "Puts the cards of missed deductions found on the screen away, or back. To say yes to a card, call what its `if_yes` or `questions` hold.", acts: &[
        act("dismiss", "Puts a card away as not true for the user. It is not found again.", &["card"], &["finds.dismiss"]),
        act("restore", "Brings back something that was dismissed.", &["n"], &["finds.restore"]),
    ] },
    Edit { name: SETTINGS, from: SUMMARY, kinds: &[], does: "The user's choices for the whole plugin. tax_refund_summary tells what they are now.", acts: &[
        act("hide_amounts", "Hides the amounts on the screen and the desktop, or shows them again. The tools give them either way.", &["on"], &["hide.set"]),
    ] },
    Edit { name: SAMPLE, from: SUMMARY, kinds: &[], does: "The made-up data to look around with.", acts: &[
        act("load", "Fills in made-up data. Refused when there is any data.", &[], &["sample.load"]),
        asks(act("clear", "Removes the made-up data, also where the user changed it. What the user added stays.", &[], &["sample.clear"])),
    ] },
];

const LEFT_OUT: [(&str, &str); 11] = [
    ("rev", "The screen and the widgets ask it every few seconds to see whether something changed."),
    ("read", "Has a model split a pasted text into rows. The assistant reads the text itself and adds what it says."),
    ("read.line", "Makes a row out of a line that reading left out, before anything is saved."),
    ("preview.look", "Works out the sums while the person corrects rows they have not saved. The answers of the tools hold the estimate before and after."),
    ("draft.save", "Keeps what the person is writing in the box until they come back to it."),
    ("panel.look", "Tells what a record would change while the person types it. tax_refund_simulate and the answers of the tools tell the assistant."),
    ("undo", "Takes the last change back right after the click on the screen. The answers of the tools hold the values from before."),
    ("sample.keep", "Puts away the line on the screen that offers to remove the sample."),
    ("finds.run", "Has a model look for missed deductions. The assistant compares the note and the spendings with tax_refund_check itself."),
    ("finds.stop", "Stops that search."),
    ("file.read", "Takes the text of a file the person dropped on the screen into the box, once."),
];

/// Every table: the tools that read it, the ones that change it, and why something is missing.
const DATA: [(&str, &[&str], &[&str], &str); 3] = [
    ("records", &[INCOMES, FAMILY, SPENDINGS, TODOS, SUMMARY], &[EDIT_INCOME, EDIT_FAMILY, EDIT_SPENDING, EDIT_TODO, SAMPLE], ""),
    ("settings", &[ANSWERS, NOTE, CHECK, SUMMARY], &[EDIT_ANSWERS, EDIT_NOTE, EDIT_FOUND, SETTINGS, SAMPLE], "It also holds what is the plugin's own: the language and model of the app, a counter of changes, and the text being written in the box."),
    ("undo", &[], &[], "Holds the state before the last changes for the undo button of the screen. The answers of the tools hold the values from before."),
];

impl Edit {
    fn props(&self) -> Value {
        let id = number(&format!("From {}.", self.from));
        let v = number(&format!("The `v` {} gave. When it is no longer the same, nothing is changed.", self.from));
        let docs = json!({ "type": "object", "additionalProperties": { "type": "boolean" }, "description": format!("Papers the user has ready, by the `paper` {CHECK} gives: true or false.") });
        let set = fields_of(self.kinds);
        let mut record = set.clone();
        let mut need = vec![];
        if self.kinds.len() > 1 {
            record.insert("kind".into(), one_of(self.kinds, "`job`: a salary. `side`: income paid with 3.3% taken off."));
            need.push("kind");
        }
        let mut todo = with(fields("todo"), json!({ "id": number("Only for `update`, where it is needed."), "v": v.clone(), "done": { "type": "boolean", "description": "Only for `update`." } }));
        todo["record"] = json!({ "type": "boolean", "description": "With `done` true: also writes the amount down as spent in December. Ask the user whether they really paid it." });
        json!({
            "records": list_of(schema(Value::Object(record), &need), MOST, "Give what the user told you and leave out what you do not know."),
            "allow_duplicate": { "type": "boolean", "description": "Adds records although the same ones are there." },
            "changes": list_of(schema(json!({ "id": id, "v": v, "set": schema(Value::Object(set), &[]), "docs": docs }), &["id"]), MOST, "Only the fields that change. Null empties a field that may be empty."),
            "answers": with(schema(with(fields("me"), json!({ "docs": docs })), &[]), json!({ "description": "Only the ones the user told you." })), "v": v,
            "text": text("Without resident registration numbers."),
            "card": text(&format!("The `card` of a found deduction, from {CHECK}.")), "n": number(&format!("The place in `dismissed` of {CHECK}, from 0.")),
            "todos": list_of(schema(todo, &[]), store::TODOS, "`add` needs `text`, `update` needs `id`."), "ids": list_of(json!({ "type": "integer" }), MOST, &format!("From {}.", self.from)),
            "on": { "type": "boolean", "description": "true hides them, false shows them." },
        })
    }

    /// `None` when nothing is left that needs no card.
    fn json(&self, outside: bool) -> Option<Value> {
        let acts: Vec<&Act> = self.acts.iter().filter(|a| !outside || !a.asks).collect();
        if acts.is_empty() {
            return None;
        }
        let ticks = |of: &[&str]| of.iter().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(", ");
        let line = |a: &&Act| {
            let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs {}.", ticks(a.needs)) };
            let may = if a.may.is_empty() { String::new() } else { format!(" May take {}.", ticks(a.may)) };
            format!("- `{}`: {}{needs}{may}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
        };
        let all = self.props();
        let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
        for k in acts.iter().flat_map(|a| a.needs.iter().chain(a.may)) {
            props.insert(k.to_string(), all[*k].clone());
        }
        let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
        let many = if self.kinds.is_empty() { "" } else { " Several in one call are all changed or none. Amounts are whole won." };
        let about = format!("{}{many}\n{}", self.does, acts.iter().map(line).collect::<Vec<_>>().join("\n"));
        let mut tool = json!({ "name": self.name, "description": about, "inputSchema": schema(Value::Object(props), &["action"]), "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() } });
        if !outside {
            tool["covers"] = json!(acts.iter().flat_map(|a| a.covers).collect::<BTreeSet<_>>());
        }
        if !asking.is_empty() {
            tool["ask"] = json!(asking);
        }
        Some(tool)
    }

    /// The action a call names, once its arguments fit it.
    fn act_of(&self, args: &Value) -> Out<&'static Act> {
        let name = args["action"].as_str().unwrap_or_default();
        let act = self.acts.iter().find(|a| a.name == name).ok_or_else(|| tell(format!("`action` must be one of: {}", self.acts.iter().map(|a| a.name).collect::<Vec<_>>().join(", "))))?;
        let takes: Vec<&str> = act.needs.iter().chain(act.may).copied().collect();
        if let Some((k, _)) = args.as_object().into_iter().flatten().find(|(k, _)| *k != "action" && !takes.contains(&k.as_str())) {
            return Err(tell(if takes.is_empty() { format!("`{name}` takes nothing else, not `{k}`") } else { format!("`{name}` does not take `{k}`. It takes: {}", takes.join(", ")) }));
        }
        match act.needs.iter().find(|k| args[**k].is_null()) {
            Some(k) => Err(tell(format!("`{name}` needs `{k}`"))),
            None => Ok(act),
        }
    }

    /// The saved row of an id, when it is one of this tool.
    fn line(&self, c: &Connection, at: &str, id: Option<i64>) -> Out<Line> {
        let id = id.ok_or_else(|| tell(format!("{at}`id` is needed. Nothing was changed.")))?;
        let line = db::line(c, id)?.ok_or_else(|| tell(format!("{at}there is no record {id}. Take ids from {}. Nothing was changed.", self.from)))?;
        if !self.kinds.contains(&line.kind.as_str()) {
            return Err(tell(format!("{at}{id} is not from {}: change it with {}. Nothing was changed.", self.from, edit_for(&line.kind))));
        }
        Ok(line)
    }
}

fn edit_of(name: &str) -> Out<&'static Edit> {
    EDITS.iter().find(|e| e.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))
}

pub fn edit_for(kind: &str) -> &'static str {
    EDITS.iter().find(|e| e.kinds.contains(&kind)).map_or(EDIT_ANSWERS, |e| e.name)
}

/// What the app is told about the tools besides the list of them.
pub fn contract() -> Value {
    let asks: BTreeSet<&str> = EDITS.iter().flat_map(|e| e.acts).filter(|a| a.asks).flat_map(|a| a.covers).copied().collect();
    let data: Map<String, Value> = DATA.iter().map(|(table, reads, changes, why)| (table.to_string(), json!({ "reads": reads, "changes": changes, "why": why }))).collect();
    json!({ "asks": asks, "left_out": Map::from_iter(LEFT_OUT.map(|(m, why)| (m.to_string(), json!(why)))), "data": data })
}

fn looks() -> [(&'static str, &'static [&'static str], &'static str, Value); 9] {
    let offset = number("How many to pass over, when `more` said that some were left out.");
    [
        (SUMMARY, &["state"], "How much 2026 Korean income tax the user gets back or still has to pay, as an estimate: tax already withheld, the tax of the year, every step of the sum, which of the two ways was better, what the company settles in February and what is filed in May, what was estimated or left out and why, and what the calendar asks for now. `sample` tells whether made-up data is mixed in: say so when it is. `amounts_hidden` tells whether the user hides the amounts on the screen. Use these figures only and never work out tax yourself.", json!({})),
        (INCOMES, &["state"], "What the user earned in 2026: jobs (`job`) and income paid with 3.3% taken off (`side`), with `id` and `v` for tax_refund_edit_income. `gross` of a job is its pay for 2026, `held` its withheld tax (null: the income tax is not written).", json!({ "text": text("Words in the name of the company or the work."), "offset": offset.clone() })),
        (FAMILY, &["state"], "The people the user supports, with `id` and `v` for tax_refund_edit_family. `basic` tells whether the basic deduction is taken for a person and `note` why not. `same_person_twice` names people who seem to be written twice.", json!({})),
        (SPENDINGS, &["state"], "What the user spent or put in during 2026, with `id` and `v` for tax_refund_edit_spending. `counted` is what of a spending counts now and `notes` why not all of it.", json!({
            "category": one_of(&cats(), "Only this category."), "person": number("Only for this person: 0 the user, else the id of a family member."), "text": text("Words in the name."), "offset": offset,
        })),
        (ANSWERS, &["state"], "What the user answered about themselves: year of birth, home, marriage, disability and the expenses of 3.3% income, with `v` for tax_refund_edit_answers. `unknown`: not answered yet.", json!({})),
        (NOTE, &["state"], "The note of what happened this year, in the user's words, with `v` for tax_refund_edit_note. Read it for `what did I miss?`: a marriage, a birth, a parent they support, glasses, donations.", json!({})),
        (TODOS, &["state"], "The things to do for the tax settlement, with `id` and `v` for tax_refund_edit_todo, the tax each one would take off (`saves`), and whether its day has passed (`late`). The papers to get ready are in tax_refund_check.", json!({})),
        (CHECK, &["state"], "Every deduction and where it stands: `ask` (an answer is missing; the question and what to call for each answer are given), `more` (money put in before the year ends still lowers the tax), `on` (counted now), `no` (written but not counted, with the reason), `none` (nothing written). With the tax it takes off now and could still take off, the papers to get ready, and the cards of missed deductions found on the screen. For `what did I miss?` read tax_refund_note too.", json!({
            "status": { "type": "array", "items": { "type": "string", "enum": ["ask", "more", "on", "no", "none"] }, "description": "Default: all but `none`." },
        })),
        (SIMULATE, &["simulate"], "What more money would change, without saving anything: the estimate before and after, and for each amount alone the tax it saves, the room under the limit and the least that brings the most (`enough`). Pass nothing to see room and `enough` for everything. Do not recommend products or companies.", json!({ "amounts": amounts() })),
    ]
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let look = |(name, covers, about, props): (&str, &[&str], &str, Value)| {
        let mut tool = json!({ "name": name, "description": about, "annotations": { "readOnlyHint": true }, "inputSchema": schema(props, &[]) });
        if !outside {
            tool["covers"] = json!(covers);
        }
        tool
    };
    looks().into_iter().map(look).chain(EDITS.iter().filter_map(|e| e.json(outside))).collect()
}

/// The faults and answers of the screen, in plain English.
fn plain(f: Fault) -> Fault {
    let said = match f.1.as_str() {
        "error.gone" => "There is no such record or card. Take it again from the tool that lists them. Nothing was changed.",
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
        return Err(tell(format!("{at}there is no such record. Nothing was changed.")));
    }
    if !out["conflict"].is_null() {
        return Err(tell(format!("{at}it changed since you read it. Nothing was changed. It is now: {}", out["conflict"])));
    }
    Ok(out)
}

fn items<'a>(args: &'a Value, key: &str, most: usize) -> Out<&'a Vec<Value>> {
    args[key].as_array().filter(|l| (1..=most).contains(&l.len())).ok_or_else(|| tell(format!("`{key}` must be a list of 1 to {most}")))
}

fn add(app: &App, c: &Connection, edit: &Edit, args: &Value) -> Rpc {
    let d = store::load(c)?;
    let (mut rows, mut there) = (vec![], vec![]);
    for (n, r) in items(args, "records", MOST)?.iter().enumerate() {
        let at = format!("records[{n}] ");
        let (kind, also): (String, &[&str]) = if edit.kinds.len() > 1 { (s(r, "kind"), &["kind"]) } else { (edit.kinds.concat(), &[]) };
        if !edit.kinds.contains(&kind.as_str()) {
            return Err(tell(format!("{at}`kind` must be one of: {}. Nothing was changed.", edit.kinds.join(", "))));
        }
        fits(&at, &kind, r, also)?;
        let mut value = r.clone();
        value.as_object_mut().map(|m| m.remove("kind"));
        // As it would be saved, so that a month left out is the same as one written down.
        let whole = form::look_over(&kind, &d, None, None, &value).0;
        if let Some(id) = preview::twin(&d, &kind, &whole).filter(|_| args["allow_duplicate"] != true) {
            let named = store::rec_of(&d, &kind, id).map(|r| if kind == "spend" { r["title"].clone() } else { r["name"].clone() });
            there.push(json!({ "record": n, "id": id, "name": named }));
        } else {
            rows.push((n, json!({ "key": n.to_string(), "type": kind, "on": true, "value": value })));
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
    let added: Vec<Value> = ids.iter().filter_map(|(key, id)| Some(json!({ "record": key.parse::<usize>().ok()?, "id": id }))).collect();
    let left = if there.is_empty() { String::new() } else { format!(" {} left out: the same is there already (`already_there`).", there.len()) };
    done(format!("{} added.{left}", added.len()), json!({ "added": added, "already_there": there }))
}

fn update(c: &Connection, edit: &Edit, args: &Value) -> Rpc {
    let mut rows = vec![];
    for (n, change) in items(args, "changes", MOST)?.iter().enumerate() {
        let at = format!("changes[{n}] ");
        let line = edit.line(c, &at, change["id"].as_i64())?;
        let mut body = if change["set"].is_object() { change["set"].clone() } else { json!({}) };
        fits(&at, &line.kind, &body, &[])?;
        body = with(body, docs(&at, &change["docs"], &store::rec(&line)["docs"])?);
        if body == json!({}) {
            return Err(tell(format!("{at}needs `set` or `docs`. Nothing was changed.")));
        }
        let before = store::rec(&line);
        if body["docs"].is_array() && before["docs"].is_null() {
            return Err(tell(format!("{at}an income with 3.3% taken off has no papers. Nothing was changed.")));
        }
        settled(&at, &line.kind, store::save(c, &json!({ "id": line.id, "v": change["v"], "body": body }))?)?;
        let after = db::line(c, line.id)?.map(|l| store::rec(&l));
        rows.push(json!({ "id": line.id, "before": before, "after": after }));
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

fn note(c: &Connection, args: &Value, append: bool) -> Rpc {
    let was = store::note(c)?;
    let (old, text) = (was["text"].as_str().unwrap_or_default(), args["text"].as_str().ok_or_else(|| tell("`text` must be a text. Nothing was changed."))?);
    let text = if append && !old.trim().is_empty() { format!("{}\n{text}", old.trim_end()) } else { text.to_string() };
    settled("", "note", store::save_note(c, &json!({ "text": text, "v": args["v"] }))?)?;
    let now = store::note(c)?;
    let mut out = json!({ "text": now["text"], "v": now["v"] });
    if !append {
        out["old_text"] = json!(old);
    }
    done(if append { "Added to the note." } else { "The note was replaced. The old text is in `old_text`." }, out)
}

fn todos(c: &Connection, edit: &Edit, args: &Value, new: bool) -> Rpc {
    let mut rows = vec![];
    for (n, todo) in items(args, "todos", store::TODOS)?.iter().enumerate() {
        let at = format!("todos[{n}] ");
        fits(&at, "todo", todo, if new { &[] } else { &["id", "v", "done", "record"] })?;
        let mut body = todo.clone();
        for k in ["id", "v", "done", "record"] {
            body.as_object_mut().map(|m| m.remove(k));
        }
        let id = if new { None } else { Some(edit.line(c, &at, todo["id"].as_i64())?.id) };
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
fn plan(app: &App, c: &Connection, edit: &Edit, args: &Value, lang: &str) -> Out<Plan> {
    let texts = app.env().texts;
    let say = |key: &str, vars: &[(&str, String)]| texts.t(lang, key, vars);
    if edit.name == SAMPLE {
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
    let found = ids.iter().map(|id| edit.line(c, "", Some(*id))).collect::<Out<Vec<Line>>>()?;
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

fn change(app: &App, c: &Connection, edit: &Edit, act: &Act, args: &Value) -> Rpc {
    let e = app.env();
    match (edit.name, act.name) {
        (EDIT_ANSWERS, _) => answers(c, args),
        (EDIT_NOTE, _) => note(c, args, act.name == "append"),
        (EDIT_TODO, "add") => todos(c, edit, args, true),
        (EDIT_TODO, "update") => todos(c, edit, args, false),
        (EDIT_FOUND, "dismiss") => cards::dismiss(c, &s(args, "card")).and_then(|_| done("Put away. It will not be found again.", json!({}))),
        (EDIT_FOUND, _) => cards::restore(c, args["n"].as_u64().map(|n| n as usize)).and_then(|_| done("Brought back.", json!({}))),
        (SETTINGS, _) => {
            let on = args["on"].as_bool().ok_or_else(|| tell("`on` must be true or false. Nothing was changed."))?;
            store::hide(c, on)?;
            done(if on { "The amounts are hidden on the screen and the desktop." } else { "The amounts are shown again." }, json!({ "amounts_hidden": on }))
        }
        (SAMPLE, "clear") => {
            let n = sample::clear(c, &e.texts)?;
            done("The sample data was removed. What the user added is still there.", json!({ "n": n }))
        }
        (SAMPLE, _) => {
            sample::load(c, &e.texts, &e.lang)?;
            done("Sample data was filled in. It is made up: say so with every figure.", json!({}))
        }
        (_, "add") => add(app, c, edit, args),
        (_, "update") => update(c, edit, args),
        _ => {
            let ids = store::ids(args);
            store::delete(c, &ids)?;
            done(format!("{} removed.", ids.len()), json!({ "removed": ids }))
        }
    }
}

fn edited(app: &App, name: &str, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let edit = edit_of(name)?;
    let act = edit.act_of(args)?;
    if act.asks && outside {
        return Err(tell(format!("`{}` works only in a conversation inside the app, where the user can approve it", act.name)));
    }
    if act.asks && edit.name == SAMPLE {
        app.drop_find();
    }
    app.write(|c| {
        if act.asks && given != Some(&json!(plan(app, c, edit, args, "en")?.stamp)) {
            return Err(tell(if given.is_some() {
                "What this would remove changed after the user approved it, so nothing was done. Call it again to show a new card."
            } else {
                "This needs the user's approval on a card in the app. Nothing was done."
            }));
        }
        let before = calc::short(&store::load(c)?);
        let mut out = change(app, c, edit, act, args)?;
        if [EDIT_NOTE, EDIT_FOUND, SETTINGS].contains(&edit.name) {
            return Ok(out);
        }
        out["result"]["estimate"] = json!({ "before": before, "after": calc::short(&store::load(c)?), "about": EXPECTED, "sample_records": sample::count(c)? });
        Ok(out)
    })
}

fn looked(app: &App, name: &str, takes: &Value, args: &Value) -> Rpc {
    if let Some((k, _)) = args.as_object().into_iter().flatten().find(|(k, _)| takes.get(k.as_str()).is_none()) {
        let takes: Vec<&str> = takes.as_object().into_iter().flatten().map(|(k, _)| k.as_str()).collect();
        return Err(tell(if takes.is_empty() { format!("{name} takes nothing, not `{k}`") } else { format!("{name} does not take `{k}`. It takes: {}", takes.join(", ")) }));
    }
    let say = Say { env: app.env() };
    if name == SIMULATE {
        return answers::simulated(app, &say, args);
    }
    let st = app.call("state", &Value::Null)?;
    match name {
        SUMMARY => answers::summary(&say, &st),
        INCOMES => answers::incomes(&say, &st, args),
        FAMILY => answers::family(&say, &st),
        SPENDINGS => answers::spendings(&say, &st, args),
        ANSWERS => answers::about_me(&st),
        NOTE => answers::note(&st),
        TODOS => answers::todos(&say, &st),
        _ => answers::check(&say, &st, args),
    }
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    match looks().iter().find(|l| l.0 == name) {
        Some((.., takes)) => looked(app, name, takes, args),
        None => edited(app, name, args, stamp, outside),
    }
    .map_err(plain)
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let make = || -> Rpc {
        let edit = edit_of(name)?;
        if !edit.act_of(args)?.asks {
            return Err(tell(format!("no card for {name}")));
        }
        let plan = plan(app, &app.db()?, edit, args, lang)?;
        let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
    };
    make().map_err(plain)
}
