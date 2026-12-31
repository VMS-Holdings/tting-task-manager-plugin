//! Customers, items and price lists.
use crate::bank::payer_key;
use crate::docs::{self, LEFT, OPEN};
use crate::store::{Before, Where, begin, change, currency, event, exists, forget, id_of, ids_of, join, json_of, like, opened, page, problem, read, settings, typed};
use crate::{dates, money, pays, recurring};
use chrono::Months;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::types::Value as Sql;
use plugin_kit::rusqlite::{Connection, params, params_from_iter};
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{App, Env, db, now_ms};

const PRICE_TOP: i64 = money::TOP;

pub fn customer_list(app: &App, a: &Value) -> Rpc {
    read(app, a, customer_list_in)
}

pub fn customer_get(app: &App, a: &Value) -> Rpc {
    let out = read(app, a, customer_get_in)?;
    opened(app, "customer", out["id"].as_i64().unwrap_or(0))?;
    Ok(out)
}

pub fn customer_save(app: &App, a: &Value) -> Rpc {
    change(app, a, customer_in)
}

pub fn customer_hide(app: &App, a: &Value) -> Rpc {
    change(app, a, customer_hide_in)
}

pub fn customer_delete(app: &App, a: &Value) -> Rpc {
    change(app, a, customer_delete_in)
}

pub fn item_list(app: &App, a: &Value) -> Rpc {
    read(app, a, item_list_in)
}

pub fn item_get(app: &App, a: &Value) -> Rpc {
    read(app, a, item_get_in)
}

pub fn item_save(app: &App, a: &Value) -> Rpc {
    change(app, a, item_in)
}

pub fn item_hide(app: &App, a: &Value) -> Rpc {
    change(app, a, item_hide_in)
}

pub fn item_delete(app: &App, a: &Value) -> Rpc {
    change(app, a, item_delete_in)
}

pub fn price_get(app: &App, a: &Value) -> Rpc {
    read(app, a, price_get_in)
}

pub fn price_save(app: &App, a: &Value) -> Rpc {
    change(app, a, price_in)
}

pub fn price_delete(app: &App, a: &Value) -> Rpc {
    change(app, a, price_delete_in)
}

fn mail_ok(text: &str) -> bool {
    let Some((name, host)) = text.split_once('@') else { return false };
    !name.is_empty() && !text.contains([' ', ',', ';', '<', '>', '"']) && !text.chars().any(char::is_control) && host.contains('.') && !host.starts_with('.') && !host.ends_with('.') && !host.contains('@')
}

/// Text fields of a form, with what is wrong with them.
struct Form<'a> {
    from: &'a Value,
    problems: Vec<Value>,
}

impl Form<'_> {
    fn text(&mut self, key: &str, most: usize) -> String {
        let text = s(self.from, key);
        if text.chars().count() > most {
            self.problems.push(problem(key, None, "bad.long"));
        }
        text
    }

    fn mail(&mut self, field: &str, line: Option<usize>, text: &str) {
        if !text.is_empty() && !mail_ok(text) {
            self.problems.push(problem(field, line, "bad.email"));
        }
    }

    fn own_fields(&mut self, c: &Connection, kind: &str) -> Out<Value> {
        let mut out = Map::new();
        for (name, v) in self.from["fields"].as_object().into_iter().flatten().take(20) {
            let text = v.as_str().unwrap_or_default();
            if text.chars().count() > 1000 {
                self.problems.push(problem(&format!("fields.{name}"), None, "bad.long"));
            }
            out.insert(name.clone(), json!(text));
        }
        for f in settings(c)?["fields"][kind].as_array().into_iter().flatten().filter(|f| f["need"] == json!(true)) {
            let name = s(f, "name");
            if out.get(&name).and_then(Value::as_str).is_none_or(|v| v.trim().is_empty()) {
                self.problems.push(problem(&format!("fields.{name}"), None, "bad.need"));
            }
        }
        Ok(Value::Object(out))
    }

    fn tax(&mut self, c: &Connection) -> Out<Option<i64>> {
        let tax = id_of(&self.from["tax"]);
        if let Some(id) = tax
            && !exists(c, "taxes WHERE id = ?1", &[id.into()])?
        {
            self.problems.push(problem("tax", None, "bad.tax_gone"));
        }
        Ok(tax)
    }
}

