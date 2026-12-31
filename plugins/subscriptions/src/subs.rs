//! The subscriptions: what one holds, how it is read and kept, and what they come to together.
use crate::amount::{self, CURRENCIES, Money, TOP};
use crate::cycle::{Cycle, Days, Unit, a_month, round};
use crate::finder::{self, Have};
use crate::rpc::{Out, opt, s, user};
use crate::{cats, day, db};
use chrono::{Datelike, Duration, NaiveDate};
use rusqlite::{Connection, Row, params};
use serde_json::{Value, json};
use std::collections::HashSet;

pub const STATUSES: [&str; 3] = ["active", "to_cancel", "cancelled"];
pub const USAGES: [&str; 3] = ["often", "sometimes", "rarely"];
pub const REMINDS: [i64; 6] = [0, 1, 3, 7, 14, 30];
/// What a person can decide.
pub const DECISIONS: [&str; 4] = ["keep", "to_cancel", "cancelled", "active"];
pub const NAME: usize = 40;
pub const NOTE: usize = 200;
pub const URL: usize = 1000;
/// Of one unit of another currency.
const TOP_RATE: i64 = 1_000_000_000;

/// The box to correct, and the locale key of the reason.
#[derive(Debug, PartialEq)]
pub struct Bad(pub &'static str, pub &'static str);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Sub {
    pub id: i64,
    pub name: String,
    pub note: String,
    pub category: &'static str,
    pub amount: i64,
    pub currency: &'static str,
    pub cycle: Cycle,
    pub anchor: Option<NaiveDate>,
    pub day: Option<u32>,
    /// As it was saved: `on_trial` tells whether it still is one.
    pub trial: bool,
    pub autorenew: bool,
    pub status: &'static str,
    pub kept_on: Option<NaiveDate>,
    pub to_cancel_on: Option<NaiveDate>,
    pub cancelled_on: Option<NaiveDate>,
    pub usage: Option<&'static str>,
    pub was_amount: Option<i64>,
    pub url: String,
    pub remind: i64,
    pub sample: bool,
}

pub fn pick(of: &[&'static str], v: &str) -> Option<&'static str> {
    of.iter().copied().find(|x| *x == v)
}

impl Sub {
    pub fn days(&self) -> Option<Days> {
        let anchor = self.anchor?;
        Some(Days { anchor, day: self.day.unwrap_or(anchor.day()), cycle: self.cycle })
    }

    /// The next payment, or the day it ends.
    pub fn next(&self, today: NaiveDate) -> Option<NaiveDate> {
        if self.autorenew { self.days()?.next(today) } else { self.anchor }
    }

    pub fn on_trial(&self, today: NaiveDate) -> bool {
        self.trial && self.anchor.is_some_and(|a| today < a)
    }

    pub fn ended(&self, today: NaiveDate) -> bool {
        !self.autorenew && self.anchor.is_some_and(|a| a < today)
    }

    /// Money goes on going out, now or after the trial.
    pub fn goes_on(&self) -> bool {
        self.autorenew && self.status != "cancelled"
    }

    pub fn counts(&self, today: NaiveDate) -> bool {
        self.goes_on() && !self.on_trial(today)
    }

    pub fn payments(&self, from: NaiveDate, to: NaiveDate) -> Vec<NaiveDate> {
        self.days().filter(|_| self.goes_on()).map(|d| d.between(from, to, false)).unwrap_or_default()
    }

    /// How many payments fell after `day`, until today.
    fn payments_since(&self, day: Option<NaiveDate>, today: NaiveDate) -> usize {
        match (self.days(), day) {
            (Some(d), Some(day)) if self.autorenew => d.between(day + Duration::days(1), today, !self.trial).len(),
            _ => 0,
        }
    }

    pub fn decide(&mut self, to: &str, today: NaiveDate) {
        match to {
            "to_cancel" => {
                if self.status != "to_cancel" {
                    self.to_cancel_on = Some(today);
                }
                self.cancelled_on = None;
                self.status = "to_cancel";
            }
            "cancelled" => {
                if self.status != "cancelled" {
                    self.cancelled_on = Some(today);
                }
                self.status = "cancelled";
            }
            _ => {
                if to == "keep" {
                    self.kept_on = Some(today);
                }
                (self.to_cancel_on, self.cancelled_on, self.status) = (None, None, "active");
            }
        }
    }

    /// Everything a person writes in the panel, apart from the decision and how much they use it.
    fn written(&self) -> impl PartialEq + '_ {
        (
            (&self.name, &self.note, self.category, self.amount, self.currency, self.cycle),
            (self.anchor, self.day, self.trial, self.autorenew, &self.url, self.remind),
        )
    }
}

// ---------- reading what a person sent ----------

fn clip(text: &str, most: usize) -> String {
    let one_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    one_line.chars().take(most).collect::<String>().trim_end().to_string()
}

/// A day that may lie beyond the years a person writes about: a payment every 99 years comes round after 2100.
fn date(v: &str) -> Option<NaiveDate> {
    let d = NaiveDate::parse_from_str(v, "%Y-%m-%d").ok()?;
    (v.len() == 10 && (2000..2300).contains(&d.year())).then_some(d)
}

fn read_amount(v: &Value, money: &Money) -> Result<i64, &'static str> {
    let text = v.as_str().unwrap_or_default();
    let (found, about) = match v.as_f64() {
        Some(n) => (money.minor(n), n),
        None => (money.typed(text), amount::scan(text, &money.lang).amounts.first().map_or(0.0, |a| a.value)),
    };
    match found {
        Some(n) if n > 0 => Ok(n),
        _ if about * 10f64.powi(money.places() as i32) > TOP as f64 => Err("bad.amount_top"),
        _ => Err("bad.amount"),
    }
}

