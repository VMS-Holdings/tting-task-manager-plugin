//! What an AI can do here: the same articles, blogs and buttons as the screen. Deleting waits for a card the person allows.
use crate::app::{App, source_rows};
use crate::store::{Item, Store, parse_time};
use chrono::Utc;
use serde_json::{Map, Value, json};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

type Rpc = Result<Value, (i64, String)>;

const USER_ERROR: i64 = -32000;

struct Act {
    tool: &'static str,
    name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    /// A person approves it on a card.
    ask: bool,
}

const fn act(
    tool: &'static str,
    name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
) -> Act {
    Act {
        tool,
        name,
        does,
        needs,
        ask: false,
    }
}

const fn asks(mut a: Act) -> Act {
    a.ask = true;
    a
}

const SOURCE: &str = "edit_daily_article_source";
const ITEM: &str = "edit_daily_article_item";

const ACTS: [Act; 9] = [
    act(
        SOURCE,
        "add",
        "Follows a blog, or adds one post, by its address. Shorts are made from its new posts.",
        &["url"],
    ),
    act(
        SOURCE,
        "find",
        "Looks for blogs that match interests. It takes a few minutes: daily_article_sources gives them in `found`.",
        &["interests"],
    ),
    act(
        SOURCE,
        "add_found",
        "Follows blogs from `found`, the ones the user chose.",
        &["ids"],
    ),
    act(
        SOURCE,
        "fetch",
        "Looks for new posts in every blog now and makes shorts of them.",
        &[],
    ),
    asks(act(SOURCE, "remove", "Stops following blogs.", &["ids"])),
    act(
        ITEM,
        "save",
        "Saves the article and the script of the short in the user's vault.",
        &["id"],
    ),
    act(
        ITEM,
        "export",
        "Makes the video of the short and saves it in the vault with the article. It takes a few minutes.",
        &["id"],
    ),
    act(
        ITEM,
        "remake",
        "Writes the article and the short again.",
        &["id"],
    ),
    asks(act(
        ITEM,
        "delete",
        "Deletes articles with their shorts.",
        &["ids"],
    )),
];

const TOOLS: [(&str, &str); 2] = [
    (SOURCE, "Changes the blogs the user follows."),
    (
        ITEM,
        "Saves, makes again or deletes an article and its short.",
    ),
];

fn prop(key: &str) -> Value {
    let text = |about: &str| json!({ "type": "string", "minLength": 1, "description": about });
    match key {
        "url" => text("Address of a blog or of one post, from http:// or https://"),
        "interests" => {
            text("What the user wants to read about, in a few words or sentences of the user")
        }
        "id" => text("Item id from daily_article_recent"),
        _ => {
            json!({ "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": 50, "description": "Ids from daily_article_sources or daily_article_recent" })
        }
    }
}

fn reads() -> Vec<Value> {
    let read = |name: &str, about: &str, props: Value, need: &[&str]| {
        json!({ "name": name, "description": about, "annotations": { "readOnlyHint": true },
            "inputSchema": { "type": "object", "properties": props, "required": need, "additionalProperties": false } })
    };
    vec![
        read(
            "daily_article_recent",
            "Recent articles made by the tting-task-manager daily article plugin from the user's blogs: id, title, three-line summary, source URL, whether it is saved.",
            json!({
                "days": { "type": "integer", "minimum": 1, "maximum": 365, "description": "Look back this many days (default 7)" },
                "limit": { "type": "integer", "minimum": 1, "maximum": 100, "description": "At most this many articles (default 20)" },
                "status": { "type": "string", "enum": ["ready", "making", "failed"], "description": "Default ready" }
            }),
            &[],
        ),
        read(
            "daily_article_read",
            "The full rewritten article (Markdown) of one daily article item, with the script of its short and where it was saved.",
            json!({ "id": { "type": "string", "description": "Item id from daily_article_recent" } }),
            &["id"],
        ),
        read(
            "daily_article_sources",
            "The blogs the user follows, with the newest post and what went wrong. `found`: blogs the last search came back with, not followed yet. `doing`: what the plugin is working on now.",
            json!({}),
            &[],
        ),
    ]
}

