//! Records of what came in, went out and was counted. The stock is the sum of their changes, so a record on a past day moves
//! every number after it.
use crate::app::Cx;
use crate::items::{self, Item, Shelf, Which, status};
use crate::num::{self, QTY};
use crate::rpc::{Out, Rpc, chars, clip, ids, s, user, yes};
use crate::{db, files, partners};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

pub const KINDS: [&str; 3] = ["in", "out", "adjust"];
const LINES_TOP: usize = 1000;
const FILES_TOP: usize = 10;
const MEMO_TOP: usize = 2000;
const REASON_TOP: usize = 200;

#[derive(Clone, Debug)]
pub struct Line {
    pub item: i64,
    /// Of an adjustment, the new stock.
    pub qty: i64,
    /// The stock the person saw while adjusting.
    pub seen: Option<i64>,
}

#[derive(Clone, Default, Debug)]
pub struct Sheet {
    pub kind: String,
    pub at: Option<i64>,
    pub partner: Option<i64>,
    pub lines: Vec<Line>,
    pub memo: String,
    pub files: Vec<i64>,
    pub token: Option<String>,
    pub draft: Option<i64>,
    pub initial: bool,
    pub sample: bool,
}

pub struct Row {
    pub id: i64,
    pub kind: String,
    pub at: i64,
    pub partner: Option<i64>,
    pub memo: String,
    pub initial: bool,
    pub version: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub reason: String,
}

pub fn row(c: &Connection, id: i64) -> Out<Option<Row>> {
    let sql = "SELECT id, kind, at, partner_id, memo, initial, version, created_at, updated_at, deleted_at, reason FROM txs WHERE id = ?1";
    Ok(db::one(c, sql, [id], |r| {
        Ok(Row {
            id: r.get(0)?,
            kind: r.get(1)?,
            at: r.get(2)?,
            partner: r.get(3)?,
            memo: r.get(4)?,
            initial: r.get(5)?,
            version: r.get(6)?,
            created_at: r.get(7)?,
            updated_at: r.get(8)?,
            deleted_at: r.get(9)?,
            reason: r.get(10)?,
        })
    })?)
}

/// The stock right before record `tx` at `at`, without the record itself. A new record comes after all others of its moment.
fn stock_before(c: &Connection, item: i64, at: i64, tx: Option<i64>) -> Out<i64> {
    let sql = "SELECT COALESCE(SUM(l.delta), 0) FROM tx_lines l JOIN txs t ON t.id = l.tx_id
        WHERE l.item_id = ?1 AND t.deleted_at IS NULL AND t.id <> ?3 AND (t.at < ?2 OR (t.at = ?2 AND t.id < ?3))";
    Ok(db::count(c, sql, (item, at, tx.unwrap_or(i64::MAX)))?)
}

pub fn deltas(c: &Connection, tx: i64) -> Out<Vec<(i64, i64)>> {
    Ok(db::all(c, "SELECT item_id, delta FROM tx_lines WHERE tx_id = ?1 ORDER BY pos", [tx], |r| Ok((r.get(0)?, r.get(1)?)))?)
}

/// All changes of one item, the newest first, with the stock after each.
pub fn moves(c: &Connection, item: i64) -> Out<Vec<Value>> {
    let people = partners::references(c)?;
    let mut left = 0;
    let sql = "SELECT t.id, t.kind, t.at, t.partner_id, l.delta, t.initial FROM tx_lines l JOIN txs t ON t.id = l.tx_id WHERE l.item_id = ?1 AND t.deleted_at IS NULL ORDER BY t.at, t.id";
    let mut out = db::all(c, sql, [item], |r| {
        let delta: i64 = r.get(4)?;
        left += delta;
        let partner = r.get::<_, Option<i64>>(3)?.and_then(|p| people.get(&p));
        Ok(json!({ "tx": r.get::<_, i64>(0)?, "kind": r.get::<_, String>(1)?, "at": r.get::<_, i64>(2)?, "partner": partner, "delta": num::qty(delta), "after": num::qty(left), "initial": r.get::<_, bool>(5)? }))
    })?;
    out.reverse();
    Ok(out)
}

// ---------- reading what the screen sends ----------

