//! What the fields are called, in the language of the screen or of a mail.
use crate::model::{self, Kind};
use plugin_kit::Env;

/// `key` is one of `model::FIELDS` or `fuel.<name>.<part>`.
pub fn label(env: &Env, lang: &str, kind: Kind, key: &str) -> String {
    let t = |k: &str| env.texts.t(lang, k, &[]);
    if let Some((name, part)) = model::fuel_of(key) {
        let part = match part.split_once('_') {
            Some((when, by)) => format!("{} {}", t(&format!("fuel.{when}")), t(&format!("fuel.{by}"))),
            None => t(&format!("fuel.{part}")),
        };
        return env.texts.t(lang, "fuel.named", &[("fuel", name.to_string()), ("part", part)]);
    }
    match key {
        "port" | "dist" | "revs" => t(&format!("f.{key}_{}", kind.key())),
        _ => t(&format!("f.{key}")),
    }
}