/// Someone else changed or removed the row since the form was opened.
fn conflict(c: &Connection, table: &str, id: Option<i64>, a: &Value, given: &Value) -> Out<Option<Value>> {
    let Some(id) = id else { return Ok(None) };
    let rev = a["rev"].as_i64().or_else(|| given["rev"].as_i64()).unwrap_or(0);
    let now: Option<i64> = db::one(c, &format!("SELECT rev FROM {table} WHERE id = ?1"), [id], |r| r.get(0))?;
    Ok(match now {
        None => Some(json!({ "ok": false, "problems": [], "conflict": { "changed": [], "gone": true } })),
        Some(now) if now != rev && a["force"] != json!(true) => {
            let changed = if table == "customers" { docs::changed_since(c, "customer", id, rev)? } else { vec![] };
            Some(json!({ "ok": false, "problems": [], "conflict": { "changed": changed, "gone": false } }))
        }
        Some(_) => None,
    })
}

// ---------- customers ----------

pub fn customer_list_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    let mut w = Where::default();
    if a["hidden"] != json!(true) {
        w.add("k.hidden = 0", []);
    }
    let q = s(a, "q");
    if !q.is_empty() {
        let found = ["k.display", "k.name", "k.company", "k.email", "k.phone", "k.mobile", "k.tax_no"].map(|column| format!("{column} LIKE ? ESCAPE '\\'")).join(" OR ");
        w.add(found, vec![Sql::Text(like(&q)); 7]);
    }
    let desc = if a["desc"] == json!(true) { "DESC" } else { "ASC" };
    let by = match s(a, "sort").as_str() {
        "company" => "k.company COLLATE NOCASE",
        "email" => "k.email COLLATE NOCASE",
        "receivable" => "receivable",
        "credit" => "credit",
        _ => "k.display COLLATE NOCASE",
    };
    let total = db::count(c, &format!("SELECT count(*) FROM customers k {}", w.text()), params_from_iter(&w.args))?;
    let sql = format!(
        "SELECT k.id, k.display, k.name, k.company, k.email, k.phone, coalesce(o.sum, 0) AS receivable, coalesce(p.sum, 0) - coalesce(g.sum, 0) AS credit, k.hidden, k.sample, k.tax_no, k.mobile FROM customers k
            LEFT JOIN (SELECT d.customer_id, sum({LEFT}) AS sum FROM docs d WHERE {OPEN} GROUP BY d.customer_id) o ON o.customer_id = k.id
            LEFT JOIN (SELECT customer_id, sum(amount + withheld) AS sum FROM payments GROUP BY customer_id) p ON p.customer_id = k.id
            LEFT JOIN (SELECT p.customer_id, sum(a.amount) AS sum FROM allocations a JOIN payments p ON p.id = a.payment_id GROUP BY p.customer_id) g ON g.customer_id = k.id
            {} ORDER BY {by} {desc}, k.display COLLATE NOCASE, k.id LIMIT ? OFFSET ?",
        w.text()
    );
    let (limit, offset) = page(a);
    w.args.extend([limit.into(), offset.into()]);
    let rows = db::all(c, &sql, params_from_iter(&w.args), |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "display": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?, "company": r.get::<_, String>(3)?, "email": r.get::<_, String>(4)?, "phone": r.get::<_, String>(5)?,
            "receivable": r.get::<_, i64>(6)?, "credit": r.get::<_, i64>(7)?, "hidden": r.get::<_, bool>(8)?, "sample": r.get::<_, bool>(9)?, "tax_no": r.get::<_, String>(10)?, "mobile": r.get::<_, String>(11)? }))
    })?;
    Ok(json!({ "more": offset + (rows.len() as i64) < total, "rows": rows, "total": total }))
}

