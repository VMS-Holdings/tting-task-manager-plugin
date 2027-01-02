//! Items: what they are, how many are left, and every way to change one.
use crate::app::Cx;
use crate::attrs::{self, Attr};
use crate::db;
use crate::num::{self, PRICE, QTY};
use crate::rpc::{Out, Rpc, chars, ids, s, user, yes};
use crate::{codes, files, txs};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};

pub const TEXT_TOP: usize = 255;
pub const MANY: usize = 500;
const MOVES: usize = 100;

#[derive(Clone, Default, Debug)]
pub struct Item {
    pub id: i64,
    pub name: String,
    pub sku: String,
    pub barcode: String,
    /// '', 'art:<name>' or 'f:<file id>'.
    pub photo: String,
    pub buy: i64,
    pub sell: i64,
    pub safety: Option<i64>,
    pub created_at: i64,
    pub deleted_at: Option<i64>,
    pub rev: i64,
    pub sample: bool,
    pub stock: i64,
    pub values: BTreeMap<i64, String>,
}

/// low: at or under the safety stock. soon: up to 1.2 times it. over: more than 3 times it. None without a safety stock.
pub fn status(stock: i64, safety: Option<i64>) -> Option<&'static str> {
    let safety = safety?;
    Some(if stock <= safety {
        "low"
    } else if safety > 0 && stock * 10 <= safety * 12 {
        "soon"
    } else if safety > 0 && stock > safety * 3 {
        "over"
    } else {
        "ok"
    })
}

pub enum Which<'a> {
    Live,
    Deleted,
    Ids(&'a [i64]),
}

/// Items with their stock and values, by one pass over each table.
pub struct Shelf {
    pub attrs: Vec<Attr>,
    pub items: Vec<Item>,
    files: HashMap<i64, Value>,
}

impl Shelf {
    pub fn load(cx: &Cx, which: Which) -> Out<Shelf> {
        let c = cx.c;
        let (list, some) = match &which {
            Which::Ids(ids) => (json!(ids).to_string(), true),
            _ => (String::new(), false),
        };
        let cond = match which {
            Which::Live => "?1 = '' AND deleted_at IS NULL ORDER BY id",
            Which::Deleted => "?1 = '' AND deleted_at IS NOT NULL ORDER BY deleted_at DESC, id DESC",
            Which::Ids(_) => "id IN (SELECT value FROM json_each(?1)) ORDER BY id",
        };
        let sql = format!("SELECT id, name, sku, barcode, photo, buy, sell, safety, created_at, deleted_at, rev, sample FROM items WHERE {cond}");
        let mut items = db::all(c, &sql, [&list], |r| {
            Ok(Item {
                id: r.get(0)?,
                name: r.get(1)?,
                sku: r.get(2)?,
                barcode: r.get(3)?,
                photo: r.get(4)?,
                buy: r.get(5)?,
                sell: r.get(6)?,
                safety: r.get(7)?,
                created_at: r.get(8)?,
                deleted_at: r.get(9)?,
                rev: r.get(10)?,
                sample: r.get(11)?,
                ..Item::default()
            })
        })?;
        let only = if some { "item_id IN (SELECT value FROM json_each(?1))" } else { "?1 = ''" };
        let at: HashMap<i64, usize> = items.iter().enumerate().map(|(n, i)| (i.id, n)).collect();
        let pair = |r: &rusqlite::Row| Ok((r.get(0)?, r.get(1)?));
        let sums: Vec<(i64, i64)> = db::all(c, &format!("SELECT l.item_id, SUM(l.delta) FROM tx_lines l JOIN txs t ON t.id = l.tx_id WHERE t.deleted_at IS NULL AND {only} GROUP BY l.item_id"), [&list], pair)?;
        for (id, n) in sums {
            if let Some(i) = at.get(&id) {
                items[*i].stock = n;
            }
        }
        let attrs = attrs::list(c)?;
        let mut stmt = c.prepare_cached(&format!("SELECT item_id, attr_id, value FROM item_values WHERE {only}"))?;
        let mut rows = stmt.query([&list])?;
        while let Some(r) = rows.next()? {
            if let Some(i) = at.get(&r.get(0)?) {
                items[*i].values.insert(r.get(1)?, r.get(2)?);
            }
        }
        let kept: Vec<i64> = attrs.iter().filter(|a| a.kind == "file").flat_map(|a| items.iter().filter_map(|i| i.values.get(&a.id)?.parse().ok())).collect();
        let files = if kept.is_empty() { HashMap::new() } else { files::infos(c, &kept)? };
        Ok(Shelf { attrs, items, files })
    }

