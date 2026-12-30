//! What an assistant can do here: the same data and actions as the screen, with the same checks. No tool asks a model.
//! What cannot be taken back shows a card first. The card and the work are one plan, made again when it runs: when what it would
//! touch is no longer what the card showed, nothing happens.
use crate::app::App;
use crate::book::{self, Bad, COLORS, Event, Known, List, MOST, MOST_LISTS};
use crate::item::{DAY, Item};
use crate::others::{self, SOURCES};
use crate::rpc::{Fault, Out, Rpc, USER_ERROR, s};
use crate::text::Texts;
use crate::{day, facts, sample};
use chrono::{Datelike, NaiveDate};
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

const VIEW: &str = "calendar_view";
const EDIT: &str = "calendar_edit";
/// Days of one look.
const PERIOD: i64 = 62;
const SHOWN: usize = 300;
/// Events named on a card.
const NAMED: usize = 5;
const FIELDS: [&str; 10] = ["title", "list", "start", "end", "start_time", "end_time", "place", "note", "repeat", "prepares"];

struct Act {
    name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    /// A person approves it on a card.
    asks: bool,
}

const fn act(name: &'static str, does: &'static str, needs: &'static [&'static str], may: &'static [&'static str]) -> Act {
    Act { name, does, needs, may, asks: false }
}

const fn asks(mut a: Act) -> Act {
    a.asks = true;
    a
}

const ACTS: [Act; 8] = [
    act("add", "Adds 1 to 50 events, all or none. An event that is already there (same title, start date and start time) is left out and named in `already_there`.", &["events"], &["allow_duplicate"]),
    act("update", "Changes the given fields of one event. For one that repeats, `only` changes a single occurrence and leaves the rest.", &["id", "set"], &["only"]),
    asks(act("delete", "Removes 1 to 50 events. With one id of an event that repeats, `only` removes a single occurrence.", &["ids"], &["only"])),
    act("show", "Turns a calendar or another place on or off.", &["which", "on"], &[]),
    act("save_list", "Adds a calendar, or changes the name or color of the one in `list`.", &[], &["list", "name", "color"]),
    asks(act("delete_list", "Removes a calendar. Its events are kept and go to the calendar in `to`.", &["list", "to"], &[])),
    act("load_sample", "Fills in made-up events to look around. Refused when the user has any event.", &[], &[]),
    asks(act("clear_sample", "Removes the made-up events and dates. The user's own stay.", &[], &[])),
];

/// An error for the assistant, in plain English.
fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

