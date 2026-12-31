//! How much of each item of a vendor to order, and putting it into the order.
use super::lines::{self, MOST_QTY};
use super::{Order, answer, change, load, refresh};
use crate::cx::{Cx, id_of, number_of};
use crate::vendors::{self, Entry};
use crate::{calc, dates, stock, undo};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::params;
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

const MOST_CARDS: usize = 500;

/// Days to last, what tells the need, and how much of it.
pub struct How {
    basis: String,
    days: i64,
    pct: i64,
}

fn how(cx: &Cx, vendor_id: i64, a: &Value) -> Out<How> {
    let (basis, days, pct): (String, i64, i64) =
        db::one(cx.c, "SELECT sug_basis, sug_days, sug_pct FROM vendors WHERE id = ?1", [vendor_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.ok_or_else(|| user("error.gone"))?;
    let number = |v: &Value, kept: i64| if v.is_null() { Ok(kept) } else { number_of(v, 0, 999) };
    let basis = if a["basis"].is_null() { basis } else { s(a, "basis") };
    if basis != "forecast" && !dates::BASES.contains(&basis.as_str()) {
        return Err(user("error.basis"));
    }
    Ok(How { basis, days: number(&a["days"], days)?, pct: number(&a["pct"], pct)? })
}

pub struct Card {
    pub item_id: i64,
    pub suggest: i64,
    pub category: String,
    in_order: i64,
    used: i64,
    amount: i64,
    find: String,
    json: Value,
}

/// The items this vendor sells and those that are in the order. `all` takes every item.
pub fn cards(cx: &Cx, order: &Order, how: &How, on: bool, all: bool) -> Out<Vec<Card>> {
    let mut entries: HashMap<i64, Vec<Entry>> = HashMap::new();
    for e in vendors::entries(cx.c, order.vendor_id, None)? {
        entries.entry(e.item_id).or_default().push(e);
    }
    let sql = "SELECT i.id, i.name, i.code, i.category, i.unit, coalesce((SELECT sum(l.qty) FROM order_lines l WHERE l.order_id = ?1 AND l.item_id = i.id), 0) AS n
               FROM items i WHERE i.sample = ?3 AND (n > 0 OR i.id IN (SELECT item_id FROM order_lines WHERE order_id = ?1)
                 OR (i.hidden = 0 AND (?4 OR i.vendor_id = ?2 OR i.id IN (SELECT item_id FROM prices WHERE vendor_id = ?2)))) ORDER BY i.name, i.id";
    let items = db::all(cx.c, sql, params![order.id, order.vendor_id, order.sample, all], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, i64>(5)?))
    })?;
    let levels = stock::levels(cx, None, how.days)?;
    let span = dates::basis(&how.basis, cx.today);
    let used = match span {
        Some((from, to, _)) => stock::used(cx.c, None, from, to)?,
        None => HashMap::new(),
    };
    let digits = cx.digits()?;
    let none = vec![];
    items
        .into_iter()
        .map(|(id, name, code, category, unit, in_order)| {
            let level = levels.get(&id).copied().unwrap_or_default();
            let used = used.get(&id).copied().unwrap_or(0);
            let suggest = match span {
                _ if !on => 0,
                Some((_, _, months)) => calc::suggest(used, months, how.days, how.pct, level.stock, level.coming_all),
                None => calc::suggest_from_forecast(level.forecast(), how.pct),
            }
            .min(MOST_QTY);
            let mine = entries.get(&id).unwrap_or(&none);
            let put = suggest.max(vendors::least(mine)).max(calc::ONE);
            let pick = vendors::pick_from(cx.c, mine, order.vendor_id, id, put, &order.deadline, order.id)?;
            let amount = calc::line(suggest, pick.price, pick.discount, digits)?;
            let months = span.map_or((1, 1), |s| s.2);
            let json = json!({ "item_id": id, "name": name, "code": code, "category": category, "unit": unit, "price": vendors::net(pick.price, pick.discount), "stock": level.stock, "forecast": level.forecast(),
                "coming": level.coming_all, "suggest": suggest, "put": put, "in_order": in_order, "used": used, "months": [months.0, months.1], "per_month": calc::monthly(used, months) });
            Ok(Card { item_id: id, suggest, category, in_order, used, amount, find: format!("{name}\n{code}").to_lowercase(), json })
        })
        .collect()
}

