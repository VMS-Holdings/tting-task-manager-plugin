//! What the plugin is made of. `call` is the whole list of what the screen can ask for.
use crate::check::{self, Book};
use crate::util::{Ctx, clock, id};
use crate::{accounts, agenda, ai, files, import, meetings, minutes, rows, rules, sample, sign, store, tools};
use plugin_kit::rpc::{Out, Rpc, not_found};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{Asked, Edit, Plan, Tool};
use plugin_kit::{App, Plugin, Table, db};

pub struct This;

impl Plugin for This {
    fn id(&self) -> &'static str {
        "coop_meetings"
    }

    fn migrations(&self) -> &'static [&'static str] {
        &[include_str!("../migrations/0001_init.sql")]
    }

    fn methods(&self) -> &'static [&'static str] {
        &[
            "state", "rev", "meeting.card", "meeting.open", "members.list", "records.list", "check", "agenda.list", "accounts.list", "minutes.get", "sign.get", "rules.get", "widget",
            "meeting.save", "meeting.delete", "row.save", "rows.remove", "undo", "members.copy", "import.read", "import.ai", "import.save", "template", "decide", "undecide",
            "items.defaults", "items.move", "items.fill", "accounts.pair", "minutes.save", "minutes.add", "minutes.skip", "minutes.approve", "minutes.reset", "sign.pick", "sign.mark",
            "confirm", "finalize", "reopen", "rules.save", "sample.load", "sample.clear", "export", "ai.rules", "ai.notes", "ai.pairs", "ai.minutes",
        ]
    }

    fn call(&self, app: &App, method: &str, args: &Value) -> Rpc {
        // Those that wait for the model, or make a file, look into the storage by themselves and do not hold it meanwhile.
        match method {
            "import.read" => return import::read(app, args),
            "import.ai" => return import::ai(app, args),
            "template" => return files::template(app, args),
            "export" => return files::export(app, args),
            "ai.rules" => return ai::rules(app, args),
            "ai.notes" => return ai::notes(app, args),
            "ai.pairs" => return ai::pairs(app, args),
            "ai.minutes" => return ai::minutes(app, args),
            _ => {}
        }
        let meeting = |c: &Connection, read: fn(&Ctx, &Connection, i64) -> Rpc| read(&Ctx::new(app, c)?, c, id(args, "meeting")?);
        if READS.contains(&method) {
            let c = &app.db()?;
            return match method {
                "rev" => Ok(json!({ "rev": db::rev(c)?, "today": clock(c)?.0 })),
                "state" => meetings::state(&Ctx::new(app, c)?, c),
                "meeting.card" => meetings::card(&Ctx::new(app, c)?, c, args),
                "meeting.open" => meetings::open(&Ctx::new(app, c)?, c, args),
                "members.list" => rows::members(c, args),
                "records.list" => Ok(Book::load(c, id(args, "meeting")?)?.records()),
                "check" => Ok(Book::load(c, id(args, "meeting")?)?.check()),
                "agenda.list" => meeting(c, agenda::list),
                "accounts.list" => accounts::list(c, id(args, "meeting")?),
                "minutes.get" => minutes::get(&Ctx::new(app, c)?, c, args),
                "sign.get" => meeting(c, sign::get),
                "rules.get" => rules::get(c),
                _ => meetings::widget(&Ctx::new(app, c)?, c),
            };
        }
        app.write(|c| write(&Ctx::new(app, c)?, c, method, args))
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
}

const READS: [&str; 13] =
    ["state", "rev", "meeting.card", "meeting.open", "members.list", "records.list", "check", "agenda.list", "accounts.list", "minutes.get", "sign.get", "rules.get", "widget"];

/// Everything that changes something, inside one transaction. The tools call this too, so that they are held to the same checks.
pub fn write(ctx: &Ctx, c: &Connection, method: &str, args: &Value) -> Rpc {
    match method {
        "meeting.save" => meetings::save(c, args),
        "meeting.delete" => meetings::delete(c, args),
        "row.save" => rows::save(ctx, c, args),
        "rows.remove" => rows::remove(c, args),
        "undo" => store::undo(c, args["undo"].as_str().unwrap_or_default()),
        "members.copy" => rows::copy(c, args),
        "import.save" => rows::import_save(c, args),
        "decide" => check::decide(c, args),
        "undecide" => check::undecide(c, args),
        "items.defaults" => agenda::defaults(ctx, c, args),
        "items.move" => agenda::shift(c, args),
        "items.fill" => agenda::fill(ctx, c, args),
        "accounts.pair" => accounts::pair(c, args),
        "minutes.save" => minutes::save(ctx, c, args),
        "minutes.add" => minutes::add(ctx, c, args),
        "minutes.skip" => minutes::skip(ctx, c, args),
        "minutes.approve" => minutes::approve(ctx, c, args),
        "minutes.reset" => minutes::reset(ctx, c, args),
        "sign.pick" => sign::pick(c, args),
        "sign.mark" => sign::mark(ctx, c, args),
        "confirm" => sign::confirm(ctx, c, args),
        "finalize" => sign::finalize(ctx, c, args),
        "reopen" => sign::reopen(c, args),
        "rules.save" => rules::save(c, args),
        "sample.load" => sample::load(ctx, c),
        "sample.clear" => sample::clear(c),
        _ => Err(not_found(method)),
    }
}
