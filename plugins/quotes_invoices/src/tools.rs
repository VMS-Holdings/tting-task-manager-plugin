//! What an assistant can do here: the same data and rules as the screen. What cannot be taken back shows a card first. The card and
//! the work are one piece of code, run for the card and undone, then run again for real: when what it would touch is no longer
//! what the card showed, nothing happens.
use crate::app::{App, Cx};
use crate::calc;
use crate::docs::{self, label};
use crate::fmt;
use crate::rpc::{Fault, Out, Rpc, USER_ERROR, s};
use crate::{ask, notes, pays, people, prints, report, sample, save, settings};
use serde_json::{Map, Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

const PREFIX: &str = "quotes_invoices_";
/// The tools other plugins may call by name. They only read.
pub const GIVES: [&str; 2] = ["quotes_invoices_money_due", "quotes_invoices_money_received"];
const MOST: usize = 100;
const PAYMENTS: usize = 50;
/// Things named on a card.
const NAMED: usize = 5;

/// An error for the assistant, in plain English.
fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

// ---------- what each tool takes ----------
fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn one_of(values: &[&str], about: &str) -> Value {
    json!({ "type": "string", "enum": values, "description": about })
}

fn id(about: &str) -> Value {
    json!({ "type": "integer", "description": about })
}

fn on(about: &str) -> Value {
    json!({ "type": "boolean", "description": about })
}

fn ids(about: &str) -> Value {
    json!({ "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": MOST, "description": about })
}

fn object(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

const TERMS: &str = "When it is to be paid: at once, some days after the date, or at the end of this or the next month. `custom` with a `due` of its own.";
const MONEY: &str = "Decimal text such as \"1200000\" or \"199.99\", no commas or currency signs.";

struct Tool {
    name: &'static str,
    about: String,
    reads: bool,
    /// `true`, or the values of `action` that show a card.
    ask: Value,
    takes: Value,
}

fn statement_of() -> Value {
    object(
        json!({ "contact_id": id("Of a customer, from find."), "from": text("First day, YYYY-MM-DD."), "to": text("Last day, YYYY-MM-DD."), "currency": text("ISO code. Without it, the one used most likely.") }),
        &["contact_id", "from", "to"],
    )
}

fn document_fields() -> Map<String, Value> {
    let line = object(
        json!({
            "header": on("True for a heading between lines: only `name` counts."), "item_id": id("A saved item. What is left out is filled from it."), "name": text("What is sold, up to 200 characters."),
            "description": text("More about it."), "qty": text("Decimal text, up to three decimals. 1 when left out."), "unit": text("Such as hour or page."), "rate": text(MONEY),
            "disc": text("A discount of this line: percent, or an amount with disc_kind amt."), "disc_kind": one_of(&["pct", "amt"], "How `disc` is meant."), "tax_id": id("Of a tax, from find with kind tax."),
        }),
        &[],
    );
    let fields = json!({
        "contact_id": id("The customer, from find or save_contact. A document needs one."), "number": text("Left out, it gets the next number. Only write one the user asked for."),
        "ref": text("The customer's own order or reference number."), "date": text("YYYY-MM-DD. Today when left out."),
        "due": text("An invoice: the day to pay by. A quote: the day it is valid until, may be empty. YYYY-MM-DD."), "terms": one_of(&calc::TERMS, TERMS),
        "currency": text("ISO code. The customer's or the user's own when left out."), "inclusive": on("True when the rates already hold the tax."),
        "lines": { "type": "array", "items": line, "maxItems": calc::LINES, "description": "All lines, in order. In an edit they replace every line there is." },
        "disc": text("A discount of the whole document."), "disc_kind": one_of(&["pct", "amt"], "How `disc` is meant."), "shipping": text(MONEY), "adjust_name": text("Name of the adjustment line."),
        "adjust": text("Added to the total, or taken off with a minus."), "note": text("Printed for the customer, up to 2,000 characters."), "conditions": text("Printed terms and conditions."),
    });
    fields.as_object().cloned().unwrap_or_default()
}

fn tools() -> Vec<Tool> {
    let tool = |name, reads, ask, about: &str, takes| Tool { name, about: about.to_string(), reads, ask, takes };
    let no = Value::Null;
    let filters = ["all", "draft", "sent", "accepted", "declined", "invoiced", "expired", "unpaid", "overdue", "partial", "paid", "written_off", "void"];
    let mut document = document_fields();
    document.insert("action".into(), one_of(&["create", "from_quote", "copy", "edit_draft", "edit_sent"], "What to do."));
    document.insert("kind".into(), one_of(&["quote", "invoice"], "For `create`."));
    document.insert("id".into(), id("The document to edit or copy, or the quote to make an invoice from."));
    document.insert("rev".into(), id("For the edits: `rev` of the document as get gave it. If it changed since, nothing is saved."));
    let me = object(
        json!({ "company": text(""), "name": text(""), "address": text(""), "email": text(""), "phone": text(""), "biz_no": text("Business registration number."), "bank": text("Where customers pay to, printed on invoices.") }),
        &[],
    );
    let number = || object(json!({ "auto": on("Give numbers by itself."), "prefix": text("Up to 10 characters."), "next": text("Digits, such as 000013.") }), &[]);
    vec![
        tool(
            "find",
            true,
            no.clone(),
            "Finds quotes, invoices, customers, saved items, taxes or payments received, at most 100, the newest first. Amounts are decimal text in the currency of each row. For an invoice `state` is worked out for today, `balance` is what is still to be paid and `days` how many days late it is.",
            object(
                json!({
                    "kind": one_of(&["quote", "invoice", "contact", "item", "tax", "payment"], "What to find."), "state": one_of(&filters, "Of quotes and invoices. `unpaid` holds the late and the partly paid too."),
                    "contact_id": id("Only of this customer."), "from": text("Dated on this day or later, YYYY-MM-DD."), "to": text("Dated on this day or earlier, YYYY-MM-DD."),
                    "query": text("In numbers, names, companies, references and line names."),
                }),
                &["kind"],
            ),
        ),
        tool(
            "get",
            true,
            no.clone(),
            "Everything about one quote or invoice (lines, totals, payments, what can be done next, history), or about one customer (details, unpaid money, the last six months, documents, payments, history). Give one of the two ids.",
            object(json!({ "id": id("Of a quote or invoice."), "contact_id": id("Of a customer.") }), &[]),
        ),
        tool(
            "unpaid",
            true,
            no.clone(),
            "Money still to come in: the total by how many days late it is, by customer and by invoice, the usual number of days until an invoice is paid, and whom to look after first. Currencies are never added together: one is shown and the others are listed.",
            object(
                json!({ "as_of": text("As it was at the end of this day, YYYY-MM-DD. Today when left out."), "by": one_of(&["due", "date"], "Count the days from the day it was due, or from its date."),
                    "span": { "type": "integer", "enum": [15, 30], "description": "How many days each step holds." }, "currency": text("ISO code.") }),
                &[],
            ),
        ),
        tool("statement", true, no.clone(), "A customer's statement for some days: what was open before, each invoice and payment, and what is open after.", statement_of()),
        tool(
            "money_due",
            true,
            no.clone(),
            "A plain list of the invoices that were sent and not paid in full, by the day they are due, without the sample: what another plugin puts on a calendar. `amount` is what is still to come in, a whole number in the smallest unit of `currency` (cents for USD, won for KRW). `name` is the customer, or the number of the invoice when there is none. To tell the user who owes what, with totals and days late, use unpaid.",
            object(json!({}), &[]),
        ),
        tool(
            "money_received",
            true,
            no.clone(),
            "A plain list of the payments that came in during one month, until today, without the sample: what another plugin counts as income. `amount` is what was left after the fee, a whole number in the smallest unit of `currency` (cents for USD, won for KRW). To look up payments of a customer or an invoice, or with their fee and method, use find with kind payment.",
            object(json!({ "month": text("YYYY-MM.") }), &["month"]),
        ),
        tool(
            "save_document",
            false,
            json!(["edit_sent"]),
            "Writes a quote or an invoice. The code adds up the money: do not work out totals yourself. A new one is a draft until it is marked as sent.\n- `create`: needs `kind`, `contact_id`, `lines`.\n- `from_quote`: makes the invoice of a quote, `id`. There can be only one.\n- `copy`: a new draft like `id`, dated today.\n- `edit_draft`: changes a draft. Needs `id`, `rev`. Fields left out stay as they are.\n- `edit_sent`: the same for a document that is not a draft any more. The user approves it on a card.",
            json!({ "type": "object", "properties": document, "required": ["action"], "additionalProperties": false }),
        ),
        tool(
            "save_contact",
            false,
            no.clone(),
            "Adds a customer, or changes one with `id` and `rev`. Fields left out stay as they are. A name or a company is needed. Look with find first, so that nobody is added twice.",
            object(
                json!({ "id": id("To change this customer."), "rev": id("As find gave it."), "name": text("The person."), "company": text("The company. It is shown before the name."),
                    "emails": { "type": "array", "items": { "type": "string" }, "description": "Where quotes and invoices go." }, "phone": text(""), "billing": text("Address printed on documents."), "shipping": text("Address for deliveries."),
                    "terms": one_of(&calc::TERMS[..7], TERMS), "currency": text("ISO code."), "note": text("Only the user sees it.") }),
                &[],
            ),
        ),
        tool(
            "save_item",
            false,
            no.clone(),
            "Adds something the user sells to pick again later, or changes one with `id` and `rev`. Fields left out stay as they are.",
            object(
                json!({ "id": id("To change this item."), "rev": id("As find gave it."), "name": text(""), "kind": one_of(&["service", "goods"], "What it is."), "unit": text("Such as hour or page."), "description": text(""), "rate": text(MONEY), "tax_id": id("Of a tax.") }),
                &[],
            ),
        ),
        tool(
            "save_tax",
            false,
            no.clone(),
            "Adds a tax, or changes one with `id` and `rev`. With `parts` it is a group of 2 to 5 taxes that are printed one by one. Lines already saved keep the tax they had.",
            object(json!({ "id": id("To change this tax."), "rev": id("As find gave it."), "name": text("As it is printed."), "rate": text("Percent, up to three decimals."), "parts": { "type": "array", "items": { "type": "integer" }, "maxItems": 5, "description": "Ids of the taxes in a group." } }), &[]),
        ),
        tool(
            "save_settings",
            false,
            json!(true),
            "Changes the user's own details, the look of the paper, numbers, what a new document starts with, and the daily notice of late invoices. Fields left out stay as they are. The user approves it on a card.",
            object(
                json!({
                    "me": me, "look": object(json!({ "style": one_of(&["basic", "table", "compact"], "Layout of the paper."), "color": one_of(&["black", "orange", "blue", "green", "red"], "Color of the paper.") }), &[]),
                    "currency": text("ISO code for new documents."), "numbers": object(json!({ "quote": number(), "invoice": number() }), &[]),
                    "defaults": object(json!({ "terms": one_of(&calc::TERMS[..7], TERMS), "note_quote": text(""), "note_invoice": text(""), "conditions_quote": text(""), "conditions_invoice": text(""),
                        "disc_after_tax": on("Take the discount of a whole document off after the tax."), "round_to": { "type": "integer", "enum": [0, 1, 10, 100, 1000], "description": "Round totals to this. 0: not at all." } }), &[]),
                    "notify": on("Tell the user once a day about late invoices."),
                }),
                &[],
            ),
        ),
        tool(
            "mark",
            false,
            no.clone(),
            "Notes something about documents or customers.\n- `sent`: drafts that went to the customer. The plugin sends nothing itself.\n- `accepted`, `declined`: quotes the customer answered.\n- `not_answered`: takes that answer back.\n- `reminded`: a reminder for an invoice went out.\n- `expected`: the user expects the money of an invoice on `date`; `quiet` stops notices until then. An empty `date` clears it.\n- `hide_contact`, `show_contact`: whether customers can be picked for new documents.",
            object(
                json!({ "action": one_of(&["sent", "accepted", "declined", "not_answered", "reminded", "expected", "hide_contact", "show_contact"], "What to note."), "ids": ids("Of documents, or of customers."),
                    "date": text("For `expected`, from tomorrow on, YYYY-MM-DD."), "note": text("For `expected`."), "quiet": on("For `expected`.") }),
                &["action", "ids"],
            ),
        ),
        tool(
            "record_payments",
            false,
            json!(true),
            "Writes down 1 to 50 payments received for invoices, or changes payments with `id` and `rev`. It cannot be more than what is still open. A draft has to be marked as sent first. The user approves it on a card.",
            object(
                json!({ "payments": { "type": "array", "minItems": 1, "maxItems": PAYMENTS, "items": object(
                    json!({ "id": id("To change this payment."), "rev": id("As find or get gave it."), "doc_id": id("Of the invoice."), "amount": text(MONEY), "date": text("YYYY-MM-DD. Today when left out. On a day to come it counts from that day."),
                        "method": text("transfer, cash, check, card, or the user's own word."), "ref": text("Reference number."), "fee": text("What a bank or service kept of the amount."), "note": text("") }),
                    &[]) } }),
                &["payments"],
            ),
        ),
        tool(
            "write_message",
            false,
            no.clone(),
            "Writes the subject and text to send with a quote, an invoice, a reminder or a statement, with the real numbers in it, and says who gets it. Nothing is sent. Without `ask` and `tone` it is the ready text.",
            object(
                json!({ "id": id("Of the quote or invoice."), "statement": statement_of(), "use": one_of(&["quote", "invoice", "remind", "statement"], "What it is for."), "ask": text("What to say or how, in the user's words."),
                    "tone": one_of(&["soft", "normal", "firm"], "How it sounds.") }),
                &["use"],
            ),
        ),
        tool(
            "make_file",
            true,
            no.clone(),
            "Makes files and puts them into the user's Downloads: PDFs of documents or of a statement, or a list as CSV or XLSX.\n- `pdf`: needs `ids` (in one file, or `each` in its own), or `statement`.\n- `csv`, `xlsx`: needs `what`; `state`, `contact_id` and `query` filter quotes and invoices.",
            object(
                json!({ "format": one_of(&["pdf", "csv", "xlsx"], "Kind of file."), "ids": ids("Of quotes and invoices."), "each": on("One PDF for each document."), "statement": statement_of(),
                    "what": one_of(&["quote", "invoice", "payment", "aging_contact", "aging_invoice"], "Which list. `aging_…`: unpaid money by customer or by invoice."), "state": one_of(&filters, "As in find."), "contact_id": id("Only of this customer."),
                    "query": text("As in find."), "as_of": text("For `aging_…`, YYYY-MM-DD."), "bucket": one_of(&["current", "b1", "b2", "b3", "b4"], "For `aging_invoice`: only this step of days late, as in unpaid."), "currency": text("For `aging_…`.") }),
                &["format"],
            ),
        ),
        tool(
            "add_note",
            false,
            no.clone(),
            "Leaves a note with a document or a customer. Only the user sees it.",
            object(json!({ "id": id("Of a quote or invoice."), "contact_id": id("Of a customer."), "text": text("Up to 1,000 characters.") }), &["text"]),
        ),
        tool(
            "remove",
            false,
            json!(true),
            "Removes things for good: `document`, `payment`, `contact`, `item`, `tax`, `note` or `file` (one attached to a document). An invoice with payments cannot go before they do, nor a customer with documents (hide them with mark). If one of them cannot go, none does. The user approves it on a card.",
            object(json!({ "what": one_of(&["document", "payment", "contact", "item", "tax", "note", "file"], "What the ids are of."), "ids": ids("What to remove.") }), &["what", "ids"]),
        ),
        tool(
            "close_invoice",
            false,
            json!(true),
            "Ends an invoice without its money, or takes that back. The user approves it on a card.\n- `void`: it was a mistake. Not possible once something was paid. Needs `reason`.\n- `write_off`: the rest will not come. Needs `reason`; `date` is today when left out.\n- `undo_void`: back to a draft.\n- `undo_write_off`: the rest is open again.",
            object(json!({ "action": one_of(&["void", "write_off", "undo_void", "undo_write_off"], "What to do."), "id": id("Of the invoice."), "reason": text("Up to 200 characters."), "date": text("YYYY-MM-DD.") }), &["action", "id"]),
        ),
        tool(
            "sample",
            false,
            json!(["clear"]),
            "- `load`: adds made-up customers, quotes and invoices to look around with.\n- `clear`: removes them, with every payment written down on them. The user's own stay. The user approves it on a card.",
            object(json!({ "action": one_of(&["load", "clear"], "What to do.") }), &["action"]),
        ),
    ]
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let mut out = vec![];
    for mut t in tools() {
        if outside && t.ask == true {
            continue;
        }
        if let (true, Some(asks)) = (outside, t.ask.as_array()) {
            if let Some(all) = t.takes["properties"]["action"]["enum"].as_array_mut() {
                all.retain(|a| !asks.contains(a));
            }
            let gone = |line: &&str| !asks.iter().any(|a| line.starts_with(&format!("- `{}`", a.as_str().unwrap_or_default())));
            t.about = t.about.lines().filter(gone).collect::<Vec<_>>().join("\n");
        }
        let mut tool = json!({ "name": format!("{PREFIX}{}", t.name), "description": t.about, "inputSchema": t.takes, "annotations": { "readOnlyHint": t.reads, "destructiveHint": !t.ask.is_null() } });
        if !outside && !t.ask.is_null() {
            tool["ask"] = t.ask;
        }
        out.push(tool);
    }
    out
}

fn wants_card(ask: &Value, args: &Value) -> bool {
    *ask == true || ask.as_array().is_some_and(|a| a.contains(&args["action"]))
}

// ---------- doing it ----------
#[derive(Default)]
struct Done {
    said: String,
    result: Value,
    title: String,
    rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    stamp: String,
}

fn done(said: impl Into<String>, result: Value) -> Done {
    Done { said: said.into(), result, ..Done::default() }
}

fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

/// A text of the screen whose variables came as data: money and dates are written out.
fn say(x: &Cx, key: &str, vars: &Value) -> String {
    let written: Vec<(&str, String)> = vars
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, v)| {
            let raw = v.as_str().map_or_else(|| v.to_string(), String::from);
            let money = matches!(k.as_str(), "n" | "amount" | "total" | "balance") && v.is_string();
            (k.as_str(), vars["currency"].as_str().filter(|_| money).map_or(raw.clone(), |c| fmt::money(&x.env.lang, c, &raw)))
        })
        .collect();
    x.t(key, &written)
}

