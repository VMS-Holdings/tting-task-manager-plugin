//! What an assistant can do here: the same data and actions as the screen, through the same methods. What cannot be taken back
//! shows a card first. The card is made again when the work runs: when it would say something else, nothing happens.
mod cards;
mod contract;
mod errors;
mod schema;

use crate::app::App;
use crate::export::Words;
use crate::reader::all;
use crate::rpc::{Fault, Out, Rpc, USER_ERROR, s};
use cards::Card;
use errors::{explain, refused};
use contract::{Act, EDITS, Edit, NOT_SHARED, READS, Read, WITH_CARD, meant, used};
use schema::{PAGE, TABLES, check, object};
pub use contract::{all as told_to_app, list};
use serde_json::{Map, Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

const PREFIX: &str = "planned_maintenance_";

/// An error for the assistant, in plain English.
fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

/// What a call asks for, once it fits.
enum Call {
    Read(&'static Read),
    Edit(&'static Edit, &'static Act),
}

fn find(name: &str, args: &Value, outside: bool) -> Out<Call> {
    let name = name.strip_prefix(PREFIX).unwrap_or_default();
    if let Some(tool) = READS.iter().find(|t| t.name == name) {
        check(args, &object((tool.props)(), tool.need), "input")?;
        used(tool.name, args)?;
        return Ok(Call::Read(tool));
    }
    let tool = EDITS.iter().find(|t| t.name == name).ok_or_else(|| tell(format!("unknown tool: {PREFIX}{name}")))?;
    if outside && tool.acts.iter().any(|a| a.asks && args["action"] == a.name) {
        return Err(only_inside());
    }
    Ok(Call::Edit(tool, tool.act(args)?))
}

/// The action without the ending that asks for a card.
fn plain(act: &Act) -> &'static str {
    act.name.strip_suffix(WITH_CARD).unwrap_or(act.name)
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

fn n(v: &Value) -> i64 {
    v.as_i64().unwrap_or(0)
}

/// The fields a call gives, without what says which record and what to do with it.
fn fields(args: &Value) -> Value {
    without(args.clone(), &["action", "id", "rev"])
}

/// `{ id, rev, set }`. Without a `rev`, only the fields given are laid over what is there now.
fn edit(args: &Value) -> Value {
    let mut out = json!({ "set": fields(args) });
    if !args["id"].is_null() {
        out["id"] = args["id"].clone();
        if args["rev"].is_null() { out["force"] = json!(true) } else { out["rev"] = args["rev"].clone() }
    }
    out
}

/// The whole list of ranks or departments with one of them added, changed or gone: the screen saves them together.
fn listed(app: &App, key: &str, act: &str, args: &Value) -> Rpc {
    let mut rows = app.call("state", &json!({}))?[key].as_array().cloned().unwrap_or_default();
    let has_dept = |v: &Value| app.call("state", &json!({})).map(|s| s["depts"].as_array().into_iter().flatten().any(|d| d["id"] == *v));
    if !args["dept"].is_null() && !has_dept(&args["dept"])? {
        return Err(tell("There is no department with this `dept`. Read the settings again."));
    }
    if act == "add" {
        if let Some(id) = crate::store::usual(&app.db()?, &app.env(), key, &s(args, "name"))? {
            let name = rows.iter().find(|r| r["id"] == id).map(|r| s(r, "name")).unwrap_or_default();
            return Err(tell(format!("It is there already: id {id}, `{name}` in the language of the app. Nothing was done.")));
        }
        rows.push(fields(args));
    } else {
        let at = rows.iter().position(|r| r["id"] == args["id"]).ok_or_else(|| crate::rpc::user("error.gone"))?;
        if act == "delete" {
            rows.remove(at);
        } else if let Some((row, set)) = rows[at].as_object_mut().zip(fields(args).as_object()) {
            row.extend(set.clone());
        }
    }
    Ok(json!({ "rows": rows }))
}

fn plan(app: &App, tool: &str, act: &str, args: &Value) -> Out<Work> {
    let saved = |v: &Value| format!("Saved, id {}.", v["id"]);
    let id = || json!({ "id": args["id"] });
    let rest = || without(args.clone(), &["action"]);
    let gone = |method| Ok(work(method, json!({ "id": args["id"] }), |_| "Deleted.".into()));
    Ok(match (tool, act) {
        ("edit_vessel", "delete") => return gone("vessel.delete"),
        ("edit_vessel", _) => work("vessel.save", edit(args), saved),
        ("edit_part", "delete") => return gone("part.delete"),
        ("edit_part", "spread_marks") => work("part.flags", id(), |v| format!("{} parts changed.", v["n"])),
        ("edit_part", "copy") => work("copy.parts", rest(), |v| format!("{} parts and {} jobs added.", v["parts"], v["jobs"])),
        ("edit_part", "move") => {
            let mut to = rest();
            if args.get("parent").is_none() {
                to["parent"] = app.call("part.get", &id())?["parent"].take();
            }
            work("part.move", to, saved)
        }
        ("edit_part", act) => {
            let mut set = edit(args);
            if act == "add_shared" {
                set["set"]["vessel"] = Value::Null;
            }
            if act == "update" && app.call("part.get", &id())?["vessel"].is_null()
                && let Some(key) = NOT_SHARED.iter().find(|k| !args[**k].is_null())
            {
                return Err(tell(format!("`{key}` is not for a shared part. Give it to the part of a vessel.")));
            }
            work("part.save", set, saved)
        }
        ("edit_definition", "delete") => return gone("def.delete"),
        ("edit_definition", "add_sheet") => work("sheet.save", rest(), |v| format!("{} jobs and {} new parts added.", v["jobs"], v["parts"])),
        ("edit_definition", "apply") => {
            let def = app.call("def.get", &id())?;
            let on = def["apply"].as_array().ok_or_else(|| tell("This definition belongs to a part of one vessel. Only a shared one can be applied."))?;
            // The method takes every vessel the definition is to be on and removes it from the rest.
            let mut vessels = args["vessels"].as_array().cloned().unwrap_or_default();
            let named: Vec<Value> = vessels.iter().map(|v| v["vessel"].clone()).collect();
            vessels.extend(on.iter().filter(|v| v["applied"] == true && !named.contains(&v["vessel"])).map(|v| json!({ "vessel": v["vessel"] })));
            work("def.apply", json!({ "id": args["id"], "vessels": vessels }), |v| format!("{} jobs added, {} skipped for want of a running hours counter.", v["added"], v["skipped"]))
        }
        ("edit_definition", _) => work("def.save", edit(args), saved),
        ("edit_job", "delete") => return gone("job.delete"),
        ("edit_job", _) => work("job.save", edit(args), saved),
        ("edit_completion", "add") => work("complete", rest(), |v| {
            let rows = v["saved"].as_array().map_or(0, Vec::len);
            let waiting = v["saved"].as_array().into_iter().flatten().filter(|r| r["approval"] == "wait").count();
            format!("{rows} jobs recorded as done{}.", if waiting > 0 { format!(", {waiting} of them wait for approval") } else { String::new() })
        }),
        ("edit_completion", "approve") => work("completion.approve", rest(), |v| format!("{} finished jobs approved.", v["n"])),
        ("edit_completion", "send_back") => work("completion.back", rest(), |_| "The finished job was sent back and is due again.".into()),
        ("edit_completion", "undo") => work("completion.undo", id(), |v| format!("The record was taken back. Job {} is due as before.", v["job"])),
        ("edit_completion", _) => work("completion.edit", edit(args), saved),
        ("edit_move", "request") => work("move.ask", rest(), |v| {
            let rows = v["moved"].as_array().map_or(0, Vec::len);
            let waiting = v["moved"].as_array().into_iter().flatten().filter(|r| r["state"] == "wait").count();
            if waiting > 0 { format!("{waiting} new dates wait for approval.") } else { format!("{rows} jobs moved.") }
        }),
        ("edit_move", "set_other") if args["on"].is_null() == args["hours"].is_null() => return Err(tell("Give either `on` or `hours`")),
        ("edit_move", act) => {
            let mut to = rest();
            to["how"] = json!(match act {
                "approve" => "ok",
                "refuse" => "no",
                _ => "other",
            });
            work("move.decide", to, |v| if v["state"] == "no" { "The old date stays.".into() } else { "The new date counts.".into() })
        }
        ("edit_hours", "delete") => return gone("hours.delete"),
        ("edit_hours", _) => work("hours.save", rest(), |v| {
            let fast = v["fast"].as_array().filter(|f| !f.is_empty()).map(|f| format!(" More than 24 hours a day on parts {}; check them with the user.", json!(f))).unwrap_or_default();
            format!("{} readings saved.{fast}", v["saved"])
        }),
        ("edit_stay", "delete") => return gone("stay.delete"),
        ("edit_stay", _) => work("stay.save", edit(args), saved),
        ("edit_comment", "delete") => return gone("comment.delete"),
        ("edit_comment", _) => work("comment.add", rest(), saved),
        ("edit_file", _) => return gone("file.delete"),
        ("edit_rank", act) => work("ranks.save", listed(app, "ranks", act, args)?, |_| "The ranks were saved.".into()),
        ("edit_department", act) => work("depts.save", listed(app, "depts", act, args)?, |_| "The departments were saved.".into()),
        ("edit_settings", _) => {
            let set = fields(args);
            if set.as_object().is_none_or(Map::is_empty) {
                return Err(crate::rpc::user("error.nothing"));
            }
            work("settings.save", json!({ "set": set }), |_| "Settings saved.".into())
        }
        ("sample", "clear") => work("sample.clear", json!({}), |_| "The sample is gone.".into()),
        ("sample", _) => work("sample.load", json!({}), |v| if v["added"] == true || n(&v["added"]) > 0 { "Made-up vessels and jobs added.".into() } else { "The sample is there already.".into() }),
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
    let none = json!({});
    let args = if args.is_null() { &none } else { args };
    let (tool, act) = match find(name, args, outside)? {
        Call::Read(tool) => return read(app, tool.name, args),
        Call::Edit(tool, act) => (tool, act),
    };
    // Read before the lists of ranks and departments are, which are saved whole.
    let rev = app.call("rev", &json!({}))?["rev"].take();
    let mut todo = plan(app, tool.name, plain(act), args)?;
    let given = given.filter(|g| !g.is_null());
    let lang = given.and_then(Value::as_str).and_then(|g| g.split_once(':')).map_or("en", |g| g.0);
    let with_card = tool.acts.iter().find(|a| a.name.strip_suffix(WITH_CARD) == Some(act.name));
    if act.asks || with_card.is_some() {
        let card = cards::card(app, tool.name, plain(act), args, &todo, &Words::load(app, lang)?)?;
        match (act.asks, given) {
            (true, None) => return Err(tell("The user has to approve this on a card in the app. Nothing was done.")),
            (true, Some(given)) => {
                if card.is_none_or(|c| stamp(lang, &c) != *given) {
                    return Err(tell("What this is about changed after the user approved it, so nothing was done. Read it again, then call it again to show a new card."));
                }
            }
            (false, _) if card.is_none() => {}
            (false, _) if outside => return Err(only_inside()),
            (false, _) => {
                let asks = with_card.map_or(act.name, |a| a.name);
                return Err(tell(format!("The user has to approve this. Nothing was done. Call it again with the same input and `action`: `{asks}` to show the card.")));
            }
        }
    }
    // Only once the card is made again: it rests on the arguments.
    todo.args["_ai"] = json!(true);
    if act.asks || ["ranks.save", "depts.save"].contains(&todo.method) {
        todo.args["_rev"] = rev;
    }
    let out = refused(app.call(todo.method, &todo.args)?)?;
    Ok(json!({ "summary": (todo.said)(&out), "result": out }))
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    let args = meant(name.strip_prefix(PREFIX).unwrap_or_default(), args);
    run(app, name, &args, stamp, outside).map_err(|e| explain(app, e))
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let args = &meant(name.strip_prefix(PREFIX).unwrap_or_default(), args);
    let make = || {
        let Call::Edit(tool, act) = find(name, args, false)? else { return Err(tell("This tool needs no approval.")) };
        if !act.asks {
            return Err(tell("This action needs no approval."));
        }
        let todo = plan(app, tool.name, plain(act), args)?;
        let card = cards::card(app, tool.name, plain(act), args, &todo, &Words::load(app, lang)?)?;
        let card = card.ok_or_else(|| tell(format!("This needs no approval. Call it again with `action`: `{}`.", plain(act))))?;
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
            let (state, mut now) = (app.call("state", &json!({}))?, app.call("overview", &json!({}))?);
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
        "vessels" if has("id") => {
            let mut row = without(app.call("vessel.get", args)?, &["trend"]);
            row["photo"] = json!(!s(&row, "photo").is_empty());
            told(format!("Vessel {}: {}", row["id"], s(&row, "name")), row)
        }
        "vessels" => {
            let state = app.call("state", &json!({}))?;
            let rows: Vec<Value> = state["vessels"].as_array().into_iter().flatten().map(|v| without(v.clone(), &["photo", "trend"])).collect();
            told(format!("{} vessels.", rows.len()), json!({ "total": rows.len(), "rows": rows }))
        }
        "stays" => cut(all(app, "stay.list", &without(args.clone(), &["limit", "offset"]))?, args, "dockings and port calls"),
        "comments" => cut(all(app, "comments.list", &without(args.clone(), &["limit", "offset"]))?, args, "comments"),
        "reports" => {
            let what = s(args, "what");
            let method = match what.as_str() {
                "overdue" => "report.overdue",
                "critical" => "report.critical",
                _ => "report.conditions",
            };
            let mut out = app.call(method, args)?;
            let rows = out["rows"].as_array_mut().map(std::mem::take).unwrap_or_default();
            let mut page = cut(rows, args, if what == "overdue" { "jobs" } else { "parts" })?;
            page["result"]["totals"] = out["totals"].take();
            Ok(page)
        }
        "settings" => {
            let state = app.call("state", &json!({}))?;
            told("The settings, ranks and departments.", json!({ "settings": state["settings"], "ranks": state["ranks"], "depts": state["depts"] }))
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
            return Err(tell("`id` is missing: the job to save"));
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