/// The form of a customer.
pub fn customer_form(c: &Connection, id: i64) -> Rpc {
    let sql = "SELECT rev, kind, name, company, display, tax_no, email, phone, mobile, bill_to, ship_to, ship_same, terms, tax_id, price_list_id, memo, fields, hidden, sample, source_plugin, source_id FROM customers WHERE id = ?1";
    let mut out = db::one(c, sql, [id], |r| {
        Ok(json!({ "id": id, "rev": r.get::<_, i64>(0)?, "kind": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?, "company": r.get::<_, String>(3)?, "display": r.get::<_, String>(4)?, "tax_no": r.get::<_, String>(5)?,
            "email": r.get::<_, String>(6)?, "phone": r.get::<_, String>(7)?, "mobile": r.get::<_, String>(8)?, "bill_to": r.get::<_, String>(9)?, "ship_to": r.get::<_, String>(10)?, "ship_same": r.get::<_, bool>(11)?,
            "terms": r.get::<_, String>(12)?, "tax": r.get::<_, Option<i64>>(13)?, "price_list": r.get::<_, Option<i64>>(14)?, "memo": r.get::<_, String>(15)?, "fields": json_of(&r.get::<_, String>(16)?), "hidden": r.get::<_, bool>(17)?,
            "sample": r.get::<_, bool>(18)?, "source": { "from": r.get::<_, Option<String>>(19)?, "id": r.get::<_, Option<String>>(20)? } }))
    })?
    .ok_or_else(|| user("error.gone"))?;
    out["contacts"] = json!(db::all(c, "SELECT name, email, phone FROM contacts WHERE customer_id = ?1 ORDER BY pos", [id], |r| Ok(json!({ "name": r.get::<_, String>(0)?, "email": r.get::<_, String>(1)?, "phone": r.get::<_, String>(2)? })))?);
    out["payers"] = json!(db::all(c, "SELECT name FROM payers WHERE customer_id = ?1 ORDER BY rowid", [id], |r| r.get::<_, String>(0))?);
    Ok(out)
}

pub fn customer_get_in(c: &Connection, env: &Env, a: &Value) -> Rpc {
    const EACH: i64 = 50;
    let id = id_of(&a["id"]).ok_or_else(|| user("error.gone"))?;
    let mut out = customer_form(c, id)?;
    let today = dates::today();
    let day = dates::text(today);
    let (receivable, overdue): (i64, i64) = c
        .prepare_cached(&format!("SELECT coalesce(sum({LEFT}), 0), coalesce(sum(CASE WHEN d.due < ?2 THEN {LEFT} ELSE 0 END), 0) FROM docs d WHERE d.customer_id = ?1 AND {OPEN}"))?
        .query_row((id, &day), |r| Ok((r.get(0)?, r.get(1)?)))?;
    let mut months = vec![];
    for back in (0..6).rev() {
        let month = today.checked_sub_months(Months::new(back)).unwrap_or(today).format("%Y-%m").to_string();
        let sum = |sql: &str| db::count(c, sql, (id, format!("{month}-01"), format!("{month}-31")));
        months.push(json!({ "month": month,
            "billed": sum("SELECT coalesce(sum(total), 0) FROM docs WHERE customer_id = ?1 AND kind = 'invoice' AND status = 'sent' AND date BETWEEN ?2 AND ?3")?,
            "received": sum("SELECT coalesce(sum(amount), 0) FROM payments WHERE customer_id = ?1 AND date BETWEEN ?2 AND ?3")? }));
    }
    let (mut found, mut counts) = (json!({}), json!({}));
    for kind in docs::KINDS {
        found[kind] = json!(docs::rows(c, today, "WHERE d.customer_id = ? AND d.kind = ? ORDER BY d.date DESC, d.id DESC LIMIT ?", &[id.into(), kind.to_string().into(), EACH.into()])?);
        counts[kind] = json!(db::count(c, "SELECT count(*) FROM docs WHERE customer_id = ?1 AND kind = ?2", (id, kind))?);
    }
    let of = json!({ "filter": { "customer": id }, "limit": EACH });
    let (recurring, payments) = (recurring::list_in(c, env, &of)?, pays::list_in(c, env, &of)?);
    found["recurring"] = recurring["rows"].clone();
    counts["recurring"] = recurring["total"].clone();
    counts["payment"] = payments["total"].clone();
    let history = db::all(
        c,
        "SELECT h.id, h.owner, h.owner_id, h.kind, h.text, h.data, h.at, d.number, d.kind FROM comments h LEFT JOIN docs d ON h.owner = 'doc' AND d.id = h.owner_id
            WHERE h.owner = 'customer' AND h.owner_id = ?1 OR h.owner = 'doc' AND h.owner_id IN (SELECT id FROM docs WHERE customer_id = ?1) ORDER BY h.at DESC, h.id DESC LIMIT 30",
        [id],
        |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "owner": r.get::<_, String>(1)?, "of": r.get::<_, i64>(2)?, "kind": r.get::<_, String>(3)?, "text": r.get::<_, String>(4)?, "data": json_of(&r.get::<_, String>(5)?), "at": r.get::<_, i64>(6)?, "number": r.get::<_, Option<String>>(7)?, "doc_kind": r.get::<_, Option<String>>(8)? })),
    )?;
    let more = json!({ "receivable": receivable, "overdue": overdue, "credit": pays::credit_of(c, id)?, "months": months, "docs": found, "payments": payments["rows"], "counts": counts, "history": history });
    join(&mut out, more);
    Ok(out)
}

