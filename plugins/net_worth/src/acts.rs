//! What each action of the tools that change something would do. The card and the work are one plan, made again when it runs: when what it would
//! remove is no longer what the card told, nothing is removed.
use crate::answers::{self, done, plain};
use crate::app::{Ctx, ids};
use crate::edits::{self, typed};
use crate::items::{self, Bad, Item, Kind, Mode, same};
use crate::money::{self, CURRENCIES};
use crate::records::{self, Book, read_rate};
use crate::rpc::{Out, Rpc, opt, s};
use crate::text::Texts;
use crate::tools::{EDIT, EDIT_RATE, EDIT_RECORD, HISTORY, ITEMS, MOST, SAMPLE, SETTINGS, fields, tell};
use crate::trade::{Op, Side};
use crate::{day, db, dec, sample, undo};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

/// Items named on a card.
const NAMED: usize = 5;

type Work<'a> = Box<dyn FnOnce(&Connection) -> Rpc + 'a>;

pub struct Plan<'a> {
    pub title: String,
    pub rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    pub stamp: String,
    pub work: Work<'a>,
}

pub struct Say<'a> {
    pub texts: &'a Texts,
    pub lang: &'a str,
}

impl Say<'_> {
    fn t(&self, key: &str) -> String {
        self.texts.t(self.lang, key, &[])
    }

    fn n(&self, key: &str, n: usize) -> String {
        self.texts.t(self.lang, key, &[("n", n.to_string())])
    }

    fn item(&self, i: &Item) -> String {
        let place = if i.place.is_empty() { String::new() } else { format!(" ({})", i.place) };
        format!("{}{place} · {}", i.name, money::show(i.worth(), &i.cur, self.lang))
    }
}

fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

fn now<'a>(work: impl FnOnce(&Connection) -> Rpc + 'a) -> Out<Plan<'a>> {
    Ok(Plan { title: String::new(), rows: vec![], stamp: String::new(), work: Box::new(work) })
}

/// The reason a value was refused, and what it can be.
fn reason(b: &Bad) -> String {
    let name = if b.0 == "avg" { "avg_price" } else { b.0 };
    match b.1 {
        "bad.name" => "`name` must not be empty".into(),
        "bad.kind" => "`kind` must be cash, invest, other or loan".into(),
        "bad.currency" => format!("`currency` must be one of: {}", CURRENCIES.join(", ")),
        "bad.amount" => format!("`{name}` must be 0 or more (above 0 for a trade), with no more decimals than the currency has"),
        "bad.amount_top" => format!("`{name}` makes it more than 10,000,000,000,000 of the smallest unit"),
        "bad.number" => format!("`{name}` must be 0 or more"),
        "bad.qty" => "`qty` must be above 0".into(),
        "bad.unit_price" => "an investment with `qty` needs `avg_price` or `price`".into(),
        "bad.worth" => "an investment needs `qty` with a unit price, or `cost` or `value`".into(),
        "bad.rate" => "`rate` must be from 0 to 100".into(),
        "bad.date" => "`end_date` must be a real day as YYYY-MM-DD, from 2000 to 2099".into(),
        "bad.too_many" => format!("only {} are there to sell", b.2["n"].as_str().unwrap_or_default()),
        "bad.too_much" => format!("only {} is there to take away", b.2["amount"].as_str().unwrap_or_default()),
        _ => format!("`{name}` cannot be used"),
    }
}

fn reasons(bads: &[Bad]) -> String {
    bads.iter().map(reason).collect::<Vec<_>>().join("; ")
}

const BOX_NAMES: [(&str, &str); 8] = [("amount", "amount"), ("qty", "qty"), ("avg", "avg_price"), ("price", "price"), ("cost", "cost"), ("value", "value"), ("rate", "rate"), ("end_date", "end_date")];

