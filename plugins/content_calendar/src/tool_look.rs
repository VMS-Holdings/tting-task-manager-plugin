//! What the assistant can read: an overview, a tool for each kind of thing that can be many, and the open times.
use crate::model::{self, Cx, Post, clip, ids, line};
use crate::rpc::{Out, Rpc};
use crate::tools::{TAG, done, tell};
use crate::view;
use crate::{db, feeds, files, posts, rules, share, when};
use chrono::Days;
use serde_json::{Map, Value, json};
use std::collections::HashMap;

pub const WEEK: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
/// States a saved view can be narrowed down to, and how the screen calls them.
pub const VIEW_STATUS: [(&str, &str); 5] = [("draft", "draft"), ("overdue", "late"), ("scheduled", "scheduled"), ("due", "due"), ("posted", "posted")];
const MOST: usize = 100;

/// Kinds, limits and extra boxes of every service, for the description of a tool.
pub fn services_text() -> String {
    let list = |v: &Value| v.as_array().into_iter().flatten().filter_map(|x| x["id"].as_str()).collect::<Vec<_>>().join(", ");
    let one = |s: &Value| {
        let mut out = format!("{}: {} letters", s["id"].as_str().unwrap_or_default(), s["limit"]);
        if s["thread"] == true {
            out += ", thread";
        }
        if s["kinds"].is_array() {
            out += &format!(", kinds {}", list(&s["kinds"]));
        }
        if s["extra"].is_array() {
            let field = |x: &Value| {
                let options: Vec<&str> = x["options"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                let name = x["id"].as_str().unwrap_or_default();
                if options.is_empty() { name.to_string() } else { format!("{name} ({})", options.join(" or ")) }
            };
            out += &format!(", extra {}", s["extra"].as_array().into_iter().flatten().map(field).collect::<Vec<_>>().join(", "));
        }
        out
    };
    format!("Per service: {}. Pictures and videos can only be attached by the person on the screen.", rules::services().as_array().into_iter().flatten().map(one).collect::<Vec<_>>().join("; "))
}

fn at_text(cx: &Cx, at: Option<i64>) -> Value {
    json!(at.map(|at| format!("{} {}", when::date_of(at, cx.tz), when::time_of(at, cx.tz))))
}

pub struct Names {
    tags: HashMap<i64, String>,
}

impl Names {
    pub fn open(cx: &Cx) -> Out<Self> {
        Ok(Names { tags: db::all(cx, "SELECT id, name FROM tags", [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect() })
    }

    fn of(&self, tags: &[i64]) -> Vec<&String> {
        tags.iter().filter_map(|t| self.tags.get(t)).collect()
    }

    /// 0 stands for having no tag, and is an empty name.
    fn of_view(&self, tags: &[i64]) -> Vec<&str> {
        tags.iter().filter_map(|t| if *t == 0 { Some("") } else { self.tags.get(t).map(String::as_str) }).collect()
    }
}

pub fn status(cx: &Cx, p: &Post) -> &'static str {
    let passed = p.at.is_some_and(|at| at <= cx.now);
    match p.status.as_str() {
        "posted" => "posted",
        "scheduled" if passed => "due",
        "scheduled" => "scheduled",
        _ if p.at.is_none() => "undated",
        _ if passed => "overdue",
        _ => "draft",
    }
}

/// Why each text cannot go on the schedule.
pub fn problems(cx: &Cx, p: &Post) -> Out<Vec<String>> {
    let kinds: HashMap<i64, String> = db::all(cx, "SELECT id, kind FROM files", [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
    let mut out = vec![];
    for v in &p.variants {
        let Some(ch) = v.channel.and_then(|c| model::channel(cx, c).ok()) else {
            out.push("no channel is chosen".to_string());
            continue;
        };
        let files: Vec<&str> = v.files.iter().filter_map(|f| kinds.get(f)).map(String::as_str).collect();
        for (key, n) in rules::problems(ch.rules(), &v.kind, &v.parts, &v.extra, &files) {
            let why = match key.as_str() {
                "empty" => "it has no text or file".into(),
                "too_long" => format!("the text is {n} over the limit"),
                "tags" => format!("it has {n} hashtags too many"),
                "comment_tags" => format!("the first comment has {n} hashtags too many"),
                "media" => "it needs a picture or video, which the person attaches on the screen".into(),
                "video" => "it needs a video, which the person attaches on the screen".into(),
                "parts" => "the thread has more than 25 parts".into(),
                "dates" => "the end is before the start".into(),
                "url" => "a link is not an http address".into(),
                "comment" => "the first comment is too long".into(),
                "field" => "an extra box is too long".into(),
                key => format!("`extra.{key}` is missing or wrong"),
            };
            out.push(format!("{} ({}): {why}", ch.name, ch.service));
        }
    }
    Ok(out)
}

fn files_json(cx: &Cx, list: &[i64]) -> Out<Vec<Value>> {
    let rows = files::rows(cx, list)?;
    Ok(list.iter().filter_map(|id| rows.get(id.to_string())).map(|f| json!({ "name": f["name"], "kind": f["kind"], "missing": f["missing"] })).collect())
}

pub fn post_json(cx: &Cx, names: &Names, p: &Post, whole: bool) -> Out<Value> {
    let mut out = json!({
        "id": p.id, "rev": p.rev, "status": status(cx, p), "when": at_text(cx, if p.is("posted") { p.posted_at } else { p.at }), "channels": p.channels(),
        "text": clip(&p.variants[0].text(), if whole { 0 } else { 280 }), "tags": names.of(&p.tags), "sample": p.sample,
    });
    if let Some((until, left)) = p.repeat.as_ref().and_then(posts::repeat_left) {
        out["repeat"] = json!({ "until": until, "left": left });
    }
    if p.idea_id.is_some() {
        out["idea"] = json!(p.idea_id);
    }
    if whole {
        out["text"].take();
        let said = |v: &model::Variant| Ok(json!({ "channel": v.channel, "kind": v.kind, "parts": v.parts, "extra": v.extra, "files": files_json(cx, &v.files)? }));
        out["variants"] = json!(p.variants.iter().map(said).collect::<Out<Vec<_>>>()?);
        out["made_with"] = json!(db::all(cx, "SELECT id FROM posts WHERE grp = ?1 AND id <> ?2 ORDER BY id", (&p.grp, p.id), |r| r.get::<_, i64>(0))?);
        let notes = db::all(cx, "SELECT id, text FROM notes WHERE post_id = ?1 ORDER BY id", [p.id], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "text": r.get::<_, String>(1)? })))?;
        out["notes"] = json!(notes);
        if !p.is("posted") {
            out["not_ready"] = json!(problems(cx, p)?);
        }
    }
    Ok(out)
}

fn idea_json(cx: &Cx, names: &Names, made: &HashMap<i64, Vec<i64>>, i: &view::Idea, whole: bool) -> Rpc {
    let mut out = json!({ "id": i.id, "rev": i.rev, "title": i.title, "body": clip(&i.body, if whole { usize::MAX } else { 280 }), "stage": i.stage_id, "tags": names.of(&i.tags),
        "posts": made.get(&i.id).cloned().unwrap_or_default(), "sample": i.sample });
    out["files"] = if whole { json!(files_json(cx, &i.files)?) } else { json!(i.files.len()) };
    Ok(out)
}

/// A saved view in the words of the tool that changes it.
fn view_json(names: &Names, id: i64, name: &str, data: &Value) -> Value {
    let filter = &data["filter"];
    let status: Vec<&str> = filter["looks"].as_array().into_iter().flatten().filter_map(|l| VIEW_STATUS.iter().find(|s| *l == s.1).map(|s| s.0)).collect();
    json!({ "id": id, "name": name, "look": data["sched"].as_str().unwrap_or("calendar"), "channels": ids(&filter["channels"]), "tags": names.of_view(&ids(&filter["tags"])), "status": status })
}

pub fn overview(cx: &Cx) -> Rpc {
    let names = Names::open(cx)?;
    let live = model::posts(cx, "status <> 'posted'", [])?;
    let of = |want: &str| -> Out<Vec<Value>> {
        let mut some: Vec<&Post> = live.iter().filter(|p| status(cx, p) == want).collect();
        some.sort_by_key(|p| p.at);
        some.into_iter().take(30).map(|p| post_json(cx, &names, p, false)).collect()
    };
    let count = |want: &str| live.iter().filter(|p| status(cx, p) == want).count();
    let channels: Vec<Value> = view::channels(cx)?.into_iter().map(|mut c| {
        let week: Map<String, Value> = WEEK.iter().enumerate().filter(|(i, _)| c["schedule"][i]["on"] == true).map(|(i, d)| (d.to_string(), c["schedule"][i]["times"].clone())).collect();
        c["schedule"] = json!(week);
        c["this_week"] = c["week"].take();
        c["waiting"] = c["upcoming"].take();
        for k in ["week", "upcoming", "per_week"] {
            c.as_object_mut().map(|o| o.remove(k));
        }
        c
    }).collect();
    let all = view::ideas(cx, "1", [])?;
    let stages: Vec<Value> = view::stages(cx)?.into_iter().map(|mut s| {
        s["ideas"] = json!(all.iter().filter(|i| s["id"] == json!(i.stage_id)).count());
        s
    }).collect();
    let views = db::all(cx, "SELECT id, name, data FROM views ORDER BY pos, id", [], |r| {
        Ok(view_json(&names, r.get(0)?, &r.get::<_, String>(1)?, &serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or_default()))
    })?;
    let who = db::setting(cx, "who")?;
    let result = json!({
        "now": at_text(cx, Some(cx.now)), "sample": crate::sample::is_there(cx)?,
        "settings": { "time_zone": cx.tz.name(), "week_start": if cx.week_start()? == 1 { "monday" } else { "sunday" }, "show_free_times": db::setting(cx, "show_slots")? != false,
            "topic": who["what"].as_str().unwrap_or_default(), "audience": who["whom"].as_str().unwrap_or_default() },
        "channels": channels, "stages": stages, "ideas_without_stage": all.iter().filter(|i| i.stage_id.is_none()).count(), "tags": view::tags(cx)?,
        "weeks_in_a_row": view::streak(cx)?, "due": of("due")?, "overdue_drafts": of("overdue")?,
        "counts": { "scheduled": count("scheduled"), "due": count("due"), "drafts_with_a_day": count("draft") + count("overdue"), "drafts_without_a_day": count("undated"), "posted": db::count(cx, "SELECT count(*) FROM posts WHERE status = 'posted'", [])? },
        "hashtags": db::all(cx, "SELECT id, rev, name, text FROM hashtags ORDER BY id", [], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "rev": r.get::<_, i64>(1)?, "name": r.get::<_, String>(2)?, "text": r.get::<_, String>(3)? })))?,
        "views": views,
    });
    done(format!("{} channels, {} posts due, {} scheduled. It is {} in {}.", channels.len(), count("due"), count("scheduled"), result["now"].as_str().unwrap_or_default(), cx.tz.name()), result)
}

