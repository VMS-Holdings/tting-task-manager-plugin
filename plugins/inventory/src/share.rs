//! What other plugins may ask for. It only reads, and gives nothing about prices, partners or records.
use crate::app::Cx;
use crate::items::{Item, Shelf, Which};
use crate::num;
use crate::rpc::{Rpc, s};
use serde_json::{Value, json};
use std::collections::HashMap;

const ASKED: i64 = 20;
const MOST: i64 = 50;
const WORDS_TOP: usize = 100;

/// Tells items of one name apart by the text attributes in which they differ.
fn detail(shelf: &Shelf, i: &Item, same: &[&Item]) -> String {
    let differs = |id: &i64| same.iter().any(|x| x.values.get(id) != i.values.get(id));
    let texts = shelf.attrs.iter().filter(|a| a.kind == "text" && differs(&a.id));
    texts.filter_map(|a| i.values.get(&a.id)).map(String::as_str).collect::<Vec<_>>().join(" / ")
}

pub fn items(cx: &Cx, args: &Value) -> Rpc {
    let q: String = s(args, "q").chars().take(WORDS_TOP).collect::<String>().to_lowercase();
    let words: Vec<&str> = q.split_whitespace().collect();
    let limit = args["limit"].as_i64().or_else(|| args["limit"].as_f64().map(|n| n as i64)).unwrap_or(ASKED).clamp(1, MOST);
    let mut shelf = Shelf::load(cx, Which::Live)?;
    shelf.items.retain(|i| !i.sample);
    let mut named: HashMap<&str, Vec<&Item>> = HashMap::new();
    for i in &shelf.items {
        named.entry(&i.name).or_default().push(i);
    }
    let fits = |i: &&Item| {
        let hay = format!("{}\n{}\n{}", i.name, i.sku, i.barcode).to_lowercase();
        words.iter().all(|w| hay.contains(w))
    };
    let mut found: Vec<&Item> = shelf.items.iter().filter(fits).collect();
    found.sort_by_cached_key(|i| (i.name.to_lowercase(), i.created_at, i.id));
    let give = |i: &&Item| json!({ "id": i.id, "name": i.name, "detail": detail(&shelf, i, &named[i.name.as_str()]), "sku": i.sku, "stock": num::qty(i.stock) });
    Ok(json!({ "total": found.len(), "items": found.iter().take(limit as usize).map(give).collect::<Vec<_>>() }))
}
