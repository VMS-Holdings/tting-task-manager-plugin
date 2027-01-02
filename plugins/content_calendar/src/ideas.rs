//! Ideas, and the stages they move through. `None` is the column of ideas without a stage.
use crate::model::{Cx, FILES_MOST, TAGS_MOST, check_rev, clip, ids, known, line, list_text};
use crate::rpc::{Out, Rpc, s, user};
use crate::undo::{self, Track};
use crate::{db, view};
use rusqlite::params;
use serde_json::{Value, json};

pub const TITLE_MOST: usize = 150;
pub const BODY_MOST: usize = 10_000;
const STAGES_MOST: i64 = 50;
const STAGE_NAME: usize = 40;

fn stage(cx: &Cx, given: &Value) -> Out<Option<i64>> {
    Ok(known(cx, "stages", &ids(&json!([given])))?.pop())
}

/// The ideas of a stage in order.
fn column(cx: &Cx, stage: Option<i64>) -> Out<Vec<i64>> {
    Ok(db::all(cx, "SELECT id FROM ideas WHERE stage_id IS ?1 ORDER BY pos, id", [stage], |r| r.get(0))?)
}

fn number(cx: &Cx, order: &[i64]) -> Out<()> {
    for (pos, id) in order.iter().enumerate() {
        cx.prepare_cached("UPDATE ideas SET pos = ?2 WHERE id = ?1")?.execute((id, pos as i64))?;
    }
    Ok(())
}

/// Puts an idea in a column in front of another one, or at the end.
fn place(cx: &Cx, id: i64, stage: Option<i64>, before: Option<i64>) -> Out<()> {
    let mut order = column(cx, stage)?;
    order.retain(|x| *x != id);
    let at = before.and_then(|b| order.iter().position(|x| *x == b)).unwrap_or(order.len());
    order.insert(at, id);
    cx.execute("UPDATE ideas SET stage_id = ?2, rev = rev + 1 WHERE id = ?1", (id, stage))?;
    number(cx, &order)
}

pub struct New {
    pub title: String,
    pub body: String,
    pub tags: Vec<i64>,
    pub files: Vec<i64>,
}

/// At the top of the stage.
pub fn insert(cx: &Cx, stage: Option<i64>, i: &New, created: i64, sample: bool) -> Out<i64> {
    let top: i64 = db::count(cx, "SELECT coalesce(min(pos), 1) - 1 FROM ideas WHERE stage_id IS ?1", [stage])?;
    cx.execute(
        "INSERT INTO ideas (title, body, stage_id, pos, files, tags, created, sample) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![i.title, i.body, stage, top, list_text(&i.files), list_text(&i.tags), created, sample],
    )?;
    Ok(cx.last_insert_rowid())
}

fn read(cx: &Cx, args: &Value) -> Out<New> {
    let title = line(args["title"].as_str().unwrap_or_default(), TITLE_MOST + 1);
    let body = args["body"].as_str().unwrap_or_default().trim_end().replace("\r\n", "\n");
    if title.is_empty() && body.trim().is_empty() {
        return Err(user("error.nothing"));
    }
    if title.chars().count() > TITLE_MOST || body.chars().count() > BODY_MOST {
        return Err(user("error.too_long"));
    }
    let files = ids(&args["files"]);
    if files.len() > FILES_MOST {
        return Err(user("error.file_most"));
    }
    let mut tags = known(cx, "tags", &ids(&args["tags"]))?;
    tags.truncate(TAGS_MOST);
    Ok(New { title, body, tags, files: known(cx, "files", &files)? })
}

