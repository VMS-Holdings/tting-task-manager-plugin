//! What the assistant can change. Every action goes through the functions the screen uses.
use crate::app::App;
use crate::import;
use crate::model::{self, Cx, Post, Variant, check_rev, ids, line};
use crate::rpc::{Fault, Out, Rpc, s};
use crate::text::Texts;
use crate::tool_look::{self as look, Names, WEEK};
use crate::tools::{Act, CHANNEL, FEED, HASHTAGS, IDEA, IMPORT, POST, Plan, SAMPLE, SETTINGS, STAGE, TAG, TEMPLATE, VIEW, Work, done, stamp, tell};
use crate::undo::Track;
use crate::{channels, db, feeds, ideas, posts, sample, shelf, view, when};
use serde_json::{Map, Value, json};

pub const NOTE_MOST: usize = posts::NOTE_MOST;
/// Rows named on a card.
const NAMED: usize = 5;
/// Posts a changed schedule may move without asking.
const MOVES: usize = 6;

/// `YYYY-MM-DD HH:mm` as the day and time the screen sends.
fn split_when(v: &Value) -> Out<(Value, Value)> {
    let Some(text) = v.as_str().map(|t| t.trim().replacen('T', " ", 1)) else { return Ok((Value::Null, Value::Null)) };
    let (day, time) = text.split_once(' ').map_or((text.as_str(), None), |(d, t)| (d, Some(t.trim())));
    let bad = || tell("`when` must be `YYYY-MM-DD HH:mm` or `YYYY-MM-DD`");
    when::read_date(day).ok_or_else(bad)?;
    if let Some(t) = time {
        when::read_time(t).ok_or_else(bad)?;
    }
    Ok((json!(day), json!(time)))
}

fn schedule_of(v: &Value) -> Out<Value> {
    for t in WEEK.iter().flat_map(|d| v[*d].as_array().into_iter().flatten()) {
        t.as_str().and_then(when::read_time).ok_or_else(|| tell(format!("{t} is no time; write HH:mm")))?;
    }
    Ok(WEEK.iter().map(|d| json!({ "on": v[*d].as_array().is_some_and(|t| !t.is_empty()), "times": v[*d].as_array().cloned().unwrap_or_default() })).collect())
}

/// `args` with other names or values in it.
fn with(args: &Value, more: Value) -> Value {
    let mut all: Map<String, Value> = args.as_object().cloned().unwrap_or_default();
    all.remove("action");
    all.extend(more.as_object().cloned().unwrap_or_default());
    Value::Object(all)
}

fn id_of(args: &Value, key: &str) -> i64 {
    args[key].as_i64().unwrap_or(0)
}

/// The posts after a change, for the assistant to go on with.
fn shown(cx: &Cx, said: &str, list: &[i64]) -> Rpc {
    let names = Names::open(cx)?;
    let rows = list.iter().map(|id| look::post_json(cx, &names, &model::post(cx, *id)?, false)).collect::<Out<Vec<_>>>()?;
    let when: Vec<&str> = rows.iter().filter_map(|r| r["when"].as_str()).collect();
    let at = if when.is_empty() { String::new() } else { format!(" {} ({}).", when.join(", "), cx.tz.name()) };
    done(format!("{said}{at}"), json!({ "time_zone": cx.tz.name(), "posts": rows }))
}

/// Says what is missing instead of only that something is.
fn ready(cx: &Cx, id: i64) -> Out<()> {
    let why = look::problems(cx, &model::post(cx, id)?)?;
    if why.is_empty() { Ok(()) } else { Err(tell(format!("Post {id} is not ready for the schedule: {}.", why.join("; ")))) }
}