    pub fn find(&self, id: i64) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }

    /// What tells one item from another of the same name.
    pub fn line(&self, i: &Item) -> String {
        let shown = self.attrs.iter().filter(|a| ["text", "number", "date"].contains(&a.kind.as_str()));
        shown.filter_map(|a| i.values.get(&a.id)).map(String::as_str).collect::<Vec<_>>().join(" / ")
    }

    pub fn value(&self, i: &Item, a: &Attr) -> String {
        let v = i.values.get(&a.id).cloned().unwrap_or_default();
        if a.kind != "file" {
            return v;
        }
        v.parse().ok().and_then(|id: i64| self.files.get(&id)?["name"].as_str().map(String::from)).unwrap_or_default()
    }

    fn values(&self, i: &Item) -> Value {
        let file = |v: &String| v.parse().ok().and_then(|id: i64| self.files.get(&id).cloned()).unwrap_or(Value::Null);
        let of = |a: &Attr| i.values.get(&a.id).map(|v| (a.id.to_string(), if a.kind == "file" { file(v) } else { json!(v) }));
        Value::Object(self.attrs.iter().filter_map(of).filter(|(_, v)| !v.is_null()).collect())
    }

    pub fn json(&self, i: &Item) -> Value {
        json!({
            "id": i.id, "name": i.name, "sku": i.sku, "barcode": i.barcode, "photo": photo_key(i), "buy": num::json(i.buy, PRICE), "sell": num::json(i.sell, PRICE),
            "safety": num::opt(i.safety), "stock": num::qty(i.stock), "status": status(i.stock, i.safety), "line": self.line(i), "values": self.values(i),
            "created_at": i.created_at, "deleted_at": i.deleted_at, "rev": i.rev, "sample": i.sample,
        })
    }

    /// An item inside a record.
    pub fn reference(&self, i: &Item) -> Value {
        json!({ "id": i.id, "name": i.name, "line": self.line(i), "photo": photo_key(i), "gone": i.deleted_at.is_some() })
    }
}

fn photo_key(i: &Item) -> String {
    if i.photo.starts_with("f:") { format!("p:{}:{}", i.id, i.rev) } else { i.photo.clone() }
}

/// Items of records by id, as `Shelf::reference`.
pub fn references(cx: &Cx, ids: &[i64]) -> Out<HashMap<i64, Value>> {
    let shelf = Shelf::load(cx, Which::Ids(ids))?;
    Ok(shelf.items.iter().map(|i| (i.id, shelf.reference(i))).collect())
}

pub fn one(cx: &Cx, id: i64) -> Out<Option<Item>> {
    Ok(Shelf::load(cx, Which::Ids(&[id]))?.items.pop())
}

pub fn photos(cx: &Cx, args: &Value) -> Rpc {
    let mut out = Map::new();
    for i in Shelf::load(cx, Which::Ids(&ids(args, "ids")))?.items {
        if let Some(file) = i.photo.strip_prefix("f:").and_then(|f| f.parse().ok()) {
            out.insert(i.id.to_string(), json!(files::data_url(cx.c, file)?));
        }
    }
    Ok(json!({ "photos": out }))
}

pub fn get(cx: &Cx, args: &Value) -> Rpc {
    let id = args["id"].as_i64().unwrap_or_default();
    let shelf = Shelf::load(cx, Which::Ids(&[id]))?;
    let item = shelf.find(id).ok_or_else(|| user("error.gone"))?;
    let mut moves = txs::moves(cx.c, id)?;
    let more = moves.len() > MOVES;
    moves.truncate(MOVES);
    Ok(json!({ "item": shelf.json(item), "moves": moves, "more": more }))
}

pub fn deleted(cx: &Cx) -> Rpc {
    let shelf = Shelf::load(cx, Which::Deleted)?;
    Ok(json!({ "items": shelf.items.iter().map(|i| shelf.json(i)).collect::<Vec<_>>() }))
}

pub fn log(cx: &Cx, args: &Value) -> Rpc {
    let rows = db::all(cx.c, "SELECT at, action, field, attr, before, after FROM item_log WHERE item_id = ?1 ORDER BY id DESC", [args["id"].as_i64()], |r| {
        Ok(json!({ "at": r.get::<_, i64>(0)?, "action": r.get::<_, String>(1)?, "field": r.get::<_, String>(2)?, "attr": r.get::<_, String>(3)?, "before": r.get::<_, String>(4)?, "after": r.get::<_, String>(5)? }))
    })?;
    Ok(json!({ "log": rows }))
}

