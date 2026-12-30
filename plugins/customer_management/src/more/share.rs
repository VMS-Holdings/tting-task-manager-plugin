//! What other plugins may read: dates and company names. Never notes, contacts or amounts, and never the sample or the trash.
use super::plain;
use crate::cx::{self, Cx, How};
use crate::store::{self, VISIBLE};
use chrono::NaiveDate;
use plugin_kit::rpc::{BAD_PARAMS, Fault, Out, Rpc};
use plugin_kit::rusqlite::{Connection, Row};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, db};

const MOST: usize = 500;

fn day(args: &Value, key: &str) -> Out<NaiveDate> {
    args[key].as_str().and_then(cx::day).ok_or(Fault(BAD_PARAMS, format!("`{key}` must be a day, YYYY-MM-DD")))
}

/// `share.dates`.
pub fn dates(app: &App, args: &Value) -> Rpc {
    let (from, to) = (day(args, "from")?, day(args, "to")?);
    let c = app.db()?;
    let mut all = tasks(&c, from, to)?;
    all.extend(meetings(app, &c, from, to)?);
    all.extend(closes(&c, from, to)?);
    let order = |v: &Value| (v["date"].to_string(), v["time"].as_str().unwrap_or_default().to_string(), v["id"].to_string());
    all.sort_by_key(order);
    let more = all.len() > MOST;
    all.truncate(MOST);
    Ok(json!({ "dates": all, "more": more }))
}

fn tasks(c: &Connection, from: NaiveDate, to: NaiveDate) -> Out<Vec<Value>> {
    let sql = format!("SELECT a.id, a.title, a.due, a.due_time FROM activities a
        WHERE a.type = 'task' AND a.done_at IS NULL AND a.sample = 0 AND a.due BETWEEN ?1 AND ?2 AND {VISIBLE} ORDER BY a.due, a.due_time LIMIT 501");
    Ok(db::all(c, &sql, [cx::iso(from), cx::iso(to)], |r| {
        Ok(json!({ "id": format!("task:{}", r.get::<_, i64>(0)?), "kind": "task", "title": r.get::<_, Option<String>>(1)?.unwrap_or_default(), "date": r.get::<_, String>(2)?,
            "time": r.get::<_, Option<String>>(3)?, "end_date": null, "end_time": null, "done": false }))
    })?)
}

/// Any that touches the days asked for. The title is who it is with, as its text is private.
fn meetings(app: &App, c: &Connection, from: NaiveDate, to: NaiveDate) -> Out<Vec<Value>> {
    let sql = format!("SELECT a.id, a.at, a.end_at, a.outcome,
            (SELECT r.id FROM activity_links l JOIN records r ON r.id = l.record WHERE l.activity = a.id AND r.deleted_at IS NULL
             ORDER BY l.person DESC, r.kind = 'company' DESC, r.kind = 'contact' DESC, r.id LIMIT 1)
        FROM activities a WHERE a.type = 'meeting' AND a.sample = 0 AND coalesce(a.outcome, '') NOT IN ('canceled', 'no_show')
        AND a.at < ?2 AND max(a.at, coalesce(a.end_at, a.at)) >= ?1 AND {VISIBLE} ORDER BY a.at LIMIT 501");
    let after = cx::midnight(to.succ_opt().unwrap_or(to));
    let clock = |ms: i64| cx::local(ms).format("%H:%M").to_string();
    let row = |r: &Row| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, Option<i64>>(2)?, r.get::<_, Option<String>>(3)?, r.get::<_, Option<i64>>(4)?));
    let rows = db::all(c, &sql, (cx::midnight(from), after), row)?;
    let who: Vec<i64> = rows.iter().filter_map(|r| r.4).collect();
    let names = store::lite(&Cx::new(app, How::Person), c, &who)?;
    let shown = |(id, at, end, outcome, who): (i64, i64, Option<i64>, Option<String>, Option<i64>)| {
        let name = who.and_then(|w| names.iter().find(|n| n["id"] == w)).and_then(|n| n["name"].as_str());
        let title = name.map_or_else(|| app.t("kind.meeting", &[]), |name| app.t("share.meeting", &[("name", name.into())]));
        json!({ "id": format!("meeting:{id}"), "kind": "meeting", "title": title, "date": cx::iso(cx::day_of(at)), "time": clock(at),
            "end_date": end.map(|e| cx::iso(cx::day_of(e))), "end_time": end.map(clock), "done": outcome.as_deref() == Some("completed") })
    };
    Ok(rows.into_iter().map(shown).collect())
}

fn closes(c: &Connection, from: NaiveDate, to: NaiveDate) -> Out<Vec<Value>> {
    let sql = "SELECT r.id, r.name, r.close FROM records r JOIN stages s ON s.id = r.stage
        WHERE r.kind = 'deal' AND s.kind = 'open' AND r.deleted_at IS NULL AND r.sample = 0 AND r.close BETWEEN ?1 AND ?2 ORDER BY r.close LIMIT 501";
    Ok(db::all(c, sql, [cx::iso(from), cx::iso(to)], |r| {
        Ok(json!({ "id": format!("close:{}", r.get::<_, i64>(0)?), "kind": "close", "title": r.get::<_, Option<String>>(1)?.unwrap_or_default(), "date": r.get::<_, String>(2)?,
            "time": null, "end_date": null, "end_time": null, "done": false }))
    })?)
}

/// `share.companies`.
pub fn companies(app: &App, args: &Value) -> Rpc {
    let limit = args["limit"].as_i64().unwrap_or(20).clamp(1, 50) as usize;
    let words: Vec<String> = args["q"].as_str().unwrap_or_default().split_whitespace().map(plain::key).filter(|w| !w.is_empty()).collect();
    let c = app.db()?;
    let sql = "SELECT id, name FROM records WHERE kind = 'company' AND deleted_at IS NULL AND sample = 0 AND name IS NOT NULL ORDER BY name, id";
    let all: Vec<(i64, String)> = db::all(&c, sql, [], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let fits: Vec<(i64, String)> = all.into_iter().filter(|(_, name)| words.iter().all(|w| plain::key(name).contains(w))).collect();
    let total = fits.len();
    let row = |(id, name): (i64, String)| {
        let from = db::all(&c, "SELECT plugin, row_id FROM sources WHERE record = ?1 ORDER BY plugin, row_id", [id], |r| Ok(json!({ "plugin": r.get::<_, String>(0)?, "id": r.get::<_, String>(1)? })))?;
        Ok(json!({ "id": id, "name": name, "from": from }))
    };
    Ok(json!({ "total": total, "companies": fits.into_iter().take(limit).map(row).collect::<Out<Vec<_>>>()? }))
}
