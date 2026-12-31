//! One change of the storage: every row it touches is remembered as it was, so that the change can be taken back while nothing else
//! has touched those rows since.
use crate::link;
use crate::rows::{self, Get, Names, Row};
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::{Connection, OptionalExtension};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{Env, db, now_ms, serde_json};
use std::collections::HashMap;

/// Undos kept: the screen offers one for a few seconds only.
const UNDOS: i64 = 30;

pub struct Change<'a> {
    pub c: &'a Connection,
    pub env: &'a Env,
    /// me or ai.
    pub by: &'static str,
    pub org: i64,
    /// The open month of the screen.
    pub month: String,
    /// Each row once, as it was before this change. None: there was none.
    before: Vec<(String, i64, Option<Row>)>,
    ids: HashMap<String, i64>,
}

fn has_rev(table: &str) -> bool {
    !matches!(table, "links" | "decisions" | "batches")
}

/// Parents after their children when rows go, and the other way round when they come back.
fn rank(table: &str) -> usize {
    ["links", "allocations", "services", "share_entries", "vouchers", "bank_txs", "card_payments", "approvals", "reported", "decisions", "members", "projects"]
        .iter()
        .position(|t| *t == table)
        .unwrap_or(99)
}

pub fn is_closed(c: &Connection, org: i64, month: &str) -> Out<bool> {
    Ok(db::count(c, "SELECT count(*) FROM months WHERE org = ?1 AND month = ?2 AND closed = 1", (org, month))? > 0)
}

impl<'a> Change<'a> {
    pub fn new(c: &'a Connection, env: &'a Env, by: &'static str, org: i64, month: &str) -> Self {
        Change { c, env, by, org, month: month.into(), before: vec![], ids: HashMap::new() }
    }

    pub fn open(&self, month: &str) -> Out<()> {
        if is_closed(self.c, self.org, month)? { Err(user("error.closed")) } else { Ok(()) }
    }

    /// The month of the row must be open.
    pub fn may(&self, table: &str, r: &Row) -> Out<()> {
        rows::counts_in(self.c, table, r)?.map_or(Ok(()), |m| self.open(&m))
    }

    /// Numbers are never used again: the history of a deleted row must not become the history of a new one.
    fn next_id(&mut self, table: &str) -> Out<i64> {
        let last = match self.ids.get(table) {
            Some(n) => *n,
            None => {
                let top = db::count(self.c, &format!("SELECT coalesce(max(id), 0) FROM {table}"), [])?;
                top.max(db::setting(self.c, "last_ids")?[table].as_i64().unwrap_or(0))
            }
        };
        self.ids.insert(table.into(), last + 1);
        Ok(last + 1)
    }

    fn remember(&mut self, table: &str, id: i64, was: Option<&Row>) {
        if !self.before.iter().rev().any(|(t, i, _)| t == table && *i == id) {
            self.before.push((table.into(), id, was.cloned()));
        }
    }

    pub fn add(&mut self, table: &str, mut r: Row) -> Out<i64> {
        let id = self.next_id(table)?;
        r.insert("id".into(), json!(id));
        if table != "orgs" {
            r.insert("org".into(), json!(self.org));
        }
        rows::insert(self.c, table, &r)?;
        // A new row was never seen by `remember`, and files bring ten thousand of them.
        self.before.push((table.into(), id, None));
        Ok(id)
    }

    pub fn set(&mut self, table: &str, was: &Row, mut patch: Row) -> Out<()> {
        let id = was.i("id");
        self.remember(table, id, Some(was));
        if has_rev(table) {
            patch.insert("rev".into(), json!(was.i("rev") + 1));
        }
        rows::update(self.c, table, id, &patch)
    }

    pub fn remove(&mut self, table: &str, was: &Row) -> Out<()> {
        self.remember(table, was.i("id"), Some(was));
        erase(self.c, table, was.i("id"))
    }

    /// Changes a row and keeps each old value beside the new one. False when nothing is different.
    pub fn correct(&mut self, table: &str, was: &Row, mut patch: Row, reason: &str) -> Out<bool> {
        patch.retain(|k, v| was.get(k) != Some(v));
        if patch.is_empty() {
            return Ok(false);
        }
        self.set(table, was, patch.clone())?;
        let names = Names::load(self.c, self.org)?;
        let month = rows::counts_in(self.c, table, was)?.unwrap_or_else(|| self.month.clone());
        for (field, now) in &patch {
            let (old, new) = (names.shown(table, field, &was[field]), names.shown(table, field, now));
            self.note(table, was.i("id"), field, &old, &new, reason)?;
            self.log(&month, &rows::key_of(table, was), "correct", json!({ "what": names.label(table, was), "field": field, "was": old, "now": new }))?;
        }
        Ok(true)
    }

    /// One line of the corrections, which are only ever added to.
    pub fn note(&self, table: &str, id: i64, field: &str, was: &str, now: &str, reason: &str) -> Out<()> {
        self.c.prepare_cached("INSERT INTO corrections (org, tbl, row, field, was, now, reason, by, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)")?.execute((
            self.org, table, id, field, was, now, reason, self.by, now_ms(),
        ))?;
        Ok(())
    }

    pub fn log(&self, month: &str, key: &str, act: &str, vars: Value) -> Out<()> {
        log(self.c, self.org, month, key, self.by, act, vars)
    }