pub fn note(cx: &Cx, id: i64, action: &str, field: &str, attr: &str, before: &str, after: &str) -> Out<()> {
    cx.c.prepare_cached("INSERT INTO item_log (item_id, at, action, field, attr, before, after) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")?
        .execute((id, cx.now, action, field, attr, before, after))?;
    Ok(())
}

// ---------- reading what was typed ----------

/// One line of text: line breaks and tabs become spaces.
fn line_of(v: &Value) -> String {
    let text = match v {
        Value::Number(n) => n.to_string(),
        v => v.as_str().unwrap_or_default().to_string(),
    };
    text.split(char::is_control).map(str::trim).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ")
}

fn photo_of(cx: &Cx, v: &Value) -> Out<Result<String, &'static str>> {
    let text = v.as_str().unwrap_or_default().trim();
    if text.is_empty() || text.strip_prefix("art:").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_lowercase())) {
        return Ok(Ok(text.to_string()));
    }
    if let Some(id) = text.strip_prefix("p:").and_then(|k| k.split(':').next()?.parse::<i64>().ok()) {
        return Ok(Ok(db::one(cx.c, "SELECT photo FROM items WHERE id = ?1", [id], |r| r.get::<_, String>(0))?.unwrap_or_default()));
    }
    files::keep_photo(cx, text)
}

/// The value of an attribute as it is kept, or what is wrong with it.
pub fn value_of(cx: &Cx, a: &Attr, v: &Value) -> Out<Result<String, &'static str>> {
    let text = line_of(v);
    if text.is_empty() {
        return Ok(Ok(text));
    }
    Ok(match a.kind.as_str() {
        "number" => match num::typed(&text, false).or_else(|| num::typed(&text, true)) {
            Some(n) if chars(&n) <= 30 => Ok(tidy(&n)),
            _ => Err("bad.number"),
        },
        "date" => crate::clock::written(&text).map(|d| d.to_string()).ok_or("bad.date"),
        "file" => {
            let id = v.as_i64().or_else(|| v["id"].as_i64()).or_else(|| text.parse().ok());
            match id {
                Some(id) if files::info(cx.c, id)?.is_some() => Ok(id.to_string()),
                _ => Err("error.gone"),
            }
        }
        _ if chars(&text) > TEXT_TOP => Err("bad.long"),
        _ => Ok(text),
    })
}

/// 007.50 is 7.5.
fn tidy(n: &str) -> String {
    let (sign, body) = n.strip_prefix('-').map_or(("", n), |b| ("-", b));
    let (whole, part) = body.split_once('.').unwrap_or((body, ""));
    let whole = whole.trim_start_matches('0');
    let (whole, part) = (if whole.is_empty() { "0" } else { whole }, part.trim_end_matches('0'));
    let out = if part.is_empty() { whole.to_string() } else { format!("{whole}.{part}") };
    if out == "0" { out } else { format!("{sign}{out}") }
}

/// Puts one field into `i`. Gives the key of what is wrong. `Err("")` is a field that no longer exists.
fn put(cx: &Cx, i: &mut Item, attrs: &[Attr], field: &str, v: &Value) -> Out<Result<(), &'static str>> {
    let price = |v: &Value| if v.is_null() || v == "" { Some(0) } else { num::given(v, PRICE).filter(|n| *n >= 0) };
    let text = line_of(v);
    match field {
        "name" if text.is_empty() => return Ok(Err("bad.name_empty")),
        "name" if chars(&text) > TEXT_TOP => return Ok(Err("bad.name_long")),
        "sku" | "barcode" if chars(&text) > TEXT_TOP => return Ok(Err("bad.long")),
        "name" => i.name = text,
        "sku" => i.sku = text,
        "barcode" => i.barcode = text,
        "photo" => match photo_of(cx, v)? {
            Ok(p) => i.photo = p,
            Err(e) => return Ok(Err(e)),
        },
        "buy" | "sell" => {
            let Some(n) = price(v) else { return Ok(Err(num::fault_of(v, "bad.price"))) };
            *(if field == "buy" { &mut i.buy } else { &mut i.sell }) = n;
        }
        "safety" if v.is_null() || v == "" => i.safety = None,
        "safety" => match num::given(v, QTY).filter(|n| *n >= 0) {
            Some(n) => i.safety = Some(n),
            None => return Ok(Err(num::fault_of(v, "bad.safety"))),
        },
        _ => {
            let id = field.strip_prefix("attr:").and_then(|id| id.parse::<i64>().ok());
            let Some(a) = attrs.iter().find(|a| Some(a.id) == id) else { return Ok(Err("")) };
            match value_of(cx, a, v)? {
                Ok(t) if t.is_empty() => i.values.remove(&a.id),
                Ok(t) => i.values.insert(a.id, t),
                Err(e) => return Ok(Err(e)),
            };
        }
    }
    Ok(Ok(()))
}

