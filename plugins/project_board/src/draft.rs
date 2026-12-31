//! The plan before it becomes a project. There is one, kept in the file with the one before the last change by words.
use crate::board::{Board, Label, Task, Check, items};
use crate::ctx::{Ctx, day_of, fits, iso, line, needed, same, user_with};
use crate::day::{self, Day};
use crate::edit::{self, BEFORES, CHECK_MAX, CHECKS, LABELS, NAME_MAX, SHORT_MAX, TASKS, TITLE_MAX};
use crate::layout::{self, Piece};
use crate::rpc::{Out, user};
use crate::{db, job, state};
use rusqlite::Connection;
use serde_json::{Value, json};

const KEY: &str = "draft";
pub const DAYS: i64 = 20;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Item {
    /// Stays the same while the draft is changed by hand.
    pub no: i64,
    pub title: String,
    pub label: String,
    pub person: Option<String>,
    pub days: i64,
    pub before: Vec<i64>,
    pub checks: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    pub name: String,
    pub goal: String,
    pub start: Day,
    pub due: Option<Day>,
    pub people: Vec<(String, String)>,
    pub items: Vec<Item>,
}

fn item(v: &Value) -> Item {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    Item {
        no: v["no"].as_i64().unwrap_or(0),
        title: text(&v["title"]),
        label: text(&v["label"]),
        person: v["person"].as_str().map(String::from),
        days: v["days"].as_i64().unwrap_or(1).clamp(1, DAYS),
        before: items(&v["before"]).filter_map(Value::as_i64).collect(),
        checks: items(&v["checks"]).filter_map(Value::as_str).map(String::from).collect(),
    }
}

impl Item {
    pub fn json(&self) -> Value {
        json!({ "no": self.no, "title": self.title, "label": self.label, "person": self.person, "days": self.days, "before": self.before, "checks": self.checks })
    }
}

/// Places in the list instead of numbers.
pub fn places(items: &[Item]) -> Vec<Vec<usize>> {
    let at = |no: &i64| items.iter().position(|i| i.no == *no);
    items.iter().map(|i| i.before.iter().filter_map(at).collect()).collect()
}

impl Draft {
    pub fn json(&self) -> Value {
        json!({ "name": self.name, "goal": self.goal, "start": day::write(self.start), "due": iso(self.due), "people": self.people, "tasks": self.items.iter().map(Item::json).collect::<Vec<_>>() })
    }

    pub fn of(v: &Value) -> Option<Draft> {
        let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
        Some(Draft {
            name: text(&v["name"]),
            goal: text(&v["goal"]),
            start: day::read(v["start"].as_str()?)?,
            due: v["due"].as_str().and_then(day::read),
            people: items(&v["people"]).map(|p| (text(&p[0]), text(&p[1]))).collect(),
            items: items(&v["tasks"]).map(item).collect(),
        })
    }

    pub fn dates(&self, ctx: &Ctx) -> Vec<(Day, Day)> {
        let before = places(&self.items);
        let pieces: Vec<Piece> = self.items.iter().zip(before).map(|(i, before)| Piece { days: i.days, before, person: i.person.as_deref() }).collect();
        layout::place(&pieces, self.start, &ctx.cal.off)
    }

    pub fn finish(&self, ctx: &Ctx) -> Option<Day> {
        self.dates(ctx).iter().map(|d| d.1).max()
    }

    pub fn gap(&self, ctx: &Ctx) -> Option<i64> {
        Some(ctx.cal.gap(self.due?, self.finish(ctx)?))
    }

    /// As the screen shows it.
    fn view(&self, ctx: &Ctx, can_back: bool) -> Value {
        let dates = self.dates(ctx);
        let row = |(i, (start, due)): (&Item, &(Day, Day))| {
            let mut v = i.json();
            (v["start"], v["due"]) = (json!(day::write(*start)), json!(day::write(*due)));
            v
        };
        json!({
            "name": self.name, "start": day::write(self.start), "due": iso(self.due), "finish": iso(self.finish(ctx)), "gap": self.gap(ctx),
            "people": self.people.iter().map(|p| &p.0).collect::<Vec<_>>(), "canBack": can_back, "tasks": self.items.iter().zip(&dates).map(row).collect::<Vec<_>>(),
        })
    }

