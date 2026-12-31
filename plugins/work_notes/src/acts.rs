//! What each action of the tools does, and the card for what cannot be taken back. The card and the work are one plan, made again
//! when it runs: when the notes or tasks are no longer the ones on the card, nothing is done.
use crate::answers::shown;
use crate::app::App;
use crate::notes::{self, Book, KINDS, Note, STATUSES, Task};
use crate::rpc::{Fault, Out, Rpc, ids, list as items, user};
use crate::shape::tell;
use crate::text::Texts;
use crate::tools::{EDIT, EDIT_TASK, FIND, SAMPLE, TASKS};
use crate::{body, organize, sample};
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

const NAMED: usize = 5;

/// A fault of the screen in words an assistant can act on.
pub fn explain(f: Fault) -> Fault {
    let said = match f.1.as_str() {
        "bad.title" => "`title` can have at most 60 characters".into(),
        "bad.kind" => format!("`kind` must be one of: {}", KINDS.join(", ")),
        "bad.date" => "`date` must be a real day as YYYY-MM-DD, from 2000 to 2099".into(),
        "bad.people" => "`people` must be a list of at most 20 names, each at most 20 characters".into(),
        "bad.tags" => "`tags` must be a list of at most 10 names, each at most 20 characters".into(),
        "bad.summary" => "`summary` can have at most 100 characters".into(),
        "bad.body" => "`body` must be a text of at most 50,000 characters".into(),
        "bad.text" => "`text` of a task must have 1 to 80 characters, in a `- [ ] ` line of a body too".into(),
        "bad.status" => format!("`status` must be one of: {}", STATUSES.join(", ")),
        "bad.owner" => "`owner` can have at most 20 characters".into(),
        "bad.due" => "`due` must be a real day as YYYY-MM-DD, from 2000 to 2099, or null for none".into(),
        "error.gone" => format!("There is no such note or task. Take ids from {FIND} or {TASKS}"),
        "error.in_trash" => "The note is in the trash. Bring it back with `restore` before changing it".into(),
        "error.storage" => "The data could not be read or written. Try again".into(),
        _ => return f,
    };
    Fault(f.0, said)
}

fn at(place: String) -> impl Fn(Fault) -> Fault {
    move |f| tell(format!("{place}: {}. Nothing was changed.", explain(f).1))
}

fn task_line(t: &Task) -> String {
    [t.text.as_str(), &t.owner, t.due.as_deref().unwrap_or_default()].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ")
}

pub fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

pub type Work<'a> = Box<dyn FnOnce(&Connection) -> Rpc + 'a>;

pub struct Plan<'a> {
    pub title: String,
    pub rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    pub stamp: String,
    pub work: Work<'a>,
}

fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

pub struct Say<'a> {
    pub texts: &'a Texts,
    pub lang: &'a str,
}

impl Say<'_> {
    fn t(&self, key: &str) -> String {
        self.texts.t(self.lang, key, &[])
    }

    fn some(&self, all: Vec<String>, more: &str) -> String {
        let rest = all.len().saturating_sub(NAMED);
        let mut lines: Vec<String> = all.into_iter().take(NAMED).collect();
        if rest > 0 {
            lines.push(self.texts.t(self.lang, more, &[("n", rest.to_string())]));
        }
        if lines.iter().all(|l| l.trim().is_empty()) { self.t("card.empty") } else { lines.join("\n") }
    }

    fn title(&self, n: &Note) -> String {
        if n.title.is_empty() { self.t("list.untitled") } else { n.title.clone() }
    }
}

