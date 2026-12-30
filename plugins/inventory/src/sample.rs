//! A made-up wholesaler of household goods, to look around in: 12 items and 45 days of records.
use crate::app::Cx;
use crate::clock;
use crate::items::{self, Item};

use crate::rpc::{Out, Rpc, user};
use crate::txs::{self, Line, Sheet};
use crate::{attrs, codes, db, drafts};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const DAYS: u64 = 45;

struct Kind {
    sku: &'static str,
    art: &'static str,
    initial: i64,
    safety: Option<i64>,
    buy: i64,
    sell: i64,
    category: Option<usize>,
    brand: usize,
    size: &'static str,
}

const fn kind(sku: &'static str, art: &'static str, stock: (i64, Option<i64>), price: (i64, i64), category: Option<usize>, brand: usize, size: &'static str) -> Kind {
    Kind { sku, art, initial: stock.0, safety: stock.1, buy: price.0, sell: price.1, category, brand, size }
}

/// In the order of the names in `sample.items`.
const ITEMS: [Kind; 12] = [
    kind("HG-1001", "soap", (40, Some(30)), (2100, 3900), Some(0), 0, ""),
    kind("HG-1002", "sponge", (25, Some(10)), (900, 1900), Some(0), 0, ""),
    kind("HG-1003", "glove", (20, Some(8)), (1200, 2500), Some(2), 1, "M"),
    kind("HG-1004", "cup", (12, Some(5)), (14000, 19900), Some(3), 2, ""),
    kind("HG-1005", "towel", (10, Some(6)), (5200, 8900), Some(0), 3, ""),
    kind("HG-1006", "bag", (50, Some(25)), (1500, 2900), Some(3), 4, ""),
    kind("HG-1007", "wipes", (60, Some(20)), (1100, 2200), Some(1), 3, ""),
    kind("HG-1008", "wash", (18, Some(10)), (2800, 4900), Some(1), 0, ""),
    kind("HG-1009", "trash", (100, Some(20)), (1700, 3300), Some(2), 4, ""),
    kind("HG-1010", "glove", (15, Some(8)), (1200, 2500), Some(2), 1, "L"),
    kind("HG-1011", "cloth", (30, Some(20)), (3100, 5500), Some(0), 3, ""),
    kind("HG-1012", "straw", (8, None), (1800, 3200), None, 2, ""),
];

struct Deal {
    ago: u64,
    hour: u32,
    kind: &'static str,
    partner: usize,
    memo: &'static str,
    /// Item and quantity; of a count, the new stock.
    lines: &'static [(usize, i64)],
}

const fn deal(ago: u64, hour: u32, kind: &'static str, partner: usize, memo: &'static str, lines: &'static [(usize, i64)]) -> Deal {
    Deal { ago, hour, kind, partner, memo, lines }
}

/// From the oldest on, so that no stock falls below nought on the way.
const DEALS: [Deal; 19] = [
    deal(42, 11, "out", 0, "", &[(0, 12), (1, 6), (6, 15)]),
    deal(40, 14, "out", 1, "", &[(3, 4), (4, 5), (10, 10)]),
    deal(38, 10, "in", 0, "sample.memo_regular", &[(0, 30), (1, 15), (10, 20)]),
    deal(36, 15, "out", 2, "", &[(0, 14), (2, 6), (7, 8)]),
    deal(33, 10, "in", 1, "", &[(6, 40), (4, 10), (7, 12)]),
    deal(30, 13, "out", 0, "", &[(6, 25), (8, 5), (1, 9)]),
    deal(28, 11, "out", 1, "", &[(0, 12), (4, 6), (5, 6)]),
    deal(26, 10, "in", 0, "sample.memo_regular", &[(0, 30), (1, 15), (2, 20)]),
    deal(22, 16, "out", 2, "sample.memo_event", &[(6, 30), (3, 5), (10, 12)]),
    deal(19, 10, "in", 1, "", &[(6, 40), (3, 10), (4, 10)]),
    deal(17, 14, "out", 0, "", &[(0, 15), (1, 10), (2, 9)]),
    deal(14, 11, "out", 1, "", &[(4, 8), (7, 12), (5, 5)]),
    deal(12, 10, "in", 0, "sample.memo_regular", &[(10, 20), (7, 12)]),
    deal(10, 15, "out", 2, "", &[(6, 27), (0, 13), (9, 4)]),
    deal(9, 18, "adjust", 0, "sample.memo_torn", &[(2, 24)]),
    deal(7, 13, "out", 0, "sample.memo_urgent", &[(1, 12), (3, 5), (2, 10)]),
    deal(4, 11, "out", 1, "", &[(4, 11), (10, 14), (8, 10), (5, 10)]),
    deal(2, 14, "out", 2, "sample.memo_urgent", &[(0, 22), (6, 20), (7, 10)]),
    deal(1, 11, "out", 0, "", &[(10, 12), (1, 10), (2, 8), (3, 4)]),
];
/// The last record was written with 12 cloths and corrected to 9.
const FIXED: (usize, i64) = (10, 9);

