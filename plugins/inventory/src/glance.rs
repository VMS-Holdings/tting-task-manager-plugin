//! What the widgets show, from the same sums as the screens: what is running low, and what came in and went out last.
use crate::app::Cx;
use crate::items::{Shelf, Which};
use crate::rpc::Rpc;
use crate::{clock, db, history, safety, summary};
use serde_json::{Value, json};

/// More than the largest widget has room for.
const ROWS: usize = 24;

/// Who the partner of a record is stays out: anybody who passes the desktop reads along.
pub fn make(cx: &Cx) -> Rpc {
    let shelf = Shelf::load(cx, Which::Live)?;
    let first = |mut rows: Vec<Value>| {
        rows.truncate(ROWS);
        rows
    };
    let groups: Vec<Value> = safety::groups(&shelf).into_iter().filter(|(name, _)| *name != "over").map(|(name, rows)| json!({ "name": name, "n": rows.len(), "rows": first(rows) })).collect();
    let today = clock::day(cx.now);
    let span = json!({ "from": clock::start(today), "to": clock::start(today.succ_opt().unwrap_or(today)) });
    let last = history::list(cx, &json!({ "filter": {}, "limit": ROWS }))?;
    let row = |r: &Value| json!({ "id": r["id"], "kind": r["kind"], "at": r["at"], "first": r["first"], "n": r["n"], "total": r["total"] });
    Ok(json!({
        "rev": db::rev(cx.c)?, "today": today.to_string(), "items": shelf.items.len(), "safety": safety::counts(&shelf)["safety"], "groups": groups,
        "sum": summary::make(cx, &span)?["total"], "last": last["rows"].as_array().into_iter().flatten().map(row).collect::<Vec<_>>(),
    }))
}
