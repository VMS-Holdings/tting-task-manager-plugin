//! Machines, their states over time and how they stand under each other.
pub use crate::art::art;
use crate::common::{Cx, DAY, choice, day_of, id, ids, plus, prefs, start_of, text};
use crate::{files, names, state, story};
use chrono::Datelike;
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::Row;
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

pub const ARTS: &[&str] = &["", "motor", "pump", "conveyor", "compressor", "forklift", "press", "tool", "belt", "bolt", "filter", "bearing", "oil", "sensor", "other"];
const STATES: &[&str] = &["up", "down", "off"];
const LEVELS: usize = 5;

#[derive(Clone, Default)]
struct Asset {
    id: i64,
    version: i64,
    name: String,
    code: String,
    about: String,
    location: Option<i64>,
    criticality: String,
    serial: String,
    year: Option<i64>,
    maker: String,
    model: String,
    types: Vec<i64>,
    assignees: Vec<i64>,
    vendor: Option<i64>,
    parent: Option<i64>,
    art: String,
    simple_fixes: bool,
}

fn load(x: &Cx, id: i64) -> Out<Option<Asset>> {
    let sql = "SELECT id, version, name, code, about, location_id, criticality, serial, year, maker, model, types, assignees, vendor_id, parent_id, art, simple_fixes
               FROM assets WHERE id = ?1 AND deleted IS NULL";
    Ok(db::one(x.c, sql, [id], |r| {
        Ok(Asset {
            id: r.get(0)?,
            version: r.get(1)?,
            name: r.get(2)?,
            code: r.get(3)?,
            about: r.get(4)?,
            location: r.get(5)?,
            criticality: r.get(6)?,
            serial: r.get(7)?,
            year: r.get(8)?,
            maker: r.get(9)?,
            model: r.get(10)?,
            types: crate::common::kept_ids(&r.get::<_, String>(11)?),
            assignees: crate::common::kept_ids(&r.get::<_, String>(12)?),
            vendor: r.get(13)?,
            parent: r.get(14)?,
            art: r.get(15)?,
            simple_fixes: r.get(16)?,
        })
    })?)
}

/// The asset at `key`, null for none. One that was deleted may stay where it was.
pub fn pick(x: &Cx, a: &Value, key: &str, was: Option<i64>) -> Out<Option<i64>> {
    if a[key].is_null() {
        return Ok(None);
    }
    let bad = || user(format!("bad.{key}"));
    let id = a[key].as_i64().ok_or_else(bad)?;
    let there = db::count(x.c, "SELECT count(*) FROM assets WHERE id = ?1 AND deleted IS NULL", [id])? > 0;
    if there || Some(id) == was { Ok(Some(id)) } else { Err(bad()) }
}

/// The asset when it is still there, else none: new records do not begin with a deleted one.
pub fn living(x: &Cx, id: Option<i64>) -> Out<Option<i64>> {
    Ok(db::one(x.c, "SELECT id FROM assets WHERE id = ?1 AND deleted IS NULL", [id], |r| r.get(0))?)
}

pub fn name(x: &Cx, id: Option<i64>) -> Out<String> {
    Ok(db::one(x.c, "SELECT name FROM assets WHERE id = ?1", [id], |r| r.get(0))?.unwrap_or_default())
}

pub fn location(x: &Cx, id: Option<i64>) -> Out<Option<i64>> {
    Ok(db::one(x.c, "SELECT location_id FROM assets WHERE id = ?1", [id], |r| r.get(0))?.flatten())
}

