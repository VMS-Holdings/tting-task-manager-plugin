//! The lists the person picks from, the choices for causes, kept filters and preferences.
use crate::common::{Cx, choice, id, minor, text, units, PRICE};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::Row;
use plugin_kit::serde_json::{Map, Value, json};
use std::collections::HashMap;

pub const LISTS: &[&str] = &["people", "locations", "vendors", "categories", "part_types", "asset_types", "reasons"];
const KINDS: &[&str] = &["category", "problem", "failure", "cause", "remedy"];
const SCREENS: &[&str] = &["requests", "work", "assets", "parts", "orders", "meters", "alerts", "reports", "manage"];
/// Where a name stands: table, column, whether the column is a JSON array of ids.
const PLACES: &[(&str, &str, bool)] = &[
    ("requests", "person_id", false),
    ("requests", "reviewer_id", false),
    ("requests", "location_id", false),
    ("works", "assignees", true),
    ("works", "by_id", false),
    ("works", "done_by", false),
    ("works", "location_id", false),
    ("works", "vendor_id", false),
    ("works", "categories", true),
    ("work_times", "person_id", false),
    ("work_costs", "person_id", false),
    ("assets", "assignees", true),
    ("assets", "location_id", false),
    ("assets", "vendor_id", false),
    ("assets", "types", true),
    ("asset_status", "by_id", false),
    ("asset_status", "reason_id", false),
    ("parts", "location_id", false),
    ("parts", "vendor_id", false),
    ("parts", "types", true),
    ("orders", "vendor_id", false),
    ("meters", "location_id", false),
    ("names", "team_id", false),
];

pub fn name_save(x: &Cx, a: &Value) -> Rpc {
    let was = match a["id"].as_i64() {
        Some(id) => Some((id, db::one(x.c, "SELECT list FROM names WHERE id = ?1", [id], |r| r.get::<_, String>(0))?.ok_or_else(|| user("error.gone"))?)),
        None => None,
    };
    let list = match &was {
        Some((_, list)) => list.clone(),
        None => choice(a, "list", LISTS)?,
    };
    if was.is_none() || a.get("name").is_some() {
        let name = text(a, "name", 255)?;
        if name.is_empty() {
            return Err(user("bad.name"));
        }
        let twin = find(x, &list, &name)?.filter(|twin| Some(*twin) != was.as_ref().map(|w| w.0));
        if twin.is_some() && list != "people" {
            return Err(user("error.name_there"));
        }
    }
    let id = match was {
        Some((id, _)) => id,
        None => make(x, &list, &text(a, "name", 255)?)?,
    };
    if a.get("name").is_some() {
        let name = text(a, "name", 255)?;
        x.c.execute("UPDATE names SET name = ?2 WHERE id = ?1", (id, &name))?;
        x.c.execute("UPDATE asset_status SET reason = ?2 WHERE reason_id = ?1", (id, &name))?;
    }
    for key in ["contact", "phone", "mail", "note"] {
        if a.get(key).is_some() {
            let max = if key == "note" { 2000 } else { 255 };
            x.c.execute(&format!("UPDATE names SET {key} = ?2 WHERE id = ?1"), (id, text(a, key, max)?))?;
        }
    }
    if let Some(team) = a["team"].as_bool().filter(|_| list == "people") {
        x.c.execute("UPDATE names SET team = ?2 WHERE id = ?1", (id, team))?;
        if !team {
            x.c.execute("UPDATE names SET team_id = NULL WHERE team_id = ?1", [id])?;
        }
    }
    if a.get("team_id").is_some() && list == "people" {
        let team = one(x, a, "team_id", "people")?;
        let is_team = db::count(x.c, "SELECT count(*) FROM names WHERE id = ?1 AND team = 1 AND id <> ?2", (team, id))? == 1;
        if team.is_some() && !is_team {
            return Err(user("bad.team_id"));
        }
        x.c.execute("UPDATE names SET team_id = ?2 WHERE id = ?1", (id, team))?;
    }
    x.c.execute("UPDATE names SET team_id = NULL WHERE id = ?1 AND team = 1", [id])?;
    if let Some(critical) = a["critical"].as_bool().filter(|_| list == "part_types") {
        x.c.execute("UPDATE names SET critical = ?2 WHERE id = ?1", (id, critical))?;
    }
    Ok(json!({ "id": id }))
}

