//! Risk assessment: registers, risks, the controls between them, and what is left.
use crate::guard::{self, block, blocked, changed, choice, has, id_of, list as items, maybe_whole, moved, noted, put_choice, put_text, put_who, same};
use crate::store::{self, Change, Cx, Rec, TEXT_MAX, TITLE_MAX, asked, find, fit, insert, log, save, stale};
use crate::{actions, clock, packs, scoring};
use chrono::NaiveDate;
use plugin_kit::rpc::{Out, Rpc, not_found, s, user};
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

pub const TYPES: &[&str] = &["remove", "replace", "isolate", "engineer", "admin", "ppe"];
pub const GRADES: &[&str] = &["low", "mid", "high"];
pub const SIDES: &[&str] = &["prevent", "limit"];
pub const STATES: &[&str] = &["planned", "active", "stopped"];
pub const VERIFY: &[&str] = &["direct", "checklist", "document", "none"];
pub const REVIEWS: &[&str] = &["same", "changed", "raised"];
pub const RESULTS: &[&str] = &["pass", "part", "fail"];
/// Months between two reviews.
pub const CYCLES: &[i64] = &[0, 1, 3, 6, 12];
/// How many rows one import may hold.
pub const ROWS_MAX: usize = 500;

const RISK_FIELDS: &[(&str, &str)] = &[
    ("title", "field.title"), ("register", "kind.register"), ("hazard", "field.hazard"), ("description", "field.description"), ("category", "field.category"),
    ("place", "field.place"), ("owner", "field.owner"), ("likelihood", "field.likelihood"), ("severity", "field.severity"), ("target", "field.target"), ("cycle", "field.cycle"),
];
const CONTROL_FIELDS: &[(&str, &str)] = &[
    ("title", "field.title"), ("description", "field.description"), ("owner", "field.owner"), ("type", "field.type"), ("state", "field.state"),
    ("verify", "field.verify"), ("checklist", "kind.checklist"), ("every", "field.every"), ("evidence", "field.evidence"), ("pass", "field.pass"), ("part", "field.part"),
];

pub fn call(cx: &Cx, method: &str, args: &Value) -> Rpc {
    match method {
        "packs" => Ok(json!({ "rows": packs::all(cx) })),
        "register.save" => save_register(cx, args),
        "register.archive" => archive_register(cx, args),
        "risk.save" => save_risk(cx, args),
        "risk.move" => move_risk(cx, args),
        "risk.add" => add(cx, args),
        "risk.link" => link(cx, args),
        "risk.review" => review(cx, args),
        "risk.accept" => accept(cx, args),
        "risk.delete" => delete_risks(cx, args),
        "control.save" => save_control(cx, args),
        "control.check" => check(cx, args),
        "control.delete" => delete_controls(cx, args),
        _ => Err(not_found(method)),
    }
}

// ---------- registers ----------

/// What a register allows and how often its risks are reviewed. Without a limit nothing is over it.
fn register_of(cx: &Cx, risk: &Rec) -> Out<Option<Rec>> {
    risk.data["register"].as_i64().map(|id| find(cx.c, "register", id)).transpose().map(Option::flatten)
}

fn allowed(register: Option<&Rec>) -> i64 {
    register.map_or(2, |r| r.data["accept"].as_i64().unwrap_or(4))
}

fn save_register(cx: &Cx, args: &Value) -> Rpc {
    let old = args["id"].is_i64().then(|| asked(cx.c, "register", args)).transpose()?;
    if let Some(r) = old.as_ref().filter(|r| stale(r, args)) {
        return Ok(json!({ "conflict": r.json() }));
    }
    let mut data = old.as_ref().map_or_else(|| json!({ "scope": "", "accept": 2, "cycle": 0 }), |r| r.data.clone());
    put_text(args, "scope", TEXT_MAX, &mut data)?;
    if has(args, "accept") {
        data["accept"] = json!(maybe_whole(&args["accept"], 1, 4)?);
    }
    if has(args, "cycle") {
        data["cycle"] = json!(cycle(&args["cycle"])?);
    }
    let Some(mut r) = old else {
        let r = insert(cx, "register", "", &store::title(args, "title")?, &data, args["sample"] == true)?;
        return Ok(json!({ "record": r.json() }));
    };
    let before = r.json();
    if has(args, "title") {
        r.title = store::title(args, "title")?;
    }
    r.data = data;
    save(cx, &mut r)?;
    changed(cx, &r, &before, &[("title", "field.title"), ("scope", "field.scope"), ("accept", "field.accept"), ("cycle", "field.cycle")])?;
    Ok(json!({ "record": r.json() }))
}

fn cycle(v: &Value) -> Out<i64> {
    Ok(maybe_whole(v, 0, 12)?.unwrap_or(0)).and_then(|n| if CYCLES.contains(&n) { Ok(n) } else { Err(user("error.invalid")) })
}

fn archive_register(cx: &Cx, args: &Value) -> Rpc {
    let mut r = asked(cx.c, "register", args)?;
    let on = args["on"] != false;
    if r.archived == on {
        return Ok(json!({ "n": 0 }));
    }
    r.archived = on;
    save(cx, &mut r)?;
    log(cx, &r, if on { "did.archived" } else { "did.restored" }, &json!({}), None)?;
    Ok(json!({ "n": 1 }))
}

