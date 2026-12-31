//! What a person writes and changes by hand on the screen. `wrong` names the boxes to correct; then nothing is kept.
use crate::amount::{self, typed_qty};
use crate::book::{self, GROUPS, List, Month, OWED_MAX, STOCK_MAX};
use crate::draft::{line_row, owed_row, people, stock_row};
use crate::rpc::{Out, Rpc, s, user};
use crate::view::{View, profit};
use crate::{day, db};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::collections::HashSet;

pub const TITLE_MAX: usize = 80;
pub const BODY_MAX: usize = 300;
pub const TODOS_LISTED: i64 = 300;

fn wrong(field: &str, key: &str) -> Rpc {
    Ok(json!({ "wrong": [{ "field": field, "key": key }] }))
}

/// `{ name: key }` as a list.
fn wrongs(bad: &Value) -> Rpc {
    let list: Vec<Value> = bad.as_object().into_iter().flatten().map(|(field, key)| json!({ "field": field, "key": key })).collect();
    Ok(json!({ "wrong": list }))
}

/// A panel sends what its boxes held before they were changed. When that is not what is kept now, nothing is saved.
fn stale(args: &Value, now: Option<Value>) -> bool {
    args["was"].is_object() && now != Some(args["was"].clone())
}

fn read_again() -> Rpc {
    Ok(json!({ "stale": true }))
}

pub fn bad_month(v: &View, m: &str) -> Option<&'static str> {
    if day::first(m).is_none() {
        Some("bad.month")
    } else {
        (m > day::month_of(v.today).as_str()).then_some("bad.month_late")
    }
}

pub fn month_get(v: &View, c: &Connection, month: &str) -> Rpc {
    if bad_month(v, month).is_some() {
        return Err(user("error.gone"));
    }
    let m = book::month(c, month)?;
    let last = book::month(c, &day::shift(month, -1))?;
    let (mut groups, mut names) = (json!({}), json!({}));
    for (g, id) in GROUPS.iter().enumerate() {
        let rows: Vec<Value> = m.groups[g].iter().map(|l| json!({ "name": l.name, "amount": l.amount, "amount_text": v.money.digits(l.amount, false) })).collect();
        groups[id] = json!({ "rows": rows, "none": m.none[g] });
        names[id] = json!(last.groups[g].iter().map(|l| &l.name).collect::<Vec<_>>());
    }
    Ok(json!({ "month": month, "groups": groups, "people_text": m.people.map_or(String::new(), |n| n.to_string()), "last_names": names,
        "receivables": m.owed.as_ref().map(|l| json!({ "n": l.rows.len(), "sum": m.owed_sum() })), "stock": m.stock.as_ref().map(|l| json!({ "n": l.rows.len(), "sum": m.stock_sum(&v.items) })),
        "lines": m.groups.iter().map(Vec::len).sum::<usize>() }))
}

/// The month as it is written, and what has to be corrected.
fn month_read(v: &View, args: &Value) -> (Month, Vec<Value>) {
    let mut m = Month::default();
    let mut out = vec![];
    if let Some(key) = bad_month(v, &s(args, "month")) {
        out.push(json!({ "group": null, "row": null, "field": "month", "key": key }));
    }
    for (g, id) in GROUPS.iter().enumerate() {
        let given = &args["groups"][id];
        let mut seen = HashSet::new();
        for (n, r) in given["rows"].as_array().into_iter().flatten().enumerate() {
            if s(r, "name").is_empty() && s(r, "amount_text").is_empty() {
                continue;
            }
            match line_row(v, r) {
                Ok(l) if seen.insert(l.key.clone()) => m.groups[g].push(l),
                Ok(_) => out.push(json!({ "group": id, "row": n, "field": "name", "key": "bad.same_name" })),
                Err(bad) => out.extend(bad.as_object().into_iter().flatten().map(|(field, key)| json!({ "group": id, "row": n, "field": field, "key": key }))),
            }
        }
        if m.groups[g].len() > book::LINES_MAX {
            out.push(json!({ "group": id, "row": book::LINES_MAX, "field": "name", "key": "bad.many" }));
        }
        m.none[g] = m.groups[g].is_empty() && given["none"] == true;
    }
    let text = s(args, "people_text");
    m.people = people(&text, &v.money.lang);
    if !text.is_empty() && m.people.is_none() {
        out.push(json!({ "group": null, "row": null, "field": "people", "key": "bad.people" }));
    }
    (m, out)
}