fn kind_of(args: &Value) -> Out<String> {
    Some(s(args, "kind")).filter(|k| KINDS.contains(&k.as_str())).ok_or_else(|| user("error.failed"))
}

/// A quantity a record of `kind` may hold.
pub fn good_qty(kind: &str, v: &Value) -> Out<i64> {
    match num::given(v, QTY) {
        Some(n) if n > 0 || (n == 0 && kind == "adjust") => Ok(n),
        _ => Err(user(num::fault_of(v, if kind == "adjust" { "bad.new_qty" } else { "bad.qty" }))),
    }
}

/// The same item twice: incoming and outgoing add up, a count takes the last.
pub fn join(kind: &str, lines: Vec<Line>) -> Vec<Line> {
    let mut out: Vec<Line> = vec![];
    let mut at: HashMap<i64, usize> = HashMap::new();
    for l in lines {
        match at.get(&l.item) {
            Some(n) => out[*n].qty = if kind == "adjust" { l.qty } else { out[*n].qty + l.qty },
            None => {
                at.insert(l.item, out.len());
                out.push(l);
            }
        }
    }
    out
}

/// Memo, files, partner and time, checked. The same for records and drafts.
pub struct Head {
    pub at: Option<i64>,
    pub partner: Option<i64>,
    pub memo: String,
    pub files: Vec<i64>,
}

pub fn head(cx: &Cx, args: &Value, kind: &str, old_partner: Option<i64>) -> Out<Head> {
    let at = args["at"].as_i64();
    if at.is_some_and(|t| t > cx.now) {
        return Err(user("bad.future"));
    }
    let memo = s(args, "memo");
    if chars(&memo) > MEMO_TOP {
        return Err(user("bad.memo_long"));
    }
    let files = ids(args, "files");
    if files.len() > FILES_TOP {
        return Err(user("bad.file_count"));
    }
    let files: Vec<i64> = files::listed(cx.c, &files)?.iter().filter_map(|f| f["id"].as_i64()).collect();
    let partner = args["partner"].as_i64().filter(|_| kind != "adjust");
    if let Some(p) = partner.filter(|p| Some(*p) != old_partner) {
        let found = partners::get(cx.c, p)?.ok_or_else(|| user("error.gone"))?;
        if found["kind"].as_str() != partners::side(kind) {
            return Err(user("error.failed"));
        }
    }
    Ok(Head { at, partner, memo, files })
}

fn sheet(cx: &Cx, args: &Value, kind: &str, old: Option<&Row>) -> Out<Sheet> {
    let rows = args["lines"].as_array().filter(|l| !l.is_empty()).ok_or_else(|| user("error.failed"))?;
    if rows.len() > LINES_TOP {
        return Err(user("bad.lines_many"));
    }
    let read = |l: &Value| Ok(Line { item: l["item"].as_i64().ok_or_else(|| user("error.failed"))?, qty: good_qty(kind, &l["qty"])?, seen: num::given(&l["seen"], QTY) });
    let lines = join(kind, rows.iter().map(read).collect::<Out<_>>()?);
    let h = head(cx, args, kind, old.and_then(|o| o.partner))?;
    let token = Some(s(args, "token")).filter(|t| !t.is_empty());
    Ok(Sheet { kind: kind.into(), at: h.at, partner: h.partner, lines, memo: h.memo, files: h.files, token, draft: args["draft"].as_i64(), initial: old.is_some_and(|o| o.initial), sample: false })
}

// ---------- writing ----------

pub struct Placed {
    pub id: i64,
    pub over: Vec<Value>,
    pub moved: Vec<Value>,
    pub lines: Vec<Value>,
    pub newly_low: Vec<String>,
}

impl Placed {
    /// What has to be asked before this may stay. An answer that asks is never saved.
    pub fn ask(moved: Vec<Value>, over: Vec<Value>, args: &Value) -> Option<Value> {
        if !moved.is_empty() && !yes(args, "moved_ok") {
            return Some(json!({ "ask": "moved", "items": moved }));
        }
        (!over.is_empty() && !yes(args, "over_ok")).then(|| json!({ "ask": "over", "items": over }))
    }
}

