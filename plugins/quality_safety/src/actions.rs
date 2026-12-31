//! Corrective actions: what has to be done about a problem, by whom and until when.
use crate::store::{self, Change, Cx, Rec, blocked, fit};
use crate::{checklists, clock, guard, inspections};
use chrono::{Datelike, NaiveDate};
use plugin_kit::rpc::{Out, Rpc, not_found, s, user};
use plugin_kit::rusqlite::params;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{db, unique};

pub const TYPES: &[&str] = &["corrective", "nonconformity", "work", "maintenance", "repair", "risk"];
pub const PRIORITIES: &[&str] = &["high", "medium", "low", "none"];
pub const STATES: &[&str] = &["todo", "doing", "done", "cannot"];
pub const REPEATS: &[&str] = &["day", "week", "month", "year"];
pub const BULK_MAX: usize = 100;

pub fn call(cx: &Cx, method: &str, args: &Value) -> Rpc {
    match method {
        "action.save" => save(cx, args),
        "action.move" => {
            let mut rec = store::asked(cx.c, "action", args)?;
            if args["rev"].as_i64().is_some_and(|r| r != rec.rev) {
                return Ok(json!({ "conflict": state(cx, &rec)? }));
            }
            let photos = inspections::photos(cx, &args["photos"])?;
            match shift(cx, &mut rec, &s(args, "to"), &fit(&s(args, "note"), store::TEXT_MAX)?, &photos)? {
                Moved::Lacks(need) => {
                    let mut out = blocked("block.evidence", json!({}));
                    out["need"] = json!(need);
                    Ok(out)
                }
                Moved::Done(next) => {
                    let mut out = json!({ "record": state(cx, &rec)? });
                    if let Some(n) = next {
                        out["next"] = json!({ "id": n.id, "no": n.no, "due": n.data["due"] });
                    }
                    Ok(out)
                }
            }
        }
        "action.bulk" => bulk(cx, args),
        "action.comment" => {
            let mut rec = store::asked(cx.c, "action", args)?;
            let (text, photos) = (fit(&s(args, "text"), store::TEXT_MAX)?, inspections::photos(cx, &args["photos"])?);
            if text.is_empty() && photos.is_empty() {
                return Err(user("error.required"));
            }
            feed(cx, &mut rec, &text, &photos, None);
            store::save(cx, &mut rec)?;
            store::log(cx, &rec, "did.commented", &json!({}), None)?;
            Ok(json!({ "record": state(cx, &rec)? }))
        }
        "action.effect" => {
            let mut rec = store::asked(cx.c, "action", args)?;
            if rec.status != "done" {
                return Ok(blocked("block.state", json!({})));
            }
            let ok = args["ok"].as_bool().ok_or_else(|| user("error.invalid"))?;
            let old = effect_word(&rec.data["effect"]);
            rec.data["effect"] = json!(ok);
            store::save(cx, &mut rec)?;
            store::log(cx, &rec, "did.effect", &json!({}), Some(Change { field: "field.effect", old, new: effect_word(&json!(ok)) }))?;
            Ok(json!({ "record": state(cx, &rec)? }))
        }
        "action.archive" => {
            let (n, failed) = checklists::archive(cx, "action", args, |r| !open(r))?;
            Ok(json!({ "n": n, "failed": failed }))
        }
        "action.delete" => delete(cx, args),
        _ => Err(not_found(method)),
    }
}

fn effect_word(v: &Value) -> Option<String> {
    v.as_bool().map(|ok| if ok { "common.yes" } else { "common.no" }.into())
}

pub fn open(r: &Rec) -> bool {
    r.status == "todo" || r.status == "doing"
}

// ---------- dates ----------

/// The due date a new action of this priority gets.
pub fn default_due(cx: &Cx, priority: &str) -> Out<Option<String>> {
    let days = store::prefs(cx.c)?["due"][priority].as_u64();
    Ok(days.map(|n| clock::iso(clock::plus_days(cx.today(), n.min(365)))))
}

