//! What an assistant can do here: the same data and actions as the screen, one tool to read and one to change for each kind of thing.
//! `looks` reads, `acts` changes. What cannot be taken back, decides about a report or changes the rules shows a card first.
use crate::acts;
use crate::app::App;
use crate::fits::wrong;
use crate::looks;
use crate::model::{METHODS, POLICIES};
use crate::rpc::{Fault, Out, Rpc, USER_ERROR};
use crate::setup::{EXPENSE_COLUMNS, REPORT_COLUMNS};
use crate::{export, review};
use serde_json::{Map, Value, json};

/// Things in one call or one answer.
pub const MOST: usize = 100;

pub const STATUS: &str = "expense_report_status";
pub const EXPENSES: &str = "expense_report_expenses";
pub const LINES: &str = "expense_report_card_lines";
pub const RECEIPTS: &str = "expense_report_receipts";
pub const REPORTS: &str = "expense_report_reports";
pub const JOURNAL: &str = "expense_report_journal";
pub const CATEGORIES: &str = "expense_report_categories";
pub const SHOP_RULES: &str = "expense_report_shop_rules";
pub const PEOPLE: &str = "expense_report_people";
pub const CARDS: &str = "expense_report_cards";
pub const FIELDS: &str = "expense_report_report_fields";
pub const FORMS: &str = "expense_report_export_forms";
pub const EDIT_EXPENSE: &str = "expense_report_edit_expense";
pub const EDIT_LINE: &str = "expense_report_edit_card_line";
pub const EDIT_RECEIPT: &str = "expense_report_edit_receipt";
pub const EDIT_REPORT: &str = "expense_report_edit_report";
pub const EDIT_CATEGORY: &str = "expense_report_edit_category";
pub const EDIT_SHOP_RULE: &str = "expense_report_edit_shop_rule";
pub const EDIT_PERSON: &str = "expense_report_edit_person";
pub const EDIT_CARD: &str = "expense_report_edit_card";
pub const EDIT_FIELD: &str = "expense_report_edit_report_field";
pub const EDIT_FORM: &str = "expense_report_edit_export_form";
pub const SETTINGS: &str = "expense_report_settings";
pub const SAMPLE: &str = "expense_report_sample";
const REVIEW: &str = "expense_report_review";
pub const EXPORT_TOOL: &str = "expense_report_export";

pub struct Action {
    pub name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    /// A person approves it on a card.
    pub asks: bool,
    /// The methods of the screen it does the work of.
    covers: &'static [&'static str],
}

const fn act(name: &'static str, does: &'static str, needs: &'static [&'static str], may: &'static [&'static str], covers: &'static [&'static str]) -> Action {
    Action { name, does, needs, may, asks: false, covers }
}

const fn asking(name: &'static str, does: &'static str, needs: &'static [&'static str], may: &'static [&'static str], covers: &'static [&'static str]) -> Action {
    Action { name, does, needs, may, asks: true, covers }
}

/// A tool that changes one kind of thing.
pub struct Edit {
    pub name: &'static str,
    does: &'static str,
    actions: &'static [Action],
}

