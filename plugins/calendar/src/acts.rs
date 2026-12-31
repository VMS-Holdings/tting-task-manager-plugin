//! What the tools that change something do. What cannot be taken back is a plan: the card and the work are made from the same one,
//! again when it runs, and when what it would touch is no longer what the card showed, nothing happens.
use crate::app::App;
use crate::answers::{a_day, count, done, shown};
use crate::book::{self, Bad, COLORS, Event, Known, List, MOST_LISTS};
use crate::item::{DAY, Item};
use crate::others::{self, SOURCES};
use crate::rpc::{Out, Rpc};
use crate::shape::tell;
use crate::text::Texts;
use crate::tools::{EDIT, EDIT_LIST, SAMPLE, SETTINGS};
use crate::{day, sample};
use chrono::{Datelike, NaiveDate};
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

/// Events named on a card.
const NAMED: usize = 5;

/// What needs no card.
pub fn run(app: &App, c: &Connection, tool: &str, action: &str, args: &Value) -> Rpc {
    match (tool, action) {
        (EDIT, "add") => add(c, args),
        (EDIT, _) => update(c, args),
        (EDIT_LIST, _) => save_list(c, args),
        (SETTINGS, _) => show_places(c, args),
        (SAMPLE, _) => load_sample(app, c),
        _ => Err(tell(format!("unknown tool: {tool}"))),
    }
}

/// Which box is wrong and what it can be.
fn reasons(bad: &Bad, lists: &[List]) -> String {
    let one = |(k, key): (&String, &Value)| match key.as_str().unwrap_or_default() {
        "bad.title" => "`title` must not be empty".into(),
        "bad.title_long" => "`title` must be at most 80 characters".into(),
        "bad.list" => format!("`list` must be the id of a calendar: {}", names(lists)),
        "bad.date" | "bad.date_range" => format!("`{k}` must be a real day as YYYY-MM-DD, from 2000 to 2099"),
        "bad.time" => format!("`{k}` must be HH:MM from 00:00 to 23:59. Leave out both times for an event of the whole day"),
        "bad.end_before" => "the end must be after the start. For an event past midnight, `end` is the next day".into(),
        "bad.too_long" => "`end` must be at most 366 days after `start`".into(),
        "bad.place" => "`place` must be at most 80 characters".into(),
        "bad.note" => "`note` must be at most 1000 characters".into(),
        "bad.every" => "`repeat` needs `every` from 1 to 99 and `unit`: day, week, month or year".into(),
        "bad.days" => "`repeat.days` must hold numbers from 1 (Monday) to 7 (Sunday)".into(),
        "bad.until" => "`repeat.until` must be a day as YYYY-MM-DD, not before the first time the event is on".into(),
        "bad.list_name" => "`name` must not be empty".into(),
        "bad.list_long" => "`name` must be at most 20 characters".into(),
        "bad.list_same" => format!("another calendar has this `name`. There are: {}", names(lists)),
        "bad.list_most" => format!("there can be at most {MOST_LISTS} calendars"),
        other => format!("`{k}`: {other}"),
    };
    bad.iter().map(one).collect::<Vec<_>>().join("; ")
}

fn names(lists: &[List]) -> String {
    lists.iter().map(|l| format!("{} ({})", l.id, l.name)).collect::<Vec<_>>().join(", ")
}

/// A key of another place gets the way to that place instead of being told that it is no number.
pub fn elsewhere(args: &Value) -> Out<()> {
    let keys = args["ids"].as_array().into_iter().flatten().chain([&args["id"]]).filter_map(Value::as_str);
    match keys.filter_map(|k| Some((k, others::of_key(k.trim())?))).next() {
        Some((key, place)) => Err(tell(format!("`{key}` is a date of another place. It is read only here: change it in {} and the calendar follows. Nothing was done.", place.home))),
        None => Ok(()),
    }
}

fn number(v: &Value) -> i64 {
    v.as_i64().unwrap_or(0)
}