/// The amount of an item in the smallest unit of its own currency.
pub fn amount_of(v: &Value, base: &Money) -> Option<i64> {
    let cur = pick(&CURRENCIES, &opt(v, "currency").unwrap_or_else(|| base.cur.clone()))?;
    read_amount(&v["amount"], &Money { cur: cur.into(), lang: base.lang.clone() }).ok()
}

/// The site an address leads to. Nothing that could make it look like another one.
pub fn site(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    if !["http", "https"].contains(&scheme.to_lowercase().as_str()) || url.contains(|c: char| c.is_whitespace() || c.is_control() || c == '\\') {
        return None;
    }
    let place = rest.split(['/', '?', '#']).next()?;
    let (name, port) = place.split_once(':').unwrap_or((place, "80"));
    let named = name.contains('.') && name.split('.').all(|p| !p.is_empty()) && name.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '.');
    (named && port.parse::<u16>().is_ok()).then(|| name.to_lowercase())
}

/// Sets where the payments are counted from. A day left as it was shown keeps the anchor and the day of the month it had.
fn count_from(sub: &mut Sub, date: Option<NaiveDate>, day: Option<u32>, was: Option<&Sub>, today: NaiveDate) {
    let Some(date) = date else {
        (sub.anchor, sub.day) = (None, None);
        return;
    };
    let shown = was.filter(|w| w.next(today) == Some(date));
    if let Some(w) = shown.filter(|w| w.cycle == sub.cycle && w.autorenew == sub.autorenew && w.on_trial(today) == sub.trial) {
        (sub.anchor, sub.day, sub.trial) = (w.anchor, w.day, w.trial);
        return;
    }
    let last = day::last_of(date).day();
    let day = day.filter(|d| (1..=31).contains(d) && (*d).min(last) == date.day()).or(shown.and_then(|w| w.day)).unwrap_or(date.day());
    sub.day = sub.cycle.unit.by_month().then_some(day);
    sub.anchor = if sub.autorenew { Days { anchor: date, day, cycle: sub.cycle }.next(today) } else { Some(date) };
}

