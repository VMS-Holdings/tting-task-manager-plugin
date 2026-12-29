//! Two made-up decks with a history, so that a first look has cards to answer and numbers to see.
use crate::app::{App, Now};
use crate::rpc::Out;
use crate::rules::{front_key, move_box, squash};
use crate::{day, db, make, store};
use rusqlite::{Connection, params};
use serde_json::{Value, json};

/// Text key, days since the card was made, and its answers: days ago and whether it was right.
type Line = (&'static str, i64, &'static [(i64, bool)]);

const WORDS: [Line; 8] = [
    ("w1", 11, &[(11, true), (8, true)]),
    ("w2", 11, &[(11, true), (8, true), (1, false)]),
    ("w3", 11, &[(11, false), (10, true), (7, false), (6, true), (3, false), (2, true)]),
    ("w4", 11, &[(11, true), (8, true), (1, true)]),
    ("w5", 11, &[(11, false), (10, false), (9, true), (6, true)]),
    ("w6", 11, &[(11, true), (8, true), (1, true)]),
    ("w7", 3, &[(3, true)]),
    ("w8", 0, &[]),
];
const TERMS: [Line; 5] = [
    ("t1", 5, &[(5, true), (2, true)]),
    ("t2", 5, &[(5, false), (4, true), (1, false)]),
    ("t3", 5, &[(5, true), (2, false), (1, true)]),
    ("t4", 5, &[(5, true), (2, true)]),
    ("t5", 5, &[(5, false), (4, true), (1, true)]),
];
const DAY_MS: i64 = 86_400_000;
const MINUTE_MS: i64 = 60_000;

/// Made-up decks and cards.
pub fn count(c: &Connection) -> Out<(i64, i64)> {
    Ok((db::count(c, "SELECT count(*) FROM decks WHERE sample = 1", [])?, db::count(c, "SELECT count(*) FROM cards WHERE sample = 1", [])?))
}

pub fn is_on(c: &Connection) -> Out<bool> {
    Ok(count(c)? != (0, 0) || db::setting(c, "sample_text")?.is_string())
}

/// The text is the sample's own, not changed.
pub fn is_text(c: &Connection, text: &str) -> Out<bool> {
    Ok(db::setting(c, "sample_text")?.as_str().is_some_and(|t| squash(t) == squash(text)))
}

/// False when the sample is there already.
pub fn load(c: &Connection, now: &Now, app: &App) -> Out<bool> {
    if is_on(c)? {
        return Ok(false);
    }
    // Later cards are newer by a minute, and none is newer than now.
    let mut minutes = (WORDS.len() + TERMS.len() + 2) as i64;
    let mut tick = || {
        minutes -= 1;
        now.ms - minutes * MINUTE_MS
    };
    for (key, kind, lines) in [("words", "word", &WORDS[..]), ("terms", "term", &TERMS[..])] {
        let mut name = app.say(&format!("sample.{key}"));
        if store::deck_named(c, &name)?.is_some() {
            name = store::free_name(c, &app.say("sample.suffix").replace("{name}", &name))?;
        }
        c.execute("INSERT INTO decks (name, kind, at, sample) VALUES (?1, ?2, ?3, 1)", params![name, kind, tick() - 11 * DAY_MS])?;
        let deck = c.last_insert_rowid();
        for (key, made, answers) in lines {
            add(c, now, app, deck, kind, key, tick() - made * DAY_MS, day::plus(now.date, -made), answers)?;
        }
    }
    let text = app.say("sample.text");
    db::put_setting(c, "sample_text", &json!(text))?;
    if db::setting(c, "draft")?["text"].as_str().unwrap_or_default().trim().is_empty() {
        make::set_draft(c, &text, "word", "auto")?;
    }
    db::bump(c)?;
    Ok(true)
}

#[allow(clippy::too_many_arguments)]
fn add(c: &Connection, now: &Now, app: &App, deck: i64, kind: &str, key: &str, at: i64, made: chrono::NaiveDate, answers: &[(i64, bool)]) -> Out<()> {
    let say = |part: &str| app.say_or_empty(&format!("sample.{key}.{part}"));
    let (front, back) = (say("front"), say("back"));
    c.execute(
        "INSERT INTO cards (deck_id, front, back, example, front_key, due, at, sample) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1)",
        params![deck, front, back, say("example"), front_key(&front), day::write(made), at],
    )?;
    let card = c.last_insert_rowid();
    let first = back.split([',', '、', '，']).next().unwrap_or(&back).trim();
    let right = if kind == "word" { first } else { back.as_str() };
    let (mut box_, mut due) = (1, made);
    for (ago, ok) in answers {
        let on = day::plus(now.date, -ago);
        c.execute(
            "INSERT INTO answers (card_id, at, day, direction, method, said, verdict, decided_by, review, box_before, due_before, sample)
             VALUES (?1, ?2, ?3, 'forward', 'write', ?4, ?5, 'person', 1, ?6, ?7, 1)",
            params![card, now.ms - ago * DAY_MS, day::write(on), if *ok { right.to_string() } else { say("wrong") }, if *ok { "right" } else { "wrong" }, box_, day::write(due)],
        )?;
        (box_, due) = move_box(box_, on, *ok);
    }
    c.execute("UPDATE cards SET box = ?2, due = ?3 WHERE id = ?1", params![card, box_, day::write(due)])?;
    Ok(())
}

/// Removes what the sample put in and the person did not change. A deck with cards of the person stays, as theirs.
pub fn clear(c: &Connection) -> Out<()> {
    let d = db::setting(c, "draft")?;
    if is_text(c, d["text"].as_str().unwrap_or_default())? {
        make::set_draft(c, "", d["kind"].as_str().unwrap_or_default(), d["level"].as_str().unwrap_or_default())?;
    }
    if make::job(c)?["sample"] == true {
        make::discard(c)?;
    }
    c.execute_batch(
        "DELETE FROM cards WHERE sample = 1;
         DELETE FROM answers WHERE sample = 1;
         DELETE FROM decks WHERE sample = 1 AND NOT EXISTS (SELECT 1 FROM cards WHERE deck_id = decks.id);
         UPDATE decks SET sample = 0;",
    )?;
    db::put_setting(c, "sample_text", &Value::Null)?;
    make::recheck(c)?;
    Ok(db::bump(c)?)
}