/// A kind or an extra box the service does not have would be dropped or never seen.
fn fits(ch: &model::Channel, v: &Value) -> Out<()> {
    let has = |key: &str, id: &str| ch.rules()[key].as_array().into_iter().flatten().find(|x| x["id"] == id);
    let named = |key: &str| ch.rules()[key].as_array().into_iter().flatten().filter_map(|x| x["id"].as_str()).collect::<Vec<_>>().join(", ");
    let takes = |key: &str| if named(key).is_empty() { "none".into() } else { named(key) };
    if let Some(kind) = v["kind"].as_str().filter(|k| !k.is_empty() && has("kinds", k).is_none()) {
        return Err(tell(format!("{} has no kind `{kind}`. Its kinds: {}", ch.service, takes("kinds"))));
    }
    for (key, value) in v["extra"].as_object().into_iter().flatten() {
        let field = has("extra", key).ok_or_else(|| tell(format!("{} has no extra box `{key}`. Its boxes: {}", ch.service, takes("extra"))))?;
        let options = field["options"].as_array();
        let good = match field["type"].as_str() {
            Some("toggle") => value.is_boolean(),
            Some("date") => value.as_str().is_some_and(|d| d.is_empty() || when::read_date(d).is_some()),
            _ => value.is_string() && options.is_none_or(|o| o.contains(value) || *value == ""),
        };
        if !good {
            let want = match field["type"].as_str() {
                Some("toggle") => "true or false".into(),
                Some("date") => "a day, YYYY-MM-DD".into(),
                _ => options.map_or("text".into(), |o| format!("one of: {}", o.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "))),
            };
            return Err(tell(format!("`extra.{key}` must be {want}")));
        }
    }
    Ok(())
}

/// The texts of a call with the files and boxes the post has already.
fn variants(cx: &Cx, given: &Value, was: &[Variant]) -> Out<Value> {
    let mut out = vec![];
    for v in given.as_array().into_iter().flatten() {
        let id = v["channel"].as_i64();
        match id {
            Some(id) => fits(&model::channel(cx, id).map_err(|_| tell(format!("There is no channel {id}")))?, v)?,
            None if v["kind"].is_string() || v["extra"].is_object() => return Err(tell("`kind` and `extra` belong to a channel, and this text has none")),
            None => {}
        }
        if out.iter().any(|o: &Value| o["channel"].as_i64() == id) {
            return Err(tell("`variants` has two texts for the same channel"));
        }
        // A text that had no channel yet gives its files to the first channel.
        let old = was.iter().find(|w| w.channel == id).or_else(|| was.first().filter(|w| w.channel.is_none()));
        let mut extra = old.map(|o| o.extra.clone()).unwrap_or_default();
        extra.extend(v["extra"].as_object().cloned().unwrap_or_default());
        let kind = v["kind"].as_str().or(old.map(|o| o.kind.as_str())).unwrap_or_default();
        out.push(json!({ "channel": id, "kind": kind, "parts": v["parts"], "extra": extra, "files": old.map(|o| o.files.clone()).unwrap_or_default() }));
    }
    if out.len() > 1 && out.iter().any(|v| v["channel"].is_null()) {
        return Err(tell("A text without a channel stands alone in `variants`"));
    }
    Ok(json!(out))
}

fn ideas_work(cx: &Cx, act: &str, args: &Value) -> Rpc {
    let one = |id: i64, said: &str| done(said, json!({ "id": id, "rev": db::count(cx, "SELECT rev FROM ideas WHERE id = ?1", [id])? }));
    let id = id_of(args, "id");
    match act {
        "add" => {
            let mut made = vec![];
            for i in args["ideas"].as_array().into_iter().flatten().rev() {
                look::there(cx, "stages", "stage", &ids(&json!([i["stage"]])))?;
                let got = ideas::save(cx, &json!({ "title": i["title"], "body": i["body"], "stage_id": i["stage"], "tags": look::tags(cx, &i["tags"])?, "files": [] }))?;
                made.insert(0, got["id"].clone());
            }
            done(format!("{} ideas added.", made.len()), json!({ "ids": made }))
        }
        "update" => {
            check_rev(cx, "ideas", id, &args["rev"])?;
            let was = view::ideas(cx, "id = ?1", [id])?.pop().ok_or_else(|| tell("That idea is gone"))?;
            let tags = if args["tags"].is_array() { look::tags(cx, &args["tags"])? } else { was.tags };
            let or = |k: &str, old: String| args[k].as_str().map_or(old, String::from);
            ideas::save(cx, &json!({ "id": id, "title": or("title", was.title), "body": or("body", was.body), "stage_id": was.stage_id, "tags": tags, "files": was.files }))?;
            one(id, "Idea changed.")
        }
        "duplicate" => one(ideas::duplicate(cx, id)?["id"].as_i64().unwrap_or(0), "Idea copied."),
        _ => {
            look::there(cx, "stages", "stage", &ids(&json!([args["stage"]])))?;
            if let Some(before) = args["before"].as_i64()
                && (before == id || view::ideas(cx, "id = ?1 AND stage_id IS ?2", (before, args["stage"].as_i64()))?.is_empty())
            {
                return Err(tell(format!("`before`: there is no other idea {before} in that stage")));
            }
            ideas::move_to(cx, &with(args, json!({ "stage_id": args["stage"] })))?;
            one(id, "Idea moved.")
        }
    }
}

fn save_post(cx: &Cx, args: &Value) -> Out<i64> {
    let saved = posts::save(cx, args)?;
    if saved["conflict"].is_string() {
        return Err(tell("The post changed since you read it. Read it again."));
    }
    saved["id"].as_i64().ok_or_else(|| tell("The post is empty"))
}

fn posts_work(cx: &Cx, act: &str, args: &Value) -> Rpc {
    let id = id_of(args, "id");
    let mut t = Track::default();
    if !["add", "from_idea", "delete_note"].contains(&act) {
        check_rev(cx, "posts", id, &args["rev"])?;
    }
    match act {
        "add" => {
            let mut made = vec![];
            for p in args["posts"].as_array().into_iter().flatten() {
                look::there(cx, "ideas", "idea", &ids(&json!([p["idea"]])))?;
                let (date, time) = split_when(&p["when"])?;
                let how = p["how"].as_str();
                let mut new = json!({ "variants": variants(cx, &p["variants"], &[])?, "tags": look::tags(cx, &p["tags"])?, "idea_id": p["idea"], "kept": true });
                if how.is_none() && !date.is_null() {
                    (new["date"], new["time"]) = (date.clone(), time.clone());
                }
                let id = save_post(cx, &new)?;
                if p["note"].is_string() {
                    posts::note_save(cx, &json!({ "post_id": id, "text": p["note"] }))?;
                }
                match how {
                    Some(how) => {
                        ready(cx, id)?;
                        if how == "at" && date.is_null() {
                            return Err(tell("`how` at needs `when`"));
                        }
                        made.extend(posts::schedule(cx, id, posts::read_how(cx, &json!({ "how": how, "date": date, "time": time }))?, &mut t)?);
                    }
                    None => made.push(id),
                }
            }
            shown(cx, &format!("{} posts saved.", made.len()), &made)
        }
        "from_idea" => {
            let idea = view::ideas(cx, "id = ?1", [id_of(args, "idea")])?.pop().ok_or_else(|| tell("There is no such idea"))?;
            let into = ids(&args["channels"]);
            let text = if idea.body.trim().is_empty() { &idea.title } else { &idea.body };
            let texts: Vec<Value> = into.iter().map(|c| json!({ "channel": c, "parts": [text], "files": idea.files })).collect();
            look::there(cx, "channels", "channel", &into)?;
            let mut new = json!({ "variants": texts, "tags": idea.tags, "idea_id": idea.id, "kept": true });
            if args["when"].is_string() {
                (new["date"], new["time"]) = split_when(&args["when"])?;
            }
            shown(cx, "Draft made.", &[save_post(cx, &new)?])
        }
        "update" => {
            let was = model::post(cx, id)?;
            let texts = if args["variants"].is_array() { variants(cx, &args["variants"], &was.variants)? } else { was.variants.iter().map(Variant::json).collect() };
            if was.is("posted") && args["variants"].is_array() {
                return Err(tell("What is posted keeps its text. Only its tags can change."));
            }
            let tags = if args["tags"].is_array() { look::tags(cx, &args["tags"])? } else { was.tags.clone() };
            let saved = save_post(cx, &json!({ "id": id, "variants": texts, "tags": tags, "kept": true }));
            if saved.as_ref().is_err_and(|e| e.1 == "error.not_ready") {
                return Err(tell("With this text the post is not ready for the schedule it is on. Check the limits, or use `to_draft` first."));
            }
            shown(cx, "Post changed.", &[saved?])
        }
        "duplicate" => shown(cx, "Copied to a draft without a day.", &[id_of(&posts::duplicate(cx, args)?, "id")]),
        "schedule" => {
            ready(cx, id)?;
            let (date, time) = split_when(&args["when"])?;
            if args["how"] == "at" && date.is_null() {
                return Err(tell("`how` at needs `when`"));
            }
            let made = posts::schedule(cx, id, posts::read_how(cx, &json!({ "how": args["how"], "date": date, "time": time }))?, &mut t)?;
            shown(cx, "On the schedule:", &made)
        }
        "set_day" => {
            let (date, time) = split_when(&args["when"])?;
            shown(cx, "Moved.", &[posts::move_to(cx, &with(args, json!({ "date": date, "time": time })), &mut t)?])
        }
        "next_open" => shown(cx, "Moved to the next open time:", &[posts::to_next(cx, args, &mut t)?]),
        "to_top" => shown(cx, "Moved to the front:", &[posts::to_top(cx, args, &mut t)?]),
        "swap" => {
            let with = id_of(args, "with");
            look::there(cx, "posts", "post", &[with])?;
            let same = |e: Fault| if e.1 == "error.fixed_time" { tell("Only posts of the same channel that wait at its weekly times can change places. Use `set_day` for the others.") } else { e };
            shown(cx, "They changed places:", &[posts::swap(cx, args, &mut t).map_err(same)?, with])
        }
        "to_draft" => shown(cx, "It is a draft again.", &[posts::to_draft(cx, args, &mut t)?]),
        "repeat" => {
            posts::repeat(cx, args)?;
            shown(cx, "It repeats now.", &[id])
        }
        "stop_repeat" => {
            posts::call(cx, "post.repeat_stop", args)?;
            shown(cx, "The repeat ended.", &[id])
        }
        "mark_posted" => {
            let (date, time) = split_when(&args["when"])?;
            let done = posts::posted(cx, id, posts::read_at(cx, &date, &time)?, &mut t)?;
            let more = match done.next {
                Some(_) => " The last one listed is the next of the repeat.",
                None if done.ended => " Its repeat is over.",
                None => "",
            };
            shown(cx, &format!("Marked as posted.{more}"), &[done.ids, done.next.into_iter().collect()].concat())
        }
        "unmark_posted" => {
            posts::call(cx, "post.unpost", args)?;
            shown(cx, "The mark is off.", &[id])
        }
        "set_posted_time" => {
            let (date, time) = split_when(&args["when"])?;
            posts::call(cx, "post.posted_at", &with(args, json!({ "date": date, "time": time })))?;
            shown(cx, "Changed.", &[id])
        }
        _ => {
            if let Some(note) = args["note_id"].as_i64()
                && db::count(cx, "SELECT count(*) FROM notes WHERE id = ?1 AND post_id = ?2", (note, id))? == 0
            {
                return Err(tell(format!("Post {id} has no note {note}")));
            }
            let saved = posts::note_save(cx, &json!({ "id": args["note_id"], "post_id": id, "text": args["text"] }))?;
            done("Note saved.", json!({ "note_id": saved["id"] }))
        }
    }
}

/// A channel with some of its settings changed, as the channel window saves it.
fn channel_args(cx: &Cx, args: &Value) -> Out<Value> {
    let was = model::channel(cx, id_of(args, "channel"))?;
    Ok(json!({
        "id": was.id, "rev": args["rev"], "name": args["name"].as_str().unwrap_or(&was.name), "tz": args["time_zone"].as_str().unwrap_or(&was.tz), "goal": args["goal"].as_i64().unwrap_or(was.goal),
        "schedule": if args["schedule"].is_object() { schedule_of(&args["schedule"])? } else { when::schedule_json(&was.schedule) },
    }))
}

fn channel_work(cx: &Cx, act: &str, args: &Value) -> Rpc {
    let channel = id_of(args, "channel");
    if act != "add" {
        look::there(cx, "channels", "channel", &ids(&json!([args["channel"]])))?;
    }
    match act {
        "add" => {
            let new = with(args, json!({ "tz": args["time_zone"], "schedule": schedule_of(&args["schedule"])? }));
            let (id, _) = channels::save(cx, &new, &mut Track::default())?;
            db::put_setting(cx, "started", &json!(true))?;
            done("Channel added.", json!({ "id": id, "rev": 1 }))
        }
        "update" | "set_schedule" => {
            let (id, moves) = channels::save(cx, &channel_args(cx, args)?, &mut Track::default())?;
            if moves > MOVES {
                return Err(tell(format!("This would move {moves} waiting posts, so the user has to approve it: call `replace_schedule` with the same fields.")));
            }
            done(format!("Channel saved. {moves} waiting posts moved."), json!({ "id": id, "rev": model::channel(cx, id)?.rev, "moved": moves }))
        }
        "fit_schedule" => {
            let n = channels::fit(cx, channel)?;
            done(format!("{n} times added."), json!({ "added": n }))
        }
        "pause" => {
            channels::pause(cx, channel, args["on"] == true)?;
            done(if args["on"] == true { "Paused." } else { "Started again. Posts of the schedule went to its next open times." }, json!({}))
        }
        _ => {
            let order = ids(&args["channels"]);
            look::there(cx, "channels", "channel", &order)?;
            channels::order(cx, &json!({ "ids": order })).and_then(|_| done("Order saved.", json!({})))
        }
    }
}

fn was(cx: &Cx, table: &str, columns: &[&str], id: i64) -> Out<Vec<String>> {
    let sql = format!("SELECT {} FROM {table} WHERE id = ?1", columns.join(", "));
    let row = db::one(cx, &sql, [id], |r| (0..columns.len()).map(|i| r.get(i)).collect::<rusqlite::Result<Vec<String>>>())?;
    row.ok_or_else(|| tell(format!("There is no {id} in {table}")))
}

/// `args` with the columns it leaves out as they are now.
fn filled(cx: &Cx, table: &str, columns: &[&str], args: &Value) -> Out<Value> {
    if args["id"].is_null() {
        return Ok(args.clone());
    }
    let kept: Map<String, Value> = columns.iter().zip(was(cx, table, columns, id_of(args, "id"))?).filter(|(k, _)| args[**k].is_null()).map(|(k, v)| (k.to_string(), json!(v))).collect();
    Ok(with(args, Value::Object(kept)))
}

fn stage_work(cx: &Cx, act: &str, args: &Value) -> Rpc {
    let id = id_of(args, "id");
    if act != "move" {
        let saved = ideas::stage_save(cx, args)?;
        return done("Stage saved.", json!({ "id": saved["id"] }));
    }
    let order: Vec<i64> = view::stages(cx)?.iter().filter_map(|s| s["id"].as_i64()).collect();
    let (edge, by) = if args["side"] == "left" { (order.first(), -1) } else { (order.last(), 1) };
    if edge == Some(&id) {
        return Err(tell("It is at that end already"));
    }
    ideas::stage_move(cx, &json!({ "id": id, "by": by })).and_then(|_| done("Stage moved.", json!({})))
}

/// The filter of a view with the given parts changed. What only the screen sets stays.
fn view_work(cx: &Cx, args: &Value) -> Rpc {
    let mut data: Value = match args["id"].as_i64() {
        Some(id) => serde_json::from_str(&was(cx, "views", &["data"], id)?[0]).unwrap_or_default(),
        None => json!({ "sched": "calendar", "filter": { "channels": [], "tags": [], "looks": [] } }),
    };
    if args["look"].is_string() {
        data["sched"] = args["look"].clone();
    }
    if args["channels"].is_array() {
        let list = ids(&args["channels"]);
        look::there(cx, "channels", "channel", &list.iter().copied().filter(|id| *id != 0).collect::<Vec<_>>())?;
        data["filter"]["channels"] = json!(list);
    }
    if let Some(names) = args["tags"].as_array() {
        let (none, named): (Vec<&Value>, Vec<&Value>) = names.iter().partition(|n| n.as_str().is_some_and(|n| n.trim().is_empty()));
        let mut list = look::tags(cx, &json!(named))?;
        list.extend(none.first().map(|_| 0));
        data["filter"]["tags"] = json!(list);
    }
    if let Some(list) = args["status"].as_array() {
        data["filter"]["looks"] = look::VIEW_STATUS.iter().filter(|s| list.iter().any(|l| l == s.0)).map(|s| s.1).collect();
    }
    let saved = shelf::view_save(cx, &json!({ "id": args["id"], "name": args["name"], "data": data }))?;
    done("View saved.", json!({ "id": saved["id"] }))
}

fn settings_work(cx: &Cx, args: &Value) -> Rpc {
    if let Some(tz) = args["time_zone"].as_str() {
        when::zone(tz).ok_or_else(|| tell(format!("{tz} is no IANA time zone")))?;
        db::put_setting(cx, "tz", &json!(tz))?;
    }
    if let Some(day) = args["week_start"].as_str() {
        db::put_setting(cx, "week_start", &json!(i64::from(day == "monday")))?;
    }
    if args["show_free_times"].is_boolean() {
        db::put_setting(cx, "show_slots", &args["show_free_times"])?;
    }
    if args["topic"].is_string() || args["audience"].is_string() {
        let was = db::setting(cx, "who")?;
        let or = |given: &str, kept: &str| args[given].as_str().or(was[kept].as_str()).unwrap_or_default().trim().to_string();
        db::put_setting(cx, "who", &json!({ "what": or("topic", "what"), "whom": or("audience", "whom") }))?;
    }
    done("Saved. No post moved.", json!({}))
}

fn small_work(cx: &Cx, act: &Act, args: &Value) -> Rpc {
    let (said, saved) = match (act.tool, act.name) {
        (STAGE, name) => return stage_work(cx, name, args),
        (VIEW, _) => return view_work(cx, args),
        (SETTINGS, _) => return settings_work(cx, args),
        (SAMPLE, _) => {
            let had = sample::is_there(cx)?;
            sample::load(cx)?;
            return done(if had { "The sample is there already." } else { "The sample is there now. It is made up." }, json!({ "added": !had }));
        }
        (TAG, _) => ("Tag saved.", shelf::tag_save(cx, &filled(cx, "tags", &["name"], args)?)?),
        (TEMPLATE, _) => ("Template saved.", shelf::template_save(cx, &filled(cx, "templates", &["title", "body", "emoji"], args)?)?),
        (HASHTAGS, _) => ("Hashtags saved.", shelf::hashtags_save(cx, &filled(cx, "hashtags", &["name", "text"], args)?)?),
        _ => ("Group saved.", feeds::group_save(cx, &json!({ "id": args["group"], "name": args["name"] }))?),
    };
    done(said, json!({ "id": saved["id"] }))
}

// ---------- with a card ----------

struct Card<'a> {
    texts: &'a Texts,
    lang: &'a str,
}

impl Card<'_> {
    fn say(&self, key: &str) -> String {
        self.texts.t(self.lang, &format!("card.{key}"), &[])
    }

    fn n(&self, key: &str, n: usize) -> String {
        self.texts.t(self.lang, &format!("card.{key}"), &[("n", n.to_string())])
    }

    fn row(&self, key: &str, value: impl Into<String>) -> (String, String) {
        (self.say(key), value.into())
    }

    /// The first few, and how many more.
    fn names(&self, list: &[String]) -> String {
        let mut lines: Vec<String> = list.iter().take(NAMED).cloned().collect();
        if list.len() > NAMED {
            lines.push(self.n("more", list.len() - NAMED));
        }
        lines.join("\n")
    }
}

