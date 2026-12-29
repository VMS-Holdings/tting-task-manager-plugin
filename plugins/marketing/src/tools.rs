//! What an assistant can read and do. Removing for good asks the person on a card; every other change can be made again on the screen.
use crate::app::{App, Saved, ids, keep_ideas};
use crate::board::{Book, ENOUGH, HIT_TIMES, HIT_VIEWS};
use crate::rpc::{Fault, Out, Rpc, USER_ERROR, opt, s};
use crate::store::{self, Bad, Idea, PARTS};
use crate::text::Texts;
use crate::{db, insta, sample};
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

const OVERVIEW: &str = "marketing_overview";
const REFERENCES: &str = "marketing_references";
const IDEAS: &str = "marketing_ideas";
const REELS: &str = "marketing_reels";
pub const EDIT: &str = "marketing_edit";
const MOST: usize = 50;
const MOST_LISTED: usize = 100;
/// Rows named on a card.
const NAMED: usize = 5;

struct Act {
    name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    /// A person approves it on a card.
    asks: bool,
    /// Needs the app: a card or a key it keeps.
    inside: bool,
}

const fn act(name: &'static str, does: &'static str, needs: &'static [&'static str], may: &'static [&'static str]) -> Act {
    Act { name, does, needs, may, asks: false, inside: false }
}

const fn asks(mut a: Act) -> Act {
    (a.asks, a.inside) = (true, true);
    a
}

const ACTS: [Act; 18] = [
    act("set_aim", "Sets the one thing the user wants to be followed for.", &["aim"], &[]),
    act("set_formats", "Sets the formats the user is trying, at most 5, in place of the ones before.", &["formats"], &[]),
    act("set_account", "Notes the kind of account and its followers, which decide whether trial reels can be used. Refused while Instagram is connected: it is read from there.", &[], &["professional", "followers"]),
    act("add_reference", "Keeps a video of someone else that did very well.", &["reference"], &[]),
    act("update_reference", "Changes the given fields of one kept video.", &["id", "reference"], &[]),
    asks(act("delete_references", "Removes kept videos. Ideas made from them stay.", &["ids"], &[])),
    act("add_ideas", "Adds 1 to 10 ideas to film. `reference_id` names the video they borrow the hook or the place from, `reel_id` the own reel they repeat.", &["ideas"], &["reference_id", "reel_id"]),
    act("update_idea", "Changes the given fields of one idea.", &["id", "idea"], &[]),
    act("keep_ideas", "Keeps ideas the AI of the screen suggested, once the user picked them.", &["ids"], &[]),
    asks(act("delete_ideas", "Removes ideas and versions. The reels posted from them stay.", &["ids"], &[])),
    act("add_version", "Adds a version of an own reel for a trial reel: `part` is the one thing that changes, `text` what it becomes. Everything else stays.", &["reel_id", "part", "text"], &[]),
    act("add_reel", "Adds a reel the user posted, with its numbers when they are known. `idea_id` names the idea or version it was made from.", &["reel"], &["idea_id"]),
    act("update_reel", "Changes the given fields of one own reel: its numbers now, its hook, topic and format, or `why` it did well.", &["id", "reel"], &[]),
    act("link_reel", "Says which reel that is listed already an idea or version became. `reel_id` null takes it back.", &["idea_id", "reel_id"], &["trial"]),
    asks(act("delete_reels", "Removes own reels from this list with their numbers and versions. Nothing is removed at Instagram.", &["ids"], &[])),
    Act { inside: true, ..act("sync", "Reads the reels and their numbers from Instagram now. It happens by itself every three hours.", &[], &[]) },
    act("load_sample", "Fills in made-up videos and reels to look around. Refused when there is anything already.", &[], &[]),
    asks(act("clear_sample", "Removes what is made up. The user's own stays.", &[], &[])),
];

fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn number(about: &str) -> Value {
    json!({ "type": ["integer", "null"], "minimum": 0, "description": about })
}

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

const HOOK: &str = "The first sentence or scene that stops people from scrolling.";
const PLACE: &str = "Where it is filmed or how it looks.";
const FLOW: &str = "What happens in what order, one step on each line.";
const FORMAT: &str = "How it is made, in a few words, such as talking to the camera, captions only, AI video.";

