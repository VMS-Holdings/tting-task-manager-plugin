//! Contracts, their values, and what was done to them.
use crate::app::Cx;
use crate::db::{all as rows, count, one};
use crate::fields::{self, Field, len, named};
use crate::rpc::{Out, Rpc, s, user};
use crate::{dates, files, filter, jobs, works};
use chrono::NaiveDate;
use serde_json::{Map, Value, json};
use std::cmp::Ordering;
use std::collections::BTreeMap;

const NAME: usize = 120;
pub const BODY: usize = 12_000;

/// `more` holds what a value needs besides itself: `cur` of an amount, `n` and `unit` of a notice.
#[derive(Clone, Debug, PartialEq)]
pub struct Val {
    pub value: String,
    pub more: Value,
    pub by: String,
    pub file: Option<i64>,
    pub quote: String,
    pub doubt: bool,
    pub at: i64,
}

impl Default for Val {
    fn default() -> Self {
        Val { value: String::new(), more: json!({}), by: "me".into(), file: None, quote: String::new(), doubt: false, at: 0 }
    }
}

impl Val {
    fn json(&self) -> Value {
        let mut out = self.more.as_object().cloned().unwrap_or_default();
        let own = json!({ "value": self.value, "by": self.by, "quote": self.quote, "file": self.file, "at": self.at, "doubt": self.doubt });
        out.extend(own.as_object().cloned().unwrap_or_default());
        Value::Object(out)
    }
}

#[derive(Clone, Debug)]
pub struct Contract {
    pub id: i64,
    pub name: String,
    pub folder: i64,
    pub type_: i64,
    pub state: String,
    pub why: String,
    pub ended: bool,
    pub created: i64,
    pub changed: i64,
    pub sample: bool,
    pub vals: BTreeMap<String, Val>,
}

impl Contract {
    pub fn val(&self, key: &str) -> &str {
        self.vals.get(key).map_or("", |v| &v.value)
    }
    pub fn date(&self, key: &str) -> Option<NaiveDate> {
        dates::parse(self.val(key))
    }
}

fn load(x: &Cx, id: Option<i64>) -> Out<Vec<Contract>> {
    let contract = |r: &rusqlite::Row<'_>| {
        Ok(Contract {
            id: r.get(0)?,
            name: r.get(1)?,
            folder: r.get(2)?,
            type_: r.get(3)?,
            state: r.get(4)?,
            why: r.get(5)?,
            ended: r.get(6)?,
            created: r.get(7)?,
            changed: r.get(8)?,
            sample: r.get(9)?,
            vals: BTreeMap::new(),
        })
    };
    let mut out = rows(x.c, "SELECT id, name, folder, type, state, why, ended, created, changed, sample FROM contracts WHERE ?1 IS NULL OR id = ?1 ORDER BY id", [id], contract)?;
    let val = |r: &rusqlite::Row<'_>| {
        let more: String = r.get(3)?;
        let v = Val { value: r.get(2)?, more: serde_json::from_str(&more).unwrap_or_default(), by: r.get(4)?, file: r.get(5)?, quote: r.get(6)?, doubt: r.get(7)?, at: r.get(8)? };
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, v))
    };
    for (contract, key, v) in rows(x.c, "SELECT contract, key, value, more, by, file, quote, doubt, at FROM vals WHERE ?1 IS NULL OR contract = ?1", [id], val)? {
        if let Ok(n) = out.binary_search_by_key(&contract, |c| c.id) {
            out[n].vals.insert(key, v);
        }
    }
    Ok(out)
}

/// Every contract, whatever its state.
pub fn all(x: &Cx) -> Out<Vec<Contract>> {
    load(x, None)
}

pub fn get(x: &Cx, id: i64) -> Out<Contract> {
    load(x, Some(id))?.pop().ok_or_else(|| user("error.gone"))
}

pub fn basic_folder(x: &Cx) -> Out<i64> {
    one(x.c, "SELECT id FROM folders WHERE basic = 1", [], |r| r.get(0))?.ok_or_else(|| user("error.storage"))
}

/// One of the types that came with the plugin, or `etc` when the person deleted it.
pub fn type_by_key(x: &Cx, key: &str) -> Out<i64> {
    one(x.c, "SELECT id FROM types WHERE key IN (?1, 'etc') ORDER BY key = 'etc' LIMIT 1", [key], |r| r.get(0))?.ok_or_else(|| user("error.storage"))
}

pub fn add(x: &Cx, name: &str, folder: i64, type_: i64, state: &str) -> Out<i64> {
    let name = named(name, NAME)?;
    fields::folder(x, folder)?;
    fields::type_name(x, type_)?;
    x.c.execute("INSERT INTO contracts (name, folder, type, state, created, changed) VALUES (?1, ?2, ?3, ?4, ?5, ?5)", (name, folder, type_, state, x.now))?;
    Ok(x.c.last_insert_rowid())
}

/// `text` is what a person reads.
pub fn log(x: &Cx, id: i64, by: &str, text: &str) -> Out<()> {
    x.c.execute("INSERT INTO logs (contract, at, by, what) VALUES (?1, ?2, ?3, ?4)", (id, x.now, by, text))?;
    Ok(())
}

