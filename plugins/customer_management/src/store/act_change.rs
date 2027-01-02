//! Notes, calls, meetings, messages and tasks: writing them.
use super::acts::acts;
use super::rows::{self, Row};
use super::text::{act_text, filled};
use super::work::{self, Table::Activities, Table::ActivityLinks, bind, fresh_id};
use super::{Res, Work, bad, check, files, id_of, ids_of, int, lite, object, query, records, settings, stop, tasks};
use crate::cx;
use crate::fields::{CALL_OUTCOME, CHANNEL, DIRECTION, MEETING_OUTCOME, PRIORITY, REPEAT_UNIT, TASK_TYPE};
use plugin_kit::db;
use plugin_kit::rpc::{Out, user};
use plugin_kit::rusqlite::params_from_iter;
use plugin_kit::serde_json::{Map, Value, json};

const HOUR: i64 = 3_600_000;
const BODY: usize = 20_000;
const TITLE: usize = 300;
const SUBTYPE: usize = 80;
/// A year before, in minutes.
const REMIND_TOP: i64 = 525_600;
const REPEAT_TOP: i64 = 365;

/// `cols` are columns of `activities` besides the id and the batch.
pub fn insert(w: &Work, cols: &Map<String, Value>) -> Out<i64> {
    let id = fresh_id(w.c, "activities")?;
    let names: String = cols.keys().map(|k| format!(", {k}")).collect();
    let marks: String = (3..cols.len() + 3).map(|n| format!(", ?{n}")).collect();
    let values = [json!(id), json!(w.batch)];
    w.c.prepare_cached(&format!("INSERT INTO activities (id, batch{names}) VALUES (?1, ?2{marks})"))?
        .execute(params_from_iter(values.iter().chain(cols.values()).map(bind)))?;
    w.made((Activities, id, 0));
    Ok(id)
}

pub fn tie(w: &Work, act: i64, record: i64, person: bool) -> Out<()> {
    w.touch((ActivityLinks, act, record))?;
    w.c.prepare_cached("INSERT INTO activity_links (activity, record, person) VALUES (?1, ?2, ?3) ON CONFLICT (activity, record) DO UPDATE SET person = excluded.person")?
        .execute((act, record, person))?;
    Ok(())
}

/// A line the plugin writes itself about one record.
pub fn auto_line(w: &Work, record: i64, ev: &Value) -> Out<i64> {
    auto_line_at(w, record, ev, w.cx.now, false)
}

pub fn auto_line_at(w: &Work, record: i64, ev: &Value, at: i64, sample: bool) -> Out<i64> {
    let id = insert(w, &object(&json!({ "type": "auto", "at": at, "created_at": at, "ev": ev.to_string(), "sample": sample })))?;
    tie(w, id, record, false)?;
    Ok(id)
}

fn keys_of(kind: &str) -> &'static [&'static str] {
    match kind {
        "note" => &["body", "at", "owner"],
        "call" => &["body", "at", "end_at", "outcome", "direction", "subtype", "owner"],
        "meeting" => &["body", "at", "end_at", "outcome", "subtype", "owner"],
        "message" => &["body", "at", "direction", "channel", "owner"],
        "task" => &["body", "title", "task_type", "priority", "due", "due_time", "remind", "repeat", "owner"],
        _ => &[],
    }
}