    /// The name as the list of people has it. A model may add what the person does.
    pub fn who(&self, said: &str) -> Option<String> {
        let first = said.split_whitespace().next().unwrap_or_default();
        self.people.iter().find(|p| same(&p.0, said)).or_else(|| self.people.iter().find(|p| same(&p.0, first))).map(|p| p.0.clone())
    }

    /// The whole list as changed by hand. What came before a task that is gone now comes before what waited for it.
    pub fn save(&self, args: &Value) -> Out<Draft> {
        let mut out = self.clone();
        if !args["name"].is_null() {
            out.name = needed(line(&args["name"], NAME_MAX)?, "error.name_needed")?;
        }
        let rows: Vec<&Value> = items(&args["tasks"]).collect();
        if rows.len() > TASKS {
            return Err(user("error.many_tasks"));
        }
        let known = |no: i64| self.items.iter().find(|i| i.no == no);
        let given: Vec<i64> = rows.iter().map(|r| r["no"].as_i64().unwrap_or(0)).collect();
        let mut next = self.items.iter().map(|i| i.no).chain(given.iter().copied()).max().unwrap_or(0) + 1;
        out.items = vec![];
        for (at, r) in rows.iter().enumerate() {
            let mut i = item(r);
            if i.no <= 0 || given[..at].contains(&i.no) {
                i.no = next;
                next += 1;
            }
            i.title = needed(line(&r["title"], TITLE_MAX)?, "error.title_needed")?;
            i.label = line(&r["label"], SHORT_MAX)?;
            i.person = i.person.and_then(|p| self.who(&p));
            i.checks = i.checks.iter().flat_map(|c| c.lines()).map(crate::ctx::squeeze).filter(|c| !c.is_empty()).map(|c| fits(c, CHECK_MAX)).collect::<Out<_>>()?;
            if i.checks.len() > CHECKS {
                return Err(user("error.many_checks"));
            }
            // The screen may have left the removed task out of the list already.
            let lost = known(i.no).map(|old| old.before.iter().filter(|b| !given.contains(b)).copied().collect::<Vec<_>>()).unwrap_or_default();
            let mut left: Vec<i64> = i.before.iter().copied().chain(lost).rev().collect();
            let (mut seen, mut before) = (vec![], vec![]);
            while let Some(no) = left.pop() {
                if seen.contains(&no) {
                    continue;
                }
                seen.push(no);
                if given.contains(&no) {
                    before.push(no);
                } else if let Some(old) = known(no) {
                    left.extend(old.before.iter().rev());
                }
            }
            if before.len() > BEFORES && before.len() > known(i.no).map_or(0, |o| o.before.len()) {
                return Err(user("error.many_before"));
            }
            i.before = before;
            out.items.push(i);
        }
        if let Some((_, p)) = layout::circle(&places(&out.items)) {
            return Err(user_with("error.loop", json!({ "title": out.items[p].title })));
        }
        if labels(&out.items).len() > LABELS { Err(user("error.many_labels")) } else { Ok(out) }
    }
}

pub fn labels(items: &[Item]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for i in items {
        if !i.label.is_empty() && !out.iter().any(|l| same(l, &i.label)) {
            out.push(i.label.clone());
        }
    }
    out
}

// ---------- the one in the file ----------

/// The draft, and the one before the last change by words.
pub fn load(c: &Connection) -> Out<Option<(Draft, Option<Draft>)>> {
    let v = db::setting(c, KEY)?;
    Ok(Draft::of(&v["now"]).map(|d| (d, Draft::of(&v["was"]))))
}

pub fn need(c: &Connection) -> Out<(Draft, Option<Draft>)> {
    load(c)?.ok_or_else(|| user("error.gone"))
}

