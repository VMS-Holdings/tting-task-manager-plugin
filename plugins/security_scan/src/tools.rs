//! What an assistant can do here. Reaching a site always shows a card first: the person says yes to that target and that check.
use crate::app::App;
use crate::bbot::{self, PASSIVE, WEB};
use crate::rpc::{Fault, Out, Rpc, USER_ERROR, s};
use crate::store::{self, STATES};
use serde_json::{Value, json};
use std::sync::Arc;

const LIST: &str = "security_scan_findings";
const EDIT: &str = "security_scan_edit";
const ASKS: [&str; 2] = ["add_target", "scan"];
const FREE: [&str; 3] = ["ignore", "reopen", "note"];
const TOP: usize = 100;
/// The methods a person allows each time, also when the assistant presses their button on the screen.
pub const PRESS_ASKS: [&str; 4] = ["target.add", "target.delete", "scan.start", "sample.clear"];
/// The methods of the screen without a tool, and why.
const LEFT_OUT: [(&str, &str); 9] = [
    ("rev", "Only tells the screen to read again."),
    ("engine.check", "A scan says by itself when BBOT is missing."),
    ("target.delete", "The person removes a site with its history."),
    ("finding.explain", "The assistant explains a finding itself."),
    ("finding.task", "The assistant has the app's own task tools."),
    ("route", "The assistant chooses the check itself."),
    ("logs.check", "A log holds visitors' addresses: it stays on the screen and is not kept."),
    ("sample.load", "A look around for a person."),
    ("sample.clear", "A look around for a person."),
];

pub fn left_out() -> Value {
    LEFT_OUT.iter().map(|(method, why)| (method.to_string(), json!(why))).collect::<serde_json::Map<_, _>>().into()
}

fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let mut lines = vec![
        "- `ignore`: Sets finding `id` aside as not a problem.",
        "- `reopen`: Puts finding `id` back on the list.",
        "- `note`: Keeps `text`, what fixed finding `id`. It is shown whenever the same finding turns up. An empty text removes it.",
    ];
    let mut actions = FREE.to_vec();
    if !outside {
        lines.insert(0, "- `scan`: Checks target `id` at `level`: `passive` reads public records without touching the site, `web` visits it. Takes minutes and returns at once; read the result later. The user approves it on a card.");
        lines.insert(0, "- `add_target`: Adds `value`, a domain or web address the user owns or may test. The user confirms that on a card.");
        actions.splice(0..0, ASKS);
    }
    let mut props = json!({ "action": { "type": "string", "enum": actions }, "id": { "type": "integer", "description": "From security_scan_findings." }, "text": { "type": "string", "maxLength": store::NOTE_TOP } });
    if !outside {
        props["value"] = json!({ "type": "string" });
        props["level"] = json!({ "type": "string", "enum": [PASSIVE, WEB] });
    }
    let mut edit = json!({ "name": EDIT, "description": format!("Works with the security scanner.\n{}", lines.join("\n")), "annotations": { "readOnlyHint": false, "destructiveHint": false },
        "inputSchema": { "type": "object", "properties": props, "required": ["action"], "additionalProperties": false } });
    if !outside {
        edit["ask"] = json!(ASKS);
        edit["covers"] = json!(["target.add", "scan.start", "finding.state", "finding.note"]);
    }
    let mut read = json!({ "name": LIST, "annotations": { "readOnlyHint": true },
        "description": "Targets of the security scanner with their latest scans, and what was found, the most severe first. `gone`: the last scan no longer saw it. A scan with status `failed` found nothing out: never call that target safe.",
        "inputSchema": { "type": "object", "additionalProperties": false, "properties": {
            "state": { "type": "string", "enum": STATES, "description": "Without it, `open`." }, "target_id": { "type": "integer" } } } });
    if !outside {
        read["covers"] = json!(["state"]);
    }
    vec![read, edit]
}

