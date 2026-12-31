//! What the screen is given: slides as they look, and what is known of a deck. How a slide looks is worked out once and kept.
use crate::cx::Cx;
use crate::edits::{self, Done};
use crate::model::*;
use crate::scene::{self, Mode, Pics, Place};
use crate::store::{self, Plan};
use crate::{fonts, outline, pictures, rules, themes};
use plugin_kit::rpc::{Out, lock};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::db;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const PAGE: usize = 60;
pub const VIEWS_MAX: usize = 40;
const FIRST: usize = 12;
const KEPT: usize = 1500;
const KEPT_BYTES: usize = 64 << 20;
/// A deck opens even when not every slide has been measured yet.
const PATIENCE: Duration = Duration::from_millis(350);

type Key = (i64, u64, u64, (usize, bool, bool), u8);

pub struct Laid {
    pub json: Value,
    pub over: bool,
}

#[derive(Default)]
struct Shelf {
    all: HashMap<Key, (Arc<Laid>, usize, u64)>,
    bytes: usize,
    clock: u64,
}

/// Slides as they look, the ones used lately.
#[derive(Default)]
pub struct Scenes(Mutex<Shelf>);

impl Scenes {
    fn get(&self, key: &Key) -> Option<Arc<Laid>> {
        let mut s = lock(&self.0);
        s.clock += 1;
        let now = s.clock;
        let (laid, _, at) = s.all.get_mut(key)?;
        *at = now;
        Some(laid.clone())
    }

    fn put(&self, key: Key, laid: Arc<Laid>) {
        let size = laid.json["svg"].as_str().map_or(0, str::len) + 2000;
        let mut s = lock(&self.0);
        s.clock += 1;
        let now = s.clock;
        if let Some((_, old, _)) = s.all.insert(key, (laid, size, now)) {
            s.bytes -= old;
        }
        s.bytes += size;
        if s.all.len() > KEPT || s.bytes > KEPT_BYTES {
            let mut ages: Vec<u64> = s.all.values().map(|v| v.2).collect();
            ages.sort_unstable();
            let middle = ages[ages.len() / 2];
            s.all.retain(|_, v| v.2 >= middle);
            s.bytes = s.all.values().map(|v| v.1).sum();
        }
    }
}

fn hash(text: &str) -> u64 {
    let mut h = DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

pub fn places(slides: &[Slide]) -> Vec<Place> {
    let last = slides.len().saturating_sub(1);
    rules::page_numbers(slides).into_iter().enumerate().map(|(n, no)| Place { no, first: n == 0, last: n == last }).collect()
}

fn pics_for(c: &Connection, look: &Look, slides: &[&Slide]) -> Out<Pics> {
    let mut ids = vec![];
    store::pics_in(&json!(look), &mut ids);
    slides.iter().for_each(|s| store::pics_in(&json!(s), &mut ids));
    ids.sort_unstable();
    ids.dedup();
    ids.retain(|id| *id != 0);
    if ids.is_empty() { Ok(Pics::default()) } else { pictures::info(c, &ids) }
}

/// How these slides look, in their order. With `patience`, `None` for those that were not reached in time.
fn lay(cx: &Cx, c: &Connection, look: &Look, wanted: &[(&Slide, Place)], mode: Mode, patience: Option<Duration>) -> Out<Vec<Option<Arc<Laid>>>> {
    let look_hash = hash(&store::text(look));
    let key = |(s, p): &(&Slide, Place)| -> Key {
        let state = if s.id == 0 { hash(&store::text(s)) } else { s.rev as u64 };
        (s.id, state, look_hash, (p.no, p.first, p.last), mode as u8)
    };
    let keys: Vec<Key> = wanted.iter().map(key).collect();
    let mut out: Vec<Option<Arc<Laid>>> = keys.iter().map(|k| cx.state.scenes.get(k)).collect();
    let missing: Vec<usize> = (0..wanted.len()).filter(|n| out[*n].is_none()).collect();
    if missing.is_empty() {
        return Ok(out);
    }
    let pics = pics_for(c, look, &missing.iter().map(|n| wanted[*n].0).collect::<Vec<_>>())?;
    let end = patience.map(|p| Instant::now() + p);
    let draw = |n: usize| {
        let (s, p) = wanted[n];
        let scene = scene::lay(s, look, p, &pics, mode);
        Arc::new(Laid { json: scene.json(), over: scene.over })
    };
    let hands = std::thread::available_parallelism().map_or(2, |n| n.get()).min(8).min(missing.len());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let work = || {
        let mut done = vec![];
        while end.is_none_or(|e| Instant::now() < e) {
            let Some(n) = missing.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) else { break };
            done.push((*n, draw(*n)));
        }
        done
    };
    let drawn: Vec<(usize, Arc<Laid>)> = if hands < 2 {
        work()
    } else {
        std::thread::scope(|scope| {
            let all: Vec<_> = (0..hands).map(|_| scope.spawn(work)).collect();
            all.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
        })
    };
    for (n, laid) in drawn {
        cx.state.scenes.put(keys[n], laid.clone());
        out[n] = Some(laid);
    }
    Ok(out)
}