/// Names of items in `lines` that are deleted and were not in the record before.
pub fn gone(cx: &Cx, lines: &[i64], had: &[i64]) -> Out<Vec<String>> {
    let shelf = Shelf::load(cx, Which::Ids(lines))?;
    let gone = lines.iter().filter(|id| !had.contains(id)).filter_map(|id| match shelf.find(*id) {
        Some(i) => i.deleted_at.map(|_| i.name.clone()),
        None => Some(String::new()),
    });
    Ok(gone.collect())
}

struct Reckoned {
    before: i64,
    after: i64,
    delta: i64,
    /// What is there now, without the record being changed.
    now: i64,
}

fn reckon(c: &Connection, kind: &str, item: i64, qty: i64, at: i64, tx: Option<i64>, stock: i64) -> Out<Reckoned> {
    let before = stock_before(c, item, at, tx)?;
    let delta = match kind {
        "in" => qty,
        "out" => -qty,
        _ => qty - before,
    };
    let own = match tx {
        Some(t) => db::count(c, "SELECT COALESCE(SUM(l.delta), 0) FROM tx_lines l JOIN txs t ON t.id = l.tx_id WHERE l.tx_id = ?1 AND l.item_id = ?2 AND t.deleted_at IS NULL", (t, item))?,
        None => 0,
    };
    Ok(Reckoned { before, after: before + delta, delta, now: stock - own })
}

/// More going out than there was then, or than there is now. Gives how many there are.
fn short(kind: &str, qty: i64, r: &Reckoned) -> Option<i64> {
    let have = r.before.min(r.now);
    (kind == "out" && qty > have).then_some(have)
}

/// Saves a record, new or in place of `old`, and says what a person should be asked about it.
pub fn place(cx: &Cx, old: Option<&Row>, sheet: &Sheet) -> Out<Placed> {
    let c = cx.c;
    let at = sheet.at.or(old.map(|o| o.at)).unwrap_or(cx.now);
    let own = old.map(|o| o.id);
    let mut touched: Vec<i64> = sheet.lines.iter().map(|l| l.item).collect();
    if let Some(id) = own {
        touched.extend(deltas(c, id)?.iter().map(|d| d.0));
    }
    let shelf = Shelf::load(cx, Which::Ids(&touched))?;
    let known: HashMap<i64, &Item> = shelf.items.iter().map(|i| (i.id, i)).collect();
    let mut done = Placed { id: 0, over: vec![], moved: vec![], lines: vec![], newly_low: vec![] };
    let mut changes = vec![];
    for l in &sheet.lines {
        let i = known.get(&l.item).ok_or_else(|| user("error.gone"))?;
        let r = reckon(c, &sheet.kind, l.item, l.qty, at, own, i.stock)?;
        if let Some(have) = short(&sheet.kind, l.qty, &r) {
            done.over.push(json!({ "id": i.id, "name": i.name, "have": num::qty(have), "after": num::qty(have - l.qty) }));
        }
        if let Some(seen) = l.seen.filter(|n| sheet.kind == "adjust" && *n != r.before) {
            done.moved.push(json!({ "id": i.id, "name": i.name, "seen": num::qty(seen), "now": num::qty(r.before), "qty": num::qty(l.qty) }));
        }
        done.lines.push(json!({ "item": i.id, "name": i.name, "before": num::qty(r.before), "after": num::qty(r.after) }));
        changes.push(r.delta);
    }
    let version = old.map_or(1, |o| o.version + 1);
    done.id = match own {
        Some(id) => {
            c.prepare_cached("UPDATE txs SET at = ?2, partner_id = ?3, memo = ?4, version = ?5, updated_at = ?6, sample = 0 WHERE id = ?1")?.execute((id, at, sheet.partner, &sheet.memo, version, cx.now))?;
            c.prepare_cached("DELETE FROM tx_lines WHERE tx_id = ?1")?.execute([id])?;
            c.prepare_cached("DELETE FROM tx_files WHERE tx_id = ?1")?.execute([id])?;
            id
        }
        None => {
            c.prepare_cached("INSERT INTO txs (kind, at, partner_id, memo, initial, created_at, updated_at, token, sample) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6, ?7, ?8)")?
                .execute((&sheet.kind, at, sheet.partner, &sheet.memo, sheet.initial, cx.now, &sheet.token, sheet.sample))?;
            c.last_insert_rowid()
        }
    };
    for (pos, (l, delta)) in sheet.lines.iter().zip(&changes).enumerate() {
        c.prepare_cached("INSERT INTO tx_lines (tx_id, item_id, pos, delta) VALUES (?1, ?2, ?3, ?4)")?.execute((done.id, l.item, pos as i64, delta))?;
    }
    for (pos, f) in sheet.files.iter().enumerate() {
        c.prepare_cached("INSERT INTO tx_files (tx_id, file_id, pos) VALUES (?1, ?2, ?3)")?.execute((done.id, f, pos as i64))?;
    }
    let lines: Vec<Value> = sheet.lines.iter().zip(&changes).map(|(l, d)| json!({ "item": l.item, "qty": l.qty, "delta": d })).collect();
    let mut body = json!({ "kind": sheet.kind, "at": at, "partner": sheet.partner, "memo": sheet.memo, "files": sheet.files, "lines": lines });
    if let Some(d) = sheet.draft {
        body["draft"] = json!(d);
    }
    if let Some(t) = &sheet.token {
        body["token"] = json!(t);
    }
    c.prepare_cached("INSERT INTO tx_versions (tx_id, version, at, body) VALUES (?1, ?2, ?3, ?4)")?.execute((done.id, version, cx.now, body.to_string()))?;
    let is_low = |i: &Item| status(i.stock, i.safety) == Some("low");
    let now = Shelf::load(cx, Which::Ids(&touched))?;
    let newly = now.items.iter().filter(|i| i.deleted_at.is_none() && is_low(i) && !known.get(&i.id).is_some_and(|o| is_low(o)));
    done.newly_low = newly.map(|i| i.name.clone()).collect();
    Ok(done)
}

