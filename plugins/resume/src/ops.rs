//! What can be done to resumes, inside one transaction of the caller. The screen and the tools both come through here.
use crate::app::Env;
use crate::clean::{self, NAME_MAX, RESUMES_MAX};
use crate::doc::Doc;
use crate::edit::{self, Edit};
use crate::paper;
use crate::rpc::{Out, user};
use crate::store::{self, Resume, Save};
use crate::text::Texts;
use crate::{db, exchange, sample};
use rusqlite::Connection;
use serde_json::{Value, json};

/// The part that changed, and the number of a new entry.
pub type Did = (String, Option<i64>);

pub struct How<'a> {
    pub group: &'a str,
    pub keep: Option<&'a str>,
}

pub const PLAIN: How = How { group: "", keep: None };

/// The one way a resume changes: `work` gets a copy, and either all of it is saved or nothing.
pub fn change(c: &Connection, id: i64, how: How, work: impl FnOnce(&mut Doc) -> Edit<Did>) -> Edit<Did> {
    let was = store::load(c, id)?;
    let mut doc = was.doc.clone();
    let did = work(&mut doc)?;
    store::commit(c, &was, doc, &Save { part: &did.0, group: how.group, keep: how.keep })?;
    Ok(did)
}

fn room(c: &Connection) -> Edit<()> {
    if store::count(c)? >= RESUMES_MAX { Err(edit::many(RESUMES_MAX)) } else { Ok(()) }
}

pub fn create(c: &Connection, given: &Value, lang: &str) -> Edit<i64> {
    room(c)?;
    let mut doc = Doc::new("", 1, given["lang"].as_str().filter(|l| crate::LANGS.contains(l)).unwrap_or(lang));
    edit::about(&mut doc, given)?;
    Ok(store::add(c, doc, false)?)
}

/// The name without the words an earlier copy put on it.
fn uncopied<'a>(name: &'a str, one: &str, more: &str) -> &'a str {
    let strip = |pattern: &str| -> Option<&'a str> {
        let (front, back) = pattern.split_once("{name}")?;
        let rest = name.strip_prefix(front)?;
        let Some((back, tail)) = back.split_once("{n}") else { return rest.strip_suffix(back) };
        let rest = rest.strip_suffix(tail)?;
        let bare = rest.trim_end_matches(|c: char| c.is_ascii_digit());
        (bare.len() < rest.len()).then(|| bare.strip_suffix(back)).flatten()
    };
    strip(more).or_else(|| strip(one)).filter(|n| !n.trim().is_empty()).unwrap_or(name)
}

pub fn copy_name(name: &str, taken: &[String], texts: &Texts, lang: &str) -> String {
    let (one, more) = (texts.t(lang, "srv.copy", &[]), texts.t(lang, "srv.copy_n", &[]));
    let base = uncopied(name, &one, &more);
    let make = |n: usize| {
        let pattern = if n == 1 { one.clone() } else { more.replace("{n}", &n.to_string()) };
        let room = NAME_MAX.saturating_sub(pattern.replace("{name}", "").chars().count());
        pattern.replace("{name}", base.chars().take(room).collect::<String>().trim_end())
    };
    (1..).map(make).find(|n| !taken.contains(n)).unwrap_or_default()
}

pub fn duplicate(c: &Connection, id: i64, env: &Env) -> Edit<i64> {
    room(c)?;
    let was = store::load(c, id)?;
    let taken: Vec<String> = store::list(c)?.into_iter().map(|r| r.doc.about.name).collect();
    let mut doc = was.doc;
    for e in doc.sections.iter_mut().flat_map(|s| &mut s.entries) {
        if e.root.is_empty() {
            e.root = exchange::own_id(was.made, was.id, e.id);
        }
        e.sample |= was.sample;
    }
    doc.about.name = copy_name(&doc.about.name, &taken, &env.texts, &env.lang);
    let new = store::add(c, doc, false)?;
    if let Some(jpg) = store::photo(c, id)? {
        store::put_photo(c, new, &jpg)?;
    }
    Ok(new)
}

