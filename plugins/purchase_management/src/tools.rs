//! What the assistant can do: the same data and rules as the screen, a tool that reads and one that changes for each kind of thing.
//! Quantities, prices, amounts and rates are in the units people use; only what other plugins get has amounts in the smallest unit.
mod changes;
mod reads;
mod shape;

pub use changes::plan;
use plugin_kit::Table;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::tools::{Act, Edit, Tool};
pub use reads::run;

const BASIS: [&str; 9] = ["d7", "d30", "m3", "m12", "ly", "ly_next", "ly_next2", "ly_quarter", "forecast"];
const BASIS_SAYS: &str = "What tells the need: use of the last 7 or 30 days (d7, d30), 3 or 12 months (m3, m12), of the same month last year (ly), the one after (ly_next), the one after that (ly_next2) or three months from it (ly_quarter)";
const TERMS: &str = "When it is paid: now, days:30, month_end, next_month_end, next_month_day:10, or an empty text";

fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}
fn on(about: &str) -> Value {
    json!({ "type": "boolean", "description": about })
}
fn whole(about: &str) -> Value {
    json!({ "type": "integer", "description": about })
}
fn number(about: &str) -> Value {
    json!({ "type": "number", "description": about })
}
/// An empty value means something of its own there.
fn or_null(kind: &str, about: &str) -> Value {
    json!({ "type": [kind, "null"], "description": about })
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
fn some(about: &str, items: Value) -> Value {
    json!({ "type": "array", "items": items, "maxItems": 100, "description": about })
}
fn object(about: &str, props: Value) -> Value {
    json!({ "type": "object", "properties": props, "additionalProperties": false, "description": about })
}
fn all(parts: &[Value]) -> Value {
    let mut out = Map::new();
    for part in parts {
        out.extend(part.as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.clone())));
    }
    Value::Object(out)
}
fn page() -> Value {
    json!({ "offset": whole("How many to pass over, 0 without it"), "limit": whole("1 to 100, 20 without it") })
}

const ORDER: &str = "Id or number such as P00012";
const RECEIPT: &str = "Id or number such as IN00012";
const BILL: &str = "Id or number such as BILL/2026/12/0001. A draft has only an id";
const VENDOR: &str = "Id or name";
const ITEM: &str = "Id, code or name";

fn find_orders() -> Value {
    json!({
        "q": text("Words in the number, the vendor, the vendor's own document number, or an item's name or code"), "tile": choice("Drafts, requests sent, past their deadline, without a confirmation of the vendor, or with goods that are late", &["new", "sent", "overdue", "noack", "late"]),
        "states": list("Without it all but cancelled", choice("", &["draft", "sent", "approval", "order", "cancelled"])), "mine": on("Only those of the user, whose name is `me` in the settings"), "star": on("Only the urgent ones"),
        "to_bill": on("Only those with something that waits for a bill"), "vendor": either(VENDOR), "deadline_from": text("YYYY-MM-DD"), "deadline_to": text("YYYY-MM-DD"), "confirmed_from": text("YYYY-MM-DD"), "confirmed_to": text("YYYY-MM-DD"),
    })
}

fn find_bills() -> Value {
    json!({
        "q": text("Words in the number, the vendor, the vendor's bill number or a line"), "tile": choice("Late, due today, due within a week, or drafts", &["late", "today", "week", "draft"]), "states": list("Without it all but cancelled", choice("", &["draft", "posted", "cancelled"])),
        "unpaid": on("Only posted ones with something left to pay"), "vendor": either(VENDOR),
    })
}