/// The stock an item starts with: an adjustment at the moment the item was made.
pub fn first_stock(cx: &Cx, item: i64, qty: i64, sample: bool) -> Out<i64> {
    let memo = cx.say("default.initial", &[]);
    Ok(place(cx, None, &Sheet { kind: "adjust".into(), lines: vec![Line { item, qty, seen: None }], memo, initial: true, sample, ..Sheet::default() })?.id)
}

fn total(kind: &str, lines: &[Line]) -> Value {
    num::qty(if kind == "adjust" { 0 } else { lines.iter().map(|l| l.qty).sum() })
}

/// The record that a press of the button with this token made already.
fn pressed(cx: &Cx, id: Option<i64>, token: &str) -> Out<Option<Value>> {
    if token.is_empty() {
        return Ok(None);
    }
    let found = match id {
        Some(id) => db::one(cx.c, "SELECT tx_id FROM tx_versions WHERE tx_id = ?1 AND json_extract(body, '$.token') = ?2", (id, token), |r| r.get::<_, i64>(0))?,
        None => db::one(cx.c, "SELECT id FROM txs WHERE token = ?1", [token], |r| r.get(0))?,
    };
    let Some(id) = found else { return Ok(None) };
    let tx = view(cx, id, None)?;
    let rows = tx["lines"].as_array().cloned().unwrap_or_default();
    let lines: Vec<Value> = rows.iter().map(|l| json!({ "item": l["item"]["id"], "name": l["item"]["name"], "before": l["before"], "after": l["after"] })).collect();
    let sum: i64 = if tx["kind"] == "adjust" { 0 } else { rows.iter().filter_map(|l| num::given(&l["qty"], QTY)).sum() };
    Ok(Some(json!({ "id": id, "n": lines.len(), "total": num::qty(sum), "lines": lines, "newly_low": [] })))
}

/// The record a draft became.
pub fn from_draft(c: &Connection, draft: i64) -> Out<Option<i64>> {
    Ok(db::one(c, "SELECT tx_id FROM tx_versions WHERE version = 1 AND json_extract(body, '$.draft') = ?1", [draft], |r| r.get(0))?)
}

