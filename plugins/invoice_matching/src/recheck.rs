//! The list shows stored results. After a change this finds the invoices it reaches and compares only those again.
use crate::compare::{self, Found};
use crate::model::{self, Invoice, Limits};
use crate::pairs;
use crate::words;
use crate::world::{self, Fleet, World};
use plugin_kit::db::{self, all};
use plugin_kit::rpc::Out;
use plugin_kit::rusqlite::{Connection, params};
use std::collections::{BTreeSet, HashMap};

/// What a change starts from. Ids that are not there reach nothing.
#[derive(Clone, Debug, Default)]
pub struct Touch {
    pub invoices: Vec<i64>,
    pub orders: Vec<i64>,
    pub suppliers: Vec<i64>,
    pub costs: Vec<i64>,
    /// Limits, or anything else every result hangs on.
    pub all: bool,
}

impl Touch {
    pub fn invoice(id: i64) -> Self {
        Touch { invoices: vec![id], ..Self::default() }
    }
    pub fn order(id: i64) -> Self {
        Touch { orders: vec![id], ..Self::default() }
    }
    pub fn supplier(id: i64) -> Self {
        Touch { suppliers: vec![id], ..Self::default() }
    }
    pub fn cost(id: i64) -> Self {
        Touch { costs: vec![id], ..Self::default() }
    }
}

fn ids(c: &Connection, sql: &str, p: impl plugin_kit::rusqlite::Params) -> Out<Vec<i64>> {
    Ok(all(c, sql, p, |r| r.get(0))?)
}

