//! The rows waiting to be saved: what they would change, and saving them all or none.
use crate::app::Ctx;
use crate::items::{self, BOXES, Bad, Item, Kind, Mode, Vals, bad, told};
use crate::merge::{self, Slot};
use crate::reading::Reading;
use crate::records::{self, Book};
use crate::rpc::{Out, Rpc, s, user};
use crate::sums::{self, Rates};
use crate::{db, undo};
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashSet};

struct Row {
    calc: Value,
    bads: Vec<Bad>,
    /// The item as it is after saving, open or closed.
    after: Item,
}

/// The rates after saving, and the texts that are not one.
fn rates_of(ctx: &Ctx, book: &Book, preview: &Value) -> (Rates, Vec<(String, &'static str)>) {
    let mut rates = book.rates.clone();
    let mut wrong = vec![];
    for r in preview["rates"].as_array().into_iter().flatten() {
        let cur = s(r, "currency");
        match records::read_rate(&s(r, "value"), &rates.base, &ctx.lang) {
            Ok(Some(d)) if cur != rates.base => {
                rates.of.insert(cur, d);
            }
            Ok(_) => {}
            Err(key) => wrong.push((cur, key)),
        }
    }
    (rates, wrong)
}

fn is_zero(v: &Vals) -> bool {
    match v.mode {
        Some(Mode::Units) => false,
        Some(Mode::Total) => v.value.or(v.cost) == Some(0),
        None => v.amount == Some(0),
    }
}

fn changed(after: &Item, was: &Item) -> Vec<&'static str> {
    let (a, b) = (&after.vals, &was.vals);
    let all = [
        ("name", after.name != was.name),
        ("place", after.place != was.place),
        ("mode", a.mode != b.mode),
        ("amount", a.amount != b.amount),
        ("qty", a.qty != b.qty),
        ("avg", a.avg != b.avg),
        ("price", a.price != b.price),
        ("cost", a.cost != b.cost),
        ("value", a.value != b.value),
        ("rate", after.rate != was.rate),
        ("end_date", after.end_date != was.end_date),
    ];
    all.into_iter().filter(|x| x.1).map(|x| x.0).collect()
}

fn work_out(ctx: &Ctx, book: &Book, rates: &Rates, row: &Value, taken: &mut HashSet<i64>) -> Row {
    let to = row["to"].as_i64();
    let was = to.and_then(|id| book.item(id)).filter(|i| i.open());
    let (mut after, mut bads) = items::read(row, was, &ctx.lang, ctx.today);
    let trade = row["op"] == "trade";
    let mut closes = false;
    if let (Some(was), true) = (was, trade) {
        let fail = &row["read"]["fail"];
        let sold_out = after.vals.mode == Some(Mode::Units) && s(&row["boxes"], "qty") == "0";
        let all = row["read"]["ops"].as_array().and_then(|a| a.last()).is_some_and(|o| o["all"] == true);
        closes = sold_out || (is_zero(&after.vals) && (all || was.kind == Kind::Invest || was.kind == Kind::Loan));
        if closes {
            bads.retain(|b| !["qty", "price", "avg"].contains(&b.0));
            let kept = Reading::read(&row["read"]).map_or_else(|| was.vals.clone(), |r| merge::apply(&r, Some(was), &ctx.lang).kept);
            after = items::closed(after, kept, ctx.today);
        } else if fail.is_object() && row["boxes"] == was.boxes(&ctx.lang)
            && let Some(name) = BOXES.into_iter().find(|b| fail["box"] == *b)
        {
            // The row of an investment has no box for an amount.
            let name = if name == "amount" && was.kind == Kind::Invest { "value" } else { name };
            bads.push(Bad(name, "", fail.clone()));
        }
        if after.vals.price != was.vals.price && !closes {
            after.checked_on = ctx.today;
        }
    } else {
        after.checked_on = ctx.today;
    }
    if row["pick"] == true && to.is_none() {
        bads.push(bad("to", "bad.pick"));
    } else if to.is_some() && was.is_none_or(|w| row["was"] != w.plain()) {
        bads.push(bad("to", "bad.changed"));
    } else if row["on"] == true && to.is_some_and(|id| !taken.insert(id)) {
        bads.push(bad("to", "bad.same_row"));
    }
    let list = was.map(|w| changed(&after, w)).unwrap_or_default();
    let group = if was.is_none() { "new" } else if closes || !list.is_empty() { "changed" } else { "same" };
    let own = if closes { 0 } else { after.worth() };
    let gain = (after.kind == Kind::Invest && !closes).then(|| sums::gain(&after.vals, &after.cur, rates).ok()).flatten();
    let before = was.map(|w| json!({ "boxes": w.boxes(&ctx.lang), "own": w.worth(), "name": w.name, "place": w.place }));
    let list = if closes { vec![after.vals.mode.map_or("amount", |m| if m == Mode::Units { "qty" } else { "value" })] } else { list };
    let calc = json!({ "group": group, "before": before, "changed": list, "own": own, "base": rates.base(own, &after.cur), "gain": gain.as_ref().map(sums::gain_json),
        "closes": closes, "bad": why(&bads), "fx_missing": rates.get(&after.cur).is_none() });
    Row { calc, bads, after }
}

/// `told`, where a failed trade brings its own reason.
fn why(bads: &[Bad]) -> Value {
    let mut v = told(bads);
    for b in bads.iter().filter(|b| b.1.is_empty()) {
        v[b.0] = json!({ "key": b.2["key"], "vars": b.2["vars"] });
    }
    v
}

fn rows(preview: &Value) -> Vec<&Value> {
    preview["rows"].as_array().into_iter().flatten().collect()
}

