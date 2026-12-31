//! One piece of work from the check before it to its end, and the meetings held before work.
use crate::guard::{self, block, blocked, changed, choice, has, id_of, list as items, moved, need_person, noted, person_or_me, put_text, put_who, same};
use crate::store::{self, Cx, Rec, TEXT_MAX, TITLE_MAX, asked, fit, insert, log, save, signature, stale};
use crate::{actions, clock, permits, ptypes, risks};
use plugin_kit::rpc::{Out, Rpc, not_found, s, user};
use plugin_kit::rusqlite::params;
use plugin_kit::serde_json::{Value, json};

const FIELDS: &[(&str, &str)] = &[
    ("title", "field.title"), ("place", "field.place"), ("equipment", "field.equipment"), ("lead", "field.lead"), ("crew", "field.crew"),
    ("hazards", "field.hazards"), ("risks", "kind.risk"), ("day", "field.day"),
];
const MEETING_FIELDS: &[(&str, &str)] = &[
    ("title", "field.topic"), ("lead", "field.lead"), ("team", "field.team"), ("at", "field.at"), ("notes", "field.note"), ("crew", "field.crew"), ("jobs", "kind.job"),
];
const AGENDA: [&str; 3] = ["past", "new", "general"];

pub fn call(cx: &Cx, method: &str, args: &Value) -> Rpc {
    match method {
        "job.save" => save_job(cx, args),
        "job.draftcheck" => keep_draft(cx, args),
        "job.delete" => delete(cx, args),
        "job.lessons" => Ok(json!({ "rows": lessons(cx, None, &s(args, "title"), &s(args, "place"), &args["hazards"])? })),
        "meeting.save" => save_meeting(cx, args),
        "meeting.delete" => {
            let mut n = 0;
            for id in store::ids(args) {
                n += store::delete(cx, "meeting", id)? as i64;
            }
            Ok(json!({ "n": n }))
        }
        "job.check" | "job.plan" | "job.sign" | "job.confirm" | "job.go" => {
            let mut r = asked(cx.c, "job", args)?;
            if guard::outdated(&r, args) {
                return Ok(json!({ "conflict": view(cx, &r)? }));
            }
            let stops = match method {
                "job.check" => check(cx, &mut r, args),
                "job.plan" => plan(cx, &mut r, args),
                "job.sign" => sign(cx, &mut r, args),
                "job.confirm" => confirm(cx, &mut r, args),
                _ => go(cx, &mut r, args),
            }?;
            Ok(if stops.is_empty() { json!({ "record": view(cx, &r)? }) } else { blocked(stops) })
        }
        _ => Err(not_found(method)),
    }
}

type Stops = Out<Vec<Value>>;

fn wrong_state() -> Stops {
    Ok(vec![block("block.state", json!({}))])
}

fn save_job(cx: &Cx, args: &Value) -> Rpc {
    let old = args["id"].is_i64().then(|| asked(cx.c, "job", args)).transpose()?;
    let sample = match &old {
        Some(r) => r.sample,
        None => args["sample"] == true || guard::from_sample(cx, "risk", &args["set"]["risks"])?,
    };
    let set = &guard::of_sample(&args["set"], sample);
    if let Some(r) = &old {
        if stale(r, args) {
            return Ok(json!({ "conflict": view(cx, r)? }));
        }
        if ["done", "cancelled"].contains(&r.status.as_str()) {
            return Ok(blocked(wrong_state()?));
        }
    }
    let mut data = old.as_ref().map_or_else(|| json!({ "place": "", "equipment": "", "lead": null, "crew": [], "hazards": [], "risks": [], "day": clock::iso(cx.today()),
        "check": null, "rounds": [], "draft": null, "steps": [], "review": null, "confirm": null, "lesson": "", "started": null, "finished": null }), |r| r.data.clone());
    put_text(set, "place", TITLE_MAX, &mut data)?;
    put_text(set, "equipment", TITLE_MAX, &mut data)?;
    put_who(cx, set, "lead", &mut data)?;
    if has(set, "crew") {
        let signed = items(&data["crew"]).to_vec();
        data["crew"] = store::crew(cx, &set["crew"])?.into_iter().map(|p| {
            signed.iter().find(|o| o["id"] == p["id"]).cloned().unwrap_or_else(|| json!({ "id": p["id"], "name": p["name"], "sign": null }))
        }).collect();
    }
    if has(set, "hazards") {
        data["hazards"] = json!(kinds(&set["hazards"])?);
    }
    if has(set, "risks") {
        data["risks"] = json!(guard::known(cx, "risk", &set["risks"])?);
    }
    if let Some(day) = set["day"].as_str().filter(|d| !d.is_empty()) {
        data["day"] = json!(clock::iso(clock::date(day).ok_or_else(|| user("error.invalid"))?));
    }
    let r = match old {
        None => insert(cx, "job", "ready", &store::title(set, "title")?, &data, sample)?,
        Some(mut r) => {
            let before = r.json();
            if has(set, "title") {
                r.title = store::title(set, "title")?;
            }
            r.data = data;
            save(cx, &mut r)?;
            changed(cx, &r, &before, FIELDS)?;
            r
        }
    };
    Ok(json!({ "record": view(cx, &r)? }))
}

