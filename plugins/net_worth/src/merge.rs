//! Which item a reading is about, and what that item becomes.
use crate::day;
use crate::dec::{self, Dec};
use crate::items::{Bad, Item, Kind, Mode, PRICE_PLACES, Vals, same};
use crate::money::places;
use crate::reading::{Reading, mark};
use crate::records::Book;
use crate::trade::{self, Side};
use chrono::NaiveDate;
use serde_json::{Value, json};

/// New values this many times larger or smaller are worth another look.
const FAR: i64 = 3;

pub struct Slot {
    pub reading: Reading,
    pub to: Option<i64>,
    pub lines: Vec<usize>,
}

fn note(r: &mut Reading, key: &str) {
    r.marks.push(json!({ "key": key, "vars": {} }));
}

/// The open item a reading is about, and whether a person should look at the choice.
fn find(book: &Book, r: &Reading, guess: Option<i64>) -> (Option<i64>, bool) {
    let (name, place) = (same(&r.name), same(&r.place));
    let alike: Vec<&Item> = book.open().filter(|i| i.kind == r.kind && i.cur == r.cur).collect();
    let named: Vec<&&Item> = alike.iter().filter(|i| !name.is_empty() && same(&i.name) == name).collect();
    if let Some(i) = named.iter().find(|i| same(&i.place) == place) {
        return (Some(i.id), false);
    }
    let loose: Vec<_> = named.iter().filter(|i| place.is_empty() || i.place.is_empty()).collect();
    match loose[..] {
        [i] => return (Some(i.id), false),
        [_, _, ..] => return (None, true),
        [] => {}
    }
    let fits = |i: &&&Item| Some(i.id) == guess && (place.is_empty() || i.place.is_empty() || same(&i.place) == place);
    alike.iter().find(fits).map_or((None, false), |i| (Some(i.id), true))
}

fn was_closed(book: &Book, r: &Reading) -> bool {
    let near = |i: &Item| r.place.is_empty() || i.place.is_empty() || same(&i.place) == same(&r.place);
    book.items.iter().any(|i| !i.open() && i.kind == r.kind && i.cur == r.cur && same(&i.name) == same(&r.name) && near(i))
}

fn join(slot: &mut Slot, r: Reading, lines: Vec<usize>) {
    slot.lines.extend(lines);
    slot.lines.dedup();
    r.check.iter().for_each(|x| mark(&mut slot.reading.check, x));
    slot.reading.marks.extend(r.marks);
    slot.reading.ops.extend(r.ops);
}

/// Ties readings to items, in the order of the text. Several changes of one item become one row.
pub fn link(book: &Book, readings: Vec<(Reading, Vec<usize>, Option<i64>)>) -> Vec<Slot> {
    let mut out: Vec<Slot> = vec![];
    for (mut r, lines, guess) in readings {
        let (mut to, look) = find(book, &r, guess);
        if look {
            note(&mut r, "mark.same_item");
        }
        let like = |s: &Slot| s.reading.kind == r.kind && s.reading.cur == r.cur && same(&s.reading.name) == same(&r.name);
        let there = out.iter().position(|s| if to.is_some() { s.to == to } else { s.to.is_none() && like(s) && same(&s.reading.place) == same(&r.place) });
        if let Some(n) = there {
            let slot = &mut out[n];
            if !r.set {
                join(slot, r, lines);
                continue;
            }
            if !slot.reading.set && to.is_some() {
                // The text ends with how it is now, whatever was bought or sold before.
                slot.reading = r;
                slot.lines.extend(lines);
                continue;
            }
            to = None;
            if !look {
                note(&mut r, "mark.same_item");
            }
        }
        if to.is_none() && was_closed(book, &r) {
            note(&mut r, "mark.was_closed");
        }
        out.push(Slot { reading: r, to, lines });
    }
    out
}

pub struct Made {
    pub vals: Vals,
    /// The values a closed item keeps.
    pub kept: Vals,
    pub closes: bool,
    pub fail: Option<Bad>,
    computed: Vec<&'static str>,
    old_avg: bool,
}

/// The values an item gets from a reading. What the text does not tell stays as it was.
pub fn apply(r: &Reading, was: Option<&Item>, lang: &str) -> Made {
    let mut made = Made { vals: was.map(|i| i.vals.clone()).unwrap_or_default(), kept: Vals::default(), closes: false, fail: None, computed: vec![], old_avg: false };
    if r.set {
        set(&mut made, r, was);
    }
    made.kept = made.vals.clone();
    let mut ops = &r.ops[..];
    if was.is_none() && !r.set {
        let Some((first, rest)) = ops.split_first() else { return made };
        made.vals = begin(r, first);
        if [Side::Sell, Side::Minus].contains(&first.side) {
            return made;
        }
        ops = rest;
    }
    match trade::run(&made.vals, r.kind, &r.cur, lang, ops) {
        Ok(done) => (made.vals, made.kept, made.closes) = (done.vals, done.kept, done.closes),
        Err(bad) => made.fail = Some(bad),
    }
    made
}

