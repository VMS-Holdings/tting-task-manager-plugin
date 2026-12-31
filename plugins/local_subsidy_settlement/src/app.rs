//! What the plugin is made of. `READS`, `WRITES` and `ASKS` are the whole list of what the screen can ask for.
use crate::{ai, bank, form, grant, lines, project, report, review, sample, spend, tools, undo};
use plugin_kit::rpc::{BAD_PARAMS, Fault, NOT_FOUND, Out, Rpc, USER_ERROR, not_found, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{self, Value, json};
use plugin_kit::tools::{Asked, Edit, Plan, Tool};
use plugin_kit::{App, Env, Plugin, Table, db, now_ms};

pub struct This;

pub type Do = fn(&Connection, &Env, &Value) -> Rpc;
type Ask = fn(&App, &Value) -> Rpc;

const READS: &[(&str, Do)] = &[
    ("rev", |c, _, _| Ok(json!({ "rev": db::rev(c)? }))),
    ("state", project::state),
    ("lines", lines::read),
    ("detail", lines::detail),
    ("unpaid", spend::unpaid),
    ("spendings", spend::to_cancel),
    ("split", project::split),
    ("review", review::read),
    ("report", report::read),
    ("form.get", form::get),
    ("form.preview", report::preview),
    ("widget", review::widget),
    ("bank.read", bank::read),
    ("report.export", report::export),
];

/// Each in one transaction.
const WRITES: &[(&str, Do)] = &[
    ("open", project::open),
    ("project.save", project::save),
    ("project.delete", project::remove),
    ("category.delete", project::delete_category),
    ("bank.save", bank::save),
    ("line.add", bank::add),
    ("line.save", lines::save),
    ("lines.kind", lines::kind),
    ("lines.category", lines::category),
    ("lines.take", lines::take),
    ("lines.drop", lines::drop),
    ("lines.delete", lines::delete),
    ("spend.save", spend::save),
    ("spend.link", spend::link),
    ("spend.unlink", spend::unlink),
    ("spend.delete", spend::delete),
    ("refund.save", spend::refund),
    ("cancel.save", spend::cancel),
    ("cancel.delete", spend::delete_cancel),
    ("deny.save", spend::deny),
    ("account.balance", bank::set_balance),
    ("review.set", review::set),
    ("return.save", review::save_return),
    ("return.delete", review::delete_return),
    ("reason.save", review::save_reason),
    ("form.save", form::save),
    ("form.delete", form::delete),
    ("undo", |c, _, a| undo::undo(c, &s(a, "token"), now_ms())),
    ("sample.load", sample::load),
    ("sample.clear", sample::clear),
];

/// Those that may ask the model, so they open the storage themselves and only for a moment.
const ASKS: &[(&str, Ask)] =
    &[("matches", ai::matches), ("grant.read", grant::read), ("suggest", ai::suggest), ("form.read", ai::read_form), ("reason.draft", ai::draft)];

const NAMES: [&str; READS.len() + WRITES.len() + ASKS.len()] = {
    let mut all = [""; READS.len() + WRITES.len() + ASKS.len()];
    let mut n = 0;
    while n < all.len() {
        all[n] = if n < READS.len() {
            READS[n].0
        } else if n < READS.len() + WRITES.len() {
            WRITES[n - READS.len()].0
        } else {
            ASKS[n - READS.len() - WRITES.len()].0
        };
        n += 1;
    }
    all
};

/// One method, with every way it can end that is not a success as an error.
pub fn run(app: &App, method: &str, a: &Value) -> Rpc {
    if let Some((_, f)) = READS.iter().find(|x| x.0 == method) {
        f(&app.db()?, &app.env(), a)
    } else if let Some((_, f)) = WRITES.iter().find(|x| x.0 == method) {
        let env = app.env();
        app.write(|c| f(c, &env, a))
    } else if let Some((_, f)) = ASKS.iter().find(|x| x.0 == method) {
        f(app, a)
    } else {
        Err(not_found(method))
    }
}

/// A refusal that travelled as an error.
pub fn refusal(f: &Fault) -> Option<Value> {
    serde_json::from_str(&f.1).ok().filter(|v: &Value| f.0 == USER_ERROR && v.is_object())
}

impl Plugin for This {
    fn id(&self) -> &'static str {
        "local_subsidy_settlement"
    }

    fn migrations(&self) -> &'static [&'static str] {
        &[include_str!("../migrations/0001_init.sql")]
    }

    fn methods(&self) -> &'static [&'static str] {
        &NAMES
    }

    fn call(&self, app: &App, method: &str, args: &Value) -> Rpc {
        let fault = match run(app, method, args) {
            Ok(v) => return Ok(v),
            Err(f) => f,
        };
        // The answer of these is drawn at once, so there is no place for a refusal in it.
        let drawn = ["state", "lines", "unpaid", "spendings", "split", "review", "report", "form.preview"].contains(&method);
        match refusal(&fault) {
            Some(v) if drawn => Err(user(v["refused"]["key"].as_str().unwrap_or("error.no_project"))),
            Some(v) => Ok(v),
            None => {
                if fault.0 == BAD_PARAMS || fault.0 == NOT_FOUND {
                    eprintln!("{method}: {}", fault.1);
                }
                Err(fault)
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
        &[
            ("rev", "A counter the screen uses to notice changes. It says nothing by itself."),
            ("open", "Which project and tab the window shows. The tools name their project."),
            ("widget", "The same numbers as `review`, cut to the size of a widget."),
        ]
    }

    fn data(&self) -> &'static [Table] {
        tools::DATA
    }

    fn gives(&self) -> &'static [&'static str] {
        &["local_subsidy_settlement_dates"]
    }
}
