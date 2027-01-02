//! Work permits: asked for, cut off and locked, issued, worked, handed back and closed.
use crate::guard::{self, block, blocked, changed, choice, has, id_of, list as items, moved, need_person, need_text, noted, put_text, put_who, same};
use crate::store::{self, Change, Cx, Rec, TEXT_MAX, TITLE_MAX, asked, fit, insert, log, save, stale};
use crate::{actions, clock, ptypes, risks};
use chrono::{NaiveDateTime, NaiveTime};
use clock::MINUTE;
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, not_found, s, user};
use plugin_kit::serde_json::{Value, json};

const HOUR: i64 = 60 * MINUTE;
pub const ENERGY: &[&str] = &["electric", "valve", "stored", "machine"];
pub const METHODS: &[&str] = &["dead", "tag", "pin", "vent"];
const FIELDS: &[(&str, &str)] = &[
    ("title", "field.title"), ("type", "field.type"), ("description", "field.description"), ("zone", "field.zone"), ("place", "field.place"),
    ("equipment", "field.equipment"), ("start", "field.start"), ("end", "field.end"), ("holder", "field.holder"), ("crew", "field.crew"),
    ("points", "field.points"), ("extra", "field.extra"), ("notes", "field.note"), ("job", "kind.job"), ("risks", "kind.risk"),
];

pub fn call(cx: &Cx, method: &str, args: &Value) -> Rpc {
    match method {
        "permit.save" => save_permit(cx, args),
        "permit.pause" => pause(cx, args),
        "permit.archive" => archive(cx, args),
        "permit.again" => again(cx, args),
        _ => {
            let mut r = asked(cx.c, "permit", args)?;
            if guard::outdated(&r, args) {
                return Ok(json!({ "conflict": view(cx, &r)? }));
            }
            let done = match method {
                "permit.point" => point(cx, &mut r, args),
                "permit.lock" => lock(cx, &mut r, args),
                "permit.issue" => issue(cx, &mut r, args),
                "permit.resume" => resume(cx, &mut r, args),
                "permit.extend" => extend(cx, &mut r, args),
                "permit.read" => read(cx, &mut r, args),
                "permit.return" => hand_back(cx, &mut r, args),
                "permit.close" => close(cx, &mut r, args),
                "permit.cancel" => cancel(cx, &mut r, args),
                _ => return Err(not_found(method)),
            }?;
            Ok(if done.is_empty() { json!({ "record": view(cx, &r)? }) } else { blocked(done) })
        }
    }
}

/// What stood in the way, or nothing when it is done.
type Stops = Out<Vec<Value>>;

fn wrong_state() -> Stops {
    Ok(vec![block("block.state", json!({}))])
}

// ---------- kinds ----------

/// Every kind of permit with what the person changed in the settings.
pub fn types(cx: &Cx) -> Rpc {
    let kept = &store::prefs(cx.c)?["types"];
    let mut out = ptypes::defaults(cx);
    for kind in ptypes::KINDS {
        for (key, v) in kept[kind].as_object().into_iter().flatten() {
            out[kind][key] = v.clone();
        }
    }
    Ok(out)
}

/// Keeps only what differs from the default, so that the rest stays in the language of the app. Null takes the changes away.
pub fn keep_type(cx: &Cx, prefs: &mut Value, kind: &str, new: &Value) {
    let usual = &ptypes::defaults(cx)[kind];
    let mut own = json!({});
    for (key, v) in new.as_object().into_iter().flatten().filter(|(key, v)| usual[key] != **v) {
        own[key] = v.clone();
    }
    if let Some(all) = prefs["types"].as_object_mut() {
        if own.as_object().is_some_and(|o| o.is_empty()) { all.remove(kind) } else { all.insert(kind.into(), own) };
    }
}

// ---------- time ----------

/// Start and end from a typed start and the time of the end. An end that is not after the start is on the next day.
pub fn span(start: &str, end: &str) -> Option<(i64, i64)> {
    let start = NaiveDateTime::parse_from_str(start, "%Y-%m-%dT%H:%M").ok()?;
    let end = NaiveTime::parse_from_str(end, "%H:%M").ok()?;
    let day = if end <= start.time() { clock::plus_days(start.date(), 1) } else { start.date() };
    Some((clock::moment(start), clock::moment(day.and_time(end))))
}

/// The status it has now: work whose time is over has expired, also when nobody was there to see it.
pub fn status(cx: &Cx, r: &Rec) -> String {
    let over = ["working", "paused"].contains(&r.status.as_str()) && r.data["end"].as_i64().is_some_and(|end| end <= cx.now);
    if over { "expired".into() } else { r.status.clone() }
}

