//! What was read from a text, kept until a person puts it into the ledger. Prices, sums and marks are worked out again on every look,
//! because the ledger can change in between.
use crate::customers::key;
use crate::cx::Cx;
use crate::reader::{Book, LETTERS, clip};
use crate::rpc::{Out, Rpc, opt, s, user};
use crate::{day, db, desk, items, money, owed, prefs, sales};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap};

/// Drafts that were put in and are still kept.
const KEPT: i64 = 20;
const MOST_LINES: usize = 50;

struct Row {
    id: i64,
    text: String,
    state: String,
    body: Value,
    made: Value,
    sample: bool,
}

fn row(c: &Connection, id: i64) -> Out<Row> {
    let parse = |t: String| serde_json::from_str(&t).unwrap_or(Value::Null);
    db::one(c, "SELECT id, text, state, body, made, sample FROM drafts WHERE id = ?1", [id], |r| {
        Ok(Row { id: r.get(0)?, text: r.get(1)?, state: r.get(2)?, body: parse(r.get(3)?), made: parse(r.get(4)?), sample: r.get(5)? })
    })?
    .ok_or_else(|| user("error.gone"))
}

fn asked(cx: &Cx, args: &Value) -> Out<Row> {
    row(cx.c, args["id"].as_i64().unwrap_or(0))
}

/// The draft while it can still be changed.
fn open(cx: &Cx, args: &Value) -> Out<Row> {
    Some(asked(cx, args)?).filter(|r| r.state == "ready").ok_or_else(|| user("error.changed"))
}

fn keep(cx: &Cx, id: i64, body: &Value) -> Out<()> {
    cx.c.execute("UPDATE drafts SET body = ?2 WHERE id = ?1", (id, body.to_string()))?;
    Ok(db::bump(cx.c)?)
}

fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v[k].as_array().map_or(&[], Vec::as_slice)
}

fn list_mut<'a>(v: &'a mut Value, k: &str) -> impl Iterator<Item = &'a mut Value> {
    v[k].as_array_mut().into_iter().flatten()
}

fn on(v: &Value) -> bool {
    v["on"] == true
}

fn int(v: &Value) -> i64 {
    v.as_i64().unwrap_or(0)
}

fn mark(level: &str, name: &str, vars: Value) -> Value {
    json!({ "level": level, "key": format!("draft.mark.{name}"), "vars": vars })
}

fn at_line(mut mark: Value, n: usize) -> Value {
    mark["line"] = json!(n);
    mark
}

// ---- reading

pub fn text_of(c: &Connection, id: i64) -> Out<String> {
    Ok(row(c, id)?.text)
}

/// Keeps the text and marks it as being read. Gives the draft's id and the name of this run.
pub fn begin(cx: &Cx, args: &Value) -> Out<(i64, String)> {
    let text = args["text"].as_str().unwrap_or_default();
    if text.trim().is_empty() {
        return Err(user("error.nothing"));
    }
    if text.chars().count() > LETTERS {
        return Err(user("error.too_long"));
    }
    if db::count(cx.c, "SELECT count(*) FROM drafts WHERE state = 'reading'", [])? > 0 {
        return Err(user("error.busy"));
    }
    // Only the untouched sample text makes sample entries: a changed one may hold the person's own.
    let sample = args["sample"] == true && desk::run(cx, "sample.text", &json!({}))?["text"].as_str().is_some_and(|t| t.trim() == text.trim());
    cx.c.execute("DELETE FROM drafts WHERE state IN ('ready', 'failed')", [])?;
    put_away(cx.c, None)?;
    let run = format!("{}-{}", std::process::id(), day::now_ms());
    cx.c.execute("INSERT INTO drafts (text, state, sample, run, at) VALUES (?1, 'reading', ?2, ?3, ?4)", (text, sample, &run, day::now_ms()))?;
    let id = cx.c.last_insert_rowid();
    db::bump(cx.c)?;
    Ok((id, run))
}

/// A draft that was put in is not shown any more, but it can still be taken back.
fn put_away(c: &Connection, id: Option<i64>) -> Out<()> {
    c.execute("UPDATE drafts SET made = json_set(made, '$.away', 1) WHERE state = 'applied' AND (?1 IS NULL OR id = ?1)", [id])?;
    Ok(())
}

/// Whether this run is still wanted.
pub fn waits(c: &Connection, id: i64, run: &str) -> Out<bool> {
    Ok(db::count(c, "SELECT count(*) FROM drafts WHERE id = ?1 AND run = ?2 AND state = 'reading'", (id, run))? > 0)
}