/// `outside`: for an assistant that runs without the app, where nothing can be made and no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let mut all = reads();
    for (tool, about) in TOOLS.iter().filter(|_| !outside) {
        let acts: Vec<&Act> = ACTS.iter().filter(|a| a.tool == *tool).collect();
        let mut props = Map::new();
        let names: Vec<&str> = acts.iter().map(|a| a.name).collect();
        props.insert("action".into(), json!({ "type": "string", "enum": names }));
        for k in acts.iter().flat_map(|a| a.needs) {
            props.insert(k.to_string(), prop(k));
        }
        let lines: Vec<String> = acts
            .iter()
            .map(|a| {
                let needs = a
                    .needs
                    .first()
                    .map_or(String::new(), |k| format!(" Needs `{k}`."));
                let card = if a.ask {
                    " The user approves it on a card."
                } else {
                    ""
                };
                format!("- `{}`: {}{needs}{card}", a.name, a.does)
            })
            .collect();
        let ask: Vec<&str> = acts.iter().filter(|a| a.ask).map(|a| a.name).collect();
        all.push(json!({
            "name": tool, "description": format!("{about}\n{}", lines.join("\n")), "ask": ask,
            "annotations": { "readOnlyHint": false, "destructiveHint": true },
            "inputSchema": { "type": "object", "properties": props, "required": ["action"], "additionalProperties": false },
        }));
    }
    all
}

fn tell(text: impl Into<String>) -> (i64, String) {
    (USER_ERROR, text.into())
}

fn answer(said: impl Into<String>, data: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": data }))
}

/// `None` when the tool is not one that reads. `doing` is what the plugin works on now; nothing is known about it outside the app.
pub fn read(store: &Store, doing: Value, name: &str, args: &Value) -> Option<Rpc> {
    let r = match name {
        "daily_article_recent" => {
            let days = args["days"].as_i64().unwrap_or(7).clamp(1, 365);
            let limit = args["limit"].as_u64().unwrap_or(20).clamp(1, 100) as usize;
            let since = Utc::now() - chrono::Duration::days(days);
            let wanted = |i: &Item| match args["status"].as_str() {
                Some("making") => i.status == "queued" || i.status == "working",
                Some("failed") => i.status == "failed",
                _ => i.status == "ready",
            };
            let items: Vec<Value> = store
                .items()
                .into_iter()
                .filter(|i| wanted(i) && parse_time(&i.fetched_at).is_some_and(|t| t >= since))
                .take(limit)
                .map(|i| json!({ "id": i.id, "title": i.display_title(), "summary": i.summary, "url": i.url, "site": i.site, "lang": i.lang, "published_at": i.published_at, "saved": i.saved_at.is_some(), "error": i.error }))
                .collect();
            let lines: Vec<String> = items
                .iter()
                .map(|i| {
                    format!(
                        "- {} ({}) [{}]",
                        i["title"].as_str().unwrap_or_default(),
                        i["url"].as_str().unwrap_or_default(),
                        i["id"].as_str().unwrap_or_default()
                    )
                })
                .collect();
            answer(
                format!("{} articles\n{}", items.len(), lines.join("\n")),
                json!({ "items": items }),
            )
        }
        "daily_article_read" => match args["id"].as_str().and_then(|id| store.item(id)) {
            Some(i) => {
                let script: Vec<&str> = i.scenes.iter().map(|s| s.narration.as_str()).collect();
                answer(
                    format!("# {}\n\n{}", i.display_title(), i.article),
                    json!({ "id": i.id, "title": i.display_title(), "url": i.url, "status": i.status, "error": i.error, "script": script, "saved_path": i.saved_path, "video_path": i.video_path }),
                )
            }
            None => Err(tell("No article with that id.")),
        },
        "daily_article_sources" => {
            let sources = source_rows(store);
            let found = store.research();
            let said = format!(
                "{} blogs, {} found and not followed",
                sources.len(),
                found.as_ref().map_or(0, |f| f.candidates.len())
            );
            answer(
                said,
                json!({ "sources": sources, "interests": store.interests(), "found": found, "doing": doing }),
            )
        }
        _ => return None,
    };
    Some(r)
}