/// The register asked for, else the first there is, else a new one.
fn register_for(cx: &Cx, v: &Value, sample: bool) -> Out<Rec> {
    if let Some(id) = id_of(v) {
        return store::get(cx.c, "register", id);
    }
    let first = store::all(cx.c, "register")?.into_iter().filter(|r| !r.archived && r.sample == sample).min_by_key(|r| r.id);
    first.map_or_else(|| insert(cx, "register", "", &cx.t("kind.register", &[]), &json!({ "scope": "", "accept": 2, "cycle": 0 }), sample), Ok)
}

// ---------- risks ----------

fn save_risk(cx: &Cx, args: &Value) -> Rpc {
    let set = &args["set"];
    let old = args["id"].is_i64().then(|| asked(cx.c, "risk", args)).transpose()?;
    if let Some(r) = old.as_ref().filter(|r| stale(r, args)) {
        return Ok(json!({ "conflict": view(cx, r)? }));
    }
    let sample = args["sample"] == true;
    let mut data = match &old {
        Some(r) => r.data.clone(),
        None => {
            let title = store::title(set, "title")?;
            let register = register_for(cx, &set["register"], sample)?;
            let mut d = blank_risk(&register);
            d["title"] = json!(title);
            d
        }
    };
    let title = if has(set, "title") { store::title(set, "title")? } else { old.as_ref().map_or_else(String::new, |r| r.title.clone()) };
    data.as_object_mut().map(|o| o.remove("title"));
    if let Some(id) = id_of(&set["register"]) {
        data["register"] = json!(store::get(cx.c, "register", id)?.id);
    }
    for (key, max) in [("hazard", TITLE_MAX), ("description", TEXT_MAX), ("category", TITLE_MAX), ("place", TITLE_MAX)] {
        put_text(set, key, max, &mut data)?;
    }
    put_who(cx, set, "owner", &mut data)?;
    for key in ["likelihood", "severity"] {
        if has(set, key) {
            data[key] = json!(maybe_whole(&set[key], 1, 5)?);
        }
    }
    if has(set, "target") {
        let t = &set["target"];
        let (l, s) = (maybe_whole(&t["likelihood"], 1, 5)?, maybe_whole(&t["severity"], 1, 5)?);
        data["target"] = l.zip(s).map_or(Value::Null, |(l, s)| json!({ "likelihood": l, "severity": s }));
    }
    if has(set, "cycle") {
        data["cycle"] = json!(cycle(&set["cycle"])?);
    }
    let scored = data["likelihood"].is_i64() && data["severity"].is_i64();
    let Some(mut r) = old else {
        let open = scored && args["draft"] != true;
        if open {
            begin(cx, &mut data);
        }
        let r = insert(cx, "risk", if open { "open" } else { "draft" }, &title, &data, sample)?;
        return Ok(json!({ "record": view(cx, &r)? }));
    };
    if !scored && r.status != "draft" {
        return Err(user("error.required"));
    }
    let before = r.json();
    r.title = title;
    r.data = data;
    if r.status == "open" && before["cycle"] != r.data["cycle"] {
        plan_review(&mut r.data);
    }
    save(cx, &mut r)?;
    changed(cx, &r, &before, RISK_FIELDS)?;
    Ok(json!({ "record": view(cx, &r)? }))
}

fn blank_risk(register: &Rec) -> Value {
    json!({ "register": register.id, "hazard": "", "description": "", "category": "", "place": "", "owner": null, "likelihood": null, "severity": null,
        "target": null, "cycle": register.data["cycle"].as_i64().unwrap_or(0), "counted_from": null, "next_review": null, "reviews": [], "acceptance": null,
        "closed_why": null, "links": [] })
}

/// An opened risk is reviewed one cycle from today.
fn begin(cx: &Cx, data: &mut Value) {
    data["counted_from"] = json!(clock::iso(cx.today()));
    plan_review(data);
}

fn plan_review(data: &mut Value) {
    let from = data["counted_from"].as_str().and_then(clock::date);
    data["next_review"] = json!(from.and_then(|d| scoring::next_review(d, data["cycle"].as_i64().unwrap_or(0))).map(clock::iso));
}

fn status_key(status: &str) -> &'static str {
    match status {
        "draft" => "status.draft",
        "closed" => "status.closed",
        "archived" => "status.archived",
        _ => "status.risk_open",
    }
}

fn move_risk(cx: &Cx, args: &Value) -> Rpc {
    let mut r = asked(cx.c, "risk", args)?;
    if guard::outdated(&r, args) {
        return Ok(json!({ "conflict": view(cx, &r)? }));
    }
    let to = choice(&args["to"], &["open", "closed", "archived", "draft"])?;
    let from = r.status.clone();
    let can = match to.as_str() {
        "open" => from != "open",
        "closed" => from == "open" || (from == "archived" && r.data["closed_why"].is_string()),
        "draft" => from == "open" || from == "archived",
        _ => from != "archived",
    };
    if !can {
        return Ok(blocked(vec![block("block.state", json!({}))]));
    }
    match to.as_str() {
        "open" => {
            if !r.data["likelihood"].is_i64() || !r.data["severity"].is_i64() {
                return Ok(blocked(vec![block("block.risk_score", json!({}))]));
            }
            r.data["closed_why"] = Value::Null;
            begin(cx, &mut r.data);
        }
        "closed" if from == "open" => r.data["closed_why"] = json!(guard::need_text(args, "why", TEXT_MAX)?),
        "draft" => r.data["next_review"] = Value::Null,
        _ => {}
    }
    r.archived = to == "archived";
    r.status = to;
    save(cx, &mut r)?;
    moved(cx, &r, "did.moved", json!({}), status_key(&from), status_key(&r.status))?;
    if r.status == "closed" && from == "open" {
        noted(cx, &r, "did.closed", "field.note", r.text("closed_why"))?;
    }
    Ok(json!({ "record": view(cx, &r)? }))
}

