//! From an outline to slides: a layout for each, the words two slides at a time, then the pictures. Every slide is kept as soon as
//! it is there, and a slide the person has changed by then stays as the person left it.
use crate::cx::Cx;
use crate::jobs::{self, End, Job};
use crate::llm::{self, Fail, Line, prompts};
use crate::model::*;
use crate::store::{self, Plan};
use crate::words::{self, SlideWords};
use crate::{edits, outline, photos, pictures, rules, web};
use plugin_kit::App;
use plugin_kit::rpc::{Out, Rpc, lock, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{self, Value, json};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

const PLAN_SECS: u64 = 60;
const WRITE_SECS: u64 = 90;
const DRAW_SECS: u64 = 100;
const TOGETHER: usize = 2;
const HANDS: usize = 3;
/// Pictures drawn or looked for at the same time.
const PAINTERS: usize = 5;
/// Letters of the person's own text that go with every call, so that the words stay close to it.
const SOURCE_MAX: usize = 12_000;

/// Runs `work` for every number below `count`, a few at a time, in order.
fn each(count: usize, hands: usize, work: impl Fn(usize) + Sync) {
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..hands.min(count) {
            s.spawn(|| {
                loop {
                    let n = next.fetch_add(1, Relaxed);
                    if n >= count {
                        break;
                    }
                    work(n);
                }
            });
        }
    });
}

/// Every slide as the rules make it. This is what a slide gets when no model writes it.
pub fn by_rules(texts: &[String], pictured: bool, lang: &str) -> Vec<Slide> {
    let mut turn = 0;
    texts
        .iter()
        .enumerate()
        .map(|(n, t)| {
            let mut s = outline::slide(t, n, "", lang);
            if pictured {
                outline::give_place(&mut s, &mut turn);
            }
            s.state = "done".into();
            s
        })
        .collect()
}

/// What has to be known to make the slides that wait.
struct Work {
    deck: i64,
    draft: Draft,
    look: Look,
    /// The outline of the whole deck.
    texts: Vec<String>,
    ids: Vec<i64>,
    /// Places in the deck of the slides to make.
    todo: Vec<usize>,
    rules: Vec<Slide>,
    /// Everything the person gave: a figure that is not in here is made up.
    source: String,
}

fn waiting_text(s: &Slide) -> String {
    if s.outline.is_empty() {
        let w = words::of(s);
        let points: Vec<String> = w.text.lines().map(String::from).chain(w.points).chain(w.items.iter().map(|i| [i.title.as_str(), i.value.as_str(), i.text.as_str()].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(": "))).collect();
        return outline::item_text(&w.title, &points);
    }
    s.outline.clone()
}

fn work_of(c: &Connection, deck: i64) -> Out<Work> {
    let d = store::deck(c, deck)?;
    if d.trashed.is_some() {
        return Err(user("error.deck_trashed"));
    }
    let draft = store::find_draft(c, d.draft)?.map(|p| p.draft).unwrap_or_else(|| Draft { lang: d.look.lang.clone(), amount: d.look.amount.clone(), ..Draft::default() });
    let of = |state: &str| -> Vec<usize> { (0..d.slides.len()).filter(|n| d.slides[*n].state == state).collect() };
    let mut todo = of("wait");
    if todo.is_empty() {
        todo = of("outline");
    }
    let texts: Vec<String> = d.slides.iter().map(waiting_text).collect();
    let rules = by_rules(&texts, draft.pictures != "none", &d.look.lang);
    let source = [draft.input.as_str(), draft.extra.as_str(), draft.audience.as_str(), &texts.join("\n")].join("\n");
    Ok(Work { deck, look: d.look.clone(), texts, ids: d.slides.iter().map(|s| s.id).collect(), todo, rules, source, draft })
}

/// The items slides are made from: those with words in them, up to the limit.
pub fn texts(plan: &Plan) -> Vec<&String> {
    plan.items.iter().map(|i| &i.text).filter(|t| t.contains(char::is_alphanumeric)).take(rules::COUNT_MAX).collect()
}

/// A new deck of empty slides that hold their part of the outline.
fn new_deck(c: &Connection, plan: &Plan) -> Out<i64> {
    let d = &plan.draft;
    let texts = texts(plan);
    if texts.is_empty() {
        return Err(user("error.outline_empty"));
    }
    let title_of = |t: &str| rules::title_of(t).0;
    let slides: Vec<Slide> = texts.iter().map(|t| Slide { title: runs(&title_of(t)), outline: t.to_string(), state: "wait".into(), ..Slide::default() }).collect();
    let look = Look { ratio: d.ratio.clone(), theme: d.theme.clone(), lang: d.lang.clone(), amount: d.amount.clone(), header: Header::default() };
    let title = texts.iter().map(|t| title_of(t)).find(|t| !t.is_empty()).unwrap_or_else(|| store::draft_name(d, texts[0]));
    let deck = store::add_deck(c, &Deck { title, look, draft: plan.id, slides, ..Deck::default() })?;
    store::set_step(c, plan.id, "making", deck)?;
    Ok(deck)
}