fn find(name: &str, args: &Value) -> Result<&'static Act, (i64, String)> {
    let acts: Vec<&Act> = ACTS.iter().filter(|a| a.tool == name).collect();
    if acts.is_empty() {
        return Err(tell(format!("unknown tool: {name}")));
    }
    let said = args["action"].as_str().unwrap_or_default();
    let act = acts.iter().find(|a| a.name == said).ok_or_else(|| {
        let names: Vec<&str> = acts.iter().map(|a| a.name).collect();
        tell(format!("`action` must be one of: {}", names.join(", ")))
    })?;
    let empty = |v: &Value| {
        v.is_null()
            || v.as_str().is_some_and(|s| s.trim().is_empty())
            || v.as_array().is_some_and(Vec::is_empty)
    };
    if let Some(k) = act.needs.iter().find(|k| empty(&args[**k])) {
        return Err(tell(format!("`{said}` needs `{k}`")));
    }
    let extra = args
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, _)| k.as_str())
        .find(|k| *k != "action" && !act.needs.contains(k));
    match extra {
        Some(k) => Err(tell(format!("`{said}` does not take `{k}`"))),
        None => Ok(act),
    }
}

fn ids(args: &Value) -> Vec<&str> {
    let mut all: Vec<&str> = args["ids"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    all.dedup();
    all
}

/// A card before it is put in words: keys of the locale files, and the titles it is about.
#[derive(Hash)]
struct Card {
    title: &'static str,
    label: &'static str,
    lines: Vec<String>,
    note: Option<&'static str>,
}

impl Card {
    fn stamp(&self) -> Value {
        let mut h = DefaultHasher::new();
        self.hash(&mut h);
        json!(format!("{:x}", h.finish()))
    }
}

fn card_of(app: &App, act: &Act, args: &Value) -> Result<Card, (i64, String)> {
    let store = app.store();
    if act.tool == SOURCE {
        let sources = store.sources();
        let lines = ids(args)
            .iter()
            .map(|id| {
                let s = sources.iter().find(|s| s.id == *id);
                s.map(|s| format!("{} · {}", s.title, s.url))
                    .ok_or_else(|| tell(format!("No blog with the id {id}.")))
            })
            .collect::<Result<_, _>>()?;
        return Ok(Card {
            title: "card.remove",
            label: "ui.sources",
            lines,
            note: Some("card.remove_note"),
        });
    }
    let items = ids(args)
        .iter()
        .map(|id| {
            app.free(id)?;
            store
                .item(id)
                .ok_or_else(|| tell(format!("No article with the id {id}.")))
        })
        .collect::<Result<Vec<Item>, _>>()?;
    Ok(Card {
        title: "card.delete",
        label: "ui.shorts",
        lines: items
            .iter()
            .map(|i| format!("{} · {}", i.display_title(), i.site))
            .collect(),
        note: items
            .iter()
            .any(|i| i.saved_at.is_some())
            .then_some("card.delete_note"),
    })
}

/// Errors of the screen are keys of the locale files.
fn words(app: &App, (code, text): (i64, String)) -> (i64, String) {
    let known = text.starts_with("error.") && !text.contains(' ');
    let said = if known {
        app.message("en", &text)
    } else {
        text
    };
    (code, said)
}

/// What the person reads before allowing a call.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    let make = || {
        let card = card_of(app, find(name, args)?, args)?;
        let mut rows =
            vec![json!({ "label": app.message(lang, card.label), "value": card.lines.join("\n") })];
        if let Some(note) = card.note {
            rows.push(json!({ "label": app.message(lang, "card.note"), "value": app.message(lang, note) }));
        }
        Ok(json!({ "title": app.message(lang, card.title), "rows": rows, "stamp": card.stamp() }))
    };
    make().map_err(|e| words(app, e))
}