/// The moments of the asked days, `[from, to)`.
fn span(cx: &Cx, args: &Value) -> Out<(Option<i64>, Option<i64>)> {
    let day = |k: &str| match args[k].as_str() {
        Some(d) => when::read_date(d).map(Some).ok_or_else(|| tell(format!("`{k}` must be YYYY-MM-DD"))),
        None => Ok(None),
    };
    let (from, to) = (day("from")?, day("to")?);
    if from.zip(to).is_some_and(|(from, to)| to < from) {
        return Err(tell("`to` is before `from`"));
    }
    Ok((from.map(|d| when::instant(d.into(), cx.tz)), to.map(|d| when::instant((d + Days::new(1)).into(), cx.tz))))
}

/// Tags by name. An empty name is for what has none.
fn asked_tags(cx: &Cx, args: &Value) -> Out<Option<(Vec<i64>, bool)>> {
    let Some(list) = args["with_tags"].as_array().filter(|l| !l.is_empty()) else { return Ok(None) };
    let named: Vec<&str> = list.iter().filter_map(Value::as_str).filter(|n| !n.trim().is_empty()).collect();
    Ok(Some((tags(cx, &json!(named))?, named.len() < list.len())))
}

/// An id that is not there is an error, so that a mistake does not look like "nothing found".
pub fn there(cx: &Cx, table: &str, what: &str, list: &[i64]) -> Out<()> {
    let known = model::known(cx, table, list)?;
    match list.iter().find(|id| !known.contains(id)) {
        Some(id) => Err(tell(format!("There is no {what} {id}"))),
        None => Ok(()),
    }
}

