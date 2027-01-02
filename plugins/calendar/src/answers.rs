//! What the tools that only read answer.
use crate::app::App;
use crate::book::{self, Event, List};
use crate::item::Item;
use crate::others::{self, SOURCES};
use crate::rpc::{Out, Rpc, s};
use crate::shape::tell;
use crate::{day, db, facts, sample};
use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::{Value, json};

/// Days of one look.
const PERIOD: i64 = 62;
pub const SHOWN: usize = 300;
/// Events with everything about them, in one answer.
pub const FOUND: usize = 100;

pub fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

pub fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

pub fn a_day(args: &Value, k: &str) -> Out<Option<NaiveDate>> {
    match &args[k] {
        Value::Null => Ok(None),
        v => v.as_str().and_then(day::read).map(Some).ok_or_else(|| tell(format!("`{k}` must be a real day as YYYY-MM-DD, from 2000 to 2099"))),
    }
}

pub fn shown(i: &Item) -> Value {
    let starts = i.kind == "start";
    let mut v = json!({
        "key": i.key, "id": i.id, "from": i.source, "calendar": i.list, "title": i.title, "start": day::write(i.start), "weekday": day::weekday_name(i.start), "end": day::write(i.end),
        "start_time": i.time.map(|t| t.0).or(i.at.filter(|_| starts)).map(day::write_time), "end_time": i.time.map(|t| day::write_time(t.1)), "by": i.at.filter(|_| !starts).map(day::write_time), "place": i.place,
        "deadline": i.deadline, "repeats": i.repeat, "prepares": i.prepares, "sample": i.sample,
    });
    without_empty(&mut v);
    v
}

fn without_empty(v: &mut Value) {
    if let Some(o) = v.as_object_mut() {
        o.retain(|_, x| !x.is_null() && x != "" && x != false && x != &json!([]));
    }
}

pub fn view(app: &App, args: &Value, outside: bool) -> Rpc {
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
        "calendars": lists.iter().map(calendar).collect::<Vec<_>>(),
        "other_places": SOURCES.iter().filter(|_| !outside).map(|x| place(x.id)).collect::<Vec<_>>(), "sample": events + if outside { 0 } else { dates } > 0,
    });
    if outside {
        result["note"] = json!("Only the user's own events. Dates of other places, such as task deadlines, can be read only inside the app.");
    }
    let left = if more > 0 { format!(", {SHOWN} of them shown") } else { String::new() };
    done(format!("{} from {} to {}{left}.", count(items.len(), "item"), day::write(from), day::write(to)), result)
}

fn calendar(l: &List) -> Value {
    json!({ "id": l.id, "name": l.name, "color": l.color, "on": l.shown, "events": l.n })
}

/// An event as it was written: one row, however often it comes round.
fn written(e: &Event) -> Value {
    let mut v = e.json();
    v["calendar"] = v["list"].take();
    v["taken_out"] = json!(e.skip.iter().map(|d| day::write(*d)).collect::<Vec<_>>());
    without_empty(&mut v);
    v
}

/// The person's own events, those of calendars that are off too.
pub fn events(c: &Connection, args: &Value) -> Rpc {
    let (from, to) = (a_day(args, "from")?, a_day(args, "to")?);
    let (first, last) = (from.unwrap_or(day::FIRST), to.unwrap_or(day::LAST));
    if first > last {
        return Err(tell("`to` must be the same day as `from` or later"));
    }
    let q = s(args, "q").to_lowercase();
    let ids = args["ids"].as_array();
    let fits = |e: &Event| {
        ids.is_none_or(|ids| ids.contains(&json!(e.id)))
            && (args["list"].is_null() || args["list"] == json!(e.list))
            && [&e.title, &e.place, &e.note].iter().any(|t| t.to_lowercase().contains(&q))
            && ((from, to) == (None, None) || !e.starts(first.max(e.start), last).is_empty())
    };
    let mut found = book::all(c)?;
    found.retain(fits);
    let skip = args["skip"].as_u64().unwrap_or(0) as usize;
    let more = found.len().saturating_sub(skip).saturating_sub(FOUND);
    let rows: Vec<Value> = found.iter().skip(skip).take(FOUND).map(written).collect();
    done(format!("{} found, {} here.", count(found.len(), "event"), rows.len()), json!({ "events": rows, "more": more }))
}

pub fn lists(c: &Connection) -> Rpc {
    let lists = book::lists(c)?;
    let off = others::off(c)?;
    let places: Vec<Value> = SOURCES.iter().map(|x| json!({ "id": x.id, "on": !off.contains(&x.id), "changed_in": x.home })).collect();
    let result = json!({ "calendars": lists.iter().map(calendar).collect::<Vec<_>>(), "used_last": book::last_list(c, &lists)?, "other_places": places, "screen": db::setting(c, "view")?.as_str().unwrap_or("month") });
    done(format!("{}.", count(lists.len(), "calendar")), result)
}
