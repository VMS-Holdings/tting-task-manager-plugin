//! Notices of tasks whose time has come, each once.
use crate::cx;
use crate::store::VISIBLE;
use chrono::NaiveTime;
use plugin_kit::rpc::Out;
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, db};

/// Older ones are not worth a notice any more.
const WITHIN: i64 = 24 * 60 * 60 * 1000;
/// More at once, as after the computer slept, become one notice.
const ONE_BY_ONE: usize = 3;

struct Due {
    id: i64,
    title: String,
    /// When the notice was to come.
    at: i64,
    when: (String, Option<String>),
}

/// A task without a time of day counts from 9:00.
fn due(c: &Connection, now: i64) -> Out<Vec<Due>> {
    let sql = format!(
        "SELECT a.id, coalesce(a.title, ''), a.due, a.due_time, a.remind, CASE WHEN a.series_n > 0 THEN 0 ELSE a.created_at END FROM activities a
         WHERE a.type = 'task' AND a.remind IS NOT NULL AND a.reminded_at IS NULL AND a.done_at IS NULL AND a.sample = 0 AND a.due IS NOT NULL AND {VISIBLE} ORDER BY a.due, a.due_time, a.id"
    );
    let row = |r: &plugin_kit::rusqlite::Row| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<String>>(3)?, r.get::<_, i64>(4)?, r.get::<_, i64>(5)?));
    let all = db::all(c, &sql, [], row)?;
    let nine = NaiveTime::from_hms_opt(9, 0, 0).unwrap_or_default();
    let read = |(id, title, day, time, before, made): (i64, String, String, Option<String>, i64, i64)| {
        let at = cx::moment(cx::day(&day)?, time.as_deref().and_then(cx::time).unwrap_or(nine)) - before * 60_000;
        // One written down after its own time needs no notice: the person has just seen it. The next of a series is written by nobody.
        (at <= now).then_some(Due { id, title, at: if at <= made { i64::MIN } else { at }, when: (day, time) })
    };
    Ok(all.into_iter().filter_map(read).collect())
}

/// What to tell now, as keys and their values, after marking it told. `start`: the app was off, so everything goes into one.
pub fn told(app: &App, start: bool) -> Out<Vec<(&'static str, Value)>> {
    let now = cx::now();
    if due(&app.db()?, now)?.is_empty() {
        return Ok(vec![]);
    }
    let mut fresh = vec![];
    app.write(|c| {
        let all = due(c, now)?;
        for d in &all {
            c.execute("UPDATE activities SET reminded_at = ?2 WHERE id = ?1", (d.id, now))?;
        }
        fresh = all.into_iter().filter(|d| d.at >= now - WITHIN).collect::<Vec<_>>();
        Ok(Value::Null)
    })?;
    if fresh.is_empty() {
        return Ok(vec![]);
    }
    if start || fresh.len() > ONE_BY_ONE {
        return Ok(vec![("notice.late", json!({ "n": fresh.len() }))]);
    }
    Ok(fresh.into_iter().map(|d| ("notice.task", json!({ "title": d.title, "when": when(app, &d.when.0, d.when.1.as_deref(), now) }))).collect())
}

fn when(app: &App, day: &str, time: Option<&str>, now: i64) -> String {
    let today = cx::day_of(now);
    let word = match cx::day(day).map(|d| (d - today).num_days()) {
        Some(0) => app.t("when.today", &[]),
        Some(1) => app.t("when.tomorrow", &[]),
        _ => day.to_string(),
    };
    [Some(word.as_str()), time].into_iter().flatten().collect::<Vec<_>>().join(" ")
}
