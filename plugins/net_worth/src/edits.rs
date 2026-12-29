//! Changes of one item or of many values by hand. The screen and the assistant's tools both write through here.
use crate::app::Ctx;
use crate::dec::{Dec, of_json};
use crate::items::{self, Bad, Item, Kind, Mode, Vals, bad, told};
use crate::money::{self, CURRENCIES};
use crate::records::{self, Book, put_rate, read_rate};
use crate::rpc::{Out, Rpc, s, user};
use crate::sums;
use crate::trade::{self, Op, Side};
use crate::{db, follow, preview, undo};
use rusqlite::Connection;
use serde_json::{Map, Value, json};

/// Writes today's record and gives the word that takes the change back.
pub fn finish(ctx: &Ctx, c: &Connection, was: Value) -> Rpc {
    records::now(c, &ctx.lang, ctx.today)?;
    db::touch(c)?;
    undo::keep(c, was, Value::Null)
}

pub fn compare(c: &Connection) -> Out<bool> {
    Ok(records::count(c)? > 1)
}

fn id_of(v: &Value) -> Option<i64> {
    v["id"].as_i64()
}

struct Edit {
    book: Book,
    was: Option<Item>,
    item: Item,
    rate: Option<Dec>,
    bads: Vec<Bad>,
}

fn edit(ctx: &Ctx, c: &Connection, args: &Value) -> Out<Edit> {
    let book = Book::read(c, &ctx.lang)?;
    let was = id_of(args).map(|id| items::open(c, id)).transpose()?;
    let (item, mut bads) = items::read(&args["item"], was.as_ref(), &ctx.lang, ctx.today);
    let rate = read_rate(&s(args, "fx"), &book.rates.base, &ctx.lang).unwrap_or_else(|key| {
        bads.push(bad("fx", key));
        None
    });
    Ok(Edit { rate: rate.filter(|_| item.cur != book.rates.base), book, was, item, bads })
}

pub fn check(ctx: &Ctx, c: &Connection, args: &Value) -> Rpc {
    let mut e = edit(ctx, c, args)?;
    if let Some(d) = e.rate {
        e.book.rates.of.insert(e.item.cur.clone(), d);
    }
    let (own, rates) = (e.item.worth(), &e.book.rates);
    let gain = (e.item.kind == Kind::Invest).then(|| sums::gain(&e.item.vals, &e.item.cur, rates).ok()).flatten();
    Ok(json!({ "bad": told(&e.bads), "own": own, "base": rates.base(own, &e.item.cur), "gain": gain.as_ref().map(sums::gain_json), "fx_missing": rates.get(&e.item.cur).is_none() }))
}

/// Writes one item. A new name, place or note is only that: no value was told, so no record is made.
pub fn put(ctx: &Ctx, c: &Connection, mut item: Item, was: Option<&Item>, told_again: bool) -> Out<(i64, bool)> {
    let Some(was) = was else {
        preview::offer(c, true)?;
        return Ok((items::put(c, &item)?, true));
    };
    if told_again || item.told_anew(&was.vals) {
        item.checked_on = ctx.today;
    }
    let moved = (&item.vals, item.rate, item.end_date, item.checked_on) != (&was.vals, was.rate, was.end_date, was.checked_on);
    Ok((items::put(c, &item)?, moved))
}

/// What the panel shows after the item it has open changed: `item` for the boxes, `base` as the item is now, and `clash`.
pub fn merge(ctx: &Ctx, c: &Connection, args: &Value) -> Rpc {
    let now = follow::shown(&items::open(c, id_of(args).unwrap_or(0))?, &ctx.lang);
    let m = follow::merge(&args["item"], &args["base"], &now);
    Ok(json!({ "item": m.item, "base": now, "clash": m.clash }))
}

/// With `base`, only what differs from it is written. When someone else changed the same box since, nothing is, and `clash` tells.
pub fn save(ctx: &Ctx, c: &Connection, args: &Value) -> Rpc {
    let mut args = args.clone();
    if id_of(&args).is_some() && args["base"].is_object() {
        let mut merged = merge(ctx, c, &args)?;
        if merged["clash"].as_object().is_some_and(|m| !m.is_empty()) {
            return Ok(merged);
        }
        args["item"] = merged["item"].take();
    }
    let e = edit(ctx, c, &args)?;
    if !e.bads.is_empty() {
        return Ok(json!({ "wrong": told(&e.bads) }));
    }
    let before = undo::before(c, ctx.today)?;
    records::keep_base(c, &e.book.rates.base)?;
    let cur = e.item.cur.clone();
    let (id, mut moved) = put(ctx, c, e.item, e.was.as_ref(), false)?;
    if let Some(d) = e.rate.filter(|d| e.book.rates.of.get(&cur) != Some(d)) {
        put_rate(c, &cur, Some(d), ctx.today, false)?;
        moved = true;
    }
    let undo = if moved {
        finish(ctx, c, before)?
    } else {
        db::touch(c)?;
        undo::keep(c, before, Value::Null)?
    };
    Ok(json!({ "id": id, "undo": undo, "compare": compare(c)? }))
}

