//! What an assistant can read and do. Removing for good asks the person on a card; every other change can be made again on the screen.
use crate::app::{App, Saved, ids, keep_ideas};
use crate::board::{Book, ENOUGH, HIT_TIMES, HIT_VIEWS};
use crate::rpc::{Fault, Out, Rpc, USER_ERROR, opt, s, user};
use crate::store::{self, Bad, Idea, PARTS};
use crate::text::Texts;
use crate::{db, insta, num, sample};
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

const OVERVIEW: &str = "marketing_overview";
const REFERENCES: &str = "marketing_references";
const IDEAS: &str = "marketing_ideas";
const REELS: &str = "marketing_reels";
pub const EDIT_DIRECTION: &str = "marketing_edit_direction";
pub const EDIT_REFERENCE: &str = "marketing_edit_reference";
pub const EDIT_IDEA: &str = "marketing_edit_idea";
pub const EDIT_REEL: &str = "marketing_edit_reel";
pub const INSTAGRAM: &str = "marketing_instagram";
pub const SAMPLES: &str = "marketing_samples";
const MOST: usize = 50;
const MOST_LISTED: usize = 100;
/// Rows named on a card.
const NAMED: usize = 5;

struct Act {
    name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    /// The methods of the screen it does the work of.
    covers: &'static [&'static str],
    /// A person approves it on a card.
    asks: bool,
    /// Needs the app: a card or a key it keeps.
    inside: bool,
}

const fn act(name: &'static str, covers: &'static [&'static str], does: &'static str, needs: &'static [&'static str], may: &'static [&'static str]) -> Act {
    Act { name, does, needs, may, covers, asks: false, inside: false }
}

const fn asks(mut a: Act) -> Act {
    (a.asks, a.inside) = (true, true);
    a
}

/// A tool that changes one kind of thing.
struct Edit {
    name: &'static str,
    about: &'static str,
    acts: &'static [Act],
}

const EDITS: [Edit; 6] = [
    Edit { name: EDIT_DIRECTION, about: "Changes the direction of the user's short videos: what to be followed for, the formats that are tried, and the account. marketing_overview reads them.", acts: &[
        act("set_aim", &["aim.set"], "Sets the one thing the user wants to be followed for.", &["aim"], &[]),
        act("set_formats", &["formats.set"], "Sets the formats the user is trying, at most 5, in place of the ones before.", &["formats"], &[]),
        act("set_account", &["account.set"], "Notes the kind of account and its followers, which decide whether trial reels can be used. Refused while Instagram is connected: it is read from there.", &[], &["professional", "followers", "unknown"]),
    ] },
    Edit { name: EDIT_REFERENCE, about: "Changes the kept videos of other people, which marketing_references reads.", acts: &[
        act("add", &["ref.save"], "Keeps a video of someone else that did very well.", &["reference"], &[]),
        act("update", &["ref.save"], "Changes the given fields of one kept video.", &["id", "reference"], &[]),
        asks(act("delete", &["ref.delete"], "Removes kept videos. Ideas made from them stay.", &["ids"], &[])),
    ] },
    // A version is an idea as well: one more video to film, in the same list and with the same changes.
    Edit { name: EDIT_IDEA, about: "Changes what the user is going to film, which marketing_ideas reads: ideas, and versions of an own reel for trial reels. It posts nothing.", acts: &[
        act("add", &["idea.save"], "Adds 1 to 10 ideas to film. `reference_id` names the video they borrow the hook or the place from, `reel_id` the own reel they repeat.", &["ideas"], &["reference_id", "reel_id"]),
        act("add_version", &["idea.save"], "Adds a version of an own reel for a trial reel: `part` is the one thing that changes, `text` what it becomes. Everything else stays.", &["reel_id", "part", "text"], &[]),
        act("update", &["idea.save"], "Changes the given fields of one idea.", &["id", "idea"], &[]),
        act("keep", &["idea.keep"], "Keeps ideas the AI of the screen suggested, once the user picked them.", &["ids"], &[]),
        act("link", &["idea.link"], "Says which reel that is listed already an idea or version became. `reel_id` null takes it back.", &["id", "reel_id"], &["trial"]),
        asks(act("delete", &["idea.delete"], "Removes ideas and versions. The reels posted from them stay.", &["ids"], &[])),
    ] },
    Edit { name: EDIT_REEL, about: "Changes the list of the user's own reels, which marketing_reels reads. It posts nothing.", acts: &[
        act("add", &["reel.save"], "Adds a reel the user posted, with its numbers when they are known. `idea_id` names the idea or version it was made from.", &["reel"], &["idea_id"]),
        act("update", &["reel.save"], "Changes the given fields of one own reel: its numbers now, its hook, topic and format, or `why` it did well.", &["id", "reel"], &[]),
        asks(act("delete", &["reel.delete"], "Removes own reels from this list with their numbers and versions. Nothing is removed at Instagram.", &["ids"], &[])),
    ] },
    Edit { name: INSTAGRAM, about: "The connection to the user's Instagram account, which is made on the screen. marketing_overview tells whether there is one and when it was read.", acts: &[
        Act { inside: true, ..act("sync", &["insta.sync"], "Reads the reels and their numbers from Instagram now. It happens by itself every three hours.", &[], &[]) },
        asks(act("disconnect", &["insta.disconnect"], "Ends the connection and removes the access token. What was read stays. Only the user can connect again, with a new token.", &[], &[])),
    ] },
    Edit { name: SAMPLES, about: "Made-up videos and reels to look around with.", acts: &[
        act("load", &["sample.load"], "Fills in made-up videos and reels to look around. Refused when there is anything already.", &[], &[]),
        asks(act("clear", &["sample.clear"], "Removes what is made up. The user's own stays.", &[], &[])),
    ] },
];

