//! Inspections: one checklist answered at one place and time, from the first answer to the approval.
use crate::form::{self, num, round};
use crate::score::{self, View};
use crate::store::{self, Change, Cx, Rec, blocked, fit};
use crate::{actions, checklists, clock, risks};
use plugin_kit::rpc::{Out, Rpc, not_found, s, user};
use plugin_kit::rusqlite::params;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{db, unique};
use std::collections::HashSet;

const PHOTOS_MAX: usize = 10;
const REASON_MAX: usize = 1000;
/// How long a measured value can still be corrected.
const CORRECTABLE: i64 = 15 * clock::MINUTE;

pub fn call(cx: &Cx, method: &str, args: &Value) -> Rpc {
    match method {
        "inspection.start" => Ok(json!({ "record": state(cx, &start(cx, args, false)?)? })),
        "inspection.edit" => edit(cx, args),
        "inspection.answer" => answer(cx, args),
        "inspection.measure" => measure(cx, args),
        "inspection.pass" => pass(cx, args),
        "inspection.finish" => finish(cx, args),
        "inspection.decide" => decide(cx, args),
        "inspection.reopen" => reopen(cx, args),
        "inspection.approve" => approve(cx, args),
        "inspection.sendback" => send_back(cx, args),
        "inspection.copy" => copy(cx, args),
        "inspection.archive" => checklists::archived(checklists::archive(cx, "inspection", args, |_| true)?),
        "inspection.delete" => delete(cx, args),
        "inspection.summary" => summary(cx, args),
        _ => Err(not_found(method)),
    }
}

fn answer_to(cx: &Cx, rec: &Rec) -> Rpc {
    Ok(json!({ "record": state(cx, rec)? }))
}

fn wrong_state() -> Rpc {
    Ok(blocked("block.state", json!({})))
}

/// A change of status is only for the inspection the person was looking at, also when they press again.
fn moved_on(cx: &Cx, rec: &Rec, args: &Value) -> Out<Option<Value>> {
    if args["rev"].as_i64().is_none_or(|r| r == rec.rev) { Ok(None) } else { Ok(Some(json!({ "conflict": state(cx, rec)? }))) }
}

fn log(cx: &Cx, rec: &Rec, what: &str, vars: &Value, field: &str, old: Option<String>, new: Option<String>) -> Out<()> {
    store::log(cx, rec, what, vars, Some(Change { field, old, new }))
}

fn filled(text: String) -> Option<String> {
    (!text.is_empty()).then_some(text)
}

// ---------- files ----------

/// Photos of one place: kept files, each once, no more than ten.
pub fn photos(cx: &Cx, v: &Value) -> Out<Vec<String>> {
    let mut out: Vec<String> = vec![];
    for id in v.as_array().into_iter().flatten().filter_map(Value::as_str) {
        if out.iter().any(|x| x == id) {
            continue;
        }
        if db::count(cx.c, "SELECT count(*) FROM files WHERE id = ?1 AND kind = 'photo'", [id])? == 0 {
            return Err(user("error.gone"));
        }
        out.push(id.into());
    }
    if out.len() > PHOTOS_MAX { Err(user("error.photo_many")) } else { Ok(out) }
}

/// Photos and signatures named anywhere in `v`.
pub fn files_of(v: &Value) -> Vec<String> {
    match v {
        Value::Object(o) => o
            .iter()
            .flat_map(|(k, x)| match (k.as_str(), x) {
                ("photos", Value::Array(a)) => a.iter().filter_map(Value::as_str).map(String::from).collect(),
                ("file" | "sign", Value::String(id)) => vec![id.clone()],
                _ => files_of(x),
            })
            .collect(),
        Value::Array(a) => a.iter().flat_map(files_of).collect(),
        _ => vec![],
    }
}

/// Deletes the files that no record names any more. A copy shares its photos with the first one.
pub fn drop_files(cx: &Cx, files: &[String]) -> Out<()> {
    for id in files {
        cx.c.execute("DELETE FROM files WHERE id = ?1 AND NOT EXISTS (SELECT 1 FROM records WHERE instr(data, ?1) > 0)", [id])?;
    }
    Ok(())
}

// ---------- the record ----------

/// The name an inspection has until the person writes another.
fn auto_title(data: &Value) -> String {
    let day = clock::iso(clock::day(data["at"].as_i64().unwrap_or(0)));
    let parts = [score::text(&data["checklist"], "title"), score::text(data, "place"), day.as_str()];
    let whole = parts.into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
    whole.chars().take(store::TITLE_MAX).collect()
}

/// `args`: `checklist` or `key`, and `control` when it is the check of a control.
pub fn start(cx: &Cx, args: &Value, sample: bool) -> Out<Rec> {
    let control = args["control"].as_i64().map(|id| store::get(cx.c, "control", id)).transpose()?;
    let made_up = sample || control.as_ref().is_some_and(|c| c.sample);
    let list = checklists::chosen(cx, args, made_up)?;
    let control = json!(control.map(|c| json!({ "id": c.id, "title": c.title })));
    let me = if sample { Value::Null } else { store::who(cx, &store::prefs(cx.c)?["me"])? };
    let data = json!({ "checklist": { "id": list.id, "title": list.title, "rev": list.rev }, "form": list.data["form"], "at": cx.now, "inspector": me,
        "place": "", "doc_no": "", "note": "", "started": cx.now, "finished": null, "answers": {}, "passed": {}, "summary": null, "approval": null,
        "sent_back": null, "control": control });
    store::insert(cx, "inspection", "open", &auto_title(&data), &data, made_up || list.sample)
}

