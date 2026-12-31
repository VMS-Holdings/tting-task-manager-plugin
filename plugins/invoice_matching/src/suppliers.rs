//! Suppliers, the accounts that were checked, and what a person's corrections taught.
use crate::dates;
use crate::model::{self, Revs, crossed, revs_text};
use crate::num::{self, Dec, money_text};
use crate::recheck::{self, Touch, event};
use crate::words;
use crate::world;
use chrono::Days;
use plugin_kit::db::{all, count, one};
use plugin_kit::rpc::{Fault, Out, Rpc, user};
use plugin_kit::rusqlite::{Connection, Row, params};
use plugin_kit::serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub struct Supplier {
    pub id: i64,
    pub name: String,
    pub aliases: Vec<String>,
    pub currency: Option<String>,
    pub terms: Option<String>,
    pub date_order: Option<String>,
    pub sample: bool,
    pub revs: Revs,
    pub rev: i64,
}

fn row(r: &Row) -> plugin_kit::rusqlite::Result<Supplier> {
    Ok(Supplier {
        id: r.get("id")?, name: r.get("name")?, aliases: model::list(&r.get::<_, String>("aliases")?), currency: r.get("currency")?, terms: r.get("terms")?, date_order: r.get("date_order")?,
        sample: r.get("sample")?, revs: model::revs(&r.get::<_, String>("revs")?), rev: r.get("rev")?,
    })
}

pub fn all_of(c: &Connection) -> Out<Vec<Supplier>> {
    Ok(all(c, "SELECT * FROM suppliers ORDER BY name COLLATE NOCASE, id", [], row)?)
}

pub fn find(c: &Connection, id: i64) -> Out<Option<Supplier>> {
    Ok(one(c, "SELECT * FROM suppliers WHERE id = ?1", [id], row)?)
}

pub fn get(c: &Connection, id: i64) -> Out<Supplier> {
    find(c, id)?.ok_or_else(|| user("error.not_there"))
}

