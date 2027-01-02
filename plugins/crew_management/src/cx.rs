//! One question or one change: the open file, today, and the words of the reader. A change goes through `insert`, `set` and
//! `delete`, which write down what was there so that it can be taken back.
use crate::app::Env;
use crate::db::{all, count, one};
use crate::rpc::{Out, Rpc, user};
use crate::rules::Day;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, params_from_iter};
use serde_json::{Map, Value, json};
use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// The screen offers it for 8 seconds.
const UNDO_MS: i64 = 60_000;
/// How long `changed_since` can tell which fields somebody else changed.
const KEEP_MS: i64 = 24 * 3600 * 1000;
/// Changes of crew stay undoable, until one of their rows changes again.
pub const CARRY: &str = "carry-";

pub struct Cx<'a> {
    pub c: &'a Connection,
    pub env: &'a Env,
    pub today: Day,
    /// Names this change in the journal.
    token: RefCell<String>,
    touched: RefCell<Vec<(&'static str, i64)>>,
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

pub fn token(before: &str) -> String {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    format!("{before}{at:x}{:x}{:x}", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed))
}

/// JSON values as columns.
fn col(v: &Value) -> ValueRef<'_> {
    match v {
        Value::String(s) => ValueRef::Text(s.as_bytes()),
        Value::Number(n) => ValueRef::Integer(n.as_i64().unwrap_or(0)),
        Value::Bool(b) => ValueRef::Integer(i64::from(*b)),
        _ => ValueRef::Null,
    }
}

fn has_rev(tbl: &str) -> bool {
    !matches!(tbl, "copies" | "moves")
}

fn row(c: &Connection, tbl: &str, id: i64) -> Out<Option<Value>> {
    let mut found = one(c, &format!("SELECT * FROM {tbl} WHERE id = ?1"), [id], |r| {
        let mut o = Map::new();
        for i in 0..r.as_ref().column_count() {
            let v = match r.get_ref(i)? {
                ValueRef::Integer(n) => json!(n),
                ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
                _ => Value::Null,
            };
            o.insert(r.as_ref().column_name(i)?.to_string(), v);
        }
        Ok(Value::Object(o))
    })?;
    if let (Some(v), "vessels") = (found.as_mut(), tbl) {
        let seats = all(c, "SELECT rank, n FROM seats WHERE vessel_id = ?1", [id], |r| Ok((r.get::<_, String>(0)?, json!(r.get::<_, i64>(1)?))))?;
        v["seats"] = Value::Object(seats.into_iter().collect());
    }
    Ok(found)
}

/// `None`: there is no such row.
fn rev_of(c: &Connection, tbl: &str, id: i64) -> Out<Option<i64>> {
    Ok(one(c, &format!("SELECT {} FROM {tbl} WHERE id = ?1", if has_rev(tbl) { "rev" } else { "1" }), [id], |r| r.get(0))?)
}

impl<'a> Cx<'a> {
    pub fn new(c: &'a Connection, env: &'a Env, today: Day) -> Self {
        Cx { c, env, today, token: RefCell::new(token("u-")), touched: RefCell::default() }
    }

    pub fn token(&self) -> String {
        self.token.borrow().clone()
    }

    /// A change of crew: it stays undoable. Before the first row of it is touched.
    pub fn as_carry(&self) {
        *self.token.borrow_mut() = token(CARRY);
    }

    pub fn t(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.env.texts.t(&self.env.lang, key, vars)
    }

    fn note(&self, tbl: &'static str, id: i64, before: Option<Value>) -> Out<()> {
        if self.touched.borrow().contains(&(tbl, id)) {
            return Ok(());
        }
        self.touched.borrow_mut().push((tbl, id));
        self.c.execute(
            "INSERT INTO journal (token, at, tbl, row_id, before) VALUES (?1, ?2, ?3, ?4, ?5)",
            (self.token(), now(), tbl, id, before.map(|b| b.to_string())),
        )?;
        Ok(())
    }