/// Many at once, always as drafts: from a pack, a sheet or the assistant.
fn add(cx: &Cx, args: &Value) -> Rpc {
    let rows = items(&args["rows"]);
    if rows.len() > ROWS_MAX {
        return Err(user("error.many"));
    }
    let sample = args["sample"] == true;
    let register = register_for(cx, &args["register"], sample)?;
    let mut seen: Vec<(String, String)> =
        store::all(cx.c, "risk")?.iter().filter(|r| r.data["register"] == register.id).map(|r| (r.title.clone(), r.text("place").to_string())).collect();
    let mut controls: HashMap<String, (i64, String)> =
        store::all(cx.c, "control")?.into_iter().filter(|c| c.sample == sample).map(|c| (c.title.to_lowercase(), (c.id, c.title))).collect();
    let (mut ids, mut skipped) = (vec![], vec![]);
    for row in rows {
        if let Some(why) = unfit(row) {
            skipped.push(json!({ "title": s(row, "title").trim().chars().take(TITLE_MAX).collect::<String>(), "why": why }));
            continue;
        }
        let title = store::title(row, "title")?;
        let mut data = blank_risk(&register);
        for (key, max) in [("hazard", TITLE_MAX), ("description", TEXT_MAX), ("category", TITLE_MAX), ("place", TITLE_MAX)] {
            put_text(row, key, max, &mut data)?;
        }
        let place = s(&data, "place");
        if seen.iter().any(|(t, p)| same(t, &title) && same(p, &place)) {
            skipped.push(json!({ "title": title, "why": "skip.same" }));
            continue;
        }
        put_who(cx, row, "owner", &mut data)?;
        for key in ["likelihood", "severity"] {
            data[key] = json!(maybe_whole(&row[key], 1, 5)?);
        }
        for c in items(&row["controls"]) {
            let name = fit(&s(c, "name"), TITLE_MAX)?;
            if name.is_empty() {
                continue;
            }
            let (id, name) = match controls.get(&name.to_lowercase()) {
                Some(known) => known.clone(),
                None => {
                    let mut d = blank_control("planned");
                    d["type"] = json!(choice(&c["type"], TYPES).unwrap_or_else(|_| "admin".into()));
                    let made = insert(cx, "control", "", &name, &d, sample)?;
                    controls.insert(name.to_lowercase(), (made.id, name.clone()));
                    (made.id, name)
                }
            };
            let links = data["links"].as_array_mut().expect("a list");
            if !links.iter().any(|l| l["control"] == id) {
                links.push(json!({ "control": id, "title": name, "side": "prevent", "key": false, "weight": "mid" }));
            }
        }
        ids.push(insert(cx, "risk", "draft", &title, &data, sample)?.id);
        seen.push((title, place));
    }
    Ok(json!({ "n": ids.len(), "ids": ids, "skipped": skipped }))
}

/// Why a row cannot come in.
fn unfit(row: &Value) -> Option<&'static str> {
    let long = |v: &Value, key: &str, max: usize| v[key].as_str().is_some_and(|t| t.chars().count() > max);
    if s(row, "title").trim().is_empty() {
        Some("sheet_bad.no_title")
    } else if long(row, "description", TEXT_MAX) || ["title", "hazard", "category", "place"].iter().any(|k| long(row, k, TITLE_MAX)) || items(&row["controls"]).iter().any(|c| long(c, "name", TITLE_MAX)) {
        Some("sheet_bad.long")
    } else if ["likelihood", "severity"].iter().any(|k| maybe_whole(&row[k], 1, 5).is_err()) {
        Some("sheet_bad.scale")
    } else {
        None
    }
}

fn link(cx: &Cx, args: &Value) -> Rpc {
    let mut r = asked(cx.c, "risk", args)?;
    if stale(&r, args) {
        return Ok(json!({ "conflict": view(cx, &r)? }));
    }
    let id = id_of(&args["control"]).ok_or_else(|| user("error.invalid"))?;
    if args["off"] == true {
        unlink(cx, &mut r, id)?;
    } else {
        let c = store::get(cx.c, "control", id)?;
        connect(cx, &mut r, &c, &args["set"])?;
    }
    Ok(json!({ "record": view(cx, &r)? }))
}

fn unlink(cx: &Cx, r: &mut Rec, control: i64) -> Out<()> {
    let links = r.data["links"].as_array_mut().ok_or_else(|| user("error.invalid"))?;
    let Some(at) = links.iter().position(|l| l["control"] == control) else {
        return Ok(());
    };
    let gone = links.remove(at);
    save(cx, r)?;
    let old = gone["title"].as_str().map(String::from);
    log(cx, r, "did.unlinked", &json!({}), Some(Change { field: "field.controls", old, new: None }))
}

