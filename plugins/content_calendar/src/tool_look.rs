//! What the assistant can read: an overview, a search and the open times.
use crate::model::{self, Cx, Post, clip, ids, line};
use crate::rpc::{Out, Rpc};
use crate::tools::{done, tell};
use crate::view;
use crate::{db, feeds, posts, rules, share, when};
use chrono::Days;
use serde_json::{Map, Value, json};
use std::collections::HashMap;

pub const WEEK: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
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
            out += &format!(", extra {}", list(&s["extra"]));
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
        out["variants"] = p.variants.iter().map(|v| json!({ "channel": v.channel, "kind": v.kind, "parts": v.parts, "extra": v.extra, "files": v.files.len() })).collect();
        let notes = db::all(cx, "SELECT id, text FROM notes WHERE post_id = ?1 ORDER BY id", [p.id], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "text": r.get::<_, String>(1)? })))?;
        out["notes"] = json!(notes);
        if !p.is("posted") {
            out["not_ready"] = json!(problems(cx, p)?);
        }
    }
    Ok(out)
}

fn idea_json(names: &Names, i: &view::Idea, whole: bool) -> Value {
    json!({ "id": i.id, "rev": i.rev, "title": i.title, "body": clip(&i.body, if whole { usize::MAX } else { 280 }), "stage": i.stage_id, "tags": names.of(&i.tags), "files": i.files.len(), "sample": i.sample })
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
    let kept = |sql: &str, key: &str| db::all(cx, sql, [], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, key: r.get::<_, String>(2)? })));
    let result = json!({
        "now": at_text(cx, Some(cx.now)), "time_zone": cx.tz.name(), "week_starts": if cx.week_start()? == 1 { "monday" } else { "sunday" },
        "channels": channels, "stages": stages, "ideas_without_stage": all.iter().filter(|i| i.stage_id.is_none()).count(), "tags": view::tags(cx)?,
        "weeks_in_a_row": view::streak(cx)?, "due": of("due")?, "overdue_drafts": of("overdue")?,
        "counts": { "scheduled": count("scheduled"), "due": count("due"), "drafts_with_a_day": count("draft") + count("overdue"), "drafts_without_a_day": count("undated"), "posted": db::count(cx, "SELECT count(*) FROM posts WHERE status = 'posted'", [])? },
        "templates": kept("SELECT id, title, body FROM templates ORDER BY id", "body")?, "hashtags": kept("SELECT id, name, text FROM hashtags ORDER BY id", "text")?,
        "views": db::all(cx, "SELECT id, name FROM views ORDER BY pos", [], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)? })))?,
        "feed_groups": feeds::list(cx)?["groups"],
    });
    done(format!("{} channels, {} posts due, {} scheduled. It is {} in {}.", channels.len(), count("due"), count("scheduled"), result["now"].as_str().unwrap_or_default(), cx.tz.name()), result)
}

/// The moments of the asked days, `[from, to)`.
fn span(cx: &Cx, args: &Value) -> Out<(Option<i64>, Option<i64>)> {
    let day = |k: &str| match args[k].as_str() {
        Some(d) => when::read_date(d).map(Some).ok_or_else(|| tell(format!("`{k}` must be YYYY-MM-DD"))),
        None => Ok(None),
    };
    Ok((day("from")?.map(|d| when::instant(d.into(), cx.tz)), day("to")?.map(|d| when::instant((d + Days::new(1)).into(), cx.tz))))
}

/// Tags by name. An empty name is for what has none.
fn asked_tags(cx: &Cx, args: &Value) -> Out<Option<(Vec<i64>, bool)>> {
    let Some(list) = args["with_tags"].as_array().filter(|l| !l.is_empty()) else { return Ok(None) };
    let named: Vec<&str> = list.iter().filter_map(Value::as_str).filter(|n| !n.trim().is_empty()).collect();
    Ok(Some((tags(cx, &json!(named))?, named.len() < list.len())))
}

/// The ids of tags by name. A name that is no tag is an error, so that a typing mistake does not make one.
pub fn tags(cx: &Cx, names: &Value) -> Out<Vec<i64>> {
    let mut out = vec![];
    for name in names.as_array().into_iter().flatten().filter_map(Value::as_str) {
        out.push(crate::shelf::tag_id(cx, name)?.ok_or_else(|| tell(format!("There is no tag \"{name}\". Make it with content_calendar_setup `save_tag` first.")))?);
    }
    Ok(out)
}

