//! What an AI can do here: the same data and actions as the screens. What leaves the computer, changes how a number is counted or
//! cannot be taken back comes with a card for the person. The card and the work are one plan, made again when it runs: when the
//! words are no longer the same, nothing runs.
mod alerts;
mod boards;
mod desk;
mod docs;
mod inquiries;
mod read;
mod sources;
#[cfg(test)]
mod tests;

use crate::hub::Hub;
use crate::rpc::{Rpc, USER_ERROR, scoped};
use crate::text::Texts;
use chrono::NaiveTime;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

type Fault = (i64, String);
type Out<T> = Result<T, Fault>;

/// One action of a tool that changes something.
struct Act {
    name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    /// The methods of the screens it does the work of.
    covers: &'static [&'static str],
    /// A person approves it on a card.
    ask: bool,
}

impl Act {
    const fn new(
        name: &'static str,
        does: &'static str,
        needs: &'static [&'static str],
        may: &'static [&'static str],
    ) -> Self {
        Act {
            name,
            does,
            needs,
            may,
            covers: &[],
            ask: false,
        }
    }

    const fn covers(mut self, methods: &'static [&'static str]) -> Self {
        self.covers = methods;
        self
    }

    const fn asks(mut self) -> Self {
        self.ask = true;
        self
    }
}

struct Edit {
    name: &'static str,
    about: &'static str,
    acts: &'static [Act],
    props: fn() -> Value,
    plan: fn(&Arc<Hub>, &str, &Value, &Say) -> Out<Plan>,
}

const EDITS: [Edit; 16] = [
    inquiries::TASK,
    inquiries::TASK_RULE,
    inquiries::INQUIRY,
    desk::HELP_DESK,
    desk::SETTINGS,
    sources::SOURCE,
    sources::AI_PROPERTY,
    alerts::ALERT,
    alerts::ALERT_RULE,
    alerts::RESPONSE,
    alerts::DECISION,
    boards::DASHBOARD,
    boards::VIEW,
    boards::METRIC,
    docs::DOCUMENT,
    docs::ARTICLE,
];

type Work = Box<dyn FnOnce(&Arc<Hub>) -> Out<Done>>;

struct Plan {
    title: String,
    rows: Vec<(String, String)>,
    work: Work,
}

impl Plan {
    /// Runs as soon as it is called.
    fn now(work: impl FnOnce(&Arc<Hub>) -> Out<Done> + 'static) -> Out<Self> {
        Plan::ask(String::new(), vec![], work)
    }

    fn ask(
        title: String,
        rows: Vec<(String, String)>,
        work: impl FnOnce(&Arc<Hub>) -> Out<Done> + 'static,
    ) -> Out<Self> {
        Ok(Plan {
            title,
            rows,
            work: Box::new(work),
        })
    }

    fn stamp(&self) -> Value {
        let mut h = DefaultHasher::new();
        (&self.title, &self.rows).hash(&mut h);
        json!(format!("{:x}", h.finish()))
    }
}

struct Done {
    said: String,
    data: Value,
    files: Vec<String>,
}

fn done(said: impl Into<String>, data: Value) -> Out<Done> {
    Ok(Done {
        said: said.into(),
        data,
        files: vec![],
    })
}

/// Work that goes on in the background. A section says no when the same work is running.
fn begun(v: Value) -> Out<Done> {
    let no = v["started"] == false || v["started"].as_array().is_some_and(Vec::is_empty);
    let said = if no {
        "Not started: it is running already, or there is nothing to read that way."
    } else {
        "Started."
    };
    done(said, v)
}

/// Words of the locale files, in the language the person reads.
struct Say {
    texts: Texts,
    lang: String,
}

impl Say {
    fn t(&self, key: &str) -> String {
        self.with(key, &[])
    }

    fn with(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.texts.t(&self.lang, key, vars)
    }

    fn named(&self, key: &str, name: &str) -> String {
        self.with(key, &[("name", name.into())])
    }