/// The answer of a screen's method, with what stopped it as an error.
fn passed(x: &Cx, out: Value) -> Rpc {
    if out["ok"] != false {
        return Ok(out);
    }
    if let Some(made) = out["already"].as_i64() {
        return Err(tell(format!("This quote already became an invoice, id {made}. Nothing was saved.")));
    }
    if out["draft"] == true {
        return Err(tell("The invoice is a draft. Mark it as sent first."));
    }
    let conflict = &out["conflict"];
    if conflict.is_object() {
        return Err(tell(if conflict["gone"] == true { "It is gone. Nothing was saved." } else { "It changed since `rev`. Read it again with get or find and use the new `rev`. Nothing was saved." }));
    }
    let why: Vec<String> = out["problems"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| {
            let (field, text) = (s(p, "field"), say(x, &s(p, "key"), &p["vars"]));
            if field.is_empty() { text } else { format!("{field}: {text}") }
        })
        .collect();
    Err(tell(format!("Nothing was saved. {}", why.join(" "))))
}

/// Only the fields that were given. An amount that came as a number becomes decimal text; an id stays a number.
fn given(args: &Value, keys: &[&str]) -> Map<String, Value> {
    let value = |k: &str| if args[k].is_number() && !k.ends_with("_id") { json!(args[k].to_string()) } else { args[k].clone() };
    keys.iter().filter(|k| !args[**k].is_null()).map(|k| (k.to_string(), value(k))).collect()
}

