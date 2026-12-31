//! What other plugins may ask for. It only reads, and gives nothing about partners, notes, photos or single records.
use crate::app::Cx;
use crate::items::{Item, Shelf, Which};
use crate::rpc::{Rpc, s, user};
use crate::{clock, db, num};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const ASKED: i64 = 20;
pub const MOST: i64 = 50;
const WORDS_TOP: usize = 100;

/// Tells items of one name apart by the text attributes in which they differ.
fn detail(shelf: &Shelf, i: &Item, same: &[&Item]) -> String {
    let differs = |id: &i64| same.iter().any(|x| x.values.get(id) != i.values.get(id));
    let texts = shelf.attrs.iter().filter(|a| a.kind == "text" && differs(&a.id));
    texts.filter_map(|a| i.values.get(&a.id)).map(String::as_str).collect::<Vec<_>>().join(" / ")
}

fn by_name(items: &[Item]) -> HashMap<&str, Vec<&Item>> {
    let mut named: HashMap<&str, Vec<&Item>> = HashMap::new();
    for i in items {
        named.entry(&i.name).or_default().push(i);
    }
    named
}

pub fn items(cx: &Cx, args: &Value) -> Rpc {
    let q: String = s(args, "q").chars().take(WORDS_TOP).collect::<String>().to_lowercase();
    let words: Vec<&str> = q.split_whitespace().collect();
    let limit = args["limit"].as_i64().or_else(|| args["limit"].as_f64().map(|n| n as i64)).unwrap_or(ASKED).clamp(1, MOST);
    let mut shelf = Shelf::load(cx, Which::Live)?;
    shelf.items.retain(|i| !i.sample);
    let named = by_name(&shelf.items);
    let fits = |i: &&Item| {
        let hay = format!("{}\n{}\n{}", i.name, i.sku, i.barcode).to_lowercase();
        words.iter().all(|w| hay.contains(w))
    };
    let mut found: Vec<&Item> = shelf.items.iter().filter(fits).collect();
    found.sort_by_cached_key(|i| (i.name.to_lowercase(), i.created_at, i.id));
    let give = |i: &&Item| json!({ "id": i.id, "name": i.name, "detail": detail(&shelf, i, &named[i.name.as_str()]), "sku": i.sku, "stock": num::qty(i.stock) });
    Ok(json!({ "total": found.len(), "items": found.iter().take(limit as usize).map(give).collect::<Vec<_>>() }))
}

fn amount(stock: i64, price: i64) -> Value {
    let n = stock as i128 * price as i128;
    let unit = 10i128.pow(num::QTY);
    let near = (n + n.signum() * unit / 2) / unit;
    i64::try_from(near).map_or_else(|_| json!(near as f64 / 10f64.powi(num::PRICE as i32)), |n| num::json(n, num::PRICE))
}

/// Every item there was at the end of a day, with what it cost then. An item whose first stock was written down later has
/// no stock that can be told for the day.
pub fn stock(cx: &Cx, args: &Value) -> Rpc {
    let day = clock::written(&s(args, "day")).ok_or_else(|| user("bad.date"))?;
    let end = clock::start(day.succ_opt().unwrap_or(day));
    let mut shelf = Shelf::load(cx, Which::Live)?;
    shelf.items.extend(Shelf::load(cx, Which::Deleted)?.items.into_iter().filter(|i| i.deleted_at >= Some(end)));

    let sums = "SELECT l.item_id, SUM(CASE WHEN t.at < ?1 THEN l.delta ELSE 0 END), MAX(t.at < ?1), MAX(t.at >= ?1 AND t.initial)
        FROM tx_lines l JOIN txs t ON t.id = l.tx_id WHERE t.deleted_at IS NULL GROUP BY l.item_id";
    let moved: HashMap<i64, (i64, bool, bool)> = db::all(cx.c, sums, [end], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))?.into_iter().collect();
    let of = |i: &Item| moved.get(&i.id).copied().unwrap_or_default();
    shelf.items.retain(|i| !i.sample && (i.created_at < end || of(i).1));
    let unknown: HashSet<i64> = shelf.items.iter().filter(|i| of(i).2).map(|i| i.id).collect();

    let changes = "SELECT item_id, before FROM item_log WHERE action = 'edit' AND field = 'buy' AND at >= ?1 ORDER BY id DESC";
    let was: HashMap<i64, String> = db::all(cx.c, changes, [end], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
    let price = |i: &Item| was.get(&i.id).and_then(|p| num::parse(p, num::PRICE)).filter(|p| *p > 0).unwrap_or(i.buy);

    let named = by_name(&shelf.items);
    let mut known: Vec<&Item> = shelf.items.iter().filter(|i| !unknown.contains(&i.id)).collect();
    known.sort_by_cached_key(|i| (i.name.to_lowercase(), i.created_at, i.id));
    let give = |i: &&Item| {
        let (stock, price) = (of(i).0, Some(price(i)).filter(|p| *p > 0));
        json!({ "id": i.id, "name": i.name, "detail": detail(&shelf, i, &named[i.name.as_str()]), "sku": i.sku, "stock": num::qty(stock),
            "price": price.map(|p| num::json(p, num::PRICE)), "amount": price.map(|p| amount(stock, p)) })
    };
    Ok(json!({ "day": day.to_string(), "currency": null, "items": known.iter().map(give).collect::<Vec<_>>(), "unknown": unknown.len() }))
}