pub const TOOLS: &[Tool] = &[
    Tool {
        name: "purchase_management_overview",
        does: "How purchasing stands today: orders by what they wait for, late goods, how many items are short, bills that are late or due, how often vendors deliver on time. Begin here.",
        reads: true, props: || json!({}), need: &[], covers: &["state", "rev", "widget", "orders.summary", "bills.summary"],
    },
    Tool {
        name: "purchase_management_orders",
        does: "Finds orders and requests for quotes, which are orders that are not confirmed yet. With `order` it reads one with its lines, receipts, bills and history; with `mail` too it gives the text of a mail to the vendor.",
        reads: true,
        props: || all(&[find_orders(), page(), json!({
            "order": either(ORDER), "past_prices": on("With `order`: what its items cost in the last 365 days"), "mail": choice("With `order`: the mail that sends it, or asks where the goods are", &["send", "chase"]),
            "mail_lang": choice("Language of the mail", &plugin_kit::LANGS), "mail_written_anew": on("A model writes the mail. Without it the fixed text comes back"),
            "group": choice("Counts and sums of each group instead of the rows", &["vendor", "buyer", "deadline_month", "confirmed_month"]), "group_key": text("The rows of the group with this `key`"),
            "day_from": text("Orders by the day they stand on in the calendar, YYYY-MM-DD"), "day_to": text("Last day, with `day_from`"), "merging": some("Orders: what merging them would do", either(ORDER)),
        })]),
        need: &[], covers: &["orders.list", "orders.calendar", "orders.get", "orders.prices", "orders.merge_plan", "orders.mail", "orders.mail_ai"],
    },
    Tool {
        name: "purchase_management_suggest",
        does: "How much of each item of a vendor to order, with the numbers it comes from. Needs `vendor` or `order`. What is left out is what was used for that vendor the last time.",
        reads: true,
        props: || all(&[json!({
            "vendor": either(VENDOR), "order": either(ORDER), "days": whole("How many days it has to last, 0 to 999"), "basis": choice(&format!("{BASIS_SAYS}, or what is missing in the forecast (forecast)"), &BASIS), "percent": whole("How much of that need, 0 to 999"),
            "q": text("Words in the name or code"), "category": text("Only this category"), "all_items": on("Also items this vendor has no price for"),
        }), page()]),
        need: &[], covers: &["catalog.get"],
    },
    Tool {
        name: "purchase_management_short_items",
        does: "Items whose stock falls under their lowest stock, and how much to order. With `item` it reads one: the days until it arrives, the lowest and highest stock that fit its use, and the forecast.",
        reads: true,
        props: || all(&[json!({
            "show": choice("short without it. The others have a rule and need not be short", &["short", "all", "auto", "manual", "snoozed"]), "category": text("Only this category"), "days": whole("How many days ahead to look"), "item": either(ITEM),
            "basis": choice(&format!("With `item`: {BASIS_SAYS}, or `daily` (own)"), &["d7", "d30", "m3", "m12", "ly", "ly_next", "ly_next2", "ly_quarter", "own"]), "percent": whole("How much of that need"), "daily": number("Need of one day, with basis own"),
            "min_days": whole("Days the lowest stock has to last"), "gap_days": whole("Days between two orders"),
        }), page()]),
        need: &[], covers: &["need.list", "need.info", "need.suggest", "need.forecast"],
    },
    Tool {
        name: "purchase_management_receipts",
        does: "Goods that are expected, came or were sent back. With `receipt` it reads one with its lines and history.",
        reads: true, props: || all(&[json!({ "receipt": either(RECEIPT), "show": choice("Expected without it", &["open", "done", "returns"]), "q": text("Words in the number, the order, the vendor or an item") }), page()]),
        need: &[], covers: &["receipts.list", "receipts.get"],
    },
    Tool {
        name: "purchase_management_bills",
        does: "Bills of vendors with what is left to pay. A refund has amounts below 0. With `bill` it reads one with its lines, payments and history.",
        reads: true, props: || all(&[find_bills(), page(), json!({ "bill": either(BILL), "to_match": on("With `bill`: its lines beside the lines of the vendor's orders that wait for a bill") })]),
        need: &[], covers: &["bills.summary", "bills.list", "bills.get", "bills.match"],
    },
    Tool {
        name: "purchase_management_payments",
        does: "What was paid to vendors, and what came back on refunds.",
        reads: true, props: || all(&[json!({ "bill": either(BILL), "vendor": either(VENDOR), "from": text("First day, YYYY-MM-DD"), "to": text("Last day") }), page()]), need: &[], covers: &["bills.get"],
    },
    Tool {
        name: "purchase_management_owed",
        does: "What is owed to each vendor on a day, by how late it is.",
        reads: true, props: || json!({ "day": text("YYYY-MM-DD, today without it"), "by": choice("Count days from the due day or from the day of the bill", &["due", "day"]), "span": whole("Days in each column, 1 to 365, 30 without it") }), need: &[], covers: &["owed.get"],
    },
    Tool {
        name: "purchase_management_vendors",
        does: "Vendors with their open orders, what is owed and how often they deliver on time. With `vendor` it reads one with its price list.",
        reads: true, props: || all(&[json!({ "vendor": either(VENDOR), "q": text("Words in the name, contact, mail or tax id"), "hidden": on("Also those that are not used any more") }), page()]), need: &[], covers: &["vendors.list", "vendors.get"],
    },
    Tool {
        name: "purchase_management_items",
        does: "Items with stock and forecast. With `item` it reads one with its rule, prices and use by month. With `from_inventory` it lists what the inventory plugin has.",
        reads: true, props: || all(&[json!({ "item": either(ITEM), "q": text("Words in the name or code"), "category": text("Only this category"), "vendor": either(VENDOR), "hidden": on("Also those that are not used any more"), "from_inventory": on("Items of the inventory plugin") }), page()]),
        need: &[], covers: &["items.list", "items.get", "inventory.items"],
    },
    Tool {
        name: "purchase_management_prices",
        does: "The price lists: what a vendor asks for an item, from which quantity and how many days it takes. With `item` also what was paid in the last 365 days. Needs `vendor` or `item`.",
        reads: true, props: || all(&[json!({ "vendor": either(VENDOR), "item": either(ITEM) }), page()]), need: &[], covers: &["vendors.get", "items.get", "orders.prices"],
    },
    Tool {
        name: "purchase_management_stock",
        does: "The movements of one item: what came, was used, sent back or counted.",
        reads: true, props: || all(&[json!({ "item": either(ITEM), "from": text("First day, YYYY-MM-DD"), "to": text("Last day") }), page()]), need: &["item"], covers: &["items.get", "need.forecast"],
    },
    Tool {
        name: "purchase_management_read_text",
        does: "Takes a bill, delivery note, vendor's reply, price list, request or record of use apart and holds it against items and orders. Saves nothing. The text goes to a model, a table of items or vendors does not. Without arguments it lists readings the user has not saved yet, with `id` it gives one.",
        reads: true,
        props: || json!({
            "kind": choice("What the text is", &["bill", "delivery", "reply", "prices", "request", "uses", "items", "vendors"]), "text": text("The text itself, 20000 characters at most"),
            "about": either("The order a reply is to (needed there), the receipt of a delivery note, or the vendor of a bill or price list"), "id": whole("A reading from the list"),
        }),
        need: &[], covers: &["read.start", "read.table", "read.get", "read.list"],
    },
    Tool {
        name: "purchase_management_report",
        does: "Confirmed orders added up by day, week, month, vendor, item, category or buyer.",
        reads: true,
        props: || json!({ "value": choice("net without it", &["net", "total", "qty", "count"]), "by": choice("month without it", &["day", "week", "month", "vendor", "item", "category", "buyer"]), "from": text("First day, YYYY-MM-DD; the last 12 months without it"), "to": text("Last day") }),
        need: &[], covers: &["report.get"],
    },
    Tool {
        name: "purchase_management_save_file",
        does: "Makes a file and puts it into the user's downloads folder: orders or requests as PDF, the list of orders or bills as a spreadsheet, or the table of what is owed as either.",
        reads: true,
        props: || all(&[find_orders(), find_bills(), json!({
            "what": choice("", &["order_pdf", "orders_xlsx", "bills_xlsx", "owed_pdf", "owed_xlsx"]), "orders": some("The orders to print, or those of the list instead of a filter", either(ORDER)), "lang": choice("Language of the PDF of orders", &plugin_kit::LANGS),
            "q": text("Filter of the list, as in the tool that reads it"), "tile": text("As in the tool that reads the list"), "states": list("As in the tool that reads the list", json!({ "type": "string" })),
            "day": text("Of the table of what is owed: YYYY-MM-DD"), "by": choice("Of that table", &["due", "day"]), "span": whole("Of that table: days in each column"),
        })]),
        need: &["what"], covers: &["file.save"],
    },
    Tool {
        name: "purchase_management_settings",
        does: "The company on the orders, currency, usual tax, the amount from which an order needs an approval, and the names known for buyers.",
        reads: true, props: || json!({}), need: &[], covers: &["people"],
    },
    Tool {
        name: "purchase_management_bills_due",
        does: "Posted bills that are not paid in full and due between two days, without the sample. Amounts are in the smallest unit of the currency. 500 at most.",
        reads: true, props: || json!({ "from": text("First day, YYYY-MM-DD"), "to": text("Last day") }), need: &["from", "to"], covers: &[],
    },
    Tool {
        name: "purchase_management_owed_on_day",
        does: "What is owed to each vendor at the end of a day, without the sample. Balances are in the smallest unit of the currency.",
        reads: true, props: || json!({ "day": text("YYYY-MM-DD") }), need: &["day"], covers: &[],
    },
    Tool {
        name: "purchase_management_month_purchases",
        does: "What was bought in a month by the posted bills dated in it, less refunds, without the sample. Amounts are in the smallest unit of the currency.",
        reads: true, props: || json!({ "month": text("YYYY-MM") }), need: &["month"], covers: &[],
    },
    Tool {
        name: "purchase_management_arrivals",
        does: "Goods expected between two days, without the sample. 500 at most.",
        reads: true, props: || json!({ "from": text("First day, YYYY-MM-DD"), "to": text("Last day") }), need: &["from", "to"], covers: &[],
    },
    Tool {
        name: "purchase_management_received",
        does: "Goods that came in or were sent back between two days, row by row, without the sample. 500 at most.",
        reads: true, props: || json!({ "from": text("First day, YYYY-MM-DD"), "to": text("Last day") }), need: &["from", "to"], covers: &[],
    },
];

