//! Saved views of the tables and the board.
use super::filter::Filter;
use super::text::filled;
use super::{Res, Work, bad, check, id_of, ids_of, int, stop};
use crate::fields::{self, KINDS};
use plugin_kit::db;
use plugin_kit::rpc::{Out, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{self, Value, json};

const MOST: i64 = 50;
const NAME: usize = 60;

const COLUMNS: [(&str, &[&str]); 3] = [
    ("contact", &["name", "email", "phone", "company", "lifecycle", "last_activity"]),
    ("company", &["name", "domain", "phone", "people_n", "deals_n", "last_activity"]),
    ("deal", &["name", "stage", "amount", "close", "company", "owner"]),
];

pub fn fill(c: &Connection) -> Out<()> {
    let closing = json!([{ "key": "close", "op": "during", "value": "this_month" }]);
    let stuck = json!([{ "key": "stuck", "op": "eq", "value": true }]);
    let views = [
        ("contact", "all", json!([])),
        ("company", "all", json!([])),
        ("deal", "all", json!([])),
        ("deal", "closing", closing),
        ("deal", "stuck", stuck),
    ];
    for (pos, (kind, builtin, quick)) in views.into_iter().enumerate() {
        let mut data = plain(kind);
        data["filter"]["quick"] = quick;
        c.execute("INSERT INTO views (kind, builtin, data, pos) VALUES (?1, ?2, ?3, ?4)", (kind, builtin, data.to_string(), pos as i64))?;
    }
    Ok(())
}

fn plain(kind: &str) -> Value {
    let columns = COLUMNS.iter().find(|c| c.0 == kind).map_or(&["name"][..], |c| c.1);
    json!({ "filter": { "quick": [], "any": [] }, "sort": [], "columns": columns, "pins": ["name"], "layout": if kind == "deal" { "board" } else { "table" } })
}

pub fn json(c: &Connection) -> Out<Value> {
    let mut out = json!({ "contact": [], "company": [], "deal": [] });
    let rows = db::all(c, "SELECT id, kind, builtin, name, data FROM views ORDER BY pos, id", [], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?))
    })?;
    for (id, kind, builtin, name, data) in rows {
        let mut view: Value = serde_json::from_str(&data).unwrap_or_else(|_| plain(&kind));
        (view["id"], view["builtin"], view["name"]) = (json!(id), json!(builtin), json!(name));
        out[&kind].as_array_mut().into_iter().for_each(|all| all.push(view.clone()));
    }
    Ok(out)
}

pub fn save(w: &Work, a: &Value) -> Res<Value> {
    let id = int(&a["id"]);
    let old = id
        .map(|id| {
            db::one(w.c, "SELECT kind, name, data, builtin FROM views WHERE id = ?1", [id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<String>>(3)?))
            })
        })
        .transpose()?
        .flatten();
    if id.is_some() && old.is_none() {
        return stop(json!({ "gone": "purged" }));
    }
    let kind = old.as_ref().map_or_else(|| s(a, "kind"), |o| o.0.clone());
    if !KINDS.contains(&kind.as_str()) {
        return bad("kind", "bad.choice");
    }
    let name = filled(&s(a, "name")).or_else(|| old.as_ref().map(|o| o.1.clone())).unwrap_or_default();
    if name.is_empty() && old.as_ref().is_none_or(|o| o.3.is_none()) {
        return bad("name", "bad.empty");
    }
    if let Err(e) = check::plain(&name, NAME) {
        return bad("name", e);
    }
    let mut data = old.and_then(|o| serde_json::from_str(&o.2).ok()).unwrap_or_else(|| plain(&kind));
    merge(w, &kind, a, &mut data)?;
    if let Some(id) = id {
        w.c.execute("UPDATE views SET name = ?2, data = ?3 WHERE id = ?1", (id, name, data.to_string()))?;
        return Ok(json!({ "id": id }));
    }
    if db::count(w.c, "SELECT count(*) FROM views WHERE kind = ?1", [&kind])? >= MOST {
        return Err(user("error.view_many").into());
    }
    w.c.execute(
        "INSERT INTO views (kind, name, data, pos) VALUES (?1, ?2, ?3, (SELECT coalesce(max(pos), 0) + 1 FROM views))",
        (kind, name, data.to_string()),
    )?;
    Ok(json!({ "id": w.c.last_insert_rowid() }))
}

/// Takes over the parts of the view that were given.
fn merge(w: &Work, kind: &str, a: &Value, data: &mut Value) -> Res<()> {
    if a["filter"].is_object() {
        Filter::read(w.cx, kind, &a["filter"])?;
        let list = |k: &str| a["filter"][k].as_array().cloned().unwrap_or_default();
        data["filter"] = json!({ "quick": list("quick"), "any": list("any") });
    }
    let is_field = |k: &Value| k.as_str().is_some_and(|k| fields::get(kind, k).is_some());
    for key in ["columns", "pins"] {
        if let Some(all) = a[key].as_array() {
            if !all.iter().all(is_field) || (key == "columns" && all.is_empty()) {
                return bad(key, "bad.choice");
            }
            data[key] = json!(all);
        }
    }
    let sort = if a["sort"].is_object() { json!([a["sort"]]) } else { a["sort"].clone() };
    if let Some(all) = sort.as_array() {
        if !all.iter().all(|s| s["key"] == "pos" || is_field(&s["key"])) {
            return bad("sort", "bad.choice");
        }
        data["sort"] = sort;
    }
    if let Some(layout) = a["layout"].as_str().filter(|l| ["table", "board"].contains(l)) {
        data["layout"] = json!(layout);
    }
    Ok(())
}

pub fn order(w: &Work, a: &Value) -> Res<Value> {
    for (pos, id) in ids_of(&a["ids"]).into_iter().enumerate() {
        w.c.execute("UPDATE views SET pos = ?3 WHERE id = ?1 AND kind = ?2", (id, s(a, "kind"), pos as i64))?;
    }
    Ok(json!({}))
}

pub fn remove(w: &Work, a: &Value) -> Res<Value> {
    let id = id_of(a, "id")?;
    if db::count(w.c, "SELECT count(*) FROM views WHERE id = ?1 AND builtin = 'all'", [id])? > 0 {
        return Err(user("error.view_all").into());
    }
    w.c.execute("DELETE FROM views WHERE id = ?1", [id])?;
    Ok(json!({}))
}