/// Days only go with weeks. The screen has no box for them otherwise.
fn repeats(v: &Value) -> Out<()> {
    let wrong = v["unit"] != "week" && v["days"].as_array().is_some_and(|d| !d.is_empty());
    if wrong { Err(tell("`repeat.days` goes only with the unit `week`")) } else { Ok(()) }
}

fn event(c: &Connection, id: i64, only: Option<NaiveDate>) -> Out<(Event, Option<NaiveDate>)> {
    let e = book::get(c, id).map_err(|_| tell(format!("There is no event {id}. Find it with calendar_events. Nothing was done.")))?;
    if let Some(d) = only.filter(|d| !e.starts_on(*d)) {
        return Err(tell(format!("Event {id} does not start on {}. `only` must be the `start` of one of its occurrences, from calendar_view. Nothing was done.", day::write(d))));
    }
    let only = only.filter(|_| e.repeat.is_some());
    Ok((e, only))
}

/// Puts the end `minutes` after the start.
fn end_after(v: &mut Value, minutes: i64) {
    if let (Some(d), Some(t)) = (v["start"].as_str().and_then(day::read), v["start_time"].as_str().and_then(day::read_time)) {
        v["end"] = json!(day::write(day::plus(d, (t + minutes).div_euclid(DAY))));
        v["end_time"] = json!(day::write_time(t + minutes));
    }
}

/// An event to add, with what may be left out filled in.
fn filled(v: &Value, list: Option<i64>) -> Value {
    let mut out = v.clone();
    if v["list"].is_null() {
        out["list"] = json!(list);
    }
    if v["end"].is_null() {
        out["end"] = v["start"].clone();
    }
    if v["end_time"].is_null() && (v["end"].is_null() || v["end"] == v["start"]) {
        end_after(&mut out, 60);
    }
    out
}

/// The event with the given fields in place. When only the start moves, the end follows.
fn merged(e: &Event, only: Option<NaiveDate>, set: &Value) -> Value {
    let mut v = e.json();
    let length = day::days(e.start, e.end);
    let lasts = e.time.map_or(60, |(a, b)| length * DAY + b - a);
    if let Some(d) = only {
        v["repeat"] = Value::Null;
        v["start"] = json!(day::write(d));
        v["end"] = json!(day::write(day::plus(d, length)));
    }
    for (k, x) in set.as_object().into_iter().flatten() {
        v[k] = x.clone();
    }
    let given = |k: &str| !set[k].is_null();
    if let Some(d) = set["start"].as_str().and_then(day::read) {
        if !given("end") {
            v["end"] = json!(day::write(day::plus(d, length)));
        }
        if only.is_none() && set.get("repeat").is_none() && v["repeat"]["days"] == json!([day::weekday(e.start)]) {
            v["repeat"]["days"] = json!([day::weekday(d)]);
        }
    }
    if set.get("start_time").is_some_and(Value::is_null) {
        v["end_time"] = Value::Null;
    } else if given("start_time") && !given("end_time") && !given("end") {
        end_after(&mut v, lasts);
    }
    v
}

fn said(e: &Event) -> Value {
    let first = e.first().unwrap_or(e.start);
    shown(&Item::own(e, first))
}

fn add(c: &Connection, args: &Value) -> Rpc {
    let given = args["events"].as_array().map(Vec::as_slice).unwrap_or_default();
    let lists = book::lists(c)?;
    let last = book::last_list(c, &lists)?;
    let mut known = Known::load(c)?;
    let (mut events, mut there) = (vec![], vec![]);
    for (n, v) in given.iter().enumerate() {
        let wrong = |why: String| tell(format!("`events[{n}]`: {why}. Nothing was added."));
        repeats(&v["repeat"]).map_err(|e| wrong(e.1))?;
        let mut e = book::read(&filled(v, last), &lists).map_err(|bad| wrong(reasons(&bad, &lists)))?;
        if !v["prepares"].is_null() {
            let key = v["prepares"].as_str().unwrap_or_default();
            if !others::of_key(key).is_some_and(|x| x.deadlines) {
                let of: Vec<&str> = SOURCES.iter().filter(|x| x.deadlines).map(|x| x.id).collect();
                return Err(wrong(format!("`prepares` must be the `key` of a deadline from calendar_view, of one of: {}", of.join(", "))));
            }
            e.prepares = Some(key.into());
        }
        if known.has(&e) && args["allow_duplicate"] != true {
            there.push(said(&e));
            continue;
        }
        known.learn(&e);
        events.push(e);
    }
    if events.is_empty() {
        return done("Nothing was added: every event is already there.", json!({ "added": [], "already_there": there }));
    }
    let (ids, _) = book::add(c, events)?;
    let added = ids.iter().map(|id| Ok(said(&book::get(c, *id)?))).collect::<Out<Vec<Value>>>()?;
    let left = if there.is_empty() { String::new() } else { format!(" {} already there.", there.len()) };
    done(format!("{} added.{left}", count(added.len(), "event")), json!({ "added": added, "already_there": there }))
}