fn work_out_all(ctx: &Ctx, book: &Book, rates: &Rates, preview: &Value) -> Vec<(String, bool, Row)> {
    let mut taken = HashSet::new();
    rows(preview).into_iter().map(|r| (s(r, "id"), r["on"] == true, work_out(ctx, book, rates, r, &mut taken))).collect()
}

/// What saving would do: the net worth before and after, and each row's own numbers.
pub fn calc(ctx: &Ctx, book: &Book, preview: &Value) -> Value {
    let (rates, _) = rates_of(ctx, book, preview);
    let all = work_out_all(ctx, book, &rates, preview);
    let mut after: BTreeMap<i64, Item> = book.items.iter().map(|i| (i.id, i.clone())).collect();
    let mut new = vec![];
    for (_, _, r) in all.iter().filter(|x| x.1 && x.2.bads.is_empty()) {
        if r.after.id > 0 {
            after.insert(r.after.id, r.after.clone());
        } else {
            new.push(r.after.clone());
        }
    }
    let to = sums::of_items(after.values().chain(&new), &rates).net();
    let from = (!book.items.is_empty()).then(|| book.sums().net());
    let rows: Map<String, Value> = all.into_iter().map(|(id, _, r)| (id, r.calc)).collect();
    json!({ "net": { "from": from, "to": to }, "rows": rows })
}

/// Puts the numbers of `calc` on a preview.
pub fn with_calc(ctx: &Ctx, book: &Book, mut preview: Value) -> Value {
    let mut c = calc(ctx, book, &preview);
    for r in preview["rows"].as_array_mut().into_iter().flatten() {
        r["calc"] = c["rows"][s(r, "id")].take();
    }
    preview["net"] = c["net"].take();
    preview
}

/// Makes a row again for the item the person chose, or for a new one.
pub fn move_row(ctx: &Ctx, book: &Book, args: &Value) -> Rpc {
    let mut preview = args["preview"].clone();
    let id = s(args, "row");
    let rows = preview["rows"].as_array_mut().ok_or_else(|| user("error.failed"))?;
    let row = rows.iter_mut().find(|r| r["id"] == id).ok_or_else(|| user("error.failed"))?;
    let mut reading = Reading::read(&row["read"]).ok_or_else(|| user("error.failed"))?;
    let kind = Kind::read(&s(row, "kind")).unwrap_or(reading.kind);
    reading.turn(kind, &s(row, "currency"));
    let to = args["to"].as_i64();
    if let Some(id) = to {
        book.item(id).filter(|i| i.open()).ok_or_else(|| user("error.gone"))?;
        book.item(id).filter(|i| i.kind == reading.kind && i.cur == reading.cur).ok_or_else(|| user("error.failed"))?;
    }
    reading.marks.retain(|m| !["mark.same_item", "mark.was_closed"].iter().any(|k| m["key"] == *k));
    let mut made = merge::row(&id, &Slot { reading, to, lines: vec![] }, book, &ctx.lang, ctx.today, row["source"].clone());
    (made["on"], made["existing"]) = (row["on"].clone(), row["existing"].clone());
    *row = made.clone();
    let c = calc(ctx, book, &preview);
    made["calc"] = c["rows"][&id].clone();
    Ok(json!({ "row": made, "net": c["net"], "rows": c["rows"] }))
}

/// Saves every chosen row or none.
pub fn save(ctx: &Ctx, c: &Connection, preview: &Value) -> Rpc {
    let book = Book::read(c, &ctx.lang)?;
    let (rates, wrong_rates) = rates_of(ctx, &book, preview);
    let all: Vec<_> = work_out_all(ctx, &book, &rates, preview).into_iter().filter(|x| x.1).collect();
    if all.is_empty() {
        return Err(user("error.nothing"));
    }
    let mut wrong: Map<String, Value> = all.iter().filter(|x| !x.2.bads.is_empty()).map(|(id, _, r)| (id.clone(), why(&r.bads))).collect();
    wrong.extend(wrong_rates.into_iter().map(|(cur, key)| (cur, told(&[bad("fx", key)]))));
    if !wrong.is_empty() {
        return Ok(json!({ "wrong": wrong }));
    }
    let was = undo::before(c, ctx.today)?;
    let text = db::setting(c, "draft")?["text"].clone();
    let sample = preview["sample"] == true;
    records::keep_base(c, &rates.base)?;
    let mut ids = vec![];
    for (_, _, r) in &all {
        let mut item = r.after.clone();
        item.sample |= sample && item.id == 0;
        if !item.sample {
            offer(c, item.id == 0)?;
        }
        ids.push(items::put(c, &item)?);
    }
    for (cur, d) in rates.of.iter().filter(|(cur, d)| book.rates.of.get(*cur) != Some(d)) {
        records::put_rate(c, cur, Some(*d), ctx.today, sample)?;
    }
    if sample {
        db::put_setting(c, "sample_tried", &json!(true))?;
    }
    db::put_setting(c, "draft", &Value::Null)?;
    records::now(c, &ctx.lang, ctx.today)?;
    db::touch(c)?;
    let undo = undo::keep(c, was, json!({ "text": text.as_str().unwrap_or_default(), "preview": preview }))?;
    let trade = rows(preview).iter().any(|r| r["on"] == true && r["op"] == "trade");
    Ok(json!({ "n": ids.len(), "ids": ids, "undo": undo, "compare": records::count(c)? > 1, "trade": trade }))
}

/// Asks once whether the sample may go, when the first thing of the person's own is saved next to it.
pub fn offer(c: &Connection, new: bool) -> Out<()> {
    if new && db::setting(c, "sample_offer")?.is_null() && db::count(c, "SELECT count(*) FROM items WHERE sample = 1", [])? > 0 {
        db::put_setting(c, "sample_offer", &json!("on"))?;
    }
    Ok(())
}
