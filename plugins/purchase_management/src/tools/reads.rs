//! The tools that read.
use super::shape::{Kind, ask, bill, check, dec, explain, fields, human, item, many, order, receipt, say_why, vendor};
use crate::cx::Cx;
use crate::edges::{self, read};
use crate::{dates, start};
use chrono::NaiveDate;
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, s};
use plugin_kit::rusqlite::types::Value as Cell;
use plugin_kit::rusqlite::{params, params_from_iter};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{done, tell};
use plugin_kit::App;

const GIVEN: i64 = 500;

pub fn run(app: &App, name: &str, a: &Value) -> Rpc {
    let tool = super::TOOLS.iter().find(|t| t.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
    let a = if a.is_null() { &json!({}) } else { a };
    check(&json!({ "type": "object", "properties": (tool.props)() }), a, "")?;
    if let Some(k) = tool.need.iter().find(|k| a[**k].is_null()) {
        return Err(tell(format!("`{name}` needs `{k}`")));
    }
    let env = app.env();
    let c = app.db()?;
    let cx = Cx::new(&c, &env, "ai");
    let digits = cx.digits()?;
    let what = name.strip_prefix("purchase_management_").unwrap_or(name);
    // What another plugin gets has its amounts in the smallest unit of the currency, as every plugin gives them.
    if super::GIVES.contains(&name) {
        return given(&cx, what, a);
    }
    match what {
        "read_text" => return read_text(app, &cx, a),
        "save_file" => return save_file(app, &cx, a),
        "orders" if !a["mail"].is_null() => return mail(app, &cx, a),
        "items" if a["from_inventory"] == true => {
            let mut v = edges::call(app, "ai", "inventory.items", a).map_err(|e| explain(&cx, e))?;
            human(&mut v, digits);
            return done(if v["there"] == true { "Items of the inventory plugin. `item_id` is set where one was taken over already; the others are taken with `take_from_inventory` of purchase_management_edit_item." } else { "The inventory plugin is not there." }, v);
        }
        _ => {}
    }
    let (said, mut v) = match what {
        "overview" => overview(&cx)?,
        "orders" => orders(&cx, a)?,
        "suggest" => suggest(&cx, a)?,
        "short_items" => short_items(&cx, a)?,
        "receipts" => receipts(&cx, a)?,
        "bills" => bills(&cx, a)?,
        "payments" => payments(&cx, a)?,
        "owed" => owed(&cx, a)?,
        "vendors" => vendors(&cx, a)?,
        "items" => items(&cx, a)?,
        "prices" => prices(&cx, a)?,
        "stock" => stock(&cx, a)?,
        "report" => return report(&cx, a, digits),
        "settings" => ("The settings.".into(), {
            let mut own = start::own_json(&cx.own()?);
            own["tax_percent"] = dec(own["tax"].take().as_i64().unwrap_or(0), 2);
            own.as_object_mut().map(|o| o.remove("tax"));
            own["names"] = edges::call(app, "ai", "people", &json!({})).map_err(|e| explain(&cx, e))?["names"].take();
            own["currency_can_change"] = json!(ask(&cx, "state", &json!({}))?["currency_locked"] == false);
            own
        }),
        _ => return Err(tell(format!("unknown tool: {name}"))),
    };
    say_why(&cx, &mut v);
    human(&mut v, digits);
    done(said, v)
}

fn page(a: &Value) -> (i64, i64) {
    (a["offset"].as_i64().unwrap_or(0).max(0), a["limit"].as_i64().unwrap_or(20).clamp(1, 100))
}

fn put(to: &mut Value, more: Value) {
    if let (Some(to), Value::Object(more)) = (to.as_object_mut(), more) {
        to.extend(more);
    }
}

fn overview(cx: &Cx) -> Out<(String, Value)> {
    let state = ask(cx, "state", &json!({}))?;
    let mut orders = ask(cx, "orders.summary", &json!({}))?;
    for who in ["all", "mine"] {
        let days = orders["days"][who].take();
        orders["days"][who] = days.as_i64().map_or(Value::Null, |n| dec(n, 1));
    }
    orders["days_until_confirmed"] = orders["days"].take();
    let mut v = json!({ "today": state["today"], "currency": state["currency"], "sample_data": state["sample"], "own_data": state["empty"] == false && (state["sample"] == false || state["mixed"] == true),
        "short_items": state["counts"]["need"], "late_receipts": state["counts"]["late"], "bills": ask(cx, "bills.summary", &json!({}))? });
    orders.as_object_mut().map(|o| o.remove("days"));
    put(&mut v, orders);
    Ok(("How purchasing stands. `tiles`: orders by what they wait for, `on_time` in percent, `bills`: what is late, due today, due within a week, and drafts.".into(), v))
}

fn filter(cx: &Cx, a: &Value) -> Rpc {
    let (offset, limit) = page(a);
    let mut f = json!({ "offset": offset, "limit": limit });
    for (from, to) in [("q", "q"), ("tile", "tile"), ("mine", "mine"), ("star", "star"), ("states", "states"), ("to_bill", "tobill"), ("group", "group"), ("group_key", "key"), ("unpaid", "unpaid"), ("show", "show"), ("category", "category"), ("days", "days")] {
        if !a[from].is_null() {
            f[to] = a[from].clone();
        }
    }
    for (key, from, to) in [("deadline", "deadline_from", "deadline_to"), ("confirmed", "confirmed_from", "confirmed_to")] {
        if !a[from].is_null() || !a[to].is_null() {
            f[key] = json!([s(a, from), s(a, to)]);
        }
    }
    if !a["vendor"].is_null() {
        f["vendor_id"] = json!(vendor(cx, &a["vendor"])?);
    }
    Ok(f)
}

fn listed(what: &str, v: &Value) -> String {
    format!("{} of {} {what}.", v["rows"].as_array().map_or(0, Vec::len), v["n"])
}

fn orders(cx: &Cx, a: &Value) -> Out<(String, Value)> {
    if !a["order"].is_null() {
        let id = order(cx, &a["order"])?;
        let mut v = ask(cx, "orders.get", &json!({ "id": id }))?["order"].take();
        if a["past_prices"] == true {
            v["past_prices"] = ask(cx, "orders.prices", &json!({ "order_id": id }))?["items"].take();
        }
        return Ok((format!("Order {}. `next` is the step it waits for.", v["number"].as_str().unwrap_or_default()), v));
    }
    if !a["merging"].is_null() {
        let v = ask(cx, "orders.merge_plan", &json!({ "ids": many(cx, &a["merging"], "merging", order)? }))?;
        return Ok(("What `merge` of purchase_management_edit_order would do: `gone` are cancelled, `left` stay as they are.".into(), v));
    }
    let f = filter(cx, a)?;
    if !a["day_from"].is_null() || !a["day_to"].is_null() {
        let mut f = f;
        (f["from"], f["to"]) = (a["day_from"].clone(), a["day_to"].clone());
        let v = ask(cx, "orders.calendar", &f)?;
        return Ok(("Orders by `day`: the deadline until they are confirmed, the day the goods are expected after that.".into(), v));
    }
    let v = ask(cx, "orders.list", &f)?;
    Ok((listed("orders", &v), v))
}

fn mail(app: &App, cx: &Cx, a: &Value) -> Rpc {
    let id = order(cx, &a["order"])?;
    let method = if a["mail_written_anew"] == true { "orders.mail_ai" } else { "orders.mail" };
    let v = edges::call(app, "ai", method, &json!({ "id": id, "kind": a["mail"], "lang": a["mail_lang"] })).map_err(|e| explain(cx, e))?;
    done("The text of the mail. Nothing was sent: this plugin cannot send mail. After it went out, use the action `send` of purchase_management_edit_order.", v)
}

fn suggest(cx: &Cx, a: &Value) -> Out<(String, Value)> {
    let how = |id: i64| json!({ "order_id": id, "on": true, "basis": a["basis"], "days": a["days"], "pct": a["percent"], "q": s(a, "q"), "category": s(a, "category"), "all": a["all_items"] == true });
    let mut v = if !a["order"].is_null() {
        ask(cx, "catalog.get", &how(order(cx, &a["order"])?))?
    } else {
        let id = vendor(cx, &a["vendor"])?;
        // The suggestion is worked out for an order. One that is taken back at once stands in for it.
        cx.c.execute_batch("SAVEPOINT stand_in")?;
        let v = ask(cx, "orders.create", &json!({ "vendor_id": id })).and_then(|o| ask(cx, "catalog.get", &how(o["order"]["id"].as_i64().unwrap_or(0))));
        cx.c.execute_batch("ROLLBACK TO stand_in; RELEASE stand_in")?;
        let mut v = v?;
        v["order"] = Value::Null;
        v
    };
    let (offset, limit) = page(a);
    let mut cards: Vec<Value> = v["cards"].take().as_array().cloned().unwrap_or_default();
    for c in &mut cards {
        let months = c["months"].take();
        c["months"] = json!(months[0].as_f64().unwrap_or(1.0) / months[1].as_f64().unwrap_or(1.0));
    }
    let n = cards.len();
    v["items"] = cards.into_iter().skip(offset as usize).take(limit as usize).collect();
    v["n"] = json!(n);
    v["percent"] = v["pct"].take();
    for k in ["pct", "cards", "categories"] {
        v.as_object_mut().map(|o| o.remove(k));
    }
    Ok(("Suggested quantities: `used` in `months` months gives `per_month`; for `days` days and `percent` of it, less `stock` and `coming`, rounded up. `total` is what all of it costs. `put_suggested` of purchase_management_edit_order puts them into an order.".into(), v))
}

fn short_items(cx: &Cx, a: &Value) -> Out<(String, Value)> {
    let days = a["days"].as_i64().map_or_else(|| start::need_days(cx), Ok)?;
    if !a["item"].is_null() {
        let id = item(cx, &a["item"])?;
        let mut v = ask(cx, "need.info", &json!({ "item_id": id, "days": days }))?;
        let own = ["basis", "percent", "daily", "min_days", "gap_days"].iter().any(|k| !a[*k].is_null());
        if own {
            let mut args = fields(a, &[("basis", "basis", Kind::Same), ("percent", "pct", Kind::Same), ("daily", "daily", Kind::Qty), ("min_days", "min_days", Kind::Same), ("gap_days", "gap_days", Kind::Same)], 0)?;
            args.insert("item_id".into(), json!(id));
            v["suggest"] = ask(cx, "need.suggest", &Value::Object(args))?;
        }
        v["forecast"] = ask(cx, "need.forecast", &json!({ "item_id": id, "days": days }))?["points"].take();
        return Ok(("`path`: the days from ordering to receiving. `suggest`: lowest and highest stock that fit the use. `forecast`: the stock on the days it changes.".into(), v));
    }
    let mut f = filter(cx, a)?;
    f["days"] = json!(days);
    if a["show"].is_null() {
        f["show"] = json!("short");
    }
    let mut v = ask(cx, "need.list", &f)?;
    let (offset, limit) = page(a);
    let rows = v["rows"].as_array().cloned().unwrap_or_default();
    let counts = v["n"].take();
    let n = rows.len();
    v = json!({ "counts": counts, "without_vendor": v["no_vendor"], "days": days, "n": n, "rows": rows.into_iter().skip(offset as usize).take(limit as usize).collect::<Vec<_>>() });
    Ok((format!("{} `qty` is what to order to reach the highest stock.", listed("items", &v)), v))
}

fn receipts(cx: &Cx, a: &Value) -> Out<(String, Value)> {
    if !a["receipt"].is_null() {
        let v = ask(cx, "receipts.get", &json!({ "id": receipt(cx, &a["receipt"])? }))?["receipt"].take();
        return Ok((format!("Receipt {}. `qty` is what came or is about to be written as come, `due_qty` what was still expected.", v["number"].as_str().unwrap_or_default()), v));
    }
    let v = ask(cx, "receipts.list", &filter(cx, a)?)?;
    Ok((listed("receipts", &v), v))
}

fn bills(cx: &Cx, a: &Value) -> Out<(String, Value)> {
    if !a["bill"].is_null() {
        let id = bill(cx, &a["bill"])?;
        if a["to_match"] == true {
            return Ok(("The lines of the bill, and the lines of the vendor's orders that wait for a bill. `match` of purchase_management_edit_bill joins two.".into(), ask(cx, "bills.match", &json!({ "id": id }))?));
        }
        let v = ask(cx, "bills.get", &json!({ "id": id }))?["bill"].take();
        return Ok(("One bill. A refund has amounts below 0. `note` of a line tells that its price or quantity is not that of the order.".into(), v));
    }
    let v = ask(cx, "bills.list", &filter(cx, a)?)?;
    Ok((listed("bills", &v), v))
}

fn day(a: &Value, key: &str) -> Out<Option<String>> {
    let t = s(a, key);
    if t.is_empty() { Ok(None) } else { dates::parse(&t).map(|d| Some(dates::text(d))).ok_or_else(|| tell(format!("`{key}` must be a day as YYYY-MM-DD"))) }
}

fn payments(cx: &Cx, a: &Value) -> Out<(String, Value)> {
    let (offset, limit) = page(a);
    let mut args = vec![];
    let mut sql = "FROM payments p JOIN bills b ON b.id = p.bill_id JOIN vendors v ON v.id = b.vendor_id WHERE 1".to_string();
    let mut and = |cond: &str, v: Option<Cell>| {
        if let Some(v) = v {
            args.push(v);
            sql += &format!(" AND {cond} ?{}", args.len());
        }
    };
    and("p.day >=", day(a, "from")?.map(Cell::Text));
    and("p.day <=", day(a, "to")?.map(Cell::Text));
    and("b.id =", if a["bill"].is_null() { None } else { Some(Cell::Integer(bill(cx, &a["bill"])?)) });
    and("v.id =", if a["vendor"].is_null() { None } else { Some(Cell::Integer(vendor(cx, &a["vendor"])?)) });
    let (n, sum) = cx.c.query_row(&format!("SELECT count(*), coalesce(sum(CASE WHEN b.total < 0 THEN -p.amount ELSE p.amount END), 0) {sql}"), params_from_iter(&args), |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?;
    let rows = db::all(cx.c, &format!("SELECT p.id, b.id, b.number, v.name, p.amount, p.day, p.method, p.note, b.kind, b.sample {sql} ORDER BY p.day DESC, p.id DESC LIMIT {limit} OFFSET {offset}"), params_from_iter(&args), |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "bill_id": r.get::<_, i64>(1)?, "bill": r.get::<_, String>(2)?, "vendor": r.get::<_, String>(3)?, "amount": r.get::<_, i64>(4)?, "day": r.get::<_, String>(5)?, "method": r.get::<_, String>(6)?,
            "note": r.get::<_, String>(7)?, "bill_kind": r.get::<_, String>(8)?, "sample": r.get::<_, i64>(9)? != 0 }))
    })?;
    let v = json!({ "n": n, "sum": sum, "rows": rows });
    Ok((format!("{} On a refund it is money that came back, taken off `sum`.", listed("payments", &v)), v))
}

