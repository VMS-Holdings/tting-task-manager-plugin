//! What the window asks first, its widgets and settings, and what the plugin does by itself once a day.
use crate::cx::{CURRENCIES, Cx, Own, id_of, meta, number_of, put_meta, text_of};
use crate::{app, calc, dates, edges, sample};
use chrono::Timelike;
use plugin_kit::db::{self, bump, count};
use plugin_kit::rpc::{Out, Rpc, not_found, s, user};
use plugin_kit::rusqlite::params;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{App, now_ms};

/// The day's notice waits for this hour.
const MORNING: u32 = 9;
/// Days ahead in which a payment is named.
const SOON: i64 = 3;
const WEEK: i64 = 7;
const DRAFTS_KEPT_MS: i64 = 30 * 24 * 60 * 60 * 1000;
const NOTE: usize = 2_000;
pub const NEED_DAYS: i64 = 30;

/// Orders and bills count once they are the person's own.
const OWN_PAPERS: &str = "SELECT (SELECT count(*) FROM orders WHERE sample = 0) + (SELECT count(*) FROM bills WHERE sample = 0)";

pub fn call(cx: &Cx, method: &str, a: &Value) -> Rpc {
    match method {
        "state" => state(cx),
        "rev" => Ok(json!({ "rev": db::rev(cx.c)?, "today": cx.day() })),
        "widget" => widget(cx, a),
        "settings.set" => set(cx, &s(a, "key"), &a["value"]),
        "view.set" => view_set(cx, a),
        "note.add" => note(cx, a),
        _ => Err(not_found(method)),
    }
}

pub fn own_json(own: &Own) -> Value {
    json!({ "company": own.company, "address": own.address, "phone": own.phone, "tax_id": own.tax_id, "ship_to": own.ship_to, "me": own.me, "currency": own.currency, "tax": own.tax,
        "approve_from": own.approve_from, "lock": own.lock, "notify": own.notify })
}

/// Whether there is sample data, and whether there is anything of the person's own.
fn whose(cx: &Cx) -> Out<(bool, bool)> {
    let any = |sample: i64| count(cx.c, "SELECT EXISTS (SELECT 1 FROM vendors WHERE sample = ?1) OR EXISTS (SELECT 1 FROM items WHERE sample = ?1)", [sample]);
    Ok((any(1)? > 0, any(0)? > 0))
}

pub fn need_days(cx: &Cx) -> Out<i64> {
    Ok(meta(cx.c, "view")?["need_days"].as_i64().unwrap_or(NEED_DAYS))
}

fn late(cx: &Cx, sample: Option<i64>) -> Out<i64> {
    Ok(count(cx.c, "SELECT count(*) FROM receipts WHERE state = 'open' AND due <> '' AND due < ?1 AND sample = coalesce(?2, sample)", params![cx.day(), sample])?)
}

fn state(cx: &Cx) -> Rpc {
    let (own, (sample, mine)) = (cx.own()?, whose(cx)?);
    let short = app::run(cx, "need.list", &json!({ "show": "short", "days": need_days(cx)? }))?;
    let texts = |sql: &str| db::all(cx.c, sql, [], |r| r.get::<_, String>(0));
    let mut buyers = texts("SELECT DISTINCT buyer FROM orders WHERE buyer <> '' ORDER BY buyer")?;
    if !own.me.is_empty() && !buyers.contains(&own.me) {
        buyers.insert(0, own.me.clone());
    }
    let view = meta(cx.c, "view")?;
    Ok(json!({
        "rev": db::rev(cx.c)?, "today": cx.day(), "currency": own.currency, "digits": calc::digits(&own.currency), "tax": own.tax, "me": own.me,
        "model_there": meta(cx.c, edges::MODEL_THERE)?.as_bool().unwrap_or(true), "empty": !sample && !mine, "sample": sample, "mixed": sample && mine,
        "counts": { "need": short["n"]["short"], "late": late(cx, None)? }, "bill_drafts": count(cx.c, "SELECT count(*) FROM bills WHERE state = 'draft'", [])?,
        "view": if view.is_object() { view } else { json!({}) }, "own": own_json(&own), "currency_locked": count(cx.c, OWN_PAPERS, [])? > 0,
        "inventory": edges::others::there(cx)?, "currencies": CURRENCIES, "categories": texts("SELECT DISTINCT category FROM items WHERE category <> '' AND hidden = 0 ORDER BY category")?, "buyers": buyers,
    }))
}