/// Keeps what an answer gave. `make` gets the names of the ledger and the usual way of tax.
pub fn answered(cx: &Cx, id: i64, run: &str, make: impl FnOnce(&Book, &str) -> Value) -> Out<()> {
    if !waits(cx.c, id, run)? {
        return Ok(());
    }
    let book = Book::read(cx.c)?;
    let mut body = make(&book, &prefs::get(cx.c)?.tax_mode);
    work_out(cx, &book, &mut body)?;
    cx.c.execute("UPDATE drafts SET state = 'ready', body = ?2, run = '' WHERE id = ?1", (id, body.to_string()))?;
    Ok(db::bump(cx.c)?)
}

pub fn failed(c: &Connection, id: i64, run: &str, why: &str) -> Out<()> {
    if c.execute("UPDATE drafts SET state = 'failed', error = ?3, run = '' WHERE id = ?1 AND run = ?2 AND state = 'reading'", (id, run, clip(why, 500)))? > 0 {
        db::bump(c)?;
    }
    Ok(())
}

/// Readings the last run of the app left behind have failed.
pub fn settle(c: &Connection) -> Out<()> {
    if c.execute("UPDATE drafts SET state = 'failed', error = 'the app closed', run = '' WHERE state = 'reading'", [])? > 0 {
        db::bump(c)?;
    }
    Ok(())
}

pub fn stop(cx: &Cx, args: &Value) -> Rpc {
    let r = asked(cx, args)?;
    if r.state == "reading" {
        cx.c.execute("UPDATE drafts SET state = 'failed', error = 'stopped', run = '' WHERE id = ?1", [r.id])?;
        db::bump(cx.c)?;
    }
    Ok(json!({}))
}

pub fn discard(cx: &Cx, args: &Value) -> Rpc {
    let r = asked(cx, args)?;
    if r.state == "applied" {
        put_away(cx.c, Some(r.id))?;
    } else {
        cx.c.execute("DELETE FROM drafts WHERE id = ?1", [r.id])?;
    }
    db::bump(cx.c)?;
    Ok(json!({}))
}

// ---- working out

/// The date of the sale that "the same as last time" means.
fn last_date(cx: &Cx, customer: i64) -> Out<Option<String>> {
    Ok(db::one(cx.c, "SELECT date FROM sales WHERE customer_id = ?1 AND is_return = 0 ORDER BY date DESC, seq DESC LIMIT 1", [customer], |r| r.get(0))?)
}

fn form(sale: &Value, lines: &[Value]) -> Value {
    json!({ "id": null, "customer_id": sale["customer_id"], "date": sale["date"], "tax_mode": sale["tax_mode"], "due": null, "memo": sale["memo"], "origin_id": null, "lines": lines })
}

/// "The same as last time" becomes the lines of that customer's last sale, with what the text asked otherwise.
fn copy_last(cx: &Cx, sale: &mut Value) -> Out<()> {
    if sale["same"] != true || sale["last_of"] == sale["customer_id"] && !sale["last_of"].is_null() {
        return Ok(());
    }
    let had = !sale["last_date"].is_null();
    sale["last_of"] = sale["customer_id"].clone();
    sale["last_date"] = Value::Null;
    let last = match sale["customer_id"].as_i64() {
        Some(id) => desk::run(cx, "sale.form", &json!({ "as": "last", "customer_id": id }))?,
        None => Value::Null,
    };
    if last.is_null() {
        if had {
            sale["lines"] = sale["own"].clone();
            if sale["text_tax"].is_null() {
                sale["tax_mode"] = json!(prefs::get(cx.c)?.tax_mode);
            }
        }
        return Ok(());
    }
    sale["last_date"] = json!(last_date(cx, int(&sale["customer_id"]))?);
    if sale["text_tax"].is_null() {
        sale["tax_mode"] = last["tax_mode"].clone();
    }
    let back = sale["back"] == true;
    let mut lines: Vec<Value> = list(&last, "lines")
        .iter()
        .map(|l| {
            json!({ "item_id": l["item_id"], "new_item": false, "plain": l["item_id"].is_null(), "said": l["name"], "name": l["name"], "spec": l["spec"], "unit": l["unit"], "linked": l["item_id"],
                "qty": l["qty"].as_i64().map(|q| if back { -q } else { q }), "price": l["price"], "by": "auto", "no_tax": l["no_tax"], "note": l["note"] })
        })
        .collect();
    // The usual price is the one of the last sale. Where it is not, the price of that sale counts as typed.
    let now = desk::run(cx, "sale.check", &form(sale, &lines))?;
    for (l, n) in lines.iter_mut().zip(list(&now, "lines")) {
        if n["price"] != l["price"] {
            (l["by"], l["copied"]) = (json!("hand"), l["item_id"].clone());
        }
    }
    for own in list(sale, "own") {
        let same = |l: &Value| if own["item_id"].is_null() { items::key(&s(l, "name"), "") == items::key(&s(own, "name"), "") } else { l["item_id"] == own["item_id"] };
        match lines.iter().position(same) {
            Some(n) if own["qty"] == 0 => drop(lines.remove(n)),
            Some(n) => {
                let l = &mut lines[n];
                ["said", "text_unit", "text_sum"].iter().for_each(|k| l[*k] = own[*k].clone());
                if !own["qty"].is_null() {
                    l["qty"] = own["qty"].clone();
                }
                if !own["price"].is_null() {
                    ["price", "by", "unsure", "read", "copied"].iter().for_each(|k| l[*k] = own[*k].clone());
                }
            }
            None if own["qty"] == 0 => {}
            None => lines.push(own.clone()),
        }
    }
    sale["lines"] = json!(lines);
    Ok(())
}

