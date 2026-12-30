use crate::app::This;
use crate::board::{Board, Dice, LEVELS, Level, Mark, Move, State, lay};
use plugin_kit::App;
use plugin_kit::serde_json::{Value, json};
use std::sync::Arc;

fn open() -> Arc<App> {
    App::test(This, env!("CARGO_MANIFEST_DIR"), "en")
}

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn state(app: &App) -> Value {
    call(app, "state", json!({}))
}

fn press(app: &App, method: &str, at: usize, ms: i64) -> Value {
    let game = state(app)["game"]["id"].clone();
    call(app, method, json!({ "game": game, "at": at, "ms": ms }))
}

/// Shuts the last cell of the easy board in: the rest of the bottom row and the two cells above it are the ten mines.
fn known_mines(app: &App) {
    state(app);
    let mines = format!("{}{}0", "0".repeat(70), "1".repeat(10));
    app.db().unwrap().execute("UPDATE games SET mines = ?1 WHERE id = (SELECT max(id) FROM games)", [mines]).unwrap();
}

/// Opens everything that is not a mine.
fn win(app: &App, ms: i64) -> Value {
    known_mines(app);
    press(app, "open", 0, 0);
    press(app, "open", 80, ms)
}

fn board(mines: &[usize]) -> Board {
    Board { level: &LEVELS[0], mines: (0..81).map(|i| mines.contains(&i)).collect(), marks: vec![Mark::Covered; 81], state: State::New, lost_by: None }
}

#[test]
fn a_cell_has_only_its_own_neighbours() {
    let easy = &LEVELS[0];
    assert_eq!(easy.around(0).collect::<Vec<_>>(), [1, 9, 10]);
    assert_eq!(easy.around(8).collect::<Vec<_>>(), [7, 16, 17]);
    assert_eq!(easy.around(80).collect::<Vec<_>>(), [70, 71, 79]);
    assert_eq!(easy.around(40).count(), 8);
}

#[test]
fn the_first_cell_and_those_around_it_are_never_mines() {
    for level in &LEVELS {
        for first in 0..level.cells() {
            let mines = lay(level, first, &mut Dice::new());
            assert_eq!(mines.iter().filter(|m| **m).count(), level.mines);
            assert!(!mines[first] && level.around(first).all(|i| !mines[i]), "{} {first}", level.id);
        }
    }
}

#[test]
fn mines_fall_everywhere_alike() {
    let level = &LEVELS[0];
    let mut dice = Dice::new();
    let mut fell = vec![0; level.cells()];
    for _ in 0..20_000 {
        for (n, mine) in fell.iter_mut().zip(lay(level, 0, &mut dice)) {
            *n += i32::from(mine);
        }
    }
    // 10 mines on 77 cells: about 2,597 each.
    for (i, n) in fell.iter().enumerate().filter(|(i, _)| ![0, 1, 9, 10].contains(i)) {
        assert!((2_300..2_900).contains(n), "cell {i}: {n}");
    }
}

#[test]
fn an_empty_cell_opens_its_area_and_leaves_flags_alone() {
    let mut b = board(&(72..81).chain([71]).collect::<Vec<_>>());
    b.play(Move::Flag, 1);
    assert!(b.play(Move::Open, 0));
    assert_eq!((b.marks[1], b.marks[9], b.marks[63]), (Mark::Flag, Mark::Open, Mark::Open));
    assert_eq!(b.state, State::Playing);
    assert!(!b.play(Move::Open, 1), "a flag protects its cell");
    b.play(Move::Unflag, 1);
    b.play(Move::Open, 1);
    assert_eq!(b.state, State::Won);
    assert_eq!(b.left(), 0, "the mines get their flags");
}

#[test]
fn a_number_opens_around_it_only_with_all_its_flags() {
    let mut b = board(&[0, 80]);
    b.level = &Level { id: "easy", wide: 9, high: 9, mines: 2 };
    b.play(Move::Open, 10);
    assert!(!b.play(Move::Around, 10));
    b.play(Move::Flag, 0);
    assert!(b.play(Move::Around, 10));
    assert_eq!(b.state, State::Won);

    let mut b = board(&[0, 80]);
    b.play(Move::Open, 10);
    b.play(Move::Flag, 1);
    b.play(Move::Around, 10);
    assert_eq!(b.state, State::Lost, "a wrong flag costs the game");
    assert_eq!(&b.seen()[..2], "XW");
    assert_eq!(b.seen().chars().last(), Some('*'));
    assert!(!b.play(Move::Open, 5), "nothing moves after the end");
}

