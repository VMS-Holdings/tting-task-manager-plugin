//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::board::{Board, items};
use crate::ctx::{Cal, Ctx, clip, fits, iso, lines, needed};
use crate::day::{self, Off};
use crate::draft::{self, Draft};
use crate::edit::{self, Acts, Did, GOAL_MAX, NAME_MAX};
use crate::fix::{self, SAY_MAX};
use crate::host::Host;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock, user};
use crate::text::Texts;
use crate::{copy, db, job, plan, sample, state, tools};
use rusqlite::{Connection, TransactionBehavior};
use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::thread;

const REVISE_MAX: usize = 500;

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
    /// For work that goes on after a call has returned.
    me: Weak<App>,
}

pub const METHODS: [&str; 48] = [
    "state", "rev", "look", "project.add", "project.set", "project.delete", "person.add", "person.set", "person.delete", "label.add", "label.set", "label.delete", "stage.add", "stage.set", "stage.move", "stage.delete", "task.add", "task.set", "task.move", "task.archive", "task.restore", "task.delete", "archive.empty", "check.add", "check.set", "check.move", "check.delete", "shift.preview", "undo", "plan.start", "plan.stop", "job.close", "draft.save", "draft.revise", "draft.back", "draft.discard", "draft.start", "fix.start", "fix.count", "fix.apply", "fix.close", "slide", "band.hide", "sample.load", "sample.clear", "rest.set", "copy.status", "copy.table",
];