/// Fields that the kind of the item does not have, or that do not go together.
fn misfit(v: &Value, kind: Kind, units: bool) -> Option<String> {
    let given = |k: &str| !v[k].is_null();
    let not = |keys: &[&'static str], why: &str| keys.iter().find(|k| given(k)).map(|k| format!("`{k}` {why}"));
    match kind {
        Kind::Invest => not(&["amount"], "is not for an investment: give `qty` with `avg_price` or `price`, or `cost` and `value`")
            .or_else(|| not(&["rate"], "is only for cash and loans"))
            .or_else(|| if units { not(&["cost", "value"], "is worked out from `qty` and the unit prices: set those, or `qty` to null to count by total") } else { not(&["avg_price", "price"], "needs `qty`") }),
        _ => not(&["qty", "avg_price", "price", "cost", "value"], "is only for investments: give `amount`").or_else(|| if kind == Kind::Other { not(&["rate", "end_date"], "is not for this kind") } else { None }),
    }
}

/// The fields of a tool on top of an item, read the way the screen's boxes are.
fn read(ctx: &Ctx, v: &Value, was: Option<&Item>, base: &str) -> Result<Item, String> {
    let Some(given) = v.as_object() else { return Err("each item must be an object".into()) };
    if let Some(k) = given.keys().find(|k| fields().get(k).is_none() || (was.is_some() && ["kind", "currency", "existing"].contains(&k.as_str()))) {
        return Err(if fields().get(k).is_some() { format!("`{k}` cannot change after an item is added") } else { format!("there is no field `{k}`") });
    }
    let kind = was.map(|w| w.kind).or_else(|| Kind::read(&s(v, "kind"))).ok_or("`kind` must be cash, invest, other or loan")?;
    let units = match v.get("qty") {
        Some(q) => !q.is_null(),
        None => was.is_some_and(|w| w.vals.mode == Some(Mode::Units)),
    };
    if let Some(why) = misfit(v, kind, units) {
        return Err(why);
    }
    let mut boxes = was.map_or_else(|| json!({}), |w| w.boxes(&ctx.lang));
    for (name, field) in BOX_NAMES.into_iter().filter(|x| given.contains_key(x.1)) {
        boxes[name] = json!(if v[field].is_null() { String::new() } else { typed(&v[field], &ctx.lang).ok_or(format!("`{field}` has the wrong type"))? });
    }
    let text = |k: &str, old: Option<&String>| if given.contains_key(k) { json!(s(v, k)) } else { json!(old) };
    let row = json!({ "kind": kind.id(), "currency": opt(v, "currency").unwrap_or_else(|| base.into()), "mode": if units { "units" } else { "total" }, "boxes": boxes, "existing": v["existing"],
        "name": text("name", was.map(|w| &w.name)), "place": text("place", was.map(|w| &w.place)), "memo": text("memo", was.map(|w| &w.memo)) });
    let (item, bads) = items::read(&row, was, &ctx.lang, ctx.today);
    if bads.is_empty() { Ok(item) } else { Err(reasons(&bads)) }
}

fn list<'a>(args: &'a Value, key: &str) -> Out<&'a Vec<Value>> {
    args[key].as_array().filter(|a| (1..=MOST).contains(&a.len())).ok_or_else(|| tell(format!("`{key}` must be a list of 1 to {MOST}")))
}

fn missing(id: &Value) -> String {
    format!("There is no open item {id}. Take the `id` from {ITEMS}. Nothing was changed.")
}

/// Items as they are after a change, for the answer.
fn shown(ctx: &Ctx, c: &Connection, ids: &[i64]) -> Out<Vec<Value>> {
    let book = Book::read(c, &ctx.lang)?;
    let sums = book.sums();
    Ok(ids.iter().filter_map(|id| book.item(*id)).map(|i| answers::item(i, &book, &sums, ctx.today)).collect())
}