pub fn find(cx: &Cx, args: &Value) -> Rpc {
    let names = Names::open(cx)?;
    let words: Vec<String> = args["words"].as_str().unwrap_or_default().to_lowercase().split_whitespace().map(String::from).collect();
    let said = |text: String| {
        let low = text.to_lowercase();
        words.iter().all(|w| low.contains(w))
    };
    let most = args["limit"].as_u64().unwrap_or(MOST as u64).clamp(1, MOST as u64) as usize;
    let asked = ids(&args["ids"]);
    let whole = !asked.is_empty();
    let tagged = asked_tags(cx, args)?;
    let has_tag = |own: &[i64]| tagged.as_ref().is_none_or(|(list, none)| own.iter().any(|t| list.contains(t)) || (*none && own.is_empty()));
    let what = args["what"].as_str().unwrap_or_default();
    let (total, rows): (usize, Vec<Value>) = match what {
        "posts" => {
            let (from, to) = span(cx, args)?;
            let (channels, looks) = (ids(&args["in_channels"]), args["status"].as_array().cloned().unwrap_or_default());
            let mut list = model::posts(cx, "1", [])?;
            list.retain(|p| {
                let at = if p.is("posted") { p.posted_at } else { p.at };
                let look = status(cx, p);
                let look_ok = looks.is_empty() || looks.iter().any(|l| l == look || (l == "draft" && p.is("draft")) || (l == "scheduled" && p.is("scheduled")));
                (!whole || asked.contains(&p.id))
                    && look_ok
                    && has_tag(&p.tags)
                    && (channels.is_empty() || p.channels().iter().any(|c| channels.contains(c)))
                    && from.is_none_or(|f| at.is_some_and(|a| a >= f))
                    && to.is_none_or(|t| at.is_some_and(|a| a < t))
                    && said(p.variants.iter().map(|v| v.text() + "\n" + &v.extra.values().filter_map(Value::as_str).collect::<Vec<_>>().join("\n")).collect())
            });
            list.sort_by_key(|p| (p.is("posted"), p.at.is_none(), if p.is("posted") { p.posted_at.map(|a| -a) } else { p.at }, p.id));
            (list.len(), list.iter().take(most).map(|p| post_json(cx, &names, p, whole)).collect::<Out<_>>()?)
        }
        "ideas" => {
            let stage = args.get("in_stage");
            let mut list = view::ideas(cx, "1", [])?;
            list.retain(|i| (!whole || asked.contains(&i.id)) && stage.is_none_or(|s| *s == json!(i.stage_id)) && has_tag(&i.tags) && said(format!("{}\n{}", i.title, i.body)));
            (list.len(), list.iter().take(most).map(|i| idea_json(&names, i, whole)).collect())
        }
        "templates" => {
            let own = db::all(cx, "SELECT id, emoji, title, body FROM templates ORDER BY id", [], |r| Ok(json!({ "own": true, "id": r.get::<_, i64>(0)?, "emoji": r.get::<_, String>(1)?, "title": r.get::<_, String>(2)?, "body": r.get::<_, String>(3)? })))?;
            let text = |id: &Value, k: &str| cx.t(&format!("tpl.{}.{k}", id.as_str().unwrap_or_default()));
            let given = view::templates();
            let given = given.as_array().into_iter().flatten().map(|t| json!({ "own": false, "id": t["id"], "emoji": t["emoji"], "title": text(&t["id"], "title"), "body": text(&t["id"], "body"), "about": text(&t["id"], "about") }));
            let list: Vec<Value> = own.into_iter().chain(given).filter(|t| said(format!("{} {} {}", t["title"], t["body"], t["about"]))).collect();
            (list.len(), list.into_iter().take(most).collect())
        }
        "feed_items" => {
            let sql = "SELECT i.id, f.title, i.title, i.summary, i.url, i.at FROM feed_items i JOIN feeds f ON f.id = i.feed_id ORDER BY i.at DESC, i.id DESC";
            let list = db::all(cx, sql, [], |r| {
                Ok(json!({ "id": r.get::<_, i64>(0)?, "feed": r.get::<_, String>(1)?, "title": r.get::<_, String>(2)?, "summary": r.get::<_, String>(3)?, "url": r.get::<_, String>(4)?, "when": at_text(cx, r.get(5)?) }))
            })?;
            let list: Vec<Value> = list.into_iter().filter(|i| said(format!("{} {}", i["title"], i["summary"]))).collect();
            (list.len(), list.into_iter().take(most).collect())
        }
        _ => return Err(tell("`what` must be one of: posts, ideas, templates, feed_items")),
    };
    done(format!("{} of {total} {}. Times are in {}.", rows.len(), what.replace('_', " "), cx.tz.name()), json!({ "total": total, "time_zone": cx.tz.name(), what: rows }))
}

pub fn free_times(cx: &Cx, args: &Value) -> Rpc {
    let (from, to) = span(cx, args)?;
    let from = from.unwrap_or(cx.now);
    let asked = ids(&args["in_channels"]);
    let open = view::open_times(cx, from, to.unwrap_or(from.max(cx.now) + 14 * when::DAY), (!asked.is_empty()).then_some(&asked[..]))?;
    let names: HashMap<i64, String> = model::channels(cx)?.into_iter().map(|c| (c.id, c.name)).collect();
    let rows: Vec<Value> = open.iter().take(MOST).map(|o| json!({ "channel": o.channel, "name": names.get(&o.channel).map(|n| line(n, 60)), "when": at_text(cx, Some(o.at)), "kind": if o.tip { "tip" } else { "slot" } })).collect();
    done(format!("{} open times. Times are in {}.", open.len(), cx.tz.name()), json!({ "total": open.len(), "time_zone": cx.tz.name(), "times": rows }))
}

pub fn planned(cx: &Cx, args: &Value) -> Rpc {
    let found = share::dates(cx, args)?;
    done(format!("{} posts. Times are in UTC, the screen is in {}.", found["dates"].as_array().map_or(0, Vec::len), cx.tz.name()), found)
}