/// Kinds of dangerous work, each once and in their usual order.
fn kinds(v: &Value) -> Out<Vec<&'static str>> {
    if items(v).iter().any(|x| !ptypes::KINDS.iter().any(|k| x == k)) {
        return Err(user("error.invalid"));
    }
    Ok(ptypes::KINDS.iter().copied().filter(|k| items(v).iter().any(|x| x == k)).collect())
}

// ---------- the check before work ----------

/// What is confirmed before work: the controls in use of the linked risks, then five that always count.
fn controls(cx: &Cx, r: &Rec) -> Out<Vec<Value>> {
    let mut out: Vec<Value> = vec![];
    for risk in guard::found(cx, "risk", &r.data["risks"])? {
        for c in risks::controls_of(cx, &risk)?.into_iter().filter(|c| c.data["state"] == "active") {
            let key = format!("c{}", c.id);
            if !out.iter().any(|x| x["key"] == key.as_str()) {
                out.push(json!({ "key": key, "name": c.title, "from": "risk" }));
            }
        }
    }
    out.extend(cx.list("stage.basics").into_iter().enumerate().map(|(n, name)| json!({ "key": format!("b{}", n + 1), "name": name, "from": "basic" })));
    Ok(out)
}

/// When each control was missing the last time it was asked before the present round. The five that always count only look at this job.
fn with_failures(cx: &Cx, r: &Rec, mut controls: Vec<Value>) -> Out<Vec<Value>> {
    let mut rounds: Vec<(Value, bool)> = items(&r.data["rounds"]).iter().map(|x| (x.clone(), true)).collect();
    for o in store::all(cx.c, "job")?.iter().filter(|o| o.id != r.id && o.sample == r.sample) {
        rounds.extend(items(&o.data["rounds"]).iter().chain([&o.data["check"]]).filter(|x| x.is_object()).map(|x| (x.clone(), false)));
    }
    let before = r.data["check"]["at"].as_i64().unwrap_or(i64::MAX);
    rounds.retain(|(x, _)| x["at"].as_i64().is_some_and(|at| at <= before));
    rounds.sort_by_key(|(x, _)| -x["at"].as_i64().unwrap_or(0));
    for c in &mut controls {
        let key = s(c, "key");
        let last = rounds.iter().find(|(x, own)| (*own || c["from"] == "risk") && x["answers"][&key].is_boolean());
        c["failed_at"] = last.filter(|(x, _)| x["answers"][&key] == false).map_or(Value::Null, |(x, _)| x["at"].clone());
    }
    Ok(controls)
}

fn answers(given: &Value, controls: &[Value]) -> Value {
    let mut out = json!({});
    for key in controls.iter().map(|c| s(c, "key")).filter(|key| given[key].is_boolean()) {
        out[&key] = given[&key].clone();
    }
    out
}

fn keep_draft(cx: &Cx, args: &Value) -> Rpc {
    let mut r = asked(cx.c, "job", args)?;
    let differs = args["differs"].as_bool();
    r.data["draft"] = json!({ "answers": answers(&args["answers"], &controls(cx, &r)?), "differs": differs, "differs_note": fit(&s(args, "differs_note"), TEXT_MAX)?, "at": cx.now });
    // Not a revision: the page that keeps the draft is still open and sends its answers with the revision it saw.
    cx.c.execute("UPDATE records SET data = ?2 WHERE id = ?1", params![r.id, r.data.to_string()])?;
    Ok(json!({ "ok": true }))
}

fn check(cx: &Cx, r: &mut Rec, args: &Value) -> Stops {
    if !["ready", "working"].contains(&r.status.as_str()) {
        return wrong_state();
    }
    let all = controls(cx, r)?;
    let given = answers(&args["answers"], &all);
    let answered = given.as_object().map_or(0, |o| o.len());
    let differs = args["differs"].as_bool();
    let note = fit(&s(args, "differs_note"), TEXT_MAX)?;
    let mut stops = vec![];
    let missing = all.len() - answered + usize::from(differs.is_none());
    if missing > 0 {
        stops.push(block("block.answers", json!({ "n": missing })));
    }
    if differs == Some(true) && note.is_empty() {
        stops.push(block("block.differs", json!({})));
    }
    if !stops.is_empty() {
        return Ok(stops);
    }
    let by = person_or_me(cx, &args["by"])?;
    let old = r.data["check"].take();
    let round = old["round"].as_i64().unwrap_or(0) + 1;
    if old.is_object() {
        r.data["rounds"].as_array_mut().ok_or_else(|| user("error.invalid"))?.push(old);
    }
    let failed: Vec<Value> = all.into_iter().filter(|c| given[s(c, "key")] == false).collect();
    r.data["check"] = json!({ "answers": given, "differs": differs, "differs_note": if differs == Some(true) { note.as_str() } else { "" }, "by": by, "at": cx.now, "round": round });
    r.data["draft"] = Value::Null;
    save(cx, r)?;
    let line = if failed.is_empty() { cx.t("stage.all_right", &[]) } else { cx.t("stage.missing", &[("names", guard::names(&failed))]) };
    store::log(cx, r, "did.checked", &json!({ "round": round }), Some(store::Change { field: "field.controls", old: None, new: Some(line) }))?;
    if differs == Some(true) {
        noted(cx, r, "did.checked", "field.note", &note)?;
    }
    Ok(vec![])
}