/// The deck's slides at these places, as the screen draws them.
pub fn views(cx: &Cx, c: &Connection, d: &Deck, at: &[usize], mode: Mode) -> Out<Vec<Value>> {
    let places = places(&d.slides);
    let wanted: Vec<(&Slide, Place)> = at.iter().map(|n| (&d.slides[*n], places[*n])).collect();
    let laid = lay(cx, c, &d.look, &wanted, mode, None)?;
    Ok(at.iter().zip(wanted).zip(laid).map(|((n, (s, p)), l)| json!({ "slide": s.json(), "scene": l.map(|l| l.json.clone()), "no": p.no, "order": n })).collect())
}

pub fn views_of(cx: &Cx, c: &Connection, d: &Deck, ids: &[i64], mode: Mode) -> Out<Vec<Value>> {
    let at: Vec<usize> = d.slides.iter().enumerate().filter(|(_, s)| ids.contains(&s.id)).map(|(n, _)| n).take(VIEWS_MAX).collect();
    views(cx, c, d, &at, mode)
}

/// A slide that is not saved, as it would look at a place of the deck.
pub fn loose(cx: &Cx, c: &Connection, look: &Look, s: &Slide, place: Place, mode: Mode) -> Out<Value> {
    let s0 = Slide { id: 0, ..s.clone() };
    let laid = lay(cx, c, look, &[(&s0, place)], mode, None)?;
    Ok(json!({ "slide": s.json(), "scene": laid[0].as_ref().map(|l| l.json.clone()), "no": place.no, "order": 0 }))
}

/// Which slides are too full, in their order. `None`: not measured yet.
pub fn overs(cx: &Cx, c: &Connection, d: &Deck, at: &[usize], mode: Mode, patience: Option<Duration>) -> Out<Vec<Option<bool>>> {
    let places = places(&d.slides);
    let wanted: Vec<(&Slide, Place)> = at.iter().map(|n| (&d.slides[*n], places[*n])).collect();
    Ok(lay(cx, c, &d.look, &wanted, mode, patience)?.into_iter().map(|l| l.map(|l| l.over)).collect())
}

pub fn deck_name(cx: &Cx, d: &Deck) -> String {
    shown_name(cx, &rules::name_of(d))
}

pub fn shown_name(cx: &Cx, name: &str) -> String {
    if name.trim().is_empty() { cx.t("what.untitled", &[]) } else { name.to_string() }
}

