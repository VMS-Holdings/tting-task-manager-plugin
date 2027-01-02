//! Views, stages, owners, settings and the sample.
use super::plain::{change, cx, filter, ids, sorted, stage, store_run};
use super::read::{conditions, sorting};
use crate::fields::{CURRENCY, KINDS, REQUIRABLE};
use plugin_kit::db;
use plugin_kit::rpc::Out;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{Act, Asked, Edit, Plan, done, tell};

pub const VIEW: Edit = Edit {
    name: "customer_management_edit_view",
    does: "The saved views above the lists of contacts, companies and deals. customer_management_setup lists them.",
    props: || {
        json!({
            "view": { "type": "integer", "description": "Its id." }, "views": { "type": "array", "items": { "type": "integer" }, "maxItems": 100, "description": "All ids of the kind, in order." },
            "kind": { "type": "string", "enum": KINDS }, "name": { "type": "string" }, "where": conditions(), "sort": sorting(),
            "columns": { "type": "array", "items": { "type": "string" }, "maxItems": 50, "description": "Fields, in order." }, "pins": { "type": "array", "items": { "type": "string" }, "maxItems": 50, "description": "The columns that stay in place at the left." },
            "layout": { "type": "string", "enum": ["table", "board"] },
        })
    },
    acts: &[
        Act { name: "add", does: "Saves a new view. All but `kind` and `name` is optional.", needs: &["kind", "name", "where", "sort", "columns", "pins", "layout"], asks: false, covers: &["view.save"] },
        Act { name: "change", does: "Changes what is given of a view.", needs: &["view", "name", "where", "sort", "columns", "pins", "layout"], asks: false, covers: &[] },
        Act { name: "order", does: "Puts the views of a kind in the order of `views`.", needs: &["kind", "views"], asks: false, covers: &["view.order"] },
        Act { name: "delete", does: "Deletes a view. The records stay.", needs: &["view"], asks: true, covers: &["view.remove"] },
    ],
};

pub const STAGE: Edit = Edit {
    name: "customer_management_edit_stage",
    does: "The stages a deal goes through, the columns of the board. customer_management_setup lists them.",
    props: || {
        json!({
            "stage": { "type": "string", "description": "Its name now." }, "stages": { "type": "array", "items": { "type": "string" }, "maxItems": 20 }, "before": { "type": "string", "description": "Optional: the name of a stage." },
            "name": { "type": "string" }, "prob": { "type": "integer", "minimum": 0, "maximum": 100, "description": "The chance to win, in percent." }, "color": { "type": "integer", "minimum": 1, "maximum": 8, "description": "Optional." },
            "required": { "type": "array", "items": { "type": "string", "enum": REQUIRABLE }, "description": "Optional: fields a deal needs to come here." }, "on": { "type": "boolean", "description": "Optional, true without it." },
        })
    },
    acts: &[
        Act { name: "add", does: "Adds a stage in front of `before`, or as the last open one.", needs: &["name", "prob", "color", "required", "before"], asks: false, covers: &["stages.save"] },
        Act { name: "change", does: "Changes the name, chance, color or required fields of a stage. Won and lost keep their chance.", needs: &["stage", "name", "prob", "color", "required"], asks: false, covers: &[] },
        Act { name: "order", does: "Puts the open stages in the order of `stages`, all of them by name.", needs: &["stages"], asks: false, covers: &[] },
        Act { name: "fold", does: "Folds the column of a stage on the board, or unfolds it with `on` false.", needs: &["stage", "on"], asks: false, covers: &["stage.fold"] },
        Act { name: "delete", does: "Deletes an open stage that has no deals.", needs: &["stage"], asks: true, covers: &[] },
    ],
};

pub const OWNER: Edit = Edit {
    name: "customer_management_edit_owner",
    does: "The names a record or to-do can belong to. customer_management_setup lists them.",
    props: || json!({ "name": { "type": "string" } }),
    acts: &[
        Act { name: "add", does: "Adds a name.", needs: &["name"], asks: false, covers: &["owner.add"] },
        Act { name: "remove", does: "Takes a name off the list. Records keep it.", needs: &["name"], asks: false, covers: &["owner.remove"] },
    ],
};

