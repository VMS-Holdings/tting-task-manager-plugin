//! What the plugin is made of. `METHODS` is the whole list of what the screen can ask for.
use crate::common::Cx;
use crate::{ai, alerts, assets, export, files, forecast, import, meters, names, notices, orders, others, parts, report, requests, sample, state, story, tools, works};
use plugin_kit::rpc::{Out, Rpc, not_found};
use plugin_kit::serde_json::Value;
use plugin_kit::tools::{Asked, Edit, Plan, Tool};
use plugin_kit::{App, Plugin, Wants, now_ms};
use std::sync::Arc;

pub struct This;

const METHODS: &[&str] = &[
    "state",
    "rev",
    "detail",
    "request.save",
    "request.approve",
    "request.decide",
    "request.read",
    "request.merge",
    "request.delete",
    "work.save",
    "work.set",
    "work.complete",
    "work.write",
    "work.cancel",
    "work.delete",
    "work.restore",
    "work.part",
    "work.part_state",
    "work.part_remove",
    "work.time",
    "work.time_remove",
    "work.cost",
    "work.cost_remove",
    "comment.save",
    "comment.delete",
    "cause.save",
    "cause.delete",
    "asset.save",
    "asset.status",
    "asset.status_delete",
    "asset.delete",
    "asset.restore",
    "history",
    "part.save",
    "part.stock",
    "part.delete",
    "part.restore",
    "forecast",
    "suggest",
    "order.save",
    "order.approve",
    "order.reject",
    "order.cancel",
    "order.complete",
    "order.reopen",
    "order.receive",
    "readings",
    "meter.save",
    "meter.delete",
    "reading.add",
    "reading.save",
    "reading.delete",
    "rule.save",
    "rule.delete",
    "alert.review",
    "alert.write",
    "alert.dismiss",
    "name.save",
    "name.delete",
    "choice.save",
    "choice.delete",
    "view.save",
    "view.delete",
    "prefs.save",
    "sample.load",
    "sample.count",
    "sample.clear",
    "report",
    "file.put",
    "file.get",
    "import.read",
    "import.plan",
    "import.run",
    "export.work",
    "export.works",
    "export.labels",
    "others.staff",
    "others.stock",
    "others.take_staff",
    "others.take_stock",
    "share.dates",
    "share.month_purchases",
    "ai.request",
    "ai.check",
    "ai.same",
    "ai.wrapup",
    "ai.brief",
    "ai.cause",
    "ai.alert",
    "ai.plate",
];

impl Plugin for This {
    fn id(&self) -> &'static str {
        "equipment_maintenance"
    }

    fn migrations(&self) -> &'static [&'static str] {
        &[include_str!("../migrations/0001_init.sql")]
    }

    fn methods(&self) -> &'static [&'static str] {
        METHODS
    }

    fn call(&self, app: &App, method: &str, args: &Value) -> Rpc {
        ready(app)?;
        match method {
            "others.staff" => others::staff(app, args),
            "others.stock" => others::stock(app, args),
            "others.take_staff" => others::take_staff(app, args),
            "others.take_stock" => others::take_stock(app, args),
            "ai.request" => ai::request(app, args),
            "ai.check" => ai::check(app, args),
            "ai.same" => ai::same(app, args),
            "ai.wrapup" => ai::wrapup(app, args),
            "ai.brief" => ai::brief(app, args),
            "ai.cause" => ai::cause(app, args),
            "ai.alert" => ai::alert(app, args),
            "ai.plate" => ai::plate(app, args),
            _ if WRITES.contains(&method) => {
                let env = app.env();
                app.write(|c| {
                    let out = write(&Cx { c, env: &env, now: now_ms() }, method, args)?;
                    // A piece of a file is nothing the screen shows yet.
                    if method != "file.put" {
                        plugin_kit::db::bump(c)?;
                    }
                    Ok(out)
                })
            }
            _ => read(&Cx { c: &app.db()?, env: &app.env(), now: now_ms() }, method, args),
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

    fn also_asks(&self) -> &'static [&'static str] {
        tools::ALSO_ASKS
    }

    fn wants(&self) -> Wants {
        Wants { tick: true, ..Wants::default() }
    }

    fn started(&self, app: &Arc<App>) {
        notices::started(app);
    }

    fn heard(&self, app: &App, method: &str, params: &Value) -> Rpc {
        notices::heard(app, method, params)
    }
}

/// Before the first call: the names and kinds a new plugin starts with.
pub fn ready(app: &App) -> Out<()> {
    if plugin_kit::db::setting(&app.db()?, "first")?.is_null() {
        let env = app.env();
        app.write(|c| names::first(&Cx { c, env: &env, now: now_ms() }).map(|()| Value::Null))?;
    }
    Ok(())
}