/// The supplier with this name, or one whose other names hold it.
pub fn named(c: &Connection, name: &str, sample: bool) -> Out<Option<i64>> {
    let key = words::supplier_key(name);
    if key.is_empty() {
        return Ok(None);
    }
    if let Some(id) = one(c, "SELECT id FROM suppliers WHERE name_key = ?1 AND sample = ?2 ORDER BY id LIMIT 1", params![key, sample], |r| r.get(0))? {
        return Ok(Some(id));
    }
    let others = all(c, "SELECT id, aliases FROM suppliers WHERE aliases <> '[]' AND sample = ?1 ORDER BY id", [sample], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    Ok(others.into_iter().find(|(_, a)| model::list(a).iter().any(|a| words::supplier_key(a) == key)).map(|(id, _)| id))
}

pub fn ensure(c: &Connection, name: &str, sample: bool) -> Out<Option<i64>> {
    let name = words::flat(name, 120);
    if let Some(id) = named(c, &name, sample)? {
        return Ok(Some(id));
    }
    if words::supplier_key(&name).is_empty() {
        return Ok(None);
    }
    c.execute("INSERT INTO suppliers (name, name_key, sample) VALUES (?1, ?2, ?3)", params![name, words::supplier_key(&name), sample])?;
    Ok(Some(c.last_insert_rowid()))
}

/// A supplier that came with one invoice, and nothing more is known of it.
pub fn is_new(c: &Connection, id: i64) -> Out<bool> {
    let sql = "SELECT (SELECT count(*) FROM invoices WHERE supplier_id = ?1) + (SELECT count(*) FROM orders WHERE supplier_id = ?1) + (SELECT count(*) FROM accounts WHERE supplier_id = ?1)
               + (SELECT rev - 1 FROM suppliers WHERE id = ?1)";
    Ok(count(c, sql, [id])? <= 1)
}

/// Removes a supplier that a corrected name left behind with nothing on it.
pub fn sweep(c: &Connection, id: Option<i64>) -> Out<()> {
    if let Some(id) = id {
        c.execute(
            "DELETE FROM suppliers WHERE id = ?1 AND rev = 1 AND aliases = '[]' AND NOT EXISTS (SELECT 1 FROM invoices WHERE supplier_id = ?1) AND NOT EXISTS (SELECT 1 FROM orders WHERE supplier_id = ?1)
             AND NOT EXISTS (SELECT 1 FROM accounts WHERE supplier_id = ?1) AND NOT EXISTS (SELECT 1 FROM memories WHERE supplier_id = ?1)",
            [id],
        )?;
    }
    Ok(())
}

pub fn remember(c: &Connection, supplier: i64, what: &str, from: &str, to_key: &str, to: &str) -> Out<()> {
    let key = words::text_key(from);
    if key.is_empty() {
        return Ok(());
    }
    if to_key.is_empty() {
        c.execute("DELETE FROM memories WHERE supplier_id = ?1 AND what = ?2 AND from_key = ?3", params![supplier, what, key])?;
        return Ok(());
    }
    c.execute(
        "INSERT INTO memories (supplier_id, what, from_key, from_text, to_key, to_text, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT (supplier_id, what, from_key) DO UPDATE SET to_key = excluded.to_key, to_text = excluded.to_text, at = excluded.at",
        params![supplier, what, key, words::clip(from, 200), to_key, words::clip(to, 200), plugin_kit::now_ms()],
    )?;
    Ok(())
}

pub fn learn(c: &Connection, supplier: i64, field: &str, value: &str) -> Out<()> {
    let sql = match field {
        "currency" => "UPDATE suppliers SET currency = ?2 WHERE id = ?1",
        "terms" => "UPDATE suppliers SET terms = ?2 WHERE id = ?1",
        _ => "UPDATE suppliers SET date_order = ?2 WHERE id = ?1",
    };
    c.execute(sql, params![supplier, value])?;
    Ok(())
}

/// The account becomes one of those that were checked.
pub fn trust(c: &Connection, supplier: i64, account: &str, how: &str) -> Out<()> {
    let key = words::account_key(account);
    if !key.is_empty() {
        c.execute(
            "INSERT INTO accounts (supplier_id, account, account_key, how, at) VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT (supplier_id, account_key) DO NOTHING",
            params![supplier, account, key, how, plugin_kit::now_ms()],
        )?;
    }
    Ok(())
}

/// Takes back what an approval taught when it is reopened, unless another approved invoice names the same account.
pub fn distrust(c: &Connection, supplier: i64, account: &str, approved_at: i64) -> Out<()> {
    let key = words::account_key(account);
    let others: Vec<String> = all(c, "SELECT account FROM invoices WHERE supplier_id = ?1 AND state = 'approved'", [supplier], |r| r.get(0))?;
    if !key.is_empty() && others.iter().all(|a| words::account_key(a) != key) {
        c.execute("DELETE FROM accounts WHERE supplier_id = ?1 AND account_key = ?2 AND at >= ?3", params![supplier, key, approved_at])?;
    }
    Ok(())
}

struct Drift {
    invoice: i64,
    number: String,
    order: i128,
    billed: i128,
    /// The rules found this one within the limits.
    within: bool,
}

/// What was billed above the price of the order in the last twelve months, by supplier and currency.
fn drifts(c: &Connection, supplier: Option<i64>) -> Out<BTreeMap<(i64, String), Vec<Drift>>> {
    let from = dates::iso(dates::today().checked_sub_days(Days::new(365)).unwrap_or_default());
    let sql = "SELECT i.supplier_id, i.currency, i.id, i.number, i.reasons, l.qty, l.price, l.discount, l.amount, ol.price FROM invoice_lines l JOIN invoices i ON i.id = l.invoice_id
               JOIN order_lines ol ON ol.id = l.order_line_id JOIN orders o ON o.id = ol.order_id
               WHERE i.supplier_id IS NOT NULL AND (?1 IS NULL OR i.supplier_id = ?1) AND i.state <> 'rejected' AND i.currency = o.currency AND i.currency <> '' AND coalesce(i.issued, i.received) >= ?2 ORDER BY i.id";
    let mut out: BTreeMap<(i64, String), Vec<Drift>> = BTreeMap::new();
    let dec = |t: Option<String>| t.and_then(|t| Dec::of(&t));
    let rows = all(c, sql, params![supplier, from], |r| {
        let line = model::Line { qty: dec(r.get(5)?), price: dec(r.get(6)?), discount: r.get(7)?, amount: r.get(8)?, ..model::Line::default() };
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?, line, dec(r.get(9)?)))
    })?;
    for (supplier, cur, id, number, reasons, line, price) in rows {
        let expected = price.zip(line.signed_qty(&cur)).and_then(|(p, q)| p.mul(q)?.minor(num::digits(&cur)));
        let (Some(net), Some(expected)) = (line.net(&cur), expected) else { continue };
        let of = out.entry((supplier, cur)).or_default();
        if of.last().is_none_or(|d| d.invoice != id) {
            let over = ["line_price", "line_price_new", "line_amount", "over_total", "over_subtotal"];
            let within = !model::reasons(&reasons).iter().any(|r| over.contains(&r.code.as_str()));
            of.push(Drift { invoice: id, number, order: 0, billed: 0, within });
        }
        if let Some(d) = of.last_mut() {
            d.order += expected;
            d.billed += i128::from(net);
        }
    }
    Ok(out)
}