static EDITS: [Edit; 12] = [
    Edit { name: EDIT_EXPENSE, does: "Changes expenses. Approved ones cannot be changed.", actions: &[
        act("add", "Adds 1 to 100 expenses, all or none. Use it for receipts you have seen too: give their values. Pictures can only be attached on the screen; tell the user.", &["rows"], &[], &["expense.save", "table.check", "table.save", "rate.get"]),
        act("update", "Changes the given fields of one expense. `rev` is the one you read; when it is old, nothing changes and the values of now come back.", &["id", "rev", "fields"], &[], &["expense.save", "rate.get"]),
        act("update_many", "Sets category, memo, method, attendees or refund on many expenses.", &["ids", "fields"], &[], &["expense.bulk"]),
        asking("split", "Splits one expense. `rows` are the parts from the second on; the first keeps the rest, and gets the category in `first` when there is one.", &["id", "rev", "rows"], &["first"], &["expense.split"]),
        asking("merge", "Merges `b` into `a`; the other goes to the trash. `take` names the fields to take from `a` or `b`. A card expense keeps its amount, shop and date.", &["a", "b"], &["take"], &["expense.pair"]),
        act("not_same", "Marks two expenses as not the same one.", &["a", "b"], &[], &["expense.pair"]),
        act("trash", "Moves expenses that are not handed in to the trash.", &["ids"], &[], &["expense.trash"]),
        act("restore", "Takes expenses out of the trash.", &["ids"], &[], &["expense.restore"]),
        asking("delete", "Deletes expenses that are in the trash for good.", &["ids"], &[], &["expense.purge"]),
    ] },
    Edit { name: EDIT_LINE, does: "Changes the lines of card statements, which wait to become expenses.", actions: &[
        act("add", "Adds 1 to 100 lines, all or none. Lines that are there already are left out.", &["rows"], &[], &["table.check", "table.save"]),
        act("convert", "Turns lines into expenses.", &["ids"], &["category", "person"], &["line.convert"]),
        asking("delete", "Deletes lines that are no expense yet.", &["ids"], &[], &["line.delete"]),
    ] },
    Edit { name: EDIT_RECEIPT, does: "Decides about receipts whose picture was given on the screen: where they belong, and whether they stay.", actions: &[
        act("attach", "Puts a receipt that waits for an answer with the card line or the expense it belongs to. Give one of the two.", &["receipt"], &["line", "expense"], &["receipt.answer"]),
        act("make_expense", "Makes a new expense from what was read on a receipt that waits for an answer or could not be placed.", &["receipt"], &[], &["receipt.answer"]),
        act("read_again", "Has the model read a receipt once more that failed or waits for an answer.", &["receipt"], &[], &["receipt.again"]),
        asking("drop", "Takes a receipt off the list of read ones. Its picture is deleted unless an expense has it.", &["receipt"], &[], &["receipt.drop"]),
        asking("detach", "Takes a picture off an expense and deletes it.", &["expense", "file"], &[], &["receipt.detach"]),
    ] },
    Edit { name: EDIT_REPORT, does: "Makes, fills and decides about expense reports. Only drafts can be filled.", actions: &[
        act("create", "Makes a draft with the given expenses.", &[], &["expenses", "title", "submitter", "approver"], &["report.create"]),
        act("update", "Changes title, submitter, approver or the extra fields (`extra`: field id to text).", &["id", "rev"], &["title", "submitter", "approver", "extra"], &["report.save"]),
        act("put", "Puts expenses that are in no report into a draft.", &["id", "ids"], &[], &["report.put"]),
        act("take", "Takes expenses out of a draft.", &["id", "ids"], &[], &["report.take"]),
        act("comment", "Adds a comment.", &["id", "text"], &[], &["report.comment"]),
        act("mark_fine", "Marks what the review found in one expense as fine, or takes that mark back with `fine`: false.", &["expense", "fine"], &[], &["review.fine"]),
        asking("detach_file", "Takes an attached file off a report and deletes it.", &["id", "file"], &[], &["report.detach"]),
        asking("submit", "Hands in a draft.", &["id"], &[], &["report.submit"]),
        asking("recall", "Takes a report in review back to draft.", &["id"], &[], &["report.recall"]),
        asking("approve", "Approves reports in review.", &["ids"], &[], &["report.approve"]),
        asking("return", "Gives a whole report in review back with a reason.", &["id", "reason"], &[], &["report.return"]),
        asking("return_part", "Gives some expenses (`ids`) of a report in review back; they move to a new draft.", &["id", "ids", "reason"], &[], &["report.return"]),
        asking("reopen", "Undoes an approval.", &["id"], &[], &["report.reopen"]),
        asking("delete", "Deletes drafts. Their expenses stay.", &["ids"], &[], &["report.delete"]),
    ] },
    Edit { name: EDIT_CATEGORY, does: "Changes the categories of spending and the rules of each: limit, hours, receipt, memo.", actions: &[
        asking("add", "Adds a category, or one below another with `parent`, which starts with the rules of its parent.", &["fields"], &[], &["category.save", "category.csv_save"]),
        asking("update", "Changes the given fields of a category. `children`: true copies its rules to those below it.", &["id", "rev", "fields"], &["children"], &["category.save", "category.csv_save", "policy.apply"]),
        act("order", "Puts categories of one level in this order. `parent` is the category they are below, left out for the first level.", &["ids"], &["parent"], &["category.order"]),
        asking("delete", "Deletes a category and those below it. Expenses stay, without a category.", &["id"], &[], &["category.delete"]),
    ] },
    Edit { name: EDIT_SHOP_RULE, does: "Changes the rules that fill in category and memo for a shop.", actions: &[
        act("save", "Fills category and memo for new expenses of a shop. A shop has one rule: saving it again replaces it, and `id` renames the shop of a rule. `existing` also fills empty fields of expenses not handed in yet.", &["shop"], &["id", "category", "memo", "existing"], &["rule.save"]),
        asking("delete", "Deletes a rule.", &["id"], &[], &["rule.delete"]),
    ] },
    Edit { name: EDIT_PERSON, does: "Changes the people who pay or take part.", actions: &[
        asking("add", "Adds a person.", &["fields"], &[], &["person.save"]),
        asking("update", "Changes the given fields of a person.", &["id", "fields"], &[], &["person.save"]),
        asking("delete", "Deletes a person. One that expenses name is only taken off the list.", &["id"], &[], &["person.delete"]),
    ] },
    Edit { name: EDIT_CARD, does: "Changes what is known of a card. A card is known by its last four digits.", actions: &[
        asking("save", "Names a card and says whose it is, whether it is there already or not.", &["last4", "fields"], &[], &["wallet.save"]),
        asking("delete", "Takes a card off the list.", &["last4"], &[], &["wallet.delete"]),
    ] },
    Edit { name: EDIT_FIELD, does: "Changes the extra fields every expense report has.", actions: &[
        asking("add", "Adds a field.", &["fields"], &[], &["field.save"]),
        asking("update", "Changes the given parts of a field.", &["id", "fields"], &[], &["field.save"]),
        act("order", "Puts the fields in this order.", &["ids"], &[], &["field.order"]),
        asking("delete", "Deletes a field.", &["id"], &[], &["field.delete"]),
    ] },
    Edit { name: EDIT_FORM, does: "Changes the forms lists of expenses or reports are exported in.", actions: &[
        asking("add", "Adds a form.", &["fields"], &[], &["form.save"]),
        asking("update", "Changes the name or the columns of a form.", &["id", "fields"], &[], &["form.save"]),
        asking("delete", "Deletes a form. Those that were there from the start stay.", &["id"], &[], &["form.delete"]),
    ] },
    Edit { name: SETTINGS, does: "Changes what holds for every expense. expense_report_status tells how it is set now.", actions: &[
        asking("set_rules", "Changes the common rules and what stops a report. `rev` is that of `rules`.", &["rev", "rules"], &[], &["policy.save", "policy.apply"]),
        asking("set_books", "Changes the currency of the books, the tax rate in percent or how titles of reports are made, with {submitter}, {from}, {to} and {month} in it. The currency can only change while there are no expenses.", &[], &["base_currency", "vat_rate", "title_form"], &["settings.save"]),
        asking("set_accounts", "Changes the code or name of the accounts each way of paying and the tax are booked on.", &["accounts"], &[], &["settings.save"]),
    ] },
    Edit { name: SAMPLE, does: "Made-up expenses, card lines and reports to look around with.", actions: &[
        act("load", "Adds the sample.", &[], &[], &["sample.load"]),
        act("read_receipt", "Reads a made-up receipt of the sample, to see how receipts find their payment. The result is in expense_report_receipts.", &[], &[], &["receipt.sample"]),
        asking("clear", "Removes the sample. What the user added stays.", &[], &[], &["sample.clear"]),
    ] },
];

