//! What the plugin is made of. `call` is the whole list of what the screen can ask for.
use crate::cx::{Cx, State, arg, id, ids};
use crate::edits::{self, Undone};
use crate::model::*;
use crate::scene::Mode;
use crate::store::{self, bad};
use crate::{ask, check, drafts, files, fonts, import, make, outline, pictures, rules, sample, slides, themes, tools, view};
use plugin_kit::rpc::{Out, Rpc, not_found, user};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::tools::{Asked, Edit, Plan, Tool};
use plugin_kit::{App, Plugin, Table, db, now_ms};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

const IDEAS: usize = 24;
const DAY_MS: i64 = 24 * 3600 * 1000;

#[derive(Default)]
pub struct This {
    pub state: Arc<State>,
}

pub const METHODS: &[&str] = &[
    "start", "rev", "decks", "covers", "recent", "count.step", "draft.get", "draft.save", "draft.delete", "draft.restore", "draft.outline", "item.add", "item.set", "item.split", "item.merge",
    "item.move", "item.delete", "undo", "redo", "make", "job", "job.stop", "deck.blank", "deck.get", "slides.view", "deck.set", "deck.look", "deck.duplicate", "deck.trash", "deck.restore", "deck.purge",
    "slide.part", "slide.block", "slide.set", "slide.layout", "slide.layouts", "slide.add", "slide.copy", "slide.duplicate", "slide.delete", "slide.move", "slide.split", "slide.merge", "picture.get",
    "picture.info", "upload", "picture.add", "picture.from_url", "picture.search", "picture.take", "picture.draw", "file.read", "page.read", "ask", "suggestion", "suggestion.take", "suggestion.drop",
    "versions", "version.view", "version.restore", "version.copy", "export", "export.check", "sample.load", "sample.clear",
];

impl Plugin for This {
    fn id(&self) -> &'static str {
        "presentations"
    }

    fn migrations(&self) -> &'static [&'static str] {
        &[include_str!("../migrations/0001_init.sql")]
    }

    fn methods(&self) -> &'static [&'static str] {
        METHODS
    }

    fn call(&self, app: &App, method: &str, a: &Value) -> Rpc {
        let cx = &Cx::new(app, &self.state);
        match method.split_once('.').map_or(method, |(kind, _)| kind) {
            "draft" | "item" => draft_call(app, cx, method, a),
            "deck" | "slides" | "version" | "versions" => deck_call(app, cx, method, a),
            "slide" => slide_call(app, cx, method, a),
            "picture" => picture_call(app, cx, method, a),
            _ => other_call(app, cx, method, a),
        }
    }

    fn started(&self, app: &Arc<App>) {
        self.state.know(app);
        let app = app.clone();
        std::thread::spawn(move || {
            fonts::warm();
            if let Err(e) = tidy(&app) {
                eprintln!("tidying up: {}", e.1);
            }
        });
    }

    fn tools(&self) -> &'static [Tool] {
        tools::TOOLS
    }

    fn tool(&self, app: &App, name: &str, args: &Value) -> Rpc {
        tools::run(app, &Cx::new(app, &self.state), name, args)
    }

    fn edits(&self) -> &'static [Edit] {
        tools::EDITS
    }

    fn plan(&self, asked: &Asked) -> Out<Plan> {
        tools::plan(asked, Cx::new(asked.app, &self.state))
    }

    fn data(&self) -> &'static [Table] {
        tools::DATA
    }

    fn left_out(&self) -> &'static [(&'static str, &'static str)] {
        tools::LEFT_OUT
    }

    fn also_asks(&self) -> &'static [&'static str] {
        tools::ALSO_ASKS
    }
}

