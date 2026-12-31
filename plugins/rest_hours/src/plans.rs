//! What each action of the changing tools does. What cannot be taken back, or changes days nobody is looking at, shows a card first.
//! The card and the work are one plan, made again when it runs: when what it would touch is no longer what the card showed, nothing happens.
use crate::app::{App, Env};
use crate::calc::{self, Rule, Spans};
use crate::contract::{Act, CREW, tell};
use crate::export::{rank_name, span_text};
use crate::rpc::{Fault, Out, Rpc, USER_ERROR, s, user};
use crate::store::{self, Assignment, Book};
use crate::time::{self, Day, WEEKDAYS};
use crate::tools::{after, day, done, int, minute, rule_name, texts, work};
use crate::view::{self, date_arg};
use crate::{edit, sample};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};

type Work<'a> = Box<dyn FnOnce(&Connection) -> Rpc + 'a>;

pub struct Plan<'a> {
    pub title: String,
    pub rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    pub stamp: String,
    pub work: Work<'a>,
}

impl<'a> Plan<'a> {
    /// Without a card.
    fn just(work: impl FnOnce(&Connection) -> Rpc + 'a) -> Self {
        Plan { title: String::new(), rows: vec![], stamp: String::new(), work: Box::new(work) }
    }
}

/// One call. The card is in `lang`, the language the person reads.
#[derive(Clone, Copy)]
pub struct Ask<'a> {
    pub app: &'a App,
    pub args: &'a Value,
    pub env: &'a Env,
    pub lang: &'a str,
}

impl Ask<'_> {
    fn t(&self, key: &str) -> String {
        self.env.texts.t(self.lang, key, &[])
    }

    fn say(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.env.texts.t(self.lang, &format!("card.{key}"), vars)
    }

    fn row(&self, key: &str, value: String) -> (String, String) {
        (self.say(key, &[]), value)
    }

    fn n_days(&self, n: usize) -> String {
        self.say("days", &[("n", n.to_string())])
    }

    fn people(&self, n: impl ToString) -> String {
        self.say("people", &[("n", n.to_string())])
    }

    fn switch(&self, on: bool) -> String {
        self.say(if on { "on" } else { "off" }, &[])
    }

    fn person(&self, b: &Book) -> String {
        format!("{} ({})", b.crew.name, b.main().map_or(String::new(), |a| rank_name(&self.env.texts, self.lang, &a.rank)))
    }

    fn change(&self, v: &Value) -> String {
        self.say("change", &[("before", v["before"].to_string()), ("after", v["after"].to_string())])
    }

    /// The rank it was given, as it is kept.
    fn rank(&self, c: &Connection) -> Out<Value> {
        Ok(json!(edit::rank_in(self.app, &store::books(c)?, &s(self.args, "rank"))?))
    }

    fn today(&self) -> Day {
        self.app.now().day
    }
}

fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

/// Written days and notes of a person.
fn written(b: &Book) -> (usize, usize) {
    (b.days.values().filter(|w| w.spans.is_some()).count(), b.notes.len())
}

fn mark_of(b: &Book) -> String {
    stamp(&(b.crew.id, &b.crew.name, &b.assignments, b.schedule_rev(), &b.days, &b.notes, &b.causes))
}

