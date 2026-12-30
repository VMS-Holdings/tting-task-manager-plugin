//! Changing what is there. One record or activity at a time is done at once, and `undo` takes it back. Many at once show a card.
use super::add::{activity, activity_props};
use super::plain::{change, cx, id, ids, name, names, record, records, stage, store_run, value_text, values};
use crate::fields::KINDS;
use crate::more::import;
use plugin_kit::rpc::Out;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{Act, Asked, Edit, Plan, tell};

pub const EDIT: Edit = Edit {
    name: "customer_management_edit",
    does: "Changes contacts, companies, deals, activities and tasks. Records are given by id or name. The answer has a `batch` where `undo` can take the change back.",
    props,
    acts: &[
        Act { name: "values", does: "Changes values of one record. null empties one.", needs: &["record", "values"], asks: false, covers: &["rec.edit"] },
        Act { name: "values_many", does: "Gives many records of one kind the same value. `values` holds one field.", needs: &["records", "values"], asks: true, covers: &["rec.bulk"] },
        Act { name: "address", does: "Adds or removes an email of a contact or a domain of a company, or makes one the main one (`how`).", needs: &["record", "address", "how"], asks: false, covers: &["address"] },
        Act { name: "move", does: "Moves one deal to a stage. `values` fills in what the stage asks for. It goes on top, or before the deal `before`; within its own stage this changes the order.", needs: &["record", "stage", "values", "before"], asks: false, covers: &["deal.move"] },
        Act { name: "move_many", does: "Moves several deals to a stage.", needs: &["records", "stage", "values"], asks: true, covers: &[] },
        Act { name: "link", does: "Links a record with others of another kind.", needs: &["record", "records"], asks: false, covers: &["link"] },
        Act { name: "unlink", does: "Takes the links to others away. The records stay.", needs: &["record", "records"], asks: false, covers: &[] },
        Act { name: "primary", does: "Makes a linked company the primary one of a contact or deal.", needs: &["record", "company"], asks: false, covers: &["link.main"] },
        Act { name: "copy", does: "Adds a record with the values and links of another, without its email or domain, activities and files. `values` are set differently.", needs: &["record", "values"], asks: false, covers: &[] },
        Act { name: "activity", does: "Changes one activity or task. `records` replaces what it is linked to.", needs: ACTIVITY, asks: false, covers: &["act.edit"] },
        Act { name: "done", does: "Marks one task as done, or as open again with `on` false. A repeating one brings up its next.", needs: &["activity", "on"], asks: false, covers: &["act.done"] },
        Act { name: "done_many", does: "Marks several tasks as done.", needs: &["activities"], asks: true, covers: &[] },
        Act { name: "task_for_each", does: "Adds the same task to each of many records.", needs: &["records", "title", "due", "due_time", "task_type", "priority", "remind", "text", "owner"], asks: true, covers: &["act.bulk"] },
        Act { name: "pin", does: "Pins an activity to the top of a record, or unpins it with `on` false.", needs: &["activity", "record", "on"], asks: false, covers: &["act.pin"] },
        Act { name: "comment", does: "Changes the text of a comment.", needs: &["activity", "comment", "text"], asks: false, covers: &[] },
        Act { name: "revert", does: "Puts a value back to what it was before a line of the history of customer_management_read.", needs: &["line"], asks: false, covers: &["rec.revert"] },
        Act { name: "restore", does: "Brings back what is in the trash, by the ids of customer_management_setup.", needs: &["records", "activities", "files"], asks: false, covers: &["rec.restore", "act.restore", "file.restore"] },
        Act { name: "undo", does: "Takes back an earlier change by its `batch`. What somebody changed after it stays.", needs: &["batch"], asks: false, covers: &["undo"] },
    ],
};

const ACTIVITY: &[&str] = &["activity", "text", "at", "end_at", "outcome", "direction", "channel", "title", "due", "due_time", "task_type", "priority", "remind", "repeat", "owner", "records"];

