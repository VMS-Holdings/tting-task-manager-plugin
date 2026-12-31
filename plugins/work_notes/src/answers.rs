//! What the tools that only read answer.
use crate::acts::done;
use crate::app::App;
use crate::notes::{self, Book, Note, Task};
use crate::rpc::{Out, Rpc, ids, opt};
use crate::shape::tell;
use crate::tools::FIND;
use crate::{day, find, sample};
use rusqlite::Connection;
use serde_json::{Value, json};

pub const FOUND: usize = 50;
pub const FOUND_TASKS: usize = 200;

/// Properties of a note with its body, and its tasks as the tools show them.
pub fn shown(book: &Book, n: &Note, full: bool) -> Value {
    let mut v = json!({ "id": n.id, "title": n.title, "kind": n.kind, "date": n.date, "people": n.people, "tags": n.tags, "summary": n.summary, "sample": n.sample });
    if full {
        v["body"] = json!(n.body);
    } else {
        v["tasks"] = book.progress(n.id);
    }
    v
}

fn day_of(args: &Value, k: &str) -> Out<Option<String>> {
    opt(args, k).map(|d| day::read(&d).map(day::write).ok_or_else(|| tell(format!("`{k}` must be a real day as YYYY-MM-DD")))).transpose()
}

fn page(rows: &mut Vec<Value>, args: &Value, most: usize) -> usize {
    let skip = usize::try_from(args["skip"].as_i64().unwrap_or(0)).unwrap_or(0).min(rows.len());
    rows.drain(..skip);
    let more = rows.len().saturating_sub(most);
    rows.truncate(most);
    more
}

pub fn find_notes(app: &App, c: &Connection, args: &Value) -> Rpc {
    let (today, bin) = (app.today(), args["in_trash"] == true);
    let book = if bin { Book::of_trash(c, today)? } else { Book::read(c, today)? };
    let (kind, tag, person) = (opt(args, "kind"), opt(args, "tag").map(|t| find::low(t.trim_start_matches('#'))), opt(args, "person").map(|p| find::low(&p)));
    let (from, to) = (day_of(args, "from")?, day_of(args, "to")?);
    if from.is_some() && to.is_some() && from > to {
        return Err(tell("`from` is after `to`"));
    }
    let fits = |n: &Note| {
        kind.as_ref().is_none_or(|k| *k == n.kind)
            && tag.as_ref().is_none_or(|t| n.tags.iter().any(|x| find::low(x) == *t))
            && person.as_ref().is_none_or(|p| n.people.iter().any(|x| find::low(x) == *p))
            && from.as_ref().is_none_or(|d| n.date >= *d)
            && to.as_ref().is_none_or(|d| n.date <= *d)
    };
    let words = find::words(args["text"].as_str().unwrap_or_default());
    let hits = if words.is_empty() { book.notes.iter().map(|n| json!({ "id": n.id })).collect() } else { find::hits(c, &book, &words)? };
    let mut rows = vec![];
    for hit in &hits {
        let Some(n) = book.note(hit["id"].as_i64()).filter(|n| fits(n)) else { continue };
        let mut row = shown(&book, n, false);
        if bin {
            row["days_left"] = json!(notes::left(n, today));
        }
        if !words.is_empty() {
            row["line"] = hit["line"].clone();
            row["in_source"] = hit["in_source"].clone();
        }
        rows.push(row);
    }
    let more = page(&mut rows, args, FOUND);
    let said = format!("{} notes found{}.", rows.len(), if more > 0 { format!(", {more} more after them: take them with `skip`") } else { String::new() });
    done(said, json!({ "today": day::write(book.today), "notes": rows, "more": more, "tags": book.tags().iter().map(|t| &t.0).collect::<Vec<_>>(), "sample": sample::count(c)? != (0, 0) }))
}

pub fn read_notes(app: &App, c: &Connection, args: &Value) -> Rpc {
    let ids = ids(args);
    let (mut found, mut missing) = (vec![], vec![]);
    for id in ids {
        let Some(mut n) = notes::whole(c, id, app.today())? else {
            missing.push(id);
            continue;
        };
        n["tasks"] = n["items"].take();
        if let Some(o) = n.as_object_mut() {
            ["items", "links", "created_at", "updated_at"].iter().for_each(|k| drop(o.remove(*k)));
            if args["source"] != true {
                o.remove("source");
            }
        }
        found.push(n);
    }
    let trashed = found.iter().filter(|n| !n["trashed_on"].is_null()).count();
    let mut said = format!("{} notes read.", found.len());
    if trashed > 0 {
        said += &format!(" {trashed} of them in the trash.");
    }
    if !missing.is_empty() {
        said += &format!(" No note with id {}.", missing.iter().map(i64::to_string).collect::<Vec<_>>().join(", "));
    }
    done(said, json!({ "notes": found, "missing": missing }))
}

pub fn find_tasks(app: &App, c: &Connection, args: &Value) -> Rpc {
    let book = Book::read(c, app.today())?;
    let (status, due) = (opt(args, "status"), opt(args, "due"));
    let owner = args["owner"].as_str().map(find::low);
    let words = find::words(args["text"].as_str().unwrap_or_default());
    let note = args["note_id"].as_i64();
    if note.is_some() && book.note(note).is_none() {
        return Err(tell(format!("There is no note {} outside the trash. Take the id from {FIND}.", args["note_id"])));
    }
    let fits = |t: &&Task| {
        status.as_ref().is_none_or(|x| *x == t.status)
            && owner.as_ref().is_none_or(|x| *x == find::low(&t.owner))
            && due.as_ref().is_none_or(|x| book.is_due(t, x))
            && (note.is_none() || t.note_id == note)
            && words.iter().all(|w| find::low(&t.text).contains(w.as_str()))
    };
    let found: Vec<&Task> = book.tasks.iter().filter(fits).collect();
    let sum = book.sum(&found);
    let mut rows: Vec<Value> = found.iter().map(|t| book.task_row(t)).collect();
    let more = page(&mut rows, args, FOUND_TASKS);
    let said = format!("{} tasks, {} done, {} late{}.", sum["n"], sum["done"], sum["late"], if more > 0 { format!("; {more} more after these: take them with `skip`") } else { String::new() });
    done(said, json!({ "today": day::write(book.today), "count": sum["n"], "percent_done": sum["percent"], "late": sum["late"], "tasks": rows, "more": more, "sample": sample::count(c)? != (0, 0) }))
}

pub fn due_tasks(app: &App, c: &Connection) -> Rpc {
    let book = Book::read(c, app.today())?;
    let open = book.tasks.iter().filter(|t| !t.sample && t.status != "done" && t.due.is_some());
    let rows: Vec<Value> = open.map(|t| json!({ "id": t.id, "text": t.text, "due": t.due })).collect();
    done(format!("{} tasks.", rows.len()), json!({ "tasks": rows }))
}

