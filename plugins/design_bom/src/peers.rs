//! What other plugins already keep, as suggestions. Without them, or without an answer, there is nothing to suggest.
use crate::app::Cx;
use crate::model;
use plugin_kit::rpc::{Out, Rpc, s};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, db};
use std::collections::HashSet;

const STOCK: &str = "inventory";
const SHOWN: usize = 5;
const PEOPLE: usize = 10;
const EXT_TOP: usize = 25;
const TEXT_TOP: usize = 120;

fn text(v: &Value) -> String {
    match v {
        Value::String(t) => t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(TEXT_TOP).collect(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn asked(app: &App, id: &str, method: &str, args: Value) -> Value {
    app.host.plugin(id, method, args).inspect_err(|e| eprintln!("{id}: {e}")).unwrap_or(Value::Null)
}

/// `ask.stock`: things of the stock whose name fits, with what taking one over would mean here.
pub fn stock(app: &App, a: &Value) -> Rpc {
    let q = s(a, "q");
    if q.chars().count() < 2 {
        return Ok(json!({ "rows": [] }));
    }
    let answer = asked(app, STOCK, "inventory_own_items", json!({ "text": q, "limit": SHOWN }));
    let c = app.db()?;
    let cx = Cx::new(app, &c, "me");
    let mut rows = vec![];
    for r in answer["result"]["items"].as_array().into_iter().flatten().take(SHOWN) {
        let (id, name, sku) = (text(&r["id"]), text(&r["name"]), text(&r["sku"]));
        if id.is_empty() || name.is_empty() {
            continue;
        }
        let taken: Option<i64> = db::one(&c, "SELECT id FROM items WHERE src_plugin = ?1 AND src_id = ?2 ORDER BY id LIMIT 1", (STOCK, &id), |r| r.get(0))?;
        let used = !sku.is_empty() && db::count(&c, "SELECT count(*) FROM items WHERE trim(ext) <> '' AND lower(trim(ext)) = lower(trim(?1))", [&sku])? > 0;
        let note = if sku.chars().count() > EXT_TOP { Some("long") } else { used.then_some("used") };
        let taken = taken.and_then(|id| model::brief(&cx, id).ok());
        rows.push(json!({ "id": id, "name": name, "detail": text(&r["detail"]), "sku": sku, "taken": taken, "sku_note": note }));
    }
    Ok(json!({ "rows": rows }))
}

fn before(app: &App) -> Out<Vec<String>> {
    let sql = "SELECT a.name FROM approvers a JOIN changes c ON c.id = a.change WHERE a.me = 0 AND c.sample = 0 GROUP BY a.name ORDER BY max(c.updated) DESC, a.name";
    Ok(db::all(&app.db()?, sql, [], |r| r.get(0))?)
}

/// `ask.people`: who approved here before, and who works here by the records of the staff.
pub fn people(app: &App, a: &Value) -> Rpc {
    let q = s(a, "q").to_lowercase();
    let today = model::today();
    let answer = asked(app, "hr_records", "hr_records_own_staff", json!({}));
    let staff: Vec<(String, String)> = answer["result"]["people"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["left"].as_str().is_none_or(|left| left >= today.as_str()))
        .map(|p| (text(&p["name"]), text(&p["dept"])))
        .filter(|(n, _)| !n.is_empty())
        .collect();
    let mut seen = HashSet::new();
    let mut rows = vec![];
    for name in before(app)? {
        let dept = staff.iter().find(|(n, _)| *n == name).map(|(_, d)| d.clone()).unwrap_or_default();
        rows.push((name, dept, "before"));
    }
    rows.extend(staff.into_iter().map(|(n, d)| (n, d, "staff")));
    rows.retain(|(n, d, _)| n.to_lowercase().contains(&q) && seen.insert((n.clone(), d.clone())));
    let rows: Vec<Value> = rows.into_iter().take(PEOPLE).map(|(name, dept, from)| json!({ "name": name, "dept": dept, "from": from })).collect();
    Ok(json!({ "rows": rows }))
}
