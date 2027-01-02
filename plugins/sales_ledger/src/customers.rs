use crate::check::{Wrong, ids, int};
use crate::cx::Cx;
use crate::owed::Book;
use crate::prefs::{self, Term};
use crate::rpc::{Out, Rpc, s, user};
use crate::{day, db, money};
use rusqlite::params;
use serde_json::{Value, json};
use std::collections::HashMap;

/// Two names with the same key are one name: `달팽이카페` is `(주)달팽이 카페`.
pub fn key(name: &str) -> String {
    let bare = ["(주)", "（주）", "㈜", "주식회사"].iter().fold(name.to_string(), |s, w| s.replace(w, ""));
    let key: String = bare.chars().filter(|c| c.is_alphanumeric() || *c == '+').flat_map(char::to_lowercase).collect();
    if key.is_empty() { name.trim().to_lowercase() } else { key }
}

pub struct Customer {
    pub id: i64,
    pub name: String,
    pub reg_no: String,
    pub owner: String,
    pub address: String,
    pub term: Term,
    pub limit: Option<i64>,
    pub discount: Option<i64>,
    /// Nothing may be dated before this day.
    pub opening_date: Option<String>,
}

pub fn find(cx: &Cx, id: i64) -> Out<Option<Customer>> {
    let sql = "SELECT id, name, reg_no, owner, address, term_kind, term_days, credit_limit, discount, opening_date FROM customers WHERE id = ?1";
    Ok(db::one(cx.c, sql, [id], |r| {
        Ok(Customer {
            id: r.get(0)?,
            name: r.get(1)?,
            reg_no: r.get(2)?,
            owner: r.get(3)?,
            address: r.get(4)?,
            term: Term { kind: r.get(5)?, days: r.get(6)? },
            limit: r.get(7)?,
            discount: r.get(8)?,
            opening_date: r.get(9)?,
        })
    })?)
}

/// `Customer` as the screen has it, by name. `books` are those of `owed::books` for the same `only`.
pub fn shown(cx: &Cx, only: Option<i64>, books: &HashMap<i64, Book>) -> Out<Vec<Value>> {
    let whose = |column: &str| if only.is_some() { format!("{column} = ?1") } else { "?1 IS NULL".into() };
    let sql = format!("SELECT customer_id, max(CASE WHEN is_return = 0 THEN date END), count(*) FROM sales WHERE {} GROUP BY customer_id", whose("customer_id"));
    let sold: HashMap<i64, (Option<String>, i64)> = db::all(cx.c, &sql, [only], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?.into_iter().collect();
    let sql = format!("SELECT customer_id, date, amount, amount > 0 AND method <> 'adjust' FROM payments WHERE {} ORDER BY date, id", whose("customer_id"));
    let mut paid: HashMap<i64, (Value, i64)> = HashMap::new();
    for (id, date, amount, real) in db::all(cx.c, &sql, [only], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, bool>(3)?)))? {
        let had = paid.entry(id).or_default();
        had.1 += 1;
        if real {
            had.0 = json!({ "date": date, "amount": amount });
        }
    }
    let sql = format!(
        "SELECT id, name, reg_no, owner, contact, phone, email, address, payers, term_kind, term_days, credit_limit, discount, opening, opening_date, memo, hidden, sample
         FROM customers WHERE {} ORDER BY name, id",
        whose("id")
    );
    let none = Book::default();
    Ok(db::all(cx.c, &sql, [only], |r| {
        let id: i64 = r.get(0)?;
        let text = |n: usize| r.get::<_, String>(n);
        let (book, sold, paid) = (books.get(&id).unwrap_or(&none), sold.get(&id), paid.get(&id));
        Ok(json!({
            "id": id, "name": text(1)?, "reg_no": text(2)?, "owner": text(3)?, "contact": text(4)?, "phone": text(5)?, "email": text(6)?, "address": text(7)?,
            "payers": serde_json::from_str::<Value>(&text(8)?).unwrap_or(json!([])), "term": { "kind": text(9)?, "days": r.get::<_, i64>(10)? },
            "limit": r.get::<_, Option<i64>>(11)?, "discount": r.get::<_, Option<i64>>(12)?,
            "opening": r.get::<_, Option<i64>>(13)?, "opening_date": r.get::<_, Option<String>>(14)?, "memo": text(15)?,
            "hidden": r.get::<_, bool>(16)?, "sample": r.get::<_, bool>(17)?,
            "balance": book.balance, "overdue": book.overdue(), "overdue_days": book.days(),
            "last_paid": paid.map(|p| &p.0), "last_sale": sold.and_then(|s| s.0.as_ref()), "deals": sold.map_or(0, |s| s.1) + paid.map_or(0, |p| p.1),
        }))
    })?)
}