fn owed(cx: &Cx, a: &Value) -> Out<(String, Value)> {
    let mut v = ask(cx, "owed.get", &json!({ "day": a["day"], "by": a["by"], "span": a["span"] }))?;
    let span = v["span"].as_i64().unwrap_or(30);
    let names: Vec<String> = std::iter::once("not late".into()).chain((0..4).map(|n| format!("{}-{} days", n * span + 1, (n + 1) * span))).chain([format!("over {} days", 4 * span)]).collect();
    v["bucket_names"] = json!(names);
    v["draft_bills_left_out"] = v["drafts"].take();
    v.as_object_mut().map(|o| o.remove("drafts"));
    Ok(("What is owed to each vendor at the end of `day`, by how late it is.".into(), v))
}

fn vendors(cx: &Cx, a: &Value) -> Out<(String, Value)> {
    if !a["vendor"].is_null() {
        let id = vendor(cx, &a["vendor"])?;
        return Ok(("One vendor with its price list, last orders and last bills. `sug_basis`, `sug_days` and `sug_pct` are what suggestions for it start with.".into(), ask(cx, "vendors.get", &json!({ "id": id }))?));
    }
    let v = ask(cx, "vendors.list", &hidden(cx, a)?)?;
    Ok((listed("vendors", &v), v))
}

