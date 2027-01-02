//! Exchange rates of a day, asked for once and kept. Nothing here holds storage while the network answers.
use crate::app::App;
use crate::db;
use crate::rpc::{Out, Rpc, user};
use crate::{dates, money, web};
use rusqlite::Connection;
use serde_json::{Value, json};

/// The rate and the day it is of.
pub fn kept(c: &Connection, currency: &str, base: &str, date: &str) -> Out<Option<(String, String)>> {
    if currency == base {
        return Ok(Some(("1".into(), date.into())));
    }
    let found: Option<String> = db::one(c, "SELECT rate FROM rates WHERE currency = ?1 AND base = ?2 AND date = ?3", (currency, base, date), |r| r.get(0))?;
    Ok(found.map(|t| t.split_once('@').map_or((t.clone(), date.to_string()), |(rate, day)| (rate.into(), day.into()))))
}

pub fn of_day(app: &App, currency: &str, date: &str) -> Out<Option<(String, String)>> {
    let (base, today, known) = app.read(|a| {
        let base = db::setting(a.c, "base_currency")?.as_str().unwrap_or("KRW").to_string();
        let known = kept(a.c, currency, &base, date)?;
        Ok((base, a.today.clone(), known))
    })?;
    if known.is_some() || money::digits(currency).is_none() || dates::parse(date).is_none() {
        return Ok(known);
    }
    if cfg!(test) {
        return Ok(None);
    }
    let ask = if date > today.as_str() { &today } else { date };
    let Some((rate, day)) = web::rate(currency, &base, ask).and_then(|(r, day)| Some((money::rate_text(&r)?, day))) else { return Ok(None) };
    // The rate of today and of days to come is not final yet.
    if date < today.as_str() {
        let c = app.db()?;
        c.execute("INSERT OR REPLACE INTO rates (currency, base, date, rate) VALUES (?1, ?2, ?3, ?4)", (currency, &base, date, format!("{rate}@{day}")))?;
    }
    Ok(Some((rate, day)))
}

/// Rates for many days at once, for work that is about to write.
pub fn of_days(app: &App, pairs: impl IntoIterator<Item = (String, String)>) -> Out<std::collections::HashMap<(String, String), String>> {
    let mut out = std::collections::HashMap::new();
    let mut missed = 0;
    for pair in pairs {
        if out.contains_key(&pair) || missed >= 3 {
            continue;
        }
        match of_day(app, &pair.0, &pair.1)? {
            Some((rate, _)) => {
                out.insert(pair, rate);
            }
            None => missed += 1,
        }
    }
    Ok(out)
}

pub fn get(app: &App, args: &Value) -> Rpc {
    let currency = args["currency"].as_str().unwrap_or_default().to_uppercase();
    money::digits(&currency).ok_or_else(|| user("error.bad_currency"))?;
    let date = args["date"].as_str().unwrap_or_default();
    dates::parse(date).ok_or_else(|| user("error.bad_date"))?;
    Ok(match of_day(app, &currency, date)? {
        Some((rate, day)) => json!({ "rate": rate, "date": day }),
        None => json!({ "rate": null, "date": date }),
    })
}
