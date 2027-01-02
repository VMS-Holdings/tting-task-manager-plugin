//! What the plugin is made of. `call` is the whole list of what the screen can ask for.
use crate::jobs::Desk;
use crate::{channels, common, export, home, ideas, planned, sample, scripts, sources, talk, templates, texts, tools, voices};
use plugin_kit::rpc::{Out, Rpc, not_found};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{Asked, Edit, Plan, Tool};
use plugin_kit::{App, Plugin, Table, db};
use std::sync::Arc;

#[derive(Default)]
pub struct This {
    pub desk: Arc<Desk>,
}

const METHODS: &[&str] = &[
    "state", "rev", "prefs.save", "channel.pick", "channel.add", "channel.save", "channel.counts", "channel.delete", "audience.draft",
    "title_rules.draft", "ideas.list", "idea.get", "idea.add", "idea.save", "idea.move", "idea.delete", "ideas.make", "ideas.look", "ideas.model",
    "idea.titles", "idea.retopic", "calendar.planned", "calendar.take", "scripts.list", "script.get", "script.add", "script.save",
    "script.delete", "questions.make", "outline.make", "outline.to_script", "text.save", "text.keep", "text.swap", "version.get",
    "version.list", "version.compare", "version.restore", "script.start_over", "mend", "talk.say", "talk.drop", "hooks.make", "hook.use", "number.ok",
    "write.start", "write.stop", "write.resume", "job.get", "sources.list", "source.get", "source.add", "source.read", "source.words", "source.search",
    "source.sift", "source.attach", "source.detach", "source.star", "source.delete", "voices.list", "voice.add", "voice.save", "voice.default",
    "voice.delete", "voice.draft", "voice.preview", "template.get", "template.add", "template.copy", "template.save", "template.delete", "template.draft",
    "export", "prompter", "widget", "sample.load", "sample.clear",
];

impl Plugin for This {
    fn id(&self) -> &'static str {
        "video_scripts"
    }

    fn migrations(&self) -> &'static [&'static str] {
        &[include_str!("../migrations/0001_init.sql")]
    }

    fn methods(&self) -> &'static [&'static str] {
        METHODS
    }

    fn started(&self, app: &Arc<App>) {
        if let Err(e) = self.desk.open(app) {
            eprintln!("the writing left over from before is not put in order: {}", e.1);
        }
    }

    fn call(&self, app: &App, method: &str, args: &Value) -> Rpc {
        let (group, _) = method.split_once('.').unwrap_or((method, ""));
        match group {
            "state" => home::state(app),
            "rev" => Ok(json!({ "rev": db::rev(&app.db()?)? })),
            "prefs" => home::save_pref(app, args),
            "widget" => home::widget(app),
            "channel" | "audience" | "title_rules" => self.channel(app, method, args),
            "ideas" | "idea" | "calendar" => idea(app, method, args),
            "scripts" | "script" | "questions" | "outline" | "hooks" | "hook" | "number" => self.script(app, method, args),
            "text" | "version" | "mend" | "talk" => text(app, method, args),
            "write" | "job" => self.writing(app, method, args),
            "sources" | "source" => source(app, method, args),
            "voices" | "voice" => voice(app, method, args),
            "template" => template(app, method, args),
            "export" => export::make(app, args),
            "prompter" => export::prompter(app, args),
            _ => match method {
                "sample.load" => app.write(|c| Ok(json!({ "added": sample::load(app, c)? }))),
                "sample.clear" => app.write(|c| sample::clear(&self.desk, c)),
                _ => Err(not_found(method)),
            },
        }
    }

    fn tools(&self) -> &'static [Tool] {
        tools::TOOLS
    }

    fn tool(&self, app: &App, name: &str, args: &Value) -> Rpc {
        tools::look::run(&self.desk, app, name, args)
    }

    fn edits(&self) -> &'static [Edit] {
        tools::EDITS
    }

    fn plan(&self, asked: &Asked) -> Out<Plan> {
        tools::change::plan(&self.desk, asked)
    }

    fn left_out(&self) -> &'static [(&'static str, &'static str)] {
        tools::LEFT_OUT
    }

    fn data(&self) -> &'static [Table] {
        tools::DATA
    }

    fn gives(&self) -> &'static [&'static str] {
        &[tools::WRITTEN]
    }
}

fn id(args: &Value) -> Out<i64> {
    common::id(args, "id")
}

fn script_id(args: &Value) -> Out<i64> {
    common::id(args, "script")
}

/// A change that has nothing to tell.
fn quiet(app: &App, work: impl FnOnce(&Connection) -> Out<()>) -> Rpc {
    app.write(|c| work(c).map(|()| json!({})))
}

/// A change that gives the id of what it added.
fn added<T: Into<Value>>(app: &App, work: impl FnOnce(&Connection) -> Out<T>) -> Rpc {
    app.write(|c| Ok(json!({ "id": work(c)?.into() })))
}

impl This {
    fn channel(&self, app: &App, method: &str, args: &Value) -> Rpc {
        match method {
            "channel.pick" => quiet(app, |c| channels::pick(c, id(args)?)),
            "channel.add" => added(app, |c| channels::add(app, c, args)),
            "channel.save" => app.write(|c| channels::save(c, args)),
            "channel.counts" => channels::counts(&app.db()?, id(args)?),
            "channel.delete" => quiet(app, |c| channels::delete(&self.desk, c, id(args)?)),
            "audience.draft" => channels::draft_audience(app, args),
            "title_rules.draft" => channels::draft_title_rules(app, args),
            _ => Err(not_found(method)),
        }
    }