/// The number of the made-up resume, added when there is none.
pub fn load_sample(c: &Connection, env: &Env) -> Edit<(i64, bool)> {
    if let Some(id) = db::one(c, "SELECT id FROM resumes WHERE sample = 1 ORDER BY id DESC LIMIT 1", [], |r| r.get(0))? {
        return Ok((id, false));
    }
    room(c)?;
    Ok((store::add(c, sample::resume(&env.texts, &env.lang), true)?, true))
}

pub fn clear_sample(c: &Connection) -> Out<usize> {
    let ids = db::all(c, "SELECT id FROM resumes WHERE sample = 1", [], |r| r.get::<_, i64>(0))?;
    for id in &ids {
        store::delete(c, *id)?;
    }
    Ok(ids.len())
}

pub fn look(c: &Connection, id: i64, given: &Value, group: &str) -> Edit<Did> {
    if let Some(t) = given["template"].as_str() {
        let mut recent: Vec<Value> = db::setting(c, "recent")?.as_array().cloned().unwrap_or_default();
        recent.retain(|r| r != t);
        recent.insert(0, json!(t));
        recent.truncate(10);
        db::put_setting(c, "recent", &json!(recent))?;
    }
    change(c, id, How { group, keep: None }, |doc| {
        let lang = doc.about.lang.clone();
        edit::look(&mut doc.look, given, &lang).map_err(|e| crate::rpc::Fault(crate::rpc::USER_ERROR, e))?;
        Ok(("look".into(), None))
    })
}

/// The resume as it goes on paper: without room for a photo that is not there.
pub fn on_paper(c: &Connection, r: &Resume) -> Out<Doc> {
    let mut doc = r.doc.clone();
    doc.look.photo &= store::has_photo(c, r.id)?;
    Ok(doc)
}

/// The number of pages it was fitted to. `None` when it does not fit, or when there is nothing to fit.
pub fn fit(c: &Connection, id: i64) -> Edit<Option<usize>> {
    let r = store::load(c, id)?;
    let doc = on_paper(c, &r)?;
    let Some(f) = has_words(&doc).then(|| paper::fit(&doc)).flatten() else { return Ok(None) };
    change(c, id, PLAIN, |doc| {
        (doc.look.size, doc.look.line, doc.look.gap) = (f.size, f.line, f.gap);
        Ok(("look".into(), None))
    })?;
    Ok(Some(f.pages))
}

pub fn restore(c: &Connection, id: i64, version: i64) -> Edit<Did> {
    let old = store::version(c, id, version)?;
    change(c, id, How { group: "", keep: Some("restore") }, |doc| {
        let last = doc.last;
        *doc = old;
        doc.last = doc.last.max(last);
        Ok(("about".into(), None))
    })
}

pub fn put_photo(c: &Connection, id: i64, jpg: &[u8]) -> Edit<Did> {
    if jpg.len() > 800 * 1024 || !jpg.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Err(user("error.photo").into());
    }
    store::load(c, id)?;
    store::put_photo(c, id, jpg)?;
    look(c, id, &json!({ "photo": true }), "")
}

pub fn drop_photo(c: &Connection, id: i64) -> Edit<Did> {
    store::load(c, id)?;
    store::drop_photo(c, id)?;
    look(c, id, &json!({ "photo": false }), "")
}

/// Something would show on paper.
pub fn has_words(doc: &Doc) -> bool {
    let c = &doc.contact;
    let place = [(&c.country, c.hide_country), (&c.state, c.hide_state), (&c.city, c.hide_city)];
    let contact = [&c.name, &c.email, &c.phone, &c.linkedin, &c.website].iter().any(|v| !v.is_empty()) || place.iter().any(|(v, hidden)| !hidden && !v.is_empty());
    let entries = |s: &crate::doc::Section| s.shown && s.entries.iter().any(|e| !e.hidden && (!e.did.is_empty() || e.f.values().any(|v| !v.is_empty())));
    contact || doc.section("summary").is_some_and(|s| s.shown && !doc.summary.text.is_empty()) || doc.sections.iter().any(entries)
}

/// How a person tells one entry from another.
pub fn title_of(kind: &str, e: &crate::doc::Entry) -> String {
    let roles = crate::doc::roles(kind);
    let named: Vec<&str> = roles[..2].iter().map(|f| e.get(f)).filter(|v| !v.is_empty()).collect();
    if named.is_empty() { clean::line(e.get("text")) } else { named.join(", ") }
}
