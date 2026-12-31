//! What every part shares: how the storage is read and changed, the state the screen starts from, comments, views and short lists.
mod numbers;
mod settings;
mod undo;

use crate::docs;
use crate::{dates, money, people, sample};
use plugin_kit::rpc::{Out, Rpc, lock, s, user};
use plugin_kit::rusqlite::types::Value as Sql;
use plugin_kit::rusqlite::{Connection, params_from_iter};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, Env, db, now_ms};
use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::Duration;

pub use numbers::{claim, next_number};
pub use settings::{begin, currency, pref, put_pref, settings, settings_in, usual_method};
pub use undo::{Before, undoable};

pub type Work = fn(&Connection, &Env, &Value) -> Rpc;

/// Answers of the last saves, by storage and `once`: a second press of the same button gets the first answer.
static DONE: Mutex<VecDeque<(String, Value)>> = Mutex::new(VecDeque::new());
const DONE_KEPT: usize = 50;
/// The first screen does not wait longer for the country of the account.
const COUNTRY: Duration = Duration::from_millis(1500);
const DAY_MS: i64 = 86_400_000;

pub fn read(app: &App, a: &Value, work: Work) -> Rpc {
    work(&app.db()?, &app.env(), a)
}

/// One change in one transaction, done once for one `once`.
pub fn change(app: &App, a: &Value, work: Work) -> Rpc {
    let env = app.env();
    let once = s(a, "once");
    if once.is_empty() {
        return app.write(|c| work(c, &env, a));
    }
    let key = format!("{}|{once}", env.db.display());
    let mut done = lock(&DONE);
    if let Some((_, answer)) = done.iter().find(|(k, _)| *k == key) {
        return Ok(answer.clone());
    }
    let answer = app.write(|c| work(c, &env, a))?;
    if answer["ok"] != json!(false) {
        done.push_back((key, answer.clone()));
        if done.len() > DONE_KEPT {
            done.pop_front();
        }
    }
    Ok(answer)
}

// ---------- reading arguments ----------

pub fn id_of(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str()?.parse().ok()).filter(|n| *n > 0)
}