fn drift_json(cur: &str, of: &[Drift], rows: bool) -> Value {
    let (order, billed) = of.iter().fold((0, 0), |(a, b), d| (a + d.order, b + d.billed));
    let more: Vec<&Drift> = of.iter().filter(|d| d.billed > d.order).collect();
    let percent = (order != 0).then(|| num::percent(num::money_dec(billed - order, cur), num::money_dec(order, cur))).flatten();
    let mut out = json!({ "currency": cur, "amount": money_text(billed - order, cur), "percent": percent.map(|p| p.to_string()),
        "flag": more.len() >= 3 && more.iter().all(|d| d.within) && billed > order });
    if rows {
        let row = |d: &Drift| json!({ "invoice": { "id": d.invoice, "number": d.number }, "order": money_text(d.order, cur), "billed": money_text(d.billed, cur), "diff": money_text(d.billed - d.order, cur) });
        out["rows"] = of.iter().rev().filter(|d| d.billed != d.order).map(row).collect();
    }
    out
}

pub fn list(c: &Connection, q: &str) -> Rpc {
    let drifts = drifts(c, None)?;
    let q = q.to_lowercase();
    let mut rows = vec![];
    let sql = "SELECT count(*), coalesce(sum(state IN ('new', 'hold') AND result IN ('look', 'stop')), 0) FROM invoices WHERE supplier_id = ?1";
    for s in all_of(c)?.into_iter().filter(|s| q.is_empty() || std::iter::once(&s.name).chain(&s.aliases).any(|n| n.to_lowercase().contains(&q))) {
        let (n, open): (i64, i64) = one(c, sql, [s.id], |r| Ok((r.get(0)?, r.get(1)?)))?.unwrap_or_default();
        let drift: Vec<Value> = drifts.iter().filter(|((id, _), _)| *id == s.id).map(|((_, cur), of)| drift_json(cur, of, false)).collect();
        let flag = drift.iter().any(|d| d["flag"] == true);
        rows.push(json!({ "id": s.id, "name": s.name, "invoices": n, "open": open, "drift": drift, "flag": flag, "sample": s.sample }));
    }
    Ok(json!({ "rows": rows }))
}

