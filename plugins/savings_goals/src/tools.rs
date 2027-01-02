//! What an assistant can do here: the same data and actions as the screen. What cannot be taken back shows a card first. The card
//! and the work are one plan, made again when it runs: when what it would touch is no longer what the card showed, nothing happens.
use crate::acts;
use crate::amount::{CURRENCIES, Money};
use crate::app::App;
use crate::cal::Month;
use crate::goals::{Book, Goal, KINDS, MOST, name_key};
use crate::ledger::{self, Asked, Place};
use crate::order::{Mode, Order, Step};
use crate::rpc::{Fault, Out, Rpc, USER_ERROR, user};
use crate::text::Texts;
use crate::{replan, sample, split};
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

const OVERVIEW: &str = "savings_goals_overview";
const HISTORY: &str = "savings_goals_history";
const PLAN: &str = "savings_goals_plan";
const UNDO: &str = "savings_goals_undo";
pub const EDIT: &str = "savings_goals_edit";
pub const MONEY: &str = "savings_goals_edit_money";
pub const SETTINGS: &str = "savings_goals_settings";
pub const SAMPLE: &str = "savings_goals_sample";
const ADD_MOST: usize = 20;
const HISTORY_MOST: usize = 100;
/// Goals or movements named on a card.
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
    does: &'static str,
    acts: &'static [Act],
}

static EDITS: [Edit; 4] = [
    Edit { name: EDIT, does: "Changes savings goals. Look at savings_goals_overview first. Amounts are in the usual notation of the currency.", acts: &[
        may(act("add", "Adds 1 to 20 goals, all or none. Each needs `name` and `target`. A goal whose name is there already stops it unless `allow_duplicate` is true.", &["goals"], &["goals.add"]), &["allow_duplicate"]),
        act("update", "Changes 1 to 50 goals, all or none. Each needs `id` and only the fields to change. Also pauses a goal for this month (`paused`) and changes its place among goals due in the same month (`move`). Returns the values before.", &["goals"], &["goal.save", "goal.pause", "goal.shift", "replan.save"]),
        act("end", "Ends a goal that is finished or given up. What it holds goes back to unassigned.", &["id"], &["goal.end"]),
        act("reopen", "Brings an ended goal back, holding nothing.", &["id"], &["goal.reopen"]),
        asks(may(act("delete", "Removes 1 to 50 goals for good. `keep_money` (default true) moves what they hold to unassigned; false removes that money too. For a goal that is finished use `end`.", &["ids"], &["goal.delete"]), &["keep_money"])),
    ] },
    Edit { name: MONEY, does: "Moves the money of the plan, which savings_goals_history keeps as records. This only writes down what money is for: no bank money moves. Amounts are in the usual notation of the currency.", acts: &[
        act("move", "Moves money, all or none and in the given order. New money is `outside` to `unassigned`; putting it in a goal is `unassigned` to the goal id; money that was spent is the goal id to `outside`.", &["transfers"], &["split.save", "money.move", "money.spend", "money.out"]),
        asks(act("cancel", "Takes one record of savings_goals_history out, as if that money had never moved.", &["record"], &["record.cancel"])),
    ] },
    Edit { name: SETTINGS, does: "The user's choices for the whole plan. savings_goals_overview tells what they are now.", acts: &[
        act("set_capacity", "Sets what the user can save in a month. `amount` null clears it.", &["amount"], &["capacity.set"]),
        act("set_currency", "Sets the currency and clears what the user can save in a month, which was in the one before. Only while there are no goals and no records.", &["currency"], &["currency.set"]),
    ] },
    Edit { name: SAMPLE, does: "The made-up goals to look around with.", acts: &[
        act("load", "Adds six made-up goals. Only while there are no goals and no records.", &[], &["sample.load"]),
        asks(act("clear", "Removes the made-up goals and everything done with them. The user's own goals stay.", &[], &["sample.clear"])),
    ] },
];

/// Methods of the screen no tool does the work of.
const LEFT_OUT: [(&str, &str); 9] = [
    ("rev", "The screen and the widgets ask it every few seconds to see whether something changed."),
    ("read", "Has a model turn a written text into goals. The assistant reads the text itself and calls savings_goals_edit."),
    ("read.stop", "Stops that reading."),
    ("read.sum", "Works out the sums while the person corrects goals they have not saved."),
    ("draft.save", "Keeps what the person is writing in the box until they come back to it."),
    ("goal.preview", "Works out what a goal needs while the person types in its boxes. savings_goals_edit gives the same numbers once it is saved."),
    ("move.preview", "Works out both sides of a move while the person types the amount. savings_goals_edit_money gives them once it is saved."),
    ("spend.preview", "Works out what is left while the person types what they spent. savings_goals_edit_money gives it once it is saved."),
    ("replan.run", "Has a model decide which goals can wait. The assistant decides that with the user and gives the order to savings_goals_plan."),
];

