//! What reaches outside the plugin's own tables: files, texts of others, the model, exchange rates and other plugins.
use crate::{export, files, importing, letters, others, rates, reading};
use chrono::{Local, NaiveDate};
use plugin_kit::rpc::{Rpc, not_found};
use plugin_kit::serde_json::{Map, Value, from_str};
use plugin_kit::{App, Env};

pub const METHODS: &[&str] = &[
    "upload",
    "files.add",
    "files.kind",
    "files.open",
    "files.delete",
    "import.read",
    "import.check",
    "import.run",
    "export",
    "read",
    "recommend",
    "letter",
    "rates.fetch",
    "inventory.suggest",
];

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

/// The words of a key such as `error.stock_short|{"qty":"3"}` in the language of the app. Other texts stay as they are.
pub fn text(env: &Env, said: &str) -> String {
    let (key, vars) = said.split_once('|').unwrap_or((said, ""));
    let vars: Map<String, Value> = from_str(vars).unwrap_or_default();
    let vars: Vec<(&str, String)> = vars
        .iter()
        .map(|(k, v)| {
            (
                k.as_str(),
                v.as_str().map_or_else(|| v.to_string(), String::from),
            )
        })
        .collect();
    env.texts.t(&env.lang, key, &vars)
}

pub fn call(app: &App, method: &str, args: &Value) -> Rpc {
    match method {
        "import.read" | "import.check" | "import.run" => importing::call(app, method, args),
        "export" => export::run(app, args),
        "read" => reading::read(app, args),
        "recommend" => reading::recommend(app, args),
        "letter" => letters::write(app, args),
        "rates.fetch" => rates::fetch(app, args),
        "inventory.suggest" => others::suggest(app, args),
        m if METHODS.contains(&m) => files::call(app, method, args),
        _ => Err(not_found(method)),
    }
}