// ---------- the analysis ----------

fn plan(cx: &Cx, r: &mut Rec, args: &Value) -> Stops {
    if r.status != "ready" {
        return wrong_state();
    }
    let given = args["steps"].as_array().ok_or_else(|| user("error.invalid"))?;
    if given.len() > 50 {
        return Err(user("error.many"));
    }
    let old = items(&r.data["steps"]).to_vec();
    let mut steps: Vec<Value> = vec![];
    for x in given {
        let controls = items(&x["controls"]).iter().map(|c| fit(c.as_str().unwrap_or_default(), TITLE_MAX)).collect::<Out<Vec<_>>>()?;
        let known = |o: &&Value| x["id"].is_string() && o["id"] == x["id"] && !steps.iter().any(|s| s["id"] == o["id"]);
        let id = old.iter().find(known).map(|o| s(o, "id"));
        let id = id.unwrap_or_else(|| guard::next_id("t", &old.iter().chain(&steps).cloned().collect::<Vec<_>>()));
        steps.push(json!({ "id": id, "title": store::title(x, "title")?, "hazard": fit(&s(x, "hazard"), TEXT_MAX)?,
            "controls": controls.into_iter().filter(|c| !c.is_empty()).collect::<Vec<_>>(), "permits": kinds(&x["permits"])?, "hold": x["hold"] == true, "released": null }));
    }
    if steps == old {
        return Ok(vec![]);
    }
    let signed = r.data["review"].is_object() || items(&r.data["crew"]).iter().any(|p| p["sign"].is_object());
    let before = r.json();
    r.data["steps"] = json!(steps);
    r.data["review"] = Value::Null;
    r.data["confirm"] = Value::Null;
    for p in r.data["crew"].as_array_mut().into_iter().flatten() {
        p["sign"] = Value::Null;
    }
    save(cx, r)?;
    changed(cx, r, &before, &[("steps", "field.steps")])?;
    // The titles may be the same while a control, a permit or a hold is not.
    let titles = |v: &Value| items(v).iter().map(|x| s(x, "title")).collect::<Vec<_>>();
    if titles(&before["steps"]) == titles(&r.data["steps"]) {
        let words = steps_text(&r.data["steps"]);
        log(cx, r, "did.changed", &json!({}), Some(store::Change { field: "field.steps", old: Some(steps_text(&before["steps"])), new: Some(words) }))?;
    }
    if signed {
        log(cx, r, "did.unsigned", &json!({}), None)?;
    }
    Ok(vec![])
}

fn steps_text(steps: &Value) -> String {
    let one = |x: &Value| {
        let controls = items(&x["controls"]).iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ");
        [s(x, "title"), s(x, "hazard"), controls].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ")
    };
    items(steps).iter().map(one).collect::<Vec<_>>().join(" / ")
}

fn unsigned(r: &Rec) -> Vec<Value> {
    items(&r.data["crew"]).iter().filter(|p| !p["sign"].is_object()).cloned().collect()
}

fn sign(cx: &Cx, r: &mut Rec, args: &Value) -> Stops {
    if !["ready", "working"].contains(&r.status.as_str()) {
        return wrong_state();
    }
    if items(&r.data["steps"]).is_empty() {
        return Ok(vec![block("block.plan", json!({}))]);
    }
    let kept = signature(cx, &args["sign"], Some(r.id))?;
    let crew = choice(&args["role"], &["crew", "lead"])? == "crew";
    let own = if crew { json!(id_of(&args["who"])) } else { Value::Null };
    if store::signs_another(&r.data["crew"], &kept["file"], &own) || crew && r.data["review"]["sign"]["file"] == kept["file"] {
        return Err(user("error.sign"));
    }
    let name = if crew {
        let id = id_of(&args["who"]).ok_or_else(|| user("error.required"))?;
        let p = r.data["crew"].as_array_mut().and_then(|a| a.iter_mut().find(|p| p["id"] == id)).ok_or_else(|| user("error.gone"))?;
        p["sign"] = kept;
        s(p, "name")
    } else {
        let left = unsigned(r);
        if !left.is_empty() {
            return Ok(vec![block("block.crew_sign", json!({ "names": guard::names(&left) }))]);
        }
        let who = need_person(cx, if args["who"].is_null() { &r.data["lead"] } else { &args["who"] })?;
        let name = s(&who, "name");
        r.data["review"] = json!({ "who": who, "sign": kept, "at": cx.now });
        name
    };
    save(cx, r)?;
    noted(cx, r, "did.signed", if args["role"] == "lead" { "field.review" } else { "field.crew" }, &name)?;
    Ok(vec![])
}

