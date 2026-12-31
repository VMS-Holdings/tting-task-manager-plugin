//! What an assistant can do here: the same data and actions as the screen, one pair of tools for each kind of thing. What cannot be
//! taken back shows a card first.
use crate::app::App;
use crate::fits::wrong;
use crate::rpc::{Fault, Out, Rpc, USER_ERROR};
use crate::store::{Change, DISH_MAX, NAME_MAX, NOTE_MAX, QTY_MAX};
use crate::{acts, aisles, answers, list};
use serde_json::{Map, Value, json};

pub const VIEW: &str = "grocery_list_view";
pub const PURCHASES: &str = "grocery_list_purchases";
pub const SUGGESTIONS: &str = "grocery_list_suggestions";
pub const AISLES: &str = "grocery_list_aisles";
pub const BOUGHT: &str = "grocery_list_bought";
pub const EDIT: &str = "grocery_list_edit";
pub const PURCHASE: &str = "grocery_list_edit_purchase";
pub const SUGGESTION: &str = "grocery_list_edit_suggestion";
pub const AISLE: &str = "grocery_list_edit_aisle";
pub const SAMPLE: &str = "grocery_list_sample";
/// The tools other plugins may call by name. They only read.
pub const GIVES: [&str; 1] = [BOUGHT];
const MOST: usize = 80;

pub struct Act {
    pub name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    /// A person approves it on a card.
    asks: bool,
    /// The methods of the screen it does the work of.
    covers: &'static [&'static str],
}

/// A tool that changes one kind of thing.
pub struct Edit {
    pub name: &'static str,
    does: &'static str,
    pub acts: &'static [Act],
}

pub static EDITS: [Edit; 5] = [
    Edit { name: EDIT, does: "Changes what is on the grocery list. It cannot order or pay for anything, and it keeps no prices.", acts: &[
        Act { name: "add", does: "Puts 1 to 80 things on the list. Without `aisle` the plugin finds one. A thing already on the list with the same note gets the quantities added up.", needs: &["items"], may: &[], asks: false, covers: &["add", "add.items"] },
        Act { name: "update", does: "Changes one thing to buy. `set` holds only the fields to change.", needs: &["id", "set"], may: &[], asks: false, covers: &["edit"] },
        Act { name: "move", does: "Puts several things in other aisles.", needs: &["moves"], may: &[], asks: false, covers: &["edit"] },
        Act { name: "buy", does: "Marks things as bought today. Give exactly one of: `ids`, `all`, or `items` with `name` and `qty`. A named thing that is not on the list is recorded as bought today.", needs: &[], may: &["ids", "all", "items"], asks: false, covers: &["buy"] },
        Act { name: "remove", does: "Takes things off the list without buying them.", needs: &["ids"], may: &[], asks: true, covers: &["remove"] },
    ] },
    Edit { name: PURCHASE, does: "Changes the bought things that grocery_list_purchases gives. A thing just bought is recorded with `buy` of grocery_list_edit.", acts: &[
        Act { name: "unbuy", does: "Puts bought things back on the list. Within 12 hours the purchase is taken back; later it is a new thing to buy and the record stays.", needs: &["ids"], may: &[], asks: false, covers: &["unbuy"] },
        Act { name: "hide", does: "Empties the list of bought things on the screen. The records stay and are still used to tell when to buy again.", needs: &[], may: &[], asks: false, covers: &["bought.hide"] },
        Act { name: "forget", does: "Deletes every record of buying one thing, for good.", needs: &["name"], may: &[], asks: true, covers: &["bought.forget"] },
    ] },
    Edit { name: SUGGESTION, does: "Answers what grocery_list_suggestions says about buying a thing again.", acts: &[
        Act { name: "later", does: "There is still some: not suggested for about a quarter of its usual gap.", needs: &["name"], may: &[], asks: false, covers: &["due.later"] },
        Act { name: "never", does: "Stops suggesting it.", needs: &["name"], may: &[], asks: false, covers: &["due.never"] },
        Act { name: "again", does: "Suggests it again when it is time, after `later` or `never`.", needs: &["name"], may: &[], asks: false, covers: &["due.again"] },
    ] },
    Edit { name: AISLE, does: "Changes the aisles the list is sorted by, which grocery_list_aisles gives.", acts: &[
        Act { name: "add", does: "Makes an aisle, last before `other`.", needs: &["name"], may: &[], asks: false, covers: &["aisles.add"] },
        Act { name: "rename", does: "Gives an aisle another name.", needs: &["aisle", "name"], may: &[], asks: false, covers: &["aisles.rename"] },
        Act { name: "order", does: "Puts the aisles in the order the person walks the store.", needs: &["aisles"], may: &[], asks: false, covers: &["aisles.order"] },
        Act { name: "delete", does: "Deletes one aisle. Its things move to another fitting one.", needs: &["aisle"], may: &[], asks: true, covers: &["aisles.delete"] },
        Act { name: "reset", does: "Brings back the first aisles with their names and order. Aisles the person made stay.", needs: &[], may: &[], asks: true, covers: &["aisles.reset"] },
    ] },
    Edit { name: SAMPLE, does: "The made-up things to look around with.", acts: &[
        Act { name: "load", does: "Fills an empty list with made-up things and puts a sample note in the text field.", needs: &[], may: &[], asks: false, covers: &["sample.load"] },
        Act { name: "clear", does: "Removes the made-up things. The person's own stay.", needs: &[], may: &[], asks: true, covers: &["sample.clear"] },
    ] },
];

