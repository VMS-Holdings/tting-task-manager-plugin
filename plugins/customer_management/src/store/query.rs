//! Tables of records: which, in what order, and the page of them.
use super::filter::{Filter, Words, is_counted, value};
use super::rows::{self, Row, recs};
use super::stages::stages;
use super::{calc, id_of, ids_of, int};
use crate::cx::Cx;
use crate::fields::{self, KINDS, Type};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use std::cmp::Ordering;

const PAGE: i64 = 50;
/// An export reads its rows through `list` too.
const PAGE_TOP: i64 = 20_000;
const FOUND: i64 = 8;

/// The records of a kind that hold the words and pass the filter, worked out as far as the filter and `sort` need.
pub fn picked(cx: &Cx, c: &Connection, kind: &str, a: &Value, sort: &[Sort]) -> Out<Vec<Row>> {
    if !KINDS.contains(&kind) {
        return Err(user("error.not_found"));
    }
    let filter = Filter::read(cx, kind, &a["filter"])?;
    let mut rows = looked_for(cx, c, kind, &s(a, "q"))?;
    if filter.is_counted() || sort.iter().any(|s| is_counted(&s.key)) {
        calc::fill(cx, c, &mut rows)?;
    }
    rows.retain(|r| filter.fits(r));
    Ok(rows)
}

fn looked_for(cx: &Cx, c: &Connection, kind: &str, q: &str) -> Out<Vec<Row>> {
    let mut rows = rows::all(cx, c, kind)?;
    let words = Words::read(q);
    if words.is_empty() {
        return Ok(rows);
    }
    let stages = stages(c)?;
    let types: Vec<(&str, String)> = fields::DTYPE.iter().map(|t| (*t, cx.t(&format!("opt.dtype.{t}"), &[]).to_lowercase())).collect();
    rows.retain(|r| {
        let stage = r.stage(&stages).map(|s| s.name.to_lowercase());
        let dtype = types.iter().find(|t| Some(t.0) == r.text("dtype")).map(|t| t.1.clone());
        words.fit(r, &stage.into_iter().chain(dtype).collect::<Vec<_>>())
    });
    Ok(rows)
}

pub struct Sort {
    pub key: String,
    down: bool,
}

/// One `Sort` or a list of them. Fields the kind does not have are left out.
pub fn sorts(kind: &str, v: &Value) -> Vec<Sort> {
    let one = std::slice::from_ref(v);
    let all = v.as_array().map_or(one, Vec::as_slice);
    let read = |s: &Value| s["key"].as_str().filter(|k| fields::get(kind, k).is_some()).map(|k| Sort { key: k.into(), down: s["dir"] == "desc" });
    all.iter().filter_map(read).collect()
}

enum Key {
    Num(i64),
    Text(String),
}

/// Empty values come last in either direction. Equal ones go by name, then by when they were made.
pub fn order(c: &Connection, kind: &str, rows: Vec<Row>, sort: &[Sort]) -> Out<Vec<Row>> {
    let stages = stages(c)?;
    let key = |r: &Row, s: &Sort| -> Option<Key> {
        let v = value(r, &s.key);
        match fields::get(kind, &s.key).map(|f| f.ty) {
            Some(Type::Choice(all)) => all.iter().position(|o| Some(*o) == v.as_str()).map(|i| Key::Num(i as i64)),
            Some(Type::Stage) => stages.iter().position(|st| Some(st.id) == v.as_i64()).map(|i| Key::Num(i as i64)),
            Some(Type::Flag) => Some(Key::Num(i64::from(v == true))),
            _ => v.as_i64().map(Key::Num).or_else(|| v.as_str().map(|s| Key::Text(s.to_lowercase()))),
        }
    };
    let mut keyed: Vec<_> = rows.into_iter().map(|r| (sort.iter().map(|s| key(&r, s)).collect::<Vec<_>>(), r.name.to_lowercase(), r)).collect();
    keyed.sort_by(|a, b| {
        let by_keys = a.0.iter().zip(&b.0).zip(sort).map(|((x, y), s)| compare(x.as_ref(), y.as_ref(), s.down)).find(|o| o.is_ne());
        by_keys.unwrap_or_else(|| a.1.cmp(&b.1).then(a.2.created_at.cmp(&b.2.created_at)).then(a.2.id.cmp(&b.2.id)))
    });
    Ok(keyed.into_iter().map(|k| k.2).collect())
}

