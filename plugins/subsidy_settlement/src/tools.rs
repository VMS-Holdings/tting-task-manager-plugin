//! What an assistant can do here: the same data and actions as the screen. What the person has done or read themselves, and what
//! cannot be taken back, shows a card first. The card and the work are one plan, made again when it runs: when what it would
//! touch is no longer what the card showed, nothing happens.
use crate::app::{self, App, Env};
use crate::budget::{self, Budget, CHANGE_STATES};
use crate::calc::{FUNDS, sum};
use crate::checks::{self, Book, GROUPS, RULES};
use crate::expense::{self, CONTRACTS, Expense, KINDS, PAYS, SUBS, VENDOR_TYPES};
use crate::project::{self, LIMITS, Project};
use crate::rpc::{Fault, Out, Rpc, USER_ERROR, ids, s, strings};
use crate::text::{Say, Texts};
use crate::util::{clip, comma, sha};
use crate::{LANGS, calc, export, files, import, report, review, sample, util};
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::collections::{BTreeSet, HashSet};
use std::path::PathBuf;

const OVERVIEW: &str = "subsidy_settlement_overview";
const EXPENSES: &str = "subsidy_settlement_expenses";
const CHECK: &str = "subsidy_settlement_check";
const REPORT: &str = "subsidy_settlement_report";
const FILES: &str = "subsidy_settlement_files";
const REVIEWS: &str = "subsidy_settlement_reviews";
const IMPORT: &str = "subsidy_settlement_import";
const EDIT_PROJECT: &str = "subsidy_settlement_edit_project";
const EDIT_BUDGET: &str = "subsidy_settlement_edit_budget";
const EDIT_EXPENSE: &str = "subsidy_settlement_edit_expense";
const EDIT_FILE: &str = "subsidy_settlement_edit_file";
const EDIT_FINDING: &str = "subsidy_settlement_edit_finding";
const EDIT_REVIEW: &str = "subsidy_settlement_edit_review";
const EDIT_RULE: &str = "subsidy_settlement_edit_rule";
const EDIT_CHECKLIST: &str = "subsidy_settlement_edit_checklist";
const EDIT_IMPORT: &str = "subsidy_settlement_edit_import";
const SAMPLE: &str = "subsidy_settlement_sample";
const MOST: usize = 100;
/// Things named on a card.
const NAMED: usize = 5;
/// Rows of a table given in an answer. A saved spreadsheet has them all.
const ROWS: usize = 200;
const NO_VERDICT: &str = "These are things to look at, not a verdict on whether the spending is allowed. The granting office decides that.";

/// One action of a tool that changes something.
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

const fn act(name: &'static str, does: &'static str, needs: &'static [&'static str], may: &'static [&'static str], covers: &'static [&'static str]) -> Act {
    Act { name, does, needs, may, asks: false, covers }
}

const fn card_act(name: &'static str, does: &'static str, needs: &'static [&'static str], may: &'static [&'static str], covers: &'static [&'static str]) -> Act {
    Act { name, does, needs, may, asks: true, covers }
}

/// A tool that changes one kind of thing.
struct Edit {
    name: &'static str,
    about: &'static str,
    /// Its things belong to a project, so every action takes `project`.
    within: bool,
    acts: &'static [Act],
}

const EDITS: [Edit; 10] = [
    Edit { name: EDIT_PROJECT, about: "Adds and changes subsidised projects.", within: false, acts: &[
        act("save", "Changes a project, or adds one when `fields.id` is left out (then `name`, `start` and `end` are needed). To change one send its `id` and `rev` from subsidy_settlement_overview.", &["fields"], &["recalc"], &["project.save", "settle.save"]),
        act("open", "Opens a project on the screen. The tools use it when they get no `project`.", &["project"], &[], &["project.open"]),
        card_act("delete", "Deletes a project with all its expenses and files. Needs `project`.", &["project"], &[], &["project.delete"]),
    ] },
    Edit { name: EDIT_BUDGET, about: "Changes the approved budget of a project: its lines, and the budget changes laid over them.", within: true, acts: &[
        act("save_lines", "Adds or changes budget lines. A line that exists needs its `id` and `rev`.", &["lines"], &[], &["budget.save"]),
        act("save_change", "Adds or changes a budget change. One that exists needs `id` and `rev`.", &["reason", "state", "rows"], &["id", "rev", "date"], &["change.save"]),
        card_act("delete_line", "Deletes a budget line that nothing uses.", &["line_id"], &[], &["budget.delete"]),
        card_act("delete_change", "Deletes a budget change.", &["id"], &[], &["change.delete"]),
    ] },
    Edit { name: EDIT_EXPENSE, about: "Adds and changes expenses and the refunds on them.", within: true, acts: &[
        act("add", "Adds 1 to 100 expenses as drafts, checked like the bulk entry of the screen. A row with an error or one that is there already is left out and reported; the others go in. Answers with what the checks newly found. Never make up a number, date or amount: leave out what the evidence does not say.", &["expenses"], &[], &["adds"]),
        act("undo_add", "Takes back what one `add` put in. Expenses changed since stay.", &["batch"], &[], &["undo"]),
        act("update", "Changes fields of one expense. Fields left out stay. An expense already in the portal keeps its amounts, dates and vendor.", &["id", "rev", "fields"], &[], &["expense.save"]),
        act("set_state", "Moves expenses between `draft` and `ready`. With open findings it says how many and does nothing unless `force` is true.", &["ids", "state"], &["force"], &["expense.state"]),
        act("add_refund", "Writes down money given back on one line of an expense.", &["expense_id", "supply", "vat", "reason", "date"], &["line_id", "fee", "received"], &["refund.save"]),
        act("change_refund", "Changes a refund, for example the day its money came in. Fields left out stay. `rev` is the one of the expense.", &["refund_id", "rev"], &["supply", "vat", "reason", "date", "fee", "received"], &["refund.save"]),
        card_act("mark_submitted", "Marks expenses as entered in the portal. Only when the user says they entered them.", &["ids"], &["date"], &["expense.state"]),
        card_act("reopen_submitted", "Takes expenses entered in the portal back to `draft`.", &["ids", "reason"], &[], &["expense.state"]),
        card_act("delete", "Deletes draft expenses.", &["ids"], &[], &["expense.delete"]),
        card_act("delete_refund", "Deletes a refund.", &["refund_id"], &[], &["refund.delete"]),
    ] },
    Edit { name: EDIT_FILE, about: "Changes the evidence files of a project. New files are attached only on the screen.", within: true, acts: &[
        act("update", "Changes what document an attached file is, whether it is shared, and which expenses it is on.", &["file_id"], &["label", "shared", "link", "unlink"], &["file.edit", "ai.pair_save"]),
        card_act("delete", "Deletes a file that is on no expense.", &["file_id"], &[], &["file.delete"]),
    ] },
    Edit { name: EDIT_FINDING, about: "Writes down what the user did about what the checks found.", within: true, acts: &[
        act("note", "Writes a note on a finding. It stays open.", &["key", "note"], &[], &["finding.act"]),
        act("reopen", "Puts a finding marked as looked into back among the open ones.", &["key"], &[], &["finding.reopen"]),
        card_act("confirm", "Marks a finding as looked into, with what was done.", &["key", "note"], &[], &["finding.act"]),
        card_act("mark_look", "Marks an expense the app's AI pointed out (`looks` of subsidy_settlement_check), as the user judged it.", &["expense_id", "state"], &[], &["ai.look_mark"]),
    ] },
    Edit { name: EDIT_REVIEW, about: "Writes down correction requests of the granting office and what was done about them.", within: true, acts: &[
        act("save", "Writes down a correction request of the granting office. One that exists needs `id` and `rev`.", &["content"], &["id", "rev", "expense_id", "state", "disallowed", "date"], &["review.save"]),
        act("answer", "Saves what was done about a correction request.", &["id", "rev"], &["ours", "answer", "todos"], &["review.answer"]),
    ] },
    Edit { name: EDIT_RULE, about: "Changes the checks of a project.", within: true, acts: &[
        act("set", "Changes the value or the source sentence of a check, or turns it on or off. A new value has to be confirmed by the user again.", &["rule"], &["value", "basis", "on"], &["rule.save"]),
        card_act("confirm", "Marks checks as compared with the project's guidelines. Only what the user read.", &["rules"], &[], &["rule.confirm"]),
    ] },
    Edit { name: EDIT_CHECKLIST, about: "Fills in the monthly checklist of a project.", within: true, acts: &[
        card_act("save", "Saves results of the monthly checklist.", &["month", "results"], &["date"], &["checklist.save"]),
    ] },
    Edit { name: EDIT_IMPORT, about: "Works on the bulk entry table of the screen: rows of a sheet the user read in, which are no expenses yet. To add expenses of your own use `add` of subsidy_settlement_edit_expense.", within: true, acts: &[
        act("match_columns", "Says which field a column of the sheet goes into. Columns left out stay.", &["columns"], &[], &["import.map"]),
        act("update_row", "Changes cells of one row. Cells left out stay.", &["n", "values"], &[], &["import.edit"]),
        act("add_row", "Adds an empty row.", &[], &[], &["import.add"]),
        act("remove_row", "Takes one row out of the table.", &["n"], &[], &["import.remove"]),
        act("choose_row", "Says whether a row goes in with `save`. Rows with the same group go together.", &["n", "on"], &[], &["import.pick"]),
        act("save", "Puts the chosen rows in as draft expenses. Rows with an error stay in the table.", &[], &["drop_gone"], &["import.save"]),
        card_act("clear", "Empties the table. The expenses stay.", &[], &[], &["import.clear"]),
    ] },
    Edit { name: SAMPLE, about: "A made-up project to look around in.", within: false, acts: &[
        act("load", "Opens a made-up project to look around in.", &[], &[], &["sample.load"]),
        card_act("clear", "Deletes the made-up project. The user's own stay.", &[], &[], &["sample.clear"]),
    ] },
];