pub fn is_live(status: &str) -> bool {
    ["working", "paused", "expired", "returned"].contains(&status)
}

fn next_reading(cx: &Cx, r: &Rec) -> Option<i64> {
    let every = r.data["form"]["reading"]["every"].as_i64()?;
    let last = r.data["readings"].get(0).and_then(|x| x["at"].as_i64());
    let from = [last, r.data["issued"].as_i64(), r.data["resumed"].as_i64()].into_iter().flatten().max()?;
    (status(cx, r) == "working").then_some(from + every * MINUTE)
}

// ---------- overlaps ----------

/// Permits whose work or locks are still there.
fn live(cx: &Cx) -> Out<Vec<Rec>> {
    let ids = db::all(cx.c, "SELECT id FROM records WHERE kind = 'permit' AND status IN ('working', 'paused', 'returned') ORDER BY id", [], |r| r.get::<_, i64>(0))?;
    ids.into_iter().map(|id| store::get(cx.c, "permit", id)).collect()
}

fn shared(a: &Rec, b: &Rec) -> Vec<String> {
    let has = |name: &str| items(&b.data["points"]).iter().any(|p| same(&s(p, "name"), name));
    items(&a.data["points"]).iter().map(|p| s(p, "name")).filter(|name| has(name)).collect()
}

fn overlaps(cx: &Cx, r: &Rec, live: &[Rec]) -> Vec<Value> {
    let now = status(cx, r);
    if now != "asked" && !is_live(&now) {
        return vec![];
    }
    live.iter().filter(|o| o.id != r.id && o.sample == r.sample).filter_map(|o| {
        let points = shared(r, o);
        let zone = !r.text("zone").is_empty() && same(r.text("zone"), o.text("zone"));
        let why = if !points.is_empty() { "point" } else if zone { "zone" } else { return None };
        Some(json!({ "id": o.id, "no": o.no, "title": o.title, "zone": o.data["zone"], "points": points, "why": why }))
    }).collect()
}

// ---------- asking ----------

fn save_permit(cx: &Cx, args: &Value) -> Rpc {
    let old = args["id"].is_i64().then(|| asked(cx.c, "permit", args)).transpose()?;
    let sample = match &old {
        Some(r) => r.sample,
        None => args["sample"] == true || guard::from_sample(cx, "job", &args["set"]["job"])? || guard::from_sample(cx, "risk", &args["set"]["risks"])?,
    };
    let set = &guard::of_sample(&args["set"], sample);
    if let Some(r) = &old {
        if stale(r, args) {
            return Ok(json!({ "conflict": view(cx, r)? }));
        }
        let now = status(cx, r);
        let small = set.as_object().is_some_and(|o| o.keys().all(|k| k == "crew" || k == "notes"));
        if now != "asked" && !(small && ["working", "paused"].contains(&now.as_str())) {
            return Ok(blocked(wrong_state()?));
        }
    }
    let mut data = old.as_ref().map_or_else(|| json!({ "type": "", "form": null, "description": "", "zone": "", "place": "", "equipment": "", "start": null, "end": null,
        "holder": null, "issuer": null, "issued": null, "resumed": null, "crew": [], "points": [], "extra": {}, "notes": "", "readings": [], "pause": null, "extended": 0,
        "returned": null, "tests": [], "job": null, "risks": [] }), |r| r.data.clone());
    let title = match &old {
        Some(r) if !has(set, "title") => r.title.clone(),
        _ => store::title(set, "title")?,
    };
    let kind = if has(set, "type") { choice(&set["type"], ptypes::KINDS)? } else { Some(s(&data, "type")).filter(|t| !t.is_empty()).unwrap_or_else(|| "isolation".into()) };
    if data["type"] != kind.as_str() {
        data["form"] = types(cx)?[&kind].clone();
        data["type"] = json!(kind);
    }
    for (key, max) in [("description", TEXT_MAX), ("zone", TITLE_MAX), ("place", TITLE_MAX), ("equipment", TITLE_MAX), ("notes", TEXT_MAX)] {
        put_text(set, key, max, &mut data)?;
    }
    put_who(cx, set, "holder", &mut data)?;
    if data["holder"].is_null() {
        return Err(user("error.required"));
    }
    if has(set, "job") {
        data["job"] = json!(id_of(&set["job"]).map(|id| store::get(cx.c, "job", id)).transpose()?.map(|j| j.id));
    }
    if has(set, "risks") {
        data["risks"] = json!(guard::known(cx, "risk", &set["risks"])?);
    }
    if has(set, "points") {
        data["points"] = json!(points(&data["points"], &set["points"])?);
    }
    if has(set, "extra") {
        let mut extra = json!({});
        for x in items(&data["form"]["extra"]) {
            extra[s(x, "key")] = json!(fit(&s(&set["extra"], &s(x, "key")), TEXT_MAX)?);
        }
        data["extra"] = extra;
    }
    let max = data["form"]["max"].as_i64().unwrap_or(24);
    set_time(cx, set, max, &mut data)?;

    let mut stops = vec![];
    if has(set, "crew") {
        let gone = crew(cx, &set["crew"], &mut data)?;
        if !gone.is_empty() {
            stops.push(block("block.lock_on", json!({ "names": guard::names(&gone) })));
        }
    }
    if old.as_ref().is_none_or(|r| r.status == "asked") {
        stops.extend(unfilled(&data));
        let long = data["end"].as_i64().zip(data["start"].as_i64()).is_some_and(|(end, start)| end - start > max * HOUR);
        if long {
            stops.push(block("block.too_long", json!({ "hours": max })));
        }
    }
    if !stops.is_empty() {
        return Ok(blocked(stops));
    }
    let r = match old {
        None => insert(cx, "permit", "asked", &title, &data, sample)?,
        Some(mut r) => {
            let before = r.json();
            r.title = title;
            r.data = data;
            save(cx, &mut r)?;
            changed(cx, &r, &before, FIELDS)?;
            r
        }
    };
    Ok(json!({ "record": view(cx, &r)? }))
}

