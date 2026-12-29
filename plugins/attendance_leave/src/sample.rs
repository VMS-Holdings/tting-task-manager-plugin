//! A made-up company to look around in. Everything in it counts back from today, so that it always shows the same.
use crate::book::{Book, Kind, Leave, Stage, Staff};
use crate::day;
use crate::draft;
use crate::export::day_words;
use crate::reader;
use crate::record::{self, Rec};
use crate::rpc::{Out, Rpc, user};
use crate::text::Texts;
use crate::{db, leave, review, staff};
use chrono::{Datelike, NaiveDate, NaiveDateTime};
use rusqlite::Connection;
use serde_json::{Value, json};

/// Years, months and days since the first day; when work starts; days used before.
const PEOPLE: [((i64, i64, i64), i64, i64); 5] = [((3, 9, 10), 540, 400), ((0, 6, 19), 540, 100), ((1, 4, 10), 600, 1250), ((8, 2, 10), 540, 500), ((2, 1, 10), 540, 250)];

/// The days off that are the same every year: month, day, text key.
const OFF: [(u32, u32, &str); 2] = [(12, 25, "sample.christmas"), (1, 1, "sample.new_year")];

fn off(d: NaiveDate) -> Option<&'static str> {
    OFF.iter().find(|x| (x.0, x.1) == (d.month(), d.day())).map(|x| x.2)
}