fn due_day(r: &Rec) -> Option<NaiveDate> {
    clock::date(r.text("due"))
}

/// A day without a time is over when the day is.
pub fn late(r: &Rec, now: i64) -> bool {
    open(r)
        && match (r.data["time"].as_str(), due_day(r)) {
            (_, None) => false,
            (Some(t), Some(_)) => clock::typed(&format!("{}T{t}", r.text("due"))).is_some_and(|at| at < now),
            (None, Some(d)) => d < clock::day(now),
        }
}

fn this_week(r: &Rec, now: i64) -> bool {
    open(r) && !late(r, now) && due_day(r).is_some_and(|d| d <= clock::plus_days(clock::day(now), 7))
}

/// Counted from the first due date, so that the 31st comes back after a short month.
pub fn next_due(first: NaiveDate, due: NaiveDate, today: NaiveDate, repeat: &str) -> NaiveDate {
    let after = due.max(today);
    let step = |n: u32| match repeat {
        "day" => clock::plus_days(first, n.into()),
        "week" => clock::plus_days(first, u64::from(n) * 7),
        "month" => clock::plus_months(first, n),
        _ => clock::plus_months(first, n * 12),
    };
    let gap = (after - first).num_days().max(0) as u32;
    let near = match repeat {
        "day" => gap,
        "week" => gap / 7,
        "month" => gap / 31,
        _ => (after.year() - first.year()).max(1) as u32 - 1,
    };
    (near.max(1)..).map(step).find(|d| *d > after).unwrap_or(due)
}

// ---------- saving ----------

fn one_of(v: &Value, all: &[&str], otherwise: &str) -> Out<Value> {
    let x = v.as_str().unwrap_or(otherwise);
    if all.contains(&x) { Ok(json!(x)) } else { Err(user("error.invalid")) }
}

fn need(v: &Value) -> Value {
    let of = |k: &str| -> Vec<&str> { ["note", "photo"].into_iter().filter(|n| v[k].as_array().is_some_and(|a| a.iter().any(|x| x == n))).collect() };
    json!({ "doing": of("doing"), "done": of("done"), "cannot": of("cannot") })
}

fn labels(v: &Value) -> Out<Vec<String>> {
    let mut out: Vec<String> = vec![];
    for x in v.as_array().into_iter().flatten().filter_map(Value::as_str) {
        let x = fit(x, 40)?;
        if !x.is_empty() && !out.iter().any(|y| y.to_lowercase() == x.to_lowercase()) {
            out.push(x);
        }
    }
    if out.len() > 20 { Err(user("error.many")) } else { Ok(out) }
}

/// The fields of `set` put into `data`; the others stay as they are.
fn put(cx: &Cx, data: &mut Value, set: &Value, sample: bool) -> Out<()> {
    for (key, v) in set.as_object().into_iter().flatten() {
        let empty = v.as_str().is_none_or(|x| x.trim().is_empty());
        data[key] = match key.as_str() {
            "description" => json!(fit(&s(set, key), store::TEXT_MAX)?),
            "place" => json!(fit(&s(set, key), store::TITLE_MAX)?),
            "type" => one_of(v, TYPES, "corrective")?,
            "priority" => one_of(v, PRIORITIES, "none")?,
            "due" | "time" | "repeat" if empty => Value::Null,
            "due" => json!(clock::iso(clock::date(&s(set, key)).ok_or_else(|| user("error.invalid"))?)),
            "time" => json!(Some(s(set, key)).filter(|x| x.len() == 5 && clock::typed(&format!("2000-01-01T{x}")).is_some()).ok_or_else(|| user("error.invalid"))?),
            "repeat" => one_of(v, REPEATS, "")?,
            "assignee" => {
                let mut who = v.clone();
                if sample && who.is_object() {
                    who["sample"] = json!(true);
                }
                store::who(cx, &who)?
            }
            "labels" => json!(labels(v)?),
            "need" => need(v),
            _ => continue,
        };
    }
    if data["due"].is_null() {
        data["time"] = Value::Null;
        if !data["repeat"].is_null() {
            return Err(user("error.required"));
        }
    }
    Ok(())
}