fn set_time(cx: &Cx, set: &Value, max: i64, data: &mut Value) -> Out<()> {
    let given = |key: &str| set[key].as_str().filter(|x| !x.is_empty());
    let (start, end) = (given("start"), given("end"));
    if start.is_none() && end.is_none() && data["start"].is_i64() {
        return Ok(());
    }
    let format = "%Y-%m-%dT%H:%M";
    let start = start.map_or_else(|| clock::local(data["start"].as_i64().unwrap_or(cx.now)).format(format).to_string(), String::from);
    let end = match end {
        Some(x) => Some(x.to_string()),
        None => data["end"].as_i64().map(|x| clock::local(x).format("%H:%M").to_string()),
    };
    let (from, to) = match end {
        Some(end) => span(&start, &end),
        None => clock::typed(&start).map(|from| (from, from + max.min(4) * HOUR)),
    }.ok_or_else(|| user("error.invalid"))?;
    data["start"] = json!(from);
    data["end"] = json!(to);
    Ok(())
}

/// The points as sent. One that was already confirmed stays so only while it is the same point.
fn points(old: &Value, new: &Value) -> Out<Vec<Value>> {
    let mut out: Vec<Value> = vec![];
    for p in items(new).iter().take(100) {
        let name = fit(&s(p, "name"), TITLE_MAX)?;
        if name.is_empty() {
            continue;
        }
        let (place, energy) = (fit(&s(p, "place"), TITLE_MAX)?, if p["energy"].is_null() { "electric".into() } else { choice(&p["energy"], ENERGY)? });
        let before = items(old).iter().find(|o| p["id"].is_string() && o["id"] == p["id"]);
        if let Some(o) = before.filter(|o| o["name"] == name.as_str() && o["place"] == place.as_str() && o["energy"] == energy.as_str()) {
            out.push(o.clone());
            continue;
        }
        let taken: Vec<Value> = items(old).iter().chain(&out).cloned().collect();
        let id = before.map_or_else(|| guard::next_id("p", &taken), |o| s(o, "id"));
        out.push(json!({ "id": id, "name": name, "place": place, "energy": energy, "method": null, "value": "", "by": null, "at": null, "ok": false }));
    }
    Ok(out)
}

/// Sets the workers, keeping the locks they have. Gives those who were left out although their lock is on.
fn crew(cx: &Cx, new: &Value, data: &mut Value) -> Out<Vec<Value>> {
    let people = store::crew(cx, new)?;
    let old = items(&data["crew"]).to_vec();
    let gone = old.iter().filter(|o| o["on"] == true && !people.iter().any(|p| p["id"] == o["id"])).cloned().collect();
    data["crew"] = people.into_iter().map(|p| {
        old.iter().find(|o| o["id"] == p["id"]).cloned().unwrap_or_else(|| json!({ "id": p["id"], "name": p["name"], "lock": "", "on": false, "at": null }))
    }).collect();
    Ok(gone)
}