/// Keeps a made slide. False when nobody waits for it any more.
fn keep(c: &Connection, deck: i64, id: i64, made: &Slide, state: &str) -> Out<bool> {
    let done = edits::fill(c, deck, id, |s| {
        if s.state != "wait" && s.state != "outline" {
            return false;
        }
        let hidden = (s.hidden, s.no_header, s.ground.clone(), s.last_block, s.outline.clone());
        let notes = if s.notes.trim().is_empty() { made.notes.clone() } else { s.notes.clone() };
        *s = Slide { id: s.id, rev: s.rev, notes, state: state.into(), hidden: hidden.0, no_header: hidden.1, ground: hidden.2, last_block: hidden.3.max(made.last_block), ..made.clone() };
        // Kept for writing it again.
        if state == "outline" {
            s.outline = hidden.4;
        }
        true
    })?;
    Ok(done.is_some())
}

fn finish(c: &Connection, w: &Work) -> Out<()> {
    let Some(d) = store::find_deck(c, w.deck)? else { return Ok(()) };
    if d.draft != 0 && store::waiting(&d) == 0 {
        store::set_step(c, d.draft, "done", d.id)?;
    }
    store::keep_version(c, &d, "what.made")
}

/// What is still empty gets the words of the outline.
fn fill_rest(c: &Connection, w: &Work, state: &str) -> Out<usize> {
    let mut n = 0;
    for at in &w.todo {
        n += usize::from(keep(c, w.deck, w.ids[*at], &w.rules[*at], state)?);
    }
    Ok(n)
}

/// The deck with its waiting slides, and what is to be done for them. Without `ai` they are made here.
fn prepare(cx: &Cx, c: &Connection, draft: i64, again: i64, ai: bool) -> Out<Work> {
    let deck = if again != 0 {
        if cx.state.jobs.busy(&format!("make:{again}")) {
            return Err(user("error.busy"));
        }
        again
    } else {
        let plan = store::draft(c, draft)?;
        if cx.state.jobs.busy(&format!("outline:{draft}")) || (plan.step == "making" && cx.state.jobs.busy(&format!("make:{}", plan.deck))) {
            return Err(user("error.busy"));
        }
        new_deck(c, &plan)?
    };
    let w = work_of(c, deck)?;
    if w.todo.is_empty() {
        return Err(user("error.nothing_waits"));
    }
    if !ai {
        fill_rest(c, &w, "done")?;
        finish(c, &w)?;
    }
    Ok(w)
}

fn launch(cx: &Cx, here: Option<&App>, w: Work) -> Out<Arc<Job>> {
    jobs::start(cx, here, &format!("make:{}", w.deck), w.todo.len(), move |app, cx, job| make(app, cx, job, &w))
}

/// Within a transaction that somebody else keeps: the job waits until that is done.
pub fn begin(cx: &Cx, c: &Connection, here: Option<&App>, draft: i64, again: i64, ai: bool) -> Out<(i64, Option<Arc<Job>>)> {
    let w = prepare(cx, c, draft, again, ai)?;
    let deck = w.deck;
    Ok((deck, if ai { Some(launch(cx, here, w)?) } else { None }))
}

/// Makes a deck from a draft, or goes on with one that was left. The answer comes at once, the slides after it.
pub fn start(app: &App, cx: &Cx, draft: i64, again: i64, ai: bool) -> Rpc {
    let w = store::write(app, |c| prepare(cx, c, draft, again, ai))?;
    let deck = w.deck;
    let job = if ai { Some(launch(cx, Some(app), w)?) } else { None };
    Ok(json!({ "deck": deck, "job": job.map(|j| j.json()) }))
}

/// The person has stopped it: the finished slides stay, the others show the outline.
pub fn stopped(c: &Connection, deck: i64) -> Out<()> {
    let w = work_of(c, deck)?;
    let waits = store::deck(c, deck)?.slides.iter().any(|s| s.state == "wait");
    if waits {
        fill_rest(c, &w, "outline")?;
    }
    finish(c, &w)
}

