//! The one way to change a deck or a draft: read it whole, change it, keep what became different and one line for undo.
use crate::model::*;
use crate::store::{self, Item, Plan};
use crate::{check, rules};
use plugin_kit::rpc::{Fault, Out, user};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{db, now_ms};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

const CHANGES_MAX: i64 = 100;
/// Writing on in the same place is one change.
const TOGETHER_MS: i64 = 2000;
const VERSION_EVERY_MS: i64 = 10 * 60 * 1000;

/// What was, and what is now.
type Turn<T> = (T, T);

/// Which of its two sides a change is taken to.
#[derive(Clone, Copy, PartialEq)]
enum Side {
    Was,
    Is,
}
impl Side {
    fn of<T>(self, t: &Turn<T>) -> &T {
        if self == Side::Was { &t.0 } else { &t.1 }
    }
}

/// Only the parts of a slide that differ, so that taking it back leaves alone what came in between, such as a picture that was drawn.
#[derive(Serialize, Deserialize, Default, Debug)]
#[serde(default)]
struct SlideDiff {
    keys: Map<String, Value>,
    blocks: BTreeMap<u32, Turn<Option<Block>>>,
    order: Option<Turn<Vec<u32>>>,
}

#[derive(Serialize, Deserialize, Default, Debug)]
#[serde(default)]
struct Diff {
    keys: Map<String, Value>,
    /// Ids of slides or outline items.
    order: Option<Turn<Vec<i64>>>,
    /// Slides and items that came or went, whole.
    whole: BTreeMap<i64, Turn<Option<Value>>>,
    slides: BTreeMap<i64, SlideDiff>,
}

impl Diff {
    fn is_empty(&self) -> bool {
        self.keys.is_empty() && self.order.is_none() && self.whole.is_empty() && self.slides.is_empty()
    }
}

fn object(v: &impl Serialize) -> Map<String, Value> {
    match json!(v) {
        Value::Object(o) => o,
        _ => Map::new(),
    }
}

/// The keys that differ, each with `[was, is]`.
fn diff_keys(was: &Map<String, Value>, is: &Map<String, Value>) -> Map<String, Value> {
    let keys: HashSet<&String> = was.keys().chain(is.keys()).collect();
    let get = |m: &Map<String, Value>, k: &String| m.get(k).cloned().unwrap_or_default();
    keys.into_iter().filter(|k| was.get(*k) != is.get(*k)).map(|k| (k.clone(), json!([get(was, k), get(is, k)]))).collect()
}

fn put_keys(to: &mut Map<String, Value>, keys: &Map<String, Value>, side: Side) {
    for (k, v) in keys {
        match &v[usize::from(side == Side::Is)] {
            Value::Null => to.remove(k),
            v => to.insert(k.clone(), v.clone()),
        };
    }
}

fn slide_keys(s: &Slide) -> Map<String, Value> {
    let mut o = object(s);
    for k in ["blocks", "title_rev", "last_block"] {
        o.remove(k);
    }
    o
}

fn same_block(a: &Block, b: &Block) -> bool {
    a.kind == b.kind && a.align == b.align
}

fn diff_slide(was: &Slide, is: &Slide) -> SlideDiff {
    let block = |s: &Slide, id: u32| s.blocks.iter().find(|b| b.id == id).cloned();
    let ids = |s: &Slide| s.blocks.iter().map(|b| b.id).collect::<Vec<u32>>();
    let (a, b) = (ids(was), ids(is));
    let mut blocks = BTreeMap::new();
    for id in a.iter().chain(&b) {
        let (x, y) = (block(was, *id), block(is, *id));
        if !matches!((&x, &y), (Some(x), Some(y)) if same_block(x, y)) {
            blocks.insert(*id, (x, y));
        }
    }
    SlideDiff { keys: diff_keys(&slide_keys(was), &slide_keys(is)), blocks, order: (a != b).then_some((a, b)) }
}

