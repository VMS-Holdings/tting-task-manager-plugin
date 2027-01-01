//! The tools as the assistant is told of them: what each takes, which methods of the screen it covers, and which tables it reaches.
//! What they do is in `tools`.
use crate::book::{LEAVES, WORKS};
use crate::rpc::{Fault, Out, USER_ERROR, s};
use serde_json::{Map, Value, json};

pub const PEOPLE: &str = "hr_records_people";
pub const PERSON: &str = "hr_records_person";
pub const CHART: &str = "hr_records_chart";
pub const ORG: &str = "hr_records_org";
pub const MOVES: &str = "hr_records_moves";
pub const TODO: &str = "hr_records_todo";
pub const SETTINGS: &str = "hr_records_settings";
pub const NOTICE: &str = "hr_records_notice";
pub const SAVED_NOTICE: &str = "hr_records_saved_notice";
pub const STAFF: &str = "hr_records_own_staff";
pub const REGISTER: &str = "hr_records_register";
pub const EDIT_MOVES: &str = "hr_records_edit_moves";
pub const EDIT_PEOPLE: &str = "hr_records_edit_people";
pub const EDIT_ORGS: &str = "hr_records_edit_orgs";
pub const EDIT_NOTICES: &str = "hr_records_edit_notices";
pub const EDIT_SETTINGS: &str = "hr_records_edit_settings";
pub const SAMPLE: &str = "hr_records_sample";
/// The tools other plugins may call by name. They only read.
pub const GIVES: [&str; 1] = [STAFF];
/// Rows in one answer, and moves in one call.
pub const MOST: usize = 200;
/// What only a move changes.
pub const SET: [&str; 6] = ["org", "lead", "post", "rank", "job", "work"];
pub const INFO: [&str; 5] = ["number", "email", "phone", "probation", "contract"];

/// A tool that changes nothing.
struct Read {
    name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    props: fn() -> Value,
    /// The methods of the screen it does the work of.
    covers: &'static [&'static str],
}

/// A tool that changes one kind of thing, one of `acts` at a time.
pub struct Edit {
    pub name: &'static str,
    does: &'static str,
    acts: &'static [Act],
}

pub struct Act {
    pub name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    pub may: &'static [&'static str],
    /// A person approves it on a card.
    pub asks: bool,
    /// The methods of the screen it does the work of. Where it asks, a person is asked when the assistant uses the screen as well.
    covers: &'static [&'static str],
    /// Covered too, without asking there: the screen saves it at every pause in the typing.
    seen: &'static [&'static str],
}

const ACT: Act = Act { name: "", does: "", needs: &[], may: &[], asks: false, covers: &[], seen: &[] };