    pub fn insert(&self, tbl: &'static str, cols: &[(&str, Value)]) -> Out<i64> {
        let names: Vec<&str> = cols.iter().map(|c| c.0).collect();
        let marks: Vec<String> = (1..=cols.len()).map(|i| format!("?{i}")).collect();
        let sql = format!("INSERT INTO {tbl} ({}) VALUES ({})", names.join(", "), marks.join(", "));
        self.c.prepare_cached(&sql)?.execute(params_from_iter(cols.iter().map(|c| col(&c.1))))?;
        let id = self.c.last_insert_rowid();
        self.note(tbl, id, None)?;
        Ok(id)
    }

    /// Writes down a row that is about to change by other means.
    pub fn touch(&self, tbl: &'static str, id: i64) -> Out<()> {
        if self.touched.borrow().contains(&(tbl, id)) {
            return Ok(());
        }
        let before = row(self.c, tbl, id)?.ok_or_else(|| user("error.gone"))?;
        self.note(tbl, id, Some(before))
    }

    pub fn set(&self, tbl: &'static str, id: i64, cols: &[(&str, Value)]) -> Out<()> {
        self.touch(tbl, id)?;
        let mut sets: Vec<String> = cols.iter().enumerate().map(|(i, c)| format!("{} = ?{}", c.0, i + 2)).collect();
        if has_rev(tbl) {
            sets.push("rev = rev + 1".into());
        }
        let id = json!(id);
        let values = std::iter::once(&id).chain(cols.iter().map(|c| &c.1)).map(col);
        self.c.prepare_cached(&format!("UPDATE {tbl} SET {} WHERE id = ?1", sets.join(", ")))?.execute(params_from_iter(values))?;
        Ok(())
    }

    pub fn delete(&self, tbl: &'static str, id: i64) -> Out<()> {
        self.touch(tbl, id)?;
        self.c.prepare_cached(&format!("DELETE FROM {tbl} WHERE id = ?1"))?.execute([id])?;
        Ok(())
    }

    /// The file goes once the change can no longer be taken back.
    pub fn trash(&self, file: &str) -> Out<()> {
        self.c.execute("INSERT OR REPLACE INTO trash (file, at) VALUES (?1, ?2)", (file, now()))?;
        Ok(())
    }

    /// Closes the journal of this change. Gives its undo token, if it changed anything.
    pub fn finish(&self) -> Out<Option<String>> {
        let touched = self.touched.borrow();
        for (tbl, id) in touched.iter() {
            let after = rev_of(self.c, tbl, *id)?;
            self.c.execute("UPDATE journal SET after_rev = ?1 WHERE token = ?2 AND tbl = ?3 AND row_id = ?4", (after, self.token(), tbl, id))?;
        }
        Ok((!touched.is_empty()).then(|| self.token()))
    }

    /// The columns that are not what they were at `rev`. `None`: that is too long ago to tell.
    pub fn changed_since(&self, tbl: &str, id: i64, rev: i64) -> Out<Option<Vec<String>>> {
        let old = all(self.c, "SELECT before FROM journal WHERE tbl = ?1 AND row_id = ?2 AND before IS NOT NULL ORDER BY id", (tbl, id), |r| {
            r.get::<_, String>(0)
        })?;
        let old = old.iter().filter_map(|b| serde_json::from_str::<Value>(b).ok()).find(|b| b["rev"] == rev);
        let (Some(old), Some(now)) = (old, row(self.c, tbl, id)?) else { return Ok(None) };
        let names = now.as_object().into_iter().flatten().filter(|(k, v)| *k != "rev" && old[k.as_str()] != **v).map(|(k, _)| k.clone());
        Ok(Some(names.collect()))
    }
}

struct Entry {
    tbl: String,
    id: i64,
    before: Option<Value>,
    after: Option<i64>,
    at: i64,
}

const TABLES: [&str; 7] = ["people", "vessels", "cert_types", "certs", "copies", "stints", "moves"];

fn entries(c: &Connection, token: &str) -> Out<Vec<Entry>> {
    Ok(all(c, "SELECT tbl, row_id, before, after_rev, at FROM journal WHERE token = ?1 ORDER BY id DESC", [token], |r| {
        let before: Option<String> = r.get(2)?;
        Ok(Entry { tbl: r.get(0)?, id: r.get(1)?, before: before.and_then(|b| serde_json::from_str(&b).ok()), after: r.get(3)?, at: r.get(4)? })
    })?)
}