/// Adds the name a customer pays under. Does nothing when another customer has it.
pub fn learn_payer(c: &Connection, customer: i64, name: &str) -> Out<bool> {
    let key = payer_key(name);
    if key.is_empty() {
        return Ok(false);
    }
    Ok(c.execute("INSERT OR IGNORE INTO payers (key, name, customer_id) VALUES (?1, ?2, ?3)", (key, name.trim(), customer))? > 0)
}

pub fn customer_in(c: &Connection, env: &Env, a: &Value) -> Rpc {
    begin(c, env, None)?;
    let given = &a["customer"];
    let id = id_of(&given["id"]);
    if let Some(answer) = conflict(c, "customers", id, a, given)? {
        return Ok(answer);
    }
    let mut f = Form { from: given, problems: vec![] };
    let (name, company, tax_no, email, phone, mobile) = (f.text("name", 200), f.text("company", 200), f.text("tax_no", 60), f.text("email", 200), f.text("phone", 60), f.text("mobile", 60));
    let (bill_to, ship_to, memo) = (f.text("bill_to", 1000), f.text("ship_to", 1000), f.text("memo", 5000));
    let person = s(given, "kind") == "person";
    let display = Some(f.text("display", 200)).filter(|d| !d.is_empty()).unwrap_or_else(|| if company.is_empty() || person && !name.is_empty() { name.clone() } else { company.clone() });
    if display.is_empty() {
        f.problems.push(problem("display", None, "bad.need"));
    }
    f.mail("email", None, &email);
    let terms = s(given, "terms");
    if !terms.is_empty() && (terms == "own" || !dates::TERMS.contains(&terms.as_str())) {
        f.problems.push(problem("terms", None, "bad.choice"));
    }
    let tax = f.tax(c)?;
    let fields = f.own_fields(c, "customer")?;
    let mut contacts = vec![];
    for (n, one) in given["contacts"].as_array().into_iter().flatten().enumerate() {
        let (name, email, phone) = (s(one, "name"), s(one, "email"), s(one, "phone"));
        if name.is_empty() && email.is_empty() && phone.is_empty() {
            continue;
        }
        if [&name, &email, &phone].iter().any(|t| t.chars().count() > 200) {
            f.problems.push(problem("contacts.name", Some(n), "bad.long"));
        }
        f.mail("contacts.email", Some(n), &email);
        contacts.push((name, email, phone));
    }
    let mut payers: Vec<(String, String)> = vec![];
    for (n, one) in given["payers"].as_array().into_iter().flatten().enumerate() {
        let name = one.as_str().unwrap_or_default().trim();
        let key = payer_key(name);
        if key.is_empty() || payers.iter().any(|(k, _)| *k == key) {
            continue;
        }
        if name.chars().count() > 200 {
            f.problems.push(problem("payers", Some(n), "bad.long"));
        }
        let other = db::one(c, "SELECT k.display FROM payers p JOIN customers k ON k.id = p.customer_id WHERE p.key = ?1 AND p.customer_id <> ?2", (&key, id.unwrap_or(0)), |r| r.get::<_, String>(0))?;
        if let Some(other) = other {
            let mut p = problem("payers", Some(n), "bad.payer_taken");
            p["vars"] = json!({ "name": name, "customer": other });
            f.problems.push(p);
        }
        payers.push((key, name.to_string()));
    }
    if contacts.len() > 30 || payers.len() > 30 {
        f.problems.push(problem(if contacts.len() > 30 { "contacts.name" } else { "payers" }, None, "bad.too_many"));
    }
    if !f.problems.is_empty() {
        return Ok(json!({ "ok": false, "problems": f.problems }));
    }
    let before = id.map(|id| customer_form(c, id)).transpose()?;
    let at = now_ms();
    let id = match id {
        Some(id) => id,
        None => {
            c.execute("INSERT INTO customers (display, rev, created_at, updated_at, source_plugin, source_id) VALUES (?1, 0, ?2, ?2, ?3, ?4)", (&display, at, given["source"]["from"].as_str(), given["source"]["id"].as_str()))?;
            c.last_insert_rowid()
        }
    };
    let ship_same = given["ship_same"].as_bool().unwrap_or(ship_to.is_empty());
    c.execute(
        "UPDATE customers SET kind = ?2, name = ?3, company = ?4, display = ?5, tax_no = ?6, email = ?7, phone = ?8, mobile = ?9, bill_to = ?10, ship_to = ?11, ship_same = ?12, terms = ?13, tax_id = ?14,
            price_list_id = (SELECT id FROM price_lists WHERE id = ?15), memo = ?16, fields = ?17, rev = rev + 1, updated_at = ?18 WHERE id = ?1",
        params![id, if person { "person" } else { "company" }, name, company, display, tax_no, email, phone, mobile, bill_to, ship_to, ship_same, terms, tax, id_of(&given["price_list"]), memo, fields.to_string(), at],
    )?;
    if given["contacts"].is_array() {
        c.execute("DELETE FROM contacts WHERE customer_id = ?1", [id])?;
        for (pos, (name, email, phone)) in contacts.iter().enumerate() {
            c.execute("INSERT INTO contacts (customer_id, pos, name, email, phone) VALUES (?1, ?2, ?3, ?4, ?5)", (id, pos as i64, name, email, phone))?;
        }
    }
    if given["payers"].is_array() {
        c.execute("DELETE FROM payers WHERE customer_id = ?1", [id])?;
        for (key, name) in payers {
            c.execute("INSERT INTO payers (key, name, customer_id) VALUES (?1, ?2, ?3)", (key, name, id))?;
        }
    }
    let now = customer_form(c, id)?;
    match before {
        None => drop(event(c, "customer", id, "created", json!({ "rev": now["rev"] }))?),
        Some(before) => {
            let changed: Vec<String> = now.as_object().into_iter().flatten().filter(|(k, v)| *k != "rev" && before[k.as_str()] != **v).map(|(k, _)| format!("event.field.{}", k)).collect();
            event(c, "customer", id, "changed", json!({ "rev": now["rev"], "fields": changed }))?;
        }
    }
    let twin = exists(c, "customers WHERE display = ?1 COLLATE NOCASE AND id <> ?2", &[display.into(), id.into()])?;
    db::bump(c)?;
    Ok(json!({ "ok": true, "id": id, "twin": twin }))
}

