//! Between the assistant and the plugin: numbers in the units people use, documents by their number, refusals that say what to send.
use crate::app::run;
use crate::cx::Cx;
use crate::edges::words;
use plugin_kit::db;
use plugin_kit::rpc::{Fault, Out, Rpc, USER_ERROR};
use plugin_kit::serde_json::{Map, Number, Value, json};
use plugin_kit::tools::tell;

const QTY: &[&str] = &["qty", "stock", "forecast", "coming", "drafted", "min", "max", "multiple", "suggest", "put", "in_order", "used", "per_month", "due_qty", "before", "ordered", "received", "billed", "to_bill", "returnable", "min_qty", "daily", "change"];
const PRICE: &[&str] = &["price", "cost", "order_price", "mean"];
const AMOUNT: &[&str] = &["total", "net", "sum", "left", "paid", "amount", "amount_tax", "read_total", "owed", "approve_from", "counted", "buckets", "payment", "tax_own"];
const RATE: &[&str] = &["discount", "share", "match", "on_time", "rate"];
const MOMENTS: &[&str] = &["at", "created_at", "sent_at", "confirmed_at", "approved_at"];

/// `n` steps of 10^-places as a number, whole when it is.
pub fn dec(n: i64, places: u32) -> Value {
    let text = words::plain(n, places);
    text.parse::<i64>().map(Value::from).unwrap_or_else(|_| text.parse::<f64>().ok().and_then(Number::from_f64).map_or(Value::Null, Value::Number))
}

fn moment(ms: i64) -> Value {
    chrono::DateTime::from_timestamp_millis(ms).map_or(Value::Null, |t| json!(t.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string()))
}

fn places(key: &str, digits: u32) -> Option<u32> {
    [(QTY, 3), (PRICE, 4), (AMOUNT, digits), (RATE, 2)].into_iter().find(|(keys, _)| keys.contains(&key)).map(|(_, p)| p)
}

/// Every number of an answer in the unit a person writes it in: 2.5 kg, a price of 1720, an amount of 134915, a rate of 10 percent.
pub fn human(v: &mut Value, digits: u32) {
    match v {
        Value::Array(all) => all.iter_mut().for_each(|x| human(x, digits)),
        Value::Object(o) => {
            // The tax of a row of rates and of a document is an amount, that of a line or an item a rate.
            let tax = if o.contains_key("rate") || o.contains_key("taxes") || o.contains_key("srcs") { digits } else { 2 };
            let left_over = o.contains_key("due_qty");
            if let Some(field) = o.get("field").and_then(Value::as_str).map(|f| f.trim_start_matches("line:").to_string()) {
                let p = if field == "tax" { Some(2) } else { places(&field, digits) };
                for k in ["was", "now"] {
                    let raw = o.get(k).and_then(|x| x.as_i64().or_else(|| x.as_str()?.parse().ok()));
                    if let (Some(p), Some(n)) = (p, raw) {
                        o.insert(k.into(), dec(n, p));
                    }
                }
            }
            for (key, x) in o.iter_mut() {
                let p = match key.as_str() {
                    "tax" => Some(tax),
                    "left" if left_over => Some(3),
                    k => places(k, digits),
                };
                match (p, &mut *x) {
                    (_, Value::Number(n)) if MOMENTS.contains(&key.as_str()) => *x = moment(n.as_i64().unwrap_or(0)),
                    (Some(p), Value::Number(n)) => *x = dec(n.as_i64().unwrap_or(0), p),
                    (Some(p), Value::Array(all)) if all.iter().all(Value::is_number) => all.iter_mut().for_each(|n| *n = dec(n.as_i64().unwrap_or(0), p)),
                    (Some(p), Value::Object(inner)) if key == "on_time" => inner.values_mut().filter(|n| n.is_number()).for_each(|n| *n = dec(n.as_i64().unwrap_or(0), p)),
                    _ => human(x, digits),
                }
            }
        }
        _ => {}
    }
}

