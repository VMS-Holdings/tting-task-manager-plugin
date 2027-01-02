//! Pictures and other files, and receipts being read.
use crate::app::{Act, App, Env, Log};
use crate::ask::{self, Receipt};
use crate::lines::{self, Match, Target, log_attached};
use crate::model::{Data, Expense};
use crate::rpc::{Out, Rpc, lock, user};
use crate::{dates, db, expenses, money, rates};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::hash::{BuildHasher, RandomState};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

pub const FILE_MAX: usize = 25 * 1024 * 1024;
pub const RECEIPT_MAX: usize = 10 * 1024 * 1024;
const AT_ONCE: usize = 20;
const READERS: usize = 3;
const REPORT_FILES: usize = 10;
const DAY: i64 = 86_400_000;

/// Jobs waiting for a reader, and how many readers there are.
#[derive(Default)]
pub struct Queue(pub Mutex<(VecDeque<i64>, usize)>);

fn storage(e: std::io::Error) -> crate::rpc::Fault {
    eprintln!("file: {e}");
    user("error.storage")
}

/// A name nobody can guess or point elsewhere with.
fn fresh_id() -> String {
    static N: AtomicU64 = AtomicU64::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    format!("{:x}{:016x}", crate::app::now_ms(), RandomState::new().hash_one(n))
}

/// The name and bytes of `{name, b64}`, or of `{name, path}` that the app put in the plugin's `drops` folder. That copy goes away.
pub fn take_file(env: &Env, v: &Value, max: usize) -> Out<(String, Vec<u8>)> {
    let name = v["name"].as_str().unwrap_or_default().rsplit(['/', '\\']).next().unwrap_or_default().chars().filter(|c| !c.is_control()).take(120).collect::<String>();
    if let Some(b64) = v["b64"].as_str() {
        if b64.len() / 4 * 3 > max + 3 {
            return Err(user("error.file_big"));
        }
        let bytes = STANDARD.decode(b64.trim()).map_err(|_| user("error.file_type"))?;
        return if bytes.is_empty() { Err(user("error.file_type")) } else { Ok((name, bytes)) };
    }
    let given = v["path"].as_str().ok_or_else(|| user("error.nothing"))?;
    let drops = env.data.join("drops").canonicalize().map_err(|_| user("error.gone"))?;
    let path = env.data.join(given).canonicalize().map_err(|_| user("error.gone"))?;
    if !path.starts_with(&drops) || !path.is_file() {
        return Err(user("error.gone"));
    }
    let big = path.metadata().map_err(storage)?.len() > max as u64;
    let bytes = if big { vec![] } else { std::fs::read(&path).map_err(storage)? };
    let _ = std::fs::remove_file(&path);
    if big {
        return Err(user("error.file_big"));
    }
    let name = if name.is_empty() { path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() } else { name };
    Ok((name, bytes))
}

/// By its first bytes: what can be a receipt.
fn picture_type(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        [b'%', b'P', b'D', b'F', ..] => Some("application/pdf"),
        _ => None,
    }
}

fn type_of(name: &str, bytes: &[u8]) -> &'static str {
    let end = name.rsplit('.').next().unwrap_or_default().to_lowercase();
    picture_type(bytes).unwrap_or(match end.as_str() {
        "txt" | "csv" => "text/plain",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    })
}

fn path_of(env: &Env, id: &str) -> PathBuf {
    env.data.join("files").join(id)
}

pub fn store(a: &Act<'_>, name: &str, kind: &str, bytes: &[u8], sample: bool) -> Out<String> {
    let id = fresh_id();
    std::fs::create_dir_all(a.env.data.join("files")).map_err(storage)?;
    std::fs::write(path_of(a.env, &id), bytes).map_err(storage)?;
    let name = if name.is_empty() { "file" } else { name };
    a.c.execute("INSERT INTO files (id, name, type, size, sample, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", (&id, name, kind, bytes.len() as i64, sample, a.now))?;
    Ok(id)
}