fn put_slide(s: &Slide, d: &SlideDiff, side: Side) -> Out<Slide> {
    let mut o = object(s);
    put_keys(&mut o, &d.keys, side);
    let mut out: Slide = store::read(&Value::Object(o).to_string())?;
    (out.id, out.rev, out.last_block) = (s.id, s.rev, s.last_block);
    for (id, turn) in &d.blocks {
        let at = out.blocks.iter().position(|b| b.id == *id);
        match (side.of(turn), at) {
            (Some(b), Some(at)) => out.blocks[at] = b.clone(),
            (Some(b), None) => out.blocks.push(b.clone()),
            (None, Some(at)) => drop(out.blocks.remove(at)),
            (None, None) => {}
        }
    }
    if let Some(order) = &d.order {
        let place: HashMap<u32, usize> = side.of(order).iter().enumerate().map(|(n, id)| (*id, n)).collect();
        out.blocks.sort_by_key(|b| place.get(&b.id).copied().unwrap_or(usize::MAX));
    }
    Ok(out)
}

fn by_order<T>(all: &mut [T], order: &Option<Turn<Vec<i64>>>, side: Side, id: impl Fn(&T) -> i64) {
    if let Some(order) = order {
        let place: HashMap<i64, usize> = side.of(order).iter().enumerate().map(|(n, id)| (*id, n)).collect();
        all.sort_by_key(|x| place.get(&id(x)).copied().unwrap_or(usize::MAX));
    }
}

fn deck_keys(d: &Deck) -> Map<String, Value> {
    let mut o = object(&d.look);
    o.insert("title".into(), json!(d.title));
    o.insert("starred".into(), json!(d.starred));
    o
}

fn same_slide(a: &Slide, b: &Slide) -> bool {
    slide_keys(a) == slide_keys(b) && a.blocks.len() == b.blocks.len() && a.blocks.iter().zip(&b.blocks).all(|(a, b)| a.id == b.id && same_block(a, b))
}

fn diff_deck(was: &Deck, is: &Deck) -> Diff {
    let ids = |d: &Deck| d.slides.iter().map(|s| s.id).collect::<Vec<i64>>();
    let (a, b) = (ids(was), ids(is));
    let old: HashMap<i64, &Slide> = was.slides.iter().map(|s| (s.id, s)).collect();
    let new: HashSet<i64> = b.iter().copied().collect();
    let mut out = Diff { keys: diff_keys(&deck_keys(was), &deck_keys(is)), order: (a != b).then_some((a, b)), ..Diff::default() };
    for s in &is.slides {
        match old.get(&s.id) {
            None => drop(out.whole.insert(s.id, (None, Some(json!(s))))),
            Some(o) if !same_slide(o, s) => drop(out.slides.insert(s.id, diff_slide(o, s))),
            _ => {}
        }
    }
    for s in was.slides.iter().filter(|s| !new.contains(&s.id)) {
        out.whole.insert(s.id, (Some(json!(s)), None));
    }
    out
}

fn put_deck(d: &Deck, diff: &Diff, side: Side) -> Out<Deck> {
    let mut keys = deck_keys(d);
    put_keys(&mut keys, &diff.keys, side);
    let mut out = d.clone();
    out.title = keys.get("title").and_then(Value::as_str).unwrap_or_default().to_string();
    out.starred = keys.get("starred") == Some(&json!(true));
    out.look = store::read(&Value::Object(keys).to_string())?;
    for (id, turn) in &diff.whole {
        out.slides.retain(|s| s.id != *id);
        if let Some(v) = side.of(turn) {
            out.slides.push(store::slide_of(*id, 0, &v.to_string())?);
        }
    }
    for s in &mut out.slides {
        if let Some(sd) = diff.slides.get(&s.id) {
            *s = put_slide(s, sd, side)?;
        }
    }
    by_order(&mut out.slides, &diff.order, side, |s| s.id);
    Ok(out)
}

/// What a change did, for the answer to the screen.
pub struct Done {
    pub deck: Deck,
    pub changed: Vec<i64>,
    pub gone: Vec<i64>,
    /// Every slide looks different: the theme, the ratio, the header or the numbers in it.
    pub all: bool,
    /// The line in `changes`, 0 when nothing became different.
    pub change: i64,
}

fn numbered(h: &Header) -> bool {
    h.skip_first || h.skip_last || [&h.tl, &h.tc, &h.tr, &h.bl, &h.bc, &h.br].iter().any(|c| c.kind == "number")
}

