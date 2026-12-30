//! Which contracts a filter lets through. Lists, alerts and rules all use it.
use crate::app::Cx;
use crate::contracts::{Contract, no, status};
use crate::db::one;
use crate::rpc::s;
use crate::{contracts, dates};
use chrono::{Local, NaiveDate, TimeZone};
use serde_json::Value;

/// `folder` itself or one right under it. None is every folder.
pub fn in_folder(x: &Cx, folder: Option<i64>, c: &Contract) -> bool {
    let Some(id) = folder else { return true };
    c.folder == id || one(x.c, "SELECT parent FROM folders WHERE id = ?1", [c.folder], |r| r.get::<_, Option<i64>>(0)).ok().flatten().flatten() == Some(id)
}

/// The day a moment falls on, on this computer.
pub fn day_of(at: i64) -> Option<NaiveDate> {
    Local.timestamp_millis_opt(at).single().map(|t| t.date_naive())
}

/// Kind of a key and what the contract has there.
fn held(x: &Cx, key: &str, c: &Contract) -> (String, String) {
    let is = |kind: &str, v: String| (kind.to_string(), v);
    match key {
        "name" => is("text", c.name.clone()),
        "no" => is("text", no(c.id)),
        "folder" => is("folder", c.folder.to_string()),
        "type" => is("same", c.type_.to_string()),
        "status" => is("same", status(c, x.today).into()),
        "created" => is("date", day_of(c.created).map(dates::iso).unwrap_or_default()),
        _ => {
            let value = c.vals.get(key).map(|v| v.value.clone()).unwrap_or_default();
            let basic = crate::fields::BASIC.iter().find(|b| b.0 == key).map(|b| b.1.to_string());
            let kind = basic.or_else(|| one(x.c, "SELECT kind FROM fields WHERE 'f' || id = ?1", [key], |r| r.get(0)).ok().flatten());
            match kind {
                Some(kind) => (if kind == "choice" || kind == "check" { "same".into() } else { kind }, value),
                // The field is gone: nothing fits, not even `empty`.
                None => is("", String::new()),
            }
        }
    }
}

fn line(x: &Cx, l: &Value, c: &Contract) -> bool {
    let (op, a, b) = (s(l, "op"), s(l, "value"), s(l, "value2"));
    let (kind, v) = held(x, &s(l, "key"), c);
    if kind.is_empty() {
        return false;
    }
    if op == "empty" {
        return v.is_empty();
    }
    if v.is_empty() {
        return false;
    }
    match kind.as_str() {
        "folder" => op == "is" && a.parse().is_ok_and(|id| in_folder(x, Some(id), c)),
        "same" => op == "is" && v == a,
        "text" => {
            let (v, a) = (v.to_lowercase(), a.to_lowercase());
            if op == "has" { !a.is_empty() && v.contains(&a) } else { op == "is" && v == a }
        }
        "date" => {
            let (Some(v), a, b) = (dates::parse(&v), dates::parse(&a), dates::parse(&b)) else { return false };
            match op.as_str() {
                "between" => between(v, a, b),
                "is" => a == Some(v),
                "after" => a.is_some_and(|a| v > a),
                "before" => a.is_some_and(|a| v < a),
                "from" => a.is_some_and(|a| v >= a),
                "until" => a.is_some_and(|a| v <= a),
                _ => false,
            }
        }
        _ => {
            let (Ok(v), a, b) = (v.parse::<f64>(), a.parse::<f64>().ok(), b.parse::<f64>().ok()) else { return false };
            match op.as_str() {
                "between" => between(v, a, b),
                "is" => a == Some(v),
                "over" => a.is_some_and(|a| v > a),
                "under" => a.is_some_and(|a| v < a),
                _ => false,
            }
        }
    }
}

/// Both ends count. One end alone is enough.
fn between<T: PartialOrd>(v: T, a: Option<T>, b: Option<T>) -> bool {
    (a.is_some() || b.is_some()) && a.is_none_or(|a| v >= a) && b.is_none_or(|b| v <= b)
}

