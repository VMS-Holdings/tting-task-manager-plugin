//! What an AI can do here: the same data and actions as the screens. What leaves the computer, changes how a number is counted or
//! cannot be taken back comes with a card for the person. The card and the work are one plan, made again when it runs: when the
//! words are no longer the same, nothing runs.
mod alerts;
mod boards;
mod docs;
mod inquiries;
mod read;
#[cfg(test)]
mod tests;

use crate::hub::Hub;
use crate::rpc::{Rpc, USER_ERROR, scoped};
use crate::text::Texts;
use serde_json::{Map, Value, json};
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
            ask: false,
        }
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

const EDITS: [Edit; 9] = [
    inquiries::TASK,
    inquiries::INQUIRY,
    inquiries::DATA,
    alerts::ALERT,
    alerts::RESPONSE,
    alerts::DECISION,
    boards::DASHBOARD,
    boards::METRIC,
    docs::DOCUMENT,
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
}

/// A sentence for the assistant.
fn tell(text: impl Into<String>) -> Fault {
    (USER_ERROR, text.into())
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
            "annotations": { "readOnlyHint": false, "destructiveHint": !asks.is_empty() } });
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
        // An emptied draft or memo is a value of its own.
        let missing = |k: &&&str| {
            let v = &args[**k];
            if ["draft", "memo"].contains(*k) {
                v.is_null()
            } else {
                empty(v)
            }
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

fn say(hub: &Hub, lang: &str) -> Say {
    Say {
        texts: hub.home().texts,
        lang: lang.into(),
    }
}

pub fn call(hub: &Arc<Hub>, name: &str, args: &Value, stamp: Option<&Value>) -> Rpc {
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