/// A new action. One that comes from a question of an inspection is linked there too.
pub fn create(cx: &Cx, set: &Value, sample: bool) -> Out<Rec> {
    let title = store::title(set, "title")?;
    let from = &set["source"];
    let mut source = Value::Null;
    let mut data = json!({ "description": "", "type": "corrective", "priority": "none", "due": null, "time": null, "assignee": null, "place": "",
        "labels": [], "repeat": null, "need": need(&Value::Null), "series": null, "first": null, "next": null, "closed": null, "effect": null, "feed": [] });
    if let (Some(kind), Some(id)) = (from["kind"].as_str(), from["id"].as_i64()) {
        if !["inspection", "risk", "job", "permit", "action"].contains(&kind) {
            return Err(user("error.invalid"));
        }
        let origin = store::get(cx.c, kind, id)?;
        source = json!({ "kind": kind, "id": id, "title": origin.title });
        if from["item"].is_string() {
            source["item"] = from["item"].clone();
        }
        data["place"] = json!(origin.text("place"));
        if ["inspection", "risk", "permit"].contains(&kind) {
            data["need"]["done"] = json!(["note"]);
        }
    }
    let mut set = set.clone();
    if set.get("due").is_none() {
        set["due"] = json!(default_due(cx, set["priority"].as_str().unwrap_or("none"))?);
    }
    put(cx, &mut data, &set, sample)?;
    data["source"] = source.clone();
    anchor(&mut data);
    let rec = store::insert(cx, "action", "todo", &title, &data, sample)?;
    if source["kind"] == "inspection" && source["item"].is_string() {
        inspections::attach(cx, source["id"].as_i64().unwrap_or(0), source["item"].as_str().unwrap_or_default(), &rec)?;
    }
    Ok(rec)
}

/// Repeating counts from the due date it has now.
fn anchor(data: &mut Value) {
    if data["repeat"].is_null() {
        (data["first"], data["series"]) = (Value::Null, Value::Null);
        return;
    }
    data["first"] = data["due"].clone();
    if data["series"].is_null() {
        data["series"] = json!(unique());
    }
}

/// How a field reads in the history.
fn words(cx: &Cx, data: &Value, key: &str) -> Option<String> {
    let v = &data[key];
    let out = match key {
        "due" => [v.as_str(), data["time"].as_str()].into_iter().flatten().collect::<Vec<_>>().join(" "),
        "type" => format!("action_type.{}", v.as_str()?),
        "priority" => format!("priority.{}", v.as_str()?),
        "repeat" => format!("repeat.{}", v.as_str()?),
        "assignee" => v["name"].as_str()?.into(),
        "labels" => v.as_array()?.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "),
        "need" => {
            let one = |k: &str| {
                let kinds: Vec<String> = v[k].as_array()?.iter().filter_map(Value::as_str).map(|n| cx.t(&format!("common.{n}"), &[])).collect();
                (!kinds.is_empty()).then(|| format!("{}: {}", cx.t(&format!("status.{k}"), &[]), kinds.join(", ")))
            };
            ["doing", "done", "cannot"].iter().filter_map(|k| one(k)).collect::<Vec<_>>().join(" / ")
        }
        _ => v.as_str()?.into(),
    };
    (!out.is_empty()).then_some(out)
}

const LOGGED: &[(&str, &str)] = &[
    ("description", "field.description"), ("type", "field.type"), ("priority", "field.priority"), ("due", "field.due"), ("assignee", "field.assignee"),
    ("place", "field.place"), ("labels", "field.labels"), ("repeat", "field.repeat"), ("need", "field.need"),
];

