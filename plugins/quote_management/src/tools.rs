//! What the assistant can do: the same data and rules as the screen, a tool that reads and one that changes for each kind of thing.
mod changes;
mod reads;
mod shape;
mod words;

#[cfg(test)]
pub use reads::month_on;

use plugin_kit::rpc::{Out, Rpc};
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::tools::{Act, Asked, Edit, Plan, Tool};
use plugin_kit::{App, Table};

pub const DOCS: [(&str, &str, &str); 3] = [
    ("quote", "quote_management_quotes", "quote_management_edit_quote"),
    ("delivery", "quote_management_deliveries", "quote_management_edit_delivery"),
    ("invoice", "quote_management_invoices", "quote_management_edit_invoice"),
];

fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn on(about: &str) -> Value {
    json!({ "type": "boolean", "description": about })
}

fn whole(about: &str) -> Value {
    json!({ "type": "integer", "description": about })
}

fn choice(about: &str, all: &[&str]) -> Value {
    json!({ "type": "string", "enum": all, "description": about })
}

fn either(about: &str) -> Value {
    json!({ "type": ["integer", "string"], "description": about })
}

fn list(about: &str, items: Value) -> Value {
    json!({ "type": "array", "items": items, "description": about })
}

fn object(about: &str, props: Value) -> Value {
    json!({ "type": "object", "properties": props, "description": about })
}

/// The properties of several lists together.
fn all(parts: &[Value]) -> Value {
    let mut out = Map::new();
    for part in parts {
        out.extend(part.as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.clone())));
    }
    Value::Object(out)
}

fn page() -> Value {
    json!({ "sort": text("Field to order by"), "desc": on("Last first"), "offset": whole("How many to pass over, 0 without it"), "limit": whole("1 to 100, 30 without it") })
}

const AMOUNT: &str = "in the usual unit of the company's currency, such as \"1200.50\"";

fn doc_reads(status: &str, more: Value) -> Value {
    all(&[
        json!({
            "id": either("One document with everything in it, by its id or number"), "q": text("Words in the number, reference or customer"), "status": list(status, json!({ "type": "string" })), "customer": either("Id or name"), "staff": either("Id or name of the person in charge"),
            "from": text("First day of the document, YYYY-MM-DD"), "to": text("Last day of the document"), "ref": text("Part of the reference"), "item": text("Part of the name of a thing in it"), "min": text(&format!("Smallest total, {AMOUNT}")), "max": text("Largest total"),
            "view": text("A saved view: `v` and its id, such as `v3`"),
        }),
        page(),
        more,
    ])
}

fn quote_reads() -> Value {
    doc_reads("Any of: draft, sent, accepted, declined, expired, invoiced", json!({ "due_from": text("First day it ends"), "due_to": text("Last day it ends") }))
}

fn delivery_reads() -> Value {
    doc_reads("Any of: draft, issued, invoiced, void", json!({ "not_invoiced_of": either("A customer, id or name: only the delivery notes that were issued and have no invoice yet") }))
}

fn invoice_reads() -> Value {
    doc_reads("Any of: draft, sent, partial, paid, overdue, written_off, void; or unpaid for all that were sent and still have money to come", json!({ "due_from": text("First day it is due"), "due_to": text("Last day it is due"), "order_no": text("Part of the purchase order number") }))
}

fn line_props() -> Value {
    json!({
        "name": text("What it is"), "item": either("A saved item, id or name: brings its detail, unit, price and tax. A `name` that is exactly a saved item's does the same"), "detail": text("More about it"), "qty": text("Quantity, 1 without it"), "unit": text("Such as pcs or hours"),
        "price": text(&format!("Price of one, {AMOUNT}. Without it the customer's price list or the saved item gives it")), "discount": text("On this line: \"5%\" or an amount"), "tax": either("Id or name of a tax, or \"none\". Without it the usual one"), "heading": on("Only `name`, as a heading above the lines that follow"),
    })
}

