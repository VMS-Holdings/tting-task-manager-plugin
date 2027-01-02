//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::board::{self, Book};
use crate::draft::{self, Job};
use crate::host::Host;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock, s as word, user};
use crate::store::{self, Done, Stop, Store, list};
use crate::text::Texts;
use crate::{day, db, exchange, posting, sample, tools};
use chrono::NaiveDateTime;
use rusqlite::{Connection, TransactionBehavior};
use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

/// Material the search beside an answer shows.
const MATERIALS: usize = 30;
/// A text too long to read is still kept, so that the person can shorten it.
const PASTE_TOP: usize = 200_000;
const EXTRA_TOP: usize = 300;
const PICKED_EXPERIENCES: usize = 10;
const PICKED_ANSWERS: usize = 3;
/// The app gives up on a call after 120 seconds.
const WORK_SECONDS: u64 = 110;

#[derive(Default, Clone)]
pub struct Env {
    pub db: PathBuf,
    pub lang: String,
    pub config: Value,
    pub texts: Texts,
    /// Another moment in place of now, for pictures and checks.
    pub now: Option<NaiveDateTime>,
}

/// Work of the model that is going on: its number, and what the screen is told of it.
type Slot = Mutex<Option<(u64, Value)>>;

/// Takes its work out of the slot when it ends in any way, unless newer work has taken the place.
struct Running<'a> {
    slot: &'a Slot,
    token: u64,
}

impl<'a> Running<'a> {
    fn begin(slot: &'a Slot, shown: Value, alone: bool) -> Option<Self> {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let mut held = lock(slot);
        if alone && held.is_some() {
            return None;
        }
        let token = SEQ.fetch_add(1, Ordering::Relaxed) + 1;
        *held = Some((token, shown));
        Some(Running { slot, token })
    }

    fn wanted(&self) -> bool {
        lock(self.slot).as_ref().is_some_and(|(token, _)| *token == self.token)
    }

    /// Keeps the result unless the work was stopped. A stop cannot come in between.
    fn finish(self, keep: impl FnOnce() -> Rpc) -> Rpc {
        let mut held = lock(self.slot);
        if held.as_ref().is_none_or(|(token, _)| *token != self.token) {
            return Ok(json!({ "stopped": true }));
        }
        let out = keep();
        *held = None;
        drop(held);
        out
    }
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        let mut held = lock(self.slot);
        if held.as_ref().is_some_and(|(token, _)| *token == self.token) {
            *held = None;
        }
    }
}

pub struct App {
    pub host: Host,
    env: Mutex<Env>,
    reading: Slot,
    drafting: Slot,
}

pub const METHODS: [&str; 49] = [
    "state", "rev", "clock.set", "card.get", "card.add", "cards.save", "cards.undo", "card.update", "card.stage", "card.unstage", "card.trash", "card.restore", "card.copy",
    "trash.list", "trash.purge", "question.add", "question.update", "question.move", "question.delete", "questions.find", "answer.save", "answer.keep", "answer.history",
    "answer.restore", "event.add", "event.update", "event.delete", "event.restore", "experience.add", "experience.split", "experience.update", "experience.append",
    "experience.delete", "experience.restore", "materials", "draft.get", "draft.write", "draft.stop", "draft.use", "draft.unuse", "draft.drop", "read", "read.stop", "read.sample",
    "paste.save", "sample.load", "sample.clear", "careers.read", "careers.take",
];

impl App {
    pub fn new(host: Host) -> Arc<Self> {
        Arc::new(App { host, env: Mutex::default(), reading: Mutex::default(), drafting: Mutex::default() })
    }

