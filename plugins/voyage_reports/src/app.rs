//! What the plugin is made of. `call` is the whole list of what the screen can ask for.
use crate::model::Kind;
use crate::store::{self, UNSAVED};
use crate::{data, files, inbox, mail, paper, read, sample, tools, view};
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use plugin_kit::rpc::{Out, Rpc, not_found, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{Asked, Edit, Plan, Tool};
use plugin_kit::{App, Plugin, Table, db};
use std::sync::Arc;

pub struct This;

const METHODS: &[&str] = &[
    "state", "rev", "fields", "look", "ship.page", "ship.save", "ship.suggest", "ship.number", "ship.delete", "list", "report.open", "report.new", "report.save", "report.accept",
    "report.delete", "report.restore", "report.erase", "trash", "upload", "file.add", "file.remove", "file.open", "ports", "text.read", "sample.text", "remark", "why",
    "job.cancel", "send.list", "send.past", "message", "send.file", "send.mark", "inbox.read", "inbox.again", "inbox.save", "template.save", "template.delete", "template.try", "template.make",
    "voyages", "voyage", "export", "sample.load", "sample.clear", "sample.own", "widget",
];

impl Plugin for This {
    fn id(&self) -> &'static str {
        "voyage_reports"
    }

    fn migrations(&self) -> &'static [&'static str] {
        &[include_str!("../migrations/0001_init.sql")]
    }

    fn methods(&self) -> &'static [&'static str] {
        METHODS
    }

    fn call(&self, app: &App, method: &str, args: &Value) -> Rpc {
        let id = |k: &str| args[k].as_i64().unwrap_or(0);
        match method {
            "state" => view::state(app),
            "rev" => Ok(json!({ "rev": db::rev(&app.db()?)? })),
            "fields" => Ok(view::fields()),
            "look" => app.write(|c| {
                db::put_setting(c, "seen", &args["ship"])?;
                Ok(json!({}))
            }),
            "ship.page" => view::ship_page(app, id("ship")),
            "ship.save" => app.write(|c| {
                let (id, said) = store::save_ship(c, args["id"].as_i64(), &store::changes(args))?;
                let ship = id.map(|id| data::ship(c, id)).transpose()?;
                let ship = ship.map(|s| store::fuels_used(c, &s).map(|used| view::ship(&s, Some(used)))).transpose()?;
                Ok(json!({ "ship": ship, "errors": said.errors, "conflicts": said.conflicts }))
            }),
            "ship.suggest" => Ok(json!({ "short": store::suggest(&s(args, "name")) })),
            "ship.number" => view::next_number(app, args),
            "ship.delete" => cleaned(app, |c| Ok((json!({}), store::delete_ship(c, id("id"))?))),
            "list" => view::list(app, args),
            "report.open" => {
                let c = app.db()?;
                view::report(&c, &app.env(), &data::report(&c, id("id"))?)
            }
            "report.new" => {
                let c = app.db()?;
                let ship = data::ship(&c, id("ship"))?;
                if !ship.own {
                    return Err(user("error.received"));
                }
                view::report(&c, &app.env(), &store::blank(&c, &ship, kind(args)?)?)
            }
            "report.save" => {
                let env = app.env();
                let kind = if args["id"].is_null() { kind(args)? } else { Kind::Noon };
                app.write(|c| {
                    let (r, said) = store::save(c, args["id"].as_i64(), id("ship"), kind, &store::changes(args))?;
                    Ok(json!({ "report": view::report(c, &env, &r)?, "errors": said.errors, "conflicts": said.conflicts }))
                })
            }
            "report.accept" => reopened(app, id("id"), |c| store::accept(c, id("id"), &s(args, "check"), args["on"].as_bool().unwrap_or(true))),
            "report.delete" => app.write(|c| Ok(json!({ "n": store::set_deleted(c, &store::ids(args), true)? }))),
            "report.restore" => app.write(|c| Ok(json!({ "n": store::set_deleted(c, &store::ids(args), false)? }))),
            "report.erase" => cleaned(app, |c| {
                let (n, paths) = store::erase(c, &store::ids(args))?;
                Ok((json!({ "n": n }), paths))
            }),
            "trash" => view::trash(app),
            "upload" => files::upload(app, args),
            "file.add" => {
                let (name, bytes) = files::take(app, &s(args, "token"))?;
                reopened(app, id("report"), |c| {
                    store::writable(c, id("report"))?;
                    store::add_file(c, id("report"), &name, &bytes).map(|_| ())
                })
            }
            "file.remove" => {
                let env = app.env();
                cleaned(app, |c| {
                    if store::file(c, id("file"))?.report != id("report") {
                        return Err(user("error.gone"));
                    }
                    let path = store::remove_file(c, id("file"))?;
                    Ok((view::report(c, &env, &data::report(c, id("report"))?)?, vec![path]))
                })
            }
            "file.open" => {
                let c = app.db()?;
                let f = store::file(&c, id("id"))?;
                Ok(json!({ "name": f.name, "mime": f.mime, "data": BASE64_STANDARD.encode(store::file_bytes(&c, &f)?) }))
            }
            "ports" => view::find_ports(app, args),
            "text.read" => read::text(app, args),
            "sample.text" => read::sample_text(app, args),
            "remark" => read::remark(app, args),
            "why" => read::why(app, args),
            "job.cancel" => read::cancel(args),
            "send.list" => view::send_list(app, args),
            "send.past" => view::past_sends(app, args),
            "message" => mail::message(app, args),
            "send.file" => files::send_file(app, args),
            "send.mark" => app.write(|c| Ok(json!({ "n": mark(c, &store::ids(args), &s(args, "how"), Some(&s(args, "token")))? }))),
            "inbox.read" => inbox::read(app, args),
            "inbox.again" => inbox::again(app, args),
            "inbox.save" => inbox::save(app, args),
            "template.save" => app.write(|c| {
                let (t, conflicts) = store::save_template(c, args)?;
                Ok(json!({ "template": t.json(), "conflicts": conflicts }))
            }),
            "template.delete" => app.write(|c| store::delete_template(c, id("id")).map(|()| json!({}))),
            "template.try" => mail::try_template(app, args),
            "template.make" => read::template(app, args),
            "voyages" => view::voyages(app, id("ship")),
            "voyage" => paper::voyage(app, args),
            "export" => files::export(app, args),
            "sample.load" => {
                let env = app.env();
                app.write(|c| Ok(json!({ "added": sample::load(c, &env)? })))
            }
            "sample.clear" => cleaned(app, |c| {
                let (n, paths) = sample::clear(c)?;
                Ok((json!({ "n": n }), paths))
            }),
            "sample.own" => Ok(json!({ "n": sample::own_reports(&app.db()?)? })),
            "widget" => view::widget(app),
            _ => Err(not_found(method)),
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
        &[tools::LEGS]
    }

    fn left_out(&self) -> &'static [(&'static str, &'static str)] {
        tools::LEFT_OUT
    }

    fn started(&self, app: &Arc<App>) {
        let app = app.clone();
        std::thread::spawn(move || {
            let _ = app.write(|c| store::sweep(c).map(|()| Value::Null));
        });
    }
}