/// The first thing told of an item nobody wrote down yet.
fn begin(r: &Reading, op: &trade::Op) -> Vals {
    let minor = |d: Option<Dec>| d.and_then(|d| dec::minor(d, places(&r.cur)));
    if r.kind != Kind::Invest {
        return Vals { amount: minor(op.amount), ..Vals::default() };
    }
    if op.qty.is_none() {
        return Vals { mode: Some(Mode::Total), cost: minor(op.amount), ..Vals::default() };
    }
    let paid = op.price.or_else(|| op.amount?.checked_div(op.qty?).map(|d| dec::round(d, PRICE_PLACES)));
    Vals { mode: Some(Mode::Units), qty: op.qty, avg: paid, ..Vals::default() }
}

fn set(made: &mut Made, r: &Reading, was: Option<&Item>) {
    let p = places(&r.cur);
    let minor = |d: Option<Dec>| d.and_then(|d| dec::minor(d, p));
    let old = made.vals.clone();
    if r.kind != Kind::Invest {
        made.vals.amount = minor(r.amount).or(old.amount);
        return;
    }
    let units = r.qty.is_some() || old.mode == Some(Mode::Units);
    if !units {
        made.vals = Vals { mode: Some(Mode::Total), cost: minor(r.cost).or(old.cost), value: minor(r.value).or(old.value), ..Vals::default() };
        return;
    }
    let qty = r.qty.or(old.qty);
    let per = |whole: Option<Dec>| whole.zip(qty).and_then(|(w, q)| w.checked_div(q)).map(|d| dec::round(d, PRICE_PLACES));
    let price = r.price.or_else(|| per(r.value));
    let avg = r.avg.or_else(|| per(r.cost)).or_else(|| per(old.cost.map(|n| dec::major(n, p))));
    if r.price.is_none() && price.is_some() {
        made.computed.push("price");
    }
    if r.avg.is_none() && avg.is_some() {
        made.computed.push("avg");
    }
    made.old_avg = was.is_some() && avg.is_none() && old.avg.is_some() && qty != old.qty;
    made.vals = Vals { mode: Some(Mode::Units), qty, avg: avg.or(old.avg), price: price.or(old.price), ..Vals::default() };
}

fn boxes_of(kind: Kind, mode: Option<Mode>) -> &'static [&'static str] {
    match (kind, mode) {
        (Kind::Invest, Some(Mode::Units)) => &["name", "place", "kind", "currency", "qty", "avg", "price", "end_date"],
        (Kind::Invest, _) => &["name", "place", "kind", "currency", "cost", "value", "end_date"],
        (Kind::Other, _) => &["name", "place", "kind", "currency", "amount"],
        _ => &["name", "place", "kind", "currency", "amount", "rate", "end_date"],
    }
}

/// A row of the preview: what the person checks, corrects and saves.
pub fn row(id: &str, slot: &Slot, book: &Book, lang: &str, today: NaiveDate, source: Value) -> Value {
    let r = &slot.reading;
    let was = slot.to.and_then(|id| book.item(id)).filter(|i| i.open());
    let made = apply(r, was, lang);
    let after = Item {
        id: 0,
        kind: r.kind,
        name: was.map_or(&r.name, |i| &i.name).clone(),
        place: was.map(|i| &i.place).filter(|p| !p.is_empty()).unwrap_or(&r.place).clone(),
        memo: String::new(),
        cur: r.cur.clone(),
        vals: made.vals,
        rate: r.rate.or(was.and_then(|i| i.rate)),
        end_date: r.end_date.as_deref().and_then(day::read).or(was.and_then(|i| i.end_date)),
        checked_on: today,
        existing: false,
        closed_on: None,
        closed_value: None,
        sample: false,
    };
    let (mut check, mut marks) = (r.check.clone(), r.marks.clone());
    if made.old_avg {
        mark(&mut check, "avg");
        marks.push(json!({ "key": "mark.avg", "vars": {} }));
    }
    if let Some(was) = was.filter(|_| r.set) {
        let (old, new) = (was.worth(), after.worth());
        if old > 0 && (new >= old * FAR || new * FAR <= old) {
            let field = match after.vals.mode {
                Some(Mode::Units) if after.vals.qty != was.vals.qty => "qty",
                Some(Mode::Units) => "price",
                Some(Mode::Total) => "value",
                None => "amount",
            };
            mark(&mut check, field);
            marks.push(json!({ "key": "mark.far", "vars": {} }));
        }
    }
    let seen = boxes_of(r.kind, after.vals.mode);
    let only = |list: &[String]| list.iter().filter(|x| seen.contains(&x.as_str())).cloned().collect::<Vec<_>>();
    let mut computed = r.computed.clone();
    made.computed.iter().for_each(|x| mark(&mut computed, x));
    let mut guessed = only(&r.guessed);
    if was.is_some() {
        guessed.retain(|g| !["kind", "name", "place", "currency"].contains(&g.as_str()));
    }
    let mut read = r.json();
    read["fail"] = made.fail.as_ref().map_or(Value::Null, |b| json!({ "box": b.0, "key": b.1, "vars": b.2 }));
    let pick = !r.set && slot.to.is_none() && r.ops.first().is_some_and(|o| [Side::Sell, Side::Minus].contains(&o.side));
    json!({ "id": id, "on": true, "kind": r.kind.id(), "name": after.name, "place": after.place, "currency": r.cur, "mode": after.mode(), "boxes": after.boxes(lang), "existing": false,
        "to": was.map(|i| i.id), "pick": pick, "op": if r.set { "set" } else { "trade" }, "guessed": guessed, "computed": only(&computed), "check": only(&check), "marks": marks,
        "source": source, "read": read, "was": was.map(Item::plain) })
}
