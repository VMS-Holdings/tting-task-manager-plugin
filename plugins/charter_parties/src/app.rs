//! What the plugin is made of. `call` is the whole list of what the screen can ask for.
use crate::save::{self, By};
use crate::{acts, alerts, clock, copy, csv, doc, due, files, list, options, others, paper, plan, read, reads, sample, schedule, store, tasks, tools, turns, view, write};
use plugin_kit::rpc::{Out, Rpc, not_found, s};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{Asked, Edit, Plan, Tool};
use plugin_kit::{App, Plugin, Table, Wants, db};
use std::sync::Arc;

pub struct This;

pub fn id_of(args: &Value, key: &str) -> i64 {
    args[key].as_i64().unwrap_or(0)
}

fn state(app: &App) -> Rpc {
    let all = store::all(app)?;
    let badge = due::urgent(&due::all(app, &all));
    Ok(json!({ "rev": all.rev, "today": clock::show_day(clock::today()), "count": all.charters().count(), "sample": all.recs.iter().any(|r| r.sample), "badge": badge, "settings": all.settings }))
}

/// The terms on the screen, calculated and not stored.
fn calc(app: &App, args: &Value) -> Rpc {
    let (kind, _) = save::kind_side(args)?;
    let c = app.db()?;
    let mut bad = vec![];
    let mut terms = doc::whole(&kind, &args["doc"], &mut bad);
    if kind != "tc" && terms["max"].as_str().and_then(crate::num::dec).is_some_and(crate::num::Frac::is_zero) {
        terms["max"] = Value::Null;
    }
    let r = args["id"].as_i64().map_or(Ok(None), |id| store::get(&c, id))?.filter(|r| r.kind == kind);
    let a = r.as_ref().map_or(Ok(view::Around::default()), |r| view::around(&c, r))?;
    let shown = view::calc(&store::settings(&c)?, &kind, &terms, &a);
    bad.extend(crate::check::all(&kind, &terms, r.as_ref().is_none_or(|r| r.template.is_none())));
    if shown.too_many {
        bad.push(doc::Bad::new("cycle", "too_many_turns"));
    }
    Ok(json!({ "calc": shown.calc, "checks": view::checks(&kind, &terms, r.map(|_| a.lifts.len())), "bad": bad.iter().map(doc::Bad::json).collect::<Vec<_>>() }))
}

pub fn delete(app: &App, args: &Value) -> Rpc {
    let n = app.write(|c| Ok(json!({ "n": save::delete(c, &save::ids(args), args["liftings"] == "delete")? })))?;
    files::sweep(app);
    Ok(n)
}

/// Calls that write in one transaction.
fn change(app: &App, method: &str, args: &Value) -> Rpc {
    let me = By::new(app, "me");
    let (id, n) = (id_of(args, "id"), id_of(args, "n"));
    let on = args["on"] != false;
    app.write(|c| match method {
        "save" => save::save(c, args, &me),
        "status" => save::set_status(c, id, &s(args, "status"), args["liftings"] == true, &args["back"], &me),
        "cancel" => save::cancel(c, id, &s(args, "status"), args["liftings"] == true, &me),
        "bulk" => save::bulk(c, args, &me),
        "plan.make" => plan::make(c, args, &me),
        "turn.mark" => turns::mark(c, id, n, &s(args, "state"), &args["seen"], &args["back"], &me),
        "turn.cut" => turns::cut(c, id, args, &me),
        "turn.uncut" => turns::uncut(c, id, id_of(args, "cut"), &me),
        "turn.carry" => turns::carry(c, id, &me),
        "turn.forget" => turns::forget(c, id, n, &args["back"], &me),
        "notice.make" => save::make_notices(c, id, &s(args, "at"), &s(args, "text"), None, &me),
        "notice.sent" => save::notice_sent(c, id, &s(args, "notice"), on, &me),
        "option.set" => options::set(c, id, args, &me),
        "laycan.ok" => save::laycan_ok(c, id, on),
        "task.save" => tasks::save(c, args),
        "task.state" => tasks::set_state(c, id_of(args, "task"), &s(args, "state")),
        "task.delete" => tasks::delete(c, id_of(args, "task")),
        "task.restore" => tasks::restore(c, &args["task"]),
        "template.save" => copy::save_template(c, args, &me),
        "template.delete" => Ok(json!({ "n": copy::delete_template(c, id_of(args, "template"))? })),
        "read.add" => read::add(c, args, &me),
        "file.rename" => files::rename(c, id_of(args, "file"), &s(args, "name")),
        "view.save" => list::save_view(c, args),
        "view.delete" => list::delete_view(c, id_of(args, "view")),
        "settings.save" => {
            let refused = store::save_settings(c, &args["set"])?;
            Ok(json!({ "settings": store::settings(c)?, "refused": refused }))
        }
        "sample.clear" => sample::clear(c),
        _ => Err(not_found(method)),
    })
}

