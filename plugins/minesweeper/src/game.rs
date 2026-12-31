//! The games as they are kept: the one on the screen, the one left for it, and how each finished one ended.
use crate::board::{Board, LEVELS, Level, Mark, Move, State};
use plugin_kit::rpc::Out;
use plugin_kit::rusqlite::{Connection, Row, params};
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{db, now_ms, rusqlite};

/// A clock above this is a mistake of the screen.
const MS_TOP: i64 = 100 * 60 * 60 * 1000;

pub struct Game {
    pub id: i64,
    pub board: Board,
    pub ms: i64,
    /// The assistant made a move, so the result stays out of the records.
    pub helped: bool,
    pub best: bool,
}

const STATES: [(State, &str); 4] = [(State::New, "new"), (State::Playing, "playing"), (State::Won, "won"), (State::Lost, "lost")];
const MARKS: [(Mark, char); 4] = [(Mark::Covered, '.'), (Mark::Open, 'o'), (Mark::Flag, 'f'), (Mark::Boom, 'x')];

pub fn state_name(state: State) -> &'static str {
    STATES.iter().find(|(s, _)| *s == state).map_or("new", |(_, name)| name)
}

impl Game {
    fn of(r: &Row<'_>) -> rusqlite::Result<Self> {
        let (level, mines, marks, state): (String, String, String, String) = (r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?);
        let board = Board {
            level: Level::of(&level).unwrap_or(&LEVELS[0]),
            mines: mines.chars().map(|c| c == '1').collect(),
            marks: marks.chars().map(|c| MARKS.iter().find(|(_, l)| *l == c).map_or(Mark::Covered, |(m, _)| *m)).collect(),
            state: STATES.iter().find(|(_, name)| *name == state).map_or(State::New, |(s, _)| *s),
            lost_by: r.get::<_, Option<i64>>(8)?.and_then(|i| usize::try_from(i).ok()),
        };
        Ok(Game { id: r.get(0)?, board, ms: r.get(5)?, helped: r.get(6)?, best: r.get(7)? })
    }

    fn save(&self, c: &Connection) -> Out<()> {
        let mines: String = self.board.mines.iter().map(|m| if *m { '1' } else { '0' }).collect();
        let marks: String = self.board.marks.iter().map(|m| MARKS.iter().find(|(k, _)| k == m).map_or('.', |(_, l)| *l)).collect();
        c.execute(
            "UPDATE games SET mines = ?2, marks = ?3, state = ?4, ms = ?5, helped = ?6, best = ?7, lost_by = ?8 WHERE id = ?1",
            params![self.id, mines, marks, state_name(self.board.state), self.ms, self.helped, self.best, self.board.lost_by.map(|i| i as i64)],
        )?;
        db::bump(c)?;
        Ok(())
    }

    /// The screen has the clock: it stops while the window is away. It never runs backwards.
    fn clock(&mut self, ms: Option<i64>) {
        if self.board.state == State::Playing {
            self.ms = self.ms.max(ms.unwrap_or(0)).min(MS_TOP);
        }
    }
}

const COLUMNS: &str = "SELECT id, level, mines, marks, state, ms, helped, best, lost_by FROM games ORDER BY id DESC LIMIT 1";

/// The game on the screen. The first one is made here.
pub fn current(c: &Connection) -> Out<Game> {
    if let Some(g) = db::one(c, COLUMNS, [], Game::of)? {
        return Ok(g);
    }
    add(c, &LEVELS[0])?;
    Ok(c.query_row(COLUMNS, [], Game::of)?)
}

fn add(c: &Connection, level: &Level) -> Out<()> {
    c.execute("INSERT INTO games (level, marks) VALUES (?1, ?2)", params![level.id, ".".repeat(level.cells())])?;
    Ok(())
}

/// Whether an unfinished game was left for the one on the screen.
fn left_one(c: &Connection) -> Out<bool> {
    Ok(db::count(c, "SELECT count(*) FROM games", [])? > 1)
}

/// An unfinished game stays to go back to, until the first cell of the new one is opened.
pub fn start(c: &Connection, level: &Level, ms: Option<i64>) -> Out<()> {
    let mut now = current(c)?;
    if now.board.state == State::Playing {
        now.clock(ms);
        now.save(c)?;
        c.execute("DELETE FROM games WHERE id <> ?1", [now.id])?;
    } else {
        c.execute("DELETE FROM games WHERE id = ?1", [now.id])?;
    }
    add(c, level)?;
    db::bump(c)?;
    Ok(())
}

