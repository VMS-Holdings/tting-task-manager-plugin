//! What other plugins already hold: the stock of the inventory plugin and the names of the staff. It is shown and offered, and saved
//! only when the person takes it.
use crate::app::run;
use crate::cx::{Cx, meta, put_meta};
use crate::dates;
use plugin_kit::db::{self, bump};
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::params;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, now_ms};

struct Source {
    plugin: &'static str,
    method: &'static str,
    list: &'static str,
    /// What is kept of each row.
    fields: &'static [&'static str],
}
const STOCK: Source = Source { plugin: "inventory", method: "inventory_on_day", list: "items", fields: &["id", "name", "detail", "sku", "stock", "price"] };
const STAFF: Source = Source { plugin: "hr_records", method: "hr_records_own_staff", list: "people", fields: &["name", "joined", "left"] };
/// What the app refuses with when the plugin cannot be asked at all, and what a process without an app says. One that was only stopped
/// and one that was removed are both "not running": then the last answer stands in for a while.
const NOT_THERE: [&str; 5] = ["is not installed", "requires.plugins", "is not in range", "does not provide", "not in the app"];
const KEEP_MS: i64 = 30 * 24 * 60 * 60 * 1000;
/// How often the stock is asked for while nobody looks.
const EVERY_MS: i64 = 6 * 60 * 60 * 1000;
const TRIED: &str = "others:tried";

/// An id as text. Plugins give theirs as numbers or as words.
fn key(id: &Value) -> String {
    id.as_str().map_or_else(|| id.to_string(), String::from)
}

fn kept(plugin: &str) -> String {
    format!("others:{plugin}")
}

/// The answer with the day it is from: the last one when none came in time. None when the plugin is not there.
fn asked(app: &App, source: &Source, args: Value) -> Out<Option<(Value, String)>> {
    let Source { plugin, method, list, fields } = *source;
    let slim = |r: &Value| fields.iter().map(|f| (f.to_string(), r[*f].clone())).collect::<Value>();
    let answer = app.host.plugin(plugin, method, args).and_then(|v| v["result"][list].as_array().map(|rows| rows.iter().map(slim).collect::<Value>()).ok_or_else(|| format!("{method} gave no {list}")));
    let today = dates::text(dates::today());
    let keep = |v: &Value| app.write(|c| put_meta(c, &kept(plugin), v).map(|()| Value::Null));
    match answer {
        Ok(rows) => {
            keep(&json!({ "at": now_ms(), "day": today, "rows": rows }))?;
            Ok(Some((rows, today)))
        }
        Err(e) if NOT_THERE.iter().any(|w| e.contains(w)) => {
            if !meta(&app.db()?, &kept(plugin))?.is_null() {
                keep(&Value::Null)?;
            }
            Ok(None)
        }
        Err(e) => {
            eprintln!("{plugin} not read: {e}");
            let v = meta(&app.db()?, &kept(plugin))?;
            Ok(v["at"].as_i64().filter(|at| now_ms() - at < KEEP_MS).map(|_| (v["rows"].clone(), s(&v, "day"))))
        }
    }
}

/// Whether the inventory plugin answered lately. Without it nothing of it is shown.
pub fn there(cx: &Cx) -> Out<bool> {
    Ok(meta(cx.c, &kept(STOCK.plugin))?["at"].as_i64().is_some_and(|at| now_ms() - at < KEEP_MS))
}

/// A number of the other plugin in whole steps of 1/`one`. None for what does not fit.
fn steps(v: &Value, one: f64) -> Option<i64> {
    v.as_f64().map(|n| (n * one).round()).filter(|n| n.abs() <= crate::calc::MOST as f64).map(|n| n as i64)
}

/// Asks for the stock of today and writes it beside the items that are linked.
fn stock(app: &App) -> Out<Option<(Value, String)>> {
    let found = asked(app, &STOCK, json!({ "day": dates::text(dates::today()) }))?;
    app.write(|c| {
        put_meta(c, TRIED, &json!(now_ms()))?;
        let mut changed = 0;
        if let Some((rows, day)) = &found {
            for r in rows.as_array().into_iter().flatten() {
                changed += c.execute("UPDATE items SET other_stock = ?2, other_day = ?3 WHERE other_id = ?1 AND (other_stock IS NOT ?2 OR other_day <> ?3)", params![key(&r["id"]), steps(&r["stock"], 1e3), day])?;
            }
        }
        if changed > 0 {
            bump(c)?;
        }
        Ok(Value::Null)
    })?;
    Ok(found)
}

