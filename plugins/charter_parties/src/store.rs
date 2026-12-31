//! Rows of the plugin's tables, and one shared reading of all charters that is kept until something changes.
use crate::hire::Rules;
use crate::num;
use plugin_kit::rpc::{Out, lock, user};
use plugin_kit::rusqlite::{self, Connection, Row, params};
use plugin_kit::serde_json::{Map, Value, from_str, json};
use plugin_kit::{App, db, now_ms};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex};

pub const MOST_CONTRACTS: i64 = 5_000;
const MOST_LOG: i64 = 2_000;
const LOG_TEXT: usize = 2_000;

#[derive(Debug, Clone)]
pub struct Rec {
    pub id: i64,
    pub v: i64,
    pub kind: String,
    pub side: String,
    pub no: String,
    pub status: String,
    pub template: Option<String>,
    pub coa: Option<i64>,
    pub seq: Option<i64>,
    pub firm: bool,
    pub sample: bool,
    pub doc: Value,
    pub laycan_ok: Option<String>,
}

/// An installment that was handled.
#[derive(Debug, Clone)]
pub struct Mark {
    pub contract: i64,
    pub n: i64,
    pub state: String,
    pub kept: Value,
    pub carried: i128,
    pub at: i64,
}

#[derive(Debug, Clone)]
pub struct Cut {
    pub id: i64,
    pub contract: i64,
    pub n: i64,
    pub kind: String,
    pub amount: String,
    pub why: String,
    pub carries: Option<String>,
}

impl Cut {
    pub fn json(&self, digits: u32) -> Value {
        json!({ "id": self.id, "kind": self.kind, "amount": num::money(num::minor(&self.amount, digits).unwrap_or(0), digits), "why": self.why, "carried": self.carries.is_some() })
    }
}

const REC: &str = "SELECT id, v, kind, side, no, status, template, coa, seq, firm, sample, doc, laycan_ok FROM contracts";

fn rec(r: &Row) -> rusqlite::Result<Rec> {
    Ok(Rec {
        id: r.get(0)?,
        v: r.get(1)?,
        kind: r.get(2)?,
        side: r.get(3)?,
        no: r.get(4)?,
        status: r.get(5)?,
        template: r.get(6)?,
        coa: r.get(7)?,
        seq: r.get(8)?,
        firm: r.get(9)?,
        sample: r.get(10)?,
        doc: from_str(&r.get::<_, String>(11)?).unwrap_or_default(),
        laycan_ok: r.get(12)?,
    })
}

fn mark(r: &Row) -> rusqlite::Result<Mark> {
    Ok(Mark { contract: r.get(0)?, n: r.get(1)?, state: r.get(2)?, kept: from_str(&r.get::<_, String>(3)?).unwrap_or_default(), carried: r.get::<_, i64>(4)?.into(), at: r.get(5)? })
}

fn cut(r: &Row) -> rusqlite::Result<Cut> {
    Ok(Cut { id: r.get(0)?, contract: r.get(1)?, n: r.get(2)?, kind: r.get(3)?, amount: r.get(4)?, why: r.get(5)?, carries: r.get(6)? })
}

pub fn get(c: &Connection, id: i64) -> Out<Option<Rec>> {
    Ok(db::one(c, &format!("{REC} WHERE id = ?1"), [id], rec)?)
}

/// A charter that must be there.
pub fn need(c: &Connection, id: i64) -> Out<Rec> {
    get(c, id)?.ok_or_else(|| user("error.gone"))
}

/// One that can still be changed.
pub fn alive(c: &Connection, id: i64) -> Out<Rec> {
    let r = need(c, id)?;
    if r.dead() { Err(user("error.cancelled")) } else { Ok(r) }
}

impl Rec {
    pub fn dead(&self) -> bool {
        matches!(self.status.as_str(), "cancelled" | "withdrawn")
    }

    /// Terms that both sides agreed on stay as they are.
    pub fn locked(&self) -> bool {
        self.template.is_none() && locked(&self.kind, &self.status)
    }
}

pub fn locked(kind: &str, status: &str) -> bool {
    match kind {
        "voyage" => crate::cargo::settled(status),
        "coa" => matches!(status, "confirmed" | "closed"),
        _ => false,
    }
}

pub fn liftings(c: &Connection, coa: i64) -> Out<Vec<Rec>> {
    Ok(db::all(c, &format!("{REC} WHERE coa = ?1 AND template IS NULL ORDER BY seq, id"), [coa], rec)?)
}