pub const GIVES: &[&str] = &["purchase_management_bills_due", "purchase_management_owed_on_day", "purchase_management_month_purchases", "purchase_management_arrivals", "purchase_management_received"];

pub const LEFT_OUT: &[(&str, &str)] = &[
    ("view.set", "How the person looks at the lists: cards or rows, columns shown. It is about their screen and changes no data."),
    ("file.take", "Takes over a file the person dropped on the window. The assistant has the text of a file itself and gives it to purchase_management_read_text."),
    ("file.put", "Carries a file the person chose in the window, in pieces. The assistant has the text of a file itself and gives it to purchase_management_read_text."),
];

const TOKEN: &str = "`undo` from the answer of the change, valid while nothing else changed it";
const UNDO: Act = Act { name: "undo", does: "Takes back a change that answered with `undo`, right after it.", needs: &["token"], asks: false, covers: &["undo"] };

const fn act(name: &'static str, does: &'static str, needs: &'static [&'static str], covers: &'static [&'static str]) -> Act {
    Act { name, does, needs, asks: false, covers }
}
/// It cannot be taken back: the user approves it on a card.
const fn asks(name: &'static str, does: &'static str, needs: &'static [&'static str], covers: &'static [&'static str]) -> Act {
    Act { name, does, needs, asks: true, covers }
}

