//! Money that came in, which invoices it is for, and what a customer paid ahead.
use crate::bank::payer_key;
use crate::docs::{self, recount};
use crate::store::{Before, Where, begin, change, claim, currency, event, files_of, forget, id_of, ids_of, like, next_number, opened, page, problem, read, said, take_files, typed, usual_method};
use crate::{dates, money, people};
use chrono::NaiveDate;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::types::Value as Sql;
use plugin_kit::rusqlite::{Connection, params, params_from_iter};
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{App, Env, db, now_ms};

pub fn list(app: &App, a: &Value) -> Rpc {
    read(app, a, list_in)
}

pub fn get(app: &App, a: &Value) -> Rpc {
    let out = read(app, a, get_in)?;
    opened(app, "payment", out["id"].as_i64().unwrap_or(0))?;
    Ok(out)
}

pub fn blank(app: &App, a: &Value) -> Rpc {
    read(app, a, blank_in)
}

pub fn calc(app: &App, a: &Value) -> Rpc {
    read(app, a, calc_in)
}

pub fn save(app: &App, a: &Value) -> Rpc {
    change(app, a, save_in)
}

pub fn delete(app: &App, a: &Value) -> Rpc {
    change(app, a, delete_in)
}

pub fn effect(app: &App, a: &Value) -> Rpc {
    read(app, a, effect_in)
}

pub fn batch(app: &App, a: &Value) -> Rpc {
    change(app, a, batch_in)
}

pub fn credit_use(app: &App, a: &Value) -> Rpc {
    change(app, a, credit_use_in)
}

pub fn credit_back(app: &App, a: &Value) -> Rpc {
    change(app, a, credit_back_in)
}

/// What a customer paid and no invoice took yet.
pub fn credit_of(c: &Connection, customer: i64) -> Out<i64> {
    let sql = "SELECT coalesce((SELECT sum(amount + withheld) FROM payments WHERE customer_id = ?1), 0) - coalesce((SELECT sum(a.amount) FROM allocations a JOIN payments p ON p.id = a.payment_id WHERE p.customer_id = ?1), 0)";
    Ok(db::count(c, sql, [customer])?)
}

const LEFT: &str = "(p.amount + p.withheld - coalesce((SELECT sum(amount) FROM allocations a WHERE a.payment_id = p.id), 0))";
const USED: &str = "EXISTS (SELECT 1 FROM allocations a WHERE a.payment_id = p.id)";

pub fn list_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    let f = &a["filter"];
    let mut w = Where::default();
    for (key, sign) in [("from", ">="), ("to", "<=")] {
        let day = s(f, key);
        if !day.is_empty() {
            w.add(format!("p.date {sign} ?"), [dates::text(dates::parse(&day)?).into()]);
        }
    }
    for (key, column) in [("customer", "p.customer_id"), ("method", "p.method_id")] {
        if let Some(id) = id_of(&f[key]) {
            w.add(format!("{column} = ?"), [id.into()]);
        }
    }
    match s(f, "kind").as_str() {
        "invoice" => w.add(USED, []),
        "credit" => w.add(format!("NOT {USED}"), []),
        _ => {}
    }
    let q = s(a, "q");
    if !q.is_empty() {
        let found = "p.number LIKE ? ESCAPE '\\' OR p.ref LIKE ? ESCAPE '\\' OR p.payer LIKE ? ESCAPE '\\' OR k.display LIKE ? ESCAPE '\\'
            OR EXISTS (SELECT 1 FROM allocations a JOIN docs d ON d.id = a.invoice_id WHERE a.payment_id = p.id AND d.number LIKE ? ESCAPE '\\')";
        w.add(found, vec![Sql::Text(like(&q)); 5]);
    }
    let desc = if a["desc"].as_bool().unwrap_or(true) { "DESC" } else { "ASC" };
    let by = match s(a, "sort").as_str() {
        "number" => format!("length(p.number) {desc}, p.number"),
        "ref" => "p.ref COLLATE NOCASE".into(),
        "customer" => "k.display COLLATE NOCASE".into(),
        "method" => "m.name COLLATE NOCASE".into(),
        "amount" => "p.amount".into(),
        "kind" => USED.into(),
        "left" => LEFT.into(),
        _ => "p.date".into(),
    };
    let from = format!("FROM payments p JOIN customers k ON k.id = p.customer_id LEFT JOIN pay_methods m ON m.id = p.method_id {}", w.text());
    let (total, sum): (i64, i64) = c.prepare_cached(&format!("SELECT count(*), coalesce(sum(p.amount), 0) {from}"))?.query_row(params_from_iter(&w.args), |r| Ok((r.get(0)?, r.get(1)?)))?;
    let (limit, offset) = page(a);
    w.args.extend([limit.into(), offset.into()]);
    let sql = format!(
        "SELECT p.id, p.date, p.number, p.ref, p.customer_id, k.display, (SELECT json_group_array(number) FROM (SELECT DISTINCT d.number FROM allocations a JOIN docs d ON d.id = a.invoice_id WHERE a.payment_id = p.id ORDER BY d.date, d.id)),
            m.name, p.amount, {LEFT}, (SELECT count(*) FROM files f WHERE f.owner = 'payment' AND f.owner_id = p.id), p.sample, {USED}, p.fee, p.withheld, p.payer {from} ORDER BY {by} {desc}, p.date DESC, p.id DESC LIMIT ? OFFSET ?"
    );
    let rows = db::all(c, &sql, params_from_iter(&w.args), |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "date": r.get::<_, String>(1)?, "number": r.get::<_, String>(2)?, "ref": r.get::<_, String>(3)?, "customer": r.get::<_, i64>(4)?, "customer_name": r.get::<_, String>(5)?, "invoices": crate::store::json_of(&r.get::<_, String>(6)?),
            "method": r.get::<_, Option<String>>(7)?.unwrap_or_default(), "amount": r.get::<_, i64>(8)?, "left": r.get::<_, i64>(9)?, "files": r.get::<_, i64>(10)?, "sample": r.get::<_, bool>(11)?, "kind": if r.get::<_, bool>(12)? { "invoice" } else { "credit" },
            "fee": r.get::<_, i64>(13)?, "withheld": r.get::<_, i64>(14)?, "payer": r.get::<_, String>(15)? }))
    })?;
    Ok(json!({ "more": offset + (rows.len() as i64) < total, "rows": rows, "total": total, "sum": sum }))
}

