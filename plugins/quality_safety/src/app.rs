//! What the plugin is made of. `call` is the whole list of what the screen can ask for.
use crate::store::{self, ASSISTANT, Cx};
use crate::{actions, ai, checklists, export, inspections, jobs, others, overview, permits, prefs, risks, sample, sheet, tools};
use plugin_kit::rpc::{Out, Rpc, not_found, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{Asked, Edit, Plan, Tool};
use plugin_kit::{App, Env, Plugin, Table, Wants, db, now_ms};
use std::sync::Arc;

pub struct This;

pub const METHODS: &[&str] = &[
    "state", "rev", "today", "glance", "list", "get", "history", "ready", "ready.get", "packs", "staff", "stock",
    "checklist.save", "checklist.copy", "checklist.archive", "checklist.delete",
    "inspection.start", "inspection.edit", "inspection.answer", "inspection.measure", "inspection.pass", "inspection.finish",
    "inspection.decide", "inspection.reopen", "inspection.approve", "inspection.sendback", "inspection.copy", "inspection.archive",
    "inspection.delete", "inspection.summary",
    "action.save", "action.move", "action.bulk", "action.comment", "action.effect", "action.archive", "action.delete",
    "register.save", "register.archive", "risk.save", "risk.move", "risk.add", "risk.link", "risk.review", "risk.accept", "risk.delete",
    "control.save", "control.check", "control.delete", "sheet.read", "sheet.check",
    "job.save", "job.check", "job.draftcheck", "job.plan", "job.sign", "job.confirm", "job.go", "job.delete", "job.lessons",
    "meeting.save", "meeting.delete",
    "permit.save", "permit.point", "permit.lock", "permit.issue", "permit.pause", "permit.resume", "permit.extend", "permit.read",
    "permit.return", "permit.close", "permit.cancel", "permit.again", "permit.archive",
    "prefs.save", "person.save", "sample.load", "sample.clear", "file.add", "file.get", "export",
    "ai.checklist", "ai.answers", "ai.actions", "ai.summary", "ai.risks", "ai.job", "ai.permit", "ai.meeting", "ai.columns",
];

impl Plugin for This {
    fn id(&self) -> &'static str {
        "quality_safety"
    }

    fn migrations(&self) -> &'static [&'static str] {
        &[include_str!("../migrations/0001_init.sql")]
    }

    fn methods(&self) -> &'static [&'static str] {
        METHODS
    }

    fn call(&self, app: &App, method: &str, args: &Value) -> Rpc {
        match method {
            "rev" => Ok(json!({ "rev": db::rev(&app.db()?)? })),
            "staff" | "stock" => others::call(app, method, args),
            m if m.starts_with("ai.") => ai::call(app, m, args),
            _ => {
                let env = app.env();
                app.write(|c| run(c, &env, "", method, args))
            }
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

    fn left_out(&self) -> &'static [(&'static str, &'static str)] {
        tools::LEFT_OUT
    }

    fn data(&self) -> &'static [Table] {
        tools::DATA
    }

    fn gives(&self) -> &'static [&'static str] {
        &[tools::DATES]
    }

    /// Approving needs a signature on the screen, so no tool does it. The assistant could still press for it there.
    fn also_asks(&self) -> &'static [&'static str] {
        &["inspection.approve"]
    }

    fn started(&self, app: &Arc<App>) {
        store::hold(app.db().ok());
    }

    fn wants(&self) -> Wants {
        Wants { tick: true, ..Wants::default() }
    }

    fn heard(&self, app: &App, method: &str, _params: &Value) -> Rpc {
        if method == "tick" {
            overview::notices(app)?;
        }
        Ok(Value::Null)
    }
}

/// `by` is empty for the person at the screen and `ASSISTANT` for a tool.
pub fn cx<'a>(c: &'a Connection, env: &'a Env, by: &str) -> Out<Cx<'a>> {
    let who = if by == ASSISTANT { by.to_string() } else { store::prefs(c)?["me"]["name"].as_str().unwrap_or_default().to_string() };
    Ok(Cx { c, env, who, now: now_ms() })
}

/// Everything that needs only the storage. The screen and the tools both come through here.
pub fn run(c: &Connection, env: &Env, by: &str, method: &str, args: &Value) -> Rpc {
    with(&cx(c, env, by)?, method, args)
}

/// The same at a given moment: the sample data is made in the past.
pub fn with(cx: &Cx, method: &str, args: &Value) -> Rpc {
    match method {
        "list" | "get" => {
            let list = method == "list";
            match args["kind"].as_str().unwrap_or_default() {
                "checklist" => if list { checklists::list(cx, args) } else { checklists::detail(cx, args) },
                "inspection" => if list { inspections::list(cx, args) } else { inspections::detail(cx, args) },
                "action" => if list { actions::list(cx, args) } else { actions::detail(cx, args) },
                "risk" | "register" | "control" => if list { risks::list(cx, args) } else { risks::detail(cx, args) },
                "job" | "meeting" => if list { jobs::list(cx, args) } else { jobs::detail(cx, args) },
                "permit" => if list { permits::list(cx, args) } else { permits::detail(cx, args) },
                "person" => if list { prefs::list(cx, args) } else { prefs::detail(cx, args) },
                _ => Err(user("error.invalid")),
            }
        }
        "history" => Ok(json!({ "rows": store::history(cx.c, args["id"].as_i64().unwrap_or(0))? })),
        "state" | "today" | "glance" => overview::call(cx, method, args),
        "export" => export::call(cx, method, args),
        "file.add" | "file.get" => store::files(cx, method, args),
        _ => match method.split('.').next().unwrap_or_default() {
            "checklist" | "ready" => checklists::call(cx, method, args),
            "inspection" => inspections::call(cx, method, args),
            "action" => actions::call(cx, method, args),
            "register" | "risk" | "control" | "packs" => risks::call(cx, method, args),
            "job" | "meeting" => jobs::call(cx, method, args),
            "permit" => permits::call(cx, method, args),
            "prefs" | "person" => prefs::call(cx, method, args),
            "sheet" => sheet::call(cx, method, args),
            "sample" => sample::call(cx, method, args),
            _ => Err(not_found(method)),
        },
    }
}