const READS: &[Read] = &[
    Read {
        name: PEOPLE,
        does: "The employee list as of a day, 200 at a time, with counts by status. Without `status`, everyone but those who left or have not joined yet.",
        needs: &[],
        props: || json!({
            "date": on_day(), "status": { "type": "array", "items": { "type": "string", "enum": ["planned", "active", "probation", "leave", "left"] } }, "org": org_at(", with those under it"),
            "find": text("Part of a name, number or email."), "post": { "type": "string" }, "rank": { "type": "string" }, "job": { "type": "string" }, "work": { "type": "string", "enum": WORKS },
            "contacts": { "type": "boolean", "description": "Also email and phone. Only when the user needs them." }, "offset": offset(),
        }),
        covers: &["state"],
    },
    Read {
        name: PERSON,
        does: "One employee: details, values now, and every move from joining to what is planned, with the ids of the moves.",
        needs: &["person"],
        props: || json!({ "person": prop("person"), "memo": { "type": "boolean", "description": "Also the memo, reasons for leaving and details of notes. Only when the user asks for them." } }),
        covers: &["person.view", "person.at"],
    },
    Read {
        name: CHART,
        does: "The org chart as of a day: orgs from the top down with their ids, lead and headcount (`direct` in the org itself, `total` with those under it). On another day than today also who is there and not today (`came`), and the other way around (`gone`).",
        needs: &[],
        props: || json!({ "date": on_day(), "org": org_at(" to start from") }),
        covers: &["state"],
    },
    Read {
        name: ORG,
        does: "One org as of a day: what it does, its employees, shares of jobs and ranks, headcount of the last six months and what comes in 30 days.",
        needs: &["org"],
        props: || json!({ "org": org_at(""), "date": on_day() }),
        covers: &["org.view"],
    },
    Read {
        name: MOVES,
        does: "Moves that were registered, with their ids, 200 at a time, the latest first. Without `from`, those of the last 12 months and all that is planned.",
        needs: &[],
        props: || json!({
            "state": { "type": "string", "enum": ["live", "planned", "done", "canceled"], "description": "`live` (default): all but the canceled." }, "kind": { "type": "string", "enum": ["hire", "change", "leave", "return", "exit", "note"] },
            "label": { "type": "string" }, "org": org_at(" before or after the move, with those under it"), "from": text("YYYY-MM-DD"), "to": text("YYYY-MM-DD"), "person": prop("person"), "offset": offset(),
        }),
        covers: &["moves"],
    },
    Read {
        name: TODO,
        does: "What needs attention: orgs without a lead, employees without an org, probations and contracts that end. And what comes in the next 30 days.",
        needs: &[],
        props: || json!({}),
        covers: &["state", "counts"],
    },
    Read {
        name: SETTINGS,
        does: "Name of the company and how employee numbers are given. Changed by `set_settings` of hr_records_edit_settings.",
        needs: &[],
        props: || json!({}),
        covers: &["state"],
    },
    Read {
        name: NOTICE,
        does: "Writes a notice about moves for everyone at the company: a title, words around it, and a table of before and after. Nothing is sent or saved. With `batch`, moves that show personal matters (leaves, returns, notes, type of employment) stay out and are listed in `left_out`. With `ids`, exactly those are in it. At most 100 moves.",
        needs: &[],
        props: || json!({ "batch": prop("batch"), "ids": notice_ids("Ids of moves: `h12`, `m34`."), "tone": tone() }),
        covers: &["notice.open", "notice.write", "notice.plain"],
    },
    Read {
        name: SAVED_NOTICE,
        does: "The words of the notice that is kept with a batch: title, the text before and after the table, and the ids of the moves in the table. `saved` is false while nobody has written one. `out_of_date`: a move in it was corrected or taken back since.",
        needs: &["batch"],
        props: || json!({ "batch": prop("batch") }),
        covers: &["notice.open"],
    },
    Read {
        name: STAFF,
        does: "Every employee at once, also those who left or have not joined yet, without the made-up sample: what another plugin takes its people from. Only id, name, `dept` (the org they are in today, or were on their last day), `joined` and `left` (the last day of work, also a planned one). To answer the user, for another day, or for status, posts and contacts, use hr_records_people.",
        needs: &[],
        props: || json!({}),
        covers: &[],
    },
];

