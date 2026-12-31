//! Changes the person asks the model for. Nothing is changed before the person has seen it: the answer waits as a suggestion.
use crate::cx::{Cx, id, ids};
use crate::edits::{self, Done};
use crate::jobs::{self, End, Job};
use crate::llm::{self, Fail, Line, prompts, tongue};
use crate::make;
use crate::model::*;
use crate::store::{self, bad};
use crate::words::{self, SlideWords};
use crate::{forms, photos, pictures, rules, slides, view, web};
use plugin_kit::App;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{self, Value, json};
use plugin_kit::{db, now_ms};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

const ASK_SECS: u64 = 120;
const DRAW_WORDS: usize = 500;
pub const WORDS_MAX: usize = 1000;
/// Slides in one call: more when only their words change.
const BATCH: usize = 6;
const HANDS: usize = 3;
const NEW_MAX: usize = 5;

#[derive(Serialize, Deserialize, Clone)]
pub struct Entry {
    /// The slide it takes the place of, 0 for a new one.
    pub of: i64,
    /// The slide a new one comes after.
    pub after: i64,
    pub gone: bool,
    pub slide: Slide,
}

#[derive(Serialize, Deserialize)]
pub struct Suggestion {
    pub slides: Vec<Entry>,
    /// The slides as they were asked about: id and `rev`.
    pub base: BTreeMap<i64, i64>,
    /// The deck's new language, when all of it was translated.
    #[serde(default)]
    pub lang: String,
}

pub struct Ask {
    pub deck: i64,
    pub ids: Vec<i64>,
    pub words: String,
    pub quick: String,
    pub lang: String,
    pub add_after: Option<i64>,
    pub count: usize,
}

impl Ask {
    pub fn of(a: &Value) -> Out<Ask> {
        let text = |k: &str| a[k].as_str().unwrap_or_default().trim().to_string();
        let ask = Ask { deck: id(a, "deck")?, ids: ids(a, "ids"), words: text("words"), quick: text("quick"), lang: text("lang"), add_after: a["add_after"].as_i64(), count: a["count"].as_u64().unwrap_or(1).clamp(1, NEW_MAX as u64) as usize };
        if crate::check::longer(&ask.words, WORDS_MAX) {
            return Err(user("error.ask_long"));
        }
        if ask.words.is_empty() && ask.quick.is_empty() {
            return Err(user("error.ask_empty"));
        }
        if ask.quick == "translate" && !DECK_LANGS.contains(&ask.lang.as_str()) {
            return Err(bad());
        }
        if !ask.quick.is_empty() && prompts::quick(&ask.quick, "").is_none() {
            return Err(bad());
        }
        Ok(ask)
    }

    /// What the person asked for, to ask the same again.
    fn request_again(&self) -> Value {
        json!({ "ids": self.ids, "words": self.words, "quick": if self.quick.is_empty() { Value::Null } else { json!(self.quick) }, "lang": self.lang, "add_after": self.add_after, "count": self.count })
    }

    fn request(&self) -> String {
        let quick = prompts::quick(&self.quick, llm::language(&self.lang)).unwrap_or_default();
        [quick, self.words.clone()].into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join("\n")
    }
}