/// What nobody needs any more goes away, once for each start.
fn tidy(app: &App) -> Out<()> {
    let data = app.env().data;
    files::clear_exports(&data);
    files::clear_uploads(&data);
    store::write(app, |c| {
        let week_ago = now_ms() - 7 * DAY_MS;
        c.execute("DELETE FROM suggestions WHERE at < ?1", [week_ago])?;
        c.execute("DELETE FROM outline_items WHERE draft_id IN (SELECT id FROM drafts WHERE removed < ?1)", [week_ago])?;
        c.execute("DELETE FROM changes WHERE owner IN (SELECT 'draft:' || id FROM drafts WHERE removed < ?1)", [week_ago])?;
        c.execute("DELETE FROM drafts WHERE removed < ?1", [week_ago])?;
        let used = store::used_pictures(c)?;
        pictures::sweep(c, &pictures::folder(&data), &used)?;
        Ok(())
    })
}

fn start(cx: &Cx, c: &Connection) -> Rpc {
    let any = db::count(c, "SELECT (SELECT count(*) FROM decks) + (SELECT count(*) FROM drafts WHERE removed IS NULL AND json_extract(data, '$.input') <> '')", [])? > 0;
    let lang = drafts::lang_here(&cx.env.lang);
    Ok(json!({
        "rev": db::rev(c)?, "themes": themes::THEMES.iter().map(|t| t.json()).collect::<Vec<_>>(), "ratios": RATIOS, "amounts": AMOUNTS, "layouts": LAYOUTS, "langs": DECK_LANGS, "icons": ICONS,
        "ideas": (1..=IDEAS).map(|n| cx.t(&format!("idea.{n}"), &[])).collect::<Vec<_>>(),
        "limits": { "topic": check::TOPIC_MAX, "text": check::INPUT_MAX, "file": import::FILE_MAX, "count": rules::COUNT_MAX, "tone": check::TONE_MAX, "extra": check::EXTRA_MAX, "title": TITLE_MAX, "note": check::NOTE_MAX, "alt": check::ALT_MAX, "ask": ask::WORDS_MAX, "item": rules::ITEM_MAX },
        "model": !cx.state.no_model.load(Relaxed), "any": any, "families": fonts::families(&lang), "lang": lang,
    }))
}

fn draft_call(app: &App, cx: &Cx, method: &str, a: &Value) -> Rpc {
    let shown = |c: &Connection, p: &store::Plan| view::draft(cx, c, p);
    match method {
        "draft.get" => {
            let c = app.db()?;
            shown(&c, &store::draft(&c, id(a, "id")?)?)
        }
        "draft.save" => app.write(|c| match drafts::save(cx, c, a["id"].as_i64().unwrap_or(0), &a["set"])? {
            Some(p) => shown(c, &p),
            None => Ok(Value::Null),
        }),
        "draft.delete" | "draft.restore" => app.write(|c| {
            drafts::remove(c, id(a, "id")?, method == "draft.restore")?;
            Ok(json!({ "ok": true }))
        }),
        "draft.outline" => drafts::start_outline(app, cx, id(a, "id")?, a["ai"] != false),
        _ => app.write(|c| {
            let (p, caret) = drafts::item(c, method.trim_start_matches("item."), a)?;
            let mut out = shown(c, &p)?;
            if method == "item.merge" {
                out["caret"] = json!(caret);
            }
            Ok(out)
        }),
    }
}

pub fn blank_deck(c: &Connection, lang: &str) -> Out<i64> {
    let lang = drafts::lang_here(lang);
    let mut s = Slide { layout: "cover".into(), ..Slide::default() };
    s.push(Kind::Text { kind: "large".into(), runs: vec![] });
    store::add_deck(c, &Deck { look: Look { lang, ..Look::default() }, slides: vec![s], ..Deck::default() })
}

pub fn duplicate_deck(cx: &Cx, c: &Connection, id: i64) -> Out<i64> {
    copy_deck(cx, c, store::deck(c, id)?)
}

fn copy_deck(cx: &Cx, c: &Connection, d: Deck) -> Out<i64> {
    let title = cx.t("what.copy_of", &[("title", view::deck_name(cx, &d))]).chars().take(TITLE_MAX).collect();
    let lang = d.look.lang.clone();
    let made = |(n, s): (usize, Slide)| if s.state == "wait" { Slide { state: "outline".into(), outline: s.outline.clone(), ..outline::slide(&s.outline, n, "", &lang) } } else { s };
    let slides = d.slides.into_iter().enumerate().map(made).collect();
    store::add_deck(c, &Deck { title, look: d.look, slides, ..Deck::default() })
}