fn reference() -> Value {
    json!({ "url": text("http or https."), "creator": text("Name or @handle."), "views": number("Of this video."), "usual": number("What the videos of that account usually get. Only when the user knows it."),
        "hook": text(HOOK), "place": text(PLACE), "flow": text(FLOW), "format": text(FORMAT), "note": text("At most 500 characters.") })
}

fn idea() -> Value {
    json!({ "title": text("What it is about. At most 120 characters."), "hook": text(HOOK), "place": text(PLACE), "flow": text("The user's own order, not that of the video it borrows from. One step on each line."), "format": text(FORMAT) })
}

fn reel() -> Value {
    json!({ "url": text("Its address at Instagram."), "title": text("What it is about."), "posted_at": text("YYYY-MM-DDTHH:MM on the user's clock. Numbers are compared at the same age, so ask when it is not known."),
        "hook": text(HOOK), "topic": text("At most 60 characters."), "format": text(FORMAT), "place": text(PLACE), "flow": text(FLOW),
        "trial": json!({ "type": "boolean", "description": "Posted as a trial reel, shown only to people who do not follow." }),
        "views": number("Now."), "reach": number("Now."), "likes": number("Now."), "comments": number("Now."), "shares": number("Now."), "saves": number("Now."),
        "follows": number("New followers it brought. Instagram gives it only on its own screen."), "why": text("Why it did well: hook, topic, format.") })
}

pub fn list(outside: bool) -> Vec<Value> {
    let acts: Vec<&Act> = ACTS.iter().filter(|a| !outside || !a.inside).collect();
    let ticks = |of: &[&str]| of.iter().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(", ");
    let line = |a: &&Act| {
        let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs {}.", ticks(a.needs)) };
        let may = if a.may.is_empty() { String::new() } else { format!(" May take {}.", ticks(a.may)) };
        format!("- `{}`: {}{needs}{may}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
    };
    let lines: Vec<String> = acts.iter().map(line).collect();
    let id = |about: &str| json!({ "type": "integer", "description": about });
    let all = json!({
        "aim": text("At most 120 characters."),
        "formats": { "type": "array", "items": { "type": "string" }, "maxItems": store::FORMATS },
        "professional": { "type": "boolean", "description": "A business or creator account. False: a personal one." },
        "followers": number("Now."),
        "reference": schema(reference(), &[]),
        "ideas": { "type": "array", "minItems": 1, "maxItems": 10, "items": schema(idea(), &["title"]) },
        "idea": schema(idea(), &[]),
        "reel": schema(reel(), &[]),
        "id": id("Of the row to change, from the list tools."),
        "ids": { "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": MOST, "description": "From the list tools." },
        "reference_id": id("From marketing_references."),
        "idea_id": id("From marketing_ideas."),
        "reel_id": { "type": ["integer", "null"], "description": "From marketing_reels." },
        "part": { "type": "string", "enum": PARTS },
        "text": text("The new hook, place, flow or format."),
        "trial": { "type": "boolean", "description": "It was posted as a trial reel." },
    });
    let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
    for k in acts.iter().flat_map(|a| a.needs.iter().chain(a.may)) {
        props.insert(k.to_string(), all[*k].clone());
    }
    let mut edit = json!({ "name": EDIT, "description": format!("Changes the user's plan for short videos: direction, kept videos, ideas, trial versions and own reels. It posts nothing.\n{}", lines.join("\n")),
        "inputSchema": schema(Value::Object(props), &["action"]), "annotations": { "readOnlyHint": false, "destructiveHint": !outside } });
    if !outside {
        edit["ask"] = json!(acts.iter().filter(|a| a.asks).map(|a| a.name).collect::<Vec<_>>());
    }
    let read = |name: &str, about: String, props: Value| json!({ "name": name, "annotations": { "readOnlyHint": true }, "description": about, "inputSchema": schema(props, &[]) });
    vec![
        read(OVERVIEW, format!("Where the user's short videos stand: the direction, the account and whether trial reels can be used, what own reels usually get, how each format does, the reels that won, trials with their verdict, and the next steps. A reel won when its shares and saves are at least twice the usual, counted from {ENOUGH} reels on. Trials compare numbers taken at the same age: `lead` names the version that is ahead, `close` means no real difference yet, and `left_out` says why a row is not compared. `sample` counts made-up rows: tell the user about them."), json!({})),
        read(REFERENCES, format!("Kept videos of other people. `times` is the views against what that account usually gets; from {HIT_TIMES} times on it is a `hit`, or from {HIT_VIEWS} views when the usual is not known."), json!({ "hits_only": { "type": "boolean" }, "text": text("Letters in any field.") })),
        read(IDEAS, "Ideas and trial versions. A version is an own reel (`from_id`) with only `changed` made anew. `reel_id` is the reel it became.".into(), json!({ "state": { "type": "string", "enum": ["to_film", "posted", "suggested"], "description": "Default: all." }, "text": text("Letters in any field.") })),
        read(REELS, "The user's own reels, the newest first, with their last numbers. `score` is shares and saves together, `rate` the same for each 1,000 views. Numbers count from 24 hours after posting on (`settled`).".into(), json!({ "won_only": { "type": "boolean" }, "text": text("Letters in any field.") })),
        edit,
    ]
}

/// The action a call names, once its arguments fit it.
fn act_of(args: &Value) -> Out<&'static Act> {
    let name = args["action"].as_str().unwrap_or_default();
    let act = ACTS.iter().find(|a| a.name == name).ok_or_else(|| tell(format!("`action` must be one of: {}", ACTS.map(|a| a.name).join(", "))))?;
    let takes: Vec<&str> = act.needs.iter().chain(act.may).copied().collect();
    if let Some((k, _)) = args.as_object().into_iter().flatten().find(|(k, _)| *k != "action" && !takes.contains(&k.as_str())) {
        return Err(tell(format!("`{name}` does not take `{k}`. It takes: {}", takes.join(", "))));
    }
    let empty = |k: &str| match args.get(k) {
        None => true,
        // Null is an answer here: it takes the link back.
        Some(Value::Null) => name != "link_reel" || k != "reel_id",
        Some(v) => v.as_str().is_some_and(|s| s.trim().is_empty()) || (v.as_array().is_some_and(Vec::is_empty) && k != "formats") || v.as_object().is_some_and(Map::is_empty),
    };
    match act.needs.iter().find(|k| empty(k)) {
        Some(k) => Err(tell(format!("`{name}` needs `{k}`"))),
        None => Ok(act),
    }
}