fn connect(cx: &Cx, r: &mut Rec, c: &Rec, set: &Value) -> Out<()> {
    let links = r.data["links"].as_array_mut().ok_or_else(|| user("error.invalid"))?;
    let at = links.iter().position(|l| l["control"] == c.id);
    let before = at.map_or_else(|| json!({ "control": c.id, "side": "prevent", "key": false, "weight": "mid" }), |n| links[n].clone());
    let mut now = before.clone();
    now["title"] = json!(c.title);
    put_choice(set, "side", SIDES, &mut now)?;
    put_choice(set, "weight", GRADES, &mut now)?;
    if has(set, "key") {
        now["key"] = json!(set["key"] == true);
    }
    match at {
        Some(n) => links[n] = now.clone(),
        None => links.push(now.clone()),
    }
    save(cx, r)?;
    let word = |l: &Value, key: &str| cx.t(&format!("risk_kind.{}", l[key].as_str().unwrap_or_default()), &[]);
    let line = |l: &Value| format!("{} · {} · {}", c.title, word(l, "side"), word(l, "weight"));
    if at.is_none() {
        log(cx, r, "did.linked", &json!({}), Some(Change { field: "field.controls", old: None, new: Some(line(&now)) }))
    } else if line(&before) != line(&now) {
        log(cx, r, "did.changed", &json!({}), Some(Change { field: "field.controls", old: Some(line(&before)), new: Some(line(&now)) }))
    } else {
        Ok(())
    }
}

fn review(cx: &Cx, args: &Value) -> Rpc {
    let mut r = asked(cx.c, "risk", args)?;
    if guard::outdated(&r, args) {
        return Ok(json!({ "conflict": view(cx, &r)? }));
    }
    if r.status != "open" {
        return Ok(blocked(vec![block("block.state", json!({}))]));
    }
    let result = choice(&args["result"], REVIEWS)?;
    let note = fit(&s(args, "note"), TEXT_MAX)?;
    let line = json!({ "at": cx.now, "by": cx.who, "result": result, "note": note });
    r.data["reviews"].as_array_mut().ok_or_else(|| user("error.invalid"))?.insert(0, line);
    begin(cx, &mut r.data);
    save(cx, &mut r)?;
    log(cx, &r, "did.reviewed", &json!({ "result": result }), Some(Change { field: "field.note", old: None, new: (!note.is_empty()).then_some(note) }))?;
    Ok(json!({ "record": view(cx, &r)? }))
}

fn accept(cx: &Cx, args: &Value) -> Rpc {
    let mut r = asked(cx.c, "risk", args)?;
    if guard::outdated(&r, args) {
        return Ok(json!({ "conflict": view(cx, &r)? }));
    }
    let step = choice(&args["step"], &["draft", "ask", "accept", "reject", "withdraw"])?;
    let state = r.data["acceptance"]["state"].as_str().unwrap_or_default().to_string();
    let now = row(cx, &r)?;
    let above = now["left"]["level"].as_i64().unwrap_or(0) > allowed(register_of(cx, &r)?.as_ref());
    let can = match step.as_str() {
        "draft" => r.status == "open" && state != "asked" && !is_accepted(cx, &r, &now),
        "ask" => r.status == "open" && above && state != "asked" && !is_accepted(cx, &r, &now),
        "accept" => r.status == "open" && above && state == "asked",
        "reject" => state == "asked",
        _ => ["draft", "asked", "accepted"].contains(&state.as_str()),
    };
    if !can {
        return Ok(blocked(vec![block("block.state", json!({}))]));
    }
    let mut a = if ["draft", "asked"].contains(&state.as_str()) || step == "withdraw" { r.data["acceptance"].clone() } else { json!({ "why": "", "by": null, "until": null }) };
    if ["draft", "ask", "accept"].contains(&step.as_str()) {
        put_text(args, "why", TEXT_MAX, &mut a)?;
        put_who(cx, args, "by", &mut a)?;
        if let Some(until) = args["until"].as_str().filter(|u| !u.is_empty()) {
            a["until"] = json!(clock::iso(clock::date(until).ok_or_else(|| user("error.invalid"))?));
        }
        if step != "draft" && (s(&a, "why").is_empty() || a["by"].is_null() || a["until"].is_null()) {
            return Err(user("error.required"));
        }
        if a["until"].as_str().and_then(clock::date).is_some_and(|d| d <= cx.today()) {
            return Err(user("error.past"));
        }
    }
    if step == "accept" {
        a["score"] = now["left"]["score"].clone();
    }
    let (next, what) = match step.as_str() {
        "draft" => ("draft", "did.changed"),
        "ask" => ("asked", "did.asked"),
        "accept" => ("accepted", "did.accepted"),
        "reject" => ("rejected", "did.sent_back"),
        _ => ("withdrawn", "did.cancelled"),
    };
    a["state"] = json!(next);
    a["at"] = json!(cx.now);
    // A refusal keeps the reason that was asked with; what was said about it goes beside it.
    let words = if ["reject", "withdraw"].contains(&step.as_str()) && s(args, "note").is_empty() { s(args, "why") } else { s(args, "note") };
    a["note"] = json!(fit(&words, TEXT_MAX)?);
    r.data["acceptance"] = a.clone();
    save(cx, &mut r)?;
    let said = if words.is_empty() && !["reject", "withdraw"].contains(&step.as_str()) { s(&a, "why") } else { words };
    let new = [s(&a, "until"), s(&a["by"], "name"), said].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
    noted(cx, &r, what, "field.accepted", &new)?;
    Ok(json!({ "record": view(cx, &r)? }))
}

fn delete_risks(cx: &Cx, args: &Value) -> Rpc {
    let (mut n, mut failed) = (0, vec![]);
    for id in store::ids(args) {
        match find(cx.c, "risk", id)? {
            Some(r) if r.status == "draft" => n += store::delete(cx, "risk", id)? as i64,
            Some(r) => failed.push(json!({ "id": id, "no": r.no })),
            None => failed.push(store::gone(id)),
        }
    }
    let mut out = if n == 0 && failed.iter().any(|f| f["no"].is_string()) { blocked(vec![block("block.state", json!({}))]) } else { json!({ "n": n }) };
    out["failed"] = json!(failed);
    Ok(out)
}