/// Notes under `field` what keeps this from being a new name.
pub fn check_name(cx: &Cx, name: &str, id: Option<i64>, field: &str, wrong: &mut Wrong) -> Out<()> {
    if name.is_empty() {
        wrong.say(field, "bad.required");
    }
    wrong.long(field, name, 80);
    let same = "SELECT name FROM customers WHERE name_key = ?1 AND id IS NOT ?2";
    if let Some(has) = db::one(cx.c, same, params![key(name), id], |r| r.get::<_, String>(0))? {
        wrong.add(field, "bad.name_same", json!({ "name": has }));
    }
    Ok(())
}

/// A date someone wrote for a deal of this customer.
pub fn check_date(cx: &Cx, text: &str, who: Option<&Customer>, wrong: &mut Wrong) -> Option<chrono::NaiveDate> {
    let Some(date) = day::read(text) else {
        wrong.say("date", if text.is_empty() { "bad.required" } else { "bad.date" });
        return None;
    };
    if date > cx.today {
        wrong.say("date", "bad.date_late");
    }
    if let Some(first) = who.and_then(|w| w.opening_date.as_deref()).filter(|first| text < *first) {
        wrong.add("date", "bad.date_opening", json!({ "date": first }));
    }
    Some(date)
}

/// Null, or an amount up to what the ledger takes.
fn amount(args: &Value, field: &str, wrong: &mut Wrong) -> Option<i64> {
    if args[field].is_null() {
        return None;
    }
    let n = int(&args[field]);
    match n {
        None => wrong.say(field, "bad.number"),
        Some(n) if n.abs() > money::TOP => wrong.say(field, "bad.too_big"),
        _ => {}
    }
    n
}

fn payers(cx: &Cx, given: &Value, id: Option<i64>, wrong: &mut Wrong) -> Out<Vec<String>> {
    let mut out: Vec<String> = vec![];
    for payer in given.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::trim).filter(|p| !p.is_empty()) {
        if !out.iter().any(|had| key(had) == key(payer)) {
            wrong.long("payers", payer, 40);
            out.push(payer.into());
        }
    }
    if out.len() > 10 {
        wrong.say("payers", "bad.payers_many");
    }
    let others = "SELECT p.value, c.name FROM customers c, json_each(c.payers) p WHERE c.id IS NOT ?1";
    for (theirs, name) in db::all(cx.c, others, [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        if let Some(payer) = out.iter().find(|p| key(p) == key(&theirs)) {
            wrong.add("payers", "bad.payer_taken", json!({ "payer": payer, "name": name }));
        }
    }
    Ok(out)
}

const TEXTS: [(&str, usize); 7] = [("reg_no", 40), ("owner", 40), ("contact", 40), ("phone", 40), ("email", 120), ("address", 200), ("memo", 1000)];

