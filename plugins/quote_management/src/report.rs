//! What is still to come, what to look after next, and the reports.
use crate::docs::{self, BILLED, LEFT, OPEN, line_taxes};
use crate::money::{self, Rounding};
use crate::store::{Where, currency, id_of, join, read, settings, t};
use crate::{dates, pays};
use chrono::NaiveDate;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::{Connection, params_from_iter};
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{App, Env, db};
use std::collections::{BTreeMap, HashMap};

/// A quote that ends within so many days is worth a call.
const EXPIRES_SOON: i64 = 7;
/// Fewer paid invoices than this say nothing about how a customer pays.
const ENOUGH_PAID: usize = 3;
const SLOW_DAYS: i64 = 3;
const HOME_ROWS: usize = 6;

pub fn home(app: &App, a: &Value) -> Rpc {
    read(app, a, home_in)
}

pub fn summary(app: &App, a: &Value) -> Rpc {
    read(app, a, |c, _, _| summary_on(c, dates::today()))
}

pub fn todos(app: &App, a: &Value) -> Rpc {
    read(app, a, |c, _, _| Ok(json!({ "todo": todos_on(c, dates::today())? })))
}

pub fn run(app: &App, a: &Value) -> Rpc {
    read(app, a, run_in)
}

pub fn statement(app: &App, a: &Value) -> Rpc {
    read(app, a, statement_in)
}

pub fn widget(app: &App, a: &Value) -> Rpc {
    read(app, a, widget_in)
}