fn edit(cx: &Cx, args: &Value) -> Rpc {
    let mut rec = store::asked(cx.c, "inspection", args)?;
    if store::stale(&rec, args) {
        return Ok(json!({ "conflict": state(cx, &rec)? }));
    }
    if rec.status != "open" {
        return wrong_state();
    }
    let set = &args["set"];
    let (old, old_title, auto) = (rec.data.clone(), rec.title.clone(), rec.title == auto_title(&rec.data));
    let mut changes: Vec<(&str, Option<String>, Option<String>)> = vec![];
    for (key, field, max) in [("place", "field.place", store::TITLE_MAX), ("doc_no", "field.doc_no", 100), ("note", "field.note", store::TEXT_MAX)] {
        if set.get(key).is_some() {
            let new = fit(&s(set, key), max)?;
            changes.push((field, filled(s(&old, key)), filled(new.clone())));
            rec.data[key] = json!(new);
        }
    }
    if set.get("at").is_some() {
        let at = set["at"].as_i64().or_else(|| clock::typed(&s(set, "at"))).ok_or_else(|| user("error.invalid"))?;
        changes.push(("field.at", old["at"].as_i64().map(stamp), Some(stamp(at))));
        rec.data["at"] = json!(at);
    }
    if set.get("inspector").is_some() {
        let mut who = set["inspector"].clone();
        if rec.sample && who.is_object() {
            who["sample"] = json!(true);
        }
        let who = store::who(cx, &who)?;
        changes.push(("field.inspector", filled(s(&old["inspector"], "name")), filled(s(&who, "name"))));
        rec.data["inspector"] = who;
    }
    let given = if set.get("title").is_some() { fit(&s(set, "title"), store::TITLE_MAX)? } else { String::new() };
    let same = given.is_empty() || given == old_title;
    if !same {
        rec.title = given;
    } else if auto || set["title"] == "" {
        rec.title = auto_title(&rec.data);
    }
    if !same {
        changes.push(("field.title", Some(old_title.clone()), Some(rec.title.clone())));
    }
    if rec.data != old || rec.title != old_title {
        store::save(cx, &mut rec)?;
    }
    for (field, old, new) in changes.into_iter().filter(|(_, old, new)| old != new) {
        log(cx, &rec, "did.changed", &json!({}), field, old, new)?;
    }
    answer_to(cx, &rec)
}

fn stamp(at: i64) -> String {
    clock::local(at).format("%Y-%m-%d %H:%M").to_string()
}

// ---------- answers ----------

/// Ids of all actions. An answer names its actions, and they can be deleted on their own.
fn action_ids(cx: &Cx) -> Out<HashSet<i64>> {
    Ok(db::all(cx.c, "SELECT id FROM records WHERE kind = 'action'", [], |r| r.get(0))?.into_iter().collect())
}

fn blank() -> Value {
    json!({ "value": null, "note": "", "photos": [], "actions": [], "skipped": false, "readings": [], "seen": null, "at": null })
}

fn slot<'a>(rec: &'a mut Rec, item: &str) -> &'a mut Value {
    let a = &mut rec.data["answers"][item];
    if a.is_null() {
        *a = blank();
    }
    a
}

/// Why this question cannot be answered now.
fn shut(cx: &Cx, rec: &Rec, item: &str) -> Out<Option<Value>> {
    if rec.status != "open" {
        return Ok(Some(blocked("block.state", json!({}))));
    }
    let v = score::view(&rec.data, &action_ids(cx)?);
    let Some(at) = v.visible.iter().find(|x| x.item["id"] == item) else { return Ok(Some(blocked("block.state", json!({})))) };
    Ok(v.locked.contains(&at.section).then(|| blocked("block.locked", json!({}))))
}

/// The value as it is kept, or null for no answer.
fn value(cx: &Cx, rec: &Rec, item: &Value, v: &Value) -> Rpc {
    if item["type"] == "signature" {
        store::may_sign(cx)?;
    }
    let invalid = || user("error.invalid");
    let has = |id: &Value| item["options"].as_array().is_some_and(|all| all.iter().any(|o| o["id"] == *id));
    if v.is_null() {
        return Ok(Value::Null);
    }
    Ok(match score::text(item, "type") {
        "choice" if has(v) => v.clone(),
        "multi" => {
            let given = v.as_array().ok_or_else(invalid)?;
            if !given.iter().all(has) {
                return Err(invalid());
            }
            let kept: Vec<&Value> = item["options"].as_array().into_iter().flatten().map(|o| &o["id"]).filter(|id| given.contains(id)).collect();
            if kept.is_empty() { Value::Null } else { json!(kept) }
        }
        "check" => if v.as_bool().ok_or_else(invalid)? { json!(true) } else { Value::Null },
        "text" => filled(fit(v.as_str().ok_or_else(invalid)?, store::TEXT_MAX)?).map_or(Value::Null, |x| json!(x)),
        "number" => num(round(v.as_f64().ok_or_else(|| user("error.number"))?, 6)),
        "slider" => {
            let x = v.as_f64().ok_or_else(|| user("error.number"))?;
            let end = |k: &str| item["range"][k].as_f64().unwrap_or(0.0);
            if x < end("min") || x > end("max") {
                return Err(invalid());
            }
            num(round(x, 6))
        }
        "date" => {
            let t = v.as_str().filter(|t| t.len() == 16 && clock::typed(t).is_some());
            json!(t.ok_or_else(invalid)?)
        }
        "signature" => {
            let mut sign = store::signature(cx, &v["file"], Some(rec.id))?;
            sign["name"] = json!(fit(&store::title(v, "name")?, 80)?);
            if store::signs_another(&rec.data["answers"], &sign["file"], &item["id"]) || rec.data["approval"]["sign"] == sign["file"] {
                return Err(user("error.sign"));
            }
            sign
        }
        _ => return Err(invalid()),
    })
}