pub fn plan<'a>(ctx: &'a Ctx, c: &Connection, act: (&str, &str), args: &'a Value, say: &Say) -> Out<Plan<'a>> {
    let book = Book::read(c, &ctx.lang)?;
    let id = args["id"].as_i64().unwrap_or(0);
    match act {
        (EDIT, "add") => add(ctx, book, args),
        (EDIT, "update") => update(ctx, book, args),
        (EDIT, "trade") => trade(ctx, book, args),
        (EDIT, "close") => {
            book.item(id).filter(|i| i.open()).ok_or_else(|| tell(missing(&args["id"])))?;
            now(move |c| {
                edits::close(ctx, c, id)?;
                done("Item closed. It stays in past records.", json!({ "items": shown(ctx, c, &[id])? }))
            })
        }
        (EDIT, "reopen") => {
            book.item(id).filter(|i| !i.open()).ok_or_else(|| tell(format!("There is no closed item {}. Find it with {ITEMS} and `status` closed.", args["id"])))?;
            now(move |c| {
                edits::reopen(ctx, c, id)?;
                done("Item opened again.", json!({ "items": shown(ctx, c, &[id])? }))
            })
        }
        (EDIT, "delete") => delete(ctx, c, &book, args, say),
        (EDIT_RECORD, "delete") => delete_record(c, &book, args, say),
        (EDIT_RATE, of) => {
            let cur = s(args, "currency");
            if !CURRENCIES.contains(&cur.as_str()) || cur == book.rates.base {
                return Err(tell(format!("`currency` must be a foreign one of: {}. The base currency is {}.", CURRENCIES.join(", "), book.rates.base)));
            }
            let before = book.rates.of.get(&cur).copied();
            let d = if of == "remove" {
                before.ok_or_else(|| tell(format!("There is no rate of {cur} to remove.")))?;
                None
            } else {
                let text = typed(&args["rate"], &ctx.lang).unwrap_or_default();
                let read = read_rate(&text, &book.rates.base, &ctx.lang).ok().flatten();
                Some(read.ok_or_else(|| tell("`rate` must be a number above 0, at most 1,000,000"))?)
            };
            now(move |c| {
                edits::set_rate(ctx, c, &book, &cur, d)?;
                done(if d.is_some() { "Rate set." } else { "Rate removed." }, json!({ "currency": cur, "rate": d.map(dec::json), "before": before.map(dec::json) }))
            })
        }
        (SETTINGS, "set_currency") => {
            let cur = s(args, "currency");
            if !CURRENCIES.contains(&cur.as_str()) {
                return Err(tell(format!("`currency` must be one of: {}", CURRENCIES.join(", "))));
            }
            now(move |c| {
                records::set_base(c, &cur)?;
                let gone: Vec<Value> = book.rates.of.iter().map(|(cur, d)| json!({ "currency": cur, "rate": dec::json(*d) })).collect();
                done("Base currency set.", json!({ "currency": cur, "before": book.rates.base, "rates_removed": gone }))
            })
        }
        (SETTINGS, "hide_amounts") => {
            let on = args["on"].as_bool().ok_or_else(|| tell("`on` must be true or false"))?;
            now(move |c| {
                db::put_setting(c, "hide", &json!(on))?;
                db::bump(c)?;
                done(if on { "Amounts are hidden on the screen." } else { "Amounts are shown on the screen." }, json!({ "amounts_hidden": on }))
            })
        }
        (SAMPLE, "load") => now(move |c| {
            let n = sample::load(ctx, c)?;
            done("Sample items added. They are made up.", json!({ "added": n }))
        }),
        (SAMPLE, "clear") => {
            let n = sample::count(c)?;
            if n.0 == 0 {
                return Err(tell("There is no sample to remove."));
            }
            let rows = vec![(say.t("card.sample_items"), say.n("card.items", n.0 as usize)), (say.t("card.sample_records"), say.n("card.items", n.1 as usize))];
            let gone: Vec<&Item> = book.items.iter().filter(|i| i.sample).collect();
            let stamp = stamp(&(&gone, n.1));
            let work: Work = Box::new(move |c| {
                sample::clear(ctx, c)?;
                done("Sample removed.", json!({ "items": n.0, "records": n.1 }))
            });
            Ok(Plan { title: say.t("card.clear_sample"), rows, stamp, work })
        }
        _ => Err(tell("unknown action")),
    }
}