    /// For the MCP server: the same data, no app to ask. The app's language and settings were kept when it last ran.
    pub fn alone(data: PathBuf, dir: &Path) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let path = db::db_path(&data, None);
        let kept = |key: &str| db::open(&path).ok().and_then(|c| db::setting(&c, key).ok()).unwrap_or(Value::Null);
        let lang = kept("lang").as_str().map(String::from).or_else(|| crate::app_env("LANG")).unwrap_or_else(|| "en".into());
        let config = kept("config");
        *lock(&app.env) = Env { db: path, lang, config, texts: Texts::load(dir), now: None };
        app
    }

    #[cfg(test)]
    pub fn test(lang: &str) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let db = std::env::temp_dir().join(format!("job_applications-{}", day::batch())).join("test.sqlite");
        let texts = Texts::load(Path::new(env!("CARGO_MANIFEST_DIR")));
        *lock(&app.env) = Env { db, lang: lang.into(), config: json!({}), texts, now: day::read_moment("2026-12-29T13:00") };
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

    /// Whether the widgets, which others can see, name the companies.
    fn names(&self) -> bool {
        lock(&self.env).config["widget_company"] == true
    }

    pub fn now(&self) -> NaiveDateTime {
        let set = lock(&self.env).now;
        set.unwrap_or_else(day::now)
    }

    pub fn now_word(&self) -> String {
        let e = self.env();
        e.texts.t(&e.lang, "exp.now", &[])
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
        let methods = [&METHODS[..], &tools::GIVES[..]].concat();
        let mut told = tools::contract();
        for (k, v) in [("methods", json!(methods)), ("tick", json!(false)), ("page", json!(false)), ("events", json!(false)), ("tools", json!(tools::list(false)))] {
            told[k] = v;
        }
        Ok(told)
    }

    /// One change in one transaction. A `Stop` of either kind changes nothing.
    pub fn write(&self, work: impl FnOnce(&Store) -> Done<Value>) -> Rpc {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let out = replied(work(&Store { c: &tx, now: self.now() }))?;
        if let Ok(v) = out {
            tx.commit()?;
            return Ok(v);
        }
        Ok(out.unwrap_or_else(|v| v))
    }

    /// Reads that all see the same moment of the data.
    pub fn look(&self, work: impl FnOnce(&Store) -> Done<Value>) -> Rpc {
        let mut c = self.db()?;
        let tx = c.transaction_with_behavior(TransactionBehavior::Deferred)?;
        Ok(replied(work(&Store { c: &tx, now: self.now() }))?.unwrap_or_else(|v| v))
    }

    /// Removes what has been in the trash too long.
    pub fn expire(&self) -> Out<()> {
        let old = |s: &Store| Ok(json!(s.expired()?));
        if self.look(old)? != json!([]) {
            self.write(|s| Ok(json!(s.erase(&s.expired()?)?)))?;
        }
        Ok(())
    }

    fn drafting(&self) -> Value {
        lock(&self.drafting).as_ref().map_or(Value::Null, |(_, shown)| shown.clone())
    }

    fn state(&self, args: &Value) -> Rpc {
        self.expire()?;
        let (drafting, reading) = (self.drafting(), lock(&self.reading).is_some());
        self.look(|s| {
            let mut v = Book::read(s)?.view(&word(args, "season"), &word(args, "q"));
            let (experiences, trash, paste) = (s.experiences()?, s.trashed()?.len(), db::setting(s.c, "paste")?);
            let (cards, own) = sample::count(s)?;
            v["empty"] = json!(v["total"] == 0 && experiences.is_empty() && trash == 0);
            v["rev"] = json!(db::rev(s.c)?);
            v["now"] = json!(s.now.format("%Y-%m-%dT%H:%M").to_string());
            v["today"] = json!(day::write(s.now.date()));
            v["sample"] = json!({ "cards": cards, "experiences": own });
            v["trash"] = json!(trash);
            v["names"] = json!(self.names());
            v["experiences"] = experiences.iter().map(store::Experience::json).collect();
            v["paste"] = json!({ "text": paste["text"].as_str().unwrap_or_default(), "open": paste["open"] == true, "preview": paste["preview"], "running": reading });
            v["drafting"] = drafting;
            Ok(v)
        })
    }

    /// Asks the app's model for as long as the whole work may take, and no more once the work was stopped.
    fn ask(&self, running: &Running) -> impl Fn(&str, &Value, &Value, u64) -> Result<Value, String> {
        let (since, model) = (Instant::now(), self.model());
        move |system, input, schema, seconds| {
            let left = WORK_SECONDS.saturating_sub(since.elapsed().as_secs());
            if left == 0 || !running.wanted() {
                return Err("no time left".into());
            }
            self.host.model_json(&model, system, input, schema, seconds.min(left))
        }
    }

    /// Reads a posting into a preview, which is kept: it is there when the person comes back.
    fn read(&self, args: &Value) -> Rpc {
        let text = args["text"].as_str().unwrap_or_default();
        if text.trim().is_empty() {
            return Err(user("error.nothing"));
        }
        if text.chars().count() > posting::TEXT_TOP {
            return Err(user("error.too_long"));
        }
        let running = Running::begin(&self.reading, json!(true), false).ok_or_else(|| user("error.busy"))?;
        let mut kept: Vec<posting::Kept> = vec![];
        self.write(|s| {
            kept = s.cards()?.into_iter().map(|c| (c.id, c.company, c.role)).collect();
            db::put_setting(s.c, "paste", &json!({ "text": text, "open": true, "preview": null }))?;
            Ok(json!(db::bump(s.c)?))
        })?;
        let made = posting::read(text, &self.env().lang, self.now(), &kept, &self.ask(&running));
        running.finish(|| {
            let preview = made?;
            self.write(|s| {
                let mut paste = db::setting(s.c, "paste")?;
                if !paste.is_object() {
                    paste = json!({ "text": text, "open": true });
                }
                paste["preview"] = if list(&preview, "cards").is_empty() { Value::Null } else { preview.clone() };
                db::put_setting(s.c, "paste", &paste)?;
                db::bump(s.c)?;
                Ok(json!({ "preview": preview }))
            })
        })
    }

    /// What a draft is written from, or the answer to give when it cannot be.
    fn job(&self, s: &Store, id: i64, args: &Value) -> Done<Job> {
        let (q, card) = s.question(id)?;
        let fit = match args["kind"].as_str() {
            Some("fit") => true,
            Some("new") | None => false,
            _ => return Err(user("error.failed").into()),
        };
        let mut job = Job { fit, company: card.company, role: card.role, wants: card.wants, question: q.text, most: q.most, unit: q.unit, spaces: q.spaces, answer: q.answer, ..Job::default() };
        job.companies = s.cards()?.into_iter().filter(|c| c.id != card.id).map(|c| c.company).collect();
        job.extra = word(args, "extra").chars().take(EXTRA_TOP).collect();
        if fit {
            return match job.most {
                None => Err(user("error.no_limit").into()),
                Some(_) if job.answer.trim().is_empty() => Err(user("error.nothing").into()),
                Some(_) => Ok(job),
            };
        }
        job.experiences = s.experiences()?.iter().map(board::for_draft).collect();
        job.olds = board::olds(s, Some(card.id))?.into_iter().map(|(_, o)| o).collect();
        let (near, near_olds) = draft::choose(&job.question, &job.wants, &job.experiences, &job.olds);
        let picked = |k: &str, near: Vec<i64>| if args[k].is_array() { store::ids(&args[k]) } else { near };
        let (experiences, olds) = (picked("experiences", near), picked("answers", near_olds));
        if experiences.len() > PICKED_EXPERIENCES || olds.len() > PICKED_ANSWERS {
            return Err(user("error.too_many").into());
        }
        job.experiences.retain(|e| experiences.contains(&e.id));
        job.olds.retain(|o| olds.contains(&o.id));
        if job.experiences.is_empty() && job.olds.is_empty() {
            return Err(Stop::Reply(json!({ "need": "experience" })));
        }
        Ok(job)
    }

    fn write_draft(&self, args: &Value) -> Rpc {
        let id = args["question_id"].as_i64().unwrap_or(0);
        let mut job = None;
        let refused = self.look(|s| {
            job = Some(self.job(s, id, args)?);
            Ok(Value::Null)
        })?;
        let Some(job) = job else { return Ok(refused) };
        let kind = if job.fit { "fit" } else { "new" };
        let running = Running::begin(&self.drafting, json!({ "question_id": id, "kind": kind }), true).ok_or_else(|| user("error.busy"))?;
        let made = draft::write(&job, &self.env().lang, &self.ask(&running));
        running.finish(|| {
            let Ok(made) = made else { return Ok(json!({ "failed": true })) };
            self.write(|s| {
                if db::count(s.c, "SELECT count(*) FROM questions WHERE id = ?1", [id])? == 0 {
                    return Err(Stop::Reply(json!({ "gone": "deleted" })));
                }
                s.put_draft(id, &named(&job, kind, made, &day::write_moment(s.now)))?;
                match s.question(id) {
                    Ok((q, _)) => Ok(json!({ "draft": board::draft(s, &q)? })),
                    Err(Stop::Reply(gone)) => Ok(gone),
                    Err(e) => Err(e),
                }
            })
        })
    }

    pub fn call(&self, name: &str, args: &Value) -> Rpc {
        self.answer(name, args).map_err(|f| Fault(f.0, store::key_of(&f).into()))
    }

    fn answer(&self, name: &str, args: &Value) -> Rpc {
        let of = |k: &str| args[k].as_i64().unwrap_or(0);
        let (id, all) = (of("id"), store::ids(&args["ids"]));
        let n = |n: usize| Ok(json!({ "n": n }));
        let nothing = |()| json!({});
        match name {
            "state" => self.state(args),
            "rev" => {
                let (drafting, reading) = (self.drafting(), lock(&self.reading).is_some());
                Ok(json!({ "rev": db::rev(&self.db()?)?, "today": day::write(self.now().date()), "drafting": drafting, "reading": reading, "names": self.names() }))
            }
            "clock.set" => {
                let now = args["now"].as_str().map(|s| day::read_moment(s).ok_or_else(|| user("error.date"))).transpose()?;
                lock(&self.env).now = now;
                Ok(Value::Null)
            }
            "card.get" => self.look(|s| Ok(json!({ "card": board::full(s, id)? }))),
            "card.add" => self.write(|s| Ok(json!({ "id": s.add_card(&args["card"], None)? }))),
            "cards.save" => self.write(|s| {
                let saved = s.save_cards(list(args, "cards"), args["source"].as_str().unwrap_or_default(), args["allow_same"] == true)?;
                db::forget(s.c, "paste")?;
                Ok(saved)
            }),
            "cards.undo" => self.write(|s| n(s.undo(&word(args, "batch"))?)),
            "card.update" => self.write(|s| {
                s.update_card(id, args)?;
                Ok(json!({ "card": board::full(s, id)? }))
            }),
            "card.stage" => self.write(|s| s.set_stage(id, args["from"].as_str(), args["to"].as_str().unwrap_or_default())),
            "card.unstage" => self.write(|s| s.unset_stage(id, args["stage"].as_str().unwrap_or_default(), &args["was"]).map(nothing)),
            "card.trash" => self.write(|s| n(s.trash(&all)?)),
            "card.restore" => self.write(|s| n(s.restore(&all)?)),
            "card.copy" => {
                let e = self.env();
                self.look(|s| Ok(json!({ "text": board::copy(s, id, &e.texts, &e.lang)? })))
            }
            "trash.list" => {
                self.expire()?;
                self.look(|s| Ok(json!({ "cards": board::trash(s)? })))
            }
            "trash.purge" => self.write(|s| {
                let ids = if args["all"] == true { s.trashed()?.iter().map(|c| c.id).collect() } else { all };
                n(s.purge(&ids)?)
            }),
            "question.add" => self.write(|s| Ok(json!({ "ids": s.add_questions(of("card_id"), list(args, "questions"))? }))),
            "question.update" => self.write(|s| {
                s.update_question(id, args)?;
                Ok(json!({ "question": board::question(s, id)? }))
            }),
            "question.move" => self.write(|s| s.move_question(id, of("by")).map(nothing)),
            "question.delete" => self.write(|s| s.delete_question(id).map(nothing)),
            "questions.find" => Ok(json!({ "questions": posting::questions(args["text"].as_str().unwrap_or_default(), &self.env().lang) })),
            "answer.save" => self.write(|s| {
                let kept = s.save_answer(args)?;
                Ok(json!({ "question": board::question(s, id)?, "kept": kept }))
            }),
            "answer.keep" => self.write(|s| s.keep_answer(id, &args["text"]).map(|_| json!({}))),
            "answer.history" => self.look(|s| Ok(json!({ "rows": s.history(id)? }))),
            "answer.restore" => self.write(|s| {
                s.restore_answer(id, of("history_id"))?;
                Ok(json!({ "question": board::question(s, id)? }))
            }),
            "event.add" => self.write(|s| Ok(json!({ "id": s.add_event(of("card_id"), &args["event"])? }))),
            "event.update" => self.write(|s| {
                s.update_event(id, args)?;
                Ok(json!({ "event": board::event(s, id)? }))
            }),
            "event.delete" => self.write(|s| Ok(json!({ "removed": s.delete_event(id)? }))),
            "event.restore" => self.write(|s| s.restore_event(&args["removed"]).map(nothing)),
            "experience.add" => self.write(|s| Ok(json!({ "ids": s.add_experiences(list(args, "rows"))? }))),
            "experience.split" => Ok(json!({ "rows": store::split(args["text"].as_str().unwrap_or_default()) })),
            "experience.update" => self.write(|s| {
                s.update_experience(id, args)?;
                Ok(json!({ "experience": s.experience(id)?.json() }))
            }),
            "experience.append" => self.write(|s| {
                s.append_experience(id, args["text"].as_str().unwrap_or_default())?;
                Ok(json!({ "experience": s.experience(id)?.json() }))
            }),
            "experience.delete" => self.write(|s| Ok(json!({ "removed": s.delete_experiences(&all)? }))),
            "experience.restore" => self.write(|s| n(s.restore_experiences(list(args, "removed"))?)),
            "careers.read" => exchange::careers(self),
            "careers.take" => self.write(|s| Ok(json!({ "ids": exchange::take(s, &self.now_word(), list(args, "ids"))? }))),
            "materials" => self.look(|s| Ok(json!({ "rows": board::materials(s, args["question_id"].as_i64(), &word(args, "q"), MATERIALS)? }))),
            "draft.get" => self.look(|s| board::draft_desk(s, of("question_id"))),
            "draft.write" => self.write_draft(args),
            "draft.stop" => {
                *lock(&self.drafting) = None;
                Ok(json!({}))
            }
            "draft.use" => self.write(|s| {
                let undo = s.use_draft(of("question_id"), args["how"] == "append")?;
                Ok(json!({ "question": board::question(s, of("question_id"))?, "undo": undo }))
            }),
            "draft.unuse" => self.write(|s| {
                s.unuse_draft(of("question_id"), &args["undo"])?;
                Ok(json!({ "question": board::question(s, of("question_id"))? }))
            }),
            "draft.drop" => self.write(|s| Ok(s.drop_draft(of("question_id")).map(nothing)?)),
            "read" => self.read(args),
            "read.stop" => {
                *lock(&self.reading) = None;
                Ok(json!({}))
            }
            "read.sample" => {
                let e = self.env();
                Ok(json!({ "text": posting::sample(&e.texts, &e.lang, self.now()) }))
            }
            "paste.save" => {
                let text = args["text"].as_str().unwrap_or_default();
                if text.chars().count() > PASTE_TOP {
                    return Err(user("error.too_long"));
                }
                db::put_setting(&self.db()?, "paste", &json!({ "text": text, "open": args["open"] == true, "preview": args["preview"] }))?;
                Ok(json!({}))
            }
            "sample.load" => {
                let e = self.env();
                self.write(|s| Ok(json!({ "added": sample::load(s, &e.texts, &e.lang, args["only"] == "experiences")? })))
            }
            "sample.clear" => self.write(|s| n(sample::clear(s)?)),
            _ if tools::GIVES.contains(&name) => tools::call(self, name, args, None, false),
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

/// `Err` holds the answer of a change that did not happen.
fn replied(done: Done<Value>) -> Out<Result<Value, Value>> {
    match done {
        Ok(v) => Ok(Ok(v)),
        Err(Stop::Reply(v)) => Ok(Err(v)),
        Err(Stop::Fault(f)) => Err(f),
    }
}

/// A draft as it is kept: with the names of what it was written from, and the question it was written for.
fn named(job: &Job, kind: &str, mut made: Value, at: &str) -> Value {
    let title = |id: &Value| job.experiences.iter().find(|e| *id == e.id).map(|e| e.title.clone());
    let company = |id: &Value| job.olds.iter().find(|o| *id == o.id).map(|o| o.company.clone());
    for p in made["paragraphs"].as_array_mut().into_iter().flatten() {
        for u in p["uses"].as_array_mut().into_iter().flatten() {
            u["name"] = json!(if u["type"] == "answer" { company(&u["id"]) } else { title(&u["id"]) });
        }
    }
    for a in made["asks"].as_array_mut().into_iter().flatten() {
        a["title"] = json!(title(&a["experience_id"]));
    }
    json!({ "kind": kind, "by": made["by"], "paragraphs": made["paragraphs"], "asks": made["asks"], "at": at,
        "question": job.question, "limit": { "limit": job.most, "unit": job.unit, "spaces": job.spaces } })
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
