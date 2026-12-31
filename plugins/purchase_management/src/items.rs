//! Items: what is bought, how much of it is there and where it comes from.
use crate::cx::{Cx, id_of, number_of, text_of};
use crate::orders::field::{self, Where, paged};
use crate::vendors::{self, MAIN, given, name_of, sample_of, twin};
use crate::{calc, dates, stock};
use plugin_kit::rpc::{Out, Rpc, not_found, s, user};
use plugin_kit::rusqlite::{params, params_from_iter};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{db, now_ms};

pub fn call(cx: &Cx, name: &str, a: &Value) -> Rpc {
    match name {
        "list" => list(cx, a),
        "get" => get(cx, id_of(a, "id")?, ahead(a)?),
        "save" => save(cx, a),
        "hide" => vendors::hide(cx, "items", a),
        "delete" => delete(cx, id_of(a, "id")?),
        _ => Err(not_found(name)),
    }
}

/// How many days ahead a forecast looks: 30 unless it is chosen.
pub fn ahead(a: &Value) -> Out<i64> {
    if a["days"].is_null() { Ok(30) } else { number_of(&a["days"], 0, 999) }
}

/// The stock the inventory plugin told, while it is another one than ours.
pub fn other(stock: i64, told: Option<i64>, day: &str) -> Value {
    told.filter(|n| *n != stock).map_or(Value::Null, |n| json!({ "stock": n, "day": day }))
}

pub fn categories(cx: &Cx) -> Out<Vec<String>> {
    Ok(db::all(cx.c, "SELECT DISTINCT category FROM items WHERE category <> '' AND hidden = 0 ORDER BY category", [], |r| r.get(0))?)
}

fn rows(cx: &Cx, ids: &[i64], days: i64) -> Out<Vec<Value>> {
    let levels = stock::levels(cx, Some(ids), days)?;
    let sql = format!(
        "SELECT i.id, i.name, i.code, i.category, i.unit, i.cost, i.tax, i.billing, i.hidden, i.sample, i.other_stock, i.other_day, r.min_qty, v.id, coalesce(v.name, '')
         FROM items i LEFT JOIN rules r ON r.item_id = i.id LEFT JOIN vendors v ON v.id = {MAIN} WHERE i.id IN (SELECT value FROM json_each(?1))"
    );
    let mut found = db::all(cx.c, &sql, [json!(ids).to_string()], |r| {
        let id: i64 = r.get(0)?;
        let level = levels.get(&id).copied().unwrap_or_default();
        Ok(json!({ "id": id, "name": r.get::<_, String>(1)?, "code": r.get::<_, String>(2)?, "category": r.get::<_, String>(3)?, "unit": r.get::<_, String>(4)?, "cost": r.get::<_, Option<i64>>(5)?,
            "tax": r.get::<_, i64>(6)?, "billing": r.get::<_, String>(7)?, "stock": level.stock, "forecast": level.forecast(), "min": r.get::<_, Option<i64>>(12)?,
            "vendor_id": r.get::<_, Option<i64>>(13)?, "vendor": r.get::<_, String>(14)?, "hidden": r.get::<_, bool>(8)?, "sample": r.get::<_, bool>(9)?,
            "other": other(level.stock, r.get(10)?, &r.get::<_, String>(11)?) }))
    })?;
    let at: Vec<(i64, Option<i64>)> = found.iter().map(|r| (r["id"].as_i64().unwrap_or(0), r["vendor_id"].as_i64())).collect();
    let prices = vendors::now_prices(cx, &at)?;
    for (row, (id, _)) in found.iter_mut().zip(&at) {
        row["price"] = json!(prices.get(id));
    }
    Ok(field::in_order(ids, found))
}

fn list(cx: &Cx, a: &Value) -> Rpc {
    let mut w = Where::new("1");
    w.find("i.name LIKE ? OR i.code LIKE ? OR EXISTS (SELECT 1 FROM prices p WHERE p.item_id = i.id AND p.vendor_code LIKE ?)", &s(a, "q"));
    let category = s(a, "category");
    if !category.is_empty() {
        w.and("i.category = ?", [category]);
    }
    if a["hidden"] != true {
        w.and("i.hidden = 0", None::<i64>);
    }
    let mut order = "i.hidden, i.name, i.id".to_string();
    if let Some(vendor) = a["vendor_id"].as_i64() {
        order = format!("(i.vendor_id IS {vendor} OR EXISTS (SELECT 1 FROM prices p WHERE p.item_id = i.id AND p.vendor_id = {vendor})) DESC, {order}");
        // Only items that can stand in a document of this vendor.
        w.and("i.sample IS (SELECT sample FROM vendors WHERE id = ?)", [vendor]);
    }
    let n = db::count(cx.c, &format!("SELECT count(*) FROM items i WHERE {}", w.sql), params_from_iter(&w.args))?;
    let (limit, offset) = paged(a);
    let ids = w.page(cx.c, "SELECT i.id FROM items i", &order, limit, offset)?;
    Ok(json!({ "n": n, "categories": categories(cx)?, "rows": rows(cx, &ids, ahead(a)?)? }))
}

