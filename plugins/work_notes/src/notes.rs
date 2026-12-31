//! Notes, tasks and the trash. The screens and the assistant's tools both read and write through here.
use crate::body::{self, Links};
use crate::rpc::{Out, ids, list, opt, s, user};
use crate::text::Texts;
use crate::{day, db};
use chrono::{Duration, NaiveDate};
use rusqlite::{Connection, Row};
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::collections::HashMap;

pub const KINDS: [&str; 4] = ["meeting", "log", "guide", "memo"];
pub const STATUSES: [&str; 3] = ["todo", "doing", "done"];
pub const TITLE: usize = 60;
pub const SUMMARY: usize = 100;
pub const NAME: usize = 20;
pub const TASK: usize = 80;
const PEOPLE: usize = 20;
const TAGS: usize = 10;
const BODY: usize = 50_000;
/// Days a note stays in the trash.
pub const KEPT: i64 = 30;

#[derive(Clone, Debug, PartialEq, Hash)]
pub struct Note {
    pub id: i64,
    pub title: String,
    pub kind: String,
    pub date: String,
    pub people: Vec<String>,
    pub tags: Vec<String>,
    pub summary: String,
    pub body: String,
    pub links: Links,
    pub source_id: Option<i64>,
    pub sample: bool,
    pub created_at: i64,
    pub updated_at: i64,
    pub trashed_on: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Hash)]
pub struct Task {
    pub id: i64,
    pub note_id: Option<i64>,
    pub text: String,
    pub status: String,
    pub owner: String,
    pub due: Option<String>,
    pub sample: bool,
}

const NOTE: &str = "id, title, kind, date, people, tags, summary, body, links, source_id, sample, created_at, updated_at, trashed_on";
const TASKS: &str = "id, note_id, text, status, owner, due, sample";

fn read_note(r: &Row<'_>) -> rusqlite::Result<Note> {
    let names = |i: usize| r.get::<_, String>(i).map(|t| serde_json::from_str(&t).unwrap_or_default());
    Ok(Note {
        id: r.get(0)?,
        title: r.get(1)?,
        kind: r.get(2)?,
        date: r.get(3)?,
        people: names(4)?,
        tags: names(5)?,
        summary: r.get(6)?,
        body: r.get(7)?,
        links: serde_json::from_str(&r.get::<_, String>(8)?).unwrap_or_default(),
        source_id: r.get(9)?,
        sample: r.get(10)?,
        created_at: r.get(11)?,
        updated_at: r.get(12)?,
        trashed_on: r.get(13)?,
    })
}

fn read_task(r: &Row<'_>) -> rusqlite::Result<Task> {
    Ok(Task { id: r.get(0)?, note_id: r.get(1)?, text: r.get(2)?, status: r.get(3)?, owner: r.get(4)?, due: r.get(5)?, sample: r.get(6)? })
}

pub fn note(c: &Connection, id: i64) -> Out<Option<Note>> {
    Ok(db::one(c, &format!("SELECT {NOTE} FROM notes WHERE id = ?1"), [id], read_note)?)
}

pub fn task(c: &Connection, id: i64) -> Out<Option<Task>> {
    Ok(db::one(c, &format!("SELECT {TASKS} FROM tasks WHERE id = ?1"), [id], read_task)?)
}

pub fn source(c: &Connection, n: &Note) -> Out<Option<String>> {
    Ok(db::one(c, "SELECT text FROM sources WHERE id = ?1", [n.source_id], |r| r.get(0))?)
}

/// Everything outside the trash, in the order the tables show it.
pub struct Book {
    pub today: NaiveDate,
    pub notes: Vec<Note>,
    pub tasks: Vec<Task>,
}

impl Book {
    pub fn read(c: &Connection, today: NaiveDate) -> Out<Book> {
        let notes = db::all(c, &format!("SELECT {NOTE} FROM notes WHERE trashed_on IS NULL ORDER BY date DESC, id DESC"), [], read_note)?;
        let sql = format!(
            "SELECT {TASKS} FROM tasks WHERE note_id IS NULL OR note_id IN (SELECT id FROM notes WHERE trashed_on IS NULL)
             ORDER BY status = 'done', due IS NULL, due, id"
        );
        Ok(Book { today, notes, tasks: db::all(c, &sql, [], read_task)? })
    }