/// Every table: the tools that read it, the ones that change it, and why something is missing.
const DATA: [(&str, &[&str], &[&str], &str); 4] = [
    ("settings", &[OVERVIEW], &[SETTINGS, SAMPLE, UNDO], "It also holds what is the plugin's own: the language and model of the app, a counter of changes, the last answer of the Household budget plugin, and the text being written in the box."),
    ("goals", &[OVERVIEW, PLAN], &[EDIT, SAMPLE, UNDO], ""),
    ("moves", &[HISTORY, OVERVIEW], &[EDIT, MONEY, SAMPLE, UNDO], ""),
    ("changes", &[], &[UNDO], "Holds the rows before and after each of the last 20 saves, so that one can be taken back. The rows themselves are in the other tables."),
];

/// An error for the assistant, in plain English.
fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

fn fields() -> Value {
    json!({
        "id": { "type": "integer", "description": "For `update`: the goal, from savings_goals_overview." },
        "name": { "type": "string", "description": "Up to 40 letters." },
        "kind": { "type": "string", "enum": KINDS },
        "target": { "type": "number", "description": "The whole amount to save." },
        "due": { "type": ["string", "null"], "description": "The month to have it by, `YYYY-MM`, this month to 50 years ahead. Null for no month." },
        "monthly": { "type": ["number", "null"], "description": "What to put in every month. Only for a goal without `due`." },
        "saved": { "type": "number", "description": "What was saved for it before it was added here." },
        "memo": { "type": "string", "description": "Up to 60 letters." },
        "paused": { "type": "boolean", "description": "For `update`: skip this month." },
        "move": { "type": "string", "enum": ["up", "down"], "description": "For `update`: among goals due in the same month, which is filled first." },
    })
}

fn place(what: &str) -> Value {
    json!({ "anyOf": [{ "type": "integer" }, { "type": "string", "enum": ["outside", "unassigned"] }], "description": what })
}

fn props() -> Value {
    json!({
        "goals": { "type": "array", "minItems": 1, "maxItems": MOST, "items": schema(fields(), &[]) },
        "allow_duplicate": { "type": "boolean" },
        "transfers": { "type": "array", "minItems": 1, "maxItems": 60, "items": schema(json!({
            "from": place("A goal id, `unassigned` or `outside`."), "to": place("A goal id, `unassigned` or `outside`."), "amount": { "type": "number" }, "memo": { "type": "string" },
        }), &["from", "to", "amount"]) },
        "id": { "type": "integer", "description": "Of a goal." },
        "ids": { "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": MOST, "description": "Of goals." },
        "amount": { "type": ["number", "null"] },
        "currency": { "type": "string", "enum": CURRENCIES },
        "keep_money": { "type": "boolean" },
        "record": { "type": "string", "description": "The `record` of savings_goals_history." },
    })
}

impl Edit {
    /// `None` when nothing is left that needs no card.
    fn json(&self, outside: bool) -> Option<Value> {
        let acts: Vec<&Act> = self.acts.iter().filter(|a| !outside || !a.asks).collect();
        if acts.is_empty() {
            return None;
        }
        let line = |a: &&Act| {
            let ticks = |names: &[&str]| format!("`{}`", names.join("`, `"));
            let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs {}.", ticks(a.needs)) };
            let may = if a.may.is_empty() { String::new() } else { format!(" Takes {}.", ticks(a.may)) };
            format!("- `{}`: {}{needs}{may}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
        };
        let all = props();
        let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
        for k in acts.iter().flat_map(|a| a.needs.iter().chain(a.may)) {
            props.insert(k.to_string(), all[*k].clone());
        }
        let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
        let mut tool = json!({ "name": self.name, "description": format!("{}\n{}", self.does, acts.iter().map(line).collect::<Vec<_>>().join("\n")),
            "inputSchema": schema(Value::Object(props), &["action"]), "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() },
            "covers": acts.iter().flat_map(|a| a.covers).collect::<Vec<_>>() });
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
        only(args, name, |k| k == "action" || takes.contains(&k), &takes)?;
        match act.needs.iter().find(|k| args.get(**k).is_none()) {
            Some(k) => Err(tell(format!("`{name}` needs `{k}`"))),
            None => Ok(act),
        }
    }
}

fn only(args: &Value, what: &str, fits: impl Fn(&str) -> bool, takes: &[&str]) -> Out<()> {
    match args.as_object().into_iter().flatten().find(|(k, _)| !fits(k)) {
        None => Ok(()),
        Some((k, _)) if takes.is_empty() => Err(tell(format!("`{what}` takes nothing else, not `{k}`"))),
        Some((k, _)) => Err(tell(format!("`{what}` does not take `{k}`. It takes: {}", takes.join(", ")))),
    }
}

/// One item of a list in the arguments.
fn fits(item: &Value, list: &str, takes: &[&str]) -> Out<()> {
    if !item.is_object() {
        return Err(tell(format!("Each of `{list}` must be an object with: {}", takes.join(", "))));
    }
    only(item, list, |k| takes.contains(&k), takes)
}

fn edit_of(name: &str) -> Out<&'static Edit> {
    EDITS.iter().find(|e| e.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))
}