fn with_unit(item: &Value, v: &Value) -> String {
    let unit = score::text(&item["spec"], "unit");
    format!("{v} {unit}").trim().to_string()
}

/// An answer as a person reads it. A measurement shows the value that decides.
pub fn shown(cx: &Cx, item: &Value, answer: &Value) -> Option<String> {
    let v = &answer["value"];
    let pick = |id: &Value| item["options"].as_array()?.iter().find(|o| o["id"] == *id)?["text"].as_str().map(String::from);
    match score::text(item, "type") {
        "choice" => pick(v),
        "multi" => filled(v.as_array()?.iter().filter_map(pick).collect::<Vec<_>>().join(", ")),
        "check" => (*v == true).then(|| cx.t("common.yes", &[])),
        "number" | "slider" => (!v.is_null()).then(|| v.to_string()),
        "date" => Some(v.as_str()?.replace('T', " ")),
        "signature" => v["name"].as_str().map(String::from),
        "photo" => answer["photos"].as_array().filter(|p| !p.is_empty()).map(|p| p.len().to_string()),
        "measure" => score::worst(answer).map(|r| with_unit(item, &r["value"])),
        _ => v.as_str().map(String::from),
    }
}

fn answer(cx: &Cx, args: &Value) -> Rpc {
    let mut rec = store::asked(cx.c, "inspection", args)?;
    let id = s(args, "item");
    let item = form::find(&rec.data["form"], &id).cloned().ok_or_else(|| user("error.invalid"))?;
    if let Some(b) = shut(cx, &rec, &id)? {
        return Ok(b);
    }
    let (set, ask) = (&args["set"], score::text(&item, "ask"));
    let old = if rec.data["answers"][&id].is_null() { blank() } else { rec.data["answers"][&id].clone() };
    let mut new = old.clone();
    if set.get("value").is_some() && item["type"] != "photo" {
        new["value"] = value(cx, &rec, &item, &set["value"])?;
        if new["value"] != old["value"] {
            new["skipped"] = json!(false);
        }
    }
    if set.get("note").is_some() {
        new["note"] = json!(fit(&s(set, "note"), store::TEXT_MAX)?);
    }
    if set.get("photos").is_some() {
        new["photos"] = json!(photos(cx, &set["photos"])?);
    }
    if set["seen"] == true && new["seen"].is_null() {
        new["seen"] = json!(cx.now);
    }
    if new == old {
        return answer_to(cx, &rec);
    }
    // `was`: the answer the person began typing over. Another one there now came from elsewhere.
    if new["value"] != old["value"] && args.get("was").is_some_and(|was| *was != old["value"]) {
        return Ok(json!({ "conflict": state(cx, &rec)? }));
    }
    new["at"] = json!(cx.now);
    rec.data["answers"][&id] = new.clone();
    store::save(cx, &mut rec)?;
    if new["value"] != old["value"] {
        log(cx, &rec, "did.answered", &json!({}), ask, shown(cx, &item, &old), shown(cx, &item, &new))?;
    }
    let about = json!({ "ask": ask });
    if new["note"] != old["note"] {
        log(cx, &rec, "did.changed", &about, "field.note", filled(s(&old, "note")), filled(s(&new, "note")))?;
    }
    if new["photos"] != old["photos"] {
        let n = |a: &Value| a["photos"].as_array().map(|p| p.len().to_string());
        log(cx, &rec, "did.changed", &about, "field.photos", n(&old), n(&new))?;
    }
    if new["seen"] != old["seen"] {
        log(cx, &rec, "did.checked", &json!({}), ask, None, None)?;
    }
    answer_to(cx, &rec)
}

fn correctable(now: i64, reading: &Value) -> bool {
    reading["skip"].is_null() && reading["at"].as_i64().is_none_or(|at| now - at <= CORRECTABLE)
}

