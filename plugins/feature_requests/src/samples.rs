//! The example: made-up customers of a made-up schedule and stock app, and taking it away again.
use crate::ai;
use crate::app::App;
use crate::calc::{now, squeeze};
use crate::companies::{by_name, find_or_make};
use crate::db::{all, count, run};
use crate::requests::{self, Piece};
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::sync::{Arc, LazyLock};

pub const METHODS: &[&str] = &["add", "remove"];

static WORDS: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("samples.json")).unwrap_or_default());

/// Monthly revenue in won, one per company of `samples.json`. Other languages multiply it by their `unit`.
const REVENUE: [Option<f64>; 6] = [Some(300_000.0), Some(1_200_000.0), Some(500_000.0), Some(150_000.0), Some(2_000_000.0), None];
/// Who said a request: company, person, priority, kind and days ago, one per quote of `samples.json`.
type Said = (Option<usize>, Option<usize>, &'static str, &'static str, i64);
const REQUESTS: [(&str, &[Said]); 6] = [
    ("open", &[(Some(3), Some(4), "nice", "review", 21), (Some(0), Some(0), "nice", "chat", 16), (Some(5), Some(6), "high", "mail", 9), (Some(2), Some(3), "nice", "chat", 4)]),
    ("open", &[(Some(0), Some(0), "high", "chat", 18), (Some(0), Some(1), "nice", "mail", 11), (Some(2), Some(3), "must", "meeting", 6)]),
    ("review", &[(Some(1), Some(2), "must", "meeting", 13), (Some(4), Some(5), "high", "mail", 3)]),
    ("open", &[(Some(3), Some(4), "nice", "chat", 8), (None, None, "", "review", 2)]),
    ("open", &[(Some(4), Some(5), "must", "meeting", 5)]),
    ("done", &[(Some(2), Some(3), "high", "chat", 40)]),
];
const DAY: i64 = 24 * 60 * 60 * 1000;

pub fn text(lang: &str) -> &'static str {
    WORDS[lang]["text"].as_str().or(WORDS["en"]["text"].as_str()).unwrap_or_default()
}

/// Whether a text is the example as it was filled in, in any language.
pub fn is_text(squeezed: &str) -> bool {
    crate::LANGS.iter().any(|l| squeeze(text(l)) == squeezed)
}

/// How much of the example is there.
pub fn count_all(c: &Connection) -> Out<Value> {
    let n = |table: &str| count(c, &format!("SELECT count(*) FROM {table} WHERE sample"), []);
    let (requests, evidence, companies) = (n("requests")?, n("evidence")?, n("companies")?);
    Ok(json!({ "on": requests + evidence + companies + n("texts")? + n("proposals")? > 0, "requests": requests, "evidence": evidence, "companies": companies }))
}

pub fn add(app: &App) -> Rpc {
    let lang = app.lang();
    let words = if WORDS[&lang].is_object() { &WORDS[&lang] } else { &WORDS["en"] };
    let sample_text = text(&lang);
    let mut c = app.db()?;
    let c = c.transaction()?;
    if count_all(&c)?["on"] == true {
        return Ok(json!({ "added": false, "text": sample_text }));
    }
    let word = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let mut firms = vec![];
    for (i, won) in REVENUE.iter().enumerate() {
        let revenue = won.map(|w| (w * words["unit"].as_f64().unwrap_or(1.0) * 100.0).round() as i64);
        let name = word(&words["companies"][i]);
        // A company the person already had under this name stays as it is.
        let mut id = by_name(&c, &name)?;
        if id.is_none() {
            id = find_or_make(&c, &name, revenue, true)?;
            run(&c, "UPDATE companies SET sample_revenue = revenue WHERE id = ?1", [id])?;
        }
        firms.push(id);
    }
    let now = now();
    for ((status, said), r) in REQUESTS.iter().zip(words["requests"].as_array().into_iter().flatten()) {
        let id = requests::create(&c, &word(&r["title"]), &word(&r["body"]), &word(&r["area"]), true)?;
        let first = now - said.iter().map(|x| x.4).max().unwrap_or(0) * DAY;
        run(&c, "UPDATE requests SET status = ?2, created_at = ?3 WHERE id = ?1", params![id, status, first])?;
        run(&c, "UPDATE history SET at = ?2 WHERE request_id = ?1", [id, first])?;
        if *status != "open" {
            requests::note(&c, id, "status", "open", status)?;
            run(&c, "UPDATE history SET at = ?2 WHERE request_id = ?1 AND what = 'status'", [id, first + 2 * DAY])?;
        }
        for ((firm, person, priority, kind, days), quote) in said.iter().zip(r["quotes"].as_array().into_iter().flatten()) {
            let e = Piece {
                quote: word(quote),
                person: person.map(|p| word(&words["people"][p])).unwrap_or_default(),
                company: firm.and_then(|f| firms[f]),
                priority: priority.to_string(),
                kind: kind.to_string(),
                text: None,
                row: None,
                proposal: None,
                at: now - days * DAY,
                sample: true,
            };
            requests::put(&c, id, &e)?;
        }
    }
    c.commit()?;
    Ok(json!({ "added": true, "text": sample_text }))
}

/// Takes the example away. What the person added to it stays and becomes theirs.
pub fn remove(app: &App) -> Rpc {
    if let Some((_, text)) = app.reading()
        && count(&app.db()?, "SELECT count(*) FROM texts WHERE id = ?1 AND sample", [text])? > 0
    {
        ai::stop(app)?;
    }
    let mut c = app.db()?;
    let c = c.transaction()?;
    let was = count_all(&c)?;
    let go = |sql: &str| run(&c, sql, []);
    go("DELETE FROM quotes WHERE sample")?;
    go("DELETE FROM proposals WHERE NOT EXISTS (SELECT 1 FROM quotes q WHERE q.proposal_id = proposals.id)")?;
    go("UPDATE proposals SET sample = 0")?;
    for request in all(&c, "SELECT DISTINCT request_id FROM evidence WHERE sample", [], |r| r.get::<_, i64>(0))? {
        requests::touched(&c, request)?;
    }
    go("DELETE FROM evidence WHERE sample")?;
    for request in all(&c, "SELECT id FROM requests WHERE sample AND NOT EXISTS (SELECT 1 FROM evidence e WHERE e.request_id = requests.id)", [], |r| r.get::<_, i64>(0))? {
        requests::drop_one(&c, request)?;
    }
    go("UPDATE requests SET sample = 0")?;
    go("DELETE FROM texts WHERE sample")?;
    go("DELETE FROM companies WHERE sample AND NOT EXISTS (SELECT 1 FROM evidence e WHERE e.company_id = companies.id)")?;
    go("UPDATE companies SET revenue = CASE WHEN revenue = sample_revenue THEN NULL ELSE revenue END, sample = 0, sample_revenue = NULL WHERE sample")?;
    c.commit()?;
    Ok(json!({ "removed": was }))
}

pub fn call(app: &Arc<App>, m: &str) -> Rpc {
    match m {
        "add" => add(app),
        "remove" => remove(app),
        _ => Err(Fault(NOT_FOUND, format!("method not found: samples.{m}"))),
    }
}