fn hidden(cx: &Cx, a: &Value) -> Rpc {
    let mut f = filter(cx, a)?;
    f["hidden"] = json!(a["hidden"] == true);
    Ok(f)
}

fn items(cx: &Cx, a: &Value) -> Out<(String, Value)> {
    if !a["item"].is_null() {
        let id = item(cx, &a["item"])?;
        let mut v = ask(cx, "items.get", &json!({ "id": id }))?;
        // The movements have a tool of their own.
        v.as_object_mut().map(|o| o.remove("moves"));
        return Ok(("One item with its rule, prices and what was used in each of the last months.".into(), v));
    }
    let v = ask(cx, "items.list", &hidden(cx, a)?)?;
    Ok((listed("items", &v), v))
}

fn prices(cx: &Cx, a: &Value) -> Out<(String, Value)> {
    let of_vendor = if a["vendor"].is_null() { None } else { Some(vendor(cx, &a["vendor"])?) };
    let mut v = json!({});
    let mut rows = if a["item"].is_null() {
        let id = of_vendor.ok_or_else(|| tell("Send `vendor` or `item`, or both."))?;
        ask(cx, "vendors.get", &json!({ "id": id }))?["prices"].take()
    } else {
        let id = item(cx, &a["item"])?;
        v["bought"] = ask(cx, "orders.prices", &json!({ "item_id": id }))?["items"].take();
        ask(cx, "items.get", &json!({ "id": id }))?["prices"].take()
    };
    if let (Some(id), Some(all)) = (of_vendor, rows.as_array_mut()) {
        all.retain(|r| r["vendor_id"] == id);
    }
    let (offset, limit) = page(a);
    let all = rows.as_array().cloned().unwrap_or_default();
    v["n"] = json!(all.len());
    v["rows"] = all.into_iter().skip(offset as usize).take(limit as usize).collect();
    Ok(("Prices vendors ask from `min_qty` on, before `discount`. `bought`: what was paid in the last 365 days.".into(), v))
}