    fn filter(&self, field: &str, op: &str, values: &[String]) -> String {
        let values = values.join(", ");
        if op == "eq" || op == "in" {
            return format!("{field} {values}");
        }
        let parts = [field, &self.t(&format!("data.op.{op}")), &values];
        let parts: Vec<&str> = parts.into_iter().filter(|x| !x.is_empty()).collect();
        parts.join(" · ")
    }
}

/// A sentence for the assistant.
fn tell(text: impl Into<String>) -> Fault {
    (USER_ERROR, text.into())
}

/// 5 and 5.0 are one number, whoever wrote it.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.keys().chain(y.keys()).all(|k| same(&a[k], &b[k]))
        }
        _ => a == b,
    }
}

/// A value on a card: `-` for what is empty, and no `.0`.
fn show(v: &Value) -> String {
    match v {
        Value::Null => "-".into(),
        Value::String(s) if s.is_empty() => "-".into(),
        Value::String(s) => s.clone(),
        Value::Array(a) if a.is_empty() => "-".into(),
        Value::Array(a) => a.iter().map(show).collect::<Vec<_>>().join(", "),
        Value::Number(n) => n.as_f64().map_or_else(|| n.to_string(), |n| n.to_string()),
        v => v.to_string(),
    }
}

fn str_of<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().map(str::trim).unwrap_or_default()
}

fn list_of<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v[k].as_array().map(Vec::as_slice).unwrap_or_default()
}

/// `data.error.no_metric` in words. Anything else is left as it is.
fn plain(texts: &Texts, section: &str, text: &str) -> String {
    let key = scoped(section, text.into());
    let is_key = !key.contains(' ') && (key.contains(".error.") || key.starts_with("shell."));
    if is_key {
        texts.t("en", &key, &[])
    } else {
        key
    }
}

/// The screens get the reason of a failure as a key.
fn readable(texts: &Texts, section: &str, v: &mut Value) {
    match v {
        Value::Object(o) => {
            for (k, x) in o.iter_mut() {
                match x {
                    Value::String(s) if k.ends_with("error") => *s = plain(texts, section, s),
                    _ => readable(texts, section, x),
                }
            }
        }
        Value::Array(a) => a.iter_mut().for_each(|x| readable(texts, section, x)),
        _ => {}
    }
}

/// A method of the screens, with its reasons in words.
fn ask(hub: &Hub, section: &str, method: &str, args: Value) -> Rpc {
    let texts = hub.home().texts;
    match hub.call(section, method, &args) {
        Ok(mut v) => {
            readable(&texts, section, &mut v);
            Ok(v)
        }
        Err((code, text)) => Err((code, plain(&texts, section, &text))),
    }
}

/// The item of a list with this id or name.
fn pick<'a>(list: &'a [Value], key: &str, what: &str) -> Out<&'a Value> {
    list.iter()
        .find(|x| str_of(x, "id") == key)
        .or_else(|| list.iter().find(|x| str_of(x, "name") == key))
        .ok_or_else(|| tell(format!("There is no {what} with the id or name {key}.")))
}

/// `new` laid over `old`, one level into objects.
fn over(old: &Value, new: &Value) -> Value {
    let mut v = old.clone();
    for (k, x) in new.as_object().into_iter().flatten() {
        v[k] = if v[k].is_object() && x.is_object() {
            let mut inner = v[k].clone();
            x.as_object()
                .into_iter()
                .flatten()
                .for_each(|(a, b)| inner[a] = b.clone());
            inner
        } else {
            x.clone()
        };
    }
    v
}

fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn texts(about: &str) -> Value {
    json!({ "type": "array", "items": { "type": "string" }, "description": about })
}

fn one_of(of: &[&str], about: &str) -> Value {
    json!({ "type": "string", "enum": of, "description": about })
}

fn object(about: &str, props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "description": about, "properties": props, "required": need, "additionalProperties": false })
}

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

