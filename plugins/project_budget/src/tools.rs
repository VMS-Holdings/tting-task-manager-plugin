//! What an assistant can do here: the same data and actions as the screen. What cannot be taken back, or changes the approved budget,
//! shows a card first. The card and the work are one plan, made again when it runs: when what it would touch is no longer what the
//! card showed, nothing happens. Amounts are plain numbers here and hundredths everywhere else.
use crate::app::App;
use crate::book::{Account, Base, IN, Key, OUT, cells};
use crate::journal::{self, Pen, STOP};
use crate::rpc::{Fault, Out, Rpc, USER_ERROR, s};
use crate::text::Texts;
use crate::views::{self, Query, cell_name, flag, id, int, pays};
use crate::{advise, amounts, dates, edit, export, sample};
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::hash::{DefaultHasher, Hash, Hasher};

const STATUS: &str = "project_budget_status";
const CHECK: &str = "project_budget_check";
const PROJECTS: &str = "project_budget_projects";
const FUNDS: &str = "project_budget_funds";
const ACCOUNTS: &str = "project_budget_accounts";
const BUDGETS: &str = "project_budget_budgets";
const CHANGES: &str = "project_budget_changes";
const ORDERS: &str = "project_budget_orders";
const SPENDS: &str = "project_budget_spends";
const EDIT_PROJECT: &str = "project_budget_edit_project";
const EDIT_FUND: &str = "project_budget_edit_fund";
const EDIT_ACCOUNT: &str = "project_budget_edit_account";
const EDIT_BUDGET: &str = "project_budget_edit_budget";
const EDIT_CHANGE: &str = "project_budget_edit_change";
const EDIT_ORDER: &str = "project_budget_edit_order";
const EDIT_SPEND: &str = "project_budget_edit_spend";
const CURRENCY: &str = "project_budget_currency";
const EXPORT: &str = "project_budget_export";
const SAMPLE: &str = "project_budget_sample";
const UNDO: &str = "project_budget_undo";
/// Rows of one call.
const MOST: usize = 100;
const ROWS: usize = 300;
/// Names an error offers.
const NAMES: usize = 40;
/// Cells of one `set`: a card has to show every one.
const CELLS: usize = 20;
/// Rows named on a card.
const NAMED: usize = 5;

/// One action of a tool that changes something.
struct Act {
    /// Empty when the tool does only this.
    name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    /// A person approves it on a card.
    asks: bool,
    /// The methods of the screen it does the work of.
    covers: &'static [&'static str],
}

const ACT: Act = Act { name: "", does: "", needs: &[], may: &[], asks: false, covers: &[] };

/// A tool that changes one kind of thing, one of `acts` at a time.
struct Edit {
    name: &'static str,
    /// What its rows are called, here and in `views::one`.
    kind: &'static str,
    about: &'static str,
    /// The fields `add` takes, and the ones `update` can change.
    fields: [&'static [&'static str]; 2],
    acts: &'static [Act],
}

const MOVE_ROW: &str = "Moves one row a step up or down in the list the person sees.";
const DELETE: &str = "Deletes 1 to 100 rows.";
const UPDATE: &str = "Changes what is in `values` of one row and keeps the rest. Give `rev` as the reading tool showed it: when someone changed the row since, nothing happens.";
const ADD_ROWS: &str = "Adds 1 to 100 rows, all or none, and gives the `batch` that `project_budget_undo` takes.";
const SPEND_FIELDS: &[&str] = &["project", "account", "fund", "day", "amount", "what", "vendor", "refund", "order", "reopen"];
const ORDER_FIELDS: &[&str] = &["project", "account", "fund", "day", "amount", "what", "vendor", "no"];
const CHANGE_FIELDS: &[&str] = &["project", "year", "title", "reason", "move", "lines"];
const PROJECT_FIELDS: &[&str] = &["name", "start_month"];

const EDITS: [Edit; 11] = [
    Edit { name: EDIT_PROJECT, kind: "project", about: "Adds and changes projects.", fields: [PROJECT_FIELDS, PROJECT_FIELDS], acts: &[
        Act { name: "add", does: ADD_ROWS, needs: &["items"], covers: &["project.save"], ..ACT },
        Act { name: "update", does: UPDATE, needs: &["id", "rev", "values"], covers: &["project.save"], ..ACT },
        Act { name: "move", does: MOVE_ROW, needs: &["id", "direction"], covers: &["place"], ..ACT },
        Act { name: "delete", does: "Deletes 1 to 100 projects, each with everything in it.", needs: &["ids"], asks: true, covers: &["delete"], ..ACT },
    ] },
    Edit { name: EDIT_FUND, kind: "fund", about: "Adds and changes funds: where the money comes from.", fields: [&["name"], &["name"]], acts: &[
        Act { name: "add", does: ADD_ROWS, needs: &["items"], covers: &["fund.save"], ..ACT },
        Act { name: "update", does: UPDATE, needs: &["id", "rev", "values"], covers: &["fund.save"], ..ACT },
        Act { name: "move", does: MOVE_ROW, needs: &["id", "direction"], covers: &["place"], ..ACT },
        Act { name: "delete", does: "Deletes 1 to 100 funds that nothing uses.", needs: &["ids"], asks: true, covers: &["delete"], ..ACT },
    ] },
    Edit { name: EDIT_ACCOUNT, kind: "account", about: "Adds and changes budget items (`account`), a tree of up to four levels.", fields: [&["name", "parent", "side", "carry"], &["name"]], acts: &[
        Act { name: "add", does: ADD_ROWS, needs: &["items"], covers: &["account.save"], ..ACT },
        Act { name: "add_starter", does: "Adds the ready-made items the screen offers for a start. What is there already stays.", covers: &["accounts.starter"], ..ACT },
        Act { name: "update", does: UPDATE, needs: &["id", "rev", "values"], covers: &["account.save"], ..ACT },
        Act { name: "move", does: "Moves one item a step up or down among the items beside it.", needs: &["id", "direction"], covers: &["place"], ..ACT },
        Act { name: "delete", does: "Deletes 1 to 100 items that nothing uses.", needs: &["ids"], asks: true, covers: &["delete"], ..ACT },
    ] },
    Edit { name: EDIT_BUDGET, kind: "budget", about: "Sets first budgets. To change a budget that is approved already, add a change with `project_budget_edit_change` instead.", fields: [&[], &[]], acts: &[
        Act { name: "set", does: "Sets 1 to 20 cells of one project and year.", needs: &["project", "cells"], may: &["year"], asks: true, covers: &["budget.save", "save_many"] },
    ] },
    Edit { name: EDIT_CHANGE, kind: "change", about: "Adds, changes and approves budget changes.", fields: [CHANGE_FIELDS, CHANGE_FIELDS], acts: &[
        Act { name: "add", does: "Adds 1 to 100 changes, all or none, and gives the `batch` that `project_budget_undo` takes. They always wait for approval.", needs: &["items"], covers: &["change.save", "save_many"], ..ACT },
        Act { name: "update", does: "Changes what is in `values` of one waiting change and keeps the rest. Give `rev` as `project_budget_changes` showed it: when someone changed the row since, nothing happens.", needs: &["id", "rev", "values"], covers: &["change.save"], ..ACT },
        Act { name: "approve", does: "Approves a waiting change, so that it counts.", needs: &["id"], may: &["day", "note"], asks: true, covers: &["change.approve"] },
        Act { name: "unapprove", does: "Puts an approved change back to waiting.", needs: &["id"], asks: true, covers: &["change.unapprove"], ..ACT },
        Act { name: "delete", does: "Deletes 1 to 100 waiting changes.", needs: &["ids"], asks: true, covers: &["delete"], ..ACT },
    ] },
    Edit { name: EDIT_ORDER, kind: "order", about: "Adds and changes orders: money that is promised and not all paid yet. When an order takes more than is left, nothing is saved and the answer says how much is short: ask the person, and call again with `allow_over` only when they agree.", fields: [ORDER_FIELDS, ORDER_FIELDS], acts: &[
        Act { name: "add", does: ADD_ROWS, needs: &["items"], may: &["allow_over"], covers: &["order.save", "save_many"], ..ACT },
        Act { name: "update", does: UPDATE, needs: &["id", "rev", "values"], may: &["allow_over"], covers: &["order.save"], ..ACT },
        Act { name: "close", does: "Ends an order: what is not paid yet is free again.", needs: &["id"], covers: &["order.state"], ..ACT },
        Act { name: "cancel", does: "Cancels an order without payments.", needs: &["id"], covers: &["order.state"], ..ACT },
        Act { name: "reopen", does: "Opens a closed or canceled order again.", needs: &["id"], covers: &["order.state"], ..ACT },
        Act { name: "delete", does: "Deletes 1 to 100 orders without payments.", needs: &["ids"], asks: true, covers: &["delete"], ..ACT },
    ] },
    Edit { name: EDIT_SPEND, kind: "spend", about: "Adds and changes payments. When a payment takes more than is left, nothing is saved and the answer says how much is short: ask the person, and call again with `allow_over` only when they agree.", fields: [SPEND_FIELDS, SPEND_FIELDS], acts: &[
        Act { name: "add", does: ADD_ROWS, needs: &["items"], may: &["allow_over"], covers: &["spend.save", "save_many"], ..ACT },
        Act { name: "update", does: UPDATE, needs: &["id", "rev", "values"], may: &["allow_over"], covers: &["spend.save"], ..ACT },
        Act { name: "move", does: "Puts 1 to 100 payments on another budget item, another fund, or both. Payments of an order stay where the order is and are counted as `skipped`.", needs: &["ids"], may: &["account", "fund", "allow_over"], covers: &["spends.move"], ..ACT },
        Act { name: "delete", does: DELETE, needs: &["ids"], asks: true, covers: &["delete"], ..ACT },
    ] },
    Edit { name: CURRENCY, kind: "", about: "Changes the currency all amounts are shown in. The amounts themselves stay as they are. `project_budget_status` says which one it is.", fields: [&[], &[]], acts: &[Act { needs: &["code"], covers: &["currency"], ..ACT }] },
    Edit { name: EXPORT, kind: "", about: "Makes an Excel file of the report, changes, orders and payments of one year.", fields: [&[], &[]], acts: &[Act { may: &["project", "year", "by", "spread", "text"], covers: &["export"], ..ACT }] },
    Edit { name: SAMPLE, kind: "", about: "Made-up projects to look around in.", fields: [&[], &[]], acts: &[
        Act { name: "load", does: "Adds three made-up projects.", covers: &["sample.load"], ..ACT },
        Act { name: "clear", does: "Removes the made-up projects with everything in them.", asks: true, covers: &["sample.clear"], ..ACT },
    ] },
    Edit { name: UNDO, kind: "", about: "Takes back one earlier call that changed something, when nothing in it changed since.", fields: [&[], &[]], acts: &[Act { needs: &["batch"], covers: &["undo"], ..ACT }] },
];

