//! Every movement of money, in the order it was saved. What a goal holds is never stored: it is the sum of these rows.
use crate::cal::Month;
use crate::db;
use crate::rpc::{Out, user};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    /// Outside of the plan: money that came in or was spent.
    Out,
    Pool,
    Goal(i64),
}

impl Place {
    pub fn read(v: &Value) -> Option<Self> {
        if v == "pool" { Some(Place::Pool) } else { v.as_i64().map(Place::Goal) }
    }

    fn at(self) -> (&'static str, Option<i64>) {
        match self {
            Place::Out => ("out", None),
            Place::Pool => ("pool", None),
            Place::Goal(id) => ("goal", Some(id)),
        }
    }

    fn of(at: &str, goal: Option<i64>) -> Self {
        match (at, goal) {
            ("goal", Some(id)) => Place::Goal(id),
            ("pool", _) => Place::Pool,
            _ => Place::Out,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Move {
    pub seq: i64,
    pub batch: String,
    pub day: String,
    pub kind: String,
    pub from: Place,
    pub to: Place,
    pub from_name: String,
    pub to_name: String,
    pub amount: i64,
    pub memo: String,
    pub sample: bool,
}

pub fn moves(c: &Connection) -> Out<Vec<Move>> {
    Ok(db::all(c, "SELECT seq, batch, day, kind, src, src_goal, src_name, dst, dst_goal, dst_name, amount, memo, sample FROM moves ORDER BY seq", [], |r| {
        Ok(Move {
            seq: r.get(0)?,
            batch: r.get(1)?,
            day: r.get(2)?,
            kind: r.get(3)?,
            from: Place::of(&r.get::<_, String>(4)?, r.get(5)?),
            from_name: r.get(6)?,
            to: Place::of(&r.get::<_, String>(7)?, r.get(8)?),
            to_name: r.get(9)?,
            amount: r.get(10)?,
            memo: r.get(11)?,
            sample: r.get(12)?,
        })
    })?)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct OfGoal {
    pub start: i64,
    pub held: i64,
    pub put: i64,
}

#[derive(Default)]
pub struct Sums {
    pub pool: i64,
    pub goals: HashMap<i64, OfGoal>,
}

pub fn sums(c: &Connection, now: Month) -> Out<Sums> {
    let mut out = Sums::default();
    let month = now.to_string();
    for m in moves(c)? {
        let counts = m.day.starts_with(&month) && (m.kind == "assign" || m.kind == "move");
        for (place, by) in [(m.from, -m.amount), (m.to, m.amount)] {
            match place {
                Place::Out => {}
                Place::Pool => out.pool += by,
                Place::Goal(id) => {
                    let g = out.goals.entry(id).or_default();
                    g.held += by;
                    g.put += if counts { by } else { 0 };
                    g.start += if m.kind == "start" { by } else { 0 };
                }
            }
        }
    }
    Ok(out)
}

/// The least each place ever held.
pub fn lows(c: &Connection) -> Out<HashMap<Place, i64>> {
    let (mut held, mut low): (HashMap<Place, i64>, HashMap<Place, i64>) = Default::default();
    for m in moves(c)? {
        for (place, by) in [(m.to, m.amount), (m.from, -m.amount)] {
            if place != Place::Out {
                let h = held.entry(place).or_default();
                *h += by;
                let l = low.entry(place).or_default();
                *l = (*l).min(*h);
            }
        }
    }
    Ok(low)
}

/// Whether a change left some place below zero at any time, where it was not before. Clearing the sample may leave such a time
/// in the past, and that must not block everything after it.
pub fn sank(before: &HashMap<Place, i64>, after: &HashMap<Place, i64>) -> bool {
    after.iter().any(|(place, low)| *low < before.get(place).copied().unwrap_or(0).min(0))
}

pub struct New<'a> {
    pub batch: &'a str,
    pub day: &'a str,
    pub kind: &'a str,
    pub from: Place,
    pub to: Place,
    pub amount: i64,
    pub memo: &'a str,
    pub sample: bool,
}

pub fn put(c: &Connection, m: &New) -> Out<()> {
    let name = |p: Place| -> Out<String> {
        Ok(match p {
            Place::Goal(id) => db::one(c, "SELECT name FROM goals WHERE id = ?1", [id], |r| r.get(0))?.unwrap_or_default(),
            _ => String::new(),
        })
    };
    let ((src, src_goal), (dst, dst_goal)) = (m.from.at(), m.to.at());
    c.execute(
        "INSERT INTO moves (batch, day, kind, src, src_goal, src_name, dst, dst_goal, dst_name, amount, memo, sample) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![m.batch, m.day, m.kind, src, src_goal, name(m.from)?, dst, dst_goal, name(m.to)?, m.amount, m.memo, m.sample],
    )?;
    Ok(())
}

/// Saves in which money moved. A goal that starts with nothing has a row of 0, which nobody needs to see.
pub fn count(c: &Connection) -> Out<i64> {
    Ok(db::count(c, "SELECT count(DISTINCT batch) FROM moves WHERE amount > 0", [])?)
}

pub fn any(c: &Connection) -> Out<bool> {
    Ok(db::count(c, "SELECT count(*) FROM moves", [])? > 0)
}

/// Every sample goal has a sample `start` row, which stays when the goal is removed.
const OF_SAMPLE: &str = "sample OR src_goal IN (SELECT dst_goal FROM moves WHERE sample AND kind = 'start') OR dst_goal IN (SELECT dst_goal FROM moves WHERE sample AND kind = 'start')";

/// Rows that go when the sample is cleared.
pub fn sample_rows(c: &Connection) -> Out<i64> {
    Ok(db::count(c, &format!("SELECT count(*) FROM moves WHERE amount > 0 AND ({OF_SAMPLE})"), [])?)
}

pub fn drop_sample_rows(c: &Connection) -> Out<()> {
    c.execute(&format!("DELETE FROM moves WHERE {OF_SAMPLE}"), [])?;
    Ok(())
}

pub struct Group {
    pub batch: String,
    pub day: String,
    pub moves: Vec<Move>,
    /// It can be taken out by itself.
    pub cancel: bool,
    pub sum: i64,
}

#[derive(Default)]
pub struct Asked {
    pub goal: Option<i64>,
    /// `YYYY-MM-DD`, both included.
    pub from: Option<String>,
    pub to: Option<String>,
}

/// The newest first, with the names goals have now.
pub fn groups(c: &Connection, asked: &Asked) -> Out<Vec<Group>> {
    let names: HashMap<i64, (String, bool)> = db::all(c, "SELECT id, name, ended_on IS NULL FROM goals", [], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?.into_iter().collect();
    let mut out: Vec<Group> = vec![];
    let mut at: HashMap<String, usize> = HashMap::new();
    let open = |p: Place| !matches!(p, Place::Goal(id) if !names.get(&id).is_some_and(|n| n.1));
    for mut m in moves(c)? {
        let named = |p: Place, was: &str| if let Place::Goal(id) = p { names.get(&id).map_or(was.to_string(), |n| n.0.clone()) } else { String::new() };
        (m.from_name, m.to_name) = (named(m.from, &m.from_name), named(m.to, &m.to_name));
        let n = *at.entry(m.batch.clone()).or_insert_with(|| {
            out.push(Group { batch: m.batch.clone(), day: m.day.clone(), moves: vec![], cancel: true, sum: 0 });
            out.len() - 1
        });
        out[n].cancel &= m.kind != "start" && open(m.from) && open(m.to);
        out[n].moves.push(m);
    }
    let touches = |m: &Move| asked.goal.is_none_or(|id| m.from == Place::Goal(id) || m.to == Place::Goal(id));
    for g in &mut out {
        g.moves.retain(|m| m.amount > 0 && touches(m));
        let came: i64 = g.moves.iter().filter(|m| m.kind == "in").map(|m| m.amount).sum();
        g.sum = came.max(g.moves.iter().filter(|m| m.kind != "in").map(|m| m.amount).sum());
    }
    out.retain(|g| !g.moves.is_empty() && asked.from.as_ref().is_none_or(|d| g.day >= *d) && asked.to.as_ref().is_none_or(|d| g.day <= *d));
    out.sort_by_key(|g| std::cmp::Reverse(g.moves.last().map(|m| m.seq)));
    Ok(out)
}

fn end_json(p: Place, name: &str) -> Value {
    json!({ "at": p.at().0, "name": name })
}

pub fn groups_json(groups: &[Group], limit: usize) -> Value {
    let one = |m: &Move| json!({ "kind": m.kind, "from": end_json(m.from, &m.from_name), "to": end_json(m.to, &m.to_name), "amount": m.amount, "memo": m.memo });
    let rows: Vec<Value> = groups
        .iter()
        .take(limit)
        .map(|g| json!({ "batch": g.batch, "day": g.day, "sum": g.sum, "cancel": g.cancel, "moves": g.moves.iter().map(one).collect::<Vec<_>>() }))
        .collect();
    json!({ "total": groups.len(), "groups": rows })
}

/// Why a save cannot be taken out, or the save.
pub fn cancelable(c: &Connection, batch: &str) -> Out<Group> {
    let g = groups(c, &Asked::default())?.into_iter().find(|g| g.batch == batch).ok_or_else(|| user("error.record_gone"))?;
    if g.moves.iter().any(|m| m.kind == "start") {
        return Err(user("error.record_start"));
    }
    if g.cancel { Ok(g) } else { Err(user("error.record_ended")) }
}

pub fn cancel(c: &Connection, batch: &str) -> Out<()> {
    cancelable(c, batch)?;
    let before = lows(c)?;
    c.execute("DELETE FROM moves WHERE batch = ?1", [batch])?;
    if sank(&before, &lows(c)?) { Err(user("error.record_used")) } else { Ok(()) }
}