pub fn store_picture(a: &Act<'_>, name: &str, bytes: &[u8], sample: bool) -> Out<String> {
    let kind = picture_type(bytes).ok_or_else(|| user("error.file_type"))?;
    if bytes.len() > RECEIPT_MAX {
        return Err(user("error.file_big"));
    }
    store(a, name, kind, bytes, sample)
}

pub fn store_any(a: &Act<'_>, name: &str, bytes: &[u8]) -> Out<String> {
    store(a, name, type_of(name, bytes), bytes, false)
}

const UNUSED: &str = "id NOT IN (SELECT file FROM receipts) AND id NOT IN (SELECT file FROM report_files) AND id NOT IN (SELECT file FROM receipt_jobs) AND id NOT IN (SELECT receipt FROM card_lines)";

/// Deletes those of the files nothing points to any more.
pub fn drop_unused(a: &Act<'_>, ids: &[String]) -> Out<()> {
    for id in ids {
        if a.c.execute(&format!("DELETE FROM files WHERE id = ?1 AND {UNUSED}"), [id])? > 0 {
            a.gone.borrow_mut().push(path_of(a.env, id));
        }
    }
    Ok(())
}

/// At the start: what a stopped run left behind.
pub fn tidy(a: &Act<'_>) -> Out<()> {
    a.c.execute("UPDATE receipt_jobs SET state = 'failed', error = 'error.stopped' WHERE state = 'reading'", [])?;
    a.c.execute("DELETE FROM receipt_jobs WHERE state IN ('matched', 'made')", [])?;
    a.c.execute("DELETE FROM settings WHERE key LIKE 'export.%'", [])?;
    let old = db::all(a.c, &format!("SELECT id FROM files WHERE created_at < ?1 AND {UNUSED}"), [a.now - DAY], |r| r.get(0))?;
    drop_unused(a, &old)?;
    let _ = std::fs::remove_dir_all(a.env.data.join("out"));
    let known: std::collections::HashSet<String> = db::all(a.c, "SELECT id FROM files", [], |r| r.get(0))?.into_iter().collect();
    for f in std::fs::read_dir(a.env.data.join("files")).into_iter().flatten().flatten() {
        if !known.contains(f.file_name().to_string_lossy().as_ref()) {
            let _ = std::fs::remove_file(f.path());
        }
    }
    Ok(())
}

/// Puts a file for the person in `out`: its path from the data folder and its name.
pub fn give_out(env: &Env, name: &str, bytes: &[u8]) -> Rpc {
    let safe: String = name.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c }).collect();
    let safe = safe.trim_matches([' ', '.']).to_string();
    let folder = Path::new("out").join(fresh_id());
    std::fs::create_dir_all(env.data.join(&folder)).map_err(storage)?;
    std::fs::write(env.data.join(&folder).join(&safe), bytes).map_err(storage)?;
    let file = folder.join(&safe).to_string_lossy().replace('\\', "/");
    Ok(json!({ "file": file, "name": safe }))
}

pub fn jobs(c: &Connection) -> Out<Vec<Value>> {
    Ok(db::all(
        c,
        "SELECT j.id, j.state, j.file, f.name, j.error, j.found, j.expense, j.candidates FROM receipt_jobs j JOIN files f ON f.id = j.file ORDER BY j.id DESC",
        [],
        |r| {
            let read = |t: Option<String>| t.and_then(|t| serde_json::from_str::<Value>(&t).ok()).unwrap_or(Value::Null);
            let found = read(r.get(5)?);
            let text = |k: &str| found[k].as_str().unwrap_or_default().to_string();
            Ok(json!({ "id": r.get::<_, i64>(0)?, "state": r.get::<_, String>(1)?, "file": r.get::<_, String>(2)?, "name": r.get::<_, String>(3)?, "error": r.get::<_, String>(4)?,
                "shop": text("shop"), "amount": found["amount"], "currency": text("currency"), "date": text("date"), "time": text("time"), "found": found,
                "expense": r.get::<_, Option<i64>>(6)?, "candidates": read(r.get(7)?) }))
        },
    )?)
}