pub fn info(cx: &Cx, c: &Connection, d: &Deck) -> Out<Value> {
    let (undo, redo) = edits::can(c, &format!("deck:{}", d.id))?;
    let job = ["make", "ask"].iter().find_map(|k| cx.state.jobs.running(&format!("{k}:{}", d.id))).map(|j| j.json());
    let suggestion = db::count(c, "SELECT count(*) FROM suggestions WHERE deck_id = ?1", [d.id])? > 0;
    let waiting = store::waiting(d);
    Ok(json!({
        "id": d.id, "rev": d.rev, "title": d.title, "name": deck_name(cx, d), "ratio": d.look.ratio, "theme": d.look.theme, "lang": d.look.lang, "amount": d.look.amount, "header": d.look.header,
        "starred": d.starred, "sample": d.sample, "slides": d.slides.len(), "count": d.slides.len(), "draft": d.draft, "created": d.created, "edited": d.edited, "trashed": d.trashed, "undo": undo, "redo": redo,
        "order": d.slides.iter().map(|s| s.id).collect::<Vec<_>>(), "nos": rules::page_numbers(&d.slides), "job": job, "suggestion": suggestion, "waiting": waiting, "done": d.slides.len() - waiting,
        "families": fonts::families(&d.look.lang),
    }))
}

pub fn opened(cx: &Cx, c: &Connection, d: &Deck) -> Out<Value> {
    let all: Vec<usize> = (0..d.slides.len()).collect();
    let slides = views(cx, c, d, &all[..all.len().min(FIRST)], Mode::Edit)?;
    let over = overs(cx, c, d, &all, Mode::Edit, Some(PATIENCE))?;
    if over.iter().any(Option::is_none) {
        measure_later(cx, d.id);
    }
    let nos = rules::page_numbers(&d.slides);
    let marks: Map<String, Value> = d
        .slides
        .iter()
        .enumerate()
        .map(|(n, s)| (s.id.to_string(), json!({ "title": plain(&s.title), "hidden": s.hidden, "over": over[n].unwrap_or(false), "state": s.state, "no": nos[n], "rev": s.rev })))
        .collect();
    let mut out = info(cx, c, d)?;
    out["slides"] = json!(slides);
    out["marks"] = json!(marks);
    Ok(out)
}

/// Measures the rest of a long deck and then tells the open screens to look again.
fn measure_later(cx: &Cx, deck: i64) {
    let (Some(app), state) = (cx.state.me(), cx.state.clone()) else { return };
    std::thread::spawn(move || {
        let cx = Cx::new(&app, &state);
        let measured = app.db().and_then(|c| {
            let d = store::deck(&c, deck)?;
            overs(&cx, &c, &d, &(0..d.slides.len()).collect::<Vec<_>>(), Mode::Edit, None)
        });
        if measured.is_ok() {
            let _ = app.write(|c| db::bump(c).map(|()| Value::Null).map_err(Into::into));
        }
    });
}

pub fn changed(cx: &Cx, c: &Connection, done: &Done) -> Out<Value> {
    let all = done.all || done.changed.len() > VIEWS_MAX;
    let slides = if all { vec![] } else { views_of(cx, c, &done.deck, &done.changed, Mode::Edit)? };
    let mut out = json!({ "deck": info(cx, c, &done.deck)?, "slides": slides, "gone": done.gone, "change": done.change });
    if all {
        out["all"] = json!(true);
    }
    Ok(out)
}


fn row(cx: &Cx, r: &plugin_kit::rusqlite::Row<'_>) -> plugin_kit::rusqlite::Result<(Value, String)> {
    let (id, name, total): (i64, String, i64) = (r.get(0)?, r.get(1)?, r.get(2)?);
    Ok((
        json!({ "id": id, "name": shown_name(cx, &name), "slides": total, "edited": r.get::<_, i64>(3)?, "created": r.get::<_, i64>(4)?, "starred": r.get::<_, bool>(5)?, "sample": r.get::<_, bool>(6)?,
            "trashed": r.get::<_, Option<i64>>(7)?, "ratio": "", "making": null }),
        r.get(8)?,
    ))
}

