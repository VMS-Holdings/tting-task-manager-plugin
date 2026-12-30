//! The list of records and what narrows it.
use crate::app::Cx;
use crate::num;
use crate::rpc::{Out, Rpc, ids, s, strings};
use crate::{db, partners};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::HashMap;

/// The words after `#`, up to a space or the next `#`, without `.`, `,` and `)` at the end.
pub fn tags_of(memo: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for part in memo.split('#').skip(1) {
        let word = part.split(char::is_whitespace).next().unwrap_or_default().trim_end_matches(['.', ',', ')']);
        if !word.is_empty() && !out.iter().any(|t| t.to_lowercase() == word.to_lowercase()) {
            out.push(word.to_string());
        }
    }
    out
}

/// Every tag of the live records, the most used first, written as it was last.
pub fn tags(c: &Connection) -> Out<Vec<String>> {
    let memos: Vec<String> = db::all(c, "SELECT memo FROM txs WHERE deleted_at IS NULL AND memo LIKE '%#%' ORDER BY at DESC, id DESC", [], |r| r.get(0))?;
    let mut n: HashMap<String, (usize, String)> = HashMap::new();
    for t in memos.iter().flat_map(|m| tags_of(m)) {
        n.entry(t.to_lowercase()).or_insert((0, t)).0 += 1;
    }
    let mut all: Vec<(usize, String)> = n.into_values().collect();
    all.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    Ok(all.into_iter().map(|(_, t)| t).collect())
}

/// Ids of the records that fit, the newest first.
pub fn matching(cx: &Cx, filter: &Value, sort: &str) -> Out<Vec<i64>> {
    let changed = strings(filter, "changed");
    let (edited, deleted) = (changed.iter().any(|c| c == "edited"), changed.iter().any(|c| c == "deleted"));
    let state = match (edited, deleted) {
        (false, false) => "t.deleted_at IS NULL",
        (true, false) => "t.deleted_at IS NULL AND t.version > 1",
        (false, true) => "t.deleted_at IS NOT NULL",
        (true, true) => "(t.deleted_at IS NOT NULL OR t.version > 1)",
    };
    let order = if sort == "updated" { "t.updated_at" } else { "t.at" };
    let sql = format!(
        "SELECT t.id, t.memo FROM txs t WHERE {state} AND (?1 IS NULL OR t.at >= ?1) AND (?2 IS NULL OR t.at < ?2)
        AND (?3 = '[]' OR t.id IN (SELECT tx_id FROM tx_lines WHERE item_id IN (SELECT value FROM json_each(?3))))
        AND (?4 = '[]' OR t.kind IN (SELECT value FROM json_each(?4))) AND (?5 = '[]' OR t.partner_id IN (SELECT value FROM json_each(?5)))
        ORDER BY {order} DESC, t.id DESC"
    );
    let list = |v: Value| v.to_string();
    let args = (filter["from"].as_i64(), filter["to"].as_i64(), list(json!(ids(filter, "items"))), list(json!(strings(filter, "kinds"))), list(json!(ids(filter, "partners"))));
    let rows: Vec<(i64, String)> = db::all(cx.c, &sql, args, |r| Ok((r.get(0)?, r.get(1)?)))?;
    let words = s(filter, "memo").to_lowercase();
    let tags: Vec<String> = strings(filter, "tags").iter().map(|t| t.trim_start_matches('#').to_lowercase()).collect();
    let fits = |memo: &str| (words.is_empty() || memo.to_lowercase().contains(&words)) && (tags.is_empty() || tags_of(memo).iter().any(|t| tags.contains(&t.to_lowercase())));
    Ok(rows.into_iter().filter(|(_, memo)| fits(memo)).map(|(id, _)| id).collect())
}

pub fn list(cx: &Cx, args: &Value) -> Rpc {
    let all = matching(cx, &args["filter"], &s(args, "sort"))?;
    let (from, most) = (args["offset"].as_u64().unwrap_or(0) as usize, args["limit"].as_u64().unwrap_or(50).min(1000) as usize);
    let people = partners::references(cx.c)?;
    let sql = "SELECT t.id, t.kind, t.at, t.partner_id, t.memo, t.version, t.deleted_at IS NOT NULL, t.updated_at, t.initial,
        (SELECT COUNT(*) FROM tx_lines WHERE tx_id = t.id), (SELECT COALESCE(SUM(delta), 0) FROM tx_lines WHERE tx_id = t.id),
        (SELECT i.name FROM tx_lines l JOIN items i ON i.id = l.item_id WHERE l.tx_id = t.id ORDER BY l.pos LIMIT 1), (SELECT COUNT(*) FROM tx_files WHERE tx_id = t.id)
        FROM txs t WHERE t.id = ?1";
    let has = args["has"].as_i64().is_some_and(|id| all.contains(&id));
    let mut rows = vec![];
    for id in all.iter().skip(from).take(most) {
        rows.extend(db::one(cx.c, sql, [id], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?, "kind": r.get::<_, String>(1)?, "at": r.get::<_, i64>(2)?, "partner": r.get::<_, Option<i64>>(3)?.and_then(|p| people.get(&p)), "memo": r.get::<_, String>(4)?,
                "edited": r.get::<_, i64>(5)? > 1, "deleted": r.get::<_, bool>(6)?, "updated_at": r.get::<_, i64>(7)?, "initial": r.get::<_, bool>(8)?, "n": r.get::<_, i64>(9)?,
                "total": num::qty(r.get(10)?), "first": r.get::<_, Option<String>>(11)?.unwrap_or_default(), "files": r.get::<_, i64>(12)?,
            }))
        })?);
    }
    Ok(json!({ "total": all.len(), "rows": rows, "has": has }))
}