/// The receipt of a job belongs to an expense now.
pub fn settle(a: &Act<'_>, job: i64, expense: i64) -> Out<()> {
    let file: Option<String> = db::one(a.c, "SELECT file FROM receipt_jobs WHERE id = ?1", [job], |r| r.get(0))?;
    let Some(file) = file else { return Ok(()) };
    crate::expenses::attach(a, expense, &[file])?;
    a.c.execute("UPDATE receipt_jobs SET state = 'made', error = '', candidates = '[]', expense = ?2 WHERE id = ?1", (job, expense))?;
    Ok(())
}


// ---------- reading ----------

pub fn add(app: &App, args: &Value) -> Rpc {
    let env = app.env();
    let given = args["files"].as_array().filter(|f| !f.is_empty()).ok_or_else(|| user("error.nothing"))?;
    if given.len() > AT_ONCE {
        return Err(user("error.file_many"));
    }
    let files = given.iter().map(|f| take_file(&env, f, RECEIPT_MAX)).collect::<Out<Vec<_>>>()?;
    let done = app.act("person", |a| {
        let mut ids = vec![];
        for (name, bytes) in &files {
            let file = store_picture(a, name, bytes, false)?;
            ids.push(new_job(a, &file, false)?);
        }
        Ok(json!({ "jobs": ids }))
    })?;
    enqueue(app, crate::model::ids(&done, "jobs"));
    Ok(done)
}

/// The made-up receipt: a picture the screen drew, or without one the same words as text, which need no model.
pub fn sample(app: &App, args: &Value) -> Rpc {
    let picture = match args["b64"].is_string() {
        true => Some(take_file(&app.env(), &json!({ "name": "sample", "b64": args["b64"] }), RECEIPT_MAX)?.1),
        false => None,
    };
    let done = app.act("person", |a| {
        let file = match &picture {
            Some(bytes) => store_picture(a, "sample", bytes, true)?,
            None => {
                let d = a.data()?;
                let noodle = a.env.t("sample.noodle", &[]);
                let line = d.lines.iter().find(|l| l.sample && l.shop == noodle && l.total > 0).ok_or_else(|| user("error.gone"))?;
                let text = json!({ "shop": line.shop, "total": line.total, "vat": line.vat, "currency": line.currency, "date": line.date, "time": line.time });
                store(a, "sample", "text/plain", text.to_string().as_bytes(), true)?
            }
        };
        Ok(json!({ "jobs": [new_job(a, &file, true)?] }))
    })?;
    enqueue(app, crate::model::ids(&done, "jobs"));
    Ok(done)
}

fn new_job(a: &Act<'_>, file: &str, sample: bool) -> Out<i64> {
    a.c.execute("INSERT INTO receipt_jobs (file, state, sample, created_at) VALUES (?1, 'reading', ?2, ?3)", (file, sample, a.now))?;
    Ok(a.c.last_insert_rowid())
}

/// Hands jobs to the readers, starting as many as there may be.
fn enqueue(app: &App, ids: Vec<i64>) {
    let more = {
        let mut q = lock(&app.reading.0);
        q.0.extend(ids);
        let more = q.0.len().min(READERS.saturating_sub(q.1));
        q.1 += more;
        more
    };
    for _ in 0..more {
        app.later(|app| {
            loop {
                let next = {
                    let mut q = lock(&app.reading.0);
                    let next = q.0.pop_front();
                    if next.is_none() {
                        q.1 -= 1;
                    }
                    next
                };
                let Some(id) = next else { break };
                let run = std::panic::AssertUnwindSafe(|| read_one(&app, id));
                let failed = match std::panic::catch_unwind(run) {
                    Ok(Ok(())) => None,
                    Ok(Err(e)) => Some(e.1),
                    Err(_) => Some("error.failed".into()),
                };
                if let Some(key) = failed {
                    let _ = app.act("ai", |a| finish(a, id, "failed", &key, None, &[], None));
                }
            }
        });
    }
}

fn finish(a: &Act<'_>, id: i64, state: &str, error: &str, found: Option<&Value>, candidates: &[Value], expense: Option<i64>) -> Rpc {
    a.c.execute(
        "UPDATE receipt_jobs SET state = ?2, error = ?3, found = COALESCE(?4, found), candidates = ?5, expense = ?6 WHERE id = ?1",
        (id, state, error, found.map(Value::to_string), json!(candidates).to_string(), expense),
    )?;
    Ok(Value::Null)
}