    /// The same of what is in the trash, the last one thrown away first.
    pub fn of_trash(c: &Connection, today: NaiveDate) -> Out<Book> {
        let sql = format!("SELECT {TASKS} FROM tasks WHERE note_id IN (SELECT id FROM notes WHERE trashed_on IS NOT NULL) ORDER BY id");
        Ok(Book { today, notes: trashed(c)?, tasks: db::all(c, &sql, [], read_task)? })
    }

    pub fn note(&self, id: Option<i64>) -> Option<&Note> {
        self.notes.iter().find(|n| Some(n.id) == id)
    }

    pub fn of(&self, note: i64) -> impl Iterator<Item = &Task> {
        self.tasks.iter().filter(move |t| t.note_id == Some(note))
    }

    pub fn progress(&self, note: i64) -> Value {
        json!({ "done": self.of(note).filter(|t| t.status == "done").count(), "all": self.of(note).count() })
    }

    pub fn note_row(&self, n: &Note) -> Value {
        json!({ "id": n.id, "title": n.title, "kind": n.kind, "date": n.date, "people": n.people, "tags": n.tags, "summary": n.summary, "tasks": self.progress(n.id),
            "sample": n.sample, "created_at": n.created_at, "updated_at": n.updated_at })
    }

    pub fn task_row(&self, t: &Task) -> Value {
        let note = self.note(t.note_id).map(|n| json!({ "id": n.id, "title": n.title }));
        json!({ "id": t.id, "text": t.text, "status": t.status, "owner": t.owner, "due": t.due, "late": self.late(t), "note": note, "sample": t.sample })
    }

    pub fn late(&self, t: &Task) -> bool {
        t.status != "done" && t.due.as_ref().is_some_and(|d| *d < day::write(self.today))
    }

    /// Whether a task is `late`, due within the `week`, or has `none`.
    pub fn is_due(&self, t: &Task, asked: &str) -> bool {
        let last = day::write(self.today + Duration::days(6));
        match asked {
            "late" => self.late(t),
            "week" => t.status != "done" && !self.late(t) && t.due.as_ref().is_some_and(|d| *d <= last),
            "none" => t.due.is_none(),
            _ => true,
        }
    }

    pub fn sum(&self, tasks: &[&Task]) -> Value {
        let done = tasks.iter().filter(|t| t.status == "done").count();
        let percent = (!tasks.is_empty()).then(|| (done as f64 * 100.0 / tasks.len() as f64).round() as i64);
        json!({ "n": tasks.len(), "done": done, "percent": percent, "late": tasks.iter().filter(|t| self.late(t)).count() })
    }

    pub fn tags(&self) -> Vec<(String, usize)> {
        most(self.notes.iter().flat_map(|n| &n.tags))
    }

    pub fn people(&self) -> Vec<(String, usize)> {
        most(self.notes.iter().flat_map(|n| &n.people))
    }

    pub fn owners(&self) -> Vec<(String, usize)> {
        most(self.tasks.iter().map(|t| &t.owner).filter(|o| !o.is_empty()))
    }