fn make(app: &App, cx: &Cx, job: &Job, w: &Work) -> Out<End> {
    let line = Line::new(app, cx, job);
    let plan = plan(&line, w);
    let ready = AtomicUsize::new(0);
    let fault = Mutex::new(None);
    let put = |at: usize, made: &Slide, state: &str| {
        let kept = store::write(app, |c| if job.stopped() { Ok(false) } else { keep(c, w.deck, w.ids[at], made, state) });
        if let Err(e) = kept {
            *lock(&fault) = Some(e);
        }
        job.step(ready.fetch_add(1, Relaxed) + 1);
    };
    let as_is = |at: usize, state: &str| {
        let mut s = w.rules[at].clone();
        s.picture = plan[at].1.clone();
        put(at, &s, state);
    };
    let groups: Vec<&[usize]> = w.todo.chunks(TOGETHER).collect();
    if w.draft.handling == "keep" && w.draft.way != "topic" {
        w.todo.iter().for_each(|at| put(*at, &kept_words(w, *at, &plan[*at]), "done"));
    } else {
        each(groups.len(), HANDS, |n| {
            let made = write(&line, w, &plan, groups[n]);
            if job.stopped() {
                return;
            }
            for (at, s) in groups[n].iter().zip(made.unwrap_or_else(|_| vec![None; groups[n].len()])) {
                match s {
                    Some(s) => put(*at, &s, "done"),
                    None => as_is(*at, "outline"),
                }
            }
        });
    }
    if job.stopped() {
        return Ok(Value::Null.into());
    }
    if let Some(e) = lock(&fault).take() {
        return Err(e);
    }
    if !line.no_model() || w.draft.pictures == "photo" {
        paint_all(&line, w)?;
    }
    if job.stopped() {
        return Ok(Value::Null.into());
    }
    let (title, count) = store::write(app, |c| {
        finish(c, w)?;
        Ok(store::find_deck(c, w.deck)?.map(|d| (rules::name_of(&d), d.slides.len())).unwrap_or_default())
    })?;
    let by = if line.no_model() { "rules" } else { "model" };
    Ok(End { result: json!({ "deck": w.deck, "by": by }), notice: Some(("notice.made", json!({ "title": title, "count": count }))) })
}


const SIDES: [&str; 3] = ["text_pic", "pic_text", "pic_top"];

/// Whether what the outline says can be laid out so.
fn fits(layout: &str, text: &str, pictured: bool) -> bool {
    let figures = rules::figures(text).len();
    match layout {
        "cover" => false,
        "chart" => figures >= 3,
        "numbers" => figures >= 1,
        "bars" | "rings" => figures >= 2,
        "quote" => ["“", "\"", "「", "『", "«", "‘"].iter().any(|q| text.contains(q)),
        l if SIDES.contains(&l) => pictured,
        l => llm::layouts().contains(&l),
    }
}

/// The same form never three times in a row.
fn vary(layouts: &mut [String], pictured: bool) {
    for n in 2..layouts.len() {
        if layouts[n] == layouts[n - 1] && layouts[n] == layouts[n - 2] {
            let other = match layouts[n].as_str() {
                "body" if pictured => "text_pic",
                "text_pic" => "pic_text",
                "pic_text" => "text_pic",
                "boxes" => "icons",
                l if l.starts_with("cols") => "boxes",
                "timeline" => "steps",
                "steps" => "arrows",
                "section" => continue,
                _ => "boxes",
            };
            layouts[n] = other.into();
        }
    }
}

/// The layout and the words for a picture, for every slide of the deck.
fn plan(line: &Line, w: &Work) -> Vec<(String, String)> {
    let pictured = w.draft.pictures != "none";
    let drawn = ["ai", "photo"].contains(&w.draft.pictures.as_str());
    let slides: Vec<Value> = w
        .texts
        .iter()
        .enumerate()
        .map(|(n, t)| {
            let (title, rest) = rules::title_of(t);
            json!({ "n": n + 1, "title": title, "points": rest.chars().take(1500).collect::<String>() })
        })
        .collect();
    let schema = json!({ "type": "object", "additionalProperties": false, "required": ["slides"], "properties": { "slides": { "type": "array", "items": {
        "type": "object", "additionalProperties": false, "required": ["n", "layout", "picture"],
        "properties": { "n": { "type": "integer" }, "layout": { "type": "string", "enum": llm::layouts() }, "picture": { "type": "string" } } } } } });
    let input = json!({ "slides": slides, "instructions": w.draft.extra });
    let answer = line.ask(&prompts::plan(if drawn { &w.draft.pictures } else if pictured { "empty" } else { "none" }), &input, &schema, PLAN_SECS, |v| {
        let mut out = vec![None; w.texts.len()];
        for s in v["slides"].as_array()? {
            let n = s["n"].as_u64()? as usize;
            if let Some(place) = n.checked_sub(1).and_then(|n| out.get_mut(n)) {
                *place = Some((s["layout"].as_str().unwrap_or_default().to_string(), s["picture"].as_str().unwrap_or_default().trim().chars().take(300).collect::<String>()));
            }
        }
        out.iter().any(Option::is_some).then_some(out)
    });
    let chosen = answer.unwrap_or_else(|_| vec![None; w.texts.len()]);
    let mut layouts = vec![];
    let mut words = vec![];
    for (n, c) in chosen.into_iter().enumerate() {
        let (layout, picture) = c.unwrap_or_default();
        layouts.push(if n == 0 { "cover".into() } else if fits(&layout, &w.texts[n], pictured) { layout } else { w.rules[n].layout.clone() });
        words.push(picture);
    }
    vary(&mut layouts, pictured);
    layouts.into_iter().zip(words).collect()
}

