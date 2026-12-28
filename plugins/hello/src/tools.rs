//! What an assistant can do here: the same data and actions as the screen. What cannot be taken back shows a card first. The card
//! and the work are one plan, made again when it runs: when what it would touch is no longer what the card showed, nothing happens.
use crate::app::App;
use crate::greet::{self, Greeting, NAME_MAX};
use crate::rpc::{Fault, Out, Rpc, USER_ERROR};
use crate::text::Texts;
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

const GREET: &str = "hello_greet";
const LIST: &str = "hello_greetings";
const EDIT: &str = "hello_edit";
const MOST: usize = 100;
/// Greetings named on a card.
const NAMED: usize = 5;

/// One action of `hello_edit`.
struct Act {
    name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    /// A person approves it on a card.
    asks: bool,
}

const ACTS: [Act; 3] = [
    Act { name: "delete", does: "Removes 1 to 100 greetings.", needs: &["ids"], asks: true },
    Act { name: "load_sample", does: "Adds a few made-up greetings to look around.", needs: &[], asks: false },
    Act { name: "clear_sample", does: "Removes the made-up greetings. The person's own stay.", needs: &[], asks: true },
];

/// An error for the assistant, in plain English.
fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let acts: Vec<&Act> = ACTS.iter().filter(|a| !outside || !a.asks).collect();
    let line = |a: &&Act| {
        let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs `{}`.", a.needs.join("`, `")) };
        format!("- `{}`: {}{needs}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
    };
    let all = json!({ "ids": { "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": MOST, "description": "Of greetings, from hello_greetings." } });
    let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
    for k in acts.iter().flat_map(|a| a.needs) {
        props.insert(k.to_string(), all[*k].clone());
    }
    let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
    let mut edit = json!({ "name": EDIT, "description": format!("Changes the greetings.\n{}", acts.iter().map(line).collect::<Vec<_>>().join("\n")),
        "inputSchema": schema(Value::Object(props), &["action"]), "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() } });
    if !asking.is_empty() {
        edit["ask"] = json!(asking);
    }
    vec![
        json!({ "name": GREET, "description": "Greets a person with the greeting set in the Hello plugin, and keeps the greeting.", "annotations": { "readOnlyHint": false },
            "inputSchema": schema(json!({ "name": { "type": "string", "description": "Who to greet. Without it, everyone." } }), &[]) }),
        json!({ "name": LIST, "description": "The greetings kept so far, the newest first, at most 100. `sample` marks made-up ones.", "annotations": { "readOnlyHint": true },
            "inputSchema": schema(json!({}), &[]) }),
        edit,
    ]
}

type Work = Box<dyn FnOnce(&Connection) -> Rpc>;

struct Plan {
    title: String,
    rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    stamp: String,
    work: Work,
}

fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

/// What an action would do now. The card is in `lang`, the language the person reads.
fn plan(app: &App, c: &Connection, args: &Value, texts: &Texts, lang: &str) -> Out<(&'static Act, Plan)> {
    let name = args["action"].as_str().unwrap_or_default();
    let act = ACTS.iter().find(|a| a.name == name).ok_or_else(|| tell(format!("`action` must be one of: {}", ACTS.map(|a| a.name).join(", "))))?;
    let say = |key: &str, vars: &[(&str, String)]| texts.t(lang, key, vars);
    let plan = match act.name {
        "delete" => {
            let mut ids: Vec<i64> = args["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
            ids.sort_unstable();
            ids.dedup();
            if ids.is_empty() || ids.len() > MOST {
                return Err(tell(format!("`ids` must hold 1 to {MOST} ids")));
            }
            let found = ids.iter().map(|id| greet::get(c, *id)?.ok_or_else(|| tell(format!("No greeting {id}. Nothing was removed.")))).collect::<Out<Vec<Greeting>>>()?;
            let mut lines: Vec<String> = found.iter().take(NAMED).map(|g| g.shown().to_string()).collect();
            if found.len() > NAMED {
                lines.push(say("card.more", &[("n", (found.len() - NAMED).to_string())]));
            }
            let rows = vec![(say("card.count", &[]), found.len().to_string()), (say("card.which", &[]), lines.join("\n"))];
            let work: Work = Box::new(move |c| done(format!("{} greetings removed.", greet::delete(c, &ids)?.len()), json!({ "removed": ids })));
            Plan { title: say("card.delete", &[]), rows, stamp: stamp(&found), work }
        }
        "clear_sample" => {
            let n = greet::count(c, true)?;
            if n == 0 {
                return Err(tell("There is no sample to remove."));
            }
            let work: Work = Box::new(|c| done("Sample removed.", json!({ "n": greet::clear_sample(c)? })));
            Plan { title: say("card.clear_sample", &[]), rows: vec![(say("card.count", &[]), n.to_string())], stamp: stamp(&n), work }
        }
        _ => {
            let e = app.env();
            let work: Work = Box::new(move |c| {
                let added = greet::load_sample(c, &e.config, &e.texts, &e.lang)?;
                done(if added { "Sample greetings added. They are made up." } else { "The sample is there already." }, json!({ "added": added }))
            });
            Plan { title: String::new(), rows: vec![], stamp: String::new(), work }
        }
    };
    Ok((act, plan))
}

fn run(app: &App, name: &str, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let mut c = app.db()?;
    match name {
        LIST => {
            let rows = greet::list(&c, MOST)?;
            return done(format!("{} greetings.", rows.len()), json!({ "greetings": rows.iter().map(Greeting::json).collect::<Vec<_>>(), "count": greet::count(&c, false)? }));
        }
        GREET => {
            let name = greet::clip(args["name"].as_str().unwrap_or_default(), NAME_MAX);
            let text = app.words(&name);
            let id = greet::add(&c, &[(name, text.clone())], &greet::batch(), false)?[0];
            app.host.notify("notice.greeted", json!({ "text": text }));
            return done(text.clone(), json!({ "id": id, "text": text, "count": greet::count(&c, false)? }));
        }
        EDIT => {}
        _ => return Err(tell(format!("unknown tool: {name}"))),
    }
    let e = app.env();
    let tx = c.transaction()?;
    let (act, plan) = plan(app, &tx, args, &e.texts, &e.lang)?;
    if act.asks && outside {
        return Err(tell(format!("`{}` works only in a conversation inside the app, where the user can approve it", act.name)));
    }
    if act.asks && given != Some(&json!(plan.stamp)) {
        return Err(tell(if given.is_some() {
            "What this would remove changed after the user approved it, so nothing was done. Call it again to show a new card."
        } else {
            "This needs the user's approval on a card in the app. Nothing was done."
        }));
    }
    let out = (plan.work)(&tx)?;
    tx.commit()?;
    Ok(out)
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    run(app, name, args, stamp, outside)
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    if name != EDIT {
        return Err(tell(format!("unknown tool: {name}")));
    }
    let c = app.db()?;
    let (_, plan) = plan(app, &c, args, &app.env().texts, lang)?;
    let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
    Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
}
