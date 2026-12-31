//! What the actions of the tools would do now, and the cards of those that ask.
use super::run::{need, plainly};
use super::*;
use crate::cx::{Cx, ids};
use crate::edits::Done;
use crate::model::*;
use crate::store::{self, Item};
use crate::words::{self, SlideWords};
use crate::{app, ask, check, drafts, files, make, rules, sample, slides, view};
use plugin_kit::rpc::{Fault, Out, Rpc};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{self, Value, json};
use plugin_kit::tools::{Asked, Plan, done, tell};

/// Decks named on a card.
const NAMED: usize = 10;

pub fn plan(a: &Asked, cx: Cx) -> Out<Plan> {
    let texts = cx.env.texts.clone();
    let planned = match a.tool {
        EDIT if a.action == "purge" => purge(a, cx),
        EDIT_SLIDE if a.action == "find_picture" => find_picture(a, cx),
        MAKE_PHOTOS => make_photos(a, cx),
        READ_PAGE => read_page(a, cx),
        _ => {
            let (tool, action, args) = (a.tool.to_string(), a.action.to_string(), a.args.clone());
            let texts = texts.clone();
            Ok(Plan::quiet(move |c| quiet(&cx, c, &tool, &action, &args).map_err(|e| plainly(&texts, e))))
        }
    };
    planned.map_err(|e| plainly(&texts, e))
}

fn quiet(cx: &Cx, c: &Connection, tool: &str, action: &str, a: &Value) -> Rpc {
    match tool {
        EDIT_DRAFT => draft(cx, c, action, a),
        EDIT => deck(cx, c, action, a),
        EDIT_SLIDE => slide(cx, c, action, a),
        EDIT_SUGGESTION => suggestion(cx, c, action, a),
        EDIT_VERSION => {
            let v = need(a, "version")?;
            if action == "copy" {
                return done("Copied into a new deck.", json!({ "deck": app::copy_version(cx, c, v)? }));
            }
            changed("The deck is that version again. How it was before is kept as a version.", &app::restore_version(c, v)?)
        }
        SAMPLE if action == "clear" => {
            let v = sample::clear(c)?;
            done(format!("{} made-up decks removed, {} that the person changed kept.", v["removed"], v["kept"]), v)
        }
        SAMPLE => {
            let added = sample::load(cx, c)?;
            done(if added { "Two made-up decks and a draft added." } else { "The made-up decks are there already." }, json!({ "added": added }))
        }
        _ => Err(tell(format!("unknown tool: {tool}"))),
    }
}

/// What a change did, short: the ids an assistant goes on with.
fn changed(said: &str, d: &Done) -> Rpc {
    if d.change == 0 && !d.all {
        return done("Nothing changed: it is like that already.", json!({ "deck": d.deck.id }));
    }
    done(said, json!({ "deck": d.deck.id, "changed": d.changed, "removed": d.gone, "slides": d.deck.slides.len() }))
}

fn text(a: &Value, key: &str) -> Out<String> {
    a[key].as_str().map(String::from).ok_or_else(|| tell(format!("`{key}` must be a text. Nothing was changed.")))
}

fn some_ids(a: &Value, key: &str) -> Out<Vec<i64>> {
    let all = ids(a, key);
    if all.is_empty() { Err(tell(format!("`{key}` must be a list of ids with at least one. Nothing was changed."))) } else { Ok(all) }
}