/// The drawing of every asset, also of the deleted ones that old work still names.
pub fn arts(x: &Cx) -> Out<HashMap<i64, String>> {
    let types = names::all(x, "asset_types")?;
    let rows = db::all(x.c, "SELECT id, art, name, types FROM assets", [], |r| Ok((r.get(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))?;
    Ok(rows.into_iter().map(|(id, own, name, kinds)| (id, art(&own, &words(&name, &kinds, &types)))).collect())
}

fn words(name: &str, kinds: &str, types: &HashMap<i64, String>) -> String {
    let kinds: Vec<&str> = crate::common::kept_ids(kinds).iter().filter_map(|id| types.get(id)).map(String::as_str).collect();
    format!("{name}\n{}", kinds.join("\n"))
}

/// Who stands under whom, without the deleted ones.
pub fn parents(x: &Cx) -> Out<HashMap<i64, Option<i64>>> {
    Ok(db::all(x.c, "SELECT id, parent_id FROM assets WHERE deleted IS NULL", [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect())
}

/// The assets above one, the nearest first.
pub fn above(parents: &HashMap<i64, Option<i64>>, id: i64) -> Vec<i64> {
    let mut out: Vec<i64> = vec![];
    let mut at = id;
    while let Some(up) = parents.get(&at).copied().flatten().filter(|up| parents.contains_key(up) && *up != id && !out.contains(up)) {
        out.push(up);
        at = up;
    }
    out
}

/// The assets below one, each after the one above it.
pub fn below(parents: &HashMap<i64, Option<i64>>, id: i64) -> Vec<i64> {
    let mut out = vec![id];
    let mut n = 0;
    while n < out.len() {
        let next: Vec<i64> = parents.iter().filter(|(k, up)| **up == Some(out[n]) && !out.contains(k)).map(|(k, _)| *k).collect();
        out.extend(next);
        n += 1;
    }
    out.remove(0);
    out
}

fn may_stand_under(x: &Cx, id: Option<i64>, parent: i64) -> Out<()> {
    let parents = parents(x)?;
    let under = id.map(|id| below(&parents, id)).unwrap_or_default();
    if Some(parent) == id || under.contains(&parent) {
        return Err(user("bad.parent"));
    }
    let own_level = above(&parents, parent).len() + 2;
    let deepest = under.iter().map(|u| above(&parents, *u).iter().position(|up| Some(*up) == id).unwrap_or(0) + 1).max().unwrap_or(0);
    if own_level + deepest > LEVELS { Err(user("error.too_deep")) } else { Ok(()) }
}

fn take(x: &Cx, a: &Value, m: &mut Asset) -> Out<()> {
    let given = |key: &str| a.get(key).is_some();
    if given("name") || m.id == 0 {
        m.name = text(a, "name", 255)?;
        if m.name.is_empty() {
            return Err(user("bad.name"));
        }
    }
    if given("code") && !text(a, "code", 100)?.is_empty() {
        m.code = text(a, "code", 100)?;
        let taken = db::count(x.c, "SELECT count(*) FROM assets WHERE code = ?1 COLLATE NOCASE AND id <> ?2", (&m.code, m.id))? > 0;
        if taken {
            return Err(user("bad.code"));
        }
    }
    for (key, max, field) in
        [("about", 4000, &mut m.about), ("serial", 255, &mut m.serial), ("maker", 255, &mut m.maker), ("model", 255, &mut m.model)]
    {
        if given(key) {
            *field = text(a, key, max)?;
        }
    }
    if given("location") {
        m.location = names::one(x, a, "location", "locations")?;
    }
    if given("vendor") {
        m.vendor = names::one(x, a, "vendor", "vendors")?;
    }
    if given("types") {
        m.types = names::many(x, a, "types", "asset_types")?;
    }
    if given("assignees") {
        m.assignees = names::many(x, a, "assignees", "people")?;
    }
    if given("criticality") {
        m.criticality = choice(a, "criticality", &["critical", "important", "normal"])?;
    }
    if given("year") {
        m.year = if a["year"].is_null() { None } else { Some(a["year"].as_i64().filter(|y| (1800..=2200).contains(y)).ok_or_else(|| user("bad.year"))?) };
    }
    if given("art") {
        m.art = if a["art"].is_null() { String::new() } else { choice(a, "art", ARTS)? };
    }
    if given("simple_fixes") {
        m.simple_fixes = a["simple_fixes"].as_bool().ok_or_else(|| user("bad.simple_fixes"))?;
    }
    if given("parent") {
        let parent = pick(x, a, "parent", None)?;
        if let Some(up) = parent.filter(|_| parent != m.parent) {
            may_stand_under(x, Some(m.id).filter(|id| *id != 0), up)?;
        }
        m.parent = parent;
    }
    Ok(())
}

fn shown(x: &Cx, m: &Asset) -> Out<Vec<(&'static str, Value, bool)>> {
    Ok(vec![
        ("name", json!(m.name), true),
        ("code", json!(m.code), true),
        ("location", json!(names::word(x, m.location)?), true),
        ("criticality", json!(m.criticality), true),
        ("parent", json!(name(x, m.parent)?), true),
        ("serial", json!(m.serial), true),
        ("year", json!(m.year), true),
        ("maker", json!(m.maker), true),
        ("model", json!(m.model), true),
        ("types", json!(names::words(x, &m.types)?), true),
        ("assignees", json!(names::words(x, &m.assignees)?), true),
        ("vendor", json!(names::word(x, m.vendor)?), true),
        ("simple_fixes", json!(m.simple_fixes), true),
        ("about", json!(m.about), false),
        ("art", json!(m.art), false),
    ])
}

pub fn save(x: &Cx, a: &Value) -> Rpc {
    let mut m = Asset { criticality: "normal".into(), ..Asset::default() };
    if let Some(id) = a["id"].as_i64() {
        let Some(old) = load(x, id)? else { return Ok(json!({ "gone": true })) };
        if let Some(clash) = state::clash(x, a, "asset", id, old.version)? {
            return Ok(clash);
        }
        m = old.clone();
        take(x, a, &mut m)?;
        let (before, after) = (shown(x, &old)?, shown(x, &m)?);
        story::tell_changes(x, "asset", id, &before, &after)?;
    } else {
        take(x, a, &mut m)?;
        while m.code.is_empty() {
            let code = format!("EQ-{:04}", x.number("asset")?);
            if db::count(x.c, "SELECT count(*) FROM assets WHERE code = ?1 COLLATE NOCASE", [&code])? == 0 {
                m.code = code;
            }
        }
        m.id = x.c.query_row("INSERT INTO assets (name, code, created, updated) VALUES (?1, ?2, ?3, ?3) RETURNING id", (&m.name, &m.code, x.now), |r| r.get(0))?;
        story::tell(x, "asset", m.id, "made", json!({}))?;
    }
    x.c.execute(
        "UPDATE assets SET version = version + 1, name = ?2, code = ?3, about = ?4, location_id = ?5, criticality = ?6, serial = ?7, year = ?8, maker = ?9, updated = ?10 WHERE id = ?1",
        (m.id, &m.name, &m.code, &m.about, m.location, &m.criticality, &m.serial, m.year, &m.maker, x.now),
    )?;
    x.c.execute(
        "UPDATE assets SET model = ?2, types = ?3, assignees = ?4, vendor_id = ?5, parent_id = ?6, art = ?7, simple_fixes = ?8 WHERE id = ?1",
        (m.id, &m.model, json!(m.types).to_string(), json!(m.assignees).to_string(), m.vendor, m.parent, &m.art, m.simple_fixes),
    )?;
    let is_new = a["id"].is_null();
    if story::set_files(x, "asset", m.id, &a["files"])? && !is_new {
        story::tell(x, "asset", m.id, "changed", json!({ "field": "files", "from": null, "to": null }))?;
    }
    if set_parts(x, m.id, &a["parts"])? && !is_new {
        story::tell(x, "asset", m.id, "changed", json!({ "field": "parts", "from": null, "to": null }))?;
    }
    first_or_other_state(x, m.id, a, is_new)?;
    Ok(json!({ "id": m.id }))
}

/// The state a form was saved with. One that is the same as now is no new entry.
fn first_or_other_state(x: &Cx, asset: i64, a: &Value, is_new: bool) -> Out<()> {
    let mut entry = if a["state"].is_null() { Entry { state: "up".into(), since: moment(x, a, "since")?, ..Entry::default() } } else { entry(x, a)? };
    if is_new {
        return put(x, asset, &entry);
    }
    if a["state"].is_null() {
        return Ok(());
    }
    let now = current(x, asset)?;
    if now.as_ref().is_some_and(|n| n.state == entry.state && n.planned == entry.planned && n.reason_id == entry.reason_id) {
        return Ok(());
    }
    if a["since"].is_null() {
        entry.since = entry.since.max(now.map_or(0, |n| n.since + 1));
    } else if at(x, asset, entry.since)?.is_some() {
        return Err(user("bad.since"));
    }
    put(x, asset, &entry)
}

/// Makes `given` the parts that go with an asset. The parts keep the list.
fn set_parts(x: &Cx, asset: i64, given: &Value) -> Out<bool> {
    if given.is_null() {
        return Ok(false);
    }
    let wanted = ids(given);
    let mut changed = false;
    for (part, list) in db::all(x.c, "SELECT id, assets FROM parts WHERE deleted IS NULL", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
        let mut list = crate::common::kept_ids(&list);
        let (is, should) = (list.contains(&asset), wanted.contains(&part));
        if is == should {
            continue;
        }
        if should { list.push(asset) } else { list.retain(|a| *a != asset) }
        x.c.execute("UPDATE parts SET assets = ?2, updated = ?3, version = version + 1 WHERE id = ?1", (part, json!(list).to_string(), x.now))?;
        changed = true;
    }
    Ok(changed)
}

// ---------- states ----------
#[derive(Clone, Default)]
struct Entry {
    id: i64,
    state: String,
    planned: Option<bool>,
    reason_id: Option<i64>,
    reason: String,
    since: i64,
    note: String,
    by: Option<i64>,
}

fn moment(x: &Cx, a: &Value, key: &str) -> Out<i64> {
    match &a[key] {
        Value::Null => Ok(x.now),
        v => v.as_i64().filter(|at| (0..=x.now).contains(at)).ok_or_else(|| user(format!("bad.{key}"))),
    }
}

fn entry(x: &Cx, a: &Value) -> Out<Entry> {
    let state = choice(a, "state", STATES)?;
    let down = state == "down";
    let planned = if down { Some(a["planned"].as_bool().ok_or_else(|| user("bad.planned"))?) } else { None };
    let reason_id = if down { names::one(x, a, "reason", "reasons")? } else { None };
    Ok(Entry { state, planned, reason: names::word(x, reason_id)?, reason_id, since: moment(x, a, "since")?, note: text(a, "note", 2000)?, ..Entry::default() })
}

const ENTRY: &str = "SELECT id, state, planned, reason_id, reason, since, note, by_id FROM asset_status";

fn read_entry(r: &Row) -> plugin_kit::rusqlite::Result<Entry> {
    Ok(Entry { id: r.get(0)?, state: r.get(1)?, planned: r.get(2)?, reason_id: r.get(3)?, reason: r.get(4)?, since: r.get(5)?, note: r.get(6)?, by: r.get(7)? })
}

fn current(x: &Cx, asset: i64) -> Out<Option<Entry>> {
    Ok(db::one(x.c, &format!("{ENTRY} WHERE asset_id = ?1 ORDER BY since DESC LIMIT 1"), [asset], read_entry)?)
}

fn at(x: &Cx, asset: i64, since: i64) -> Out<Option<Entry>> {
    Ok(db::one(x.c, &format!("{ENTRY} WHERE asset_id = ?1 AND since = ?2"), (asset, since), read_entry)?)
}

/// Keeps a state from its moment on, in place of one at the same moment. The entries after it stay as they are.
fn put(x: &Cx, asset: i64, e: &Entry) -> Out<()> {
    // The "runs" a machine starts with only says when it was written in: anything known about an earlier time takes its place.
    x.c.execute(
        "DELETE FROM asset_status WHERE asset_id = ?1 AND state = 'up' AND note = '' AND since = created AND since > ?2 AND (SELECT count(*) FROM asset_status WHERE asset_id = ?1) = 1",
        (asset, e.since),
    )?;
    x.c.execute(
        "INSERT INTO asset_status (asset_id, state, planned, reason_id, reason, since, note, by_id, created) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT (asset_id, since) DO UPDATE SET state = excluded.state, planned = excluded.planned, reason_id = excluded.reason_id, reason = excluded.reason,
           note = excluded.note, by_id = excluded.by_id, created = excluded.created",
        (asset, &e.state, e.planned, e.reason_id, &e.reason, e.since, &e.note, prefs(x)?.me, x.now),
    )?;
    tell_state(x, asset, "state", e)
}

fn tell_state(x: &Cx, asset: i64, what: &str, e: &Entry) -> Out<()> {
    story::tell(x, "asset", asset, what, json!({ "state": e.state, "planned": e.planned, "reason_text": e.reason, "since": e.since }))
}

/// The stop that is told together with a request.
pub fn stop(x: &Cx, asset: Option<i64>, a: &Value) -> Out<()> {
    let asset = asset.ok_or_else(|| user("bad.asset"))?;
    let e = entry(x, &json!({ "state": "down", "planned": a["planned"], "reason": a["reason"], "since": a["since"] }))?;
    if at(x, asset, e.since)?.is_some() {
        return Err(user("bad.since"));
    }
    put(x, asset, &e)
}

/// Running again when a work is done. Nothing happens to a machine that is not stopped.
pub fn run_again(x: &Cx, asset: i64) -> Out<()> {
    match current(x, asset)? {
        Some(e) if e.state == "down" => put(x, asset, &Entry { state: "up".into(), since: x.now.max(e.since + 1), ..Entry::default() }),
        _ => Ok(()),
    }
}

pub fn status(x: &Cx, a: &Value) -> Rpc {
    let id = id(a, "id")?;
    load(x, id)?.ok_or_else(|| user("error.gone"))?;
    let e = entry(x, a)?;
    let mut all = vec![id];
    if a["children"] == true {
        all.extend(below(&parents(x)?, id));
    }
    for asset in &all {
        if a["replace"] != true && at(x, *asset, e.since)?.is_some() {
            return Ok(json!({ "same": true }));
        }
    }
    for asset in &all {
        put(x, *asset, &e)?;
    }
    Ok(json!({ "id": id }))
}

pub fn status_delete(x: &Cx, a: &Value) -> Rpc {
    let id = id(a, "id")?;
    let asset: i64 = db::one(x.c, "SELECT asset_id FROM asset_status WHERE id = ?1", [id], |r| r.get(0))?.ok_or_else(|| user("error.gone"))?;
    if db::count(x.c, "SELECT count(*) FROM asset_status WHERE asset_id = ?1", [asset])? < 2 {
        return Err(user("error.status_last"));
    }
    let e = db::one(x.c, &format!("{ENTRY} WHERE id = ?1"), [id], read_entry)?.unwrap_or_default();
    x.c.execute("DELETE FROM asset_status WHERE id = ?1", [id])?;
    tell_state(x, asset, "state_removed", &e)?;
    Ok(json!({ "id": id }))
}

pub fn delete(x: &Cx, a: &Value) -> Rpc {
    for id in ids(&a["ids"]) {
        let m = load(x, id)?.ok_or_else(|| user("error.gone"))?;
        let children = db::all(x.c, "SELECT id FROM assets WHERE parent_id = ?1 AND deleted IS NULL", [id], |r| r.get::<_, i64>(0))?;
        for child in children {
            x.c.execute("UPDATE assets SET parent_id = ?2, version = version + 1, updated = ?3 WHERE id = ?1", (child, m.parent, x.now))?;
            story::tell(x, "asset", child, "moved_up", json!({ "name": m.name }))?;
        }
        x.c.execute("UPDATE assets SET deleted = ?2, updated = ?2 WHERE id = ?1", (id, x.now))?;
        story::tell(x, "asset", id, "deleted", json!({}))?;
    }
    Ok(json!({}))
}

pub fn restore(x: &Cx, a: &Value) -> Rpc {
    for id in ids(&a["ids"]) {
        let sql = "UPDATE assets SET deleted = NULL, updated = ?2 WHERE id = ?1 AND deleted IS NOT NULL RETURNING parent_id";
        let parent: Option<i64> = db::one(x.c, sql, (id, x.now), |r| r.get(0))?.ok_or_else(|| user("error.gone"))?;
        let stands = match parent {
            Some(up) => load(x, up)?.is_some() && may_stand_under(x, Some(id), up).is_ok(),
            None => true,
        };
        if !stands {
            x.c.execute("UPDATE assets SET parent_id = NULL WHERE id = ?1", [id])?;
        }
        story::tell(x, "asset", id, "restored", json!({}))?;
    }
    Ok(json!({}))
}

// ---------- reading ----------
/// Rows for `state`.
pub fn rows(x: &Cx) -> Out<Vec<Value>> {
    rows_of(x, None)
}

fn rows_of(x: &Cx, only: Option<i64>) -> Out<Vec<Value>> {
    let (parents, types, thumbs) = (parents(x)?, names::all(x, "asset_types")?, files::thumbs(x, "asset")?);
    let sql = "SELECT a.id, a.name, a.code, s.state, s.planned, s.reason, s.since, a.criticality, a.location_id, a.types, a.parent_id, a.art, a.sample,
                 (SELECT count(*) FROM works w WHERE w.asset_id = a.id AND w.deleted IS NULL AND w.status IN ('open', 'hold', 'doing'))
               FROM assets a LEFT JOIN asset_status s ON s.asset_id = a.id AND s.since = (SELECT max(since) FROM asset_status WHERE asset_id = a.id)
               WHERE a.deleted IS NULL AND (?1 IS NULL OR a.id = ?1) ORDER BY a.name COLLATE NOCASE, a.id";
    Ok(db::all(x.c, sql, [only], |r| {
        let (id, name, kinds): (i64, String, String) = (r.get(0)?, r.get(1)?, r.get(9)?);
        let parent = r.get::<_, Option<i64>>(10)?.filter(|up| parents.contains_key(up));
        Ok(json!({
            "id": id, "code": r.get::<_, String>(2)?, "state": r.get::<_, Option<String>>(3)?.unwrap_or_else(|| "up".into()), "planned": r.get::<_, Option<bool>>(4)?,
            "reason": r.get::<_, Option<String>>(5)?.unwrap_or_default(), "since": r.get::<_, Option<i64>>(6)?, "criticality": r.get::<_, String>(7)?,
            "location": r.get::<_, Option<i64>>(8)?, "types": crate::common::kept_ids(&kinds), "parent": parent, "depth": above(&parents, id).len(),
            "open_works": r.get::<_, i64>(13)?, "art": art(&r.get::<_, String>(11)?, &words(&name, &kinds, &types)), "thumb": thumbs.get(&id),
            "sample": r.get::<_, bool>(12)?, "name": name,
        }))
    })?)
}

pub fn detail(x: &Cx, id: i64) -> Rpc {
    let (m, mut out) = match (load(x, id)?, rows_of(x, Some(id))?.pop()) {
        (Some(m), Some(row)) => (m, row),
        _ => return Err(user("error.gone")),
    };
    let entries = db::all(x.c, &format!("{ENTRY} WHERE asset_id = ?1 ORDER BY since DESC"), [id], read_entry)?;
    let mut until: Option<i64> = None;
    let mut statuses = vec![];
    for e in &entries {
        statuses.push(json!({ "id": e.id, "state": e.state, "planned": e.planned, "reason_id": e.reason_id, "reason": e.reason, "since": e.since, "until": until,
            "ms": until.unwrap_or(x.now) - e.since, "note": e.note, "by": e.by }));
        until = Some(e.since);
    }
    let month = Sums::of(&spans(x, Some(id), x.now - 30 * DAY, x.now + 1)?);
    let ever = spans(x, Some(id), 0, x.now + 1)?;
    let whole = Sums::of(&ever);
    let since_failure = ever.iter().rposition(|s| s.failure).map(|n| Sums::of(&ever[n..]).up);
    let between = (whole.failures >= 3).then(|| (whole.up + whole.planned) / whole.failures);
    let list = |sql: &str| db::all(x.c, sql, [id], |r| r.get::<_, i64>(0));
    let more = json!({
        "version": m.version, "about": m.about, "serial": m.serial, "year": m.year, "maker": m.maker, "model": m.model, "assignees": m.assignees, "vendor": m.vendor,
        "simple_fixes": m.simple_fixes, "own_art": m.art, "updated": db::count(x.c, "SELECT updated FROM assets WHERE id = ?1", [id])?,
        "children": list("SELECT id FROM assets WHERE parent_id = ?1 AND deleted IS NULL ORDER BY name COLLATE NOCASE, id")?,
        "parts": list("SELECT id FROM parts WHERE deleted IS NULL AND EXISTS (SELECT 1 FROM json_each(parts.assets) WHERE value = ?1) ORDER BY name COLLATE NOCASE, id")?,
        "meters": list("SELECT id FROM meters WHERE asset_id = ?1 ORDER BY name COLLATE NOCASE, id")?,
        "statuses": statuses, "times30": { "up": month.up, "planned": month.planned, "unplanned": month.unplanned, "share": month.share() },
        "since_failure": since_failure, "between": between, "failures": whole.failures,
        "causes": story::causes(x, Some(id), None)?, "qr": files::qr(&m.code), "files": files::of(x, "asset", id)?, "story": story::of(x, "asset", id)?,
    });
    state::add(&mut out, more);
    Ok(out)
}

/// Works made in the last `days` days, in bars of days, weeks or months.
pub fn history(x: &Cx, a: &Value) -> Rpc {
    let asset = id(a, "asset")?;
    let days = a["days"].as_i64().unwrap_or(90).clamp(1, 3660);
    let step = if days <= 31 { "day" } else if days <= 100 { "week" } else { "month" };
    let (today, first) = (x.today(), plus(x.today(), 1 - days));
    let mut bars = vec![];
    let mut from = first;
    while from <= today {
        let next = match step {
            "day" => plus(from, 1),
            // The last week ends today, so the first one takes what is left over.
            "week" => plus(from, if from == first && days % 7 > 0 { days % 7 } else { 7 }),
            _ => from.with_day(1).and_then(|d| d.checked_add_months(chrono::Months::new(1))).unwrap_or(plus(today, 1)),
        }
        .min(plus(today, 1));
        bars.push((from, next, [0_i64; 3]));
        from = next;
    }
    let sql = "SELECT id, created, kind FROM works WHERE asset_id = ?1 AND deleted IS NULL AND created >= ?2 AND created <= ?3 ORDER BY created DESC, id DESC";
    let works = db::all(x.c, sql, (asset, start_of(first), x.now), |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?)))?;
    for (_, created, kind) in &works {
        let day = day_of(*created);
        if let Some(bar) = bars.iter_mut().find(|b| b.0 <= day && day < b.1) {
            bar.2[match kind.as_str() { "reactive" => 0, "preventive" => 1, _ => 2 }] += 1;
        }
    }
    let bars: Vec<Value> = bars
        .iter()
        .map(|(from, next, n)| json!({ "from": from.to_string(), "to": plus(*next, -1).to_string(), "reactive": n[0], "preventive": n[1], "other": n[2] }))
        .collect();
    Ok(json!({ "step": step, "bars": bars, "works": works.iter().map(|w| w.0).collect::<Vec<_>>() }))
}

/// Asset states between two moments, already cut to them: (state, planned, reason, from, to).
#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub asset: i64,
    pub state: String,
    pub planned: bool,
    pub reason: String,
    pub from: i64,
    pub to: i64,
    /// It began here as a breakdown: before it the asset was not in an unplanned stop, and it began within the time asked for.
    pub failure: bool,
}

/// Spans of one asset or of all that are not deleted, by asset and time. The last one runs until now.
pub fn spans(x: &Cx, asset: Option<i64>, from: i64, to: i64) -> Out<Vec<Span>> {
    let sql = "SELECT s.asset_id, s.state, coalesce(s.planned, 0), s.reason, s.since, lead(s.since) OVER one,
                 s.state = 'down' AND s.planned = 0 AND NOT coalesce(lag(s.state = 'down' AND s.planned = 0) OVER one, 0)
               FROM asset_status s JOIN assets a ON a.id = s.asset_id WHERE (?1 IS NULL AND a.deleted IS NULL) OR s.asset_id = ?1
               WINDOW one AS (PARTITION BY s.asset_id ORDER BY s.since) ORDER BY s.asset_id, s.since";
    let end = to.min(x.now);
    let all = db::all(x.c, sql, [asset], |r| {
        let (since, until): (i64, Option<i64>) = (r.get(4)?, r.get(5)?);
        Ok(Span {
            asset: r.get(0)?,
            state: r.get(1)?,
            planned: r.get(2)?,
            reason: r.get(3)?,
            from: since.max(from),
            to: until.unwrap_or(end).min(end),
            failure: r.get::<_, bool>(6)? && since >= from && since < to,
        })
    })?;
    Ok(all.into_iter().filter(|s| s.from < s.to || (s.failure && s.from == s.to)).collect())
}

/// Time in each state, in milliseconds, and the breakdowns.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Sums {
    pub up: i64,
    pub planned: i64,
    pub unplanned: i64,
    pub failures: i64,
}

impl Sums {
    pub fn of(spans: &[Span]) -> Self {
        let mut out = Sums::default();
        for s in spans {
            match (s.state.as_str(), s.planned) {
                ("up", _) => out.up += s.to - s.from,
                ("down", true) => out.planned += s.to - s.from,
                ("down", false) => out.unplanned += s.to - s.from,
                _ => {}
            }
            out.failures += i64::from(s.failure);
        }
        out
    }

    /// Running time in percent with one decimal. Time that is not tracked is left out.
    pub fn share(&self) -> Option<f64> {
        let all = self.up + self.planned + self.unplanned;
        (all > 0).then(|| (self.up as f64 * 1000.0 / all as f64).round() / 10.0)
    }
}
