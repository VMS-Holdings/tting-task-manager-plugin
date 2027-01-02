//! What was said and what is to be done: activities, tasks, comments and files, with a tool for each.
use super::plain::{change, cx, id, ids, moment, names, record, records, store_run};
use super::records::{many, seen};
use crate::fields::{CALL_OUTCOME, CHANNEL, DIRECTION, KINDS, MEETING_OUTCOME, PRIORITY, REPEAT_UNIT, TASK_TYPE};
use plugin_kit::db;
use plugin_kit::rpc::Out;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{Act, Asked, Edit, Plan, done, tell};

const TALKS: [&str; 4] = ["note", "call", "meeting", "message"];

pub const ACTIVITY: Edit = Edit {
    name: "customer_management_edit_activity",
    does: "What happened with customers: notes, calls, meetings and messages. customer_management_read shows them. They are only written down: nothing is sent or dialed.",
    props: talk_props,
    acts: &[
        Act { name: "add", does: "Adds one. A note and a message need `text`, a call `text` or `outcome`.", needs: &["type", "records", "only_these", "people", "text", "at", "end_at", "outcome", "direction", "channel", "subtype", "owner"], asks: false, covers: &["act.add", "act.links"] },
        Act { name: "change", does: "Changes one. null empties a value. `records` and `people` replace the ones there are.", needs: &["activity", "records", "people", "text", "at", "end_at", "outcome", "direction", "channel", "subtype", "owner"], asks: false, covers: &["act.edit"] },
        Act { name: "pin", does: "Pins one to the top of a record it is on, or unpins it with `on` false.", needs: &["activity", "record", "on"], asks: false, covers: &["act.pin"] },
        Act { name: "delete", does: "Moves them to the trash, from every record they are on.", needs: &["activities"], asks: true, covers: &["act.trash"] },
    ],
};

pub const TASK: Edit = Edit {
    name: "customer_management_edit_task",
    does: "The to-dos. customer_management_tasks lists them.",
    props: task_props,
    acts: &[
        Act { name: "add", does: "Adds one. It can stand alone or be about `records`.", needs: &["title", "records", "only_these", "text", "due", "due_time", "task_type", "priority", "remind", "repeat", "owner"], asks: false, covers: &["act.add", "act.links"] },
        Act { name: "add_for_each", does: "Adds the same to-do to each of many records.", needs: &["records", "title", "due", "due_time", "task_type", "priority", "remind", "text", "owner"], asks: true, covers: &["act.bulk"] },
        Act { name: "change", does: "Changes one. null empties a value. `records` replaces what it is about.", needs: &["task", "title", "records", "text", "due", "due_time", "task_type", "priority", "remind", "repeat", "owner"], asks: false, covers: &["act.edit"] },
        Act { name: "done", does: "Marks one as done, or as open again with `on` false. A repeating one brings up its next.", needs: &["task", "on"], asks: false, covers: &["act.done"] },
        Act { name: "done_many", does: "Marks several as done.", needs: &["tasks"], asks: true, covers: &[] },
        Act { name: "pin", does: "Pins one to the top of a record it is on, or unpins it with `on` false.", needs: &["task", "record", "on"], asks: false, covers: &["act.pin"] },
        Act { name: "delete", does: "Moves them to the trash, from every record they are on.", needs: &["tasks", "series"], asks: true, covers: &["act.trash"] },
    ],
};

pub const COMMENT: Edit = Edit {
    name: "customer_management_edit_comment",
    does: "The comments under activities and to-dos. customer_management_read shows them.",
    props: || json!({ "activity": { "type": "integer", "description": "The id of the activity or to-do." }, "comment": { "type": "integer", "description": "The id of the comment." }, "text": { "type": "string", "description": "All of it." } }),
    acts: &[
        Act { name: "add", does: "Adds a comment.", needs: &["activity", "text"], asks: false, covers: &["comment.save"] },
        Act { name: "change", does: "Changes the text of a comment.", needs: &["comment", "text"], asks: false, covers: &[] },
        Act { name: "delete", does: "Deletes a comment for good.", needs: &["comment"], asks: true, covers: &["comment.remove"] },
    ],
};

