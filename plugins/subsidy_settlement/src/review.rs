//! What the granting office asked to fix, and what was done about it. The newest round of an expense is the one that counts.
use crate::checks::Book;
use crate::expense;
use crate::project::parse;
use crate::rpc::{Out, bad, day, pick, text, user, won};
use crate::{db, util};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::collections::HashMap;

const STATES: [&str; 2] = ["requested", "done"];
const OURS: [&str; 2] = ["fixed", "noted"];
const TODOS: usize = 100;

#[derive(Debug, Clone, PartialEq)]
pub struct Review {
    pub id: i64,
    pub rev: i64,
    pub expense_id: i64,
    pub round: i64,
    pub state: String,
    pub disallowed: i64,
    pub content: String,
    pub date: String,
    pub ours: String,
    pub action: String,
    pub todos: Value,
    pub created_at: i64,
}

impl Review {
    pub fn waits(&self) -> bool {
        self.state == "requested" && self.ours.is_empty()
    }

    pub fn json(&self, e: Option<&expense::Expense>, sample: bool) -> Value {
        json!({ "id": self.id, "rev": self.rev, "expense_id": self.expense_id, "vendor": e.map_or("", |e| &e.vendor), "purpose": e.map_or("", |e| &e.purpose), "exec": e.map_or(0, |e| e.exec()),
            "round": self.round, "state": self.state, "disallowed": self.disallowed, "content": self.content, "date": self.date, "ours": self.ours, "action": self.action, "todos": self.todos, "sample": sample })
    }
}

fn read(c: &Connection, cond: &str, key: i64) -> Out<Vec<Review>> {
    let sql = format!(
        "SELECT w.id, w.rev, w.expense_id, w.round, w.state, w.disallowed, w.content, w.date, w.ours, w.action, w.todos, w.created_at
         FROM reviews w JOIN expenses e ON e.id = w.expense_id WHERE {cond} ORDER BY w.round, w.id"
    );
    Ok(db::all(c, &sql, [key], |r| {
        Ok(Review {
            id: r.get(0)?, rev: r.get(1)?, expense_id: r.get(2)?, round: r.get(3)?, state: r.get(4)?, disallowed: r.get(5)?, content: r.get(6)?, date: r.get(7)?, ours: r.get(8)?, action: r.get(9)?,
            todos: parse(&r.get::<_, String>(10)?), created_at: r.get(11)?,
        })
    })?)
}

pub fn get(c: &Connection, id: i64) -> Out<Option<Review>> {
    Ok(read(c, "w.id = ?1", id)?.pop())
}

/// The rounds of one expense, the newest first.
pub fn of(c: &Connection, e: &expense::Expense, sample: bool) -> Out<Vec<Value>> {
    Ok(read(c, "w.expense_id = ?1", e.id)?.iter().rev().map(|r| r.json(Some(e), sample)).collect())
}

/// What still waits for an answer comes first, then the newest.
pub fn list(c: &Connection, book: &Book) -> Out<Value> {
    let mut all = read(c, "e.project_id = ?1", book.budget.project.id)?;
    all.sort_by(|a, b| (b.waits(), &b.date, b.id).cmp(&(a.waits(), &a.date, a.id)));
    Ok(json!({ "items": all.iter().map(|r| r.json(book.get(r.expense_id), book.budget.project.sample)).collect::<Vec<_>>() }))
}

/// By expense: the amount the newest round does not allow.
pub fn disallowed(c: &Connection, project: i64) -> Out<HashMap<i64, i64>> {
    Ok(read(c, "e.project_id = ?1", project)?.into_iter().map(|r| (r.expense_id, r.disallowed)).collect())
}

/// The saved one, or the answer when it is not what the screen showed.
fn saved(c: &Connection, v: &Value) -> Out<Result<Review, Value>> {
    let Some(r) = v["id"].as_i64().map(|id| get(c, id)).transpose()?.flatten() else { return Ok(Err(json!({ "gone": true }))) };
    if v["rev"].as_i64().is_some_and(|rev| rev != r.rev) {
        let e = expense::get(c, r.expense_id)?;
        return Ok(Err(json!({ "conflict": { "now": r.json(e.as_ref(), false) } })));
    }
    Ok(Ok(r))
}