pub fn name_delete(x: &Cx, a: &Value) -> Rpc {
    let id = id(a, "id")?;
    let list: String = db::one(x.c, "SELECT list FROM names WHERE id = ?1", [id], |r| r.get(0))?.ok_or_else(|| user("error.gone"))?;
    // A part always lies somewhere, so the parts of a location move to the storeroom.
    if list == "locations" && db::count(x.c, "SELECT count(*) FROM parts WHERE location_id = ?1", [id])? > 0 {
        let storeroom = find_or_make(x, "locations", &x.t("first.storeroom", &[]))?;
        if storeroom == id {
            return Err(user("error.storeroom_used"));
        }
        x.c.execute("UPDATE parts SET location_id = ?2 WHERE location_id = ?1", (id, storeroom))?;
    }
    x.c.execute("UPDATE asset_status SET reason = '' WHERE reason_id = ?1", [id])?;
    for (table, column, many) in PLACES {
        if (*table, *column) == ("parts", "location_id") {
            continue;
        }
        if *many {
            let sql = format!(
                "UPDATE {table} SET {column} = (SELECT json_group_array(value) FROM json_each({table}.{column}) WHERE value <> ?1)
                 WHERE EXISTS (SELECT 1 FROM json_each({table}.{column}) WHERE value = ?1)"
            );
            x.c.execute(&sql, [id])?;
        } else {
            x.c.execute(&format!("UPDATE {table} SET {column} = NULL WHERE {column} = ?1"), [id])?;
        }
    }
    x.c.execute("UPDATE story SET by_id = NULL WHERE by_id = ?1", [id])?;
    x.c.execute("DELETE FROM names WHERE id = ?1", [id])?;
    let mut prefs = db::setting(x.c, "prefs")?;
    if prefs["me"].as_i64() == Some(id) {
        prefs["me"] = Value::Null;
        db::put_setting(x.c, "prefs", &prefs)?;
    }
    Ok(json!({ "id": id }))
}

pub fn choice_save(x: &Cx, a: &Value) -> Rpc {
    let name = text(a, "name", 255)?;
    if name.is_empty() {
        return Err(user("bad.name"));
    }
    if let Some(id) = a["id"].as_i64() {
        if x.c.execute("UPDATE cause_choices SET name = ?2 WHERE id = ?1", (id, &name))? == 0 {
            return Err(user("error.gone"));
        }
        return Ok(json!({ "id": id }));
    }
    let kind = choice(a, "kind", KINDS)?;
    let parent = a["parent"].as_i64().filter(|_| kind != "category");
    let there = db::count(x.c, "SELECT count(*) FROM cause_choices WHERE id = ?1 AND kind = 'category'", [parent])? == 1;
    if kind != "category" && !there {
        return Err(user("bad.parent"));
    }
    choose(x, parent, &kind, &name).map(|id| json!({ "id": id }))
}

fn choose(x: &Cx, parent: Option<i64>, kind: &str, name: &str) -> Out<i64> {
    let sql = "INSERT INTO cause_choices (parent_id, kind, name, seq) VALUES (?1, ?2, ?3, (SELECT coalesce(max(seq), 0) + 1 FROM cause_choices)) RETURNING id";
    Ok(x.c.query_row(sql, (parent, kind, name), |r| r.get(0))?)
}

pub fn choice_delete(x: &Cx, a: &Value) -> Rpc {
    let id = id(a, "id")?;
    x.c.execute("DELETE FROM cause_choices WHERE parent_id = ?1", [id])?;
    if x.c.execute("DELETE FROM cause_choices WHERE id = ?1", [id])? == 0 {
        return Err(user("error.gone"));
    }
    Ok(json!({ "id": id }))
}

/// The fields a saved filter of the works may have, each with what is chosen in it.
pub const FILTER: &[&str] = &["assignee", "due", "priority", "asset", "status", "kind", "location", "category", "ready"];

fn is_filter(v: &Value) -> bool {
    v.as_object().is_some_and(|o| o.iter().all(|(k, v)| FILTER.contains(&k.as_str()) && v.as_array().is_some_and(|l| l.iter().all(|x| x.is_i64() || x.is_string()))))
}

pub fn view_save(x: &Cx, a: &Value) -> Rpc {
    let name = text(a, "name", 255)?;
    if name.is_empty() {
        return Err(user("bad.name"));
    }
    let filter = a["filter"].to_string();
    if !is_filter(&a["filter"]) || filter.len() > 20_000 {
        return Err(user("bad.filter"));
    }
    let id = match a["id"].as_i64() {
        Some(id) if x.c.execute("UPDATE views SET name = ?2, filter = ?3 WHERE id = ?1", (id, &name, &filter))? == 0 => return Err(user("error.gone")),
        Some(id) => id,
        None => x.c.query_row("INSERT INTO views (name, filter) VALUES (?1, ?2) RETURNING id", (&name, &filter), |r| r.get(0))?,
    };
    Ok(json!({ "id": id }))
}

pub fn view_delete(x: &Cx, a: &Value) -> Rpc {
    let id = id(a, "id")?;
    if x.c.execute("DELETE FROM views WHERE id = ?1", [id])? == 0 { Err(user("error.gone")) } else { Ok(json!({ "id": id })) }
}

