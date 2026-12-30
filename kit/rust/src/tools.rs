//! What an assistant can do in a plugin: the same data and actions as the screen, declared once.
//!
//! What cannot be taken back, or leaves the computer, shows a card first. The card and the work are one [`Plan`], made again when it
//! runs: when what it would touch is no longer what the card showed, nothing happens. That check is here and not in the plugins, so
//! that every plugin keeps it.
use crate::app::{App, Table};
use crate::rpc::{Fault, Out, Rpc, USER_ERROR};
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

/// The app leaves out the tools after this many.
pub(crate) const MOST_TOOLS: usize = 100;

/// A tool that runs at once: it reads, or adds something the person can take back.
pub struct Tool {
    pub name: &'static str,
    pub does: &'static str,
    /// Changes nothing.
    pub reads: bool,
    /// The JSON Schema `properties` of its arguments.
    pub props: fn() -> Value,
    pub need: &'static [&'static str],
    /// The methods of the screen it does the work of.
    pub covers: &'static [&'static str],
}

/// A tool that changes things, one of `acts` at a time by its `action` argument.
pub struct Edit {
    pub name: &'static str,
    pub does: &'static str,
    /// The JSON Schema of every argument its actions need, by name.
    pub props: fn() -> Value,
    pub acts: &'static [Act],
}

pub struct Act {
    pub name: &'static str,
    pub does: &'static str,
    pub needs: &'static [&'static str],
    /// A person approves it on a card. True for what cannot be taken back and for what leaves the computer.
    pub asks: bool,
    pub covers: &'static [&'static str],
}

/// What an action is asked to do. `lang` is the language the person reads the card in.
pub struct Asked<'a> {
    pub app: &'a App,
    pub db: &'a Connection,
    pub tool: &'a str,
    pub action: &'a str,
    pub args: &'a Value,
    pub lang: &'a str,
}

impl Asked<'_> {
    /// A text of the card.
    pub fn t(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.app.env().texts.t(self.lang, key, vars)
    }
}

pub type Work = Box<dyn FnOnce(&Connection) -> Rpc>;

/// What an action would do now, and the work itself. Runs in one transaction.
pub struct Plan {
    title: String,
    rows: Vec<(String, String)>,
    stamp: String,
    work: Work,
}

impl Plan {
    /// For an action that does not ask.
    pub fn quiet(work: impl FnOnce(&Connection) -> Rpc + 'static) -> Self {
        Plan { title: String::new(), rows: vec![], stamp: String::new(), work: Box::new(work) }
    }

    /// For an action that asks. `touches` is everything the work would touch: when it changes after the person approved the card,
    /// the work does not run.
    pub fn card(title: String, rows: Vec<(String, String)>, touches: &impl Hash, work: impl FnOnce(&Connection) -> Rpc + 'static) -> Self {
        let mut h = DefaultHasher::new();
        touches.hash(&mut h);
        Plan { title, rows, stamp: format!("{:x}", h.finish()), work: Box::new(work) }
    }
}

/// An error for the assistant, in plain English.
pub fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

/// The answer of a tool: a sentence, and the data.
pub fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

impl Tool {
    fn json(&self) -> Value {
        json!({ "name": self.name, "description": self.does, "inputSchema": schema((self.props)(), self.need),
            "annotations": { "readOnlyHint": self.reads }, "covers": self.covers })
    }
}

impl Edit {
    /// `outside`: for assistants outside the app, where no card can be shown. None when no action is left.
    fn json(&self, outside: bool) -> Option<Value> {
        let acts: Vec<&Act> = self.acts.iter().filter(|a| !outside || !a.asks).collect();
        if acts.is_empty() {
            return None;
        }
        let line = |a: &&Act| {
            let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs `{}`.", a.needs.join("`, `")) };
            format!("- `{}`: {}{needs}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
        };
        let all = (self.props)();
        let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
        for k in acts.iter().flat_map(|a| a.needs) {
            props.insert(k.to_string(), all[*k].clone());
        }
        let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
        let covers: Vec<&str> = acts.iter().flat_map(|a| a.covers).copied().collect();
        let mut tool = json!({ "name": self.name, "description": format!("{}\n{}", self.does, acts.iter().map(line).collect::<Vec<_>>().join("\n")),
            "inputSchema": schema(Value::Object(props), &["action"]), "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() }, "covers": covers });
        if !asking.is_empty() {
            tool["ask"] = json!(asking);
        }
        Some(tool)
    }

    fn act(&self, args: &Value) -> Out<&'static Act> {
        let name = args["action"].as_str().unwrap_or_default();
        self.acts
            .iter()
            .find(|a| a.name == name)
            .ok_or_else(|| tell(format!("`action` must be one of: {}", self.acts.iter().map(|a| a.name).collect::<Vec<_>>().join(", "))))
    }

    fn plan(&self, app: &App, db: &Connection, args: &Value, lang: &str) -> Out<(&'static Act, Plan)> {
        let act = self.act(args)?;
        let plan = app.plugin().plan(&Asked { app, db, tool: self.name, action: act.name, args, lang })?;
        if act.asks && plan.title.is_empty() {
            return Err(tell(format!("`{}` asks the user and has no card. Nothing was done.", act.name)));
        }
        Ok((act, plan))
    }

    fn run(&self, app: &App, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
        let act = self.act(args)?;
        if act.asks && outside {
            return Err(tell(format!("`{}` works only in a conversation inside the app, where the user can approve it", act.name)));
        }
        app.write(|c| {
            let (act, plan) = self.plan(app, c, args, &app.env().lang)?;
            if act.asks && given != Some(&json!(plan.stamp)) {
                return Err(tell(if given.is_some() {
                    "What this would change is no longer what the user approved, so nothing was done. Call it again to show a new card."
                } else {
                    "This needs the user's approval on a card in the app. Nothing was done."
                }));
            }
            (plan.work)(c)
        })
    }

    fn card(&self, app: &App, args: &Value, lang: &str) -> Rpc {
        let (_, plan) = self.plan(app, &app.db()?, args, lang)?;
        let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
    }
}

/// `outside`: for the standalone MCP server. The fields only the app reads are left out there.
pub(crate) fn list(app: &App, outside: bool) -> Vec<Value> {
    let plugin = app.plugin();
    let mut all: Vec<Value> = plugin.tools().iter().map(Tool::json).chain(plugin.edits().iter().filter_map(|e| e.json(outside))).collect();
    if outside {
        for t in all.iter_mut().filter_map(Value::as_object_mut) {
            t.remove("covers");
        }
    }
    all
}

pub(crate) fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    let plugin = app.plugin();
    if let Some(edit) = plugin.edits().iter().find(|e| e.name == name) {
        return edit.run(app, args, stamp, outside);
    }
    if plugin.tools().iter().any(|t| t.name == name) {
        return plugin.tool(app, name, args);
    }
    Err(tell(format!("unknown tool: {name}")))
}

/// What the person reads before allowing a call.
pub(crate) fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let edit = app.plugin().edits().iter().find(|e| e.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
    edit.card(app, args, lang)
}

/// The methods of the screen a person allows each time the assistant presses for one: the work of every action that asks, and what
/// the plugin adds.
pub(crate) fn asks(app: &App) -> Vec<&'static str> {
    let plugin = app.plugin();
    let mut all: Vec<&str> = plugin.edits().iter().flat_map(|e| e.acts).filter(|a| a.asks).flat_map(|a| a.covers).chain(plugin.also_asks()).copied().collect();
    all.sort_unstable();
    all.dedup();
    all
}

