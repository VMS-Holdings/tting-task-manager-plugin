//! The tool that adds. What it adds can be removed again.
use super::plain::{cx, id, moment, name, record, records, store_run, values};
use crate::cx::Cx;
use crate::fields::{CALL_OUTCOME, CHANNEL, DIRECTION, KINDS, MEETING_OUTCOME, PRIORITY, REPEAT_UNIT, TASK_TYPE};
use plugin_kit::rpc::{Out, Rpc};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{Tool, done, tell};
use plugin_kit::{App, db};

const ACTS: [&str; 5] = ["note", "call", "meeting", "message", "task"];

pub const ADD: Tool = Tool {
    name: "customer_management_add",
    does: "Adds one contact, company, deal, note, call, meeting, message, task or comment, or made-up sample data. A call, meeting or message is only written down: nothing is sent or dialed. When a record with the same email or domain is there, nothing is added and it is named.",
    reads: false,
    props,
    need: &["what"],
    covers: &["rec.add", "act.add", "act.links", "comment.save", "sample.load"],
};

/// The arguments of an activity, as `edit` takes them too.
pub fn activity_props() -> Value {
    json!({
        "text": { "type": "string", "description": "What was said or noted." }, "at": { "type": "string", "description": "YYYY-MM-DDTHH:MM in the user's time. Now without it." },
        "end_at": { "type": "string", "description": "YYYY-MM-DDTHH:MM. A meeting takes an hour without it." },
        "outcome": { "type": "string", "enum": ([CALL_OUTCOME, MEETING_OUTCOME].concat()), "description": "The first seven are for calls, the others for meetings." },
        "direction": { "type": "string", "enum": DIRECTION, "description": "Of a call or message: out from the user, in from the customer." }, "channel": { "type": "string", "enum": CHANNEL, "description": "Of a message." },
        "title": { "type": "string", "description": "Of a task." }, "due": { "type": "string", "description": "Of a task, YYYY-MM-DD." }, "due_time": { "type": "string", "description": "HH:MM" },
        "task_type": { "type": "string", "enum": TASK_TYPE }, "priority": { "type": "string", "enum": PRIORITY },
        "remind": { "type": "integer", "minimum": 0, "description": "A notice this many minutes before the task is due, 0 on time. A task without a time counts from 9:00." },
        "repeat": { "type": "object", "additionalProperties": false, "required": ["every", "unit"], "properties": { "every": { "type": "integer", "minimum": 1, "maximum": 365 }, "unit": { "type": "string", "enum": REPEAT_UNIT } } },
        "owner": { "type": "string", "description": "Whose it is, by name." },
    })
}

fn props() -> Value {
    let reference = json!({ "type": ["integer", "string"] });
    let mut all = json!({
        "what": { "type": "string", "enum": ([&KINDS[..], &ACTS, &["comment", "sample"]].concat()) },
        "values": { "type": "object", "description": "Of a contact (last, first, email, phone, mobile, job, city, lifecycle, status, role, owner), company (name, domain, industry, phone, city, employees, revenue, descr, …) or deal (name, stage by its name, amount in whole units, close YYYY-MM-DD, priority, dtype, next_step, descr, …). customer_management_setup lists every field." },
        "records": { "type": "array", "items": reference, "description": "Ids or names of what it belongs to: the company of a contact, the company and contacts of a deal, what an activity is about." },
        "new_company": { "type": "string", "description": "A company to add with this contact or deal, unless one of this name is there." },
        "only_these": { "type": "boolean", "description": "Puts an activity on `records` only. Without it, it goes onto their company and open deals too, as on the screen." },
        "activity": { "type": "integer", "description": "The activity a comment is for." },
    });
    for (key, prop) in activity_props().as_object().into_iter().flatten() {
        all[key] = prop.clone();
    }
    all
}

/// The arguments of an activity under the names the store has.
pub fn activity(args: &Value) -> Out<Value> {
    let mut out = json!({});
    for key in activity_props().as_object().into_iter().flatten().map(|(k, _)| k).filter(|k| args.get(*k).is_some()) {
        let (to, value) = match key.as_str() {
            "text" => ("body", args[key].clone()),
            "at" | "end_at" => (key.as_str(), moment(&args[key])?),
            key => (key, args[key].clone()),
        };
        out[to] = value;
    }
    Ok(out)
}

pub fn run(app: &App, args: &Value) -> Rpc {
    let cx = cx(app);
    app.write(|c| {
        let out = match args["what"].as_str().unwrap_or_default() {
            "sample" => {
                let n = store_run(&cx, c, "sample.load", &json!({}))?["added"].clone();
                done(if n == 0 { "The sample is there already.".into() } else { format!("{n} made-up records added.") }, json!({ "added": n }))
            }
            "comment" => {
                let out = store_run(&cx, c, "comment.save", &json!({ "activity": args["activity"], "body": args["text"] }))?;
                done("Comment added.", out)
            }
            kind if KINDS.contains(&kind) => add_record(&cx, c, kind, args),
            kind if ACTS.contains(&kind) => add_activity(&cx, c, kind, args),
            _ => Err(tell("`what` must name what to add.")),
        }?;
        db::bump(c)?;
        Ok(out)
    })
}

fn add_record(cx: &Cx, c: &Connection, kind: &str, args: &Value) -> Rpc {
    let others: Vec<&str> = KINDS.into_iter().filter(|k| *k != kind).collect();
    let ties: Vec<i64> = if args["records"].is_null() { vec![] } else { records(cx, c, &args["records"], &others)?.iter().map(id).collect() };
    let v = values(cx, c, kind, &args["values"])?;
    let out = store_run(cx, c, "rec.add", &json!({ "kind": kind, "v": v, "links": ties, "new_company": args["new_company"] }))?;
    let rec = record(cx, c, &out["id"], &KINDS)?;
    done(format!("Added the {kind} {}.", name(&rec)), json!({ "id": out["id"], "batch": out["batch"] }))
}

fn add_activity(cx: &Cx, c: &Connection, kind: &str, args: &Value) -> Rpc {
    let about = if args["records"].is_null() { vec![] } else { records(cx, c, &args["records"], &KINDS)? };
    if about.is_empty() && kind != "task" {
        return Err(tell("`records` must say what this is about. Nothing was added."));
    }
    let mut ids: Vec<i64> = about.iter().map(id).collect();
    let people: Vec<i64> = about.iter().filter(|r| r["kind"] == "contact" && !["note", "task"].contains(&kind)).map(id).collect();
    if args["only_these"] != true && !ids.is_empty() {
        let near = store_run(cx, c, "act.links", &json!({ "ids": ids }))?;
        ids = near["links"].as_array().into_iter().flatten().filter_map(|l| l["id"].as_i64()).collect();
    }
    let mut ask = activity(args)?;
    (ask["type"], ask["links"], ask["people"]) = (json!(kind), json!(ids), json!(people));
    let out = store_run(cx, c, "act.add", &ask)?;
    done(format!("Added the {kind} to {} records.", ids.len()), json!({ "id": out["id"], "batch": out["batch"], "records": ids }))
}