/// This month when ten of its weekdays are over, else the last one: its weekdays up to yesterday, and the days off among them.
fn period(today: NaiveDate) -> (Vec<NaiveDate>, Vec<(NaiveDate, &'static str)>) {
    let weekdays = |from: NaiveDate, to: NaiveDate| day::each(from, to).filter(|d| day::weekday(*d) < 6).collect::<Vec<_>>();
    let first = day::month_start(today);
    let mut days = weekdays(first, day::plus(today, -1));
    if days.len() < 10 {
        days = weekdays(day::add_months(first, -1), day::plus(first, -1));
    }
    let free = days.iter().filter_map(|d| Some((*d, off(*d)?))).collect();
    days.retain(|d| off(*d).is_none());
    (days, free)
}

/// What is not as usual on the `back`-th last day: (came, went), or none for no record at all.
fn odd(person: usize, back: usize, usual: (i64, i64)) -> Option<(i64, Option<i64>)> {
    let (came, went) = usual;
    match (person, back) {
        (0, 5) => Some((565, Some(went))),
        (0, 2) | (1, 3) => Some((came, None)),
        (2, 7) => Some((came, Some(1330))),
        (2, 1) | (3, 6) | (4, 3) => None,
        (3, 2) => Some((came, Some(990))),
        (4, 4) => Some((537, Some(782))),
        _ => Some((came, Some(went))),
    }
}

pub fn load(c: &Connection, texts: &Texts, lang: &str, now: NaiveDateTime) -> Rpc {
    if db::count(c, "SELECT count(*) FROM staff", [])? > 0 {
        return Err(user("error.has_staff"));
    }
    let today = now.date();
    let say = |key: &str| texts.t(lang, key, &[]);
    let (days, free) = period(today);
    let back = |n: usize| days[days.len() - n];
    for (d, key) in free {
        c.execute("INSERT OR IGNORE INTO holidays (day, name, sample) VALUES (?1, ?2, 1)", (day::write(d), say(key)))?;
    }
    let names: Vec<String> = say("sample.names").split('|').map(String::from).collect();
    let mut ids = vec![];
    for (e, ((years, months, less), starts, used)) in PEOPLE.into_iter().enumerate() {
        let joined = day::plus(day::add_months(today, -(years * 12 + months)), -less);
        let person = Staff { starts, ends: starts + 540, sample: true, ..Staff::new(0, names.get(e).map_or("", String::as_str), joined) };
        let id = staff::put(c, &person)?;
        ids.push(id);
        let on = day::write(day::plus(today, -35));
        c.execute("INSERT INTO adjustments (staff, sign, days, day, note, sample) VALUES (?1, 'used', ?2, ?3, ?4, 1)", (id, used, on, say("sample.used_note")))?;
        for (i, d) in days.iter().enumerate() {
            let usual = (starts - (3 + (3 * i + 2 * e) % 6) as i64, person.ends + ((5 * i + 3 * e) % 10) as i64);
            if let Some((came, went)) = odd(e, days.len() - i, usual) {
                record::put(c, &Rec { staff: id, day: *d, came: Some(came), went, rest: None, note: String::new(), sample: true })?;
            }
        }
    }
    let ask = |e: usize, kind: Kind, n: usize, stage: Stage, reason: &str| {
        let l = Leave { id: 0, staff: ids[e], kind, label: String::new(), first: back(n), last: back(n), reason: say(reason), stage, why: String::new(), sample: true };
        leave::put(c, &l)
    };
    ask(3, Kind::Annual, 6, Stage::Approved, "sample.family")?;
    ask(4, Kind::Pm, 4, Stage::Approved, "sample.checkup")?;
    ask(4, Kind::Annual, 3, Stage::Pending, "sample.moving")?;

    let monday = day::plus(day::monday(today), 7);
    let words = |key: &str, d: NaiveDate| day_words(texts, lang, key, d);
    let mut vars = vec![("w2", words("date.long", back(2))), ("w3", words("date.short", back(3))), ("w1", words("date.long", back(1))), ("monday", words("date.short", monday))];
    vars.extend(["a", "b", "c", "d"].into_iter().zip(names));
    let text = texts.t(lang, "sample.text", &vars);
    db::put_setting(c, reader::SAMPLE_TEXT, &json!(text))?;
    // Something the person has typed already is not written over.
    if db::setting(c, reader::INPUT)?["text"].as_str().is_none_or(|t| t.trim().is_empty()) {
        db::put_setting(c, reader::INPUT, &json!({ "text": text, "base": day::write(today) }))?;
    }
    Ok(json!({ "month": day::write_month(back(1)) }))
}

/// What there is of it: people, records, leaves.
pub fn count(c: &Connection) -> Out<(i64, i64, i64)> {
    let of = |table: &str| db::count(c, &format!("SELECT count(*) FROM {table} WHERE sample = 1 OR staff IN (SELECT id FROM staff WHERE sample = 1)"), []);
    Ok((db::count(c, "SELECT count(*) FROM staff WHERE sample = 1", [])?, of("records")?, of("leaves")?))
}

pub fn there(c: &Connection) -> Out<bool> {
    let any = ["staff", "records", "leaves", "adjustments", "holidays", "draft"].map(|t| format!("SELECT sample FROM {t}")).join(" UNION ALL ");
    Ok(db::count(c, &format!("SELECT count(*) FROM ({any}) WHERE sample = 1"), [])? > 0)
}

/// Removes what came with the sample and all that hangs on its people. What the person made stays.
pub fn clear(c: &Connection) -> Rpc {
    let text = db::setting(c, reader::SAMPLE_TEXT)?;
    // The people last: what hangs on them goes with them.
    for table in ["records", "leaves", "adjustments", "holidays", "draft", "staff"] {
        c.execute(&format!("DELETE FROM {table} WHERE sample = 1"), [])?;
    }
    if Book::load(c)?.staff.is_empty() {
        c.execute("DELETE FROM seen", [])?;
    }
    if reader::kept(c)?["sample"] == true {
        reader::forget(c)?;
    }
    if !text.is_null() && db::setting(c, reader::INPUT)?["text"].as_str().map(str::trim) == text.as_str().map(str::trim) {
        db::put_setting(c, reader::INPUT, &Value::Null)?;
    }
    db::put_setting(c, reader::SAMPLE_TEXT, &Value::Null)?;
    draft::forget_undo(c, true)?;
    review::clear_sample(c)?;
    Ok(json!({ "ok": true }))
}