pub fn get_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    let id = id_of(&a["id"]).ok_or_else(|| user("error.gone"))?;
    let digits = currency(c)?.1;
    let sql = format!("SELECT p.rev, p.number, p.customer_id, k.display, p.amount, p.fee, p.withheld, p.date, p.method_id, m.name, p.ref, p.memo, p.payer, p.sample, {LEFT} FROM payments p JOIN customers k ON k.id = p.customer_id LEFT JOIN pay_methods m ON m.id = p.method_id WHERE p.id = ?1");
    let mut out = db::one(c, &sql, [id], |r| {
        Ok(json!({ "id": id, "rev": r.get::<_, i64>(0)?, "number": r.get::<_, String>(1)?, "number_auto": false, "customer": r.get::<_, i64>(2)?, "customer_name": r.get::<_, String>(3)?, "amount": money::text(r.get(4)?, digits), "fee": money::text(r.get(5)?, digits),
            "withheld": money::text(r.get(6)?, digits), "date": r.get::<_, String>(7)?, "method": r.get::<_, Option<i64>>(8)?, "method_name": r.get::<_, Option<String>>(9)?.unwrap_or_default(), "ref": r.get::<_, String>(10)?, "memo": r.get::<_, String>(11)?,
            "payer": r.get::<_, String>(12)?, "sample": r.get::<_, bool>(13)?, "left": r.get::<_, i64>(14)? }))
    })?
    .ok_or_else(|| user("error.gone"))?;
    out["allocs"] = json!(db::all(c, "SELECT d.id, d.number, d.date, d.total, a.amount, a.credit, a.id, a.date FROM allocations a JOIN docs d ON d.id = a.invoice_id WHERE a.payment_id = ?1 ORDER BY d.date, d.id, a.id", [id], |r| {
        Ok(json!({ "invoice": r.get::<_, i64>(0)?, "number": r.get::<_, String>(1)?, "date": r.get::<_, String>(2)?, "total": r.get::<_, i64>(3)?, "amount": r.get::<_, i64>(4)?, "credit": r.get::<_, bool>(5)?, "alloc": r.get::<_, i64>(6)?, "used_at": r.get::<_, String>(7)? }))
    })?);
    out["files"] = json!(files_of(c, "payment", id)?);
    Ok(out)
}

// ---------- the form ----------

struct Open {
    id: i64,
    number: String,
    date: String,
    due: Option<String>,
    total: i64,
    /// What this payment could take: what is still to come, and what it already took.
    left: i64,
    mine: i64,
    draft: bool,
}