fn log(app: &App, args: &Value) -> Rpc {
    let (rows, more) = store::log(&app.db()?, id_of(args, "id"), args["before"].as_i64(), 200)?;
    Ok(json!({ "rows": rows, "more": more }))
}

impl Plugin for This {
    fn id(&self) -> &'static str {
        "charter_parties"
    }

    fn migrations(&self) -> &'static [&'static str] {
        &[include_str!("../migrations/0001_init.sql")]
    }

    fn methods(&self) -> &'static [&'static str] {
        &[
            "rev", "state", "due", "widget", "list", "open", "new", "calc", "save", "status", "cancel", "copy", "delete", "delete.about", "bulk", "plan", "plan.make", "turn.mark", "turn.cut",
            "turn.uncut", "turn.carry", "turn.forget", "notice.make", "notice.sent", "option.look", "option.set", "options", "laycan.ok", "task.save", "task.state", "task.delete", "task.restore",
            "templates", "template.save", "template.delete", "file.put", "file.add", "file.rename", "file.out", "file.delete", "views", "view.save", "view.delete", "log", "schedule", "suggest",
            "read.sample", "read", "read.apply", "read.set", "read.add", "write", "paper", "paper.save", "csv", "settings.save", "sample.load", "sample.clear",
        ]
    }

    fn call(&self, app: &App, method: &str, args: &Value) -> Rpc {
        let db = || -> Out<_> { app.db() };
        match method {
            "rev" => Ok(json!({ "rev": db::rev(&db()?)? })),
            "state" => state(app),
            "due" => due::list(app, &s(args, "kind"), &s(args, "q"), usize::try_from(args["limit"].as_i64().unwrap_or(200)).unwrap_or(1).clamp(1, 1_000)),
            "widget" if args["what"] == "hire" => due::month(app),
            "widget" => due::next(app),
            "list" => list::page(app, args),
            "open" => view::of(&db()?, id_of(args, "id")),
            "new" => {
                let (kind, side) = save::kind_side(args)?;
                copy::new(&db()?, &kind, &side, args["template"].as_i64())
            }
            "calc" => calc(app, args),
            "copy" => copy::copy(&db()?, id_of(args, "id"), args["side"] == "other"),
            "delete" => delete(app, args),
            "delete.about" => save::about(&db()?, &save::ids(args)),
            "plan" => plan::look(&db()?, args),
            "option.look" => options::look(&store::need(&db()?, id_of(args, "id"))?, &s(args, "ext")),
            "options" => Ok(options::list(&*store::all(app)?, &s(args, "state"), &s(args, "what"), &s(args, "q"))),
            "templates" => copy::templates(&db()?, &s(args, "kind")),
            "file.put" => files::put(&app.env(), args),
            "file.add" => files::add(app, args),
            "file.out" => files::out(app, id_of(args, "file")),
            "file.delete" => {
                let v = app.write(|c| files::delete(c, id_of(args, "file")))?;
                files::sweep(app);
                Ok(v)
            }
            "views" => Ok(json!({ "rows": list::views(&db()?)? })),
            "log" => log(app, args),
            "schedule" => schedule::read(app, args),
            "suggest" => others::suggest(app, args),
            "read.sample" => Ok(json!({ "text": read::SAMPLE })),
            "read" => read::read(app, args),
            "read.apply" => read::apply(&db()?, args),
            "read.set" => read::changes(&db()?, args),
            "write" => write::write(app, args),
            "paper" => paper::look(app, args),
            "paper.save" => paper::save(app, args),
            "csv" => csv::save(app, args),
            "sample.load" => sample::load(app),
            _ if self.methods().contains(&method) => change(app, method, args),
            _ => Err(not_found(method)),
        }
    }

    fn tools(&self) -> &'static [Tool] {
        tools::TOOLS
    }

    fn tool(&self, app: &App, name: &str, args: &Value) -> Rpc {
        reads::answer(app, name, args)
    }

    fn edits(&self) -> &'static [Edit] {
        tools::EDITS
    }

    fn plan(&self, asked: &Asked) -> Out<Plan> {
        acts::plan(asked)
    }

    fn left_out(&self) -> &'static [(&'static str, &'static str)] {
        tools::LEFT_OUT
    }

    fn data(&self) -> &'static [Table] {
        tools::DATA
    }

    fn gives(&self) -> &'static [&'static str] {
        &["charter_parties_dates", "charter_parties_terms"]
    }

    fn also_asks(&self) -> &'static [&'static str] {
        &["sample.clear"]
    }

    fn wants(&self) -> Wants {
        Wants { tick: true, ..Wants::default() }
    }

    fn started(&self, app: &Arc<App>) {
        others::started(app);
        let app = app.clone();
        std::thread::spawn(move || files::sweep(&app));
    }

    fn heard(&self, app: &App, method: &str, _params: &Value) -> Rpc {
        if method == "tick" {
            files::sweep(app);
            alerts::tick(app);
        }
        Ok(Value::Null)
    }
}
