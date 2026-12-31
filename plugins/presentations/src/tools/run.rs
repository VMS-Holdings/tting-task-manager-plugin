//! The tools that read, and those that start or stop something.
use super::*;
use crate::cx::Cx;
use crate::model::*;
use crate::scene::Mode;
use crate::words::{self, SlideWords};
use crate::{app, ask, drafts, files, make, store, view};
use plugin_kit::App;
use plugin_kit::db;
use plugin_kit::rpc::{Fault, Out, Rpc};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::text::Texts;
use plugin_kit::tools::{done, tell};
use std::time::{Duration, Instant};

const PAGE: usize = 20;
const LISTED: usize = 50;
/// A small export is worth waiting for.
const WAIT: Duration = Duration::from_secs(20);

/// The same error for an assistant: what to send in place of it.
pub fn plainly(texts: &Texts, e: Fault) -> Fault {
    let Some(name) = e.1.strip_prefix("error.") else { return e };
    let said = match name {
        "deck_gone" => format!("There is no such deck. {FIND} lists the decks. Nothing was changed."),
        "deck_trashed" => format!("This deck is in the trash. Take it out first with {EDIT} `restore`."),
        "slide_gone" => format!("This deck has no such slide. {SLIDES} lists its slides with their ids. Nothing was changed."),
        "draft_gone" => format!("There is no such draft. {DRAFTS} lists the drafts."),
        "item_gone" => format!("This draft has no such item. {DRAFTS} with `draft` lists its items with their ids."),
        "version_gone" => format!("There is no such version. {VERSIONS} with `deck` lists them."),
        "changed_elsewhere" => format!("There is no such block or part on this slide any more. Read it again with {SLIDES} and `detail`."),
        "busy" => format!("Something is being made for this already. {PROGRESS} says how far it is, {STOP} stops it."),
        "bad_value" => "One of the values has the wrong type or is not one of those the tool allows. Look at its schema and send it again. Nothing was changed.".into(),
        "layout_number" => "This layout needs a figure in every item, such as `40%`. Try cols3, boxes, points, timeline, table or body, or give the figures first with `change`.".into(),
        "layout_few" => "This layout needs at least 3 items. Try cols2, boxes, points or body.".into(),
        "layout_many" => "This layout cannot hold so many items: funnel and pyramid 5, rings 4, table and chart 12. Try boxes, points, timeline or body.".into(),
        "no_model" | "outline_no_model" => format!("No AI model is connected to the app. {MAKE} with `ai` false works without one."),
        "only_in_app" => "This works only inside the app.".into(),
        "ask_empty" => "Give `words` with what to change, or `quick`.".into(),
        "suggestion_old" => "The slides have changed since this was asked. Ask again, or accept with `force` true.".into(),
        "suggestion_gone" => "There is no suggestion for this deck. Ask for one first.".into(),
        "outline_empty" => format!("The outline has no words. Fill it with {EDIT_DRAFT} `set_outline`, or make one with {MAKE} `outline`."),
        "nothing_waits" => "Every slide of this deck is made already.".into(),
        "topic_long" => "A topic has at most 500 letters. Set `way` to `text` for a longer one.".into(),
        "topic_empty" | "text_empty" => format!("This draft has no topic or text. Give one with {EDIT_DRAFT} `set`."),
        "job_gone" => format!("There is no such job. {PROGRESS} lists them."),
        "range_bad" | "range_gone" | "range_empty" => "`slides` must be numbers of slides of this deck counted from 1, such as `1-3, 5`.".into(),
        "export_many" => "One file holds at most 100 slides. Name fewer in `slides`.".into(),
        "link_bad" => "Links must begin with http://, https:// or mailto:. Nothing was changed.".into(),
        "url_bad" => "`url` must be a whole address that begins with http:// or https://.".into(),
        "too_long" => "One of the texts is too long: 500 letters for a title, 5,000 for any other text. Shorten it and send it again. Nothing was changed.".into(),
        _ => texts.t("en", &e.1, &[]),
    };
    tell(said)
}

