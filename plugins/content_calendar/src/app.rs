//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::host::Host;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock, user};
use crate::files::Upload;
use crate::model::Cx;
use crate::net::Reach;
use crate::text::Texts;
use crate::{ask, channels, db, feeds, files, ideas, import, notices, posts, sample, shelf, tools, undo, view, when};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Default, Clone)]
pub struct Env {
    pub db: PathBuf,
    /// The plugin's data folder.
    pub data: PathBuf,
    pub lang: String,
    pub config: Value,
    pub texts: Texts,
}

pub struct App {
    pub host: Host,
    env: Mutex<Env>,
    pub uploads: Mutex<HashMap<String, Upload>>,
    pub reach: Reach,
}

pub const METHODS: &[&str] = &[
    "static", "state", "glance", "rev", "slots", "undo", "settings.set", "start", "sample.load", "sample.clear",
    "idea.get", "idea.save", "idea.move", "idea.duplicate", "idea.delete", "ideas.add", "stage.save", "stage.move", "stage.delete",
    "post.get", "post.save", "post.schedule", "post.posted", "post.unpost", "post.posted_at", "post.move", "post.next", "post.top", "post.swap", "post.draft",
    "post.duplicate", "post.delete", "post.tags", "post.repeat", "post.repeat_stop", "posts.older", "posts.range", "note.save", "note.delete",
    "tag.save", "tag.delete", "hashtags.save", "hashtags.delete", "template.save", "template.delete", "view.save", "view.delete",
    "channel.save", "channel.order", "channel.pause", "channel.shuffle", "channel.fit", "channel.lost", "channel.delete", "channel.empty", "times.tips",
    "file.begin", "file.piece", "file.end", "file.take", "file.read", "file.thumb", "file.thumbs", "file.replace", "file.save",
    "feeds", "feed.items", "feed.add", "feed.opml", "feed.refresh", "feed.delete", "feed.group", "feed.group_delete",
    "ai.ideas", "ai.split", "ai.write", "ai.adapt", "ai.fill", "ai.tags", "plan.apply", "tags.apply", "import.read", "import.apply", "import.example"
];

impl App {
    pub fn new(host: Host) -> Arc<Self> {
        Arc::new(App { host, env: Mutex::default(), uploads: Mutex::default(), reach: Reach::default() })
    }

