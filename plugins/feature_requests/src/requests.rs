//! Requests, their evidence and history, and the order they stand in.
use crate::app::App;
use crate::calc::{self, clip, now, squeeze};
use crate::companies;
use crate::db::{all, count, one, run};
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, given, id, s, user, word};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub const STATUSES: [&str; 6] = ["open", "review", "planned", "doing", "done", "closed"];
pub const PRIORITIES: [&str; 4] = ["must", "high", "nice", ""];
pub const KINDS: [&str; 5] = ["chat", "mail", "review", "meeting", "other"];
pub const SORTS: [&str; 3] = ["votes", "revenue", "recent"];
pub const TITLE: usize = 120;
pub const BODY: usize = 5000;
pub const AREA: usize = 40;
pub const QUOTE: usize = 1000;
pub const PERSON: usize = 60;

pub const METHODS: &[&str] = &[
    "list", "get", "add", "update", "similar", "add_evidence", "update_evidence", "move_evidence", "remove_evidence", "merge_look", "merge", "remove", "summarize",
    "keep_summary",
];

pub struct Row {
    pub id: i64,
    pub title: String,
    pub body: String,
    pub status: String,
    pub area: String,
    pub votes: i64,
    pub revenue: i64,
    /// Companies that said it and whose revenue nobody filled in.
    pub unknown: i64,
    pub companies: i64,
    pub must: i64,
    pub evidence: i64,
    pub last_at: Option<i64>,
    pub created_at: i64,
}

impl Row {
    pub fn is_open(&self) -> bool {
        !matches!(self.status.as_str(), "done" | "closed")
    }

    pub fn json(&self) -> Value {
        json!({ "id": self.id, "title": self.title, "body": self.body, "status": self.status, "area": self.area, "votes": self.votes, "revenue": self.revenue,
            "revenue_unknown": self.unknown, "companies": self.companies, "must": self.must, "evidence": self.evidence, "last_at": self.last_at, "created_at": self.created_at })
    }
}

struct Said {
    person: String,
    company: Option<i64>,
    revenue: Option<i64>,
    must: bool,
    at: i64,
}

fn count_up(row: &mut Row, said: &[Said]) {
    row.votes = calc::votes(&said.iter().map(|x| (x.person.clone(), x.company)).collect::<Vec<_>>());
    let by: HashMap<i64, Option<i64>> = said.iter().filter_map(|x| x.company.map(|c| (c, x.revenue))).collect();
    row.companies = by.len() as i64;
    row.revenue = by.values().flatten().sum();
    row.unknown = by.values().filter(|r| r.is_none()).count() as i64;
    row.must = said.iter().filter(|x| x.must).count() as i64;
    row.evidence = said.len() as i64;
    row.last_at = said.iter().map(|x| x.at).max();
}

const SAID: &str = "SELECT e.request_id, e.person, e.company_id, c.revenue, e.priority = 'must', e.said_at FROM evidence e LEFT JOIN companies c ON c.id = e.company_id";

fn said_of(r: &rusqlite::Row<'_>) -> rusqlite::Result<(i64, Said)> {
    Ok((r.get(0)?, Said { person: r.get(1)?, company: r.get(2)?, revenue: r.get(3)?, must: r.get(4)?, at: r.get(5)? }))
}

pub fn rows(c: &Connection) -> Out<Vec<Row>> {
    let mut said: HashMap<i64, Vec<Said>> = HashMap::new();
    for (id, x) in all(c, SAID, [], said_of)? {
        said.entry(id).or_default().push(x);
    }
    let mut rows = all(c, "SELECT id, title, body, status, area, created_at FROM requests", [], |r| {
        Ok(Row { id: r.get(0)?, title: r.get(1)?, body: r.get(2)?, status: r.get(3)?, area: r.get(4)?, created_at: r.get(5)?, votes: 0, revenue: 0, unknown: 0, companies: 0, must: 0, evidence: 0, last_at: None })
    })?;
    for r in &mut rows {
        count_up(r, said.get(&r.id).map(Vec::as_slice).unwrap_or_default());
    }
    Ok(rows)
}