/// The invoices a payment of this customer can go to, the oldest first. Drafts only when the form names them.
fn open(c: &Connection, customer: i64, payment: i64, named: &[i64]) -> Out<Vec<Open>> {
    let named = named.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
    let sql = format!(
        "SELECT d.id, d.number, d.date, d.due, d.total, d.total - d.paid - d.lost + coalesce(m.sum, 0), coalesce(m.sum, 0), d.status = 'draft' FROM docs d
            LEFT JOIN (SELECT invoice_id, sum(amount) AS sum FROM allocations WHERE payment_id = ?2 GROUP BY invoice_id) m ON m.invoice_id = d.id
            WHERE d.kind = 'invoice' AND d.customer_id = ?1 AND (d.status = 'sent' AND d.lost_date IS NULL OR m.sum > 0 OR d.status = 'draft' AND d.id IN ({named})) AND d.total - d.paid - d.lost + coalesce(m.sum, 0) > 0
            ORDER BY d.date, length(d.number), d.number, d.id"
    );
    Ok(db::all(c, &sql, (customer, payment), |r| Ok(Open { id: r.get(0)?, number: r.get(1)?, date: r.get(2)?, due: r.get(3)?, total: r.get(4)?, left: r.get(5)?, mine: r.get(6)?, draft: r.get(7)? }))?)
}

struct Settled {
    form: Value,
    open: Vec<Open>,
    allocs: Vec<(i64, i64)>,
    amount: i64,
    fee: i64,
    withheld: i64,
    used: i64,
    full: i64,
    spread: bool,
    problems: Vec<Value>,
}

/// The amounts of the form by invoice. A list is what `pays.get` gives and holds whole numbers; a map holds typed text.
fn given_allocs(allocs: &Value, digits: u32) -> Vec<(i64, Out<i64>, String)> {
    if let Some(list) = allocs.as_array() {
        let mut out: Vec<(i64, i64)> = vec![];
        for one in list {
            let Some(id) = id_of(&one["invoice"]) else { continue };
            let n = match &one["amount"] {
                Value::String(text) => money::parse(text, digits).unwrap_or(0),
                n => n.as_i64().unwrap_or(0),
            };
            match out.iter_mut().find(|(i, _)| *i == id) {
                Some((_, sum)) => *sum = sum.saturating_add(n),
                None => out.push((id, n)),
            }
        }
        return out.into_iter().map(|(id, n)| (id, Ok(n), money::text(n, digits))).collect();
    }
    allocs.as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.parse().ok()?, typed(v)))).filter(|(_, text)| !text.is_empty()).map(|(id, text)| (id, money::parse(&text, digits), text)).collect()
}

/// Shares `money` out over the invoices in their order.
fn spread(open: &[&Open], money: i64) -> Vec<(i64, i64)> {
    let mut rest = money.max(0);
    open.iter().map(|o| { let take = rest.min(o.left); rest -= take; (o.id, take) }).filter(|(_, n)| *n > 0).collect()
}

