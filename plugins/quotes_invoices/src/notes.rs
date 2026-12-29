//! What happened to a document or a contact, notes people write, attached files, and the form that is being written.
use crate::app::{Cx, now, token};
use crate::db::{all, count, one};
use crate::prints::{file_name, out_file};
use crate::rpc::{Out, Rpc, s, user};
use crate::save::long;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const FILES: i64 = 3;
const FILE_TOP: usize = 10 * 1024 * 1024;
/// A file added to a form that was never saved.
const LOOSE: i64 = 7 * 24 * 60 * 60 * 1000;

// ---------- history ----------
fn add(x: &Cx, doc: Option<i64>, contact: Option<i64>, key: &str, vars: &Value, text: &str) -> Out<()> {
    let key = if key.is_empty() { String::new() } else { format!("history.{key}") };
    x.c.execute(
        "INSERT INTO history (doc_id, contact_id, at, key, vars, text, ai) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        (doc, contact, now(), key, vars.to_string(), text, x.ai),
    )?;
    Ok(())
}

pub fn log(x: &Cx, doc: i64, key: &str, vars: Value) -> Out<()> {
    add(x, Some(doc), None, key, &vars, "")
}

pub fn log_contact(x: &Cx, contact: i64, key: &str, vars: Value) -> Out<()> {
    add(x, None, Some(contact), key, &vars, "")
}

/// Of one document, or of a contact with all their documents.
pub fn history(x: &Cx, args: &Value) -> Rpc {
    let (cond, id) = match args["doc_id"].as_i64() {
        Some(id) => ("h.doc_id = ?1", id),
        None => ("(h.contact_id = ?1 OR d.contact_id = ?1)", args["contact_id"].as_i64().unwrap_or(0)),
    };
    let sql = format!("SELECT h.id, h.at, h.key, h.vars, h.text, h.ai, coalesce(d.number, '') FROM history h LEFT JOIN docs d ON d.id = h.doc_id WHERE {cond} ORDER BY h.at DESC, h.id DESC");
    let rows = all(x.c, &sql, [id], |r| {
        let t = |i| r.get::<_, String>(i);
        let vars: Value = serde_json::from_str(&t(3)?).unwrap_or_default();
        Ok(json!({ "id": r.get::<_, i64>(0)?, "at": r.get::<_, i64>(1)?, "key": t(2)?, "vars": vars, "text": t(4)?, "ai": r.get::<_, bool>(5)?, "number": t(6)? }))
    })?;
    Ok(json!({ "rows": rows }))
}

pub fn add_note(x: &Cx, args: &Value) -> Rpc {
    let text = s(args, "text");
    if text.is_empty() {
        return Err(user("error.nothing"));
    }
    if long(&text, 1000) {
        return Err(user("bad.too_long"));
    }
    let (doc, contact) = (args["doc_id"].as_i64(), args["contact_id"].as_i64());
    let there = match (doc, contact) {
        (Some(id), _) => count(x.c, "SELECT count(*) FROM docs WHERE id = ?1", [id])?,
        (_, Some(id)) => count(x.c, "SELECT count(*) FROM contacts WHERE id = ?1", [id])?,
        _ => 0,
    };
    if there == 0 {
        return Err(user("error.gone"));
    }
    add(x, doc, if doc.is_some() { None } else { contact }, "", &json!({}), &text)?;
    Ok(json!({}))
}

/// Only what a person wrote can go; the record of what happened stays.
pub fn delete_note(x: &Cx, args: &Value) -> Rpc {
    x.c.execute("DELETE FROM history WHERE id = ?1 AND key = ''", [args["id"].as_i64().unwrap_or(0)])?;
    Ok(json!({}))
}

// ---------- files ----------
fn folder(x: &Cx) -> PathBuf {
    x.env.data.join("files")
}

pub fn files_of(x: &Cx, doc: i64) -> Rpc {
    let found = all(x.c, "SELECT id, name, size FROM files WHERE doc_id = ?1 ORDER BY id", [doc], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "size": r.get::<_, i64>(2)? }))
    })?;
    Ok(Value::Array(found))
}

