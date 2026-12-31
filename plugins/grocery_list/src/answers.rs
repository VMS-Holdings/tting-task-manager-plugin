//! What the tools of the assistant that only read answer with.
use crate::acts::{done, text};
use crate::rpc::{Rpc, s};
use crate::store::{Ctx, NAME_MAX};
use crate::tools::{AISLES, PURCHASES, SUGGESTIONS, VIEW, tell};
use crate::{aisles, check, day, due, list};
use serde_json::{Value, json};
use std::collections::HashMap;

/// A row without what only the screen needs.
pub fn shown(mut v: Value) -> Value {
    if let Some(o) = v.as_object_mut() {
        o.remove("key");
        o.remove("rev");
    }
    v
}

fn rows(v: &Value) -> Vec<Value> {
    v.as_array().into_iter().flatten().cloned().map(shown).collect()
}

pub fn of(x: &Ctx, name: &str, args: &Value) -> Rpc {
    match name {
        VIEW => view(x),
        PURCHASES => purchases(x, text(&args["name"], "name", NAME_MAX)?),
        SUGGESTIONS => suggestions(x),
        AISLES => all_aisles(x),
        _ => bought(x, args),
    }
}

fn view(x: &Ctx) -> Rpc {
    let state = list::state(x)?;
    let names: HashMap<String, String> = aisles::all(x)?.into_iter().map(|a| (a.id, a.name)).collect();
    let mut to_buy = rows(&state["to_buy"]);
    for i in &mut to_buy {
        i["aisle_name"] = json!(i["aisle"].as_str().and_then(|id| names.get(id)));
    }
    let mut said = format!("{} to buy.", to_buy.len());
    if state["sample"] != 0 {
        said += " Some of it is a made-up sample.";
    }
    done(said, json!({ "today": state["today"], "to_buy": to_buy, "copy": state["copy"], "sample": state["sample"], "writing": writing(x)? }))
}

/// What is in the box and below it, or null when there is nothing.
fn writing(x: &Ctx) -> Rpc {
    let (written, preview) = x.draft()?;
    let rows = check::Preview::read(x, &preview).map(|p| p.rows).unwrap_or_default();
    if written.trim().is_empty() && rows.is_empty() {
        return Ok(Value::Null);
    }
    Ok(json!({ "text": written, "rows": rows.iter().map(|r| json!({ "name": r.name, "qty": r.qty, "note": r.note, "chosen": r.on })).collect::<Vec<_>>() }))
}

fn purchases(x: &Ctx, name: Option<String>) -> Rpc {
    let state = list::state(x)?;
    let bought = rows(&state["bought"]);
    let mut said = format!("{} different things bought lately.", bought.len());
    let mut out = json!({ "today": state["today"], "bought": bought, "sample": state["sample"] });
    if let Some(name) = name.filter(|n| !n.is_empty()) {
        let key = x.key(&name);
        let past = due::history(x, Some(&key))?.remove(&key);
        let days: Vec<String> = past.iter().flat_map(|b| b.days.iter().rev()).map(|d| day::write(*d)).collect();
        let name = due::name(x, &key).unwrap_or(name);
        said += &format!(" {name}: bought on {} days.", days.len());
        out["thing"] = json!({ "name": name, "on_list": !x.listed_of(&key)?.is_empty(), "days": days, "gap": past.as_ref().and_then(|b| b.gap), "last_qty": past.map(|b| b.qty) });
    }
    done(said, out)
}

fn suggestions(x: &Ctx) -> Rpc {
    let state = list::state(x)?;
    let resting: Vec<Value> = x
        .things()?
        .into_iter()
        .filter(|t| !t.never)
        .filter_map(|t| Some(json!({ "name": t.name, "until": t.rest_until.filter(|u| *u > day::write(x.now.today))? })))
        .collect();
    let (due, never) = (rows(&state["due"]), rows(&state["never"]));
    let said = format!("{} due to buy again, {} resting, {} never suggested.", due.len(), resting.len(), never.len());
    done(said, json!({ "today": state["today"], "due": due, "resting": resting, "never": never }))
}

fn all_aisles(x: &Ctx) -> Rpc {
    let to_buy = x.listed()?;
    let of = |id: &str| to_buy.iter().filter(|i| i.aisle == id).count();
    let all: Vec<Value> = aisles::all(x)?.iter().map(|a| json!({ "id": a.id, "name": a.name, "to_buy": of(&a.id) })).collect();
    done(format!("{} aisles.", all.len()), json!({ "aisles": all }))
}

fn bought(x: &Ctx, args: &Value) -> Rpc {
    let found = list::bought_in(x, &s(args, "month")).map_err(|f| if f.1 == "error.failed" { tell("`month` must be YYYY-MM") } else { f })?;
    done(format!("{} things bought in {}.", found["rows"].as_array().map_or(0, Vec::len), s(&found, "month")), found)
}