/// Methods of the screen no tool does the work of.
const LEFT_OUT: [(&str, &str); 14] = [
    ("rev", "The screen and the widgets ask it every few seconds to see whether something changed."),
    ("ai_notice.seen", "The user's own agreement that pictures of receipts go to the AI model. Only the user can give it."),
    ("expense.preview", "Counts limit, tax and refund while a person is still typing. The tools answer with the same numbers once the expense is saved."),
    ("expense.suggest", "Has a model choose categories. The assistant chooses them itself, from expense_report_categories and expense_report_shop_rules."),
    ("receipt.add", "Takes the bytes of a picture. A tool takes text only; the assistant reads a receipt it is shown itself and calls expense_report_edit_expense."),
    ("receipt.attach", "Takes the bytes of a picture, and a tool takes text only."),
    ("report.attach", "Takes the bytes of a file, and a tool takes text only."),
    ("file.put", "Takes the bytes of a picture, and a tool takes text only."),
    ("file.get", "Gives the bytes of a picture for the screen to draw. A tool answers with text; expense_report_export saves the file."),
    ("file.thumb", "Keeps a small picture the screen has drawn, so that lists open fast."),
    ("table.read", "Takes the bytes of a spreadsheet. The assistant reads the table itself and gives its rows to expense_report_edit_card_line or expense_report_edit_expense."),
    ("table.columns", "Has a model say what the columns of a spreadsheet hold. The assistant sees that itself and names each value."),
    ("category.csv_read", "Takes the bytes of a CSV file. The assistant reads the list itself and calls expense_report_edit_category."),
    ("policy.read", "Has a model find limits in the text of a policy. The assistant reads the text itself and calls expense_report_edit_category and expense_report_settings."),
];
/// The pages come from a canvas in the screen.
const PDF_LEFT_OUT: (&str, &str) = ("pdf.make", "The screen draws the pages of the PDF, with the pictures of the receipts. A tool has nothing to draw on.");

