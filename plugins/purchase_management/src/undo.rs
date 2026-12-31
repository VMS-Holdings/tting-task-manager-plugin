//! Takes back the last thing pressed. What a change touches is read before and after it; taking it back puts the rows of before in
//! place, and only while they are still as the change left them. It is remembered as long as the plugin runs.
use crate::cx::Cx;
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, lock, user};
use plugin_kit::rusqlite::types::Value as Cell;
use plugin_kit::rusqlite::{Connection, params_from_iter};
use plugin_kit::serde_json::{Value, json};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Mutex;

const KEPT: usize = 50;

/// Rows of `table` whose `column` is `id`. Parents come before their children.
pub type Scope = (&'static str, &'static str, i64);

#[derive(Debug, Clone, PartialEq)]
struct Rows {
    scope: Scope,
    columns: Vec<String>,
    rows: Vec<Vec<Cell>>,
}

struct Step {
    token: String,
    db: PathBuf,
    before: Vec<Rows>,
    after: Vec<Rows>,
}

static STEPS: Mutex<VecDeque<Step>> = Mutex::new(VecDeque::new());

pub struct Before(Vec<Rows>);

fn read(c: &Connection, scope: Scope) -> Out<Rows> {
    let (table, column, id) = scope;
    let mut q = c.prepare(&format!("SELECT * FROM {table} WHERE {column} = ?1 ORDER BY rowid"))?;
    let columns: Vec<String> = q.column_names().map(String::from).collect();
    let n = columns.len();
    let rows = q.query_map([id], |r| (0..n).map(|i| r.get(i)).collect())?.collect::<Result<_, _>>()?;
    Ok(Rows { scope, columns, rows })
}

/// Everything one order and its papers consist of.
pub fn of_order(c: &Connection, id: i64) -> Out<Vec<Scope>> {
    let mut all = vec![("orders", "id", id), ("order_lines", "order_id", id), ("receipts", "order_id", id)];
    for r in db::all(c, "SELECT id FROM receipts WHERE order_id = ?1 ORDER BY id", [id], |r| r.get::<_, i64>(0))? {
        all.push(("receipt_lines", "receipt_id", r));
        for l in db::all(c, "SELECT id FROM receipt_lines WHERE receipt_id = ?1 ORDER BY id", [r], |r| r.get::<_, i64>(0))? {
            all.push(("moves", "receipt_line_id", l));
        }
    }
    Ok(all)
}

fn doc_of(table: &str) -> Option<&'static str> {
    match table {
        "orders" => Some("order"),
        "receipts" => Some("receipt"),
        "bills" => Some("bill"),
        _ => None,
    }
}

pub fn before(c: &Connection, scopes: &[Scope]) -> Out<Before> {
    scopes.iter().map(|s| read(c, *s)).collect::<Out<_>>().map(Before)
}

/// Call it in the same transaction, after the change. `made` are scopes that were not there before it, and what stands under them.
pub fn keep(c: &Connection, before: Before, made: &[Scope]) -> Out<String> {
    let mut before = before.0;
    for scope in made {
        if !before.iter().any(|r| r.scope == *scope) {
            before.push(Rows { scope: *scope, columns: vec![], rows: vec![] });
        }
    }
    let after = before.iter().map(|r| read(c, r.scope)).collect::<Out<Vec<_>>>()?;
    let token = plugin_kit::unique();
    let mut steps = lock(&STEPS);
    steps.push_back(Step { token: token.clone(), db: c.path().map(PathBuf::from).unwrap_or_default(), before, after });
    if steps.len() > KEPT {
        steps.pop_front();
    }
    Ok(token)
}

pub fn take_back(cx: &Cx, token: &str) -> Rpc {
    let c = cx.c;
    let here = c.path().map(PathBuf::from).unwrap_or_default();
    let mut steps = lock(&STEPS);
    let at = steps.iter().position(|s| s.token == token && s.db == here).ok_or_else(|| user("error.undo_gone"))?;
    for was in &steps[at].after {
        if read(c, was.scope)?.rows != was.rows {
            return Err(user("error.undo_changed"));
        }
    }
    let step = &steps[at];
    c.execute_batch("PRAGMA defer_foreign_keys = ON")?;
    // Rows are changed in place and not removed and put in anew: what points at them from outside the scope would let go of them.
    for (was, now) in step.before.iter().zip(&step.after).rev() {
        for row in now.rows.iter().filter(|r| was.rows.iter().all(|w| w[0] != r[0])) {
            c.execute(&format!("DELETE FROM {} WHERE {} = ?1", now.scope.0, now.columns[0]), [&row[0]])?;
            // SQLite gives the id of a removed row again: the next document would show the history of this one.
            if let (Some(doc), Cell::Integer(id)) = (doc_of(now.scope.0), &row[0]) {
                c.execute("DELETE FROM history WHERE doc = ?1 AND doc_id = ?2", (doc, id))?;
            }
        }
    }
    for rows in &step.before {
        let marks = vec!["?"; rows.columns.len()].join(", ");
        let set = rows.columns.iter().skip(1).map(|n| format!("{n} = excluded.{n}")).collect::<Vec<_>>().join(", ");
        for row in &rows.rows {
            c.execute(&format!("INSERT INTO {} ({}) VALUES ({marks}) ON CONFLICT ({}) DO UPDATE SET {set}", rows.scope.0, rows.columns.join(", "), rows.columns[0]), params_from_iter(row))?;
        }
    }
    for (was, now) in step.before.iter().zip(&step.after) {
        for row in was.rows.iter().filter(|r| !now.rows.contains(r)) {
            if let (Some(doc), Cell::Integer(id)) = (doc_of(was.scope.0), &row[0]) {
                cx.log(doc, *id, "undone", "", "", "", "")?;
            }
        }
    }
    steps.remove(at);
    db::bump(c)?;
    Ok(json!({ "done": Value::Bool(true) }))
}
