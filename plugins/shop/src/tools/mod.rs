//! What an AI can do here: the same data and actions as the screens. A change that reaches a shop, a supplier or a buyer, or that
//! cannot be taken back, comes with a card for the person. The words of the card and the work are one plan, made again when it runs:
//! when the words are no longer the same, nothing runs.
mod desk;
mod goods;
mod orders;
mod people;
mod read;
#[cfg(test)]
mod tests;

use crate::app::App;
use crate::rpc::{Fault, Out, Rpc, USER_ERROR};
use crate::text::Texts;
use serde_json::{Map, Value, json};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// One action of a tool that changes something.
struct Act {
    name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    /// A person approves it on a card.
    ask: bool,
    /// Also for assistants outside the app, where no card can be shown.
    outside: bool,
}

impl Act {
    const fn new(name: &'static str, does: &'static str, needs: &'static [&'static str], may: &'static [&'static str]) -> Self {
        Act { name, does, needs, may, ask: false, outside: false }
    }

    const fn asks(mut self) -> Self {
        self.ask = true;
        self
    }

    const fn outside(mut self) -> Self {
        self.outside = true;
        self
    }
}

type Planner = fn(&Arc<App>, &str, &Value, &Say) -> Out<Plan>;

struct Edit {
    name: &'static str,
    about: &'static str,
    acts: &'static [Act],
    props: fn() -> Value,
    plan: Planner,
}

const EDITS: [Edit; 8] = [goods::FIND, goods::PRODUCT, goods::SUPPLIER, goods::LISTING, orders::ORDER, orders::BUY, people::BUYER, people::INQUIRY];

/// What the app shows of one card: rows, lines of a row and letters of a row.
const ROWS: usize = 9;
const LINES: usize = 20;
const WIDE: usize = 1400;

type Work = Box<dyn FnOnce(&Arc<App>) -> Out<Done>>;

struct Plan {
    title: String,
    rows: Vec<(String, Vec<String>)>,
    work: Work,
}

impl Plan {
    /// Runs as soon as it is called.
    fn now(work: impl FnOnce(&Arc<App>) -> Out<Done> + 'static) -> Out<Self> {
        Ok(Plan { title: String::new(), rows: vec![], work: Box::new(work) })
    }

