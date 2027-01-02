//! What every call works with: the storage in one transaction, who asks, and what day it is.
use crate::{calc, dates};
use chrono::NaiveDate;
use plugin_kit::rpc::{Out, user};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{Env, db, now_ms};

pub const CURRENCIES: [&str; 21] = ["KRW", "USD", "EUR", "JPY", "CNY", "BRL", "GBP", "MXN", "CAD", "AUD", "CHF", "HKD", "SGD", "TWD", "INR", "VND", "CLP", "COP", "ARS", "PEN", "THB"];

#[derive(Clone, Copy)]
pub struct Cx<'a> {
    pub c: &'a Connection,
    pub env: &'a Env,
    /// `me` from the screen, `ai` from a tool, `auto` from the plugin itself.
    pub who: &'static str,
    pub today: NaiveDate,
}

/// The settings of the plugin's own window.
#[derive(Clone, Debug, PartialEq)]
pub struct Own {
    pub company: String,
    pub address: String,
    pub phone: String,
    pub tax_id: String,
    pub ship_to: String,
    /// The person's name. Empty: nothing is "mine".
    pub me: String,
    pub currency: String,
    pub tax: i64,
    /// From this amount on, with tax, an order needs an approval.
    pub approve_from: Option<i64>,
    pub lock: bool,
    pub notify: bool,
}

pub fn meta(c: &Connection, key: &str) -> Out<Value> {
    let v: Option<String> = db::one(c, "SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))?;
    Ok(v.and_then(|t| plugin_kit::serde_json::from_str(&t).ok()).unwrap_or(Value::Null))
}

pub fn put_meta(c: &Connection, key: &str, value: &Value) -> Out<()> {
    c.execute("INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value", params![key, value.to_string()])?;
    Ok(())
}

impl<'a> Cx<'a> {
    pub fn new(c: &'a Connection, env: &'a Env, who: &'static str) -> Self {
        Cx { c, env, who, today: dates::today() }
    }

    pub fn day(&self) -> String {
        dates::text(self.today)
    }

    pub fn own(&self) -> Out<Own> {
        let kept = meta(self.c, "settings")?;
        let text = |k: &str| kept[k].as_str().unwrap_or_default().to_string();
        let (currency, tax) = match self.env.lang.as_str() {
            "ko" => ("KRW", 1_000),
            "ja" => ("JPY", 1_000),
            "zh-Hans" => ("CNY", 0),
            "es" | "fr" => ("EUR", 0),
            "pt-BR" => ("BRL", 0),
            _ => ("USD", 0),
        };
        Ok(Own {
            company: text("company"),
            address: text("address"),
            phone: text("phone"),
            tax_id: text("tax_id"),
            ship_to: text("ship_to"),
            me: text("me"),
            currency: kept["currency"].as_str().unwrap_or(currency).to_string(),
            tax: kept["tax"].as_i64().unwrap_or(tax),
            approve_from: kept["approve_from"].as_i64(),
            lock: kept["lock"].as_bool().unwrap_or(false),
            notify: kept["notify"].as_bool().unwrap_or(true),
        })
    }

    /// Changes one of the settings. It is checked before.
    pub fn put_own(&self, key: &str, value: &Value) -> Out<()> {
        let mut kept: Map<String, Value> = meta(self.c, "settings")?.as_object().cloned().unwrap_or_default();
        kept.insert(key.into(), value.clone());
        put_meta(self.c, "settings", &Value::Object(kept))
    }

    /// The currency follows the language only until the first amount is written.
    pub fn fix_currency(&self) -> Out<()> {
        if meta(self.c, "settings")?["currency"].is_null() {
            let own = self.own()?;
            self.put_own("currency", &json!(own.currency))?;
            self.put_own("tax", &json!(own.tax))?;
        }
        Ok(())
    }

    pub fn digits(&self) -> Out<u32> {
        Ok(calc::digits(&self.own()?.currency))
    }

    /// The next number of a kind. A number that was given is never given again.
    pub fn next(&self, kind: &str) -> Out<i64> {
        let key = format!("last:{kind}");
        let n = meta(self.c, &key)?.as_i64().unwrap_or(0) + 1;
        put_meta(self.c, &key, &json!(n))?;
        Ok(n)
    }

    /// `doc` is order, receipt or bill. `was` and `now` are raw values: the screen writes them by the name of the field.
    #[expect(clippy::too_many_arguments)]
    pub fn log(&self, doc: &str, id: i64, kind: &str, field: &str, was: &str, now: &str, body: &str) -> Out<()> {
        self.c.execute(
            "INSERT INTO history (doc, doc_id, at, who, kind, field, was, now, body) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![doc, id, now_ms(), self.who, kind, field, was, now, body],
        )?;
        Ok(())
    }

    /// The newest first.
    pub fn history(&self, doc: &str, id: i64) -> Out<Value> {
        let rows = db::all(self.c, "SELECT id, at, who, kind, field, was, now, body FROM history WHERE doc = ?1 AND doc_id = ?2 ORDER BY id DESC LIMIT 200", params![doc, id], |r| {
            Ok(json!({ "id": r.get::<_, i64>(0)?, "at": r.get::<_, i64>(1)?, "who": r.get::<_, String>(2)?, "kind": r.get::<_, String>(3)?, "field": r.get::<_, String>(4)?,
                "was": r.get::<_, String>(5)?, "now": r.get::<_, String>(6)?, "body": r.get::<_, String>(7)? }))
        })?;
        Ok(json!(rows))
    }
}

pub fn id_of(a: &Value, key: &str) -> Out<i64> {
    a[key].as_i64().filter(|n| *n > 0).ok_or_else(|| user("error.gone"))
}

/// 1 to `most` ids, each once, in the order they were given.
pub fn ids_of(a: &Value, key: &str, most: usize) -> Out<Vec<i64>> {
    let mut ids: Vec<i64> = vec![];
    for id in a[key].as_array().into_iter().flatten().filter_map(Value::as_i64) {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    if ids.is_empty() || ids.len() > most { Err(user("error.nothing_chosen")) } else { Ok(ids) }
}

/// A line of text without the space around it, no longer than `most`.
pub fn text_of(v: &Value, most: usize) -> Out<String> {
    let t = v.as_str().unwrap_or_default().trim().to_string();
    if t.chars().count() > most { Err(user("error.text_long")) } else { Ok(t) }
}

/// A whole number within a range.
pub fn number_of(v: &Value, least: i64, most: i64) -> Out<i64> {
    v.as_i64().filter(|n| (least..=most).contains(n)).ok_or_else(|| user("error.number"))
}