fn check_value(kind: &str, key: &str, v: &Value) -> Result<Value, &'static str> {
    if v.is_null() {
        return if key == "body" {
            Ok(json!(""))
        } else if key == "at" {
            Err("bad.date")
        } else {
            Ok(Value::Null)
        };
    }
    let text = |max: usize| check::plain(v.as_str().ok_or("bad.choice")?.trim(), max).map(|s| filled(&s).map_or(Value::Null, Value::from));
    let one_of = |all: &[&str]| if v.as_str().is_some_and(|s| all.contains(&s)) { Ok(v.clone()) } else { Err("bad.choice") };
    let whole = |top: i64| int(v).filter(|n| (0..=top).contains(n)).map(Value::from).ok_or("bad.number");
    match key {
        "body" => text(BODY).map(|t| if t.is_null() { json!("") } else { t }),
        "title" => text(TITLE).map(|t| t.as_str().map_or(Value::Null, |s| json!(s.split_whitespace().collect::<Vec<_>>().join(" ")))),
        "subtype" => text(SUBTYPE),
        "owner" => check::owner(v.as_str().ok_or("bad.owner")?).map(|s| filled(&s).map_or(Value::Null, Value::from)),
        "at" | "end_at" => int(v).filter(|at| (-2_208_988_800_000..7_289_654_400_000).contains(at)).map(Value::from).ok_or("bad.date"),
        "outcome" => one_of(if kind == "call" { CALL_OUTCOME } else { MEETING_OUTCOME }),
        "direction" => one_of(DIRECTION),
        "channel" => one_of(CHANNEL),
        "task_type" => one_of(TASK_TYPE),
        "priority" => one_of(PRIORITY),
        "due" => v.as_str().and_then(cx::day).map(|_| v.clone()).ok_or("bad.date"),
        "due_time" => v.as_str().and_then(cx::time).map(|_| v.clone()).ok_or("bad.time"),
        "remind" => whole(REMIND_TOP),
        "repeat" => {
            let every = int(&v["every"]).filter(|n| (1..=REPEAT_TOP).contains(n)).ok_or("bad.repeat")?;
            let unit = v["unit"].as_str().filter(|u| REPEAT_UNIT.contains(u)).ok_or("bad.repeat")?;
            Ok(json!({ "every": every, "unit": unit }))
        }
        _ => Err("bad.field"),
    }
}

/// The given values that this kind of activity has. A value it has no place for is an error unless it is empty.
fn checked(kind: &str, set: &Map<String, Value>) -> Res<Map<String, Value>> {
    let (mut out, mut wrong) = (Map::new(), vec![]);
    for (key, v) in set.iter().filter(|(k, v)| keys_of(kind).contains(&k.as_str()) || !v.is_null()) {
        let read = if keys_of(kind).contains(&key.as_str()) { check_value(kind, key, v) } else { Err("bad.field") };
        match read {
            Ok(v) => {
                out.insert(key.clone(), v);
            }
            Err(e) => wrong.push(json!({ "field": key, "error": e })),
        }
    }
    if wrong.is_empty() { Ok(out) } else { stop(json!({ "bad": wrong })) }
}

/// What an activity cannot be without.
fn is_whole(kind: &str, v: &Map<String, Value>) -> Res<()> {
    let has = |k: &str| v.get(k).is_some_and(|x| !x.is_null() && x != "");
    let at = |k: &str| v.get(k).and_then(Value::as_i64);
    match kind {
        "note" | "message" if !has("body") => bad("body", "bad.empty"),
        "call" if !has("body") && !has("outcome") => bad("body", "bad.empty"),
        "task" if !has("title") => bad("title", "bad.empty"),
        "task" if has("repeat") && !has("due") => bad("due", "bad.empty"),
        _ if at("end_at").is_some_and(|end| at("at").is_some_and(|start| end < start)) => bad("end_at", "bad.time"),
        _ => Ok(()),
    }
}

/// `repeat` as the columns of a new series that starts at `due`.
pub fn into_series(v: &mut Map<String, Value>) {
    let Some(repeat) = v.remove("repeat") else { return };
    let on = repeat.is_object();
    let due = v.get("due").cloned().unwrap_or(Value::Null);
    let series = if on { json!(plugin_kit::unique()) } else { Value::Null };
    let n = if on { json!(0) } else { Value::Null };
    for (key, value) in [
        ("repeat_every", &repeat["every"]),
        ("repeat_unit", &repeat["unit"]),
        ("series", &series),
        ("series_first", if on { &due } else { &Value::Null }),
        ("series_n", &n),
    ] {
        v.insert(key.into(), value.clone());
    }
}

const ASIDE: &[&str] = &["type", "links", "people", "files", "follow", "batch", "how"];

