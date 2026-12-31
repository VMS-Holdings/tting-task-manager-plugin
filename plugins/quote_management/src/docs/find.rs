//! Finding documents: the state a person sees, the lists, and the conditions of a view.
use crate::store::{Where, currency, id_of, id_of as id, json_of, like, page, settings, typed};
use crate::{dates, money};
use chrono::NaiveDate;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::types::Value as Sql;
use plugin_kit::rusqlite::{Connection, params_from_iter};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{Env, db};

/// A living invoice comes from this document, or a delivery note was made from one.
pub const BILLED: &str = "(EXISTS (SELECT 1 FROM doc_links l JOIN docs i ON i.id = l.to_id WHERE l.from_id = d.id AND i.kind = 'invoice' AND i.status <> 'void')
    OR d.kind = 'delivery' AND EXISTS (SELECT 1 FROM doc_links l JOIN docs i ON i.id = l.from_id WHERE l.to_id = d.id AND i.kind = 'invoice' AND i.status <> 'void'))";
/// What is still to come, whatever the state.
pub const LEFT: &str = "(CASE WHEN d.status = 'void' THEN 0 ELSE d.total - d.paid - d.lost END)";
/// An invoice that was sent and is not settled.
pub const OPEN: &str = "d.kind = 'invoice' AND d.status = 'sent' AND d.lost_date IS NULL AND d.total > d.paid";

/// The state a person sees, in SQL for the table `docs d`.
pub fn state(today: NaiveDate) -> String {
    format!(
        "(CASE d.kind
            WHEN 'quote' THEN CASE WHEN {BILLED} THEN 'invoiced' WHEN d.status <> 'sent' THEN d.status WHEN d.due < '{today}' THEN 'expired' ELSE 'sent' END
            WHEN 'delivery' THEN CASE WHEN d.status = 'void' THEN 'void' WHEN {BILLED} THEN 'invoiced' ELSE d.status END
            ELSE CASE WHEN d.status <> 'sent' THEN d.status WHEN d.paid >= d.total THEN 'paid' WHEN d.lost_date IS NOT NULL THEN 'written_off'
                WHEN d.due < '{today}' THEN 'overdue' WHEN d.paid > 0 THEN 'partial' ELSE 'sent' END END)"
    )
}

/// `tail`: what follows `FROM docs d`.
pub fn rows(c: &Connection, today: NaiveDate, tail: &str, args: &[Sql]) -> Out<Vec<Value>> {
    let sql = format!(
        "SELECT d.id, d.kind, d.number, d.date, d.due, d.ref, d.order_no, d.customer_id, d.who_name, {}, d.total, {LEFT}, (SELECT count(*) FROM files f WHERE f.owner = 'doc' AND f.owner_id = d.id),
            d.mailed_at IS NOT NULL, d.promise_date, d.sample, d.fields, d.rev, (SELECT name FROM staff s WHERE s.id = d.staff_id), d.paid FROM docs d {tail}",
        state(today)
    );
    Ok(db::all(c, &sql, params_from_iter(args), |r| {
        let (due, status): (Option<String>, String) = (r.get(4)?, r.get(9)?);
        let late = due.as_deref().filter(|_| status == "overdue").and_then(|d| dates::parse(d).ok()).map_or(0, |d| (today - d).num_days());
        Ok(json!({
            "id": r.get::<_, i64>(0)?, "kind": r.get::<_, String>(1)?, "number": r.get::<_, String>(2)?, "date": r.get::<_, String>(3)?, "due": due, "ref": r.get::<_, String>(5)?, "order_no": r.get::<_, String>(6)?,
            "customer": r.get::<_, i64>(7)?, "customer_name": r.get::<_, String>(8)?, "status": status, "late_days": late, "total": r.get::<_, i64>(10)?, "left": r.get::<_, i64>(11)?, "files": r.get::<_, i64>(12)?,
            "mailed": r.get::<_, bool>(13)?, "promise": r.get::<_, Option<String>>(14)?, "sample": r.get::<_, bool>(15)?, "fields": json_of(&r.get::<_, String>(16)?), "rev": r.get::<_, i64>(17)?,
            "staff_name": r.get::<_, Option<String>>(18)?, "paid": r.get::<_, i64>(19)?,
        }))
    })?)
}

