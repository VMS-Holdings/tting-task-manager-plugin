//! The tools that change things. Each action goes through the same function as the button on the screen.
use super::*;
use crate::count::{self, Section};
use crate::jobs::Desk;
use crate::{channels, common, sample, scripts, talk, templates, texts, voices};
use plugin_kit::rpc::{Out, Rpc};
use plugin_kit::rusqlite::Connection;
use plugin_kit::tools::{Asked, Plan, done, tell};
use std::sync::Arc;

/// Names on a card before it only counts them.
const NAMED: usize = 5;

/// An action that does not ask: what it says and gives when it is done.
fn now(work: impl FnOnce(&Connection) -> Out<(String, Value)> + 'static) -> Out<Plan> {
    Ok(Plan::quiet(move |c| work(c).map_err(plain).and_then(|(said, out)| done(said, out))))
}

/// The kit runs an action in one write transaction. The network and the model are asked outside of it, so that nothing else has to
/// wait for them: what they bring is saved by the function that asks.
fn apart(db: &Connection, work: impl FnOnce() -> Rpc) -> Rpc {
    db.execute_batch("COMMIT")?;
    let out = work();
    db.execute_batch("BEGIN IMMEDIATE")?;
    out
}

fn same_rev(rev: i64, args: &Value, tool: &str) -> Out<()> {
    if args["rev"].as_i64() == Some(rev) {
        return Ok(());
    }
    Err(tell(format!("It has the `rev` {rev} now and not the one you sent, so nothing was changed. Read it again with {tool} and send its `rev`.")))
}

/// Saves the fields of `set` over a row whose `rev` was right.
fn set(id: &Value, args: &Value) -> Out<Value> {
    match args["set"].as_object() {
        Some(set) if !set.is_empty() => Ok(json!({ "id": id, "rev": args["rev"], "set": set })),
        _ => Err(tell("`set` must hold what changes. Nothing was changed.")),
    }
}

fn named(a: &Asked, all: &[String]) -> (String, String) {
    let mut lines: Vec<String> = all.iter().take(NAMED).cloned().collect();
    if all.len() > NAMED {
        lines.push(a.t("card.more", &[("n", (all.len() - NAMED).to_string())]));
    }
    (a.t("card.which", &[]), lines.join("\n"))
}

pub fn plan(desk: &Arc<Desk>, a: &Asked) -> Out<Plan> {
    // What needs no approval is done right here, so it must not be asked for as a card, which has no transaction.
    let asks = EDITS.iter().filter(|e| e.name == a.tool).flat_map(|e| e.acts).any(|act| act.name == a.action && act.asks);
    if !asks && a.db.is_autocommit() {
        return Err(tell(format!("`{}` needs no approval.", a.action)));
    }
    match a.tool {
        EDIT_IDEA => idea(a, desk),
        EDIT_SCRIPT => script(a, desk),
        EDIT_SOURCE => source(a),
        EDIT_VOICE => voice(a),
        EDIT_TEMPLATE => template(a),
        EDIT_CHANNEL => channel(a, desk),
        _ => made_up(a, desk),
    }
    .map_err(plain)
}

