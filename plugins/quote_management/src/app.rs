//! What the plugin is made of. The table below is the whole list of what the screen can ask for.
use crate::{bank, docs, files, mail, others, paper, pays, people, reader, recurring, report, sample, sheet, store, tools};
use plugin_kit::rpc::{Out, Rpc, not_found};
use plugin_kit::serde_json::Value;
use plugin_kit::tools::{Asked, Edit, Plan, Tool};
use plugin_kit::{App, Plugin, Table, Wants};

pub struct This;

type Method = fn(&App, &Value) -> Rpc;

macro_rules! methods {
    ($($name:literal => $work:path,)*) => {
        const NAMES: &[&str] = &[$($name),*];
        const WORK: &[(&str, Method)] = &[$(($name, $work)),*];
    };
}

methods! {
    "state" => store::state,
    "rev" => store::rev,
    "lookup" => store::lookup,
    "comments.list" => store::comment_list,
    "comments.save" => store::comment_save,
    "comments.delete" => store::comment_delete,
    "views.save" => store::view_save,
    "views.delete" => store::view_delete,
    "views.star" => store::view_star,
    "settings.save" => store::settings_save,
    "lists.save" => store::list_save,
    "lists.delete" => store::list_delete,
    "undo" => store::undo,
    "home" => report::home,
    "summary" => report::summary,
    "todos" => report::todos,
    "reports.run" => report::run,
    "reports.statement" => report::statement,
    "widget" => report::widget,
    "docs.list" => docs::list,
    "docs.get" => docs::get,
    "docs.blank" => docs::blank,
    "docs.calc" => docs::calc,
    "docs.prices" => docs::prices,
    "docs.pick" => docs::pick,
    "docs.save" => docs::save,
    "docs.status" => docs::status,
    "docs.delete" => docs::delete,
    "docs.bulk" => docs::bulk,
    "docs.promise" => docs::promise,
    "docs.lose" => docs::lose,
    "docs.unlose" => docs::unlose,
    "docs.deliveries" => docs::deliveries,
    "docs.last" => docs::last,
    "docs.columns" => docs::columns,
    "recurring.list" => recurring::list,
    "recurring.get" => recurring::get,
    "recurring.save" => recurring::save,
    "recurring.status" => recurring::status,
    "recurring.run" => recurring::run,
    "recurring.delete" => recurring::delete,
    "pays.list" => pays::list,
    "pays.get" => pays::get,
    "pays.blank" => pays::blank,
    "pays.calc" => pays::calc,
    "pays.save" => pays::save,
    "pays.delete" => pays::delete,
    "pays.effect" => pays::effect,
    "pays.batch" => pays::batch,
    "credits.use" => pays::credit_use,
    "credits.back" => pays::credit_back,
    "customers.list" => people::customer_list,
    "customers.get" => people::customer_get,
    "customers.save" => people::customer_save,
    "customers.hide" => people::customer_hide,
    "customers.delete" => people::customer_delete,
    "items.list" => people::item_list,
    "items.get" => people::item_get,
    "items.save" => people::item_save,
    "items.hide" => people::item_hide,
    "items.delete" => people::item_delete,
    "prices.get" => people::price_get,
    "prices.save" => people::price_save,
    "prices.delete" => people::price_delete,
    "sample.load" => sample::load,
    "sample.clear" => sample::clear,
    "paper" => paper::paper,
    "pdf" => paper::pdf,
    "file.put" => files::put,
    "file.take" => files::take,
    "file.attach" => files::attach,
    "file.remove" => files::remove,
    "file.save" => files::save,
    "file.text" => files::text,
    "image.set" => files::image_set,
    "image.get" => files::image_get,
    "export" => sheet::export,
    "import.open" => sheet::import_open,
    "import.guess" => sheet::import_guess,
    "import.check" => sheet::import_check,
    "import.run" => sheet::import_run,
    "import.template" => sheet::import_template,
    "mail.draft" => mail::draft,
    "mail.write" => mail::write,
    "mail.check" => mail::check,
    "mail.send" => mail::send,
    "mail.cancel" => mail::cancel,
    "mail.retry" => mail::retry,
    "mail.list" => mail::list,
    "mail.connect" => mail::connect,
    "mail.test" => mail::test,
    "mail.disconnect" => mail::disconnect,
    "read.doc" => reader::doc,
    "read.customer" => reader::customer,
    "read.bank" => bank::read,
    "pays.match" => bank::again,
    "others.companies" => others::companies,
    "others.staff" => others::staff,
    "others.items" => others::items,
    "others.take" => others::take,
}

impl Plugin for This {
    fn id(&self) -> &'static str {
        "quote_management"
    }

    fn migrations(&self) -> &'static [&'static str] {
        &[include_str!("../migrations/0001_init.sql")]
    }

    fn methods(&self) -> &'static [&'static str] {
        NAMES
    }

    fn call(&self, app: &App, method: &str, args: &Value) -> Rpc {
        let (_, work) = WORK.iter().find(|(name, _)| *name == method).ok_or_else(|| not_found(method))?;
        work(app, args)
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

    fn left_out(&self) -> &'static [(&'static str, &'static str)] {
        tools::LEFT_OUT
    }

    fn gives(&self) -> &'static [&'static str] {
        tools::GIVES
    }

    fn also_asks(&self) -> &'static [&'static str] {
        tools::ALSO_ASKS
    }

    fn wants(&self) -> Wants {
        Wants { tick: true, ..Wants::default() }
    }

    fn heard(&self, app: &App, method: &str, _params: &Value) -> Rpc {
        if method == "tick" {
            recurring::tick(app)?;
            mail::tick(app)?;
        }
        Ok(Value::Null)
    }
}
