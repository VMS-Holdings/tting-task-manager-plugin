//! Records that are not finished. They do not touch the stock.
use crate::app::Cx;
use crate::num::{self, QTY};
use crate::rpc::{Out, Rpc, ids, s, user, yes};
use crate::txs::{self, KINDS, Line, Placed, Sheet};
use crate::{db, files, items, partners};
use serde_json::{Value, json};

pub struct Draft {
    pub id: i64,
    pub kind: String,
    pub at: Option<i64>,
    pub partner: Option<i64>,
    pub memo: String,
    /// `{ item, qty, seen }` in whole numbers; `qty` may be null.
    pub lines: Vec<Value>,
    pub files: Vec<i64>,
    pub created_at: i64,
    pub rev: i64,
}

fn load(cx: &Cx, kind: Option<&str>, id: Option<i64>) -> Out<Vec<Draft>> {
    let sql = "SELECT id, kind, at, partner_id, memo, lines, files, created_at, rev FROM drafts WHERE (?1 IS NULL OR kind = ?1) AND (?2 IS NULL OR id = ?2) ORDER BY created_at DESC, id DESC";
    let read = |t: String| serde_json::from_str::<Value>(&t).unwrap_or_default();
    Ok(db::all(cx.c, sql, (kind, id), |r| {
        Ok(Draft {
            id: r.get(0)?,
            kind: r.get(1)?,
            at: r.get(2)?,
            partner: r.get(3)?,
            memo: r.get(4)?,
            lines: read(r.get(5)?).as_array().cloned().unwrap_or_default(),
            files: read(r.get(6)?).as_array().into_iter().flatten().filter_map(Value::as_i64).collect(),
            created_at: r.get(7)?,
            rev: r.get(8)?,
        })
    })?)
}

pub fn get(cx: &Cx, id: i64) -> Out<Option<Draft>> {
    Ok(load(cx, None, Some(id))?.pop())
}

pub fn list(cx: &Cx, args: &Value) -> Rpc {
    let kind = args["kind"].as_str();
    let all = load(cx, kind, None)?;
    let used: Vec<i64> = all.iter().flat_map(|d| d.lines.iter().filter_map(|l| l["item"].as_i64())).collect();
    let (refs, people) = (items::references(cx, &used)?, partners::references(cx.c)?);
    let mut out = vec![];
    for d in &all {
        let lines: Vec<Value> = d.lines.iter().filter_map(|l| Some(json!({ "item": refs.get(&l["item"].as_i64()?)?, "qty": num::opt(l["qty"].as_i64()), "seen": num::opt(l["seen"].as_i64()) }))).collect();
        let total: i64 = d.lines.iter().filter_map(|l| l["qty"].as_i64()).sum();
        out.push(json!({ "id": d.id, "kind": d.kind, "created_at": d.created_at, "at": d.at, "partner": d.partner.and_then(|p| people.get(&p)), "n": lines.len(), "lines": lines,
            "memo": d.memo, "files": files::listed(cx.c, &d.files)?, "total": num::qty(total), "rev": d.rev }));
    }
    Ok(json!({ "drafts": out }))
}

