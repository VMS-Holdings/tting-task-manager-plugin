//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::dates::{self, Day};
use crate::host::Host;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock, s, user};
use crate::store::{self, Cert, Change, File, get};
use crate::text::Texts;
use crate::view::{Book, Prefs, REASONS};
use crate::work::{self, FILES_MAX, Reach};
use crate::{contract, db, export, files, notices, plan, reader, sample, tools, writer};
use chrono::{Local, NaiveDateTime};
use rusqlite::{Connection, TransactionBehavior};
use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

pub const TO: [&str; 5] = ["charterer", "port", "flag", "insurer", "other"];

#[derive(Default, Clone)]
pub struct Env {
    pub db: PathBuf,
    pub lang: String,
    pub config: Value,
    pub texts: Texts,
    /// Tests stand on a day of their own.
    pub now: Option<NaiveDateTime>,
}

pub struct App {
    pub host: Host,
    env: Mutex<Env>,
}

pub const METHODS: [&str; 49] = [
    "shell",
    "rev",
    "home",
    "schedule",
    "vessels",
    "vessel",
    "item",
    "certs",
    "cert",
    "cert.preview",
    "complete.preview",
    "bookings",
    "booking",
    "plan",
    "plan.advise",
    "notices",
    "settings",
    "delete.look",
    "files.view",
    "bundle.recall",
    "read.start",
    "read.look",
    "read.stop",
    "read.save",
    "vessel.save",
    "fleet.save",
    "fleet.pick",
    "cert.save",
    "item.save",
    "item.reset",
    "item.complete",
    "port.save",
    "booking.save",
    "booking.status",
    "booking.complete",
    "delete",
    "undo",
    "letter.write",
    "prep.write",
    "notices.read",
    "settings.save",
    "files.add",
    "files.put",
    "files.delete",
    "files.save",
    "bundle.make",
    "csv.make",
    "sample.load",
    "sample.clear",
];

/// The company is `"company"` or nothing.
pub fn owner(v: &Value) -> Out<Option<i64>> {
    if v.is_null() || v == "company" {
        return Ok(None);
    }
    v.as_i64().map(Some).ok_or_else(|| user("error.gone"))
}

fn id_of(args: &Value) -> i64 {
    args["id"].as_i64().unwrap_or(0)
}

pub fn numbers(v: &Value) -> Vec<i64> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_i64)
        .collect()
}

impl App {
    pub fn new(host: Host) -> Arc<Self> {
        Arc::new(App {
            host,
            env: Mutex::default(),
        })
    }