fn hide(c: &Connection, table: &str, a: &Value) -> Rpc {
    let on = a["on"].as_bool().unwrap_or(true);
    let mut kept = Before::keep(c, &[])?;
    let mut changed = 0;
    for id in ids_of(&a["ids"]) {
        kept.add(c, table, "id = ?1", json!(id))?;
        changed += c.execute(&format!("UPDATE {table} SET hidden = ?2, rev = rev + 1, updated_at = ?3 WHERE id = ?1 AND hidden <> ?2"), (id, on, now_ms()))?;
    }
    if changed == 0 {
        return Ok(json!({ "changed": 0 }));
    }
    db::bump(c)?;
    Ok(json!({ "changed": changed, "undo": kept.token(c)? }))
}

pub fn customer_hide_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    hide(c, "customers", a)
}

pub fn customer_used(c: &Connection, id: i64) -> Out<bool> {
    Ok(exists(c, "docs WHERE customer_id = ?1", &[id.into()])? || exists(c, "payments WHERE customer_id = ?1", &[id.into()])? || exists(c, "recurring WHERE customer_id = ?1", &[id.into()])?)
}

pub fn customer_remove(c: &Connection, env: &Env, id: i64) -> Out<()> {
    forget(c, env, "customer", id)?;
    for sql in ["DELETE FROM contacts WHERE customer_id = ?1", "DELETE FROM payers WHERE customer_id = ?1", "UPDATE mails SET customer_id = NULL WHERE customer_id = ?1", "DELETE FROM customers WHERE id = ?1"] {
        c.execute(sql, [id])?;
    }
    Ok(())
}

