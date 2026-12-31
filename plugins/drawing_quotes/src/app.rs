//! What the plugin is made of. `call` and `work` are the whole list of what the screen can ask for.
use crate::check::id;
use crate::num::int;
use crate::{actuals, draft, files, finding, history, import, lines, others, parts, read, rules, sample, setup, similar, tools};
use plugin_kit::rpc::{Out, Rpc, not_found, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{Asked, Edit, Plan, Tool};
use plugin_kit::{App, Env, Plugin, Table, db};
use std::sync::{Arc, OnceLock};

pub struct This;

/// The app of this process, for work that goes on after the answer.
static RUNNING: OnceLock<Arc<App>> = OnceLock::new();

pub fn running() -> Out<Arc<App>> {
    RUNNING.get().cloned().ok_or_else(|| user("error.failed"))
}

const METHODS: &[&str] = &[
    "state", "rev", "summary", "thumbs", "part", "part.add", "part.change", "part.process", "part.suggestion", "part.archive", "part.delete", "part.from_history",
    "upload.take", "upload.start", "upload.data", "upload.page", "upload.finish", "upload.cancel", "page.image", "file.open", "file.main", "file.delete", "read.start", "read.stop", "read.skip",
    "finding.add", "finding.change", "finding.delete", "finding.restore", "finding.text",
    "material_line.add", "material_line.change", "material_line.delete", "material_line.restore", "operation.add", "operation.change", "operation.move", "operation.delete", "operation.restore",
    "line.keep", "cost.preview", "cost.copy", "cost.undo",
    "price.preview", "price.margin", "price.add", "price.change", "price.delete", "price.restore", "price.rates", "price.unit", "price.decimals", "price.confirm", "price.reopen",
    "similar", "search.add", "search.change", "search.delete", "job", "history", "draft", "draft.use", "actuals.read", "actuals.save", "import.read", "import.check", "import.add", "import.undo",
    "review.answer", "review.cancel", "review.assign", "review.past", "rules", "rule.save", "rule.on", "rule.delete", "rule.test",
    "process.save", "process.delete", "stock.save", "stock.delete", "defaults.save", "sample.load", "sample.clear", "others.customers", "others.people", "others.prices",
];

impl Plugin for This {
    fn id(&self) -> &'static str {
        "drawing_quotes"
    }

    fn migrations(&self) -> &'static [&'static str] {
        &[include_str!("../migrations/0001_init.sql")]
    }

    fn methods(&self) -> &'static [&'static str] {
        METHODS
    }

    fn call(&self, app: &App, method: &str, args: &Value) -> Rpc {
        setup::ready(app)?;
        let env = app.env();
        match method {
            "state" => parts::state(&app.db()?, args),
            "rev" => Ok(json!({ "rev": db::rev(&app.db()?)?, "reading": read::reading() })),
            "summary" => parts::summary(&app.db()?),
            "thumbs" => files::thumbs(app, args),
            "part" => parts::full(&app.db()?, id(args, "id")?),
            "upload.take" => files::take_dropped(&env, args),
            "upload.start" => files::start(app, args),
            "upload.data" => files::data(&env, args),
            "upload.page" => files::page(&env, args),
            "upload.finish" => files::finish(app, args),
            "upload.cancel" => files::cancel(&env, args),
            "page.image" => files::page_image(app, args),
            "file.open" => files::original(app, id(args, "file")?),
            "read.start" => read::start(&running()?, args),
            "read.stop" => read::stop(app, id(args, "file")?),
            "read.skip" => read::skip(app, id(args, "file")?),
            "finding.text" => Ok(json!({ "text": finding::text(&s(args, "kind"), &args["value"]) })),
            "cost.preview" => lines::preview(&app.db()?, args),
            "price.preview" => lines::preview_margin(&app.db()?, id(args, "part")?, &args["bp"]),
            "similar" => similar::search(&app.db()?, args),
            "job" => history::job(&app.db()?, id(args, "id")?),
            "history" => history::list(&app.db()?, args),
            "draft" => draft::make(app, args),
            "actuals.read" => actuals::read(app, args),
            "import.read" => import::read(app, args),
            "import.check" => import::check(app, args),
            "import.add" => import::add(app, args),
            "import.undo" => import::undo(app, args),
            "review.past" => rules::past(&app.db()?, &env, args),
            "rules" => rules::list(&app.db()?, &env, args),
            "rule.test" => rules::test(&app.db()?, &env, args),
            "others.customers" => others::customers(app, args),
            "others.people" => others::people(app),
            "others.prices" => others::prices(app, args),
            _ => {
                let mut unused = vec![];
                let answer = app.write(|c| work(c, &env, method, args, &mut unused))?;
                files::remove(&env, &unused);
                Ok(answer)
            }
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
        &[tools::CONFIRMED]
    }

    fn left_out(&self) -> &'static [(&'static str, &'static str)] {
        tools::LEFT_OUT
    }

    /// They can change a margin or a unit price, and the tools for them ask only when they do.
    fn also_asks(&self) -> &'static [&'static str] {
        &["part.process", "process.save", "cost.undo"]
    }

    fn started(&self, app: &Arc<App>) {
        if RUNNING.set(app.clone()).is_err() {
            return;
        }
        files::clean_uploads(&app.env());
        if let Err(e) = app.write(|c| read::wake(c).map(|()| Value::Null)) {
            eprintln!("start: {}", e.1);
        }
        let app = app.clone();
        std::thread::spawn(move || files::sweep(&app).map_err(|e| eprintln!("files: {}", e.1)));
    }
}