/// `here`: the app, when the call may do the work itself outside of it.
pub fn start(cx: &Cx, c: &Connection, here: Option<&App>, ask: Ask) -> Rpc {
    let d = store::deck(c, ask.deck)?;
    if d.trashed.is_some() {
        return Err(user("error.deck_trashed"));
    }
    let targets: Vec<usize> = match ask.add_after {
        Some(after) => {
            let n = if after == 0 { 0 } else { slides::at(&d, after)? + 1 };
            (n.saturating_sub(1)..(n + 1).min(d.slides.len())).collect()
        }
        None => (0..d.slides.len()).filter(|n| (ask.ids.is_empty() || ask.ids.contains(&d.slides[*n].id)) && d.slides[*n].state != "wait").collect(),
    };
    if targets.is_empty() && ask.add_after.is_none() {
        return Err(user(if ask.ids.is_empty() { "error.no_slides" } else { "error.slide_gone" }));
    }
    let key = format!("ask:{}", d.id);
    let total = targets.len().max(1);
    let job = jobs::start(cx, here, &key, total, move |app, cx, job| {
        let line = Line::new(app, cx, job);
        let made = if ask.add_after.is_some() { add(&line, &d, &ask, &targets) } else { edit(&line, &d, &ask, &targets) };
        let entries = match made {
            Ok(e) => e,
            Err(Fail::Stopped) => return Ok(Value::Null.into()),
            Err(Fail::NoModel) => return Err(user("error.no_model")),
            Err(Fail::Failed) => return Err(user("error.ask_failed")),
        };
        if entries.is_empty() {
            return Err(user("error.ask_same"));
        }
        let n = entries.len();
        let whole = targets.len() == d.slides.len();
        let base = entries.iter().filter(|e| e.of != 0).filter_map(|e| d.slides.iter().find(|s| s.id == e.of)).map(|s| (s.id, s.rev)).collect();
        let s = Suggestion { slides: entries, base, lang: if ask.quick == "translate" && whole { ask.lang.clone() } else { String::new() } };
        store::write(app, |c| {
            if job.stopped() || store::find_deck(c, d.id)?.is_none() {
                return Ok(());
            }
            c.execute("INSERT OR REPLACE INTO suggestions (deck_id, asked, data, at) VALUES (?1, ?2, ?3, ?4)", params![d.id, ask.request_again().to_string(), store::text(&s), now_ms()])?;
            Ok(db::bump(c)?)
        })?;
        Ok(End { result: json!({ "slides": n }), notice: Some(("notice.asked", json!({ "title": view::deck_name(cx, &d) }))) })
    })?;
    Ok(json!({ "job": job.json() }))
}

fn whole_outline(d: &Deck) -> Vec<Value> {
    d.slides.iter().enumerate().map(|(n, s)| json!({ "n": n + 1, "title": plain(&s.title) })).collect()
}

fn with_n(d: &Deck, at: usize) -> Value {
    let mut v = json!(words::of(&d.slides[at]));
    v["n"] = json!(at + 1);
    v
}

fn source(d: &Deck, ask: &Ask) -> String {
    let all: Vec<String> = d.slides.iter().map(|s| format!("{}\n{}", words::of(s).shown(), s.notes)).collect();
    format!("{}\n{}", all.join("\n"), ask.words)
}

/// The figures the slide had marked stay marked while they are there; new ones that nobody gave come to them.
fn mark(s: &mut Slide, w: &SlideWords, old: &[String], source: &str) {
    let shown = w.shown();
    let counted = w.points.len().max(w.items.len()).max(w.rows.len().saturating_sub(1));
    s.numbers = old.iter().filter(|n| shown.contains(n.as_str())).cloned().collect();
    for n in rules::made_up(&shown, source, counted) {
        if !s.numbers.contains(&n) {
            s.numbers.push(n);
        }
    }
}

fn read(v: &Value) -> Option<SlideWords> {
    let mut w: SlideWords = serde_json::from_value(v.clone()).ok()?;
    make::clean(&mut w);
    (!w.is_empty()).then_some(w)
}

fn add(line: &Line, d: &Deck, ask: &Ask, around: &[usize]) -> Result<Vec<Entry>, Fail> {
    let input = json!({ "language": if tongue::written_in(llm::language(&d.look.lang), &tongue::texts(&json!(whole_outline(d)))) { llm::language(&d.look.lang) } else { prompts::AS_THEY_ARE }, "count": ask.count, "request": ask.request(), "outline": whole_outline(d), "slides": around.iter().map(|n| with_n(d, *n)).collect::<Vec<_>>() });
    let known = source(d, ask);
    let all = line.ask(&prompts::ask(true, false), &input, &llm::slides_schema(&["of"]), ASK_SECS, |v| {
        let all: Vec<SlideWords> = v["slides"].as_array()?.iter().filter_map(read).take(NEW_MAX).collect();
        (!all.is_empty()).then_some(all)
    })?;
    let after = ask.add_after.unwrap_or(0);
    Ok(all
        .into_iter()
        .map(|mut w| {
            w.keep_known_numbers(&known, &d.look.lang);
            w.picture.clear();
            // Nothing is drawn for a suggestion, and an empty place for a picture is no part of it.
            let mut slide = w.slide(&d.look.lang);
            if slide.accent.at != "none" {
                let _ = forms::shift(&mut slide, "body", &d.look.lang);
            }
            mark(&mut slide, &w, &[], &known);
            Entry { of: 0, after, gone: false, slide }
        })
        .collect())
}

