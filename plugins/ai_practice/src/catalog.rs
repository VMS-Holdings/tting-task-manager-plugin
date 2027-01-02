//! The twelve courses that come with the plugin: their order and kinds from `catalog.json`, their words from the locale files.
use crate::app::Cx;
use crate::calc;
use serde_json::{Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::OnceLock;

pub struct Unit {
    pub key: String,
    pub kind: String,
    pub group: String,
    pub steps: usize,
    pub first: String,
    /// The kinds of the questions of a test.
    pub q: Vec<String>,
}

pub struct Course {
    pub key: String,
    pub cat: String,
    pub art: String,
    pub shape: usize,
    pub minutes: i64,
    pub units: Vec<Unit>,
}

pub fn all() -> &'static [Course] {
    static ALL: OnceLock<Vec<Course>> = OnceLock::new();
    ALL.get_or_init(|| {
        let file: Value = serde_json::from_str(include_str!("catalog.json")).expect("catalog.json");
        let word = |v: &Value| v.as_str().unwrap_or_default().to_string();
        let unit = |u: &Value| Unit {
            key: word(&u["key"]),
            kind: word(&u["kind"]),
            group: word(&u["group"]),
            steps: u["steps"].as_u64().unwrap_or(0) as usize,
            first: word(&u["first"]),
            q: u["q"].as_array().into_iter().flatten().map(word).collect(),
        };
        let course = |(i, c): (usize, &Value)| Course {
            key: word(&c["key"]),
            cat: word(&c["cat"]),
            art: word(&c["art"]),
            shape: i % 3,
            minutes: c["minutes"].as_i64().unwrap_or(15),
            units: c["units"].as_array().into_iter().flatten().map(unit).collect(),
        };
        file.as_array().into_iter().flatten().enumerate().map(course).collect()
    })
}

pub fn get(key: &str) -> Option<&'static Course> {
    all().iter().find(|c| c.key == key)
}

impl Course {
    pub fn unit(&self, key: &str) -> Option<&Unit> {
        self.units.iter().find(|u| u.key == key)
    }
}

/// A question with one right answer, before its options are mixed. The right one is the first.
pub struct Ask {
    pub ask: String,
    pub options: Vec<String>,
    pub why: String,
}

/// The question at `at`, for example `course.c02.read.check`. Some units have none.
pub fn ask(x: &Cx, at: &str) -> Option<Ask> {
    let options: Vec<String> = ["a", "b", "c", "d"].iter().filter_map(|o| x.maybe(&format!("{at}.{o}"))).collect();
    let ask = x.maybe(&format!("{at}.ask"))?;
    (options.len() == 4).then(|| Ask { ask, options, why: x.t(&format!("{at}.why")) })
}

/// The order in which the options of a question of a reading are shown: always the same for the same question.
pub fn order_of(at: &str) -> Vec<usize> {
    let mut h = DefaultHasher::new();
    at.hash(&mut h);
    calc::shuffled(4, h.finish())
}

/// The questions that go on when the model does not answer: `key` finds one again in any language.
pub fn ready_keys() -> Vec<(&'static str, String)> {
    let mut out = vec![];
    for c in all() {
        for u in &c.units {
            if u.kind == "read" {
                out.push((c.key.as_str(), format!("course.{}.{}.check", c.key, u.key)));
            }
            for (i, _) in u.q.iter().enumerate().filter(|(_, q)| *q == "one") {
                out.push((c.key.as_str(), format!("course.{}.{}.q{}", c.key, u.key, i + 1)));
            }
        }
    }
    out
}

/// What a task asks for, of a course that came with the plugin or of one the model made.
#[derive(Default, Clone)]
pub struct Task {
    pub title: String,
    pub scene: String,
    pub todo: String,
    pub prompt: Vec<String>,
    pub goals: Vec<String>,
    pub how: String,
    /// Who speaks first: `ai` plays the other side, `me` asks an assistant.
    pub first: String,
    pub me: String,
    pub ai: String,
    pub opening: String,
}

impl Task {
    pub fn json(&self) -> Value {
        json!({ "title": self.title, "scene": self.scene, "todo": self.todo, "prompt": self.prompt, "goals": self.goals, "how": self.how, "first": self.first, "me": self.me, "ai": self.ai })
    }
}

pub fn task(x: &Cx, course: &str, unit: &Unit) -> Task {
    let t = |k: &str| x.t(&format!("course.{course}.{}.{k}", unit.key));
    Task {
        title: t("title"),
        scene: t("scene"),
        todo: t("todo"),
        prompt: (1..=3).map(|n| t(&format!("prompt{n}"))).collect(),
        goals: (1..=5).map(|n| t(&format!("g{n}"))).collect(),
        how: t("how"),
        first: unit.first.clone(),
        me: t("me"),
        ai: t("ai"),
        opening: x.maybe(&format!("course.{course}.{}.opening", unit.key)).unwrap_or_default(),
    }
}
