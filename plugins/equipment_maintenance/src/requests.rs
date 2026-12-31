//! Breakdown requests: written, judged, turned into work, and held against each other.
use crate::common::{Cx, DAY, choice, id, ids, prefs, text};
use crate::{assets, files, names, state, story, works};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

pub const PRIORITIES: &[&str] = &["none", "low", "medium", "high"];

#[derive(Clone, Default)]
struct Request {
    id: i64,
    version: i64,
    number: i64,
    title: String,
    about: String,
    priority: String,
    asset: Option<i64>,
    location: Option<i64>,
    person: Option<i64>,
    contact: String,
    status: String,
    work: Option<i64>,
}

const REQUEST: &str = "SELECT id, version, number, title, about, priority, asset_id, location_id, person_id, contact, status, work_id FROM requests";

fn load(x: &Cx, by: &str, id: i64) -> Out<Option<Request>> {
    Ok(db::one(x.c, &format!("{REQUEST} WHERE {by} = ?1"), [id], |r| {
        Ok(Request {
            id: r.get(0)?,
            version: r.get(1)?,
            number: r.get(2)?,
            title: r.get(3)?,
            about: r.get(4)?,
            priority: r.get(5)?,
            asset: r.get(6)?,
            location: r.get(7)?,
            person: r.get(8)?,
            contact: r.get(9)?,
            status: r.get(10)?,
            work: r.get(11)?,
        })
    })?)
}

fn take(x: &Cx, a: &Value, r: &mut Request) -> Out<()> {
    let given = |key: &str| a.get(key).is_some();
    if given("title") || r.id == 0 {
        r.title = text(a, "title", 255)?;
        if r.title.is_empty() {
            return Err(user("bad.title"));
        }
    }
    if given("about") {
        r.about = text(a, "about", 4000)?;
    }
    if given("contact") {
        r.contact = text(a, "contact", 255)?;
    }
    if given("priority") {
        r.priority = choice(a, "priority", PRIORITIES)?;
    }
    if given("person") {
        r.person = names::one(x, a, "person", "people")?;
    }
    if given("location") {
        r.location = names::one(x, a, "location", "locations")?;
    }
    if given("asset") {
        let asset = assets::pick(x, a, "asset", r.asset)?;
        if asset != r.asset && r.location.is_none() {
            r.location = assets::location(x, asset)?;
        }
        r.asset = asset;
    }
    Ok(())
}

fn shown(x: &Cx, r: &Request) -> Out<Vec<(&'static str, Value, bool)>> {
    Ok(vec![
        ("title", json!(r.title), true),
        ("priority", json!(r.priority), true),
        ("asset", json!(assets::name(x, r.asset)?), true),
        ("location", json!(names::word(x, r.location)?), true),
        ("person", json!(names::word(x, r.person)?), true),
        ("contact", json!(r.contact), true),
        ("about", json!(r.about), false),
    ])
}

/// `rule` is the id of the reading rule that asks for it.
pub fn save(x: &Cx, a: &Value) -> Rpc {
    let mut r = Request { priority: "none".into(), ..Request::default() };
    if let Some(id) = a["id"].as_i64() {
        let Some(old) = load(x, "id", id)? else { return Ok(json!({ "gone": true })) };
        if let Some(clash) = state::clash(x, a, "request", id, old.version)? {
            return Ok(clash);
        }
        if old.status != "pending" {
            return Err(user("error.request_locked"));
        }
        r = old.clone();
        take(x, a, &mut r)?;
        story::tell_changes(x, "request", id, &shown(x, &old)?, &shown(x, &r)?)?;
        if story::set_files(x, "request", id, &a["files"])? {
            story::tell(x, "request", id, "changed", json!({ "field": "files", "from": null, "to": null }))?;
        }
    } else {
        take(x, a, &mut r)?;
        r.number = x.number("request")?;
        // The id is the number: an id SQLite gives out again after a deletion would lead old links to another request.
        r.id = r.number;
        let rule = a["rule"].as_i64();
        x.c.execute("INSERT INTO requests (id, number, title, rule_id, created, updated) VALUES (?1, ?1, ?2, ?3, ?4, ?4)", (r.id, &r.title, rule, x.now))?;
        story::set_files(x, "request", r.id, &a["files"])?;
        story::tell(x, "request", r.id, if rule.is_some() { "made_by_rule" } else { "made" }, json!({}))?;
    }
    x.c.execute(
        "UPDATE requests SET version = version + 1, title = ?2, about = ?3, priority = ?4, asset_id = ?5, location_id = ?6, person_id = ?7, contact = ?8, updated = ?9 WHERE id = ?1",
        (r.id, &r.title, &r.about, &r.priority, r.asset, r.location, r.person, &r.contact, x.now),
    )?;
    if !a["stop"].is_null() {
        assets::stop(x, r.asset, &a["stop"])?;
    }
    Ok(json!({ "id": r.id, "number": r.number }))
}

