//! Every change of the ledger goes through a `Pen`: it writes the row, counts its `rev`, and keeps the row as it was and as it became,
//! so that a whole batch can be taken back.
use crate::rpc::{Fault, Out, Rpc, batch, now_ms, user};
use crate::{db, edit};
use rusqlite::types::{Value as Sql, ValueRef};
use rusqlite::{Connection, ErrorCode, OptionalExtension, params_from_iter};
use serde_json::{Map, Value, json};
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;

/// Batches that can still be taken back.
const KEPT: i64 = 200;
/// Not a failure: the person can choose how to go on. Nothing is saved, and the message is the answer.
pub const STOP: i64 = -1;

pub fn stop(answer: Value) -> Fault {
    Fault(STOP, answer.to_string())
}

type Cols = Map<String, Value>;

fn sql(v: &Value) -> Sql {
    match v {
        Value::Bool(b) => Sql::Integer((*b).into()),
        Value::Number(n) => n.as_i64().map_or(Sql::Null, Sql::Integer),
        Value::String(s) => Sql::Text(s.clone()),
        _ => Sql::Null,
    }
}

fn row(c: &Connection, tbl: &str, id: i64) -> rusqlite::Result<Option<Cols>> {
    let mut st = c.prepare_cached(&format!("SELECT * FROM {tbl} WHERE id = ?1"))?;
    let names: Vec<String> = st.column_names().into_iter().map(String::from).collect();
    st.query_row([id], |r| {
        let read = |(i, name): (usize, &String)| {
            let v = match r.get_ref(i)? {
                ValueRef::Integer(n) => json!(n),
                ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
                _ => Value::Null,
            };
            Ok((name.clone(), v))
        };
        names.iter().enumerate().map(read).collect()
    })
    .optional()
}

fn put(c: &Connection, tbl: &str, cols: &Cols) -> rusqlite::Result<usize> {
    let names: Vec<&str> = cols.keys().map(String::as_str).collect();
    let marks = vec!["?"; names.len()].join(", ");
    c.prepare_cached(&format!("INSERT INTO {tbl} ({}) VALUES ({marks})", names.join(", ")))?.execute(params_from_iter(cols.values().map(sql)))
}

fn set(c: &Connection, tbl: &str, id: i64, cols: &Cols) -> rusqlite::Result<usize> {
    let names: Vec<String> = cols.keys().map(|k| format!("{k} = ?")).collect();
    c.prepare_cached(&format!("UPDATE {tbl} SET {} WHERE id = {id}", names.join(", ")))?.execute(params_from_iter(cols.values().map(sql)))
}

fn drop_row(c: &Connection, tbl: &str, id: i64) -> rusqlite::Result<usize> {
    c.execute(&format!("DELETE FROM {tbl} WHERE id = ?1"), [id])
}

/// The next number of a project's payments in a year.
pub fn next_no(c: &Connection, project: i64, year: i64) -> Out<i64> {
    Ok(db::count(c, "SELECT coalesce(max(no), 0) + 1 FROM spends WHERE project = ?1 AND year = ?2", (project, year))?)
}

pub struct Pen<'a> {
    pub c: &'a Connection,
    batch: String,
    wrote: Cell<bool>,
    /// The years whose cells may have changed.
    years: RefCell<BTreeSet<i64>>,
}

impl<'a> Pen<'a> {
    pub fn new(c: &'a Connection) -> Self {
        Pen { c, batch: batch(), wrote: Cell::new(false), years: RefCell::default() }
    }

    fn note(&self, tbl: &str, id: i64, before: Option<&Cols>, after: Option<&Cols>) -> Out<()> {
        self.wrote.set(true);
        self.years.borrow_mut().extend([before, after].into_iter().flatten().filter_map(|r| r.get("year")?.as_i64()));
        let text = |r: Option<&Cols>| r.map(|r| json!(r).to_string());
        self.c
            .prepare_cached("INSERT INTO journal (batch, tbl, row, before, after) VALUES (?1, ?2, ?3, ?4, ?5)")?
            .execute((&self.batch, tbl, id, text(before), text(after)))?;
        Ok(())
    }

    /// `cols` is an object of columns.
    pub fn insert(&self, tbl: &str, cols: Value) -> Out<i64> {
        // An id is never used twice: a window still open on a deleted row must not write over a new one.
        let id = db::setting(self.c, "last_id")?.as_i64().unwrap_or(0) + 1;
        db::put_setting(self.c, "last_id", &json!(id))?;
        let Value::Object(mut cols) = cols else { return Err(user("error.failed")) };
        cols.insert("id".into(), json!(id));
        if tbl != "change_lines" {
            let now = now_ms();
            cols.entry("made").or_insert(json!(now));
            cols.insert("changed".into(), json!(now));
        }
        put(self.c, tbl, &cols)?;
        self.note(tbl, id, None, row(self.c, tbl, id)?.as_ref())?;
        Ok(id)
    }