    fn ask(title: String, rows: Vec<(String, Vec<String>)>, work: impl FnOnce(&Arc<App>) -> Out<Done> + 'static) -> Out<Self> {
        if rows.len() > ROWS {
            return Err(tell("That is more than fits on one card. Do it for fewer shops or suppliers at a time."));
        }
        Ok(Plan { title, rows, work: Box::new(work) })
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

impl Done {
    fn new(said: impl Into<String>, data: Value) -> Self {
        Done { said: said.into(), data, files: vec![] }
    }

    /// What a section answered. Long work goes on by itself after `running`.
    fn of(r: Value, said: impl Into<String>) -> Self {
        if r["running"] == true { Done::new("It takes a while and goes on in the background. Read the list again in a few minutes.", r) } else { Done::new(said, r) }
    }

    fn running(&self) -> bool {
        self.data["running"] == true
    }
}

/// Words for a card, in the language the person reads.
struct Say {
    texts: Texts,
    lang: String,
    base: String,
}

impl Say {
    fn new(app: &App, lang: &str) -> Out<Self> {
        Ok(Say { texts: app.env().texts, lang: lang.into(), base: app.base(&app.db()?)? })
    }

    fn t(&self, key: &str) -> String {
        self.texts.t(&self.lang, key, &[])
    }

    fn with(&self, key: &str, name: &str, value: &str) -> String {
        self.texts.t(&self.lang, key, &[(name, value.into())])
    }

    fn money(&self, v: f64) -> String {
        money(&self.lang, v, &self.base)
    }
}

/// `14,200원`, `12.30 USD`: an amount the way the screens write it.
fn money(lang: &str, v: f64, cur: &str) -> String {
    let places = if ["KRW", "JPY", "VND"].contains(&cur) { 0 } else { 2 };
    let text = format!("{:.places$}", v.abs());
    let (whole, part) = text.split_once('.').unwrap_or((&text, ""));
    let (group, point) = match lang {
        "es" | "pt-BR" => (".", ","),
        "fr" => ("\u{202f}", ","),
        _ => (",", "."),
    };
    let mut out = String::new();
    for (n, d) in whole.chars().enumerate() {
        if n > 0 && (whole.len() - n).is_multiple_of(3) && !(lang == "es" && whole.len() == 4) {
            out.push_str(group);
        }
        out.push(d);
    }
    if !part.is_empty() {
        out = format!("{out}{point}{part}");
    }
    if v < 0.0 && text.chars().any(|c| c.is_ascii_digit() && c != '0') {
        out.insert(0, '-');
    }
    if lang == "ko" && cur == "KRW" { format!("{out}원") } else { format!("{out} {cur}") }
}

/// A sentence for the assistant. Keys of the locale files go through `readable`.
fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

/// `error.said|…` in words.
fn plain(app: &App, text: &str) -> String {
    let (key, detail) = text.split_once('|').unwrap_or((text, ""));
    if !key.starts_with("error.") || key.contains(' ') {
        return text.into();
    }
    let said = app.t(key, &[("detail", detail.into())]);
    if detail.is_empty() || said.contains(detail) { said } else { format!("{said} ({detail})") }
}

/// The rows the screens read keep the reason of a failure as a key.
fn readable(app: &App, v: &mut Value) {
    match v {
        Value::Object(o) => {
            for (k, x) in o.iter_mut() {
                match x {
                    Value::String(s) if ["error", "detail"].contains(&k.as_str()) => *s = plain(app, s),
                    _ => readable(app, x),
                }
            }
        }
        Value::Array(a) => a.iter_mut().for_each(|x| readable(app, x)),
        _ => {}
    }
}

fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn texts(about: &str) -> Value {
    json!({ "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": 200, "description": about })
}

fn one_of(of: &[&str], about: &str) -> Value {
    json!({ "type": "string", "enum": of, "description": about })
}

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

impl Edit {
    fn json(&self, outside: bool) -> Option<Value> {
        let acts: Vec<&Act> = self.acts.iter().filter(|a| !outside || a.outside).collect();
        let names: Vec<&str> = acts.iter().map(|a| a.name).collect();
        let all = (self.props)();
        let mut props = Map::new();
        props.insert("action".into(), json!({ "type": "string", "enum": names }));
        for k in acts.iter().flat_map(|a| a.needs.iter().chain(a.may)) {
            props.insert(k.to_string(), all[*k].clone());
        }
        let list = |of: &[&str]| of.iter().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(", ");
        let lines: Vec<String> = acts
            .iter()
            .map(|a| {
                let takes = match (a.needs, a.may) {
                    ([], []) => String::new(),
                    (n, []) => format!(" Needs {}.", list(n)),
                    ([], m) => format!(" May take {}.", list(m)),
                    (n, m) => format!(" Needs {}; may take {}.", list(n), list(m)),
                };
                format!("- `{}`: {}{takes}{}", a.name, a.does, if a.ask { " The user approves it on a card." } else { "" })
            })
            .collect();
        let asks: Vec<&str> = acts.iter().filter(|a| a.ask).map(|a| a.name).collect();
        let mut v = json!({ "name": self.name, "description": format!("{}\n{}", self.about, lines.join("\n")), "inputSchema": schema(json!(props), &["action"]),
            "annotations": { "readOnlyHint": false, "destructiveHint": !asks.is_empty() } });
        if !asks.is_empty() {
            v["ask"] = json!(asks);
        }
        (!acts.is_empty()).then_some(v)
    }

    /// The action a call names, once its arguments fit it.
    fn act(&self, args: &Value) -> Out<&Act> {
        let name = args["action"].as_str().unwrap_or_default();
        let act = self.acts.iter().find(|a| a.name == name).ok_or_else(|| {
            tell(format!("`action` must be one of: {}", self.acts.iter().map(|a| a.name).collect::<Vec<_>>().join(", ")))
        })?;
        let takes = || act.needs.iter().chain(act.may).copied().collect::<Vec<_>>();
        if let Some(k) = args.as_object().into_iter().flatten().map(|x| x.0).find(|k| *k != "action" && !takes().contains(&k.as_str())) {
            return Err(tell(format!("`{name}` does not take `{k}`. It takes: {}", takes().join(", "))));
        }
        let empty = |v: &Value| v.is_null() || v.as_str().is_some_and(|s| s.trim().is_empty()) || v.as_array().is_some_and(Vec::is_empty);
        match act.needs.iter().find(|k| empty(&args[**k])) {
            Some(k) => Err(tell(format!("`{name}` needs `{k}`"))),
            None => Ok(act),
        }
    }
}

/// `outside`: for an assistant that runs without the app.
pub fn list(outside: bool) -> Vec<Value> {
    read::tools().into_iter().chain(EDITS.iter().filter_map(|e| e.json(outside))).collect()
}

fn run(app: &Arc<App>, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    if let Some((said, mut data)) = read::read(app, name, args)? {
        readable(app, &mut data);
        return Ok(json!({ "summary": said, "result": data }));
    }
    let edit = EDITS.iter().find(|e| e.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
    let act = edit.act(args)?;
    if outside && !act.outside {
        return Err(tell(format!("`{}` works only in a conversation inside the app", act.name)));
    }
    let plan = (edit.plan)(app, act.name, args, &Say::new(app, "en")?)?;
    if act.ask && stamp != Some(&plan.stamp()) {
        return Err(tell(if stamp.is_some() {
            "What this would do changed after the user approved it, so nothing was done. Call it again to show a new card."
        } else {
            "This needs the user's approval on a card in the app. Nothing was done."
        }));
    }
    let mut done = (plan.work)(app)?;
    readable(app, &mut done.data);
    Ok(json!({ "summary": done.said, "result": done.data, "files": done.files }))
}

pub fn call(app: &Arc<App>, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    run(app, name, args, stamp, outside).map_err(|e| Fault(e.0, plain(app, &e.1)))
}

/// One row of a card. A long text goes on in the next row; a long list says how many are left.
fn fit(say: &Say, label: &str, lines: &[String]) -> Vec<Value> {
    let row = |value: String| json!({ "label": label, "value": value });
    if let [text] = lines {
        let all: Vec<char> = text.chars().collect();
        return all.chunks(WIDE).map(|part| row(part.iter().collect())).collect();
    }
    let mut wide = 0;
    let fits = lines.iter().take(LINES).take_while(|l| {
        wide += l.chars().count() + 1;
        wide <= WIDE
    });
    let shown = fits.count().max(1).min(lines.len());
    let mut out = lines[..shown].to_vec();
    if shown < lines.len() {
        out.push(say.with("common.and_more", "n", &(lines.len() - shown).to_string()));
    }
    vec![row(out.join("\n"))]
}

/// What the person reads before allowing a call.
pub fn card(app: &Arc<App>, name: &str, args: &Value, lang: &str) -> Rpc {
    let make = |lang: &str| -> Out<Plan> {
        let edit = EDITS.iter().find(|e| e.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
        (edit.plan)(app, edit.act(args)?.name, args, &Say::new(app, lang)?)
    };
    let stamp = make("en").map(|p| p.stamp()).map_err(|e| Fault(e.0, plain(app, &e.1)))?;
    let plan = make(lang).map_err(|e| Fault(e.0, plain(app, &e.1)))?;
    let say = Say::new(app, lang)?;
    let rows: Vec<Value> = plan.rows.iter().flat_map(|(label, lines)| fit(&say, label, lines)).collect();
    Ok(json!({ "title": plan.title, "rows": rows, "stamp": stamp }))
}