pub fn plan<'a>(app: &'a App, c: &Connection, tool: &str, act: &str, args: &'a Value, say: &Say) -> Out<Plan<'a>> {
    let today = app.today();
    let now = |work: Work<'a>| Ok(Plan { title: String::new(), rows: vec![], stamp: String::new(), work });
    let card = |title: &str, rows: Vec<(&str, String)>, stamp: String, work: Work<'a>| {
        Ok(Plan { title: say.t(title), rows: rows.into_iter().map(|(k, v)| (say.t(k), v)).collect(), stamp, work })
    };
    let id = args["id"].as_i64().unwrap_or(0);
    let all = ids(args);
    let note = |id: i64| notes::note(c, id)?.ok_or_else(|| tell(format!("There is no note {id}. Take ids from {FIND}. Nothing was changed.")));
    match (tool, act) {
        (EDIT, "add") => {
            let given = items(args, "notes");
            let source = args["source"].as_str().unwrap_or_default();
            if source.chars().count() > organize::LETTERS {
                return Err(tell("`source` can have at most 10,000 characters. Add the notes in parts, each with its own part of the text."));
            }
            let there = if source.trim().is_empty() || args["allow_duplicate"] == true { None } else { notes::made_from(c, source)? };
            now(Box::new(move |c| {
                if let Some((id, title)) = there {
                    return done(
                        "Nothing was added: a note made from the same text is already there. Add it with `allow_duplicate` only when the user says so.",
                        json!({ "ids": [], "task_ids": [], "already_there": { "id": id, "title": title } }),
                    );
                }
                let made = notes::save(c, source, given, &[], today).map_err(|(n, f)| at(n.map_or("`notes`".into(), |n| format!("Note {n}")))(f))?;
                done(format!("{} notes and {} tasks added.", made.notes.len(), made.tasks.len()), json!({ "ids": made.notes, "task_ids": made.tasks, "already_there": null }))
            }))
        }
        (EDIT, "update") => {
            let more = args["append"].as_str().unwrap_or_default().trim_end();
            if more.trim().is_empty() && args["set"].as_object().is_none_or(Map::is_empty) {
                return Err(tell("`update` needs `set`, `append` or both"));
            }
            let was = note(id)?;
            now(Box::new(move |c| {
                let mut set = if args["set"].is_object() { args["set"].clone() } else { json!({}) };
                if !more.trim().is_empty() {
                    let marked = |l: Option<&str>| l.is_none_or(|l| l.is_empty() || l == "---" || body::plain(l) != l.replace("**", "").trim());
                    let gap = if was.body.is_empty() { "" } else if marked(was.body.lines().last()) || marked(more.lines().next()) { "\n" } else { "\n\n" };
                    set["body"] = json!(format!("{}{gap}{more}", was.body));
                }
                let moved = notes::update(c, id, &set, today).map_err(at(format!("Note {id}")))?;
                let book = Book::read(c, today)?;
                let after = book.note(Some(id)).map(|n| shown(&book, n, true));
                let said = if moved > 0 { format!("Note changed. {moved} lines became tasks.") } else { "Note changed.".into() };
                done(said, json!({ "before": shown(&book, &was, true), "note": after }))
            }))
        }
        (EDIT, "replace_body") => {
            let was = note(id)?;
            if was.trashed_on.is_some() {
                return Err(explain(user("error.in_trash")));
            }
            let new = args["body"].as_str().unwrap_or_default();
            let lines = |t: &str| say.some(t.lines().map(String::from).collect(), "card.more_lines");
            let rows = vec![("card.note", say.title(&was)), ("card.before", lines(&was.body)), ("card.after", lines(new))];
            let mark = stamp(&(id, &was.title, &was.body, new));
            let work: Work = Box::new(move |c| {
                let moved = notes::update(c, id, &json!({ "body": new }), today).map_err(at(format!("Note {id}")))?;
                done("Body replaced.", json!({ "id": id, "before": was.body, "became_tasks": moved }))
            });
            card("card.replace_body", rows, mark, work)
        }
        (EDIT_TASK, "add") => {
            let given = items(args, "tasks");
            now(Box::new(move |c| {
                let ids = notes::add_tasks(c, given).map_err(|(n, f)| at(format!("Task {n}"))(f))?;
                done(format!("{} tasks added.", ids.len()), json!({ "ids": ids }))
            }))
        }
        (EDIT_TASK, "update") => {
            let given = items(args, "updates");
            let mut before = vec![];
            for (i, t) in given.iter().enumerate() {
                if t["set"].as_object().is_none_or(Map::is_empty) {
                    return Err(tell(format!("Task {}: `set` names no field to change. Nothing was changed.", i + 1)));
                }
                let id = t["id"].as_i64().unwrap_or(0);
                let was = notes::open_task(c, id).map_err(at(format!("Task {}, id {id}", i + 1)))?;
                before.push(json!({ "id": id, "text": was.text, "status": was.status, "owner": was.owner, "due": was.due }));
            }
            now(Box::new(move |c| {
                for (i, t) in given.iter().enumerate() {
                    notes::update_task(c, t["id"].as_i64().unwrap_or(0), &t["set"]).map_err(at(format!("Task {}", i + 1)))?;
                }
                done(format!("{} tasks changed.", given.len()), json!({ "before": before }))
            }))
        }
        (EDIT_TASK, "delete") => {
            let mut found = vec![];
            for id in &all {
                found.push(notes::task(c, *id)?.ok_or_else(|| tell(format!("There is no task {id}. Take ids from {TASKS}. Nothing was removed.")))?);
            }
            let rows = vec![("card.count", found.len().to_string()), ("card.which", say.some(found.iter().map(task_line).collect(), "card.more"))];
            let mark = stamp(&found);
            card("card.delete_tasks", rows, mark, Box::new(move |c| {
                notes::delete_tasks(c, &all)?;
                done(format!("{} tasks removed.", all.len()), json!({ "removed": found.iter().map(|t| json!({ "id": t.id, "text": t.text })).collect::<Vec<_>>() }))
            }))
        }
        (EDIT, "trash" | "restore" | "purge") => {
            let mut found = vec![];
            for id in &all {
                let n = note(*id)?;
                if act == "trash" && n.trashed_on.is_some() {
                    return Err(tell(format!("Note {id} is in the trash already. Nothing was changed.")));
                }
                if act != "trash" && n.trashed_on.is_none() {
                    let hint = if act == "purge" { " Only notes in the trash can be removed for good: move it there with `trash`." } else { "" };
                    return Err(tell(format!("Note {id} is not in the trash.{hint} Nothing was changed.")));
                }
                found.push(n);
            }
            let ids = all.clone();
            match act {
                "trash" => now(Box::new(move |c| {
                    let n = notes::trash(c, &all, today)?;
                    done(format!("{n} notes moved to the trash. They can be restored for {} days with `restore`.", notes::KEPT), json!({ "ids": ids }))
                })),
                "restore" => now(Box::new(move |c| {
                    let n = notes::restore(c, &all)?;
                    done(format!("{n} notes restored."), json!({ "ids": ids }))
                })),
                _ => {
                    let rows = vec![("card.count", found.len().to_string()), ("card.which", say.some(found.iter().map(|n| say.title(n)).collect(), "card.more"))];
                    card("card.purge_notes", rows, stamp(&found), Box::new(move |c| {
                        let n = notes::purge(c, &all)?;
                        done(format!("{n} notes removed for good."), json!({ "ids": ids }))
                    }))
                }
            }
        }
        (SAMPLE, "load") => now(Box::new(move |c| {
            let e = app.env();
            let added = sample::load(c, &e.texts, &e.lang, today)?;
            done(if added { "Sample notes and tasks added. They are made up." } else { "The sample is there already. Nothing was added." }, json!({ "added": added }))
        })),
        (SAMPLE, "clear") => {
            let n = sample::count(c)?;
            if n == (0, 0) {
                return Err(tell("There is no sample to remove."));
            }
            let rows = vec![("card.notes", n.0.to_string()), ("card.tasks", n.1.to_string())];
            card("card.clear_sample", rows, stamp(&n), Box::new(move |c| {
                sample::clear(c)?;
                done("Sample removed.", json!({ "notes": n.0, "tasks": n.1 }))
            }))
        }
        _ => Err(tell("unknown action")),
    }
}

