//! Finds what the assistant names, says in English what was wrong, and gives amounts as people write them.
use crate::bank::payer_key;
use crate::money;
use crate::store::typed;
use plugin_kit::rpc::{Fault, Out, USER_ERROR};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::tell;
use plugin_kit::{Env, db};

/// What to send instead, for what goes wrong most.
const SEND: &[(&str, &str)] = &[
    ("bad.need", "is needed"),
    ("bad.number", "has to be a number such as \"1200.50\""),
    ("bad.sum", "cannot be worked out; send a number such as \"1200.50\""),
    ("bad.decimals", "has too many decimals: 4 at most for quantities and prices, 3 for percentages, as many as the currency has for other amounts"),
    ("bad.date", "has to be a day that exists, as YYYY-MM-DD"),
    ("bad.due_before", "is before the date of the document; send a later day"),
    ("bad.qty", "is out of range; send a smaller quantity"),
    ("bad.price", "has to be 0 or more; for a return use a negative quantity"),
    ("bad.percent", "has to be from 0 to 100"),
    ("bad.list_percent", "has to be from -100 to 1000"),
    ("bad.discount", "is more than the amount it is taken from"),
    ("bad.discount_return", "cannot be an amount on a line with a negative quantity; use a percentage"),
    ("bad.need_line", "needs at least one line with a name or detail, a quantity and a price"),
    ("bad.number_used", "is used by another one; send another number or leave it out"),
    ("bad.name_used", "is already the name of another one"),
    ("bad.email", "is not a mail address"),
    ("bad.long", "is too long"),
    ("bad.choice", "is none of the values allowed"),
    ("bad.void_edit", "cannot change while it is void; first `mark` it as draft"),
    ("bad.lost_first", "cannot change while it is written off; first use `undo_write_off`"),
    ("bad.paid_first", "has a payment on it; change or delete that payment first with quote_management_edit_payment"),
    ("bad.paid_customer", "cannot be another customer while a payment is on it; change that payment first"),
    ("bad.paid_total", "is less than what was already paid; change that payment first with quote_management_edit_payment"),
    ("bad.only_draft", "Only a draft can be marked as sent or issued"),
    ("bad.not_open", "Only an invoice that was sent and still has money to come can be changed this way"),
    ("bad.need_reason", "`reason` is needed"),
    ("bad.payer_taken", "is a payer name of another customer"),
    ("bad.total_negative", "is below 0; change the lines, discount or adjustment"),
    ("bad.tax_own", "has to be from 0 to the subtotal"),
    ("bad.rules_many", "can hold 5 rules at most"),
    ("bad.no_due", "Delivery notes have no due day"),
    ("bad.other_customer", "All of them have to be of the same customer"),
    ("error.gone", "There is none with this id. Read the list again for the right one"),
    ("error.mail_off", "No mail account is connected. The user connects one in the plugin's settings, or gets the PDF with quote_management_export and mails it"),
    ("error.mail_nobody", "`to` needs at least one mail address, 50 with cc and bcc at most"),
    ("error.mail_address", "One of the mail addresses is not valid"),
    ("error.mail_empty", "`subject` and `body` are needed"),
    ("error.mail_past", "`at` is over; send a later time or use `now`"),
    ("error.mail_void", "It is void and cannot be mailed"),
    ("error.sheet_none", "There is nothing to export with these arguments"),
    ("error.storage", "The storage could not be read or written. Try again"),
];

fn said(env: &Env, key: &str) -> String {
    SEND.iter().find(|(k, _)| *k == key).map_or_else(|| env.texts.t("en", key, &[]).trim_end_matches('.').to_string(), |(_, text)| text.to_string())
}

/// A text key as a sentence for the assistant. What is one already stays.
pub fn explain(env: &Env, e: Fault) -> Fault {
    let is_key = (e.1.starts_with("bad.") || e.1.starts_with("error.")) && !e.1.contains(' ');
    if e.0 == USER_ERROR && is_key { tell(format!("{}.", said(env, &e.1))) } else { e }
}

