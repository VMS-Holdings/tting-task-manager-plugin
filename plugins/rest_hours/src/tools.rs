//! What an assistant can do here: the same data and actions as the screen. What cannot be taken back, or changes days nobody is
//! looking at, shows a card first. The card and the work are one plan, made again when it runs: when what it would touch is no
//! longer what the card showed, nothing happens.
use crate::app::{App, Env};
use crate::calc::{self, Issue, Rule, Spans};
use crate::export::{self, rank_name, span_text};
use crate::rpc::{Fault, Out, Rpc, USER_ERROR, s};
use crate::store::{self, Assignment, Book};
use crate::time::{self, CELLS, Day};
use crate::view::{self, ACTIVITIES, date_arg};
use crate::{edit, job, sample};
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};

const CREW: &str = "rest_hours_crew";
const NOW: &str = "rest_hours_now";
const DAYS: &str = "rest_hours_days";
const VIOLATIONS: &str = "rest_hours_violations";
const TRY: &str = "rest_hours_try";
const RECORD: &str = "rest_hours_record";
const EDIT: &str = "rest_hours_edit";

/// Days one call may change.
const MOST: usize = 200;
/// Days one call may read for each person.
const SPAN: i32 = 31;
/// Lines of a list in an answer.
const LINES: usize = 200;
const WEEKDAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

/// One action of `rest_hours_edit`.
struct Act {
    name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    /// A person approves it on a card.
    asks: bool,
}

const ACTS: [Act; 23] = [
    Act { name: "add_crew", does: "Adds a seafarer, with an assignment when `rank` and `start` are given.", needs: &["name"], may: &["dept", "rank", "start", "end", "watch", "may_vary", "note"], asks: false },
    Act { name: "update_crew", does: "Changes a name or department.", needs: &["crew_id"], may: &["name", "dept"], asks: false },
    Act { name: "add_assignment", does: "Adds a time on board. Two of one person cannot overlap.", needs: &["crew_id", "rank", "start"], may: &["end", "watch", "may_vary", "note"], asks: false },
    Act { name: "update_assignment", does: "Changes an assignment. Refused when days, notes or reasons would fall outside: use `shorten_assignment` then.", needs: &["assignment_id"], may: &["rank", "start", "end", "watch", "may_vary", "note"], asks: false },
    Act { name: "set_days", does: "Writes the work of up to 200 days: `mode` replace (default) or add. What runs past midnight is added to the next day. Can be undone.", needs: &["days"], may: &["mode"], asks: false },
    Act { name: "revert_days", does: "Puts days back to the schedule. Can be undone.", needs: &["crew_id", "dates"], may: &[], asks: false },
    Act { name: "clear_days", does: "Makes days all rest. Can be undone.", needs: &["crew_id", "dates"], may: &[], asks: false },
    Act { name: "undo", does: "Takes back one change of days by the `batch` its answer gave, unless a day changed since.", needs: &["batch"], may: &[], asks: false },
    Act { name: "start_work", does: "Begins the clock of a person who starts working now.", needs: &["crew_id"], may: &[], asks: false },
    Act { name: "stop_work", does: "Ends the work of now and writes it down. `at` when it ended earlier.", needs: &["crew_id"], may: &["at"], asks: false },
    Act { name: "set_note", does: "Writes the note of a day. Empty text removes it.", needs: &["crew_id", "date", "text"], may: &[], asks: false },
    Act { name: "set_cause", does: "Writes why a day broke a rule and what was done about it.", needs: &["crew_id", "date", "activity", "measure"], may: &["remark"], asks: false },
    Act { name: "set_ship", does: "Writes what the records say about the ship. What is left out stays.", needs: &[], may: &["name", "imo", "flag"], asks: false },
    Act { name: "save_rule", does: "Makes a new rule of the user's own.", needs: &["rule"], may: &[], asks: false },
    Act { name: "load_sample", does: "Adds a made-up crew of seven to look around.", needs: &[], may: &[], asks: false },
    Act { name: "set_schedule", does: "Changes the weekly schedule from a day on (default today). Weekdays left out stay. Refused when it breaks a rule. Days written by hand stay.", needs: &["crew_id", "week"], may: &["from", "watch", "may_vary"], asks: true },
    Act { name: "change_rule", does: "Changes numbers of a rule of the user's own, or the switches `opa`, `ex_day`, `ex_week` of any. All days under it are checked anew.", needs: &["rule_id", "rule"], may: &[], asks: true },
    Act { name: "apply_rule", does: "Gives the ship, or one `rank`, another rule from a day on (default today). A rank without `rule_id` goes back to the ship's rule.", needs: &[], may: &["rule_id", "rank", "from"], asks: true },
    Act { name: "shorten_assignment", does: "Changes the dates of an assignment and removes what was written on the days it loses, for good.", needs: &["assignment_id"], may: &["start", "end"], asks: true },
    Act { name: "delete_assignment", does: "Removes an assignment and all that was written on its days, for good.", needs: &["assignment_id"], may: &[], asks: true },
    Act { name: "delete_crew", does: "Removes a seafarer and all records, for good.", needs: &["crew_id"], may: &[], asks: true },
    Act { name: "delete_rule", does: "Removes a rule of the user's own that nothing uses.", needs: &["rule_id"], may: &[], asks: true },
    Act { name: "clear_sample", does: "Removes the made-up crew and all that was written for it.", needs: &[], may: &[], asks: true },
];

/// An error for the assistant, in plain English.
fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

/// `error.off` means nothing to an assistant.
fn plain(app: &App, e: Fault) -> Fault {
    let Some(rest) = e.1.strip_prefix("error.") else { return e };
    let (key, more) = rest.split_once(' ').unwrap_or((rest, ""));
    let text = match key {
        "changed" => "It changed elsewhere in the meantime. Read it again.",
        "gone" => "There is no seafarer with this `crew_id`. Find ids with rest_hours_crew.",
        "off" => "The day is outside the assignments of this person.",
        "far" => "Days can be written up to one month from today.",
        "spill_off" => "The work runs past midnight into a day that is outside the assignment.",
        "undo_changed" => "There is no such batch, or one of its days changed after it. Nothing was undone.",
        "clock_time" => "`at` must lie between the start of the work and now.",
        "clock_none" => "This person is not working now.",
        "range" => "`from` must not be after `to`, and at most one year apart.",
        "name" => "A name of 1 to 100 letters is needed.",
        "rank" => "A rank of 1 to 50 letters is needed.",
        "dates" => "Check the dates: from 1990-01-01 to a year from today, the end not before the start, a schedule or rule not before today.",
        "overlap" => "It overlaps another assignment of this person.",
        "imo" => "An IMO number has 7 digits.",
        "rule_number" => "Check the numbers of the rule: quarter hours, less than a day for `continuous` and `day`, less than a week for `week`.",
        "rule_fixed" => "The numbers and names of the built-in rules cannot be changed, and they cannot be removed.",
        "rule_used" => "The rule is in use and cannot be removed.",
        "cause" => "This `measure` does not go with this `activity`.",
        "schedule_bad" => "The schedule breaks a rule.",
        "job_time" => "A job needs a date and one time span.",
        "job_people" => "`people` must be 1 to 50.",
        "storage" => "It could not be saved on this computer.",
        _ => return tell(app.env().texts.t("en", &format!("error.{key}"), &[])),
    };
    tell(if more.is_empty() { text.to_string() } else { format!("{text} ({more})") })
}

