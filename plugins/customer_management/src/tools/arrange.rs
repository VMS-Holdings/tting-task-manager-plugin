//! Views, stages, settings and owners.
use super::plain::{change, cx, filter, ids, stage, store_run};
use super::read::{conditions, sorting};
use crate::fields::{CURRENCY, KINDS, REQUIRABLE};
use plugin_kit::db;
use plugin_kit::rpc::Out;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{Act, Asked, Edit, Plan, tell};

pub const ARRANGE: Edit = Edit {
    name: "customer_management_arrange",
    does: "Sets up the customer list: saved views, the stages of a deal, settings and the names of owners. customer_management_setup shows how it is now.",
    props,
    acts: &[
        Act { name: "view", does: "Saves a view, or changes the one with the id `view`. Every argument but `kind` is optional for a change.", needs: &["view", "kind", "name", "where", "sort", "columns", "layout"], asks: false, covers: &["view.save"] },
        Act { name: "view_order", does: "Puts the views of a kind in the order of `views`.", needs: &["kind", "views"], asks: false, covers: &["view.order"] },
        Act { name: "view_remove", does: "Removes a saved view. The records stay.", needs: &["view"], asks: true, covers: &["view.remove"] },
        Act { name: "stage_add", does: "Adds a stage in front of `before`, or as the last open one.", needs: &["name", "prob", "color", "required", "before"], asks: false, covers: &["stages.save"] },
        Act { name: "stage_edit", does: "Changes the name, chance, color or required fields of a stage. Won and lost keep their chance.", needs: &["stage", "name", "prob", "color", "required"], asks: false, covers: &[] },
        Act { name: "stage_order", does: "Puts the open stages in the order of `stages`, all of them by name.", needs: &["stages"], asks: false, covers: &[] },
        Act { name: "stage_remove", does: "Removes an open stage that has no deals.", needs: &["stage"], asks: true, covers: &[] },
        Act { name: "settings", does: "Changes the user's own name, the usual closing day of a new deal, or whether contacts are linked by their email domain.", needs: &["me", "close_rule", "auto_link"], asks: false, covers: &["settings.save"] },
        Act { name: "currency", does: "Changes the currency. The numbers stay as they are.", needs: &["currency"], asks: true, covers: &[] },
        Act { name: "owner_add", does: "Adds a name to the owners.", needs: &["name"], asks: false, covers: &["owner.add"] },
        Act { name: "owner_remove", does: "Takes a name off the owners. Records keep it.", needs: &["name"], asks: false, covers: &["owner.remove"] },
    ],
};

fn props() -> Value {
    let currencies: Vec<&str> = CURRENCY.iter().map(|c| c.0).collect();
    json!({
        "view": { "type": "integer" }, "views": { "type": "array", "items": { "type": "integer" } }, "kind": { "type": "string", "enum": KINDS }, "name": { "type": "string" },
        "where": conditions(), "sort": sorting(), "columns": { "type": "array", "items": { "type": "string" }, "description": "Fields, in order." }, "layout": { "type": "string", "enum": ["table", "board"] },
        "stage": { "type": "string", "description": "Its name now." }, "stages": { "type": "array", "items": { "type": "string" } }, "before": { "type": "string", "description": "Optional: the name of a stage." },
        "prob": { "type": "integer", "minimum": 0, "maximum": 100 }, "color": { "type": "integer", "minimum": 1, "maximum": 8, "description": "Optional." },
        "required": { "type": "array", "items": { "type": "string", "enum": REQUIRABLE }, "description": "Optional: fields a deal needs to come here." },
        "me": { "type": ["string", "null"] }, "close_rule": { "type": "object", "additionalProperties": false, "required": ["how"], "properties": { "how": { "type": "string", "enum": ["month_end", "next_month_end", "days", "none"] }, "days": { "type": "integer" } } },
        "auto_link": { "type": "boolean" }, "currency": { "type": "string", "enum": currencies },
    })
}

/// Those of `keys` that were given.
fn given(args: &Value, keys: &[&str]) -> Value {
    keys.iter().filter_map(|k| Some((k.to_string(), args.get(*k)?.clone()))).collect::<plugin_kit::serde_json::Map<String, Value>>().into()
}

