//! What the plugin is made of. `call` is the whole list of what the screen can ask for.
use crate::greet::{self, NAME_MAX, ROWS_MAX, TEXT_MAX};
use crate::reader::{self, NOTE_MAX};
use crate::tools;
use plugin_kit::rpc::{Out, Rpc, not_found, s, user};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{Asked, Edit, Plan, Tool};
use plugin_kit::{App, Plugin, Table, db};

/// Rows the screen begins with, and gets more of each time it asks for more.
const SHOWN: usize = 200;

pub struct This;

impl Plugin for This {
    fn id(&self) -> &'static str {
        "hello"
    }

    fn migrations(&self) -> &'static [&'static str] {
        &[
            include_str!("../migrations/0001_greetings.sql"),
            include_str!("../migrations/0002_greetings.sql"),
            include_str!("../migrations/0003_greetings.sql"),
        ]
    }

    fn methods(&self) -> &'static [&'static str] {
        &["state", "rev", "read", "add", "delete", "restore", "undo", "sample.load", "sample.clear"]
    }

    fn call(&self, app: &App, method: &str, args: &Value) -> Rpc {
        match method {
            "state" => state(app, args["shown"].as_u64().map_or(0, |n| n as usize)),
            "rev" => Ok(json!({ "rev": db::rev(&app.db()?)? })),
            "read" => reader::read(app, args["text"].as_str().unwrap_or_default()),
            "add" => add(app, args),
            "delete" => app.write(|c| {
                let ids: Vec<i64> = args["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
                Ok(json!({ "removed": greet::delete(c, &ids)?.iter().map(greet::Greeting::json).collect::<Vec<_>>() }))
            }),
            "restore" => app.write(|c| Ok(json!({ "n": greet::restore(c, &args["removed"])? }))),
            "undo" => app.write(|c| Ok(json!({ "n": greet::undo(c, &s(args, "batch"))? }))),
            "sample.load" => app.write(|c| Ok(json!({ "added": greet::load_sample(c, &app.env())? }))),
            "sample.clear" => app.write(|c| Ok(json!({ "n": greet::clear_sample(c)? }))),
            _ => Err(not_found(method)),
        }
    }

    fn tools(&self) -> &'static [Tool] {
        tools::TOOLS
    }

    fn tool(&self, app: &App, name: &str, args: &Value) -> Rpc {
        tools::run(app, name, args)
    }

    fn edits(&self) -> &'static [Edit] {
        tools::EDITS
    }

    fn plan(&self, asked: &Asked) -> Out<Plan> {
        tools::plan(asked)
    }

    fn data(&self) -> &'static [Table] {
        tools::DATA
    }

    fn left_out(&self) -> &'static [(&'static str, &'static str)] {
        &[
            ("rev", "The screen and the widget ask it every few seconds to see whether something changed."),
            ("read", "The assistant reads the text itself and calls hello_greet for each person with its own words."),
            ("restore", "Takes back a deletion right after the click on the screen."),
            ("undo", "Takes back a save right after the click on the screen."),
        ]
    }
}

fn state(app: &App, shown: usize) -> Rpc {
    let c = app.db()?;
    let rows: Vec<Value> = greet::list(&c, shown.max(SHOWN), None)?.iter().map(greet::Greeting::json).collect();
    // The screen gets the limits from here, so that they stand in one place.
    let limits = json!({ "note": NOTE_MAX, "name": NAME_MAX, "text": TEXT_MAX, "rows": SHOWN });
    Ok(json!({ "rev": db::rev(&c)?, "count": greet::count(&c, false)?, "sample": greet::count(&c, true)?, "rows": rows, "limits": limits }))
}

/// Saves every row or none.
fn add(app: &App, args: &Value) -> Rpc {
    let env = app.env();
    let rows: Vec<(String, String)> = args["rows"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| greet::row(&env, &s(r, "name"), &s(r, "text")))
        .collect();
    if rows.is_empty() {
        return Err(user("error.nothing"));
    }
    if rows.len() > ROWS_MAX {
        return Err(user("error.failed"));
    }
    let batch = plugin_kit::unique();
    app.write(|c| Ok(json!({ "ids": greet::add(c, &rows, &batch, false)?, "batch": batch })))
}