pub fn found_json(r: &Receipt, doubts: &[&str]) -> Value {
    json!({ "shop": r.shop, "amount": r.total, "vat": r.vat, "currency": r.currency, "date": r.date, "time": r.time, "biz_no": r.biz_no, "approval_no": r.approval_no,
        "last4": r.last4, "kind": r.trade, "doubts": doubts })
}

fn found_read(v: &Value) -> Receipt {
    let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    Receipt {
        count: 1,
        shop: text("shop"),
        total: v["amount"].as_i64(),
        vat: v["vat"].as_i64(),
        currency: text("currency"),
        date: text("date"),
        time: text("time"),
        biz_no: text("biz_no"),
        approval_no: text("approval_no"),
        last4: text("last4"),
        trade: text("kind"),
    }
}

/// Values worth a second look: more tax than money, a day to come, a day more than a year ago.
pub fn doubts(r: &Receipt, today: &str) -> Vec<&'static str> {
    let mut out = vec![];
    if r.vat > r.total {
        out.push("vat");
    }
    if let (Some(day), Some(now)) = (dates::parse(&r.date), dates::parse(today))
        && (day > now || now - day > 365)
    {
        out.push("date");
    }
    out
}

/// Text the sample wrote itself.
fn own_words(bytes: &[u8]) -> Option<Receipt> {
    let v: Value = serde_json::from_slice(bytes).ok()?;
    let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    Some(Receipt { count: 1, shop: text("shop"), total: v["total"].as_i64(), vat: v["vat"].as_i64(), currency: text("currency"), date: text("date"), time: text("time"), ..Receipt::default() })
}

fn read_one(app: &App, id: i64) -> Out<()> {
    let job = app.read(|a| {
        Ok(db::one(a.c, "SELECT j.file, f.type, j.state FROM receipt_jobs j JOIN files f ON f.id = j.file WHERE j.id = ?1", [id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
        })?)
    })?;
    let Some((file, kind, _)) = job.filter(|j| j.2 == "reading") else { return Ok(()) };
    let bytes = std::fs::read(path_of(&app.env(), &file)).map_err(storage)?;
    let mut r = match if kind == "text/plain" { own_words(&bytes) } else { ask::receipt(app, &bytes, &kind) } {
        Some(r) if r.count > 1 => return Err(user("error.many_receipts")),
        Some(r) if r.count < 1 => return Err(user("error.no_receipt")),
        Some(r) if r.shop.is_empty() && r.total.is_none() => return Err(user("error.blurred")),
        Some(r) => r,
        None => return Err(user("error.ai")),
    };
    let d = app.read(|a| a.data())?;
    if r.currency.is_empty() && r.total.is_some() {
        r.currency = d.base.clone();
    }
    settle_read(app, id, &d, &r)
}