pub fn prefs_save(x: &Cx, a: &Value) -> Rpc {
    let mut kept = db::setting(x.c, "prefs")?;
    if !kept.is_object() {
        kept = json!({});
    }
    if a.get("me").is_some() {
        kept["me"] = json!(one(x, a, "me", "people")?);
    }
    if a.get("currency").is_some() {
        let new = a["currency"].as_str().filter(|c| c.len() == 3 && c.bytes().all(|b| b.is_ascii_uppercase())).ok_or_else(|| user("bad.currency"))?;
        let (from, to) = (minor(&crate::common::prefs(x)?.currency), minor(new));
        if from != to {
            // Amounts are kept in the smallest unit. The number the person sees has to stay when that unit changes.
            x.c.execute("UPDATE work_costs SET amount = CAST(round(amount * 1.0 * ?2 / ?1) AS INTEGER)", (from, to))?;
        }
        kept["currency"] = json!(new);
    }
    if a.get("rate").is_some() {
        if !a["rate"].is_null() && units(&a["rate"], PRICE).is_none_or(|n| n < 0) {
            return Err(user("bad.rate"));
        }
        kept["rate"] = a["rate"].clone();
    }
    for key in ["goal_between", "goal_repair"] {
        if a.get(key).is_some() {
            let hours = if a[key].is_null() { None } else { Some(a[key].as_f64().filter(|n| *n > 0.0 && *n <= 1e6).ok_or_else(|| user(format!("bad.{key}")))?) };
            kept[key] = json!(hours);
        }
    }
    if a.get("notices").is_some() {
        kept["notices"] = json!(a["notices"].as_bool().ok_or_else(|| user("bad.notices"))?);
    }
    if a.get("view").is_some() {
        kept["view"] = json!(choice(a, "view", SCREENS)?);
    }
    db::put_setting(x.c, "prefs", &kept)?;
    Ok(json!({}))
}

