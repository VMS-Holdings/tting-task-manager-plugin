use super::{COMMON, Story, model, story};
use crate::cx::{self, Cx, How};
use crate::more::when::{self, Base, Lean};
use crate::more::{money, plain};
use crate::store;
use plugin_kit::rpc::{Rpc, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, db};
use std::collections::HashSet;

const FIELDS: [&str; 5] = ["stage", "amount", "close", "next_step", "descr"];
const MOST: usize = 10;

const TASK: &str = "You find which values of a deal the latest talks have changed, so that a salesperson can approve them.
The input is JSON: `record` with the values the deal has now, `stages` in order, and `activities`, the newest first.
Give a row for each value the activities clearly change:
- `field`: stage, amount, close (the day the deal is expected to close), next_step (the one thing agreed to happen next) or descr (what the deal is about).
- `value`: for stage, one name out of `stages` exactly as written. For amount and close, the words of the activity copied exactly, such as 3,380만 원 or the end of January. For next_step and descr, one short sentence.
- `activity`: the id of the activity that says it.
Leave out a value that stays as it is, that was only asked about or wished for, or that you would have to guess. A price for one unit is not the amount of the deal. Move the stage only when the talk shows that the deal is there. Give no rows when nothing changed.";

/// `ai.values`.
pub fn values(app: &App, args: &Value) -> Rpc {
    let story = story(app, &args["id"], args["activity"].as_i64())?;
    if story.kind() != "deal" {
        return Err(user("error.not_found"));
    }
    let names: Vec<(i64, String)> = store::stages(&app.db()?)?.into_iter().map(|s| (s.id, s.name)).collect();
    let mut input = story.input();
    input["stages"] = names.iter().map(|s| s.1.clone()).collect();
    let schema = json!({ "type": "object", "additionalProperties": false, "required": ["rows"], "properties": { "rows": { "type": "array", "maxItems": MOST, "items": {
        "type": "object", "additionalProperties": false, "required": ["field", "value", "activity"],
        "properties": { "field": { "type": "string", "enum": FIELDS }, "value": { "type": "string" }, "activity": { "type": "integer" } } } } } });
    let answer = if story.acts.is_empty() { None } else { model(app, &format!("{TASK}\n{COMMON}"), &input, &schema) };
    let Some(answer) = answer else { return Ok(json!({ "by": "rules", "rows": [] })) };
    let c = app.db()?;
    let cx = Cx::new(app, How::Person);
    let refused: HashSet<(i64, String)> = db::all(&c, "SELECT activity, field FROM refused WHERE record = ?1", [story.id], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
    let mut seen = HashSet::new();
    let mut rows = vec![];
    for said in answer["rows"].as_array().into_iter().flatten() {
        let Some((field, activity, value)) = checked(&story, &names, said) else { continue };
        if value == story.rec["v"][field] || refused.contains(&(activity, field.to_string())) || !seen.insert((activity, field)) {
            continue;
        }
        rows.push(row(&cx, &c, &story, field, activity, &value));
    }
    Ok(json!({ "by": "model", "rows": rows }))
}

fn row(cx: &Cx, c: &Connection, story: &Story, field: &str, activity: i64, value: &Value) -> Value {
    let now = &story.rec["v"][field];
    let at = story.acts.iter().find(|a| a["id"] == activity).map(|a| a["at"].clone());
    let text = |v: &Value| store::value_text(cx, c, "deal", field, v);
    json!({ "field": field, "now": now, "value": value, "now_text": text(now), "value_text": text(value), "activity": activity, "at": at })
}

/// The value as it is stored, when the activity it names bears it out. Days count from the day of that activity.
fn checked(story: &Story, stages: &[(i64, String)], said: &Value) -> Option<(&'static str, i64, Value)> {
    let field = *FIELDS.iter().find(|f| said["field"] == **f)?;
    let act = story.acts.iter().find(|a| a["id"] == said["activity"])?;
    let words = plain::clip(said["value"].as_str()?, 1000);
    let mut source = format!("{}\n{}", act["title"].as_str().unwrap_or_default(), act["body"].as_str().unwrap_or_default());
    for c in act["comments"].as_array().into_iter().flatten() {
        source += &format!("\n{}", c["body"].as_str().unwrap_or_default());
    }
    let value = match field {
        "stage" => json!(stages.iter().find(|s| plain::key(&s.1) == plain::key(&words))?.0),
        "amount" => {
            let amount = money::read(&words, &story.currency).filter(|n| *n >= 0)?;
            money::said(&source, amount, &story.currency).then_some(json!(amount))?
        }
        "close" => {
            let base = Base::at(story.written(act), &story.lang);
            let day = when::read(&words, base, Lean::Ahead);
            let said = plain::holds(&source, &words) || when::days(&source, base).iter().flatten().any(|d| Some(*d) == day.day);
            json!(cx::iso(day.day.filter(|_| said && !day.doubt)?))
        }
        _ => json!(Some(words).filter(|w| !w.is_empty() && !money::unknown(w, &source, &[], &story.currency) && !story.strange_day(w, &story.days(act)))?),
    };
    Some((field, act["id"].as_i64()?, value))
}

/// `ai.refuse`: the same activity does not bring the value up again.
pub fn refuse(app: &App, args: &Value) -> Rpc {
    let (Some(id), Some(activity), Some(field)) = (args["id"].as_i64(), args["activity"].as_i64(), FIELDS.iter().find(|f| args["field"] == **f)) else {
        return Err(user("error.not_found"));
    };
    app.write(|c| {
        c.execute("INSERT OR IGNORE INTO refused (record, activity, field) SELECT id, ?2, ?3 FROM records WHERE id = ?1", (id, activity, field))?;
        Ok(json!({}))
    })
}