fn save(cx: &Cx, args: &Value) -> Rpc {
    let set = &args["set"];
    if args["id"].is_null() {
        if let Some(b) = inspections::holds_back(cx, &set["source"])? {
            return Ok(b);
        }
        let from = &set["source"];
        let sample = from["kind"].as_str().map_or(Ok(false), |kind| guard::from_sample(cx, kind, from))?;
        return Ok(json!({ "record": state(cx, &create(cx, set, sample)?)? }));
    }
    let mut rec = store::asked(cx.c, "action", args)?;
    if store::stale(&rec, args) {
        return Ok(json!({ "conflict": state(cx, &rec)? }));
    }
    change(cx, &mut rec, set)?;
    Ok(json!({ "record": state(cx, &rec)? }))
}

fn change(cx: &Cx, rec: &mut Rec, set: &Value) -> Out<()> {
    let (old_title, old) = (rec.title.clone(), rec.data.clone());
    if set.get("title").is_some() {
        rec.title = store::title(set, "title")?;
    }
    put(cx, &mut rec.data, set, rec.sample)?;
    // A later one of the series that is moved keeps the rhythm of the first.
    let leads = old["first"] == old["due"];
    if old["repeat"] != rec.data["repeat"] || (leads && old["due"] != rec.data["due"]) {
        anchor(&mut rec.data);
    }
    if rec.title == old_title && rec.data == old {
        return Ok(());
    }
    store::save(cx, rec)?;
    if rec.title != old_title {
        store::log(cx, rec, "did.changed", &json!({}), Some(Change { field: "field.title", old: Some(old_title), new: Some(rec.title.clone()) }))?;
    }
    for (key, field) in LOGGED {
        let (old, new) = (words(cx, &old, key), words(cx, &rec.data, key));
        if old != new {
            store::log(cx, rec, "did.changed", &json!({}), Some(Change { field, old, new }))?;
        }
    }
    Ok(())
}

// ---------- states ----------

enum Moved {
    Lacks(Vec<String>),
    Done(Option<Rec>),
}

fn feed(cx: &Cx, rec: &mut Rec, text: &str, photos: &[String], to: Option<&str>) {
    let mut line = json!({ "id": unique(), "at": cx.now, "who": cx.who, "text": text, "photos": photos });
    if let Some(to) = to {
        line["move"] = json!(to);
    }
    if let Some(all) = rec.data["feed"].as_array_mut() {
        all.push(line);
    }
}

/// Only evidence given with this move counts, not what was attached before.
fn shift(cx: &Cx, rec: &mut Rec, to: &str, note: &str, photos: &[String]) -> Out<Moved> {
    if !STATES.contains(&to) {
        return Err(user("error.invalid"));
    }
    if rec.status == to {
        return Ok(Moved::Done(None));
    }
    let lacks: Vec<String> = rec.data["need"][to]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|n| if *n == "photo" { photos.is_empty() } else { note.is_empty() })
        .map(String::from)
        .collect();
    if !lacks.is_empty() {
        return Ok(Moved::Lacks(lacks));
    }
    let old = std::mem::replace(&mut rec.status, to.to_string());
    let was = effect_word(&rec.data["effect"]);
    rec.data["effect"] = Value::Null;
    let closed = !open(rec);
    rec.data["closed"] = if closed { json!(cx.now) } else { Value::Null };
    if !closed {
        rec.archived = false;
    }
    if !note.is_empty() || !photos.is_empty() {
        feed(cx, rec, note, photos, Some(to));
    }
    let next = if closed { follow(cx, rec)? } else { None };
    store::save(cx, rec)?;
    let change = Change { field: "field.status", old: Some(format!("status.{old}")), new: Some(format!("status.{to}")) };
    store::log(cx, rec, "did.moved", &json!({}), Some(change))?;
    if was.is_some() {
        store::log(cx, rec, "did.changed", &json!({}), Some(Change { field: "field.effect", old: was, new: None }))?;
    }
    Ok(Moved::Done(next))
}