pub fn fits(x: &Cx, filter: &Value, c: &Contract) -> bool {
    let Some(items) = filter["items"].as_array().filter(|i| !i.is_empty()) else { return true };
    let fit = |i: &Value| if i["items"].is_array() { fits(x, i, c) } else { line(x, i, c) };
    if filter["all"] == false { items.iter().any(fit) } else { items.iter().all(fit) }
}

/// What every list may be narrowed by: `folder`, `type`, `filter`.
pub fn narrowed(x: &Cx, a: &Value, c: &contracts::Contract) -> bool {
    in_folder(x, a["folder"].as_i64(), c) && a["type"].as_i64().is_none_or(|t| t == c.type_) && fits(x, &a["filter"], c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contracts::tests::{app, made};
    use serde_json::json;

    #[test]
    fn lets_through_what_fits() {
        let a = app("ko");
        let folder = a.call("folders.add", &json!({ "name": "영업" })).unwrap()["id"].clone();
        let low = a.call("folders.add", &json!({ "name": "국내", "parent": folder })).unwrap()["id"].clone();
        let full = made(&a, "Design 계약", &[("party", "모아디자인"), ("amount", "1000"), ("starts", "2026-01-01"), ("ends", "2099-12-31"), ("auto", "0")]);
        a.call("contracts.move", &json!({ "ids": [full], "to": low })).unwrap();
        let bare = made(&a, "빈 계약", &[]);
        let fit = |f: Value| {
            let rows = a.call("contracts.list", &json!({ "state": "ok", "filter": f, "sort": [{ "key": "no", "dir": "up" }] })).unwrap()["rows"].clone();
            rows.as_array().unwrap().iter().map(|r| r["id"].as_i64().unwrap()).collect::<Vec<_>>()
        };
        let one = |key: &str, op: &str, value: &str, value2: &str| fit(json!({ "all": true, "items": [{ "key": key, "op": op, "value": value, "value2": value2 }] }));
        for (key, op, a, b, hit) in [
            ("ends", "between", "2099-12-31", "2099-12-31", true),
            ("ends", "between", "2099-01-01", "", true),
            ("ends", "between", "", "2099-12-30", false),
            ("ends", "between", "", "", false),
            ("ends", "is", "2099-12-31", "", true),
            ("ends", "after", "2099-12-31", "", false),
            ("ends", "from", "2099-12-31", "", true),
            ("ends", "before", "2099-12-31", "", false),
            ("ends", "until", "2099-12-31", "", true),
            ("amount", "is", "1000", "", true),
            ("amount", "over", "1000", "", false),
            ("amount", "under", "1000.5", "", true),
            ("amount", "between", "1", "1000", true),
            ("party", "has", "디자", "", true),
            ("party", "is", "모아", "", false),
            ("name", "has", "design", "", true),
            ("status", "is", "past", "", false),
            ("auto", "is", "0", "", true),
            ("auto", "is", "1", "", false),
            ("folder", "is", &folder.to_string(), "", true),
            ("folder", "is", &low.to_string(), "", true),
            ("f77", "is", "x", "", false),
            ("amount", "has", "1", "", false),
        ] {
            assert_eq!(one(key, op, a, b), if hit { vec![full] } else { vec![] }, "{key} {op} {a} {b}");
        }
        assert_eq!(one("amount", "empty", "", ""), [bare]);
        assert_eq!(one("status", "is", "on", ""), [full, bare]);
        assert!(one("f77", "empty", "", "").is_empty());
        assert_eq!(fit(json!({ "all": true, "items": [] })), [full, bare]);
        let (rich, none) = (json!({ "key": "amount", "op": "over", "value": "10" }), json!({ "key": "party", "op": "empty" }));
        assert_eq!(fit(json!({ "all": false, "items": [rich, none] })), [full, bare]);
        assert!(fit(json!({ "all": true, "items": [rich, none] })).is_empty());
        assert_eq!(fit(json!({ "all": true, "items": [rich, { "all": false, "items": [none, rich] }] })), [full]);
    }
}
