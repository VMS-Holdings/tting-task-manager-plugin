//! What goes beyond the plugin's own data: the model, files of other programs, other plugins and notices.
pub mod ai;
pub mod csv;
pub mod export;
pub mod import;
mod known;
pub mod money;
pub mod others;
pub mod paste;
pub mod plain;
mod remind;
mod share;
#[cfg(test)]
pub mod tests;
pub mod when;

use crate::cx::{Cx, How};
use crate::store;
use plugin_kit::App;
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, not_found};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::Value;
use std::sync::Arc;
use std::thread;

pub const METHODS: &[&str] = &[
    "suggest.names", "import.split", "import.map", "import.map_ai", "import.check", "import.run", "export",
    "ai.paste", "paste.save", "ai.summary", "ai.ask", "ai.next", "ai.mail", "ai.values", "ai.refuse", "share.dates", "share.companies",
];

pub fn run(app: &App, method: &str, args: &Value) -> Rpc {
    match method {
        "suggest.names" => others::names(app),
        "import.split" => csv::split(args["text"].as_str().unwrap_or_default()),
        "import.map" => import::map(app, args),
        "import.map_ai" => import::map_ai(app, args),
        "import.check" => import::check(app, args),
        "import.run" => import::run(app, args),
        "export" => export::export(app, args),
        "ai.paste" => paste::paste(app, args),
        "paste.save" => paste::save(app, args),
        "ai.summary" => ai::summary(app, args),
        "ai.ask" => ai::ask(app, args),
        "ai.next" => ai::next(app, args),
        "ai.mail" => ai::mail(app, args),
        "ai.values" => ai::values(app, args),
        "ai.refuse" => ai::refuse(app, args),
        "share.dates" => share::dates(app, args),
        "share.companies" => share::companies(app, args),
        _ => Err(not_found(method)),
    }
}

/// Several changes as one. `Err` inside is an answer such as `dup`: it goes back, and nothing of the work stays.
pub fn attempt(app: &App, work: impl FnOnce(&Connection) -> Out<Result<Value, Value>>) -> Rpc {
    let mut c = app.db()?;
    let tx = c.transaction()?;
    match work(&tx)? {
        Ok(done) => {
            db::bump(&tx)?;
            tx.commit()?;
            Ok(done)
        }
        Err(refused) => Ok(refused),
    }
}

/// After every start. On a thread, because the app waits for it.
pub fn started(app: &Arc<App>) {
    let app = app.clone();
    thread::spawn(move || {
        if let Err(e) = on_time(&app, true) {
            eprintln!("after the start: {}", e.1);
        }
    });
}

/// Once a minute.
pub fn tick(app: &App) -> Rpc {
    on_time(app, false)?;
    Ok(Value::Null)
}

/// The next of what repeats, and notices.
fn on_time(app: &App, start: bool) -> Out<()> {
    store::roll(&Cx::new(app, How::Auto), &app.db()?)?;
    for (key, vars) in remind::told(app, start)? {
        app.host.notify(key, vars);
    }
    Ok(())
}