pub fn customer_delete_in(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let (mut deleted, mut used) = (0, vec![]);
    for id in ids_of(&a["ids"]) {
        if customer_used(c, id)? {
            used.push(id);
        } else if exists(c, "customers WHERE id = ?1", &[id.into()])? {
            customer_remove(c, env, id)?;
            deleted += 1;
        }
    }
    if deleted > 0 {
        db::bump(c)?;
    }
    Ok(json!({ "deleted": deleted, "used": used }))
}

// ---------- items ----------

const ITEM: &str = "i.id, i.kind, i.name, i.sku, i.unit, i.price, i.detail, i.tax_id, i.fields, i.hidden, i.sample, i.rev";

fn item_row(r: &plugin_kit::rusqlite::Row<'_>) -> plugin_kit::rusqlite::Result<Value> {
    Ok(json!({ "id": r.get::<_, i64>(0)?, "kind": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?, "sku": r.get::<_, String>(3)?, "unit": r.get::<_, String>(4)?, "price": money::text(r.get(5)?, 4), "detail": r.get::<_, String>(6)?,
        "tax": r.get::<_, Option<i64>>(7)?, "fields": json_of(&r.get::<_, String>(8)?), "hidden": r.get::<_, bool>(9)?, "sample": r.get::<_, bool>(10)?, "rev": r.get::<_, i64>(11)? }))
}

pub fn item_list_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    let mut w = Where::default();
    if a["hidden"] != json!(true) {
        w.add("i.hidden = 0", []);
    }
    let q = s(a, "q");
    if !q.is_empty() {
        w.add("i.name LIKE ? ESCAPE '\\' OR i.sku LIKE ? ESCAPE '\\' OR i.detail LIKE ? ESCAPE '\\'", vec![Sql::Text(like(&q)); 3]);
    }
    let desc = if a["desc"] == json!(true) { "DESC" } else { "ASC" };
    let by = match s(a, "sort").as_str() {
        "sku" => "i.sku COLLATE NOCASE",
        "price" => "i.price",
        "kind" => "i.kind",
        "unit" => "i.unit",
        _ => "i.name COLLATE NOCASE",
    };
    let total = db::count(c, &format!("SELECT count(*) FROM items i {}", w.text()), params_from_iter(&w.args))?;
    let (limit, offset) = page(a);
    w.args.extend([limit.into(), offset.into()]);
    let mut rows = db::all(c, &format!("SELECT {ITEM} FROM items i {} ORDER BY {by} {desc}, i.name COLLATE NOCASE, i.id LIMIT ? OFFSET ?", w.text()), params_from_iter(&w.args), item_row)?;
    if let Some(list) = id_of(&a["price_list"]) {
        let digits = currency(c)?.1;
        for row in &mut rows {
            let price = money::parse(&typed(&row["price"]), 4)?;
            row["listed"] = json!(money::text(docs::listed(c, Some(list), row["id"].as_i64().unwrap_or(0), price, digits)?, 4));
        }
    }
    Ok(json!({ "more": offset + (rows.len() as i64) < total, "rows": rows, "total": total }))
}