fn edit(line: &Line, d: &Deck, ask: &Ask, targets: &[usize]) -> Result<Vec<Entry>, Fail> {
    // A request in the person's own words may join or part slides, so it sees them together when there are not too many.
    let batch = if ask.quick.is_empty() && targets.len() <= BATCH * 2 { targets.len() } else { BATCH };
    let groups: Vec<&[usize]> = targets.chunks(batch.max(1)).collect();
    let out: Mutex<BTreeMap<usize, Vec<Entry>>> = Mutex::default();
    let fail = Mutex::new(None);
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..HANDS.min(groups.len()) {
            s.spawn(|| {
                loop {
                    let n = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(group) = groups.get(n) else { break };
                    if plugin_kit::rpc::lock(&fail).is_some() {
                        break;
                    }
                    match edit_some(line, d, ask, group) {
                        Ok(e) => {
                            let mut out = plugin_kit::rpc::lock(&out);
                            out.insert(n, e);
                            line.job.step(out.keys().map(|n| groups[*n].len()).sum());
                        }
                        Err(e) => *plugin_kit::rpc::lock(&fail) = Some(e),
                    }
                }
            });
        }
    });
    if let Some(f) = fail.into_inner().unwrap_or_else(|e| e.into_inner()) {
        return Err(f);
    }
    Ok(out.into_inner().unwrap_or_else(|e| e.into_inner()).into_values().flatten().collect())
}

fn edit_some(line: &Line, d: &Deck, ask: &Ask, group: &[usize]) -> Result<Vec<Entry>, Fail> {
    let only_words = !ask.quick.is_empty() && ask.quick != "fit" && ask.words.is_empty();
    let now: String = group.iter().map(|n| tongue::texts(&json!(words::of(&d.slides[*n])))).collect();
    let lang = if ask.quick == "translate" { &ask.lang } else { &d.look.lang };
    let language = match llm::language(lang) {
        l if ask.quick == "translate" || ask.words.is_empty() && tongue::written_in(l, &now) => l,
        _ => prompts::AS_THEY_ARE,
    };
    let mut schema = llm::slides_schema(&["of"]);
    schema["properties"]["remove"] = json!({ "type": "array", "items": { "type": "integer" } });
    schema["required"] = json!(["slides", "remove"]);
    let input = json!({ "language": language, "request": ask.request(), "outline": whole_outline(d), "slides": group.iter().map(|n| with_n(d, *n)).collect::<Vec<_>>() });
    let known = source(d, ask);
    line.ask(&prompts::ask(false, ask.quick == "fit"), &input, &schema, ASK_SECS, |v| {
        let mut out: Vec<Entry> = vec![];
        let mut last = group.first().and_then(|n| n.checked_sub(1)).map_or(0, |n| d.slides[n].id);
        let mut seen = vec![];
        for s in v["slides"].as_array()? {
            let at = (s["of"].as_u64().unwrap_or(0) as usize).checked_sub(1).filter(|n| group.contains(n) && !seen.contains(n));
            let Some(mut w) = read(s) else { continue };
            w.keep_known_numbers(&known, lang);
            match at {
                Some(n) => {
                    seen.push(n);
                    let old = &d.slides[n];
                    last = old.id;
                    let was = words::of(old);
                    if w.layout != was.layout && ["blank", "free", "fold", "gallery"].contains(&was.layout.as_str()) || was.layout.starts_with("pics") {
                        w.layout = was.layout.clone();
                    }
                    let mut slide = words::rewrite(old, &w, lang);
                    if words::of(&slide) == was {
                        continue;
                    }
                    slide.state = "done".into();
                    slide.outline.clear();
                    mark(&mut slide, &w, &old.numbers, &known);
                    out.push(Entry { of: old.id, after: 0, gone: false, slide });
                }
                None if only_words => {}
                None => {
                    w.picture.clear();
                    let mut slide = w.slide(lang);
                    if slide.accent.at != "none" {
                        let _ = forms::shift(&mut slide, "body", lang);
                    }
                    mark(&mut slide, &w, &[], &known);
                    out.push(Entry { of: 0, after: last, gone: false, slide });
                }
            }
        }
        if only_words && seen.len() < group.len() {
            return None;
        }
        for n in v["remove"].as_array().into_iter().flatten().filter_map(Value::as_u64) {
            let at = (n as usize).checked_sub(1).filter(|n| group.contains(n) && !seen.contains(n));
            if let Some(at) = at.filter(|_| !only_words) {
                seen.push(at);
                out.push(Entry { of: d.slides[at].id, after: 0, gone: true, slide: d.slides[at].clone() });
            }
        }
        (!seen.is_empty() || !out.is_empty()).then_some(out)
    })
}


