//! A made-up project in the middle of its work, to look around. Its days follow today.
use crate::board::{Check, Task};
use crate::ctx::Ctx;
use crate::edit::{self, Acts};
use crate::rpc::{Out, user};
use crate::{db, job};
use rusqlite::Connection;
use serde_json::json;

/// Label, person (from 1, 0 is nobody), stage, first and last working day from today, earlier tasks, and the day it was done.
type Row = (usize, usize, usize, Option<(i64, i64)>, &'static [usize], Option<i64>);

const ROWS: [Row; 16] = [
    (0, 1, 3, Some((-14, -12)), &[], Some(-12)),
    (1, 3, 3, Some((-11, -9)), &[1], Some(-9)),
    (2, 2, 3, Some((-14, -12)), &[], Some(-12)),
    (3, 4, 3, Some((-11, -8)), &[1], Some(-7)),
    (1, 3, 3, Some((-8, -5)), &[2], Some(-5)),
    (2, 2, 1, Some((-4, -2)), &[3, 5], None),
    (2, 2, 0, Some((-1, 3)), &[6], None),
    (3, 1, 2, Some((-4, 0)), &[4], None),
    (3, 4, 0, Some((1, 3)), &[6, 8], None),
    (2, 1, 0, Some((4, 6)), &[7, 9], None),
    (2, 2, 0, Some((7, 9)), &[10], None),
    (4, 4, 0, Some((1, 4)), &[4], None),
    (0, 1, 1, Some((-2, 2)), &[1], None),
    (5, 0, 0, Some((5, 8)), &[13], None),
    (0, 1, 0, Some((10, 10)), &[11, 12, 13], None),
    (4, 0, 0, None, &[], None),
];
/// Tasks with a checklist, and how many of it are done.
const CHECKED: [(usize, usize); 3] = [(6, 3), (7, 0), (8, 11)];
const BLOCKED: usize = 13;

pub fn find(c: &Connection) -> Out<Option<i64>> {
    Ok(db::one(c, "SELECT id FROM projects WHERE sample = 1", [], |r| r.get(0))?)
}

/// Tasks of the sample the person added or changed.
pub fn touched(c: &Connection) -> Out<i64> {
    Ok(db::count(c, "SELECT count(*) FROM tasks t JOIN projects p ON p.id = t.project WHERE p.sample = 1 AND t.touched = 1", [])?)
}

pub fn load(c: &Connection, ctx: &Ctx) -> Out<i64> {
    if find(c)?.is_some() {
        return Err(user("error.sample_there"));
    }
    let cal = &ctx.cal;
    let at = |n: i64| cal.off.step(cal.base(), n);
    let (names, roles) = (ctx.list("sample.people"), ctx.list("sample.roles"));
    let people: Vec<_> = names.iter().zip(&roles).map(|(name, role)| json!({ "name": name, "role": role })).collect();
    let say = |key: &str| ctx.say(&format!("sample.{key}"), &[]);
    let mut b = edit::new_project(c, ctx, &json!({ "name": say("name"), "goal": say("goal"), "start": crate::day::write(at(-14)), "due": crate::day::write(at(10)), "people": people }))?;
    b.sample = true;
    for name in ctx.list("sample.labels") {
        edit::add_label(&mut b, &json!({ "name": name }), &mut Acts::default())?;
    }
    let ids: Vec<i64> = ROWS.iter().map(|_| b.fresh()).collect();
    for (i, (label, person, stage, days, before, done)) in ROWS.iter().enumerate() {
        let no = i + 1;
        let checks = CHECKED.iter().find(|(n, _)| *n == no).map(|(_, done)| {
            let texts = ctx.list(&format!("sample.checks{no}"));
            texts.into_iter().enumerate().map(|(k, text)| Check { id: b.fresh(), text, done: k < *done }).collect()
        });
        b.tasks.push(Task {
            id: ids[i],
            stage: Some(b.stages[*stage].id),
            title: say(&format!("t{no}")),
            start: days.map(|d| at(d.0)),
            due: days.map(|d| at(d.1)),
            person: person.checked_sub(1).and_then(|p| b.people.get(p)).map(|p| p.id),
            label: b.labels.get(*label).map(|l| l.id),
            blocked: if no == BLOCKED { say("blocked") } else { String::new() },
            done_on: done.map(at),
            before: before.iter().map(|n| ids[n - 1]).collect(),
            checks: checks.unwrap_or_default(),
            ..Task::default()
        });
    }
    edit::finish_new(c, &b)?;
    Ok(b.id)
}

pub fn clear(c: &Connection) -> Out<()> {
    match find(c)? {
        Some(id) => delete_project(c, id),
        None => Err(user("error.gone")),
    }
}

pub fn delete_project(c: &Connection, id: i64) -> Out<()> {
    if c.execute("DELETE FROM projects WHERE id = ?1", [id])? == 0 {
        return Err(user("error.gone"));
    }
    if job::get(c)?["project"] == id {
        job::clear(c)?;
    }
    Ok(db::bump(c)?)
}
