//! Spare parts: their stock with every change of it, and what is kept back for repair work or on its way.
use crate::common::{Cx, PRICE, QTY, day_of, divide, exact, id, ids, keep_ids, kept_ids, number, number_or_null, text, units};
use crate::{assets, files, forecast, names, state, story};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::{Row, params};
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

// ---------- numbers ----------
/// In whole hundredths. `available` is stock less what is reserved, kitted and staged.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Counts {
    pub stock: i64,
    pub assigned: i64,
    pub reserved: i64,
    pub kitted: i64,
    pub staged: i64,
    pub ordered: i64,
}

impl Counts {
    pub fn committed(&self) -> i64 {
        self.reserved + self.kitted + self.staged
    }

    pub fn available(&self) -> i64 {
        self.stock - self.committed()
    }
}

/// The average price after `got` more at `price`. Both prices are whole ten-thousandths.
pub fn average(stock: i64, old: Option<i64>, got: i64, price: Option<i64>) -> Option<i64> {
    match (old, price) {
        _ if got <= 0 => old,
        (_, None) => old,
        (Some(old), Some(new)) if stock > 0 => {
            let sum = i128::from(stock) * i128::from(old) + i128::from(got) * i128::from(new);
            Some(divide(sum, i128::from(stock + got)))
        }
        (_, new) => new,
    }
}

/// How many to order: up to the most there should be, else up to the least once it is below that.
pub fn proposal(stock: i64, ordered: i64, low: Option<i64>, high: Option<i64>) -> Option<i64> {
    let to = high.or_else(|| low.filter(|low| stock < *low))?;
    Some(to - stock - ordered).filter(|n| *n > 0)
}

pub fn is_short(stock: i64, low: Option<i64>) -> bool {
    low.is_some_and(|low| stock < low)
}

/// The counts of every part that is not deleted, by its id.
pub fn counts(x: &Cx) -> Out<HashMap<i64, Counts>> {
    let mut out: HashMap<i64, Counts> = db::all(x.c, "SELECT id, stock FROM parts WHERE deleted IS NULL", [], |r| {
        Ok((r.get(0)?, Counts { stock: r.get(1)?, ..Counts::default() }))
    })?
    .into_iter()
    .collect();
    let kept = "SELECT p.part_id, p.state, SUM(p.qty) FROM work_parts p JOIN works w ON w.id = p.work_id
        WHERE p.state <> 'issued' AND w.deleted IS NULL AND w.status IN ('open', 'hold', 'doing') GROUP BY p.part_id, p.state";
    for (part, state, qty) in db::all(x.c, kept, [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))? {
        let Some(c) = out.get_mut(&part) else { continue };
        match state.as_str() {
            "assigned" => c.assigned = qty,
            "reserved" => c.reserved = qty,
            "kitted" => c.kitted = qty,
            _ => c.staged = qty,
        }
    }
    let ordered = "SELECT part_id, SUM(MAX(qty - got, 0)) FROM (
            SELECT i.part_id, i.qty, COALESCE(g.got, 0) AS got
            FROM order_items i JOIN orders o ON o.id = i.order_id LEFT JOIN (SELECT item_id, SUM(qty) AS got FROM receipt_items GROUP BY item_id) g ON g.item_id = i.id
            WHERE o.status IN ('waiting', 'approved', 'partial') AND i.part_id IS NOT NULL
        ) GROUP BY part_id";
    for (part, qty) in db::all(x.c, ordered, [], |r| Ok((r.get::<_, i64>(0)?, r.get(1)?)))? {
        if let Some(c) = out.get_mut(&part) {
            c.ordered = qty;
        }
    }
    Ok(out)
}

/// Changes the stock and keeps why. With a price and more in stock, the average price is counted again. Gives the new stock.
#[allow(clippy::too_many_arguments)]
pub fn change(x: &Cx, part: i64, delta: i64, why: &str, reference: Option<i64>, price: Option<i64>, note: &str, at: i64) -> Out<i64> {
    let found = db::one(x.c, "SELECT stock, price, sample FROM parts WHERE id = ?1", [part], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?, r.get::<_, i64>(2)?))
    })?;
    let (stock, old, sample) = found.ok_or_else(|| user("error.gone"))?;
    if delta == 0 {
        return Ok(stock);
    }
    let now = stock + delta;
    let sql = "UPDATE parts SET stock = ?2, price = ?3, updated = ?4, version = version + 1 WHERE id = ?1";
    x.c.execute(sql, params![part, now, average(stock, old, delta, price), x.now])?;
    let sql = "INSERT INTO stock_log (part_id, at, delta, stock, why, ref_id, price, note, sample) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)";
    x.c.execute(sql, params![part, at, delta, now, why, reference, price, note, sample])?;
    Ok(now)
}

