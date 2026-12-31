//! What an assistant can do here: the same data and actions as the screen. What cannot be taken back shows a card first. The card
//! and the work are one plan, made again when it runs: when what it would touch is no longer what the card showed, nothing happens.
use crate::app::App;
use crate::model::Cx;
use crate::rpc::{Fault, Out, Rpc, USER_ERROR};
use crate::tool_look as look;
use crate::tool_work as work;
use serde_json::{Map, Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

pub const OVERVIEW: &str = "content_calendar_overview";
pub const FIND: &str = "content_calendar_find";
pub const FREE: &str = "content_calendar_free_times";
pub const PLANNED: &str = "content_calendar_planned_posts";
pub const IDEAS: &str = "content_calendar_ideas";
pub const POSTS: &str = "content_calendar_posts";
pub const POSTED: &str = "content_calendar_posted";
pub const SETUP: &str = "content_calendar_setup";
pub const IMPORT: &str = "content_calendar_import";
pub const DELETE: &str = "content_calendar_delete";

/// The tools other plugins may call by name. They only read.
pub const GIVES: [&str; 1] = [PLANNED];

/// One action of a tool.
pub struct Act {
    pub tool: &'static str,
    pub name: &'static str,
    pub does: &'static str,
    pub needs: &'static [&'static str],
    pub may: &'static [&'static str],
    /// A person approves it on a card.
    pub asks: bool,
}