fn settle(c: &Connection, env: &Env, a: &Value) -> Out<Settled> {
    let digits = currency(c)?.1;
    let mut form = a["payment"].clone();
    let how = s(a, "how");
    let only = id_of(&a["only"]);
    let mut problems = vec![];
    let mut number = |field: &str, text: &str| -> i64 {
        if text.is_empty() {
            return 0;
        }
        match money::parse(text, digits) {
            Ok(n) if (0..=money::TOP).contains(&n) => n,
            Ok(_) => { problems.push(problem(field, None, "bad.amount")); 0 }
            Err(e) => { problems.push(problem(field, None, &e.1)); 0 }
        }
    };
    let (amount_text, fee_text, withheld_text) = (typed(&form["amount"]), typed(&form["fee"]), typed(&form["withheld"]));
    let (mut amount, fee, withheld) = (number("amount", &amount_text), number("fee", &fee_text), number("withheld", &withheld_text));
    let bad = |field: &str| problems.iter().any(|p| p["field"] == field);
    let texts = [("amount", amount, &amount_text), ("fee", fee, &fee_text), ("withheld", withheld, &withheld_text)].map(|(field, n, text)| (field, if text.is_empty() || bad(field) { text.clone() } else { money::text(n, digits) }));
    for (field, text) in texts {
        form[field] = json!(text);
    }
    let given = given_allocs(&form["allocs"], digits);
    let mut named: Vec<i64> = given.iter().map(|(id, ..)| *id).collect();
    named.extend(only);
    let (from, to) = (s(a, "from"), s(a, "to"));
    let mut open = match id_of(&form["customer"]) {
        Some(customer) => open(c, customer, id_of(&form["id"]).unwrap_or(0), &named)?,
        None => vec![],
    };
    open.retain(|o| Some(o.id) == only || (from.is_empty() || o.date >= from) && (to.is_empty() || o.date <= to));
    let mut allocs: Vec<(i64, i64)> = vec![];
    let mut kept_text = Map::new();
    for (id, n, text) in given {
        let Some(line) = open.iter().position(|o| o.id == id) else {
            // Filtered out by the days: such a line takes nothing.
            if from.is_empty() && to.is_empty() && n != Ok(0) {
                problems.push(problem("alloc", None, "bad.alloc_gone"));
            }
            continue;
        };
        match n {
            Ok(n) if n < 0 => problems.push(problem("alloc", Some(line), "bad.amount")),
            Ok(n) => allocs.push((id, n)),
            Err(e) => {
                problems.push(problem("alloc", Some(line), &e.1));
                kept_text.insert(id.to_string(), json!(text));
            }
        }
    }
    let targets: Vec<&Open> = open.iter().filter(|o| only.is_none_or(|id| id == o.id)).collect();
    let full = (targets.iter().map(|o| o.left).fold(0, i64::saturating_add) - withheld).max(0);
    let money = amount.saturating_add(withheld);
    let mut did_spread = false;
    let amount_as_text = |n: i64| json!(money::text(n, digits));
    match how.as_str() {
        "auto" if a["touched"] != json!(true) => {
            allocs = spread(&targets, money);
            did_spread = !allocs.is_empty() && only.is_none();
        }
        "again" => {
            allocs = spread(&targets, money);
            did_spread = !allocs.is_empty();
        }
        "clear" => allocs.clear(),
        "full" if full > 0 => {
            amount = full;
            form["amount"] = amount_as_text(full);
            allocs = targets.iter().map(|o| (o.id, o.left)).collect();
        }
        "line" => {
            if let Some(o) = id_of(&a["line"]).and_then(|id| open.iter().find(|o| o.id == id)) {
                allocs.retain(|(id, _)| *id != o.id);
                allocs.push((o.id, o.left));
                if amount == 0 {
                    amount = (allocs.iter().map(|(_, n)| *n).fold(0, i64::saturating_add) - withheld).max(0);
                    form["amount"] = amount_as_text(amount);
                }
            }
        }
        _ => {}
    }
    if matches!(how.as_str(), "again" | "clear" | "full") || did_spread {
        kept_text.clear();
        problems.retain(|p| p["field"] != "alloc" && !(how == "full" && p["field"] == "amount"));
    }
    allocs.retain(|(_, n)| *n > 0);
    for (n, o) in open.iter().enumerate() {
        if allocs.iter().any(|(id, take)| *id == o.id && *take > o.left) {
            let mut p = problem("alloc", Some(n), "bad.alloc_left");
            p["vars"] = json!({ "left": said(c, env, o.left)?, "number": o.number });
            p["invoice"] = json!(o.id);
            problems.push(p);
        }
    }
    let used = allocs.iter().map(|(_, n)| *n).fold(0, i64::saturating_add);
    let money = amount.saturating_add(withheld);
    if fee > amount {
        problems.push(problem("fee", None, "bad.fee"));
    }
    if used > money {
        let mut p = problem("alloc", None, "bad.alloc_over");
        p["vars"] = json!({ "over": said(c, env, used - money)? });
        problems.push(p);
    }
    if withheld > used {
        problems.push(problem("withheld", None, "bad.withheld"));
    }
    for (id, n) in &allocs {
        kept_text.insert(id.to_string(), amount_as_text(*n));
    }
    form["allocs"] = Value::Object(kept_text);
    Ok(Settled { form, open, allocs, amount, fee, withheld, used, full, spread: did_spread, problems })
}

fn open_json(open: &[Open], today: NaiveDate) -> Vec<Value> {
    let late = |o: &Open| o.due.as_deref().filter(|_| !o.draft).and_then(|d| dates::parse(d).ok()).map_or(0, |d| (today - d).num_days().max(0));
    open.iter().map(|o| json!({ "id": o.id, "number": o.number, "date": o.date, "due": o.due, "late": late(o), "total": o.total, "left": o.left, "mine": o.mine, "draft": o.draft })).collect()
}