fn needed(args: &Value, k: &str) -> Out<i64> {
    args[k].as_i64().ok_or_else(|| tell(format!("`{k}` is needed")))
}

fn listed(args: &Value) -> Out<Vec<i64>> {
    let ids = save::ids(args).unwrap_or_default();
    if ids.is_empty() || ids.len() > MOST { Err(tell(format!("`ids` must hold 1 to {MOST} ids"))) } else { Ok(ids) }
}

fn found(x: &Cx, id: i64) -> Out<docs::Row> {
    docs::row(x, id)?.ok_or_else(|| tell(format!("No document {id}.")))
}

fn money(x: &Cx, currency: &str, amount: &str) -> String {
    fmt::money(&x.env.lang, currency, amount)
}

/// The first few names, and how many more.
fn names(x: &Cx, all: &[String]) -> String {
    let mut lines: Vec<String> = all.iter().take(NAMED).cloned().collect();
    if all.len() > NAMED {
        lines.push(x.t("card.more", &[("n", (all.len() - NAMED).to_string())]));
    }
    lines.join("\n")
}

fn find(x: &Cx, args: &Value) -> Out<Done> {
    let (kind, q) = (s(args, "kind"), s(args, "query"));
    let (from, to) = (s(args, "from"), s(args, "to"));
    let within = |v: &Value| (from.is_empty() || s(v, "date") >= from) && (to.is_empty() || s(v, "date") <= to);
    let has = |v: &Value, keys: &[&str]| q.is_empty() || keys.iter().any(|k| v[*k].to_string().to_lowercase().contains(&q.to_lowercase()));
    let of = args["contact_id"].as_i64();
    let mut rows: Vec<Value> = match kind.as_str() {
        "quote" | "invoice" => {
            let args = json!({ "kind": kind, "filter": s(args, "state"), "q": q, "contact_id": of });
            docs::picked(x, &args)?.iter().map(|r| r.json(&x.today)).filter(within).collect()
        }
        "contact" => people::contacts(x)?.into_iter().filter(|c| of.is_none_or(|id| c["id"] == id) && has(c, &["name", "company", "emails", "phone"])).collect(),
        "item" => people::items(x)?.into_iter().filter(|i| has(i, &["name", "description"])).collect(),
        "tax" => people::taxes(x)?.into_iter().filter(|t| has(t, &["name"])).collect(),
        "payment" => pays::picked(x, &json!({ "q": q, "contact_id": of }))?.into_iter().filter(within).collect(),
        _ => return Err(tell("`kind` must be quote, invoice, contact, item, tax or payment")),
    };
    let count = rows.len();
    rows.truncate(MOST);
    Ok(done(format!("{count} found."), json!({ "rows": rows, "count": count })))
}