fn doc_props(kind: &str) -> Value {
    let mut out = json!({
        "customer": either("Id or name of a saved customer. Add a new one with quote_management_edit_customer first"), "date": text("YYYY-MM-DD, today without it"), "lines": list("Everything in it. In a change this replaces all lines", object("One line", line_props())),
        "number": text("Leave it out for the next number"), "ref": text("Reference"), "staff": either("Id or name of the person in charge, \"\" for none"), "price_list": either("Id or name, \"\" for none"), "tax_mode": choice("Whether prices are without or with tax", &["exclusive", "inclusive"]),
        "discount": text("On the whole document: \"10%\" or an amount"), "discount_when": choice("Whether it is taken off before or after tax", &["before", "after"]), "shipping": text("Shipping fee"), "adjust_name": text("Name of one more amount in the total"), "adjust": text("That amount, may be negative"),
        "tax": text("The tax of the whole document when it is to differ from the one worked out, \"\" to work it out again"), "bill_to": text("Billing address on this document only"), "ship_to": text("Delivery address on this document only"), "notes": text("Notes the customer reads"),
        "terms_text": text("Terms and conditions the customer reads"), "fields": json!({ "type": "object", "description": "The company's own fields by name", "additionalProperties": { "type": "string" } }),
    });
    match kind {
        "quote" => out["expires"] = text("Last day it holds, YYYY-MM-DD, \"\" for none"),
        "delivery" => out["from"] = either("Id or number of the quote or invoice it is made from: everything is taken over, what you send replaces it"),
        _ => {
            out["due"] = text("Day it is to be paid, YYYY-MM-DD");
            out["terms"] = choice("Instead of `due`: on receipt, days after the date, or the end of this or the next month", &["now", "15", "30", "45", "60", "month_end", "next_month_end"]);
            out["order_no"] = text("The customer's purchase order number");
            out["from"] = list("Ids or numbers of one quote, or of delivery notes of one customer, it is made from: everything is taken over, what you send replaces it", either("Id or number"));
        }
    }
    out
}

fn doc_edit_props(kind: &str) -> Value {
    json!({
        "document": object("What to write. For `add`: `customer` and `lines`, or `from`. For `change`: only what is to change", doc_props(kind)), "id": either("Id or number"), "ids": list("Ids or numbers, 100 at most", either("Id or number")),
        "reason": text("Why"), "field": text("One of: staff, due, ref, order_no, notes, terms_text, or fields.<name of an own field>"), "value": text("The new value for all of them, \"\" to empty it. For `staff` the id or name"),
        "file": whole("Id of the file, from the document's `files`"), "date": text("YYYY-MM-DD"), "note": text("A remark, may be left out"),
        "status": match kind {
            "quote" => choice("Send does not mail it, it only says so", &["sent", "accepted", "declined", "draft"]),
            "delivery" => choice("draft takes it back, also from void", &["issued", "draft"]),
            _ => choice("Sent does not mail it, it only says so. draft takes it back, also from void", &["sent", "draft"]),
        },
    })
}

const ADD: Act = Act { name: "add", does: "Writes a new one as a draft. Gives its number and total.", needs: &["document"], asks: false, covers: &["docs.save", "docs.blank", "docs.calc", "docs.pick", "docs.prices"] };
const CHANGE: Act = Act { name: "change", does: "Changes what `document` holds and leaves the rest.", needs: &["id", "document"], asks: false, covers: &["docs.save"] };
const COPY: Act = Act { name: "copy", does: "A new draft with the same content, today's date and the next number. `document` may be left out; what it holds replaces the copy's.", needs: &["id", "document"], asks: false, covers: &["docs.blank"] };
const MARK: Act = Act { name: "mark", does: "Sets the state of one or several.", needs: &["ids", "status"], asks: false, covers: &["docs.status"] };
const VOID: Act = Act { name: "void", does: "Makes them void: they stay in the list and count nowhere. `mark` with draft takes it back.", needs: &["ids", "reason"], asks: false, covers: &["docs.status"] };
const SET: Act = Act { name: "set_field", does: "Gives one field of several documents the same value.", needs: &["ids", "field", "value"], asks: false, covers: &["docs.bulk"] };
const REMOVE_FILE: Act = Act { name: "remove_file", does: "Removes one attached file for good.", needs: &["id", "file"], asks: true, covers: &["file.remove"] };
const DELETE_DOCS: Act = Act { name: "delete", does: "Deletes them for good. Not possible while a payment is on one.", needs: &["ids"], asks: true, covers: &["docs.delete"] };