pub fn need(args: &Value, key: &str) -> Out<i64> {
    args[key].as_i64().ok_or_else(|| tell(format!("`{key}` must be a number: the id. Nothing was done.")))
}

/// Without what is empty.
fn slim(v: Value) -> Value {
    match v {
        Value::Object(o) => Value::Object(o.into_iter().filter(|(_, v)| !matches!(v, Value::Null) && v != "" && *v != json!([])).map(|(k, v)| (k, slim(v))).collect()),
        Value::Array(a) => Value::Array(a.into_iter().map(slim).collect()),
        v => v,
    }
}

fn said(w: &SlideWords) -> Value {
    slim(json!(w))
}

pub fn slide(c: &Connection, s: &Slide, n: usize, no: usize, over: Option<bool>, detail: bool) -> Out<Value> {
    let mut v = said(&words::of(s));
    v["id"] = json!(s.id);
    v["n"] = json!(n + 1);
    if s.hidden { v["hidden"] = json!(true) } else { v["page_number"] = json!(no) }
    if over == Some(true) {
        v["too_full"] = json!(true);
    }
    if s.state != "done" {
        v["state"] = json!(if s.state == "wait" { "still to be made" } else { "shows the outline because the AI did not write it" });
    }
    if !s.numbers.is_empty() {
        v["check_numbers"] = json!(s.numbers);
    }
    let mut ids = vec![];
    store::pics_in(&json!([s.accent, s.ground, s.blocks]), &mut ids);
    let known = files::picture_info(c, &ids)?;
    let shows: Vec<Value> = known["pictures"].as_object().into_iter().flatten().map(|(id, p)| slim(json!({ "picture": id.parse::<i64>().ok(), "shows": p["alt"], "from": p["source"], "author": p["author"], "license": p["license"], "page": p["page"] }))).collect();
    if !shows.is_empty() {
        v["pictures"] = json!(shows);
    }
    if detail {
        v["blocks"] = json!(s.blocks);
        v["title_runs"] = json!(s.title);
        v["accent"] = json!(s.accent);
        v["ground"] = json!(s.ground);
        v["words_at"] = json!(s.valign);
        v["no_header"] = json!(s.no_header);
        v["unused_pictures"] = json!(s.spare);
    }
    Ok(v)
}

pub fn run(app: &App, cx: &Cx, name: &str, a: &Value) -> Rpc {
    answer(app, cx, name, a).map_err(|e| plainly(&cx.env.texts, e))
}