/// The fields of a row, refused when one is not known.
fn item<'a>(args: &'a Value, key: &str, known: &Value) -> Out<&'a Value> {
    fits(&args[key], key, known).map(|_| &args[key])
}

fn fits(v: &Value, key: &str, known: &Value) -> Out<()> {
    let given = v.as_object().ok_or_else(|| tell(format!("`{key}` must be an object")))?;
    match given.keys().find(|k| known.get(k.as_str()).is_none()) {
        Some(k) => Err(tell(format!("`{key}` does not take `{k}`. It takes: {}", known.as_object().into_iter().flat_map(|o| o.keys()).cloned().collect::<Vec<_>>().join(", ")))),
        None => Ok(()),
    }
}

fn plain_bad(bad: &Bad) -> String {
    let field = bad.0;
    match bad.1 {
        "bad.number" => format!("`{field}` must be a whole number from 0 on, or null"),
        "bad.url" => "`url` must be an address that starts with http:// or https://".into(),
        "bad.time" => "`posted_at` must be the day and time it was posted, as YYYY-MM-DDTHH:MM. Ask the user when it is not known".into(),
        "bad.later" => "`posted_at` must not be in the future".into(),
        "bad.ref_empty" => "a reference needs at least `url`, `creator` or `hook`".into(),
        "bad.title" => "`title` must not be empty".into(),
        "bad.reel_there" => "a reel with this `url` is listed already: change it with `update_reel`".into(),
        "bad.from_insta" => "the numbers of this reel are read from Instagram and cannot be written by hand. Only `follows` can".into(),
        _ => "`text` must not be empty".into(),
    }
}

fn saved(r: Saved) -> Out<i64> {
    r.map_err(|bad| tell(bad.iter().map(plain_bad).collect::<Vec<_>>().join("; ")))
}

fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

/// Rounded, and without what only the screen needs.
fn neat(mut v: Value) -> Value {
    for x in v.as_object_mut().into_iter().flat_map(|o| o.values_mut()) {
        if let Some(n) = x.as_f64().filter(|_| x.is_f64()) {
            *x = json!((n * 10.0).round() / 10.0);
        }
    }
    v
}