// ---------- arguments ----------
/// A number of at least 0, or nothing.
pub fn amount_of(a: &Value, key: &str, scale: i64) -> Out<Option<i64>> {
    if a[key].is_null() || a[key].as_str().is_some_and(|s| s.trim().is_empty()) {
        return Ok(None);
    }
    if scale == QTY { exact(&a[key], scale) } else { units(&a[key], scale) }.filter(|n| *n >= 0).map(Some).ok_or_else(|| user(format!("bad.{key}")))
}

/// The id of a name in `list`, or nothing.
pub fn name_of(x: &Cx, a: &Value, key: &str, list: &str) -> Out<Option<i64>> {
    let Some(id) = a[key].as_i64() else { return if a[key].is_null() { Ok(None) } else { Err(user(format!("bad.{key}"))) } };
    let there = db::count(x.c, "SELECT COUNT(*) FROM names WHERE id = ?1 AND list = ?2", params![id, list])? > 0;
    if there { Ok(Some(id)) } else { Err(user(format!("bad.{key}"))) }
}

// ---------- changes ----------
#[derive(Clone, Default)]
struct Part {
    version: i64,
    deleted: Option<i64>,
    stock: i64,
    name: String,
    code: String,
    about: String,
    price: Option<i64>,
    types: Vec<i64>,
    location: Option<i64>,
    bin: String,
    low: Option<i64>,
    high: Option<i64>,
    assets: Vec<i64>,
    vendor: Option<i64>,
    vendor_code: String,
    lead: Option<i64>,
    unit: String,
    art: String,
    created: i64,
    updated: i64,
    sample: bool,
}

const COLUMNS: &str = "id, version, deleted, stock, name, code, about, price, types, location_id, bin, low, high, assets, vendor_id, vendor_code, lead, unit, art, created, updated, sample";

fn read_row(r: &Row) -> plugin_kit::rusqlite::Result<(i64, Part)> {
    let part = Part {
        version: r.get(1)?,
        deleted: r.get(2)?,
        stock: r.get(3)?,
        name: r.get(4)?,
        code: r.get(5)?,
        about: r.get(6)?,
        price: r.get(7)?,
        types: kept_ids(&r.get::<_, String>(8)?),
        location: r.get(9)?,
        bin: r.get(10)?,
        low: r.get(11)?,
        high: r.get(12)?,
        assets: kept_ids(&r.get::<_, String>(13)?),
        vendor: r.get(14)?,
        vendor_code: r.get(15)?,
        lead: r.get(16)?,
        unit: r.get(17)?,
        art: r.get(18)?,
        created: r.get(19)?,
        updated: r.get(20)?,
        sample: r.get(21)?,
    };
    Ok((r.get(0)?, part))
}

fn one(x: &Cx, id: i64) -> Out<Option<Part>> {
    Ok(db::one(x.c, &format!("SELECT {COLUMNS} FROM parts WHERE id = ?1"), [id], read_row)?.map(|(_, p)| p))
}

/// The names that a part's ids stand for, for what changed.
fn shown(x: &Cx, p: &Part) -> Out<Vec<(&'static str, Value, bool)>> {
    let name = |id: Option<i64>| -> Out<Value> {
        Ok(json!(db::one(x.c, "SELECT name FROM names WHERE id = ?1", [id], |r| r.get::<_, String>(0))?))
    };
    let list = |sql: &str, ids: &[i64]| -> Out<Value> {
        Ok(json!(db::all(x.c, sql, [keep_ids(ids)], |r| r.get::<_, String>(0))?.join(", ")))
    };
    Ok(vec![
        ("name", json!(p.name), true),
        ("code", json!(p.code), true),
        ("about", json!(p.about), false),
        ("price", number_or_null(p.price, PRICE), true),
        ("types", list("SELECT name FROM names WHERE id IN (SELECT value FROM json_each(?1)) ORDER BY name", &p.types)?, true),
        ("location", name(p.location)?, true),
        ("bin", json!(p.bin), true),
        ("low", number_or_null(p.low, QTY), true),
        ("high", number_or_null(p.high, QTY), true),
        ("assets", list("SELECT name FROM assets WHERE id IN (SELECT value FROM json_each(?1)) ORDER BY name", &p.assets)?, true),
        ("vendor", name(p.vendor)?, true),
        ("vendor_code", json!(p.vendor_code), true),
        ("lead", json!(p.lead), true),
        ("unit", json!(p.unit), true),
    ])
}