#[test]
fn an_open_game_does_not_tell_where_the_mines_are() {
    let app = open();
    let s = press(&app, "open", 40, 0);
    assert_eq!(s["game"]["state"], "playing");
    assert!(s["game"]["cells"].as_str().unwrap().chars().all(|c| "#012345678".contains(c)), "{s}");
    let told = app.tool("minesweeper_board", &json!({}), None, false).unwrap().to_string();
    assert!(!told.contains('*') && !told.contains("\"mines\":\""), "{told}");
}

#[test]
fn a_game_goes_on_after_the_app_was_closed() {
    let app = open();
    let before = press(&app, "open", 40, 0);
    call(&app, "keep", json!({ "game": before["game"]["id"], "ms": 5000 }));
    call(&app, "keep", json!({ "game": before["game"]["id"], "ms": 3000 }));
    let after = state(&app);
    assert_eq!(after["game"]["cells"], before["game"]["cells"]);
    assert_eq!(after["game"]["ms"], 5000);
}

#[test]
fn keeps_the_best_time_of_each_level() {
    let app = open();
    assert_eq!(state(&app)["records"]["easy"], json!({ "best_ms": null, "played": 0, "won": 0 }));
    let s = win(&app, 9000);
    assert_eq!((&s["game"]["state"], &s["game"]["best"], &s["game"]["ms"]), (&json!("won"), &json!(true), &json!(9000)));
    call(&app, "new", json!({ "level": "easy" }));
    assert_eq!(win(&app, 12_000)["game"]["best"], false);
    call(&app, "new", json!({ "level": "easy" }));
    known_mines(&app);
    press(&app, "open", 0, 0);
    let s = press(&app, "open", 79, 100);
    assert_eq!(s["game"]["state"], "lost");
    assert_eq!(s["records"]["easy"], json!({ "best_ms": 9000, "played": 3, "won": 2 }));
    assert_eq!(s["records"]["hard"]["played"], 0);
}

#[test]
fn an_unfinished_game_can_be_taken_up_again() {
    let app = open();
    let left = press(&app, "open", 40, 0);
    let s = call(&app, "new", json!({ "level": "hard", "game": left["game"]["id"], "ms": 7000 }));
    assert_eq!((&s["back"], &s["game"]["level"]), (&json!(true), &json!("hard")));
    assert_eq!(call(&app, "new", json!({ "level": "medium" }))["back"], true, "changing the level again loses nothing");
    let s = call(&app, "back", json!({}));
    assert_eq!((&s["game"]["cells"], &s["game"]["ms"], &s["back"]), (&left["game"]["cells"], &json!(7000), &json!(false)));

    call(&app, "new", json!({ "level": "easy", "game": 0, "ms": 600_000 }));
    assert_eq!(call(&app, "back", json!({}))["game"]["ms"], 7000, "the clock of another game is not taken");
    call(&app, "new", json!({ "level": "easy" }));
    assert_eq!(press(&app, "open", 40, 0)["back"], false);
    let now = state(&app)["game"]["id"].clone();
    assert_eq!(call(&app, "back", json!({}))["game"]["id"], now);
    assert_eq!(state(&app)["records"]["easy"]["played"], 0, "a game that was left is not a loss");
}

#[test]
fn a_press_for_another_game_does_nothing() {
    let app = open();
    let old = state(&app)["game"]["id"].clone();
    call(&app, "new", json!({ "level": "easy" }));
    assert_ne!(state(&app)["game"]["id"], old);
    let s = call(&app, "open", json!({ "game": old, "at": 40, "ms": 0 }));
    assert_eq!(s["game"]["state"], "new");
    assert!(app.call("open", &json!({ "game": s["game"]["id"], "at": 81 })).is_err());
}

#[test]
fn a_game_the_assistant_played_in_stays_out_of_the_records() {
    let app = open();
    known_mines(&app);
    let moves = json!([{ "do": "open", "row": 1, "column": 1 }, { "do": "open", "row": 9, "column": 9 }]);
    let got = app.tool("minesweeper_play", &json!({ "moves": moves }), None, false).unwrap();
    assert_eq!(got["result"]["state"], "won");
    let s = state(&app);
    assert_eq!((&s["game"]["helped"], &s["game"]["best"], &s["records"]["easy"]["played"]), (&json!(true), &json!(false), &json!(0)));
}