/// The key of every control in the analysis: the step and its place in it.
fn confirm_keys(r: &Rec) -> Vec<String> {
    items(&r.data["steps"]).iter().flat_map(|x| (0..items(&x["controls"]).len()).map(move |n| format!("{}:{n}", s(x, "id")))).collect()
}

fn confirm(cx: &Cx, r: &mut Rec, args: &Value) -> Stops {
    if r.status != "ready" {
        return wrong_state();
    }
    let stops = plan_stops(r);
    if !stops.is_empty() {
        return Ok(stops);
    }
    let mut done = if r.data["confirm"].is_object() { r.data["confirm"].clone() } else { json!({}) };
    let keys = confirm_keys(r);
    for key in keys.iter().filter(|key| args["done"][key].is_boolean()) {
        done[key] = args["done"][key].clone();
    }
    let n = keys.iter().filter(|key| done[key] == true).count();
    r.data["confirm"] = done;
    save(cx, r)?;
    store::log(cx, r, "did.checked", &json!({}), Some(store::Change { field: "field.controls", old: None, new: Some(format!("{n}/{}", keys.len())) }))?;
    Ok(vec![])
}

// ---------- where it stands ----------

/// What is read once to say where a job stands.
struct Around {
    controls: Vec<Value>,
    permits: Vec<Rec>,
}

fn around(cx: &Cx, r: &Rec) -> Out<Around> {
    Ok(Around { controls: controls(cx, r)?, permits: permits::of_job(cx, r.id)? })
}

fn plan_needed(r: &Rec) -> bool {
    !items(&r.data["hazards"]).is_empty() || !items(&r.data["steps"]).is_empty()
}

/// What the analysis still lacks. Nothing when the job needs none.
fn plan_stops(r: &Rec) -> Vec<Value> {
    if !plan_needed(r) {
        return vec![];
    }
    if items(&r.data["steps"]).is_empty() {
        return vec![block("block.plan", json!({}))];
    }
    let left = unsigned(r);
    let mut out = vec![];
    if !left.is_empty() {
        out.push(block("block.crew_sign", json!({ "names": guard::names(&left) })));
    }
    if r.data["review"].is_null() {
        out.push(block("block.lead_sign", json!({})));
    }
    out
}

fn failed(r: &Rec) -> Vec<&String> {
    r.data["check"]["answers"].as_object().into_iter().flatten().filter(|(_, v)| **v == false).map(|(k, _)| k).collect()
}

fn failed_names(r: &Rec, controls: &[Value]) -> String {
    let keys = failed(r);
    guard::names(controls.iter().filter(|c| keys.iter().any(|k| c["key"] == k.as_str())))
}

/// Every control there is now has been answered with yes.
fn checked(r: &Rec, controls: &[Value]) -> bool {
    r.data["check"].is_object() && failed(r).is_empty() && (r.status != "ready" || controls.iter().all(|c| r.data["check"]["answers"][s(c, "key")] == true))
}

fn permits_needed(r: &Rec) -> Vec<&'static str> {
    let steps = items(&r.data["steps"]).iter().flat_map(|x| items(&x["permits"]));
    let asked: Vec<&Value> = items(&r.data["hazards"]).iter().chain(steps).collect();
    ptypes::KINDS.iter().copied().filter(|k| asked.iter().any(|x| *x == k)).collect()
}

/// The kinds without a permit that work may go on under. Once work has begun, one that was handed back is no longer missing.
fn permits_missing(cx: &Cx, r: &Rec, a: &Around) -> Vec<&'static str> {
    let fits = |p: &Rec| {
        let now = permits::status(cx, p);
        now == "working" || (r.status != "ready" && permits::is_live(&now)) || (r.status != "ready" && now == "closed")
    };
    permits_needed(r).into_iter().filter(|k| !a.permits.iter().any(|p| p.data["type"] == *k && fits(p))).collect()
}

fn permits_stopped(cx: &Cx, a: &Around) -> Vec<Value> {
    a.permits.iter().filter(|p| ["paused", "expired"].contains(&permits::status(cx, p).as_str())).map(|p| block("block.permit_paused", json!({ "no": p.no }))).collect()
}

fn unconfirmed(r: &Rec) -> bool {
    confirm_keys(r).iter().any(|key| r.data["confirm"][key] != true)
}

/// Why this job must not go on now, or nothing.
fn halt_in(cx: &Cx, r: &Rec, a: &Around) -> Option<Value> {
    if !["ready", "working"].contains(&r.status.as_str()) {
        return None;
    }
    if !failed(r).is_empty() {
        return Some(block("block.check_failed", json!({ "names": failed_names(r, &a.controls) })));
    }
    permits_stopped(cx, a).into_iter().next()
}

/// Everything that stands in the way of starting.
fn start_stops(cx: &Cx, r: &Rec, a: &Around) -> Vec<Value> {
    if r.status != "ready" {
        return vec![];
    }
    let mut out = vec![];
    if !failed(r).is_empty() {
        out.push(block("block.check_failed", json!({ "names": failed_names(r, &a.controls) })));
    } else if !checked(r, &a.controls) {
        out.push(block("block.check", json!({})));
    }
    out.extend(plan_stops(r));
    out.extend(permits_missing(cx, r, a).into_iter().map(|k| block("block.permit", json!({ "type": format!("hazard.{k}") }))));
    out.extend(permits_stopped(cx, a));
    if plan_needed(r) && unconfirmed(r) {
        out.push(block("block.confirm", json!({})));
    }
    out
}