/// Every table: the tools that read it, the ones that change it, and what no tool shows.
const DATA: [(&str, &[&str], &[&str], &str); 21] = [
    ("settings", &[STATUS], &[SETTINGS], "It also holds what is the plugin's own: the language and settings of the app, a counter of changes, which fields changed when, and exports that are not finished."),
    ("people", &[PEOPLE], &[EDIT_PERSON, SAMPLE], ""),
    ("wallet", &[CARDS], &[EDIT_CARD, EDIT_LINE, SAMPLE], ""),
    ("categories", &[CATEGORIES], &[EDIT_CATEGORY, SAMPLE], ""),
    ("auto_rules", &[SHOP_RULES], &[EDIT_SHOP_RULE, EDIT_EXPENSE], ""),
    ("reports", &[REPORTS], &[EDIT_REPORT, EXPORT_TOOL, SAMPLE], ""),
    ("card_lines", &[LINES], &[EDIT_LINE, SAMPLE], ""),
    ("expenses", &[EXPENSES, REPORTS, JOURNAL], &[EDIT_EXPENSE, EDIT_LINE, EDIT_RECEIPT, EDIT_REPORT, SAMPLE], ""),
    ("attendees", &[EXPENSES], &[EDIT_EXPENSE, EDIT_LINE, SAMPLE], ""),
    ("files", &[EXPENSES, REPORTS, RECEIPTS], &[EDIT_RECEIPT, EDIT_REPORT], "The tools tell name, type and size, and expense_report_export saves the file itself. The small picture in it is only a copy for lists."),
    ("receipts", &[EXPENSES], &[EDIT_RECEIPT, EDIT_EXPENSE], ""),
    ("report_files", &[REPORTS], &[EDIT_REPORT], ""),
    ("receipt_jobs", &[RECEIPTS], &[EDIT_RECEIPT, SAMPLE], ""),
    ("history", &[EXPENSES, REPORTS], &[], "The plugin writes it itself with every change, those of the tools too. Nobody can change it."),
    ("comments", &[REPORTS], &[EDIT_REPORT], ""),
    ("not_same", &[EXPENSES], &[EDIT_EXPENSE], ""),
    ("report_fields", &[FIELDS], &[EDIT_FIELD], ""),
    ("forms", &[FORMS], &[EDIT_FORM], ""),
    ("reviews", &[REPORTS], &[REVIEW, EDIT_REPORT], ""),
    ("rates", &[], &[], "Answers of the public service for exchange rates, kept so that a day is asked for once. The rate of an expense is in the expense."),
    ("holidays", &[], &[], "Public holidays of a country as the public service gave them. They only decide what looks odd."),
];

/// An error for the assistant, in plain English.
pub fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

pub fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

/// Keys of the screen's messages as English.
fn in_english(app: &App, e: Fault) -> Fault {
    if e.1.starts_with("error.") { tell(format!("{} ({})", app.env().texts.t("en", &e.1, &[]), e.1)) } else { e }
}

// ---------- what they take ----------

const MONEY: &str = "Integer of the smallest unit of the currency: 12000 for 12,000 won, 1250 for 12.50 dollars.";

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn flag(about: &str) -> Value {
    json!({ "type": "boolean", "description": about })
}

fn integer(about: &str) -> Value {
    json!({ "type": "integer", "description": about })
}

fn or_null(about: &str) -> Value {
    json!({ "type": ["integer", "null"], "description": about })
}

fn choice(of: &[&str], about: &str) -> Value {
    json!({ "type": "string", "enum": of, "description": about })
}

fn ids(about: &str) -> Value {
    json!({ "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": MOST, "description": about })
}

fn expense_props() -> Value {
    json!({
        "amount": { "type": "integer", "minimum": 1, "description": MONEY }, "currency": text("Three letters. The currency of the books when left out."),
        "rate": text("Decimal text. Looked up by date for another currency when left out."), "vat": integer("Tax inside the amount. Worked out when left out."),
        "shop": text("Name of the shop."), "biz_no": text("Business number."), "kind": text("Trade of the shop."), "address": text("Address."), "date": text("YYYY-MM-DD"), "time": text("HH:MM or empty."),
        "method": choice(&METHODS, "How it was paid."), "last4": text("Last four digits of the card."), "person": integer("Who paid. The user when left out."),
        "category": or_null("Id from expense_report_categories."), "memo": text("Up to 200 letters."),
        "attendees": { "type": "array", "items": { "type": "integer" }, "maxItems": MOST, "description": "Ids of people. Who paid is always one of them." },
        "share_mode": choice(&["equal", "manual"], "How it is shared among the attendees."), "shares": { "type": "array", "items": { "type": "integer" }, "description": "With manual: one amount for each attendee, in the same order." },
        "refund": flag("Whether it is paid back to the person."), "refund_manual": or_null("Less than what the limits allow; null to work it out."),
        "report": or_null("Draft to put it in; null takes it out."), "remember": flag("Fill the same category and memo for this shop from now on.")
    })
}

fn line_props() -> Value {
    let minor = |about: &str| integer(&format!("{about} In the same unit as `amount`."));
    json!({
        "amount": integer(&format!("{MONEY} Below zero for a cancellation, which finds its payment by itself.")), "currency": text("Three letters. The currency of the books when left out."),
        "shop": text("Name of the shop."), "date": text("YYYY-MM-DD"), "time": text("HH:MM or empty."), "last4": text("Last four digits of the card."), "issuer": text("Card company."),
        "approval_no": text("Approval number."), "biz_no": text("Business number."), "kind": text("Trade of the shop."), "address": text("Address."), "supply": minor("Amount without the tax."),
        "vat": minor("Tax."), "service": minor("Service charge."), "deductible": flag("Whether the statement says the tax can be taken back."), "remark": text("What the card company wrote.")
    })
}

