//! What the plugin is made of. `call` is the whole list of what the screen can ask for.
use crate::board::{Level, Mark, Move};
use crate::{game, tools};
use plugin_kit::rpc::{Rpc, not_found, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::Tool;
use plugin_kit::{App, Plugin, db};

pub struct This;

impl Plugin for This {
    fn id(&self) -> &'static str {
        "minesweeper"
    }

    fn migrations(&self) -> &'static [&'static str] {
        &[include_str!("../migrations/0001_games.sql"), include_str!("../migrations/0002_lost_by.sql")]
    }

    fn methods(&self) -> &'static [&'static str] {
        &["state", "rev", "open", "flag", "around", "new", "back", "keep", "skin"]
    }

    fn call(&self, app: &App, method: &str, args: &Value) -> Rpc {
        match method {
            "state" => app.write(game::view),
            "rev" => Ok(json!({ "rev": db::rev(&app.db()?)? })),
            "open" | "flag" | "around" => app.write(|c| press(c, method, args)),
            "new" => app.write(|c| {
                let level = Level::of(args["level"].as_str().unwrap_or_default()).ok_or_else(|| user("error.failed"))?;
                let ms = args["ms"].as_i64().filter(|_| args["game"].as_i64() == game::current(c).ok().map(|g| g.id));
                game::start(c, level, ms)?;
                game::view(c)
            }),
            "back" => app.write(|c| {
                game::back(c)?;
                game::view(c)
            }),
            "skin" => app.write(|c| {
                game::put_skin(c, args["skin"].as_str().unwrap_or_default())?.then_some(()).ok_or_else(|| user("error.failed"))?;
                game::view(c)
            }),
            "keep" => app.write(|c| {
                game::keep(c, args["game"].as_i64().unwrap_or(0), args["ms"].as_i64().unwrap_or(0))?;
                Ok(json!({}))
            }),
            _ => Err(not_found(method)),
        }
    }

    fn tools(&self) -> &'static [Tool] {
        tools::TOOLS
    }

    fn tool(&self, app: &App, name: &str, args: &Value) -> Rpc {
        tools::run(app, name, args)
    }

    fn left_out(&self) -> &'static [(&'static str, &'static str)] {
        &[
            ("rev", "The screen asks it every two seconds to see whether something changed."),
            ("keep", "The screen writes down how long the open game has been going on."),
        ]
    }
}

/// A press meant for a game that is no longer on the screen does nothing.
fn press(c: &Connection, method: &str, args: &Value) -> Rpc {
    let mut now = game::current(c)?;
    let at = args["at"].as_u64().and_then(|i| usize::try_from(i).ok()).filter(|i| *i < now.board.marks.len()).ok_or_else(|| user("error.failed"))?;
    if args["game"].as_i64() == Some(now.id) {
        let what = match method {
            "open" => Move::Open,
            "around" => Move::Around,
            _ if now.board.marks[at] == Mark::Flag => Move::Unflag,
            _ => Move::Flag,
        };
        game::play(c, &mut now, &[(what, at)], args["ms"].as_i64(), args["helped"].as_bool().unwrap_or(false))?;
    }
    game::view(c)
}
