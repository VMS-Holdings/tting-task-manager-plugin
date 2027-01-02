//! Every method of the screen. The tools of the assistant do their work through the same functions.
use crate::ctx::{By, Ctx, LAYTIME};
use crate::places::{self, Places};
use crate::store::{self, Doc};
use crate::val::{n, rows, text};
use crate::{analyze, compare, estimates, fx, legs, link, paper, read, route, sample, trash, vessels, view, voyage, words};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, not_found, s, user};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, now_ms};

pub fn call(app: &App, by: By, method: &str, a: &Value) -> Rpc {
    let env = app.env();
    if WRITES.contains(&method) {
        return app.write(|c| change(&Ctx::new(c, &env, by), method, a));
    }
    let c = app.db()?;
    let x = Ctx::new(&c, &env, by);
    match method {
        "fx" => fx::rate(app, text(&a["from"]), text(&a["to"])),
        "compare" => {
            let mut t = compare::table(&x, a)?;
            t["sentence"] = json!(if rows(&t["columns"]).len() > 1 { words::sentence(app, &t) } else { String::new() });
            Ok(t)
        }
        "compare.write" => words::compare(app, &compare::table(&x, a)?, text(&a["by"])),
        "voyages.why" => words::why(app, &voyage_view(&x, &a["id"])?),
        "laytime.list" => {
            let got = link::list(app, &voyage_view(&x, &a["voyage_id"])?)?;
            db::put_setting(&c, LAYTIME, &json!(got["state"] != "none"))?;
            Ok(got)
        }
        "read" => {
            let view = a["doc"].as_str().map(|d| view::get(&x, d)).transpose()?;
            read::read(app, a, view.as_ref(), &Places::load(&c)?.names())
        }
        "paper" => paper::pages(app, &printed(&x, a)?, a),
        "paper.save" => paper::save(app, &printed(&x, a)?, a),
        _ => look(&x, method, a),
    }
}

/// The methods that change something. Each is one transaction.
pub const WRITES: &[&str] = &[
    "estimates.add", "estimates.rename", "estimates.copy", "estimates.main", "estimates.delete", "estimates.restore",
    "options.add", "options.rename", "options.copy", "options.convert", "options.move", "options.delete", "options.restore", "options.set_all", "options.unset_all",
    "doc.set", "doc.add", "doc.remove", "doc.move", "doc.group", "doc.vessel", "doc.fill", "doc.canal_row", "doc.currency", "doc.split", "doc.undo", "doc.redo", "doc.reset",
    "voyages.start", "voyages.finish", "voyages.reopen", "voyages.delete", "voyages.seen", "offhires.save", "offhires.delete", "offhires.restore",
    "milestones.add", "milestones.rename", "milestones.delete", "milestones.restore", "laytime.take", "vessels.save", "vessels.delete", "vessels.restore",
    "ports.save", "ports.delete", "ports.restore", "ports.hide", "distances.save", "distances.delete", "distances.restore", "compare.keep", "read.apply", "settings.set",
    "sample.load", "sample.clear", "trash.restore", "trash.empty",
];

fn whole(v: &Value) -> i64 {
    v.as_i64().unwrap_or_default()
}

fn voyage_view(x: &Ctx, id: &Value) -> Rpc {
    view::get(x, &format!("voyage:{}", whole(id)))
}

/// What a paper is made of.
fn printed(x: &Ctx, a: &Value) -> Rpc {
    let views = rows(&a["ids"]).iter().map(|id| view::get(x, text(id))).collect::<Out<Vec<_>>>()?;
    let stones = match views.first().map(|v| &v["voyage"]["id"]).and_then(Value::as_i64) {
        Some(id) => voyage::compare_marks(x, id, rows(&a["milestones"]))?["rows"].take(),
        None => json!([]),
    };
    Ok(json!({ "views": views, "milestones": stones, "settings": x.settings()? }))
}

