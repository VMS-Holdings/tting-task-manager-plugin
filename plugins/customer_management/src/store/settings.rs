//! What the person chose for the whole plugin, and the names a record can belong to.
use super::text::filled;
use super::{Res, Work, bad, check, int};
use crate::cx::{Cx, iso, month_end, months_on};
use crate::fields::CURRENCY;
use chrono::Duration;
use plugin_kit::db::{self, put_setting, setting};
use plugin_kit::rpc::Out;
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{self, Value, json};

const CLOSE_RULES: &[&str] = &["month_end", "next_month_end", "days", "none"];

pub fn decimals(currency: &str) -> u32 {
    CURRENCY.iter().find(|c| c.0 == currency).map_or(0, |c| c.1)
}

/// The one chosen, else the one that goes with the language.
pub fn currency(cx: &Cx, c: &Connection) -> String {
    let own = match cx.env.lang.as_str() {
        "ko" => "KRW",
        "ja" => "JPY",
        "zh-Hans" => "CNY",
        "es" | "fr" => "EUR",
        "pt-BR" => "BRL",
        _ => "USD",
    };
    setting(c, "currency").ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_else(|| own.into())
}

pub fn me(c: &Connection) -> Out<Value> {
    Ok(setting(c, "me")?)
}

pub fn auto_link(c: &Connection) -> Out<bool> {
    Ok(setting(c, "auto_link")? != Value::Bool(false))
}

fn close_rule(c: &Connection) -> Out<Value> {
    let v = setting(c, "close_rule")?;
    Ok(if v.is_object() { v } else { json!({ "how": "month_end", "days": 30 }) })
}

/// The planned closing day of a new deal, by the setting.
pub fn default_close(cx: &Cx, c: &Connection) -> Out<Option<String>> {
    let rule = close_rule(c)?;
    let today = cx.today();
    let day = match rule["how"].as_str() {
        Some("none") => return Ok(None),
        Some("next_month_end") => month_end(months_on(month_end(today), 1)),
        Some("days") => today + Duration::days(int(&rule["days"]).unwrap_or(30)),
        _ => month_end(today),
    };
    Ok(Some(iso(day)))
}

pub fn json(cx: &Cx, c: &Connection) -> Out<Value> {
    Ok(json!({ "me": me(c)?, "currency": currency(cx, c), "close_rule": close_rule(c)?, "auto_link": auto_link(c)? }))
}

pub fn save(w: &Work, a: &Value) -> Res<Value> {
    if let Some(v) = a.get("me") {
        let name = name_of(v, "me")?;
        if let Some(name) = &name {
            remember(w, name)?;
        }
        put_setting(w.c, "me", &json!(name))?;
    }
    if let Some(v) = a.get("currency") {
        let Some(new) = v.as_str().filter(|v| CURRENCY.iter().any(|c| c.0 == *v)) else { return bad("currency", "bad.choice") };
        change_currency(w, new)?;
    }
    if let Some(v) = a.get("close_rule") {
        let Some(how) = v["how"].as_str().filter(|h| CLOSE_RULES.contains(h)) else { return bad("close_rule", "bad.choice") };
        let days = if v["days"].is_null() { 30 } else { int(&v["days"]).unwrap_or(-1) };
        if !(0..=3650).contains(&days) {
            return bad("close_rule", "bad.number");
        }
        put_setting(w.c, "close_rule", &json!({ "how": how, "days": days }))?;
    }
    if let Some(on) = a["auto_link"].as_bool() {
        put_setting(w.c, "auto_link", &json!(on))?;
    }
    Ok(json!({ "settings": json(w.cx, w.c)? }))
}