fn fields() -> Value {
    let time = |about: &str| json!({ "type": ["string", "null"], "description": about });
    let repeat = json!({
        "type": ["object", "null"], "additionalProperties": false, "required": ["every", "unit"], "description": "Null or left out: once.",
        "properties": {
            "every": { "type": "integer", "minimum": 1, "maximum": 99, "description": "2 with `week` is every other week." }, "unit": { "type": "string", "enum": ["day", "week", "month", "year"] },
            "days": { "type": ["array", "null"], "items": { "type": "integer", "minimum": 1, "maximum": 7 }, "description": "Only for `week`: 1 is Monday, 7 is Sunday. Default: the weekday of `start`." },
            "until": { "type": ["string", "null"], "description": "The last day it may come round on, YYYY-MM-DD." },
        },
    });
    json!({
        "title": text("At most 80 characters."), "list": { "type": "integer", "description": "Id of one of the user's calendars, from calendar_view. Default: the one used last." },
        "start": text("First day, YYYY-MM-DD."), "end": text("Last day, that day included. Default: the same day."),
        "start_time": time("HH:MM. Without it, all day."), "end_time": time("HH:MM on the last day. Default: an hour after `start_time`."),
        "place": text("Only when it is known. At most 80 characters."), "note": text("At most 1000 characters."), "repeat": repeat,
        "prepares": { "type": ["string", "null"], "description": "For time set aside for a deadline of another place: its `key` from calendar_view." },
    })
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let acts: Vec<&Act> = ACTS.iter().filter(|a| !outside || !a.asks).collect();
    let ticks = |of: &[&str]| of.iter().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(", ");
    let line = |a: &&Act| {
        let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs {}.", ticks(a.needs)) };
        let may = if a.may.is_empty() { String::new() } else { format!(" May take {}.", ticks(a.may)) };
        format!("- `{}`: {}{needs}{may}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
    };
    let places: Vec<&str> = SOURCES.iter().map(|x| x.id).collect();
    let mut set = fields();
    set.as_object_mut().map(|o| o.remove("prepares"));
    let all = json!({
        "events": { "type": "array", "minItems": 1, "maxItems": MOST, "items": schema(fields(), &["title", "start"]) },
        "allow_duplicate": { "type": "boolean", "description": "Adds events although the same ones are there." },
        "id": { "type": "integer", "description": "`id` of an event, from calendar_view." },
        "ids": { "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": MOST, "description": "`id`s of events, from calendar_view." },
        "only": text("YYYY-MM-DD, the `start` of the one occurrence meant. Without it, every occurrence."),
        "set": schema(set, &[]),
        "which": { "type": ["integer", "string"], "description": format!("The id of a calendar, one of {}, or `all`.", ticks(&places)) },
        "on": { "type": "boolean" },
        "list": { "type": "integer", "description": "Id of a calendar, from calendar_view." },
        "to": { "type": "integer", "description": "Id of the calendar the events go to." },
        "name": text("At most 20 characters, not the name of another calendar."), "color": { "type": "string", "enum": COLORS },
    });
    let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
    for k in acts.iter().flat_map(|a| a.needs.iter().chain(a.may)) {
        props.insert(k.to_string(), all[*k].clone());
    }
    let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
    let does = "Changes the user's calendar. Only their own events: a date of another place is changed where it came from.";
    let mut edit = json!({ "name": EDIT, "description": format!("{does}\n{}", acts.iter().map(line).collect::<Vec<_>>().join("\n")), "inputSchema": schema(Value::Object(props), &["action"]),
        "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() } });
    if !asking.is_empty() {
        edit["ask"] = json!(asking);
    }
    let what = if outside {
        "Only the user's own events: dates of other places can be read only inside the app."
    } else {
        "The user's own events, and the dates of other places that are on: task deadlines, subscription payments, work notes, the class timetable, application deadlines and interviews, invoices to be paid by clients, and posts of the content calendar that are still to go up (`place` is their channels)."
    };
    vec![
        json!({ "name": VIEW, "annotations": { "readOnlyHint": true }, "inputSchema": schema(json!({
                "from": text("First day, YYYY-MM-DD. Default: today."), "to": text("Last day, at most 62 days in all. Default: 6 days after `from`."), "q": text("Only items with these letters in the title."),
            }), &[]),
            "description": format!("What is on the calendar from one day to another, by day. {what} Also which events overlap, the free times from now on (between 09:00 and 21:00, an hour or longer), the user's calendars, the state of each other place, and whether made-up sample events are mixed in (`sample`). At most {SHOWN} items; `more` tells how many were left out.") }),
        edit,
    ]
}

fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

fn a_day(args: &Value, k: &str) -> Out<Option<NaiveDate>> {
    match &args[k] {
        Value::Null => Ok(None),
        v => v.as_str().and_then(day::read).map(Some).ok_or_else(|| tell(format!("`{k}` must be a real day as YYYY-MM-DD, from 2000 to 2099"))),
    }
}

fn shown(i: &Item) -> Value {
    let starts = i.kind == "start";
    let mut v = json!({
        "key": i.key, "id": i.id, "from": i.source, "calendar": i.list, "title": i.title, "start": day::write(i.start), "weekday": day::weekday_name(i.start), "end": day::write(i.end),
        "start_time": i.time.map(|t| t.0).or(i.at.filter(|_| starts)).map(day::write_time), "end_time": i.time.map(|t| day::write_time(t.1)), "by": i.at.filter(|_| !starts).map(day::write_time), "place": i.place,
        "deadline": i.deadline, "repeats": i.repeat, "prepares": i.prepares, "sample": i.sample,
    });
    if let Some(o) = v.as_object_mut() {
        o.retain(|_, x| !x.is_null() && x != "" && x != false);
    }
    v
}

fn view(app: &App, args: &Value, outside: bool) -> Rpc {
    known_fields(args, &["from", "to", "q"], "calendar_view")?;
    let now = app.now();
    let from = a_day(args, "from")?.unwrap_or(now.date());
    let to = a_day(args, "to")?.unwrap_or_else(|| day::plus(from, 6));
    if to < from || day::days(from, to) >= PERIOD {
        return Err(tell(format!("`to` must be the same day as `from` or later, and the period at most {PERIOD} days")));
    }
    let c = app.db()?;
    let off = others::off(&c)?;
    if !outside {
        app.others.read_all(app, &off, from, to);
    }
    let mut items = app.items(&c, from, to)?;
    items.retain(|i| !outside || i.source == "mine");
    items.sort_by(|a, b| a.start.cmp(&b.start).then_with(|| a.order(b, a.start)));
    let lists = book::lists(&c)?;
    let leave = lists.iter().find(|l| l.kind == "leave").map(|l| l.id);
    let overlap = |o: &facts::Overlap| json!({ "date": day::write(o.date), "minutes": o.minutes, "items": o.items.iter().map(|i| json!({ "key": i.key, "title": i.title })).collect::<Vec<_>>() });
    let overlaps: Vec<Value> = facts::overlaps(&items, from, now).iter().map(overlap).collect();
    let slot = |f: &facts::Slot| json!({ "date": day::write(f.date), "weekday": day::weekday_name(f.date), "start": day::write_time(f.start), "end": day::write_time(f.end) });
    let free: Vec<Value> = facts::free(&items, leave, from, to, now).iter().map(slot).collect();
    let q = s(args, "q").to_lowercase();
    items.retain(|i| i.title.to_lowercase().contains(&q));
    let place = |id: &str| {
        let on = !off.contains(&id);
        json!({ "id": id, "state": match app.others.status(id) { _ if !on => "off", "ok" => "ok", "none" => "not installed", _ => "could not be read" }, "only_some": on && app.others.partial(id) })
    };
    let more = items.len().saturating_sub(SHOWN);
    let (events, dates) = sample::count(&c)?;
    let mut result = json!({
        "from": day::write(from), "to": day::write(to), "today": day::write(now.date()), "weekday": day::weekday_name(now.date()), "now": day::write_time(day::minutes(now)),
        "items": items.iter().take(SHOWN).map(shown).collect::<Vec<_>>(), "more": more, "overlaps": overlaps, "free": free,
        "calendars": lists.iter().map(|l| json!({ "id": l.id, "name": l.name, "color": l.color, "on": l.shown, "events": l.n })).collect::<Vec<_>>(),
        "other_places": SOURCES.iter().filter(|_| !outside).map(|x| place(x.id)).collect::<Vec<_>>(), "sample": events + if outside { 0 } else { dates } > 0,
    });
    if outside {
        result["note"] = json!("Only the user's own events. Dates of other places, such as task deadlines, can be read only inside the app.");
    }
    let left = if more > 0 { format!(", {SHOWN} of them shown") } else { String::new() };
    done(format!("{} from {} to {}{left}.", count(items.len(), "item"), day::write(from), day::write(to)), result)
}

fn known_fields(args: &Value, known: &[&str], what: &str) -> Out<()> {
    match args.as_object().into_iter().flatten().find(|(k, _)| !known.contains(&k.as_str())) {
        Some((k, _)) => Err(tell(format!("{what} does not take `{k}`. It takes: {}", known.join(", ")))),
        None => Ok(()),
    }
}

/// The action a call names, once its arguments fit it.
fn act_of(args: &Value) -> Out<&'static Act> {
    let name = args["action"].as_str().unwrap_or_default();
    let act = ACTS.iter().find(|a| a.name == name).ok_or_else(|| tell(format!("`action` must be one of: {}", ACTS.map(|a| a.name).join(", "))))?;
    let takes: Vec<&str> = act.needs.iter().chain(act.may).copied().collect();
    known_fields(args, &[&["action"], takes.as_slice()].concat(), &format!("`{name}`"))?;
    let empty = |v: &Value| v.is_null() || v.as_str().is_some_and(|s| s.trim().is_empty()) || v.as_array().is_some_and(Vec::is_empty) || v.as_object().is_some_and(Map::is_empty);
    match act.needs.iter().find(|k| empty(&args[**k])) {
        Some(k) => Err(tell(format!("`{name}` needs `{k}`"))),
        None => Ok(act),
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

/// The id of an own event. A key of another place gets the way to that place.
fn own_id(v: &Value) -> Out<i64> {
    let given = v.as_str().unwrap_or_default().trim();
    if let Some(place) = others::of_key(given) {
        return Err(tell(format!("`{given}` is a date of another place. It is read only here: change it in {} and the calendar follows. Nothing was done.", place.home)));
    }
    v.as_i64().or_else(|| given.parse().ok()).ok_or_else(|| tell("An event is named by the number in its `id`, from calendar_view. Use `only` for one occurrence. A date of another place has no `id` and cannot be changed here."))
}

fn event(c: &Connection, id: i64, only: Option<NaiveDate>) -> Out<(Event, Option<NaiveDate>)> {
    let e = book::get(c, id).map_err(|_| tell(format!("There is no event {id}. Find it with calendar_view. Nothing was done.")))?;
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
    let given = args["events"].as_array().filter(|a| a.len() <= MOST).ok_or_else(|| tell(format!("`events` must be a list of 1 to {MOST} events")))?;
    let lists = book::lists(c)?;
    let last = book::last_list(c, &lists)?;
    let mut known = Known::load(c)?;
    let (mut events, mut there) = (vec![], vec![]);
    for (n, v) in given.iter().enumerate() {
        let wrong = |why: String| tell(format!("`events[{n}]`: {why}. Nothing was added."));
        if !v.is_object() {
            return Err(wrong("must be an object".into()));
        }
        known_fields(v, &FIELDS, "an event").map_err(|e| wrong(e.1))?;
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
    let id = own_id(&args["id"])?;
    let (e, only) = event(c, id, a_day(args, "only")?)?;
    known_fields(&args["set"], &FIELDS[..FIELDS.len() - 1], "`set`")?;
    if !args["set"].is_object() {
        return Err(tell("`set` must be an object with the fields to change"));
    }
    if only.is_some() && !args["set"]["repeat"].is_null() {
        return Err(tell("One occurrence cannot repeat. Leave out `only` to change how the event repeats, or leave out `repeat`."));
    }
    let lists = book::lists(c)?;
    let new = book::read(&merged(&e, only, &args["set"]), &lists).map_err(|bad| tell(format!("{}. Nothing was changed.", reasons(&bad, &lists))))?;
    let id = book::change(c, id, only, new)?;
    done("Event changed.", json!({ "event": said(&book::get(c, id)?) }))
}

fn show(c: &Connection, args: &Value) -> Rpc {
    let on = args["on"].as_bool().ok_or_else(|| tell("`on` must be true or false"))?;
    let which = args["which"].as_str().and_then(|w| w.trim().parse::<i64>().ok()).map_or(args["which"].clone(), |n| json!(n));
    if !book::show(c, &which, on)? {
        let places: Vec<&str> = SOURCES.iter().map(|x| x.id).collect();
        return Err(tell(format!("`which` must be `all`, one of {}, or the id of a calendar: {}", places.join(", "), names(&book::lists(c)?))));
    }
    done(if on { "Turned on." } else { "Turned off." }, json!({ "which": which, "on": on }))
}

fn a_list<'a>(lists: &'a [List], args: &Value, k: &str) -> Out<&'a List> {
    let id = args[k].as_i64().or_else(|| args[k].as_str()?.trim().parse().ok());
    lists.iter().find(|l| Some(l.id) == id).ok_or_else(|| tell(format!("`{k}` must be the id of a calendar: {}", names(lists))))
}

fn save_list(c: &Connection, args: &Value) -> Rpc {
    let lists = book::lists(c)?;
    let old = if args["list"].is_null() { None } else { Some(a_list(&lists, args, "list")?) };
    let given = |k: &str| args[k].as_str().map(String::from);
    let name = given("name").or(old.map(|l| l.name.clone())).unwrap_or_default();
    let free = || COLORS.iter().find(|x| !lists.iter().any(|l| l.color == **x)).unwrap_or(&COLORS[0]).to_string();
    let color = given("color").or(old.map(|l| l.color.clone())).unwrap_or_else(free);
    if !COLORS.contains(&color.as_str()) {
        return Err(tell(format!("`color` must be one of: {}", COLORS.join(", "))));
    }
    let id = book::save_list(c, old.map(|l| l.id), &name, &color)?.map_err(|bad| tell(reasons(&bad, &lists)))?;
    done("Calendar saved.", json!({ "id": id, "name": name.trim(), "color": color }))
}

fn load_sample(app: &App, c: &Connection) -> Rpc {
    let e = app.env();
    if !sample::load(c, &e.texts, &e.lang, app.now().date())? {
        return Err(tell("The user already has events, so the sample was not added."));
    }
    done("Sample events added. They are made up.", json!({ "added": true }))
}

type Work = Box<dyn FnOnce(&Connection) -> Rpc>;

struct Plan {
    title: String,
    rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    stamp: String,
    work: Work,
}

fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

/// What an action that asks would do now. The card is in `lang`, the language the person reads.
fn plan(act: &Act, c: &Connection, args: &Value, texts: &Texts, lang: &str) -> Out<Plan> {
    let say = |key: &str, vars: &[(&str, String)]| texts.t(lang, key, vars);
    let title = say(&format!("card.{}", act.name), &[]);
    match act.name {
        "delete" => {
            let given = args["ids"].as_array().filter(|a| a.len() <= MOST).ok_or_else(|| tell(format!("`ids` must hold 1 to {MOST} ids")))?;
            let mut ids = given.iter().map(own_id).collect::<Out<Vec<i64>>>()?;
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
        "delete_list" => {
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

fn edit(app: &App, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let act = act_of(args)?;
    if act.asks && outside {
        return Err(tell(format!("`{}` works only in a conversation inside the app, where the user can approve it", act.name)));
    }
    let e = app.env();
    app.change(|c| match act.name {
        "add" => add(c, args),
        "update" => update(c, args),
        "show" => show(c, args),
        "save_list" => save_list(c, args),
        "load_sample" => load_sample(app, c),
        _ => {
            let plan = plan(act, c, args, &e.texts, &e.lang)?;
            match given {
                Some(stamp) if *stamp == json!(plan.stamp) => (plan.work)(c),
                Some(_) => Err(tell("What this would remove changed after the user approved it, so nothing was done. Call it again to show a new card.")),
                None => Err(tell("This needs the user's approval on a card in the app. Nothing was done.")),
            }
        }
    })
}

/// The screen's text keys mean nothing to an assistant.
fn in_english(app: &App, e: Fault) -> Fault {
    if e.1.starts_with("error.") { Fault(e.0, app.env().texts.t("en", &e.1, &[])) } else { e }
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    match name {
        VIEW => view(app, args, outside),
        EDIT => edit(app, args, stamp, outside),
        _ => Err(tell(format!("unknown tool: {name}"))),
    }
    .map_err(|e| in_english(app, e))
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    if name != EDIT {
        return Err(tell(format!("unknown tool: {name}")));
    }
    let act = act_of(args)?;
    if !act.asks {
        return Ok(json!({ "title": "", "rows": [], "stamp": "" }));
    }
    let plan = plan(act, &app.db()?, args, &app.env().texts, lang).map_err(|e| in_english(app, e))?;
    let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
    Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
}