/// Rows of the sample stand in a widget only while there is nothing else: nothing there tells one row from the other.
fn widget(cx: &Cx, a: &Value) -> Rpc {
    let (sample, mine) = whose(cx)?;
    let only = i64::from(sample && !mine);
    let limit = a["limit"].as_i64().unwrap_or(5).clamp(0, 50);
    let (today, currency) = (cx.day(), cx.own()?.currency);
    let mut out = json!({ "sample": only == 1, "currency": currency, "digits": calc::digits(&currency), "today": today });
    let n = match a["kind"].as_str() {
        Some("due") => {
            const OPEN: &str = "FROM bills b JOIN vendors v ON v.id = b.vendor_id WHERE b.state = 'posted' AND b.total <> b.paid AND b.due <= ?1 AND b.sample = ?2";
            let until = dates::text(dates::plus(cx.today, WEEK));
            let (n, sum, late) = cx.c.query_row(&format!("SELECT count(*), coalesce(sum(b.total - b.paid), 0), count(CASE WHEN b.due < ?3 THEN 1 END) {OPEN}"), params![until, only, today], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?))
            })?;
            let rows = db::all(cx.c, &format!("SELECT b.id, v.name, b.due, b.total - b.paid {OPEN} ORDER BY b.due, b.id LIMIT ?3"), params![until, only, limit], |r| {
                Ok(json!({ "id": r.get::<_, i64>(0)?, "vendor": r.get::<_, String>(1)?, "due": r.get::<_, String>(2)?, "left": r.get::<_, i64>(3)? }))
            })?;
            (out["sum"], out["late"], out["rows"]) = (json!(sum), json!(late), json!(rows));
            n
        }
        Some("arrivals") => {
            let rows = db::all(cx.c, "SELECT r.id, v.name, r.due,
                    coalesce((SELECT l.name FROM receipt_lines rl JOIN order_lines l ON l.id = rl.order_line_id WHERE rl.receipt_id = r.id ORDER BY l.pos, l.id LIMIT 1), ''),
                    (SELECT count(*) FROM receipt_lines rl WHERE rl.receipt_id = r.id)
                FROM receipts r JOIN orders o ON o.id = r.order_id JOIN vendors v ON v.id = o.vendor_id WHERE r.state = 'open' AND r.sample = ?1 ORDER BY r.due, r.id LIMIT ?2", params![only, limit], |r| {
                Ok(json!({ "id": r.get::<_, i64>(0)?, "vendor": r.get::<_, String>(1)?, "due": r.get::<_, String>(2)?, "first": r.get::<_, String>(3)?, "others": (r.get::<_, i64>(4)? - 1).max(0) }))
            })?;
            out["today_n"] = json!(count(cx.c, "SELECT count(*) FROM receipts WHERE state = 'open' AND due = ?1 AND sample = ?2", params![today, only])?);
            (out["late"], out["rows"]) = (json!(late(cx, Some(only))?), json!(rows));
            count(cx.c, "SELECT count(*) FROM receipts WHERE state = 'open' AND sample = ?1", [only])?
        }
        Some("short") => {
            let all = app::run(cx, "need.list", &json!({ "show": "short", "days": need_days(cx)? }))?;
            let mut rows: Vec<Value> = all["rows"].as_array().into_iter().flatten().filter(|r| r["sample"] == (only == 1)).cloned().collect();
            let n = rows.len();
            rows.truncate(limit as usize);
            (out["n"], out["rows"]) = (json!(n), json!(rows));
            n as i64
        }
        _ => return Err(user("error.failed")),
    };
    out["more"] = json!((n - out["rows"].as_array().map_or(0, Vec::len) as i64).max(0));
    Ok(out)
}

fn set(cx: &Cx, key: &str, value: &Value) -> Rpc {
    let kept = match key {
        "company" | "phone" | "tax_id" | "me" => json!(text_of(value, 120)?),
        "address" | "ship_to" => json!(text_of(value, 500)?),
        "tax" => json!(number_of(value, 0, calc::WHOLE)?),
        "approve_from" if value.is_null() => Value::Null,
        "approve_from" => json!(number_of(value, 1, calc::MOST)?),
        "lock" | "notify" => json!(value.as_bool().ok_or_else(|| user("error.failed"))?),
        "currency" => return currency(cx, value.as_str().unwrap_or_default()),
        _ => return Err(user("error.failed")),
    };
    cx.put_own(key, &kept)?;
    bump(cx.c)?;
    Ok(json!({ "own": own_json(&cx.own()?) }))
}

fn currency(cx: &Cx, to: &str) -> Rpc {
    let own = cx.own()?;
    if !CURRENCIES.contains(&to) {
        return Err(user("error.currency"));
    }
    if to != own.currency {
        if count(cx.c, OWN_PAPERS, [])? > 0 {
            return Err(user("error.currency_locked"));
        }
        let had = whose(cx)?.0;
        if had {
            sample::clear(cx)?;
        }
        cx.put_own("tax", &json!(own.tax))?;
        cx.put_own("currency", &json!(to))?;
        if let Some(from) = own.approve_from {
            let (was, now) = (calc::digits(&own.currency), calc::digits(to));
            let from = if now >= was { from.saturating_mul(10_i64.pow(now - was)).min(calc::MOST) } else { (from / 10_i64.pow(was - now)).max(1) };
            cx.put_own("approve_from", &json!(from))?;
        }
        if had {
            sample::load(cx)?;
        }
        bump(cx.c)?;
    }
    Ok(json!({ "own": own_json(&cx.own()?) }))
}