fn used(cx: &Cx, id: i64) -> Out<bool> {
    Ok(db::count(cx.c, "SELECT EXISTS (SELECT 1 FROM order_lines WHERE item_id = ?1) OR EXISTS (SELECT 1 FROM bill_lines WHERE item_id = ?1)", [id])? != 0)
}

fn one(cx: &Cx, id: i64, days: i64) -> Rpc {
    let mut out = rows(cx, &[id], days)?.pop().ok_or_else(|| user("error.gone"))?;
    out["order_text"] = field::stored(cx.c, "items", "id", "order_text", id)?;
    out["main_vendor_id"] = field::stored(cx.c, "items", "id", "vendor_id", id)?;
    out["coming"] = json!(stock::levels(cx, Some(&[id]), days)?.get(&id).map_or(0, |l| l.coming_all));
    out["used"] = json!(used(cx, id)?);
    out["rule"] = db::one(cx.c, "SELECT min_qty, max_qty, multiple, auto, snoozed_to, basis, pct, daily, min_days, gap_days FROM rules WHERE item_id = ?1", [id], |r| {
        Ok(json!({ "min": r.get::<_, i64>(0)?, "max": r.get::<_, i64>(1)?, "multiple": r.get::<_, i64>(2)?, "auto": r.get::<_, bool>(3)?, "snoozed_to": r.get::<_, String>(4)?,
            "basis": r.get::<_, String>(5)?, "pct": r.get::<_, i64>(6)?, "daily": r.get::<_, i64>(7)?, "min_days": r.get::<_, i64>(8)?, "gap_days": r.get::<_, i64>(9)? }))
    })?
    .unwrap_or(Value::Null);
    Ok(out)
}

fn get(cx: &Cx, id: i64, days: i64) -> Rpc {
    let item = one(cx, id, days)?;
    let mut months = vec![];
    for n in [-2, -1, 0] {
        let first = dates::month(cx.today, n);
        let qty = stock::used(cx.c, Some(id), first, dates::last_of(first).min(cx.today))?.get(&id).copied().unwrap_or(0);
        months.push(json!({ "month": &dates::text(first)[..7], "qty": qty }));
    }
    Ok(json!({ "item": item, "prices": vendors::prices(cx.c, "p.item_id", id)?, "moves": stock::moves(cx.c, "m.item_id", id)?, "months": months }))
}

fn save(cx: &Cx, a: &Value) -> Rpc {
    let names = ["name", "code", "category", "unit", "cost", "tax", "billing", "vendor_id", "order_text"];
    let fields = given(a, &names, |name, v| {
        Ok(match name {
            "name" => name_of(v)?,
            "cost" | "vendor_id" if v.is_null() => Value::Null,
            "cost" => json!(number_of(v, 0, calc::MOST)?),
            "vendor_id" => json!(id_of(a, "vendor_id")?),
            "tax" => json!(number_of(v, 0, calc::WHOLE)?),
            "billing" if v == "received" || v == "ordered" => v.clone(),
            "billing" => return Err(user("error.failed")),
            "unit" => json!(text_of(v, 20)?),
            "order_text" => json!(text_of(v, 2_000)?),
            _ => json!(text_of(v, 120)?),
        })
    })?;
    let id = if a["id"].is_null() {
        let name = name_of(&a["name"])?;
        let unit = cx.env.texts.t(&cx.env.lang, "items.unit_first", &[]);
        cx.c.execute("INSERT INTO items (name, unit, tax, created_at) VALUES (?1, ?2, ?3, ?4)", params![name.as_str(), unit, cx.own()?.tax, now_ms()])?;
        cx.c.last_insert_rowid()
    } else {
        id_of(a, "id")?
    };
    for (name, v) in &fields {
        if *name == "code" && v != "" && db::count(cx.c, "SELECT count(*) FROM items WHERE code = ?1 AND id <> ?2", params![v.as_str(), id])? > 0 {
            return Err(user("error.code_taken"));
        }
        if let ("vendor_id", Some(vendor)) = (*name, v.as_i64())
            && sample_of(cx.c, "vendors", vendor)? != sample_of(cx.c, "items", id)?
        {
            return Err(user("error.sample_mixed"));
        }
    }
    if let Some(clash) = field::save(cx.c, "items", "id", id, &fields, a)? {
        return Ok(clash);
    }
    db::bump(cx.c)?;
    Ok(json!({ "item": one(cx, id, 30)?, "twin": twin(cx.c, "items", id)? }))
}

fn delete(cx: &Cx, id: i64) -> Rpc {
    sample_of(cx.c, "items", id)?;
    if used(cx, id)? {
        return Err(user("error.item_used"));
    }
    cx.c.execute("DELETE FROM items WHERE id = ?1", [id])?;
    db::bump(cx.c)?;
    Ok(json!({}))
}