fn post_name(cx: &Cx, p: &Post) -> String {
    let text = line(&p.variants[0].text(), 60);
    let text = if text.is_empty() { cx.t("post.empty_text") } else { text };
    match if p.is("posted") { p.posted_at } else { p.at } {
        Some(at) => format!("{} {} · {text}", when::date_of(at, cx.tz), when::time_of(at, cx.tz)),
        None => text,
    }
}

type Doing = Box<dyn FnOnce(&Cx) -> Rpc>;

/// `what` is deleted for good, by its id or by the `ids` of the call.
fn delete_plan(cx: &Cx, act: &str, id: i64, args: &Value, card: &Card) -> Out<Plan> {
    let list = ids(&args["ids"]);
    let gone = |what: &str, id: i64| tell(format!("There is no {what} {id}. Nothing was deleted."));
    let finish = |title: &str, rows: Vec<(String, String)>, of: String, work: Doing| Ok(Plan { title: card.say(title), rows, stamp: stamp(&(act, of)), work: Work::Data(work) });
    let revs = |list: &[Post]| list.iter().map(|p| format!("{}:{}", p.id, p.rev)).collect::<Vec<_>>().join(",");
    match act {
        "posts" => {
            let found = list.iter().map(|id| model::post(cx, *id).map_err(|_| gone("post", *id))).collect::<Out<Vec<_>>>()?;
            let names: Vec<String> = found.iter().map(|p| post_name(cx, p)).collect();
            let mut rows = vec![card.row("count", found.len().to_string()), card.row("which", card.names(&names))];
            if found.iter().any(|p| p.repeat.is_some()) {
                rows.push(card.row("with_it", card.say("repeat")));
            }
            finish("delete_posts", rows, revs(&found), Box::new(move |cx| done(format!("{} posts deleted.", posts::delete(cx, &list)?), json!({ "deleted": list }))))
        }
        "ideas" => {
            let found = list.iter().map(|id| view::ideas(cx, "id = ?1", [id])?.pop().ok_or_else(|| gone("idea", *id))).collect::<Out<Vec<_>>>()?;
            let names: Vec<String> = found.iter().map(|i| line(if i.title.is_empty() { &i.body } else { &i.title }, 60)).collect();
            let of = found.iter().map(|i| format!("{}:{}", i.id, i.rev)).collect::<Vec<_>>().join(",");
            finish("delete_ideas", vec![card.row("count", found.len().to_string()), card.row("which", card.names(&names))], of, Box::new(move |cx| done(format!("{} ideas deleted.", ideas::delete(cx, &list)?), json!({ "deleted": list }))))
        }
        "channel" | "queue" | "drafts" => {
            let ch = model::channel(cx, id).map_err(|_| gone("channel", id))?;
            let (own, shared) = channels::split(cx, id, match act { "queue" => "scheduled", "drafts" => "draft", _ => "" })?;
            let mut rows = vec![card.row("channel", ch.name.clone())];
            let names: Vec<String> = own.iter().map(|p| post_name(cx, p)).collect();
            if act == "channel" {
                rows.push(card.row("with_it", card.n("posts_n", own.len())));
            } else {
                rows.push(card.row("count", (own.len() + shared.len()).to_string()));
            }
            if !names.is_empty() {
                rows.push(card.row("which", card.names(&names)));
            }
            let title = match act { "queue" => "empty_queue", "drafts" => "empty_drafts", _ => "delete_channel" };
            let act = act.to_string();
            let of = format!("{}:{}|{}|{}", ch.id, ch.rev, revs(&own), revs(&shared));
            finish(title, rows, of, Box::new(move |cx| if act == "channel" { channels::delete(cx, id).and_then(|_| done("Channel deleted.", json!({}))) } else { done("Emptied.", channels::empty(cx, id, &act)?) }))
        }
        "sample" => {
            if !sample::is_there(cx)? {
                return Err(tell("There is no sample to delete."));
            }
            let n = |table: &str| db::count(cx, &format!("SELECT count(*) FROM {table} WHERE sample"), []).map(|n| n as usize);
            let (p, i, c) = (n("posts")?, n("ideas")?, n("channels")?);
            let rows = vec![card.row("which", format!("{}\n{}", card.n("posts_n", p), card.n("ideas_n", i)))];
            finish("clear_sample", rows, format!("{p}:{i}:{c}"), Box::new(|cx| sample::clear(cx).and_then(|_| done("Sample deleted.", json!({})))))
        }
        _ => {
            let (table, column, title) = match act {
                "stage" => ("stages", "name", "delete_stage"),
                "tag" => ("tags", "name", "delete_tag"),
                "note" => ("notes", "text", "delete_note"),
                "template" => ("templates", "title", "delete_template"),
                "hashtags" => ("hashtags", "name", "delete_hashtags"),
                "feed" => ("feeds", "title", "delete_feed"),
                "feed_group" => ("feed_groups", "name", "delete_feed_group"),
                _ => ("views", "name", "delete_view"),
            };
            let name: String = db::one(cx, &format!("SELECT {column} FROM {table} WHERE id = ?1"), [id], |r| r.get(0))?.ok_or_else(|| gone(act, id))?;
            let mut rows = vec![card.row("which", line(&name, 200))];
            let mut n = 0;
            if let Some((sql, key)) = match act {
                "stage" => Some(("SELECT count(*) FROM ideas WHERE stage_id = ?1", "moved_n")),
                "tag" => Some(("SELECT (SELECT count(*) FROM posts, json_each(posts.tags) j WHERE j.value = ?1) + (SELECT count(*) FROM ideas, json_each(ideas.tags) j WHERE j.value = ?1)", "loses_n")),
                "feed_group" => Some(("SELECT count(*) FROM feeds WHERE group_id = ?1", "feeds_n")),
                _ => None,
            } {
                n = db::count(cx, sql, [id])?;
                rows.push(card.row("with_it", card.n(key, n as usize)));
            }
            let act = act.to_string();
            let of = format!("{id}:{name}:{n}");
            finish(title, rows, of, Box::new(move |cx| {
                match act.as_str() {
                    "stage" => ideas::stage_delete(cx, id),
                    "tag" => shelf::tag_delete(cx, id),
                    _ => shelf::drop_row(cx, table, id),
                }?;
                done("Deleted.", json!({}))
            }))
        }
    }
}

