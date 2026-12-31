//! What is worked out from other data: worth, the last and the next activity, and how long a deal has not moved.
use super::acts::{Line, counts_as_past};
use super::rows::Row;
use super::stages::{Stage, stages};
use super::text::first_line;
use super::{list_of, tasks};
use crate::cx::{self, Cx, day_of, midnight};
use plugin_kit::db;
use plugin_kit::rpc::Out;
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

pub const DAY: i64 = 86_400_000;
/// Fewer won deals than this say nothing about how long a stage takes.
const ENOUGH: i64 = 3;

#[derive(Debug, Clone, Default)]
pub struct Calc {
    pub last_activity: Option<i64>,
    pub last_contact: Option<i64>,
    pub next_at: Option<i64>,
    pub next_id: Option<i64>,
    pub next: Value,
    pub quiet_days: i64,
    pub activities_n: i64,
    pub contacts_n: i64,
    pub people_n: i64,
    pub deals_n: i64,
    pub prob: Option<i64>,
    pub weighted: Option<i64>,
    pub stage_days: Option<i64>,
    pub stuck: bool,
    pub close_late: bool,
    pub late_tasks: i64,
}

impl Calc {
    pub fn json(&self) -> Value {
        json!({
            "last_activity": self.last_activity, "last_contact": self.last_contact, "next": self.next, "quiet_days": self.quiet_days,
            "activities_n": self.activities_n, "contacts_n": self.contacts_n, "people_n": self.people_n, "deals_n": self.deals_n,
            "prob": self.prob, "weighted": self.weighted, "stage_days": self.stage_days, "stuck": self.stuck,
            "close_late": self.close_late, "late_tasks": self.late_tasks,
        })
    }
}

/// Rounded to the smallest unit, a half up.
pub fn weighted(amount: i64, prob: i64) -> i64 {
    ((i128::from(amount) * i128::from(prob) + 50) / 100) as i64
}

pub fn worth(r: &mut Row, stages: &[Stage]) {
    let Some(stage) = r.stage(stages) else { return };
    let prob = stage.chance(r.int("prob"));
    r.calc.prob = Some(prob);
    r.calc.weighted = r.int("amount").map(|a| weighted(a, prob));
}

pub fn fill(cx: &Cx, c: &Connection, rows: &mut [Row]) -> Out<()> {
    let ids = list_of(&rows.iter().map(|r| r.id).collect::<Vec<_>>());
    let place: HashMap<i64, usize> = rows.iter().enumerate().map(|(i, r)| (r.id, i)).collect();
    let sql =
        "SELECT l.record, a.id, a.type, a.at, a.outcome, a.done_at, a.due, a.due_time FROM activity_links l JOIN activities a ON a.id = l.activity
        WHERE a.deleted_at IS NULL AND a.type <> 'auto' AND l.record IN (SELECT value FROM json_each(?1))";
    let today = midnight(cx.today());
    let lines = db::all(c, sql, [&ids], |r| Ok((r.get::<_, i64>(0)?, Line::read(r, 1)?)))?;
    for (id, line) in &lines {
        count(&mut rows[place[id]].calc, line, cx.now, today);
    }
    let day = cx.today();
    for r in rows.iter_mut() {
        r.calc.quiet_days = (day - day_of(r.calc.last_activity.unwrap_or(r.created_at))).num_days().max(0);
    }
    name_next(c, rows)?;
    if rows.iter().any(|r| r.kind == "deal") {
        stays(cx, c, rows, &ids)?;
    }
    Ok(())
}

fn count(calc: &mut Calc, line: &Line, now: i64, today: i64) {
    calc.activities_n += 1;
    if let Some(at) = counts_as_past(line, now) {
        calc.last_activity = calc.last_activity.max(Some(at));
        if ["call", "meeting", "message"].contains(&line.kind.as_str()) {
            calc.last_contact = calc.last_contact.max(Some(at));
            calc.contacts_n += 1;
        }
    }
    let coming = match line.kind.as_str() {
        "task" if line.done_at.is_none() => {
            let late = line.due.as_deref().is_some_and(|d| tasks::is_late(d, line.due_time.as_deref(), now));
            calc.late_tasks += i64::from(late);
            line.due_at().filter(|_| !late)
        }
        "meeting" if line.at > now && !line.is_off() => Some(line.at),
        _ => None,
    };
    // A task of today without a time is as near as it gets, though its midnight has passed.
    if let Some(at) = coming.filter(|at| *at >= today && calc.next_at.is_none_or(|n| *at < n)) {
        (calc.next_at, calc.next_id) = (Some(at), Some(line.id));
    }
}

