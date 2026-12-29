//! What the items were on a day. The newest record is always what the items are now.
use crate::dec;
use crate::items::{self, Item, Vals};
use crate::money::{self, CURRENCIES};
use crate::rpc::{Out, user};
use crate::sums::{self, Rates, Sums};
use crate::{day, db};
use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub struct Record {
    pub date: NaiveDate,
    pub rates: Rates,
    pub vals: BTreeMap<i64, Vals>,
}

/// Everything there is: what the screen, the tools and the previews work from.
pub struct Book {
    pub items: Vec<Item>,
    pub rates: Rates,
    /// The day each rate was written.
    pub rates_on: BTreeMap<String, String>,
}

impl Book {
    pub fn read(c: &Connection, lang: &str) -> Out<Book> {
        let mut rates = Rates { base: base(c, lang)?, of: BTreeMap::new() };
        let mut rates_on = BTreeMap::new();
        for (cur, value, on) in db::all(c, "SELECT currency, value, set_on FROM rates", [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))? {
            if let Some(d) = dec::read(&value) {
                rates.of.insert(cur.clone(), d);
                rates_on.insert(cur, on);
            }
        }
        Ok(Book { items: items::all(c)?, rates, rates_on })
    }

    pub fn item(&self, id: i64) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }

    pub fn open(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|i| i.open())
    }

    pub fn sums(&self) -> Sums {
        sums::of_items(&self.items, &self.rates)
    }

    pub fn sums_of(&self, r: &Record) -> Sums {
        let known = r.vals.iter().filter_map(|(id, v)| self.item(*id).map(|i| (i.kind, i.cur.as_str(), v)));
        sums::of_vals(known, &r.rates)
    }
}

// ---------- the base currency and rates ----------

pub fn base(c: &Connection, lang: &str) -> Out<String> {
    let kept = db::setting(c, "currency")?;
    Ok(kept.as_str().filter(|x| CURRENCIES.contains(x)).unwrap_or_else(|| money::of_lang(lang)).into())
}

/// The first item or rate fixes the base currency: the app's language may change later.
pub fn keep_base(c: &Connection, base: &str) -> Out<()> {
    Ok(db::put_setting(c, "currency", &json!(base))?)
}

pub fn set_base(c: &Connection, cur: &str) -> Out<()> {
    if !CURRENCIES.contains(&cur) {
        return Err(user("bad.currency"));
    }
    if items::count(c)? > 0 {
        return Err(user("error.currency_fixed"));
    }
    c.execute("DELETE FROM rates", [])?;
    keep_base(c, cur)?;
    Ok(db::touch(c)?)
}

pub const RATE_PLACES: u32 = 6;

/// A rate a person typed. An empty text is no rate.
pub fn read_rate(text: &str, base: &str, lang: &str) -> Result<Option<dec::Dec>, &'static str> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    let d = money::typed(text, lang).filter(|x| x.1.is_none_or(|u| u == base)).map(|x| dec::round(x.0, RATE_PLACES));
    d.filter(|d| *d > dec::Dec::ZERO && *d <= dec::Dec::from(1_000_000)).map(Some).ok_or("bad.fx")
}

pub fn put_rate(c: &Connection, cur: &str, value: Option<dec::Dec>, today: NaiveDate, sample: bool) -> Out<()> {
    match value {
        Some(d) => c.execute(
            "INSERT INTO rates (currency, value, set_on, sample) VALUES (?1, ?2, ?3, ?4) ON CONFLICT (currency) DO UPDATE SET value = excluded.value, set_on = excluded.set_on, sample = min(sample, excluded.sample)",
            (cur, d.to_string(), day::write(today), sample),
        )?,
        None => c.execute("DELETE FROM rates WHERE currency = ?1", [cur])?,
    };
    Ok(())
}

// ---------- records ----------

