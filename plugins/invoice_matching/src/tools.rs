//! What an assistant can do here: the same data and actions as the screen. What cannot be taken back shows a card first.
use crate::model::{KINDS, LINES_MAX};
use crate::{tool_edits, tool_reads};
use plugin_kit::rpc::{Fault, Out, Rpc};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::text::Texts;
use plugin_kit::tools::{Act, Asked, Edit, Plan, Tool, tell};
use plugin_kit::{App, Table};

pub const OVERVIEW: &str = "invoice_matching_overview";
pub const INVOICES: &str = "invoice_matching_invoices";
pub const EDIT_INVOICE: &str = "invoice_matching_edit_invoice";
pub const DECIDE: &str = "invoice_matching_decide";
pub const ASK: &str = "invoice_matching_ask_supplier";
pub const RATE: &str = "invoice_matching_rate";
pub const ORDERS: &str = "invoice_matching_orders";
pub const EDIT_ORDER: &str = "invoice_matching_edit_order";
pub const COSTS: &str = "invoice_matching_costs";
pub const EDIT_COST: &str = "invoice_matching_edit_cost";
pub const SUPPLIERS: &str = "invoice_matching_suppliers";
pub const EDIT_SUPPLIER: &str = "invoice_matching_edit_supplier";
pub const SETTINGS: &str = "invoice_matching_settings";
pub const EXPORT: &str = "invoice_matching_export";
pub const SAMPLE: &str = "invoice_matching_sample";
pub const DUE: &str = "invoice_matching_due_dates";
pub const BILLED: &str = "invoice_matching_billed";

/// Invoices and lines one answer holds.
pub const MOST: usize = 50;
pub const MOST_LINES: usize = 300;

pub const GIVES: &[&str] = &[DUE, BILLED];

pub const DATA: &[Table] = &[
    Table { name: "settings", reads: &[OVERVIEW], changes: &[SETTINGS], why: "" },
    Table { name: "suppliers", reads: &[SUPPLIERS], changes: &[EDIT_SUPPLIER], why: "" },
    Table { name: "accounts", reads: &[SUPPLIERS], changes: &[EDIT_SUPPLIER, DECIDE], why: "" },
    Table { name: "memories", reads: &[SUPPLIERS], changes: &[EDIT_SUPPLIER, EDIT_INVOICE], why: "" },
    Table { name: "kinds", reads: &[COSTS], changes: &[EDIT_COST], why: "" },
    Table { name: "orders", reads: &[ORDERS], changes: &[EDIT_ORDER], why: "" },
    Table { name: "order_lines", reads: &[ORDERS], changes: &[EDIT_ORDER], why: "" },
    Table { name: "costs", reads: &[COSTS], changes: &[EDIT_COST], why: "" },
    Table { name: "invoices", reads: &[INVOICES], changes: &[EDIT_INVOICE, DECIDE], why: "" },
    Table { name: "invoice_lines", reads: &[INVOICES], changes: &[EDIT_INVOICE], why: "" },
    Table { name: "files", reads: &[INVOICES], changes: &[EDIT_INVOICE], why: "" },
    Table { name: "events", reads: &[INVOICES], changes: &[EDIT_INVOICE, DECIDE], why: "" },
];

const OUTSIDE_FILES: &str = "The plugin cannot open files outside its own folder. The app's assistant reads a picture or a text of the conversation itself and gives the values to an edit tool.";
const SCREEN_ONLY: &str = "Only the screen needs it.";

pub const LEFT_OUT: &[(&str, &str)] = &[
    ("rev", "Only tells the screen that something changed."),
    ("fold", "Whether the chart of the screen is folded."),
    ("widgets", "The same rows as invoice_matching_invoices with a filter."),
    ("file.add", OUTSIDE_FILES),
    ("file.get", "Shows the original on the screen. The values read from it are in invoice_matching_invoices."),
    ("file.page", "Draws a page of the original for the screen."),
    ("file.place", "Hands the original to the app's save dialog."),
    ("order.read", OUTSIDE_FILES),
    ("note.read", OUTSIDE_FILES),
    ("table.read", "The assistant reads a pasted table itself and gives the lines to an edit tool."),
    ("job", SCREEN_ONLY),
    ("job.stop", SCREEN_ONLY),
    ("invoice.suggest", "The assistant can compare the lines itself and pair them with invoice_matching_edit_invoice."),
    ("settings.try", "Counts what a limit would change while the person types it."),
];

fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn id(about: &str) -> Value {
    json!({ "type": "integer", "description": about })
}