fn get(x: &Cx, args: &Value) -> Out<Done> {
    if let Some(id) = args["id"].as_i64() {
        let row = found(x, id)?;
        let mut doc = docs::get(x, id)?;
        doc["history"] = notes::history(x, &json!({ "doc_id": id }))?["rows"].take();
        return Ok(done(format!("{} for {}.", row.number, row.label()), doc));
    }
    let id = needed(args, "contact_id").map_err(|_| tell("Give `id` or `contact_id`"))?;
    if people::contact(x, id)?.is_none() {
        return Err(tell(format!("No customer {id}.")));
    }
    Ok(done("The customer.", people::contact_page(x, &json!({ "id": id }))?))
}

/// A line as the assistant gave it, as a line of the form.
fn line(x: &Cx, given_line: &Value) -> Rpc {
    let mut out = json!({ "kind": if given_line["header"] == true { "header" } else { "item" }, "item_id": null, "name": "", "description": "", "qty": "1", "unit": "", "rate": "0", "disc": "0", "disc_kind": "pct",
        "tax_id": null, "tax": null });
    if let Some(id) = given_line["item_id"].as_i64() {
        let item = people::item(x, id)?.ok_or_else(|| tell(format!("No saved item {id}.")))?;
        for k in ["name", "description", "unit", "rate", "tax_id"] {
            out[k] = item[k].clone();
        }
        out["item_id"] = json!(id);
    }
    for (k, v) in given(given_line, &["name", "description", "qty", "unit", "rate", "disc", "disc_kind"]) {
        out[k] = v;
    }
    if let Some(id) = given_line["tax_id"].as_i64() {
        if !people::taxes(x)?.iter().any(|t| t["id"] == id) {
            return Err(tell(format!("No tax {id}.")));
        }
        out["tax_id"] = json!(id);
    }
    Ok(out)
}