pub fn save(cx: &Cx, args: &Value) -> Rpc {
    let id = args["id"].as_i64();
    let old = match id {
        Some(id) => match get(cx, id)? {
            Some(d) if args["rev"].as_i64().is_some_and(|r| r != d.rev) && !yes(args, "force") => return Ok(json!({ "conflict": "changed" })),
            Some(d) => Some(d),
            None => return Ok(json!({ "conflict": "gone" })),
        },
        None => None,
    };
    let kind = old.as_ref().map_or_else(|| s(args, "kind"), |d| d.kind.clone());
    if !KINDS.contains(&kind.as_str()) {
        return Err(user("error.failed"));
    }
    let rows = args["lines"].as_array().cloned().unwrap_or_default();
    if rows.len() > 1000 {
        return Err(user("bad.lines_many"));
    }
    let mut lines: Vec<Value> = vec![];
    for l in &rows {
        let qty = if l["qty"].is_null() { None } else { Some(num::given(&l["qty"], QTY).filter(|n| *n >= 0).ok_or_else(|| user(num::fault_of(&l["qty"], if kind == "adjust" { "bad.new_qty" } else { "bad.qty" })))?) };
        let Some(item) = l["item"].as_i64() else { continue };
        if db::count(cx.c, "SELECT COUNT(*) FROM items WHERE id = ?1", [item])? > 0 && !lines.iter().any(|x| x["item"] == item) {
            lines.push(json!({ "item": item, "qty": qty, "seen": num::given(&l["seen"], QTY) }));
        }
    }
    let h = txs::head(cx, args, &kind, old.and_then(|d| d.partner))?;
    let (lines, files) = (json!(lines).to_string(), json!(h.files).to_string());
    if let Some(id) = id {
        let sql = "UPDATE drafts SET at = ?2, partner_id = ?3, memo = ?4, lines = ?5, files = ?6, updated_at = ?7, rev = rev + 1, sample = 0 WHERE id = ?1";
        cx.c.execute(sql, (id, h.at, h.partner, h.memo, lines, files, cx.now))?;
        return Ok(json!({ "id": id, "rev": get(cx, id)?.map(|d| d.rev) }));
    }
    let sql = "INSERT INTO drafts (kind, at, partner_id, memo, lines, files, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)";
    cx.c.execute(sql, (kind, h.at, h.partner, h.memo, lines, files, cx.now))?;
    Ok(json!({ "id": cx.c.last_insert_rowid(), "rev": 1 }))
}

pub fn delete(cx: &Cx, args: &Value) -> Rpc {
    let mut n = 0;
    for id in ids(args, "ids") {
        n += cx.c.execute("DELETE FROM drafts WHERE id = ?1", [id])?;
    }
    Ok(json!({ "n": n }))
}

/// All of them or none. Each sees the stock the ones before it left.
pub fn finish(cx: &Cx, args: &Value) -> Rpc {
    let (mut ready, mut blocked) = (vec![], vec![]);
    let mut asked = ids(args, "ids");
    asked.sort_unstable();
    for id in asked {
        let Some(d) = get(cx, id)? else {
            // Finished or deleted elsewhere: there is nothing left to do for it.
            continue;
        };
        let used: Vec<i64> = d.lines.iter().filter_map(|l| l["item"].as_i64()).collect();
        let empty = |l: &Value| l["qty"].as_i64().is_none_or(|n| n == 0 && d.kind != "adjust");
        let why = if used.is_empty() {
            "empty"
        } else if d.lines.iter().any(empty) {
            "no_qty"
        } else if !txs::gone(cx, &used, &[])?.is_empty() {
            "item_gone"
        } else {
            ready.push(d);
            continue;
        };
        blocked.push(json!({ "draft": id, "why": why }));
    }
    if !blocked.is_empty() {
        return Ok(json!({ "blocked": blocked }));
    }
    let (mut made, mut moved, mut over, mut lines, mut low) = (vec![], vec![], vec![], vec![], vec![]);
    for d in &ready {
        let read = |l: &Value| Some(Line { item: l["item"].as_i64()?, qty: l["qty"].as_i64()?, seen: l["seen"].as_i64() });
        let sheet = Sheet {
            kind: d.kind.clone(),
            at: d.at,
            partner: d.partner,
            lines: d.lines.iter().filter_map(read).collect(),
            memo: d.memo.clone(),
            files: files::listed(cx.c, &d.files)?.iter().filter_map(|f| f["id"].as_i64()).collect(),
            draft: Some(d.id),
            ..Sheet::default()
        };
        let done = txs::place(cx, None, &sheet)?;
        made.push(done.id);
        moved.extend(done.moved);
        over.extend(done.over);
        lines.extend(done.lines);
        low.extend(done.newly_low);
        cx.c.execute("DELETE FROM drafts WHERE id = ?1", [d.id])?;
    }
    if let Some(ask) = Placed::ask(moved, over, args) {
        return Ok(ask);
    }
    Ok(json!({ "n": made.len(), "ids": made, "lines": lines, "newly_low": low }))
}
