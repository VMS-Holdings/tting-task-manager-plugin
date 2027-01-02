//! What an assistant can do here: for each kind of thing a tool that reads it and one that changes it, and what each of them takes.
use crate::acts::{self, Done, found, listed, say};
use crate::answers;
use crate::app::{App, Cx};
use crate::calc;
use crate::rpc::{Fault, Out, Rpc, s};
use crate::shape::{self, schema, tell, ticks};
use crate::{ask, notes, pays, prints};
use serde_json::{Map, Value, json};

const DOCUMENTS: &str = "quotes_invoices_documents";
const CONTACTS: &str = "quotes_invoices_contacts";
const ITEMS: &str = "quotes_invoices_items";
const TAXES: &str = "quotes_invoices_taxes";
const PAYMENTS: &str = "quotes_invoices_payments";
const NOTES: &str = "quotes_invoices_notes";
const ALL_SETTINGS: &str = "quotes_invoices_settings";
const UNPAID: &str = "quotes_invoices_unpaid";
const STATEMENT: &str = "quotes_invoices_statement";
const MONEY_DUE: &str = "quotes_invoices_money_due";
const MONEY_RECEIVED: &str = "quotes_invoices_money_received";
const MESSAGE: &str = "quotes_invoices_write_message";
const FILE: &str = "quotes_invoices_make_file";
pub const DOCUMENT: &str = "quotes_invoices_edit_document";
pub const CONTACT: &str = "quotes_invoices_edit_contact";
pub const ITEM: &str = "quotes_invoices_edit_item";
pub const TAX: &str = "quotes_invoices_edit_tax";
pub const PAYMENT: &str = "quotes_invoices_edit_payment";
pub const NOTE: &str = "quotes_invoices_edit_note";
pub const SETTINGS: &str = "quotes_invoices_edit_settings";
pub const SAMPLE: &str = "quotes_invoices_sample";

/// The tools other plugins may call by name. They only read.
pub const GIVES: [&str; 2] = [MONEY_DUE, MONEY_RECEIVED];
/// Things in one call, and rows in one answer.
pub const MOST: usize = 100;
const AT_ONCE: usize = 50;