/// False when there is nothing to go back to.
pub fn back(c: &Connection) -> Out<bool> {
    let now = current(c)?;
    if now.board.state != State::New || !left_one(c)? {
        return Ok(false);
    }
    c.execute("DELETE FROM games WHERE id = ?1", [now.id])?;
    db::bump(c)?;
    Ok(true)
}

/// Makes the moves in order and stops when the game is over. Gives how many it tried and how many of them changed something.
pub fn play(c: &Connection, game: &mut Game, moves: &[(Move, usize)], ms: Option<i64>, helped: bool) -> Out<(usize, usize)> {
    let was = game.board.state;
    game.clock(ms);
    let (mut tried, mut changed) = (0, 0);
    for (what, at) in moves {
        if game.board.over() {
            break;
        }
        tried += 1;
        changed += usize::from(game.board.play(*what, *at));
    }
    if changed == 0 {
        return Ok((tried, changed));
    }
    game.helped |= helped;
    let level = game.board.level.id;
    if was == State::New && game.board.state != State::New {
        c.execute("DELETE FROM games WHERE id <> ?1", [game.id])?;
    }
    if game.board.over() {
        let won = game.board.state == State::Won;
        game.best = won && !game.helped && best(c, level)?.is_none_or(|b| game.ms < b);
        c.execute("INSERT INTO results (level, won, ms, helped, at) VALUES (?1, ?2, ?3, ?4, ?5)", params![level, won, game.ms, game.helped, now_ms()])?;
    }
    game.save(c)?;
    Ok((tried, changed))
}

pub fn keep(c: &Connection, id: i64, ms: i64) -> Out<()> {
    let ms = ms.clamp(0, MS_TOP);
    c.execute("UPDATE games SET ms = max(ms, ?2) WHERE id = ?1 AND state = 'playing'", [id, ms])?;
    Ok(())
}

fn best(c: &Connection, level: &str) -> Out<Option<i64>> {
    Ok(c.query_row("SELECT min(ms) FROM results WHERE level = ?1 AND won AND NOT helped", [level], |r| r.get(0))?)
}

/// For each level, of the games the person finished without the assistant.
pub fn records(c: &Connection) -> Out<Value> {
    let mut all = Map::new();
    for l in &LEVELS {
        let count = |sql: &str| db::count(c, sql, [l.id]);
        let played = count("SELECT count(*) FROM results WHERE level = ?1 AND NOT helped")?;
        let won = count("SELECT count(*) FROM results WHERE level = ?1 AND won AND NOT helped")?;
        all.insert(l.id.into(), json!({ "best_ms": best(c, l.id)?, "played": played, "won": won }));
    }
    Ok(Value::Object(all))
}

/// How the board looks. The first is the one a new person sees.
pub const SKINS: [&str; 4] = ["sea", "sky", "jelly", "classic"];

pub fn skin(c: &Connection) -> Out<&'static str> {
    let kept = db::setting(c, "skin")?;
    Ok(SKINS.into_iter().find(|s| kept == *s).unwrap_or(SKINS[0]))
}

/// False when there is no such skin.
pub fn put_skin(c: &Connection, name: &str) -> Out<bool> {
    if !SKINS.contains(&name) {
        return Ok(false);
    }
    db::put_setting(c, "skin", &json!(name))?;
    db::bump(c)?;
    Ok(true)
}

/// Everything the screen draws. Where the mines are is not in it until the game is over.
pub fn view(c: &Connection) -> Out<Value> {
    let g = current(c)?;
    let Board { level, state, .. } = &g.board;
    Ok(json!({
        "rev": db::rev(c)?,
        "game": { "id": g.id, "level": level.id, "wide": level.wide, "high": level.high, "mines": level.mines, "left": g.board.left(),
            "state": state_name(*state), "cells": g.board.seen(), "ms": g.ms, "helped": g.helped, "best": g.best, "lost_by": g.board.lost_by },
        "back": *state == State::New && left_one(c)?,
        "levels": LEVELS.iter().map(|l| json!({ "id": l.id, "wide": l.wide, "high": l.high, "mines": l.mines })).collect::<Vec<_>>(),
        "records": records(c)?,
        "skin": skin(c)?,
    }))
}
