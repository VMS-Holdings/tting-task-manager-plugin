//! Sellbird as a program on this computer: installing it, turning it on and off, and asking it things.
//! The plugin runs in a sandbox that reaches no other program, so all of it goes through `host.run uv` and `scripts/engine.py`.
use crate::app::App;
use crate::host::Run;
use crate::rpc::{Fault, Out, Rpc, USER_ERROR, lock, user};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};

/// After 0.5.0: the first version that stops sending when it cannot read the replies of an IMAP mailbox.
const COMMIT: &str = "b9787e43dd06f75fb000b42aab8cd611fd93abb4";
const PYTHON: &str = "3.12";
const BEAT: Duration = Duration::from_secs(20);
const STOP_WITHIN: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Phase {
    #[default]
    Off,
    Installing,
    Starting,
    On,
    Stopping,
}

impl Phase {
    pub fn name(self) -> &'static str {
        match self {
            Phase::Off => "off",
            Phase::Installing => "installing",
            Phase::Starting => "starting",
            Phase::On => "on",
            Phase::Stopping => "stopping",
        }
    }
}

#[derive(Clone, Default)]
pub struct Now {
    pub phase: Phase,
    /// Of the installation, from 1 to 3.
    pub step: u8,
    pub error: Option<Fault>,
    /// Whether Claude Code or Codex is there. Sellbird thinks with one of them.
    pub ai: Option<bool>,
}

/// Something that takes minutes. One at a time.
#[derive(Clone)]
pub struct Job {
    pub kind: &'static str,
    pub done: Option<Rpc>,
    /// The screen has told the person how it ended.
    pub seen: bool,
}

/// Who a request is from. Sellbird itself refuses to approve, send or change settings for the assistant.
#[derive(Clone, Copy, PartialEq)]
pub enum Who {
    Person,
    Assistant,
}

pub struct Call {
    pub method: &'static str,
    pub path: String,
    pub body: Option<Value>,
}

pub fn get(path: impl Into<String>) -> Call {
    Call { method: "GET", path: path.into(), body: None }
}

pub fn post(path: impl Into<String>, body: Value) -> Call {
    Call { method: "POST", path: path.into(), body: Some(body) }
}

/// A key of the locale files, and after `|` what the other program said.
pub fn told(key: &str, detail: &str) -> Fault {
    let detail = detail.trim();
    if detail.is_empty() { user(key) } else { Fault(USER_ERROR, format!("{key}|{detail}")) }
}

fn last(text: &str, n: usize) -> String {
    let chars: Vec<char> = text.trim().chars().collect();
    chars[chars.len().saturating_sub(n)..].iter().collect()
}

impl App {
    pub fn place(&self, name: &str) -> PathBuf {
        self.env().data.join("engine").join(name)
    }

    fn python(&self) -> PathBuf {
        let venv = self.place("venv");
        if cfg!(windows) { venv.join("Scripts").join("python.exe") } else { venv.join("bin").join("python") }
    }

    fn script(&self, name: &str) -> PathBuf {
        self.env().dir.join("scripts").join(name)
    }

    /// What an installation of this version of the plugin holds.
    fn wanted(&self) -> String {
        format!("{COMMIT}\n{}", fs::read_to_string(self.script("requirements.txt")).unwrap_or_default())
    }

    fn receipt(&self) -> PathBuf {
        self.place("installed.txt")
    }

    pub fn installed(&self) -> bool {
        self.receipt().exists()
    }

    fn uv(&self, args: &[&str], stdin: String, timeout: Duration) -> Out<crate::host::RunOut> {
        let args = args.iter().map(|a| a.to_string()).collect();
        self.host.run(Run { cmd: "uv", args, stdin, timeout }).map_err(|e| {
            eprintln!("uv: {e}");
            if e.contains("failed to start") { user("error.no_uv") } else if e.contains("timed out") { user("error.slow") } else { told("error.failed", &e) }
        })
    }

