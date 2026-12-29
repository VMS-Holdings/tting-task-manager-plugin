//! Finds notes and tasks by the words in them, and picks the notes a question may be about.
use crate::body;
use crate::notes::{Book, Note, one_line};
use crate::rpc::Out;
use crate::{day, db};
use chrono::Duration;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

const SHOWN: usize = 50;

pub fn low(text: &str) -> String {
    one_line(text).to_lowercase()
}

/// Words parted by spaces. What stands in quotation marks is one word.
pub fn words(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for (n, part) in text.split(['"', '“', '”']).enumerate() {
        if n % 2 == 1 { out.push(low(part)) } else { out.extend(part.split_whitespace().map(low)) }
    }
    let mut seen = HashSet::new();
    out.retain(|w| !w.is_empty() && seen.insert(w.clone()));
    out
}

/// What can be searched in one note.
struct Page<'a> {
    note: &'a Note,
    title: String,
    /// The lines of the body, then the summary, tasks, tags and people.
    lines: Vec<String>,
    own: String,
    source: &'a str,
}

fn pages<'a>(book: &'a Book, sources: &'a HashMap<i64, String>) -> Vec<Page<'a>> {
    let page = |note: &'a Note| {
        let mut lines: Vec<String> = note.body.split('\n').map(body::plain).collect();
        lines.push(note.summary.clone());
        lines.extend(book.of(note.id).map(|t| if t.owner.is_empty() { t.text.clone() } else { format!("{} ({})", t.text, t.owner) }));
        lines.extend([note.tags.join(", "), note.people.join(", ")]);
        lines.retain(|l| !l.is_empty());
        let own = low(&lines.join(" "));
        Page { note, title: low(&note.title), lines, own, source: note.source_id.and_then(|id| sources.get(&id)).map_or("", String::as_str) }
    };
    book.notes.iter().map(page).collect()
}

impl Page<'_> {
    fn own_has(&self, w: &str) -> bool {
        self.title.contains(w) || self.own.contains(w)
    }

    fn hit(&self, words: &[String]) -> Value {
        let missing: Vec<&String> = words.iter().filter(|w| !self.own_has(w)).collect();
        let source = || self.source.lines().find(|l| missing.iter().any(|w| low(l).contains(w.as_str()))).map(one_line);
        let line = if missing.is_empty() { self.lines.iter().find(|l| words.iter().any(|w| low(l).contains(w.as_str()))).cloned() } else { source() };
        let n = self.note;
        json!({ "id": n.id, "title": n.title, "kind": n.kind, "date": n.date, "line": line.unwrap_or_default(), "in_source": !missing.is_empty() })
    }
}

