//! Made-up companies and experiences to look around with, in the app's language, with days counted from today.
use crate::rpc::Out;
use crate::store::Store;
use crate::text::Texts;
use crate::{count, day, db};
use chrono::Duration;
use rusqlite::params;
use serde_json::json;

struct Row {
    key: &'static str,
    stage: &'static str,
    /// Days from today, and a time.
    deadline: Option<(i64, Option<&'static str>)>,
    event: Option<(i64, Option<&'static str>, &'static str)>,
    made: i64,
}

const fn row(key: &'static str, stage: &'static str, deadline: (i64, Option<&'static str>), made: i64) -> Row {
    Row { key, stage, deadline: Some(deadline), event: None, made }
}

const fn with(mut r: Row, event: (i64, Option<&'static str>, &'static str)) -> Row {
    r.event = Some(event);
    r
}

const CARDS: [Row; 12] = [
    row("a1", "writing", (2, Some("18:00")), -12),
    row("a2", "writing", (6, None), -3),
    Row { key: "a3", stage: "writing", deadline: None, event: None, made: -20 },
    row("a4", "writing", (-1, Some("23:00")), -12),
    with(row("a5", "submitted", (-12, None), -25), (3, None, "result")),
    with(row("a6", "doc_pass", (-20, None), -35), (1, Some("14:00"), "interview")),
    with(row("a7", "first_pass", (-30, None), -45), (8, Some("10:00"), "interview")),
    row("a8", "doc_fail", (-30, None), -45),
    row("a9", "final_fail", (-160, None), -170),
    row("a10", "first_fail", (-40, None), -60),
    row("a11", "doc_fail", (-35, None), -45),
    row("a12", "missed", (-25, None), -40),
];

/// Card, question, answer, limit, unit. The limit of a question without one here follows from its answer.
type Question = (&'static str, &'static str, Option<&'static str>, Option<i64>, &'static str);

const QUESTIONS: [Question; 7] = [
    ("a1", "q1", Some("a1"), Some(500), "chars"),
    ("a1", "q2", None, Some(700), "chars"),
    ("a1", "q3", Some("a3"), None, "chars"),
    ("a2", "q1", None, Some(800), "chars"),
    ("a2", "q2", None, Some(600), "chars"),
    ("a3", "q1", Some("a1"), Some(1000), "bytes2"),
    ("a4", "q1", None, Some(500), "chars"),
];

const EXPERIENCES: [&str; 4] = ["e1", "e2", "e3", "e4"];

/// A little under the length of the answer, so that the answer is over it in every language.
pub fn short_limit(answer: &str) -> i64 {
    (count::count(answer, "chars", true) * 95 / 1000 * 10).max(10)
}

/// Adds what is not there yet and says how many. A sample the person changed counts as there.
pub fn load(s: &Store, texts: &Texts, lang: &str, only_experiences: bool) -> Out<usize> {
    let t = |key: &str, name: &str| texts.t(lang, &format!("sample.{key}.{name}"), &[]);
    let there = |table: &str, key: &str| db::count(s.c, &format!("SELECT count(*) FROM {table} WHERE sample_key = ?1"), [key]).map(|n| n > 0);
    let moment = |days: i64| day::write_moment(s.now + Duration::days(days));
    let date = |days: i64| day::write(s.now.date() + Duration::days(days));
    let mut added = 0;
    // The latest comes first in the lists.
    for key in EXPERIENCES.iter().rev() {
        if there("experiences", key)? {
            continue;
        }
        let tags: Vec<String> = t(key, "tags").split('|').map(String::from).collect();
        s.c.execute(
            "INSERT INTO experiences (title, period, body, tags, sample, sample_key, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, 1, ?5, ?6, ?6)",
            params![t(key, "title"), t(key, "period"), t(key, "body"), json!(tags).to_string(), key, moment(0)],
        )?;
        added += 1;
    }
    for r in CARDS.iter().filter(|_| !only_experiences) {
        if there("cards", r.key)? {
            continue;
        }
        let first = r.key == "a1";
        let (memo, wants) = if first { (t("a1", "memo"), vec![t("a1", "want1"), t("a1", "want2")]) } else { (String::new(), vec![]) };
        let moved = if r.stage == "writing" { r.made } else { r.deadline.map_or(r.made, |(days, _)| days) };
        s.c.execute(
            "INSERT INTO cards (company, role, stage, stage_at, deadline_kind, deadline_date, deadline_time, memo, wants, sample, sample_key, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 1, ?10, ?11, ?11)",
            params![
                t(r.key, "company"),
                t(r.key, "role"),
                r.stage,
                moment(moved),
                if r.deadline.is_some() { "date" } else { "always" },
                r.deadline.map(|(days, _)| date(days)),
                r.deadline.and_then(|(_, time)| time),
                memo,
                json!(wants).to_string(),
                r.key,
                moment(r.made)
            ],
        )?;
        let card = s.c.last_insert_rowid();
        if let Some((days, time, kind)) = r.event {
            let note = if r.key == "a6" { t("a6", "event_note") } else { String::new() };
            s.c.execute("INSERT INTO events (card_id, title, kind, date, time, note) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", params![card, t(r.key, "event"), kind, date(days), time, note])?;
        }
        for (n, (_, text, answer, most, unit)) in QUESTIONS.iter().filter(|q| q.0 == r.key).enumerate() {
            let answer = answer.map_or(String::new(), |a| t(r.key, a));
            s.c.execute(
                "INSERT INTO questions (card_id, pos, text, most, unit, answer, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![card, n as i64 + 1, t(r.key, text), most.unwrap_or_else(|| short_limit(&answer)), unit, answer, moment(r.made)],
            )?;
            if first && n == 0 {
                s.c.execute("INSERT INTO history (question_id, at, why, answer) VALUES (?1, ?2, 'auto', ?3)", params![s.c.last_insert_rowid(), moment(-2), t("a1", "a1_before")])?;
            }
        }
        added += 1;
    }
    if added > 0 {
        db::bump(s.c)?;
    }
    Ok(added)
}

/// Cards, in the trash too, and experiences.
pub fn count(s: &Store) -> Out<(i64, i64)> {
    Ok((db::count(s.c, "SELECT count(*) FROM cards WHERE sample = 1", [])?, db::count(s.c, "SELECT count(*) FROM experiences WHERE sample = 1", [])?))
}

pub fn clear(s: &Store) -> Out<usize> {
    let cards = db::all(s.c, "SELECT id FROM cards WHERE sample = 1", [], |r| r.get(0))?;
    let experiences = db::all(s.c, "SELECT id FROM experiences WHERE sample = 1", [], |r| r.get(0))?;
    Ok(s.erase(&cards)? + s.delete_experiences(&experiences)?.len())
}