    fn install(&self) -> Out<()> {
        let step = |n: u8| {
            lock(&self.now).step = n;
            self.changed();
        };
        let must = |args: &[&str], minutes: u64| -> Out<()> {
            let out = self.uv(args, String::new(), Duration::from_secs(minutes * 60))?;
            if out.code == 0 { Ok(()) } else { Err(told("error.install", &last(&out.stderr, 500))) }
        };
        let (venv, python) = (self.place("venv"), self.python());
        let (venv, python) = (venv.to_string_lossy(), python.to_string_lossy());
        let (packages, build) = (self.script("requirements.txt"), self.script("build.txt"));
        let source = format!("sellbird @ https://github.com/ethanplusai/sellbird/archive/{COMMIT}.tar.gz");
        fs::create_dir_all(self.place("link")).map_err(|e| told("error.storage", &e.to_string()))?;
        let _ = fs::remove_file(self.receipt());
        step(1);
        must(&["venv", "-q", "--clear", "--python", PYTHON, &venv], 10)?;
        step(2);
        must(&["pip", "install", "-q", "--python", &python, "--require-hashes", "--only-binary", ":all:", "-r", &packages.to_string_lossy()], 20)?;
        step(3);
        must(&["pip", "install", "-q", "--python", &python, "--no-deps", "--build-constraints", &build.to_string_lossy(), &source], 10)?;
        fs::write(self.receipt(), self.wanted()).map_err(|e| told("error.storage", &e.to_string()))
    }

    /// Runs one verb of `engine.py`. What it needs, passwords too, goes through stdin.
    pub fn helper(&self, verb: &str, mut input: Value, timeout: Duration) -> Rpc {
        input["home"] = json!(self.place("home"));
        input["link"] = json!(self.place("link"));
        let (python, script) = (self.python(), self.script("engine.py"));
        let args = ["run", "-q", "--no-project", "--python", &python.to_string_lossy(), "--", "python", "-I", &script.to_string_lossy(), verb];
        let out = self.uv(&args, input.to_string(), timeout)?;
        let Ok(v) = serde_json::from_str::<Value>(&out.stdout) else {
            return Err(told("error.failed", &last(&out.stderr, 500)));
        };
        match v["trouble"].as_str() {
            Some(code) => Err(told(&format!("error.{code}"), v["detail"].as_str().unwrap_or_default())),
            None => Ok(v),
        }
    }

    fn answers(&self, who: Who, calls: Vec<Call>, in_turn: bool) -> Out<Vec<Rpc>> {
        if self.phase() != Phase::On {
            return Err(user("error.off"));
        }
        let who = if who == Who::Person { "user" } else { "agent" };
        let calls: Vec<Value> = calls.into_iter().map(|c| json!({ "method": c.method, "path": c.path, "body": c.body, "as": who })).collect();
        let n = calls.len();
        let v = self.helper("ask", json!({ "calls": calls, "in_turn": in_turn }), Duration::from_secs(100))?;
        let answers: Vec<Rpc> = v["answers"].as_array().into_iter().flatten().map(answer).collect();
        if answers.len() == n { Ok(answers) } else { Err(user("error.failed")) }
    }

    pub fn ask(&self, who: Who, calls: Vec<Call>) -> Out<Vec<Value>> {
        self.answers(who, calls, false)?.into_iter().collect()
    }

    pub fn ask_in_turn(&self, calls: Vec<Call>) -> Out<Vec<Value>> {
        self.answers(Who::Person, calls, true)?.into_iter().collect()
    }

    pub fn one(&self, who: Who, call: Call) -> Rpc {
        self.ask(who, vec![call])?.pop().ok_or_else(|| user("error.failed"))
    }

    pub fn phase(&self) -> Phase {
        lock(&self.now).phase
    }

    fn set_phase(&self, phase: Phase, error: Option<Fault>) {
        let mut now = lock(&self.now);
        now.phase = phase;
        now.error = error;
        now.step = 0;
        drop(now);
        self.changed();
    }