pub const EDITS: &[Edit] = &[
    Edit { name: "quote_management_edit_quote", does: "Changes quotes.", props: || doc_edit_props("quote"), acts: &[ADD, CHANGE, COPY, MARK, SET, REMOVE_FILE, DELETE_DOCS] },
    Edit { name: "quote_management_edit_delivery", does: "Changes delivery notes.", props: || doc_edit_props("delivery"), acts: &[ADD, CHANGE, COPY, MARK, VOID, SET, REMOVE_FILE, DELETE_DOCS] },
    Edit {
        name: "quote_management_edit_invoice",
        does: "Changes invoices. Money that came in is written with quote_management_edit_payment.",
        props: || doc_edit_props("invoice"),
        acts: &[
            ADD, CHANGE, COPY, MARK, VOID, SET,
            Act { name: "expect", does: "Keeps the day the customer promised to pay; \"\" for `date` removes it. The due day stays.", needs: &["id", "date", "note"], asks: false, covers: &["docs.promise"] },
            Act { name: "write_off", does: "Gives up what is still to come. `date` may be left out for today.", needs: &["id", "date", "reason"], asks: false, covers: &["docs.lose"] },
            Act { name: "undo_write_off", does: "Counts it as money to come again.", needs: &["id"], asks: false, covers: &["docs.unlose"] },
            REMOVE_FILE, DELETE_DOCS,
        ],
    },
    Edit {
        name: "quote_management_edit_recurring",
        does: "Changes invoices that are made again and again by themselves.",
        props: || json!({
            "id": whole("Id of the recurring invoice"), "ids": list("Ids", json!({ "type": "integer" })),
            "recurring": object("What to write. In `change` only what is to change", json!({
                "name": text("Its name"), "every": whole("1 to 99, with `unit`"), "unit": choice("", &["day", "week", "month", "year"]), "start": text("First day, YYYY-MM-DD"), "until": text("Last day, \"\" for no end"), "then": choice("Keep each new invoice as a draft, or mark it as sent", &["draft", "sent"]),
                "make_missed": on("When `start` is in the past: also make the invoices of the days that are over"), "invoice": object("What each invoice holds. Its date is the day it is made", doc_props("invoice")),
            })),
        }),
        acts: &[
            Act { name: "add", does: "Starts a new one. Needs `name`, `every`, `unit`, `start` and `invoice` with `customer` and `lines`.", needs: &["recurring"], asks: false, covers: &["recurring.save"] },
            Act { name: "change", does: "Changes one. One that mailed its invoices keeps them as drafts afterwards, until `mail_each` is called again.", needs: &["id", "recurring"], asks: false, covers: &["recurring.save"] },
            Act { name: "mail_each", does: "From now on each new invoice is mailed to the customer without asking again.", needs: &["id"], asks: true, covers: &[] },
            Act { name: "pause", does: "Makes none until it is started again.", needs: &["id"], asks: false, covers: &["recurring.status"] },
            Act { name: "resume", does: "Starts it again.", needs: &["id"], asks: false, covers: &["recurring.status"] },
            Act { name: "make_now", does: "Makes one invoice now as a draft. Not for one that mails its invoices.", needs: &["id"], asks: false, covers: &["recurring.run"] },
            Act { name: "delete", does: "Deletes them for good. The invoices they made stay.", needs: &["ids"], asks: true, covers: &["recurring.delete"] },
        ],
    },
    Edit {
        name: "quote_management_edit_payment",
        does: "Changes payments: money that came in, and which invoices it is for.",
        props: || json!({
            "id": either("Id or number of the payment"), "ids": list("Ids or numbers", either("Id or number")), "payments": list("One or more, saved together or not at all", object("One payment", payment_props())), "payment": object("Only what is to change. `invoices` replaces how all of it is spread", payment_props()),
            "invoice": either("Id or number of the invoice"), "amount": text(&format!("How much of the credit, {AMOUNT}; \"\" for as much as fits")), "allocation": whole("`alloc` of the entry with `credit` true, from the invoice's `payments`"), "file": whole("Id of the file, from the payment's `files`"),
        }),
        acts: &[
            Act { name: "record", does: "Writes down money that came in. With `invoice` and no `amount`, the invoice is paid in full. With only `customer` and `amount`, the oldest invoices are paid first. What is left over is the customer's credit.", needs: &["payments"], asks: false, covers: &["pays.save", "pays.batch", "pays.blank", "pays.calc"] },
            Act { name: "change", does: "Changes one payment.", needs: &["id", "payment"], asks: false, covers: &["pays.save"] },
            Act { name: "use_credit", does: "Pays an invoice from money the customer paid ahead.", needs: &["invoice", "amount"], asks: false, covers: &["credits.use"] },
            Act { name: "take_back_credit", does: "Undoes `use_credit`.", needs: &["allocation"], asks: false, covers: &["credits.back"] },
            Act { name: "remove_file", does: "Removes one attached file for good.", needs: &["id", "file"], asks: true, covers: &["file.remove"] },
            Act { name: "delete", does: "Deletes them for good. Their invoices are open again.", needs: &["ids"], asks: true, covers: &["pays.delete"] },
        ],
    },
    Edit {
        name: "quote_management_edit_customer",
        does: "Changes customers and their contacts.",
        props: || json!({
            "id": either("Id or name"), "ids": list("Ids or names", either("Id or name")), "hidden": on("true hides them where one is chosen, false shows them again"),
            "customer": object("What to write. In `change` only what is to change", json!({
                "company": text("Company"), "name": text("Person"), "kind": choice("", &["company", "person"]), "display": text("The name shown everywhere, the company's without it"), "tax_no": text("Business registration number"), "email": text(""), "phone": text(""), "mobile": text(""), "bill_to": text("Billing address"),
                "ship_to": text("Delivery address, \"\" when it is the same"), "contacts": list("Replaces all contacts", object("", json!({ "name": text(""), "email": text(""), "phone": text("") }))), "terms": choice("When their invoices are due", &["", "now", "15", "30", "45", "60", "month_end", "next_month_end"]),
                "tax": either("Id or name of their usual tax, \"\" for none"), "price_list": either("Id or name, \"\" for none"), "payers": list("Names they pay under. Replaces all", json!({ "type": "string" })), "memo": text("For the user only"), "fields": json!({ "type": "object", "additionalProperties": { "type": "string" } }),
            })),
        }),
        acts: &[
            Act { name: "add", does: "Adds a customer. Needs `company` or `name`.", needs: &["customer"], asks: false, covers: &["customers.save"] },
            Act { name: "change", does: "Changes one. Documents written before keep the old name and address.", needs: &["id", "customer"], asks: false, covers: &["customers.save"] },
            Act { name: "hide", does: "Hides them or shows them again.", needs: &["ids", "hidden"], asks: false, covers: &["customers.hide"] },
            Act { name: "delete", does: "Deletes them for good. One with documents or payments can only be hidden.", needs: &["ids"], asks: true, covers: &["customers.delete"] },
        ],
    },
    Edit {
        name: "quote_management_edit_item",
        does: "Changes the saved goods and services.",
        props: || json!({
            "id": either("Id or name"), "ids": list("Ids or names", either("Id or name")), "hidden": on("true hides them where one is chosen, false shows them again"),
            "item": object("What to write. In `change` only what is to change", json!({
                "name": text(""), "price": text(&format!("Price of one, {AMOUNT}")), "kind": choice("", &["goods", "service"]), "sku": text("Stock number"), "unit": text("Such as pcs or hours"), "detail": text("Description"), "tax": either("Id or name, \"\" for none"), "fields": json!({ "type": "object", "additionalProperties": { "type": "string" } }),
            })),
        }),
        acts: &[
            Act { name: "add", does: "Adds one. Needs `name` and `price`.", needs: &["item"], asks: false, covers: &["items.save"] },
            Act { name: "change", does: "Changes one. Documents written before stay.", needs: &["id", "item"], asks: false, covers: &["items.save"] },
            Act { name: "hide", does: "Hides them or shows them again.", needs: &["ids", "hidden"], asks: false, covers: &["items.hide"] },
            Act { name: "delete", does: "Deletes them for good. One that is in a document can only be hidden.", needs: &["ids"], asks: true, covers: &["items.delete"] },
        ],
    },
    Edit {
        name: "quote_management_edit_price_list",
        does: "Changes price lists. A customer gets one with quote_management_edit_customer.",
        props: || json!({
            "id": either("Id or name"),
            "price_list": object("What to write. In `change` only what is to change", json!({ "name": text(""), "percent": text("Changes every price by this, such as \"-7\""), "prices": list("Instead of `percent`: own prices for these items. Replaces all", object("", json!({ "item": either("Id or name"), "price": text("") }))) })),
        }),
        acts: &[
            Act { name: "add", does: "Adds one. Needs `name` and `percent` or `prices`.", needs: &["price_list"], asks: false, covers: &["prices.save"] },
            Act { name: "change", does: "Changes one. Documents written before keep their prices.", needs: &["id", "price_list"], asks: false, covers: &["prices.save"] },
            Act { name: "delete", does: "Deletes one for good. Its customers then have none.", needs: &["id"], asks: true, covers: &["prices.delete"] },
        ],
    },
    Edit {
        name: "quote_management_edit_comment",
        does: "Changes the comments the user keeps on a document, a customer or a payment. The customer never sees them.",
        props: || json!({ "on": choice("What it is about", &["document", "customer", "payment"]), "id": either("Id or number of that, or the name of the customer"), "text": text("**bold**, _italic_ and __underlined__ work"), "comment": whole("Id of the comment") }),
        acts: &[
            Act { name: "add", does: "Adds a comment.", needs: &["on", "id", "text"], asks: false, covers: &["comments.save"] },
            Act { name: "change", does: "Changes a comment. The history cannot be changed.", needs: &["comment", "text"], asks: false, covers: &["comments.save"] },
            Act { name: "delete", does: "Deletes a comment for good.", needs: &["comment"], asks: true, covers: &["comments.delete"] },
        ],
    },
    Edit {
        name: "quote_management_edit_view",
        does: "Changes the saved views of the document lists.",
        props: || json!({
            "id": whole("Id of the view"), "kind": choice("Whose list", &["quote", "delivery", "invoice"]), "view": text("`v` and the id of a saved view, or a state such as `overdue`"), "starred": on("Whether it stands at the top"),
            "saved_view": object("What to write. In `change` only what is to change", json!({
                "kind": choice("Whose list. Cannot be changed later", &["quote", "delivery", "invoice"]), "name": text(""), "columns": list("Columns in their order, from quote_management_views", json!({ "type": "string" })),
                "rules": list("5 at most, all have to hold", object("", json!({ "field": text("number, ref, order_no, customer, staff, status, date, due, total, left, item, tax, or fields.<name>"), "op": choice("", &["is", "not", "has", "from", "to", "empty"]), "value": either("") }))),
            })),
        }),
        acts: &[
            Act { name: "add", does: "Adds a view. Needs `kind`, `name` and `rules`.", needs: &["saved_view"], asks: false, covers: &["views.save"] },
            Act { name: "change", does: "Changes a view.", needs: &["id", "saved_view"], asks: false, covers: &["views.save"] },
            Act { name: "star", does: "Puts a view at the top of the menu or takes it from there.", needs: &["kind", "view", "starred"], asks: false, covers: &["views.star"] },
            Act { name: "delete", does: "Removes a view. The documents stay.", needs: &["id"], asks: false, covers: &["views.delete"] },
        ],
    },
    Edit {
        name: "quote_management_edit_settings",
        does: "Changes how the company writes documents. The mail account and its password are set by the user on the screen.",
        props: || json!({
            "settings": object("Only what is to change, in the shape quote_management_settings gives", json!({
                "company": object("name, tax_no, owner, address, phone, email, bank, color, paper, lang, closing", json!({})), "numbers": object("For quote, delivery, invoice, payment: prefix and next", json!({})), "currency": object("code. Only while nothing holds an amount", json!({})), "tax": object("mode, rounding", json!({})),
                "discount": object("place, when", json!({})), "round": object("to: totals are rounded to a multiple of it, 0 for not", json!({})), "columns_delivery": list("All columns", json!({ "type": "object" })), "columns_packing": list("All columns", json!({ "type": "object" })),
                "fields": object("Own fields of quote, delivery, invoice, customer, item: lists of name, need, print", json!({})), "defaults": object("For quote, delivery, invoice: notes, terms", json!({})), "mail_texts": object("For quote, delivery, invoice, statement: subject, body", json!({})),
            })),
            "list": choice("Which list", &["tax", "staff", "method"]), "id": either("Id or name in that list"), "name": text(""), "rate": text("Only for a tax, in percent such as \"10\""), "hidden": on("true hides it where one is chosen"),
        }),
        acts: &[
            Act { name: "change", does: "Changes settings.", needs: &["settings"], asks: false, covers: &["settings.save"] },
            Act { name: "add_to_list", does: "Adds a tax, a person in charge or a way to be paid. `rate` only for a tax.", needs: &["list", "name", "rate"], asks: false, covers: &["lists.save"] },
            Act { name: "change_in_list", does: "Renames, hides or shows one. Leave out what stays.", needs: &["list", "id", "name", "rate", "hidden"], asks: false, covers: &["lists.save"] },
            Act { name: "remove_from_list", does: "Removes one that nothing uses. One in use can be hidden.", needs: &["list", "id"], asks: false, covers: &["lists.delete"] },
        ],
    },
    Edit {
        name: "quote_management_send",
        does: "Mails a document or a statement from the user's own mail account. It leaves within a minute after the user approved it.",
        props: || json!({
            "what": choice("", &["document", "statement"]), "id": either("Id or number of the document, or the customer of the statement"), "to": list("Mail addresses. quote_management_mails with `draft_for` gives the customer's", json!({ "type": "string" })), "cc": list("May be left out", json!({ "type": "string" })), "bcc": list("May be left out", json!({ "type": "string" })),
            "subject": text(""), "body": text("Plain text"), "attach": list("Keys from the draft: pdf, statement, file:<id>. Without it what the draft has on", json!({ "type": "string" })), "from": text("First day of the statement, may be left out for this month"), "until": text("Last day of the statement"),
            "at": text("When, as YYYY-MM-DD HH:MM on this computer's clock"), "mail": whole("Id of the mail, from quote_management_mails"),
        }),
        acts: &[
            Act { name: "now", does: "Sends it now. A draft becomes sent.", needs: &["what", "id", "to", "cc", "bcc", "subject", "body", "attach", "from", "until"], asks: true, covers: &["mail.send"] },
            Act { name: "later", does: "Sends it at a set time.", needs: &["what", "id", "to", "cc", "bcc", "subject", "body", "attach", "from", "until", "at"], asks: true, covers: &["mail.send"] },
            Act { name: "retry", does: "Sends a mail again that did not go out.", needs: &["mail"], asks: true, covers: &["mail.retry"] },
            Act { name: "cancel", does: "Keeps a mail that waits for its time from going out.", needs: &["mail"], asks: false, covers: &["mail.cancel"] },
        ],
    },
    Edit {
        name: "quote_management_sample",
        does: "Made-up customers, documents and payments to look around with.",
        props: || json!({}),
        acts: &[
            Act { name: "load", does: "Puts them in. Only while there is no document and no payment.", needs: &[], asks: false, covers: &["sample.load"] },
            Act { name: "clear", does: "Removes them. What the user wrote stays.", needs: &[], asks: true, covers: &["sample.clear"] },
        ],
    },
];