/// The tools without actions of `EDITS`.
fn plain_tools() -> [Value; 4] {
    let ids = |what: &str| json!({ "type": "array", "items": { "type": "integer" }, "description": what });
    [
        json!({ "name": OVERVIEW, "annotations": { "readOnlyHint": true }, "covers": ["state", "budget.read"],
            "description": "The user's savings goals and what this month needs. `unassigned` is money set aside but not in any goal yet, `needed_monthly` is what all goals take every month, `more_this_month` is what they still need this month: both leave out overdue goals. `capacity` is what the user can save in a month and `short` is how much is missing. Each goal has what it holds, `monthly_need`, `more_this_month` and its `state`. `sample` marks made-up ones. `from_household_budget`, when there, is what was left last month in the Household budget plugin: offer it as `capacity`, and set it only when the user agrees. Amounts are in the usual notation of `currency`.",
            "inputSchema": schema(json!({ "ended": { "type": "boolean", "description": "Also the goals that were ended." } }), &[]) }),
        json!({ "name": HISTORY, "annotations": { "readOnlyHint": true }, "covers": ["records", "goal.records"],
            "description": "Records of money that came in, went into goals, moved or was spent, the newest first, at most 100. `more` tells how many are left out: narrow the dates to see them.",
            "inputSchema": schema(json!({ "goal": { "type": "integer", "description": "Only records of this goal id." }, "from": { "type": "string", "description": "`YYYY-MM-DD`" }, "to": { "type": "string", "description": "`YYYY-MM-DD`" } }), &[]) }),
        json!({ "name": PLAN, "annotations": { "readOnlyHint": true }, "covers": ["split.plan", "replan.calc"],
            "description": "Works something out without saving it.\n- `split`: shares `amount` of new money and what is unassigned over the goals, the ones due soonest first, each up to what it still needs this month. Save it with savings_goals_edit_money `move`.\n- `replan`: finds new months so that every month fits `capacity`. Goals in `move_first` move in that order, by up to 12 months, and all others stay. `months` sets the month of a goal (`at`) or its latest month (`by`). Save it with savings_goals_edit `update`, and savings_goals_settings `set_capacity` when it changed.",
            "inputSchema": schema(json!({
                "action": { "type": "string", "enum": ["split", "replan"] },
                "amount": { "type": "number", "description": "For `split`: new money, 0 for only what is unassigned." },
                "capacity": { "type": "number", "description": "For `replan`: what the user can save in a month. Without it, the one that is set." },
                "keep": ids("For `replan`: goals that must not move."),
                "move_first": ids("For `replan`: goals that may move, the first one first."),
                "months": { "type": "array", "items": schema(json!({ "id": { "type": "integer" }, "month": { "type": "string", "description": "`YYYY-MM`" }, "mode": { "type": "string", "enum": ["at", "by"] } }), &["id", "month"]) },
            }), &["action"]) }),
        json!({ "name": UNDO, "annotations": { "readOnlyHint": false, "destructiveHint": false }, "covers": ["undo"],
            "description": "Takes back one change of goals, money, settings or the sample, unless the same goals or money changed since. Works for the last 20 changes.",
            "inputSchema": schema(json!({ "undo": { "type": "string", "description": "The word that came in `undo` with the answer to the change." } }), &["undo"]) }),
    ]
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let mut tools: Vec<Value> = plain_tools().into_iter().chain(EDITS.iter().filter_map(|e| e.json(outside))).collect();
    if outside {
        tools.iter_mut().filter_map(Value::as_object_mut).for_each(|t| drop(t.remove("covers")));
    }
    tools
}

/// What the app is told about the tools besides the list of them.
pub fn contract() -> Value {
    let asks: Vec<&str> = EDITS.iter().flat_map(|e| e.acts).filter(|a| a.asks).flat_map(|a| a.covers).copied().collect();
    let data: Map<String, Value> = DATA.iter().map(|(table, reads, changes, why)| (table.to_string(), json!({ "reads": reads, "changes": changes, "why": why }))).collect();
    json!({ "asks": asks, "left_out": Map::from_iter(LEFT_OUT.map(|(m, why)| (m.to_string(), json!(why)))), "data": data })
}

type Work = Box<dyn FnOnce(&App, &acts::Act) -> Rpc>;

struct Card {
    title: String,
    rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    stamp: String,
}

struct Plan {
    card: Card,
    work: Work,
}

fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

fn quiet(work: impl FnOnce(&App, &acts::Act) -> Rpc + 'static) -> Plan {
    Plan { card: Card { title: String::new(), rows: vec![], stamp: String::new() }, work: Box::new(work) }
}

/// An amount in the usual notation, in the smallest unit.
fn minor(money: &Money, v: &Value, what: &str) -> Out<i64> {
    let n = v.as_f64().ok_or_else(|| tell(format!("`{what}` must be a number in {}", money.cur)))?;
    money.minor(n).filter(|n| *n >= 0).ok_or_else(|| tell(format!("`{what}` must be 0 or more, up to 1,000,000,000,000 of the smallest unit, with at most {} decimal places in {}", money.places(), money.cur)))
}

/// An argument that may be left out. One of another type is an error: without it the call would do something else.
fn maybe<'a, T>(args: &'a Value, k: &str, what: &str, read: impl Fn(&'a Value) -> Option<T>) -> Out<Option<T>> {
    match args.get(k).filter(|v| !v.is_null()) {
        None => Ok(None),
        Some(v) => read(v).map(Some).ok_or_else(|| tell(format!("`{k}` must be {what}"))),
    }
}

