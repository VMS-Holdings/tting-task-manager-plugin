//! Reads what a person pasted. The model reads it, the code checks what the model said, and rules read it when the model does not
//! answer. Nothing is saved here.
mod log;
mod review;
mod rules;
mod sheet;
mod table;

pub use log::log;
pub use review::{checklist, order, summary};
pub use sheet::sheet;

use crate::app::App;
use crate::rpc::{Out, s, user};
use chrono::NaiveDate;
use serde_json::{Value, json};
use std::collections::HashMap;

const TEXT_TOP: usize = 12_000;
const TIMEOUT: u64 = 90;

fn text(args: &Value) -> Out<String> {
    let text = s(args, "text");
    match text.chars().count() {
        0 => Err(user("error.nothing")),
        n if n > TEXT_TOP => Err(user("error.too_long")),
        _ => Ok(text),
    }
}

/// The answer of the model, or nothing when rules have to do.
fn ask(app: &App, system: &str, input: &Value, schema: Value) -> Option<Value> {
    let answer = app.host.model_json(&app.model(), system, input, &schema, TIMEOUT);
    answer.inspect_err(|e| eprintln!("model: {e}")).ok().filter(Value::is_object)
}

fn object(props: Value) -> Value {
    let names: Vec<&String> = props.as_object().into_iter().flatten().map(|(k, _)| k).collect();
    json!({ "type": "object", "additionalProperties": false, "required": names, "properties": props })
}

fn list(items: Value, most: usize) -> Value {
    json!({ "type": "array", "maxItems": most, "items": items })
}

fn rows_of<'a>(answer: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> + use<'a> {
    answer[key].as_array().into_iter().flatten()
}

fn date(v: &Value) -> Option<NaiveDate> {
    v.as_str()?.parse().ok()
}

/// Languages that write the day before the month.
fn day_first(app: &App) -> bool {
    matches!(app.env().lang.as_str(), "es" | "fr" | "pt-BR")
}

/// Every row of a list method, however many pages it takes.
pub fn all(app: &App, method: &str, args: &Value) -> Out<Vec<Value>> {
    let mut args = if args.is_object() { args.clone() } else { json!({}) };
    let mut rows: Vec<Value> = vec![];
    loop {
        args["limit"] = json!(10_000);
        args["offset"] = json!(rows.len());
        let mut page = app.call(method, &args)?;
        let more = page["rows"].as_array_mut().map(std::mem::take).unwrap_or_default();
        let end = more.is_empty();
        rows.extend(more);
        if end || page["total"].as_u64().is_none_or(|n| rows.len() as u64 >= n) {
            return Ok(rows);
        }
    }
}

/// Each part of a tree with the names from the top down to it.
fn paths(tree: &[Value]) -> HashMap<i64, Vec<String>> {
    let by_id: HashMap<i64, &Value> = tree.iter().filter_map(|r| Some((r["id"].as_i64()?, r))).collect();
    let path = |id: i64| {
        let mut names = vec![];
        let mut at = by_id.get(&id);
        while let Some(row) = at.filter(|_| names.len() < 32) {
            names.insert(0, s(row, "name"));
            at = row["parent"].as_i64().and_then(|p| by_id.get(&p));
        }
        names
    };
    by_id.keys().map(|id| (*id, path(*id))).collect()
}
