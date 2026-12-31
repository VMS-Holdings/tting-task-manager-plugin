//! What every piece of work is given: the storage, the person's texts and settings, the time, and who asks.
use crate::val::text;
use plugin_kit::rpc::{Fault, Out, Rpc, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{Env, db, now_ms};

/// Who changes something. Each takes back only what it did itself.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum By {
    Screen,
    Tool,
}

pub struct Ctx<'a> {
    pub c: &'a Connection,
    pub env: &'a Env,
    pub now: i64,
    pub by: By,
}

/// Our own settings, all under one key beside those of the kit.
const OWN: &str = "own";
pub const LAYTIME: &str = "laytime_there";

impl<'a> Ctx<'a> {
    pub fn new(c: &'a Connection, env: &'a Env, by: By) -> Self {
        Ctx { c, env, now: now_ms(), by }
    }

    pub fn t(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.env.texts.t(&self.env.lang, key, vars)
    }

    pub fn settings(&self) -> Out<Value> {
        let mut s = json!({ "digits": 2, "currency": "USD", "alert": 10000, "fuels": ["VLSFO", "HSFO", "ULSFO", "MGO", "LNG"], "tolls": {}, "company": "", "logo": null, "approvers": [], "compare": null, "laytime_at": null });
        let kept = db::setting(self.c, OWN)?;
        kept.as_object().into_iter().flatten().for_each(|(k, v)| s[k] = v.clone());
        s["laytime_at"] = db::setting(self.c, "laytime_at")?;
        Ok(s)
    }

    /// Whether the plugin that works out laytime answered when it was last asked.
    pub fn laytime(&self) -> Out<bool> {
        Ok(db::setting(self.c, LAYTIME)? == true)
    }

    pub fn put(&self, key: &str, value: Value) -> Out<()> {
        let mut kept = db::setting(self.c, OWN)?;
        if !kept.is_object() {
            kept = json!({});
        }
        kept[key] = value;
        db::put_setting(self.c, OWN, &kept)?;
        Ok(())
    }

    pub fn set(&self, a: &Value) -> Rpc {
        let (key, v) = (text(&a["key"]), &a["value"]);
        let bad = |k: &str| -> Fault { user(k) };
        let words = |most: usize| -> Out<Value> {
            let all: Vec<String> = v.as_array().ok_or_else(|| bad("bad.path"))?.iter().map(|t| text(t).trim().chars().take(40).collect::<String>()).filter(|t| !t.is_empty()).collect();
            if all.len() > most { Err(bad("error.too_many")) } else { Ok(json!(all)) }
        };
        let value = match key {
            "digits" => json!(v.as_i64().filter(|d| (0..=4).contains(d)).ok_or_else(|| bad("bad.range"))?),
            "alert" => json!(v.as_f64().or(v.is_null().then_some(0.0)).filter(|x| *x >= 0.0).ok_or_else(|| bad("bad.number"))?),
            "currency" => json!(crate::shape::currency(text(v)).map_err(|_| bad("bad.range"))?),
            "fuels" => words(12)?,
            "approvers" => words(4)?,
            "company" => json!(text(v).trim().chars().take(80).collect::<String>()),
            "logo" if v.is_null() => Value::Null,
            "logo" => {
                let t = text(v);
                if !t.starts_with("data:image/png;base64,") && !t.starts_with("data:image/jpeg;base64,") {
                    return Err(bad("error.file_kind"));
                }
                if t.len() > 1_500_000 {
                    return Err(bad("error.too_big"));
                }
                v.clone()
            }
            "tolls" if v.is_object() => v.clone(),
            _ => return Err(bad("bad.path")),
        };
        self.put(key, value)?;
        db::bump(self.c)?;
        Ok(json!({ "settings": self.settings()? }))
    }
}