fn save_document(x: &Cx, args: &Value) -> Out<Done> {
    let action = s(args, "action");
    let editing = action.starts_with("edit_");
    let mut doc = match action.as_str() {
        "create" => {
            if !["quote", "invoice"].contains(&args["kind"].as_str().unwrap_or_default()) {
                return Err(tell("`kind` must be quote or invoice"));
            }
            docs::new(x, &json!({ "kind": args["kind"], "contact_id": args["contact_id"] }))?
        }
        "from_quote" => {
            let quote = found(x, needed(args, "id")?)?;
            if quote.kind != "quote" || quote.status == "declined" {
                return Err(tell("Only a quote that was not declined can become an invoice."));
            }
            docs::new(x, &json!({ "from_quote": quote.id }))?
        }
        "copy" => docs::new(x, &json!({ "copy_of": found(x, needed(args, "id")?)?.id }))?,
        "edit_draft" | "edit_sent" => {
            let row = found(x, needed(args, "id")?)?;
            if (row.status == "draft") != (action == "edit_draft") {
                return Err(tell(if row.status == "draft" { "This is a draft: use `edit_draft`." } else { "This is not a draft any more: use `edit_sent`, which asks the user." }));
            }
            let mut doc = docs::form(x, row.id)?.unwrap_or_default();
            doc["rev"] = json!(needed(args, "rev")?);
            doc
        }
        _ => return Err(tell("`action` must be create, from_quote, copy, edit_draft or edit_sent")),
    };
    let before = if editing { docs::row(x, doc["id"].as_i64().unwrap_or(0))? } else { None };
    let fields: Vec<String> = document_fields().keys().filter(|k| *k != "lines").cloned().collect();
    let keys: Vec<&str> = fields.iter().map(String::as_str).collect();
    let changes = given(args, &keys);
    for (k, v) in &changes {
        doc[k] = v.clone();
    }
    if let Some(id) = args["contact_id"].as_i64()
        && people::contact(x, id)?.is_none()
    {
        return Err(tell(format!("No customer {id}.")));
    }
    if changes.contains_key("number") {
        doc["auto_number"] = json!(false);
    }
    if doc["kind"] == "invoice" {
        let (date, terms) = (s(&doc, "date"), s(&doc, "terms"));
        if changes.contains_key("due") {
            if calc::due(&date, &terms).as_deref() != doc["due"].as_str() {
                doc["terms"] = json!("custom");
            }
        } else if let Some(due) = calc::due(&date, &terms) {
            doc["due"] = json!(due);
        }
    }
    if let Some(lines) = args["lines"].as_array() {
        doc["lines"] = lines.iter().map(|l| line(x, l)).collect::<Out<Vec<_>>>()?.into();
    }
    let saved = passed(x, save::save(x, &json!({ "doc": doc, "then": "keep" }))?)?;
    let id = saved["id"].as_i64().unwrap_or(0);
    let now = found(x, id)?;
    let result = docs::get(x, id)?;
    let total = now.money(now.total);
    let mut out = done(format!("{} saved. The total is {} {}.", now.number, total, now.currency), result);
    if let Some(old) = before {
        let was = old.money(old.total);
        out.title = x.t("card.edit_sent", &[]);
        out.rows = vec![
            (x.t("card.document", &[]), format!("{} {}", old.number, now.label())),
            (x.t("card.total_before", &[]), money(x, &old.currency, &was)),
            (x.t("card.total_after", &[]), money(x, &now.currency, &total)),
        ];
        let fields: Vec<&str> = changes.keys().map(String::as_str).chain(args["lines"].is_array().then_some("lines")).collect();
        let named = |k: &&str| x.t(&format!("card.field_{k}"), &[]);
        out.rows.push((x.t("card.changes", &[]), fields.iter().map(named).collect::<Vec<_>>().join(", ")));
        out.stamp = stamp(&(old.rev, was, old.promised(), total, now.currency));
    }
    Ok(out)
}

/// Saves a thing of its own table: what is there with the given fields over it.
fn save_thing(x: &Cx, args: &Value, what: &str) -> Out<Done> {
    let keys: &[&str] = match what {
        "contact" => &["name", "company", "emails", "phone", "billing", "shipping", "terms", "currency", "note"],
        "item" => &["name", "kind", "unit", "description", "rate", "tax_id"],
        _ => &["name", "rate", "parts"],
    };
    let mut thing = json!({});
    if let Some(id) = args["id"].as_i64() {
        let old = match what {
            "contact" => people::contact(x, id)?,
            "item" => people::item(x, id)?,
            _ => people::taxes(x)?.into_iter().find(|t| t["id"] == id),
        };
        thing = old.ok_or_else(|| tell(format!("No {what} {id}.")))?;
        thing["rev"] = json!(needed(args, "rev")?);
    }
    let changes = given(args, keys);
    if changes.is_empty() {
        return Err(tell("Nothing to save was given."));
    }
    for (k, v) in changes {
        thing[k] = v;
    }
    let out = match what {
        "contact" => people::save_contact(x, &json!({ "contact": thing }))?,
        "item" => people::save_item(x, &json!({ "item": thing }))?,
        _ => people::save_tax(x, &json!({ "tax": thing }))?,
    };
    let out = passed(x, out)?;
    let said = if out["same_name"] == true { "Saved. There is another customer of the same name." } else { "Saved." };
    Ok(done(said, out))
}