fn order_line() -> Value {
    object("A line", json!({
        "line": whole("Id of a line that is there, to change it"), "delete": on("Takes the line out. Not from a confirmed order: set `qty` to 0"), "before": or_null("integer", "Id of the line it is to stand above, null for the end"),
        "item": either(ITEM), "qty": number("Without it the smallest quantity the vendor sells"), "price": or_null("number", "Of one, before tax. Left out it comes from the price list; null goes back to that"),
        "discount": number("In percent"), "tax": number("In percent"), "arrival": text("Day it is to come, YYYY-MM-DD, \"\" to work it out"), "detail": text("More about it, printed under the name"),
        "heading": text("Instead of `item`: a heading over the lines that follow"), "remark": text("Instead of `item`: a line of text"), "name": text("Another text for a heading or remark, or another name on this order only"),
    }))
}

fn order_head() -> Value {
    json!({
        "vendor": either(VENDOR), "vendor_ref": text("The vendor's number for it"), "deadline": text("Day an answer is needed by, YYYY-MM-DD"), "arrival": text("Day the goods are to come, for all lines"), "ship_to": text("Where the goods go"),
        "terms": text(TERMS), "buyer": text("Who is in charge"), "note": text("Terms printed on the order"), "origin": text("What it is for, such as a request"), "star": on("Urgent: it stands at the top"),
    })
}

fn bill_line() -> Value {
    object("A line", json!({
        "line": whole("Id of a line that is there, to change it"), "delete": on("Takes the line out"), "name": text("What is charged"), "item": either(ITEM), "order_line": whole("Id of the order line it is for, only for a new line"), "qty": number("Below 0 for what is given back. 1 without it"),
        "unit": text("Such as kg"), "price": number("Of one, before tax"), "discount": number("In percent"), "tax": number("In percent"),
    }))
}

fn bill_head() -> Value {
    json!({
        "vendor": either(VENDOR), "vendor_ref": text("The vendor's number of the bill"), "day": text("Day of the bill, YYYY-MM-DD"), "due": or_null("string", "Day it is to be paid. null works it out from `terms`"), "terms": text(TERMS), "note": text("For the user only"),
        "taxes": list("The tax of a rate as the paper has it, when it is not the one worked out", object("", json!({ "rate": number("In percent"), "tax": or_null("number", "The amount, null to work it out again") }))),
    })
}

