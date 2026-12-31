//! What the server tells the app about the tools: what each takes, which work of the screen it does, and what it reaches of the storage.
use crate::{desk, money};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

pub const SALES: &str = "sales_ledger_sales";
pub const RECEIVABLES: &str = "sales_ledger_receivables";
pub const LEDGER: &str = "sales_ledger_ledger";
pub const REPORT: &str = "sales_ledger_report";
pub const BOOK: &str = "sales_ledger_book";
pub const DOCUMENT: &str = "sales_ledger_document";
pub const CHASE: &str = "sales_ledger_chase";
pub const MONTH_SALES: &str = "sales_ledger_month_sales";
pub const OWED: &str = "sales_ledger_owed_on_day";
const EDIT_SALE: &str = "sales_ledger_edit_sale";
const EDIT_PAYMENT: &str = "sales_ledger_edit_payment";
const EDIT_CUSTOMER: &str = "sales_ledger_edit_customer";
const EDIT_ITEM: &str = "sales_ledger_edit_item";
const EDIT_SETTINGS: &str = "sales_ledger_edit_settings";
const EDIT_MESSAGE: &str = "sales_ledger_edit_message";
const SAMPLE: &str = "sales_ledger_sample";
/// The tools other plugins may call by name. They only read.
pub const GIVES: [&str; 2] = [MONTH_SALES, OWED];
/// Rows of one answer, and entries of one change.
pub const MOST: usize = 100;

pub struct Act {
    pub name: &'static str,
    does: &'static str,
    pub needs: &'static [&'static str],
    pub may: &'static [&'static str],
    /// A person approves it on a card.
    pub asks: bool,
    /// The methods of the screen it does the work of.
    covers: &'static [&'static str],
}

const fn act(name: &'static str, does: &'static str, needs: &'static [&'static str], may: &'static [&'static str], covers: &'static [&'static str]) -> Act {
    Act { name, does, needs, may, asks: false, covers }
}

const fn asks(mut a: Act) -> Act {
    a.asks = true;
    a
}

/// The tool that changes one kind of thing.
pub struct Edit {
    pub name: &'static str,
    about: &'static str,
    pub acts: &'static [Act],
}