/// The invoices whose result hangs on what is touched, as things are now. A later invoice never changes an earlier one.
fn reach(c: &Connection, t: &Touch, fleet: &Fleet) -> Out<BTreeSet<i64>> {
    if t.all {
        return Ok(ids(c, "SELECT id FROM invoices", [])?.into_iter().collect());
    }
    let mut out = BTreeSet::new();
    let on_cost = |key: &world::CostKey, sample: bool, after: i64| -> Out<Vec<i64>> {
        let sql = "SELECT l.invoice_id, coalesce(nullif(l.ship, ''), i.ship), coalesce(nullif(l.voyage, ''), i.voyage) FROM invoice_lines l JOIN invoices i ON i.id = l.invoice_id
                   WHERE l.kind = ?1 AND l.kind <> '' AND i.sample = ?2 AND i.id > ?3";
        let found = all(c, sql, params![key.2, sample, after], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
        Ok(found.into_iter().filter(|(_, ship, voyage)| fleet.cost_key(ship, voyage, &key.2) == *key).map(|(id, _, _)| id).collect())
    };
    for id in &t.invoices {
        let Some(v) = model::find(c, *id)? else { continue };
        out.insert(v.id);
        out.extend(ids(c, "SELECT id FROM invoices WHERE order_id = ?1 AND id > ?2", params![v.order_id, v.id])?);
        let twins = "SELECT id FROM invoices WHERE supplier_id = ?1 AND id > ?2 AND sample = ?3 AND ((number_key = ?4 AND number_key <> '') OR (currency = ?5 AND total = ?6 AND issued = ?7))";
        out.extend(ids(c, twins, params![v.supplier_id, v.id, v.sample, words::number_key(&v.number), v.currency, v.total, v.issued])?);
        let keys: BTreeSet<_> = v.lines.iter().filter(|l| !l.kind.is_empty()).map(|l| fleet.cost_key(&v.ship_of(l), &v.voyage_of(l), &l.kind)).collect();
        for key in keys {
            out.extend(on_cost(&key, v.sample, v.id)?);
        }
    }
    for id in &t.orders {
        out.extend(ids(c, "SELECT id FROM invoices WHERE order_id = ?1", [id])?);
    }
    for id in &t.suppliers {
        out.extend(ids(c, "SELECT id FROM invoices WHERE supplier_id = ?1", [id])?);
    }
    if !t.costs.is_empty() {
        for x in model::costs(c, None)?.iter().filter(|x| t.costs.contains(&x.id)) {
            out.extend(on_cost(&fleet.cost_key(&x.ship, &x.voyage, &x.kind), x.sample, 0)?);
        }
    }
    Ok(out)
}

/// Makes a change, then compares again whatever hung on it before or hangs on it now. `work` may name what it made.
pub fn around<T>(c: &Connection, touch: Touch, work: impl FnOnce(&Connection) -> Out<(T, Touch)>) -> Out<T> {
    let fleet = Fleet::load(c)?;
    let mut dirty = reach(c, &touch, &fleet)?;
    let (out, made) = work(c)?;
    let now = Fleet::load(c)?;
    let limits = world::limits(c)?;
    if now == fleet {
        for t in [&touch, &made] {
            dirty.extend(reach(c, t, &now)?);
        }
    } else {
        // Two names became one ship, or one became two.
        dirty = reach(c, &Touch { all: true, ..Touch::default() }, &now)?;
    }
    for id in dirty {
        store(c, id, &now, &limits)?;
    }
    db::bump(c)?;
    Ok(out)
}

/// What an invoice looks like now.
pub fn look(c: &Connection, v: &Invoice, fleet: &Fleet, limits: &Limits) -> Out<(World, Found)> {
    let w = world::around(c, v, fleet, &limits.base)?;
    let f = compare::compare(v, &w, fleet, limits);
    Ok((w, f))
}

fn store(c: &Connection, id: i64, fleet: &Fleet, limits: &Limits) -> Out<()> {
    let Some(v) = model::find(c, id)? else { return Ok(()) };
    let (_, f) = look(c, &v, fleet, limits)?;
    if f.result == v.result && f.reasons == v.reasons {
        return Ok(());
    }
    c.prepare_cached("UPDATE invoices SET result = ?2, reasons = ?3 WHERE id = ?1")?.execute(params![id, f.result, model::reasons_text(&f.reasons)])?;
    if f.result != v.result && !v.is_reading() {
        event(c, id, "plugin", "result", "", &v.result, f.result)?;
    }
    Ok(())
}

pub fn event(c: &Connection, invoice: i64, who: &str, what: &str, field: &str, was: &str, now: &str) -> Out<()> {
    c.prepare_cached("INSERT INTO events (invoice_id, at, who, what, field, was, now) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")?
        .execute(params![invoice, plugin_kit::now_ms(), who, what, field, words::clip(was, 200), words::clip(now, 200)])?;
    Ok(())
}

pub fn known_pairs(c: &Connection, supplier: Option<i64>) -> Out<HashMap<String, String>> {
    Ok(all(c, "SELECT from_key, to_key FROM memories WHERE supplier_id = ?1 AND what = 'pair'", [supplier], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect())
}

/// Pairs the lines of one invoice again. A decided one keeps its pairs.
pub fn pair(c: &Connection, v: &mut Invoice) -> Out<()> {
    if v.decided() {
        return Ok(());
    }
    let order = v.order_id.map(|id| model::order(c, id)).transpose()?.flatten();
    let earlier = order.as_ref().map(|o| world::earlier(c, o, if v.id > 0 { v.id } else { i64::MAX }, v.sample)).transpose()?.unwrap_or_default();
    pairs::pair(v, order.as_ref(), &earlier, &known_pairs(c, v.supplier_id)?);
    Ok(())
}

/// Attaches the open invoices with this order number that have no order, or one of another supplier while this one is of their own. Pairs every open
/// invoice of the order again. How many were attached, and the orders they came from.
pub fn attach(c: &Connection, order: i64) -> Out<(usize, Vec<i64>)> {
    let Some(o) = model::order(c, order)? else { return Ok((0, vec![])) };
    let waiting = "SELECT i.id, i.order_no, i.order_id FROM invoices i LEFT JOIN orders o ON o.id = i.order_id
                   WHERE i.order_hand = 0 AND i.mode = 'order' AND i.sample = ?1 AND i.state IN ('new', 'hold') AND i.order_no <> '' AND i.order_id IS NOT ?2
                   AND (i.order_id IS NULL OR (i.supplier_id = ?3 AND o.supplier_id IS NOT ?3)) ORDER BY i.id";
    let key = words::number_key(&o.number);
    let found = all(c, waiting, params![o.sample, order, o.supplier_id], |r| Ok((r.get(0)?, r.get::<_, String>(1)?, r.get::<_, Option<i64>>(2)?)))?;
    let new: Vec<(i64, Option<i64>)> = found.into_iter().filter(|(_, no, _)| words::number_key(no) == key).map(|(id, _, from)| (id, from)).collect();
    for (id, _) in &new {
        c.execute("UPDATE invoices SET order_id = ?2, rev = rev + 1 WHERE id = ?1", [*id, order])?;
        event(c, *id, "plugin", "linked", "", "", &o.number)?;
    }
    for id in ids(c, "SELECT id FROM invoices WHERE order_id = ?1 AND state IN ('new', 'hold') ORDER BY id", [order])? {
        let mut v = model::get(c, id)?;
        let was: Vec<_> = v.lines.iter().map(|l| (l.order_line, l.hand)).collect();
        pair(c, &mut v)?;
        if was != v.lines.iter().map(|l| (l.order_line, l.hand)).collect::<Vec<_>>() {
            v.rev += 1;
            model::put(c, &mut v)?;
        }
    }
    Ok((new.len(), new.into_iter().filter_map(|(_, from)| from).collect()))
}

/// How many open results other limits would change.
pub fn would_change(c: &Connection, other: &Limits) -> Out<i64> {
    let fleet = Fleet::load(c)?;
    let mut n = 0;
    for id in ids(c, "SELECT id FROM invoices WHERE state IN ('new', 'hold')", [])? {
        let mut v = model::get(c, id)?;
        if other.base != world::limits(c)?.base && v.currency != other.base {
            v.rate = None;
        }
        if look(c, &v, &fleet, other)?.1.result != v.result {
            n += 1;
        }
    }
    Ok(n)
}