fn measure(cx: &Cx, args: &Value) -> Rpc {
    let mut rec = store::asked(cx.c, "inspection", args)?;
    let id = s(args, "item");
    let item = form::find(&rec.data["form"], &id).filter(|i| i["type"] == "measure").cloned().ok_or_else(|| user("error.invalid"))?;
    if let Some(b) = shut(cx, &rec, &id)? {
        return Ok(b);
    }
    let ask = score::text(&item, "ask");
    let a = slot(&mut rec, &id).clone();
    let readings = a["readings"].as_array().cloned().unwrap_or_default();
    let read = || args["value"].as_f64().filter(|x| x.is_finite()).map(|x| round(x, 6)).ok_or_else(|| user("error.number"));
    let who = filled(cx.who.clone()).or_else(|| rec.data["inspector"]["name"].as_str().map(String::from)).unwrap_or_default();
    let of = &item["samples"];

    if let Some(reading) = args["reading"].as_str() {
        let i = readings.iter().position(|r| r["id"] == reading).ok_or_else(|| user("error.gone"))?;
        if !correctable(cx.now, &readings[i]) {
            return Ok(blocked("block.reading_locked", json!({})));
        }
        let v = read()?;
        let old = with_unit(&item, &readings[i]["value"]);
        let verdict = score::verdict(&item["spec"], v);
        let r = &mut slot(&mut rec, &id)["readings"][i];
        (r["value"], r["verdict"]) = (num(v), json!(verdict));
        if r["at"].is_null() {
            (r["at"], r["by"]) = (json!(cx.now), json!(who));
        }
        let vars = json!({ "sample": readings[i]["sample"], "of": of });
        return measured(cx, &mut rec, &id, verdict, ask, &vars, Some(old), Some(with_unit(&item, &num(v))));
    }

    let sample = args["sample"].as_i64().filter(|n| (1..=of.as_i64().unwrap_or(1)).contains(n)).ok_or_else(|| user("error.invalid"))?;
    let before: Vec<&Value> = readings.iter().filter(|r| r["sample"] == sample).collect();
    let last = before.last().copied();
    let old = last.filter(|r| !r["value"].is_null()).map(|r| with_unit(&item, &r["value"]));
    let mut r = json!({ "id": unique(), "sample": sample, "value": null, "by": who, "at": cx.now, "verdict": null, "try": before.len() + 1, "skip": null });
    let vars = json!({ "sample": sample, "of": of });
    if args.get("skip").is_some() {
        let why = fit(&s(args, "skip"), REASON_MAX)?;
        if why.is_empty() {
            return Err(user("error.required"));
        }
        // Skipping a sample that was measured would hide a value outside the limits.
        if old.is_some() {
            return wrong_state();
        }
        r["skip"] = json!(why);
        push(&mut rec, &id, r);
        return measured(cx, &mut rec, &id, None, ask, &vars, None, Some(why));
    }
    let v = read()?;
    if last.is_some_and(|r| score::bad(&r["verdict"])) {
        if !score::text(&item, "help").is_empty() && a["seen"].is_null() {
            return Ok(blocked("need.seen", json!({})));
        }
        if score::text(&a, "note").is_empty() {
            return Ok(blocked("need.note", json!({})));
        }
    }
    let verdict = score::verdict(&item["spec"], v);
    (r["value"], r["verdict"]) = (num(v), json!(verdict));
    push(&mut rec, &id, r);
    measured(cx, &mut rec, &id, verdict, ask, &vars, old, Some(with_unit(&item, &num(v))))
}

fn push(rec: &mut Rec, id: &str, reading: Value) {
    if let Some(all) = slot(rec, id)["readings"].as_array_mut() {
        all.push(reading);
    }
}

#[allow(clippy::too_many_arguments)]
fn measured(cx: &Cx, rec: &mut Rec, id: &str, verdict: Option<&str>, ask: &str, vars: &Value, old: Option<String>, new: Option<String>) -> Rpc {
    let a = slot(rec, id);
    a["at"] = json!(cx.now);
    // The guidance is read again for every new value outside the limits.
    if matches!(verdict, Some("out" | "critical")) {
        (a["seen"], a["skipped"]) = (Value::Null, json!(false));
    }
    store::save(cx, rec)?;
    log(cx, rec, "did.measured", vars, ask, old, new)?;
    answer_to(cx, rec)
}

fn pass(cx: &Cx, args: &Value) -> Rpc {
    let mut rec = store::asked(cx.c, "inspection", args)?;
    let (id, why) = (s(args, "section"), fit(&s(args, "why"), REASON_MAX)?);
    let section = form::sections(&rec.data["form"]).find(|x| x["id"] == id.as_str() && x["gate"] == true).cloned().ok_or_else(|| user("error.invalid"))?;
    if why.is_empty() {
        return Err(user("error.required"));
    }
    if rec.status != "open" || score::view(&rec.data, &HashSet::new()).locked.contains(&id.as_str()) {
        return wrong_state();
    }
    rec.data["passed"][&id] = json!({ "why": why, "by": cx.who, "at": cx.now });
    store::save(cx, &mut rec)?;
    let name = filled(s(&section, "title")).unwrap_or_else(|| score::text(&section["items"][0], "ask").into());
    log(cx, &rec, "did.passed", &json!({}), &name, None, Some(why))?;
    answer_to(cx, &rec)
}

// ---------- from finishing to approval ----------