const fn act(tool: &'static str, name: &'static str, does: &'static str, needs: &'static [&'static str], may: &'static [&'static str]) -> Act {
    Act { tool, name, does, needs, may, asks: false }
}

const fn ask(tool: &'static str, name: &'static str, does: &'static str, needs: &'static [&'static str], may: &'static [&'static str]) -> Act {
    Act { tool, name, does, needs, may, asks: true }
}

pub const ACTS: [Act; 57] = [
    act(IDEAS, "add", "Adds 1 to 30 ideas at the top of their stage.", &["ideas"], &[]),
    act(IDEAS, "update", "Changes an idea. What is not given stays.", &["id", "rev"], &["title", "body", "tags"]),
    act(IDEAS, "duplicate", "Copies an idea to right below it.", &["id"], &[]),
    act(IDEAS, "move", "Moves an idea to a stage, null for the ideas without one, before another idea or to the end.", &["id", "rev", "stage"], &["before"]),
    act(POSTS, "add", "Writes 1 to 20 posts. Each is a draft unless `how` puts it on the schedule; a draft for several channels then becomes one post for each.", &["posts"], &[]),
    act(POSTS, "from_idea", "Makes a draft of an idea for these channels. The idea stays; its title does not go into the text.", &["idea", "channels"], &["when"]),
    act(POSTS, "update", "Changes the texts or tags of a post. `variants` replaces all texts; attached files stay with their channel. A posted one can only change its tags.", &["id", "rev"], &["variants", "tags"]),
    act(POSTS, "duplicate", "Copies a post to a draft without a day.", &["id"], &[]),
    act(POSTS, "schedule", "Puts a draft on the schedule: `at` the time in `when`, `next` the next open time of each channel, or `first` in front of what waits.", &["id", "rev", "how"], &["when"]),
    act(POSTS, "set_day", "Moves a draft or a scheduled post to `when`. A null `when` takes the day off a draft.", &["id", "rev", "when"], &[]),
    act(POSTS, "next_open", "Moves a post to the next open time of its channel.", &["id", "rev"], &[]),
    act(POSTS, "to_top", "Moves a scheduled post to the first time of its channel; the others move back.", &["id", "rev"], &[]),
    act(POSTS, "to_draft", "Takes a post off the schedule. Its day stays, its repeat ends.", &["id", "rev"], &[]),
    act(POSTS, "repeat", "Repeats a scheduled post every 1 to 30 days, weeks or months, 2 to 52 times in all. The next one appears once one is marked as posted.", &["id", "rev", "every", "unit", "times"], &[]),
    act(POSTS, "stop_repeat", "Ends a repeat. The post that is scheduled now stays.", &["id", "rev"], &[]),
    act(POSTS, "note", "Writes a private note on a post, or changes the one in `note_id`.", &["id", "text"], &["note_id"]),
    act(POSTED, "mark", "Marks a post as posted, at `when`, else at its own time when that has passed, else now.", &["id", "rev"], &["when"]),
    act(POSTED, "unmark", "Takes the mark off again.", &["id", "rev"], &[]),
    act(POSTED, "set_time", "Changes when it was posted. Not in the future.", &["id", "rev", "when"], &[]),
    act(SETUP, "add_channel", "Adds a channel.", &["service", "name"], &["schedule", "goal", "time_zone"]),
    act(SETUP, "update_channel", "Changes the name or weekly goal of a channel, 0 for no goal.", &["channel", "rev"], &["name", "goal"]),
    act(SETUP, "set_schedule", "Changes the weekly posting times or time zone of a channel. Its waiting posts move with it. Refused when more than 6 would move: then use `replace_schedule`.", &["channel", "rev"], &["schedule", "time_zone"]),
    ask(SETUP, "replace_schedule", "The same as `set_schedule`, for any number of waiting posts.", &["channel", "rev"], &["schedule", "time_zone"]),
    act(SETUP, "fit_schedule", "Adds recommended times until the schedule reaches the weekly goal.", &["channel"], &[]),
    act(SETUP, "pause", "Pauses a channel, or starts it again. While paused, nothing is announced.", &["channel", "on"], &[]),
    ask(SETUP, "shuffle", "Puts the waiting posts of a channel in random order.", &["channel"], &[]),
    act(SETUP, "order_channels", "Puts the channels in this order.", &["channels"], &[]),
    act(SETUP, "save_stage", "Adds a stage for ideas, or renames the one in `id`.", &["name"], &["id"]),
    act(SETUP, "move_stage", "Moves a stage one place to the left or right.", &["id", "to"], &[]),
    act(SETUP, "save_tag", "Adds a tag, or changes the one in `id`.", &["name"], &["id", "color"]),
    act(SETUP, "save_template", "Keeps a text to start posts from, or changes the one in `id`.", &["title", "body"], &["id", "emoji"]),
    act(SETUP, "save_hashtags", "Keeps up to 30 hashtags under a name, or changes the ones in `id`.", &["name", "text"], &["id"]),
    act(SETUP, "save_view", "Keeps a way to look at the calendar in the side bar, or changes the one in `id`.", &["name"], &["id", "look", "channels", "tags"]),
    act(SETUP, "add_feed", "Follows a feed, from its address or that of a site that names one.", &["url"], &["group"]),
    act(SETUP, "save_feed_group", "Adds a group for feeds, or renames the one in `id`.", &["name"], &["id"]),
    act(SETUP, "refresh_feeds", "Gets new items of all feeds.", &[], &[]),
    act(SETUP, "set_screen", "Changes the time zone times are shown in, or the first day of the week. No post moves.", &[], &["time_zone", "week_start"]),
    act(SETUP, "load_sample", "Adds made-up channels, ideas and posts to look around.", &[], &[]),
    ask(DELETE, "posts", "Deletes 1 to 100 posts.", &["ids"], &[]),
    ask(DELETE, "ideas", "Deletes 1 to 100 ideas. Posts made of them stay.", &["ids"], &[]),
    ask(DELETE, "stage", "Deletes a stage. Its ideas stay without one.", &["id"], &[]),
    ask(DELETE, "tag", "Deletes a tag and takes it off everything.", &["id"], &[]),
    ask(DELETE, "channel", "Deletes a channel and the posts only it has.", &["id"], &[]),
    ask(DELETE, "note", "Deletes a note.", &["id"], &[]),
    ask(DELETE, "template", "Deletes one of the person's own templates.", &["id"], &[]),
    ask(DELETE, "hashtags", "Deletes a bundle of hashtags.", &["id"], &[]),
    ask(DELETE, "feed", "Stops following a feed.", &["id"], &[]),
    ask(DELETE, "feed_group", "Deletes a group and the feeds in it.", &["id"], &[]),
    ask(DELETE, "view", "Deletes a saved view.", &["id"], &[]),
    ask(DELETE, "queue", "Deletes everything a channel has on the schedule.", &["id"], &[]),
    ask(DELETE, "drafts", "Deletes the drafts of a channel. Those for other channels too only lose this one.", &["id"], &[]),
    ask(DELETE, "sample", "Deletes the made-up sample. What the person made stays.", &[], &[]),
    // Tools with one action have an entry without a name.
    act(OVERVIEW, "", "Start here. The channels with their posting times, weekly goal and progress, the stages with how many ideas they hold, tags, own templates, hashtag bundles, views and feeds, how this week goes, which posts are due and which drafts are past their day. Ids and `rev` numbers for the other tools come from here and from content_calendar_find.", &[], &[]),
    act(FIND, "", "Finds posts, ideas, templates or feed items. Gives up to 100 and how many there are in all. With `ids`, the whole posts or ideas: every text, its extra boxes and notes.", &["what"], &["ids", "words", "from", "to", "status", "in_channels", "with_tags", "in_stage", "limit"]),
    act(FREE, "", "The open times of the channels: `slot` from their weekly times, `tip` a recommended time for a channel without any. Two weeks from today when no days are given.", &[], &["from", "to", "in_channels"]),
    act(PLANNED, "", "A short list of the posts still to go up between two moments, without the sample: what another plugin puts on a calendar. Scheduled posts, also when their time passed and they are not marked as posted, and drafts with a time. `at` is in UTC and `title` is at most 60 letters. One post for several channels at the same time is one row. `more`: there were over 500, so the last ones are left out. To answer the user or to change a post use content_calendar_find, which has `rev`, the text and times in the zone of the screen.", &["from", "to"], &[]),
    ask(IMPORT, "", "Puts 1 to 100 rows of a plan in at once, a post for each channel. Rows without a time go to the next open time, rows that are past or not ready become drafts, new tags are made. For a few posts use content_calendar_posts.", &["rows", "channels", "how_in"], &[]),
];

/// An error for the assistant, in plain English.
pub fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

const WHEN: &str = "`YYYY-MM-DD HH:mm` in the time zone of the screen, or only a day.";

fn property(name: &str) -> Value {
    let text = |d: &str| json!({ "type": "string", "description": d });
    let id = |d: &str| json!({ "type": "integer", "description": d });
    let id_list = |d: &str| json!({ "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": 100, "description": d });
    let one_of = |d: &str, list: &[&str]| json!({ "type": "string", "enum": list, "description": d });
    let tags = json!({ "type": "array", "items": { "type": "string" }, "maxItems": 10, "description": "Names of tags that are there." });
    let variants = json!({ "type": "array", "minItems": 1, "maxItems": 50, "description": format!("What the post says on each channel. {}", look::services_text()), "items": {
        "type": "object", "additionalProperties": false, "required": ["parts"], "properties": {
            "channel": { "type": ["integer", "null"], "description": "Null for a draft without a channel." },
            "parts": { "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": 25, "description": "The text. More than one only for a thread." },
            "kind": { "type": "string" },
            "extra": { "type": "object", "description": "Extra boxes of the service, as strings or booleans." }
        } } });
    match name {
        "ideas" => json!({ "type": "array", "minItems": 1, "maxItems": 30, "items": { "type": "object", "additionalProperties": false, "properties": {
            "title": { "type": "string", "maxLength": 150 }, "body": { "type": "string", "maxLength": 10000 }, "tags": tags, "stage": { "type": ["integer", "null"] } } } }),
        "posts" => json!({ "type": "array", "minItems": 1, "maxItems": 20, "items": { "type": "object", "additionalProperties": false, "required": ["variants"], "properties": {
            "variants": variants, "tags": tags, "idea": { "type": "integer", "description": "The idea it is made of." }, "note": { "type": "string" },
            "how": one_of("Leave out for a draft. `at` needs `when`.", &["at", "next", "first"]), "when": text(WHEN) } } }),
        "rows" => json!({ "type": "array", "minItems": 1, "maxItems": 100, "items": { "type": "object", "additionalProperties": false, "required": ["text"], "properties": {
            "text": { "type": "string" }, "when": text(WHEN), "tags": { "type": "array", "items": { "type": "string" } }, "image": text("The address of a picture."), "board": { "type": "string" },
            "channel": { "type": "integer", "description": "Only this channel instead of `channels`." } } } }),
        "variants" => variants,
        "tags" => tags,
        "with_tags" => json!({ "type": "array", "items": { "type": "string" }, "description": "Names. One of them is enough. An empty name finds what has no tag." }),
        "in_channels" => json!({ "type": "array", "items": { "type": "integer" }, "description": "Only these channels." }),
        "in_stage" => json!({ "type": ["integer", "null"], "description": "Ideas in this stage; null for those without one." }),
        "status" => json!({ "type": "array", "items": { "type": "string", "enum": ["draft", "undated", "overdue", "scheduled", "due", "posted"] }, "description": "`undated` and `overdue` are drafts, `due` is scheduled and its time has passed." }),
        "what" => one_of("", &["posts", "ideas", "templates", "feed_items"]),
        "words" => text("Words that must all be in it."),
        "from" => text("First day, YYYY-MM-DD."),
        "limit" => json!({ "type": "integer", "minimum": 1, "maximum": 100 }),
        "rev" => id("The `rev` you read. When the row changed since, nothing happens."),
        "stage" => json!({ "type": ["integer", "null"] }),
        "when" => json!({ "type": ["string", "null"], "description": WHEN }),
        "how" => one_of("", &["at", "next", "first"]),
        "how_in" => one_of("", &["schedule", "draft"]),
        "unit" => one_of("", &["day", "week", "month"]),
        "every" => json!({ "type": "integer", "minimum": 1, "maximum": 30 }),
        "times" => json!({ "type": "integer", "minimum": 2, "maximum": 52 }),
        "service" => one_of("", &crate::rules::services().as_array().into_iter().flatten().filter_map(|s| s["id"].as_str()).collect::<Vec<_>>()),
        "schedule" => json!({ "type": "object", "additionalProperties": false, "description": "Times of each day as HH:mm. A day left out has none.",
            "properties": look::WEEK.iter().map(|d| (d.to_string(), json!({ "type": "array", "items": { "type": "string" } }))).collect::<Map<_, _>>() }),
        "goal" => json!({ "type": "integer", "minimum": 0, "maximum": 21, "description": "Posts a week." }),
        "time_zone" => text("An IANA name such as Asia/Seoul."),
        "week_start" => one_of("", &["sunday", "monday"]),
        "on" => json!({ "type": "boolean" }),
        "color" => text("violet, pink, red, orange, yellow, green, teal, blue or gray, or one of them with _soft."),
        "look" => one_of("", &["calendar", "list", "board"]),
        "channel" => id("From content_calendar_overview."),
        "channels" => json!({ "type": "array", "items": { "type": "integer" }, "minItems": 1, "description": "From content_calendar_overview." }),
        "ids" => id_list("From content_calendar_find."),
        "id" | "note_id" | "idea" | "before" | "group" => json!({ "type": "integer" }),
        _ => json!({ "type": "string" }),
    }
}

fn acts(tool: &str, outside: bool) -> Vec<&'static Act> {
    ACTS.iter().filter(|a| a.tool == tool && (!outside || !a.asks)).collect()
}

/// The fields of a call, under the names the schema has. `to` and `how` mean different things in two tools.
fn fields(tool: &str, name: &str) -> (String, Value) {
    match (tool, name) {
        (PLANNED, "from") => ("from".into(), json!({ "type": "string", "description": "A moment with its zone, such as 2027-01-01T00:00:00Z." })),
        (PLANNED, "to") => ("to".into(), json!({ "type": "string", "description": "The moment to stop before, written the same way." })),
        (SETUP, "to") => ("to".into(), json!({ "type": "string", "enum": ["left", "right"] })),
        (_, "to") => ("to".into(), json!({ "type": "string", "description": "Last day, YYYY-MM-DD." })),
        (IMPORT, "how_in") => ("how".into(), property("how_in")),
        _ => (name.into(), property(name)),
    }
}

fn describe(tool: &'static str, outside: bool) -> Option<Value> {
    let list = acts(tool, outside);
    let about = match tool {
        IDEAS => "Changes the ideas: what the person may post some day, in stages.",
        POSTS => "Writes posts and puts them on the calendar. Nothing is ever posted from here: when the time comes the app reminds the person, who copies the text and posts it. Say so instead of promising that it will be posted.",
        POSTED => "Marks what the person has posted. Use it only after the user said that they posted it themselves.",
        SETUP => "Changes channels, posting times and the other things around the calendar.",
        DELETE => "Deletes things for good. The user approves every call on a card.",
        _ => "",
    };
    let first = list.first()?;
    let asking: Vec<&str> = list.iter().filter(|a| a.asks).map(|a| a.name).collect();
    let mut props = Map::new();
    let (description, need) = if first.name.is_empty() {
        (first.does.to_string(), first.needs.iter().map(|n| fields(tool, n).0).collect())
    } else {
        props.insert("action".into(), json!({ "type": "string", "enum": list.iter().map(|a| a.name).collect::<Vec<_>>() }));
        let line = |a: &&Act| {
            let quoted = |l: &[&str]| format!("`{}`", l.join("`, `"));
            let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs {}.", quoted(a.needs)) };
            let may = if a.may.is_empty() { String::new() } else { format!(" May have {}.", quoted(a.may)) };
            format!("- `{}`: {}{needs}{may}{}", a.name, a.does, if a.asks && tool != DELETE { " The user approves it on a card." } else { "" })
        };
        (format!("{about}\n{}", list.iter().map(line).collect::<Vec<_>>().join("\n")), vec!["action".to_string()])
    };
    for (name, schema) in list.iter().flat_map(|a| a.needs.iter().chain(a.may)).map(|n| fields(tool, n)) {
        props.insert(name, schema);
    }
    let reads = [OVERVIEW, FIND, FREE, PLANNED].contains(&tool);
    let mut out = json!({ "name": tool, "description": description, "inputSchema": { "type": "object", "properties": props, "required": need, "additionalProperties": false },
        "annotations": { "readOnlyHint": reads, "destructiveHint": !asking.is_empty() } });
    if !asking.is_empty() {
        out["ask"] = if first.name.is_empty() || tool == DELETE { json!(true) } else { json!(asking) };
    }
    Some(out)
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    [OVERVIEW, FIND, FREE, PLANNED, IDEAS, POSTS, POSTED, SETUP, IMPORT, DELETE].into_iter().filter_map(|t| describe(t, outside)).collect()
}

pub enum Work {
    /// A change of the data, in the transaction the plan was made in.
    Data(Box<dyn FnOnce(&Cx) -> Rpc>),
    /// Reads other sites first, so it brings its own transaction.
    Net(Box<dyn FnOnce(&App) -> Rpc>),
}

pub struct Plan {
    pub title: String,
    pub rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    pub stamp: String,
    pub work: Work,
}

impl Plan {
    /// For what needs no card.
    pub fn plain(work: impl FnOnce(&Cx) -> Rpc + 'static) -> Self {
        Plan { title: String::new(), rows: vec![], stamp: String::new(), work: Work::Data(Box::new(work)) }
    }
}

pub fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

pub fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

/// The action a call names, with everything it needs.
fn find(tool: &str, args: &Value) -> Out<&'static Act> {
    let list = acts(tool, false);
    let name = args["action"].as_str().unwrap_or_default();
    let one = list.first().ok_or_else(|| tell(format!("unknown tool: {tool}")))?;
    let act = if one.name.is_empty() { one } else { list.iter().find(|a| a.name == name).ok_or_else(|| tell(format!("`action` must be one of: {}", list.iter().map(|a| a.name).collect::<Vec<_>>().join(", "))))? };
    let missing: Vec<String> = act.needs.iter().map(|n| fields(tool, n).0).filter(|n| args.get(n).is_none()).collect();
    if missing.is_empty() { Ok(act) } else { Err(tell(format!("`{}` needs `{}`", if name.is_empty() { tool } else { name }, missing.join("`, `")))) }
}

/// Texts for people, said in English to the assistant.
fn explain(app: &App, e: Fault) -> Fault {
    if e.1.starts_with("error.") { tell(app.env().texts.t("en", &e.1, &[])) } else { e }
}

fn run(app: &App, name: &str, args: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    if let OVERVIEW | FIND | FREE | PLANNED = name {
        find(name, args)?;
        return app.read(|cx| match name {
            OVERVIEW => look::overview(cx),
            FIND => look::find(cx, args),
            PLANNED => look::planned(cx, args),
            _ => look::free_times(cx, args),
        });
    }
    let act = find(name, args)?;
    if act.asks && outside {
        return Err(tell("This works only in a conversation inside the app, where the user can approve it"));
    }
    let e = app.env();
    let later = app.write(|cx| {
        let plan = work::plan(cx, act, args, &e.texts, &e.lang)?;
        if act.asks && given != Some(&json!(plan.stamp)) {
            return Err(tell(if given.is_some() {
                "What this would change is no longer what the user approved, so nothing was done. Call it again to show a new card."
            } else {
                "This needs the user's approval on a card in the app. Nothing was done."
            }));
        }
        Ok(match plan.work {
            Work::Data(work) => Ok(work(cx)?),
            Work::Net(work) => Err(work),
        })
    })?;
    match later {
        Ok(done) => Ok(done),
        Err(work) => work(app),
    }
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    run(app, name, args, stamp, outside).map_err(|e| explain(app, e))
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let made = find(name, args).and_then(|act| {
        if !act.asks {
            return Err(tell(format!("no card for {name}")));
        }
        app.preview(|cx| work::plan(cx, act, args, &app.env().texts, lang))
    });
    let plan = made.map_err(|e| explain(app, e))?;
    let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
    Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
}