pub const FILE: Edit = Edit {
    name: "customer_management_edit_file",
    does: "The files the user put on records and activities. customer_management_read lists them. Only the user can add one, on the screen.",
    props: || json!({ "file": { "type": "integer", "description": "Its id." }, "files": { "type": "array", "items": { "type": "integer" }, "maxItems": 500, "description": "Their ids." } }),
    acts: &[
        Act { name: "save", does: "Puts a copy of a file into the user's downloads.", needs: &["file"], asks: true, covers: &["file.out"] },
        Act { name: "delete", does: "Moves files to the trash.", needs: &["files"], asks: true, covers: &["file.trash"] },
    ],
};

fn both(mut own: Value) -> Value {
    let reference = json!({ "type": ["integer", "string"] });
    let shared = json!({
        "records": { "type": "array", "items": reference, "maxItems": 500, "description": "The contacts, companies and deals it is about: ids as numbers, or names." },
        "only_these": { "type": "boolean", "description": "Optional: true puts it on `records` only. Without it, it goes onto their company and open deals too, as on the screen." },
        "record": { "type": ["integer", "string"], "description": "A contact, company or deal: its id as a number, or its name." },
        "on": { "type": "boolean", "description": "Optional, true without it." }, "owner": { "type": "string", "description": "Whose it is, by name. The user's own name without it." },
    });
    shared.as_object().into_iter().flatten().for_each(|(k, v)| own[k] = v.clone());
    own
}

fn talk_props() -> Value {
    both(json!({
        "type": { "type": "string", "enum": TALKS }, "activity": { "type": "integer", "description": "Its id." },
        "activities": { "type": "array", "items": { "type": "integer" }, "maxItems": 500, "description": "Their ids." },
        "people": { "type": "array", "items": { "type": ["integer", "string"] }, "maxItems": 100, "description": "Contacts who took part in a call, meeting or message. For a new one, the contacts of `records` without it." },
        "text": { "type": "string", "description": "What was said or noted." }, "at": { "type": "string", "description": "YYYY-MM-DDTHH:MM in the user's time. Now without it." },
        "end_at": { "type": "string", "description": "YYYY-MM-DDTHH:MM, of a call or meeting. A meeting takes an hour without it." },
        "outcome": { "type": "string", "enum": ([CALL_OUTCOME, MEETING_OUTCOME].concat()), "description": "The first seven are for calls, the others for meetings." },
        "direction": { "type": "string", "enum": DIRECTION, "description": "Of a call or message: out from the user, in from the customer." }, "channel": { "type": "string", "enum": CHANNEL, "description": "Of a message." },
        "subtype": { "type": "string", "description": "Which kind of call or meeting, in the user's words, such as demo." },
    }))
}

fn task_props() -> Value {
    both(json!({
        "task": { "type": "integer", "description": "Its id." }, "tasks": { "type": "array", "items": { "type": "integer" }, "maxItems": 500, "description": "Their ids." },
        "title": { "type": "string" }, "text": { "type": "string", "description": "Notes to it." }, "due": { "type": "string", "description": "YYYY-MM-DD" }, "due_time": { "type": "string", "description": "HH:MM" },
        "task_type": { "type": "string", "enum": TASK_TYPE, "description": "By the words of the title without it." }, "priority": { "type": "string", "enum": PRIORITY },
        "remind": { "type": "integer", "minimum": 0, "maximum": 525_600, "description": "A notice this many minutes before it is due, 0 on time. Without a time of day it counts from 9:00." },
        "repeat": { "type": "object", "additionalProperties": false, "required": ["every", "unit"], "properties": { "every": { "type": "integer", "minimum": 1, "maximum": 365 }, "unit": { "type": "string", "enum": REPEAT_UNIT } } },
        "series": { "type": "boolean", "description": "Optional: true deletes the coming ones of a repeating to-do too." },
    }))
}