fn stages(cx: &Cx, r: &Rec, a: &Around) -> Vec<Value> {
    let step = |key: &str, state: &str, note: &str, vars: Value| json!({ "key": key, "state": state, "note": note, "vars": vars });
    // `next` stands for "still to do" until the first of them is known.
    let mut out = vec![];
    out.push(if !failed(r).is_empty() {
        step("check", "stop", "stage.failed", json!({ "n": failed(r).len() }))
    } else if checked(r, &a.controls) {
        step("check", "done", "stage.done", json!({}))
    } else {
        step("check", "next", "stage.next", json!({}))
    });
    let (crew, left) = (items(&r.data["crew"]).len(), unsigned(r).len());
    out.push(if !plan_needed(r) {
        step("plan", "skip", "stage.none", json!({}))
    } else if items(&r.data["steps"]).is_empty() {
        step("plan", "next", "stage.plan", json!({}))
    } else if left > 0 {
        step("plan", "next", "stage.signs", json!({ "n": crew - left, "of": crew }))
    } else if r.data["review"].is_null() {
        step("plan", "next", "stage.review", json!({}))
    } else {
        step("plan", "done", "stage.done", json!({}))
    });
    let missing = permits_missing(cx, r, a);
    let stopped = if ["ready", "working"].contains(&r.status.as_str()) { permits_stopped(cx, a) } else { vec![] };
    out.push(if let Some(x) = stopped.first() {
        step("permit", "stop", "stage.permit_stopped", x["vars"].clone())
    } else if permits_needed(r).is_empty() {
        step("permit", "skip", "stage.none", json!({}))
    } else if missing.is_empty() {
        step("permit", "done", "stage.done", json!({}))
    } else {
        let types = missing.iter().map(|k| cx.t(&format!("hazard.{k}"), &[])).collect::<Vec<_>>().join(", ");
        step("permit", "next", "stage.permits", json!({ "types": types }))
    });
    let keys = confirm_keys(r);
    out.push(if !plan_needed(r) || (keys.is_empty() && !items(&r.data["steps"]).is_empty()) {
        step("confirm", "skip", "stage.none", json!({}))
    } else if !keys.is_empty() && !unconfirmed(r) {
        step("confirm", "done", "stage.done", json!({}))
    } else {
        let n = keys.iter().filter(|key| r.data["confirm"][key] == true).count();
        step("confirm", "next", "stage.confirm", json!({ "n": n, "of": keys.len() }))
    });
    let hold = items(&r.data["steps"]).iter().find(|x| x["hold"] == true && x["released"].is_null());
    out.push(match (r.status.as_str(), hold) {
        ("done", _) => step("finish", "done", "stage.at", json!({ "at": r.data["finished"] })),
        ("cancelled", _) => step("finish", "stop", "stage.cancelled", json!({})),
        ("working", Some(x)) => step("finish", "next", "stage.hold", json!({ "step": x["title"] })),
        ("working", None) => step("finish", "next", "stage.working", json!({ "at": r.data["started"] })),
        _ => step("finish", "next", "stage.start", json!({})),
    });
    let mut first = r.status != "cancelled";
    for x in out.iter_mut().filter(|x| x["state"] == "next") {
        if first {
            first = false;
        } else {
            x["state"] = json!("wait");
            if x["key"] == "confirm" || x["key"] == "finish" {
                x["note"] = json!("stage.later");
                x["vars"] = json!({});
            }
        }
    }
    // The end does not come next while something before it is stopped.
    if r.status == "ready" && out.iter().any(|x| x["state"] == "stop") && out[4]["state"] == "next" {
        out[4] = step("finish", "wait", "stage.later", json!({}));
    }
    out
}

// ---------- start, holds, end ----------

fn open_locks(r: &Rec, a: &Around) -> Vec<Value> {
    if r.status == "cancelled" { vec![] } else { a.permits.iter().flat_map(permits::locked).collect() }
}