fn view_set(cx: &Cx, a: &Value) -> Rpc {
    let (key, value) = (s(a, "key"), &a["value"]);
    let good = match key.as_str() {
        "orders_view" => ["list", "cards", "calendar"].contains(&value.as_str().unwrap_or_default()),
        "discount" | "with_tax" => value.is_boolean(),
        "need_days" => value.as_i64().is_some_and(|n| (0..=999).contains(&n)),
        _ => false,
    };
    if !good {
        return Err(user("error.failed"));
    }
    let mut view: Map<String, Value> = meta(cx.c, "view")?.as_object().cloned().unwrap_or_default();
    view.insert(key, value.clone());
    put_meta(cx.c, "view", &Value::Object(view))?;
    Ok(json!({}))
}

fn note(cx: &Cx, a: &Value) -> Rpc {
    let (doc, id, text) = (s(a, "doc"), id_of(a, "id")?, text_of(&a["text"], NOTE)?);
    let table = match doc.as_str() {
        "order" => "orders",
        "receipt" => "receipts",
        "bill" => "bills",
        _ => return Err(user("error.failed")),
    };
    if text.is_empty() {
        return Err(user("error.note_empty"));
    }
    if count(cx.c, &format!("SELECT count(*) FROM {table} WHERE id = ?1"), [id])? == 0 {
        return Err(user("error.gone"));
    }
    cx.log(&doc, id, "note", "", "", "", &text)?;
    bump(cx.c)?;
    Ok(json!({ "history": cx.history(&doc, id)? }))
}

/// Comes once a minute. Each thing is done on the first minute of a day it can be, also after days without the app.
pub fn tick(app: &App) -> Out<()> {
    let hour = chrono::Local::now().hour();
    if let Some(text) = day(app, hour)? {
        app.host.notify("notice.day", json!({ "text": text }));
    }
    edges::others::refresh_sometimes(app)
}

/// The work of the day, at most once each. Gives the text of the notice when one is to be shown.
pub fn day(app: &App, hour: u32) -> Out<Option<String>> {
    let env = app.env();
    let today = dates::text(dates::today());
    let c = app.db()?;
    let done = |key: &str| Ok::<_, plugin_kit::rpc::Fault>(meta(&c, key)?.as_str() == Some(today.as_str()));
    if !done("day:auto")? {
        app.write(|c| {
            let cx = Cx::new(c, &env, "auto");
            c.execute("DELETE FROM drafts WHERE at < ?1 AND state <> 'reading'", [now_ms() - DRAFTS_KEPT_MS])?;
            if crate::need::order_auto(&cx, need_days(&cx)?)?.is_some() {
                cx.fix_currency()?;
            }
            put_meta(c, "day:auto", &json!(today))?;
            Ok(Value::Null)
        })?;
    }
    if hour < MORNING || done("day:notice")? {
        return Ok(None);
    }
    let mut text = None;
    app.write(|c| {
        let cx = Cx::new(c, &env, "auto");
        put_meta(c, "day:notice", &json!(today))?;
        if cx.own()?.notify {
            text = notice(&cx)?;
        }
        Ok(Value::Null)
    })?;
    Ok(text)
}

fn notice(cx: &Cx) -> Out<Option<String>> {
    let (today, soon) = (cx.day(), dates::text(dates::plus(cx.today, SOON)));
    let midnight = cx.today.and_hms_opt(0, 0, 0).and_then(|t| t.and_local_timezone(chrono::Local).earliest()).map_or(0, |t| t.timestamp_millis());
    let coming = "SELECT count(*) FROM receipts r JOIN orders o ON o.id = r.order_id JOIN vendors v ON v.id = o.vendor_id WHERE r.state = 'open' AND r.sample = 0";
    let parts = [
        ("notice.today", count(cx.c, &format!("{coming} AND r.due = ?1"), [&today])?),
        ("notice.late", late(cx, Some(0))?),
        ("notice.remind", count(cx.c, &format!("{coming} AND v.remind = 1 AND v.remind_days > 0 AND r.due = date(?1, '+' || v.remind_days || ' days')"), [&today])?),
        ("notice.due", count(cx.c, "SELECT count(*) FROM bills WHERE state = 'posted' AND total > paid AND due <= ?1 AND sample = 0", [&soon])?),
        ("notice.auto", count(cx.c, "SELECT count(*) FROM orders WHERE auto = 1 AND state = 'draft' AND created_at >= ?1 AND sample = 0", [midnight])?),
    ];
    let said: Vec<String> = parts.iter().filter(|(_, n)| *n > 0).map(|(key, n)| cx.env.texts.t(&cx.env.lang, key, &[("n", n.to_string())])).collect();
    Ok((!said.is_empty()).then(|| said.join(", ")))
}
