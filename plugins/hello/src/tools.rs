//! What an assistant can do here: the same data and actions as the screen. What cannot be taken back shows a card first.
use crate::greet::{self, Greeting, NAME_MAX, TEXT_MAX};
use plugin_kit::{App, Table};
use plugin_kit::rpc::{Out, Rpc};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{Act, Asked, Edit, Plan, Tool, done, tell};

const GREET: &str = "hello_greet";
const LIST: &str = "hello_greetings";
const EDIT: &str = "hello_edit";
const SAMPLE: &str = "hello_sample";
const MOST: usize = 100;
/// Greetings named on a card.
const NAMED: usize = 5;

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
        does: "The greetings kept so far, the newest first, 100 at a time. `more`: there are older ones. `sample` marks made-up ones.",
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
            "ids": { "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": MOST, "description": "Of greetings, from hello_greetings." },
            "text": { "type": "string", "maxLength": TEXT_MAX, "description": "For reword: the whole greeting." },
        })
    },
    acts: &[
        Act { name: "delete", does: "Removes 1 to 100 greetings.", needs: &["ids"], asks: true, covers: &["delete"] },
        Act { name: "reword", does: "Changes the text of one greeting. The answer holds the text it had.", needs: &["ids", "text"], asks: false, covers: &[] },
    ],
}, Edit {
    name: SAMPLE,
    does: "The made-up greetings to look around with.",
    props: || json!({}),
    acts: &[
        Act { name: "load", does: "Adds a few made-up greetings to look around.", needs: &[], asks: false, covers: &["sample.load"] },
        Act { name: "clear", does: "Removes the made-up greetings. The person's own stay.", needs: &[], asks: true, covers: &["sample.clear"] },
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
    let name = greet::clip(args["name"].as_str().unwrap_or_default(), NAME_MAX);
    let own = greet::clip(args["text"].as_str().unwrap_or_default(), TEXT_MAX);
    let text = if own.is_empty() { greet::words(&app.env(), &name) } else { own };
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
            if ids.is_empty() || ids.len() > MOST {
                return Err(tell(format!("`ids` must hold 1 to {MOST} ids from {LIST}. Nothing was removed.")));
            }
            let found = ids.iter().map(|id| greet::get(a.db, *id)?.ok_or_else(|| tell(format!("No greeting {id}. Nothing was removed. {LIST} gives the ids there are.")))).collect::<Out<Vec<Greeting>>>()?;
            let mut lines: Vec<String> = found.iter().take(NAMED).map(|g| g.shown().to_string()).collect();
            if found.len() > NAMED {
                lines.push(a.t("card.more", &[("n", (found.len() - NAMED).to_string())]));
            }
            let rows = vec![(a.t("card.count", &[]), found.len().to_string()), (a.t("card.which", &[]), lines.join("\n"))];
            Ok(Plan::card(a.t("card.delete", &[]), rows, &found, move |c| done(format!("{} greetings removed.", greet::delete(c, &ids)?.len()), json!({ "removed": ids }))))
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
            let n = greet::count(a.db, true)?;
            if n == 0 {
                return Err(tell("There is no sample to remove."));
            }
            let rows = vec![(a.t("card.count", &[]), n.to_string())];
            Ok(Plan::card(a.t("card.clear_sample", &[]), rows, &n, |c| done("Sample removed.", json!({ "n": greet::clear_sample(c)? }))))
        }
        _ => {
            let env = a.app.env();
            Ok(Plan::quiet(move |c| {
                let added = greet::load_sample(c, &env)?;
                done(if added { "Sample greetings added. They are made up." } else { "The sample is there already." }, json!({ "added": added }))
            }))
        }
    }
}
