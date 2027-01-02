//! What the person reads before a decision or a deletion, with everything it would touch.
use super::{call, labelled, list};
use crate::export::{day_time, name};
use crate::store;
use plugin_kit::Env;
use plugin_kit::rpc::{Out, Rpc, s};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{Asked, tell};

pub struct Card {
    pub title: String,
    pub rows: Vec<(String, String)>,
    /// Ids and revisions of everything the card speaks of.
    pub touches: Vec<(i64, i64)>,
}

/// Rows without words are left out.
fn rows(a: &Asked, all: Vec<(&str, String)>) -> Vec<(String, String)> {
    all.into_iter().filter(|r| !r.1.trim().is_empty()).map(|(key, v)| (a.t(&format!("card.{key}"), &[]), v)).collect()
}

fn joined(v: &Value, of: impl Fn(&Value) -> String) -> String {
    list(v).map(of).filter(|x| !x.is_empty()).collect::<Vec<_>>().join("\n")
}

pub fn read(a: &Asked, env: &Env, kind: &str, id: &Value) -> Rpc {
    call(a.db, env, "get", &json!({ "kind": kind, "id": id }))
}

fn touched<'v>(all: impl IntoIterator<Item = &'v Value>) -> Vec<(i64, i64)> {
    all.into_iter().filter_map(|r| Some((r["id"].as_i64()?, r["rev"].as_i64().unwrap_or(0)))).collect()
}

/// The person as they will be written, also when only the id was given.
fn person(a: &Asked, v: &Value) -> Out<String> {
    Ok(match v["id"].as_i64() {
        Some(id) => store::get(a.db, "person", id).map_err(|_| tell("There is no person with this id."))?.title,
        None => s(v, "name"),
    })
}