/// What a save refused, field by field.
pub fn refused(env: &Env, answer: &Value, at: &str) -> Fault {
    let mut all: Vec<String> = vec![];
    for p in answer["problems"].as_array().into_iter().flatten() {
        let field = p["field"].as_str().unwrap_or_default();
        let place = match p["line"].as_i64() {
            Some(n) if ["name", "qty", "price", "discount", "tax"].contains(&field) && !field.contains('.') => format!("lines[{n}].{field}"),
            Some(n) => format!("{field}[{n}]"),
            None => field.to_string(),
        };
        all.push(format!("`{at}{place}` {}", said(env, p["key"].as_str().unwrap_or("error.failed"))));
    }
    if !answer["conflict"].is_null() {
        all.push("it was changed at the same moment; read it again".into());
    }
    if !answer["changed"].is_null() {
        all.push("what is left on an invoice changed at the same moment; read it again".into());
    }
    let payments: Vec<&str> = answer["payments"].as_array().into_iter().flatten().filter_map(|p| p["number"].as_str()).collect();
    if !payments.is_empty() {
        all.push(format!("payments on it: {}", payments.join(", ")));
    }
    tell(format!("Nothing was saved: {}.", if all.is_empty() { "it could not be saved".into() } else { all.join("; ") }))
}

/// A kind of thing that is named by its id or by what it is called.
#[derive(Clone, Copy)]
pub enum Kind {
    Quote,
    Delivery,
    Invoice,
    AnyDoc,
    Payment,
    Customer,
    Item,
    PriceList,
    Staff,
    Tax,
    Method,
}

impl Kind {
    pub fn doc(kind: &str) -> Self {
        match kind {
            "quote" => Kind::Quote,
            "delivery" => Kind::Delivery,
            _ => Kind::Invoice,
        }
    }

    /// Its word, table, column of the name, condition, and where the assistant finds them.
    fn at(self) -> (&'static str, &'static str, &'static str, &'static str, &'static str) {
        match self {
            Kind::Quote => ("quote", "docs", "number", "kind = 'quote'", "quote_management_quotes"),
            Kind::Delivery => ("delivery note", "docs", "number", "kind = 'delivery'", "quote_management_deliveries"),
            Kind::Invoice => ("invoice", "docs", "number", "kind = 'invoice'", "quote_management_invoices"),
            Kind::AnyDoc => ("document", "docs", "number", "1", "quote_management_overview with `q`"),
            Kind::Payment => ("payment", "payments", "number", "1", "quote_management_payments"),
            Kind::Customer => ("customer", "customers", "display", "1", "quote_management_customers"),
            Kind::Item => ("item", "items", "name", "1", "quote_management_items"),
            Kind::PriceList => ("price list", "price_lists", "name", "1", "quote_management_price_lists"),
            Kind::Staff => ("person in charge", "staff", "name", "1", "quote_management_settings"),
            Kind::Tax => ("tax", "taxes", "name", "1", "quote_management_settings"),
            Kind::Method => ("way to be paid", "pay_methods", "name", "1", "quote_management_settings"),
        }
    }
}

/// The ids that go by a name.
fn named(c: &Connection, kind: Kind, name: &str) -> Out<Vec<(i64, String)>> {
    let (_, table, column, only, _) = kind.at();
    let exact = db::all(c, &format!("SELECT id, {column} FROM {table} WHERE {only} AND {column} = ?1 COLLATE NOCASE ORDER BY id"), [name], |r| Ok((r.get(0)?, r.get(1)?)))?;
    if !exact.is_empty() || !matches!(kind, Kind::Customer) {
        return Ok(exact);
    }
    let key = payer_key(name);
    let known = crate::reader::customers(c)?;
    Ok(known.into_iter().filter(|k| !key.is_empty() && k.keys.contains(&key)).map(|k| (k.id, k.name)).collect())
}

