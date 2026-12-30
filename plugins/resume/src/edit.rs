//! Changes to one resume, checked before anything is written. What cannot be saved comes back as a `Problem` for the form.
use crate::clean::{self, DID_MAX, DIDS_MAX, ENTRIES_MAX, LINE_MAX, NAME_MAX, POST_MAX, SUMMARY_MAX, line};
use crate::doc::{Doc, Entry, KINDS, Look, NO_DATES, Section, Target, fields, has_did};
use crate::paper::looks;
use crate::rpc::Fault;
use crate::{LANGS, dates, rich};
use serde_json::{Value, json};

/// Why a change was not made: something the person can mend, or an error.
#[derive(Debug)]
pub enum No {
    Problem(Value),
    Fault(Fault),
}

impl From<Fault> for No {
    fn from(f: Fault) -> Self {
        No::Fault(f)
    }
}

impl From<rusqlite::Error> for No {
    fn from(e: rusqlite::Error) -> Self {
        No::Fault(e.into())
    }
}

pub type Edit<T> = Result<T, No>;

pub fn required(fields: &[&str]) -> No {
    No::Problem(json!({ "kind": "required", "fields": fields }))
}

pub fn many(max: usize) -> No {
    No::Problem(json!({ "kind": "many", "max": max }))
}

pub fn gone() -> No {
    No::Problem(json!({ "kind": "gone" }))
}

fn fits(field: &str, text: &str, max: usize) -> Edit<()> {
    let n = text.chars().count();
    if n <= max { Ok(()) } else { Err(No::Problem(json!({ "kind": "long", "field": field, "over": n - max, "max": max }))) }
}

fn conflict(part: &str, rev: i64, now: Value) -> No {
    No::Problem(json!({ "kind": "conflict", "part": part, "rev": rev, "now": now }))
}

/// The form was opened with another number than the part has now.
fn stale(args: &Value, rev: i64) -> bool {
    args["force"] != true && args["rev"].as_i64() != Some(rev)
}

pub fn about(doc: &mut Doc, given: &Value) -> Edit<()> {
    let a = &mut doc.about;
    if let Some(v) = given["name"].as_str() {
        a.name = line(v);
    }
    if a.name.is_empty() {
        return Err(required(&["name"]));
    }
    fits("name", &a.name, NAME_MAX)?;
    if let Some(v) = given["level"].as_i64() {
        a.level = v.clamp(0, 6);
    }
    if let Some(v) = given["lang"].as_str().filter(|l| LANGS.contains(l)) {
        a.lang = v.into();
    }
    let t = &given["target"];
    let text = |key: &str, was: &str| t[key].as_str().map_or_else(|| was.to_string(), line);
    a.target = Target {
        on: t["on"].as_bool().unwrap_or(a.target.on),
        title: text("title", &a.target.title),
        company: text("company", &a.target.company),
        post: t["post"].as_str().map_or_else(|| a.target.post.clone(), clean::lines),
    };
    fits("title", &a.target.title, LINE_MAX)?;
    fits("company", &a.target.company, LINE_MAX)?;
    fits("post", &a.target.post, POST_MAX)
}

pub fn save_about(doc: &mut Doc, args: &Value) -> Edit<()> {
    let was = doc.about.clone();
    about(doc, &args["about"])?;
    if stale(args, was.rev) && doc.about != was { Err(conflict("about", was.rev, json!(was))) } else { Ok(()) }
}

pub fn contact(doc: &mut Doc, given: &Value) -> Edit<()> {
    clean::contact(&mut doc.contact, given);
    for field in clean::CONTACT {
        if let Some(v) = clean::contact_field(&mut doc.contact, field) {
            fits(field, v, LINE_MAX)?;
        }
    }
    Ok(())
}

pub fn save_contact(doc: &mut Doc, args: &Value) -> Edit<()> {
    let was = doc.contact.clone();
    contact(doc, &args["contact"])?;
    if stale(args, was.rev) && doc.contact != was { Err(conflict("contact", was.rev, json!(was))) } else { Ok(()) }
}

pub fn summary(doc: &mut Doc, text: &str) -> Edit<()> {
    let text = rich::clean(text);
    fits("text", &rich::plain(&text), SUMMARY_MAX)?;
    doc.summary.text = text;
    Ok(())
}

