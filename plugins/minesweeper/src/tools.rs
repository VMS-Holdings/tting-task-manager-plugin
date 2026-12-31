//! What an assistant can do here. It sees what the person sees: an open game never tells where the mines are.
use crate::board::{Board, Level, Mark, Move, State};
use crate::game::{self, Game};
use plugin_kit::App;
use plugin_kit::rpc::{Out, Rpc};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{Tool, done, tell};

const BOARD: &str = "minesweeper_board";
const PLAY: &str = "minesweeper_play";
const NEW: &str = "minesweeper_new";
const BACK: &str = "minesweeper_back";
const SKIN: &str = "minesweeper_skin";
const MOST: usize = 100;

pub const TOOLS: &[Tool] = &[
    Tool {
        name: BOARD,
        does: "The Minesweeper game on the screen and the person's records. Rows and columns count from 1 at the top left. `rows` has one letter for each cell: `#` covered, `F` flag, `0` to `8` open with that many mines around it. After a loss also `*` a mine, `X` the mine that went off, `W` a wrong flag. `edges` lists each open number that still has covered cells around it, with those cells as [row, column] and the flags around it: reason from these.",
        reads: true,
        props: || json!({}),
        need: &[],
        covers: &["state"],
    },
    Tool {
        name: PLAY,
        does: "Makes moves in the game on the screen, in order, and gives the board after them. Only when the person asks you to play or to make a move: opening a mine loses their game, and a game you played in stays out of their records. Asked for a hint, answer in words and do not move. It stops when the game is over.",
        reads: false,
        props: || {
            json!({ "moves": { "type": "array", "minItems": 1, "maxItems": MOST, "items": {
                "type": "object", "additionalProperties": false, "required": ["do", "row", "column"],
                "properties": {
                    "do": { "type": "string", "enum": ["open", "flag", "unflag", "around"], "description": "`around` opens the covered cells around an open number that has all its flags." },
                    "row": { "type": "integer", "minimum": 1 },
                    "column": { "type": "integer", "minimum": 1 },
                }
            } } })
        },
        need: &["moves"],
        covers: &["open", "flag", "around"],
    },
    Tool {
        name: NEW,
        does: "Starts a new game: easy (9 by 9, 10 mines), medium (16 by 16, 40 mines) or hard (30 wide, 16 high, 99 mines). An unfinished game can be taken up again with minesweeper_back until the first cell of the new one is opened.",
        reads: false,
        props: || json!({ "level": { "type": "string", "enum": ["easy", "medium", "hard"] } }),
        need: &["level"],
        covers: &["new"],
    },
    Tool {
        name: BACK,
        does: "Goes back to the unfinished game that was left for a new one. Works until the first cell of the new one is opened.",
        reads: false,
        props: || json!({}),
        need: &[],
        covers: &["back"],
    },
    Tool {
        name: SKIN,
        does: "Changes how the board looks: sea (water over a sandy beach, the first one), sky (glass over the night sky), jelly (pink and blue jelly) or classic (gray buttons of the nineties). The game goes on as it was.",
        reads: false,
        props: || json!({ "skin": { "type": "string", "enum": game::SKINS } }),
        need: &["skin"],
        covers: &["skin"],
    },
];

pub fn run(app: &App, name: &str, args: &Value) -> Rpc {
    app.write(|c| match name {
        PLAY => play(c, args),
        NEW => {
            let level =
                Level::of(args["level"].as_str().unwrap_or_default()).ok_or_else(|| tell("`level` must be easy, medium or hard. Nothing was changed."))?;
            game::start(c, level, None)?;
            done(format!("A new {} game is on the screen.", level.id), told(c)?)
        }
        BACK => {
            if !game::back(c)? {
                return Err(tell("There is no unfinished game to go back to. Nothing was changed."));
            }
            done("The unfinished game is on the screen again.", told(c)?)
        }
        SKIN => {
            let name = args["skin"].as_str().unwrap_or_default();
            if !game::put_skin(c, name)? {
                return Err(tell("`skin` must be sea, sky, jelly or classic. Nothing was changed."));
            }
            done(format!("The board has the {name} skin now."), json!({ "skin": name }))
        }
        _ => done(said(&game::current(c)?.board), told(c)?),
    })
}

