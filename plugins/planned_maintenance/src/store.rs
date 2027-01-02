//! What every change shares: its author, its moment, and its line in the list of changes.
use crate::app::{Env, Who};
use crate::calc::{self, Date};
use crate::db;
use crate::rpc::{Out, user};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64
}

/// Names what was added together, so it can be taken back together.
pub fn batch() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    format!("{:x}-{:x}-{:x}", now(), std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed))
}

/// The name in the settings, else "me" in the language of the app.
pub fn me(c: &Connection, e: &Env) -> Out<String> {
    let name = db::setting(c, "settings")?["me"].as_str().unwrap_or_default().trim().to_string();
    Ok(if name.is_empty() { e.texts.t(&e.lang, "sample.me", &[]) } else { name })
}

/// The rank or department that came with the plugin and has this name in any language. A renamed one is no longer that.
pub fn usual(c: &Connection, e: &Env, table: &str, name: &str) -> Out<Option<i64>> {
    let group = if table == "ranks" { "rank" } else { "dept" };
    let rows = db::all(c, &format!("SELECT id, key FROM {table} WHERE key <> '' AND name = ''"), [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    let same = |key: &str| crate::LANGS.iter().any(|l| e.texts.t(l, &format!("{group}.{key}"), &[]).to_lowercase() == name.trim().to_lowercase());
    Ok(rows.into_iter().find(|(_, key)| same(key)).map(|(id, _)| id))
}

/// What a change is about. `target`: vessel, part, def, job, completion, hours, stay, comment, file, settings or move.
#[derive(Clone, Default)]
pub struct About {
    pub target: &'static str,
    pub id: Option<i64>,
    pub vessel: Option<i64>,
    pub component: Option<i64>,
    pub name: String,
    pub sample: bool,
}

/// One line in the list of changes. `field` is a key below `change.` in the words.
pub fn log(c: &Connection, who: &Who, about: &About, field: &str, was: &Value, now_is: &Value) -> Out<()> {
    let kept = |v: &Value| (!v.is_null()).then(|| v.to_string());
    c.execute(
        "INSERT INTO changes (at, by, ai, target, target_id, vessel, component, name, field, was, now, sample) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
        rusqlite::params![now(), who.name, who.ai, about.target, about.id, about.vessel, about.component, about.name, field, kept(was), kept(now_is), about.sample],
    )?;
    Ok(())
}

/// Text of at most `max` characters, without blanks around it.
pub fn clip(text: &str, max: usize) -> String {
    text.trim().chars().take(max).collect::<String>().trim_end().to_string()
}

/// `{ "bad": [{ "error", "vars", … }] }`: what stands in the way of saving, for the field it is about.
pub fn bad(rows: Vec<Value>) -> Value {
    json!({ "bad": rows })
}

/// The row a call is about.
pub fn id(args: &Value, key: &str) -> Out<i64> {
    args[key].as_i64().ok_or(user("error.gone"))
}

pub fn ids(args: &Value, key: &str) -> Vec<i64> {
    args[key].as_array().into_iter().flatten().filter_map(Value::as_i64).collect()
}

/// An empty day is none; anything else has to be a day.
pub fn day(v: &Value) -> Out<Option<Date>> {
    match v.as_str().map(str::trim) {
        None if v.is_null() => Ok(None),
        Some("") => Ok(None),
        Some(text) => calc::day(text).map(Some).ok_or(user("error.date")),
        None => Err(user("error.date")),
    }
}

/// A number that is not below zero, or nothing.
pub fn amount(v: &Value) -> Out<Option<f64>> {
    match v.as_f64() {
        Some(n) if (0.0..=1e15).contains(&n) => Ok(Some(n)),
        None if v.is_null() || v == "" => Ok(None),
        _ => Err(user("error.number")),
    }
}

/// `limit` and `offset` of a list, 200 rows when nothing is said.
pub fn page(args: &Value) -> (usize, usize) {
    let n = |key: &str| args[key].as_u64().map(|n| n as usize);
    (n("limit").unwrap_or(200).min(100_000), n("offset").unwrap_or(0))
}

/// Whether every word is somewhere in the texts.
pub fn found(q: &str, texts: &[&str]) -> bool {
    let all = texts.join(" ").to_lowercase();
    q.to_lowercase().split_whitespace().all(|word| all.contains(word))
}

/// The fields a call sets. A call that has nothing else may leave `set` out.
pub fn set_of(args: &Value) -> &Value {
    if args["set"].is_object() { &args["set"] } else { args }
}

/// Somebody saved since the window was opened: what the fields hold now. `force` writes over them.
pub fn clash(args: &Value, rev: i64, now_is: &Value) -> Option<Value> {
    if args["force"] == true || args["rev"].as_i64().is_none_or(|seen| seen == rev) {
        return None;
    }
    let fields = set_of(args).as_object().into_iter().flatten().filter(|(k, _)| now_is.get(k).is_some());
    let now_is: serde_json::Map<String, Value> = fields.map(|(k, _)| (k.clone(), now_is[k].clone())).collect();
    Some(json!({ "conflict": { "rev": rev, "now": now_is } }))
}

/// One line for each field that is not what it was.
pub fn log_changed(c: &Connection, who: &Who, about: &About, was: &Value, now_is: &Value) -> Out<()> {
    for (field, value) in now_is.as_object().into_iter().flatten().filter(|(k, v)| was[*k] != **v) {
        log(c, who, about, field, &was[field], value)?;
    }
    Ok(())
}

/// After something was deleted: forgets its files and gives their paths. What waited for approval of a job that is gone waits no more.
pub fn sweep(c: &Connection) -> Out<Vec<String>> {
    c.execute("UPDATE completions SET approval = 'none', rev = rev + 1 WHERE job IS NULL AND approval = 'wait'", [])?;
    let lost = "(owner = 'definition' AND owner_id NOT IN (SELECT id FROM definitions)) OR (owner = 'component' AND owner_id NOT IN (SELECT id FROM components))
        OR (owner = 'completion' AND owner_id NOT IN (SELECT id FROM completions))";
    let paths = db::all(c, &format!("SELECT path FROM files WHERE {lost}"), [], |r| r.get(0))?;
    c.execute(&format!("DELETE FROM files WHERE {lost}"), [])?;
    Ok(paths)
}

const RANKS: [(&str, &str, &str); 9] = [
    ("mas", "MAS", "deck"),
    ("co", "C/O", "deck"),
    ("o2", "2/O", "deck"),
    ("o3", "3/O", "deck"),
    ("bsn", "BSN", "deck"),
    ("ce", "C/E", "engine"),
    ("e2", "2/E", "engine"),
    ("e3", "3/E", "engine"),
    ("eto", "ETO", "electric"),
];

/// Fills in the usual ranks and departments the first time.
pub fn begin(c: &mut Connection) -> Out<()> {
    if db::setting(c, "begun")? == true {
        return Ok(());
    }
    let tx = c.transaction()?;
    if db::setting(&tx, "begun")? != true {
        for (n, key) in ["deck", "engine", "electric"].iter().enumerate() {
            tx.execute("INSERT INTO depts (key, ord) VALUES (?1, ?2)", (key, n as i64))?;
        }
        for (n, (key, abbr, dept)) in RANKS.iter().enumerate() {
            tx.execute("INSERT INTO ranks (key, abbr, dept, ord) VALUES (?1, ?2, (SELECT id FROM depts WHERE key = ?3), ?4)", (key, abbr, dept, n as i64))?;
        }
        db::put_setting(&tx, "begun", &json!(true))?;
    }
    Ok(tx.commit()?)
}