/// Methods no tool does the work of.
const LEFT_OUT: [(&str, &str); 4] = [
    ("rev", "The screen and the widget ask it every few seconds whether something has changed."),
    ("keep", "Remembers how the person left the screen: the open tab, which rows are folded, how the report is grouped. It holds nothing of the budgets."),
    ("read", "Finds rows in a pasted text or a file with the app's model, for a person to check in a table before saving. The assistant reads the text itself and adds the rows with the tool of their kind."),
    ("export.text", "Has the app's model write the sentences above the report, for a person to correct before saving. The assistant writes them itself from `project_budget_status` and gives them to `project_budget_export` as `text`."),
];

/// One table of the storage. `why` says why no tool reads it, or none changes it.
struct Table {
    name: &'static str,
    reads: &'static [&'static str],
    changes: &'static [&'static str],
    why: &'static str,
}

const DATA: [Table; 10] = [
    Table { name: "settings", reads: &[STATUS], changes: &[CURRENCY], why: "The tools read and change the currency. The rest is not of the budgets: counters, how the person left the screen, and a copy of the app's language and settings for the MCP server." },
    Table { name: "projects", reads: &[PROJECTS], changes: &[EDIT_PROJECT, SAMPLE, UNDO], why: "" },
    Table { name: "funds", reads: &[FUNDS], changes: &[EDIT_FUND, SAMPLE, UNDO], why: "" },
    Table { name: "accounts", reads: &[ACCOUNTS], changes: &[EDIT_ACCOUNT, SAMPLE, UNDO], why: "" },
    Table { name: "budgets", reads: &[BUDGETS, STATUS], changes: &[EDIT_BUDGET, EDIT_ACCOUNT, EDIT_PROJECT, SAMPLE, UNDO], why: "" },
    Table { name: "changes", reads: &[CHANGES, STATUS], changes: &[EDIT_CHANGE, EDIT_PROJECT, SAMPLE, UNDO], why: "" },
    Table { name: "change_lines", reads: &[CHANGES], changes: &[EDIT_CHANGE, EDIT_ACCOUNT, EDIT_PROJECT, SAMPLE, UNDO], why: "" },
    Table { name: "orders", reads: &[ORDERS, STATUS], changes: &[EDIT_ORDER, EDIT_SPEND, EDIT_ACCOUNT, EDIT_PROJECT, SAMPLE, UNDO], why: "" },
    Table { name: "spends", reads: &[SPENDS, STATUS], changes: &[EDIT_SPEND, EDIT_ORDER, EDIT_ACCOUNT, EDIT_PROJECT, SAMPLE, UNDO], why: "" },
    Table { name: "journal", reads: &[], changes: &[UNDO], why: "What each saved batch did, row by row, kept only to take it back. The rows themselves are read with the tools of their kind." },
];

/// An error for the assistant, in plain English.
fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn number(about: &str) -> Value {
    json!({ "type": "number", "description": about })
}

fn whole(about: &str) -> Value {
    json!({ "type": "integer", "description": about })
}

fn yes(about: &str) -> Value {
    json!({ "type": "boolean", "description": about })
}

fn one_of(names: &[&str], about: &str) -> Value {
    json!({ "type": "string", "enum": names, "description": about })
}

fn fiscal(about: &str) -> Value {
    json!({ "type": "integer", "minimum": 1900, "maximum": 2999, "description": about })
}

const PROJECT: &str = "Name or id.";
const ACCOUNT: &str = "Budget item: name, path (`Top > Lower`) or id. Amounts go only on the lowest items.";
const FUND: &str = "Where the money comes from: name or id.";
const YEAR: &str = "Fiscal year, the one it begins in. The current one when left out.";
const OVER: &str = "Only after the person said it may go below zero.";

/// The fields of a row, for `add` and `update`.
fn fields(kind: &str, names: &[&str]) -> Value {
    let line = schema(json!({ "account": text(ACCOUNT), "fund": text(FUND), "amount": number("Plus adds to the budget, minus takes away.") }), &["account", "fund", "amount"]);
    let all = json!({
        "project": text(PROJECT), "account": text(ACCOUNT), "fund": text(FUND), "day": text("YYYY-MM-DD. Today when left out of a new row."), "amount": number("Above 0."),
        "what": text("What it is for."), "vendor": text("Who is paid."), "refund": yes("Money that came back."),
        "order": whole("Id of the order it pays. The payment then takes the order's project, item, fund and year. 0 for none."),
        "reopen": yes("Open the closed order it pays again."), "no": text("Number of the order."),
        "title": text("Up to 200 letters."), "reason": text("Up to 500 letters."), "year": fiscal(YEAR),
        "move": yes("Moves money between items, so the lines of each fund add up to 0."), "lines": { "type": "array", "items": line, "minItems": 1, "maxItems": 1000, "description": "What each cell gets or gives. They replace all lines there were." },
        "name": text("Up to 60 letters."), "start_month": { "type": "integer", "minimum": 1, "maximum": 12, "description": "First month of its fiscal year. 1 when left out of a new project. It stays once the project has a budget or payments." },
        "parent": text("The item above it, name, path or id."), "side": one_of(&["out", "in"], "Without a parent: `out` for spending (default), `in` for income. An item under a parent is on the parent's side."),
        "carry": yes("Move the amounts of the parent to this new item."),
    });
    let mut out: Map<String, Value> = names.iter().map(|k| (k.to_string(), all[*k].clone())).collect();
    if kind == "account" && names.contains(&"parent") {
        out["name"]["description"] = json!("Up to 60 letters. Only the name can be changed later.");
    }
    schema(Value::Object(out), &[])
}