/// A name to make that is there by now becomes the one that is there; a link to something deleted is open again.
fn link_customer(book: &Book, v: &mut Value) {
    if v["customer_id"].as_i64().is_some_and(|id| book.customer(id).is_none()) {
        v["customer_id"] = Value::Null;
    }
    if v["customer_id"].is_null()
        && let Some(there) = opt(v, "new_customer").and_then(|n| book.named(&n))
    {
        v["customer_id"] = json!(there.id);
    }
    if !v["customer_id"].is_null() || opt(v, "new_customer").is_none() {
        v["new_customer"] = Value::Null;
    }
}

fn link_item(book: &Book, l: &mut Value) {
    if l["item_id"].as_i64().is_some_and(|id| book.item(id).is_none()) {
        l["item_id"] = Value::Null;
    }
    if l["item_id"].is_null() && l["new_item"] == true {
        let k = items::key(&s(l, "name"), &s(l, "spec"));
        l["item_id"] = json!(book.items.iter().find(|i| items::key(&i.name, &i.spec) == k).map(|i| i.id));
    }
    if let Some(i) = l["item_id"].as_i64().and_then(|id| book.item(id)) {
        (l["new_item"], l["plain"]) = (json!(false), json!(false));
        if l["linked"] != l["item_id"] {
            (l["linked"], l["name"], l["spec"], l["unit"], l["no_tax"]) = (json!(i.id), json!(i.name), json!(i.spec), json!(i.unit), json!(i.no_tax));
        }
    } else {
        l["linked"] = Value::Null;
    }
    // A copied price is of the copied item. Nobody typed it for this one.
    if !l["copied"].is_null() && l["copied"] != l["item_id"] {
        (l["by"], l["copied"]) = (json!("auto"), Value::Null);
    }
}

/// The marks of a day that both kinds have.
fn day_marks(cx: &Cx, book: &Book, v: &Value) -> Vec<Value> {
    let mut out = vec![];
    let date = day::read(&s(v, "date"));
    let opening = v["customer_id"].as_i64().and_then(|id| book.customer(id)).and_then(|c| c.opening_date);
    if date.is_none_or(|d| d > cx.today) {
        out.push(mark("fix", "date_late", json!({})));
    } else if let Some(first) = opening.filter(|first| date.is_some_and(|d| d < *first)) {
        out.push(mark("fix", "date_opening", json!({ "date": day::write(first) })));
    }
    if v["date_guess"] == true {
        out.push(mark("check", "date_guess", json!({})));
    }
    if v["customer_id"].is_null() && v["new_customer"].is_null() {
        out.insert(0, mark("fix", "customer", json!({})));
    }
    out
}

/// Whether it goes in. What is blocked never does; what is there already only when a person says so. `chosen` is the last tick of a person
/// and whether it was there already then: taken off stays off, put on counts only for what was seen.
fn decide(v: &mut Value, mut marks: Vec<Value>) {
    let has = |level: &str, name: &str| marks.iter().any(|m| m["level"] == level && (name.is_empty() || m["key"] == format!("draft.mark.{name}")));
    let (blocked, there) = (has("fix", ""), has("check", "there"));
    let goes = !blocked
        && match (v["chosen"]["on"].as_bool(), v["chosen"]["there"].as_bool()) {
            (Some(false), _) => false,
            (Some(true), Some(was)) if was == there => true,
            _ => !there,
        };
    marks.sort_by_key(|m| ["fix", "check", "info"].iter().position(|l| m["level"] == *l));
    (v["on"], v["blocked"], v["there"], v["marks"]) = (json!(goes), json!(blocked), json!(there), json!(marks));
}

/// Items and quantities, in any order.
fn goods(lines: impl Iterator<Item = (Option<i64>, String, i64)>) -> Vec<(Option<i64>, String, i64)> {
    let mut all: Vec<_> = lines.map(|(id, name, qty)| (id, if id.is_some() { String::new() } else { items::key(&name, "") }, qty)).collect();
    all.sort();
    all
}

