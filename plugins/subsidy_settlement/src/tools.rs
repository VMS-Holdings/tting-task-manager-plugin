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
use crate::{export, files, import, report, review, sample, util};
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::path::PathBuf;

const OVERVIEW: &str = "subsidy_settlement_overview";
const EXPENSES: &str = "subsidy_settlement_expenses";
const CHECK: &str = "subsidy_settlement_check";
const REPORT: &str = "subsidy_settlement_report";
const ADD: &str = "subsidy_settlement_add";
const EDIT: &str = "subsidy_settlement_edit";
const MOST: usize = 100;
/// Things named on a card.
const NAMED: usize = 5;
/// Rows of a table given in an answer. A saved spreadsheet has them all.
const ROWS: usize = 200;
const NO_VERDICT: &str = "These are things to look at, not a verdict on whether the spending is allowed. The granting office decides that.";

/// One action of `subsidy_settlement_edit`.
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

const fn card_act(name: &'static str, does: &'static str, needs: &'static [&'static str], may: &'static [&'static str]) -> Act {
    Act { name, does, needs, may, asks: true }
}

const ACTS: [Act; 24] = [
    act("save_project", "Changes a project, or adds one when `fields.id` is left out (then `name`, `start` and `end` are needed). To change one send its `id` and `rev` from subsidy_settlement_overview.", &["fields"], &["recalc"]),
    act("save_budget", "Adds or changes budget lines. A line that exists needs its `id` and `rev`.", &["lines"], &[]),
    act("save_change", "Adds or changes a budget change. One that exists needs `id` and `rev`.", &["reason", "state", "rows"], &["id", "rev", "date"]),
    act("update_expense", "Changes fields of one expense. Fields left out stay. An expense already in the portal keeps its amounts, dates and vendor.", &["id", "rev", "fields"], &[]),
    act("set_state", "Moves expenses between `draft` and `ready`. With open findings it says how many and does nothing unless `force` is true.", &["ids", "state"], &["force"]),
    act("add_refund", "Writes down money given back on one line of an expense.", &["expense_id", "supply", "vat", "reason", "date"], &["line_id", "fee", "received"]),
    act("save_review", "Writes down a correction request of the granting office. One that exists needs `id` and `rev`.", &["content"], &["id", "rev", "expense_id", "state", "disallowed", "date"]),
    act("answer_review", "Saves what was done about a correction request.", &["id", "rev"], &["ours", "answer", "todos"]),
    act("note_finding", "Writes a note on a finding. It stays open.", &["key", "note"], &[]),
    act("set_rule", "Changes the value or the source sentence of a check. A new value has to be confirmed by the user again.", &["rule"], &["value", "basis"]),
    act("attach_label", "Changes what document an attached file is, whether it is shared, and which expenses it is on. New files are attached only on the screen.", &["file_id"], &["label", "shared", "link", "unlink"]),
    act("load_sample", "Opens a made-up project to look around in.", &[], &[]),
    card_act("mark_submitted", "Marks expenses as entered in the portal. Only when the user says they entered them.", &["ids"], &["date"]),
    card_act("reopen_submitted", "Takes expenses entered in the portal back to `draft`.", &["ids", "reason"], &[]),
    card_act("confirm_rule", "Marks checks as compared with the project's guidelines. Only what the user read.", &["rules"], &[]),
    card_act("confirm_finding", "Marks a finding as looked into, with what was done.", &["key", "note"], &[]),
    card_act("save_checklist", "Saves results of the monthly checklist.", &["month", "results"], &["date"]),
    card_act("delete_expenses", "Deletes draft expenses.", &["ids"], &[]),
    card_act("delete_refund", "Deletes a refund.", &["id"], &[]),
    card_act("delete_file", "Deletes a file that is on no expense.", &["file_id"], &[]),
    card_act("delete_budget_line", "Deletes a budget line that nothing uses.", &["line_id"], &[]),
    card_act("delete_change", "Deletes a budget change.", &["id"], &[]),
    card_act("clear_sample", "Deletes the made-up project. The user's own stay.", &[], &[]),
    card_act("delete_project", "Deletes a project with all its expenses and files. Needs `project`.", &["project"], &[]),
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

fn date(about: &str) -> Value {
    json!({ "type": "string", "pattern": "^\\d{4}-\\d{2}-\\d{2}$", "description": format!("{about} YYYY-MM-DD.") })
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

fn field(name: &str) -> Value {
    match name {
        "ids" => many(json!({ "type": "integer" }), "Ids of expenses, from subsidy_settlement_expenses."),
        "id" => whole("Id of what is changed or deleted: an expense, a refund, a review or a budget change, as the action says."),
        "rev" => whole("`rev` of it as you last read it. When it changed since, nothing is saved."),
        "expense_id" => whole("Id of the expense."),
        "file_id" => whole("Id of the file, from one expense read with `id`."),
        "line_id" => whole("add_refund: id of the line inside the expense, needed when it has more than one. delete_budget_line: id of the budget line."),
        "project" => whole(PROJECT),
        "state" => words("set_state: draft or ready. save_change: draft, requested, approved, or applied (without approval). save_review: requested or done."),
        "force" => json!({ "type": "boolean", "description": "Go on although findings are open. Only after the user said so." }),
        "recalc" => json!({ "type": "boolean", "description": "Divide draft expenses over the funds again after `taxed` changed." }),
        "reason" => words("Why."),
        "note" => words("What was looked into or done."),
        "key" => words("Key of the finding, from subsidy_settlement_check."),
        "date" => date("Approval day of a budget change, day of a refund, a review, the entry in the portal or the check."),
        "received" => date("Day the refunded money came in. Leave it out while it has not."),
        "supply" => won("Refunded amount without VAT."),
        "vat" => won("Refunded VAT."),
        "fee" => won("Cancellation fee."),
        "disallowed" => won("Amount the office does not allow, as it wrote it."),
        "content" => words("The request as the office wrote it."),
        "ours" => one_of(&["fixed", "noted"], "fixed: corrected, noted: read, nothing to correct."),
        "answer" => words("What was done, for the office."),
        "todos" => json!({ "type": "array", "maxItems": MOST, "items": schema(json!({ "text": { "type": "string" }, "done": { "type": "boolean" } }), &["text"]) }),
        "rule" => one_of(&RULES.map(|r| r.0), "The check."),
        "rules" => many(json!({ "type": "string", "enum": RULES.map(|r| r.0) }), "The checks."),
        "value" => json!({ "type": "object", "description": "carry {months}, needs_approval {percent}, number {digits}, quotes {from: won, count}, sector {words: []}, docs {rows: [{item: key of a budget line or \"\" for all, label, from: won}]}. Other checks have none." }),
        "basis" => words("The sentence of the guidelines it comes from."),
        "label" => one_of(&files::LABELS, "What document the file is."),
        "shared" => json!({ "type": "boolean", "description": "Kept for the whole project, not for one expense." }),
        "link" => many(json!({ "type": "integer" }), "Expenses to put the file on."),
        "unlink" => many(json!({ "type": "integer" }), "Expenses to take the file off."),
        "month" => json!({ "type": "string", "pattern": "^\\d{4}-\\d{2}$", "description": "YYYY-MM." }),
        "results" => many(schema(json!({ "item": { "type": "string", "description": "i1 to i15 or d1 to d6, from subsidy_settlement_check with `month`." }, "result": { "type": "string", "enum": ["fine", "need", ""] }, "action": { "type": "string" } }), &["item", "result"]), "Results the user gave."),
        "rows" => many(schema(json!({ "line_id": whole("Id of the budget line."), "delta": by_fund("What is added, or taken away with a minus.", true) }), &["line_id", "delta"]), "The moves."),
        "lines" => many(
            schema(json!({ "id": whole("Id of a line that exists."), "rev": whole("Its rev."), "category": words("Budget category."), "item": words("Budget item."), "code": words("Code like 210-01."), "basis": words("How the amount was reckoned."),
                "next_month": { "type": "boolean", "description": "Billed in the month after." }, "base": by_fund("The budget first approved.", false) }), &[]),
            "The budget lines.",
        ),
        _ => json!({}),
    }
}

/// `fields` holds a project or an expense, whichever the action is about.
fn fields_schema() -> Value {
    let mut props = expense_fields();
    let lines = schema(json!({ "id": whole("Id of a line that exists. Lines left out are removed."), "line_id": whole("Id of the budget line."), "goods": { "type": "string" }, "supply": won("Without VAT."), "vat": won("VAT."),
        "funds": by_fund("What each fund pays. Without it the amount is divided by the budget.", false) }), &[]);
    let more = json!({
        "line_id": whole("Budget line, for an expense with one line."), "sub_text": words("Free name of the evidence, when subs has etc."),
        "contracted": date("Day of the contract."), "delivered": date("Day of delivery."), "contract_kind": one_of(&CONTRACTS, "Kind of contract."), "asset": { "type": "boolean", "description": "An important asset." },
        "lines": many(lines, "All lines of the expense."),
        "id": whole("Id of the project."), "rev": whole("Rev of the project."), "name": words("Name of the project."), "year": whole("Business year."), "start": date("First day."), "end": date("Last day."),
        "taxed": { "type": "boolean", "description": "The organisation gets VAT back, so VAT is not paid by the subsidy." }, "due_months": whole("Months after the end until the settlement is due, 0 to 12."),
        "funds": { "type": "array", "items": schema(json!({ "kind": { "type": "string", "enum": FUNDS }, "total": won("Total.") }), &["kind", "total"]) },
        "alloc": schema(json!({ "mode": { "type": "string", "enum": ["auto", "direct"] }, "unit": { "type": "integer", "enum": [1, 10] } }), &[]),
        "limits": schema(Value::Object(LIMITS.iter().map(|(k, _)| (k.to_string(), won("Amount from which public purchasing applies."))).collect()), &[]),
        "settle": schema(json!({ "interest": won("Interest."), "income": won("Income to give back."), "carry_in": won("Carried in."), "carry_in_used": won("Spent of it."), "carry_out": won("Carried out.") }), &[]),
    });
    props.extend(more.as_object().cloned().unwrap_or_default());
    json!({ "type": "object", "properties": props, "additionalProperties": false,
        "description": "update_expense: purpose, date, vendor, kind, subs, sub_text, number, issued, amount, vendor_type, biz_no, sector, holder, pay_method, paid, contracted, delivered, contract_kind, asset, withholding, memo, and either `lines` or for one line line_id, goods, supply, vat. save_project: id, rev, name, year, start, end, taxed, purpose, memo, funds, due_months, alloc, limits, settle." })
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let acts: Vec<&Act> = ACTS.iter().filter(|a| !outside || !a.asks).collect();
    let line = |a: &&Act| {
        let some = |label: &str, of: &[&str]| if of.is_empty() { String::new() } else { format!(" {label} `{}`.", of.join("`, `")) };
        format!("- `{}`: {}{}{}{}", a.name, a.does, some("Needs", a.needs), some("May have", a.may), if a.asks { " The user approves it on a card." } else { "" })
    };
    let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() })), ("project".to_string(), whole(PROJECT))]);
    for k in acts.iter().flat_map(|a| a.needs.iter().chain(a.may)) {
        props.insert(k.to_string(), if *k == "fields" { fields_schema() } else { field(k) });
    }
    let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
    let mut edit = json!({ "name": EDIT, "description": format!("Changes a subsidised project: its budget, expenses, refunds, correction requests, checks and files. Amounts are whole won, days YYYY-MM-DD.\n{}", acts.iter().map(line).collect::<Vec<_>>().join("\n")),
        "inputSchema": schema(Value::Object(props), &["action"]), "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() } });
    if !asking.is_empty() {
        edit["ask"] = json!(asking);
    }
    let mut row = expense_fields();
    row.insert("item".into(), words("Name or code of the budget item, exactly as in subsidy_settlement_overview."));
    row.insert("category".into(), words("Budget category, when two items have the same name."));
    row.insert("group".into(), words("Rows with the same group become the lines of one expense."));
    row.insert("funds".into(), by_fund("What each fund pays. Without it the amount is divided by the budget.", false));
    let rules: Vec<&str> = ["", "need"].into_iter().chain(RULES.iter().map(|r| r.0)).collect();
    vec![
        json!({ "name": OVERVIEW, "description": "A subsidised project at a glance: the projects, budget lines with what is spent and left, budget changes, what is left to do before the settlement is due, and which checks the user confirmed. Amounts are whole won.",
            "annotations": { "readOnlyHint": true }, "inputSchema": schema(json!({ "project": whole(PROJECT) }), &[]) }),
        json!({ "name": EXPENSES, "description": "Finds expenses, 100 a page, the newest first. With `id` it gives everything about one: lines, evidence, file names, findings, correction requests and history. Amounts are whole won.",
            "annotations": { "readOnlyHint": true },
            "inputSchema": schema(json!({ "project": whole(PROJECT), "id": whole("Id of one expense."), "q": words("Text in the vendor, purpose, goods, memo or approval number."), "from": date("First evidence date."), "to": date("Last evidence date."),
                "states": { "type": "array", "items": { "type": "string", "enum": ["draft", "ready", "submitted", "cancelled"] }, "description": "draft: being written, ready: ready for the portal, submitted: entered in the portal, cancelled: refunded in full." },
                "line_ids": { "type": "array", "items": { "type": "integer" }, "description": "Budget lines. 0: none chosen yet." }, "finding": one_of(&rules, "need: any open finding, or one check."), "page": { "type": "integer", "minimum": 1 } }), &[]) }),
        json!({ "name": CHECK, "description": format!("What the checks found in a project, by group: used twice, papers missing, outside the period, over budget, amounts that do not fit, vendors. Only checks the user confirmed give results. With `month` it gives the checklist of that month too. {NO_VERDICT}"),
            "annotations": { "readOnlyHint": true },
            "inputSchema": schema(json!({ "project": whole(PROJECT), "group": one_of(&GROUPS, "Only this group."), "month": { "type": "string", "pattern": "^\\d{4}-\\d{2}$", "description": "Also the monthly checklist of YYYY-MM." } }), &[]) }),
        json!({ "name": REPORT, "description": "A settlement table. summary: by budget item, daily: every expense by item and day, index: numbered evidence, funds: by fund, back: estimate of the money to give back, findings: what looks used twice or left out. With `save` it is also saved as a spreadsheet. Amounts are whole won.",
            "annotations": { "readOnlyHint": false },
            "inputSchema": schema(json!({ "project": whole(PROJECT), "kind": { "type": "string", "enum": ["summary", "daily", "index", "funds", "back", "findings"] },
                "only_submitted": { "type": "boolean", "description": "Only expenses entered in the portal." }, "save": { "type": "boolean", "description": "Save it as an xlsx file." } }), &["kind"]) }),
        json!({ "name": ADD, "description": "Adds 1 to 100 expenses as drafts, checked like the bulk entry of the screen. A row with an error or one that is there already is left out and reported; the others go in. Answers with what the checks newly found. Never make up a number, date or amount: leave out what the evidence does not say. Amounts are whole won, days YYYY-MM-DD.",
            "annotations": { "readOnlyHint": false },
            "inputSchema": schema(json!({ "project": whole(PROJECT), "expenses": { "type": "array", "minItems": 1, "maxItems": MOST, "items": schema(Value::Object(row), &import::MUST) } }), &["expenses"]) }),
        edit,
    ]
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

fn overview(c: &Connection, args: &Value, say: Say) -> Rpc {
    let projects: Vec<Value> = project::list(c)?.iter().map(brief).collect();
    if projects.is_empty() {
        return done("There is no project yet. `save_project` of subsidy_settlement_edit adds one.", json!({ "projects": [] }));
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
    done(said, json!({ "project": b.project.json(c)?, "projects": projects, "lines": usage["lines"], "total": total, "changes": budget::changes(b, book.percent())["items"], "left_to_do": check["left"], "counts": check["counts"], "rules": rules["items"], "reviews_waiting": waiting }))
}

fn find(c: &Connection, data: &std::path::Path, args: &Value, say: Say) -> Rpc {
    if let Some(id) = args["id"].as_i64() {
        let mut v = app::expense_whole(c, data, id, say)?;
        let p = project::asked(c, &expense::owner(c, id)?)?;
        v["project"] = brief(&p);
        let e = &v["expense"];
        return done(format!("Expense {id} of {}: {} {} {} won, {}.", p.name, e["evidence"]["date"].as_str().unwrap_or_default(), e["vendor"].as_str().unwrap_or_default(), comma(e["exec"].as_i64().unwrap_or(0)), e["state"].as_str().unwrap_or_default()), v);
    }
    let book = Book::load(c, budget::load(c, args)?)?;
    let mut v = expense::list(&book, args, MOST, say)?;
    let p = &book.budget.project;
    v["project"] = brief(p);
    done(format!("{}: {} expenses, {} won. Page {} of {}.", p.name, v["count"], comma(v["exec"].as_i64().unwrap_or(0)), v["page"], v["pages"]), v)
}

fn check(c: &Connection, args: &Value, say: Say) -> Rpc {
    let book = Book::load(c, budget::load(c, args)?)?;
    let p = &book.budget.project;
    let mut v = checks::check(c, &book, say)?;
    let asked = args["group"].as_str().unwrap_or_default();
    if !asked.is_empty() && !GROUPS.contains(&asked) {
        return Err(tell(format!("`group` must be one of: {}", GROUPS.join(", "))));
    }
    if let Some(groups) = v["groups"].as_array_mut() {
        groups.retain(|g| asked.is_empty() || g["group"] == asked);
        for g in groups {
            let over = cut(&mut g["findings"], ROWS);
            g["left_out"] = json!(over);
        }
    }
    cut(&mut v["acted"], ROWS);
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
    done(format!("{}: {} findings to look at, {} looked into.{wait} {NO_VERDICT}", p.name, v["counts"]["need"], v["counts"]["acted"]), v)
}

fn table(c: &Connection, e: &Env, args: &Value, outside: bool) -> Rpc {
    let say = e.say();
    let kind = args["kind"].as_str().unwrap_or_default();
    if kind != "findings" && !report::KINDS.contains(&kind) {
        return Err(tell("`kind` must be one of: summary, daily, index, funds, back, findings"));
    }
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
    let rows = args["expenses"].as_array().filter(|r| (1..=MOST).contains(&r.len())).ok_or_else(|| tell(format!("`expenses` must hold 1 to {MOST} expenses")))?;
    let book = Book::load(c, budget::load(c, args)?)?;
    let before: HashSet<String> = checks::run(&book, say).into_iter().map(|f| f.key).collect();
    let rows: Vec<import::Row> = rows.iter().enumerate().map(|(i, v)| import::flat(i as i64, v)).collect();
    let seen = import::check(&book.budget, &book.expenses, &rows, say);
    let of = import::expenses(&seen);
    let values: Vec<Value> = of.iter().map(|x| x.1.clone()).collect();
    let new = expense::add(c, &book.budget, &values, "ai", &util::batch(), say)?;
    let added: Vec<Value> = new.iter().zip(&of).map(|(id, (at, _))| json!({ "id": id, "rows": at })).collect();
    let skipped: Vec<Value> = seen.iter().filter(|s| !s.on).map(|s| json!({ "row": s.n, "why": if s.status == "dup" { json!(["The same evidence date, vendor, amount and number are there already."]) } else { json!(s.errors) } })).collect();
    let after = Book::load(c, budget::load(c, &json!({ "project": book.budget.project.id }))?)?;
    let found: Vec<Value> = checks::run(&after, say).iter().filter(|f| !f.acted && !before.contains(&f.key)).map(|f| f.json(&after)).collect();
    let p = &after.budget.project;
    done(
        format!("{}: {} expenses added as drafts, {} rows left out, {} new findings to look at.", p.name, added.len(), skipped.len(), found.len()),
        json!({ "project": brief(p), "added": added, "skipped": skipped, "new_findings": found, "note": NO_VERDICT }),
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
            "line_id" | "goods" | "supply" | "vat" => line.insert(k.clone(), x.clone()),
            "id" | "rev" | "files" | "evidence" => None,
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
fn plan(c: &Connection, data: PathBuf, texts: std::sync::Arc<Texts>, lang: String, args: &Value) -> Out<(&'static Act, Plan)> {
    let name = args["action"].as_str().unwrap_or_default();
    let act = ACTS.iter().find(|a| a.name == name).ok_or_else(|| tell(format!("`action` must be one of: {}", ACTS.iter().map(|a| a.name).collect::<Vec<_>>().join(", "))))?;
    if let Some(k) = act.needs.iter().find(|k| args[**k].is_null()) {
        return Err(tell(format!("`{name}` needs `{k}`. Nothing was saved.")));
    }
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
        if which.is_empty() || which.len() > MOST {
            return Err(tell(format!("`ids` must hold 1 to {MOST} ids")));
        }
        let book = Book::load(c, budget::load(c, &expense::owner(c, which[0]).map_err(|_| tell(format!("No expense {}. Nothing was done.", which[0])))?)?)?;
        match which.iter().find(|id| book.get(**id).is_none()) {
            Some(id) => Err(tell(format!("No expense {id} in {}. Nothing was done.", book.budget.project.name))),
            None => Ok((book, which)),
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

    let plan = match act.name {
        "save_project" => {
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
        "save_budget" => {
            let b = budget::load(c, args)?;
            for l in args["lines"].as_array().into_iter().flatten() {
                need_rev(l, "the budget line")?;
            }
            free(Box::new(move |c| {
                let out = settled(budget::save_lines(c, &b, &a, Say { texts: &texts, lang: &spoken })?)?;
                told(c, b.project.id, "budget saved.", out)
            }))
        }
        "save_change" => {
            need_rev(args, "the budget change")?;
            if !CHANGE_STATES.contains(&args["state"].as_str().unwrap_or_default()) {
                return Err(tell(format!("`state` must be one of: {}", CHANGE_STATES.join(", "))));
            }
            let b = if args["id"].is_i64() { budget::load(c, &budget::owner(c, "changes", id)?)? } else { budget::load(c, args)? };
            free(Box::new(move |c| {
                let percent = checks::percent(c, b.project.id)?;
                let out = settled(budget::save_change(c, &b, &a, percent)?)?;
                let b = budget::load(c, &json!({ "project": b.project.id }))?;
                let change = b.changes.iter().find(|h| out["id"] == h.id).map(|h| b.change_json(h, percent));
                told(c, b.project.id, "budget change saved.", json!({ "change": change }))
            }))
        }
        "update_expense" => {
            need_rev(args, "the expense")?;
            let e = expense::get(c, id)?.ok_or_else(|| tell(format!("No expense {id}. Nothing was saved.")))?;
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
        "set_state" => {
            let (book, which) = those(c, args)?;
            if !["draft", "ready"].contains(&args["state"].as_str().unwrap_or_default()) {
                return Err(tell("`state` must be draft or ready. `mark_submitted` is for what the user entered in the portal."));
            }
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
        "add_refund" => {
            let b = budget::load(c, &expense::owner(c, args["expense_id"].as_i64().unwrap_or(0))?)?;
            free(Box::new(move |c| {
                let mut v = a;
                // `id` would be a refund that exists.
                v["id"] = Value::Null;
                let out = settled(expense::save_refund(c, &b, &v, "ai")?)?;
                told(c, b.project.id, "refund saved.", out)
            }))
        }
        "save_review" => {
            need_rev(args, "the correction request")?;
            let of = if args["id"].is_i64() { review::get(c, id)?.map(|r| r.expense_id) } else { args["expense_id"].as_i64() };
            let of = of.ok_or_else(|| tell("Which expense is it about? Send `expense_id`."))?;
            let project = expense::project_of(c, of)?.ok_or_else(|| tell(format!("No expense {of}. Nothing was saved.")))?;
            free(Box::new(move |c| {
                let out = settled(review::save(c, project, &a, "ai")?)?;
                told(c, project, "correction request saved.", out)
            }))
        }
        "answer_review" => free(Box::new(move |c| {
            // `action` is the name of the tool's own field.
            let v = json!({ "id": a["id"], "rev": a["rev"], "ours": a["ours"], "action": a["answer"], "todos": a["todos"] });
            let out = settled(review::answer(c, &v, "ai")?)?;
            let project = review::get(c, id)?.map(|r| expense::project_of(c, r.expense_id)).transpose()?.flatten().unwrap_or(0);
            told(c, project, "answer saved.", out)
        })),
        "note_finding" => {
            let book = Book::load(c, budget::load(c, args)?)?;
            free(Box::new(move |c| {
                checks::act(c, &book, &json!({ "key": a["key"], "note": a["note"], "confirm": false }), Say { texts: &texts, lang: &spoken })?;
                told(c, book.budget.project.id, "note saved. The finding stays open.", json!({}))
            }))
        }
        "set_rule" => {
            let project = project_of_args()?.id;
            if args["value"].is_null() && args["basis"].is_null() {
                return Err(tell("`set_rule` needs `value` or `basis`. Nothing was saved."));
            }
            free(Box::new(move |c| {
                settled(checks::save_rule(c, project, &json!({ "rule": a["rule"], "value": a["value"], "basis": a["basis"] }))?)?;
                let waits = checks::chosen_rules(c, project, &json!("all"))?.iter().any(|r| a["rule"] == *r);
                told(c, project, if waits { "check saved. The user has to confirm it before it gives results." } else { "check saved." }, json!({ "waits_for_user": waits }))
            }))
        }
        "attach_label" => {
            let (_, project) = args["file_id"].as_i64().map(|id| files::get(c, id)).transpose()?.flatten().ok_or_else(|| tell("No such file. Nothing was saved."))?;
            free(Box::new(move |c| {
                files::edit(c, &json!({ "id": a["file_id"], "label": a["label"], "shared": a["shared"], "link": a["link"], "unlink": a["unlink"] }), "ai")?;
                told(c, project, "file saved.", json!({}))
            }))
        }
        "load_sample" => free(Box::new(move |c| {
            let out = sample::load(c, &data, &util::today(), Say { texts: &texts, lang: &spoken })?;
            told(c, out["id"].as_i64().unwrap_or(0), if out["added"] == true { "added. Everything in it is made up." } else { "opened. It was there already." }, out.clone())
        })),

        "mark_submitted" => {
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
        "reopen_submitted" => {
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
        "confirm_rule" => {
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
        "confirm_finding" => {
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
        "save_checklist" => {
            let book = Book::load(c, budget::load(c, args)?)?;
            let month = s(args, "month");
            let now = checks::checklist(c, &book, &month, say)?;
            let results = args["results"].as_array().cloned().unwrap_or_default();
            let mut rows = vec![label("project", book.budget.project.name.clone()), (say.t("checklist.month"), month.clone())];
            for r in &results {
                let item = r["item"].as_str().unwrap_or_default();
                let old = now["rows"].as_array().into_iter().flatten().find(|x| x["item"] == item).ok_or_else(|| tell(format!("No checklist item `{item}`. Nothing was saved.")))?;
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
        "delete_expenses" => {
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
        "delete_refund" => {
            let e = expense::refund_owner(c, id)?;
            let b = budget::load(c, &expense::owner(c, e.id)?)?;
            let r = e.refunds.iter().find(|r| r.id == id).cloned().unwrap_or_default();
            let rows = vec![label("project", b.project.name.clone()), label("which", named(&e)), label("value", comma(r.supply + r.vat)), label("date", r.date.clone()), label("reason", r.reason.clone()), forever()];
            let stamp = stamp(json!([e.id, e.rev, r.id, r.supply, r.vat, r.reason, r.date, sum(&r.funds)]));
            let work: Work = Box::new(move |c| {
                expense::delete_refund(c, &b, id, "ai")?;
                told(c, b.project.id, "refund deleted.", json!({}))
            });
            Plan { title: t("delete_refund"), rows, stamp, work: Some(work) }
        }
        "delete_file" => {
            let (f, project) = args["file_id"].as_i64().map(|id| files::get(c, id)).transpose()?.flatten().ok_or_else(|| tell("No such file. Nothing was deleted."))?;
            if f.links > 0 {
                return Err(tell(format!("The file is on {} expenses; take it off them first with `attach_label`. Nothing was deleted.", f.links)));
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
        "delete_budget_line" => {
            let line = args["line_id"].as_i64().unwrap_or(0);
            let b = budget::load(c, &budget::owner(c, "budget_lines", line)?)?;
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
        "delete_change" => {
            let b: Budget = budget::load(c, &budget::owner(c, "changes", id)?)?;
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
            let p = if act.name == "clear_sample" {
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
            Plan { title: t(act.name), rows, stamp, work: Some(work) }
        }
    };
    Ok((act, plan))
}

fn edit(app: &App, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let e = app.env();
    app.write(true, |c| {
        let name = args["action"].as_str().unwrap_or_default();
        if outside && ACTS.iter().any(|a| a.asks && a.name == name) {
            return Err(tell(format!("`{name}` works only in a conversation inside the app, where the user can approve it")));
        }
        let (act, plan) = plan(c, e.data.clone(), e.texts.clone(), e.lang.clone(), args)?;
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

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    let e = app.env();
    let out = match name {
        OVERVIEW => app.read(|c| overview(c, args, e.say())),
        EXPENSES => app.read(|c| find(c, &e.data, args, e.say())),
        CHECK => app.read(|c| check(c, args, e.say())),
        REPORT => app.read(|c| table(c, &e, args, outside)),
        ADD => app.write(true, |c| add(c, args, e.say())),
        EDIT => edit(app, args, stamp, outside),
        _ => Err(tell(format!("unknown tool: {name}"))),
    };
    out.map_err(|f| english(&e.texts, f))
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    if name != EDIT {
        return Err(tell(format!("unknown tool: {name}")));
    }
    let e = app.env();
    let made = app.read(|c| plan(c, e.data.clone(), e.texts.clone(), lang.to_string(), args));
    let (_, plan) = made.map_err(|f| english(&e.texts, f))?;
    let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
    Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
}