pub fn item_get_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    db::one(c, &format!("SELECT {ITEM} FROM items i WHERE i.id = ?1"), [id_of(&a["id"])], item_row)?.ok_or_else(|| user("error.gone"))
}

pub fn item_in(c: &Connection, env: &Env, a: &Value) -> Rpc {
    begin(c, env, None)?;
    let given = &a["item"];
    let id = id_of(&given["id"]);
    if let Some(answer) = conflict(c, "items", id, a, given)? {
        return Ok(answer);
    }
    let mut f = Form { from: given, problems: vec![] };
    let (name, sku, unit, detail) = (f.text("name", 300), f.text("sku", 100), f.text("unit", 30), f.text("detail", 3000));
    if name.is_empty() {
        f.problems.push(problem("name", None, "bad.need"));
    }
    let price = match money::parse(&typed(&given["price"]), 4) {
        Ok(n) if (0..=PRICE_TOP).contains(&n) => n,
        wrong => {
            let key = if typed(&given["price"]).is_empty() { "bad.need".into() } else { wrong.map_or_else(|e| e.1, |n| if n < 0 { "bad.price" } else { "bad.total_top" }.into()) };
            f.problems.push(problem("price", None, &key));
            0
        }
    };
    let tax = f.tax(c)?;
    let fields = f.own_fields(c, "item")?;
    if !f.problems.is_empty() {
        return Ok(json!({ "ok": false, "problems": f.problems }));
    }
    let at = now_ms();
    let id = match id {
        Some(id) => id,
        None => {
            c.execute("INSERT INTO items (name, price, rev, created_at, updated_at, source_plugin, source_id) VALUES (?1, 0, 0, ?2, ?2, ?3, ?4)", (&name, at, given["source"]["from"].as_str(), given["source"]["id"].as_str()))?;
            c.last_insert_rowid()
        }
    };
    let kind = if s(given, "kind") == "service" { "service" } else { "goods" };
    c.execute("UPDATE items SET kind = ?2, name = ?3, sku = ?4, unit = ?5, price = ?6, detail = ?7, tax_id = ?8, fields = ?9, rev = rev + 1, updated_at = ?10 WHERE id = ?1", params![id, kind, name, sku, unit, price, detail, tax, fields.to_string(), at])?;
    let twin = exists(c, "items WHERE name = ?1 COLLATE NOCASE AND id <> ?2", &[name.into(), id.into()])?;
    db::bump(c)?;
    Ok(json!({ "ok": true, "id": id, "twin": twin }))
}

pub fn item_hide_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    hide(c, "items", a)
}

/// Used in a document or in the text of a recurring invoice.
pub fn item_used(c: &Connection, id: i64) -> Out<bool> {
    Ok(exists(c, "doc_lines WHERE item_id = ?1", &[id.into()])? || exists(c, "recurring r, json_each(r.doc, '$.lines') l WHERE json_extract(l.value, '$.item') = ?1", &[id.into()])?)
}

pub fn item_delete_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    let (mut deleted, mut used) = (0, vec![]);
    for id in ids_of(&a["ids"]) {
        if item_used(c, id)? {
            used.push(id);
            continue;
        }
        c.execute("DELETE FROM price_list_items WHERE item_id = ?1", [id])?;
        deleted += c.execute("DELETE FROM items WHERE id = ?1", [id])?;
    }
    if deleted > 0 {
        db::bump(c)?;
    }
    Ok(json!({ "deleted": deleted, "used": used }))
}

// ---------- price lists ----------

pub fn price_get_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    let id = id_of(&a["id"]).ok_or_else(|| user("error.gone"))?;
    let mut out = db::one(c, "SELECT rev, name, mode, percent FROM price_lists WHERE id = ?1", [id], |r| Ok(json!({ "id": id, "rev": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "mode": r.get::<_, String>(2)?, "percent": money::text(r.get(3)?, 3) })))?.ok_or_else(|| user("error.gone"))?;
    out["items"] = json!(db::all(c, "SELECT p.item_id, p.price, i.name, i.price FROM price_list_items p JOIN items i ON i.id = p.item_id WHERE p.list_id = ?1 ORDER BY i.name COLLATE NOCASE", [id], |r| {
        Ok(json!({ "item": r.get::<_, i64>(0)?, "price": money::text(r.get(1)?, 4), "name": r.get::<_, String>(2)?, "usual": money::text(r.get(3)?, 4) }))
    })?);
    out["customers"] = json!(db::count(c, "SELECT count(*) FROM customers WHERE price_list_id = ?1", [id])?);
    Ok(out)
}