/// `{part: id}` of an answer becomes the whole part.
fn widen(c: &Connection, mut answer: Value) -> Rpc {
    if let Some(id) = answer["part"].as_i64() {
        answer["part"] = parts::full(c, id)?["part"].clone();
    }
    Ok(answer)
}

/// The changes, in the transaction of `c`. Folders of files nothing refers to any more are put into `unused`: they are removed when
/// the transaction is through.
pub fn work(c: &Connection, env: &Env, method: &str, args: &Value, unused: &mut Vec<String>) -> Rpc {
    let found = |answer: Value| -> Rpc {
        if let Some(part) = answer["part"].as_i64() {
            rules::look(c, env, part)?;
        }
        widen(c, answer)
    };
    match method {
        "part.add" => parts::add(c, env),
        "part.change" => parts::change(c, env, args),
        "part.process" => parts::process(c, env, args),
        "part.suggestion" => parts::suggestion(c, env, args),
        "part.archive" => parts::archive(c, id(args, "id")?, args["on"] == true),
        "part.delete" => {
            unused.extend(parts::delete(c, id(args, "id")?)?);
            Ok(json!({ "ok": true }))
        }
        "part.from_history" => parts::from_history(c, env, id(args, "id")?),
        "file.main" => files::set_main(c, id(args, "id")?),
        "file.delete" => {
            let (part, folders) = files::delete(c, env, id(args, "id")?)?;
            unused.extend(folders);
            parts::full(c, part)
        }
        "finding.add" => found(finding::add(c, args)?),
        "finding.change" => found(finding::change(c, args)?),
        "finding.delete" => found(finding::delete(c, args)?),
        "finding.restore" => found(finding::restore(c, args)?),
        "material_line.add" => lines::add_material(c, args),
        "material_line.change" => lines::change(c, args, false),
        "material_line.delete" => lines::delete(c, id(args, "id")?, false),
        "material_line.restore" => lines::restore(c, &args["removed"], false),
        "operation.add" => lines::add_operation(c, args),
        "operation.change" => lines::change(c, args, true),
        "operation.move" => lines::move_operation(c, id(args, "id")?, id(args, "to")?),
        "operation.delete" => lines::delete(c, id(args, "id")?, true),
        "operation.restore" => lines::restore(c, &args["removed"], true),
        "line.keep" => lines::keep(c, args),
        "cost.copy" => lines::copy_cost(c, env, id(args, "part")?, id(args, "from")?),
        "cost.undo" => lines::undo(c, env, id(args, "part")?),
        "price.margin" => lines::margin(c, id(args, "part")?, &args["bp"]),
        "price.add" => lines::add_price(c, args),
        "price.change" => lines::change_price(c, args),
        "price.delete" => lines::delete_price(c, id(args, "id")?),
        "price.restore" => lines::restore_price(c, &args["removed"]),
        "price.rates" => lines::rates(c, args),
        "price.unit" => lines::unit(c, args),
        "price.decimals" => lines::decimals(c, args),
        "price.confirm" => lines::confirm(c, args),
        "price.reopen" => lines::reopen(c, env, id(args, "part")?),
        "search.add" => similar::add_search(c, args),
        "search.change" => similar::change_search(c, args),
        "search.delete" => similar::delete_search(c, id(args, "id")?),
        "draft.use" => draft::take(c, env, args),
        "actuals.save" => history::save_actuals(c, args),
        "review.answer" => widen(c, rules::answer(c, env, args)?),
        "review.cancel" => widen(c, rules::cancel(c, env, args)?),
        "review.assign" => widen(c, rules::assign(c, env, args)?),
        "rule.save" => rules::save(c, env, args),
        "rule.on" => rules::turn(c, env, args),
        "rule.delete" => rules::delete(c, env, args),
        "process.save" => setup::save_process(c, args),
        "process.delete" => setup::delete_process(c, id(args, "id")?),
        "stock.save" => setup::save_stock(c, args),
        "stock.delete" => setup::delete_stock(c, id(args, "id")?),
        "defaults.save" => setup::save_defaults(c, args),
        "sample.load" => sample::load(c, env),
        "sample.clear" => {
            unused.extend(sample::clear(c)?);
            Ok(json!({ "ok": true }))
        }
        _ => Err(not_found(method)),
    }
}

/// Is a file being read right now?
pub fn is_reading(file: &Value) -> bool {
    int(file).is_some_and(|f| read::reading().contains(&f))
}