pub const EDITS: &[Edit] = &[
    Edit {
        name: "purchase_management_edit_order",
        does: "Changes orders. A new one is a draft, which is a request for a quote; `confirm` makes it an order and the goods are expected from then on. Nothing is sent to the vendor from here.",
        props: || json!({
            "order": either(ORDER), "orders": some("Ids or numbers", either(ORDER)), "vendor": either(VENDOR), "head": object("What is not in the lines. Only what is to be set", order_head()), "lines": list("New lines, and changes of lines by their `line`", order_line()),
            "acknowledged": on("Whether the vendor confirmed it"), "approver": text("Who approves it, when a change takes a confirmed order to the amount that needs it"), "by": text("Who approved it"), "reason": text("Why"), "text": text("The note, 2000 characters at most"),
            "items": some("Only these. Leave it out for all that are short", object("", json!({ "item": either(ITEM), "qty": number("Leave it out for what is missing") }))), "days": whole("0 to 999"), "basis": choice("As in purchase_management_suggest", &BASIS), "percent": whole("0 to 999"), "token": text(TOKEN),
        }),
        acts: &[
            act("create", "Writes a new draft. `head` and `lines` may be left out; the vendor's terms and prices fill in the rest.", &["vendor", "head", "lines"], &["orders.create"]),
            act("change", "Changes the head, the lines or whether the vendor confirmed it. Leave out what stays.", &["order", "head", "lines", "acknowledged", "approver"], &["orders.set", "orders.ack", "lines.add", "lines.set", "lines.move", "lines.delete", "catalog.set"]),
            act("put_suggested", "Puts the suggested quantity of every item of the vendor into a draft. `days`, `basis` and `percent` may be left out.", &["order", "days", "basis", "percent"], &["catalog.add_all"]),
            act("order_short", "Puts short items into drafts, one for each vendor, and adds to a draft that is there. `items` and `days` may be left out.", &["items", "days"], &["need.order"]),
            act("note", "Adds a note to the history.", &["order", "text"], &["note.add"]),
            act("copy", "New drafts with the same lines and today's dates.", &["orders"], &["orders.copy"]),
            act("send", "Says that the requests went to the vendor. It does not send them.", &["orders"], &["orders.sent"]),
            act("confirm", "Makes them orders. From the amount in the settings on they wait for an approval instead.", &["orders"], &["orders.confirm"]),
            act("cancel", "Cancels them. Not possible once goods came or a bill is there.", &["orders"], &["orders.cancel"]),
            act("reopen", "Makes cancelled ones drafts again.", &["orders"], &["orders.reopen"]),
            act("lock", "Keeps a confirmed order from being changed or cancelled.", &["order"], &["orders.lock"]),
            act("unlock", "Lets it be changed again.", &["order"], &["orders.lock"]),
            asks("approve", "Approves and confirms an order that waits for it. Ask the user for `by`, never choose a name yourself.", &["order", "by"], &["orders.approve"]),
            act("reject", "Sends an order that waits for an approval back to a draft.", &["order", "reason"], &["orders.reject"]),
            asks("merge", "Makes several requests of one vendor one and cancels the others. purchase_management_orders with `merging` shows the result before.", &["orders"], &["orders.merge"]),
            asks("delete", "Deletes cancelled orders for good.", &["orders"], &["orders.delete"]),
            UNDO,
        ],
    },
    Edit {
        name: "purchase_management_edit_rule",
        does: "Changes at which stock an item is short and how much is ordered then. Putting short items into orders is `order_short` of purchase_management_edit_order.",
        props: || json!({
            "item": either(ITEM), "until": text("YYYY-MM-DD, \"\" to name it again at once"),
            "rule": object("Only what is to be set", json!({
                "min": number("Lowest stock"), "max": number("Highest stock, up to which is ordered"), "multiple": number("Ordered in whole packs of this many, 0 for any"), "auto": on("Goes into a draft by itself once a day when it is short. It is never confirmed by itself"),
                "basis": choice(&format!("For suggesting `min` and `max`: {BASIS_SAYS}, or `daily` (own)"), &["d7", "d30", "m3", "m12", "ly", "ly_next", "ly_next2", "ly_quarter", "own"]), "percent": whole("0 to 999"), "daily": number("Need of one day"), "min_days": whole("Days the lowest stock has to last"), "gap_days": whole("Days between two orders"),
            })),
        }),
        acts: &[
            act("set", "Sets the rule of an item, or a part of it. purchase_management_short_items with `item` suggests `min` and `max`.", &["item", "rule"], &["rules.set"]),
            act("snooze", "Does not name the item as short until a day.", &["item", "until"], &["rules.snooze"]),
        ],
    },
    Edit {
        name: "purchase_management_edit_receipt",
        does: "Changes what came in. The stock and what can be billed follow when a receipt is completed.",
        props: || json!({
            "receipt": either(RECEIPT), "due": text("Day the goods are expected, YYYY-MM-DD"), "received_day": text("Day they came"), "all": choice("Sets every line to nothing or to all that is expected, before `lines`", &["zero", "due"]),
            "lines": list("Quantities by line or item", object("", json!({ "line": whole("Id of the line in the receipt"), "item": either(ITEM), "qty": number("How many") }))), "day": text("YYYY-MM-DD, today without it"), "reason": text("Why it goes back"), "again": on("true: the same goods are to come once more. false: less was bought"),
            "text": text("The note, 2000 characters at most"), "token": text(TOKEN),
        }),
        acts: &[
            act("change", "Sets how much came, or the days, before it is completed. Leave out what stays.", &["receipt", "due", "received_day", "all", "lines"], &["receipts.set", "receipts.line"]),
            act("note", "Adds a note to the history.", &["receipt", "text"], &["note.add"]),
            act("complete", "Takes the goods into stock. What is missing is expected later with a new receipt. `day` may be left out.", &["receipt", "day"], &["receipts.complete"]),
            asks("complete_and_close", "Takes the goods into stock and gives up what is missing. `day` may be left out.", &["receipt", "day"], &["receipts.close"]),
            asks("return", "Sends back goods of a completed receipt. `day` may be left out.", &["receipt", "lines", "reason", "again", "day"], &["receipts.return"]),
            UNDO,
        ],
    },
    Edit {
        name: "purchase_management_edit_bill",
        does: "Changes bills of vendors. A bill is a draft until it is posted, and only posted ones are owed. Payments are written with purchase_management_edit_payment.",
        props: || json!({
            "bill": either(BILL), "orders": some("Instead of `vendor` and `lines`: bill what came of these orders", either(ORDER)), "vendor": either(VENDOR), "head": object("Only what is to be set", bill_head()), "lines": list("New lines, and changes of lines by their `line`", bill_line()),
            "text": text("For `create`: the text of the bill it was read from. For `note`: the note"), "total_on_paper": number("Total the paper names, to hold against the lines"), "pairs": list("Which line of the bill is for which line of an order", object("", json!({ "bill_line": whole("Id"), "order_line": whole("Id") }))),
            "bill_lines": list("Ids of lines of the bill", json!({ "type": "integer" })), "force": on("Post it although the vendor has another bill with the same number"), "token": text(TOKEN),
        }),
        acts: &[
            act("create", "Writes a draft: with `orders` one for each vendor for what came and is not billed, otherwise with `vendor` and `lines`.", &["orders", "vendor", "head", "lines", "text", "total_on_paper"], &["bills.from_orders", "bills.create"]),
            act("change", "Changes the head or the lines of a draft. Leave out what stays.", &["bill", "head", "lines"], &["bills.set", "bills.line_add", "bills.line_set", "bills.line_delete"]),
            act("note", "Adds a note to the history.", &["bill", "text"], &["note.add"]),
            act("match", "Says which order lines the lines are for.", &["bill", "pairs"], &["bills.join"]),
            act("unmatch", "Takes that back.", &["bill", "bill_lines"], &["bills.part"]),
            act("post", "Makes it count: it gets a number and is owed from then on. Needs a day. `force` may be left out.", &["bill", "force"], &["bills.post"]),
            act("reopen", "Makes it a draft again. Not possible while a payment is on it.", &["bill"], &["bills.reopen"]),
            act("cancel", "Cancels it. Not possible while a payment is on it.", &["bill"], &["bills.cancel"]),
            asks("delete", "Deletes a cancelled bill for good.", &["bill"], &["bills.delete"]),
            UNDO,
        ],
    },
    Edit {
        name: "purchase_management_edit_payment",
        does: "Changes the record of payments. It moves no money.",
        props: || json!({
            "bill": either(BILL), "payment": whole("Id of the payment"), "amount": number("Above 0, also for money that came back on a refund. Without it all that is left"), "day": text("YYYY-MM-DD, today without it"),
            "method": choice("transfer without it", &["transfer", "card", "cash", "offset", "other"]), "note": text("A remark"), "token": text(TOKEN),
        }),
        acts: &[
            act("add", "Writes down a payment of a posted bill. Only `bill` has to be there.", &["bill", "amount", "day", "method", "note"], &["payments.add"]),
            act("change", "Changes one. Leave out what stays.", &["payment", "amount", "day", "method", "note"], &["payments.set"]),
            asks("delete", "Deletes one. The bill is open again by that amount.", &["payment"], &["payments.delete"]),
            UNDO,
        ],
    },
    Edit {
        name: "purchase_management_edit_vendor",
        does: "Changes vendors. Their prices are changed with purchase_management_edit_price.",
        props: || json!({
            "vendor": either(VENDOR), "vendors": some("Ids or names", either(VENDOR)),
            "fields": object("Only what is to be set", json!({
                "name": text("1 to 120 characters"), "contact": text("Person"), "email": text(""), "phone": text(""), "address": text(""), "tax_id": text("Business registration number"), "terms": text(TERMS), "remind": on("Named in the notice of the day before goods arrive"), "remind_days": whole("How many days before"),
                "note": text("For the user only"), "suggest": object("What suggestions for this vendor start with", json!({ "basis": choice("As in purchase_management_suggest", &BASIS), "days": whole("0 to 999"), "percent": whole("0 to 999") })),
            })),
        }),
        acts: &[
            act("add", "Adds one. Needs `name`.", &["fields"], &["vendors.save"]),
            act("change", "Changes one.", &["vendor", "fields"], &["vendors.save", "catalog.keep"]),
            act("hide", "Does not offer them any more. Their documents stay.", &["vendors"], &["vendors.hide"]),
            act("show", "Offers them again.", &["vendors"], &["vendors.hide"]),
            asks("delete", "Deletes them for good with their prices. One with orders or bills can only be hidden.", &["vendors"], &["vendors.delete"]),
        ],
    },
    Edit {
        name: "purchase_management_edit_item",
        does: "Changes items. Stock is changed with purchase_management_edit_stock, the lowest stock with purchase_management_edit_rule.",
        props: || json!({
            "item": either(ITEM), "items": some("Ids, codes or names", either(ITEM)), "inventory_ids": list("`other_id` from purchase_management_items with `from_inventory`", text("")), "with_price": on("Also take what is written there as its purchase price, which has no currency"),
            "fields": object("Only what is to be set", json!({
                "name": text("1 to 120 characters"), "code": text("Different for each item, or empty"), "category": text(""), "unit": text("Such as kg"), "cost": or_null("number", "Usual price of one, when no price list fits"), "tax_percent": number("0 to 100"),
                "billing": choice("Pay for what came, or for what was ordered", &["received", "ordered"]), "vendor": json!({ "type": ["integer", "string", "null"], "description": "Main vendor, id or name, null for none" }), "order_text": text("Printed under it on every order"),
            })),
        }),
        acts: &[
            act("add", "Adds one. Needs `name`.", &["fields"], &["items.save"]),
            act("change", "Changes one. Documents written before stay.", &["item", "fields"], &["items.save"]),
            act("take_from_inventory", "Makes items of what the inventory plugin has, or links those with the same code or name.", &["inventory_ids", "with_price"], &["inventory.take"]),
            act("hide", "Does not offer them any more. Their documents stay.", &["items"], &["items.hide"]),
            act("show", "Offers them again.", &["items"], &["items.hide"]),
            asks("delete", "Deletes them for good with their prices, rule and movements. One in a document can only be hidden.", &["items"], &["items.delete"]),
        ],
    },
    Edit {
        name: "purchase_management_edit_price",
        does: "Changes the price lists.",
        props: || json!({
            "vendor": either(VENDOR), "item": either(ITEM), "price_id": whole("Id from purchase_management_prices"),
            "fields": object("Only what is to be set", json!({ "price": number("Of one, before tax"), "min_qty": number("Holds from this quantity on"), "discount": number("In percent"), "lead_days": whole("Days until it is delivered"), "vendor_code": text("The vendor's code of the item"), "from_day": text("First day it holds, \"\" for always"), "to_day": text("Last day it holds, \"\" for always") })),
        }),
        acts: &[
            act("add", "Adds a price. Needs `price` in `fields`.", &["vendor", "item", "fields"], &["prices.save"]),
            act("change", "Changes one.", &["price_id", "fields"], &["prices.save"]),
            asks("delete", "Deletes one for good.", &["price_id"], &["prices.delete"]),
        ],
    },
    Edit {
        name: "purchase_management_edit_stock",
        does: "Changes the movements of items by hand. What receipts and returns made is not changed here.",
        props: || json!({
            "item": either(ITEM), "qty": number("For `count` the stock that is there. For `change` how much was used, or the difference of a count"), "day": text("YYYY-MM-DD, today without it"), "note": text("A remark"), "movement": whole("Id from purchase_management_stock"),
            "used": list("What went out. A day to come is a plan", object("", json!({ "item": either(ITEM), "qty": number("Above 0"), "day": text("YYYY-MM-DD, today without it"), "note": text("") }))), "token": text(TOKEN),
        }),
        acts: &[
            act("use", "Writes down what was used or sold. Suggestions are worked out from it.", &["used"], &["stock.use"]),
            act("count", "Sets the stock to what was counted. `day` and `note` may be left out.", &["item", "qty", "day", "note"], &["stock.count"]),
            act("change", "Changes one movement. Leave out what stays.", &["movement", "qty", "day", "note"], &["stock.set"]),
            asks("delete", "Deletes one movement.", &["movement"], &["stock.delete"]),
            UNDO,
        ],
    },
    Edit {
        name: "purchase_management_edit_settings",
        does: "Changes the settings.",
        props: || json!({ "settings": object("Only what is to be set", json!({
            "company": text("Printed at the top of orders"), "address": text(""), "phone": text(""), "tax_id": text("Business registration number"), "ship_to": text("Where goods go on new orders"), "me": text("The user's name, for new orders and what is theirs"),
            "currency": choice("Only while there is no order or bill of the user's own", &crate::cx::CURRENCIES), "tax_percent": number("Of new items, 0 to 100"), "approve_from": or_null("number", "From this total on, with tax, an order needs an approval. null for never"),
            "lock": on("Lock orders when they are confirmed"), "notify": on("One notice a day about goods and payments"),
        })) }),
        acts: &[act("change", "Changes what `settings` holds.", &["settings"], &["settings.set"])],
    },
    Edit {
        name: "purchase_management_edit_reading",
        does: "What becomes of texts the user had read on the screen. purchase_management_read_text lists them.",
        props: || json!({ "reading": whole("Its id"), "approver": text("Who approves it, when a reply takes a confirmed order to the amount that needs it. May be left out") }),
        acts: &[
            act("save", "Saves what was read as it is. Look at it before with purchase_management_read_text, above all at `check`.", &["reading", "approver"], &["read.save"]),
            act("stop", "Stops one that is still going on.", &["reading"], &["read.stop"]),
            act("drop", "Removes one without saving.", &["reading"], &["read.drop"]),
        ],
    },
    Edit {
        name: "purchase_management_sample",
        does: "A made-up coffee shop to look around with.",
        props: || json!({}),
        acts: &[act("load", "Puts it in, beside what is there.", &[], &["sample.load"]), asks("clear", "Removes all of it. What the user wrote stays.", &[], &["sample.clear"])],
    },
];