fn save_settings(x: &Cx, args: &Value) -> Out<Done> {
    let old = settings::load(x)?;
    let out = passed(x, settings::save(x, &json!({ "settings": args }))?)?;
    let new = &out["settings"];
    let mut rows = vec![];
    let mut fields = vec![];
    for part in ["me", "look", "currency", "numbers", "defaults", "notify"] {
        if part != "me" && old[part] != new[part] {
            fields.push(x.t(&format!("card.set_{part}"), &[]));
        }
    }
    let shown = |v: &Value| Some(s(v, "bank")).filter(|b| !b.is_empty()).unwrap_or_else(|| x.t("card.empty", &[]));
    if old["me"]["bank"] != new["me"]["bank"] {
        rows.push((x.t("card.bank_before", &[]), shown(&old["me"])));
        rows.push((x.t("card.bank_after", &[]), shown(&new["me"])));
    }
    for k in ["company", "name", "address", "email", "phone", "biz_no"] {
        if old["me"][k] != new["me"][k] {
            rows.push((x.t(&format!("card.me_{k}"), &[]), Some(s(&new["me"], k)).filter(|v| !v.is_empty()).unwrap_or_else(|| x.t("card.empty", &[]))));
        }
    }
    if !fields.is_empty() {
        rows.push((x.t("card.changes", &[]), fields.join(", ")));
    }
    if rows.is_empty() {
        return Err(tell("The settings are like that already."));
    }
    let mut result = out["settings"].clone();
    result["me"]["logo"] = json!(!s(&old["me"], "logo").is_empty());
    Ok(Done { title: x.t("card.save_settings", &[]), rows, stamp: stamp(&old.to_string()), ..done("Settings saved.", result) })
}

fn mark(x: &Cx, args: &Value) -> Out<Done> {
    let ids = listed(args)?;
    let action = s(args, "action");
    let out = match action.as_str() {
        "sent" | "accepted" | "declined" | "not_answered" => {
            let to = if action == "not_answered" { "back" } else { &action };
            let out = save::mark(x, &json!({ "ids": ids, "to": to }))?;
            let left: Vec<Value> = out["skipped"].as_array().into_iter().flatten().map(|v| json!({ "id": v["id"], "number": v["number"], "why": x.t(&s(v, "key"), &[]) })).collect();
            json!({ "done": out["done"], "left_as_they_were": left })
        }
        "hide_contact" | "show_contact" => people::hide_contacts(x, &json!({ "ids": ids, "hidden": action == "hide_contact" }))?,
        "reminded" | "expected" => {
            for id in &ids {
                let row = found(x, *id)?;
                if !row.unpaid(&x.today) {
                    return Err(tell(format!("{} is not an invoice with money still to come.", row.number)));
                }
                if action == "reminded" {
                    save::reminded(x, &json!({ "id": id }))?;
                } else {
                    passed(x, save::expect(x, &json!({ "id": id, "date": s(args, "date"), "note": s(args, "note"), "quiet": args["quiet"] }))?)?;
                }
            }
            json!({ "done": ids.len() })
        }
        _ => return Err(tell("`action` must be sent, accepted, declined, not_answered, reminded, expected, hide_contact or show_contact")),
    };
    Ok(done(format!("{} changed.", out["done"]), out))
}

fn record_payments(x: &Cx, args: &Value) -> Out<Done> {
    let asked = args["payments"].as_array().cloned().unwrap_or_default();
    if asked.is_empty() || asked.len() > PAYMENTS {
        return Err(tell(format!("`payments` must hold 1 to {PAYMENTS} payments")));
    }
    let (mut lines, mut marks, mut made) = (vec![], vec![], vec![]);
    for p in &asked {
        let old = match p["id"].as_i64() {
            Some(id) => Some(pays::rows(x, "p.id = ?1", [id])?.pop().ok_or_else(|| tell(format!("No payment {id}.")))?),
            None => None,
        };
        let mut payment = old.clone().unwrap_or_else(|| json!({ "date": x.today, "method": "transfer", "fee": "0" }));
        if old.is_some() {
            payment["rev"] = json!(needed(p, "rev")?);
        }
        for (k, v) in given(p, &["amount", "date", "method", "ref", "fee", "note"]) {
            payment[k] = v;
        }
        if let Some(id) = p["doc_id"].as_i64() {
            payment["doc_id"] = json!(id);
        }
        let row = found(x, needed(&payment, "doc_id")?)?;
        marks.push(format!("{} {} {} {}", row.id, row.status, row.room(), old.map(|o| o.to_string()).unwrap_or_default()));
        let out = pays::save(x, &json!({ "payment": payment }))?;
        let saved = passed(x, out).map_err(|e| tell(format!("{}: {}", row.number, e.1)))?;
        let kept = pays::rows(x, "p.id = ?1", [saved["id"].as_i64()])?.pop().unwrap_or_default();
        lines.push(format!("{} {}  {}  {}", row.number, row.label(), money(x, &row.currency, &s(&kept, "amount")), fmt::date(&x.env.lang, &s(&kept, "date"))));
        let now = found(x, row.id)?;
        made.push(json!({ "id": kept["id"], "doc_id": row.id, "number": row.number, "amount": kept["amount"], "state": now.state(&x.today), "balance": now.money(now.left(&x.today)) }));
    }
    let rows = vec![(x.t("card.count", &[]), lines.len().to_string()), (x.t("card.payments", &[]), lines.join("\n"))];
    Ok(Done { title: x.t("card.record_payments", &[]), rows, stamp: stamp(&marks), ..done(format!("{} payments written down.", made.len()), json!({ "payments": made })) })
}