/// The id of the one thing `v` names, as an id or a name.
pub fn find(c: &Connection, kind: Kind, v: &Value, field: &str) -> Out<i64> {
    let (word, table, column, only, tool) = kind.at();
    let text = typed(v);
    if text.is_empty() {
        return Err(tell(format!("`{field}` is needed: the id or {} of a {word}", if column == "number" { "number" } else { "name" })));
    }
    let found = named(c, kind, &text)?;
    if let [(id, _)] = found[..] {
        return Ok(id);
    }
    if found.len() > 1 {
        let ids: Vec<String> = found.iter().take(10).map(|(id, name)| format!("{id} ({name})")).collect();
        return Err(tell(format!("`{field}`: several are called {text}. Send the id: {}", ids.join(", "))));
    }
    if let Ok(id) = text.parse::<i64>()
        && db::count(c, &format!("SELECT count(*) FROM {table} WHERE id = ?1 AND {only}"), [id])? > 0
    {
        return Ok(id);
    }
    let near = db::all(c, &format!("SELECT {column} FROM {table} WHERE {only} AND {column} LIKE ?1 ESCAPE '\\' ORDER BY id DESC LIMIT 5"), [format!("%{}%", text.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"))], |r| r.get::<_, String>(0))?;
    let hint = if near.is_empty() { String::new() } else { format!(" Close to it: {}.", near.join(", ")) };
    let add = match kind {
        Kind::Customer => " A new one is added with quote_management_edit_customer.",
        Kind::Staff | Kind::Tax | Kind::Method => " A new one is added with quote_management_edit_settings.",
        _ => "",
    };
    Err(tell(format!("`{field}`: there is no {word} {text}.{hint} They are listed by {tool}.{add}")))
}

/// The same, where nothing or "" stands for none.
pub fn find_or_none(c: &Connection, kind: Kind, v: &Value, field: &str) -> Out<Option<i64>> {
    if typed(v).is_empty() { Ok(None) } else { find(c, kind, v, field).map(Some) }
}

pub fn find_all(c: &Connection, kind: Kind, v: &Value) -> Out<Vec<i64>> {
    let all: Vec<&Value> = match v {
        Value::Array(all) => all.iter().collect(),
        Value::Null => vec![],
        one => vec![one],
    };
    if all.is_empty() || all.len() > 100 {
        return Err(tell("`ids` needs 1 to 100 of them"));
    }
    let mut out = vec![];
    for (n, one) in all.into_iter().enumerate() {
        let id = find(c, kind, one, &format!("ids[{n}]"))?;
        if !out.contains(&id) {
            out.push(id);
        }
    }
    Ok(out)
}

const AMOUNTS: &[&str] = &[
    "total", "left", "sum", "paid", "subtotal", "discount", "shipping", "adjust", "rounding", "amount", "receivable", "overdue", "today", "soon", "later", "credit", "billed", "received", "opening", "closing", "charged", "charge", "balance",
];

/// Whole amounts of the smallest unit become text in the usual one, so that the assistant reads no cents as dollars.
pub fn usual(v: &mut Value, digits: u32) {
    match v {
        Value::Array(all) => all.iter_mut().for_each(|x| usual(x, digits)),
        Value::Object(all) => {
            // `tax` is an amount in totals and an id in lines and customers. `total` of a list is how many there are.
            let sums = all.contains_key("subtotal") || (all.contains_key("rate") && !all.contains_key("hidden"));
            let counts = all.contains_key("rows");
            for (key, x) in all.iter_mut() {
                let amount = (AMOUNTS.contains(&key.as_str()) && !(counts && key == "total")) || (key == "tax" && sums);
                match x.as_i64().filter(|_| amount) {
                    Some(n) => *x = json!(money::text(n, digits)),
                    None => usual(x, digits),
                }
            }
        }
        _ => {}
    }
}