/// The person's own words, letter for letter, in the layout the model chose if they all fit there.
fn kept_words(w: &Work, at: usize, (layout, picture): &(String, String)) -> Slide {
    let plain = &w.rules[at];
    let mut s = outline::slide(&w.texts[at], at, layout, &w.look.lang);
    if rules::letters(&words::of(&s).shown()) != rules::letters(&words::of(plain).shown()) {
        s = plain.clone();
    }
    if at == 0 {
        s.accent = plain.accent.clone();
    }
    s.picture = picture.clone();
    s
}


fn write(line: &Line, w: &Work, plan: &[(String, String)], group: &[usize]) -> Result<Vec<Option<Slide>>, Fail> {
    let (words, most) = rules::amount(&w.draft.amount);
    let own = if w.draft.way == "topic" { String::new() } else { w.draft.input.chars().take(SOURCE_MAX).collect() };
    let whole: Vec<Value> = w.texts.iter().enumerate().map(|(n, t)| json!({ "n": n + 1, "text": if group.contains(&n) { t.clone() } else { rules::title_of(t).0 } })).collect();
    let ask = |group: &[usize], longer: &str| {
        let slides: Vec<Value> = group.iter().map(|n| json!({ "n": n + 1, "layout": plan[*n].0, "outline": w.texts[*n] })).collect();
        let mut input = json!({ "language": llm::language(&w.look.lang), "outline": whole, "slides": slides, "tone": w.draft.tone, "audience": w.draft.audience, "instructions": w.draft.extra });
        if !own.is_empty() {
            input["source"] = json!(own);
        }
        if !longer.is_empty() {
            input["too_long"] = json!({ "text": longer, "say": format!("This was your last try. It is longer than the {most} words a slide may have. Write it again with at most {words} words.") });
        }
        line.ask(&prompts::write(words, most, true), &input, &llm::slides_schema(&["n"]), WRITE_SECS, |v| {
            let read: Vec<(usize, SlideWords)> = v["slides"].as_array()?.iter().filter_map(|s| Some((s["n"].as_u64()? as usize, serde_json::from_value(s.clone()).ok()?))).collect();
            let of: Vec<Option<SlideWords>> = group.iter().map(|n| read.iter().find(|(m, w)| *m == n + 1 && !w.is_empty()).map(|(_, w)| w.clone())).collect();
            of.iter().any(Option::is_some).then_some(of)
        })
    };
    let made = ask(group, "")?;
    Ok(group
        .iter()
        .zip(made)
        .map(|(at, said)| {
            let mut said = said?;
            if said.count() > most
                && let Ok(again) = ask(&[*at], &said.shown())
                && let Some(Some(again)) = again.into_iter().next()
                && again.count() < said.count()
            {
                said = again;
            }
            Some(finished(w, *at, said, &plan[*at]))
        })
        .collect())
}

/// Checks what the model wrote against what the person gave, and lays it out.
fn finished(w: &Work, at: usize, mut said: SlideWords, (layout, picture): &(String, String)) -> Slide {
    said.layout = layout.clone();
    said.picture = picture.clone();
    if said.title.trim().is_empty() {
        said.title = rules::title_of(&w.texts[at]).0;
    }
    clean(&mut said);
    said.keep_known_numbers(&w.source, &w.look.lang);
    let counted = said.points.len().max(said.items.len()).max(said.rows.len().saturating_sub(1));
    let mut s = said.slide(&w.look.lang);
    s.numbers = rules::made_up(&said.shown(), &w.source, counted);
    if at == 0 || s.layout == "body" {
        s.accent.at = w.rules[at].accent.at.clone();
        if s.layout == "body" && s.accent.at != "none" {
            s.layout = if s.accent.at == "right" { "text_pic" } else { "pic_text" }.into();
        }
    }
    s
}

