//! What the plugin is made of. `call` is the whole list of what the screen can ask for.
use crate::doc::{list, port, text};
use crate::edit::{self, Set};
use crate::{clause, holidays, import, paper, sample, store, tools, view};
use plugin_kit::rpc::{Out, Rpc, not_found, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{Asked, Edit, Plan, Tool};
use plugin_kit::{App, Env, Plugin, Table, db};

pub struct This;

impl Plugin for This {
    fn id(&self) -> &'static str {
        "laytime_demurrage"
    }

    fn migrations(&self) -> &'static [&'static str] {
        &[include_str!("../migrations/0001_init.sql")]
    }

    fn methods(&self) -> &'static [&'static str] {
        &[
            "list", "rev", "running", "open", "create", "save", "copy", "delete", "port.add", "port.delete", "port.move", "pool.save", "pool.delete", "way", "record.save", "record.delete",
            "record.clean", "row.set", "row.split", "row.merge", "rows.reset", "undo", "redo", "import.read", "import.preview", "import.apply", "clause.read", "clause.apply", "advice.read",
            "advice.apply", "note.draft", "terms", "term.save", "term.delete", "holidays.load", "holidays.set", "paper", "paper.set", "paper.picture", "paper.clear", "paper.save", "sample.load", "sample.clear",
        ]
    }

    fn call(&self, app: &App, method: &str, args: &Value) -> Rpc {
        let env = app.env();
        match method {
            "list" => store::listed(app, args),
            "rev" => Ok(json!({ "rev": db::rev(&app.db()?)? })),
            "running" => store::running(&app.db()?, &env),
            "open" => store::view(&app.db()?, &env, store::id_of(args)?),
            "terms" => Ok(json!({ "rows": store::terms(&app.db()?)? })),
            "paper" => paper::shown(&app.db()?, &env, store::id_of(args)?),
            "paper.save" => paper::save(&app.db()?, &env, store::id_of(args)?),
            // These wait for the model or the network, so they open the storage only for a moment.
            "import.read" => import::read(app, args),
            "import.preview" => import::preview(app, args),
            "clause.read" => clause::read(app, args),
            "advice.read" => clause::advice(app, args),
            "note.draft" => clause::note(app, args),
            "holidays.load" => holidays::load(app, args, holidays::net),
            _ => app.write(|c| change(c, &env, method, args)),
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
        &[
            ("rev", "A counter of changes with which the screen sees that it has to read again. It says nothing to an assistant."),
            ("import.preview", "Shows the screen what an import would change before it is saved. laytime_import gives the same numbers in its answer, and one undo takes it back."),
            ("note.draft", "Has the model write a note from the result. An assistant writes that itself and saves it in the field `note` with laytime_save."),
            ("paper.picture", "The person picks the logo and the signature from their own files on the statement's screen."),
        ]
    }

    fn data(&self) -> &'static [Table] {
        tools::DATA
    }

    fn gives(&self) -> &'static [&'static str] {
        &["laytime_results"]
    }
}

/// How a pool is called until a person names it: `Reversible 1`.
pub fn pool_name(env: &Env, way: &str, n: usize) -> String {
    let way = env.texts.t(&env.lang, &format!("pool.{way}"), &[]);
    env.texts.t(&env.lang, "pool.auto", &[("way", way), ("n", n.to_string())])
}

fn port_name(env: &Env, kind: &str) -> String {
    env.texts.t(&env.lang, if kind == "load" { "calc.load_port" } else { "calc.dis_port" }, &[])
}

fn ids(args: &Value, key: &str) -> Vec<i64> {
    list(args, key).iter().filter_map(Value::as_i64).collect()
}