fn stock(cx: &Cx, a: &Value) -> Out<(String, Value)> {
    let id = item(cx, &a["item"])?;
    let (from, to) = (day(a, "from")?.unwrap_or_default(), day(a, "to")?.unwrap_or_else(|| "9999".into()));
    let (offset, limit) = page(a);
    let mut v = ask(cx, "items.get", &json!({ "id": id }))?;
    let kinds = |sql: &str| db::count(cx.c, sql, params![id, from, to]);
    let n = kinds("SELECT count(*) FROM moves WHERE item_id = ?1 AND day >= ?2 AND day <= ?3")?;
    let rows = db::all(cx.c, "SELECT m.id, m.day, m.qty, m.kind, m.note, m.receipt_line_id IS NULL, (SELECT r.number FROM receipt_lines l JOIN receipts r ON r.id = l.receipt_id WHERE l.id = m.receipt_line_id) FROM moves m
        WHERE m.item_id = ?1 AND m.day >= ?2 AND m.day <= ?3 ORDER BY m.day DESC, m.id DESC LIMIT ?4 OFFSET ?5", params![id, from, to, limit, offset], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "day": r.get::<_, String>(1)?, "qty": r.get::<_, i64>(2)?, "kind": r.get::<_, String>(3)?, "note": r.get::<_, String>(4)?, "can_change": r.get::<_, bool>(5)?, "receipt": r.get::<_, Option<String>>(6)? }))
    })?;
    let i = v["item"].take();
    v = json!({ "item_id": id, "name": i["name"], "unit": i["unit"], "stock": i["stock"], "coming": i["coming"], "forecast": i["forecast"], "used_by_month": v["months"], "n": n, "rows": rows });
    Ok((format!("{} `kind`: start, receipt, return, use or count.", listed("movements", &v)), v))
}