    /// The kept view without names that are no longer there.
    pub fn view(&self, kept: &Value) -> Value {
        let names = |v: &Value, k: &str, ok: &dyn Fn(&str) -> bool| list(v, k).iter().filter_map(Value::as_str).filter(|x| ok(x)).map(String::from).collect::<Vec<_>>();
        let one = |v: &Value, k: &str, of: &[&'static str]| of.iter().find(|x| v[k] == **x).copied().unwrap_or(of[0]);
        let there = |of: Vec<(String, usize)>| move |x: &str| of.iter().any(|(n, _)| n == x);
        let sort = |v: &Value, by: &[&str]| if by.iter().any(|b| v["sort"]["by"] == *b) { json!({ "by": v["sort"]["by"], "desc": v["sort"]["desc"] == true }) } else { Value::Null };
        let (n, t) = (&kept["notes"], &kept["tasks"]);
        let owners = there(self.owners());
        json!({
            "tab": one(kept, "tab", &["notes", "tasks"]),
            "notes": { "layout": one(n, "layout", &["table", "board"]), "kind": names(n, "kind", &|x| KINDS.contains(&x)), "tag": names(n, "tag", &there(self.tags())),
                "person": names(n, "person", &there(self.people())), "period": one(n, "period", &["all", "today", "7", "30"]),
                "sort": sort(n, &["title", "kind", "date", "people", "tags", "tasks"]) },
            "tasks": { "layout": one(t, "layout", &["table", "board"]), "status": names(t, "status", &|x| STATUSES.contains(&x)), "owner": names(t, "owner", &|x| x.is_empty() || owners(x)),
                "due": one(t, "due", &["all", "late", "week", "none"]), "sort": sort(t, &["text", "status", "owner", "due", "note"]) },
        })
    }

    /// The notes a view lets through. Every filter has to fit; one of the values chosen in a filter is enough.
    pub fn notes_in(&self, view: &Value) -> Vec<&Note> {
        let days = match view["period"].as_str() {
            Some("today") => Some(1),
            Some("7") => Some(7),
            Some("30") => Some(30),
            _ => None,
        };
        let (from, to) = (days.map(|n| day::write(self.today - Duration::days(n - 1))), day::write(self.today));
        let any = |k: &str, has: &dyn Fn(&str) -> bool| list(view, k).is_empty() || list(view, k).iter().filter_map(Value::as_str).any(has);
        let fits = |n: &&Note| {
            any("kind", &|x| n.kind == x)
                && any("tag", &|x| n.tags.iter().any(|t| t == x))
                && any("person", &|x| n.people.iter().any(|p| p == x))
                && from.as_ref().is_none_or(|f| *f <= n.date && n.date <= to)
        };
        self.notes.iter().filter(fits).collect()
    }

    pub fn tasks_in(&self, view: &Value) -> Vec<&Task> {
        let any = |k: &str, is: &str| list(view, k).is_empty() || list(view, k).iter().any(|x| x == is);
        let fits = |t: &&Task| any("status", &t.status) && any("owner", &t.owner) && self.is_due(t, view["due"].as_str().unwrap_or("all"));
        self.tasks.iter().filter(fits).collect()
    }
}

fn most<'a>(names: impl Iterator<Item = &'a String>) -> Vec<(String, usize)> {
    let mut n: HashMap<&String, usize> = HashMap::new();
    names.for_each(|name| *n.entry(name).or_default() += 1);
    let mut out: Vec<(String, usize)> = n.into_iter().map(|(name, n)| (name.clone(), n)).collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    out
}

pub fn counted(names: Vec<(String, usize)>) -> Vec<Value> {
    names.into_iter().map(|(name, n)| json!({ "name": name, "n": n })).collect()
}

/// A note with its body, links, source and tasks.
pub fn whole(c: &Connection, id: i64, today: NaiveDate) -> Out<Option<Value>> {
    let Some(n) = note(c, id)? else { return Ok(None) };
    let sql = format!("SELECT {TASKS} FROM tasks WHERE note_id = ?1 ORDER BY status = 'done', due IS NULL, due, id");
    let book = Book { today, tasks: db::all(c, &sql, [id], read_task)?, notes: vec![n] };
    let n = &book.notes[0];
    let mut v = book.note_row(n);
    v["body"] = json!(n.body);
    v["links"] = json!(n.links);
    v["source"] = json!(source(c, n)?);
    v["items"] = book.tasks.iter().map(|t| book.task_row(t)).collect();
    v["trashed_on"] = json!(n.trashed_on);
    Ok(Some(v))
}

// ---------- what a person or an assistant gives ----------

pub fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn clip(text: &str, most: usize) -> String {
    one_line(text).chars().take(most).collect::<String>().trim_end().to_string()
}

