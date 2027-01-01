//! Where records come from, what they are made into and what a model fills in for each.
use super::*;
use crate::data::model::{AI_KINDS, AI_RUNS, COLUMN_KINDS, PROPERTY_KINDS};

/// As many as the plugin keeps of a table somebody typed.
const TYPED_ROWS: usize = 5000;

pub const SOURCE: Edit = Edit {
    name: "edit_customer_service_source",
    about: "Changes the data sources, or reads them now instead of waiting for their time. Reading goes on in the background: customer_service_setup says how far it is. A file is added by the user in the Data tab.",
    acts: &[
        Act::new(
            "add_address",
            "Reads a CSV file from a web address and keeps reading it every day.",
            &["url"],
            &["name", "schedule", "time", "header"],
        )
        .covers(&["data.add_source"])
        .asks(),
        Act::new(
            "add_postgres",
            "Connects the Postgres database whose address the user put in the app's settings of this plugin. Its rows are read when they are needed.",
            &[],
            &["name", "schema"],
        )
        .covers(&["data.add_source"])
        .asks(),
        Act::new(
            "add_table",
            "Makes a small table from what the user told or showed you.",
            &["name", "columns", "rows"],
            &[],
        )
        .covers(&["data.add_source"]),
        Act::new(
            "add_rows",
            "Adds rows at the end of a table made with `add_table` or typed on the screen.",
            &["id", "rows"],
            &[],
        )
        .covers(&["data.save_manual"]),
        Act::new(
            "replace_table",
            "Puts other rows, and other columns if given, in place of all there are in such a table.",
            &["id", "rows"],
            &["columns"],
        )
        .covers(&["data.save_manual"])
        .asks(),
        Act::new(
            "change",
            "Changes the name of a source or how it is read. It takes effect the next time it is read.",
            &["id"],
            &["name", "schedule", "time", "header", "schema"],
        )
        .covers(&["data.update_source"]),
        Act::new(
            "change_address",
            "Reads a source from another web address.",
            &["id", "url"],
            &[],
        )
        .covers(&["data.update_source"])
        .asks(),
        Act::new(
            "sync_sources",
            "Reads the data sources again, or the one in `id`.",
            &[],
            &["id"],
        )
        .covers(&["data.refresh_source"]),
        Act::new(
            "remove",
            "Removes a source with its rows and everything made from it.",
            &["id"],
            &[],
        )
        .covers(&["data.remove_source"])
        .asks(),
    ],
    props: || {
        json!({
            "id": text("Data source id or name from customer_service_sources"),
            "name": text(""),
            "url": text("Address of a CSV file, http:// or https://"),
            "schedule": one_of(&["daily", "manual"], "Only for an address. Default: daily"),
            "time": json!({ "type": "string", "pattern": "^\\d\\d:\\d\\d$", "description": "HH:MM, for daily" }),
            "header": { "type": "boolean", "description": "The first row holds the names of the columns. Default: true" },
            "schema": text("Postgres: only this schema. Empty: all"),
            "columns": { "type": "array", "maxItems": 200, "description": "Every column, in order", "items": object("", json!({ "name": text(""), "kind": one_of(&COLUMN_KINDS, "") }), &["name", "kind"]) },
            "rows": { "type": "array", "maxItems": TYPED_ROWS, "description": "Each row is a list of cells, in the order of the columns. Dates as YYYY-MM-DD or YYYY-MM-DD HH:MM", "items": { "type": "array", "items": {} } },
        })
    },
    plan: source,
};

/// The cells as the plugin takes them: text, whatever the assistant sent.
fn cells(args: &Value, width: usize) -> Out<Vec<Vec<String>>> {
    let mut rows = vec![];
    for (n, r) in list_of(args, "rows").iter().enumerate() {
        let r = r.as_array().map(Vec::as_slice).unwrap_or_default();
        if r.len() > width {
            return Err(tell(format!(
                "Row {} has {} cells, but the table has {width} columns. Nothing was saved.",
                n + 1,
                r.len()
            )));
        }
        let text = |c: &Value| match c {
            Value::Null => String::new(),
            Value::String(s) => s.clone(),
            v => v.to_string(),
        };
        rows.push(r.iter().map(text).collect());
    }
    Ok(rows)
}

