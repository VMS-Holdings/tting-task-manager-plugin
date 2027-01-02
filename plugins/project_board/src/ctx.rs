//! What every rule needs besides the project: the day, the days off and the language of the app.
use crate::day::{self, Day, Off};
use crate::rpc::{Fault, Out, user};
use crate::text::Texts;
use serde_json::{Value, json};

#[derive(Debug, Clone)]
pub struct Cal {
    pub today: Day,
    pub off: Off,
}

impl Cal {
    /// Today, or the next working day when today is a day off.
    pub fn base(&self) -> Day {
        self.off.work(self.today)
    }

    /// Working days `finish` is behind `due`. Below zero: days to spare.
    pub fn gap(&self, due: Day, finish: Day) -> i64 {
        if finish > due { self.off.between(day::plus(due, 1), finish) } else { -self.off.between(day::plus(finish, 1), due) }
    }

    /// Working days since `due` passed.
    pub fn late(&self, due: Day) -> i64 {
        if due < self.today { self.off.between(day::plus(due, 1), self.today).max(1) } else { 0 }
    }
}

#[derive(Clone)]
pub struct Ctx {
    pub cal: Cal,
    pub lang: String,
    pub texts: Texts,
}

impl Ctx {
    pub fn say(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.texts.t(&self.lang, key, vars)
    }

    pub fn count(&self, key: &str, n: i64) -> String {
        self.say(key, &[("n", n.to_string())])
    }

    pub fn day(&self, d: Day) -> String {
        self.texts.day(&self.lang, d)
    }

    pub fn gap(&self, n: i64) -> String {
        match n {
            0 => self.say("gap.fit", &[]),
            n if n > 0 => self.count("gap.late", n),
            n => self.count("gap.early", -n),
        }
    }

    /// The parts of a text written as `a|b|c`.
    pub fn list(&self, key: &str) -> Vec<String> {
        self.say(key, &[]).split('|').map(String::from).collect()
    }
}

pub fn iso(d: Option<Day>) -> Value {
    json!(d.map(day::write))
}

// ---------- reading arguments ----------

pub fn user_with(key: &str, vars: Value) -> Fault {
    user(format!("{key}|{vars}"))
}

pub fn fits(text: String, max: usize) -> Out<String> {
    if text.chars().count() > max { Err(user_with("error.too_long", json!({ "n": max }))) } else { Ok(text) }
}

/// One line.
pub fn squeeze(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn line(v: &Value, max: usize) -> Out<String> {
    fits(squeeze(v.as_str().unwrap_or_default()), max)
}

/// Text that keeps its line breaks.
pub fn lines(v: &Value, max: usize) -> Out<String> {
    fits(v.as_str().unwrap_or_default().replace("\r\n", "\n").trim().to_string(), max)
}

pub fn clip(s: &str, max: usize) -> String {
    squeeze(s).chars().take(max).collect::<String>().trim_end().to_string()
}

pub fn needed(text: String, error: &str) -> Out<String> {
    if text.is_empty() { Err(user(error)) } else { Ok(text) }
}

/// Empty and null are no day.
pub fn day_of(v: &Value) -> Out<Option<Day>> {
    match v {
        Value::Null => Ok(None),
        Value::String(s) if s.trim().is_empty() => Ok(None),
        Value::String(s) => day::read(s.trim()).map(Some).ok_or_else(|| user("error.bad_date")),
        _ => Err(user("error.bad_date")),
    }
}

pub fn same(a: &str, b: &str) -> bool {
    squeeze(a).to_lowercase() == squeeze(b).to_lowercase()
}