fn short(v: &Value, k: &str, most: usize) -> Out<String> {
    let text = one_line(v[k].as_str().unwrap_or_default());
    if text.chars().count() <= most { Ok(text) } else { Err(user(format!("bad.{k}"))) }
}

fn names(v: &Value, k: &str, most: usize) -> Out<Vec<String>> {
    let bad = || user(format!("bad.{k}"));
    let mut out: Vec<String> = vec![];
    for x in v[k].as_array().ok_or_else(bad)? {
        let name = one_line(x.as_str().ok_or_else(bad)?);
        let name = if k == "tags" { name.trim_start_matches('#').trim().to_string() } else { name };
        if name.chars().count() > NAME {
            return Err(bad());
        }
        let there = |o: &String| *o == name || (k == "tags" && o.to_lowercase() == name.to_lowercase());
        if !name.is_empty() && !out.iter().any(there) {
            out.push(name);
        }
    }
    if out.len() > most { Err(bad()) } else { Ok(out) }
}

/// The tag as other notes already write it.
pub fn known_tag(tag: &str, known: &[(String, usize)]) -> String {
    known.iter().find(|(t, _)| t == tag).or_else(|| known.iter().find(|(t, _)| t.to_lowercase() == tag.to_lowercase())).map_or_else(|| tag.to_string(), |(t, _)| t.clone())
}

/// `was` with the given fields in their place. The body and its links stay as they are given.
pub fn check_note(c: &Connection, v: &Value, was: Option<&Note>, today: NaiveDate) -> Out<Note> {
    let given = |k: &str| v.get(k).is_some();
    let mut n = was.cloned().unwrap_or_else(|| Note {
        id: 0,
        title: String::new(),
        kind: String::new(),
        date: day::write(today),
        people: vec![],
        tags: vec![],
        summary: String::new(),
        body: String::new(),
        links: vec![],
        source_id: None,
        sample: false,
        created_at: 0,
        updated_at: 0,
        trashed_on: None,
    });
    if given("title") {
        n.title = short(v, "title", TITLE)?;
    }
    if given("kind") || was.is_none() {
        n.kind = s(v, "kind");
        if !KINDS.contains(&n.kind.as_str()) {
            return Err(user("bad.kind"));
        }
    }
    if given("date") {
        n.date = day::read(&s(v, "date")).map(day::write).ok_or_else(|| user("bad.date"))?;
    }
    if given("people") {
        n.people = names(v, "people", PEOPLE)?;
    }
    if given("tags") {
        let others = db::all(c, "SELECT tags FROM notes WHERE trashed_on IS NULL AND id <> ?1 ORDER BY id", [n.id], |r| r.get::<_, String>(0))?;
        let others: Vec<String> = others.iter().flat_map(|t| serde_json::from_str::<Vec<String>>(t).unwrap_or_default()).collect();
        n.tags = names(v, "tags", TAGS)?.iter().map(|t| known_tag(t, &most(others.iter()))).collect();
    }
    if given("summary") {
        n.summary = short(v, "summary", SUMMARY)?;
    }
    if given("body") {
        let text = v["body"].as_str().ok_or_else(|| user("bad.body"))?;
        if text.chars().count() > BODY {
            return Err(user("bad.body"));
        }
        n.links = match was {
            Some(was) => body::relink(&was.body, &was.links, text),
            None => serde_json::from_value(v["links"].clone()).unwrap_or_default(),
        };
        n.body = text.into();
    }
    Ok(n)
}

pub fn check_task(v: &Value, was: Option<&Task>) -> Out<Task> {
    let given = |k: &str| v.get(k).is_some();
    let mut t = was.cloned().unwrap_or_else(|| Task { id: 0, note_id: None, text: String::new(), status: "todo".into(), owner: String::new(), due: None, sample: false });
    if given("text") || was.is_none() {
        t.text = short(v, "text", TASK)?;
        if t.text.is_empty() {
            return Err(user("bad.text"));
        }
    }
    if let Some(status) = v.get("status").filter(|x| was.is_some() || !x.is_null()) {
        t.status = STATUSES.iter().find(|x| status == **x).ok_or_else(|| user("bad.status"))?.to_string();
    }
    if given("owner") {
        t.owner = short(v, "owner", NAME)?;
    }
    if given("due") {
        t.due = opt(v, "due").map(|d| day::read(&d).map(day::write).ok_or_else(|| user("bad.due"))).transpose()?;
    }
    Ok(t)
}