// ---------- the list ----------

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

fn date(about: &str) -> Value {
    json!({ "type": "string", "pattern": "^\\d{4}-\\d{2}-\\d{2}$", "description": about })
}

fn hours(about: &str) -> Value {
    json!({ "type": "array", "items": { "type": "string", "pattern": "^\\d{2}:\\d{2}-\\d{2}:\\d{2}$" }, "description": about })
}

fn ids(about: &str) -> Value {
    json!({ "type": "array", "items": { "type": "integer" }, "description": about })
}

const WORK: &str = "Work as [\"08:00-12:00\", \"22:00-02:00\"], in quarter hours. An end not after its start is on the next day. Empty: all rest.";

fn rule_props() -> Value {
    let limit = |about: &str| json!({ "type": ["number", "null"], "description": about });
    let on = |about: &str| json!({ "type": "boolean", "description": about });
    json!({ "type": "object", "additionalProperties": false, "description": "Hours in steps of 0.25. null: no such limit.", "properties": {
        "name": { "type": "string" }, "about": { "type": "string" }, "basis": { "type": "string", "enum": ["rest", "work"], "description": "Whether `day` and `week` are the least rest or the most work." },
        "continuous": limit("Least unbroken rest in any 24 hours."), "day": limit("In any 24 hours."), "week": limit("In any 7 days."),
        "opa": on("Also check OPA 90: at most 15 hours of work in 24 and 36 in 72."), "ex_day": on("Allow the daily exception. Only for STCW."), "ex_week": on("Allow the weekly exception. Only for STCW.") } })
}

