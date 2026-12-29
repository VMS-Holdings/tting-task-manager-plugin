//! Texts people put in, and the proposals the AI made of them.
use crate::app::App;
use crate::calc::{self, clip, now, squeeze, title_of};
use crate::companies;
use crate::db::{all, count, one, run};
use crate::read::{self, Csv, CsvRow};
use crate::requests::{self, AREA, KINDS, PERSON, Piece, TITLE};
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, given, id, ids, s, user, word, yes};
use crate::{ai, samples};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::Arc;

pub const METHODS: &[&str] = &[
    "list", "texts", "text", "csv", "read", "resume", "stop", "approve", "attach", "as_new", "edit", "discard", "restore", "undo", "remove_evidence", "remove_text",
];

fn quotes(c: &Connection, proposal: i64) -> Out<Vec<Value>> {
    Ok(all(c, "SELECT id, quote, person, company, priority, kind, text_id, row_no, said_at FROM quotes WHERE proposal_id = ?1 ORDER BY id", [proposal], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "quote": r.get::<_, String>(1)?, "person": r.get::<_, String>(2)?, "company": r.get::<_, String>(3)?, "priority": r.get::<_, String>(4)?,
            "kind": r.get::<_, String>(5)?, "text_id": r.get::<_, Option<i64>>(6)?, "row": r.get::<_, Option<i64>>(7)?, "at": r.get::<_, i64>(8)? }))
    })?)
}

/// Waiting proposals, or the ones a person dealt with, the latest first.
pub fn list(c: &Connection, waiting: bool) -> Out<Vec<Value>> {
    let sql = format!(
        "SELECT p.id, p.kind, p.state, p.title, p.body, p.area, p.reason, p.request_id, r.title, r.status, p.updated_at FROM proposals p LEFT JOIN requests r ON r.id = p.request_id
        WHERE p.state {} 'waiting' ORDER BY p.updated_at DESC, p.id DESC LIMIT 300",
        if waiting { "=" } else { "<>" }
    );
    let mut rows = all(c, &sql, [], |r| {
        let request = r.get::<_, Option<i64>>(7)?;
        Ok(json!({ "id": r.get::<_, i64>(0)?, "kind": r.get::<_, String>(1)?, "state": r.get::<_, String>(2)?, "title": r.get::<_, String>(3)?, "body": r.get::<_, String>(4)?,
            "area": r.get::<_, String>(5)?, "reason": r.get::<_, String>(6)?,
            "request": if request.is_some() { json!({ "id": request, "title": r.get::<_, Option<String>>(8)?, "status": r.get::<_, Option<String>>(9)? }) } else { Value::Null },
            "at": r.get::<_, i64>(10)? }))
    })?;
    for p in &mut rows {
        p["evidence"] = json!(quotes(c, p["id"].as_i64().unwrap_or_default())?);
    }
    Ok(rows)
}

fn numbers(json_text: &str) -> Vec<i64> {
    serde_json::from_str(json_text).unwrap_or_default()
}

pub fn texts(c: &Connection) -> Out<Vec<Value>> {
    Ok(all(c, "SELECT id, kind, name, substr(body, 1, 200), rows, person, company, state, done, total, attached, made, hit_rows, dropped, created_at FROM texts ORDER BY id DESC LIMIT 200", [], |r| {
        let rows: Option<Vec<CsvRow>> = r.get::<_, Option<String>>(4)?.and_then(|x| serde_json::from_str(&x).ok());
        let head = rows.as_ref().and_then(|x| x.first()).map(|x| clip(&squeeze(&x.body), 120)).unwrap_or_else(|| clip(&squeeze(&r.get::<_, String>(3).unwrap_or_default()), 120));
        let (attached, made, hits) = (numbers(&r.get::<_, String>(10)?), numbers(&r.get::<_, String>(11)?), numbers(&r.get::<_, String>(12)?));
        Ok(json!({ "id": r.get::<_, i64>(0)?, "kind": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?, "head": head, "rows": rows.as_ref().map(Vec::len),
            "person": r.get::<_, String>(5)?, "company": r.get::<_, String>(6)?, "state": r.get::<_, String>(7)?, "done": r.get::<_, i64>(8)?, "total": r.get::<_, i64>(9)?,
            "attached": attached.len(), "made": made.len(), "quiet_rows": rows.map(|x| x.len().saturating_sub(hits.len())), "dropped": r.get::<_, i64>(13)?, "at": r.get::<_, i64>(14)? }))
    })?)
}