fn update(c: &Connection, args: &Value) -> Rpc {
    let id = number(&args["id"]);
    let (e, only) = event(c, id, a_day(args, "only")?)?;
    if args["set"].as_object().is_none_or(Map::is_empty) {
        return Err(tell("`set` must hold the fields to change"));
    }
    repeats(&args["set"]["repeat"])?;
    if only.is_some() && !args["set"]["repeat"].is_null() {
        return Err(tell("One occurrence cannot repeat. Leave out `only` to change how the event repeats, or leave out `repeat`."));
    }
    let lists = book::lists(c)?;
    let new = book::read(&merged(&e, only, &args["set"]), &lists).map_err(|bad| tell(format!("{}. Nothing was changed.", reasons(&bad, &lists))))?;
    let id = book::change(c, id, only, new)?;
    done("Event changed.", json!({ "event": said(&book::get(c, id)?) }))
}

fn show_places(c: &Connection, args: &Value) -> Rpc {
    for place in args["places"].as_array().into_iter().flatten() {
        book::show(c, place, args["on"] == true)?;
    }
    let off = others::off(c)?;
    let places: Vec<Value> = SOURCES.iter().map(|x| json!({ "id": x.id, "on": !off.contains(&x.id) })).collect();
    done(if args["on"] == true { "Turned on." } else { "Turned off." }, json!({ "other_places": places }))
}

fn a_list<'a>(lists: &'a [List], args: &Value, k: &str) -> Out<&'a List> {
    lists.iter().find(|l| json!(l.id) == args[k]).ok_or_else(|| tell(format!("`{k}` must be the id of a calendar: {}", names(lists))))
}

fn save_list(c: &Connection, args: &Value) -> Rpc {
    let lists = book::lists(c)?;
    let old = if args["list"].is_null() { None } else { Some(a_list(&lists, args, "list")?) };
    if old.is_some() && ["name", "color", "on"].iter().all(|k| args[*k].is_null()) {
        return Err(tell("`update` needs `name`, `color` or `on` besides `list`"));
    }
    let given = |k: &str| args[k].as_str().map(String::from);
    let name = given("name").or(old.map(|l| l.name.clone())).unwrap_or_default();
    let free = || COLORS.iter().find(|x| !lists.iter().any(|l| l.color == **x)).unwrap_or(&COLORS[0]).to_string();
    let color = given("color").or(old.map(|l| l.color.clone())).unwrap_or_else(free);
    let id = book::save_list(c, old.map(|l| l.id), &name, &color)?.map_err(|bad| tell(reasons(&bad, &lists)))?;
    let on = args["on"].as_bool().unwrap_or(old.is_none_or(|l| l.shown));
    book::show(c, &json!(id), on)?;
    done("Calendar saved.", json!({ "id": id, "name": name.trim(), "color": color, "on": on }))
}

fn load_sample(app: &App, c: &Connection) -> Rpc {
    let e = app.env();
    if !sample::load(c, &e.texts, &e.lang, app.now().date())? {
        return Err(tell("The user already has events, so the sample was not added."));
    }
    done("Sample events added. They are made up.", json!({ "added": true }))
}