fn by() -> Value {
    one_of(&["account", "project", "fund"], "What the rows of the report stand for. `account` when left out.")
}

fn page() -> Value {
    json!({ "type": "integer", "minimum": 1, "description": "From 1." })
}

impl Edit {
    fn prop(&self, k: &str) -> Value {
        let cell = || schema(json!({ "account": text(ACCOUNT), "fund": text(FUND), "amount": number("0 clears the cell."), "was": number("The amount it replaces, `first` of `project_budget_budgets`. When it is another one by now, nothing happens.") }), &["account", "fund", "amount"]);
        match k {
            "items" => json!({ "type": "array", "items": fields(self.kind, self.fields[0]), "minItems": 1, "maxItems": MOST }),
            "values" => fields(self.kind, self.fields[1]),
            "id" => whole("From the tool that reads them."),
            "rev" => whole("From the tool that reads them."),
            "ids" => json!({ "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": MOST, "description": "From the tool that reads them." }),
            "direction" => one_of(&["up", "down"], "One step."),
            "allow_over" => yes(OVER),
            "project" if self.name == EXPORT => text("Name or id. All projects when left out."),
            "project" => text(PROJECT),
            "account" => text(ACCOUNT),
            "fund" => text(FUND),
            "year" => fiscal(YEAR),
            "cells" => json!({ "type": "array", "items": cell(), "minItems": 1, "maxItems": CELLS }),
            "day" => text("Day of the approval, YYYY-MM-DD, not after today. Today when left out."),
            "note" => text("Who approved it, or how."),
            "batch" => text("From the answer of the call to take back."),
            "by" => by(),
            "spread" => one_of(&export::SPREADS, "Adds a column for each fund with this amount."),
            "text" => text("Sentences to put above the report."),
            _ => text("Three letters of ISO 4217, such as KRW or USD."),
        }
    }