/// Whether the same items were sold to this customer on this day already.
pub fn sold_already(cx: &Cx, sale: &Value) -> Out<bool> {
    let Some(customer) = sale["customer_id"].as_i64().filter(|_| !list(sale, "lines").is_empty()) else { return Ok(false) };
    let sql = "SELECT l.sale_id, l.item_id, l.name, l.qty FROM sales s JOIN sale_lines l ON l.sale_id = s.id WHERE s.customer_id = ?1 AND s.date = ?2";
    let mut by: BTreeMap<i64, Vec<(Option<i64>, String, i64)>> = BTreeMap::new();
    for (id, line) in db::all(cx.c, sql, (customer, s(sale, "date")), |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))? {
        by.entry(id).or_default().push(line);
    }
    let mine = goods(list(sale, "lines").iter().map(|l| (l["item_id"].as_i64(), s(l, "name"), int(&l["qty"]))));
    Ok(by.into_values().any(|lines| goods(lines.into_iter()) == mine))
}

/// `carton` and `cartons` are one unit.
fn same_unit(a: &str, b: &str) -> bool {
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    long.strip_prefix(short).is_some_and(|rest| ["", "s", "es"].contains(&rest))
}

fn work_out_sale(cx: &Cx, book: &Book, sale: &mut Value) -> Out<Value> {
    link_customer(book, sale);
    copy_last(cx, sale)?;
    list_mut(sale, "lines").for_each(|l| link_item(book, l));
    let now = desk::run(cx, "sale.check", &form(sale, list(sale, "lines")))?;
    let mut marks = day_marks(cx, book, sale);
    for (n, l) in list_mut(sale, "lines").enumerate() {
        let told = &now["lines"][n];
        if l["by"] != "hand" {
            (l["by"], l["price"], l["unsure"]) = (json!("auto"), told["price"].clone(), json!(false));
        }
        for k in ["from", "supply", "tax", "total"] {
            l[k] = told[k].clone();
        }
        if l["by"] == "hand" && !l["read"].is_null() && l["read"] == l["price"] {
            l["from"] = json!({ "kind": "text" });
        }
        let (qty, price) = (l["qty"].as_i64().filter(|q| *q != 0), l["price"].as_i64());
        if (l["item_id"].is_null() && l["new_item"] != true && l["plain"] != true) || s(l, "name").is_empty() {
            marks.push(at_line(mark("fix", "item", json!({})), n));
        }
        if qty.is_none_or(|q| q.abs() > money::TOP) {
            marks.push(at_line(mark("fix", "qty", json!({})), n));
        }
        if price.is_none_or(|p| sales::too_big(qty.unwrap_or(0), p) || (p < 0 && qty.is_some_and(|q| q < 0))) {
            marks.push(at_line(mark("fix", "price", json!({})), n));
        }
        if let Some(p) = price.filter(|_| l["unsure"] == true) {
            marks.push(at_line(mark("check", "number", json!({ "n": cx.price(p) })), n));
        }
        if let Some(sum) = l["text_sum"].as_i64().filter(|sum| int(&l["price"]).abs() != *sum * money::PRICE && ["supply", "total"].iter().all(|k| int(&l[*k]).abs() != *sum)) {
            marks.push(at_line(mark("check", "sum", json!({ "amount": sum })), n));
        }
        let of_item = l["item_id"].as_i64().and_then(|id| book.item(id)).map(|i| i.unit.clone()).unwrap_or_default();
        let of_text = s(l, "text_unit");
        if !of_text.is_empty() && !of_item.is_empty() && !same_unit(&key(&of_text), &key(&of_item)) {
            marks.push(at_line(mark("check", "unit", json!({ "text": of_text, "item": of_item })), n));
        }
    }
    let lines = list(sale, "lines");
    if lines.is_empty() {
        let none = sale["same"] == true && !sale["customer_id"].is_null() && sale["last_date"].is_null();
        marks.push(mark("fix", if none { "no_last" } else { "no_lines" }, json!({})));
    } else if lines.len() > MOST_LINES {
        marks.push(mark("fix", "lines_many", json!({})));
    }
    if !sale["last_date"].is_null() {
        marks.push(mark("info", "same_as_last", json!({ "date": sale["last_date"] })));
    }
    if sold_already(cx, sale)? {
        marks.push(mark("check", "there", json!({})));
    }
    for k in ["supply", "tax", "total"] {
        sale[k] = json!(int(&now[k]));
    }
    decide(sale, marks);
    Ok(now)
}