pub fn month_check(v: &View, args: &Value) -> Rpc {
    let (m, wrong) = month_read(v, args);
    let mut sums = json!({});
    for (g, id) in GROUPS.iter().enumerate() {
        sums[id] = json!(m.sum(g));
    }
    Ok(json!({ "sums": sums, "profit": profit(&m).value, "wrong": wrong }))
}

/// What can be written in the panel of a month, without the empty lines it adds.
fn boxes_of(month: &Value, part: &str) -> Value {
    if part != "groups" {
        return json!(s(month, part));
    }
    let of = |g: &Value| {
        let rows: Vec<Value> = g["rows"].as_array().into_iter().flatten().map(|r| json!([s(r, "name"), s(r, "amount_text")])).filter(|r| *r != json!(["", ""])).collect();
        json!([rows, g["none"] == true])
    };
    GROUPS.iter().map(|id| of(&month[part][id])).collect()
}

pub fn month_save(v: &View, c: &Connection, args: &Value) -> Rpc {
    let month = s(args, "month");
    if args["was"].is_object() {
        let now = month_get(v, c, &month)?;
        if ["groups", "people_text"].iter().any(|k| boxes_of(&now, k) != boxes_of(&args["was"], k)) {
            return read_again();
        }
    }
    let (m, wrong) = month_read(v, args);
    if !wrong.is_empty() {
        return Ok(json!({ "wrong": wrong }));
    }
    for g in 0..5 {
        book::set_lines(c, &month, g, &m.groups[g], false)?;
        book::set_none(c, &month, g, m.none[g])?;
    }
    book::set_people(c, &month, m.people, false)?;
    book::touch(c, &v.money)?;
    Ok(json!({ "month": month }))
}

