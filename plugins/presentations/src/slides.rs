//! What can be done to the slides of a deck. The screen and the tools use the same.
use crate::cx::{arg, id};
use crate::edits::{self, Done};
use crate::model::*;
use crate::scene::Mode;
use crate::store::{self, bad};
use crate::{forms, view};
use plugin_kit::rpc::{Out, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{self, Value, json};

pub fn at(d: &Deck, slide: i64) -> Out<usize> {
    d.slides.iter().position(|s| s.id == slide).ok_or_else(|| user("error.slide_gone"))
}

fn slide_mut(d: &mut Deck, slide: i64) -> Out<&mut Slide> {
    let n = at(d, slide)?;
    Ok(&mut d.slides[n])
}

/// Every one of `ids` that is still there, in the order of the deck. None left is an error.
fn there(d: &Deck, ids: &[i64]) -> Out<Vec<i64>> {
    let all: Vec<i64> = d.slides.iter().map(|s| s.id).filter(|id| ids.contains(id)).collect();
    if all.is_empty() { Err(user("error.slide_gone")) } else { Ok(all) }
}

/// The slide as another one: new ids will be given, and it is no longer waiting for anything.
fn copy_of(s: &Slide) -> Slide {
    let mut new = Slide { id: 0, rev: 1, ..s.clone() };
    crate::check::drop_dead_links(&mut new, std::slice::from_ref(s));
    new
}

/// The new ones among the slides after a change, in their order.
pub fn added(done: &Done, before: &[i64]) -> Vec<i64> {
    done.deck.slides.iter().map(|s| s.id).filter(|id| !before.contains(id)).collect()
}

fn order(c: &Connection, deck: i64) -> Out<Vec<i64>> {
    Ok(store::deck(c, deck)?.slides.iter().map(|s| s.id).collect())
}

/// The place after the slide `after`: 0 is the beginning, and a slide that is gone means the end.
fn place_after(d: &Deck, after: i64) -> usize {
    if after == 0 { 0 } else { d.slides.iter().position(|s| s.id == after).map_or(d.slides.len(), |n| n + 1) }
}

pub fn insert(c: &Connection, deck: i64, after: i64, new: Vec<Slide>, what: &str) -> Out<(Done, Vec<i64>)> {
    let before = order(c, deck)?;
    let done = edits::deck(c, deck, what, "", |d| {
        let n = place_after(d, after);
        d.slides.splice(n..n, new);
        Ok(())
    })?;
    let ids = added(&done, &before);
    Ok((done, ids))
}

/// An empty slide with a line to write in.
pub fn blank() -> Slide {
    let mut s = Slide { layout: "body".into(), ..Slide::default() };
    s.push(Kind::Text { kind: "body".into(), runs: vec![] });
    s
}


/// `b3.i0.title` as block 3 and `["i0", "title"]`.
fn part_of(part: &str) -> Out<(u32, Vec<&str>)> {
    let mut pieces = part.split('.');
    let block = pieces.next().and_then(|b| b.strip_prefix('b')?.parse().ok()).ok_or_else(bad)?;
    Ok((block, pieces.collect()))
}

fn value<T: serde::de::DeserializeOwned>(v: &Value) -> Out<T> {
    serde_json::from_value(v.clone()).map_err(|_| bad())
}

fn index(name: &str, letter: char) -> Out<usize> {
    name.strip_prefix(letter).and_then(|n| n.parse().ok()).ok_or_else(bad)
}

fn text(v: &Value) -> Out<String> {
    v.as_str().map(String::from).ok_or_else(bad)
}

fn put_part(b: &mut Block, path: &[&str], v: &Value) -> Out<()> {
    let gone = || user("error.changed_elsewhere");
    match (&mut b.kind, path) {
        (Kind::Text { runs, .. } | Kind::Quote { runs, .. } | Kind::Fold { runs, .. }, []) => *runs = value(v)?,
        (Kind::List { items, .. }, []) => *items = value(v)?,
        (Kind::List { items, .. }, [line, "done"]) => items.get_mut(index(line, 'l')?).ok_or_else(gone)?.done = v.as_bool().ok_or_else(bad)?,
        (Kind::Quote { by, .. }, ["by"]) => *by = value(v)?,
        (Kind::Fold { title, .. }, ["title"]) => *title = value(v)?,
        (Kind::Fold { open, .. }, ["toggle"]) => *open = v.as_bool().unwrap_or(!*open),
        (Kind::Picture { pic, width }, []) => {
            *pic = value(v)?;
            if let Some(w) = v["width"].as_u64() {
                *width = u8::try_from(w).map_err(|_| bad())?;
            }
        }
        (Kind::Group { items, .. }, [n, what]) => {
            let item = items.get_mut(index(n, 'i')?).ok_or_else(gone)?;
            match *what {
                "title" => item.title = value(v)?,
                "text" => item.text = value(v)?,
                "value" => item.value = text(v)?.trim().into(),
                "icon" => item.icon = text(v)?,
                "pic" => item.pic = v.as_i64().or(v["pic"].as_i64()).ok_or_else(bad)?,
                _ => return Err(bad()),
            }
        }
        (Kind::Table { rows, .. } | Kind::Chart { rows, .. }, []) => *rows = value(v)?,
        (Kind::Table { rows, .. } | Kind::Chart { rows, .. }, [row, col]) => {
            *rows.get_mut(index(row, 'c')?).and_then(|r| r.get_mut(col.parse::<usize>().ok()?)).ok_or_else(gone)? = text(v)?;
        }
        _ => return Err(bad()),
    }
    Ok(())
}

/// The pictures that stand somewhere on the slide now are not spare any more.
fn placed(s: &mut Slide) {
    if s.spare.is_empty() {
        return;
    }
    let mut used = vec![];
    store::pics_in(&json!([s.accent, s.ground, s.blocks]), &mut used);
    s.spare.retain(|p| !used.contains(p));
}

pub fn part(c: &Connection, a: &Value) -> Out<Done> {
    let (deck, slide, name) = (id(a, "deck")?, id(a, "slide")?, arg::<String>(a, "part")?);
    let seen = if a["force"] == true { None } else { a["seen"].as_i64() };
    let newer = |rev: i64| seen.is_some_and(|seen| rev > seen);
    let changed = || user("error.changed_elsewhere");
    edits::deck(c, deck, "part", &format!("{slide}.{name}"), |d| {
        let s = slide_mut(d, slide)?;
        match name.as_str() {
            "title" if newer(s.title_rev) => Err(changed()),
            "title" => {
                s.title = value(&a["value"])?;
                Ok(())
            }
            "accent" => {
                s.accent = value(&a["value"])?;
                placed(s);
                Ok(())
            }
            _ => {
                let (block, path) = part_of(&name)?;
                let b = s.blocks.iter_mut().find(|b| b.id == block).ok_or_else(changed)?;
                if newer(b.rev) {
                    return Err(changed());
                }
                put_part(b, &path, &a["value"])?;
                placed(s);
                Ok(())
            }
        }
    })
}

/// The answer names the blocks that were put in.
pub fn block(c: &Connection, a: &Value) -> Out<(Done, Vec<u32>)> {
    let (deck, slide, op) = (id(a, "deck")?, id(a, "slide")?, arg::<String>(a, "op")?);
    let target = a["block"].as_u64().or(a["block"]["id"].as_u64()).unwrap_or(0) as u32;
    let read = |v: &Value| -> Out<Block> {
        let mut v = v.clone();
        if v.is_object() && v["id"].is_null() {
            v["id"] = json!(0);
        }
        value(&v)
    };
    let seen = if a["force"] == true { None } else { a["seen"].as_i64() };
    let mut new = vec![];
    let done = edits::deck(c, deck, "block", "", |d| {
        let s = slide_mut(d, slide)?;
        let n = s.blocks.iter().position(|b| b.id == target);
        let after = a["after"].as_u64().unwrap_or(0) as u32;
        let place = |s: &Slide| if after == 0 { 0 } else { s.blocks.iter().position(|b| b.id == after).map_or(s.blocks.len(), |n| n + 1) };
        let mut fresh = |s: &mut Slide, mut b: Block, was: u32| {
            if b.id == 0 || b.id != was {
                s.last_block += 1;
                b.id = s.last_block;
            }
            new.push(b.id);
            b
        };
        let stale = |s: &Slide, n: usize| seen.is_some_and(|seen| s.blocks[n].rev > seen);
        match (op.as_str(), n) {
            ("add", _) => {
                let b = read(&a["block"])?;
                let n = place(s);
                let b = fresh(s, b, 0);
                s.blocks.insert(n, b);
            }
            (_, None) => return Err(user("error.changed_elsewhere")),
            ("set" | "replace", Some(n)) if stale(s, n) => return Err(user("error.changed_elsewhere")),
            ("set", Some(n)) => {
                let b = read(&a["block"])?;
                new.push(b.id);
                s.blocks[n] = b;
            }
            ("replace", Some(n)) => {
                let all = a["blocks"].as_array().ok_or_else(bad)?.iter().map(read).collect::<Out<Vec<Block>>>()?;
                let mut kept = target;
                let all: Vec<Block> = all
                    .into_iter()
                    .map(|b| {
                        let b = fresh(s, b, kept);
                        if b.id == target {
                            kept = 0;
                        }
                        b
                    })
                    .collect();
                s.blocks.splice(n..=n, all);
            }
            ("delete", Some(n)) => drop(s.blocks.remove(n)),
            ("move", Some(n)) => {
                let b = s.blocks.remove(n);
                let n = place(s);
                s.blocks.insert(n, b);
            }
            _ => return Err(bad()),
        }
        // A slide whose layout was one form follows the block when that changes.
        let forms: Vec<&str> = s.blocks.iter().filter_map(|b| if let Kind::Group { form, .. } = &b.kind { Some(form.as_str()) } else { None }).collect();
        if FORMS.contains(&s.layout.as_str()) && !forms.contains(&s.layout.as_str()) {
            s.layout = forms.first().map_or("body".to_string(), |f| f.to_string());
        }
        placed(s);
        Ok(())
    })?;
    Ok((done, new))
}

/// What holds for a slide and not for its words.
pub fn set(c: &Connection, deck: i64, slides: &[i64], v: &Value) -> Out<Done> {
    set_seen(c, deck, slides, v, None)
}

/// `was`: the notes as the person saw them. When they are others by now, the new ones do not take their place.
pub fn set_seen(c: &Connection, deck: i64, slides: &[i64], v: &Value, was: Option<&str>) -> Out<Done> {
    let field = match v.as_object() {
        Some(o) if o.len() == 1 && slides.len() == 1 && (o.contains_key("notes") || o.contains_key("ground")) => format!("{}.{}", slides[0], o.keys().next().map(String::as_str).unwrap_or_default()),
        _ => String::new(),
    };
    edits::deck(c, deck, "set", &field, |d| {
        let all = there(d, slides)?;
        for s in d.slides.iter_mut().filter(|s| all.contains(&s.id)) {
            for (k, v) in v.as_object().ok_or_else(bad)? {
                match k.as_str() {
                    "valign" => s.valign = text(v)?,
                    "title_align" => s.title_align = text(v)?,
                    "hidden" => s.hidden = v.as_bool().ok_or_else(bad)?,
                    "no_header" => s.no_header = v.as_bool().ok_or_else(bad)?,
                    "notes" => {
                        let new = text(v)?;
                        if was.is_some_and(|was| s.notes != was && s.notes != new) {
                            return Err(user("error.changed_elsewhere"));
                        }
                        s.notes = new;
                    }
                    "accent" => {
                        let mut whole = json!(s.accent);
                        merge(&mut whole, v);
                        s.accent = value(&whole)?;
                    }
                    "ground" => {
                        let mut whole = json!(s.ground);
                        merge(&mut whole, v);
                        s.ground = value(&whole)?;
                    }
                    "numbers" => s.numbers = value(v)?,
                    _ => return Err(bad()),
                }
            }
            placed(s);
        }
        Ok(())
    })
}

pub fn merge(to: &mut Value, from: &Value) {
    if let (Some(to), Some(from)) = (to.as_object_mut(), from.as_object()) {
        to.extend(from.iter().map(|(k, v)| (k.clone(), v.clone())));
    }
}

pub fn layout(c: &Connection, deck: i64, slide: i64, to: &str) -> Out<Done> {
    edits::deck(c, deck, "layout", "", |d| {
        let lang = d.look.lang.clone();
        forms::shift(slide_mut(d, slide)?, to, &lang)
    })
}

pub fn layouts(cx: &crate::cx::Cx, c: &Connection, deck: i64, slide: i64) -> Out<Value> {
    let d = store::deck(c, deck)?;
    let n = at(&d, slide)?;
    let place = view::places(&d.slides)[n];
    let all = LAYOUTS
        .iter()
        .filter(|l| **l != "free")
        .map(|l| {
            let mut s = d.slides[n].clone();
            let why = forms::shift(&mut s, l, &d.look.lang).err().map(|e| e.1).unwrap_or_default();
            let v = view::loose(cx, c, &d.look, &s, place, Mode::Edit)?;
            Ok(json!({ "id": l, "ok": why.is_empty(), "why": why, "svg": v["scene"]["svg"] }))
        })
        .collect::<Out<Vec<Value>>>()?;
    Ok(json!({ "layouts": all }))
}


pub fn delete(c: &Connection, deck: i64, ids: &[i64]) -> Out<Done> {
    edits::deck(c, deck, "delete", "", |d| {
        let all = there(d, ids)?;
        d.slides.retain(|s| !all.contains(&s.id));
        Ok(())
    })
}

pub fn duplicate(c: &Connection, deck: i64, ids: &[i64]) -> Out<(Done, Vec<i64>)> {
    let before = order(c, deck)?;
    let done = edits::deck(c, deck, "duplicate", "", |d| {
        let all = there(d, ids)?;
        let n = at(d, *all.last().expect("not empty"))? + 1;
        let new: Vec<Slide> = d.slides.iter().filter(|s| all.contains(&s.id)).map(copy_of).collect();
        d.slides.splice(n..n, new);
        Ok(())
    })?;
    let ids = added(&done, &before);
    Ok((done, ids))
}

/// `true` when the slide to go after is gone and they went to the end.
pub fn relocate(c: &Connection, deck: i64, ids: &[i64], after: i64) -> Out<(Done, bool)> {
    let mut lost = false;
    let done = edits::deck(c, deck, "move", "", |d| {
        let all = there(d, ids)?;
        // After one of the moved ones means: where that one stands.
        let mut after = after;
        while all.contains(&after) {
            let n = at(d, after)?;
            after = if n == 0 { 0 } else { d.slides[n - 1].id };
        }
        let (go, stay): (Vec<Slide>, Vec<Slide>) = std::mem::take(&mut d.slides).into_iter().partition(|s| all.contains(&s.id));
        d.slides = stay;
        lost = after != 0 && !d.slides.iter().any(|s| s.id == after);
        let n = place_after(d, after);
        d.slides.splice(n..n, go);
        Ok(())
    })?;
    Ok((done, lost))
}

pub fn copies(c: &Connection, deck: i64, ids: &[i64]) -> Out<Vec<Slide>> {
    let d = store::deck(c, deck)?;
    let all = there(&d, ids)?;
    Ok(d.slides.iter().filter(|s| all.contains(&s.id)).map(copy_of).collect())
}

/// Splits a text of the block at a letter: `{ "<part>": 12 }`. The rest goes to the new slide.
fn cut_text(b: &mut Block, cut: &Value) -> Option<Kind> {
    let (_, letter) = cut.as_object()?.iter().next()?;
    let letter = letter.as_u64()? as usize;
    let Kind::Text { kind, runs } = &mut b.kind else { return None };
    let all = plain(runs);
    let byte = all.char_indices().nth(letter).map_or(all.len(), |(n, _)| n);
    let rest = forms::slice(runs, byte, all.len());
    *runs = forms::slice(runs, 0, byte);
    Some(Kind::Text { kind: kind.clone(), runs: rest })
}

pub fn split(c: &Connection, a: &Value) -> Out<(Done, Vec<i64>)> {
    let (deck, slide, block) = (id(a, "deck")?, id(a, "slide")?, id(a, "block")? as u32);
    let before = order(c, deck)?;
    let done = edits::deck(c, deck, "split", "", |d| {
        let n = at(d, slide)?;
        let s = &mut d.slides[n];
        let from = s.blocks.iter().position(|b| b.id == block).ok_or_else(|| user("error.changed_elsewhere"))?;
        let cut = if a["at"].is_object() { cut_text(&mut s.blocks[from], &a["at"]) } else { None };
        let rest = s.blocks.split_off(if cut.is_some() { from + 1 } else { from });
        let mut new = Slide { layout: "body".into(), ground: s.ground.clone(), valign: s.valign.clone(), ..Slide::default() };
        new.blocks = cut.map(|kind| Block { id: 0, align: String::new(), rev: 0, kind }).into_iter().chain(rest).collect();
        for (i, b) in new.blocks.iter_mut().enumerate() {
            b.id = i as u32 + 1;
        }
        new.last_block = new.blocks.len() as u32;
        // A heading at the cut is the title of the new slide.
        if let Some(Block { kind: Kind::Text { kind, runs }, .. }) = new.blocks.first()
            && kind.starts_with('h')
        {
            new.title = runs.clone();
            new.blocks.remove(0);
        }
        for s in [&mut new, &mut d.slides[n]] {
            s.layout = settled(s);
        }
        d.slides.insert(n + 1, new);
        Ok(())
    })?;
    let ids = added(&done, &before);
    Ok((done, ids))
}

/// The layout that says what is on the slide after blocks came or went.
fn settled(s: &Slide) -> String {
    if !(FORMS.contains(&s.layout.as_str()) || ["quote", "table", "chart", "fold", "body"].contains(&s.layout.as_str())) {
        return s.layout.clone();
    }
    match s.blocks.iter().map(|b| &b.kind).collect::<Vec<_>>()[..] {
        [Kind::Group { form, .. }] => form.clone(),
        [Kind::Quote { .. }] => "quote".into(),
        [Kind::Table { .. }] => "table".into(),
        [Kind::Chart { .. }] => "chart".into(),
        _ => "body".into(),
    }
}

pub fn join(c: &Connection, deck: i64, slide: i64) -> Out<Done> {
    edits::deck(c, deck, "merge", "", |d| {
        let n = at(d, slide)?;
        if n == 0 {
            return Err(user("error.no_slide_above"));
        }
        let from = d.slides.remove(n);
        let to = &mut d.slides[n - 1];
        if !plain(&from.title).trim().is_empty() {
            if to.title.is_empty() {
                to.title = from.title;
            } else {
                to.push(Kind::Text { kind: "h3".into(), runs: from.title });
            }
        }
        for b in from.blocks {
            to.push(b.kind).align = b.align;
        }
        if !from.notes.trim().is_empty() {
            to.notes = [to.notes.trim(), from.notes.trim()].iter().filter(|n| !n.is_empty()).copied().collect::<Vec<_>>().join("\n");
        }
        let pic = from.accent.pic;
        if pic.pic != 0 {
            if to.accent.at != "none" && to.accent.pic.pic == 0 { to.accent.pic = pic } else { to.spare.push(pic.pic) }
        }
        to.spare.extend(from.spare);
        for n in from.numbers {
            if !to.numbers.contains(&n) {
                to.numbers.push(n);
            }
        }
        to.layout = settled(to);
        Ok(())
    })
}

pub fn set_deck(c: &Connection, deck: i64, v: &Value) -> Out<Done> {
    let has = |k: &str| !v[k].is_null();
    let (what, field) = if has("theme") || has("ratio") { ("look", "") } else if has("starred") && !has("title") && !has("header") { ("starred", "") } else if has("title") { ("title", "title") } else { ("header", "header") };
    edits::deck(c, deck, what, field, |d| {
        if has("title") {
            d.title = arg::<String>(v, "title")?.trim().to_string();
        }
        if has("starred") {
            d.starred = arg(v, "starred")?;
        }
        d.look = look(&d.look, v)?;
        Ok(())
    })
}

/// The look with what `v` has of theme, ratio and header.
pub fn look(old: &Look, v: &Value) -> Out<Look> {
    let mut l = old.clone();
    if !v["theme"].is_null() {
        l.theme = arg(v, "theme")?;
    }
    if !v["ratio"].is_null() {
        l.ratio = arg(v, "ratio")?;
    }
    if !v["header"].is_null() {
        let mut whole = json!(l.header);
        merge(&mut whole, &v["header"]);
        l.header = value(&whole)?;
    }
    Ok(l)
}

pub fn pasted(v: &Value) -> Out<Vec<Slide>> {
    let all: Vec<Slide> = value(v)?;
    if all.is_empty() || all.len() > SLIDES_MAX {
        return Err(bad());
    }
    Ok(all.into_iter().map(|s| Slide { state: if s.state == "wait" { "done".into() } else { s.state.clone() }, outline: String::new(), ..s }).collect())
}