fn rows(cx: &Cx, c: &Connection, cond: &str, order: &str, find: &str, skip: usize, most: usize) -> Out<Vec<Value>> {
    let sql = format!("SELECT id, title, slides, edited, created, starred, sample, trashed, data FROM decks WHERE {cond} AND (?1 = '' OR title LIKE ?1 ESCAPE '\\') ORDER BY {order} LIMIT ?2 OFFSET ?3");
    let found = db::all(c, &sql, params![find, most as i64, skip as i64], |r| row(cx, r))?;
    found
        .into_iter()
        .map(|(mut v, data)| {
            let data: store::DeckData = store::read(&data)?;
            v["ratio"] = json!(data.look.ratio);
            if data.waiting > 0 {
                let total = v["slides"].as_u64().unwrap_or(0) as usize;
                v["making"] = json!({ "done": total.saturating_sub(data.waiting), "total": total });
            }
            Ok(v)
        })
        .collect()
}

fn like(find: &str) -> String {
    let find: String = find.trim().chars().take(200).collect();
    if find.is_empty() { find } else { format!("%{}%", find.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")) }
}

const LIVE: &str = "trashed IS NULL";
const OPEN_DRAFT: &str = "removed IS NULL AND step <> 'done' AND NOT (step = 'input' AND json_extract(data, '$.input') = '')";

pub fn decks(cx: &Cx, c: &Connection, args: &Value) -> Out<Value> {
    let find = like(args["find"].as_str().unwrap_or_default());
    let show = args["show"].as_str().unwrap_or("all");
    let cond = match show {
        "all" => LIVE.to_string(),
        "starred" => format!("{LIVE} AND starred = 1"),
        "trash" => "trashed IS NOT NULL".into(),
        _ => return Err(store::bad()),
    };
    let order = match args["sort"].as_str().unwrap_or("edited") {
        "edited" if show == "trash" => "trashed DESC, id DESC",
        "edited" => "edited DESC, id DESC",
        "created" => "created DESC, id DESC",
        "title" => "title COLLATE NOCASE, id",
        _ => return Err(store::bad()),
    };
    let skip = args["before"].as_u64().unwrap_or(0) as usize;
    let mut found = rows(cx, c, &cond, order, &find, skip, PAGE + 1)?;
    let more = found.len() > PAGE;
    found.truncate(PAGE);
    let count = db::count(c, &format!("SELECT count(*) FROM decks WHERE {cond} AND (?1 = '' OR title LIKE ?1 ESCAPE '\\')"), [&find])?;
    let most = args["drafts"].as_u64().unwrap_or(3).clamp(1, 100) as i64;
    let drafts = drafts(cx, c, most, 0)?;
    let all = db::count(c, &format!("SELECT count(*) FROM drafts WHERE {OPEN_DRAFT}"), [])?;
    Ok(json!({ "rows": found, "more": more, "count": count, "trash": db::count(c, "SELECT count(*) FROM decks WHERE trashed IS NOT NULL", [])?, "sample": samples(c)?, "drafts": drafts, "drafts_more": (all - most).max(0) }))
}

/// How many made-up decks there are, the trash too.
pub fn samples(c: &Connection) -> Out<i64> {
    Ok(db::count(c, "SELECT count(*) FROM decks WHERE sample = 1", [])?)
}

/// What the person has begun and not finished.
pub fn drafts(cx: &Cx, c: &Connection, most: i64, skip: i64) -> Out<Vec<Value>> {
    let sql = format!(
        "SELECT id, data, step, edited, coalesce(deck_id, 0), coalesce((SELECT text FROM outline_items WHERE draft_id = drafts.id ORDER BY pos LIMIT 1), ''), (SELECT count(*) FROM outline_items WHERE draft_id = drafts.id),
         coalesce((SELECT json_extract(data, '$.waiting') FROM decks WHERE id = deck_id), 0), coalesce((SELECT slides FROM decks WHERE id = deck_id), 0), sample
         FROM drafts WHERE {OPEN_DRAFT} ORDER BY edited DESC, id DESC LIMIT ?1 OFFSET ?2"
    );
    type Cols = (i64, String, String, i64, i64, String, i64, i64, i64, bool);
    let found: Vec<Cols> = db::all(c, &sql, [most, skip], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?)))?;
    found
        .into_iter()
        .map(|(id, data, step, edited, deck, first, items, waiting, slides, sample)| {
            let d: Draft = store::read(&data)?;
            let total = match step.as_str() {
                "making" => slides,
                "outline" => items,
                _ => i64::from(d.count),
            };
            Ok(json!({ "id": id, "name": shown_name(cx, &store::draft_name(&d, &first)), "way": d.way, "step": step, "done": if step == "making" { slides - waiting } else { 0 }, "total": total, "edited": edited, "deck": deck, "sample": sample }))
        })
        .collect()
}

