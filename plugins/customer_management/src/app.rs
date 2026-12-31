//! What the plugin is made of. `METHODS` is the whole list of what the screen can ask for.
use crate::cx::{Cx, How};
use crate::{more, store, tools};
use plugin_kit::rpc::{Out, Rpc, not_found};
use plugin_kit::serde_json::Value;
use plugin_kit::tools::{Asked, Edit, Plan, Tool};
use plugin_kit::{App, Plugin, Table, Wants, db};
use std::sync::Arc;

pub struct This;

impl Plugin for This {
    fn id(&self) -> &'static str {
        "customer_management"
    }

    fn migrations(&self) -> &'static [&'static str] {
        &[include_str!("../migrations/0001_init.sql")]
    }

    fn methods(&self) -> &'static [&'static str] {
        METHODS
    }

    fn call(&self, app: &App, method: &str, args: &Value) -> Rpc {
        if more::METHODS.contains(&method) {
            return more::run(app, method, args);
        }
        let how = if args["how"] == "ai" { How::Ai } else { How::Person };
        local(app, how, method, args)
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

    fn data(&self) -> &'static [Table] {
        tools::DATA
    }

    fn gives(&self) -> &'static [&'static str] {
        tools::GIVES
    }

    fn wants(&self) -> Wants {
        Wants { tick: true, ..Wants::default() }
    }

    fn started(&self, app: &Arc<App>) {
        more::started(app);
    }

    fn heard(&self, app: &App, method: &str, _: &Value) -> Rpc {
        if method == "tick" { more::tick(app) } else { Ok(Value::Null) }
    }
}

/// Runs a method that needs only the plugin's own data. A change and its count are one transaction.
pub fn local(app: &App, how: How, method: &str, args: &Value) -> Rpc {
    let cx = Cx::new(app, how);
    if store::READS.contains(&method) {
        return store::run(&cx, &app.db()?, method, args);
    }
    if !store::WRITES.contains(&method) {
        return Err(not_found(method));
    }
    app.write(|c| {
        let out = store::run(&cx, c, method, args)?;
        db::bump(c)?;
        Ok(out)
    })
}

/// `store::READS`, `store::WRITES` and `more::METHODS`: a test holds them together.
pub const METHODS: &[&str] = &[
    "boot", "rev", "list", "board", "numbers", "find", "record", "activities", "act.links", "tasks", "history", "dups", "trash", "sample.about",
    "rec.add", "rec.edit", "rec.bulk", "rec.trash", "rec.restore", "rec.purge", "rec.revert", "address", "link", "link.main", "deal.move", "undo",
    "act.add", "act.bulk", "act.edit", "act.done", "act.trash", "act.restore", "act.purge", "act.pin", "comment.save", "comment.remove",
    "file.put", "file.take", "file.trash", "file.restore", "file.purge", "file.out",
    "view.save", "view.order", "view.remove", "stages.save", "stage.fold", "settings.save", "owner.add", "owner.remove", "merge", "not_same",
    "sample.load", "sample.clear",
    "suggest.names", "import.split", "import.map", "import.map_ai", "import.check", "import.run", "export",
    "ai.paste", "paste.save", "ai.summary", "ai.ask", "ai.next", "ai.mail", "ai.values", "ai.refuse",
];
