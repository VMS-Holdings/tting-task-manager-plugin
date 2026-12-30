//! What an assistant can do here: the same data and actions as the screen, through the same methods. What cannot be taken back
//! shows a card first. The card is made again when the work runs: when it would say something else, nothing happens.
mod cards;
mod errors;
mod schema;

use crate::app::App;
use crate::export::Words;
use crate::reader::all;
use crate::rpc::{Fault, Out, Rpc, USER_ERROR, s};
use cards::Card;
use errors::{explain, refused};
use schema::{Ask, PAGE, TABLES, Tool, WITH_CARD, check, tools};
use serde_json::{Map, Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

const PREFIX: &str = "planned_maintenance_";

/// An error for the assistant, in plain English.
fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    tools().into_iter().filter_map(|t| if outside { t.outside() } else { Some(t) }).map(|t| t.json()).collect()
}

/// The tool, once the call fits it.
fn find(name: &str, args: &Value, outside: bool) -> Out<(Tool, Value)> {
    let tool = tools().into_iter().find(|t| name.strip_prefix(PREFIX) == Some(t.name)).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
    let always = matches!(tool.ask, Ask::Always) || matches!(tool.ask, Ask::When(a) if a != WITH_CARD && args["action"] == a);
    if outside && always {
        return Err(only_inside());
    }
    let args = if args.is_null() { json!({}) } else { args.clone() };
    check(&args, &tool.input, "input")?;
    Ok((tool, args))
}

fn only_inside() -> Fault {
    tell("This needs the approval of the user on a card, which works only in a conversation inside the app. Nothing was done.")
}

/// A method of the screen, with its arguments and what is said once it is done.
struct Work {
    method: &'static str,
    args: Value,
    said: fn(&Value) -> String,
}

fn work(method: &'static str, args: Value, said: fn(&Value) -> String) -> Work {
    Work { method, args, said }
}

/// The one thing a call of `save` or `apply` is about.
fn only<'a>(args: &'a Value, keys: &[&'static str]) -> Out<(&'static str, &'a Value)> {
    let mut given = keys.iter().filter(|k| !args[**k].is_null());
    match (given.next(), given.next()) {
        (Some(key), None) => Ok((key, &args[*key])),
        _ => Err(tell(format!("Give exactly one of: {}", keys.join(", ")))),
    }
}

/// `{ id, rev, set }`. Without a `rev`, only the fields given are laid over what is there now.
fn edit(given: &Value) -> Value {
    let mut set = given.as_object().cloned().unwrap_or_default();
    let (id, rev) = (set.remove("id"), set.remove("rev"));
    let mut args = json!({ "set": set });
    if let Some(id) = id {
        args["id"] = id;
        match rev {
            Some(rev) => args["rev"] = rev,
            None => args["force"] = json!(true),
        }
    }
    args
}

fn n(v: &Value) -> i64 {
    v.as_i64().unwrap_or(0)
}

const SAVES: [&str; 9] = ["vessel", "part", "definition", "shared_part", "stay", "job", "comment", "settings", "sheet"];
const APPLIES: [&str; 3] = ["definition", "copy", "flags"];