fn flag(args: &Value, k: &str) -> Out<Option<bool>> {
    maybe(args, k, "true or false", Value::as_bool)
}

fn goal_ids(args: &Value, k: &str) -> Out<Vec<i64>> {
    Ok(maybe(args, k, "a list of goal ids, which are whole numbers", |v| v.as_array()?.iter().map(Value::as_i64).collect())?.unwrap_or_default())
}

fn ids(args: &Value) -> Out<Vec<i64>> {
    let mut ids = goal_ids(args, "ids")?;
    ids.sort_unstable();
    ids.dedup();
    if (1..=MOST).contains(&ids.len()) { Ok(ids) } else { Err(tell(format!("`ids` must hold 1 to {MOST} goal ids"))) }
}

fn found(book: &Book, id: i64) -> Out<&Goal> {
    book.get(id).map_err(|_| tell(format!("No goal {id}. Nothing was changed. See savings_goals_overview.")))
}

fn listed(args: &Value, most: usize) -> Out<&Vec<Value>> {
    args["goals"].as_array().filter(|g| (1..=most).contains(&g.len())).ok_or_else(|| tell(format!("`goals` must hold 1 to {most} goals")))
}

/// The fields an assistant gave, as the screen gives them.
fn given(money: &Money, g: &Value, new: bool) -> Out<Map<String, Value>> {
    let mut out = Map::new();
    for (k, v) in g.as_object().into_iter().flatten() {
        match k.as_str() {
            "target" => out.insert("target".into(), json!(minor(money, v, "target")?)),
            "saved" => out.insert("start".into(), json!(minor(money, v, "saved")?)),
            "monthly" => out.insert("monthly".into(), if v.is_null() { Value::Null } else { json!(minor(money, v, "monthly")?) }),
            "kind" if !v.as_str().is_some_and(|k| KINDS.contains(&k)) => return Err(tell(format!("`kind` must be one of: {}", KINDS.join(", ")))),
            "due" if !v.is_null() && v.as_str().and_then(Month::read).is_none() => return Err(tell("`due` must be a month like 2027-06, or null")),
            "memo" if !v.is_string() => return Err(tell("`memo` must be a text")),
            "name" | "kind" | "due" | "memo" => out.insert(k.clone(), v.clone()),
            "id" if !new => None,
            "paused" if !new && v.is_boolean() => None,
            "move" if !new && (v == "up" || v == "down") => None,
            "paused" | "move" if !new => return Err(tell("`paused` must be true or false, and `move` must be `up` or `down`")),
            _ => return Err(tell(format!("A goal to {} does not take `{k}`. Nothing was changed.", if new { "add" } else { "update" }))),
        };
    }
    if out.get("due").is_some_and(|d| !d.is_null()) && out.get("monthly").is_some_and(|m| !m.is_null()) {
        return Err(tell("A goal has either `due` or `monthly`, not both"));
    }
    Ok(out)
}

fn goal_out(book: &Book, g: &Goal) -> Value {
    let plain = |n: i64| book.money.plain(n);
    if !g.active() {
        let (on, held) = g.ended.clone().unwrap_or_default();
        return json!({ "id": g.id, "name": g.name, "kind": g.kind, "target": plain(g.calc.target), "due": g.field("due"), "monthly": g.calc.monthly.map(plain), "memo": g.memo, "ended_on": on, "held_when_ended": plain(held), "sample": g.sample });
    }
    let j = book.goal_json(g);
    json!({
        "id": g.id, "name": g.name, "kind": g.kind, "target": plain(g.calc.target), "due": j["due"], "monthly": g.calc.monthly.map(plain), "memo": g.memo, "saved": plain(g.start),
        "holds": plain(g.calc.held), "put_in_this_month": plain(g.calc.put), "left": plain(g.calc.left()), "percent": j["percent"], "months_left": j["months_left"],
        "monthly_need": plain(g.calc.need()), "more_this_month": plain(g.calc.more()), "state": j["state"], "paused": g.calc.paused,
        "reached_in": j["reach"]["month"], "sample": g.sample,
    })
}

fn overview(book: &Book, args: &Value) -> Rpc {
    let plain = |n: i64| book.money.plain(n);
    let mut result = json!({
        "today": crate::day::write(book.today), "currency": book.money.cur, "unassigned": plain(book.pool), "needed_monthly": plain(book.needed()), "more_this_month": plain(book.more()), "capacity": book.capacity.map(plain),
        "short": book.short().map(|n| plain(n.max(0))), "saved_in_goals": plain(book.active().map(|g| g.calc.held).sum()), "overdue": book.active().filter(|g| g.calc.late()).count(),
        "sample": book.goals.iter().any(|g| g.sample), "goals": book.shown().into_iter().map(|g| goal_out(book, g)).collect::<Vec<_>>(),
    });
    if flag(args, "ended")? == Some(true) {
        result["ended"] = book.ended().into_iter().map(|g| goal_out(book, g)).collect();
    }
    let short = match book.short() {
        Some(n) if n > 0 => format!(", {} short", book.money.show(n)),
        _ => String::new(),
    };
    done(format!("{} goals need {} a month{short}. {} is unassigned.", book.active().count(), book.money.show(book.needed()), book.money.show(book.pool)), result)
}

