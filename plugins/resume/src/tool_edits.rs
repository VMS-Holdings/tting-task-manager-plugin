//! What the actions of the tools that change something do.
use crate::app::App;
use crate::answers::{done, explain};
use crate::clean::unbullet;
use crate::doc::{Doc, Entry, NO_DATES, has_did};
use crate::edit::{self, Edit};
use crate::ops::{self, PLAIN, title_of};
use crate::rpc::{Out, Rpc, s};
use crate::shape::{tell, ticks};
use crate::text::Texts;
use crate::tools::{EDIT, EDIT_ENTRY, EDIT_LOOK, EDIT_PHOTO, EDIT_VERSION, SAMPLE};
use crate::{db, exchange, import, show, store};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

/// Entries named on a card.
const NAMED: usize = 5;

type Work = Box<dyn FnOnce(&Connection) -> Edit<Value>>;

/// What cannot be taken back: what the card says, and the work.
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

fn said(text: impl Into<String>, result: Value) -> Edit<Value> {
    Ok(done(text, result)?)
}

/// Sentences as an assistant writes them: some put the bullet marks in.
fn unmarked(entry: &Value) -> Value {
    let mut e = entry.clone();
    if let Some(did) = e["did"].as_array_mut() {
        for d in did {
            if let Some(t) = d.as_str() {
                *d = json!(unbullet(t));
            }
        }
    }
    e
}

/// What a section has no place for is told, not dropped in silence.
fn belongs(kind: &str, given: &Value) -> Out<()> {
    let f = &given["f"];
    if !given["did"].is_null() && !has_did(kind) {
        return Err(tell(format!("Entries of `{kind}` have no sentences, so `did` does not belong there. Nothing was saved.")));
    }
    if !given["about_on"].is_null() && kind != "experience" {
        return Err(tell(format!("`about_on` is only for `experience`, not for `{kind}`. Nothing was saved.")));
    }
    if f["relation"].as_str().is_some_and(|v| !["personal", "work"].contains(&v)) {
        return Err(tell("`relation` must be one of: personal, work. Nothing was saved."));
    }
    let wrong: Vec<&str> = f.as_object().into_iter().flatten().map(|(k, _)| k.as_str()).filter(|k| !edit::field_names(kind).any(|f| f == *k)).collect();
    if wrong.is_empty() {
        return Ok(());
    }
    Err(tell(format!("`{kind}` has no field {}. It has: {}. Nothing was saved.", ticks(wrong), ticks(edit::field_names(kind)))))
}