// ---------- controls ----------

fn blank_control(state: &str) -> Value {
    json!({ "description": "", "owner": null, "type": "admin", "state": state, "verify": "direct", "checklist": null, "every": 0, "evidence": "mid",
        "pass": 90, "part": 70, "checks": [] })
}

fn percent(v: &Value) -> Out<f64> {
    v.as_f64().filter(|p| (0.0..=100.0).contains(p)).ok_or_else(|| user("error.invalid"))
}

fn save_control(cx: &Cx, args: &Value) -> Rpc {
    let old = args["id"].is_i64().then(|| asked(cx.c, "control", args)).transpose()?;
    let sample = match &old {
        Some(r) => r.sample,
        None => args["sample"] == true || guard::from_sample(cx, "risk", &args["risk"])?,
    };
    let set = &guard::of_sample(&args["set"], sample);
    if let Some(r) = old.as_ref().filter(|r| stale(r, args)) {
        return Ok(json!({ "conflict": control_view(cx, r)? }));
    }
    let mut data = old.as_ref().map_or_else(|| blank_control("active"), |r| r.data.clone());
    put_text(set, "description", TEXT_MAX, &mut data)?;
    put_who(cx, set, "owner", &mut data)?;
    put_choice(set, "type", TYPES, &mut data)?;
    put_choice(set, "state", STATES, &mut data)?;
    put_choice(set, "verify", VERIFY, &mut data)?;
    put_choice(set, "evidence", GRADES, &mut data)?;
    if has(set, "every") {
        data["every"] = json!(maybe_whole(&set["every"], 0, 3650)?.unwrap_or(0));
    }
    for key in ["pass", "part"] {
        if has(set, key) {
            data[key] = json!(percent(&set[key])?);
        }
    }
    if data["part"].as_f64() >= data["pass"].as_f64() {
        return Err(user("error.invalid"));
    }
    if has(set, "checklist") {
        data["checklist"] = json!(id_of(&set["checklist"]).map(|id| store::get(cx.c, "checklist", id)).transpose()?.map(|c| c.id));
    }
    if data["verify"] == "checklist" && data["checklist"].is_null() {
        return Err(user("error.required"));
    }
    let risk = id_of(&args["risk"]).map(|id| store::get(cx.c, "risk", id)).transpose()?;
    let r = match old {
        None => insert(cx, "control", "", &store::title(set, "title")?, &data, sample)?,
        Some(mut r) => {
            let before = r.json();
            if has(set, "title") {
                r.title = store::title(set, "title")?;
            }
            r.data = data;
            save(cx, &mut r)?;
            changed(cx, &r, &before, CONTROL_FIELDS)?;
            r
        }
    };
    if let Some(mut risk) = risk {
        connect(cx, &mut risk, &r, &args["link"])?;
    }
    Ok(json!({ "record": control_view(cx, &r)? }))
}

/// Puts a check among the others, the last day first. Of one day the one added last counts.
fn keep_check(cx: &Cx, r: &mut Rec, line: Value) -> Out<()> {
    let before = health_of(cx, r);
    let result = line["result"].clone();
    let checks = r.data["checks"].as_array_mut().ok_or_else(|| user("error.invalid"))?;
    let at = checks.iter().position(|c| c["date"].as_str() <= line["date"].as_str()).unwrap_or(checks.len());
    checks.insert(at, line);
    save(cx, r)?;
    let key = |h: &str| Some(format!("health.{h}"));
    log(cx, r, "did.checked", &json!({ "result": result }), Some(Change { field: "field.state", old: key(before), new: key(health_of(cx, r)) }))
}

fn check(cx: &Cx, args: &Value) -> Rpc {
    let mut r = asked(cx.c, "control", args)?;
    let result = choice(&args["result"], RESULTS)?;
    let date = match args["date"].as_str().filter(|d| !d.is_empty()) {
        Some(d) => clock::date(d).ok_or_else(|| user("error.invalid"))?,
        None => cx.today(),
    };
    if date > cx.today() {
        return Err(user("error.future"));
    }
    let by = guard::person_or_me(cx, &args["by"])?;
    let line = json!({ "id": plugin_kit::unique(), "at": cx.now, "date": clock::iso(date), "result": result, "by": by, "note": fit(&s(args, "note"), TEXT_MAX)? });
    keep_check(cx, &mut r, line)?;
    Ok(json!({ "record": control_view(cx, &r)? }))
}

fn delete_controls(cx: &Cx, args: &Value) -> Rpc {
    let ids = store::ids(args);
    for mut r in store::all(cx.c, "risk")? {
        for id in &ids {
            unlink(cx, &mut r, *id)?;
        }
    }
    let mut n = 0;
    for id in ids {
        n += store::delete(cx, "control", id)? as i64;
    }
    Ok(json!({ "n": n }))
}

