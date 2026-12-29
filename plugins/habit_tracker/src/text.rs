//! The plugin's locale files, for text the process writes itself: sample data and approval cards.
use crate::model::{Set, num};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Default)]
pub struct Texts {
    langs: HashMap<String, Value>,
}

impl Texts {
    pub fn load(dir: &Path) -> Self {
        let read = |l: &str| serde_json::from_str(&std::fs::read_to_string(dir.join("locales").join(format!("{l}.json"))).ok()?).ok();
        Texts { langs: crate::LANGS.iter().filter_map(|l| Some((l.to_string(), read(l)?))).collect() }
    }

    fn raw(&self, lang: &str, key: &str) -> Option<String> {
        self.langs.get(lang)?.pointer(&format!("/{}", key.replace('.', "/")))?.as_str().map(String::from)
    }

    pub fn t(&self, lang: &str, key: &str, vars: &[(&str, String)]) -> String {
        match self.raw(lang, key) {
            Some(text) => fill(lang, &text, vars, None),
            None => self.raw("en", key).map_or_else(|| key.to_string(), |text| fill("en", &text, vars, None)),
        }
    }

    /// `8잔`, `30 min`.
    pub fn amount(&self, lang: &str, set: &Set, hundredths: i64) -> String {
        self.t(lang, &format!("unit.{}", set.unit), &[("n", num(hundredths).to_string()), ("unit", set.unit_name.clone())])
    }
}

/// The parts of ICU MessageFormat the locale files use: `{name}`, `{n, plural, =0 {…} one {…} other {# …}}` and `''`.
pub fn fill(lang: &str, text: &str, vars: &[(&str, String)], count: Option<&str>) -> String {
    let find = |name: &str| vars.iter().find(|(k, _)| *k == name).map(|x| x.1.as_str());
    let mut out = String::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if let Some(n) = count.filter(|_| c == '#') {
            out.push_str(&number(lang, n));
        } else if rest.starts_with("''") {
            out.push('\'');
            rest = &rest[1..];
        } else if let Some((inner, after)) = braces(rest) {
            let mut parts = inner.splitn(3, ',').map(str::trim);
            let name = parts.next().unwrap_or_default();
            match (find(name), parts.next(), parts.next()) {
                (Some(n), Some("plural"), Some(arms)) => out.push_str(&fill(lang, arm(lang, arms, n), vars, Some(n))),
                (Some(v), None, _) => out.push_str(v),
                _ => out.push_str(&rest[..inner.len() + 2]),
            }
            rest = after;
            continue;
        } else {
            out.push(c);
        }
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// What is inside the braces `text` starts with, and what follows them.
fn braces(text: &str) -> Option<(&str, &str)> {
    let mut depth = 0;
    for (at, c) in text.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return (at > 0).then(|| (&text[1..at], &text[at + 1..]));
        }
    }
    None
}

fn arm<'a>(lang: &str, arms: &'a str, n: &str) -> &'a str {
    let mut found: Vec<(&str, &str)> = vec![];
    let mut rest = arms;
    while let Some((inner, after)) = rest.find('{').and_then(|at| braces(&rest[at..])) {
        found.push((rest[..rest.find('{').unwrap_or(0)].trim(), inner));
        rest = after;
    }
    let get = |name: &str| found.iter().find(|x| x.0 == name).map(|x| x.1);
    get(&format!("={n}")).or_else(|| get(plural(lang, n))).or_else(|| get("other")).unwrap_or_default()
}

/// The plural class of CLDR for a number in our seven languages.
fn plural(lang: &str, n: &str) -> &'static str {
    let value: f64 = n.parse().unwrap_or(0.0);
    let one = match lang {
        "en" => n == "1",
        "es" => value == 1.0,
        "fr" | "pt-BR" => (0.0..2.0).contains(&value),
        _ => return "other",
    };
    let many = lang != "en" && value != 0.0 && value % 1e6 == 0.0;
    if one { "one" } else if many { "many" } else { "other" }
}

/// `1200.5` with the marks of the language.
pub fn number(lang: &str, n: &str) -> String {
    let (whole, part) = n.split_once('.').unwrap_or((n, ""));
    if whole.is_empty() || !whole.chars().chain(part.chars()).all(|c| c.is_ascii_digit()) {
        return n.into();
    }
    let (group, point) = match lang {
        "es" | "pt-BR" => (".", ","),
        "fr" => ("\u{202f}", ","),
        _ => (",", "."),
    };
    let mut out = String::new();
    for (at, c) in whole.chars().enumerate() {
        let left = whole.len() - at;
        // Spanish leaves four digits together.
        if at > 0 && left % 3 == 0 && !(lang == "es" && whole.len() == 4) {
            out.push_str(group);
        }
        out.push(c);
    }
    if part.is_empty() { out } else { format!("{out}{point}{part}") }
}
