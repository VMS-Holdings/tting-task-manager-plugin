//! Records of every kind, their history, numbers and files. Everything that is saved goes through here.
use crate::clock;
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use chrono::NaiveDate;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::{self, Connection, Row, params};
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{Env, db, unique};
use std::sync::{Mutex, PoisonError};

pub const TITLE_MAX: usize = 200;
pub const TEXT_MAX: usize = 5000;
const FILE_MAX: usize = 20 * 1024 * 1024;
/// Who did it, when it was the app's assistant.
pub const ASSISTANT: &str = "@ai";

/// The last connection that closes takes the write-ahead log away, and nobody else can read the storage at that moment. Each request
/// opens one of its own, so this one stays open as long as the plugin runs.
static OPEN: Mutex<Option<Connection>> = Mutex::new(None);

pub fn hold(c: Option<Connection>) {
    *OPEN.lock().unwrap_or_else(PoisonError::into_inner) = c;
}

/// What a change needs to know: the open transaction, the person's language and who asks.
pub struct Cx<'a> {
    pub c: &'a Connection,
    pub env: &'a Env,
    pub who: String,
    pub now: i64,
}

impl Cx<'_> {
    pub fn t(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.env.texts.t(&self.env.lang, key, vars)
    }

    /// Lines of one text, kept as `a|b|c`.
    pub fn list(&self, key: &str) -> Vec<String> {
        self.t(key, &[]).split('|').map(|x| x.trim().to_string()).collect()
    }

    pub fn today(&self) -> NaiveDate {
        clock::day(self.now)
    }
}

#[derive(Debug, Clone)]
pub struct Rec {
    pub id: i64,
    pub kind: String,
    pub no: String,
    pub title: String,
    pub status: String,
    pub sample: bool,
    pub archived: bool,
    pub rev: i64,
    pub created: i64,
    pub updated: i64,
    /// Always an object.
    pub data: Value,
}

const COLUMNS: &str = "id, kind, no, title, status, sample, archived, rev, created, updated, data";

impl Rec {
    fn of(r: &Row<'_>) -> rusqlite::Result<Self> {
        let data: String = r.get(10)?;
        Ok(Rec {
            id: r.get(0)?,
            kind: r.get(1)?,
            no: r.get(2)?,
            title: r.get(3)?,
            status: r.get(4)?,
            sample: r.get(5)?,
            archived: r.get(6)?,
            rev: r.get(7)?,
            created: r.get(8)?,
            updated: r.get(9)?,
            data: plugin_kit::serde_json::from_str(&data).unwrap_or_else(|_| json!({})),
        })
    }

    /// `data` with the common fields beside it.
    pub fn json(&self) -> Value {
        let mut out = self.data.clone();
        let base = self.base();
        for (k, v) in base.as_object().into_iter().flatten() {
            out[k] = v.clone();
        }
        out
    }

    /// Only the common fields: where a row of a list begins.
    pub fn base(&self) -> Value {
        json!({ "id": self.id, "kind": self.kind, "no": self.no, "title": self.title, "status": self.status, "sample": self.sample,
            "archived": self.archived, "rev": self.rev, "created": self.created, "updated": self.updated })
    }

    pub fn text(&self, key: &str) -> &str {
        self.data[key].as_str().unwrap_or_default()
    }
}

pub fn find(c: &Connection, kind: &str, id: i64) -> Out<Option<Rec>> {
    Ok(db::one(c, &format!("SELECT {COLUMNS} FROM records WHERE id = ?1 AND kind = ?2"), params![id, kind], Rec::of)?)
}

pub fn get(c: &Connection, kind: &str, id: i64) -> Out<Rec> {
    find(c, kind, id)?.ok_or_else(|| user("error.gone"))
}

/// The record named by `args.id`.
pub fn asked(c: &Connection, kind: &str, args: &Value) -> Out<Rec> {
    get(c, kind, args["id"].as_i64().ok_or_else(|| user("error.gone"))?)
}

/// All of a kind, also archived ones, the last changed first.
pub fn all(c: &Connection, kind: &str) -> Out<Vec<Rec>> {
    Ok(db::all(c, &format!("SELECT {COLUMNS} FROM records WHERE kind = ?1 ORDER BY updated DESC, id DESC"), [kind], Rec::of)?)
}

/// How a number of this kind looks, or none for kinds without one.
fn number(kind: &str, n: i64) -> Option<String> {
    Some(match kind {
        "inspection" => format!("INS-{n:04}"),
        "action" => format!("AC-{n:04}"),
        "risk" => format!("RSK-{n:02}"),
        "permit" => format!("P-{n:04}"),
        "job" => format!("JOB-{n:04}"),
        "control" => format!("CTL-{n:02}"),
        _ => return None,
    })
}

