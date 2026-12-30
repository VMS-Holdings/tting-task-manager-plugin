//! 상세페이지: pages made of sections, and pictures whose foreign words are replaced. The screen draws them.
use crate::app::App;
use crate::rpc::{Out, Rpc, n, s, user};
use crate::{ai, db, photos};
use chrono::Utc;
use rusqlite::params;
use serde_json::{Value, json};
use std::time::{Duration, SystemTime};

const BODY_MAX: usize = 400_000;
const PHOTOS_MAX: usize = 12;
const KINDS: [&str; 4] = ["cover", "point", "split", "plain"];
const EXPORTS: &str = "exports";

pub fn list(app: &App) -> Rpc {
    let c = app.db()?;
    let rows = db::all(&c, "SELECT * FROM pages ORDER BY changed_at DESC, id DESC", [], |r| {
        Ok((
            json!({ "id": r.get::<_, i64>("id")?, "name": r.get::<_, String>("name")?, "kind": r.get::<_, String>("kind")?, "product": r.get::<_, Option<i64>>("product_id")?, "changed_at": r.get::<_, i64>("changed_at")? }),
            r.get::<_, String>("body")?,
        ))
    })?;
    let mut pages = vec![];
    for (mut page, body) in rows {
        let body: Value = serde_json::from_str(&body).unwrap_or_default();
        let first = body["sections"][0]["photo"].as_i64().or(body["shots"][0]["photo"].as_i64());
        page["thumb"] = json!(first.map(|id| db::one(&c, "SELECT thumb FROM photos WHERE id = ?1", [id], |r| r.get::<_, String>(0))).transpose()?.flatten());
        page["saved"] = body["saved"].clone();
        pages.push(page);
    }
    Ok(json!({ "pages": pages }))
}

pub fn get(app: &App, args: &Value) -> Rpc {
    let row = db::one(&app.db()?, "SELECT * FROM pages WHERE id = ?1", [n(args, "id")], |r| {
        let body: Value = serde_json::from_str(&r.get::<_, String>("body")?).unwrap_or_default();
        Ok(json!({ "id": r.get::<_, i64>("id")?, "name": r.get::<_, String>("name")?, "kind": r.get::<_, String>("kind")?, "product": r.get::<_, Option<i64>>("product_id")?, "body": body }))
    })?;
    row.ok_or_else(|| user("error.page_gone"))
}

pub fn save(app: &App, args: &Value) -> Rpc {
    let (body, now) = (args["body"].to_string(), Utc::now().timestamp());
    if !args["body"].is_object() || body.len() > BODY_MAX {
        return Err(user("error.failed"));
    }
    let kind = if args["kind"] == "words" { "words" } else { "page" };
    let c = app.db()?;
    // Its product may have been deleted while the page was open.
    let product = db::one(&c, "SELECT id FROM products WHERE id = ?1", [args["product"].as_i64()], |r| r.get::<_, i64>(0))?;
    let id = match n(args, "id") {
        0 => {
            c.execute("INSERT INTO pages (name, kind, product_id, body, made_at, changed_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)", params![s(args, "name"), kind, product, body, now])?;
            c.last_insert_rowid()
        }
        id if c.execute("UPDATE pages SET name = ?2, kind = ?3, product_id = ?4, body = ?5, changed_at = ?6 WHERE id = ?1", params![id, s(args, "name"), kind, product, body, now])? > 0 => id,
        _ => return Err(user("error.page_gone")),
    };
    Ok(json!({ "id": id, "product": product }))
}

pub fn remove(app: &App, args: &Value) -> Rpc {
    app.db()?.execute("DELETE FROM pages WHERE id = ?1", [n(args, "id")])?;
    Ok(Value::Null)
}

