//! What other plugins give and get. Names and items that came are only offered: they are saved when the person takes them.
use crate::app;
use crate::common::{Cx, DAY, HOUR, QTY, day, day_of, id, local, moment, plus, prefs, start_of};
use chrono::Datelike;
use plugin_kit::rpc::{Out, Rpc, s};
use plugin_kit::tools::tell;
use plugin_kit::rusqlite::params;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, db, now_ms};
use std::collections::HashSet;

const STAFF: (&str, &str) = ("hr_records", "hr_records_own_staff");
const STOCK: (&str, &str) = ("inventory", "inventory_on_day");
/// The words the app refuses with when the plugin cannot be asked at all, and what a process without an app says. A plugin that was
/// only stopped and one that was removed are both "not running" to the app: then the last answer stands in for a while.
const NOT_THERE: [&str; 5] = ["is not installed", "requires.plugins", "is not in range", "does not provide", "not in the app"];
const KEEP: i64 = 30 * DAY;
const DATES: usize = 500;

/// An id as text. Plugins give theirs as numbers or as words.
fn key(id: &Value) -> String {
    id.as_str().map_or_else(|| id.to_string(), String::from)
}

/// The answer, or the last one with its date when none came in time. None when the plugin is not there.
fn asked(app: &App, (plugin, method): (&str, &str), list: &str, args: Value) -> Out<Option<(Value, i64, bool)>> {
    let key = format!("others.{plugin}");
    // A tool answers with the data in `result`, a call from before that with the data alone.
    let bare = |mut v: Value| if v["result"].is_object() { v["result"].take() } else { v };
    let answer = app.host.plugin(plugin, method, args).map(bare).and_then(|v| if v[list].is_array() { Ok(v) } else { Err(format!("{method} gave no {list}")) });
    match answer {
        Ok(v) => {
            let now = now_ms();
            db::put_setting(&app.db()?, &key, &json!({ "at": now, "data": v }))?;
            Ok(Some((v, now, true)))
        }
        Err(e) if NOT_THERE.iter().any(|w| e.contains(w)) => {
            db::put_setting(&app.db()?, &key, &Value::Null)?;
            Ok(None)
        }
        Err(e) => {
            eprintln!("{plugin} not read: {e}");
            let kept = db::setting(&app.db()?, &key)?;
            Ok(kept["at"].as_i64().filter(|at| now_ms() - at < KEEP).map(|at| (kept["data"].clone(), at, false)))
        }
    }
}

fn taken(app: &App, table: &str, plugin: &str) -> Out<HashSet<String>> {
    Ok(db::all(&app.db()?, &format!("SELECT origin_id FROM {table} WHERE origin = ?1"), [plugin], |r| r.get(0))?.into_iter().collect())
}

/// People who work there today and were not taken yet.
pub fn staff(app: &App, _: &Value) -> Rpc {
    let Some((v, at, fresh)) = asked(app, STAFF, "people", json!({}))? else { return Ok(json!({ "off": true })) };
    let today = day_of(now_ms());
    let had = taken(app, "names", STAFF.0)?;
    let here = |p: &&Value| day(&p["joined"]).is_none_or(|d| d <= today) && day(&p["left"]).is_none_or(|d| d >= today);
    let people: Vec<Value> = v["people"].as_array().into_iter().flatten().filter(here).filter(|p| !had.contains(&key(&p["id"]))).filter(|p| !s(p, "name").is_empty()).map(|p| json!({ "id": p["id"], "name": p["name"], "dept": p["dept"] })).collect();
    Ok(json!({ "people": people, "at": at, "fresh": fresh }))
}