fn remove(x: &Cx, args: &Value) -> Out<Done> {
    let what = s(args, "what");
    let ids = listed(args)?;
    let mut shown = vec![];
    for id in &ids {
        let gone = || tell(format!("No {what} {id}. Nothing was removed."));
        let one = |sql: &str| -> Out<String> { crate::db::one(x.c, sql, [id], |r| r.get(0))?.ok_or_else(gone) };
        shown.push(match what.as_str() {
            "document" => {
                let row = found(x, *id)?;
                format!("{} {}  {}", row.number, row.label(), money(x, &row.currency, &row.money(row.total)))
            }
            "payment" => {
                let p = pays::rows(x, "p.id = ?1", [id])?.pop().ok_or_else(gone)?;
                format!("{} {}  {}  {}", s(&p, "number"), s(&p, "contact"), money(x, &s(&p, "currency"), &s(&p, "amount")), fmt::date(&x.env.lang, &s(&p, "date")))
            }
            "contact" => people::contact(x, *id)?.map(|c| label(&s(&c, "name"), &s(&c, "company")).to_string()).ok_or_else(gone)?,
            "item" => one("SELECT name FROM items WHERE id = ?1")?,
            "tax" => one("SELECT name FROM taxes WHERE id = ?1")?,
            "note" => one("SELECT text FROM history WHERE id = ?1 AND key = ''")?.chars().take(80).collect(),
            "file" => one("SELECT name FROM files WHERE id = ?1")?,
            _ => return Err(tell("`what` must be document, payment, contact, item, tax, note or file")),
        });
    }
    let each = |f: fn(&Cx, &Value) -> Rpc| -> Rpc {
        ids.iter().try_for_each(|id| f(x, &json!({ "id": id })).map(|_| ()))?;
        Ok(Value::Null)
    };
    let all = json!({ "ids": ids });
    let out = match what.as_str() {
        "document" => save::delete(x, &all)?,
        "payment" => pays::delete(x, &all)?,
        "contact" => people::delete_contacts(x, &all)?,
        "item" => people::delete_items(x, &all)?,
        "tax" => each(people::delete_tax)?,
        "note" => each(notes::delete_note)?,
        _ => each(notes::remove_file)?,
    };
    if let Some(kept) = out["skipped"].as_array().and_then(|k| k.first()) {
        return Err(tell(format!("{}: {} Nothing was removed.", s(kept, "number"), x.t(&s(kept, "key"), &[]))));
    }
    let rows = vec![(x.t("card.what", &[]), x.t(&format!("card.kind_{what}"), &[])), (x.t("card.count", &[]), ids.len().to_string()), (x.t("card.which", &[]), names(x, &shown))];
    Ok(Done { title: x.t("card.remove", &[]), rows, stamp: stamp(&(ids.clone(), shown)), ..done(format!("{} removed.", ids.len()), json!({ "removed": ids })) })
}

fn close_invoice(x: &Cx, args: &Value) -> Out<Done> {
    let row = found(x, needed(args, "id")?)?;
    let action = s(args, "action");
    let open = row.money(if row.writeoff > 0 { row.writeoff } else { row.left(&x.today) });
    let (key, out) = match action.as_str() {
        "void" => ("card.void", save::void(x, args)?),
        "write_off" => ("card.write_off", save::write_off(x, args)?),
        "undo_write_off" => ("card.undo_write_off", save::unwrite_off(x, args)?),
        "undo_void" if row.status == "void" => ("card.undo_void", save::mark(x, &json!({ "ids": [row.id], "to": "unvoid" }))?),
        "undo_void" => return Err(tell("It is not void.")),
        _ => return Err(tell("`action` must be void, write_off, undo_void or undo_write_off")),
    };
    passed(x, out)?;
    let mut rows = vec![(x.t("card.document", &[]), format!("{} {}", row.number, row.label())), (x.t("card.total", &[]), money(x, &row.currency, &row.money(row.total)))];
    if action.ends_with("write_off") {
        rows.push((x.t("card.written_off", &[]), money(x, &row.currency, &open)));
    }
    if !action.starts_with("undo") {
        rows.push((x.t("card.reason", &[]), s(args, "reason")));
    }
    let state = found(x, row.id)?.state(&x.today);
    Ok(Done { title: x.t(key, &[]), rows, stamp: stamp(&(row.rev, row.status, row.total, open)), ..done(format!("{} is now {state}.", row.number), json!({ "id": row.id, "state": state })) })
}

fn use_sample(x: &Cx, args: &Value) -> Out<Done> {
    if args["action"] == "load" {
        let there = sample::there(x)?;
        sample::load(x)?;
        return Ok(done(if there { "The sample is there already." } else { "Sample added. All of it is made up." }, json!({ "added": !there })));
    }
    if args["action"] != "clear" {
        return Err(tell("`action` must be load or clear"));
    }
    let counts = sample::counts(x)?;
    if counts.iter().sum::<i64>() == 0 {
        return Err(tell("There is no sample to remove."));
    }
    sample::clear(x)?;
    let rows = ["card.kind_document", "card.kind_payment", "card.kind_contact"].iter().zip(&counts).map(|(k, n)| (x.t(k, &[]), n.to_string())).collect();
    Ok(Done { title: x.t("card.clear_sample", &[]), rows, stamp: stamp(&counts), ..done("Sample removed.", json!({ "removed": counts.iter().sum::<i64>() })) })
}