fn object(about: &str, props: Value) -> Value {
    json!({ "type": "object", "description": about, "properties": props, "additionalProperties": false })
}

fn kind() -> Value {
    text(&format!("Kind of cost: {} or a key `own:…` from {COSTS}. Empty for none.", KINDS.join(", ")))
}

fn filter() -> Value {
    json!({
        "q": text("Finds a number, supplier, ship, file name, line text or part number."),
        "state": { "type": "string", "enum": ["open", "new", "hold", "rejected", "approved"], "description": "`open`: new and on hold." },
        "result": { "type": "string", "enum": ["ok", "look", "stop", "none"], "description": "`look`: every open invoice with something to check, those that are stopped too. `none`: nothing to compare with." },
        "supplier": id("Id of a supplier."),
        "ship": text("Name of a ship, as the answers write it."),
        "late": { "type": "boolean", "description": "Only open ones past their due date." },
    })
}

fn with(mut a: Value, b: Value) -> Value {
    if let (Some(a), Value::Object(b)) = (a.as_object_mut(), b) {
        a.extend(b);
    }
    a
}

pub const TOOLS: &[Tool] = &[
    Tool {
        name: OVERVIEW,
        does: "Supplier invoices at a glance: how many and how much by state, by due date and by supplier, in the base currency, and the limits for differences. Counts the person's own invoices, or the made-up sample while there are none (`figures`).",
        reads: true,
        props: || json!({}),
        need: &[],
        covers: &["state", "settings.get"],
    },
    Tool {
        name: INVOICES,
        does: "Supplier invoices and how they compare with the order or the expected cost. Without `id` a list, up to 50 at a time. With `id` one invoice: its fields, lines beside the order, result and why, files, history. \
               Bank accounts come as their last 4 characters and whether it is the same as before. `state` is what the person decided, `result` what the comparison found. `sample` marks made-up ones.",
        reads: true,
        props: || with(filter(), json!({ "id": id("One invoice."), "offset": { "type": "integer", "minimum": 0, "description": "Skips this many invoices, or lines when there is an `id`." } })),
        need: &[],
        covers: &["invoices", "invoice.get"],
    },
    Tool {
        name: ASK,
        does: "Writes a message that asks a supplier about the differences found in one invoice. It is not sent and not kept: give it to the person.",
        reads: true,
        props: || json!({ "id": id("Of the invoice."), "lang": text("Language code of the message, such as en or ko. Without it, the person's.") }),
        need: &["id"],
        covers: &["invoice.ask"],
    },
    Tool {
        name: RATE,
        does: "The exchange rate of the European Central Bank from a currency into the base currency. Keeps nothing: put it in with `rate` and `rate_date` of invoice_matching_edit_invoice.",
        reads: true,
        props: || json!({ "currency": text("Three letters, such as JPY."), "date": text("YYYY-MM-DD. Without it, today.") }),
        need: &["currency"],
        covers: &["invoice.rate"],
    },
    Tool {
        name: ORDERS,
        does: "Copies of purchase orders that invoices are compared with. Without `id` a list, 50 at a time. With `id` one order: its lines with the quantity received and billed so far, and the invoices on it.",
        reads: true,
        props: || json!({ "id": id("One order."), "q": text("Finds a number, supplier, ship, line text or part number."), "offset": { "type": "integer", "minimum": 0 } }),
        need: &[],
        covers: &["orders", "order.get"],
    },
    Tool {
        name: COSTS,
        does: "Expected costs by ship, voyage and kind in the base currency: expected first and revised, billed, what is left, and the invoices on each. `kinds` names every kind of cost.",
        reads: true,
        props: || json!({ "q": text("Finds a ship, voyage, kind or note."), "only": { "type": "string", "enum": ["unbilled", "over"], "description": "`unbilled`: no invoice yet. `over`: more was billed than expected." }, "offset": { "type": "integer", "minimum": 0 } }),
        need: &[],
        covers: &["costs"],
    },
    Tool {
        name: SUPPLIERS,
        does: "Suppliers with how far their prices went above the orders in twelve months. With `id` one supplier: other names, usual currency and terms, what was learned from corrections, and the bank accounts that were checked, as their last 4 characters.",
        reads: true,
        props: || json!({ "id": id("One supplier."), "q": text("Finds a name."), "offset": { "type": "integer", "minimum": 0 } }),
        need: &[],
        covers: &["suppliers", "supplier.get"],
    },
    Tool {
        name: EXPORT,
        does: "Writes the invoices a filter leaves, with their lines, as an XLSX file into the plugin's data folder and says where it is.",
        reads: false,
        props: filter,
        need: &[],
        covers: &["export"],
    },
    Tool {
        name: DUE,
        does: "Invoices from suppliers with a due date between `from` and `to`, both counted, the earliest first, up to 500. `amount` is a whole number in the smallest unit of the currency, null when the invoice has no total. Rejected and sample invoices are left out.",
        reads: true,
        props: || json!({ "from": text("YYYY-MM-DD"), "to": text("YYYY-MM-DD, at most 366 days after `from`.") }),
        need: &["from", "to"],
        covers: &[],
    },
    Tool {
        name: BILLED,
        does: "What suppliers have billed so far against one order number, line by line. `billed` and `approved` are quantities as decimal text, `amount` is in the smallest unit of the currency. Rejected and sample invoices are left out.",
        reads: true,
        props: || json!({ "order": text("The number of the order.") }),
        need: &["order"],
        covers: &[],
    },
];