fn day_arg(args: &Value, k: &str) -> Out<Option<String>> {
    maybe(args, k, "a day like 2026-12-01", |v| v.as_str().filter(|d| crate::day::read(d).is_some()).map(String::from))
}

fn history(c: &Connection, book: &Book, args: &Value) -> Rpc {
    let asked = Asked { goal: maybe(args, "goal", "a goal id, which is a whole number", Value::as_i64)?, from: day_arg(args, "from")?, to: day_arg(args, "to")? };
    let groups = ledger::groups(c, &asked)?;
    let place = |p: Place, name: &str| match p {
        Place::Out => "outside".to_string(),
        Place::Pool => "unassigned".to_string(),
        Place::Goal(id) => format!("{name} ({id})"),
    };
    let rows: Vec<Value> = groups
        .iter()
        .take(HISTORY_MOST)
        .map(|g| {
            let moves: Vec<Value> = g.moves.iter().map(|m| json!({ "kind": m.kind, "from": place(m.from, &m.from_name), "to": place(m.to, &m.to_name), "amount": book.money.plain(m.amount), "memo": m.memo })).collect();
            json!({ "record": g.batch, "day": g.day, "can_cancel": g.cancel, "sample": g.moves.iter().all(|m| m.sample), "moves": moves })
        })
        .collect();
    let more = groups.len() - rows.len();
    done(format!("{} records{}.", groups.len(), if more > 0 { format!(", {more} left out") } else { String::new() }), json!({ "records": rows, "more": more }))
}

fn order(book: &Book, args: &Value) -> Out<Order> {
    let mut months: HashMap<i64, (Month, Mode)> = HashMap::new();
    let mut turns = goal_ids(args, "move_first")?;
    for m in maybe(args, "months", "a list", Value::as_array)?.into_iter().flatten() {
        fits(m, "months", &["id", "month", "mode"])?;
        let id = m["id"].as_i64().ok_or_else(|| tell("Each of `months` needs the `id` of a goal"))?;
        let by = maybe(m, "mode", "`at` or `by`", |v| v.as_str().filter(|x| ["at", "by"].contains(x)))? == Some("by");
        let month = m["month"].as_str().and_then(Month::read).filter(|x| *x >= book.now && x.since(book.now) <= crate::goals::FAR);
        let month = month.ok_or_else(|| tell(format!("`month` must be a month like 2027-06, from {} to 50 years ahead", book.now)))?;
        months.insert(id, (month, if by { Mode::By } else { Mode::At }));
        if !turns.contains(&id) {
            turns.push(id);
        }
    }
    let keep = goal_ids(args, "keep")?;
    for id in turns.iter().chain(&keep) {
        found(book, *id)?;
    }
    let shift = turns.into_iter().filter(|id| !keep.contains(id)).map(|id| Step { id, reason: String::new(), month: months.get(&id).copied() }).collect();
    Ok(Order { keep: keep.into_iter().map(|id| (id, String::new())).collect(), shift, summary: String::new() })
}

fn work_out(app: &App, book: &Book, args: &Value) -> Rpc {
    let money = &book.money;
    let plain = |v: &Value| v.as_i64().map(|n| money.plain(n));
    match args["action"].as_str() {
        Some("split") => {
            only(args, "split", |k| ["action", "amount"].contains(&k), &["amount"])?;
            let fresh = if args["amount"].is_null() { 0 } else { minor(money, &args["amount"], "amount")? };
            let split = split::plan(book, fresh, &HashMap::new());
            let j = split.json(book);
            let rows: Vec<Value> = j["rows"].as_array().into_iter().flatten().map(|r| json!({ "id": r["id"], "name": r["name"], "amount": plain(&r["amount"]), "still_missing": plain(&r["missing"]), "percent_before": r["before"], "percent_after": r["after"] })).collect();
            done(
                format!("{} into {} goals, {} left unassigned. Nothing is saved yet.", money.show(split.sum()), split.count(), money.show(fresh + book.pool - split.sum())),
                json!({ "new_money": plain(&j["fresh"]), "unassigned": plain(&j["pool"]), "to_split": plain(&j["total"]), "left": plain(&j["rest"]), "goals": rows }),
            )
        }
        Some("replan") => {
            let takes = ["capacity", "keep", "move_first", "months"];
            only(args, "replan", |k| k == "action" || takes.contains(&k), &takes)?;
            let capacity = if args["capacity"].is_null() { book.capacity.ok_or_else(|| tell("Ask the user what they can save in a month and give it as `capacity`"))? } else { minor(money, &args["capacity"], "capacity")? };
            let plan = replan::plan(book, capacity, &order(book, args)?, &HashMap::new());
            let j = plan.json(app, book);
            let pair = |v: &Value| json!({ "before": plain(&v[0]), "after": plain(&v[1]) });
            let rows: Vec<Value> = j["rows"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|r| r["changed"] == true)
                .map(|r| json!({ "id": r["id"], "name": r["name"], "due": { "before": r["due"][0], "after": r["due"][1] }, "monthly": pair(&r["monthly"]), "monthly_need": pair(&r["need"]) }))
                .collect();
            let short = (plan.after() - capacity).max(0);
            let ending = match plan.result() {
                "nothing" => "The plan fits already: nothing to change.".to_string(),
                "all_kept" => format!("Still {} short: no goal may move. Ask which one can.", money.show(short)),
                "short" => format!("Still {} short: moving months is not enough. The user has to save more or lower a target.", money.show(short)),
                _ => "It fits. Nothing is saved yet.".to_string(),
            };
            done(
                format!("{} a month becomes {}. {ending}", money.show(plan.before()), money.show(plan.after())),
                json!({ "capacity": money.plain(capacity), "needed_before": money.plain(plan.before()), "needed_after": money.plain(plan.after()), "short": money.plain(short), "changes": rows, "overdue_counted_from_this_month": j["late"] }),
            )
        }
        _ => Err(tell("`action` must be one of: split, replan")),
    }
}

