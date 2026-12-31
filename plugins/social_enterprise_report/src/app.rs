//! What the plugin is made of. `call` is the whole list of what the screen can ask for.
use crate::store::{self, From};
use crate::{checks, draft, evidence, link, material, out, roster, sample, tools, upload, view};
use plugin_kit::rpc::{Out, Rpc, not_found, s, user};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{Asked, Edit, Plan, Tool};
use plugin_kit::{App, Plugin, Table, db};
use std::sync::Arc;

pub struct This;

fn n(args: &Value, k: &str) -> i64 {
    args[k].as_i64().unwrap_or_default()
}
pub fn ids(v: &Value) -> Vec<i64> {
    v.as_array().into_iter().flatten().filter_map(Value::as_i64).collect()
}

impl Plugin for This {
    fn id(&self) -> &'static str {
        "social_enterprise_report"
    }

    fn migrations(&self) -> &'static [&'static str] {
        &[include_str!("../migrations/0001_init.sql")]
    }

    fn methods(&self) -> &'static [&'static str] {
        &[
            "state", "rev", "glance", "report", "staff", "create", "report.set", "report.delete", "field.set", "line.add", "line.set", "lines.delete", "restore", "last", "keep", "check.pass",
            "evidence", "sample.load", "sample.clear", "upload", "upload.text", "material.read", "material.save", "material.delete", "draft", "draft.accept", "review", "roster.open", "roster.match",
            "roster.save", "doc.attach", "doc.remove", "doc.out", "paper", "export", "link.staff", "link.staff.add", "link.sales",
        ]
    }

    fn call(&self, app: &App, method: &str, a: &Value) -> Rpc {
        let id = n(a, "id");
        match method {
            "state" => view::state(&app.db()?, &app.env()),
            "rev" => Ok(json!({ "rev": db::rev(&app.db()?)? })),
            "glance" => view::glance(&app.db()?),
            "report" => view::report(&app.db()?, id),
            "staff" => Ok(view::staff(&store::book(&app.db()?, id)?, &s(a, "q"), &s(a, "filter"), n(a, "from").max(0) as usize, view::PAGE)),
            "create" => app.write(|c| store::create(c, n(a, "year") as i32, a["carry"] != false)),
            "report.set" => app.write(|c| set_report(c, id, &a["set"])),
            "report.delete" => {
                let gone = app.write(|c| Ok(json!(store::delete_report(c, id)?)))?;
                upload::forget(app, &gone);
                Ok(Value::Null)
            }
            "field.set" => app.write(|c| store::set_field(c, id, &s(a, "key"), a.get("was"), &a["value"], &From::hand())),
            "line.add" | "line.set" => app.write(|c| store::save_line(c, a)),
            "lines.delete" => app.write(|c| {
                // `all`: every line of one kind.
                let lines = if a["all"].is_string() { store::book(c, id)?.of(&s(a, "all")).map(|l| l.id).collect() } else { ids(&a["lines"]) };
                store::delete_lines(c, id, &lines)
            }),
            "restore" => app.write(|c| store::restore(c, &s(a, "token"))),
            "last" => app.write(|c| store::from_last(c, id, &s(a, "kind"), a["replace"] == true)),
            "keep" => app.write(|c| {
                let keys: Vec<String> = a["keys"].as_array().into_iter().flatten().filter_map(|k| k.as_str().map(String::from)).collect();
                Ok(json!({ "n": store::keep(c, id, a["section"].as_str(), &keys, &ids(&a["lines"]))? }))
            }),
            "check.pass" => app.write(|c| {
                let ok = checks::pass(c, &store::book(c, id)?, &s(a, "key"), &s(a, "memo"), a["on"] != false)?;
                db::bump(c)?;
                Ok(json!({ "ok": ok }))
            }),
            "evidence" => {
                let c = app.db()?;
                evidence::of(&c, &store::book(&c, id)?, &s(a, "key"))
            }
            "sample.load" => app.write(sample::load),
            "sample.clear" => {
                let gone = app.write(|c| Ok(json!(sample::id(c)?.map(|id| store::delete_report(c, id)).transpose()?)))?;
                upload::forget(app, &gone);
                Ok(Value::Null)
            }
            "upload" => upload::part(app, a),
            "upload.text" => upload::text(app, &s(a, "token")),
            "material.read" => material::read(app, id, a),
            "material.save" => app.write(|c| material::save(c, id, a)),
            "material.delete" => app.write(|c| material::delete(c, n(a, "material"))),
            "draft" => draft::write(app, id, &s(a, "key"), a["line"].as_i64(), a["ai"] != false),
            "draft.accept" => app.write(|c| draft::accept(c, id, a)),
            "review" => draft::review(app, id, &s(a, "key")),
            "roster.open" => roster::open(app, a),
            "roster.match" => roster::matched(app, a),
            "roster.save" => roster::save(app, id, a),
            "doc.attach" => upload::attach(app, id, a),
            "doc.remove" => upload::remove(app, n(a, "file")),
            "doc.out" => upload::out(app, n(a, "file")),
            "paper" => out::paper(app, id, &s(a, "what")),
            "export" => out::export(app, id, &s(a, "what")),
            "link.staff" => link::staff(app, id),
            "link.staff.add" => link::add_staff(app, id, a),
            "link.sales" => link::sales(app, id),
            _ => Err(not_found(method)),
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

    fn data(&self) -> &'static [Table] {
        tools::DATA
    }

    fn gives(&self) -> &'static [&'static str] {
        &[tools::DATES]
    }

    fn left_out(&self) -> &'static [(&'static str, &'static str)] {
        tools::LEFT_OUT
    }

    fn started(&self, app: &Arc<App>) {
        upload::tidy(app);
    }
}

pub fn set_report(c: &plugin_kit::rusqlite::Connection, id: i64, set: &Value) -> Rpc {
    if set["done"] == true {
        let b = store::book(c, id)?;
        if checks::counts(&checks::run(c, &b)?).0 > 0 {
            return Err(user("error.blanks"));
        }
    }
    store::set_report(c, id, set)?;
    Ok(Value::Null)
}