/// What is not a value of the activity itself.
const ASIDE: &[&str] = &["action", "type", "activity", "task", "records", "only_these", "people"];

/// The values under the names the store has.
fn values(args: &Value) -> Out<Value> {
    let mut out = json!({});
    for (key, value) in args.as_object().into_iter().flatten().filter(|(k, _)| !ASIDE.contains(&k.as_str())) {
        match key.as_str() {
            "text" => out["body"] = value.clone(),
            "at" | "end_at" => out[key] = moment(value)?,
            _ => out[key] = value.clone(),
        }
    }
    Ok(out)
}

pub fn plan(a: &Asked, tasks: bool) -> Out<Plan> {
    let (cx, args) = (cx(a.app), a.args);
    let quiet = |method: &'static str, ask: Value, said: &str| Ok(Plan::quiet(change(a.app, method, ask, said)));
    let act = || own(a, if tasks { "task" } else { "activity" }, tasks);
    let on = args["on"] != false;
    match a.action {
        "add" => add(a, tasks),
        "change" => {
            let (act, mut set) = (act()?, values(args)?);
            for (from, to, kinds) in [("records", "links", &KINDS[..]), ("people", "people", &["contact"][..])] {
                if !args[from].is_null() {
                    set[to] = some(a, &args[from], kinds)?.iter().map(id).collect();
                }
            }
            if set == json!({}) {
                return Err(tell("Nothing to change was given."));
            }
            quiet("act.edit", json!({ "id": act, "set": set }), "Changed it.")
        }
        "pin" => {
            let (act, rec) = (act()?, record(&cx, a.db, &args["record"], &KINDS)?);
            if db::count(a.db, "SELECT count(*) FROM activity_links WHERE activity = ?1 AND record = ?2", [act, id(&rec)])? == 0 {
                return Err(tell("It is not on that record. Nothing was changed."));
            }
            quiet("act.pin", json!({ "id": act, "record": id(&rec), "on": on }), if on { "Pinned." } else { "Unpinned." })
        }
        "done" => quiet("act.done", json!({ "ids": [act()?], "done": on }), if on { "Marked as done." } else { "Open again." }),
        "done_many" => {
            let all = listed(a, tasks)?;
            let titles: Vec<String> = all.iter().map(|t| t.1.clone()).collect();
            let rows = vec![(a.t("card.count", &[]), all.len().to_string()), (a.t("card.which", &[]), names(a, &titles))];
            let ask = json!({ "ids": all.iter().map(|t| t.0).collect::<Vec<_>>(), "done": true });
            Ok(Plan::card(a.t("card.done", &[]), rows, &all, change(a.app, "act.done", ask, format!("Marked {} to-dos as done.", all.len()))))
        }
        "add_for_each" => {
            let (all, task) = (records(&cx, a.db, &args["records"], &KINDS)?, values(args)?);
            let mut rows = many(a, &all);
            rows.push((a.t("kind.task", &[]), args["title"].as_str().unwrap_or_default().into()));
            rows.extend(args["due"].as_str().map(|d| (a.t("card.due", &[]), d.to_string())));
            let touches = (seen(&all), task.to_string());
            let ask = json!({ "ids": all.iter().map(id).collect::<Vec<_>>(), "task": task });
            Ok(Plan::card(a.t("card.task_for_each", &[]), rows, &touches, change(a.app, "act.bulk", ask, format!("Added a to-do to {} records.", all.len()))))
        }
        _ => trash(a, tasks),
    }
}

/// Records of a list that may be empty.
fn some(a: &Asked, list: &Value, kinds: &[&str]) -> Out<Vec<Value>> {
    if list.as_array().is_none_or(Vec::is_empty) { Ok(vec![]) } else { records(&cx(a.app), a.db, list, kinds) }
}

