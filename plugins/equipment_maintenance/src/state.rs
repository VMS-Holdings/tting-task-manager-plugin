//! What the screen reads: everything for the lists at once, and one record in full.
use crate::common::{Cx, PRICE, digits, id, number_or_null, prefs};
use crate::{alerts, assets, forecast, meters, names, orders, parts, requests, works};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::serde_json::{Value, json};

const SAMPLES: &[&str] = &["names", "assets", "requests", "works", "causes", "parts", "orders", "meters", "rules", "alerts"];

pub fn state(x: &Cx, _: &Value) -> Rpc {
    let p = prefs(x)?;
    let (requests, works, assets) = (requests::rows(x)?, works::rows(x)?, assets::rows(x)?);
    let (parts, orders, meters, alerts) = (parts::rows(x)?, orders::rows(x)?, meters::rows(x)?, alerts::rows(x)?);
    let count = |rows: &[Value], key: &str, is: Value| rows.iter().filter(|r| r[key] == is).count();
    let to_order = forecast::suggest(x, &json!({}))?["rows"].as_array().map_or(0, Vec::len);
    let empty = [&requests, &works, &assets, &parts, &orders, &meters].iter().all(|rows| rows.is_empty());
    let samples = SAMPLES.iter().map(|t| format!("SELECT count(*) AS n FROM {t} WHERE sample = 1")).collect::<Vec<_>>().join(" UNION ALL ");
    let trash = |table: &str, title: &str| {
        let number = if table == "works" { "number" } else { "NULL" };
        let sql = format!("SELECT id, {title}, deleted, {number} FROM {table} WHERE deleted IS NOT NULL ORDER BY deleted DESC, id DESC");
        db::all(x.c, &sql, [], |r| {
            let mut row = json!({ "id": r.get::<_, i64>(0)?, "deleted": r.get::<_, i64>(2)? });
            row[title] = json!(r.get::<_, String>(1)?);
            if let Some(number) = r.get::<_, Option<i64>>(3)? {
                row["number"] = json!(number);
            }
            Ok(row)
        })
    };
    Ok(json!({
        "rev": db::rev(x.c)?, "now": x.now, "today": x.today().to_string(),
        "empty": empty, "sample": db::count(x.c, &format!("SELECT sum(n) FROM ({samples})"), [])?,
        "prefs": { "me": p.me, "currency": p.currency, "digits": digits(&p.currency), "rate": number_or_null(p.rate, PRICE), "goal_between": p.goal_between,
            "goal_repair": p.goal_repair, "notices": p.notices, "view": p.view },
        "counts": {
            "requests": requests.iter().filter(|r| r["status"] == "pending" && r["read"] == false).count(), "late": count(&works, "late", json!(true)),
            "orders": count(&orders, "status", json!("waiting")), "alerts": count(&alerts, "status", json!("review")), "to_order": to_order,
        },
        "names": names::lists(x)?, "causes": names::choices(x)?, "views": names::views(x)?,
        "trash": { "works": trash("works", "title")?, "parts": trash("parts", "name")?, "assets": trash("assets", "name")? },
        "requests": requests, "works": works, "assets": assets, "parts": parts, "orders": orders, "meters": meters, "alerts": alerts,
    }))
}

pub fn rev(x: &Cx, _: &Value) -> Rpc {
    Ok(json!({ "rev": db::rev(x.c)? }))
}

pub fn detail(x: &Cx, a: &Value) -> Rpc {
    let id = id(a, "id")?;
    match a["kind"].as_str() {
        Some("request") => requests::detail(x, id),
        Some("work") => works::detail(x, id),
        Some("asset") => assets::detail(x, id),
        Some("part") => parts::detail(x, id),
        Some("order") => orders::detail(x, id),
        Some("meter") => meters::detail(x, id),
        Some("alert") => alerts::detail(x, id),
        _ => Err(user("bad.kind")),
    }
}

/// The answer to a save from a form that was opened before someone else changed the record.
pub fn clash(x: &Cx, a: &Value, kind: &str, id: i64, version: i64) -> Out<Option<Value>> {
    let stale = a["version"].as_i64().is_some_and(|v| v != version) && a["force"] != true;
    if stale { Ok(Some(json!({ "conflict": true, "now": detail(x, &json!({ "kind": kind, "id": id }))? }))) } else { Ok(None) }
}

/// Puts the fields of `more` into `row`.
pub fn add(row: &mut Value, more: Value) {
    if let (Some(row), Value::Object(more)) = (row.as_object_mut(), more) {
        row.extend(more);
    }
}
