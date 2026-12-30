use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

/// The plugin's locale files, for text the process writes itself: reasons, sample rows, sheets and approval cards.
/// Only `{name}` placeholders are used in these keys, so no ICU parsing is needed here.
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
        let text = self.raw(lang, key).or_else(|| self.raw("en", key)).unwrap_or_else(|| key.to_string());
        vars.iter().fold(text, |s, (k, v)| s.replace(&format!("{{{k}}}"), &grouped(lang, v)))
    }
}

/// `1,234,567` the way the screen writes it in this language. Anything else stays as it is.
fn grouped(lang: &str, v: &str) -> String {
    let parts: Vec<&str> = v.trim_start_matches('-').split(',').collect();
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if parts.len() < 2 || parts[0].len() > 3 || !digits(parts[0]) || !parts[1..].iter().all(|x| x.len() == 3 && digits(x)) {
        return v.into();
    }
    match lang {
        "es" if v.trim_start_matches('-').len() == 5 => v.replace(',', ""),
        "es" | "pt-BR" => v.replace(',', "."),
        "fr" => v.replace(',', "\u{202f}"),
        _ => v.into(),
    }
}

/// The texts in one language.
#[derive(Clone, Copy)]
pub struct Say<'a> {
    pub texts: &'a Texts,
    pub lang: &'a str,
}

impl Say<'_> {
    pub fn t(&self, key: &str) -> String {
        self.texts.t(self.lang, key, &[])
    }

    pub fn with(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.texts.t(self.lang, key, vars)
    }

    /// The name of a value; an empty one is `none`.
    pub fn name(&self, group: &str, value: &str) -> String {
        self.t(&format!("{group}.{}", if value.is_empty() { "none" } else { value }))
    }

    /// A list kept in one text, split at `|`.
    pub fn list(&self, key: &str) -> Vec<String> {
        self.t(key).split('|').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::grouped;

    #[test]
    fn money_is_grouped_as_on_the_screen() {
        for (lang, v, want) in [("ko", "1,234,567", "1,234,567"), ("es", "1,234", "1234"), ("es", "-12,345", "-12.345"), ("pt-BR", "1,234", "1.234"), ("fr", "1,234,567", "1\u{202f}234\u{202f}567")] {
            assert_eq!(grouped(lang, v), want);
        }
        for v in ["A,123", "1,23", "2026-05-12", "", "12,3456"] {
            assert_eq!(grouped("fr", v), v);
        }
    }
}