/// `data()` against the tables there are and the tools that are declared.
pub(crate) fn data_problems(app: &App, data: &[&Table], tables: &[String]) -> Vec<String> {
    let plugin = app.plugin();
    let reads = |tool: &str| plugin.tools().iter().find(|t| t.name == tool).map(|t| t.reads).or_else(|| plugin.edits().iter().any(|e| e.name == tool).then_some(false));
    let mut out: Vec<String> = tables.iter().filter(|t| data.iter().all(|d| d.name != *t)).map(|t| format!("data() does not name the table `{t}`")).collect();
    for d in data {
        if !tables.iter().any(|t| t == d.name) {
            out.push(format!("data(): there is no table `{}`", d.name));
        }
        for (kind, named, want) in [("reads", d.reads, true), ("changes", d.changes, false)] {
            if named.is_empty() && d.why.trim().is_empty() {
                out.push(format!("no tool {kind} `{}`, and `why` gives no reason", d.name));
            }
            out.extend(named.iter().filter(|t| reads(t) != Some(want)).map(|t| format!("data(): `{t}` is not a tool that {kind} `{}`", d.name)));
        }
    }
    out
}

/// What is wrong with the declarations. A plugin's test holds this empty.
pub(crate) fn problems(app: &App) -> Vec<String> {
    let plugin = app.plugin();
    let methods = plugin.methods();
    let mut out = vec![];
    let covers: Vec<&str> = plugin.tools().iter().flat_map(|t| t.covers).chain(plugin.edits().iter().flat_map(|e| e.acts).flat_map(|a| a.covers)).copied().collect();
    for m in methods {
        let left = plugin.left_out().iter().find(|(name, _)| name == m);
        match (covers.contains(m), left) {
            (false, None) => out.push(format!("no tool covers `{m}`: name it in `covers` of the tool that does it, or in left_out() with the reason")),
            (true, Some(_)) => out.push(format!("`{m}` is covered by a tool and in left_out()")),
            (false, Some((_, why))) if why.trim().is_empty() => out.push(format!("left_out() gives no reason for `{m}`")),
            _ => {}
        }
    }
    for m in covers.iter().chain(plugin.left_out().iter().map(|(m, _)| m)).chain(plugin.also_asks()) {
        if !methods.contains(m) {
            out.push(format!("`{m}` is not in methods()"));
        }
    }
    let mut names: Vec<&str> = plugin.tools().iter().map(|t| t.name).chain(plugin.edits().iter().map(|e| e.name)).collect();
    if names.len() > MOST_TOOLS {
        out.push(format!("{} tools: the app leaves out what comes after {MOST_TOOLS}", names.len()));
    }
    for n in &names {
        if n.is_empty() || n.len() > 64 || n.contains("__") || !n.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_') {
            out.push(format!("tool name `{n}`: lowercase letters, digits and single _, up to 64"));
        }
    }
    names.sort_unstable();
    out.extend(names.windows(2).filter(|w| w[0] == w[1]).map(|w| format!("two tools are named `{}`", w[0])));
    for t in plugin.gives() {
        if !plugin.tools().iter().any(|x| x.name == *t && x.reads) {
            out.push(format!("gives(): `{t}` is not a tool that only reads"));
        }
    }
    for e in plugin.edits() {
        let props = (e.props)();
        for k in e.acts.iter().flat_map(|a| a.needs) {
            if props[*k].is_null() {
                out.push(format!("`{}`: props has no `{k}`", e.name));
            }
        }
    }
    out
}
