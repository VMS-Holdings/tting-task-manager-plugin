//! What an assistant can do here: the same data and actions as the screen. What cannot be taken back shows a card first.
use crate::greet::{self, Greeting, ROWS_MAX, TEXT_MAX};
use plugin_kit::{App, Table};
use plugin_kit::rpc::{Out, Rpc, s};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{Act, Asked, Edit, Plan, Tool, done, tell};

const GREET: &str = "hello_greet";
const LIST: &str = "hello_greetings";
const EDIT: &str = "hello_edit";
const SAMPLE: &str = "hello_sample";
/// Greetings in one answer.
const MOST: usize = 100;

/// Every table, and how the assistant gets at it.
pub const DATA: &[Table] = &[Table { name: "greetings", reads: &[LIST], changes: &[GREET, EDIT, SAMPLE], why: "" }];

pub const TOOLS: &[Tool] = &[
    Tool {
        name: GREET,
        does: "Greets a person and keeps the greeting. Without `text` it uses the greeting set in the Hello plugin.",
        reads: false,
        props: || {
            json!({
                "name": { "type": "string", "description": "Who to greet. Without it, everyone." },
                "text": { "type": "string", "maxLength": TEXT_MAX, "description": "The whole greeting in your own words." },
            })
        },
        need: &[],
        covers: &["add"],
    },
    Tool {
        name: LIST,
        does: "The greetings kept so far, the newest first, 100 at a time. `count` is how many there are, and `more` says that there are older ones. `sample` marks made-up ones.",
        reads: true,
        props: || json!({ "before": { "type": "integer", "description": "Id of the last greeting you have. Gives the ones older than it." } }),
        need: &[],
        covers: &["state"],
    },
];

/// One for each kind of thing that is changed, and one for the sample.
pub const EDITS: &[Edit] = &[Edit {
    name: EDIT,
    does: "Changes the greetings.",
    props: || {
        json!({
            "ids": { "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": ROWS_MAX, "description": "Of greetings, from hello_greetings." },
            "text": { "type": "string", "maxLength": TEXT_MAX, "description": "For reword: the whole greeting." },
        })
    },
    acts: &[
        Act { name: "delete", does: "Deletes greetings.", needs: &["ids"], asks: true, covers: &["delete"] },
        Act { name: "reword", does: "Changes the text of one greeting. The answer holds the text it had.", needs: &["ids", "text"], asks: false, covers: &[] },
    ],
}, Edit {
    name: SAMPLE,
    does: "The made-up greetings to look around with.",
    props: || json!({}),
    acts: &[
        Act { name: "load", does: "Adds a few made-up greetings to look around.", needs: &[], asks: false, covers: &["sample.load"] },
        Act { name: "clear", does: "Deletes the made-up greetings. The person's own stay.", needs: &[], asks: true, covers: &["sample.clear"] },
    ],
}];

pub fn run(app: &App, name: &str, args: &Value) -> Rpc {
    if name == LIST {
        let c = app.db()?;
        let before = args["before"].as_i64();
        if let Some(id) = before && greet::get(&c, id)?.is_none() {
            return Err(tell(format!("No greeting {id} to look before. Ask again without `before`.")));
        }
        let mut rows = greet::list(&c, MOST + 1, before)?;
        let more = rows.len() > MOST;
        rows.truncate(MOST);
        return done(format!("{} greetings.", rows.len()), json!({ "greetings": rows.iter().map(Greeting::json).collect::<Vec<_>>(), "more": more, "count": greet::count(&c, false)? }));
    }
    let (name, text) = greet::row(&app.env(), &s(args, "name"), &s(args, "text"));
    let kept = app.write(|c| {
        let id = greet::add(c, &[(name, text.clone())], &plugin_kit::unique(), false)?[0];
        Ok(json!({ "id": id, "text": text, "count": greet::count(c, false)? }))
    })?;
    app.host.notify("notice.greeted", json!({ "text": text }));
    done(text, kept)
}

/// What an action would do now.
pub fn plan(a: &Asked) -> Out<Plan> {
    match (a.tool, a.action) {
        (EDIT, "delete") => {
            let mut ids: Vec<i64> = a.args["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
            ids.sort_unstable();
            ids.dedup();
            if ids.is_empty() || ids.len() > ROWS_MAX {
                return Err(tell(format!("`ids` must hold 1 to {ROWS_MAX} ids from {LIST}. Nothing was deleted.")));
            }
            let found = ids.iter().map(|id| greet::get(a.db, *id)?.ok_or_else(|| tell(format!("No greeting {id}. Nothing was deleted. {LIST} gives the ids there are.")))).collect::<Out<Vec<Greeting>>>()?;
            Ok(Plan::card(a.t("card.delete", &[]), which(a, &found), &found, move |c| done(format!("{} greetings deleted.", greet::delete(c, &ids)?.len()), json!({ "deleted": ids }))))
        }
        (EDIT, "reword") => {
            let text = greet::clip(a.args["text"].as_str().unwrap_or_default(), TEXT_MAX);
            let [id] = a.args["ids"].as_array().map(Vec::as_slice).unwrap_or_default() else {
                return Err(tell("`ids` must hold one id. Nothing was changed."));
            };
            let id = id.as_i64().unwrap_or_default();
            if text.is_empty() {
                return Err(tell("`text` is empty. Nothing was changed."));
            }
            if greet::get(a.db, id)?.is_none() {
                return Err(tell(format!("No greeting {id}. Nothing was changed. {LIST} gives the ids there are.")));
            }
            Ok(Plan::quiet(move |c| {
                let was = greet::reword(c, id, &text)?.map(|g| g.text);
                done(text.clone(), json!({ "id": id, "text": text, "was": was }))
            }))
        }
        (SAMPLE, "clear") => {
            let found = greet::samples(a.db)?;
            if found.is_empty() {
                return Err(tell("There are no sample greetings to delete."));
            }
            Ok(Plan::card(a.t("card.clear_sample", &[]), which(a, &found), &found, |c| done("Sample greetings deleted.", json!({ "n": greet::clear_sample(c)? }))))
        }
        _ => {
            let env = a.app.env();
            Ok(Plan::quiet(move |c| {
                let added = greet::load_sample(c, &env)?;
                done(if added { "Sample greetings added. They are made up." } else { "The sample greetings are there already." }, json!({ "added": added }))
            }))
        }
    }
}

/// The rows of a card: every greeting it is about, because a person says yes only to what they can see.
fn which(a: &Asked, found: &[Greeting]) -> Vec<(String, String)> {
    let lines: Vec<String> = found.iter().map(|g| if g.name.is_empty() { g.shown().to_string() } else { format!("{}: {}", g.name, g.shown()) }).collect();
    vec![(a.t("card.count", &[]), found.len().to_string()), (a.t("card.which", &[]), lines.join("\n"))]
}