/// Reads a subscription as the screen sends it. `was` is the one it changes.
pub fn read(v: &Value, base: &Money, today: NaiveDate, was: Option<&Sub>) -> Result<Sub, Vec<Bad>> {
    let mut bad = vec![];
    let name = clip(&s(v, "name"), NAME);
    if name.is_empty() {
        bad.push(Bad("name", "bad.name"));
    }
    let category = opt(v, "category").map_or(Some("other"), |id| cats::known(&id)).unwrap_or_else(|| {
        bad.push(Bad("category", "bad.category"));
        "other"
    });
    let currency = pick(&CURRENCIES, &opt(v, "currency").unwrap_or_else(|| base.cur.clone())).unwrap_or_else(|| {
        bad.push(Bad("currency", "bad.currency"));
        CURRENCIES[0]
    });
    let amount = read_amount(&v["amount"], &Money { cur: currency.into(), lang: base.lang.clone() }).unwrap_or_else(|key| {
        bad.push(Bad("amount", key));
        0
    });
    let every = match &v["every"] {
        Value::Null => Some(1),
        Value::String(t) => t.trim().parse().ok(),
        n => n.as_i64(),
    };
    let unit = opt(v, "unit").map_or(Some(Unit::Month), |u| Unit::read(&u));
    let cycle = match (every.filter(|n| (1..=99).contains(n)), unit) {
        (Some(every), Some(unit)) => Cycle { every, unit },
        _ => {
            bad.push(Bad("every", "bad.cycle"));
            Cycle { every: 1, unit: Unit::Month }
        }
    };
    let (trial, autorenew) = (v["trial"] == true, v["autorenew"] != false);
    let given = opt(v, "date").map(|d| date(&d));
    let wrong = match given {
        Some(None) => Some("bad.date"),
        None if trial => Some("bad.trial_date"),
        None if !autorenew => Some("bad.end_date"),
        Some(Some(d)) if trial && d <= today => Some("bad.trial_past"),
        _ => None,
    };
    bad.extend(wrong.map(|key| Bad("date", key)));
    let url = s(v, "url");
    if !url.is_empty() && (url.chars().count() > URL || site(&url).is_none()) {
        bad.push(Bad("url", "bad.url"));
    }
    if !bad.is_empty() {
        return Err(bad);
    }
    let mut sub = Sub {
        id: 0,
        name,
        note: clip(&s(v, "note"), NOTE),
        category,
        amount,
        currency,
        cycle,
        anchor: None,
        day: None,
        trial,
        autorenew,
        status: "active",
        kept_on: None,
        to_cancel_on: None,
        cancelled_on: None,
        usage: pick(&USAGES, &s(v, "usage")),
        was_amount: v["was_amount"].as_i64().filter(|n| (1..=TOP).contains(n) && *n != amount),
        url,
        remind: v["remind"].as_i64().or_else(|| s(v, "remind").parse().ok()).filter(|n| REMINDS.contains(n)).unwrap_or(7),
        sample: false,
    };
    count_from(&mut sub, given.flatten(), v["day"].as_u64().and_then(|d| u32::try_from(d).ok()), was, today);
    if let Some(w) = was {
        (sub.id, sub.status, sub.kept_on, sub.to_cancel_on, sub.cancelled_on) = (w.id, w.status, w.kept_on, w.to_cancel_on, w.cancelled_on);
        sub.was_amount = w.was_amount.filter(|_| (w.amount, w.currency) == (sub.amount, sub.currency));
        sub.sample = w.sample && w.written() == sub.written();
    }
    Ok(sub)
}

/// The kept one with what the pasted text says: the amount, the cycle and the days. The rest stays the person's.
fn replaced(was: &Sub, new: &Sub, row: &Value, today: NaiveDate, sample: bool) -> Sub {
    let mut sub = Sub { amount: new.amount, cycle: new.cycle, sample: was.sample && sample, ..was.clone() };
    if new.was_amount.is_some() || new.amount != was.amount {
        sub.was_amount = new.was_amount;
    }
    // What the day means depends on `trial` and `autorenew`, so they come with it.
    let (date, day) = match opt(row, "date").and_then(|d| date(&d)) {
        Some(d) => {
            (sub.trial, sub.autorenew) = (row["trial"] == true, new.autorenew);
            (Some(d), row["day"].as_u64().and_then(|d| u32::try_from(d).ok()))
        }
        None => {
            sub.trial = was.on_trial(today);
            (was.next(today), None)
        }
    };
    count_from(&mut sub, date, day, Some(was), today);
    if sub.status == "cancelled" {
        sub.decide("active", today);
    }
    sub
}

// ---------- keeping ----------

const COLUMNS: &str = "id, name, note, category, amount, currency, every, unit, anchor, anchor_day, trial, autorenew, status, kept_on, to_cancel_on, cancelled_on, usage, was_amount, url, remind, sample";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Sub> {
    let text = |i: usize| r.get::<_, Option<String>>(i).map(Option::unwrap_or_default);
    let day = |i: usize| text(i).map(|t| date(&t));
    Ok(Sub {
        id: r.get(0)?,
        name: r.get(1)?,
        note: r.get(2)?,
        category: cats::known(&text(3)?).unwrap_or("other"),
        amount: r.get(4)?,
        currency: pick(&CURRENCIES, &text(5)?).unwrap_or(CURRENCIES[0]),
        cycle: Cycle { every: r.get(6)?, unit: Unit::read(&text(7)?).unwrap_or(Unit::Month) },
        anchor: day(8)?,
        day: r.get(9)?,
        trial: r.get(10)?,
        autorenew: r.get(11)?,
        status: pick(&STATUSES, &text(12)?).unwrap_or("active"),
        kept_on: day(13)?,
        to_cancel_on: day(14)?,
        cancelled_on: day(15)?,
        usage: pick(&USAGES, &text(16)?),
        was_amount: r.get(17)?,
        url: r.get(18)?,
        remind: r.get(19)?,
        sample: r.get(20)?,
    })
}