fn work_out_payment(cx: &Cx, book: &Book, pay: &mut Value) -> Out<()> {
    link_customer(book, pay);
    let mut marks = day_marks(cx, book, pay);
    let amount = pay["amount"].as_i64().filter(|a| *a != 0 && a.abs() <= money::TOP);
    if amount.is_none() {
        marks.push(mark("fix", "amount", json!({})));
    } else if pay["unsure"] == true {
        marks.push(mark("check", "number", json!({ "n": cx.bare(amount.unwrap_or(0)) })));
    }
    let payer = key(&s(pay, "payer"));
    let mut free = !payer.is_empty();
    if let (Some(id), Some(amount)) = (pay["customer_id"].as_i64(), amount) {
        let now = desk::run(cx, "payment.check", &json!({ "customer_id": id, "date": pay["date"], "amount": amount, "method": pay["method"], "sale_id": null }))?;
        if now["same"] == true {
            marks.push(mark("check", "there", json!({})));
        }
        if let Some(sale) = list(&now, "open").iter().find(|o| o["kind"] == "sale" && o["left"] == amount) {
            marks.push(mark("info", "same_amount", json!({ "date": sale["date"] })));
        }
    }
    // A name that already leads to a customer cannot be taught again.
    free &= !book.customers.iter().any(|c| key(&c.name) == payer || c.payers.iter().any(|p| key(p) == payer));
    let named = !pay["customer_id"].is_null() || opt(pay, "new_customer").is_some_and(|n| key(&n) != payer);
    pay["learn"] = json!(pay["picked"] == true && free && named);
    decide(pay, marks);
    Ok(())
}

/// Fills in everything that follows from the ledger and from what was read or typed.
fn work_out(cx: &Cx, book: &Book, body: &mut Value) -> Out<()> {
    let mut now = vec![];
    for sale in list_mut(body, "sales") {
        now.push(work_out_sale(cx, book, sale)?);
    }
    let mut paid: HashMap<i64, i64> = HashMap::new();
    for pay in list_mut(body, "payments") {
        work_out_payment(cx, book, pay)?;
        if on(pay) {
            *paid.entry(int(&pay["customer_id"])).or_default() += int(&pay["amount"]);
        }
    }
    let mut sold: HashMap<i64, i64> = HashMap::new();
    for (sale, now) in list_mut(body, "sales").zip(now) {
        let (total, customer) = (int(&sale["total"]), sale["customer_id"].as_i64());
        let limit = now["limit"].as_i64().filter(|_| total > 0);
        let over = customer.zip(limit).map_or(0, |(id, limit)| {
            let of = |m: &HashMap<i64, i64>| m.get(&id).copied().unwrap_or(0);
            (int(&now["balance"]) + of(&sold) - of(&paid) + total - limit).max(0)
        });
        sale["over"] = json!(over);
        if over > 0
            && let Some(marks) = sale["marks"].as_array_mut()
        {
            let at = marks.iter().position(|m| m["level"] == "info").unwrap_or(marks.len());
            marks.insert(at, mark("check", "over", json!({ "amount": over })));
        }
        if let Some(id) = customer.filter(|_| on(sale)) {
            *sold.entry(id).or_default() += total;
        }
    }
    Ok(())
}

fn worked(cx: &Cx, mut r: Row) -> Out<Row> {
    if r.state == "ready" {
        work_out(cx, &Book::read(cx.c)?, &mut r.body)?;
    }
    Ok(r)
}

fn shown(r: &Row) -> Value {
    let (sales, payments) = (list(&r.body, "sales"), list(&r.body, "payments"));
    let ready = r.state == "ready";
    json!({ "id": r.id, "text": r.text, "state": r.state, "nothing": ready && sales.is_empty() && payments.is_empty(), "lost": int(&r.body["lost"]), "unused": list(&r.body, "unused"), "sample": r.sample,
        "sales": sales, "payments": payments, "can_apply": ready && sales.iter().chain(payments).any(on),
        "applied": if r.state == "applied" { r.made["told"].clone() } else { Value::Null } })
}

/// One draft as the screen shows it. Null for one that was put in and put away.
pub fn get(cx: &Cx, args: &Value) -> Rpc {
    let r = asked(cx, args)?;
    if r.state == "applied" && !r.made["away"].is_null() {
        return Ok(Value::Null);
    }
    Ok(shown(&worked(cx, r)?))
}

// ---- changing

fn took(given: &Value, k: &str) -> Value {
    Value::from(given[k].as_i64())
}

/// The last tick of a person on a card, if there was one.
fn choice(given: &Value) -> Value {
    let c = &given["chosen"];
    if c["on"].is_boolean() { json!({ "on": c["on"], "there": c["there"] == true }) } else { Value::Null }
}

/// The customer of a card as the screen sent it. True when it is another one than before.
fn take_customer(was: &mut Value, given: &Value) -> bool {
    let id = took(given, "customer_id");
    let new = json!(if id.is_null() { opt(given, "new_customer").map(|n| clip(&n, 80)) } else { None });
    let other = id != was["customer_id"] || new != was["new_customer"];
    (was["customer_id"], was["new_customer"]) = (id, new);
    other
}

fn take_day(was: &mut Value, given: &Value) {
    let date = s(given, "date");
    if was["date"] != json!(date) {
        (was["date"], was["date_guess"]) = (json!(date), json!(false));
    }
}

