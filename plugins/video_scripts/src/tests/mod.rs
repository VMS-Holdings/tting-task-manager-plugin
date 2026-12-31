mod links;
mod tables;
mod texts;
mod tools;
mod writing;

use crate::app::This;
use plugin_kit::serde_json::{self, Value, json};
use plugin_kit::{App, LANGS};
use std::collections::HashSet;
use std::sync::{Arc, Condvar, Mutex};

pub fn open(lang: &str) -> Arc<App> {
    App::test(This::default(), env!("CARGO_MANIFEST_DIR"), lang)
}

pub fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method} {args}: {e:?}"))
}

pub fn fails(app: &App, method: &str, args: Value) -> String {
    app.call(method, &args).err().unwrap_or_else(|| panic!("{method} {args} went through")).1
}

pub fn tool(app: &App, name: &str, args: Value) -> Value {
    app.tool(&format!("video_scripts_{name}"), &args, None, false).unwrap_or_else(|e| panic!("{name} {args}: {}", e.1))["result"].clone()
}

pub fn refused(app: &App, name: &str, args: Value) -> String {
    app.tool(&format!("video_scripts_{name}"), &args, None, false).err().unwrap_or_else(|| panic!("{name} {args} went through")).1
}

/// A script with an outline and a text of its own.
pub fn script(app: &App, title: &str) -> i64 {
    let id = call(app, "script.add", json!({ "channel": null, "title": title }))["id"].as_i64().unwrap();
    write(app, id, "outline", "## Hook\n- why\n\n## Steps\n- how\n\n## End\n- so");
    id
}

/// Types a text over the one there is.
pub fn write(app: &App, script: i64, side: &str, text: &str) -> Value {
    let now = call(app, "script.get", json!({ "id": script }))[if side == "outline" { "outline" } else { "text" }].clone();
    call(app, "text.save", json!({ "script": script, "side": side, "n": now["n"], "rev": now["rev"], "text": text }))
}

/// Stands in for the model: answers each kind of question, fails those in `down`, and lets only as many sections through as were allowed.
#[derive(Default)]
pub struct Model {
    pub down: Mutex<HashSet<&'static str>>,
    pub asked: Mutex<Vec<&'static str>>,
    held: Mutex<Option<usize>>,
    more: Condvar,
}

fn kind(params: &Value) -> &'static str {
    let system = params["system"].as_str().unwrap();
    let begins = [("You write one section", "section"), ("You edit one section", "hold"), ("You make one section", "polish"), ("You bring one section", "fit")];
    let has = |key: &str| !params["schema"]["properties"][key].is_null();
    let keys = [("ideas", "ideas"), ("curiosity", "titles"), ("questions", "questions"), ("sections", "outline"), ("question", "hooks"), ("words", "words"), ("facts", "sift"), ("reply", "talk")];
    begins.iter().find(|b| system.starts_with(b.0)).or_else(|| keys.iter().find(|k| has(k.0))).map_or("text", |k| k.1)
}

impl Model {
    pub fn of(app: &App) -> Arc<Model> {
        let model = Arc::new(Model::default());
        let mine = model.clone();
        app.host.stand_in(move |method, params| {
            assert_eq!(method, "host.model_json");
            Ok(json!({ "value": mine.answer(params)? }))
        });
        model
    }

    /// From now on `n` sections more are written, and the next one waits.
    pub fn allow(&self, n: usize) {
        *self.held.lock().unwrap() = Some(n);
        self.more.notify_all();
    }

    pub fn fail(&self, kind: &'static str, on: bool) {
        let mut down = self.down.lock().unwrap();
        if on { down.insert(kind) } else { down.remove(kind) };
    }

    pub fn count(&self, kind: &str) -> usize {
        self.asked.lock().unwrap().iter().filter(|k| **k == kind).count()
    }

    fn answer(&self, params: &Value) -> Result<Value, String> {
        let kind = kind(params);
        self.asked.lock().unwrap().push(kind);
        if kind == "section" {
            let mut held = self.more.wait_while(self.held.lock().unwrap(), |held| *held == Some(0)).unwrap();
            *held = held.map(|n| n - 1);
        }
        if self.down.lock().unwrap().contains(kind) {
            return Err("host.model_json timed out".into());
        }
        let input: Value = serde_json::from_str(params["input"].as_str().unwrap()).unwrap();
        let words = |n: i64| vec!["word"; n.max(1) as usize].join(" ");
        Ok(match kind {
            "ideas" => json!({ "ideas": (1..=input["count"].as_i64().unwrap_or(3)).map(|n| json!({ "title": format!("Fresh idea {n}"), "topic": "t", "angle": "a", "emoji": "🍋", "seconds": 300, "template": "teach", "video": 1 })).collect::<Vec<_>>() }),
            "titles" => json!({ "curiosity": "One", "mistake": "Two", "hidden": "Three", "contrast": "Four", "gain": "Five" }),
            "questions" => json!({ "questions": ["a?", "b?", "c?", "d?"] }),
            "outline" => json!({ "sections": (1..=6).map(|n| json!({ "title": format!("Part {n}"), "points": ["point"], "leads_on": "", "share": 10 })).collect::<Vec<_>>() }),
            "hooks" => json!({ "question": "Why does it burn?", "story": "It burned again.", "fact": "Pans lie." }),
            "words" => json!({ "words": ["pan", "heat", "egg"] }),
            "sift" => json!({ "facts": ["a fact"] }),
            "talk" => json!({ "reply": "Shorter now.", "change": { "kind": "none", "old": "", "from": 0, "to": 0, "new": "" } }),
            "section" => json!({ "text": words(input["goal"].as_i64().unwrap()) }),
            "hold" | "polish" => json!({ "text": input["section"]["text"].as_str().unwrap().replacen("word", if kind == "hold" { "held" } else { "polished" }, 1) }),
            _ => json!({ "text": "better words" }),
        })
    }
}

#[test]
fn everything_is_declared() {
    let app = open("en");
    assert_eq!(app.problems(), Vec::<String>::new());
    assert_eq!(app.contract()["asks"], json!(["channel.delete", "idea.delete", "sample.clear", "script.delete", "source.delete", "template.delete", "voice.delete"]));
}

#[test]
fn a_text_for_every_key_the_server_uses() {
    let texts = open("en").env().texts;
    let keys = "channel.first desk.point section.opening section.ending section.body question.q1 question.q4 notice.done notice.failed export.file templates.copy_name time.zero time.s time.m time.ms time.h time.hm time.about card.which card.count card.versions card.used_by card.more card.channels demo.s1.third demo.ideas.i10.title demo.src2.text demo.voice.example";
    for lang in LANGS {
        for key in keys.split(' ') {
            let text = texts.t(lang, key, &[]);
            assert!(text != key && !text.contains("plural"), "{lang} {key}: {text}");
        }
    }
}