    /// For the MCP server: the same data, no app to ask. The app's language and settings were kept when it last ran.
    pub fn alone(data: PathBuf, dir: &Path) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let path = db::db_path(&data, None);
        let kept = |key: &str| db::open(&path).ok().and_then(|c| db::setting(&c, key).ok()).unwrap_or(Value::Null);
        let lang = kept("lang").as_str().map(String::from).or_else(|| crate::app_env("LANG")).unwrap_or_else(|| "en".into());
        let config = kept("config");
        *lock(&app.env) = Env { db: path, data, lang, config, texts: Texts::load(dir) };
        app
    }

    #[cfg(test)]
    pub fn test(lang: &str) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let data = std::env::temp_dir().join(format!("content_calendar-{}", crate::model::key()));
        *lock(&app.env) = Env { db: data.join("test.sqlite"), data, lang: lang.into(), config: json!({}), texts: Texts::load(Path::new(env!("CARGO_MANIFEST_DIR"))) };
        app
    }

    pub fn env(&self) -> Env {
        lock(&self.env).clone()
    }

    pub fn db(&self) -> Out<Connection> {
        let env = self.env();
        let mut c = db::open(&env.db)?;
        if db::setting(&c, "tz")?.is_null() {
            let tx = c.transaction()?;
            if db::setting(&tx, "tz")?.is_null() {
                first_use(&tx, env)?;
            }
            tx.commit()?;
        }
        Ok(c)
    }

    pub fn read<T>(&self, work: impl FnOnce(&Cx) -> Out<T>) -> Out<T> {
        let mut c = self.db()?;
        // One view of the data for all the questions of a call.
        let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Deferred)?;
        work(&Cx::new(&tx, self.env())?)
    }

    /// A change the screens need not follow.
    pub fn quiet<T>(&self, work: impl FnOnce(&Cx) -> Out<T>) -> Out<T> {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let out = work(&Cx::new(&tx, self.env())?)?;
        tx.commit()?;
        Ok(out)
    }

    /// One change in one transaction. The count of changes goes up only when something changed.
    pub fn write<T>(&self, work: impl FnOnce(&Cx) -> Out<T>) -> Out<T> {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let before = tx.total_changes();
        let out = work(&Cx::new(&tx, self.env())?)?;
        if tx.total_changes() != before {
            db::bump(&tx)?;
        }
        tx.commit()?;
        Ok(out)
    }

    pub fn model(&self) -> String {
        lock(&self.env).config["model"].as_str().unwrap_or("auto").to_string()
    }

    fn keep(&self) {
        let e = self.env();
        if let Ok(c) = self.db() {
            let _ = db::put_setting(&c, "lang", &json!(e.lang));
            let _ = db::put_setting(&c, "config", &e.config);
        }
    }

    fn activate(&self, h: &Value) -> Rpc {
        {
            let mut e = lock(&self.env);
            let data = PathBuf::from(h["data_dir"].as_str().ok_or(Fault(-32602, "host.data_dir is required".into()))?);
            e.db = db::db_path(&data, h["db_path"].as_str());
            e.data = data;
            e.lang = h["lang"].as_str().unwrap_or("en").into();
            e.config = h["config"].clone();
            e.texts = Texts::load(&h["dir"].as_str().map_or_else(crate::plugin_dir, PathBuf::from));
        }
        self.keep();
        let methods = [METHODS, &tools::GIVES[..]].concat();
        let mut told = json!({ "methods": methods, "tick": true, "page": false, "events": false, "tools": tools::list(false) });
        if let (Some(told), Value::Object(more)) = (told.as_object_mut(), tools::contract()) {
            told.extend(more);
        }
        Ok(told)
    }

    fn set(&self, args: &Value) -> Rpc {
        let only_look = args.as_object().is_some_and(|a| a.keys().all(|k| k == "look"));
        if only_look {
            db::put_setting(&self.db()?, "look", &args["look"])?;
            return Ok(json!({}));
        }
        self.write(|cx| {
            if let Some(tz) = args["tz"].as_str() {
                when::zone(tz).ok_or_else(|| user("error.zone"))?;
            }
            for key in ["tz", "week_start", "show_slots", "look", "who", "started"] {
                if !args[key].is_null() {
                    db::put_setting(cx, key, &args[key])?;
                }
            }
            Ok(json!({}))
        })
    }

    pub fn call(&self, name: &str, args: &Value) -> Rpc {
        if tools::GIVES.contains(&name) {
            return tools::call(self, name, args, None, false);
        }
        let id = args["id"].as_i64().unwrap_or(0);
        if !METHODS.contains(&name) {
            return Err(Fault(NOT_FOUND, format!("method not found: {name}")));
        }
        match name {
            "static" => Ok(view::fixed()),
            "state" => self.read(view::state),
            "glance" => self.read(view::glance),
            "rev" => self.read(|cx| Ok(json!({ "rev": db::rev(cx)?, "today": cx.today() }))),
            "slots" => self.read(|cx| view::slots(cx, args)),
            "undo" => self.write(|cx| undo::undo(cx, args["token"].as_str().unwrap_or_default())),
            "settings.set" => self.set(args),
            "start" => self.write(|cx| channels::start(cx, args)),
            "sample.load" => self.write(sample::load),
            "sample.clear" => self.write(sample::clear),
            "idea.get" => self.read(|cx| view::idea(cx, id)),
            "post.get" => self.read(|cx| view::whole(cx, id)),
            "posts.older" => self.read(|cx| view::older(cx, args)),
            "posts.range" => self.read(|cx| view::range(cx, args)),
            "channel.lost" => self.read(|cx| Ok(json!({ "posts": channels::split(cx, id, "")?.0.len() }))),
            "channel.save" if args["dry"] == true => self.preview(|cx| channels::call(cx, name, args)),
            "times.tips" => channels::tips(args),
            "plan.apply" => self.write(|cx| ask::plan_apply(cx, args)),
            "tags.apply" => self.write(|cx| ask::tags_apply(cx, args)),
            "import.read" => import::read(self, args),
            "import.apply" => import::apply(self, args),
            "import.example" => import::example(self),
            _ => match name.split('.').next().unwrap_or_default() {
                "idea" | "ideas" | "stage" => self.write(|cx| ideas::call(cx, name, args)),
                "post" | "note" => self.write(|cx| posts::call(cx, name, args)),
                "tag" | "hashtags" | "template" | "view" => self.write(|cx| shelf::call(cx, name, args)),
                "feeds" | "feed" => feeds::call(self, name, args),
                "ai" => ask::call(self, name, args),
                "channel" => self.write(|cx| channels::call(cx, name, args)),
                _ => files::call(self, name, args),
            },
        }
    }

    /// What a change would do, without doing it.
    pub fn preview<T>(&self, work: impl FnOnce(&Cx) -> Out<T>) -> Out<T> {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        work(&Cx::new(&tx, self.env())?)
    }

    pub fn handle(&self, method: &str, p: &Value) -> Rpc {
        match method {
            "activate" => self.activate(&p["host"]),
            "call" => self.call(p["method"].as_str().unwrap_or_default(), &p["args"]),
            "tool" => tools::call(self, p["name"].as_str().unwrap_or_default(), &p["args"], p.get("stamp"), false),
            "tool_card" => tools::card(self, p["name"].as_str().unwrap_or_default(), &p["args"], p["lang"].as_str().unwrap_or("en")),
            "config_changed" => {
                lock(&self.env).config = p["config"].clone();
                self.keep();
                Ok(Value::Null)
            }
            "lang_changed" => {
                lock(&self.env).lang = p["lang"].as_str().unwrap_or("en").into();
                self.keep();
                Ok(Value::Null)
            }
            "tick" => notices::tick(self).map(|()| Value::Null),
            "page" => Ok(Value::Null),
            _ => Err(Fault(NOT_FOUND, format!("method not found: {method}"))),
        }
    }
}