/// Writes what differs. New slides get their ids here.
fn save_deck(c: &Connection, was: &Deck, mut d: Deck) -> Out<Done> {
    let rev = was.rev + 1;
    let old: HashMap<i64, (usize, &Slide)> = was.slides.iter().enumerate().map(|(n, s)| (s.id, (n, s))).collect();
    let mut changed = vec![];
    let mut moved = d.slides.len() != was.slides.len();
    let keep: HashSet<i64> = d.slides.iter().map(|s| s.id).collect();
    let gone: Vec<i64> = was.slides.iter().map(|s| s.id).filter(|id| !keep.contains(id)).collect();
    for id in &gone {
        c.execute("DELETE FROM slides WHERE id = ?1", [id])?;
    }
    for (pos, s) in d.slides.iter_mut().enumerate() {
        match old.get(&s.id) {
            Some((at, o)) if same_slide(o, s) => {
                s.rev = o.rev;
                if *at != pos {
                    c.execute("UPDATE slides SET pos = ?2 WHERE id = ?1", params![s.id, pos as i64])?;
                    moved = true;
                }
            }
            Some((at, o)) => {
                s.rev = rev;
                s.title_rev = if s.title == o.title { o.title_rev } else { rev };
                s.last_block = s.last_block.max(o.last_block);
                for b in &mut s.blocks {
                    b.rev = o.blocks.iter().find(|x| x.id == b.id && same_block(x, b)).map_or(rev, |x| x.rev);
                }
                c.execute("UPDATE slides SET pos = ?2, data = ?3, rev = ?4 WHERE id = ?1", params![s.id, pos as i64, store::text(s), rev])?;
                moved |= *at != pos || o.hidden != s.hidden;
                changed.push(s.id);
            }
            None => {
                (s.rev, s.title_rev) = (rev, rev);
                s.blocks.iter_mut().for_each(|b| b.rev = rev);
                s.id = store::insert_slide(c, d.id, pos, s, rev)?;
                changed.push(s.id);
            }
        }
    }
    let all = d.look != was.look || (moved && numbered(&d.look.header));
    d.rev = rev;
    d.edited = now_ms();
    c.execute(
        "UPDATE decks SET title = ?2, data = ?3, starred = ?4, rev = ?5, slides = ?6, edited = ?7 WHERE id = ?1",
        params![d.id, rules::name_of(&d), store::deck_data(&d), d.starred, rev, d.slides.len() as i64, d.edited],
    )?;
    db::bump(c)?;
    Ok(Done { deck: d, changed, gone, all, change: 0 })
}