pub fn save_summary(doc: &mut Doc, args: &Value) -> Edit<()> {
    let was = doc.summary.clone();
    summary(doc, args["text"].as_str().unwrap_or_default())?;
    if stale(args, was.rev) && doc.summary != was { Err(conflict("summary", was.rev, json!(was))) } else { Ok(()) }
}

pub fn is_date(field: &str) -> bool {
    matches!(field, "start" | "end" | "year")
}

pub fn field_names(kind: &str) -> impl Iterator<Item = &'static str> {
    fields(kind).iter().map(|f| f.trim_end_matches('*'))
}

/// Puts what was typed into `e`, tidied but not checked.
pub fn fill(kind: &str, e: &mut Entry, given: &Value) {
    if let Some(f) = given["f"].as_object() {
        for name in field_names(kind) {
            let Some(v) = f.get(name).and_then(Value::as_str) else { continue };
            let v = if is_date(name) { dates::value(&line(v)) } else { line(v) };
            let v = if name == "relation" && !matches!(v.as_str(), "personal" | "work") { String::new() } else { v };
            e.f.insert(name.into(), v);
        }
    }
    // The whole period was put in the first of the two fields.
    if e.f.contains_key("start") && e.get("end").is_empty() {
        let (a, b) = dates::split(e.get("start"));
        if dates::read(&a).is_some() && dates::read(&b).is_some() {
            e.f.insert("start".into(), dates::value(&a));
            e.f.insert("end".into(), dates::value(&b));
        }
    }
    e.f.retain(|_, v| !v.is_empty());
    if let Some(did) = given["did"].as_array().filter(|_| has_did(kind)) {
        e.did = did.iter().filter_map(Value::as_str).map(rich::clean).filter(|d| !d.is_empty()).collect();
    }
    match given["about_on"].as_bool() {
        Some(on) => e.about_on = on,
        None if given["f"]["about"].as_str().is_some_and(|v| !v.trim().is_empty()) => e.about_on = true,
        None => {}
    }
}

pub fn check(kind: &str, e: &Entry) -> Edit<()> {
    let empty: Vec<&str> = fields(kind).iter().filter_map(|f| f.strip_suffix('*')).filter(|f| e.get(f).is_empty()).collect();
    if !empty.is_empty() {
        return Err(required(&empty));
    }
    for name in field_names(kind) {
        fits(name, e.get(name), clean::max_of(kind, name))?;
    }
    for (n, did) in e.did.iter().enumerate() {
        fits("did", &rich::plain(did), DID_MAX).map_err(|no| match no {
            No::Problem(mut p) => {
                p["n"] = json!(n);
                No::Problem(p)
            }
            no => no,
        })?;
    }
    if e.did.len() > DIDS_MAX { Err(many(DIDS_MAX)) } else { Ok(()) }
}

pub fn section<'a>(doc: &'a mut Doc, kind: &str) -> Edit<&'a mut Section> {
    doc.section_mut(kind).ok_or_else(|| No::Fault(crate::rpc::user("error.failed")))
}

pub fn entry<'a>(doc: &'a mut Doc, kind: &str, id: i64) -> Edit<&'a mut Entry> {
    section(doc, kind)?.entries.iter_mut().find(|e| e.id == id).ok_or_else(gone)
}

pub fn dates_of(e: &Entry) -> (String, String) {
    let start = if e.f.contains_key("year") { e.get("year") } else { e.get("start") };
    (start.into(), e.get("end").into())
}

fn tidy(s: &mut Section) {
    if s.by_date {
        dates::sort(&mut s.entries, dates_of);
    }
}

/// Adds an entry at the end, or where its date puts it.
pub fn add(doc: &mut Doc, kind: &str, given: &Value) -> Edit<i64> {
    let mut e = Entry::default();
    fill(kind, &mut e, given);
    check(kind, &e)?;
    if kind == "summary" {
        return Err(crate::rpc::user("error.failed").into());
    }
    doc.last += 1;
    e.id = doc.last;
    let id = e.id;
    let s = section(doc, kind)?;
    if s.entries.len() >= ENTRIES_MAX {
        return Err(many(ENTRIES_MAX));
    }
    s.entries.push(e);
    tidy(s);
    Ok(id)
}

pub fn update(doc: &mut Doc, kind: &str, id: i64, given: &Value) -> Edit<()> {
    let e = entry(doc, kind, id)?;
    fill(kind, e, given);
    check(kind, e)?;
    tidy(section(doc, kind)?);
    Ok(())
}