fn finish(cx: &Cx, args: &Value) -> Rpc {
    let mut rec = store::asked(cx.c, "inspection", args)?;
    if let Some(c) = moved_on(cx, &rec, args)? {
        return Ok(c);
    }
    if rec.status != "open" {
        return wrong_state();
    }
    let ids = action_ids(cx)?;
    let v = score::view(&rec.data, &ids);
    let missing = missing_of(&v);
    if missing.is_empty() && !v.locked.is_empty() {
        return Ok(blocked("block.locked", json!({})));
    }
    if !missing.is_empty() {
        let mut out = blocked("block.items", json!({ "n": missing.len() }));
        out["missing"] = json!(missing);
        return Ok(out);
    }
    let asks = rec.data["form"]["approval"] == true;
    rec.status = if asks { "approval" } else { "done" }.into();
    rec.data["finished"] = json!(cx.now);
    (rec.data["sent_back"], rec.data["approval"]) = (Value::Null, Value::Null);
    store::save(cx, &mut rec)?;
    let (what, now) = if asks { ("did.asked", "status.approval") } else { ("did.finished", "status.done") };
    log(cx, &rec, what, &json!({}), "field.status", Some("status.open".into()), Some(now.into()))?;
    if !asks {
        to_controls(cx, &rec)?;
    }
    let mut out = answer_to(cx, &rec)?;
    out["flags"] = json!(flags(cx, &rec)?);
    Ok(out)
}

fn missing_of(v: &View) -> Vec<Value> {
    v.missing.iter().map(|(i, why)| json!({ "item": i["id"], "ask": i["ask"], "why": why })).collect()
}

fn to_controls(cx: &Cx, rec: &Rec) -> Out<()> {
    risks::from_inspection(cx, rec, score::view(&rec.data, &HashSet::new()).score["pct"].as_f64())
}

/// The problems nobody decided about yet, each with an action written by rule.
pub fn flags(cx: &Cx, rec: &Rec) -> Out<Vec<Value>> {
    let ids = action_ids(cx)?;
    let v = score::view(&rec.data, &ids);
    let older = older(cx, rec)?;
    v.undecided.iter().map(|i| flag(cx, rec, i, &older)).collect()
}

fn flag(cx: &Cx, rec: &Rec, item: &Value, older: &Map<String, Value>) -> Rpc {
    let id = score::text(item, "id");
    let a = &rec.data["answers"][id];
    let measure = item["type"] == "measure";
    let verdict = if measure { score::worst(a).map(|r| r["verdict"].clone()) } else { None };
    let priority = if verdict == Some(json!("critical")) { "high" } else { "medium" };
    let (note, ask) = (score::text(a, "note"), score::text(item, "ask"));
    let first = note.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or(ask);
    Ok(json!({ "item": id, "ask": ask, "answer": shown(cx, item, a), "note": note, "verdict": verdict,
        "title": first.chars().take(store::TITLE_MAX).collect::<String>(), "type": if measure { "nonconformity" } else { "corrective" },
        "priority": priority, "due": actions::default_due(cx, priority)?, "actions": [], "older": older.get(id).cloned().unwrap_or_else(|| json!([])) }))
}

fn decide(cx: &Cx, args: &Value) -> Rpc {
    let rec = store::asked(cx.c, "inspection", args)?;
    let known = |id: &str| form::find(&rec.data["form"], id).ok_or_else(|| user("error.invalid"));
    let rows = |key: &str| args[key].as_array().cloned().unwrap_or_default();
    let ids = action_ids(cx)?;
    let mut made = vec![];
    for m in rows("make") {
        let id = s(&m, "item");
        known(&id)?;
        // A second press must not make them all again.
        if !score::live(&rec.data["answers"][&id], &ids).is_empty() {
            continue;
        }
        let mut set = m.clone();
        set["source"] = json!({ "kind": "inspection", "id": rec.id, "item": id });
        let a = actions::create(cx, &set, rec.sample)?;
        made.push(json!({ "id": a.id, "no": a.no }));
    }
    for l in rows("link") {
        let id = s(&l, "item");
        known(&id)?;
        let a = store::get(cx.c, "action", l["action"].as_i64().unwrap_or(0))?;
        attach(cx, rec.id, &id, &a)?;
        store::log(cx, &a, "did.linked", &json!({}), Some(Change { field: "kind.inspection", old: None, new: Some(rec.no.clone()) }))?;
    }
    let mut rec = store::get(cx.c, "inspection", rec.id)?;
    let mut skipped = vec![];
    for id in rows("skip").iter().filter_map(Value::as_str) {
        let ask = form::find(&rec.data["form"], id).map(|i| s(i, "ask")).ok_or_else(|| user("error.invalid"))?;
        let a = slot(&mut rec, id);
        if a["skipped"] != true {
            a["skipped"] = json!(true);
            skipped.push(ask);
        }
    }
    if !skipped.is_empty() {
        store::save(cx, &mut rec)?;
    }
    for ask in skipped {
        log(cx, &rec, "did.changed", &json!({}), &ask, None, Some("verdict.skipped".into()))?;
    }
    let mut out = answer_to(cx, &rec)?;
    out["made"] = json!(made);
    Ok(out)
}

/// Links an action to a question.
pub fn attach(cx: &Cx, inspection: i64, item: &str, action: &Rec) -> Out<()> {
    let mut rec = store::get(cx.c, "inspection", inspection)?;
    let ask = form::find(&rec.data["form"], item).map(|i| s(i, "ask")).ok_or_else(|| user("error.invalid"))?;
    let a = slot(&mut rec, item);
    if a["actions"].as_array().is_some_and(|all| all.contains(&json!(action.id))) {
        return Ok(());
    }
    a["skipped"] = json!(false);
    if let Some(all) = a["actions"].as_array_mut() {
        all.push(json!(action.id));
    }
    store::save(cx, &mut rec)?;
    log(cx, &rec, "did.linked", &json!({}), &ask, None, Some(action.no.clone()))
}

