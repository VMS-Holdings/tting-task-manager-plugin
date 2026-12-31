//! The running plugin: what the screen reads and does. `CALLS` is the whole list of what the screen can ask for.
use crate::host::Host;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, lock, user};
use crate::text::Texts;
use crate::{db, files, helper, jobs, learn, made, practice, sample, task, test, tools, topics};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Default, Clone)]
pub struct Env {
    pub data: PathBuf,
    pub db: PathBuf,
    pub lang: String,
    pub config: Value,
    pub texts: Arc<Texts>,
}

pub struct App {
    pub host: Host,
    env: Mutex<Env>,
    pub seen: Mutex<made::Seen>,
    #[cfg(test)]
    pub clock: Mutex<Option<i64>>,
}

/// One call at work: the open database (inside a transaction when it writes), the texts and the time.
pub struct Cx<'a> {
    pub app: &'a Arc<App>,
    pub c: &'a Connection,
    pub env: &'a Env,
    pub now: i64,
    /// Work that starts once what was written is kept.
    pub after: RefCell<Vec<Box<dyn FnOnce()>>>,
}

impl Cx<'_> {
    pub fn t(&self, key: &str) -> String {
        self.env.texts.t(&self.env.lang, key, &[])
    }

    /// A text that some courses leave out.
    pub fn maybe(&self, key: &str) -> Option<String> {
        self.env.texts.raw(&self.env.lang, key)
    }
}

pub enum Way {
    Read,
    Write,
    /// Writes what only the screen itself needs to know, so nobody has to read again.
    Quiet,
}
use Way::{Quiet, Read, Write};