/// What an action would do now.
pub fn plan<'a>(act: &'static Act, c: &Connection, ask: Ask<'a>) -> Out<Plan<'a>> {
    match act.name {
        "add_crew" => Ok(add_crew(ask)),
        "update_crew" => Ok(update_crew(ask)),
        "show_together" => Ok(show_together(ask)),
        "delete_crew" => delete_crew(c, ask),
        "add_assignment" => Ok(add_assignment(ask)),
        "update_assignment" => update_assignment(c, ask),
        "shorten_assignment" | "delete_assignment" => lose_assignment(c, ask, act.name),
        "set_days" => Ok(Plan::just(move |c| set_days(c, ask))),
        "revert_days" | "clear_days" => Ok(Plan::just(move |c| reset_days(c, ask, act.name == "revert_days"))),
        "undo" => Ok(Plan::just(move |c| {
            let out = edit::undo(c, ask.args)?;
            done(format!("{} days are as they were before.", out["n"]), out)
        })),
        "start_work" => Ok(Plan::just(move |c| {
            edit::clock_start(c, ask.args)?;
            done("The clock is running.", json!({ "crew_id": ask.args["crew_id"] }))
        })),
        "stop_work" => Ok(Plan::just(move |c| stop_work(c, ask))),
        "drop_clock" => drop_clock(c, ask),
        "set_note" => Ok(Plan::just(move |c| {
            day(ask.args, "date")?;
            edit::note(c, ask.args)?;
            done("Note saved.", json!({ "date": ask.args["date"] }))
        })),
        "set_cause" => Ok(Plan::just(move |c| set_cause(c, ask.args))),
        "set_schedule" => set_schedule(c, ask),
        "save_rule" => Ok(Plan::just(move |c| {
            let rule = rule_in(&ask.args["rule"], None)?;
            let name = s(&rule, "name").to_lowercase();
            let twin = |r: &&Rule| r.key.is_some() && crate::LANGS.iter().any(|l| rule_name(ask.env, r, l).to_lowercase() == name);
            if let Some(r) = store::rules(c)?.list.iter().find(twin) {
                return Err(tell(format!("This rule comes with the app: `rule_id` {}. Use it, or give the new one another name.", r.id)));
            }
            let out = edit::rule_save(c, &json!({ "rule": rule }))?;
            done("Rule made. Nothing uses it yet: `apply_rule` gives it to the ship or a rank.", json!({ "rule_id": out["id"] }))
        })),
        "change_rule" => change_rule(c, ask),
        "apply_rule" => apply_rule(c, ask),
        "delete_rule" => delete_rule(c, ask),
        "set_ship" => Ok(Plan::just(move |c| set_ship(c, ask.args))),
        "load_sample" => Ok(Plan::just(move |c| {
            let out = sample::load(ask.app, c)?;
            done(if out["added"] == true { "Sample crew added. It is made up." } else { "The sample is there already." }, out)
        })),
        "clear_sample" => clear_sample(c, ask),
        other => Err(tell(format!("unknown action: {other}"))),
    }
}

// ---------- crew ----------

