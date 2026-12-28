//! Two made-up months, so a first look is not an empty page.
use crate::amount::Money;
use crate::ledger::{self, Entry};
use crate::rpc::Out;
use crate::text::Texts;
use crate::{day, db};
use chrono::{Datelike, Duration, NaiveDate};
use rusqlite::Connection;

type Line = (&'static str, i64, &'static str, &'static str);

/// Day, then text key, won, category and method. Income categories are income.
const LAST: [(i64, Line); 20] = [
    (1, ("salary", 2_800_000, "salary", "bank")),
    (1, ("rent", 550_000, "home", "bank")),
    (2, ("lunch", 9_000, "food", "card")),
    (3, ("market", 38_500, "grocery", "card")),
    (4, ("cafe", 4_500, "food", "card")),
    (5, ("phone", 55_000, "home", "card")),
    (6, ("transit", 62_000, "transport", "card")),
    (8, ("chicken", 16_900, "food", "card")),
    (9, ("exhibition", 15_000, "culture", "card")),
    (11, ("market", 41_200, "grocery", "card")),
    (12, ("cafe", 4_500, "food", "card")),
    (14, ("tshirt", 27_000, "shopping", "card")),
    (15, ("lunch", 12_000, "food", "card")),
    (17, ("clinic", 18_000, "health", "card")),
    (19, ("dinner", 22_000, "food", "card")),
    (20, ("secondhand", 80_000, "side", "bank")),
    (21, ("market", 35_600, "grocery", "card")),
    (23, ("taxi", 9_800, "transport", "card")),
    (25, ("internet", 17_000, "home", "card")),
    (27, ("lunch", 11_000, "food", "card")),
];

const NOW: [Line; 24] = [
    ("salary", 2_800_000, "salary", "bank"),
    ("rent", 550_000, "home", "bank"),
    ("chicken", 18_900, "food", "card"),
    ("cafe", 4_500, "food", "card"),
    ("market", 42_300, "grocery", "card"),
    ("phone", 55_000, "home", "card"),
    ("tteokbokki", 21_500, "food", "card"),
    ("taxi", 12_800, "transport", "card"),
    ("cafe", 4_500, "food", "card"),
    ("lunch", 11_000, "food", "card"),
    ("gloves", 39_000, "shopping", "card"),
    ("pizza", 24_000, "food", "card"),
    ("cafe", 4_500, "food", "card"),
    ("movie", 15_000, "culture", "card"),
    ("market", 36_700, "grocery", "card"),
    ("pharmacy", 9_500, "health", "cash"),
    ("jokbal", 28_000, "food", "card"),
    ("transit", 62_000, "transport", "card"),
    ("wedding", 50_000, "social", "cash"),
    ("cafe", 4_500, "food", "card"),
    ("dinner", 33_000, "food", "card"),
    ("dinner_back", -11_000, "food", "bank"),
    ("internet", 17_000, "home", "card"),
    ("lunch", 13_000, "food", "card"),
];

const BUDGETS: [(&str, i64); 4] = [("total", 1_100_000), ("food", 130_000), ("grocery", 120_000), ("transport", 80_000)];

pub fn count(c: &Connection) -> Out<(i64, i64)> {
    Ok((db::count(c, "SELECT count(*) FROM entries WHERE sample = 1", [])?, db::count(c, "SELECT count(*) FROM budgets WHERE sample = 1", [])?))
}

/// Adds the sample unless some of it is there. The month so far is filled evenly, so it is not empty early in a month.
pub fn load(c: &Connection, money: &Money, texts: &Texts, today: NaiveDate) -> Out<bool> {
    if count(c)? != (0, 0) {
        return Ok(false);
    }
    let entry = |date: NaiveDate, (key, won, category, method): Line| Entry {
        id: 0,
        kind: if ["salary", "side"].contains(&category) { "income" } else { "expense" }.into(),
        date: day::write(date),
        time: None,
        amount: money.of_won(won),
        category: category.into(),
        method: Some(method.into()),
        memo: texts.t(&money.lang, &format!("sample.{key}"), &[]),
        sample: true,
    };
    let first = today.with_day(1).unwrap_or(today);
    let (before, _) = day::month_before(first);
    let (gone, days) = (today.day() as i64, day::last_of(today).day() as i64);
    let n = ((NOW.len() as f64 * gone as f64 / days as f64).round() as i64).max(8);
    let mut entries: Vec<Entry> = LAST.iter().map(|(d, l)| entry(before + Duration::days(d - 1), *l)).collect();
    entries.extend(NOW.iter().zip(0..n).map(|(l, i)| entry(first + Duration::days(i * gone / n), *l)));
    ledger::add(c, money, &entries, &ledger::batch())?;
    let there = ledger::budgets(c)?;
    for (target, won) in BUDGETS.iter().filter(|(t, _)| !there.iter().any(|b| b.target == *t)) {
        ledger::set_budget(c, money, target, Some(money.of_won(*won)), true)?;
    }
    Ok(true)
}

/// Removes only what the sample put in and the person did not change.
pub fn clear(c: &Connection) -> Out<()> {
    c.execute_batch("DELETE FROM entries WHERE sample = 1; DELETE FROM budgets WHERE sample = 1; DELETE FROM looks;")?;
    Ok(db::bump(c)?)
}