pub fn find(c: &Connection, deck: i64) -> Out<Option<(Suggestion, Value, i64)>> {
    let row: Option<(String, String, i64)> = db::one(c, "SELECT data, asked, at FROM suggestions WHERE deck_id = ?1", [deck], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    row.map(|(data, asked, at)| Ok((store::read(&data)?, store::read(&asked)?, at))).transpose()
}

pub fn is_stale(s: &Suggestion, d: &Deck) -> bool {
    s.base.iter().any(|(id, rev)| d.slides.iter().find(|x| x.id == *id).is_none_or(|x| x.rev != *rev))
}

/// A suggestion with the slides as they would look.
pub fn shown(cx: &Cx, c: &Connection, deck: i64) -> Rpc {
    let d = store::deck(c, deck)?;
    let Some((s, asked, at)) = find(c, deck)? else { return Ok(Value::Null) };
    let look = Look { lang: if s.lang.is_empty() { d.look.lang.clone() } else { s.lang.clone() }, ..d.look.clone() };
    let places = view::places(&d.slides);
    let all = s
        .slides
        .iter()
        .map(|e| {
            let anchor = if e.of != 0 { e.of } else { e.after };
            let n = d.slides.iter().position(|x| x.id == anchor);
            let place = n.map_or(crate::scene::Place { no: 1, first: false, last: false }, |n| places[n]);
            let mut v = view::loose(cx, c, &look, &Slide { id: e.of, ..e.slide.clone() }, place, crate::scene::Mode::Edit)?;
            v["order"] = json!(n.map_or(0, |n| if e.of != 0 { n } else { n + 1 }));
            Ok(json!({ "of": e.of, "after": e.after, "gone": e.gone, "view": v }))
        })
        .collect::<Out<Vec<Value>>>()?;
    let request = asked["words"].as_str().filter(|w| !w.is_empty()).map(String::from).unwrap_or_else(|| asked["quick"].as_str().unwrap_or_default().to_string());
    Ok(json!({ "asked": request, "quick": asked["quick"], "request": asked, "at": at, "stale": is_stale(&s, &d), "slides": all }))
}

pub fn take(c: &Connection, deck: i64, force: bool) -> Out<Done> {
    let (s, ..) = find(c, deck)?.ok_or_else(|| user("error.suggestion_gone"))?;
    let done = edits::deck(c, deck, "ask", "", |d| {
        if !force && is_stale(&s, d) {
            return Err(user("error.suggestion_old"));
        }
        if !s.lang.is_empty() {
            d.look.lang = s.lang.clone();
        }
        let new = |after: i64| s.slides.iter().filter(move |e| e.of == 0 && e.after == after).map(|e| Slide { id: 0, ..e.slide.clone() });
        let old = std::mem::take(&mut d.slides);
        let there: Vec<i64> = old.iter().map(|x| x.id).collect();
        d.slides.extend(new(0));
        for x in old {
            let id = x.id;
            match s.slides.iter().find(|e| e.of == id) {
                Some(e) if e.gone => {}
                Some(e) => d.slides.push(Slide { id, rev: x.rev, last_block: x.last_block.max(e.slide.last_block), hidden: x.hidden, ..e.slide.clone() }),
                None => d.slides.push(x),
            }
            d.slides.extend(new(id));
        }
        d.slides.extend(s.slides.iter().filter(|e| e.of == 0 && e.after != 0 && !there.contains(&e.after)).map(|e| Slide { id: 0, ..e.slide.clone() }));
        Ok(())
    })?;
    drop_it(c, deck)?;
    Ok(done)
}

pub fn drop_it(c: &Connection, deck: i64) -> Out<bool> {
    let n = c.execute("DELETE FROM suggestions WHERE deck_id = ?1", [deck])?;
    db::bump(c)?;
    Ok(n > 0)
}


/// Where a drawing goes: `accent`, a picture block `b3`, or an item of a group `b3.i0.pic`.
pub fn draw(cx: &Cx, c: &Connection, here: Option<&App>, a: &Value) -> Rpc {
    let (deck, slide) = (id(a, "deck")?, id(a, "slide")?);
    let part = a["part"].as_str().unwrap_or("accent").to_string();
    let d = store::deck(c, deck)?;
    if d.trashed.is_some() {
        return Err(user("error.deck_trashed"));
    }
    let s = &d.slides[slides::at(&d, slide)?];
    let title = plain(&s.title);
    let words = a["words"].as_str().unwrap_or_default().trim().chars().take(DRAW_WORDS).collect::<String>();
    let words = [words, s.picture.clone(), title.clone()].into_iter().find(|w| !w.trim().is_empty()).ok_or_else(|| user("error.draw_empty"))?;
    let at = if s.accent.at == "none" { "right".to_string() } else { s.accent.at.clone() };
    let job = jobs::start(cx, here, &format!("draw:{slide}"), 1, move |app, cx, job| {
        let line = Line::new(app, cx, job);
        let pic = match make::draw(&line, &words, &title, &at) {
            Ok(pic) => pic,
            Err(Fail::Stopped) => return Ok(Value::Null.into()),
            Err(Fail::NoModel) => return Err(user("error.no_model")),
            Err(Fail::Failed) => return Err(user("error.drawing")),
        };
        store::write(app, |c| if job.stopped() { Ok(()) } else { hang(c, deck, slide, &part, pic, "contain").map(|_| ()) })?;
        job.step(1);
        Ok(json!({ "picture": pic }).into())
    })?;
    Ok(json!({ "job": job.json() }))
}

/// Brings a photo or the picture at an address into a place of a slide.
pub fn fetch(cx: &Cx, deck: i64, slide: i64, part: String, words: String, url: String) -> Out<Arc<Job>> {
    jobs::start(cx, None, &format!("find:{slide}"), 1, move |app, cx, job| {
        let pic = if url.is_empty() {
            let photo = photos::search(&words)?.into_iter().next().ok_or_else(|| user("error.photo_none"))?;
            make::take(app, &photo)?
        } else {
            let bytes = web::bytes(&url, pictures::FILE_MAX)?;
            store::write(app, |c| pictures::add_own(c, &pictures::folder(&cx.env.data), &bytes, ""))?
        };
        store::write(app, |c| {
            if job.stopped() {
                return Ok(());
            }
            if part == "background" { slides::set(c, deck, &[slide], &json!({ "ground": { "pic": pic } })) } else { hang(c, deck, slide, &part, pic, "cover") }.map(|_| ())
        })?;
        job.step(1);
        Ok(json!({ "picture": pic }).into())
    })
}

/// Puts a picture in a place of a slide.
pub fn hang(c: &Connection, deck: i64, slide: i64, part: &str, pic: i64, fit: &str) -> Out<Done> {
    edits::deck(c, deck, "picture", "", |d| {
        let n = slides::at(d, slide)?;
        let s = &mut d.slides[n];
        s.spare.retain(|p| *p != pic);
        if part.is_empty() || part == "accent" {
            if s.accent.at == "none" {
                s.accent.at = "right".into();
            }
            if s.layout == "body" {
                s.layout = if s.accent.at == "left" { "pic_text" } else { "text_pic" }.into();
            }
            s.accent.pic = Pic { pic, fit: fit.into(), alt: s.accent.pic.alt.clone(), ..Pic::default() };
            return Ok(());
        }
        let mut pieces = part.split('.');
        let block: u32 = pieces.next().and_then(|b| b.strip_prefix('b')?.parse().ok()).ok_or_else(bad)?;
        let item: Option<usize> = pieces.next().and_then(|i| i.strip_prefix('i')?.parse().ok());
        match s.blocks.iter_mut().find(|b| b.id == block).map(|b| &mut b.kind) {
            Some(Kind::Picture { pic: p, .. }) => {
                p.pic = pic;
                p.fit = fit.into();
            }
            Some(Kind::Group { items, .. }) => items.get_mut(item.ok_or_else(bad)?).ok_or_else(|| user("error.changed_elsewhere"))?.pic = pic,
            _ => return Err(user("error.changed_elsewhere")),
        }
        Ok(())
    })
}