pub fn all(c: &Connection) -> Out<Vec<Sub>> {
    Ok(db::all(c, &format!("SELECT {COLUMNS} FROM subs ORDER BY id"), [], from_row)?)
}

pub fn get(c: &Connection, id: i64) -> Out<Option<Sub>> {
    Ok(db::one(c, &format!("SELECT {COLUMNS} FROM subs WHERE id = ?1"), [id], from_row)?)
}

/// Adds it, or writes over the one with its id. `batch` is kept from the first time.
pub fn put(c: &Connection, sub: &Sub, batch: &str) -> Out<()> {
    let day = |d: Option<NaiveDate>| d.map(day::write);
    c.prepare_cached(&format!(
        "INSERT INTO subs ({COLUMNS}, batch, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?23)
         ON CONFLICT (id) DO UPDATE SET name = excluded.name, note = excluded.note, category = excluded.category, amount = excluded.amount, currency = excluded.currency,
           every = excluded.every, unit = excluded.unit, anchor = excluded.anchor, anchor_day = excluded.anchor_day, trial = excluded.trial, autorenew = excluded.autorenew,
           status = excluded.status, kept_on = excluded.kept_on, to_cancel_on = excluded.to_cancel_on, cancelled_on = excluded.cancelled_on, usage = excluded.usage,
           was_amount = excluded.was_amount, url = excluded.url, remind = excluded.remind, sample = excluded.sample, updated_at = excluded.updated_at"
    ))?
    .execute(params![
        sub.id,
        sub.name,
        sub.note,
        sub.category,
        sub.amount,
        sub.currency,
        sub.cycle.every,
        sub.cycle.unit.name(),
        day(sub.anchor),
        sub.day,
        sub.trial,
        sub.autorenew,
        sub.status,
        day(sub.kept_on),
        day(sub.to_cancel_on),
        day(sub.cancelled_on),
        sub.usage,
        sub.was_amount,
        sub.url,
        sub.remind,
        sub.sample,
        batch,
        day::now_ms(),
    ])?;
    Ok(())
}

