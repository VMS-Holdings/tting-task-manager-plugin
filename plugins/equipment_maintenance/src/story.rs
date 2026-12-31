//! What happened to a record: comments and changes in one line of time, and the kept causes of breakdowns.
use crate::common::{Cx, id, prefs, text};
use crate::files;
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::Row;
use plugin_kit::serde_json::{Value, from_str, json};

const TABLES: &[(&str, &str)] =
    &[("request", "requests"), ("work", "works"), ("asset", "assets"), ("part", "parts"), ("order", "orders"), ("meter", "meters"), ("alert", "alerts")];

pub fn comment_save(x: &Cx, a: &Value) -> Rpc {
    let body = text(a, "text", 4000)?;
    let with_files = a["files"].as_array().is_some_and(|f| !f.is_empty());
    if let Some(id) = a["id"].as_i64() {
        let keeps = db::count(x.c, "SELECT count(*) FROM files WHERE kind = 'comment' AND of_id = ?1", [id])? > 0 && a["files"].is_null();
        if body.is_empty() && !with_files && !keeps {
            return Err(user("bad.text"));
        }
        if x.c.execute("UPDATE story SET body = ?2, edited = ?3 WHERE id = ?1 AND what = 'comment'", (id, &body, x.now))? == 0 {
            return Err(user("error.gone"));
        }
        set_files(x, "comment", id, &a["files"])?;
        return Ok(json!({ "id": id }));
    }
    if body.is_empty() && !with_files {
        return Err(user("bad.text"));
    }
    let kind = a["kind"].as_str().unwrap_or_default();
    let (_, table) = TABLES.iter().find(|(k, _)| *k == kind).ok_or_else(|| user("bad.kind"))?;
    let of = id(a, "of")?;
    if db::count(x.c, &format!("SELECT count(*) FROM {table} WHERE id = ?1"), [of])? == 0 {
        return Err(user("error.gone"));
    }
    let sql = "INSERT INTO story (kind, of_id, what, body, by_id, at) VALUES (?1, ?2, 'comment', ?3, ?4, ?5) RETURNING id";
    let id: i64 = x.c.query_row(sql, (kind, of, &body, prefs(x)?.me, x.now), |r| r.get(0))?;
    set_files(x, "comment", id, &a["files"])?;
    Ok(json!({ "id": id }))
}

pub fn comment_delete(x: &Cx, a: &Value) -> Rpc {
    let id = id(a, "id")?;
    if x.c.execute("DELETE FROM story WHERE id = ?1 AND what = 'comment'", [id])? == 0 {
        return Err(user("error.gone"));
    }
    files::attach(x, "comment", id, &json!([]))?;
    Ok(json!({ "id": id }))
}

pub fn cause_save(x: &Cx, a: &Value) -> Rpc {
    let was = match a["id"].as_i64() {
        Some(id) => {
            let sql = "SELECT asset_id, work_id FROM causes WHERE id = ?1";
            Some((id, db::one(x.c, sql, [id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?)))?.ok_or_else(|| user("error.gone"))?))
        }
        None => None,
    };
    let work = if a.get("work").is_some() { a["work"].as_i64() } else { was.and_then(|w| w.1.1) };
    let of_work: Option<Option<i64>> = db::one(x.c, "SELECT asset_id FROM works WHERE id = ?1 AND deleted IS NULL", [work], |r| r.get(0))?;
    if work.is_some() && of_work.is_none() {
        return Err(user("bad.work"));
    }
    let asset = a["asset"].as_i64().or(was.map(|w| w.1.0)).or(of_work.flatten()).ok_or_else(|| user("bad.asset"))?;
    if db::count(x.c, "SELECT count(*) FROM assets WHERE id = ?1", [asset])? == 0 {
        return Err(user("bad.asset"));
    }
    let category = text(a, "category", 255)?;
    if category.is_empty() {
        return Err(user("bad.category"));
    }
    let mut chosen = vec![];
    for key in ["problems", "failures", "causes", "remedies"] {
        let mut words: Vec<String> = vec![];
        for word in a[key].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::trim) {
            if !word.is_empty() && !words.iter().any(|w| w == word) {
                words.push(word.into());
            }
        }
        if words.is_empty() || words.len() > 30 || words.iter().any(|w| w.chars().count() > 255) {
            return Err(user(format!("bad.{key}")));
        }
        chosen.push(json!(words).to_string());
    }
    let note = text(a, "note", 2000)?;
    let id = match was {
        Some((id, _)) => {
            let sql = "UPDATE causes SET asset_id = ?2, work_id = ?3, category = ?4, problems = ?5, failures = ?6, causes = ?7, remedies = ?8, note = ?9 WHERE id = ?1";
            x.c.execute(sql, (id, asset, work, &category, &chosen[0], &chosen[1], &chosen[2], &chosen[3], &note))?;
            id
        }
        None => {
            let sql = "INSERT INTO causes (asset_id, work_id, category, problems, failures, causes, remedies, note, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9) RETURNING id";
            x.c.query_row(sql, (asset, work, &category, &chosen[0], &chosen[1], &chosen[2], &chosen[3], &note, x.now), |r| r.get(0))?
        }
    };
    tell_cause(x, if was.is_some() { "cause_changed" } else { "cause_added" }, asset, work, &category)?;
    Ok(json!({ "id": id }))
}