struct Act {
    name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    /// The user approves it on a card.
    asks: bool,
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

/// A tool that changes one kind of thing.
struct Edit {
    name: &'static str,
    does: &'static str,
    props: fn() -> Value,
    acts: &'static [Act],
}

/// The fields of a document besides its lines.
pub const WRITTEN: [&str; 15] =
    ["contact_id", "number", "ref", "date", "due", "terms", "currency", "inclusive", "disc", "disc_kind", "shipping", "adjust_name", "adjust", "note", "conditions"];
const FIELDS: &[&str] =
    &["contact_id", "number", "ref", "date", "due", "terms", "currency", "inclusive", "lines", "disc", "disc_kind", "shipping", "adjust_name", "adjust", "note", "conditions"];
const NEW_FIELDS: &[&str] = &["number", "ref", "date", "due", "terms", "currency", "inclusive", "disc", "disc_kind", "shipping", "adjust_name", "adjust", "note", "conditions"];
const CONTACT_FIELDS: &[&str] = &["name", "company", "emails", "phone", "billing", "shipping", "terms", "currency", "note"];

static EDITS: [Edit; 8] = [
    Edit { name: DOCUMENT, does: "Changes quotes and invoices. The code adds up the money: do not work out totals yourself. A new one is a draft until it is marked as sent.", props: document, acts: &[
        act("create", "Writes a new draft.", &["kind", "contact_id", "lines"], NEW_FIELDS, &["doc.new", "doc.save"]),
        act("from_quote", "Makes the invoice of the quote `id`. There can be only one.", &["id"], FIELDS, &["doc.new", "doc.save"]),
        act("copy", "Writes a new draft like the document `id`, dated today.", &["id"], FIELDS, &["doc.new", "doc.save"]),
        act("edit_draft", "Changes a draft. Fields left out stay as they are.", &["id", "rev"], FIELDS, &["doc.edit", "doc.save"]),
        asks(act("edit_sent", "The same for a document that is not a draft any more.", &["id", "rev"], FIELDS, &["doc.save_sent"])),
        act("sent", "Marks drafts that went to the customer. The plugin sends nothing itself.", &["ids"], &[], &["doc.mark"]),
        act("accepted", "Marks quotes the customer accepted.", &["ids"], &[], &["doc.mark"]),
        act("declined", "Marks quotes the customer declined.", &["ids"], &[], &["doc.mark"]),
        act("not_answered", "Takes that answer back.", &["ids"], &[], &["doc.mark"]),
        act("undo", "Takes back the last `sent`, `accepted`, `declined` or `not_answered`, while nothing else happened to those documents.", &["key"], &[], &["undo"]),
        act("reminded", "Notes that a reminder for invoices went out.", &["ids"], &[], &["doc.reminded"]),
        act("expected", "Notes the day the user expects the money of invoices.", &["ids", "date"], &["note", "quiet"], &["doc.expect"]),
        asks(act("void", "Ends an invoice that was a mistake and keeps its number. Not possible once something was paid.", &["id", "reason"], &[], &["doc.void"])),
        asks(act("undo_void", "Makes a void invoice a draft again.", &["id"], &[], &["doc.mark"])),
        asks(act("write_off", "Ends an invoice whose rest will not come.", &["id", "reason"], &["date"], &["doc.writeoff"])),
        asks(act("undo_write_off", "Opens the rest of an invoice again.", &["id"], &[], &["doc.unwriteoff"])),
        asks(act("remove_files", "Removes files attached to a document for good. `ids` are of the files, from `files` of the document.", &["ids"], &[], &["file.remove"])),
        asks(act("delete", "Removes documents for good. One with payments cannot go before they do; if one of them cannot go, none does.", &["ids"], &[], &["doc.delete"])),
    ] },
    Edit { name: CONTACT, does: "Changes the customers. A name or a company is needed. Look with quotes_invoices_contacts first, so that nobody is added twice.", props: contact, acts: &[
        act("add", "Adds a customer.", &[], CONTACT_FIELDS, &["contact.save"]),
        act("update", "Changes a customer. Fields left out stay as they are.", &["id", "rev"], CONTACT_FIELDS, &["contact.save"]),
        act("hide", "Customers that are not picked for new documents any more.", &["ids"], &[], &["contact.hide"]),
        act("show", "Lets them be picked again.", &["ids"], &[], &["contact.hide"]),
        asks(act("delete", "Removes customers for good. One with documents cannot go: hide them.", &["ids"], &[], &["contact.delete"])),
    ] },
    Edit { name: ITEM, does: "Changes the saved items, which the user sells and picks again for new lines.", props: item, acts: &[
        act("add", "Adds an item.", &["name"], &["kind", "unit", "description", "rate", "tax_id"], &["item.save"]),
        act("update", "Changes an item. Fields left out stay as they are, and so do lines already written.", &["id", "rev"], &["name", "kind", "unit", "description", "rate", "tax_id"], &["item.save"]),
        asks(act("delete", "Removes items for good. Lines keep what they say.", &["ids"], &[], &["item.delete"])),
    ] },
    Edit { name: TAX, does: "Changes the taxes a line can have. Lines already saved keep the tax they had.", props: tax, acts: &[
        act("add", "Adds a tax with a `rate`, or a group with `parts`.", &["name"], &["rate", "parts"], &["tax.save"]),
        act("update", "Changes a tax. Fields left out stay as they are.", &["id", "rev"], &["name", "rate", "parts"], &["tax.save"]),
        asks(act("delete", "Removes taxes for good, and the groups they are in.", &["ids"], &[], &["tax.delete"])),
    ] },
    Edit { name: PAYMENT, does: "Changes the payments received for invoices. They cannot be more than what is still open, and a draft has to be marked as sent first.", props: payment, acts: &[
        asks(act("add", "Writes down 1 to 50 payments, all or none.", &["payments"], &[], &["payment.save", "bank.save"])),
        asks(act("update", "Changes one payment. Fields left out stay as they are.", &["id", "rev"], &["doc_id", "amount", "date", "method", "ref", "fee", "note"], &["payment.save"])),
        asks(act("delete", "Removes payments for good. What they paid is open again.", &["ids"], &[], &["payment.delete"])),
    ] },
    Edit { name: NOTE, does: "Changes the notes the user keeps with a document or a customer. Only the user sees them.", props: note, acts: &[
        act("add", "Leaves a note with one document or one customer.", &["text"], &["doc_id", "contact_id"], &["note.add"]),
        asks(act("delete", "Removes notes for good. The record of what happened stays.", &["ids"], &[], &["note.delete"])),
    ] },
    Edit { name: SETTINGS, does: "Changes what the user sets once.", props: settings, acts: &[asks(act(
        "update",
        "Changes the user's own details, the look of the paper, numbers, what a new document starts with, and the daily notice of late invoices. Fields left out stay as they are.",
        &[],
        &["me", "look", "currency", "numbers", "defaults", "methods", "notify", "mail", "ask_draft_payment", "simple"],
        &["settings.save"],
    ))] },
    Edit { name: SAMPLE, does: "Made-up customers, quotes and invoices to look around with.", props: || json!({}), acts: &[
        act("load", "Adds them.", &[], &[], &["sample.load"]),
        asks(act("clear", "Removes them, with every payment written down on them. The user's own stay.", &[], &[], &["sample.clear"])),
    ] },
];

/// Methods of the screen no tool does the work of.
const LEFT_OUT: [(&str, &str); 14] = [
    ("rev", "The screen and the widgets ask it every few seconds to see whether something changed."),
    ("calc", "Adds up the form while a person writes it. quotes_invoices_edit_document answers with the same totals."),
    ("due", "Works out the due day while a person writes the form. quotes_invoices_edit_document does it when it saves `terms`."),
    ("doc.paper", "Draws the pages on the screen. What they say is in quotes_invoices_documents, and quotes_invoices_make_file makes them as a PDF."),
    ("print", "Opens the PDF in the browser of the person, who prints it there. quotes_invoices_make_file makes the same PDF."),
    ("draft.keep", "Puts the form a person is writing aside every two seconds, so that a closed app loses nothing."),
    ("draft.drop", "Forgets that form when the person has saved it or left it."),
    ("file.add", "Takes the bytes of a file the person picks on the screen. The assistant has no such file to hand over."),
    ("care.hide", "Puts a line of the first screen away until tomorrow. `expected` with `quiet` keeps an invoice out of it for longer."),
    ("care.think", "Has a model put the lines of the first screen in order. quotes_invoices_unpaid gives the lines and the facts."),
    ("ai.read", "Has a model turn a pasted text into a form. The assistant reads the text itself and calls quotes_invoices_edit_document."),
    ("ai.describe", "Has a model word one line of the form. The assistant words it itself."),
    ("ai.message", "Has a model reword a message on the screen, from the words that stand there. quotes_invoices_write_message writes one."),
    ("bank.read", "Finds the invoices for the lines of a bank statement the person pasted. The assistant compares them with the open invoices itself."),
];

const DOCUMENT_TABLES: &[&str] = &[DOCUMENT, SAMPLE];
/// Every table: the tools that read it, the ones that change it, and why something is missing.
const DATA: [(&str, &[&str], &[&str], &str); 11] = [
    ("settings", &[ALL_SETTINGS], &[SETTINGS], "The picture of the logo is only told to be there. The rest that is kept here is the plugin's own: the app's language and settings, a counter, and the lines of the first screen."),
    ("taxes", &[TAXES], &[TAX], ""),
    ("contacts", &[CONTACTS], &[CONTACT, SAMPLE], ""),
    ("items", &[ITEMS], &[ITEM, SAMPLE], ""),
    ("docs", &[DOCUMENTS, UNPAID, STATEMENT, MONEY_DUE], DOCUMENT_TABLES, ""),
    ("lines", &[DOCUMENTS], DOCUMENT_TABLES, ""),
    ("payments", &[PAYMENTS, DOCUMENTS, MONEY_RECEIVED], &[PAYMENT, SAMPLE], ""),
    ("files", &[DOCUMENTS, FILE], &[DOCUMENT], ""),
    ("history", &[NOTES, DOCUMENTS, CONTACTS], &[NOTE, DOCUMENT, CONTACT, PAYMENT, SAMPLE], ""),
    ("drafts", &[DOCUMENTS], &[], "What the person is writing and has not saved. The form on the screen is where it changes; the assistant writes a document of its own."),
    ("undo", &[], &[DOCUMENT], "The key of an undo, which the answer to a changed status gives, and which fields the last versions changed, to tell two people who write at once apart."),
];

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

fn amount(about: &str) -> Value {
    json!({ "type": ["string", "number"], "description": about })
}

fn ids(about: &str) -> Value {
    json!({ "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": MOST, "description": about })
}

fn skip() -> Value {
    json!({ "type": "integer", "minimum": 0, "description": "How many of them you have already." })
}

fn either_tax(about: &str) -> Value {
    json!({ "type": ["integer", "null"], "description": about })
}

const TERMS: &str = "When it is to be paid: at once, some days after the date, or at the end of this or the next month.";
const MONEY: &str = "Decimal text such as \"1200000\" or \"199.99\", no commas or currency signs.";
const STATES: [&str; 14] = ["all", "draft", "sent", "accepted", "declined", "invoiced", "expired", "unpaid", "due_today", "overdue", "partial", "paid", "written_off", "void"];

fn statement_props() -> Value {
    json!({ "contact_id": id("Of a customer, from quotes_invoices_contacts."), "from": text("First day, YYYY-MM-DD."), "to": text("Last day, YYYY-MM-DD."), "currency": text("ISO code. Without it, the one used most likely.") })
}

fn statement_of() -> Value {
    schema(statement_props(), &["contact_id", "from", "to"])
}

fn unpaid_props() -> Value {
    json!({ "as_of": text("As it was at the end of this day, YYYY-MM-DD. Today when left out."), "by": one_of(&["due", "date"], "Count the days from the day it was due, or from its date."),
        "span": { "type": "integer", "enum": [15, 30], "description": "How many days each step holds. 15 when left out." }, "currency": text("ISO code.") })
}

fn document() -> Value {
    let line = schema(
        json!({
            "header": on("True for a heading between lines, which has a `name` only."), "item_id": id("A saved item. What is left out is filled from it."), "name": text("What is sold, up to 200 characters."),
            "description": text("More about it."), "qty": amount("Decimal text, up to three decimals. 1 when left out."), "unit": text("Such as hour or page."), "rate": amount(MONEY),
            "disc": amount("A discount of this line: percent, or an amount with disc_kind amt."), "disc_kind": one_of(&["pct", "amt"], "How `disc` is meant."), "tax_id": either_tax("Of a tax, from quotes_invoices_taxes. Null for none."),
        }),
        &[],
    );
    json!({
        "kind": one_of(&["quote", "invoice"], "What to write."), "id": id("Of a document, from quotes_invoices_documents."),
        "rev": id("`rev` of the document as quotes_invoices_documents gave it. If it changed since, nothing is saved."), "ids": ids("Of documents."),
        "contact_id": id("The customer, from quotes_invoices_contacts."), "number": text("Left out, it gets the next number. Only write one the user asked for."),
        "ref": text("The customer's own order or reference number."), "date": text("YYYY-MM-DD, today when left out. For `expected` a day from tomorrow on, or empty to clear it. For `write_off` the day it is given up."),
        "due": text("An invoice: the day to pay by. A quote: the day it is valid until, may be empty. YYYY-MM-DD."), "terms": one_of(&calc::TERMS, &format!("Of an invoice. {TERMS} `custom` with a `due` of its own.")),
        "currency": text("ISO code. The customer's or the user's own when left out."), "inclusive": on("True when the rates already hold the tax."),
        "lines": { "type": "array", "items": line, "maxItems": calc::LINES, "description": "All lines, in order. In an edit they replace every line there is." },
        "disc": amount("A discount of the whole document."), "disc_kind": one_of(&["pct", "amt"], "How `disc` is meant."), "shipping": amount(MONEY), "adjust_name": text("Name of the adjustment line."),
        "adjust": amount("Added to the total, or taken off with a minus."), "note": text("Printed for the customer, up to 2,000 characters. For `expected` only the user sees it."), "conditions": text("Printed terms and conditions."),
        "quiet": on("No notices about these invoices until that day."), "key": text("`undo` of the answer to the change."), "reason": text("Up to 200 characters."),
    })
}

fn contact() -> Value {
    json!({
        "id": id("Of a customer, from quotes_invoices_contacts."), "rev": id("As quotes_invoices_contacts gave it."), "ids": ids("Of customers."), "name": text("The person."),
        "company": text("The company. It is shown before the name."), "emails": { "type": "array", "items": { "type": "string" }, "maxItems": 20, "description": "Where quotes and invoices go." }, "phone": text(""),
        "billing": text("Address printed on documents."), "shipping": text("Address for deliveries."), "terms": one_of(&calc::TERMS[..7], TERMS), "currency": text("ISO code."), "note": text("Only the user sees it."),
    })
}

fn item() -> Value {
    json!({
        "id": id("Of an item, from quotes_invoices_items."), "rev": id("As quotes_invoices_items gave it."), "ids": ids("Of items."), "name": text("Up to 200 characters."), "kind": one_of(&["service", "goods"], "What it is."),
        "unit": text("Such as hour or page."), "description": text("Printed below the name."), "rate": amount(MONEY), "tax_id": either_tax("Of a tax, from quotes_invoices_taxes. Null for none."),
    })
}

fn tax() -> Value {
    json!({
        "id": id("Of a tax, from quotes_invoices_taxes."), "rev": id("As quotes_invoices_taxes gave it."), "ids": ids("Of taxes."), "name": text("As it is printed."), "rate": amount("Percent, up to three decimals."),
        "parts": { "type": "array", "items": { "type": "integer" }, "maxItems": 5, "description": "Ids of the 2 to 5 taxes in a group, which are printed one by one. Its rate is their sum." },
    })
}

fn payment() -> Value {
    let one = json!({
        "doc_id": id("Of the invoice, from quotes_invoices_documents."), "amount": amount(MONEY), "date": text("YYYY-MM-DD. Today when left out. On a day to come it counts from that day."),
        "method": text("transfer, cash, check, card, or the user's own word."), "ref": text("Reference number."), "fee": amount("What a bank or service kept of the amount."), "note": text("Only the user sees it."),
    });
    let mut all = json!({
        "payments": { "type": "array", "minItems": 1, "maxItems": AT_ONCE, "items": schema(one.clone(), &["doc_id", "amount"]) },
        "id": id("Of a payment, from quotes_invoices_payments."), "rev": id("As quotes_invoices_payments gave it."), "ids": ids("Of payments."),
    });
    for (k, v) in one.as_object().into_iter().flatten() {
        all[k] = v.clone();
    }
    all
}

fn note() -> Value {
    json!({ "doc_id": id("Of a document."), "contact_id": id("Of a customer."), "text": text("Up to 1,000 characters."), "ids": ids("Of notes, from quotes_invoices_notes.") })
}

fn settings() -> Value {
    let me = json!({ "company": text(""), "name": text(""), "address": text(""), "email": text(""), "phone": text(""), "biz_no": text("Business registration number."), "bank": text("Where customers pay to, printed on invoices.") });
    let number = || schema(json!({ "auto": on("Give numbers by itself."), "prefix": text("Up to 10 characters."), "next": text("Digits, such as 000013.") }), &[]);
    let defaults = json!({ "terms": one_of(&calc::TERMS[..7], TERMS), "note_quote": text(""), "note_invoice": text(""), "conditions_quote": text(""), "conditions_invoice": text(""),
        "disc_after_tax": on("Take the discount of a whole document off after the tax."), "round_to": { "type": "integer", "enum": [0, 1, 10, 100, 1000], "description": "Round totals to this. 0: not at all." } });
    json!({
        "me": schema(me, &[]), "look": schema(json!({ "style": one_of(&["basic", "table", "compact"], "Layout of the paper."), "color": one_of(&["black", "orange", "blue", "green", "red"], "Color of the paper.") }), &[]),
        "currency": text("ISO code for new documents."), "numbers": schema(json!({ "quote": number(), "invoice": number() }), &[]), "defaults": schema(defaults, &[]),
        "methods": { "type": "array", "items": { "type": "string" }, "maxItems": 30, "description": "The user's own ways to be paid, besides transfer, cash, check and card. They replace the ones there are." },
        "notify": on("Tell the user once a day about late invoices."), "mail": one_of(&["gmail", "outlook"], "Where a message opens."),
        "ask_draft_payment": on("Ask before a payment marks a draft as sent."), "simple": on("Show only the fields of the form that are used."),
    })
}

impl Act {
    fn schema(&self, props: &Value) -> Value {
        let takes = self.needs.iter().chain(self.may);
        schema(Value::Object(takes.map(|k| (k.to_string(), props[*k].clone())).collect()), self.needs)
    }
}

impl Edit {
    /// `None` when nothing is left that needs no card. `outside`: for assistants outside the app, where no card can be shown.
    fn json(&self, outside: bool) -> Option<Value> {
        let acts: Vec<&Act> = self.acts.iter().filter(|a| !outside || !a.asks).collect();
        if acts.is_empty() {
            return None;
        }
        let line = |a: &&Act| {
            let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs {}.", ticks(a.needs)) };
            let may = if a.may.is_empty() { String::new() } else { format!(" May take {}.", ticks(a.may)) };
            format!("- `{}`: {}{needs}{may}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
        };
        let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
        let all = (self.props)();
        for a in &acts {
            props.extend(a.schema(&all)["properties"].as_object().cloned().unwrap_or_default());
        }
        let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
        let mut tool = json!({ "name": self.name, "description": format!("{}\n{}", self.does, acts.iter().map(line).collect::<Vec<_>>().join("\n")),
            "inputSchema": schema(Value::Object(props), &["action"]), "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() } });
        if !outside {
            tool["covers"] = json!(acts.iter().flat_map(|a| a.covers).collect::<Vec<_>>());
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
        let mut given = args.as_object().cloned().unwrap_or_default();
        given.remove("action");
        shape::fields(&act.schema(&(self.props)()), &given, name, "").map_err(|e| Fault(e.0, format!("{}. Nothing was done.", e.1)))?;
        Ok(act)
    }
}

/// What the app is told about the tools besides the list of them. A method that also does what needs no card is not asked about.
pub fn contract() -> Value {
    let acts = || EDITS.iter().flat_map(|e| e.acts);
    let free: Vec<&str> = acts().filter(|a| !a.asks).flat_map(|a| a.covers).copied().collect();
    let mut asks: Vec<&str> = acts().filter(|a| a.asks).flat_map(|a| a.covers).copied().filter(|m| !free.contains(m)).collect();
    asks.sort_unstable();
    asks.dedup();
    let data: Map<String, Value> = DATA.iter().map(|(table, reads, changes, why)| (table.to_string(), json!({ "reads": reads, "changes": changes, "why": why }))).collect();
    json!({ "asks": asks, "left_out": Map::from_iter(LEFT_OUT.map(|(m, why)| (m.to_string(), json!(why)))), "data": data })
}

/// A tool that changes nothing the plugin keeps.
struct Look {
    name: &'static str,
    about: String,
    props: Value,
    needs: &'static [&'static str],
    covers: &'static [&'static str],
}

fn looks() -> Vec<Look> {
    let look = |name, covers, needs, props: Value, about: &str| Look { name, about: about.to_string(), props, needs, covers };
    let mut unpaid = unpaid_props();
    let mut file = json!({
        "format": one_of(&["pdf", "csv", "xlsx", "attached"], "Kind of file."), "ids": ids("Of quotes and invoices."), "each": on("One PDF for each document."), "statement": statement_of(), "file_id": id("From `files` of a document."),
        "what": one_of(&["quote", "invoice", "payment", "aging_contact", "aging_invoice"], "Which list. `aging_…`: unpaid money by customer or by invoice."), "state": one_of(&STATES, "As in quotes_invoices_documents."),
        "contact_id": id("Only of this customer."), "query": text("As in the tool that reads that list."), "bucket": one_of(&["current", "b1", "b2", "b3", "b4"], "For `aging_invoice`: only this step of days late, as in quotes_invoices_unpaid."),
    });
    for (k, v) in unpaid.as_object_mut().into_iter().flatten() {
        file[k] = v.clone();
    }
    vec![
        look(
            DOCUMENTS,
            &["docs.list", "doc.get", "doc.edit", "payment.new", "home", "draft.get"],
            &[],
            json!({
                "id": id("One document with everything in it."), "kind": one_of(&["quote", "invoice"], "Both when left out."), "state": one_of(&STATES, "`unpaid` holds the late and the partly paid too."), "contact_id": id("Only of this customer."),
                "from": text("Dated on this day or later, YYYY-MM-DD."), "to": text("Dated on this day or earlier, YYYY-MM-DD."), "query": text("In numbers, names, companies, references and line names."), "skip": skip(),
                "unfinished": on("True: the quote and the invoice the user is writing on the screen and has not saved."),
            }),
            "Finds quotes and invoices, the newest first, at most 100; `more` tells how many come after them. Amounts are decimal text in the currency of each row. `state` is worked out for today, `balance` is what is still to be paid and `days` how many days late it is. With `id` alone: everything about one of them, with its lines, totals, payments, files, history, `rev`, and what can be done next.",
        ),
        look(
            CONTACTS,
            &["boot", "contact.get"],
            &[],
            json!({ "id": id("One customer with everything."), "currency": text("With `id`: the currency of the last six months, an ISO code."), "query": text("In names, companies, e-mail addresses and phone numbers."), "skip": skip() }),
            "Finds customers with their details and what they still owe, at most 100; `more` tells how many come after them. With `id`: also the last six months, every document and payment, and the notes.",
        ),
        look(
            ITEMS,
            &["boot", "past_rates"],
            &[],
            json!({ "query": text("In names and descriptions."), "skip": skip(), "charged_for": text("The name of a piece of work: gives what was charged for it before instead, the newest first."), "contact_id": id("With `charged_for`: this customer's first.") }),
            "Finds the saved items the user sells, at most 100, or what was charged for a piece of work before. The rate of an item is in the user's own currency.",
        ),
        look(TAXES, &["boot"], &[], json!({}), "The taxes a line can have, with their rate in percent. One with `parts` is a group of the taxes with those ids."),
        look(
            PAYMENTS,
            &["payments.list"],
            &[],
            json!({ "contact_id": id("Only of this customer."), "doc_id": id("Only of this invoice."), "from": text("Received on this day or later, YYYY-MM-DD."), "to": text("Received on this day or earlier."), "query": text("In the numbers of invoices, customers, references and notes."), "skip": skip() }),
            "Finds payments received, with their fee and method, the newest first, at most 100; `more` tells how many come after them. One that is `scheduled` is for a day to come.",
        ),
        look(
            NOTES,
            &["history"],
            &[],
            json!({ "doc_id": id("Of a document."), "contact_id": id("Of a customer, with those of all their documents."), "skip": skip() }),
            "The notes of the user and the record of what happened to a document or a customer, the newest first, at most 100. Give one of the two ids. Only a row with `note` true can be removed.",
        ),
        look(ALL_SETTINGS, &["boot"], &[], json!({}), "What the user has set: their own details, the look of the paper, how numbers go on, what a new document starts with, the daily notice, and whether made-up sample data is mixed in (`sample`)."),
        look(
            UNPAID,
            &["aging", "care.list", "glance", "home"],
            &[],
            unpaid,
            "Money still to come in: the total by how many days late it is, by customer and by invoice, the usual number of days until an invoice is paid, and whom to look after first. Currencies are never added together: one is shown and the others are listed.",
        ),
        look(STATEMENT, &["statement"], &["contact_id", "from", "to"], statement_props(), "A customer's statement for some days: what was open before, each invoice and payment, and what is open after."),
        look(
            MONEY_DUE,
            &[],
            &[],
            json!({}),
            "A plain list of the invoices that were sent and not paid in full, by the day they are due, without the sample: what another plugin puts on a calendar. `amount` is what is still to come in, a whole number in the smallest unit of `currency` (cents for USD, won for KRW). `name` is the customer, or the number of the invoice when there is none. To tell the user who owes what, with totals and days late, use quotes_invoices_unpaid.",
        ),
        look(
            MONEY_RECEIVED,
            &[],
            &["month"],
            json!({ "month": text("YYYY-MM.") }),
            "A plain list of the payments that came in during one month, until today, without the sample: what another plugin counts as income. `amount` is what was left after the fee, a whole number in the smallest unit of `currency` (cents for USD, won for KRW). To look up payments of a customer or an invoice, or with their fee and method, use quotes_invoices_payments.",
        ),
        look(
            MESSAGE,
            &["message"],
            &["use"],
            json!({ "id": id("Of the quote or invoice."), "statement": statement_of(), "use": one_of(&["quote", "invoice", "remind", "statement"], "What it is for."), "ask": text("What to say or how, in the user's words."),
                "tone": one_of(&["soft", "normal", "firm"], "How it sounds.") }),
            "Writes the subject and text to send with a quote, an invoice, a reminder or a statement, with the real numbers in it, and says who gets it. Nothing is sent. Without `ask` and `tone` it is the ready text.",
        ),
        look(
            FILE,
            &["pdf", "export", "file.save"],
            &["format"],
            file,
            "Makes files and puts them into the user's Downloads: PDFs of documents or of a statement, a list as CSV or XLSX, or a file that is attached to a document.\n- `pdf`: needs `ids` (in one file, or `each` in its own), or `statement`.\n- `csv`, `xlsx`: needs `what`. Quotes and invoices take `state`, `contact_id` and `query`; payments `contact_id` and `query`; `aging_…` takes `as_of`, `by`, `span` and `currency`, and by invoice `contact_id` and `bucket`.\n- `attached`: needs `file_id`.",
        ),
    ]
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let look = |l: Look| {
        let mut tool = json!({ "name": l.name, "description": l.about, "inputSchema": schema(l.props, l.needs), "annotations": { "readOnlyHint": true, "destructiveHint": false } });
        if !outside {
            tool["covers"] = json!(l.covers);
        }
        tool
    };
    looks().into_iter().map(look).chain(EDITS.iter().filter_map(|e| e.json(outside))).collect()
}

// ---------- calls ----------
fn read(x: &Cx, name: &str, args: &Value) -> Out<Done> {
    match name {
        DOCUMENTS => answers::documents(x, args),
        CONTACTS => answers::contacts(x, args),
        ITEMS => answers::items(x, args),
        TAXES => crate::people::taxes(x).map(|t| acts::done(format!("{} taxes.", t.len()), json!({ "rows": t }))),
        PAYMENTS => answers::payments(x, args),
        NOTES => answers::all_notes(x, args),
        ALL_SETTINGS => answers::all_settings(x),
        UNPAID => answers::unpaid(x, args),
        STATEMENT => answers::statement(x, args),
        MONEY_DUE => pays::due(x).map(|v| acts::done(format!("{} invoices still to be paid.", v["rows"].as_array().map_or(0, Vec::len)), v)),
        _ => answers::money_received(x, args),
    }
}

fn write_message(app: &App, args: &Value) -> Rpc {
    let of = &args["statement"];
    let about = s(args, "use");
    if (about == "statement") != of.is_object() || of.is_object() != args["id"].is_null() {
        return Err(tell("Give `statement` for the use `statement`, and `id` alone for the others"));
    }
    let args_for = json!({ "doc_id": args["id"], "statement": of, "use": about, "ask": args["ask"], "tone": args["tone"] });
    let mut out = app.look(|x| {
        if of.is_object() {
            answers::check_statement(x, of)?;
        } else {
            let row = found(x, acts::needed(args, "id")?)?;
            if row.kind != if about == "quote" { "quote" } else { "invoice" } {
                return Err(tell(format!("{} is {}.", row.number, if row.invoice() { "an invoice: use `invoice` or `remind`" } else { "a quote: use `quote`" })));
            }
            if about == "remind" && !row.unpaid(&x.today) {
                return Err(tell(format!("{} has no money still to come.", row.number)));
            }
        }
        ask::message(x, &args_for)
    })?;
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

/// What a file of this kind takes besides `format` and `what`.
fn file_takes(args: &Value) -> Out<&'static [&'static str]> {
    Ok(match (s(args, "format").as_str(), s(args, "what").as_str()) {
        ("attached", _) => &["file_id"],
        ("pdf", _) if args["statement"].is_object() => &["statement"],
        ("pdf", _) => &["ids", "each"],
        (_, "quote" | "invoice") => &["what", "state", "contact_id", "query"],
        (_, "payment") => &["what", "contact_id", "query"],
        (_, "aging_contact") => &["what", "as_of", "by", "span", "currency"],
        (_, "aging_invoice") => &["what", "as_of", "by", "span", "currency", "contact_id", "bucket"],
        _ => return Err(tell("`csv` and `xlsx` need `what`")),
    })
}

fn make_file(app: &App, args: &Value, outside: bool) -> Rpc {
    let takes = file_takes(args)?;
    if let Some(k) = args.as_object().into_iter().flatten().filter(|(_, v)| !v.is_null()).map(|(k, _)| k.as_str()).find(|k| *k != "format" && !takes.contains(k)) {
        return Err(tell(format!("This file does not take `{k}`. It takes: {}", ticks(takes))));
    }
    let format = s(args, "format");
    let made = app.look(|x| match format.as_str() {
        "attached" => notes::take_file(x, &json!({ "id": acts::needed(args, "file_id")? })),
        "pdf" => {
            if args["statement"].is_object() {
                answers::check_statement(x, &args["statement"])?;
            } else {
                for id in listed(args)? {
                    found(x, id)?;
                }
            }
            prints::pdf(x, args)
        }
        _ => {
            if s(args, "what").starts_with("aging") {
                answers::check_unpaid(x, args)?;
            }
            let mut list = args.clone();
            list["filter"] = args["state"].clone();
            list["q"] = args["query"].clone();
            prints::export(x, &list)
        }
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
    if let Some(look) = looks().into_iter().find(|l| l.name == name) {
        shape::fields(&schema(look.props, look.needs), &args.as_object().cloned().unwrap_or_default(), name, "")?;
        return match name {
            MESSAGE => write_message(app, args),
            FILE => make_file(app, args, outside),
            _ => {
                app.begin()?;
                let env = app.env();
                let made = read(&app.cx(&app.db()?, &env, true), name, args)?;
                Ok(json!({ "summary": made.said, "result": made.result }))
            }
        };
    }
    let edit = EDITS.iter().find(|e| e.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
    let act = edit.act_of(args)?;
    if act.asks && outside {
        return Err(tell("This works only in a conversation inside the app, where the user can approve it."));
    }
    app.begin()?;
    let mut env = app.env();
    if let Some(lang) = card {
        env.lang = lang.into();
    }
    let mut c = app.db()?;
    let tx = c.transaction()?;
    let made = acts::work(&app.cx(&tx, &env, true), name, act.name, args)?;
    if card.is_some() {
        let rows: Vec<Value> = made.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        return Ok(json!({ "title": made.title, "rows": rows, "stamp": made.stamp }));
    }
    if act.asks && given != Some(&json!(made.stamp)) {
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
    if [DOCUMENT, SAMPLE].contains(&name) {
        app.look(notes::sweep_files)?;
    }
    Ok(out)
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    run(app, name, args, None, false, Some(lang)).map_err(|e| plainly(app, e))
}