/// The work that came of it was deleted, so the request can be decided again.
fn lost_work(x: &Cx, r: &Request) -> Out<bool> {
    Ok(db::count(x.c, "SELECT count(*) FROM requests r JOIN works w ON w.id = r.work_id WHERE r.id = ?1 AND w.deleted IS NULL", [r.id])? == 0)
}

/// Makes a work of a request. What `work` does not name is taken from the request.
pub fn approve(x: &Cx, a: &Value) -> Rpc {
    let r = load(x, "id", id(a, "id")?)?.ok_or_else(|| user("error.gone"))?;
    match r.status.as_str() {
        "pending" => {}
        "rejected" if a["again"] == true => {}
        "rejected" => return Err(user("error.request_rejected")),
        "approved" if lost_work(x, &r)? => {}
        _ => return Err(user("error.request_taken")),
    }
    let mut work = json!({ "title": r.title, "about": r.about, "priority": r.priority, "asset": r.asset, "location": r.location });
    let own_files = db::all(x.c, "SELECT id FROM files WHERE kind = 'request' AND of_id = ?1 ORDER BY seq, id", [r.id], |f| f.get::<_, i64>(0))?;
    if !own_files.is_empty() {
        work["files"] = json!(own_files);
    }
    state::add(&mut work, a["work"].clone());
    // The machine of the request may be gone by now. The work then begins without one.
    if work["asset"] == json!(r.asset) {
        work["asset"] = json!(assets::living(x, r.asset)?);
    }
    let made = works::make(x, &work, Some((r.id, r.number)))?;
    let sql = "UPDATE requests SET version = version + 1, status = 'approved', work_id = ?2, reviewer_id = ?3, reason = '', read = 1, updated = ?4 WHERE id = ?1";
    x.c.execute(sql, (r.id, made["id"].as_i64(), prefs(x)?.me, x.now))?;
    story::tell(x, "request", r.id, "approved", json!({ "work": made["id"], "number": made["number"] }))?;
    Ok(json!({ "id": r.id, "work": made["id"], "number": made["number"] }))
}

pub fn decide(x: &Cx, a: &Value) -> Rpc {
    let act = choice(a, "act", &["reject", "cancel"])?;
    let reason = text(a, "reason", 1000)?;
    if reason.is_empty() {
        return Err(user("bad.reason"));
    }
    let r = load(x, "id", id(a, "id")?)?.ok_or_else(|| user("error.gone"))?;
    close(x, &r, if act == "reject" { "rejected" } else { "cancelled" }, &reason)?;
    Ok(json!({ "id": r.id }))
}

fn close(x: &Cx, r: &Request, status: &str, reason: &str) -> Out<()> {
    if r.status != "pending" && !(r.status == "approved" && lost_work(x, r)?) {
        return Err(user("error.request_taken"));
    }
    let sql = "UPDATE requests SET version = version + 1, status = ?2, reason = ?3, reviewer_id = ?4, read = 1, updated = ?5 WHERE id = ?1";
    x.c.execute(sql, (r.id, status, reason, prefs(x)?.me, x.now))?;
    story::tell(x, "request", r.id, status, json!({ "reason": reason }))
}

pub fn read(x: &Cx, a: &Value) -> Rpc {
    let id = id(a, "id")?;
    let read = a["read"].as_bool().unwrap_or(true);
    if x.c.execute("UPDATE requests SET read = ?2 WHERE id = ?1", (id, read))? == 0 { Err(user("error.gone")) } else { Ok(json!({ "id": id })) }
}

pub fn merge(x: &Cx, a: &Value) -> Rpc {
    let keep = load(x, "id", id(a, "keep")?)?.ok_or_else(|| user("error.gone"))?;
    let reject = ids(&a["reject"]);
    if reject.is_empty() || reject.contains(&keep.id) {
        return Err(user("bad.reject"));
    }
    if !matches!(keep.status.as_str(), "pending" | "approved") {
        return Err(user("error.request_taken"));
    }
    let reason = x.t("record.same_as", &[("number", keep.number.to_string())]);
    for id in reject {
        close(x, &load(x, "id", id)?.ok_or_else(|| user("error.gone"))?, "rejected", &reason)?;
    }
    Ok(json!({ "id": keep.id }))
}