fn payment_props() -> Value {
    json!({
        "customer": either("Id or name. Not needed with `invoice`"), "invoice": either("Id or number of the one invoice it is for"), "amount": text(&format!("What came in, {AMOUNT}")),
        "invoices": list("Instead of `invoice`: how it is spread. An invoice without `amount` gets all it has left", object("", json!({ "invoice": either("Id or number"), "amount": text("") }))), "date": text("Day it came in, YYYY-MM-DD, today without it"), "method": either("Id or name of the way it was paid"),
        "fee": text("Bank fee that was taken off"), "withheld": text("Tax the customer withheld; it pays the invoice too"), "ref": text("Reference"), "memo": text("For the user only"), "payer": text("Name on the bank statement"), "number": text("Leave it out for the next number"), "mark_sent": on("When the invoice is still a draft: mark it as sent first"),
    })
}

fn report_props() -> Value {
    json!({
        "from": text("First day, YYYY-MM-DD"), "to": text("Last day"), "customer": either("Id or name"), "status": text("Only documents in this state"), "at": text("aging: as of this day, today without it"), "by": choice("aging: count days from", &["due", "date"]), "buckets": whole("aging: 1 to 8 groups"), "width": whole("aging: 1 to 90 days in each"),
        "show": choice("aging", &["amount", "count"]), "open": on("statement: only invoices that are not paid"), "sort": text("Key of a column"), "desc": on("Last first"),
    })
}

