//! What more money would do. Nothing here is saved: each figure is the tax worked out again with made-up spending in December.
use crate::calc::{self, Calc, Names, calc};
use crate::claims::{gain, someone, with};
use crate::model::*;
use crate::{who, y2026 as y};
use chrono::NaiveDate;
use serde_json::{Value, json};

const FIELDS: [(&str, Option<Cat>); 8] = [
    ("pension_saving", Some(Cat::PensionSaving)),
    ("irp", Some(Cat::Irp)),
    ("housing_sub", Some(Cat::HousingSub)),
    ("hometown", Some(Cat::Hometown)),
    ("card_debit", Some(Cat::CardDebit)),
    ("card_credit", Some(Cat::CardCredit)),
    ("rent", Some(Cat::Rent)),
    ("person", None),
];

/// Rent already paid belongs to a month with a job. The rest is still to be spent, in December.
fn extra(d: &Data, cat: Cat, amount: i64) -> Rec<Spend> {
    let month = if cat == Cat::Rent { (1..=12).rev().find(|m| who::worked(d) & 1 << m != 0).unwrap_or(12) } else { 12 };
    Rec { id: i64::MAX - 1, v: 1, sample: false, body: Spend { category: cat, amount, from: month, to: month, ..Spend::default() } }
}

fn put(d: &Data, cat: Cat, amount: i64) -> Data {
    with(d, |x| x.spends.push(extra(d, cat, amount)))
}

pub fn saves(d: &Data, cat: Cat, amount: i64) -> i64 {
    if amount > 0 { gain(d, &put(d, cat, amount)) } else { 0 }
}

/// Why more of this would not count.
pub fn off(d: &Data, c: &Calc, cat: Cat) -> Option<Note> {
    let (_, notes) = who::counts(d, &extra(d, cat, y::MAN).body, c.earned(), &Names::new());
    notes.into_iter().next().or_else(|| (room(d, cat) == Some(0)).then(|| note("why.saving_limit", json!({}))))
}

/// What still fits under the yearly limit.
pub fn room(d: &Data, cat: Cat) -> Option<i64> {
    let e = calc::earned(d);
    let none = Names::new();
    let sum = |cat: Cat| d.spends.iter().filter(|s| s.body.category == cat).map(|s| who::counts(d, &s.body, e, &none).0).sum::<i64>();
    let saving = sum(Cat::PensionSaving).min(y::PENSION_SAVING_TOP);
    let pension = y::PENSION_TOP - saving - sum(Cat::Irp);
    Some(match cat {
        Cat::PensionSaving => pension.min(y::PENSION_SAVING_TOP - saving),
        Cat::Irp => pension,
        Cat::HousingSub => y::HOUSING_SUB_TOP - sum(cat),
        Cat::Hometown => y::HOMETOWN_TOP - sum(cat),
        Cat::Rent => y::RENT_TOP - sum(cat),
        _ => return None,
    }
    .max(0))
}

/// The least that brings as much as filling the limit, in 10,000 won. A hometown gift stops where nearly all of it comes back:
/// above that the person gives more than the tax falls.
pub fn need(d: &Data, cat: Cat) -> Option<i64> {
    let room = room(d, cat)?;
    let room = if cat == Cat::Hometown { (y::HOMETOWN_FULL - (y::HOMETOWN_TOP - room)).max(0) } else { room };
    let best = saves(d, cat, room);
    if best == 0 || cat == Cat::Rent {
        return None;
    }
    let (mut low, mut high) = (0, room);
    while low + 1 < high {
        let mid = (low + high) / 2;
        if saves(d, cat, mid) >= best { high = mid } else { low = mid }
    }
    Some(((high + y::MAN - 1) / y::MAN * y::MAN).min(room))
}

/// The amounts of `add` that make sense, in the order of the screen.
pub fn wanted(add: &Value) -> Vec<(&'static str, Option<Cat>, i64)> {
    FIELDS.iter().filter_map(|(key, cat)| Some((*key, *cat, add[*key].as_i64().filter(|n| (1..=TOP).contains(n))?))).collect()
}

pub fn run(d: &Data, add: &Value, _today: NaiveDate) -> Value {
    let c = calc(d);
    let person = || with(d, |x| x.family.push(someone()));
    let fields: Vec<Value> = FIELDS
        .iter()
        .map(|(key, cat)| {
            let amount = add[*key].as_i64().unwrap_or(0).clamp(0, TOP);
            match cat {
                Some(cat) => {
                    let off = off(d, &c, *cat);
                    let need = if off.is_none() { need(d, *cat) } else { None };
                    json!({ "key": key, "off": off, "room": room(d, *cat), "need": need, "gain": saves(d, *cat, amount), "category": true })
                }
                None => {
                    let off = (!calc::has_income(d)).then(|| note("why.no_income", json!({})));
                    json!({ "key": key, "off": off, "room": null, "need": null, "gain": if amount > 0 { gain(d, &person()) } else { 0 }, "category": false })
                }
            }
        })
        .collect();
    let mut after = d.clone();
    for (_, cat, amount) in wanted(add) {
        match cat {
            Some(cat) => after.spends.push(extra(d, cat, amount)),
            None => after.family.push(someone()),
        }
    }
    json!({ "before": calc::short(d), "after": calc::short(&after), "more": gain(d, &after), "fields": fields })
}