fn props() -> Value {
    let one = |what: &str| json!({ "type": ["integer", "string"], "description": what });
    let numbers = |what: &str| json!({ "type": "array", "items": { "type": "integer" }, "description": what });
    let mut all = json!({
        "record": one("Its id or its name."), "records": { "type": "array", "items": { "type": ["integer", "string"] }, "maxItems": 500, "description": "Ids or names." }, "company": one("Its id or its name."),
        "values": { "type": "object", "description": "Fields and their new values: amounts in whole units, days as YYYY-MM-DD, stages by name. customer_management_setup lists the fields." },
        "address": { "type": "string" }, "how": { "type": "string", "enum": ["add", "remove", "main"] },
        "stage": { "type": "string", "description": "Its name." }, "before": one("Optional: the deal it goes in front of, or `end`."),
        "activity": { "type": "integer" }, "activities": numbers("Ids of activities or tasks."), "files": numbers("Ids of files."), "comment": { "type": "integer" },
        "on": { "type": "boolean", "description": "Optional, true without it." }, "line": { "type": "integer" }, "batch": { "type": "string" },
    });
    for (key, prop) in activity_props().as_object().into_iter().flatten() {
        all[key] = prop.clone();
    }
    all
}

pub fn plan(a: &Asked) -> Out<Plan> {
    let (cx, c, args) = (cx(a.app), a.db, a.args);
    let one = || record(&cx, c, &args["record"], &KINDS);
    let quiet = |method: &'static str, ask: Value, said: String| Ok(Plan::quiet(change(a.app, method, ask, said)));
    let act = || args["activity"].as_i64().ok_or_else(|| tell("`activity` must be an id. customer_management_read and customer_management_tasks give them."));
    let on = args["on"] != false;
    match a.action {
        "values" => {
            let rec = one()?;
            let set = values(&cx, c, rec["kind"].as_str().unwrap_or_default(), &args["values"])?;
            if set.is_empty() {
                return Err(tell("`values` names nothing to change."));
            }
            quiet("rec.edit", json!({ "id": id(&rec), "set": set }), format!("Changed {}.", name(&rec)))
        }
        "values_many" => values_many(a),
        "address" => {
            let rec = one()?;
            quiet("address", json!({ "id": id(&rec), "op": args["how"], "value": args["address"] }), format!("Changed the addresses of {}.", name(&rec)))
        }
        "move" => {
            let deal = record(&cx, c, &args["record"], &["deal"])?;
            let mut ask = json!({ "ids": [id(&deal)], "stage": stage(c, &args["stage"])?, "fill": values(&cx, c, "deal", &args["values"])? });
            if args["before"] == "end" {
                ask["before"] = Value::Null;
            } else if !args["before"].is_null() {
                ask["before"] = json!(id(&record(&cx, c, &args["before"], &["deal"])?));
            }
            quiet("deal.move", ask, format!("Moved {} to {}.", name(&deal), args["stage"].as_str().unwrap_or_default()))
        }
        "move_many" => {
            let deals = records(&cx, c, &args["records"], &["deal"])?;
            let to = stage(c, &args["stage"])?;
            let ask = json!({ "ids": deals.iter().map(id).collect::<Vec<_>>(), "stage": to, "fill": values(&cx, c, "deal", &args["values"])? });
            let mut rows = many(a, &deals);
            rows.push((a.t("field.stage", &[]), value_text(a, "deal", "stage", &json!(to))));
            rows.extend(changes(a, "deal", &ask["fill"]));
            let touches = (seen(&deals), ask.to_string());
            Ok(Plan::card(a.t("card.move", &[]), rows, &touches, change(a.app, "deal.move", ask, format!("Moved {} deals.", deals.len()))))
        }
        "link" | "unlink" => {
            let rec = one()?;
            let others: Vec<&str> = KINDS.into_iter().filter(|k| rec["kind"] != *k).collect();
            let to: Vec<i64> = records(&cx, c, &args["records"], &others)?.iter().map(id).collect();
            quiet("link", json!({ "a": id(&rec), "b": to, "on": a.action == "link" }), format!("{} {} records with {}.", if a.action == "link" { "Linked" } else { "Unlinked" }, to.len(), name(&rec)))
        }
        "primary" => {
            let (rec, company) = (record(&cx, c, &args["record"], &["contact", "deal"])?, record(&cx, c, &args["company"], &["company"])?);
            quiet("link.main", json!({ "id": id(&rec), "company": id(&company) }), format!("{} is the primary company of {}.", name(&company), name(&rec)))
        }
        "copy" => copy(a),
        "activity" => {
            let mut set = activity(args)?;
            if !args["records"].is_null() {
                set["links"] = records(&cx, c, &args["records"], &KINDS)?.iter().map(id).collect();
            }
            quiet("act.edit", json!({ "id": act()?, "set": set }), "Changed the activity.".into())
        }
        "done" => quiet("act.done", json!({ "ids": [act()?], "done": on }), if on { "Marked as done." } else { "Open again." }.into()),
        "done_many" => {
            let tasks = activities(a, &ids(&args["activities"]))?;
            let titles: Vec<String> = tasks.iter().map(|t| t.1.clone()).collect();
            let rows = vec![(a.t("card.count", &[]), tasks.len().to_string()), (a.t("card.which", &[]), names(a, &titles))];
            let ask = json!({ "ids": tasks.iter().map(|t| t.0).collect::<Vec<_>>(), "done": true });
            Ok(Plan::card(a.t("card.done", &[]), rows, &tasks, change(a.app, "act.done", ask, format!("Marked {} tasks as done.", tasks.len()))))
        }
        "task_for_each" => {
            let all = records(&cx, c, &args["records"], &KINDS)?;
            let task = activity(args)?;
            let mut rows = many(a, &all);
            rows.push((a.t("kind.task", &[]), args["title"].as_str().unwrap_or_default().into()));
            rows.extend(args["due"].as_str().map(|d| (a.t("card.due", &[]), d.to_string())));
            let touches = (seen(&all), task.to_string());
            let ask = json!({ "ids": all.iter().map(id).collect::<Vec<_>>(), "task": task });
            Ok(Plan::card(a.t("card.task_for_each", &[]), rows, &touches, change(a.app, "act.bulk", ask, format!("Added a task to {} records.", all.len()))))
        }
        "pin" => quiet("act.pin", json!({ "id": act()?, "record": id(&one()?), "on": on }), if on { "Pinned." } else { "Unpinned." }.into()),
        "comment" => {
            let comment = args["comment"].as_i64().ok_or_else(|| tell("`comment` must be the id of a comment."))?;
            quiet("comment.save", json!({ "activity": act()?, "id": comment, "body": args["text"] }), "Changed the comment.".into())
        }
        "revert" => quiet("rec.revert", json!({ "history": args["line"] }), "Put the value back.".into()),
        "restore" => restore(a),
        _ => {
            let batch = args["batch"].as_str().filter(|b| !b.is_empty()).ok_or_else(|| tell("`batch` must be the one of an earlier change."))?;
            if batch.starts_with(import::BATCH) {
                return Err(tell("This is an import. The action `undo` of customer_management_import takes it back."));
            }
            quiet("undo", json!({ "batch": batch }), "Taken back.".into())
        }
    }
}

