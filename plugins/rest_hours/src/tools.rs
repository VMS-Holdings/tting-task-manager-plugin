//! What an assistant can do here: the same data and actions as the screen. What each tool takes is in `contract`, what the changing
//! ones do is in `plans`.
use crate::app::{App, Env};
use crate::calc::{self, Issue, Rule, Spans};
use crate::contract::{self, CREW, DAYS, EDITS, NOW, RECORD, TRY, VIOLATIONS, tell};
use crate::export::{self, rank_name, span_text};
use crate::plans::{self, Ask};
use crate::rpc::{Fault, Out, Rpc, s, user};
use crate::store::{self, Book};
use crate::time::{self, CELLS, Day, WEEKDAYS};
use crate::view::{self, date_arg};
use crate::{edit, job};
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

/// Days one call may read for each person.
const SPAN: i32 = 31;
/// Lines of a list in an answer.
const LINES: usize = 200;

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

// ---------- in and out ----------

pub fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

pub fn int(args: &Value, k: &str) -> Out<i64> {
    args[k].as_i64().ok_or_else(|| tell(format!("`{k}` is needed")))
}

pub fn day(args: &Value, k: &str) -> Out<Day> {
    date_arg(&args[k]).ok_or_else(|| tell(format!("`{k}` must be a date like 2026-01-31")))
}