/// What the kind of permit asks for and is not there.
fn unfilled(data: &Value) -> Vec<Value> {
    let form = &data["form"];
    let mut out = vec![];
    if form["point"] == "must" && items(&data["points"]).is_empty() {
        out.push(block("block.point_need", json!({})));
    }
    let empty = |x: &&Value| x["must"] == true && s(&data["extra"], &s(x, "key")).is_empty();
    out.extend(items(&form["extra"]).iter().filter(empty).map(|x| block("block.extra", json!({ "label": x["label"] }))));
    out
}

/// What a new request like this one starts with. Nothing is saved.
fn again(cx: &Cx, args: &Value) -> Rpc {
    let r = asked(cx.c, "permit", args)?;
    let mut set = json!({ "title": r.title });
    for key in ["type", "description", "zone", "place", "equipment", "holder", "extra", "notes", "job", "risks"] {
        set[key] = r.data[key].clone();
    }
    set["crew"] = items(&r.data["crew"]).iter().map(|p| json!({ "id": p["id"], "name": p["name"] })).collect();
    set["points"] = items(&r.data["points"]).iter().map(|p| json!({ "name": p["name"], "place": p["place"], "energy": p["energy"] })).collect();
    let max = types(cx)?[r.text("type")]["max"].as_i64().unwrap_or(4);
    set["start"] = json!(clock::local(cx.now).format("%Y-%m-%dT%H:%M").to_string());
    set["end"] = json!(clock::local(cx.now + max.min(4) * HOUR).format("%H:%M").to_string());
    Ok(json!({ "set": set }))
}

// ---------- locks ----------