fn add_crew(ask: Ask<'_>) -> Plan<'_> {
    let args = ask.args;
    Plan::just(move |c| {
        let mut a = json!({ "name": args["name"], "dept": args["dept"] });
        if !args["rank"].is_null() {
            let mut one = json!({ "start": time::text(ask.today()) });
            for k in ["rank", "start", "end", "watch", "may_vary", "note"] {
                if let Some(v) = args.get(k) {
                    one[k] = v.clone();
                }
            }
            one["rank"] = ask.rank(c)?;
            a["assignment"] = one;
        }
        let out = edit::crew_save(ask.app, c, &a)?;
        let twin = if out["same_name"] == true { " Somebody else has the same name." } else { "" };
        done(format!("Added {}.{twin}", s(args, "name")), json!({ "crew_id": out["id"], "same_name": out["same_name"] }))
    })
}

fn update_crew(ask: Ask<'_>) -> Plan<'_> {
    Plan::just(move |c| {
        let b = store::book(c, view::crew_id(ask.args))?;
        let of = |k: &str, old: &str| ask.args[k].as_str().unwrap_or(old).to_string();
        let out = edit::crew_save(ask.app, c, &json!({ "id": b.crew.id, "name": of("name", &b.crew.name), "dept": of("dept", &b.crew.dept) }))?;
        done("Changed.", json!({ "crew_id": out["id"], "same_name": out["same_name"] }))
    })
}

fn show_together(ask: Ask<'_>) -> Plan<'_> {
    Plan::just(move |c| {
        let ids = store::ids(&ask.args["crew"]);
        ids.iter().try_for_each(|id| store::book(c, *id).map(drop))?;
        edit::team_pick(c, ask.args)?;
        done(format!("The screen shows {} people side by side.", ids.len()), json!({ "crew": ids }))
    })
}

fn delete_crew<'a>(c: &Connection, ask: Ask<'a>) -> Out<Plan<'a>> {
    let b = store::book(c, view::crew_id(ask.args))?;
    let (days, notes) = written(&b);
    Ok(Plan {
        title: ask.say("delete_crew", &[]),
        rows: vec![ask.row("crew", ask.person(&b)), ask.row("lost_days", ask.n_days(days)), ask.row("lost_notes", notes.to_string())],
        stamp: mark_of(&b),
        work: Box::new(move |c| {
            edit::crew_delete(c, &json!({ "id": b.crew.id }))?;
            done(format!("{} is removed with {days} written days and {notes} notes.", b.crew.name), json!({ "crew_id": b.crew.id }))
        }),
    })
}

fn clear_sample<'a>(c: &Connection, ask: Ask<'a>) -> Out<Plan<'a>> {
    let books: Vec<Book> = store::books(c)?.into_iter().filter(|b| b.crew.sample).collect();
    if books.is_empty() {
        return Err(tell("There is no sample to remove."));
    }
    let (days, notes) = books.iter().map(written).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    Ok(Plan {
        title: ask.say("clear_sample", &[]),
        rows: vec![ask.row("count", ask.people(books.len())), ask.row("lost_days", ask.n_days(days)), ask.row("lost_notes", notes.to_string())],
        stamp: stamp(&books.iter().map(mark_of).collect::<Vec<_>>()),
        work: Box::new(|c| done("The sample is removed.", sample::clear(c)?)),
    })
}

fn set_ship(c: &Connection, args: &Value) -> Rpc {
    let mut ship = store::ship(c)?;
    for k in ["name", "imo", "flag"] {
        if let Some(v) = args.get(k) {
            ship[k] = v.clone();
        }
    }
    edit::ship(c, &ship)?;
    done("Ship saved.", json!({ "name": ship["name"], "imo": ship["imo"], "flag": ship["flag"] }))
}

// ---------- assignments ----------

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

fn add_assignment(ask: Ask<'_>) -> Plan<'_> {
    Plan::just(move |c| {
        let mut a = ask.args.clone();
        a["rank"] = ask.rank(c)?;
        let out = edit::assignment_save(ask.app, c, &a)?;
        done("Assignment added. It has no schedule yet.", json!({ "assignment_id": out["id"] }))
    })
}

fn update_assignment<'a>(c: &Connection, ask: Ask<'a>) -> Out<Plan<'a>> {
    let (_, a) = assignment(c, ask.args)?;
    Ok(Plan::just(move |c| {
        let mut next = changed(&a, ask.args);
        if !ask.args["rank"].is_null() {
            next["rank"] = ask.rank(c)?;
        }
        let out = edit::assignment_save(ask.app, c, &next)?;
        if !out["lost"].is_null() {
            return Err(tell(format!("This would remove what was written on days outside the new dates ({}). Nothing was changed. Use `shorten_assignment`, which the user approves on a card.", out["lost"])));
        }
        done("Assignment changed.", json!({ "assignment_id": out["id"] }))
    }))
}

