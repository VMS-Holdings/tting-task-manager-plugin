//! What an edit changed, as `[{ path, old, new }]`, and taking it back cell by cell.
use crate::shape::{self, Shape};
use crate::val::{at, find, holder, list_mut, rows, same, text};
use plugin_kit::serde_json::{Value, json};

/// The order of the rows of a list, beside the rows themselves.
const ORDER: &str = "@order";

/// Rows a path can name.
fn named(v: &Value) -> bool {
    v.as_array().is_some_and(|a| a.iter().all(|r| r["id"].is_string()))
}

fn ids(v: &Value) -> Value {
    rows(v).iter().map(|r| r["id"].clone()).collect()
}

/// An amount is one cell.
fn is_money(v: &Value) -> bool {
    v.as_object().is_some_and(|o| o.contains_key("v") && o.contains_key("cur"))
}

pub fn diff(old: &Value, new: &Value) -> Vec<Value> {
    let mut out = vec![];
    walk(old, new, "", &mut out);
    out
}

fn walk(old: &Value, new: &Value, path: &str, out: &mut Vec<Value>) {
    if same(old, new) {
        return;
    }
    let to = |k: &str| if path.is_empty() { k.to_string() } else { format!("{path}/{k}") };
    match (old, new) {
        (Value::Object(a), Value::Object(b)) if !is_money(old) && !is_money(new) => {
            for k in a.keys().chain(b.keys().filter(|k| !a.contains_key(*k))) {
                walk(a.get(k).unwrap_or(&Value::Null), b.get(k).unwrap_or(&Value::Null), &to(k), out);
            }
        }
        (Value::Array(a), Value::Array(b)) if (!a.is_empty() || !b.is_empty()) && named(old) && named(new) => {
            for r in a {
                walk(r, find(new, text(&r["id"])).unwrap_or(&Value::Null), &to(text(&r["id"])), out);
            }
            for r in b.iter().filter(|r| find(old, text(&r["id"])).is_none()) {
                walk(&Value::Null, r, &to(text(&r["id"])), out);
            }
            if ids(old) != ids(new) {
                out.push(json!({ "path": to(ORDER), "old": ids(old), "new": ids(new) }));
            }
        }
        _ => out.push(json!({ "path": path, "old": old, "new": new })),
    }
}

/// Puts `value` at a path. A row that is not there is added, and null takes a row or a name away. False when there is no such place.
pub fn put(root: &'static Shape, body: &mut Value, path: &str, value: &Value) -> bool {
    let named_place = shape::at(root, path).is_some_and(|(_, named)| named);
    let Some((o, last)) = holder(body, path) else { return false };
    if let Some(list) = o.as_array_mut() {
        let place = list.iter().position(|r| r["id"] == last);
        match (place, value.is_null()) {
            (Some(i), true) => drop(list.remove(i)),
            (Some(i), false) => list[i] = value.clone(),
            (None, true) => {}
            (None, false) => list.push(value.clone()),
        }
        return true;
    }
    let Some(o) = o.as_object_mut() else { return false };
    if value.is_null() && named_place { drop(o.remove(last)) } else { drop(o.insert(last.into(), value.clone())) }
    true
}

/// Sorts the rows as they were; what came since stays behind the row it follows.
fn order(body: &mut Value, dir: &str, wanted: &Value) {
    let Some((o, last)) = holder(body, dir) else { return };
    let o = if o.is_array() { return } else { list_mut(o, last) };
    let mut rank = -1;
    let mut keyed: Vec<(i64, Value)> = vec![];
    for r in o.drain(..) {
        rank = rows(wanted).iter().position(|i| *i == r["id"]).map_or(rank, |i| i as i64);
        keyed.push((rank, r));
    }
    keyed.sort_by_key(|(k, _)| *k);
    o.extend(keyed.into_iter().map(|(_, r)| r));
}

/// Puts back (`back`) or does again what an edit changed. A cell somebody changed since stays; how many did is the answer.
pub fn apply(root: &'static Shape, body: &mut Value, changes: &[Value], back: bool) -> usize {
    let (from, to) = if back { ("new", "old") } else { ("old", "new") };
    let mut skipped = 0;
    for c in changes {
        let path = text(&c["path"]);
        if path.ends_with(ORDER) {
            continue;
        }
        if !same(at(body, path), &c[from]) || !put(root, body, path, &c[to]) {
            skipped += 1;
        }
    }
    for c in changes {
        if let Some(dir) = text(&c["path"]).strip_suffix(ORDER) {
            order(body, dir.trim_end_matches('/'), &c[to]);
        }
    }
    skipped
}

/// What somebody else changed since `old` was read, of the cells `new` changes; the others go into `now`.
pub fn merge(root: &'static Shape, now: &Value, old: &Value, new: &Value) -> Result<Value, Vec<Value>> {
    let mine = diff(old, new);
    let clash: Vec<Value> = mine.iter().filter(|c| !text(&c["path"]).ends_with(ORDER)).filter(|c| !same(at(now, text(&c["path"])), &c["old"]) && !same(at(now, text(&c["path"])), &c["new"])).map(|c| json!({ "path": c["path"], "now": at(now, text(&c["path"])) })).collect();
    if !clash.is_empty() {
        return Err(clash);
    }
    let mut out = now.clone();
    let left: Vec<Value> = mine.into_iter().filter(|c| text(&c["path"]).ends_with(ORDER) || same(at(now, text(&c["path"])), &c["old"])).collect();
    apply(root, &mut out, &left, false);
    Ok(out)
}