pub fn delete(x: &Cx, a: &Value) -> Rpc {
    for id in ids(&a["ids"]) {
        let r = load(x, "id", id)?.ok_or_else(|| user("error.gone"))?;
        x.c.execute("DELETE FROM requests WHERE id = ?1", [id])?;
        story::forget(x, "request", id)?;
        files::attach(x, "request", id, &json!([]))?;
        if let Some(work) = r.work {
            works::remove(x, work)?;
        }
    }
    Ok(json!({}))
}

/// After the work of a request changed: `how` is done, open (again), cancelled, deleted or restored.
pub fn work_changed(x: &Cx, work: i64, number: i64, how: &str, reason: &str) -> Out<()> {
    let Some(r) = load(x, "work_id", work)? else { return Ok(()) };
    let (status, what) = match how {
        "done" => ("done", "work_done"),
        "open" => ("approved", "work_opened"),
        "cancelled" => ("cancelled", "work_cancelled"),
        "deleted" => (r.status.as_str(), "work_deleted"),
        _ => (r.status.as_str(), "work_restored"),
    };
    x.c.execute("UPDATE requests SET version = version + 1, status = ?2, reason = ?3, updated = ?4 WHERE id = ?1", (r.id, status, reason, x.now))?;
    story::tell(x, "request", r.id, what, json!({ "work": work, "number": number }))
}

// ---------- reading ----------
/// Rows for `state`.
pub fn rows(x: &Cx) -> Out<Vec<Value>> {
    let near = similar(x, None)?;
    rows_of(x, None, &near)
}

fn rows_of(x: &Cx, only: Option<i64>, near: &HashMap<i64, Vec<(i64, f64)>>) -> Out<Vec<Value>> {
    let (arts, thumbs) = (assets::arts(x)?, files::thumbs(x, "request")?);
    let sql = "SELECT r.id, r.number, r.title, r.about, r.priority, r.asset_id, r.location_id, r.person_id, r.status, r.work_id, w.number, w.status, r.read, r.created, r.sample
               FROM requests r LEFT JOIN works w ON w.id = r.work_id WHERE ?1 IS NULL OR r.id = ?1 ORDER BY r.created DESC, r.id DESC";
    Ok(db::all(x.c, sql, [only], |r| {
        let (id, asset): (i64, Option<i64>) = (r.get(0)?, r.get(5)?);
        Ok(json!({
            "id": id, "number": r.get::<_, i64>(1)?, "title": r.get::<_, String>(2)?, "about": r.get::<_, String>(3)?, "priority": r.get::<_, String>(4)?, "asset": asset,
            "location": r.get::<_, Option<i64>>(6)?, "person": r.get::<_, Option<i64>>(7)?, "status": r.get::<_, String>(8)?, "work": r.get::<_, Option<i64>>(9)?,
            "work_number": r.get::<_, Option<i64>>(10)?, "work_status": r.get::<_, Option<String>>(11)?, "read": r.get::<_, bool>(12)?, "created": r.get::<_, i64>(13)?,
            "sample": r.get::<_, bool>(14)?, "art": asset.and_then(|a| arts.get(&a)).map_or("request", String::as_str), "thumb": thumbs.get(&id),
            "similar": near.get(&id).map_or(0, Vec::len),
        }))
    })?)
}