/// Finds where a receipt belongs, outside of any transaction as long as the model is asked.
pub fn settle_read(app: &App, id: i64, d: &Data, r: &Receipt) -> Out<()> {
    let unsure = doubts(r, &d.today);
    let found = found_json(r, &unsure);
    let fail = |key: &str| app.act("ai", |a| finish(a, id, "failed", key, Some(&found), &[], None)).map(|_| ());
    if r.total.is_none_or(|n| !(1..=money::MOST).contains(&n)) {
        return fail("error.need_amount");
    }
    let target = match lines::match_receipt(d, r) {
        Match::Sure(t) => Some(t),
        Match::None => None,
        Match::Maybe(all) => {
            let asked: Vec<Value> = all.iter().take(20).enumerate().filter_map(|(i, t)| candidate(d, *t, i as i64)).collect();
            let picked: Vec<(Target, String)> = match ask::same_shop(app, r, &asked) {
                Some(said) => said.into_iter().filter_map(|(i, why)| Some((*all.get(usize::try_from(i).ok()?)?, why))).collect(),
                None => all.iter().take(3).map(|t| (*t, String::new())).collect(),
            };
            if !picked.is_empty() {
                let shown: Vec<Value> = picked
                    .iter()
                    .map(|(t, why)| match t {
                        Target::Line(line) => json!({ "line": line, "expense": null, "why": why }),
                        Target::Expense(e) => json!({ "line": null, "expense": e, "why": why }),
                    })
                    .collect();
                return app.act("ai", |a| finish(a, id, "ask", "", Some(&found), &shown, None)).map(|_| ());
            }
            None
        }
    };
    if target.is_none() && r.shop.is_empty() {
        return fail("error.need_shop");
    }
    if target.is_none() && dates::parse(&r.date).is_none() {
        return fail("error.need_date");
    }
    let rates = rates_of(app, d, r, target)?;
    if target.is_none() && r.currency != d.base && rates.is_empty() {
        return fail("error.need_rate");
    }
    app.act("ai", |a| {
        let d = a.data()?;
        if db::one(a.c, "SELECT id FROM receipt_jobs WHERE id = ?1 AND state = 'reading'", [id], |r| r.get::<_, i64>(0))?.is_none() {
            return Ok(Value::Null);
        }
        // Someone may have used the payment while the receipt was read.
        let still = target.filter(|t| lines::match_receipt(&d, r) == Match::Sure(*t));
        if target.is_some() && still.is_none() {
            return finish(a, id, "ask", "", Some(&found), &[], None);
        }
        match still {
            Some(t) => match give(a, &d, id, t, r, &rates)? {
                Some(e) => finish(a, id, "matched", "", Some(&found), &[], Some(e)),
                None => finish(a, id, "failed", "error.need_rate", Some(&found), &[], None),
            },
            None => {
                let e = make(a, &d, id, r, &unsure, &rates)?;
                finish(a, id, "made", "", Some(&found), &[], Some(e))
            }
        }
    })?;
    Ok(())
}

type Rates = std::collections::HashMap<(String, String), String>;

fn rates_of(app: &App, d: &Data, r: &Receipt, target: Option<Target>) -> Out<Rates> {
    match target {
        Some(Target::Line(id)) => lines::rates_for(app, &[id]),
        Some(Target::Expense(_)) => Ok(Rates::new()),
        None if r.currency == d.base => Ok(Rates::new()),
        None => rates::of_days(app, [(r.currency.clone(), r.date.clone())]),
    }
}

fn candidate(d: &Data, t: Target, id: i64) -> Option<Value> {
    Some(match t {
        Target::Line(line) => {
            let l = d.line(line)?;
            json!({ "id": id, "shop": l.shop, "kind": l.kind, "total": l.total, "date": l.date, "time": l.time })
        }
        Target::Expense(e) => {
            let e = d.expense(e)?;
            json!({ "id": id, "shop": e.shop, "kind": e.kind, "total": e.amount, "date": e.date, "time": e.time })
        }
    })
}

fn file_of(a: &Act<'_>, job: i64) -> Out<(String, bool)> {
    db::one(a.c, "SELECT file, sample FROM receipt_jobs WHERE id = ?1", [job], |r| Ok((r.get(0)?, r.get(1)?)))?.ok_or_else(|| user("error.gone"))
}

/// Puts the receipt with its payment and fills only what is empty there.
fn give(a: &Act<'_>, d: &Data, job: i64, t: Target, r: &Receipt, rates: &Rates) -> Out<Option<i64>> {
    let id = match t {
        Target::Line(line) => {
            let l = d.line(line).ok_or_else(|| user("error.gone"))?;
            match lines::into_expense(a, d, l, None, None, rates)? {
                Some(id) => id,
                None => return Ok(None),
            }
        }
        Target::Expense(id) => id,
    };
    let d = a.data()?;
    let old = d.expense(id).filter(|e| !matches!(d.state(e), "approved" | "trash")).ok_or_else(|| user("error.gone"))?;
    if old.receipts.len() >= expenses::RECEIPTS_MAX {
        return Err(user("error.file_many"));
    }
    let mut e = old.clone();
    for (to, from) in [(&mut e.time, &r.time), (&mut e.biz_no, &r.biz_no), (&mut e.kind, &r.trade), (&mut e.approval_no, &r.approval_no)] {
        if to.is_empty() {
            *to = from.clone();
        }
    }
    let by_rule = Act { who: "rule", today: a.today.clone(), gone: a.gone.clone(), ..*a };
    expenses::update(&by_rule, &d, old, e, &[])?;
    expenses::attach(a, id, &[file_of(a, job)?.0])?;
    log_attached(a, old)?;
    Ok(Some(id))
}