fn plan(app: &App, tool: &str, args: &Value) -> Out<Work> {
    let saved = |v: &Value| format!("Saved, id {}.", v["id"]);
    Ok(match tool {
        "complete" => work("complete", args.clone(), |v| {
            let rows = v["saved"].as_array().map_or(0, Vec::len);
            let waiting = v["saved"].as_array().into_iter().flatten().filter(|r| r["approval"] == "wait").count();
            format!("{rows} jobs recorded as done{}.", if waiting > 0 { format!(", {waiting} of them wait for approval") } else { String::new() })
        }),
        "reschedule" => work("move.ask", args.clone(), |v| {
            let rows = v["moved"].as_array().map_or(0, Vec::len);
            let waiting = v["moved"].as_array().into_iter().flatten().filter(|r| r["state"] == "wait").count();
            if waiting > 0 { format!("{waiting} new dates wait for approval.") } else { format!("{rows} jobs moved.") }
        }),
        "log_hours" => work("hours.save", args.clone(), |v| {
            let fast = v["fast"].as_array().filter(|f| !f.is_empty()).map(|f| format!(" More than 24 hours a day on parts {}; check them with the user.", json!(f))).unwrap_or_default();
            format!("{} readings saved.{fast}", v["saved"])
        }),
        "save" => {
            let (what, given) = only(args, &SAVES)?;
            match what {
                "comment" => work("comment.add", given.clone(), saved),
                "settings" => work("settings.save", json!({ "set": given }), |_| "Settings saved.".into()),
                "sheet" => work("sheet.save", given.clone(), |v| format!("{} jobs and {} new parts added.", v["jobs"], v["parts"])),
                _ => {
                    let mut args = edit(given);
                    let need: &[&str] = match what {
                        "vessel" => &["name"],
                        "part" => &["vessel", "name"],
                        "definition" => &["component", "name"],
                        "stay" => &["vessel", "kind", "start_on", "end_on"],
                        _ => &["name"],
                    };
                    if let Some(key) = need.iter().find(|k| args["id"].is_null() && given[**k].is_null()) {
                        return Err(tell(format!("`{what}.{key}` is missing. To change one that is there, give its `{what}.id`")));
                    }
                    if what == "shared_part" && args["id"].is_null() {
                        args["set"]["vessel"] = Value::Null;
                    }
                    let method = match what {
                        "vessel" => "vessel.save",
                        "definition" => "def.save",
                        "stay" => "stay.save",
                        "job" => "job.save",
                        _ => "part.save",
                    };
                    work(method, args, saved)
                }
            }
        }
        "apply" => match only(args, &APPLIES)? {
            ("definition", given) => {
                let def = app.call("def.get", &json!({ "id": given["id"] }))?;
                let on = def["apply"].as_array().ok_or_else(|| tell("This definition belongs to a part of one vessel. Only a shared one can be applied."))?;
                // The method takes every vessel the definition is to be on and removes it from the rest.
                let mut vessels = given["vessels"].as_array().cloned().unwrap_or_default();
                let named: Vec<Value> = vessels.iter().map(|v| v["vessel"].clone()).collect();
                vessels.extend(on.iter().filter(|v| v["applied"] == true && !named.contains(&v["vessel"])).map(|v| json!({ "vessel": v["vessel"] })));
                work("def.apply", json!({ "id": given["id"], "vessels": vessels }), |v| format!("{} jobs added, {} skipped for want of a running hours counter.", v["added"], v["skipped"]))
            }
            ("copy", given) => work("copy.parts", given.clone(), |v| format!("{} parts and {} jobs added.", v["parts"], v["jobs"])),
            (_, given) => work("part.flags", json!({ "id": given["part"] }), |v| format!("{} parts changed.", v["n"])),
        },
        "decide" => {
            let (ids, how) = (args["ids"].as_array().cloned().unwrap_or_default(), s(args, "how"));
            match (s(args, "what").as_str(), how.as_str()) {
                ("completion", "approve") => work("completion.approve", json!({ "ids": ids }), |v| format!("{} finished jobs approved.", v["n"])),
                _ if ids.len() > 1 => return Err(tell("`ids` can hold only one id here")),
                ("completion", "refuse") if s(args, "reason").is_empty() => return Err(tell("`reason` is missing: say why the job is sent back")),
                ("completion", "refuse") => work("completion.back", json!({ "id": ids[0], "reason": args["reason"] }), |_| "The finished job was sent back and is due again.".into()),
                ("completion", _) => return Err(tell("`how` must be approve or refuse for a finished job")),
                (_, "other") if args["on"].is_null() == args["hours"].is_null() => return Err(tell("For `other`, give either `on` or `hours`")),
                (_, how) => {
                    let how = match how {
                        "approve" => "ok",
                        "refuse" => "no",
                        _ => "other",
                    };
                    let mut asked = json!({ "id": ids[0], "how": how });
                    for key in ["on", "hours"].iter().filter(|k| how == "other" && !args[**k].is_null()) {
                        asked[*key] = args[*key].clone();
                    }
                    work("move.decide", asked, |v| if v["state"] == "no" { "The old date stays.".into() } else { "The new date counts.".into() })
                }
            }
        }
        "undo_completion" => work("completion.undo", args.clone(), |v| format!("The record was taken back. Job {} is due as before.", v["job"])),
        "delete" => {
            let method = match s(args, "what").as_str() {
                "vessel" => "vessel.delete",
                "part" => "part.delete",
                "definition" => "def.delete",
                "job" => "job.delete",
                "hours" => "hours.delete",
                "stay" => "stay.delete",
                "comment" => "comment.delete",
                _ => "file.delete",
            };
            work(method, json!({ "id": args["id"] }), |_| "Deleted.".into())
        }
        "sample" if args["action"] == "clear" => work("sample.clear", json!({}), |_| "The sample is gone.".into()),
        "sample" => work("sample.load", json!({}), |v| if v["added"] == true || n(&v["added"]) > 0 { "Made-up vessels and jobs added.".into() } else { "The sample is there already.".into() }),
        _ => return Err(tell("unknown tool")),
    })
}