fn add(a: &Asked, task: bool) -> Out<Plan> {
    let (cx, args) = (cx(a.app), a.args);
    let kind = if task { "task" } else { args["type"].as_str().ok_or_else(|| tell(format!("`type` must be one of {}. Nothing was added.", TALKS.join(", "))))? };
    let about = some(a, &args["records"], &KINDS)?;
    if about.is_empty() && !task {
        return Err(tell("`records` must say what this is about. Nothing was added."));
    }
    let mut ids: Vec<i64> = about.iter().map(id).collect();
    let people: Vec<i64> = if args["people"].is_null() {
        about.iter().filter(|r| r["kind"] == "contact" && !["note", "task"].contains(&kind)).map(id).collect()
    } else {
        some(a, &args["people"], &["contact"])?.iter().map(id).collect()
    };
    if args["only_these"] != true && !ids.is_empty() {
        let near = store_run(&cx, a.db, "act.links", &json!({ "ids": ids }))?;
        ids = near["links"].as_array().into_iter().flatten().filter_map(|l| l["id"].as_i64()).collect();
    }
    let mut ask = values(args)?;
    (ask["type"], ask["links"], ask["people"]) = (json!(kind), json!(ids), json!(people));
    let work = change(a.app, "act.add", ask, "");
    let said = format!("Added the {kind} to {} records.", ids.len());
    Ok(Plan::quiet(move |c| {
        let mut out = work(c)?["result"].clone();
        out["records"] = json!(ids);
        done(said, out)
    }))
}

/// The id under `key`, when it is one of a to-do or of an activity, as asked.
fn own(a: &Asked, key: &str, task: bool) -> Out<i64> {
    let id = a.args[key].as_i64().ok_or_else(|| tell(format!("`{key}` must be an id. customer_management_read and customer_management_tasks give them. Nothing was changed.")))?;
    is_one(a, id, task).map(|()| id)
}

fn is_one(a: &Asked, id: i64, task: bool) -> Out<()> {
    let kind = db::one(a.db, "SELECT type FROM activities WHERE id = ?1 AND type <> 'auto'", [id], |r| r.get::<_, String>(0))?;
    match kind.as_deref() {
        None => Err(tell(format!("There is no {} {id}. Nothing was changed.", if task { "to-do" } else { "activity" }))),
        Some("task") if !task => Err(tell(format!("{id} is a to-do. Use {} for it. Nothing was changed.", TASK.name))),
        Some(kind) if task && kind != "task" => Err(tell(format!("{id} is a {kind}, not a to-do. Use {} for it. Nothing was changed.", ACTIVITY.name))),
        Some(_) => Ok(()),
    }
}

/// Id, what it says, and how many records it is on, for the living ones that were named.
fn listed(a: &Asked, task: bool) -> Out<Vec<(i64, String, i64)>> {
    let ids = ids(&a.args[if task { "tasks" } else { "activities" }]);
    let sql = "SELECT a.type, coalesce(nullif(a.title, ''), nullif(a.body, ''), ''), (SELECT count(*) FROM activity_links WHERE activity = a.id) FROM activities a WHERE a.id = ?1 AND a.deleted_at IS NULL";
    let one = |id: &i64| {
        is_one(a, *id, task)?;
        let row = db::one(a.db, sql, [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))?;
        let (kind, text, on) = row.ok_or_else(|| tell(format!("{id} is in the trash. Nothing was changed.")))?;
        let line: String = text.lines().next().unwrap_or_default().chars().take(80).collect();
        Ok((*id, if line.is_empty() { a.t(&format!("kind.{kind}"), &[]) } else { line }, on))
    };
    if ids.is_empty() { Err(tell("Give at least one id. Nothing was changed.")) } else { ids.iter().map(one).collect() }
}