/// Makes the next one of a repeating action, once. The caller saves `rec`.
fn follow(cx: &Cx, rec: &mut Rec) -> Out<Option<Rec>> {
    let (Some(repeat), Some(due), true) = (rec.data["repeat"].as_str(), due_day(rec), rec.data["next"].is_null()) else {
        return Ok(None);
    };
    let first = clock::date(rec.text("first")).unwrap_or(due);
    let mut data = rec.data.clone();
    data["due"] = json!(clock::iso(next_due(first, due, cx.today(), repeat)));
    data["first"] = json!(clock::iso(first));
    data["feed"] = json!([]);
    for key in ["closed", "effect", "next"] {
        data[key] = Value::Null;
    }
    let next = store::insert(cx, "action", "todo", &rec.title, &data, rec.sample)?;
    rec.data["next"] = json!(next.id);
    Ok(Some(next))
}

fn bulk(cx: &Cx, args: &Value) -> Rpc {
    let ids = store::ids(args);
    if ids.len() > BULK_MAX {
        return Err(user("error.many"));
    }
    let set: Value = ["assignee", "due"].iter().filter_map(|k| Some((k.to_string(), args.get(k)?.clone()))).collect::<plugin_kit::serde_json::Map<_, _>>().into();
    let (mut n, mut failed) = (0, vec![]);
    for id in ids {
        let Some(mut rec) = store::find(cx.c, "action", id)? else {
            failed.push(store::gone(id));
            continue;
        };
        // A repeating action cannot lose its due date.
        let mut ok = !(set.get("due").is_some_and(Value::is_null) && !rec.data["repeat"].is_null());
        if ok {
            change(cx, &mut rec, &set)?;
            if let Some(to) = args["to"].as_str() {
                ok = matches!(shift(cx, &mut rec, to, "", &[])?, Moved::Done(_));
            }
        }
        if ok {
            n += 1;
        } else {
            failed.push(json!({ "id": id, "no": rec.no }));
        }
    }
    Ok(json!({ "n": n, "failed": failed }))
}

fn delete(cx: &Cx, args: &Value) -> Rpc {
    let (mut n, whole) = (0, args["series"] == true);
    for id in store::ids(args) {
        let Some(mut rec) = store::find(cx.c, "action", id)? else { continue };
        let mut gone = vec![id];
        if whole && !rec.data["series"].is_null() {
            let later = |r: &Rec| r.id != id && r.data["series"] == rec.data["series"] && open(r) && r.text("due") >= rec.text("due");
            gone.extend(store::all(cx.c, "action")?.iter().filter(|r| later(r)).map(|r| r.id));
        } else if open(&rec) {
            // Without this one, nothing would ever bring the next.
            follow(cx, &mut rec)?;
        }
        for id in gone {
            let files = store::find(cx.c, "action", id)?.map(|r| inspections::files_of(&r.data["feed"])).unwrap_or_default();
            n += i64::from(store::delete(cx, "action", id)?);
            inspections::drop_files(cx, &files)?;
        }
    }
    Ok(json!({ "n": n }))
}

// ---------- reading ----------

pub fn row(cx: &Cx, r: &Rec) -> Out<Value> {
    let mut out = r.base();
    for key in ["type", "priority", "due", "time", "assignee", "place", "labels", "repeat", "effect", "closed"] {
        out[key] = r.data[key].clone();
    }
    let late = late(r, cx.now);
    out["late"] = json!(late);
    out["late_days"] = json!(if late { due_day(r).map_or(0, |d| (cx.today() - d).num_days()) } else { 0 });
    out["source"] = store::source(cx.c, &r.data["source"])?;
    Ok(out)
}

fn state(cx: &Cx, r: &Rec) -> Out<Value> {
    let mut out = row(cx, r)?;
    for key in ["description", "need", "series", "feed"] {
        out[key] = r.data[key].clone();
    }
    Ok(out)
}

pub fn detail(cx: &Cx, args: &Value) -> Rpc {
    state(cx, &store::asked(cx.c, "action", args)?)
}