pub fn json(c: &Connection, id: i64) -> Rpc {
    let s = get(c, id)?;
    let accounts: Vec<Value> = world::accounts(c, id)?.iter().map(|a| json!({ "id": a.id, "account": a.account, "at": a.at, "how": a.how })).collect();
    let memories = all(c, "SELECT id, what, from_text, to_text FROM memories WHERE supplier_id = ?1 ORDER BY what, from_text", [id], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "what": r.get::<_, String>(1)?, "from": r.get::<_, String>(2)?, "to": r.get::<_, String>(3)? }))
    })?;
    let drift: Vec<Value> = drifts(c, Some(id))?.iter().map(|((_, cur), of)| drift_json(cur, of, true)).collect();
    Ok(json!({ "id": id, "rev": s.rev, "name": s.name, "aliases": s.aliases, "currency": s.currency, "terms": s.terms, "date_order": s.date_order, "sample": s.sample,
        "invoices": count(c, "SELECT count(*) FROM invoices WHERE supplier_id = ?1", [id])?, "accounts": accounts, "memories": memories, "drift": drift }))
}

pub fn currency(text: &str) -> Out<String> {
    let t = text.trim().to_uppercase();
    if t.is_empty() || (t.len() == 3 && t.bytes().all(|b| b.is_ascii_uppercase())) { Ok(t) } else { Err(user("error.currency")) }
}

pub fn terms(text: &str) -> Out<String> {
    if text.trim().is_empty() { Ok(String::new()) } else { dates::terms_text(text).ok_or_else(|| user("error.terms")) }
}

pub fn save(c: &Connection, args: &Value) -> Rpc {
    let id = args["id"].as_i64().unwrap_or_default();
    let Some(mut s) = find(c, id)? else { return Ok(json!({ "gone": true })) };
    let set = &args["set"];
    let some = |t: String| Some(t).filter(|t| !t.is_empty());
    let mut new = s.clone();
    if let Some(name) = set["name"].as_str() {
        new.name = words::flat(name, 120);
        if words::supplier_key(&new.name).is_empty() {
            return Err(user("error.supplier"));
        }
        if named(c, &new.name, s.sample)?.is_some_and(|other| other != id) {
            return Err(user("error.supplier_exists"));
        }
    }
    if let Some(a) = set["aliases"].as_array() {
        new.aliases = a.iter().filter_map(|a| a.as_str().map(|a| words::flat(a, 120))).filter(|a| !words::supplier_key(a).is_empty()).take(30).collect();
        for a in &new.aliases {
            if named(c, a, s.sample)?.is_some_and(|other| other != id) {
                return Err(user("error.supplier_exists"));
            }
        }
    }
    let text = |k: &str| set.get(k).map(|v| v.as_str().unwrap_or_default().to_string());
    if let Some(t) = text("currency") {
        new.currency = some(currency(&t)?);
    }
    if let Some(t) = text("terms") {
        new.terms = some(terms(&t)?);
    }
    if let Some(t) = text("date_order") {
        new.date_order = dates::Order::of(&t).map(|_| t);
    }
    let fields = |s: &Supplier| [("name", json!(s.name)), ("aliases", json!(s.aliases)), ("currency", json!(s.currency)), ("terms", json!(s.terms)), ("date_order", json!(s.date_order))];
    let changed: Vec<_> = fields(&s).into_iter().zip(fields(&new)).filter(|(a, b)| a != b).map(|(a, b)| (a.0, a.1, b.1)).collect();
    let opened = args["rev"].as_i64().unwrap_or(s.rev);
    let conflict: Vec<Value> = changed.iter().filter(|(f, _, _)| crossed(&s.revs, f, opened)).map(|(f, now, mine)| json!({ "field": f, "now": now, "mine": mine })).collect();
    if !conflict.is_empty() && args["force"] != true {
        return Ok(json!({ "conflict": conflict, "rev": s.rev }));
    }
    if !changed.is_empty() {
        s.rev += 1;
        for (f, _, _) in &changed {
            new.revs.insert((*f).to_string(), s.rev);
        }
        recheck::around(c, Touch::supplier(id), |c| {
            c.execute(
                "UPDATE suppliers SET name = ?2, name_key = ?3, aliases = ?4, currency = ?5, terms = ?6, date_order = ?7, revs = ?8, rev = ?9 WHERE id = ?1",
                params![id, new.name, words::supplier_key(&new.name), json!(new.aliases).to_string(), new.currency, new.terms, new.date_order, revs_text(&new.revs), s.rev],
            )?;
            Ok(((), Touch::default()))
        })?;
    }
    Ok(json!({ "supplier": json(c, id)? }))
}