fn run(app: &Arc<App>, act: &Act, args: &Value) -> Rpc {
    let id = args["id"].as_str().unwrap_or_default();
    let one = json!({ "id": id });
    let started = |r: Value, said: &str| {
        let said = if r["started"] == true {
            said
        } else {
            "Not started: the plugin is still busy with something else. daily_article_sources says with what, in `doing`."
        };
        answer(said, r)
    };
    match (act.tool, act.name) {
        (SOURCE, "add") => {
            let s = app.call("add_source", &json!({ "url": args["url"] }))?;
            answer(
                format!(
                    "Follows {}. Shorts of its new posts come in a few minutes.",
                    s["title"].as_str().unwrap_or_default()
                ),
                s,
            )
        }
        (SOURCE, "find") => started(
            app.call("find_sources", &json!({ "interests": args["interests"] }))?,
            "Searching. Call daily_article_sources in a few minutes and show the user what is in `found`.",
        ),
        (SOURCE, "add_found") => {
            let r = app.call("add_sources", &json!({ "ids": args["ids"] }))?;
            answer(format!("Follows {} more blogs.", r["added"]), r)
        }
        (SOURCE, "fetch") => started(
            app.call("fetch_now", &json!({}))?,
            "Looking for new posts. The shorts come in a few minutes.",
        ),
        (SOURCE, _) => {
            for id in ids(args) {
                app.call("remove_source", &json!({ "id": id }))?;
            }
            answer(
                format!("Stopped following {}.", ids(args).len()),
                json!({ "removed": ids(args) }),
            )
        }
        (_, "save") => {
            let r = app.call("save", &one)?;
            answer(
                format!("Saved at {}", r["path"].as_str().unwrap_or_default()),
                r,
            )
        }
        (_, "export") => started(
            app.call("export", &one)?,
            "The article is saved. The video is being made and is put next to it.",
        ),
        (_, "remake") => started(app.call("regenerate", &one)?, "Writing it again."),
        _ => {
            for id in ids(args) {
                app.call("delete", &json!({ "id": id }))?;
            }
            answer(
                format!("Deleted {}.", ids(args).len()),
                json!({ "deleted": ids(args) }),
            )
        }
    }
}