pub fn summary_on(c: &Connection, today: NaiveDate) -> Rpc {
    let (day, month) = (dates::text(today), dates::text(dates::plus(today, 30)));
    let part = |when: &str| -> Out<(i64, i64)> {
        let sql = format!("SELECT coalesce(sum({LEFT}), 0), count(*) FROM docs d WHERE {OPEN} AND {when} AND ?1 = ?1 AND ?2 = ?2");
        Ok(c.prepare_cached(&sql)?.query_row((&day, &month), |r| Ok((r.get(0)?, r.get(1)?)))?)
    };
    let (receivable, late, now, soon, later) = (part("1")?, part("d.due < ?1")?, part("d.due = ?1")?, part("d.due > ?1 AND d.due <= ?2")?, part("(d.due IS NULL OR d.due > ?2)")?);
    let days = db::all(c, "SELECT d.date, max(a.date) FROM docs d JOIN allocations a ON a.invoice_id = d.id WHERE d.kind = 'invoice' AND d.status = 'sent' AND d.lost_date IS NULL AND d.total > 0 AND d.paid >= d.total GROUP BY d.id", [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let waits: Vec<i64> = days.iter().filter_map(|(from, to)| Some((dates::parse(to).ok()? - dates::parse(from).ok()?).num_days().max(0))).collect();
    let average = if waits.is_empty() { None } else { Some(money::ratio(waits.iter().map(|n| i128::from(*n)).sum(), waits.len() as i128, Rounding::Half)) };
    let credit = db::count(c, "SELECT coalesce((SELECT sum(amount + withheld) FROM payments), 0) - coalesce((SELECT sum(amount) FROM allocations), 0)", [])?;
    Ok(json!({ "receivable": receivable.0, "receivable_n": receivable.1, "overdue": late.0, "overdue_n": late.1, "today": now.0, "today_n": now.1, "soon": soon.0, "soon_n": soon.1, "later": later.0, "days": average, "credit": credit }))
}

/// How many days late each customer usually pays: the middle one of all invoices that are paid.
pub fn usual_late(c: &Connection) -> Out<HashMap<i64, i64>> {
    let sql = "SELECT d.customer_id, d.due, max(a.date) FROM docs d JOIN allocations a ON a.invoice_id = d.id WHERE d.kind = 'invoice' AND d.status = 'sent' AND d.due IS NOT NULL AND d.lost_date IS NULL AND d.total > 0 AND d.paid >= d.total GROUP BY d.id";
    let mut late: HashMap<i64, Vec<i64>> = HashMap::new();
    for (customer, due, paid) in db::all(c, sql, [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))? {
        late.entry(customer).or_default().push((dates::parse(&paid)? - dates::parse(&due)?).num_days().max(0));
    }
    Ok(late.into_iter().filter(|(_, days)| days.len() >= ENOUGH_PAID).map(|(id, days)| (id, middle(days))).collect())
}

pub fn middle(mut days: Vec<i64>) -> i64 {
    days.sort_unstable();
    let half = days.len() / 2;
    match days.len() {
        0 => 0,
        n if n % 2 == 1 => days[half],
        _ => money::ratio(i128::from(days[half - 1] + days[half]), 2, Rounding::Half),
    }
}

/// What needs a person, one row for each customer and reason, the largest amount first.
pub fn todos_on(c: &Connection, today: NaiveDate) -> Out<Vec<Value>> {
    let day = |n: i64| dates::text(dates::plus(today, n));
    let usual = usual_late(c)?;
    let mut groups: BTreeMap<(i64, &'static str), Vec<Value>> = BTreeMap::new();
    let mut add = |kind: &'static str, row: Value| groups.entry((row["customer"].as_i64().unwrap_or(0), kind)).or_default().push(row);
    for row in docs::rows(c, today, &format!("WHERE {OPEN} ORDER BY d.due, d.id"), &[])? {
        let normal = usual.get(&row["customer"].as_i64().unwrap_or(0)).copied();
        let late = row["late_days"].as_i64().unwrap_or(0);
        match () {
            () if late > 0 => add(if normal.is_some_and(|n| late > n) { "slower" } else { "overdue" }, row),
            () if row["due"] == json!(day(0)) => add("today", row),
            () if normal.is_some_and(|n| n >= SLOW_DAYS) => add("slow", row),
            () => {}
        }
    }
    for row in docs::rows(c, today, "WHERE d.kind = 'quote' AND d.status = 'sent' AND d.due BETWEEN ? AND ? ORDER BY d.due, d.id", &[day(0).into(), day(EXPIRES_SOON).into()])?.into_iter().filter(|r| r["status"] == "sent") {
        add("expiring", row);
    }
    for (kind, tail) in [("accepted", "d.kind = 'quote' AND d.status = 'accepted'"), ("deliveries", "d.kind = 'delivery' AND d.status = 'issued'")] {
        for row in docs::rows(c, today, &format!("WHERE {tail} AND NOT {BILLED} ORDER BY d.date, d.id"), &[])? {
            add(kind, row);
        }
    }
    let mut out: Vec<Value> = groups
        .into_iter()
        .map(|((customer, kind), rows)| {
            let first = &rows[0];
            let invoices = !matches!(kind, "expiring" | "accepted" | "deliveries");
            let place = match kind { "deliveries" => "deliveries", "expiring" | "accepted" => "quotes", _ => "invoices" };
            let amount: i64 = rows.iter().filter_map(|r| r[if invoices { "left" } else { "total" }].as_i64()).fold(0, i64::saturating_add);
            let late = first["late_days"].as_i64().unwrap_or(0);
            let normal = usual.get(&customer).copied();
            let days = match kind {
                "expiring" => first["due"].as_str().and_then(|d| dates::parse(d).ok()).map_or(0, |d| (d - today).num_days()),
                "slow" => normal.unwrap_or(0),
                _ => late,
            };
            json!({ "kind": kind, "customer": customer, "customer_name": first["customer_name"], "docs": rows.iter().map(|r| r["id"].clone()).collect::<Vec<_>>(), "number": if rows.len() == 1 { first["number"].clone() } else { json!("") }, "days": days,
                "more_days": if kind == "slower" { late - normal.unwrap_or(0) } else { 0 }, "n": rows.len(), "amount": amount, "target": if rows.len() == 1 { format!("{place}/{}", first["id"]) } else { format!("customers/{customer}") } })
        })
        .collect();
    out.sort_by_key(|t| std::cmp::Reverse(t["amount"].as_i64().unwrap_or(0)));
    Ok(out)
}

pub fn home_in(c: &Connection, _env: &Env, _a: &Value) -> Rpc {
    let today = dates::today();
    let mut todo = todos_on(c, today)?;
    let n = todo.len();
    todo.truncate(HOME_ROWS);
    let month = today.format("%Y-%m").to_string();
    let sum = |sql: &str| db::count(c, sql, (format!("{month}-01"), format!("{month}-31")));
    Ok(json!({ "summary": summary_on(c, today)?, "todo": todo, "todo_n": n, "recent": docs::rows(c, today, "ORDER BY d.date DESC, d.id DESC LIMIT 5", &[])?,
        "month": { "billed": sum("SELECT coalesce(sum(total), 0) FROM docs WHERE kind = 'invoice' AND status = 'sent' AND date BETWEEN ?1 AND ?2")?, "received": sum("SELECT coalesce(sum(amount), 0) FROM payments WHERE date BETWEEN ?1 AND ?2")? } }))
}

pub fn widget_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    let today = dates::today();
    let (code, digits) = currency(c)?;
    let empty = db::count(c, "SELECT (SELECT count(*) FROM docs) + (SELECT count(*) FROM payments)", [])? == 0;
    let mut out = json!({ "rev": db::rev(c)?, "today": dates::text(today), "empty": empty, "currency": { "code": code, "digits": digits } });
    let more = if s(a, "id") == "quotes" {
        let rows = docs::rows(c, today, &format!("WHERE d.kind = 'quote' AND d.status = 'sent' AND (d.due IS NULL OR d.due >= ?) AND NOT {BILLED} ORDER BY d.due IS NULL, d.due, d.id"), &[dates::text(today).into()])?;
        let amount: i64 = rows.iter().filter_map(|r| r["total"].as_i64()).fold(0, i64::saturating_add);
        let days = |r: &Value| r["due"].as_str().and_then(|d| dates::parse(d).ok()).map(|d| (d - today).num_days());
        json!({ "n": rows.len(), "amount": amount, "rows": rows.iter().take(20).map(|r| json!({ "id": r["id"], "name": r["customer_name"], "days": days(r), "total": r["total"] })).collect::<Vec<_>>() })
    } else {
        let sum = summary_on(c, today)?;
        let rows = docs::rows(c, today, &format!("WHERE {OPEN} ORDER BY d.due IS NULL, d.due, d.id LIMIT 20"), &[])?;
        json!({ "receivable": sum["receivable"], "overdue": sum["overdue"], "overdue_n": sum["overdue_n"], "today_n": sum["today_n"], "rows": rows.iter().map(|r| json!({ "id": r["id"], "name": r["customer_name"], "due": r["due"], "late": r["late_days"], "left": r["left"] })).collect::<Vec<_>>() })
    };
    join(&mut out, more);
    Ok(out)
}

// ---------- reports ----------

struct Column {
    key: String,
    title: String,
    kind: &'static str,
}

struct Table {
    columns: Vec<Column>,
    rows: Vec<Value>,
    params: Value,
}

fn columns(env: &Env, list: &[(&str, &'static str)]) -> Vec<Column> {
    list.iter().map(|(key, kind)| Column { key: key.to_string(), title: t(env, &format!("col.{key}"), &[]), kind }).collect()
}

fn row(cells: Value, target: Option<String>) -> Value {
    json!({ "cells": cells, "target": target })
}

pub fn run_in(c: &Connection, env: &Env, a: &Value) -> Rpc {
    run_on(c, env, dates::today(), a)
}

pub fn run_on(c: &Connection, env: &Env, today: NaiveDate, a: &Value) -> Rpc {
    let (name, p) = (s(a, "name"), &a["params"]);
    let mut table = match name.as_str() {
        "aging" => aging(c, env, today, p)?,
        "aging_detail" => aging_detail(c, env, today, p)?,
        "invoices" | "quotes" => documents(c, env, today, &name, p)?,
        "payments" => payments(c, env, today, p)?,
        "by_customer" | "by_item" | "by_staff" => sales(c, env, today, &name, p)?,
        _ => return Err(user("bad.choice")),
    };
    let sort = s(a, "sort");
    if table.columns.iter().any(|col| col.key == sort) {
        let numbers = table.columns.iter().any(|col| col.key == sort && matches!(col.kind, "money" | "number" | "percent"));
        if numbers {
            // An empty cell comes before every number. Quantities and percentages are text.
            table.rows.sort_by_key(|r| {
                let cell = &r["cells"][&sort];
                cell.as_i64().map(|n| i128::from(n) * i128::from(money::QTY)).or_else(|| money::parse(cell.as_str()?, 4).ok().map(i128::from))
            });
        } else {
            table.rows.sort_by_cached_key(|r| r["cells"][&sort].as_str().unwrap_or_default().to_lowercase());
        }
        if a["desc"] == json!(true) {
            table.rows.reverse();
        }
    }
    let mut totals = Map::new();
    for col in &table.columns {
        let cells = table.rows.iter().map(|r| &r["cells"][&col.key]);
        match col.kind {
            "money" => drop(totals.insert(col.key.clone(), json!(cells.filter_map(Value::as_i64).fold(0, i64::saturating_add)))),
            "number" if cells.clone().any(Value::is_string) => {
                let sum = cells.filter_map(|v| money::parse(v.as_str()?, 4).ok()).fold(0, i64::saturating_add);
                totals.insert(col.key.clone(), json!(money::text(sum, 4)));
            }
            "number" if col.key != "days" => drop(totals.insert(col.key.clone(), json!(cells.filter_map(Value::as_i64).sum::<i64>()))),
            _ => {}
        }
    }
    let columns: Vec<Value> = table.columns.iter().map(|c| json!({ "key": c.key, "title": c.title, "kind": c.kind })).collect();
    Ok(json!({ "name": name, "columns": columns, "rows": table.rows, "totals": totals, "params": table.params }))
}

/// The first and last day of a report. This month when nothing is asked for.
fn period(p: &Value, today: NaiveDate) -> Out<(String, String)> {
    let day = |key: &str, usual: String| match s(p, key) {
        text if text.is_empty() => Ok(usual),
        text => dates::parse(&text).map(dates::text),
    };
    let (from, to) = (day("from", today.format("%Y-%m-01").to_string())?, day("to", dates::text(dates::month_end(today)))?);
    if from > to { Err(user("bad.period")) } else { Ok((from, to)) }
}

struct Owed {
    id: i64,
    number: String,
    customer: i64,
    name: String,
    date: String,
    due: Option<String>,
    total: i64,
    left: i64,
    days: i64,
}

struct Buckets {
    at: NaiveDate,
    by_date: bool,
    n: i64,
    width: i64,
}

impl Buckets {
    fn of(p: &Value, today: NaiveDate) -> Out<Self> {
        let at = match s(p, "at") {
            text if text.is_empty() => today,
            text => dates::parse(&text)?,
        };
        let number = |key: &str, usual: i64, most: i64| match p[key].as_i64().or_else(|| s(p, key).parse().ok()) {
            None if p[key].is_null() || p[key] == json!("") => Ok(usual),
            Some(n) if (1..=most).contains(&n) => Ok(n),
            _ => Err(user("bad.buckets")),
        };
        Ok(Buckets { at, by_date: s(p, "by") == "date", n: number("buckets", 4, 8)?, width: number("width", 15, 90)? })
    }

    /// 0 is not late yet; the last one has no end.
    fn place(&self, days: i64) -> i64 {
        if days <= 0 { 0 } else { ((days - 1) / self.width + 1).min(self.n) }
    }

    fn title(&self, env: &Env, n: i64) -> String {
        let (from, to) = ((n - 1) * self.width + 1, n * self.width);
        match n {
            0 => t(env, if self.by_date { "col.bucket_same" } else { "col.bucket_none" }, &[]),
            n if n == self.n => t(env, "col.bucket_over", &[("n", (from - 1).to_string())]),
            _ => t(env, "col.bucket_range", &[("from", from.to_string()), ("to", to.to_string())]),
        }
    }

    fn params(&self, p: &Value) -> Value {
        json!({ "at": dates::text(self.at), "by": if self.by_date { "date" } else { "due" }, "buckets": self.n, "width": self.width, "show": if s(p, "show") == "count" { "count" } else { "amount" }, "customer": id_of(&p["customer"]) })
    }
}

/// What customers owed on a day. For a day that is gone, what was paid or given up later does not count yet.
fn owed(c: &Connection, b: &Buckets, today: NaiveDate, customer: Option<i64>) -> Out<Vec<Owed>> {
    let at = dates::text(b.at);
    let left = if b.at < today {
        "d.total - coalesce((SELECT sum(amount) FROM allocations a WHERE a.invoice_id = d.id AND a.date <= ?1), 0) - CASE WHEN d.lost_date <= ?1 THEN d.lost ELSE 0 END"
    } else {
        "d.total - d.paid - d.lost"
    };
    let sql = format!("SELECT d.id, d.number, d.customer_id, k.display, d.date, d.due, d.total, {left} AS owed FROM docs d JOIN customers k ON k.id = d.customer_id WHERE d.kind = 'invoice' AND d.status = 'sent' AND d.date <= ?1 AND (?2 IS NULL OR d.customer_id = ?2) AND owed > 0 ORDER BY k.display COLLATE NOCASE, k.id, d.date, d.id");
    let mut out = db::all(c, &sql, (at, customer), |r| Ok(Owed { id: r.get(0)?, number: r.get(1)?, customer: r.get(2)?, name: r.get(3)?, date: r.get(4)?, due: r.get(5)?, total: r.get(6)?, left: r.get(7)?, days: 0 }))?;
    for o in &mut out {
        let from = if b.by_date { Some(&o.date) } else { o.due.as_ref() };
        o.days = from.map(|d| dates::parse(d)).transpose()?.map_or(0, |d| (b.at - d).num_days().max(0));
    }
    Ok(out)
}

fn aging(c: &Connection, env: &Env, today: NaiveDate, p: &Value) -> Out<Table> {
    let b = Buckets::of(p, today)?;
    let count = s(p, "show") == "count";
    let kind = if count { "number" } else { "money" };
    let mut cols = columns(env, &[("customer", "text")]);
    cols.extend((0..=b.n).map(|n| Column { key: format!("b{n}"), title: b.title(env, n), kind }));
    cols.push(Column { key: "total".into(), title: t(env, "col.total", &[]), kind });
    let mut rows: Vec<Value> = vec![];
    for o in owed(c, &b, today, id_of(&p["customer"]))? {
        if rows.last().is_none_or(|r| r["customer"] != json!(o.customer)) {
            let mut cells = json!({ "customer": o.name });
            let mut targets = json!({});
            for key in (0..=b.n).map(|n| format!("b{n}")).chain(["total".to_string()]) {
                cells[&key] = json!(0);
                let mut to = b.params(p);
                to["customer"] = json!(o.customer);
                to["customer_name"] = json!(o.name);
                to["bucket"] = json!(key.strip_prefix('b').and_then(|n| n.parse::<i64>().ok()));
                targets[&key] = to;
            }
            rows.push(json!({ "customer": o.customer, "cells": cells, "target": format!("customers/{}", o.customer), "targets": targets }));
        }
        let Some(last) = rows.last_mut() else { continue };
        for key in [format!("b{}", b.place(o.days)), "total".into()] {
            last["cells"][&key] = json!(last["cells"][&key].as_i64().unwrap_or(0) + if count { 1 } else { o.left });
        }
    }
    Ok(Table { columns: cols, rows, params: b.params(p) })
}

fn aging_detail(c: &Connection, env: &Env, today: NaiveDate, p: &Value) -> Out<Table> {
    let b = Buckets::of(p, today)?;
    let bucket = p["bucket"].as_i64().or_else(|| s(p, "bucket").parse().ok());
    let rows = owed(c, &b, today, id_of(&p["customer"]))?.into_iter().filter(|o| bucket.is_none_or(|n| b.place(o.days) == n)).map(|o| {
        row(json!({ "date": o.date, "due": o.due, "number": o.number, "customer": o.name, "days": o.days, "bucket": b.title(env, b.place(o.days)), "total": o.total, "left": o.left }), Some(format!("invoices/{}", o.id)))
    }).collect();
    let mut params = b.params(p);
    params["bucket"] = json!(bucket);
    Ok(Table { columns: columns(env, &[("customer", "text"), ("number", "text"), ("date", "day"), ("due", "day"), ("days", "number"), ("bucket", "text"), ("total", "money"), ("left", "money")]), rows, params })
}

fn documents(c: &Connection, env: &Env, today: NaiveDate, name: &str, p: &Value) -> Out<Table> {
    let (from, to) = period(p, today)?;
    let invoices = name == "invoices";
    let status = s(p, "status");
    let mut w = docs::conditions(c, today, &json!({ "kind": if invoices { "invoice" } else { "quote" }, "view": status, "filter": { "from": from, "to": to, "customer": p["customer"] } }))?;
    if status.is_empty() || status == "all" {
        w.add("d.status <> 'void'", []);
    }
    let tail = format!("JOIN (SELECT d.id AS state_of, {} AS st FROM docs d) ON state_of = d.id {} ORDER BY d.date, d.id", docs::state(today), w.text());
    let rows = docs::rows(c, today, &tail, &w.args)?.into_iter().map(|r| {
        let cells = json!({ "date": r["date"], "number": r["number"], "customer": r["customer_name"], "order_no": r["order_no"], "ref": r["ref"], "status": r["status"], "due": r["due"], "expires": r["due"], "total": r["total"], "left": r["left"] });
        row(cells, Some(format!("{}/{}", if invoices { "invoices" } else { "quotes" }, r["id"])))
    }).collect();
    let list: &[(&str, &'static str)] = if invoices {
        &[("date", "day"), ("number", "text"), ("customer", "text"), ("order_no", "text"), ("status", "status"), ("due", "day"), ("total", "money"), ("left", "money")]
    } else {
        &[("date", "day"), ("number", "text"), ("customer", "text"), ("ref", "text"), ("status", "status"), ("expires", "day"), ("total", "money")]
    };
    Ok(Table { columns: columns(env, list), rows, params: json!({ "from": from, "to": to, "customer": id_of(&p["customer"]), "status": status }) })
}

fn payments(c: &Connection, env: &Env, today: NaiveDate, p: &Value) -> Out<Table> {
    let (from, to) = period(p, today)?;
    let mut rows = vec![];
    loop {
        let part = pays::list_in(c, env, &json!({ "filter": { "from": from, "to": to, "customer": p["customer"] }, "sort": "date", "desc": false, "offset": rows.len(), "limit": 100 }))?;
        for r in part["rows"].as_array().into_iter().flatten() {
            let invoices: Vec<&str> = r["invoices"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            let cells = json!({ "date": r["date"], "number": r["number"], "customer": r["customer_name"], "method": r["method"], "ref": r["ref"], "invoices": invoices.join(", "), "amount": r["amount"], "fee": r["fee"], "withheld": r["withheld"], "credit": r["left"] });
            rows.push(row(cells, Some(format!("payments/{}", r["id"]))));
        }
        if part["more"] != json!(true) {
            break;
        }
    }
    let list = [("date", "day"), ("number", "text"), ("customer", "text"), ("method", "text"), ("ref", "text"), ("invoices", "text"), ("amount", "money"), ("fee", "money"), ("withheld", "money"), ("credit", "money")];
    Ok(Table { columns: columns(env, &list), rows, params: json!({ "from": from, "to": to, "customer": id_of(&p["customer"]) }) })
}

#[derive(Default)]
struct Sold {
    n: i64,
    net: i64,
    total: i64,
}

fn sales(c: &Connection, env: &Env, today: NaiveDate, name: &str, p: &Value) -> Out<Table> {
    let (from, to) = period(p, today)?;
    // Names in the order they come, with what they sold. `None` is for what has no name.
    let mut sold: Vec<((i64, String), Sold)> = vec![];
    let mut at: HashMap<(i64, String), usize> = HashMap::new();
    let mut add = |key: (i64, String), n: i64, net: i64, total: i64| {
        let place = *at.entry(key.clone()).or_insert_with(|| { sold.push((key, Sold::default())); sold.len() - 1 });
        let it = &mut sold[place].1;
        *it = Sold { n: it.n.saturating_add(n), net: it.net.saturating_add(net), total: it.total.saturating_add(total) };
    };
    let customer = id_of(&p["customer"]);
    let one = "d.kind = 'invoice' AND d.status = 'sent' AND d.date BETWEEN ?1 AND ?2 AND (?3 IS NULL OR d.customer_id = ?3)";
    if name == "by_item" {
        for (key, qty, net, total) in items_sold(c, one, (&from, &to, customer))? {
            add(key, qty, net, total);
        }
    } else {
        let who = if name == "by_customer" { "d.customer_id, (SELECT display FROM customers k WHERE k.id = d.customer_id)" } else { "coalesce(d.staff_id, 0), coalesce((SELECT name FROM staff s WHERE s.id = d.staff_id), '')" };
        for (id, name, tax, total) in db::all(c, &format!("SELECT {who}, d.tax_total, d.total FROM docs d WHERE {one} ORDER BY d.date, d.id"), (&from, &to, customer), |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?)))? {
            add((id, name), 1, total - tax, total);
        }
    }
    let whole: i128 = sold.iter().map(|(_, x)| i128::from(x.net)).sum();
    // A part of a whole says nothing when something was returned: the others would be more than all of it.
    let parts = whole > 0 && sold.iter().all(|(_, x)| x.net >= 0);
    sold.sort_by_key(|((id, name), x)| (*id == OTHER, std::cmp::Reverse(x.net), name.clone()));
    let rows = sold
        .into_iter()
        .map(|((id, title), x)| {
            let shown = match (name, id) {
                (_, OTHER) => t(env, "col.other", &[]),
                ("by_staff", 0) => t(env, "col.no_staff", &[]),
                _ => title,
            };
            let part = if !parts { None } else { Some(money::text(money::ratio(i128::from(x.net) * 1000, whole, Rounding::Half), 1)) };
            let target = match name { "by_customer" => Some(format!("customers/{id}")), "by_item" if id > 0 => Some(format!("items/{id}")), _ => None };
            let n = if name == "by_item" { json!(if id == OTHER { String::new() } else { money::text(x.n, 4) }) } else { json!(x.n) };
            row(json!({ "name": shown, "n": n, "net": x.net, "with_tax": x.total, "share": part }), target)
        })
        .collect();
    let mut columns = columns(env, &[("name", "text"), ("n", "number"), ("net", "money"), ("with_tax", "money"), ("share", "percent")]);
    let (title, count) = match name { "by_customer" => ("col.customer", "col.count"), "by_item" => ("col.item", "col.qty"), _ => ("col.staff", "col.count") };
    columns[0].title = t(env, title, &[]);
    columns[1].title = t(env, count, &[]);
    Ok(Table { columns, rows, params: json!({ "from": from, "to": to, "customer": customer }) })
}

/// Shipping, adjustments and rounding: they belong to no item, and without them the reports would not add up to the same.
const OTHER: i64 = -1;

type ItemSold = ((i64, String), i64, i64, i64);

fn items_sold(c: &Connection, one: &str, days: (&str, &str, Option<i64>)) -> Out<Vec<ItemSold>> {
    struct Doc {
        id: i64,
        inclusive: bool,
        rounding: String,
        after: i64,
        tax: i64,
        total: i64,
    }
    let docs = db::all(c, &format!("SELECT d.id, d.tax_mode = 'inclusive', d.tax_rounding, CASE WHEN d.discount_place = 'doc' AND d.discount_when = 'after' THEN d.discount_total ELSE 0 END, d.tax_total, d.total FROM docs d WHERE {one} ORDER BY d.date, d.id"), days, |r| {
        Ok(Doc { id: r.get(0)?, inclusive: r.get(1)?, rounding: r.get(2)?, after: r.get(3)?, tax: r.get(4)?, total: r.get(5)? })
    })?;
    type Line = (Option<i64>, String, i64, i64, Option<(String, i64)>);
    let mut out = vec![];
    for d in docs {
        let lines: Vec<Line> = db::all(c, "SELECT l.item_id, coalesce(i.name, CASE WHEN l.name = '' THEN l.detail ELSE l.name END), l.qty, l.net, l.tax_name, l.tax_rate FROM doc_lines l LEFT JOIN items i ON i.id = l.item_id WHERE l.doc_id = ?1 AND l.part = 0 ORDER BY l.pos", [d.id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get::<_, Option<i64>>(5)?.map(|rate| Ok::<_, plugin_kit::rusqlite::Error>((r.get(4)?, rate))).transpose()?))
        })?;
        let taxes = line_taxes(&lines.iter().map(|l| (l.3, l.4.clone())).collect::<Vec<_>>(), d.inclusive, Rounding::of(&d.rounding), d.tax);
        let with_tax: Vec<i64> = lines.iter().zip(&taxes).map(|(l, tax)| if d.inclusive { l.3 } else { l.3 + tax }).collect();
        let off = money::share(d.after, &with_tax);
        let (mut net_rest, mut total_rest) = (d.total - d.tax, d.total);
        for (((item, name, qty, ..), tax), (total, off)) in lines.into_iter().zip(taxes).zip(with_tax.into_iter().zip(off)) {
            let (net, total) = (total - tax - off, total - off);
            net_rest -= net;
            total_rest -= total;
            out.push(((item.unwrap_or(0), name), qty, net, total));
        }
        if net_rest != 0 || total_rest != 0 {
            out.push(((OTHER, String::new()), 0, net_rest, total_rest));
        }
    }
    Ok(out)
}

/// Everything between the company and one customer in some days, with what was owed after each.
pub fn statement_in(c: &Connection, env: &Env, a: &Value) -> Rpc {
    statement_on(c, env, dates::today(), a)
}

pub fn statement_on(c: &Connection, env: &Env, today: NaiveDate, a: &Value) -> Rpc {
    let customer = id_of(&a["customer"]).ok_or_else(|| user("error.gone"))?;
    let who = docs::customer(c, customer)?.ok_or_else(|| user("error.gone"))?;
    let (from, to) = period(a, today)?;
    let open = a["open"] == json!(true);
    let mut w = Where::default();
    w.add("customer = ?", [customer.into()]);
    w.add("date <= ?", [to.clone().into()]);
    let invoices = if open { format!("SELECT d.customer_id AS customer, d.date AS date, 1 AS step, 'invoice' AS kind, d.id AS id, d.number AS number, d.order_no AS detail, d.total AS charge, d.paid AS paid FROM docs d WHERE {OPEN}") } else {
        "SELECT d.customer_id AS customer, d.date AS date, 1 AS step, 'invoice' AS kind, d.id AS id, d.number AS number, d.order_no AS detail, d.total AS charge, 0 AS paid FROM docs d WHERE d.kind = 'invoice' AND d.status = 'sent'
            UNION ALL SELECT p.customer_id, p.date, 2, 'payment', p.id, p.number, coalesce(m.name, ''), 0, p.amount FROM payments p LEFT JOIN pay_methods m ON m.id = p.method_id
            UNION ALL SELECT p.customer_id, p.date, 3, 'withheld', p.id, p.number, '', 0, p.withheld FROM payments p WHERE p.withheld > 0
            UNION ALL SELECT d.customer_id, d.lost_date, 4, 'lost', d.id, d.number, d.lost_reason, 0, d.lost FROM docs d WHERE d.kind = 'invoice' AND d.status = 'sent' AND d.lost_date IS NOT NULL".into()
    };
    let found = db::all(c, &format!("SELECT * FROM ({invoices}) {} ORDER BY date, step, id", w.text()), params_from_iter(&w.args), |r| {
        Ok((r.get::<_, String>(1)?, r.get::<_, String>(3)?, r.get::<_, i64>(4)?, r.get::<_, String>(5)?, r.get::<_, String>(6)?, r.get::<_, i64>(7)?, r.get::<_, i64>(8)?))
    })?;
    let (mut opening, mut charged, mut received) = (0i64, 0i64, 0i64);
    let mut rows = vec![];
    for (date, kind, id, number, detail, charge, paid) in found {
        if date < from {
            opening += charge - paid;
            continue;
        }
        charged += charge;
        received += paid;
        let place = if matches!(kind.as_str(), "payment" | "withheld") { "payments" } else { "invoices" };
        rows.push(json!({ "date": date, "kind": kind, "number": number, "detail": detail, "charge": charge, "paid": paid, "balance": opening + charged - received, "target": format!("{place}/{id}") }));
    }
    if opening != 0 {
        rows.insert(0, json!({ "date": from, "kind": "opening", "number": "", "detail": "", "charge": 0, "paid": 0, "balance": opening, "target": null }));
    }
    let lang = settings(c)?["company"]["lang"].as_str().filter(|l| !l.is_empty()).unwrap_or(&env.lang).to_string();
    Ok(json!({ "customer": customer, "customer_name": who.display, "who": who.who, "from": from, "to": to, "open": open, "lang": lang, "opening": opening, "rows": rows, "charged": charged, "received": received, "closing": opening + charged - received }))
}