pub fn marks(c: &Connection, id: i64) -> Out<Vec<Mark>> {
    Ok(db::all(c, "SELECT contract, n, state, kept, carried, at FROM turns WHERE contract = ?1 ORDER BY n", [id], mark)?)
}

pub fn cuts(c: &Connection, id: i64) -> Out<Vec<Cut>> {
    Ok(db::all(c, "SELECT id, contract, n, kind, amount, why, carries FROM cuts WHERE contract = ?1 ORDER BY id", [id], cut)?)
}

// ---------- settings ----------
/// The plugin's own settings, each with its first value.
pub fn settings(c: &Connection) -> Out<Value> {
    let kept = db::setting(c, "own")?;
    let mut all = json!({ "notify": true, "hire_days": 3, "notice_days": 1, "option_days": 30, "end_days": 7, "currency": "USD", "cycle": "15", "laycan_days": 10, "whole_month": true, "clock": "gmt" });
    for (k, v) in kept.as_object().into_iter().flatten() {
        if all.get(k).is_some() {
            all[k] = v.clone();
        }
    }
    Ok(all)
}

/// Takes the values that fit and gives the names of the others.
pub fn save_settings(c: &Connection, set: &Value) -> Out<Vec<String>> {
    let mut all = settings(c)?;
    let mut refused = vec![];
    for (k, v) in set.as_object().into_iter().flatten() {
        let number = v.as_i64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()));
        let word = v.as_str().map(str::trim).unwrap_or_default();
        let fits = match k.as_str() {
            "notify" | "whole_month" => v.as_bool().map(Value::from),
            "hire_days" | "notice_days" | "option_days" | "end_days" => number.filter(|n| (0..=365).contains(n)).map(Value::from),
            "laycan_days" => number.filter(|n| (1..=365).contains(n)).map(Value::from),
            "currency" => Some(word.to_ascii_uppercase()).filter(|w| w.len() == 3 && w.bytes().all(|b| b.is_ascii_uppercase())).map(Value::from),
            "cycle" if word == "month" => Some(json!("month")),
            "cycle" => number.filter(|n| (1..=365).contains(n)).map(|n| json!(n.to_string())),
            "clock" => ["gmt", "local"].contains(&word).then(|| json!(word)),
            _ => None,
        };
        match fits {
            Some(v) => all[k] = v,
            None => refused.push(k.clone()),
        }
    }
    db::put_setting(c, "own", &all)?;
    db::bump(c)?;
    Ok(refused)
}

pub fn rules(settings: &Value) -> Rules {
    Rules { whole_month: settings["whole_month"] != false, soon: settings["hire_days"].as_i64().unwrap_or(3) }
}

// ---------- everything at once ----------
/// All charters as of one state of the storage.
pub struct All {
    pub rev: i64,
    pub settings: Value,
    pub recs: Vec<Rec>,
    pub marks: HashMap<i64, Vec<Mark>>,
    pub cuts: HashMap<i64, Vec<Cut>>,
    pub tasks: Vec<crate::tasks::Task>,
    at: HashMap<i64, usize>,
}

impl All {
    pub fn get(&self, id: i64) -> Option<&Rec> {
        self.at.get(&id).and_then(|i| self.recs.get(*i))
    }

    /// Charters without the templates.
    pub fn charters(&self) -> impl Iterator<Item = &Rec> {
        self.recs.iter().filter(|r| r.template.is_none())
    }

    pub fn marks(&self, id: i64) -> &[Mark] {
        self.marks.get(&id).map_or(&[], Vec::as_slice)
    }

    pub fn cuts(&self, id: i64) -> &[Cut] {
        self.cuts.get(&id).map_or(&[], Vec::as_slice)
    }
}

static KEPT: LazyLock<Mutex<HashMap<PathBuf, Arc<All>>>> = LazyLock::new(Mutex::default);