/// A finished inspection checks every control that is watched with its checklist. Finishing it again replaces what it said before.
pub fn from_inspection(cx: &Cx, inspection: &Rec, pct: Option<f64>) -> Out<()> {
    let (list, named) = (id_of(&inspection.data["checklist"]), id_of(&inspection.data["control"]));
    for mut c in store::all(cx.c, "control")? {
        let watched = c.data["verify"] == "checklist" && c.data["state"] != "stopped" && list.is_some() && c.data["checklist"].as_i64() == list && c.sample == inspection.sample;
        let checks = c.data["checks"].as_array_mut().ok_or_else(|| user("error.invalid"))?;
        let had = checks.iter().position(|x| x["inspection"] == inspection.id).map(|n| checks.remove(n));
        if !watched && named != Some(c.id) && had.is_none() {
            continue;
        }
        let Some(pct) = pct else {
            if had.is_some() {
                save(cx, &mut c)?;
            }
            continue;
        };
        let result = scoring::result(pct, c.data["pass"].as_f64().unwrap_or(90.0), c.data["part"].as_f64().unwrap_or(70.0));
        let on = inspection.data["at"].as_i64().map_or_else(|| cx.today(), clock::day).min(cx.today());
        let line = json!({ "id": plugin_kit::unique(), "at": cx.now, "date": clock::iso(on), "result": result, "by": inspection.data["inspector"],
            "note": format!("{} · {pct}%", if inspection.no.is_empty() { &inspection.title } else { &inspection.no }), "inspection": inspection.id });
        keep_check(cx, &mut c, line)?;
    }
    Ok(())
}

fn last_check(c: &Rec) -> Option<(&str, NaiveDate)> {
    let last = c.data["checks"].get(0)?;
    Some((last["result"].as_str()?, clock::date(last["date"].as_str()?)?))
}

fn health_of(cx: &Cx, c: &Rec) -> &'static str {
    scoring::health(last_check(c), c.data["every"].as_i64().unwrap_or(0), cx.today())
}

fn effect_of(cx: &Cx, c: &Rec, weight: &str) -> f64 {
    if c.data["state"] != "active" || c.data["verify"] == "none" { 0.0 } else { scoring::effect(weight, health_of(cx, c), c.text("evidence")) }
}

/// The controls of a risk that are still there, in the order they were linked.
pub fn controls_of(cx: &Cx, risk: &Rec) -> Out<Vec<Rec>> {
    let mut out = vec![];
    for l in items(&risk.data["links"]) {
        out.extend(id_of(&l["control"]).map(|id| find(cx.c, "control", id)).transpose()?.flatten());
    }
    Ok(out)
}

fn control_row(cx: &Cx, c: &Rec, risks: Value) -> Value {
    let mut out = c.json();
    let last = last_check(c).map(|(_, on)| on);
    out["health"] = json!(health_of(cx, c));
    out["last_check"] = json!(last.map(clock::iso));
    out["next_check"] = json!(last.and_then(|on| scoring::next_check(on, c.data["every"].as_i64().unwrap_or(0))).map(clock::iso));
    out["risks"] = risks;
    out
}

fn control_view(cx: &Cx, c: &Rec) -> Rpc {
    let linked = |r: &Rec| items(&r.data["links"]).iter().any(|l| l["control"] == c.id);
    let risks: Vec<Value> = store::all(cx.c, "risk")?.iter().filter(|r| linked(r)).map(|r| json!({ "id": r.id, "no": r.no, "title": r.title })).collect();
    let mut out = control_row(cx, c, json!(risks));
    let form = id_of(&c.data["checklist"]).map(|id| find(cx.c, "checklist", id)).transpose()?.flatten();
    out["checklist"] = json!(form.map(|f| json!({ "id": f.id, "title": f.title })));
    Ok(out)
}

// ---------- what a risk looks like ----------

/// Everything one risk is judged with, read once for a list.
struct Around {
    register: Option<Rec>,
    controls: Vec<Rec>,
    open: usize,
    late: usize,
}

fn tasks(rows: &[Value]) -> (usize, usize) {
    let open = rows.iter().filter(|a| a["status"] == "todo" || a["status"] == "doing");
    (open.clone().count(), open.filter(|a| a["late"] == true).count())
}

fn around(cx: &Cx, r: &Rec) -> Out<Around> {
    let (open, late) = tasks(&actions::of_source(cx, "risk", r.id)?);
    Ok(Around { register: register_of(cx, r)?, controls: controls_of(cx, r)?, open, late })
}

fn left_of(cx: &Cx, r: &Rec, controls: &[Rec]) -> (Vec<f64>, f64, Option<i64>) {
    let weight = |c: &Rec| items(&r.data["links"]).iter().find(|l| l["control"] == c.id).and_then(|l| l["weight"].as_str()).unwrap_or("mid").to_string();
    let effects: Vec<f64> = controls.iter().map(|c| effect_of(cx, c, &weight(c))).collect();
    let (exact, whole) = scoring::left(r.data["likelihood"].as_i64().unwrap_or(0), &effects);
    (effects, exact, r.data["likelihood"].is_i64().then_some(whole))
}

/// True while an acceptance holds: until its last day, and only for the score it was given for.
fn is_accepted(cx: &Cx, r: &Rec, row: &Value) -> bool {
    let a = &r.data["acceptance"];
    a["state"] == "accepted" && a["until"].as_str().and_then(clock::date).is_some_and(|d| cx.today() <= d) && row["left"]["score"].as_i64() <= a["score"].as_i64()
}

