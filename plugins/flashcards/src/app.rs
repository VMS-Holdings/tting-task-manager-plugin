//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::host::Host;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock, s};
use crate::store::{self, Filter};
use crate::study::{self, Said, Start};
use crate::text::Texts;
use crate::{ai, day, db, make, rules, sample, stats, tools};
use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// Cards sent to the screen at once.
const SHOWN: usize = 200;
/// An answer that waits longer for the model than this is open again.
const GRADING: Duration = Duration::from_secs(45);

/// One moment for a whole call, so a change at midnight does not split it.
pub struct Now {
    pub date: NaiveDate,
    pub ms: i64,
    day: String,
}

impl Now {
    pub fn day(&self) -> &str {
        &self.day
    }
}

#[derive(Default, Clone)]
pub struct Env {
    pub db: PathBuf,
    pub lang: String,
    pub config: Value,
    pub texts: Texts,
    /// Another day in place of today, for the tests.
    pub today: Option<NaiveDate>,
}

pub struct App {
    pub host: Host,
    env: Mutex<Env>,
    grading: Mutex<HashMap<i64, Instant>>,
    /// The making of cards that runs in this process.
    run: Mutex<String>,
}

pub const METHODS: &[&str] = &[
    "state", "rev", "decks.add", "decks.update", "decks.delete", "deck", "cards.add", "cards.get", "cards.update", "cards.move", "cards.delete",
    "stats", "make.state", "make.draft", "make.start", "make.split", "make.stop", "make.target", "make.update", "make.choose", "make.save", "make.discard",
    "study.options", "study.start", "study.state", "study.answer", "study.grade", "study.verdict", "study.next", "study.end", "sample.load", "sample.clear",
];

impl App {
    pub fn new(host: Host) -> Arc<Self> {
        Arc::new(App { host, env: Mutex::default(), grading: Mutex::default(), run: Mutex::default() })
    }