pub fn sort(rows: &mut [Row], by: &str) {
    let last = |r: &Row| r.last_at.unwrap_or(r.created_at);
    rows.sort_by_key(|r| {
        let (a, b, c) = match by {
            "revenue" => (r.revenue, r.votes, last(r)),
            "recent" => (last(r), 0, 0),
            _ => (r.votes, r.revenue, last(r)),
        };
        Reverse((a, b, c, r.created_at, r.id))
    });
}

/// Where each open request stands by votes.
pub fn ranks(rows: &mut [Row]) -> HashMap<i64, usize> {
    sort(rows, "votes");
    rows.iter().filter(|r| r.is_open()).enumerate().map(|(i, r)| (r.id, i + 1)).collect()
}

pub fn exists(c: &Connection, id: i64) -> Out<bool> {
    Ok(count(c, "SELECT count(*) FROM requests WHERE id = ?1", [id])? > 0)
}

fn must_exist(c: &Connection, id: i64) -> Out<()> {
    if exists(c, id)? { Ok(()) } else { Err(user("error.no_request")) }
}

pub fn areas(c: &Connection) -> Out<Vec<String>> {
    let found = all(c, "SELECT area FROM requests WHERE area <> '' GROUP BY area ORDER BY count(*) DESC, area", [], |r| r.get::<_, String>(0))?;
    let mut seen = HashSet::new();
    Ok(found.into_iter().filter(|a| seen.insert(a.to_lowercase())).collect())
}

/// The area as it is already written, when only spaces or case differ.
pub fn area(c: &Connection, name: &str) -> Out<String> {
    let name = clip(&squeeze(name), AREA);
    Ok(areas(c)?.into_iter().find(|a| a.to_lowercase() == name.to_lowercase()).unwrap_or(name))
}

pub fn note(c: &Connection, request: i64, what: &str, was: &str, now_is: &str) -> Out<()> {
    run(c, "INSERT INTO history (request_id, at, what, was, now) VALUES (?1, ?2, ?3, ?4, ?5)", params![request, now(), what, was, now_is])?;
    Ok(())
}

pub fn create(c: &Connection, title: &str, body: &str, area_name: &str, sample: bool) -> Out<i64> {
    let title = clip(&squeeze(title), TITLE);
    if title.is_empty() {
        return Err(user("error.need_title"));
    }
    let area = area(c, area_name)?;
    run(c, "INSERT INTO requests (title, body, area, created_at, updated_at, sample) VALUES (?1, ?2, ?3, ?4, ?4, ?5)", params![title, clip(body, BODY), area, now(), sample])?;
    let id = c.last_insert_rowid();
    note(c, id, "made", "", "")?;
    Ok(id)
}

/// The evidence of a request changed: what the AI wrote about it is old now.
pub fn touched(c: &Connection, request: i64) -> Out<()> {
    run(c, "UPDATE requests SET summary_old = 1, updated_at = ?2 WHERE id = ?1", params![request, now()])?;
    Ok(())
}

pub struct Piece {
    pub quote: String,
    pub person: String,
    pub company: Option<i64>,
    pub priority: String,
    pub kind: String,
    pub text: Option<i64>,
    pub row: Option<i64>,
    pub proposal: Option<i64>,
    pub at: i64,
    pub sample: bool,
}