/// What the assistant wrote as a number, in steps of 10^-places.
pub fn steps(v: &Value, places: u32, name: &str) -> Out<i64> {
    let bad = || tell(format!("`{name}` must be a number with at most {places} decimals, written like {}", if places == 0 { "134915" } else { "2.5" }));
    let text = match v {
        Value::Number(n) => n.to_string(),
        Value::String(t) => t.trim().to_string(),
        _ => return Err(bad()),
    };
    let (minus, digits) = text.strip_prefix('-').map_or((false, text.as_str()), |t| (true, t));
    let (whole, rest) = digits.split_once('.').unwrap_or((digits, ""));
    let rest = rest.trim_end_matches('0');
    if whole.is_empty() || rest.len() > places as usize || !whole.bytes().chain(rest.bytes()).all(|b| b.is_ascii_digit()) {
        return Err(bad());
    }
    let n: i64 = format!("{whole}{rest:0<width$}", width = places as usize).parse().map_err(|_| bad())?;
    if n > crate::calc::MOST { Err(bad()) } else { Ok(if minus { -n } else { n }) }
}

/// The fields of `from` that are there, as the plugin stores them. Each has the name it gets and what kind of number it is.
pub fn fields(from: &Value, list: &[(&str, &str, Kind)], digits: u32) -> Out<Map<String, Value>> {
    let mut out = Map::new();
    for (name, to, kind) in list {
        let v = &from[*name];
        if from.get(*name).is_none() {
            continue;
        }
        let places = match kind {
            _ if v.is_null() => None,
            Kind::Same => None,
            Kind::Qty => Some(3),
            Kind::Price => Some(4),
            Kind::Amount => Some(digits),
            Kind::Rate => Some(2),
        };
        out.insert(to.to_string(), places.map_or(Ok(v.clone()), |p| steps(v, p, name).map(Value::from))?);
    }
    Ok(out)
}

#[derive(Clone, Copy)]
pub enum Kind {
    Same,
    Qty,
    Price,
    Amount,
    Rate,
}

/// Holds arguments against their schema: an unknown name or a wrong type is refused, and not passed over.
pub fn check(schema: &Value, v: &Value, at: &str) -> Out<()> {
    let types: Vec<&str> = schema["type"].as_array().map_or_else(|| schema["type"].as_str().into_iter().collect(), |a| a.iter().filter_map(Value::as_str).collect());
    let is = |t: &str| match t {
        "string" => v.is_string(),
        "integer" => v.is_i64() || v.is_u64(),
        "number" => v.is_number(),
        "boolean" => v.is_boolean(),
        "array" => v.is_array(),
        "object" => v.is_object(),
        "null" => v.is_null(),
        _ => true,
    };
    if !types.is_empty() && !types.iter().any(|t| is(t)) {
        return Err(tell(format!("`{at}` must be {}", types.iter().map(|t| match *t { "integer" => "a whole number", "number" => "a number", "string" => "a text", "boolean" => "true or false", "array" => "a list", "object" => "an object", t => t }).collect::<Vec<_>>().join(" or "))));
    }
    if let Some(all) = schema["enum"].as_array().filter(|all| !all.contains(v)) {
        return Err(tell(format!("`{at}` must be one of: {}", all.iter().map(|a| a.as_str().map_or_else(|| a.to_string(), String::from)).collect::<Vec<_>>().join(", "))));
    }
    if let (Some(props), Some(o)) = (schema["properties"].as_object(), v.as_object()) {
        for (k, x) in o {
            let here = if at.is_empty() { k.clone() } else { format!("{at}.{k}") };
            let of = props.get(k).ok_or_else(|| tell(format!("There is no `{here}` here. It takes: {}", props.keys().cloned().collect::<Vec<_>>().join(", "))))?;
            check(of, x, &here)?;
        }
    }
    if let Some(all) = v.as_array() {
        let most = schema["maxItems"].as_u64().unwrap_or(300) as usize;
        if all.len() > most {
            return Err(tell(format!("`{at}` takes {most} at most")));
        }
        for (n, x) in all.iter().enumerate() {
            check(&schema["items"], x, &format!("{at}[{n}]"))?;
        }
    }
    Ok(())
}

