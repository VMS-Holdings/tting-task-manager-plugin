//! What the rules found, in a person's language: for letters, cards, the sheet and the assistant.
use crate::model::Reason;
use crate::num;
use plugin_kit::db::all;
use plugin_kit::rpc::Out;
use plugin_kit::rusqlite::Connection;
use plugin_kit::text::Texts;
use std::collections::HashMap;

pub struct Say {
    texts: Texts,
    lang: String,
    own: HashMap<String, String>,
}

impl Say {
    pub fn new(c: &Connection, texts: &Texts, lang: &str) -> Out<Self> {
        let own = all(c, "SELECT key, name FROM kinds", [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
        Ok(Say { texts: texts.clone(), lang: lang.into(), own })
    }

    pub fn t(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.texts.t(&self.lang, key, vars)
    }

    pub fn word(&self, group: &str, key: &str) -> String {
        if key.is_empty() { String::new() } else { self.t(&format!("{group}.{key}"), &[]) }
    }

    pub fn kind(&self, key: &str) -> String {
        self.own.get(key).cloned().unwrap_or_else(|| self.word("kind", key))
    }

    pub fn reason(&self, r: &Reason) -> String {
        let vars: Vec<(&str, String)> = r.vars.as_object().into_iter().flatten().map(|(k, v)| {
            let text = v.as_str().map_or_else(|| v.to_string(), String::from);
            let shown = match k.as_str() {
                "field" => self.word("field", &text),
                "kind" => self.kind(&text),
                "amount" | "qty" => num::pretty(&text),
                _ => text,
            };
            (k.as_str(), shown)
        }).collect();
        self.t(&format!("reason.{}", r.code), &vars)
    }

    pub fn money(&self, n: Option<i64>, currency: &str) -> String {
        n.map_or_else(|| "-".into(), |n| format!("{} {currency}", num::pretty(&num::money_text(n.into(), currency))))
    }
}