fn channels_asked(cx: &Cx, args: &Value) -> Out<Vec<i64>> {
    let asked = ids(&args["in_channels"]);
    there(cx, "channels", "channel", &asked)?;
    Ok(asked)
}

/// The ids of tags by name. A name that is no tag is an error, so that a typing mistake does not make one.
pub fn tags(cx: &Cx, names: &Value) -> Out<Vec<i64>> {
    let mut out = vec![];
    for name in names.as_array().into_iter().flatten().filter_map(Value::as_str) {
        out.push(crate::shelf::tag_id(cx, name)?.ok_or_else(|| tell(format!("There is no tag \"{name}\". Make it with {TAG} `add` first.")))?);
    }
    Ok(out)
}

fn has_words(args: &Value) -> impl Fn(&str) -> bool {
    let words: Vec<String> = args["words"].as_str().unwrap_or_default().to_lowercase().split_whitespace().map(String::from).collect();
    move |text| {
        let low = text.to_lowercase();
        words.iter().all(|w| low.contains(w))
    }
}

fn page<'a, T>(cx: &Cx, args: &Value, what: &str, list: &'a [T]) -> (&'a [T], String, Value) {
    let most = args["limit"].as_u64().unwrap_or(MOST as u64) as usize;
    let skip = (args["skip"].as_u64().unwrap_or(0) as usize).min(list.len());
    let part = &list[skip..list.len().min(skip + most)];
    let more = list.len() - skip - part.len();
    (part, format!("{} of {} {what}. Times are in {}.", part.len(), list.len(), cx.tz.name()), json!({ "total": list.len(), "more": more, "time_zone": cx.tz.name() }))
}