pub const EDITS: &[Edit] = &[
    Edit {
        name: EDIT_MOVES,
        does: "Corrects or takes back moves that are registered.",
        acts: &[
            Act {
                name: "edit_move",
                does: "Corrects one move: only what is given changes. The values and first day of joining are the move `h<employee id>`. A return that follows from the last day of a leave is changed by `until` of that leave. The employee and the kind cannot change.",
                needs: &["move"],
                may: &["date", "org", "lead", "post", "rank", "job", "work", "leave", "until", "reason", "title", "body", "labels", "unset"],
                asks: true,
                covers: &["move.edit"],
                ..ACT
            },
            Act { name: "edit_batch", does: "Corrects the title or the note of moves that were registered together.", needs: &["batch"], may: &["title", "note"], asks: true, covers: &["batch.edit"], ..ACT },
            Act {
                name: "cancel",
                does: "Takes back moves by `ids`, or all of a `batch` with the employees, orgs and details it brought. Everything is computed again as if they had never been. Taking back a joining deletes the employee.",
                may: &["ids", "batch"],
                asks: true,
                covers: &["cancel"],
                ..ACT
            },
        ],
    },
    Edit {
        name: EDIT_PEOPLE,
        does: "Corrects the details of employees. Org, lead, post, rank, job and type of employment of an employee change only by a move{move}",
        acts: &[
            Act { name: "fill_person", does: "Fills in details of an employee that are still empty.", needs: &["person"], may: &["number", "email", "phone", "probation", "contract", "memo"], covers: &["person.edit"], ..ACT },
            Act {
                name: "change_person",
                does: "Changes details of an employee, or empties them with an empty text.",
                needs: &["person"],
                may: &["name", "number", "joined", "email", "phone", "probation", "contract", "memo"],
                asks: true,
                covers: &["person.edit"],
                ..ACT
            },
            Act {
                name: "delete_person",
                does: "Deletes an employee who was put in by mistake, with all moves, for good. For someone who left, register an `exit` instead.",
                needs: &["person"],
                asks: true,
                covers: &["person.delete"],
                ..ACT
            },
        ],
    },
    Edit {
        name: EDIT_ORGS,
        does: "Makes, corrects or deletes orgs.",
        acts: &[
            Act {
                name: "save_org",
                does: "Without `org`, makes an org (needs `name`; under the company unless `parent`). With `org`, corrects that org or its place among its siblings. To stop using an org set `ends`, its last day. A new name or parent also shows on past dates.",
                may: &["org", "name", "parent", "about", "starts", "ends", "shift"],
                covers: &["org.add", "org.edit", "org.shift"],
                ..ACT
            },
            Act { name: "delete_org", does: "Deletes an org that nobody was ever in and that has no orgs under it. Otherwise set `ends` with `save_org`.", needs: &["org"], asks: true, covers: &["org.delete"], ..ACT },
        ],
    },
    Edit {
        name: EDIT_NOTICES,
        does: "Changes the notice that is kept with a batch.",
        acts: &[Act {
            name: "save_notice",
            does: "Keeps the words of a notice with its batch, over the ones before. Only what is given changes. Nothing is sent.",
            needs: &["batch"],
            may: &["title", "open", "close", "ids", "tone"],
            asks: true,
            seen: &["notice.save"],
            ..ACT
        }],
    },
    Edit {
        name: EDIT_SETTINGS,
        does: "Changes the settings.",
        acts: &[Act { name: "set_settings", does: "Changes the name of the company, whether new employees get a number, and the letters before the number.", may: &["company", "auto", "prefix"], asks: true, covers: &["settings.set"], ..ACT }],
    },
    Edit {
        name: SAMPLE,
        does: "The made-up company to look around with.",
        acts: &[
            Act { name: "load_sample", does: "Fills an empty plugin with a made-up company of 14 to look around, and gives a memo to try.", covers: &["sample.load"], ..ACT },
            Act { name: "clear_sample", does: "Removes everything made up. The user's own stays.", asks: true, covers: &["sample.clear"], ..ACT },
        ],
    },
];

const LISTED: &str = "It is a list the person is still looking over, read from a text of theirs. The assistant is given such a text in the conversation, reads it itself and puts in what is decided with hr_records_register, which shows every line on a card.";

/// Methods no tool does the work of.
const LEFT_OUT: &[(&str, &str)] = &[
    ("rev", "The screen asks it every two seconds to see whether something changed."),
    ("input.save", "Keeps the text the person is writing in the box to paste into."),
    ("read", "Has the text or the file in the box read into the list of changes to look over. {listed}"),
    ("read.stop", "Stops that reading."),
    ("file.read", "Takes in a file the person dropped on the screen, to be read into the same list. {listed}"),
    ("table.map", "Tells which column of a pasted table is what. {listed}"),
    ("table.drop", "Gives up a pasted table whose columns are not known. {listed}"),
    ("draft.get", "Shows the changes that are not registered yet, each with the sentence it was read from. {listed} hr_records_todo tells how many wait."),
    ("draft.add", "Puts a change the person fills in by hand on that list. {listed}"),
    ("draft.row", "Corrects a line of that list. {listed}"),
    ("draft.rows", "Corrects or chooses several lines of that list. {listed}"),
    ("draft.remove", "Takes lines out of that list. {listed}"),
    ("draft.head", "Writes the title and the note of that list. {listed}"),
    ("draft.who", "Tells who a name on that list is. {listed}"),
    ("draft.org", "Tells which org a name on that list is. {listed}"),
    ("draft.new_org", "Names an org that list will make. {listed}"),
    ("draft.clear", "Throws that list away. {listed}"),
    ("draft.commit", "Registers that list, once the person has looked it over on the screen. {listed}"),
    ("export", "Writes a file for the app to ask where to save it. The assistant reads the same rows with hr_records_people and hr_records_moves."),
];
/// Of those, what a person must allow: it throws work away, registers many moves at once, or puts personal data in a file.
const LEFT_OUT_ASKS: &[&str] = &["draft.clear", "draft.commit", "draft.remove", "export"];