fn report(cx: &Cx, a: &Value, digits: u32) -> Rpc {
    let args = json!({ "value": a["value"].as_str().unwrap_or("net"), "by": a["by"].as_str().unwrap_or("month"), "from": s(a, "from"), "to": s(a, "to") });
    let mut v = ask(cx, "report.get", &args)?;
    let places = match args["value"].as_str() {
        Some("qty") => 3,
        Some("count") => 0,
        _ => digits,
    };
    for r in v["rows"].as_array_mut().into_iter().flatten() {
        r["value"] = r["value"].as_i64().map_or(Value::Null, |n| dec(n, places));
    }
    v["sum"] = v["sum"].as_i64().map_or(Value::Null, |n| dec(n, places));
    v["currency"] = json!(cx.own()?.currency);
    done("Confirmed orders added up.", v)
}

fn read_text(app: &App, cx: &Cx, a: &Value) -> Rpc {
    let digits = cx.digits()?;
    let shaped = |mut v: Value| {
        say_why(cx, &mut v);
        human(&mut v, digits);
        v
    };
    if !a["id"].is_null() {
        let v = read::get(cx, a["id"].as_i64().unwrap_or(0)).map_err(|e| explain(cx, e))?;
        return done("One reading. `save` of purchase_management_edit_reading saves it as it is.", shaped(v));
    }
    let text = a["text"].as_str().unwrap_or_default();
    if text.trim().is_empty() {
        return done("Readings the person has not saved or dropped yet. Send `kind` and `text` to read something.", shaped(read::list(cx)?));
    }
    let kind = s(a, "kind");
    if kind.is_empty() {
        return Err(tell("Send `kind`: what the text is."));
    }
    let target = match kind.as_str() {
        "reply" => Some(order(cx, &a["about"]).map_err(|_| tell("Send `about`: the id or number of the order this is a reply to."))?),
        _ if a["about"].is_null() => None,
        "delivery" => Some(receipt(cx, &a["about"])?),
        "bill" | "prices" => Some(vendor(cx, &a["about"])?),
        _ => None,
    };
    let v = read::look(app, "ai", &kind, text, target).map_err(|e| explain(cx, e))?;
    done("What the text says. Nothing was saved. `src` is the line it stands in, `check` what does not fit: price, over (more than expected), sum, not_found (not in the text, or no match here), day_unclear. Take what the user agrees to into the tool that changes that kind.", shaped(v))
}