fn add_note(x: &Cx, args: &Value) -> Out<Done> {
    let args = json!({ "doc_id": args["id"], "contact_id": args["contact_id"], "text": args["text"] });
    notes::add_note(x, &args).map_err(|e| tell(x.t(&e.1, &[])))?;
    Ok(done("Note added.", json!({})))
}

fn act(x: &Cx, tool: &str, args: &Value) -> Out<Done> {
    let count = |v: &Value| v["rows"].as_array().map_or(0, Vec::len);
    match tool {
        "find" => find(x, args),
        "get" => get(x, args),
        "unpaid" => Ok(done("Money still to come in.", report::unpaid(x, args)?)),
        "statement" => Ok(done("The statement.", report::statement(x, args)?)),
        "money_due" => pays::due(x).map(|v| done(format!("{} invoices still to be paid.", count(&v)), v)),
        "money_received" => match pays::received(x, args) {
            Err(e) if e.1 == "bad.date" => Err(tell("`month` must be YYYY-MM")),
            out => out.map(|v| done(format!("{} payments in {}.", count(&v), s(&v, "month")), v)),
        },
        "save_document" => save_document(x, args),
        "save_contact" => save_thing(x, args, "contact"),
        "save_item" => save_thing(x, args, "item"),
        "save_tax" => save_thing(x, args, "tax"),
        "save_settings" => save_settings(x, args),
        "mark" => mark(x, args),
        "record_payments" => record_payments(x, args),
        "add_note" => add_note(x, args),
        "remove" => remove(x, args),
        "close_invoice" => close_invoice(x, args),
        "sample" => use_sample(x, args),
        _ => Err(tell(format!("unknown tool: {tool}"))),
    }
}

fn write_message(app: &App, args: &Value) -> Rpc {
    let args_for = json!({ "doc_id": args["id"], "statement": args["statement"], "use": args["use"], "ask": args["ask"], "tone": args["tone"] });
    if args["use"] == "statement" && !args["statement"].is_object() {
        return Err(tell("`statement` is needed"));
    }
    let mut out = app.look(|x| ask::message(x, &args_for))?;
    if !s(args, "ask").is_empty() || !s(args, "tone").is_empty() {
        let mut with = args_for.clone();
        with["subject"] = out["subject"].clone();
        with["body"] = out["body"].clone();
        let written = ask::write(app, &with)?;
        for k in ["subject", "body", "by"] {
            out[k] = written[k].clone();
        }
    }
    Ok(json!({ "summary": "Written, not sent.", "result": out }))
}

fn make_file(app: &App, args: &Value, outside: bool) -> Rpc {
    let made = app.look(|x| {
        if args["format"] == "pdf" {
            if !args["statement"].is_object() {
                for id in listed(args)? {
                    found(x, id)?;
                }
            }
            return prints::pdf(x, args);
        }
        if !["csv", "xlsx"].contains(&args["format"].as_str().unwrap_or_default()) {
            return Err(tell("`format` must be pdf, csv or xlsx"));
        }
        let mut list = args.clone();
        list["filter"] = args["state"].clone();
        list["q"] = args["query"].clone();
        prints::export(x, &list)
    })?;
    let n = made["names"].as_array().map_or(0, Vec::len);
    if outside {
        let data = app.env().data;
        let paths: Vec<String> = made["files"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|f| data.join(f).to_string_lossy().into()).collect();
        return Ok(json!({ "summary": format!("{n} files made."), "result": { "paths": paths } }));
    }
    Ok(json!({ "summary": format!("{n} files saved in Downloads."), "files": made["files"], "result": { "names": made["names"] } }))
}

/// Errors of the screen are keys of texts; an assistant gets the text.
fn plainly(app: &App, e: Fault) -> Fault {
    let (key, vars) = e.1.split_once(' ').unwrap_or((&e.1, "{}"));
    if !key.starts_with("error.") && !key.starts_with("bad.") {
        return e;
    }
    let vars: Value = serde_json::from_str(vars).unwrap_or_default();
    app.look(|x| Ok(tell(say(x, key, &vars)))).unwrap_or(e)
}

/// `card`: only to see what it would do. All of it is undone.
fn run(app: &App, name: &str, args: &Value, given: Option<&Value>, outside: bool, card: Option<&str>) -> Rpc {
    let tool = name.strip_prefix(PREFIX).unwrap_or_default();
    let declared = tools().into_iter().find(|t| t.name == tool).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
    match tool {
        "write_message" => return write_message(app, args),
        "make_file" => return make_file(app, args, outside),
        _ => {}
    }
    let asks = wants_card(&declared.ask, args);
    if asks && outside {
        return Err(tell("This works only in a conversation inside the app, where the user can approve it."));
    }
    app.begin()?;
    let mut env = app.env();
    if let Some(lang) = card {
        env.lang = lang.into();
    }
    let mut c = app.db()?;
    if declared.reads {
        let made = act(&app.cx(&c, &env, true), tool, args)?;
        return Ok(json!({ "summary": made.said, "result": made.result }));
    }
    let tx = c.transaction()?;
    let made = act(&app.cx(&tx, &env, true), tool, args)?;
    if card.is_some() {
        let rows: Vec<Value> = made.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        return Ok(json!({ "title": made.title, "rows": rows, "stamp": made.stamp }));
    }
    if asks && given != Some(&json!(made.stamp)) {
        return Err(tell(if given.is_some() {
            "What this would change is not what the user approved any more, so nothing was done. Call it again to show a new card."
        } else {
            "This needs the user's approval on a card in the app. Nothing was done."
        }));
    }
    crate::db::bump(&tx)?;
    tx.commit()?;
    Ok(json!({ "summary": made.said, "result": made.result }))
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    let out = run(app, name, args, stamp, outside, None).map_err(|e| plainly(app, e))?;
    if name.ends_with("_remove") || name.ends_with("_sample") {
        app.look(notes::sweep_files)?;
    }
    Ok(out)
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    run(app, name, args, None, false, Some(lang)).map_err(|e| plainly(app, e))
}