    /// For the MCP server: the same data, no app to ask. The app's language and settings were kept when it last ran.
    pub fn alone(data: PathBuf, dir: &Path) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let path = db::db_path(&data, None);
        let kept = |key: &str| {
            db::open(&path)
                .and_then(|c| db::setting(&c, key))
                .inspect_err(|e| eprintln!("storage: {e}"))
                .unwrap_or(Value::Null)
        };
        let lang = kept("lang")
            .as_str()
            .map(String::from)
            .or_else(|| crate::app_env("LANG"))
            .unwrap_or_else(|| "en".into());
        let config = kept("config");
        *lock(&app.env) = Env {
            db: path,
            lang,
            config,
            texts: Texts::load(dir),
            now: None,
        };
        app
    }

    #[cfg(test)]
    pub fn test(lang: &str) -> Arc<Self> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let app = App::new(Host::new(false));
        let name = format!("class_surveys-{}", std::process::id());
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(name).join(n.to_string());
        *lock(&app.env) = Env {
            db: dir.join("test.sqlite"),
            lang: lang.into(),
            config: json!({}),
            texts: Texts::load(Path::new(env!("CARGO_MANIFEST_DIR"))),
            now: None,
        };
        app
    }

    #[cfg(test)]
    pub fn test_on(day: &str) -> Arc<Self> {
        let app = App::test("ko");
        app.set_now(&format!("{day}T10:00:00"));
        app
    }

    #[cfg(test)]
    pub fn set_now(&self, at: &str) {
        lock(&self.env).now = Some(at.parse().expect("a day and a time"));
    }

    pub fn env(&self) -> Env {
        lock(&self.env).clone()
    }

    /// The person's own clock.
    pub fn now(&self) -> NaiveDateTime {
        lock(&self.env)
            .now
            .unwrap_or_else(|| Local::now().naive_local())
    }

    pub fn today(&self) -> Day {
        self.now().date()
    }

    pub fn db(&self) -> Out<Connection> {
        let path = lock(&self.env).db.clone();
        Ok(db::open(&path)?)
    }

    pub fn model(&self) -> String {
        lock(&self.env).config["model"]
            .as_str()
            .unwrap_or("auto")
            .to_string()
    }

    // ---------- one transaction ----------
    /// Everything a screen shows comes from the same moment.
    pub fn look<T>(&self, f: impl FnOnce(&Connection, &Book) -> Out<T>) -> Out<T> {
        let e = self.env();
        let mut c = self.db()?;
        let tx = c.transaction_with_behavior(TransactionBehavior::Deferred)?;
        let book = Book::read(&tx, self.today(), &e.texts, &e.lang)?;
        f(&tx, &book)
    }

    fn read<T>(&self, f: impl FnOnce(&Book) -> Out<T>) -> Out<T> {
        self.look(|_, b| f(b))
    }

    /// A change the person can take back. Nothing of it stays when it was refused.
    pub fn write(&self, f: impl FnOnce(&Change) -> Rpc) -> Rpc {
        let e = self.env();
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let x = Change::new(&tx, self.now(), &e.texts, &e.lang);
        let mut out = f(&x)?;
        if work::refused(&out) {
            return Ok(out);
        }
        out["undo"] = json!(x.keep()?);
        tx.commit()?;
        Ok(out)
    }

    /// A change that is not one of the person's records, so there is nothing to take back.
    pub fn edit<T>(&self, f: impl FnOnce(&Change) -> Out<T>) -> Out<T> {
        let e = self.env();
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let out = f(&Change::new(&tx, self.now(), &e.texts, &e.lang))?;
        tx.commit()?;
        Ok(out)
    }

    /// The answer of a change that never happens.
    fn attempt(&self, f: impl FnOnce(&Change) -> Rpc) -> Rpc {
        let e = self.env();
        let mut c = self.db()?;
        let tx = c.transaction()?;
        f(&Change::new(&tx, self.now(), &e.texts, &e.lang))
    }

    // ---------- the app ----------
    fn keep(&self) -> Out<()> {
        let e = self.env();
        let c = self.db()?;
        db::put_setting(&c, "lang", &json!(e.lang))?;
        db::put_setting(&c, "config", &e.config)?;
        Ok(())
    }

    fn activate(&self, h: &Value) -> Rpc {
        {
            let mut e = lock(&self.env);
            let data = PathBuf::from(
                h["data_dir"]
                    .as_str()
                    .ok_or(Fault(-32602, "host.data_dir is required".into()))?,
            );
            e.db = db::db_path(&data, h["db_path"].as_str());
            e.lang = h["lang"].as_str().unwrap_or("en").into();
            e.config = h["config"].clone();
            e.texts = Texts::load(
                &h["dir"]
                    .as_str()
                    .map_or_else(crate::plugin_dir, PathBuf::from),
            );
        }
        self.keep()?;
        // What could still be taken back ended with the last run, and with it the files it would have needed.
        let kept = self.edit(|x| {
            x.c.execute("DELETE FROM undo", [])?;
            Ok(store::rows::<File>(x.c, "", [])?
                .into_iter()
                .map(|f| f.path)
                .collect::<Vec<_>>())
        })?;
        files::sweep(self, &kept);
        let mut out = contract::all();
        for (k, v) in [
            ("methods", json!(METHODS.as_slice())),
            ("tick", json!(true)),
            ("page", json!(false)),
            ("events", json!(false)),
        ] {
            out[k] = v;
        }
        Ok(out)
    }

    // ---------- files ----------
    /// Copies files to where certificates keep theirs, before the data is held for writing.
    fn keep_files(&self, list: &Value) -> Rpc {
        let list = list.as_array().map_or(&[][..], |l| l);
        if list.len() > FILES_MAX {
            return Err(user("bad.file_many"));
        }
        let mut out = vec![];
        for f in list {
            let (path, name) = (s(f, "path"), s(f, "name"));
            let name = if name.is_empty() {
                path.rsplit(['/', '\\'])
                    .next()
                    .unwrap_or_default()
                    .to_string()
            } else {
                name
            };
            let (path, size) = files::keep(self, &path, &name)?;
            out.push(json!({ "path": path, "name": files::safe_name(&name), "size": size }));
        }
        Ok(json!(out))
    }

    /// `args` with the files of its new certificates in place.
    pub fn with_files(&self, args: &Value) -> Rpc {
        let mut args = args.clone();
        let one = |cert: &mut Value| -> Out<()> {
            if cert["files"].is_array() {
                cert["files"] = self.keep_files(&cert["files"])?;
            }
            Ok(())
        };
        if args["cert"].is_object() {
            one(&mut args["cert"])?;
        }
        for i in args["items"].as_array_mut().into_iter().flatten() {
            if i["cert"].is_object() {
                one(&mut i["cert"])?;
            }
        }
        Ok(args)
    }

    fn file(&self, id: i64) -> Out<File> {
        get::<File>(&self.db()?, id)?.ok_or_else(|| user("error.gone"))
    }

    /// `ids` in the order to show. Remembers them for the next time something goes to the same place.
    pub fn bundle(&self, args: &Value) -> Rpc {
        let ids = numbers(&args["ids"]);
        let to = TO.into_iter().find(|t| args["to"] == *t).unwrap_or("other");
        let (recipient, title) = (
            clip(&s(args, "recipient"), 80),
            clip(&s(args, "title"), 120),
        );
        let certs = self.read(|b| Ok(b.cert_rows(&ids)))?;
        if certs.is_empty() {
            return Err(user("error.gone"));
        }
        let out = export::bundle(self, &certs, to, &recipient, &title)?;
        let picked: Vec<&Value> = certs.iter().map(|c| &c["id"]).collect();
        let kept = json!({ "certs": picked, "recipient": recipient, "title": title });
        db::put_setting(&self.db()?, &format!("bundle:{to}"), &kept)?;
        Ok(out)
    }

    /// What last went to a place, without certificates that are gone.
    pub fn packed(c: &Connection, b: &Book, to: &str) -> Rpc {
        let kept = db::setting(c, &format!("bundle:{to}"))?;
        let mut certs = numbers(&kept["certs"]);
        certs.retain(|id| b.certs.contains_key(id));
        Ok(
            json!({ "certs": certs, "recipient": s(&kept, "recipient"), "title": s(&kept, "title") }),
        )
    }

    pub fn csv(&self, args: &Value) -> Rpc {
        let certs = self.read(|b| Ok(b.cert_rows(&numbers(&args["ids"]))))?;
        if certs.is_empty() {
            return Err(user("error.gone"));
        }
        export::csv(self, &certs)
    }

    // ---------- settings ----------
    pub fn save_settings(&self, args: &Value) -> Rpc {
        let wrong = self.edit(|x| {
            let mut wrong: Vec<Value> = vec![];
            let mut no = |field: &str, key: &str| {
                wrong.push(json!({ "field": field, "key": key }));
            };
            let mut p = Prefs::read(x.c)?;
            let known = |id: i64| Ok::<_, Fault>(get::<store::Fleet>(x.c, id)?.is_some());
            for (k, v) in args.as_object().into_iter().flatten() {
                match k.as_str() {
                    "soon" => match v.as_i64().filter(|n| (1..=180).contains(n)) {
                        Some(n) => p.soon = n,
                        None => no(k, "bad.soon"),
                    },
                    "notify" => match v.as_bool() {
                        Some(on) => p.notify = on,
                        None => no(k, "bad.choice"),
                    },
                    "before" => {
                        let list = v.as_array().map_or(&[][..], |l| l);
                        let mut days: Vec<i64> = list
                            .iter()
                            .filter_map(Value::as_i64)
                            .filter(|n| (1..=365).contains(n))
                            .collect();
                        let whole = v.is_array() && days.len() == list.len();
                        days.sort_unstable_by(|a, b| b.cmp(a));
                        days.dedup();
                        if whole && days.len() <= 8 {
                            p.before = days;
                        } else {
                            no(k, "bad.before");
                        }
                    }
                    "at" => match v.as_str().filter(|t| work::is_time(t)) {
                        Some(t) => p.at = t.into(),
                        None => no(k, "bad.time"),
                    },
                    "fleet" => match v.as_i64() {
                        None if v.is_null() => p.fleet = None,
                        Some(id) if known(id)? => p.fleet = Some(id),
                        _ => no(k, "bad.choice"),
                    },
                    "company" => match v.as_str().map(str::trim) {
                        Some(n) if n.chars().count() <= 80 => p.company = n.into(),
                        Some(_) => no(k, "bad.too_long"),
                        None => no(k, "bad.choice"),
                    },
                    k => {
                        // `editing.send` adds `id`, `rev` and `sure` to everything it sends.
                        let Some(why) = REASONS.into_iter().find(|r| *r == k) else {
                            continue;
                        };
                        match v.as_bool() {
                            Some(on) => {
                                p.off.retain(|r| *r != why);
                                if !on {
                                    p.off.push(why);
                                }
                            }
                            None => no(k, "bad.choice"),
                        }
                    }
                }
            }
            if wrong.is_empty() {
                db::put_setting(x.c, "prefs", &p.json())?;
                db::bump(x.c)?;
            }
            Ok(wrong)
        })?;
        Ok(if wrong.is_empty() {
            json!({ "ok": true })
        } else {
            json!({ "bad": wrong })
        })
    }

    // ---------- what the screen can ask for ----------
    pub fn call(self: &Arc<Self>, name: &str, args: &Value) -> Rpc {
        let args = fields(args);
        let id = id_of(args);
        match name {
            "shell" => {
                notices::check(self)?;
                self.look(|c, b| Ok(b.shell(notices::unread(c, b)?)))
            }
            "rev" => {
                Ok(json!({ "rev": db::rev(&self.db()?)?, "today": dates::write(self.today()) }))
            }
            "home" => self.read(|b| Ok(b.home(b.picked))),
            "schedule" => self.read(|b| Ok(b.schedule(b.picked))),
            "vessels" => self.read(|b| {
                let list = b.vessels_in(&b.scope(b.picked));
                Ok(json!({ "rows": list.iter().map(|v| b.vessel_row(v)).collect::<Vec<_>>() }))
            }),
            "vessel" => self.read(|b| b.vessel(owner(&args["id"])?)),
            "item" => self.read(|b| b.item(id)),
            "certs" => self.read(|b| {
                let list = b.certs_in(&b.scope(b.picked), args["old"] == true);
                Ok(json!({ "rows": list.iter().map(|c| b.cert_json(c)).collect::<Vec<_>>() }))
            }),
            "cert" => self.read(|b| b.cert(id)),
            "cert.preview" => self.attempt(|x| work::cert_preview(x, args)),
            "complete.preview" => self.attempt(|x| work::complete_preview(x, args)),
            "bookings" => self.read(|b| {
                let list = b.bookings_in(&b.scope(b.picked));
                Ok(json!({ "rows": list.iter().map(|k| b.booking_json(k)).collect::<Vec<_>>() }))
            }),
            "booking" => self.read(|b| {
                b.bookings
                    .get(&id)
                    .map(|k| b.booking_full(k))
                    .ok_or_else(|| user("error.gone"))
            }),
            "plan" => self.read(|b| plan::json(b, owner(&args["vessel"])?)),
            "plan.advise" => {
                let got = self.read(|b| plan::json(b, owner(&args["vessel"])?))?;
                Ok(writer::advise(
                    self,
                    &got,
                    got["vessel"]["note"].as_str().unwrap_or_default(),
                ))
            }
            "notices" => self.look(|c, b| Ok(json!({ "rows": notices::list(c, b)? }))),
            "settings" => self.read(|b| Ok(b.prefs.json())),
            "delete.look" => self.read(|b| Ok(Reach::of(b, &s(args, "what"), &[id])?.json(b))),
            "files.view" => Ok(json!({ "data": files::view(self, &self.file(id)?.path)? })),
            "bundle.recall" => self.look(|c, b| {
                Self::packed(
                    c,
                    b,
                    TO.into_iter().find(|t| args["to"] == *t).unwrap_or("other"),
                )
            }),
            "read.start" => reader::start(self, args),
            "read.look" => reader::look(self, args),
            "read.stop" => reader::stop(self, args),
            "read.save" => {
                let list = args["rows"].as_array().map_or(&[][..], |r| r);
                if list.is_empty() {
                    return Err(user("error.nothing"));
                }
                let kept = if args["attach"] == true {
                    self.keep_files(&args["files"])?
                } else {
                    json!([])
                };
                self.write(|x| {
                    work::read_save(x, &reader::check(x.c, x.texts, x.lang, list)?, &kept)
                })
            }
            "vessel.save" => self.write(|x| work::vessel(x, args)),
            "fleet.save" => self.write(|x| work::fleet(x, args)),
            "fleet.pick" => self.edit(|x| {
                if !args["id"].is_null() && get::<store::Fleet>(x.c, id)?.is_none() {
                    return Err(user("error.gone"));
                }
                db::put_setting(x.c, "fleet", &args["id"])?;
                db::bump(x.c)?;
                Ok(json!({ "ok": true }))
            }),
            "cert.save" => self.write(|x| work::cert(x, args)),
            "item.save" => self.write(|x| work::item(x, args)),
            "item.reset" => self.write(|x| work::item_reset(x, args)),
            "item.complete" => {
                let args = self.with_files(args)?;
                self.write(|x| work::complete(x, &args))
            }
            "port.save" => self.write(|x| work::port(x, args)),
            "booking.save" => self.write(|x| work::booking(x, args)),
            "booking.status" => self.write(|x| work::booking_status(x, args)),
            "booking.complete" => {
                let args = self.with_files(args)?;
                self.write(|x| work::booking_complete(x, &args))
            }
            "delete" => self.write(|x| work::delete(x, args)),
            "undo" => self.edit(|x| store::undo(x.c, id).map(|()| json!({ "ok": true }))),
            "letter.write" => {
                let facts = self.read(|b| b.facts(&args["draft"]))?;
                Ok(writer::letter(
                    self,
                    &facts,
                    args["lang"].as_str().unwrap_or("en"),
                ))
            }
            "prep.write" => {
                let facts = self.read(|b| b.facts(&args["draft"]))?;
                Ok(writer::prep(self, &facts))
            }
            "notices.read" => self.edit(|x| notices::read_all(x.c).map(|()| json!({ "ok": true }))),
            "settings.save" => self.save_settings(args),
            "files.add" => {
                let cert = args["cert"].as_i64().unwrap_or(0);
                if get::<Cert>(&self.db()?, cert)?.is_none() {
                    return Err(user("error.gone"));
                }
                let kept = self.keep_files(&args["files"])?;
                self.write(|x| {
                    work::attach(x, cert, &kept)?;
                    Ok(json!({ "files": x.book()?.files_json(cert) }))
                })
            }
            "files.put" => files::put(self, args),
            "files.delete" => self.write(|x| {
                get::<File>(x.c, id)?.ok_or_else(|| user("error.gone"))?;
                x.delete("cert_files", id)?;
                Ok(json!({ "id": id }))
            }),
            "files.save" => {
                let f = self.file(id)?;
                Ok(json!({ "file": files::out(self, &f.path, &f.name)? }))
            }
            "bundle.make" => self.bundle(args),
            "csv.make" => self.csv(args),
            "sample.load" => self.write(sample::load),
            "sample.clear" => self.write(sample::clear),
            _ => Err(Fault(NOT_FOUND, format!("method not found: {name}"))),
        }
    }

    pub fn handle(self: &Arc<Self>, method: &str, p: &Value) -> Rpc {
        let name = p["name"].as_str().unwrap_or_default();
        match method {
            "activate" => self.activate(&p["host"]),
            "call" => self.call(p["method"].as_str().unwrap_or_default(), &p["args"]),
            "tool" => tools::call(self, name, &p["args"], p.get("stamp"), false),
            "tool_card" => tools::card(self, name, &p["args"], p["lang"].as_str().unwrap_or("en")),
            "config_changed" => {
                lock(&self.env).config = p["config"].clone();
                self.keep().map(|()| Value::Null)
            }
            "lang_changed" => {
                lock(&self.env).lang = p["lang"].as_str().unwrap_or("en").into();
                self.keep().map(|()| Value::Null)
            }
            "tick" => notices::check(self).map(|()| Value::Null),
            "page" => Ok(Value::Null),
            _ => Err(Fault(NOT_FOUND, format!("method not found: {method}"))),
        }
    }
}

pub fn clip(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// Fields can be read from and put into these; into a list or a word they could not.
pub fn fields(args: &Value) -> &Value {
    static NONE: Value = Value::Null;
    if args.is_object() { args } else { &NONE }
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
            let result = std::panic::catch_unwind(run)
                .unwrap_or_else(|_| Err(Fault(USER_ERROR, "error.failed".into())));
            if let Some(id) = msg.get("id") {
                app.host.send(&response(id.clone(), result));
            }
        });
    }
}
