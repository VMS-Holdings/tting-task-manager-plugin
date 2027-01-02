//! The running plugin and what it is made of.
use crate::db::{self, Held};
use crate::host::Host;
use crate::rpc::{BAD_PARAMS, Fault, Out, Rpc, USER_ERROR, lock, not_found, response};
use crate::text::Texts;
use crate::tools::{self, Asked, Edit, Plan, Tool, tell};
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const WORK_AFTER_DISPOSE: Duration = Duration::from_secs(2);

/// What a plugin is made of. `methods`, `tools`, `edits` and `left_out` together answer one question for the app: which part of the
/// screen can the assistant do by itself, and what must a person allow first.
pub trait Plugin: Send + Sync + 'static {
    /// The `id` of `plugin.json`.
    fn id(&self) -> &'static str;

    /// The files of `migrations/` in order, with `include_str!`.
    fn migrations(&self) -> &'static [&'static str];

    /// Everything the screen can ask for. The app refuses a method that is not here.
    fn methods(&self) -> &'static [&'static str];

    fn call(&self, app: &App, method: &str, args: &Value) -> Rpc;

    /// Tools that run at once.
    fn tools(&self) -> &'static [Tool];

    fn tool(&self, app: &App, name: &str, args: &Value) -> Rpc;

    /// Tools that change things by `action`, with a card for what cannot be taken back.
    fn edits(&self) -> &'static [Edit] {
        &[]
    }

    fn plan(&self, asked: &Asked) -> Out<Plan> {
        Err(tell(format!("unknown action: {}", asked.action)))
    }

    /// Methods no tool does the work of, each with the reason.
    fn left_out(&self) -> &'static [(&'static str, &'static str)] {
        &[]
    }

    /// Every table of `migrations/`, with the tools that read and change it. The table `settings` is the kit's own: name it only
    /// when the plugin keeps something of its own there.
    fn data(&self) -> &'static [Table] {
        &[]
    }

    /// Tools other plugins may call, by the name in `provides` of `plugin.json`. Only tools that read.
    fn gives(&self) -> &'static [&'static str] {
        &[]
    }

    /// Methods a person allows each time the assistant presses for one, besides those of actions with a card.
    fn also_asks(&self) -> &'static [&'static str] {
        &[]
    }

    fn wants(&self) -> Wants {
        Wants::default()
    }

    /// After every `activate`, for work of the plugin's own such as a background thread. Must return at once.
    fn started(&self, _app: &Arc<App>) {}

    /// `tick`, `page` and `event`, when `wants` asked for them.
    fn heard(&self, _app: &App, _method: &str, _params: &Value) -> Rpc {
        Ok(Value::Null)
    }
}

/// One table of the plugin's storage, and how the assistant gets at it.
pub struct Table {
    pub name: &'static str,
    pub reads: &'static [&'static str],
    pub changes: &'static [&'static str],
    /// Why no tool reads it, or none changes it. Empty when both are there.
    pub why: &'static str,
}

const KIT_TABLE: Table = Table { name: "settings", reads: &[], changes: &[], why: "The language, the settings of plugin.json and a counter of changes. The app keeps the first two." };

/// What else the app sends.
#[derive(Default, Clone, Copy)]
pub struct Wants {
    /// Once a minute.
    pub tick: bool,
    /// Requests to the plugin's own web page.
    pub page: bool,
    /// Changes in the app.
    pub events: bool,
}

#[derive(Default, Clone)]
pub struct Env {
    pub db: PathBuf,
    pub data: PathBuf,
    pub lang: String,
    pub config: Value,
    pub texts: Texts,
}

pub struct App {
    pub host: Host,
    plugin: Arc<dyn Plugin>,
    env: Mutex<Env>,
    held: Mutex<Option<Held>>,
    closed: AtomicBool,
}

impl App {
    fn new(plugin: impl Plugin, app: bool) -> Arc<Self> {
        Arc::new(App { host: Host::new(app), plugin: Arc::new(plugin), env: Mutex::default(), held: Mutex::default(), closed: AtomicBool::new(false) })
    }