/// Whether the request already has these words of the same person and company, leaving out one row.
fn has_same(c: &Connection, request: i64, quote: &str, person: &str, company: Option<i64>, but: i64) -> Out<bool> {
    let found = all(c, "SELECT quote, person FROM evidence WHERE request_id = ?1 AND company_id IS ?2 AND id <> ?3", params![request, company, but], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    Ok(found.iter().any(|(q, p)| squeeze(q) == squeeze(quote) && calc::person_key(p) == calc::person_key(person)))
}

/// False when the request already has it.
pub fn put(c: &Connection, request: i64, e: &Piece) -> Out<bool> {
    if has_same(c, request, &e.quote, &e.person, e.company, 0)? {
        return Ok(false);
    }
    run(c, "INSERT INTO evidence (request_id, quote, person, company_id, priority, kind, text_id, row_no, proposal_id, said_at, sample) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![request, e.quote, e.person, e.company, e.priority, e.kind, e.text, e.row, e.proposal, e.at, e.sample])?;
    touched(c, request)?;
    Ok(true)
}

/// Takes a request away. What was waiting to join it becomes a new request of the same title.
pub fn drop_one(c: &Connection, request: i64) -> Out<()> {
    run(c, "UPDATE proposals SET title = (SELECT title FROM requests WHERE id = ?1), area = (SELECT area FROM requests WHERE id = ?1) WHERE request_id = ?1 AND kind = 'attach'", [request])?;
    run(c, "UPDATE proposals SET kind = 'new', request_id = NULL, reason = '' WHERE request_id = ?1 AND kind = 'attach' AND state <> 'approved'", [request])?;
    run(c, "DELETE FROM requests WHERE id = ?1", [request])?;
    Ok(())
}

pub struct Merge {
    pub from: String,
    pub into: String,
    pub moves: i64,
    pub votes: i64,
    pub revenue: i64,
    pub unknown: i64,
}

/// What `into` would be once `from` is part of it.
pub fn merge_look(c: &Connection, into: i64, from: i64) -> Out<Merge> {
    if into == from {
        return Err(user("error.same_request"));
    }
    let title = |id: i64| -> Out<String> { one(c, "SELECT title FROM requests WHERE id = ?1", [id], |r| r.get(0))?.ok_or_else(|| user("error.no_request")) };
    let (into_title, from_title) = (title(into)?, title(from)?);
    let said: Vec<Said> = all(c, &format!("{SAID} WHERE e.request_id IN (?1, ?2)"), [into, from], |r| said_of(r).map(|x| x.1))?;
    let mut row = Row { id: into, title: String::new(), body: String::new(), status: String::new(), area: String::new(), votes: 0, revenue: 0, unknown: 0, companies: 0, must: 0, evidence: 0, last_at: None, created_at: 0 };
    count_up(&mut row, &said);
    let moves = count(c, "SELECT count(*) FROM evidence WHERE request_id = ?1", [from])?;
    Ok(Merge { from: from_title, into: into_title, moves, votes: row.votes, revenue: row.revenue, unknown: row.unknown })
}

pub fn merge(app: &App, into: i64, from: i64) -> Out<Value> {
    let mut c = app.db()?;
    let c = c.transaction()?;
    let look = merge_look(&c, into, from)?;
    let (body, sample): (String, bool) = c.query_row("SELECT body, sample FROM requests WHERE id = ?1", [from], |r| Ok((r.get(0)?, r.get(1)?)))?;
    for (id, quote, person, company) in all(&c, "SELECT id, quote, person, company_id FROM evidence WHERE request_id = ?1 ORDER BY id", [from], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<i64>>(3)?)))? {
        if has_same(&c, into, &quote, &person, company, 0)? {
            run(&c, "DELETE FROM evidence WHERE id = ?1", [id])?;
        } else {
            run(&c, "UPDATE evidence SET request_id = ?2 WHERE id = ?1", [id, into])?;
        }
    }
    run(&c, "UPDATE proposals SET request_id = ?2, reason = CASE WHEN kind = 'attach' THEN '' ELSE reason END WHERE request_id = ?1", [from, into])?;
    run(&c, "UPDATE requests SET sample = sample AND ?2 WHERE id = ?1", params![into, sample])?;
    crate::inbox::fold(&c, into)?;
    note(&c, into, "merged", &json!({ "title": look.from, "body": body }).to_string(), "")?;
    run(&c, "DELETE FROM requests WHERE id = ?1", [from])?;
    touched(&c, into)?;
    c.commit()?;
    Ok(json!({ "id": into, "title": look.into, "moved": look.moves, "votes": look.votes, "revenue": look.revenue }))
}

/// Requests by order and filter: `{total, rows}`, each with its place among them.
pub fn list(c: &Connection, args: &Value) -> Rpc {
    let sorted_by = given(args, "sort").filter(|v| !v.is_empty()).unwrap_or_else(|| "votes".into());
    word(&sorted_by, &SORTS, "sort")?;
    let status = given(args, "status").filter(|v| !v.is_empty()).unwrap_or_else(|| "active".into());
    if !["active", "all"].contains(&status.as_str()) {
        word(&status, &STATUSES, "status")?;
    }
    let (area, q) = (squeeze(&s(args, "area")).to_lowercase(), s(args, "q").to_lowercase());
    let mut rows = rows(c)?;
    rows.retain(|r| {
        (match status.as_str() {
            "active" => r.is_open(),
            "all" => true,
            x => r.status == x,
        }) && (area.is_empty() || r.area.to_lowercase() == area)
            && (q.is_empty() || r.title.to_lowercase().contains(&q) || r.body.to_lowercase().contains(&q))
    });
    sort(&mut rows, &sorted_by);
    let total = rows.len();
    let limit = args["limit"].as_u64().map_or(usize::MAX, |n| n.clamp(1, 100) as usize);
    let rows: Vec<Value> = rows
        .iter()
        .enumerate()
        .take(limit)
        .map(|(i, r)| {
            let mut v = r.json();
            v["rank"] = json!(i + 1);
            v
        })
        .collect();
    Ok(json!({ "total": total, "rows": rows }))
}