fn text(c: &Connection, text: i64) -> Rpc {
    one(c, "SELECT kind, name, body, rows, created_at FROM texts WHERE id = ?1", [text], |r| {
        let rows: Option<Value> = r.get::<_, Option<String>>(3)?.and_then(|x| serde_json::from_str(&x).ok());
        Ok(json!({ "id": text, "kind": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)?, "body": r.get::<_, String>(2)?, "rows": rows, "at": r.get::<_, i64>(4)? }))
    })?
    .ok_or_else(|| user("error.no_text"))
}

/// Rows of files that were read before. Rows a stopped reading never got to do not count.
fn seen(c: &Connection) -> Out<HashSet<(String, String, String)>> {
    let mut out = HashSet::new();
    for (rows, done) in all(c, "SELECT rows, done FROM texts WHERE rows IS NOT NULL", [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
        let rows: Vec<CsvRow> = serde_json::from_str(&rows).unwrap_or_default();
        let upto = read::row_pieces(&rows).get(..done as usize).and_then(|p| p.last().map(|x| x.end)).unwrap_or(0);
        out.extend(rows[..upto].iter().map(CsvRow::key));
    }
    Ok(out)
}

/// What a file holds, with the columns as mapped or as guessed.
fn csv(app: &App, args: &Value) -> Rpc {
    let csv = Csv::read(args["csv"].as_str().unwrap_or_default()).map_err(user)?;
    let map = if args["map"].is_object() { args["map"].clone() } else { csv.guess() };
    let (rows, blank, bad) = csv.picked(&map, "chat", &app.env().texts);
    let known = seen(&app.db()?)?;
    let preview: Vec<&Vec<String>> = csv.rows.iter().take(5).collect();
    Ok(json!({ "heads": csv.heads, "map": map, "preview": preview, "rows": rows.len(), "blank": blank, "bad_money": bad, "over": csv.over, "seen": rows.iter().filter(|r| known.contains(&r.key())).count() }))
}

/// Keeps the text, then reads it in the background. A text that was read before is only read when `again` is true.
pub fn read(app: &Arc<App>, args: &Value) -> Rpc {
    if app.reading().is_some() {
        return Err(user("error.reading"));
    }
    let kind = word(&given(args, "kind").filter(|k| !k.is_empty()).unwrap_or_else(|| "chat".into()), &KINDS, "kind")?;
    let mut c = app.db()?;
    let again = yes(args, "again");
    let (mut blank, mut skipped) = (0, 0);
    let text = if args["csv"].is_string() {
        let csv = Csv::read(args["csv"].as_str().unwrap_or_default()).map_err(user)?;
        let map = if args["map"].is_object() { args["map"].clone() } else { csv.guess() };
        let (mut rows, none, _) = csv.picked(&map, &kind, &app.env().texts);
        if rows.is_empty() {
            return Err(user("error.file_empty"));
        }
        blank = none;
        if !again {
            let known = seen(&c)?;
            let before = rows.len();
            rows.retain(|r| !known.contains(&r.key()));
            skipped = before - rows.len();
            if rows.is_empty() {
                return Ok(json!({ "already": true, "rows": skipped }));
            }
        }
        let tx = c.transaction()?;
        for r in &rows {
            if let (Some(company), Some(_)) = (companies::by_name(&tx, &r.company)?.filter(|_| !r.company.is_empty()), r.revenue) {
                run(&tx, "UPDATE companies SET revenue = ?2 WHERE id = ?1 AND revenue IS NULL", params![company, r.revenue])?;
            }
        }
        run(&tx, "INSERT INTO texts (kind, name, rows, total, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![kind, clip(&s(args, "name"), 200), serde_json::to_string(&rows).unwrap_or_default(), read::row_pieces(&rows).len() as i64, now()])?;
        let text = tx.last_insert_rowid();
        tx.commit()?;
        text
    } else {
        let body = args["text"].as_str().unwrap_or_default().replace("\r\n", "\n").trim().to_string();
        if body.is_empty() {
            return Err(user("error.need_text"));
        }
        if body.chars().count() > read::PASTE {
            return Err(user("error.text_long"));
        }
        let flat = squeeze(&body);
        let before = all(&c, "SELECT id, body, state FROM texts WHERE rows IS NULL ORDER BY id DESC", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
        if let Some((old, _, state)) = before.iter().find(|x| squeeze(&x.1) == flat).filter(|_| !again) {
            // The reading of it did not finish: go on where it stopped.
            if state != "done" {
                ai::start(app, *old)?;
                return Ok(json!({ "id": old, "started": true, "resumed": true }));
            }
            return Ok(json!({ "already": true, "id": old }));
        }
        let (person, company) = (clip(&squeeze(&s(args, "person")), PERSON), clip(&squeeze(&s(args, "company")), 80));
        let sample = person.is_empty() && company.is_empty() && samples::is_text(&flat);
        run(&c, "INSERT INTO texts (kind, name, body, person, company, total, created_at, sample) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![kind, clip(&s(args, "name"), 200), body, person, company, read::pieces(&body).len() as i64, now(), sample])?;
        c.last_insert_rowid()
    };
    ai::start(app, text)?;
    Ok(json!({ "id": text, "started": true, "blank": blank, "skipped": skipped }))
}

struct Proposal {
    kind: String,
    state: String,
    request: Option<i64>,
    made: Option<i64>,
    title: String,
    body: String,
    area: String,
}

fn proposal(c: &Connection, id: i64) -> Out<Proposal> {
    one(c, "SELECT kind, state, request_id, made_id, title, body, area FROM proposals WHERE id = ?1", [id], |r| {
        Ok(Proposal { kind: r.get(0)?, state: r.get(1)?, request: r.get(2)?, made: r.get(3)?, title: r.get(4)?, body: r.get(5)?, area: r.get(6)? })
    })?
    .ok_or_else(|| user("error.no_proposal"))
}

fn in_state(p: &Proposal, state: &str) -> Out<()> {
    if p.state == state { Ok(()) } else { Err(user(format!("error.not_{state}"))) }
}

/// One waiting card per request: the older cards' evidence joins the latest.
pub fn fold(c: &Connection, request: i64) -> Out<()> {
    let cards = all(c, "SELECT id FROM proposals WHERE kind = 'attach' AND state = 'waiting' AND request_id = ?1 ORDER BY updated_at DESC, id DESC", [request], |r| r.get::<_, i64>(0))?;
    let Some((keep, rest)) = cards.split_first() else { return Ok(()) };
    for card in rest {
        for q in all(c, "SELECT id, quote, person, company FROM quotes WHERE proposal_id = ?1 ORDER BY id", [card], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))? {
            if !on_card(c, *keep, &q.1, &q.2, &q.3)? {
                run(c, "UPDATE quotes SET proposal_id = ?2 WHERE id = ?1", [q.0, *keep])?;
            }
        }
        run(c, "UPDATE proposals SET sample = sample AND (SELECT sample FROM proposals WHERE id = ?2) WHERE id = ?1", [keep, card])?;
        run(c, "DELETE FROM proposals WHERE id = ?1", [card])?;
    }
    Ok(())
}

/// Whether the card already holds these words of the same person and company.
pub fn on_card(c: &Connection, card: i64, quote: &str, person: &str, company: &str) -> Out<bool> {
    let found = all(c, "SELECT quote, person, company FROM quotes WHERE proposal_id = ?1", [card], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
    Ok(found.iter().any(|(q, p, k)| squeeze(q) == squeeze(quote) && calc::person_key(p) == calc::person_key(person) && calc::company_key(k) == calc::company_key(company)))
}

/// Puts the evidence of a card into its request, made first when it is a new one. Returns the request.
fn approve_one(c: &Connection, card: i64) -> Out<i64> {
    let p = proposal(c, card)?;
    in_state(&p, "waiting")?;
    let sample: bool = c.query_row("SELECT sample FROM proposals WHERE id = ?1", [card], |r| r.get(0))?;
    let (request, made) = match p.request {
        Some(r) if p.kind == "attach" => (r, None),
        _ => {
            let r = requests::create(c, &p.title, &p.body, &p.area, sample)?;
            (r, Some(r))
        }
    };
    let pieces = all(c, "SELECT quote, person, company, revenue, priority, kind, text_id, row_no, said_at, sample FROM quotes WHERE proposal_id = ?1 ORDER BY id", [card], |r| {
        Ok((r.get::<_, String>(2)?, r.get::<_, Option<i64>>(3)?, Piece { quote: r.get(0)?, person: r.get(1)?, company: None, priority: r.get(4)?, kind: r.get(5)?, text: r.get(6)?, row: r.get(7)?, proposal: Some(card), at: r.get(8)?, sample: r.get(9)? }))
    })?;
    for (company, revenue, mut e) in pieces {
        e.company = companies::find_or_make(c, &company, revenue, e.sample)?;
        requests::put(c, request, &e)?;
    }
    run(c, "UPDATE proposals SET state = 'approved', request_id = ?2, made_id = ?3, updated_at = ?4 WHERE id = ?1", params![card, request, made, now()])?;
    Ok(request)
}

/// Approves cards and tells how each request moved: votes and place by votes among the open ones.
pub fn approve(app: &App, cards: &[i64]) -> Rpc {
    let mut c = app.db()?;
    let c = c.transaction()?;
    let look = |c: &Connection| -> Out<_> {
        let mut rows = requests::rows(c)?;
        let ranks = requests::ranks(&mut rows);
        Ok((rows, ranks))
    };
    let (before, ranks_before) = look(&c)?;
    let mut touched = vec![];
    for card in cards {
        let request = approve_one(&c, *card)?;
        if !touched.contains(&request) {
            touched.push(request);
        }
    }
    let (after, ranks_after) = look(&c)?;
    c.commit()?;
    let mut changes: Vec<Value> = touched
        .iter()
        .filter_map(|id| {
            let now_is = after.iter().find(|r| r.id == *id)?;
            let was = before.iter().find(|r| r.id == *id);
            Some(json!({ "id": id, "title": now_is.title, "status": now_is.status, "new": was.is_none(), "votes": { "before": was.map(|r| r.votes), "after": now_is.votes },
                "revenue": { "before": was.map(|r| r.revenue), "after": now_is.revenue }, "rank": { "before": ranks_before.get(id), "after": ranks_after.get(id) } }))
        })
        .collect();
    let rise = |v: &Value| if v["new"] == true { i64::MIN } else { v["rank"]["before"].as_i64().unwrap_or(0) - v["rank"]["after"].as_i64().unwrap_or(0) };
    changes.sort_by_key(|v| std::cmp::Reverse(rise(v)));
    Ok(json!({ "approved": cards, "changes": changes }))
}

fn undo_one(c: &Connection, card: i64) -> Out<()> {
    let p = proposal(c, card)?;
    in_state(&p, "approved")?;
    let Some(request) = p.request else { return Err(user("error.request_gone")) };
    let hit = all(c, "SELECT DISTINCT request_id FROM evidence WHERE proposal_id = ?1", [card], |r| r.get::<_, i64>(0))?;
    run(c, "DELETE FROM evidence WHERE proposal_id = ?1", [card])?;
    for r in hit {
        requests::touched(c, r)?;
    }
    let target = (p.kind == "attach").then_some(request);
    run(c, "UPDATE proposals SET state = 'waiting', request_id = ?2, made_id = NULL, updated_at = ?3 WHERE id = ?1", params![card, target, now()])?;
    if let Some(made) = p.made
        && count(c, "SELECT count(*) FROM evidence WHERE request_id = ?1", [made])? == 0
    {
        // What the person changed in the request goes back to the card. A merged request is gone already.
        run(c, "UPDATE proposals SET (title, body, area) = (SELECT title, body, area FROM requests WHERE id = ?2) WHERE id = ?1 AND EXISTS (SELECT 1 FROM requests WHERE id = ?2)", [card, made])?;
        requests::drop_one(c, made)?;
    }
    if p.kind == "attach" {
        fold(c, request)?;
    }
    Ok(())
}

fn to_new(c: &Connection, card: i64, title: Option<String>, area: Option<String>) -> Out<()> {
    let p = proposal(c, card)?;
    in_state(&p, "waiting")?;
    let first: String = one(c, "SELECT quote FROM quotes WHERE proposal_id = ?1 ORDER BY id LIMIT 1", [card], |r| r.get(0))?.unwrap_or_default();
    let kept = if p.kind == "new" { p.title } else { title_of(&first) };
    let title = title.map(|t| clip(&squeeze(&t), TITLE)).filter(|t| !t.is_empty()).unwrap_or(kept);
    let area = area.map(|a| clip(&squeeze(&a), AREA)).unwrap_or(p.area);
    run(c, "UPDATE proposals SET reason = CASE WHEN kind = 'new' THEN reason ELSE '' END, kind = 'new', request_id = NULL, title = ?2, area = ?3 WHERE id = ?1", params![card, title, area])?;
    Ok(())
}

/// Changes several cards in one go: all of them, or none when one cannot be.
fn each(app: &App, args: &Value, f: impl Fn(&Connection, i64) -> Out<()>) -> Rpc {
    let cards = ids(args, "ids");
    if cards.is_empty() {
        return Err(user("error.no_proposal"));
    }
    let mut c = app.db()?;
    let c = c.transaction()?;
    for card in &cards {
        f(&c, *card)?;
    }
    c.commit()?;
    Ok(json!({ "ids": cards }))
}

fn remove_evidence(app: &App, quote: i64) -> Rpc {
    let mut c = app.db()?;
    let c = c.transaction()?;
    let card: i64 = one(&c, "SELECT proposal_id FROM quotes WHERE id = ?1", [quote], |r| r.get(0))?.ok_or_else(|| user("error.no_evidence"))?;
    in_state(&proposal(&c, card)?, "waiting")?;
    // The last one stays, so that the discarded card can be brought back.
    let last = count(&c, "SELECT count(*) FROM quotes WHERE proposal_id = ?1", [card])? == 1;
    if last {
        run(&c, "UPDATE proposals SET state = 'discarded', updated_at = ?2 WHERE id = ?1", params![card, now()])?;
    } else {
        run(&c, "DELETE FROM quotes WHERE id = ?1", [quote])?;
    }
    c.commit()?;
    Ok(json!({ "id": card, "discarded": last }))
}

pub fn call(app: &Arc<App>, m: &str, args: &Value) -> Rpc {
    match m {
        "list" => Ok(json!(list(&app.db()?, s(args, "state") != "handled")?)),
        "texts" => Ok(json!(texts(&app.db()?)?)),
        "text" => text(&app.db()?, id(args, "id")?),
        "csv" => csv(app, args),
        "read" => read(app, args),
        "resume" => {
            ai::start(app, id(args, "id")?)?;
            Ok(json!({ "id": args["id"], "started": true }))
        }
        "stop" => ai::stop(app),
        "approve" => {
            let cards = ids(args, "ids");
            if cards.is_empty() {
                return Err(user("error.no_proposal"));
            }
            approve(app, &cards)
        }
        "attach" => {
            let to = id(args, "to")?;
            each(app, args, |c, card| {
                in_state(&proposal(c, card)?, "waiting")?;
                if !requests::exists(c, to)? {
                    return Err(user("error.no_request"));
                }
                run(c, "UPDATE proposals SET reason = CASE WHEN kind = 'attach' AND request_id = ?2 THEN reason ELSE '' END, kind = 'attach', request_id = ?2 WHERE id = ?1", [card, to])?;
                // Several cards may go to one request, so they are put together once all are moved.
                Ok(())
            })?;
            let mut c = app.db()?;
            let c = c.transaction()?;
            fold(&c, to)?;
            c.commit()?;
            Ok(json!({ "ids": args["ids"], "to": to }))
        }
        "as_new" => each(app, args, |c, card| to_new(c, card, given(args, "title"), given(args, "area"))),
        "edit" => {
            let (title, body, area) = (given(args, "title"), given(args, "body"), given(args, "area"));
            let c = app.db()?;
            let card = id(args, "id")?;
            to_new(&c, card, title, area)?;
            if let Some(body) = body {
                run(&c, "UPDATE proposals SET body = ?2 WHERE id = ?1", params![card, clip(&body, requests::BODY)])?;
            }
            Ok(json!({ "ids": [card] }))
        }
        "discard" => each(app, args, |c, card| {
            in_state(&proposal(c, card)?, "waiting")?;
            run(c, "UPDATE proposals SET state = 'discarded', updated_at = ?2 WHERE id = ?1", params![card, now()])?;
            Ok(())
        }),
        "restore" => each(app, args, |c, card| {
            let p = proposal(c, card)?;
            in_state(&p, "discarded")?;
            run(c, "UPDATE proposals SET state = 'waiting', updated_at = ?2 WHERE id = ?1", params![card, now()])?;
            p.request.map_or(Ok(()), |r| fold(c, r))
        }),
        "undo" => each(app, args, undo_one),
        "remove_evidence" => remove_evidence(app, id(args, "quote_id")?),
        "remove_text" => {
            let text = id(args, "id")?;
            ai::stop_if(app, text)?;
            if run(&app.db()?, "DELETE FROM texts WHERE id = ?1", [text])? == 0 {
                return Err(user("error.no_text"));
            }
            Ok(json!({ "removed": text }))
        }
        _ => Err(Fault(NOT_FOUND, format!("method not found: inbox.{m}"))),
    }
}