/// The request as the office wrote it. A new one is the next round of its expense.
pub fn save(c: &Connection, project: i64, v: &Value, who: &str) -> Out<Value> {
    let old = if v["id"].is_null() {
        None
    } else {
        match saved(c, v)? {
            Ok(r) => Some(r),
            Err(answer) => return Ok(answer),
        }
    };
    let expense_id = old.as_ref().map_or_else(|| v["expense_id"].as_i64().ok_or_else(|| bad("required", "expense_id")), |r| Ok(r.expense_id))?;
    if expense::project_of(c, expense_id)? != Some(project) {
        return Err(user("error.gone@expense_id"));
    }
    let e = expense::get(c, expense_id)?.ok_or_else(|| user("error.gone@expense_id"))?;
    let kept = |k: &str| old.is_some() && v[k].is_null();
    let state = pick(&v["state"], &STATES, "state")?;
    let state = if !state.is_empty() { state } else { old.as_ref().map_or("requested".into(), |r| r.state.clone()) };
    let content = if kept("content") { old.as_ref().map(|r| r.content.clone()).unwrap_or_default() } else { text(&v["content"], 5000, "content")? };
    if content.is_empty() {
        return Err(bad("required", "content"));
    }
    let disallowed = if kept("disallowed") { old.as_ref().map_or(0, |r| r.disallowed) } else { won(&v["disallowed"], "disallowed")? };
    if disallowed > e.exec() && old.as_ref().is_none_or(|r| r.disallowed != disallowed) {
        return Err(bad("disallowed", "disallowed"));
    }
    let mut date = if kept("date") { old.as_ref().map(|r| r.date.clone()).unwrap_or_default() } else { day(&v["date"], "date")? };
    if date.is_empty() {
        date = util::today();
    }
    if let Some(r) = old {
        c.execute("UPDATE reviews SET rev = rev + 1, state = ?2, disallowed = ?3, content = ?4, date = ?5 WHERE id = ?1", params![r.id, state, disallowed, content, date])?;
        return Ok(json!({ "id": r.id }));
    }
    let round = db::count(c, "SELECT coalesce(max(round), 0) + 1 FROM reviews WHERE expense_id = ?1", [e.id])?;
    c.execute(
        "INSERT INTO reviews (expense_id, round, state, disallowed, content, date, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![e.id, round, state, disallowed, content, date, util::now_ms()],
    )?;
    let id = c.last_insert_rowid();
    expense::log(c, e.id, who, "review_added", "", "", &util::clip(&content, 200))?;
    Ok(json!({ "id": id }))
}

/// What we did about it: our own state, the text for the office and the list of things to do.
pub fn answer(c: &Connection, v: &Value, who: &str) -> Out<Value> {
    let r = match saved(c, v)? {
        Ok(r) => r,
        Err(answer) => return Ok(answer),
    };
    let ours = if v["ours"].is_null() { r.ours.clone() } else { pick(&v["ours"], &OURS, "ours")? };
    let action = if v["action"].is_null() { r.action.clone() } else { text(&v["action"], 2000, "action")? };
    let todos = match v["todos"].as_array() {
        None => r.todos.clone(),
        Some(all) => {
            let mut out = vec![];
            for (n, x) in all.iter().take(TODOS).enumerate() {
                let said = text(&x["text"], 300, &format!("todos.{n}.text"))?;
                if !said.is_empty() {
                    out.push(json!({ "text": said, "done": x["done"] == true }));
                }
            }
            json!(out)
        }
    };
    c.execute("UPDATE reviews SET rev = rev + 1, ours = ?2, action = ?3, todos = ?4 WHERE id = ?1", params![r.id, ours, action, todos.to_string()])?;
    if ours != r.ours || action != r.action {
        expense::log(c, r.expense_id, who, "review_answered", "", &util::clip(&r.action, 200), &util::clip(&action, 200))?;
    }
    Ok(json!({ "id": r.id }))
}