/// Parts that look the same by name, vendor code or code, each once.
fn same(x: &Cx, id: i64, p: &Part) -> Out<Vec<Value>> {
    let sql = "SELECT id, name, CASE WHEN name = ?2 COLLATE NOCASE THEN 'name' WHEN ?3 <> '' AND vendor_code = ?3 COLLATE NOCASE THEN 'vendor_code' ELSE 'code' END
        FROM parts WHERE deleted IS NULL AND id <> ?1
        AND (name = ?2 COLLATE NOCASE OR (?3 <> '' AND vendor_code = ?3 COLLATE NOCASE) OR (?4 <> '' AND code = ?4 COLLATE NOCASE)) ORDER BY name LIMIT 20";
    Ok(db::all(x.c, sql, params![id, p.name, p.vendor_code, p.code], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "by": r.get::<_, String>(2)? }))
    })?)
}

fn fill(x: &Cx, a: &Value, p: &mut Part) -> Out<()> {
    let has = |key: &str| a.get(key).is_some();
    for (key, max, to) in [
        ("name", 255, &mut p.name),
        ("code", 100, &mut p.code),
        ("about", 4000, &mut p.about),
        ("bin", 100, &mut p.bin),
        ("vendor_code", 100, &mut p.vendor_code),
        ("unit", 20, &mut p.unit),
        ("art", 20, &mut p.art),
    ] {
        if has(key) {
            *to = text(a, key, max)?;
        }
    }
    for (key, scale, to) in [("price", PRICE, &mut p.price), ("low", QTY, &mut p.low), ("high", QTY, &mut p.high), ("lead", 1, &mut p.lead)] {
        if has(key) {
            *to = amount_of(a, key, scale)?;
        }
    }
    if has("location") {
        p.location = name_of(x, a, "location", "locations")?;
    }
    if has("vendor") {
        p.vendor = name_of(x, a, "vendor", "vendors")?;
    }
    if has("types") {
        p.types = db::all(x.c, "SELECT id FROM names WHERE list = 'part_types' AND id IN (SELECT value FROM json_each(?1))", [keep_ids(&ids(&a["types"]))], |r| r.get(0))?;
    }
    if has("assets") {
        p.assets = db::all(x.c, "SELECT id FROM assets WHERE id IN (SELECT value FROM json_each(?1))", [keep_ids(&ids(&a["assets"]))], |r| r.get(0))?;
    }
    if p.name.is_empty() {
        return Err(user("bad.name"));
    }
    if p.location.is_none() {
        return Err(user("bad.location"));
    }
    if p.lead.is_some_and(|days| days > 3650) {
        return Err(user("bad.lead"));
    }
    if p.low.zip(p.high).is_some_and(|(low, high)| high < low) {
        return Err(user("bad.high"));
    }
    if p.unit.is_empty() {
        p.unit = x.t("record.unit", &[]);
    }
    Ok(())
}

pub fn save(x: &Cx, a: &Value) -> Rpc {
    let known = a["id"].as_i64();
    let old = match known {
        Some(id) => match one(x, id)?.filter(|p| p.deleted.is_none()) {
            None => return Ok(json!({ "gone": true })),
            Some(p) => p,
        },
        None => Part { location: db::one(x.c, "SELECT id FROM names WHERE list = 'locations' ORDER BY id LIMIT 1", [], |r| r.get(0))?, ..Part::default() },
    };
    if let Some(id) = known
        && let Some(answer) = state::clash(x, a, "part", id, old.version)?
    {
        return Ok(answer);
    }
    let mut new = old.clone();
    fill(x, a, &mut new)?;
    let stock = match a.get("stock") {
        None => old.stock,
        Some(v) if v.is_null() => old.stock,
        Some(v) => exact(v, QTY).ok_or_else(|| user("bad.stock"))?,
    };
    let renamed = known.is_none() || (&old.name, &old.code, &old.vendor_code) != (&new.name, &new.code, &new.vendor_code);
    if renamed && a["force_same"] != json!(true) {
        let same = same(x, known.unwrap_or(0), &new)?;
        if !same.is_empty() {
            return Ok(json!({ "same": same }));
        }
    }
    let id = if let Some(id) = known {
        story::tell_changes(x, "part", id, &shown(x, &old)?, &shown(x, &new)?)?;
        id
    } else {
        let sql = "INSERT INTO parts (name, location_id, created, updated) VALUES (?1, ?2, ?3, ?3)";
        x.c.execute(sql, params![new.name, new.location, x.now])?;
        let id = x.c.last_insert_rowid();
        story::tell(x, "part", id, "made", json!({}))?;
        id
    };
    let sql = "UPDATE parts SET name = ?2, code = ?3, about = ?4, price = ?5, types = ?6, location_id = ?7, bin = ?8, low = ?9, high = ?10, assets = ?11,
        vendor_id = ?12, vendor_code = ?13, lead = ?14, unit = ?15, art = ?16, updated = ?17, version = version + ?18 WHERE id = ?1";
    x.c.execute(
        sql,
        params![
            id,
            new.name,
            new.code,
            new.about,
            new.price,
            keep_ids(&new.types),
            new.location,
            new.bin,
            new.low,
            new.high,
            keep_ids(&new.assets),
            new.vendor,
            new.vendor_code,
            new.lead,
            new.unit,
            new.art,
            x.now,
            i64::from(known.is_some())
        ],
    )?;
    if story::set_files(x, "part", id, &a["files"])? && known.is_some() {
        story::tell(x, "part", id, "changed", json!({ "field": "files", "from": null, "to": null }))?;
    }
    let why = a["why"].as_str().filter(|w| *w == "import").unwrap_or(if known.is_some() { "edit" } else { "start" });
    change(x, id, stock - old.stock, why, None, None, "", x.now)?;
    Ok(json!({ "id": id }))
}