#[test]
fn the_assistant_hears_what_was_wrong_and_nothing_changes() {
    let app = open();
    let before = state(&app);
    let wrong = |moves: Value| app.tool("minesweeper_play", &json!({ "moves": moves }), None, false).unwrap_err().1;
    assert!(wrong(json!([{ "do": "open", "row": 1, "column": 1 }, { "do": "open", "row": 10, "column": 1 }])).contains("rows 1 to 9"));
    assert!(wrong(json!([{ "do": "dig", "row": 1, "column": 1 }])).contains("Nothing was changed"));
    assert!(wrong(json!([])).contains("1 to 100"));
    assert!(app.tool("minesweeper_back", &json!({}), None, false).is_err());
    assert_eq!(state(&app), before);

    known_mines(&app);
    let got = app
        .tool("minesweeper_play", &json!({ "moves": [{ "do": "open", "row": 9, "column": 1 }, { "do": "open", "row": 1, "column": 1 }] }), None, false)
        .unwrap();
    let said = got["summary"].as_str().unwrap();
    assert!(said.contains("row 9, column 1") && said.contains("last 1 moves"), "{said}");
    assert!(wrong(json!([{ "do": "open", "row": 1, "column": 1 }])).contains("over"));
}

#[test]
fn the_assistant_gets_each_number_with_its_covered_cells() {
    let app = open();
    known_mines(&app);
    let got = app
        .tool("minesweeper_play", &json!({ "moves": [{ "do": "open", "row": 1, "column": 1 }, { "do": "flag", "row": 9, "column": 1 }] }), None, false)
        .unwrap();
    let edges = got["result"]["edges"].as_array().unwrap();
    assert_eq!(edges[0]["at"], json!([7, 7]));
    let corner = edges.iter().find(|e| e["at"] == json!([8, 1])).unwrap();
    assert_eq!(corner, &json!({ "at": [8, 1], "number": 2, "flags": 1, "covered": [[9, 2]] }));
}

#[test]
fn a_loss_by_a_wrong_flag_tells_which_number_was_pressed() {
    let app = open();
    call(&app, "state", json!({}));
    app.write(|c| {
        // Row 1: 1 mine at column 1. The person flags column 3 instead and presses the number between them.
        let marks: String = (0..81).map(|i| if i == 1 { 'o' } else { '.' }).collect();
        let mines: String = (0..81).map(|i| if i == 0 || i > 71 { '1' } else { '0' }).collect();
        c.execute("UPDATE games SET mines = ?1, marks = ?2, state = 'playing'", [mines, marks])?;
        Ok(Value::Null)
    })
    .unwrap();
    press(&app, "flag", 2, 0);
    assert_eq!(state(&app)["game"]["lost_by"], Value::Null);
    let lost = press(&app, "around", 1, 0);
    assert_eq!(lost["game"]["state"], "lost");
    assert_eq!(lost["game"]["lost_by"], 1);
    assert_eq!(&lost["game"]["cells"].as_str().unwrap()[..3], "X1W");
    assert_eq!(state(&app)["game"]["lost_by"], 1, "it is still known when the window is opened again");
}

#[test]
fn the_skin_is_kept_and_leaves_the_game_alone() {
    let app = open();
    let before = press(&app, "open", 40, 0);
    assert_eq!(before["skin"], "sea");
    let after = call(&app, "skin", json!({ "skin": "jelly" }));
    assert_eq!(after["skin"], "jelly");
    assert_eq!(after["game"], before["game"]);
    assert!(after["rev"].as_i64() > before["rev"].as_i64(), "another open screen sees it");
    app.call("skin", &json!({ "skin": "mud" })).unwrap_err();
    assert_eq!(state(&app)["skin"], "jelly");
    app.tool("minesweeper_skin", &json!({ "skin": "classic" }), None, false).unwrap();
    assert_eq!(state(&app)["skin"], "classic");
}

#[test]
fn every_part_of_the_screen_is_declared() {
    let app = open();
    assert_eq!(app.problems(), Vec::<String>::new());
    assert_eq!(app.contract()["asks"], json!([]));
}