struct Plan {
    title: String,
    rows: Vec<(String, String)>,
    stamp: String,
}

fn plan(app: &App, args: &Value, lang: &str) -> Out<Plan> {
    let texts = app.env().texts;
    let say = |k: &str| texts.t(lang, k, &[]);
    if args["action"] == "add_target" {
        let value = bbot::target(&s(args, "value")).map_err(|_| tell("`value` must be one domain or one http(s) address, not a range"))?;
        return Ok(Plan { title: say("card.add_target"), rows: vec![(say("card.target"), value.clone()), (say("card.promise"), say("target.confirm"))], stamp: value });
    }
    let level = s(args, "level");
    if ![PASSIVE, WEB].contains(&level.as_str()) {
        return Err(tell("`level` must be `passive` or `web`"));
    }
    let c = app.db()?;
    let (id, value) = store::target(&c, args["id"].as_i64().unwrap_or_default()).map_err(|_| tell("No such target. Read security_scan_findings, or add it with `add_target`."))?;
    if store::running(&c)? {
        return Err(tell("Another scan is running. Wait until it ends."));
    }
    if level == PASSIVE && !bbot::has_public_records(&value) {
        return Err(tell("`passive` needs a domain. Use `web` for this target."));
    }
    Ok(Plan {
        title: say("card.scan"),
        rows: vec![(say("card.target"), value.clone()), (say("card.level"), say(&format!("level.{level}"))), (say("card.reach"), say(&format!("level.{level}_desc")))],
        stamp: format!("{id}|{value}|{level}"),
    })
}

pub fn call(app: &Arc<App>, name: &str, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let done = |said: String, result: Value| Ok(json!({ "summary": said, "result": result }));
    if name == LIST {
        let c = app.db()?;
        let state = args["state"].as_str().unwrap_or("open");
        let wanted = |f: &Value| f["state"] == state && (args["target_id"].is_null() || f["target_id"] == args["target_id"]);
        let rows: Vec<Value> = store::findings(&c, 5000)?.into_iter().filter(wanted).collect();
        return done(format!("{} findings ({state})", rows.len()), json!({ "targets": store::targets(&c)?, "total": rows.len(), "findings": rows.into_iter().take(TOP).collect::<Vec<_>>() }));
    }
    if name != EDIT {
        return Err(tell(format!("unknown tool: {name}")));
    }
    let action = s(args, "action");
    if ASKS.contains(&action.as_str()) {
        if outside {
            return Err(tell(format!("`{action}` works only in a conversation inside the app, where the user can approve it")));
        }
        let plan = plan(app, args, "en")?;
        if given != Some(&json!(plan.stamp)) {
            return Err(tell("This needs the user's approval on a card in the app. Nothing was done."));
        }
        if action == "add_target" {
            return done(format!("Added {}", plan.stamp), app.call("target.add", &json!({ "value": plan.stamp, "confirmed": true }))?);
        }
        let started = app.start_scan(args["id"].as_i64().unwrap_or_default(), &s(args, "level"))?;
        return done("The scan started. It takes minutes; read security_scan_findings later.".into(), started);
    }
    let id = args["id"].as_i64().unwrap_or_default();
    let no_finding = |e: Fault| if e.1 == "error.no_finding" { tell(format!("No finding {id}")) } else { e };
    match action.as_str() {
        "ignore" => app.call("finding.state", &json!({ "id": id, "state": "ignored" })),
        "reopen" => app.call("finding.state", &json!({ "id": id, "state": "open" })),
        "note" => app.call("finding.note", args),
        _ => return Err(tell(format!("`action` must be one of: {}, {}", ASKS.join(", "), FREE.join(", ")))),
    }
    .map_err(no_finding)?;
    done(format!("Done: {action} {id}"), json!({ "id": id }))
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    if name != EDIT {
        return Err(tell(format!("unknown tool: {name}")));
    }
    let plan = plan(app, args, lang)?;
    let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
    Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
}