pub fn find_posts(cx: &Cx, args: &Value) -> Rpc {
    let (names, said) = (Names::open(cx)?, has_words(args));
    let asked = ids(&args["ids"]);
    there(cx, "posts", "post", &asked)?;
    let tagged = asked_tags(cx, args)?;
    let (from, to) = span(cx, args)?;
    let (channels, looks) = (channels_asked(cx, args)?, args["status"].as_array().cloned().unwrap_or_default());
    let mut list = model::posts(cx, "1", [])?;
    list.retain(|p| {
        let at = if p.is("posted") { p.posted_at } else { p.at };
        let look = status(cx, p);
        let look_ok = looks.is_empty() || looks.iter().any(|l| l == look || (l == "draft" && p.is("draft")) || (l == "scheduled" && p.is("scheduled")));
        (asked.is_empty() || asked.contains(&p.id))
            && look_ok
            && tagged.as_ref().is_none_or(|(list, none)| p.tags.iter().any(|t| list.contains(t)) || (*none && p.tags.is_empty()))
            && (channels.is_empty() || p.channels().iter().any(|c| channels.contains(c)))
            && from.is_none_or(|f| at.is_some_and(|a| a >= f))
            && to.is_none_or(|t| at.is_some_and(|a| a < t))
            && said(&p.variants.iter().map(|v| v.text() + "\n" + &v.extra.values().filter_map(Value::as_str).collect::<Vec<_>>().join("\n")).collect::<Vec<_>>().join("\n"))
    });
    list.sort_by_key(|p| (p.is("posted"), p.at.is_none(), if p.is("posted") { p.posted_at.map(|a| -a) } else { p.at }, p.id));
    let (part, line, mut out) = page(cx, args, "posts", &list);
    out["posts"] = json!(part.iter().map(|p| post_json(cx, &names, p, !asked.is_empty())).collect::<Out<Vec<_>>>()?);
    done(line, out)
}

pub fn find_ideas(cx: &Cx, args: &Value) -> Rpc {
    let (names, said, made) = (Names::open(cx)?, has_words(args), view::made_from(cx)?);
    let asked = ids(&args["ids"]);
    there(cx, "ideas", "idea", &asked)?;
    let tagged = asked_tags(cx, args)?;
    let stage = args.get("in_stage");
    there(cx, "stages", "stage", &stage.and_then(Value::as_i64).into_iter().collect::<Vec<_>>())?;
    let mut list = view::ideas(cx, "1", [])?;
    list.retain(|i| {
        (asked.is_empty() || asked.contains(&i.id))
            && stage.is_none_or(|s| *s == json!(i.stage_id))
            && tagged.as_ref().is_none_or(|(list, none)| i.tags.iter().any(|t| list.contains(t)) || (*none && i.tags.is_empty()))
            && said(&format!("{}\n{}", i.title, i.body))
    });
    let (part, line, mut out) = page(cx, args, "ideas", &list);
    out["ideas"] = json!(part.iter().map(|i| idea_json(cx, &names, &made, i, !asked.is_empty())).collect::<Out<Vec<_>>>()?);
    done(line, out)
}