/// Puts every given field into `i`. A field that is not given stays as it is; the value of an attribute that is gone is dropped.
fn fill(cx: &Cx, i: &mut Item, attrs: &[Attr], args: &Value) -> Out<Map<String, Value>> {
    let mut errors = Map::new();
    let mut try_put = |field: &str, v: &Value| -> Out<()> {
        if let Err(key) = put(cx, i, attrs, field, v)?
            && !key.is_empty()
        {
            errors.insert(field.into(), json!(key));
        }
        Ok(())
    };
    for field in ["name", "sku", "barcode", "photo", "buy", "sell", "safety"] {
        if let Some(v) = args.get(field) {
            try_put(field, v)?;
        }
    }
    for (id, v) in args["values"].as_object().into_iter().flatten() {
        try_put(&format!("attr:{id}"), v)?;
    }
    if i.name.is_empty() {
        errors.entry("name").or_insert(json!("bad.name_empty"));
    }
    if !i.sku.is_empty() && taken(cx, &i.sku, i.id)? {
        errors.entry("sku").or_insert(json!("bad.sku_taken"));
    }
    Ok(errors)
}

pub fn taken(cx: &Cx, sku: &str, but: i64) -> Out<bool> {
    Ok(db::count(cx.c, "SELECT COUNT(*) FROM items WHERE deleted_at IS NULL AND lower(sku) = lower(?1) AND id <> ?2", (sku, but))? > 0)
}

// ---------- writing ----------

pub fn insert(cx: &Cx, i: &mut Item) -> Out<i64> {
    if i.sku.is_empty() {
        i.sku = codes::fresh(cx, "sku", 1)?.remove(0);
    }
    cx.c.prepare_cached("INSERT INTO items (name, sku, barcode, photo, buy, sell, safety, created_at, sample) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)")?
        .execute((&i.name, &i.sku, &i.barcode, &i.photo, i.buy, i.sell, i.safety, cx.now, i.sample))?;
    i.id = cx.c.last_insert_rowid();
    for (a, v) in &i.values {
        put_value(cx, i.id, *a, v)?;
    }
    note(cx, i.id, "add", "", "", "", "")?;
    Ok(i.id)
}

fn put_value(cx: &Cx, item: i64, attr: i64, v: &str) -> Out<()> {
    cx.c.prepare_cached("INSERT INTO item_values (item_id, attr_id, value) VALUES (?1, ?2, ?3) ON CONFLICT DO UPDATE SET value = excluded.value")?.execute((item, attr, v))?;
    Ok(())
}

/// Saves what differs and logs it. A sample item changed by a person is the person's from then on.
pub fn change(cx: &Cx, shelf: &Shelf, old: &Item, new: &mut Item) -> Out<bool> {
    if new.sku.is_empty() {
        new.sku = codes::fresh(cx, "sku", 1)?.remove(0);
    }
    let safety = |i: &Item| i.safety.map_or(String::new(), |n| num::show(n, QTY));
    let price = |n: i64| num::show(n, PRICE);
    let mut seen = vec![];
    for (field, a, b) in [
        ("name", old.name.clone(), new.name.clone()),
        ("sku", old.sku.clone(), new.sku.clone()),
        ("barcode", old.barcode.clone(), new.barcode.clone()),
        ("buy", price(old.buy), price(new.buy)),
        ("sell", price(old.sell), price(new.sell)),
        ("safety", safety(old), safety(new)),
    ] {
        if a != b {
            seen.push((field, String::new(), a, b));
        }
    }
    if old.photo != new.photo {
        seen.push(("photo", String::new(), String::new(), String::new()));
    }
    for a in &shelf.attrs {
        let (was, is) = (old.values.get(&a.id), new.values.get(&a.id));
        if was == is {
            continue;
        }
        let shown = match is {
            Some(v) if a.kind == "file" => files::info(cx.c, v.parse().unwrap_or_default())?.map_or(String::new(), |f| s(&f, "name")),
            v => v.cloned().unwrap_or_default(),
        };
        seen.push(("attr", a.name.clone(), shelf.value(old, a), shown));
        match is {
            Some(v) => put_value(cx, old.id, a.id, v)?,
            None => _ = cx.c.prepare_cached("DELETE FROM item_values WHERE item_id = ?1 AND attr_id = ?2")?.execute((old.id, a.id))?,
        }
    }
    if seen.is_empty() {
        return Ok(false);
    }
    cx.c.prepare_cached("UPDATE items SET name = ?2, sku = ?3, barcode = ?4, photo = ?5, buy = ?6, sell = ?7, safety = ?8, rev = rev + 1, sample = 0 WHERE id = ?1")?
        .execute((old.id, &new.name, &new.sku, &new.barcode, &new.photo, new.buy, new.sell, new.safety))?;
    for (field, attr, a, b) in seen {
        note(cx, old.id, "edit", field, &attr, &a, &b)?;
    }
    Ok(true)
}

