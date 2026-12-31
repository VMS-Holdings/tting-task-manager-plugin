//! What other plugins of the person already hold. It is only shown as something to take: nothing is kept until the person does.
use crate::check;
use crate::num::{TOP, stored};
use crate::parts;
use plugin_kit::App;
use plugin_kit::rpc::{Rpc, s};
use plugin_kit::serde_json::{Value, json};

const SHOWN: usize = 20;

/// Not installed, too old, turned off or too late all mean the same: nothing to show.
fn ask(app: &App, plugin: &str, method: &str, args: Value, list: &str) -> Vec<Value> {
    match app.host.plugin(plugin, method, args) {
        Ok(v) => v["result"][list].as_array().cloned().unwrap_or_default(),
        Err(e) => {
            eprintln!("{plugin} not read: {e}");
            vec![]
        }
    }
}

fn name(v: &Value) -> Option<&str> {
    v["name"].as_str().map(str::trim).filter(|n| !n.is_empty())
}

pub fn customers(app: &App, args: &Value) -> Rpc {
    let found = ask(app, "customer_management", "customer_management_companies", json!({ "q": s(args, "q"), "limit": SHOWN }), "companies");
    let items: Vec<Value> = found.iter().filter_map(|v| Some(json!({ "id": id(v)?, "name": name(v)? }))).take(SHOWN).collect();
    Ok(json!({ "items": items }))
}

fn id(v: &Value) -> Option<String> {
    v["id"].as_str().map(String::from).or_else(|| v["id"].as_i64().map(|n| n.to_string()))
}

/// Who works there today.
pub fn people(app: &App) -> Rpc {
    let today = parts::today(&app.db()?)?;
    let found = ask(app, "hr_records", "hr_records_own_staff", json!({}), "people");
    let mut items: Vec<&str> = found.iter().filter(|v| v["left"].as_str().is_none_or(|left| left >= today.as_str())).filter_map(name).collect();
    items.sort_unstable();
    items.dedup();
    Ok(json!({ "items": items }))
}

/// Purchase prices. They come without a currency, which the screen says.
pub fn prices(app: &App, args: &Value) -> Rpc {
    let q = check::text_of(&args["q"], 200)?.to_lowercase();
    let day = parts::today(&app.db()?)?;
    let found = ask(app, "inventory", "inventory_on_day", json!({ "day": day }), "items");
    let fits = |v: &Value| {
        let text = format!("{} {} {}", s(v, "name"), s(v, "detail"), s(v, "sku")).to_lowercase();
        q.split_whitespace().all(|w| text.contains(w))
    };
    let items: Vec<Value> = found.iter().filter(|v| fits(v)).filter_map(|v| {
        let price = v["price"].as_f64().and_then(|p| stored(p, 10_000.0)).filter(|p| (0..=TOP).contains(p))?;
        Some(json!({ "id": id(v)?, "name": name(v)?, "detail": s(v, "detail"), "price_e4": price }))
    }).take(SHOWN).collect();
    Ok(json!({ "items": items }))
}