/// The words for a page, and which picture goes with which.
pub fn write(app: &App, args: &Value) -> Rpc {
    const SYSTEM: &str = "You plan a product detail page for a Korean online store from the seller's pictures. Write in Korean, polite 해요체, for the buyer. \
        Give 4 to 6 sections in reading order. The first is kind cover with the picture that shows the whole product best. point: one feature, big picture. split: picture beside words. \
        plain: words only, for size or care facts found in the input. title: up to 22 letters. text: one or two short sentences. name: the product's name, up to 40 letters. \
        Say only what a picture shows or the input states. Never invent materials, sizes, numbers, certifications or effects, and no superlatives. Work in what `must_say` asks for. \
        Use each picture once at most.";
    let ids: Vec<i64> = args["photos"].as_array().into_iter().flatten().filter_map(Value::as_i64).take(PHOTOS_MAX).collect();
    if ids.is_empty() {
        return Err(user("error.need_photo"));
    }
    let section = json!({
        "type": "object", "additionalProperties": false, "required": ["kind", "photo", "title", "text"],
        "properties": { "kind": { "enum": KINDS }, "photo": { "type": ["integer", "null"], "description": "the picture's `photo` number" }, "title": { "type": "string" }, "text": { "type": "string" } }
    });
    let schema = json!({ "type": "object", "additionalProperties": false, "required": ["name", "sections"], "properties": { "name": { "type": "string" }, "sections": { "type": "array", "minItems": 3, "maxItems": 7, "items": section } } });
    let v = ai::see(app, SYSTEM, &json!({ "product": args["product"], "must_say": s(args, "say") }), &ids, &schema)?;
    let sections: Vec<Value> = v["sections"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|x| {
            let photo = x["photo"].as_i64().filter(|p| ids.contains(p) && x["kind"] != "plain");
            let kind = if photo.is_none() { "plain" } else { KINDS.into_iter().find(|k| x["kind"] == *k).unwrap_or("point") };
            json!({ "kind": kind, "photo": photo, "title": s(x, "title"), "text": s(x, "text") })
        })
        .collect();
    if sections.is_empty() { Err(user("error.ai")) } else { Ok(json!({ "name": s(&v, "name"), "sections": sections })) }
}

/// The foreign words in one picture: where they are, in hundredths of the picture, and the same in Korean.
pub fn words(app: &App, args: &Value) -> Rpc {
    const SYSTEM: &str = "Find every line of non-Korean writing laid over this product picture. Leave out writing on the product itself, logos and brand names. \
        For each: was: the words as written. now: natural short Korean for a store page. x, y, w, h: the smallest box around the line, from the left and top edge, in percent of the picture's width and height. \
        Join lines of one sentence into one box. No writing: an empty list.";
    let number = json!({ "type": "number", "minimum": 0, "maximum": 100 });
    let line = json!({
        "type": "object", "additionalProperties": false, "required": ["was", "now", "x", "y", "w", "h"],
        "properties": { "was": { "type": "string" }, "now": { "type": "string" }, "x": number, "y": number, "w": number, "h": number }
    });
    let schema = json!({ "type": "object", "additionalProperties": false, "required": ["lines"], "properties": { "lines": { "type": "array", "maxItems": 30, "items": line } } });
    let v = ai::see(app, SYSTEM, &json!({}), &[n(args, "photo")], &schema)?;
    let lines: Vec<Value> = v["lines"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|l| {
            let part = |k: &str| l[k].as_f64().unwrap_or(0.0).clamp(0.0, 100.0);
            let (x, y) = (part("x"), part("y"));
            json!({ "was": s(l, "was"), "now": s(l, "now"), "x": x, "y": y, "w": part("w").min(100.0 - x), "h": part("h").min(100.0 - y) })
        })
        .filter(|l| l["w"].as_f64() > Some(0.5) && l["h"].as_f64() > Some(0.5))
        .collect();
    Ok(json!({ "lines": lines }))
}

/// A file name people can read, safe in any folder.
pub fn file_name(name: &str, ext: &str) -> String {
    let safe: String = name.chars().map(|c| if c.is_alphanumeric() || " -_".contains(c) { c } else { ' ' }).take(60).collect();
    let safe = safe.split_whitespace().collect::<Vec<_>>().join(" ");
    format!("{}.{ext}", if safe.is_empty() { "seller-manager" } else { &safe })
}

/// Files the seller was given or handed over are copies, some with buyers' names. They go after a day.
pub fn sweep(app: &App) {
    fn old_files(dir: &std::path::Path, before: SystemTime) {
        for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(m) = f.metadata() else { continue };
            if m.is_dir() {
                old_files(&f.path(), before);
            } else if m.modified().is_ok_and(|t| t < before) {
                let _ = std::fs::remove_file(f.path());
            }
        }
    }
    let before = SystemTime::now() - Duration::from_secs(24 * 60 * 60);
    for dir in [EXPORTS, "drops"] {
        old_files(&app.data().join(dir), before);
    }
}

/// A place for a file the seller is about to save, relative to the plugin's folder.
pub fn export_path(app: &App, name: &str) -> Out<(std::path::PathBuf, String)> {
    let dir = app.data().join(EXPORTS);
    std::fs::create_dir_all(&dir).map_err(|_| user("error.storage"))?;
    Ok((dir.join(name), format!("{EXPORTS}/{name}")))
}

pub fn export(app: &App, args: &Value) -> Rpc {
    let bytes = photos::bytes_of(&s(args, "data"))?;
    let (path, file) = export_path(app, &file_name(&s(args, "name"), "jpg"))?;
    std::fs::write(path, bytes).map_err(|_| user("error.storage"))?;
    Ok(json!({ "file": file }))
}