fn add<'a>(ctx: &'a Ctx, book: Book, args: &'a Value) -> Out<Plan<'a>> {
    let key = |i: &Item| (same(&i.name), same(&i.place), i.kind.id(), i.cur.clone());
    let mut keys: Vec<_> = book.open().map(|i| (key(i), i.id)).collect();
    let (mut new, mut there) = (vec![], vec![]);
    for (n, v) in list(args, "items")?.iter().enumerate() {
        let i = read(ctx, v, None, &book.rates.base).map_err(|why| tell(format!("Item {}: {why}. Nothing was added.", n + 1)))?;
        match keys.iter().find(|k| k.0 == key(&i)).filter(|_| args["allow_duplicate"] != true) {
            Some((_, id)) => there.push(json!({ "id": if *id > 0 { json!(id) } else { Value::Null }, "name": i.name, "place": i.place })),
            None => {
                keys.push((key(&i), 0));
                new.push(i);
            }
        }
    }
    now(move |c| {
        let mut ids = vec![];
        if !new.is_empty() {
            let before = undo::before(c, ctx.today)?;
            records::keep_base(c, &book.rates.base)?;
            for i in new {
                ids.push(edits::put(ctx, c, i, None, true)?.0);
            }
            edits::finish(ctx, c, before)?;
        }
        let more = if there.is_empty() { String::new() } else { format!(" {} already there and left out: change those, or add them with `allow_duplicate` only when the user says so.", there.len()) };
        done(format!("{} items added.{more}", ids.len()), json!({ "ids": ids, "added": shown(ctx, c, &ids)?, "already_there": there }))
    })
}

fn update<'a>(ctx: &'a Ctx, book: Book, args: &'a Value) -> Out<Plan<'a>> {
    let mut changes: Vec<(Item, Item, bool)> = vec![];
    for (n, u) in list(args, "updates")?.iter().enumerate() {
        let was = u["id"].as_i64().and_then(|id| book.item(id)).filter(|i| i.open()).ok_or_else(|| tell(missing(&u["id"])))?;
        if changes.iter().any(|x| x.0.id == was.id) {
            return Err(tell(format!("Item {} is there twice. Nothing was changed.", was.id)));
        }
        let set = &u["set"];
        if !set.as_object().is_some_and(|m| !m.is_empty()) {
            return Err(tell(format!("Update {} needs `set` with the fields to change. Nothing was changed.", n + 1)));
        }
        let now = read(ctx, set, Some(was), &book.rates.base).map_err(|why| tell(format!("Update {} (item {}): {why}. Nothing was changed.", n + 1, was.id)))?;
        let values: &[&str] = if now.vals.market(now.places()).is_some() { &["amount", "price", "value"] } else { &["avg_price", "cost"] };
        let told = values.iter().any(|k| !set[*k].is_null());
        changes.push((was.clone(), now, told));
    }
    now(move |c| {
        let sums = book.sums();
        let old: Vec<Value> = changes.iter().map(|x| answers::item(&x.0, &book, &sums, ctx.today)).collect();
        let ids: Vec<i64> = changes.iter().map(|x| x.0.id).collect();
        let before = undo::before(c, ctx.today)?;
        let mut moved = false;
        for (was, now, told) in changes {
            moved |= edits::put(ctx, c, now, Some(&was), told)?.1;
        }
        if moved {
            edits::finish(ctx, c, before)?;
        } else {
            db::touch(c)?;
        }
        done(format!("{} items changed.", ids.len()), json!({ "before": old, "items": shown(ctx, c, &ids)? }))
    })
}