fn point(cx: &Cx, r: &mut Rec, args: &Value) -> Stops {
    if r.status != "asked" {
        return wrong_state();
    }
    let method = choice(&args["method"], METHODS)?;
    let by = need_person(cx, &args["by"])?;
    let value = fit(&s(args, "value"), TITLE_MAX)?;
    let p = r.data["points"].as_array_mut().and_then(|a| a.iter_mut().find(|p| p["id"] == args["point"])).ok_or_else(|| user("error.gone"))?;
    for (key, v) in [("method", json!(method)), ("value", json!(value)), ("by", by.clone()), ("at", json!(cx.now)), ("ok", json!(true))] {
        p[key] = v;
    }
    let line = [s(p, "name"), cx.t(&format!("method.{method}"), &[]), value, s(&by, "name")];
    save(cx, r)?;
    noted(cx, r, "did.checked", "field.points", &line.into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · "))?;
    Ok(vec![])
}

fn lock(cx: &Cx, r: &mut Rec, args: &Value) -> Stops {
    let (now, on) = (status(cx, r), args["on"] == true);
    if !["working", "paused"].contains(&now.as_str()) && (on || !is_live(&now)) {
        return wrong_state();
    }
    let who = id_of(&args["who"]).ok_or_else(|| user("error.invalid"))?;
    let given = fit(&s(args, "lock"), 40)?;
    let p = r.data["crew"].as_array_mut().and_then(|a| a.iter_mut().find(|p| p["id"] == who)).ok_or_else(|| user("error.gone"))?;
    let number = if given.is_empty() { s(p, "lock") } else { given };
    if on && number.is_empty() {
        return Err(user("error.required"));
    }
    p["lock"] = json!(number);
    p["on"] = json!(on);
    p["at"] = json!(cx.now);
    let line = [s(p, "name"), number].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
    save(cx, r)?;
    noted(cx, r, if on { "did.locked" } else { "did.unlocked" }, "field.crew", &line)?;
    Ok(vec![])
}

/// The names of the workers whose lock is still on.
pub fn locked(r: &Rec) -> Vec<Value> {
    items(&r.data["crew"]).iter().filter(|p| p["on"] == true).cloned().collect()
}

// ---------- moves ----------

/// What stands in the way of issuing before anyone has said who issues and ticked the boxes.
fn issue_stops(cx: &Cx, r: &Rec) -> Vec<Value> {
    let mut out = unfilled(&r.data);
    let open: Vec<Value> = items(&r.data["points"]).iter().filter(|p| p["ok"] != true).cloned().collect();
    if !open.is_empty() {
        out.push(block("block.points", json!({ "names": guard::names(&open) })));
    }
    if r.data["end"].as_i64().is_some_and(|end| end <= cx.now) {
        out.push(block("block.ended", json!({})));
    }
    out
}

fn is_holder(r: &Rec, by: &Value) -> bool {
    r.data["holder"]["id"] == by["id"]
}

fn issue(cx: &Cx, r: &mut Rec, args: &Value) -> Stops {
    if r.status != "asked" {
        return wrong_state();
    }
    let by = need_person(cx, &args["by"])?;
    let mut stops = issue_stops(cx, r);
    let missing = items(&r.data["form"]["checks"]).iter().enumerate().filter(|(n, _)| args["checks"][*n] != true).count();
    if missing > 0 {
        stops.push(block("block.checks", json!({ "n": missing })));
    }
    let found = overlaps(cx, r, &live(cx)?);
    let unseen: Vec<&str> = found.iter().filter(|o| !items(&args["overlaps"]).contains(&o["id"])).filter_map(|o| o["no"].as_str()).collect();
    if !unseen.is_empty() {
        stops.push(block("block.overlap", json!({ "nos": unseen.join(", ") })));
    }
    if is_holder(r, &by) {
        stops.push(block("block.same_person", json!({})));
    }
    if !stops.is_empty() {
        return Ok(stops);
    }
    r.status = "working".into();
    r.data["issuer"] = by;
    r.data["issued"] = json!(cx.now);
    r.data["seen_overlaps"] = found.iter().map(|o| o["no"].clone()).collect();
    save(cx, r)?;
    moved(cx, r, "did.issued", json!({ "name": r.data["issuer"]["name"] }), "status.asked", "status.working")?;
    Ok(vec![])
}

fn pause(cx: &Cx, args: &Value) -> Rpc {
    let why = need_text(args, "why", TEXT_MAX)?;
    let (mut n, mut failed) = (0, vec![]);
    for id in store::ids(args) {
        let Some(mut r) = store::find(cx.c, "permit", id)? else {
            failed.push(store::gone(id));
            continue;
        };
        if status(cx, &r) != "working" {
            failed.push(json!({ "id": r.id, "no": r.no }));
            continue;
        }
        halt(cx, &mut r, &why, false)?;
        n += 1;
    }
    Ok(json!({ "n": n, "failed": failed }))
}

fn halt(cx: &Cx, r: &mut Rec, why: &str, auto: bool) -> Out<()> {
    r.status = "paused".into();
    r.data["pause"] = json!({ "why": why, "at": cx.now, "auto": auto });
    save(cx, r)?;
    moved(cx, r, "did.paused", json!({}), "status.working", "status.paused")?;
    noted(cx, r, "did.paused", "field.note", why)
}

/// A failed reading that no passed one came after.
fn failed_reading(r: &Rec) -> bool {
    items(&r.data["readings"]).first().is_some_and(|x| x["ok"] != true)
}

fn resume_stops(r: &Rec) -> Vec<Value> {
    if failed_reading(r) { vec![block("block.reading", json!({}))] } else { vec![] }
}

fn recheck(r: &Rec, args: &Value) -> Option<Value> {
    (!items(&r.data["points"]).is_empty() && args["rechecked"] != true).then(|| block("block.recheck", json!({})))
}

fn resume(cx: &Cx, r: &mut Rec, args: &Value) -> Stops {
    if status(cx, r) != "paused" {
        return wrong_state();
    }
    let by = need_person(cx, &args["by"])?;
    let mut stops = resume_stops(r);
    stops.extend(recheck(r, args));
    if is_holder(r, &by) {
        stops.push(block("block.same_person", json!({})));
    }
    if !stops.is_empty() {
        return Ok(stops);
    }
    r.status = "working".into();
    r.data["pause"] = Value::Null;
    r.data["resumed"] = json!(cx.now);
    save(cx, r)?;
    moved(cx, r, "did.resumed", json!({ "name": by["name"] }), "status.paused", "status.working")?;
    Ok(vec![])
}

fn extend(cx: &Cx, r: &mut Rec, args: &Value) -> Stops {
    if status(cx, r) != "working" {
        return wrong_state();
    }
    let by = need_person(cx, &args["by"])?;
    let end = guard::moment(&args["end"])?;
    let (old, max) = (r.data["end"].as_i64().unwrap_or(0), r.data["form"]["max"].as_i64().unwrap_or(24));
    let mut stops: Vec<Value> = recheck(r, args).into_iter().collect();
    if by["id"] != r.data["issuer"]["id"] {
        stops.push(block("block.issuer", json!({})));
    }
    if end <= old {
        stops.push(block("block.later", json!({})));
    }
    if end > cx.now + max * HOUR {
        stops.push(block("block.too_long", json!({ "hours": max })));
    }
    if !stops.is_empty() {
        return Ok(stops);
    }
    r.data["end"] = json!(end);
    r.data["extended"] = json!(r.data["extended"].as_i64().unwrap_or(0) + 1);
    save(cx, r)?;
    log(cx, r, "did.extended", &json!({ "name": by["name"] }), Some(Change { field: "field.end", old: Some(guard::stamp(old)), new: Some(guard::stamp(end)) }))?;
    Ok(vec![])
}

fn read(cx: &Cx, r: &mut Rec, args: &Value) -> Stops {
    let now = status(cx, r);
    if !["working", "paused"].contains(&now.as_str()) || r.data["form"]["reading"].is_null() {
        return wrong_state();
    }
    let ok = args["ok"].as_bool().ok_or_else(|| user("error.required"))?;
    let by = need_person(cx, &args["by"])?;
    let value = fit(&s(args, "value"), TITLE_MAX)?;
    let readings = r.data["readings"].as_array_mut().ok_or_else(|| user("error.invalid"))?;
    let id = guard::next_id("r", readings);
    readings.insert(0, json!({ "id": id, "at": cx.now, "by": by, "ok": ok, "value": value }));
    let result = cx.t(if ok { "ptype.passed" } else { "ptype.not_passed" }, &[]);
    noted(cx, r, "did.read", "field.value", &[result, value, s(&by, "name")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · "))?;
    if ok || now == "paused" {
        save(cx, r)?;
    } else {
        halt(cx, r, &cx.t("ptype.failed_reading", &[]), true)?;
    }
    Ok(vec![])
}

fn return_stops(r: &Rec) -> Vec<Value> {
    let on = locked(r);
    if on.is_empty() { vec![] } else { vec![block("block.locks", json!({ "names": guard::names(&on) }))] }
}

fn hand_back(cx: &Cx, r: &mut Rec, args: &Value) -> Stops {
    let now = status(cx, r);
    if !["working", "paused", "expired"].contains(&now.as_str()) {
        return wrong_state();
    }
    let stops = return_stops(r);
    if !stops.is_empty() {
        return Ok(stops);
    }
    let note = fit(&s(args, "note"), TEXT_MAX)?;
    r.status = "returned".into();
    r.data["returned"] = json!({ "at": cx.now, "note": note });
    save(cx, r)?;
    moved(cx, r, "did.returned", json!({}), &format!("status.{now}"), "status.returned")?;
    if !note.is_empty() {
        noted(cx, r, "did.returned", "field.note", &note)?;
    }
    Ok(vec![])
}

fn close(cx: &Cx, r: &mut Rec, args: &Value) -> Stops {
    if r.status != "returned" {
        return wrong_state();
    }
    let by = need_person(cx, &args["by"])?;
    let note = need_text(args, "note", TEXT_MAX)?;
    if is_holder(r, &by) {
        return Ok(vec![block("block.same_person", json!({}))]);
    }
    let ok = args["ok"] == true;
    let test = json!({ "at": cx.now, "by": by, "ok": ok, "note": note });
    r.data["tests"].as_array_mut().ok_or_else(|| user("error.invalid"))?.insert(0, test);
    if ok {
        r.status = "closed".into();
        r.data["closed"] = json!({ "at": cx.now, "by": by });
    }
    save(cx, r)?;
    let result = cx.t(if ok { "ptype.passed" } else { "ptype.not_passed" }, &[]);
    noted(cx, r, "did.tested", "field.note", &format!("{result} · {note}"))?;
    if ok {
        moved(cx, r, "did.closed", json!({ "name": by["name"] }), "status.returned", "status.permit_closed")?;
    }
    Ok(vec![])
}

fn cancel(cx: &Cx, r: &mut Rec, args: &Value) -> Stops {
    if r.status != "asked" {
        return wrong_state();
    }
    let why = need_text(args, "why", TEXT_MAX)?;
    r.status = "cancelled".into();
    r.data["cancelled"] = json!({ "at": cx.now, "why": why });
    for p in r.data["points"].as_array_mut().into_iter().flatten() {
        p["ok"] = json!(false);
    }
    save(cx, r)?;
    moved(cx, r, "did.cancelled", json!({}), "status.asked", "status.cancelled")?;
    noted(cx, r, "did.cancelled", "field.note", &why)?;
    Ok(vec![])
}

fn archive(cx: &Cx, args: &Value) -> Rpc {
    let on = args["on"] != false;
    let (mut n, mut failed) = (0, vec![]);
    for id in store::ids(args) {
        let Some(mut r) = store::find(cx.c, "permit", id)? else {
            failed.push(store::gone(id));
            continue;
        };
        if on && !["closed", "cancelled"].contains(&r.status.as_str()) {
            failed.push(json!({ "id": r.id, "no": r.no }));
        } else if r.archived != on {
            r.archived = on;
            save(cx, &mut r)?;
            log(cx, &r, if on { "did.archived" } else { "did.restored" }, &json!({}), None)?;
            n += 1;
        }
    }
    Ok(json!({ "n": n, "failed": failed }))
}

// ---------- what a permit looks like ----------

fn row_in(cx: &Cx, r: &Rec, live: &[Rec], soon: i64) -> Value {
    let now = status(cx, r);
    let (start, end) = (r.data["start"].as_i64().unwrap_or(0), r.data["end"].as_i64().unwrap_or(0));
    let running = now == "working" || now == "paused";
    let left = if running { (end - cx.now).max(0) } else { 0 };
    let part = match now.as_str() {
        "asked" | "cancelled" => 0.0,
        _ if running && end > start => ((cx.now - start) as f64 / (end - start) as f64).clamp(0.0, 1.0),
        _ => 1.0,
    };
    let mut out = r.base();
    for key in ["type", "zone", "place", "equipment", "start", "end", "holder", "issuer"] {
        out[key] = r.data[key].clone();
    }
    out["left_ms"] = json!(left);
    out["part"] = json!(part);
    out["soon"] = json!(now == "working" && left <= soon * MINUTE);
    out["overlaps"] = json!(overlaps(cx, r, live).len());
    out["reading_late"] = json!(next_reading(cx, r).is_some_and(|at| at < cx.now));
    out["status"] = json!(now);
    out
}

fn soon(cx: &Cx) -> Out<i64> {
    Ok(store::prefs(cx.c)?["soon"].as_i64().unwrap_or(60))
}

pub fn row(cx: &Cx, r: &Rec) -> Rpc {
    Ok(row_in(cx, r, &live(cx)?, soon(cx)?))
}

/// The points with who else holds them. After closing, a lock stays only while another live permit needs it.
fn points_now(r: &Rec, live: &[Rec]) -> Vec<Value> {
    items(&r.data["points"]).iter().map(|p| {
        let needs = |o: &&Rec| o.id != r.id && o.sample == r.sample && items(&o.data["points"]).iter().any(|x| same(&s(x, "name"), &s(p, "name")));
        let shared = live.iter().find(needs).is_some();
        let mut out = p.clone();
        out["shared"] = json!(shared);
        out["ok"] = json!(p["ok"] == true && (r.status != "closed" || shared));
        out
    }).collect()
}

fn steps(cx: &Cx, r: &Rec) -> Vec<Value> {
    let now = status(cx, r);
    let step = |key: &str, state: &str, note: &str, vars: Value| json!({ "key": key, "state": state, "note": note, "vars": vars });
    let wait = |key: &str| step(key, "wait", "stage.later", json!({}));
    let points = items(&r.data["points"]);
    let ok = points.iter().filter(|p| p["ok"] == true).count();
    let issued = r.data["issued"].is_i64();
    let mut out = vec![step("ask", "done", "stage.at", json!({ "at": r.created }))];
    out.push(match points.len() {
        0 => step("points", "skip", "stage.none", json!({})),
        n if issued || ok == n => step("points", "done", "stage.points", json!({ "n": n })),
        _ if now == "cancelled" => wait("points"),
        n => step("points", "now", "stage.points_left", json!({ "n": ok, "of": n })),
    });
    out.push(match now.as_str() {
        _ if issued => step("issue", "done", "stage.by", json!({ "name": r.data["issuer"]["name"], "at": r.data["issued"] })),
        "cancelled" => step("issue", "stop", "stage.cancelled", json!({})),
        _ if ok == points.len() => step("issue", "now", "stage.next", json!({})),
        _ => wait("issue"),
    });
    out.push(match now.as_str() {
        "working" => step("work", "now", "stage.left", json!({ "at": r.data["end"] })),
        "paused" => step("work", "stop", "stage.paused", json!({ "at": r.data["pause"]["at"] })),
        "expired" => step("work", "stop", "stage.expired", json!({ "at": r.data["end"] })),
        "returned" | "closed" => step("work", "done", "stage.done", json!({})),
        _ => wait("work"),
    });
    out.push(match now.as_str() {
        "expired" => step("return", "now", "stage.next", json!({})),
        "returned" | "closed" => step("return", "done", "stage.at", json!({ "at": r.data["returned"]["at"] })),
        _ => wait("return"),
    });
    out.push(match now.as_str() {
        "returned" => step("close", "now", "stage.next", json!({})),
        "closed" => step("close", "done", "stage.at", json!({ "at": r.data["closed"]["at"] })),
        _ => wait("close"),
    });
    out
}

fn view(cx: &Cx, r: &Rec) -> Rpc {
    let live = live(cx)?;
    let mut out = r.json();
    for (k, v) in row_in(cx, r, &live, soon(cx)?).as_object().into_iter().flatten() {
        out[k] = v.clone();
    }
    let now = status(cx, r);
    let reading = !r.data["form"]["reading"].is_null();
    out["points"] = json!(points_now(r, &live));
    out["overlaps"] = json!(overlaps(cx, r, &live));
    out["steps"] = json!(steps(cx, r));
    out["next_reading"] = json!(next_reading(cx, r));
    let when = |on: bool, stops: Vec<Value>| if on { stops } else { vec![] };
    let going = ["working", "paused", "expired"].contains(&now.as_str());
    out["blocks"] = json!({ "issue": when(now == "asked", issue_stops(cx, r)), "resume": when(now == "paused", resume_stops(r)), "extend": [], "return": when(going, return_stops(r)) });
    let can: &[&str] = match now.as_str() {
        "asked" => &["issue", "cancel", "edit"],
        "working" => &["pause", "read", "extend", "return", "crew"],
        "paused" => &["resume", "read", "return", "crew"],
        "expired" => &["return"],
        "returned" => &["close"],
        _ => &[],
    };
    out["can"] = can.iter().copied().filter(|c| *c != "read" || reading).chain(["again"]).collect();
    let job = r.data["job"].as_i64().map(|id| store::find(cx.c, "job", id)).transpose()?.flatten();
    out["job"] = json!(job.map(|j| json!({ "id": j.id, "title": j.title })));
    out["risks"] = guard::found(cx, "risk", &r.data["risks"])?.iter().map(|x| risks::row(cx, x)).collect::<Out<Value>>()?;
    out["actions"] = json!(actions::of_source(cx, "permit", r.id)?);
    Ok(out)
}

pub fn detail(cx: &Cx, args: &Value) -> Rpc {
    view(cx, &asked(cx.c, "permit", args)?)
}

/// The permits of one job, the first asked for first.
pub fn of_job(cx: &Cx, job: i64) -> Out<Vec<Rec>> {
    let ids = db::all(cx.c, "SELECT id FROM records WHERE kind = 'permit' AND json_extract(data, '$.job') = ?1 ORDER BY id", [job], |r| r.get::<_, i64>(0))?;
    ids.into_iter().map(|id| store::get(cx.c, "permit", id)).collect()
}

pub fn list(cx: &Cx, args: &Value) -> Rpc {
    let (f, live, soon) = (&args["f"], live(cx)?, soon(cx)?);
    let mut rows: Vec<Value> = store::all(cx.c, "permit")?.iter().filter(|r| store::shown(f, r)).map(|r| row_in(cx, r, &live, soon)).collect();
    let is = |r: &Value, tile: &str| match tile {
        "soon" => r["soon"] == true,
        "close" => r["status"] == "expired" || r["status"] == "returned",
        _ => r["status"] == tile,
    };
    let count = |tile: &str| rows.iter().filter(|r| is(r, tile)).count();
    let counts = json!({ "working": count("working"), "asked": count("asked"), "soon": count("soon"), "close": count("close"), "all": rows.len() });
    let texts = |key: &str| store::used(rows.iter().filter_map(|r| r[key].as_str().map(String::from)));
    let options = json!({ "zones": texts("zone"), "types": texts("type") });
    let of = |v: &Value| v.as_str().unwrap_or_default().to_string();
    rows.retain(|r| f["tile"].as_str().is_none_or(|t| t.is_empty() || is(r, t)));
    rows.retain(|r| ["type", "zone", "status"].iter().all(|key| store::passes(f, key, &of(&r[key]))));
    rows.retain(|r| store::found(&args["q"], &[&of(&r["no"]), &of(&r["title"]), &of(&r["zone"]), &of(&r["place"]), &of(&r["equipment"]), &of(&r["holder"]["name"])]));
    rows.sort_by_key(|r| -r["id"].as_i64().unwrap_or(0));
    match args["sort"].as_str().unwrap_or_default() {
        "soon" => rows.sort_by_key(|r| {
            let turn = ["working", "paused", "expired", "asked"].iter().position(|x| r["status"] == *x).unwrap_or(9);
            (if turn < 2 { 0 } else { turn }, r["end"].as_i64())
        }),
        "type" => rows.sort_by_key(|r| ptypes::KINDS.iter().position(|k| r["type"] == *k)),
        _ => {}
    }
    Ok(store::page(rows, args, json!({ "counts": counts, "options": options })))
}