fn save_file(app: &App, cx: &Cx, a: &Value) -> Rpc {
    let mut f = filter(cx, a)?;
    let what = s(a, "what");
    f["what"] = json!(what);
    if !a["orders"].is_null() {
        f["ids"] = json!(many(cx, &a["orders"], "orders", order)?);
    } else if what == "order_pdf" {
        return Err(tell("Send `orders`: the ids or numbers of the orders to print."));
    }
    for k in ["day", "by", "span"] {
        f[k] = a[k].clone();
    }
    f["lang"] = a["lang"].clone();
    let v = edges::call(app, "ai", "file.save", &f).map_err(|e| explain(cx, e))?;
    let mut out = done("The file is in the downloads folder.", json!({}))?;
    out["files"] = v["files"].clone();
    Ok(out)
}

/// The two days of a range, or what is wrong with them.
fn range(a: &Value) -> Out<(String, String)> {
    let at = |key: &str| day(a, key)?.ok_or_else(|| tell(format!("`{key}` must be a day as YYYY-MM-DD")));
    let (from, to) = (at("from")?, at("to")?);
    if from > to { Err(tell("`from` must not be after `to`")) } else { Ok((from, to)) }
}

/// Rows up to the limit, and whether there were more.
fn cut(mut rows: Vec<Value>, name: &str) -> Value {
    let more = rows.len() as i64 > GIVEN;
    rows.truncate(GIVEN as usize);
    json!({ name: rows, "more": more })
}

