//! The one draft: what a person wrote and the entries read from it, kept until they are added or thrown away.
//! Only what was read and corrected is kept. What depends on the entries and subjects of now is worked out at every look.
use crate::app::App;
use crate::clock::{self, Ctx};
use crate::db;
use crate::entries::{self, MEMO_MAX};
use crate::reader;
use crate::rpc::{Out, Rpc, Wrong, clip, ids, line, s, user, wrong};
use crate::subjects::{self, NAME_MAX, Subject, same};
use rusqlite::Connection;
use serde_json::{Value, json};

const TEXT_MAX: usize = 2000;

pub struct Row {
    pub on: bool,
    pub start: i64,
    /// Empty until the person says how long it was.
    pub secs: Option<i64>,
    /// As written. A subject of this name may not be there yet.
    pub subject: String,
    pub memo: String,
    pub quote: String,
    pub checks: Vec<Value>,
}

impl Row {
    fn of(v: &Value) -> Self {
        Row {
            on: v["on"] == true,
            start: v["start"].as_i64().unwrap_or(0),
            secs: v["secs"].as_i64(),
            subject: s(v, "subject"),
            memo: s(v, "memo"),
            quote: s(v, "quote"),
            checks: v["checks"].as_array().cloned().unwrap_or_default(),
        }
    }

    fn kept(&self) -> Value {
        json!({ "on": self.on, "start": self.start, "secs": self.secs, "subject": self.subject, "memo": self.memo, "quote": self.quote, "checks": self.checks })
    }

    /// Why it cannot be added.
    pub fn bad(&self, ctx: &Ctx) -> Option<&'static str> {
        match self.secs {
            None => Some("bad.no_length"),
            Some(secs) => entries::limits(ctx, self.start, secs).map(|(_, key)| key),
        }
    }

    fn goes_in(&self, ctx: &Ctx) -> bool {
        self.on && self.bad(ctx).is_none()
    }

    fn subject<'a>(&self, all: &'a [Subject]) -> Option<&'a Subject> {
        all.iter().find(|x| !self.subject.is_empty() && same(&x.name) == same(&self.subject))
    }

    /// Whether the same subject, start and end are an entry already.
    pub fn is_there(&self, c: &Connection, all: &[Subject]) -> Out<bool> {
        let (Some(secs), subject) = (self.secs, self.subject(all)) else { return Ok(false) };
        if subject.is_none() && !self.subject.is_empty() {
            return Ok(false);
        }
        let day = clock::day_of(self.start);
        let span = (clock::floor(self.start), clock::floor(self.start + secs));
        let is = |e: &entries::Entry| e.subject_id == subject.map(|x| x.id) && (clock::floor(e.start), e.end.map(clock::floor)) == (span.0, Some(span.1));
        Ok(entries::between(c, day, day)?.iter().any(is))
    }
}

fn kept(c: &Connection) -> Out<(Value, Vec<Row>)> {
    let v = db::setting(c, "draft")?;
    let rows = v["rows"].as_array().into_iter().flatten().map(Row::of).collect();
    Ok((v, rows))
}

fn keep(c: &Connection, draft: &Value) -> Out<()> {
    db::put_setting(c, "draft", draft)?;
    Ok(db::bump(c)?)
}

/// The text alone, with no rows.
fn only_text(draft: &Value, state: &str) -> Value {
    json!({ "state": state, "text": draft["text"] })
}

fn row_json(c: &Connection, ctx: &Ctx, all: &[Subject], rows: &[Row], n: usize) -> Rpc {
    let row = &rows[n];
    let subject = row.subject(all);
    let day = clock::day_of(row.start);
    let end = row.secs.map(|secs| row.start + secs);
    let there = row.is_there(c, all)?;
    let others: Vec<(i64, i64)> = rows.iter().enumerate().filter(|(i, r)| *i != n && r.goes_in(ctx)).filter_map(|(_, r)| Some((r.start, r.start + r.secs?))).collect();
    // A row that is there already and stays out only meets itself.
    let overlap = match end {
        Some(end) if row.on || !there => entries::overlap(c, ctx, (row.start, end), None, &others)?,
        _ => 0,
    };
    Ok(json!({
        "row": n, "on": row.goes_in(ctx), "date": day.to_string(), "from": clock::hm(row.start), "to": end.map(clock::hm),
        "next_day": end.is_some_and(|e| clock::day_of(e) != day), "secs": row.secs, "length": row.secs.map_or(String::new(), |n| ctx.dur(n)),
        "subject": subject.map_or(&row.subject, |x| &x.name), "subject_id": subject.map(|x| x.id), "color": subject.map(|x| x.color),
        "is_new": subject.is_none() && !row.subject.is_empty(), "restores": subject.is_some_and(|x| x.archived),
        "memo": row.memo, "quote": row.quote, "checks": row.checks, "there": there, "overlap": overlap, "bad": row.bad(ctx),
    }))
}