fn answer(app: &App, cx: &Cx, name: &str, a: &Value) -> Rpc {
    let from = |key: &str| a[key].as_u64().unwrap_or(0) as usize;
    match name {
        DRAFTS => {
            let c = app.db()?;
            if a["draft"].is_null() {
                let all = view::drafts(cx, &c, LISTED as i64 + 1, from("skip") as i64)?;
                let more = all.len() > LISTED;
                return done(format!("{} drafts.", all.len().min(LISTED)), json!({ "drafts": all.into_iter().take(LISTED).collect::<Vec<_>>(), "more": more }));
            }
            let v = view::draft(cx, &c, &store::draft(&c, need(a, "draft")?)?)?;
            done(format!("A draft with {} items in its outline.", v["items"].as_array().map_or(0, Vec::len)), v)
        }
        FIND => find(app, cx, a),
        SLIDES => {
            let c = app.db()?;
            let d = store::deck(&c, need(a, "deck")?)?;
            let at: Vec<usize> = (from("from")..d.slides.len()).take(PAGE).collect();
            let over = view::overs(cx, &c, &d, &at, Mode::Edit, None)?;
            let places = view::places(&d.slides);
            let all = at.iter().zip(over).map(|(n, o)| slide(&c, &d.slides[*n], *n, places[*n].no, o, a["detail"] == true)).collect::<Out<Vec<Value>>>()?;
            let more = from("from") + all.len() < d.slides.len();
            done(format!("{} of {} slides of “{}”.", all.len(), d.slides.len(), view::deck_name(cx, &d)), json!({ "slides": all, "count": d.slides.len(), "more": more }))
        }
        MAKE => start(app, cx, a),
        PROGRESS => {
            let c = app.db()?;
            let key = a["key"].as_str();
            let jobs: Vec<Value> = cx.state.jobs.all().iter().filter(|j| key.is_none_or(|k| j.key == k)).take(PAGE).map(|j| told(cx, j.json())).collect();
            let waiting = db::all(&c, "SELECT id, title, slides, json_extract(data, '$.waiting') FROM decks WHERE trashed IS NULL AND json_extract(data, '$.waiting') > 0 ORDER BY edited DESC LIMIT 20", [], |r| {
                Ok(json!({ "deck": r.get::<_, i64>(0)?, "title": r.get::<_, String>(1)?, "slides": r.get::<_, i64>(2)?, "waiting": r.get::<_, i64>(3)? }))
            })?;
            let running = jobs.iter().filter(|j| j["state"] == "running").count();
            done(format!("{running} running."), json!({ "jobs": jobs, "waiting": waiting }))
        }
        STOP => done("Stopped.", app::stop(app, cx, a["key"].as_str().unwrap_or_default())?),
        SUGGESTIONS => suggestion(app, need(a, "deck")?),
        VERSIONS => {
            let c = app.db()?;
            if let Some(v) = a["version"].as_i64() {
                let d = store::version(&c, v)?;
                let places = view::places(&d.slides);
                let all = d.slides.iter().enumerate().skip(from("from")).take(PAGE).map(|(n, s)| slide(&c, s, n, places[n].no, None, false)).collect::<Out<Vec<Value>>>()?;
                let more = from("from") + all.len() < d.slides.len();
                return done(format!("{} of {} slides of that version.", all.len(), d.slides.len()), json!({ "deck": d.id, "title": d.title, "slides": all, "more": more }));
            }
            let mut v = app::versions(&c, need(a, "deck")?)?;
            for r in v["rows"].as_array_mut().into_iter().flatten() {
                r["why"] = json!(cx.env.texts.t("en", r["why"].as_str().unwrap_or_default(), &[]));
            }
            done(format!("{} versions, the newest first.", v["rows"].as_array().map_or(0, Vec::len)), json!({ "versions": v["rows"] }))
        }
        UNDO => {
            let owner = match (a["deck"].as_i64(), a["draft"].as_i64()) {
                (Some(d), None) => format!("deck:{d}"),
                (None, Some(d)) => format!("draft:{d}"),
                _ => return Err(tell("Give either `deck` or `draft`: the id of what to undo in.")),
            };
            let redo = a["redo"] == true;
            let v = app.write(|c| app::undone(cx, c, &owner, redo))?;
            let state = if v["deck"].is_object() { &v["deck"] } else { &v };
            done(if redo { "Done again." } else { "Taken back." }, json!({ "more_to_undo": state["undo"], "more_to_redo": state["redo"] }))
        }
        EXPORT => save(app, cx, a),
        _ => Err(tell(format!("unknown tool: {name}"))),
    }
}

fn told(cx: &Cx, mut job: Value) -> Value {
    if let Some(e) = job["error"].as_str() {
        job["error"] = json!(plainly(&cx.env.texts, tell(e)).1);
    }
    job
}

fn find(app: &App, cx: &Cx, a: &Value) -> Rpc {
    let c = app.db()?;
    if a["deck"].is_null() {
        let mut args = a.clone();
        args["before"] = a["skip"].clone();
        let v = view::decks(cx, &c, &args)?;
        return done(format!("{} decks.", v["count"]), json!({ "decks": v["rows"], "more": v["more"], "count": v["count"] }));
    }
    let d = store::deck(&c, need(a, "deck")?)?;
    let mut v = view::info(cx, &c, &d)?;
    let all: Vec<usize> = (0..d.slides.len()).collect();
    let over = view::overs(cx, &c, &d, &all, Mode::Edit, Some(Duration::from_millis(700)))?;
    v["too_full"] = json!(all.iter().filter(|n| over[**n] == Some(true)).map(|n| json!({ "slide": d.slides[*n].id, "n": n + 1 })).collect::<Vec<_>>());
    if over.iter().any(Option::is_none) {
        v["too_full_checked"] = json!(over.iter().filter(|o| o.is_some()).count());
    }
    if let Some(o) = v.as_object_mut() {
        o.remove("families");
        o.remove("nos");
        o.remove("count");
    }
    done(format!("“{}”, {} slides.", view::deck_name(cx, &d), d.slides.len()), v)
}