pub const SETTINGS: Edit = Edit {
    name: "customer_management_settings",
    does: "The settings of the whole list. customer_management_setup shows them.",
    props: || {
        let currencies: Vec<&str> = CURRENCY.iter().map(|c| c.0).collect();
        json!({
            "me": { "type": "string", "description": "The user's own name, which new records and to-dos get as their owner." },
            "close_rule": { "type": "object", "additionalProperties": false, "required": ["how"], "description": "The planned closing day of a new deal.", "properties": { "how": { "type": "string", "enum": ["month_end", "next_month_end", "days", "none"] }, "days": { "type": "integer", "minimum": 0, "maximum": 3650 } } },
            "auto_link": { "type": "boolean", "description": "Whether a contact is linked with the company of its email domain." }, "currency": { "type": "string", "enum": currencies },
        })
    },
    acts: &[
        Act { name: "change", does: "Changes what is given. null empties `me`.", needs: &["me", "close_rule", "auto_link"], asks: false, covers: &["settings.save"] },
        Act { name: "currency", does: "Changes the currency. The numbers stay as they are.", needs: &["currency"], asks: true, covers: &[] },
    ],
};

pub const SAMPLE: Edit = Edit {
    name: "customer_management_sample",
    does: "The made-up records to look around with.",
    props: || json!({}),
    acts: &[
        Act { name: "load", does: "Adds them.", needs: &[], asks: false, covers: &["sample.load"] },
        Act { name: "clear", does: "Removes them and what was written on them. The user's own records stay.", needs: &[], asks: true, covers: &["sample.clear"] },
    ],
};

/// Those of `keys` that were given.
fn given(args: &Value, keys: &[&str]) -> Value {
    keys.iter().filter_map(|k| Some((k.to_string(), args.get(*k)?.clone()))).collect::<plugin_kit::serde_json::Map<String, Value>>().into()
}

pub fn plan(a: &Asked) -> Out<Plan> {
    match a.tool {
        t if t == VIEW.name => view(a),
        t if t == STAGE.name && a.action == "fold" => {
            let on = a.args["on"] != false;
            Ok(Plan::quiet(change(a.app, "stage.fold", json!({ "id": stage(a.db, &a.args["stage"])?, "on": on }), if on { "Folded." } else { "Unfolded." })))
        }
        t if t == STAGE.name => stages(a),
        t if t == OWNER.name => owner(a),
        t if t == SETTINGS.name => settings(a),
        _ => sample(a),
    }
}

fn view(a: &Asked) -> Out<Plan> {
    let (cx, c, args) = (cx(a.app), a.db, a.args);
    let quiet = |method: &'static str, ask: Value, said: &str| Ok(Plan::quiet(change(a.app, method, ask, said)));
    let its_id = || args["view"].as_i64().ok_or_else(|| tell("`view` must be an id of customer_management_setup. Nothing was changed."));
    match a.action {
        "add" | "change" => {
            let mut ask = given(args, &["kind", "name", "sort", "columns", "pins", "layout"]);
            if a.action == "change" {
                let id = its_id()?;
                (ask["id"], ask["kind"]) = (json!(id), json!(view_of(a, id)?.0));
            }
            let kind = ask["kind"].as_str().ok_or_else(|| tell("`kind` must be contact, company or deal. Nothing was saved."))?.to_string();
            sorted(&kind, &args["sort"])?;
            if !args["where"].is_null() {
                ask["filter"] = filter(&cx, c, &kind, &args["where"])?;
            }
            quiet("view.save", ask, "Saved the view.")
        }
        "order" => {
            let (kind, ids) = (args["kind"].as_str().unwrap_or_default(), ids(&args["views"]));
            let there: Vec<i64> = db::all(c, "SELECT id FROM views WHERE kind = ?1", [kind], |r| r.get(0))?;
            if there.is_empty() || there.len() != ids.len() || there.iter().any(|id| !ids.contains(id)) {
                return Err(tell(format!("`views` must name every view of the `kind`: {there:?}. Nothing was changed.")));
            }
            quiet("view.order", json!({ "kind": kind, "ids": ids }), "Ordered the views.")
        }
        _ => {
            let id = its_id()?;
            let (kind, name) = view_of(a, id)?;
            let rows = vec![(a.t("card.view", &[]), name.clone()), (a.t("card.of", &[]), a.t(&format!("kind.{kind}"), &[]))];
            Ok(Plan::card(a.t("card.view_remove", &[]), rows, &(id, name), change(a.app, "view.remove", json!({ "id": id }), "Deleted the view.")))
        }
    }
}

