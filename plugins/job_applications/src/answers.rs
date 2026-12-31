//! What the tools read, at most so much at once that an assistant can take it in.
use crate::acts::{at, done};
use crate::app::App;
use crate::board::{self, Book, holds};
use crate::rpc::{Out, Rpc};
use crate::shape::tell;
use crate::store::{self, Card, Done, Event, Stop, Store, list as items};
use crate::tools::OWN;
use crate::{day, exchange, sample};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

pub const FOUND: usize = 100;
pub const READ_AT_ONCE: usize = 5;
pub const QUESTIONS_AT_ONCE: usize = 20;
pub const EVENTS_AT_ONCE: usize = 100;
pub const EXPERIENCES_SHOWN: usize = 30;
pub const MATERIALS_TOP: usize = 30;

fn part<T>(all: Vec<T>, args: &Value, most: usize) -> (Vec<T>, usize) {
    let skip = args["skip"].as_u64().and_then(|n| usize::try_from(n).ok()).unwrap_or(0);
    let more = all.len().saturating_sub(skip.saturating_add(most));
    (all.into_iter().skip(skip).take(most).collect(), more)
}

/// Whether `id` is among the ids given under `k`, or none are given.
fn among(args: &Value, k: &str, id: i64) -> bool {
    args[k].as_array().is_none_or(|ids| ids.iter().any(|x| *x == id))
}

pub fn find(app: &App, args: &Value) -> Rpc {
    let word = |k: &str| args[k].as_str().unwrap_or_default();
    if args["trash"] == true {
        if ["text", "stage", "season"].iter().any(|k| !args[*k].is_null()) {
            return Err(tell("`trash` cannot be asked for together with the others"));
        }
        app.expire()?;
        return app.look(|s| {
            let cards = board::trash(s)?;
            done(format!("{} applications in the trash.", cards.len()), json!({ "cards": cards }))
        });
    }
    let (stage, season) = (word("stage"), word("season"));
    let half = season.split_once('-').is_some_and(|(year, half)| year.len() == 4 && year.parse::<u16>().is_ok() && ["1", "2"].contains(&half));
    if !season.is_empty() && !half {
        return Err(tell("`season` must be a year and a half of it, such as 2026-2"));
    }
    app.look(|s| {
        let view = Book::read(s)?.view(season, word("text"));
        let mut cards: Vec<Value> = items(&view, "columns").iter().flat_map(|c| items(c, "cards")).filter(|c| stage.is_empty() || c["stage"] == stage || c["column"] == stage).cloned().collect();
        let more = cards.len().saturating_sub(FOUND);
        cards.truncate(FOUND);
        for card in cards.iter_mut().filter_map(Value::as_object_mut) {
            card.remove("column");
            card.remove("stage_at");
        }
        let columns: Map<String, Value> = items(&view, "columns").iter().map(|c| (c["key"].as_str().unwrap_or_default().to_string(), json!(items(c, "cards").len()))).collect();
        let told = format!("{} applications found{}.", cards.len(), if more > 0 { format!(", {more} more left out: narrow it down") } else { String::new() });
        done(told, json!({ "now": s.now.format("%Y-%m-%dT%H:%M").to_string(), "cards": cards, "more": more, "todo": view["todo"], "columns": columns, "rates": view["rates"],
            "seasons": view["seasons"], "trash": s.trashed()?.len(), "sample": sample::count(s)? != (0, 0) }))
    })
}

pub fn read(s: &Store, args: &Value) -> Done<Value> {
    let (mut found, mut missing) = (vec![], vec![]);
    for id in store::ids(&args["ids"]) {
        let mut card = match board::full(s, id) {
            Ok(card) => card,
            Err(Stop::Reply(_)) => {
                missing.push(id);
                continue;
            }
            Err(e) => return Err(e),
        };
        if args["source"] != true {
            card["source"] = json!(if card["source"].is_null() { "none" } else { "kept: ask with `source`" });
        }
        found.push(card);
    }
    let mut told = format!("{} applications read.", found.len());
    if !missing.is_empty() {
        told += &format!(" No application with id {}.", missing.iter().map(i64::to_string).collect::<Vec<_>>().join(", "));
    }
    done(told, json!({ "cards": found, "missing": missing }))
}