pub fn similar(c: &Connection, title: &str, but: Option<i64>) -> Out<Vec<Value>> {
    if title.chars().filter(|x| x.is_alphanumeric()).count() < 2 {
        return Ok(vec![]);
    }
    let mut found: Vec<(f64, Row)> = rows(c)?.into_iter().filter(|r| Some(r.id) != but).map(|r| (calc::alike(title, &r.title), r)).filter(|x| x.0 >= 0.3).collect();
    found.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.votes.cmp(&a.1.votes)));
    Ok(found.iter().take(5).map(|(n, r)| json!({ "id": r.id, "title": r.title, "votes": r.votes, "status": r.status, "alike": (n * 100.0).round() / 100.0 })).collect())
}

pub fn get(app: &App, c: &Connection, request: i64) -> Rpc {
    let row = rows(c)?.into_iter().find(|r| r.id == request).ok_or_else(|| user("error.no_request"))?;
    let mut v = row.json();
    let (summary, old): (Option<String>, bool) = c.query_row("SELECT summary, summary_old FROM requests WHERE id = ?1", [request], |r| Ok((r.get(0)?, r.get(1)?)))?;
    v["summary"] = summary.and_then(|x| serde_json::from_str(&x).ok()).unwrap_or(Value::Null);
    v["summary_old"] = json!(old && !v["summary"].is_null());
    v["summary_state"] = json!(app.summing(request));
    v["evidence"] = json!(all(c, "SELECT e.id, e.quote, e.person, e.company_id, c.name, c.revenue, e.priority, e.kind, e.text_id, e.row_no, e.said_at
        FROM evidence e LEFT JOIN companies c ON c.id = e.company_id WHERE e.request_id = ?1 ORDER BY e.said_at DESC, e.id DESC", [request], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "quote": r.get::<_, String>(1)?, "person": r.get::<_, String>(2)?, "company_id": r.get::<_, Option<i64>>(3)?,
            "company": r.get::<_, Option<String>>(4)?, "revenue": r.get::<_, Option<i64>>(5)?, "priority": r.get::<_, String>(6)?, "kind": r.get::<_, String>(7)?,
            "text_id": r.get::<_, Option<i64>>(8)?, "row": r.get::<_, Option<i64>>(9)?, "at": r.get::<_, i64>(10)? }))
    })?);
    v["history"] = json!(all(c, "SELECT at, what, was, now FROM history WHERE request_id = ?1 ORDER BY at DESC, id DESC", [request], |r| {
        let (what, was): (String, String) = (r.get(1)?, r.get(2)?);
        let was = if what == "merged" { serde_json::from_str(&was).unwrap_or(Value::Null) } else { json!(was) };
        Ok(json!({ "at": r.get::<_, i64>(0)?, "what": what, "was": was, "now": r.get::<_, String>(3)? }))
    })?);
    Ok(v)
}

fn update(app: &App, args: &Value) -> Rpc {
    let request = id(args, "id")?;
    let mut c = app.db()?;
    let c = c.transaction()?;
    must_exist(&c, request)?;
    if let Some(title) = given(args, "title") {
        let title = clip(&squeeze(&title), TITLE);
        if title.is_empty() {
            return Err(user("error.need_title"));
        }
        run(&c, "UPDATE requests SET title = ?2 WHERE id = ?1", params![request, title])?;
    }
    if let Some(body) = given(args, "body") {
        run(&c, "UPDATE requests SET body = ?2 WHERE id = ?1", params![request, clip(&body, BODY)])?;
    }
    if let Some(name) = given(args, "area") {
        // Its own area does not count as one in use, so that its case can be changed.
        run(&c, "UPDATE requests SET area = '' WHERE id = ?1", [request])?;
        run(&c, "UPDATE requests SET area = ?2 WHERE id = ?1", params![request, area(&c, &name)?])?;
    }
    if let Some(status) = given(args, "status") {
        word(&status, &STATUSES, "status")?;
        let was: String = c.query_row("SELECT status FROM requests WHERE id = ?1", [request], |r| r.get(0))?;
        if was != status {
            run(&c, "UPDATE requests SET status = ?2 WHERE id = ?1", params![request, status])?;
            note(&c, request, "status", &was, &status)?;
        }
    }
    run(&c, "UPDATE requests SET updated_at = ?2 WHERE id = ?1", params![request, now()])?;
    c.commit()?;
    get(app, &app.db()?, request)
}

