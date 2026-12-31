//! What is there, what comes and what goes. The stock of an item is the sum of its moves up to today.
use crate::cx::{Cx, id_of, number_of, text_of};
use crate::orders::field;
use crate::{dates, undo};
use plugin_kit::rpc::{Out, Rpc, not_found, s, user};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{db, now_ms};
use std::collections::HashMap;

const MOST: i64 = 999_999_999_000;

pub fn call(cx: &Cx, name: &str, a: &Value) -> Rpc {
    match name {
        "use" => take(cx, a),
        "count" => count(cx, a),
        "set" => set(cx, a),
        "delete" => delete(cx, a),
        _ => Err(not_found(name)),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Level {
    pub stock: i64,
    /// On its way by the chosen day, what is late included.
    pub coming: i64,
    /// On its way at any time.
    pub coming_all: i64,
    /// Use that is written down for days to come, up to the chosen one.
    pub planned: i64,
    /// In orders that are not confirmed.
    pub drafted: i64,
}

impl Level {
    pub fn forecast(&self) -> i64 {
        self.stock + self.coming - self.planned
    }
}

/// Of the items in `ids`, or of all.
pub fn levels(cx: &Cx, ids: Option<&[i64]>, days: i64) -> Out<HashMap<i64, Level>> {
    let (today, until) = (cx.day(), dates::text(dates::plus(cx.today, days)));
    let of = |column: &str| if ids.is_some() { format!("{column} IN (SELECT value FROM json_each(?1))") } else { "?1 IS NULL".to_string() };
    let ids = ids.map(|ids| json!(ids).to_string());
    let mut out = HashMap::<i64, Level>::new();
    let moves = format!(
        "SELECT item_id, sum(CASE WHEN day <= ?2 THEN qty ELSE 0 END), sum(CASE WHEN day > ?2 AND day <= ?3 AND kind = 'use' THEN -qty ELSE 0 END) FROM moves WHERE {} GROUP BY item_id",
        of("item_id")
    );
    for (item, stock, planned) in db::all(cx.c, &moves, params![ids, today, until], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))? {
        out.insert(item, Level { stock, planned, ..Level::default() });
    }
    let coming = format!(
        "SELECT l.item_id, sum(rl.due_qty), sum(CASE WHEN r.due <= ?2 THEN rl.due_qty ELSE 0 END)
         FROM receipts r JOIN receipt_lines rl ON rl.receipt_id = r.id JOIN order_lines l ON l.id = rl.order_line_id WHERE r.state = 'open' AND {} GROUP BY l.item_id",
        of("l.item_id")
    );
    for (item, all, soon) in db::all(cx.c, &coming, params![ids, until], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))? {
        let level = out.entry(item).or_default();
        (level.coming_all, level.coming) = (all, soon);
    }
    let drafted = format!(
        "SELECT l.item_id, sum(l.qty) FROM orders o JOIN order_lines l ON l.order_id = o.id WHERE o.state IN ('draft', 'sent', 'approval') AND l.item_id IS NOT NULL AND {} GROUP BY l.item_id",
        of("l.item_id")
    );
    for (item, qty) in db::all(cx.c, &drafted, [&ids], |r| Ok((r.get(0)?, r.get(1)?)))? {
        out.entry(item).or_default().drafted = qty;
    }
    Ok(out)
}