fn owner(a: &Asked) -> Out<Plan> {
    let name = a.args["name"].as_str().unwrap_or_default();
    if a.action == "add" {
        return Ok(Plan::quiet(change(a.app, "owner.add", json!({ "name": name }), "Added the owner.")));
    }
    if db::count(a.db, "SELECT count(*) FROM owners WHERE name = ?1", [name])? == 0 {
        return Err(tell(format!("There is no owner {name}. Nothing was changed.")));
    }
    Ok(Plan::quiet(change(a.app, "owner.remove", json!({ "name": name }), "Took the name off the owners.")))
}

fn settings(a: &Asked) -> Out<Plan> {
    let (cx, c, args) = (cx(a.app), a.db, a.args);
    if a.action == "change" {
        let ask = given(args, &["me", "close_rule", "auto_link"]);
        if ask == json!({}) || ask.as_object().into_iter().flatten().any(|(k, v)| k != "me" && v.is_null()) {
            return Err(tell("Give a value for `me`, `close_rule` or `auto_link`. Nothing was changed."));
        }
        return Ok(Plan::quiet(change(a.app, "settings.save", ask, "Changed the settings.")));
    }
    let new = args["currency"].as_str().ok_or_else(|| tell("`currency` must be one of those listed. Nothing was changed."))?;
    let now = crate::store::currency(&cx, c);
    let n = db::count(c, "SELECT count(*) FROM records WHERE amount IS NOT NULL", [])?;
    let shown = |code: &str| a.t(&format!("opt.currency.{code}"), &[]);
    let rows = vec![(a.t("card.currency", &[]), format!("{} → {}", shown(&now), shown(new))), (a.t("card.with_amount", &[]), n.to_string()), (a.t("card.note", &[]), a.t("card.currency_note", &[]))];
    Ok(Plan::card(a.t("card.currency_change", &[]), rows, &(now, new, n), change(a.app, "settings.save", json!({ "currency": new }), "Changed the currency.")))
}

fn sample(a: &Asked) -> Out<Plan> {
    if a.action == "load" {
        let cx = cx(a.app);
        return Ok(Plan::quiet(move |c| {
            let n = store_run(&cx, c, "sample.load", &json!({}))?["added"].clone();
            db::bump(c)?;
            done(if n == 0 { "The sample is there already.".into() } else { format!("{n} made-up records added.") }, json!({ "added": n }))
        }));
    }
    let about = store_run(&cx(a.app), a.db, "sample.about", &json!({}))?;
    if about["n"] == 0 {
        return Err(tell("There is no sample to remove."));
    }
    let mut rows = vec![(a.t("card.count", &[]), about["n"].to_string())];
    if about["mine"].as_i64() > Some(0) {
        rows.push((a.t("card.mine", &[]), about["mine"].to_string()));
    }
    Ok(Plan::card(a.t("card.sample", &[]), rows, &about.to_string(), change(a.app, "sample.clear", json!({}), "Removed the sample.")))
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
        "add" => {
            let at = if args["before"].is_null() { all.iter().filter(|s| s["kind"] == "open").count() } else { place(&all, stage(c, &args["before"])?) };
            all.insert(at, values);
            "Added the stage."
        }
        "change" => {
            let at = place(&all, stage(c, &args["stage"])?);
            values.as_object().into_iter().flatten().for_each(|(k, v)| all[at][k] = v.clone());
            "Changed the stage."
        }
        "order" => {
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