/// What to write when the person changed what they had `seen` and it is `now` something else. Of a list, only the names they
/// added or removed change. Any other field takes their value, and the one it replaces is given back, to be told.
pub fn settle(set: &Value, seen: &Value, now: &Value) -> (Value, Value) {
    let (mut out, mut theirs) = (set.clone(), json!({}));
    for (k, new) in set.as_object().into_iter().flatten() {
        let (Some(seen), now) = (seen.get(k), &now[k]) else { continue };
        if seen == now || new == now {
            continue;
        }
        if let (Some(new), Some(seen), Some(now)) = (new.as_array(), seen.as_array(), now.as_array()) {
            let has = |of: &[Value], x: &Value| of.iter().any(|o| o.as_str().map(str::to_lowercase) == x.as_str().map(str::to_lowercase));
            let kept = now.iter().filter(|x| !has(seen, x) || has(new, x));
            out[k] = kept.chain(new.iter().filter(|x| !has(seen, x) && !has(now, x))).cloned().collect();
        } else {
            theirs[k] = now.clone();
        }
    }
    (out, theirs)
}

// ---------- writing, inside the caller's transaction ----------

pub fn batch() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    format!("{:x}-{:x}-{:x}", day::now_ms(), std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed))
}

pub fn put_source(c: &Connection, text: &str) -> Out<i64> {
    c.execute("INSERT INTO sources (text, same) VALUES (?1, ?2)", (text, one_line(text)))?;
    Ok(c.last_insert_rowid())
}

/// A note made from the same text before.
pub fn made_from(c: &Connection, text: &str) -> Out<Option<(i64, String)>> {
    let sql = "SELECT n.id, n.title FROM notes n JOIN sources s ON s.id = n.source_id WHERE s.same = ?1 AND n.trashed_on IS NULL ORDER BY n.id LIMIT 1";
    Ok(db::one(c, sql, [one_line(text)], |r| Ok((r.get(0)?, r.get(1)?)))?)
}

pub fn put_note(c: &Connection, n: &Note, batch: &str) -> Out<i64> {
    let now = day::now_ms();
    c.execute(
        "INSERT INTO notes (title, kind, date, people, tags, summary, body, links, source_id, sample, batch, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12)",
        (&n.title, &n.kind, &n.date, json!(n.people).to_string(), json!(n.tags).to_string(), &n.summary, &n.body, json!(n.links).to_string(), n.source_id, n.sample, batch, now),
    )?;
    Ok(c.last_insert_rowid())
}

pub fn put_task(c: &Connection, t: &Task, batch: &str) -> Out<i64> {
    let now = day::now_ms();
    c.execute(
        "INSERT INTO tasks (note_id, text, status, owner, due, sample, batch, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
        (t.note_id, &t.text, &t.status, &t.owner, &t.due, t.sample, batch, now),
    )?;
    Ok(c.last_insert_rowid())
}

/// Takes the `[ ]` lines out of the body of a note as its tasks.
fn take_todos(n: &mut Note) -> Out<Vec<Task>> {
    let split = body::split(&n.body, &n.links);
    (n.body, n.links) = (split.body, split.links);
    split.todos.iter().map(|(done, text)| check_task(&json!({ "text": text, "status": if *done { "done" } else { "todo" } }), None)).collect()
}

pub struct Made {
    pub batch: String,
    pub notes: Vec<i64>,
    pub tasks: Vec<i64>,
    pub moved: usize,
}