/// A sample that the person or an assistant changed is theirs from then on.
pub fn touch(x: &Cx, id: i64, by: &str) -> Out<()> {
    let own = by == "me" || by == "app";
    x.c.execute("UPDATE contracts SET changed = ?2, sample = CASE WHEN ?3 THEN 0 ELSE sample END WHERE id = ?1", (id, x.now, own))?;
    Ok(())
}

pub fn set_state(x: &Cx, id: i64, state: &str, why: &str) -> Out<()> {
    x.c.execute("UPDATE contracts SET state = ?2, why = ?3, changed = ?4 WHERE id = ?1", (id, state, why, x.now))?;
    if state == "ok" { crate::rules::enter(x, id).map(|_| ()) } else { Ok(()) }
}

/// Checks and keeps one value; an empty one takes the value away. The notice day follows the end, the renewal and its terms.
/// While a contract is read for the first time nothing is noted, and what a person wrote meanwhile stays.
pub fn put(x: &Cx, id: i64, key: &str, v: &Val) -> Out<()> {
    let c = get(x, id)?;
    let busy = c.state == "busy";
    if key == "name" {
        let name = named(&v.value, NAME)?;
        x.c.execute("UPDATE contracts SET name = ?2 WHERE id = ?1", (id, &name))?;
        if !busy && name != c.name {
            log(x, id, &v.by, &x.t("srv1.log.renamed", &[("name", name)]))?;
        }
        return touch(x, id, &v.by);
    }
    let f = fields::get(x, key)?;
    let guess = v.by == "ai" || v.by == "rule";
    if busy && guess && c.vals.get(key).is_some_and(|old| old.by == "me" || old.by == "app") {
        return Ok(());
    }
    let mut value = fields::check(&f, &v.value)?;
    let mut more = json!({});
    if key == "amount" && !value.is_empty() {
        let cur = match v.more["cur"].as_str() {
            Some(cur) if cur.len() == 3 && cur.bytes().all(|b| b.is_ascii_uppercase()) => cur.to_string(),
            Some(_) => return Err(user("error.bad_value")),
            None => crate::settings::currency(x)?,
        };
        more = json!({ "cur": cur });
    }
    if key == "notice"
        && let Some(n) = v.more["n"].as_i64()
    {
        let unit = v.more["unit"].as_str().unwrap_or("m");
        dates::notice(x.today, n, unit).ok_or_else(|| user("error.bad_value"))?;
        more = json!({ "n": n, "unit": unit });
        value = notice_day(&c, &more);
    }
    let day = |k: &str| if k == key { dates::parse(&value) } else { c.date(k) };
    if ["starts", "ends"].contains(&key) && day("starts").zip(day("ends")).is_some_and(|(a, b)| a > b) {
        return Err(user("error.date_order"));
    }
    if value.is_empty() && more["n"].is_null() {
        x.c.execute("DELETE FROM vals WHERE contract = ?1 AND key = ?2", (id, key))?;
    } else {
        // A place in a file counts only while the file is there.
        let file = v.file.filter(|f| count(x.c, "SELECT count(*) FROM files WHERE id = ?1 AND contract = ?2", (f, id)).is_ok_and(|n| n > 0));
        x.c.execute(
            "INSERT INTO vals (contract, key, value, more, by, file, quote, doubt, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9) ON CONFLICT (contract, key)
             DO UPDATE SET value = excluded.value, more = excluded.more, by = excluded.by, file = excluded.file, quote = excluded.quote, doubt = excluded.doubt, at = excluded.at",
            (id, key, &value, more.to_string(), &v.by, file, &v.quote, v.doubt, x.now),
        )?;
    }
    if ["ends", "auto"].contains(&key) {
        let c = get(x, id)?;
        if let Some(n) = c.vals.get("notice").filter(|n| n.more["n"].is_i64()) {
            x.c.execute("UPDATE vals SET value = ?2 WHERE contract = ?1 AND key = 'notice'", (id, notice_day(&c, &n.more)))?;
        }
    }
    if !busy && (value != c.val(key) || c.vals.get(key).is_some_and(|old| old.more != more)) {
        let text = if value.is_empty() { x.t("srv1.log.cleared", &[("field", f.name.clone())]) } else { x.t("srv1.log.changed", &[("field", f.name.clone()), ("value", show(x, &f, &value, &more))]) };
        log(x, id, &v.by, &text)?;
    }
    touch(x, id, &v.by)
}

fn notice_day(c: &Contract, more: &Value) -> String {
    let day = c.date("ends").filter(|_| c.val("auto") == "1").and_then(|e| dates::notice(e, more["n"].as_i64()?, more["unit"].as_str()?));
    day.map(dates::iso).unwrap_or_default()
}

/// A value the way a person reads it.
pub fn show(x: &Cx, f: &Field, value: &str, more: &Value) -> String {
    match f.kind.as_str() {
        "number" => {
            let n = grouped(&x.env.lang, value);
            if f.key == "amount" { format!("{n} {}", more["cur"].as_str().unwrap_or_default()) } else { n }
        }
        "check" => x.t(if value == "1" { "common.yes" } else { "common.no" }, &[]),
        _ => value.chars().take(200).collect(),
    }
}