pub fn calc_in(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let t = settle(c, env, a)?;
    let today = dates::today();
    let money = t.amount.saturating_add(t.withheld);
    let future = dates::parse(&s(&t.form, "date")).is_ok_and(|d| d > today);
    Ok(json!({ "payment": t.form, "open": open_json(&t.open, today), "spread": t.spread, "amount": t.amount, "bank": t.amount - t.fee, "used": t.used, "left": (money - t.used).max(0), "over": (t.used - money).max(0), "full": t.full, "problems": t.problems, "future": future }))
}

pub fn blank_in(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let mut form = json!({ "number": next_number(c, "payment")?, "number_auto": true, "customer": null, "amount": "", "fee": "0", "withheld": "0", "date": dates::text(dates::today()), "method": usual_method(c)?, "ref": "", "memo": "", "payer": "", "allocs": {}, "files": [] });
    let (mut draft, mut only) = (false, None);
    if let Some(id) = id_of(&a["id"]) {
        form = get_in(c, env, &json!({ "id": id }))?;
    } else if let Some(id) = id_of(&a["invoice"]) {
        let (customer, raw): (i64, String) = db::one(c, "SELECT customer_id, status FROM docs WHERE id = ?1 AND kind = 'invoice'", [id], |r| Ok((r.get(0)?, r.get(1)?)))?.ok_or_else(|| user("error.gone"))?;
        form["customer"] = json!(customer);
        draft = raw == "draft";
        only = Some(id);
    } else if let Some(id) = id_of(&a["customer"]) {
        form["customer"] = json!(id);
    }
    let out = calc_in(c, env, &json!({ "payment": form, "how": if only.is_some() { "full" } else { "" }, "only": only }))?;
    Ok(json!({ "payment": out["payment"], "draft": draft, "open": out["open"], "full": out["full"] }))
}

// ---------- changes ----------

