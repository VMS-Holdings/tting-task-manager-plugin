//! What the plugin keeps: confirmed targets, scans, findings and what helped last time.
use crate::bbot::{Report, SEVERITIES, WEB};
use crate::db::{all, count, one};
use crate::rpc::{Out, user};
use rusqlite::{Connection, Row};
use serde_json::{Value, json};
use std::time::{SystemTime, UNIX_EPOCH};

pub const NOTE_TOP: usize = 1000;
/// open: needs a look · gone: the last finished scan of the same kind no longer saw it · ignored: the person set it aside.
pub const STATES: [&str; 3] = ["open", "gone", "ignored"];

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

fn parsed(s: Option<String>) -> Value {
    s.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null)
}

pub fn target(c: &Connection, id: i64) -> Out<(i64, String)> {
    one(c, "SELECT id, value FROM targets WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?.ok_or_else(|| user("error.no_target"))
}

pub fn add_target(c: &Connection, value: &str, sample: bool) -> Out<i64> {
    c.execute("INSERT INTO targets (value, confirmed_at, sample) VALUES (?1, ?2, ?3) ON CONFLICT (value) DO UPDATE SET confirmed_at = excluded.confirmed_at", (value, now(), sample))?;
    Ok(count(c, "SELECT id FROM targets WHERE value = ?1", [value])?)
}

fn scan_json(r: &Row<'_>) -> rusqlite::Result<Value> {
    Ok(json!({ "id": r.get::<_, i64>(0)?, "level": r.get::<_, String>(1)?, "status": r.get::<_, String>(2)?, "error": r.get::<_, Option<String>>(3)?,
        "started_at": r.get::<_, i64>(4)?, "ended_at": r.get::<_, Option<i64>>(5)?, "seen": parsed(r.get(6)?) }))
}

pub fn targets(c: &Connection) -> Out<Vec<Value>> {
    let rows = all(c, "SELECT id, value, confirmed_at, sample FROM targets ORDER BY id DESC", [], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, bool>(3)?))
    })?;
    rows.into_iter()
        .map(|(id, value, confirmed_at, sample)| {
            let scans = all(c, "SELECT id, level, status, error, started_at, ended_at, seen FROM scans WHERE target_id = ?1 ORDER BY id DESC LIMIT 5", [id], scan_json)?;
            let open = count(c, "SELECT count(*) FROM findings WHERE target_id = ?1 AND state = 'open'", [id])?;
            let public = crate::bbot::has_public_records(&value);
            Ok(json!({ "id": id, "value": value, "confirmed_at": confirmed_at, "sample": sample, "public": public, "open": open, "scans": scans }))
        })
        .collect()
}

const FINDING: &str = "SELECT f.id, f.target_id, t.value, f.level, f.name, f.severity, f.confidence, f.detail, f.url, f.module, f.state, f.first_at, f.last_at,
    f.advice, f.task, n.text FROM findings f JOIN targets t ON t.id = f.target_id LEFT JOIN notes n ON n.name = f.name";

fn finding_json(r: &Row<'_>) -> rusqlite::Result<Value> {
    let severity: usize = r.get::<_, i64>(5)?.clamp(0, 4) as usize;
    Ok(json!({ "id": r.get::<_, i64>(0)?, "target_id": r.get::<_, i64>(1)?, "target": r.get::<_, String>(2)?, "level": r.get::<_, String>(3)?,
        "name": r.get::<_, String>(4)?, "severity": SEVERITIES[severity], "confidence": r.get::<_, String>(6)?, "detail": r.get::<_, String>(7)?,
        "url": r.get::<_, String>(8)?, "module": r.get::<_, String>(9)?, "state": r.get::<_, String>(10)?, "first_at": r.get::<_, i64>(11)?,
        "last_at": r.get::<_, i64>(12)?, "advice": parsed(r.get(13)?), "task": r.get::<_, Option<String>>(14)?, "note": r.get::<_, Option<String>>(15)? }))
}

