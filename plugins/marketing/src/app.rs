//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::ai::{self, Source};
use crate::board::Book;
use crate::host::Host;
use crate::net::{Http, Real};
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock, s, user};
use crate::store::{self, Account, Bad, Idea, PARTS, Reel, Ref};
use crate::text::Texts;
use crate::{db, insta, sample, tools};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Default, Clone)]
pub struct Env {
    pub db: PathBuf,
    pub data: PathBuf,
    pub lang: String,
    pub config: Value,
    pub texts: Texts,
    /// Another moment in place of now, for pictures and tests.
    pub now: Option<i64>,
}

pub struct App {
    pub host: Host,
    pub http: Box<dyn Http>,
    env: Mutex<Env>,
    /// What the model is asked at the moment, so a screen opened again shows it too.
    busy: Mutex<BTreeSet<String>>,
    pub syncing: AtomicBool,
    /// Held while the token and what is known of it change together.
    pub token: Mutex<()>,
    pub looping: AtomicBool,
}

pub const METHODS: [&str; 23] = [
    "state", "rev", "clock.set", "aim.set", "formats.set", "account.set", "insta.connect", "insta.disconnect", "insta.sync", "ref.read", "ref.save", "ref.delete", "ideas.draft", "idea.save",
    "idea.keep", "idea.delete", "idea.link", "version.suggest", "reel.save", "reel.delete", "reel.why", "sample.load", "sample.clear",
];

pub type Saved = Result<i64, Vec<Bad>>;

pub fn told(bad: &[Bad]) -> Value {
    json!(bad.iter().map(|b| json!({ "field": b.0, "key": b.1 })).collect::<Vec<_>>())
}

fn answer(saved: Saved) -> Value {
    match saved {
        Ok(id) => json!({ "id": id }),
        Err(bad) => json!({ "wrong": told(&bad) }),
    }
}

/// Takes a mark away when the work under it ends, however it ends.
struct Busy<'a>(&'a App, String);

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        lock(&self.0.busy).remove(&self.1);
    }
}

impl App {
    pub fn new(host: Host, http: Box<dyn Http>) -> Arc<Self> {
        Arc::new(App { host, http, env: Mutex::default(), busy: Mutex::default(), syncing: AtomicBool::new(false), token: Mutex::default(), looping: AtomicBool::new(false) })
    }

    /// For the MCP server: the same data, no app to ask. The app's language and settings were kept when it last ran.
    pub fn alone(data: PathBuf, dir: &Path) -> Arc<Self> {
        let app = App::new(Host::new(false), Box::new(Real));
        let path = db::db_path(&data, None);
        let kept = |key: &str| db::open(&path).ok().and_then(|c| db::setting(&c, key).ok()).unwrap_or(Value::Null);
        let lang = kept("lang").as_str().map(String::from).or_else(|| crate::app_env("LANG")).unwrap_or_else(|| "en".into());
        let config = kept("config");
        *lock(&app.env) = Env { db: path, data, lang, config, texts: Texts::load(dir), now: None };
        app
    }

    #[cfg(test)]
    pub fn test(lang: &str, now: i64, http: Box<dyn Http>) -> Arc<Self> {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let app = App::new(Host::new(false), http);
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let data = std::env::temp_dir().join(format!("marketing-{}-{}-{n}", chrono::Utc::now().timestamp_millis(), std::process::id()));
        *lock(&app.env) = Env { db: data.join("test.sqlite"), data, lang: lang.into(), config: json!({}), texts: Texts::load(Path::new(env!("CARGO_MANIFEST_DIR"))), now: Some(now) };
        app
    }

    pub fn env(&self) -> Env {
        lock(&self.env).clone()
    }

    pub fn db(&self) -> Out<Connection> {
        let path = lock(&self.env).db.clone();
        Ok(db::open(&path)?)
    }

    pub fn model(&self) -> String {
        lock(&self.env).config["model"].as_str().unwrap_or("auto").to_string()
    }

    pub fn now(&self) -> i64 {
        let set = lock(&self.env).now;
        set.unwrap_or_else(|| chrono::Utc::now().timestamp_millis())
    }

    pub fn book(&self, c: &Connection) -> Out<Book> {
        Book::read(c, self.now())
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
        Ok(json!({ "methods": METHODS, "tick": false, "page": false, "events": false, "tools": tools::list(false), "asks": tools::asking(), "left_out": tools::left_out(), "data": tools::data() }))
    }