pub fn get(cx: &Cx, a: &Value) -> Rpc {
    let order = load(cx.c, id_of(a, "order_id")?)?;
    let how = how(cx, order.vendor_id, a)?;
    let on = a["on"] != false;
    let cards = cards(cx, &order, &how, on, a["all"] == true)?;
    let mut categories: Vec<&str> = cards.iter().map(|c| c.category.as_str()).filter(|c| !c.is_empty()).collect();
    categories.sort_unstable();
    categories.dedup();
    let (q, category) = (s(a, "q").to_lowercase(), s(a, "category"));
    let shown: Vec<&Value> = cards
        .iter()
        .filter(|c| (!on || c.suggest > 0 || c.in_order > 0) && c.find.contains(&q) && (category.is_empty() || c.category == category))
        .map(|c| &c.json)
        .collect();
    let vendor: String = db::one(cx.c, "SELECT name FROM vendors WHERE id = ?1", [order.vendor_id], |r| r.get(0))?.unwrap_or_default();
    let n = db::count(cx.c, "SELECT count(*) FROM order_lines WHERE order_id = ?1 AND kind = 'item'", [order.id])?;
    Ok(json!({ "order": { "id": order.id, "number": order.number, "vendor": vendor, "total": order.total, "n": n }, "basis": how.basis, "days": how.days, "pct": how.pct,
        "total": calc::add(cards.iter().map(|c| c.amount))?, "categories": categories, "no_use": if how.basis == "forecast" { 0 } else { cards.iter().filter(|c| c.used == 0).count() },
        "more": shown.len() > MOST_CARDS, "cards": &shown[..shown.len().min(MOST_CARDS)] }))
}

pub fn set(cx: &Cx, a: &Value) -> Rpc {
    let (order_id, item) = (id_of(a, "order_id")?, id_of(a, "item_id")?);
    let qty = number_of(&a["qty"], 0, MOST_QTY)?;
    change(cx, order_id, a, |order| lines::only(cx, order, item, qty).map(|()| None))
}

/// Every item gets its suggested quantity in one line, and what need not be ordered goes.
pub fn add_all(cx: &Cx, a: &Value) -> Rpc {
    let order = load(cx.c, id_of(a, "order_id")?)?;
    if order.confirmed() {
        return Err(user("error.line_fixed"));
    }
    let cards = cards(cx, &order, &how(cx, order.vendor_id, a)?, true, false)?;
    let n = cards.iter().filter(|c| c.suggest > 0).count();
    if n == 0 && cards.iter().all(|c| c.in_order == 0) {
        let mut out = answer(cx, order.id)?;
        out["n"] = json!(0);
        return Ok(out);
    }
    let mut out = change(cx, order.id, a, |order| {
        for card in &cards {
            lines::only(cx, order, card.item_id, card.suggest)?;
        }
        Ok(None)
    })?;
    out["n"] = json!(n);
    Ok(out)
}

pub fn keep(cx: &Cx, a: &Value) -> Rpc {
    let id = id_of(a, "vendor_id")?;
    let how = how(cx, id, a)?;
    let new = cx.c.execute(
        "UPDATE vendors SET sug_basis = ?2, sug_days = ?3, sug_pct = ?4 WHERE id = ?1 AND (sug_basis <> ?2 OR sug_days <> ?3 OR sug_pct <> ?4)",
        params![id, how.basis, how.days, how.pct],
    )?;
    if new > 0 {
        db::bump(cx.c)?;
    }
    Ok(json!({}))
}

/// Adds quantities to a draft, on the lines that are there or on new ones.
pub fn cards_into(cx: &Cx, id: i64, items: &[(i64, i64)]) -> Out<()> {
    let order = load(cx.c, id)?;
    for (item, qty) in items {
        let there: i64 = lines::of_item(cx.c, id, *item)?.iter().map(|l| l.qty).sum();
        lines::only(cx, &order, *item, (there + qty).min(MOST_QTY))?;
    }
    refresh(cx, id)
}

pub fn scopes(cx: &Cx, ids: &[i64]) -> Out<Vec<undo::Scope>> {
    Ok(ids.iter().map(|id| undo::of_order(cx.c, *id)).collect::<Out<Vec<_>>>()?.concat())
}