pub fn read(x: &Cx, method: &str, args: &Value) -> Rpc {
    match method {
        "state" => state::state(x, args),
        "rev" => state::rev(x, args),
        "detail" => state::detail(x, args),
        "history" => assets::history(x, args),
        "forecast" => forecast::forecast(x, args),
        "suggest" => forecast::suggest(x, args),
        "readings" => meters::readings(x, args),
        "sample.count" => sample::count(x, args),
        "report" => report::report(x, args),
        "file.get" => files::get(x, args),
        "import.read" => import::read(x, args),
        "import.plan" => import::plan(x, args),
        "share.dates" => others::share_dates(x, args),
        "share.month_purchases" => others::share_month_purchases(x, args),
        "export.work" => export::work(x, args),
        "export.works" => export::works(x, args),
        "export.labels" => export::labels(x, args),
        _ => Err(not_found(method)),
    }
}

const WRITES: &[&str] = &[
    "request.save",
    "request.approve",
    "request.decide",
    "request.read",
    "request.merge",
    "request.delete",
    "work.save",
    "work.set",
    "work.complete",
    "work.write",
    "work.cancel",
    "work.delete",
    "work.restore",
    "work.part",
    "work.part_state",
    "work.part_remove",
    "work.time",
    "work.time_remove",
    "work.cost",
    "work.cost_remove",
    "comment.save",
    "comment.delete",
    "cause.save",
    "cause.delete",
    "asset.save",
    "asset.status",
    "asset.status_delete",
    "asset.delete",
    "asset.restore",
    "part.save",
    "part.stock",
    "part.delete",
    "part.restore",
    "order.save",
    "order.approve",
    "order.reject",
    "order.cancel",
    "order.complete",
    "order.reopen",
    "order.receive",
    "meter.save",
    "meter.delete",
    "reading.add",
    "reading.save",
    "reading.delete",
    "rule.save",
    "rule.delete",
    "alert.review",
    "alert.write",
    "alert.dismiss",
    "name.save",
    "name.delete",
    "choice.save",
    "choice.delete",
    "view.save",
    "view.delete",
    "prefs.save",
    "sample.load",
    "sample.clear",
    "file.put",
    "import.run",
];

/// One change, inside the caller's transaction. The tools use it too.
pub fn write(x: &Cx, method: &str, args: &Value) -> Rpc {
    match method {
        "request.save" => requests::save(x, args),
        "request.approve" => requests::approve(x, args),
        "request.decide" => requests::decide(x, args),
        "request.read" => requests::read(x, args),
        "request.merge" => requests::merge(x, args),
        "request.delete" => requests::delete(x, args),
        "work.save" => works::save(x, args),
        "work.set" => works::set(x, args),
        "work.complete" => works::complete(x, args),
        "work.write" => works::write(x, args),
        "work.cancel" => works::cancel(x, args),
        "work.delete" => works::delete(x, args),
        "work.restore" => works::restore(x, args),
        "work.part" => works::part(x, args),
        "work.part_state" => works::part_state(x, args),
        "work.part_remove" => works::part_remove(x, args),
        "work.time" => works::time(x, args),
        "work.time_remove" => works::time_remove(x, args),
        "work.cost" => works::cost(x, args),
        "work.cost_remove" => works::cost_remove(x, args),
        "comment.save" => story::comment_save(x, args),
        "comment.delete" => story::comment_delete(x, args),
        "cause.save" => story::cause_save(x, args),
        "cause.delete" => story::cause_delete(x, args),
        "asset.save" => assets::save(x, args),
        "asset.status" => assets::status(x, args),
        "asset.status_delete" => assets::status_delete(x, args),
        "asset.delete" => assets::delete(x, args),
        "asset.restore" => assets::restore(x, args),
        "part.save" => parts::save(x, args),
        "part.stock" => parts::stock(x, args),
        "part.delete" => parts::delete(x, args),
        "part.restore" => parts::restore(x, args),
        "order.save" => orders::save(x, args),
        "order.approve" => orders::approve(x, args),
        "order.reject" => orders::reject(x, args),
        "order.cancel" => orders::cancel(x, args),
        "order.complete" => orders::complete(x, args),
        "order.reopen" => orders::reopen(x, args),
        "order.receive" => orders::receive(x, args),
        "meter.save" => meters::meter_save(x, args),
        "meter.delete" => meters::meter_delete(x, args),
        "reading.add" => meters::reading_add(x, args),
        "reading.save" => meters::reading_save(x, args),
        "reading.delete" => meters::reading_delete(x, args),
        "rule.save" => meters::rule_save(x, args),
        "rule.delete" => meters::rule_delete(x, args),
        "alert.review" => alerts::review(x, args),
        "alert.write" => alerts::write(x, args),
        "alert.dismiss" => alerts::dismiss(x, args),
        "name.save" => names::name_save(x, args),
        "name.delete" => names::name_delete(x, args),
        "choice.save" => names::choice_save(x, args),
        "choice.delete" => names::choice_delete(x, args),
        "view.save" => names::view_save(x, args),
        "view.delete" => names::view_delete(x, args),
        "prefs.save" => names::prefs_save(x, args),
        "sample.load" => sample::load(x, args),
        "sample.clear" => sample::clear(x, args),
        "file.put" => files::put(x, args),
        "import.run" => import::run(x, args),
        _ => Err(not_found(method)),
    }
}