/// Everything, read again only when the counter of changes moved. The screen asks every few seconds and mostly nothing did.
pub fn all(app: &App) -> Out<Arc<All>> {
    let mut c = app.db()?;
    let path = app.env().db;
    let found = |rev: i64| lock(&KEPT).get(&path).filter(|a| a.rev == rev).cloned();
    if let Some(a) = found(db::rev(&c)?) {
        return Ok(a);
    }
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Deferred)?;
    let rev = db::rev(&tx)?;
    let recs = db::all(&tx, &format!("{REC} ORDER BY id"), [], rec)?;
    let mut a = All { rev, settings: settings(&tx)?, at: recs.iter().enumerate().map(|(i, r)| (r.id, i)).collect(), recs, marks: HashMap::new(), cuts: HashMap::new(), tasks: crate::tasks::all(&tx)? };
    for m in db::all(&tx, "SELECT contract, n, state, kept, carried, at FROM turns ORDER BY contract, n", [], mark)? {
        a.marks.entry(m.contract).or_default().push(m);
    }
    for x in db::all(&tx, "SELECT id, contract, n, kind, amount, why, carries FROM cuts ORDER BY id", [], cut)? {
        a.cuts.entry(x.contract).or_default().push(x);
    }
    let a = Arc::new(a);
    lock(&KEPT).insert(path, a.clone());
    Ok(a)
}

// ---------- writing ----------
/// A new row; the terms went through `doc::whole`.
pub struct New<'a> {
    pub kind: &'a str,
    pub side: &'a str,
    pub no: &'a str,
    pub status: &'a str,
    pub template: Option<&'a str>,
    pub coa: Option<(i64, i64)>,
    pub firm: bool,
    pub sample: bool,
    pub doc: &'a Value,
}

pub fn insert(c: &Connection, n: &New) -> Out<i64> {
    if db::count(c, "SELECT count(*) FROM contracts", [])? >= MOST_CONTRACTS {
        return Err(user("error.limit_contracts"));
    }
    let now = now_ms();
    c.prepare_cached("INSERT INTO contracts (kind, side, no, status, template, coa, seq, firm, sample, vessel, party, doc, at, changed) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?13)")?.execute(params![
        n.kind,
        n.side,
        n.no,
        n.status,
        n.template,
        n.coa.map(|x| x.0),
        n.coa.map(|x| x.1),
        n.firm,
        n.sample,
        n.doc["vessel"].as_str().unwrap_or_default(),
        n.doc["party"].as_str().unwrap_or_default(),
        n.doc.to_string(),
        now
    ])?;
    let id = c.last_insert_rowid();
    if !n.no.is_empty() {
        c.prepare_cached("INSERT INTO numbers (no, contract) VALUES (?1, ?2) ON CONFLICT (no) DO UPDATE SET contract = excluded.contract")?.execute(params![n.no, id])?;
    }
    Ok(id)
}

/// Writes what of a charter can change, one version further.
pub fn update(c: &Connection, r: &Rec) -> Out<()> {
    c.prepare_cached("UPDATE contracts SET v = v + 1, no = ?2, status = ?3, template = ?4, coa = ?5, seq = ?6, firm = ?7, vessel = ?8, party = ?9, doc = ?10, laycan_ok = ?11, changed = ?12, side = ?13 WHERE id = ?1")?.execute(params![
        r.id,
        r.no,
        r.status,
        r.template,
        r.coa,
        r.seq,
        r.firm,
        r.doc["vessel"].as_str().unwrap_or_default(),
        r.doc["party"].as_str().unwrap_or_default(),
        r.doc.to_string(),
        r.laycan_ok,
        now_ms(),
        r.side
    ])?;
    db::bump(c)?;
    Ok(())
}

/// Whether a number can be given to `id`: it never belonged to another charter.
pub fn number_free(c: &Connection, no: &str, id: Option<i64>) -> Out<bool> {
    let owner: Option<Option<i64>> = db::one(c, "SELECT contract FROM numbers WHERE no = ?1", [no], |r| r.get(0))?;
    Ok(owner.is_none_or(|o| o.is_some() && o == id))
}

pub fn take_number(c: &Connection, no: &str, id: i64) -> Out<()> {
    c.execute("INSERT INTO numbers (no, contract) VALUES (?1, ?2) ON CONFLICT (no) DO UPDATE SET contract = excluded.contract", params![no, id])?;
    Ok(())
}

