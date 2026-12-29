use crate::day::Day;
use chrono::Datelike;
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

/// The plugin's locale files, for text the process writes itself: what is late, notes, copied text, sample rows and approval cards.
/// Knows `{name}` and `{n, plural, one {…} other {…}}`, the two forms the files use.
#[derive(Clone, Default)]
pub struct Texts {
    langs: HashMap<String, Value>,
}

/// Every number a sentence counts is small, so the `many` of millions never comes up.
fn one(lang: &str, n: i64) -> bool {
    match lang {
        "en" | "es" => n == 1,
        "fr" | "pt-BR" => n == 0 || n == 1,
        _ => false,
    }
}

/// Where the bracket opened before `from` closes.
fn close(s: &str, from: usize) -> usize {
    let mut depth = 1;
    for (i, c) in s[from..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return from + i;
        }
    }
    s.len()
}

fn plural(lang: &str, options: &str, n: i64) -> String {
    let (mut at, mut other, mut picked) = (0, "", None);
    while let Some(open) = options[at..].find('{').map(|i| at + i) {
        let end = close(options, open + 1);
        let (name, text) = (options[at..open].trim(), &options[open + 1..end]);
        if name == "other" {
            other = text;
        }
        if name == format!("={n}") || (name == "one" && one(lang, n) && picked.is_none()) {
            picked = Some(text);
        }
        at = (end + 1).min(options.len());
    }
    picked.unwrap_or(other).replace('#', &n.to_string())
}

fn format(lang: &str, msg: &str, vars: &[(&str, String)]) -> String {
    let value = |name: &str| vars.iter().find(|(k, _)| *k == name).map(|(_, v)| v.as_str());
    let (mut out, mut at) = (String::new(), 0);
    while let Some(open) = msg[at..].find('{').map(|i| at + i) {
        out.push_str(&msg[at..open]);
        let end = close(msg, open + 1);
        let body = &msg[open + 1..end];
        let mut parts = body.splitn(3, ',');
        let name = parts.next().unwrap_or_default().trim();
        match (parts.next().map(str::trim), parts.next()) {
            (Some("plural"), Some(options)) => {
                let n = value(name).and_then(|v| v.parse().ok()).unwrap_or(0);
                out.push_str(&format(lang, &plural(lang, options, n), vars));
            }
            _ => out.push_str(value(name).unwrap_or_default()),
        }
        at = (end + 1).min(msg.len());
    }
    out.push_str(&msg[at..]);
    out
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
        let text = self.raw(lang, key).or_else(|| self.raw("en", key)).unwrap_or_else(|| key.to_string());
        format(lang, &text, vars)
    }

    /// A day without its year, the way the language writes it.
    pub fn day(&self, lang: &str, d: Day) -> String {
        let months = self.t(lang, "date.months", &[]);
        let name = months.split('|').nth(d.month0() as usize).unwrap_or_default().to_string();
        self.t(lang, "date.day", &[("month", name), ("d", d.day().to_string())])
    }
}