pub fn save_entry(doc: &mut Doc, args: &Value) -> Edit<i64> {
    let kind = args["section"].as_str().unwrap_or_default();
    let Some(id) = args["entry"].as_i64() else { return add(doc, kind, args) };
    let was = entry(doc, kind, id)?.clone();
    // The form sends every field it has: one it leaves out was emptied.
    entry(doc, kind, id)?.f.clear();
    update(doc, kind, id, args)?;
    if stale(args, was.rev) && *entry(doc, kind, id)? != was {
        return Err(conflict(&format!("{kind}/{id}"), was.rev, json!(was)));
    }
    Ok(id)
}

pub fn move_entry(doc: &mut Doc, kind: &str, id: i64, to: usize) -> Edit<()> {
    entry(doc, kind, id)?;
    let s = section(doc, kind)?;
    if s.by_date {
        return Err(crate::rpc::user("error.sorted").into());
    }
    let from = s.entries.iter().position(|e| e.id == id).unwrap_or(0);
    let e = s.entries.remove(from);
    s.entries.insert(to.min(s.entries.len()), e);
    Ok(())
}

pub fn delete_entry(doc: &mut Doc, kind: &str, id: i64) -> Edit<()> {
    entry(doc, kind, id)?;
    section(doc, kind)?.entries.retain(|e| e.id != id);
    Ok(())
}

/// `usual`: the title the section has when nobody changed it.
pub fn save_section(doc: &mut Doc, kind: &str, given: &Value, usual: &str) -> Edit<()> {
    let s = section(doc, kind)?;
    if let Some(v) = given["title"].as_str() {
        let v = line(v);
        fits("title", &v, LINE_MAX)?;
        s.title = if v == usual { String::new() } else { v };
    }
    if let Some(v) = given["shown"].as_bool() {
        s.shown = v;
    }
    if let Some(v) = given["by_date"].as_bool().filter(|_| !NO_DATES.contains(&kind)) {
        s.by_date = v;
        tidy(s);
    }
    Ok(())
}

/// Sections left out keep their order after the ones given.
pub fn order(doc: &mut Doc, kinds: &[&str]) {
    let place = |s: &Section| kinds.iter().position(|k| *k == s.kind).unwrap_or(usize::MAX);
    doc.sections.sort_by_key(place);
}

pub fn usual_order(doc: &mut Doc) {
    order(doc, &KINDS);
}

fn steps(v: f64, by: f64, least: f64, most: f64) -> f64 {
    let v = (v / by).round() * by;
    ((v * 100.0).round() / 100.0).clamp(least, most)
}

/// Puts the given settings over `look`. A number out of range becomes the nearest one. `Err` names what is unknown.
pub fn look(look: &mut Look, given: &Value, lang: &str) -> Result<(), String> {
    let one_of = |key: &str, all: &[&str]| -> Result<Option<String>, String> {
        let Some(v) = given.get(key).filter(|v| !v.is_null()) else { return Ok(None) };
        let known = v.as_str().and_then(|v| all.iter().find(|k| k.eq_ignore_ascii_case(v)));
        known.map(|k| Some(k.to_string())).ok_or_else(|| format!("`{key}` must be one of: {}", all.join(", ")))
    };
    let templates = looks::TEMPLATES.map(|t| t.key);
    if let Some(t) = one_of("template", &templates)? {
        looks::apply(look, &t, lang);
    }
    for (key, all, slot) in [
        ("font", &looks::FONTS[..], &mut look.font),
        ("accent", &looks::ACCENTS[..], &mut look.accent),
        ("ink", &looks::INKS[..], &mut look.ink),
        ("paper", &["letter", "a4"][..], &mut look.paper),
    ] {
        if let Some(v) = one_of(key, all)? {
            *slot = v;
        }
    }
    for (key, slot, by, least, most) in [("size", &mut look.size, 0.5, 6.0, 16.0), ("line", &mut look.line, 0.05, 1.5, 1.85), ("gap", &mut look.gap, 0.05, 1.0, 2.0)] {
        if let Some(v) = given[key].as_f64() {
            *slot = steps(v, by, least, most);
        }
    }
    for (key, slot) in [("rule", &mut look.rule), ("indent", &mut look.indent), ("icons", &mut look.icons), ("promo", &mut look.promo), ("photo", &mut look.photo)] {
        if let Some(v) = given[key].as_bool() {
            *slot = v;
        }
    }
    Ok(())
}