fn owner_line(c: &Connection, owner: &str, undone: bool) -> Out<Option<(i64, String, String, i64)>> {
    let order = if undone { "ASC" } else { "DESC" };
    let sql = format!("SELECT id, field, data, at FROM changes WHERE owner = ?1 AND undone = ?2 ORDER BY id {order} LIMIT 1");
    Ok(db::one(c, &sql, params![owner, undone], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?)
}

/// One line for undo. `again` makes the line from the first state when it goes on with the last one.
fn record(c: &Connection, owner: &str, what: &str, field: &str, diff: Diff, again: impl FnOnce(&Diff) -> Out<Diff>) -> Out<i64> {
    let now = now_ms();
    let redo = c.execute("DELETE FROM changes WHERE owner = ?1 AND undone = 1", [owner])?;
    if !field.is_empty()
        && redo == 0
        && let Some((id, last, data, at)) = owner_line(c, owner, false)?
        && last == field
        && (0..=TOGETHER_MS).contains(&(now - at))
    {
        let whole = again(&store::read(&data)?)?;
        if whole.is_empty() {
            c.execute("DELETE FROM changes WHERE id = ?1", [id])?;
        } else {
            c.execute("UPDATE changes SET data = ?2, at = ?3 WHERE id = ?1", params![id, store::text(&whole), now])?;
        }
        return Ok(id);
    }
    c.execute("INSERT INTO changes (owner, what, field, data, at) VALUES (?1, ?2, ?3, ?4, ?5)", params![owner, what, field, store::text(&diff), now])?;
    let id = c.last_insert_rowid();
    c.execute("DELETE FROM changes WHERE owner = ?1 AND id NOT IN (SELECT id FROM changes WHERE owner = ?1 ORDER BY id DESC LIMIT ?2)", params![owner, CHANGES_MAX])?;
    Ok(id)
}

/// Changes a deck. `field` names the one place that is written in, so that writing on there stays one change. Empty for anything else.
pub fn deck(c: &Connection, id: i64, what: &str, field: &str, work: impl FnOnce(&mut Deck) -> Out<()>) -> Out<Done> {
    let was = store::deck(c, id)?;
    if was.trashed.is_some() {
        return Err(user("error.deck_trashed"));
    }
    let mut d = was.clone();
    work(&mut d)?;
    if d.slides.len() > SLIDES_MAX {
        return Err(user("error.slides_many"));
    }
    for s in &mut d.slides {
        let old = was.slides.iter().find(|o| o.id == s.id);
        if old.is_none_or(|o| !same_slide(o, s)) {
            check::drop_dead_links(s, &was.slides);
            check::slide(s)?;
            // Words of the person: not an outline any more, and no answer that comes later may take their place.
            if old.is_some_and(|o| s.state == o.state && s.state != "done" && (o.title != s.title || o.blocks != s.blocks || o.layout != s.layout)) {
                s.state = "done".into();
                s.outline.clear();
            }
        }
    }
    check::deck(&d)?;
    if diff_deck(&was, &d).is_empty() {
        return Ok(Done { deck: was, changed: vec![], gone: vec![], all: false, change: 0 });
    }
    match what {
        "look" if was.look.theme != d.look.theme => store::keep_version(c, &was, "what.before_theme")?,
        "look" if was.look.ratio != d.look.ratio => store::keep_version(c, &was, "what.before_ratio")?,
        "ask" => store::keep_version(c, &was, "what.before_ask")?,
        "version" => store::keep_version(c, &was, "what.before_restore")?,
        "starred" => {}
        _ if now_ms() - store::last_version_at(c, id)?.unwrap_or(was.created) > VERSION_EVERY_MS => store::keep_version(c, &was, "what.auto")?,
        _ => {}
    }
    let mut done = save_deck(c, &was, d)?;
    let diff = diff_deck(&was, &done.deck);
    let now = &done.deck;
    done.change = record(c, &format!("deck:{id}"), what, field, diff, |last| Ok(diff_deck(&put_deck(&was, last, Side::Was)?, now)))?;
    Ok(done)
}

/// Writes into a slide what was made for it. Not a change of the person: undo passes over it. `None` when the slide is gone or
/// `work` says it is not wanted any more.
pub fn fill(c: &Connection, deck: i64, slide: i64, work: impl FnOnce(&mut Slide) -> bool) -> Out<Option<Done>> {
    let Some(was) = store::find_deck(c, deck)? else { return Ok(None) };
    let mut d = was.clone();
    let Some(s) = d.slides.iter_mut().find(|s| s.id == slide) else { return Ok(None) };
    if !work(s) {
        return Ok(None);
    }
    check::slide(s)?;
    Ok(Some(save_deck(c, &was, d)?))
}


fn draft_keys(p: &Plan) -> Map<String, Value> {
    let mut o = object(&p.draft);
    o.insert("step".into(), json!(p.step));
    o
}

fn diff_draft(was: &Plan, is: &Plan) -> Diff {
    let ids = |p: &Plan| p.items.iter().map(|i| i.id).collect::<Vec<i64>>();
    let (a, b) = (ids(was), ids(is));
    let of = |p: &Plan, id: i64| p.items.iter().find(|i| i.id == id).map(|i| json!([i.text, i.layout]));
    let all: HashSet<i64> = a.iter().chain(&b).copied().collect();
    let whole = all.into_iter().map(|id| (id, (of(was, id), of(is, id)))).filter(|(_, (x, y))| x != y).collect();
    let mut keys = diff_keys(&draft_keys(was), &draft_keys(is));
    // Going back over the start of the making does not unmake the deck.
    if is.step == "making" || is.step == "done" {
        keys.remove("step");
    }
    Diff { keys, order: (a != b).then_some((a, b)), whole, ..Diff::default() }
}

fn put_draft(p: &Plan, diff: &Diff, side: Side) -> Out<Plan> {
    let mut keys = draft_keys(p);
    put_keys(&mut keys, &diff.keys, side);
    let mut out = p.clone();
    out.step = keys.get("step").and_then(Value::as_str).unwrap_or("input").to_string();
    out.draft = store::read(&Value::Object(keys).to_string())?;
    for (id, turn) in &diff.whole {
        let had = out.items.iter().position(|i| i.id == *id);
        let new = side.of(turn).as_ref().map(|v| Item { id: *id, text: v[0].as_str().unwrap_or_default().into(), layout: v[1].as_str().unwrap_or_default().into(), rev: 0 });
        match (had, new) {
            (Some(at), Some(i)) => out.items[at] = i,
            (None, Some(i)) => out.items.push(i),
            (Some(at), None) => drop(out.items.remove(at)),
            (None, None) => {}
        }
    }
    by_order(&mut out.items, &diff.order, side, |i| i.id);
    Ok(out)
}

fn save_draft(c: &Connection, was: &Plan, mut p: Plan) -> Out<Plan> {
    let rev = was.rev + 1;
    let keep: HashSet<i64> = p.items.iter().map(|i| i.id).collect();
    for i in was.items.iter().filter(|i| !keep.contains(&i.id)) {
        c.execute("DELETE FROM outline_items WHERE id = ?1", [i.id])?;
    }
    for (pos, i) in p.items.iter_mut().enumerate() {
        match was.items.iter().position(|o| o.id == i.id) {
            Some(at) => {
                let o = &was.items[at];
                i.rev = if (&o.text, &o.layout) == (&i.text, &i.layout) { o.rev } else { rev };
                if i.rev == rev || at != pos {
                    c.execute("UPDATE outline_items SET pos = ?2, text = ?3, layout = ?4, rev = ?5 WHERE id = ?1", params![i.id, pos as i64, i.text, i.layout, i.rev])?;
                }
            }
            None => {
                i.id = store::insert_item(c, p.id, pos, i, rev)?;
                i.rev = rev;
            }
        }
    }
    p.rev = rev;
    p.edited = now_ms();
    c.execute("UPDATE drafts SET data = ?2, step = ?3, rev = ?4, edited = ?5 WHERE id = ?1", params![p.id, store::text(&p.draft), p.step, rev, p.edited])?;
    db::bump(c)?;
    Ok(p)
}

pub fn draft(c: &Connection, id: i64, what: &str, field: &str, work: impl FnOnce(&mut Plan) -> Out<()>) -> Out<Plan> {
    let was = store::draft(c, id)?;
    let mut p = was.clone();
    work(&mut p)?;
    check::plan(&p)?;
    if diff_draft(&was, &p).is_empty() {
        return Ok(was);
    }
    let p = save_draft(c, &was, p)?;
    record(c, &format!("draft:{id}"), what, field, diff_draft(&was, &p), |last| Ok(diff_draft(&put_draft(&was, last, Side::Was)?, &p)))?;
    Ok(p)
}


/// Whether there is something to undo, and to redo.
pub fn can(c: &Connection, owner: &str) -> Out<(bool, bool)> {
    Ok((owner_line(c, owner, false)?.is_some(), owner_line(c, owner, true)?.is_some()))
}

/// Whether the person changed anything but the star.
pub fn touched(c: &Connection, owner: &str) -> Out<bool> {
    Ok(db::count(c, "SELECT count(*) FROM changes WHERE owner = ?1 AND undone = 0 AND what <> 'starred'", [owner])? > 0)
}

pub enum Undone {
    Deck(Box<Done>),
    Draft(Box<Plan>),
}

pub fn undo(c: &Connection, owner: &str, redo: bool) -> Out<Undone> {
    let (kind, id) = owner.split_once(':').and_then(|(k, id)| Some((k, id.parse::<i64>().ok()?))).ok_or_else(store::bad)?;
    let nothing = || -> Fault { user(if redo { "error.no_redo" } else { "error.no_undo" }) };
    let line = owner_line(c, owner, redo)?;
    let side = if redo { Side::Is } else { Side::Was };
    let out = match kind {
        "deck" => {
            let was = store::deck(c, id)?;
            if was.trashed.is_some() {
                return Err(user("error.deck_trashed"));
            }
            let (change, _, data, _) = line.as_ref().ok_or_else(nothing)?;
            let next = put_deck(&was, &store::read(data)?, side)?;
            let mut done = save_deck(c, &was, next)?;
            done.change = *change;
            Undone::Deck(Box::new(done))
        }
        "draft" => {
            let was = store::draft(c, id)?;
            let (_, _, data, _) = line.as_ref().ok_or_else(nothing)?;
            let next = put_draft(&was, &store::read(data)?, side)?;
            Undone::Draft(Box::new(save_draft(c, &was, next)?))
        }
        _ => return Err(store::bad()),
    };
    if let Some((change, ..)) = line {
        // The next writing in the same place begins a new line, so that redo is not mixed into it.
        c.execute("UPDATE changes SET undone = ?2, at = 0 WHERE id = ?1", params![change, !redo])?;
    }
    Ok(out)
}