/// Reading from the storage alone.
pub fn look(x: &Ctx, method: &str, a: &Value) -> Rpc {
    let open = || store::open(x, text(&a["doc"]));
    match method {
        "state" => state(x),
        "rev" => Ok(json!({ "rev": db::rev(x.c)? })),
        "estimates.list" => estimates::list(x, a),
        "options.get" => view::get(x, &format!("option:{}", whole(&a["id"]))),
        "doc.get" => view::get(x, text(&a["doc"])),
        "analyze" => analyze::run(x, &open()?, a),
        "map.sea" => route::map(x),
        "map.route" => route::draw(x, &open()?, a),
        "charges.past" => sample::past_charges(x, text(&a["port"]), text(&a["doc"])),
        "voyages.list" => voyage::list(x, a),
        "voyages.get" => voyage_view(x, &a["id"]),
        "milestones.compare" => voyage::compare_marks(x, whole(&a["voyage_id"]), rows(&a["ids"])),
        "vessels.list" => vessels::list(x, a),
        "ports.list" => places::list(x, a),
        "distances.list" => places::distances(x, a),
        "trash.list" => Ok(json!({ "rows": trash::list(x)? })),
        "widget" => voyage::widget(x),
        _ => Err(not_found(method)),
    }
}

fn state(x: &Ctx) -> Rpc {
    let count = |sql: &str| db::count(x.c, sql, []);
    Ok(json!({
        "rev": db::rev(x.c)?, "sample": sample::count(x)?, "settings": x.settings()?, "laytime": x.laytime()?,
        "n": {
            "estimates": count("SELECT count(*) FROM estimates WHERE deleted_at IS NULL")?, "voyages": count("SELECT count(*) FROM voyages")?,
            "vessels": count("SELECT count(*) FROM vessels WHERE deleted_at IS NULL")?, "trash": trash::list(x)?.len(),
        },
    }))
}

/// Work on one sheet: what is saved, what there is to tell, and what the answer has beside the view.
fn on_sheet(x: &Ctx, a: &Value, work: impl FnOnce(&mut Doc) -> Out<(Vec<Value>, Value)>) -> Rpc {
    let mut d = store::open(x, text(&a["doc"]))?;
    let (notes, more) = work(&mut d)?;
    if more["conflicts"].is_array() {
        return Ok(more);
    }
    let mut v = view::of(x, &d, notes)?;
    more.as_object().into_iter().flatten().for_each(|(k, m)| v[k] = m.clone());
    Ok(v)
}

fn strings(v: &Value) -> Vec<String> {
    rows(v).iter().map(|i| text(i).to_string()).collect()
}

fn on_doc(x: &Ctx, method: &str, a: &Value) -> Rpc {
    let (list, leg) = (text(&a["list"]), text(&a["leg"]));
    let none = Value::Null;
    on_sheet(x, a, |d| {
        Ok(match method {
            "doc.set" => match store::set(x, d, rows(&a["sets"]))? {
                Ok(notes) => (notes, none),
                Err(clash) => (vec![], json!({ "conflicts": clash })),
            },
            "doc.add" => {
                let (id, notes) = store::edit(x, d, None, |sheet, b| sheet.add(b, list, leg, &a["after"], &a["row"]))?;
                (notes, json!({ "added": id }))
            }
            "doc.remove" => (store::edit(x, d, None, |sheet, b| sheet.remove(b, list, leg, &strings(&a["ids"])))?.1, none),
            "doc.move" => (store::edit(x, d, None, |sheet, b| sheet.move_row(b, list, leg, text(&a["id"]), n(&a["to"]).max(0.0) as usize))?.1, none),
            "doc.group" => (store::edit(x, d, None, |_, b| legs::group(b, &strings(&a["legs"]), a["on"] == true, &a["rate"], &a["idle"]))?.1, none),
            "doc.vessel" => (store::take_vessel(x, d, whole(&a["vessel_id"]))?, none),
            "doc.fill" => {
                let (filled, notes) = store::edit(x, d, None, |sheet, b| route::fill(x, sheet, b))?;
                (notes, json!({ "filled": filled }))
            }
            "doc.canal_row" => (store::edit(x, d, None, |sheet, b| route::canal_row(sheet, b, leg, text(&a["canal"])))?.1, none),
            "doc.currency" => (store::change_currency(x, d, text(&a["to"]), a["how"] == "convert")?, none),
            "doc.split" => (store::edit(x, d, None, |sheet, b| sheet.split(b, text(&a["cargo"]), text(&a["port"]), n(&a["qty"])))?.1, none),
            "doc.undo" | "doc.redo" => {
                let skipped = match a["seq"].as_i64().filter(|_| method == "doc.undo") {
                    Some(seq) => store::step_of(x, d, seq)?,
                    None => store::step(x, d, method == "doc.undo")?,
                };
                (vec![], json!({ "skipped": skipped }))
            }
            "doc.reset" => {
                store::reset(x, d, whole(&a["seq"]))?;
                (vec![], none)
            }
            _ => return Err(not_found(method)),
        })
    })
}

