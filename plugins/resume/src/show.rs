//! What the screen reads: the list, one resume, its paper and what to look at before a file is made.
use crate::app::Env;
use crate::blanks::BLANK;
use crate::doc::{Doc, Entry};
use crate::ops::{has_words, on_paper};
use crate::rpc::Out;
use crate::store::{self, Resume};
use crate::text::Texts;
use crate::{clean, dates, db, edit, lint, paper, rich, sample};
use rusqlite::Connection;
use serde_json::{Map, Value, json};

/// Longer than this is shown up to here, and no file is made of it.
pub const PAGES: usize = 10;

/// More than the largest widget has lines for.
const GLANCED: usize = 14;

/// The groups of skills the screen offers. They are written into the resume, so they are named in its language.
const GROUPS: [&str; 4] = ["tools", "languages", "work", "together"];

pub fn state(c: &Connection) -> Out<Value> {
    let list: Vec<Value> = store::list(c)?
        .iter()
        .map(|r| {
            let (a, t) = (&r.doc.about, &r.doc.about.target);
            let (title, company) = if t.on { (t.title.as_str(), t.company.as_str()) } else { ("", "") };
            json!({ "id": r.id, "name": a.name, "title": title, "company": company, "made": r.made, "edited": r.edited, "sample": r.sample, "lang": a.lang })
        })
        .collect();
    let view = store::view(c)?;
    let array = |v: Value| if v.is_array() { v } else { json!([]) };
    let (y, m) = dates::today();
    Ok(json!({
        "rev": db::rev(c)?, "list": list, "starred": array(view.get("starred").cloned().unwrap_or_default()), "recent": array(db::setting(c, "recent")?),
        "view": view, "today": format!("{y}-{m:02}"),
    }))
}

pub fn open(c: &Connection, id: i64, texts: &Texts) -> Out<Value> {
    let r = store::load(c, id)?;
    let groups: Map<String, Value> = GROUPS.iter().map(|g| (g.to_string(), json!(texts.t(&r.doc.about.lang, &format!("ui.skills.{g}"), &[])))).collect();
    Ok(json!({
        "id": id, "doc": r.doc, "edited": r.edited, "sample": r.sample, "undo": store::steps(c, id, "undo")?, "redo": store::steps(c, id, "redo")?,
        "has_photo": store::has_photo(c, id)?, "has_words": has_words(&r.doc), "drafts": store::drafts(c, &r)?, "lint": lint::whole(&r.doc), "groups": groups,
    }))
}

pub fn thumbs(c: &Connection, ids: &[i64]) -> Out<Value> {
    let mut out = Map::new();
    for id in ids {
        if let Ok(r) = store::load(c, *id) {
            out.insert(id.to_string(), paper::lay(&on_paper(c, &r)?, 1).json(true));
        }
    }
    Ok(out.into())
}

/// Puts what is being typed into the resume, as it is.
pub fn put_draft(doc: &mut Doc, part: &str, body: &Value) {
    match part.split_once('/') {
        None if part == "contact" => clean::contact(&mut doc.contact, &body["contact"]),
        None if part == "summary" => doc.summary.text = rich::clean(body["text"].as_str().unwrap_or_default()),
        None => {}
        Some((kind, entry)) => {
            let Some(s) = doc.section_mut(kind) else { return };
            let id = entry.parse().unwrap_or(0);
            if id == 0 {
                s.entries.push(Entry::default());
            }
            if let Some(e) = s.entries.iter_mut().find(|e| e.id == id) {
                e.f.clear();
                edit::fill(kind, e, body);
            }
            if s.by_date {
                dates::sort(&mut s.entries, edit::dates_of);
            }
        }
    }
}

pub fn page(c: &Connection, args: &Value) -> Out<Value> {
    let mut r = store::load(c, args["id"].as_i64().unwrap_or(0))?;
    if let Some(v) = args["version"].as_i64() {
        r.doc = store::version(c, r.id, v)?;
    }
    let mut doc = on_paper(c, &r)?;
    if let Some(part) = args["draft"]["part"].as_str() {
        put_draft(&mut doc, part, &args["draft"]["body"]);
    }
    Ok(paper::lay(&doc, PAGES).json(false))
}