    /// Ends the change: what pairs by itself is paired again and the screens hear of it. `keep`: gives back the token of the undo.
    pub fn done(self, keep: bool) -> Out<Value> {
        link::pair_up(self.c, self.org)?;
        db::bump(self.c)?;
        let mut touched = vec![];
        if keep {
            for (t, id, was) in &self.before {
                let now = rows::get(self.c, t, *id)?;
                if now != *was {
                    touched.push(json!({ "table": t, "id": id, "was": was, "now": now }));
                }
            }
        }
        if touched.is_empty() {
            return Ok(Value::Null);
        }
        self.c.execute("INSERT INTO undos (body, at) VALUES (?1, ?2)", (json!({ "org": self.org, "month": self.month, "rows": touched }).to_string(), now_ms()))?;
        let token = self.c.last_insert_rowid();
        self.c.execute("DELETE FROM undos WHERE id <= ?1", [token - UNDOS])?;
        Ok(json!(token.to_string()))
    }
}

pub fn log(c: &Connection, org: i64, month: &str, key: &str, by: &str, act: &str, vars: Value) -> Out<()> {
    c.prepare_cached("INSERT INTO log (org, month, key, by, act, vars, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")?.execute((org, month, key, by, act, vars.to_string(), now_ms()))?;
    Ok(())
}

/// Takes a row out for good, with the pairs that made themselves, and remembers the highest number that was used.
fn erase(c: &Connection, table: &str, id: i64) -> Out<()> {
    match table {
        "bank_txs" => c.execute("DELETE FROM links WHERE tx = ?1 AND (by = 'auto' OR undone = 1)", [id])?,
        "share_entries" => c.execute("DELETE FROM links WHERE kind = 'share' AND row = ?1 AND (by = 'auto' OR undone = 1)", [id])?,
        "vouchers" => c.execute("DELETE FROM links WHERE kind = 'book' AND row = ?1 AND (by = 'auto' OR undone = 1)", [id])?,
        _ => 0,
    };
    let mut last = db::setting(c, "last_ids")?;
    if last[table].as_i64().unwrap_or(0) < id {
        if last.is_null() {
            last = json!({});
        }
        last[table] = json!(id);
        db::put_setting(c, "last_ids", &last)?;
    }
    c.prepare_cached(&format!("DELETE FROM {table} WHERE id = ?1"))?.execute([id])?;
    Ok(())
}

/// Puts the rows of one change back, when each is still as the change left it.
pub fn undo(c: &Connection, env: &Env, token: &str) -> Rpc {
    let late = || user("error.undo_late");
    let id: i64 = token.parse().map_err(|_| late())?;
    let body: String = c.query_row("SELECT body FROM undos WHERE id = ?1", [id], |r| r.get(0)).optional()?.ok_or_else(late)?;
    let body: Value = serde_json::from_str(&body).map_err(|_| late())?;
    let ch = Change::new(c, env, "me", body["org"].as_i64().unwrap_or(0), body["month"].as_str().unwrap_or_default());
    let mut touched: Vec<&Value> = body["rows"].as_array().into_iter().flatten().collect();
    let table = |t: &Value| t["table"].as_str().unwrap_or_default().to_string();
    for t in &touched {
        let (name, id) = (table(t), t["id"].as_i64().unwrap_or(0));
        let now = rows::get(c, &name, id)?;
        if now.as_ref().map_or(Value::Null, |r| json!(r)) != t["now"] {
            return Err(late());
        }
        for r in [now.as_ref(), t["was"].as_object()].into_iter().flatten() {
            ch.may(&name, r)?;
            if name == "links" {
                let end = rows::get(c, if r.s("kind") == "share" { "share_entries" } else { "vouchers" }, r.i("row"))?;
                end.map_or(Ok(()), |e| ch.may(if r.s("kind") == "share" { "share_entries" } else { "vouchers" }, &e))?;
            }
        }
    }
    let names = Names::load(c, ch.org)?;
    touched.sort_by_key(|t| rank(&table(t)));
    for t in touched.iter().filter(|t| t["was"].is_null()) {
        let (name, id) = (table(t), t["id"].as_i64().unwrap_or(0));
        // Somebody has linked or used the new row since.
        erase(c, &name, id).map_err(|_| late())?;
        let kind = match name.as_str() {
            "share_entries" => "share",
            "vouchers" => "book",
            _ => continue,
        };
        if db::count(c, "SELECT count(*) FROM links WHERE kind = ?1 AND row = ?2", (kind, id))? > 0 {
            return Err(late());
        }
    }
    for t in touched.iter().rev() {
        let Some(was) = t["was"].as_object() else { continue };
        let (name, id) = (table(t), t["id"].as_i64().unwrap_or(0));
        let mut back = was.clone();
        match t["now"].as_object() {
            None => rows::insert(c, &name, &back)?,
            Some(now) => {
                if has_rev(&name) {
                    back.insert("rev".into(), json!(now.i("rev") + 1));
                }
                back.remove("id");
                rows::update(c, &name, id, &back)?;
                if has_rev(&name) {
                    for (field, v) in was.iter().filter(|(k, v)| *k != "rev" && now.get(*k) != Some(v)) {
                        ch.note(&name, id, field, &names.shown(&name, field, &now[field]), &names.shown(&name, field, v), "")?;
                    }
                }
            }
        }
    }
    for l in touched.iter().filter(|t| table(t) == "links").filter_map(|t| t["was"].as_object()).filter(|l| !l.b("undone")) {
        if !link::fits(c, l)? {
            return Err(late());
        }
    }
    c.execute("DELETE FROM undos WHERE id = ?1", [id])?;
    ch.log(&ch.month, "", "undo", json!({}))?;
    ch.done(false)?;
    Ok(json!({ "ok": true }))
}