pub fn ids_of(v: &Value) -> Vec<i64> {
    let mut out: Vec<i64> = vec![];
    for id in v.as_array().into_iter().flatten().filter_map(id_of) {
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

/// A number a person typed: text, or a plain JSON number from an assistant.
pub fn typed(v: &Value) -> String {
    match v {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

/// A list, one part at a time.
pub fn page(a: &Value) -> (i64, i64) {
    (a["limit"].as_i64().unwrap_or(100).clamp(1, 100), a["offset"].as_i64().unwrap_or(0).max(0))
}

pub fn like(text: &str) -> String {
    format!("%{}%", text.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"))
}

pub fn date_or_null(v: &Value) -> Out<Option<String>> {
    match v.as_str().map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(day) => dates::parse(day).map(|d| Some(dates::text(d))),
    }
}

/// Puts the keys of one object into another.
pub fn join(on: &mut Value, more: Value) {
    if let Value::Object(more) = more {
        for (k, v) in more {
            on[k] = v;
        }
    }
}

pub fn problem(field: &str, line: Option<usize>, key: &str) -> Value {
    line.map_or_else(|| json!({ "field": field, "key": key }), |n| json!({ "field": field, "line": n, "key": key }))
}

/// Conditions of a list and their values, in the same order.
#[derive(Default)]
pub struct Where {
    sql: Vec<String>,
    pub args: Vec<Sql>,
}

impl Where {
    pub fn add(&mut self, sql: impl Into<String>, args: impl IntoIterator<Item = Sql>) {
        self.sql.push(format!("({})", sql.into()));
        self.args.extend(args);
    }

    pub fn text(&self) -> String {
        if self.sql.is_empty() { String::new() } else { format!("WHERE {}", self.sql.join(" AND ")) }
    }
}

pub fn exists(c: &Connection, sql: &str, args: &[Sql]) -> Out<bool> {
    Ok(db::one(c, &format!("SELECT 1 FROM {sql} LIMIT 1"), params_from_iter(args), |_| Ok(()))?.is_some())
}

pub fn t(env: &Env, key: &str, vars: &[(&str, String)]) -> String {
    env.texts.t(&env.lang, key, vars)
}

/// An amount as a person reads it, for the text of a problem.
pub fn said(c: &Connection, env: &Env, n: i64) -> Out<String> {
    Ok(money::money(n, &currency(c)?.0, &env.lang))
}

pub fn json_of(text: &str) -> Value {
    plugin_kit::serde_json::from_str(text).unwrap_or(Value::Null)
}

// ---------- the state ----------

pub fn is_sample_on(c: &Connection) -> Out<bool> {
    for table in ["customers", "docs", "items", "payments", "recurring"] {
        if exists(c, &format!("{table} WHERE sample = 1"), &[])? {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn state(app: &App, a: &Value) -> Rpc {
    let known = pref(&app.db()?, "currency")?.is_some();
    if !known {
        let country = app.host.ask("host.account", json!({}), COUNTRY).ok().and_then(|v| v["country"].as_str().map(String::from));
        let env = app.env();
        app.write(|c| begin(c, &env, country.as_deref()).map(|()| Value::Null))?;
    }
    read(app, a, state_in)
}

pub fn state_in(c: &Connection, _env: &Env, _a: &Value) -> Rpc {
    let count = |sql: &str| db::count(c, &format!("SELECT count(*) FROM {sql}"), []);
    let (docs, payments, recurring) = (count("docs")?, count("payments")?, count("recurring")?);
    let on = is_sample_on(c)?;
    let hidden = |sql: &str| db::all(c, sql, [], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "hidden": r.get::<_, bool>(2)? })));
    Ok(json!({
        "rev": db::rev(c)?,
        "today": dates::text(dates::today()),
        "settings": settings(c)?,
        "taxes": db::all(c, "SELECT id, name, rate, hidden FROM taxes ORDER BY id", [], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "rate": money::text(r.get(2)?, 3), "hidden": r.get::<_, bool>(3)? })))?,
        "staff": hidden("SELECT id, name, hidden FROM staff ORDER BY name COLLATE NOCASE, id")?,
        "methods": hidden("SELECT id, name, hidden FROM pay_methods ORDER BY id")?,
        "price_lists": db::all(c, "SELECT id, name, mode, percent FROM price_lists ORDER BY name COLLATE NOCASE, id", [], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "mode": r.get::<_, String>(2)?, "percent": money::text(r.get(3)?, 3) })))?,
        "views": views(c)?,
        "stars": db::all(c, "SELECT kind, view FROM stars ORDER BY kind, view", [], |r| Ok(json!({ "kind": r.get::<_, String>(0)?, "view": r.get::<_, String>(1)? })))?,
        "recent": recent(c)?,
        "counts": { "quote": count("docs WHERE kind = 'quote'")?, "delivery": count("docs WHERE kind = 'delivery'")?, "invoice": count("docs WHERE kind = 'invoice'")?,
            "recurring": recurring, "payment": payments, "customer": count("customers")?, "item": count("items")? },
        "sample": on,
        "empty": docs + payments + recurring == 0,
        "sample_ok": docs + payments + recurring == 0 && !on,
        "sample_texts": if on { pref(c, "sample_texts")? } else { None },
        "currencies": settings::CURRENCIES,
    }))
}

pub fn rev(app: &App, _a: &Value) -> Rpc {
    Ok(json!({ "rev": db::rev(&app.db()?)?, "today": dates::text(dates::today()) }))
}

fn recent(c: &Connection) -> Out<Vec<Value>> {
    let sql = "SELECT r.owner, r.owner_id, coalesce(d.kind, r.owner), coalesce(d.number, p.number, ''), coalesce(d.who_name, k.display, pk.display, '')
        FROM recent r LEFT JOIN docs d ON r.owner = 'doc' AND d.id = r.owner_id LEFT JOIN customers k ON r.owner = 'customer' AND k.id = r.owner_id
        LEFT JOIN payments p ON r.owner = 'payment' AND p.id = r.owner_id LEFT JOIN customers pk ON pk.id = p.customer_id
        WHERE coalesce(d.id, k.id, p.id) IS NOT NULL ORDER BY r.at DESC, r.rowid DESC LIMIT 10";
    Ok(db::all(c, sql, [], |r| Ok(json!({ "owner": r.get::<_, String>(0)?, "id": r.get::<_, i64>(1)?, "kind": r.get::<_, String>(2)?, "number": r.get::<_, String>(3)?, "name": r.get::<_, String>(4)? })))?)
}

