//! What an assistant can do here: the same data and actions as the screen. What cannot be taken back, touches many records at once or
//! leaves the computer shows a card first.
mod activity;
mod arrange;
mod cards;
mod plain;
mod read;
mod records;
mod strict;
mod table;
#[cfg(test)]
mod tests;

use plugin_kit::rpc::{Out, Rpc};
use plugin_kit::serde_json::Value;
use plugin_kit::tools::{Asked, Edit, Plan, Tool, tell};
use plugin_kit::{App, Table};

pub const TOOLS: &[Tool] = &[read::FIND, read::READ, read::PIPELINE, read::TASKS, read::DUPLICATES, read::SETUP, read::TRASH, read::DATES, read::COMPANIES];
/// One for each kind of thing that is kept. What is about no kind, such as an import, has one of its own.
pub const EDITS: &[Edit] = &[
    records::CONTACT, records::COMPANY, records::DEAL, cards::MERGE, activity::ACTIVITY, activity::TASK, activity::COMMENT, activity::FILE, arrange::VIEW,
    arrange::STAGE, arrange::OWNER, arrange::SETTINGS, cards::TRASH, cards::UNDO, table::IMPORT, table::EXPORT, arrange::SAMPLE,
];
/// What other plugins may ask for.
pub const GIVES: &[&str] = &[read::DATES.name, read::COMPANIES.name];

const OWN_AI: &str = "The plugin's own model for its screen. The assistant reads the record with customer_management_read and does this itself.";
const UPLOAD: &str = "Takes a file the person chose or dropped on the screen. The assistant has no file to give.";

pub const LEFT_OUT: &[(&str, &str)] = &[
    ("rev", "The screen's own check for changes."),
    ("suggest.names", "Names from other plugins, offered while a person types one. The assistant asks those plugins itself."),
    ("file.put", UPLOAD),
    ("file.take", UPLOAD),
    ("import.map_ai", OWN_AI),
    ("ai.paste", OWN_AI),
    ("paste.save", "Saves the cards of ai.paste after the person has checked them. The assistant adds each with the tool of its kind."),
    ("ai.summary", OWN_AI),
    ("ai.ask", OWN_AI),
    ("ai.next", OWN_AI),
    ("ai.mail", OWN_AI),
    ("ai.values", OWN_AI),
    ("ai.refuse", "The person's answer to a suggestion of ai.values, which only the plugin's own model makes."),
];

const FIND: &str = read::FIND.name;
const READ: &str = read::READ.name;
const SETUP: &str = read::SETUP.name;
const CONTACT: &str = records::CONTACT.name;
const COMPANY: &str = records::COMPANY.name;
const DEAL: &str = records::DEAL.name;
const MERGE: &str = cards::MERGE.name;
const ACTIVITY: &str = activity::ACTIVITY.name;
const TASK: &str = activity::TASK.name;
const TRASH: &str = cards::TRASH.name;
const UNDO: &str = cards::UNDO.name;
const IMPORT: &str = table::IMPORT.name;
const SAMPLE: &str = arrange::SAMPLE.name;
const RECORDS: &[&str] = &[CONTACT, COMPANY, DEAL, MERGE, TRASH, UNDO, IMPORT, SAMPLE];
const TALKS: &[&str] = &[ACTIVITY, TASK, TRASH, UNDO, SAMPLE];

const fn table(name: &'static str, reads: &'static [&'static str], changes: &'static [&'static str], why: &'static str) -> Table {
    Table { name, reads, changes, why }
}

/// Every table, and how the assistant gets at it.
pub const DATA: &[Table] = &[
    table("records", &[FIND, READ, read::PIPELINE.name, read::DUPLICATES.name, read::COMPANIES.name], RECORDS, ""),
    table("addresses", &[FIND, READ], &[CONTACT, COMPANY, MERGE, UNDO, IMPORT], ""),
    table("links", &[READ], RECORDS, ""),
    table("stage_log", &[READ, read::PIPELINE.name], &[DEAL, IMPORT, UNDO, SAMPLE], ""),
    table("activities", &[READ, read::TASKS.name, read::DATES.name], TALKS, ""),
    table("activity_links", &[READ, read::TASKS.name], TALKS, ""),
    table("comments", &[READ, read::TASKS.name], &[activity::COMMENT.name], ""),
    table("files", &[READ, read::TRASH.name], &[activity::FILE.name, TRASH], ""),
    table("history", &[READ], RECORDS, ""),
    table("stages", &[SETUP, read::PIPELINE.name], &[arrange::STAGE.name], ""),
    table("views", &[SETUP], &[arrange::VIEW.name], ""),
    table("owners", &[SETUP], &[arrange::OWNER.name, arrange::SETTINGS.name], ""),
    table("settings", &[SETUP], &[arrange::SETTINGS.name], ""),
    table("sources", &[read::COMPANIES.name], &[COMPANY, MERGE], ""),
    table("not_same", &[read::DUPLICATES.name], &[MERGE], ""),
    table("undos", &[], &[UNDO], "What it takes to put one change back. Each change answers with the `batch` that names it, and customer_management_undo uses it up."),
    table("answers", &[], &[], "The last answer of the plugin's own model about a record, kept so that it is not asked again. It is made from the activities, which the assistant reads."),
    table("refused", &[], &[], "Keeps the plugin's own model from suggesting a value again that the person refused."),
];

pub fn run(app: &App, name: &str, args: &Value) -> Rpc {
    let tool = TOOLS.iter().find(|t| t.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
    let props = (tool.props)();
    let may: Vec<&str> = props.as_object().into_iter().flatten().map(|(k, _)| k.as_str()).collect();
    strict::check(name, args, &props, &may, tool.need)?;
    read::run(app, name, args)
}

pub fn plan(a: &Asked) -> Out<Plan> {
    let edit = EDITS.iter().find(|e| e.name == a.tool).ok_or_else(|| tell(format!("unknown tool: {}", a.tool)))?;
    let needs = edit.acts.iter().find(|x| x.name == a.action).map_or(&[][..], |x| x.needs);
    let mut given = a.args.clone();
    given.as_object_mut().map(|all| all.remove("action"));
    strict::check(&format!("`{}` of {}", a.action, a.tool), &given, &(edit.props)(), needs, &[])?;
    match a.tool {
        CONTACT => records::plan(a, "contact"),
        COMPANY => records::plan(a, "company"),
        DEAL => records::plan(a, "deal"),
        ACTIVITY => activity::plan(a, false),
        TASK => activity::plan(a, true),
        t if t == activity::COMMENT.name => activity::comment(a),
        t if t == activity::FILE.name => activity::file(a),
        MERGE | TRASH | UNDO => cards::plan(a),
        IMPORT => table::plan(a),
        t if t == table::EXPORT.name => table::plan(a),
        _ => arrange::plan(a),
    }
}