/// One table of the storage. `why` says what no tool reads or changes.
struct Table {
    name: &'static str,
    reads: &'static [&'static str],
    changes: &'static [&'static str],
    why: &'static str,
}

const QUOTES: &str = "The sentence of a pasted text a row was read from is not given: it is out of somebody's message.";

const DATA: &[Table] = &[
    Table { name: "settings", reads: &[SETTINGS, TODO], changes: &[EDIT_SETTINGS, SAMPLE], why: "It also holds the text a person pasted and the list they are still looking over. Of that the assistant is told only how many changes wait: nobody has checked them yet." },
    Table { name: "orgs", reads: &[CHART, ORG], changes: &[EDIT_ORGS, EDIT_MOVES, EDIT_SETTINGS, SAMPLE], why: "" },
    Table { name: "batches", reads: &[MOVES, SAVED_NOTICE], changes: &[REGISTER, EDIT_MOVES, EDIT_NOTICES, SAMPLE], why: "" },
    Table { name: "people", reads: &[PEOPLE, PERSON, STAFF], changes: &[REGISTER, EDIT_PEOPLE, EDIT_MOVES, SAMPLE], why: QUOTES },
    Table { name: "moves", reads: &[MOVES, PERSON, TODO, NOTICE], changes: &[REGISTER, EDIT_MOVES, EDIT_PEOPLE, SAMPLE], why: QUOTES },
];

/// An error for the assistant, in plain English.
pub fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

// ---------- schemas ----------

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn on_day() -> Value {
    text("YYYY-MM-DD. Any day, past or future. Today when left out.")
}

fn org_at(about: &str) -> Value {
    json!({ "type": ["integer", "string"], "description": format!("Id, name or path of an org{about}.") })
}

fn offset() -> Value {
    json!({ "type": "integer", "minimum": 0, "description": "Where to go on, from `next_offset`." })
}

fn tone() -> Value {
    json!({ "type": "string", "enum": ["polite", "light"] })
}

fn notice_ids(about: &str) -> Value {
    json!({ "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": crate::notice::MOST, "description": about })
}

fn prop(k: &str) -> Value {
    let text = |about: &str| json!({ "type": "string", "description": about });
    let day = |about: &str| json!({ "type": ["string", "null"], "description": format!("YYYY-MM-DD. {about}") });
    let who = |about: &str| json!({ "type": ["integer", "string"], "description": about });
    match k {
        "person" => who("Id or name of an employee."),
        "org" => json!({ "type": ["integer", "string", "null"], "description": "Id, name or path (`Product > Dev`) of an org. In a move, the org the person will be in, null for none." }),
        "parent" => who("Id, name or path of the org above."),
        "lead" => json!({ "type": "boolean", "description": "Heads the org." }),
        "post" => text("The seat, such as Team Lead."),
        "rank" => text("The grade, such as Senior."),
        "job" => text("The work done, such as backend development."),
        "work" => json!({ "type": "string", "enum": WORKS, "description": "Type of employment." }),
        "leave" => json!({ "type": "string", "enum": LEAVES, "description": "Kind of leave." }),
        "until" => day("Last day of the leave. Without it the leave goes on until a `return`."),
        "date" => json!({ "type": "string", "description": "YYYY-MM-DD. The day it takes effect: the first day for `hire`, `leave` and `return`, the last day of work for `exit`." }),
        "joined" => json!({ "type": "string", "description": "YYYY-MM-DD. First day of work." }),
        "probation" => day("Last day of probation. null for none."),
        "contract" => day("Last day of the contract. null for none."),
        "starts" => day("First day the org is used. null for always."),
        "ends" => day("Last day the org is used. null for no end."),
        "reason" => text("Why the person leaves. Only for `exit`."),
        "title" => text("Of a batch: its title. Of a `note` move: its name, such as an award."),
        "body" => text("Details of a `note` move."),
        "labels" => json!({ "type": "array", "items": { "type": "string", "maxLength": 20 }, "maxItems": 10, "description": "Such as promotion or transfer." }),
        "unset" => json!({ "type": "array", "items": { "type": "string", "enum": SET }, "description": "Values this change should no longer touch." }),
        "move" => text("Id of a move: `h12` or `m34`, from hr_records_moves or hr_records_person."),
        "ids" => json!({ "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": MOST, "description": "Ids of moves: `h12`, `m34`." }),
        "batch" => json!({ "type": "integer", "description": "Id of moves registered together, from hr_records_moves." }),
        "shift" => json!({ "type": "integer", "enum": [-1, 1], "description": "One place up or down among the orgs with the same parent." }),
        "auto" => json!({ "type": "boolean", "description": "Give new employees a number." }),
        "prefix" => text("Up to 10 letters and digits before the number. Empty for none."),
        "number" => text("Employee number."),
        "name" => text("Name of the employee or the org."),
        "note" => text("Note of a batch."),
        "company" => text("Name of the company, which is also the top org. Empty for the usual one."),
        "about" => text("What the org does. Empty for none."),
        "open" => text("The words before the table. Empty for none."),
        "close" => text("The words after the table. Empty for none."),
        "tone" => tone(),
        "memo" => text("Free notes about the employee."),
        _ => json!({ "type": "string" }),
    }
}