fn known(hub: &Hub) -> Out<Vec<Value>> {
    Ok(list_of(&ask(hub, "data", "sources", json!({}))?, "sources").to_vec())
}

/// Every row of a table somebody typed.
fn typed(hub: &Hub, s: &Value) -> Out<Vec<Vec<String>>> {
    let all = ask(
        hub,
        "data",
        "preview",
        json!({ "source": s["id"], "limit": TYPED_ROWS }),
    )?;
    let width = list_of(&all, "columns").len();
    cells(&all, width)
}

fn source(hub: &Arc<Hub>, act: &str, args: &Value, say: &Say) -> Out<Plan> {
    let ui = |k: &str| say.t(&format!("data.ui.{k}"));
    let given = super::inquiries::without_action(args);
    let (key, name) = (str_of(args, "id"), str_of(args, "name"));
    let add = |kind: &str| over(&given, &json!({ "kind": kind }));
    match act {
        "add_address" => {
            let daily = args["schedule"] != "manual";
            let rows = vec![
                (ui("url"), str_of(args, "url").to_string()),
                (ui("sync"), ui(if daily { "daily" } else { "manual" })),
            ];
            let a = add("csv_url");
            return Plan::ask(say.t("card.add_address"), rows, move |hub| {
                done("Added.", ask(hub, "data", "add_source", a)?)
            });
        }
        "add_postgres" => {
            let rows = vec![(ui("schema"), show(&args["schema"]))];
            let a = add("postgres");
            return Plan::ask(say.t("card.add_postgres"), rows, move |hub| {
                done("Connected.", ask(hub, "data", "add_source", a)?)
            });
        }
        "add_table" => {
            let width = list_of(args, "columns").len();
            if width == 0 {
                return Err(tell("`columns` needs at least one column."));
            }
            let a = over(&add("manual"), &json!({ "rows": cells(args, width)? }));
            return Plan::now(move |hub| done("Added.", ask(hub, "data", "add_source", a)?));
        }
        "sync_sources" => {
            let id = match key {
                "" => Value::Null,
                key => pick(&known(hub)?, key, "data source")?["id"].clone(),
            };
            return Plan::now(move |hub| {
                let v = ask(hub, "data", "refresh_source", json!({ "id": id }))?;
                begun(json!({ "started": v["started"] }))
            });
        }
        _ => {}
    }
    let s = pick(&known(hub)?, key, "data source")?.clone();
    let id = s["id"].clone();
    let (kind, had) = (str_of(&s, "kind"), str_of(&s, "name"));
    let table = list_of(&s, "tables").first().cloned().unwrap_or_default();
    if ["add_rows", "replace_table"].contains(&act) && kind != "manual" {
        return Err(tell(
            "This source is read from somewhere else, so its rows are changed there. Only a table made with `add_table` or typed on the screen is changed here.",
        ));
    }
    match act {
        "add_rows" => {
            let new = cells(args, list_of(&table, "columns").len())?;
            let mut rows = typed(hub, &s)?;
            rows.extend(new);
            if rows.len() > TYPED_ROWS {
                return Err(tell(format!("A table holds at most {TYPED_ROWS} rows.")));
            }
            let a = json!({ "id": id, "columns": table["columns"], "rows": rows });
            Plan::now(move |hub| done("Added.", ask(hub, "data", "save_manual", a)?))
        }
        "replace_table" => {
            let columns = match list_of(args, "columns") {
                [] => table["columns"].clone(),
                c => json!(c),
            };
            let rows = cells(args, columns.as_array().map_or(0, Vec::len))?;
            let names = |v: &Value| {
                let all = v.as_array().into_iter().flatten();
                all.map(|c| str_of(c, "name").to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let mut card = vec![(
                ui("col_rows"),
                format!("{} → {}", table["rows"], rows.len()),
            )];
            if columns != table["columns"] {
                let line = format!("{} → {}", names(&table["columns"]), names(&columns));
                card.push((ui("column"), line));
            }
            let a = json!({ "id": id, "columns": columns, "rows": rows });
            Plan::ask(say.named("card.replace_table", had), card, move |hub| {
                done("Saved.", ask(hub, "data", "save_manual", a)?)
            })
        }
        "change_address" => {
            if kind != "csv_url" {
                return Err(tell("This source is not read from a web address."));
            }
            let url = str_of(args, "url").to_string();
            let rows = vec![(ui("url"), format!("{} → {url}", show(&s["url"])))];
            let a = json!({ "id": id, "url": url });
            Plan::ask(say.named("card.change_address", had), rows, move |hub| {
                let v = ask(hub, "data", "update_source", a)?;
                ask(hub, "data", "refresh_source", json!({ "id": v["id"] }))?;
                done("Saved. It is being read.", v)
            })
        }
        "change" => {
            let fits: &[&str] = match kind {
                "csv_url" => &["name", "schedule", "time", "header"],
                "csv_file" | "xlsx" => &["name", "header"],
                "postgres" => &["name", "schema"],
                _ => &["name"],
            };
            let o = given.as_object().into_iter().flatten();
            let keys: Vec<&String> = o.map(|(k, _)| k).filter(|k| *k != "id").collect();
            if let Some(k) = keys.iter().find(|k| !fits.contains(&k.as_str())) {
                return Err(tell(format!(
                    "A source of the kind {kind} has no `{k}`. It takes: {}",
                    fits.join(", ")
                )));
            }
            if keys.is_empty() || (args["name"].is_string() && name.is_empty()) {
                return Err(tell(format!("Give what changes: {}", fits.join(", "))));
            }
            let a = over(&given, &json!({ "id": id }));
            Plan::now(move |hub| done("Saved.", ask(hub, "data", "update_source", a)?))
        }
        _ => {
            if kind == "cx" {
                return Err(tell(
                    "This source is the inquiries themselves. They go with the help desk or the file they came from.",
                ));
            }
            let objects = ask(hub, "data", "objects", json!({}))?;
            let of: Vec<Value> = list_of(&objects, "objects")
                .iter()
                .filter(|o| o["source"] == id)
                .cloned()
                .collect();
            let mut card = vec![(ui("col_rows"), s["rows"].to_string())];
            if !of.is_empty() {
                let names = of.iter().map(|o| str_of(o, "name")).collect::<Vec<_>>();
                card.push((ui("objects"), names.join(", ")));
            }
            card.extend(made_from(hub, say, &of)?);
            Plan::ask(
                say.named("data.ui.remove_source_q", had),
                card,
                move |hub| {
                    let v = ask(hub, "data", "remove_source", json!({ "id": id }))?;
                    done("Removed.", v)
                },
            )
        }
    }
}

/// What goes with these objects: their metrics, the ones made from those, and AI properties.
fn made_from(hub: &Hub, say: &Say, objects: &[Value]) -> Out<Vec<(String, String)>> {
    let all = alerts::metrics(hub)?;
    let own = |m: &Value| objects.iter().any(|o| m["object"] == o["id"]);
    let ids: Vec<&Value> = all.iter().filter(|m| own(m)).map(|m| &m["id"]).collect();
    let goes = |m: &&Value| {
        let d = &m["derived"];
        own(m) || ids.contains(&&d["a"]) || ids.contains(&&d["b"])
    };
    let names = |v: Vec<&str>| (!v.is_empty()).then(|| v.join(", "));
    let metrics = names(all.iter().filter(goes).map(|m| str_of(m, "name")).collect());
    let ai = objects.iter().flat_map(|o| list_of(o, "ai_properties"));
    let ai = names(ai.map(|p| str_of(p, "name")).collect());
    let label = |k: &str| say.t(&format!("data.ui.{k}"));
    Ok([("tab_metrics", metrics), ("tab_ai", ai)]
        .into_iter()
        .filter_map(|(k, v)| Some((label(k), v?)))
        .collect())
}

pub const OBJECT: Edit = Edit {
    name: "edit_customer_service_object",
    about: "Changes objects: what one row of a source is, its key and date, and what its columns are called. Metrics, AI properties and dashboards are made from objects.",
    acts: &[
        Act::new(
            "add",
            "Makes an object from a table of a source. What is not given is worked out from the table, as the `draft` of customer_service_sources shows.",
            &["source", "object"],
            &["table"],
        )
        .covers(&["data.save_object"]),
        Act::new(
            "change",
            "Changes an object: only what is in `object` changes. `clear` empties a part.",
            &["id"],
            &["object", "clear"],
        )
        .covers(&["data.save_object"])
        .asks(),
        Act::new(
            "delete",
            "Deletes an object with its metrics and AI properties. The rows stay in the source.",
            &["id"],
            &[],
        )
        .covers(&["data.delete_object"])
        .asks(),
    ],
    props: || {
        json!({
            "id": text("Object id or name from customer_service_setup"),
            "source": text("Data source id or name"),
            "table": text("Table of the source. Default: the first one"),
            "clear": { "type": "array", "items": { "type": "string", "enum": ["time", "status_column"] } },
            "object": object("", json!({
                "name": text(""),
                "key": text("Column that tells the rows apart"),
                "time": text("Date column that places a row in time"),
                "status_column": text("Column with the state of a row"),
                "states": texts("Every state, in order, up to twelve"),
                "properties": { "type": "array", "description": "Only the columns that change", "items": object("", json!({ "column": text(""), "name": text("What it is called"), "kind": one_of(&PROPERTY_KINDS, ""), "group": text("Heading it is listed under") }), &["column"]) },
                "relations": { "type": "array", "description": "Every link to another object", "items": object("", json!({ "column": text("Column that holds the key of the other object"), "to": text("Object id or name") }), &["column", "to"]) },
            }), &[]),
        })
    },
    plan: object_,
};

/// `new` over an object: columns are changed one by one, and links are given by name.
fn object_over(hub: &Hub, old: &Value, given: &Value) -> Out<Value> {
    let mut new = over(old, given);
    if given["properties"].is_array() {
        let mut all = list_of(old, "properties").to_vec();
        for p in list_of(given, "properties") {
            let Some(had) = all.iter_mut().find(|x| x["column"] == p["column"]) else {
                return Err(tell(format!("There is no column {}.", p["column"])));
            };
            *had = over(had, p);
        }
        new["properties"] = all.into();
    }
    if given["relations"].is_array() {
        let all = ask(hub, "data", "objects", json!({}))?;
        new["relations"] = list_of(given, "relations")
            .iter()
            .map(|r| {
                let to = pick(list_of(&all, "objects"), str_of(r, "to"), "object")?;
                Ok(json!({ "column": r["column"], "to": to["id"] }))
            })
            .collect::<Out<Vec<_>>>()?
            .into();
    }
    Ok(new)
}

fn object_(hub: &Arc<Hub>, act: &str, args: &Value, say: &Say) -> Out<Plan> {
    let ui = |k: &str| say.t(&format!("data.ui.{k}"));
    if act == "add" {
        let s = pick(&known(hub)?, str_of(args, "source"), "data source")?.clone();
        let table = str_of(args, "table");
        if !table.is_empty() && !list_of(&s, "tables").iter().any(|t| t["name"] == table) {
            return Err(tell(format!("This source has no table {table}.")));
        }
        let a = json!({ "source": s["id"], "table": table });
        let draft = ask(hub, "data", "draft_object", a)?;
        let new = object_over(hub, &draft, &args["object"])?;
        return Plan::now(move |hub| {
            let v = ask(hub, "data", "save_object", json!({ "object": new }))?;
            done("Added.", v)
        });
    }
    let all = ask(hub, "data", "objects", json!({}))?;
    let list = list_of(&all, "objects");
    let old = pick(list, str_of(args, "id"), "object")?.clone();
    let name = str_of(&old, "name").to_string();
    if act == "delete" {
        let mut rows = vec![(ui("source"), show(&old["source_name"]))];
        rows.extend(made_from(hub, say, std::slice::from_ref(&old))?);
        let id = old["id"].clone();
        let links =
            |o: &&Value| o["id"] != id && list_of(o, "relations").iter().any(|r| r["to"] == id);
        let linked: Vec<&str> = list
            .iter()
            .filter(links)
            .map(|o| str_of(o, "name"))
            .collect();
        if !linked.is_empty() {
            rows.push((ui("relations"), linked.join(", ")));
        }
        return Plan::ask(
            say.named("data.ui.remove_object_q", &name),
            rows,
            move |hub| {
                let v = ask(hub, "data", "delete_object", json!({ "id": id }))?;
                done("Deleted.", v)
            },
        );
    }
    let mut new = object_over(hub, &old, &args["object"])?;
    for k in list_of(args, "clear").iter().filter_map(Value::as_str) {
        new[k] = Value::Null;
    }
    let parts = [
        ("name", "name"),
        ("key", "key"),
        ("time", "time_column"),
        ("status_column", "state_column"),
        ("states", "states"),
    ];
    let mut rows: Vec<(String, String)> = parts
        .iter()
        .filter(|(k, _)| old[*k] != new[*k])
        .map(|(k, label)| {
            let line = format!("{} → {}", show(&old[*k]), show(&new[*k]));
            (ui(label), line)
        })
        .collect();
    let one = |p: &Value| {
        let kind = say.t(&format!("data.pkind.{}", str_of(p, "kind")));
        let parts = [str_of(p, "name"), &kind, str_of(p, "group")];
        let parts: Vec<&str> = parts.into_iter().filter(|x| !x.is_empty()).collect();
        parts.join(" · ")
    };
    let both = list_of(&old, "properties")
        .iter()
        .zip(list_of(&new, "properties"));
    rows.extend(both.filter(|(a, b)| a != b).map(|(a, b)| {
        (
            format!("{} · {}", ui("property"), str_of(a, "column")),
            format!("{} → {}", one(a), one(b)),
        )
    }));
    if old["relations"] != new["relations"] {
        let words = |o: &Value| {
            let to = |r: &Value| {
                let o = list.iter().find(|o| o["id"] == r["to"]);
                format!(
                    "{} ({})",
                    o.map_or("-", |o| str_of(o, "name")),
                    str_of(r, "column")
                )
            };
            show(&list_of(o, "relations").iter().map(to).collect())
        };
        let line = format!("{} → {}", words(&old), words(&new));
        rows.push((ui("relations"), line));
    }
    if rows.is_empty() {
        return Err(tell("Nothing given is different from what is there."));
    }
    rows.push((say.t("card.note"), say.t("card.change_object_note")));
    Plan::ask(say.named("card.change_named", &name), rows, move |hub| {
        let v = ask(hub, "data", "save_object", json!({ "object": new }))?;
        done("Saved.", v)
    })
}

pub const AI_PROPERTY: Edit = Edit {
    name: "edit_customer_service_ai_property",
    about: "Changes AI properties: what a model says about each record of an object, such as a category. Its values are in customer_service_records. Whether a value is right is the user's to say, in the Data tab.",
    acts: &[
        Act::new(
            "save",
            "Adds an AI property, or changes the one in `id`: only what is in `property` changes. Once it has values, another definition waits until the user approves it in the Data tab.",
            &["property"],
            &["id"],
        )
        .covers(&["data.save_ai_property"]),
        Act::new(
            "test",
            "Tries the definition, or the one that waits, on records that have a value. customer_service_setup shows how many would change.",
            &["id"],
            &[],
        )
        .covers(&["data.test_ai_property"]),
        Act::new(
            "run_ai_property",
            "Fills an AI property for the records without a value.",
            &["id"],
            &[],
        )
        .covers(&["data.run_ai_property"]),
        Act::new(
            "delete",
            "Deletes an AI property with its values.",
            &["id"],
            &[],
        )
        .covers(&["data.delete_ai_property"])
        .asks(),
    ],
    props: || {
        json!({
            "id": text("AI property id or name from customer_service_setup"),
            "property": object("", json!({
                "name": text(""),
                "object": text("Object id or name. Only for a new one"),
                "kind": one_of(&AI_KINDS, "classify: one of `categories`. sentiment: positive, neutral or negative. yesno: whether `prompt` is true"),
                "inputs": texts("Columns the model reads"),
                "prompt": text("What to look at, in the user's words"),
                "categories": { "type": "array", "maxItems": 40, "description": "classify: every value, two or more", "items": object("", json!({ "value": text(""), "rule": text("When it is this one") }), &["value"]) },
                "target_lang": one_of(&crate::LANGS, "translate"),
                "run": one_of(&AI_RUNS, "new: for each new record. Default: manual"),
                "time": json!({ "type": "string", "pattern": "^\\d\\d:\\d\\d$", "description": "HH:MM, for daily" }),
                "group": text("Heading it is listed under"),
                "threshold": { "type": "number", "minimum": 0, "maximum": 1, "description": "A value the model is less sure of waits for the user" },
            }), &[]),
        })
    },
    plan: ai_property,
};

fn ai_property(hub: &Arc<Hub>, act: &str, args: &Value, say: &Say) -> Out<Plan> {
    let key = str_of(args, "id");
    let given = &args["property"];
    if key.is_empty() {
        let mut p = given.clone();
        for k in ["name", "object", "kind", "inputs"] {
            if p[k].is_null() {
                return Err(tell(format!("A new AI property needs `{k}`.")));
            }
        }
        let all = ask(hub, "data", "objects", json!({}))?;
        p["object"] = pick(list_of(&all, "objects"), str_of(&p, "object"), "object")?["id"].clone();
        return Plan::now(move |hub| {
            let v = ask(hub, "data", "save_ai_property", json!({ "property": p }))?;
            done("Added.", v)
        });
    }
    let all = ask(hub, "data", "ai_properties", json!({}))?;
    let key = pick(list_of(&all, "ai_properties"), key, "AI property")?["id"].clone();
    let id = json!({ "id": key });
    match act {
        "test" => Plan::now(move |hub| begun(ask(hub, "data", "test_ai_property", id)?)),
        "run_ai_property" => Plan::now(move |hub| begun(ask(hub, "data", "run_ai_property", id)?)),
        "delete" => {
            let old = ask(hub, "data", "ai_property", id.clone())?;
            let field = format!("ai:{}", str_of(&old, "id"));
            let all = alerts::metrics(hub)?;
            let uses = |m: &&Value| {
                let filters = list_of(m, "filters").iter();
                m["field"] == field.as_str()
                    || list_of(m, "by").contains(&json!(field))
                    || filters.clone().any(|f| f["field"] == field.as_str())
            };
            let used: Vec<&str> = all.iter().filter(uses).map(|m| str_of(m, "name")).collect();
            let mut card = vec![(say.t("data.ui.values"), old["values"].to_string())];
            if !used.is_empty() {
                card.push((say.t("card.used_by"), used.join(", ")));
            }
            let title = say.named("data.ui.remove_ai_q", str_of(&old, "name"));
            Plan::ask(title, card, move |hub| {
                ask(hub, "data", "delete_ai_property", id.clone())?;
                done("Deleted.", id)
            })
        }
        _ => {
            let old = ask(hub, "data", "ai_property", id)?;
            if given["object"].is_string()
                && ![&old["object"], &old["object_name"]].contains(&&given["object"])
            {
                return Err(tell(
                    "The object of an AI property stays. Add another one for another object.",
                ));
            }
            // A change that waits is what the user sees on the screen, so the next one goes on from it.
            let from = if old["draft"].is_object() {
                over(&old, &old["draft"])
            } else {
                old.clone()
            };
            let own = json!({ "object": old["object"], "requested_by": "agent" });
            let new = over(&from, &over(given, &own));
            Plan::now(move |hub| {
                let v = ask(hub, "data", "save_ai_property", json!({ "property": new }))?;
                if v["approval"].is_object() {
                    return done(
                        "It waits for the user's approval in the Data tab, because it changes values that are there.",
                        v["property"].clone(),
                    );
                }
                done("Saved.", v)
            })
        }
    }
}