fn make(a: &Act<'_>, d: &Data, job: i64, r: &Receipt, unsure: &[&str], rates: &Rates) -> Out<i64> {
    let (file, sample) = file_of(a, job)?;
    let amount = r.total.filter(|n| *n > 0).ok_or_else(|| user("error.need_amount"))?;
    let currency = if r.currency.is_empty() { d.base.clone() } else { r.currency.clone() };
    let abroad = currency != d.base;
    let rate = rates.get(&(currency.clone(), r.date.clone())).filter(|_| abroad).cloned();
    let base = match &rate {
        Some(rate) => money::exchange(amount, &currency, rate, &d.base).filter(|n| *n > 0).ok_or_else(|| user("error.zero_base"))?,
        None if abroad => return Err(user("error.need_rate")),
        None => amount,
    };
    let card = d.card(&r.last4);
    let method = card.map_or(if r.last4.is_empty() { "cash" } else { "personal_card" }, |c| c.kind.as_str());
    let person = card.and_then(|c| c.person).unwrap_or_else(|| d.me());
    let mut e = Expense {
        amount,
        base,
        currency,
        rate,
        vat: if abroad { 0 } else { r.vat.unwrap_or(0).clamp(0, amount) },
        vat_manual: true,
        shop: expenses::clip(&r.shop, expenses::SHOP_MAX),
        biz_no: r.biz_no.clone(),
        kind: r.trade.clone(),
        date: r.date.clone(),
        time: r.time.clone(),
        method: method.into(),
        last4: r.last4.clone(),
        approval_no: r.approval_no.clone(),
        person,
        attendees: vec![(person, amount)],
        refund: crate::model::own_money(method),
        source: "receipt".into(),
        sample,
        ..expenses::blank(d)
    };
    e.note("ai_read");
    e.doubts = unsure.iter().map(|t| t.to_string()).chain(card.is_none().then(|| "method".to_string())).collect();
    let id = expenses::add(a, d, e)?;
    expenses::attach(a, id, &[file])?;
    Ok(id)
}

pub fn answer(app: &App, who: &'static str, args: &Value) -> Rpc {
    let job = args["job"].as_i64().unwrap_or(0);
    let found = app.read(|a| Ok(jobs(a.c)?.into_iter().find(|j| j["id"] == job)))?.ok_or_else(|| user("error.gone"))?;
    if !matches!(found["state"].as_str(), Some("ask" | "failed")) {
        return Err(user("error.gone"));
    }
    let r = found_read(&found["found"]);
    let target = match (args["line"].as_i64(), args["expense"].as_i64()) {
        (Some(line), _) => Some(Target::Line(line)),
        (_, Some(e)) => Some(Target::Expense(e)),
        _ if args["make"] == true => None,
        _ => return Err(user("error.nothing")),
    };
    if target.is_none() {
        for (missing, key) in [(r.total.is_none(), "error.need_amount"), (r.shop.is_empty(), "error.need_shop"), (dates::parse(&r.date).is_none(), "error.need_date")] {
            if missing {
                return Err(user(key));
            }
        }
    }
    let d = app.read(|a| a.data())?;
    let rates = rates_of(app, &d, &r, target)?;
    app.act(who, |a| {
        let d = a.data()?;
        let id = match target {
            Some(t) => give(a, &d, job, t, &r, &rates)?.ok_or_else(|| user("error.need_rate"))?,
            None => make(a, &d, job, &r, &doubts(&r, &d.today), &rates)?,
        };
        finish(a, job, if target.is_some() { "matched" } else { "made" }, "", None, &[], Some(id))?;
        Ok(json!({ "expense": id }))
    })
}