/// The methods a person allows each time the assistant presses for them on the screen. Connecting sends the token to Instagram.
pub fn asking() -> Vec<&'static str> {
    EDITS.iter().flat_map(|t| t.acts).filter(|a| a.asks).flat_map(|a| a.covers).copied().chain(["insta.connect"]).collect()
}

/// The methods without a tool, and why.
pub fn left_out() -> Value {
    json!({
        "clock.set": "Puts another moment in place of now, for the pictures of the plugin's page and the tests. No button does it.",
        "rev": "Only a number the screen asks for every two seconds, to see whether something changed.",
        "insta.connect": "Takes the access token, which only the user pastes. No assistant may see it.",
        "ref.read": "Has a model sort a pasted note into fields and keeps nothing. An assistant sorts the note itself and keeps it with marketing_edit_reference.",
        "ideas.draft": "Has a model write ideas. An assistant writes them itself and adds the ones the user picks with marketing_edit_idea.",
        "version.suggest": "Has a model write examples and keeps nothing. An assistant writes them itself and adds one with `add_version` of marketing_edit_idea.",
        "reel.why": "Has a model guess the reason. An assistant compares the reels itself and keeps the reason with `update` of marketing_edit_reel.",
    })
}

/// Every table, and the tools that read and change it.
pub fn data() -> Value {
    json!({
        "refs": { "reads": [REFERENCES], "changes": [EDIT_REFERENCE, SAMPLES] },
        "ideas": { "reads": [IDEAS, OVERVIEW], "changes": [EDIT_IDEA, EDIT_REEL, SAMPLES] },
        "reels": { "reads": [REELS, OVERVIEW], "changes": [EDIT_REEL, EDIT_IDEA, INSTAGRAM, SAMPLES] },
        "measures": { "reads": [REELS, OVERVIEW], "changes": [EDIT_REEL, INSTAGRAM, SAMPLES] },
        "settings": { "reads": [OVERVIEW], "changes": [EDIT_DIRECTION, INSTAGRAM, SAMPLES], "why": "Holds the direction, the formats, the account and the connection. Beside them are only the language and settings of the app, a count of changes, and which reels of Instagram were removed here." },
    })
}

fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn number(about: &str) -> Value {
    json!({ "type": "integer", "minimum": 0, "description": about })
}