pub fn save(cx: &Cx, args: &Value) -> Rpc {
    let id = int(&args["id"]);
    let has = |field: &str| args.get(field).is_some();
    let mut wrong = Wrong::default();
    let old: Option<(Option<i64>, Option<String>)> = match id {
        Some(id) => {
            let found = db::one(cx.c, "SELECT opening, opening_date FROM customers WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            Some(found.ok_or_else(|| user("error.gone"))?)
        }
        None => None,
    };
    let mut put: Vec<(&str, Value)> = vec![];
    if id.is_none() || has("name") {
        let name = s(args, "name");
        check_name(cx, &name, id, "name", &mut wrong)?;
        put.extend([("name_key", json!(key(&name))), ("name", json!(name))]);
    }
    for (field, most) in TEXTS.iter().filter(|(f, _)| has(f)) {
        let text = s(args, field);
        wrong.long(*field, &text, *most);
        put.push((field, json!(text)));
    }
    if has("payers") {
        put.push(("payers", json!(json!(payers(cx, &args["payers"], id, &mut wrong)?).to_string())));
    }
    let term = if has("term") { Term::read(&args["term"], &mut wrong) } else { old.is_none().then_some(prefs::get(cx.c)?.term) };
    if let Some(term) = term {
        put.extend([("term_kind", json!(term.kind)), ("term_days", json!(term.days))]);
    }
    if has("limit") {
        let limit = amount(args, "limit", &mut wrong);
        if limit.is_some_and(|n| n <= 0) {
            wrong.say("limit", "bad.limit");
        }
        put.push(("credit_limit", json!(limit)));
    }
    if has("discount") {
        let rate = int(&args["discount"]);
        if !args["discount"].is_null() && !rate.is_some_and(|r| (0..=money::WHOLE).contains(&r)) {
            wrong.say("discount", "bad.percent");
        }
        put.push(("discount", json!(rate)));
    }
    if has("opening") || has("opening_date") {
        let (was, was_on) = old.unwrap_or_default();
        let opening = if has("opening") { amount(args, "opening", &mut wrong) } else { was };
        let date = if has("opening_date") { s(args, "opening_date") } else { was_on.unwrap_or_default() };
        if opening.is_some() {
            check_opening_date(cx, id, &date, &mut wrong)?;
        }
        put.extend([("opening", json!(opening)), ("opening_date", json!(opening.map(|_| date)))]);
    }
    if !wrong.none() {
        return wrong.out();
    }
    let id = write(cx, "customers", id, &put)?;
    db::bump(cx.c)?;
    Ok(json!({ "id": id }))
}

fn check_opening_date(cx: &Cx, id: Option<i64>, date: &str, wrong: &mut Wrong) -> Out<()> {
    match day::read(date) {
        None => wrong.say("opening_date", if date.is_empty() { "bad.opening_date" } else { "bad.date" }),
        Some(d) if d > cx.today => wrong.say("opening_date", "bad.date_late"),
        Some(_) => {
            let first = "SELECT min(date) FROM (SELECT date FROM sales WHERE customer_id = ?1 UNION ALL SELECT date FROM payments WHERE customer_id = ?1)";
            let first: Option<String> = db::one(cx.c, first, [id], |r| r.get(0))?.flatten();
            if let Some(first) = first.filter(|f| f.as_str() < date) {
                wrong.add("opening_date", "bad.opening_after", json!({ "date": first }));
            }
        }
    }
    Ok(())
}

/// Adds a row, or changes the given columns of one. The column names are ours, never the caller's.
pub fn write(cx: &Cx, table: &str, id: Option<i64>, put: &[(&str, Value)]) -> Out<i64> {
    let values = put.iter().map(|(_, v)| match v {
        Value::Null => rusqlite::types::Value::Null,
        Value::Bool(b) => i64::from(*b).into(),
        Value::Number(n) => n.as_i64().unwrap_or_default().into(),
        v => v.as_str().unwrap_or_default().to_string().into(),
    });
    let names: Vec<&str> = put.iter().map(|(k, _)| *k).collect();
    let Some(id) = id else {
        let marks = vec!["?"; put.len()].join(", ");
        cx.c.execute(&format!("INSERT INTO {table} ({}) VALUES ({marks})", names.join(", ")), rusqlite::params_from_iter(values))?;
        return Ok(cx.c.last_insert_rowid());
    };
    let sets: String = names.iter().map(|k| format!("{k} = ?, ")).collect();
    let values = values.chain([id.into()]);
    cx.c.execute(&format!("UPDATE {table} SET {sets}edited = 1 WHERE id = ?"), rusqlite::params_from_iter(values))?;
    Ok(id)
}

pub fn hide(cx: &Cx, args: &Value) -> Rpc {
    set_hidden(cx, "customers", args)
}

pub fn set_hidden(cx: &Cx, table: &str, args: &Value) -> Rpc {
    let on = args["on"].as_bool().unwrap_or(true);
    let mut n = 0;
    for id in ids(args) {
        n += cx.c.execute(&format!("UPDATE {table} SET hidden = ?2, edited = 1 WHERE id = ?1 AND hidden <> ?2"), (id, on))?;
    }
    db::bump(cx.c)?;
    Ok(json!({ "n": n }))
}

const DEALS: &str = "SELECT (SELECT count(*) FROM sales WHERE customer_id = ?1) + (SELECT count(*) FROM payments WHERE customer_id = ?1)";

pub fn deals(cx: &Cx, args: &Value) -> Rpc {
    Ok(json!({ "deals": db::count(cx.c, DEALS, [int(&args["id"])])? }))
}

pub fn delete(cx: &Cx, args: &Value) -> Rpc {
    remove(cx, "customers", DEALS, args)
}

/// All of them, or none when one is used.
pub fn remove(cx: &Cx, table: &str, deals: &str, args: &Value) -> Rpc {
    let mut n = 0;
    for id in ids(args) {
        if db::count(cx.c, deals, [id])? > 0 {
            return Err(user("error.in_use"));
        }
        n += cx.c.execute(&format!("DELETE FROM {table} WHERE id = ?1"), [id])?;
    }
    if n == 0 {
        return Err(user("error.gone"));
    }
    db::bump(cx.c)?;
    Ok(json!({ "n": n }))
}