fn overview(c: &Connection, book: &Book) -> Rpc {
    let link = insta::link(c)?;
    let v = book.json(insta::ended(&link));
    let trials: Vec<Value> = v["trials"].as_array().into_iter().flatten().map(|t| {
        let mut t = t.clone();
        t["rows"] = t["rows"].as_array().into_iter().flatten().cloned().map(neat).collect();
        t
    }).collect();
    let formats: Vec<Value> = v["formats"].as_array().into_iter().flatten().cloned().map(neat).collect();
    let winners: Vec<Value> = book.winners().iter().map(|r| neat(book.reel_json(r))).collect();
    let mut summary = format!("{} own reels, {} won. {} kept videos, {} ideas to film.", book.reels.len(), winners.len(), book.refs.len(), book.todo(false).count());
    if book.sample() > 0 {
        summary += &format!(" {} rows are made-up samples.", book.sample());
    }
    done(summary, json!({
        "aim": book.aim, "account": v["account"], "instagram": { "connected": !link["name"].is_null(), "read_at": link["synced_at"].as_i64().map(store::write_time), "ended": insta::ended(&link) },
        "usual": neat(v["usual"].clone()), "formats": formats, "winners": winners, "trials": trials, "next": v["next"], "sample": book.sample(),
    }))
}

fn listed(book: &Book, name: &str, args: &Value) -> Rpc {
    let words = opt(args, "text").map(|t| t.to_lowercase());
    let all: Vec<Value> = match name {
        REFERENCES => book.refs.iter().map(|r| book.ref_json(r)).filter(|r| args["hits_only"] != true || r["hit"] == true).collect(),
        REELS => book.reels.iter().map(|r| book.reel_json(r)).filter(|r| args["won_only"] != true || r["won"] == true).collect(),
        _ => {
            let state = s(args, "state");
            if !["", "to_film", "posted", "suggested"].contains(&state.as_str()) {
                return Err(tell("`state` must be to_film, posted or suggested"));
            }
            let now = |i: &Idea| if i.suggested { "suggested" } else if i.reel_id.is_some() { "posted" } else { "to_film" };
            book.ideas.iter().filter(|i| state.is_empty() || now(i) == state).map(|i| { let mut v = book.idea_json(i); v["state"] = json!(now(i)); v }).collect()
        }
    };
    let has = |v: &Value| words.as_ref().is_none_or(|w| v.as_object().into_iter().flat_map(|o| o.values()).any(|x| x.as_str().is_some_and(|t| t.to_lowercase().contains(w))));
    let found: Vec<Value> = all.into_iter().filter(has).map(neat).collect();
    let more = found.len().saturating_sub(MOST_LISTED);
    let some = &found[..found.len() - more];
    done(format!("{} found{}.", some.len(), if more > 0 { format!(", {more} more left out") } else { String::new() }), json!({ "rows": some, "more": more }))
}

type Work<'a> = Box<dyn FnOnce(&Connection) -> Rpc + 'a>;

struct Plan<'a> {
    title: String,
    rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    stamp: String,
    work: Work<'a>,
}

struct Say<'a> {
    texts: &'a Texts,
    lang: &'a str,
}

impl Say<'_> {
    fn t(&self, key: &str) -> String {
        self.texts.t(self.lang, key, &[])
    }
}

fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