impl Edit {
    fn json(&self) -> Value {
        let all = (self.props)();
        let names: Vec<&str> = self.acts.iter().map(|a| a.name).collect();
        let mut props = Map::new();
        props.insert("action".into(), json!({ "type": "string", "enum": names }));
        for k in self.acts.iter().flat_map(|a| a.needs.iter().chain(a.may)) {
            props.insert(k.to_string(), all[*k].clone());
        }
        let list = |of: &[&str]| {
            of.iter()
                .map(|k| format!("`{k}`"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let lines: Vec<String> = self
            .acts
            .iter()
            .map(|a| {
                let takes = match (a.needs, a.may) {
                    ([], []) => String::new(),
                    (n, []) => format!(" Needs {}.", list(n)),
                    ([], m) => format!(" May take {}.", list(m)),
                    (n, m) => format!(" Needs {}; may take {}.", list(n), list(m)),
                };
                let card = if a.ask {
                    " The user approves it on a card."
                } else {
                    ""
                };
                format!("- `{}`: {}{takes}{card}", a.name, a.does)
            })
            .collect();
        let asks: Vec<&str> = self.acts.iter().filter(|a| a.ask).map(|a| a.name).collect();
        let mut v = json!({ "name": self.name, "description": format!("{}\n{}", self.about, lines.join("\n")),
            "inputSchema": schema(json!(props), &["action"]),
            "annotations": { "readOnlyHint": false, "destructiveHint": !asks.is_empty() },
            "covers": self.acts.iter().flat_map(|a| a.covers).collect::<BTreeSet<_>>() });
        if !asks.is_empty() {
            v["ask"] = json!(asks);
        }
        v
    }

    /// The action a call names, once its arguments fit it.
    fn act(&self, args: &Value) -> Out<&Act> {
        let name = str_of(args, "action");
        let act = self.acts.iter().find(|a| a.name == name).ok_or_else(|| {
            let names: Vec<&str> = self.acts.iter().map(|a| a.name).collect();
            tell(format!("`action` must be one of: {}", names.join(", ")))
        })?;
        let takes: Vec<&str> = act.needs.iter().chain(act.may).copied().collect();
        if let Some((k, _)) = args
            .as_object()
            .into_iter()
            .flatten()
            .find(|(k, _)| *k != "action" && !takes.contains(&k.as_str()))
        {
            return Err(tell(format!(
                "`{name}` does not take `{k}`. It takes: {}",
                takes.join(", ")
            )));
        }
        let empty = |v: &Value| {
            v.is_null()
                || v.as_str().is_some_and(|s| s.trim().is_empty())
                || v.as_object().is_some_and(Map::is_empty)
        };
        // An emptied draft or memo and no agent are values of their own.
        let missing = |k: &&&str| {
            let v = &args[**k];
            empty(v) && !(v.is_string() && ["draft", "memo", "agent"].contains(*k))
        };
        match act.needs.iter().find(missing) {
            Some(k) => Err(tell(format!("`{name}` needs `{k}`"))),
            None => Ok(act),
        }
    }
}

fn edit(name: &str) -> Out<&'static Edit> {
    EDITS
        .iter()
        .find(|e| e.name == name)
        .ok_or_else(|| tell(format!("unknown tool: {name}")))
}

pub fn list() -> Vec<Value> {
    read::tools()
        .into_iter()
        .chain(EDITS.iter().map(Edit::json))
        .collect()
}

/// What was sent, as the schema of the tool describes it.
fn fitted(name: &str, args: &Value) -> Out<Value> {
    let all = list();
    let tool = all
        .iter()
        .find(|t| t["name"] == name)
        .ok_or_else(|| tell(format!("unknown tool: {name}")))?;
    let sent = if args.is_null() { &json!({}) } else { args };
    // A list that is asked for too long is cut; a number that is saved has to be one the plugin keeps.
    let strict = tool["annotations"]["readOnlyHint"] == false;
    fit(&tool["inputSchema"], sent, name, strict)
}

/// Some assistants send every argument there is, with null for those they do not mean: null is dropped, so it empties nothing.
/// Another kind of value is refused, because it would be read as an empty one, over what is there.
fn fit(of: &Value, v: &Value, at: &str, strict: bool) -> Out<Value> {
    let must = |what: String| {
        Err(tell(format!(
            "`{at}` must be {what}, not {v}. Nothing was done."
        )))
    };
    if let Some(one) = of["enum"].as_array()
        && !one.contains(v)
    {
        let names: Vec<String> = one
            .iter()
            .map(|x| x.as_str().map_or_else(|| x.to_string(), String::from))
            .collect();
        return must(format!("one of {}", names.join(", ")));
    }
    let (low, high) = (of["minimum"].as_f64(), of["maximum"].as_f64());
    let between = |n: f64| !strict || (low.is_none_or(|m| n >= m) && high.is_none_or(|m| n <= m));
    let range = || match (low, high) {
        (Some(a), Some(b)) => format!(" from {a} to {b}"),
        (Some(a), None) => format!(" of {a} or more"),
        (None, Some(b)) => format!(" of {b} or less"),
        _ => String::new(),
    };
    match (of["type"].as_str(), v) {
        (Some("object"), Value::Object(given)) => {
            let known = of["properties"].as_object();
            let other = &of["additionalProperties"];
            if known.is_none() && !other.is_object() {
                return Ok(v.clone());
            }
            let mut out = Map::new();
            for (k, x) in given.iter().filter(|(_, x)| !x.is_null()) {
                let p = match known.and_then(|o| o.get(k)) {
                    // An empty choice is none, as null is.
                    Some(p) if x == "" && p["enum"].is_array() => continue,
                    Some(p) => p,
                    None if other.is_object() => other,
                    None => {
                        let names: Vec<String> = known
                            .into_iter()
                            .flatten()
                            .map(|(k, _)| format!("`{k}`"))
                            .collect();
                        return Err(tell(format!(
                            "`{at}` does not take `{k}`. It takes: {}",
                            names.join(", ")
                        )));
                    }
                };
                out.insert(k.clone(), fit(p, x, k, strict)?);
            }
            let needs = list_of(of, "required").iter().filter_map(Value::as_str);
            for k in needs {
                if !out.contains_key(k) {
                    let of: Vec<&str> = list_of(&of["properties"][k], "enum")
                        .iter()
                        .filter_map(Value::as_str)
                        .collect();
                    let of = if of.is_empty() {
                        String::new()
                    } else {
                        format!(", one of {}", of.join(", "))
                    };
                    return Err(tell(format!("`{at}` needs `{k}`{of}")));
                }
            }
            Ok(out.into())
        }
        (Some("object"), _) => must("an object".into()),
        (Some("array"), Value::Array(all)) => {
            let most = of["maxItems"].as_u64().filter(|_| strict);
            if most.is_some_and(|m| all.len() as u64 > m) {
                return Err(tell(format!(
                    "`{at}` takes at most {}, not {}. Nothing was done.",
                    of["maxItems"],
                    all.len()
                )));
            }
            all.iter()
                .map(|x| fit(&of["items"], x, at, strict))
                .collect()
        }
        (Some("array"), _) => must("a list".into()),
        (Some("string"), Value::String(s)) => match of["maxLength"].as_u64() {
            Some(m) if s.chars().count() as u64 > m => Err(tell(format!(
                "`{at}` takes at most {m} characters. Nothing was done."
            ))),
            // The only pattern the tools have.
            _ if of["pattern"].is_string() && NaiveTime::parse_from_str(s, "%H:%M").is_err() => {
                must("a time such as 07:30".into())
            }
            _ => Ok(v.clone()),
        },
        (Some("string"), _) => must("text".into()),
        (Some("boolean"), v) if !v.is_boolean() => must("true or false".into()),
        (Some("integer"), v) => match v.as_f64().filter(|n| n.fract() == 0.0 && between(*n)) {
            Some(n) => Ok(v.as_i64().map_or_else(|| json!(n as i64), |n| json!(n))),
            None => must(format!("a whole number{}", range())),
        },
        (Some("number"), v) => match v.as_f64().filter(|n| between(*n)) {
            Some(_) => Ok(v.clone()),
            None => must(format!("a number{}", range())),
        },
        _ => Ok(v.clone()),
    }
}

/// The methods a person allows each time the assistant presses for them on the screens.
pub fn asking() -> BTreeSet<&'static str> {
    // Without a tool: what the person judges or decides, a key that leaves the computer, an address that is read, a list that is
    // replaced.
    let others = [
        "data.approve",
        "data.reject",
        "data.peek",
        "cx.save_connector",
        "cx.import_orders",
        "cx.disconnect",
        "cx.remove_tickets",
        "cx.merge_person",
        "cx.save_types",
        "cx.save_qa_criteria",
        "cx.delete_mark",
        "data.add_source",
        "data.update_source",
        "data.remove_source",
        "data.save_manual",
        "data.save_object",
        "data.delete_object",
        "data.delete_ai_property",
        "assist.delete_rec",
        "alert.test_slack",
    ];
    EDITS
        .iter()
        .flat_map(|e| e.acts)
        .filter(|a| a.ask)
        .flat_map(|a| a.covers)
        .copied()
        .chain(others)
        .collect()
}

const COMES: &str = "The person decides what data comes in and what goes: everything here is counted from it, and an address or a table can hold details of customers. customer_service_sources and customer_service_help_desks tell what is there.";
const RECORD: &str = "The person decides what a record is and which column is its key: every metric, alert and AI property rests on it. customer_service_setup tells how it is.";
const DESK: &str = "The person decides who counts as an agent, what inquiries are sorted into and what quality is scored against: people are measured with it. customer_service_setup, customer_service_agents and customer_service_marks tell how it is.";
const ASKED: &str = "The person decides what a model is asked about every record, because each record is sent to it. customer_service_setup tells how it is, and edit_customer_service_ai_property fills it.";

/// What 0.4 kept on the screens for the person, and why.
const KEPT: [(&str, &[&str]); 4] = [
    (
        COMES,
        &[
            "cx.disconnect",
            "cx.remove_tickets",
            "data.add_source",
            "data.update_source",
            "data.remove_source",
            "data.save_manual",
        ],
    ),
    (
        RECORD,
        &[
            "data.draft_object",
            "data.save_object",
            "data.delete_object",
        ],
    ),
    (
        DESK,
        &[
            "cx.save_person",
            "cx.link_account",
            "cx.merge_person",
            "cx.save_types",
            "cx.save_qa_criteria",
            "cx.save_mark",
            "cx.delete_mark",
        ],
    ),
    (
        ASKED,
        &[
            "data.save_ai_property",
            "data.delete_ai_property",
            "data.test_ai_property",
        ],
    ),
];

/// The methods without a tool, and why.
pub fn left_out() -> Value {
    let person = "The person's own check of what the model did. An assistant that approves it would be one model checking another.";
    let file = "Takes a file the person picks or drops: whole lists with the names and contact details of customers, which are kept from assistants.";
    let words =
        "Only turns a number into words for the screen. The tools give the number and its unit.";
    let mut all = json!({
        "data.approve": person,
        "data.reject": person,
        "data.feedback": person,
        "cx.save_connector": "Connects a help desk with the access key that only the person enters, sends the key to the address typed there and starts reading by itself. customer_service_help_desks tells what is connected.",
        "assist.delete_rec": "The person decides which saved responses go: they tell what was considered for an alert. customer_service_responses reads them.",
        "alert.test_slack": "Posts a test line to the person's Slack to see whether the address in the settings works. `send_slack` of edit_customer_service_alert posts a real alert.",
        "cx.import_csv": file,
        "cx.import_orders": file,
        "data.xlsx_sheets": file,
        "data.peek": "Reads an address once for the form the person adds a source with, and keeps nothing.",
        "data.suggest_metrics": "Has a model write metrics and keeps nothing. An assistant writes them itself and adds the ones the user picks with edit_customer_service_metric.",
        "cx.suggest_types": "Has a model write lists for the person to go through and save. An assistant reads the inquiries itself and tells the user what it would add.",
        "board.explain": "Has a model write a note under a chart. An assistant reads the numbers with customer_service_dashboards and writes it itself.",
        "board.analysis_summary": "Has a model sum up what the screen shows. An assistant reads the same with customer_service_analysis and sums it up itself.",
        "board.fields": "The columns for a list to pick from. customer_service_setup gives the columns of every object.",
        "board.distinct": "The values of one column for a list to pick from. customer_service_query split by that column gives them with their numbers.",
        "data.distinct": "The values of one column for a list to pick from. customer_service_query split by that column gives them with their numbers.",
        "alert.filter_options": "The columns and values for a list to pick from. customer_service_setup gives the columns and customer_service_query split by one gives its values.",
        "board.save_png": "Saves a picture the screen drew of its own chart. An assistant has no picture of it; export_customer_service saves the numbers.",
        "data.format_value": words,
        "board.format_value": words,
        "alert.format_value": words,
        "assist.format_value": words,
        "cx.run_tasks": "Goes through the task rules now, which the plugin does by itself every minute and after each change. No button does it: the pictures of the plugin's page and the tests do.",
        "cx.alert_facts": "Numbers the alert rules ask for inside the plugin. No button does it. customer_service_analysis gives them.",
        "cx.report_lines": "Lines a report rule adds to its alert inside the plugin. No button does it. customer_service_alerts gives the alert with them.",
        "cx.rev": "Only the numbers of the widget in one line, which it asks for every three seconds to see whether something changed.",
    });
    for (why, methods) in KEPT {
        for m in methods {
            all[*m] = json!(why);
        }
    }
    all
}

/// Every table, and the tools that read and change it. The rows of a source are in a table of their own.
pub fn data(hub: &Hub) -> Value {
    let of = |reads: &[&str], changes: &[&str]| json!({ "reads": reads, "changes": changes });
    let why = |mut v: Value, why: &str| {
        v["why"] = json!(why);
        v
    };
    let mut all = json!({
        "sources": of(&["customer_service_setup", "customer_service_sources"], &["edit_customer_service_source"]),
        "objects": why(of(&["customer_service_setup"], &[]), RECORD),
        "metrics": of(&["customer_service_metrics"], &["edit_customer_service_metric"]),
        "ai_properties": why(of(&["customer_service_setup"], &[]), ASKED),
        "ai_values": of(&["customer_service_records"], &["edit_customer_service_ai_property"]),
        "approvals": why(of(&["customer_service_setup"], &[]), "A changed AI property and a value the model is not sure of wait here. Only the person approves or rejects them."),
        "dashboards": of(&["customer_service_dashboards"], &["edit_customer_service_dashboard"]),
        "views": of(&["customer_service_dashboards"], &["edit_customer_service_view"]),
        "pins": of(&["customer_service_dashboards"], &["edit_customer_service_metric"]),
        "exports": why(of(&[], &["export_customer_service"]), "The files that were saved and where. The tool that saves one gives it to the user at once, and it holds nothing else."),
        "rules": of(&["customer_service_alert_rules"], &["edit_customer_service_alert_rule"]),
        "alerts": of(&["customer_service_alerts"], &["edit_customer_service_alert", "edit_customer_service_alert_rule"]),
        "recs": of(&["customer_service_responses"], &["edit_customer_service_response", "customer_service_recommend"]),
        "decisions": of(&["customer_service_decisions"], &["edit_customer_service_decision"]),
        "judgments": of(&["customer_service_decisions"], &["edit_customer_service_decision"]),
        "scopes": of(&["customer_service_documents"], &["edit_customer_service_document"]),
        "docs": of(&["customer_service_documents", "customer_service_search_documents"], &["edit_customer_service_document"]),
        "questions": why(of(&["customer_service_documents"], &[]), "What the person asked on the Documents tab, with the answer. It is written when they ask, and nothing on the screen changes it."),
        "kms_items": of(&["customer_service_documents"], &["edit_customer_service_article"]),
        "kv": of(&["customer_service_settings", "customer_service_setup"], &["edit_customer_service_settings", "edit_customer_service_task_rule"]),
        "cx_tickets": of(&["customer_service_inquiries", "customer_service_tasks"], &["edit_customer_service_help_desk"]),
        "cx_messages": of(&["customer_service_inquiries", "customer_service_tasks"], &["edit_customer_service_help_desk"]),
        "cx_ai": of(&["customer_service_inquiries"], &["edit_customer_service_inquiry"]),
        "cx_people": why(of(&["customer_service_agents"], &[]), DESK),
        "cx_accounts": of(&["customer_service_agents"], &["edit_customer_service_help_desk"]),
        "cx_connectors": of(&["customer_service_help_desks", "customer_service_setup"], &["edit_customer_service_help_desk"]),
        "cx_runs": of(&["customer_service_help_desks"], &["edit_customer_service_help_desk"]),
        "cx_qa": of(&["customer_service_inquiries"], &["edit_customer_service_inquiry"]),
        "cx_qa_edits": of(&["customer_service_inquiries"], &["edit_customer_service_inquiry"]),
        "cx_orders": why(of(&["customer_service_analysis", "customer_service_help_desks"], &[]), "Orders by customer contact detail, from a file only the person picks. The tools give how many there are and what came of them, never a row."),
        "cx_marks": why(of(&["customer_service_marks"], &[]), DESK),
        "cx_task_links": of(&["customer_service_tasks"], &["edit_customer_service_task", "edit_customer_service_task_rule"]),
        "cx_ai_tries": of(&["customer_service_setup"], &["edit_customer_service_inquiry"]),
    });
    for t in tables(hub) {
        all[t] = of(
            &["customer_service_records", "customer_service_sources"],
            &["edit_customer_service_source"],
        );
    }
    all
}

fn tables(hub: &Hub) -> Vec<String> {
    let Ok(conn) = crate::db::open(&hub.home().db) else {
        return vec![];
    };
    let sql = "SELECT name FROM sqlite_master WHERE type = 'table' AND name GLOB 'd_*'";
    conn.prepare(sql)
        .and_then(|mut st| st.query_map([], |r| r.get(0))?.collect())
        .unwrap_or_default()
}

/// How many rows a card tells about.
fn rows(hub: &Hub, sql: &str, of: &str) -> Out<i64> {
    crate::db::open(&hub.home().db)
        .and_then(|c| {
            c.query_row(sql, [of], |r| r.get(0))
                .map_err(|e| e.to_string())
        })
        .map_err(|e| (-32603, e))
}

fn say(hub: &Hub, lang: &str) -> Say {
    Say {
        texts: hub.home().texts,
        lang: lang.into(),
    }
}

pub fn call(hub: &Arc<Hub>, name: &str, args: &Value, stamp: Option<&Value>) -> Rpc {
    let args = &fitted(name, args)?;
    if let Some(d) = read::read(hub, name, args)? {
        return Ok(json!({ "summary": d.said, "result": d.data, "files": d.files }));
    }
    let e = edit(name)?;
    let act = e.act(args)?;
    let plan = (e.plan)(hub, act.name, args, &say(hub, "en"))?;
    if act.ask && stamp != Some(&plan.stamp()) {
        return Err(tell(if stamp.is_some() {
            "What this would do changed after the user approved it, so nothing was done. Call it again to show a new card."
        } else {
            "This needs the user's approval on a card in the app. Nothing was done."
        }));
    }
    let d = (plan.work)(hub)?;
    Ok(json!({ "summary": d.said, "result": d.data, "files": d.files }))
}

/// What the person reads before allowing a call.
pub fn card(hub: &Arc<Hub>, name: &str, args: &Value, lang: &str) -> Rpc {
    let e = edit(name)?;
    let args = &fitted(name, args)?;
    let act = e.act(args)?.name;
    let stamp = (e.plan)(hub, act, args, &say(hub, "en"))?.stamp();
    let plan = (e.plan)(hub, act, args, &say(hub, lang))?;
    let rows: Vec<Value> = plan
        .rows
        .iter()
        .map(|(label, value)| json!({ "label": label, "value": value }))
        .collect();
    Ok(json!({ "title": plan.title, "rows": rows, "stamp": stamp }))
}