/// Methods no tool does the work of.
const LEFT_OUT: [(&str, &str); 22] = [
    ("rev", "The screen and the widget ask it every few seconds whether something has changed."),
    ("view.keep", "Remembers which tab and which filters the person left open. It holds nothing of the projects."),
    ("expense.preview", "Works out the form while a person types, before anything is saved. The assistant saves a draft and gets the findings with the answer."),
    ("expense.split_vat", "Works out the VAT from a total for the form. The assistant copies both from the evidence and must not work them out."),
    ("change.preview", "Works out the form of a budget change while a person types. `save_change` answers with the same for the saved change, which can be a draft."),
    ("expense.restore", "The undo button right after a person deleted an expense: it puts back what the screen still holds. A deletion through a tool is approved on a card that says it cannot be undone."),
    ("refund.restore", "The undo button right after a person deleted a refund: it puts back what the screen still holds. A deletion through a tool is approved on a card that says it cannot be undone."),
    ("file.take", "Copies in files that a person dropped on the screen. A conversation has no files to hand over."),
    ("file.put", "Copies in, piece by piece, a file that a person chose on a screen outside the app."),
    ("file.data", "Hands a spreadsheet the person just made to a browser outside the app, which cannot open the folder."),
    ("file.look", "Shows a person what is inside an attached file. Evidence can hold resident registration and account numbers, so tools give only its name and what document it is."),
    ("file.export", "Gives a person a copy of an attached file to keep. Tools do not hand out what is inside evidence."),
    ("import.read", "Fills the bulk entry table from a file or a pasted text, in place of what stands there. The assistant reads the text itself and adds the expenses with subsidy_settlement_edit_expense."),
    ("ai.expenses", "Has the app's model draft expenses from a text, for a person to check in a form. The assistant reads the text itself and adds them with subsidy_settlement_edit_expense."),
    ("ai.items", "Has the app's model suggest a budget item for a form. The assistant picks one itself from subsidy_settlement_overview."),
    ("ai.rules", "Has the app's model find the values of the checks in pasted guidelines. The assistant reads them itself and sets them with subsidy_settlement_edit_rule."),
    ("ai.budget", "Has the app's model read a pasted budget table into a form. The assistant reads it itself and saves the lines with subsidy_settlement_edit_budget."),
    ("ai.columns", "Has the app's model match the columns of the bulk entry table. The assistant matches them itself with subsidy_settlement_edit_import."),
    ("ai.pair", "Has the app's model guess which expense a dropped file belongs to, from what is inside it. A person agrees to each pair on the screen."),
    ("ai.review", "Has the app's model split a pasted correction request into a form. The assistant reads it itself and saves it with subsidy_settlement_edit_review."),
    ("ai.answer", "Has the app's model write a first answer to a correction request into a form. The assistant writes it itself with subsidy_settlement_edit_review."),
    ("ai.look", "Has the app's model go through all expenses for ones that do not fit the project. The assistant reads them itself; what the model pointed out is in subsidy_settlement_check."),
];

/// One table of the storage. `why` says why no tool reads it, or none changes it.
struct Table {
    name: &'static str,
    reads: &'static [&'static str],
    changes: &'static [&'static str],
    why: &'static str,
}