/// What an action would do now.
fn plan<'a>(app: &'a App, book: &'a Book, act: &Act, args: &'a Value, say: &Say) -> Out<Plan<'a>> {
    let now = |work: Work<'a>| Ok(Plan { title: String::new(), rows: vec![], stamp: String::new(), work });
    let id = || args["id"].as_i64().ok_or_else(|| tell("`id` must be a whole number"));
    let gone = |f: Fault, what: &str| if f.1 == "error.gone" { tell(format!("No such {what}. Take ids from the list tools. Nothing was changed.")) } else { f };
    let shown = move |c: &Connection, kind: &str, id: i64| -> Out<Value> {
        let b = app.book(c)?;
        Ok(neat(match kind {
            "reference" => b.refs.iter().find(|x| x.id == id).map(|x| b.ref_json(x)),
            "idea" => b.ideas.iter().find(|x| x.id == id).map(|x| b.idea_json(x)),
            _ => b.reel(id).map(|x| b.reel_json(x)),
        }.unwrap_or(Value::Null)))
    };
    // Removing: what the card shows, then the work.
    let remove = |table: &'static str, title: &str, names: Vec<(i64, String)>| -> Out<Plan<'a>> {
        let wanted = ids(args);
        let found: Vec<(i64, String)> = names.into_iter().filter(|x| wanted.contains(&x.0)).collect();
        if wanted.is_empty() || wanted.len() > MOST || found.len() != wanted.len() {
            return Err(tell(format!("`ids` must hold 1 to {MOST} ids of rows that are there. Nothing was removed.")));
        }
        let mut rows = vec![(say.t("card.count"), found.len().to_string())];
        rows.extend(found.iter().take(NAMED).map(|x| (say.t("card.name"), x.1.clone())));
        if found.len() > NAMED {
            rows.push((say.t("card.name"), format!("… +{}", found.len() - NAMED)));
        }
        let ids = wanted.clone();
        let work: Work = Box::new(move |c| {
            let n = if table == "reels" { app.delete_reels(c, &ids)? } else { store::delete(c, table, &ids)? };
            done(format!("{n} removed."), json!({ "removed": n }))
        });
        Ok(Plan { title: say.t(title), rows, stamp: stamp(&found), work })
    };
    match act.name {
        "set_aim" => now(Box::new(move |c| {
            app.set_aim(c, &s(args, "aim"))?;
            done("Direction set.", json!({ "before": book.aim, "aim": store::aim(c)? }))
        })),
        "set_formats" => now(Box::new(move |c| done("Formats set.", json!({ "before": book.formats, "formats": store::put_formats(c, &args["formats"])? })))),
        "set_account" => now(Box::new(move |c| {
            let was = store::account(c)?;
            let next = json!({ "professional": args.get("professional").cloned().unwrap_or(json!(was.professional)), "followers": args.get("followers").cloned().unwrap_or(json!(was.followers)) });
            saved(app.set_account(c, &next)?.map(|_| 0))?;
            done("Account noted.", store::account(c)?.json())
        })),
        "add_reference" | "update_reference" => {
            let v = item(args, "reference", &reference())?;
            let at = if act.name == "add_reference" { None } else { Some(id()?) };
            now(Box::new(move |c| {
                let id = saved(app.save_ref(c, at, v).map_err(|f| gone(f, "reference"))?)?;
                done("Video kept.", shown(c, "reference", id)?)
            }))
        }
        "add_ideas" => {
            let rows = args["ideas"].as_array().filter(|a| a.len() <= 10).ok_or_else(|| tell("`ideas` must be a list of at most 10"))?;
            rows.iter().try_for_each(|v| fits(v, "ideas", &idea()))?;
            let theirs = args["reference_id"].as_i64().map(|id| book.refs.iter().find(|r| r.id == id).ok_or_else(|| tell("No such reference. Nothing was added."))).transpose()?;
            let own = args["reel_id"].as_i64().map(|id| book.reel(id).ok_or_else(|| tell("No such reel. Nothing was added."))).transpose()?;
            let from = Idea { ref_id: theirs.map(|r| r.id), from_id: own.map(|r| r.id), credit: theirs.map(|r| r.creator.clone()).unwrap_or_default(), ..Idea::default() };
            now(Box::new(move |c| {
                let ids = rows.iter().enumerate().map(|(n, v)| saved(app.save_idea(c, None, v, &from)?).map_err(|f| tell(format!("Idea {}: {}. Nothing was added.", n + 1, f.1)))).collect::<Out<Vec<_>>>()?;
                done(format!("{} ideas added.", ids.len()), json!({ "ids": ids }))
            }))
        }
        "update_idea" => {
            let (v, at) = (item(args, "idea", &idea())?, id()?);
            now(Box::new(move |c| {
                let id = saved(app.save_idea(c, Some(at), v, &Idea::default()).map_err(|f| gone(f, "idea"))?)?;
                done("Idea changed.", shown(c, "idea", id)?)
            }))
        }
        "keep_ideas" => now(Box::new(move |c| {
            keep_ideas(c, &ids(args), app.now()).map_err(|f| gone(f, "idea"))?;
            done("Ideas kept.", json!({ "ids": ids(args) }))
        })),
        "add_version" => {
            let part = s(args, "part");
            if !PARTS.contains(&part.as_str()) {
                return Err(tell(format!("`part` must be one of: {}", PARTS.join(", "))));
            }
            now(Box::new(move |c| {
                let id = saved(app.save_version(c, args["reel_id"].as_i64().unwrap_or(0), &part, &s(args, "text")).map_err(|f| gone(f, "reel"))?)?;
                done("Version added. The user films it anew: a copy of the same video is shown to fewer people.", shown(c, "idea", id)?)
            }))
        }
        "add_reel" | "update_reel" => {
            let v = item(args, "reel", &reel())?;
            let at = if act.name == "add_reel" { None } else { Some(id()?) };
            now(Box::new(move |c| {
                let id = saved(app.save_reel(c, at, v, args["idea_id"].as_i64()).map_err(|f| gone(f, "reel or idea"))?)?;
                done("Reel saved.", shown(c, "reel", id)?)
            }))
        }
        "link_reel" => now(Box::new(move |c| {
            app.link(c, args["idea_id"].as_i64().unwrap_or(0), args["reel_id"].as_i64(), args["trial"].as_bool()).map_err(|f| gone(f, "reel or idea"))?;
            done("Noted.", shown(c, "idea", args["idea_id"].as_i64().unwrap_or(0))?)
        })),
        "delete_references" => remove("refs", "card.delete_refs", book.refs.iter().map(|r| (r.id, [&r.creator, &r.hook, &r.url].into_iter().find(|x| !x.is_empty()).cloned().unwrap_or_default())).collect()),
        "delete_ideas" => remove("ideas", "card.delete_ideas", book.ideas.iter().map(|i| (i.id, if i.version { i.part(i.changed.as_deref().unwrap_or_default()).to_string() } else { i.title.clone() })).collect()),
        "delete_reels" => remove("reels", "card.delete_reels", book.reels.iter().map(|r| (r.id, r.name().to_string())).collect()),
        "load_sample" => now(Box::new(move |c| {
            sample::load(c, app)?;
            done("Made-up videos and reels are filled in.", json!({}))
        })),
        "clear_sample" => {
            let n = book.sample();
            if n == 0 {
                return Err(tell("There is no sample to remove."));
            }
            let work: Work = Box::new(move |c| done("Made-up rows removed.", json!({ "removed": sample::clear(c)? })));
            Ok(Plan { title: say.t("card.clear_sample"), rows: vec![(say.t("card.count"), n.to_string())], stamp: stamp(&n), work })
        }
        _ => Err(tell("unknown action")),
    }
}

