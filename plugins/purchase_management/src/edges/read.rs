//! Reads what others wrote: bills, delivery notes, replies, price lists, requests and records of use. A reading runs apart from the
//! call that began it, waits in `drafts` until the person has looked at it, and is saved only by them.
use super::rules::{self, Scale};
use super::settle::{self, Known};
use super::{find, model, papers::rows, text, why};
use crate::app::run;
use crate::cx::{Cx, id_of};
use plugin_kit::db::{self, bump, count};
use plugin_kit::rpc::{Fault, Out, Rpc, lock, s, user};
use plugin_kit::rusqlite::params;
use plugin_kit::serde_json::{Value, from_str, json};
use plugin_kit::{App, now_ms};
use std::sync::{Arc, Mutex, Weak};

pub const KINDS: [&str; 6] = ["bill", "delivery", "reply", "prices", "request", "uses"];
const TABLES: [&str; 2] = ["items", "vendors"];
const LISTED: i64 = 50;

/// The running plugin, for work that goes on after its call has ended. Tests run several at once.
static APPS: Mutex<Vec<Weak<App>>> = Mutex::new(Vec::new());
/// Readings of this process that are still going on.
static GOING: Mutex<Vec<(std::path::PathBuf, i64)>> = Mutex::new(Vec::new());

pub fn remember(app: &Arc<App>) {
    let mut apps = lock(&APPS);
    apps.retain(|a| a.strong_count() > 0);
    if !apps.iter().any(|a| std::ptr::eq(a.as_ptr(), Arc::as_ptr(app))) {
        apps.push(Arc::downgrade(app));
    }
}

fn shared(app: &App) -> Option<Arc<App>> {
    lock(&APPS).iter().filter_map(Weak::upgrade).find(|a| std::ptr::eq(Arc::as_ptr(a), app))
}

/// What was being read when the plugin ended will not be finished any more.
pub fn give_up_old(app: &App) -> Out<()> {
    let db = app.env().db;
    let c = app.db()?;
    // Held until the end: a reading is written down and named here in one go.
    let going = lock(&GOING);
    for id in db::all(&c, "SELECT id FROM drafts WHERE state = 'reading'", [], |r| r.get::<_, i64>(0))? {
        if !going.contains(&(db.clone(), id)) {
            c.execute("UPDATE drafts SET state = 'failed', result = ?2 WHERE id = ?1 AND state = 'reading'", params![id, json!({ "why": "error.read_broken" }).to_string()])?;
        }
    }
    Ok(())
}

pub struct Done {
    state: &'static str,
    by: Option<&'static str>,
    why: String,
    pub result: Value,
}

impl Done {
    fn json(&self) -> Value {
        json!({ "by": self.by, "why": self.why, "result": self.result })
    }
}

fn scale(cx: &Cx, text: &str) -> Out<Scale> {
    Ok(Scale { digits: cx.digits()?, comma: find::comma_decimals(text) })
}

/// Reads with the model. What it cannot do, or gives nothing for, the rules try.
pub fn read_now(app: &App, who: &'static str, kind: &str, text: &str, target: Option<i64>) -> Out<Done> {
    let env = app.env();
    let c = app.db()?;
    let cx = Cx::new(&c, &env, who);
    let (known, scale) = (Known::new(&cx, kind, target, text)?, scale(&cx, text)?);
    let because = match model::ask(app, kind, text, &known, cx.today) {
        Ok(answer) => {
            let found = model::keep(kind, &answer, text, &known, scale, cx.today);
            if !settle::is_empty(&found) {
                return Ok(Done { state: "done", by: Some("model"), why: String::new(), result: settle::result(&cx, kind, text, &found, &known, None)? });
            }
            "error.read_nothing"
        }
        Err(e) => {
            eprintln!("reading: {e}");
            why(&e)
        }
    };
    let done = by_rules(&cx, kind, text, &known, scale, None)?;
    Ok(Done { why: because.into(), ..done })
}

