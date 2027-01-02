//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::bring::Kept;
use crate::coop::Data;
use crate::host::Host;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock, s};
use crate::store::{self, PERSON};
use crate::text::Texts;
use crate::views::View;
use crate::{acts, ai, bring, day, db, sample, sheet, tools};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

const LOG_PAGE: i64 = 100;
const MODEL_S: u64 = 60;
/// Tables whose columns may still be chosen.
const TABLES: usize = 4;

#[derive(Default, Clone)]
pub struct Env {
    pub db: PathBuf,
    /// The plugin's own folder.
    pub data: PathBuf,
    pub lang: String,
    pub config: Value,
    pub texts: Texts,
}

pub enum Answer {
    Got(Value),
    Failed,
    /// The person did not want to wait.
    Stopped,
}

pub struct App {
    pub host: Arc<Host>,
    env: Mutex<Env>,
    /// Those waiting for the model.
    waiting: Mutex<HashMap<u64, Sender<Answer>>>,
    tables: Mutex<VecDeque<(String, Kept)>>,
    seq: AtomicU64,
    #[cfg(test)]
    pub clock: Mutex<Option<String>>,
}

pub const METHODS: &[&str] = &["state", "rev", "undo", "setup.check", "setup.save", "sample.load", "sample.clear", "home", "members.list", "members.find", "members.get", "members.save", "members.delete_check", "members.delete", "changes.save", "changes.delete", "deposits.list", "deposits.get", "deposits.save", "deposits.resolve", "deposits.reopen", "deposits.delete", "deposits.ask", "ask.stop", "refunds.list", "refunds.suggest", "refunds.save", "refunds.delete", "fees.save", "fees.delete", "import.read", "import.map", "import.check", "import.save", "gaps", "gaps.ask", "moves", "log", "export"];

impl App {
    pub fn new(host: Host) -> Arc<Self> {
        Arc::new(App {
            host: Arc::new(host),
            env: Mutex::default(),
            waiting: Mutex::default(),
            tables: Mutex::default(),
            seq: AtomicU64::new(0),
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
        *lock(&app.env) = Env { db: path, data, lang, config, texts: Texts::load(dir) };
        app
    }

    #[cfg(test)]
    pub fn test(lang: &str) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let data = std::env::temp_dir().join(format!("coop_shares-{}", store::batch()));
        *lock(&app.env) = Env { db: data.join("test.sqlite"), data, lang: lang.into(), config: json!({}), texts: Texts::load(Path::new(env!("CARGO_MANIFEST_DIR"))) };
        app
    }

    pub fn env(&self) -> Env {
        lock(&self.env).clone()
    }

    pub fn today(&self) -> String {
        #[cfg(test)]
        if let Some(day) = lock(&self.clock).clone() {
            return day;
        }
        day::today()
    }

    pub fn db(&self) -> Out<Connection> {
        let path = lock(&self.env).db.clone();
        Ok(db::open(&path)?)
    }

    pub fn model(&self) -> String {
        lock(&self.env).config["model"].as_str().unwrap_or("auto").to_string()
    }

    /// Asks the model and waits, unless `stop` comes first. An answer after that goes nowhere.
    pub fn ask(&self, system: &str, input: Value, schema: Value) -> Answer {
        let (tx, rx) = mpsc::channel();
        let id = self.seq.fetch_add(1, Ordering::Relaxed);
        lock(&self.waiting).insert(id, tx.clone());
        let (host, model, system) = (self.host.clone(), self.model(), system.to_string());
        thread::spawn(move || {
            let answer = host.model_json(&model, &system, &input, &schema, MODEL_S).unwrap_or_else(|e| {
                eprintln!("model: {e}");
                Value::Null
            });
            let _ = tx.send(if answer.is_object() { Answer::Got(answer) } else { Answer::Failed });
        });
        let answer = rx.recv_timeout(Duration::from_secs(MODEL_S + 2)).unwrap_or(Answer::Failed);
        lock(&self.waiting).remove(&id);
        answer
    }

    fn stop(&self) {
        for (_, tx) in lock(&self.waiting).drain() {
            let _ = tx.send(Answer::Stopped);
        }
    }

    pub fn new_id(&self) -> String {
        store::batch()
    }

    pub fn keep_table(&self, id: &str, table: &Kept) {
        let mut all = lock(&self.tables);
        if !all.iter().any(|(k, _)| k == id) {
            all.push_back((id.into(), table.clone()));
        }
        while all.len() > TABLES {
            all.pop_front();
        }
    }

    pub fn table(&self, id: &str) -> Option<Kept> {
        lock(&self.tables).iter().find(|(k, _)| k == id).map(|(_, t)| t.clone())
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
        let mut answer = tools::contract();
        answer["methods"] = json!(METHODS);
        for later in ["tick", "page", "events"] {
            answer[later] = json!(false);
        }
        Ok(answer)
    }

    /// Reads everything once and answers from it.
    pub fn view<T>(&self, read: impl FnOnce(&View, &Connection) -> Out<T>) -> Out<T> {
        let mut c = self.db()?;
        // One moment of the data, whatever is written meanwhile.
        let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Deferred)?;
        let data = Data::load(&tx)?;
        let today = self.today();
        read(&View::new(&data, &today), &tx)
    }