fn run(app: &App, name: &str, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let mut c = app.db()?;
    match name {
        OVERVIEW => return overview(&c, &app.book(&c)?),
        REFERENCES | IDEAS | REELS => return listed(&app.book(&c)?, name, args),
        EDIT => {}
        _ => return Err(tell(format!("unknown tool: {name}"))),
    }
    let act = act_of(args)?;
    if outside && act.inside {
        return Err(tell(format!("`{}` works only in a conversation inside the app", act.name)));
    }
    // It waits for Instagram, so it must not hold the file.
    if act.name == "sync" {
        drop(c);
        let r = insta::sync(app)?;
        return done(if r["running"] == true { "It is being read already." } else { "Read from Instagram." }, r);
    }
    let tx = c.transaction()?;
    let book = app.book(&tx)?;
    let env = app.env();
    let plan = plan(app, &book, act, args, &Say { texts: &env.texts, lang: &env.lang })?;
    if act.asks && given != Some(&json!(plan.stamp)) {
        return Err(tell(if given.is_some_and(|x| !x.is_null()) {
            "What this would remove changed after the user approved it, so nothing was done. Call it again to show a new card."
        } else {
            "This needs the user's approval on a card in the app. Nothing was done."
        }));
    }
    let out = (plan.work)(&tx)?;
    db::bump(&tx)?;
    tx.commit()?;
    Ok(out)
}

/// A locale key as words: the screen's own faults can reach a tool too.
fn plain(app: &App, f: Fault) -> Fault {
    let key = ["error.", "bad."].iter().any(|p| f.1.starts_with(p)) && !f.1.contains(' ');
    if key { Fault(f.0, app.env().texts.t("en", &f.1, &[])) } else { f }
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    run(app, name, args, stamp, outside).map_err(|f| plain(app, f))
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let make = || -> Rpc {
        if name != EDIT {
            return Err(tell(format!("unknown tool: {name}")));
        }
        let book = app.book(&app.db()?)?;
        let texts = app.env().texts;
        let plan = plan(app, &book, act_of(args)?, args, &Say { texts: &texts, lang })?;
        let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
    };
    make().map_err(|f| plain(app, f))
}