enum Of {
    Text(String),
    Day(&'static str),
    Money(&'static str),
    State,
    Customer,
    Staff,
    Item,
    Tax,
}

fn field(name: &str) -> Option<Of> {
    Some(match name {
        "number" => Of::Text("d.number".into()),
        "ref" => Of::Text("d.ref".into()),
        "order_no" => Of::Text("d.order_no".into()),
        "notes" => Of::Text("d.notes".into()),
        "date" => Of::Day("d.date"),
        "due" => Of::Day("d.due"),
        "total" => Of::Money("d.total"),
        "left" => Of::Money(LEFT),
        "status" => Of::State,
        "customer" => Of::Customer,
        "staff" => Of::Staff,
        "item" => Of::Item,
        "tax" => Of::Tax,
        other => Of::Text(format!("coalesce(json_extract(d.fields, '$.\"{}\"'), '')", other.strip_prefix("fields.").filter(|n| !n.is_empty() && !n.contains(['"', '\'', '\\', '?']))?)),
    })
}

/// One condition of a view: `{ field, op, value }`. An error says what is wrong with it.
pub fn rule(rule: &Value, digits: u32) -> Out<(String, Vec<Sql>)> {
    let (op, text) = (s(rule, "op"), typed(&rule["value"]));
    let wrong = || user("bad.rule");
    let of = field(&s(rule, "field")).ok_or_else(wrong)?;
    if text.is_empty() && op != "empty" {
        return Err(user("bad.need"));
    }
    let named = |id_column: &str, name: &str| -> Out<(String, Vec<Sql>)> {
        let same = |not: &str| match id(&rule["value"]) {
            Some(id) => (format!("{not}coalesce({id_column} = ?, 0)"), vec![id.into()]),
            None => (format!("{not}coalesce({name} = ? COLLATE NOCASE, 0)"), vec![text.clone().into()]),
        };
        match op.as_str() {
            "is" => Ok(same("")),
            "not" => Ok(same("NOT ")),
            "has" => Ok((format!("{name} LIKE ? ESCAPE '\\'"), vec![like(&text).into()])),
            "empty" => Ok((format!("coalesce({id_column}, 0) = 0"), vec![])),
            _ => Err(wrong()),
        }
    };
    let ordered = |column: &str, value: Sql| {
        let sign = match op.as_str() {
            "is" => "=",
            "not" => "<>",
            "from" => ">=",
            "to" => "<=",
            _ => return Err(wrong()),
        };
        Ok((format!("coalesce({column} {sign} ?, {})", i32::from(op == "not")), vec![value]))
    };
    match of {
        Of::Text(column) => match op.as_str() {
            "is" => Ok((format!("{column} = ? COLLATE NOCASE"), vec![text.into()])),
            "not" => Ok((format!("{column} <> ? COLLATE NOCASE"), vec![text.into()])),
            "has" => Ok((format!("{column} LIKE ? ESCAPE '\\'"), vec![like(&text).into()])),
            "from" => Ok((format!("{column} >= ? COLLATE NOCASE"), vec![text.into()])),
            "to" => Ok((format!("{column} <= ? COLLATE NOCASE"), vec![text.into()])),
            "empty" => Ok((format!("{column} = ''"), vec![])),
            _ => Err(wrong()),
        },
        Of::Day(column) if op == "empty" => Ok((format!("coalesce({column}, '') = ''"), vec![])),
        Of::Day(column) => ordered(column, dates::text(dates::parse(&text)?).into()),
        Of::Money(column) if op == "empty" => Ok((format!("{column} = 0"), vec![])),
        Of::Money(column) => ordered(column, money::parse(&text, digits)?.into()),
        Of::State => match op.as_str() {
            "is" | "has" => Ok(("st = ?".into(), vec![text.into()])),
            "not" => Ok(("st <> ?".into(), vec![text.into()])),
            _ => Err(wrong()),
        },
        Of::Customer => named("d.customer_id", "d.who_name"),
        Of::Staff => named("d.staff_id", "(SELECT name FROM staff s WHERE s.id = d.staff_id)"),
        Of::Item => {
            let any = |test: &str| format!("EXISTS (SELECT 1 FROM doc_lines l WHERE l.doc_id = d.id AND l.part = 0 AND {test})");
            match (op.as_str(), id(&rule["value"])) {
                ("is", Some(id)) => Ok((any("l.item_id = ?"), vec![id.into()])),
                ("not", Some(id)) => Ok((format!("NOT {}", any("l.item_id = ?")), vec![id.into()])),
                ("is", None) => Ok((any("l.name = ? COLLATE NOCASE"), vec![text.into()])),
                ("not", None) => Ok((format!("NOT {}", any("l.name = ? COLLATE NOCASE")), vec![text.into()])),
                ("has", _) => Ok((any("(l.name LIKE ? ESCAPE '\\' OR l.detail LIKE ? ESCAPE '\\')"), vec![like(&text).into(), like(&text).into()])),
                _ => Err(wrong()),
            }
        }
        Of::Tax => {
            let any = |test: &str| format!("EXISTS (SELECT 1 FROM doc_lines l WHERE l.doc_id = d.id AND l.tax_rate IS NOT NULL AND {test})");
            let (test, value): (&str, Sql) = match (op.as_str(), id(&rule["value"])) {
                ("empty", _) => return Ok((format!("NOT {}", any("1")), vec![])),
                (_, Some(id)) => ("l.tax_id = ?", id.into()),
                ("has", None) => ("l.tax_name LIKE ? ESCAPE '\\'", like(&text).into()),
                (_, None) => ("l.tax_name = ? COLLATE NOCASE", text.clone().into()),
            };
            match op.as_str() {
                "is" | "has" => Ok((any(test), vec![value])),
                "not" => Ok((format!("NOT {}", any(test)), vec![value])),
                _ => Err(wrong()),
            }
        }
    }
}

/// Conditions of `docs.list` as rules, so that the search and the views find the same.
fn filter_rules(f: &Value) -> Vec<Value> {
    let names = [("number", "number", "has"), ("ref", "ref", "has"), ("from", "date", "from"), ("to", "date", "to"), ("due_from", "due", "from"), ("due_to", "due", "to"),
        ("item", "item", "has"), ("min", "total", "from"), ("max", "total", "to"), ("customer", "customer", "is"), ("staff", "staff", "is"), ("tax", "tax", "is"), ("order_no", "order_no", "has")];
    names.iter().filter(|(key, ..)| !typed(&f[key]).is_empty()).map(|(key, field, op)| json!({ "field": field, "op": op, "value": f[key] })).collect()
}

/// The conditions of `docs.list`. The query must name the shown state `st`.
pub fn conditions(c: &Connection, today: NaiveDate, a: &Value) -> Out<Where> {
    let digits = currency(c)?.1;
    let mut w = Where::default();
    w.add("d.kind = ?", [s(a, "kind").into()]);
    let mut rules = filter_rules(&a["filter"]);
    let view = s(a, "view");
    let days = |n: i64| dates::text(dates::plus(today, n));
    match view.as_str() {
        "" | "all" => {}
        "partial" => w.add("st = 'partial' OR st = 'overdue' AND d.paid > 0", []),
        "unpaid" => w.add(OPEN, []),
        "today" => w.add(format!("{OPEN} AND d.due = ?"), [days(0).into()]),
        "soon" => w.add(format!("{OPEN} AND d.due > ? AND d.due <= ?"), [days(0).into(), days(30).into()]),
        "later" => w.add(format!("{OPEN} AND (d.due IS NULL OR d.due > ?)"), [days(30).into()]),
        own => match own.strip_prefix('v').and_then(|n| n.parse::<i64>().ok()) {
            None => w.add("st = ?", [own.to_string().into()]),
            Some(id) => {
                let kept: String = db::one(c, "SELECT rules FROM views WHERE id = ?1", [id], |r| r.get(0))?.ok_or_else(|| user("error.gone"))?;
                rules.extend(json_of(&kept).as_array().cloned().unwrap_or_default());
            }
        },
    }
    for r in &rules {
        let (sql, args) = rule(r, digits)?;
        w.add(sql, args);
    }
    let states: Vec<Sql> = a["filter"]["status"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|s| s.to_string().into()).collect();
    if !states.is_empty() {
        let partial = if states.contains(&Sql::Text("partial".into())) { " OR st = 'overdue' AND d.paid > 0" } else { "" };
        w.add(format!("st IN ({}){partial}", vec!["?"; states.len()].join(", ")), states);
    }
    if let Some(ids) = a["ids"].as_array() {
        let ids: Vec<i64> = ids.iter().filter_map(Value::as_i64).collect();
        w.add("d.id IN (SELECT value FROM json_each(?))", [json!(ids).to_string().into()]);
    }
    let q = s(a, "q");
    if !q.is_empty() {
        let found = ["d.number", "d.ref", "d.order_no", "d.who_name"].map(|column| format!("{column} LIKE ? ESCAPE '\\'")).join(" OR ");
        w.add(found, vec![Sql::Text(like(&q)); 4]);
    }
    Ok(w)
}

fn order(a: &Value) -> String {
    let desc = if a["desc"].as_bool().unwrap_or(true) { "DESC" } else { "ASC" };
    let by = match s(a, "sort").as_str() {
        "number" => format!("length(d.number) {desc}, d.number"),
        "ref" => "d.ref COLLATE NOCASE".into(),
        "order_no" => "d.order_no COLLATE NOCASE".into(),
        "customer" => "d.who_name COLLATE NOCASE".into(),
        "status" => "st".into(),
        "due" => "d.due".into(),
        "total" => "d.total".into(),
        "left" => LEFT.into(),
        "staff" => "(SELECT name FROM staff s WHERE s.id = d.staff_id) COLLATE NOCASE".into(),
        _ => "d.date".into(),
    };
    format!("ORDER BY {by} {desc}, d.date DESC, d.id DESC")
}

pub fn list_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    list_on(c, dates::today(), a)
}

pub fn list_on(c: &Connection, today: NaiveDate, a: &Value) -> Rpc {
    let w = conditions(c, today, a)?;
    // The state is worked out in a joined row of its own, so that the conditions can name it.
    let from = format!("JOIN (SELECT d.id AS state_of, {} AS st FROM docs d WHERE d.kind = ?) ON state_of = d.id {}", state(today), w.text());
    let mut args: Vec<Sql> = vec![s(a, "kind").into()];
    args.extend(w.args);
    let (total, sum, left): (i64, i64, i64) = c.prepare_cached(&format!("SELECT count(*), coalesce(sum(CASE WHEN d.status = 'void' THEN 0 ELSE d.total END), 0), coalesce(sum({LEFT}), 0) FROM docs d {from}"))?.query_row(params_from_iter(&args), |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    let (limit, offset) = page(a);
    args.extend([limit.into(), offset.into()]);
    let rows = rows(c, today, &format!("{from} {} LIMIT ? OFFSET ?", order(a)), &args)?;
    Ok(json!({ "more": offset + (rows.len() as i64) < total, "rows": rows, "total": total, "sum": sum, "left": left }))
}

/// Delivery notes of a customer that no invoice is for.
pub fn unbilled(c: &Connection, today: NaiveDate, customer: i64) -> Out<Vec<Value>> {
    rows(c, today, &format!("WHERE d.customer_id = ? AND d.kind = 'delivery' AND d.status = 'issued' AND NOT {BILLED} ORDER BY d.date, d.id"), &[customer.into()])
}

pub fn deliveries_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    Ok(json!({ "rows": match id_of(&a["customer"]) { Some(id) => unbilled(c, dates::today(), id)?, None => vec![] } }))
}

pub fn last_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    let mut w = Where::default();
    w.add("d.customer_id = ?", [id_of(&a["customer"]).unwrap_or(0).into()]);
    w.add("d.kind = ?", [if s(a, "kind") == "quote" { "quote" } else { "invoice" }.to_string().into()]);
    w.add("l.part = 0", []);
    match id_of(&a["item"]) {
        Some(id) => w.add("l.item_id = ? OR l.item_id IS NULL AND l.name = (SELECT name FROM items WHERE id = ?) COLLATE NOCASE", [id.into(), id.into()]),
        None => w.add("l.name = ? COLLATE NOCASE", [s(a, "name").into()]),
    }
    let state = state(dates::today());
    match s(a, "status").as_str() {
        "" | "all" => w.add("d.status <> 'void'", []),
        status => w.add(format!("{state} = ?"), [status.to_string().into()]),
    }
    let sql = format!("SELECT d.id, d.number, d.date, {state}, l.qty, l.unit, l.price FROM doc_lines l JOIN docs d ON d.id = l.doc_id {} ORDER BY d.date DESC, d.id DESC, l.pos LIMIT 30", w.text());
    let rows = db::all(c, &sql, params_from_iter(&w.args), |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "number": r.get::<_, String>(1)?, "date": r.get::<_, String>(2)?, "status": r.get::<_, String>(3)?, "qty": money::text(r.get(4)?, 4), "unit": r.get::<_, String>(5)?, "price": money::text(r.get(6)?, 4) }))
    })?;
    Ok(json!({ "rows": rows }))
}

pub fn columns_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    let kind = s(a, "kind");
    let mut keys: Vec<String> = match kind.as_str() {
        "quote" => vec!["date", "number", "ref", "customer", "status", "due", "total", "staff", "files"],
        "delivery" => vec!["date", "number", "ref", "customer", "status", "total", "staff", "files"],
        "invoice" => vec!["date", "number", "order_no", "customer", "status", "due", "total", "left", "ref", "staff", "promise", "files"],
        _ => return Err(user("bad.kind")),
    }
    .into_iter()
    .map(String::from)
    .collect();
    let fields = settings(c)?["fields"][&kind].clone();
    keys.extend(fields.as_array().into_iter().flatten().map(|f| format!("fields.{}", s(f, "name"))));
    Ok(json!({ "columns": keys.iter().map(|k| json!({ "key": k })).collect::<Vec<_>>() }))
}
