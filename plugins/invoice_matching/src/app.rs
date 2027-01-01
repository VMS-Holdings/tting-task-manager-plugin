//! What the plugin is made of. `call` is the whole list of what the screen can ask for.
use crate::{ask, costs, export, files, invoices, limits, list, orders, rates, reader, sample, suppliers, tables, tools};
use plugin_kit::rpc::{Out, Rpc, not_found, s};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{Asked, Edit, Plan, Tool};
use plugin_kit::{App, Plugin, Table, db};
use std::sync::Arc;

pub struct This;

impl Plugin for This {
    fn id(&self) -> &'static str {
        "invoice_matching"
    }

    fn migrations(&self) -> &'static [&'static str] {
        &[include_str!("../migrations/0001_init.sql")]
    }

    fn methods(&self) -> &'static [&'static str] {
        &[
            "state", "rev", "invoices", "invoice.get", "invoice.save", "invoice.decide", "invoice.reopen", "invoice.account", "invoice.suggest", "invoice.maybe", "invoice.rate", "invoice.ask", "invoice.delete", "invoice.read",
            "invoice.stop", "invoice.paste", "table.read", "file.add", "file.get", "file.page", "file.delete", "file.place", "orders", "order.get", "order.save", "order.delete", "order.read", "note.read", "order.received", "job",
            "job.stop", "costs", "cost.save", "cost.add_many", "cost.delete", "kind.add", "suppliers", "supplier.get", "supplier.save", "supplier.merge", "supplier.delete", "memory.delete", "account.delete", "settings.get",
            "settings.try", "settings.save", "fold", "export", "sample.load", "sample.clear", "sample.read", "widgets",
        ]
    }

    fn call(&self, app: &App, method: &str, args: &Value) -> Rpc {
        match method.split_once('.').map_or(method, |(first, _)| first) {
            "invoice" | "invoices" => invoice(app, method, args),
            "file" | "table" | "job" | "note" | "sample" | "export" => document(app, method, args),
            "order" | "orders" | "cost" | "costs" | "kind" => expected(app, method, args),
            _ => other(app, method, args),
        }
    }

    fn started(&self, app: &Arc<App>) {
        reader::open(app);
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
}

fn id(args: &Value) -> i64 {
    args["id"].as_i64().unwrap_or_default()
}

fn invoice(app: &App, method: &str, args: &Value) -> Rpc {
    match method {
        "invoices" => list::list(&app.db()?, args),
        "invoice.get" => invoices::get(&app.db()?, args),
        "invoice.save" if args["dry"] == true => {
            // The same work, taken back.
            let mut c = app.db()?;
            let t = c.transaction()?;
            let shown = invoices::save(&t, args, "me");
            t.rollback()?;
            shown
        }
        "invoice.save" => app.write(|c| invoices::save(c, args, "me")),
        "invoice.decide" => app.write(|c| invoices::decide(c, args, "me")),
        "invoice.reopen" => app.write(|c| invoices::reopen(c, id(args), "me")),
        "invoice.account" => app.write(|c| invoices::account(c, id(args), &s(args, "how"), "me")),
        "invoice.suggest" => ask::suggest(app, id(args)),
        "invoice.maybe" => app.write(|c| invoices::maybe(c, args, "me")),
        "invoice.rate" => rates::rate(app, args),
        "invoice.ask" => ask::letter(app, id(args), &s(args, "lang")),
        "invoice.delete" => app.write(|c| invoices::delete(c, id(args), &app.env().data)),
        "invoice.stop" => app.write(|c| reader::stop(c, id(args)).map(|()| json!({}))),
        "invoice.read" => {
            app.write(|c| reader::again(c, id(args), &s(args, "lines")).map(|()| json!({})))?;
            reader::wake(app);
            Ok(json!({}))
        }
        "invoice.paste" => {
            let made = app.write(|c| {
                let ai = reader::may_ask(c, args["ai"].as_bool())?;
                Ok(json!({ "id": files::paste(c, args["text"].as_str().unwrap_or_default(), ai, false, "me")? }))
            })?;
            reader::wake(app);
            Ok(made)
        }
        _ => Err(not_found(method)),
    }
}