fn category_props(new: bool) -> Value {
    let mut all = json!({
        "name": text("Up to 40 letters."), "code": text("Code of its account."), "on": flag("Whether it can be chosen."), "limit_kind": choice(&["none", "each", "day", "month"], "What the limit is for, always for one person."),
        "limit": or_null(MONEY), "from": text("HH:MM. Spending is only allowed from this hour; both `from` and `to`, or both empty."), "to": text("HH:MM."), "no_deduct": flag("Its tax is not taken back."),
        "need_others": flag("Someone else has to take part."), "need_memo": flag("A memo is required."), "memo_hint": text("Shown where the memo is written."), "receipt": choice(&["common", "need", "none"], "common follows the common rule.")
    });
    if new {
        all["parent"] = integer("The category it is below.");
    }
    all
}

fn rule_props() -> Value {
    let props = |key: &str| match key {
        "max" | "receipt_min" | "guest_year" => json!({ "on": { "type": "boolean" }, "amount": or_null(MONEY) }),
        "expiry" | "expiry_returned" => json!({ "on": { "type": "boolean" }, "days": or_null("1 to 365."), "weekdays": flag("Count without Saturdays and Sundays.") }),
        _ => json!({ "on": { "type": "boolean" } }),
    };
    Value::Object(POLICIES.iter().map(|k| (k.to_string(), schema(props(k), &[]))).collect())
}

/// What an argument is, in one action of one tool.
fn property(tool: &str, action: &str, key: &str) -> Value {
    match (tool, action, key) {
        (EDIT_EXPENSE, "add", "rows") => json!({ "type": "array", "minItems": 1, "maxItems": MOST, "items": schema(expense_props(), &["amount", "shop", "date", "method"]) }),
        (EDIT_EXPENSE, "split", "rows") => json!({ "type": "array", "minItems": 1, "maxItems": 19, "items": schema(json!({ "category": { "type": ["integer", "null"] }, "amount": { "type": "integer", "minimum": 1, "description": MONEY } }), &["amount"]) }),
        (_, _, "rows") => json!({ "type": "array", "minItems": 1, "maxItems": MOST, "items": schema(line_props(), &["amount", "shop", "date"]) }),
        (EDIT_EXPENSE, "update", "fields") => schema(expense_props(), &[]),
        (EDIT_EXPENSE, _, "fields") => {
            let mut all = expense_props();
            if let Some(o) = all.as_object_mut() {
                o.retain(|k, _| ["category", "memo", "method", "attendees", "refund"].contains(&k.as_str()));
            }
            schema(all, &[])
        }
        (EDIT_CATEGORY, _, "fields") => schema(category_props(action == "add"), if action == "add" { &["name"] } else { &[] }),
        (EDIT_PERSON, _, "fields") => schema(json!({ "name": text("Up to 40 letters."), "team": text("Team or company."), "inside": flag("Whether they belong to the company. The user always does.") }), if action == "add" { &["name"] } else { &[] }),
        (EDIT_CARD, _, "fields") => schema(json!({ "name": text("What the card is called."), "kind": choice(&METHODS[..4], "Kind of card."), "person": or_null("Whose it is.") }), &[]),
        (EDIT_FIELD, _, "fields") => schema(
            json!({ "label": text("Up to 40 letters."), "kind": choice(&["text", "choice", "date", "long"], "There is one `long` field at most."), "required": flag("A report cannot be handed in without it."), "hint": text("Shown while it is empty."),
                "options": { "type": "array", "items": { "type": "string" }, "maxItems": 100, "description": "For `choice`." }, "initial": text("What it starts with. Not together with `required`.") }),
            if action == "add" { &["label", "kind"] } else { &[] },
        ),
        (EDIT_FORM, _, "fields") => {
            let mut columns: Vec<&str> = EXPENSE_COLUMNS.to_vec();
            columns.extend(REPORT_COLUMNS.iter().filter(|c| !EXPENSE_COLUMNS.contains(c)));
            let about = format!("In this order. For a list of expenses: {}. For a list of reports: {}.", EXPENSE_COLUMNS.join(", "), REPORT_COLUMNS.join(", "));
            let mut all = json!({ "name": text("Up to 30 letters."), "columns": { "type": "array", "minItems": 1, "items": { "type": "string", "enum": columns }, "description": about } });
            if action == "add" {
                all["unit"] = choice(&["expense", "report"], "What each line is.");
            }
            schema(all, if action == "add" { &["unit", "name", "columns"] } else { &[] })
        }
        (_, _, "rules") => schema(rule_props(), &[]),
        (_, _, "accounts") => {
            let one = || schema(json!({ "code": { "type": "string" }, "name": { "type": "string" } }), &[]);
            schema(Value::Object(METHODS.iter().chain(&["vat"]).map(|k| (k.to_string(), one())).collect()), &[])
        }
        (_, _, "id") => integer("Id of the one to change."),
        (_, _, "ids") => ids("Ids."),
        (_, _, "expenses") => ids("Ids of expenses."),
        (_, _, "rev") => integer("The rev you read."),
        (EDIT_EXPENSE, _, "a" | "b") => integer("Id of an expense."),
        (_, _, "take") => json!({ "type": "object", "additionalProperties": { "type": "string", "enum": ["a", "b"] }, "properties": Map::from_iter(TAKEN.iter().map(|k| (k.to_string(), json!({ "type": "string", "enum": ["a", "b"] })))) }),
        (_, _, "first") => json!({ "type": "object", "additionalProperties": false, "required": [], "properties": { "category": { "type": ["integer", "null"] } }, "description": "The first part of a split." }),
        (_, _, "extra") => json!({ "type": "object", "additionalProperties": { "type": "string" }, "description": "Field id to text. An empty text clears it." }),
        (_, _, "receipt") => integer("Id from expense_report_receipts."),
        (_, _, "line") => integer("Id of a card line."),
        (_, _, "expense") => integer("Id of an expense."),
        (_, _, "category") => integer("Id from expense_report_categories."),
        (_, _, "parent") => integer("Id of a category."),
        (_, _, "person") => integer("Who paid. Id from expense_report_people."),
        (_, _, "file") => text("Id of the file."),
        (_, _, "last4") => text("The last four digits."),
        (_, _, "vat_rate") => json!({ "type": "integer", "minimum": 0, "maximum": 50 }),
        (_, _, "existing" | "children" | "fine") => json!({ "type": "boolean" }),
        _ => json!({ "type": "string" }),
    }
}