pub type Call = (&'static str, Way, fn(&Cx, &Value) -> Rpc);

pub const CALLS: [Call; 62] = [
    ("state", Read, learn::state),
    ("rev", Read, learn::rev),
    ("unit", Read, learn::unit),
    ("finish", Read, learn::finish),
    ("enroll", Write, learn::enroll),
    ("leave", Write, learn::leave),
    ("open", Write, learn::open),
    ("fav", Write, learn::fav),
    ("seq", Write, learn::seq),
    ("unit.done", Write, learn::done),
    ("check", Write, learn::check),
    ("remember", Quiet, learn::remember),
    ("draft.save", Write, task::save_draft),
    ("tasks", Read, task::list),
    ("task.send", Write, task::send),
    ("task.self", Write, task::grade_self),
    ("task.grade", Write, task::grade),
    ("task.regrade", Write, task::regrade),
    ("task.time", Write, task::set_time),
    ("task.start", Write, task::start),
    ("task.older", Read, task::older),
    ("test.start", Write, test::start),
    ("test.answer", Write, test::answer),
    ("test.save", Read, test::save),
    ("sessions", Read, practice::list),
    ("session", Read, practice::view),
    ("practice.start", Write, practice::start),
    ("try.start", Write, practice::try_start),
    ("session.edit", Write, practice::edit),
    ("session.copy", Write, practice::copy),
    ("session.begin", Write, practice::begin),
    ("session.say", Write, practice::say),
    ("session.retry", Write, practice::retry),
    ("session.stop", Write, practice::stop),
    ("session.tick", Quiet, practice::tick),
    ("session.on", Write, practice::go_on),
    ("session.end", Write, practice::end),
    ("session.self", Write, practice::grade_self),
    ("session.again", Write, practice::again),
    ("session.save", Read, practice::save),
    ("session.delete", Write, practice::delete),
    ("drill.pick", Write, practice::pick_answer),
    ("drill.next", Write, practice::next_question),
    ("story.pick", Write, practice::pick_turn),
    ("topics", Read, topics::view),
    ("topics.lucky", Read, topics::lucky),
    ("topics.find", Write, topics::find),
    ("made.start", Write, made::start),
    ("made.retry", Write, made::retry),
    ("made.read", Write, made::read),
    ("made.delete", Write, made::delete),
    ("quiz.pick", Write, made::pick),
    ("quiz.again", Write, made::again),
    ("file.take", Write, files::take),
    ("file.put", Write, files::put),
    ("helper", Read, helper::view),
    ("helper.ask", Write, helper::ask),
    ("helper.answer", Write, helper::answer),
    ("helper.clear", Write, helper::clear),
    ("helper.stop", Write, helper::stop),
    ("sample.load", Write, sample::load),
    ("sample.clear", Write, sample::clear),
];

impl App {
    pub fn new(host: Host) -> Arc<Self> {
        Arc::new(App {
            host,
            env: Mutex::default(),
            seen: Mutex::default(),
            #[cfg(test)]
            clock: Mutex::default(),
        })
    }

    /// For the MCP server: the same data, no app to ask. The app's language and settings were kept when it last ran.
    pub fn alone(data: PathBuf, dir: &Path) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let path = db::db_path(&data, None);
        let kept = |key: &str| db::open(&path).ok().and_then(|c| db::setting(&c, key).ok()).unwrap_or(Value::Null);
        let lang = kept("lang").as_str().map(String::from).or_else(|| crate::app_env("LANG")).unwrap_or_else(|| "en".into());
        let config = kept("config");
        *lock(&app.env) = Env { data, db: path, lang, config, texts: Arc::new(Texts::load(dir)) };
        app
    }

    #[cfg(test)]
    pub fn test(lang: &str) -> Arc<Self> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NTH: AtomicU64 = AtomicU64::new(0);
        let app = App::new(Host::new(false));
        let data = std::env::temp_dir().join(format!("ai_practice-{}", std::process::id())).join(NTH.fetch_add(1, Ordering::Relaxed).to_string());
        let _ = std::fs::remove_dir_all(&data);
        let texts = Arc::new(crate::tests::texts());
        *lock(&app.env) = Env { db: data.join("test.sqlite"), data, lang: lang.into(), config: json!({}), texts };
        app
    }

    pub fn env(&self) -> Env {
        lock(&self.env).clone()
    }

    pub fn now(&self) -> i64 {
        #[cfg(test)]
        if let Some(at) = *lock(&self.clock) {
            return at;
        }
        chrono::Utc::now().timestamp_millis()
    }

    pub fn db(&self) -> Out<Connection> {
        let path = lock(&self.env).db.clone();
        Ok(db::open(&path)?)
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

    pub fn read<T>(self: &Arc<Self>, f: impl FnOnce(&Cx) -> Out<T>) -> Out<T> {
        let (env, c) = (self.env(), self.db()?);
        f(&Cx { app: self, c: &c, env: &env, now: self.now(), after: RefCell::default() })
    }

    /// Everything `f` writes is kept together, or nothing of it.
    pub fn write<T>(self: &Arc<Self>, f: impl FnOnce(&Cx) -> Out<T>) -> Out<T> {
        self.keep_all(true, f)
    }

    fn keep_all<T>(self: &Arc<Self>, seen: bool, f: impl FnOnce(&Cx) -> Out<T>) -> Out<T> {
        let (env, mut c) = (self.env(), self.db()?);
        let tx = c.transaction()?;
        let x = Cx { app: self, c: &tx, env: &env, now: self.now(), after: RefCell::default() };
        let out = f(&x)?;
        let after = x.after.into_inner();
        if seen {
            db::bump(&tx)?;
        }
        tx.commit()?;
        after.into_iter().for_each(|go| go());
        Ok(out)
    }

    fn activate(self: &Arc<Self>, h: &Value) -> Rpc {
        let data = PathBuf::from(h["data_dir"].as_str().ok_or(Fault(-32602, "host.data_dir is required".into()))?);
        let env = Env {
            db: db::db_path(&data, h["db_path"].as_str()),
            data,
            lang: h["lang"].as_str().unwrap_or("en").into(),
            config: h["config"].clone(),
            texts: Arc::new(Texts::load(&h["dir"].as_str().map_or_else(crate::plugin_dir, PathBuf::from))),
        };
        *lock(&self.env) = env;
        self.keep();
        self.write(jobs::cut_all)?;
        self.tidy()?;
        let methods: Vec<&str> = CALLS.iter().map(|c| c.0).collect();
        let mut told = tools::contract();
        (told["methods"], told["tools"]) = (json!(methods), json!(tools::list(false)));
        (told["tick"], told["page"], told["events"]) = (json!(false), json!(false), json!(false));
        Ok(told)
    }

    /// Hands in what was being written when the time of a task ran out, and tells the screen of work that takes long.
    pub fn tidy(self: &Arc<Self>) -> Out<()> {
        if self.read(|x| Ok(task::any_over(x)? || jobs::any_slow(x)?))? {
            self.write(|x| {
                jobs::mark_slow(x)?;
                task::close_over(x)
            })?;
        }
        Ok(())
    }

    pub fn call(self: &Arc<Self>, name: &str, args: &Value) -> Rpc {
        let (_, way, f) = CALLS.iter().find(|c| c.0 == name).ok_or_else(|| Fault(NOT_FOUND, format!("method not found: {name}")))?;
        if matches!(name, "rev" | "state" | "unit" | "tasks") {
            self.tidy()?;
        }
        match way {
            Read => self.read(|x| f(x, args)),
            Write => self.write(|x| f(x, args)),
            Quiet => self.keep_all(false, |x| f(x, args)),
        }
    }

    pub fn handle(self: &Arc<Self>, method: &str, p: &Value) -> Rpc {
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
            "tick" | "page" => Ok(Value::Null),
            _ => Err(Fault(NOT_FOUND, format!("method not found: {method}"))),
        }
    }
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
            let result = std::panic::catch_unwind(run).unwrap_or_else(|_| Err(user("error.failed")));
            if let Some(id) = msg.get("id") {
                app.host.send(&response(id.clone(), result));
            }
        });
    }
}