/// Methods of the screen no tool does the work of.
const LEFT_OUT: [(&str, &str); 12] = [
    ("rev", "The screen and the widgets ask it every few seconds to see whether something changed."),
    ("undo", "Takes back what the person has just pressed, from a line that is at the bottom of the screen for ten seconds. The assistant puts things back with `unbuy`, `update`, `remove` and `again` of its tools."),
    ("draft.save", "Keeps what the person is writing in the box until they come back to it. grocery_list_view shows it."),
    ("sort", "Has a model split a note into things to buy. The assistant reads the note itself and calls `add` of grocery_list_edit."),
    ("cancel", "Stops that reading, or the search for aisles."),
    ("preview.save", "Keeps the corrections the person is typing in the rows read from their note. grocery_list_view shows the rows."),
    ("preview.line", "Turns a line of the note that was left out into such a row. The assistant adds the thing with `add` of grocery_list_edit."),
    ("preview.put", "Puts the rows on the list once the person has looked them over. The assistant adds things with `add` of grocery_list_edit."),
    ("preview.discard", "Closes those rows without putting them on the list."),
    ("suggest", "Completes the name the person is typing in the box."),
    ("goods", "Common things of a store to pick from by pressing. The assistant adds any thing by its name."),
    ("find", "Has a model find aisles for things without one. The assistant judges itself and calls `move` of grocery_list_edit."),
];

/// Every table: the tools that read it, the ones that change it, and why something is missing.
const DATA: [(&str, &[&str], &[&str], &str); 5] = [
    ("items", &[VIEW, PURCHASES, SUGGESTIONS, BOUGHT], &[EDIT, PURCHASE, SAMPLE], ""),
    ("things", &[PURCHASES, SUGGESTIONS], &[EDIT, SUGGESTION, SAMPLE], ""),
    ("aisles", &[AISLES], &[AISLE], ""),
    ("undo", &[], &[], "Copies of the rows of the last changes as they were before, only to take one back from the line at the bottom of the screen. The rows themselves are in `items` and `things`."),
    ("settings", &[VIEW], &[SAMPLE], "It holds no choice of the person: the text being written in the box with the rows read from it, the language and settings of the app, a counter of changes and the number of the last new aisle."),
];

/// An error for the assistant, in plain English.
pub fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

/// What a failure of the shared functions means, in words an assistant can act on.
fn plain(f: Fault) -> Fault {
    let text = match f.1.as_str() {
        "error.full" => "The list holds at most 300 things to buy. Nothing was changed.",
        "error.qty_long" => "A quantity would grow longer than 60 letters when added up. Nothing was changed. Use `update` to set a shorter `qty` first.",
        "error.nothing" => "There is nothing to put on the list. Every item needs a `name`.",
        "error.aisle_empty" => "The name of an aisle must be 1 to 20 letters.",
        "error.aisle_same" => "There is an aisle with this name already. Every aisle needs a name of its own.",
        "error.aisle_full" => "There can be at most 20 aisles. Nothing was changed.",
        "error.aisle_fixed" => "The aisle `other` cannot be renamed or deleted.",
        "error.aisles_changed" => "This does not match the aisles there are now. Read grocery_list_aisles and use exactly those ids.",
        "error.has_data" => "There are things on the list or purchases already, so the sample was not added.",
        "error.gone" => "There is nothing with this id or name. Read grocery_list_view for what is to buy and grocery_list_purchases for what was bought.",
        "error.storage" => "The data could not be saved on this computer. Nothing was changed.",
        _ => return f,
    };
    tell(text)
}

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