fn lose_assignment<'a>(c: &Connection, ask: Ask<'a>, name: &str) -> Out<Plan<'a>> {
    let args = ask.args;
    let (b, a) = assignment(c, args)?;
    let whole = name == "delete_assignment";
    let mut send = if whole { json!({ "id": a.id }) } else { changed(&a, &json!({ "start": args.get("start").cloned().unwrap_or(json!(time::text(a.start))), "end": args.get("end").cloned().unwrap_or(json!(a.end.map(time::text))) })) };
    let next = if whole {
        None
    } else {
        let end = if send["end"].is_null() { None } else { Some(date_arg(&send["end"]).ok_or(user("error.dates"))?) };
        let start = date_arg(&send["start"]).ok_or(user("error.dates"))?;
        if (start, end) == (a.start, a.end) || end.is_some_and(|e| e < start) {
            return Err(tell("Give a new `start` or `end`, the end not before the start"));
        }
        Some((start, end))
    };
    send["confirm"] = json!(true);
    let gone = lost(&b, &a, next);
    let period = |start: Day, end: Option<Day>| ask.env.texts.t(ask.lang, "common.range", &[("from", time::text(start)), ("to", end.map_or(ask.t("common.open_end"), time::text))]);
    let old = period(a.start, a.end);
    Ok(Plan {
        title: ask.say(name, &[]),
        rows: vec![
            ask.row("crew", format!("{} ({})", b.crew.name, rank_name(&ask.env.texts, ask.lang, &a.rank))),
            ask.row("period", next.map_or(old.clone(), |(x, y)| format!("{old} → {}", period(x, y)))),
            ask.row("lost_days", ask.n_days(gone.days)),
            ask.row("lost_notes", gone.notes.to_string()),
        ],
        stamp: stamp(&(gone.mark, &b.crew.name, send.to_string())),
        work: Box::new(move |c| {
            if whole { edit::assignment_delete(c, &send)? } else { edit::assignment_save(ask.app, c, &send)? };
            done(format!("{} {} written days and {} notes are gone.", if whole { "Assignment removed." } else { "Assignment changed." }, gone.days, gone.notes), json!({ "assignment_id": send["id"], "lost_days": gone.days, "lost_notes": gone.notes }))
        }),
    })
}

// ---------- days ----------

fn set_days(c: &Connection, ask: Ask<'_>) -> Rpc {
    let mut days: BTreeMap<(i64, Day), Spans> = BTreeMap::new();
    for x in ask.args["days"].as_array().into_iter().flatten() {
        let (id, d, spans) = (int(x, "crew_id")?, day(x, "date")?, work(&x["work"])?);
        // A day given twice has the work of both.
        let had = match days.remove(&(id, d)) {
            Some(had) => had,
            None if ask.args["mode"] == "add" => store::book(c, id)?.kept_spans(d),
            None => vec![],
        };
        days.insert((id, d), calc::add(&had, &spans));
    }
    let mut touched: BTreeSet<(i64, Day)> = days.keys().copied().collect();
    let items: Vec<edit::Item> = days.into_iter().map(|((crew_id, day), spans)| edit::Item { crew_id, day, spans, rev: None }).collect();
    let out = edit::save_days(c, &items, false, ask.today())?;
    touched.extend(out.revs.iter().map(|r| (r.0, r.1)));
    after(c, ask.env, format!("{} days written, {} newly in violation.", out.n, out.new_bad), &json!(out.batch), &touched)
}

fn reset_days(c: &Connection, ask: Ask<'_>, revert: bool) -> Rpc {
    let list = ask.args["dates"].as_array().map_or(&[][..], Vec::as_slice);
    let dates: Vec<Day> = list.iter().filter_map(date_arg).collect();
    if dates.len() != list.len() {
        return Err(tell("`dates` must hold dates like 2026-01-31"));
    }
    let out = if revert { edit::revert(c, ask.args)? } else { edit::clear(c, ask.args)? };
    let touched = dates.iter().map(|d| (view::crew_id(ask.args), *d)).collect();
    after(c, ask.env, format!("{} days {}.", out["n"], if revert { "are back to the schedule" } else { "are all rest" }), &out["batch"], &touched)
}