pub fn save_in(c: &Connection, env: &Env, a: &Value) -> Rpc {
    begin(c, env, None)?;
    let given = &a["payment"];
    let id = id_of(&given["id"]);
    let rev = a["rev"].as_i64().or_else(|| given["rev"].as_i64()).unwrap_or(0);
    let force = a["force"] == json!(true);
    let mut had: Option<String> = None;
    if let Some(id) = id {
        let now: Option<(i64, String)> = db::one(c, "SELECT rev, number FROM payments WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let Some((now, number)) = now else { return Ok(json!({ "ok": false, "problems": [], "conflict": { "changed": [], "gone": true } })) };
        if now != rev && !force {
            return Ok(json!({ "ok": false, "problems": [], "conflict": { "changed": docs::changed_since(c, "payment", id, rev)?, "gone": false } }));
        }
        had = Some(number);
    }
    let mut t = settle(c, env, &json!({ "payment": given }))?;
    let customer = id_of(&given["customer"]);
    let known = customer.map(|id| crate::store::exists(c, "customers WHERE id = ?1", &[id.into()])).transpose()?.unwrap_or(false);
    let mut problems = vec![];
    if !known {
        problems.push(problem("customer", None, "bad.need"));
    }
    if t.amount <= 0 && !t.problems.iter().any(|p| p["field"] == "amount") {
        problems.push(problem("amount", None, if typed(&given["amount"]).is_empty() { "bad.need" } else { "bad.amount" }));
    }
    let date = match dates::parse(&s(given, "date")) {
        Ok(d) => dates::text(d),
        Err(e) => { problems.push(problem("date", None, if s(given, "date").is_empty() { "bad.need" } else { &e.1 })); String::new() }
    };
    for (key, most) in [("ref", 100), ("memo", 5000), ("payer", 200)] {
        if s(given, key).chars().count() > most {
            problems.push(problem(key, None, "bad.long"));
        }
    }
    problems.append(&mut t.problems);
    let seen = |id: i64| a["lefts"][id.to_string()].as_i64();
    let moved: Vec<i64> = if force { vec![] } else { t.allocs.iter().map(|(id, _)| *id).filter(|id| seen(*id).is_some_and(|was| t.open.iter().any(|o| o.id == *id && o.left != was))).collect() };
    let gone: Vec<i64> = a["lefts"].as_object().into_iter().flatten().filter_map(|(k, _)| k.parse().ok()).filter(|id| !given["allocs"][i64::to_string(id)].is_null() && !t.open.iter().any(|o| o.id == *id)).collect();
    if !moved.is_empty() || !gone.is_empty() {
        return Ok(json!({ "ok": false, "problems": problems, "changed": moved.into_iter().chain(gone).collect::<Vec<_>>() }));
    }
    let drafts: Vec<i64> = t.open.iter().filter(|o| o.draft && t.allocs.iter().any(|(id, _)| *id == o.id)).map(|o| o.id).collect();
    if !drafts.is_empty() && a["send_draft"] != json!(true) {
        let line = t.open.iter().position(|o| o.id == drafts[0]);
        problems.push(problem("alloc", line, "bad.draft"));
    }
    if !problems.is_empty() {
        return Ok(json!({ "ok": false, "problems": problems }));
    }
    let number = s(given, "number");
    let auto = given["number_auto"].as_bool().unwrap_or(number.is_empty());
    let (number, renumbered) = match claim(c, "payment", &number, auto, had.as_deref(), id.is_none() && rev > 0)? {
        Ok(it) => it,
        Err(key) => return Ok(json!({ "ok": false, "problems": [problem("number", None, key)] })),
    };
    if !drafts.is_empty() {
        docs::status_in(c, env, &json!({ "ids": drafts, "to": "sent" }))?;
    }
    let at = now_ms();
    let new = id.is_none();
    let before = id.map(|id| get_in(c, env, &json!({ "id": id }))).transpose()?;
    let id = match id {
        Some(id) => id,
        None => {
            c.execute("INSERT INTO payments (number, customer_id, amount, date, rev, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, 0, ?5, ?5)", (&number, customer, t.amount, &date, at))?;
            c.last_insert_rowid()
        }
    };
    let method = if given.get("method").is_some() { id_of(&given["method"]) } else { usual_method(c)? };
    c.execute(
        "UPDATE payments SET number = ?2, customer_id = ?3, amount = ?4, fee = ?5, withheld = ?6, date = ?7, method_id = (SELECT id FROM pay_methods WHERE id = ?8), ref = ?9, memo = ?10, payer = ?11, rev = rev + 1, updated_at = ?12 WHERE id = ?1",
        params![id, number, customer, t.amount, t.fee, t.withheld, date, method, s(given, "ref"), s(given, "memo"), s(given, "payer"), at],
    )?;
    let touched = allocate(c, id, &t.allocs, &date)?;
    recount(c, &touched)?;
    take_files(c, env, "payment", id, &given["files"])?;
    for (invoice, amount) in t.allocs.iter().filter(|(i, n)| before.as_ref().is_none_or(|b| !b["allocs"].as_array().into_iter().flatten().any(|a| a["invoice"] == *i && a["amount"] == *n))) {
        event(c, "doc", *invoice, "payment", json!({ "payment": id, "number": number, "amount": amount }))?;
    }
    let now = get_in(c, env, &json!({ "id": id }))?;
    let changed: Vec<String> = before.iter().flat_map(|b| ["number", "customer", "amount", "fee", "withheld", "date", "method", "ref", "memo", "payer", "allocs", "files"].into_iter().filter(|k| b[*k] != now[*k])).map(|k| format!("event.field.{k}")).collect();
    event(c, "payment", id, if new { "created" } else { "changed" }, json!({ "rev": now["rev"], "fields": changed }))?;
    db::bump(c)?;
    Ok(json!({ "ok": true, "id": id, "number": number, "renumbered": renumbered, "left": t.amount + t.withheld - t.used }))
}

/// Makes the allocations of a payment what the form says. Rows that hold still the right sum stay, so that credit used later keeps its
/// day. Gives the invoices it touched.
fn allocate(c: &Connection, payment: i64, want: &[(i64, i64)], date: &str) -> Out<Vec<i64>> {
    let old: Vec<(i64, i64)> = db::all(c, "SELECT invoice_id, sum(amount) FROM allocations WHERE payment_id = ?1 GROUP BY invoice_id", [payment], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let mut touched: Vec<i64> = old.iter().map(|(id, _)| *id).collect();
    for (invoice, _) in old.iter().filter(|(id, _)| !want.iter().any(|(w, _)| w == id)) {
        c.execute("DELETE FROM allocations WHERE payment_id = ?1 AND invoice_id = ?2", (payment, invoice))?;
    }
    for (invoice, amount) in want {
        let had = old.iter().find(|(id, _)| id == invoice).map_or(0, |(_, n)| *n);
        if had == 0 {
            touched.push(*invoice);
        }
        if *amount > had {
            let first: Option<i64> = db::one(c, "SELECT id FROM allocations WHERE payment_id = ?1 AND invoice_id = ?2 AND credit = 0", (payment, invoice), |r| r.get(0))?;
            match first {
                Some(id) => c.execute("UPDATE allocations SET amount = amount + ?2 WHERE id = ?1", (id, amount - had))?,
                None => c.execute("INSERT INTO allocations (payment_id, invoice_id, amount, date) VALUES (?1, ?2, ?3, ?4)", (payment, invoice, amount - had, date))?,
            };
        }
        let mut less = had - amount;
        let rows: Vec<(i64, i64)> = db::all(c, "SELECT id, amount FROM allocations WHERE payment_id = ?1 AND invoice_id = ?2 ORDER BY credit DESC, id DESC", (payment, invoice), |r| Ok((r.get(0)?, r.get(1)?)))?;
        for (id, n) in rows {
            if less <= 0 {
                break;
            }
            if n <= less { c.execute("DELETE FROM allocations WHERE id = ?1", [id])? } else { c.execute("UPDATE allocations SET amount = amount - ?2 WHERE id = ?1", (id, less))? };
            less -= n;
        }
    }
    c.execute("UPDATE allocations SET date = ?2 WHERE payment_id = ?1 AND credit = 0", (payment, date))?;
    Ok(touched)
}

/// The invoices that get money back when payments go.
fn freed(c: &Connection, ids: &[i64]) -> Out<Vec<(i64, String, i64)>> {
    let list = ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
    let sql = format!("SELECT d.id, d.number, sum(a.amount) FROM allocations a JOIN docs d ON d.id = a.invoice_id WHERE a.payment_id IN ({list}) GROUP BY d.id ORDER BY d.date, d.id");
    Ok(db::all(c, &sql, [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?)
}

pub fn effect_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    let rows: Vec<Value> = freed(c, &ids_of(&a["ids"]))?.into_iter().map(|(id, number, amount)| json!({ "id": id, "number": number, "amount": amount })).collect();
    Ok(json!({ "rows": rows }))
}

/// Removes payments with what hangs on them, and gives their money back to the invoices.
pub fn remove(c: &Connection, env: &Env, ids: &[i64]) -> Out<usize> {
    let freed = freed(c, ids)?;
    let mut deleted = 0;
    for id in ids {
        let number: Option<String> = db::one(c, "SELECT number FROM payments WHERE id = ?1", [id], |r| r.get(0))?;
        let Some(number) = number else { continue };
        let invoices: Vec<(i64, i64)> = db::all(c, "SELECT invoice_id, sum(amount) FROM allocations WHERE payment_id = ?1 GROUP BY invoice_id", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        for (invoice, amount) in invoices {
            event(c, "doc", invoice, "payment_off", json!({ "number": number, "amount": amount }))?;
        }
        forget(c, env, "payment", *id)?;
        c.execute("DELETE FROM allocations WHERE payment_id = ?1", [id])?;
        deleted += c.execute("DELETE FROM payments WHERE id = ?1", [id])?;
    }
    recount(c, &freed.iter().map(|(id, ..)| *id).collect::<Vec<_>>())?;
    Ok(deleted)
}

pub fn delete_in(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let deleted = remove(c, env, &ids_of(&a["ids"]))?;
    if deleted > 0 {
        db::bump(c)?;
    }
    Ok(json!({ "deleted": deleted }))
}

/// Several payments at once: all of them, or none and the line that cannot be saved.
pub fn batch_in(c: &Connection, env: &Env, a: &Value) -> Rpc {
    begin(c, env, None)?;
    let rows = a["rows"].as_array().cloned().unwrap_or_default();
    if rows.is_empty() {
        return Err(user("bad.need"));
    }
    if rows.len() > 1000 {
        return Err(user("bad.too_many"));
    }
    let mut kept = Before::keep(c, &[])?;
    let mut invoices: Vec<i64> = rows.iter().flat_map(|r| r["allocs"].as_array().cloned().unwrap_or_default()).filter_map(|x| id_of(&x["invoice"])).collect();
    invoices.sort_unstable();
    invoices.dedup();
    for id in &invoices {
        kept.add(c, "docs", "id = ?1", json!(id))?;
    }
    c.execute_batch("SAVEPOINT batch")?;
    let last_event = db::count(c, "SELECT coalesce(max(id), 0) FROM comments", [])?;
    for (n, row) in rows.iter().enumerate() {
        let mut allocs = Map::new();
        for one in row["allocs"].as_array().into_iter().flatten() {
            if let Some(id) = id_of(&one["invoice"]) {
                allocs.insert(id.to_string(), json!(typed(&one["amount"])));
            }
        }
        let mut payment = json!({ "customer": row["customer"], "amount": row["amount"], "date": row["date"], "payer": row["payer"], "number": "", "number_auto": true, "allocs": allocs });
        for key in ["method", "ref", "memo", "fee", "withheld"].into_iter().filter(|k| !row[*k].is_null()) {
            payment[key] = row[key].clone();
        }
        let out = save_in(c, env, &json!({ "payment": payment, "send_draft": a["send_draft"] }))?;
        if out["ok"] != json!(true) {
            c.execute_batch("ROLLBACK TO batch; RELEASE batch")?;
            let p = &out["problems"][0];
            return Ok(json!({ "ok": false, "line": row["n"].as_i64().unwrap_or(n as i64), "key": if row["customer"].is_null() { json!("bad.need_customer") } else { p["key"].clone() }, "vars": p["vars"] }));
        }
        let id = out["id"].clone();
        kept.made("payments", "id = ?1", id.clone());
        kept.made("allocations", "payment_id = ?1", id);
        kept.made("used_numbers", "kind = 'payment' AND number = ?1", out["number"].clone());
        let (customer, payer) = (id_of(&row["customer"]).unwrap_or(0), s(row, "payer"));
        if row["learn"] == json!(true) && row["by_name"] != json!(true) && people::learn_payer(c, customer, &payer)? {
            kept.made("payers", "key = ?1", json!(payer_key(&payer)));
        }
    }
    let events: Vec<i64> = db::all(c, "SELECT id FROM comments WHERE id > ?1", [last_event], |r| r.get(0))?;
    for id in events {
        kept.made("comments", "id = ?1", json!(id));
    }
    c.execute_batch("RELEASE batch")?;
    Ok(json!({ "ok": true, "n": rows.len(), "undo": kept.token(c)? }))
}

pub fn credit_use_in(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let invoice = id_of(&a["invoice"]).ok_or_else(|| user("error.gone"))?;
    let sql = format!("SELECT d.customer_id, d.number, d.total - d.paid FROM docs d WHERE d.id = ?1 AND {}", docs::OPEN);
    let (customer, number, left): (i64, String, i64) = db::one(c, &sql, [invoice], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.ok_or_else(|| user("bad.not_open"))?;
    let amount = money::parse(&typed(&a["amount"]), currency(c)?.1)?;
    if amount <= 0 {
        return Err(user("bad.amount"));
    }
    if amount > left.min(credit_of(c, customer)?) {
        return Err(user("bad.credit_over"));
    }
    let mut kept = Before::keep(c, &[("docs", "id = ?1", json!(invoice))])?;
    let payments: Vec<(i64, i64)> = db::all(c, &format!("SELECT p.id, {LEFT} FROM payments p WHERE p.customer_id = ?1 ORDER BY p.date, p.id"), [customer], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let mut rest = amount;
    for (payment, free) in payments.into_iter().filter(|(_, free)| *free > 0) {
        let take = rest.min(free);
        if take == 0 {
            break;
        }
        c.execute("INSERT INTO allocations (payment_id, invoice_id, amount, date, credit) VALUES (?1, ?2, ?3, ?4, 1)", (payment, invoice, take, dates::text(dates::today())))?;
        kept.made("allocations", "id = ?1", json!(c.last_insert_rowid()));
        rest -= take;
    }
    recount(c, &[invoice])?;
    let line = event(c, "doc", invoice, "credit", json!({ "amount": amount, "number": number, "said": said(c, env, amount)? }))?;
    kept.made("comments", "id = ?1", json!(line));
    db::bump(c)?;
    Ok(json!({ "undo": kept.token(c)? }))
}

pub fn credit_back_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    let id = id_of(&a["alloc"]).ok_or_else(|| user("error.gone"))?;
    let (invoice, amount): (i64, i64) = db::one(c, "SELECT invoice_id, amount FROM allocations WHERE id = ?1 AND credit = 1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?.ok_or_else(|| user("error.gone"))?;
    let mut kept = Before::keep(c, &[("docs", "id = ?1", json!(invoice)), ("allocations", "id = ?1", json!(id))])?;
    c.execute("DELETE FROM allocations WHERE id = ?1", [id])?;
    recount(c, &[invoice])?;
    let line = event(c, "doc", invoice, "credit_back", json!({ "amount": amount }))?;
    kept.made("comments", "id = ?1", json!(line));
    db::bump(c)?;
    Ok(json!({ "undo": kept.token(c)? }))
}