/// Null changes nothing, so a number is emptied by its name.
fn unknown(of: &[&str]) -> Value {
    json!({ "type": "array", "items": { "type": "string", "enum": of }, "description": "What is not known after all. It is emptied; null elsewhere changes nothing." })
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
        "hook": text(HOOK), "place": text(PLACE), "flow": text(FLOW), "format": text(FORMAT), "note": text("At most 500 characters."), "unknown": unknown(&["views", "usual"]) })
}

fn idea() -> Value {
    json!({ "title": text("What it is about. At most 120 characters."), "hook": text(HOOK), "place": text(PLACE), "flow": text("The user's own order, not that of the video it borrows from. One step on each line."), "format": text(FORMAT) })
}

fn reel() -> Value {
    json!({ "url": text("Its address at Instagram."), "title": text("What it is about."), "posted_at": text("YYYY-MM-DDTHH:MM on the user's clock. Numbers are compared at the same age, so ask when it is not known."),
        "hook": text(HOOK), "topic": text("At most 60 characters."), "format": text(FORMAT), "place": text(PLACE), "flow": text(FLOW),
        "trial": json!({ "type": "boolean", "description": "Posted as a trial reel, shown only to people who do not follow." }),
        "views": number("Now."), "reach": number("Now."), "likes": number("Now."), "comments": number("Now."), "shares": number("Now."), "saves": number("Now."),
        "follows": number("New followers it brought. Instagram gives it only on its own screen."), "why": text("Why it did well: hook, topic, format."), "unknown": unknown(&["views", "reach", "likes", "comments", "shares", "saves", "follows"]) })
}

/// One argument of a tool that changes something. `back`: null has a meaning, it takes a link back.
fn prop(name: &str, back: bool) -> Value {
    let id = |about: &str| json!({ "type": "integer", "description": about });
    match name {
        "aim" => text("At most 120 characters."),
        "formats" => json!({ "type": "array", "items": { "type": "string" }, "maxItems": store::FORMATS }),
        "professional" => json!({ "type": "boolean", "description": "A business or creator account. False: a personal one." }),
        "followers" => number("Now."),
        "unknown" => unknown(&["professional", "followers"]),
        "reference" => schema(reference(), &[]),
        "ideas" => json!({ "type": "array", "minItems": 1, "maxItems": 10, "items": schema(idea(), &["title"]) }),
        "idea" => schema(idea(), &[]),
        "reel" => schema(reel(), &[]),
        "id" => id("Of the row to change, from the list tools."),
        "ids" => json!({ "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": MOST, "description": "From the list tools." }),
        "reference_id" => id("From marketing_references."),
        "idea_id" => id("From marketing_ideas."),
        "reel_id" => json!({ "type": if back { json!(["integer", "null"]) } else { json!("integer") }, "description": "From marketing_reels." }),
        "part" => json!({ "type": "string", "enum": PARTS }),
        "text" => text("The new hook, place, flow or format."),
        _ => json!({ "type": "boolean", "description": "It was posted as a trial reel." }),
    }
}

impl Act {
    fn takes(&self) -> impl Iterator<Item = &'static str> {
        self.needs.iter().chain(self.may).copied()
    }

    fn props(&self) -> Map<String, Value> {
        self.takes().map(|k| (k.to_string(), prop(k, self.name == "link"))).collect()
    }
}