fn stop_work(c: &Connection, ask: Ask<'_>) -> Rpc {
    let args = ask.args;
    let mut a = json!({ "crew_id": args["crew_id"] });
    if let Some(at) = args["at"].as_str() {
        let at = at.trim().split_once([' ', 'T']).and_then(|(d, t)| Some(time::ms(time::parse(d)?, minute(t)?)));
        a["at"] = json!(at.ok_or_else(|| tell("`at` must be like 2026-01-31 14:30"))?);
    }
    let out = edit::clock_stop(c, &a)?;
    if out["ask"] == true {
        return Err(tell("The clock has run for more than 24 hours. Ask the user when the work ended and give it as `at`."));
    }
    let d = date_arg(&out["date"]).unwrap_or(ask.today());
    let (from, to) = (out["from"].as_i64().unwrap_or(0) as i32, out["to"].as_i64().unwrap_or(0) as i32);
    after(c, ask.env, format!("Work of {} {} is written down.", time::text(d), span_text((from, to))), &out["batch"], &BTreeSet::from([(view::crew_id(args), d)]))
}

fn drop_clock<'a>(c: &Connection, ask: Ask<'a>) -> Out<Plan<'a>> {
    let b = store::book(c, view::crew_id(ask.args))?;
    let at = b.clock.ok_or_else(|| tell("No clock is running for this person."))?;
    let began = time::at(at);
    Ok(Plan {
        title: ask.say("drop_clock", &[]),
        rows: vec![ask.row("crew", ask.person(&b)), ask.row("started", format!("{} {:02}:{:02}", time::text(began.day), began.minute / 60, began.minute % 60))],
        stamp: stamp(&(b.crew.id, &b.crew.name, at)),
        work: Box::new(move |c| {
            edit::clock_drop(c, ask.args)?;
            done("The clock is thrown away. No work was written down.", json!({ "crew_id": b.crew.id }))
        }),
    })
}

fn set_cause(c: &Connection, args: &Value) -> Rpc {
    let d = day(args, "date")?;
    let had = store::book(c, view::crew_id(args))?.cause(d).map(|c| c.remark.clone());
    let remark = args["remark"].as_str().map(String::from).or(had);
    edit::cause(c, &json!({ "crew_id": args["crew_id"], "date": args["date"], "activity": args["activity"], "action": args["measure"], "remark": remark }))?;
    let red = !store::book(c, view::crew_id(args))?.check(d).red.is_empty();
    done(if red { "Reason saved." } else { "Reason saved. The day breaks no rule, so it is not shown for now." }, json!({ "date": args["date"] }))
}

// ---------- the schedule ----------

fn weekday(ask: Ask<'_>, i: usize) -> String {
    ask.t(&format!("weekday.{}", WEEKDAYS[i]))
}

/// The weekdays of a schedule that break the rule, in words.
fn broken(ask: Ask<'_>, check: &Value) -> Vec<String> {
    let mut out = vec![];
    for (day, x) in WEEKDAYS.iter().zip(check["checks"].as_array().into_iter().flatten()) {
        let mut what: Vec<String> = x["issues"].as_array().into_iter().flatten().map(|i| crate::cause::issue_words(&ask.env.texts, &ask.env.lang, i)).collect();
        what.dedup();
        if !what.is_empty() {
            out.push(format!("{day}: {}", what.join(", ")));
        }
    }
    out
}