const ORDERS: &str = "purchase_management_orders";
const RECEIPTS: &str = "purchase_management_receipts";
const BILLS: &str = "purchase_management_bills";
const EDIT_ORDER: &str = "purchase_management_edit_order";
const EDIT_RECEIPT: &str = "purchase_management_edit_receipt";
const EDIT_BILL: &str = "purchase_management_edit_bill";
const EDIT_PRICE: &str = "purchase_management_edit_price";
const EDIT_READING: &str = "purchase_management_edit_reading";
const SAMPLE: &str = "purchase_management_sample";

const fn table(name: &'static str, reads: &'static [&'static str], changes: &'static [&'static str], why: &'static str) -> Table {
    Table { name, reads, changes, why }
}

pub const DATA: &[Table] = &[
    table("vendors", &["purchase_management_vendors"], &["purchase_management_edit_vendor", SAMPLE], ""),
    table("items", &["purchase_management_items"], &["purchase_management_edit_item", EDIT_READING, SAMPLE], ""),
    table("prices", &["purchase_management_prices", "purchase_management_vendors", "purchase_management_items"], &[EDIT_PRICE, EDIT_READING, SAMPLE], ""),
    table("rules", &["purchase_management_short_items", "purchase_management_items"], &["purchase_management_edit_rule", SAMPLE], ""),
    table("moves", &["purchase_management_stock"], &["purchase_management_edit_stock", EDIT_RECEIPT, EDIT_READING, SAMPLE], ""),
    table("orders", &[ORDERS], &[EDIT_ORDER, EDIT_READING, SAMPLE], ""),
    table("order_lines", &[ORDERS], &[EDIT_ORDER, EDIT_READING, SAMPLE], ""),
    table("receipts", &[RECEIPTS], &[EDIT_RECEIPT, EDIT_ORDER, SAMPLE], ""),
    table("receipt_lines", &[RECEIPTS], &[EDIT_RECEIPT, EDIT_READING, SAMPLE], ""),
    table("bills", &[BILLS], &[EDIT_BILL, EDIT_READING, SAMPLE], ""),
    table("bill_lines", &[BILLS], &[EDIT_BILL, EDIT_READING, SAMPLE], ""),
    table("payments", &["purchase_management_payments", BILLS], &["purchase_management_edit_payment", SAMPLE], ""),
    table("history", &[ORDERS, RECEIPTS, BILLS], &[EDIT_ORDER, EDIT_RECEIPT, EDIT_BILL], ""),
    table("drafts", &["purchase_management_read_text"], &[EDIT_READING], ""),
    table("meta", &["purchase_management_settings"], &["purchase_management_edit_settings"], "Next to the settings it holds the last numbers given, the days the daily work ran, how the person looks at the lists and the last answers of other plugins: the plugin writes those itself."),
];