pub fn detail(x: &Cx, id: i64) -> Rpc {
    let near = similar(x, Some(id))?;
    let mut out = rows_of(x, Some(id), &near)?.pop().ok_or_else(|| user("error.gone"))?;
    let sql = "SELECT r.version, r.contact, r.reviewer_id, r.reason, r.updated, r.rule_id, r.work_id IS NOT NULL AND (w.id IS NULL OR w.deleted IS NOT NULL)
               FROM requests r LEFT JOIN works w ON w.id = r.work_id WHERE r.id = ?1";
    let more = x.c.query_row(sql, [id], |r| {
        Ok(json!({
            "version": r.get::<_, i64>(0)?, "contact": r.get::<_, String>(1)?, "reviewer": r.get::<_, Option<i64>>(2)?, "reason": r.get::<_, String>(3)?,
            "updated": r.get::<_, i64>(4)?, "rule": r.get::<_, Option<i64>>(5)?, "work_deleted": r.get::<_, bool>(6)?,
        }))
    })?;
    state::add(&mut out, more);
    let mut alike = vec![];
    for (other, score) in near.get(&id).into_iter().flatten() {
        let row = db::one(x.c, "SELECT number, title, asset_id, created FROM requests WHERE id = ?1", [other], |r| {
            Ok(json!({ "id": other, "number": r.get::<_, i64>(0)?, "title": r.get::<_, String>(1)?, "asset": r.get::<_, Option<i64>>(2)?, "created": r.get::<_, i64>(3)?,
                "score": (score * 100.0).round() / 100.0 }))
        })?;
        alike.extend(row);
    }
    state::add(&mut out, json!({ "similar": alike, "files": files::of(x, "request", id)?, "story": story::of(x, "request", id)? }));
    Ok(out)
}

// ---------- alike ----------
/// The letters and digits of a title in overlapping twos, sorted.
pub fn pairs(title: &str) -> Vec<(char, char)> {
    let letters: Vec<char> = title.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
    let mut out: Vec<(char, char)> = letters.windows(2).map(|w| (w[0], w[1])).collect();
    out.sort_unstable();
    out
}

/// Twice the pairs both have, and the pairs of both together: their ratio is how alike two titles are.
pub fn overlap(a: &[(char, char)], b: &[(char, char)]) -> (usize, usize) {
    let (mut i, mut j, mut both) = (0, 0, 0);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => (i, j, both) = (i + 1, j + 1, both + 1),
        }
    }
    (2 * both, a.len() + b.len())
}

struct Title {
    id: i64,
    asset: Option<i64>,
    location: Option<i64>,
    pending: bool,
    fresh: bool,
    pairs: Vec<(char, char)>,
}

/// For every pending request, or for one, the open ones of the last 14 days that may tell of the same breakdown, the most alike first.
fn similar(x: &Cx, only: Option<i64>) -> Out<HashMap<i64, Vec<(i64, f64)>>> {
    let sql = "SELECT r.id, r.title, r.asset_id, r.location_id, r.status = 'pending', r.created >= ?1 FROM requests r LEFT JOIN works w ON w.id = r.work_id
               WHERE r.status = 'pending' OR (r.status = 'approved' AND w.deleted IS NULL AND w.status IN ('open', 'hold', 'doing'))";
    let all = db::all(x.c, sql, [x.now - 14 * DAY], |r| {
        Ok(Title { id: r.get(0)?, asset: r.get(2)?, location: r.get(3)?, pending: r.get(4)?, fresh: r.get(5)?, pairs: pairs(&r.get::<_, String>(1)?) })
    })?;
    let parents = assets::parents(x)?;
    let mut by_asset: HashMap<i64, Vec<&Title>> = HashMap::new();
    let mut by_location: HashMap<i64, Vec<&Title>> = HashMap::new();
    for t in all.iter().filter(|t| t.fresh) {
        if let Some(asset) = t.asset {
            by_asset.entry(asset).or_default().push(t);
        }
        if let Some(location) = t.location {
            by_location.entry(location).or_default().push(t);
        }
    }
    let mut family: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut out = HashMap::new();
    for t in all.iter().filter(|t| t.pending && only.is_none_or(|id| id == t.id)) {
        let mut found: Vec<(i64, f64)> = vec![];
        let mut hold = |other: &Title, least: usize| {
            let (both, sum) = overlap(&t.pairs, &other.pairs);
            if other.id != t.id && both > 0 && both * 10 >= sum * least {
                found.push((other.id, both as f64 / sum as f64));
            }
        };
        if let Some(asset) = t.asset {
            let near = family.entry(asset).or_insert_with(|| [vec![asset], assets::above(&parents, asset), assets::below(&parents, asset)].concat());
            near.iter().filter_map(|a| by_asset.get(a)).flatten().for_each(|other| hold(other, 3));
        }
        let there = t.location.and_then(|l| by_location.get(&l));
        there.into_iter().flatten().filter(|other| t.asset.is_none() || other.asset.is_none()).for_each(|other| hold(other, 6));
        found.sort_by(|a, b| b.1.total_cmp(&a.1).then(b.0.cmp(&a.0)));
        out.insert(t.id, found);
    }
    Ok(out)
}