pub fn set_trashed(cx: &Cx, c: &Connection, ids: &[i64], trashed: bool) -> Out<usize> {
    let at = trashed.then(now_ms);
    let mut n = 0;
    for id in ids {
        n += c.execute("UPDATE decks SET trashed = ?2 WHERE id = ?1 AND (trashed IS NULL) = ?3", params![id, at, trashed])?;
        if trashed {
            for kind in ["make", "ask"] {
                cx.state.jobs.stop(&format!("{kind}:{id}"));
            }
        }
    }
    if n == 0 && store::cover(c, ids.first().copied().unwrap_or(0))?.is_none() {
        return Err(user("error.deck_gone"));
    }
    db::bump(c)?;
    Ok(n)
}

pub fn purge(cx: &Cx, c: &Connection, ids: &[i64]) -> Out<()> {
    for id in ids {
        for kind in ["make", "ask"] {
            cx.state.jobs.stop(&format!("{kind}:{id}"));
        }
    }
    store::purge(c, ids)
}

pub fn versions(c: &Connection, deck: i64) -> Rpc {
    let rows = db::all(c, "SELECT id, why, at, slides FROM versions WHERE deck_id = ?1 ORDER BY id DESC", [deck], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "why": r.get::<_, String>(1)?, "at": r.get::<_, i64>(2)?, "slides": r.get::<_, i64>(3)? }))
    })?;
    Ok(json!({ "rows": rows }))
}

pub fn restore_version(c: &Connection, id: i64) -> Out<edits::Done> {
    let v = store::version(c, id)?;
    let deck = v.id;
    let mut done = edits::deck(c, deck, "version", "", |d| {
        (d.title, d.look, d.slides) = (v.title, v.look, v.slides);
        Ok(())
    })?;
    done.all = true;
    Ok(done)
}

pub fn copy_version(cx: &Cx, c: &Connection, id: i64) -> Out<i64> {
    let v = store::version(c, id)?;
    copy_deck(cx, c, v)
}

fn mode(a: &Value) -> Mode {
    if a["mode"] == "show" { Mode::Show } else { Mode::Edit }
}

/// The deck with the folds open that are open on the big screen now. That is not kept.
fn with_open(d: &mut Deck, open: &Value) {
    let Some(open) = open.as_object() else { return };
    for s in &mut d.slides {
        let Some(ids) = open.get(&s.id.to_string()).and_then(Value::as_array) else { continue };
        for b in &mut s.blocks {
            if let Kind::Fold { open, .. } = &mut b.kind {
                *open = ids.contains(&json!(b.id));
            }
        }
    }
}