/// Remembers what was opened. It is no change of the data: the counter stays.
pub fn opened(app: &App, owner: &str, id: i64) -> Out<()> {
    let c = app.db()?;
    c.execute("INSERT INTO recent (owner, owner_id, at) VALUES (?1, ?2, ?3) ON CONFLICT (owner, owner_id) DO UPDATE SET at = excluded.at", (owner, id, now_ms()))?;
    c.execute("DELETE FROM recent WHERE rowid NOT IN (SELECT rowid FROM recent ORDER BY at DESC LIMIT 30)", [])?;
    Ok(())
}

pub fn lookup(app: &App, a: &Value) -> Rpc {
    read(app, a, lookup_in)
}

pub fn lookup_in(c: &Connection, env: &Env, a: &Value) -> Rpc {
    const EACH: i64 = 6;
    let q = s(a, "q");
    if q.is_empty() {
        return Ok(json!({ "docs": [], "customers": [], "items": [] }));
    }
    let part = json!({ "q": q, "limit": EACH });
    let found = like(&q);
    let docs = docs::rows(c, dates::today(), "WHERE d.number LIKE ? ESCAPE '\\' OR d.ref LIKE ? ESCAPE '\\' OR d.order_no LIKE ? ESCAPE '\\' OR d.who_name LIKE ? ESCAPE '\\' ORDER BY d.date DESC, d.id DESC LIMIT 6", &[found.clone().into(), found.clone().into(), found.clone().into(), found.into()])?;
    Ok(json!({ "docs": docs, "customers": people::customer_list_in(c, env, &part)?["rows"], "items": people::item_list_in(c, env, &part)?["rows"] }))
}

// ---------- comments and history ----------

/// Writes a line of the history. Gives its id, for what is taken back together with it.
pub fn event(c: &Connection, owner: &str, id: i64, what: &str, data: Value) -> Out<i64> {
    let mut data = data;
    data["what"] = json!(what);
    c.execute("INSERT INTO comments (owner, owner_id, kind, data, at) VALUES (?1, ?2, 'event', ?3, ?4)", (owner, id, data.to_string(), now_ms()))?;
    Ok(c.last_insert_rowid())
}

fn owner_of(c: &Connection, a: &Value) -> Out<(String, i64)> {
    let owner = s(a, "owner");
    let table = match owner.as_str() {
        "doc" => "docs",
        "customer" => "customers",
        "payment" => "payments",
        _ => return Err(user("error.gone")),
    };
    let id = id_of(&a["id"]).ok_or_else(|| user("error.gone"))?;
    if exists(c, &format!("{table} WHERE id = ?1"), &[id.into()])? { Ok((owner, id)) } else { Err(user("error.gone")) }
}

pub fn comment_list(app: &App, a: &Value) -> Rpc {
    read(app, a, comment_list_in)
}

pub fn comment_list_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    let (owner, id) = owner_of(c, a)?;
    let rows = db::all(c, "SELECT id, kind, text, data, at FROM comments WHERE owner = ?1 AND owner_id = ?2 ORDER BY at, id", (owner, id), |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "kind": r.get::<_, String>(1)?, "text": r.get::<_, String>(2)?, "data": json_of(&r.get::<_, String>(3)?), "at": r.get::<_, i64>(4)? }))
    })?;
    Ok(json!({ "rows": rows }))
}

pub fn comment_save(app: &App, a: &Value) -> Rpc {
    change(app, a, comment_save_in)
}