fn grouped(lang: &str, value: &str) -> String {
    let (group, point) = match lang {
        "es" | "pt-BR" => (".", ","),
        "fr" => ("\u{202f}", ","),
        _ => (",", "."),
    };
    let (sign, value) = value.strip_prefix('-').map_or(("", value), |v| ("-", v));
    let (whole, part) = value.split_once('.').unwrap_or((value, ""));
    let mut out = String::new();
    for (n, c) in whole.chars().enumerate() {
        if n > 0 && (whole.len() - n).is_multiple_of(3) {
            out += group;
        }
        out.push(c);
    }
    if part.is_empty() { format!("{sign}{out}") } else { format!("{sign}{out}{point}{part}") }
}

pub fn status(c: &Contract, today: NaiveDate) -> &'static str {
    if c.ended {
        "ended"
    } else if c.date("ends").is_some_and(|d| d < today) {
        "past"
    } else if c.date("starts").is_some_and(|d| d > today) {
        "ahead"
    } else {
        "on"
    }
}

pub fn no(id: i64) -> String {
    format!("C-{id:03}")
}

/// Work that goes on for one contract.
fn work_on(x: &Cx, c: &Contract) -> Out<Vec<Value>> {
    let import = if c.state == "busy" { one(x.c, "SELECT import FROM import_files WHERE contract = ?1", [c.id], |r| r.get::<_, i64>(0))? } else { None };
    let about = |j: &Value| {
        let (kind, about) = (j["kind"].as_str().unwrap_or_default(), j["ref"].as_i64());
        if kind == "import" { about.is_some() && about == import } else { about == Some(c.id) && ["read.", "fields.", "guides."].iter().any(|k| kind.starts_with(k)) }
    };
    Ok(jobs::running(x.c)?.into_iter().filter(about).collect())
}

/// One contract in a list.
pub fn row(x: &Cx, c: &Contract) -> Value {
    let vals: Map<String, Value> = c.vals.iter().map(|(k, v)| (k.clone(), v.json())).collect();
    let dleft = c.date("ends").filter(|_| !c.ended).map(|d| dates::left(x.today, d));
    let job = work_on(x, c).ok().and_then(|j| j.first().map(|j| j["id"].clone()));
    json!({ "id": c.id, "no": no(c.id), "name": c.name, "folder": c.folder, "type": c.type_, "state": c.state, "why": c.why, "status": status(c, x.today), "dleft": dleft,
        "sample": c.sample, "created": c.created, "changed": c.changed, "job": job, "vals": vals })
}

fn view(x: &Cx, id: i64) -> Rpc {
    let c = get(x, id)?;
    let mut out = row(x, &c);
    let logs = |r: &rusqlite::Row<'_>| Ok(json!({ "at": r.get::<_, i64>(0)?, "by": r.get::<_, String>(1)?, "text": r.get::<_, String>(2)? }));
    let reviews = |r: &rusqlite::Row<'_>| Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "status": r.get::<_, String>(2)? }));
    let shown = files::list(x, id)?;
    out["fields"] = fields::of(x, &c)?.iter().map(Field::json).collect();
    out["has_text"] = json!(shown.iter().any(|f| f["has_text"] == true));
    out["files"] = json!(shown);
    out["logs"] = json!(rows(x.c, "SELECT at, by, what FROM logs WHERE contract = ?1 ORDER BY id DESC LIMIT 200", [id], logs)?);
    out["next_wait"] = json!(next_wait(x, id)?);
    out["wait_n"] = json!(count(x.c, "SELECT count(*) FROM contracts WHERE state = 'wait'", [])?);
    out["work"] = json!(works::waiting_of(x, id)?);
    out["reviews"] = json!(rows(x.c, "SELECT id, name, status FROM reviews WHERE contract = ?1 ORDER BY changed DESC", [id], reviews)?);
    out["jobs"] = json!(work_on(x, &c)?);
    Ok(out)
}

/// The next contract to look at after this one, from the start again after the last.
fn next_wait(x: &Cx, id: i64) -> Out<Option<i64>> {
    Ok(one(x.c, "SELECT id FROM contracts WHERE state = 'wait' AND id <> ?1 ORDER BY id < ?1, id LIMIT 1", [id], |r| r.get(0))?)
}