/// What hangs on a row: `(table, child, column)`.
const HANGS: [(&str, &str, &str); 7] = [
    ("people", "certs", "person_id"),
    ("people", "stints", "person_id"),
    ("vessels", "stints", "vessel_id"),
    ("cert_types", "certs", "type_id"),
    ("certs", "copies", "cert_id"),
    ("certs", "certs", "replaced_by"),
    ("stints", "moves", "stint_id"),
];

/// Every row is as the change left it, and nothing made since hangs on one that would go.
fn unchanged(c: &Connection, list: &[Entry]) -> Out<bool> {
    let ours: HashSet<(&str, i64)> = list.iter().map(|e| (e.tbl.as_str(), e.id)).collect();
    for e in list {
        if rev_of(c, &e.tbl, e.id)? != e.after {
            return Ok(false);
        }
        for (_, child, by) in HANGS.iter().filter(|h| e.before.is_none() && h.0 == e.tbl) {
            let on = all(c, &format!("SELECT id FROM {child} WHERE {by} = ?1"), [e.id], |r| r.get::<_, i64>(0))?;
            if on.iter().any(|id| !ours.contains(&(*child, *id))) {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

/// Whether a change of crew can still be taken back.
pub fn undoable(c: &Connection, token: &str) -> Out<bool> {
    let list = entries(c, token)?;
    Ok(!list.is_empty() && unchanged(c, &list)?)
}

fn put_back(c: &Connection, tbl: &str, id: i64, before: &Value, there: Option<i64>) -> Out<()> {
    let mut before = before.as_object().cloned().unwrap_or_default();
    let seats = before.remove("seats");
    // Who follows whom is worked out again from the days.
    if before.contains_key("prev_id") {
        before.insert("prev_id".into(), Value::Null);
    }
    if has_rev(tbl) {
        // Never a number that was used before, so that a window left open notices.
        let old = before["rev"].as_i64().unwrap_or(1);
        let new = there.unwrap_or(old).max(old) + 1;
        before.insert("rev".into(), json!(new));
        c.execute("UPDATE journal SET after_rev = ?1 WHERE tbl = ?2 AND row_id = ?3 AND after_rev = ?4", (new, tbl, id, old))?;
    }
    let names: Vec<&String> = before.keys().collect();
    let marks: Vec<String> = (1..=names.len()).map(|i| format!("?{i}")).collect();
    let sets: Vec<String> = names.iter().map(|n| format!("{n} = excluded.{n}")).collect();
    let list = names.iter().map(|n| n.as_str()).collect::<Vec<_>>().join(", ");
    let sql = format!("INSERT INTO {tbl} ({list}) VALUES ({}) ON CONFLICT (id) DO UPDATE SET {}", marks.join(", "), sets.join(", "));
    c.execute(&sql, params_from_iter(before.values().map(col)))?;
    if let Some(Value::Object(seats)) = seats {
        c.execute("DELETE FROM seats WHERE vessel_id = ?1", [id])?;
        for (rank, n) in &seats {
            c.execute("INSERT INTO seats (vessel_id, rank, n) VALUES (?1, ?2, ?3)", (id, rank, n.as_i64()))?;
        }
    }
    Ok(())
}

/// Takes a change back, all of it or nothing.
pub fn undo(x: &Cx, token: &str) -> Rpc {
    let list = entries(x.c, token)?;
    let first = list.iter().map(|e| e.at).min().ok_or_else(|| user("error.undo_late"))?;
    if !token.starts_with(CARRY) && now() - first > UNDO_MS {
        return Err(user("error.undo_late"));
    }
    let changed = || user("bad.undo_changed");
    if !unchanged(x.c, &list)? {
        return Err(changed());
    }
    // A row that came back can meet one made since: the same code, a person who is gone.
    let tried = (|| -> Out<()> {
        x.c.execute("DELETE FROM journal WHERE token = ?1", [token])?;
        for e in &list {
            let Some(tbl) = TABLES.into_iter().find(|t| *t == e.tbl) else { continue };
            match &e.before {
                Some(before) => {
                    let now = row(x.c, tbl, e.id)?.unwrap_or_default();
                    if let Some(file) = now["photo"].as_str().filter(|f| before["photo"] != *f) {
                        x.trash(file)?;
                    }
                    put_back(x.c, tbl, e.id, before, e.after)?;
                    for file in [&before["file"], &before["photo"]].into_iter().filter_map(Value::as_str) {
                        x.c.execute("DELETE FROM trash WHERE file = ?1", [file])?;
                    }
                }
                None => {
                    if let Some(now) = row(x.c, tbl, e.id)? {
                        for file in [&now["file"], &now["photo"]].into_iter().filter_map(Value::as_str) {
                            x.trash(file)?;
                        }
                    }
                    x.c.execute(&format!("DELETE FROM {tbl} WHERE id = ?1"), [e.id])?;
                }
            }
        }
        Ok(())
    })();
    tried.map_err(|_| changed())?;
    crate::people::sync_names(x)?;
    crate::stints::relink(x)?;
    let book = crate::book::Book::load(x)?;
    let stints = list.iter().filter(|e| e.tbl == "stints" && e.before.is_some()).map(|e| e.id);
    for id in stints {
        if crate::stints::clash(&book, id).is_some() {
            return Err(changed());
        }
    }
    Ok(json!({ "ok": true }))
}

/// Drops what can no longer be taken back. Gives the files that nothing needs any more.
pub fn tidy(c: &Connection) -> Out<Vec<String>> {
    let old = now() - 2 * UNDO_MS;
    let carry = format!("{CARRY}%");
    // What was deleted goes first: it should not live on in here.
    c.execute("DELETE FROM journal WHERE at < ?1 AND after_rev IS NULL AND token NOT LIKE ?2", (old, &carry))?;
    for tbl in ["people", "certs"] {
        c.execute(&format!("DELETE FROM journal WHERE at < ?1 AND tbl = '{tbl}' AND row_id NOT IN (SELECT id FROM {tbl})"), [old])?;
    }
    c.execute("DELETE FROM journal WHERE at < ?1 AND token NOT LIKE ?2", (now() - KEEP_MS, &carry))?;
    let files = all(c, "SELECT file FROM trash WHERE at < ?1", [old], |r| r.get(0))?;
    c.execute("DELETE FROM trash WHERE at < ?1", [old])?;
    Ok(files)
}

pub fn used_files(c: &Connection) -> Out<Vec<String>> {
    Ok(all(c, "SELECT file FROM copies UNION SELECT photo FROM people WHERE photo IS NOT NULL UNION SELECT file FROM trash", [], |r| r.get(0))?)
}

pub fn total(c: &Connection, sql: &str) -> Out<i64> {
    Ok(count(c, sql, [])?)
}

impl Cx<'_> {
    pub fn rev(&self, tbl: &str, id: i64) -> Out<Option<i64>> {
        rev_of(self.c, tbl, id)
    }

    /// The answer when somebody else changed or removed the row since the caller read it. `None`: it is still the same.
    /// `now` is the row as the screen reads it; `fields` names what changed the way the screen does.
    pub fn stale(&self, tbl: &str, id: i64, rev: &Value, now: impl FnOnce() -> Rpc) -> Out<Option<Value>> {
        let Some(at) = self.rev(tbl, id)? else {
            return Ok(Some(json!({ "ok": false, "conflict": { "gone": true, "now": null, "fields": [] } })));
        };
        let Some(sent) = rev.as_i64().filter(|r| *r != at) else { return Ok(None) };
        // Copies of names and links follow by themselves; nobody chose them.
        let copied = |f: &String| tbl == "stints" && matches!(f.as_str(), "person_name" | "person_code" | "agency" | "vessel_name" | "prev_id");
        let fields = self.changed_since(tbl, id, sent)?.unwrap_or_default();
        let fields: Vec<String> = fields.iter().filter(|f| !copied(f) && *f != "sample").map(|f| f.trim_end_matches("_date").to_string()).collect();
        Ok(Some(json!({ "ok": false, "conflict": { "gone": false, "now": now()?, "fields": fields } })))
    }
}