pub fn templates(cx: &Cx, args: &Value) -> Rpc {
    let said = has_words(args);
    let mut list = db::all(cx, "SELECT id, rev, emoji, title, body FROM templates ORDER BY id", [], |r| {
        Ok(json!({ "own": true, "id": r.get::<_, i64>(0)?, "rev": r.get::<_, i64>(1)?, "emoji": r.get::<_, String>(2)?, "title": r.get::<_, String>(3)?, "body": r.get::<_, String>(4)? }))
    })?;
    let text = |id: &Value, k: &str| cx.t(&format!("tpl.{}.{k}", id.as_str().unwrap_or_default()));
    let given = view::templates();
    list.extend(given.as_array().into_iter().flatten().map(|t| json!({ "own": false, "emoji": t["emoji"], "title": text(&t["id"], "title"), "body": text(&t["id"], "body"), "about": text(&t["id"], "about") })));
    list.retain(|t| said(&["title", "body", "about"].map(|k| t[k].as_str().unwrap_or_default()).join("\n")));
    let (part, line, mut out) = page(cx, args, "templates", &list);
    out["templates"] = json!(part);
    done(line, out)
}

pub fn feeds(cx: &Cx, args: &Value) -> Rpc {
    let said = has_words(args);
    let (feed, group) = (args["feed"].as_i64(), args["group"].as_i64());
    there(cx, "feeds", "feed", &feed.into_iter().collect::<Vec<_>>())?;
    there(cx, "feed_groups", "group", &group.into_iter().collect::<Vec<_>>())?;
    let mut groups = feeds::list(cx)?["groups"].take();
    for f in groups.as_array_mut().into_iter().flatten().filter_map(|g| g["feeds"].as_array_mut()).flatten() {
        *f = json!({ "id": f["id"], "title": f["title"], "url": f["url"], "read": at_text(cx, f["fetched"].as_i64()), "failed": !f["error"].is_null() });
    }
    let known: Vec<Value> = groups.as_array().into_iter().flatten().filter_map(|g| g["feeds"].as_array()).flatten().map(|f| f["url"].clone()).collect();
    let topics = feeds::explore();
    let suggested: Vec<Value> = topics.as_array().into_iter().flatten().flat_map(|t| t["feeds"].as_array().into_iter().flatten().map(|f| json!({ "topic": t["topic"], "title": f["title"], "url": f["url"] })))
        .filter(|f| !known.contains(&f["url"])).collect();
    let sql = "SELECT i.id, i.feed_id, i.title, i.summary, i.url, i.at FROM feed_items i JOIN feeds f ON f.id = i.feed_id WHERE (?1 IS NULL OR f.id = ?1) AND (?2 IS NULL OR f.group_id = ?2) ORDER BY i.at DESC, i.id DESC";
    let mut list = db::all(cx, sql, (feed, group), |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "feed": r.get::<_, i64>(1)?, "title": r.get::<_, String>(2)?, "summary": r.get::<_, String>(3)?, "url": r.get::<_, String>(4)?, "when": at_text(cx, r.get(5)?) }))
    })?;
    list.retain(|i| said(&["title", "summary"].map(|k| i[k].as_str().unwrap_or_default()).join("\n")));
    let (part, line, mut out) = page(cx, args, "feed items", &list);
    (out["items"], out["groups"], out["suggested"]) = (json!(part), groups, json!(suggested));
    done(line, out)
}

pub fn free_times(cx: &Cx, args: &Value) -> Rpc {
    let (from, to) = span(cx, args)?;
    let from = from.unwrap_or(cx.now);
    let asked = channels_asked(cx, args)?;
    let open = view::open_times(cx, from, to.unwrap_or(from.max(cx.now) + 14 * when::DAY), (!asked.is_empty()).then_some(&asked[..]))?;
    let names: HashMap<i64, String> = model::channels(cx)?.into_iter().map(|c| (c.id, c.name)).collect();
    let rows: Vec<Value> = open.iter().take(MOST).map(|o| json!({ "channel": o.channel, "name": names.get(&o.channel).map(|n| line(n, 60)), "when": at_text(cx, Some(o.at)), "kind": if o.tip { "tip" } else { "slot" } })).collect();
    done(format!("{} open times. Times are in {}.", open.len(), cx.tz.name()), json!({ "total": open.len(), "time_zone": cx.tz.name(), "times": rows }))
}

pub fn planned(cx: &Cx, args: &Value) -> Rpc {
    let found = share::dates(cx, args)?;
    done(format!("{} posts. Times are in UTC, the screen is in {}.", found["dates"].as_array().map_or(0, Vec::len), cx.tz.name()), found)
}