pub const REPORTS: [&str; 9] = ["aging", "aging_detail", "invoices", "quotes", "payments", "by_customer", "by_item", "by_staff", "statement"];

pub const TOOLS: &[Tool] = &[
    Tool {
        name: "quote_management_overview",
        does: "How the company stands: money to come, what is overdue, what needs care, the last documents, and what was invoiced and received this month. With `q` it finds documents, customers and items by a word instead.",
        reads: true,
        props: || json!({ "q": text("A number, a customer or an item") }),
        need: &[],
        covers: &["home", "summary", "todos", "widget", "lookup"],
    },
    Tool { name: "quote_management_quotes", does: "Finds quotes, or reads one with its lines, history, files and what was made from it.", reads: true, props: quote_reads, need: &[], covers: &["docs.list", "docs.get"] },
    Tool { name: "quote_management_deliveries", does: "Finds delivery notes, or reads one with its lines, history, files and invoice.", reads: true, props: delivery_reads, need: &[], covers: &["docs.list", "docs.get", "docs.deliveries"] },
    Tool { name: "quote_management_invoices", does: "Finds invoices with what is left to pay, or reads one with its lines, payments, history and files.", reads: true, props: invoice_reads, need: &[], covers: &["docs.list", "docs.get"] },
    Tool { name: "quote_management_recurring", does: "Lists invoices that are made again and again, or reads one with those it made.", reads: true, props: || all(&[json!({ "id": whole("One of them"), "q": text("Part of the name or customer") }), page()]), need: &[], covers: &["recurring.list", "recurring.get"] },
    Tool {
        name: "quote_management_payments",
        does: "Finds payments, or reads one with the invoices it is for and what is left as credit.",
        reads: true,
        props: || all(&[json!({ "id": either("One payment by id or number"), "q": text("Part of the number, reference, memo or customer"), "from": text("First day, YYYY-MM-DD"), "to": text("Last day"), "customer": either("Id or name"), "method": either("Id or name"), "kind": choice("Whether it is for invoices or only credit", &["invoice", "credit"]) }), page()]),
        need: &[],
        covers: &["pays.list", "pays.get", "pays.effect"],
    },
    Tool { name: "quote_management_customers", does: "Finds customers with what they owe, or reads one with contacts, documents and payments.", reads: true, props: || all(&[json!({ "id": either("One customer by id or name"), "q": text("Part of a name, mail, phone or registration number"), "hidden": on("Also hidden ones") }), page()]), need: &[], covers: &["customers.list", "customers.get"] },
    Tool {
        name: "quote_management_items",
        does: "Finds saved goods and services, or reads one. With `prices_for` it gives what a customer was asked for one before.",
        reads: true,
        props: || all(&[json!({ "id": either("One item by id or name"), "q": text("Part of a name, stock number or description"), "hidden": on("Also hidden ones"), "price_list": either("Id or name: also gives the price in that list"), "prices_for": either("A customer, id or name: earlier quotes and invoices with the item `id`") }), page()]),
        need: &[],
        covers: &["items.list", "items.get", "docs.last"],
    },
    Tool { name: "quote_management_price_lists", does: "Lists price lists, or reads one with its prices.", reads: true, props: || json!({ "id": either("One price list by id or name") }), need: &[], covers: &["prices.get"] },
    Tool { name: "quote_management_comments", does: "Comments and the history of a document, a customer or a payment, the oldest first.", reads: true, props: || json!({ "on": choice("", &["document", "customer", "payment"]), "id": either("Id or number of that, or the name of the customer") }), need: &["on", "id"], covers: &["comments.list"] },
    Tool { name: "quote_management_views", does: "The saved views of the document lists, which are starred, and the columns there are.", reads: true, props: || json!({}), need: &[], covers: &["docs.columns"] },
    Tool { name: "quote_management_settings", does: "The company, numbers, taxes, people in charge, ways to be paid, own fields and usual texts. The mail password is never given.", reads: true, props: || json!({}), need: &[], covers: &["state"] },
    Tool {
        name: "quote_management_reports",
        does: "Reports: aging (what is overdue by customer and days), aging_detail, invoices, quotes, payments, by_customer, by_item and by_staff (sales), and statement (the account of one `customer`).",
        reads: true,
        props: || all(&[json!({ "name": choice("", &REPORTS) }), report_props()]),
        need: &["name"],
        covers: &["reports.run", "reports.statement"],
    },
    Tool {
        name: "quote_management_export",
        does: "Puts a file in the user's downloads folder: a PDF of documents, a receipt, a statement or a report, a CSV or XLSX table, or an attached file.",
        reads: false,
        props: || all(&[
            json!({
                "what": choice("The first are PDFs of `ids`; the lists are CSV or XLSX; statement and report are any of the three", &["documents", "receipt", "attachment", "statement", "report", "quotes", "deliveries", "invoices", "customers", "items", "payments", "recurring"]), "format": choice("pdf, or csv or xlsx for tables", &["pdf", "csv", "xlsx"]),
                "ids": list("documents: ids or numbers. receipt: payments. attachment: file ids", either("")), "as": choice("documents: as themselves, as a delivery note, or as a packing slip without prices", &["own", "delivery", "packing"]), "one_file": on("documents: all in one PDF"), "report": choice("report: which", &REPORTS[..8]),
            }),
            report_props(),
        ]),
        need: &["what"],
        covers: &["pdf", "export", "file.save"],
    },
    Tool {
        name: "quote_management_mails",
        does: "Mails that were sent, wait for their time or failed. With `draft_for` it gives the usual receivers, subject, text and attachments for a document instead.",
        reads: true,
        props: || json!({ "document": either("Only of this document, id or number"), "customer": either("Only of this customer, id or name"), "offset": whole("How many to pass over"), "draft_for": either("A document, id or number; or a customer for a statement"), "what": choice("What `draft_for` names, document without it", &["document", "statement"]) }),
        need: &[],
        covers: &["mail.list", "mail.draft"],
    },
    Tool {
        name: "quote_management_unpaid",
        does: "Invoices that were sent and not paid in full, without samples, the earliest due day first: id, number, name of the customer, date it is due, amount still to come in the smallest unit of the currency, currency. 500 at most; `more` says there are others.",
        reads: true,
        props: || json!({ "from": text("First due day, YYYY-MM-DD"), "to": text("Last due day") }),
        need: &[],
        covers: &[],
    },
    Tool {
        name: "quote_management_month",
        does: "What was invoiced and received in one month until today, without samples, in the smallest unit of the currency: count of invoices, supply (invoiced without tax), tax, and received (before bank fees, without tax the customer withheld).",
        reads: true,
        props: || json!({ "month": text("YYYY-MM") }),
        need: &["month"],
        covers: &[],
    },
];