fn invoice_props() -> Value {
    let fields = json!({
        "number": text("Number of the invoice."), "supplier": text("Name. A new name adds a supplier."), "order_no": text("Order number written on the invoice."), "bill_to": text("Company the invoice is for."),
        "issued": text("Invoice date, YYYY-MM-DD."), "received": text("Date it came in, YYYY-MM-DD. Without it, today."), "due": text("Due date, YYYY-MM-DD. Empty: worked out from the terms."), "terms": text("Days to pay, such as 30."),
        "currency": text("Three letters."), "rate": text("What one unit of the currency is in the base currency."), "rate_date": text("Day of the rate, YYYY-MM-DD."),
        "subtotal": text("Before tax."), "tax": text("Tax."), "total": text("What is to be paid. Negative for money back."), "ship": text("Ship."), "voyage": text("Voyage."),
        "account": text("Bank account on the invoice."), "deliver_to": text("Delivery address."), "note": text("A note of the person."),
        "mode": { "type": "string", "enum": ["order", "cost"], "description": "Compare with an order, or with the expected costs of a voyage." },
        "order": { "type": ["integer", "null"], "description": "Id of the copy of the order to compare with, when the number does not find it. null takes it off." },
    });
    let line = json!({
        "id": id("A line there is, from invoice_matching_invoices. Without it, a new line."), "remove": { "type": "boolean" }, "text": text("What was billed."), "part_no": text("Part number."), "qty": text("Quantity."), "unit": text("Unit."),
        "price": text("Price of one unit."), "discount": text("Money off this line."), "amount": text("Amount of the line."), "ship": text("Only when it is another ship than the invoice's."), "voyage": text("Only when it is another voyage."), "kind": kind(),
        "order_line": { "type": ["integer", "null"], "description": "Line of the order this one belongs to. null: not in the order." },
    });
    json!({
        "id": id("Of the invoice, from invoice_matching_invoices."),
        "ids": { "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": MOST, "description": "Of invoices." },
        "set": object("Only the fields to change. Copy values as the document has them, numbers as text. An empty text clears a field.", fields),
        "lines": { "type": "array", "maxItems": LINES_MAX, "description": "For add: every line, or an empty list. For lines: only the lines to add, change or remove, with only the values that change.", "items": object("", line) },
        "text": text("The whole text of the invoice."),
        "replace_lines": { "type": "boolean", "description": "true: the lines are read anew too. false: the lines there are stay. Fields the person corrected always stay." },
        "suggestion": object("Which suggestion.", json!({ "what": { "type": "string", "enum": ["pair", "kind"] }, "line": id("Of the line. Without it, all lines."), "take": { "type": "boolean", "description": "false throws it away." } })),
        "file": id("Of an attached file, from `files` of the invoice. The invoice's own document goes only with the invoice."),
    })
}

fn order_props() -> Value {
    let fields = json!({ "number": text("Order number."), "supplier": text("Name."), "ship": text("Ship."), "currency": text("Three letters."), "subtotal": text("Before tax."), "tax": text("Tax."), "total": text("Total."), "note": text("Note.") });
    let line = json!({ "id": id("A line there is. Without it, a new line."), "remove": { "type": "boolean" }, "text": text("What was ordered."), "part_no": text("Part number."), "qty": text("Quantity."), "unit": text("Unit."), "price": text("Price of one unit."),
        "amount": text("Amount, when it is not price × quantity."), "received": text("Quantity that came. Empty: not known.") });
    json!({
        "id": id("Of the order, from invoice_matching_orders."),
        "set": object("Only the fields to change. A new order needs number, supplier and currency.", fields),
        "lines": { "type": "array", "maxItems": LINES_MAX, "description": "For add: every line. For lines: only the lines to add, change or remove, with only the values that change.", "items": object("", line) },
        "rows": { "type": "array", "maxItems": LINES_MAX, "description": "What came in all, line by line.", "items": object("", json!({ "line": id("Of the order line."), "received": text("Quantity. Empty: not known.") })) },
    })
}

