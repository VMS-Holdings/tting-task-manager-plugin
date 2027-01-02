//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::bbot::{self, PASSIVE, WEB};
use crate::host::Host;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock, s, user};
use crate::text::Texts;
use crate::{advice, db, logs, store, tools};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

const FINDINGS_TOP: usize = 500;
const VERSION_WAIT: Duration = Duration::from_secs(60);

#[derive(Default, Clone)]
pub struct Env {
    pub db: PathBuf,
    pub lang: String,
    pub config: Value,
    pub texts: Texts,
}

pub struct App {
    pub host: Host,
    env: Mutex<Env>,
}

#[cfg(test)]
static TESTS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub const METHODS: [&str; 14] = [
    "state", "rev", "engine.check", "target.add", "target.delete", "scan.start", "finding.state", "finding.note", "finding.explain", "finding.task", "route",
    "logs.check", "sample.load", "sample.clear",
];

impl App {
    pub fn new(host: Host) -> Arc<Self> {
        Arc::new(App { host, env: Mutex::default() })
    }

    /// For the MCP server: the same data, no app to ask. The app's language and settings were kept when it last ran.
    pub fn alone(data: PathBuf, dir: &Path) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let path = db::db_path(&data, None);
        let kept = |key: &str| db::open(&path).ok().and_then(|c| db::setting(&c, key).ok()).unwrap_or(Value::Null);
        let lang = kept("lang").as_str().map(String::from).or_else(|| crate::app_env("LANG")).unwrap_or_else(|| "en".into());
        let config = kept("config");
        *lock(&app.env) = Env { db: path, lang, config, texts: Texts::load(dir) };
        app
    }

    #[cfg(test)]
    pub fn test(lang: &str) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let db = std::env::temp_dir().join(format!("security-scan-{}-{}", std::process::id(), TESTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed))).join("test.sqlite");
        *lock(&app.env) = Env { db, lang: lang.into(), config: json!({}), texts: Texts::load(Path::new(env!("CARGO_MANIFEST_DIR"))) };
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
            e.lang = h["lang"].as_str().unwrap_or("en").into();
            e.config = h["config"].clone();
            e.texts = Texts::load(&h["dir"].as_str().map_or_else(crate::plugin_dir, PathBuf::from));
        }
        self.keep();
        self.write(|c| store::fail_interrupted(c).map(|()| Value::Null))?;
        Ok(json!({ "methods": METHODS, "tick": false, "page": false, "events": false, "tools": tools::list(false), "asks": tools::PRESS_ASKS, "left_out": tools::left_out() }))
    }

    /// One change in one transaction.
    pub fn write(&self, work: impl FnOnce(&Connection) -> Rpc) -> Rpc {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let out = work(&tx)?;
        db::bump(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    fn state(&self) -> Rpc {
        let c = self.db()?;
        let targets = store::targets(&c)?;
        let sample = targets.iter().any(|t| t["sample"] == true);
        Ok(json!({ "rev": db::rev(&c)?, "engine": db::setting(&c, "engine")?, "targets": targets, "findings": store::findings(&c, FINDINGS_TOP)?, "sample": sample }))
    }

    fn check_engine(&self) -> Rpc {
        let version = match self.host.run("bbot", &["--version".into()], VERSION_WAIT) {
            Ok((Some(0), out, _)) => out.lines().rev().map(str::trim).find(|l| l.starts_with(|c: char| c.is_ascii_digit())).map(String::from),
            _ => None,
        };
        self.write(|c| {
            db::put_setting(c, "engine", &json!({ "version": version }))?;
            Ok(json!({ "version": version }))
        })
    }

    pub fn start_scan(self: &Arc<Self>, target: i64, level: &str) -> Rpc {
        if ![PASSIVE, WEB].contains(&level) {
            return Err(user("error.failed"));
        }
        let mut value = String::new();
        let started = self.write(|c| {
            value = store::target(c, target)?.1;
            if level == PASSIVE && !bbot::has_public_records(&value) {
                return Err(user("error.no_public_records"));
            }
            Ok(json!({ "scan": store::start_scan(c, target, level)? }))
        })?;
        let (app, level, id) = (self.clone(), level.to_string(), started["scan"].as_i64().unwrap_or_default());
        thread::spawn(move || app.scan(id, &value, &level));
        Ok(started)
    }

    pub fn scan(&self, id: i64, target: &str, level: &str) {
        let e = self.env();
        let name = format!("scan-{id}");
        let out = e.db.parent().unwrap_or(Path::new(".")).join("scans");
        let minutes = e.config["minutes"].as_u64().unwrap_or(30).clamp(5, 55);
        let ran = self.host.run("bbot", &bbot::args(target, level, &out, &name), Duration::from_secs(minutes * 60));
        let _ = std::fs::remove_dir_all(out.join(&name));
        let done = match ran {
            Ok((_, stdout, stderr)) => bbot::read(level, &stdout, &stderr),
            Err(e) if e.contains("timed out") => Err(user("error.too_slow")),
            Err(e) => {
                eprintln!("bbot: {e}");
                Err(user("error.no_engine"))
            }
        };
        let kept = done.and_then(|report| self.write(|c| Ok(json!(store::finish_scan(c, id, &report)?))));
        match kept {
            Ok(n) => self.host.notify("notice.done", json!({ "target": target, "n": n })),
            Err(Fault(_, why)) => {
                let _ = self.write(|c| store::fail_scan(c, id, &why).map(|()| Value::Null));
                self.host.notify("notice.failed", json!({ "target": target }));
            }
        }
    }

    pub fn make_task(&self, id: i64) -> Rpc {
        let f = store::finding(&self.db()?, id)?;
        let e = self.env();
        let line = |k: &str| f[k].as_str().unwrap_or_default().to_string();
        let title = e.texts.t(&e.lang, "task.title", &[("name", line("name")), ("target", bbot::host_of(&line("target")).to_string())]);
        let steps = f["advice"]["steps"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|s| format!("- [ ] {s}")).collect::<Vec<_>>().join("\n");
        let body = [line("url"), line("detail"), f["advice"]["meaning"].as_str().unwrap_or_default().to_string(), steps]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        let made = self.host.app("app.capture", json!({ "kind": "task", "title": title, "body": body })).map_err(|e| {
            eprintln!("app.capture: {e}");
            user("error.no_task")
        })?;
        let task = made["ref"].as_str().unwrap_or("task").to_string();
        self.write(|c| {
            c.execute("UPDATE findings SET task = ?2 WHERE id = ?1", (id, &task))?;
            store::finding(c, id)
        })
    }

    fn load_sample(&self) -> Rpc {
        let e = self.env();
        let say = |k: &str| e.texts.t(&e.lang, k, &[]);
        let found = [("git", "Exposed .git config", 2, "high", "sample.git", "https://shop.example/.git/config"),
            ("badsecrets", "BadSecrets - Known Secret", 3, "confirmed", "sample.secret", "https://shop.example/"),
            ("securitytxt", "Expired security.txt", 0, "confirmed", "sample.contact", "https://shop.example/.well-known/security.txt")]
            .map(|(module, name, severity, confidence, detail, url)| bbot::Found {
                key: format!("{module}|{name}|{url}"), name: name.into(), severity, confidence: confidence.into(), detail: say(detail), url: url.into(), module: module.into(),
            });
        let report = bbot::Report { found: found.into(), names: Vec::new() };
        self.write(|c| {
            let id = store::add_target(c, "https://shop.example/", true)?;
            let scan = store::start_scan(c, id, WEB)?;
            Ok(json!({ "added": store::finish_scan(c, scan, &report)? }))
        })
    }

    pub fn call(self: &Arc<Self>, name: &str, args: &Value) -> Rpc {
        let id = || args["id"].as_i64().unwrap_or_default();
        let none = |()| Value::Null;
        match name {
            "state" => self.state(),
            "rev" => Ok(json!({ "rev": db::rev(&self.db()?)? })),
            "engine.check" => self.check_engine(),
            "target.add" => {
                if args["confirmed"] != true {
                    return Err(user("error.not_confirmed"));
                }
                let value = bbot::target(&s(args, "value"))?;
                self.write(|c| Ok(json!({ "id": store::add_target(c, &value, false)? })))
            }
            "target.delete" => self.write(|c| {
                if store::running(c)? {
                    return Err(user("error.busy"));
                }
                c.execute("DELETE FROM targets WHERE id = ?1", [id()])?;
                Ok(Value::Null)
            }),
            "scan.start" => self.start_scan(id(), &s(args, "level")),
            "finding.state" => self.write(|c| store::set_state(c, id(), &s(args, "state")).map(none)),
            "finding.note" => self.write(|c| {
                let f = store::finding(c, id())?;
                store::set_note(c, f["name"].as_str().unwrap_or_default(), &s(args, "text")).map(none)
            }),
            "finding.explain" => advice::explain(self, id()),
            "finding.task" => self.make_task(id()),
            "route" => advice::route(self, &s(args, "text")),
            "logs.check" => logs::check(args["text"].as_str().unwrap_or_default()),
            "sample.load" => self.load_sample(),
            "sample.clear" => self.write(|c| Ok(json!({ "n": c.execute("DELETE FROM targets WHERE sample = 1", [])? }))),
            _ => Err(Fault(NOT_FOUND, format!("method not found: {name}"))),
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
            let result = std::panic::catch_unwind(run).unwrap_or_else(|_| Err(Fault(USER_ERROR, "error.failed".into())));
            if let Some(id) = msg.get("id") {
                app.host.send(&response(id.clone(), result));
            }
        });
    }
}