pub fn json(c: &Connection, ctx: &Ctx) -> Rpc {
    let (v, rows) = kept(c)?;
    let all = subjects::list(c, ctx)?;
    let on: Vec<&Row> = rows.iter().filter(|r| r.goes_in(ctx)).collect();
    Ok(json!({
        "state": v["state"].as_str().unwrap_or("none"), "text": v["text"].as_str().unwrap_or_default(), "by": v["by"], "dropped": v["dropped"].as_u64().unwrap_or(0),
        "on": on.len(), "secs": on.iter().filter_map(|r| r.secs).sum::<i64>(),
        "rows": (0..rows.len()).map(|n| row_json(c, ctx, &all, &rows, n)).collect::<Out<Vec<_>>>()?,
    }))
}

/// Keeps what is being written. No other screen has to know, so the change is not counted.
pub fn keep_text(c: &Connection, text: &str) -> Rpc {
    let mut v = db::setting(c, "draft")?;
    if v.is_null() {
        v = json!({ "state": "none" });
    }
    v["text"] = json!(text);
    db::put_setting(c, "draft", &v)?;
    Ok(json!({}))
}

/// The same from an assistant: an open screen has to show it.
pub fn rewrite(c: &Connection, text: &str) -> Out<()> {
    if text.chars().count() > TEXT_MAX {
        return Err(user("error.too_long"));
    }
    if db::setting(c, "draft")?["state"] == "reading" {
        return Err(user("error.busy"));
    }
    keep_text(c, text)?;
    Ok(db::bump(c)?)
}

/// Notes that a text is being read and gives the number of the job. `Err` holds how many rows would be lost.
pub fn begin(c: &Connection, text: &str, replace: bool) -> Out<Result<String, usize>> {
    if text.trim().is_empty() {
        return Err(user("error.nothing"));
    }
    if text.chars().count() > TEXT_MAX {
        return Err(user("error.too_long"));
    }
    let (v, rows) = kept(c)?;
    if v["state"] == "reading" {
        return Err(user("error.busy"));
    }
    if !rows.is_empty() && !replace {
        return Ok(Err(rows.len()));
    }
    let job = clock::batch();
    keep(c, &json!({ "state": "reading", "text": text, "job": job }))?;
    Ok(Ok(job))
}

/// Reads the text of a job. What comes back after the job was stopped or replaced is dropped.
pub fn read(app: &App, job: &str, text: &str) {
    let work = || -> Out<()> {
        let mut c = app.db()?;
        let ctx = app.ctx();
        let found = reader::read(app, &c, &ctx, text);
        let tx = c.transaction()?;
        let (was, _) = kept(&tx)?;
        if was["job"] != json!(job) {
            return Ok(());
        }
        let next = match found {
            Ok(r) if !r.rows.is_empty() => {
                json!({ "state": "ready", "text": was["text"], "read": text, "by": r.by, "dropped": r.dropped, "rows": r.rows.iter().map(Row::kept).collect::<Vec<_>>() })
            }
            Ok(r) if r.by == "model" => json!({ "state": "nothing", "text": was["text"], "by": r.by, "dropped": r.dropped }),
            _ => only_text(&was, "failed"),
        };
        keep(&tx, &next)?;
        Ok(tx.commit()?)
    };
    if let Err(e) = work() {
        eprintln!("reading a text: {}", e.1);
        let _ = app.write(|c| recover(c).map(|()| Value::Null));
    }
}

pub fn stop(c: &Connection) -> Rpc {
    let (v, _) = kept(c)?;
    if v["state"] == "reading" {
        keep(c, &only_text(&v, "none"))?;
    }
    Ok(json!({}))
}

/// A reading that the app's end cut off.
pub fn recover(c: &Connection) -> Out<()> {
    let (v, _) = kept(c)?;
    if v["state"] == "reading" { keep(c, &only_text(&v, "failed")) } else { Ok(()) }
}

