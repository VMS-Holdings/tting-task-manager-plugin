//! What lives as long as the process, and what one call works with.
use crate::jobs::Jobs;
use crate::view::Scenes;
use plugin_kit::rpc::{Fault, lock, user};
use plugin_kit::serde_json::{self, Value};
use plugin_kit::{App, Env};
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, Weak};
use std::time::Instant;

#[derive(Default)]
pub struct State {
    me: Mutex<Weak<App>>,
    pub jobs: Jobs,
    pub scenes: Scenes,
    /// The next part of each upload, and when the last one came.
    pub uploads: Mutex<HashMap<String, (usize, Instant)>>,
    /// The last call found no model.
    pub no_model: AtomicBool,
}

impl State {
    /// None outside the app, where nothing runs after an answer.
    pub fn me(&self) -> Option<Arc<App>> {
        lock(&self.me).upgrade()
    }
    pub fn know(&self, app: &Arc<App>) {
        *lock(&self.me) = Arc::downgrade(app);
    }
}

pub struct Cx {
    pub state: Arc<State>,
    pub env: Env,
}

impl Cx {
    pub fn new(app: &App, state: &Arc<State>) -> Cx {
        Cx { state: state.clone(), env: app.env() }
    }
    /// In the person's language.
    pub fn t(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.env.texts.t(&self.env.lang, key, vars)
    }
}

/// An argument that has to be there and have its shape.
pub fn arg<T: serde::de::DeserializeOwned>(args: &Value, key: &str) -> Result<T, Fault> {
    serde_json::from_value(args[key].clone()).map_err(|_| user("error.bad_value"))
}

pub fn id(args: &Value, key: &str) -> Result<i64, Fault> {
    args[key].as_i64().ok_or_else(|| user("error.bad_value"))
}

pub fn ids(args: &Value, key: &str) -> Vec<i64> {
    let mut all: Vec<i64> = args[key].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
    let mut seen = std::collections::HashSet::new();
    all.retain(|id| seen.insert(*id));
    all
}