fn import_plan(cx: &Cx, args: &Value, card: &Card) -> Out<Plan> {
    let rows = args["rows"].as_array().cloned().unwrap_or_default();
    let all = model::channels(cx)?;
    let chosen = ids(&args["channels"]);
    let named = |id: i64| all.iter().find(|c| c.id == id).map(|c| c.name.clone()).ok_or_else(|| tell(format!("There is no channel {id}")));
    let mut names = chosen.iter().map(|c| named(*c)).collect::<Out<Vec<_>>>()?;
    let mut ready = vec![];
    let mut lines = vec![];
    for r in &rows {
        let (date, time) = split_when(&r["when"])?;
        if let Some(own) = r["channel"].as_i64() {
            let name = named(own)?;
            if !names.contains(&name) {
                names.push(name);
            }
        }
        let text = line(r["text"].as_str().unwrap_or_default(), 60);
        if text.is_empty() && s(r, "image").is_empty() {
            return Err(tell("Every row needs a `text`"));
        }
        lines.push(r["when"].as_str().map_or(text.clone(), |w| format!("{w} · {text}")));
        ready.push(with(r, json!({ "date": date, "time": time })));
    }
    let how = if args["how"] == "draft" { "draft" } else { "schedule" };
    let shown = vec![card.row("count", rows.len().to_string()), card.row("channel", names.join(", ")), card.row("how", card.say(&format!("to_{how}"))), card.row("first", card.names(&lines))];
    let send = json!({ "rows": ready, "channels": chosen, "how": how });
    let work = Work::Net(Box::new(move |app| {
        let made = import::apply(app, &send)?;
        done(format!("{} posts put in, {} of them as drafts. {} pictures could not be fetched.", made["n"], made["drafts"], made["no_image"]), with(&made, json!({ "undo": null })))
    }));
    Ok(Plan { title: card.say("import"), rows: shown, stamp: stamp(&(args.to_string(), names)), work })
}