/// How many records, and the first of them.
pub fn many(a: &Asked, all: &[Value]) -> Vec<(String, String)> {
    let each: Vec<String> = all.iter().map(name).collect();
    vec![(a.t("card.count", &[]), all.len().to_string()), (a.t("card.which", &[]), names(a, &each))]
}

/// What a card showed of the records: when one of them changes, the approval no longer holds.
pub fn seen(all: &[Value]) -> Vec<String> {
    all.iter().map(|r| format!("{} {} {}", r["id"], r["v"], r["deleted_at"])).collect()
}

/// The values a card is about to set, by the names the person knows them by.
pub fn changes(a: &Asked, kind: &str, set: &Value) -> Vec<(String, String)> {
    set.as_object().into_iter().flatten().map(|(k, v)| (a.t(&format!("field.{k}"), &[]), value_text(a, kind, k, v))).collect()
}

fn values_many(a: &Asked) -> Out<Plan> {
    let cx = cx(a.app);
    let all = records(&cx, a.db, &a.args["records"], &KINDS)?;
    let kind = all[0]["kind"].as_str().unwrap_or_default().to_string();
    if all.iter().any(|r| r["kind"] != kind.as_str()) {
        return Err(tell("All `records` must be of one kind. Nothing was changed."));
    }
    let set = values(&cx, a.db, &kind, &a.args["values"])?;
    let Some((field, value)) = set.iter().next().filter(|_| set.len() == 1) else { return Err(tell("`values` must hold exactly one field. Nothing was changed.")) };
    let mut rows = many(a, &all);
    rows.extend(changes(a, &kind, &json!(set)));
    let touches = (seen(&all), json!(set).to_string());
    let ask = json!({ "ids": all.iter().map(id).collect::<Vec<_>>(), "field": field, "value": value });
    Ok(Plan::card(a.t("card.values", &[]), rows, &touches, change(a.app, "rec.bulk", ask, format!("Changed `{field}` of {} records.", all.len()))))
}