/// Checks and adds one item, with its first stock as a record. Gives the id, or what is wrong by field.
fn add(cx: &Cx, attrs: &[Attr], args: &Value) -> Out<Result<i64, Map<String, Value>>> {
    let mut item = Item::default();
    let mut errors = fill(cx, &mut item, attrs, args)?;
    let initial = &args["initial"];
    let first = if initial.is_null() || initial == "" { Some(0) } else { num::given(initial, QTY).filter(|n| *n >= 0) };
    if first.is_none() {
        errors.insert("initial".into(), json!(num::fault_of(initial, "bad.new_qty")));
    }
    if !errors.is_empty() {
        return Ok(Err(errors));
    }
    let id = insert(cx, &mut item)?;
    if let Some(n) = first.filter(|n| *n > 0) {
        txs::first_stock(cx, id, n, false)?;
    }
    Ok(Ok(id))
}

/// Names of other items with the same barcode.
fn same_barcode(cx: &Cx, barcode: &str, but: i64) -> Out<Vec<String>> {
    if barcode.is_empty() {
        return Ok(vec![]);
    }
    Ok(db::all(cx.c, "SELECT name FROM items WHERE deleted_at IS NULL AND barcode = ?1 AND id <> ?2 ORDER BY id LIMIT 5", (barcode, but), |r| r.get(0))?)
}

pub fn save(cx: &Cx, args: &Value) -> Rpc {
    let barcode = line_of(&args["barcode"]);
    let ask = !yes(args, "dup_ok");
    let Some(id) = args["id"].as_i64() else {
        let same = if ask { same_barcode(cx, &barcode, 0)? } else { vec![] };
        return Ok(match add(cx, &attrs::list(cx.c)?, args)? {
            Err(errors) => json!({ "errors": errors }),
            Ok(_) if !same.is_empty() => json!({ "dup": same }),
            Ok(id) => json!({ "id": id }),
        });
    };
    let shelf = Shelf::load(cx, Which::Ids(&[id]))?;
    let Some(old) = shelf.find(id).filter(|i| i.deleted_at.is_none()) else { return Ok(json!({ "conflict": "gone" })) };
    if args["rev"].as_i64().is_some_and(|r| r != old.rev) && !yes(args, "force") {
        return Ok(json!({ "conflict": "changed" }));
    }
    let mut new = old.clone();
    let errors = fill(cx, &mut new, &shelf.attrs, args)?;
    if !errors.is_empty() {
        return Ok(json!({ "errors": errors }));
    }
    if ask && new.barcode != old.barcode {
        let same = same_barcode(cx, &new.barcode, id)?;
        if !same.is_empty() {
            return Ok(json!({ "dup": same }));
        }
    }
    change(cx, &shelf, old, &mut new)?;
    Ok(json!({ "id": id }))
}