fn row_in(cx: &Cx, r: &Rec, a: &Around, soon: i64) -> Value {
    let (l, s) = (r.data["likelihood"].as_i64(), r.data["severity"].as_i64());
    let mut out = r.base();
    out["register"] = json!(a.register.as_ref().map(|g| json!({ "id": g.id, "title": g.title })));
    for key in ["place", "owner", "category", "next_review"] {
        out[key] = r.data[key].clone();
    }
    out["now"] = scoring::cell(l, s);
    out["left"] = scoring::cell(left_of(cx, r, &a.controls).2, s);
    let ok = is_accepted(cx, r, &out);
    out["over"] = json!(r.status == "open" && !ok && out["left"]["level"].as_i64().unwrap_or(0) > allowed(a.register.as_ref()));
    out["accepted_until"] = if ok { r.data["acceptance"]["until"].clone() } else { Value::Null };
    out["controls"] = json!(a.controls.len());
    out["open_actions"] = json!(a.open);
    out["late_actions"] = json!(a.late);
    let due = r.data["next_review"].as_str().and_then(clock::date);
    out["review_due"] = json!(r.status == "open" && due.is_some_and(|d| d <= clock::plus_days(cx.today(), soon.max(0) as u64)));
    out
}

fn review_days(cx: &Cx) -> Out<i64> {
    Ok(store::prefs(cx.c)?["review"].as_i64().unwrap_or(14))
}

pub fn row(cx: &Cx, r: &Rec) -> Rpc {
    Ok(row_in(cx, r, &around(cx, r)?, review_days(cx)?))
}

fn view(cx: &Cx, r: &Rec) -> Rpc {
    let a = around(cx, r)?;
    let mut out = row_in(cx, r, &a, review_days(cx)?);
    for key in ["hazard", "description", "likelihood", "severity", "cycle", "closed_why", "reviews"] {
        out[key] = r.data[key].clone();
    }
    let t = &r.data["target"];
    out["target"] = if t.is_object() { scoring::cell(t["likelihood"].as_i64(), t["severity"].as_i64()) } else { Value::Null };
    out["accept"] = json!(allowed(a.register.as_ref()));
    out["acceptance"] = r.data["acceptance"].clone();
    if out["acceptance"].is_object() {
        out["acceptance"]["valid"] = json!(!out["accepted_until"].is_null());
    }
    let (effects, exact, likelihood) = left_of(cx, r, &a.controls);
    let round = |x: f64| (x * 1e6).round() / 1e6;
    out["why"] = json!({ "combined": round(1.0 - effects.iter().map(|e| 1.0 - e).product::<f64>()), "exact": round(exact), "likelihood": likelihood });
    out["controls"] = items(&r.data["links"]).iter().map(|l| {
        let mut x = json!({ "side": l["side"], "key": l["key"], "weight": l["weight"] });
        match a.controls.iter().position(|c| l["control"] == c.id) {
            Some(n) => {
                let c = &a.controls[n];
                let more = json!({ "id": c.id, "no": c.no, "title": c.title, "type": c.data["type"], "state": c.data["state"], "verify": c.data["verify"], "evidence": c.data["evidence"],
                    "health": health_of(cx, c), "effect": round(effects[n]), "last_check": last_check(c).map(|(_, on)| clock::iso(on)) });
                x.as_object_mut().expect("an object").extend(more.as_object().cloned().unwrap_or_default());
            }
            None => {
                let gone = json!({ "id": null, "gone": true, "title": l["title"], "type": "admin", "state": "stopped", "evidence": "low", "health": "unknown", "effect": 0, "last_check": null });
                x.as_object_mut().expect("an object").extend(gone.as_object().cloned().unwrap_or_default());
            }
        }
        x
    }).collect();
    out["actions"] = json!(actions::of_source(cx, "risk", r.id)?);
    Ok(out)
}

pub fn detail(cx: &Cx, args: &Value) -> Rpc {
    match args["kind"].as_str().unwrap_or_default() {
        "risk" => view(cx, &asked(cx.c, "risk", args)?),
        "control" => control_view(cx, &asked(cx.c, "control", args)?),
        _ => Ok(asked(cx.c, "register", args)?.json()),
    }
}

// ---------- lists ----------

pub fn list(cx: &Cx, args: &Value) -> Rpc {
    match args["kind"].as_str().unwrap_or_default() {
        "risk" => risk_list(cx, args),
        "control" => control_list(cx, args),
        _ => register_list(cx, args),
    }
}

fn register_list(cx: &Cx, args: &Value) -> Rpc {
    let risks = store::all(cx.c, "risk")?;
    let mut all: Vec<Rec> = store::all(cx.c, "register")?.into_iter().filter(|r| store::shown(&args["f"], r) && store::found(&args["q"], &[&r.title, r.text("scope")])).collect();
    all.sort_by_key(|r| (r.title.to_lowercase(), r.id));
    let rows: Vec<Value> = all.iter().map(|r| {
        let mut out = r.json();
        out["risks"] = json!(risks.iter().filter(|x| !x.archived && x.data["register"] == r.id).count());
        out
    }).collect();
    let n = rows.len();
    Ok(store::page(rows, args, json!({ "counts": { "all": n }, "options": {} })))
}

fn control_list(cx: &Cx, args: &Value) -> Rpc {
    let f = &args["f"];
    let mut used: HashMap<i64, usize> = HashMap::new();
    for r in store::all(cx.c, "risk")? {
        for id in items(&r.data["links"]).iter().filter_map(|l| id_of(&l["control"])) {
            *used.entry(id).or_default() += 1;
        }
    }
    let mut all: Vec<Rec> = store::all(cx.c, "control")?.into_iter().filter(|c| store::shown(f, c)).collect();
    let n = all.len();
    all.sort_by_key(|c| (c.title.to_lowercase(), c.id));
    let rows: Vec<Value> = all.iter()
        .filter(|c| store::passes(f, "health", health_of(cx, c)) && store::passes(f, "type", c.text("type")) && store::passes(f, "state", c.text("state")))
        .filter(|c| store::found(&args["q"], &[&c.no, &c.title, c.text("description")]))
        .map(|c| control_row(cx, c, json!(used.get(&c.id).unwrap_or(&0)))).collect();
    Ok(store::page(rows, args, json!({ "counts": { "all": n }, "options": {} })))
}