fn sources(c: &Connection) -> Out<HashMap<i64, String>> {
    Ok(db::all(c, "SELECT id, text FROM sources", [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect())
}

/// Notes that hold every word, best first, each with the line it was found in.
pub fn hits(c: &Connection, book: &Book, words: &[String]) -> Out<Vec<Value>> {
    let sources = sources(c)?;
    let mut found: Vec<Page> = pages(book, &sources).into_iter().filter(|p| words.iter().all(|w| p.own_has(w) || low(p.source).contains(w.as_str()))).collect();
    found.sort_by_key(|p| (!words.iter().any(|w| p.title.contains(w.as_str())), Reverse((p.note.updated_at, p.note.id))));
    Ok(found.iter().map(|p| p.hit(words)).collect())
}

fn result(book: &Book, words: &[String], hits: Vec<Value>, any: bool) -> Value {
    let has = |text: &str| if any { words.iter().any(|w| text.contains(w.as_str())) } else { words.iter().all(|w| text.contains(w.as_str())) };
    let loose = book.tasks.iter().filter(|t| t.note_id.is_none() && !words.is_empty() && has(&low(&format!("{} {}", t.text, t.owner))));
    let more = hits.len().saturating_sub(SHOWN);
    json!({ "words": words, "notes": hits.into_iter().take(SHOWN).collect::<Vec<_>>(), "more": more, "tasks": loose.map(|t| book.task_row(t)).collect::<Vec<_>>() })
}

pub fn find(c: &Connection, book: &Book, text: &str) -> Out<Value> {
    let words = words(text);
    let hits = if words.is_empty() { vec![] } else { hits(c, book, &words)? };
    Ok(result(book, &words, hits, false))
}

/// For a question. Its words seldom stand in a note just as they are asked, so what is found is the part of each word that does.
pub fn for_question(c: &Connection, book: &Book, question: &str) -> Out<Value> {
    let exact = find(c, book, question)?;
    if exact["notes"].as_array().is_some_and(|a| !a.is_empty()) || exact["tasks"].as_array().is_some_and(|a| !a.is_empty()) {
        return Ok(exact);
    }
    let sources = sources(c)?;
    let pages = pages(book, &sources);
    let loose: Vec<String> = book.tasks.iter().filter(|t| t.note_id.is_none()).map(|t| low(&format!("{} {}", t.text, t.owner))).collect();
    let there = |w: &str| pages.iter().any(|p| p.own_has(w)) || loose.iter().any(|t| t.contains(w));
    let mut words: Vec<String> = vec![];
    for w in low(question).split(|x: char| !x.is_alphanumeric()) {
        for part in parts(w, &there) {
            if !words.contains(&part) {
                words.push(part);
            }
        }
    }
    let score = |p: &Page| words.iter().map(|w| if p.title.contains(w.as_str()) { 3 } else { p.own_has(w) as i64 }).sum::<i64>();
    let mut found: Vec<(i64, &Page)> = pages.iter().map(|p| (score(p), p)).filter(|x| x.0 > 0).collect();
    found.sort_by_key(|(n, p)| Reverse((*n, p.note.date.clone(), p.note.id)));
    let best = found.first().map_or(0, |x| x.0);
    let hits = found.iter().filter(|x| x.0 * 2 >= best).map(|x| x.1).map(|p| p.hit(&words.iter().filter(|w| p.own_has(w)).cloned().collect::<Vec<_>>())).collect();
    Ok(result(book, &words, hits, true))
}

/// The start of a word that some note holds: 보내려면 finds 보내는. Japanese and Chinese have no spaces, so their words are tried in twos.
fn parts(word: &str, there: &dyn Fn(&str) -> bool) -> Vec<String> {
    let c: Vec<char> = word.chars().collect();
    let han = |x: &char| ('\u{4e00}'..='\u{9fff}').contains(x) || ('\u{30a0}'..='\u{30ff}').contains(x);
    if c.iter().any(han) {
        return c.windows(2).filter(|w| w.iter().all(han)).map(|w| w.iter().collect::<String>()).filter(|w| there(w)).collect();
    }
    let least = if c.first().is_some_and(|x| ('가'..='힣').contains(x)) { 2 } else { 4 };
    (least..=c.len()).rev().map(|n| c[..n].iter().collect::<String>()).find(|w| there(w)).into_iter().collect()
}

fn squeeze(text: &str) -> String {
    text.to_lowercase().chars().filter(|x| x.is_alphanumeric()).collect()
}

/// Notes to answer a question from: the 15 that share the most pairs of letters with it, and the 5 latest.
pub fn about<'a>(book: &'a Book, question: &str) -> Vec<&'a Note> {
    let letters: Vec<char> = squeeze(question).chars().collect();
    let pairs: HashSet<String> = letters.windows(2).map(|w| w.iter().collect()).collect();
    let score = |n: &Note| {
        let title = squeeze(&n.title);
        let tasks: Vec<String> = book.of(n.id).map(|t| format!("{} {}", t.text, t.owner)).collect();
        let rest = squeeze(&[&n.summary, &n.body, &n.tags.join(" "), &n.people.join(" "), &tasks.join(" ")].map(String::as_str).join(" "));
        pairs.iter().map(|p| if title.contains(p) { 3 } else { 0 } + rest.contains(p) as i64).sum::<i64>()
    };
    // The book is sorted by date, so equal scores stay with the latest first.
    let mut ranked: Vec<(i64, &Note)> = book.notes.iter().map(|n| (score(n), n)).collect();
    ranked.sort_by_key(|x| Reverse(x.0));
    let mut out: Vec<&Note> = ranked.iter().take(15).map(|x| x.1).collect();
    for n in book.notes.iter().take(5) {
        if !out.iter().any(|o| o.id == n.id) {
            out.push(n);
        }
    }
    out
}

/// The last day of the week before and the like are worked out here, because a small model counts days badly.
pub fn spans(book: &Book) -> Value {
    use chrono::Datelike;
    let monday = book.today - Duration::days(book.today.weekday().num_days_from_monday() as i64);
    let week = |n: i64| format!("{}..{}", day::write(monday + Duration::days(n * 7)), day::write(monday + Duration::days(n * 7 + 6)));
    json!({ "last_week": week(-1), "this_week": week(0), "next_week": week(1) })
}