/// One change, inside a transaction.
pub fn change(x: &Ctx, method: &str, a: &Value) -> Rpc {
    let id = whole(&a["id"]);
    let back = method.ends_with(".restore");
    let of_voyage = |id: i64| view::get(x, &format!("voyage:{id}"));
    match method {
        "estimates.add" => estimates::add(x, a),
        "estimates.rename" => estimates::rename(x, a),
        "estimates.copy" => estimates::copy(x, a),
        "estimates.main" => estimates::set_main(x, a),
        "estimates.delete" | "estimates.restore" => estimates::trash(x, id, back),
        "options.add" => estimates::add_option(x, a),
        "options.rename" => estimates::rename_option(x, a),
        "options.copy" => estimates::copy_option(x, a),
        "options.convert" => estimates::convert(x, a),
        "options.move" => estimates::move_option(x, a),
        "options.delete" => estimates::delete_option(x, a),
        "options.restore" => estimates::restore_option(x, id),
        "options.set_all" => estimates::set_all(x, a),
        "options.unset_all" => Ok(json!({ "n": store::unset(x, text(&a["batch"]))? })),
        m if m.starts_with("doc.") => on_doc(x, m, a),
        "voyages.start" => {
            let (id, same) = voyage::begin(x, whole(&a["option_id"]), &s(a, "no"))?;
            let mut v = of_voyage(id)?;
            v["same"] = json!(same);
            Ok(v)
        }
        "voyages.finish" | "voyages.reopen" => {
            voyage::finish(x, id, method == "voyages.finish")?;
            of_voyage(id)
        }
        "voyages.delete" => voyage::delete(x, id),
        "voyages.seen" => {
            voyage::seen(x, id)?;
            of_voyage(id)
        }
        "offhires.save" if text(&a["doc"]).starts_with("milestone:") => {
            let (d, notes) = voyage::save_offhire_of_mark(x, a)?;
            view::of(x, &d, notes)
        }
        "offhires.delete" if text(&a["doc"]).starts_with("milestone:") => view::of(x, &voyage::drop_offhire_of_mark(x, a)?, vec![]),
        "offhires.save" => match voyage::save_offhire(x, a)? {
            Ok((d, notes, id)) => {
                let mut v = view::of(x, &d, notes)?;
                v["added"] = json!(id);
                Ok(v)
            }
            Err(clash) => Ok(json!({ "conflicts": clash })),
        },
        "offhires.delete" | "offhires.restore" => view::of(x, &voyage::drop_offhire(x, id, back)?, vec![]),
        "milestones.add" => {
            let voyage = whole(&a["voyage_id"]);
            let added = voyage::mark(x, voyage, &s(a, "name"))?;
            let mut v = of_voyage(voyage)?;
            v["added"] = json!(added);
            Ok(v)
        }
        "milestones.rename" => of_voyage(voyage::rename_mark(x, id, &s(a, "name"))?.parent),
        "milestones.delete" | "milestones.restore" => of_voyage(voyage::drop_mark(x, id, back)?),
        "laytime.take" => take_laytime(x, a),
        "vessels.save" => vessels::save(x, a),
        "ports.save" => places::save(x, a),
        "ports.hide" => places::hide(x, a),
        "distances.save" => places::save_distance(x, a),
        "vessels.delete" | "vessels.restore" => store::trash(x, "vessels", id, back),
        "ports.delete" | "ports.restore" => store::trash(x, "ports", id, back),
        "distances.delete" | "distances.restore" => store::trash(x, "distances", id, back),
        "compare.keep" => compare::keep(x, a),
        "read.apply" => take_read(x, a),
        "settings.set" => x.set(a),
        "sample.load" => sample::load(x),
        "sample.clear" => sample::clear(x, a["force"] == true),
        "trash.restore" => trash::restore(x, text(&a["kind"]), id),
        "trash.empty" => Ok(json!({ "n": trash::empty(x)? })),
        _ => Err(not_found(method)),
    }
}

