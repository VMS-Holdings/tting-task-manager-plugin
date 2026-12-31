//! Jobs other plugins ask for, and the experiences of the Job applications plugin. One is kept only when the person takes it.
use crate::app::App;
use crate::clean::{DID_MAX, DIDS_MAX, unbullet};
use crate::doc::{Doc, From};
use crate::edit::{self, Edit};
use crate::rpc::{Out, Rpc, s, user};
use crate::{dates, db, rich, store};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::time::Duration;

const PLUGIN: &str = "job_applications";
const METHOD: &str = "job_applications_own_experiences";
const ME: &str = "resume";
/// The words the app refuses with.
const NOT_THERE: [&str; 4] = ["is not running", "requires.plugins", "is not in range", "does not provide"];
const KEY: &str = "experiences";
const KIND: &str = "experience";

/// A name for an entry that no other entry gets. The number of a deleted resume may be given again, so `made` is in it.
pub fn own_id(made: i64, resume: i64, entry: i64) -> String {
    format!("{made}-{resume}-{entry}")
}

/// Every job once. The copies of a resume hold the same ones: the resume edited last speaks for them.
pub fn careers(c: &Connection) -> Rpc {
    let mut by_id: BTreeMap<String, Value> = BTreeMap::new();
    for r in store::list(c)?.iter().filter(|r| !r.sample) {
        for e in r.doc.section(KIND).into_iter().flat_map(|s| &s.entries).filter(|e| !e.sample) {
            let id = if e.root.is_empty() { own_id(r.made, r.id, e.id) } else { e.root.clone() };
            let did: Vec<String> = e.did.iter().map(|d| rich::plain(d)).collect();
            by_id.entry(id).or_insert_with(|| json!({ "company": e.get("company"), "role": e.get("role"), "start": e.get("start"), "end": e.get("end"), "did": did, "from": e.from }));
        }
    }
    let mut jobs: Vec<Value> = vec![];
    for (id, mut job) in by_id {
        let same = |a: &Value| ["company", "role", "start", "end", "did", "from"].iter().all(|k| a[*k] == job[*k]);
        if !jobs.iter().any(same) {
            job["id"] = json!(id);
            jobs.push(job);
        }
    }
    dates::sort(&mut jobs, |j| (s(j, "start"), s(j, "end")));
    Ok(json!({ "careers": jobs }))
}

fn rows(answer: &Value) -> Vec<Value> {
    let row = |x: &Value| {
        let (id, body) = (s(x, "id"), s(x, "body"));
        let fits = !id.is_empty() && !body.is_empty() && x["from"]["plugin"] != ME;
        fits.then(|| json!({ "id": id, "title": s(x, "title"), "period": s(x, "period"), "body": body }))
    };
    answer["experiences"].as_array().into_iter().flatten().filter_map(row).collect()
}

/// Null when there is nothing to take. `read_on` is there only when an earlier answer stands in for one that did not come.
pub fn experiences(app: &App) -> Rpc {
    let answer = app.host.plugin(PLUGIN, METHOD, json!({}), Duration::from_secs(5));
    let c = app.db()?;
    let (rows, read_on) = match answer {
        Ok(v) => {
            let rows = rows(&v["result"]);
            db::put_setting(&c, KEY, &json!({ "experiences": rows, "read_on": store::now() }))?;
            (rows, Value::Null)
        }
        Err(e) if NOT_THERE.iter().any(|w| e.contains(w)) => {
            db::put_setting(&c, KEY, &Value::Null)?;
            (vec![], Value::Null)
        }
        Err(e) => {
            eprintln!("{PLUGIN} not read: {e}");
            (kept(&c)?, db::setting(&c, KEY)?["read_on"].take())
        }
    };
    Ok(if rows.is_empty() { Value::Null } else { json!({ "rows": rows, "read_on": read_on }) })
}

pub fn kept(c: &Connection) -> Out<Vec<Value>> {
    Ok(rows(&db::setting(c, KEY)?))
}

pub fn day(at: i64) -> String {
    chrono::DateTime::from_timestamp_millis(at).map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string()).unwrap_or_default()
}

pub fn taken(doc: &Doc, id: &str) -> bool {
    doc.section(KIND).is_some_and(|s| s.entries.iter().any(|e| e.from.as_ref().is_some_and(|f| f.plugin == PLUGIN && f.id == id)))
}

fn cut_at(text: &str, most: usize) -> usize {
    let end = text.char_indices().nth(most).map_or(text.len(), |(i, _)| i);
    if end == text.len() { end } else { text[..end].rfind(char::is_whitespace).filter(|i| *i > 0).unwrap_or(end) }
}

fn stop_at(text: &str) -> usize {
    let ends = |(i, c): (usize, char)| {
        let rest = &text[i + c.len_utf8()..];
        let listed = c == '.' && text[..i].bytes().all(|b| b.is_ascii_digit());
        let next = rest.trim_start().chars().next().is_some_and(|n| !n.is_lowercase());
        (matches!(c, '。' | '！' | '？') || (matches!(c, '.' | '!' | '?') && rest.starts_with(char::is_whitespace) && next && !listed)).then_some(i + c.len_utf8())
    };
    text.char_indices().find_map(ends).unwrap_or(text.len())
}

/// A story as the sentences of an entry. Nothing of it is left out: when there are too many, short ones share a line.
pub fn sentences(body: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for line in body.lines() {
        let mut rest = unbullet(line);
        while !rest.is_empty() {
            let (one, more) = rest.split_at(cut_at(&rest[..stop_at(rest)], DID_MAX));
            out.push(one.trim_end().into());
            rest = more.trim_start();
        }
    }
    if out.len() <= DIDS_MAX {
        return out;
    }
    out.into_iter().fold(vec![], |mut lines: Vec<String>, one| {
        match lines.last_mut() {
            Some(last) if last.chars().count() + one.chars().count() < DID_MAX => *last = format!("{last} {one}"),
            _ => lines.push(one),
        }
        lines
    })
}

/// Adds experiences as they were last read, all or none. `picked`: the `id` of each and the `company` and `role` the person gave.
pub fn take(doc: &mut Doc, kept: &[Value], picked: &Value) -> Edit<Vec<i64>> {
    let mut new = vec![];
    for p in picked.as_array().into_iter().flatten() {
        let id = s(p, "id");
        let row = kept.iter().find(|r| r["id"] == id.as_str()).filter(|_| !taken(doc, &id)).ok_or_else(|| user("error.take"))?;
        let role = p["role"].as_str().map_or_else(|| s(row, "title"), String::from);
        let did: Vec<String> = sentences(&s(row, "body")).iter().map(|d| rich::from_plain(d)).collect();
        let entry = edit::add(doc, KIND, &json!({ "f": { "company": p["company"], "role": role, "start": row["period"] }, "did": did }))?;
        edit::entry(doc, KIND, entry)?.from = Some(From { plugin: PLUGIN.into(), id });
        new.push(entry);
    }
    if new.is_empty() {
        return Err(user("error.take").into());
    }
    edit::section(doc, KIND)?.shown = true;
    Ok(new)
}