pub fn minute(t: &str) -> Option<i32> {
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

pub fn work(v: &Value) -> Out<Spans> {
    let list = v.as_array().ok_or_else(|| tell("`work` must be a list like [\"08:00-12:00\"]"))?;
    let spans = list.iter().map(|t| t.as_str().and_then(span).ok_or_else(|| tell(format!("{t} is not a time span like \"08:00-12:00\"")))).collect::<Out<Spans>>()?;
    Ok(calc::join(&spans))
}

pub fn texts(spans: &[(i32, i32)]) -> Vec<String> {
    spans.iter().map(|x| span_text(*x)).collect()
}

fn length(q: i32) -> f64 {
    q as f64 / 4.0
}

pub fn rule_name(env: &Env, r: &Rule, lang: &str) -> String {
    r.key.as_ref().map_or(r.name.clone(), |k| env.texts.t(lang, &format!("rule.name.{k}"), &[]))
}

fn rule_out(env: &Env, r: &Rule) -> Value {
    json!({ "id": r.id, "name": rule_name(env, r, &env.lang), "built_in": r.key.is_some(), "basis": if r.rest { "rest" } else { "work" }, "continuous": r.cont.map(length), "day": r.day.map(length), "week": r.week.map(length), "split": r.split.map(length), "opa": r.opa, "opa_day": length(r.opa_day), "opa_three": length(r.opa_three), "ex_day": r.ex_day, "ex_week": r.ex_week })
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
pub fn after(c: &Connection, env: &Env, said: String, batch: &Value, touched: &BTreeSet<(i64, Day)>) -> Rpc {
    let (first, last) = (touched.iter().map(|x| x.1).min().unwrap_or(0), touched.iter().map(|x| x.1).max().unwrap_or(0));
    let people: BTreeSet<i64> = touched.iter().map(|x| x.0).collect();
    let books = people.iter().map(|id| store::book(c, *id)).collect::<Out<Vec<_>>>()?;
    let (n, bad) = bad_days(env, books.iter(), first, last + 7);
    done(format!("{said} {n} days break a rule between {} and {}.", time::text(first), time::text(last + 7)), json!({ "batch": batch, "bad_days": n, "violations": bad }))
}

// ---------- reading ----------

/// The filters of a period with ranks as they are kept. One that nobody has would look as if nothing had been broken.
fn known(app: &App, c: &Connection, args: &Value) -> Out<Value> {
    let (books, mut out) = (store::books(c)?, args.clone());
    aboard(&books, &args["crew"])?;
    if let Some(ranks) = args["ranks"].as_array() {
        let one = |r: &Value| {
            let rank = edit::rank_in(app, &books, r.as_str().unwrap_or_default())?;
            let there = rank.starts_with('#') || books.iter().flat_map(|b| &b.assignments).any(|a| a.rank == rank);
            if there { Ok(json!(rank)) } else { Err(tell(format!("Nobody has the rank {r}. Read the ranks with {CREW}."))) }
        };
        out["ranks"] = ranks.iter().map(one).collect::<Out<_>>()?;
    }
    Ok(out)
}

fn aboard(books: &[Book], crew: &Value) -> Out<()> {
    let gone = store::ids(crew).into_iter().find(|id| books.iter().all(|b| b.crew.id != *id));
    gone.map_or(Ok(()), |id| Err(tell(format!("There is no seafarer {id}. Find ids with {CREW}."))))
}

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
        let b = books.iter().find(|b| b.crew.id == id).ok_or(user("error.gone"))?;
        let known = view::crew(c, &json!({ "id": id }))?;
        let schedule = view::schedule(c, &json!({ "crew_id": id }))?;
        let week = |s: &Value| {
            let days: Map<String, Value> = WEEKDAYS.iter().enumerate().map(|(i, d)| (d.to_string(), json!(texts(&store::spans_of(&s["week"][i]))))).collect();
            json!({ "from": s["from"], "to": s["to"], "week": days })
        };
        let mut out = about(b);
        out["assignments"] = known["assignments"].clone();
        out["schedule"] = if schedule["current"].is_null() { Value::Null } else { week(&schedule["current"]) };
        for (k, of) in [("next_schedules", "next"), ("past_schedules", "past")] {
            out[k] = json!(schedule[of].as_array().into_iter().flatten().map(week).collect::<Vec<_>>());
        }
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
    let list_of_rules = |r: &Rule| {
        let (mut out, more) = (rule_out(&env, r), known["rules"].as_array().into_iter().flatten().find(|k| k["id"] == r.id).unwrap_or(&Value::Null));
        for (k, of) in [("about", "about"), ("used_by", "used"), ("people", "people")] {
            out[k] = more[of].clone();
        }
        out
    };
    let all: Vec<String> = view::RANKS.iter().map(|(id, _)| format!("#{id}")).collect();
    done(
        format!("{} seafarers.", list.len()),
        json!({ "today": time::text(today), "count": list.len(), "crew": &list[..list.len().min(LINES)], "ship": { "name": known["ship"]["name"], "imo": known["ship"]["imo"], "flag": known["ship"]["flag"] },
            "rules": rules.list.iter().map(list_of_rules).collect::<Vec<_>>(), "shown_together": view::team_ids(c, &books, today)?, "ship_rule": known["use"], "ranks_with_own_rule": ranks, "rank_ids": all }),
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
    if asked.is_empty() && args["job"].is_null() && args["safe"].is_null() {
        return Err(tell("Give `days`, a `job` or `safe`"));
    }
    let mut drafts = vec![];
    for x in asked {
        let (id, d) = (int(x, "crew_id")?, day(x, "date")?);
        if store::book(c, id)?.on(d).is_none() {
            return Err(user(format!("error.off {}", time::text(d))));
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
            let (n, bad) = bad_days(&env, [b].into_iter(), first, last + 7);
            (one["bad_days"], one["violations"]) = (json!(n), json!(bad));
            one["days"] = json!(b.drafts().map(|d| day_out(&env, b, d)).collect::<Vec<_>>());
            said += &format!(" {}: {new} new days in violation.", b.crew.name);
            people.push(one);
        }
        out["crew"] = json!(people);
    }
    if !args["job"].is_null() {
        let j = &args["job"];
        aboard(&store::books(c)?, &j["crew"])?;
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
    if !args["safe"].is_null() {
        let (safe, rest) = safe_day(app, &args["safe"], &drafts)?;
        said += &format!(" {rest}");
        out["safe"] = safe;
    }
    done(said, out)
}

/// The hours of a day that have to be rest. Only ahead: a day that is over is written down as it was.
fn safe_day(app: &App, asked: &Value, drafts: &Value) -> Out<(Value, String)> {
    let (id, d, env) = (int(asked, "crew_id")?, day(asked, "date")?, app.env());
    if d < app.now().day {
        return Err(tell("`safe` works for today and later. Days that are over are written down as they were worked."));
    }
    let v = job::safe(app, &json!({ "crew_id": id, "date": time::text(d), "drafts": drafts }))?;
    let spans = |v: &Value| texts(&store::spans_of(v));
    let cover: Vec<Value> = v["cover"].as_array().into_iter().flatten().map(|w| json!({ "crew_id": w["crew_id"], "name": w["name"], "rank_name": rank_name(&env.texts, &env.lang, w["rank"].as_str().unwrap_or_default()) })).collect();
    let out = json!({ "crew_id": id, "date": time::text(d), "work": spans(&v["draft"]["spans"]), "to_rest": spans(&v["removed"]), "who_could_work_them": cover });
    let said = if out["to_rest"] == json!([]) { "The day breaks no rule." } else { "`to_rest` are the hours to rest." };
    Ok((out, said.into()))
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
        Some("violations") => export::violations(app, &known(app, &app.db()?, args)?)?,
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

fn read(app: &App, name: &str, args: &Value, outside: bool) -> Rpc {
    contract::may_read(name, args)?;
    let c = app.db()?;
    match name {
        CREW => crew(app, &c, args),
        NOW => now(app, &c),
        DAYS => days(app, &c, args),
        VIOLATIONS => violations(app, &c, &known(app, &c, args)?),
        TRY => attempt(app, &c, args),
        RECORD => record(app, args, outside),
        _ => Err(tell(format!("unknown tool: {name}"))),
    }
}

fn run(app: &App, name: &str, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let Some(tool) = EDITS.iter().find(|e| e.name == name) else { return read(app, name, args, outside) };
    let act = tool.act(args, outside)?;
    let (mut c, env) = (app.db()?, app.env());
    let tx = c.transaction()?;
    let plan = plans::plan(act, &tx, Ask { app, args, env: &env, lang: &env.lang })?;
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
    run(app, name, &contract::meant_for(name, args), stamp, outside).map_err(|e| plain(app, e))
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let tool = EDITS.iter().find(|e| e.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
    let (c, env, args) = (app.db()?, app.env(), &contract::meant_for(name, args));
    let plan = tool.act(args, false).and_then(|act| plans::plan(act, &c, Ask { app, args, env: &env, lang })).map_err(|e| plain(app, e))?;
    let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value.chars().take(1500).collect::<String>() })).collect();
    Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
}
