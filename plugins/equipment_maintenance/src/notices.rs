//! Tells the person once about what needs them: unusual readings, what a rule made, late work and parts to order.
use crate::common::{Cx, HOUR, day_of, prefs};
use crate::{files, forecast};
use plugin_kit::rpc::{Out, Rpc, lock};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, db, now_ms};
use std::sync::{Arc, Mutex};

/// More than this at once are told as one.
const SINGLE: usize = 3;
/// When everything was looked at last.
static LOOKED: Mutex<i64> = Mutex::new(0);

/// The last connection that closes takes the write-ahead log away, and nobody else can read the storage at that moment. Each request
/// opens one of its own, so this one stays open as long as the plugin runs.
static OPEN: Mutex<Option<Connection>> = Mutex::new(None);

pub fn stopped() {
    *lock(&OPEN) = None;
}

pub fn started(app: &Arc<App>) {
    *lock(&OPEN) = app.db().inspect_err(|e| eprintln!("storage: {}", e.1)).ok();
    let app = app.clone();
    std::thread::spawn(move || {
        if let Err(e) = crate::app::ready(&app) {
            eprintln!("first start: {}", e.1);
        }
    });
}

pub fn heard(app: &App, method: &str, _: &Value) -> Rpc {
    if method == "tick" {
        let now = now_ms();
        let whole = {
            let mut last = lock(&LOOKED);
            let due = now - *last >= HOUR || day_of(now) != day_of(*last);
            if due {
                *last = now;
            }
            due
        };
        let env = app.env();
        let mut told = vec![];
        app.write(|c| {
            told = news(&Cx { c, env: &env, now }, whole)?;
            Ok(Value::Null)
        })?;
        send(app, &told);
    }
    Ok(Value::Null)
}

fn send(app: &App, told: &[(&'static str, Value)]) {
    if told.len() > SINGLE {
        app.host.notify("notice.many", json!({ "n": told.len() }));
        return;
    }
    for (key, vars) in told {
        app.host.notify(key, vars.clone());
    }
}

/// What was not told yet, and keeps that it is told now. `whole` looks at work and parts too.
pub fn news(x: &Cx, whole: bool) -> Out<Vec<(&'static str, Value)>> {
    let mut found: Vec<(String, &'static str, Value)> = vec![];
    let alerts = db::all(x.c, "SELECT a.id, f.kinds, f.high, m.name FROM alerts a JOIN alert_finds f ON f.alert_id = a.id AND f.meter_id = a.meter_id JOIN meters m ON m.id = a.meter_id WHERE a.sample = 0 AND a.status = 'review' GROUP BY a.id", [], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, bool>(2)?, r.get::<_, String>(3)?))
    })?;
    for (id, kinds, high, name) in alerts {
        let kinds: Vec<String> = plugin_kit::serde_json::from_str(&kinds).unwrap_or_default();
        let kind = kinds.first().map_or("shift", String::as_str);
        found.push((format!("alert/{id}"), "notice.alert", json!({ "text": x.t(&format!("unusual.{kind}_{}", if high { "high" } else { "low" }), &[("name", name)]) })));
    }
    for (kind, table, key) in [("request", "requests", "notice.rule_request"), ("work", "works", "notice.rule_work")] {
        for (id, number, title) in db::all(x.c, &format!("SELECT id, number, title FROM {table} WHERE rule_id IS NOT NULL AND sample = 0 AND created > ?1"), [x.now - 24 * HOUR], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?)))? {
            found.push((format!("rule/{kind}/{id}"), key, json!({ "number": number.to_string(), "title": title })));
        }
    }
    if whole {
        for (id, number, title, due) in db::all(x.c, "SELECT id, number, title, due FROM works WHERE deleted IS NULL AND sample = 0 AND status IN ('open', 'hold', 'doing') AND due < ?1", [x.now], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, i64>(3)?))
        })? {
            found.push((format!("late/{id}/{due}"), "notice.late", json!({ "number": number.to_string(), "title": title })));
        }
        let low = "SELECT p.id, p.name, p.stock < p.low FROM parts p WHERE p.deleted IS NULL AND p.sample = 0 AND p.low IS NOT NULL
            AND EXISTS (SELECT 1 FROM json_each(p.types) t JOIN names n ON n.id = t.value WHERE n.critical = 1)";
        for (id, name, short) in db::all(x.c, low, [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, bool>(2)?)))? {
            if short {
                found.push((format!("low/{id}"), "notice.low", json!({ "name": name })));
            } else {
                x.c.execute("DELETE FROM told WHERE key = ?1", [format!("low/{id}")])?;
            }
        }
        let today = x.today().to_string();
        let names: std::collections::HashMap<i64, String> = db::all(x.c, "SELECT id, name FROM parts WHERE deleted IS NULL AND sample = 0", [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
        let rows = forecast::suggest(x, &json!({}))?;
        let due: std::collections::HashSet<i64> = rows["rows"].as_array().into_iter().flatten().filter(|r| r["order_by"] == json!(today)).filter_map(|r| r["part"].as_i64()).collect();
        for (id, name) in &names {
            if due.contains(id) {
                found.push((format!("order/{id}"), "notice.order", json!({ "name": name })));
            } else {
                x.c.execute("DELETE FROM told WHERE key = ?1", [format!("order/{id}")])?;
            }
        }
        files::sweep(x)?;
    }
    let mut out = vec![];
    for (key, text, vars) in found {
        if x.c.execute("INSERT OR IGNORE INTO told (key, at) VALUES (?1, ?2)", (&key, x.now))? > 0 {
            out.push((text, vars));
        }
    }
    Ok(if prefs(x)?.notices { out } else { vec![] })
}