pub fn save(cx: &Cx, args: &Value) -> Rpc {
    let new = read(cx, args)?;
    let to = stage(cx, &args["stage_id"])?;
    let Some(id) = args["id"].as_i64() else {
        return Ok(json!({ "id": insert(cx, to, &new, cx.now, false)?, "rev": 1 }));
    };
    if let Err(e) = check_rev(cx, "ideas", id, &args["rev"]) {
        return Ok(json!({ "conflict": if e.1 == "error.gone" { "gone" } else { "changed" } }));
    }
    cx.execute(
        "UPDATE ideas SET title = ?2, body = ?3, tags = ?4, files = ?5, rev = rev + 1 WHERE id = ?1",
        (id, &new.title, &new.body, list_text(&new.tags), list_text(&new.files)),
    )?;
    let from: Option<i64> = cx.query_row("SELECT stage_id FROM ideas WHERE id = ?1", [id], |r| r.get(0))?;
    if from != to {
        place(cx, id, to, column(cx, to)?.first().copied())?;
    }
    Ok(json!({ "id": id, "rev": db::count(cx, "SELECT rev FROM ideas WHERE id = ?1", [id])? }))
}

pub fn move_to(cx: &Cx, args: &Value) -> Rpc {
    let id = args["id"].as_i64().unwrap_or(0);
    check_rev(cx, "ideas", id, &args["rev"])?;
    let to = stage(cx, &args["stage_id"])?;
    if to.is_none() && args["stage_id"].is_i64() {
        return Err(user("error.gone"));
    }
    let from: Option<i64> = cx.query_row("SELECT stage_id FROM ideas WHERE id = ?1", [id], |r| r.get(0))?;
    let was = column(cx, from)?;
    let next = was.iter().position(|x| *x == id).and_then(|i| was.get(i + 1));
    place(cx, id, to, args["before"].as_i64())?;
    let rev = db::count(cx, "SELECT rev FROM ideas WHERE id = ?1", [id])?;
    let back = json!({ "idea": { "id": id, "rev": rev, "stage_id": from, "before": next } });
    Ok(json!({ "undo": undo::store(cx, cx.now, &back)? }))
}

/// Undoes `move_to`.
pub fn move_back(cx: &Cx, was: &Value) -> Rpc {
    let id = was["id"].as_i64().unwrap_or(0);
    let to = stage(cx, &was["stage_id"])?;
    if check_rev(cx, "ideas", id, &was["rev"]).is_err() || to != was["stage_id"].as_i64() {
        return Ok(json!({ "changed": true }));
    }
    place(cx, id, to, was["before"].as_i64())?;
    Ok(json!({ "changed": false }))
}

/// Right below the one it is a copy of.
pub fn duplicate(cx: &Cx, id: i64) -> Rpc {
    let was = view::ideas(cx, "id = ?1", [id])?.pop().ok_or_else(|| user("error.gone"))?;
    let new = insert(cx, was.stage_id, &New { title: was.title, body: was.body, tags: was.tags, files: was.files }, cx.now, false)?;
    let mut order = column(cx, was.stage_id)?;
    order.retain(|x| *x != new);
    let at = order.iter().position(|x| *x == id).map_or(0, |i| i + 1);
    order.insert(at, new);
    number(cx, &order)?;
    Ok(json!({ "id": new }))
}

pub fn delete(cx: &Cx, gone: &[i64]) -> Out<usize> {
    let mut n = 0;
    for id in gone {
        cx.execute("UPDATE posts SET idea_id = NULL, rev = rev + 1 WHERE idea_id = ?1", [id])?;
        n += cx.execute("DELETE FROM ideas WHERE id = ?1", [id])?;
    }
    Ok(n)
}

/// Several at the top of a stage, in the order given.
pub fn add(cx: &Cx, args: &Value) -> Rpc {
    let to = stage(cx, &args["stage_id"])?;
    let items: Vec<&Value> = args["items"].as_array().into_iter().flatten().take(100).collect();
    let mut t = Track::default();
    let mut made = vec![];
    for item in items.iter().rev() {
        let mut item = (*item).clone();
        item["title"] = json!(line(item["title"].as_str().unwrap_or_default(), TITLE_MOST));
        item["body"] = json!(clip(item["body"].as_str().unwrap_or_default(), BODY_MOST));
        if let Ok(new) = read(cx, &item) {
            let id = insert(cx, to, &new, cx.now, false)?;
            t.made("ideas", id);
            made.insert(0, id);
        }
    }
    if made.is_empty() {
        return Err(user("error.nothing"));
    }
    Ok(json!({ "ids": made, "undo": t.save(cx, cx.now)? }))
}