/// What to do about a refusal, where the text a person reads is about buttons.
const HINTS: &[(&str, &str)] = &[
    ("error.gone", "It is not there any more. Look it up again with the tool that reads it."),
    ("error.changed", "It was changed in the meantime. Read it again and decide anew."),
    ("error.vendor_needed", "Send `vendor`, the id or name of a vendor from purchase_management_vendors. A new one is added with purchase_management_edit_vendor."),
    ("error.item_needed", "Send `item`, the id, name or code of an item from purchase_management_items. A new one is added with purchase_management_edit_item."),
    ("error.day", "Send days as YYYY-MM-DD, and only days there are."),
    ("error.day_future", "The day is still to come. Send today or an earlier day as YYYY-MM-DD."),
    ("error.number", "A number is outside of what is possible there. Quantities are 0 to 999999999, rates 0 to 100, days 0 to 999."),
    ("error.terms", "`terms` is one of: now, days:<1 to 365>, month_end, next_month_end, next_month_day:<1 to 31>, or an empty text."),
    ("error.locked", "The order is locked. Unlock it first with the action `unlock` of purchase_management_edit_order."),
    ("error.order_cancelled", "The order is cancelled. Make it a draft again first with the action `reopen`."),
    ("error.order_first", "The order is not confirmed. Use the action `confirm` of purchase_management_edit_order first."),
    ("error.cancel_first", "Only what is cancelled can be deleted. Use the action `cancel` first."),
    ("error.has_bill", "There is a bill for this order. Cancel the bill first with purchase_management_edit_bill."),
    ("error.has_receipt", "Goods have come in already. Send them back first with the action `return` of purchase_management_edit_receipt."),
    ("error.has_payments", "There are payments on this bill. Delete them first with purchase_management_edit_payment."),
    ("error.line_fixed", "A line of a confirmed order cannot be deleted. Set its `qty` to 0."),
    ("error.item_fixed", "The item of a line of a confirmed order cannot be changed. Set the `qty` of the line to 0 and add a new one."),
    ("error.vendor_fixed", "The vendor of a confirmed order cannot be changed. Cancel it and create a new one."),
    ("error.no_lines", "The order has no line with an item and a quantity. Add `lines` first with the action `change`."),
    ("error.no_day", "The bill has no day. Set `head.day` with the action `change` first."),
    ("error.no_vendor", "The item has no vendor. Set `vendor` with the action `change` of purchase_management_edit_item first."),
    ("error.bill_posted", "The bill is posted. Make it a draft first with the action `reopen` of purchase_management_edit_bill."),
    ("error.bill_cancelled", "The bill is cancelled. Make it a draft first with the action `reopen` of purchase_management_edit_bill."),
    ("error.post_first", "The bill is a draft. Post it first with the action `post` of purchase_management_edit_bill."),
    ("error.pay_more", "That is more than what is left. Send an `amount` up to `left` of the bill."),
    ("error.nothing_to_bill", "Nothing of these orders waits for a bill. Goods have to be received first with purchase_management_edit_receipt."),
    ("error.nothing_short", "No item is short now, so there is nothing to order. purchase_management_short_items shows the rules."),
    ("error.vendor_used", "The vendor is used in documents and can only be hidden, with the action `hide`."),
    ("error.item_used", "The item is used in documents and can only be hidden, with the action `hide`."),
    ("error.there", "It is written down already. Change it, or add it again with the tool that adds one when it really is another."),
    ("error.code_taken", "Another item has this code. Send another `code`."),
    ("error.sample_mixed", "The sample and the person's own data do not go into one document. Use a vendor and items that are both with or both without `sample`."),
    ("error.receive_nothing", "All quantities are 0. Set what came with the action `change` first."),
    ("error.receipt_done", "This receipt is completed. Goods are sent back with the action `return`."),
    ("error.return_done", "Only a completed receipt can be returned. Use the action `complete` first."),
    ("error.return_more", "That is more than what came and was not sent back: see `returnable` of the lines of the receipt."),
    ("error.return_nothing", "Send `lines` with at least one `qty` above 0."),
    ("error.move_fixed", "This was made by a receipt or a return and cannot be changed. Return the goods, or use the action `count`."),
    ("error.merge_two", "There is nothing to merge. Send two or more requests of the same vendor that are not confirmed."),
    ("error.not_waiting", "The order does not wait for an approval. Read its `state` first."),
    ("error.line_joined", "The line belongs to an order already. Use the action `unmatch` first."),
    ("error.undo_gone", "This cannot be taken back any more. Change it back by hand."),
    ("error.undo_changed", "It was changed again since then. Change it back by hand."),
    ("error.currency_locked", "The currency cannot be changed while there are orders or bills of the person's own."),
    ("error.storage", "The storage of the plugin did not answer. Try once more."),
    ("error.nothing_to_chase", "The order has no goods still to come, so there is nothing to ask the vendor about."),
];