pub fn plan(a: &Asked) -> Out<Plan> {
    let (cx, c, args) = (cx(a.app), a.db, a.args);
    let quiet = |method: &'static str, ask: Value, said: &str| Ok(Plan::quiet(change(a.app, method, ask, said)));
    match a.action {
        "view" => {
            let mut ask = given(args, &["kind", "name", "sort", "columns", "layout"]);
            if let Some(view) = args["view"].as_i64() {
                ask["id"] = json!(view);
                ask["kind"] = json!(view_of(a, view)?.0);
            }
            if !args["where"].is_null() {
                ask["filter"] = filter(&cx, c, ask["kind"].as_str().unwrap_or_default(), &args["where"])?;
            }
            quiet("view.save", ask, "Saved the view.")
        }
        "view_order" => quiet("view.order", json!({ "kind": args["kind"], "ids": ids(&args["views"]) }), "Ordered the views."),
        "view_remove" => {
            let view = args["view"].as_i64().ok_or_else(|| tell("`view` must be an id of customer_management_setup."))?;
            let (kind, name) = view_of(a, view)?;
            let rows = vec![(a.t("card.view", &[]), name.clone()), (a.t("card.of", &[]), a.t(&format!("kind.{kind}"), &[]))];
            Ok(Plan::card(a.t("card.view_remove", &[]), rows, &(view, name), change(a.app, "view.remove", json!({ "id": view }), "Removed the view.")))
        }
        "stage_add" | "stage_edit" | "stage_order" | "stage_remove" => stages(a),
        "settings" => {
            let ask = given(args, &["me", "close_rule", "auto_link"]);
            if ask == json!({}) {
                return Err(tell("Give `me`, `close_rule` or `auto_link`."));
            }
            quiet("settings.save", ask, "Changed the settings.")
        }
        "currency" => {
            let new = args["currency"].as_str().filter(|n| CURRENCY.iter().any(|c| c.0 == *n)).ok_or_else(|| tell("`currency` must be one of those listed."))?;
            let now = crate::store::currency(&cx, c);
            let n = db::count(c, "SELECT count(*) FROM records WHERE amount IS NOT NULL", [])?;
            let shown = |code: &str| a.t(&format!("opt.currency.{code}"), &[]);
            let rows = vec![(a.t("card.currency", &[]), format!("{} → {}", shown(&now), shown(new))), (a.t("card.with_amount", &[]), n.to_string()), (a.t("card.note", &[]), a.t("card.currency_note", &[]))];
            Ok(Plan::card(a.t("card.currency_change", &[]), rows, &(now, new, n), change(a.app, "settings.save", json!({ "currency": new }), "Changed the currency.")))
        }
        "owner_add" => quiet("owner.add", json!({ "name": args["name"] }), "Added the owner."),
        _ => quiet("owner.remove", json!({ "name": args["name"] }), "Took the name off the owners."),
    }
}

/// The kind and the name of a view.
fn view_of(a: &Asked, id: i64) -> Out<(String, String)> {
    let row = db::one(a.db, "SELECT kind, name, builtin FROM views WHERE id = ?1", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?)))?;
    let (kind, name, builtin) = row.ok_or_else(|| tell(format!("There is no view {id}. customer_management_setup lists them.")))?;
    let name = builtin.filter(|_| name.is_empty()).map_or(name, |b| a.t(&format!("view.{b}"), &[]));
    Ok((kind, name))
}

/// The store takes the whole list of stages, so each action makes a new one from the old.
fn stages(a: &Asked) -> Out<Plan> {
    let (c, args) = (a.db, a.args);
    let boot = store_run(&cx(a.app), c, "boot", &json!({}))?;
    let mut all: Vec<Value> = boot["stages"].as_array().cloned().unwrap_or_default();
    let place = |all: &[Value], id: i64| all.iter().position(|s| s["id"] == id).unwrap_or(0);
    let values = given(args, &["name", "prob", "color", "required"]);
    let said = match a.action {
        "stage_add" => {
            let at = if args["before"].is_null() { all.iter().filter(|s| s["kind"] == "open").count() } else { place(&all, stage(c, &args["before"])?) };
            all.insert(at, values);
            "Added the stage."
        }
        "stage_edit" => {
            let at = place(&all, stage(c, &args["stage"])?);
            values.as_object().into_iter().flatten().for_each(|(k, v)| all[at][k] = v.clone());
            "Changed the stage."
        }
        "stage_order" => {
            let order = args["stages"].as_array().into_iter().flatten().map(|s| stage(c, s)).collect::<Out<Vec<_>>>()?;
            if all.iter().filter(|s| s["kind"] == "open").any(|s| !order.iter().any(|id| s["id"] == *id)) {
                return Err(tell("`stages` must name every open stage. Nothing was changed."));
            }
            all.sort_by_key(|s| (s["kind"] != "open", order.iter().position(|id| s["id"] == *id)));
            "Ordered the stages."
        }
        _ => {
            let gone = all.remove(place(&all, stage(c, &args["stage"])?));
            if gone["kind"] != "open" || gone["deals"].as_i64() > Some(0) {
                return Err(tell(format!("{} cannot be removed: won and lost always stay, and a stage with deals, counting the trash, has to be empty first. It has {}.", gone["name"], gone["deals"])));
            }
            let rows = vec![(a.t("field.stage", &[]), gone["name"].as_str().unwrap_or_default().into())];
            return Ok(Plan::card(a.t("card.stage_remove", &[]), rows, &gone.to_string(), change(a.app, "stages.save", json!({ "stages": all }), "Removed the stage.")));
        }
    };
    Ok(Plan::quiet(change(a.app, "stages.save", json!({ "stages": all }), said)))
}