/// The same argument is told otherwise where it is about something else.
fn prop_of(tool: &str, k: &str) -> Value {
    match (tool, k) {
        (EDIT_NOTICES, "title") => text("Title of the notice."),
        (EDIT_NOTICES, "ids") => notice_ids("Ids of the moves of the batch that are in the table. Those already in it when left out."),
        (EDIT_ORGS, "org") => org_at(""),
        _ => prop(k),
    }
}

fn props(keys: &[&str]) -> Map<String, Value> {
    keys.iter().map(|k| (k.to_string(), prop(k))).collect()
}

fn register_tool() -> Value {
    let mut one = props(&["person", "name", "date", "org", "lead", "post", "rank", "job", "work", "leave", "until", "reason", "title", "body", "labels", "number", "email", "phone", "probation", "contract"]);
    one.insert("kind".into(), json!({ "type": "string", "enum": ["hire", "change", "leave", "return", "exit", "note"] }));
    one.insert("name".into(), json!({ "type": "string", "description": "Name of the new employee. Only for `hire`." }));
    one.insert("person".into(), json!({ "type": ["integer", "string"], "description": "Id or name of an employee, or the name of someone hired in the same call. Not for `hire`." }));
    let moves = json!({ "type": "array", "minItems": 1, "maxItems": MOST, "items": schema(Value::Object(one), &["kind", "date"]) });
    let what = "Registers personnel moves: joining, changes, leaves, returns, leaving and notes such as awards. The employee list and the org chart follow from the moves on their dates, past or future. The user sees every line on a card and approves it. All are saved, or none.
Read the user's memo or list yourself and give only what is decided. Orgs must be there already: make them first with `save_org` of hr_records_edit_orgs.
- `hire`: needs `name`. May have org, lead, post, rank, job, work and the details number, email, phone, probation, contract. The number is given by itself when left out.
- `change`: only the values that change. Moving to another org ends the lead and the post of the old one unless you give them.
- `leave`: `leave` and, when known, `until`. `return`: only for a leave without a last day, or to come back earlier. `exit`: `date` is the last day of work. `note`: needs `title`.
Several values of one person on the same day are one move. An org has one lead at a time: when someone takes over, also register a change of the old lead with `lead` false and `post` empty.";
    json!({ "name": REGISTER, "description": what, "ask": true, "annotations": { "readOnlyHint": false, "destructiveHint": false }, "covers": [],
        "inputSchema": schema(json!({ "title": { "type": "string", "maxLength": 80, "description": "What these moves are together." }, "note": { "type": "string", "maxLength": 500 },
            "labels": { "type": "array", "items": { "type": "string", "maxLength": 20 }, "maxItems": 10, "description": "Put on every move." }, "moves": moves }), &["title", "moves"]) })
}

// ---------- what the app is told ----------

impl Read {
    fn json(&self) -> Value {
        json!({ "name": self.name, "description": self.does, "inputSchema": schema((self.props)(), self.needs), "annotations": { "readOnlyHint": true }, "covers": self.covers })
    }
}