fn trade<'a>(ctx: &'a Ctx, book: Book, args: &'a Value) -> Out<Plan<'a>> {
    let was = args["id"].as_i64().and_then(|id| book.item(id)).filter(|i| i.open()).ok_or_else(|| tell(missing(&args["id"])))?.clone();
    let side = Side::read(&s(args, "side")).ok_or_else(|| tell("`side` must be buy, sell, plus or minus"))?;
    if side.fit(was.kind) != side {
        return Err(tell(if was.kind == Kind::Invest { "An investment takes `buy` or `sell`" } else { "This item takes `plus` or `minus`" }));
    }
    let units = was.vals.mode == Some(Mode::Units);
    let takes: &[&str] = match (units, side) {
        (true, Side::Buy) => &["qty", "price"],
        (true, _) => &["qty"],
        _ => &["amount"],
    };
    if let Some(k) = ["qty", "price", "amount"].iter().find(|k| takes.contains(k) == args[**k].is_null()) {
        return Err(tell(format!("Item {} needs {} for `{}`, not `{k}` {}", was.id, takes.iter().map(|t| format!("`{t}`")).collect::<Vec<_>>().join(" and "), s(args, "side"), if args[*k].is_null() { "left out" } else { "too" })));
    }
    let d = |k: &str| dec::of_json(&args[k]);
    if takes.iter().any(|k| d(k).is_none_or(|x| x < dec::Dec::ZERO)) {
        return Err(tell("Numbers must be above 0"));
    }
    if d("amount").is_some_and(|a| dec::exact(a, was.places()).is_none()) {
        return Err(tell("`amount` must have no more decimals than the currency has"));
    }
    let op = Op { side, qty: d("qty").map(|q| dec::round(q, items::QTY_PLACES)), price: d("price").map(|p| dec::round(p, items::PRICE_PLACES)), amount: d("amount"), all: false };
    now(move |c| {
        let sums = book.sums();
        let before = answers::item(&was, &book, &sums, ctx.today);
        let (_, closes, _) = edits::do_trade(ctx, c, &was, op, false)?.map_err(|b| tell(format!("{}. Nothing was changed.", reason(&b))))?;
        let said = if closes { "Nothing of it is left, so the item was closed." } else { "Item changed." };
        done(format!("{said} If the money came from or went to an account that is written down, update that one too."), json!({ "before": before, "items": shown(ctx, c, &[was.id])?, "closed": closes }))
    })
}

fn delete<'a>(ctx: &'a Ctx, c: &Connection, book: &Book, args: &'a Value, say: &Say) -> Out<Plan<'a>> {
    list(args, "ids")?;
    let ids = ids(args);
    let mut found = vec![];
    for id in &ids {
        found.push(book.item(*id).ok_or_else(|| tell(format!("There is no item {id}. Nothing was removed.")))?);
    }
    if found.is_empty() {
        return Err(tell("`ids` must hold item ids"));
    }
    let touched = records::all(c, &book.rates.base)?.iter().filter(|r| ids.iter().any(|id| r.vals.contains_key(id))).count();
    let mut lines: Vec<String> = found.iter().take(NAMED).map(|i| say.item(i)).collect();
    if found.len() > NAMED {
        lines.push(say.n("card.more", found.len() - NAMED));
    }
    let rows = vec![(say.t("card.count"), say.n("card.items", found.len())), (say.t("card.which"), lines.join("\n")), (say.t("card.records"), say.n("card.items", touched))];
    let stamp = stamp(&(&found, touched));
    let work: Work = Box::new(move |c| {
        let n = edits::delete(ctx, c, &ids)?;
        done(format!("{n} items removed from every record."), json!({ "removed": ids, "records": touched }))
    });
    Ok(Plan { title: say.t("card.delete"), rows, stamp, work })
}

fn delete_record<'a>(c: &Connection, book: &Book, args: &'a Value, say: &Say) -> Out<Plan<'a>> {
    let date = s(args, "date");
    let records = records::all(c, &book.rates.base)?;
    let r = records.iter().find(|r| day::write(r.date) == date).ok_or_else(|| tell(format!("There is no record of {date}. Take the day from {HISTORY}.")))?;
    if records.last().is_some_and(|x| x.date == r.date) {
        return Err(crate::rpc::user("error.last_record"));
    }
    let net = book.sums_of(r).net();
    let base = book.rates.base.clone();
    let rows = vec![(say.t("card.date"), date.clone()), (say.t("card.net"), money::show(net, &base, say.lang))];
    let stamp = stamp(&(&date, net));
    let work: Work = Box::new(move |c| {
        records::delete(c, &date)?;
        done("Record removed.", json!({ "date": date, "net_worth": plain(net, &base) }))
    });
    Ok(Plan { title: say.t("card.delete_record"), rows, stamp, work })
}