/// A changed or deleted record cannot be saved over.
pub fn conflict(old: &Option<Row>, version: Option<i64>, force: bool) -> Option<Value> {
    match old {
        None => Some(json!({ "conflict": "gone" })),
        Some(o) if o.deleted_at.is_some() => Some(json!({ "conflict": "gone" })),
        Some(o) if version.is_some_and(|v| v != o.version) && !force => Some(json!({ "conflict": "changed" })),
        _ => None,
    }
}

pub fn save(cx: &Cx, args: &Value) -> Rpc {
    let id = args["id"].as_i64();
    if let Some(same) = pressed(cx, id, &s(args, "token"))? {
        return Ok(same);
    }
    let old = match id {
        Some(id) => row(cx.c, id)?,
        None => None,
    };
    if id.is_some()
        && let Some(no) = conflict(&old, args["version"].as_i64(), yes(args, "force"))
    {
        return Ok(no);
    }
    let draft = args["draft"].as_i64();
    if let Some(d) = draft
        && db::count(cx.c, "SELECT COUNT(*) FROM drafts WHERE id = ?1", [d])? == 0
        && let Some(tx) = from_draft(cx.c, d)?
    {
        return Ok(json!({ "already": tx }));
    }
    if let (Some(d), Some(seen)) = (draft, args["draft_rev"].as_i64())
        && !yes(args, "force")
        && db::one(cx.c, "SELECT rev FROM drafts WHERE id = ?1", [d], |r| r.get::<_, i64>(0))?.is_some_and(|rev| rev != seen)
    {
        return Ok(json!({ "conflict": "changed" }));
    }
    let kind = old.as_ref().map_or_else(|| kind_of(args), |o| Ok(o.kind.clone()))?;
    let sheet = sheet(cx, args, &kind, old.as_ref())?;
    let had: Vec<i64> = match id {
        Some(id) => deltas(cx.c, id)?.iter().map(|d| d.0).collect(),
        None => vec![],
    };
    let names = gone(cx, &sheet.lines.iter().map(|l| l.item).collect::<Vec<_>>(), &had)?;
    if !names.is_empty() {
        return Ok(json!({ "blocked": "item_gone", "items": names }));
    }
    let done = place(cx, old.as_ref(), &sheet)?;
    if let Some(ask) = Placed::ask(done.moved, done.over, args) {
        return Ok(ask);
    }
    if let Some(d) = draft {
        cx.c.execute("DELETE FROM drafts WHERE id = ?1", [d])?;
    }
    Ok(json!({ "id": done.id, "n": sheet.lines.len(), "total": total(&kind, &sheet.lines), "lines": done.lines, "newly_low": done.newly_low }))
}

pub fn check(cx: &Cx, args: &Value) -> Rpc {
    let kind = kind_of(args)?;
    let tx = args["tx"].as_i64();
    let at = match (args["at"].as_i64(), tx) {
        (Some(at), _) => at,
        (None, Some(t)) => row(cx.c, t)?.map_or(cx.now, |r| r.at),
        _ => cx.now,
    };
    let lines = args["lines"].as_array().cloned().unwrap_or_default();
    let ids: Vec<i64> = lines.iter().filter_map(|l| l["item"].as_i64()).collect();
    let shelf = Shelf::load(cx, Which::Ids(&ids))?;
    let mut out = vec![];
    for l in &lines {
        let Some(i) = l["item"].as_i64().and_then(|id| shelf.find(id)) else { continue };
        let qty = good_qty(&kind, &l["qty"]).ok();
        let r = reckon(cx.c, &kind, i.id, qty.unwrap_or(0), at, tx, i.stock)?;
        let after = if qty.is_some() { r.after } else { r.before };
        let over = qty.is_some_and(|q| short(&kind, q, &r).is_some());
        out.push(json!({ "item": i.id, "before": num::qty(r.before), "after": num::qty(after), "over": over, "now": num::qty(i.stock) }));
    }
    Ok(json!({ "lines": out }))
}

pub fn delete(cx: &Cx, args: &Value) -> Rpc {
    let id = args["id"].as_i64().unwrap_or_default();
    if let Some(no) = conflict(&row(cx.c, id)?, args["version"].as_i64(), yes(args, "force")) {
        return Ok(no);
    }
    cx.c.execute("UPDATE txs SET deleted_at = ?2, updated_at = ?2, reason = ?3, sample = 0 WHERE id = ?1", (id, cx.now, clip(&s(args, "reason"), REASON_TOP)))?;
    Ok(json!({ "n": 1 }))
}