fn deck_call(app: &App, cx: &Cx, method: &str, a: &Value) -> Rpc {
    match method {
        "deck.blank" => app.write(|c| Ok(json!({ "deck": blank_deck(c, a["lang"].as_str().unwrap_or(&cx.env.lang))? }))),
        "deck.get" => {
            let c = app.db()?;
            view::opened(cx, &c, &store::deck(&c, id(a, "id")?)?)
        }
        "slides.view" => {
            let c = app.db()?;
            let mut d = store::deck(&c, id(a, "deck")?)?;
            if a["open"].is_object() {
                with_open(&mut d, &a["open"]);
                let places = view::places(&d.slides);
                let wanted = ids(a, "ids");
                let found = d.slides.iter().zip(places).enumerate().filter(|(_, (s, _))| wanted.contains(&s.id)).take(view::VIEWS_MAX);
                let slides = found
                    .map(|(n, (s, p))| {
                        let mut v = view::loose(cx, &c, &d.look, s, p, mode(a))?;
                        v["order"] = json!(n);
                        Ok(v)
                    })
                    .collect::<Out<Vec<Value>>>()?;
                return Ok(json!({ "slides": slides }));
            }
            Ok(json!({ "slides": view::views_of(cx, &c, &d, &ids(a, "ids"), mode(a))? }))
        }
        "deck.look" => {
            let c = app.db()?;
            let mut d = store::deck(&c, id(a, "id")?)?;
            d.look = slides::look(&d.look, a)?;
            check::deck(&d)?;
            Ok(json!({ "slides": view::views_of(cx, &c, &d, &ids(a, "ids"), Mode::Edit)? }))
        }
        "deck.set" => app.write(|c| view::changed(cx, c, &slides::set_deck(c, id(a, "id")?, a)?)),
        "deck.duplicate" => app.write(|c| Ok(json!({ "deck": duplicate_deck(cx, c, id(a, "id")?)? }))),
        "deck.trash" | "deck.restore" => app.write(|c| {
            set_trashed(cx, c, &ids(a, "ids"), method == "deck.trash")?;
            Ok(json!({ "ok": true }))
        }),
        "deck.purge" => app.write(|c| {
            purge(cx, c, &ids(a, "ids"))?;
            Ok(json!({ "ok": true }))
        }),
        "versions" => versions(&app.db()?, id(a, "deck")?),
        "version.view" => {
            let c = app.db()?;
            let d = store::version(&c, id(a, "id")?)?;
            let from = a["from"].as_u64().unwrap_or(0) as usize;
            let at: Vec<usize> = (from..d.slides.len()).take(12).collect();
            Ok(json!({ "slides": view::views(cx, &c, &d, &at, mode(a))?, "count": d.slides.len() }))
        }
        "version.restore" => app.write(|c| view::changed(cx, c, &restore_version(c, id(a, "id")?)?)),
        "version.copy" => app.write(|c| Ok(json!({ "deck": copy_version(cx, c, id(a, "id")?)? }))),
        _ => Err(not_found(method)),
    }
}

fn slide_call(app: &App, cx: &Cx, method: &str, a: &Value) -> Rpc {
    let deck = id(a, "deck")?;
    match method {
        "slide.layouts" => return slides::layouts(cx, &app.db()?, deck, id(a, "slide")?),
        "slide.copy" => return Ok(json!({ "slides": slides::copies(&app.db()?, deck, &ids(a, "ids"))?.iter().map(Slide::json).collect::<Vec<_>>() })),
        _ => {}
    }
    app.write(|c| {
        let mut more = Map::new();
        let done = match method {
            "slide.part" => slides::part(c, a)?,
            "slide.block" => {
                let (done, new) = slides::block(c, a)?;
                more.insert("block".into(), json!(new.first()));
                more.insert("blocks".into(), json!(new));
                done
            }
            "slide.set" => slides::set_seen(c, deck, &ids(a, "slides"), &a["set"], a["was"].as_str().filter(|_| a["force"] != true))?,
            "slide.layout" => slides::layout(c, deck, id(a, "slide")?, &arg::<String>(a, "layout")?)?,
            "slide.add" => {
                let new = if a["slides"].is_null() { vec![slides::blank()] } else { slides::pasted(&a["slides"])? };
                let (done, new) = slides::insert(c, deck, a["after"].as_i64().unwrap_or(0), new, "add")?;
                more.insert("added".into(), json!(new));
                done
            }
            "slide.duplicate" => {
                let (done, new) = slides::duplicate(c, deck, &ids(a, "ids"))?;
                more.insert("added".into(), json!(new));
                done
            }
            "slide.delete" => slides::delete(c, deck, &ids(a, "ids"))?,
            "slide.move" => {
                let (done, lost) = slides::relocate(c, deck, &ids(a, "ids"), a["after"].as_i64().unwrap_or(0))?;
                more.insert("lost".into(), json!(lost));
                done
            }
            "slide.split" => {
                let (done, new) = slides::split(c, a)?;
                more.insert("added".into(), json!(new));
                done
            }
            "slide.merge" => slides::join(c, deck, id(a, "slide")?)?,
            _ => return Err(not_found(method)),
        };
        let mut out = view::changed(cx, c, &done)?;
        slides::merge(&mut out, &Value::Object(more));
        Ok(out)
    })
}