fn compare(a: Option<&Key>, b: Option<&Key>, down: bool) -> Ordering {
    let order = match (a, b) {
        (None, None) => return Ordering::Equal,
        (None, _) => return Ordering::Greater,
        (_, None) => return Ordering::Less,
        (Some(Key::Num(a)), Some(Key::Num(b))) => a.cmp(b),
        (Some(Key::Text(a)), Some(Key::Text(b))) => a.cmp(b),
        (Some(Key::Num(_)), _) => Ordering::Less,
        _ => Ordering::Greater,
    };
    if down { order.reverse() } else { order }
}

pub fn list(cx: &Cx, c: &Connection, a: &Value) -> Rpc {
    let kind = s(a, "kind");
    let sort = sorts(&kind, &a["sort"]);
    let mut rows = order(c, &kind, picked(cx, c, &kind, a, &sort)?, &sort)?;
    let ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
    let size = int(&a["size"]).unwrap_or(PAGE).clamp(1, PAGE_TOP) as usize;
    let from = (int(&a["page"]).unwrap_or(0).clamp(0, 1_000_000) as usize * size).min(rows.len());
    let page: Vec<Row> = rows.drain(from..(from + size).min(ids.len())).collect();
    Ok(json!({ "total": ids.len(), "ids": ids, "rows": recs(cx, c, page)? }))
}

/// The ids of `ids`, or of everything in the view `all: { kind, q, filter }`.
pub fn chosen(cx: &Cx, c: &Connection, a: &Value) -> Out<Vec<i64>> {
    let all = &a["all"];
    if !all.is_object() {
        return Ok(ids_of(&a["ids"]));
    }
    Ok(picked(cx, c, &s(all, "kind"), all, &[])?.iter().map(|r| r.id).collect())
}

pub fn find(cx: &Cx, c: &Connection, a: &Value) -> Rpc {
    let q = s(a, "q");
    let limit = int(&a["limit"]).unwrap_or(FOUND).clamp(1, 100) as usize;
    let mut not = ids_of(&a["not"]);
    not.extend(id_of(a, "not"));
    let mut out = json!({});
    for kind in KINDS {
        let asked = a["kinds"].as_array().is_none_or(|k| k.iter().any(|k| k == kind));
        let ids = match (asked, q.is_empty()) {
            (false, _) => vec![],
            (_, true) => recent(c, kind, &not, limit)?,
            _ => {
                let start = q.to_lowercase();
                let mut rows: Vec<Row> = looked_for(cx, c, kind, &q)?.into_iter().filter(|r| !not.contains(&r.id)).collect();
                rows.sort_by_cached_key(|r| (!r.name.to_lowercase().starts_with(&start), r.name.to_lowercase(), r.id));
                rows.iter().take(limit).map(|r| r.id).collect()
            }
        };
        out[kind] = json!(super::lite(cx, c, &ids)?);
    }
    Ok(out)
}

/// The ones made or edited last.
fn recent(c: &Connection, kind: &str, not: &[i64], limit: usize) -> Out<Vec<i64>> {
    let sql = "SELECT r.id FROM records r LEFT JOIN (SELECT record, max(at) AS at FROM history GROUP BY record) h ON h.record = r.id
        WHERE r.kind = ?1 AND r.deleted_at IS NULL AND r.id NOT IN (SELECT value FROM json_each(?2)) ORDER BY max(r.created_at, ifnull(h.at, 0)) DESC, r.id DESC LIMIT ?3";
    Ok(db::all(c, sql, (kind, super::list_of(not), limit as i64), |r| r.get(0))?)
}
