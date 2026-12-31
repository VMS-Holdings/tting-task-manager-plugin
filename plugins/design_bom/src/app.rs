//! What the plugin is made of. `route` is the whole list of what the screen can ask for; tools run the same functions.
use crate::{ai, bom, changes, docs, effect, history, home, items, lots, model, out, peers, sample, sheet, tools};
use plugin_kit::rpc::{Fault, Out, Rpc, not_found, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{Asked, Edit, Plan, Tool};
use plugin_kit::{App, Env, Plugin, Table, Wants, db};
use std::sync::{Arc, Mutex, PoisonError};

pub struct This;

/// The last connection that closes takes the write-ahead log away, and nobody else can read the storage at that moment. Each request
/// opens one of its own, so this one stays open as long as the plugin runs.
static OPEN: Mutex<Option<Connection>> = Mutex::new(None);

fn hold(c: Option<Connection>) {
    *OPEN.lock().unwrap_or_else(PoisonError::into_inner) = c;
}

pub fn stopped() {
    hold(None);
}

/// One request: the storage in its transaction, the texts, the day, and who asks.
pub struct Cx<'a> {
    pub c: &'a Connection,
    pub env: Env,
    /// Today on this computer, `YYYY-MM-DD`.
    pub today: String,
    /// The moment everything in this request is written down with, in UTC milliseconds.
    pub at: i64,
    /// `me` from the screen, `ai` from a tool.
    pub by: &'static str,
    /// What this request makes is part of the sample.
    pub sample: bool,
}

impl<'a> Cx<'a> {
    pub fn new(app: &App, c: &'a Connection, by: &'static str) -> Self {
        Cx { c, env: app.env(), today: model::today(), at: plugin_kit::now_ms(), by, sample: false }
    }

    pub fn t(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.env.texts.t(&self.env.lang, key, vars)
    }
}

/// `error.<key>` with the words to fill in.
pub fn no(key: &str, vars: Value) -> Fault {
    user(format!("error.{key}|{vars}"))
}

const READS: &[&str] = &[
    "state", "search", "items.list", "items.get", "items.revert_look", "items.used", "items.history", "compare", "bom.tree", "bom.rollup",
    "bom.can_add", "bom.match", "docs.files", "files.data", "changes.list", "changes.get", "changes.plan", "changes.around", "lots.list",
    "lots.get", "lots.plan", "suppliers.list", "suppliers.board", "suppliers.pair", "deliveries.list", "deliveries.get", "deliveries.words",
];

const METHODS: &[&str] = &[
    "state", "rev", "search", "prefs.set", "sample.load", "sample.clear",
    "items.list", "items.get", "items.save", "items.copy", "items.delete", "items.category", "items.label", "items.photo", "items.revert_look",
    "items.revert", "items.used", "items.history", "compare",
    "bom.tree", "bom.rollup", "bom.can_add", "bom.sheet", "bom.match", "bom.import",
    "files.data", "upload.part", "docs.add", "docs.link", "docs.unlink", "docs.pin", "docs.draws", "docs.still", "docs.file", "docs.restore",
    "docs.take", "docs.files", "export",
    "changes.list", "changes.get", "changes.save", "changes.plan", "changes.check", "changes.around", "changes.submit", "changes.decide",
    "changes.reopen", "changes.withdraw", "changes.delete", "changes.take_file", "effect.set",
    "lots.list", "lots.get", "lots.plan", "lots.make", "lots.save", "lots.delete",
    "suppliers.list", "suppliers.save", "suppliers.delete", "suppliers.board", "suppliers.pair", "suppliers.stop",
    "deliveries.list", "deliveries.get", "deliveries.save", "deliveries.delete", "deliveries.sent", "deliveries.ack", "deliveries.unack",
    "deliveries.pack", "deliveries.words",
    "ai.change", "ai.reply", "ai.sheet", "ai.title", "ai.words", "ask.stock", "ask.people",
];