pub fn body(c: &Connection, id: i64, version: i64) -> Out<(i64, Value)> {
    let found = db::one(c, "SELECT at, body FROM tx_versions WHERE tx_id = ?1 AND version = ?2", (id, version), |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    found.and_then(|(at, b)| Some((at, serde_json::from_str(&b).ok()?))).ok_or_else(|| user("error.gone"))
}

pub fn body_lines(body: &Value) -> Vec<Line> {
    body["lines"].as_array().into_iter().flatten().filter_map(|l| Some(Line { item: l["item"].as_i64()?, qty: l["qty"].as_i64()?, seen: None })).collect()
}

/// Makes a new version with the content of an old one. A count sets the stock to the number it had then.
pub fn revert(cx: &Cx, args: &Value) -> Rpc {
    let id = args["id"].as_i64().unwrap_or_default();
    let old = row(cx.c, id)?;
    if let Some(no) = conflict(&old, args["current"].as_i64(), yes(args, "force")) {
        return Ok(no);
    }
    let old = old.ok_or_else(|| user("error.gone"))?;
    let (_, body) = body(cx.c, id, args["version"].as_i64().unwrap_or_default())?;
    let known: HashSet<i64> = files::infos(cx.c, &ids(&body, "files"))?.into_keys().collect();
    let sheet = Sheet {
        kind: old.kind.clone(),
        at: body["at"].as_i64(),
        partner: body["partner"].as_i64(),
        lines: body_lines(&body),
        memo: s(&body, "memo"),
        files: ids(&body, "files").into_iter().filter(|f| known.contains(f)).collect(),
        initial: old.initial,
        ..Sheet::default()
    };
    let done = place(cx, Some(&old), &sheet)?;
    if let Some(ask) = Placed::ask(vec![], done.over, args) {
        return Ok(ask);
    }
    Ok(json!({ "version": old.version + 1 }))
}

// ---------- showing one ----------

pub fn view(cx: &Cx, id: i64, version: Option<i64>) -> Rpc {
    let c = cx.c;
    let r = row(c, id)?.ok_or_else(|| user("error.gone"))?;
    let version = version.unwrap_or(r.version);
    let (_, body) = body(c, id, version)?;
    let live = version == r.version && r.deleted_at.is_none();
    let deltas: HashMap<i64, i64> = deltas(c, id)?.into_iter().collect();
    let lines = body_lines(&body);
    let refs = items::references(cx, &lines.iter().map(|l| l.item).collect::<Vec<_>>())?;
    let mut shown = vec![];
    for (n, l) in lines.iter().enumerate() {
        let delta = if live { deltas.get(&l.item).copied().unwrap_or(0) } else { body["lines"][n]["delta"].as_i64().unwrap_or(0) };
        let before = if live { Some(stock_before(c, l.item, r.at, Some(id))?) } else { None };
        let after = before.map(|b| b + delta);
        let qty = if r.kind == "adjust" { after.unwrap_or(l.qty) } else { l.qty };
        shown.push(json!({ "item": refs.get(&l.item), "qty": num::qty(qty), "before": num::opt(before), "after": num::opt(after), "delta": num::qty(delta) }));
    }
    let versions = db::all(c, "SELECT version, at FROM tx_versions WHERE tx_id = ?1 ORDER BY version DESC", [id], |r| Ok(json!({ "version": r.get::<_, i64>(0)?, "at": r.get::<_, i64>(1)? })))?;
    Ok(json!({
        "id": id, "kind": r.kind, "at": body["at"], "partner": body["partner"].as_i64().and_then(|p| partners::references(c).ok()?.remove(&p)), "lines": shown, "memo": body["memo"],
        "files": files::listed(c, &ids(&body, "files"))?, "version": version, "latest": r.version, "versions": versions, "created_at": r.created_at,
        "updated_at": (r.version > 1).then_some(r.updated_at), "deleted_at": r.deleted_at, "reason": r.reason, "initial": r.initial,
    }))
}