fn ids(args: &Value) -> Vec<i64> {
    let mut ids: Vec<i64> = args["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

fn move_section(doc: &mut Doc, kind: &str, to: usize) {
    let shown: Vec<String> = doc.sections.iter().filter(|s| s.shown && s.kind != kind).map(|s| s.kind.clone()).collect();
    let mut all: Vec<String> = doc.sections.iter().map(|s| s.kind.clone()).filter(|k| k != kind).collect();
    let before = shown.get(to).and_then(|k| all.iter().position(|a| a == k));
    let after = shown.last().and_then(|k| all.iter().position(|a| a == k)).map_or(0, |i| i + 1);
    all.insert(before.unwrap_or(after), kind.into());
    edit::order(doc, &all.iter().map(String::as_str).collect::<Vec<_>>());
}

/// What the assistant needs to go on: the new numbers, the pages and the blanks still to fill.
fn after(c: &Connection, id: i64, what: &str, new: &[i64]) -> Edit<Value> {
    let doc = store::load(c, id)?.doc;
    let blanks = show::blanks(&doc);
    let mut result = json!({ "resume": id, "about_rev": doc.about.rev, "contact_rev": doc.contact.rev, "summary_rev": doc.summary.rev });
    let entries: Vec<Value> = doc.sections.iter().flat_map(|s| s.entries.iter().map(move |e| (s, e))).filter(|(_, e)| new.contains(&e.id)).map(|(s, e)| json!({ "section": s.kind, "entry": e.id, "rev": e.rev })).collect();
    if !entries.is_empty() {
        result["entries"] = json!(entries);
    }
    let mut text = what.to_string();
    if !blanks.is_empty() {
        text += &format!(" [__] is left in {} places; ask the user for the numbers.", blanks.len());
        result["blanks"] = json!(blanks);
    }
    said(text, result)
}

fn change(c: &Connection, id: i64, what: &str, work: impl FnOnce(&mut Doc) -> Edit<(String, Vec<i64>)>) -> Edit<Value> {
    let mut new = vec![];
    ops::change(c, id, PLAIN, |doc| {
        let (part, ids) = work(doc)?;
        new = ids;
        Ok((part, None))
    })?;
    after(c, id, what, &new)
}

fn star(c: &Connection, args: &Value) -> Edit<Value> {
    let given = args["templates"].as_array().cloned().unwrap_or_default();
    let mut view = store::view(c)?;
    let mut starred = view.get("starred").and_then(Value::as_array).cloned().unwrap_or_default();
    starred.retain(|t| !given.contains(t));
    if args["on"] == true {
        starred.extend(given);
    }
    view.insert("starred".into(), json!(starred));
    db::put_setting(c, "view", &view.into())?;
    db::bump(c)?;
    said("Starred templates saved.", json!({ "starred": starred }))
}

fn work(app: &App, c: &Connection, tool: &str, name: &str, args: &Value) -> Edit<Value> {
    let env = app.env();
    let id = args["resume"].as_i64().unwrap_or(0);
    let kind = s(args, "section");
    let entry = args["entry"].as_i64().unwrap_or(0);
    let part = format!("{kind}/{entry}");
    // `force` belongs to a person who has seen both texts.
    let with = |key: &str, v: Value| json!({ "rev": args["rev"], key: v });
    match (tool, name) {
        (EDIT, "create") => {
            let new = ops::create(c, args, &env.lang)?;
            after(c, new, "Resume made.", &[])
        }
        (EDIT, "settings") => change(c, id, "Settings saved.", |d| edit::save_about(d, &with("about", args.clone())).map(|()| ("about".into(), vec![]))),
        (EDIT, "duplicate") => {
            let new = ops::duplicate(c, id, &env)?;
            after(c, new, "Copied.", &[])
        }
        (EDIT, "contact") => change(c, id, "Contact saved.", |d| edit::save_contact(d, &with("contact", args["contact"].clone())).map(|()| ("contact".into(), vec![]))),
        (EDIT, "summary") => change(c, id, "Summary saved.", |d| edit::save_summary(d, &with("text", args["text"].clone())).map(|()| ("summary".into(), vec![]))),
        (EDIT_ENTRY, "add") => {
            let given = args["entries"].as_array().cloned().unwrap_or_default();
            change(c, id, &format!("{} added.", given.len()), |d| {
                let mut new = vec![];
                for e in &given {
                    belongs(&kind, e)?;
                    new.push(edit::add(d, &kind, &unmarked(e))?);
                }
                edit::section(d, &kind)?.shown = true;
                Ok((format!("{kind}/{}", new[0]), new))
            })
        }
        (EDIT_ENTRY, "take_experiences") => {
            let kept = exchange::kept(c)?;
            change(c, id, "Experiences added.", |d| exchange::take(d, &kept, &args["experiences"]).map(|new| (format!("experience/{}", new[0]), new)))
        }
        (EDIT_ENTRY, "update") => change(c, id, "Entry saved.", |d| {
            belongs(&kind, args)?;
            let now = edit::entry(d, &kind, entry)?.rev;
            if args["rev"].as_i64() != Some(now) {
                return Err(edit::No::Problem(json!({ "kind": "conflict", "part": part, "rev": now })));
            }
            edit::update(d, &kind, entry, &unmarked(args)).map(|()| (part, vec![entry]))
        }),
        (EDIT_ENTRY, "move") => change(c, id, "Moved.", |d| {
            edit::move_entry(d, &kind, entry, args["to"].as_u64().unwrap_or(0) as usize).map(|()| (part, vec![]))
        }),
        (EDIT_ENTRY, _) => change(c, id, if name == "hide" { "Hidden. Nothing is lost." } else { "Shown again." }, |d| {
            let ids = ids(args);
            for id in &ids {
                edit::entry(d, &kind, *id)?.hidden = name == "hide";
            }
            Ok((format!("{kind}/{}", ids[0]), ids))
        }),
        (EDIT, "section") => change(c, id, "Section saved.", |d| {
            if !args["by_date"].is_null() && NO_DATES.contains(&kind.as_str()) {
                return Err(tell(format!("Entries of `{kind}` have no dates to sort by. Nothing was saved.")).into());
            }
            let usual = env.texts.t(&d.about.lang, &format!("paper.{kind}"), &[]);
            edit::save_section(d, &kind, args, &usual)?;
            if let Some(to) = args["to"].as_u64() {
                move_section(d, &kind, to as usize);
            }
            Ok((kind.clone(), vec![]))
        }),
        (EDIT, "usual_order") => change(c, id, "The sections are in their usual order.", |d| {
            edit::usual_order(d);
            Ok(("order".into(), vec![]))
        }),
        (EDIT_LOOK, "set") => {
            ops::look(c, id, &args["look"], "")?;
            let look = store::load(c, id)?.doc.look;
            said("Look saved.", json!({ "resume": id, "look": look }))
        }
        (EDIT_LOOK, "fit") => match ops::fit(c, id)? {
            Some(pages) => said(format!("Fitted to {pages} page(s)."), json!({ "resume": id, "pages": pages, "look": store::load(c, id)?.doc.look })),
            None => said("It does not fit on one page, or it is empty. Nothing was changed.", json!({ "resume": id, "fitted": false })),
        },
        (EDIT_LOOK, _) => star(c, args),
        (EDIT, _) => match store::step(c, id, name)? {
            Some(part) => after(c, id, &format!("`{part}` is as it was {}.", if name == "undo" { "before" } else { "after the change" }), &[]),
            None => said(format!("There is nothing to {name}."), json!({ "resume": id })),
        },
        (EDIT_VERSION, _) => {
            ops::restore(c, id, args["version"].as_i64().unwrap_or(0))?;
            after(c, id, "The older version is back.", &[])
        }
        _ => {
            let (id, added) = ops::load_sample(c, &env)?;
            said(if added { "Sample resume added. The person is made up." } else { "The sample is there already." }, json!({ "resume": id, "added": added }))
        }
    }
}

/// Reads the old resume before the database is held: the model may take its time.
fn import_text(app: &App, args: &Value) -> Rpc {
    let read = import::parse(app, &s(args, "text")).map_err(|_| tell("There is no text to read."))?;
    let id = app.write(|c| import::keep(c, &read, None, &app.env().lang)).map_err(explain)?;
    let mut check: Vec<String> = read["check"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
    for sec in read["sections"].as_array().into_iter().flatten() {
        for (n, e) in sec["entries"].as_array().into_iter().flatten().enumerate() {
            check.extend(e["check"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|f| format!("{} {} {f}", s(sec, "kind"), n + 1)));
        }
    }
    let text = format!("Resume made. Read it back with resume_get and go through it with the user{}.", if check.is_empty() { "" } else { ": what `check` lists is not in the text they gave" });
    done(text, json!({ "resume": id, "read_by": read["by"], "check": check, "not_placed": read["left"], "cut": read["cut"] }))
}

pub fn run(app: &App, tool: &str, name: &str, args: &Value) -> Rpc {
    if name == "import_text" { import_text(app, args) } else { app.write(|c| work(app, c, tool, name, args)).map_err(explain) }
}

/// What the action of `tool` that asks would do now. The card is in `lang`, the language the person reads.
pub fn plan(c: &Connection, tool: &str, args: &Value, texts: &Texts, lang: &str) -> Out<Plan> {
    let say = |key: &str| texts.t(lang, &format!("card.{key}"), &[]);
    let title = say(match tool {
        SAMPLE => "clear_sample",
        EDIT_ENTRY => "delete_entries",
        EDIT_PHOTO => "clear_photo",
        _ => "delete",
    });
    if tool == SAMPLE {
        let found: Vec<_> = store::list(c)?.into_iter().filter(|r| r.sample).collect();
        if found.is_empty() {
            return Err(tell("There is no sample to remove."));
        }
        let names: Vec<String> = found.iter().map(|r| r.doc.about.name.clone()).collect();
        let marks: Vec<(i64, i64)> = found.iter().map(|r| (r.id, r.doc.last)).collect();
        let work: Work = Box::new(|c| said("Sample removed.", json!({ "removed": ops::clear_sample(c)? })));
        return Ok(Plan { title, rows: vec![(say("which"), names.join("\n")), (say("note"), say("no_undo"))], stamp: stamp(&marks), work });
    }
    let id = args["resume"].as_i64().unwrap_or(0);
    let r = store::load(c, id).map_err(|f| explain(f.into()))?;
    let resume = (say("resume"), r.doc.about.name.clone());
    Ok(match tool {
        EDIT_ENTRY => {
            let (kind, ids) = (s(args, "section"), ids(args));
            let sec = r.doc.section(&kind).ok_or_else(|| tell("No such section."))?;
            let find = |id: &i64| sec.entries.iter().find(|e| e.id == *id).ok_or_else(|| tell(format!("`{kind}` has no entry {id}. Nothing was removed.")));
            let found = ids.iter().map(find).collect::<Out<Vec<&Entry>>>()?;
            let mut lines: Vec<String> = found.iter().take(NAMED).map(|e| title_of(&kind, e).chars().take(80).collect()).collect();
            if found.len() > NAMED {
                lines.push(texts.t(lang, "card.more", &[("n", (found.len() - NAMED).to_string())]));
            }
            let named = if sec.title.is_empty() { texts.t(lang, &format!("section.{kind}"), &[]) } else { sec.title.clone() };
            let rows = vec![resume, (say("section"), named), (say("count"), found.len().to_string()), (say("which"), lines.join("\n")), (say("note"), say("undoable"))];
            let marks: Vec<(i64, i64)> = found.iter().map(|e| (e.id, e.rev)).collect();
            let work: Work = Box::new(move |c| {
                let n = ids.len();
                change(c, id, &format!("{n} removed. Undo brings them back."), |d| {
                    for e in &ids {
                        edit::delete_entry(d, &kind, *e)?;
                    }
                    Ok((kind, vec![]))
                })
            });
            Plan { title, rows, stamp: stamp(&(id, marks)), work }
        }
        EDIT_PHOTO => {
            let jpg = store::photo(c, id)?.ok_or_else(|| tell("This resume has no photo."))?;
            let work: Work = Box::new(move |c| {
                ops::drop_photo(c, id)?;
                said("Photo removed.", json!({ "resume": id }))
            });
            Plan { title, rows: vec![resume, (say("note"), say("no_undo"))], stamp: stamp(&(id, jpg)), work }
        }
        _ => {
            let at = chrono::DateTime::from_timestamp_millis(r.edited).map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default();
            let n: usize = r.doc.sections.iter().map(|s| s.entries.len()).sum();
            let work: Work = Box::new(move |c| {
                store::delete(c, id)?;
                said("Resume removed.", json!({ "removed": id }))
            });
            Plan { title, rows: vec![resume, (say("edited"), at), (say("entries"), n.to_string()), (say("note"), say("no_undo"))], stamp: stamp(&(id, r.doc.last)), work }
        }
    })
}
