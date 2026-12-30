//! What an assistant can do here: the same data and actions as the screen. What cannot be taken back, touches many records at once or
//! leaves the computer shows a card first.
mod add;
mod arrange;
mod cards;
mod edit;
mod plain;
mod read;
mod table;
#[cfg(test)]
mod tests;

use plugin_kit::App;
use plugin_kit::rpc::{Out, Rpc};
use plugin_kit::serde_json::Value;
use plugin_kit::tools::{Asked, Edit, Plan, Tool, tell};

pub const TOOLS: &[Tool] = &[read::FIND, read::READ, read::PIPELINE, read::TASKS, read::DUPLICATES, read::SETUP, add::ADD];
pub const EDITS: &[Edit] = &[edit::EDIT, arrange::ARRANGE, cards::REMOVE, cards::MERGE, table::IMPORT, table::EXPORT];

const OWN_AI: &str = "The plugin's own model for its screen. The assistant reads the record with customer_management_read and does this itself.";
const GIVEN: &str = "For other plugins, which read it through the app.";
const UPLOAD: &str = "Takes a file the person chose or dropped on the screen.";

pub const LEFT_OUT: &[(&str, &str)] = &[
    ("rev", "The screen's own check for changes."),
    ("stage.fold", "Only the layout of the person's board."),
    ("suggest.names", "Names from other plugins, offered while a person types one."),
    ("file.put", UPLOAD),
    ("file.take", UPLOAD),
    ("file.out", "Saves a file to the person's computer. They press for it on the screen."),
    ("import.map_ai", OWN_AI),
    ("ai.paste", OWN_AI),
    ("paste.save", "Saves the cards of ai.paste after the person has checked them. customer_management_add adds the same."),
    ("ai.summary", OWN_AI),
    ("ai.ask", OWN_AI),
    ("ai.next", OWN_AI),
    ("ai.mail", OWN_AI),
    ("ai.values", OWN_AI),
    ("ai.refuse", "The person's answer to a suggestion of ai.values."),
    ("share.dates", GIVEN),
    ("share.companies", GIVEN),
];

/// A file of a customer leaves the plugin.
pub const ALSO_ASKS: &[&str] = &["file.out"];

pub fn run(app: &App, name: &str, args: &Value) -> Rpc {
    match name {
        n if n == add::ADD.name => add::run(app, args),
        n => read::run(app, n, args),
    }
}

pub fn plan(a: &Asked) -> Out<Plan> {
    match a.tool {
        t if t == edit::EDIT.name => edit::plan(a),
        t if t == arrange::ARRANGE.name => arrange::plan(a),
        t if t == cards::REMOVE.name || t == cards::MERGE.name => cards::plan(a),
        t if t == table::IMPORT.name || t == table::EXPORT.name => table::plan(a),
        t => Err(tell(format!("unknown tool: {t}"))),
    }
}