    /// For the MCP server: the same data, no app to ask. The app's language and settings were kept when it last ran.
    pub fn alone(data: PathBuf, dir: &Path) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let path = db::db_path(&data, None);
        let kept = |key: &str| db::open(&path).ok().and_then(|c| db::setting(&c, key).ok()).unwrap_or(Value::Null);
        let lang = kept("lang").as_str().map(String::from).or_else(|| crate::app_env("LANG")).unwrap_or_else(|| "en".into());
        let config = kept("config");
        *lock(&app.env) = Env { db: path, lang, config, texts: Texts::load(dir), today: None };
        app
    }

    #[cfg(test)]
    pub fn test(lang: &str, today: &str) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let db = std::env::temp_dir().join(format!("flashcards-{}", db::batch())).join("test.sqlite");
        *lock(&app.env) = Env { db, lang: lang.into(), config: json!({}), texts: Texts::load(Path::new(env!("CARGO_MANIFEST_DIR"))), today: day::read(today) };
        app
    }

    #[cfg(test)]
    pub fn set_today(&self, date: &str) {
        lock(&self.env).today = day::read(date);
    }

    pub fn env(&self) -> Env {
        lock(&self.env).clone()
    }

    pub fn db(&self) -> Out<Connection> {
        let path = lock(&self.env).db.clone();
        Ok(db::open(&path)?)
    }

    pub fn now(&self) -> Now {
        let date = lock(&self.env).today.unwrap_or_else(day::today);
        Now { date, ms: day::now_ms(), day: day::write(date) }
    }

    pub fn model(&self) -> String {
        lock(&self.env).config["model"].as_str().unwrap_or("auto").to_string()
    }

    fn batch_size(&self) -> usize {
        let v = lock(&self.env).config["batch_size"].clone();
        v.as_u64().or_else(|| v.as_str()?.parse().ok()).filter(|n| (1..=100).contains(n)).unwrap_or(10) as usize
    }

    /// A text in the language of the screen.
    pub fn say(&self, key: &str) -> String {
        let e = lock(&self.env);
        e.texts.t(&e.lang, key, &[])
    }

    /// The same, and nothing when there is no such text.
    pub fn say_or_empty(&self, key: &str) -> String {
        Some(self.say(key)).filter(|t| t != key).unwrap_or_default()
    }

    pub fn set_run(&self, id: &str) {
        *lock(&self.run) = id.into();
    }

    pub fn grading(&self) -> HashSet<i64> {
        let mut g = lock(&self.grading);
        g.retain(|_, since| since.elapsed() < GRADING);
        g.keys().copied().collect()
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
        let run = lock(&self.run).clone();
        // The app was closed while a text was being read.
        let _ = self.write(|c| {
            if make::job(c)?["id"] != json!(run) {
                make::stop(c)?;
            }
            Ok(Value::Null)
        });
        Ok(json!({ "methods": METHODS, "tick": false, "page": false, "events": false, "tools": tools::list(false),
            "asks": tools::asking(), "left_out": tools::left_out(), "data": tools::data() }))
    }

    /// One change in one transaction.
    pub fn write(&self, work: impl FnOnce(&Connection) -> Rpc) -> Rpc {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let out = work(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    fn state(&self) -> Rpc {
        let (c, now) = (self.db()?, self.now());
        let decks = store::decks(&c, &now)?;
        let tomorrow = day::write(day::plus(now.date, 1));
        let next: Option<String> = db::one(&c, "SELECT min(due) FROM cards WHERE due > ?1", [now.day()], |r| r.get(0))?.flatten();
        let on = |date: &str| db::count(&c, "SELECT count(*) FROM cards WHERE due = ?1", [date]);
        let (seen, decided, right) = stats::on(&c, now.day(), None)?;
        let options = db::setting(&c, "study")?;
        let job = make::job(&c)?;
        Ok(json!({
            "rev": db::rev(&c)?, "today": now.day(), "sample": sample::is_on(&c)?, "cards": decks.iter().map(|d| d.cards).sum::<i64>(),
            "due": decks.iter().map(|d| d.due).sum::<i64>(), "tomorrow": on(&tomorrow)?, "next": next.map(|d| on(&d).map(|n| json!({ "date": d, "n": n }))).transpose()?,
            "seen": seen, "right": rules::percent(right, decided), "decks": decks.iter().map(store::Deck::json).collect::<Vec<_>>(),
            "direction": options["direction"].as_str().unwrap_or("forward"), "method": options["method"].as_str().unwrap_or("write"),
            "study": study::session(&c)?.map(|s| s.brief()),
            "make": { "state": job["state"].as_str().unwrap_or("idle"), "done": job["done"].as_i64().unwrap_or(0), "total": job["total"].as_i64().unwrap_or(0), "rows": make::rows(&c)?.len() },
        }))
    }

    pub fn study(&self, c: &Connection) -> Rpc {
        study::json(c, &self.now(), &self.grading())
    }

    pub fn answer_json(&self, c: &Connection, id: i64) -> Rpc {
        study::get(c, id)?.json(c, self.grading().contains(&id))
    }

    /// `source`, `deck`, `direction` and `method`; what is missing is as it was picked last.
    pub fn start(&self, args: &Value) -> Rpc {
        let now = self.now();
        self.write(|c| {
            let kept = if args["source"] == "wrong" { study::session(c)?.map(|s| json!({ "direction": s.direction, "method": s.method })) } else { None };
            let kept = kept.map_or_else(|| db::setting(c, "study"), Ok)?;
            let pick = |k: &str| args[k].as_str().or(kept[k].as_str()).unwrap_or_default().to_string();
            let (source, direction, method) = (s(args, "source"), pick("direction"), pick("method"));
            study::start(c, &now, &Start { source: &source, deck: args["deck"].as_i64(), direction: &direction, method: &method, size: self.batch_size() })?;
            self.study(c)
        })
    }

    /// The id of the answer, and whether the model has to look at it.
    pub fn answer(&self, card: i64, said: &Said) -> Out<(i64, bool)> {
        let now = self.now();
        let mut out = (0, false);
        self.write(|c| {
            out = study::answer(c, &now, card, said)?;
            Ok(Value::Null)
        })?;
        if out.1 {
            lock(&self.grading).insert(out.0, Instant::now());
        }
        Ok(out)
    }

    /// Asks the model about an answer that is still open. Without an answer of the model it stays open.
    pub fn grade(&self, id: i64) -> Rpc {
        let c = self.db()?;
        let a = study::get(&c, id)?;
        if a.verdict.is_none() && a.method == "write" && a.direction == "forward" {
            lock(&self.grading).insert(id, Instant::now());
            let card = store::card(&c, a.card)?;
            let kind = store::kind_of(&c, card.deck)?;
            // The model takes its time: nothing stays open meanwhile.
            drop(c);
            let (model, lang) = (self.model(), self.env().lang);
            let said = ai::grade(&self.host, &ai::Ask { model: &model, lang: &lang, kind: &kind }, [&card.front, &card.back, &card.example], &a.said);
            lock(&self.grading).remove(&id);
            match said {
                Ok(g) => {
                    self.write(|c| study::graded(c, id, &g).map(|_| Value::Null))?;
                }
                Err(e) => {
                    eprintln!("model: {e}");
                    self.write(|c| Ok(db::bump(c).map(|_| Value::Null)?))?;
                }
            }
        }
        self.answer_json(&self.db()?, id)
    }

    pub fn verdict(&self, id: i64, verdict: &str) -> Rpc {
        let verdict = if verdict == "right" { "right" } else { "wrong" };
        self.write(|c| {
            study::decide(c, id, verdict, "person")?;
            self.answer_json(c, id)
        })
    }

    fn make(self: &Arc<Self>, name: &str, args: &Value) -> Rpc {
        let text = args["text"].as_str().unwrap_or_default();
        let (kind, level, replace) = (s(args, "kind"), s(args, "level"), args["replace"] == true);
        let full = |c: &Connection| make::json(c, self);
        match name {
            "make.state" => full(&self.db()?),
            "make.start" => make::start(self, text, &kind, &level, replace),
            "make.split" => self.write(|c| {
                let level = if level.is_empty() { db::setting(c, "draft")?["level"].as_str().unwrap_or_default().to_string() } else { level };
                make::split(c, text, &kind, &level, replace)
            }),
            "make.draft" => self.write(|c| make::set_draft(c, text, &kind, &level).map(|_| Value::Null)),
            "make.stop" => self.write(|c| make::stop(c).map(|_| Value::Null)),
            "make.target" => self.write(|c| {
                make::set_target(c, args["deck"].as_i64(), args["name"].as_str())?;
                full(c)
            }),
            "make.update" => self.write(|c| Ok(make::update(c, store::id(&args["id"], "error.no_card")?, args)?.json())),
            "make.choose" => self.write(|c| {
                make::choose(c, args["chosen"] == true)?;
                full(c)
            }),
            "make.save" => self.write(|c| make::save(c, &self.now(), self, None, false)),
            "make.discard" => self.write(|c| {
                make::stop(c)?;
                make::discard(c).map(|_| Value::Null)
            }),
            _ => Err(Fault(NOT_FOUND, format!("method not found: {name}"))),
        }
    }

    fn cards(&self, name: &str, args: &Value) -> Rpc {
        let now = self.now();
        let ids = store::ids(&args["ids"]);
        let duplicates = args["allow_duplicates"] == true;
        let deck = || store::id(&args["deck"], "error.no_deck");
        match name {
            "cards.get" => Ok(store::card(&self.db()?, store::id(&args["id"], "error.no_card")?)?.json(&now)),
            "cards.add" => self.write(|c| {
                let rows = args["rows"].as_array().cloned().unwrap_or_default();
                let (ids, left) = store::add_cards(c, &now, deck()?, &rows, duplicates)?;
                Ok(json!({ "ids": ids, "duplicates": left }))
            }),
            "cards.update" => self.write(|c| Ok(store::update_card(c, store::id(&args["id"], "error.no_card")?, args)?.json(&now))),
            "cards.move" => self.write(|c| {
                let (n, left) = store::move_cards(c, &ids, deck()?, duplicates)?;
                Ok(json!({ "n": n, "duplicates": left }))
            }),
            _ => self.write(|c| {
                let (n, answers) = store::delete_cards(c, &ids)?;
                Ok(json!({ "n": n, "answers": answers }))
            }),
        }
    }

    pub fn call(self: &Arc<Self>, name: &str, args: &Value) -> Rpc {
        let now = self.now();
        let id = |missing: &str| store::id(&args["id"], missing);
        match name {
            "state" => self.state(),
            "rev" => Ok(json!({ "rev": db::rev(&self.db()?)?, "today": now.day() })),
            "decks.add" => self.write(|c| Ok(json!({ "id": store::add_deck(c, &now, &s(args, "name"), &s(args, "kind"), false)? }))),
            "decks.update" => self.write(|c| {
                store::update_deck(c, id("error.no_deck")?, args["name"].as_str(), args["kind"].as_str())?;
                Ok(json!({ "id": args["id"] }))
            }),
            "decks.delete" => self.write(|c| {
                let (cards, answers) = store::delete_deck(c, id("error.no_deck")?)?;
                Ok(json!({ "cards": cards, "answers": answers }))
            }),
            "deck" => {
                let c = self.db()?;
                let deck = store::deck(&c, &now, id("error.no_deck")?)?;
                let f = Filter { deck: Some(deck.id), find: s(args, "find"), sort: s(args, "sort"), ..Filter::default() };
                let (cards, found) = store::cards(&c, &now, &f, args["most"].as_u64().map_or(SHOWN, |n| n as usize))?;
                Ok(json!({ "deck": deck.json(), "found": found, "cards": cards.iter().map(|x| x.json(&now)).collect::<Vec<_>>() }))
            }
            _ if name.starts_with("cards.") && METHODS.contains(&name) => self.cards(name, args),
            "stats" => stats::json(&self.db()?, &now, args["deck"].as_i64()),
            _ if name.starts_with("make.") => self.make(name, args),
            "study.options" => self.write(|c| study::set_options(c, &s(args, "direction"), &s(args, "method")).map(|_| Value::Null)),
            "study.start" => self.start(args),
            "study.state" => self.study(&self.db()?),
            "study.answer" => {
                let said = match (args["verdict"].as_str(), args["said"].as_str()) {
                    (Some(v), _) => Said::Self_(v),
                    (_, Some(w)) if args["dunno"] != true => Said::Words(w),
                    _ => Said::Dunno,
                };
                let (id, ask_ai) = self.answer(store::id(&args["card"], "error.no_card")?, &said)?;
                let c = self.db()?;
                let mut answer = self.answer_json(&c, id)?;
                answer["ask_ai"] = json!(ask_ai);
                Ok(json!({ "answer": answer, "study": self.study(&c)? }))
            }
            "study.grade" => self.grade(id("error.no_card")?),
            "study.verdict" => self.verdict(id("error.no_card")?, &s(args, "verdict")),
            "study.next" => self.write(|c| {
                study::next(c)?;
                self.study(c)
            }),
            "study.end" => self.write(|c| study::end(c).map(|_| Value::Null)),
            "sample.load" => self.write(|c| Ok(json!({ "added": sample::load(c, &now, self)? }))),
            "sample.clear" => self.write(|c| sample::clear(c).map(|_| Value::Null)),
            _ => Err(Fault(NOT_FOUND, format!("method not found: {name}"))),
        }
    }

    pub fn handle(self: &Arc<Self>, method: &str, p: &Value) -> Rpc {
        match method {
            "activate" => self.activate(&p["host"]),
            "call" => self.call(p["method"].as_str().unwrap_or_default(), &p["args"]),
            "tool" => tools::call(self, p["name"].as_str().unwrap_or_default(), &p["args"], p.get("stamp"), false),
            "tool_card" => tools::card_for(self, p["name"].as_str().unwrap_or_default(), &p["args"], p["lang"].as_str().unwrap_or("en")),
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