/// What a merged expense can take from either of the two.
const TAKEN: [&str; 12] = ["amount", "vat", "shop", "date", "time", "method", "refund", "category", "person", "memo", "attendees", "report"];

impl Edit {
    fn schema_of(&self, a: &Action) -> Value {
        let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string" }))]);
        props.extend(a.needs.iter().chain(a.may).map(|k| (k.to_string(), property(self.name, a.name, k))));
        schema(Value::Object(props), a.needs)
    }

    /// `None` when nothing is left that needs no card.
    fn json(&self, outside: bool) -> Option<Value> {
        let actions: Vec<&Action> = self.actions.iter().filter(|a| !outside || !a.asks).collect();
        if actions.is_empty() {
            return None;
        }
        let line = |a: &&Action| {
            let named = |label: &str, all: &[&str]| if all.is_empty() { String::new() } else { format!(" {label} `{}`.", all.join("`, `")) };
            format!("- `{}`: {}{}{}{}", a.name, a.does, named("Needs", a.needs), named("May have", a.may), if a.asks { " The user approves it on a card." } else { "" })
        };
        let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": actions.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
        for a in &actions {
            for k in a.needs.iter().chain(a.may) {
                let one = property(self.name, a.name, k);
                match props.get_mut(*k) {
                    None => drop(props.insert(k.to_string(), one)),
                    Some(there) if *there != one => *there = either(there, one),
                    _ => {}
                }
            }
        }
        let asking: Vec<&str> = actions.iter().filter(|a| a.asks).map(|a| a.name).collect();
        let mut tool = json!({ "name": self.name, "description": format!("{}\n{}", self.does, actions.iter().map(line).collect::<Vec<_>>().join("\n")),
            "inputSchema": schema(Value::Object(props), &["action"]), "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() } });
        if !outside {
            tool["covers"] = json!(actions.iter().flat_map(|a| a.covers).collect::<Vec<_>>());
        }
        if !asking.is_empty() {
            tool["ask"] = json!(asking);
        }
        Some(tool)
    }

    /// The action a call names, once its arguments fit it.
    fn action_of(&self, args: &Value) -> Out<&'static Action> {
        let refuse = |why: String| tell(format!("{why}. Nothing was changed."));
        let name = args["action"].as_str().unwrap_or_default();
        let action = self.actions.iter().find(|a| a.name == name).ok_or_else(|| refuse(format!("`action` must be one of: {}", self.actions.iter().map(|a| a.name).collect::<Vec<_>>().join(", "))))?;
        match wrong(args, &self.schema_of(action), "") {
            Some(why) => Err(refuse(format!("`{name}`: {why}"))),
            None => Ok(action),
        }
    }
}

/// One argument that is not the same in every action: what any of them takes. Each call is held against its own.
fn either(a: &Value, b: Value) -> Value {
    let inner = |v: &Value| if v["type"] == "array" { v["items"].clone() } else { v.clone() };
    let (mut one, two) = (inner(a), inner(&b));
    for (k, v) in two["properties"].as_object().into_iter().flatten() {
        if one["properties"].get(k).is_none() {
            one["properties"][k] = v.clone();
        }
    }
    let both: Vec<Value> = one["required"].as_array().into_iter().flatten().filter(|k| two["required"].as_array().is_some_and(|r| r.contains(k))).cloned().collect();
    one["required"] = json!(both);
    if a["type"] == "array" { json!({ "type": "array", "minItems": 1, "maxItems": MOST, "items": one }) } else { one }
}

fn edit_of(name: &str) -> Out<&'static Edit> {
    EDITS.iter().find(|e| e.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))
}

