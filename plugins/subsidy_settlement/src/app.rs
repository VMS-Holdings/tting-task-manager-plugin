//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::ai::{self, Ask};
use crate::budget::{self, Budget};
use crate::checks::{self, Book};
use crate::expense::{self, Expense, Saved};
use crate::host::Host;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, bad, ids, lock, pick, s, strings, user};
use crate::text::{Say, Texts};
use crate::{calc, db, export, files, import, parse, project, report, review, sample, tools, util};
use rusqlite::{Connection, Transaction, TransactionBehavior, params};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Default, Clone)]
pub struct Env {
    /// The plugin's folder for files; the database may stand elsewhere.
    pub data: PathBuf,
    pub db: PathBuf,
    pub lang: String,
    pub config: Value,
    pub texts: Arc<Texts>,
}

impl Env {
    pub fn say(&self) -> Say<'_> {
        Say { texts: &self.texts, lang: &self.lang }
    }
}

pub struct App {
    pub host: Host,
    env: Mutex<Env>,
}

pub const METHODS: &[&str] = &[
    "adds", "ai.answer", "ai.budget", "ai.columns", "ai.expenses", "ai.items", "ai.look", "ai.look_mark", "ai.pair", "ai.pair_save", "ai.review", "ai.rules", "brief", "budget", "budget.delete", "budget.save", "change.delete", "change.preview", "change.save", "changes", "check", "checklist", "checklist.save", "evidences", "expense", "expense.delete", "expense.preview", "expense.restore", "expense.save", "expense.split_vat", "expense.state", "expenses", "export", "file.data", "file.delete", "file.edit", "file.export", "file.look", "file.put", "file.take", "files", "finding.act", "finding.reopen", "import", "import.add", "import.clear", "import.edit", "import.map", "import.pick", "import.read", "import.remove", "import.save", "project.delete", "project.open", "project.save", "refund.delete", "refund.restore", "refund.save", "refunds", "report", "rev", "review.answer", "review.save", "reviews", "rule.confirm", "rule.save", "rules", "sample.clear", "sample.load", "settle.save", "state", "std", "undo", "vendors", "view.keep",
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
        *lock(&app.env) = Env { data, db: path, lang, config, texts: Arc::new(Texts::load(dir)) };
        app
    }

    #[cfg(test)]
    pub fn test(lang: &str) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let data = std::env::temp_dir().join(format!("subsidy_settlement-{}", util::batch()));
        *lock(&app.env) = Env { db: data.join("test.sqlite"), data, lang: lang.into(), config: json!({}), texts: Arc::new(Texts::load(Path::new(env!("CARGO_MANIFEST_DIR")))) };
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
            e.texts = Arc::new(Texts::load(&h["dir"].as_str().map_or_else(crate::plugin_dir, PathBuf::from)));
            e.data = data;
        }
        self.keep();
        let e = self.env();
        if let Err(e) = self.db().and_then(|c| files::sweep(&c, &e.data)) {
            eprintln!("tidying up: {}", e.1);
        }
        let mut out = tools::contract();
        (out["methods"], out["tick"], out["page"], out["events"]) = (json!(METHODS), json!(false), json!(false), json!(false));
        Ok(out)
    }

    /// One change in one transaction. Nothing is kept when it comes to an answer the person has to settle first.
    pub fn write(&self, counts: bool, work: impl FnOnce(&Connection) -> Rpc) -> Rpc {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let out = work(&tx)?;
        if ["conflict", "gone", "ask"].iter().any(|k| !out[*k].is_null()) {
            return Ok(out);
        }
        if counts {
            db::bump(&tx)?;
        }
        tx.commit()?;
        Ok(out)
    }

    /// Reads that belong together see one state of the file, and hold up no writer.
    pub fn read<T>(&self, work: impl FnOnce(&Connection) -> Out<T>) -> Out<T> {
        let c = self.db()?;
        let tx = Transaction::new_unchecked(&c, TransactionBehavior::Deferred)?;
        work(&tx)
    }

    pub fn call(&self, name: &str, args: &Value) -> Rpc {
        if !METHODS.contains(&name) {
            return Err(Fault(NOT_FOUND, format!("method not found: {name}")));
        }
        let e = self.env();
        if name.starts_with("ai.") && !matches!(name, "ai.pair_save" | "ai.look_mark") {
            return self.think(&e, name, args);
        }
        if let Some(answer) = self.read(|c| look(c, &e, name, args))? {
            return Ok(answer);
        }
        // Looking around, handing over files and filling the table for bulk entry change nothing others show.
        let quiet = matches!(name, "view.keep" | "file.take" | "file.put") || (name.starts_with("import.") && name != "import.save");
        self.write(!quiet, |c| change(c, &e, name, args))
    }

    /// The model is asked with no transaction open: first everything is read, and what is kept is written afterwards.
    fn think(&self, e: &Env, name: &str, args: &Value) -> Rpc {
        let say = e.say();
        let ask = Ask { host: &self.host, model: self.model(), lang: e.lang.clone(), texts: &e.texts };
        let given = || self.read(|c| text_of(c, &e.data, args));
        let book = || self.read(|c| Book::load(c, budget::load(c, args)?));
        match name {
            "ai.expenses" => {
                let text = given()?;
                let b = self.read(|c| budget::load(c, args))?;
                let mut out = ai::expenses(&ask, &text, &b.project.start, &b.project.end);
                let items = out["items"].as_array().into_iter().flatten().map(|x| draft(&b, x)).collect::<Out<Vec<_>>>()?;
                out["items"] = json!(items);
                Ok(out)
            }
            "ai.items" => suggest(&ask, &book()?, args),
            "ai.rules" => {
                let text = given()?;
                let (now, items) = self.read(|c| checks::for_reading(c, &budget::load(c, args)?, say))?;
                Ok(ai::rules(&ask, &text, &now, &items))
            }
            "ai.budget" => {
                let text = given()?;
                // Only a sheet has cells of its own; a table inside a text is found while reading it.
                let rows = if args["text"].is_null() { self.read(|c| files::rows_of(c, &e.data, &args["file_id"])).map(|x| x.1).unwrap_or_default() } else { vec![] };
                Ok(ai::budget(&ask, &text, &rows, &budget::std_json(say)))
            }
            "ai.columns" => {
                let ((titles, samples), cols, project) = self.read(|c| {
                    let p = project::asked(c, args)?;
                    Ok((import::sheet(c, p.id)?, import::cols(&p, say), p.id))
                })?;
                let found = ai::columns(&ask, &titles, &samples, &cols);
                let map: serde_json::Map<String, Value> = found.iter().enumerate().filter(|(_, col)| !col.is_empty()).map(|(i, col)| (i.to_string(), json!(col))).collect();
                self.write(false, |c| {
                    // Another table may have been read while the model was thinking.
                    if import::sheet(c, project)?.0 != titles {
                        return Err(user("error.changed"));
                    }
                    import::map(c, &budget::load(c, &json!({ "project": project }))?, &json!({ "map": map }), say)
                })
            }
            "ai.pair" => {
                let book = book()?;
                let files = self.read(|c| {
                    let one = |id: i64| Ok(files::get(c, id)?.map(|(f, _)| json!({ "file_id": id, "name": f.name, "text": files::text_of(c, &e.data, &json!(id)).map(|x| x.1).unwrap_or_default() })));
                    ids(&args["file_ids"]).into_iter().filter_map(|id| one(id).transpose()).collect::<Out<Vec<Value>>>()
                })?;
                let expenses: Vec<Value> = book
                    .expenses
                    .iter()
                    .filter(|x| !x.cancelled())
                    .map(|x| json!({ "id": x.id, "vendor": x.vendor, "date": x.evidence.date, "purpose": x.purpose, "gross": x.gross(), "number": x.evidence.number }))
                    .collect();
                Ok(ai::pair(&ask, &files, &expenses))
            }
            "ai.look" => self.look_over(&ask, &book()?),
            "ai.review" => Ok(ai::review(&ask, &given()?)),
            _ => {
                let (r, changes) = self.read(|c| {
                    let r = args["review_id"].as_i64().map(|id| review::get(c, id)).transpose()?.flatten().ok_or_else(|| user("error.gone"))?;
                    let mut since = expense::history(c, r.expense_id)?;
                    // The oldest first, and not the request itself.
                    since.reverse();
                    since.retain(|h| h["at"].as_i64() >= Some(r.created_at) && !h["what"].as_str().unwrap_or_default().starts_with("review_"));
                    Ok((r, since))
                })?;
                // What is ticked on the screen counts, saved or not.
                let todos = if args["todos"].is_array() { &args["todos"] } else { &r.todos };
                Ok(ai::answer(&ask, &r.content, todos, &json!(changes)))
            }
        }
    }

    fn look_over(&self, ask: &Ask, book: &Book) -> Rpc {
        let b = &book.budget;
        let items: Vec<Value> = book
            .expenses
            .iter()
            .filter(|x| !x.cancelled())
            .map(|x| {
                let line = x.lines.first();
                let on = line.and_then(|l| b.line(l.line_id?));
                json!({ "id": x.id, "vendor": x.vendor, "sector": x.sector, "purpose": x.purpose, "goods": line.map_or("", |l| &l.goods), "item": on.map_or("", |l| &l.item), "items": x.items(b),
                    "category": on.map_or("", |l| &l.category), "date": x.evidence.date, "exec": x.exec(), "gross": x.gross() })
            })
            .collect();
        let found = ai::look(ask, &b.project.purpose, &items, &strings(&book.value("sector")["words"]));
        let project = b.project.id;
        self.write(true, |c| {
            let by = if found.is_some() { "model" } else { "none" };
            db::put_setting(c, &format!("look:{project}"), &json!({ "by": by, "at": util::now_ms() }))?;
            let Some(found) = found else { return Ok(json!({ "by": by, "n": 0 })) };
            c.execute("DELETE FROM looks WHERE state = 'open' AND expense_id IN (SELECT id FROM expenses WHERE project_id = ?1)", [project])?;
            let mut n = 0;
            for (id, reason) in found {
                // One already marked keeps the mark; one deleted meanwhile is left out.
                n += c.execute("INSERT OR IGNORE INTO looks (expense_id, reason, at) SELECT id, ?2, ?3 FROM expenses WHERE id = ?1", params![id, reason, util::now_ms()])?;
            }
            Ok(json!({ "by": by, "n": n }))
        })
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

/// The project of the first thing named in the arguments, else the one asked for.
fn budget_of(c: &Connection, args: &Value, first: Option<i64>) -> Out<Budget> {
    match first.map(|id| expense::project_of(c, id)).transpose()?.flatten() {
        Some(project) if args["project"].is_null() => budget::load(c, &json!({ "project": project })),
        _ => budget::load(c, args),
    }
}

pub fn text_of(c: &Connection, data: &Path, args: &Value) -> Out<String> {
    let text = match args["text"].as_str() {
        Some(t) => t.trim().to_string(),
        None => files::text_of(c, data, &args["file_id"])?.1,
    };
    if text.is_empty() { Err(user("error.nothing")) } else { Ok(text) }
}

/// Where a field the model names stands in the shape of an expense.
fn path_of(field: &str) -> String {
    match field {
        "date" | "kind" | "number" | "subs" => format!("evidence.{field}"),
        "supply" | "vat" | "goods" => format!("lines.0.{field}"),
        _ => field.into(),
    }
}

fn draft(b: &Budget, x: &Value) -> Rpc {
    let (supply, vat) = (x["supply"].as_i64(), x["vat"].as_i64().unwrap_or(0));
    let mut flat = x.clone();
    flat["evidence"] = json!({ "kind": x["kind"], "number": x["number"], "date": x["date"], "subs": x["subs"], "amount": supply.map(|n| n + vat) });
    flat["lines"] = json!([{ "goods": x["goods"], "supply": supply, "vat": vat, "auto": true }]);
    let doubts: Vec<String> = strings(&x["doubts"]).iter().map(|k| path_of(k)).collect();
    let spans: serde_json::Map<String, Value> = x["spans"].as_object().into_iter().flatten().map(|(k, v)| (path_of(k), v.clone())).collect();
    Ok(json!({ "expense": expense::draft(b, &flat)?, "doubts": doubts, "spans": spans }))
}

/// A budget item for each expense or draft: from the model, else the one last used for the same vendor.
fn suggest(ask: &Ask, book: &Book, args: &Value) -> Rpc {
    let b = &book.budget;
    let ids = ids(&args["expense_ids"]);
    let of: Vec<&Expense> = ids.iter().filter_map(|id| book.get(*id)).collect();
    let asked: Vec<Value> = if args["drafts"].is_array() {
        args["drafts"].as_array().into_iter().flatten().enumerate().map(|(i, d)| json!({ "index": i, "purpose": s(d, "purpose"), "goods": s(d, "goods"), "vendor": s(d, "vendor"), "sector": s(d, "sector") })).collect()
    } else {
        of.iter().enumerate().map(|(i, e)| json!({ "index": i, "purpose": e.purpose, "goods": e.lines.first().map_or("", |l| &l.goods), "vendor": e.vendor, "sector": e.sector })).collect()
    };
    let lines: Vec<(i64, String)> = b.lines.iter().map(|l| (l.id, format!("{} / {}", l.category, l.item))).collect();
    let model = if asked.is_empty() || lines.is_empty() { None } else { ai::items(ask, &b.project.purpose, &lines, &asked) };
    let by = if model.is_some() { "model" } else { "rules" };
    let found = model.unwrap_or_else(|| {
        let mut last: HashMap<String, i64> = HashMap::new();
        for e in book.expenses.iter().filter(|e| !ids.contains(&e.id)) {
            if let Some(line) = e.lines.first().and_then(|l| l.line_id) {
                last.insert(parse::vendor_key(&e.vendor), line);
            }
        }
        let one = |x: &Value| {
            let line = last.get(&parse::vendor_key(x["vendor"].as_str().unwrap_or_default())).filter(|_| x["vendor"] != "");
            json!({ "index": x["index"], "line_id": line, "reason": line.map_or(String::new(), |_| ask.texts.t(&ask.lang, "ai.last_used", &[])) })
        };
        json!(asked.iter().map(one).collect::<Vec<_>>())
    });
    let named = |x: &Value| {
        let mut x = x.clone();
        if !args["drafts"].is_array()
            && let (Some(e), Some(o)) = (x["index"].as_u64().and_then(|i| of.get(i as usize)), x.as_object_mut())
        {
            o.remove("index");
            o.insert("expense_id".into(), json!(e.id));
        }
        x
    };
    Ok(json!({ "by": by, "items": found.as_array().into_iter().flatten().map(named).collect::<Vec<_>>() }))
}

pub fn expense_whole(c: &Connection, data: &Path, id: i64, say: Say) -> Rpc {
    let book = Book::load(c, budget::load(c, &expense::owner(c, id)?)?)?;
    let e = book.get(id).ok_or_else(|| user("error.gone"))?;
    let findings: Vec<Value> = checks::run(&book, say).iter().filter(|f| f.expenses.contains(&id)).map(|f| f.json(&book)).collect();
    let p = &book.budget.project;
    Ok(json!({ "expense": e.json(p, Some(data)), "findings": findings, "reviews": review::of(c, e, p.sample)?, "history": expense::history(c, id)? }))
}

fn state(c: &Connection, say: Say) -> Rpc {
    let now = project::current(c)?;
    let projects: Vec<Value> = project::list(c)?.iter().map(|p| json!({ "id": p.id, "name": p.name, "year": p.year, "sample": p.sample })).collect();
    let view = db::setting(c, "view")?;
    let mut out = json!({ "rev": db::rev(c)?, "today": util::today(), "project": null, "projects": projects, "counts": { "need": 0, "acted": 0, "unconfirmed": 0, "active": 0, "rules": 0, "fix": 0 },
        "view": if view.is_object() { view } else { json!({}) } });
    if let Some(p) = now {
        out["project"] = p.json(c)?;
        let book = Book::load(c, Budget::load(c, p)?)?;
        out["counts"] = checks::counts(&book, &checks::run(&book, say));
    }
    Ok(out)
}

/// The open project for the widget: when it is due, what is left of its budget, and what is to look at.
fn glance(c: &Connection, say: Say) -> Rpc {
    let mut out = json!({ "rev": db::rev(c)?, "today": util::today(), "project": null });
    if let Some(p) = project::current(c)? {
        let due = p.due();
        let (id, name, days) = (p.id, p.name.clone(), calc::days_between(&util::today(), &due));
        let book = Book::load(c, Budget::load(c, p)?)?;
        let sum = report::usage(&book, "", &Default::default())?["total"].take();
        let need = checks::run(&book, say).iter().filter(|f| !f.acted).count();
        out["project"] = json!({ "id": id, "name": name, "due_date": due, "due_days": days, "budget": sum["budget"], "left": sum["left"], "need": need, "unconfirmed": book.unconfirmed() });
    }
    Ok(out)
}

/// What only reads. `None`: the method changes something.
fn look(c: &Connection, e: &Env, name: &str, args: &Value) -> Out<Option<Value>> {
    let say = e.say();
    let book = || Book::load(c, budget::load(c, args)?);
    let q = || args["q"].as_str().unwrap_or_default();
    Ok(Some(match name {
        "rev" => json!({ "rev": db::rev(c)?, "today": util::today() }),
        "brief" => glance(c, say)?,
        "state" => state(c, say)?,
        "std" => budget::std_json(say),
        "check" => checks::check(c, &book()?, say)?,
        "checklist" => checks::checklist(c, &book()?, args["month"].as_str().unwrap_or_default(), say)?,
        "expenses" => expense::list(&book()?, args, 50, say)?,
        "expense" => expense_whole(c, &e.data, args["id"].as_i64().unwrap_or(0), say)?,
        "expense.preview" => expense::preview(Book::load(c, budget_of(c, args, args["expense"]["id"].as_i64())?)?, &args["expense"], say)?,
        "expense.split_vat" => {
            let (supply, vat) = calc::split_vat(crate::rpc::won(&args["total"], "total")?);
            json!({ "supply": supply, "vat": vat })
        }
        "vendors" => expense::vendors(&expense::load(c, project::asked(c, args)?.id, None)?, q()),
        "evidences" => expense::evidences(&expense::load(c, project::asked(c, args)?.id, None)?, q(), 20),
        "refunds" => expense::refunds(&args["expense_id"].as_i64().map(|id| expense::get(c, id)).transpose()?.flatten().ok_or_else(|| user("error.gone"))?),
        "file.look" => files::look(c, &e.data, &args["id"])?,
        "file.export" => files::export(c, &e.data, &args["id"])?,
        "file.data" => files::data(&e.data, args)?,
        "files" => files::list(c, &e.data, project::asked(c, args)?.id, args["shared"] == true)?,
        "budget" => {
            let book = book()?;
            report::usage(&book, args["fund"].as_str().unwrap_or_default(), &budget::used(c, book.budget.project.id)?)?
        }
        "changes" => {
            let b = budget::load(c, args)?;
            budget::changes(&b, checks::percent(c, b.project.id)?)
        }
        "change.preview" => {
            let b = budget::load(c, args)?;
            budget::preview(&b, args, checks::percent(c, b.project.id)?)?
        }
        "reviews" => review::list(c, &book()?)?,
        "report" => report::make(c, &book()?, args["kind"].as_str().unwrap_or_default(), args["only_submitted"] == true, say)?,
        "export" => export::make(c, &e.data, &book()?, args, say)?,
        "rules" => checks::list(c, &budget::load(c, args)?, say)?,
        "import" => import::now(c, &budget::load(c, args)?, say)?,
        _ => return Ok(None),
    }))
}

/// Saves an expense and counts what is to look at before and after.
pub fn save_expense(c: &Connection, v: &Value, note: &str, who: &str, args: &Value, say: Say) -> Rpc {
    let book = Book::load(c, budget_of(c, args, v["id"].as_i64())?)?;
    let before = checks::run(&book, say).iter().filter(|f| !f.acted).count();
    let active = book.working();
    match expense::save(c, &book.budget, v, note, who, "", say)? {
        Saved::Not(answer) => Ok(answer),
        Saved::Done { id, rev } => Ok(json!({ "id": id, "rev": rev, "active": active, "before": before, "need": checks::need(c, book.budget, say)? })),
    }
}

/// What changes something, inside one transaction.
fn change(c: &Connection, e: &Env, name: &str, args: &Value) -> Rpc {
    let (say, data) = (e.say(), e.data.as_path());
    let p = || project::asked(c, args);
    let b = || budget::load(c, args);
    let id = || args["id"].as_i64().unwrap_or(0);
    let named = |table: &str, id: &Value| -> Out<Budget> {
        match id.as_i64() {
            Some(id) => budget::load(c, &budget::owner(c, table, id)?),
            None => b(),
        }
    };
    match name {
        "project.open" => project::open(c, id()),
        "project.save" => project::save(c, args, false, say),
        "project.delete" => project::delete(c, id(), data),
        "sample.load" => sample::load(c, data, &util::today(), say),
        "sample.clear" => sample::clear(c, data),
        "view.keep" => {
            db::put_setting(c, "view", &args["view"])?;
            Ok(json!({}))
        }
        "settle.save" => project::save_settle(c, &p()?, args),

        "budget.save" => budget::save_lines(c, &b()?, args, say),
        "budget.delete" => budget::delete_line(c, id()),
        "change.save" => {
            let b = match budget::owner(c, "changes", id()) {
                Ok(of) => budget::load(c, &of)?,
                Err(_) if args["id"].is_null() => b()?,
                Err(_) => return Ok(json!({ "gone": true })),
            };
            budget::save_change(c, &b, args, checks::percent(c, b.project.id)?)
        }
        "change.delete" => budget::delete_change(c, &named("changes", &args["id"])?, id()),

        "expense.save" => {
            let mut out = save_expense(c, &args["expense"], &s(args, "note"), "me", args, say)?;
            if let Some(id) = out["id"].as_i64() {
                out["unconfirmed"] = json!(Book::load(c, budget_of(c, args, Some(id))?)?.unconfirmed());
            }
            Ok(out)
        }
        "adds" => {
            let who = pick(&args["who"], &["me", "ai"], "who")?;
            let (b, batch) = (b()?, util::batch());
            let ids = expense::add(c, &b, args["expenses"].as_array().map_or(&[], Vec::as_slice), if who.is_empty() { "me" } else { &who }, &batch, say)?;
            let book = Book::load(c, b)?;
            let counts = checks::counts(&book, &checks::run(&book, say));
            Ok(json!({ "ids": ids, "batch": batch, "need": counts["need"], "active": counts["active"] }))
        }
        "expense.state" => expense::set_state(c, budget_of(c, args, ids(&args["ids"]).first().copied())?, args, "me", say),
        "expense.delete" => {
            let which = ids(&args["ids"]);
            expense::delete(c, budget_of(c, args, which.first().copied())?.project.id, &which, say)
        }
        "expense.restore" => expense::restore(c, &args["removed"]),
        "undo" => {
            let (b, batch) = (b()?, s(args, "batch"));
            let out = expense::undo(c, b.project.id, &batch)?;
            import::back(c, &b, &batch, say)?;
            Ok(out)
        }
        "refund.save" => match args["expense_id"].as_i64().map(|id| expense::owner(c, id)) {
            Some(Ok(of)) => expense::save_refund(c, &budget::load(c, &of)?, args, "me"),
            _ => Ok(json!({ "gone": true })),
        },
        "refund.delete" => {
            let of = expense::refund_owner(c, id())?;
            expense::delete_refund(c, &budget_of(c, &Value::Null, Some(of.id))?, id(), "me")
        }
        "refund.restore" => expense::restore_refund(c, &budget_of(c, &Value::Null, args["removed"]["expense_id"].as_i64())?, &args["removed"]),

        "file.take" => files::take(c, data, p()?.id, &args["items"]),
        "file.put" => files::put(c, data, p()?.id, args),
        "file.edit" => files::edit(c, args, "me"),
        "file.delete" => files::delete(c, data, &args["id"]),
        "ai.pair_save" => files::save_pairs(c, &args["items"], "me"),

        "finding.act" => checks::act(c, &Book::load(c, b()?)?, args, say),
        "finding.reopen" => checks::reopen(c, p()?.id, &s(args, "key")),
        "checklist.save" => checks::save_checklist(c, p()?.id, args),
        "rule.save" => checks::save_rule(c, p()?.id, args),
        "rule.confirm" => {
            let p = p()?.id;
            checks::confirm(c, p, &checks::chosen_rules(c, p, &args["rules"])?)
        }
        "ai.look_mark" => {
            let state = pick(&args["state"], &["open", "fine", "raised"], "state")?;
            if state.is_empty() {
                return Err(bad("required", "state"));
            }
            checks::mark_look(c, args["expense_id"].as_i64().unwrap_or(0), &state)
        }

        "review.save" => {
            let of = match args["id"].as_i64() {
                Some(id) => review::get(c, id)?.map(|r| r.expense_id),
                None => args["expense_id"].as_i64(),
            };
            match of.map(|id| expense::project_of(c, id)).transpose()?.flatten() {
                Some(project) => review::save(c, project, args, "me"),
                None => Ok(json!({ "gone": true })),
            }
        }
        "review.answer" => review::answer(c, args, "me"),

        "import.read" => import::read(c, data, &b()?, args, say),
        "import.clear" => import::clear(c, p()?.id),
        "import.map" => import::map(c, &b()?, args, say),
        "import.edit" => import::edit(c, &b()?, args, say),
        "import.add" => import::add(c, &b()?, say),
        "import.remove" => import::remove(c, &b()?, args, say),
        "import.pick" => import::pick(c, &b()?, args, say),
        "import.save" => {
            let b = b()?;
            let mut out = import::save(c, &b, args, say)?;
            if out["ask"].is_null() {
                out["need"] = json!(checks::need(c, b, say)?);
            }
            Ok(out)
        }
        _ => Err(Fault(NOT_FOUND, format!("method not found: {name}"))),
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