impl App {
    pub fn new(host: Host) -> Arc<Self> {
        Arc::new_cyclic(|me| App { host, env: Mutex::default(), me: me.clone() })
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
        let db = {
            static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!("project_board-{}-{n}", std::process::id()));
            // Left by an earlier run with the same process id.
            let _ = std::fs::remove_dir_all(&dir);
            dir.join("test.sqlite")
        };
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
        self.write(|c| Ok(json!(job::give_up(c)?)))?;
        Ok(json!({ "methods": METHODS[..], "tick": false, "page": false, "events": false, "tools": tools::list(false) }))
    }

    pub fn ctx(&self, c: &Connection) -> Out<Ctx> {
        let e = self.env();
        let off = match db::setting(c, "off")? {
            Value::Null => vec![0, 6],
            v => items(&v).filter_map(Value::as_u64).map(|d| d as u32).collect(),
        };
        Ok(Ctx { cal: Cal { today: day::today(), off: Off(off) }, lang: e.lang, texts: e.texts })
    }

    /// Reads everything as it is at one moment: a tool may change the file between two lines.
    pub fn read<T>(&self, work: impl FnOnce(&Connection, &Ctx) -> Out<T>) -> Out<T> {
        let mut c = self.db()?;
        c.set_transaction_behavior(TransactionBehavior::Deferred);
        let tx = c.transaction()?;
        work(&tx, &self.ctx(&tx)?)
    }

    /// One change in one transaction.
    pub fn write(&self, work: impl FnOnce(&Connection) -> Rpc) -> Rpc {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let out = work(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    /// One change of the project that `id` of `table` belongs to.
    fn edit(&self, table: &str, id: &Value, back: bool, work: impl FnOnce(&mut Board, &Cal, &mut Acts) -> Out<()>) -> Rpc {
        let id = id.as_i64().ok_or_else(|| user("error.gone"))?;
        self.write(|c| {
            let ctx = self.ctx(c)?;
            let project = edit::project_of(c, table, id)?;
            Ok(edit::edit(c, &ctx, project, back, |b, acts| work(b, &ctx.cal, acts))?.json())
        })
    }

    /// A change of tasks of one project.
    fn tasks(&self, ids: &Value, back: bool, work: impl FnOnce(&mut Board, &Cal, &[i64], &mut Acts) -> Out<()>) -> Rpc {
        let ids: Vec<i64> = items(ids).filter_map(Value::as_i64).collect();
        self.edit("tasks", &json!(ids.first()), back, |b, cal, acts| work(b, cal, &ids, acts))
    }

    /// Something that is no change of a project and cannot be undone.
    fn plain(&self, work: impl FnOnce(&Connection, &Ctx) -> Out<Vec<i64>>) -> Rpc {
        self.write(|c| Ok(edit::result(None, &[], 0, &work(c, &self.ctx(c)?)?)))
    }

    fn add_project(&self, args: &Value) -> Rpc {
        self.plain(|c, ctx| {
            let b = edit::new_project(c, ctx, args)?;
            edit::finish_new(c, &b)?;
            state::look(c, Some(b.id), Some("board"))?;
            Ok(vec![b.id])
        })
    }

    /// Folding is no change of the project: it cannot be undone and does not end the way back.
    fn set_stage(&self, args: &Value) -> Rpc {
        let id = num(args, "id");
        let out = self.edit("stages", &args["id"], true, |b, _, _| if args["name"].is_null() { Ok(()) } else { edit::rename_stage(b, id, &args["name"]) })?;
        if let Some(folded) = args["folded"].as_bool() {
            self.plain(|c, _| {
                c.execute("UPDATE stages SET folded = ?2 WHERE id = ?1", (id, folded))?;
                db::bump(c)?;
                Ok(vec![])
            })?;
        }
        Ok(out)
    }

    fn move_task(&self, args: &Value) -> Rpc {
        self.tasks(&args["ids"], true, |b, cal, ids, acts| match args["by"].as_i64() {
            Some(by) => ids.iter().try_for_each(|id| edit::nudge_task(b, *id, by)),
            None => edit::move_tasks(b, cal, ids, args["stage"].as_i64(), args["above"].as_i64(), acts),
        })
    }

    /// Days nobody works: any but all seven.
    pub fn set_rest(&self, c: &Connection, off: &Value) -> Out<()> {
        let mut days: Vec<u64> = items(off).filter_map(Value::as_u64).filter(|d| *d < 7).collect();
        days.sort_unstable();
        days.dedup();
        if days.len() > 6 {
            return Err(user("error.days_off"));
        }
        db::put_setting(c, "off", &json!(days))?;
        c.execute("DELETE FROM undo", [])?;
        Ok(db::bump(c)?)
    }

    // ---------- the AI ----------

    fn go(&self, ctx: Ctx, n: i64, work: impl FnOnce(&job::Run) -> Option<job::Save> + Send + 'static) {
        if let Some(me) = self.me.upgrade() {
            job::go(me, ctx, n, work);
        }
    }

    fn start_plan(&self, args: &Value) -> Rpc {
        let goal = needed(lines(&args["goal"], GOAL_MAX)?, "error.goal_needed")?;
        let name = crate::ctx::line(&args["name"], NAME_MAX)?;
        let people = edit::people_in(&args["people"])?;
        let mut began = None;
        let out = self.plain(|c, ctx| {
            job::free(c)?;
            edit::room(c)?;
            let (start, due) = draft::days(ctx, args)?;
            let form = json!({ "goal": goal, "start": day::write(start), "due": due.map(day::write), "people": args["people"].as_str().unwrap_or_default(), "name": name });
            db::put_setting(c, "form", &form)?;
            let first = clip(goal.lines().next().unwrap_or_default(), NAME_MAX);
            let base = Draft { name: if name.is_empty() { first } else { name.clone() }, goal: goal.clone(), start, due, people: people.clone(), items: vec![] };
            began = Some((ctx.clone(), job::begin(c, "plan", None)?, base));
            Ok(vec![])
        })?;
        if let Some((ctx, n, base)) = began {
            let named = !name.is_empty();
            self.go(ctx, n, move |run| plan::make(run, &base, named));
        }
        Ok(out)
    }

    fn revise(&self, args: &Value) -> Rpc {
        let say = needed(lines(&args["say"], REVISE_MAX)?, "error.say_needed")?;
        let mut began = None;
        let out = self.plain(|c, ctx| {
            let (now, _) = draft::need(c)?;
            began = Some((ctx.clone(), job::begin(c, "revise", None)?, now));
            Ok(vec![])
        })?;
        if let Some((ctx, n, now)) = began {
            self.go(ctx, n, move |run| plan::revise(run, &now, &say));
        }
        Ok(out)
    }

    fn start_fix(&self, args: &Value) -> Rpc {
        let say = fits(crate::ctx::squeeze(args["say"].as_str().unwrap_or_default()), SAY_MAX)?;
        let mut began = None;
        let out = self.plain(|c, ctx| {
            let b = Board::load(c, num(args, "project"))?;
            fix::need_dates(&b)?;
            began = Some((ctx.clone(), job::begin(c, "fix", Some(b.id))?, b));
            Ok(vec![])
        })?;
        if let Some((ctx, n, b)) = began {
            self.go(ctx, n, move |run| fix::suggest(run, &b, &say));
        }
        Ok(out)
    }

    /// The draft may not change under the AI that is changing it.
    fn draft_free(c: &Connection) -> Out<()> {
        if job::running(c)?.is_some_and(|j| j["kind"] == "revise") { Err(user("error.busy")) } else { Ok(()) }
    }

    fn apply_fix(&self, args: &Value) -> Rpc {
        let mut end = (Value::Null, Value::Null);
        let mut out = self.edit("projects", &args["project"], true, |b, cal, _| {
            if b.offer.is_null() || fix::stale(b, cal) {
                return Err(user("error.stale"));
            }
            let picked = fix::picked(&b.offer, Some(&args["on"]));
            let n = fix::count(b, cal, &picked);
            end = (iso(n.was), iso(n.now));
            fix::apply(b, cal, &picked)
        })?;
        (out["was"], out["now"]) = end;
        Ok(out)
    }

    pub fn call(&self, name: &str, args: &Value) -> Rpc {
        let id = num(args, "id");
        match name {
            "state" => self.read(state::all),
            "rev" => Ok(json!({ "rev": db::rev(&self.db()?)?, "today": day::write(day::today()) })),
            "look" => self.write(|c| {
                state::look(c, args["project"].as_i64(), args["tab"].as_str())?;
                Ok(json!({}))
            }),

            "project.add" => self.add_project(args),
            "project.set" => self.edit("projects", &args["id"], true, |b, _, _| edit::set_project(b, args)),
            "project.delete" => self.plain(|c, _| sample::delete_project(c, id).map(|()| vec![])),
            "person.add" => self.edit("projects", &args["project"], true, |b, _, acts| edit::add_person(b, args, acts)),
            "person.set" => self.edit("people", &args["id"], true, |b, _, _| edit::set_person(b, id, args)),
            "person.delete" => self.edit("people", &args["id"], true, |b, _, _| edit::delete_person(b, id)),
            "label.add" => self.edit("projects", &args["project"], true, |b, _, acts| edit::add_label(b, args, acts)),
            "label.set" => self.edit("labels", &args["id"], true, |b, _, _| edit::set_label(b, id, args)),
            "label.delete" => self.edit("labels", &args["id"], true, |b, _, _| edit::delete_label(b, id)),
            "stage.add" => self.edit("projects", &args["project"], true, |b, _, acts| edit::add_stage(b, args, acts)),
            "stage.set" => self.set_stage(args),
            "stage.move" => self.edit("stages", &args["id"], true, |b, _, _| edit::move_stage(b, id, num(args, "by"))),
            "stage.delete" => self.edit("stages", &args["id"], true, |b, cal, _| edit::delete_stage(b, cal, id, args["to"].as_i64())),

            "task.add" => self.edit("projects", &args["project"], true, |b, cal, acts| edit::add_tasks(b, cal, &args["rows"], acts)),
            "task.set" => self.edit("tasks", &args["id"], true, |b, cal, acts| edit::set_task(b, cal, id, args, acts)),
            "task.move" => self.move_task(args),
            "task.archive" => self.tasks(&args["ids"], true, |b, cal, ids, _| edit::archive_tasks(b, cal, ids)),
            "task.restore" => self.tasks(&args["ids"], true, |b, _, ids, _| edit::restore_tasks(b, ids)),
            "task.delete" => self.tasks(&args["ids"], false, |b, _, ids, _| edit::delete_tasks(b, ids)),
            "archive.empty" => self.edit("projects", &args["project"], false, |b, _, _| {
                let ids: Vec<i64> = b.tasks.iter().filter(|t| !t.live()).map(|t| t.id).collect();
                edit::delete_tasks(b, &ids)
            }),
            "check.add" => self.edit("tasks", &args["task"], true, |b, _, acts| edit::add_check(b, num(args, "task"), &args["texts"], acts)),
            "check.set" => self.edit("checks", &args["id"], true, |b, _, _| edit::set_check(b, id, args)),
            "check.move" => self.edit("checks", &args["id"], true, |b, _, _| edit::move_check(b, id, num(args, "by"))),
            "check.delete" => self.edit("checks", &args["id"], true, |b, _, _| edit::delete_check(b, id)),
            "shift.preview" => self.read(|c, ctx| edit::preview(&Board::load(c, edit::project_of(c, "tasks", id)?)?, ctx, id, &args["start"], &args["due"])),
            "undo" => self.write(|c| edit::undo(c, args["id"].as_i64()).map(|d: Did| d.json())),

            "plan.start" => self.start_plan(args),
            "plan.stop" => self.plain(|c, _| job::clear(c).map(|()| vec![])),
            "job.close" => self.plain(|c, _| job::close(c).map(|()| vec![])),
            "draft.save" => self.write(|c| {
                Self::draft_free(c)?;
                let (now, was) = draft::need(c)?;
                draft::put(c, &now.save(args)?, was.as_ref())?;
                draft::view(c, &self.ctx(c)?)
            }),
            "draft.revise" => self.revise(args),
            "draft.back" => self.plain(|c, _| {
                Self::draft_free(c)?;
                let was = draft::need(c)?.1.ok_or_else(|| user("error.undo_gone"))?;
                draft::put(c, &was, None).map(|()| vec![])
            }),
            "draft.discard" => self.plain(|c, _| {
                if Self::draft_free(c).is_err() {
                    job::clear(c)?;
                }
                draft::discard(c).map(|()| vec![])
            }),
            "draft.start" => self.plain(|c, ctx| {
                Self::draft_free(c)?;
                let b = draft::start(c, ctx, &draft::need(c)?.0)?;
                draft::discard(c)?;
                // The goal has become a project: the next one begins on an empty page.
                db::put_setting(c, "form", &Value::Null)?;
                state::look(c, Some(b.id), Some("timeline"))?;
                Ok(vec![b.id])
            }),

            "fix.start" => self.start_fix(args),
            "fix.count" => self.read(|c, ctx| {
                let b = Board::load(c, num(args, "project"))?;
                Ok(fix::count(&b, &ctx.cal, &fix::picked(&b.offer, Some(&args["on"]))).json())
            }),
            "fix.apply" => self.apply_fix(args),
            "fix.close" => self.edit("projects", &args["project"], true, |b, _, _| {
                b.offer = Value::Null;
                Ok(())
            }),
            "slide" => self.edit("projects", &args["project"], true, |b, cal, _| fix::apply(b, cal, &[])),

            "band.hide" => self.plain(|c, ctx| {
                let mut all = Some(db::setting(c, "band")?).filter(Value::is_object).unwrap_or_else(|| json!({}));
                all[edit::project_of(c, "projects", num(args, "project"))?.to_string()] = json!(day::write(ctx.cal.today));
                db::put_setting(c, "band", &all)?;
                db::bump(c)?;
                Ok(vec![])
            }),
            "sample.load" => self.plain(|c, ctx| {
                let id = sample::load(c, ctx)?;
                state::look(c, Some(id), Some("timeline"))?;
                Ok(vec![id])
            }),
            "sample.clear" => self.plain(|c, _| sample::clear(c).map(|()| vec![])),
            "rest.set" => self.plain(|c, _| self.set_rest(c, &args["off"]).map(|()| vec![])),
            "copy.status" | "copy.table" => self.read(|c, ctx| {
                let b = Board::load(c, num(args, "project"))?;
                Ok(json!({ "text": if name == "copy.status" { copy::status(&b, ctx) } else { copy::table(&b, ctx) } }))
            }),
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

fn num(args: &Value, k: &str) -> i64 {
    args[k].as_i64().unwrap_or_default()
}

fn response(id: Value, result: Rpc) -> Value {
    match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(Fault(code, message)) => {
            json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
        }
    }
}

/// Each request runs on its own thread, so a slow answer of the model does not hold up the screen.
pub fn serve() {
    let app = App::new(Host::new(true));
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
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
