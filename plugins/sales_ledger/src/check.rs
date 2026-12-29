//! What keeps a wrong value out: collected per field and given back instead of saving.
use crate::rpc::Rpc;
use serde_json::{Map, Value, json};

#[derive(Default)]
pub struct Wrong(Map<String, Value>);

impl Wrong {
    /// The first thing wrong with a field stays.
    pub fn add(&mut self, field: impl Into<String>, key: &str, vars: Value) {
        self.0.entry(field.into()).or_insert_with(|| json!({ "key": key, "vars": vars }));
    }

    pub fn say(&mut self, field: impl Into<String>, key: &str) {
        self.add(field, key, json!({}));
    }

    pub fn long(&mut self, field: impl Into<String>, text: &str, most: usize) {
        if text.chars().count() > most {
            self.add(field, "bad.too_long", json!({ "n": most }));
        }
    }

    pub fn none(&self) -> bool {
        self.0.is_empty()
    }

    pub fn out(self) -> Rpc {
        Ok(json!({ "wrong": self.0 }))
    }
}

/// A whole number, also when it came as `1000.0`.
pub fn int(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_f64().filter(|f| f.fract() == 0.0 && f.abs() < 9e15).map(|f| f as i64))
}

pub fn ids(args: &Value) -> Vec<i64> {
    let mut out: Vec<i64> = vec![];
    for id in args["ids"].as_array().into_iter().flatten().filter_map(int) {
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

/// `given` laid over `base`: a field left out keeps its value.
pub fn over(mut base: Value, given: &Value) -> Value {
    if let (Some(b), Some(g)) = (base.as_object_mut(), given.as_object()) {
        g.iter().for_each(|(k, v)| {
            b.insert(k.clone(), v.clone());
        });
    }
    base
}