/// What an action would do now. The card is in `lang`, the language the person reads.
pub fn plan(cx: &Cx, act: &'static Act, args: &Value, texts: &Texts, lang: &str) -> Out<Plan> {
    let card = Card { texts, lang };
    let given = args.clone();
    let id = id_of(args, "id");
    let net = |work: Box<dyn FnOnce(&App) -> Rpc>| Ok(Plan { work: Work::Net(work), ..Plan::plain(|_| Ok(Value::Null)) });
    match (act.tool, act.name) {
        (IMPORT, _) => import_plan(cx, args, &card),
        (POST, "delete") => delete_plan(cx, "posts", 0, args, &card),
        (POST, "delete_note") => delete_plan(cx, "note", id_of(args, "note_id"), args, &card),
        (IDEA, "delete") => delete_plan(cx, "ideas", 0, args, &card),
        (CHANNEL, "delete") => delete_plan(cx, "channel", id_of(args, "channel"), args, &card),
        (CHANNEL, "empty_queue") => delete_plan(cx, "queue", id_of(args, "channel"), args, &card),
        (CHANNEL, "empty_drafts") => delete_plan(cx, "drafts", id_of(args, "channel"), args, &card),
        (CHANNEL, "replace_schedule") => schedule_plan(cx, args, &card),
        (CHANNEL, "shuffle") => shuffle_plan(cx, args, &card),
        (STAGE, "delete") => delete_plan(cx, "stage", id, args, &card),
        (TAG, "delete") => delete_plan(cx, "tag", id, args, &card),
        (TEMPLATE, "delete") => delete_plan(cx, "template", id, args, &card),
        (HASHTAGS, "delete") => delete_plan(cx, "hashtags", id, args, &card),
        (VIEW, "delete") => delete_plan(cx, "view", id, args, &card),
        (FEED, "delete") => delete_plan(cx, "feed", id, args, &card),
        (FEED, "delete_group") => delete_plan(cx, "feed_group", id_of(args, "group"), args, &card),
        (SAMPLE, "clear") => delete_plan(cx, "sample", 0, args, &card),
        (FEED, "add") => {
            look::there(cx, "feed_groups", "group", &ids(&json!([args["group"]])))?;
            net(Box::new(move |app| {
                let made = feeds::add(app, &given)?;
                done(format!("Following {}.", made["title"].as_str().unwrap_or_default()), made)
            }))
        }
        (FEED, "refresh") => {
            look::there(cx, "feeds", "feed", &ids(&args["feeds"]))?;
            net(Box::new(move |app| {
                let failed = feeds::refresh(app, &json!({ "ids": given["feeds"] }))?;
                done(format!("Feeds read. {} did not answer.", failed["failed"].as_array().map_or(0, Vec::len)), failed)
            }))
        }
        (IDEA, name) => Ok(Plan::plain(move |cx| ideas_work(cx, name, &given))),
        (POST, name) => Ok(Plan::plain(move |cx| posts_work(cx, name, &given))),
        (CHANNEL, name) => Ok(Plan::plain(move |cx| channel_work(cx, name, &given))),
        _ => Ok(Plan::plain(move |cx| small_work(cx, act, &given))),
    }
}