fn take_line(was: &[Value], n: usize, given: &Value) -> Value {
    let said = s(given, "said");
    let old = was.get(n).filter(|w| s(w, "said") == said).or_else(|| was.iter().find(|w| !said.is_empty() && s(w, "said") == said)).unwrap_or(&Value::Null);
    let (id, qty, price) = (took(given, "item_id"), took(given, "qty"), took(given, "price"));
    let hand = given["by"] == "hand";
    json!({
        "new_item": id.is_null() && given["new_item"] == true, "plain": id.is_null() && given["new_item"] != true && given["plain"] == true, "said": said,
        "name": clip(&s(given, "name"), 80), "spec": clip(&s(given, "spec"), 60), "unit": clip(&s(given, "unit"), 10), "note": clip(&s(given, "note"), 100), "no_tax": given["no_tax"] == true,
        "linked": old["linked"], "read": old["read"], "copied": if old["price"] == price { old["copied"].clone() } else { Value::Null }, "text_sum": if old["qty"] == qty && old["price"] == price { old["text_sum"].clone() } else { Value::Null }, "text_unit": if old["qty"] == qty { old["text_unit"].clone() } else { json!("") },
        "unsure": hand && old["price"] == price && old["unsure"] == true, "by": if hand { "hand" } else { "auto" }, "item_id": id, "qty": qty, "price": price,
    })
}

/// Keeps what the screen has. Quotes, and what the text itself said, stay as they were read.
pub fn edit(cx: &Cx, args: &Value) -> Rpc {
    let mut r = open(cx, args)?;
    let of = |k: &str, was: &Value| list(args, k).iter().find(|g| g["key"] == was["key"]).cloned();
    for was in list_mut(&mut r.body, "sales") {
        let Some(given) = of("sales", was) else { continue };
        take_customer(was, &given);
        take_day(was, &given);
        let mode = s(&given, "tax_mode");
        if ["excluded", "included", "none"].contains(&mode.as_str()) {
            was["tax_mode"] = json!(mode);
        }
        (was["chosen"], was["memo"]) = (choice(&given), json!(clip(&s(&given, "memo"), 500)));
        if given["lines"].is_array() {
            was["lines"] = list(&given, "lines").iter().enumerate().map(|(n, l)| take_line(list(was, "lines"), n, l)).collect();
        }
    }
    for was in list_mut(&mut r.body, "payments") {
        let Some(given) = of("payments", was) else { continue };
        if take_customer(was, &given) {
            was["picked"] = json!(true);
        }
        take_day(was, &given);
        let amount = took(&given, "amount");
        if was["amount"] != amount {
            (was["amount"], was["unsure"]) = (amount, json!(false));
        }
        let method = s(&given, "method");
        if ["bank", "cash", "card", "other", "adjust"].contains(&method.as_str()) {
            was["method"] = json!(method);
        }
        (was["chosen"], was["remember"]) = (choice(&given), json!(given["remember"] == true));
        (was["payer"], was["memo"]) = (json!(clip(&s(&given, "payer"), 40)), json!(clip(&s(&given, "memo"), 200)));
    }
    finish(cx, r)
}

fn finish(cx: &Cx, r: Row) -> Rpc {
    let r = worked(cx, r)?;
    keep(cx, r.id, &r.body)?;
    Ok(shown(&r))
}

/// One choice for a name counts wherever the draft has that name.
pub fn pick(cx: &Cx, args: &Value) -> Rpc {
    let mut r = open(cx, args)?;
    let (what, said) = (s(args, "what"), s(args, "said"));
    let id = args["to"].as_i64();
    let new = args["to"] == "new";
    let same = |v: &Value, field: &str| if what == "item" { items::key(&s(v, field), "") == items::key(&said, "") } else { key(&s(v, field)) == key(&said) };
    if what == "item" {
        for sale in list_mut(&mut r.body, "sales") {
            for lines in ["lines", "own"] {
                for l in list_mut(sale, lines).filter(|l| same(l, "said")) {
                    let typed = if l["linked"].is_null() { opt(l, "unit") } else { None };
                    (l["item_id"], l["new_item"], l["plain"]) = (json!(id), json!(new), json!(args["to"] == "plain"));
                    if id.is_none() {
                        (l["name"], l["spec"], l["unit"], l["no_tax"]) = (json!(said), json!(""), typed.map_or_else(|| l["text_unit"].clone(), Value::from), json!(false));
                    }
                }
            }
        }
        return finish(cx, r);
    }
    for (kind, field) in [("sales", "said"), ("payments", "payer")] {
        for v in list_mut(&mut r.body, kind).filter(|v| same(v, field)) {
            (v["customer_id"], v["new_customer"]) = (json!(id), json!(new.then_some(&said)));
            v["picked"] = json!(true);
        }
    }
    finish(cx, r)
}

// ---- into the ledger and back