impl Act {
    fn line(&self) -> String {
        let named = |says: &str, all: &[&str]| if all.is_empty() { String::new() } else { format!(" {says} `{}`.", all.join("`, `")) };
        format!("- `{}`: {}{}{}{}", self.name, self.does, named("Needs", self.needs), named("May have", self.may), if self.asks { " The user approves it on a card." } else { "" })
    }
}

impl Edit {
    /// None where nothing is left to do: outside the app no card can be shown.
    fn json(&self, outside: bool) -> Option<Value> {
        let acts: Vec<&Act> = self.acts.iter().filter(|a| !outside || !a.asks).collect();
        if acts.is_empty() {
            return None;
        }
        let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
        for k in acts.iter().flat_map(|a| a.needs.iter().chain(a.may)) {
            props.insert(k.to_string(), prop_of(self.name, k));
        }
        let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
        // Outside the app moves cannot be registered at all.
        let does = self.does.replace("{move}", if outside { ", which is registered inside the app." } else { ": use hr_records_register." });
        let lines: Vec<String> = acts.iter().map(|a| a.line()).collect();
        let mut edit = json!({ "name": self.name, "description": format!("{does}\n{}", lines.join("\n")), "inputSchema": schema(Value::Object(props), &["action"]),
            "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() }, "covers": sorted(acts.iter().flat_map(|a| a.covers.iter().chain(a.seen)).copied()) });
        if !asking.is_empty() {
            edit["ask"] = json!(asking);
        }
        Some(edit)
    }

    /// The action asked for, with everything it needs and nothing it does not take.
    pub fn act(&self, args: &Value, outside: bool) -> Out<&'static Act> {
        let name = s(args, "action");
        let Some(act) = self.acts.iter().find(|a| a.name == name) else {
            return Err(tell(format!("`action` of {} must be one of: {}", self.name, self.acts.iter().map(|a| a.name).collect::<Vec<_>>().join(", "))));
        };
        if outside && act.asks {
            return Err(tell(format!("`{name}` works only in a conversation inside the app, where the user can approve it")));
        }
        let mut props = Map::from_iter([("action".to_string(), text(""))]);
        for k in act.needs.iter().chain(act.may) {
            props.insert(k.to_string(), prop_of(self.name, k));
        }
        if let Some(k) = SET.iter().find(|k| self.name == EDIT_PEOPLE && !args[**k].is_null()) {
            return Err(tell(format!("`{name}` does not take `{k}`: it changes only by a move, with {REGISTER}")));
        }
        fits(&schema(Value::Object(props), act.needs), args, "", &format!("`{name}`"))?;
        match act.needs.iter().find(|k| args[**k].is_null() || args[**k].as_str().is_some_and(|v| v.trim().is_empty())) {
            Some(k) => Err(tell(format!("`{name}` needs `{k}`"))),
            None => Ok(act),
        }
    }
}

fn sorted<'a>(all: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    let mut all: Vec<&str> = all.collect();
    all.sort_unstable();
    all.dedup();
    all
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let mut all: Vec<Value> = READS.iter().map(Read::json).chain((!outside).then(register_tool)).chain(EDITS.iter().filter_map(|e| e.json(outside))).collect();
    if outside {
        all.iter_mut().filter_map(Value::as_object_mut).for_each(|t| drop(t.remove("covers")));
    }
    all
}

/// The part of the answer to `activate` that says what the assistant can do, and what a person must allow first.
pub fn all() -> Value {
    let asks = sorted(EDITS.iter().flat_map(|e| e.acts).filter(|a| a.asks).flat_map(|a| a.covers).chain(LEFT_OUT_ASKS).copied());
    let left_out: Map<String, Value> = LEFT_OUT.iter().map(|(m, why)| (m.to_string(), json!(why.replace("{listed}", LISTED)))).collect();
    let data: Map<String, Value> = DATA.iter().map(|t| (t.name.to_string(), json!({ "reads": t.reads, "changes": t.changes, "why": t.why }))).collect();
    json!({ "tools": list(false), "asks": asks, "left_out": left_out, "data": data })
}

// ---------- what a call may hold ----------

