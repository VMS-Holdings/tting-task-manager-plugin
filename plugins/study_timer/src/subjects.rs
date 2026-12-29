//! Subjects: a name, a color, and how much a week they should get.
use crate::clock::{self, Ctx, MINUTE};
use crate::db;
use crate::rpc::{Out, Rpc, clip, line, user, wrong};
use rusqlite::{Connection, Row, params};
use serde_json::{Value, json};

pub const NAME_MAX: usize = 40;
const COLORS: i64 = 8;
const GOAL_MAX: i64 = 6000;
/// Days without study after which a subject without a goal is suggested.
const RESTED: i64 = 3;
const SUGGESTED: usize = 3;

#[derive(Debug, Clone, Hash)]
pub struct Subject {
    pub id: i64,
    pub name: String,
    pub color: i64,
    pub goal_min: Option<i64>,
    pub archived: bool,
    pub sample: bool,
    /// Time of the last 7 days, and entries of all days, without what is running.
    pub last7: i64,
    pub entries: i64,
    pub last_start: Option<i64>,
    pub running: bool,
}

impl Subject {
    fn of(r: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Subject {
            id: r.get(0)?,
            name: r.get(1)?,
            color: r.get(2)?,
            goal_min: r.get(3)?,
            archived: r.get(4)?,
            sample: r.get(5)?,
            last7: r.get(6)?,
            entries: r.get(7)?,
            last_start: r.get(8)?,
            running: r.get(9)?,
        })
    }

    pub fn json(&self) -> Value {
        json!({ "id": self.id, "name": self.name, "color": self.color, "goal_min": self.goal_min, "archived": self.archived, "sample": self.sample,
            "last7": self.last7, "entries": self.entries, "running": self.running })
    }
}

/// Two names are the same when they differ only in spaces and case.
pub fn same(name: &str) -> String {
    name.split_whitespace().collect::<String>().to_lowercase()
}

/// The most recently studied first, archived ones included.
pub fn list(c: &Connection, ctx: &Ctx) -> Out<Vec<Subject>> {
    let week = clock::at(clock::shift(ctx.today(), -6), 0);
    Ok(db::all(
        c,
        "SELECT s.id, s.name, s.color, s.goal_min, s.archived, s.sample, COALESCE(SUM(CASE WHEN e.start_at >= ?1 THEN e.end_at - e.start_at END), 0),
            COUNT(e.end_at), MAX(e.start_at) AS last, COUNT(e.id) > COUNT(e.end_at)
         FROM subjects s LEFT JOIN entries e ON e.subject_id = s.id GROUP BY s.id ORDER BY last DESC NULLS LAST, s.id",
        [week],
        Subject::of,
    )?)
}

pub fn get(c: &Connection, ctx: &Ctx, id: i64) -> Out<Subject> {
    list(c, ctx)?.into_iter().find(|s| s.id == id).ok_or_else(|| user("error.gone"))
}

/// A subject id that an entry can take: none, or one that is there.
pub fn known(c: &Connection, id: &Value) -> Out<Option<i64>> {
    match id.as_i64() {
        None => Ok(None),
        Some(id) if db::count(c, "SELECT count(*) FROM subjects WHERE id = ?1", [id])? == 1 => Ok(Some(id)),
        _ => Err(user("error.gone")),
    }
}

/// The least used color, the first of them.
fn free_color(c: &Connection) -> Out<i64> {
    let used: Vec<i64> = db::all(c, "SELECT color FROM subjects", [], |r| r.get(0))?;
    Ok((0..COLORS).min_by_key(|n| used.iter().filter(|u| *u == n).count()).unwrap_or(0))
}

pub fn add(c: &Connection, name: &str, color: Option<i64>, goal_min: Option<i64>, sample: bool, batch: &str) -> Out<i64> {
    let name = clip(name, NAME_MAX);
    let color = color.map_or_else(|| free_color(c), Ok)?;
    c.execute(
        "INSERT INTO subjects (name, same, color, goal_min, sample, batch) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![name, same(&name), color, goal_min, sample, batch],
    )?;
    Ok(c.last_insert_rowid())
}

