//! Names of public holidays, from a public source that is asked once for each year and country.
use crate::app::{App, Cx};
use crate::db::{all, one, put_setting, setting};
use crate::dates;
use crate::rpc::{Out, s};
use chrono::{Datelike, Local, NaiveDate, Utc};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(not(test))]
use std::time::Duration;

const HOUR: i64 = 3_600_000;
const DAY: i64 = 24 * HOUR;
static BUSY: AtomicBool = AtomicBool::new(false);

fn code(v: &Value) -> Option<String> {
    v.as_str().filter(|c| c.len() == 2 && c.bytes().all(|b| b.is_ascii_alphabetic())).map(str::to_uppercase)
}

/// The country the settings show, which is empty when no holidays are wanted.
fn country(c: &rusqlite::Connection, lang: &str) -> rusqlite::Result<Option<String>> {
    Ok(code(&json!(crate::settings::country_in(c, lang)?)))
}

/// `null` days: it could not be read, and is asked for again an hour later.
fn missing(c: &rusqlite::Connection, country: &str, year: i32, now: i64) -> rusqlite::Result<bool> {
    let row: Option<(String, i64)> = one(c, "SELECT days, at FROM holidays WHERE country = ?1 AND year = ?2", (country, year), |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(row.is_none_or(|(days, at)| days == "null" && (now - at).abs() >= HOUR))
}

/// The ones that are kept. What is not is fetched behind the screen, which reads again when it came.
pub fn between(x: &Cx, from: NaiveDate, to: NaiveDate) -> Out<Vec<Value>> {
    let years: Vec<i32> = (from.year()..=to.year()).collect();
    let mut out = vec![];
    if let Some(country) = country(x.c, &x.env.lang)? {
        for days in all(x.c, "SELECT days FROM holidays WHERE country = ?1 AND year BETWEEN ?2 AND ?3 ORDER BY year", (&country, from.year(), to.year()), |r| r.get::<_, String>(0))? {
            let days: Vec<Value> = serde_json::from_str(&days).unwrap_or_default();
            out.extend(days.into_iter().filter(|d| dates::parse(&s(d, "date")).is_some_and(|d| (from..=to).contains(&d))));
        }
    }
    fetch(x.app, years);
    Ok(out)
}

/// This year's, and next year's once it is near.
pub fn keep(app: &Arc<App>) {
    let today = Local::now().date_naive();
    fetch(app, (today.year()..=today.year() + i32::from(today.month() == 12)).collect());
}

fn fetch(app: &Arc<App>, years: Vec<i32>) {
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        if let Err(e) = bring(&app, &years, Utc::now().timestamp_millis(), get) {
            eprintln!("holidays: {}", e.1);
        }
        BUSY.store(false, Ordering::Release);
    });
}

type Get = fn(&str, i32) -> Result<Vec<Value>, String>;

fn bring(app: &Arc<App>, years: &[i32], now: i64, get: Get) -> Out<()> {
    let c = app.db()?;
    let asked = setting(&c, "country_asked")?.as_i64().unwrap_or(0);
    if code(&setting(&c, "country_app")?).is_none() && !setting(&c, "country")?.is_string() && (now - asked).abs() >= DAY {
        put_setting(&c, "country_asked", &json!(now))?;
        put_setting(&c, "country_app", &json!(app.host.country()))?;
    }
    let Some(country) = country(&c, &app.env().lang)? else { return Ok(()) };
    for year in years {
        if !missing(&c, &country, *year, now)? {
            continue;
        }
        let days = get(&country, *year).inspect_err(|e| eprintln!("holidays: {e}")).ok();
        let some = days.as_ref().is_some_and(|d| !d.is_empty());
        let put = |c: &rusqlite::Connection| {
            c.execute(
                "INSERT INTO holidays (country, year, days, at) VALUES (?1, ?2, ?3, ?4) ON CONFLICT (country, year) DO UPDATE SET days = excluded.days, at = excluded.at",
                (&country, year, json!(days).to_string(), now),
            )
        };
        if some {
            app.write(|x| Ok(json!(put(x.c)?)))?;
        } else {
            put(&c)?;
        }
    }
    Ok(())
}