pub fn price_in(c: &Connection, env: &Env, a: &Value) -> Rpc {
    begin(c, env, None)?;
    let given = &a["list"];
    let id = id_of(&given["id"]);
    if let Some(answer) = conflict(c, "price_lists", id, a, given)? {
        return Ok(answer);
    }
    let mut f = Form { from: given, problems: vec![] };
    let name = f.text("name", 100);
    if name.is_empty() {
        f.problems.push(problem("name", None, "bad.need"));
    } else if exists(c, "price_lists WHERE name = ?1 COLLATE NOCASE AND id <> ?2", &[name.clone().into(), id.unwrap_or(0).into()])? {
        f.problems.push(problem("name", None, "bad.name_used"));
    }
    let mode = if s(given, "mode") == "items" { "items" } else { "percent" };
    let mut percent = 0;
    if mode == "percent" {
        match money::parse(&typed(&given["percent"]), 3) {
            Ok(n) if (-money::WHOLE..=10 * money::WHOLE).contains(&n) => percent = n,
            Ok(_) => f.problems.push(problem("percent", None, "bad.list_percent")),
            Err(_) if typed(&given["percent"]).is_empty() => f.problems.push(problem("percent", None, "bad.need")),
            Err(e) => f.problems.push(problem("percent", None, &e.1)),
        }
    }
    let mut prices = vec![];
    for (n, one) in given["items"].as_array().into_iter().flatten().enumerate().filter(|(_, one)| !typed(&one["price"]).is_empty()) {
        match (id_of(&one["item"]), money::parse(&typed(&one["price"]), 4)) {
            (Some(item), Ok(price)) if (0..=PRICE_TOP).contains(&price) => prices.push((item, price)),
            (_, Err(e)) => f.problems.push(problem("price", Some(n), &e.1)),
            _ => f.problems.push(problem("price", Some(n), "bad.price")),
        }
    }
    if !f.problems.is_empty() {
        return Ok(json!({ "ok": false, "problems": f.problems }));
    }
    let id = match id {
        Some(id) => id,
        None => {
            c.execute("INSERT INTO price_lists (name, mode, rev) VALUES (?1, ?2, 0)", (&name, mode))?;
            c.last_insert_rowid()
        }
    };
    c.execute("UPDATE price_lists SET name = ?2, mode = ?3, percent = ?4, rev = rev + 1 WHERE id = ?1", (id, name, mode, percent))?;
    if given["items"].is_array() || mode == "percent" {
        c.execute("DELETE FROM price_list_items WHERE list_id = ?1", [id])?;
    }
    for (item, price) in prices.iter().filter(|_| mode == "items") {
        c.execute("INSERT OR REPLACE INTO price_list_items (list_id, item_id, price) SELECT ?1, id, ?3 FROM items WHERE id = ?2", (id, item, price))?;
    }
    db::bump(c)?;
    Ok(json!({ "ok": true, "id": id }))
}

pub fn price_delete_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    let id = id_of(&a["id"]).ok_or_else(|| user("error.gone"))?;
    let customers = c.execute("UPDATE customers SET price_list_id = NULL WHERE price_list_id = ?1", [id])?;
    c.execute("UPDATE docs SET price_list_id = NULL WHERE price_list_id = ?1", [id])?;
    c.execute("DELETE FROM price_list_items WHERE list_id = ?1", [id])?;
    if c.execute("DELETE FROM price_lists WHERE id = ?1", [id])? == 0 {
        return Err(user("error.gone"));
    }
    db::bump(c)?;
    Ok(json!({ "customers": customers }))
}