    fn script(&self, app: &App, method: &str, args: &Value) -> Rpc {
        match method {
            "scripts.list" => scripts::list(app, &app.db()?, args),
            "script.get" => {
                let mut out = scripts::get(app, &app.db()?, id(args)?)?;
                out["hooks_making"] = json!(self.desk.hooks_making(id(args)?));
                Ok(out)
            }
            "script.add" => added(app, |c| scripts::add(app, c, args, "manual")),
            "script.save" => app.write(|c| scripts::save(app, c, args)),
            "script.delete" => quiet(app, |c| scripts::delete(&self.desk, c, id(args)?)),
            "script.start_over" => app.write(|c| texts::start_over(c, id(args)?)),
            "questions.make" => talk::questions(app, args),
            "outline.make" => talk::outline(app, args),
            "outline.to_script" => quiet(app, |c| texts::from_outline(app, c, script_id(args)?)),
            "hooks.make" => self.desk.make_hooks(app, args),
            "hook.use" => app.write(|c| talk::use_hook(app, c, id(args)?)),
            "number.ok" => app.write(|c| scripts::number_ok(c, args)),
            _ => Err(not_found(method)),
        }
    }

    fn writing(&self, app: &App, method: &str, args: &Value) -> Rpc {
        match method {
            "write.start" => quiet(app, |c| self.desk.start(c, args)),
            "write.stop" => quiet(app, |c| self.desk.stop(c, script_id(args)?)),
            "write.resume" => quiet(app, |c| self.desk.resume(c, script_id(args)?)),
            "job.get" => crate::jobs::get(app, &app.db()?, script_id(args)?),
            _ => Err(not_found(method)),
        }
    }
}

fn idea(app: &App, method: &str, args: &Value) -> Rpc {
    match method {
        "ideas.list" => ideas::list(app, &app.db()?, args),
        "idea.get" => ideas::get(app, &app.db()?, id(args)?),
        "idea.add" => app.write(|c| Ok(json!({ "ids": ideas::add(app, c, args, "manual")? }))),
        "idea.save" => app.write(|c| ideas::save(app, c, args)),
        "idea.move" => app.write(|c| ideas::go(c, args)),
        "idea.delete" => quiet(app, |c| ideas::delete(c, id(args)?)),
        "ideas.make" => ideas::make(app, args),
        "ideas.look" => ideas::look(app, args),
        "ideas.model" => ideas::model(app, args),
        "idea.titles" => ideas::titles(app, args),
        "idea.retopic" => ideas::retopic(app, args),
        "calendar.planned" => planned::list(app),
        "calendar.take" => app.write(|c| planned::take(app, c, args)),
        _ => Err(not_found(method)),
    }
}

fn text(app: &App, method: &str, args: &Value) -> Rpc {
    match method {
        "text.save" => app.write(|c| texts::save(app, c, args)),
        "text.keep" => app.write(|c| texts::keep(app, c, args)),
        "text.swap" => app.write(|c| texts::swap(app, c, args)),
        "version.list" => texts::versions(app, &app.db()?, args),
        "version.get" => texts::version(app, &app.db()?, args),
        "version.compare" => texts::compare(&app.db()?, args),
        "version.restore" => quiet(app, |c| texts::restore(c, script_id(args)?, common::side(args)?, common::id(args, "n")?).map(|_| ())),
        "mend" => talk::mend(app, args),
        "talk.say" => talk::send(app, args),
        "talk.drop" => quiet(app, |c| talk::drop_swap(c, common::id(args, "message")?)),
        _ => Err(not_found(method)),
    }
}

fn source(app: &App, method: &str, args: &Value) -> Rpc {
    match method {
        "sources.list" => sources::list(&app.db()?, args),
        "source.get" => sources::get(&app.db()?, id(args)?),
        "source.add" => app.write(|c| sources::add(app, c, args)),
        "source.read" => sources::read(app, args),
        "source.words" => sources::words(app, args),
        "source.search" => sources::search(app, args),
        "source.sift" => sources::sift(app, id(args)?),
        "source.attach" => quiet(app, |c| sources::attach(c, script_id(args)?, &common::ids(args, "ids", 1_000)?)),
        "source.detach" => quiet(app, |c| sources::detach(c, script_id(args)?, &common::ids(args, "ids", 1_000)?)),
        "source.star" => quiet(app, |c| sources::star(c, id(args)?, args["on"] == true)),
        "source.delete" => quiet(app, |c| sources::delete(c, id(args)?)),
        _ => Err(not_found(method)),
    }
}

fn voice(app: &App, method: &str, args: &Value) -> Rpc {
    match method {
        "voices.list" => voices::list(app, &app.db()?, args),
        "voice.add" => added(app, |c| voices::insert(c, channels::home(app, c, args)?, args)),
        "voice.save" => app.write(|c| voices::save(c, args)),
        "voice.default" => quiet(app, |c| voices::make_default(c, id(args)?)),
        "voice.delete" => quiet(app, |c| voices::delete(c, id(args)?)),
        "voice.draft" => voices::draft(app, args),
        "voice.preview" => voices::preview(app, args),
        _ => Err(not_found(method)),
    }
}

fn template(app: &App, method: &str, args: &Value) -> Rpc {
    let id = args["id"].as_str().unwrap_or_default();
    match method {
        "template.get" => templates::full(app, &app.db()?, id),
        "template.add" => added(app, |c| templates::add(c, args)),
        "template.copy" => added(app, |c| templates::copy(app, c, id)),
        "template.save" => app.write(|c| templates::save(app, c, args)),
        "template.delete" => quiet(app, |c| templates::delete(c, id)),
        "template.draft" => templates::draft(app, args),
        _ => Err(not_found(method)),
    }
}