/// Oldest first.
pub fn all(c: &Connection, base: &str) -> Out<Vec<Record>> {
    let mut out: Vec<Record> = db::all(c, "SELECT date, rates FROM records ORDER BY date", [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .into_iter()
        .filter_map(|(date, rates)| Some(Record { date: day::read(&date)?, rates: Rates::read(base, &serde_json::from_str(&rates).unwrap_or_default()), vals: BTreeMap::new() }))
        .collect();
    for (date, id, vals) in db::all(c, "SELECT * FROM record_items", [], |r| Ok((r.get::<_, String>("date")?, r.get::<_, i64>("item_id")?, items::vals_of(r)?)))? {
        if let Some(r) = day::read(&date).and_then(|d| out.binary_search_by_key(&d, |r| r.date).ok()).map(|n| &mut out[n]) {
            r.vals.insert(id, vals);
        }
    }
    Ok(out)
}

pub fn count(c: &Connection) -> Out<i64> {
    Ok(db::count(c, "SELECT count(*) FROM records", [])?)
}

/// The day a change is written under. A clock that went back must not leave a newer record that is no longer so.
pub fn day_of(c: &Connection, today: NaiveDate) -> Out<NaiveDate> {
    let last: Option<String> = db::one(c, "SELECT max(date) FROM records", [], |r| r.get(0))?.flatten();
    Ok(last.and_then(|d| day::read(&d)).map_or(today, |d| d.max(today)))
}

pub fn write(c: &Connection, date: NaiveDate, rates: &Value, of: &[(i64, &Vals)]) -> Out<()> {
    let date = day::write(date);
    c.execute("DELETE FROM records WHERE date = ?1", [&date])?;
    c.execute("DELETE FROM record_items WHERE date = ?1", [&date])?;
    c.execute("INSERT INTO records (date, rates) VALUES (?1, ?2)", (&date, rates.to_string()))?;
    for (id, v) in of {
        c.execute(
            "INSERT INTO record_items (date, item_id, mode, amount, qty, avg, price, cost, value) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            (&date, id, v.mode.map(|m| m.id()), v.amount, dec::text(v.qty), dec::text(v.avg), dec::text(v.price), v.cost, v.value),
        )?;
    }
    Ok(())
}

/// Writes down what the items are now, under today.
pub fn now(c: &Connection, lang: &str, today: NaiveDate) -> Out<()> {
    if items::count(c)? == 0 {
        c.execute_batch("DELETE FROM record_items; DELETE FROM records; DELETE FROM looks;")?;
        return Ok(());
    }
    let book = Book::read(c, lang)?;
    let open: Vec<(i64, &Vals)> = book.open().map(|i| (i.id, &i.vals)).collect();
    write(c, day_of(c, today)?, &book.rates.json(), &open)
}

/// Takes items out of everything, as if they had never been written. Records left with nothing go too.
pub fn forget(c: &Connection, ids: &[i64], lang: &str, today: NaiveDate) -> Out<usize> {
    let mut dates: Vec<String> = vec![];
    let mut n = 0;
    for id in ids {
        dates.extend(db::all(c, "SELECT date FROM record_items WHERE item_id = ?1", [id], |r| r.get::<_, String>(0))?);
        c.execute("DELETE FROM record_items WHERE item_id = ?1", [id])?;
        n += c.execute("DELETE FROM items WHERE id = ?1", [id])?;
    }
    for date in &dates {
        c.execute("DELETE FROM records WHERE date = ?1 AND NOT EXISTS (SELECT 1 FROM record_items WHERE date = ?1)", [date])?;
    }
    if items::count(c)? == 0 || count(c)? == 0 || dates.contains(&day::write(today)) {
        now(c, lang, today)?;
    }
    drop_looks(c)?;
    Ok(n)
}

pub fn drop_looks(c: &Connection) -> Out<()> {
    c.execute("DELETE FROM looks WHERE a NOT IN (SELECT date FROM records) OR b NOT IN (SELECT date FROM records)", [])?;
    Ok(())
}

/// Removes one record. The newest one is what the items are now, so it stays.
pub fn delete(c: &Connection, date: &str) -> Out<()> {
    let last: Option<String> = db::one(c, "SELECT max(date) FROM records", [], |r| r.get(0))?.flatten();
    if last.as_deref() == Some(date) {
        return Err(user("error.last_record"));
    }
    c.execute("DELETE FROM record_items WHERE date = ?1", [date])?;
    if c.execute("DELETE FROM records WHERE date = ?1", [date])? == 0 {
        return Err(user("error.gone"));
    }
    drop_looks(c)?;
    Ok(db::touch(c)?)
}

pub fn shown(book: &Book, records: &[Record]) -> Vec<Value> {
    let one = |r: &Record| {
        let s = book.sums_of(r);
        json!({ "date": day::write(r.date), "net": s.net(), "assets": s.assets, "loans": s.loans, "gain": s.gain() })
    };
    records.iter().map(one).collect()
}