/// The same as saving the channel, with the number of posts that would move on the card.
fn schedule_plan(cx: &Cx, args: &Value, card: &Card) -> Out<Plan> {
    let new = channel_args(cx, args)?;
    let was = model::channel(cx, id_of(args, "channel"))?;
    // Tried out in the open transaction, and taken back by its savepoint.
    cx.execute_batch("SAVEPOINT try_schedule").map_err(Fault::from)?;
    let moves = channels::save(cx, &new, &mut Track::default());
    cx.execute_batch("ROLLBACK TO try_schedule; RELEASE try_schedule").map_err(Fault::from)?;
    let (_, moves) = moves?;
    let rows = vec![card.row("channel", was.name), card.row("moves", card.n("posts_n", moves))];
    let work: Doing = Box::new(move |cx| {
        let (id, moves) = channels::save(cx, &new, &mut Track::default())?;
        done(format!("Channel saved. {moves} waiting posts moved."), json!({ "id": id, "moved": moves }))
    });
    Ok(Plan { title: card.say("schedule"), rows, stamp: stamp(&(was.id, was.rev, moves)), work: Work::Data(work) })
}

fn shuffle_plan(cx: &Cx, args: &Value, card: &Card) -> Out<Plan> {
    let ch = model::channel(cx, id_of(args, "channel"))?;
    let queue = channels::queue(cx, ch.id)?;
    if queue.len() < 2 {
        return Err(tell("There are not two posts to shuffle."));
    }
    let rows = vec![card.row("channel", ch.name.clone()), card.row("count", card.n("posts_n", queue.len()))];
    let work: Doing = Box::new(move |cx| done(format!("{} posts shuffled.", channels::shuffle(cx, ch.id, &mut Track::default())?), json!({})));
    Ok(Plan { title: card.say("shuffle"), rows, stamp: stamp(&(ch.id, queue)), work: Work::Data(work) })
}