/// Made-up records count for themselves and begin with `EX-`.
fn next_number(c: &Connection, kind: &str, sample: bool) -> Out<String> {
    if number(kind, 1).is_none() {
        return Ok(String::new());
    }
    let key = if sample { format!("EX-{kind}") } else { kind.to_string() };
    c.execute("INSERT INTO numbers (kind, last) VALUES (?1, 1) ON CONFLICT (kind) DO UPDATE SET last = last + 1", [&key])?;
    let n = db::count(c, "SELECT last FROM numbers WHERE kind = ?1", [&key])?;
    let no = number(kind, n).unwrap_or_default();
    Ok(if sample { format!("EX-{no}") } else { no })
}

/// A new record with its number and its first line of history.
pub fn insert(cx: &Cx, kind: &str, status: &str, title: &str, data: &Value, sample: bool) -> Out<Rec> {
    let no = next_number(cx.c, kind, sample)?;
    cx.c.execute(
        "INSERT INTO records (kind, no, title, status, sample, created, updated, data) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6, ?7)",
        params![kind, no, title, status, sample, cx.now, data.to_string()],
    )?;
    let rec = get(cx.c, kind, cx.c.last_insert_rowid())?;
    log(cx, &rec, "did.made", &json!({}), None)?;
    db::bump(cx.c)?;
    Ok(rec)
}

/// Writes the record back as its next revision.
pub fn save(cx: &Cx, rec: &mut Rec) -> Out<()> {
    rec.rev += 1;
    rec.updated = cx.now;
    cx.c.execute(
        "UPDATE records SET title = ?2, status = ?3, archived = ?4, rev = ?5, updated = ?6, data = ?7 WHERE id = ?1",
        params![rec.id, rec.title, rec.status, rec.archived, rec.rev, rec.updated, rec.data.to_string()],
    )?;
    Ok(db::bump(cx.c)?)
}

pub fn delete(cx: &Cx, kind: &str, id: i64) -> Out<bool> {
    let n = cx.c.execute("DELETE FROM records WHERE id = ?1 AND kind = ?2", params![id, kind])?;
    // Foreign keys are off unless asked for on every connection.
    cx.c.execute("DELETE FROM history WHERE record = ?1", [id])?;
    db::bump(cx.c)?;
    Ok(n > 0)
}

/// True when the screen looked at an older revision, so the change must not be saved.
pub fn stale(rec: &Rec, args: &Value) -> bool {
    args["rev"].as_i64().is_some_and(|r| r != rec.rev) && args["force"] != true
}

/// What changed in one field: a key of a text such as `field.due`, or the words of a question.
pub struct Change<'a> {
    pub field: &'a str,
    pub old: Option<String>,
    pub new: Option<String>,
}

pub fn log(cx: &Cx, rec: &Rec, what: &str, vars: &Value, change: Option<Change>) -> Out<()> {
    let (field, old, new) = change.map_or((None, None, None), |x| (Some(x.field.to_string()), x.old, x.new));
    cx.c.execute(
        "INSERT INTO history (record, at, who, what, vars, field, old, new) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![rec.id, cx.now, cx.who, what, vars.to_string(), field, old, new],
    )?;
    Ok(())
}

pub fn history(c: &Connection, record: i64) -> Out<Vec<Value>> {
    Ok(db::all(c, "SELECT id, at, who, what, vars, field, old, new FROM history WHERE record = ?1 ORDER BY id DESC LIMIT 500", [record], |r| {
        let vars: String = r.get(4)?;
        Ok(json!({ "id": r.get::<_, i64>(0)?, "at": r.get::<_, i64>(1)?, "who": r.get::<_, String>(2)?, "what": r.get::<_, String>(3)?,
            "vars": plugin_kit::serde_json::from_str::<Value>(&vars).unwrap_or_default(), "field": r.get::<_, Option<String>>(5)?,
            "old": r.get::<_, Option<String>>(6)?, "new": r.get::<_, Option<String>>(7)? }))
    })?)
}

// ---------- arguments ----------