/// The language the card was made in, and a number that changes with everything the card and the work rest on.
fn stamp(lang: &str, card: &Card) -> Value {
    let mut h = DefaultHasher::new();
    (&card.title, &card.rows, card.seen.to_string()).hash(&mut h);
    json!(format!("{lang}:{:x}", h.finish()))
}

fn run(app: &App, name: &str, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let (tool, args) = find(name, args, outside)?;
    if tool.reads {
        return read(app, tool.name, &args);
    }
    let mut todo = plan(app, tool.name, &args)?;
    todo.args["_ai"] = json!(true);
    if !matches!(tool.ask, Ask::Never) {
        // Read before the card is made again, so nothing can be saved between the two.
        let rev = app.call("rev", &json!({}))?["rev"].clone();
        let given = given.filter(|g| !g.is_null());
        let lang = given.and_then(Value::as_str).and_then(|g| g.split_once(':')).map_or("en", |g| g.0);
        match (cards::card(app, tool.name, &args, &todo, &Words::load(app, lang)?)?, given) {
            (Some(_), None) if outside => return Err(only_inside()),
            (Some(_), None) if matches!(tool.ask, Ask::When(WITH_CARD)) => {
                return Err(tell(format!("The user has to approve this. Nothing was done. Call it again with the same input and `action`: `{WITH_CARD}` to show the card.")));
            }
            (Some(_), None) => return Err(tell("The user has to approve this on a card in the app. Nothing was done.")),
            (card, Some(given)) => {
                if card.is_none_or(|c| stamp(lang, &c) != *given) {
                    return Err(tell("What this is about changed after the user approved it, so nothing was done. Read it again, then call it again to show a new card."));
                }
                todo.args["_rev"] = rev;
            }
            (None, None) => {}
        }
    }
    let out = refused(app.call(todo.method, &todo.args)?)?;
    Ok(json!({ "summary": (todo.said)(&out), "result": out }))
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    run(app, name, args, stamp, outside).map_err(|e| explain(app, e))
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let make = || {
        let (tool, args) = find(name, args, false)?;
        if tool.reads {
            return Err(tell("This tool needs no approval."));
        }
        let todo = plan(app, tool.name, &args)?;
        let card = cards::card(app, tool.name, &args, &todo, &Words::load(app, lang)?)?.ok_or_else(|| tell("This needs no approval. Call it again without `action`."))?;
        let rows: Vec<Value> = card.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        Ok(json!({ "title": card.title, "rows": rows, "stamp": stamp(lang, &card) }))
    };
    make().map_err(|e| explain(app, e))
}

// ---------- reading ----------

fn told(summary: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": summary.into(), "result": result }))
}

/// The page of a list with how many there are, at most 100 rows.
fn page(app: &App, method: &str, args: &Value, of: &str) -> Rpc {
    let mut args = args.clone();
    args["limit"] = json!(args["limit"].as_u64().unwrap_or(PAGE as u64));
    let out = app.call(method, &args)?;
    told(counted(&out, &args, of), out)
}

fn counted(out: &Value, args: &Value, of: &str) -> String {
    let (shown, total, from) = (out["rows"].as_array().map_or(0, Vec::len) as i64, n(&out["total"]), n(&args["offset"]));
    let more = if from + shown < total { format!(" Shown: {} to {}. Next page: `offset` {}.", from + 1, from + shown, from + shown) } else { String::new() };
    format!("{total} {of}.{more}")
}

/// A list whose method gives every row, cut to a page here.
fn cut(rows: Vec<Value>, args: &Value, of: &str) -> Rpc {
    let (from, most) = (n(&args["offset"]).max(0) as usize, args["limit"].as_u64().unwrap_or(PAGE as u64) as usize);
    let out = json!({ "total": rows.len(), "rows": rows.into_iter().skip(from).take(most).collect::<Vec<_>>() });
    told(counted(&out, args, of), out)
}

fn without(mut v: Value, keys: &[&str]) -> Value {
    if let Some(o) = v.as_object_mut() {
        o.retain(|k, _| !keys.contains(&k.as_str()));
    }
    v
}

