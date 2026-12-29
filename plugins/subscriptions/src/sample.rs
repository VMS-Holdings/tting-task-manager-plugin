//! A made-up statement to try the finding with, and made-up subscriptions to look around. Amounts are in won.
use crate::amount::Money;
use crate::cycle::{Cycle, Days, Unit};
use crate::rpc::{Out, user};
use crate::subs::{self, Sub};
use crate::text::Texts;
use crate::{db, review};
use chrono::{Datelike, Duration, NaiveDate};
use rusqlite::Connection;

struct Made {
    key: &'static str,
    amount: i64,
    was: Option<i64>,
    /// Days from today to the next payment.
    next: i64,
    every: i64,
    unit: Unit,
    category: &'static str,
    trial: bool,
    usage: Option<&'static str>,
}

const fn made(key: &'static str, amount: i64, next: i64, category: &'static str) -> Made {
    Made { key, amount, was: None, next, every: 1, unit: Unit::Month, category, trial: false, usage: None }
}

/// The six paid by card come first: they are the lines of the statement.
const MADE: [Made; 11] = [
    Made { usage: Some("rarely"), ..made("gym", 55_000, 3, "fitness") },
    Made { was: Some(13_500), usage: Some("often"), ..made("movie", 17_000, 6, "video") },
    made("music", 8_900, 9, "music"),
    Made { usage: Some("sometimes"), ..made("play", 10_900, 14, "video") },
    made("cloud", 2_900, 18, "storage"),
    made("phone", 48_000, 27, "telecom"),
    Made { trial: true, ..made("english", 14_900, 5, "learning") },
    Made { unit: Unit::Year, ..made("drive", 49_000, 20, "storage") },
    Made { every: 3, ..made("water", 60_000, 11, "home") },
    Made { unit: Unit::Week, ..made("news", 2_500, 4, "reading") },
    made("art", 23_000, -55, "work"),
];
const BY_CARD: usize = 6;
const ART_CANCELLED: i64 = -70;

/// Text key, days before today, won.
const ONCE: [(&str, i64, i64); 8] = [
    ("mart", 48, 29_900),
    ("mart", 20, 41_700),
    ("mart", 3, 38_200),
    ("coffee", 60, 4_500),
    ("coffee", 33, 4_500),
    ("coffee", 26, 4_500),
    ("coffee", 9, 4_500),
    ("taxi", 12, 12_800),
];

/// The statement of the last three months, with two lines of mail under it.
pub fn text(money: &Money, texts: &Texts, today: NaiveDate) -> String {
    let t = |key: &str, vars: &[(&str, String)]| texts.t(&money.lang, &format!("sample.{key}"), vars);
    let mut lines: Vec<(NaiveDate, &str, i64)> = ONCE.iter().map(|(key, ago, won)| (today - Duration::days(*ago), *key, *won)).collect();
    for m in &MADE[..BY_CARD] {
        let anchor = today + Duration::days(m.next);
        let days = Days { anchor, day: anchor.day(), cycle: Cycle { every: m.every, unit: m.unit } };
        for back in 1..=3 {
            let won = if back == 3 { m.was.unwrap_or(m.amount) } else { m.amount };
            lines.extend(days.nth(-back).map(|d| (d, m.key, won)));
        }
    }
    lines.sort_by_key(|x| x.0);
    let day_first = ["es", "fr", "pt-BR"].contains(&money.lang.as_str());
    let line = |(date, key, won): &(NaiveDate, &str, i64)| {
        let shown = money.show(money.of_won(*won));
        let amount = shown.trim_end_matches(|c: char| !c.is_ascii_digit());
        format!("{} {} {amount}", date.format(if day_first { "%d/%m" } else { "%m/%d" }), t(&format!("{key}_line"), &[]))
    };
    let mut out: Vec<String> = lines.iter().map(line).collect();
    out.push(t("total_line", &[("amount", money.show(money.of_won(231_700)))]));
    for m in MADE.iter().filter(|m| ["english", "drive"].contains(&m.key)) {
        let d = today + Duration::days(m.next);
        let day = t("day", &[("m", d.month().to_string()), ("d", d.day().to_string())]);
        out.push(t(&format!("{}_line", m.key), &[("day", day), ("amount", money.show(money.of_won(m.amount)))]));
    }
    out.join("\n")
}

/// Whether a pasted text is the sample as it was given.
pub fn is(text: &str, sample: &str) -> bool {
    text.lines().map(str::trim).filter(|l| !l.is_empty()).eq(sample.lines())
}

/// Fills in the made-up subscriptions. Only an empty list takes them.
pub fn load(c: &Connection, money: &Money, texts: &Texts, today: NaiveDate) -> Out<Vec<i64>> {
    if db::count(c, "SELECT count(*) FROM subs", [])? > 0 {
        return Err(user("error.not_empty"));
    }
    let sub = |m: &Made| {
        let anchor = today + Duration::days(m.next);
        let gone = m.key == "art";
        Sub {
            id: 0,
            name: texts.t(&money.lang, &format!("sample.{}", m.key), &[]),
            note: String::new(),
            category: m.category,
            amount: money.of_won(m.amount),
            currency: subs::pick(&crate::amount::CURRENCIES, &money.cur).unwrap_or("USD"),
            cycle: Cycle { every: m.every, unit: m.unit },
            anchor: Some(anchor),
            day: m.unit.by_month().then_some(anchor.day()),
            trial: m.trial,
            autorenew: true,
            status: if gone { "cancelled" } else { "active" },
            kept_on: None,
            to_cancel_on: None,
            cancelled_on: gone.then(|| today + Duration::days(ART_CANCELLED)),
            usage: m.usage,
            was_amount: m.was.map(|n| money.of_won(n)),
            url: String::new(),
            remind: 7,
            sample: true,
        }
    };
    subs::add(c, money, &MADE.iter().map(sub).collect::<Vec<_>>(), &subs::batch())
}

/// Removes only what the sample put in and the person did not change.
pub fn clear(c: &Connection) -> Out<usize> {
    let n = c.execute("DELETE FROM subs WHERE sample = 1", [])?;
    review::forget(c)?;
    db::bump(c)?;
    Ok(n)
}
