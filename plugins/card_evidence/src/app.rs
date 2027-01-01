//! What the plugin is made of. `call` is the whole list of what the screen can ask for.
use crate::book::Book;
use crate::import::Tables;
use crate::reader::Reader;
use crate::{
    cards, checks, edit, export, files, import, inbox, others, projects, purposes, requests,
    sample, state, suggest, tools, undo,
};
use plugin_kit::rpc::{Out, Rpc, not_found, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{Asked, Edit, Plan, Tool};
use plugin_kit::{App, Env, Plugin, Table};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Default)]
pub struct This {
    pub reader: Arc<Reader>,
    pub tables: Arc<Tables>,
    seeded: AtomicBool,
}

const METHODS: &[&str] = &[
    "state",
    "rev",
    "cards",
    "card",
    "card.count",
    "card.last",
    "originals",
    "inbox",
    "file.image",
    "checks",
    "requests",
    "projects",
    "project",
    "outside",
    "card.add",
    "card.save",
    "cards.fill",
    "cards.move",
    "cards.delete",
    "card.link",
    "import.read",
    "import.map",
    "import.add",
    "files.take",
    "files.put",
    "file.doc",
    "files.read",
    "files.stop",
    "file.save",
    "files.link",
    "file.unlink",
    "files.delete",
    "files.keep",
    "suggest",
    "suggest.take",
    "check.fine",
    "check.back",
    "check.gap",
    "request.add",
    "request.write",
    "request.save",
    "request.solve",
    "request.again",
    "requests.delete",
    "project.add",
    "project.save",
    "project.delete",
    "lines.move",
    "lines.settle",
    "lines.exclude",
    "lines.reopen",
    "purpose.add",
    "purpose.save",
    "purposes.apply",
    "purposes.delete",
    "export.project",
    "export.requests",
    "prefs.save",
    "undo",
    "sample.load",
    "sample.clear",
];

/// Files that were just added are read right away, when there is somebody to read them.
pub fn read_new(reader: &Arc<Reader>, c: &Connection, mut out: Value) -> Rpc {
    if reader.here() {
        let ids: Vec<i64> = out["files"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|f| f["id"].as_i64())
            .collect();
        let n = reader.line_up(c, &ids)?;
        for f in out["files"]
            .as_array_mut()
            .into_iter()
            .flatten()
            .filter(|f| f["picture"] == true)
        {
            f["reading"] = json!("waiting");
        }
        reader.wake(n);
    }
    Ok(out)
}

pub fn read_again(reader: &Arc<Reader>, c: &Connection, args: &Value) -> Rpc {
    let ids = edit::ids(args, "ids")?;
    if !reader.here() {
        return Err(user("error.reader_missing"));
    }
    reader.wake(reader.line_up(c, &ids)?);
    Ok(json!({}))
}

impl This {
    fn seed(&self, app: &App) -> Out<()> {
        if !self.seeded.load(Ordering::Relaxed) {
            app.write(|c| purposes::seed(c, &app.env()).map(|()| Value::Null))?;
            self.seeded.store(true, Ordering::Relaxed);
        }
        Ok(())
    }
}

/// The changes that need nothing but the storage.
fn change(c: &Connection, env: &Env, method: &str, args: &Value) -> Rpc {
    match method {
        "card.add" => edit::add(c, args),
        "card.save" => edit::save(c, args),
        "cards.fill" => edit::fill(c, args),
        "cards.move" => edit::move_to(c, args),
        "cards.delete" => edit::delete(c, args),
        "card.link" => edit::link(c, args),
        "suggest.take" => edit::take(c, args),
        "file.doc" => files::doc(c, args),
        "file.save" => files::save(c, args),
        "files.link" => files::link(c, args),
        "file.unlink" => files::unlink(c, args),
        "files.delete" => files::delete(c, env, args),
        "check.fine" => checks::fine(c, args),
        "check.back" => checks::back(c, args),
        "check.gap" => checks::gap(c, args),
        "request.add" => requests::add(c, args),
        "request.save" => requests::save(c, args),
        "request.solve" => requests::solve(c, args),
        "request.again" => requests::again(c, args),
        "requests.delete" => requests::delete(c, args),
        "project.add" => projects::add(c, args),
        "project.save" => projects::save(c, args),
        "project.delete" => projects::delete(c, args),
        "lines.move" => projects::move_lines(c, args),
        "lines.settle" => projects::settle(c, args),
        "lines.exclude" => projects::exclude(c, args),
        "lines.reopen" => projects::reopen(c, args),
        "purpose.add" => purposes::add(c, args),
        "purpose.save" => purposes::save(c, args),
        "purposes.apply" => purposes::apply(c, args),
        "purposes.delete" => purposes::delete(c, args),
        "prefs.save" => state::save_prefs(c, args),
        "undo" => undo::undo(c, args),
        "sample.clear" => sample::clear(c, env),
        _ => Err(not_found(method)),
    }
}