fn edit_props() -> Value {
    let text = |about: &str| json!({ "type": "string", "description": about });
    let activity: Vec<&str> = ACTIVITIES.iter().map(|a| a.0).collect();
    let measures: Vec<String> = ACTIVITIES.iter().map(|(id, _)| format!("{id}: {}", view::actions(id).join(" "))).collect();
    let week: Map<String, Value> = WEEKDAYS.iter().map(|d| (d.to_string(), hours("Work of this weekday."))).collect();
    json!({
        "crew_id": { "type": "integer", "description": "From rest_hours_crew." }, "assignment_id": { "type": "integer", "description": "From rest_hours_crew with `id`." }, "rule_id": { "type": ["integer", "null"], "description": "From rest_hours_crew." },
        "name": text("Of the seafarer, or of the ship."), "dept": { "type": "string", "enum": ["deck", "engine", "catering", "other"] }, "rank": text("An id such as #chief_officer, listed by rest_hours_crew, or any other rank as text."),
        "start": date("First day on board."), "end": { "type": ["string", "null"], "description": "Last day on board, YYYY-MM-DD. null: open." }, "watch": { "type": "boolean", "description": "Keeps a watch." }, "may_vary": { "type": "boolean", "description": "Hours may vary." }, "note": text("On the assignment."),
        "days": { "type": "array", "minItems": 1, "maxItems": MOST, "items": schema(json!({ "crew_id": { "type": "integer" }, "date": date("The day the work begins."), "work": hours(WORK) }), &["crew_id", "date", "work"]) },
        "mode": { "type": "string", "enum": ["replace", "add"] }, "dates": { "type": "array", "minItems": 1, "maxItems": MOST, "items": date("") }, "batch": text("From the answer to a change of days."), "at": text("YYYY-MM-DD HH:MM"),
        "date": date(""), "text": text("At most 200 letters."), "activity": { "type": "string", "enum": activity }, "measure": text(&format!("What was done. By activity: {}.", measures.join("; "))), "remark": text("At most 200 letters."),
        "imo": text("7 digits."), "flag": text("Flag state."), "rule": rule_props(), "week": { "type": "object", "additionalProperties": false, "properties": week }, "from": date("Default today."),
    })
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let acts: Vec<&Act> = ACTS.iter().filter(|a| !outside || !a.asks).collect();
    let names = |l: &[&str]| l.iter().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(", ");
    let line = |a: &&Act| {
        let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs {}.", names(a.needs)) };
        let may = if a.may.is_empty() { String::new() } else { format!(" May have {}.", names(a.may)) };
        format!("- `{}`: {}{needs}{may}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
    };
    let all = edit_props();
    let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
    for k in acts.iter().flat_map(|a| a.needs.iter().chain(a.may)) {
        props.insert(k.to_string(), all[*k].clone());
    }
    let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
    let about = "Changes records of work and rest. Changing days answers with the violations there are afterwards and a `batch` for `undo`.";
    let mut edit = json!({ "name": EDIT, "description": format!("{about}\n{}", acts.iter().map(line).collect::<Vec<_>>().join("\n")),
        "inputSchema": schema(Value::Object(props), &["action"]), "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() } });
    if !asking.is_empty() {
        edit["ask"] = json!(asking);
    }
    let tool = |name: &str, about: &str, props: Value, need: &[&str], reads: bool| json!({ "name": name, "description": about, "inputSchema": schema(props, need), "annotations": { "readOnlyHint": reads } });
    let ranks = json!({ "type": "array", "items": { "type": "string" }, "description": "Ranks as rest_hours_crew gives them. Default all." });
    let job = schema(json!({ "date": date(""), "time": { "type": "string", "description": "20:00-22:00" }, "people": { "type": "integer", "minimum": 1, "maximum": 50 }, "dept": { "type": "string", "enum": ["deck", "engine", "catering", "other"] }, "crew": ids("People the user named for the job. They go first, and nobody takes the place of one who cannot.") }), &["date", "time"]);
    let change = schema(json!({ "crew_id": { "type": "integer" }, "date": date(""), "work": hours(WORK) }), &["crew_id", "date", "work"]);
    vec![
        tool(CREW, "Seafarers with rank, time on board and rule, the ship, and the rules for hours of rest. Find people by name or rank with `query`. With `id`: the assignments, the weekly schedule and the counts of records of one person.", json!({ "query": { "type": "string" }, "id": { "type": "integer" } }), &[], true),
        tool(NOW, "Everybody on board now: working or resting, breaking a rule or not, until when each may work or has to rest, and the hours of work and rest in the last 24 hours and 7 days.", json!({}), &[], true),
        tool(DAYS, "Work, rest, notes and violations by day, for up to 15 people and 31 days.", json!({ "crew": ids("1 to 15 ids."), "from": date(""), "to": date("Default `from`.") }), &["crew", "from"], true),
        tool(VIOLATIONS, "Violations of a period of up to a year: counts for each person, each day with what was broken and its reason, and the days whose reason is missing.", json!({ "from": date(""), "to": date(""), "crew": ids("Default everybody."), "ranks": ranks }), &["from", "to"], true),
        tool(TRY, "Tries without saving. `days`: which violations other hours would bring in the seven days after. `job`: who can do a job without breaking a rule, the least worked first, and why the others cannot. With both, the job is planned on top of the changed days.",
            json!({ "days": { "type": "array", "maxItems": 60, "items": change }, "job": job }), &[], true),
        tool(RECORD, "Makes a file for the user: `month` is the monthly record of one person (html to print, or csv), `violations` a csv list of a period, with `text` as an explanation at its end.",
            json!({ "kind": { "type": "string", "enum": ["month", "violations"] }, "crew_id": { "type": "integer" }, "month": { "type": "string", "description": "YYYY-MM" }, "format": { "type": "string", "enum": ["html", "csv"] }, "from": date(""), "to": date(""), "crew": ids("Default everybody."), "text": { "type": "string" } }), &["kind"], false),
        edit,
    ]
}

// ---------- in and out ----------

fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

fn int(args: &Value, k: &str) -> Out<i64> {
    args[k].as_i64().ok_or_else(|| tell(format!("`{k}` is needed")))
}

fn day(args: &Value, k: &str) -> Out<Day> {
    date_arg(&args[k]).ok_or_else(|| tell(format!("`{k}` must be a date like 2026-01-31")))
}

fn minute(t: &str) -> Option<i32> {
    let (h, m) = t.trim().split_once(':')?;
    let (h, m): (i32, i32) = (h.parse().ok()?, m.parse().ok()?);
    ((0..24).contains(&h) && (0..60).contains(&m) || (h, m) == (24, 0)).then_some(h * 60 + m)
}

/// `22:00-02:00` → 88 to 104. The start goes down to a quarter hour and the end up.
fn span(text: &str) -> Option<(i32, i32)> {
    let (from, to) = text.split_once('-')?;
    let (from, to) = (minute(from)?, minute(to)?);
    let (a, b) = (from / 15, (to + 14) / 15);
    match (from == to, from == 1440) {
        (true, _) | (_, true) => None,
        _ => Some((a, if to < from { b + CELLS } else { b })),
    }
}

fn work(v: &Value) -> Out<Spans> {
    let list = v.as_array().ok_or_else(|| tell("`work` must be a list like [\"08:00-12:00\"]"))?;
    let spans = list.iter().map(|t| t.as_str().and_then(span).ok_or_else(|| tell(format!("{t} is not a time span like \"08:00-12:00\"")))).collect::<Out<Spans>>()?;
    Ok(calc::join(&spans))
}

fn texts(spans: &[(i32, i32)]) -> Vec<String> {
    spans.iter().map(|x| span_text(*x)).collect()
}

fn length(q: i32) -> f64 {
    q as f64 / 4.0
}

fn rule_name(env: &Env, r: &Rule, lang: &str) -> String {
    r.key.as_ref().map_or(r.name.clone(), |k| env.texts.t(lang, &format!("rule.name.{k}"), &[]))
}

fn rule_out(env: &Env, r: &Rule) -> Value {
    json!({ "id": r.id, "name": rule_name(env, r, &env.lang), "built_in": r.key.is_some(), "basis": if r.rest { "rest" } else { "work" }, "continuous": r.cont.map(length), "day": r.day.map(length), "week": r.week.map(length), "opa": r.opa, "ex_day": r.ex_day, "ex_week": r.ex_week })
}

fn issue_out(env: &Env, i: &Issue) -> Value {
    json!({ "time": span_text((i.from, i.to)), "what": view::issue_text(&env.texts, &env.lang, i), "hours": length(i.worst), "limit": length(i.limit), "allowed_exception": i.amber })
}

fn who_out(env: &Env, b: &Book, d: Day) -> Value {
    let rank = b.on(d).or_else(|| b.main()).map_or("", |a| &a.rank);
    json!({ "crew_id": b.crew.id, "name": b.crew.name, "rank": rank, "rank_name": rank_name(&env.texts, &env.lang, rank) })
}

fn day_out(env: &Env, b: &Book, d: Day) -> Value {
    let Some(_) = b.on(d) else { return json!({ "date": time::text(d), "off_board": true }) };
    let (spans, check) = (b.spans(d), b.check(d));
    let n = calc::sum(&spans);
    let mut out = json!({ "date": time::text(d), "work": texts(&spans), "work_hours": length(n), "rest_hours": length(CELLS - n), "written_by_hand": b.written(d).is_some() });
    if !b.note(d).is_empty() {
        out["note"] = json!(b.note(d));
    }
    if !check.issues.is_empty() {
        out["violations"] = json!(check.issues.iter().map(|i| issue_out(env, i)).collect::<Vec<_>>());
    }
    if !check.red.is_empty() {
        out["reason"] = b.cause(d).map_or(Value::Null, |c| json!({ "activity": c.activity, "measure": c.action, "remark": c.remark }));
        out["reason_missing"] = json!(b.missing(d, b.now.day));
    }
    out
}

/// Days that break a rule, the first of them in full.
fn bad_days<'a>(env: &Env, books: impl Iterator<Item = &'a Book>, from: Day, to: Day) -> (usize, Vec<Value>) {
    let mut out = vec![];
    for b in books {
        for d in (from..=to).filter(|d| !b.check(*d).red.is_empty()) {
            out.push(json!({ "crew_id": b.crew.id, "name": b.crew.name, "date": time::text(d), "violations": b.check(d).issues.iter().filter(|i| !i.amber).map(|i| issue_out(env, i)).collect::<Vec<_>>() }));
        }
    }
    let n = out.len();
    out.truncate(LINES);
    (n, out)
}

/// What a change of days answers: how the days are now.
fn after(c: &Connection, env: &Env, said: String, batch: &Value, touched: &BTreeSet<(i64, Day)>) -> Rpc {
    let (first, last) = (touched.iter().map(|x| x.1).min().unwrap_or(0), touched.iter().map(|x| x.1).max().unwrap_or(0));
    let people: BTreeSet<i64> = touched.iter().map(|x| x.0).collect();
    let books = people.iter().map(|id| store::book(c, *id)).collect::<Out<Vec<_>>>()?;
    let (n, bad) = bad_days(env, books.iter(), first, last + 7);
    done(format!("{said} {n} days break a rule between {} and {}.", time::text(first), time::text(last + 7)), json!({ "batch": batch, "bad_days": n, "violations": bad }))
}

// ---------- reading ----------

fn crew(app: &App, c: &Connection, args: &Value) -> Rpc {
    let (env, books, rules) = (app.env(), store::books(c)?, store::rules(c)?);
    let today = app.now().day;
    let about = |b: &Book| {
        let mut out = who_out(&env, b, today);
        let a = b.main();
        out["dept"] = json!(b.crew.dept);
        out["on_board"] = json!(b.on(today).is_some());
        out["start"] = json!(a.map(|a| time::text(a.start)));
        out["end"] = json!(a.and_then(|a| a.end).map(time::text));
        out["rule_id"] = json!(b.rule(today).id);
        out["made_up"] = json!(b.crew.sample);
        out
    };
    if let Some(id) = args["id"].as_i64() {
        let b = books.iter().find(|b| b.crew.id == id).ok_or(Fault(USER_ERROR, "error.gone".into()))?;
        let known = view::crew(c, &json!({ "id": id }))?;
        let schedule = view::schedule(c, &json!({ "crew_id": id }))?;
        let week = |s: &Value| {
            let days: Map<String, Value> = WEEKDAYS.iter().enumerate().map(|(i, d)| (d.to_string(), json!(texts(&store::spans_of(&s["week"][i]))))).collect();
            json!({ "from": s["from"], "to": s["to"], "week": days })
        };
        let mut out = about(b);
        out["assignments"] = known["assignments"].clone();
        out["schedule"] = if schedule["current"].is_null() { Value::Null } else { week(&schedule["current"]) };
        out["next_schedules"] = json!(schedule["next"].as_array().into_iter().flatten().map(week).collect::<Vec<_>>());
        out["rule"] = rule_out(&env, b.rule(today));
        out["records"] = known["records"].clone();
        return done(format!("{} ({}).", b.crew.name, out["rank_name"].as_str().unwrap_or_default()), out);
    }
    let query = s(args, "query");
    let names = crate::reader::names::Names::new(&books, &env.texts);
    let found = names.find(&query, today);
    let low = query.to_lowercase();
    let fits = |b: &&Book| query.is_empty() || found.contains(&b.crew.id) || b.crew.name.to_lowercase().contains(&low);
    let list: Vec<Value> = books.iter().filter(fits).map(about).collect();
    let known = view::rules(c)?;
    let ranks: Vec<Value> = known["ranks"].as_array().cloned().unwrap_or_default();
    let all: Vec<String> = view::RANKS.iter().map(|(id, _)| format!("#{id}")).collect();
    done(
        format!("{} seafarers.", list.len()),
        json!({ "today": time::text(today), "count": list.len(), "crew": &list[..list.len().min(LINES)], "ship": { "name": known["ship"]["name"], "imo": known["ship"]["imo"], "flag": known["ship"]["flag"] },
            "rules": rules.list.iter().map(|r| rule_out(&env, r)).collect::<Vec<_>>(), "ship_rule": known["use"], "ranks_with_own_rule": ranks, "rank_ids": all }),
    )
}

fn now(app: &App, c: &Connection) -> Rpc {
    let (env, v) = (app.env(), view::now(c)?);
    let point = |p: &Value| if p.is_null() { Value::Null } else { json!(format!("{} {}", p["date"].as_str().unwrap_or_default(), time::clock(p["cell"].as_i64().unwrap_or(0) as i32))) };
    let mut rows = vec![];
    for r in v["rows"].as_array().into_iter().flatten() {
        let sums = view::recent(c, r)?;
        let of = |k: &str, w: &str| sums[k][w].as_i64().map(|q| length(q as i32));
        rows.push(json!({
            "crew_id": r["crew_id"], "name": r["name"], "rank_name": rank_name(&env.texts, &env.lang, r["rank"].as_str().unwrap_or_default()), "working": r["state"] == "work", "breaks_rule": r["status"] != "ok",
            "may_work_until": point(&r["work_until"]), "must_rest_until": point(&r["rest_until"]), "clock_running": !r["clock"].is_null(),
            "last_24_hours": { "work": of("day", "work"), "rest": of("day", "rest") }, "last_7_days": { "work": of("week", "work"), "rest": of("week", "rest") },
        }));
    }
    let n = &v["counts"];
    let bad = n["bad_work"].as_i64().unwrap_or(0) + n["bad_rest"].as_i64().unwrap_or(0);
    let time = format!("{} {:02}:{:02}", time::text(app.now().day), app.now().minute / 60, app.now().minute % 60);
    done(format!("At {time}: {} within the rules, {bad} not.", n["ok"]), json!({ "now": time, "crew": rows, "next_violation": point(&v["next_bad"]), "note": "No time in `may_work_until` means no limit is reached within 7 days." }))
}

fn days(app: &App, c: &Connection, args: &Value) -> Rpc {
    let env = app.env();
    let (from, people) = (day(args, "from")?, store::ids(&args["crew"]));
    let to = if args["to"].is_null() { from } else { day(args, "to")? };
    if people.is_empty() || people.len() > view::TOGETHER {
        return Err(tell("`crew` must hold 1 to 15 ids"));
    }
    if !(0..SPAN).contains(&(to - from)) {
        return Err(tell("`from` to `to` can be at most 31 days"));
    }
    let mut out = vec![];
    for id in &people {
        let b = store::book(c, *id)?;
        let mut one = who_out(&env, &b, from);
        one["days"] = json!((from..=to).map(|d| day_out(&env, &b, d)).collect::<Vec<_>>());
        out.push(one);
    }
    done(format!("{} people, {} to {}.", people.len(), time::text(from), time::text(to)), json!({ "crew": out }))
}

fn violations(app: &App, c: &Connection, args: &Value) -> Rpc {
    let (env, v) = (app.env(), view::violations(app, c, args)?);
    let books = store::books(c)?;
    let rank = |r: &Value| rank_name(&env.texts, &env.lang, r["rank"].as_str().unwrap_or_default());
    let people: Vec<Value> = v["summary"].as_array().into_iter().flatten().map(|r| json!({ "crew_id": r["crew_id"], "name": r["name"], "rank_name": rank(r), "days_on_board": r["on"], "bad_days": r["bad"], "hours_in_violation": length(r["red_q"].as_i64().unwrap_or(0) as i32), "reasons_missing": r["missing"] })).collect();
    let detail: Vec<Value> = v["detail"].as_array().into_iter().flatten().filter_map(|r| {
        let b = books.iter().find(|b| r["crew_id"] == b.crew.id)?;
        let mut one = day_out(&env, b, date_arg(&r["day"]["date"])?);
        one["crew_id"] = r["crew_id"].clone();
        one["name"] = r["name"].clone();
        one["ahead"] = r["future"].clone();
        Some(one)
    }).collect();
    let said = format!("{} of {} people broke a rule on {} days. {} reasons are missing.", v["bad_people"], v["people"], v["bad_days"], v["missing"]);
    let more = json!({ "days": v["more_missing"]["n"], "from": v["more_missing"]["from"] });
    done(said, json!({ "people": people, "days": &detail[..detail.len().min(LINES)], "days_in_all": detail.len(), "bad_days": v["bad_days"], "reasons_missing": v["missing"], "reasons_missing_outside_the_period": more }))
}

fn attempt(app: &App, c: &Connection, args: &Value) -> Rpc {
    let env = app.env();
    let asked = args["days"].as_array().map_or(&[][..], Vec::as_slice);
    if asked.is_empty() && args["job"].is_null() {
        return Err(tell("Give `days`, a `job`, or both"));
    }
    let mut drafts = vec![];
    for x in asked {
        let (id, d) = (int(x, "crew_id")?, day(x, "date")?);
        if store::book(c, id)?.on(d).is_none() {
            return Err(Fault(USER_ERROR, format!("error.off {}", time::text(d))));
        }
        drafts.push(json!({ "crew_id": id, "date": time::text(d), "spans": work(&x["work"])? }));
    }
    let drafts = json!(drafts);
    let mut out = json!({ "saved": false });
    let mut said = String::from("Nothing was saved.");
    if !asked.is_empty() {
        let before = store::books(c)?;
        let mut books = before.clone();
        store::put_drafts(&mut books, &drafts);
        let mut people = vec![];
        for (b, old) in books.iter().zip(&before) {
            let (Some(first), Some(last)) = (b.drafts().min(), b.drafts().max()) else { continue };
            let new = edit::new_bad(old, b, first, last + 7);
            let mut one = who_out(&env, b, first);
            one["new_bad_days"] = json!(new);
            one["violations"] = json!(bad_days(&env, [b].into_iter(), first, last + 7).1);
            one["days"] = json!(b.drafts().map(|d| day_out(&env, b, d)).collect::<Vec<_>>());
            said += &format!(" {}: {new} new days in violation.", b.crew.name);
            people.push(one);
        }
        out["crew"] = json!(people);
    }
    if !args["job"].is_null() {
        let j = &args["job"];
        let (from, to) = j["time"].as_str().and_then(span).ok_or_else(|| tell("`time` must be like 20:00-22:00"))?;
        let v = job::find(app, &json!({ "date": time::text(day(j, "date")?), "from": from, "to": to, "n": j["people"], "dept": j["dept"], "crew": j["crew"], "drafts": drafts }))?;
        let options: Vec<Value> = v["options"].as_array().into_iter().flatten().map(|o| {
            let at = &o["at"];
            let when = (!at.is_null()).then(|| format!("{} {}", at["date"].as_str().unwrap_or_default(), span_text((at["from"].as_i64().unwrap_or(0) as i32, at["to"].as_i64().unwrap_or(0) as i32))));
            json!({ "crew_id": o["crew_id"], "name": o["name"], "rank_name": rank_name(&env.texts, &env.lang, o["rank"].as_str().unwrap_or_default()), "can": o["ok"], "why_not": match o["why"].as_str() { Some("busy") => Some("works then already"), Some("off") => Some("not on board"), Some(_) => Some("would break a rule"), None => None },
                "violation": when, "work_hours_in_7_days": length(o["week"].as_i64().unwrap_or(0) as i32) })
        }).collect();
        said += &format!(" {} can be picked for the job{}.", v["picked"].as_array().map_or(0, Vec::len), if v["short"] == true { ", fewer than needed" } else { "" });
        out["job"] = json!({ "picked": v["picked"], "too_few": v["short"], "people": options });
    }
    done(said, out)
}

fn record(app: &App, args: &Value, outside: bool) -> Rpc {
    let made = match args["kind"].as_str() {
        Some("month") => {
            store::book(&app.db()?, int(args, "crew_id")?)?;
            if !args["month"].is_null() && args["month"].as_str().and_then(time::parse_month).is_none() {
                return Err(tell("`month` must be like 2026-01"));
            }
            export::record(app, &json!({ "crew_id": args["crew_id"], "month": args["month"], "kind": args["format"].as_str().unwrap_or("html") }))?
        }
        Some("violations") => export::violations(app, args)?,
        _ => return Err(tell("`kind` must be month or violations")),
    };
    let names: Vec<&str> = made["names"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let mut result = json!({ "names": names });
    if outside {
        // Nobody puts the file into the downloads there.
        let root = export::folder(app);
        result["saved_files"] = json!(made["files"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|f| root.join(f).display().to_string()).collect::<Vec<_>>());
    }
    Ok(json!({ "summary": format!("Made {}.", names.join(", ")), "result": result, "files": made["files"] }))
}

// ---------- changing ----------

type Work<'a> = Box<dyn FnOnce(&Connection) -> Rpc + 'a>;

struct Plan<'a> {
    title: String,
    rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    stamp: String,
    work: Work<'a>,
}

impl<'a> Plan<'a> {
    /// Without a card.
    fn just(work: impl FnOnce(&Connection) -> Rpc + 'a) -> Self {
        Plan { title: String::new(), rows: vec![], stamp: String::new(), work: Box::new(work) }
    }
}

fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

fn assignment(c: &Connection, args: &Value) -> Out<(Book, Assignment)> {
    let id = int(args, "assignment_id")?;
    let found = store::books(c)?.into_iter().find_map(|b| b.assignments.iter().find(|a| a.id == id).cloned().map(|a| (b, a)));
    found.ok_or_else(|| tell(format!("There is no assignment {id}. Read them with {CREW} and `id`.")))
}

/// The assignment as the arguments change it.
fn changed(a: &Assignment, args: &Value) -> Value {
    let mut out = a.json();
    for k in ["rank", "start", "end", "watch", "may_vary", "note"] {
        if let Some(v) = args.get(k) {
            out[k] = v.clone();
        }
    }
    out
}

/// What a person wrote on the days that an assignment loses: days, notes, and a mark of all of it.
struct Lost {
    days: usize,
    notes: usize,
    mark: String,
}

fn lost(b: &Book, a: &Assignment, next: Option<(Day, Option<Day>)>) -> Lost {
    let out = |d: &Day| a.holds(*d) && next.is_none_or(|(from, to)| *d < from || to.is_some_and(|t| *d > t));
    let days: Vec<_> = b.days.iter().filter(|(d, w)| out(d) && w.spans.is_some()).collect();
    let notes: Vec<_> = b.notes.iter().filter(|(d, _)| out(d)).collect();
    let causes: Vec<_> = b.causes.iter().filter(|(d, _)| out(d)).collect();
    Lost { days: days.len(), notes: notes.len(), mark: stamp(&(a, &days, &notes, &causes)) }
}

/// Limits in hours, as an assistant writes them, over the rule as it is.
fn rule_in(v: &Value, old: Option<&Rule>) -> Out<Value> {
    let mut out = old.map_or(json!({ "basis": "rest" }), view::rule_json);
    for (k, to) in [("continuous", "cont"), ("day", "day"), ("week", "week")] {
        match v.get(k) {
            None => {}
            Some(Value::Null) => out[to] = Value::Null,
            Some(n) => {
                let q = n.as_f64().unwrap_or(-1.0) * 4.0;
                if q.fract() != 0.0 || !(1.0..=672.0).contains(&q) {
                    return Err(tell(format!("`{k}` must be hours in steps of 0.25")));
                }
                out[to] = json!(q as i64);
            }
        }
    }
    for k in ["name", "about", "basis", "opa", "ex_day", "ex_week"] {
        if let Some(x) = v.get(k) {
            out[k] = x.clone();
        }
    }
    Ok(out)
}

/// What an action would do now. The card is in `lang`, the language the person reads.
fn plan<'a>(app: &'a App, c: &Connection, args: &'a Value, env: &'a Env, lang: &str) -> Out<(&'static Act, Plan<'a>)> {
    let name = args["action"].as_str().unwrap_or_default();
    let act = ACTS.iter().find(|a| a.name == name).ok_or_else(|| tell(format!("`action` must be one of: {}", ACTS.map(|a| a.name).join(", "))))?;
    if let Some(k) = act.needs.iter().find(|k| args[**k].is_null()) {
        return Err(tell(format!("`{name}` needs `{k}`")));
    }
    let say = |key: &str, vars: &[(&str, String)]| env.texts.t(lang, &format!("card.{key}"), vars);
    let row = |key: &str, value: String| (say(key, &[]), value);
    let n_days = |n: usize| say("days", &[("n", n.to_string())]);
    let person = |b: &Book| format!("{} ({})", b.crew.name, b.main().map_or(String::new(), |a| rank_name(&env.texts, lang, &a.rank)));
    let today = app.now().day;
    let change = |v: &Value| say("change", &[("before", v["before"].to_string()), ("after", v["after"].to_string())]);
    let plan = match act.name {
        "add_crew" => Plan::just(move |c| {
            let mut a = json!({ "name": args["name"], "dept": args["dept"] });
            if !args["rank"].is_null() {
                let mut one = json!({ "start": time::text(today) });
                for k in ["rank", "start", "end", "watch", "may_vary", "note"] {
                    if let Some(v) = args.get(k) {
                        one[k] = v.clone();
                    }
                }
                a["assignment"] = one;
            }
            let out = edit::crew_save(app, c, &a)?;
            let twin = if out["same_name"] == true { " Somebody else has the same name." } else { "" };
            done(format!("Added {}.{twin}", s(args, "name")), json!({ "crew_id": out["id"], "same_name": out["same_name"] }))
        }),
        "update_crew" => Plan::just(move |c| {
            let b = store::book(c, view::crew_id(args))?;
            let of = |k: &str, old: &str| args[k].as_str().unwrap_or(old).to_string();
            let out = edit::crew_save(app, c, &json!({ "id": b.crew.id, "name": of("name", &b.crew.name), "dept": of("dept", &b.crew.dept) }))?;
            done("Changed.", json!({ "crew_id": out["id"], "same_name": out["same_name"] }))
        }),
        "add_assignment" => Plan::just(move |c| {
            let mut a = args.clone();
            a.as_object_mut().map(|a| a.remove("id"));
            let out = edit::assignment_save(app, c, &a)?;
            done("Assignment added. It has no schedule yet.", json!({ "assignment_id": out["id"] }))
        }),
        "update_assignment" => {
            let (_, a) = assignment(c, args)?;
            Plan::just(move |c| {
                let out = edit::assignment_save(app, c, &changed(&a, args))?;
                if !out["lost"].is_null() {
                    return Err(tell(format!("This would remove what was written on days outside the new dates ({}). Nothing was changed. Use `shorten_assignment`, which the user approves on a card.", out["lost"])));
                }
                done("Assignment changed.", json!({ "assignment_id": out["id"] }))
            })
        }
        "set_days" => Plan::just(move |c| {
            let list = args["days"].as_array().map_or(&[][..], Vec::as_slice);
            if list.is_empty() || list.len() > MOST {
                return Err(tell(format!("`days` must hold 1 to {MOST} days")));
            }
            let mut days: BTreeMap<(i64, Day), Spans> = BTreeMap::new();
            for x in list {
                let (id, d, spans) = (int(x, "crew_id")?, day(x, "date")?, work(&x["work"])?);
                // A day given twice has the work of both.
                let had = match days.remove(&(id, d)) {
                    Some(had) => had,
                    None if args["mode"] == "add" => store::book(c, id)?.kept_spans(d),
                    None => vec![],
                };
                days.insert((id, d), calc::add(&had, &spans));
            }
            let mut touched: BTreeSet<(i64, Day)> = days.keys().copied().collect();
            let items: Vec<edit::Item> = days.into_iter().map(|((crew_id, day), spans)| edit::Item { crew_id, day, spans, rev: None }).collect();
            let out = edit::save_days(c, &items, false, today)?;
            touched.extend(out.revs.iter().map(|r| (r.0, r.1)));
            after(c, env, format!("{} days written, {} newly in violation.", out.n, out.new_bad), &json!(out.batch), &touched)
        }),
        "revert_days" | "clear_days" => Plan::just(move |c| {
            let list = args["dates"].as_array().map_or(&[][..], Vec::as_slice);
            let dates: Vec<Day> = list.iter().filter_map(date_arg).collect();
            if dates.is_empty() || list.len() > MOST || dates.len() != list.len() {
                return Err(tell(format!("`dates` must hold 1 to {MOST} dates like 2026-01-31")));
            }
            let revert = args["action"] == "revert_days";
            let out = if revert { edit::revert(c, args)? } else { edit::clear(c, args)? };
            let touched = dates.iter().map(|d| (view::crew_id(args), *d)).collect();
            after(c, env, format!("{} days {}.", out["n"], if revert { "are back to the schedule" } else { "are all rest" }), &out["batch"], &touched)
        }),
        "undo" => Plan::just(move |c| {
            let out = edit::undo(c, args)?;
            done(format!("{} days are as they were before.", out["n"]), out)
        }),
        "start_work" => Plan::just(move |c| {
            edit::clock_start(c, args)?;
            done("The clock is running.", json!({ "crew_id": args["crew_id"] }))
        }),
        "stop_work" => Plan::just(move |c| {
            let mut a = json!({ "crew_id": args["crew_id"] });
            if let Some(at) = args["at"].as_str() {
                let at = at.trim().split_once([' ', 'T']).and_then(|(d, t)| Some(time::ms(time::parse(d)?, minute(t)?)));
                a["at"] = json!(at.ok_or_else(|| tell("`at` must be like 2026-01-31 14:30"))?);
            }
            let out = edit::clock_stop(c, &a)?;
            if out["ask"] == true {
                return Err(tell("The clock has run for more than 24 hours. Ask the user when the work ended and give it as `at`."));
            }
            let d = date_arg(&out["date"]).unwrap_or(today);
            let (from, to) = (out["from"].as_i64().unwrap_or(0) as i32, out["to"].as_i64().unwrap_or(0) as i32);
            after(c, env, format!("Work of {} {} is written down.", time::text(d), span_text((from, to))), &out["batch"], &BTreeSet::from([(view::crew_id(args), d)]))
        }),
        "set_note" => Plan::just(move |c| {
            day(args, "date")?;
            edit::note(c, args)?;
            done("Note saved.", json!({ "date": args["date"] }))
        }),
        "set_cause" => Plan::just(move |c| {
            let d = day(args, "date")?;
            edit::cause(c, &json!({ "crew_id": args["crew_id"], "date": args["date"], "activity": args["activity"], "action": args["measure"], "remark": args["remark"] }))?;
            let red = !store::book(c, view::crew_id(args))?.check(d).red.is_empty();
            done(if red { "Reason saved." } else { "Reason saved. The day breaks no rule, so it is not shown for now." }, json!({ "date": args["date"] }))
        }),
        "set_ship" => Plan::just(move |c| {
            let mut ship = store::ship(c)?;
            for k in ["name", "imo", "flag"] {
                if let Some(v) = args.get(k) {
                    ship[k] = v.clone();
                }
            }
            edit::ship(c, &ship)?;
            done("Ship saved.", json!({ "name": ship["name"], "imo": ship["imo"], "flag": ship["flag"] }))
        }),
        "save_rule" => Plan::just(move |c| {
            let out = edit::rule_save(c, &json!({ "rule": rule_in(&args["rule"], None)? }))?;
            done("Rule made. Nothing uses it yet: `apply_rule` gives it to the ship or a rank.", json!({ "rule_id": out["id"] }))
        }),
        "load_sample" => Plan::just(move |c| {
            let out = sample::load(app, c)?;
            done(if out["added"] == true { "Sample crew added. It is made up." } else { "The sample is there already." }, out)
        }),
        "set_schedule" => {
            let b = store::book(c, view::crew_id(args))?;
            let now = view::schedule(c, args)?;
            let first = now["current"].is_null() && now["next"].as_array().is_none_or(Vec::is_empty);
            let asked = if args["from"].is_null() { today } else { day(args, "from")? };
            let from = if first { b.main().map_or(asked, |a| a.start) } else { asked };
            let a = b.on(from).ok_or(Fault(USER_ERROR, "error.off".into()))?.clone();
            let old = b.schedule(from).map_or(vec![vec![]; 7], |s| s.week.clone());
            let mut week = old.clone();
            let mut given = 0;
            for (i, k) in WEEKDAYS.iter().enumerate() {
                if let Some(v) = args["week"].get(k) {
                    week[i] = work(v)?;
                    given += 1;
                }
            }
            if given == 0 {
                return Err(tell("`week` must hold at least one weekday, such as {\"mon\": [\"08:00-12:00\"]}"));
            }
            let check = edit::schedule_check(c, &json!({ "crew_id": b.crew.id, "from": time::text(from), "week": week }))?;
            let mut broken = vec![];
            for (day, x) in WEEKDAYS.iter().zip(check["checks"].as_array().into_iter().flatten()) {
                let mut what: Vec<String> = x["issues"].as_array().into_iter().flatten().map(|i| crate::cause::issue_words(&env.texts, &env.lang, i)).collect();
                what.dedup();
                if !what.is_empty() {
                    broken.push(format!("{day}: {}", what.join(", ")));
                }
            }
            if !broken.is_empty() {
                return Err(tell(format!("This schedule breaks the rule and was not saved. {}", broken.join("; "))));
            }
            let mut lines = vec![];
            for i in (0..7).filter(|i| week[*i] != old[*i]) {
                let hours = if week[i].is_empty() { env.texts.t(lang, "common.rest", &[]) } else { texts(&week[i]).join(", ") };
                lines.push(format!("{}: {hours}", weekday(env, lang, i)));
            }
            if lines.is_empty() && args["watch"].is_null() && args["may_vary"].is_null() {
                return Err(tell("The schedule is like this already"));
            }
            let mut rows = vec![row("crew", person(&b)), row("from", time::text(from)), row("weekdays", if lines.is_empty() { "-".into() } else { lines.join("\n") })];
            for (k, key) in [("watch", a.watch), ("may_vary", a.may_vary)] {
                if let Some(on) = args[k].as_bool().filter(|on| *on != key) {
                    rows.push((env.texts.t(lang, &format!("schedule.{k}"), &[]), say(if on { "on" } else { "off" }, &[])));
                }
            }
            if check["kept"] != 0 {
                rows.push(row("kept", n_days(check["kept"].as_u64().unwrap_or(0) as usize)));
            }
            let send = json!({ "crew_id": b.crew.id, "from": time::text(from), "week": week, "watch": args["watch"], "may_vary": args["may_vary"] });
            let mark = stamp(&(b.schedule_rev(), send.to_string(), &b.crew.name, check["kept"].to_string(), b.rules.of(&a.rank, from)));
            Plan {
                title: say("set_schedule", &[]),
                rows,
                stamp: mark,
                work: Box::new(move |c| {
                    edit::schedule_save(c, &send)?;
                    done(format!("The schedule holds from {}.", time::text(from)), json!({ "crew_id": send["crew_id"], "from": send["from"] }))
                }),
            }
        }
        "change_rule" => {
            let rules = store::rules(c)?;
            let old = args["rule_id"].as_i64().and_then(|id| rules.get(id)).ok_or_else(|| tell(format!("There is no such rule. Read them with {CREW}.")))?;
            let send = json!({ "rule": rule_in(&args["rule"], Some(old))? });
            let mut lines = vec![];
            let was = view::rule_json(old);
            let label = |key: &str| env.texts.t(lang, &format!("rule.{key}"), &[]);
            let side = if send["rule"]["basis"] == "work" { "work" } else { "rest" };
            let shown = |v: &Value| match v {
                Value::Bool(on) => say(if *on { "on" } else { "off" }, &[]),
                Value::Number(n) => view::long(&env.texts, lang, n.as_i64().unwrap_or(0) as i32),
                Value::String(t) => t.clone(),
                _ => env.texts.t(lang, "common.none", &[]),
            };
            for (k, name) in [("name", env.texts.t(lang, "rules.name", &[])), ("basis", String::new()), ("cont", label("cont")), ("day", label(&format!("day_{side}"))), ("week", label(&format!("week_{side}"))), ("opa", label("opa")), ("ex_day", label("ex_day")), ("ex_week", label("ex_week"))] {
                if was[k] != send["rule"][k] {
                    lines.push(if k == "basis" { label(&format!("basis_{side}")) } else { format!("{name}: {} → {}", shown(&was[k]), shown(&send["rule"][k])) });
                }
            }
            if lines.is_empty() && was["about"] == send["rule"]["about"] {
                return Err(tell("The rule is like this already"));
            }
            let check = edit::rule_check(c, &send)?;
            let mut rows = vec![row("rule", rule_name(env, old, lang)), row("changes", if lines.is_empty() { shown(&send["rule"]["about"]) } else { lines.join("\n") }), row("violations", change(&check))];
            if check["people"] != 0 {
                rows.push(row("count", say("people", &[("n", check["people"].to_string())])));
            }
            let mark = stamp(&(old, send.to_string(), view::used(&rules, old.id)));
            Plan {
                title: say("change_rule", &[]),
                rows,
                stamp: mark,
                work: Box::new(move |c| {
                    edit::rule_save(c, &send)?;
                    done(format!("Rule changed. Days in violation in the past year: {} before, {} now.", check["before"], check["after"]), json!({ "rule_id": args["rule_id"], "bad_days_before": check["before"], "bad_days_after": check["after"] }))
                }),
            }
        }
        "apply_rule" => {
            let rules = store::rules(c)?;
            let rule = match args["rule_id"].as_i64() {
                Some(id) => Some(rules.get(id).ok_or_else(|| tell(format!("There is no rule {id}. Read them with {CREW}.")))?),
                None => None,
            };
            let rank = if s(args, "rank").is_empty() { String::new() } else { edit::rank_of(app, &s(args, "rank"))? };
            if rule.is_none() && rank.is_empty() {
                return Err(tell("Give `rule_id`, or a `rank` that goes back to the ship's rule"));
            }
            let from = if args["from"].is_null() { today } else { day(args, "from")? };
            let mut send = json!({ "rank": if rank.is_empty() { Value::Null } else { json!(rank) }, "rule_id": args["rule_id"], "from": time::text(from), "preview": true });
            let check = edit::rule_apply(app, c, &send)?;
            send["preview"] = json!(false);
            let whose = if rank.is_empty() { say("ship", &[]) } else { rank_name(&env.texts, lang, &rank) };
            let name = rule.or_else(|| rules.own("", from)).map_or(String::new(), |r| rule_name(env, r, lang));
            let mut rows = vec![row("for", whose), row("rule", if rule.is_some() { name } else { format!("{name} ({})", say("ship", &[])) }), row("from", time::text(from)), row("violations", change(&check))];
            if check["bad_schedules"] != 0 {
                rows.push(row("bad_schedules", say("people", &[("n", check["bad_schedules"].to_string())])));
            }
            let mark = stamp(&(rules.uses.get(&rank), rule, send.to_string(), check.to_string()));
            Plan {
                title: say("apply_rule", &[]),
                rows,
                stamp: mark,
                work: Box::new(move |c| {
                    edit::rule_apply(app, c, &send)?;
                    done(format!("The rule holds from {}. Schedules that break it: {}.", time::text(from), check["bad_schedules"]), json!({ "from": send["from"], "bad_days_before": check["before"], "bad_days_after": check["after"], "bad_schedules": check["bad_schedules"] }))
                }),
            }
        }
        "shorten_assignment" | "delete_assignment" => {
            let (b, a) = assignment(c, args)?;
            let whole = act.name == "delete_assignment";
            let mut send = if whole { json!({ "id": a.id }) } else { changed(&a, &json!({ "start": args.get("start").cloned().unwrap_or(json!(time::text(a.start))), "end": args.get("end").cloned().unwrap_or(json!(a.end.map(time::text))) })) };
            let next = if whole {
                None
            } else {
                let end = if send["end"].is_null() { None } else { Some(date_arg(&send["end"]).ok_or(Fault(USER_ERROR, "error.dates".into()))?) };
                let start = date_arg(&send["start"]).ok_or(Fault(USER_ERROR, "error.dates".into()))?;
                if (start, end) == (a.start, a.end) || end.is_some_and(|e| e < start) {
                    return Err(tell("Give a new `start` or `end`, the end not before the start"));
                }
                Some((start, end))
            };
            send["confirm"] = json!(true);
            let gone = lost(&b, &a, next);
            let period = |start: Day, end: Option<Day>| env.texts.t(lang, "common.range", &[("from", time::text(start)), ("to", end.map_or(env.texts.t(lang, "common.open_end", &[]), time::text))]);
            let old = period(a.start, a.end);
            let rows = vec![row("crew", format!("{} ({})", b.crew.name, rank_name(&env.texts, lang, &a.rank))), row("period", next.map_or(old.clone(), |(x, y)| format!("{old} → {}", period(x, y)))), row("lost_days", n_days(gone.days)), row("lost_notes", gone.notes.to_string())];
            Plan {
                title: say(act.name, &[]),
                rows,
                stamp: stamp(&(gone.mark, &b.crew.name, send.to_string())),
                work: Box::new(move |c| {
                    if whole { edit::assignment_delete(c, &send)? } else { edit::assignment_save(app, c, &send)? };
                    done(format!("{} {} written days and {} notes are gone.", if whole { "Assignment removed." } else { "Assignment changed." }, gone.days, gone.notes), json!({ "assignment_id": send["id"], "lost_days": gone.days, "lost_notes": gone.notes }))
                }),
            }
        }
        "delete_crew" => {
            let b = store::book(c, view::crew_id(args))?;
            let (days, notes) = written(&b);
            Plan {
                title: say("delete_crew", &[]),
                rows: vec![row("crew", person(&b)), row("lost_days", n_days(days)), row("lost_notes", notes.to_string())],
                stamp: mark_of(&b),
                work: Box::new(move |c| {
                    edit::crew_delete(c, &json!({ "id": args["crew_id"] }))?;
                    done(format!("{} is removed with {days} written days and {notes} notes.", b.crew.name), json!({ "crew_id": b.crew.id }))
                }),
            }
        }
        "delete_rule" => {
            let rules = store::rules(c)?;
            let r = args["rule_id"].as_i64().and_then(|id| rules.get(id)).ok_or_else(|| tell(format!("There is no such rule. Read them with {CREW}.")))?.clone();
            if r.key.is_some() {
                return Err(Fault(USER_ERROR, "error.rule_fixed".into()));
            }
            if !view::used(&rules, r.id).is_empty() {
                return Err(Fault(USER_ERROR, "error.rule_used".into()));
            }
            Plan {
                title: say("delete_rule", &[]),
                rows: vec![row("rule", r.name.clone())],
                stamp: stamp(&r),
                work: Box::new(move |c| {
                    edit::rule_delete(c, &json!({ "id": r.id }))?;
                    done(format!("Rule {} is removed.", r.name), json!({ "rule_id": r.id }))
                }),
            }
        }
        _ => {
            let books: Vec<Book> = store::books(c)?.into_iter().filter(|b| b.crew.sample).collect();
            if books.is_empty() {
                return Err(tell("There is no sample to remove."));
            }
            let (days, notes) = books.iter().map(written).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
            Plan {
                title: say("clear_sample", &[]),
                rows: vec![row("count", say("people", &[("n", books.len().to_string())])), row("lost_days", n_days(days)), row("lost_notes", notes.to_string())],
                stamp: stamp(&books.iter().map(mark_of).collect::<Vec<_>>()),
                work: Box::new(|c| done("The sample is removed.", sample::clear(c)?)),
            }
        }
    };
    Ok((act, plan))
}

fn weekday(env: &Env, lang: &str, i: usize) -> String {
    env.texts.t(lang, &format!("weekday.{}", WEEKDAYS[i]), &[])
}

/// Written days and notes of a person.
fn written(b: &Book) -> (usize, usize) {
    (b.days.values().filter(|w| w.spans.is_some()).count(), b.notes.len())
}

fn mark_of(b: &Book) -> String {
    stamp(&(b.crew.id, &b.crew.name, &b.assignments, b.schedule_rev(), &b.days, &b.notes, &b.causes))
}

fn run(app: &App, name: &str, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let mut c = app.db()?;
    match name {
        CREW => return crew(app, &c, args),
        NOW => return now(app, &c),
        DAYS => return days(app, &c, args),
        VIOLATIONS => return violations(app, &c, args),
        TRY => return attempt(app, &c, args),
        RECORD => return record(app, args, outside),
        EDIT => {}
        _ => return Err(tell(format!("unknown tool: {name}"))),
    }
    let env = app.env();
    let tx = c.transaction()?;
    if outside && ACTS.iter().any(|a| a.asks && args["action"] == a.name) {
        return Err(tell(format!("`{}` works only in a conversation inside the app, where the user can approve it", s(args, "action"))));
    }
    let (act, plan) = plan(app, &tx, args, &env, &env.lang)?;
    if act.asks && given != Some(&json!(plan.stamp)) {
        return Err(tell(if given.is_some() {
            "What this would change is not what the user approved any more, so nothing was done. Call it again to show a new card."
        } else {
            "This needs the user's approval on a card in the app. Nothing was done."
        }));
    }
    let out = (plan.work)(&tx)?;
    tx.commit()?;
    Ok(out)
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    run(app, name, args, stamp, outside).map_err(|e| plain(app, e))
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    if name != EDIT {
        return Err(tell(format!("unknown tool: {name}")));
    }
    let (c, env) = (app.db()?, app.env());
    let (_, plan) = plan(app, &c, args, &env, lang).map_err(|e| plain(app, e))?;
    let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value.chars().take(1500).collect::<String>() })).collect();
    Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
}