/// How much of each item was used from one day to another, both counted.
pub fn used(c: &Connection, item: Option<i64>, from: chrono::NaiveDate, to: chrono::NaiveDate) -> Out<HashMap<i64, i64>> {
    let one = if item.is_some() { "item_id = ?1" } else { "?1 IS NULL" };
    let sql = format!("SELECT item_id, -sum(qty) FROM moves WHERE {one} AND kind = 'use' AND day BETWEEN ?2 AND ?3 GROUP BY item_id");
    Ok(db::all(c, &sql, params![item, dates::text(from), dates::text(to)], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect())
}

/// `which` is a condition on `m` with one mark.
pub fn moves(c: &Connection, which: &str, id: i64) -> Out<Vec<Value>> {
    let sql = format!(
        "SELECT m.id, m.day, m.qty, m.kind, m.note, coalesce((SELECT r.number FROM receipt_lines rl JOIN receipts r ON r.id = rl.receipt_id WHERE rl.id = m.receipt_line_id), '')
         FROM moves m WHERE {which} = ?1 ORDER BY m.day DESC, m.id DESC LIMIT 200"
    );
    Ok(db::all(c, &sql, [id], |r| {
        let kind: String = r.get(3)?;
        Ok(json!({ "id": r.get::<_, i64>(0)?, "day": r.get::<_, String>(1)?, "qty": r.get::<_, i64>(2)?, "own": own(&kind), "kind": kind, "note": r.get::<_, String>(4)?, "ref": r.get::<_, String>(5)? }))
    })?)
}

/// Receipts and returns make their moves themselves.
fn own(kind: &str) -> bool {
    !matches!(kind, "receipt" | "return")
}

pub fn put(c: &Connection, item_id: i64, day: &str, qty: i64, kind: &str, receipt_line: Option<i64>, note: &str) -> Out<i64> {
    c.prepare_cached("INSERT INTO moves (item_id, day, qty, kind, receipt_line_id, note, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")?
        .execute(params![item_id, day, qty, kind, receipt_line, note, now_ms()])?;
    Ok(c.last_insert_rowid())
}

fn there(c: &Connection, item_id: i64) -> Out<()> {
    if db::count(c, "SELECT count(*) FROM items WHERE id = ?1", [item_id])? == 0 { Err(user("error.gone")) } else { Ok(()) }
}

fn take(cx: &Cx, a: &Value) -> Rpc {
    let rows = a["rows"].as_array().filter(|r| !r.is_empty()).ok_or_else(|| user("error.nothing_chosen"))?;
    if rows.len() > 10_000 {
        return Err(user("error.too_many_rows"));
    }
    let mut ids = vec![];
    for row in rows {
        let item = id_of(row, "item_id")?;
        there(cx.c, item)?;
        let day = dates::text(dates::need(&s(row, "day"))?);
        ids.push(put(cx.c, item, &day, -number_of(&row["qty"], 1, MOST)?, "use", None, &text_of(&row["note"], 200)?)?);
    }
    db::bump(cx.c)?;
    let made: Vec<undo::Scope> = ids.iter().map(|id| ("moves", "id", *id)).collect();
    let undo = undo::keep(cx.c, undo::before(cx.c, &[])?, &made)?;
    Ok(json!({ "n": ids.len(), "ids": ids, "undo": undo }))
}

/// Sets the stock of a day to what was counted.
fn count(cx: &Cx, a: &Value) -> Rpc {
    let item = id_of(a, "item_id")?;
    there(cx.c, item)?;
    let qty = number_of(&a["qty"], 0, MOST)?;
    let day = past_day(cx, &s(a, "day"))?;
    let (was, n): (i64, i64) = db::one(cx.c, "SELECT coalesce(sum(CASE WHEN day <= ?2 THEN qty END), 0), count(*) FROM moves WHERE item_id = ?1", params![item, day], |r| Ok((r.get(0)?, r.get(1)?)))?.unwrap_or_default();
    if was == qty {
        return Ok(json!({ "move": null, "was": was }));
    }
    let id = put(cx.c, item, &day, qty - was, if n == 0 { "start" } else { "count" }, None, &text_of(&a["note"], 200)?)?;
    db::bump(cx.c)?;
    Ok(json!({ "move": moves(cx.c, "m.id", id)?.pop(), "was": was }))
}

/// Today when it is empty, and never a day to come: what was not there yet cannot be counted.
pub fn past_day(cx: &Cx, day: &str) -> Out<String> {
    let day = if day.is_empty() { cx.today } else { dates::need(day)? };
    if day > cx.today { Err(user("error.day_future")) } else { Ok(dates::text(day)) }
}

fn changeable(cx: &Cx, id: i64) -> Out<String> {
    let kind: String = db::one(cx.c, "SELECT kind FROM moves WHERE id = ?1", [id], |r| r.get(0))?.ok_or_else(|| user("error.gone"))?;
    if own(&kind) { Ok(kind) } else { Err(user("error.move_fixed")) }
}

fn set(cx: &Cx, a: &Value) -> Rpc {
    let id = id_of(a, "id")?;
    let kind = changeable(cx, id)?;
    if let Some(day) = a["day"].as_str() {
        let day = if kind == "use" { dates::text(dates::need(day)?) } else { past_day(cx, day)? };
        field::put(cx.c, "moves", "id", "day", id, &json!(day))?;
    }
    if !a["qty"].is_null() {
        let qty = if kind == "use" { -number_of(&a["qty"], 1, MOST)? } else { number_of(&a["qty"], -MOST, MOST)? };
        field::put(cx.c, "moves", "id", "qty", id, &json!(qty))?;
    }
    if !a["note"].is_null() {
        field::put(cx.c, "moves", "id", "note", id, &json!(text_of(&a["note"], 200)?))?;
    }
    db::bump(cx.c)?;
    Ok(json!({ "move": moves(cx.c, "m.id", id)?.pop() }))
}

fn delete(cx: &Cx, a: &Value) -> Rpc {
    let id = id_of(a, "id")?;
    changeable(cx, id)?;
    let before = undo::before(cx.c, &[("moves", "id", id)])?;
    cx.c.execute("DELETE FROM moves WHERE id = ?1", [id])?;
    db::bump(cx.c)?;
    Ok(json!({ "undo": undo::keep(cx.c, before, &[])? }))
}