const DOC_READS: &[&str] = &["quote_management_quotes", "quote_management_deliveries", "quote_management_invoices"];
const DOC_EDITS: &[&str] = &["quote_management_edit_quote", "quote_management_edit_delivery", "quote_management_edit_invoice"];
const SETTINGS: &[&str] = &["quote_management_settings"];
const EDIT_SETTINGS: &[&str] = &["quote_management_edit_settings"];
const CUSTOMERS: &[&str] = &["quote_management_customers"];
const EDIT_CUSTOMER: &[&str] = &["quote_management_edit_customer"];
const PAYMENTS: &[&str] = &["quote_management_payments"];
const EDIT_PAYMENT: &[&str] = &["quote_management_edit_payment"];

pub const DATA: &[Table] = &[
    Table { name: "prefs", reads: SETTINGS, changes: EDIT_SETTINGS, why: "" },
    Table { name: "numbers", reads: SETTINGS, changes: EDIT_SETTINGS, why: "" },
    Table { name: "used_numbers", reads: &[], changes: &[], why: "Numbers that were given once, so that none is given again. The plugin fills it when a document or payment is saved." },
    Table { name: "taxes", reads: SETTINGS, changes: EDIT_SETTINGS, why: "" },
    Table { name: "staff", reads: SETTINGS, changes: EDIT_SETTINGS, why: "" },
    Table { name: "pay_methods", reads: SETTINGS, changes: EDIT_SETTINGS, why: "" },
    Table { name: "price_lists", reads: &["quote_management_price_lists"], changes: &["quote_management_edit_price_list"], why: "" },
    Table { name: "price_list_items", reads: &["quote_management_price_lists"], changes: &["quote_management_edit_price_list"], why: "" },
    Table { name: "customers", reads: CUSTOMERS, changes: EDIT_CUSTOMER, why: "" },
    Table { name: "contacts", reads: CUSTOMERS, changes: EDIT_CUSTOMER, why: "" },
    Table { name: "payers", reads: CUSTOMERS, changes: EDIT_CUSTOMER, why: "" },
    Table { name: "items", reads: &["quote_management_items"], changes: &["quote_management_edit_item"], why: "" },
    Table { name: "recurring", reads: &["quote_management_recurring"], changes: &["quote_management_edit_recurring"], why: "" },
    Table { name: "recurring_runs", reads: &["quote_management_recurring"], changes: &["quote_management_edit_recurring"], why: "" },
    Table { name: "docs", reads: DOC_READS, changes: DOC_EDITS, why: "" },
    Table { name: "doc_lines", reads: DOC_READS, changes: DOC_EDITS, why: "" },
    Table { name: "doc_links", reads: DOC_READS, changes: DOC_EDITS, why: "" },
    Table { name: "payments", reads: PAYMENTS, changes: EDIT_PAYMENT, why: "" },
    Table { name: "allocations", reads: PAYMENTS, changes: EDIT_PAYMENT, why: "" },
    Table { name: "comments", reads: &["quote_management_comments"], changes: &["quote_management_edit_comment"], why: "" },
    Table { name: "files", reads: &["quote_management_quotes", "quote_management_deliveries", "quote_management_invoices", "quote_management_payments"], changes: &["quote_management_edit_quote", "quote_management_edit_delivery", "quote_management_edit_invoice", "quote_management_edit_payment"], why: "" },
    Table { name: "mails", reads: &["quote_management_mails"], changes: &["quote_management_send"], why: "" },
    Table { name: "views", reads: &["quote_management_views"], changes: &["quote_management_edit_view"], why: "" },
    Table { name: "stars", reads: &["quote_management_views"], changes: &["quote_management_edit_view"], why: "" },
    Table { name: "recent", reads: &[], changes: &[], why: "What the person opened last, for a menu of the screen. The plugin fills it when something is opened." },
    Table { name: "undo", reads: &[], changes: &[], why: "What the last changes replaced, kept for a short time for the undo of the screen." },
];