/// The actions made from one record, the oldest first.
pub fn of_source(cx: &Cx, kind: &str, id: i64) -> Out<Vec<Value>> {
    let sql = "SELECT id FROM records WHERE kind = 'action' AND json_extract(data, '$.source.kind') = ?1 AND json_extract(data, '$.source.id') = ?2 ORDER BY id";
    let ids: Vec<i64> = db::all(cx.c, sql, params![kind, id], |r| r.get(0))?;
    ids.into_iter().map(|id| row(cx, &store::get(cx.c, "action", id)?)).collect()
}

pub fn list(cx: &Cx, args: &Value) -> Rpc {
    let f = &args["f"];
    let all = store::all(cx.c, "action")?;
    // Examples are counted only as long as there is nothing else.
    let own = all.iter().any(|r| !r.sample);
    let counted = |r: &&Rec| !(own && r.sample);
    let today = cx.today();
    let n = |test: &dyn Fn(&Rec) -> bool| all.iter().filter(counted).filter(|r| test(r)).count();
    let counts = json!({ "open": n(&|r| !r.archived && open(r)), "late": n(&|r| !r.archived && late(r, cx.now)), "week": n(&|r| !r.archived && this_week(r, cx.now)),
        "done": n(&|r| r.status == "done"), "all": n(&|_| true) });
    let test = |tile: &str, r: &Rec| match tile {
        "open" => open(r),
        "late" => late(r, cx.now),
        "week" => this_week(r, cx.now),
        "today" => open(r) && due_day(r) == Some(today),
        "none" => r.data["due"].is_null(),
        _ => true,
    };
    let (from, to) = (s(f, "from"), s(f, "to"));
    let source = &f["source"];
    let keep = |r: &&Rec| {
        let (tile, due, label) = (s(f, "tile"), s(f, "due"), s(f, "label").to_lowercase());
        let labels: Vec<&str> = r.data["labels"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        store::shown(f, r)
            && (tile.is_empty() || (counted(r) && test(&tile, r)))
            && test(&due, r)
            && store::passes(f, "status", &r.status)
            && ["type", "priority", "place"].iter().all(|k| store::passes(f, k, r.text(k)))
            && store::passes_id(f, "assignee", &r.data["assignee"])
            && (label.is_empty() || labels.iter().any(|x| x.to_lowercase() == label))
            && (from.is_empty() || r.text("due") >= from.as_str())
            && (to.is_empty() || (!r.data["due"].is_null() && r.text("due") <= to.as_str()))
            && (source["id"].is_null() || (r.data["source"]["kind"] == source["kind"] && r.data["source"]["id"] == source["id"]))
            && store::found(&args["q"], &[&r.title, &r.no, r.text("description"), r.text("place"), r.data["assignee"]["name"].as_str().unwrap_or_default(), &labels.join("\n")])
    };
    let mut recs: Vec<&Rec> = all.iter().filter(keep).collect();
    let rank = |r: &Rec| PRIORITIES.iter().position(|p| *p == r.text("priority")).unwrap_or(PRIORITIES.len());
    let when = |r: &Rec| (!open(r), r.data["due"].is_null(), r.text("due").to_string(), r.data["time"].as_str().unwrap_or("24:00").to_string());
    match args["sort"].as_str() {
        Some("priority") => recs.sort_by_key(|r| (!open(r), rank(r), when(r))),
        Some("created") => recs.sort_by_key(|r| std::cmp::Reverse((r.created, r.id))),
        _ => recs.sort_by_key(|r| (when(r), rank(r), r.id)),
    }
    let rows = recs.into_iter().map(|r| row(cx, r)).collect::<Out<Vec<_>>>()?;
    let shown = || all.iter().filter(|r| r.archived == (f["archived"] == true));
    let options = json!({ "places": store::used(shown().map(|r| r.text("place").into())), "assignees": inspections::people(shown().map(|r| &r.data["assignee"])),
        "labels": store::used(shown().flat_map(|r| r.data["labels"].as_array().into_iter().flatten()).filter_map(Value::as_str).map(String::from)) });
    Ok(store::page(rows, args, json!({ "counts": counts, "options": options })))
}