/// The arguments of the tools that change something.
fn props(tool: &str) -> Value {
    let text = |max: usize, what: &str| json!({ "type": "string", "maxLength": max, "description": what });
    let list_of = |of: Value, max: usize, what: &str| json!({ "type": "array", "items": of, "minItems": 1, "maxItems": max, "description": what });
    let mark = json!({ "type": "string", "enum": ["", "must", "maybe"], "description": "`must`: needed for sure. `maybe`: only if there is any or it is cheap. Empty: neither." });
    let aisle = json!({ "type": "string", "description": "The id of an aisle from grocery_list_aisles." });
    let qty = text(QTY_MAX, "As in a store: `2`, `500 g`, `1 bag`. Leave it out when unknown.");
    let note = text(NOTE_MAX, "A detail such as `low fat`.");
    let set = json!({ "name": text(NAME_MAX, "The new name."), "qty": qty, "note": note, "mark": mark, "aisle": aisle });
    let item = json!({ "name": text(NAME_MAX, "Only the name of the thing."), "qty": qty, "note": note, "mark": mark, "aisle": aisle,
        "dish": text(DISH_MAX, "The dish it is an ingredient of.") });
    let from = if tool == PURCHASE { PURCHASES } else { VIEW };
    json!({
        "items": list_of(schema(item, &["name"]), MOST, "For `buy` only `name` and `qty` count."),
        "id": { "type": "integer", "description": "Of one thing to buy, from grocery_list_view." },
        "set": schema(set, &[]),
        "moves": list_of(schema(json!({ "id": { "type": "integer", "description": "Of a thing to buy." }, "aisle": aisle }), &["id", "aisle"]), list::LIST_MAX, "Which thing goes to which aisle."),
        "ids": list_of(json!({ "type": "integer" }), list::LIST_MAX, &format!("Ids from {from}.")),
        "all": { "type": "boolean", "description": "`true`: everything on the list." },
        "name": if tool == AISLE { text(aisles::NAME_MAX, "Of the aisle.") } else { text(NAME_MAX, "Of a thing on the list or bought before.") },
        "aisle": aisle,
        "aisles": list_of(json!({ "type": "string" }), aisles::MOST, "The ids of all aisles in the new order. `other` is always last."),
    })
}

impl Edit {
    fn json(&self, outside: bool) -> Value {
        let acts: Vec<&Act> = self.acts.iter().filter(|a| !outside || !a.asks).collect();
        let ticks = |of: &[&str]| of.iter().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(", ");
        let line = |a: &&Act| {
            let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs {}.", ticks(a.needs)) };
            format!("- `{}`: {}{needs}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
        };
        let all = props(self.name);
        let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
        for k in acts.iter().flat_map(|a| a.needs.iter().chain(a.may)) {
            props.insert(k.to_string(), all[*k].clone());
        }
        let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
        let mut tool = json!({ "name": self.name, "description": format!("{}\n{}", self.does, acts.iter().map(line).collect::<Vec<_>>().join("\n")),
            "inputSchema": schema(Value::Object(props), &["action"]), "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() } });
        if !outside {
            let mut covers: Vec<&str> = acts.iter().flat_map(|a| a.covers).copied().collect();
            covers.dedup();
            tool["covers"] = json!(covers);
        }
        if !asking.is_empty() {
            tool["ask"] = json!(asking);
        }
        tool
    }

    /// The action a call names, once its arguments fit it.
    fn act_of(&self, args: &Value) -> Out<&'static Act> {
        let names = |of: Vec<&str>| of.join(", ");
        if let Some(name) = args["action"].as_str().filter(|n| self.acts.iter().all(|a| a.name != *n))
            && let Some(at) = EDITS.iter().find(|e| e.name != self.name && e.acts.iter().any(|a| a.name == name))
        {
            return Err(tell(format!("`{name}` is an action of {}. `action` must be one of: {}", at.name, names(self.acts.iter().map(|a| a.name).collect()))));
        }
        let act = self.acts.iter().find(|a| args["action"] == a.name).ok_or_else(|| tell(format!("`action` must be one of: {}", names(self.acts.iter().map(|a| a.name).collect()))))?;
        let takes: Vec<&str> = act.needs.iter().chain(act.may).copied().collect();
        if let Some(k) = args.as_object().into_iter().flat_map(Map::keys).find(|k| *k != "action" && !takes.contains(&k.as_str())) {
            let takes = if takes.is_empty() { "nothing else".into() } else { names(takes) };
            return Err(tell(format!("`{}` does not take `{k}`. It takes: {takes}", act.name)));
        }
        if let Some(k) = act.needs.iter().find(|k| args[**k].is_null()) {
            return Err(tell(format!("`{}` needs `{k}`", act.name)));
        }
        wrong(args, &self.json(false)["inputSchema"], "").map_or(Ok(act), |w| Err(tell(w)))
    }
}

fn edit_of(name: &str) -> Out<&'static Edit> {
    EDITS.iter().find(|e| e.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))
}