pub fn month_delete(v: &View, c: &Connection, args: &Value) -> Rpc {
    let parts: Vec<String> = args["parts"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
    book::delete_month(c, &s(args, "month"), &parts)?;
    book::touch(c, &v.money)?;
    Ok(json!({}))
}

pub fn none_set(v: &View, c: &Connection, args: &Value) -> Rpc {
    let month = s(args, "month");
    let g = book::group(&s(args, "group")).filter(|_| bad_month(v, &month).is_none()).ok_or_else(|| user("error.gone"))?;
    book::set_none(c, &month, g, args["on"] == true)?;
    book::touch(c, &v.money)?;
    Ok(json!({}))
}

pub fn owed_save(v: &View, c: &Connection, args: &Value) -> Rpc {
    let month = s(args, "month");
    if let Some(key) = bad_month(v, &month) {
        return wrong("name", key);
    }
    let m = book::month(c, &month)?;
    let List { as_of, mut rows } = m.owed.unwrap_or(List { as_of: day::end(&month, v.today).unwrap_or(v.today), rows: vec![] });
    let id = args["id"].as_i64().unwrap_or(0);
    if stale(args, rows.iter().find(|r| r.id == id).map(|r| v.owed_boxes(r))) {
        return read_again();
    }
    let mut row = match owed_row(v, args, Some(as_of)) {
        Ok(r) => r,
        Err(bad) => return wrongs(&bad),
    };
    row.id = id;
    if rows.iter().any(|r| r.key == row.key && r.id != row.id) {
        return wrong("name", "bad.same_name");
    }
    let key = row.key.clone();
    if let Some(id) = Some(row.id).filter(|id| *id > 0) {
        *rows.iter_mut().find(|r| r.id == id).ok_or_else(|| user("error.gone"))? = row;
    } else if rows.len() >= OWED_MAX {
        return wrong("name", "bad.many");
    } else {
        rows.push(row);
    }
    book::set_owed(c, &month, as_of, &rows, false)?;
    book::touch(c, &v.money)?;
    Ok(json!({ "id": db::one(c, "SELECT id FROM receivables WHERE month = ?1 AND key = ?2", (&month, &key), |r| r.get::<_, i64>(0))? }))
}

pub fn stock_save(v: &View, c: &Connection, args: &Value) -> Rpc {
    let month = s(args, "month");
    if let Some(key) = bad_month(v, &month) {
        return wrong("name", key);
    }
    let m = book::month(c, &month)?;
    let List { as_of, mut rows } = m.stock.unwrap_or(List { as_of: day::end(&month, v.today).unwrap_or(v.today), rows: vec![] });
    let id = args["id"].as_i64().unwrap_or(0);
    if stale(args, rows.iter().find(|r| r.id == id).map(|r| v.stock_boxes(r))) {
        return read_again();
    }
    let read = match stock_row(v, args) {
        Ok(r) => r,
        Err(bad) => return wrongs(&bad),
    };
    let mut row = read.stock;
    row.id = id;
    if rows.iter().any(|r| r.key == row.key && r.id != row.id) {
        return wrong("name", "bad.same_name");
    }
    let (key, name) = (row.key.clone(), row.name.clone());
    if let Some(id) = Some(row.id).filter(|id| *id > 0) {
        *rows.iter_mut().find(|r| r.id == id).ok_or_else(|| user("error.gone"))? = row;
    } else if rows.len() >= STOCK_MAX {
        return wrong("name", "bad.many");
    } else {
        rows.push(row);
    }
    book::set_stock(c, &month, as_of, &rows, false)?;
    book::set_item(c, &name, Some(read.safety), Some(args["not_stock"] == true), false)?;
    book::touch(c, &v.money)?;
    Ok(json!({ "id": db::one(c, "SELECT id FROM stock WHERE month = ?1 AND key = ?2", (&month, &key), |r| r.get::<_, i64>(0))? }))
}

pub fn row_delete(v: &View, c: &Connection, what: &str, args: &Value) -> Rpc {
    let month = s(args, "month");
    let id = args["id"].as_i64().unwrap_or(0);
    let m = book::month(c, &month)?;
    let gone = || user("error.gone");
    if what == "stock" {
        let List { as_of, mut rows } = m.stock.ok_or_else(gone)?;
        let at = rows.iter().position(|r| r.id == id).ok_or_else(gone)?;
        rows.remove(at);
        book::set_stock(c, &month, as_of, &rows, false)?;
    } else {
        let List { as_of, mut rows } = m.owed.ok_or_else(gone)?;
        let at = rows.iter().position(|r| r.id == id).ok_or_else(gone)?;
        rows.remove(at);
        book::set_owed(c, &month, as_of, &rows, false)?;
    }
    book::touch(c, &v.money)?;
    Ok(json!({}))
}

pub fn as_of_set(v: &View, c: &Connection, args: &Value) -> Rpc {
    let (what, month) = (s(args, "what"), s(args, "month"));
    let Some(d) = day::read(&s(args, "date")).filter(|d| day::month_of(*d) == month && *d <= v.today) else {
        return wrong("as_of", "bad.as_of");
    };
    if db::count(c, "SELECT count(*) FROM lists WHERE what = ?1 AND month = ?2", (&what, &month))? == 0 {
        return Err(user("error.gone"));
    }
    book::set_as_of(c, &what, &month, d, false)?;
    book::touch(c, &v.money)?;
    Ok(json!({}))
}

pub fn item_set(v: &View, c: &Connection, args: &Value) -> Rpc {
    let name = s(args, "name");
    if name.is_empty() {
        return Err(user("error.gone"));
    }
    let safety = match args["safety_text"].as_str().map(str::trim) {
        None => None,
        Some("") => Some(None),
        Some(x) => match typed_qty(x, &v.money.lang).filter(|n| *n >= 0) {
            Some(n) => Some(Some(n)),
            None => return wrong("safety", "bad.safety"),
        },
    };
    // The box in the table sends what it showed, as the panels do, or what was typed and saved in it just before.
    if let Some(was) = args["was_safety"].as_str() {
        let now = v.items.get(&amount::key(&name)).and_then(|i| i.safety);
        let was = if was.trim().is_empty() { Some(None) } else { typed_qty(was, &v.money.lang).map(Some) };
        if was != Some(now) {
            return read_again();
        }
    }
    book::set_item(c, &name, safety, args["not_stock"].as_bool(), false)?;
    book::touch(c, &v.money)?;
    Ok(json!({}))
}

fn cut(text: &str, most: usize) -> String {
    text.trim().chars().take(most).collect()
}

/// The first of them. `todos_count` tells how many there are.
pub fn todos(c: &Connection) -> Out<Vec<Value>> {
    let sql = "SELECT id, title, body, month, done_at FROM todos ORDER BY done_at IS NOT NULL, done_at DESC, id DESC LIMIT ?1";
    Ok(db::all(c, sql, [TODOS_LISTED], |r| {
        let done: Option<i64> = r.get(4)?;
        Ok(json!({ "id": r.get::<_, i64>(0)?, "title": r.get::<_, String>(1)?, "body": r.get::<_, String>(2)?, "month": r.get::<_, String>(3)?, "done": done.is_some(), "done_at": done }))
    })?)
}

/// All, and those that are open.
pub fn todos_count(c: &Connection) -> Out<(i64, i64)> {
    Ok((db::count(c, "SELECT count(*) FROM todos", [])?, db::count(c, "SELECT count(*) FROM todos WHERE done_at IS NULL", [])?))
}

pub fn todo_new(c: &Connection, title: &str, body: &str, month: &str, sample: bool) -> Out<i64> {
    c.execute("INSERT INTO todos (title, body, month, at, sample) VALUES (?1, ?2, ?3, ?4, ?5)", params![cut(&amount::clip(title), TITLE_MAX), cut(body, BODY_MAX), month, day::now_ms(), sample])?;
    let id = c.last_insert_rowid();
    db::bump(c)?;
    Ok(id)
}

pub fn todo_add(v: &View, c: &Connection, args: &Value) -> Rpc {
    if s(args, "title").is_empty() {
        return wrong("title", "bad.title");
    }
    let month = Some(s(args, "month")).filter(|m| day::first(m).is_some()).unwrap_or_else(|| v.month.clone());
    Ok(json!({ "id": todo_new(c, &s(args, "title"), &s(args, "body"), &month, false)? }))
}

pub fn todo_update(c: &Connection, args: &Value) -> Rpc {
    let id = args["id"].as_i64().unwrap_or(0);
    let now = db::one(c, "SELECT title, body FROM todos WHERE id = ?1", [id], |r| Ok(json!({ "title": r.get::<_, String>(0)?, "body": r.get::<_, String>(1)? })))?;
    if stale(args, now.clone()) {
        return read_again();
    }
    if now.is_none() {
        return Err(user("error.gone"));
    }
    if args["title"].is_string() {
        if s(args, "title").is_empty() {
            return wrong("title", "bad.title");
        }
        c.execute("UPDATE todos SET title = ?2 WHERE id = ?1", params![id, cut(&amount::clip(&s(args, "title")), TITLE_MAX)])?;
    }
    if args["body"].is_string() {
        c.execute("UPDATE todos SET body = ?2 WHERE id = ?1", params![id, cut(&s(args, "body"), BODY_MAX)])?;
    }
    if day::first(&s(args, "month")).is_some() {
        c.execute("UPDATE todos SET month = ?2 WHERE id = ?1", params![id, s(args, "month")])?;
    }
    if let Some(done) = args["done"].as_bool() {
        c.execute("UPDATE todos SET done_at = CASE WHEN ?2 THEN coalesce(done_at, ?3) END WHERE id = ?1", params![id, done, day::now_ms()])?;
    }
    db::bump(c)?;
    Ok(json!({}))
}

pub fn todo_delete(c: &Connection, ids: &[i64]) -> Rpc {
    for id in ids {
        c.execute("DELETE FROM todos WHERE id = ?1", [id])?;
    }
    db::bump(c)?;
    Ok(json!({}))
}

pub fn settings(c: &Connection, currency: Option<&str>, old_days: Option<i64>) -> Out<()> {
    if let Some(cur) = currency {
        book::set_currency(c, cur)?;
    }
    if let Some(n) = old_days {
        db::put_setting(c, "old_days", &json!(n))?;
    }
    Ok(db::bump(c)?)
}

pub fn days(n: i64) -> Option<i64> {
    (30..=365).contains(&n).then_some(n)
}

pub fn settings_save(v: &View, c: &Connection, args: &Value) -> Rpc {
    let mut old = None;
    if let Some(text) = args["old_days_text"].as_str() {
        old = typed_qty(text, &v.money.lang).filter(|n| n % 1000 == 0).and_then(|n| days(n / 1000));
        if old.is_none() {
            return wrong("old_days", "bad.days");
        }
    }
    settings(c, args["currency"].as_str(), old)?;
    Ok(json!({}))
}