pub fn decide(a: &Asked, env: &Env, kind: &str, args: &mut Value) -> Out<Card> {
    let r = read(a, env, kind, &args["id"])?;
    args["rev"] = r["rev"].clone();
    let by = person(a, &args["by"])?;
    let mut touches = touched([&r]);
    let mut out = vec![(kind, labelled(&r))];
    let points = joined(&r["points"], |p| [s(p, "name"), s(p, "place")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · "));
    if kind == "permit" {
        out.push(("type", a.t(&format!("hazard.{}", s(&r, "type")), &[])));
        out.push(("place", [s(&r, "zone"), s(&r, "place")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ")));
        out.push(("time", format!("{} – {}", day_time(&r["start"]), day_time(&r["end"]))));
        out.push(("holder", name(&r["holder"])));
        out.push(("crew", joined(&r["crew"], name)));
    }
    let title = match (kind, a.action) {
        ("permit", "issue") => {
            args["checks"] = list(&r["form"]["checks"]).map(|_| true).collect();
            args["overlaps"] = list(&r["overlaps"]).map(|o| o["id"].clone()).collect();
            for o in list(&r["overlaps"]) {
                touches.extend(touched([&store::get(a.db, "permit", o["id"].as_i64().unwrap_or(0))?.base()]));
            }
            let overlaps = joined(&r["overlaps"], |o| format!("{} ({})", labelled(o), s(o, "zone")));
            out.push(("issuer", by));
            out.push(("points", joined(&r["points"], |p| format!("{} · {} {} · {}", s(p, "name"), p["method"].as_str().map(|m| a.t(&format!("method.{m}"), &[])).unwrap_or_default(), s(p, "value"), name(&p["by"])))));
            out.push(("checks", joined(&r["form"]["checks"], |c| format!("✓ {}", c.as_str().unwrap_or_default()))));
            out.push(("overlaps", if overlaps.is_empty() { a.t("card.none", &[]) } else { overlaps }));
            "issue"
        }
        ("permit", "resume" | "extend") => {
            args["rechecked"] = json!(true);
            out.push(("why", s(&r["pause"], "why")));
            out.push(("new_end", s(args, "end").replace('T', " ")));
            out.push(("by", by));
            out.push(("rechecked", points));
            if a.action == "resume" { "resume" } else { "extend" }
        }
        ("permit", "close") => {
            let ok = args["passed"] != false;
            args["ok"] = json!(ok);
            out.push(("by", by));
            out.push(("test", format!("{}: {}", s(&r["form"], "test"), a.t(if ok { "card.test_ok" } else { "card.test_bad" }, &[]))));
            out.push(("seen", s(args, "note")));
            "close"
        }
        ("permit", _) => {
            out.push(("why", s(args, "why")));
            "cancel_permit"
        }
        ("risk", step) => {
            args["step"] = json!(step);
            let asked = &r["acceptance"];
            let given = |own: String, before: String| if own.is_empty() { before } else { own };
            for c in list(&r["controls"]).filter_map(|c| c["id"].as_i64()) {
                touches.extend(touched([&store::get(a.db, "control", c)?.base()]));
            }
            out.push(("left", format!("{} {}", r["left"]["score"], a.t(&format!("level.{}", r["left"]["level"]), &[]))));
            out.push(("why", s(asked, "why")));
            out.push(("approver", given(by, name(&asked["by"]))));
            out.push(("until", given(s(args, "until"), s(asked, "until"))));
            out.push(("seen", s(args, "note")));
            step
        }
        ("inspection", "send_back") => {
            out.push(("why", s(args, "why")));
            "send_back"
        }
        ("inspection", _) => {
            if r["approval"].is_object() {
                out.push(("approver", name(&r["approval"]["by"])));
                out.push(("effect", format!("{}\n{}", a.t("inspect.reopen_body", &[]), a.t("card.forever", &[]))));
            }
            "reopen"
        }
        (_, action) => {
            let to = action.split('_').next().unwrap_or_default();
            args["to"] = json!(to);
            for p in list(&r["permits"]) {
                touches.extend(touched([p]));
            }
            let permits = joined(&r["permits"], |p| format!("{} · {}", labelled(p), a.t(&format!("status.{}", if p["status"] == "closed" { "permit_closed" } else { p["status"].as_str().unwrap_or_default() }), &[])));
            out.push(("place", s(&r, "place")));
            out.push(("crew", joined(&r["crew"], name)));
            out.push(("permits", permits));
            match to {
                "start" => {
                    out.push(("controls", joined(&r["controls"], |c| if r["check"]["answers"][s(c, "key")] == true { format!("✓ {}", s(c, "name")) } else { String::new() })));
                    out.push(("confirmed", joined(&r["steps"], |t| list(&t["controls"]).filter_map(Value::as_str).map(|c| format!("✓ {}: {c}", s(t, "title"))).collect::<Vec<_>>().join("\n"))));
                }
                "finish" => {
                    args["locks_off"] = json!(true);
                    out.push(("locks_off", a.t("card.locks_off_yes", &[])));
                    out.push(("lesson", s(args, "lesson")));
                    out.push(("by", by));
                }
                "cancel" => {
                    out.push(("why", s(args, "why")));
                    out.push(("effect", a.t("card.forever", &[])));
                }
                _ => {
                    let step = list(&r["steps"]).find(|t| t["id"] == args["step"]).ok_or_else(|| tell("There is no step with this id."))?;
                    out.push(("step", s(step, "title")));
                    out.push(("controls", joined(&step["controls"], |c| c.as_str().unwrap_or_default().to_string())));
                    out.push(("by", if by.is_empty() { name(&r["review"]["who"]) } else { by }));
                }
            }
            if to == "cancel" { "cancel_job" } else { to }
        }
    };
    Ok(Card { title: a.t(&format!("card.{title}"), &[]), rows: rows(a, out), touches })
}

pub fn clear_sample(a: &Asked) -> Out<Card> {
    let all = plugin_kit::db::all(a.db, "SELECT id, rev FROM records WHERE sample = 1 ORDER BY id", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?;
    let words = vec![("count", all.len().to_string()), ("effect", format!("{}\n{}", a.t("card.sample_effect", &[]), a.t("card.forever", &[])))];
    Ok(Card { title: a.t("card.clear_sample", &[]), rows: rows(a, words), touches: all })
}

pub fn delete(a: &Asked, env: &Env, kind: &str, args: &Value) -> Out<Card> {
    let mut all = vec![];
    for id in store::ids(args) {
        all.push(read(a, env, kind, &json!(id))?);
    }
    let mut items: Vec<String> = all.iter().take(20).map(labelled).collect();
    if all.len() > 20 {
        items.push(a.t("card.more", &[("n", (all.len() - 20).to_string())]));
    }
    let mut effect = vec![];
    let mut touches = touched(&all);
    let sum = |key: &str| all.iter().map(|r| r[key].as_array().map_or_else(|| r[key].as_u64().unwrap_or(0) as usize, Vec::len)).sum::<usize>();
    match kind {
        "inspection" if sum("actions") > 0 => effect.push(a.t("card.actions_stay", &[("n", sum("actions").to_string())])),
        "checklist" if sum("used") > 0 => effect.push(a.t("card.inspections_stay", &[("n", sum("used").to_string())])),
        "control" => {
            let mut hit: Vec<&Value> = all.iter().flat_map(|c| list(&c["risks"])).collect();
            hit.sort_by_key(|r| r["id"].as_i64());
            hit.dedup_by_key(|r| r["id"].as_i64());
            for r in &hit {
                touches.extend(touched([&store::get(a.db, "risk", r["id"].as_i64().unwrap_or(0))?.base()]));
            }
            if !hit.is_empty() {
                let names = hit.iter().map(|r| labelled(r)).collect::<Vec<_>>().join(", ");
                effect.push(a.t("card.rescored", &[("n", hit.len().to_string()), ("names", names)]));
            }
        }
        "action" if args["series"] == true => effect.push(a.t("card.series_effect", &[])),
        _ => {}
    }
    effect.push(a.t("card.forever", &[]));
    let title = if kind == "action" && args["series"] == true { "card.delete_series".to_string() } else { format!("card.delete_{kind}s") };
    Ok(Card { title: a.t(&title, &[]), rows: rows(a, vec![("count", all.len().to_string()), ("items", items.join("\n")), ("effect", effect.join("\n"))]), touches })
}
