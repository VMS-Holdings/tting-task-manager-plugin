//! The plugin's own data. Everything here works on one connection: no network, no model.
mod act_change;
mod acts;
mod addresses;
mod answers;
mod board;
mod boot;
mod calc;
mod check;
mod comments;
mod dups;
mod files;
mod filter;
mod history;
mod links;
mod merge;
mod moves;
mod query;
mod records;
mod rows;
mod sample;
mod settings;
mod stages;
mod tasks;
#[cfg(test)]
mod tests;
mod text;
mod trash;
mod undo;
mod views;
mod work;

pub use acts::VISIBLE;
pub use answers::{answer, keep_answer};
pub use dups::similar;
pub use filter::is_whole;
pub use rows::{lite, rec};
pub use settings::{currency, default_close};
pub use stages::{Stage, stages};
pub use tasks::{guess_task_type, roll};
pub use text::{date_text, value_text};

use crate::cx::{Cx, How};
use plugin_kit::db;
use plugin_kit::rpc::{Fault, Out, Rpc, not_found, user};
use plugin_kit::rusqlite::{self, Connection};
use plugin_kit::serde_json::{Map, Value, json};
use work::Work;

pub const READS: &[&str] =
    &["boot", "rev", "list", "board", "numbers", "find", "record", "activities", "act.links", "tasks", "history", "dups", "trash", "sample.about"];

pub const WRITES: &[&str] = &[
    "rec.add",
    "rec.edit",
    "rec.bulk",
    "rec.trash",
    "rec.restore",
    "rec.purge",
    "rec.revert",
    "address",
    "link",
    "link.main",
    "deal.move",
    "undo",
    "act.add",
    "act.bulk",
    "act.edit",
    "act.done",
    "act.trash",
    "act.restore",
    "act.purge",
    "act.pin",
    "comment.save",
    "comment.remove",
    "file.put",
    "file.take",
    "file.trash",
    "file.restore",
    "file.purge",
    "file.out",
    "view.save",
    "view.order",
    "view.remove",
    "stages.save",
    "stage.fold",
    "settings.save",
    "owner.add",
    "owner.remove",
    "merge",
    "not_same",
    "sample.load",
    "sample.clear",
];

/// The writes whose answer has a `batch` that `undo` takes back.
const UNDOABLE: &[&str] = &[
    "rec.add",
    "rec.edit",
    "rec.bulk",
    "rec.trash",
    "rec.revert",
    "address",
    "link",
    "link.main",
    "deal.move",
    "act.add",
    "act.bulk",
    "act.edit",
    "act.done",
    "act.trash",
];

/// Why a change ends early: an answer the person can act on (`dup`, `bad`, `clash`, `missing`, `gone`, `blocked`), or an error.
#[derive(Debug)]
pub enum Stop {
    Answer(Value),
    Fault(Fault),
}

type Res<T> = Result<T, Stop>;

impl From<Fault> for Stop {
    fn from(f: Fault) -> Self {
        Stop::Fault(f)
    }
}

impl From<rusqlite::Error> for Stop {
    fn from(e: rusqlite::Error) -> Self {
        Stop::Fault(e.into())
    }
}

fn stop<T>(answer: Value) -> Res<T> {
    Err(Stop::Answer(answer))
}

fn bad<T>(field: &str, error: &str) -> Res<T> {
    stop(json!({ "bad": [{ "field": field, "error": error }] }))
}

pub fn run(cx: &Cx, c: &Connection, method: &str, args: &Value) -> Rpc {
    boot::ready(cx, c)?;
    if READS.contains(&method) {
        return read(cx, c, method, args);
    }
    if !WRITES.contains(&method) {
        return Err(not_found(method));
    }
    // The caller commits whatever comes back as an answer, so a refused change is taken back here.
    c.execute_batch("SAVEPOINT store")?;
    let w = Work::new(cx, c, args, UNDOABLE.contains(&method));
    let out = write(&w, method, args).and_then(|v| w.finish().map(|()| v));
    c.execute_batch(if out.is_ok() { "RELEASE store" } else { "ROLLBACK TO store; RELEASE store" })?;
    match out {
        Ok(v) => {
            w.remove_files();
            Ok(v)
        }
        Err(Stop::Answer(v)) => Ok(v),
        Err(Stop::Fault(f)) => Err(f),
    }
}