pub fn questions(s: &Store, args: &Value) -> Done<Value> {
    let (text, status) = (args["text"].as_str().unwrap_or_default(), args["status"].as_str().unwrap_or_default());
    let fits = |q: &Value| {
        let of = |k: &str| q[k].as_str().unwrap_or_default();
        (status.is_empty() || q["status"] == status || (status == "open" && q["status"] != "done")) && holds(&format!("{}\n{}\n{}", of("company"), of("text"), of("answer")), text)
    };
    let all = board::questions(s, |card| among(args, "card_ids", card.id))?;
    let found = all.into_iter().filter(|q| among(args, "ids", q["id"].as_i64().unwrap_or(0)) && fits(q)).collect();
    let (mut rows, more) = part(found, args, QUESTIONS_AT_ONCE);
    for q in &mut rows {
        let id = q["id"].as_i64().unwrap_or(0);
        q["draft"] = board::draft(s, &s.question(id)?.0)?;
        q["versions"] = q["history"].take();
        if let Some(o) = q.as_object_mut() {
            o.remove("history");
        }
        if args["history"] == true {
            q["history"] = json!(s.history(id)?);
        }
    }
    done(format!("{} questions, {more} more.", rows.len()), json!({ "questions": rows, "more": more, "sample": sample::count(s)?.0 > 0 }))
}

fn day_of(args: &Value, k: &str) -> Out<Option<String>> {
    let read = |v: &str| day::read(v).map(day::write).ok_or_else(|| tell(format!("`{k}` must be a real day as YYYY-MM-DD")));
    args[k].as_str().map(read).transpose()
}

pub fn events(s: &Store, args: &Value) -> Done<Value> {
    let (from, to, text) = (day_of(args, "from")?, day_of(args, "to")?, args["text"].as_str().unwrap_or_default());
    if from.is_some() && to.is_some() && from > to {
        return Err(tell("`to` must be the same day as `from` or later").into());
    }
    let cards: HashMap<i64, Card> = s.cards()?.into_iter().filter(|c| among(args, "card_ids", c.id)).map(|c| (c.id, c)).collect();
    let fits = |e: &Event, c: &Card| {
        from.as_ref().is_none_or(|d| e.date >= *d) && to.as_ref().is_none_or(|d| e.date <= *d) && (args["kind"].is_null() || args["kind"] == e.kind) && holds(&format!("{}\n{}\n{}", c.name(), e.title, e.note), text)
    };
    let mut found: Vec<(Event, &Card)> = s.events(None)?.into_iter().filter_map(|e| cards.get(&e.card_id).map(|c| (e, c))).filter(|(e, c)| fits(e, c)).collect();
    found.sort_by(|(a, _), (b, _)| (&a.date, &a.time, a.id).cmp(&(&b.date, &b.time, b.id)));
    let (rows, more) = part(found, args, EVENTS_AT_ONCE);
    let row = |(e, c): &(Event, &Card)| {
        let mut v = board::event_json(e, s.now);
        for (k, x) in [("company", json!(c.company)), ("role", json!(c.role)), ("sample", json!(c.sample))] {
            v[k] = x;
        }
        v
    };
    done(format!("{} dates, {more} more.", rows.len()), json!({ "events": rows.iter().map(row).collect::<Vec<_>>(), "more": more }))
}

pub fn experiences(s: &Store, args: &Value) -> Done<Value> {
    let (text, tag) = (args["text"].as_str().unwrap_or_default(), args["tag"].as_str());
    let all = s.experiences()?.into_iter().filter(|e| among(args, "ids", e.id) && tag.is_none_or(|t| e.tags.iter().any(|x| x == t)) && board::has(e, text)).collect();
    let (rows, more) = part(all, args, EXPERIENCES_SHOWN);
    done(format!("{} experiences, {more} more.", rows.len()), json!({ "experiences": rows.iter().map(store::Experience::json).collect::<Vec<_>>(), "more": more }))
}

pub fn materials(s: &Store, args: &Value) -> Done<Value> {
    let rows = at("`question_id`", board::materials(s, args["question_id"].as_i64(), args["text"].as_str().unwrap_or_default(), MATERIALS_TOP))?;
    done(format!("{} found.", rows.len()), json!({ "rows": rows, "sample": sample::count(s)? != (0, 0) }))
}

pub fn from_resume(app: &App) -> Rpc {
    let mut seen = exchange::careers(app)?;
    app.look(|s| {
        let Some(rows) = seen["rows"].as_array_mut() else {
            return done("The Resume plugin is not there, or it has no jobs to take.", json!({ "careers": [] }));
        };
        for row in rows.iter_mut() {
            row["taken"] = json!(s.taken(exchange::PLUGIN, row["id"].as_str().unwrap_or_default())?);
        }
        done(format!("{} jobs.", rows.len()), json!({ "careers": rows.clone(), "read_on": seen["read_on"] }))
    })
}

pub fn given_away(s: &Store, name: &str) -> Done<Value> {
    let (key, all) = if name == OWN { ("experiences", exchange::experiences(s)?) } else { ("dates", exchange::dates(s)?) };
    done(format!("{} {key}.", items(&all, key).len()), all)
}