fn add(book: &Book, args: &Value) -> Out<Plan> {
    let goals = listed(args, ADD_MOST)?;
    let twice = flag(args, "allow_duplicate")? == Some(true);
    let mut items = vec![];
    let mut names: Vec<String> = vec![];
    for (n, g) in goals.iter().enumerate() {
        let item = given(&book.money, g, true)?;
        let name = item.get("name").and_then(Value::as_str).unwrap_or_default().trim().to_string();
        if name.is_empty() || !item.contains_key("target") {
            return Err(tell(format!("Goal {} needs `name` and `target`. Nothing was added.", n + 1)));
        }
        let there = book.named(&name, None).is_some() || names.contains(&name_key(&name));
        if there && !twice {
            return Err(tell(format!("A goal named \"{name}\" is there already, so nothing was added. Change it with `update`, or use `allow_duplicate` when the user says it is another one.")));
        }
        names.push(name_key(&name));
        items.push(Value::Object(item));
    }
    Ok(quiet(move |app, a| {
        let out = acts::add(a, &items, None, None)?;
        let book = app.book(a.c)?;
        let ids: Vec<i64> = out["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
        let goals = ids.iter().map(|id| Ok(goal_out(&book, book.get(*id)?))).collect::<Out<Vec<_>>>()?;
        done(format!("{} goals added. All goals now need {} a month.", ids.len(), book.money.show(book.needed())), json!({ "goals": goals }))
    }))
}

fn update(book: &Book, args: &Value) -> Out<Plan> {
    let mut jobs = vec![];
    for g in listed(args, MOST)? {
        let id = g["id"].as_i64().ok_or_else(|| tell("Each goal needs its `id`"))?;
        let was = found(book, id)?;
        if !was.active() {
            return Err(tell(format!("Goal {id} was ended. Use `reopen` first.")));
        }
        let fields = given(&book.money, g, false)?;
        if fields.get("monthly").is_some_and(|m| !m.is_null()) && was.calc.due.is_some() && !fields.contains_key("due") {
            return Err(tell(format!("Goal {id} has a month to finish by. Give `due` null together with `monthly`.")));
        }
        jobs.push((id, fields, g["paused"].as_bool(), g["move"].as_str().map(|m| if m == "up" { -1 } else { 1 }), goal_out(book, was)));
    }
    Ok(quiet(move |app, a| {
        let mut before = vec![];
        for (id, fields, paused, by, was) in &jobs {
            acts::update(a, *id, fields, None)?;
            if let Some(on) = paused {
                acts::pause(a, *id, *on)?;
            }
            if let Some(by) = by {
                acts::shift(a, *id, *by)?;
            }
            before.push(was.clone());
        }
        let book = app.book(a.c)?;
        let after = jobs.iter().map(|j| Ok(goal_out(&book, book.get(j.0)?))).collect::<Out<Vec<_>>>()?;
        done(format!("{} goals changed. All goals now need {} a month.", jobs.len(), book.money.show(book.needed())), json!({ "before": before, "after": after }))
    }))
}

fn transfers(book: &Book, args: &Value) -> Out<Plan> {
    let place = |v: &Value| -> Out<Place> {
        match (v.as_str(), v.as_i64()) {
            (Some("outside"), _) => Ok(Place::Out),
            (Some("unassigned"), _) => Ok(Place::Pool),
            (_, Some(id)) => found(book, id).map(|g| Place::Goal(g.id)),
            _ => Err(tell("`from` and `to` must be a goal id, `unassigned` or `outside`")),
        }
    };
    let mut jobs = vec![];
    for t in args["transfers"].as_array().filter(|t| (1..=60).contains(&t.len())).ok_or_else(|| tell("`transfers` must hold 1 to 60 movements"))? {
        fits(t, "transfers", &["from", "to", "amount", "memo"])?;
        let memo = maybe(t, "memo", "a text", Value::as_str)?.unwrap_or_default();
        let (from, to) = (place(&t["from"])?, place(&t["to"])?);
        let amount = minor(&book.money, &t["amount"], "amount")?;
        if amount == 0 || from == to {
            return Err(tell("Each transfer needs an `amount` above 0 and two different places. Nothing was moved."));
        }
        jobs.push((from, to, amount, crate::goals::clip(memo, crate::goals::MEMO_MAX)));
    }
    Ok(quiet(move |app, a| {
        for (from, to, amount, memo) in &jobs {
            let steps = match (from, to) {
                (Place::Out, Place::Goal(_)) => vec![("in", Place::Out, Place::Pool), ("assign", Place::Pool, *to)],
                (Place::Out, _) => vec![("in", *from, *to)],
                (Place::Pool, Place::Out) => vec![("out", *from, *to)],
                (Place::Pool, _) => vec![("assign", *from, *to)],
                (_, Place::Out) => vec![("spend", *from, *to)],
                _ => vec![("move", *from, *to)],
            };
            for (kind, from, to) in steps {
                let book = a.book()?;
                for p in [from, to] {
                    if let Place::Goal(id) = p {
                        book.live(id)?;
                    }
                }
                book.can_give(from, *amount)?;
                book.can_take(to, *amount)?;
                a.put(kind, from, to, *amount, memo)?;
            }
        }
        let book = app.book(a.c)?;
        let touched = book.active().filter(|g| jobs.iter().any(|j| j.0 == Place::Goal(g.id) || j.1 == Place::Goal(g.id)));
        done(
            format!("{} transfers saved. {} is unassigned.", jobs.len(), book.money.show(book.pool)),
            json!({ "unassigned": book.money.plain(book.pool), "goals": touched.map(|g| goal_out(&book, g)).collect::<Vec<_>>() }),
        )
    }))
}

fn lines(mut all: Vec<String>, more: impl Fn(usize) -> String) -> String {
    if all.len() > NAMED {
        let rest = all.len() - NAMED;
        all.truncate(NAMED);
        all.push(more(rest));
    }
    all.join("\n")
}

/// What an action would do now. The card is in `lang`, the language the person reads.
fn plan(c: &Connection, book: &Book, tool: &str, args: &Value, texts: &Texts, lang: &str) -> Out<(&'static Act, Plan)> {
    let act = edit_of(tool)?.act_of(args)?;
    let say = |key: &str, vars: &[(&str, String)]| texts.t(lang, &format!("card.{key}"), vars);
    let more = |n: usize| say("more", &[("n", n.to_string())]);
    let money = Money { cur: book.money.cur.clone(), lang: lang.into() };
    let id = args["id"].as_i64().unwrap_or(0);
    let plan = match (tool, act.name) {
        (EDIT, "add") => add(book, args)?,
        (EDIT, "update") => update(book, args)?,
        (MONEY, "move") => transfers(book, args)?,
        (EDIT, "end" | "reopen") => {
            let g = found(book, id)?;
            let (name, held, end) = (g.name.clone(), book.money.show(g.calc.held), act.name == "end");
            if end == !g.active() {
                return Err(tell(if end { "That goal is ended already." } else { "That goal is not ended." }));
            }
            quiet(move |_, a| {
                if end {
                    acts::end(a, id)?;
                    done(format!("\"{name}\" ended. {held} went back to unassigned."), json!({ "id": id }))
                } else {
                    acts::reopen(a, id)?;
                    done(format!("\"{name}\" is back, holding nothing."), json!({ "id": id }))
                }
            })
        }
        (SETTINGS, "set_capacity") => {
            let amount = if args["amount"].is_null() { None } else { Some(minor(&book.money, &args["amount"], "amount")?) };
            quiet(move |app, a| {
                acts::set_capacity(a, amount)?;
                let book = app.book(a.c)?;
                done("Saved what the user can save in a month.", json!({ "capacity": book.capacity.map(|n| book.money.plain(n)), "short": book.short().map(|n| book.money.plain(n.max(0))) }))
            })
        }
        (SETTINGS, "set_currency") => {
            let cur = args["currency"].as_str().unwrap_or_default().to_string();
            if !CURRENCIES.contains(&cur.as_str()) {
                return Err(tell(format!("`currency` must be one of: {}", CURRENCIES.join(", "))));
            }
            quiet(move |_, a| acts::set_currency(a, &cur).and_then(|_| done(format!("The currency is {cur}."), json!({ "currency": cur }))))
        }
        (SAMPLE, "load") => quiet(|_, a| sample::load(a).and_then(|_| done("Six made-up goals added.", json!({})))),
        (EDIT, "delete") => {
            let ids = ids(args)?;
            let keep = flag(args, "keep_money")? != Some(false);
            let goals = ids.iter().map(|id| found(book, *id)).collect::<Out<Vec<_>>>()?;
            let held: i64 = goals.iter().map(|g| g.calc.held).sum();
            let named = goals.iter().map(|g| say("goal_line", &[("name", g.name.clone()), ("amount", money.show(g.calc.held))])).collect();
            let mut rows = vec![(say("goal", &[]), lines(named, more))];
            if held > 0 {
                rows.push((say("money", &[]), say(if keep { "to_pool" } else { "with_goal" }, &[("amount", money.show(held))])));
            }
            let stamp = stamp(&(keep, goals.iter().map(|g| (g.id, g.name.clone(), g.calc.held)).collect::<Vec<_>>()));
            let work: Work = Box::new(move |_, a| acts::delete(a, &ids, keep).and_then(|_| done(format!("{} goals removed.", ids.len()), json!({ "removed": ids }))));
            Plan { card: Card { title: say("delete", &[]), rows, stamp }, work }
        }
        (MONEY, "cancel") => {
            let record = args["record"].as_str().unwrap_or_default().to_string();
            let g = ledger::cancelable(c, &record)?;
            let place = |p: Place, name: &str| match p {
                Place::Out => texts.t(lang, "records.out", &[]),
                Place::Pool => texts.t(lang, "records.pool", &[]),
                Place::Goal(_) => name.to_string(),
            };
            let moves = g.moves.iter().map(|m| say("move_line", &[("from", place(m.from, &m.from_name)), ("to", place(m.to, &m.to_name)), ("amount", money.show(m.amount))])).collect();
            let stamp = stamp(&(&g.batch, g.moves.iter().map(|m| (m.seq, m.amount)).collect::<Vec<_>>()));
            let rows = vec![(say("day", &[]), g.day.clone()), (say("moves", &[]), lines(moves, more))];
            Plan { card: Card { title: say("cancel_record", &[]), rows, stamp }, work: Box::new(move |_, a| ledger::cancel(a.c, &record).and_then(|()| done("The record was taken out.", json!({ "record": record })))) }
        }
        _ => {
            let goals = book.goals.iter().filter(|g| g.sample).count();
            let records = ledger::sample_rows(c)?;
            if goals == 0 && records == 0 {
                return Err(tell("There is no sample to remove."));
            }
            let rows = vec![(say("goals", &[]), goals.to_string()), (say("records", &[]), records.to_string())];
            Plan { card: Card { title: say("clear_sample", &[]), rows, stamp: stamp(&(goals, records)) }, work: Box::new(|_, a| sample::clear(a).and_then(|_| done("The sample was removed.", json!({})))) }
        }
    };
    Ok((act, plan))
}

/// A text key of the screen, in plain English.
fn plainly(app: &App, money: &Money, e: Fault) -> Fault {
    let (key, vars) = e.1.split_once(' ').unwrap_or((&e.1, ""));
    if !(key.starts_with("error.") || key.starts_with("bad.")) {
        return e;
    }
    let vars: Value = serde_json::from_str(vars).unwrap_or_default();
    let money = Money { cur: money.cur.clone(), lang: "en".into() };
    let of = |k| vars[k].as_i64().map(|n| money.show(n)).unwrap_or_default();
    Fault(e.0, format!("{} Nothing was changed.", app.env().texts.t("en", key, &[("amount", of("amount")), ("held", of("held"))])))
}

fn run(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    if let Some(tool) = plain_tools().iter().find(|t| t["name"] == name) {
        let takes: Vec<&str> = tool["inputSchema"]["properties"].as_object().into_iter().flatten().map(|(k, _)| k.as_str()).collect();
        only(args, name, |k| takes.contains(&k), &takes)?;
    }
    let mut c = app.db()?;
    let book = app.book(&c)?;
    match name {
        OVERVIEW => {
            let mut out = overview(&book, args)?;
            let seen = crate::budget::suggestion(app)?;
            if !seen.is_null() {
                let plain = |k: &str| json!(book.money.plain(seen[k].as_i64().unwrap_or(0)));
                out["result"]["from_household_budget"] = json!({ "month": seen["month"], "income": plain("income"), "expense": plain("expense"), "left": plain("amount"), "read_on": seen["read_on"] });
            }
            return Ok(out);
        }
        HISTORY => return history(&c, &book, args),
        PLAN => return work_out(app, &book, args),
        UNDO => return app.call("undo", &json!({ "token": args["undo"] })).and_then(|_| done("Taken back.", json!({}))).map_err(|e| plainly(app, &book.money, e)),
        _ => {}
    }
    let e = app.env();
    let mut work = || -> Rpc {
        let tx = c.transaction()?;
        let (act, plan) = plan(&tx, &app.book(&tx)?, name, args, &e.texts, &e.lang)?;
        if act.asks && outside {
            return Err(tell(format!("`{}` works only in a conversation inside the app, where the user can approve it", act.name)));
        }
        if act.asks && stamp != Some(&json!(plan.card.stamp)) {
            return Err(tell(if stamp.is_some() {
                "What this would remove changed after the user approved it, so nothing was done. Call it again to show a new card."
            } else {
                "This needs the user's approval on a card in the app. Nothing was done."
            }));
        }
        let mut out = app.save(&tx, |a| (plan.work)(app, a))?;
        // What cannot be taken back must not come with a word that takes it back.
        let undo = out.as_object_mut().and_then(|o| o.remove("undo")).filter(|_| !act.asks);
        if let Some(word) = undo {
            out["result"]["undo"] = word;
        }
        tx.commit()?;
        Ok(out)
    };
    work().map_err(|e| plainly(app, &book.money, e))
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    run(app, name, args, stamp, outside)
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let c = app.db()?;
    let book = app.book(&c)?;
    let (act, plan) = plan(&c, &book, name, args, &app.env().texts, lang).map_err(|e| plainly(app, &book.money, e))?;
    if !act.asks {
        return Err(user("error.failed"));
    }
    let rows: Vec<Value> = plan.card.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
    Ok(json!({ "title": plan.card.title, "rows": rows, "stamp": plan.card.stamp }))
}
