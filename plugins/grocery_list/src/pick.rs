//! Finding a thing to add: suggestions while typing, and the panel with everything by aisle.
use crate::goods::{order, squash};
use crate::rpc::Rpc;
use crate::store::Ctx;
use crate::{aisles, amount, db};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const SUGGESTED: usize = 8;

fn bought_keys(x: &Ctx) -> rusqlite::Result<HashSet<String>> {
    Ok(db::all(x.c, "SELECT DISTINCT key FROM items WHERE state = 'bought'", [], |r| r.get(0))?.into_iter().collect())
}

/// The name shown and every word that finds it, by key: what the person wrote before and what every store has.
fn known(x: &Ctx) -> crate::rpc::Out<HashMap<String, Vec<String>>> {
    let mut all: HashMap<String, Vec<String>> = x.things()?.into_iter().map(|t| (t.key, vec![t.name])).collect();
    for g in x.e.goods.of(&x.e.lang) {
        all.entry(g.key.clone()).or_default().extend(g.words.iter().cloned());
    }
    Ok(all)
}

pub fn suggest(x: &Ctx, text: &str) -> Rpc {
    let none = json!({ "rows": [], "qty": "" });
    if text.chars().count() > 200 {
        return Ok(none);
    }
    let [must, maybe] = x.marks();
    let lines = amount::quick(&x.e.lang, text, [&must, &maybe]);
    let [line] = lines.as_slice() else { return Ok(none) };
    let typed = squash(&line.name);
    let bought = bought_keys(x)?;
    let at: HashMap<String, usize> = aisles::all(x)?.into_iter().enumerate().map(|(n, a)| (a.id, n)).collect();
    let mut rows = vec![];
    for (key, words) in known(x)? {
        let near = |w: &String| {
            let w = squash(w);
            if w == typed { Some(0) } else if w.starts_with(&typed) { Some(1) } else { w.contains(&typed).then_some(2) }
        };
        let Some(near) = words.iter().filter_map(near).min() else { continue };
        let aisle = x.place(&key, &words[0])?;
        let rank = (near, !bought.contains(&key), at.get(&aisle).copied(), order(&x.e.lang, &words[0]), key.clone());
        rows.push((rank, json!({ "name": words[0], "aisle": aisle, "bought": bought.contains(&key) })));
    }
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(json!({ "rows": rows.into_iter().take(SUGGESTED).map(|r| r.1).collect::<Vec<_>>(), "qty": line.qty }))
}

/// By aisle: what every store has, then the other things the person has bought.
pub fn goods(x: &Ctx) -> Rpc {
    let bought = bought_keys(x)?;
    let listed: HashSet<String> = x.listed()?.into_iter().map(|i| i.key).collect();
    let names = known(x)?;
    let mut by: HashMap<String, Vec<Value>> = HashMap::new();
    let mut seen = HashSet::new();
    for g in x.e.goods.of(&x.e.lang) {
        if seen.insert(g.key.clone()) {
            let item = json!({ "name": g.words[0], "words": names.get(&g.key).unwrap_or(&g.words), "in_list": listed.contains(&g.key) });
            by.entry(x.place(&g.key, &g.words[0])?).or_default().push(item);
        }
    }
    let mut own: Vec<_> = x.things()?.into_iter().filter(|t| bought.contains(&t.key) && !seen.contains(&t.key)).collect();
    own.sort_by_cached_key(|t| order(&x.e.lang, &t.name));
    for t in own {
        let item = json!({ "name": t.name, "words": [t.name], "in_list": listed.contains(&t.key) });
        by.entry(x.place(&t.key, &t.name)?).or_default().push(item);
    }
    let groups: Vec<Value> = aisles::all(x)?.into_iter().filter_map(|a| Some(json!({ "aisle": a.id, "items": by.remove(&a.id)? }))).collect();
    Ok(json!({ "groups": groups }))
}
