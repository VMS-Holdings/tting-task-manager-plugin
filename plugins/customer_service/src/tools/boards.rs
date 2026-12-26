//! Dashboards, saved views, pinned metrics and how a metric is counted.
use super::alerts::metrics;
use super::*;
use crate::board::layout::{CHARTS, KINDS, Panel, free_spot};
use crate::data::model::{AGGS, DERIVED_OPS, FILTER_OPS, PERCENTILES};

pub const DASHBOARD: Edit = Edit {
    name: "edit_customer_service_dashboard",
    about: "Changes dashboards, saved views and pinned metrics of the Overview and Analysis tabs.",
    acts: &[
        Act::new(
            "add",
            "Adds a dashboard with the usual panels.",
            &["name"],
            &[],
        ),
        Act::new("rename", "Renames a dashboard.", &["id", "name"], &[]),
        Act::new("duplicate", "Makes a copy of a dashboard.", &["id"], &[]),
        Act::new(
            "save_panel",
            "Adds a panel in the first free place, or changes the one whose id is in `panel`.",
            &["id", "panel"],
            &[],
        ),
        Act::new(
            "remove_panel",
            "Takes a panel off a dashboard.",
            &["id", "panel_id"],
            &[],
        ),
        Act::new("delete", "Deletes a dashboard.", &["id"], &[]).asks(),
        Act::new("pin", "Pins a metric to Overview.", &["metric"], &[]),
        Act::new("unpin", "Takes a pinned metric off.", &["metric"], &[]),
        Act::new(
            "save_view",
            "Saves a filtered list of records, or changes the one whose id is in `view`.",
            &["view"],
            &[],
        ),
        Act::new("delete_view", "Deletes a saved view.", &["id"], &[]).asks(),
    ],
    props: || {
        json!({
            "id": text("Dashboard or view id, or its name, from customer_service_dashboards"),
            "name": text(""),
            "metric": text("Metric id or name"),
            "panel_id": text("Panel id"),
            "panel": object("", json!({
                "id": text("To change a panel"),
                "kind": one_of(&KINDS, "kpi: one number. trend: over time. breakdown: split by `prop`. table: `metrics` split by `prop`"),
                "metric": text("Metric id or name"),
                "metrics": texts("table: more metrics"),
                "prop": text("Column of the metric's object to split by"),
                "w": { "type": "integer", "minimum": 2, "maximum": 12, "description": "Width of 12" },
                "h": { "type": "integer", "minimum": 2, "maximum": 12 },
                "opts": object("", json!({ "chart": one_of(&CHARTS, "trend"), "target": { "type": "boolean" }, "values": { "type": "boolean" }, "legend": { "type": "boolean" }, "by": text("trend: one line for each value of this column") }), &[]),
            }), &[]),
            "view": object("", json!({
                "id": text("To change a view"),
                "name": text(""),
                "object": text("Object id or name"),
                "q": text("Only records with this text"),
                "groups": { "type": "array", "description": "Conditions, as in the views of customer_service_dashboards", "items": { "type": "object" } },
                "columns": texts("Columns to show"),
                "sort": object("", json!({ "field": text(""), "dir": one_of(&["asc", "desc"], "") }), &["field"]),
            }), &[]),
        })
    },
    plan: dashboard,
};

fn metric_id(hub: &Hub, key: &str) -> Out<Value> {
    Ok(pick(&metrics(hub)?, key, "metric")?["id"].clone())
}