pub fn refresh(app: &App) -> Out<()> {
    stock(app).map(drop)
}

pub fn refresh_sometimes(app: &App) -> Out<()> {
    let tried = meta(&app.db()?, TRIED)?.as_i64().unwrap_or(0);
    if now_ms() - tried > EVERY_MS { refresh(app) } else { Ok(()) }
}

fn name_of(r: &Value) -> String {
    [s(r, "name"), s(r, "detail")].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ").chars().take(120).collect()
}

/// `inventory.items`: what is there, with the item it was taken over as.
pub fn items(app: &App, _: &Value) -> Rpc {
    let Some((rows, day)) = stock(app)? else { return Ok(json!({ "there": false, "day": dates::text(dates::today()), "items": [] })) };
    let c = app.db()?;
    let taken = db::all(&c, "SELECT other_id, id FROM items WHERE other_id IS NOT NULL", [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
    let items: Vec<Value> = rows.as_array().into_iter().flatten().filter(|r| !name_of(r).is_empty()).map(|r| {
        let id = key(&r["id"]);
        let item = taken.iter().find(|(other, _)| *other == id).map(|(_, item)| item);
        json!({ "other_id": id, "name": r["name"], "detail": r["detail"], "sku": r["sku"], "stock": steps(&r["stock"], 1e3), "price": steps(&r["price"], 1e4), "item_id": item })
    }).collect();
    Ok(json!({ "there": true, "day": day, "items": items }))
}

/// `inventory.take`: the chosen rows of the last answer become items. One that has the code or the name of an item is linked to it.
pub fn take(cx: &Cx, a: &Value) -> Rpc {
    let chosen = a["rows"].as_array().filter(|r| !r.is_empty() && r.len() <= 300).ok_or_else(|| user("error.nothing_chosen"))?;
    let last = meta(cx.c, &kept(STOCK.plugin))?;
    let mut n = 0;
    for want in chosen {
        let other = key(&want["other_id"]);
        let row = last["rows"].as_array().into_iter().flatten().find(|r| key(&r["id"]) == other).ok_or_else(|| user("error.gone"))?;
        if db::count(cx.c, "SELECT count(*) FROM items WHERE other_id = ?1", [&other])? > 0 {
            continue;
        }
        let code: String = s(row, "sku").chars().take(60).collect();
        let name = name_of(row);
        let same = db::one(cx.c, "SELECT id FROM items WHERE sample = 0 AND other_id IS NULL AND ((code <> '' AND code = ?1) OR name = ?2 COLLATE NOCASE) ORDER BY code = ?1 DESC LIMIT 1", params![code, name], |r| r.get::<_, i64>(0))?;
        let id = match same {
            Some(id) => id,
            None => {
                let used = db::count(cx.c, "SELECT count(*) FROM items WHERE code <> '' AND code = ?1", [&code])? > 0;
                let mut item = json!({ "name": name, "code": if used { "" } else { &code } });
                if let Some(cost) = steps(&row["price"], 1e4).filter(|_| want["with_price"] == true) {
                    item["cost"] = json!(cost);
                }
                run(cx, "items.save", &item)?["item"]["id"].as_i64().ok_or_else(|| user("error.failed"))?
            }
        };
        cx.c.execute("UPDATE items SET other_id = ?2, other_stock = ?3, other_day = ?4 WHERE id = ?1", params![id, other, steps(&row["stock"], 1e3), s(&last, "day")])?;
        n += 1;
    }
    bump(cx.c)?;
    Ok(json!({ "n": n }))
}

/// `people`: who works there today, and the names that were written before.
pub fn people(app: &App, _: &Value) -> Rpc {
    let today = dates::text(dates::today());
    let mut names: Vec<String> = vec![];
    let mut add = |name: String| if !name.is_empty() && !names.contains(&name) { names.push(name) };
    if let Some((rows, _)) = asked(app, &STAFF, json!({}))? {
        let here = |p: &&Value| p["joined"].as_str().is_none_or(|d| d <= today.as_str()) && p["left"].as_str().is_none_or(|d| d >= today.as_str());
        rows.as_array().into_iter().flatten().filter(here).for_each(|p| add(s(p, "name")));
    }
    let used = "SELECT me FROM (SELECT buyer AS me FROM orders UNION SELECT approved_by FROM orders) WHERE me <> '' ORDER BY me LIMIT 200";
    let c = app.db()?;
    let env = app.env();
    add(Cx::new(&c, &env, "me").own()?.me);
    db::all(&c, used, [], |r| r.get::<_, String>(0))?.into_iter().for_each(add);
    Ok(json!({ "names": names }))
}