/// What the app is told about the tools besides the list of them.
pub fn contract() -> Value {
    let mut asks: Vec<&str> = vec![];
    for m in EDITS.iter().flat_map(|e| e.actions).filter(|a| a.asks).flat_map(|a| a.covers) {
        if !asks.contains(m) {
            asks.push(m);
        }
    }
    let data: Map<String, Value> = DATA.iter().map(|(table, reads, changes, why)| (table.to_string(), json!({ "reads": reads, "changes": changes, "why": why }))).collect();
    json!({ "asks": asks, "left_out": Map::from_iter(LEFT_OUT.into_iter().chain([PDF_LEFT_OUT]).map(|(m, why)| (m.to_string(), json!(why)))), "data": data })
}

// ---------- the ones without actions ----------

struct Look {
    name: &'static str,
    covers: &'static [&'static str],
    does: &'static str,
    takes: Value,
    only_reads: bool,
}

fn looks() -> Vec<Look> {
    let look = |name, covers, does, takes| Look { name, covers, does, takes, only_reads: true };
    let day = || text("YYYY-MM-DD");
    let skip = || json!({ "type": "integer", "minimum": 0, "description": "How many to leave out from the start." });
    let id = |what: &str| integer(&format!("Everything about this one: {what}. Goes alone."));
    vec![
        look(
            STATUS,
            &["state", "overview"],
            "Look here first. What is waiting: expenses in no report or in drafts, card lines that are no expense yet, receipts that need an answer, reports in review, reports given back, and how much of each limit of a day or month the user has left. Also today's date, whether made-up sample data is in, the common rules, the currency of the books, the tax rate, how titles are made and the accounts.",
            json!({}),
        ),
        look(
            EXPENSES,
            &["state"],
            "Finds expenses, the newest first, at most 100, with the rules they break and what looks odd. Amounts are integers of the smallest unit of their currency.",
            json!({ "id": id("all values, files, history and its entry for the books"), "text": text("In the shop or memo."), "from": day(), "to": day(),
                "state": choice(&["loose", "draft", "review", "approved", "trash"], "loose: in no report. The trash is only searched with `trash`."), "category": integer("Id. Those below it count too."), "method": choice(&METHODS, "How it was paid."),
                "person": integer("Who paid."), "report": integer("Id of a report."), "refund": flag("Whether it is paid back."), "broken": flag("true: only those that break a rule. false: only those that do not."), "skip": skip() }),
        ),
        look(
            LINES,
            &["state"],
            "Finds lines of card statements, the newest first, at most 100, with their cancellations and what is left of them.",
            json!({ "text": text("In the shop."), "from": day(), "to": day(), "state": choice(&["open", "converted", "canceled", "orphan"], "open: no expense yet. orphan: a cancellation without its payment."), "person": integer("Whose card."), "last4": text("Last four digits of the card."), "skip": skip() }),
        ),
        look(RECEIPTS, &["state"], "Receipts whose picture was given on the screen: being read, waiting for an answer with what they may belong to (`candidates`), failed, or done. Also whether the user has agreed that pictures go to the AI model.", json!({})),
        look(
            REPORTS,
            &["state", "report.get", "report.check"],
            "Finds expense reports, the newest first, at most 100.",
            json!({ "id": id("its expenses, extra fields, files, comments, history, what the last review said, what would stop it from being handed in (`blocks`) and its entries for the books"), "text": text("In the title or the submitter."), "from": day(), "to": day(),
                "state": choice(&["draft", "review", "approved"], "review: handed in and waiting."), "broken": flag("true: only those with an expense that breaks a rule."), "skip": skip() }),
        ),
        look(
            JOURNAL,
            &["journal"],
            "The entries for the books, one for each approved expense, at most 100: debit, credit and what is missing (`missing`: category or code).",
            json!({ "from": text("YYYY-MM-DD. Approved from this day on."), "to": text("YYYY-MM-DD. Approved up to this day."), "report": integer("Id of a report."), "exported": choice(&["no", "yes", "all"], "Whether they went out in a file. All when left out."), "skip": skip() }),
        ),
        look(
            CATEGORIES,
            &["state", "usage"],
            "The categories with their rules and how many expenses they have. With `usage`, how much of the limit of one category a person has used on the day or in the month of `on`, and with what.",
            json!({ "usage": integer("Id of a category with a limit."), "person": integer("With `usage`. The user when left out."), "on": text("With `usage`. YYYY-MM-DD, today when left out.") }),
        ),
        look(SHOP_RULES, &["state"], "The rules that fill in category and memo for a shop.", json!({})),
        look(PEOPLE, &["state"], "The people who pay or take part. `me` is the user. `hidden` are those taken off the list whom old expenses still name.", json!({})),
        look(CARDS, &["state"], "The cards by their last four digits, with kind and owner.", json!({})),
        look(FIELDS, &["state"], "The extra fields every expense report has, in their order.", json!({})),
        look(FORMS, &["state"], "The forms lists of expenses or reports are exported in, with their columns.", json!({})),
        Look {
            name: REVIEW,
            covers: &["review.rules", "review.run"],
            does: "Checks the expenses of one report, or of all reports in review: which can be approved, which need a look, why, and what to ask. Approves nothing. What it said is kept with the report.",
            takes: json!({ "report": integer("Id of a report.") }),
            only_reads: false,
        },
        Look {
            name: EXPORT_TOOL,
            covers: &["export", "export.done", "category.csv", "file.save"],
            does: "Saves files in the downloads. `what`: journal (entries for the books), purchase (ledger of purchases), categories (their rules as CSV) or forms by id from expense_report_export_forms. `files`: receipts and attached files by id. Without `expenses` or `reports`, the approved expenses not exported yet. Entries without a category or code are told first; then call again with leave_missing or keep_missing. A PDF of a report can only be made with the button on the screen.",
            takes: json!({ "what": { "type": "array", "minItems": 1, "items": { "type": ["string", "integer"] }, "description": "\"journal\", \"purchase\", \"categories\" or ids of forms." }, "files": { "type": "array", "minItems": 1, "maxItems": 20, "items": { "type": "string" }, "description": "Ids of files, from an expense or a report." },
                "format": choice(&["xlsx", "csv", "pdf"], "xlsx when left out. Categories are always CSV."), "expenses": { "type": "array", "items": { "type": "integer" } }, "reports": { "type": "array", "items": { "type": "integer" } }, "leave_missing": { "type": "boolean" }, "keep_missing": { "type": "boolean" } }),
            only_reads: false,
        },
    ]
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let looks = looks().into_iter().map(|l| {
        let mut tool = json!({ "name": l.name, "description": l.does, "annotations": { "readOnlyHint": l.only_reads }, "inputSchema": schema(l.takes, &[]) });
        if !outside {
            tool["covers"] = json!(l.covers);
        }
        tool
    });
    looks.chain(EDITS.iter().filter_map(|e| e.json(outside))).collect()
}

