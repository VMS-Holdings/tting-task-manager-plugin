use super::{COMMON, model, says_schema, story};
use plugin_kit::App;
use plugin_kit::rpc::Rpc;
use plugin_kit::serde_json::{Value, json};

const MOST: usize = 4;

const TASK: &str = "You tell a salesperson where things stand with one customer, company or deal, so that they need not read everything again.
The input is JSON: `record` with its values, `related` records, and `activities`, the newest first.
Write 2 to 4 short sentences, each about one thing and at most 90 characters: what the customer wants and what was agreed, what is still open, and what comes next and when. The newest activity counts when two disagree. An activity that has not happened yet is a plan.
Each sentence says only what the activities say, and names in `refs` the ids of the activities it comes from. Copy names, amounts and conditions exactly. Do not guess, praise or advise.";

/// `ai.summary`.
pub fn summary(app: &App, args: &Value) -> Rpc {
    let story = story(app, &args["id"], None)?;
    if story.acts.is_empty() {
        return Ok(json!({ "none": true }));
    }
    let answer = model(app, &format!("{TASK}\n{COMMON}"), &story.input(), &says_schema(MOST));
    let says = answer.map(|a| story.says(&a, MOST)).unwrap_or_default();
    if !says.is_empty() {
        return story.keep(app, "summary", json!({ "says": says }));
    }
    let past = |a: &&Value| if a["type"] == "task" { !a["done_at"].is_null() } else { a["at"].as_i64().is_some_and(|at| at <= story.now) };
    let last = story.acts.iter().filter(past).max_by_key(|a| a["done_at"].as_i64().or(a["at"].as_i64()));
    let next = story.acts.iter().find(|a| a["id"] == story.rec["calc"]["next"]["id"]);
    Ok(story.by_rules(json!({ "says": [], "facts": { "last": last, "next": next, "n": story.total } })))
}