pub fn merge(c: &Connection, from: i64, into: i64, who: &str) -> Rpc {
    let (a, b) = (get(c, from)?, get(c, into)?);
    if from == into || a.sample != b.sample {
        return Err(user("error.same"));
    }
    recheck::around(c, Touch { suppliers: vec![from, into], ..Touch::default() }, |c| {
        for id in all(c, "SELECT id FROM invoices WHERE supplier_id = ?1", [from], |r| r.get::<_, i64>(0))? {
            event(c, id, who, "merged", "supplier", &a.name, &b.name)?;
        }
        c.execute("UPDATE invoices SET supplier_id = ?2, rev = rev + 1 WHERE supplier_id = ?1", [from, into])?;
        c.execute("UPDATE orders SET supplier_id = ?2, rev = rev + 1 WHERE supplier_id = ?1", [from, into])?;
        c.execute("UPDATE OR IGNORE accounts SET supplier_id = ?2 WHERE supplier_id = ?1", [from, into])?;
        c.execute("UPDATE OR IGNORE memories SET supplier_id = ?2 WHERE supplier_id = ?1", [from, into])?;
        let mut aliases = b.aliases.clone();
        for name in std::iter::once(&a.name).chain(&a.aliases) {
            let key = words::supplier_key(name);
            if key != words::supplier_key(&b.name) && aliases.iter().all(|x| words::supplier_key(x) != key) {
                aliases.push(name.clone());
            }
        }
        c.execute(
            "UPDATE suppliers SET aliases = ?2, currency = coalesce(currency, ?3), terms = coalesce(terms, ?4), date_order = coalesce(date_order, ?5), rev = rev + 1 WHERE id = ?1",
            params![into, json!(aliases).to_string(), a.currency, a.terms, a.date_order],
        )?;
        c.execute("DELETE FROM suppliers WHERE id = ?1", [from])?;
        let mut touch = Touch::supplier(into);
        for order in all(c, "SELECT id FROM orders WHERE supplier_id = ?1", [into], |r| r.get::<_, i64>(0))? {
            touch.orders.extend(recheck::attach(c, order)?.1);
        }
        Ok(((), touch))
    })?;
    Ok(json!({ "id": into }))
}

pub fn deletable(c: &Connection, id: i64) -> Out<Supplier> {
    let s = get(c, id)?;
    if count(c, "SELECT (SELECT count(*) FROM invoices WHERE supplier_id = ?1) + (SELECT count(*) FROM orders WHERE supplier_id = ?1)", [id])? > 0 {
        return Err(user("error.has_invoices"));
    }
    Ok(s)
}

pub fn delete(c: &Connection, id: i64) -> Rpc {
    deletable(c, id)?;
    recheck::around(c, Touch::default(), |c| {
        c.execute("DELETE FROM suppliers WHERE id = ?1", [id])?;
        Ok(((), Touch::default()))
    })?;
    Ok(json!({}))
}

fn owner(c: &Connection, sql: &str, id: i64) -> Out<i64> {
    one(c, sql, [id], |r| r.get(0))?.ok_or_else(gone)
}

fn gone() -> Fault {
    user("error.not_there")
}

pub fn forget(c: &Connection, memory: i64) -> Rpc {
    let s = owner(c, "SELECT supplier_id FROM memories WHERE id = ?1", memory)?;
    recheck::around(c, Touch::default(), |c| Ok((c.execute("DELETE FROM memories WHERE id = ?1", [memory])?, Touch::default())))?;
    Ok(json!({ "supplier": json(c, s)? }))
}

pub fn drop_account(c: &Connection, account: i64) -> Rpc {
    let s = owner(c, "SELECT supplier_id FROM accounts WHERE id = ?1", account)?;
    recheck::around(c, Touch::supplier(s), |c| Ok((c.execute("DELETE FROM accounts WHERE id = ?1", [account])?, Touch::default())))?;
    Ok(json!({ "supplier": json(c, s)? }))
}