pub fn findings(c: &Connection, top: usize) -> Out<Vec<Value>> {
    let sql = format!("{FINDING} ORDER BY f.state = 'open' DESC, f.severity DESC, f.last_at DESC, f.id LIMIT {top}");
    Ok(all(c, &sql, [], finding_json)?)
}

pub fn finding(c: &Connection, id: i64) -> Out<Value> {
    one(c, &format!("{FINDING} WHERE f.id = ?1"), [id], finding_json)?.ok_or_else(|| user("error.no_finding"))
}

pub fn set_state(c: &Connection, id: i64, state: &str) -> Out<()> {
    if !STATES.contains(&state) || state == "gone" {
        return Err(user("error.failed"));
    }
    finding(c, id)?;
    c.execute("UPDATE findings SET state = ?2 WHERE id = ?1", (id, state))?;
    Ok(())
}

/// Shown again whenever a finding of the same name turns up, on any target.
pub fn set_note(c: &Connection, name: &str, text: &str) -> Out<()> {
    let text: String = text.trim().chars().take(NOTE_TOP).collect();
    if text.is_empty() {
        c.execute("DELETE FROM notes WHERE name = ?1", [name])?;
    } else {
        c.execute("INSERT INTO notes (name, text, at) VALUES (?1, ?2, ?3) ON CONFLICT (name) DO UPDATE SET text = excluded.text, at = excluded.at", (name, text, now()))?;
    }
    Ok(())
}

pub fn running(c: &Connection) -> Out<bool> {
    Ok(count(c, "SELECT count(*) FROM scans WHERE status = 'running'", [])? > 0)
}

pub fn start_scan(c: &Connection, target: i64, level: &str) -> Out<i64> {
    if running(c)? {
        return Err(user("error.busy"));
    }
    c.execute("INSERT INTO scans (target_id, level, status, started_at) VALUES (?1, ?2, 'running', ?3)", (target, level, now()))?;
    Ok(c.last_insert_rowid())
}

pub fn fail_scan(c: &Connection, id: i64, error: &str) -> Out<()> {
    c.execute("UPDATE scans SET status = 'failed', error = ?2, ended_at = ?3 WHERE id = ?1", (id, error, now()))?;
    Ok(())
}

/// The plugin was closed while BBOT ran: its answer never came.
pub fn fail_interrupted(c: &Connection) -> Out<()> {
    c.execute("UPDATE scans SET status = 'failed', error = 'error.interrupted', ended_at = ?1 WHERE status = 'running'", [now()])?;
    Ok(())
}

/// Returns how many findings are new or back.
pub fn finish_scan(c: &Connection, id: i64, report: &Report) -> Out<i64> {
    let (target, level): (i64, String) =
        one(c, "SELECT target_id, level FROM scans WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?.ok_or_else(|| user("error.no_target"))?;
    let at = now();
    let mut fresh = 0;
    for f in &report.found {
        let before: Option<String> = one(c, "SELECT state FROM findings WHERE target_id = ?1 AND key = ?2", (target, &f.key), |r| r.get(0))?;
        fresh += i64::from(!matches!(before.as_deref(), Some("open" | "ignored")));
        c.execute(
            "INSERT INTO findings (target_id, key, level, name, severity, confidence, detail, url, module, first_at, last_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)
             ON CONFLICT (target_id, key) DO UPDATE SET severity = excluded.severity, confidence = excluded.confidence, detail = excluded.detail, last_at = excluded.last_at,
             state = CASE state WHEN 'gone' THEN 'open' ELSE state END",
            (target, &f.key, &level, &f.name, f.severity as i64, &f.confidence, &f.detail, &f.url, &f.module, at),
        )?;
    }
    // Public sources that did not answer look like a domain nobody knows.
    if level == WEB || report.names.len() > 1 {
        c.execute("UPDATE findings SET state = 'gone' WHERE target_id = ?1 AND level = ?2 AND state = 'open' AND last_at < ?3", (target, &level, at))?;
    }
    c.execute("UPDATE scans SET status = 'done', ended_at = ?2, seen = ?3 WHERE id = ?1", (id, at, json!({ "names": report.names }).to_string()))?;
    Ok(fresh)
}