pub fn batch() -> String {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    format!("{:x}-{:x}-{:x}", day::now_ms(), std::process::id(), SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
}

/// Adds new ones and gives their ids. An id is never used again: a kept review speaks of subscriptions by id.
pub fn add(c: &Connection, money: &Money, subs: &[Sub], batch: &str) -> Out<Vec<i64>> {
    let there = db::count(c, "SELECT coalesce(max(id), 0) FROM subs", [])?;
    let mut last = db::setting(c, "last_id")?.as_i64().unwrap_or(0).max(there);
    let mut ids = vec![];
    for sub in subs {
        last += 1;
        put(c, &Sub { id: last, ..sub.clone() }, batch)?;
        ids.push(last);
    }
    db::put_setting(c, "last_id", &json!(last))?;
    keep_currency(c, money)?;
    db::bump(c)?;
    Ok(ids)
}

pub fn delete(c: &Connection, ids: &[i64]) -> Out<usize> {
    let mut n = 0;
    for id in ids {
        n += c.execute("DELETE FROM subs WHERE id = ?1", [id])?;
    }
    db::bump(c)?;
    Ok(n)
}

/// What one press of save did. Kept in memory only: it holds the pasted text.
pub struct Saved {
    pub batch: String,
    pub ids: Vec<i64>,
    /// The kept ones as they were.
    before: Vec<Sub>,
    after: Vec<Sub>,
    pub draft: Option<Value>,
}

pub enum Save {
    Done(Saved),
    Wrong(Vec<Value>),
}

pub fn told(bad: &[Bad]) -> Vec<Value> {
    bad.iter().map(|Bad(field, key)| json!({ "field": field, "key": key })).collect()
}

/// Saves every row or none. A row with `there` changes that one, as long as it still has the row's name and currency.
pub fn save(c: &Connection, book: &Book, rows: &[Value], sample: bool) -> Out<Save> {
    let mut new = vec![];
    let mut wrong = vec![];
    for (n, v) in rows.iter().enumerate() {
        match read(v, &book.money, book.today, None) {
            Ok(sub) => new.push(Sub { sample, ..sub }),
            Err(bad) => wrong.push(json!({ "row": n, "bad": told(&bad) })),
        }
    }
    if !wrong.is_empty() {
        return Ok(Save::Wrong(wrong));
    }
    let batch = batch();
    let mut done = Saved { batch, ids: vec![], before: vec![], after: vec![], draft: None };
    for (sub, v) in new.iter().zip(rows) {
        let there = book.subs.iter().find(|w| v["there"]["id"] == w.id && !done.ids.contains(&w.id));
        let there = there.filter(|w| w.currency == sub.currency && finder::same(&w.name) == finder::same(&sub.name));
        let sub = match there {
            Some(was) => {
                let sub = replaced(was, sub, v, book.today, sample);
                put(c, &sub, "")?;
                done.before.push(was.clone());
                sub
            }
            None => Sub { id: add(c, &book.money, std::slice::from_ref(sub), &done.batch)?[0], ..sub.clone() },
        };
        done.ids.push(sub.id);
        done.after.push(sub);
    }
    db::bump(c)?;
    Ok(Save::Done(done))
}

/// Takes one save back. Refused once any of it changed.
pub fn undo(c: &Connection, saved: &Saved) -> Out<()> {
    for sub in &saved.after {
        if get(c, sub.id)?.as_ref() != Some(sub) {
            return Err(user("error.too_far"));
        }
    }
    let new: Vec<i64> = saved.ids.iter().copied().filter(|id| !saved.before.iter().any(|b| b.id == *id)).collect();
    delete(c, &new)?;
    for was in &saved.before {
        put(c, was, "")?;
    }
    Ok(())
}

fn found(c: &Connection, ids: &[i64]) -> Out<Vec<Sub>> {
    ids.iter().map(|id| get(c, *id)?.ok_or_else(|| user("error.gone"))).collect()
}

/// `before` for `undecide`, and the ones it decided on.
pub fn decide(c: &Connection, ids: &[i64], to: &str, today: NaiveDate) -> Out<(Value, Vec<Sub>)> {
    let to = pick(&DECISIONS, to).ok_or_else(|| user("error.failed"))?;
    let mut subs = found(c, ids)?;
    let day = |d: Option<NaiveDate>| d.map(day::write);
    let before = subs
        .iter()
        .map(|x| json!({ "id": x.id, "status": x.status, "kept_on": day(x.kept_on), "to_cancel_on": day(x.to_cancel_on), "cancelled_on": day(x.cancelled_on) }))
        .collect();
    for sub in &mut subs {
        sub.decide(to, today);
        put(c, sub, "")?;
    }
    db::bump(c)?;
    Ok((before, subs))
}

pub fn undecide(c: &Connection, before: &Value) -> Out<()> {
    for v in before.as_array().into_iter().flatten() {
        let (Some(mut sub), Some(status)) = (get(c, v["id"].as_i64().unwrap_or(0))?, pick(&STATUSES, &s(v, "status"))) else { continue };
        let day = |k: &str| date(&s(v, k));
        (sub.status, sub.kept_on, sub.to_cancel_on, sub.cancelled_on) = (status, day("kept_on"), day("to_cancel_on"), day("cancelled_on"));
        put(c, &sub, "")?;
    }
    Ok(db::bump(c)?)
}

/// Changes one. `status` and `cancelled_on` come from the panel beside the item.
pub fn update(c: &Connection, money: &Money, today: NaiveDate, args: &Value) -> Out<Result<(Sub, Sub), Vec<Bad>>> {
    let was = get(c, args["id"].as_i64().unwrap_or(0))?.ok_or_else(|| user("error.gone"))?;
    let status = opt(args, "status").map(|x| pick(&STATUSES, &x).ok_or_else(|| user("error.failed"))).transpose()?.unwrap_or(was.status);
    let cancelled_on = opt(args, "cancelled_on").filter(|_| status == "cancelled").map(|d| date(&d).filter(|d| *d <= today));
    let read = read(&args["item"], money, today, Some(&was));
    let mut sub = match (read, cancelled_on) {
        (Ok(sub), None | Some(Some(_))) => sub,
        (read, day) => {
            let mut bad = read.err().unwrap_or_default();
            bad.extend((day == Some(None)).then_some(Bad("cancelled_on", "bad.cancelled_on")));
            return Ok(Err(bad));
        }
    };
    if status != was.status {
        sub.decide(status, today);
    }
    if let Some(day) = cancelled_on.flatten() {
        sub.cancelled_on = Some(day);
    }
    put(c, &sub, "")?;
    db::bump(c)?;
    Ok(Ok((was, sub)))
}

pub fn set_usage(c: &Connection, id: i64, usage: Option<&'static str>) -> Out<()> {
    let mut sub = found(c, &[id])?.remove(0);
    sub.usage = usage;
    put(c, &sub, "")?;
    Ok(db::bump(c)?)
}

// ---------- the main currency and the rates ----------

pub fn currency(c: &Connection, lang: &str) -> Out<&'static str> {
    Ok(db::setting(c, "currency")?.as_str().and_then(|x| pick(&CURRENCIES, x)).unwrap_or(amount::of_lang(lang)))
}