fn go(cx: &Cx, r: &mut Rec, args: &Value) -> Stops {
    let a = around(cx, r)?;
    let now = r.status.clone();
    match (choice(&args["to"], &["start", "finish", "cancel", "release"])?.as_str(), now.as_str()) {
        ("start", "ready") => {
            let stops = start_stops(cx, r, &a);
            if !stops.is_empty() {
                return Ok(stops);
            }
            r.status = "working".into();
            r.data["started"] = json!(cx.now);
            save(cx, r)?;
            moved(cx, r, "did.started", json!({}), "status.ready", "status.working")?;
        }
        ("release", "working") => {
            if let Some(h) = halt_in(cx, r, &a) {
                return Ok(vec![h]);
            }
            let by = need_person(cx, if args["by"].is_null() { &r.data["review"]["who"] } else { &args["by"] })?;
            let steps = r.data["steps"].as_array_mut().ok_or_else(|| user("error.invalid"))?;
            let at = steps.iter().position(|x| x["id"] == args["step"] && x["hold"] == true).ok_or_else(|| user("error.gone"))?;
            if let Some(x) = steps[..at].iter().find(|x| x["hold"] == true && x["released"].is_null()) {
                return Ok(vec![block("block.hold", json!({ "step": x["title"] }))]);
            }
            if !steps[at]["released"].is_null() {
                return wrong_state();
            }
            let line = format!("{} · {}", s(&steps[at], "title"), s(&by, "name"));
            steps[at]["released"] = json!({ "by": by, "at": cx.now });
            save(cx, r)?;
            noted(cx, r, "did.released", "field.steps", &line)?;
        }
        ("finish", "working") => {
            let mut stops: Vec<Value> = items(&r.data["steps"]).iter().filter(|x| x["hold"] == true && x["released"].is_null())
                .map(|x| block("block.hold", json!({ "step": x["title"] }))).collect();
            let locks = open_locks(r, &a);
            if !locks.is_empty() {
                stops.push(block("block.locks", json!({ "names": guard::names(&locks) })));
            }
            let points = a.permits.iter().any(|p| p.data["issued"].is_i64() && !items(&p.data["points"]).is_empty());
            if points && args["locks_off"] != true {
                stops.push(block("block.locks_off", json!({})));
            }
            if !stops.is_empty() {
                return Ok(stops);
            }
            let lesson = fit(&s(args, "lesson"), TEXT_MAX)?;
            r.status = "done".into();
            r.data["finished"] = json!(cx.now);
            r.data["finished_by"] = person_or_me(cx, &args["by"])?;
            r.data["lesson"] = json!(lesson);
            save(cx, r)?;
            moved(cx, r, "did.finished", json!({}), "status.working", "status.finished")?;
            if !lesson.is_empty() {
                noted(cx, r, "did.finished", "field.lesson", &lesson)?;
            }
        }
        ("cancel", "ready" | "working") => {
            let locks = open_locks(r, &a);
            if !locks.is_empty() {
                return Ok(vec![block("block.locks", json!({ "names": guard::names(&locks) }))]);
            }
            let why = fit(&s(args, "why"), TEXT_MAX)?;
            r.status = "cancelled".into();
            r.data["cancelled"] = json!({ "at": cx.now, "why": why });
            save(cx, r)?;
            moved(cx, r, "did.cancelled", json!({}), &format!("status.{now}"), "status.cancelled")?;
            if !why.is_empty() {
                noted(cx, r, "did.cancelled", "field.note", &why)?;
            }
        }
        _ => return wrong_state(),
    }
    Ok(vec![])
}

fn delete(cx: &Cx, args: &Value) -> Rpc {
    let (mut n, mut failed) = (0, vec![]);
    for id in store::ids(args) {
        match store::find(cx.c, "job", id)? {
            Some(r) if ["ready", "cancelled"].contains(&r.status.as_str()) => n += store::delete(cx, "job", id)? as i64,
            Some(r) => failed.push(json!({ "id": r.id, "no": r.no })),
            None => {}
        }
    }
    Ok(json!({ "n": n, "failed": failed }))
}

/// What earlier jobs left for the next one: of the same name, or at the same place with the same kind of danger.
fn lessons(cx: &Cx, but: Option<i64>, title: &str, place: &str, hazards: &Value) -> Out<Vec<Value>> {
    let near = |r: &Rec| !place.is_empty() && same(r.text("place"), place) && items(&r.data["hazards"]).iter().any(|h| items(hazards).contains(h));
    let mut rows: Vec<Value> = store::all(cx.c, "job")?.iter()
        .filter(|r| r.status == "done" && Some(r.id) != but && !r.text("lesson").is_empty() && ((!title.is_empty() && same(&r.title, title)) || near(r)))
        .map(|r| {
            let by = [&r.data["finished_by"], &r.data["lead"]].into_iter().find_map(|p| p["name"].as_str()).unwrap_or_default();
            json!({ "at": r.data["finished"], "text": r.data["lesson"], "by": by, "job": r.title })
        }).collect();
    rows.sort_by_key(|x| -x["at"].as_i64().unwrap_or(0));
    rows.truncate(10);
    Ok(rows)
}

// ---------- what a job looks like ----------

fn row_in(cx: &Cx, r: &Rec, a: &Around) -> Value {
    let mut out = r.base();
    for key in ["place", "day", "hazards", "lead", "equipment"] {
        out[key] = r.data[key].clone();
    }
    out["stages"] = json!(stages(cx, r, a));
    if halt_in(cx, r, a).is_some() {
        out["status"] = json!("stopped");
    }
    out
}

pub fn row(cx: &Cx, r: &Rec) -> Rpc {
    Ok(row_in(cx, r, &around(cx, r)?))
}