/// Whole-country holidays, by their local names.
fn read(v: &Value) -> Vec<Value> {
    let rows = v.as_array().map(Vec::as_slice).unwrap_or_default();
    let public = |d: &&Value| d["global"] != false && d["types"].as_array().is_none_or(|t| t.iter().any(|t| t == "Public"));
    let found: BTreeSet<(String, String)> = rows.iter().filter(public).map(|d| (s(d, "date"), s(d, "localName"))).filter(|(date, name)| dates::parse(date).is_some() && !name.is_empty()).collect();
    found.into_iter().map(|(date, name)| json!({ "date": date, "name": name })).collect()
}

#[cfg(not(test))]
fn get(country: &str, year: i32) -> Result<Vec<Value>, String> {
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(10)).build();
    match agent.get(&format!("https://date.nager.at/api/v3/PublicHolidays/{year}/{country}")).call() {
        // 204 and 404: a country it knows nothing of.
        Ok(r) if r.status() == 204 => Ok(vec![]),
        Err(ureq::Error::Status(404, _)) => Ok(vec![]),
        Ok(r) => {
            let text = r.into_string().map_err(|e| e.to_string())?;
            serde_json::from_str(&text).map(|v| read(&v)).map_err(|e| e.to_string())
        }
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
fn get(_: &str, _: i32) -> Result<Vec<Value>, String> {
    Err("no network in tests".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kr(country: &str, year: i32) -> Result<Vec<Value>, String> {
        assert_eq!((country, year), ("KR", 2027));
        Ok(read(&json!([
            { "date": "2027-02-06", "localName": "설날", "global": true, "types": ["Public"] },
            { "date": "2027-01-01", "localName": "새해", "global": true, "types": ["Public"] },
            { "date": "2027-01-01", "localName": "새해", "global": true, "types": ["Public"] },
            { "date": "2027-03-02", "localName": "한 곳만", "global": false, "types": ["Public"] },
            { "date": "2027-03-03", "localName": "은행만", "global": true, "types": ["Bank"] },
            { "date": "나쁜 값", "localName": "x" },
        ])))
    }
    fn fails(_: &str, _: i32) -> Result<Vec<Value>, String> {
        Err("offline".into())
    }
    fn never(_: &str, _: i32) -> Result<Vec<Value>, String> {
        panic!("asked twice")
    }

    #[test]
    fn keeps_each_year_once_and_tries_again_a_day_later() {
        let app = App::test("ko");
        let c = app.db().unwrap();
        put_setting(&c, "country", &json!("kr")).unwrap();
        bring(&app, &[2027], 10 * DAY, fails).unwrap();
        let rev = crate::db::rev(&c).unwrap();
        bring(&app, &[2027], 10 * DAY + 5, never).unwrap();
        bring(&app, &[2027], 11 * DAY, kr).unwrap();
        assert!(crate::db::rev(&c).unwrap() > rev);
        bring(&app, &[2027], 99 * DAY, never).unwrap();
        let days = app.read(|x| Ok(json!(between(x, dates::parse("2026-12-27").unwrap(), dates::parse("2027-02-06").unwrap())?))).unwrap();
        assert_eq!(days, json!([{ "date": "2027-01-01", "name": "새해" }, { "date": "2027-02-06", "name": "설날" }]));
    }

    #[test]
    fn goes_by_the_language_until_the_app_knows_the_country() {
        fn jp(country: &str, _: i32) -> Result<Vec<Value>, String> {
            assert_eq!(country, "JP");
            Ok(vec![json!({ "date": "2027-01-01", "name": "元日" })])
        }
        let app = App::test("ja");
        bring(&app, &[2027], 10 * DAY, jp).unwrap();
        *crate::rpc::lock(&app.host.stand_in) = Some(Arc::new(|_: &Value| Ok(json!({ "country": "KR" }))));
        bring(&app, &[2027], 10 * DAY + 5, never).unwrap();
        bring(&app, &[2027], 11 * DAY, kr).unwrap();
        put_setting(&app.db().unwrap(), "country", &json!("")).unwrap();
        bring(&app, &[2028], 20 * DAY, never).unwrap();
        assert!(app.read(|x| Ok(json!(between(x, dates::parse("2027-01-01").unwrap(), dates::parse("2027-12-31").unwrap())?))).unwrap().as_array().unwrap().is_empty());
    }
}