/// From the first subscription on, another language of the app does not change the currency.
fn keep_currency(c: &Connection, money: &Money) -> Out<()> {
    if db::setting(c, "currency")?.is_null() {
        db::put_setting(c, "currency", &json!(money.cur))?;
    }
    Ok(())
}

pub fn set_currency(c: &Connection, money: &Money, to: &str) -> Out<()> {
    let to = pick(&CURRENCIES, to).ok_or_else(|| user("bad.currency"))?;
    if to != money.cur {
        c.execute("DELETE FROM rates", [])?;
    }
    db::put_setting(c, "currency", &json!(to))?;
    Ok(db::bump(c)?)
}

/// `1,400`, `0.000725`, in the notation of the language, as millionths.
pub fn read_rate(v: &Value, lang: &str) -> Option<i64> {
    let (text, lang) = match v {
        Value::Number(n) => (n.as_f64().map(|n| format!("{n}"))?, "en"),
        _ => (v.as_str()?.trim().to_string(), lang),
    };
    let commas = ["es", "fr", "pt-BR"].contains(&lang);
    let digits = |x: &str| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit());
    let ungroup = |x: &str| {
        let parts: Vec<&str> = x.split(|c: char| if commas { c == '.' || c.is_whitespace() } else { c == ',' }).collect();
        let grouped = parts.len() > 1 && (1..=3).contains(&parts[0].len()) && !parts[0].starts_with('0') && parts[1..].iter().all(|p| p.len() == 3);
        ((parts.len() == 1 || grouped) && parts.iter().all(|p| digits(p))).then(|| parts.concat())
    };
    let (whole, part) = text.split_once(if commas { ',' } else { '.' }).unwrap_or((&text, "0"));
    let (whole, part) = match ungroup(whole) {
        Some(w) => (w, part),
        None if commas && part == "0" => text.split_once('.').filter(|(w, _)| digits(w)).map(|(w, p)| (w.to_string(), p))?,
        None => return None,
    };
    if !digits(part) || part.len() > 6 || whole.len() > 10 {
        return None;
    }
    let micro = whole.parse::<i64>().ok()? * 1_000_000 + format!("{part:0<6}").parse::<i64>().ok()?;
    (1..=TOP_RATE * 1_000_000).contains(&micro).then_some(micro)
}

/// As a person writes it, without separators between thousands.
pub fn rate_text(micro: i64, lang: &str) -> String {
    let point = if ["es", "fr", "pt-BR"].contains(&lang) { ',' } else { '.' };
    let text = format!("{}{point}{:06}", micro / 1_000_000, micro % 1_000_000);
    text.trim_end_matches('0').trim_end_matches(point).to_string()
}

pub fn set_rate(c: &Connection, money: &Money, currency: &str, micro: Option<i64>) -> Out<()> {
    match micro {
        Some(n) => c.execute("INSERT INTO rates (currency, micro) VALUES (?1, ?2) ON CONFLICT (currency) DO UPDATE SET micro = excluded.micro", (currency, n))?,
        None => c.execute("DELETE FROM rates WHERE currency = ?1", [currency])?,
    };
    keep_currency(c, money)?;
    Ok(db::bump(c)?)
}

// ---------- all of them together ----------

/// Everything the numbers are made of. Sums are kept unrounded and as floats, so that no amount can overflow them.
pub struct Book {
    pub subs: Vec<Sub>,
    pub rates: Vec<(String, i64)>,
    /// The main currency.
    pub money: Money,
    pub today: NaiveDate,
}

pub struct Payment<'a> {
    pub date: NaiveDate,
    pub sub: &'a Sub,
    /// In the main currency, when there is a rate.
    pub base: Option<f64>,
}

impl Payment<'_> {
    pub fn after_trial(&self) -> bool {
        self.sub.trial && self.sub.anchor == Some(self.date)
    }
}

pub struct Totals {
    pub month: f64,
    pub trial_month: Option<f64>,
    pub no_rate: Vec<i64>,
}