type Work = Box<dyn FnOnce(&Connection) -> Rpc>;

pub struct Plan {
    pub title: String,
    pub rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    pub stamp: String,
    pub work: Work,
}

fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

/// What an action that asks would do now. The card is in `lang`, the language the person reads.
pub fn plan(tool: &str, c: &Connection, args: &Value, texts: &Texts, lang: &str) -> Out<Plan> {
    let say = |key: &str, vars: &[(&str, String)]| texts.t(lang, key, vars);
    match tool {
        EDIT => {
            let title = say("card.delete", &[]);
            let mut ids: Vec<i64> = args["ids"].as_array().into_iter().flatten().map(number).collect();
            ids.sort_unstable();
            ids.dedup();
            let only = a_day(args, "only")?;
            if only.is_some() && ids.len() != 1 {
                return Err(tell("`only` works with one id at a time"));
            }
            let mut found = ids.iter().map(|id| event(c, *id, only)).collect::<Out<Vec<(Event, Option<NaiveDate>)>>>()?;
            found.sort_by_key(|(e, _)| (e.start, e.time, e.id));
            let date = |d: NaiveDate| say("card.date", &[("y", d.year().to_string()), ("m", d.month().to_string()), ("d", d.day().to_string())]);
            let line = |(e, only): &(Event, Option<NaiveDate>)| {
                let when = match only {
                    Some(d) => say("card.only", &[("date", date(*d))]),
                    None if e.end > e.start => say("when.range", &[("from", date(e.start)), ("to", date(e.end))]),
                    None => date(e.start),
                };
                let whole = (e.repeat.is_some() && only.is_none()).then(|| say("card.whole", &[]));
                [Some(e.title.clone()), Some(when), whole].into_iter().flatten().collect::<Vec<_>>().join(" · ")
            };
            let mut lines: Vec<String> = found.iter().take(NAMED).map(line).collect();
            if found.len() > NAMED {
                lines.push(say("card.more", &[("n", (found.len() - NAMED).to_string())]));
            }
            let rows = vec![(say("card.count", &[]), found.len().to_string()), (say("card.which", &[]), lines.join("\n"))];
            let stamp = stamp(&found);
            let work: Work = Box::new(move |c| {
                for (e, only) in &found {
                    book::delete(c, e.id, *only)?;
                }
                let what = if only.is_some() { "occurrence" } else { "event" };
                done(format!("{} removed.", count(found.len(), what)), json!({ "removed": ids, "only": only.map(day::write) }))
            });
            Ok(Plan { title, rows, stamp, work })
        }
        EDIT_LIST => {
            let title = say("card.delete_list", &[]);
            let lists = book::lists(c)?;
            if lists.len() < 2 {
                return Err(tell("This is the only calendar, so it cannot be removed."));
            }
            let (from, to) = (a_list(&lists, args, "list")?.clone(), a_list(&lists, args, "to")?.clone());
            if from.id == to.id {
                return Err(tell("`to` must be another calendar than `list`"));
            }
            let rows = vec![(say("card.name", &[]), from.name.clone()), (say("card.moves", &[]), from.n.to_string()), (say("card.to", &[]), to.name.clone())];
            let stamp = stamp(&(from.id, &from.name, from.n, to.id, &to.name));
            let work: Work = Box::new(move |c| done("Calendar removed.", json!({ "removed": from.id, "moved": book::delete_list(c, from.id, to.id)?, "to": to.id })));
            Ok(Plan { title, rows, stamp, work })
        }
        _ => {
            let title = say("card.clear_sample", &[]);
            let (events, dates) = sample::count(c)?;
            if events + dates == 0 {
                return Err(tell("There is no sample to remove."));
            }
            let rows = vec![(say("card.events", &[]), events.to_string()), (say("card.dates", &[]), dates.to_string())];
            let work: Work = Box::new(|c| done("Sample removed.", json!({ "removed": sample::clear(c)? })));
            Ok(Plan { title, rows, stamp: stamp(&(book::samples(c)?, dates)), work })
        }
    }
}