fn document(app: &App, method: &str, args: &Value) -> Rpc {
    match method {
        "table.read" => tables::read(app, args),
        "file.add" => files::add(app, args),
        "file.get" => files::view(app, args),
        "file.page" => files::page(app, args),
        "file.place" => files::place(app, args),
        "file.delete" => app.write(|c| files::delete(c, id(args), &app.env().data, "me")),
        "note.read" => reader::read_note(app, args),
        "job" => Ok(reader::job(&s(args, "job"))),
        "job.stop" => {
            reader::stop_job(&s(args, "job"));
            Ok(json!({}))
        }
        "export" => export::write(app, args),
        "sample.load" => app.write(|c| sample::load(c, &app.env())),
        "sample.clear" => app.write(|c| sample::clear(c, &app.env().data)),
        "sample.read" => read_sample(app, args["ai"].as_bool(), "me"),
        _ => Err(not_found(method)),
    }
}

pub fn read_sample(app: &App, ai: Option<bool>, who: &str) -> Rpc {
    let made = app.write(|c| {
        let ai = reader::may_ask(c, ai)?;
        Ok(json!({ "id": files::paste(c, &sample::text(), ai, true, who)? }))
    })?;
    reader::wake(app);
    Ok(made)
}

fn expected(app: &App, method: &str, args: &Value) -> Rpc {
    let rows = || args["rows"].as_array().map(Vec::as_slice).unwrap_or_default();
    match method {
        "orders" => orders::list(&app.db()?, args, args["limit"].as_u64().unwrap_or(100).clamp(1, 5000) as usize),
        "order.get" => orders::json(&app.db()?, id(args)),
        "order.save" => app.write(|c| orders::save(c, args)),
        "order.delete" => app.write(|c| orders::delete(c, id(args), &app.env().data)),
        "order.received" => app.write(|c| orders::received(c, id(args), rows())),
        "order.read" => reader::read_order(app, args),
        "costs" => costs::list(&app.db()?, args, |k| app.t(&format!("kind.{k}"), &[])),
        "cost.save" => app.write(|c| costs::save(c, args)),
        "cost.add_many" => app.write(|c| costs::add_many(c, rows())),
        "cost.delete" => app.write(|c| costs::delete(c, id(args))),
        "kind.add" => app.write(|c| costs::add_kind(c, &s(args, "name"))),
        _ => Err(not_found(method)),
    }
}

fn other(app: &App, method: &str, args: &Value) -> Rpc {
    match method {
        "state" => list::state(&app.db()?),
        "rev" => Ok(json!({ "rev": db::rev(&app.db()?)? })),
        "widgets" => list::widgets(&app.db()?),
        "fold" => app.write(|c| {
            db::put_setting(c, "folded", &json!(args["folded"] == true))?;
            Ok(json!({}))
        }),
        "suppliers" => suppliers::list(&app.db()?, &s(args, "q")),
        "supplier.get" => suppliers::json(&app.db()?, id(args)),
        "supplier.save" => app.write(|c| suppliers::save(c, args)),
        "supplier.merge" => app.write(|c| suppliers::merge(c, args["from"].as_i64().unwrap_or_default(), args["into"].as_i64().unwrap_or_default(), "me")),
        "supplier.delete" => app.write(|c| suppliers::delete(c, id(args))),
        "memory.delete" => app.write(|c| suppliers::forget(c, id(args))),
        "account.delete" => app.write(|c| suppliers::drop_account(c, id(args))),
        "settings.get" => limits::get(&app.db()?),
        "settings.try" => limits::attempt(&app.db()?, args),
        "settings.save" => app.write(|c| limits::save(c, args)),
        _ => Err(not_found(method)),
    }
}