/// Buys, sells, adds or takes away. Gives the item before and after.
pub fn do_trade(ctx: &Ctx, c: &Connection, was: &Item, op: Op, dry: bool) -> Out<Result<(Item, bool, Value), Bad>> {
    let done = match trade::run(&was.vals, was.kind, &was.cur, &ctx.lang, &[op]) {
        Ok(d) => d,
        Err(bad) => return Ok(Err(bad)),
    };
    let after = Item { vals: done.vals, ..was.clone() };
    if dry {
        return Ok(Ok((after, done.closes, Value::Null)));
    }
    let before = undo::before(c, ctx.today)?;
    let kept = if done.closes { items::closed(was.clone(), done.kept, ctx.today) } else { after.clone() };
    items::put(c, &kept)?;
    Ok(Ok((after, done.closes, finish(ctx, c, before)?)))
}

pub fn trade(ctx: &Ctx, c: &Connection, args: &Value) -> Rpc {
    let was = items::open(c, id_of(args).unwrap_or(0))?;
    let side = Side::read(&s(args, "side")).ok_or_else(|| user("error.failed"))?;
    let text = |k: &str| s(args, k);
    let mut bads = vec![];
    let units = was.vals.mode == Some(Mode::Units);
    let mut op = Op { side, qty: None, price: None, amount: None, all: false };
    if units {
        op.qty = items::read_qty(&text("qty"), &ctx.lang).map_err(|key| bads.push(bad("qty", key))).ok();
        if side.fit(was.kind) == Side::Buy {
            op.price = items::read_price(&text("price"), &was.cur, &ctx.lang).map_err(|key| bads.push(bad("price", key))).ok();
        }
    } else {
        let read = items::read_amount(&text("amount"), &was.cur, &ctx.lang).and_then(|n| if n > 0 { Ok(n) } else { Err("bad.amount") });
        op.amount = read.map_err(|key| bads.push(bad("amount", key))).ok().map(|n| crate::dec::major(n, was.places()));
    }
    if !bads.is_empty() {
        return Ok(json!({ "bad": told(&bads) }));
    }
    let dry = args["dry"] == true;
    Ok(match do_trade(ctx, c, &was, op, dry)? {
        Err(b) => json!({ "bad": told(&[b]) }),
        Ok((after, closes, _)) if dry => json!({ "boxes": after.boxes(&ctx.lang), "closes": closes }),
        Ok((after, closes, undo)) => json!({ "boxes": after.boxes(&ctx.lang), "closes": closes, "undo": undo }),
    })
}

pub fn close(ctx: &Ctx, c: &Connection, id: i64) -> Rpc {
    let was = items::open(c, id)?;
    let before = undo::before(c, ctx.today)?;
    let vals = was.vals.clone();
    items::put(c, &items::closed(was, vals, ctx.today))?;
    finish(ctx, c, before)
}

pub fn reopen(ctx: &Ctx, c: &Connection, id: i64) -> Rpc {
    let was = items::get(c, id)?.filter(|i| !i.open()).ok_or_else(|| user("error.gone"))?;
    let before = undo::before(c, ctx.today)?;
    items::put(c, &Item { closed_on: None, closed_value: None, ..was })?;
    finish(ctx, c, before)
}

pub fn delete(ctx: &Ctx, c: &Connection, ids: &[i64]) -> Out<usize> {
    let n = records::forget(c, ids, &ctx.lang, ctx.today)?;
    db::touch(c)?;
    Ok(n)
}

// ---------- many values at once ----------