pub const EDITS: [Edit; 7] = [
    Edit {
        name: EDIT_SALE,
        about: "Adds, changes and removes sales and returns. sales_ledger_sales finds them. Customers and items are given by name or id; a name that fits several is refused with the candidates. To enter orders from a text, read it yourself and use `add_sales`.",
        acts: &[
            act("add_sales", "Adds sales, all or none. A price left out is the one this customer paid last, else the item's own less the customer's discount. When a sale would go over the customer's limit nothing is added and the amount is told: ask the user before sending `allow_over`.", &["sales"], &["allow_over"], &["sale.save", "sale.form", "sale.check"]),
            act("return_sale", "Adds a return of a sale: all of it, or the given lines with quantities above zero.", &["sale"], &["lines", "date", "memo"], &["sale.save", "sale.form", "sale.check"]),
            asks(act("update_sale", "Changes the given fields of one sale. `lines` replaces all of its lines. An empty `memo` takes it out.", &["sale", "sale_set"], &[], &["sale.save", "sale.form", "sale.check"])),
            asks(act("delete_sales", "Removes sales. Payments and returns tied to them stay.", &["sale_refs"], &[], &["sale.delete", "sale.delete_check"])),
        ],
    },
    Edit {
        name: EDIT_PAYMENT,
        about: "Adds, changes and removes payments: money received, money given back and corrections. sales_ledger_ledger gives their ids. Customers are given by name or id; a name that fits several is refused with the candidates. To enter bank notices from a text, read it yourself and use `add_payments`.",
        acts: &[
            act("add_payments", "Adds money received, all or none. One that is already there (same customer, day and amount) is left out and named in `already_there`.", &["payments"], &["allow_duplicate"], &["payment.save", "payment.check"]),
            asks(act("update_payment", "Changes the given fields of one payment. An empty `payer` or `memo` takes it out.", &["payment_id", "payment_set"], &[], &["payment.save", "payment.get"])),
            asks(act("delete_payments", "Removes payments.", &["payment_ids"], &[], &["payment.delete", "payment.delete_check"])),
        ],
    },
    Edit {
        name: EDIT_CUSTOMER,
        about: "Adds, changes, hides and removes customers. sales_ledger_book lists them. One is given by name or id; a name that fits several is refused with the candidates.",
        acts: &[
            act("save_customers", "Adds customers, or changes the given fields of those named by `customer`. All or none. It takes no value out: `clear_values` does.", &["customers"], &[], &["customer.save"]),
            asks(act("set_opening", "Sets what a customer owed before this ledger began. Below zero: paid in advance. Null removes it.", &["customer", "amount"], &["date"], &["customer.save"])),
            act("hide_customers", "Takes customers out of the lists to choose from, or with `on` false puts them back. Their entries stay.", &["customer_refs"], &["on"], &["customer.hide"]),
            asks(act("clear_values", "Empties fields of one customer.", &["customer", "fields"], &[], &["customer.save"])),
            asks(act("delete_customers", "Removes customers without any sale or payment.", &["customer_refs"], &[], &["customer.delete", "customer.deals"])),
        ],
    },
    Edit {
        name: EDIT_ITEM,
        about: "Adds, changes, hides and removes items. sales_ledger_book lists them. One is given by name or id; a name that fits several is refused with the candidates.",
        acts: &[
            act("save_items", "Adds items, or changes the given fields of those named by `item`. All or none. It takes no value out: `clear_values` does.", &["items"], &[], &["item.save"]),
            act("hide_items", "Takes items out of the lists to choose from, or with `on` false puts them back.", &["item_refs"], &["on"], &["item.hide"]),
            asks(act("clear_values", "Empties fields of one item.", &["item", "fields"], &[], &["item.save"])),
            asks(act("delete_items", "Removes items that were never sold.", &["item_refs"], &[], &["item.delete", "item.deals"])),
        ],
    },
    Edit {
        name: EDIT_SETTINGS,
        about: "Changes the settings of the ledger: the user's own company as customers read it, the currency, tax, the usual term and what a statement shows. sales_ledger_book shows them.",
        acts: &[asks(act("save_settings", "Changes the given settings. An empty text takes that part of `company` out.", &["settings"], &[], &["settings.save"]))],
    },
    Edit {
        name: EDIT_MESSAGE,
        about: "Changes the kept messages about overdue money that sales_ledger_chase wrote. Nothing is sent.",
        acts: &[
            act("write_message", "Replaces the kept text to a customer that sales_ledger_chase wrote.", &["customer", "text"], &[], &["chase.edit"]),
            asks(act("rewrite_messages", "Writes all of them again although some were changed: the changed texts are lost. May take a minute.", &[], &["tone"], &["chase.write"])),
        ],
    },
    Edit {
        name: SAMPLE,
        about: "Puts in or removes made-up entries that show how the ledger works.",
        acts: &[
            act("load_sample", "Fills in three made-up months to look around. Only while there is no customer and no sale.", &[], &[], &["sample.load"]),
            asks(act("clear_sample", "Removes the made-up entries and everything entered for made-up customers.", &[], &[], &["sample.clear", "sample.check"])),
        ],
    },
];

/// Work of the screen no tool does, and why.
const LEFT_OUT: [(&str, &str); 13] = [
    ("clock.set", "Puts another day in place of today, for the pictures of the plugin's page and the tests. No button does it."),
    ("rev", "Tells the open screen that something changed since it was drawn. A tool reads the ledger as it is now."),
    ("draft.read", "Has a model read pasted orders and bank notices into entries for the person to check on the screen. The assistant reads the text itself and enters it with sales_ledger_edit_sale and sales_ledger_edit_payment."),
    ("draft.get", "The entries a model read from what the person pasted, before they are put in. The assistant is not given the pasted text; it reads one the person sends it and enters it with sales_ledger_edit_sale and sales_ledger_edit_payment."),
    ("draft.edit", "Corrects an entry read on the screen before it is put in. The assistant writes the right values at once with sales_ledger_edit_sale and sales_ledger_edit_payment."),
    ("draft.pick", "Ticks which of the entries read on the screen are put in. The assistant enters only what is wanted."),
    ("draft.apply", "Puts in the entries the person has checked on the screen. The assistant adds its own with sales_ledger_edit_sale and sales_ledger_edit_payment."),
    ("draft.undo", "Takes back what the person has just put in from a pasted text on the screen. The assistant removes entries with sales_ledger_edit_sale and sales_ledger_edit_payment."),
    ("draft.undo_check", "Counts what that undo of the screen would take back."),
    ("draft.discard", "Throws away the text the person pasted on the screen and what was read from it."),
    ("draft.stop", "Stops the reading the person began on the screen."),
    ("sample.text", "A made-up order to try the reading on the screen with. The assistant does not use that reading."),
    ("statement.sample", "Draws a statement with made-up lines beside the settings, so that the person sees what a setting changes. The assistant gets real statements from sales_ledger_document."),
];