/// Some assistants send every argument there is, with null for those they do not mean. It stays only where the schema gives it a meaning.
fn meant(of: &Value, v: &Value) -> Value {
    let gives = |of: &Value| of["type"].as_array().is_some_and(|t| t.iter().any(|t| t == "null"));
    match v {
        Value::Object(o) => o.iter().map(|(k, v)| (k, &of["properties"][k], v)).filter(|(_, p, v)| !v.is_null() || gives(p)).map(|(k, p, v)| (k.clone(), meant(p, v))).collect::<Map<_, _>>().into(),
        Value::Array(a) => a.iter().map(|v| meant(&of["items"], v)).collect(),
        other => other.clone(),
    }
}

pub fn meant_for(name: &str, args: &Value) -> Value {
    let tool = list(false).into_iter().find(|t| t["name"] == name).unwrap_or_default();
    let mut args = if args.is_null() { json!({}) } else { meant(&tool["inputSchema"], args) };
    // Null has a meaning only for the action that takes it.
    let act = EDITS.iter().filter(|e| e.name == name).flat_map(|e| e.acts).find(|a| args["action"] == a.name);
    if let Some((act, args)) = act.zip(args.as_object_mut()) {
        args.retain(|k, v| !v.is_null() || act.needs.iter().chain(act.may).any(|n| n == k));
    }
    args
}

pub fn reads(name: &str) -> bool {
    READS.iter().any(|r| r.name == name)
}

/// Refuses what a tool does not take.
pub fn may_read(name: &str, args: &Value) -> Out<()> {
    let tool = READS.iter().find(|r| r.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
    fits(&schema((tool.props)(), tool.needs), args, "", name)
}

pub fn may_register(args: &Value) -> Out<()> {
    fits(&register_tool()["inputSchema"], args, "", REGISTER)
}

/// Refuses what the schema does not take: an argument nobody reads would look as if it had been followed.
/// `at` is where `v` stands in the call, and empty for the call itself.
fn fits(of: &Value, v: &Value, at: &str, call: &str) -> Out<()> {
    let here = if at.is_empty() { call.to_string() } else { format!("`{at}`") };
    let no = |why: String| Err(tell(format!("{here} {why}. Nothing was done.")));
    let is = |kind: &str| match kind {
        "integer" => v.is_i64(),
        "number" => v.is_number(),
        "string" => v.is_string(),
        "boolean" => v.is_boolean(),
        "array" => v.is_array(),
        "object" => v.is_object(),
        "null" => v.is_null(),
        _ => false,
    };
    let kinds: Vec<&str> = of["type"].as_str().into_iter().chain(of["type"].as_array().into_iter().flatten().filter_map(Value::as_str)).collect();
    if !kinds.iter().any(|k| is(k)) {
        return no(format!("must be of type {}", kinds.join(" or ")));
    }
    if let Some(all) = of["enum"].as_array().filter(|all| !all.contains(v)) {
        return no(format!("must be one of: {}", all.iter().map(|v| v.as_str().map_or_else(|| v.to_string(), String::from)).collect::<Vec<_>>().join(", ")));
    }
    if let Some(n) = v.as_i64() {
        let (least, most) = (of["minimum"].as_i64().unwrap_or(i64::MIN), of["maximum"].as_i64().unwrap_or(i64::MAX));
        if !(least..=most).contains(&n) {
            return no(if most == i64::MAX { format!("must be {least} or more") } else { format!("must be from {least} to {most}") });
        }
    }
    if let Some(list) = v.as_array() {
        let (least, most) = (of["minItems"].as_u64().unwrap_or(0) as usize, of["maxItems"].as_u64().map_or(usize::MAX, |n| n as usize));
        if !(least..=most).contains(&list.len()) {
            return no(format!("must hold {least} to {most}"));
        }
        for (n, one) in list.iter().enumerate() {
            fits(&of["items"], one, &format!("{at}[{n}]"), call)?;
        }
    }
    let Some(given) = v.as_object() else { return Ok(()) };
    for (k, one) in given {
        match of["properties"].get(k) {
            Some(p) => fits(p, one, &if at.is_empty() { k.clone() } else { format!("{at}.{k}") }, call)?,
            None => return no(format!("does not take `{k}`")),
        }
    }
    match of["required"].as_array().into_iter().flatten().filter_map(Value::as_str).find(|k| v.get(*k).is_none()) {
        Some(k) => no(format!("needs `{k}`")),
        None => Ok(()),
    }
}