impl Edit {
    fn json(&self, outside: bool) -> Option<Value> {
        let acts: Vec<&Act> = self.acts.iter().filter(|a| !outside || !a.inside).collect();
        if acts.is_empty() {
            return None;
        }
        let ticks = |of: &[&str]| of.iter().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(", ");
        let line = |a: &&Act| {
            let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs {}.", ticks(a.needs)) };
            let may = if a.may.is_empty() { String::new() } else { format!(" May take {}.", ticks(a.may)) };
            format!("\n- `{}`: {}{needs}{may}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
        };
        let mut props = Map::from_iter([("action".to_string(), json!({ "type": "string", "enum": acts.iter().map(|a| a.name).collect::<Vec<_>>() }))]);
        props.extend(acts.iter().flat_map(|a| a.props()));
        let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
        let mut v = json!({ "name": self.name, "description": format!("{}{}", self.about, acts.iter().map(line).collect::<String>()),
            "inputSchema": schema(Value::Object(props), &["action"]), "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() } });
        if !outside {
            v["covers"] = json!(acts.iter().flat_map(|a| a.covers).collect::<Vec<_>>());
        }
        if !asking.is_empty() {
            v["ask"] = json!(asking);
        }
        Some(v)
    }
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let read = |name: &str, about: String, props: Value| {
        let mut v = json!({ "name": name, "annotations": { "readOnlyHint": true }, "description": about, "inputSchema": schema(props, &[]) });
        if !outside {
            v["covers"] = json!(["state"]);
        }
        v
    };
    let reads = [
        read(OVERVIEW, format!("Where the user's short videos stand: the direction, the account and whether trial reels can be used, what own reels usually get, how each format does, the reels that won, trials with their verdict, and the next steps. A reel won when its shares and saves are at least twice the usual, counted from {ENOUGH} reels on. Trials compare numbers taken at the same age: `lead` names the version that is ahead, `close` means no real difference yet, and `left_out` says why a row is not compared. `sample` counts made-up rows: tell the user about them."), json!({})),
        read(REFERENCES, format!("Kept videos of other people. `times` is the views against what that account usually gets; from {HIT_TIMES} times on it is a `hit`, or from {HIT_VIEWS} views when the usual is not known."), json!({ "hits_only": { "type": "boolean" }, "text": text("Letters in any field.") })),
        read(IDEAS, "Ideas and trial versions. A version is an own reel (`from_id`) with only `changed` made anew. `reel_id` is the reel it became.".into(), json!({ "state": { "type": "string", "enum": ["to_film", "posted", "suggested"], "description": "Default: all." }, "text": text("Letters in any field.") })),
        read(REELS, "The user's own reels, the newest first, with their last numbers. `score` is shares and saves together, `rate` the same for each 1,000 views. Numbers count from 24 hours after posting on (`settled`).".into(), json!({ "won_only": { "type": "boolean" }, "text": text("Letters in any field.") })),
    ];
    reads.into_iter().chain(EDITS.iter().filter_map(|t| t.json(outside))).collect()
}

/// What was sent, as `of` describes it. Some assistants send every argument there is, with null for those they do not mean: null stays
/// only where it has a meaning. Another kind of value is refused, because it would be read as an empty one, over what is there.
fn fit(of: &Value, v: &Value, at: &str) -> Out<Value> {
    let back = of["type"].is_array();
    let must = |what: &str| Err(tell(format!("`{at}` must be {what}{}, not {v}. Nothing was changed.", if back { " or null" } else { "" })));
    match (of["type"].as_str().or(of["type"][0].as_str()), v) {
        (_, Value::Null) if back => Ok(Value::Null),
        (Some("object"), Value::Object(given)) => {
            let mut out = Map::new();
            for (k, v) in given {
                match of["properties"].get(k) {
                    Some(p) if v.is_null() && p["type"].is_string() => {}
                    None if v.is_null() => {}
                    Some(p) => drop(out.insert(k.clone(), fit(p, v, k)?)),
                    None => return Err(tell(format!("`{at}` does not take `{k}`. It takes: {}", of["properties"].as_object().into_iter().flat_map(|o| o.keys()).cloned().collect::<Vec<_>>().join(", ")))),
                }
            }
            Ok(out.into())
        }
        (Some("object"), Value::Null) if at.starts_with("marketing_") => Ok(json!({})),
        (Some("object"), _) => must("an object"),
        (Some("array"), Value::Array(all)) => all.iter().map(|v| fit(&of["items"], v, at)).collect(),
        (Some("array"), _) => must("a list"),
        (Some("string"), v) if !v.is_string() => must("text"),
        (Some("boolean"), v) if !v.is_boolean() => must("true or false"),
        (Some("integer"), v) => {
            let whole = v.as_i64().or_else(|| v.as_f64().filter(|n| n.fract() == 0.0 && n.abs() < 1e15).map(|n| n as i64)).or_else(|| num::read(v.as_str()?));
            whole.map_or_else(|| must("a whole number"), |n| Ok(json!(n)))
        }
        _ => match of["enum"].as_array() {
            Some(one) if !one.contains(v) => must(&format!("one of {}", one.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "))),
            _ => Ok(v.clone()),
        },
    }
}

/// The action a call names and its arguments, once they fit it.
fn named(tool: &'static Edit, args: &Value) -> Out<(&'static Act, Value)> {
    let name = args["action"].as_str().unwrap_or_default();
    let act = tool.acts.iter().find(|a| a.name == name).ok_or_else(|| tell(format!("`action` must be one of: {}", tool.acts.iter().map(|a| a.name).collect::<Vec<_>>().join(", "))))?;
    let mut given = args.clone();
    given.as_object_mut().map(|o| o.remove("action"));
    let args = fit(&schema(Value::Object(act.props()), &[]), &given, name)?;
    let empty = |k: &str| match args.get(k) {
        None => true,
        Some(v) => v.as_str().is_some_and(|s| s.trim().is_empty()) || (v.as_array().is_some_and(Vec::is_empty) && k != "formats") || v.as_object().is_some_and(Map::is_empty),
    };
    match act.needs.iter().find(|k| empty(k)) {
        Some(k) => Err(tell(format!("`{name}` needs `{k}`"))),
        None => Ok((act, args)),
    }
}

/// The fields of a row, with null for the numbers that are not known after all.
fn item(v: &Value) -> Value {
    let mut out = v.clone();
    if let Some(o) = out.as_object_mut() {
        let gone = o.remove("unknown");
        o.extend(gone.iter().filter_map(Value::as_array).flatten().filter_map(Value::as_str).map(|k| (k.to_string(), Value::Null)));
    }
    out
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
        "bad.reel_there" => "a reel with this `url` is listed already: change it with `update` of marketing_edit_reel".into(),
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
            let now = |i: &Idea| if i.suggested { "suggested" } else if i.reel_id.is_some() { "posted" } else { "to_film" };
            book.ideas.iter().filter(|i| state.is_empty() || now(i) == state).map(|i| { let mut v = book.idea_json(i); v["state"] = json!(now(i)); v }).collect()
        }
    };
    let has = |v: &Value| words.as_ref().is_none_or(|w| v.as_object().into_iter().flat_map(|o| o.values()).any(|x| x.as_str().is_some_and(|t| t.to_lowercase().contains(w))));
    let found: Vec<Value> = all.into_iter().filter(has).map(neat).collect();
    let more = found.len().saturating_sub(MOST_LISTED);
    let some = &found[..found.len() - more];
    let cut = if more > 0 { format!(" The first {} are given, {more} more are left out: narrow them down with `text`.", some.len()) } else { String::new() };
    done(format!("{} found.{cut}", found.len()), json!({ "rows": some, "total": found.len(), "more": more }))
}

type Work<'a> = Box<dyn FnOnce(&Connection) -> Rpc + 'a>;

struct Plan<'a> {
    title: String,
    rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    stamp: String,
    /// Nothing for the connection: it waits for the app, so it must not hold the file.
    work: Option<Work<'a>>,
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
fn plan<'a>(app: &'a App, c: &Connection, book: &'a Book, (tool, act): (&Edit, &Act), args: &'a Value, say: &Say) -> Out<Plan<'a>> {
    let now = |work: Work<'a>| Ok(Plan { title: String::new(), rows: vec![], stamp: String::new(), work: Some(work) });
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
        let lost = if table == "reels" { book.made_from(&wanted).count() } else { 0 };
        if lost > 0 {
            rows.push((say.t("card.versions"), lost.to_string()));
        }
        let ids = wanted.clone();
        let work: Work = Box::new(move |c| {
            let n = if table == "reels" { app.delete_reels(c, &ids)? } else { store::delete(c, table, &ids)? };
            done(format!("{n} removed."), json!({ "removed": n }))
        });
        Ok(Plan { title: say.t(title), rows, stamp: stamp(&(found, lost)), work: Some(work) })
    };
    match (tool.name, act.name) {
        (_, "set_aim") => now(Box::new(move |c| {
            app.set_aim(c, &s(args, "aim"))?;
            done("Direction set.", json!({ "before": book.aim, "aim": store::aim(c)? }))
        })),
        (_, "set_formats") => now(Box::new(move |c| done("Formats set.", json!({ "before": book.formats, "formats": store::put_formats(c, &args["formats"])? })))),
        (_, "set_account") => now(Box::new(move |c| {
            saved(app.set_account(c, &item(args))?.map(|_| 0))?;
            done("Account noted.", store::account(c)?.json())
        })),
        (EDIT_REFERENCE, "add" | "update") => {
            let at = if act.name == "add" { None } else { Some(id()?) };
            now(Box::new(move |c| {
                let id = saved(app.save_ref(c, at, &item(&args["reference"])).map_err(|f| gone(f, "reference"))?)?;
                done("Video kept.", shown(c, "reference", id)?)
            }))
        }
        (EDIT_IDEA, "add") => {
            let rows = args["ideas"].as_array().filter(|a| a.len() <= 10).ok_or_else(|| tell("`ideas` must be a list of at most 10"))?;
            let theirs = args["reference_id"].as_i64().map(|id| book.refs.iter().find(|r| r.id == id).ok_or_else(|| tell("No such reference. Nothing was added."))).transpose()?;
            let own = args["reel_id"].as_i64().map(|id| book.reel(id).ok_or_else(|| tell("No such reel. Nothing was added."))).transpose()?;
            let from = Idea { ref_id: theirs.map(|r| r.id), from_id: own.map(|r| r.id), credit: theirs.map(|r| r.creator.clone()).unwrap_or_default(), ..Idea::default() };
            now(Box::new(move |c| {
                let ids = rows.iter().enumerate().map(|(n, v)| saved(app.save_idea(c, None, v, &from)?).map_err(|f| tell(format!("Idea {}: {}. Nothing was added.", n + 1, f.1)))).collect::<Out<Vec<_>>>()?;
                done(format!("{} ideas added.", ids.len()), json!({ "ids": ids }))
            }))
        }
        (EDIT_IDEA, "update") => {
            let at = id()?;
            now(Box::new(move |c| {
                let id = saved(app.save_idea(c, Some(at), &args["idea"], &Idea::default()).map_err(|f| gone(f, "idea"))?)?;
                done("Idea changed.", shown(c, "idea", id)?)
            }))
        }
        (_, "keep") => now(Box::new(move |c| {
            keep_ideas(c, &ids(args), app.now()).map_err(|f| gone(f, "idea"))?;
            done("Ideas kept.", json!({ "ids": ids(args) }))
        })),
        (_, "add_version") => {
            let part = s(args, "part");
            now(Box::new(move |c| {
                let id = saved(app.save_version(c, args["reel_id"].as_i64().unwrap_or(0), &part, &s(args, "text")).map_err(|f| gone(f, "reel"))?)?;
                done("Version added. The user films it anew: a copy of the same video is shown to fewer people.", shown(c, "idea", id)?)
            }))
        }
        (EDIT_REEL, "add" | "update") => {
            let at = if act.name == "add" { None } else { Some(id()?) };
            now(Box::new(move |c| {
                let id = saved(app.save_reel(c, at, &item(&args["reel"]), args["idea_id"].as_i64()).map_err(|f| gone(f, "reel or idea"))?)?;
                done("Reel saved.", shown(c, "reel", id)?)
            }))
        }
        (_, "link") => now(Box::new(move |c| {
            app.link(c, args["id"].as_i64().unwrap_or(0), args["reel_id"].as_i64(), args["trial"].as_bool()).map_err(|f| gone(f, "reel or idea"))?;
            done("Noted.", shown(c, "idea", args["id"].as_i64().unwrap_or(0))?)
        })),
        (EDIT_REFERENCE, _) => remove("refs", "card.delete_refs", book.refs.iter().map(|r| (r.id, [&r.creator, &r.hook, &r.url].into_iter().find(|x| !x.is_empty()).cloned().unwrap_or_default())).collect()),
        (EDIT_IDEA, _) => remove("ideas", "card.delete_ideas", book.ideas.iter().map(|i| (i.id, if i.version { i.part(i.changed.as_deref().unwrap_or_default()).to_string() } else { i.title.clone() })).collect()),
        (EDIT_REEL, _) => remove("reels", "card.delete_reels", book.reels.iter().map(|r| (r.id, r.name().to_string())).collect()),
        (_, "load") => now(Box::new(move |c| {
            sample::load(c, app)?;
            done("Made-up videos and reels are filled in.", json!({}))
        })),
        (_, "clear") => {
            let n = book.sample();
            if n == 0 {
                return Err(tell("There is no sample to remove."));
            }
            let made_up: Vec<i64> = book.reels.iter().filter(|r| r.sample).map(|r| r.id).collect();
            let lost = book.made_from(&made_up).filter(|i| !i.sample).count();
            let mut rows = vec![(say.t("card.count"), n.to_string())];
            if lost > 0 {
                rows.push((say.t("card.versions"), lost.to_string()));
            }
            let work: Work = Box::new(move |c| done("Made-up rows removed.", json!({ "removed": sample::clear(c, app)? })));
            Ok(Plan { title: say.t("card.clear_sample"), rows, stamp: stamp(&(n, lost)), work: Some(work) })
        }
        (_, "disconnect") => {
            let link = insta::link(c)?;
            let name = link["name"].as_str().ok_or_else(|| user("error.not_connected"))?;
            Ok(Plan { title: say.t("insta.disconnect_title"), rows: vec![(say.t("account.title"), format!("@{name}"))], stamp: stamp(&name), work: None })
        }
        _ => Err(tell("unknown action")),
    }
}