/// Names that differ only in spaces and capitals are one party.
pub fn party_key(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// Amounts in hundredths, so that sums stay exact.
pub fn cents(value: &str) -> Option<i128> {
    let (sign, value) = value.strip_prefix('-').map_or((1, value), |v| (-1, v));
    let (whole, part) = value.split_once('.').unwrap_or((value, ""));
    let part: String = part.chars().chain("00".chars()).take(2).collect();
    Some(sign * (whole.parse::<i128>().ok()? * 100 + part.parse::<i128>().ok()?))
}

pub fn from_cents(n: i128) -> String {
    let text = format!("{}.{:02}", n / 100, n % 100);
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

// ---------- the list ----------
#[derive(PartialEq, PartialOrd)]
enum Rank {
    Number(f64),
    Words(String),
}

struct Order {
    key: String,
    down: bool,
    field: Option<Field>,
    /// Folders by name, types and choices by their own order.
    places: Vec<(String, f64)>,
}

fn order(x: &Cx, a: &Value) -> Out<Vec<Order>> {
    let known = fields::all(x)?;
    let make = |o: &Value| -> Out<Order> {
        let key = s(o, "key");
        let field = known.iter().find(|f| f.key == key).cloned();
        let ids = |list: Vec<Value>| list.iter().enumerate().map(|(n, v)| (v["id"].to_string(), n as f64)).collect();
        let places = match key.as_str() {
            "type" => ids(fields::types(x)?),
            "folder" => {
                let mut list = fields::folders(x)?;
                list.sort_by_key(|f| s(f, "name").to_lowercase());
                ids(list)
            }
            "status" => ["on", "ahead", "past", "ended"].iter().enumerate().map(|(n, k)| (k.to_string(), n as f64)).collect(),
            _ => field.iter().flat_map(|f| &f.options).enumerate().map(|(n, o)| (o.clone(), n as f64)).collect(),
        };
        Ok(Order { down: o["dir"] == "down", key, field, places })
    };
    a["sort"].as_array().into_iter().flatten().map(make).collect()
}

fn rank(x: &Cx, o: &Order, c: &Contract) -> Option<Rank> {
    let place = |v: &str| o.places.iter().find(|p| p.0 == v).map(|p| Rank::Number(p.1));
    match o.key.as_str() {
        "name" => Some(Rank::Words(c.name.to_lowercase())),
        "no" => Some(Rank::Number(c.id as f64)),
        "created" => Some(Rank::Number(c.created as f64)),
        "folder" => place(&c.folder.to_string()),
        "type" => place(&c.type_.to_string()),
        "status" => place(status(c, x.today)),
        key => {
            let v = Some(c.val(key)).filter(|v| !v.is_empty())?;
            match o.field.as_ref()?.kind.as_str() {
                "number" => v.parse().ok().map(Rank::Number),
                "choice" => place(v),
                _ => Some(Rank::Words(v.to_lowercase())),
            }
        }
    }
}

fn list(x: &Cx, a: &Value) -> Rpc {
    let wait = a["state"] == "wait";
    let (q, party) = (s(a, "q").to_lowercase(), a["party"].as_str().map(party_key));
    let found = |c: &Contract| {
        (c.state != "ok") == wait
            && party.as_ref().is_none_or(|p| party_key(c.val("party")) == *p)
            && (q.is_empty() || c.name.to_lowercase().contains(&q) || c.val("party").to_lowercase().contains(&q))
            && filter::narrowed(x, a, c)
    };
    let list: Vec<Contract> = all(x)?.into_iter().filter(found).collect();
    let orders = order(x, a)?;
    let mut list: Vec<(Vec<Option<Rank>>, Contract)> = list.into_iter().map(|c| (orders.iter().map(|o| rank(x, o, &c)).collect(), c)).collect();
    list.sort_by(|(a, one), (b, two)| {
        for ((a, b), o) in a.iter().zip(b).zip(&orders) {
            let by = match (a, b) {
                (Some(a), Some(b)) => a.partial_cmp(b).map_or(Ordering::Equal, |by| if o.down { by.reverse() } else { by }),
                // What is empty comes last, whichever way the rest goes.
                _ => a.is_none().cmp(&b.is_none()),
            };
            if by != Ordering::Equal {
                return by;
            }
        }
        (two.created, two.id).cmp(&(one.created, one.id))
    });
    let size = a["size"].as_u64().unwrap_or(20).clamp(1, 100) as usize;
    let pages = list.len().div_ceil(size).max(1);
    let page = (a["page"].as_u64().unwrap_or(1) as usize).clamp(1, pages);
    let rows: Vec<Value> = list.iter().skip((page - 1) * size).take(size).map(|(_, c)| row(x, c)).collect();
    Ok(json!({ "total": list.len(), "page": page, "pages": pages, "rows": rows }))
}

// ---------- changes ----------
fn folder_of(x: &Cx, a: &Value) -> Out<i64> {
    match a["folder"].as_i64() {
        Some(id) => fields::folder(x, id).map(|_| id),
        None => basic_folder(x),
    }
}

fn write(x: &Cx, a: &Value) -> Rpc {
    let (title, body) = (s(a, "title"), s(a, "body"));
    let name = Some(s(a, "name")).filter(|n| !n.is_empty()).unwrap_or_else(|| title.clone());
    let read = body.chars().filter(|c| !c.is_whitespace()).count() >= files::READABLE;
    let after = if a["check"] == true { "wait" } else { "ok" };
    let id = add(x, &name, folder_of(x, a)?, fields::type_in(x, &name)?, if read { "busy" } else { after })?;
    log(x, id, x.by, &x.t("srv1.log.added", &[]))?;
    files::write(x, id, if title.is_empty() { &name } else { &title }, "", &body)?;
    let mut out = json!({ "id": id });
    if read {
        out["job"] = json!(crate::read::start_fill(x, id, after)?);
    }
    Ok(out)
}

fn set(x: &Cx, a: &Value) -> Rpc {
    let (id, key) = (a["id"].as_i64().unwrap_or(0), s(a, "key"));
    let c = get(x, id)?;
    let now = if key == "name" { c.name.as_str() } else { c.val(&key) };
    if a.get("was").is_some_and(|was| was.as_str().unwrap_or_default() != now) {
        return Ok(json!({ "conflict": { "now": now } }));
    }
    let mut more = Map::new();
    for k in ["cur", "n", "unit"] {
        if let Some(v) = a.get(k).filter(|v| !v.is_null()) {
            more.insert(k.into(), v.clone());
        }
    }
    put(x, id, &key, &Val { value: s(a, "value"), more: Value::Object(more), by: x.by.into(), ..Val::default() })?;
    if c.state == "ok" && ["starts", "ends", "auto", "notice"].contains(&key.as_str()) {
        crate::rules::enter(x, id)?;
    }
    Ok(json!({ "contract": view(x, id)? }))
}

fn ids(a: &Value) -> Vec<i64> {
    a["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect()
}

/// `what`: folder, type. Gives what brings everything back.
fn part(x: &Cx, what: &str, ids: &[i64], to: i64) -> Rpc {
    let name = if what == "folder" { fields::folder(x, to)?.0 } else { fields::type_name(x, to)? };
    let mut back = vec![];
    for id in ids {
        let c = get(x, *id)?;
        let was = if what == "folder" { c.folder } else { c.type_ };
        if was != to {
            place(x, what, *id, to, &name)?;
            back.push(json!([id, was, to]));
        }
    }
    Ok(json!({ "back": { "what": what, "rows": back } }))
}

pub fn place(x: &Cx, what: &str, id: i64, to: i64, name: &str) -> Out<()> {
    let column = if what == "folder" { "folder" } else { "type" };
    x.c.execute(&format!("UPDATE contracts SET {column} = ?2, changed = ?3 WHERE id = ?1"), (id, to, x.now))?;
    log(x, id, x.by, &x.t(&format!("srv1.log.{column}"), &[("name", name.to_string())]))
}

/// A contract that was deleted or put elsewhere meanwhile stays as it is.
fn back(x: &Cx, a: &Value) -> Rpc {
    let what = s(&a["back"], "what");
    for r in a["back"]["rows"].as_array().into_iter().flatten() {
        let (Some(id), Some(was), Some(to)) = (r[0].as_i64(), r[1].as_i64(), r[2].as_i64()) else { continue };
        let now = get(x, id).ok().map(|c| if what == "folder" { c.folder } else { c.type_ });
        let name = if what == "folder" { fields::folder(x, was).map(|f| f.0) } else { fields::type_name(x, was) };
        if let (true, Ok(name)) = (now == Some(to), name) {
            place(x, &what, id, was, &name)?;
        }
    }
    Ok(json!({}))
}

fn confirm(x: &Cx, id: i64) -> Rpc {
    let c = get(x, id)?;
    if c.state == "busy" {
        return Err(user("error.busy"));
    }
    if c.state != "ok" {
        set_state(x, id, "ok", "")?;
        log(x, id, x.by, &x.t("srv1.log.confirmed", &[]))?;
    }
    Ok(json!({ "next": next_wait(x, id)?, "work": crate::works::waiting_of(x, id)? }))
}

/// Deletes contracts with their files. Those already gone do not count.
pub fn remove(x: &Cx, ids: &[i64]) -> Out<usize> {
    let mut n = 0;
    for id in ids {
        for path in rows(x.c, "SELECT path FROM files WHERE contract = ?1 AND path <> ''", [id], |r| r.get::<_, String>(0))? {
            files::unlink(x, &path);
        }
        x.c.execute("UPDATE import_files SET contract = NULL WHERE contract = ?1", [id])?;
        n += x.c.execute("DELETE FROM contracts WHERE id = ?1", [id])?;
    }
    Ok(n)
}

pub fn call(x: &Cx, name: &str, a: &Value) -> Rpc {
    let id = a["id"].as_i64().unwrap_or(0);
    let to = a["to"].as_i64().unwrap_or(0);
    match name {
        "contracts.list" => list(x, a),
        "contracts.get" => view(x, id),
        "contracts.add" => {
            let name = s(a, "name");
            let id = add(x, &name, folder_of(x, a)?, fields::type_in(x, &name)?, "ok")?;
            log(x, id, x.by, &x.t("srv1.log.added", &[]))?;
            Ok(json!({ "id": id }))
        }
        "contracts.write" => {
            if len(&s(a, "body")) > BODY { Err(user("error.too_long")) } else { write(x, a) }
        }
        "contracts.set" => set(x, a),
        "contracts.move" => part(x, "folder", &ids(a), to),
        "contracts.type" => part(x, "type", &ids(a), to),
        "contracts.back" => back(x, a),
        "contracts.confirm" => confirm(x, id),
        "contracts.delete" => Ok(json!({ "n": remove(x, &ids(a))? })),
        _ => Err(user("error.failed")),
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::app::App;
    use base64::Engine;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    /// The plugin as it is on the first day.
    pub fn app(lang: &str) -> Arc<App> {
        let app = App::test(lang);
        app.write(|x| crate::settings::first(x).map(|()| Value::Null)).unwrap();
        app
    }

    pub fn wait(done: impl Fn() -> bool) {
        let start = Instant::now();
        while !done() {
            assert!(start.elapsed() < Duration::from_secs(20), "waited too long");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn bad(app: &Arc<App>, name: &str, a: Value) -> String {
        app.call(name, &a).unwrap_err().1
    }

    pub fn put_in(app: &Arc<App>, name: &str, bytes: &[u8]) -> Value {
        let up = app.call("up.start", &json!({ "name": name, "size": bytes.len() })).unwrap()["up"].clone();
        for part in bytes.chunks(1000) {
            app.call("up.part", &json!({ "up": up, "data": base64::engine::general_purpose::STANDARD.encode(part) })).unwrap();
        }
        up
    }

    pub fn made(app: &Arc<App>, name: &str, vals: &[(&str, &str)]) -> i64 {
        let id = app.call("contracts.add", &json!({ "name": name })).unwrap()["id"].as_i64().unwrap();
        for (key, value) in vals {
            app.call("contracts.set", &json!({ "id": id, "key": key, "value": value })).unwrap();
        }
        id
    }

    fn see(app: &Arc<App>, id: i64) -> Value {
        app.call("contracts.get", &json!({ "id": id })).unwrap()
    }

    fn names(v: &Value) -> Vec<String> {
        v["rows"].as_array().unwrap().iter().map(|r| r["name"].as_str().unwrap().into()).collect()
    }

    #[test]
    fn keeps_only_what_a_value_may_be() {
        let a = app("ko");
        let id = made(&a, "계약", &[]);
        let set = |key: &str, value: &str| a.call("contracts.set", &json!({ "id": id, "key": key, "value": value })).map(|v| v["contract"]["vals"][key]["value"].as_str().unwrap_or_default().to_string()).map_err(|e| e.1);
        for (key, value, want) in [
            ("amount", "24,000,000", Ok("24000000")),
            ("amount", "0", Ok("0")),
            ("amount", "1200.50", Ok("1200.5")),
            ("amount", "-1", Err("error.amount_bad")),
            ("amount", "1.234", Err("error.amount_bad")),
            ("amount", "1234567890123456", Err("error.amount_big")),
            ("amount", "1,234,567,890,123,456", Err("error.amount_big")),
            ("amount", "", Ok("")),
            ("party", "  모아디자인 ", Ok("모아디자인")),
            ("auto", "1", Ok("1")),
            ("auto", "yes", Err("error.bad_value")),
            ("signed", "2026-02-30", Err("error.date_bad")),
            ("starts", "2026-05-01", Ok("2026-05-01")),
            ("ends", "2026-04-30", Err("error.date_order")),
            ("ends", "2026-05-01", Ok("2026-05-01")),
            ("starts", "2026-05-02", Err("error.date_order")),
            ("f9", "x", Err("error.gone")),
        ] {
            assert_eq!(set(key, value), want.map(String::from).map_err(String::from), "{key} {value}");
        }
        assert_eq!(set("party", &"가".repeat(121)).unwrap_err(), "error.too_long");
        assert_eq!(set("name", " ").unwrap_err(), "error.name_empty");
        assert_eq!(set("name", &"가".repeat(121)).unwrap_err(), "error.name_long");
        assert_eq!(see(&a, id)["vals"].get("amount"), None);
    }

    #[test]
    fn the_notice_day_follows_the_end() {
        let a = app("ko");
        let id = made(&a, "계약", &[("ends", "2026-12-10")]);
        let set = |v: Value| {
            let mut v = v;
            v["id"] = json!(id);
            a.call("contracts.set", &v).unwrap();
            see(&a, id)["vals"]["notice"].clone()
        };
        let n = set(json!({ "key": "notice", "value": "", "n": 3, "unit": "m" }));
        assert_eq!((&n["value"], &n["n"], &n["unit"]), (&json!(""), &json!(3), &json!("m")));
        assert_eq!(set(json!({ "key": "auto", "value": "1" }))["value"], "2026-09-10");
        assert_eq!(set(json!({ "key": "ends", "value": "2027-05-31" }))["value"], "2027-02-28");
        assert_eq!(set(json!({ "key": "auto", "value": "0" }))["value"], "");
        assert_eq!(set(json!({ "key": "auto", "value": "1" }))["value"], "2027-02-28");
        let n = set(json!({ "key": "notice", "value": "2027-01-15" }));
        assert_eq!((&n["value"], &n["n"]), (&json!("2027-01-15"), &Value::Null));
        assert_eq!(set(json!({ "key": "ends", "value": "2028-03-31" }))["value"], "2027-01-15");
        assert_eq!(set(json!({ "key": "notice", "value": "" })), Value::Null);
        assert_eq!(bad(&a, "contracts.set", json!({ "id": id, "key": "notice", "value": "", "n": 37, "unit": "m" })), "error.bad_value");
        assert_eq!(bad(&a, "contracts.set", json!({ "id": id, "key": "notice", "value": "", "n": 366, "unit": "d" })), "error.bad_value");
    }

    #[test]
    fn two_who_write_the_same_value_are_told() {
        let a = app("ko");
        let id = made(&a, "계약", &[("party", "가온")]);
        let out = a.call("contracts.set", &json!({ "id": id, "key": "party", "value": "나래", "was": "" })).unwrap();
        assert_eq!(out, json!({ "conflict": { "now": "가온" } }));
        // Another field changed meanwhile: that is no conflict.
        a.call("contracts.set", &json!({ "id": id, "key": "signed", "value": "2026-01-01", "was": null })).unwrap();
        let out = a.call("contracts.set", &json!({ "id": id, "key": "party", "value": "나래", "was": "가온" })).unwrap();
        assert_eq!(out["contract"]["vals"]["party"]["value"], "나래");
        let logs = see(&a, id)["logs"].clone();
        assert_eq!(logs[0]["text"], "상대방 값을 바꿨어요: 나래");
        a.call("contracts.delete", &json!({ "ids": [id] })).unwrap();
        assert_eq!(bad(&a, "contracts.set", json!({ "id": id, "key": "party", "value": "다", "was": "나래" })), "error.gone");
    }

    #[test]
    fn a_person_wins_over_the_model() {
        let a = app("ko");
        let id = made(&a, "계약", &[]);
        a.write(|x| {
            set_state(x, id, "busy", "")?;
            put(x, id, "party", &Val { value: "사람".into(), ..Val::default() })?;
            let ai = |v: &str| Val { value: v.into(), by: "ai".into(), quote: "q".into(), ..Val::default() };
            put(x, id, "party", &ai("모델"))?;
            put(x, id, "signed", &ai("2026-01-01"))?;
            let c = get(x, id)?;
            assert_eq!((c.val("party"), c.val("signed"), c.vals["signed"].by.as_str()), ("사람", "2026-01-01", "ai"));
            Ok(Value::Null)
        })
        .unwrap();
        assert_eq!(see(&a, id)["logs"].as_array().unwrap().len(), 1);
        assert_eq!(bad(&a, "contracts.confirm", json!({ "id": id })), "error.busy");
    }

    #[test]
    fn tells_how_a_contract_stands() {
        let a = app("ko");
        let day = |n: i64| dates::iso(dates::add_days(chrono::Local::now().date_naive(), n).unwrap());
        for (starts, ends, want, left) in [("", "", "on", None), (day(-9).as_str(), day(0).as_str(), "on", Some(0)), (day(-9).as_str(), day(-1).as_str(), "past", Some(-1)), (day(1).as_str(), "", "ahead", None)] {
            let c = see(&a, made(&a, "계약", &[("starts", starts), ("ends", ends)]));
            assert_eq!((&c["status"], &c["dleft"]), (&json!(want), &json!(left)));
        }
        let id = made(&a, "끝난 계약", &[("ends", &day(-3))]);
        a.write(|x| Ok(json!(x.c.execute("UPDATE contracts SET ended = 1 WHERE id = ?1", [id])?))).unwrap();
        let c = see(&a, id);
        assert_eq!((&c["status"], &c["dleft"]), (&json!("ended"), &Value::Null));
        assert_eq!([no(1), no(999), no(1000)], ["C-001", "C-999", "C-1000"]);
    }

    #[test]
    fn lists_sorts_and_pages() {
        let a = app("ko");
        made(&a, "나", &[("amount", "900"), ("party", "Moa Design")]);
        made(&a, "가", &[("amount", "10000"), ("party", " moa  design")]);
        made(&a, "다", &[]);
        let list = |v: Value| a.call("contracts.list", &v).unwrap();
        assert_eq!(names(&list(json!({ "state": "ok" }))), ["다", "가", "나"]);
        assert_eq!(names(&list(json!({ "state": "ok", "sort": [{ "key": "amount", "dir": "up" }] }))), ["나", "가", "다"]);
        assert_eq!(names(&list(json!({ "state": "ok", "sort": [{ "key": "amount", "dir": "down" }] }))), ["가", "나", "다"]);
        assert_eq!(names(&list(json!({ "state": "ok", "sort": [{ "key": "type", "dir": "up" }, { "key": "name", "dir": "up" }] }))), ["가", "나", "다"]);
        assert_eq!(list(json!({ "state": "ok", "party": "moa design" }))["total"], 2);
        assert_eq!(names(&list(json!({ "state": "ok", "party": "" }))), ["다"]);
        assert_eq!(names(&list(json!({ "state": "ok", "q": "DESIGN", "size": 1, "page": 2 }))), ["나"]);
        let p = list(json!({ "state": "ok", "size": 2, "page": 9 }));
        assert_eq!((&p["page"], &p["pages"], &p["total"], names(&p)), (&json!(2), &json!(2), &json!(3), vec!["나".to_string()]));
        assert_eq!(list(json!({ "state": "wait" }))["total"], 0);
        assert_eq!(a.call("parties", &json!({})).unwrap()["rows"][0]["sums"], json!([{ "cur": "KRW", "sum": "10900" }]));
    }

    #[test]
    fn puts_contracts_elsewhere_and_back() {
        let a = app("ko");
        let (one, two) = (made(&a, "하나", &[]), made(&a, "둘", &[]));
        let to = a.call("folders.add", &json!({ "name": "영업" })).unwrap()["id"].clone();
        let back = a.call("contracts.move", &json!({ "ids": [one, two], "to": to })).unwrap()["back"].clone();
        a.call("contracts.move", &json!({ "ids": [two], "to": see(&a, one)["type"] })).ok();
        a.call("contracts.delete", &json!({ "ids": [two] })).unwrap();
        a.call("contracts.back", &json!({ "back": back })).unwrap();
        assert_ne!(see(&a, one)["folder"], to);
        let back = a.call("contracts.type", &json!({ "ids": [one], "to": 1 })).unwrap()["back"].clone();
        assert_eq!(see(&a, one)["type"], 1);
        // Put elsewhere again since: the way back does not touch it.
        a.call("contracts.type", &json!({ "ids": [one], "to": 2 })).unwrap();
        a.call("contracts.back", &json!({ "back": back })).unwrap();
        assert_eq!(see(&a, one)["type"], 2);
        assert_eq!(bad(&a, "contracts.move", json!({ "ids": [one], "to": 99 })), "error.gone");
    }

    #[test]
    fn writes_one_by_hand_and_confirms_it() {
        let a = app("ko");
        *crate::rpc::lock(&a.host.stand_in) = Some(Arc::new(|_| Ok(json!({ "value": { "values": [{ "key": "party", "value": "모아디자인", "quote": "모아디자인에게" }] } }))));
        let write = |name: &str, body: &str, check: bool| a.call("contracts.write", &json!({ "name": name, "title": "본문", "body": body, "check": check })).unwrap();
        let long = "제1조 (목적)\n이 계약은 갑이 모아디자인에게 디자인 일을 맡기는 조건을 정한다.";
        let first = write("디자인 업무위탁", long, true);
        let id = first["id"].as_i64().unwrap();
        wait(|| see(&a, id)["state"] == "wait" && see(&a, id)["job"].is_null());
        let c = see(&a, id);
        assert_eq!((&c["vals"]["party"]["value"], &c["type"], &c["has_text"], &c["job"]), (&json!("모아디자인"), &json!(2), &json!(true), &Value::Null));
        let short = write("짧은 글", "없음", true);
        assert_eq!((short.get("job"), &see(&a, short["id"].as_i64().unwrap())["state"]), (None, &json!("wait")));
        assert_eq!(a.call("state", &json!({})).unwrap()["wait"], 2);
        assert_eq!(a.call("contracts.confirm", &json!({ "id": id })).unwrap()["next"], short["id"]);
        assert_eq!(a.call("contracts.confirm", &json!({ "id": short["id"] })).unwrap()["next"], Value::Null);
        assert_eq!(a.call("contracts.list", &json!({ "state": "ok" })).unwrap()["total"], 2);
        assert_eq!(bad(&a, "contracts.write", json!({ "name": "긴 글", "title": "x", "body": "가".repeat(12_001) })), "error.too_long");
        assert_eq!(bad(&a, "contracts.add", json!({ "name": "  " })), "error.name_empty");
    }

    #[test]
    fn answers_as_the_screen_expects() {
        let a = app("ko");
        let id = made(&a, "모양", &[("amount", "10"), ("ends", "2030-01-01"), ("auto", "1")]);
        a.call("contracts.set", &json!({ "id": id, "key": "notice", "value": "", "n": 1, "unit": "m" })).unwrap();
        a.call("files.write", &json!({ "contract": id, "title": "글", "label": "", "body": "위약금은 남은 이용료의 10%로 한다." })).unwrap();
        let file = see(&a, id)["files"][0]["id"].clone();
        for (name, args, shapes) in [
            ("contracts.get", json!({ "id": id }), vec![("", "changed created dleft fields files folder has_text id job jobs logs name next_wait no reviews sample state status type vals wait_n why work"), ("/vals/amount", "at by cur doubt file quote value"), ("/vals/notice", "at by doubt file n quote unit value"), ("/vals/auto", "at by doubt file quote value"), ("/fields/0", "about basic by key kind name options scope scope_id"), ("/files/0", "at has_text id kind label name pages size title view"), ("/logs/0", "at by text")]),
            ("contracts.list", json!({ "state": "ok" }), vec![("", "page pages rows total"), ("/rows/0", "changed created dleft folder id job name no sample state status type vals why")]),
            ("state", json!({}), vec![("", "country currency drafts fields first folders jobs rev reviews sample today types wait works"), ("/folders/0", "basic count id name parent"), ("/types/0", "basic count id name tone"), ("/fields/0", "about basic by key kind name options scope scope_id")]),
            ("home", json!({}), vec![("", "all ended folders money money_others months sample_review signed soon soon_total types wait works"), ("/folders/0", "id n name"), ("/types/0", "id n name tone"), ("/months/0", "month n"), ("/soon/0", "dleft ends id name")]),
            ("search", json!({ "q": "위약금" }), vec![("", "more rows total"), ("/rows/0", "bits contract created file folder name place quote"), ("/rows/0/bits/0", "hit x")]),
            ("parties", json!({}), vec![("", "rows"), ("/rows/0", "count dleft ends key name on sums")]),
            ("types.get", json!({}), vec![("/rows/0", "basic count id name tone")]),
            ("settings.get", json!({}), vec![("", "countries country currencies currency sample"), ("/countries/0", "code name")]),
            ("files.get", json!({ "id": file }), vec![("", "doc has_text id kind label name pages title view")]),
        ] {
            let got = a.call(name, &args).unwrap();
            for (path, want) in shapes {
                let keys: Vec<&str> = got.pointer(path).unwrap().as_object().unwrap().keys().map(String::as_str).collect();
                assert_eq!(keys.join(" "), want, "{name} {path}");
            }
        }
    }

    #[test]
    fn writes_numbers_the_way_of_each_language() {
        assert_eq!(["ko", "es", "fr"].map(|l| grouped(l, "1234567.5")), ["1,234,567.5", "1.234.567,5", "1\u{202f}234\u{202f}567,5"]);
        assert_eq!((grouped("en", "-100"), from_cents(cents("0.1").unwrap() + cents("0.2").unwrap())), ("-100".into(), "0.3".into()));
    }
}