pub fn covers(cx: &Cx, c: &Connection, ids: &[i64]) -> Out<Value> {
    let mut out = Map::new();
    for id in ids.iter().take(PAGE) {
        let Some(d) = store::cover(c, *id)? else { continue };
        let desk = themes::theme(&d.look.theme).desk;
        let Some(s) = d.slides.first() else {
            let w = if d.look.ratio == "4:3" { 960 } else { 1280 };
            out.insert(id.to_string(), json!({ "w": w, "h": 720, "svg": "", "desk": desk }));
            continue;
        };
        let total = db::count(c, "SELECT slides FROM decks WHERE id = ?1", [id])?;
        let place = Place { no: usize::from(!s.hidden), first: true, last: total == 1 };
        if let Some(l) = &lay(cx, c, &d.look, &[(s, place)], Mode::Show, None)?[0] {
            out.insert(id.to_string(), json!({ "w": l.json["w"], "h": l.json["h"], "svg": l.json["svg"], "desk": desk }));
        }
    }
    Ok(json!({ "covers": out }))
}

pub fn recent(cx: &Cx, c: &Connection, n: usize) -> Out<Value> {
    let found = rows(cx, c, LIVE, "edited DESC, id DESC", "", 0, n.clamp(1, 20))?;
    let ids: Vec<i64> = found.iter().filter_map(|r| r["id"].as_i64()).collect();
    let mut out = covers(cx, c, &ids)?;
    out["rows"] = json!(found);
    out["rev"] = json!(db::rev(c)?);
    Ok(out)
}


pub fn draft(cx: &Cx, c: &Connection, p: &Plan) -> Out<Value> {
    let (undo, redo) = edits::can(c, &format!("draft:{}", p.id))?;
    let mut out = json!(p.draft);
    let input = p.step == "input" || p.items.is_empty();
    let shown = if input { rules::count_of(&p.draft.input, &p.draft.split, p.draft.count.into()) } else { p.items.len() };
    let said = |f: fn(&str) -> usize| if input { f(&p.draft.input) } else { p.items.iter().map(|i| f(&i.text)).sum() };
    let items: Vec<Value> =
        p.items.iter().enumerate().map(|(n, i)| json!({ "id": i.id, "rev": i.rev, "text": i.text, "title": rules::title_of(&i.text).0, "layout": i.layout, "over": n >= rules::COUNT_MAX })).collect();
    let extra = json!({
        "id": p.id, "rev": p.rev, "step": p.step, "deck": p.deck, "edited": p.edited, "sample": p.sample, "job": cx.state.jobs.running(&format!("outline:{}", p.id)).map(|j| j.json()), "undo": undo, "redo": redo,
        "making": if p.deck != 0 && cx.state.jobs.running(&format!("make:{}", p.deck)).is_some() { p.deck } else { 0 },
        "words": said(rules::words), "letters": said(|t| t.chars().count()), "ask_split": rules::ask_split(&p.draft.input, &p.draft.split, p.draft.count.into()), "items": items,
        "shown_count": shown, "wanted": p.draft.count,
    });
    if let (Some(o), Value::Object(e)) = (out.as_object_mut(), extra) {
        o.extend(e);
    }
    out["count"] = json!(if input && p.draft.split != "mine" { p.draft.count.into() } else { shown.min(rules::COUNT_MAX) });
    out["lang_used"] = json!(outline::lang_of(&p.draft.lang));
    Ok(out)
}