/// Adds notes with their tasks, and tasks of no note. `at` tells which one is wrong, counted from 1.
pub fn save(c: &Connection, text: &str, given: &[Value], loose: &[Value], today: NaiveDate) -> Result<Made, (Option<usize>, crate::rpc::Fault)> {
    let mut made = Made { batch: batch(), notes: vec![], tasks: vec![], moved: 0 };
    let source_id = if text.trim().is_empty() || given.is_empty() { None } else { Some(put_source(c, text).map_err(|f| (None, f))?) };
    let last = if source_id.is_some() { body::unix(text).split('\n').count() as i64 } else { 0 };
    for (i, v) in given.iter().enumerate() {
        let mut add = || -> Out<()> {
            let mut n = check_note(c, v, None, today)?;
            n.links.iter_mut().for_each(|l| l.retain(|x| (1..=last).contains(x)));
            n.source_id = source_id;
            let mut tasks = list(v, "tasks").iter().map(|t| check_task(t, None)).collect::<Out<Vec<Task>>>()?;
            let todos = take_todos(&mut n)?;
            made.moved += todos.len();
            tasks.extend(todos);
            let id = put_note(c, &n, &made.batch)?;
            made.notes.push(id);
            for t in &mut tasks {
                t.note_id = Some(id);
                made.tasks.push(put_task(c, t, &made.batch)?);
            }
            Ok(())
        };
        add().map_err(|f| (Some(i + 1), f))?;
    }
    for t in loose {
        let id = check_task(t, None).and_then(|t| put_task(c, &t, &made.batch)).map_err(|f| (None, f))?;
        made.tasks.push(id);
    }
    db::bump(c).map_err(|e| (None, e.into()))?;
    Ok(made)
}

/// A note that can be changed.
pub fn open(c: &Connection, id: i64) -> Out<Note> {
    let n = note(c, id)?.ok_or_else(|| user("error.gone"))?;
    if n.trashed_on.is_some() { Err(user("error.in_trash")) } else { Ok(n) }
}

/// Changes a note and gives how many lines became tasks. A made-up note is the person's own once more than its kind changed.
pub fn update(c: &Connection, id: i64, set: &Value, today: NaiveDate) -> Out<usize> {
    let was = open(c, id)?;
    let mut n = check_note(c, set, Some(&was), today)?;
    let todos = if set.get("body").is_some() { take_todos(&mut n)? } else { vec![] };
    n.sample = was.sample && todos.is_empty() && Note { kind: was.kind.clone(), links: was.links.clone(), ..n.clone() } == was;
    if n != was {
        c.execute(
            "UPDATE notes SET title = ?2, kind = ?3, date = ?4, people = ?5, tags = ?6, summary = ?7, body = ?8, links = ?9, sample = ?10, updated_at = ?11 WHERE id = ?1",
            (id, &n.title, &n.kind, &n.date, json!(n.people).to_string(), json!(n.tags).to_string(), &n.summary, &n.body, json!(n.links).to_string(), n.sample, day::now_ms()),
        )?;
    }
    let batch = batch();
    for t in &todos {
        put_task(c, &Task { note_id: Some(id), ..t.clone() }, &batch)?;
    }
    db::bump(c)?;
    Ok(todos.len())
}

fn own(c: &Connection, note: Option<i64>) -> Out<()> {
    c.execute("UPDATE notes SET sample = 0 WHERE id = ?1", [note])?;
    Ok(())
}

pub fn add_tasks(c: &Connection, items: &[Value]) -> Result<Vec<i64>, (usize, crate::rpc::Fault)> {
    let batch = batch();
    let add = |v: &Value| -> Out<i64> {
        let mut t = check_task(v, None)?;
        if !v["note_id"].is_null() {
            t.note_id = Some(open(c, v["note_id"].as_i64().unwrap_or(0))?.id);
            own(c, t.note_id)?;
        }
        put_task(c, &t, &batch)
    };
    let ids = items.iter().enumerate().map(|(i, v)| add(v).map_err(|f| (i + 1, f))).collect::<Result<Vec<_>, _>>()?;
    db::bump(c).map_err(|e| (0, e.into()))?;
    Ok(ids)
}

pub fn open_task(c: &Connection, id: i64) -> Out<Task> {
    let t = task(c, id)?.ok_or_else(|| user("error.gone"))?;
    if let Some(note) = t.note_id {
        open(c, note)?;
    }
    Ok(t)
}