    /// Writes only what is different. `force` counts a change even when the row itself stays: its lines did not.
    pub fn update(&self, tbl: &str, id: i64, cols: Value, force: bool) -> Out<bool> {
        let (Some(before), Value::Object(cols)) = (row(self.c, tbl, id)?, cols) else { return Err(user("error.gone")) };
        let mut new: Cols = cols.into_iter().filter(|(k, v)| sql(v) != sql(&before[k])).collect();
        if new.is_empty() && !force {
            return Ok(false);
        }
        // Another place in the list is not another value: a window open on the row can still save.
        if (force || new.keys().any(|k| k != "pos")) && let Some(rev) = before.get("rev").and_then(Value::as_i64) {
            new.insert("rev".into(), json!(rev + 1));
        }
        if before.contains_key("changed") {
            new.insert("changed".into(), json!(now_ms()));
        }
        set(self.c, tbl, id, &new)?;
        self.note(tbl, id, Some(&before), row(self.c, tbl, id)?.as_ref())?;
        Ok(true)
    }

    pub fn delete(&self, tbl: &str, id: i64) -> Out<()> {
        let before = row(self.c, tbl, id)?.ok_or_else(|| user("error.gone"))?;
        drop_row(self.c, tbl, id)?;
        self.note(tbl, id, Some(&before), None)
    }
}

/// One batch of changes. The answer of `work` gets the `batch` to take it back with, null when nothing changed.
pub fn write(c: &Connection, work: impl FnOnce(&Pen) -> Rpc) -> Rpc {
    let pen = Pen::new(c);
    let mut out = json!({ "batch": null, "ids": [] });
    let Value::Object(more) = work(&pen)? else { return Err(user("error.failed")) };
    edit::holds(c, &pen.years.borrow())?;
    if pen.wrote.get() {
        out["batch"] = json!(pen.batch);
        c.execute("DELETE FROM journal WHERE batch NOT IN (SELECT batch FROM journal GROUP BY batch ORDER BY max(id) DESC LIMIT ?1)", [KEPT])?;
        db::bump(c)?;
    }
    if let Some(o) = out.as_object_mut() {
        o.extend(more);
    }
    Ok(out)
}

/// The same row, apart from how often it changed.
fn same(a: Option<&Cols>, b: Option<&Cols>) -> bool {
    let bare = |r: &Cols| r.iter().filter(|(k, _)| !matches!(k.as_str(), "rev" | "changed")).map(|(k, v)| (k.clone(), v.clone())).collect::<Cols>();
    a.map(bare) == b.map(bare)
}

/// Takes a batch back, only while every row of it is still as the batch left it.
pub fn undo(c: &Connection, batch: &str) -> Rpc {
    let stale = || stop(json!({ "stop": "stale" }));
    let read = |t: Option<String>| t.and_then(|t| serde_json::from_str::<Cols>(&t).ok());
    let steps = db::all(c, "SELECT tbl, row, before, after FROM journal WHERE batch = ?1 ORDER BY id DESC", [batch], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, read(r.get(2)?), read(r.get(3)?)))
    })?;
    if steps.is_empty() {
        return Err(stale());
    }
    let (mut rows, mut years) = (BTreeSet::new(), BTreeSet::new());
    for (tbl, id, before, after) in steps {
        let now = row(c, &tbl, id)?;
        if !same(now.as_ref(), after.as_ref()) {
            return Err(stale());
        }
        years.extend([&before, &after].into_iter().flatten().filter_map(|r| r.get("year")?.as_i64()));
        let done = match before {
            None => drop_row(c, &tbl, id),
            Some(mut b) => {
                if let Some(rev) = now.as_ref().unwrap_or(&b).get("rev").and_then(Value::as_i64) {
                    b.insert("rev".into(), json!(rev + 1));
                }
                if tbl == "spends" {
                    let (project, year) = (b["project"].as_i64().unwrap_or(0), b["year"].as_i64().unwrap_or(0));
                    let taken = "SELECT count(*) FROM spends WHERE project = ?1 AND year = ?2 AND no = ?3 AND id <> ?4";
                    if db::count(c, taken, (project, year, b["no"].as_i64(), id))? > 0 {
                        b.insert("no".into(), json!(next_no(c, project, year)?));
                    }
                }
                if now.is_some() { set(c, &tbl, id, &b) } else { put(c, &tbl, &b) }
            }
        };
        match done {
            Err(e) if e.sqlite_error_code() == Some(ErrorCode::ConstraintViolation) => return Err(stale()),
            done => done?,
        };
        if tbl != "change_lines" {
            rows.insert((tbl, id));
        }
    }
    if edit::holds(c, &years).is_err() || edit::broken(c)? {
        return Err(stale());
    }
    c.execute("DELETE FROM journal WHERE batch = ?1", [batch])?;
    db::bump(c)?;
    Ok(json!({ "n": rows.len() }))
}