/// What comes before an action about a value outside the limits: reading the guidance, then a note.
pub fn holds_back(cx: &Cx, source: &Value) -> Out<Option<Value>> {
    let (true, Some(id), Some(item)) = (source["kind"] == "inspection", source["id"].as_i64(), source["item"].as_str()) else { return Ok(None) };
    let rec = store::get(cx.c, "inspection", id)?;
    let question = form::find(&rec.data["form"], item).ok_or_else(|| user("error.invalid"))?;
    let step = score::measured(question, &rec.data["answers"][item], false)["step"].clone();
    Ok(step.as_str().filter(|x| ["seen", "note"].contains(x)).map(|x| blocked(&format!("need.{x}"), json!({}))))
}

fn reopen(cx: &Cx, args: &Value) -> Rpc {
    let mut rec = store::asked(cx.c, "inspection", args)?;
    if let Some(c) = moved_on(cx, &rec, args)? {
        return Ok(c);
    }
    if rec.status == "open" {
        return wrong_state();
    }
    back_to_open(cx, &mut rec, "did.reopened")?;
    answer_to(cx, &rec)
}

fn back_to_open(cx: &Cx, rec: &mut Rec, what: &str) -> Out<()> {
    let old = std::mem::replace(&mut rec.status, "open".into());
    let approver = rec.data["approval"]["by"]["name"].as_str().map(String::from);
    (rec.data["finished"], rec.data["approval"]) = (Value::Null, Value::Null);
    store::save(cx, rec)?;
    log(cx, rec, what, &json!({}), "field.status", Some(format!("status.{old}")), Some("status.open".into()))?;
    if approver.is_some() {
        log(cx, rec, "did.changed", &json!({}), "field.approval", approver, None)?;
    }
    Ok(())
}

fn approve(cx: &Cx, args: &Value) -> Rpc {
    let mut rec = store::asked(cx.c, "inspection", args)?;
    if let Some(c) = moved_on(cx, &rec, args)? {
        return Ok(c);
    }
    if rec.status != "approval" {
        return wrong_state();
    }
    let by = store::who(cx, &args["by"])?;
    if by.is_null() {
        return Err(user("error.required"));
    }
    let date = clock::date(&s(args, "date")).ok_or_else(|| user("error.required"))?;
    if date > cx.today() {
        return Err(user("error.future"));
    }
    let sign = store::signature(cx, &args["sign"], Some(rec.id))?["file"].clone();
    if store::signs_another(&rec.data["answers"], &sign, &Value::Null) {
        return Err(user("error.sign"));
    }
    let name = filled(fit(&s(args, "name"), 80)?).unwrap_or_else(|| s(&by, "name"));
    let approver = s(&by, "name");
    rec.data["approval"] = json!({ "by": by, "date": clock::iso(date), "sign": sign, "name": name });
    rec.status = "done".into();
    store::save(cx, &mut rec)?;
    log(cx, &rec, "did.approved", &json!({}), "field.approval", None, Some(approver))?;
    to_controls(cx, &rec)?;
    answer_to(cx, &rec)
}

fn send_back(cx: &Cx, args: &Value) -> Rpc {
    let mut rec = store::asked(cx.c, "inspection", args)?;
    if let Some(c) = moved_on(cx, &rec, args)? {
        return Ok(c);
    }
    if rec.status != "approval" {
        return wrong_state();
    }
    let why = fit(&s(args, "why"), REASON_MAX)?;
    if why.is_empty() {
        return Err(user("error.required"));
    }
    rec.data["sent_back"] = json!({ "why": why, "at": cx.now });
    back_to_open(cx, &mut rec, "did.moved")?;
    log(cx, &rec, "did.sent_back", &json!({}), "field.why", None, Some(why))?;
    answer_to(cx, &rec)
}

// ---------- the rest ----------

/// First page and answers go along. What proves who did what and when does not.
fn copy(cx: &Cx, args: &Value) -> Rpc {
    let from = store::asked(cx.c, "inspection", args)?;
    let own_title = from.title != auto_title(&from.data);
    let mut data = from.data.clone();
    (data["at"], data["started"]) = (json!(cx.now), json!(cx.now));
    for key in ["finished", "summary", "approval", "sent_back"] {
        data[key] = Value::Null;
    }
    (data["passed"], data["doc_no"]) = (json!({}), json!(""));
    let mut answers = Map::new();
    for (id, a) in from.data["answers"].as_object().into_iter().flatten() {
        let Some(item) = form::find(&from.data["form"], id) else { continue };
        let mut new = blank();
        for key in ["value", "note", "photos"] {
            new[key] = a[key].clone();
        }
        new["at"] = json!(cx.now);
        if item["type"] == "signature" {
            new["value"] = Value::Null;
        }
        let kept = score::last(a).into_iter().filter(|r| !r["value"].is_null());
        new["readings"] = kept
            .map(|r| json!({ "id": unique(), "sample": r["sample"], "value": r["value"], "by": null, "at": null, "verdict": r["verdict"], "try": 1, "skip": null }))
            .collect();
        answers.insert(id.clone(), new);
    }
    data["answers"] = Value::Object(answers);
    let title = if own_title { from.title.clone() } else { auto_title(&data) };
    let rec = store::insert(cx, "inspection", "open", &title, &data, from.sample)?;
    log(cx, &rec, "did.copied", &json!({}), "kind.inspection", None, Some(from.no))?;
    answer_to(cx, &rec)
}