fn dashboard(hub: &Arc<Hub>, act: &str, args: &Value, say: &Say) -> Out<Plan> {
    let board = |method: &'static str, a: Value, said: &'static str| {
        Plan::now(move |hub| done(said, ask(hub, "board", method, a)?))
    };
    let all = ask(hub, "board", "overview", json!({}))?;
    let (id, name) = (str_of(args, "id"), str_of(args, "name"));
    match act {
        "add" => return board("new_dashboard", json!({ "name": name }), "Added."),
        "pin" | "unpin" => {
            let metric = metric_id(hub, str_of(args, "metric"))?;
            let a = json!({ "metric": metric, "on": act == "pin" });
            return board("pin", a, "Saved.");
        }
        "save_view" => return view(hub, &all, &args["view"]),
        "delete_view" => {
            let v = pick(list_of(&all, "views"), id, "view")?;
            let id = v["id"].clone();
            return Plan::ask(
                say.named("board.ui.delete_view_q", str_of(v, "name")),
                vec![(say.t("alert.ui.name"), str_of(v, "name").into())],
                move |hub| {
                    let v = ask(hub, "board", "delete_view", json!({ "id": id }))?;
                    done("Deleted.", v)
                },
            );
        }
        _ => {}
    }
    let mut d = pick(list_of(&all, "dashboards"), id, "dashboard")?.clone();
    let id = json!({ "id": d["id"] });
    match act {
        "duplicate" => return board("duplicate_dashboard", id, "Copied."),
        "delete" => {
            let names: Vec<&str> = list_of(&d, "panels")
                .iter()
                .filter_map(|p| {
                    let of = list_of(&all, "metrics");
                    of.iter()
                        .find(|m| m["id"] == p["metric"])
                        .map(|m| str_of(m, "name"))
                })
                .collect();
            return Plan::ask(
                say.named("board.ui.delete_dashboard_q", str_of(&d, "name")),
                vec![(say.t("alert.ui.metrics"), names.join(", "))],
                move |hub| {
                    let v = ask(hub, "board", "delete_dashboard", id)?;
                    done("Deleted.", v)
                },
            );
        }
        "rename" => d["name"] = json!(name),
        "remove_panel" => {
            let key = str_of(args, "panel_id");
            pick(list_of(&d, "panels"), key, "panel")?;
            d["panels"]
                .as_array_mut()
                .into_iter()
                .for_each(|p| p.retain(|p| p["id"] != key));
        }
        _ => place(hub, &mut d, &args["panel"])?,
    }
    let moved = args["panel"]["id"].clone();
    board(
        "save_dashboard",
        json!({ "dashboard": d, "moved": moved }),
        "Saved.",
    )
}

/// Puts a new panel where there is room, or changes the one that is there.
fn place(hub: &Hub, d: &mut Value, given: &Value) -> Out<()> {
    let mut p = given.clone();
    if !str_of(given, "metric").is_empty() {
        p["metric"] = metric_id(hub, str_of(given, "metric"))?;
    }
    if given["metrics"].is_array() {
        p["metrics"] = list_of(given, "metrics")
            .iter()
            .filter_map(Value::as_str)
            .map(|k| metric_id(hub, k))
            .collect::<Out<Vec<_>>>()?
            .into();
    }
    let key = str_of(given, "id").to_string();
    if !key.is_empty() {
        let old = pick(list_of(d, "panels"), &key, "panel")?.clone();
        let new = over(&old, &p);
        let list = d["panels"].as_array_mut().into_iter().flatten();
        list.filter(|x| x["id"] == key.as_str())
            .for_each(|x| *x = new.clone());
        return Ok(());
    }
    if str_of(&p, "kind").is_empty() || str_of(&p, "metric").is_empty() {
        return Err(tell("A new panel needs `kind` and `metric`."));
    }
    let there: Vec<Panel> = serde_json::from_value(d["panels"].clone()).unwrap_or_default();
    let size = if p["kind"] == "kpi" { (3, 2) } else { (6, 4) };
    let w = p["w"].as_i64().unwrap_or(size.0);
    let h = p["h"].as_i64().unwrap_or(size.1);
    let (x, y) = free_spot(&there, w, h);
    p = over(&p, &json!({ "x": x, "y": y, "w": w, "h": h }));
    if let Some(list) = d["panels"].as_array_mut() {
        list.push(p);
    }
    Ok(())
}

fn view(hub: &Hub, all: &Value, given: &Value) -> Out<Plan> {
    let key = str_of(given, "id");
    let old = if key.is_empty() {
        json!({ "groups": [], "columns": [] })
    } else {
        pick(list_of(all, "views"), key, "view")?.clone()
    };
    let mut v = over(&old, given);
    let objects = ask(hub, "data", "objects", json!({}))?;
    v["object"] = pick(list_of(&objects, "objects"), str_of(&v, "object"), "object")?["id"].clone();
    // The list opens with these conditions, so they have to be ones it can read.
    ask(
        hub,
        "board",
        "records",
        json!({ "object": v["object"], "groups": v["groups"], "q": v["q"], "limit": 1 }),
    )?;
    Plan::now(move |hub| {
        let v = ask(hub, "board", "save_view", json!({ "view": v }))?;
        done("Saved.", v)
    })
}