pub fn comment_save_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    let text = s(a, "text");
    if text.is_empty() {
        return Err(user("bad.need"));
    }
    if text.chars().count() > 5000 {
        return Err(user("bad.long"));
    }
    let id = if let Some(id) = id_of(&a["comment"]) {
        if c.execute("UPDATE comments SET text = ?2 WHERE id = ?1 AND kind = 'comment'", (id, &text))? == 0 {
            return Err(user("error.gone"));
        }
        id
    } else {
        let (owner, of) = owner_of(c, a)?;
        c.execute("INSERT INTO comments (owner, owner_id, kind, text, at) VALUES (?1, ?2, 'comment', ?3, ?4)", (owner, of, &text, now_ms()))?;
        c.last_insert_rowid()
    };
    db::bump(c)?;
    Ok(json!({ "comment": id }))
}

pub fn comment_delete(app: &App, a: &Value) -> Rpc {
    change(app, a, comment_delete_in)
}

pub fn comment_delete_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    let id = id_of(&a["comment"]).ok_or_else(|| user("error.gone"))?;
    if c.execute("DELETE FROM comments WHERE id = ?1 AND kind = 'comment'", [id])? == 0 {
        return Err(user("error.gone"));
    }
    db::bump(c)?;
    Ok(json!({}))
}

/// Everything that hangs on a document, a customer or a payment and goes with it.
pub fn forget(c: &Connection, env: &Env, owner: &str, id: i64) -> Out<()> {
    c.execute("DELETE FROM comments WHERE owner = ?1 AND owner_id = ?2", (owner, id))?;
    c.execute("DELETE FROM recent WHERE owner = ?1 AND owner_id = ?2", (owner, id))?;
    drop_files(c, env, "owner = ?1 AND owner_id = ?2", &[owner.to_string().into(), id.into()])
}

pub fn drop_files(c: &Connection, env: &Env, which: &str, args: &[Sql]) -> Out<()> {
    let paths: Vec<String> = db::all(c, &format!("SELECT path FROM files WHERE {which}"), params_from_iter(args), |r| r.get(0))?;
    c.execute(&format!("DELETE FROM files WHERE {which}"), params_from_iter(args))?;
    for path in paths {
        if let Err(e) = std::fs::remove_file(env.data.join(&path)) {
            eprintln!("a file was not removed: {e}");
        }
    }
    Ok(())
}

/// Gives the files of a form to what was saved, and removes the ones the person took off.
pub fn take_files(c: &Connection, env: &Env, owner: &str, id: i64, files: &Value) -> Out<()> {
    let Some(files) = files.as_array() else { return Ok(()) };
    let ids: Vec<String> = files.iter().filter_map(|f| id_of(&f["id"]).or_else(|| id_of(f))).map(|n| n.to_string()).collect();
    let list = ids.join(",");
    drop_files(c, env, &format!("owner = ?1 AND owner_id = ?2 AND id NOT IN ({list})"), &[owner.to_string().into(), id.into()])?;
    c.execute(&format!("UPDATE files SET owner_id = ?2 WHERE owner = ?1 AND owner_id = 0 AND id IN ({list})"), (owner, id))?;
    Ok(())
}

pub fn files_of(c: &Connection, owner: &str, id: i64) -> Out<Vec<Value>> {
    Ok(db::all(c, "SELECT id, name, size FROM files WHERE owner = ?1 AND owner_id = ?2 ORDER BY id", (owner, id), |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "size": r.get::<_, i64>(2)? })))?)
}

/// Files of forms nobody saved.
pub fn sweep(c: &Connection, env: &Env) -> Out<()> {
    drop_files(c, env, "owner IN ('doc', 'payment') AND owner_id = 0 AND at < ?1", &[(now_ms() - DAY_MS).into()])
}

// ---------- views ----------

const VIEW_KINDS: [&str; 5] = ["quote", "delivery", "invoice", "recurring", "payment"];
const MOST_RULES: usize = 5;

fn views(c: &Connection) -> Out<Vec<Value>> {
    Ok(db::all(c, "SELECT id, kind, name, rules, columns FROM views ORDER BY name COLLATE NOCASE", [], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "kind": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?, "rules": json_of(&r.get::<_, String>(3)?), "columns": json_of(&r.get::<_, String>(4)?) }))
    })?)
}

pub fn view_save(app: &App, a: &Value) -> Rpc {
    change(app, a, view_save_in)
}