impl Book {
    pub fn read(c: &Connection, money: Money, today: NaiveDate) -> Out<Book> {
        let rates = db::all(c, "SELECT currency, micro FROM rates", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(Book { subs: all(c)?, rates, money, today })
    }

    pub fn rate(&self, currency: &str) -> Option<i64> {
        self.rates.iter().find(|(c, _)| c == currency).map(|x| x.1)
    }

    /// One payment in the smallest unit of the main currency, before rounding.
    fn base(&self, sub: &Sub) -> Option<f64> {
        if sub.currency == self.money.cur {
            return Some(sub.amount as f64);
        }
        let of = Money { cur: sub.currency.into(), lang: String::new() };
        let by = 10f64.powi(self.money.places() as i32 - of.places() as i32);
        Some(sub.amount as f64 * self.rate(sub.currency)? as f64 / 1e6 * by)
    }

    /// One payment as it is shown and added up.
    pub fn pay(&self, sub: &Sub) -> Option<f64> {
        self.base(sub).map(|b| round(b) as f64)
    }

    fn month_of(&self, sub: &Sub) -> Option<f64> {
        self.base(sub).map(|b| a_month(b, sub.cycle))
    }

    pub fn month(&self, sub: &Sub) -> Option<i64> {
        self.month_of(sub).map(round)
    }

    pub fn year(&self, sub: &Sub) -> Option<i64> {
        self.month_of(sub).map(|m| round(m * 12.0))
    }

    /// What stopping it takes off a year. One that ends by itself takes nothing off.
    fn cut(&self, sub: &Sub) -> Option<f64> {
        if sub.autorenew { self.month_of(sub).map(|m| m * 12.0) } else { Some(0.0) }
    }

    /// `None` when one of them has no rate.
    pub fn cut_of(&self, subs: &[Sub]) -> Option<i64> {
        subs.iter().map(|x| self.cut(x)).sum::<Option<f64>>().map(round)
    }

    fn cancelled(&self) -> impl Iterator<Item = &Sub> {
        self.subs.iter().filter(|x| x.status == "cancelled")
    }

    fn so_far(&self, sub: &Sub) -> Option<f64> {
        let one = if sub.autorenew { self.pay(sub)? } else { 0.0 };
        Some(one * sub.payments_since(sub.cancelled_on, self.today) as f64)
    }

    /// Off a year, and so far, by what was stopped.
    pub fn saved(&self) -> (i64, i64) {
        let sum = |f: &dyn Fn(&Sub) -> Option<f64>| round(self.cancelled().filter_map(f).sum());
        (sum(&|x| self.cut(x)), sum(&|x| self.so_far(x)))
    }

    pub fn totals(&self) -> Totals {
        let live: Vec<&Sub> = self.subs.iter().filter(|x| x.goes_on()).collect();
        let trials: Vec<f64> = live.iter().filter(|x| x.on_trial(self.today)).filter_map(|x| self.month_of(x)).collect();
        Totals {
            month: live.iter().filter(|x| x.counts(self.today)).filter_map(|x| self.month_of(x)).sum(),
            trial_month: (!trials.is_empty()).then(|| trials.iter().sum()),
            no_rate: live.iter().filter(|x| self.base(x).is_none()).map(|x| x.id).collect(),
        }
    }

    /// Category, a month, percent of all: the largest first.
    pub fn shares(&self) -> Vec<(&'static str, i64, i64)> {
        let total = self.totals().month;
        let of = |id: &str| self.subs.iter().filter(|x| x.category == id && x.counts(self.today)).filter_map(|x| self.month_of(x)).sum::<f64>();
        let mut found: Vec<(&str, f64)> = cats::ALL.iter().map(|id| (*id, of(id))).filter(|x| x.1 > 0.0).collect();
        found.sort_by(|a, b| b.1.total_cmp(&a.1));
        found.into_iter().map(|(id, m)| (id, round(m), round(m / total * 100.0))).collect()
    }

    pub fn payments(&self, from: NaiveDate, to: NaiveDate) -> Vec<Payment<'_>> {
        let of = |sub| {
            let base = self.pay(sub);
            sub.payments(from, to).into_iter().map(move |date| Payment { date, sub, base })
        };
        let mut out: Vec<Payment> = self.subs.iter().flat_map(of).collect();
        out.sort_by_key(|p| (p.date, p.sub.id));
        out
    }