fn picture_call(app: &App, cx: &Cx, method: &str, a: &Value) -> Rpc {
    match method {
        "picture.get" => Ok(json!({ "url": pictures::data_url(&app.db()?, &pictures::folder(&cx.env.data), id(a, "id")?, a["small"] == true)? })),
        "picture.info" => files::picture_info(&app.db()?, &ids(a, "ids")),
        "picture.add" => files::add_picture(app, cx, a),
        "picture.from_url" => files::picture_from_url(app, cx, a),
        "picture.search" => files::search(a["words"].as_str().unwrap_or_default()),
        "picture.take" => files::take_photo(app, a),
        "picture.draw" => ask::draw(cx, &app.db()?, Some(app), a),
        _ => Err(not_found(method)),
    }
}

/// Stops a job. Slides that a making has not reached show the outline.
pub fn stop(app: &App, cx: &Cx, key: &str) -> Out<Value> {
    let running = cx.state.jobs.running(key).is_some();
    let job = cx.state.jobs.stop(key).ok_or_else(|| user("error.job_gone"))?;
    if let Some(deck) = key.strip_prefix("make:").filter(|_| running).and_then(|d| d.parse().ok()) {
        store::write(app, |c| make::stopped(c, deck))?;
    }
    Ok(job.json())
}

pub fn undone(cx: &Cx, c: &Connection, owner: &str, redo: bool) -> Rpc {
    match edits::undo(c, owner, redo)? {
        Undone::Deck(done) => view::changed(cx, c, &done),
        Undone::Draft(p) => view::draft(cx, c, &p),
    }
}

fn other_call(app: &App, cx: &Cx, method: &str, a: &Value) -> Rpc {
    let text = |k: &str| a[k].as_str().unwrap_or_default();
    match method {
        "start" => start(cx, &app.db()?),
        "rev" => Ok(json!({ "rev": db::rev(&app.db()?)? })),
        "decks" => view::decks(cx, &app.db()?, a),
        "covers" => view::covers(cx, &app.db()?, &ids(a, "ids")),
        "recent" => view::recent(cx, &app.db()?, a["n"].as_u64().unwrap_or(1) as usize),
        "count.step" => Ok(json!({ "count": rules::count_step(a["count"].as_i64().unwrap_or(8), a["by"].as_i64().unwrap_or(0), a["typed"].as_str()) })),
        "undo" | "redo" => app.write(|c| undone(cx, c, text("owner"), method == "redo")),
        "make" => make::start(app, cx, a["draft"].as_i64().unwrap_or(0), a["again"].as_i64().unwrap_or(0), a["ai"] != false),
        "job" => Ok(cx.state.jobs.watch(text("key")).map_or(Value::Null, |j| j.json())),
        "job.stop" => stop(app, cx, text("key")),
        "upload" => files::upload(cx, a),
        "file.read" => files::read_file(app, cx, a),
        "page.read" => files::read_page(app, cx, text("url")),
        "ask" => ask::start(cx, &app.db()?, Some(app), ask::Ask::of(a)?),
        "suggestion" => ask::shown(cx, &app.db()?, id(a, "deck")?),
        "suggestion.take" => app.write(|c| view::changed(cx, c, &ask::take(c, id(a, "deck")?, a["force"] == true)?)),
        "suggestion.drop" => app.write(|c| {
            ask::drop_it(c, id(a, "deck")?)?;
            Ok(json!({ "ok": true }))
        }),
        "export" => Ok(json!({ "job": files::start_export(cx, &app.db()?, Some(app), a)?.json() })),
        "export.check" => files::check_export(cx, &app.db()?, a),
        "sample.load" => app.write(|c| Ok(json!({ "added": sample::load(cx, c)? }))),
        "sample.clear" => app.write(sample::clear),
        _ => Err(if METHODS.contains(&method) { bad() } else { not_found(method) }),
    }
}