fn copy(a: &Asked) -> Out<Plan> {
    let cx = cx(a.app);
    let rec = record(&cx, a.db, &a.args["record"], &KINDS)?;
    let kind = rec["kind"].as_str().unwrap_or_default();
    let mut v = rec["v"].as_object().cloned().unwrap_or_default();
    v.retain(|k, x| !["email", "domain"].contains(&k.as_str()) && !x.is_null());
    v.extend(values(&cx, a.db, kind, &a.args["values"])?);
    let ties = store_run(&cx, a.db, "record", &json!({ "id": id(&rec) }))?["ties"].clone();
    let links: Vec<&Value> = KINDS.iter().flat_map(|k| ties[*k].as_array().into_iter().flatten()).map(|t| &t["id"]).collect();
    let ask = json!({ "kind": kind, "v": v, "links": links, "main": rec["primary"]["id"].as_i64().filter(|_| rec["primary"]["kind"] == "company") });
    Ok(Plan::quiet(change(a.app, "rec.add", ask, format!("Copied {}.", name(&rec)))))
}

fn restore(a: &Asked) -> Out<Plan> {
    let given: Vec<(&'static str, Vec<i64>)> = [("rec.restore", "records"), ("act.restore", "activities"), ("file.restore", "files")].map(|(m, k)| (m, ids(&a.args[k]))).into_iter().filter(|g| !g.1.is_empty()).collect();
    if given.is_empty() {
        return Err(tell("Give the ids of what to restore in `records`, `activities` or `files`."));
    }
    let works: Vec<_> = given.into_iter().map(|(method, ids)| change(a.app, method, json!({ "ids": ids }), "")).collect();
    Ok(Plan::quiet(move |c| {
        let mut n = 0;
        for work in works {
            n += work(c)?["result"]["n"].as_i64().unwrap_or(0);
        }
        plugin_kit::tools::done(format!("Restored {n}."), json!({ "n": n }))
    }))
}

/// Id, what it says, and how many records it is on, for living activities and tasks.
pub fn activities(a: &Asked, ids: &[i64]) -> Out<Vec<(i64, String, i64)>> {
    let sql = "SELECT a.type, coalesce(nullif(a.title, ''), nullif(a.body, ''), ''), (SELECT count(*) FROM activity_links WHERE activity = a.id) FROM activities a WHERE a.id = ?1 AND a.deleted_at IS NULL AND a.type <> 'auto'";
    let one = |id: &i64| {
        let row = plugin_kit::db::one(a.db, sql, [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))?;
        let (kind, text, on) = row.ok_or_else(|| tell(format!("There is no activity {id}. Nothing was changed.")))?;
        let line: String = text.lines().next().unwrap_or_default().chars().take(80).collect();
        Ok((*id, if line.is_empty() { a.t(&format!("kind.{kind}"), &[]) } else { line }, on))
    };
    if ids.is_empty() || ids.len() > 500 {
        return Err(tell("Give 1 to 500 ids of activities. Nothing was changed."));
    }
    ids.iter().map(one).collect()
}