fn run(app: &App, name: &str, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let Some(tool) = EDITS.iter().find(|t| t.name == name) else {
        let read = list(false).into_iter().find(|t| t["name"] == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
        let args = fit(&read["inputSchema"], args, name)?;
        let c = app.db()?;
        let book = app.book(&c)?;
        return if name == OVERVIEW { overview(&c, &book) } else { listed(&book, name, &args) };
    };
    let (act, args) = named(tool, args)?;
    if outside && act.inside {
        return Err(tell(format!("`{}` works only in a conversation inside the app", act.name)));
    }
    // It waits for Instagram, so it must not hold the file.
    if act.name == "sync" {
        let r = insta::sync(app)?;
        return done(if r["running"] == true { "It is being read already." } else { "Read from Instagram." }, r);
    }
    let mut c = app.db()?;
    let tx = c.transaction()?;
    let book = app.book(&tx)?;
    let env = app.env();
    let plan = plan(app, &tx, &book, (tool, act), &args, &Say { texts: &env.texts, lang: &env.lang })?;
    if act.asks && given != Some(&json!(plan.stamp)) {
        return Err(tell(if given.is_some_and(|x| !x.is_null()) {
            "What this would remove changed after the user approved it, so nothing was done. Call it again to show a new card."
        } else {
            "This needs the user's approval on a card in the app. Nothing was done."
        }));
    }
    let Some(work) = plan.work else {
        drop(tx);
        insta::disconnect(app)?;
        return done("Instagram is not connected any more. What was read stays.", json!({ "connected": false }));
    };
    let out = work(&tx)?;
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
        let tool = EDITS.iter().find(|t| t.name == name).ok_or_else(|| tell(format!("unknown tool: {name}")))?;
        let (act, args) = named(tool, args)?;
        let c = app.db()?;
        let book = app.book(&c)?;
        let texts = app.env().texts;
        let plan = plan(app, &c, &book, (tool, act), &args, &Say { texts: &texts, lang })?;
        let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
    };
    make().map_err(|f| plain(app, f))
}