const READS_ITSELF: &str = "A model reads the pasted text for the screen. The assistant reads the text itself and gives the result to the tool that changes the thing.";
const PICKED_FILE: &str = "It needs a file the person picks on this computer.";
const FILE_IN: &str = "Brings in a file the person picks and matches its columns. The assistant gives rows straight to the tools that add things.";
const MAIL_ACCOUNT: &str = "The person's own mail account with its password. The assistant neither sees nor changes it.";
const OTHER_PLUGIN: &str = "Offers names of another plugin while the person types. The assistant asks that plugin itself.";
const ON_SCREEN: &str = "The screen's own check whether something changed.";

pub const LEFT_OUT: &[(&str, &str)] = &[
    ("rev", ON_SCREEN),
    ("undo", "Takes back the last press on the screen. The assistant sets the value back with the tool that changed it."),
    ("paper", "Draws a document on the screen. The tools that read documents give the same content, and quote_management_export makes the PDF."),
    ("read.doc", READS_ITSELF),
    ("read.bank", READS_ITSELF),
    ("read.customer", READS_ITSELF),
    ("pays.match", "Spreads the lines of the bank table again while the person corrects it. quote_management_edit_payment spreads by the same rule."),
    ("mail.write", "A model writes the mail for the screen. The assistant writes it itself."),
    ("mail.check", "Warns on the screen before a mail is sent. The card of quote_management_send holds the same warning."),
    ("mail.connect", MAIL_ACCOUNT),
    ("mail.test", MAIL_ACCOUNT),
    ("mail.disconnect", MAIL_ACCOUNT),
    ("file.put", PICKED_FILE),
    ("file.take", PICKED_FILE),
    ("file.attach", PICKED_FILE),
    ("file.text", PICKED_FILE),
    ("image.set", PICKED_FILE),
    ("image.get", "Shows the logo and the signature on the screen. A picture has nothing to read for the assistant."),
    ("import.open", FILE_IN),
    ("import.guess", FILE_IN),
    ("import.check", FILE_IN),
    ("import.run", FILE_IN),
    ("import.template", FILE_IN),
    ("others.companies", OTHER_PLUGIN),
    ("others.staff", OTHER_PLUGIN),
    ("others.items", OTHER_PLUGIN),
    ("others.take", OTHER_PLUGIN),
];

/// The same names and meaning as `provides` in plugin.json.
pub const GIVES: &[&str] = &["quote_management_unpaid", "quote_management_month"];

/// A recurring invoice can be told to mail by itself, and an account is connected or lost by these.
pub const ALSO_ASKS: &[&str] = &["recurring.save", "mail.connect", "mail.disconnect"];

pub fn run(app: &App, name: &str, args: &Value) -> Rpc {
    reads::run(app, name, args).map_err(|e| words::explain(&app.env(), e))
}

pub fn plan(asked: &Asked) -> Out<Plan> {
    changes::plan(asked).map_err(|e| words::explain(&asked.app.env(), e))
}