pub fn add(w: &Work, a: &Value) -> Res<Value> {
    let kind = a["type"].as_str().filter(|k| !keys_of(k).is_empty()).map_or_else(|| bad("type", "bad.choice"), Ok)?;
    let mut given = object(a);
    given.retain(|k, _| !ASIDE.contains(&k.as_str()));
    let mut v = checked(kind, &given)?;
    if kind == "meeting" && v.get("end_at").is_none_or(Value::is_null) {
        let at = v.get("at").and_then(Value::as_i64).unwrap_or(w.cx.now);
        v.insert("end_at".into(), json!(at + HOUR));
    }
    let people = ids_of(&a["people"]);
    let links: Vec<Row> = records::all_live(
        w,
        &ids_of(&json!([a["links"].as_array().cloned().unwrap_or_default(), a["people"].as_array().cloned().unwrap_or_default()].concat())),
    )?;
    let id = make(w, kind, v)?;
    for r in &links {
        tie(w, id, r.id, r.kind == "contact" && people.contains(&r.id))?;
    }
    files::attach(w, &ids_of(&a["files"]), id)?;
    let task = if a["follow"].is_object() { Some(follow(w, &a["follow"], &links)?) } else { None };
    let mut deals = vec![];
    for r in links.iter().filter(|r| r.kind == "deal") {
        if is_open(w, r.id)? {
            deals.push(r.id);
        }
    }
    Ok(json!({ "id": id, "task": task, "batch": w.batch, "deals": lite(w.cx, w.c, &deals)? }))
}

fn is_open(w: &Work, deal: i64) -> Out<bool> {
    Ok(db::count(w.c, "SELECT count(*) FROM records r JOIN stages s ON s.id = r.stage WHERE r.id = ?1 AND s.kind = 'open'", [deal])? > 0)
}

/// Fills in what the person left out and stores the activity.
pub fn make(w: &Work, kind: &str, mut v: Map<String, Value>) -> Res<i64> {
    if !v.contains_key("at") {
        v.insert("at".into(), json!(w.cx.now));
    }
    is_whole(kind, &v)?;
    if !v.contains_key("owner") {
        v.insert("owner".into(), settings::me(w.c)?);
    }
    if let Some(name) = v["owner"].as_str() {
        settings::remember(w, name)?;
    }
    if kind == "task" && v.get("task_type").is_none_or(Value::is_null) {
        v.insert("task_type".into(), json!(tasks::guess_task_type(v["title"].as_str().unwrap_or_default())));
    }
    into_series(&mut v);
    v.insert("type".into(), json!(kind));
    v.insert("created_at".into(), json!(w.cx.now));
    Ok(insert(w, &v)?)
}

/// The to-do after an activity, on the same records.
fn follow(w: &Work, f: &Value, links: &[Row]) -> Res<i64> {
    let mut given = object(f);
    given.retain(|_, v| !v.is_null());
    if !given.contains_key("title") {
        let name = links.first().map(|r| r.name.clone()).unwrap_or_default();
        given.insert("title".into(), json!(w.cx.t("follow.title", &[("name", name)]).trim()));
    }
    let id = make(w, "task", checked("task", &given)?)?;
    links.iter().try_for_each(|r| tie(w, id, r.id, false))?;
    Ok(id)
}

/// One task for each record.
pub fn bulk(w: &Work, a: &Value) -> Res<Value> {
    let ids = query::chosen(w.cx, w.c, a)?;
    let v = checked("task", &object(&a["task"]))?;
    let mut n = 0;
    for r in rows::by_ids(w.cx, w.c, &ids)?.iter().filter(|r| r.deleted_at.is_none()) {
        let id = make(w, "task", v.clone())?;
        tie(w, id, r.id, false)?;
        n += 1;
    }
    Ok(json!({ "n": n, "batch": w.batch }))
}

pub fn write(w: &Work, id: i64, key: &str, value: &Value) -> Out<()> {
    w.touch((Activities, id, 0))?;
    w.c.prepare_cached(&format!("UPDATE activities SET {key} = ?2 WHERE id = ?1"))?.execute((id, bind(value)))?;
    Ok(())
}

/// An activity a person can change, as `Act`.
pub fn live(w: &Work, id: i64) -> Res<Value> {
    let row = work::row(w.c, (Activities, id, 0))?;
    if row.is_null() {
        return stop(json!({ "gone": "purged" }));
    }
    if !row["deleted_at"].is_null() {
        return stop(json!({ "gone": "trash" }));
    }
    if row["type"] == "auto" {
        return Err(user("error.auto_line").into());
    }
    acts(w.cx, w.c, &[id], None)?.pop().map_or_else(|| stop(json!({ "gone": "purged" })), Ok)
}