/// A made-up task and its note are the person's own once more than the status changed.
pub fn update_task(c: &Connection, id: i64, set: &Value) -> Out<()> {
    let was = open_task(c, id)?;
    let mut t = check_task(set, Some(&was))?;
    if t != was {
        t.sample = was.sample && Task { status: was.status.clone(), ..t.clone() } == was;
        c.execute(
            "UPDATE tasks SET text = ?2, status = ?3, owner = ?4, due = ?5, sample = ?6, updated_at = ?7 WHERE id = ?1",
            (id, &t.text, &t.status, &t.owner, &t.due, t.sample, day::now_ms()),
        )?;
        if was.sample && !t.sample {
            own(c, t.note_id)?;
        }
    }
    Ok(db::bump(c)?)
}

/// Removes tasks and gives everything `restore_tasks` needs.
pub fn delete_tasks(c: &Connection, ids: &[i64]) -> Out<Value> {
    let mut removed = vec![];
    for id in ids {
        removed.extend(db::one(c, "SELECT * FROM tasks WHERE id = ?1", [id], |r| {
            Ok(json!({ "id": id, "note_id": r.get::<_, Option<i64>>("note_id")?, "text": r.get::<_, String>("text")?, "status": r.get::<_, String>("status")?,
                "owner": r.get::<_, String>("owner")?, "due": r.get::<_, Option<String>>("due")?, "sample": r.get::<_, i64>("sample")?, "batch": r.get::<_, String>("batch")?,
                "created_at": r.get::<_, i64>("created_at")?, "updated_at": r.get::<_, i64>("updated_at")? }))
        })?);
        c.execute("DELETE FROM tasks WHERE id = ?1", [id])?;
    }
    db::bump(c)?;
    Ok(Value::Array(removed))
}

pub fn restore_tasks(c: &Connection, removed: &[Value]) -> Out<Vec<i64>> {
    let mut back = vec![];
    for v in removed {
        let t = check_task(v, None)?;
        let (id, note_id) = (v["id"].as_i64().ok_or_else(|| user("error.failed"))?, v["note_id"].as_i64());
        if note_id.is_some_and(|n| !matches!(note(c, n), Ok(Some(_)))) {
            return Err(user("error.gone"));
        }
        if task(c, id)?.is_none() {
            c.execute(
                "INSERT INTO tasks (id, note_id, text, status, owner, due, sample, batch, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                (id, note_id, &t.text, &t.status, &t.owner, &t.due, v["sample"] == 1, s(v, "batch"), v["created_at"].as_i64().unwrap_or(0), v["updated_at"].as_i64().unwrap_or(0)),
            )?;
        }
        back.push(id);
    }
    db::bump(c)?;
    Ok(back)
}

/// Removes what was saved at one time. A note someone wrote in since goes to the trash, and such a task stays.
pub fn undo(c: &Connection, batch: &str, today: NaiveDate) -> Out<usize> {
    let sql = "SELECT id FROM notes n WHERE batch = ?1 AND (updated_at > created_at OR EXISTS (SELECT 1 FROM tasks t WHERE t.note_id = n.id AND (t.batch <> ?1 OR t.updated_at > t.created_at)))";
    let touched: Vec<i64> = db::all(c, sql, [batch], |r| r.get(0))?;
    trash(c, &touched, today)?;
    for id in &touched {
        c.execute("UPDATE tasks SET batch = '' WHERE note_id = ?1", [id])?;
        c.execute("UPDATE notes SET batch = '' WHERE id = ?1", [id])?;
    }
    let n = c.execute("DELETE FROM tasks WHERE batch = ?1 AND updated_at = created_at", [batch])? + c.execute("DELETE FROM notes WHERE batch = ?1", [batch])?;
    drop_sources(c)?;
    db::bump(c)?;
    Ok(n)
}

// ---------- the trash ----------

/// Ids in the order they were thrown away: `trashed_on` knows only the day.
fn order(c: &Connection) -> Out<Vec<i64>> {
    Ok(ids(&json!({ "ids": db::setting(c, "trash_order")? })))
}