fn cost_props() -> Value {
    let fields = json!({ "ship": text("Ship."), "voyage": text("Voyage. May be empty."), "kind": kind(), "first": text("Expected at first, in the base currency."), "revised": text("Expected now, when it changed."), "before": text("Billed before this plugin was used."), "note": text("Note.") });
    json!({
        "id": id("Of the cost, from invoice_matching_costs."),
        "set": object("Only the fields to change.", fields.clone()),
        "rows": { "type": "array", "minItems": 1, "maxItems": MOST_LINES, "description": "Each needs ship, kind and first. One that is there already is left as it is.", "items": object("", fields) },
        "name": text("Name of the new kind of cost."),
    })
}

fn supplier_props() -> Value {
    let fields = json!({ "name": text("Name."), "aliases": { "type": "array", "items": { "type": "string" }, "description": "All other names on its documents." }, "currency": text("Usual currency."), "terms": text("Usual days to pay."),
        "date_order": { "type": "string", "enum": ["", "dmy", "mdy"], "description": "How it writes 03/04/2026." } });
    json!({
        "id": id("Of the supplier, from invoice_matching_suppliers."), "set": object("Only the fields to change.", fields), "memory": id("From `memories` of the supplier."), "account": id("From `accounts` of the supplier."),
        "from": id("The supplier that goes away."), "into": id("The supplier that stays."),
    })
}

fn settings_props() -> Value {
    let fields = json!({ "price_percent": text("How much a unit price may be above the order, in percent."), "amount_how": { "type": "string", "enum": ["percent", "money", "both"], "description": "`both`: over either one counts." },
        "amount_percent": text("How much a line or a total may be above, in percent."), "amount_money": text("The same in the base currency."), "base": text("Base currency. Cannot change once there are expected costs."),
        "ai": { "type": "boolean", "description": "Whether AI reads the documents. Without it only simple rules do." } });
    json!({ "set": object("Only what is to change.", fields) })
}