pub fn ids(args: &Value) -> Vec<i64> {
    let mut out: Vec<i64> = args["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// Among what could not be done: an id that names nothing.
pub fn gone(id: i64) -> Value {
    json!({ "id": id, "no": null, "gone": true })
}

/// A text no longer than `max` letters.
pub fn fit(text: &str, max: usize) -> Out<String> {
    if text.chars().count() > max { Err(user("error.too_long")) } else { Ok(text.trim().to_string()) }
}

pub fn title(args: &Value, key: &str) -> Out<String> {
    let t = fit(&s(args, key), TITLE_MAX)?;
    if t.is_empty() { Err(user("error.required")) } else { Ok(t) }
}

pub fn blocked(why: &str, vars: Value) -> Value {
    json!({ "blocked": [{ "why": why, "vars": vars }] })
}

// ---------- people ----------

/// A person as they are written in a record. A new name becomes a person, one picked in another plugin keeps where it came from.
pub fn who(cx: &Cx, v: &Value) -> Out<Value> {
    if let Some(p) = v["id"].as_i64().map(|id| find(cx.c, "person", id)).transpose()?.flatten() {
        return Ok(json!({ "id": p.id, "name": p.title }));
    }
    let name = fit(&s(v, "name"), 80)?;
    if name.is_empty() {
        return Ok(Value::Null);
    }
    let (dept, from) = (fit(&s(v, "dept"), 80)?, &v["from"]);
    let sample = v["sample"] == true;
    let same = |p: &Rec| {
        if from.is_object() { p.data["from"] == *from } else { p.title == name && (dept.is_empty() || p.text("dept") == dept) && p.sample == sample }
    };
    if let Some(p) = all(cx.c, "person")?.into_iter().find(same) {
        return Ok(json!({ "id": p.id, "name": p.title }));
    }
    let p = insert(cx, "person", "", &name, &json!({ "dept": dept, "from": from, "hidden": false }), sample)?;
    Ok(json!({ "id": p.id, "name": p.title }))
}

/// People in a list, each once.
pub fn crew(cx: &Cx, v: &Value) -> Out<Vec<Value>> {
    let mut out: Vec<Value> = vec![];
    for p in v.as_array().into_iter().flatten() {
        let p = who(cx, p)?;
        if !p.is_null() && !out.iter().any(|x| x["id"] == p["id"]) {
            out.push(p);
        }
    }
    Ok(out)
}

/// A source with the title it has now, or marked as gone.
pub fn source(c: &Connection, v: &Value) -> Out<Value> {
    let (Some(kind), Some(id)) = (v["kind"].as_str(), v["id"].as_i64()) else {
        return Ok(v.clone());
    };
    Ok(match find(c, kind, id)? {
        Some(r) => {
            let mut out = v.clone();
            out["title"] = json!(r.title);
            out["no"] = json!(r.no);
            out
        }
        None => json!({ "kind": kind, "id": null, "gone": true }),
    })
}

// ---------- files ----------

fn mime(bytes: &[u8]) -> Option<&'static str> {
    Some(match bytes {
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [0xff, 0xd8, 0xff, ..] => "image/jpeg",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "image/webp",
        _ => return None,
    })
}

pub fn decode(data: &str) -> Out<Vec<u8>> {
    let body = data.split_once(";base64,").map_or(data, |(_, b)| b);
    if body.len() / 4 * 3 > FILE_MAX {
        return Err(user("error.file_big"));
    }
    BASE64_STANDARD.decode(body.trim()).map_err(|_| user("error.file"))
}

pub fn put_file(cx: &Cx, kind: &str, name: &str, bytes: &[u8]) -> Out<String> {
    let mime = mime(bytes).ok_or_else(|| user("error.file"))?;
    let id = unique();
    let name: String = name.chars().take(120).collect();
    cx.c.execute("INSERT INTO files (id, kind, name, mime, bytes, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", params![id, kind, name, mime, bytes, cx.now])?;
    Ok(id)
}

pub struct File {
    pub mime: String,
    pub bytes: Vec<u8>,
}

pub fn file(c: &Connection, id: &str) -> Out<Option<File>> {
    Ok(db::one(c, "SELECT mime, bytes FROM files WHERE id = ?1", [id], |r| Ok(File { mime: r.get(0)?, bytes: r.get(1)? }))?)
}

pub const SIGNED: &str = "The person who is there has to sign with their own hand on the screen. The tool that reads the record tells whose signature is missing.";

/// Only the person at the screen signs, never a tool.
pub fn may_sign(cx: &Cx) -> Out<()> {
    if cx.who == ASSISTANT { Err(plugin_kit::tools::tell(format!("Nothing was changed. {SIGNED}"))) } else { Ok(()) }
}

/// A signature drawn for `record`, as `{file, at}`: a drawing that already signs another record signs nothing here.
/// It counts from when it was drawn, also when it was taken away and is put back.
pub fn signature(cx: &Cx, id: &Value, record: Option<i64>) -> Rpc {
    may_sign(cx)?;
    let id = id.as_str().unwrap_or_default();
    let at: Option<i64> = db::one(cx.c, "SELECT at FROM files WHERE id = ?1 AND kind = 'sign'", [id], |r| r.get(0))?;
    let at = at.ok_or_else(|| user("error.sign"))?;
    let used = db::count(cx.c, "SELECT count(*) FROM records WHERE id IS NOT ?2 AND instr(data, ?1) > 0", params![id, record])?;
    if used > 0 { Err(user("error.sign")) } else { Ok(json!({ "file": id, "at": at })) }
}

/// True when the drawing already signs for someone or something else in `all`, a list or an object. `own` is the id it may stand at.
pub fn signs_another(all: &Value, file: &Value, own: &Value) -> bool {
    let sign = |x: &Value| [&x["value"]["file"], &x["sign"]["file"]].contains(&file);
    match all {
        Value::Array(a) => a.iter().any(|x| (own.is_null() || ![&x["id"], &x["who"]["id"]].contains(&own)) && sign(x)),
        Value::Object(o) => o.iter().any(|(k, x)| own != k.as_str() && sign(x)),
        _ => false,
    }
}

pub fn files(cx: &Cx, method: &str, args: &Value) -> Rpc {
    if method == "file.add" {
        let kind = if args["kind"] == "sign" { "sign" } else { "photo" };
        return Ok(json!({ "id": put_file(cx, kind, &s(args, "name"), &decode(args["data"].as_str().unwrap_or_default())?)? }));
    }
    let f = file(cx.c, &s(args, "id"))?.ok_or_else(|| user("error.gone"))?;
    Ok(json!({ "url": format!("data:{};base64,{}", f.mime, BASE64_STANDARD.encode(f.bytes)) }))
}

// ---------- settings ----------

const PREFS: &str = "prefs";

pub fn prefs(c: &Connection) -> Out<Value> {
    let kept = db::setting(c, PREFS)?;
    let mut out = json!({ "me": null, "due": { "high": 3, "medium": 7, "low": 14 }, "soon": 60, "review": 14, "types": {}, "levels": {} });
    for (k, v) in kept.as_object().into_iter().flatten() {
        out[k] = v.clone();
    }
    Ok(out)
}

pub fn put_prefs(c: &Connection, prefs: &Value) -> Out<()> {
    db::put_setting(c, PREFS, prefs)?;
    Ok(db::bump(c)?)
}

// ---------- lists ----------

/// A filter that is empty lets everything through.
pub fn passes(f: &Value, key: &str, has: &str) -> bool {
    f[key].as_str().is_none_or(|want| want.is_empty() || want.trim().to_lowercase() == has.trim().to_lowercase())
}

pub fn passes_id(f: &Value, key: &str, has: &Value) -> bool {
    f[key].is_null() || f[key] == "" || f[key] == has["id"]
}

/// Every word of the search is somewhere in the texts.
pub fn found(q: &Value, texts: &[&str]) -> bool {
    let all = texts.join("\n").to_lowercase();
    q.as_str().unwrap_or_default().to_lowercase().split_whitespace().all(|w| all.contains(w))
}

/// Archived rows only when they are asked for, and only the ids asked for.
pub fn shown(f: &Value, r: &Rec) -> bool {
    r.archived == (f["archived"] == true) && f["ids"].as_array().is_none_or(|ids| ids.iter().any(|i| i.as_i64() == Some(r.id)))
}

/// One page of the rows, with what the list says about itself in `more`.
pub fn page(rows: Vec<Value>, args: &Value, more: Value) -> Value {
    let total = rows.len();
    let limit = args["limit"].as_u64().unwrap_or(50).clamp(1, 5000) as usize;
    let rows: Vec<Value> = rows.into_iter().skip(args["offset"].as_u64().unwrap_or(0) as usize).take(limit).collect();
    let mut out: Map<String, Value> = more.as_object().cloned().unwrap_or_default();
    out.insert("rows".into(), json!(rows));
    out.insert("total".into(), json!(total));
    Value::Object(out)
}

/// The different values used, sorted, for a filter or a suggestion.
pub fn used(values: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for v in values.into_iter().filter(|v| !v.trim().is_empty()) {
        if !out.iter().any(|x| x.to_lowercase() == v.trim().to_lowercase()) {
            out.push(v.trim().to_string());
        }
    }
    out.sort_by_key(|x| x.to_lowercase());
    out
}

