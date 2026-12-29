use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

/// The plugin's locale files, for text the process writes itself (cards, what goes into a description).
/// Only `{name}` placeholders are used in these keys, so no ICU parsing is needed here.
#[derive(Clone, Default)]
pub struct Texts {
    langs: HashMap<String, Value>,
}

impl Texts {
    pub fn load(dir: &Path) -> Self {
        let mut langs = HashMap::new();
        for l in crate::LANGS {
            if let Ok(s) = std::fs::read_to_string(dir.join("locales").join(format!("{l}.json")))
                && let Ok(v) = serde_json::from_str::<Value>(&s)
            {
                langs.insert(l.to_string(), v);
            }
        }
        Texts { langs }
    }

    fn raw(&self, lang: &str, key: &str) -> Option<&str> {
        self.langs.get(lang)?.pointer(&format!("/{}", key.replace('.', "/")))?.as_str()
    }

    pub fn t(&self, lang: &str, key: &str, vars: &[(&str, String)]) -> String {
        let mut s = self.raw(lang, key).or_else(|| self.raw("en", key)).unwrap_or(key).to_string();
        for (k, v) in vars {
            s = s.replace(&format!("{{{k}}}"), v);
        }
        s
    }

    /// The word among `of` whose text under `section` is `said` in any language.
    pub fn word(&self, section: &str, of: &[&str], said: &str) -> Option<String> {
        let said = said.trim().to_lowercase();
        of.iter()
            .find(|k| **k == said || crate::LANGS.iter().any(|l| self.raw(l, &format!("{section}.{k}")).is_some_and(|t| t.to_lowercase() == said)))
            .map(|k| k.to_string())
    }
}