fn overdue(cx: &Cx) -> Out<i64> {
    Ok(owed::books(cx, None, None)?.values().map(owed::Book::overdue).sum())
}

/// A save that must not be refused. What is refused takes the whole draft back.
fn save(cx: &Cx, name: &str, args: &Value) -> Out<i64> {
    let out = desk::run(cx, name, args)?;
    out["id"].as_i64().ok_or_else(|| {
        eprintln!("{name} refused a draft: {out}");
        user("error.draft")
    })
}

/// Whether a person has changed it. Saving through `desk` marks it, and work of a draft must not count as theirs.
fn as_was(cx: &Cx, customer: i64, work: impl FnOnce() -> Out<i64>) -> Out<()> {
    let edited: i64 = db::count(cx.c, "SELECT edited FROM customers WHERE id = ?1", [customer])?;
    work()?;
    cx.c.execute("UPDATE customers SET edited = ?2 WHERE id = ?1", (customer, edited))?;
    Ok(())
}

pub fn apply(cx: &Cx, args: &Value) -> Rpc {
    let r = asked(cx, args)?;
    if r.state == "applied" {
        return Ok(shown(&r));
    }
    let mut r = worked(cx, open(cx, args)?)?;
    let (sales, payments): (Vec<&Value>, Vec<&Value>) = (list(&r.body, "sales").iter().filter(|v| on(v)).collect(), list(&r.body, "payments").iter().filter(|v| on(v)).collect());
    if sales.is_empty() && payments.is_empty() {
        let blocked = list(&r.body, "sales").iter().chain(list(&r.body, "payments")).any(|v| v["blocked"] == true);
        return Err(user(if blocked { "error.draft" } else { "error.nothing_on" }));
    }
    let before = overdue(cx)?;
    let mut taught: Vec<(Value, String)> = vec![];
    for p in payments.iter().filter(|p| p["learn"] == true && p["remember"] == true) {
        let who = if p["customer_id"].is_null() { json!(key(&s(p, "new_customer"))) } else { p["customer_id"].clone() };
        let payer = s(p, "payer");
        // One payer's name leads to one customer.
        if !taught.iter().any(|(_, t)| key(t) == key(&payer)) {
            taught.push((who, payer));
        }
    }
    let of = |who: &Value| taught.iter().filter(|t| t.0 == *who).map(|t| t.1.clone()).take(10).collect::<Vec<_>>();
    let mut customers: HashMap<String, i64> = HashMap::new();
    let mut made_customers = vec![];
    for name in sales.iter().chain(&payments).filter(|v| v["customer_id"].is_null()).map(|v| s(v, "new_customer")) {
        let k = key(&name);
        if let Entry::Vacant(free) = customers.entry(k) {
            let id = save(cx, "customer.save", &json!({ "name": name, "payers": of(&json!(free.key())) }))?;
            free.insert(id);
            made_customers.push(id);
        }
    }
    let who = |v: &Value| v["customer_id"].as_i64().or_else(|| customers.get(&key(&s(v, "new_customer"))).copied());
    let mut payers = vec![];
    let book = Book::read(cx.c)?;
    for c in &book.customers {
        let more: Vec<String> = of(&json!(c.id)).into_iter().take(10usize.saturating_sub(c.payers.len())).collect();
        if !more.is_empty() {
            let all: Vec<&String> = c.payers.iter().chain(&more).collect();
            as_was(cx, c.id, || save(cx, "customer.save", &json!({ "id": c.id, "payers": all })))?;
            payers.extend(more.iter().map(|p| json!({ "customer_id": c.id, "payer": p })));
        }
    }
    let mut goods: HashMap<String, i64> = HashMap::new();
    let mut made_items = vec![];
    let mut sale_ids = vec![];
    for sale in &sales {
        let mut lines = vec![];
        for l in list(sale, "lines") {
            let mut l = l.clone();
            if l["item_id"].is_null() && l["new_item"] == true {
                let k = items::key(&s(&l, "name"), &s(&l, "spec"));
                let id = match goods.get(&k) {
                    Some(id) => *id,
                    None => {
                        let id = save(cx, "item.save", &json!({ "name": l["name"], "spec": l["spec"], "unit": l["unit"], "no_tax": l["no_tax"] }))?;
                        goods.insert(k, id);
                        made_items.push(id);
                        id
                    }
                };
                l["item_id"] = json!(id);
            }
            // The price that was shown, even when an earlier sale of this draft changes the usual one.
            lines.push(json!({ "item_id": l["item_id"], "name": l["name"], "spec": l["spec"], "unit": l["unit"], "qty": l["qty"], "price": l["price"], "by": "hand", "no_tax": l["no_tax"], "note": l["note"] }));
        }
        let mut f = form(sale, &lines);
        (f["customer_id"], f["allow_over"]) = (json!(who(sale)), json!(true));
        sale_ids.push(save(cx, "sale.save", &f)?);
    }
    let mut payment_ids = vec![];
    for p in &payments {
        payment_ids.push(save(cx, "payment.save", &json!({ "customer_id": who(p), "date": p["date"], "amount": p["amount"], "method": p["method"], "sale_id": null, "payer": p["payer"], "memo": p["memo"], "allow_same": true }))?);
    }
    for (table, ids) in [("sales", &sale_ids), ("payments", &payment_ids), ("customers", &made_customers), ("items", &made_items)] {
        for id in ids {
            cx.c.execute(&format!("UPDATE {table} SET draft_id = ?2, sample = ?3, edited = 0 WHERE id = ?1"), (id, r.id, r.sample))?;
        }
    }
    let told = json!({ "sales": sale_ids.len(), "payments": payment_ids.len(), "customers": made_customers.len(), "items": made_items.len(), "before": before, "after": overdue(cx)?, "sale_ids": sale_ids });
    r.made = json!({ "sales": sale_ids, "payments": payment_ids, "customers": made_customers, "items": made_items, "payers": payers, "told": told });
    r.state = "applied".into();
    cx.c.execute("UPDATE drafts SET state = 'applied', body = ?2, made = ?3 WHERE id = ?1", (r.id, r.body.to_string(), r.made.to_string()))?;
    cx.c.execute("DELETE FROM drafts WHERE state = 'applied' AND id NOT IN (SELECT id FROM drafts WHERE state = 'applied' ORDER BY id DESC LIMIT ?1)", [KEPT])?;
    db::bump(cx.c)?;
    Ok(shown(&r))
}