pub fn stock(x: &Cx, a: &Value) -> Rpc {
    let id = id(a, "id")?;
    if one(x, id)?.is_none_or(|p| p.deleted.is_some()) {
        return Err(user("error.gone"));
    }
    let delta = exact(&a["delta"], QTY).filter(|n| *n != 0).ok_or_else(|| user("bad.delta"))?;
    let note = text(a, "note", 1000)?;
    if delta < 0 && note.is_empty() {
        return Err(user("bad.note_needed"));
    }
    let price = if delta > 0 { amount_of(a, "price", PRICE)? } else { None };
    change(x, id, delta, if delta > 0 { "restock" } else { "take" }, None, price, &note, x.now)?;
    let added = ids(&a["files"]);
    if !added.is_empty() {
        let mut all: Vec<i64> = files::of(x, "part", id)?.as_array().into_iter().flatten().filter_map(|f| f["id"].as_i64()).collect();
        all.extend(added);
        files::attach(x, "part", id, &json!(all))?;
    }
    Ok(json!({ "id": id }))
}

pub fn delete(x: &Cx, a: &Value) -> Rpc {
    let ids = ids(&a["ids"]);
    for id in &ids {
        if x.c.execute("UPDATE parts SET deleted = ?2, updated = ?2, version = version + 1 WHERE id = ?1 AND deleted IS NULL", [*id, x.now])? > 0 {
            x.c.execute("UPDATE work_parts SET state = 'assigned' WHERE part_id = ?1 AND state <> 'issued'", [id])?;
            story::tell(x, "part", *id, "deleted", json!({}))?;
        }
    }
    Ok(json!({ "ids": ids }))
}

pub fn restore(x: &Cx, a: &Value) -> Rpc {
    let ids = ids(&a["ids"]);
    let mut gone = vec![];
    let mut found = vec![];
    for id in &ids {
        let Some(p) = one(x, *id)?.filter(|p| p.deleted.is_some()) else { continue };
        found.extend(same(x, *id, &p)?);
        gone.push(*id);
    }
    if !found.is_empty() && a["force_same"] != json!(true) {
        return Ok(json!({ "same": found }));
    }
    for id in gone {
        x.c.execute("UPDATE parts SET deleted = NULL, updated = ?2, version = version + 1 WHERE id = ?1", [id, x.now])?;
        story::tell(x, "part", id, "restored", json!({}))?;
    }
    Ok(json!({ "ids": ids }))
}

// ---------- reading ----------
fn row(id: i64, p: &Part, c: &Counts, risk: &str, types: &HashMap<i64, String>, thumb: Option<&String>) -> Value {
    let words = p.types.iter().filter_map(|t| types.get(t)).fold(p.name.clone(), |s, t| s + "\n" + t);
    json!({
        "id": id, "name": p.name, "code": p.code, "vendor_code": p.vendor_code, "location": p.location, "bin": p.bin, "types": p.types, "assets": p.assets,
        "vendor": p.vendor, "stock": number(p.stock, QTY), "low": number_or_null(p.low, QTY), "high": number_or_null(p.high, QTY), "price": number_or_null(p.price, PRICE),
        "unit": p.unit, "available": number(c.available(), QTY), "short": is_short(p.stock, p.low), "risk": risk, "art": assets::art(&p.art, &words),
        "thumb": thumb, "sample": p.sample,
    })
}

