//! What the plugin is made of. `METHODS` is the whole list of what the screen can ask for.
use crate::ctx::By;
use crate::{server, tools};
use plugin_kit::rpc::{Out, Rpc, not_found};
use plugin_kit::serde_json::Value;
use plugin_kit::tools::{Asked, Edit, Plan, Tool};
use plugin_kit::{App, Plugin, Table, Wants};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};

pub struct This;

/// The app of this process, for notices from deep inside a change.
static RUNNING: OnceLock<Arc<App>> = OnceLock::new();
static TICKS: AtomicU32 = AtomicU32::new(0);
/// Minutes between two looks for the other plugin.
const PROBE: u32 = 10;

pub const METHODS: &[&str] = &[
    "state", "rev", "estimates.list", "estimates.add", "estimates.rename", "estimates.copy", "estimates.main", "estimates.delete", "estimates.restore",
    "options.add", "options.get", "options.rename", "options.copy", "options.convert", "options.move", "options.delete", "options.restore", "options.set_all", "options.unset_all",
    "doc.get", "doc.set", "doc.add", "doc.remove", "doc.move", "doc.group", "doc.vessel", "doc.fill", "doc.canal_row", "doc.currency", "doc.split", "doc.undo", "doc.redo", "doc.reset",
    "analyze", "map.sea", "map.route", "charges.past", "fx",
    "voyages.list", "voyages.start", "voyages.get", "voyages.finish", "voyages.reopen", "voyages.delete", "voyages.seen", "voyages.why",
    "offhires.save", "offhires.delete", "offhires.restore", "milestones.add", "milestones.rename", "milestones.delete", "milestones.restore", "milestones.compare",
    "laytime.list", "laytime.take", "vessels.list", "vessels.save", "vessels.delete", "vessels.restore",
    "ports.list", "ports.save", "ports.delete", "ports.restore", "ports.hide", "distances.list", "distances.save", "distances.delete", "distances.restore",
    "compare", "compare.write", "compare.keep", "read", "read.apply", "paper", "paper.save", "settings.set",
    "sample.load", "sample.clear", "trash.list", "trash.restore", "trash.empty", "widget",
];

impl Plugin for This {
    fn id(&self) -> &'static str {
        "voyage_estimate"
    }

    fn migrations(&self) -> &'static [&'static str] {
        &[include_str!("../migrations/0001_init.sql")]
    }

    fn methods(&self) -> &'static [&'static str] {
        METHODS
    }

    fn call(&self, app: &App, method: &str, args: &Value) -> Rpc {
        if METHODS.contains(&method) { server::call(app, By::Screen, method, args) } else { Err(not_found(method)) }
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

    fn left_out(&self) -> &'static [(&'static str, &'static str)] {
        tools::LEFT_OUT
    }

    fn also_asks(&self) -> &'static [&'static str] {
        &["doc.reset"]
    }

    fn data(&self) -> &'static [Table] {
        tools::DATA
    }

    fn gives(&self) -> &'static [&'static str] {
        &[tools::DATES]
    }

    fn wants(&self) -> Wants {
        Wants { tick: true, ..Wants::default() }
    }

    fn started(&self, app: &Arc<App>) {
        let app = RUNNING.get_or_init(|| app.clone()).clone();
        std::thread::spawn(move || keep_up(&app, true));
    }

    fn heard(&self, app: &App, _method: &str, _params: &Value) -> Rpc {
        keep_up(app, TICKS.fetch_add(1, Ordering::Relaxed) % PROBE == PROBE - 1);
        Ok(Value::Null)
    }
}

fn keep_up(app: &App, probe: bool) {
    let done = server::upkeep(app).and_then(|()| if probe { server::probe(app) } else { Ok(()) });
    if let Err(e) = done {
        eprintln!("upkeep: {}", e.1);
    }
}

pub fn notify(key: &str, vars: Value) {
    if let Some(app) = RUNNING.get() {
        app.host.notify(key, vars);
    }
}