const fn table_of(name: &'static str, reads: &'static [&'static str], changes: &'static [&'static str]) -> Table {
    Table { name, reads, changes, why: "" }
}

const DATA: [Table; 18] = [
    Table { name: "settings", reads: &[OVERVIEW, CHECK], changes: &[EDIT_PROJECT, SAMPLE], why: "The tools read and change which project is open, and read when the AI last looked. The rest is a counter of changes, how the person left the screen, and a copy of the app's language and settings for the MCP server." },
    table_of("projects", &[OVERVIEW], &[EDIT_PROJECT, SAMPLE]),
    table_of("budget_lines", &[OVERVIEW], &[EDIT_BUDGET, EDIT_PROJECT, SAMPLE]),
    table_of("changes", &[OVERVIEW], &[EDIT_BUDGET, EDIT_PROJECT, SAMPLE]),
    table_of("change_rows", &[OVERVIEW], &[EDIT_BUDGET, EDIT_PROJECT, SAMPLE]),
    table_of("evidences", &[EXPENSES], &[EDIT_EXPENSE, EDIT_IMPORT, EDIT_PROJECT, SAMPLE]),
    table_of("expenses", &[EXPENSES, OVERVIEW], &[EDIT_EXPENSE, EDIT_IMPORT, EDIT_PROJECT, SAMPLE]),
    table_of("expense_lines", &[EXPENSES, OVERVIEW], &[EDIT_EXPENSE, EDIT_IMPORT, EDIT_PROJECT, SAMPLE]),
    table_of("refunds", &[EXPENSES], &[EDIT_EXPENSE, EDIT_PROJECT, SAMPLE]),
    table_of("files", &[FILES, EXPENSES], &[EDIT_FILE, EDIT_PROJECT, SAMPLE]),
    table_of("expense_files", &[FILES, EXPENSES], &[EDIT_FILE, EDIT_EXPENSE, EDIT_PROJECT, SAMPLE]),
    table_of("reviews", &[REVIEWS, EXPENSES, OVERVIEW], &[EDIT_REVIEW, EDIT_EXPENSE, EDIT_PROJECT, SAMPLE]),
    table_of("rules", &[OVERVIEW], &[EDIT_RULE, EDIT_BUDGET, EDIT_PROJECT, SAMPLE]),
    table_of("finding_notes", &[CHECK, EXPENSES], &[EDIT_FINDING, EDIT_EXPENSE, EDIT_BUDGET, EDIT_PROJECT, SAMPLE]),
    table_of("checklist", &[CHECK], &[EDIT_CHECKLIST, EDIT_PROJECT, SAMPLE]),
    table_of("looks", &[CHECK], &[EDIT_FINDING, EDIT_EXPENSE, EDIT_PROJECT, SAMPLE]),
    table_of("history", &[EXPENSES], &[EDIT_EXPENSE, EDIT_FILE, EDIT_REVIEW, EDIT_IMPORT, EDIT_PROJECT, SAMPLE]),
    table_of("imports", &[IMPORT], &[EDIT_IMPORT, EDIT_EXPENSE, EDIT_PROJECT, SAMPLE]),
];

/// An error for the assistant, in plain English.
fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

/// What the screen shows as a text in the person's language, in English and with the field it is about.
fn english(texts: &Texts, f: Fault) -> Fault {
    let (key, at) = f.1.split_once('@').unwrap_or((f.1.as_str(), ""));
    if !key.starts_with("error.") && !key.starts_with("bad.") {
        return f;
    }
    let text = texts.t("en", key, &[]);
    Fault(f.0, if at.is_empty() { format!("{text} Nothing was saved.") } else { format!("`{at}`: {text} Nothing was saved.") })
}

// ---------- what is offered ----------
fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

const DAY: &str = "^\\d{4}-\\d{2}-\\d{2}$";
const MONTH: &str = "^\\d{4}-\\d{2}$";

fn date(about: &str) -> Value {
    json!({ "type": "string", "pattern": DAY, "description": format!("{about} YYYY-MM-DD.") })
}

fn won(about: &str) -> Value {
    json!({ "type": "integer", "minimum": 0, "description": format!("{about} In won, whole.") })
}

fn words(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn one_of(all: &[&str], about: &str) -> Value {
    json!({ "type": "string", "enum": all, "description": about })
}

fn whole(about: &str) -> Value {
    json!({ "type": "integer", "description": about })
}

fn many(items: Value, about: &str) -> Value {
    json!({ "type": "array", "items": items, "minItems": 1, "maxItems": MOST, "description": about })
}

fn by_fund(about: &str, negative: bool) -> Value {
    let one = if negative { json!({ "type": "integer" }) } else { json!({ "type": "integer", "minimum": 0 }) };
    let props: Map<String, Value> = FUNDS.iter().map(|k| (k.to_string(), one.clone())).collect();
    json!({ "type": "object", "properties": props, "additionalProperties": false,
        "description": format!("{about} In won by fund: national, metro (province or big city), local (city or district), edu (education office), school, own (the organisation's own share).") })
}

const PROJECT: &str = "Id of the project. Without it, the one last open on the screen.";
const EVIDENCE_KIND: &str = "The evidence. etax: electronic tax invoice, einvoice: electronic invoice without VAT, card: the subsidy card, other: anything else.";
const SUBS_ABOUT: &str = "Only for kind other: what it is. travel: travel expense form, resolution: expense resolution, giro: utility bill.";

/// Fields of an expense, one level deep.
fn expense_fields() -> Map<String, Value> {
    let v = json!({
        "purpose": words("What the money was spent on."), "date": date("Date on the evidence."), "vendor": words("Who was paid."),
        "kind": one_of(&KINDS, EVIDENCE_KIND), "subs": { "type": "array", "items": { "type": "string", "enum": SUBS }, "description": SUBS_ABOUT },
        "number": words("Approval number of the evidence. A tax invoice has 24 digits."), "issued": date("Day an invoice was issued, when it differs."),
        "amount": won("Full amount on the evidence, VAT included."), "vendor_type": one_of(&VENDOR_TYPES, "corp: company, sole: sole proprietor, person: private person."),
        "biz_no": words("Business number of the vendor."), "sector": words("Line of business of the vendor."), "holder": words("Name of the account paid to."),
        "pay_method": one_of(&PAYS, "vendor: to the vendor's account, grant: to the subsidy account, card: the subsidy card, etc: another way."),
        "paid": date("Day it was paid."), "supply": won("Amount without VAT."), "vat": won("VAT."), "goods": words("What was bought."),
        "withholding": won("Tax withheld."), "memo": words("A note."),
    });
    v.as_object().cloned().unwrap_or_default()
}

fn yes(about: &str) -> Value {
    json!({ "type": "boolean", "description": about })
}

/// An argument of a changing tool. The same name can stand for another thing in another tool.
fn field(tool: &str, name: &str) -> Value {
    match (tool, name) {
        (EDIT_PROJECT, "project") => whole("Id of the project."),
        (EDIT_PROJECT, "fields") => project_schema(),
        (EDIT_BUDGET, "id") => whole("Id of the budget change."),
        (EDIT_BUDGET, "line_id") => whole("Id of the budget line."),
        (EDIT_BUDGET, "state") => one_of(&CHANGE_STATES, "applied: in the budget without approval."),
        (EDIT_BUDGET, "date") => date("Approval day of the budget change."),
        (EDIT_EXPENSE, "id") => whole("Id of the expense."),
        (EDIT_EXPENSE, "refund_id") => whole("Id of the refund, from subsidy_settlement_expenses with the `id` of its expense."),
        (EDIT_EXPENSE, "line_id") => whole("Id of the line inside the expense, needed when it has more than one."),
        (EDIT_EXPENSE, "state") => one_of(&["draft", "ready"], "draft: being written, ready: ready for the portal."),
        (EDIT_EXPENSE, "date") => date("Day of the refund, or of the entry in the portal."),
        (EDIT_EXPENSE, "fields") => update_schema(),
        (EDIT_EXPENSE, "expenses") => json!({ "type": "array", "minItems": 1, "maxItems": MOST, "items": row_schema() }),
        (EDIT_EXPENSE, "batch") => words("From the answer of `add`."),
        (EDIT_FINDING, "state") => one_of(&["open", "fine", "raised"], "open: not judged yet, fine: nothing wrong with it, raised: to look at."),
        (EDIT_REVIEW, "id") => whole("Id of the correction request."),
        (EDIT_REVIEW, "state") => one_of(&["requested", "done"], "done: the office settled it."),
        (EDIT_REVIEW, "date") => date("Day of the request."),
        (EDIT_RULE, "on") => yes("false: the check gives no results. Only when the user asks for it."),
        (EDIT_CHECKLIST, "date") => date("Day of the check. Today when left out."),
        (EDIT_IMPORT, "on") => yes("true: it goes in."),
        (EDIT_IMPORT, "n") => whole("`n` of the row, from subsidy_settlement_import."),
        (EDIT_IMPORT, "columns") => many(schema(json!({ "index": json!({ "type": "integer", "minimum": 0, "description": "`index` of the column." }), "field": words("`col` of a field, or \"\" for none.") }), &["index", "field"]), "Columns of the sheet and the fields they go into."),
        (EDIT_IMPORT, "values") => json!({ "type": "object", "additionalProperties": { "type": "string" }, "description": "New text of the cells, by the `col` of the field. \"\" empties one." }),
        (EDIT_IMPORT, "drop_gone") => yes("Save although some rows name a budget item that is gone; these stay in the table. Only after the user said so."),
        (_, name) => any_field(name),
    }
}

fn any_field(name: &str) -> Value {
    match name {
        "ids" => many(json!({ "type": "integer" }), "Ids of expenses, from subsidy_settlement_expenses."),
        "rev" => whole("`rev` of it as you last read it. When it changed since, nothing is saved."),
        "expense_id" => whole("Id of the expense."),
        "file_id" => whole("Id of the file, from subsidy_settlement_files or one expense read with `id`."),
        "project" => whole(PROJECT),
        "force" => yes("Go on although findings are open. Only after the user said so."),
        "recalc" => yes("Divide draft expenses over the funds again after `taxed` changed."),
        "reason" => words("Why."),
        "note" => words("What was looked into or done."),
        "key" => words("Key of the finding, from subsidy_settlement_check."),
        "received" => date("Day the refunded money came in. Leave it out while it has not."),
        "supply" => won("Refunded amount without VAT."),
        "vat" => won("Refunded VAT."),
        "fee" => won("Cancellation fee."),
        "disallowed" => won("Amount the office does not allow, as it wrote it."),
        "content" => words("The request as the office wrote it."),
        "ours" => one_of(&["fixed", "noted"], "fixed: corrected, noted: read, nothing to correct."),
        "answer" => words("What was done, for the office."),
        "todos" => json!({ "type": "array", "maxItems": MOST, "items": schema(json!({ "text": { "type": "string" }, "done": { "type": "boolean" } }), &["text"]), "description": "All things to do. They replace the list there was." }),
        "rule" => one_of(&RULES.map(|r| r.0), "The check."),
        "rules" => many(json!({ "type": "string", "enum": RULES.map(|r| r.0) }), "The checks."),
        "value" => json!({ "type": "object", "description": "carry {months}, needs_approval {percent}, number {digits}, quotes {from: won, count}, sector {words: []}, docs {rows: [{item: key of a budget line or \"\" for all, label, from: won}]}. Other checks have none." }),
        "basis" => words("The sentence of the guidelines it comes from."),
        "label" => one_of(&files::LABELS, "What document the file is."),
        "shared" => yes("Kept for the whole project, not for one expense."),
        "link" => many(json!({ "type": "integer" }), "Expenses to put the file on."),
        "unlink" => many(json!({ "type": "integer" }), "Expenses to take the file off."),
        "month" => json!({ "type": "string", "pattern": MONTH, "description": "YYYY-MM." }),
        "results" => many(schema(json!({ "item": { "type": "string", "description": "i1 to i15 or d1 to d6, from subsidy_settlement_check with `month`." }, "result": { "type": "string", "enum": ["fine", "need", ""] }, "action": { "type": "string", "description": "What was done. What is written there stays when it is left out." } }), &["item", "result"]), "Results the user gave."),
        "rows" => many(schema(json!({ "line_id": whole("Id of the budget line."), "delta": by_fund("What is added, or taken away with a minus.", true) }), &["line_id", "delta"]), "The moves."),
        _ => many(
            schema(json!({ "id": whole("Id of a line that exists."), "rev": whole("Its rev."), "category": words("Budget category."), "item": words("Budget item."), "code": words("Code like 210-01."), "basis": words("How the amount was reckoned."),
                "next_month": { "type": "boolean", "description": "Billed in the month after." }, "base": by_fund("The budget first approved.", false) }), &[]),
            "The budget lines. For a usual item take category, item and code from subsidy_settlement_overview with `usual_items`.",
        ),
    }
}

/// The fields `update` of an expense can change.
fn update_schema() -> Value {
    let mut props = expense_fields();
    let lines = schema(json!({ "id": whole("Id of a line that exists. Lines left out are removed."), "line_id": whole("Id of the budget line."), "goods": { "type": "string" }, "supply": won("Without VAT."), "vat": won("VAT."),
        "funds": by_fund("What each fund pays. Without it the amount is divided by the budget.", false) }), &[]);
    let more = json!({
        "line_id": whole("Budget line, for an expense with one line."), "sub_text": words("Free name of the evidence, when subs has etc."),
        "contracted": date("Day of the contract."), "delivered": date("Day of delivery."), "contract_kind": one_of(&CONTRACTS, "Kind of contract."), "asset": yes("An important asset."),
        "lines": many(lines, "All lines of the expense."),
        "evidence_id": whole("Puts the expense on an evidence that another one is on too, from subsidy_settlement_expenses with `evidence`. 0: on one of its own."),
    });
    props.extend(more.as_object().cloned().unwrap_or_default());
    json!({ "type": "object", "properties": props, "additionalProperties": false, "description": "For an expense with one line send line_id, goods, supply and vat here; for more send `lines`." })
}

fn project_schema() -> Value {
    schema(json!({
        "id": whole("Id of the project."), "rev": whole("Rev of the project."), "name": words("Name of the project."), "year": whole("Business year."), "start": date("First day."), "end": date("Last day."),
        "purpose": words("What the project is for."), "memo": words("A note."),
        "taxed": yes("The organisation gets VAT back, so VAT is not paid by the subsidy."), "due_months": whole("Months after the end until the settlement is due, 0 to 12."),
        "funds": { "type": "array", "items": schema(json!({ "kind": { "type": "string", "enum": FUNDS }, "total": won("Total.") }), &["kind", "total"]), "description": "All funds. They replace the ones there were." },
        "alloc": schema(json!({ "mode": { "type": "string", "enum": ["auto", "direct"] }, "unit": { "type": "integer", "enum": [1, 10] } }), &[]),
        "limits": schema(Value::Object(LIMITS.iter().map(|(k, _)| (k.to_string(), won("Amount from which public purchasing applies."))).collect()), &[]),
        "settle": schema(json!({ "interest": won("Interest."), "income": won("Income to give back."), "carry_in": won("Carried in."), "carry_in_used": won("Spent of it."), "carry_out": won("Carried out.") }), &[]),
    }), &[])
}

/// One expense of `add`.
fn row_schema() -> Value {
    let mut row = expense_fields();
    row.insert("item".into(), words("Name or code of the budget item, exactly as in subsidy_settlement_overview."));
    row.insert("category".into(), words("Budget category, when two items have the same name."));
    row.insert("group".into(), words("Rows with the same group become the lines of one expense."));
    row.insert("funds".into(), by_fund("What each fund pays. Without it the amount is divided by the budget.", false));
    schema(Value::Object(row), &import::MUST)
}

impl Edit {
    fn takes(&self, a: &Act) -> Vec<&'static str> {
        let mut out: Vec<&str> = a.needs.iter().chain(a.may).copied().collect();
        if self.within {
            out.push("project");
        }
        out
    }

    /// `None` when nothing of it works outside the app.
    fn json(&self, outside: bool) -> Option<Value> {
        let acts: Vec<&Act> = self.acts.iter().filter(|a| !outside || !a.asks).collect();
        if acts.is_empty() {
            return None;
        }
        let line = |a: &&Act| {
            let some = |label: &str, of: &[&str]| if of.is_empty() { String::new() } else { format!(" {label} `{}`.", of.join("`, `")) };
            format!("- `{}`: {}{}{}{}", a.name, a.does, some("Needs", a.needs), some("May have", a.may), if a.asks { " The user approves it on a card." } else { "" })
        };
        let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
        for k in acts.iter().flat_map(|a| self.takes(a)) {
            props.entry(k).or_insert_with(|| field(self.name, k));
        }
        let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
        let covers: BTreeSet<&str> = acts.iter().flat_map(|a| a.covers).copied().collect();
        let mut out = json!({ "name": self.name, "description": format!("{} Amounts are whole won, days YYYY-MM-DD.\n{}", self.about, acts.iter().map(line).collect::<Vec<_>>().join("\n")),
            "inputSchema": schema(Value::Object(props), &["action"]), "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() }, "covers": covers });
        if !asking.is_empty() {
            out["ask"] = json!(asking);
        }
        Some(out)
    }

    /// The action a call names, once its arguments fit it.
    fn act(&self, args: &Value) -> Out<&'static Act> {
        let name = args["action"].as_str().unwrap_or_default();
        let act = self.acts.iter().find(|a| a.name == name).ok_or_else(|| tell(format!("`action` must be one of: {}", self.acts.iter().map(|a| a.name).collect::<Vec<_>>().join(", "))))?;
        let takes = self.takes(act);
        if let Some(k) = args.as_object().into_iter().flatten().map(|(k, _)| k.as_str()).find(|k| *k != "action" && !takes.contains(k)) {
            return Err(tell(format!("`{name}` does not take `{k}`. It takes: {}. Nothing was done.", if takes.is_empty() { "nothing else".into() } else { takes.join(", ") })));
        }
        if let Some(k) = act.needs.iter().find(|k| args[**k].is_null()) {
            return Err(tell(format!("`{name}` needs `{k}`. Nothing was saved.")));
        }
        takes.iter().try_for_each(|k| fits(k, &args[*k], &field(self.name, k)))?;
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

/// Refuses what a tool does not know, so that nothing asked for is left out in silence. Amounts and days are read where they
/// are saved, and the rows of `add` one by one, so that a bad one does not keep the others out.
fn fits(at: &str, v: &Value, schema: &Value) -> Out<()> {
    if v.is_null() {
        return Ok(());
    }
    if let Some(all) = schema["enum"].as_array().filter(|all| at != "expenses" && !all.contains(v)) {
        return Err(tell(format!("`{at}` must be one of: {}. Nothing was done.", all.iter().map(|x| x.as_str().map_or_else(|| x.to_string(), String::from)).collect::<Vec<_>>().join(", "))));
    }
    let must = |what: &str| Err(tell(format!("`{at}` must be {what}. Nothing was done.")));
    match schema["type"].as_str().unwrap_or_default() {
        _ if at == "expenses" && !v.is_array() && !v.is_object() => {}
        "object" => {
            let Some(o) = v.as_object() else { return must("an object") };
            let Some(props) = schema["properties"].as_object() else { return Ok(()) };
            for (k, x) in o {
                let Some(of) = props.get(k) else {
                    return Err(tell(format!("`{at}` does not take `{k}`. It takes: {}. Nothing was done.", props.keys().map(String::as_str).collect::<Vec<_>>().join(", "))));
                };
                fits(if at == "expenses" { at } else { k }, x, of)?;
            }
        }
        "array" => {
            let (least, most) = (schema["minItems"].as_u64().unwrap_or(0), schema["maxItems"].as_u64().unwrap_or(u64::MAX));
            let Some(all) = v.as_array() else { return must("a list") };
            if !(least..=most).contains(&(all.len() as u64)) {
                return must(&format!("a list of {least} to {most}"));
            }
            all.iter().try_for_each(|x| fits(at, x, &schema["items"]))?;
        }
        "integer" if !v.is_i64() => return must("a whole number"),
        "integer" if schema["minimum"].as_i64().is_some_and(|least| v.as_i64() < Some(least)) => return must(&format!("{} or more", schema["minimum"])),
        "boolean" if !v.is_boolean() => return must("true or false"),
        "string" if schema["pattern"] == DAY && v.as_str().is_none_or(|s| calc::date(s).is_none()) => return must("a day, YYYY-MM-DD"),
        "string" if schema["pattern"] == MONTH && v.as_str().is_none_or(|s| calc::date(&format!("{s}-01")).is_none()) => return must("a month, YYYY-MM"),
        "string" if !v.is_string() => return must("a string"),
        _ => {}
    }
    Ok(())
}

fn reads() -> Vec<Value> {
    let tool = |name: &str, about: &str, props: Value, need: &[&str], covers: &[&str]| json!({ "name": name, "description": about, "annotations": { "readOnlyHint": name != REPORT }, "inputSchema": schema(props, need), "covers": covers });
    let rules: Vec<&str> = ["", "need"].into_iter().chain(RULES.iter().map(|r| r.0)).collect();
    let page = || json!({ "type": "integer", "minimum": 1 });
    vec![
        tool(OVERVIEW, "A subsidised project at a glance: the projects, budget lines with what is spent and left, budget changes, what is left to do before the settlement is due, and which checks the user confirmed. With no project yet it gives only `projects`. Amounts are whole won.",
            json!({ "project": whole(PROJECT), "usual_items": yes("Also the usual budget categories and items, named as the screen names them.") }), &[], &["state", "brief", "budget", "changes", "rules", "std"]),
        tool(EXPENSES, "Finds expenses, 100 a page, the newest first. With `id` it gives everything about one: lines, refunds, evidence, file names, findings, correction requests and history. Amounts are whole won.",
            json!({ "project": whole(PROJECT), "id": whole("Id of one expense. Leave the filters out."), "q": words("Text in the vendor, purpose, goods, memo or approval number."), "from": date("First evidence date."), "to": date("Last evidence date."),
                "states": { "type": "array", "items": { "type": "string", "enum": ["draft", "ready", "submitted", "cancelled"] }, "description": "draft: being written, ready: ready for the portal, submitted: entered in the portal, cancelled: refunded in full." },
                "line_ids": { "type": "array", "items": { "type": "integer" }, "description": "Budget lines. 0: none chosen yet." }, "finding": one_of(&rules, "need: any open finding, or one check."), "page": page(),
                "evidence": yes("Instead of expenses, up to 100 pieces of evidence whose amount the expenses on them do not use up, the latest first. Only `q` narrows them.") }), &[], &["expenses", "expense", "refunds", "vendors", "evidences"]),
        tool(FILES, "The evidence files of a project, the newest first, up to 200: name, what document each is (`label`), and the expenses it is on. What is inside them stays on the screen.",
            json!({ "project": whole(PROJECT), "shared": yes("true: only files kept for the whole project."), "loose": yes("true: only files that are on no expense.") }), &[], &["files"]),
        tool(CHECK, &format!("What the checks found in a project, by group: used twice, papers missing, outside the period, over budget, amounts that do not fit, vendors. Only checks the user confirmed give results. With `month` it gives the checklist of that month too. {NO_VERDICT}"),
            json!({ "project": whole(PROJECT), "group": one_of(&GROUPS, "Only this group."), "month": { "type": "string", "pattern": MONTH, "description": "Also the monthly checklist of YYYY-MM." } }), &[], &["check", "checklist"]),
        tool(REVIEWS, "Correction requests of the granting office, up to 200: the ones that wait for an answer first, then the newest. Amounts are whole won.",
            json!({ "project": whole(PROJECT), "waiting": yes("true: only the ones that wait for an answer.") }), &[], &["reviews"]),
        tool(IMPORT, "The bulk entry table of the screen, 100 rows a page: rows of a sheet the user read in that are no expenses yet, with what is wrong with each. `cols` are the fields, `columns` the columns of the sheet; both are left out while the table is empty.",
            json!({ "project": whole(PROJECT), "page": page() }), &[], &["import"]),
        tool(REPORT, "A settlement table. summary: by budget item, daily: every expense by item and day, index: numbered evidence, funds: by fund, back: estimate of the money to give back, findings: what looks used twice or left out. With `save` it is also saved as a spreadsheet. Amounts are whole won.",
            json!({ "project": whole(PROJECT), "kind": { "type": "string", "enum": ["summary", "daily", "index", "funds", "back", "findings"] },
                "only_submitted": yes("Only expenses entered in the portal."), "save": yes("Save it as an xlsx file.") }), &["kind"], &["report", "export"]),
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

// ---------- reading ----------
fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

fn brief(p: &Project) -> Value {
    json!({ "id": p.id, "name": p.name, "sample": p.sample })
}

/// Shortens a list for an answer and says how many were left out.
fn cut(rows: &mut Value, most: usize) -> usize {
    let Some(all) = rows.as_array_mut() else { return 0 };
    let over = all.len().saturating_sub(most);
    all.truncate(most);
    over
}

fn with_usual(mut v: Value, args: &Value, say: Say) -> Value {
    if args["usual_items"] == true {
        v["usual_items"] = budget::std_json(say)["items"].take();
    }
    v
}

/// A thing named by its id has a project of its own; another one asked for with it is a mistake.
fn same_project(c: &Connection, args: &Value, of: i64) -> Out<()> {
    match args["project"].as_i64().filter(|id| *id != of) {
        Some(id) => Err(tell(format!("It is in project {of}{}, not in {id}. Nothing was done.", project::get(c, of)?.map(|p| format!(" ({})", p.name)).unwrap_or_default()))),
        None => Ok(()),
    }
}

fn overview(c: &Connection, args: &Value, say: Say) -> Rpc {
    let projects: Vec<Value> = project::list(c)?.iter().map(brief).collect();
    if projects.is_empty() {
        return done("There is no project yet. `save` of subsidy_settlement_edit_project adds one.", with_usual(json!({ "projects": [] }), args, say));
    }
    let book = Book::load(c, budget::load(c, args)?)?;
    let b = &book.budget;
    let mut usage = report::usage(&book, "", &budget::used(c, b.project.id)?)?;
    let check = checks::check(c, &book, say)?;
    let rules = checks::list(c, b, say)?;
    let waiting: Vec<Value> = review::list(c, &book)?["items"].as_array().into_iter().flatten().filter(|r| r["state"] == "requested" && r["ours"] == "").cloned().collect();
    let total = usage["total"].take();
    let n = |v: &Value| comma(v.as_i64().unwrap_or(0));
    let said = format!(
        "{}: {} won spent of {}, {} left. {} findings to look at, {} checks not confirmed yet. The settlement is due on {}.",
        b.project.name, comma(total["before"].as_i64().unwrap_or(0) + total["submitted"].as_i64().unwrap_or(0)), n(&total["budget"]), n(&total["left"]), check["counts"]["need"], rules["unconfirmed"], b.project.due()
    );
    done(said, with_usual(json!({ "project": b.project.json(c)?, "projects": projects, "lines": usage["lines"], "total": total, "changes": budget::changes(b, book.percent())["items"], "left_to_do": check["left"], "counts": check["counts"], "rules": rules["items"], "reviews_waiting": waiting }), args, say))
}

fn find(c: &Connection, data: &std::path::Path, args: &Value, say: Say) -> Rpc {
    if let Some(id) = args["id"].as_i64() {
        if let Some((k, _)) = args.as_object().into_iter().flatten().find(|(k, _)| *k != "id" && *k != "project") {
            return Err(tell(format!("`id` asks for one expense: leave `{k}` out.")));
        }
        same_project(c, args, expense::project_of(c, id)?.ok_or_else(|| tell(format!("No expense {id}.")))?)?;
        let mut v = app::expense_whole(c, data, id, say)?;
        let p = project::asked(c, &expense::owner(c, id)?)?;
        v["project"] = brief(&p);
        let e = expense::get(c, id)?.ok_or_else(|| tell(format!("No expense {id}.")))?;
        v["expense"]["refunds"] = expense::refunds(&e)["items"].take();
        let e = &v["expense"];
        return done(format!("Expense {id} of {}: {} {} {} won, {}.", p.name, e["evidence"]["date"].as_str().unwrap_or_default(), e["vendor"].as_str().unwrap_or_default(), comma(e["exec"].as_i64().unwrap_or(0)), e["state"].as_str().unwrap_or_default()), v);
    }
    let book = Book::load(c, budget::load(c, args)?)?;
    let p = &book.budget.project;
    if args["evidence"] == true {
        if let Some((k, _)) = args.as_object().into_iter().flatten().find(|(k, _)| !["evidence", "project", "q"].contains(&k.as_str())) {
            return Err(tell(format!("With `evidence` only `q` narrows the list: leave `{k}` out.")));
        }
        let mut all = expense::evidences(&book.expenses, &s(args, "q"), usize::MAX)["items"].take();
        let (count, left) = (all.as_array().map_or(0, Vec::len), cut(&mut all, MOST));
        return done(format!("{}: {count} pieces of evidence have money left.{}", p.name, more(left)), json!({ "project": brief(p), "evidence": all, "count": count, "left_out": left }));
    }
    let mut v = expense::list(&book, args, MOST, say)?;
    v["project"] = brief(p);
    done(format!("{}: {} expenses, {} won. Page {} of {}.", p.name, v["count"], comma(v["exec"].as_i64().unwrap_or(0)), v["page"], v["pages"]), v)
}

fn more(left: usize) -> String {
    if left > 0 { format!(" {left} more are left out here.") } else { String::new() }
}

fn files_of(c: &Connection, data: &std::path::Path, args: &Value) -> Rpc {
    let p = project::asked(c, args)?;
    let mut all = files::list(c, data, p.id, args["shared"] == true)?["items"].take();
    if let Some(all) = all.as_array_mut() {
        all.retain(|f| (args["shared"] != false || f["shared"] == false) && args["loose"].as_bool().is_none_or(|loose| loose == (f["links"] == 0)));
    }
    let (count, left) = (all.as_array().map_or(0, Vec::len), cut(&mut all, ROWS));
    done(format!("{}: {count} files.{}", p.name, more(left)), json!({ "project": brief(&p), "files": all, "count": count, "left_out": left }))
}

fn reviews(c: &Connection, args: &Value) -> Rpc {
    let book = Book::load(c, budget::load(c, args)?)?;
    let p = &book.budget.project;
    let mut all = review::list(c, &book)?["items"].take();
    let waits = |r: &Value| r["state"] == "requested" && r["ours"] == "";
    let waiting = all.as_array().into_iter().flatten().filter(|r| waits(r)).count();
    if let Some(all) = all.as_array_mut() {
        all.retain(|r| args["waiting"].as_bool().is_none_or(|asked| asked == waits(r)));
    }
    let (count, left) = (all.as_array().map_or(0, Vec::len), cut(&mut all, ROWS));
    done(format!("{}: {count} correction requests, {waiting} of the project wait for an answer.{}", p.name, more(left)), json!({ "project": brief(p), "reviews": all, "count": count, "waiting": waiting, "left_out": left }))
}

fn sheet(c: &Connection, args: &Value, say: Say) -> Rpc {
    let b = budget::load(c, args)?;
    let mut v = import::now(c, &b, say)?;
    if v.is_null() {
        return done(format!("{}: the bulk entry table is empty.", b.project.name), json!({ "project": brief(&b.project), "rows": [], "count": 0 }));
    }
    let rows = v["rows"].as_array().cloned().unwrap_or_default();
    let pages = rows.len().div_ceil(MOST).max(1);
    let page = (args["page"].as_u64().unwrap_or(1) as usize).min(pages);
    v["rows"] = json!(rows.iter().skip((page - 1) * MOST).take(MOST).collect::<Vec<_>>());
    (v["project"], v["page"], v["pages"], v["count"]) = (brief(&b.project), json!(page), json!(pages), json!(rows.len()));
    done(format!("{}: {} rows wait in the bulk entry table, {} with an error, {} there already. Page {page} of {pages}.", b.project.name, rows.len(), v["counts"]["error"], v["counts"]["dup"]), v)
}

fn check(c: &Connection, args: &Value, say: Say) -> Rpc {
    let book = Book::load(c, budget::load(c, args)?)?;
    let p = &book.budget.project;
    let mut v = checks::check(c, &book, say)?;
    let asked = args["group"].as_str().unwrap_or_default();
    if let Some(acted) = v["acted"].as_array_mut() {
        acted.retain(|f| asked.is_empty() || f["group"] == asked);
    }
    let acted = v["acted"].as_array().map_or(0, Vec::len);
    let mut need = 0;
    if let Some(groups) = v["groups"].as_array_mut() {
        groups.retain(|g| asked.is_empty() || g["group"] == asked);
        for g in groups {
            g["count"] = json!(g["findings"].as_array().map_or(0, Vec::len));
            need += g["findings"].as_array().map_or(0, Vec::len);
            let over = cut(&mut g["findings"], ROWS);
            g["left_out"] = json!(over);
        }
    }
    v["acted_left_out"] = json!(cut(&mut v["acted"], ROWS));
    let looks = v["looks"]["items"].as_array().map_or(0, Vec::len);
    v["looks"]["count"] = json!(looks);
    v["looks"]["left_out"] = json!(cut(&mut v["looks"]["items"], ROWS));
    if let Some(month) = args["month"].as_str() {
        let mut list = checks::checklist(c, &book, month, say)?;
        for r in list["rows"].as_array_mut().into_iter().flatten() {
            r["text"] = json!(say.t(&format!("checklist.{}", r["item"].as_str().unwrap_or_default())));
        }
        v["checklist"] = list;
    }
    v["project"] = brief(p);
    v["note"] = json!(NO_VERDICT);
    let wait = match book.unconfirmed() {
        0 => String::new(),
        n => format!(" {n} checks gave nothing because the user has not confirmed them yet."),
    };
    let of = if asked.is_empty() { String::new() } else { format!(" in `{asked}`") };
    done(format!("{}: {need} findings to look at{of}, {acted} looked into.{wait} {NO_VERDICT}", p.name), v)
}

fn table(c: &Connection, e: &Env, args: &Value, outside: bool) -> Rpc {
    let say = e.say();
    let kind = args["kind"].as_str().unwrap_or_default();
    let book = Book::load(c, budget::load(c, args)?)?;
    let p = &book.budget.project;
    let only = args["only_submitted"] == true;
    let mut left = 0;
    let mut v = if kind == "findings" {
        let shown: HashSet<i64> = report::chosen(&book, only).iter().map(|e| e.id).collect();
        let all: Vec<Value> = checks::run(&book, say).iter().filter(|f| (f.group == "dup" || f.group == "missing") && f.expenses.iter().any(|id| shown.contains(id))).map(|f| f.json(&book)).collect();
        json!({ "findings": all, "note": NO_VERDICT })
    } else {
        report::make(c, &book, kind, only, say)?
    };
    for k in ["rows", "findings"] {
        left += cut(&mut v[k], ROWS);
        if v[k].is_null() && let Some(o) = v.as_object_mut() {
            o.remove(k);
        }
    }
    let mut room = ROWS;
    for g in v["groups"].as_array_mut().into_iter().flatten() {
        left += cut(&mut g["rows"], room);
        room -= g["rows"].as_array().map_or(0, Vec::len);
    }
    if kind != "daily" && let Some(o) = v.as_object_mut() {
        o.remove("groups");
    }
    v["left_out"] = json!(left);
    v["project"] = brief(p);
    v["kind"] = json!(kind);
    let mut said = format!("{}: the {kind} table.", p.name);
    if kind == "back" {
        said += " It is an estimate; the granting office settles the amount.";
    }
    if left > 0 {
        said += &format!(" {left} more rows are left out here; `save` gives all of them.");
    }
    if args["save"] != true {
        return done(said, v);
    }
    let file = export::make(c, &e.data, &book, &json!({ "kind": kind, "only_submitted": only }), say)?;
    let path = file["file"].as_str().unwrap_or_default();
    v["file"] = file["name"].clone();
    if outside {
        v["path"] = json!(e.data.join(path));
    }
    Ok(json!({ "summary": format!("{said} Saved as {}.", file["name"].as_str().unwrap_or_default()), "result": v, "files": [path] }))
}

fn add(c: &Connection, args: &Value, say: Say) -> Rpc {
    let rows = args["expenses"].as_array().map_or(&[][..], Vec::as_slice);
    let book = Book::load(c, budget::load(c, args)?)?;
    let before: HashSet<String> = checks::run(&book, say).into_iter().map(|f| f.key).collect();
    let rows: Vec<import::Row> = rows.iter().enumerate().map(|(i, v)| import::flat(i as i64, v)).collect();
    let seen = import::check(&book.budget, &book.expenses, &rows, say);
    let of = import::expenses(&seen);
    let values: Vec<Value> = of.iter().map(|x| x.1.clone()).collect();
    let batch = util::batch();
    let new = expense::add(c, &book.budget, &values, "ai", &batch, say)?;
    let added: Vec<Value> = new.iter().zip(&of).map(|(id, (at, _))| json!({ "id": id, "rows": at })).collect();
    let skipped: Vec<Value> = seen.iter().filter(|s| !s.on).map(|s| json!({ "row": s.n, "why": if s.status == "dup" { json!(["The same evidence date, vendor, amount and number are there already."]) } else { json!(s.errors) } })).collect();
    let after = Book::load(c, budget::load(c, &json!({ "project": book.budget.project.id }))?)?;
    let found: Vec<Value> = checks::run(&after, say).iter().filter(|f| !f.acted && !before.contains(&f.key)).map(|f| f.json(&after)).collect();
    let p = &after.budget.project;
    done(
        format!("{}: {} expenses added as drafts, {} rows left out, {} new findings to look at.", p.name, added.len(), skipped.len(), found.len()),
        json!({ "project": brief(p), "batch": batch, "added": added, "skipped": skipped, "new_findings": found, "note": NO_VERDICT }),
    )
}

// ---------- changing ----------
type Work = Box<dyn FnOnce(&Connection) -> Rpc>;

#[derive(Default)]
struct Plan {
    title: String,
    rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    stamp: String,
    work: Option<Work>,
}

/// What the assistant hears when what it wanted to change is not what it read.
fn settled(v: Value) -> Rpc {
    if v["gone"] == true {
        return Err(tell("It is deleted already. Nothing was saved."));
    }
    if !v["conflict"].is_null() {
        return Err(tell(format!("It changed since you read it, so nothing was saved. Now it is: {}", v["conflict"]["now"])));
    }
    Ok(v)
}

fn need_rev(v: &Value, what: &str) -> Out<()> {
    if v["id"].is_i64() && !v["rev"].is_i64() { Err(tell(format!("Read {what} first and send its `rev`. Nothing was saved."))) } else { Ok(()) }
}

/// The flat fields of an assistant over the shape an expense is saved in.
fn nested(e: &Expense, v: &Value) -> Rpc {
    let (mut out, mut evidence, mut line) = (Map::new(), Map::new(), Map::new());
    for (k, x) in v.as_object().into_iter().flatten() {
        match k.as_str() {
            "date" | "kind" | "number" | "issued" | "amount" | "subs" | "sub_text" => evidence.insert(k.clone(), x.clone()),
            // No id asks for an evidence of its own.
            "evidence_id" => evidence.insert("id".into(), if *x == 0 { Value::Null } else { x.clone() }),
            "line_id" | "goods" | "supply" | "vat" => line.insert(k.clone(), x.clone()),
            _ => out.insert(k.clone(), x.clone()),
        };
    }
    if !evidence.is_empty() {
        out.insert("evidence".into(), Value::Object(evidence));
    }
    if !line.is_empty() {
        if e.lines.len() != 1 || out.contains_key("lines") {
            return Err(tell("This expense has more than one line: send all of them in `lines`. Nothing was saved."));
        }
        line.insert("id".into(), json!(e.lines[0].id));
        out.insert("lines".into(), json!([line]));
    }
    // Amounts sent for each fund are the person's own division.
    for l in out.get_mut("lines").and_then(Value::as_array_mut).into_iter().flatten().filter(|l| l["funds"].is_object()) {
        l["auto"] = json!(false);
    }
    Ok(Value::Object(out))
}

/// Up to five names, and how many more.
fn names(all: impl ExactSizeIterator<Item = String>, say: Say) -> String {
    let n = all.len();
    let mut out: Vec<String> = all.take(NAMED).collect();
    if n > NAMED {
        out.push(say.with("card.more", &[("n", (n - NAMED).to_string())]));
    }
    out.join("\n")
}

fn named(e: &Expense) -> String {
    [e.evidence.date.as_str(), &clip(&e.vendor, 40), &clip(&e.purpose, 60), &comma(e.exec())].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
}

fn stamp(of: Value) -> String {
    sha(of.to_string().as_bytes())
}

/// The value of a check in words.
fn value_said(rule: &str, v: &Value, items: &Value, say: Say) -> String {
    let n = |k: &str| comma(v[k].as_i64().unwrap_or(0));
    match rule {
        "carry" => n("months"),
        "number" => n("digits"),
        "needs_approval" => format!("{}%", n("percent")),
        "quotes" => format!("{} {}, {}", n("from"), say.t("won"), n("count")),
        "sector" => clip(&strings(&v["words"]).join(", "), 300),
        "docs" => {
            let name = |key: &Value| items.as_array().into_iter().flatten().find(|i| i["key"] == *key).and_then(|i| i["name"].as_str()).unwrap_or_default().to_string();
            let row = |r: &Value| format!("{}: {} ({})", name(&r["item"]), say.t(&format!("label.{}", r["label"].as_str().unwrap_or_default())), comma(r["from"].as_i64().unwrap_or(0)));
            v["rows"].as_array().into_iter().flatten().map(row).collect::<Vec<_>>().join("\n")
        }
        _ => String::new(),
    }
}

/// What an action would do now. The card is in the language of `say`, the one the person reads.
fn plan(c: &Connection, tool: &Edit, act: &Act, data: PathBuf, texts: std::sync::Arc<Texts>, lang: String, args: &Value) -> Out<Plan> {
    let shown = texts.clone();
    let say = Say { texts: &shown, lang: &lang };
    let spoken = lang.clone();
    let a = args.clone();
    let id = args["id"].as_i64().unwrap_or(0);
    let t = |k: &str| say.t(&format!("card.{k}"));
    let label = |k: &str, v: String| (t(k), v);
    let forever = || (t("warning"), t("forever"));
    /// Expenses named in `ids`, all of one project.
    fn those(c: &Connection, args: &Value) -> Out<(Book, Vec<i64>)> {
        let which = ids(&args["ids"]);
        let book = Book::load(c, budget::load(c, &expense::owner(c, which[0]).map_err(|_| tell(format!("No expense {}. Nothing was done.", which[0])))?)?)?;
        match which.iter().find(|id| book.get(**id).is_none()) {
            Some(id) => Err(tell(format!("No expense {id} in {}. Nothing was done.", book.budget.project.name))),
            None => same_project(c, args, book.budget.project.id).map(|()| (book, which)),
        }
    }
    let revs = |book: &Book, which: &[i64]| json!(which.iter().filter_map(|id| book.get(*id)).map(|e| json!([e.id, e.rev, e.state])).collect::<Vec<_>>());
    let project_of_args = || project::asked(c, args);
    // What the answer names, once the work is done.
    let told = |c: &Connection, project: i64, said: &str, result: Value| {
        let p = project::get(c, project)?.ok_or_else(|| tell("The project is gone."))?;
        let mut result = if result.is_object() { result } else { json!({}) };
        result["project"] = brief(&p);
        done(format!("{}: {said}", p.name), result)
    };
    let free = |work: Work| Plan { work: Some(work), ..Default::default() };

    Ok(match (tool.name, act.name) {
        (EDIT_PROJECT, "save") => {
            let fields = args["fields"].clone();
            need_rev(&fields, "the project")?;
            free(Box::new(move |c| {
                let say = Say { texts: &texts, lang: &spoken };
                let mut v = fields;
                v["recalc"] = a["recalc"].clone();
                let out = settled(project::save(c, &v, false, say)?)?;
                if let Some(n) = out["ask"]["recalc"].as_i64() {
                    return Err(tell(format!("This would divide {n} draft expenses over the funds again. Ask the user, then call it with `recalc` true. Nothing was saved.")));
                }
                let id = out["id"].as_i64().unwrap_or(0);
                if v["settle"].is_object()
                    && let Some(p) = project::get(c, id)?
                {
                    project::save_settle(c, &p, &v["settle"])?;
                }
                told(c, id, "project saved.", json!({}))
            }))
        }
        (EDIT_BUDGET, "save_lines") => {
            let b = budget::load(c, args)?;
            let mut a = a;
            for l in a["lines"].as_array_mut().into_iter().flatten() {
                need_rev(l, "the budget line")?;
                as_on_screen(&b, l, say)?;
            }
            free(Box::new(move |c| {
                let out = settled(budget::save_lines(c, &b, &a, Say { texts: &texts, lang: &spoken })?)?;
                told(c, b.project.id, "budget saved.", out)
            }))
        }
        (EDIT_BUDGET, "save_change") => {
            need_rev(args, "the budget change")?;
            let b = if args["id"].is_i64() { budget::load(c, &budget::owner(c, "changes", id)?)? } else { budget::load(c, args)? };
            same_project(c, args, b.project.id)?;
            free(Box::new(move |c| {
                let percent = checks::percent(c, b.project.id)?;
                let out = settled(budget::save_change(c, &b, &a, percent)?)?;
                let b = budget::load(c, &json!({ "project": b.project.id }))?;
                let change = b.changes.iter().find(|h| out["id"] == h.id).map(|h| b.change_json(h, percent));
                told(c, b.project.id, "budget change saved.", json!({ "change": change }))
            }))
        }
        (EDIT_EXPENSE, "update") => {
            need_rev(args, "the expense")?;
            let e = expense::get(c, id)?.ok_or_else(|| tell(format!("No expense {id}. Nothing was saved.")))?;
            same_project(c, args, expense::project_of(c, id)?.unwrap_or(0))?;
            let mut v = nested(&e, &args["fields"])?;
            v["id"] = json!(id);
            v["rev"] = args["rev"].clone();
            free(Box::new(move |c| {
                let out = settled(app::save_expense(c, &v, "", "ai", &json!({}), Say { texts: &texts, lang: &spoken })?)?;
                let project = expense::project_of(c, id)?.unwrap_or(0);
                let checked = if out["active"] == 0 { " Nothing was checked: the user has not confirmed any rule yet.".into() } else { format!(" Checked by the {} confirmed rules.", out["active"]) };
                told(c, project, &format!("expense {id} saved. {} findings before, {} now.{checked}", out["before"], out["need"]), out)
            }))
        }
        (EDIT_EXPENSE, "set_state") => {
            let (book, which) = those(c, args)?;
            if let Some(e) = which.iter().filter_map(|id| book.get(*id)).find(|e| e.state == "submitted") {
                return Err(tell(format!("Expense {} is in the portal already; `reopen_submitted` takes it back. Nothing was changed.", e.id)));
            }
            free(Box::new(move |c| {
                let project = book.budget.project.id;
                let out = expense::set_state(c, book.budget, &a, "ai", Say { texts: &texts, lang: &spoken })?;
                if let Some(n) = out["ask"]["need"].as_i64() {
                    return Err(tell(format!("{n} findings are open on these. Tell the user, and call it with `force` true if they want to go on. Nothing was changed.")));
                }
                let n = |k: &str| out[k].as_array().map_or(0, Vec::len);
                told(c, project, &format!("{} expenses changed, {} left as they are.", n("done"), n("skipped")), out)
            }))
        }
        (EDIT_EXPENSE, "add") => free(Box::new(move |c| add(c, &a, Say { texts: &texts, lang: &spoken }))),
        (EDIT_EXPENSE, "undo_add") => {
            let b = budget::load(c, args)?;
            free(Box::new(move |c| {
                let batch = s(&a, "batch");
                let out = expense::undo(c, b.project.id, &batch)?;
                if out["n"] == 0 && out["kept"] == 0 {
                    return Err(tell(format!("No expenses of that `batch` are in {}. Nothing was done.", b.project.name)));
                }
                import::back(c, &b, &batch, Say { texts: &texts, lang: &spoken })?;
                told(c, b.project.id, &format!("{} expenses taken back, {} changed since and left.", out["n"], out["kept"]), out)
            }))
        }
        (EDIT_EXPENSE, "change_refund") => {
            let refund = args["refund_id"].as_i64().unwrap_or(0);
            let e = expense::refund_owner(c, refund)?;
            let b = budget::load(c, &expense::owner(c, e.id)?)?;
            same_project(c, args, b.project.id)?;
            free(Box::new(move |c| {
                let mut v = a;
                (v["id"], v["expense_id"], v["expense_rev"]) = (json!(refund), json!(e.id), v["rev"].clone());
                let out = settled(expense::save_refund(c, &b, &v, "ai")?)?;
                told(c, b.project.id, "refund saved.", out)
            }))
        }
        (EDIT_EXPENSE, "add_refund") => {
            let b = budget::load(c, &expense::owner(c, args["expense_id"].as_i64().unwrap_or(0))?)?;
            same_project(c, args, b.project.id)?;
            free(Box::new(move |c| {
                let mut v = a;
                // `id` would be a refund that exists.
                v["id"] = Value::Null;
                let out = settled(expense::save_refund(c, &b, &v, "ai")?)?;
                told(c, b.project.id, "refund saved.", out)
            }))
        }
        (EDIT_REVIEW, "save") => {
            need_rev(args, "the correction request")?;
            let of = if args["id"].is_i64() { review::get(c, id)?.map(|r| r.expense_id) } else { args["expense_id"].as_i64() };
            let of = of.ok_or_else(|| tell("Which expense is it about? Send `expense_id`."))?;
            let project = expense::project_of(c, of)?.ok_or_else(|| tell(format!("No expense {of}. Nothing was saved.")))?;
            same_project(c, args, project)?;
            free(Box::new(move |c| {
                let out = settled(review::save(c, project, &a, "ai")?)?;
                told(c, project, "correction request saved.", out)
            }))
        }
        (EDIT_REVIEW, "answer") => {
            if let Some(r) = review::get(c, id)? {
                same_project(c, args, expense::project_of(c, r.expense_id)?.unwrap_or(0))?;
            }
            free(Box::new(move |c| {
            // `action` is the name of the tool's own field.
            let v = json!({ "id": a["id"], "rev": a["rev"], "ours": a["ours"], "action": a["answer"], "todos": a["todos"] });
            let out = settled(review::answer(c, &v, "ai")?)?;
            let project = review::get(c, id)?.map(|r| expense::project_of(c, r.expense_id)).transpose()?.flatten().unwrap_or(0);
            told(c, project, "answer saved.", out)
            }))
        }
        (EDIT_FINDING, "reopen") => {
            let book = Book::load(c, budget::load(c, args)?)?;
            let key = s(args, "key");
            if !checks::run(&book, say).iter().any(|f| f.acted && f.key == key) {
                return Err(tell("No finding with that `key` is marked as looked into. Nothing was changed."));
            }
            free(Box::new(move |c| {
                checks::reopen(c, book.budget.project.id, &key)?;
                told(c, book.budget.project.id, "the finding is open again.", json!({}))
            }))
        }
        (EDIT_FINDING, "note") => {
            let book = Book::load(c, budget::load(c, args)?)?;
            free(Box::new(move |c| {
                checks::act(c, &book, &json!({ "key": a["key"], "note": a["note"], "confirm": false }), Say { texts: &texts, lang: &spoken })?;
                told(c, book.budget.project.id, "note saved. The finding stays open.", json!({}))
            }))
        }
        (EDIT_RULE, "set") => {
            let project = project_of_args()?.id;
            if ["value", "basis", "on"].iter().all(|k| args[*k].is_null()) {
                return Err(tell("`set` needs `value`, `basis` or `on`. Nothing was saved."));
            }
            free(Box::new(move |c| {
                settled(checks::save_rule(c, project, &json!({ "rule": a["rule"], "value": a["value"], "basis": a["basis"], "on": a["on"] }))?)?;
                let waits = checks::chosen_rules(c, project, &json!("all"))?.iter().any(|r| a["rule"] == *r);
                told(c, project, if waits { "check saved. The user has to confirm it before it gives results." } else { "check saved." }, json!({ "waits_for_user": waits }))
            }))
        }
        (EDIT_FILE, "update") => {
            let (_, project) = args["file_id"].as_i64().map(|id| files::get(c, id)).transpose()?.flatten().ok_or_else(|| tell("No such file. Nothing was saved."))?;
            same_project(c, args, project)?;
            free(Box::new(move |c| {
                files::edit(c, &json!({ "id": a["file_id"], "label": a["label"], "shared": a["shared"], "link": a["link"], "unlink": a["unlink"] }), "ai")?;
                told(c, project, "file saved.", json!({}))
            }))
        }
        (EDIT_PROJECT, "open") => {
            let p = project_of_args()?;
            free(Box::new(move |c| {
                project::open(c, p.id)?;
                told(c, p.id, "opened on the screen.", json!({}))
            }))
        }
        (EDIT_IMPORT, "clear") => {
            let b = budget::load(c, args)?;
            let v = import::now(c, &b, say)?;
            let n = v["counts"]["all"].as_i64().filter(|n| *n > 0).ok_or_else(|| tell("The table is empty already."))?;
            let some = v["rows"].as_array().into_iter().flatten().map(|r| ["date", "vendor", "purpose", "supply"].iter().filter_map(|k| r["values"][*k].as_str()).map(|x| clip(x, 40)).collect::<Vec<_>>().join(" · ")).collect::<Vec<_>>();
            let rows = vec![label("project", b.project.name.clone()), label("count", n.to_string()), label("which", names(some.into_iter(), say)), forever()];
            let stamp = stamp(json!([b.project.id, v["rows"]]));
            let work: Work = Box::new(move |c| {
                import::clear(c, b.project.id)?;
                told(c, b.project.id, &format!("{n} rows taken out of the bulk entry table."), json!({}))
            });
            Plan { title: t("clear_import"), rows, stamp, work: Some(work) }
        }
        (EDIT_IMPORT, what) => {
            let b = budget::load(c, args)?;
            if import::now(c, &b, say)?.is_null() {
                return Err(tell(format!("The bulk entry table of {} is empty. Nothing was done.", b.project.name)));
            }
            free(Box::new(move |c| {
                let say = Say { texts: &texts, lang: &spoken };
                let project = b.project.id;
                if what == "save" {
                    let out = import::save(c, &b, &a, say)?;
                    if let Some(n) = out["ask"]["gone"].as_i64() {
                        return Err(tell(format!("{n} rows name a budget item that is gone from the budget. Ask the user, then call it with `drop_gone` true: these rows stay in the table. Nothing was saved.")));
                    }
                    return told(c, project, &format!("{} expenses added as drafts from the bulk entry table.", out["n"]), out);
                }
                let v = match what {
                    "match_columns" => {
                        let map: Map<String, Value> = a["columns"].as_array().into_iter().flatten().map(|x| (x["index"].to_string(), x["field"].clone())).collect();
                        import::map(c, &b, &json!({ "map": map }), say)?
                    }
                    "update_row" => import::edit(c, &b, &a, say)?,
                    "add_row" => import::add(c, &b, say)?,
                    "remove_row" => import::remove(c, &b, &a, say)?,
                    _ => import::pick(c, &b, &a, say)?,
                };
                let row = v["rows"].as_array().into_iter().flatten().rfind(|r| if what == "add_row" { true } else { r["n"] == a["n"] }).cloned();
                told(c, project, "bulk entry table changed.", json!({ "counts": v["counts"], "columns": v["columns"], "row": row }))
            }))
        }
        (SAMPLE, "load") => free(Box::new(move |c| {
            let out = sample::load(c, &data, &util::today(), Say { texts: &texts, lang: &spoken })?;
            told(c, out["id"].as_i64().unwrap_or(0), if out["added"] == true { "added. Everything in it is made up." } else { "opened. It was there already." }, out.clone())
        })),

        (EDIT_EXPENSE, "mark_submitted") => {
            let (book, which) = those(c, args)?;
            let of: Vec<&Expense> = which.iter().filter_map(|id| book.get(*id)).collect();
            if let Some(e) = of.iter().find(|e| e.state == "submitted" || !e.lacks().is_empty()) {
                let why = if e.state == "submitted" { "is marked already".to_string() } else { format!("still lacks: {}", e.lacks().join(", ")) };
                return Err(tell(format!("Expense {} {why}. Nothing was changed.", e.id)));
            }
            let day = crate::rpc::day(&args["date"], "date")?;
            let day = if day.is_empty() { util::today() } else { day };
            let open = checks::run(&book, say).iter().filter(|f| !f.acted && f.expenses.iter().any(|id| which.contains(id))).count();
            let mut rows = vec![label("project", book.budget.project.name.clone()), label("count", of.len().to_string()), label("which", names(of.iter().map(|e| named(e)), say)), label("date", day.clone())];
            if open > 0 {
                rows.push(label("warning", say.with("panel.need_n", &[("n", open.to_string())])));
            }
            let stamp = stamp(json!([revs(&book, &which), day, open]));
            let work: Work = Box::new(move |c| {
                let project = book.budget.project.id;
                let out = expense::set_state(c, book.budget, &json!({ "ids": which, "state": "submitted", "date": day, "force": true }), "ai", Say { texts: &texts, lang: &spoken })?;
                told(c, project, &format!("{} expenses marked as entered in the portal.", out["done"].as_array().map_or(0, Vec::len)), out)
            });
            Plan { title: t("submit"), rows, stamp, work: Some(work) }
        }
        (EDIT_EXPENSE, "reopen_submitted") => {
            let (book, which) = those(c, args)?;
            let of: Vec<&Expense> = which.iter().filter_map(|id| book.get(*id)).collect();
            if let Some(e) = of.iter().find(|e| e.state != "submitted") {
                return Err(tell(format!("Expense {} is not marked as entered in the portal. Nothing was changed.", e.id)));
            }
            let reason = s(args, "reason");
            if reason.is_empty() {
                return Err(tell("`reason` is empty. Nothing was changed."));
            }
            let rows = vec![label("project", book.budget.project.name.clone()), label("count", of.len().to_string()), label("which", names(of.iter().map(|e| named(e)), say)), label("reason", reason.clone())];
            let stamp = stamp(json!([revs(&book, &which), reason]));
            let work: Work = Box::new(move |c| {
                let project = book.budget.project.id;
                let out = expense::set_state(c, book.budget, &json!({ "ids": which, "state": "draft", "reason": reason }), "ai", Say { texts: &texts, lang: &spoken })?;
                told(c, project, &format!("{} expenses are drafts again.", out["done"].as_array().map_or(0, Vec::len)), out)
            });
            Plan { title: t("reopen"), rows, stamp, work: Some(work) }
        }
        (EDIT_RULE, "confirm") => {
            let b = budget::load(c, args)?;
            let which = checks::chosen_rules(c, b.project.id, &json!(strings(&args["rules"])))?;
            if which.is_empty() {
                return Err(tell("`rules` is empty. Nothing was changed."));
            }
            let all = checks::list(c, &b, say)?;
            let of: Vec<&Value> = all["items"].as_array().into_iter().flatten().filter(|r| which.iter().any(|w| r["rule"] == *w)).collect();
            let mut rows = vec![label("project", b.project.name.clone()), label("count", of.len().to_string())];
            rows.extend(of.iter().map(|r| {
                let rule = r["rule"].as_str().unwrap_or_default();
                let parts = [value_said(rule, &r["value"], &all["docs_items"], say), clip(r["basis"].as_str().unwrap_or_default(), 200)];
                (say.t(&format!("rule.{rule}.name")), parts.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n"))
            }));
            let stamp = stamp(json!(of));
            let project = b.project.id;
            let work: Work = Box::new(move |c| {
                checks::confirm(c, project, &which)?;
                told(c, project, &format!("{} checks confirmed.", which.len()), json!({ "rules": which }))
            });
            Plan { title: t("confirm_rule"), rows, stamp, work: Some(work) }
        }
        (EDIT_FINDING, "confirm") => {
            let book = Book::load(c, budget::load(c, args)?)?;
            let found = checks::run(&book, say);
            let f = found.iter().find(|f| args["key"] == f.key).ok_or_else(|| tell("No such finding now. Read them again with subsidy_settlement_check."))?;
            let note = s(args, "note");
            if note.is_empty() {
                return Err(tell("`note` is empty. Nothing was changed."));
            }
            let rows = vec![
                label("project", book.budget.project.name.clone()), (say.t(&format!("rule.{}.name", f.rule)), f.text.clone()),
                label("which", names(f.expenses.iter().filter_map(|id| book.get(*id)).map(named).collect::<Vec<_>>().into_iter(), say)), label("note", note.clone()),
            ];
            let stamp = stamp(json!([f.key, f.stamp, note]));
            let key = f.key.clone();
            let work: Work = Box::new(move |c| {
                checks::act(c, &book, &json!({ "key": key, "note": note, "confirm": true }), Say { texts: &texts, lang: &spoken })?;
                told(c, book.budget.project.id, "finding marked as looked into.", json!({}))
            });
            Plan { title: t("confirm_finding"), rows, stamp, work: Some(work) }
        }
        (EDIT_FINDING, "mark_look") => {
            let of = args["expense_id"].as_i64().unwrap_or(0);
            let project = expense::project_of(c, of)?.ok_or_else(|| tell(format!("No expense {of}. Nothing was changed.")))?;
            same_project(c, args, project)?;
            let book = Book::load(c, budget::load(c, &json!({ "project": project }))?)?;
            let looks = checks::check(c, &book, say)?["looks"]["items"].take();
            let k = looks.as_array().into_iter().flatten().find(|k| k["expense"]["id"] == of).ok_or_else(|| tell(format!("The AI pointed out nothing about expense {of}. Nothing was changed.")))?;
            let state = s(args, "state");
            let word = |k: &str| say.t(&format!("card.look_{k}"));
            let rows = vec![
                label("project", book.budget.project.name.clone()), label("which", book.get(of).map(named).unwrap_or_default()), label("reason", k["reason"].as_str().unwrap_or_default().to_string()),
                label("value", format!("{} → {}", word(k["state"].as_str().unwrap_or_default()), word(&state))),
            ];
            let stamp = stamp(json!([k, state]));
            let work: Work = Box::new(move |c| {
                checks::mark_look(c, of, &state)?;
                told(c, project, "what the AI pointed out is marked.", json!({ "expense_id": of, "state": state }))
            });
            Plan { title: t("mark_look"), rows, stamp, work: Some(work) }
        }
        (EDIT_CHECKLIST, "save") => {
            let book = Book::load(c, budget::load(c, args)?)?;
            let month = s(args, "month");
            let now = checks::checklist(c, &book, &month, say)?;
            let mut results = args["results"].as_array().cloned().unwrap_or_default();
            let mut rows = vec![label("project", book.budget.project.name.clone()), (say.t("checklist.month"), month.clone())];
            for r in &mut results {
                let item = &s(r, "item");
                let old = now["rows"].as_array().into_iter().flatten().find(|x| x["item"] == **item).ok_or_else(|| tell(format!("No checklist item `{item}`. Nothing was saved.")))?;
                if r["action"].is_null() {
                    r["action"] = old["action"].clone();
                }
                let word = |v: &Value| v.as_str().filter(|k| !k.is_empty()).map_or_else(|| "-".to_string(), |k| say.t(&format!("result.{k}")));
                rows.push((say.t(&format!("checklist.{item}")), format!("{} → {} {}", word(&old["result"]), word(&r["result"]), clip(r["action"].as_str().unwrap_or_default(), 200)).trim().to_string()));
            }
            let kept: Vec<Value> = now["rows"].as_array().into_iter().flatten().map(|r| json!([r["item"], r["result"], r["action"]])).collect();
            let v = json!({ "month": month, "date": args["date"], "rows": results });
            let stamp = stamp(json!([kept, v]));
            let project = book.budget.project.id;
            let work: Work = Box::new(move |c| {
                checks::save_checklist(c, project, &v)?;
                told(c, project, "checklist saved.", json!({}))
            });
            Plan { title: t("checklist"), rows, stamp, work: Some(work) }
        }
        (EDIT_EXPENSE, "delete") => {
            let (book, which) = those(c, args)?;
            let of: Vec<&Expense> = which.iter().filter_map(|id| book.get(*id)).collect();
            if let Some(e) = of.iter().find(|e| e.state != "draft") {
                return Err(tell(format!("Expense {} is `{}`; only drafts can be deleted. Nothing was deleted.", e.id, e.state)));
            }
            let rows = vec![label("project", book.budget.project.name.clone()), label("count", of.len().to_string()), label("which", names(of.iter().map(|e| named(e)), say)), forever()];
            let stamp = stamp(revs(&book, &which));
            let work: Work = Box::new(move |c| {
                let project = book.budget.project.id;
                let out = expense::delete(c, project, &which, Say { texts: &texts, lang: &spoken })?;
                told(c, project, &format!("{} expenses deleted.", out["n"]), json!({ "deleted": which }))
            });
            Plan { title: t("delete_expenses"), rows, stamp, work: Some(work) }
        }
        (EDIT_EXPENSE, "delete_refund") => {
            let id = args["refund_id"].as_i64().unwrap_or(0);
            let e = expense::refund_owner(c, id)?;
            let b = budget::load(c, &expense::owner(c, e.id)?)?;
            same_project(c, args, b.project.id)?;
            let r = e.refunds.iter().find(|r| r.id == id).cloned().unwrap_or_default();
            let rows = vec![label("project", b.project.name.clone()), label("which", named(&e)), label("value", comma(r.supply + r.vat)), label("date", r.date.clone()), label("reason", r.reason.clone()), forever()];
            let stamp = stamp(json!([e.id, e.rev, r.id, r.supply, r.vat, r.reason, r.date, sum(&r.funds)]));
            let work: Work = Box::new(move |c| {
                expense::delete_refund(c, &b, id, "ai")?;
                told(c, b.project.id, "refund deleted.", json!({}))
            });
            Plan { title: t("delete_refund"), rows, stamp, work: Some(work) }
        }
        (EDIT_FILE, "delete") => {
            let (f, project) = args["file_id"].as_i64().map(|id| files::get(c, id)).transpose()?.flatten().ok_or_else(|| tell("No such file. Nothing was deleted."))?;
            same_project(c, args, project)?;
            if f.links > 0 {
                return Err(tell(format!("The file is on {} expenses; take it off them first with `update`. Nothing was deleted.", f.links)));
            }
            let of = project::get(c, project)?.map(|p| p.name).unwrap_or_default();
            let rows = vec![label("project", of), label("which", f.name.clone()), forever()];
            let stamp = stamp(json!([f.id, f.name, f.sha, f.links]));
            let work: Work = Box::new(move |c| {
                files::delete(c, &data, &json!(f.id))?;
                told(c, project, "file deleted.", json!({}))
            });
            Plan { title: t("delete_file"), rows, stamp, work: Some(work) }
        }
        (EDIT_BUDGET, "delete_line") => {
            let line = args["line_id"].as_i64().unwrap_or(0);
            let b = budget::load(c, &budget::owner(c, "budget_lines", line)?)?;
            same_project(c, args, b.project.id)?;
            if budget::used(c, b.project.id)?.contains(&line) {
                return Err(tell("Expenses or budget changes use this line. Nothing was deleted."));
            }
            let l = b.line(line).cloned().ok_or_else(|| tell("No such budget line. Nothing was deleted."))?;
            let rows = vec![label("project", b.project.name.clone()), label("which", format!("{} / {}", l.category, l.item)), label("value", comma(sum(&l.base))), forever()];
            let stamp = stamp(json!([l.id, l.rev, l.category, l.item, l.base]));
            let work: Work = Box::new(move |c| {
                budget::delete_line(c, line)?;
                told(c, b.project.id, "budget line deleted.", json!({}))
            });
            Plan { title: t("delete_line"), rows, stamp, work: Some(work) }
        }
        (EDIT_BUDGET, "delete_change") => {
            let b: Budget = budget::load(c, &budget::owner(c, "changes", id)?)?;
            same_project(c, args, b.project.id)?;
            let h = b.changes.iter().find(|h| h.id == id).cloned().ok_or_else(|| tell("No such budget change. Nothing was deleted."))?;
            let rows = vec![
                label("project", b.project.name.clone()), label("which", h.reason.clone()), label("date", h.date.clone()), label("value", comma(budget::moved(&h))),
                (say.t("col.state"), say.t(&format!("change_state.{}", h.state))), forever(),
            ];
            let stamp = stamp(json!([h.id, h.rev, h.reason, h.state, h.date, h.rows]));
            let work: Work = Box::new(move |c| {
                budget::delete_change(c, &b, id)?;
                told(c, b.project.id, "budget change deleted.", json!({}))
            });
            Plan { title: t("delete_change"), rows, stamp, work: Some(work) }
        }
        _ => {
            let p = if tool.name == SAMPLE {
                project::sample_id(c)?.map(|id| project::get(c, id)).transpose()?.flatten().ok_or_else(|| tell("There is no sample to remove."))?
            } else {
                project_of_args()?
            };
            let v = p.json(c)?;
            let rows = vec![label("project", p.name.clone()), label("expenses", v["expenses"].to_string()), label("files", v["files"].to_string()), forever()];
            // A day later the same project is still the same.
            let stamp = stamp(json!([p.id, p.rev, p.name, v["expenses"], v["files"], crate::db::count(c, "SELECT coalesce(sum(rev), 0) FROM expenses WHERE project_id = ?1", [p.id])?]));
            let work: Work = Box::new(move |c| {
                project::delete(c, p.id, &data)?;
                done(format!("{} deleted with its expenses and files.", p.name), json!({ "deleted": brief(&p) }))
            });
            Plan { title: t(if tool.name == SAMPLE { "clear_sample" } else { "delete_project" }), rows, stamp, work: Some(work) }
        }
    })
}

/// A usual budget item by its name in another language is the one the screen has a name for.
fn as_on_screen(b: &Budget, l: &mut Value, say: Say) -> Out<()> {
    let old = l["id"].as_i64().and_then(|id| b.line(id));
    let said = |k: &str, kept: Option<&String>| l[k].as_str().map(|x| x.trim().to_string()).or_else(|| kept.cloned()).unwrap_or_default();
    let (category, item) = (said("category", old.map(|o| &o.category)), said("item", old.map(|o| &o.item)));
    if b.lines.iter().any(|x| x.category == category && x.item == item) {
        return Ok(());
    }
    let Some(code) = LANGS.iter().find_map(|lang| Some(budget::known_code(&budget::standard(Say { texts: say.texts, lang }), &category, &item)).filter(|c| !c.is_empty())) else { return Ok(()) };
    if let Some(there) = b.lines.iter().find(|x| x.code == code) {
        if old.is_none() {
            return Err(tell(format!("The budget has this item already as `{} / {}`: line {}, rev {}. Send its `id` and `rev` to change it. Nothing was saved.", there.category, there.item, there.id, there.rev)));
        }
        if old.is_some_and(|o| o.id == there.id) {
            (l["category"], l["item"]) = (json!(there.category), json!(there.item));
            return Ok(());
        }
    }
    let std = budget::standard(say);
    if let Some(c) = std.iter().find(|c| code.starts_with(&c.code)) {
        l["category"] = json!(c.name);
        l["item"] = json!(c.items.iter().find(|(k, _)| *k == code).map_or(&c.name, |(_, n)| n));
    }
    Ok(())
}

fn edit(app: &App, tool: &Edit, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let e = app.env();
    let name = args["action"].as_str().unwrap_or_default();
    if outside && tool.acts.iter().any(|a| a.asks && a.name == name) {
        return Err(tell(format!("`{name}` works only in a conversation inside the app, where the user can approve it")));
    }
    let act = tool.act(args)?;
    app.write(true, |c| {
        let plan = plan(c, tool, act, e.data.clone(), e.texts.clone(), e.lang.clone(), args)?;
        if act.asks && given != Some(&json!(plan.stamp)) {
            return Err(tell(if given.is_some_and(|g| !g.is_null()) {
                "What this would change is not what the user approved any more, so nothing was done. Call it again to show a new card."
            } else {
                "This needs the user's approval on a card in the app. Nothing was done."
            }));
        }
        plan.work.map_or_else(|| Err(tell("Nothing to do.")), |work| work(c))
    })
}

/// The tool of that name that changes something.
fn editing(name: &str) -> Option<&'static Edit> {
    static ALL: [Edit; EDITS.len()] = EDITS;
    ALL.iter().find(|e| e.name == name)
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    let e = app.env();
    let args = &meant(args);
    let run = || {
        if let Some(tool) = editing(name) {
            return edit(app, tool, args, stamp, outside);
        }
        let reads = reads();
        let tool = reads.iter().find(|t| t["name"] == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
        fits(name, args, &tool["inputSchema"])?;
        if let Some(k) = strings(&tool["inputSchema"]["required"]).iter().find(|k| args[k.as_str()].is_null()) {
            return Err(tell(format!("`{name}` needs `{k}`")));
        }
        app.read(|c| match name {
            OVERVIEW => overview(c, args, e.say()),
            EXPENSES => find(c, &e.data, args, e.say()),
            FILES => files_of(c, &e.data, args),
            CHECK => check(c, args, e.say()),
            REVIEWS => reviews(c, args),
            IMPORT => sheet(c, args, e.say()),
            _ => table(c, &e, args, outside),
        })
    };
    run().map_err(|f| english(&e.texts, f))
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let args = &meant(args);
    let tool = editing(name).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
    let act = tool.act(args)?;
    if !act.asks {
        return Err(tell(format!("`{}` needs no card", act.name)));
    }
    let e = app.env();
    let plan = app.read(|c| plan(c, tool, act, e.data.clone(), e.texts.clone(), lang.to_string(), args)).map_err(|f| english(&e.texts, f))?;
    let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
    Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
}