/// What other plugins get. Never anything of the sample.
fn given(cx: &Cx, what: &str, a: &Value) -> Rpc {
    let currency = cx.own()?.currency;
    let v = match what {
        "bills_due" => {
            let (from, to) = range(a)?;
            cut(db::all(cx.c, "SELECT b.id, b.number, v.name, b.due, b.total - b.paid FROM bills b JOIN vendors v ON v.id = b.vendor_id
                WHERE b.state = 'posted' AND b.total <> b.paid AND b.sample = 0 AND b.due >= ?1 AND b.due <= ?2 ORDER BY b.due, b.id LIMIT ?3", params![from, to, GIVEN + 1], |r| {
                Ok(json!({ "id": r.get::<_, i64>(0)?, "number": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?, "date": r.get::<_, String>(3)?, "amount": r.get::<_, i64>(4)?, "currency": currency }))
            })?, "rows")
        }
        "owed_on_day" => {
            let on = day(a, "day")?.ok_or_else(|| tell("`day` must be a day as YYYY-MM-DD"))?;
            let sql = "WITH open AS (SELECT b.vendor_id, b.due, b.total - coalesce((SELECT sum(CASE WHEN b.total < 0 THEN -p.amount ELSE p.amount END) FROM payments p WHERE p.bill_id = b.id AND p.day <= ?1), 0) AS n
                    FROM bills b WHERE b.state = 'posted' AND b.sample = 0 AND b.day <= ?1)
                SELECT v.id, v.name, sum(o.n), min(o.due) FROM open o JOIN vendors v ON v.id = o.vendor_id WHERE o.n <> 0 GROUP BY v.id HAVING sum(o.n) <> 0 ORDER BY v.name, v.id";
            let rows = db::all(cx.c, sql, [&on], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "balance": r.get::<_, i64>(2)?, "oldest": r.get::<_, String>(3)? })))?;
            json!({ "day": on, "currency": currency, "rows": rows })
        }
        "month_purchases" => {
            let month = s(a, "month");
            let first: NaiveDate = dates::parse(&format!("{month}-01")).ok_or_else(|| tell("`month` must be a month as YYYY-MM"))?;
            let until = dates::last_of(first).min(cx.today);
            let (count, supply, tax) = cx.c.query_row("SELECT count(*), coalesce(sum(net), 0), coalesce(sum(tax), 0) FROM bills WHERE state = 'posted' AND sample = 0 AND day >= ?1 AND day <= ?2", params![dates::text(first), dates::text(until)], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?))
            })?;
            json!({ "month": month, "currency": currency, "until": dates::text(until), "count": count, "supply": supply, "tax": tax })
        }
        "arrivals" => {
            let (from, to) = range(a)?;
            cut(db::all(cx.c, "SELECT r.id, r.due, o.number || ' ' || v.name, (SELECT count(*) FROM receipt_lines l WHERE l.receipt_id = r.id AND l.due_qty > 0) FROM receipts r JOIN orders o ON o.id = r.order_id JOIN vendors v ON v.id = o.vendor_id
                WHERE r.state = 'open' AND r.kind = 'in' AND r.sample = 0 AND r.due >= ?1 AND r.due <= ?2 ORDER BY r.due, r.id LIMIT ?3", params![from, to, GIVEN + 1], |r| {
                Ok(json!({ "id": r.get::<_, i64>(0)?, "date": r.get::<_, String>(1)?, "title": r.get::<_, String>(2)?, "items": r.get::<_, i64>(3)? }))
            })?, "dates")
        }
        "received" => {
            let (from, to) = range(a)?;
            cut(db::all(cx.c, "SELECT x.id, r.done_day, l.name, coalesce(i.code, l.code), i.other_id, CASE r.kind WHEN 'return' THEN -x.qty ELSE x.qty END, l.unit, l.price FROM receipt_lines x JOIN receipts r ON r.id = x.receipt_id
                    JOIN order_lines l ON l.id = x.order_line_id LEFT JOIN items i ON i.id = l.item_id
                WHERE r.state = 'done' AND r.sample = 0 AND x.qty <> 0 AND r.done_day >= ?1 AND r.done_day <= ?2 ORDER BY r.done_day, x.id LIMIT ?3", params![from, to, GIVEN + 1], |r| {
                Ok(json!({ "id": r.get::<_, i64>(0)?.to_string(), "date": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?, "sku": r.get::<_, String>(3)?, "item": r.get::<_, Option<String>>(4)?, "quantity": dec(r.get(5)?, 3), "unit": r.get::<_, String>(6)?,
                    "price": dec(r.get(7)?, 4), "currency": currency }))
            })?, "rows")
        }
        _ => return Err(tell(format!("unknown tool: {what}"))),
    };
    let n = ["rows", "dates"].iter().find_map(|k| v[*k].as_array()).map(Vec::len);
    let money = |key: &str| crate::edges::words::money("en", v["currency"].as_str().unwrap_or("USD"), v[key].as_i64().unwrap_or(0));
    let said = n.map_or_else(|| format!("Bought in {}: {} before tax, {} tax.", v["month"].as_str().unwrap_or_default(), money("supply"), money("tax")), |n| format!("{n} found."));
    done(said, v)
}