fn read(cx: &Cx, c: &Connection, method: &str, a: &Value) -> Rpc {
    match method {
        "boot" => boot::boot(cx, c),
        "rev" => Ok(json!({ "rev": db::rev(c)? })),
        "list" => query::list(cx, c, a),
        "board" => board::board(cx, c, a),
        "numbers" => board::numbers(cx, c, a),
        "find" => query::find(cx, c, a),
        "record" => rows::record(cx, c, a),
        "activities" => acts::activities(cx, c, a),
        "act.links" => acts::first_links(cx, c, a),
        "tasks" => tasks::tasks(cx, c, a),
        "history" => history::history(cx, c, a),
        "dups" => dups::dups(cx, c, a),
        "trash" => trash::trash(cx, c),
        "sample.about" => sample::about(c),
        _ => Err(not_found(method)),
    }
}

fn write(w: &Work, method: &str, a: &Value) -> Res<Value> {
    match method {
        "rec.add" => records::add(w, a),
        "rec.edit" => records::edit(w, a),
        "rec.bulk" => records::bulk(w, a),
        "rec.trash" => trash::records(w, a),
        "rec.restore" => trash::restore_records(w, a),
        "rec.purge" => trash::purge_records(w, a),
        "rec.revert" => history::revert(w, a),
        "address" => addresses::address(w, a),
        "link" => links::link(w, a),
        "link.main" => links::main(w, a),
        "deal.move" => moves::deal_move(w, a),
        "undo" => undo::undo(w, a),
        "act.add" => act_change::add(w, a),
        "act.bulk" => act_change::bulk(w, a),
        "act.edit" => act_change::edit(w, a),
        "act.done" => tasks::done(w, a),
        "act.trash" => trash::activities(w, a),
        "act.restore" => trash::restore_activities(w, a),
        "act.purge" => trash::purge_activities(w, a),
        "act.pin" => act_change::pin(w, a),
        "comment.save" => comments::save(w, a),
        "comment.remove" => comments::remove(w, a),
        "file.put" => files::put(w, a),
        "file.take" => files::take(w, a),
        "file.trash" => files::trash(w, a),
        "file.restore" => files::restore(w, a),
        "file.purge" => files::purge(w, a),
        "file.out" => files::out(w, a),
        "view.save" => views::save(w, a),
        "view.order" => views::order(w, a),
        "view.remove" => views::remove(w, a),
        "stages.save" => stages::save(w, a),
        "stage.fold" => stages::fold(w, a),
        "settings.save" => settings::save(w, a),
        "owner.add" => settings::owner_add(w, a),
        "owner.remove" => settings::owner_remove(w, a),
        "merge" => merge::merge(w, a),
        "not_same" => merge::not_same(w, a),
        "sample.load" => sample::load(w),
        "sample.clear" => sample::clear(w),
        _ => Err(not_found(method).into()),
    }
}

/// The value ready to be stored, or the `bad.*` key of what is wrong with it.
pub fn validate(cx: &Cx, c: &Connection, kind: &str, field: &str, value: &Value) -> Result<Value, &'static str> {
    check::field(cx, c, kind, field, value)
}

/// A whole number, also from an assistant that writes it as text.
fn int(v: &Value) -> Option<i64> {
    let whole = |f: f64| (f.fract() == 0.0 && f.abs() < 9e15).then_some(f as i64);
    v.as_i64().or_else(|| v.as_f64().and_then(whole)).or_else(|| v.as_str()?.trim().parse().ok())
}

fn id_of(a: &Value, key: &str) -> Out<i64> {
    int(&a[key]).ok_or_else(|| user("error.not_found"))
}

/// Each id once, in the order given.
fn ids_of(v: &Value) -> Vec<i64> {
    let mut seen = std::collections::HashSet::new();
    v.as_array().into_iter().flatten().filter_map(int).filter(|id| seen.insert(*id)).collect()
}

fn list_of(ids: &[i64]) -> String {
    json!(ids).to_string()
}

fn object(v: &Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}