fn add_evidence(app: &App, args: &Value) -> Rpc {
    let request = id(args, "id")?;
    let mut c = app.db()?;
    let c = c.transaction()?;
    must_exist(&c, request)?;
    let added = put_typed(&c, request, args)?;
    c.commit()?;
    if !added {
        return Err(user("error.same_evidence"));
    }
    get(app, &app.db()?, request)
}

fn put_typed(c: &Connection, request: i64, args: &Value) -> Out<bool> {
    let quote = clip(&s(args, "quote"), QUOTE);
    if quote.is_empty() {
        return Err(user("error.need_quote"));
    }
    let e = Piece {
        quote,
        person: clip(&squeeze(&s(args, "person")), PERSON),
        company: companies::find_or_make(c, &s(args, "company"), None, false)?,
        priority: word(&s(args, "priority"), &PRIORITIES, "priority")?,
        kind: String::new(),
        text: None,
        row: None,
        proposal: None,
        at: now(),
        sample: false,
    };
    put(c, request, &e)
}

fn request_of(c: &Connection, evidence: i64) -> Out<i64> {
    one(c, "SELECT request_id FROM evidence WHERE id = ?1", [evidence], |r| r.get(0))?.ok_or_else(|| user("error.no_evidence"))
}

fn update_evidence(app: &App, args: &Value) -> Rpc {
    let evidence = id(args, "evidence_id")?;
    let mut c = app.db()?;
    let c = c.transaction()?;
    let request = request_of(&c, evidence)?;
    let (mut quote, mut person, mut company, mut priority): (String, String, Option<i64>, String) =
        c.query_row("SELECT quote, person, company_id, priority FROM evidence WHERE id = ?1", [evidence], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
    if let Some(v) = given(args, "quote") {
        quote = clip(&v, QUOTE);
        if quote.is_empty() {
            return Err(user("error.need_quote"));
        }
    }
    if let Some(v) = given(args, "person") {
        person = clip(&squeeze(&v), PERSON);
    }
    if let Some(v) = given(args, "company") {
        company = companies::find_or_make(&c, &v, None, false)?;
    }
    if let Some(v) = given(args, "priority") {
        priority = word(&v, &PRIORITIES, "priority")?;
    }
    if has_same(&c, request, &quote, &person, company, evidence)? {
        return Err(user("error.same_evidence"));
    }
    run(&c, "UPDATE evidence SET quote = ?2, person = ?3, company_id = ?4, priority = ?5 WHERE id = ?1", params![evidence, quote, person, company, priority])?;
    touched(&c, request)?;
    c.commit()?;
    get(app, &app.db()?, request)
}

/// To another request, or to a new one when `to` is left out.
fn move_evidence(app: &App, args: &Value) -> Rpc {
    let evidence = id(args, "evidence_id")?;
    let mut c = app.db()?;
    let c = c.transaction()?;
    let from = request_of(&c, evidence)?;
    let (quote, person, company, sample): (String, String, Option<i64>, bool) =
        c.query_row("SELECT quote, person, company_id, sample FROM evidence WHERE id = ?1", [evidence], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
    let to = match args["to"].as_i64() {
        Some(to) => {
            must_exist(&c, to)?;
            to
        }
        None => {
            let area: String = c.query_row("SELECT area FROM requests WHERE id = ?1", [from], |r| r.get(0))?;
            create(&c, &given(args, "title").filter(|t| !t.is_empty()).unwrap_or_else(|| calc::title_of(&quote)), "", &area, sample)?
        }
    };
    if to == from {
        return Err(user("error.same_request"));
    }
    if has_same(&c, to, &quote, &person, company, 0)? {
        run(&c, "DELETE FROM evidence WHERE id = ?1", [evidence])?;
    } else {
        run(&c, "UPDATE evidence SET request_id = ?2 WHERE id = ?1", [evidence, to])?;
    }
    touched(&c, from)?;
    touched(&c, to)?;
    let title: String = c.query_row("SELECT title FROM requests WHERE id = ?1", [to], |r| r.get(0))?;
    c.commit()?;
    Ok(json!({ "from": from, "to": to, "title": title }))
}

/// Problem, differences and questions as they go to the end of a description.
fn summary_text(app: &App, v: &Value) -> String {
    let list = |key: &str, rows: Vec<&str>| if rows.is_empty() { String::new() } else { format!("\n\n{}\n{}", app.t(key, &[]), rows.iter().map(|r| format!("- {r}")).collect::<Vec<_>>().join("\n")) };
    let of = |k: &str, get: fn(&Value) -> Option<&str>| v[k].as_array().map(|a| a.iter().filter_map(get).collect::<Vec<_>>()).unwrap_or_default();
    format!("{}{}{}", v["problem"].as_str().unwrap_or_default(), list("detail.splits", of("splits", |x| x["text"].as_str())), list("detail.questions", of("questions", Value::as_str)))
}

pub fn keep_summary(app: &App, request: i64) -> Rpc {
    let c = app.db()?;
    let (body, summary): (String, Option<String>) = one(&c, "SELECT body, summary FROM requests WHERE id = ?1", [request], |r| Ok((r.get(0)?, r.get(1)?)))?.ok_or_else(|| user("error.no_request"))?;
    let summary = summary.and_then(|x| serde_json::from_str::<Value>(&x).ok()).ok_or_else(|| user("error.no_summary"))?;
    let text = summary_text(app, &summary);
    if body.contains(&text) {
        return get(app, &c, request);
    }
    let body = if body.is_empty() { text } else { format!("{body}\n\n{text}") };
    if body.chars().count() > BODY {
        return Err(user("error.body_long"));
    }
    run(&c, "UPDATE requests SET body = ?2, updated_at = ?3 WHERE id = ?1", params![request, body, now()])?;
    get(app, &c, request)
}

pub fn call(app: &Arc<App>, m: &str, args: &Value) -> Rpc {
    let c = || app.db();
    match m {
        "list" => list(&c()?, args),
        "get" => get(app, &c()?, id(args, "id")?),
        "similar" => Ok(json!(similar(&c()?, &s(args, "title"), args["but"].as_i64())?)),
        "add" => {
            let mut c = c()?;
            let tx = c.transaction()?;
            let request = create(&tx, &s(args, "title"), &s(args, "body"), &s(args, "area"), false)?;
            for e in args["evidence"].as_array().into_iter().flatten() {
                put_typed(&tx, request, e)?;
            }
            tx.commit()?;
            get(app, &c, request)
        }
        "update" => update(app, args),
        "add_evidence" => add_evidence(app, args),
        "update_evidence" => update_evidence(app, args),
        "move_evidence" => move_evidence(app, args),
        "remove_evidence" => {
            let c = c()?;
            let request = request_of(&c, id(args, "evidence_id")?)?;
            run(&c, "DELETE FROM evidence WHERE id = ?1", [id(args, "evidence_id")?])?;
            touched(&c, request)?;
            get(app, &c, request)
        }
        "merge_look" => {
            let look = merge_look(&c()?, id(args, "into")?, id(args, "from")?)?;
            Ok(json!({ "from": look.from, "into": look.into, "moves": look.moves, "votes": look.votes, "revenue": look.revenue, "revenue_unknown": look.unknown }))
        }
        "merge" => merge(app, id(args, "into")?, id(args, "from")?),
        "remove" => {
            let mut c = c()?;
            let c = c.transaction()?;
            must_exist(&c, id(args, "id")?)?;
            drop_one(&c, id(args, "id")?)?;
            c.commit()?;
            Ok(json!({ "removed": args["id"] }))
        }
        "summarize" => crate::ai::summarize(app, id(args, "id")?),
        "keep_summary" => keep_summary(app, id(args, "id")?),
        _ => Err(Fault(NOT_FOUND, format!("method not found: requests.{m}"))),
    }
}
