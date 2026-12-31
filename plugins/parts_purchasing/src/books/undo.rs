//! Taking back a deletion. What was deleted is kept as it was for ten minutes.
use crate::books::cx::{Cx, Row, list};
use crate::books::orders;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::{Error, ErrorCode};
use plugin_kit::serde_json::{Value, from_str, json};
use plugin_kit::{now_ms, unique};

pub const KEPT_MS: i64 = 10 * 60 * 1000;

/// Rows of one table: their column that points to what is deleted, and its id.
pub type Part = (&'static str, &'static str, i64);

/// Deletes the parts, the last first, and gives `{ undo }`. `files`: what the attachments of the document hang on.
pub fn delete(
    cx: &Cx,
    place: &str,
    parts: &[Part],
    files: Option<(&str, i64)>,
    then: Value,
) -> Rpc {
    let mut kept = vec![];
    for (table, column, id) in parts {
        kept.push(json!([
            table,
            objects(cx.rows(&format!("SELECT * FROM {table} WHERE {column} = ?1"), [id])?)
        ]));
    }
    if let Some((owner, id)) = files {
        kept.push(json!([
            "files",
            objects(cx.rows(
                "SELECT * FROM files WHERE owner = ?1 AND owner_id = ?2",
                (owner, id)
            )?)
        ]));
        cx.run(
            "DELETE FROM files WHERE owner = ?1 AND owner_id = ?2",
            (owner, id),
        )?;
    }
    for (table, column, id) in parts.iter().rev() {
        cx.run(&format!("DELETE FROM {table} WHERE {column} = ?1"), [id])?;
    }
    keep(cx, &json!({ "place": place, "rows": kept, "then": then }))
}

fn objects(rows: Vec<Row>) -> Value {
    rows.into_iter().map(|r| Value::Object(r.0)).collect()
}

fn keep(cx: &Cx, body: &Value) -> Rpc {
    clean(cx, now_ms() - KEPT_MS)?;
    let token = unique();
    cx.run(
        "INSERT INTO removed (token, body, at) VALUES (?1, ?2, ?3)",
        (&token, body.to_string(), now_ms()),
    )?;
    Ok(json!({ "undo": token }))
}

/// Forgets what nobody can take back any more, with its files.
pub fn clean(cx: &Cx, before: i64) -> Out<()> {
    for r in cx.rows("SELECT body FROM removed WHERE at < ?1", [before])? {
        for rows in list(&r.j("body"), "rows")
            .iter()
            .filter(|t| t[0] == "files")
        {
            for path in rows[1]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|f| f["path"].as_str())
            {
                let _ = std::fs::remove_file(cx.env.data.join(path));
            }
        }
    }
    cx.run("DELETE FROM removed WHERE at < ?1", [before])?;
    Ok(())
}

pub fn undo(cx: &Cx, args: &Value) -> Rpc {
    let token = s(args, "token");
    let found = cx.rows(
        "SELECT body FROM removed WHERE token = ?1 AND at >= ?2",
        (&token, now_ms() - KEPT_MS),
    )?;
    let Some(body) = found
        .first()
        .and_then(|r| from_str::<Value>(r.s("body")).ok())
    else {
        return Err(user("error.undo_over"));
    };
    let clash = |e: plugin_kit::rusqlite::Error| match e {
        Error::SqliteFailure(f, _) if f.code == ErrorCode::ConstraintViolation => {
            user("error.undo_clash")
        }
        e => e.into(),
    };
    for t in list(&body, "rows") {
        let table = t[0].as_str().unwrap_or_default();
        for row in t[1].as_array().into_iter().flatten() {
            let row = Row::of(row.clone());
            let keys: Vec<&str> = row.0.keys().map(String::as_str).collect();
            let marks: Vec<String> = (1..=keys.len()).map(|i| format!("?{i}")).collect();
            let sql = format!(
                "INSERT INTO {table} ({}) VALUES ({})",
                keys.join(", "),
                marks.join(", ")
            );
            let values = plugin_kit::rusqlite::params_from_iter(
                row.0.values().map(crate::books::cx::sql_of),
            );
            cx.c.execute(&sql, values).map_err(clash)?;
        }
    }
    after(cx, &body["then"])?;
    cx.run("DELETE FROM removed WHERE token = ?1", [&token])?;
    Ok(json!({ "place": body["place"] }))
}

/// What a deletion changed elsewhere.
fn after(cx: &Cx, then: &Value) -> Out<()> {
    if let Some(place) = then["place_id"].as_i64() {
        let still = "place_id IS NULL AND";
        cx.run(
            &format!("UPDATE stock SET place_id = ?1 WHERE {still} ship_id = ?2 AND part_id IN (SELECT value FROM json_each(?3))"),
            (place, then["ship_id"].as_i64(), then["parts"].to_string()),
        )?;
        cx.run(
            &format!("UPDATE delivery_lines SET place_id = ?1 WHERE {still} id IN (SELECT value FROM json_each(?2))"),
            (place, then["lines"].to_string()),
        )?;
    }
    if let Some(old) = then["replaces"].as_i64() {
        orders::replace(cx, &cx.need("orders", old)?)?;
    }
    if let Some(order) = then["settle"].as_i64() {
        // Closed, cancelled or corrected since: what came back would belong to nothing.
        orders::receiving(cx, order).map_err(|_| user("error.undo_clash"))?;
        orders::settle(cx, order)?;
    }
    Ok(())
}