pub fn view_save_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    let v = &a["view"];
    let (id, kind, name) = (id_of(&v["id"]), s(v, "kind"), s(v, "name"));
    let rules: Vec<Value> = v["rules"].as_array().cloned().unwrap_or_default();
    let columns: Vec<&str> = v["columns"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let mut problems = vec![];
    if !VIEW_KINDS.contains(&kind.as_str()) {
        problems.push(problem("kind", None, "bad.kind"));
    }
    if name.is_empty() || name.chars().count() > 60 {
        problems.push(problem("name", None, if name.is_empty() { "bad.need" } else { "bad.long" }));
    } else if exists(c, "views WHERE kind = ?1 AND name = ?2 AND id <> ?3", &[kind.clone().into(), name.clone().into(), id.unwrap_or(0).into()])? {
        problems.push(problem("name", None, "bad.name_used"));
    }
    if rules.len() > MOST_RULES {
        problems.push(problem("rules", None, "bad.rules_many"));
    }
    let currency = currency(c)?;
    for (n, rule) in rules.iter().enumerate() {
        if let Err(e) = docs::rule(rule, currency.1) {
            problems.push(problem("rules", Some(n), &e.1));
        }
    }
    if !problems.is_empty() {
        return Ok(json!({ "ok": false, "problems": problems }));
    }
    let id = if let Some(id) = id {
        if c.execute("UPDATE views SET name = ?2, rules = ?3, columns = ?4 WHERE id = ?1", (id, &name, json!(rules).to_string(), json!(columns).to_string()))? == 0 {
            return Err(user("error.gone"));
        }
        id
    } else {
        c.execute("INSERT INTO views (kind, name, rules, columns) VALUES (?1, ?2, ?3, ?4)", (&kind, &name, json!(rules).to_string(), json!(columns).to_string()))?;
        c.last_insert_rowid()
    };
    db::bump(c)?;
    Ok(json!({ "ok": true, "id": id }))
}

pub fn view_delete(app: &App, a: &Value) -> Rpc {
    change(app, a, view_delete_in)
}

pub fn view_delete_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    let id = id_of(&a["id"]).ok_or_else(|| user("error.gone"))?;
    let kept = Before::keep(c, &[("views", "id = ?1", json!(id)), ("stars", "view = ?1", json!(format!("v{id}")))])?;
    c.execute("DELETE FROM stars WHERE view = ?1", [format!("v{id}")])?;
    if c.execute("DELETE FROM views WHERE id = ?1", [id])? == 0 {
        return Err(user("error.gone"));
    }
    db::bump(c)?;
    Ok(json!({ "undo": kept.token(c)? }))
}

pub fn view_star(app: &App, a: &Value) -> Rpc {
    change(app, a, view_star_in)
}

pub fn view_star_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    let (kind, view) = (s(a, "kind"), typed(&a["view"]));
    if !VIEW_KINDS.contains(&kind.as_str()) || view.is_empty() || view.len() > 40 {
        return Err(user("error.gone"));
    }
    if a["on"].as_bool().unwrap_or(true) {
        c.execute("INSERT OR IGNORE INTO stars (kind, view) VALUES (?1, ?2)", (kind, view))?;
    } else {
        c.execute("DELETE FROM stars WHERE kind = ?1 AND view = ?2", (kind, view))?;
    }
    db::bump(c)?;
    Ok(json!({}))
}

// ---------- taxes, people in charge, ways to be paid ----------

fn list_table(a: &Value) -> Out<&'static str> {
    match s(a, "what").as_str() {
        "tax" => Ok("taxes"),
        "staff" => Ok("staff"),
        "method" => Ok("pay_methods"),
        _ => Err(user("error.gone")),
    }
}

pub fn list_save(app: &App, a: &Value) -> Rpc {
    change(app, a, list_save_in)
}