fn trash(a: &Asked, tasks: bool) -> Out<Plan> {
    let all = listed(a, tasks)?;
    let titles: Vec<String> = all.iter().map(|t| t.1.clone()).collect();
    let on: i64 = all.iter().map(|t| t.2).sum();
    let mut rows = vec![(a.t("card.count", &[]), all.len().to_string()), (a.t("card.which", &[]), names(a, &titles)), (a.t("card.on_records", &[]), on.to_string())];
    let series = a.args["series"] == true;
    if series {
        rows.push((a.t("card.note", &[]), a.t("card.series_note", &[])));
    }
    let ask = json!({ "ids": all.iter().map(|t| t.0).collect::<Vec<_>>(), "series": series });
    Ok(Plan::card(a.t("card.trash_activities", &[]), rows, &all, change(a.app, "act.trash", ask, format!("Moved {} to the trash.", all.len()))))
}

pub fn comment(a: &Asked) -> Out<Plan> {
    let args = a.args;
    let its = |key: &str| args[key].as_i64().ok_or_else(|| tell(format!("`{key}` must be an id. customer_management_read gives them. Nothing was changed.")));
    match a.action {
        "add" => Ok(Plan::quiet(change(a.app, "comment.save", json!({ "activity": its("activity")?, "body": args["text"] }), "Added the comment."))),
        "change" => Ok(Plan::quiet(change(a.app, "comment.save", json!({ "id": its("comment")?, "body": args["text"] }), "Changed the comment."))),
        _ => {
            let all = in_table(a, "comments", "body", "1", &[its("comment")?])?;
            let rows = vec![(a.t("card.text", &[]), all[0].1.chars().take(200).collect())];
            Ok(Plan::card(a.t("card.comment", &[]), rows, &all, change(a.app, "comment.remove", json!({ "id": all[0].0 }), "Deleted the comment.")))
        }
    }
}

pub fn file(a: &Asked) -> Out<Plan> {
    let all = in_table(a, "files", "name", "deleted_at IS NULL", &ids(&a.args[if a.action == "save" { "file" } else { "files" }]))?;
    let each: Vec<String> = all.iter().map(|x| x.1.clone()).collect();
    if a.action == "save" {
        let (cx, ask) = (cx(a.app), json!({ "id": all[0].0 }));
        let rows = vec![(a.t("card.which", &[]), names(a, &each)), (a.t("card.note", &[]), a.t("card.save_file_note", &[]))];
        return Ok(Plan::card(a.t("card.save_file", &[]), rows, &all, move |c| {
            let out = store_run(&cx, c, "file.out", &ask)?;
            Ok(json!({ "summary": format!("Saved {}.", each[0]), "result": { "name": each[0] }, "files": [out["file"]] }))
        }));
    }
    let rows = vec![(a.t("card.count", &[]), all.len().to_string()), (a.t("card.which", &[]), names(a, &each))];
    let ask = json!({ "ids": all.iter().map(|x| x.0).collect::<Vec<_>>() });
    Ok(Plan::card(a.t("card.trash_files", &[]), rows, &all, change(a.app, "file.trash", ask, format!("Moved {} files to the trash.", all.len()))))
}

/// Id and text of rows of a table, all of which must be there.
fn in_table(a: &Asked, table: &str, text: &str, only: &str, ids: &[i64]) -> Out<Vec<(i64, String)>> {
    let one = |id: &i64| {
        let row = db::one(a.db, &format!("SELECT {text} FROM {table} WHERE id = ?1 AND {only}"), [id], |r| r.get::<_, String>(0))?;
        row.map(|t| (*id, t)).ok_or_else(|| tell(format!("There is no such {} {id}. Nothing was done.", table.trim_end_matches('s'))))
    };
    if ids.is_empty() { Err(tell("Give the ids. Nothing was done.")) } else { ids.iter().map(one).collect() }
}