/// Puts one of the rows that were last shown into the voyage.
fn take_laytime(x: &Ctx, a: &Value) -> Rpc {
    let key = format!("voyage:{}", whole(&a["voyage_id"]));
    let kept = db::setting(x.c, &format!("laytime.{key}"))?;
    let row = rows(&kept["rows"]).iter().find(|r| r["id"] == a["row"]).ok_or_else(|| user("error.no_link"))?;
    let sets = link::take(row, &view::get(x, &key)?, text(&a["leg"]), a["rate"].as_f64())?;
    on_doc(x, "doc.set", &json!({ "doc": key, "sets": sets }))
}

/// Puts the items the person picked of a text into place.
fn take_read(x: &Ctx, a: &Value) -> Rpc {
    let kind = text(&a["kind"]);
    let view = a["doc"].as_str().map(|d| view::get(x, d)).transpose()?;
    let got = read::apply(kind, rows(&a["items"]), view.as_ref())?;
    match kind {
        "cargo" => {
            if let Some(id) = a["estimate_id"].as_i64() {
                return estimates::add_option(x, &json!({ "estimate_id": id, "kind": "voyage", "body": got["body"] }));
            }
            let made = estimates::add(x, &json!({ "name": got["name"], "kind": "voyage", "body": got["body"] }))?;
            view::get(x, &format!("option:{}", whole(&made["option_id"])))
        }
        "record" => {
            let doc = a["doc"].as_str().filter(|d| !d.starts_with("option")).ok_or_else(|| user("bad.path"))?;
            on_doc(x, "doc.set", &json!({ "doc": doc, "sets": got["sets"] }))
        }
        _ => Ok(got),
    }
}

/// What has to happen by itself: old things leave the trash, and voyages whose result moves are told of.
pub fn upkeep(app: &App) -> Out<()> {
    let env = app.env();
    app.write(|c| {
        let x = Ctx::new(c, &env, By::Tool);
        trash::purge(&x)?;
        voyage::watch(&x)?;
        Ok(Value::Null)
    })?;
    Ok(())
}

/// Asks whether the plugin that works out laytime is there, so that the screen offers only what works.
pub fn probe(app: &App) -> Out<()> {
    let today = crate::clock::day(now_ms());
    let there = json!(app.host.plugin("laytime_demurrage", "laytime_results", json!({ "from": today, "to": today })).is_ok());
    app.write(|c| {
        if db::setting(c, LAYTIME)? != there {
            db::put_setting(c, LAYTIME, &there)?;
            db::bump(c)?;
        }
        Ok(Value::Null)
    })?;
    Ok(())
}