/// The next number of a kind of charter, such as `CGO-0001`.
pub fn next_number(c: &Connection, kind: &str, side: &str, vessel: &str) -> Out<String> {
    let letter = if side == "in" { "I" } else { "O" };
    let head = match kind {
        "tc" => {
            let name: String = plain_ship(vessel).chars().filter(|c| c.is_alphanumeric()).take(4).collect();
            format!("{}-{letter}", if name.is_empty() { "TC".to_string() } else { name.to_uppercase() })
        }
        "voyage" if side == "in" => "VCI-".into(),
        "voyage" => "CGO-".into(),
        _ => format!("COA-{letter}"),
    };
    // Only what follows the head counts, so `HARU-I0001-2` a person wrote does not stop the counting.
    let used = db::all(c, "SELECT no FROM numbers WHERE substr(no, 1, length(?1)) = ?1 COLLATE NOCASE", [&head], |r| r.get::<_, String>(0))?;
    let top = used.iter().filter_map(|no| no.get(head.len()..)?.parse::<u32>().ok()).filter(|n| *n < 1_000_000).max().unwrap_or(0);
    Ok(format!("{head}{:04}", top + 1))
}

/// A ship without the `MV` before its name.
pub fn plain_ship(name: &str) -> &str {
    let name = name.trim();
    ["M/V", "M.V.", "MV", "M/T", "MT"]
        .iter()
        .find_map(|p| name.get(..p.len()).filter(|h| h.eq_ignore_ascii_case(p)).and(name.get(p.len()..)).filter(|rest| rest.starts_with([' ', '.'])))
        .map_or(name, |rest| rest.trim_start_matches(['.', ' ']))
}

/// The same ship, however it is written.
pub fn ship_key(name: &str) -> String {
    plain_ship(name).split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// The next number of a lifting, such as `COA-O0001-03`.
pub fn lifting_number(c: &Connection, coa: &str, seq: i64) -> Out<String> {
    let mut no = format!("{coa}-{seq:02}");
    let mut n = seq;
    while !number_free(c, &no, None)? {
        n += 1;
        no = format!("{coa}-{seq:02}-{}", n - seq + 1);
    }
    Ok(no)
}

// ---------- the record of changes ----------
/// A value as a line of the record.
pub fn said(v: &Value) -> String {
    let text = match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Object(o) => shown(o),
        other => other.to_string(),
    };
    text.chars().take(LOG_TEXT).collect()
}

fn shown(o: &Map<String, Value>) -> String {
    o.iter().filter(|(k, v)| *k != "id" && !v.is_null() && *v != "" && !v.is_boolean() && !v.is_object() && !v.is_array()).map(|(_, v)| said(v)).collect::<Vec<_>>().join(" ")
}

pub fn note(c: &Connection, id: i64, who: &str, what: &str, was: &str, now: &str) -> Out<()> {
    c.prepare_cached("INSERT INTO log (contract, at, who, what, was, now) VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?.execute(params![id, now_ms(), who, what, was, now])?;
    Ok(())
}

pub fn trim_log(c: &Connection, id: i64) -> Out<()> {
    c.prepare_cached("DELETE FROM log WHERE contract = ?1 AND id <= (SELECT id FROM log WHERE contract = ?1 ORDER BY id DESC LIMIT 1 OFFSET ?2)")?.execute(params![id, MOST_LOG])?;
    Ok(())
}

pub fn log(c: &Connection, id: i64, before: Option<i64>, most: usize) -> Out<(Vec<Value>, bool)> {
    let mut rows = db::all(
        c,
        "SELECT id, at, who, what, was, now FROM log WHERE contract = ?1 AND id < ?2 ORDER BY id DESC LIMIT ?3",
        params![id, before.unwrap_or(i64::MAX), most as i64 + 1],
        |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "at": r.get::<_, i64>(1)?, "who": r.get::<_, String>(2)?, "what": r.get::<_, String>(3)?, "was": r.get::<_, String>(4)?, "now": r.get::<_, String>(5)? })),
    )?;
    let more = rows.len() > most;
    rows.truncate(most);
    Ok((rows, more))
}

/// Removes charters with all that belongs to them. Their numbers stay taken.
pub fn delete(c: &Connection, ids: &[i64]) -> Out<Vec<String>> {
    let mut paths = vec![];
    for id in ids {
        paths.extend(db::all(c, "SELECT path FROM files WHERE contract = ?1 AND path IS NOT NULL", [id], |r| r.get::<_, String>(0))?);
        for table in ["turns", "cuts", "tasks", "files", "log"] {
            c.execute(&format!("DELETE FROM {table} WHERE contract = ?1"), [id])?;
        }
        c.execute("UPDATE contracts SET coa = NULL, seq = NULL WHERE coa = ?1", [id])?;
        c.execute("UPDATE numbers SET contract = NULL WHERE contract = ?1", [id])?;
        c.execute("DELETE FROM contracts WHERE id = ?1", [id])?;
    }
    db::bump(c)?;
    Ok(paths)
}