fn play(c: &Connection, args: &Value) -> Rpc {
    let mut now = game::current(c)?;
    if now.board.over() {
        return Err(tell(format!("This game is over. Nothing was changed. {NEW} starts another one.")));
    }
    let asked = args["moves"].as_array().map(Vec::as_slice).unwrap_or_default();
    if asked.is_empty() || asked.len() > MOST {
        return Err(tell(format!("`moves` must hold 1 to {MOST} moves. Nothing was changed.")));
    }
    let moves = asked.iter().map(|m| one(&now.board, m)).collect::<Out<Vec<_>>>()?;
    let (tried, changed) = game::play(c, &mut now, &moves, None, true)?;
    let mut text = said(&now.board);
    if changed < tried {
        text += &format!(" {} of the moves changed nothing: the cell was open or flagged already, or its number did not have all its flags.", tried - changed);
    }
    if tried < moves.len() {
        text += &format!(" The last {} moves were not made, since the game was over.", moves.len() - tried);
    }
    done(text, told(c)?)
}

fn one(board: &Board, m: &Value) -> Out<(Move, usize)> {
    let Level { wide, high, .. } = *board.level;
    let what = match m["do"].as_str().unwrap_or_default() {
        "open" => Move::Open,
        "flag" => Move::Flag,
        "unflag" => Move::Unflag,
        "around" => Move::Around,
        _ => {
            return Err(tell("`do` must be open, flag, unflag or around. Nothing was changed."));
        }
    };
    let inside = |v: &Value, top: usize| v.as_u64().and_then(|n| usize::try_from(n).ok()).filter(|n| (1..=top).contains(n));
    match (inside(&m["row"], high), inside(&m["column"], wide)) {
        (Some(row), Some(column)) => Ok((what, (row - 1) * wide + column - 1)),
        _ => Err(tell(format!("This board has rows 1 to {high} and columns 1 to {wide}. Nothing was changed."))),
    }
}

fn said(board: &Board) -> String {
    match board.state {
        State::New => "No cell is open yet. The first one never is a mine.".into(),
        State::Playing => format!("The game goes on. Mines without a flag: {}.", board.left()),
        State::Won => "The game is won.".into(),
        State::Lost => {
            let at = board.marks.iter().position(|m| *m == Mark::Boom).unwrap_or(0);
            let place = |i: usize| format!("row {}, column {}", i / board.level.wide + 1, i % board.level.wide + 1);
            let why = board.lost_by.map(|by| {
                let wrong: Vec<String> = board.level.around(by).filter(|i| board.marks[*i] == Mark::Flag && !board.mines[*i]).map(place).collect();
                format!(" The number at {} was pressed with a wrong flag around it, at {}, so the cells around it opened.", place(by), wrong.join(" and "))
            });
            format!("The game is lost: a mine went off at {}.{}", place(at), why.unwrap_or_default())
        }
    }
}

fn told(c: &Connection) -> Out<Value> {
    let Game { board, ms, helped, .. } = game::current(c)?;
    let level = board.level;
    let place = |i: usize| json!([i / level.wide + 1, i % level.wide + 1]);
    let seen: Vec<char> = board.seen().chars().collect();
    let rows: Vec<String> = seen.chunks(level.wide).map(|r| r.iter().collect()).collect();
    let edge = |i: usize| {
        let covered: Vec<Value> = level.around(i).filter(|a| board.marks[*a] == Mark::Covered).map(place).collect();
        (board.marks[i] == Mark::Open && !covered.is_empty())
            .then(|| json!({ "at": place(i), "number": board.number(i), "flags": board.flags_around(i), "covered": covered }))
    };
    let edges: Vec<Value> = if board.state == State::Playing { (0..level.cells()).filter_map(edge).collect() } else { vec![] };
    Ok(json!({
        "level": level.id, "rows_high": level.high, "columns_wide": level.wide, "mines": level.mines, "mines_without_flag": board.left(),
        "state": game::state_name(board.state), "seconds": ms / 1000, "assistant_played": helped, "rows": rows, "edges": edges, "records": game::records(c)?, "skin": game::skin(c)?,
    }))
}
