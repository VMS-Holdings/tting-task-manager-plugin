use super::{COMMON, Story, model, story};
use crate::cx;
use crate::fields::TASK_TYPE;
use crate::more::plain;
use chrono::Duration;
use plugin_kit::App;
use plugin_kit::rpc::Rpc;
use plugin_kit::serde_json::{Value, json};

const MOST: usize = 4;
const QUIET_DAYS: i64 = 14;
const FAR: i64 = 180;

const TASK: &str = "You suggest what a salesperson should do next with one customer, company or deal.
The input is JSON: `record` with its values, `related` records, and `activities`, the newest first. Tasks with `done` false are already planned.
Suggest 1 to 4 things, the most urgent first:
- `title`: what to do, as a short to-do of at most 40 characters that names the thing, such as sending the quote for 30 units.
- `why`: one short sentence on what in the activities makes it needed.
- `refs`: the ids of the activities it comes from, at least one.
- `in_days`: in how many days from `today` it should be done, 0 for today. A day the customer named goes first.
- `task_type`: call, email or todo.
Do not repeat a planned task. Suggest only what the activities bear out: no discounts, promises or amounts nobody mentioned.";

fn schema() -> Value {
    json!({ "type": "object", "additionalProperties": false, "required": ["steps"], "properties": { "steps": { "type": "array", "maxItems": MOST, "items": {
        "type": "object", "additionalProperties": false, "required": ["title", "why", "refs", "in_days", "task_type"],
        "properties": { "title": { "type": "string" }, "why": { "type": "string" }, "refs": { "type": "array", "items": { "type": "integer" } },
            "in_days": { "type": "integer" }, "task_type": { "type": "string", "enum": TASK_TYPE } } } } } })
}

fn checked(story: &Story, answer: &Value) -> Vec<Value> {
    let today = cx::day_of(story.now);
    let step = |s: &Value| {
        let (title, why) = (plain::clip(s["title"].as_str()?, 120), plain::clip(s["why"].as_str()?, 400));
        let refs = story.refs(&s["refs"])?;
        let due = today + Duration::days(s["in_days"].as_i64()?.clamp(0, FAR));
        let kind = TASK_TYPE.iter().find(|t| s["task_type"] == **t).unwrap_or(&"todo");
        (!title.is_empty()).then(|| json!({ "title": title, "why": why, "refs": refs, "due": cx::iso(due), "task_type": kind, "rule": null }))
    };
    answer["steps"].as_array().into_iter().flatten().filter_map(step).take(MOST).collect()
}

/// A task is late, nothing is planned, nobody talked for two weeks, or the closing day has passed.
fn rules(app: &App, story: &Story) -> Vec<Value> {
    let (calc, today) = (&story.rec["calc"], cx::day_of(story.now));
    let step = |rule: &str, kind: &str, refs: Vec<i64>, vars: &[(&str, String)]| {
        json!({ "title": app.t(&format!("rule.{rule}.title"), vars), "why": app.t(&format!("rule.{rule}.why"), vars), "refs": refs, "due": cx::iso(today), "task_type": kind, "rule": rule })
    };
    let mut out = vec![];
    if let Some(late) = story.acts.iter().filter(|a| a["late"] == true).min_by_key(|a| a["due"].to_string()) {
        let kind = late["task_type"].as_str().unwrap_or("todo");
        out.push(step("late", kind, late["id"].as_i64().into_iter().collect(), &[("title", late["title"].as_str().unwrap_or_default().into())]));
    }
    if calc["next"].is_null() {
        out.push(step("nothing", "todo", vec![], &[]));
    }
    let since = calc["last_contact"].as_i64().or(story.rec["created_at"].as_i64()).unwrap_or(story.now);
    let days = (today - cx::day_of(since)).num_days();
    if days > QUIET_DAYS {
        out.push(step("silent", "call", vec![], &[("n", days.to_string())]));
    }
    if calc["close_late"] == true {
        out.push(step("closed", "todo", vec![], &[("day", story.rec["v"]["close"].as_str().unwrap_or_default().into())]));
    }
    out
}

/// `ai.next`.
pub fn next(app: &App, args: &Value) -> Rpc {
    let story = story(app, &args["id"], None)?;
    let answer = if story.acts.is_empty() { None } else { model(app, &format!("{TASK}\n{COMMON}"), &story.input(), &schema()) };
    let steps = answer.map(|a| checked(&story, &a)).unwrap_or_default();
    if steps.is_empty() {
        return Ok(story.by_rules(json!({ "steps": rules(app, &story) })));
    }
    story.keep(app, "next", json!({ "steps": steps }))
}