    /// For the MCP server: the same data, no app to ask. The app's language and settings were kept when it last ran.
    pub(crate) fn alone(plugin: impl Plugin, data: PathBuf, dir: &Path) -> Arc<Self> {
        let app = App::new(plugin, false);
        let db = db::db_path(app.plugin.id(), &data, None);
        *lock(&app.env) = Env { db, data, texts: Texts::load(dir), ..Env::default() };
        let kept = |key: &str| app.db().ok().and_then(|c| db::setting(&c, key).ok()).unwrap_or(Value::Null);
        let (lang, config) = (kept("lang"), kept("config"));
        {
            let mut e = lock(&app.env);
            e.lang = lang.as_str().map(String::from).or_else(|| crate::app_env("LANG")).unwrap_or_else(|| "en".into());
            e.config = config;
        }
        app
    }

    /// For tests: its own empty storage, no app. `dir` is `env!("CARGO_MANIFEST_DIR")`. `host.stand_in` answers in place of the app.
    pub fn test(plugin: impl Plugin, dir: &str, lang: &str) -> Arc<Self> {
        let app = App::new(plugin, false);
        let data = std::env::temp_dir().join(format!("{}-{}", app.plugin.id(), crate::unique()));
        *lock(&app.env) = Env { db: data.join("test.sqlite"), data, lang: lang.into(), config: json!({}), texts: Texts::load(Path::new(dir)) };
        app
    }

    pub fn plugin(&self) -> &dyn Plugin {
        self.plugin.as_ref()
    }

    pub fn env(&self) -> Env {
        lock(&self.env).clone()
    }

    pub fn db(&self) -> Out<Connection> {
        let path = lock(&self.env).db.clone();
        let c = db::open(&path, self.plugin.migrations())?;
        self.hold(&path);
        Ok(c)
    }

    fn hold(&self, path: &Path) {
        let mut held = lock(&self.held);
        let moved = lock(&self.env).db != path;
        if moved || self.closed.load(Ordering::Relaxed) {
            return;
        }
        if !held.as_ref().is_some_and(|h| h.holds(path)) {
            *held = Held::open(path).inspect_err(|e| eprintln!("storage: {e}")).ok();
        }
    }

    fn close(&self) {
        let mut held = lock(&self.held);
        self.closed.store(true, Ordering::Relaxed);
        *held = None;
    }