/// The number a person sees stays, so the stored smallest units change with the decimals.
fn change_currency(w: &Work, new: &str) -> Res<()> {
    let shift = decimals(new) as i32 - decimals(&currency(w.cx, w.c)) as i32;
    put_setting(w.c, "currency", &json!(new))?;
    if shift == 0 {
        return Ok(());
    }
    let moved =
        |n: i64| if shift > 0 { n.saturating_mul(10_i64.pow(shift as u32)) } else { (n + 10_i64.pow(-shift as u32) / 2) / 10_i64.pow(-shift as u32) };
    for (table, key, cols) in [("records", "id", ["amount", "revenue"]), ("history", "id", ["old", "new"])] {
        for col in cols {
            let only = if table == "history" { "AND field IN ('amount', 'revenue') AND" } else { "AND" };
            let sql = format!("SELECT {key}, CAST({col} AS INTEGER) FROM {table} WHERE {col} IS NOT NULL {only} {col} <> 'null'");
            for (id, n) in db::all(w.c, &sql, [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
                w.c.prepare_cached(&format!("UPDATE {table} SET {col} = ?2 WHERE id = ?1"))?.execute((id, moved(n)))?;
            }
        }
    }
    for (id, data) in db::all(w.c, "SELECT id, data FROM views", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
        let mut v: Value = serde_json::from_str(&data).unwrap_or_default();
        let any = v["filter"]["any"].as_array().cloned().unwrap_or_default();
        let shifted = |group: &Value| Value::Array(group.as_array().into_iter().flatten().map(|cond| shift_condition(cond, &moved)).collect());
        v["filter"] = json!({ "quick": shifted(&v["filter"]["quick"]), "any": any.iter().map(shifted).collect::<Vec<_>>() });
        w.c.execute("UPDATE views SET data = ?2 WHERE id = ?1", (id, v.to_string()))?;
    }
    // What they hold is in the old unit.
    w.c.execute("DELETE FROM undos", [])?;
    Ok(())
}

fn shift_condition(cond: &Value, moved: &impl Fn(i64) -> i64) -> Value {
    let mut cond = cond.clone();
    if !["amount", "revenue", "weighted"].contains(&cond["key"].as_str().unwrap_or_default()) {
        return cond;
    }
    match &mut cond["value"] {
        Value::Object(ends) => ends.values_mut().for_each(|v| *v = int(v).map_or(Value::Null, |n| json!(moved(n)))),
        v => *v = int(v).map_or(Value::Null, |n| json!(moved(n))),
    }
    cond
}

fn name_of(v: &Value, field: &str) -> Res<Option<String>> {
    match filled(v.as_str().unwrap_or_default()).map(|s| check::owner(&s)).transpose() {
        Ok(name) => Ok(name),
        Err(e) => bad(field, e),
    }
}

pub fn remember(w: &Work, name: &str) -> Out<()> {
    w.c.prepare_cached("INSERT OR IGNORE INTO owners (name) VALUES (?1)")?.execute([name])?;
    Ok(())
}

pub fn owners(c: &Connection) -> Out<Value> {
    Ok(db::all(c, "SELECT name, plugin FROM owners ORDER BY name", [], |r| {
        Ok(json!({ "name": r.get::<_, String>(0)?, "plugin": r.get::<_, Option<String>>(1)? }))
    })?
    .into())
}

pub fn owner_add(w: &Work, a: &Value) -> Res<Value> {
    let Some(name) = name_of(&a["name"], "name")? else { return bad("name", "bad.empty") };
    let from = |k: &str| a[k].as_str().map(String::from).or_else(|| int(&a[k]).map(|n| n.to_string())).filter(|s| s.len() <= 200);
    w.c.execute(
        "INSERT INTO owners (name, plugin, row_id) VALUES (?1, ?2, ?3) ON CONFLICT (name) DO UPDATE SET plugin = coalesce(excluded.plugin, plugin), row_id = coalesce(excluded.row_id, row_id)",
        (name, from("plugin"), from("row")),
    )?;
    Ok(json!({ "owners": owners(w.c)? }))
}

pub fn owner_remove(w: &Work, a: &Value) -> Res<Value> {
    w.c.execute("DELETE FROM owners WHERE name = ?1", [a["name"].as_str().unwrap_or_default()])?;
    Ok(json!({ "owners": owners(w.c)? }))
}