pub fn call(app: &Arc<App>, name: &str, args: &Value, stamp: Option<&Value>) -> Rpc {
    if let Some(r) = read(&app.store(), app.doing(), name, args) {
        return r;
    }
    let make = || {
        let act = find(name, args)?;
        if act.ask {
            let now = card_of(app, act, args)?.stamp();
            match stamp {
                Some(s) if *s == now => {}
                Some(_) => {
                    return Err(tell(
                        "What this would do changed after the user approved it, so nothing was done. Call it again to show a new card.",
                    ));
                }
                None => {
                    return Err(tell(
                        "This needs the user's approval on a card in the app. Nothing was done.",
                    ));
                }
            }
        }
        run(app, act, args)
    };
    make().map_err(|e| words(app, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::METHODS;
    use crate::store::{Source, now, url_id};
    use std::path::Path;

    /// Every button of the screen, and the tool and action that does it.
    const COVERED: &[(&str, &str)] = &[
        ("overview", "daily_article_sources"),
        ("find_sources", "edit_daily_article_source find"),
        ("add_sources", "edit_daily_article_source add_found"),
        ("add_source", "edit_daily_article_source add"),
        ("remove_source", "edit_daily_article_source remove"),
        ("fetch_now", "edit_daily_article_source fetch"),
        ("item", "daily_article_read"),
        ("save", "edit_daily_article_item save"),
        ("export", "edit_daily_article_item export"),
        ("regenerate", "edit_daily_article_item remake"),
        ("delete", "edit_daily_article_item delete"),
    ];
    /// What stays with the person, and why.
    const LEFT_OUT: &[(&str, &str)] =
        &[("close_research", "puts away a list on the screen, no more")];

    fn app(name: &str) -> Arc<App> {
        let data = std::env::temp_dir().join(format!("da-tools-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let app = App::test(Path::new(env!("CARGO_MANIFEST_DIR")), &data);
        let store = app.store();
        let source = Source {
            id: url_id("https://a.dev"),
            url: "https://a.dev".into(),
            kind: "blog".into(),
            feed_url: None,
            title: "A blog".into(),
            added_at: now(),
            checked_at: None,
            error: None,
            latest_at: None,
        };
        store.save_sources(&[source]).unwrap();
        for (url, title, saved) in [
            ("https://a.dev/1", "One", true),
            ("https://a.dev/2", "Two", false),
        ] {
            let item = Item {
                id: url_id(url),
                url: url.into(),
                site: "a.dev".into(),
                title: title.into(),
                article: "Body".into(),
                status: "ready".into(),
                fetched_at: now(),
                saved_at: saved.then(now),
                ..Default::default()
            };
            store.save_item(&item).unwrap();
        }
        app
    }

    #[test]
    fn every_button_has_a_tool_or_a_reason() {
        let mut named: Vec<&str> = COVERED.iter().chain(LEFT_OUT).map(|x| x.0).collect();
        let mut all = METHODS.to_vec();
        named.sort_unstable();
        all.sort_unstable();
        assert_eq!(named, all);
        let tools = list(false);
        for (method, by) in COVERED {
            let (tool, act) = by.split_once(' ').unwrap_or((by, ""));
            let t = tools.iter().find(|t| t["name"] == tool).expect(method);
            let acts = &t["inputSchema"]["properties"]["action"]["enum"];
            assert!(
                act.is_empty() || acts.as_array().unwrap().contains(&json!(act)),
                "{method}"
            );
        }
        assert!(
            list(true)
                .iter()
                .all(|t| t["annotations"]["readOnlyHint"] == true)
        );
    }

    #[test]
    fn deleting_waits_for_the_card() {
        let app = app("card");
        let (one, two) = (url_id("https://a.dev/1"), url_id("https://a.dev/2"));
        let args = json!({ "action": "delete", "ids": [one, two] });
        let shown = card(&app, ITEM, &args, "ko").unwrap();
        assert_eq!(shown["title"], "숏폼을 지울까요?");
        assert_eq!(shown["rows"][0]["value"], "One · a.dev\nTwo · a.dev");
        assert!(
            shown["rows"][1]["value"]
                .as_str()
                .unwrap()
                .contains("vault")
        );
        assert!(call(&app, ITEM, &args, None).is_err());
        let stamp = card(&app, ITEM, &args, "en").unwrap()["stamp"].clone();
        assert_eq!(stamp, shown["stamp"]);

        let mut item = app.store().item(&two).unwrap();
        item.title = "Two, again".into();
        app.store().save_item(&item).unwrap();
        let e = call(&app, ITEM, &args, Some(&stamp)).unwrap_err();
        assert!(e.1.contains("changed after"), "{}", e.1);
        assert_eq!(app.store().items().len(), 2);

        let stamp = card(&app, ITEM, &args, "ko").unwrap()["stamp"].clone();
        call(&app, ITEM, &args, Some(&stamp)).unwrap();
        assert!(app.store().items().is_empty());
        assert!(card(&app, ITEM, &args, "ko").is_err());
    }

    #[test]
    fn blogs_are_read_and_removed() {
        let app = app("blogs");
        let r = call(&app, "daily_article_sources", &json!({}), None).unwrap();
        let id = r["result"]["sources"][0]["id"].clone();
        assert_eq!(r["result"]["doing"], Value::Null);
        let args = json!({ "action": "remove", "ids": [id] });
        let shown = card(&app, SOURCE, &args, "ko").unwrap();
        assert_eq!(shown["rows"][0]["value"], "A blog · https://a.dev");
        call(&app, SOURCE, &args, Some(&shown["stamp"])).unwrap();
        assert!(app.store().sources().is_empty());
        assert_eq!(app.store().items().len(), 2);
    }

    #[test]
    fn wrong_calls_say_what_is_wrong() {
        let app = app("wrong");
        let said = |tool: &str, args: Value| call(&app, tool, &args, None).unwrap_err().1;
        assert_eq!(said(ITEM, json!({ "action": "save" })), "`save` needs `id`");
        assert_eq!(
            said(SOURCE, json!({ "action": "fetch", "url": "x" })),
            "`fetch` does not take `url`"
        );
        assert!(said(SOURCE, json!({ "action": "follow" })).contains("add, find, add_found"));
        assert_eq!(
            said(SOURCE, json!({ "action": "add", "url": "ftp://x" })),
            app.message("en", "error.invalid_url")
        );
        assert_eq!(
            said(ITEM, json!({ "action": "remake", "id": "0" })),
            app.message("en", "error.not_found")
        );
        assert_eq!(said("nothing", json!({})), "unknown tool: nothing");
    }
}
