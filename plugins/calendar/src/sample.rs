//! Made-up events and dates to look around with, placed around today.
use crate::book::{self, Event};
use crate::others::{self, Dated};
use crate::repeat::{Repeat, Unit};
use crate::rpc::Out;
use crate::text::Texts;
use crate::{day, db};
use chrono::{Datelike, NaiveDate};
use rusqlite::Connection;

/// Calendar, text, first and last day from today, times, and how often.
type Own = (&'static str, &'static str, i64, i64, Option<(i64, i64)>, Option<Unit>);

const OWN: [Own; 10] = [
    ("work", "meeting", -13, -13, Some((600, 660)), Some(Unit::Week)),
    ("work", "client", 1, 1, Some((630, 690)), None),
    ("work", "workshop", -18, -17, None, None),
    ("personal", "bank", 0, 0, Some((960, 990)), None),
    ("personal", "lunch", 1, 1, Some((720, 780)), None),
    ("personal", "yoga", -12, -12, Some((1140, 1200)), Some(Unit::Week)),
    ("personal", "dentist", 3, 3, Some((900, 960)), None),
    ("personal", "party", -6, -6, Some((1110, 1230)), None),
    ("personal", "birthday", 10, 10, None, Some(Unit::Year)),
    ("leave", "vacation", 5, 7, None, None),
];

/// Place, text, day from today, times, and an amount in won.
type Other = (&'static str, &'static str, i64, Option<i64>, Option<i64>, Option<i64>);

const DATES: [Other; 8] = [
    ("tasks", "slides", 2, None, None, None),
    ("work_notes", "quote", 1, None, None, None),
    ("work_notes", "minutes", 8, None, None, None),
    ("subscriptions", "gym", 3, None, None, Some(55_000)),
    ("subscriptions", "movies", 6, None, None, Some(17_000)),
    ("subscriptions", "music", 9, None, None, Some(8_900)),
    ("class_timetable", "report", 7, Some(1439), None, None),
    ("class_timetable", "exam", 9, Some(600), Some(720), None),
];

/// The currency of a language, and its smallest unit for ten won of the sample.
fn money(lang: &str) -> (&'static str, i64) {
    match lang {
        "ko" => ("KRW", 10),
        "ja" => ("JPY", 1),
        "zh-Hans" => ("CNY", 5),
        "es" | "fr" => ("EUR", 1),
        "pt-BR" => ("BRL", 5),
        _ => ("USD", 1),
    }
}

/// Only while the person has no event. Whether it was added.
pub fn load(c: &Connection, texts: &Texts, lang: &str, today: NaiveDate) -> Out<bool> {
    if book::count(c)? > 0 {
        return Ok(false);
    }
    let say = |key: &str| texts.t(lang, &format!("sample.{key}"), &[]);
    let lists = book::lists(c)?;
    let on = |days: i64| day::plus(today, days);
    for (kind, text, from, to, time, unit) in OWN {
        let Some(list) = lists.iter().find(|l| l.kind == kind).or(lists.first()).map(|l| l.id) else { return Ok(false) };
        let (start, end) = (on(from), on(to));
        let days = if unit == Some(Unit::Week) { vec![day::weekday(start)] } else { vec![] };
        let repeat = unit.map(|unit| Repeat { every: 1, unit, days, until: None });
        let place = if text == "client" { say("client_place") } else { String::new() };
        let e = Event { id: 0, list, title: say(text), start, end, time, place, note: String::new(), repeat, skip: vec![], prepares: None, sample: true, batch: String::new() };
        book::put(c, &e)?;
    }
    c.execute("DELETE FROM sample_dates", [])?;
    let (currency, tenth) = money(lang);
    for (source, text, days, from, to, won) in DATES {
        let time = |t: Option<i64>| t.map(day::write_time);
        c.execute(
            "INSERT INTO sample_dates (source, title, date, start_time, end_time, amount, currency) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            (source, say(text), day::write(on(days)), time(from), time(to), won.map(|n| n * tenth / 10), won.map(|_| currency)),
        )?;
    }
    Ok(true)
}

/// How many events and how many dates of other places are made up.
pub fn count(c: &Connection) -> Out<(i64, i64)> {
    Ok((db::count(c, "SELECT COUNT(*) FROM events WHERE sample = 1", [])?, db::count(c, "SELECT COUNT(*) FROM sample_dates", [])?))
}

/// What a person added, changed or set aside for a deadline stays.
pub fn clear(c: &Connection) -> Out<i64> {
    let (events, dates) = count(c)?;
    c.execute("DELETE FROM events WHERE sample = 1", [])?;
    c.execute("DELETE FROM sample_dates", [])?;
    c.execute("DELETE FROM settings WHERE key IN ('look', 'look_job')", [])?;
    Ok(events + dates)
}

/// The places that have made-up dates.
pub fn sources(c: &Connection) -> Out<Vec<String>> {
    Ok(db::all(c, "SELECT DISTINCT source FROM sample_dates", [], |r| r.get(0))?)
}

pub fn dates(c: &Connection, from: NaiveDate, to: NaiveDate) -> Out<Vec<(&'static str, Dated)>> {
    let sql = "SELECT id, source, title, date, start_time, end_time, amount, currency FROM sample_dates WHERE date BETWEEN ?1 AND ?2 ORDER BY id";
    let rows = db::all(c, sql, (day::write(from), day::write(to)), |r| {
        let time = |n: usize| Ok::<_, rusqlite::Error>(r.get::<_, Option<String>>(n)?.and_then(|t| day::read_time(&t)));
        let (Some(source), Some(date)) = (others::source(&r.get::<_, String>(1)?), day::read(&r.get::<_, String>(3)?)) else { return Ok(None) };
        let made = Dated::new(source, format!("sample:{}", r.get::<_, i64>(0)?), r.get(2)?, date, time(4)?, time(5)?);
        Ok(Some((source.id, Dated { amount: r.get(6)?, currency: r.get(7)?, ..made })))
    })?;
    Ok(rows.into_iter().flatten().collect())
}

/// A text to try, with days near today in the order the language writes them.
pub fn text(texts: &Texts, lang: &str, today: NaiveDate) -> String {
    let day_first = ["es", "fr", "pt-BR"].contains(&lang);
    let short = |n: i64| {
        let d = day::plus(today, n);
        if day_first { format!("{}/{}", d.day(), d.month()) } else { format!("{}/{}", d.month(), d.day()) }
    };
    texts.t(lang, "example.text", &[("day10", short(10)), ("day12", short(12)), ("day14", short(14))])
}