fn list<const N: usize>(cx: &Cx, key: &str) -> Out<[String; N]> {
    let all: Vec<String> = cx.say(key, &[]).split('|').map(|t| t.trim().to_string()).collect();
    all.try_into().map_err(|all: Vec<String>| {
        eprintln!("{key}: {} texts instead of {N}", all.len());
        user("error.failed")
    })
}

pub fn there(cx: &Cx) -> Out<bool> {
    let sql = "SELECT (SELECT COUNT(*) FROM items WHERE sample = 1) + (SELECT COUNT(*) FROM txs WHERE sample = 1) + (SELECT COUNT(*) FROM partners WHERE sample = 1) + (SELECT COUNT(*) FROM drafts WHERE sample = 1)";
    Ok(db::count(cx.c, sql, [])? > 0)
}

/// The attribute of this name, made for the sample when there is none.
fn attr(cx: &Cx, name: &str) -> Out<i64> {
    match attrs::find(cx.c, name)?.filter(|a| a.kind == "text") {
        Some(a) => Ok(a.id),
        None => attrs::add(cx.c, name, "text", true),
    }
}

pub fn load(cx: &Cx) -> Rpc {
    if there(cx)? {
        return Ok(json!({ "added": false }));
    }
    let names: [String; 12] = list(cx, "sample.items")?;
    let categories: [String; 4] = list(cx, "sample.categories")?;
    let brands: [String; 5] = list(cx, "sample.brands")?;
    let (suppliers, customers): ([String; 2], [String; 3]) = (list(cx, "sample.suppliers")?, list(cx, "sample.customers")?);
    let today = clock::day(cx.now);
    let then = |ago: u64, hour: u32, minute: u32| Cx { now: clock::at(clock::before(today, ago), hour, minute), ..*cx };
    let first = then(DAYS, 9, 0);
    let (category, brand, size) = (attr(cx, &cx.say("default.category", &[]))?, attr(cx, &cx.say("default.brand", &[]))?, attr(cx, &cx.say("sample.size", &[]))?);
    let mut ids = vec![];
    for (n, (k, name)) in ITEMS.iter().zip(names).enumerate() {
        let sku = if items::taken(cx, k.sku, 0)? { String::new() } else { k.sku.to_string() };
        let mut barcode = codes::barcode(410_000_000 + 7 * n as u64);
        if db::count(cx.c, "SELECT COUNT(*) FROM items WHERE barcode = ?1", [&barcode])? > 0 {
            barcode = codes::fresh(cx, "barcode", 1)?.remove(0);
        }
        let values = [(category, k.category.map(|c| categories[c].clone())), (brand, Some(brands[k.brand].clone())), (size, Some(k.size.to_string()))];
        let values = values.into_iter().filter_map(|(a, v)| Some((a, v.filter(|v| !v.is_empty())?))).collect();
        let safety = k.safety.map(|n| n * 10_000);
        let mut item = Item { name, sku, barcode, photo: format!("art:{}", k.art), buy: k.buy * 1000, sell: k.sell * 1000, safety, sample: true, values, ..Item::default() };
        ids.push(items::insert(&first, &mut item)?);
    }
    for (id, k) in ids.iter().zip(&ITEMS) {
        txs::first_stock(&first, *id, k.initial * 10_000, true)?;
    }
    let people = |kind: &str, names: &[String]| -> Out<Vec<i64>> {
        let add = |(n, name): (usize, &String)| {
            let (code, side) = (n + 1, if kind == "supplier" { "supply" } else { "shop" });
            let sql = "INSERT INTO partners (kind, name, phone, email, created_at, sample) VALUES (?1, ?2, ?3, ?4, ?5, 1)";
            cx.c.execute(sql, (kind, name, format!("000-0000-000{code}"), format!("{side}{code}@example.com"), first.now))?;
            Ok(cx.c.last_insert_rowid())
        };
        names.iter().enumerate().map(add).collect()
    };
    let (suppliers, customers) = (people("supplier", &suppliers)?, people("customer", &customers)?);
    for (n, d) in DEALS.iter().enumerate() {
        let day = then(d.ago, d.hour, (n as u32 * 7) % 60);
        let partner = match d.kind {
            "in" => Some(suppliers[d.partner]),
            "out" => Some(customers[d.partner]),
            _ => None,
        };
        let memo = if d.memo.is_empty() { String::new() } else { cx.say(d.memo, &[]) };
        let lines = d.lines.iter().map(|(i, q)| Line { item: ids[*i], qty: q * 10_000, seen: None }).collect();
        let mut sheet = Sheet { kind: d.kind.into(), partner, lines, memo, sample: true, ..Sheet::default() };
        let id = txs::place(&day, None, &sheet)?.id;
        if n + 1 == DEALS.len() {
            sheet.lines.iter_mut().filter(|l| l.item == ids[FIXED.0]).for_each(|l| l.qty = FIXED.1 * 10_000);
            txs::place(&then(d.ago, d.hour + 4, 20), txs::row(cx.c, id)?.as_ref(), &sheet)?;
            cx.c.execute("UPDATE txs SET sample = 1 WHERE id = ?1", [id])?;
        }
    }
    let lines = json!([{ "item": ids[5], "qty": 3 }, { "item": ids[8], "qty": 5 }]);
    let draft = drafts::save(&then(1, 16, 40), &json!({ "kind": "out", "partner": customers[2], "memo": cx.say("sample.memo_draft", &[]), "lines": lines, "files": [] }))?;
    cx.c.execute("UPDATE drafts SET sample = 1 WHERE id = ?1", [draft["id"].as_i64()])?;
    Ok(json!({ "added": true }))
}