fn delete(cx: &Cx, args: &Value) -> Rpc {
    let mut n = 0;
    for id in store::ids(args) {
        let Some(rec) = store::find(cx.c, "inspection", id)? else { continue };
        n += i64::from(store::delete(cx, "inspection", id)?);
        drop_files(cx, &files_of(&rec.data))?;
    }
    Ok(json!({ "n": n }))
}

fn summary(cx: &Cx, args: &Value) -> Rpc {
    let mut rec = store::asked(cx.c, "inspection", args)?;
    let given = &args["summary"];
    let part = |k: &str| fit(&s(given, k), store::TEXT_MAX);
    let new = if given.is_object() { json!({ "bad": part("bad")?, "todo": part("todo")?, "next": part("next")? }) } else { Value::Null };
    if rec.data["summary"] != new {
        rec.data["summary"] = new;
        store::save(cx, &mut rec)?;
        store::log(cx, &rec, "did.changed", &json!({}), Some(Change { field: "field.summary", old: None, new: None }))?;
    }
    answer_to(cx, &rec)
}

// ---------- reading ----------

/// Open actions about the same question of the same checklist at the same place, from inspections before this one.
fn older(cx: &Cx, rec: &Rec) -> Out<Map<String, Value>> {
    let sql = "SELECT a.id, a.no, a.title, json_extract(a.data, '$.source.item'), json_extract(i.data, '$.place') FROM records a
        JOIN records i ON i.id = json_extract(a.data, '$.source.id') AND i.kind = 'inspection'
        WHERE a.kind = 'action' AND a.archived = 0 AND a.status IN ('todo', 'doing') AND json_extract(a.data, '$.source.kind') = 'inspection'
        AND i.id <> ?1 AND json_extract(i.data, '$.checklist.id') = ?2 AND json_extract(i.data, '$.at') <= ?3 ORDER BY a.id";
    let rows = db::all(cx.c, sql, params![rec.id, rec.data["checklist"]["id"].as_i64(), rec.data["at"].as_i64()], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<String>>(3)?, r.get::<_, Option<String>>(4)?))
    })?;
    let fold = |x: &str| x.trim().to_lowercase();
    let mut out = Map::new();
    for (id, no, title, item, place) in rows {
        let (Some(item), true) = (item, fold(&place.unwrap_or_default()) == fold(rec.text("place"))) else { continue };
        if rec.data["answers"][&item]["actions"].as_array().is_some_and(|a| a.contains(&json!(id))) {
            continue;
        }
        if let Some(all) = out.entry(item).or_insert_with(|| json!([])).as_array_mut() {
            all.push(json!({ "id": id, "no": no, "title": title }));
        }
    }
    Ok(out)
}

/// What the numbers were the last time this checklist was finished.
fn previous(cx: &Cx, rec: &Rec, v: &View) -> Out<Map<String, Value>> {
    let mut out = Map::new();
    let numeric: Vec<&Value> = v.visible.iter().map(|x| x.item).filter(|i| i["type"] == "measure" || i["type"] == "number").collect();
    if numeric.is_empty() {
        return Ok(out);
    }
    let sql = "SELECT id FROM records WHERE kind = 'inspection' AND status IN ('done', 'approval') AND id <> ?1 AND json_extract(data, '$.checklist.id') = ?2
        AND json_extract(data, '$.at') <= ?3 ORDER BY json_extract(data, '$.at') DESC, id DESC LIMIT 1";
    let id: Option<i64> = db::one(cx.c, sql, params![rec.id, rec.data["checklist"]["id"].as_i64(), rec.data["at"].as_i64()], |r| r.get(0))?;
    let Some(before) = id.map(|id| store::get(cx.c, "inspection", id)).transpose()? else { return Ok(out) };
    for item in numeric {
        let id = score::text(item, "id");
        let a = &before.data["answers"][id];
        let value = if item["type"] == "measure" { score::measured(item, a, false)["avg"].clone() } else { a["value"].clone() };
        if !value.is_null() {
            out.insert(id.into(), json!({ "at": before.data["at"], "value": value, "shown": with_unit(item, &value) }));
        }
    }
    Ok(out)
}