/// Everything that changes something, in one transaction. The tools do their work through the same names.
pub fn change(c: &Connection, env: &Env, method: &str, args: &Value) -> Rpc {
    let named = |way: &str, n: usize| pool_name(env, way, n);
    let mut more = json!({});
    let id = match method {
        "create" => store::insert(c, &edit::build(&store::currency(c)?, &port_name(env, "load"), &with_terms(c, &args["set"])?)?, false)?,
        "copy" => store::copy(c, env, store::id_of(args)?)?,
        "delete" => return Ok(json!({ "n": store::delete(c, &ids(args, "ids"))? })),
        "undo" | "redo" => {
            let id = store::id_of(args)?;
            store::step(c, id, method == "redo")?;
            id
        }
        "import.apply" => {
            let id = store::id_of(args)?;
            if args["v"] != store::load(c, id)?.v {
                return Err(user("error.stale"));
            }
            let (skipped, lost) = store::change(c, id, |d| import::put(d, text(args, "mode"), list(args, "parts")))?;
            more = json!({ "skipped": skipped, "lost": lost });
            id
        }
        "clause.apply" => clause::apply(c, args, &named)?,
        "advice.apply" => clause::advice_apply(c, args)?,
        "term.save" => {
            let term = store::term_save(c, args)?;
            return Ok(json!({ "rows": store::terms(c)?, "term": term }));
        }
        "term.delete" => {
            store::term_delete(c, &ids(args, "terms"))?;
            return Ok(json!({ "rows": store::terms(c)? }));
        }
        "paper.set" | "paper.picture" | "paper.clear" => {
            match method {
                "paper.set" => paper::set(c, &args["set"])?,
                "paper.clear" => paper::clear(c)?,
                _ => paper::set_picture(c, text(args, "name"), &args["data"])?,
            }
            return paper::shown(c, env, store::id_of(args)?);
        }
        "sample.load" => {
            let (added, ids) = sample::load(c, env)?;
            return Ok(json!({ "added": added, "ids": ids }));
        }
        "sample.clear" => return Ok(json!({ "n": store::delete(c, &store::samples(c)?)? })),
        _ => {
            let id = store::id_of(args)?;
            let sets = if method == "save" { sets(c, args)? } else { vec![] };
            more = store::change(c, id, |d| one(d, env, method, args, &sets, &named))?;
            id
        }
    };
    let view = store::view(c, env, id)?;
    if more["conflict"].is_array() {
        return Ok(json!({ "conflict": more["conflict"], "view": view }));
    }
    Ok(view::with(view, more))
}

fn sets(c: &Connection, args: &Value) -> Out<Vec<Set>> {
    let set = |s: &Value| Ok(Set { at: text(s, "at").into(), old: s.get("old").cloned(), value: store::resolve(c, &s["value"])?, hour: s["basis"] == "hour" });
    list(args, "set").iter().map(set).collect()
}

/// The person's own terms by their contents, wherever a new calculation names one.
fn with_terms(c: &Connection, given: &Value) -> Out<Value> {
    let mut given = given.clone();
    for (_, v) in given.as_object_mut().into_iter().flatten().filter(|(k, _)| k.ends_with("/term")) {
        *v = store::resolve(c, v)?;
    }
    Ok(given)
}

/// A change of one calculation, and what the answer says besides the calculation.
fn one(d: &mut Value, env: &Env, method: &str, args: &Value, sets: &[Set], named: edit::Named) -> Out<Value> {
    let at = text(args, "port");
    let only = args["port"].as_str();
    match method {
        "save" => {
            let conflict = edit::save(d, sets)?;
            return Ok(if conflict.is_empty() { json!({}) } else { json!({ "conflict": conflict }) });
        }
        "port.add" => {
            let kind = args["kind"].as_str().unwrap_or("dis");
            let name = Some(text(args, "name").trim()).filter(|n| !n.is_empty()).map_or_else(|| port_name(env, kind), String::from);
            return Ok(json!({ "added": edit::port_add(d, Some(kind), &name, args.get("pool"))? }));
        }
        "port.delete" => edit::port_delete(d, at)?,
        "port.move" => edit::port_move(d, at, args["to"].as_u64().map(|n| n as usize), args.get("pool"))?,
        "pool.save" => {
            let id = edit::pool_save(d, args["pool"].as_str(), args, named)?;
            return Ok(if args["pool"].is_string() { json!({}) } else { json!({ "added": id }) });
        }
        "pool.delete" => edit::pool_delete(d, text(args, "pool"))?,
        "way" => edit::way(d, text(args, "way"), named)?,
        "record.save" => edit::record_save(d, at, args)?,
        "record.delete" => {
            edit::record_delete(d, at, list(args, "records"))?;
        }
        "record.clean" => return Ok(json!({ "n": edit::record_clean(d, only)? })),
        "row.set" => edit::row_set(d, at, args)?,
        "row.split" => edit::row_split(d, at, args)?,
        "row.merge" => edit::row_merge(d, at, args)?,
        "rows.reset" => edit::rows_reset(d, only)?,
        "holidays.set" => {
            port(d, at).ok_or_else(|| user("error.gone"))?;
            edit::set_holidays(d, at, &args["days"])?;
        }
        _ => return Err(not_found(method)),
    }
    Ok(json!({}))
}