pub fn trash(c: &Connection, of: &[i64], today: NaiveDate) -> Out<usize> {
    let mut order = order(c)?;
    let mut n = 0;
    for id in of {
        if c.execute("UPDATE notes SET trashed_on = ?2 WHERE id = ?1 AND trashed_on IS NULL", (id, day::write(today)))? > 0 {
            order.retain(|x| x != id);
            order.push(*id);
            n += 1;
        }
    }
    db::put_setting(c, "trash_order", &json!(order))?;
    db::bump(c)?;
    Ok(n)
}

pub fn restore(c: &Connection, of: &[i64]) -> Out<usize> {
    let mut n = 0;
    for id in of {
        n += c.execute("UPDATE notes SET trashed_on = NULL WHERE id = ?1 AND trashed_on IS NOT NULL", [id])?;
    }
    db::bump(c)?;
    Ok(n)
}

pub fn purge(c: &Connection, of: &[i64]) -> Out<usize> {
    let mut n = 0;
    for id in of {
        n += c.execute("DELETE FROM notes WHERE id = ?1 AND trashed_on IS NOT NULL", [id])?;
    }
    let mut order = order(c)?;
    order.retain(|id| !of.contains(id));
    db::put_setting(c, "trash_order", &json!(order))?;
    drop_sources(c)?;
    db::bump(c)?;
    Ok(n)
}

/// A source goes with the last note made from it.
pub fn drop_sources(c: &Connection) -> Out<()> {
    c.execute("DELETE FROM sources WHERE id NOT IN (SELECT source_id FROM notes WHERE source_id IS NOT NULL)", [])?;
    Ok(())
}

/// Notes in the trash, the last one thrown away first.
pub fn trashed(c: &Connection) -> Out<Vec<Note>> {
    let order = order(c)?;
    let mut notes = db::all(c, &format!("SELECT {NOTE} FROM notes WHERE trashed_on IS NOT NULL"), [], read_note)?;
    notes.sort_by_key(|n| Reverse((n.trashed_on.clone(), order.iter().position(|id| *id == n.id), n.id)));
    Ok(notes)
}

/// Days until a note in the trash is removed for good.
pub fn left(n: &Note, today: NaiveDate) -> i64 {
    let gone = n.trashed_on.as_deref().and_then(day::read).map_or(0, |d| (today - d).num_days());
    KEPT - gone.max(0)
}

// ---------- a note as text ----------

pub fn copy(c: &Connection, id: i64, texts: &Texts, lang: &str) -> Out<String> {
    let n = note(c, id)?.ok_or_else(|| user("error.gone"))?;
    let t = |key: &str| texts.t(lang, key, &[]);
    let title = if n.title.is_empty() { t("list.untitled") } else { n.title.clone() };
    let facts = [("kind", t(&format!("kind.{}", n.kind))), ("date", n.date.clone()), ("people", n.people.join(", ")), ("tags", n.tags.join(", ")), ("summary", n.summary.clone())];
    let facts: Vec<String> = facts.iter().filter(|f| !f.1.is_empty()).map(|(k, v)| format!("{}: {v}", t(&format!("field.{k}")))).collect();
    let mut tasks = db::all(c, &format!("SELECT {TASKS} FROM tasks WHERE note_id = ?1 ORDER BY id"), [id], read_task)?;
    tasks.sort_by_key(|t| t.status == "done");
    let tasks: Vec<String> = tasks
        .iter()
        .map(|t| {
            let more: Vec<&str> = [Some(t.owner.as_str()), t.due.as_deref()].into_iter().flatten().filter(|x| !x.is_empty()).collect();
            let more = if more.is_empty() { String::new() } else { format!(" ({})", more.join(", ")) };
            format!("- [{}] {}{more}", if t.status == "done" { "x" } else { " " }, t.text)
        })
        .collect();
    let parts = [title, facts.join("\n"), n.body, tasks.join("\n")];
    Ok(parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("\n\n"))
}