/// Only the last draft that was put in can be taken back.
fn can_undo(cx: &Cx, r: &Row) -> Out<bool> {
    Ok(r.state == "applied" && db::count(cx.c, "SELECT count(*) FROM drafts WHERE state = 'applied' AND id > ?1", [r.id])? == 0)
}

/// Takes out what the draft made, except what a person changed and names other entries use. Gives how many stay.
fn take_back(cx: &Cx, r: &Row) -> Out<usize> {
    let ids = |k: &str| list(&r.made, k).iter().filter_map(Value::as_i64).collect::<Vec<_>>();
    let mut kept = 0;
    for (table, delete) in [("sales", "sale.delete"), ("payments", "payment.delete"), ("customers", "customer.delete"), ("items", "item.delete")] {
        let mut out = vec![];
        for id in ids(table) {
            let Some(edited) = db::one(cx.c, &format!("SELECT edited FROM {table} WHERE id = ?1 AND draft_id = ?2"), (id, r.id), |x| x.get::<_, bool>(0))? else { continue };
            let used = match table {
                "customers" => int(&desk::run(cx, "customer.deals", &json!({ "id": id }))?["deals"]) > 0,
                "items" => int(&desk::run(cx, "item.deals", &json!({ "id": id }))?["deals"]) > 0,
                _ => false,
            };
            if edited || used {
                kept += 1;
            } else {
                out.push(id);
            }
        }
        if !out.is_empty() {
            desk::run(cx, delete, &json!({ "ids": out }))?;
        }
        cx.c.execute(&format!("UPDATE {table} SET draft_id = NULL WHERE draft_id = ?1"), [r.id])?;
    }
    let book = Book::read(cx.c)?;
    for p in list(&r.made, "payers") {
        let (payer, Some(c)) = (s(p, "payer"), book.customer(int(&p["customer_id"]))) else { continue };
        if c.payers.contains(&payer) {
            let left: Vec<String> = Book::read(cx.c)?.customer(c.id).map(|c| c.payers.iter().filter(|x| **x != payer).cloned().collect()).unwrap_or_default();
            as_was(cx, c.id, || save(cx, "customer.save", &json!({ "id": c.id, "payers": left })))?;
        }
    }
    Ok(kept)
}

pub fn undo_check(cx: &Cx, args: &Value) -> Rpc {
    let r = asked(cx, args)?;
    if !can_undo(cx, &r)? {
        return Ok(json!({ "can": false, "kept": 0 }));
    }
    // Tried for real and rolled back, so the answer cannot differ from what taking back does.
    cx.c.execute_batch("SAVEPOINT undo_check")?;
    let kept = take_back(cx, &r);
    cx.c.execute_batch("ROLLBACK TO undo_check; RELEASE undo_check")?;
    Ok(json!({ "can": true, "kept": kept? }))
}

pub fn undo(cx: &Cx, args: &Value) -> Rpc {
    let r = asked(cx, args)?;
    if !can_undo(cx, &r)? {
        return Err(user("error.changed"));
    }
    let kept = take_back(cx, &r)?;
    cx.c.execute("UPDATE drafts SET state = 'ready', made = '{}' WHERE id = ?1", [r.id])?;
    db::bump(cx.c)?;
    Ok(json!({ "kept": kept }))
}