/// Adds a subject, or changes the given fields of one.
pub fn save(c: &Connection, ctx: &Ctx, args: &Value) -> Rpc {
    let was = args["id"].as_i64().map(|id| get(c, ctx, id)).transpose()?;
    let name = match (&was, args["name"].as_str()) {
        (Some(was), None) => was.name.clone(),
        (_, name) => line(name.unwrap_or_default()),
    };
    let goal = match (&was, args.get("goal_min")) {
        (Some(was), None) => was.goal_min,
        (_, goal) => goal.and_then(Value::as_i64),
    };
    let goal_given = args.get("goal_min").is_some_and(|g| !g.is_null());
    let color = args["color"].as_i64().filter(|n| (0..COLORS).contains(n));
    let mut bad = vec![];
    if name.is_empty() {
        bad.push(("name", "bad.name"));
    } else if name.chars().count() > NAME_MAX {
        bad.push(("name", "bad.name_long"));
    }
    if goal_given && !goal.is_some_and(|g| (1..=GOAL_MAX).contains(&g)) {
        bad.push(("goal", "bad.goal"));
    }
    if !bad.is_empty() {
        return Ok(wrong(&bad));
    }
    let other = list(c, ctx)?.into_iter().find(|s| same(&s.name) == same(&name) && Some(s.id) != was.as_ref().map(|w| w.id));
    let id = match (was, other) {
        (None, Some(o)) if o.archived => return Ok(json!({ "archived": { "id": o.id, "name": o.name } })),
        (_, Some(_)) => return Ok(wrong(&[("name", "bad.name_taken")])),
        (None, None) => add(c, &name, color, goal, false, "")?,
        (Some(was), None) => {
            c.execute(
                "UPDATE subjects SET name = ?2, same = ?3, color = ?4, goal_min = ?5 WHERE id = ?1",
                params![was.id, name, same(&name), color.unwrap_or(was.color), goal],
            )?;
            was.id
        }
    };
    db::bump(c)?;
    Ok(json!({ "subject": get(c, ctx, id)?.json() }))
}

pub fn archive(c: &Connection, ctx: &Ctx, id: i64, on: bool) -> Rpc {
    c.execute("UPDATE subjects SET archived = ?2 WHERE id = ?1", params![id, on])?;
    db::bump(c)?;
    Ok(json!({ "subject": get(c, ctx, id)?.json() }))
}

/// Without `with_entries` the entries stay, with no subject. What is running goes the same way as the entries.
pub fn delete(c: &Connection, ctx: &Ctx, id: i64, with_entries: bool) -> Rpc {
    let was = get(c, ctx, id)?;
    c.execute(if with_entries { "DELETE FROM entries WHERE subject_id = ?1" } else { "UPDATE entries SET subject_id = NULL WHERE subject_id = ?1" }, [id])?;
    c.execute("DELETE FROM subjects WHERE id = ?1", [id])?;
    db::bump(c)?;
    Ok(json!({ "entries": was.entries }))
}

/// A subject to go on with.
#[derive(Debug, Clone)]
pub struct Next {
    pub subject: Subject,
    pub what: String,
    pub minutes: i64,
    pub why: String,
    /// Seconds missing from the weekly goal; 0 without a goal.
    pub short: i64,
    /// Days since it was studied; 0 with a goal.
    rested: i64,
}

impl Next {
    pub fn json(&self) -> Value {
        json!({ "subject_id": self.subject.id, "name": self.subject.name, "color": self.subject.color, "what": self.what, "minutes": self.minutes, "why": self.why })
    }
}

/// What to study next by the last 7 days: the furthest from its goal first, then what has rested longest.
pub fn next(c: &Connection, ctx: &Ctx) -> Out<Vec<Next>> {
    let what = ctx.t("next.what", &[]);
    let mut found = vec![];
    for s in list(c, ctx)?.into_iter().filter(|s| !s.archived) {
        if let Some(goal) = s.goal_min {
            let short = goal * MINUTE - s.last7;
            if short > 0 {
                let minutes = ((short + 299) / 300 * 5).clamp(15, 60);
                let why = ctx.t("next.goal_left", &[("time", ctx.dur(short))]);
                found.push(Next { subject: s, what: what.clone(), minutes, why, short, rested: 0 });
            }
        } else if let Some(last) = s.last_start {
            let rested = (ctx.today() - clock::day_of(last)).num_days();
            if rested > RESTED {
                let why = ctx.t("next.rested", &[("n", rested.to_string())]);
                found.push(Next { subject: s, what: what.clone(), minutes: 30, why, short: 0, rested });
            }
        }
    }
    found.sort_by(|x, y| (y.short, y.rested).cmp(&(x.short, x.rested)).then(x.subject.name.cmp(&y.subject.name)));
    found.truncate(SUGGESTED);
    Ok(found)
}