/// The zone of the computer, the first day of the week where the language is spoken, and the first stages.
fn first_use(c: &Connection, env: Env) -> Out<()> {
    let tz = iana_time_zone::get_timezone().ok().filter(|z| when::zone(z).is_some()).unwrap_or_else(|| "UTC".into());
    db::put_setting(c, "tz", &json!(tz))?;
    db::put_setting(c, "week_start", &json!(i64::from(["es", "fr", "zh-Hans"].contains(&env.lang.as_str()))))?;
    let cx = Cx::new(c, env)?;
    ideas::first_stages(&cx)?;
    c.execute("INSERT INTO feed_groups (name, pos) VALUES (?1, 0)", [cx.t("feeds.mine")])?;
    Ok(())
}

fn response(id: Value, result: Rpc) -> Value {
    match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(Fault(code, message)) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }),
    }
}

/// Each request runs on its own thread, so a slow answer of the model does not hold up the screen.
pub fn serve() {
    let app = App::new(Host::new(true));
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let Some(method) = msg["method"].as_str().map(str::to_string) else {
            app.host.deliver(msg);
            continue;
        };
        if method == "dispose" {
            if let Some(id) = msg.get("id") {
                app.host.send(&response(id.clone(), Ok(Value::Null)));
            }
            break;
        }
        let app = app.clone();
        thread::spawn(move || {
            let run = std::panic::AssertUnwindSafe(|| app.handle(&method, &msg["params"]));
            let result = std::panic::catch_unwind(run).unwrap_or_else(|_| Err(Fault(USER_ERROR, "error.failed".into())));
            if let Some(id) = msg.get("id") {
                app.host.send(&response(id.clone(), result));
            }
        });
    }
}