/// Rows for `state`.
pub fn rows(x: &Cx) -> Out<Vec<Value>> {
    let (counts, risks, types, thumbs) = (counts(x)?, forecast::risks(x)?, names::all(x, "part_types")?, files::thumbs(x, "part")?);
    let parts = db::all(x.c, &format!("SELECT {COLUMNS} FROM parts WHERE deleted IS NULL ORDER BY name, id"), [], read_row)?;
    let none = Counts::default();
    Ok(parts.iter().map(|(id, p)| row(*id, p, counts.get(id).unwrap_or(&none), risks.get(id).unwrap_or(&"none"), &types, thumbs.get(id))).collect())
}

/// How many were used for repair work in each of the last 12 months, the current one last.
fn months(x: &Cx, id: i64) -> Out<Vec<Value>> {
    use chrono::{Datelike, Months};
    let first = x.today().with_day(1).unwrap_or_default();
    let used = db::all(x.c, "SELECT issued, qty FROM work_parts WHERE part_id = ?1 AND state = 'issued' AND issued IS NOT NULL", [id], |r| {
        Ok((day_of(r.get(0)?).format("%Y-%m").to_string(), r.get::<_, i64>(1)?))
    })?;
    Ok((0..12)
        .rev()
        .map(|back| {
            let month = first.checked_sub_months(Months::new(back)).unwrap_or(first).format("%Y-%m").to_string();
            let sum = used.iter().filter(|(m, _)| *m == month).map(|(_, n)| n).sum();
            json!({ "month": month, "used": number(sum, QTY) })
        })
        .collect())
}

pub fn detail(x: &Cx, id: i64) -> Rpc {
    let p = one(x, id)?.filter(|p| p.deleted.is_none()).ok_or_else(|| user("error.gone"))?;
    let c = counts(x)?.remove(&id).unwrap_or_default();
    let ahead = forecast::one(x, id, 90)?;
    let mut out = row(id, &p, &c, ahead.risk, &names::all(x, "part_types")?, files::thumbs(x, "part")?.get(&id));
    let log = "SELECT l.id, l.at, l.delta, l.stock, l.why, l.ref_id, l.price, l.note,
            CASE WHEN l.why IN ('work', 'back') THEN (SELECT '#' || number FROM works WHERE id = l.ref_id) WHEN l.why = 'order' THEN (SELECT number FROM orders WHERE id = l.ref_id) END
        FROM stock_log l WHERE l.part_id = ?1 ORDER BY l.at DESC, l.id DESC";
    let log = db::all(x.c, log, [id], |r| {
        Ok(json!({
            "id": r.get::<_, i64>(0)?, "at": r.get::<_, i64>(1)?, "delta": number(r.get(2)?, QTY), "stock": number(r.get(3)?, QTY), "why": r.get::<_, String>(4)?,
            "ref": r.get::<_, Option<i64>>(5)?, "price": number_or_null(r.get(6)?, PRICE), "note": r.get::<_, String>(7)?, "ref_text": r.get::<_, Option<String>>(8)?.unwrap_or_default(),
        }))
    })?;
    let works = "SELECT id FROM works WHERE deleted IS NULL AND id IN (SELECT work_id FROM work_parts WHERE part_id = ?1) ORDER BY number DESC";
    let orders = "SELECT id FROM orders WHERE id IN (SELECT order_id FROM order_items WHERE part_id = ?1) ORDER BY id DESC";
    state::add(&mut out, json!({
        "version": p.version, "files": files::of(x, "part", id)?, "story": story::of(x, "part", id)?, "about": p.about, "lead": p.lead, "updated": p.updated, "created": p.created,
        "lead_days": ahead.lead, "lead_from": ahead.lead_from,
        "counts": {
            "stock": number(c.stock, QTY), "assigned": number(c.assigned, QTY), "committed": number(c.committed(), QTY), "reserved": number(c.reserved, QTY),
            "kitted": number(c.kitted, QTY), "staged": number(c.staged, QTY), "available": number(c.available(), QTY), "ordered": number(c.ordered, QTY),
        },
        "suggest": number_or_null(proposal(c.stock, c.ordered, p.low, p.high), QTY), "log": log,
        "works": db::all(x.c, works, [id], |r| r.get::<_, i64>(0))?, "orders": db::all(x.c, orders, [id], |r| r.get::<_, i64>(0))?,
        "months": months(x, id)?, "forecast": ahead.json(x), "qr": if p.code.is_empty() { String::new() } else { files::qr(&p.code) },
    }));
    Ok(out)
}