pub fn cause_delete(x: &Cx, a: &Value) -> Rpc {
    let id = id(a, "id")?;
    let sql = "DELETE FROM causes WHERE id = ?1 RETURNING asset_id, work_id, category";
    let gone: Option<(i64, Option<i64>, String)> = db::one(x.c, sql, [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    let (asset, work, category) = gone.ok_or_else(|| user("error.gone"))?;
    tell_cause(x, "cause_removed", asset, work, &category)?;
    Ok(json!({ "id": id }))
}

fn tell_cause(x: &Cx, what: &str, asset: i64, work: Option<i64>, category: &str) -> Out<()> {
    tell(x, "asset", asset, what, json!({ "category": category }))?;
    work.map_or(Ok(()), |work| tell(x, "work", work, what, json!({ "category": category })))
}

/// Keeps what changed. `what` is a key under `story.` that the screen shows with `data`: made, changed ({ field, from, to }), and so on.
pub fn tell(x: &Cx, kind: &str, id: i64, what: &str, data: Value) -> Out<()> {
    let sql = "INSERT INTO story (kind, of_id, what, data, by_id, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)";
    x.c.prepare_cached(sql)?.execute((kind, id, what, data.to_string(), prefs(x)?.me, x.now))?;
    Ok(())
}

/// Tells every field whose value is not the same. Long texts and lists of records come as null and are told without their values.
pub fn tell_changes(x: &Cx, kind: &str, id: i64, old: &[(&str, Value, bool)], new: &[(&str, Value, bool)]) -> Out<()> {
    for ((field, from, short), (_, to, _)) in old.iter().zip(new) {
        if from != to {
            let data = if *short { json!({ "field": field, "from": from, "to": to }) } else { json!({ "field": field, "from": null, "to": null }) };
            tell(x, kind, id, "changed", data)?;
        }
    }
    Ok(())
}

/// The `story` of a detail.
pub fn of(x: &Cx, kind: &str, id: i64) -> Rpc {
    let row = |r: &Row| -> plugin_kit::rusqlite::Result<Value> {
        let data: String = r.get(3)?;
        Ok(json!({
            "id": r.get::<_, i64>(0)?, "what": r.get::<_, String>(1)?, "body": r.get::<_, String>(2)?, "data": from_str::<Value>(&data).unwrap_or_default(),
            "by": r.get::<_, Option<i64>>(4)?, "at": r.get::<_, i64>(5)?, "edited": r.get::<_, Option<i64>>(6)?, "files": [],
        }))
    };
    let sql = "SELECT id, what, body, data, by_id, at, edited FROM story WHERE kind = ?1 AND of_id = ?2 ORDER BY at, id";
    let mut rows = db::all(x.c, sql, (kind, id), row)?;
    for row in rows.iter_mut().filter(|r| r["what"] == "comment") {
        row["files"] = files::of(x, "comment", row["id"].as_i64().unwrap_or_default())?;
    }
    Ok(json!(rows))
}

/// Takes everything told about a record away, with the files of its comments.
pub fn forget(x: &Cx, kind: &str, id: i64) -> Out<()> {
    for comment in db::all(x.c, "SELECT id FROM story WHERE kind = ?1 AND of_id = ?2 AND what = 'comment'", (kind, id), |r| r.get::<_, i64>(0))? {
        files::attach(x, "comment", comment, &json!([]))?;
    }
    x.c.execute("DELETE FROM story WHERE kind = ?1 AND of_id = ?2", (kind, id))?;
    Ok(())
}

/// The causes `C` of an asset, or of a work.
pub fn causes(x: &Cx, asset: Option<i64>, work: Option<i64>) -> Rpc {
    let list = |s: String| from_str::<Value>(&s).unwrap_or_else(|_| json!([]));
    let sql = "SELECT c.id, c.asset_id, c.work_id, w.number, c.category, c.problems, c.failures, c.causes, c.remedies, c.note, c.at
               FROM causes c LEFT JOIN works w ON w.id = c.work_id
               WHERE (?1 IS NULL OR c.asset_id = ?1) AND (?2 IS NULL OR c.work_id = ?2) ORDER BY c.at DESC, c.id DESC";
    let rows = db::all(x.c, sql, (asset, work), |r| {
        Ok(json!({
            "id": r.get::<_, i64>(0)?, "asset": r.get::<_, i64>(1)?, "work": r.get::<_, Option<i64>>(2)?, "work_number": r.get::<_, Option<i64>>(3)?,
            "category": r.get::<_, String>(4)?, "problems": list(r.get(5)?), "failures": list(r.get(6)?), "causes": list(r.get(7)?), "remedies": list(r.get(8)?),
            "note": r.get::<_, String>(9)?, "at": r.get::<_, i64>(10)?,
        }))
    })?;
    Ok(json!(rows))
}

/// `files::attach`, and whether the record has other files than before.
pub fn set_files(x: &Cx, kind: &str, id: i64, given: &Value) -> Out<bool> {
    if given.is_null() {
        return Ok(false);
    }
    let now = || db::all(x.c, "SELECT id FROM files WHERE kind = ?1 AND of_id = ?2 ORDER BY seq, id", (kind, id), |r| r.get::<_, i64>(0));
    let before = now()?;
    files::attach(x, kind, id, given)?;
    Ok(now()? != before)
}