pub fn add_file(x: &Cx, args: &Value) -> Rpc {
    let doc = args["doc_id"].as_i64();
    if let Some(id) = doc {
        crate::docs::must(x, id)?;
        if count(x.c, "SELECT count(*) FROM files WHERE doc_id = ?1", [id])? >= FILES {
            return Err(user("error.files_full"));
        }
    }
    let bytes = STANDARD.decode(args["b64"].as_str().unwrap_or_default().trim()).map_err(|_| user("error.failed"))?;
    if bytes.len() > FILE_TOP {
        return Err(user("error.file_big"));
    }
    let name = file_name(&s(args, "name"));
    let kept = token();
    let written = std::fs::create_dir_all(folder(x)).and_then(|()| std::fs::write(folder(x).join(&kept), &bytes));
    written.map_err(|e| {
        eprintln!("file: {e}");
        user("error.storage")
    })?;
    x.c.execute("INSERT INTO files (doc_id, name, size, path, created) VALUES (?1, ?2, ?3, ?4, ?5)", (doc, &name, bytes.len() as i64, kept, now()))?;
    let id = x.c.last_insert_rowid();
    if let Some(doc) = doc {
        log(x, doc, "file", json!({ "name": name }))?;
    }
    Ok(json!({ "file": { "id": id, "name": name, "size": bytes.len() } }))
}

pub fn remove_file(x: &Cx, args: &Value) -> Rpc {
    x.c.execute("DELETE FROM files WHERE id = ?1", [args["id"].as_i64().unwrap_or(0)])?;
    Ok(json!({}))
}

/// Copies an attached file to where the app can put it into Downloads.
pub fn take_file(x: &Cx, args: &Value) -> Rpc {
    let found = one(x.c, "SELECT name, path FROM files WHERE id = ?1", [args["id"].as_i64().unwrap_or(0)], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let (name, path) = found.ok_or_else(|| user("error.file_gone"))?;
    let (to, rel) = out_file(x, &name)?;
    std::fs::copy(folder(x).join(path), to).map_err(|_| user("error.file_gone"))?;
    Ok(json!({ "files": [rel], "names": [name] }))
}

/// Gives the files of a form to the document it became.
pub fn attach(x: &Cx, doc: i64, files: &Value) -> Out<()> {
    for id in files.as_array().into_iter().flatten().filter_map(|f| f["id"].as_i64()) {
        if count(x.c, "SELECT count(*) FROM files WHERE doc_id = ?1", [doc])? < FILES {
            x.c.execute("UPDATE files SET doc_id = ?1 WHERE id = ?2 AND doc_id IS NULL", [doc, id])?;
        }
    }
    Ok(())
}

/// Removes files nothing points to any more: of deleted documents, and of forms given up a week ago.
pub fn sweep_files(x: &Cx) -> Out<()> {
    x.c.execute("DELETE FROM files WHERE doc_id IS NULL AND created < ?1", [now() - LOOSE])?;
    let kept: Vec<String> = all(x.c, "SELECT path FROM files", [], |r| r.get(0))?;
    for file in std::fs::read_dir(folder(x)).into_iter().flatten().flatten() {
        let old = file.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() > 60));
        let used = file.file_name().to_str().is_some_and(|n| kept.iter().any(|k| k == n));
        // A file just written may belong to a row that is not saved yet.
        if !used && old {
            let _ = std::fs::remove_file(file.path());
        }
    }
    Ok(())
}

/// Empties a folder of what was made more than a day ago.
pub fn sweep_folder(dir: &Path) {
    for file in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if file.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() > 24 * 60 * 60)) {
            let _ = std::fs::remove_file(file.path());
        }
    }
}

// ---------- the form being written ----------
fn kind_of(args: &Value) -> &'static str {
    if args["kind"] == "quote" { "quote" } else { "invoice" }
}

pub fn keep_draft(x: &Cx, args: &Value) -> Rpc {
    x.c.execute(
        "INSERT INTO drafts (kind, doc, at) VALUES (?1, ?2, ?3) ON CONFLICT (kind) DO UPDATE SET doc = excluded.doc, at = excluded.at",
        (kind_of(args), args["doc"].to_string(), now()),
    )?;
    Ok(json!({}))
}

pub fn draft(x: &Cx, args: &Value) -> Rpc {
    let found = one(x.c, "SELECT doc, at FROM drafts WHERE kind = ?1", [kind_of(args)], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
    Ok(match found {
        Some((doc, at)) => json!({ "doc": serde_json::from_str::<Value>(&doc).unwrap_or(Value::Null), "at": at }),
        None => json!({ "doc": null, "at": 0 }),
    })
}

pub fn drop_draft(x: &Cx, args: &Value) -> Rpc {
    x.c.execute("DELETE FROM drafts WHERE kind = ?1", [kind_of(args)])?;
    Ok(json!({}))
}