fn by_rules(cx: &Cx, kind: &str, text: &str, known: &Known, scale: Scale, columns: Option<&Value>) -> Out<Done> {
    let table = rules::table(kind, text, columns, cx.today)?;
    let found = rules::read(kind, text, table.as_ref(), scale, cx.today);
    let result = settle::result(cx, kind, text, &found, known, table.as_ref())?;
    if settle::is_empty(&found) { Ok(Done { state: "failed", by: None, why: "error.read_nothing".into(), result }) } else { Ok(Done { state: "done", by: Some("rules"), why: String::new(), result }) }
}

fn kind_of(a: &Value, all: &[&'static str]) -> Out<&'static str> {
    all.iter().find(|k| a["kind"] == **k).copied().ok_or_else(|| user("error.failed"))
}

fn given(app: &App, a: &Value) -> Out<String> {
    let upload = s(a, "upload");
    if upload.is_empty() { text::clean(a["text"].as_str().unwrap_or_default()) } else { text::of_upload(app, &upload) }
}

/// The document a reading is about has to be there and still open for it.
fn target(cx: &Cx, kind: &str, a: &Value) -> Out<Option<i64>> {
    let Some(id) = a["target"].as_i64() else { return if kind == "reply" { Err(user("error.reply_order")) } else { Ok(None) } };
    let sql = match kind {
        "reply" => "SELECT count(*) FROM orders WHERE id = ?1",
        "delivery" => "SELECT count(*) FROM receipts WHERE id = ?1 AND state = 'open'",
        "prices" | "bill" => "SELECT count(*) FROM vendors WHERE id = ?1",
        _ => return Ok(None),
    };
    if count(cx.c, sql, [id])? == 0 { Err(user("error.gone")) } else { Ok(Some(id)) }
}

/// A text about a chosen vendor names it, also when the paper does not.
fn put_vendor(kind: &str, target: Option<i64>, result: &mut Value, cx: &Cx) -> Out<()> {
    if let (Some(id), "prices" | "bill", true) = (target, kind, result["vendor_id"].is_null()) {
        result["vendor_id"] = json!(id);
        if kind == "bill" {
            result["vendor"] = run(cx, "vendors.get", &json!({ "id": id }))?["vendor"]["name"].take();
        }
    }
    Ok(())
}

/// Reads for the assistant: the answer is the result, and nothing is kept.
pub fn look(app: &App, who: &'static str, kind: &str, given: &str, target: Option<i64>) -> Rpc {
    let text = text::clean(given)?;
    let env = app.env();
    let c = app.db()?;
    let cx = Cx::new(&c, &env, who);
    let mut done = if TABLES.contains(&kind) { by_rules(&cx, kind, &text, &Known::new(&cx, kind, None, &text)?, scale(&cx, &text)?, None)? } else { read_now(app, who, kind, &text, target)? };
    if done.state == "failed" {
        return Err(user(done.why));
    }
    put_vendor(kind, target, &mut done.result, &cx)?;
    let mut out = done.json();
    (out["kind"], out["text"]) = (json!(kind), json!(text));
    Ok(out)
}

pub fn start(app: &App, who: &'static str, a: &Value) -> Rpc {
    let kind = kind_of(a, &KINDS)?;
    let env = app.env();
    let target = target(&Cx::new(&app.db()?, &env, who), kind, a)?;
    let text = given(app, a)?;
    let app = shared(app).ok_or_else(|| user("error.failed"))?;
    let c = app.db()?;
    let going = {
        let mut all = lock(&GOING);
        c.execute("INSERT INTO drafts (kind, target, body, state, at) VALUES (?1, ?2, ?3, 'reading', ?4)", params![kind, target, text, now_ms()])?;
        all.push((env.db.clone(), c.last_insert_rowid()));
        all[all.len() - 1].clone()
    };
    let id = going.1;
    std::thread::spawn(move || {
        let work = std::panic::AssertUnwindSafe(|| read_now(&app, who, kind, &text, target));
        let done = std::panic::catch_unwind(work).unwrap_or_else(|_| Err(user("error.failed")));
        let mut done = done.unwrap_or_else(|Fault(_, why)| Done { state: "failed", by: None, why, result: Value::Null });
        let kept = app.db().and_then(|c| {
            put_vendor(kind, target, &mut done.result, &Cx::new(&c, &app.env(), who))?;
            // One that was stopped or dropped in the meantime stays so.
            Ok(c.execute("UPDATE drafts SET state = ?2, result = ?3 WHERE id = ?1 AND state = 'reading'", params![id, done.state, done.json().to_string()])?)
        });
        if let Err(e) = kept {
            eprintln!("reading not kept: {}", e.1);
        }
        lock(&GOING).retain(|g| *g != going);
    });
    Ok(json!({ "id": id }))
}

/// The same reading again when the person chose other columns: its text is there already.
pub fn table(app: &App, who: &'static str, a: &Value) -> Rpc {
    let all: Vec<&'static str> = KINDS.into_iter().chain(TABLES).collect();
    let kind = kind_of(a, &all)?;
    let env = app.env();
    let c = app.db()?;
    let cx = Cx::new(&c, &env, who);
    let target = target(&cx, kind, a)?;
    let text = given(app, a)?;
    let known = Known::new(&cx, kind, target, &text)?;
    let mut done = by_rules(&cx, kind, &text, &known, scale(&cx, &text)?, Some(&a["columns"]).filter(|c| c.is_array()))?;
    put_vendor(kind, target, &mut done.result, &cx)?;
    let before: Option<i64> = db::one(&c, "SELECT id FROM drafts WHERE kind = ?1 AND body = ?2 AND state <> 'reading' ORDER BY id DESC LIMIT 1", params![kind, text], |r| r.get(0))?;
    let kept = done.json().to_string();
    let id = if let Some(id) = before {
        c.execute("UPDATE drafts SET target = ?2, state = ?3, result = ?4, at = ?5 WHERE id = ?1", params![id, target, done.state, kept, now_ms()])?;
        id
    } else {
        c.execute("INSERT INTO drafts (kind, target, body, state, result, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", params![kind, target, text, done.state, kept, now_ms()])?;
        c.last_insert_rowid()
    };
    get(&cx, id)
}

pub fn get(cx: &Cx, id: i64) -> Rpc {
    let row = db::one(cx.c, "SELECT kind, target, state, result, body, at FROM drafts WHERE id = ?1", [id], |r| {
        let kept: Value = from_str(&r.get::<_, String>(3)?).unwrap_or(Value::Null);
        Ok(json!({ "id": id, "kind": r.get::<_, String>(0)?, "target": r.get::<_, Option<i64>>(1)?, "state": r.get::<_, String>(2)?, "by": kept["by"], "why": kept["why"].as_str().unwrap_or_default(),
            "result": kept["result"], "text": r.get::<_, String>(4)?, "at": r.get::<_, i64>(5)? }))
    })?;
    row.ok_or_else(|| user("error.gone"))
}

pub fn list(cx: &Cx) -> Rpc {
    let rows = db::all(cx.c, "SELECT id, kind, state, at, substr(body, 1, 200) FROM drafts ORDER BY id DESC LIMIT ?1", [LISTED], |r| {
        let body: String = r.get(4)?;
        let first: String = body.lines().next().unwrap_or_default().chars().take(80).collect();
        Ok(json!({ "id": r.get::<_, i64>(0)?, "kind": r.get::<_, String>(1)?, "state": r.get::<_, String>(2)?, "at": r.get::<_, i64>(3)?, "first": first }))
    })?;
    Ok(json!({ "rows": rows }))
}

/// The model goes on; what it answers is not kept.
pub fn stop(cx: &Cx, id: i64) -> Rpc {
    cx.c.execute("UPDATE drafts SET state = 'stopped' WHERE id = ?1 AND state = 'reading'", [id])?;
    Ok(json!({}))
}

pub fn drop_it(cx: &Cx, id: i64) -> Rpc {
    cx.c.execute("DELETE FROM drafts WHERE id = ?1", [id])?;
    Ok(json!({}))
}

/// `read.save`: what the person left of the result goes where it belongs, all of it or nothing.
pub fn save(app: &App, who: &'static str, a: &Value) -> Rpc {
    let env = app.env();
    // A change that needs an approval first is told as an answer, and nothing of it may stay.
    let mut waits = None;
    let out = app.write(|c| {
        let cx = Cx::new(c, &env, who);
        cx.fix_currency()?;
        let out = save_in(&cx, a)?;
        if out["needs_approval"] == true {
            waits = Some(out);
            return Err(user("error.needs_approval"));
        }
        Ok(out)
    });
    waits.map_or(out, Ok)
}

pub fn save_in(cx: &Cx, a: &Value) -> Rpc {
    let id = id_of(a, "id")?;
    let draft = get(cx, id)?;
    if draft["state"] == "reading" {
        return Err(user("error.still_reading"));
    }
    let kept = &draft["result"];
    let of = |key: &str| if a[key].is_null() { kept[key].clone() } else { a[key].clone() };
    let kind = s(&draft, "kind");
    let list = |key: &str| -> Out<Vec<Value>> {
        let Value::Array(all) = of(key) else { return Err(user("error.nothing_chosen")) };
        if all.is_empty() { Err(user("error.nothing_chosen")) } else if all.len() > rules::MOST_ROWS { Err(user("error.read_many")) } else { Ok(all) }
    };
    let out = match kind.as_str() {
        "bill" => {
            let bill = if a["bill"].is_object() { &a["bill"] } else { kept };
            json!({ "made": save_bill(cx, bill, &draft["text"], &kept["total"])? })
        }
        "delivery" => save_delivery(cx, id_of(&json!({ "id": of("receipt_id") }), "id").map_err(|_| user("error.choose_receipt"))?, &list("lines")?, a["missing"] != "keep")?,
        "reply" => save_reply(cx, id_of(&draft, "target")?, a, kept)?,
        "prices" => json!({ "made": { "n": save_prices(cx, &of("vendor_id"), &list("rows")?)? } }),
        "request" => json!({ "made": save_request(cx, &list("orders")?)? }),
        "uses" => {
            let rows: Vec<Value> = list("rows")?.iter().map(|r| json!({ "item_id": r["item_id"], "day": r["day"], "qty": r["qty"], "note": "" })).collect();
            if rows.iter().any(|r| !r["item_id"].is_i64()) {
                return Err(user("error.item_needed"));
            }
            json!({ "made": { "n": run(cx, "stock.use", &json!({ "rows": rows }))?["n"] } })
        }
        // Rows the person chose are saved as they are; without a choice nothing is written down twice.
        _ => save_table(cx, &kind, &list("rows")?, a["rows"].is_null())?,
    };
    if out["needs_approval"] != true {
        drop_it(cx, id)?;
        bump(cx.c)?;
    }
    Ok(out)
}

/// The fields of `v` that are named and filled.
fn only(v: &Value, names: &[&str]) -> Value {
    names.iter().filter(|n| !v[**n].is_null()).map(|n| (n.to_string(), v[*n].clone())).collect()
}

fn save_bill(cx: &Cx, bill: &Value, text: &Value, total: &Value) -> Rpc {
    if !bill["vendor_id"].is_i64() {
        return Err(user("error.vendor_needed"));
    }
    let mut args = only(bill, &["vendor_id", "vendor_ref", "day"]);
    if !s(bill, "due").is_empty() {
        args["due"] = bill["due"].clone();
    }
    (args["source"], args["read_total"]) = (text.clone(), if bill.get("total").is_some() { bill["total"].clone() } else { total.clone() });
    let line = |l: &Value| {
        let mut line = only(l, &["name", "item_id", "order_line_id", "qty", "unit", "price", "discount", "tax"]);
        for k in ["qty", "price"] {
            if line[k].is_null() {
                line[k] = json!(0);
            }
        }
        line
    };
    args["lines"] = rows(&bill["lines"]).map(line).collect();
    let made = run(cx, "bills.create", &args)?;
    Ok(json!({ "bill": made["bill"]["id"], "n": 1 }))
}

/// What waits in the receipt and is not in the note gets 0 with `clear`, else it stays as if all of it had come. The answer names it.
fn save_delivery(cx: &Cx, receipt: i64, lines: &[Value], clear: bool) -> Rpc {
    let mut sums: Vec<(i64, i64)> = vec![];
    for l in lines {
        let (Some(id), Some(qty)) = (l["receipt_line_id"].as_i64(), l["qty"].as_i64()) else { continue };
        // The same goods may stand in the note twice, in two boxes.
        match sums.iter_mut().find(|x| x.0 == id) {
            Some(x) => x.1 = x.1.saturating_add(qty),
            None => sums.push((id, qty)),
        }
    }
    if sums.is_empty() {
        return Err(user("error.nothing_chosen"));
    }
    let n = sums.len();
    let mut missing = vec![];
    for l in rows(&run(cx, "receipts.get", &json!({ "id": receipt }))?["receipt"]["lines"]) {
        let id = id_of(l, "id")?;
        if sums.iter().all(|x| x.0 != id) {
            missing.push(json!({ "name": l["name"], "unit": l["unit"], "due_qty": l["due_qty"], "qty": if clear { json!(0) } else { l["qty"].clone() } }));
            if clear {
                sums.push((id, 0));
            }
        }
    }
    crate::receipts::fill_read(cx, receipt, &sums)?;
    let receipt = run(cx, "receipts.get", &json!({ "id": receipt }))?["receipt"].take();
    Ok(json!({ "made": { "n": n }, "receipt": receipt, "not_in_note": missing }))
}

fn save_reply(cx: &Cx, order: i64, a: &Value, kept: &Value) -> Rpc {
    let ack = a.get("ack").unwrap_or(&kept["ack"]) == true;
    let changes = a["changes"].as_array().or(kept["changes"].as_array()).cloned().unwrap_or_default();
    if !ack && changes.is_empty() {
        return Err(user("error.nothing_chosen"));
    }
    if changes.len() > rules::MOST_ROWS * 3 {
        return Err(user("error.read_many"));
    }
    // One change moves others: the day of the order those of its lines, a quantity its price. So all are held against what the person
    // saw before the first is written, and each comes after the one that moves it.
    let mut steps = vec![];
    for c in &changes {
        let step = ["arrival", "qty", "price"].into_iter().position(|f| c["field"] == f).ok_or_else(|| user("error.failed"))?;
        let line = c["line_id"].as_i64();
        let now = match (line, step) {
            (Some(line), _) => db::one(cx.c, "SELECT arrival, qty, price FROM order_lines WHERE id = ?1 AND order_id = ?2", [line, order], |r| {
                Ok([json!(r.get::<_, String>(0)?), json!(r.get::<_, i64>(1)?), json!(r.get::<_, i64>(2)?)])
            })?
            .ok_or_else(|| user("error.gone"))?[step]
                .clone(),
            (None, 0) => json!(db::one(cx.c, "SELECT arrival FROM orders WHERE id = ?1", [order], |r| r.get::<_, String>(0))?.ok_or_else(|| user("error.gone"))?),
            _ => return Err(user("error.failed")),
        };
        if now != c["was"] && now != c["now"] {
            return Err(user("error.changed"));
        }
        steps.push((line.is_some(), step, c));
    }
    steps.sort_by_key(|s| (s.0, s.1));
    for (_, _, c) in steps {
        let (method, id) = c["line_id"].as_i64().map_or(("orders.set", order), |line| ("lines.set", line));
        let mut args = json!({ "id": id, "field": c["field"], "value": c["now"] });
        if !a["approver"].is_null() {
            args["approver"] = a["approver"].clone();
        }
        let out = run(cx, method, &args)?;
        if out["needs_approval"] == true {
            return Ok(out);
        }
    }
    if ack {
        run(cx, "orders.ack", &json!({ "id": order, "on": true }))?;
    }
    Ok(json!({ "made": { "orders": [order], "n": changes.len() + usize::from(ack) } }))
}

fn save_prices(cx: &Cx, vendor: &Value, list: &[Value]) -> Out<usize> {
    let vendor = vendor.as_i64().ok_or_else(|| user("error.vendor_needed"))?;
    let sample = count(cx.c, "SELECT count(*) FROM vendors WHERE id = ?1 AND sample = 1", [vendor])? > 0;
    let mut made: Vec<(String, i64)> = vec![];
    for r in list {
        let name = s(r, "name");
        let price = r["price"].as_i64().ok_or_else(|| user("error.price_missing"))?;
        // A new item with prices for several quantities is one item.
        let item = r["item_id"].as_i64().or_else(|| made.iter().find(|m| m.0 == name).map(|m| m.1));
        let item = match item {
            Some(id) => id,
            None => {
                let new = run(cx, "items.save", &json!({ "name": name, "cost": price }))?["item"]["id"].as_i64().ok_or_else(|| user("error.failed"))?;
                cx.c.execute("UPDATE items SET vendor_id = ?2, sample = ?3 WHERE id = ?1", params![new, vendor, i64::from(sample)])?;
                made.push((name, new));
                new
            }
        };
        let min = r["min_qty"].as_i64().unwrap_or(0);
        let old = settle::listed(cx, vendor, item, min)?;
        let args = |p: Option<&settle::Listed>| {
            let code = Some(s(r, "code")).filter(|c| !c.is_empty()).or_else(|| p.map(|p| p.code.clone())).unwrap_or_default();
            let lead = r["lead_days"].as_i64().or(p.map(|p| p.lead_days)).unwrap_or(0);
            json!({ "vendor_id": vendor, "item_id": item, "min_qty": p.map_or(min, |p| p.min_qty), "price": price, "lead_days": lead, "vendor_code": code })
        };
        if old.is_empty() {
            run(cx, "prices.save", &args(None))?;
        }
        for p in &old {
            let mut args = args(Some(p));
            args["id"] = json!(p.id);
            run(cx, "prices.save", &args)?;
        }
    }
    Ok(list.len())
}

fn save_request(cx: &Cx, orders: &[Value]) -> Rpc {
    let mut made = vec![];
    for o in orders {
        let vendor = o["vendor_id"].as_i64().ok_or_else(|| user("error.vendor_needed"))?;
        let mut lines = vec![];
        for l in rows(&o["lines"]) {
            let item = l["item_id"].as_i64().ok_or_else(|| user("error.item_needed"))?;
            lines.push(json!({ "item_id": item, "qty": l["qty"].as_i64().ok_or_else(|| user("error.qty_missing"))? }));
        }
        if lines.is_empty() {
            return Err(user("error.nothing_chosen"));
        }
        let order = run(cx, "orders.create", &json!({ "vendor_id": vendor, "lines": lines }))?["order"].take();
        if !s(o, "arrival").is_empty() {
            run(cx, "orders.set", &json!({ "id": order["id"], "field": "arrival", "value": o["arrival"] }))?;
        }
        made.push(order["id"].clone());
    }
    Ok(json!({ "orders": made, "n": made.len() }))
}

/// Rows of a list of items or vendors. One that does not fit, such as a code that is taken, does not keep the others out.
fn save_table(cx: &Cx, kind: &str, list: &[Value], only_new: bool) -> Rpc {
    let (mut n, mut refused) = (0, vec![]);
    for r in list {
        if only_new && rows(&r["check"]).any(|c| c == "there") {
            refused.push(json!({ "name": r["name"], "error": "error.there" }));
            continue;
        }
        cx.c.execute_batch("SAVEPOINT entry")?;
        let saved = if kind == "vendors" {
            run(cx, "vendors.save", &only(r, &["name", "contact", "email", "phone", "address", "tax_id"])).map(drop)
        } else {
            save_item(cx, r)
        };
        match saved {
            Ok(()) => n += 1,
            Err(Fault(_, error)) => {
                cx.c.execute_batch("ROLLBACK TO entry")?;
                refused.push(json!({ "name": r["name"], "error": error }));
            }
        }
        cx.c.execute_batch("RELEASE entry")?;
    }
    if n == 0 {
        return Err(user(refused[0]["error"].as_str().unwrap_or("error.failed")));
    }
    Ok(json!({ "made": { "n": n }, "refused": refused }))
}

fn save_item(cx: &Cx, r: &Value) -> Out<()> {
    let mut item = only(r, &["name", "code", "category", "cost", "tax"]);
    if !s(r, "unit").is_empty() {
        item["unit"] = r["unit"].clone();
    }
    let id = run(cx, "items.save", &item)?["item"]["id"].take();
    if let Some(stock) = r["stock"].as_i64().filter(|n| *n != 0) {
        run(cx, "stock.count", &json!({ "item_id": id, "qty": stock }))?;
    }
    Ok(())
}