pub const METRIC: Edit = Edit {
    name: "edit_customer_service_metric",
    about: "Changes the metrics of the Data tab. Dashboards, alerts and responses all read them.",
    acts: &[
        Act::new("add", "Adds a metric.", &["metric"], &[]),
        Act::new(
            "change",
            "Changes a metric: only what is in `metric` changes.",
            &["id", "metric"],
            &[],
        )
        .asks(),
        Act::new("delete", "Deletes a metric.", &["id"], &[]).asks(),
    ],
    props: || {
        let filters = json!({ "type": "array", "items": object("", json!({ "field": text("Column, or ai:<AI property id>"), "op": one_of(&FILTER_OPS, ""), "values": { "type": "array", "items": {} } }), &["field", "op"]) });
        json!({
            "id": text("Metric id or name from customer_service_metrics"),
            "metric": object("Either `object` with `agg`, or `derived` from two other metrics", json!({
                "name": text(""),
                "description": text("What it counts, in one line"),
                "object": text("Object id or name from customer_service_setup"),
                "agg": one_of(&AGGS, "sla: the share answered in time"),
                "field": text("Column to add up. Not for count and sla"),
                "percentile": { "type": "integer", "enum": PERCENTILES },
                "filters": filters,
                "time": text("Date column that places a record in time. Default: the one of the object"),
                "grain": one_of(&["hour", "day", "week", "month"], ""),
                "by": texts("Columns it is usually split by"),
                "unit": text("Such as %, min or KRW"),
                "good_direction": one_of(&["up", "down"], ""),
                "target": { "type": "number" },
                "sla": object("", json!({ "start": text("Date column"), "end": text("Date column"), "minutes": { "type": "number" }, "goal": { "type": "number", "description": "Percent" } }), &["start", "end", "minutes"]),
                "derived": object("", json!({ "op": one_of(&DERIVED_OPS, ""), "a": text("Metric id or name"), "b": text("Metric id or name"), "scale": { "type": "number", "description": "100 for a ratio in percent" } }), &["op", "a", "b"]),
            }), &[]),
        })
    },
    plan: metric,
};

/// Parts of a metric a card names, with the label the screen has for each.
const PARTS: [(&str, &str); 14] = [
    ("name", "name"),
    ("description", "description"),
    ("object", "object"),
    ("agg", "agg"),
    ("field", "agg_field"),
    ("percentile", "percentile"),
    ("filters", "filters"),
    ("time", "time_property"),
    ("grain", "grain"),
    ("by", "split_by"),
    ("unit", "unit"),
    ("good_direction", "good_direction"),
    ("target", "target"),
    ("derived", "formula"),
];

fn metric(hub: &Arc<Hub>, act: &str, args: &Value, say: &Say) -> Out<Plan> {
    let given = &args["metric"];
    if act == "add" {
        let mut m = given.clone();
        if m["derived"].is_object() {
            m["calc"] = json!("derived");
        }
        return Plan::now(move |hub| {
            let v = ask(hub, "data", "save_metric", json!({ "metric": m }))?;
            done("Added.", v)
        });
    }
    let all = metrics(hub)?;
    let old = pick(&all, str_of(args, "id"), "metric")?.clone();
    let name = str_of(&old, "name");
    if act == "delete" {
        let id = json!({ "id": old["id"] });
        let mut rows = vec![(
            say.t("data.ui.object"),
            str_of(&old, "object_name").to_string(),
        )];
        if !str_of(&old, "description").is_empty() {
            rows.push((
                say.t("data.ui.description"),
                str_of(&old, "description").into(),
            ));
        }
        return Plan::ask(
            say.named("data.ui.remove_metric_q", name),
            rows,
            move |hub| {
                let v = ask(hub, "data", "delete_metric", id)?;
                done("Deleted.", v)
            },
        );
    }
    let new = over(&old, given);
    let show = |v: &Value| match v {
        Value::Null => "-".to_string(),
        Value::String(s) if s.is_empty() => "-".into(),
        Value::String(s) => s.clone(),
        Value::Array(a) if a.is_empty() => "-".into(),
        v => v.to_string(),
    };
    let mut rows: Vec<(String, String)> = PARTS
        .iter()
        .filter(|(k, _)| show(&old[*k]) != show(&new[*k]))
        .map(|(k, label)| {
            let line = format!("{} → {}", show(&old[*k]), show(&new[*k]));
            (say.t(&format!("data.ui.{label}")), line)
        })
        .collect();
    if old["sla"] != new["sla"] {
        let line = format!("{} → {}", show(&old["sla"]), show(&new["sla"]));
        rows.push((say.t("data.agg.sla"), line));
    }
    if rows.is_empty() {
        return Err(tell("Nothing in `metric` is different from what is there."));
    }
    rows.push((say.t("card.note"), say.t("card.change_metric_note")));
    Plan::ask(say.named("card.change_metric", name), rows, move |hub| {
        let v = ask(hub, "data", "save_metric", json!({ "metric": new }))?;
        done("Saved.", v)
    })
}