/// The first page in each template. A resume without a word is shown with the made-up person's.
pub fn templates(c: &Connection, args: &Value, env: &Env) -> Out<Value> {
    let r = store::load(c, args["id"].as_i64().unwrap_or(0))?;
    let mut doc = on_paper(c, &r)?;
    let empty = !has_words(&doc);
    if empty {
        let look = doc.look.clone();
        doc = sample::resume(&env.texts, &doc.about.lang);
        doc.look = look;
    }
    let only: Option<Vec<&str>> = args["only"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect());
    let mut papers = Map::new();
    std::thread::scope(|s| {
        let asked = paper::looks::TEMPLATES.iter().filter(|t| only.as_ref().is_none_or(|o| o.contains(&t.key)));
        let running: Vec<_> = asked
            .map(|t| {
                let mut doc = doc.clone();
                let draw = move || {
                    paper::looks::apply(&mut doc.look, t.key, &doc.about.lang.clone());
                    paper::lay(&doc, 1).json(true)
                };
                (t.key, s.spawn(draw))
            })
            .collect();
        for (key, one) in running {
            if let Ok(p) = one.join() {
                papers.insert(key.into(), p);
            }
        }
    });
    Ok(json!({ "papers": papers, "sample": empty }))
}

/// Every text that shows on paper: part, field, number of the sentence, words.
pub fn texts(doc: &Doc) -> Vec<(String, String, Option<usize>, String)> {
    let mut out = vec![];
    let mut contact = doc.contact.clone();
    for f in clean::CONTACT {
        if let Some(v) = clean::contact_field(&mut contact, f) {
            out.push(("contact".to_string(), f.to_string(), None, v.clone()));
        }
    }
    for s in doc.sections.iter().filter(|s| s.shown) {
        if s.kind == "summary" {
            out.push(("summary".into(), "text".into(), None, rich::plain(&doc.summary.text)));
        }
        for e in s.entries.iter().filter(|e| !e.hidden) {
            let part = format!("{}/{}", s.kind, e.id);
            let fields = edit::field_names(&s.kind).filter(|f| *f != "about" || e.about_on);
            out.extend(fields.map(|f| (part.clone(), f.to_string(), None, e.get(f).to_string())));
            out.extend(e.did.iter().enumerate().map(|(n, d)| (part.clone(), "did".to_string(), Some(n), rich::plain(d))));
        }
    }
    out.retain(|t| !t.3.is_empty());
    out
}

pub fn blanks(doc: &Doc) -> Vec<Value> {
    let found = texts(doc).into_iter().filter(|t| t.3.contains(BLANK));
    found
        .map(|(part, field, n, text)| {
            let mut row = json!({ "part": part, "field": field, "text": text });
            if let Some(n) = n {
                row["n"] = json!(n);
            }
            row
        })
        .collect()
}

pub fn before_export(c: &Connection, r: &Resume) -> Out<Value> {
    let doc = on_paper(c, r)?;
    let p = paper::lay(&doc, PAGES);
    Ok(json!({
        "blanks": blanks(&doc), "name_empty": doc.contact.name.is_empty(), "drafts": store::drafts(c, r)?.keys().collect::<Vec<_>>(),
        "pages": p.n, "missing": p.missing.iter().map(char::to_string).collect::<Vec<_>>(), "over": p.over,
    }))
}

/// What is still to do before a file is made of each resume, the last changed first. Counts what `before_export` finds.
pub fn glance(c: &Connection) -> Out<Value> {
    let all = store::list(c)?;
    let rows = all.iter().take(GLANCED).map(|r| {
        let mut row = json!({ "id": r.id, "name": r.doc.about.name, "sample": r.sample, "empty": !has_words(&r.doc) });
        let found = before_export(c, r)?;
        let n = |key: &str| found[key].as_array().map_or(0, Vec::len);
        for key in ["blanks", "drafts", "missing"] {
            row[key] = json!(n(key));
        }
        for key in ["name_empty", "over", "pages"] {
            row[key] = found[key].clone();
        }
        Ok(row)
    });
    Ok(json!({ "rev": db::rev(c)?, "typed": store::typed(c)?, "rows": rows.collect::<Out<Vec<Value>>>()? }))
}