fn risk_list(cx: &Cx, args: &Value) -> Rpc {
    let (f, soon) = (&args["f"], review_days(cx)?);
    let by_id = |kind: &str| -> Out<HashMap<i64, Rec>> { Ok(store::all(cx.c, kind)?.into_iter().map(|r| (r.id, r)).collect()) };
    let (registers, controls) = (by_id("register")?, by_id("control")?);
    let mut work: HashMap<i64, Vec<Value>> = HashMap::new();
    for a in store::all(cx.c, "action")?.iter().filter(|a| a.data["source"]["kind"] == "risk") {
        if let Some(id) = a.data["source"]["id"].as_i64() {
            work.entry(id).or_default().push(actions::row(cx, a)?);
        }
    }
    let picked = f["ids"].is_array();
    let mut rows: Vec<(Value, String)> = vec![];
    for r in store::all(cx.c, "risk")? {
        let register = r.data["register"].as_i64().and_then(|id| registers.get(&id)).cloned();
        let away = f["register"].as_i64().is_none() && register.as_ref().is_some_and(|g| g.archived);
        if (away && !picked) || !store::passes_id(f, "register", &json!({ "id": r.data["register"] })) {
            continue;
        }
        let (open, late) = tasks(work.get(&r.id).map_or(&[], Vec::as_slice));
        let linked = items(&r.data["links"]).iter().filter_map(|l| controls.get(&id_of(&l["control"])?).cloned()).collect();
        let text = [r.text("hazard"), r.text("description")].join("\n");
        rows.push((row_in(cx, &r, &Around { register, controls: linked, open, late }, soon), text));
    }
    let count = |test: &dyn Fn(&Value) -> bool| rows.iter().filter(|(r, _)| test(r)).count();
    let is = |r: &Value, status: &str| r["status"] == status;
    let bare = |r: &Value| is(r, "open") && r["controls"] == 0;
    let mut grid = json!({ "now": vec![vec![0; 5]; 5], "left": vec![vec![0; 5]; 5] });
    for (r, _) in rows.iter().filter(|(r, _)| is(r, "open")) {
        for which in ["now", "left"] {
            if let (Some(l), Some(s)) = (r[which]["likelihood"].as_u64(), r[which]["severity"].as_u64()) {
                let cell = &mut grid[which][l as usize - 1][s as usize - 1];
                *cell = json!(cell.as_i64().unwrap_or(0) + 1);
            }
        }
    }
    let counts = json!({ "all": count(&|r| !is(r, "archived")), "draft": count(&|r| is(r, "draft")), "open": count(&|r| is(r, "open")), "closed": count(&|r| is(r, "closed")),
        "archived": count(&|r| is(r, "archived")), "over": count(&|r| r["over"] == true), "review": count(&|r| r["review_due"] == true), "bare": count(&bare), "grid": grid });
    let texts = |key: &str| store::used(rows.iter().filter_map(|(r, _)| r[key].as_str().map(String::from)));
    let options = json!({ "places": texts("place"), "categories": texts("category") });
    let rank = |r: &Value| (-r["left"]["score"].as_i64().unwrap_or(0), -r["now"]["score"].as_i64().unwrap_or(0), r["id"].as_i64());
    rows.sort_by_key(|(r, _)| rank(r));
    let top: Vec<Value> = rows.iter().filter(|(r, _)| is(r, "open")).take(5).map(|(r, _)| r.clone()).collect();

    let tab = f["tab"].as_str().filter(|t| !t.is_empty()).unwrap_or("all");
    let in_cell = |r: &Value| {
        let c = &f["cell"];
        let which = if c["which"] == "now" { "now" } else { "left" };
        !c.is_object() || (is(r, "open") && r[which]["likelihood"] == c["likelihood"] && r[which]["severity"] == c["severity"])
    };
    let mut out: Vec<Value> = rows.into_iter()
        .filter(|(r, _)| if picked { items(&f["ids"]).contains(&r["id"]) } else if tab == "all" { !is(r, "archived") } else { is(r, tab) })
        .filter(|(r, _)| store::passes(f, "category", r["category"].as_str().unwrap_or_default()) && store::passes(f, "place", r["place"].as_str().unwrap_or_default()))
        .filter(|(r, _)| f["over"] != true || r["over"] == true)
        .filter(|(r, _)| f["bare"] != true || bare(r))
        .filter(|(r, _)| f["noaction"] != true || (is(r, "open") && r["open_actions"] == 0))
        .filter(|(r, _)| f["review"] != true || r["review_due"] == true)
        .filter(|(r, _)| in_cell(r))
        .filter(|(r, text)| {
            let of = |v: &Value| v.as_str().unwrap_or_default().to_string();
            store::found(&args["q"], &[&of(&r["no"]), &of(&r["title"]), &of(&r["place"]), &of(&r["category"]), &of(&r["owner"]["name"]), text])
        })
        .map(|(r, _)| r).collect();
    match args["sort"].as_str().unwrap_or_default() {
        "title" => out.sort_by_key(|r| r["title"].as_str().unwrap_or_default().to_lowercase()),
        "next_review" => out.sort_by_key(|r| (r["next_review"].is_null(), r["next_review"].as_str().unwrap_or_default().to_string())),
        _ => {}
    }
    Ok(store::page(out, args, json!({ "counts": counts, "options": options, "top": top })))
}