fn name_next(c: &Connection, rows: &mut [Row]) -> Out<()> {
    let ids = list_of(&rows.iter().filter_map(|r| r.calc.next_id).collect::<Vec<_>>());
    let sql = "SELECT id, type, title, subtype, body, at, due, due_time FROM activities WHERE id IN (SELECT value FROM json_each(?1))";
    let named: HashMap<i64, Value> = db::all(c, sql, [&ids], |r| {
        let (id, kind, at) = (r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(5)?);
        let text = |i: usize| r.get::<_, Option<String>>(i);
        let title = text(2)?.or(text(3)?).unwrap_or(first_line(&r.get::<_, String>(4)?, 80));
        let when = cx::local(at);
        let (at, date, time) = match kind.as_str() {
            "task" => (None, text(6)?, text(7)?),
            _ => (Some(at), Some(cx::iso(when.date_naive())), Some(when.format("%H:%M").to_string())),
        };
        Ok((id, json!({ "id": id, "type": kind, "title": title, "at": at, "date": date, "time": time })))
    })?
    .into_iter()
    .collect();
    for r in rows.iter_mut() {
        r.calc.next = r.calc.next_id.and_then(|id| named.get(&id).cloned()).unwrap_or_default();
    }
    Ok(())
}

/// Days and lateness of deals by the stage they are in now.
fn stays(cx: &Cx, c: &Connection, rows: &mut [Row], ids: &str) -> Out<()> {
    let sql = "SELECT deal, max(in_at) FROM stage_log WHERE out_at IS NULL AND deal IN (SELECT value FROM json_each(?1)) GROUP BY deal";
    let since: HashMap<i64, i64> = db::all(c, sql, [ids], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
    let (stages, usual) = (stages(c)?, Usual::read(c)?);
    let today = cx::iso(cx.today());
    for r in rows.iter_mut().filter(|r| r.kind == "deal") {
        let stay = (cx.now - since.get(&r.id).copied().unwrap_or(r.created_at)).max(0);
        r.calc.stage_days = Some(stay / DAY);
        if let Some(stage) = r.stage(&stages).filter(|s| s.is_open()) {
            r.calc.stuck = usual.is_long(r.sample, r.text("owner"), stage.id, stay);
            r.calc.close_late = r.text("close").is_some_and(|d| d < today.as_str());
        }
    }
    Ok(())
}

/// How long won deals stayed in each stage: how many of them and their time together. The sample is measured by itself.
#[derive(Default)]
struct Usual {
    by_owner: HashMap<(bool, Option<String>, i64), (i64, i64)>,
    by_all: HashMap<(bool, i64), (i64, i64)>,
}

impl Usual {
    fn read(c: &Connection) -> Out<Self> {
        let sql = "SELECT r.sample, r.owner, l.stage, sum(l.out_at - l.in_at) FROM stage_log l JOIN records r ON r.id = l.deal JOIN stages s ON s.id = r.stage
            WHERE s.kind = 'won' AND r.deleted_at IS NULL AND l.out_at IS NOT NULL GROUP BY r.id, l.stage";
        let mut out = Usual::default();
        for (sample, owner, stage, time) in db::all(c, sql, [], |r| Ok((r.get::<_, bool>(0)?, r.get(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?)))?
        {
            for sum in [out.by_owner.entry((sample, owner, stage)).or_default(), out.by_all.entry((sample, stage)).or_default()] {
                *sum = (sum.0 + 1, sum.1 + time);
            }
        }
        Ok(out)
    }

    /// Over a day and over the usual time and a fifth.
    fn is_long(&self, sample: bool, owner: Option<&str>, stage: i64, stay: i64) -> bool {
        let enough = |s: &&(i64, i64)| s.0 >= ENOUGH;
        let own = self.by_owner.get(&(sample, owner.map(String::from), stage)).filter(enough);
        let Some((n, time)) = own.or(self.by_all.get(&(sample, stage)).filter(enough)) else { return false };
        stay > DAY && i128::from(stay) * i128::from(*n) * 10 > i128::from(*time) * 12
    }
}
