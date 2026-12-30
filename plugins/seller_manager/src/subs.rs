//! Which paid features this person has. Every tab and every call asks here, so the answer has one place to come from.
use crate::app::App;
use crate::db;
use crate::rpc::{Out, Rpc, s, user};
use serde_json::{Value, json};

/// Each feature and the first word of the calls that belong to it.
pub const FEATURES: [(&str, &str); 3] = [("register", "reg."), ("page", "page."), ("sell", "sell.")];

fn key(id: &str) -> String {
    format!("feature.{id}")
}

/// The app has no subscriptions yet: until it does, adding a feature costs nothing and is kept on this computer.
pub fn has(app: &App, id: &str) -> Out<bool> {
    Ok(db::setting(&app.db()?, &key(id))?.as_deref() == Some("on"))
}

pub fn list(app: &App) -> Out<Vec<Value>> {
    FEATURES.iter().map(|(id, _)| Ok(json!({ "id": id, "state": if has(app, id)? { "on" } else { "off" } }))).collect()
}

/// Refuses a call that belongs to a feature this person does not have.
pub fn guard(app: &App, method: &str) -> Out<()> {
    match FEATURES.iter().find(|(_, start)| method.starts_with(start)) {
        Some((id, _)) if !has(app, id)? => Err(user("error.not_added")),
        _ => Ok(()),
    }
}

/// What was made with a feature stays when it is taken off.
pub fn set(app: &App, args: &Value) -> Rpc {
    let id = s(args, "id");
    if !FEATURES.iter().any(|(f, _)| *f == id) {
        return Err(user("error.failed"));
    }
    db::put_setting(&app.db()?, &key(&id), if args["on"] == true { "on" } else { "off" })?;
    Ok(Value::Null)
}