fn kind(args: &Value) -> Out<Kind> {
    Kind::of(&s(args, "kind")).ok_or_else(|| user("error.failed"))
}

/// Removes the files only once the rows that named them are gone for good.
fn cleaned(app: &App, work: impl FnOnce(&Connection) -> Out<(Value, Vec<String>)>) -> Rpc {
    let mut paths = vec![];
    let out = app.write(|c| {
        let (v, p) = work(c)?;
        paths = p;
        Ok(v)
    })?;
    store::remove_files(&app.db()?, &paths);
    Ok(out)
}

fn reopened(app: &App, id: i64, work: impl FnOnce(&Connection) -> Out<()>) -> Rpc {
    let env = app.env();
    app.write(|c| {
        work(c)?;
        view::report(c, &env, &data::report(c, id)?)
    })
}

/// Marks the reports that can be sent. `token`: what the message was made from, to notice a report that changed since.
pub fn mark(c: &Connection, ids: &[i64], how: &str, token: Option<&str>) -> Out<usize> {
    let mut ready = vec![];
    for id in ids {
        debug_assert_ne!(*id, UNSAVED);
        let (_, r) = store::writable(c, *id)?;
        if crate::check::stops(c, &r)? == 0 {
            ready.push(*id);
        }
    }
    if let Some(token) = token
        && mail::mark_token(c, ids)? != token
        && mail::mark_token(c, &ready)? != token
    {
        return Err(user("error.changed"));
    }
    if ready.is_empty() {
        return Err(user("error.blocked"));
    }
    store::mark_sent(c, &ready, how)
}
