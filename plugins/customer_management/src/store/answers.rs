//! The last answers of the model about a record, and whether the record has gone on since.
use plugin_kit::db;
use plugin_kit::rpc::Out;
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{self, Value, json};

/// Changes when an activity of the record is added, edited, done or removed.
fn seen(c: &Connection, record: i64) -> Out<String> {
    let sql = "SELECT a.id || '|' || a.at || '|' || a.body || '|' || ifnull(a.outcome, '') || '|' || ifnull(a.title, '') || '|' || ifnull(a.due, '') || '|' || ifnull(a.done_at, '')
        FROM activity_links l JOIN activities a ON a.id = l.activity WHERE l.record = ?1 AND a.deleted_at IS NULL AND a.type <> 'auto' ORDER BY a.id";
    let mut sum: u64 = 0xcbf2_9ce4_8422_2325;
    for line in db::all(c, sql, [record], |r| r.get::<_, String>(0))? {
        for byte in line.bytes().chain([0]) {
            sum = (sum ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    Ok(format!("{sum:x}"))
}

/// `what`: summary or next. The kept answer with `at` and `stale`.
pub fn answer(c: &Connection, record: i64, what: &str) -> Out<Option<Value>> {
    let row = db::one(c, "SELECT data, seen, at FROM answers WHERE record = ?1 AND what = ?2", (record, what), |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?))
    })?;
    let Some((data, was, at)) = row else { return Ok(None) };
    let Ok(mut data) = serde_json::from_str::<Value>(&data) else { return Ok(None) };
    data["at"] = json!(at);
    data["stale"] = json!(was != seen(c, record)?);
    Ok(Some(data))
}

pub fn keep_answer(c: &Connection, record: i64, what: &str, data: &Value, at: i64) -> Out<()> {
    c.execute(
        "INSERT INTO answers (record, what, data, seen, at) VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT (record, what) DO UPDATE SET data = excluded.data, seen = excluded.seen, at = excluded.at",
        (record, what, data.to_string(), seen(c, record)?, at),
    )?;
    Ok(())
}
