//! Small things a person keeps: tags, bundles of hashtags, own templates and saved views.
use crate::ideas::{name_of, same_name};
use crate::model::{Cx, check_rev, clip, ids, line, list_text};
use crate::rpc::{Out, Rpc, s, user};
use crate::{db, rules, view};
use serde_json::{Value, json};

const TAGS_MOST: i64 = 250;
const TAG_NAME: usize = 40;
const NAME: usize = 60;
const KEPT_MOST: i64 = 200;
const VIEWS_MOST: i64 = 25;
const HASHTAGS_MOST: usize = 30;

fn room(cx: &Cx, table: &str, most: i64) -> Out<()> {
    if db::count(cx, &format!("SELECT count(*) FROM {table}"), [])? >= most { Err(user("error.full")) } else { Ok(()) }
}

pub fn tag_id(cx: &Cx, name: &str) -> Out<Option<i64>> {
    let low = name.trim().trim_start_matches('#').to_lowercase();
    let all: Vec<(i64, String)> = db::all(cx, "SELECT id, name FROM tags", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(all.into_iter().find(|(_, n)| n.to_lowercase() == low).map(|t| t.0))
}

pub fn tag_save(cx: &Cx, args: &Value) -> Rpc {
    let name = name_of(args, TAG_NAME)?;
    let color = args["color"].as_str().filter(|c| view::is_color(c));
    let id = args["id"].as_i64();
    if let Some(id) = id {
        check_rev(cx, "tags", id, &args["rev"])?;
    }
    if same_name(cx, "tags", &name, id)? {
        return Err(user("error.same_name"));
    }
    if let Some(id) = id {
        cx.execute("UPDATE tags SET name = ?2, color = coalesce(?3, color), rev = rev + 1 WHERE id = ?1", (id, name, color))?;
        return Ok(json!({ "id": id }));
    }
    room(cx, "tags", TAGS_MOST)?;
    cx.execute("INSERT INTO tags (name, color) VALUES (?1, ?2)", (name, color.unwrap_or("violet")))?;
    Ok(json!({ "id": cx.last_insert_rowid() }))
}

/// Takes the tag off every post and idea. They stay.
pub fn tag_delete(cx: &Cx, id: i64) -> Rpc {
    for (table, extra) in [("posts", ", content_rev = content_rev + 1"), ("ideas", "")] {
        let sql = format!("SELECT id, tags FROM {table} WHERE EXISTS (SELECT 1 FROM json_each({table}.tags) j WHERE j.value = ?1)");
        for (row, tags) in db::all(cx, &sql, [id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
            let left: Vec<i64> = ids(&serde_json::from_str(&tags).unwrap_or_default()).into_iter().filter(|t| *t != id).collect();
            cx.execute(&format!("UPDATE {table} SET tags = ?2, rev = rev + 1{extra} WHERE id = ?1"), (row, list_text(&left)))?;
        }
    }
    drop_row(cx, "tags", id)
}

pub fn drop_row(cx: &Cx, table: &str, id: i64) -> Rpc {
    cx.execute(&format!("DELETE FROM {table} WHERE id = ?1"), [id])?;
    Ok(json!({}))
}

pub fn hashtags_save(cx: &Cx, args: &Value) -> Rpc {
    let name = name_of(args, NAME)?;
    let text = line(&s(args, "text"), 3000);
    if text.is_empty() {
        return Err(user("error.nothing"));
    }
    if rules::hashtags(&text).len() > HASHTAGS_MOST {
        return Err(user("error.hashtags_many"));
    }
    if let Some(id) = args["id"].as_i64() {
        check_rev(cx, "hashtags", id, &args["rev"])?;
        cx.execute("UPDATE hashtags SET name = ?2, text = ?3, rev = rev + 1 WHERE id = ?1", (id, name, text))?;
        return Ok(json!({ "id": id }));
    }
    room(cx, "hashtags", KEPT_MOST)?;
    cx.execute("INSERT INTO hashtags (name, text) VALUES (?1, ?2)", (name, text))?;
    Ok(json!({ "id": cx.last_insert_rowid() }))
}

pub fn template_save(cx: &Cx, args: &Value) -> Rpc {
    let body = args["body"].as_str().unwrap_or_default().trim().to_string();
    if body.is_empty() {
        return Err(user("error.nothing"));
    }
    if body.chars().count() > 10_000 {
        return Err(user("error.too_long"));
    }
    let first = body.lines().next().unwrap_or_default();
    let title = Some(line(&s(args, "title"), NAME)).filter(|t| !t.is_empty()).unwrap_or_else(|| line(first, NAME));
    let emoji = Some(clip(&s(args, "emoji"), 16)).filter(|e| !e.is_empty()).unwrap_or_else(|| "📝".into());
    if let Some(id) = args["id"].as_i64() {
        check_rev(cx, "templates", id, &args["rev"])?;
        cx.execute("UPDATE templates SET emoji = ?2, title = ?3, body = ?4, rev = rev + 1 WHERE id = ?1", (id, emoji, title, body))?;
        return Ok(json!({ "id": id }));
    }
    room(cx, "templates", KEPT_MOST)?;
    cx.execute("INSERT INTO templates (emoji, title, body, created) VALUES (?1, ?2, ?3, ?4)", (emoji, title, body, cx.now))?;
    Ok(json!({ "id": cx.last_insert_rowid() }))
}

/// Without `data` only the name changes.
pub fn view_save(cx: &Cx, args: &Value) -> Rpc {
    let data = args["data"].is_object().then(|| args["data"].to_string());
    if data.as_ref().is_some_and(|d| d.len() > 20_000) {
        return Err(user("error.too_long"));
    }
    if let Some(id) = args["id"].as_i64() {
        let name = args["name"].as_str().map(|_| name_of(args, NAME)).transpose()?;
        if cx.execute("UPDATE views SET name = coalesce(?2, name), data = coalesce(?3, data) WHERE id = ?1", (id, name, data))? == 0 {
            return Err(user("error.gone"));
        }
        return Ok(json!({ "id": id }));
    }
    let name = name_of(args, NAME)?;
    room(cx, "views", VIEWS_MOST)?;
    cx.execute("INSERT INTO views (name, data, pos) VALUES (?1, ?2, (SELECT coalesce(max(pos), 0) + 1 FROM views))", (name, data.unwrap_or_else(|| "{}".into())))?;
    Ok(json!({ "id": cx.last_insert_rowid() }))
}

pub fn call(cx: &Cx, name: &str, args: &Value) -> Rpc {
    let id = args["id"].as_i64().unwrap_or(0);
    match name {
        "tag.save" => tag_save(cx, args),
        "tag.delete" => tag_delete(cx, id),
        "hashtags.save" => hashtags_save(cx, args),
        "hashtags.delete" => drop_row(cx, "hashtags", id),
        "template.save" => template_save(cx, args),
        "template.delete" => drop_row(cx, "templates", id),
        "view.save" => view_save(cx, args),
        _ => drop_row(cx, "views", id),
    }
}