    pub fn call(&self, name: &str, args: &Value) -> Rpc {
        let id = args["id"].as_i64().unwrap_or(0);
        let (at, from, to) = (s(args, "at"), s(args, "from"), s(args, "to"));
        let save = |act: &dyn Fn(&mut store::Work) -> Rpc| store::change(self, PERSON, act);
        match name {
            "state" => self.view(|v, c| Ok(v.state(db::rev(c)?, &self.env().lang))),
            "rev" => Ok(json!({ "rev": db::rev(&self.db()?)?, "today": self.today() })),
            "undo" => store::undo(self, id),
            "setup.check" => {
                let mut c = self.db()?;
                let tx = c.transaction()?;
                let (before, after, reheld) = acts::setup_check(&store::Work::new(self, &tx, PERSON)?, args)?;
                Ok(json!({ "before": before, "after": after, "reheld": reheld }))
            }
            "setup.save" => save(&|w| acts::setup_save(w, args)),
            "sample.load" => save(&sample::load).map(|_| json!({})),
            "sample.clear" => save(&sample::clear).map(|_| json!({})),
            "home" => self.view(|v, _| v.home(&from, &to, s(args, "by") == "year")),
            "members.list" => self.view(|v, _| v.members(args)),
            "members.find" => self.view(|v, _| Ok(v.people(&s(args, "q")))),
            "members.get" => self.view(|v, c| v.one(id, &at, store::log(c, Some(id), "", "", None, 50)?.0)),
            "members.save" => save(&|w| Ok(json!({ "id": acts::member_save(w, args)? }))),
            "members.delete_check" => self.view(|v, _| {
                let m = v.data.members.get(&id).ok_or_else(|| crate::rpc::user("error.gone"))?;
                let (deposits, records) = acts::touches(v.data, id);
                Ok(json!({ "name": m.name, "deposits": deposits, "records": records, "left": !v.book.get(id).is_in }))
            }),
            "members.delete" => save(&|w| acts::member_delete(w, id)),
            "changes.save" => save(&|w| acts::change_save(w, args)),
            "changes.delete" => save(&|w| acts::change_delete(w, args)),
            "deposits.list" => self.view(|v, _| Ok(v.deposits(args))),
            "deposits.get" => self.view(|v, _| v.data.deposits.get(&id).map(|d| v.deposit(d)).ok_or_else(|| crate::rpc::user("error.gone"))),
            "deposits.save" => save(&|w| {
                let id = acts::deposit_save(w, args)?;
                w.settle();
                let d = &w.now.deposits[&id];
                Ok(json!({ "id": id, "state": d.state(), "member_name": d.first_member().map(|m| w.name(m)) }))
            }),
            "deposits.resolve" => save(&|w| acts::deposits_resolve(w, args)),
            "deposits.reopen" => save(&|w| acts::deposits_reopen(w, &acts::ids(args))),
            "deposits.delete" => save(&|w| acts::deposits_delete(w, &acts::ids(args))),
            "deposits.ask" => ai::suggest(self, &acts::ids(args)),
            "ask.stop" => {
                self.stop();
                Ok(json!({}))
            }
            "refunds.list" => self.view(|v, _| Ok(v.refunds(&s(args, "q")))),
            "refunds.suggest" => self.view(|v, _| v.refund_suggest(args["member_id"].as_i64().unwrap_or(0), &s(args, "date"))),
            "refunds.save" => save(&|w| Ok(json!({ "id": acts::refund_save(w, args)? }))),
            "refunds.delete" => save(&|w| acts::refunds_delete(w, &acts::ids(args))),
            "fees.save" => save(&|w| Ok(json!({ "id": acts::fee_save(w, args)? }))),
            "fees.delete" => save(&|w| acts::fees_delete(w, &acts::ids(args))),
            "import.read" => bring::read(self, args),
            "import.map" => bring::map(self, args),
            "import.check" => bring::again(self, args),
            "import.save" => {
                let mut out = save(&|w| bring::save(w, args))?;
                out.as_object_mut().unwrap().remove("ids");
                Ok(out)
            }
            "gaps" => self.view(|v, _| v.gaps(&at, &s(args, "show"), args["left"].as_bool().unwrap_or(false))),
            "gaps.ask" => ai::todo(self, &at),
            "moves" => self.view(|v, _| v.moves(&from, &to)),
            "log" => {
                let (rows, more) = store::log(&self.db()?, args["member_id"].as_i64(), &from, &to, args["before"].as_i64(), LOG_PAGE)?;
                Ok(json!({ "rows": rows, "more": more }))
            }
            "export" => sheet::export(self, &at, &from),
            _ => Err(Fault(NOT_FOUND, format!("method not found: {name}"))),
        }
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
            let result = std::panic::catch_unwind(run).unwrap_or_else(|_| Err(Fault(USER_ERROR, "error.failed".into())));
            if let Some(id) = msg.get("id") {
                app.host.send(&response(id.clone(), result));
            }
        });
    }
}
