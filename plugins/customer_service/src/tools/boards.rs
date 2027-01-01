//! Dashboards, saved views and how a metric is counted.
use super::alerts::metrics;
use super::*;
use crate::board::layout::{CHARTS, KINDS, Panel, free_spot};
use crate::data::model::{AGGS, DERIVED_OPS, FILTER_OPS, PERCENTILES};

pub const DASHBOARD: Edit = Edit {
    name: "edit_customer_service_dashboard",
    about: "Changes the dashboards of the Overview tab.",
    acts: &[
        Act::new(
            "add",
            "Adds a dashboard with the usual panels.",
            &["name"],
            &[],
        )
        .covers(&["board.new_dashboard", "board.default_panels"]),
        Act::new("rename", "Renames a dashboard.", &["id", "name"], &[])
            .covers(&["board.save_dashboard"]),
        Act::new("duplicate", "Makes a copy of a dashboard.", &["id"], &[])
            .covers(&["board.duplicate_dashboard"]),
        Act::new(
            "save_panel",
            "Adds a panel in the first free place, or changes the one whose id is in `panel`.",
            &["id", "panel"],
            &[],
        )
        .covers(&["board.save_dashboard"]),
        Act::new(
            "remove_panel",
            "Takes a panel off a dashboard.",
            &["id", "panel_id"],
            &[],
        )
        .covers(&["board.save_dashboard"]),
        Act::new("delete", "Deletes a dashboard.", &["id"], &[])
            .covers(&["board.delete_dashboard"])
            .asks(),
    ],
    props: || {
        json!({
            "id": text("Dashboard id or name from customer_service_dashboards"),
            "name": text(""),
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
        })
    },
    plan: dashboard,
};

pub const VIEW: Edit = Edit {
    name: "edit_customer_service_view",
    about: "Changes the saved views of the Analysis tab: lists of records with their conditions.",
    acts: &[
        Act::new(
            "save_view",
            "Saves a filtered list of records, or changes the one whose id is in `view`.",
            &["view"],
            &[],
        )
        .covers(&["board.save_view"]),
        Act::new("delete_view", "Deletes a saved view.", &["id"], &[])
            .covers(&["board.delete_view"])
            .asks(),
    ],
    props: || {
        json!({
            "id": text("View id or name from customer_service_dashboards"),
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
    plan: |hub, act, args, say| {
        let all = ask(hub, "board", "overview", json!({}))?;
        if act == "save_view" {
            return view(hub, &all, &args["view"]);
        }
        let v = pick(list_of(&all, "views"), str_of(args, "id"), "view")?;
        let id = v["id"].clone();
        Plan::ask(
            say.named("board.ui.delete_view_q", str_of(v, "name")),
            vec![(say.t("alert.ui.name"), str_of(v, "name").into())],
            move |hub| {
                let v = ask(hub, "board", "delete_view", json!({ "id": id }))?;
                done("Deleted.", v)
            },
        )
    },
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
    if act == "add" {
        return board("new_dashboard", json!({ "name": name }), "Added.");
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
        Act::new("add", "Adds a metric.", &["metric"], &[]).covers(&["data.save_metric"]),
        Act::new(
            "change",
            "Changes a metric: only what is in `metric` changes. `clear` empties a part.",
            &["id"],
            &["metric", "clear"],
        )
        .covers(&["data.save_metric"])
        .asks(),
        Act::new("delete", "Deletes a metric.", &["id"], &[])
            .covers(&["data.delete_metric"])
            .asks(),
        Act::new("pin", "Pins a metric to Overview.", &["id"], &[]).covers(&["board.pin"]),
        Act::new("unpin", "Takes a pinned metric off.", &["id"], &[]).covers(&["board.pin"]),
    ],
    props: || {
        let filters = json!({ "type": "array", "items": object("", json!({ "field": text("Column, or ai:<AI property id>"), "op": one_of(&FILTER_OPS, ""), "values": { "type": "array", "items": {} } }), &["field", "op"]) });
        json!({
            "id": text("Metric id or name from customer_service_metrics"),
            "clear": { "type": "array", "items": { "type": "string", "enum": ["target", "time", "field", "percentile", "sla"] } },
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
    if act == "pin" || act == "unpin" {
        let a = json!({ "metric": old["id"], "on": act == "pin" });
        return Plan::now(move |hub| done("Saved.", ask(hub, "board", "pin", a)?));
    }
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
    let mut new = over(&old, given);
    // A formula or a count: what is given says which one it becomes.
    if given["derived"].is_object() {
        new["calc"] = json!("derived");
    } else if given["agg"].is_string() {
        new["calc"] = json!("aggregate");
        new["derived"] = Value::Null;
    }
    for k in list_of(args, "clear").iter().filter_map(Value::as_str) {
        new[k] = Value::Null;
    }
    let named = |id: &Value| {
        let m = all.iter().find(|m| m["id"] == *id || m["name"] == *id);
        m.map_or_else(|| show(id), |m| str_of(m, "name").into())
    };
    let words = |v: &Value| match v {
        Value::Array(a) if !a.is_empty() => {
            let one = |x: &Value| {
                let values: Vec<String> = list_of(x, "values").iter().map(show).collect();
                match x["op"].as_str() {
                    Some(op) => say.filter(str_of(x, "field"), op, &values),
                    None => show(x),
                }
            };
            a.iter().map(one).collect::<Vec<_>>().join(", ")
        }
        v if v["op"].is_string() => {
            let sign = match str_of(v, "op") {
                "ratio" => "/",
                "diff" => "-",
                _ => "+",
            };
            let scale = Some(show(&v["scale"])).filter(|_| v["scale"].is_number());
            let scale = scale.map_or_else(String::new, |n| format!(" × {n}"));
            format!("{} {sign} {}{scale}", named(&v["a"]), named(&v["b"]))
        }
        v if v["minutes"].is_number() => {
            let goal = Some(show(&v["goal"])).filter(|_| v["goal"].is_number());
            let goal = goal.map_or_else(String::new, |n| format!(" · {n}%"));
            let limit = say.t("data.ui.sla_minutes");
            let (from, to) = (str_of(v, "start"), str_of(v, "end"));
            format!("{from} – {to} · {limit}: {}{goal}", show(&v["minutes"]))
        }
        v => show(v),
    };
    let mut rows: Vec<(String, String)> = PARTS
        .iter()
        .filter(|(k, _)| words(&old[*k]) != words(&new[*k]))
        .map(|(k, label)| {
            let line = format!("{} → {}", words(&old[*k]), words(&new[*k]));
            (say.t(&format!("data.ui.{label}")), line)
        })
        .collect();
    if !same(&old["sla"], &new["sla"]) {
        let line = format!("{} → {}", words(&old["sla"]), words(&new["sla"]));
        rows.push((say.t("data.agg.sla"), line));
    }
    if rows.is_empty() {
        return Err(tell("Nothing given is different from what is there."));
    }
    rows.push((say.t("card.note"), say.t("card.change_metric_note")));
    Plan::ask(say.named("card.change_metric", name), rows, move |hub| {
        let v = ask(hub, "data", "save_metric", json!({ "metric": new }))?;
        done("Saved.", v)
    })
}