pub fn put(c: &Connection, now: &Draft, was: Option<&Draft>) -> Out<()> {
    db::put_setting(c, KEY, &json!({ "now": now.json(), "was": was.map(Draft::json) }))?;
    Ok(db::bump(c)?)
}

fn discard(c: &Connection) -> Out<()> {
    db::put_setting(c, KEY, &Value::Null)?;
    Ok(db::bump(c)?)
}

/// The draft may not change under the AI that is changing it.
fn free(c: &Connection) -> Out<()> {
    if job::running(c)?.is_some_and(|j| j["kind"] == "revise") { Err(user("error.busy")) } else { Ok(()) }
}

/// A change by hand: the way back to before the last change by words stays.
pub fn change(c: &Connection, work: impl FnOnce(&Draft) -> Out<Draft>) -> Out<()> {
    free(c)?;
    let (now, was) = need(c)?;
    put(c, &work(&now)?, was.as_ref())
}

pub fn back(c: &Connection) -> Out<()> {
    free(c)?;
    let was = need(c)?.1.ok_or_else(|| user("error.undo_gone"))?;
    put(c, &was, None)
}

pub fn throw(c: &Connection) -> Out<()> {
    if free(c).is_err() {
        job::clear(c)?;
    }
    discard(c)
}

/// Makes a project of the draft and shows it.
pub fn begin(c: &Connection, ctx: &Ctx) -> Out<Board> {
    free(c)?;
    let b = start(c, ctx, &need(c)?.0)?;
    discard(c)?;
    // The goal has become a project: the next one begins on an empty page.
    db::put_setting(c, "form", &Value::Null)?;
    state::look(c, Some(b.id), Some("timeline"))?;
    Ok(b)
}

pub fn view(c: &Connection, ctx: &Ctx) -> Out<Value> {
    Ok(load(c)?.map_or(Value::Null, |(now, was)| now.view(ctx, was.is_some())))
}

// ---------- the project of it ----------

/// Fills a new project with the tasks of a plan, all in the first stage.
pub fn fill(b: &mut Board, ctx: &Ctx, d: &Draft) -> Out<()> {
    for name in labels(&d.items) {
        edit::add_label(b, &json!({ "name": name }), &mut edit::Acts::default())?;
    }
    let ids: Vec<i64> = d.items.iter().map(|_| b.fresh()).collect();
    let label = |all: &[Label], name: &str| all.iter().find(|l| same(&l.name, name)).map(|l| l.id);
    for (((i, id), (start, due)), before) in d.items.iter().zip(&ids).zip(d.dates(ctx)).zip(places(&d.items)) {
        let checks = i.checks.iter().map(|text| Check { id: b.fresh(), text: text.clone(), done: false }).collect();
        let person = i.person.as_ref().and_then(|who| b.people.iter().find(|p| same(&p.name, who))).map(|p| p.id);
        b.tasks.push(Task {
            id: *id,
            stage: Some(b.first()),
            title: i.title.clone(),
            start: Some(start),
            due: Some(due),
            person,
            label: label(&b.labels, &i.label),
            before: before.iter().map(|p| ids[*p]).collect(),
            checks,
            ..Task::default()
        });
    }
    Ok(())
}

pub fn start(c: &Connection, ctx: &Ctx, d: &Draft) -> Out<Board> {
    let people: Vec<Value> = d.people.iter().map(|(name, role)| json!({ "name": name, "role": role })).collect();
    let mut b = edit::new_project(c, ctx, &json!({ "name": d.name, "goal": d.goal, "start": day::write(d.start), "due": iso(d.due), "people": people }))?;
    fill(&mut b, ctx, d)?;
    edit::finish_new(c, &b)?;
    Ok(b)
}

/// The start and goal day of a plan to be made.
pub fn days(ctx: &Ctx, args: &Value) -> Out<(Day, Option<Day>)> {
    let start = day_of(&args["start"])?.unwrap_or(ctx.cal.today);
    let due = day_of(&args["due"])?;
    if due.is_some_and(|d| d < start) { Err(user("error.goal_day_first")) } else { Ok((start, due)) }
}
