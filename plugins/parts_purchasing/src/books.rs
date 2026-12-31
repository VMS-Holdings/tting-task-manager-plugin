//! Everything about ships, stock, cases and their documents, each method on a connection it is given.
use plugin_kit::rpc::{Rpc, not_found};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{Env, db};

mod cases;
pub mod clock;
mod compare;
pub mod cx;
mod deliveries;
pub mod fields;
mod home;
mod lines;
mod lists;
mod orders;
mod quotes;
mod requests;
mod sample;
mod ships;
mod stock;
mod sums;
mod suppliers;
mod undo;

use cx::{Cx, id};

/// Methods that change nothing. All others run in one transaction.
pub const READS: &[&str] = &[
    "rev",
    "frame",
    "home",
    "stock.list",
    "part.get",
    "stock.history",
    "stock.needs",
    "prices",
    "suppliers.list",
    "suppliers.get",
    "requests.list",
    "requests.get",
    "quotes.list",
    "quotes.get",
    "quote.get",
    "totals",
    "compare",
    "orders.plan",
    "orders.list",
    "orders.get",
    "orders.send_check",
    "deliveries.list",
    "deliveries.get",
    "deliveries.count",
    "sample.count",
];

/// One method of the contract. Also what the tools call, inside the transaction of a card.
pub fn run(env: &Env, c: &Connection, method: &str, args: &Value) -> Rpc {
    let cx = &Cx::new(env, c);
    if READS.contains(&method) {
        return read(cx, method, args);
    }
    let out = change(cx, method, args)?;
    db::bump(c)?;
    Ok(out)
}

fn read(cx: &Cx, method: &str, args: &Value) -> Rpc {
    match method {
        "rev" => Ok(json!({ "rev": db::rev(cx.c)? })),
        "frame" => ships::frame(cx, args),
        "home" => home::home(cx, args),
        "stock.list" => stock::list(cx, args),
        "part.get" => stock::get(cx, id(args, "id")?),
        "stock.history" => stock::history(cx, args),
        "stock.needs" => stock::needs(cx, args),
        "prices" => stock::prices(cx, args),
        "suppliers.list" => suppliers::list(cx, args),
        "suppliers.get" => suppliers::get(cx, id(args, "id")?),
        "requests.list" => requests::list(cx, args),
        "requests.get" => requests::get(cx, id(args, "id")?),
        "quotes.list" => quotes::list(cx, args),
        "quotes.get" => quotes::get(cx, id(args, "id")?),
        "quote.get" => quotes::get_quote(cx, args),
        "totals" => sums::preview(cx, args),
        "compare" => compare::compare(cx, args),
        "orders.plan" => compare::plan(cx, args),
        "orders.list" => orders::list(cx, args),
        "orders.get" if args["agreed"] == true => orders::agreed(cx, id(args, "id")?),
        "orders.get" => orders::get(cx, id(args, "id")?),
        "orders.send_check" => orders::send_check(cx, args),
        "deliveries.list" => deliveries::list(cx, args),
        "deliveries.get" => deliveries::get(cx, args),
        "deliveries.count" => deliveries::count(cx, args),
        "sample.count" => sample::count(cx),
        _ => Err(not_found(method)),
    }
}

fn change(cx: &Cx, method: &str, args: &Value) -> Rpc {
    match method {
        "ships.save" => ships::save(cx, args),
        "ships.delete" => ships::delete(cx, args),
        "places.save" => ships::save_place(cx, args),
        "places.delete" => ships::delete_place(cx, args),
        "prefs.save" => ships::save_prefs(cx, args),
        "columns.save" => ships::save_columns(cx, args),
        "part.save" => stock::save(cx, args),
        "part.delete" => stock::delete(cx, args),
        "stock.set" => stock::set(cx, args),
        "stock.use" => stock::use_up(cx, args),
        "stock.count" => stock::count(cx, args),
        "suppliers.save" => suppliers::save(cx, args),
        "suppliers.delete" => suppliers::delete(cx, args),
        "suppliers.rate" => suppliers::rate(cx, args),
        "suppliers.unrate" => suppliers::unrate(cx, args),
        "requests.save" => requests::save(cx, args),
        "requests.submit" => requests::submit(cx, args),
        "requests.withdraw" => requests::withdraw(cx, args),
        "requests.approve" => requests::approve(cx, args),
        "requests.unapprove" => requests::unapprove(cx, args),
        "requests.return" => requests::send_back(cx, args),
        "requests.copy" => requests::copy(cx, args),
        "requests.fill" => requests::fill(cx, args),
        "requests.delete" => requests::delete(cx, args),
        "quotes.save" => quotes::save(cx, args),
        "quotes.send" => quotes::send(cx, args),
        "quotes.finish" => quotes::finish(cx, args),
        "quotes.copy" => quotes::copy(cx, args),
        "quotes.delete" => quotes::delete(cx, args),
        "asked.mark" => quotes::mark(cx, args),
        "quote.save" => quotes::save_quote(cx, args),
        "rates.set" => quotes::set_rate(cx, args),
        "compare.hide" => quotes::hide(cx, args),
        "orders.from_quotes" => compare::make_orders(cx, args),
        "orders.save" => orders::save(cx, args),
        "orders.approve" => orders::approve(cx, args),
        "orders.send" => orders::send(cx, args),
        "orders.answer" => orders::answer(cx, args),
        "orders.take" => orders::take(cx, args),
        "orders.revise" => orders::revise(cx, args),
        "orders.cancel" => orders::cancel(cx, args),
        "orders.elsewhere" => orders::elsewhere(cx, args),
        "orders.finish" => orders::finish(cx, args),
        "orders.delete" => orders::delete(cx, args),
        "progress.add" => orders::add_progress(cx, args),
        "progress.edit" => orders::edit_progress(cx, args),
        "deliveries.save" => deliveries::save(cx, args),
        "deliveries.confirm" => deliveries::confirm(cx, args),
        "deliveries.unconfirm" => deliveries::unconfirm(cx, args),
        "deliveries.delete" => deliveries::delete(cx, args),
        "cases.close" => cases::close(cx, args),
        "cases.open" => cases::open(cx, args),
        "undo" => undo::undo(cx, args),
        "sample.load" => sample::load(cx),
        "sample.clear" => sample::clear(cx),
        _ => Err(not_found(method)),
    }
}