/// Everything that works on the storage. A change runs in the transaction of `cx.c`.
pub fn route(cx: &Cx, method: &str, a: &Value) -> Rpc {
    match method {
        "state" => home::state(cx),
        "search" => home::search(cx, a),
        "prefs.set" => home::prefs(cx, a),
        "sample.load" => sample::load(cx),
        "sample.clear" => sample::clear(cx),
        "items.list" => items::list(cx, a),
        "items.get" => items::get(cx, a),
        "items.save" => items::save(cx, a),
        "items.copy" => items::copy(cx, a),
        "items.delete" => items::delete(cx, a),
        "items.category" => items::category(cx, a),
        "items.label" => items::label(cx, a),
        "items.photo" => items::photo(cx, a),
        "items.revert_look" => items::revert_look(cx, a),
        "items.revert" => items::revert(cx, a),
        "items.used" => bom::used(cx, a),
        "items.history" => history::list(cx, a),
        "compare" => history::compare(cx, a),
        "bom.tree" => bom::tree(cx, a),
        "bom.rollup" => bom::rollup(cx, a),
        "bom.can_add" => bom::can_add(cx, a),
        "bom.match" => bom::match_rows(cx, a),
        "bom.import" => bom::import(cx, a),
        "files.data" => docs::data(cx, a),
        "docs.add" => docs::add(cx, a),
        "docs.link" => docs::link(cx, a),
        "docs.unlink" => docs::unlink(cx, a),
        "docs.pin" => docs::pin(cx, a),
        "docs.draws" => docs::draws(cx, a),
        "docs.still" => docs::still(cx, a),
        "docs.file" => docs::file(cx, a),
        "docs.restore" => docs::restore(cx, a),
        "docs.take" => docs::take(cx, a),
        "docs.files" => docs::files(cx, a),
        "export" => history::export(cx, a),
        "changes.list" => changes::list(cx, a),
        "changes.get" => changes::get(cx, a),
        "changes.save" => changes::save(cx, a),
        "changes.plan" => changes::plan(cx, a),
        "changes.check" => changes::check(cx, a),
        "changes.around" => changes::around(cx, a),
        "changes.submit" => changes::submit(cx, a),
        "changes.decide" => changes::decide(cx, a),
        "changes.reopen" => changes::reopen(cx, a),
        "changes.withdraw" => changes::withdraw(cx, a),
        "changes.delete" => changes::delete(cx, a),
        "changes.take_file" => changes::take_file(cx, a),
        "effect.set" => effect::set(cx, a),
        "lots.list" => lots::list(cx, a),
        "lots.get" => lots::get(cx, a),
        "lots.plan" => lots::plan(cx, a),
        "lots.make" => lots::make(cx, a),
        "lots.save" => lots::save(cx, a),
        "lots.delete" => lots::delete(cx, a),
        "suppliers.list" => out::suppliers(cx, a),
        "suppliers.save" => out::save_supplier(cx, a),
        "suppliers.delete" => out::delete_supplier(cx, a),
        "suppliers.board" => out::board(cx, a),
        "suppliers.pair" => out::pair(cx, a),
        "suppliers.stop" => out::stop(cx, a),
        "deliveries.list" => out::list(cx, a),
        "deliveries.get" => out::get(cx, a),
        "deliveries.save" => out::save(cx, a),
        "deliveries.delete" => out::delete(cx, a),
        "deliveries.sent" => out::sent(cx, a),
        "deliveries.ack" => out::ack(cx, a),
        "deliveries.unack" => out::unack(cx, a),
        "deliveries.pack" => out::pack(cx, a),
        "deliveries.words" => out::words(cx, a),
        _ => Err(not_found(method)),
    }
}

impl Plugin for This {
    fn id(&self) -> &'static str {
        "design_bom"
    }

    fn migrations(&self) -> &'static [&'static str] {
        &[include_str!("../migrations/0001_init.sql")]
    }

    fn methods(&self) -> &'static [&'static str] {
        METHODS
    }

    fn call(&self, app: &App, method: &str, a: &Value) -> Rpc {
        match method {
            "rev" => Ok(json!({ "rev": db::rev(&app.db()?)? })),
            "upload.part" => docs::part(&app.env(), a),
            "bom.sheet" => sheet::open(app, a),
            "ai.change" => ai::change(app, a),
            "ai.reply" => ai::reply(app, a),
            "ai.sheet" => ai::sheet(app, a),
            "ai.title" => ai::title(app, a),
            "ai.words" => ai::words(app, a),
            "ask.stock" => peers::stock(app, a),
            "ask.people" => peers::people(app, a),
            m if READS.contains(&m) => route(&Cx::new(app, &app.db()?, "me"), m, a),
            m => app.write(|c| {
                let done = route(&Cx::new(app, c, "me"), m, a)?;
                db::bump(c)?;
                Ok(done)
            }),
        }
    }

    fn tools(&self) -> &'static [Tool] {
        tools::TOOLS
    }

    fn tool(&self, app: &App, name: &str, args: &Value) -> Rpc {
        tools::run(app, name, args)
    }

    fn edits(&self) -> &'static [Edit] {
        tools::EDITS
    }

    fn plan(&self, asked: &Asked) -> Out<Plan> {
        tools::plan(asked)
    }

    fn data(&self) -> &'static [Table] {
        tools::DATA
    }

    fn gives(&self) -> &'static [&'static str] {
        tools::GIVES
    }

    fn left_out(&self) -> &'static [(&'static str, &'static str)] {
        tools::LEFT_OUT
    }

    fn wants(&self) -> Wants {
        Wants { tick: true, ..Wants::default() }
    }

    fn started(&self, app: &Arc<App>) {
        hold(app.db().ok());
        docs::sweep(&app.env());
    }

    fn heard(&self, app: &App, method: &str, _params: &Value) -> Rpc {
        if method == "tick" {
            home::notices(app)?;
        }
        Ok(Value::Null)
    }
}