// ---------- looking up ----------
fn find(x: &Cx, list: &str, name: &str) -> Out<Option<i64>> {
    let name = name.trim().to_lowercase();
    // SQLite folds only the letters of English.
    let rows = db::all(x.c, "SELECT id, name FROM names WHERE list = ?1 ORDER BY id", [list], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    Ok(rows.into_iter().find(|(_, n)| n.to_lowercase() == name).map(|(id, _)| id))
}

/// Names the person adds come after the ones a new plugin starts with, in the order of the alphabet.
fn make(x: &Cx, list: &str, name: &str) -> Out<i64> {
    Ok(x.c.query_row("INSERT INTO names (list, name, seq) VALUES (?1, ?2, 1000) RETURNING id", (list, name), |r| r.get(0))?)
}

/// The id of a name in a list, made when it is not there yet.
pub fn find_or_make(x: &Cx, list: &str, name: &str) -> Out<i64> {
    match find(x, list, name)? {
        Some(id) => Ok(id),
        None => make(x, list, name.trim()),
    }
}

/// Every name of a list by its id.
pub fn all(x: &Cx, list: &str) -> Out<HashMap<i64, String>> {
    Ok(db::all(x.c, "SELECT id, name FROM names WHERE list = ?1", [list], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect())
}

/// The id at `key`, null for none. One that is not in the list is `bad.<key>`.
pub fn one(x: &Cx, a: &Value, key: &str, list: &str) -> Out<Option<i64>> {
    if a[key].is_null() {
        return Ok(None);
    }
    let bad = || user(format!("bad.{key}"));
    let id = a[key].as_i64().ok_or_else(bad)?;
    if db::count(x.c, "SELECT count(*) FROM names WHERE id = ?1 AND list = ?2", (id, list))? == 0 { Err(bad()) } else { Ok(Some(id)) }
}

/// The ids at `key`, null for none.
pub fn many(x: &Cx, a: &Value, key: &str, list: &str) -> Out<Vec<i64>> {
    let ids = crate::common::ids(&a[key]);
    let there = all(x, list)?;
    let sound = a[key].is_null() || a[key].as_array().is_some_and(|v| v.iter().all(Value::is_i64));
    if sound && ids.iter().all(|id| there.contains_key(id)) { Ok(ids) } else { Err(user(format!("bad.{key}"))) }
}

/// Names as a text for the record of what changed: it stays readable after the name is deleted.
pub fn words(x: &Cx, ids: &[i64]) -> Out<String> {
    let mut out = vec![];
    for id in ids {
        out.extend(db::one(x.c, "SELECT name FROM names WHERE id = ?1", [id], |r| r.get::<_, String>(0))?);
    }
    Ok(out.join(", "))
}

pub fn word(x: &Cx, id: Option<i64>) -> Out<String> {
    words(x, id.as_slice())
}

/// `names` of `state`.
pub fn lists(x: &Cx) -> Rpc {
    let places: Vec<String> = PLACES
        .iter()
        .map(|(table, column, many)| {
            if *many { format!("SELECT j.value AS id FROM {table}, json_each({table}.{column}) j") } else { format!("SELECT {column} AS id FROM {table} WHERE {column} IS NOT NULL") }
        })
        .collect();
    let sql = format!("SELECT id, count(*) FROM ({}) GROUP BY id", places.join(" UNION ALL "));
    let uses: HashMap<i64, i64> = db::all(x.c, &sql, [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
    let mut out: Map<String, Value> = LISTS.iter().map(|l| (l.to_string(), json!([]))).collect();
    let sql = "SELECT list, id, name, team, team_id, critical, contact, phone, mail, note FROM names ORDER BY seq, name COLLATE NOCASE, id";
    let row = |r: &Row| -> plugin_kit::rusqlite::Result<(String, Value)> {
        let id: i64 = r.get(1)?;
        let row = json!({
            "id": id, "name": r.get::<_, String>(2)?, "team": r.get::<_, bool>(3)?, "team_id": r.get::<_, Option<i64>>(4)?, "critical": r.get::<_, bool>(5)?,
            "contact": r.get::<_, String>(6)?, "phone": r.get::<_, String>(7)?, "mail": r.get::<_, String>(8)?, "note": r.get::<_, String>(9)?,
            "uses": uses.get(&id).copied().unwrap_or(0),
        });
        Ok((r.get(0)?, row))
    };
    for (list, name) in db::all(x.c, sql, [], row)? {
        if let Some(rows) = out.get_mut(&list).and_then(Value::as_array_mut) {
            rows.push(name);
        }
    }
    Ok(Value::Object(out))
}

/// `causes` of `state`.
pub fn choices(x: &Cx) -> Rpc {
    let sql = "SELECT id, parent_id, kind, name FROM cause_choices ORDER BY seq, id";
    let rows = db::all(x.c, sql, [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))?;
    let under = |parent: i64, kind: &str| -> Vec<Value> {
        rows.iter().filter(|r| r.1 == Some(parent) && r.2 == kind).map(|r| json!({ "id": r.0, "name": r.3 })).collect()
    };
    let category = |r: &(i64, Option<i64>, String, String)| {
        json!({ "id": r.0, "name": r.3, "problems": under(r.0, "problem"), "failures": under(r.0, "failure"), "causes": under(r.0, "cause"), "remedies": under(r.0, "remedy") })
    };
    Ok(rows.iter().filter(|r| r.2 == "category").map(category).collect())
}

pub fn views(x: &Cx) -> Rpc {
    let sql = "SELECT id, name, filter FROM views ORDER BY name COLLATE NOCASE, id";
    let rows = db::all(x.c, sql, [], |r| {
        let filter: String = r.get(2)?;
        Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "filter": plugin_kit::serde_json::from_str::<Value>(&filter).unwrap_or_default() }))
    })?;
    Ok(json!(rows))
}

/// The kinds of causes, the reasons, the part type "critical" and the storeroom a new plugin starts with, in the person's language. Once.
pub fn first(x: &Cx) -> Out<()> {
    if !db::setting(x.c, "first")?.is_null() {
        return Ok(());
    }
    let words = |key: &str| -> Vec<String> { x.t(key, &[]).split('|').map(|w| w.trim().to_string()).filter(|w| !w.is_empty()).collect() };
    let add = "INSERT INTO names (list, name, critical, seq) VALUES (?1, ?2, ?3, ?4)";
    x.c.execute(add, ("part_types", x.t("first.critical", &[]), true, 1))?;
    x.c.execute(add, ("locations", x.t("first.storeroom", &[]), false, 1))?;
    for (n, reason) in words("first.reasons").iter().enumerate() {
        x.c.execute(add, ("reasons", reason, false, n as i64 + 1))?;
    }
    for of in ["mechanical", "electrical", "fluid", "surroundings", "handling"] {
        let category = choose(x, None, "category", &x.t(&format!("first.{of}.name"), &[]))?;
        for (kind, key) in [("problem", "problems"), ("failure", "failures"), ("cause", "causes"), ("remedy", "remedies")] {
            for name in words(&format!("first.{of}.{key}")) {
                choose(x, Some(category), kind, &name)?;
            }
        }
    }
    // Kept from the start: amounts would be read in another unit if the currency followed a later change of language.
    if db::setting(x.c, "prefs")?.is_null() {
        db::put_setting(x.c, "prefs", &json!({ "currency": crate::common::prefs(x)?.currency }))?;
    }
    db::put_setting(x.c, "first", &json!(true))?;
    Ok(())
}