pub fn again(app: &App, args: &Value) -> Rpc {
    let id = args["job"].as_i64().unwrap_or(0);
    app.act("person", |a| match a.c.execute("UPDATE receipt_jobs SET state = 'reading', error = '', candidates = '[]' WHERE id = ?1 AND state IN ('failed', 'ask')", [id])? {
        0 => Err(user("error.gone")),
        _ => Ok(Value::Null),
    })?;
    enqueue(app, vec![id]);
    Ok(Value::Null)
}

pub fn forget(a: &Act<'_>, args: &Value) -> Rpc {
    let id = args["job"].as_i64().unwrap_or(0);
    let file: Option<String> = db::one(a.c, "SELECT file FROM receipt_jobs WHERE id = ?1", [id], |r| r.get(0))?;
    a.c.execute("DELETE FROM receipt_jobs WHERE id = ?1", [id])?;
    drop_unused(a, &file.into_iter().collect::<Vec<_>>())?;
    Ok(Value::Null)
}

// ---------- files of expenses and reports ----------

fn receipts_of(a: &Act<'_>, id: i64) -> Out<Vec<String>> {
    Ok(db::all(a.c, "SELECT file FROM receipts WHERE expense = ?1 ORDER BY sort", [id], |r| r.get(0))?)
}

fn changeable<'a>(d: &'a Data, id: &Value) -> Out<&'a Expense> {
    let e = id.as_i64().and_then(|id| d.expense(id)).filter(|e| e.trashed_at.is_none()).ok_or_else(|| user("error.gone"))?;
    if d.state(e) == "approved" { Err(user("error.approved")) } else { Ok(e) }
}

pub fn attach(app: &App, args: &Value) -> Rpc {
    let env = app.env();
    let given = args["files"].as_array().filter(|f| !f.is_empty()).ok_or_else(|| user("error.nothing"))?;
    if given.len() > expenses::RECEIPTS_MAX {
        return Err(user("error.file_many"));
    }
    let files = given.iter().map(|f| take_file(&env, f, RECEIPT_MAX)).collect::<Out<Vec<_>>>()?;
    app.act("person", |a| {
        let d = a.data()?;
        let e = changeable(&d, &args["expense"])?;
        if e.receipts.len() + files.len() > expenses::RECEIPTS_MAX {
            return Err(user("error.file_many"));
        }
        for (name, bytes) in &files {
            let file = store_picture(a, name, bytes, e.sample)?;
            expenses::attach(a, e.id, &[file])?;
        }
        log_attached(a, e)?;
        Ok(json!({ "receipts": receipts_of(a, e.id)? }))
    })
}

pub fn detach(a: &Act<'_>, args: &Value) -> Rpc {
    let d = a.data()?;
    let e = changeable(&d, &args["expense"])?;
    let file = args["file"].as_str().unwrap_or_default().to_string();
    if a.c.execute("DELETE FROM receipts WHERE expense = ?1 AND file = ?2", (e.id, &file))? > 0 {
        a.log(Log { report: e.report, expense: Some(e.id), what: "detached", field: "receipt", shop: &e.shop, ..Log::default() })?;
        drop_unused(a, &[file])?;
    }
    Ok(json!({ "receipts": receipts_of(a, e.id)? }))
}

pub fn put(app: &App, args: &Value) -> Rpc {
    let env = app.env();
    let given = args["files"].as_array().filter(|f| !f.is_empty()).ok_or_else(|| user("error.nothing"))?;
    if given.len() > expenses::RECEIPTS_MAX {
        return Err(user("error.file_many"));
    }
    let files = given.iter().map(|f| take_file(&env, f, RECEIPT_MAX)).collect::<Out<Vec<_>>>()?;
    app.act("person", |a| Ok(json!({ "ids": files.iter().map(|(name, bytes)| store_picture(a, name, bytes, false)).collect::<Out<Vec<_>>>()? })))
}