    /// Sellbird ends by itself when this stops changing, so it never goes on without the app.
    fn beat(&self) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        let _ = fs::write(self.place("link").join("beat"), now.as_millis().to_string());
    }

    fn running(&self) -> Value {
        fs::read(self.place("link").join("run.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null)
    }

    /// Notices that Sellbird ended on its own.
    pub fn look(&self) {
        if self.phase() != Phase::On {
            return;
        }
        let run = self.running();
        if run["state"] != "on" && self.changing.load(Ordering::SeqCst) == 0 {
            self.set_phase(Phase::Off, Some(told("error.crashed", run["detail"].as_str().unwrap_or_default())));
        }
    }

    pub fn keep_beating(self: &Arc<Self>) {
        let app = self.clone();
        thread::spawn(move || {
            loop {
                thread::sleep(BEAT);
                if matches!(app.phase(), Phase::Starting | Phase::On) {
                    app.beat();
                }
                app.look();
            }
        });
    }

    fn start_now(&self, timezone: &str) -> Out<()> {
        if fs::read_to_string(self.receipt()).ok() != Some(self.wanted()) {
            lock(&self.now).phase = Phase::Installing;
            self.install()?;
        }
        lock(&self.now).phase = Phase::Starting;
        self.beat();
        let tools = self.helper("probe", json!({}), Duration::from_secs(30))?;
        lock(&self.now).ai = Some(tools["claude"] == true || tools["codex"] == true);
        let env = self.env();
        let say = |key: &str| json!(env.texts.t(&env.lang, key, &[]));
        let mut first = Map::from_iter([
            ("channels.email.provider".to_string(), json!("smtp")),
            ("persona.tone".into(), say("company.tone_default")),
            ("compliance.opt_out_line".into(), say("company.opt_out_default")),
        ]);
        if !timezone.is_empty() {
            first.insert("usage.quiet_hours.timezone".into(), json!(timezone));
        }
        if tools["claude"] != true && tools["codex"] == true {
            first.insert("brain.provider".into(), json!("codex"));
        }
        self.helper("start", json!({ "first": first, "env": self.keys() }), Duration::from_secs(240))?;
        self.set_phase(Phase::On, None);
        self.put("on", json!(true))?;
        if self.setting("working") == true
            && let Err(e) = self.one(Who::Person, post("/api/sellbird/start", json!({})))
        {
            eprintln!("work did not go on: {}", e.1);
        }
        self.changed();
        Ok(())
    }

    /// Asks Sellbird to end. The watcher in `engine.py` does it, so this works while the app is closing too.
    pub fn leave(&self) {
        if self.phase() != Phase::Off {
            let _ = fs::write(self.place("link").join("stop"), "");
        }
    }

    fn stop_now(&self) {
        self.leave();
        let since = Instant::now();
        while self.running()["state"] == "on" && since.elapsed() < STOP_WITHIN {
            thread::sleep(Duration::from_millis(200));
        }
    }

    /// Runs `work` in the background, one after another. It ends with Sellbird on, or off with the reason.
    fn change(self: &Arc<Self>, phase: Phase, work: impl FnOnce(&App) -> Out<()> + Send + 'static) {
        self.set_phase(phase, None);
        self.changing.fetch_add(1, Ordering::SeqCst);
        let app = self.clone();
        thread::spawn(move || {
            let turn = lock(&app.turn);
            if let Err(e) = work(&app) {
                app.set_phase(Phase::Off, Some(e));
            }
            app.changing.fetch_sub(1, Ordering::SeqCst);
            drop(turn);
        });
    }

    pub fn turn_on(self: &Arc<Self>, timezone: String) {
        if self.phase() == Phase::Off {
            self.change(Phase::Starting, move |app| app.start_now(&timezone));
        }
    }

    pub fn turn_off(self: &Arc<Self>) -> Out<()> {
        self.put("on", json!(false))?;
        if self.phase() == Phase::On {
            self.change(Phase::Stopping, |app| {
                app.stop_now();
                app.set_phase(Phase::Off, None);
                Ok(())
            });
        }
        Ok(())
    }

    /// Keys reach Sellbird only when it starts.
    pub fn restart(self: &Arc<Self>) {
        if self.phase() == Phase::On {
            self.change(Phase::Starting, |app| {
                app.stop_now();
                app.start_now("")
            });
        }
    }

    pub fn begin(self: &Arc<Self>, kind: &'static str, work: impl FnOnce(&App) -> Rpc + Send + 'static) -> Out<()> {
        self.idle()?;
        *lock(&self.job) = Some(Job { kind, done: None, seen: false });
        let app = self.clone();
        thread::spawn(move || {
            let done = work(&app);
            *lock(&app.job) = Some(Job { kind, done: Some(done), seen: false });
            app.changed();
        });
        Ok(())
    }

    /// While a long job writes Sellbird's settings, nothing else does.
    pub fn idle(&self) -> Out<()> {
        match &*lock(&self.job) {
            Some(j) if j.done.is_none() => Err(user("error.busy")),
            _ => Ok(()),
        }
    }
}

/// Sellbird answers a refusal with a status, or with `success: false` or `error` in a normal answer.
fn answer(a: &Value) -> Rpc {
    let body = &a["body"];
    let said = [&body["message"], &body["error"]].into_iter().find_map(|v| v.as_str()).unwrap_or_default();
    match a["status"].as_i64() {
        Some(200) if body["success"] != false && (body["error"].is_null() || body["error"] == "") => Ok(body.clone()),
        Some(0) => Err(told("error.off", said)),
        _ => Err(told("error.sellbird", said)),
    }
}