fn view(cx: &Cx, r: &Rec) -> Rpc {
    let a = around(cx, r)?;
    let mut out = r.json();
    for (k, v) in row_in(cx, r, &a).as_object().into_iter().flatten() {
        out[k] = v.clone();
    }
    out["blocks"] = json!(start_stops(cx, r, &a));
    out["halt"] = json!(halt_in(cx, r, &a));
    out["need_permits"] = json!(if r.status == "cancelled" { vec![] } else { permits_missing(cx, r, &a) });
    out["open_locks"] = json!(open_locks(r, &a).len());
    out["risks"] = guard::found(cx, "risk", &r.data["risks"])?.iter().map(|x| risks::row(cx, x)).collect::<Out<Value>>()?;
    out["permits"] = a.permits.iter().map(|p| permits::row(cx, p)).collect::<Out<Value>>()?;
    out["lessons"] = json!(lessons(cx, Some(r.id), &r.title, r.text("place"), &r.data["hazards"])?);
    out["actions"] = json!(actions::of_source(cx, "job", r.id)?);
    out["controls"] = json!(with_failures(cx, r, a.controls)?);
    Ok(out)
}

pub fn detail(cx: &Cx, args: &Value) -> Rpc {
    if args["kind"] == "meeting" { meeting_view(cx, &asked(cx.c, "meeting", args)?) } else { view(cx, &asked(cx.c, "job", args)?) }
}

pub fn list(cx: &Cx, args: &Value) -> Rpc {
    if args["kind"] == "meeting" {
        return meeting_list(cx, args);
    }
    let f = &args["f"];
    let mut rows = vec![];
    for r in store::all(cx.c, "job")?.iter().filter(|r| store::shown(f, r)) {
        rows.push(row(cx, r)?);
    }
    let of = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let count = |status: &str| rows.iter().filter(|r| r["status"] == status).count();
    let counts = json!({ "all": rows.len(), "stopped": count("stopped"), "ready": count("ready"), "working": count("working"), "done": count("done"), "cancelled": count("cancelled") });
    let options = json!({ "places": store::used(rows.iter().map(|r| of(&r["place"]))) });
    let q = if f["q"].is_string() { &f["q"] } else { &args["q"] };
    rows.retain(|r| {
        let day = of(&r["day"]);
        store::passes(f, "status", &of(&r["status"])) && within(f, &day) && store::found(q, &[&of(&r["no"]), &of(&r["title"]), &of(&r["place"]), &of(&r["lead"]["name"])])
    });
    rows.sort_by(|a, b| b["day"].as_str().cmp(&a["day"].as_str()).then(b["id"].as_i64().cmp(&a["id"].as_i64())));
    Ok(store::page(rows, args, json!({ "counts": counts, "options": options })))
}

/// Days written as `YYYY-MM-DD` sort like the days themselves. Both ends count.
fn within(f: &Value, day: &str) -> bool {
    let end = |key: &str| f[key].as_str().filter(|x| !x.is_empty());
    end("from").is_none_or(|from| day >= from) && end("to").is_none_or(|to| day <= to)
}

// ---------- meetings ----------

fn save_meeting(cx: &Cx, args: &Value) -> Rpc {
    let old = args["id"].is_i64().then(|| asked(cx.c, "meeting", args)).transpose()?;
    let sample = match &old {
        Some(r) => r.sample,
        None => args["sample"] == true || guard::from_sample(cx, "job", &args["set"]["jobs"])?,
    };
    let set = &guard::of_sample(&args["set"], sample);
    if let Some(r) = old.as_ref().filter(|r| stale(r, args)) {
        return Ok(json!({ "conflict": meeting_view(cx, r)? }));
    }
    let was_done = old.as_ref().is_some_and(|r| r.status == "done");
    let blank = || json!({ "lead": null, "team": "", "at": cx.now, "notes": "", "agenda": AGENDA.map(|key| json!({ "key": key, "answer": null, "note": "" })), "crew": [], "jobs": [], "edited_after": false });
    let mut data = old.as_ref().map_or_else(blank, |r| r.data.clone());
    let topic = if has(set, "topic") { fit(&s(set, "topic"), TITLE_MAX)? } else { old.as_ref().map_or_else(String::new, |r| r.title.clone()) };
    put_who(cx, set, "lead", &mut data)?;
    put_text(set, "team", TITLE_MAX, &mut data)?;
    put_text(set, "notes", TEXT_MAX, &mut data)?;
    if !set["at"].is_null() {
        data["at"] = json!(guard::moment(&set["at"])?);
    }
    for given in items(&set["agenda"]) {
        let Some(line) = data["agenda"].as_array_mut().and_then(|a| a.iter_mut().find(|x| x["key"] == given["key"])) else {
            return Err(user("error.invalid"));
        };
        line["answer"] = if s(given, "answer").is_empty() { Value::Null } else { json!(choice(&given["answer"], &["yes", "no", "na"])?) };
        line["note"] = json!(fit(&s(given, "note"), TEXT_MAX)?);
    }
    if has(set, "crew") {
        data["crew"] = json!(attendees(cx, old.as_ref(), &set["crew"])?);
    }
    if has(set, "jobs") {
        data["jobs"] = json!(guard::known(cx, "job", &set["jobs"])?);
    }
    let finish = args["finish"] == true || was_done;
    if finish {
        let empty = data["lead"].is_null() || s(&data, "team").is_empty() || topic.is_empty() || s(&data, "notes").is_empty() || items(&data["crew"]).is_empty();
        if empty || items(&data["agenda"]).iter().any(|x| x["answer"] == "yes" && s(x, "note").is_empty()) {
            return Err(user("error.required"));
        }
        let mut stops = vec![];
        let open = items(&data["agenda"]).iter().filter(|x| x["answer"].is_null()).count();
        if open > 0 {
            stops.push(block("block.answers", json!({ "n": open })));
        }
        let unsigned: Vec<&Value> = items(&data["crew"]).iter().filter(|x| !x["sign"].is_object()).map(|x| &x["who"]).collect();
        if !unsigned.is_empty() {
            stops.push(block("block.crew_sign", json!({ "names": guard::names(unsigned) })));
        }
        if !stops.is_empty() {
            return Ok(blocked(stops));
        }
    }
    let status = if finish { "done" } else { "draft" };
    let r = match old {
        None => insert(cx, "meeting", status, &topic, &data, sample)?,
        Some(mut r) => {
            let before = r.json();
            if was_done && (r.title != topic || r.data != data) {
                data["edited_after"] = json!(true);
            }
            r.title = topic;
            r.data = data;
            r.status = status.into();
            save(cx, &mut r)?;
            changed(cx, &r, &before, MEETING_FIELDS)?;
            log_agenda(cx, &r, &before["agenda"])?;
            if finish && !was_done {
                moved(cx, &r, "did.finished", json!({}), "status.meeting_draft", "status.done")?;
            }
            r
        }
    };
    Ok(json!({ "record": meeting_view(cx, &r)? }))
}