/// What goes when the sample is cleared. An item that a person changed or used in a record of their own stays with its records.
struct Fate {
    items: Vec<i64>,
    txs: Vec<i64>,
    /// Sample records that lose some lines but not all.
    cut: Vec<i64>,
    kept: usize,
}

fn fate(cx: &Cx) -> Out<Fate> {
    let ids = |sql: &str| db::all(cx.c, sql, [], |r| r.get::<_, i64>(0));
    let own: HashSet<i64> = ids("SELECT l.value ->> '$.item' FROM tx_versions v JOIN txs t ON t.id = v.tx_id, json_each(v.body, '$.lines') l WHERE t.sample = 0
        UNION SELECT l.item_id FROM tx_lines l JOIN txs t ON t.id = l.tx_id WHERE t.sample = 0
        UNION SELECT l.value ->> '$.item' FROM drafts d, json_each(d.lines) l WHERE d.sample = 0")?
    .into_iter()
    .collect();
    let items: Vec<i64> = ids("SELECT id FROM items WHERE sample = 1 ORDER BY id")?.into_iter().filter(|id| !own.contains(id)).collect();
    let mut lines: HashMap<i64, Vec<i64>> = HashMap::new();
    for (tx, item) in db::all(cx.c, "SELECT l.tx_id, l.item_id FROM tx_lines l JOIN txs t ON t.id = l.tx_id WHERE t.sample = 1", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
        lines.entry(tx).or_default().push(item);
    }
    let going: HashSet<i64> = items.iter().copied().collect();
    let kept: HashSet<i64> = lines.values().flatten().filter(|i| !going.contains(i)).copied().collect();
    let gone = |l: &Vec<i64>| l.iter().filter(|i| going.contains(i)).count();
    let txs = lines.iter().filter(|(_, l)| gone(l) == l.len()).map(|(t, _)| *t).collect();
    let cut = lines.iter().filter(|(_, l)| gone(l) > 0 && gone(l) < l.len()).map(|(t, _)| *t).collect();
    Ok(Fate { items, txs, cut, kept: kept.len() })
}

pub fn info(cx: &Cx) -> Rpc {
    let f = fate(cx)?;
    Ok(json!({ "items": f.items.len(), "txs": f.txs.len(), "kept": f.kept }))
}

pub fn clear(cx: &Cx) -> Rpc {
    let c = cx.c;
    let f = fate(cx)?;
    let going = json!(f.items).to_string();
    c.execute("DELETE FROM drafts WHERE sample = 1", [])?;
    c.execute("DELETE FROM txs WHERE id IN (SELECT value FROM json_each(?1))", [json!(f.txs).to_string()])?;
    for tx in f.cut {
        c.execute("DELETE FROM tx_lines WHERE tx_id = ?1 AND item_id IN (SELECT value FROM json_each(?2))", (tx, &going))?;
        for (version, body) in db::all(c, "SELECT version, body FROM tx_versions WHERE tx_id = ?1", [tx], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
            let mut body: Value = serde_json::from_str(&body).unwrap_or_default();
            if let Some(lines) = body["lines"].as_array_mut() {
                lines.retain(|l| !l["item"].as_i64().is_some_and(|i| f.items.contains(&i)));
            }
            c.execute("UPDATE tx_versions SET body = ?3 WHERE tx_id = ?1 AND version = ?2", (tx, version, body.to_string()))?;
        }
    }
    c.execute("DELETE FROM items WHERE id IN (SELECT value FROM json_each(?1))", [&going])?;
    c.execute(
        "DELETE FROM partners WHERE sample = 1 AND id NOT IN (SELECT partner_id FROM txs WHERE partner_id IS NOT NULL UNION SELECT partner_id FROM drafts WHERE partner_id IS NOT NULL
        UNION SELECT body ->> '$.partner' FROM tx_versions WHERE body ->> '$.partner' IS NOT NULL)",
        [],
    )?;
    c.execute("DELETE FROM attrs WHERE sample = 1 AND id NOT IN (SELECT attr_id FROM item_values)", [])?;
    for t in ["items", "txs", "partners", "attrs"] {
        c.execute(&format!("UPDATE {t} SET sample = 0 WHERE sample = 1"), [])?;
    }
    Ok(json!({ "n": f.items.len() }))
}

/// The attributes everyone starts with, once: a person who deletes them does not see them again.
pub fn first_open(cx: &Cx) -> Out<()> {
    if db::setting(cx.c, "opened")?.is_null() {
        for key in ["default.category", "default.brand"] {
            attrs::add(cx.c, &cx.say(key, &[]), "text", false)?;
        }
        let alarm = crate::safety::alarm(cx.c)?;
        crate::safety::skip_passed(cx.c, cx.now, &crate::rpc::strings(&alarm, "times"))?;
        db::put_setting(cx.c, "opened", &json!(true))?;
    }
    Ok(())
}

#[cfg(test)]
pub fn count_texts(cx: &Cx) -> Out<()> {
    list::<12>(cx, "sample.items")?;
    list::<4>(cx, "sample.categories")?;
    list::<5>(cx, "sample.brands")?;
    list::<2>(cx, "sample.suppliers")?;
    list::<3>(cx, "sample.customers").map(|_| ())
}