fn set_schedule<'a>(c: &Connection, ask: Ask<'a>) -> Out<Plan<'a>> {
    let args = ask.args;
    let b = store::book(c, view::crew_id(args))?;
    let now = view::schedule(c, args)?;
    let first = now["current"].is_null() && now["next"].as_array().is_none_or(Vec::is_empty);
    let asked = if args["from"].is_null() { ask.today() } else { day(args, "from")? };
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
    let broken = broken(ask, &check);
    if !broken.is_empty() {
        return Err(tell(format!("This schedule breaks the rule and was not saved. {}", broken.join("; "))));
    }
    let mut lines = vec![];
    for i in (0..7).filter(|i| week[*i] != old[*i]) {
        let hours = if week[i].is_empty() { ask.t("common.rest") } else { texts(&week[i]).join(", ") };
        lines.push(format!("{}: {hours}", weekday(ask, i)));
    }
    if lines.is_empty() && args["watch"].is_null() && args["may_vary"].is_null() {
        return Err(tell("The schedule is like this already"));
    }
    let mut rows = vec![ask.row("crew", ask.person(&b)), ask.row("from", time::text(from)), ask.row("weekdays", if lines.is_empty() { "-".into() } else { lines.join("\n") })];
    for (k, was) in [("watch", a.watch), ("may_vary", a.may_vary)] {
        if let Some(on) = args[k].as_bool().filter(|on| *on != was) {
            rows.push((ask.t(&format!("schedule.{k}")), ask.switch(on)));
        }
    }
    if check["kept"] != 0 {
        rows.push(ask.row("kept", ask.n_days(check["kept"].as_u64().unwrap_or(0) as usize)));
    }
    let send = json!({ "crew_id": b.crew.id, "from": time::text(from), "week": week, "watch": args["watch"], "may_vary": args["may_vary"] });
    Ok(Plan {
        title: ask.say("set_schedule", &[]),
        rows,
        stamp: stamp(&(b.schedule_rev(), send.to_string(), &b.crew.name, check["kept"].to_string(), b.rules.of(&a.rank, from))),
        work: Box::new(move |c| {
            edit::schedule_save(c, &send)?;
            done(format!("The schedule holds from {}.", time::text(from)), json!({ "crew_id": send["crew_id"], "from": send["from"] }))
        }),
    })
}

// ---------- the rules ----------

/// Limits in hours, as an assistant writes them, over the rule as it is.
fn rule_in(v: &Value, old: Option<&Rule>) -> Out<Value> {
    let mut out = old.map_or(json!({ "basis": "rest" }), view::rule_json);
    for (k, to) in [("continuous", "cont"), ("day", "day"), ("week", "week"), ("split", "split"), ("opa_day", "opa_day"), ("opa_three", "opa_three")] {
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
    if out["basis"] == "rest" && !v["split"].is_null() && out["split"] != out["day"] {
        return Err(tell("With `basis` rest, `split` is always the same as `day`. Leave it out."));
    }
    Ok(out)
}

/// What is different in the rule, line by line.
fn rule_lines(ask: Ask<'_>, was: &Value, new: &Value) -> Vec<String> {
    let label = |key: &str| ask.t(&format!("rule.{key}"));
    let side = if new["basis"] == "work" { "work" } else { "rest" };
    let shown = |v: &Value| match v {
        Value::Bool(on) => ask.switch(*on),
        Value::Number(n) => view::long(&ask.env.texts, ask.lang, n.as_i64().unwrap_or(0) as i32),
        Value::String(t) => t.clone(),
        _ => ask.t("common.none"),
    };
    let names = [
        ("name", ask.t("rules.name")),
        ("basis", String::new()),
        ("cont", label("cont")),
        ("day", label(&format!("day_{side}"))),
        ("week", label(&format!("week_{side}"))),
        ("split", label("split")),
        ("opa", label("opa")),
        ("opa_day", label("opa_day")),
        ("opa_three", label("opa_three")),
        ("ex_day", label("ex_day")),
        ("ex_week", label("ex_week")),
    ];
    let line = |(k, name): (&str, String)| if k == "basis" { label(&format!("basis_{side}")) } else { format!("{name}: {} → {}", shown(&was[k]), shown(&new[k])) };
    names.into_iter().filter(|(k, _)| was[*k] != new[*k]).map(line).collect()
}

fn change_rule<'a>(c: &Connection, ask: Ask<'a>) -> Out<Plan<'a>> {
    let rules = store::rules(c)?;
    let old = ask.args["rule_id"].as_i64().and_then(|id| rules.get(id)).ok_or_else(|| tell(format!("There is no such rule. Read them with {CREW}.")))?;
    let send = json!({ "rule": rule_in(&ask.args["rule"], Some(old))? });
    let was = view::rule_json(old);
    let lines = rule_lines(ask, &was, &send["rule"]);
    if lines.is_empty() && was["about"] == send["rule"]["about"] {
        return Err(tell("The rule is like this already"));
    }
    let check = edit::rule_check(c, &send)?;
    let about = s(&send["rule"], "about");
    let mut rows = vec![ask.row("rule", rule_name(ask.env, old, ask.lang)), ask.row("changes", if lines.is_empty() { about } else { lines.join("\n") }), ask.row("violations", ask.change(&check))];
    if check["people"] != 0 {
        rows.push(ask.row("count", ask.people(&check["people"])));
    }
    Ok(Plan {
        title: ask.say("change_rule", &[]),
        rows,
        stamp: stamp(&(old, send.to_string(), view::used(&rules, old.id))),
        work: Box::new(move |c| {
            edit::rule_save(c, &send)?;
            done(format!("Rule changed. Days in violation in the past year: {} before, {} now.", check["before"], check["after"]), json!({ "rule_id": ask.args["rule_id"], "bad_days_before": check["before"], "bad_days_after": check["after"] }))
        }),
    })
}

