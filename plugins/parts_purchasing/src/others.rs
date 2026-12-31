//! What other plugins give here. Nothing of it is saved until the person takes it.
use plugin_kit::rpc::{Rpc, s};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, db};

const STOCK: &str = "inventory";
const SHOWN: usize = 5;

/// Items of the Inventory plugin that fit what is being typed, without those taken over before.
pub fn suggest(app: &App, args: &Value) -> Rpc {
    let text = s(args, "text");
    if text.chars().count() < 2 {
        return Ok(json!({ "items": [] }));
    }
    let answer = match app.host.plugin(
        STOCK,
        "inventory_own_items",
        json!({ "text": text, "limit": 20 }),
    ) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{STOCK} not read: {e}");
            return Ok(json!({ "items": [] }));
        }
    };
    let taken: Vec<String> = db::all(
        &app.db()?,
        "SELECT from_id FROM parts WHERE from_plugin = ?1 AND from_id IS NOT NULL",
        [STOCK],
        |r| r.get(0),
    )?;
    let id = |i: &Value| {
        i["id"]
            .as_str()
            .map_or_else(|| i["id"].to_string(), String::from)
    };
    let items: Vec<Value> = answer["result"]["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|i| !i["id"].is_null() && !s(i, "name").is_empty() && !taken.contains(&id(i)))
        .take(SHOWN)
        .map(|i| json!({ "id": i["id"], "name": s(i, "name"), "detail": s(i, "detail"), "sku": s(i, "sku") }))
        .collect();
    Ok(json!({ "items": items }))
}