pub fn edit(w: &Work, a: &Value) -> Res<Value> {
    let id = id_of(a, "id")?;
    let now = live(w, id)?;
    let kind = now["type"].as_str().unwrap_or_default();
    let mut given = object(&a["set"]);
    let (links, people) = (given.remove("links"), given.remove("people"));
    let mut set = checked(kind, &given)?;
    for (key, new) in &set {
        let was = &a["was"];
        if was.get(key).is_some_and(|w| !same(w, &now[key])) && !same(&now[key], new) {
            return stop(json!({ "clash": { "field": key, "now": now[key], "now_text": act_text(w.cx, kind, key, &now[key]) } }));
        }
    }
    keep_length(&now, &mut set);
    let mut after: Map<String, Value> = keys_of(kind).iter().map(|k| (k.to_string(), now[*k].clone())).collect();
    after.extend(set.clone());
    is_whole(kind, &after)?;
    set.retain(|k, v| now[k] != *v);
    let followed = tasks::is_followed(w.c, id)?;
    if set.contains_key("repeat") || (set.contains_key("due") && now["repeat"].is_object() && !followed) {
        // The rest goes on by itself when a later one is there already.
        if !followed {
            tasks::leave_series(w, id)?;
        }
        set.insert("repeat".into(), after["repeat"].clone());
        set.insert("due".into(), after["due"].clone());
        into_series(&mut set);
    }
    if ["due", "due_time", "remind"].iter().any(|k| set.contains_key(*k)) {
        set.insert("reminded_at".into(), Value::Null);
    }
    if let Some(name) = set.get("owner").and_then(Value::as_str) {
        settings::remember(w, name)?;
    }
    for (key, v) in &set {
        write(w, id, key, v)?;
    }
    if links.is_some() || people.is_some() {
        relink(w, id, &now, links, people)?;
    }
    write(w, id, "batch", &json!(w.batch))?;
    Ok(json!({ "act": acts(w.cx, w.c, &[id], None)?.pop(), "batch": w.batch }))
}

/// An empty text is stored as one and sent as null.
fn same(a: &Value, b: &Value) -> bool {
    let empty = |v: &Value| v.is_null() || v == "";
    a == b || (empty(a) && empty(b))
}

/// A meeting moved to another time stays as long as it was.
fn keep_length(now: &Value, set: &mut Map<String, Value>) {
    if let (Some(start), Some(end), Some(to), false) = (int(&now["at"]), int(&now["end_at"]), set.get("at").and_then(int), set.contains_key("end_at"))
    {
        set.insert("end_at".into(), json!(to + (end - start)));
    }
}

fn relink(w: &Work, id: i64, now: &Value, links: Option<Value>, people: Option<Value>) -> Res<()> {
    let had = |k: &str| json!(now[k].as_array().into_iter().flatten().map(|l| &l["id"]).collect::<Vec<_>>());
    let people = ids_of(&people.unwrap_or_else(|| had("people")));
    let given = links.is_some();
    let mut links = ids_of(&links.unwrap_or_else(|| had("links")));
    if !given {
        links.extend(people.iter().filter(|p| !links.contains(p)).copied().collect::<Vec<_>>());
    }
    let rows = records::all_live(w, &links)?;
    for old in ids_of(&had("links")).into_iter().filter(|l| !links.contains(l)) {
        w.touch((ActivityLinks, id, old))?;
        w.c.execute("DELETE FROM activity_links WHERE activity = ?1 AND record = ?2", (id, old))?;
    }
    for r in rows {
        tie(w, id, r.id, r.kind == "contact" && people.contains(&r.id))?;
    }
    Ok(())
}

/// Each record has one pinned activity.
pub fn pin(w: &Work, a: &Value) -> Res<Value> {
    let (id, record) = (id_of(a, "id")?, id_of(a, "record")?);
    live(w, id)?;
    w.c.execute("UPDATE activity_links SET pinned = 0 WHERE record = ?1 AND pinned = 1", [record])?;
    w.c.execute("UPDATE activity_links SET pinned = ?3 WHERE activity = ?1 AND record = ?2", (id, record, a["on"] != false))?;
    Ok(json!({}))
}