fn text_of(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn write_it_yourself(e: Fault, desk: &Desk, how: &str) -> Fault {
    if e.1 == "error.no_ai" && !desk.in_app() { tell(format!("Outside the app the plugin has no model. {how}")) } else { e }
}

fn idea(a: &Asked, desk: &Desk) -> Out<Plan> {
    let (app, c, args) = (a.app, a.db, a.args.clone());
    match a.action {
        "add" => {
            let ids = ideas::add(app, c, &args, "chat")?;
            now(move |_| Ok((format!("{} ideas added.", ids.len()), json!({ "ids": ids }))))
        }
        "change" => {
            let id = common::id(&args, "id")?;
            same_rev(ideas::get(app, c, id)?["rev"].as_i64().unwrap_or_default(), &args, IDEAS)?;
            let row = ideas::save(app, c, &set(&json!(id), &args)?)?["row"].clone();
            now(move |_| Ok((text_of(&row["title"]), json!({ "idea": row }))))
        }
        "move" | "restore" => {
            let to = if a.action == "restore" { json!("restore") } else { args["to"].clone() };
            now(move |c| {
                let out = ideas::go(c, &json!({ "ids": args["ids"], "to": to }))?;
                let count = |key: &str| out[key].as_array().map_or(0, Vec::len);
                Ok((format!("{} ideas moved, {} left as they are.", count("moved"), count("skipped")), out))
            })
        }
        "make" => {
            let like = text_of(&args["like"]);
            let made = apart(c, || {
                let given = |key: &str| args[key].as_array().is_some_and(|a| !a.is_empty());
                if like.is_empty() && !given("titles") {
                    return ideas::make(app, &args);
                }
                let mut ask = json!({ "channel": args["channel"], "count": args["count"], "kind": "channel", "titles": args["titles"] });
                if !like.is_empty() {
                    let found = ideas::look(app, &json!({ "channel": args["channel"], "what": like }))?;
                    (ask["kind"], ask["name"], ask["videos"]) = (found["kind"].clone(), found["name"].clone(), found["videos"].clone());
                }
                ideas::model(app, &ask)
            })
            .map_err(|e| write_it_yourself(e, desk, "Think of the ideas yourself and send them with `add`."))?;
            now(move |_| Ok((format!("{} new ideas.", made["ids"].as_array().map_or(0, Vec::len)), made)))
        }
        _ => {
            let ids = common::ids(&args, "ids", AT_ONCE)?;
            let found = ids.iter().map(|id| ideas::get(app, c, *id)).collect::<Out<Vec<_>>>()?;
            let titles: Vec<String> = found.iter().map(|i| text_of(&i["title"])).collect();
            let touches: Vec<(i64, String, i64)> = ids.iter().zip(&found).map(|(id, i)| (*id, text_of(&i["title"]), i["rev"].as_i64().unwrap_or_default())).collect();
            let rows = vec![(a.t("card.count", &[]), ids.len().to_string()), named(a, &titles)];
            Ok(Plan::card(a.t("card.delete_idea", &[]), rows, &touches, move |c| {
                ids.iter().try_for_each(|id| ideas::delete(c, *id)).map_err(plain)?;
                done(format!("{} ideas removed.", ids.len()), json!({ "removed": ids }))
            }))
        }
    }
}

/// The whole script with the body of one section replaced.
fn with_section(now: &str, title: &str, body: &str) -> Out<String> {
    let mut all = count::sections(now);
    let titles = all.iter().map(|s| format!("`{}`", s.title)).collect::<Vec<_>>().join(", ");
    let mut found = all.iter_mut().filter(|s| s.title.trim() == title.trim());
    let (Some(one), None) = (found.next(), found.next()) else {
        return Err(tell(format!("There is not exactly one section `{title}`. The sections are: {titles}. Nothing was changed.")));
    };
    one.body = match count::sections(body).as_slice() {
        [Section { title: head, body }] if head.is_empty() || head.trim() == title.trim() => body.clone(),
        _ => return Err(tell("`text` must hold only what is under this heading. Nothing was changed.")),
    };
    Ok(count::join(&all))
}

fn script(a: &Asked, desk: &Arc<Desk>) -> Out<Plan> {
    let (app, c, args) = (a.app, a.db, a.args.clone());
    if a.action == "add" {
        let id = scripts::add(app, c, &args, "chat")?;
        let s = scripts::load(c, id)?;
        return now(move |_| Ok((format!("The script is {id}. Next: write_outline, then write_script."), json!({ "id": id, "rev": s.rev, "title": s.title, "length": s.length, "language": s.language, "template": s.template }))));
    }
    if a.action == "delete" {
        let ids = common::ids(&args, "ids", AT_ONCE)?;
        let found = ids.iter().map(|id| scripts::row(app, c, *id)).collect::<Out<Vec<_>>>()?;
        let titles: Vec<String> = found.iter().map(|s| text_of(&s["title"])).collect();
        let touches: Vec<(i64, i64, i64)> = ids.iter().zip(&found).map(|(id, s)| (*id, s["rev"].as_i64().unwrap_or_default(), s["versions"].as_i64().unwrap_or_default())).collect();
        let versions: i64 = touches.iter().map(|t| t.2).sum();
        let rows = vec![(a.t("card.count", &[]), ids.len().to_string()), named(a, &titles), (a.t("card.versions", &[]), versions.to_string())];
        let desk = desk.clone();
        return Ok(Plan::card(a.t("card.delete_script", &[]), rows, &touches, move |c| {
            ids.iter().try_for_each(|id| scripts::delete(&desk, c, *id)).map_err(plain)?;
            done(format!("{} scripts removed.", ids.len()), json!({ "removed": ids }))
        }));
    }
    let id = common::id(&args, "id")?;
    let s = scripts::load(c, id)?;
    match a.action {
        "write_all" => {
            let desk = desk.clone();
            let started = if args["resume"] == true { desk.resume(c, id) } else { desk.start(c, &json!({ "script": id, "kind": "all", "research": args["research"], "fresh": args["fresh"] })) };
            started.map_err(|e| write_it_yourself(e, &desk, "Write it yourself and save it with `write_outline` and `write_script`."))?;
            return now(move |_| Ok(("The writing has begun. The user is told when it is done.".into(), json!({ "id": id }))));
        }
        "stop_writing" => {
            desk.stop(c, id)?;
            return now(move |_| Ok(("The writing has stopped. What is written stays.".into(), json!({ "id": id }))));
        }
        _ => same_rev(s.rev, &args, SCRIPTS)?,
    }
    let said = match a.action {
        "change" => {
            let out = scripts::save(app, c, &set(&json!(id), &args)?)?;
            match out["length_moved"]["seconds"].as_i64() {
                Some(length) => format!("Changed. The length is {length} seconds now, to suit the template."),
                None => "Changed.".to_string(),
            }
        }
        "write_outline" | "write_script" => {
            texts::unlocked(c, id)?;
            let (side, text) = (if a.action == "write_outline" { "outline" } else { "script" }, common::raw(&args, "text", TEXT)?);
            if text.trim().is_empty() {
                return Err(tell("`text` is empty. Nothing was changed. `start_over` empties a script."));
            }
            let section = text_of(&args["section"]);
            let text = if side == "script" && !section.is_empty() { with_section(&texts::top(c, id, side)?.text, &section, &text)? } else { text };
            let n = texts::push(c, id, side, &text, "made", None)?;
            if side == "outline" {
                scripts::planned(c, &s)?;
            }
            format!("Saved as version {n} of the {side}.")
        }
        "use_hook" => {
            let hook = common::id(&args, "hook")?;
            if !talk::hooks(c, id)?.iter().any(|h| h["id"] == hook) {
                return Err(tell(format!("This script has no beginning {hook}. `part` hooks of {SCRIPTS} gives those there are.")));
            }
            talk::use_hook(app, c, hook)?;
            "The script begins with it.".to_string()
        }
        "restore_version" => format!("Back as version {}.", texts::restore(c, id, common::side(&args)?, common::id(&args, "n")?)?),
        _ => {
            let was = texts::start_over(c, id)?;
            format!("Emptied. `restore_version` brings back outline {} and script {}; 0 means there was none.", was["outline"], was["script"])
        }
    };
    let s = scripts::load(c, id)?;
    let top = |side: &str| texts::top(c, id, side).map(|v| texts::shown(app, &s, side, &v, v.n));
    let (outline, text) = (top("outline")?, top("script")?);
    let out = json!({ "id": id, "rev": s.rev, "meant": common::time(app, s.length), "outline": { "n": outline["n"], "sections": outline["sections"] },
        "script": { "n": text["n"], "reads": text["measure"]["time"], "sections": text["sections"] }, "numbers_without_source": texts::numbers(c, &s, text["text"].as_str().unwrap_or_default())? });
    now(move |_| Ok((said, out)))
}

fn source(a: &Asked) -> Out<Plan> {
    let (app, c, args) = (a.app, a.db, a.args.clone());
    match a.action {
        "add_text" => {
            let mut new = json!({ "kind": "text", "title": args["title"], "text": args["text"], "url": args["url"], "script": args["script"], "channel": args["channel"] });
            if !args["kind"].is_null() {
                new["kind"] = args["kind"].clone();
            }
            let row = sources::add(app, c, &new)?["source"].clone();
            now(move |_| Ok((text_of(&row["title"]), json!({ "source": row }))))
        }
        "add_address" | "add_file" => {
            let key = if a.action == "add_file" { "path" } else { "url" };
            if text_of(&args[key]).trim().is_empty() {
                return Err(tell(format!("`{key}` is needed. Nothing was done.")));
            }
            let read = apart(c, || sources::read(app, &json!({ "script": common::id(&args, "script")?, key: args[key] })))?;
            if read["source"].is_null() {
                return Err(tell("No text was found there. Ask the user for the text or the transcript and send it with `add_text`."));
            }
            now(move |_| Ok((text_of(&read["source"]["title"]), json!({ "source": read["source"] }))))
        }
        "search" => {
            let found = apart(c, || sources::search(app, &args))?;
            now(move |_| Ok((format!("{} pages. Nothing was kept.", found["rows"].as_array().map_or(0, Vec::len)), json!({ "pages": found["rows"] }))))
        }
        "attach" | "detach" => {
            let (script, ids, on) = (common::id(&args, "script")?, common::ids(&args, "ids", AT_ONCE)?, a.action == "attach");
            now(move |c| {
                if on { sources::attach(c, script, &ids)? } else { sources::detach(c, script, &ids)? }
                Ok((format!("{} sources {}.", ids.len(), if on { "attached" } else { "taken off" }), json!({ "script": script, "ids": ids })))
            })
        }
        "star" => {
            let (id, on) = (common::id(&args, "id")?, args["on"].as_bool().ok_or_else(|| tell("`on` must be true or false."))?);
            now(move |c| sources::star(c, id, on).map(|()| (if on { "Starred." } else { "The star is gone." }.into(), json!({ "id": id }))))
        }
        _ => {
            let ids = common::ids(&args, "ids", AT_ONCE)?;
            let found = ids.iter().map(|id| sources::row(c, *id)).collect::<Out<Vec<_>>>()?;
            let mut touches = vec![];
            let mut users = std::collections::BTreeSet::new();
            for (id, row) in ids.iter().zip(&found) {
                let of = sources::users(c, *id)?;
                users.extend(of.iter().copied());
                touches.push((*id, row["rev"].as_i64().unwrap_or_default(), of));
            }
            let titles: Vec<String> = found.iter().map(|s| text_of(&s["title"])).collect();
            let rows = vec![(a.t("card.count", &[]), ids.len().to_string()), named(a, &titles), (a.t("card.used_by", &[]), users.len().to_string())];
            Ok(Plan::card(a.t("card.delete_source", &[]), rows, &touches, move |c| {
                ids.iter().try_for_each(|id| sources::delete(c, *id)).map_err(plain)?;
                done(format!("{} sources removed.", ids.len()), json!({ "removed": ids }))
            }))
        }
    }
}

/// A card for one thing that has a name and scripts that use it.
fn one_card(a: &Asked, title: &str, id: impl std::hash::Hash, row: &Value, work: impl FnOnce(&Connection) -> Out<()> + 'static) -> Plan {
    let (name, used) = (text_of(&row["name"]), row["used"].as_i64().unwrap_or_default());
    let rows = vec![(a.t("card.which", &[]), name.clone()), (a.t("card.used_by", &[]), used.to_string())];
    Plan::card(a.t(title, &[]), rows, &(id, name.clone(), used, row["rev"].as_i64()), move |c| {
        work(c).map_err(plain)?;
        done(format!("{name} removed."), json!({ "scripts_changed": used }))
    })
}

fn voice(a: &Asked) -> Out<Plan> {
    let (app, c, args) = (a.app, a.db, a.args.clone());
    if a.action == "add" {
        let id = voices::insert(c, channels::home(app, c, &args)?, &args)?;
        return now(move |c| Ok(("The voice is saved.".into(), json!({ "voice": voices::get(c, id)? }))));
    }
    let id = common::id(&args, "id")?;
    let row = voices::get(c, id)?;
    match a.action {
        "change" => {
            same_rev(row["rev"].as_i64().unwrap_or_default(), &args, VOICES)?;
            let mut all = Map::new();
            for key in ["name", "writings"].into_iter().filter(|k| !args[*k].is_null()) {
                all.insert(key.into(), args[key].clone());
            }
            all.extend(args["traits"].as_object().into_iter().flatten().map(|(k, v)| (format!("traits.{k}"), v.clone())));
            let saved = voices::save(c, &set(&json!(id), &json!({ "rev": args["rev"], "set": all }))?)?["row"].clone();
            now(move |_| Ok((text_of(&saved["name"]), json!({ "id": id, "rev": saved["rev"], "traits": saved["traits"] }))))
        }
        "make_default" => now(move |c| voices::make_default(c, id).map(|()| ("New scripts use this voice.".into(), json!({ "id": id })))),
        _ => Ok(one_card(a, "card.delete_voice", id, &row, move |c| voices::delete(c, id))),
    }
}

fn template(a: &Asked) -> Out<Plan> {
    let (app, c, args) = (a.app, a.db, a.args.clone());
    let id = text_of(&args["id"]);
    match a.action {
        "add" | "copy" => {
            let id = if a.action == "add" { templates::add(c, &args)? } else { templates::copy(app, c, &id)? };
            let t = templates::get(app, c, &id)?;
            now(move |_| Ok((format!("{} is saved as {id}.", t.name), json!({ "template": t.row() }))))
        }
        "change" => {
            let row = templates::full(app, c, &id)?;
            if row["own"] == true {
                same_rev(row["rev"].as_i64().unwrap_or_default(), &args, TEMPLATES)?;
            }
            let row = templates::save(app, c, &set(&json!(id), &args)?)?["row"].clone();
            now(move |_| Ok((text_of(&row["name"]), json!({ "id": id, "rev": row["rev"] }))))
        }
        _ => {
            let row = templates::full(app, c, &id)?;
            if row["own"] != true {
                return Err(tell("Built-in templates cannot be removed. Nothing was done."));
            }
            Ok(one_card(a, "card.delete_template", id.clone(), &row, move |c| templates::delete(c, &id)))
        }
    }
}

fn channel(a: &Asked, desk: &Arc<Desk>) -> Out<Plan> {
    let (app, c, args) = (a.app, a.db, a.args.clone());
    if a.action == "add" {
        let id = channels::add(app, c, &args)?;
        return now(move |c| Ok(("The channel is there and open.".into(), json!({ "channel": channels::get(c, id)? }))));
    }
    let id = common::id(&args, "id")?;
    let row = channels::get(c, id)?;
    if a.action == "change" {
        same_rev(row["rev"].as_i64().unwrap_or_default(), &args, CHANNELS)?;
        let row = channels::save(c, &set(&json!(id), &args)?)?["row"].clone();
        return now(move |_| Ok((text_of(&row["name"]), json!({ "channel": row }))));
    }
    let (name, holds) = (text_of(&row["name"]), channels::counts(c, id)?);
    let mut rows = vec![(a.t("card.which", &[]), name.clone())];
    rows.extend(["ideas", "scripts", "voices", "sources"].map(|kind| (a.t(&format!("card.{kind}"), &[]), holds[kind].to_string())));
    let desk = desk.clone();
    Ok(Plan::card(a.t("card.delete_channel", &[]), rows, &(id, name.clone(), holds.to_string()), move |c| {
        channels::delete(&desk, c, id).map_err(plain)?;
        done(format!("{name} removed."), json!({ "removed": holds }))
    }))
}

fn made_up(a: &Asked, desk: &Arc<Desk>) -> Out<Plan> {
    if a.action == "load" {
        let added = sample::load(a.app, a.db)?;
        return now(move |_| Ok((if added { "A made-up channel is there and open." } else { "The sample is there already." }.into(), json!({ "added": added }))));
    }
    if !sample::there(a.db)? {
        return Err(tell("There is no sample to remove."));
    }
    let all = sample::counts(a.db)?;
    let rows = all.iter().map(|(kind, n)| (a.t(&format!("card.{kind}"), &[]), n.to_string())).collect();
    let desk = desk.clone();
    Ok(Plan::card(a.t("card.clear_sample", &[]), rows, &all, move |c| {
        sample::clear(&desk, c).map_err(plain)?;
        done("The sample is removed.", json!({}))
    }))
}