/// Takes something away for good without a card of its own.
const ASKS_TOO: [&str; 1] = ["draft.discard"];

/// The methods of the screen each reading tool does the work of.
const COVERS: [(&str, &[&str]); 7] = [
    (SALES, &["sales.list", "sale.get"]),
    (RECEIVABLES, &["state", "glance"]),
    (LEDGER, &["ledger", "payment.get"]),
    (REPORT, &["report", "state", "glance"]),
    (BOOK, &["state", "price.history"]),
    (DOCUMENT, &["statement", "statement.file", "ledger.file", "export"]),
    (CHASE, &["state", "chase.write"]),
];

type Table = (&'static str, &'static [&'static str], &'static [&'static str], &'static str);
const DATA: [Table; 8] = [
    ("settings", &[BOOK], &[EDIT_SETTINGS, CHASE, EDIT_MESSAGE, SAMPLE], ""),
    ("customers", &[BOOK, RECEIVABLES], &[EDIT_CUSTOMER, EDIT_SALE, SAMPLE], ""),
    ("items", &[BOOK], &[EDIT_ITEM, EDIT_SALE, SAMPLE], ""),
    ("sales", &[SALES, RECEIVABLES, LEDGER, REPORT, MONTH_SALES, OWED], &[EDIT_SALE, SAMPLE], ""),
    ("sale_lines", &[SALES, REPORT, BOOK], &[EDIT_SALE, SAMPLE], ""),
    ("sale_numbers", &[], &[EDIT_SALE, SAMPLE], "A counter: the last number given on each day, so that the number of a removed sale is not given again. The numbers themselves are read with sales_ledger_sales."),
    ("payments", &[LEDGER, SALES, RECEIVABLES, OWED], &[EDIT_PAYMENT, EDIT_SALE, SAMPLE], ""),
    ("drafts", &[], &[], "What a model read from a text the person pasted on the screen, until the person puts it in or throws it away. The assistant is not given the pasted text; what is put in is read and changed like every other entry."),
];

// ---- what the tools take

fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn one_of(of: &[&str], about: &str) -> Value {
    json!({ "type": "string", "enum": of, "description": about })
}

fn yes(about: &str) -> Value {
    json!({ "type": "boolean", "description": about })
}

fn number(about: &str) -> Value {
    json!({ "type": "number", "description": about })
}

fn or_null(of: &str, about: &str) -> Value {
    json!({ "type": [of, "null"], "description": about })
}

fn name_or_id(about: &str) -> Value {
    json!({ "type": ["string", "integer"], "description": about })
}

fn some(of: Value, about: &str) -> Value {
    json!({ "type": "array", "minItems": 1, "maxItems": MOST, "items": of, "description": about })
}

fn object(mut props: Value, need: &[&str]) -> Value {
    for of in props.as_object_mut().into_iter().flat_map(Map::values_mut).filter_map(Value::as_object_mut) {
        if of.get("description").is_some_and(|d| d == "") {
            of.remove("description");
        }
    }
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

const DAY: &str = "YYYY-MM-DD, up to today. Default: today.";
const MODES: [&str; 3] = ["excluded", "included", "none"];
const METHODS: [&str; 5] = ["bank", "cash", "card", "other", "adjust"];
pub const OF_CUSTOMER: [&str; 10] = ["limit", "discount", "payers", "reg_no", "owner", "contact", "phone", "email", "address", "memo"];
pub const OF_ITEM: [&str; 3] = ["price", "unit", "spec"];
const TONES: [&str; 2] = ["soft", "firm"];
const TONE: &str = "Default: the one used last, else soft.";
pub const ON_PAPER: [&str; 4] = ["balance", "account", "due", "note"];

fn line_schema() -> Value {
    object(
        json!({
            "item": name_or_id("Name or id of an item."), "new_item": yes("Makes the item when there is none of this name. Only when the user wants a new one."),
            "name_only": yes("Keeps the name without making an item."), "spec": text("Of a new item or a name only."), "unit": text("Of a new item or a name only."),
            "qty": number("Up to 3 decimals. Not 0, except to leave an item out of `same_as_last`."), "price": number("Of one unit, only when the user gave one. Decimals stay as given: 12.5. With tax when `tax` is included, else without."),
            "no_tax": yes("Default: as the item is."), "note": text("At most 100 characters."), "discount": number("In place of all the rest: an amount above 0 to take off, before tax unless `tax` is included."),
        }),
        &[],
    )
}

fn sale_fields() -> Value {
    json!({
        "date": text(DAY), "tax": one_of(&MODES, "Whether prices are without tax, with tax, or there is no tax. Default: the setting."),
        "due": text("Last day to pay, YYYY-MM-DD. Default: from the customer's term."), "memo": text("Shown on the statement. At most 500 characters."),
        "lines": { "type": "array", "maxItems": 50, "items": line_schema(), "description": "1 to 50 lines." },
    })
}

fn payment_fields() -> Value {
    json!({
        "customer": name_or_id("Name or id."), "payer": text("The name on the bank notice. Without `customer` it is looked up among the names and payers of the customers."), "date": text(DAY),
        "amount": number("Money given back is below zero."), "method": one_of(&METHODS, "Default bank. `adjust` only corrects a balance: no money moved."),
        "sale": { "type": ["string", "integer", "null"], "description": "Id or number of the sale it pays. Default: the oldest unpaid ones." }, "memo": text("At most 200 characters."),
    })
}

fn term_schema() -> Value {
    json!({ "type": ["integer", "string"], "description": "Days after the sale (0 to 365), or `next_month_end`." })
}

fn customer_fields() -> Value {
    json!({
        "customer": name_or_id("Name or id of the one to change. Leave out to add one."), "name": text("Must differ from the others."), "reg_no": text("Business number."), "owner": text("Representative."),
        "contact": text("Person to talk to."), "phone": text(""), "email": text(""), "address": text(""), "memo": text(""),
        "payers": { "type": "array", "maxItems": 10, "items": { "type": "string" }, "description": "Names this customer pays under. Replaces the list." }, "term": term_schema(),
        "limit": number("The balance it should not go above."), "discount": number("Percent off the items' own prices."),
        "opening": number("Only for a new one: what it owed before this ledger began. Below zero: paid in advance."), "opening_date": text("Needed with `opening`. Entries before this day are refused."),
    })
}

fn settings_schema() -> Value {
    let flags: Map<String, Value> = ON_PAPER.iter().map(|k| (k.to_string(), json!({ "type": "boolean" }))).collect();
    object(
        json!({
            "company": object(json!({ "name": text(""), "reg_no": text(""), "owner": text(""), "address": text(""), "phone": text(""), "account": text("Bank account shown to customers.") }), &[]),
            "currency": one_of(&money::CURRENCIES, "Fixed once an amount is entered."), "tax_rate": number("Percent, 0 to 30. Past sales keep theirs."), "tax": one_of(&MODES, "Default for new sales."),
            "term": term_schema(), "statement_shows": object(Value::Object(flags), &[]),
        }),
        &[],
    )
}

fn edit_tool(edit: &Edit, outside: bool) -> Option<Value> {
    let acts: Vec<&Act> = edit.acts.iter().filter(|a| !outside || !a.asks).collect();
    if acts.is_empty() {
        return None;
    }
    let ticks = |of: &[&str]| of.iter().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(", ");
    let lines: Vec<String> = acts
        .iter()
        .map(|a| {
            let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs {}.", ticks(a.needs)) };
            let may = if a.may.is_empty() { String::new() } else { format!(" May take {}.", ticks(a.may)) };
            format!("- `{}`: {}{needs}{may}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
        })
        .collect();
    let refs = |about: &str| some(json!({ "type": ["string", "integer"] }), about);
    let new_sale = merged(
        sale_fields(),
        json!({ "customer": name_or_id("Name or id."), "new_customer": yes("Makes the customer when there is none of this name. Only when the user wants a new one."),
            "same_as_last": yes("Copies the lines and prices of the customer's last sale. `lines` then holds only what differs; `qty` 0 leaves an item out.") }),
    );
    let held: &[&str] = if edit.name == EDIT_ITEM { &OF_ITEM } else { &OF_CUSTOMER };
    let all = json!({
        "sales": some(object(new_sale, &["customer"]), "Sales to add."), "allow_over": yes("Adds sales that go over a limit. Only after the user said so."),
        "sale": name_or_id("Id, or number such as 2026-12-29-1."), "sale_refs": refs("Ids or numbers of sales."), "lines": sale_fields()["lines"],
        "sale_set": object(merged(sale_fields(), json!({ "customer": name_or_id("Name or id.") })), &[]),
        "payments": some(object(payment_fields(), &["amount"]), "Payments to add, each with `customer` or `payer`."), "allow_duplicate": yes("Adds payments although the same ones are there. Only after the user said so."),
        "payment_id": { "type": "integer", "description": "From sales_ledger_ledger." }, "payment_ids": some(json!({ "type": "integer" }), "From sales_ledger_ledger."),
        "payment_set": object(payment_fields(), &[]), "customers": some(object(customer_fields(), &[]), ""), "customer": name_or_id("Name or id."), "customer_refs": refs("Names or ids."),
        "fields": some(one_of(held, ""), "What to empty."),
        "amount": or_null("number", "Owed at the start of `date`."), "date": text(DAY), "memo": text(""), "on": yes("Default true."), "text": text("At most 2000 characters."), "tone": one_of(&TONES, TONE),
        "items": some(object(json!({ "item": name_or_id("Name or id of the one to change. Leave out to add one."), "name": text("Name and spec together must differ from the others."), "spec": text("Size or kind."),
            "unit": text("Such as box."), "price": number("Without tax. Decimals stay as given."), "no_tax": yes("Never taxed.") }), &[]), ""),
        "item_refs": refs("Names or ids."), "item": name_or_id("Name or id."), "settings": settings_schema(),
    });
    let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
    for k in acts.iter().flat_map(|a| a.needs.iter().chain(a.may)) {
        props.insert(k.to_string(), all[*k].clone());
    }
    let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
    let mut tool = json!({ "name": edit.name, "description": format!("{}\n{}", edit.about, lines.join("\n")), "inputSchema": object(Value::Object(props), &["action"]),
        "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() } });
    if !asking.is_empty() {
        tool["ask"] = json!(asking);
    }
    if !outside {
        tool["covers"] = json!(acts.iter().flat_map(|a| a.covers).collect::<BTreeSet<_>>());
    }
    Some(tool)
}

pub fn list(outside: bool) -> Vec<Value> {
    let customer = || name_or_id("Only this customer: name or id.");
    let item = || name_or_id("Only this item: name or id.");
    let (from, to) = (|| text("First day, YYYY-MM-DD."), || text("Last day, YYYY-MM-DD."));
    let status = || one_of(&["unpaid", "overdue", "return"], "Only these sales.");
    let period = || one_of(&["this_month", "last_month", "three_months", "year", "custom"], "Default three_months, or custom when `from` or `to` is given.");
    let groups = ["customer", "item", "day", "month"];
    let tool = |name: &str, does: &str, props: Value, need: &[&str], reads: bool| json!({ "name": name, "description": does, "inputSchema": object(props, need), "annotations": { "readOnlyHint": reads, "destructiveHint": false } });
    let kept = if outside { "Files are kept for an hour at the given path." } else { "Files are saved to the user's downloads." };
    let mut tools = vec![
        tool(SALES, "Finds sales, the newest first, or with `sale` shows one with its lines, what paid it and its returns. `total` has tax in it, `supply` has not. The sums are of all that fit; `more` tells how many are not shown. Empty fields are left out.",
            json!({ "sale": name_or_id("Id, or number such as 2026-12-29-1. Takes nothing else with it."), "customer": customer(), "item": item(), "from": from(), "to": to(), "status": status(), "text": text("Part of a customer's or item's name."),
                "limit": { "type": "integer", "description": "1 to 100. Default 50." }, "offset": { "type": "integer", "description": "How many to skip." } }), &[], true),
        tool(RECEIVABLES, "What customers still owe, the most overdue first. A balance below zero is money received in advance. With `customer`, also each unpaid sale.", json!({ "customer": customer() }), &[], true),
        tool(LEDGER, "Sales and payments of one customer by day with the running balance. `carry` is the balance before `from`. Gives the ids of payments. The latest 200 rows; `more` tells how many older ones are not shown.",
            json!({ "customer": name_or_id("Name or id."), "from": from(), "to": to() }), &["customer"], true),
        tool(REPORT, "Sales figures of a period: sums, the comparison with the period before, the last six months, and rows by `group`, each divided by `split`. `supply` (without tax) is what counts as sales. `share` and `change` are percent.",
            json!({ "period": period(), "from": from(), "to": to(), "group": one_of(&groups, "Default customer."), "split": one_of(&groups, "Another one than `group`."), "customer": customer(), "item": item() }), &[], true),
        tool(BOOK, "The customers with their terms and contacts, the items, what an item was sold for, or the settings.",
            json!({ "what": one_of(&["customers", "items", "price_history", "settings"], ""), "text": text("For customers and items: part of a name."), "item": name_or_id("Needed for price_history."), "customer": name_or_id("For price_history: the prices of this customer apart from those of others."),
                "offset": { "type": "integer", "description": "For customers and items: how many to skip." } }), &["what"], true),
        tool(DOCUMENT, &format!("Makes papers and tables. `statement`: the statement of one sale, or one for several sales of a customer, as text to send; with `save` also a page to print. `ledger`: a customer's ledger to print. The `_csv` ones are tables for a spreadsheet and take the filters of the tool of that name, `receivables_csv` also `text`. {kept}"),
            json!({ "what": one_of(&["statement", "ledger", "sales_csv", "receivables_csv", "ledger_csv", "report_csv"], ""), "sales": some(json!({ "type": ["string", "integer"] }), "For statement: ids or numbers."), "save": yes("For statement."),
                "customer": customer(), "item": item(), "from": from(), "to": to(), "status": status(), "text": text("Part of a name."), "period": period(), "group": one_of(&groups, ""), "split": one_of(&groups, "") }), &["what"], false),
        tool(CHASE, "Whom to ask first for overdue money and a message for each, written by a model or, when that fails, in fixed words. For the 20 who owe the most overdue money; `more` tells how many others are late. Nothing is sent. Gives the kept messages while they still fit the ledger. May take a minute.",
            json!({ "tone": one_of(&TONES, TONE), "rewrite": yes("Writes them again. Refused once one was changed: `rewrite_messages` of sales_ledger_edit_message does that.") }), &[], false),
        tool(MONTH_SALES, "Only the sales of one calendar month until today as one sum, always without the made-up sample: what another plugin counts as income. `supply` is without tax, with returns taken off on the day of the return, a whole number in the smallest unit of `currency` (1250 is 12.50 dollars, or 1250 won), unlike the other tools here. With `count` 0 nothing was written down. For rows, other periods or a comparison use sales_ledger_report.",
            json!({ "month": text("YYYY-MM.") }), &["month"], true),
        tool(OWED, "What each customer owed at the end of one day, the largest first, always without the made-up sample: what another plugin counts as money to come. `balance` has tax in it and is a whole number in the smallest unit of `currency` (1250 is 12.50 dollars, or 1250 won), unlike the other tools here. Below zero is money received in advance. `oldest` is the day of the oldest sale, or of an opening balance or money given back, that is not paid in full; null while `balance` is below zero. For who owes money now and what is overdue use sales_ledger_receivables.",
            json!({ "day": text("YYYY-MM-DD.") }), &["day"], true),
    ];
    for t in &mut tools {
        let covered = COVERS.iter().find(|c| !outside && t["name"] == c.0);
        if let Some((_, methods)) = covered {
            t["covers"] = json!(methods);
        }
    }
    tools.extend(EDITS.iter().filter_map(|e| edit_tool(e, outside)));
    tools
}

/// What the app is told of the tools beside the methods.
pub fn contract() -> Value {
    let acts = || EDITS.iter().flat_map(|e| e.acts);
    let free = |m: &str| acts().any(|a| !a.asks && a.covers.contains(&m)) || desk::READS.contains(&m);
    let mut asks: Vec<&str> = acts().filter(|a| a.asks).flat_map(|a| a.covers).copied().filter(|m| !free(m)).collect();
    asks.extend(ASKS_TOO);
    let left_out: Map<String, Value> = LEFT_OUT.iter().map(|(m, why)| (m.to_string(), json!(why))).collect();
    let data: Map<String, Value> = DATA.iter().map(|(table, reads, changes, why)| (table.to_string(), json!({ "reads": reads, "changes": changes, "why": why }))).collect();
    json!({ "tools": list(false), "asks": asks, "left_out": left_out, "data": data })
}

pub fn merged(mut a: Value, b: Value) -> Value {
    if let (Some(a), Value::Object(b)) = (a.as_object_mut(), b) {
        a.extend(b);
    }
    a
}