/// A refusal in English.
pub fn explain(cx: &Cx, e: Fault) -> Fault {
    if !e.1.starts_with("error.") {
        return e;
    }
    let hint = HINTS.iter().find(|h| h.0 == e.1).map(|h| h.1.to_string());
    Fault(USER_ERROR, hint.unwrap_or_else(|| cx.env.texts.t("en", &e.1, &[])))
}

/// A method of the storage, with refusals for the assistant.
pub fn ask(cx: &Cx, method: &str, a: &Value) -> Rpc {
    run(cx, method, a).map_err(|e| explain(cx, e))
}

/// Keys of refusals inside an answer, such as why something cannot be done now, as sentences.
pub fn say_why(cx: &Cx, v: &mut Value) {
    match v {
        Value::String(t) if t.starts_with("error.") => *v = json!(explain(cx, Fault(USER_ERROR, t.clone())).1),
        Value::Array(all) => all.iter_mut().for_each(|x| say_why(cx, x)),
        Value::Object(o) => o.values_mut().for_each(|x| say_why(cx, x)),
        _ => {}
    }
}

struct Named {
    table: &'static str,
    what: &'static str,
    /// Columns it can be called by.
    by: &'static [&'static str],
    tool: &'static str,
}

const ORDER: Named = Named { table: "orders", what: "order", by: &["number"], tool: "purchase_management_orders" };
const RECEIPT: Named = Named { table: "receipts", what: "receipt", by: &["number"], tool: "purchase_management_receipts" };
const BILL: Named = Named { table: "bills", what: "bill", by: &["number"], tool: "purchase_management_bills" };
const VENDOR: Named = Named { table: "vendors", what: "vendor", by: &["name"], tool: "purchase_management_vendors" };
const ITEM: Named = Named { table: "items", what: "item", by: &["code", "name"], tool: "purchase_management_items" };

fn named(cx: &Cx, of: &Named, v: &Value, arg: &str) -> Out<i64> {
    let none = |t: &str| tell(format!("There is no {} {t}. {} finds them.", of.what, of.tool));
    if let Some(id) = v.as_i64() {
        return if db::count(cx.c, &format!("SELECT count(*) FROM {} WHERE id = ?1", of.table), [id])? > 0 { Ok(id) } else { Err(none(&format!("with the id {id}"))) };
    }
    let Some(t) = v.as_str().map(str::trim).filter(|t| !t.is_empty()) else {
        return Err(tell(format!("Send `{arg}`: the id or {} of the {}. {} finds them.", of.by.join(" or "), of.what, of.tool)));
    };
    for by in of.by {
        let found = db::all(cx.c, &format!("SELECT id FROM {} WHERE {by} = ?1 COLLATE NOCASE ORDER BY id LIMIT 6", of.table), [t], |r| r.get::<_, i64>(0))?;
        match found[..] {
            [] => {}
            [id] => return Ok(id),
            _ => return Err(tell(format!("Several have `{t}` as their {by}. Send one of these ids: {}", found.iter().map(i64::to_string).collect::<Vec<_>>().join(", ")))),
        }
    }
    t.parse::<i64>().map_or_else(|_| Err(none(&format!("`{t}`"))), |id| named(cx, of, &json!(id), arg))
}

pub fn order(cx: &Cx, v: &Value) -> Out<i64> {
    named(cx, &ORDER, v, "order")
}
pub fn receipt(cx: &Cx, v: &Value) -> Out<i64> {
    named(cx, &RECEIPT, v, "receipt")
}
pub fn bill(cx: &Cx, v: &Value) -> Out<i64> {
    named(cx, &BILL, v, "bill")
}
pub fn vendor(cx: &Cx, v: &Value) -> Out<i64> {
    named(cx, &VENDOR, v, "vendor")
}
pub fn item(cx: &Cx, v: &Value) -> Out<i64> {
    named(cx, &ITEM, v, "item")
}

pub fn many(cx: &Cx, v: &Value, arg: &str, one: impl Fn(&Cx, &Value) -> Out<i64>) -> Out<Vec<i64>> {
    let all = v.as_array().filter(|a| !a.is_empty()).ok_or_else(|| tell(format!("Send `{arg}`: a list of 1 to 100 ids or numbers.")))?;
    let mut out = vec![];
    for x in all {
        let id = one(cx, x)?;
        if !out.contains(&id) {
            out.push(id);
        }
    }
    Ok(out)
}
