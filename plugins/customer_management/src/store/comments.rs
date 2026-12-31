//! What is said about an activity.
use super::{Res, Work, act_change, bad, check, id_of, int, stop};
use super::text::first_line;
use plugin_kit::db;
use plugin_kit::rpc::s;
use plugin_kit::serde_json::{Value, json};

const LONG: usize = 5_000;

pub fn save(w: &Work, a: &Value) -> Res<Value> {
    let body = s(a, "body");
    if body.is_empty() {
        return bad("body", "bad.empty");
    }
    if let Err(e) = check::plain(&body, LONG) {
        return bad("body", e);
    }
    if let Some(id) = int(&a["id"]) {
        let now: Option<String> = db::one(w.c, "SELECT body FROM comments WHERE id = ?1", [id], |r| r.get(0))?;
        if let (Some(was), Some(now)) = (a["was"].as_str(), &now)
            && was != now
            && body != *now
        {
            return stop(json!({ "clash": { "field": "body", "now": now, "now_text": first_line(now, 80) } }));
        }
        return match w.c.execute("UPDATE comments SET body = ?2, edited_at = ?3 WHERE id = ?1", (id, body, w.cx.now))? {
            0 => stop(json!({ "gone": "purged" })),
            _ => Ok(json!({ "id": id })),
        };
    }
    let activity = id_of(a, "activity")?;
    act_change::live(w, activity)?;
    w.c.execute("INSERT INTO comments (activity, body, at) VALUES (?1, ?2, ?3)", (activity, body, w.cx.now))?;
    Ok(json!({ "id": w.c.last_insert_rowid() }))
}

pub fn remove(w: &Work, a: &Value) -> Res<Value> {
    w.c.execute("DELETE FROM comments WHERE id = ?1", [id_of(a, "id")?])?;
    Ok(json!({}))
}