impl Plugin for This {
    fn id(&self) -> &'static str {
        "card_evidence"
    }

    fn migrations(&self) -> &'static [&'static str] {
        &[include_str!("../migrations/0001_init.sql")]
    }

    fn methods(&self) -> &'static [&'static str] {
        METHODS
    }

    fn call(&self, app: &App, method: &str, args: &Value) -> Rpc {
        if method == "rev" {
            return state::count_rev(&app.db()?, &self.reader);
        }
        self.seed(app)?;
        let book = || Book::read(&app.db()?);
        match method {
            "state" => state::read(&app.db()?, &self.reader),
            "cards" => cards::list(&book()?, args),
            "card" => cards::one(&book()?, args),
            "card.count" => cards::count(&book()?, args),
            "card.last" => cards::last(&book()?, args),
            "originals" => cards::originals(&book()?, args),
            "inbox" => Ok(inbox::list(&book()?)),
            "file.image" => files::image(&app.db()?, &app.env(), args),
            "checks" => Ok(checks::list(&book()?)),
            "requests" => Ok(requests::list(&book()?, args)),
            "projects" => projects::list(&book()?, args),
            "project" => projects::one(&book()?, args),
            "outside" => others::outside(app),
            "import.read" => import::read(app, &self.tables, args),
            "import.map" => import::map(app, &self.tables, args),
            "import.add" => app.write(|c| import::add(c, &app.env(), &self.tables, args)),
            "files.take" => {
                app.write(|c| read_new(&self.reader, c, files::take(c, &app.env(), args)?))
            }
            "files.put" => {
                app.write(|c| read_new(&self.reader, c, files::put(c, &app.env(), args)?))
            }
            "files.read" => app.write(|c| read_again(&self.reader, c, args)),
            "files.stop" => app.write(|c| self.reader.stop(c)),
            "files.keep" => files::keep(&app.db()?, &app.env(), args),
            "suggest" => suggest::run(app, args),
            "request.write" => requests::write(app, args),
            "export.project" => export::project(app, args),
            "export.requests" => export::requests(app, args),
            "sample.load" => sample::load(app),
            _ => app.write(|c| change(c, &app.env(), method, args)),
        }
    }

    fn tools(&self) -> &'static [Tool] {
        tools::TOOLS
    }

    fn tool(&self, app: &App, name: &str, args: &Value) -> Rpc {
        self.seed(app)?;
        tools::run(self, app, name, args)
    }

    fn edits(&self) -> &'static [Edit] {
        tools::EDITS
    }

    fn plan(&self, asked: &Asked) -> Out<Plan> {
        // A plan is made inside a transaction already, where another one would wait for itself.
        purposes::seed(asked.db, &asked.app.env())?;
        tools::plan(self, asked)
    }

    fn left_out(&self) -> &'static [(&'static str, &'static str)] {
        tools::LEFT_OUT
    }

    fn data(&self) -> &'static [Table] {
        tools::DATA
    }

    fn gives(&self) -> &'static [&'static str] {
        &["card_evidence_dates", "card_evidence_month_projects"]
    }

    fn started(&self, app: &Arc<App>) {
        self.seeded.store(false, Ordering::Relaxed);
        self.reader.begin(app);
        let app = app.clone();
        std::thread::spawn(move || {
            if let Err(e) = app.db().and_then(|c| files::sweep(&c, &app.env())) {
                eprintln!("sweep: {}", e.1);
            }
        });
    }
}