/// Marks a model puts in although it was told not to. What is too long for its place finds another one when it is laid out.
pub fn clean(w: &mut SlideWords) {
    let tidy = |s: &mut String| *s = s.replace("**", "").trim().to_string();
    [&mut w.title, &mut w.text, &mut w.quote, &mut w.by].into_iter().for_each(tidy);
    w.title = w.title.trim_start_matches('#').trim().to_string();
    w.points.iter_mut().for_each(|p| *p = p.replace("**", "").trim_end().to_string());
    w.items.iter_mut().flat_map(|i| [&mut i.title, &mut i.text, &mut i.value]).for_each(tidy);
    w.rows.iter_mut().flatten().for_each(tidy);
}


/// Puts a picture where one is still missing.
fn hang(c: &Connection, deck: i64, slide: i64, pic: i64, drawn: bool) -> Out<()> {
    edits::fill(c, deck, slide, |s| {
        if s.accent.at == "none" || s.accent.pic.pic != 0 {
            return false;
        }
        s.accent.pic = Pic { pic, fit: if drawn { "contain" } else { "cover" }.into(), alt: plain(&s.title).chars().take(150).collect(), ..Pic::default() };
        true
    })
    .map(|_| ())
}

fn paint_all(line: &Line, w: &Work) -> Out<()> {
    if !["ai", "photo"].contains(&w.draft.pictures.as_str()) {
        return Ok(());
    }
    let d = store::deck(&line.app.db()?, w.deck)?;
    let mine: HashSet<i64> = w.todo.iter().map(|n| w.ids[*n]).collect();
    let empty: Vec<&Slide> = d.slides.iter().filter(|s| mine.contains(&s.id) && s.accent.at != "none" && s.accent.pic.pic == 0 && s.state != "wait").collect();
    let used = Mutex::new(HashSet::new());
    let offline = AtomicBool::new(false);
    line.job.await_pictures(empty.iter().map(|s| s.id).collect());
    each(empty.len(), PAINTERS, |n| {
        let s = empty[n];
        if line.job.stopped() || offline.load(Relaxed) {
            return;
        }
        let title = plain(&s.title);
        let photo = w.draft.pictures == "photo";
        let pic = if photo { find(line.app, &s.picture, &used, &offline) } else { draw(line, if s.picture.is_empty() { &title } else { &s.picture }, &title, &s.accent.at).ok() };
        if let Some(pic) = pic.filter(|_| !line.job.stopped())
            && let Err(e) = store::write(line.app, |c| hang(c, w.deck, s.id, pic, !photo))
        {
            eprintln!("picture: {}", e.1);
        }
        line.job.picture_done(s.id);
    });
    line.job.await_pictures(vec![]);
    Ok(())
}

/// The first photo found that this deck does not have yet.
pub fn find(app: &App, words: &str, used: &Mutex<HashSet<String>>, offline: &AtomicBool) -> Option<i64> {
    if words.is_empty() {
        return None;
    }
    let found = photos::search(words).map_err(|e| {
        eprintln!("photo: {}", e.1);
        offline.fetch_or(e.1 == "error.photo_offline", Relaxed)
    });
    let photo = found.ok()?.into_iter().find(|p| lock(used).insert(p.page.clone()))?;
    take(app, &photo).map_err(|e| eprintln!("photo: {}", e.1)).ok()
}

pub fn take(app: &App, photo: &photos::Photo) -> Out<i64> {
    let bytes = web::bytes(&photo.url, pictures::FILE_MAX)?;
    let folder = pictures::folder(&app.env().data);
    store::write(app, |c| pictures::add_found(c, &folder, &bytes, photo))
}

/// Has the model draw a picture and keeps it.
pub fn draw(line: &Line, words: &str, title: &str, at: &str) -> Result<i64, Fail> {
    let schema = json!({ "type": "object", "additionalProperties": false, "required": ["svg"], "properties": { "svg": { "type": "string" } } });
    let shape = if at == "top" { "a wide band above the words" } else { "a tall panel beside the words" };
    let alt: String = title.chars().take(150).collect();
    line.ask(prompts::DRAW, &json!({ "picture": words, "slide": title, "shape": shape }), &schema, DRAW_SECS, |v| {
        store::write(line.app, |c| pictures::add_drawing(c, v["svg"].as_str().unwrap_or_default(), &alt, false)).ok()
    })
}