// ---------- stages ----------

pub fn stage_save(cx: &Cx, args: &Value) -> Rpc {
    let name = line(args["name"].as_str().unwrap_or_default(), STAGE_NAME);
    if name.is_empty() {
        return Err(user("error.need_name"));
    }
    let id = args["id"].as_i64();
    if let Some(id) = id {
        check_rev(cx, "stages", id, &args["rev"])?;
    }
    if same_name(cx, "stages", &name, id)? {
        return Err(user("error.same_name"));
    }
    if let Some(id) = id {
        cx.execute("UPDATE stages SET name = ?2, rev = rev + 1 WHERE id = ?1", (id, name))?;
        return Ok(json!({ "id": id }));
    }
    if db::count(cx, "SELECT count(*) FROM stages", [])? >= STAGES_MOST {
        return Err(user("error.full"));
    }
    cx.execute("INSERT INTO stages (name, pos) VALUES (?1, (SELECT coalesce(max(pos), 0) + 1 FROM stages))", [name])?;
    Ok(json!({ "id": cx.last_insert_rowid() }))
}

/// Whether another row has the name, whatever its case.
pub fn same_name(cx: &Cx, table: &str, name: &str, but: Option<i64>) -> Out<bool> {
    let names: Vec<(i64, String)> = db::all(cx, &format!("SELECT id, name FROM {table}"), [], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let low = name.to_lowercase();
    Ok(names.iter().any(|(id, n)| Some(*id) != but && n.to_lowercase() == low))
}

pub fn stage_move(cx: &Cx, args: &Value) -> Rpc {
    let id = args["id"].as_i64().unwrap_or(0);
    let mut order: Vec<i64> = db::all(cx, "SELECT id FROM stages ORDER BY pos, id", [], |r| r.get(0))?;
    let at = order.iter().position(|x| *x == id).ok_or_else(|| user("error.gone"))?;
    let to = (at as i64 + args["by"].as_i64().unwrap_or(0).signum()).clamp(0, order.len() as i64 - 1) as usize;
    order.swap(at, to);
    for (pos, id) in order.iter().enumerate() {
        cx.execute("UPDATE stages SET pos = ?2 WHERE id = ?1", (id, pos as i64))?;
    }
    Ok(json!({}))
}

/// Its ideas go to the end of the ones without a stage.
pub fn stage_delete(cx: &Cx, id: i64) -> Rpc {
    let moved = column(cx, Some(id))?;
    let mut order = column(cx, None)?;
    order.extend(&moved);
    cx.execute("UPDATE ideas SET stage_id = NULL, rev = rev + 1 WHERE stage_id = ?1", [id])?;
    number(cx, &order)?;
    if cx.execute("DELETE FROM stages WHERE id = ?1", [id])? == 0 {
        return Err(user("error.gone"));
    }
    Ok(json!({ "moved": moved.len() }))
}

pub fn call(cx: &Cx, name: &str, args: &Value) -> Rpc {
    let id = args["id"].as_i64().unwrap_or(0);
    match name {
        "idea.save" => save(cx, args),
        "idea.move" => move_to(cx, args),
        "idea.duplicate" => duplicate(cx, id),
        "idea.delete" => Ok(json!({ "n": delete(cx, &ids(&args["ids"]))? })),
        "ideas.add" => add(cx, args),
        "stage.save" => stage_save(cx, args),
        "stage.move" => stage_move(cx, args),
        _ => stage_delete(cx, id),
    }
}

/// The first stages, in the person's language, made once.
pub fn first_stages(cx: &Cx) -> Out<()> {
    for (pos, key) in ["todo", "doing", "review", "done"].iter().enumerate() {
        cx.execute("INSERT INTO stages (name, pos) VALUES (?1, ?2)", (cx.t(&format!("stage.{key}")), pos as i64))?;
    }
    Ok(())
}

pub fn name_of(args: &Value, most: usize) -> Out<String> {
    let name = line(&s(args, "name"), most);
    if name.is_empty() { Err(user("error.need_name")) } else { Ok(name) }
}