/// Photos are searched for only after the person has allowed it on a card.
fn no_photos(d: &Draft) -> Out<()> {
    if d.pictures == "photo" { Err(tell(format!("This draft takes photos from Wikimedia Commons, so its slides are made with {MAKE_PHOTOS}, which asks the user. Or set `pictures` to `ai`, `empty` or `none` first."))) } else { Ok(()) }
}

fn start(app: &App, cx: &Cx, a: &Value) -> Rpc {
    let ai = a["ai"] != false;
    let c = app.db()?;
    let (what, v) = match a["what"].as_str().unwrap_or_default() {
        "outline" => ("The outline", drafts::start_outline(app, cx, need(a, "draft")?, ai)?),
        "slides" => {
            let draft = need(a, "draft")?;
            if ai {
                no_photos(&store::draft(&c, draft)?.draft)?;
            }
            ("The slides", make::start(app, cx, draft, 0, ai)?)
        }
        "continue" => {
            let deck = need(a, "deck")?;
            if ai && let Some(p) = store::find_draft(&c, store::deck(&c, deck)?.draft)? {
                no_photos(&p.draft)?;
            }
            ("The slides", make::start(app, cx, 0, deck, ai)?)
        }
        _ => return Err(tell("`what` must be outline, slides or continue.")),
    };
    let running = v["job"]["state"] == "running";
    let mut result = json!({ "key": v["job"]["key"], "deck": v["deck"] });
    if v["draft"].is_object() {
        result = json!({ "items": v["draft"]["items"] });
    }
    done(if running { format!("{what} is being made now. {PROGRESS} says how far it is.") } else { format!("{what} is ready.") }, slim(result))
}

fn suggestion(app: &App, deck: i64) -> Rpc {
    let c = app.db()?;
    let d = store::deck(&c, deck)?;
    let Some((s, asked, at)) = ask::find(&c, deck)? else { return done("No suggestion is waiting for this deck.", Value::Null) };
    let old = |id: i64| d.slides.iter().find(|x| x.id == id).map(|x| said(&words::of(x)));
    let all: Vec<Value> = s
        .slides
        .iter()
        .map(|e| match (e.of, e.gone) {
            (0, _) => json!({ "new_after": e.after, "after": said(&words::of(&e.slide)), "check_numbers": e.slide.numbers }),
            (of, true) => json!({ "slide": of, "before": old(of), "removed": true }),
            (of, _) => json!({ "slide": of, "before": old(of), "after": said(&words::of(&e.slide)), "check_numbers": e.slide.numbers }),
        })
        .collect();
    done(format!("A suggestion for {} slides. Accept or discard it with {EDIT_SUGGESTION}.", all.len()), json!({ "asked": asked, "at": at, "slides_changed_since": ask::is_stale(&s, &d), "slides": all }))
}

fn save(app: &App, cx: &Cx, a: &Value) -> Rpc {
    let job = files::start_export(cx, &app.db()?, Some(app), a)?;
    let began = Instant::now();
    loop {
        let v = job.json();
        match v["state"].as_str() {
            Some("done") => {
                let (file, name) = (v["result"]["file"].clone(), v["result"]["name"].clone());
                let path = cx.env.data.join(file.as_str().unwrap_or_default());
                return Ok(json!({ "summary": format!("Saved as {}.", name.as_str().unwrap_or_default()), "result": { "name": name, "path": path }, "files": [file] }));
            }
            Some("running") if began.elapsed() < WAIT => std::thread::sleep(Duration::from_millis(100)),
            Some("running") => return done(format!("It takes longer. {PROGRESS} with this key says when it is saved. Call {EXPORT} with fewer `slides` to get a file at once."), json!({ "key": job.key })),
            _ => return Err(tell(plainly(&cx.env.texts, tell(v["error"].as_str().unwrap_or("error.export_failed"))).1)),
        }
    }
}
