//! A made-up ship with seven people and forty days behind them. Two of them break the rules today.
use crate::app::App;
use crate::calc::Spans;
use crate::db::{self, count};
use crate::rpc::{Out, Rpc};
use crate::store;
use crate::time::{self, Day};
use rusqlite::Connection;
use serde_json::json;

struct Person {
    rank: &'static str,
    dept: &'static str,
    watch: bool,
    plan: &'static [(i32, i32)],
    /// How many days ago, and the work of that day.
    written: &'static [(i32, &'static [(i32, i32)])],
    note: &'static str,
}

/// In the order of the names in `sample.names`. Hours in cells.
const CREW: [Person; 7] = [
    Person { rank: "second_officer", dept: "deck", watch: true, plan: &[(0, 16), (48, 64)], written: &[], note: "" },
    Person { rank: "chief_officer", dept: "deck", watch: true, plan: &[(16, 32), (64, 80)], written: &[(2, &[(16, 32), (36, 48), (64, 80), (84, 96)])], note: "arrival" },
    Person { rank: "third_officer", dept: "deck", watch: true, plan: &[(32, 48), (80, 96)], written: &[], note: "" },
    Person { rank: "chief_engineer", dept: "engine", watch: false, plan: &[(32, 48), (52, 68)], written: &[(4, &[(32, 48), (52, 96)])], note: "repair" },
    Person { rank: "able_seaman", dept: "deck", watch: false, plan: &[(24, 48), (52, 76)], written: &[(1, &[(24, 48), (52, 76), (80, 92)])], note: "stores" },
    Person { rank: "ordinary_seaman", dept: "deck", watch: false, plan: &[(32, 48), (52, 68)], written: &[(1, &[(48, 96)]), (0, &[(0, 24)])], note: "cleaning" },
    Person { rank: "chief_cook", dept: "catering", watch: false, plan: &[(22, 34), (40, 54), (64, 76)], written: &[], note: "" },
];
const DAYS: Day = 40;

fn there(c: &Connection) -> Out<bool> {
    Ok(count(c, "SELECT COUNT(*) FROM crew WHERE sample = 1", [])? > 0)
}

pub fn load(app: &App, c: &Connection) -> Rpc {
    if there(c)? {
        return Ok(json!({ "added": false }));
    }
    let (env, now) = (app.env(), time::now());
    let t = |key: &str| env.texts.t(&env.lang, &format!("sample.{key}"), &[]);
    let names = t("names");
    let mut names = names.split('|');
    let start = time::text(now.day - DAYS);
    for p in CREW {
        let ends = p.written.iter().filter_map(|(ago, spans)| Some(time::ms(now.day - ago, spans.last()?.1 * 15)));
        let touched = ends.max().map(|at| at.min(now.ms));
        c.execute("INSERT INTO crew (name, dept, sample, touched_at) VALUES (?1, ?2, 1, ?3)", (names.next().unwrap_or(p.rank).trim(), p.dept, touched))?;
        let crew = c.last_insert_rowid();
        c.execute("INSERT INTO assignments (crew_id, rank, start_date, watch) VALUES (?1, ?2, ?3, ?4)", (crew, format!("#{}", p.rank), &start, p.watch))?;
        let week: Vec<Spans> = vec![p.plan.to_vec(); 7];
        c.execute("INSERT INTO schedules (assignment_id, from_date, week) VALUES (?1, ?2, ?3)", (c.last_insert_rowid(), &start, json!(week).to_string()))?;
        for (ago, spans) in p.written {
            let date = time::text(now.day - ago);
            c.execute("INSERT INTO days (crew_id, date, spans, edited_at) VALUES (?1, ?2, ?3, ?4)", (crew, &date, json!(spans).to_string(), touched))?;
            c.execute("INSERT INTO notes (crew_id, date, text) VALUES (?1, ?2, ?3)", (crew, &date, t(&format!("note_{}", p.note))))?;
            if p.note == "repair" {
                c.execute("INSERT INTO causes (crew_id, date, activity, action) VALUES (?1, ?2, 'repair', 'comp_rest')", (crew, date))?;
            }
        }
    }
    let mut ship = store::ship(c)?;
    if ship["name"] == "" {
        ship["name"] = json!(t("ship"));
        db::put_setting(c, "sample_ship", &ship["name"])?;
        put_ship(c, ship)?;
    }
    db::bump(c)?;
    Ok(json!({ "added": true }))
}

fn put_ship(c: &Connection, mut ship: serde_json::Value) -> Out<()> {
    ship["rev"] = json!(ship["rev"].as_i64().unwrap_or(0) + 1);
    Ok(db::put_setting(c, "ship", &ship)?)
}

/// The made-up name goes with the last made-up person, unless somebody changed it.
pub fn forget_ship(c: &Connection) -> Out<()> {
    let given = db::setting(c, "sample_ship")?;
    if given.is_null() || there(c)? {
        return Ok(());
    }
    c.execute("DELETE FROM settings WHERE key = 'sample_ship'", [])?;
    let mut ship = store::ship(c)?;
    if ship["name"] == given {
        ship["name"] = json!("");
        put_ship(c, ship)?;
    }
    Ok(())
}

pub fn clear(c: &Connection) -> Rpc {
    let n = c.execute("DELETE FROM crew WHERE sample = 1", [])?;
    forget_ship(c)?;
    db::bump(c)?;
    Ok(json!({ "n": n }))
}