fn draft(cx: &Cx, c: &Connection, action: &str, a: &Value) -> Rpc {
    let settings = || a["settings"].as_object().map(|_| &a["settings"]).ok_or_else(|| tell("`settings` must be an object, such as {\"input\": \"the topic\"}."));
    let shown = |said: &str, p: &store::Plan| {
        let items: Vec<Value> = p.items.iter().enumerate().map(|(n, i)| json!({ "n": n + 1, "id": i.id, "title": rules::title_of(&i.text).0 })).collect();
        done(said, json!({ "draft": p.id, "step": p.step, "items": items }))
    };
    match action {
        "add" => match drafts::save(cx, c, 0, settings()?)? {
            Some(p) => shown(&format!("A draft is there. {MAKE} `outline` writes its outline, or give one with `set_outline`."), &p),
            None => Err(tell("`settings.input` must hold the topic or the text.")),
        },
        "set" => {
            let p = drafts::save(cx, c, need(a, "draft")?, settings()?)?.ok_or_else(|| tell("Nothing was changed."))?;
            shown("Settings changed.", &p)
        }
        "set_outline" => {
            let texts: Vec<String> = a["outline"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
            if texts.iter().all(|t| t.trim().is_empty()) {
                return Err(tell("`outline` must be a list of texts, one for each slide. Nothing was changed."));
            }
            shown("The outline is written anew.", &drafts::set_outline(c, need(a, "draft")?, texts)?)
        }
        "delete" | "restore" => {
            let id = need(a, "draft")?;
            drafts::remove(c, id, action == "restore")?;
            done(if action == "delete" { "The draft is removed. `restore` brings it back." } else { "The draft is back." }, json!({ "draft": id }))
        }
        _ => {
            let id = need(a, "draft")?;
            let op = action.trim_end_matches("_item");
            let op = if op == "change" { "set" } else { op };
            let mut args = json!({ "draft": id, "id": a["item"], "after": a["after"], "texts": a["texts"] });
            if matches!(op, "set" | "add") {
                args["text"] = json!(text(a, "text")?);
            }
            if op != "add" {
                need(a, "item")?;
            }
            if op == "move" {
                need(a, "after")?;
            }
            let before: Vec<Item> = store::draft(c, id)?.items;
            let (p, _) = drafts::item(c, op, &args)?;
            shown(if p.items == before { "Nothing changed: it is like that already." } else { "The outline is changed." }, &p)
        }
    }
}

fn deck(cx: &Cx, c: &Connection, action: &str, a: &Value) -> Rpc {
    match action {
        "add_blank" => done("A new deck with an empty cover.", json!({ "deck": app::blank_deck(c, a["language"].as_str().unwrap_or(&cx.env.lang))? })),
        "rename" => changed("Renamed.", &slides::set_deck(c, need(a, "deck")?, &json!({ "title": text(a, "title")? }))?),
        "duplicate" => done("Copied.", json!({ "deck": app::duplicate_deck(cx, c, need(a, "deck")?)? })),
        "favorite" => changed("Changed.", &slides::set_deck(c, need(a, "deck")?, &json!({ "starred": a["favorite"] != false }))?),
        "set_look" => {
            if a["theme"].is_null() && a["ratio"].is_null() {
                return Err(tell("Give `theme`, `ratio` or both."));
            }
            changed("The deck looks different now. The words are the same.", &slides::set_deck(c, need(a, "deck")?, &json!({ "theme": a["theme"], "ratio": a["ratio"] }))?)
        }
        "set_header" => changed("Header and footer changed.", &slides::set_deck(c, need(a, "deck")?, &json!({ "header": a["header"].as_object().ok_or_else(|| tell("`header` must be an object, such as {\"br\": {\"kind\": \"number\"}}."))? }))?),
        "trash" | "restore" => {
            let all = some_ids(a, "decks")?;
            let n = app::set_trashed(cx, c, &all, action == "trash")?;
            done(format!("{n} decks {}.", if action == "trash" { "put into the trash" } else { "taken out of the trash" }), json!({ "decks": all, "count": n }))
        }
        _ => Err(tell(format!("unknown action: {action}"))),
    }
}

/// The slides there are, for a call that named one that is not there.
fn known(c: &Connection, deck: i64, wanted: &[i64]) -> Out<()> {
    let d = store::deck(c, deck)?;
    let missing: Vec<String> = wanted.iter().filter(|id| **id != 0 && !d.slides.iter().any(|s| s.id == **id)).map(i64::to_string).collect();
    if missing.is_empty() {
        return Ok(());
    }
    let all: Vec<String> = d.slides.iter().take(60).enumerate().map(|(n, s)| format!("{} ({}. {})", s.id, n + 1, plain(&s.title).chars().take(40).collect::<String>().replace('\n', " "))).collect();
    Err(tell(format!("Deck {deck} has no slide {}. Nothing was changed. Its slides are: {}", missing.join(", "), all.join("; "))))
}

fn content(old: Option<&Slide>, v: &Value) -> Out<SlideWords> {
    let mut whole = json!(old.map(words::of).unwrap_or_default());
    slides::merge(&mut whole, v);
    serde_json::from_value(whole).map_err(|e| tell(format!("`content` cannot be read: {e}. Nothing was changed.")))
}

/// Puts the given words into the slide. What is not named stays, with its formatting.
fn reword(s: &mut Slide, v: &Value, lang: &str) -> Out<()> {
    let o = v.as_object().ok_or_else(|| tell("`content` must be an object with the fields of a slide."))?;
    let w = content(Some(s), v)?;
    if !w.layout.is_empty() && !LAYOUTS.contains(&w.layout.as_str()) {
        return Err(tell(format!("`layout` must be one of: {}", LAYOUTS.join(", "))));
    }
    let small = o.keys().all(|k| ["title", "notes", "picture"].contains(&k.as_str()));
    if small {
        if o.contains_key("title") {
            s.title = runs(w.title.trim());
        }
        (s.notes, s.picture) = (w.notes, w.picture);
        return Ok(());
    }
    let mut new = words::rewrite(s, &w, lang);
    if o.contains_key("notes") {
        new.notes = w.notes;
    }
    *s = new;
    Ok(())
}

fn put_blocks(s: &mut Slide, all: &[Value]) -> Out<()> {
    for v in all {
        let id = v["id"].as_u64().unwrap_or(0) as u32;
        let at = s.blocks.iter().position(|b| b.id == id && id != 0);
        if id != 0 && at.is_none() {
            let there: Vec<String> = s.blocks.iter().map(|b| b.id.to_string()).collect();
            return Err(tell(format!("Slide {} has no block {id}. Its blocks are: {}. Nothing was changed.", s.id, there.join(", "))));
        }
        if v["delete"] == true {
            at.map(|at| s.blocks.remove(at));
            continue;
        }
        let mut v = v.clone();
        v["id"] = json!(id);
        let mut b: Block = serde_json::from_value(v).map_err(|e| tell(format!("A block cannot be read: {e}. Nothing was changed.")))?;
        match at {
            Some(at) => s.blocks[at] = b,
            None => {
                s.last_block += 1;
                b.id = s.last_block;
                s.blocks.push(b);
            }
        }
    }
    Ok(())
}

fn slide(cx: &Cx, c: &Connection, action: &str, a: &Value) -> Rpc {
    let deck = need(a, "deck")?;
    let many = || some_ids(a, "slides");
    let mut named = ids(a, "slides");
    named.extend(a["slide"].as_i64());
    if action != "copy_to" {
        named.extend(a["after"].as_i64());
    }
    known(c, deck, &named)?;
    let set = |v: Value| slides::set(c, deck, &many()?, &v);
    match action {
        "add" => {
            let new = content(None, &a["content"])?.slide(&store::deck(c, deck)?.look.lang);
            let (d, ids) = slides::insert(c, deck, a["after"].as_i64().ok_or_else(|| tell("`after` must be the id of a slide, or 0 for the beginning."))?, vec![new], "add")?;
            done("Slide added.", json!({ "deck": d.deck.id, "slide": ids.first() }))
        }
        "change" => {
            let id = need(a, "slide")?;
            let blocks = a["blocks"].as_array().filter(|b| !b.is_empty());
            if a["content"].is_null() && blocks.is_none() {
                return Err(tell("Give `content` with the fields that change, or `blocks`."));
            }
            changed("Slide changed.", &crate::edits::deck(c, deck, "change", "", |d| {
                let n = slides::at(d, id)?;
                let lang = d.look.lang.clone();
                let s = &mut d.slides[n];
                if !a["content"].is_null() {
                    reword(s, &a["content"], &lang)?;
                }
                put_blocks(s, blocks.map(Vec::as_slice).unwrap_or_default())
            })?)
        }
        "set_layout" => {
            let (id, to) = (need(a, "slide")?, text(a, "layout")?);
            match slides::layout(c, deck, id, &to) {
                Err(e) if e.1.starts_with("error.layout_") || e.1 == "error.too_long" => Err(cannot(cx, c, deck, id, e)),
                d => changed("Laid out anew. The words are the same.", &d?),
            }
        }
        "set_background" => {
            let b = &a["background"];
            let mut v = json!({});
            let mut ground = json!({});
            for (from, to) in [("color", "color"), ("dim", "dim")] {
                if !b[from].is_null() {
                    ground[to] = b[from].clone();
                }
            }
            if b["remove_picture"] == true {
                ground["pic"] = json!(0);
            }
            if ground != json!({}) {
                v["ground"] = ground;
            }
            if !b["picture_place"].is_null() {
                v["accent"] = json!({ "at": b["picture_place"] });
            }
            if !b["words_at"].is_null() {
                v["valign"] = b["words_at"].clone();
            }
            if !b["no_header"].is_null() {
                v["no_header"] = b["no_header"].clone();
            }
            if v == json!({}) {
                return Err(tell("`background` must hold at least one of color, dim, remove_picture, picture_place, words_at, no_header."));
            }
            changed("Background changed.", &set(v)?)
        }
        "move" => changed("Moved.", &slides::relocate(c, deck, &many()?, need(a, "after")?)?.0),
        "duplicate" => {
            let (d, ids) = slides::duplicate(c, deck, &many()?)?;
            done("Copied.", json!({ "deck": d.deck.id, "slides": ids }))
        }
        "copy_to" => {
            let to = need(a, "to")?;
            let after = a["after"].as_i64().unwrap_or(0);
            known(c, to, &[after])?;
            let (d, ids) = slides::insert(c, to, after, slides::copies(c, deck, &many()?)?, "paste")?;
            done("Copied. They take the theme of that deck.", json!({ "deck": d.deck.id, "slides": ids }))
        }
        "hide" => changed(if a["hidden"] == false { "Shown again." } else { "Hidden." }, &set(json!({ "hidden": a["hidden"] != false }))?),
        "split" => {
            let (d, ids) = slides::split(c, &json!({ "deck": deck, "slide": need(a, "slide")?, "block": need(a, "block")? }))?;
            done("Parted.", json!({ "deck": d.deck.id, "new_slide": ids.first() }))
        }
        "merge" => changed("Joined with the slide above.", &slides::join(c, deck, need(a, "slide")?)?),
        "delete" => changed("Removed. presentations_undo brings them back.", &slides::delete(c, deck, &many()?)?),
        "confirm_numbers" => changed("Marked as checked.", &set(json!({ "numbers": [] }))?),
        "remove_picture" => {
            let part = a["part"].as_str().unwrap_or("accent");
            let id = need(a, "slide")?;
            let d = if part == "background" { slides::set(c, deck, &[id], &json!({ "ground": { "pic": 0 } }))? } else { ask::hang(c, deck, id, part.trim_end_matches(".pic"), 0, "cover")? };
            changed("The picture is off the slide.", &d)
        }
        "draw_picture" => {
            let v = ask::draw(cx, c, None, a)?;
            done(format!("It is being drawn. {PROGRESS} says when it is there."), json!({ "key": v["job"]["key"] }))
        }
        _ => Err(tell(format!("unknown action: {action}"))),
    }
}

/// Why a layout does not fit, and which ones do.
fn cannot(cx: &Cx, c: &Connection, deck: i64, slide: i64, e: Fault) -> Fault {
    let fits = store::deck(c, deck).ok().and_then(|d| Some((d.slides.into_iter().find(|s| s.id == slide)?, d.look.lang))).map(|(s, lang)| LAYOUTS.iter().filter(|l| **l != "free" && crate::forms::shift(&mut s.clone(), l, &lang).is_ok()).copied().collect::<Vec<_>>().join(", ")).unwrap_or_default();
    let why = plainly(&cx.env.texts, e).1;
    tell(format!("{} This slide can be: {fits}. Nothing was changed.", why.split(" Try ").next().unwrap_or_default()))
}

fn suggestion(cx: &Cx, c: &Connection, action: &str, a: &Value) -> Rpc {
    let deck = need(a, "deck")?;
    match action {
        "ask" => {
            let mut named = ids(a, "slides");
            named.extend(a["add_after"].as_i64());
            known(c, deck, &named)?;
            let v = ask::start(cx, c, None, ask::Ask::of(&json!({ "deck": deck, "ids": a["slides"], "words": a["words"], "quick": a["quick"], "lang": a["language"], "add_after": a["add_after"], "count": a["count"] }))?)?;
            done(format!("Asked. {PROGRESS} says when the suggestion is there, {SUGGESTIONS} shows it."), json!({ "key": v["job"]["key"] }))
        }
        "accept" => changed("Accepted. presentations_undo takes it back.", &ask::take(c, deck, a["force"] == true)?),
        _ => {
            let there = ask::drop_it(c, deck)?;
            done(if there { "Discarded." } else { "There was no suggestion." }, json!({ "deck": deck }))
        }
    }
}


/// The work of a card, with its errors for an assistant.
fn card(title: String, rows: Vec<(String, String)>, touches: String, cx: Cx, work: impl FnOnce(&Cx, &Connection) -> Rpc + 'static) -> Plan {
    Plan::card(title, rows, &touches, move |c| {
        let out = work(&cx, c);
        out.map_err(|e| plainly(&cx.env.texts, e))
    })
}

fn named(cx: &Cx, a: &Asked, d: &Deck) -> String {
    let name = rules::name_of(d);
    if name.is_empty() { a.t("what.untitled", &[]) } else { view::shown_name(cx, &name) }
}

fn purge(a: &Asked, cx: Cx) -> Out<Plan> {
    let all = some_ids(a.args, "decks")?;
    let decks = all.iter().map(|id| store::deck(a.db, *id).map_err(|_| tell(format!("There is no deck {id}. Nothing was removed. {FIND} lists the decks.")))).collect::<Out<Vec<Deck>>>()?;
    let mut lines: Vec<String> = decks.iter().take(NAMED).map(|d| format!("{} ({})", named(&cx, a, d), a.t("card.slides_n", &[("n", d.slides.len().to_string())]))).collect();
    if decks.len() > NAMED {
        lines.push(a.t("card.more", &[("n", (decks.len() - NAMED).to_string())]));
    }
    let title = if decks.len() == 1 { a.t("card.purge", &[]) } else { a.t("card.purge_many", &[("n", decks.len().to_string())]) };
    let rows = vec![(a.t("card.decks", &[]), lines.join("\n")), (a.t("card.after", &[]), a.t("card.forever", &[]))];
    let touches = decks.iter().map(|d| format!("{}:{}:{}", d.id, d.rev, d.slides.len())).collect::<Vec<_>>().join(",");
    Ok(card(title, rows, touches, cx, move |cx, c| {
        app::purge(cx, c, &all)?;
        done(format!("{} decks removed for good.", all.len()), json!({ "removed": all }))
    }))
}

fn make_photos(a: &Asked, cx: Cx) -> Out<Plan> {
    let (draft, deck) = if a.action == "slides" { (need(a.args, "draft")?, 0) } else { (0, need(a.args, "deck")?) };
    let (name, count, touches) = if deck == 0 {
        let p = store::draft(a.db, draft)?;
        let count = make::texts(&p).len();
        if count == 0 {
            return Err(plugin_kit::rpc::user("error.outline_empty"));
        }
        (store::draft_name(&p.draft, p.items.first().map_or("", |i| &i.text)), count, format!("draft:{draft}:{}", p.rev))
    } else {
        let d = store::deck(a.db, deck)?;
        let count = store::waiting(&d);
        if count == 0 {
            return Err(plugin_kit::rpc::user("error.nothing_waits"));
        }
        (named(&cx, a, &d), count, format!("deck:{deck}:{}", d.rev))
    };
    let rows = vec![
        (a.t("card.draft", &[]), name),
        (a.t("card.count", &[]), a.t("card.slides_n", &[("n", count.to_string())])),
        (a.t("card.sent", &[]), format!("{}\n{}", a.t("card.photo_words", &[]), a.t("card.ai_words", &[]))),
    ];
    Ok(card(a.t("card.make_photos", &[]), rows, touches, cx, move |cx, c| {
        let (deck, job) = make::begin(cx, c, None, draft, deck, true)?;
        done(format!("The slides are being made now. {PROGRESS} says how far it is."), json!({ "deck": deck, "key": job.map(|j| j.key.clone()) }))
    }))
}

fn find_picture(a: &Asked, cx: Cx) -> Out<Plan> {
    let (deck, id) = (need(a.args, "deck")?, need(a.args, "slide")?);
    known(a.db, deck, &[id])?;
    let d = store::deck(a.db, deck)?;
    if d.trashed.is_some() {
        return Err(plugin_kit::rpc::user("error.deck_trashed"));
    }
    let n = slides::at(&d, id)?;
    let part = a.args["part"].as_str().unwrap_or("accent").trim_end_matches(".pic").to_string();
    let get = |k: &str| a.args[k].as_str().unwrap_or_default().trim().to_string();
    let (words, url) = (get("words"), get("url"));
    let (title, what, to) = if !url.is_empty() {
        let url = files::address(&url)?;
        let host = url::Url::parse(&url).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_default();
        (a.t("card.get_picture", &[]), (a.t("card.address", &[]), url), host)
    } else if !words.is_empty() && !check::longer(&words, 200) {
        (a.t("card.find_picture", &[]), (a.t("card.words", &[]), words.clone()), a.t("card.commons", &[]))
    } else {
        return Err(tell("Give `words` to search a photo with, 1 to 4 English words, or the `url` of a picture."));
    };
    let place = format!("{}. {}", n + 1, plain(&d.slides[n].title).replace('\n', " "));
    let rows = vec![what, (a.t("card.to", &[]), to), (a.t("card.deck", &[]), named(&cx, a, &d)), (a.t("card.slide", &[]), place)];
    let touches = format!("{deck}:{id}:{part}:{words}:{url}:{}", d.slides[n].rev);
    Ok(card(title, rows, touches, cx, move |cx, _| {
        let job = ask::fetch(cx, deck, id, part, words, url)?;
        done(format!("The picture is being fetched. {PROGRESS} says when it is there."), json!({ "key": job.key }))
    }))
}

fn read_page(a: &Asked, cx: Cx) -> Out<Plan> {
    let url = files::address(a.args["url"].as_str().unwrap_or_default())?;
    let draft = a.args["draft"].as_i64().unwrap_or(0);
    let (into, touches) = if draft == 0 {
        (a.t("card.new_draft", &[]), url.clone())
    } else {
        let p = store::draft(a.db, draft)?;
        let name = store::draft_name(&p.draft, p.items.first().map_or("", |i| &i.text));
        (format!("{name}\n{}", a.t("card.replaces", &[])), format!("{url}:{draft}:{}", p.rev))
    };
    let rows = vec![(a.t("card.address", &[]), url.clone()), (a.t("card.into", &[]), into)];
    Ok(card(a.t("card.read_page", &[]), rows, touches, cx, move |cx, _| {
        let job = files::page_to_draft(cx, url, draft)?;
        done(format!("The page is being read. {PROGRESS} says when it is there and names the draft."), json!({ "key": job.key }))
    }))
}