    /// `None` when nothing of it works outside the app.
    fn json(&self, outside: bool) -> Option<Value> {
        let acts: Vec<&Act> = self.acts.iter().filter(|a| !outside || !a.asks).collect();
        let marks = |names: &[&str]| names.iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ");
        let line = |a: &&Act| {
            let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs {}.", marks(a.needs)) };
            let may = if a.may.is_empty() { String::new() } else { format!(" Can take {}.", marks(a.may)) };
            format!("\n- `{}`: {}{needs}{may}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
        };
        let named = !acts.first()?.name.is_empty();
        let mut props = Map::new();
        if named {
            props.insert("action".into(), one_of(&acts.iter().map(|a| a.name).collect::<Vec<_>>(), "What to do."));
        }
        for k in acts.iter().flat_map(|a| a.needs.iter().chain(a.may)) {
            props.entry(*k).or_insert_with(|| self.prop(k));
        }
        let lines: String = if named { acts.iter().map(line).collect() } else { String::new() };
        let need = if named { &["action"][..] } else { acts[0].needs };
        let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
        let covers: BTreeSet<&str> = acts.iter().flat_map(|a| a.covers).copied().collect();
        let mut out = json!({ "name": self.name, "description": format!("{}{lines}", self.about), "inputSchema": schema(Value::Object(props), need),
            "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() }, "covers": covers });
        if !asking.is_empty() {
            out["ask"] = json!(asking);
        }
        Some(out)
    }

    /// The action a call names, once its arguments fit it.
    fn act(&self, a: &Value) -> Out<&Act> {
        let name = s(a, "action");
        let act = match self.acts {
            [only] if only.name.is_empty() => only,
            acts => acts.iter().find(|x| x.name == name).ok_or_else(|| tell(format!("`action` must be one of: {}", acts.iter().map(|x| x.name).collect::<Vec<_>>().join(", "))))?,
        };
        let who = if act.name.is_empty() { self.name } else { act.name };
        let takes: Vec<&str> = act.needs.iter().chain(act.may).copied().collect();
        if let Some(k) = a.as_object().into_iter().flatten().map(|(k, _)| k.as_str()).find(|k| !takes.contains(k) && (*k != "action" || act.name.is_empty())) {
            return Err(tell(format!("`{who}` does not take `{k}`. It takes: {}", if takes.is_empty() { "nothing else".into() } else { takes.join(", ") })));
        }
        if let Some(k) = act.needs.iter().find(|k| a[**k].is_null()) {
            return Err(tell(format!("`{who}` needs `{k}`")));
        }
        takes.iter().try_for_each(|k| fits(k, &a[*k], &self.prop(k)))?;
        Ok(act)
    }
}

/// Some assistants send `null` for every argument they do not use. No argument here gives `null` a meaning.
fn meant(v: &Value) -> Value {
    match v {
        Value::Object(o) => o.iter().filter(|(_, v)| !v.is_null()).map(|(k, v)| (k.clone(), meant(v))).collect::<Map<_, _>>().into(),
        Value::Array(a) => a.iter().map(meant).collect(),
        other => other.clone(),
    }
}

/// Texts that can be an id as well, so a whole number is fine.
const NAMED_BY_ID: [&str; 4] = ["project", "account", "fund", "parent"];

/// Refuses what a tool does not know, so that nothing asked for is left out in silence. Names and amounts are read where they are used.
fn fits(at: &str, v: &Value, schema: &Value) -> Out<()> {
    if v.is_null() {
        return Ok(());
    }
    if let Some(all) = schema["enum"].as_array().filter(|all| !all.contains(v)) {
        return Err(tell(format!("`{at}` must be one of: {}", all.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "))));
    }
    match schema["type"].as_str().unwrap_or_default() {
        "object" => {
            let props = &schema["properties"];
            for (k, x) in v.as_object().ok_or_else(|| tell(format!("`{at}` must be an object")))? {
                if props[k].is_null() {
                    return Err(tell(format!("`{at}` does not take `{k}`. It takes: {}", props.as_object().into_iter().flatten().map(|(k, _)| k.as_str()).collect::<Vec<_>>().join(", "))));
                }
                fits(k, x, &props[k])?;
            }
        }
        "array" => {
            let (least, most) = (schema["minItems"].as_u64().unwrap_or(0), schema["maxItems"].as_u64().unwrap_or(u64::MAX));
            let all = v.as_array().filter(|x| (least..=most).contains(&(x.len() as u64))).ok_or_else(|| tell(format!("`{at}` must be a list of {least} to {most}")))?;
            all.iter().try_for_each(|x| fits(at, x, &schema["items"]))?;
        }
        "integer" => {
            let (least, most) = (schema["minimum"].as_i64().unwrap_or(i64::MIN), schema["maximum"].as_i64().unwrap_or(i64::MAX));
            if !v.as_i64().is_some_and(|n| (least..=most).contains(&n)) {
                return Err(tell(if schema["minimum"].is_null() || schema["maximum"].is_null() { format!("`{at}` must be a whole number") } else { format!("`{at}` must be a whole number from {least} to {most}") }));
            }
        }
        "boolean" if !v.is_boolean() => return Err(tell(format!("`{at}` must be true or false"))),
        "string" if NAMED_BY_ID.contains(&at) && !(v.is_string() || v.is_i64()) => return Err(tell(format!("`{at}` must be a name or an id"))),
        "string" if !NAMED_BY_ID.contains(&at) && !v.is_string() => return Err(tell(format!("`{at}` must be text"))),
        _ => {}
    }
    Ok(())
}

fn reads() -> Vec<Value> {
    let tool = |name: &str, about: &str, props: Value, need: &[&str], covers: &[&str]| {
        json!({ "name": name, "description": about, "inputSchema": schema(props, need), "annotations": { "readOnlyHint": true, "destructiveHint": false }, "covers": covers })
    };
    let list = |name: &str, about: &str, props: Value, covers: &[&str]| tool(name, &format!("{about} 100 at a time; `next_page` is a number when more follow."), props, &[], covers);
    let q = |of: &str| text(&format!("Words of the {of}. All rows when left out."));
    let (under, any) = (text("This budget item and what is under it: name, path or id."), fiscal("Fiscal year, the one it begins in. All years when left out."));
    vec![
        tool(STATUS, "The budget report: budget, spent, ordered but not paid (`open`) and `left` for each budget item, project or fund, the cells that are short, and the changes that wait for approval. left = budget - spent - open. Waiting changes do not count yet. `spent_percent` is null where there is no budget.",
            json!({ "project": text("Name or id. All projects when left out."), "year": fiscal(YEAR), "by": by(), "account": text("Only this budget item and what is under it."), "fund": text("Only this fund."), "short_only": yes("Only cells with less than nothing left.") }), &[], &["state", "report", "cell", "brief"]),
        tool(CHECK, "Whether an amount can still be spent from a budget cell: what is left before and after, and when it is short, which items of the same project and fund could give the money.",
            json!({ "project": text(PROJECT), "account": text(ACCOUNT), "fund": text(FUND), "amount": number("What it would cost. 0 to see what is left."), "year": fiscal(YEAR) }), &["project", "account", "fund", "amount"], &["preview", "ask", "fill"]),
        list(PROJECTS, "The projects, with the `id` and `rev` that `project_budget_edit_project` needs, the first month of their fiscal year (`start_month`) and how many budgets, changes, orders and payments they hold (`used`).", json!({ "q": q("name"), "page": page() }), &["state"]),
        list(FUNDS, "The funds, with the `id` and `rev` that `project_budget_edit_fund` needs and how many amounts are on them (`used`).", json!({ "q": q("name"), "page": page() }), &["state"]),
        list(ACCOUNTS, "The budget items, with the `id` and `rev` that `project_budget_edit_account` needs, their `path`, and how many amounts are on them (`used`). Only items with `leaf` hold amounts. `side`: out is spending, in is income.", json!({ "q": q("name"), "account": under, "page": page() }), &["state"]),
        list(BUDGETS, "The budget of one year, cell by cell: the first budget (`first`), approved changes (`changes`), waiting changes that do not count yet (`wait`), and `budget` = first + changes. Cells without any of them are left out. `sums` has the same for all income (`in`) and all spending (`out`), whatever `side`, `account` and `fund` ask for.",
            json!({ "project": text("Name or id. All projects when left out."), "year": fiscal(YEAR), "side": one_of(&["out", "in"], "out: spending. in: income. Both when left out."), "account": under, "fund": text(FUND), "page": page() }), &["budget"]),
        list(CHANGES, "Budget changes with their lines, waiting ones first, with the `id` and `rev` that `project_budget_edit_change` needs. `up` and `down` add up the spending lines only. With `id` one change, and for each line the budget of the cell before and after its approval; spending lines also have what is left before and after.",
            json!({ "id": whole("One change. Leave the other filters out."), "q": text("Words of the title, reason or approval note, or an amount."), "project": text(PROJECT), "year": any, "account": under, "fund": text(FUND), "status": one_of(&["wait", "ok"], "ok: approved."), "page": page() }), &["changes", "change", "find"]),
        list(ORDERS, "Orders, the newest first, with the `id` and `rev` that `project_budget_edit_order` needs, what is `paid` and what is `left` to pay. `shown` is open, paid (nothing left to pay), closed or canceled; a closed or canceled order has 0 left. `left_sum` adds up all orders found. With `id` one order and its payments (`list`).",
            json!({ "id": whole("One order. Leave the other filters out."), "q": text("Words of the content, vendor or number, or an amount."), "project": text(PROJECT), "year": any, "account": under, "fund": text(FUND), "status": one_of(&["open", "paid", "closed", "canceled"], "As in `shown`."), "page": page() }), &["orders", "order", "find"]),
        list(SPENDS, "Payments, the newest first, with the `id` and `rev` that `project_budget_edit_spend` needs. `sum` adds up all payments found, with refunds taken off. A vendor's last payment shows where the next one probably goes.",
            json!({ "q": text("Words of the content, vendor or number, or an amount."), "project": text(PROJECT), "year": any, "account": under, "fund": text(FUND), "from": text("First day, YYYY-MM-DD."), "to": text("Last day, YYYY-MM-DD."), "page": page() }), &["spends", "vendor", "find"]),
    ]
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let mut all: Vec<Value> = reads().into_iter().chain(EDITS.iter().filter_map(|e| e.json(outside))).collect();
    if outside {
        all.iter_mut().filter_map(Value::as_object_mut).for_each(|t| _ = t.remove("covers"));
    }
    all
}

/// The part of the answer to `activate` that says what the assistant can do, and what a person must allow first.
pub fn contract() -> Value {
    let asks: BTreeSet<&str> = EDITS.iter().flat_map(|e| e.acts).filter(|a| a.asks).flat_map(|a| a.covers).copied().collect();
    let left_out: Map<String, Value> = LEFT_OUT.iter().map(|(m, why)| (m.to_string(), json!(why))).collect();
    let data: Map<String, Value> = DATA.iter().map(|t| (t.name.to_string(), json!({ "reads": t.reads, "changes": t.changes, "why": t.why }))).collect();
    json!({ "tools": list(false), "asks": asks, "left_out": left_out, "data": data })
}

// ---------- names and amounts ----------

/// The hundredths of a plain number.
fn hundredths(v: &Value) -> Out<i64> {
    let n = v.as_f64().or_else(|| v.as_str()?.replace(',', "").trim().parse().ok()).ok_or_else(|| tell(format!("`{v}` is not an amount")))?;
    let cents = (n * 100.0).round();
    if (n * 100.0 - cents).abs() > 1e-3 {
        return Err(tell(format!("`{v}` has more than two decimals")));
    }
    if cents.abs() > edit::ONE_MAX as f64 {
        return Err(tell(format!("`{v}` is too large")));
    }
    Ok(cents as i64)
}

fn plain(v: i64) -> Value {
    if v % 100 == 0 { json!(v / 100) } else { json!(v as f64 / 100.0) }
}

/// Writes amounts as plain numbers and puts names beside the ids.
fn shown(base: &Base, v: &mut Value) {
    const MONEY: [&str; 20] = ["first", "left_sum", "amount", "budget", "spent", "open", "left", "paid", "base", "changes", "wait", "up", "down", "now", "was", "budget_before", "budget_after", "left_before", "left_after", "sum"];
    match v {
        Value::Array(all) => all.iter_mut().for_each(|x| shown(base, x)),
        Value::Object(row) => {
            // Income has nothing left to spend.
            if row.get("side").is_some_and(|v| v == IN) {
                row.retain(|k, _| k != "left_before" && k != "left_after");
            }
            if let Some(month) = row.remove("start") {
                row.insert("start_month".into(), month);
            }
            for (k, x) in row.iter_mut() {
                match x.as_i64() {
                    Some(n) if MONEY.contains(&k.as_str()) => *x = plain(n),
                    _ => shown(base, x),
                }
            }
            let of = |k: &str| row.get(k).and_then(Value::as_i64);
            let names = [
                ("project_name", of("project").and_then(|p| base.project(p)).map(|p| p.name.clone())),
                ("account_name", of("account").filter(|x| base.account(*x).is_some()).map(|x| path(base, x))),
                ("fund_name", of("fund").and_then(|f| base.fund(f)).map(|f| f.name.clone())),
            ];
            row.extend(names.into_iter().filter_map(|(k, n)| Some((k.to_string(), json!(n?)))));
        }
        _ => {}
    }
}

fn path(base: &Base, account: i64) -> String {
    base.line(account).iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(" > ")
}

/// The one row `v` names, by name, by path or by id. `all`: id, name, path.
fn named(what: &str, v: &Value, all: &[(i64, String, String)]) -> Out<i64> {
    let said = v.as_str().map_or_else(|| v.to_string(), |t| t.split('>').map(str::trim).collect::<Vec<_>>().join(" > "));
    let same = |t: &String| t.to_lowercase() == said.to_lowercase();
    let list = |rows: &[&(i64, String, String)]| {
        let some = rows.iter().take(NAMES).map(|(id, _, path)| format!("{path} (id {id})")).collect::<Vec<_>>().join("; ");
        if rows.len() > NAMES { format!("{some}; and {} more", rows.len() - NAMES) } else { some }
    };
    let hits: Vec<_> = all.iter().filter(|(_, name, path)| v.is_string() && (same(name) || same(path))).collect();
    match hits[..] {
        [one] => Ok(one.0),
        [] => match said.parse::<i64>().ok().and_then(|n| all.iter().find(|(id, ..)| *id == n)) {
            Some(one) => Ok(one.0),
            None if all.is_empty() => Err(tell(format!("There is no {what} to use yet. Add one first."))),
            None => Err(tell(format!("No {what} `{said}` can be used here. There are: {}", list(&all.iter().collect::<Vec<_>>())))),
        },
        _ => Err(tell(format!("More than one {what} is called `{said}`. Use the id: {}", list(&hits)))),
    }
}

fn project(base: &Base, v: &Value) -> Out<i64> {
    named("project", v, &base.projects.iter().map(|p| (p.id, p.name.clone(), p.name.clone())).collect::<Vec<_>>())
}

fn fund(base: &Base, v: &Value) -> Out<i64> {
    named("fund", v, &base.funds.iter().map(|f| (f.id, f.name.clone(), f.name.clone())).collect::<Vec<_>>())
}

fn account(base: &Base, v: &Value, fits: impl Fn(&Account) -> bool) -> Out<i64> {
    named("budget item", v, &base.accounts.iter().filter(|x| fits(x)).map(|x| (x.id, x.name.clone(), path(base, x.id))).collect::<Vec<_>>())
}

/// The filters of a reading call, as ids. A name that is not there is an error, not an empty answer.
fn filters(base: &Base, a: &Value) -> Out<(Option<i64>, Option<i64>, Option<i64>)> {
    let given = |k: &str| Some(&a[k]).filter(|v| !v.is_null() && *v != "" && *v != 0);
    Ok((
        given("project").map(|v| project(base, v)).transpose()?,
        given("account").map(|v| account(base, v, |_| true)).transpose()?,
        given("fund").map(|v| fund(base, v)).transpose()?,
    ))
}

fn year(base: &Base, a: &Value, project: i64) -> i64 {
    int(a, "year").unwrap_or_else(|| views::this_year(base, project))
}

/// What the assistant sent as the row the screen would send, over `old`.
fn row(base: &Base, kind: &str, sent: &Value, old: Value) -> Out<Value> {
    let mut to = old;
    let pays = kind == "spend" || kind == "order";
    for (k, v) in sent.as_object().into_iter().flatten().filter(|(_, v)| !v.is_null()) {
        let (k, v) = match k.as_str() {
            "project" => ("project", json!(project(base, v)?)),
            "account" => ("account", json!(account(base, v, |x| base.leaf(x.id) && (!pays || x.side == OUT))?)),
            "fund" => ("fund", json!(fund(base, v)?)),
            "parent" => ("parent", json!(account(base, v, |_| true)?)),
            "amount" => ("amount", json!(hundredths(v)?)),
            "start_month" => ("start", v.clone()),
            "move" => ("kind", json!(if v == true { "move" } else { "adjust" })),
            "lines" => ("lines", v.as_array().into_iter().flatten().map(|l| row(base, "change", l, json!({}))).collect::<Out<Value>>()?),
            k => (k, v.clone()),
        };
        to[k] = v;
    }
    Ok(to)
}

// ---------- reading ----------

fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

fn status(app: &App, c: &Connection, a: &Value) -> Rpc {
    let base = Base::load(c)?;
    let (project, account, fund) = filters(&base, a)?;
    let at = project.unwrap_or(0);
    let year = year(&base, a, at);
    let mut all = views::report(c, &json!({ "project": at, "year": year, "by": a["by"], "short": a["short_only"], "account": account, "fund": fund }))?;
    let asked = |k: &Key| account.is_none_or(|t| base.within(k.account, t)) && fund.is_none_or(|f| k.fund == f);
    let mine = |k: &Key| pays(&base, k) && asked(k);
    let mut waits = views::changes(c, "h.status = 'wait' AND (?1 IS NULL OR h.project = ?1) AND h.year = ?2", (project, year))?;
    waits.retain(|h| h.lines.iter().any(|l| asked(&Key { project: h.project, account: l.account, fund: l.fund })));
    let short: Vec<Value> = cells(c, project, year)?.iter().filter(|(k, v)| mine(k) && v.left() < 0).map(|(k, v)| json!({ "cell": cell_name(&base, k), "left": v.left() })).collect();
    let tidy = |r: &mut Value| {
        let rate = r["rate"].as_i64();
        if let Some(r) = r.as_object_mut() {
            r.retain(|k, v| !v.is_null() && !["key", "rate", "funds", "path"].contains(&k.as_str()));
            r.insert("spent_percent".into(), json!(rate.map(|v| v as f64 / 10.0)));
        }
    };
    let rows = all["rows"].as_array_mut().map(std::mem::take).unwrap_or_default();
    let n = rows.len();
    let rows: Vec<Value> = rows.into_iter().take(ROWS).map(|mut r| { tidy(&mut r); r }).collect();
    tidy(&mut all["total"]);
    let mut out = json!({ "year": year, "currency": views::currency(c, &app.lang())?, "total": all["total"], "rows": rows, "n": n, "rows_left_out": n - rows.len(), "short_cells": short,
        "waiting": { "adds": all["wait"], "changes": waits.iter().take(MOST).map(|h| h.json(&base)).collect::<Vec<_>>(), "n": waits.len() } });
    out["waiting"]["adds"] = plain(all["wait"].as_i64().unwrap_or(0));
    shown(&base, &mut out);
    done(format!("{year}: budget {}, spent {}, ordered but not paid {}, left {}. {} short, {} changes waiting.", out["total"]["budget"], out["total"]["spent"], out["total"]["open"], out["total"]["left"], short.len(), waits.len()), out)
}

fn check(c: &Connection, a: &Value) -> Rpc {
    let base = Base::load(c)?;
    let k = Key { project: project(&base, &a["project"])?, account: account(&base, &a["account"], |x| base.leaf(x.id) && x.side == OUT)?, fund: fund(&base, &a["fund"])? };
    let (amount, year) = (hundredths(&a["amount"])?, year(&base, a, k.project));
    if amount < 0 {
        return Err(tell("`amount` must be 0 or more"));
    }
    let before = cells(c, Some(k.project), year)?.get(&k).copied().unwrap_or_default();
    let after = before.left() - amount;
    let (short, lines, rest) = advise::fill_plan(c, &base, k.project, year, k.account, k.fund, amount)?;
    let from: Vec<Value> = lines.iter().map(|(x, v)| json!({ "account": x, "amount": v })).collect();
    let mut out = json!({ "cell": cell_name(&base, &k), "year": year, "ok": after >= 0, "budget": before.budget(), "spent": before.spent, "open": before.open, "left_before": before.left(), "left_after": after });
    if short > 0 {
        (out["short_by"], out["could_move_from"], out["still_short"]) = (plain(short), json!(from), plain(rest));
    }
    shown(&base, &mut out);
    let said = if after >= 0 { format!("Yes. {} would be left in {}.", plain(after), out["cell"]) } else { format!("No. {} is short by {}.", out["cell"], plain(-after)) };
    done(said, out)
}

/// One page of what was found, with `more` beside it.
fn paged(base: &Base, a: &Value, rows: Vec<Value>, more: Value) -> Rpc {
    let (n, page) = (rows.len(), int(a, "page").unwrap_or(1).clamp(1, 1_000_000) as usize);
    let mut out = more;
    out["rows"] = rows.into_iter().skip((page - 1) * MOST).take(MOST).collect();
    (out["n"], out["next_page"]) = (json!(n), json!((page * MOST < n).then_some(page + 1)));
    shown(base, &mut out);
    done(format!("{n} found."), out)
}

fn budgets(c: &Connection, a: &Value) -> Rpc {
    let base = Base::load(c)?;
    let (project, account, fund) = filters(&base, a)?;
    let (year, side) = (year(&base, a, project.unwrap_or(0)), s(a, "side"));
    let (mut sums, mut rows) = ([[0; 4]; 2], vec![]);
    for (k, v) in cells(c, project, year)? {
        let four = [v.base, v.changes, v.wait, v.budget()];
        let of = if pays(&base, &k) { OUT } else { IN };
        sums[usize::from(of == IN)].iter_mut().zip(four).for_each(|(sum, v)| *sum += v);
        let mine = (side.is_empty() || side == of) && account.is_none_or(|t| base.within(k.account, t)) && fund.is_none_or(|f| f == k.fund);
        if mine && four[..3] != [0; 3] {
            rows.push(json!({ "project": k.project, "account": k.account, "fund": k.fund, "side": of, "first": v.base, "changes": v.changes, "wait": v.wait, "budget": v.budget() }));
        }
    }
    let sum = |[first, changes, wait, budget]: [i64; 4]| json!({ "first": first, "changes": changes, "wait": wait, "budget": budget });
    paged(&base, a, rows, json!({ "year": year, "sums": { "out": sum(sums[0]), "in": sum(sums[1]) } }))
}

fn find(c: &Connection, kind: &str, a: &Value) -> Rpc {
    let base = Base::load(c)?;
    if let Some(id) = int(a, "id") {
        if let Some((k, _)) = a.as_object().into_iter().flatten().find(|(k, v)| *k != "id" && !v.is_null()) {
            return Err(tell(format!("`id` gives one row: leave `{k}` out")));
        }
        let mut one = there(c, kind, id)?;
        if kind == "order" {
            one = views::order_view(c, id)?;
        }
        shown(&base, &mut one);
        return done("1 found.", one);
    }
    let (project, account, fund) = filters(&base, a)?;
    let (q, year, status) = (Query::new(&s(a, "q")), int(a, "year"), s(a, "status"));
    let (from, to) = (s(a, "from"), s(a, "to"));
    if let Some(k) = ["from", "to"].into_iter().find(|k| !s(a, k).is_empty() && !dates::valid(&s(a, k))) {
        return Err(tell(format!("`{k}` must be a day, YYYY-MM-DD")));
    }
    let cell = |k: &Key| account.is_none_or(|t| base.within(k.account, t)) && fund.is_none_or(|f| f == k.fund);
    let at = |p: i64, y: i64, st: &str| project.is_none_or(|x| x == p) && year.is_none_or(|x| x == y) && (status.is_empty() || status == st);
    let named = |rows: Vec<Value>| rows.into_iter().filter(|r| q.hits(&[r["name"].as_str().unwrap_or_default()], &[])).collect::<Vec<_>>();
    let mut more = json!({});
    let rows: Vec<Value> = match kind {
        "spend" => {
            let mut all = views::spends(c, "1", [])?;
            all.retain(|x| at(x.key.project, x.year, "") && cell(&x.key) && (from.is_empty() || x.day >= from) && (to.is_empty() || x.day <= to) && q.hits(&[&x.what, &x.vendor, &x.no()], &[x.amount]));
            more["sum"] = json!(all.iter().map(views::Spend::net).sum::<i64>());
            all.iter().map(views::Spend::json).collect()
        }
        "order" => {
            let mut all = views::orders(c, "1", [])?;
            all.retain(|x| at(x.key.project, x.year, x.shown()) && cell(&x.key) && q.hits(&[&x.what, &x.vendor, &x.no], &[x.amount]));
            more["left_sum"] = json!(all.iter().map(views::Order::left).sum::<i64>());
            all.iter().map(views::Order::json).collect()
        }
        "change" => {
            let fits = |h: &&views::Change| {
                let amounts: Vec<i64> = h.lines.iter().map(|l| l.amount).collect();
                let touches = h.lines.iter().any(|l| cell(&Key { project: h.project, account: l.account, fund: l.fund }));
                at(h.project, h.year, &h.status) && touches && q.hits(&[&h.title, &h.reason, &h.approve_note], &amounts)
            };
            let full = |h: &views::Change| {
                let mut v = h.json(&base);
                v["lines"] = h.lines.iter().map(|l| json!({ "account": l.account, "fund": l.fund, "amount": l.amount })).collect();
                v
            };
            views::changes(c, "1", [])?.iter().filter(fits).map(full).collect()
        }
        "project" => named(views::projects(c, &base)?),
        "fund" => named(views::funds(c, &base)?),
        _ => {
            let mut rows = named(views::accounts(c, &base)?);
            rows.retain(|r| account.is_none_or(|t| r["id"].as_i64().is_some_and(|x| base.within(x, t))));
            rows.iter_mut().for_each(|r| r["path"] = json!(path(&base, r["id"].as_i64().unwrap_or(0))));
            rows
        }
    };
    paged(&base, a, rows, more)
}

// ---------- changing ----------

type Work = Box<dyn FnOnce(&Pen) -> Rpc>;

struct Plan {
    title: String,
    rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    stamp: String,
    work: Work,
}

fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

fn ids(a: &Value) -> BTreeSet<i64> {
    a["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect()
}

fn there(c: &Connection, kind: &str, id: i64) -> Rpc {
    views::one(c, kind, id)?.ok_or_else(|| tell(format!("There is no {kind} {id}. Nothing was changed.")))
}

/// What an action a person approves would do now. The card is in `lang`, the language the person reads.
fn plan(c: &Connection, kind: &'static str, act: &Act, a: &Value, texts: &Texts, lang: &str) -> Out<Plan> {
    let base = Base::load(c)?;
    let say = |key: &str, vars: &[(&str, String)]| texts.t(lang, key, vars);
    let money = |v: i64| amounts::show(v, lang);
    let from_to = |cell: String, before: i64, after: i64| say("card.from_to", &[("cell", cell), ("before", money(before)), ("after", money(after))]);
    let some = |mut lines: Vec<String>, most: usize| {
        let more = lines.len().saturating_sub(most);
        lines.truncate(most);
        if more > 0 {
            lines.push(say("card.more", &[("n", more.to_string())]));
        }
        if lines.is_empty() { say("card.none", &[]) } else { lines.join("\n") }
    };
    Ok(match act.name {
        "set" => {
            let at = project(&base, &a["project"])?;
            let year = year(&base, a, at);
            let given: Vec<&Value> = a["cells"].as_array().into_iter().flatten().collect();
            let all = cells(c, Some(at), year)?;
            let (mut set, mut lines, mut seen) = (vec![], vec![], BTreeSet::new());
            for x in given {
                let k = Key { project: at, account: account(&base, &x["account"], |x| base.leaf(x.id))?, fund: fund(&base, &x["fund"])? };
                if !seen.insert(k) {
                    return Err(tell(format!("{} is in `cells` twice", cell_name(&base, &k))));
                }
                let (now, to) = (all.get(&k).map_or(0, |v| v.base), hundredths(&x["amount"])?);
                let was = if x["was"].is_null() { now } else { hundredths(&x["was"])? };
                lines.push(from_to(cell_name(&base, &k), now, to));
                set.push(json!({ "account": k.account, "fund": k.fund, "amount": to, "was": was, "now": now }));
            }
            let args = json!({ "project": at, "year": year, "cells": set });
            let rows = vec![(say("top.year", &[]), year.to_string()), (say("card.cells", &[]), lines.join("\n"))];
            Plan { title: say("card.budget", &[]), rows, stamp: stamp(&args.to_string()), work: Box::new(move |pen| edit::budget_save(pen, &args)) }
        }
        "approve" | "unapprove" => {
            let approve = act.name == "approve";
            let h = views::change(c, id(a, "id").unwrap_or(0))?.ok_or_else(|| tell("There is no such change."))?;
            if h.ok() == approve {
                return Err(tell(if approve { "This change is approved already." } else { "This change is not approved." }));
            }
            let seen = views::detail(c, &base, &h)?;
            let (mut lines, mut shorts) = (vec![], vec![]);
            for l in seen["lines"].as_array().into_iter().flatten() {
                let n = |k: &str| l[k].as_i64().unwrap_or(0);
                let k = Key { project: h.project, account: n("account"), fund: n("fund") };
                let (from, to) = if approve { ("before", "after") } else { ("after", "before") };
                let ends = |of: &str| (n(&format!("{of}_{from}")), n(&format!("{of}_{to}")));
                let ((before, after), (left, less)) = (ends("budget"), ends("left"));
                lines.push(from_to(cell_name(&base, &k), before, after));
                if less < 0 && less < left {
                    shorts.push(format!("{}: {}", cell_name(&base, &k), money(less)));
                }
            }
            let day = if !approve { h.approved_on.clone() } else if a["day"].is_null() { dates::today() } else { s(a, "day") };
            let rows = vec![(say("card.title", &[]), h.title.clone()), (say("card.day", &[]), day.clone()), (say("card.cells", &[]), some(lines, CELLS)), (say("card.short", &[]), some(shorts, CELLS))];
            // The card names the cells that run short, so a yes to it is a yes to them.
            let args = json!({ "id": h.id, "rev": h.rev, "day": day, "note": s(a, "note"), "over_ok": true });
            let work: Work = if approve { Box::new(move |pen| edit::change_approve(pen, &args)) } else { Box::new(move |pen| edit::change_unapprove(pen, &args)) };
            Plan { title: say(if approve { "card.approve" } else { "card.unapprove" }, &[]), rows, stamp: stamp(&(seen.to_string(), day)), work }
        }
        "delete" => {
            let found = ids(a).into_iter().map(|x| there(c, kind, x)).collect::<Out<Vec<Value>>>()?;
            let name = |r: &Value| match kind {
                "spend" | "order" => format!("{} · {} · {}", s(r, "day"), s(r, "what"), money(int(r, "amount").unwrap_or(0))),
                "change" => s(r, "title"),
                "account" => path(&base, int(r, "id").unwrap_or(0)),
                _ => s(r, "name"),
            };
            let mut rows = vec![(say("card.count", &[]), found.len().to_string()), (say("card.which", &[]), some(found.iter().map(name).collect(), NAMED))];
            let mut under = 0;
            if kind == "project" {
                for r in &found {
                    under += edit::usage(c, "project", int(r, "id").unwrap_or(0))?.iter().filter_map(|u| u["n"].as_i64()).sum::<i64>();
                }
                rows.push((say("card.together", &[]), under.to_string()));
            }
            let args = json!({ "kind": kind, "ids": found.iter().map(|r| r["id"].clone()).collect::<Vec<_>>() });
            let title = say(if kind == "project" { "card.delete_project" } else { "card.delete" }, &[]);
            Plan { title, rows, stamp: stamp(&(json!(found).to_string(), under)), work: Box::new(move |pen| edit::delete(pen, &args)) }
        }
        _ => {
            let names: Vec<String> = base.projects.iter().filter(|p| p.sample).map(|p| p.name.clone()).collect();
            if names.is_empty() {
                return Err(tell("There is no sample to remove."));
            }
            let own = sample::own(c)?;
            let stamp = stamp(&(&names, own));
            let rows = vec![(say("card.which", &[]), some(names, NAMED)), (say("card.own", &[]), if own == 0 { say("card.none", &[]) } else { own.to_string() })];
            Plan { title: say("card.clear_sample", &[]), rows, stamp, work: Box::new(|pen| sample::clear(pen, &json!({ "force": true }))) }
        }
    })
}

fn add(app: &App, kind: &str, a: &Value) -> Rpc {
    let none = vec![];
    let items = a["items"].as_array().unwrap_or(&none);
    let e = app.env();
    let one = |pen: &Pen, item: &Value| -> Out<Value> {
        let base = Base::load(pen.c)?;
        let mut x = row(&base, kind, item, json!({}))?;
        if x["day"].is_null() {
            x["day"] = json!(dates::today());
        }
        if kind == "change" && x["year"].is_null() {
            x["year"] = json!(views::this_year(&base, int(&x, "project").unwrap_or(0)));
        }
        x["over_ok"] = json!(true);
        save(pen, kind, &x).map(|v| v["ids"][0].clone())
    };
    let out = app.write(|pen| {
        let mut years = BTreeSet::new();
        for x in items.iter().filter(|_| kind == "spend" || kind == "order") {
            let day = if x["day"].is_null() { json!(dates::today()) } else { x["day"].clone() };
            years.extend(edit::reach(pen.c, "spends", &json!({ "day": day, "order": x["order"] }))?);
        }
        edit::guarded(pen.c, years, flag(a, "allow_over"), || {
            let mut ids = vec![];
            for (n, x) in items.iter().enumerate() {
                ids.push(one(pen, x).map_err(|f| if f.0 == STOP { f } else { tell(format!("Nothing was saved. Item {}: {}", n + 1, worded(f, &e.texts, &e.lang).1)) })?);
            }
            Ok(json!({ "ids": ids }))
        })
    })?;
    answer(app, out, &format!("{} added.", items.len()))
}

fn save(pen: &Pen, kind: &str, x: &Value) -> Rpc {
    match kind {
        "spend" => edit::spend_save(pen, x),
        "order" => edit::order_save(pen, x),
        "change" => edit::change_save(pen, x),
        "project" => edit::project_save(pen, x),
        "account" => edit::account_save(pen, x),
        _ => edit::fund_save(pen, x),
    }
}

/// A payment of an order cannot leave the order's cell.
fn tied(spend: &Value) -> Fault {
    tell(format!("Payment {} pays order {}, so it stays in the order's project, item and fund. Change the order, or `update` the payment with `order`: 0 to take it off.", spend["id"], spend["order"]))
}

fn update(pen: &Pen, kind: &str, a: &Value) -> Rpc {
    let base = Base::load(pen.c)?;
    let old = there(pen.c, kind, id(a, "id").unwrap_or(0))?;
    let values = &a["values"];
    if values.as_object().is_none_or(|v| v.is_empty()) {
        return Err(tell("`values` must hold what to change"));
    }
    if id(&old, "order").is_some() && values["order"].is_null() && ["project", "account", "fund"].iter().any(|k| !values[*k].is_null()) {
        return Err(tied(&old));
    }
    let mut x = row(&base, kind, values, old)?;
    (x["rev"], x["over_ok"]) = (a["rev"].clone(), a["allow_over"].clone());
    save(pen, kind, &x)
}

/// Payments to another item or fund, stopped like any other payment when that one runs short.
fn move_spends(pen: &Pen, a: &Value) -> Rpc {
    let base = Base::load(pen.c)?;
    let (_, _, to) = filters(&base, &json!({ "fund": a["fund"] }))?;
    let item = Some(&a["account"]).filter(|v| !v.is_null()).map(|v| account(&base, v, |x| base.leaf(x.id) && x.side == OUT)).transpose()?;
    if item.is_none() && to.is_none() {
        return Err(tell("`move` needs `account`, `fund` or both"));
    }
    let ids = ids(a);
    let rows = ids.iter().map(|x| there(pen.c, "spend", *x)).collect::<Out<Vec<_>>>()?;
    let years = rows.iter().map(|x| x["year"].as_i64().unwrap_or(0)).collect();
    let out = edit::guarded(pen.c, years, flag(a, "allow_over"), || edit::spends_move(pen, &json!({ "ids": ids, "account": item, "fund": to })))?;
    match rows.iter().find(|x| id(x, "order").is_some()) {
        Some(x) if out["n"] == 0 => Err(tied(x)),
        _ => Ok(out),
    }
}

/// What a call that saved, or could not, tells the assistant.
fn answer(app: &App, out: Value, said: &str) -> Rpc {
    if out["stop"].is_null() {
        return done(said, out);
    }
    let base = Base::load(&app.db()?)?;
    let list = |key: &str| out["cells"].as_array().into_iter().flatten().map(|x| format!("{} ({})", s(x, "name"), plain(int(x, key).unwrap_or(0)))).collect::<Vec<_>>().join("; ");
    Err(tell(match s(&out, "stop").as_str() {
        "short" => {
            let cells: Vec<Value> = out["cells"].as_array().into_iter().flatten().map(|x| json!({ "cell": x["name"], "short_by": plain(-int(x, "left").unwrap_or(0)) })).collect();
            return done("Nothing was saved: the money left is not enough. Tell the person how much is short, and call again with `allow_over`: true only when they agree.", json!({ "saved": false, "short": cells }));
        }
        "negative" => format!("Nothing was saved. The budget would go below zero in: {}", list("amount")),
        "conflict" => {
            let mut now = out["now"].clone();
            shown(&base, &mut now);
            format!("Nothing was saved: the row changed since that `rev`. It is now: {now}")
        }
        "clash" => {
            let at = |x: &Value| base.account(int(x, "account").unwrap_or(0)).map_or("", |a| a.name.as_str()).to_string();
            let cells = out["cells"].as_array().into_iter().flatten().map(|x| format!("{} is {}", at(x), plain(int(x, "now").unwrap_or(0)))).collect::<Vec<_>>();
            format!("Nothing was saved: another amount is there than `was` says. {}", cells.join("; "))
        }
        "order_closed" => format!("Nothing was saved: order {} ({}) is closed or canceled. Ask the person, and call again with `reopen`: true to open it again.", out["order"]["id"], s(&out["order"], "what")),
        "carry" => format!("Nothing was saved: `{}` holds amounts, and they would move to the new item under it. Ask the person, and call again with `carry`: true.", s(&out, "name")),
        "used" => {
            let by = out["by"].as_array().into_iter().flatten().map(|x| format!("{} {}", x["n"], s(x, "what"))).collect::<Vec<_>>();
            format!("Nothing was deleted: it is in use ({}).", by.join(", "))
        }
        "stale" => "Nothing was taken back: something in it changed since, or it is too old.".into(),
        _ => "Nothing was saved: the row was deleted meanwhile.".into(),
    }))
}

/// The screen's error texts, for faults that carry only a key.
fn worded(f: Fault, texts: &Texts, lang: &str) -> Fault {
    if f.1.starts_with("error.") { Fault(f.0, texts.t(lang, &f.1, &[])) } else { f }
}

fn edit(app: &App, tool: &Edit, a: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let (act, kind) = (tool.act(a)?, tool.kind);
    let e = app.env();
    if act.asks {
        if outside {
            return Err(tell(format!("`{}` works only in a conversation inside the app, where the user can approve it", act.name)));
        }
        let out = app.write(|pen| {
            let plan = plan(pen.c, kind, act, a, &e.texts, &e.lang)?;
            if given != Some(&json!(plan.stamp)) {
                return Err(tell(if given.is_some() {
                    "What this would change is no longer what the user approved, so nothing was done. Call it again to show a new card."
                } else {
                    "This needs the user's approval on a card in the app. Nothing was done."
                }));
            }
            (plan.work)(pen)
        })?;
        return answer(app, out, "Done.");
    }
    let state = |to: &str| {
        app.write(|pen| {
            let now = there(pen.c, "order", id(a, "id").unwrap_or(0))?;
            edit::order_state(pen, &json!({ "id": now["id"], "rev": now["rev"], "to": to }))
        })
    };
    let out = match (tool.name, act.name) {
        (_, "add") => return add(app, kind, a),
        (_, "update") => app.write(|pen| update(pen, kind, a))?,
        (EDIT_SPEND, _) => app.write(|pen| move_spends(pen, a))?,
        (_, "move") => app.write(|pen| {
            there(pen.c, kind, id(a, "id").unwrap_or(0))?;
            edit::shift(pen, &json!({ "kind": kind, "id": a["id"], "dir": if a["direction"] == "up" { -1 } else { 1 } }))
        })?,
        (EDIT_ACCOUNT, _) => app.write(|pen| edit::starter(pen, &e))?,
        (_, "close") => state("closed")?,
        (_, "cancel") => state("canceled")?,
        (_, "reopen") => state("open")?,
        (UNDO, _) => app.tx(|c| journal::undo(c, &s(a, "batch")))?,
        (SAMPLE, _) => app.write(|pen| sample::load(pen, &e, &dates::today()))?,
        (CURRENCY, _) => {
            let code = s(a, "code");
            if code.len() != 3 || !code.bytes().all(|b| b.is_ascii_uppercase()) {
                return Err(tell("`code` must be three capital letters, such as KRW"));
            }
            app.tx(|c| edit::currency(c, a))?;
            return done(format!("Amounts are shown in {code}."), json!({ "currency": code }));
        }
        _ => return export(app, a, outside),
    };
    let said = match (out["added"].as_bool(), out["batch"].is_null() && tool.name != UNDO) {
        (Some(true), _) => "Sample projects added. They are made up.",
        (Some(false), _) => "The sample is there already.",
        (_, true) => "Nothing to change: it is like that already.",
        _ => "Done.",
    };
    answer(app, out, said)
}

fn export(app: &App, a: &Value, outside: bool) -> Rpc {
    let base = Base::load(&app.db()?)?;
    let at = filters(&base, &json!({ "project": a["project"] }))?.0.unwrap_or(0);
    let made = export::make(app, &json!({ "project": at, "year": year(&base, a, at), "by": a["by"], "spread": a["spread"], "text": a["text"] }))?;
    if outside {
        let paths: Vec<String> = made["files"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|f| app.env().data.join(f).to_string_lossy().into()).collect();
        return done("The file is made.", json!({ "paths": paths }));
    }
    Ok(json!({ "summary": "The file is saved in Downloads.", "files": made["files"], "result": { "names": made["names"] } }))
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    let args = &meant(args);
    let run = || {
        if let Some(tool) = EDITS.iter().find(|e| e.name == name) {
            return edit(app, tool, args, stamp, outside);
        }
        let reads = reads();
        let tool = reads.iter().find(|t| t["name"] == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
        fits(name, args, &tool["inputSchema"])?;
        if let Some(k) = tool["inputSchema"]["required"].as_array().into_iter().flatten().filter_map(Value::as_str).find(|k| args[*k].is_null()) {
            return Err(tell(format!("`{name}` needs `{k}`")));
        }
        let c = app.db()?;
        match name {
            STATUS => status(app, &c, args),
            CHECK => check(&c, args),
            BUDGETS => budgets(&c, args),
            PROJECTS => find(&c, "project", args),
            FUNDS => find(&c, "fund", args),
            ACCOUNTS => find(&c, "account", args),
            CHANGES => find(&c, "change", args),
            ORDERS => find(&c, "order", args),
            _ => find(&c, "spend", args),
        }
    };
    let e = app.env();
    run().map_err(|f| worded(f, &e.texts, &e.lang))
}

/// What the person reads before allowing a call. The work is tried first and thrown away: nobody is asked about what cannot be done.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let args = &meant(args);
    let tool = EDITS.iter().find(|e| e.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
    let e = app.env();
    let made = || -> Rpc {
        let act = tool.act(args)?;
        if !act.asks {
            return Err(tell(format!("`{}` needs no card", if act.name.is_empty() { name } else { act.name })));
        }
        let mut c = app.db()?;
        let tx = c.transaction()?;
        let plan = plan(&tx, tool.kind, act, args, &e.texts, lang)?;
        let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        let tried = match journal::write(&tx, plan.work) {
            Err(Fault(STOP, why)) => serde_json::from_str(&why).unwrap_or(Value::Null),
            out => out?,
        };
        drop(tx);
        answer(app, tried, "")?;
        Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
    };
    made().map_err(|f| worded(f, &e.texts, &e.lang))
}