/// Everything about one inspection.
pub fn state(cx: &Cx, rec: &Rec) -> Rpc {
    let mut rec = rec.clone();
    for (_, a) in rec.data["answers"].as_object_mut().into_iter().flatten() {
        for r in a["readings"].as_array_mut().into_iter().flatten() {
            r["editable"] = json!(rec.status == "open" && correctable(cx.now, r));
        }
    }
    let ids = action_ids(cx)?;
    let v = score::view(&rec.data, &ids);
    let answer = |i: &Value| &rec.data["answers"][score::text(i, "id")];
    let mut out = rec.json();
    let id_of = |i: &Value| i["id"].clone();
    out["visible"] = v.visible.iter().map(|x| id_of(x.item)).collect();
    out["flagged"] = v.flagged.iter().map(|i| id_of(i)).collect();
    out["undecided"] = v.undecided.iter().map(|i| id_of(i)).collect();
    out["missing"] = json!(missing_of(&v));
    out["locked"] = json!(v.locked);
    out["score"] = v.score.clone();
    out["sections"] = json!(v.sections);
    (out["done"], out["total"]) = (json!(v.done), json!(v.total));
    let measures = v.visible.iter().filter(|x| x.item["type"] == "measure" && !answer(x.item)["readings"][0].is_null());
    out["measured"] = measures.map(|x| (score::text(x.item, "id").to_string(), score::measured(x.item, answer(x.item), !score::live(answer(x.item), &ids).is_empty()))).collect();
    out["shown"] = v.visible.iter().filter_map(|x| Some((score::text(x.item, "id").to_string(), json!(shown(cx, x.item, answer(x.item))?)))).collect();
    out["previous"] = json!(previous(cx, &rec, &v)?);
    out["older"] = json!(older(cx, &rec)?);
    if rec.text("doc_no").is_empty() {
        out["doc_no"] = json!(rec.no);
    }
    let mut linked = actions::of_source(cx, "inspection", rec.id)?;
    for (id, a) in rec.data["answers"].as_object().into_iter().flatten() {
        let live = score::live(a, &ids);
        for action in &live {
            if !linked.iter().any(|x| x["id"] == *action) {
                linked.push(actions::row(cx, &store::get(cx.c, "action", *action)?)?);
            }
        }
        out["answers"][id]["actions"] = json!(live);
    }
    out["actions"] = json!(linked);
    Ok(out)
}

pub fn detail(cx: &Cx, args: &Value) -> Rpc {
    state(cx, &store::asked(cx.c, "inspection", args)?)
}

/// The different people, by name, for a filter.
pub fn people<'a>(all: impl Iterator<Item = &'a Value>) -> Vec<Value> {
    let mut out: Vec<Value> = vec![];
    for p in all.filter(|p| !p["id"].is_null()) {
        if !out.iter().any(|x| x["id"] == p["id"]) {
            out.push(json!({ "id": p["id"], "name": p["name"] }));
        }
    }
    out.sort_by_key(|p| s(p, "name"));
    out
}

fn row(r: &Rec, ids: &HashSet<i64>) -> Value {
    let v = score::view(&r.data, ids);
    let mut out = r.base();
    for key in ["place", "inspector", "at", "started", "finished", "checklist"] {
        out[key] = r.data[key].clone();
    }
    out["score"] = v.score;
    (out["flags"], out["undecided"]) = (json!(v.flagged.len()), json!(v.undecided.len()));
    (out["done"], out["total"]) = (json!(v.done), json!(v.total));
    out["approver"] = r.data["approval"]["by"].clone();
    out["approval"] = json!(r.data["approval"].is_object());
    out
}

pub fn list(cx: &Cx, args: &Value) -> Rpc {
    let f = &args["f"];
    let all = store::all(cx.c, "inspection")?;
    let base: Vec<&Rec> = all.iter().filter(|r| r.archived == (f["archived"] == true)).collect();
    let n = |status: &str| base.iter().filter(|r| r.status == status).count();
    let counts = json!({ "open": n("open"), "approval": n("approval"), "done": n("done"), "all": base.len() });
    let mut lists: Vec<Value> = vec![];
    for r in &base {
        let c = &r.data["checklist"];
        if !lists.iter().any(|x| x["id"] == c["id"]) {
            lists.push(json!({ "id": c["id"], "title": c["title"] }));
        }
    }
    let options = json!({ "places": store::used(base.iter().map(|r| r.text("place").into())), "checklists": lists,
        "inspectors": people(base.iter().map(|r| &r.data["inspector"])), "approvers": people(base.iter().map(|r| &r.data["approval"]["by"])) });
    let (from, to) = (clock::date(&s(f, "from")), clock::date(&s(f, "to")));
    let keep = |r: &&Rec| {
        let day = clock::day(r.data["at"].as_i64().unwrap_or(0));
        store::shown(f, r)
            && store::passes(f, "status", &r.status)
            && store::passes(f, "place", r.text("place"))
            && store::passes_id(f, "checklist", &r.data["checklist"])
            && store::passes_id(f, "inspector", &r.data["inspector"])
            && store::passes_id(f, "approver", &r.data["approval"]["by"])
            && from.is_none_or(|d| day >= d)
            && to.is_none_or(|d| day <= d)
            && store::found(&args["q"], &[&r.title, &r.no, r.text("place"), r.text("doc_no"), score::text(&r.data["checklist"], "title"), score::text(&r.data["inspector"], "name")])
    };
    let ids = action_ids(cx)?;
    let mut rows: Vec<Value> = all.iter().filter(keep).map(|r| row(r, &ids)).collect();
    match args["sort"].as_str() {
        Some("title") => rows.sort_by_key(|r| s(r, "title").to_lowercase()),
        Some("score") => rows.sort_by(|a, b| {
            let pct = |r: &Value| r["score"]["pct"].as_f64().unwrap_or(f64::NEG_INFINITY);
            pct(b).total_cmp(&pct(a))
        }),
        Some(key @ ("started" | "finished")) => rows.sort_by_key(|r| std::cmp::Reverse(r[key].as_i64())),
        _ => {}
    }
    Ok(store::page(rows, args, json!({ "counts": counts, "options": options })))
}