pub fn list_save_in(c: &Connection, env: &Env, a: &Value) -> Rpc {
    begin(c, env, None)?;
    let table = list_table(a)?;
    let id = id_of(&a["id"]);
    let (name, rate_now): (String, i64) = match id {
        None => (String::new(), 0),
        Some(id) => {
            let rate = if table == "taxes" { "rate" } else { "0" };
            db::one(c, &format!("SELECT name, {rate} FROM {table} WHERE id = ?1"), [id], |r| Ok((r.get(0)?, r.get(1)?)))?.ok_or_else(|| user("error.gone"))?
        }
    };
    let name = if a["name"].is_string() { s(a, "name") } else { name };
    let mut problems = vec![];
    if name.is_empty() || name.chars().count() > 60 {
        problems.push(problem("name", None, if name.is_empty() { "bad.need" } else { "bad.long" }));
    }
    let mut rate = rate_now;
    if table == "taxes" && (id.is_none() || !a["rate"].is_null()) {
        match money::parse(&typed(&a["rate"]), 3) {
            Ok(n) if (0..=money::WHOLE).contains(&n) => rate = n,
            Ok(_) => problems.push(problem("rate", None, "bad.percent")),
            Err(e) => problems.push(problem("rate", None, &e.1)),
        }
    }
    let same = if table == "taxes" { "AND rate = ?3" } else { "AND ?3 = ?3" };
    if exists(c, &format!("{table} WHERE name = ?1 AND id <> ?2 {same}"), &[name.clone().into(), id.unwrap_or(0).into(), rate.into()])? {
        problems.push(problem("name", None, "bad.name_used"));
    }
    if !problems.is_empty() {
        return Ok(json!({ "ok": false, "problems": problems }));
    }
    let id = if let Some(id) = id {
        c.execute(&format!("UPDATE {table} SET name = ?2, hidden = coalesce(?3, hidden) WHERE id = ?1"), (id, &name, a["hidden"].as_bool()))?;
        id
    } else {
        let extra = if table == "taxes" { (", rate", ", 0") } else { ("", "") };
        c.execute(&format!("INSERT INTO {table} (name, hidden{}) VALUES (?1, ?2{})", extra.0, extra.1), (&name, a["hidden"].as_bool().unwrap_or(false)))?;
        c.last_insert_rowid()
    };
    if table == "taxes" {
        c.execute("UPDATE taxes SET rate = ?2 WHERE id = ?1", (id, rate))?;
    }
    db::bump(c)?;
    Ok(json!({ "ok": true, "id": id }))
}

pub fn list_delete(app: &App, a: &Value) -> Rpc {
    change(app, a, list_delete_in)
}

pub fn list_delete_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    let table = list_table(a)?;
    let id = id_of(&a["id"]).ok_or_else(|| user("error.gone"))?;
    let used: &[&str] = match table {
        "taxes" => &["doc_lines WHERE tax_id = ?1", "customers WHERE tax_id = ?1", "items WHERE tax_id = ?1", "recurring r, json_each(r.doc, '$.lines') l WHERE json_extract(l.value, '$.tax') = ?1"],
        "staff" => &["docs WHERE staff_id = ?1", "recurring WHERE json_extract(doc, '$.staff') = ?1"],
        _ => &["payments WHERE method_id = ?1"],
    };
    for sql in used {
        if exists(c, sql, &[id.into()])? {
            return Ok(json!({ "ok": false, "used": true }));
        }
    }
    c.execute(&format!("DELETE FROM {table} WHERE id = ?1"), [id])?;
    db::bump(c)?;
    Ok(json!({ "ok": true }))
}

pub fn settings_save(app: &App, a: &Value) -> Rpc {
    change(app, a, settings_in)
}

pub fn undo(app: &App, a: &Value) -> Rpc {
    change(app, a, undo_in)
}

pub fn undo_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    undo::back(c, &s(a, "token"))
}

/// The company shown while the sample is on and the person has not written their own.
pub(crate) fn shown_company(c: &Connection, company: &mut Value) -> Out<()> {
    let own = ["name", "tax_no", "owner", "address", "phone", "email", "bank"].iter().any(|k| company[*k].as_str().is_some_and(|n| !n.is_empty()));
    let made_up = if own || !is_sample_on(c)? { None } else { pref(c, sample::COMPANY)? };
    company["sample"] = json!(made_up.is_some());
    for (k, v) in made_up.iter().filter_map(Value::as_object).flatten() {
        company[k] = v.clone();
    }
    Ok(())
}