    /// One change in one transaction.
    pub fn write(&self, work: impl FnOnce(&Connection) -> Rpc) -> Rpc {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let out = work(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    /// The value of one of the `settings` in `plugin.json`.
    pub fn setting(&self, key: &str) -> Value {
        lock(&self.env).config[key].clone()
    }

    /// The setting `model`, or `auto`.
    pub fn model(&self) -> String {
        self.setting("model").as_str().unwrap_or("auto").to_string()
    }

    /// A text in the person's language.
    pub fn t(&self, key: &str, vars: &[(&str, String)]) -> String {
        let e = lock(&self.env);
        e.texts.t(&e.lang, key, vars)
    }

    fn keep(&self) {
        let e = self.env();
        let kept = self.db().and_then(|c| Ok(db::put_setting(&c, "lang", &json!(e.lang)).and_then(|()| db::put_setting(&c, "config", &e.config))?));
        if kept.is_err() {
            eprintln!("the language and the settings were not kept: does migrations/ create the `settings` table?");
        }
    }

    fn activate(self: &Arc<Self>, h: &Value) -> Rpc {
        {
            let mut e = lock(&self.env);
            let data = PathBuf::from(h["data_dir"].as_str().ok_or(Fault(BAD_PARAMS, "host.data_dir is required".into()))?);
            e.db = db::db_path(self.plugin.id(), &data, h["db_path"].as_str());
            e.data = data;
            e.lang = h["lang"].as_str().unwrap_or("en").into();
            e.config = h["config"].clone();
            e.texts = Texts::load(&h["dir"].as_str().map_or_else(crate::plugin_dir, PathBuf::from));
        }
        self.keep();
        self.plugin.started(self);
        Ok(self.contract())
    }

    fn data(&self) -> impl Iterator<Item = &'static Table> {
        let own = self.plugin.data();
        own.iter().chain(own.iter().all(|t| t.name != KIT_TABLE.name).then_some(&KIT_TABLE))
    }

    /// The answer to `activate`.
    pub fn contract(&self) -> Value {
        let wants = self.plugin.wants();
        let left_out: Map<String, Value> = self.plugin.left_out().iter().map(|(m, why)| (m.to_string(), json!(why))).collect();
        let data: Map<String, Value> = self.data().map(|t| (t.name.to_string(), json!({ "reads": t.reads, "changes": t.changes, "why": t.why }))).collect();
        let methods: Vec<&str> = self.plugin.methods().iter().chain(self.plugin.gives()).copied().collect();
        json!({ "methods": methods, "data": data, "tick": wants.tick, "page": wants.page, "events": wants.events,
            "tools": tools::list(self, false), "asks": tools::asks(self), "left_out": left_out })
    }

    /// What is wrong with what the plugin declares. Every plugin has a test that holds this empty.
    pub fn problems(&self) -> Vec<String> {
        let mut out = tools::problems(self);
        match self.db() {
            Err(e) => out.push(format!("migrations/ do not run: {}", e.1)),
            Ok(c) => {
                if db::put_setting(&c, "rev", &json!(0)).is_err() {
                    out.push("migrations/ must create the table `settings (key TEXT PRIMARY KEY, value TEXT NOT NULL)`".into());
                }
                if !self.plugin.data().is_empty() {
                    out.extend(tools::data_problems(self, &self.data().collect::<Vec<_>>(), &db::tables(&c).unwrap_or_default()));
                }
            }
        }
        out
    }

    /// What the screen asks for, and what another plugin asks for: that is a tool, and the answer is the tool's.
    pub fn call(&self, method: &str, args: &Value) -> Rpc {
        if self.plugin.gives().contains(&method) {
            return self.tool(method, args, None, true);
        }
        if !self.plugin.methods().contains(&method) {
            return Err(not_found(method));
        }
        self.plugin.call(self, method, args)
    }

    /// `outside`: from the standalone MCP server, where nobody can approve a card.
    pub fn tool(&self, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
        tools::call(self, name, args, stamp, outside)
    }

    pub fn card(&self, name: &str, args: &Value, lang: &str) -> Rpc {
        tools::card(self, name, args, lang)
    }

    /// One message of the app.
    pub fn handle(self: &Arc<Self>, method: &str, p: &Value) -> Rpc {
        match method {
            "activate" => self.activate(&p["host"]),
            "call" => self.call(p["method"].as_str().unwrap_or_default(), &p["args"]),
            "tool" => self.tool(p["name"].as_str().unwrap_or_default(), &p["args"], p.get("stamp"), false),
            "tool_card" => self.card(p["name"].as_str().unwrap_or_default(), &p["args"], p["lang"].as_str().unwrap_or("en")),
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
            "tick" | "page" | "event" => self.plugin.heard(self, method, p),
            _ => Err(not_found(method)),
        }
    }
}

/// Each request runs on its own thread, so a slow answer of the model does not hold up the screen.
pub(crate) fn serve(plugin: impl Plugin) {
    listen(&App::new(plugin, true), io::stdin().lock());
}

pub(crate) fn listen(app: &Arc<App>, input: impl BufRead) {
    let running = Arc::new(());
    let mut asked = None;
    for line in input.lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let Some(method) = msg["method"].as_str().map(str::to_string) else {
            app.host.deliver(msg);
            continue;
        };
        if method == "dispose" {
            asked = msg.get("id").cloned();
            break;
        }
        let (app, running) = (app.clone(), running.clone());
        thread::spawn(move || {
            let _running = running;
            let run = std::panic::AssertUnwindSafe(|| app.handle(&method, &msg["params"]));
            let result = std::panic::catch_unwind(run).unwrap_or_else(|_| Err(Fault(USER_ERROR, "error.failed".into())));
            if let Some(id) = msg.get("id") {
                app.host.send(&response(id.clone(), result));
            }
        });
    }
    // What is still writing gets to its end. What waits for the app does not: nobody reads its answers any more.
    let until = Instant::now() + WORK_AFTER_DISPOSE;
    while Arc::strong_count(&running) - 1 > app.host.waiting_for_app() && Instant::now() < until {
        thread::sleep(Duration::from_millis(5));
    }
    app.close();
    if let Some(id) = asked {
        app.host.send(&response(id, Ok(Value::Null)));
    }
}
