use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

/// The plugin's locale files, for text the process writes itself: papers to print, sheets, sample rows and approval cards.
/// Only `{name}` placeholders are used in these keys, so no ICU parsing is needed here.
#[derive(Clone, Default)]
pub struct Texts {
    /// Shared: every call of the screen takes its own copy.
    langs: Arc<HashMap<String, Value>>,
}

impl Texts {
    pub fn load(dir: &Path) -> Self {
        let read = |l: &str| serde_json::from_str(&std::fs::read_to_string(dir.join("locales").join(format!("{l}.json"))).ok()?).ok();
        Texts { langs: Arc::new(crate::LANGS.iter().filter_map(|l| Some((l.to_string(), read(l)?))).collect()) }
    }

    fn raw(&self, lang: &str, key: &str) -> Option<String> {
        self.langs.get(lang)?.pointer(&format!("/{}", key.replace('.', "/")))?.as_str().map(String::from)
    }

    pub fn t(&self, lang: &str, key: &str, vars: &[(&str, String)]) -> String {
        let text = self.raw(lang, key).or_else(|| self.raw("en", key)).unwrap_or_else(|| key.to_string());
        vars.iter().fold(text, |s, (k, v)| s.replace(&format!("{{{k}}}"), v))
    }

    /// A text that holds a list, `a|b|c`.
    pub fn list(&self, lang: &str, key: &str) -> Vec<String> {
        self.t(lang, key, &[]).split('|').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
    }
}