/// Name, type and bytes. Only ids of the table reach the disk.
fn load(a: &Act<'_>, id: &Value) -> Out<(String, String, Vec<u8>)> {
    let id = id.as_str().unwrap_or_default();
    let row: Option<(String, String)> = db::one(a.c, "SELECT name, type FROM files WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let (name, kind) = row.ok_or_else(|| user("error.gone"))?;
    let bytes = std::fs::read(path_of(a.env, id)).map_err(|_| user("error.gone"))?;
    Ok((name, kind, bytes))
}

pub fn get(a: &Act<'_>, args: &Value) -> Rpc {
    let (name, kind, bytes) = load(a, &args["id"])?;
    Ok(json!({ "name": name, "type": kind, "b64": STANDARD.encode(bytes) }))
}

/// Kept without a new `rev`: the small picture is no change of anything a person made.
pub fn thumb(app: &App, args: &Value) -> Rpc {
    let id = args["id"].as_str().unwrap_or_default();
    let c = app.db()?;
    if let Some(b64) = args["b64"].as_str() {
        let ok = b64.len() <= 200_000 && STANDARD.decode(b64).is_ok_and(|b| picture_type(&b).is_some_and(|t| t.starts_with("image/")));
        if !ok {
            return Err(user("error.file_type"));
        }
        c.execute("UPDATE files SET thumb = ?2 WHERE id = ?1", (id, b64))?;
        return Ok(json!({ "b64": b64 }));
    }
    let kept: Option<String> = db::one(&c, "SELECT thumb FROM files WHERE id = ?1", [id], |r| r.get(0))?;
    Ok(json!({ "b64": kept.ok_or_else(|| user("error.gone"))? }))
}

pub fn save_out(a: &Act<'_>, args: &Value) -> Rpc {
    let (name, kind, bytes) = load(a, &args["id"])?;
    let end = match kind.as_str() {
        "image/png" => ".png",
        "image/jpeg" => ".jpg",
        "image/webp" => ".webp",
        "application/pdf" => ".pdf",
        _ => "",
    };
    give_out(a.env, &if name.contains('.') { name } else { format!("{name}{end}") }, &bytes)
}

pub fn attach_report(app: &App, args: &Value) -> Rpc {
    let env = app.env();
    let given = args["files"].as_array().filter(|f| !f.is_empty()).ok_or_else(|| user("error.nothing"))?;
    if given.len() > REPORT_FILES {
        return Err(user("error.file_many"));
    }
    let files = given.iter().map(|f| take_file(&env, f, FILE_MAX)).collect::<Out<Vec<_>>>()?;
    app.act("person", |a| {
        let d = a.data()?;
        let r = d.need_report(&args["id"])?;
        if r.state == "approved" {
            return Err(user("error.not_draft"));
        }
        let there = db::count(a.c, "SELECT COUNT(*) FROM report_files WHERE report = ?1", [r.id])?;
        if there as usize + files.len() > REPORT_FILES {
            return Err(user("error.file_many"));
        }
        for (n, (name, bytes)) in files.iter().enumerate() {
            let file = store_any(a, name, bytes)?;
            a.c.execute("INSERT INTO report_files (report, file, sort) VALUES (?1, ?2, (SELECT COALESCE(MAX(sort), 0) + 1 FROM report_files WHERE report = ?1) + ?3)", (r.id, file, n as i64))?;
            a.log(Log { report: Some(r.id), what: "attached", field: "file", after: name, ..Log::default() })?;
        }
        Ok(json!({ "id": r.id }))
    })
}

pub fn detach_report(a: &Act<'_>, args: &Value) -> Rpc {
    let d = a.data()?;
    let r = d.need_report(&args["id"])?;
    if r.state == "approved" {
        return Err(user("error.not_draft"));
    }
    let file = args["file"].as_str().unwrap_or_default().to_string();
    let name: Option<String> = db::one(a.c, "SELECT name FROM files WHERE id = ?1", [&file], |r| r.get(0))?;
    if a.c.execute("DELETE FROM report_files WHERE report = ?1 AND file = ?2", (r.id, &file))? > 0 {
        a.log(Log { report: Some(r.id), what: "detached", field: "file", before: &name.unwrap_or_default(), ..Log::default() })?;
        drop_unused(a, &[file])?;
    }
    Ok(json!({ "id": r.id }))
}