    pub fn within(&self, days: i64) -> Vec<Payment<'_>> {
        self.payments(self.today, self.today + Duration::days(days))
    }

    pub fn left(&self) -> Vec<Payment<'_>> {
        self.payments(self.today, day::last_of(self.today))
    }

    /// The twelve months after this one, and the largest of them unless all are the same.
    pub fn months(&self) -> (Vec<(String, i64)>, Option<String>) {
        let mut months = vec![];
        let mut first = day::last_of(self.today) + Duration::days(1);
        for _ in 0..12 {
            let last = day::last_of(first);
            months.push((day::month_of(first), sum(&self.payments(first, last))));
            first = last + Duration::days(1);
        }
        let top = months.iter().map(|m| m.1).max().unwrap_or(0);
        let peak = months.iter().find(|m| m.1 == top).filter(|_| months.iter().any(|m| m.1 != top)).map(|m| m.0.clone());
        (months, peak)
    }

    pub fn no_date(&self) -> Vec<i64> {
        self.subs.iter().filter(|x| x.counts(self.today) && x.anchor.is_none()).map(|x| x.id).collect()
    }

    /// The next payment first, the ones without a day last.
    pub fn in_order(&self) -> Vec<&Sub> {
        let mut out: Vec<&Sub> = self.subs.iter().collect();
        out.sort_by_key(|x| (x.anchor.is_none(), x.next(self.today), x.id));
        out
    }

    pub fn have(&self) -> Vec<Have> {
        let of = |x: &Sub| Have {
            id: x.id,
            name: x.name.clone(),
            currency: x.currency.into(),
            amount: x.amount,
            cycle: x.cycle,
            next: x.next(self.today),
            cancelled: x.status == "cancelled",
        };
        self.subs.iter().map(of).collect()
    }

    pub fn sub_json(&self, x: &Sub) -> Value {
        let day = |d: Option<NaiveDate>| d.map(day::write);
        let next = x.next(self.today);
        let gone = x.status == "cancelled";
        json!({
            "id": x.id, "name": x.name, "note": x.note, "category": x.category, "fixed": cats::FIXED.contains(&x.category),
            "amount": x.amount, "currency": x.currency, "every": x.cycle.every, "unit": x.cycle.unit.name(),
            "next": day(next), "days": next.map(|d| (d - self.today).num_days()), "trial": x.on_trial(self.today), "autorenew": x.autorenew, "ended": x.ended(self.today),
            "status": x.status, "kept_on": day(x.kept_on), "to_cancel_on": day(x.to_cancel_on), "cancelled_on": day(x.cancelled_on),
            "usage": x.usage, "was_amount": x.was_amount, "url": x.url, "host": site(&x.url), "remind": x.remind, "sample": x.sample,
            "month": self.month(x), "year": self.year(x),
            "saved_year": self.cut(x).filter(|_| gone).map(round), "saved_so_far": self.so_far(x).filter(|_| gone).map(round),
            "maybe_paid": x.status == "to_cancel" && x.payments_since(x.to_cancel_on, self.today) > 0,
        })
    }

    pub fn top_json(&self) -> Value {
        let totals = self.totals();
        json!({
            "month": round(totals.month), "year": round(totals.month * 12.0), "week": count_json(&self.within(7)),
            "saved_year": self.cancelled().next().map(|_| self.saved().0), "trial_month": totals.trial_month.map(round), "no_rate": totals.no_rate.len(),
        })
    }

    /// The payments of the month asked for, or of the next thirty days.
    pub fn due_json(&self, month: Option<&str>) -> Out<Value> {
        let list = match month {
            Some(m) => {
                let (first, last) = day::month(m).ok_or_else(|| user("bad.date"))?;
                self.payments(first.max(self.today), last)
            }
            None => self.within(30),
        };
        let (months, peak) = self.months();
        let line = |p: &Payment| {
            json!({ "date": day::write(p.date), "id": p.sub.id, "name": p.sub.name, "amount": p.sub.amount, "currency": p.sub.currency,
                "base": p.base.map(round), "after_trial": p.after_trial() })
        };
        Ok(json!({
            "left": count_json(&self.left()), "months": months.iter().map(|(month, sum)| json!({ "month": month, "sum": sum })).collect::<Vec<_>>(), "peak": peak,
            "month": month, "list": list.iter().map(line).collect::<Vec<_>>(), "n": list.len(), "sum": sum(&list), "no_date": self.no_date(),
        }))
    }

    /// The other currencies in use or with a rate: the currency, its rate, whether a subscription is paid in it.
    pub fn others(&self) -> Vec<(&'static str, Option<i64>, bool)> {
        let used: HashSet<&str> = self.subs.iter().map(|x| x.currency).collect();
        let others = CURRENCIES.into_iter().filter(|c| *c != self.money.cur).map(|c| (c, self.rate(c), used.contains(c)));
        others.filter(|(_, rate, used)| *used || rate.is_some()).collect()
    }
}

pub fn sum(list: &[Payment]) -> i64 {
    round(list.iter().filter_map(|p| p.base).sum())
}

fn count_json(list: &[Payment]) -> Value {
    json!({ "n": list.len(), "sum": sum(list) })
}