pub fn stock(app: &App, _: &Value) -> Rpc {
    let Some((v, at, fresh)) = asked(app, STOCK, "items", json!({ "day": day_of(now_ms()).to_string() }))? else { return Ok(json!({ "off": true })) };
    let had = taken(app, "parts", STOCK.0)?;
    let items: Vec<Value> = v["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|i| !s(i, "name").is_empty() && !had.contains(&key(&i["id"])))
        .map(|i| json!({ "id": i["id"], "name": i["name"], "detail": i["detail"], "sku": i["sku"], "stock": i["stock"], "price": i["price"] }))
        .collect();
    Ok(json!({ "items": items, "at": at, "fresh": fresh }))
}

/// The rows the person chose, from the answer that was shown.
fn chosen(app: &App, plugin: &str, list: &str, a: &Value) -> Out<Vec<Value>> {
    let kept = db::setting(&app.db()?, &format!("others.{plugin}"))?;
    let wanted: HashSet<String> = a["ids"].as_array().into_iter().flatten().map(key).collect();
    Ok(kept["data"][list].as_array().into_iter().flatten().filter(|r| wanted.contains(&key(&r["id"]))).cloned().collect())
}

pub fn take_staff(app: &App, a: &Value) -> Rpc {
    let rows = chosen(app, STAFF.0, "people", a)?;
    let had = taken(app, "names", STAFF.0)?;
    app.write(|c| {
        let mut out = vec![];
        for p in rows.iter().filter(|p| !had.contains(&key(&p["id"]))) {
            let (name, theirs) = (s(p, "name"), key(&p["id"]));
            // Someone written in by hand before is the same person.
            let same = db::one(c, "SELECT id FROM names WHERE list = 'people' AND team = 0 AND origin IS NULL AND name = ?1 COLLATE NOCASE", [&name], |r| r.get::<_, i64>(0))?;
            let id = if let Some(id) = same {
                c.execute("UPDATE names SET origin = ?1, origin_id = ?2, sample = 0 WHERE id = ?3", params![STAFF.0, theirs, id])?;
                id
            } else {
                c.execute("INSERT INTO names (list, name, origin, origin_id) VALUES ('people', ?1, ?2, ?3)", params![name, STAFF.0, theirs])?;
                c.last_insert_rowid()
            };
            out.push(id);
        }
        db::bump(c)?;
        Ok(json!({ "ids": out }))
    })
}

pub fn take_stock(app: &App, a: &Value) -> Rpc {
    let rows = chosen(app, STOCK.0, "items", a)?;
    let had = taken(app, "parts", STOCK.0)?;
    let env = app.env();
    app.write(|c| {
        let x = Cx { c, env: &env, now: now_ms() };
        let place = crate::import::storeroom(&x)?;
        let (mut out, mut failed) = (vec![], vec![]);
        for i in rows.iter().filter(|i| !had.contains(&key(&i["id"]))) {
            let name = [s(i, "name"), s(i, "detail")].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
            let stock = (i["stock"].as_f64().unwrap_or(0.0) * QTY as f64).round() / QTY as f64;
            let sku = i["sku"].as_str().map(String::from).unwrap_or_else(|| i["sku"].as_i64().map(|n| n.to_string()).unwrap_or_default());
            // One item that does not fit must not keep the others out.
            c.execute_batch("SAVEPOINT item")?;
            let made = app::write(&x, "part.save", &json!({ "name": name, "code": sku, "stock": stock, "price": i["price"], "location": place, "force_same": true }));
            c.execute_batch(if made.is_ok() { "RELEASE item" } else { "ROLLBACK TO item; RELEASE item" })?;
            match made {
                Ok(made) => {
                    let made = id(&made, "id")?;
                    c.execute("UPDATE parts SET origin = ?1, origin_id = ?2 WHERE id = ?3", params![STOCK.0, key(&i["id"]), made])?;
                    out.push(made);
                }
                Err(e) if e.1.starts_with("bad.") => failed.push(json!({ "id": i["id"], "name": name, "why": e.1 })),
                Err(e) => return Err(e),
            }
        }
        db::bump(c)?;
        Ok(json!({ "ids": out, "failed": failed }))
    })
}

// ---------- what this plugin gives ----------
pub fn due_dates(x: &Cx, a: &Value) -> Rpc {
    let (Some(from), Some(to)) = (day(&a["from"]), day(&a["to"])) else { return Err(tell("`from` and `to` must be days as YYYY-MM-DD.")) };
    if to < from || (to - from).num_days() > 365 {
        return Err(tell("`to` must not be before `from`, and at most 366 days are counted."));
    }
    let sql = "SELECT w.id, w.number, w.title, w.due, w.due_time, a.name FROM works w LEFT JOIN assets a ON a.id = w.asset_id
        WHERE w.deleted IS NULL AND w.sample = 0 AND w.status IN ('open', 'hold', 'doing') AND w.due >= ?1 AND w.due < ?2 ORDER BY w.due, w.id LIMIT ?3";
    let mut dates = db::all(x.c, sql, params![start_of(from), start_of(plus(to, 1)), DATES as i64 + 1], |r| {
        let due = local(r.get(3)?);
        let time = r.get::<_, bool>(4)?.then(|| due.format("%H:%M").to_string());
        Ok(json!({ "id": r.get::<_, i64>(0)?, "number": r.get::<_, i64>(1)?, "title": r.get::<_, String>(2)?, "date": due.date().to_string(), "time": time, "asset": r.get::<_, Option<String>>(5)? }))
    })?;
    let more = dates.len() > DATES;
    dates.truncate(DATES);
    Ok(json!({ "dates": dates, "more": more }))
}

pub fn month_purchases(x: &Cx, a: &Value) -> Rpc {
    let month = s(a, "month");
    let first = day(&json!(format!("{month}-01"))).filter(|_| month.len() == 7).ok_or_else(|| tell("`month` must be a month as YYYY-MM."))?;
    let next = if first.month() == 12 { first.with_year(first.year() + 1).and_then(|d| d.with_month(1)) } else { first.with_month(first.month() + 1) }.ok_or_else(|| tell("`month` must be a month as YYYY-MM."))?;
    let currency = prefs(x)?.currency;
    let (from, to) = (start_of(first), start_of(next));
    let sql = "SELECT i.qty, i.price, r.id FROM receipt_items i JOIN receipts r ON r.id = i.receipt_id JOIN orders o ON o.id = r.order_id WHERE o.sample = 0 AND r.at >= ?1 AND r.at < ?2";
    let rows = db::all(x.c, sql, [from, to], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)))?;
    let supply: i64 = rows.iter().map(|(qty, price, _)| crate::common::amount(*qty, *price, &currency)).sum();
    let count = rows.iter().map(|r| r.2).collect::<HashSet<_>>().len();
    let until = plus(next, -1).min(x.today()).max(first);
    Ok(json!({ "month": month, "currency": currency, "until": until.to_string(), "count": count, "supply": supply }))
}

/// Used by the words "last night" and by tests: a time of a day that many days before today.
pub fn at(now: i64, days_ago: i64, hour: u32, minute: u32) -> i64 {
    moment(plus(day_of(now), -days_ago).and_hms_opt(hour.min(23), minute.min(59), 0).unwrap_or_else(|| local(now - days_ago * DAY + HOUR)))
}