fn log_agenda(cx: &Cx, r: &Rec, before: &Value) -> Out<()> {
    let line = |x: &Value| {
        let answer = x["answer"].as_str().map(|a| cx.t(&format!("common.{a}"), &[]));
        answer.map(|a| [a, s(x, "note")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · "))
    };
    for (old, new) in items(before).iter().zip(items(&r.data["agenda"])).filter(|(old, new)| old != new) {
        log(cx, r, "did.changed", &json!({}), Some(store::Change { field: "field.agenda", old: line(old), new: line(new) }))?;
    }
    Ok(())
}

/// Those who took part, with their signatures. After the meeting is done a signature is never taken away.
fn attendees(cx: &Cx, meeting: Option<&Rec>, new: &Value) -> Out<Vec<Value>> {
    let (all, done) = meeting.map_or((Value::Null, false), |r| (r.data["crew"].clone(), r.status == "done"));
    let old = items(&all);
    let mut out: Vec<Value> = vec![];
    for x in items(new) {
        let who = guard::person(cx, &x["who"])?;
        if who.is_null() || out.iter().any(|o| o["who"]["id"] == who["id"]) {
            continue;
        }
        let kept = old.iter().find(|o| o["who"]["id"] == who["id"]).map_or(&Value::Null, |o| &o["sign"]);
        let file = if x["sign"].is_string() { &x["sign"] } else { &x["sign"]["file"] };
        // A tool neither signs nor takes a signature away.
        let tool = file.is_null() && store::may_sign(cx).is_err();
        let sign = if !has(x, "sign") || tool || (file.is_null() && done) || (!file.is_null() && kept["file"] == *file) {
            kept.clone()
        } else if file.is_null() {
            Value::Null
        } else {
            let sign = signature(cx, file, meeting.map(|r| r.id))?;
            if store::signs_another(&all, &sign["file"], &who["id"]) || store::signs_another(&json!(out), &sign["file"], &who["id"]) {
                return Err(user("error.sign"));
            }
            sign
        };
        out.push(json!({ "who": who, "sign": sign }));
    }
    Ok(out)
}

fn meeting_view(cx: &Cx, r: &Rec) -> Rpc {
    let mut out = r.json();
    out["topic"] = json!(r.title);
    out["signed"] = json!(items(&r.data["crew"]).iter().filter(|x| x["sign"].is_object()).count());
    out["jobs"] = guard::found(cx, "job", &r.data["jobs"])?.iter().map(|j| json!({ "id": j.id, "title": j.title })).collect();
    Ok(out)
}

fn meeting_list(cx: &Cx, args: &Value) -> Rpc {
    let f = &args["f"];
    let mut all: Vec<Rec> = store::all(cx.c, "meeting")?.into_iter().filter(|r| store::shown(f, r)).collect();
    let n = all.len();
    let at = |r: &Rec| r.data["at"].as_i64().unwrap_or(r.created);
    all.retain(|r| {
        let texts = [r.title.as_str(), r.text("team"), r.data["lead"]["name"].as_str().unwrap_or_default()];
        within(f, &clock::iso(clock::day(at(r)))) && store::found(&args["q"], &texts)
    });
    all.sort_by_key(|r| (-at(r), -r.id));
    let mut rows = vec![];
    for r in &all {
        let mut out = meeting_view(cx, r)?;
        out["crew"] = json!(items(&r.data["crew"]).len());
        rows.push(out);
    }
    Ok(store::page(rows, args, json!({ "counts": { "all": n }, "options": {} })))
}