fn apply_rule<'a>(c: &Connection, ask: Ask<'a>) -> Out<Plan<'a>> {
    let args = ask.args;
    let rules = store::rules(c)?;
    let rule = match args["rule_id"].as_i64() {
        Some(id) => Some(rules.get(id).ok_or_else(|| tell(format!("There is no rule {id}. Read them with {CREW}.")))?),
        None => None,
    };
    let rank = if s(args, "rank").is_empty() { String::new() } else { edit::rank_in(ask.app, &store::books(c)?, &s(args, "rank"))? };
    if rule.is_none() && rank.is_empty() {
        return Err(tell("Give `rule_id`, or a `rank` that goes back to the ship's rule"));
    }
    let from = if args["from"].is_null() { ask.today() } else { day(args, "from")? };
    let mut send = json!({ "rank": if rank.is_empty() { Value::Null } else { json!(rank) }, "rule_id": args["rule_id"], "from": time::text(from), "preview": true });
    let check = edit::rule_apply(ask.app, c, &send)?;
    send["preview"] = json!(false);
    let whose = if rank.is_empty() { ask.say("ship", &[]) } else { rank_name(&ask.env.texts, ask.lang, &rank) };
    let name = rule.or_else(|| rules.own("", from)).map_or(String::new(), |r| rule_name(ask.env, r, ask.lang));
    let name = if rule.is_some() { name } else { format!("{name} ({})", ask.say("ship", &[])) };
    let mut rows = vec![ask.row("for", whose), ask.row("rule", name), ask.row("from", time::text(from)), ask.row("violations", ask.change(&check))];
    if check["bad_schedules"] != 0 {
        rows.push(ask.row("bad_schedules", ask.people(&check["bad_schedules"])));
    }
    Ok(Plan {
        title: ask.say("apply_rule", &[]),
        rows,
        stamp: stamp(&(rules.uses.get(&rank), rule, send.to_string(), check.to_string())),
        work: Box::new(move |c| {
            edit::rule_apply(ask.app, c, &send)?;
            done(format!("The rule holds from {}. Schedules that break it: {}.", time::text(from), check["bad_schedules"]), json!({ "from": send["from"], "bad_days_before": check["before"], "bad_days_after": check["after"], "bad_schedules": check["bad_schedules"] }))
        }),
    })
}

fn delete_rule<'a>(c: &Connection, ask: Ask<'a>) -> Out<Plan<'a>> {
    let rules = store::rules(c)?;
    let r = ask.args["rule_id"].as_i64().and_then(|id| rules.get(id)).ok_or_else(|| tell(format!("There is no such rule. Read them with {CREW}.")))?.clone();
    if r.key.is_some() {
        return Err(user("error.rule_fixed"));
    }
    if !view::used(&rules, r.id).is_empty() {
        return Err(user("error.rule_used"));
    }
    Ok(Plan {
        title: ask.say("delete_rule", &[]),
        rows: vec![ask.row("rule", r.name.clone())],
        stamp: stamp(&r),
        work: Box::new(move |c| {
            edit::rule_delete(c, &json!({ "id": r.id }))?;
            done(format!("Rule {} is removed.", r.name), json!({ "rule_id": r.id }))
        }),
    })
}
