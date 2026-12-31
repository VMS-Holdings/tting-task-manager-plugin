//! Asking the model: once more when an answer is no use, not again when there is no model, and never past a stop.
pub mod prompts;
pub mod tongue;
use crate::cx::Cx;
use crate::jobs::Job;
use crate::model::*;
use plugin_kit::App;
use plugin_kit::serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// An error this soon is the app saying no, and asking again would only say it again.
const AT_ONCE: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fail {
    NoModel,
    Stopped,
    Failed,
}

/// One piece of work with the model, over as many calls as it needs.
pub struct Line<'a> {
    pub app: &'a App,
    pub cx: &'a Cx,
    pub job: &'a Job,
    /// An answer came, so a later error is not about whether there is a model.
    answered: AtomicBool,
    none: AtomicBool,
}

impl<'a> Line<'a> {
    pub fn new(app: &'a App, cx: &'a Cx, job: &'a Job) -> Self {
        Line { app, cx, job, answered: AtomicBool::new(false), none: AtomicBool::new(false) }
    }

    pub fn no_model(&self) -> bool {
        self.none.load(Relaxed)
    }

    /// `read` gives `None` for an answer that cannot be used. A second try follows, unless the time for `one_wait` is over.
    pub fn ask<T>(&self, system: &str, input: &Value, schema: &Value, secs: u64, read: impl Fn(&Value) -> Option<T>) -> Result<T, Fail> {
        let one_wait = Duration::from_secs(secs.max(100));
        let start = Instant::now();
        // A drawing has no language. The app ends every system prompt with a rule to write in its own language, which is not the deck's.
        let named = input["language"].as_str();
        let system = &named.map_or_else(|| system.to_string(), |l| format!("{system}\n\n{}", prompts::written_in(l)));
        let known = named.filter(|l| *l != prompts::AS_THEY_ARE);
        for _ in 0..2 {
            if start.elapsed() + Duration::from_secs(1) >= one_wait {
                break;
            }
            if self.job.stopped() {
                return Err(Fail::Stopped);
            }
            if self.no_model() {
                return Err(Fail::NoModel);
            }
            let began = Instant::now();
            let answer = self.app.host.model_json(&self.app.model(), system, input, schema, secs);
            if self.job.stopped() {
                return Err(Fail::Stopped);
            }
            match answer {
                Ok(v) => {
                    self.answered.store(true, Relaxed);
                    self.cx.state.no_model.store(false, Relaxed);
                    if known.is_none_or(|l| tongue::written_in(l, &tongue::texts(&v)))
                        && let Some(out) = read(&v)
                    {
                        return Ok(out);
                    }
                    eprintln!("model: an answer that cannot be used");
                }
                Err(e) => {
                    eprintln!("model: {e}");
                    if began.elapsed() < AT_ONCE || e.contains("not in the app") {
                        if self.answered.load(Relaxed) {
                            return Err(Fail::Failed);
                        }
                        self.none.store(true, Relaxed);
                        self.cx.state.no_model.store(true, Relaxed);
                        return Err(Fail::NoModel);
                    }
                }
            }
        }
        Err(Fail::Failed)
    }
}

pub fn language(id: &str) -> &'static str {
    match id {
        "ja" => "Japanese",
        "zh-Hans" => "Simplified Chinese",
        "ko" => "Korean",
        "es" => "Spanish",
        "fr" => "French",
        "pt-BR" => "Brazilian Portuguese",
        "de" => "German",
        "it" => "Italian",
        "id" => "Indonesian",
        "vi" => "Vietnamese",
        "th" => "Thai",
        "tr" => "Turkish",
        _ => "English",
    }
}

fn strings() -> Value {
    json!({ "type": "array", "items": { "type": "string" } })
}

/// The layouts a model may choose. Those with a picture for each item are the person's to choose.
pub fn layouts() -> Vec<&'static str> {
    LAYOUTS.iter().filter(|l| !(["blank", "free", "fold", "gallery"].contains(l) || l.starts_with("pics"))).copied().collect()
}

/// `SlideWords`, with the numbers in `more` in front.
pub fn slide_schema(more: &[&str]) -> Value {
    let text = json!({ "type": "string" });
    let mut icons = vec![""];
    icons.extend(ICONS);
    let mut charts = vec![""];
    charts.extend(CHARTS);
    let mut props = json!({
        "layout": { "type": "string", "enum": layouts() }, "title": text, "text": text, "points": strings(),
        "items": { "type": "array", "items": { "type": "object", "additionalProperties": false, "required": ["title", "text", "value", "icon"],
            "properties": { "title": text, "text": text, "value": text, "icon": { "type": "string", "enum": icons } } } },
        "quote": text, "by": text, "chart": { "type": "string", "enum": charts }, "rows": { "type": "array", "items": strings() }, "notes": text, "picture": text,
    });
    for m in more {
        props[*m] = json!({ "type": "integer" });
    }
    let need: Vec<String> = props.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
    json!({ "type": "object", "additionalProperties": false, "required": need, "properties": props })
}

pub fn slides_schema(more: &[&str]) -> Value {
    json!({ "type": "object", "additionalProperties": false, "required": ["slides"], "properties": { "slides": { "type": "array", "items": slide_schema(more) } } })
}