pub const EDITS: &[Edit] = &[
    Edit {
        name: EDIT_INVOICE,
        does: "Changes supplier invoices. Everything is compared again at once. A decided invoice has to be reopened first.",
        props: invoice_props,
        acts: &[
            Act { name: "add", does: "Adds an invoice from its values.", needs: &["set", "lines"], asks: false, covers: &["invoice.save"] },
            Act { name: "add_text", does: "Adds an invoice and reads its text in the background. Look with invoice_matching_invoices a little later.", needs: &["text"], asks: false, covers: &["invoice.paste"] },
            Act { name: "change", does: "Changes fields of the head.", needs: &["id", "set"], asks: false, covers: &[] },
            Act { name: "lines", does: "Adds, changes or removes lines, and pairs them with lines of the order.", needs: &["id", "lines"], asks: false, covers: &[] },
            Act { name: "read_again", does: "Reads the document again in the background.", needs: &["id", "replace_lines"], asks: false, covers: &["invoice.read"] },
            Act { name: "stop", does: "Stops a reading.", needs: &["id"], asks: false, covers: &["invoice.stop"] },
            Act { name: "suggestion", does: "Takes or throws away what AI suggested for lines (`maybe`, `maybe_kind`).", needs: &["id", "suggestion"], asks: false, covers: &["invoice.maybe"] },
            Act { name: "delete_file", does: "Removes an attached file.", needs: &["file"], asks: true, covers: &["file.delete"] },
            Act { name: "delete", does: "Removes invoices with their files and history. An approved one has to be reopened first.", needs: &["ids"], asks: true, covers: &["invoice.delete"] },
        ],
    },
    Edit {
        name: DECIDE,
        does: "What the person decides about one invoice. Only when they said so: a result is no decision. Nothing is paid or sent.",
        props: || json!({ "id": id("Of the invoice."), "opinion": text("The person's reason, in their words. Needed to reject, and to approve one whose result is not ok. Otherwise it may be empty."), "how": text("How the person checked the account, such as a call to a known number.") }),
        acts: &[
            Act { name: "hold", does: "Puts it on hold.", needs: &["id", "opinion"], asks: false, covers: &[] },
            Act { name: "reject", does: "Rejects it. It counts for no order and no cost any more.", needs: &["id", "opinion"], asks: false, covers: &[] },
            Act { name: "approve", does: "Approves it. Not while the result is `stop`.", needs: &["id", "opinion"], asks: true, covers: &["invoice.decide"] },
            Act { name: "reopen", does: "Takes a decision back.", needs: &["id"], asks: false, covers: &["invoice.reopen"] },
            Act { name: "account", does: "Marks a changed bank account as checked.", needs: &["id", "how"], asks: true, covers: &["invoice.account"] },
        ],
    },
    Edit {
        name: EDIT_ORDER,
        does: "Changes the copies of purchase orders. They are only compared with: no order is placed. Open invoices on them are compared again.",
        props: order_props,
        acts: &[
            Act { name: "add", does: "Adds an order. Invoices with its number are attached.", needs: &["set", "lines"], asks: false, covers: &["order.save"] },
            Act { name: "change", does: "Changes fields of the head.", needs: &["id", "set"], asks: false, covers: &[] },
            Act { name: "lines", does: "Adds, changes or removes lines.", needs: &["id", "lines"], asks: false, covers: &[] },
            Act { name: "received", does: "Writes down how much of each line came.", needs: &["id", "rows"], asks: false, covers: &["order.received"] },
            Act { name: "delete", does: "Removes an order. Not while an approved invoice is on it.", needs: &["id"], asks: true, covers: &["order.delete"] },
        ],
    },
    Edit {
        name: EDIT_COST,
        does: "Changes the expected costs of voyages, in the base currency.",
        props: cost_props,
        acts: &[
            Act { name: "add", does: "Adds expected costs.", needs: &["rows"], asks: false, covers: &["cost.add_many"] },
            Act { name: "change", does: "Changes one.", needs: &["id", "set"], asks: false, covers: &["cost.save"] },
            Act { name: "add_kind", does: "Adds a kind of cost.", needs: &["name"], asks: false, covers: &["kind.add"] },
            Act { name: "delete", does: "Removes one. Not while an approved invoice is on it.", needs: &["id"], asks: true, covers: &["cost.delete"] },
        ],
    },
    Edit {
        name: EDIT_SUPPLIER,
        does: "Changes suppliers and what is known of them.",
        props: supplier_props,
        acts: &[
            Act { name: "change", does: "Changes name, other names, currency, terms or date order.", needs: &["id", "set"], asks: false, covers: &["supplier.save"] },
            Act { name: "forget", does: "Forgets one thing that was learned from a correction.", needs: &["memory"], asks: false, covers: &["memory.delete"] },
            Act { name: "merge", does: "Makes two suppliers one.", needs: &["from", "into"], asks: true, covers: &["supplier.merge"] },
            Act { name: "drop_account", does: "Takes a bank account off those that were checked.", needs: &["account"], asks: true, covers: &["account.delete"] },
            Act { name: "delete", does: "Removes a supplier without invoices and orders.", needs: &["id"], asks: true, covers: &["supplier.delete"] },
        ],
    },
    Edit {
        name: SETTINGS,
        does: "Limits, base currency and reading by AI. invoice_matching_overview shows them.",
        props: settings_props,
        acts: &[Act { name: "change", does: "Changes them. Open invoices are compared again.", needs: &["set"], asks: false, covers: &["settings.save"] }],
    },
    Edit {
        name: SAMPLE,
        does: "Made-up invoices to look around with.",
        props: || json!({}),
        acts: &[
            Act { name: "load", does: "Adds nine made-up invoices with orders and costs.", needs: &[], asks: false, covers: &["sample.load"] },
            Act { name: "read", does: "Adds a made-up invoice as text and reads it, to show how reading works.", needs: &[], asks: false, covers: &["sample.read"] },
            Act { name: "clear", does: "Removes everything made-up. The person's own stays.", needs: &[], asks: false, covers: &["sample.clear"] },
        ],
    },
];

/// The screen gets a key and looks the sentence up. An assistant gets the sentence.
pub fn plainly(texts: &Texts, lang: &str, e: Fault) -> Fault {
    if e.1.starts_with("error.") { tell(texts.t(lang, &e.1, &[])) } else { e }
}

pub fn run(app: &App, name: &str, args: &Value) -> Rpc {
    let env = app.env();
    tool_reads::run(app, name, args).map_err(|e| plainly(&env.texts, &env.lang, e))
}

pub fn plan(a: &Asked) -> Out<Plan> {
    tool_edits::plan(a).map_err(|e| plainly(&a.app.env().texts, a.lang, e))
}