/// All of them or none.
pub fn add_many(cx: &Cx, args: &Value, most: usize) -> Rpc {
    let rows = args["items"].as_array().filter(|r| !r.is_empty() && r.len() <= most).ok_or_else(|| user("error.failed"))?;
    let attrs = attrs::list(cx.c)?;
    let (mut made, mut errors) = (vec![], vec![]);
    let mut skus = HashSet::new();
    for (n, row) in rows.iter().enumerate() {
        let sku = line_of(&row["sku"]).to_lowercase();
        let twice = !sku.is_empty() && !skus.insert(sku);
        match add(cx, &attrs, row)? {
            Ok(id) => made.push(id),
            Err(wrong) => {
                for (field, key) in wrong {
                    let key = if field == "sku" && twice { json!("bad.sku_twice") } else { key };
                    errors.push(json!({ "row": n, "field": field, "key": key }));
                }
            }
        }
    }
    Ok(if errors.is_empty() { json!({ "n": made.len(), "ids": made }) } else { json!({ "errors": errors }) })
}

pub fn bulk_set(cx: &Cx, args: &Value) -> Rpc {
    let field = s(args, "field");
    let shelf = Shelf::load(cx, Which::Ids(&ids(args, "ids")))?;
    let live: Vec<&Item> = shelf.items.iter().filter(|i| i.deleted_at.is_none()).collect();
    if field == "barcode_missing" {
        let bare: Vec<&Item> = live.into_iter().filter(|i| i.barcode.is_empty()).collect();
        for (i, code) in bare.iter().zip(codes::fresh(cx, "barcode", bare.len())?) {
            change(cx, &shelf, i, &mut Item { barcode: code, ..(*i).clone() })?;
        }
        return Ok(json!({ "n": bare.len() }));
    }
    if ["sku", "barcode"].contains(&field.as_str()) {
        return Err(user("error.failed"));
    }
    for i in &live {
        let mut new = (*i).clone();
        match put(cx, &mut new, &shelf.attrs, &field, &args["value"])? {
            Ok(()) => _ = change(cx, &shelf, i, &mut new)?,
            Err("") => return Err(user("error.gone")),
            Err(key) => return Ok(json!({ "errors": { "value": key } })),
        }
    }
    Ok(json!({ "n": live.len() }))
}

/// Changes the given fields of one item by the texts of a row that was checked already.
pub fn set_fields(cx: &Cx, id: i64, args: &Value) -> Out<bool> {
    let shelf = Shelf::load(cx, Which::Ids(&[id]))?;
    let old = shelf.find(id).ok_or_else(|| user("error.gone"))?;
    let mut new = old.clone();
    if fill(cx, &mut new, &shelf.attrs, args)?.is_empty() { change(cx, &shelf, old, &mut new) } else { Err(user("error.bad_rows")) }
}

/// The records stay, so the stock comes back with the item.
pub fn delete(cx: &Cx, args: &Value) -> Rpc {
    let mut n = 0;
    for id in ids(args, "ids") {
        if cx.c.execute("UPDATE items SET deleted_at = ?2, rev = rev + 1 WHERE id = ?1 AND deleted_at IS NULL", (id, cx.now))? > 0 {
            note(cx, id, "delete", "", "", "", "")?;
            n += 1;
        }
    }
    Ok(json!({ "n": n }))
}

pub fn restore(cx: &Cx, args: &Value) -> Rpc {
    let (mut n, mut renamed) = (0, vec![]);
    for id in ids(args, "ids") {
        let Some(i) = one(cx, id)?.filter(|i| i.deleted_at.is_some()) else { continue };
        let sku = if taken(cx, &i.sku, id)? { codes::fresh(cx, "sku", 1)?.remove(0) } else { i.sku.clone() };
        cx.c.execute("UPDATE items SET deleted_at = NULL, rev = rev + 1, sku = ?2 WHERE id = ?1", (id, &sku))?;
        note(cx, id, "restore", "", "", "", "")?;
        if sku != i.sku {
            note(cx, id, "edit", "sku", "", &i.sku, &sku)?;
            renamed.push(json!({ "name": i.name, "sku": sku }));
        }
        n += 1;
    }
    Ok(json!({ "n": n, "renamed": renamed }))
}

/// Every combination of the values, the last attribute changing fastest. No value: that attribute stays empty.
pub fn combine(options: &[(i64, Vec<String>)]) -> Vec<Vec<(i64, String)>> {
    let mut out = vec![vec![]];
    for (attr, values) in options {
        let mut seen = HashSet::new();
        let values: Vec<&String> = values.iter().filter(|v| !v.trim().is_empty() && seen.insert(v.trim())).collect();
        if !values.is_empty() {
            out = out.iter().flat_map(|row: &Vec<(i64, String)>| values.iter().map(move |v| [row.clone(), vec![(*attr, v.trim().to_string())]].concat())).collect();
        }
    }
    out
}
