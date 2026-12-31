//! What needs the app or this computer: files, papers, mails, the model and other plugins.
mod files;
mod find;
mod fonts;
mod mail;
mod model;
pub mod others;
mod papers;
mod pdf;
pub mod read;
mod rules;
mod settle;
mod sheet;
#[cfg(test)]
mod tests;
mod text;
pub mod words;

use crate::cx::{Cx, id_of, meta, put_meta};
use plugin_kit::App;
use plugin_kit::rpc::{Out, Rpc, not_found, user};
use plugin_kit::serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;

/// Whether the app has a model, as it said when the plugin was started.
pub const MODEL_THERE: &str = "model_there";
const MODELS_WAIT: Duration = Duration::from_secs(10);

/// What to tell the person about a call of the model that failed.
fn why(e: &str) -> &'static str {
    if e.contains("timed out") {
        "error.ai_slow"
    } else if e.contains("not in the app") || e.contains("not available") {
        "error.ai_off"
    } else {
        "error.ai_failed"
    }
}

pub fn call(app: &App, who: &'static str, method: &str, a: &Value) -> Rpc {
    let env = app.env();
    let with = |work: &dyn Fn(&Cx) -> Rpc| work(&Cx::new(&app.db()?, &env, who));
    match method {
        "orders.mail" => with(&|cx| mail::fixed(cx, a)),
        "orders.mail_ai" => mail::written(app, who, a),
        "file.take" => files::take(app, a),
        "file.put" => files::put(app, a),
        "file.save" => papers::save(app, who, a),
        "read.start" => read::start(app, who, a),
        "read.table" => read::table(app, who, a),
        "read.get" => with(&|cx| read::get(cx, id_of(a, "id")?)),
        "read.list" => with(&read::list),
        "read.stop" => with(&|cx| read::stop(cx, id_of(a, "id")?)),
        "read.drop" => with(&|cx| read::drop_it(cx, id_of(a, "id")?)),
        "read.save" => read::save(app, who, a),
        "inventory.items" => others::items(app, a),
        "inventory.take" => app.write(|c| {
            let cx = Cx::new(c, &env, who);
            cx.fix_currency()?;
            others::take(&cx, a)
        }),
        "people" => others::people(app, a),
        _ => Err(not_found(method)),
    }
}

/// Returns at once: the app waits for every plugin when it starts.
pub fn started(app: &Arc<App>) {
    read::remember(app);
    let app = app.clone();
    std::thread::spawn(move || {
        let told = |what: &str, done: Out<()>| {
            if let Err(e) = done {
                eprintln!("{what}: {}", e.1);
            }
        };
        told("old readings", read::give_up_old(&app));
        told("models", models(&app));
        told("inventory", others::refresh(&app));
    });
}

fn models(app: &App) -> Out<()> {
    let there = match app.host.ask("host.models", json!({}), MODELS_WAIT) {
        Ok(list) => list.as_array().is_none_or(|l| !l.is_empty()),
        Err(e) => {
            eprintln!("models: {e}");
            return Ok(());
        }
    };
    if meta(&app.db()?, MODEL_THERE)? != json!(there) {
        app.write(|c| {
            put_meta(c, MODEL_THERE, &json!(there))?;
            plugin_kit::db::bump(c).map_err(|_| user("error.storage"))?;
            Ok(Value::Null)
        })?;
    }
    Ok(())
}