/// The tools that only read: name, the methods they cover, what they tell, and their arguments.
fn looks() -> [(&'static str, &'static [&'static str], &'static str, Value); 5] {
    let nothing = || schema(json!({}), &[]);
    [
        (VIEW, &["state"], "The things to buy: `to_buy` in the order of the aisles, each with the id and the name of its aisle, `copy` for the list as a text to send, and `sample` for how many rows of the plugin are made up. `writing`, when there, is what the user has in the box and not on the list yet: its text and the rows read from it, which the user looks over on the screen.", nothing()),
        (PURCHASES, &["state", "item"], "What was bought: the last 30 different things in `bought`, the latest first, without the ones cleared from the screen. With `name`, also everything about that one thing in `thing`: every day it was bought on, the usual gap in days (null before the third day), and whether it is on the list. Dates come only from here: never make one up. For everything bought in one month take grocery_list_bought.",
            schema(json!({ "name": { "type": "string", "maxLength": NAME_MAX, "description": "One thing to look up." } }), &[])),
        (SUGGESTIONS, &["state"], "What to buy again: `due` holds what has probably run out (`out`) or soon will (`soon`), with the usual gap in days and the days left, below zero when overdue. Only a thing bought on three days has a gap. `resting` holds what is not suggested before a day, `never` what is not suggested at all.", nothing()),
        (AISLES, &["state"], "The aisles of the user's store in the order they walk it, with how many things to buy are in each.", nothing()),
        (BOUGHT, &[], "Everything bought in one calendar month, in the order it was bought, always without the made-up samples. `rows`: `name`, `date`, and `id`, which names the thing and the day and is not an id for grocery_list_edit_purchase. It has no prices or quantities. For what to buy take grocery_list_view, for what runs out grocery_list_suggestions, for all days one thing was bought on grocery_list_purchases.",
            schema(json!({ "month": { "type": "string", "description": "YYYY-MM." } }), &["month"])),
    ]
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let look = |(name, covers, about, takes)| {
        let mut tool = json!({ "name": name, "annotations": { "readOnlyHint": true }, "description": about, "inputSchema": takes });
        if !outside {
            tool["covers"] = json!(covers);
        }
        tool
    };
    looks().into_iter().map(look).chain(EDITS.iter().map(|e| e.json(outside))).collect()
}

/// What the app is told about the tools besides the list of them.
pub fn contract() -> Value {
    let asks: Vec<&str> = EDITS.iter().flat_map(|e| e.acts).filter(|a| a.asks).flat_map(|a| a.covers).copied().collect();
    let data: Map<String, Value> = DATA.iter().map(|(table, reads, changes, why)| (table.to_string(), json!({ "reads": reads, "changes": changes, "why": why }))).collect();
    json!({ "asks": asks, "left_out": Map::from_iter(LEFT_OUT.map(|(m, why)| (m.to_string(), json!(why)))), "data": data })
}

/// The arguments without the ones that are null, which is how some assistants leave one out.
fn given(args: &Value) -> Out<Value> {
    match args {
        Value::Null => Ok(json!({})),
        Value::Object(o) => Ok(o.iter().filter(|(_, v)| !v.is_null()).map(|(k, v)| (k.clone(), v.clone())).collect::<Map<_, _>>().into()),
        _ => Err(tell("The arguments must be an object")),
    }
}

fn run(ch: &mut Change, edit: &Edit, act: &Act, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    if act.asks && outside {
        return Err(tell(format!("`{}` works only in a conversation inside the app, where the user can approve it", act.name)));
    }
    let plan = acts::plan(ch.x, edit.name, act.name, args, &ch.x.e.lang)?;
    if act.asks && stamp != Some(&json!(plan.stamp)) {
        return Err(tell(if stamp.is_some_and(|g| !g.is_null()) {
            "What this would change is no longer what the user approved, so nothing was done. Call it again to show a new card."
        } else {
            "This needs the user's approval on a card in the app. Nothing was done."
        }));
    }
    (plan.work)(ch)
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    let work = || {
        let args = given(args)?;
        if let Some(look) = looks().into_iter().find(|l| l.0 == name) {
            return wrong(&args, &look.3, "").map_or_else(|| app.read(|x| answers::of(x, name, &args)), |w| Err(tell(w)));
        }
        let edit = edit_of(name)?;
        let act = edit.act_of(&args)?;
        app.change(|ch| run(ch, edit, act, &args, stamp, outside))
    };
    work().map_err(plain)
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let make = || {
        let (edit, args) = (edit_of(name)?, given(args)?);
        let act = edit.act_of(&args)?;
        app.read(|x| {
            let plan = acts::plan(x, edit.name, act.name, &args, lang)?;
            let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
            Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
        })
    };
    make().map_err(plain)
}