/// The one value of an item that the list of all values changes.
fn with_value(i: &Item, text: &str, lang: &str) -> Result<Item, &'static str> {
    let mut v: Vals = i.vals.clone();
    let has_cost = v.cost(i.places()).is_some();
    let none = text.trim().is_empty() && has_cost;
    match v.mode {
        Some(Mode::Units) => {
            v.price = if none { None } else { Some(items::read_price(text, &i.cur, lang)?) };
            if v.price.is_some() && v.market(i.places()).is_none() {
                return Err("bad.amount_top");
            }
        }
        Some(Mode::Total) => v.value = if none { None } else { Some(items::read_amount(text, &i.cur, lang)?) },
        None => v.amount = Some(items::read_amount(text, &i.cur, lang)?),
    }
    Ok(Item { vals: v, ..i.clone() })
}

fn far(a: &Item, b: &Item) -> bool {
    let known = |i: &Item| i.vals.market(i.places()).filter(|n| *n > 0);
    known(a).zip(b.vals.market(b.places())).is_some_and(|(x, y)| y >= x * 3 || y * 3 <= x)
}

fn bulk_rows(c: &Connection, args: &Value, lang: &str) -> Out<Vec<(Item, Result<Item, &'static str>)>> {
    let rows = args["rows"].as_array().into_iter().flatten();
    rows.map(|r| items::open(c, id_of(r).unwrap_or(0)).map(|i| (i.clone(), with_value(&i, &s(r, "text"), lang)))).collect()
}

pub fn bulk_check(ctx: &Ctx, c: &Connection, args: &Value) -> Rpc {
    let one = |(was, now): (Item, Result<Item, &'static str>)| {
        let v = match now {
            Ok(now) => json!({ "bad": null, "far": far(&was, &now) }),
            Err(key) => json!({ "bad": bad("value", key).why(), "far": false }),
        };
        (was.id.to_string(), v)
    };
    let rows: Map<String, Value> = bulk_rows(c, args, &ctx.lang)?.into_iter().map(one).collect();
    Ok(json!({ "rows": rows }))
}

pub fn bulk_save(ctx: &Ctx, c: &Connection, args: &Value) -> Rpc {
    let rows = bulk_rows(c, args, &ctx.lang)?;
    let wrong: Map<String, Value> = rows.iter().filter_map(|(i, r)| r.as_ref().err().map(|key| (i.id.to_string(), bad("value", key).why()))).collect();
    if !wrong.is_empty() {
        return Ok(json!({ "wrong": wrong }));
    }
    let touch = args["touch"] == true;
    if rows.is_empty() && !touch {
        return Err(user("error.nothing"));
    }
    let before = undo::before(c, ctx.today)?;
    if touch {
        c.execute("UPDATE items SET checked_on = ?1 WHERE closed_on IS NULL", [crate::day::write(ctx.today)])?;
    }
    let n = rows.len();
    for now in rows.into_iter().filter_map(|r| r.1.ok()) {
        items::put(c, &Item { checked_on: ctx.today, ..now })?;
    }
    Ok(json!({ "n": n, "undo": finish(ctx, c, before)?, "compare": compare(c)? }))
}

// ---------- rates ----------

pub fn save_rates(ctx: &Ctx, c: &Connection, args: &Value) -> Rpc {
    let book = Book::read(c, &ctx.lang)?;
    let base = &book.rates.base;
    let mut set = vec![];
    let mut wrong = Map::new();
    for (cur, v) in args["rates"].as_object().into_iter().flatten().filter(|(cur, _)| CURRENCIES.contains(&cur.as_str()) && *cur != base) {
        match read_rate(v.as_str().unwrap_or_default(), base, &ctx.lang) {
            Ok(d) => set.push((cur, d)),
            Err(key) => {
                wrong.insert(cur.clone(), bad("fx", key).why());
            }
        }
    }
    if !wrong.is_empty() {
        return Ok(json!({ "wrong": wrong }));
    }
    for (cur, d) in set {
        set_rate(ctx, c, &book, cur, d)?;
    }
    Ok(json!({}))
}

pub fn set_rate(ctx: &Ctx, c: &Connection, book: &Book, cur: &str, d: Option<Dec>) -> Out<()> {
    if book.rates.of.get(cur).copied() == d {
        return Ok(());
    }
    records::keep_base(c, &book.rates.base)?;
    put_rate(c, cur, d, ctx.today, false)?;
    records::now(c, &ctx.lang, ctx.today)?;
    Ok(db::touch(c)?)
}

/// The text a person would type for a number of a tool.
pub fn typed(v: &Value, lang: &str) -> Option<String> {
    match v {
        Value::Number(_) => of_json(v).map(|d| money::write(d, 0, lang)),
        _ => v.as_str().map(String::from),
    }
}