/// Without what was sent as null: at the top that means not given.
fn given(args: &Value) -> Value {
    match args {
        Value::Null => json!({}),
        Value::Object(o) => Value::Object(o.iter().filter(|(_, v)| !v.is_null()).map(|(k, v)| (k.clone(), v.clone())).collect()),
        other => other.clone(),
    }
}

fn change(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    let edit = edit_of(name)?;
    let action = edit.action_of(args)?;
    if action.asks && outside {
        return Err(tell(format!("`{}` works only in a conversation inside the app, where the user can approve it", action.name)));
    }
    if action.asks && stamp.is_none() {
        return Err(tell("This needs the user's approval on a card in the app. Nothing was done."));
    }
    acts::run(app, (edit.name, action.name, action.asks), args, stamp)
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    let args = &given(args);
    let look = || -> Option<Rpc> {
        let l = looks().into_iter().find(|l| l.name == name)?;
        if let Some(why) = wrong(args, &schema(l.takes, &[]), "") {
            return Some(Err(tell(why)));
        }
        Some(match name {
            REVIEW => review::run(app, args).and_then(|v| {
                let by = if v["by"] == "model" { "" } else { " Checked by rules only." };
                done(format!("{} checked, {} fine, {} to look at.{by}", v["checked"], v["passed"], v["to_check"]), v)
            }),
            EXPORT_TOOL => export::by_tool(app, args, outside),
            _ => app.read(|a| looks::look(a, name, args)),
        })
    };
    look().unwrap_or_else(|| change(app, name, args, stamp, outside)).map_err(|e| in_english(app, e))
}

/// What the person reads before allowing a call, in `lang`.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let args = &given(args);
    let make = || {
        let edit = edit_of(name)?;
        let action = edit.action_of(args)?;
        if !action.asks {
            return Err(tell(format!("`{}` needs no approval", action.name)));
        }
        acts::card(app, (edit.name, action.name, action.asks), args, lang)
    };
    make().map_err(|e| in_english(app, e))
}
