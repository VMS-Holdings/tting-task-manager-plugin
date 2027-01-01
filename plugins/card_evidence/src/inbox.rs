//! Which card use a proof belongs to, by what stands on it.
use crate::book::{Book, Card, File};
use crate::{cards, dates, rules};
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

/// How well a proof fits a card use. The amount has to be the same, before or after refunds.
fn fit(f: &File, card: &Card) -> Option<&'static str> {
    let amount = f.amount?;
    if (amount != card.amount && amount != card.left)
        || (!f.currency.is_empty() && f.currency != card.currency)
    {
        return None;
    }
    if !f.approval.is_empty() && f.approval == card.approval {
        return Some("sure");
    }
    let days = (dates::day(f.day.as_deref()?)? - dates::day(&card.day)?)
        .num_days()
        .abs();
    (days <= 1 && rules::similar(&rules::shop(&f.shop), &card.shop_key)).then_some("near")
}

/// The card uses with an amount, so that each proof looks only at a few.
struct ByAmount<'a>(HashMap<i64, Vec<&'a Card>>);

impl<'a> ByAmount<'a> {
    fn new(book: &'a Book) -> Self {
        let mut out: HashMap<i64, Vec<&Card>> = HashMap::new();
        for card in book
            .cards
            .iter()
            .filter(|c| c.place == "list" && !c.is_refund() && !c.locked())
        {
            out.entry(card.amount).or_default().push(card);
            if card.left != card.amount {
                out.entry(card.left).or_default().push(card);
            }
        }
        ByAmount(out)
    }

    /// The best ones, all of them equally good.
    fn of(&self, f: &File) -> (&'static str, Vec<&'a Card>) {
        let near: Vec<(&str, &Card)> = f
            .amount
            .and_then(|a| self.0.get(&a))
            .into_iter()
            .flatten()
            .filter_map(|c| Some((fit(f, c)?, *c)))
            .collect();
        let sure: Vec<&Card> = near
            .iter()
            .filter(|(how, _)| *how == "sure")
            .map(|(_, c)| *c)
            .collect();
        let (how, best) = if sure.is_empty() {
            ("near", near.into_iter().map(|(_, c)| c).collect())
        } else {
            ("sure", sure)
        };
        match best.len() {
            0 => ("none", best),
            1 => (how, best),
            _ => ("many", best),
        }
    }
}

fn unlinked(book: &Book) -> Vec<&File> {
    let mut out: Vec<&File> = book.files.values().filter(|f| f.cards.is_empty()).collect();
    out.sort_by_key(|f| f.id);
    out
}

pub fn sure(book: &Book) -> Vec<(i64, i64)> {
    let by = ByAmount::new(book);
    unlinked(book)
        .into_iter()
        .filter_map(|f| {
            Some(by.of(f))
                .filter(|(how, _)| *how == "sure")
                .map(|(_, c)| (f.id, c[0].id))
        })
        .collect()
}

pub fn list(book: &Book) -> Value {
    let by = ByAmount::new(book);
    let files: Vec<Value> = unlinked(book)
        .into_iter()
        .map(|f| {
            let (how, offers) = by.of(f);
            let mut out = cards::file(book, f);
            out["match"] = json!(how);
            out["offers"] = offers.iter().map(|c| offer(f, c)).collect();
            out
        })
        .collect();
    json!({ "files": files })
}

fn offer(f: &File, card: &Card) -> Value {
    // What the proof does not say is neither the same nor different.
    let compared = [
        (
            "shop",
            !f.shop.is_empty(),
            rules::shop(&f.shop) == card.shop_key,
        ),
        ("day", f.day.is_some(), f.day.as_ref() == Some(&card.day)),
        (
            "amount",
            f.amount.is_some(),
            f.amount == Some(card.amount) || f.amount == Some(card.left),
        ),
        (
            "approval",
            !f.approval.is_empty(),
            f.approval == card.approval,
        ),
    ];
    let names = |same: bool| {
        compared
            .iter()
            .filter(|(_, told, is)| *told && *is == same)
            .map(|(n, ..)| *n)
            .collect::<Vec<_>>()
    };
    json!({ "id": card.id, "day": card.day, "time": card.time, "shop": card.shop, "amount": card.amount, "left": card.left, "currency": card.currency, "approval": card.approval, "same": names(true), "differs": names(false) })
}