/// Puts the boxes of `set` into a row. A box that was corrected needs no check any more.
fn change(ctx: &Ctx, row: &mut Row, set: &Value) -> Result<(), Vec<Wrong>> {
    let given = |k: &str| set[k].as_str();
    let mut form = json!({ "date": clock::day_of(row.start).to_string(), "from": clock::hm(row.start) });
    // The day and the start first, so that an end given with them counts from the new start.
    for boxes in [&["date", "from"][..], &["to"], &["length"]] {
        let changed: Vec<&str> = boxes.iter().filter(|k| given(k).is_some()).copied().collect();
        for k in &changed {
            form[*k] = set[*k].clone();
        }
        if let Some(k) = changed.last() {
            (row.start, row.secs) = entries::fit(ctx, &form, row.secs, k)?;
        }
    }
    if let Some(name) = given("subject").map(line) {
        if name.chars().count() > NAME_MAX {
            return Err(vec![("subject", "bad.name_long")]);
        }
        row.subject = name;
    }
    if let Some(memo) = given("memo") {
        row.memo = clip(memo, MEMO_MAX);
    }
    let corrected = |k: &str| k != "row" && given(k).is_some();
    let any = ["date", "from", "to", "length", "subject", "memo"].into_iter().any(corrected);
    row.checks.retain(|check| match check["field"].as_str() {
        Some("row") => !any,
        Some(field) => !corrected(field),
        None => false,
    });
    if let Some(on) = set["on"].as_bool() {
        if let Some(key) = row.bad(ctx).filter(|_| on) {
            return Err(vec![("on", key)]);
        }
        row.on = on;
    }
    Ok(())
}

pub fn update(c: &Connection, ctx: &Ctx, n: Option<u64>, set: &Value) -> Rpc {
    let (mut v, mut rows) = kept(c)?;
    let row = n.and_then(|n| rows.get_mut(n as usize)).ok_or_else(|| user("error.gone"))?;
    if let Err(bad) = change(ctx, row, set) {
        return Ok(wrong(&bad));
    }
    v["rows"] = rows.iter().map(Row::kept).collect();
    keep(c, &v)?;
    Ok(json!({ "draft": json(c, ctx)? }))
}

/// Adds the checked rows as entries, with the subjects they need. A text that was changed after it was read stays, and comes back as `text`.
pub fn apply(c: &Connection, ctx: &Ctx) -> Rpc {
    let (v, rows) = kept(c)?;
    let chosen: Vec<&Row> = rows.iter().filter(|r| r.goes_in(ctx)).collect();
    if chosen.is_empty() {
        return Err(user("error.nothing_checked"));
    }
    let batch = clock::batch();
    let (mut total, mut restored) = (0, vec![]);
    for row in &chosen {
        let all = subjects::list(c, ctx)?;
        let subject_id = match row.subject(&all) {
            Some(x) => {
                if x.archived {
                    subjects::archive(c, ctx, x.id, false)?;
                    restored.push(x.id);
                }
                Some(x.id)
            }
            None if row.subject.is_empty() => None,
            None => Some(subjects::add(c, &row.subject, None, None, false, &batch)?),
        };
        let secs = row.secs.unwrap_or(0);
        entries::add(c, subject_id, &row.memo, (row.start, Some(row.start + secs)), "text", false, &batch)?;
        total += secs;
    }
    db::put_setting(c, "restored", &json!({ "batch": batch, "ids": restored }))?;
    db::put_setting(c, "wrote", &json!(true))?;
    let (now, read) = (s(&v, "text"), s(&v, "read"));
    let left = if now == read { "" } else { &now };
    keep(c, &if left.is_empty() { Value::Null } else { only_text(&v, "none") })?;
    Ok(json!({ "n": chosen.len(), "secs": total, "batch": batch, "text": left }))
}

pub fn discard(c: &Connection) -> Rpc {
    let (v, _) = kept(c)?;
    keep(c, &only_text(&v, "none"))?;
    Ok(json!({}))
}

/// Takes back what `apply` did. A subject made then stays when other entries use it by now.
pub fn undo(c: &Connection, batch: &str) -> Rpc {
    let n = c.execute("DELETE FROM entries WHERE batch = ?1 AND batch <> ''", [batch])?;
    c.execute("DELETE FROM subjects WHERE batch = ?1 AND batch <> '' AND id NOT IN (SELECT subject_id FROM entries WHERE subject_id IS NOT NULL)", [batch])?;
    let restored = db::setting(c, "restored")?;
    if restored["batch"] == json!(batch) {
        for id in ids(&restored, "ids") {
            c.execute("UPDATE subjects SET archived = 1 WHERE id = ?1", [id])?;
        }
        db::put_setting(c, "restored", &Value::Null)?;
    }
    db::bump(c)?;
    Ok(json!({ "n": n }))
}