fn read(app: &App, tool: &str, args: &Value) -> Rpc {
    let one = |method: &str, of: &str| {
        let row = app.call(method, &json!({ "id": args["id"] }))?;
        told(format!("{of} {}: {}", row["id"], s(&row, "name")), row)
    };
    let has = |key: &str| !args[key].is_null();
    match tool {
        "overview" => {
            let (state, mut now) = (app.call("state", &json!({}))?, without(app.call("overview", &json!({}))?, &["trend"]));
            // A photo is of no use here and longer than all the rest.
            let vessels: Vec<Value> = state["vessels"].as_array().into_iter().flatten().map(|v| without(v.clone(), &["photo", "trend"])).collect();
            let late: i64 = vessels.iter().map(|v| n(&v["overdue"]) + n(&v["critical"])).sum();
            let critical: i64 = vessels.iter().map(|v| n(&v["critical"])).sum();
            let said = format!("{} vessels, {late} overdue jobs, {critical} of them critical. Waiting: {} finished jobs, {} new dates.", vessels.len(), state["waiting"]["approvals"], state["waiting"]["moves"]);
            now["vessels"] = json!(vessels);
            for key in ["today", "sample", "ranks", "depts", "settings", "waiting"] {
                now[key] = state[key].clone();
            }
            told(said, now)
        }
        "jobs" => page(app, "jobs.list", args, "jobs"),
        "job" => {
            let job = without(app.call("job.get", args)?, &["band"]);
            told(format!("Job {}: {}, due {}.", job["id"], s(&job, "name"), job["due"].as_str().unwrap_or("without a day")), job)
        }
        "parts" if has("id") => one("part.get", "Part"),
        "parts" => {
            if (args["fleet"] == true) == has("vessel") {
                return Err(tell("Give one of `vessel`, `fleet` or `id`"));
            }
            let words = s(args, "q").to_lowercase();
            let mut rows = all(app, "parts.tree", &without(args.clone(), &["q", "limit", "offset"]))?;
            rows.retain(|r| words.split_whitespace().all(|w| s(r, "name").to_lowercase().contains(w)));
            cut(rows, args, "parts")
        }
        "definitions" if has("id") => one("def.get", "Definition"),
        "definitions" => page(app, "defs.list", args, "definitions"),
        "history" if has("id") => one("completion.get", "Record"),
        "history" => page(app, "history.list", args, "records"),
        "running_hours" if has("component") => {
            let out = app.call("hours.get", args)?;
            told(format!("{} readings of {}.", out["rows"].as_array().map_or(0, Vec::len), s(&out, "name")), out)
        }
        "running_hours" if has("year") => told(format!("Running hours of each month of {}.", args["year"]), app.call("hours.monthly", args)?),
        "running_hours" if has("vessel") => {
            let out = app.call("hours.list", args)?;
            told(format!("{} counters.", out["rows"].as_array().map_or(0, Vec::len)), out)
        }
        "running_hours" => Err(tell("Give `vessel`, `component` or `year`")),
        "year_plan" if has("month") => {
            if !has("vessel") {
                return Err(tell("`vessel` is missing: a month is shown for one vessel"));
            }
            let out = app.call("plan.month", args)?;
            told(format!("{} jobs in {}-{:02}.", out["rows"].as_array().map_or(0, Vec::len), args["year"], n(&args["month"])), out)
        }
        "year_plan" => {
            let mut out = app.call("plan.year", args)?;
            for row in out["rows"].as_array_mut().into_iter().flatten() {
                let months = row["months"].as_array().into_iter().flatten().enumerate();
                row["months"] = months.map(|(i, m)| json!({ "month": i + 1, "jobs": m["n"], "cost": m["cost"], "over_budget": m["over"] })).collect();
            }
            told(format!("The plan of {}: {} vessels.", args["year"], out["rows"].as_array().map_or(0, Vec::len)), out)
        }
        "changes" => {
            let mut out = page(app, "changes.list", args, "changes")?;
            for row in out["result"]["rows"].as_array_mut().into_iter().flatten().filter(|r| r["field"] == "photo") {
                (row["was"], row["now"]) = (Value::Null, Value::Null);
            }
            Ok(out)
        }
        _ => export(app, args),
    }
}

fn export(app: &App, args: &Value) -> Rpc {
    let what = s(args, "what");
    let (file, said) = if what == "job" {
        if args["id"].is_null() {
            return Err(tell("`id` is missing: the job to print"));
        }
        (app.call("print", &json!({ "id": args["id"] }))?, "A page to print".to_string())
    } else {
        debug_assert!(TABLES.contains(&what.as_str()));
        let filters: Map<String, Value> = args.as_object().into_iter().flatten().filter(|(k, _)| !["what", "id"].contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
        let out = app.call("export", &json!({ "what": what, "args": filters }))?;
        let said = format!("A sheet with {} rows", out["rows"]);
        (out, said)
    };
    let path = s(&file, "file");
    let name = path.rsplit('/').next().unwrap_or_default().to_string();
    Ok(json!({ "summary": format!("{said}: {name}"), "result": without(file, &["file"]), "files": [path] }))
}

/// Names on a card, the rest as a number.
fn names(w: &Words, some: &[String]) -> String {
    let mut lines: Vec<String> = some.iter().take(5).cloned().collect();
    if some.len() > 5 {
        lines.push(w.with("card.more", &[("n", (some.len() - 5).to_string())]));
    }
    lines.join("\n")
}
