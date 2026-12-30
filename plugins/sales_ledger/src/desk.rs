//! Everything the screen and the tools can ask of the ledger, by name. The caller holds the transaction.
use crate::cx::Cx;
use crate::rpc::{Fault, NOT_FOUND, Rpc};
use crate::{chase, customers, draft, files, items, ledger, payments, prefs, report, sales, sample, share, state, statement};
use serde_json::Value;

/// These change nothing, so they do not wait for a writer.
pub const READS: [&str; 26] = [
    "state", "rev", "sales.list", "sale.get", "sale.check", "sale.form", "sale.delete_check", "statement", "statement.sample", "statement.file", "price.history", "payment.get", "payment.check",
    "payment.delete_check", "ledger", "ledger.file", "report", "export", "sample.text", "sample.check", "customer.deals", "item.deals", "draft.get", "draft.undo_check", "share.month_sales",
    "share.receivables",
];
pub const WRITES: [&str; 20] = [
    "sale.save", "sale.delete", "payment.save", "payment.delete", "customer.save", "customer.hide", "customer.delete", "item.save", "item.hide", "item.delete", "settings.save", "draft.edit",
    "draft.pick", "draft.apply", "draft.undo", "draft.discard", "draft.stop", "chase.edit", "sample.load", "sample.clear",
];

pub fn run(cx: &Cx, name: &str, args: &Value) -> Rpc {
    match name {
        "state" => state::state(cx),
        "rev" => state::rev(cx),
        "sales.list" => sales::list(cx, args),
        "sale.get" => sales::get(cx, args),
        "sale.check" => sales::check(cx, args),
        "sale.form" => sales::form(cx, args),
        "sale.save" => sales::save(cx, args),
        "sale.delete_check" => sales::delete_check(cx, args),
        "sale.delete" => sales::delete(cx, args),
        "price.history" => sales::price_history(cx, args),
        "statement" => statement::show(cx, args),
        "statement.sample" => statement::sample(cx, args),
        "statement.file" => statement::file(cx, args),
        "payment.get" => payments::get(cx, args),
        "payment.check" => payments::check(cx, args),
        "payment.save" => payments::save(cx, args),
        "payment.delete_check" => payments::delete_check(cx, args),
        "payment.delete" => payments::delete(cx, args),
        "ledger" => ledger::show(cx, args),
        "ledger.file" => ledger::file(cx, args),
        "report" => report::show(cx, args),
        "export" => files::export(cx, args),
        "customer.save" => customers::save(cx, args),
        "customer.hide" => customers::hide(cx, args),
        "customer.deals" => customers::deals(cx, args),
        "customer.delete" => customers::delete(cx, args),
        "item.save" => items::save(cx, args),
        "item.hide" => items::hide(cx, args),
        "item.deals" => items::deals(cx, args),
        "item.delete" => items::delete(cx, args),
        "settings.save" => prefs::save(cx, args),
        "draft.get" => draft::get(cx, args),
        "draft.edit" => draft::edit(cx, args),
        "draft.pick" => draft::pick(cx, args),
        "draft.apply" => draft::apply(cx, args),
        "draft.undo_check" => draft::undo_check(cx, args),
        "draft.undo" => draft::undo(cx, args),
        "draft.discard" => draft::discard(cx, args),
        "draft.stop" => draft::stop(cx, args),
        "chase.edit" => chase::edit(cx, args),
        "sample.text" => sample::text(cx),
        "sample.check" => sample::check(cx),
        "sample.load" => sample::load(cx),
        "sample.clear" => sample::clear(cx),
        "share.month_sales" => share::month_sales(cx, args),
        "share.receivables" => share::receivables(cx, args),
        _ => Err(Fault(NOT_FOUND, format!("method not found: {name}"))),
    }
}