    /// One change in one transaction. Nothing is kept when the work fails.
    pub fn write(&self, work: impl FnOnce(&Connection) -> Rpc) -> Rpc {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let out = work(&tx)?;
        db::bump(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    fn begin(&self, what: String) -> Out<Busy<'_>> {
        if !lock(&self.busy).insert(what.clone()) {
            return Err(user("error.busy"));
        }
        Ok(Busy(self, what))
    }

    fn state(&self) -> Rpc {
        let c = self.db()?;
        let link = insta::link(&c)?;
        let mut v = self.book(&c)?.json(insta::ended(&link));
        v["rev"] = json!(db::rev(&c)?);
        v["busy"] = json!(*lock(&self.busy));
        v["insta"] = if link["name"].is_null() { Value::Null } else { json!({ "name": link["name"], "synced_at": link["synced_at"], "error": link["error"], "syncing": self.syncing.load(Ordering::Relaxed) }) };
        Ok(v)
    }

    pub fn save_ref(&self, c: &Connection, id: Option<i64>, item: &Value) -> Out<Saved> {
        let mut r = match id {
            Some(id) => store::refs(c)?.into_iter().find(|r| r.id == id).ok_or_else(|| user("error.gone"))?,
            None => Ref::default(),
        };
        let bad = r.take(item);
        r.sample = false;
        Ok(if bad.is_empty() { Ok(r.put(c, self.now())?) } else { Err(bad) })
    }

    /// `idea`: the idea or version this reel was made from. What the reel does not say comes from it.
    pub fn save_reel(&self, c: &Connection, id: Option<i64>, item: &Value, idea: Option<i64>) -> Out<Saved> {
        let (now, all) = (self.now(), store::reels(c)?);
        let mut r = match id {
            Some(id) => all.iter().find(|r| r.id == id).cloned().ok_or_else(|| user("error.gone"))?,
            None => Reel::default(),
        };
        let mut bad = r.take(item, now);
        let twin = |x: &&Reel| x.id != r.id && store::code(&x.url).is_some_and(|a| store::code(&r.url) == Some(a));
        if !r.url.is_empty() && all.iter().any(|x| twin(&x)) {
            bad.push(Bad("url", "bad.reel_there"));
        }
        let (m, wrong) = r.measured(item, now);
        bad.extend(wrong);
        if m.is_some() && r.media_id.is_some() {
            bad.push(Bad("views", "bad.from_insta"));
        }
        if !bad.is_empty() {
            return Ok(Err(bad));
        }
        r.sample = false;
        r.id = r.put(c, now)?;
        if let Some(m) = m {
            // Numbers changed soon after they were written are a correction, not a later look.
            c.execute("DELETE FROM measures WHERE reel_id = ?1 AND at > ?2", (r.id, now - crate::board::HOUR))?;
            store::add_measure(c, r.id, &m)?;
        }
        if let Some(idea) = idea {
            self.link(c, idea, Some(r.id), None)?;
        }
        Ok(Ok(r.id))
    }

    pub fn save_idea(&self, c: &Connection, id: Option<i64>, item: &Value, from: &Idea) -> Out<Saved> {
        let mut i = match id {
            Some(id) => idea_of(c, id)?,
            None => from.clone(),
        };
        let bad = i.take(item);
        (i.sample, i.suggested) = (false, false);
        Ok(if bad.is_empty() { Ok(i.put(c, self.now())?) } else { Err(bad) })
    }

    pub fn save_version(&self, c: &Connection, reel: i64, part: &str, text: &str) -> Out<Saved> {
        if !PARTS.contains(&part) {
            return Err(user("error.part"));
        }
        let base = store::reels(c)?.into_iter().find(|r| r.id == reel).ok_or_else(|| user("error.gone"))?;
        let from = Idea { version: true, from_id: Some(base.id), changed: Some(part.into()), title: base.name().into(), ..Idea::default() };
        self.save_idea(c, None, &json!({ part: text }), &from)
    }

    pub fn link(&self, c: &Connection, idea: i64, reel: Option<i64>, trial: Option<bool>) -> Out<()> {
        let mut i = idea_of(c, idea)?;
        let Some(reel) = reel else {
            i.reel_id = None;
            i.put(c, self.now())?;
            return Ok(());
        };
        let all = store::reels(c)?;
        let find = |id: i64| all.iter().find(|r| r.id == id).cloned().ok_or_else(|| user("error.gone"));
        let mut r = find(reel)?;
        if i.from_id == Some(r.id) || store::ideas(c)?.iter().any(|x| x.id != i.id && x.reel_id == Some(r.id)) {
            return Err(user("error.linked"));
        }
        let base = if i.version { i.from_id.map(find).transpose()? } else { None };
        let part = |k: &str| match &base {
            Some(b) if i.changed.as_deref() != Some(k) => b.part(k).to_string(),
            _ => i.part(k).to_string(),
        };
        let fill = |into: &mut String, from: String| {
            if into.is_empty() {
                *into = from;
            }
        };
        fill(&mut r.hook, part("hook"));
        fill(&mut r.place, part("place"));
        fill(&mut r.flow, part("flow"));
        fill(&mut r.format, part("format"));
        fill(&mut r.title, i.title.clone());
        if let Some(b) = &base {
            fill(&mut r.topic, b.topic.clone());
        }
        if let Some(t) = trial {
            r.trial = t;
        }
        r.put(c, self.now())?;
        (i.reel_id, i.suggested, i.sample) = (Some(r.id), false, false);
        i.put(c, self.now())?;
        Ok(())
    }

    /// A reel of Instagram that was removed here must not come back with the next reading.
    pub fn delete_reels(&self, c: &Connection, ids: &[i64]) -> Out<usize> {
        let mut gone = db::setting(c, "gone")?.as_array().cloned().unwrap_or_default();
        gone.extend(store::reels(c)?.iter().filter(|r| ids.contains(&r.id)).filter_map(|r| r.media_id.as_ref()).map(|id| json!(id)));
        db::put_setting(c, "gone", &json!(gone))?;
        store::delete(c, "reels", ids)
    }

    pub fn set_aim(&self, c: &Connection, aim: &str) -> Out<()> {
        db::put_setting(c, "aim", &json!(store::line(aim, 120)))?;
        Ok(db::put_setting(c, "sample_aim", &json!(false))?)
    }

    /// Only what is given changes. Null: it is not known.
    pub fn set_account(&self, c: &Connection, args: &Value) -> Out<Result<(), Vec<Bad>>> {
        if !insta::link(c)?["name"].is_null() {
            return Err(user("error.from_insta"));
        }
        let was = store::account(c)?;
        let Ok(followers) = args.get("followers").map_or(Ok(was.followers), store::count) else { return Ok(Err(vec![Bad("followers", "bad.number")])) };
        store::put_account(c, &Account { professional: args.get("professional").map_or(was.professional, Value::as_bool), followers })?;
        Ok(Ok(()))
    }

    /// Ideas from a video of someone else (`ref_id`) or from an own reel (`reel_id`). They wait as suggestions.
    pub fn draft(&self, args: &Value) -> Rpc {
        let (theirs, own) = (args["ref_id"].as_i64(), args["reel_id"].as_i64());
        let _busy = self.begin(format!("ideas:{}:{}", if theirs.is_some() { "ref" } else { "reel" }, theirs.or(own).unwrap_or(0)))?;
        let book = self.book(&self.db()?)?;
        let from = match (theirs, own) {
            (Some(id), _) => book.refs.iter().find(|r| r.id == id).map(Source::Theirs),
            (_, Some(id)) => book.reel(id).map(Source::Own),
            _ => None,
        };
        let made = ai::draft(self, &book, from.ok_or_else(|| user("error.gone"))?)?;
        self.write(|c| {
            c.execute("DELETE FROM ideas WHERE state = 'suggested' AND ref_id IS ?1 AND from_id IS ?2", (theirs, if theirs.is_some() { None } else { own }))?;
            // The newest is shown first, so they go in from the last.
            let ids = made.iter().rev().map(|i| i.put(c, self.now())).collect::<Out<Vec<i64>>>()?;
            Ok(json!({ "ids": ids.into_iter().rev().collect::<Vec<_>>() }))
        })
    }

    fn suggest(&self, args: &Value) -> Rpc {
        let part = s(args, "part");
        if !PARTS.contains(&part.as_str()) {
            return Err(user("error.part"));
        }
        let book = self.book(&self.db()?)?;
        let reel = args["reel_id"].as_i64().and_then(|id| book.reel(id)).ok_or_else(|| user("error.gone"))?;
        Ok(json!({ "options": ai::versions(self, &book, reel, &part)? }))
    }

    /// Fills in what the person left blank, and the reason when it is not their own.
    pub fn explain(&self, id: i64) -> Rpc {
        let _busy = self.begin(format!("why:{id}"))?;
        let book = self.book(&self.db()?)?;
        let [hook, topic, format, why] = ai::why(self, &book, book.reel(id).ok_or_else(|| user("error.gone"))?)?;
        self.write(|c| {
            let mut r = store::reels(c)?.into_iter().find(|r| r.id == id).ok_or_else(|| user("error.gone"))?;
            for (into, from) in [(&mut r.hook, hook), (&mut r.topic, topic), (&mut r.format, format)] {
                if into.is_empty() {
                    *into = from;
                }
            }
            if r.why_by != "person" || r.why.is_empty() {
                (r.why, r.why_by) = (why, "model".into());
            }
            r.put(c, self.now())?;
            Ok(Value::Null)
        })
    }

    pub fn call(&self, name: &str, args: &Value) -> Rpc {
        let id = || args["id"].as_i64();
        match name {
            "state" => self.state(),
            "rev" => Ok(json!({ "rev": db::rev(&self.db()?)?, "busy": !lock(&self.busy).is_empty() || self.syncing.load(Ordering::Relaxed) })),
            "clock.set" => {
                lock(&self.env).now = args["now"].as_i64();
                Ok(Value::Null)
            }
            "aim.set" => self.write(|c| self.set_aim(c, &s(args, "aim")).map(|_| Value::Null)),
            "formats.set" => self.write(|c| Ok(json!({ "formats": change_formats(c, args["add"].as_str(), args["remove"].as_str())? }))),
            "account.set" => self.write(|c| Ok(self.set_account(c, args)?.map_or_else(|bad| json!({ "wrong": told(&bad) }), |_| json!({})))),
            "insta.disconnect" => insta::disconnect(self),
            "insta.sync" => insta::sync(self),
            "ref.read" => ai::read_ref(self, args["text"].as_str().unwrap_or_default()),
            "ref.save" => self.write(|c| Ok(answer(self.save_ref(c, id(), &args["item"])?))),
            "ref.delete" => self.write(|c| Ok(json!({ "n": store::delete(c, "refs", &ids(args))? }))),
            "ideas.draft" => self.draft(args),
            "idea.save" => self.write(|c| {
                let from = Idea { ref_id: args["ref_id"].as_i64(), from_id: args["reel_id"].as_i64(), ..Idea::default() };
                let credit = store::refs(c)?.into_iter().find(|r| Some(r.id) == from.ref_id).map(|r| r.creator).unwrap_or_default();
                Ok(answer(match (id(), args["part"].as_str(), from.from_id) {
                    (None, Some(part), Some(reel)) => self.save_version(c, reel, part, &s(args, "text"))?,
                    (id, ..) => self.save_idea(c, id, &args["item"], &Idea { credit, ..from })?,
                }))
            }),
            "idea.keep" => self.write(|c| {
                keep_ideas(c, &ids(args), self.now())?;
                Ok(Value::Null)
            }),
            "idea.delete" => self.write(|c| Ok(json!({ "n": store::delete(c, "ideas", &ids(args))? }))),
            "idea.link" => self.write(|c| self.link(c, id().unwrap_or(0), args["reel_id"].as_i64(), args["trial"].as_bool()).map(|_| Value::Null)),
            "version.suggest" => self.suggest(args),
            "reel.save" => self.write(|c| Ok(answer(self.save_reel(c, id(), &args["item"], args["idea_id"].as_i64())?))),
            "reel.delete" => self.write(|c| Ok(json!({ "n": self.delete_reels(c, &ids(args))? }))),
            "reel.why" => self.explain(id().unwrap_or(0)),
            "sample.load" => self.write(|c| sample::load(c, self).map(|_| Value::Null)),
            "sample.clear" => self.write(|c| Ok(json!({ "n": sample::clear(c, self)? }))),
            _ => Err(Fault(NOT_FOUND, format!("method not found: {name}"))),
        }
    }

    pub fn handle(self: &Arc<Self>, method: &str, p: &Value) -> Rpc {
        match method {
            "activate" => self.activate(&p["host"]),
            "call" if p["method"] == "insta.connect" => insta::connect(self, p["args"]["token"].as_str().unwrap_or_default()),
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
            "tick" | "page" => Ok(Value::Null),
            _ => Err(Fault(NOT_FOUND, format!("method not found: {method}"))),
        }
    }
}

/// One more or one less, on what is kept now: an assistant may have changed the others meanwhile.
fn change_formats(c: &Connection, add: Option<&str>, remove: Option<&str>) -> Out<Vec<String>> {
    let now = store::formats(c)?.into_iter().filter(|f| Some(f.as_str()) != remove).chain(add.map(String::from));
    store::put_formats(c, &json!(now.collect::<Vec<_>>()))
}

fn idea_of(c: &Connection, id: i64) -> Out<Idea> {
    store::ideas(c)?.into_iter().find(|i| i.id == id).ok_or_else(|| user("error.gone"))
}

pub fn keep_ideas(c: &Connection, ids: &[i64], now: i64) -> Out<()> {
    for id in ids {
        Idea { suggested: false, ..idea_of(c, *id)? }.put(c, now)?;
    }
    Ok(())
}

pub fn ids(args: &Value) -> Vec<i64> {
    let mut out: Vec<i64> = args["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
    out.sort_unstable();
    out.dedup();
    out
}

fn response(id: Value, result: Rpc) -> Value {
    match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(Fault(code, message)) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }),
    }
}

/// Each request runs on its own thread, so a slow answer of the model does not hold up the screen.
pub fn serve() {
    let app = App::new(Host::new(true), Box::new(Real));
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
            let ready = method == "activate" && result.is_ok();
            if let Some(id) = msg.get("id") {
                app.host.send(&response(id.clone(), result));
            }
            if ready {
                insta::start(&app);
            }
        });
    }
}
