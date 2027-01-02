//! Categories offered for expenses: from the model, else from the rule of the shop and what was chosen there last.
use crate::app::App;
use crate::ask;
use crate::model::{self, Data, Expense};
use crate::rpc::{Rpc, user};
use crate::words;
use serde_json::{Value, json};
use std::collections::HashMap;

const MOST: usize = 500;

/// Category last chosen by a person for each shop.
fn last_choices(d: &Data) -> HashMap<String, i64> {
    let mut all: Vec<&Expense> = d.expenses.iter().filter(|e| e.trashed_at.is_none() && e.category_by != "model").collect();
    all.sort_by_key(|e| (e.updated_at, e.id));
    all.into_iter().filter_map(|e| Some((words::tidy(&e.shop), e.category.filter(|c| d.category(*c).is_some_and(|c| d.is_on(c)))?))).collect()
}

struct Wanted {
    id: i64,
    shop: String,
    row: Value,
}

pub fn suggest(app: &App, args: &Value) -> Rpc {
    let env = app.env();
    let d = app.read(|a| a.data())?;
    let last = last_choices(&d);
    let last_name = |shop: &str| last.get(&words::tidy(shop)).map(|c| d.full_name(*c));
    let mut wanted = vec![];
    if args["draft"].is_object() {
        let v = &args["draft"];
        let text = |k: &str| crate::expenses::clip(v[k].as_str().unwrap_or_default(), 200);
        let shop = text("shop");
        let row = json!({ "id": 0, "shop": shop, "kind": text("kind"), "amount": env.money_with(v["amount"].as_i64().unwrap_or(0), v["currency"].as_str().unwrap_or(&d.base)),
            "time": text("time"), "memo": text("memo"), "last": last_name(&shop) });
        wanted.push(Wanted { id: 0, shop, row });
    }
    for e in model::ids(args, "ids").iter().filter_map(|id| d.expense(*id)).take(MOST) {
        let row = json!({ "id": e.id, "shop": e.shop, "kind": e.kind, "amount": env.money_with(e.amount, &e.currency), "time": e.time, "memo": e.memo, "last": last_name(&e.shop) });
        wanted.push(Wanted { id: e.id, shop: e.shop.clone(), row });
    }
    if wanted.is_empty() {
        return Err(user("error.nothing"));
    }
    let on: Vec<Value> = d.categories.iter().filter(|c| d.is_on(c)).map(|c| json!({ "id": c.id, "name": d.full_name(c.id) })).collect();
    let rows: Vec<Value> = wanted.iter().map(|w| w.row.clone()).collect();
    let said = ask::categories(app, &rows, &on);
    let by = if said.is_some() { "model" } else { "rules" };
    let mut said: HashMap<i64, Vec<(i64, String)>> = said.unwrap_or_default().into_iter().collect();
    let list: Vec<Value> = wanted
        .iter()
        .map(|w| {
            let mut picks: Vec<Value> = vec![];
            let mut add = |id: i64, why: String, from: &str| {
                if picks.len() < 3 && d.category(id).is_some_and(|c| d.is_on(c)) && !picks.iter().any(|p| p["category"] == id) {
                    picks.push(json!({ "category": id, "why": why, "from": from }));
                }
            };
            let rule = d.rule_for(&w.shop).and_then(|r| r.category);
            if let Some(id) = rule {
                add(id, env.t("pick.rule", &[]), "rule");
            }
            for (id, why) in said.remove(&w.id).unwrap_or_default() {
                add(id, if why.is_empty() { env.t("pick.model", &[]) } else { why }, "model");
            }
            if let Some(id) = last.get(&words::tidy(&w.shop)) {
                add(*id, env.t("pick.last", &[]), "last");
            }
            json!({ "id": w.id, "picks": picks })
        })
        .collect();
    Ok(json!({ "by": by, "list": list }))
}
