//! One project in memory: read as a whole, changed, and written back as a whole. The order of each list is the order on the screen.
use crate::day::{self, Day, Off};
use crate::db;
use crate::rpc::{Out, user};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct Person {
    pub id: i64,
    pub name: String,
    pub role: String,
}

#[derive(Debug, Clone)]
pub struct Label {
    pub id: i64,
    pub name: String,
    pub color: i64,
}

#[derive(Debug, Clone)]
pub struct Stage {
    pub id: i64,
    pub name: String,
    pub folded: bool,
}

#[derive(Debug, Clone)]
pub struct Check {
    pub id: i64,
    pub text: String,
    pub done: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Task {
    pub id: i64,
    pub stage: Option<i64>,
    pub title: String,
    pub note: String,
    pub start: Option<Day>,
    pub due: Option<Day>,
    pub person: Option<i64>,
    pub label: Option<i64>,
    pub blocked: String,
    pub done_on: Option<Day>,
    pub archived_on: Option<Day>,
    pub touched: bool,
    /// As stored: may hold archived tasks. `Graph` reads past them.
    pub before: Vec<i64>,
    pub checks: Vec<Check>,
}

impl Task {
    /// A task with only a due day takes that day.
    pub fn begin(&self) -> Option<Day> {
        self.start.or(self.due)
    }

    pub fn live(&self) -> bool {
        self.archived_on.is_none()
    }

    pub fn span(&self, off: &Off) -> Option<i64> {
        Some(off.span(self.begin()?, self.due?))
    }

    /// `3/5`, or nothing without a checklist.
    pub fn ticks(&self) -> Option<String> {
        (!self.checks.is_empty()).then(|| format!("{}/{}", self.checks.iter().filter(|c| c.done).count(), self.checks.len()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Phase {
    Todo,
    Doing,
    Done,
}

#[derive(Debug, Clone)]
pub struct Board {
    pub id: i64,
    pub name: String,
    pub goal: String,
    pub start: Day,
    pub due: Option<Day>,
    pub sample: bool,
    pub rev: i64,
    pub offer: Value,
    pub people: Vec<Person>,
    pub labels: Vec<Label>,
    pub stages: Vec<Stage>,
    pub tasks: Vec<Task>,
    /// The next id for anything new. One count for everything, never used twice.
    next: i64,
}

/// Days this plugin wrote itself. Pushing may go past the years a person can type.
fn stored(s: Option<String>) -> Option<Day> {
    s?.parse().ok()
}

fn iso(d: Option<Day>) -> Option<String> {
    d.map(day::write)
}

pub fn next_id(c: &Connection) -> Out<i64> {
    Ok(db::setting(c, "next_id")?.as_i64().unwrap_or(1))
}

impl Board {
    pub fn new(c: &Connection, name: String, goal: String, start: Day, due: Option<Day>, stages: Vec<String>) -> Out<Board> {
        let mut b = Board { id: 0, name, goal, start, due, sample: false, rev: 0, offer: Value::Null, people: vec![], labels: vec![], stages: vec![], tasks: vec![], next: next_id(c)? };
        b.id = b.fresh();
        for name in stages {
            let id = b.fresh();
            b.stages.push(Stage { id, name, folded: false });
        }
        c.execute("INSERT INTO projects (id, name, start) VALUES (?1, '', '')", [b.id])?;
        Ok(b)
    }

    pub fn load(c: &Connection, id: i64) -> Out<Board> {
        let row = db::one(c, "SELECT name, goal, start, due, sample, rev, offer FROM projects WHERE id = ?1", [id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get::<_, Option<String>>(6)?))
        })?;
        let (name, goal, start, due, sample, rev, offer) = row.ok_or_else(|| user("error.gone"))?;
        let people = db::all(c, "SELECT id, name, role FROM people WHERE project = ?1 ORDER BY pos", [id], |r| Ok(Person { id: r.get(0)?, name: r.get(1)?, role: r.get(2)? }))?;
        let labels = db::all(c, "SELECT id, name, color FROM labels WHERE project = ?1 ORDER BY pos", [id], |r| Ok(Label { id: r.get(0)?, name: r.get(1)?, color: r.get(2)? }))?;
        let stages = db::all(c, "SELECT id, name, folded FROM stages WHERE project = ?1 ORDER BY pos", [id], |r| Ok(Stage { id: r.get(0)?, name: r.get(1)?, folded: r.get(2)? }))?;
        let sql = "SELECT id, stage, title, note, start, due, person, label, blocked, done_on, archived_on, touched FROM tasks WHERE project = ?1 ORDER BY pos";
        let mut tasks = db::all(c, sql, [id], |r| {
            Ok(Task {
                id: r.get(0)?,
                stage: r.get(1)?,
                title: r.get(2)?,
                note: r.get(3)?,
                start: stored(r.get(4)?),
                due: stored(r.get(5)?),
                person: r.get(6)?,
                label: r.get(7)?,
                blocked: r.get(8)?,
                done_on: stored(r.get(9)?),
                archived_on: stored(r.get(10)?),
                touched: r.get(11)?,
                before: vec![],
                checks: vec![],
            })
        })?;
        let at: HashMap<i64, usize> = tasks.iter().enumerate().map(|(i, t)| (t.id, i)).collect();
        let sql = "SELECT l.task, l.before FROM links l JOIN tasks t ON t.id = l.task WHERE t.project = ?1 ORDER BY l.rowid";
        for (task, before) in db::all(c, sql, [id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
            tasks[at[&task]].before.push(before);
        }
        let sql = "SELECT k.task, k.id, k.text, k.done FROM checks k JOIN tasks t ON t.id = k.task WHERE t.project = ?1 ORDER BY k.pos";
        for (task, check) in db::all(c, sql, [id], |r| Ok((r.get::<_, i64>(0)?, Check { id: r.get(1)?, text: r.get(2)?, done: r.get(3)? })))? {
            tasks[at[&task]].checks.push(check);
        }
        let offer = offer.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
        Ok(Board { id, name, goal, start: stored(Some(start)).unwrap_or_else(day::today), due: stored(due), sample, rev, offer, people, labels, stages, tasks, next: next_id(c)? })
    }

    pub fn save(&self, c: &Connection) -> Out<()> {
        let offer = (!self.offer.is_null()).then(|| self.offer.to_string());
        c.execute(
            "UPDATE projects SET name = ?2, goal = ?3, start = ?4, due = ?5, sample = ?6, rev = ?7, offer = ?8 WHERE id = ?1",
            params![self.id, self.name, self.goal, day::write(self.start), iso(self.due), self.sample, self.rev, offer],
        )?;
        for table in ["tasks", "stages", "labels", "people"] {
            c.execute(&format!("DELETE FROM {table} WHERE project = ?1"), [self.id])?;
        }
        let mut put = c.prepare_cached("INSERT INTO people (id, project, name, role, pos) VALUES (?1, ?2, ?3, ?4, ?5)")?;
        for (n, p) in self.people.iter().enumerate() {
            put.execute(params![p.id, self.id, p.name, p.role, n as i64])?;
        }
        let mut put = c.prepare_cached("INSERT INTO labels (id, project, name, color, pos) VALUES (?1, ?2, ?3, ?4, ?5)")?;
        for (n, l) in self.labels.iter().enumerate() {
            put.execute(params![l.id, self.id, l.name, l.color, n as i64])?;
        }
        let mut put = c.prepare_cached("INSERT INTO stages (id, project, name, pos, folded) VALUES (?1, ?2, ?3, ?4, ?5)")?;
        for (n, s) in self.stages.iter().enumerate() {
            put.execute(params![s.id, self.id, s.name, n as i64, s.folded])?;
        }
        let mut put = c.prepare_cached(
            "INSERT INTO tasks (id, project, stage, pos, title, note, start, due, person, label, blocked, done_on, archived_on, touched) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        )?;
        for (n, t) in self.tasks.iter().enumerate() {
            put.execute(params![t.id, self.id, t.stage, n as i64, t.title, t.note, iso(t.start), iso(t.due), t.person, t.label, t.blocked, iso(t.done_on), iso(t.archived_on), t.touched])?;
        }
        let mut link = c.prepare_cached("INSERT INTO links (task, before) VALUES (?1, ?2)")?;
        let mut check = c.prepare_cached("INSERT INTO checks (id, task, text, done, pos) VALUES (?1, ?2, ?3, ?4, ?5)")?;
        for t in &self.tasks {
            for b in &t.before {
                link.execute([t.id, *b])?;
            }
            for (n, k) in t.checks.iter().enumerate() {
                check.execute(params![k.id, t.id, k.text, k.done, n as i64])?;
            }
        }
        Ok(db::put_setting(c, "next_id", &json!(self.next))?)
    }

    pub fn fresh(&mut self) -> i64 {
        self.next += 1;
        self.next - 1
    }

    /// Everything a person changes, for the way back.
    pub fn data(&self) -> Value {
        json!({
            "name": self.name, "goal": self.goal, "start": day::write(self.start), "due": iso(self.due),
            "people": self.people.iter().map(|p| json!([p.id, p.name, p.role])).collect::<Vec<_>>(),
            "labels": self.labels.iter().map(|l| json!([l.id, l.name, l.color])).collect::<Vec<_>>(),
            "stages": self.stages.iter().map(|s| json!([s.id, s.name])).collect::<Vec<_>>(),
            "tasks": self.tasks.iter().map(|t| json!({
                "id": t.id, "stage": t.stage, "title": t.title, "note": t.note, "start": iso(t.start), "due": iso(t.due), "person": t.person, "label": t.label,
                "blocked": t.blocked, "done_on": iso(t.done_on), "archived_on": iso(t.archived_on), "touched": t.touched, "before": t.before,
                "checks": t.checks.iter().map(|c| json!([c.id, c.text, c.done])).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        })
    }

    /// Puts back what `data` wrote. Folding a stage is not a change to take back, so it stays as it is now.
    pub fn put_back(&mut self, v: &Value) {
        let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
        let int = |v: &Value| v.as_i64().unwrap_or_default();
        let date = |v: &Value| stored(v.as_str().map(String::from));
        let folded: HashSet<i64> = self.stages.iter().filter(|s| s.folded).map(|s| s.id).collect();
        (self.name, self.goal) = (text(&v["name"]), text(&v["goal"]));
        (self.start, self.due) = (date(&v["start"]).unwrap_or(self.start), date(&v["due"]));
        self.people = items(&v["people"]).map(|p| Person { id: int(&p[0]), name: text(&p[1]), role: text(&p[2]) }).collect();
        self.labels = items(&v["labels"]).map(|l| Label { id: int(&l[0]), name: text(&l[1]), color: int(&l[2]) }).collect();
        self.stages = items(&v["stages"]).map(|s| Stage { id: int(&s[0]), name: text(&s[1]), folded: folded.contains(&int(&s[0])) }).collect();
        self.tasks = items(&v["tasks"])
            .map(|t| Task {
                id: int(&t["id"]),
                stage: t["stage"].as_i64(),
                title: text(&t["title"]),
                note: text(&t["note"]),
                start: date(&t["start"]),
                due: date(&t["due"]),
                person: t["person"].as_i64(),
                label: t["label"].as_i64(),
                blocked: text(&t["blocked"]),
                done_on: date(&t["done_on"]),
                archived_on: date(&t["archived_on"]),
                touched: t["touched"] == true,
                before: items(&t["before"]).map(int).collect(),
                checks: items(&t["checks"]).map(|c| Check { id: int(&c[0]), text: text(&c[1]), done: c[2] == true }).collect(),
            })
            .collect();
    }

    pub fn live(&self) -> impl Iterator<Item = &Task> {
        self.tasks.iter().filter(|t| t.live())
    }

    pub fn task(&self, id: i64) -> Out<&Task> {
        self.tasks.iter().find(|t| t.id == id).ok_or_else(|| user("error.gone"))
    }

    pub fn task_mut(&mut self, id: i64) -> Out<&mut Task> {
        self.tasks.iter_mut().find(|t| t.id == id).ok_or_else(|| user("error.gone"))
    }

    pub fn person(&self, id: i64) -> Option<&Person> {
        self.people.iter().find(|p| p.id == id)
    }

    pub fn label(&self, id: i64) -> Option<&Label> {
        self.labels.iter().find(|l| l.id == id)
    }

    /// The place of a stage. A task whose stage was removed belongs to the first.
    pub fn stage_at(&self, id: Option<i64>) -> usize {
        self.stages.iter().position(|s| Some(s.id) == id).unwrap_or(0)
    }

    pub fn first(&self) -> i64 {
        self.stages[0].id
    }

    pub fn last(&self) -> i64 {
        self.stages[self.stages.len() - 1].id
    }

    pub fn phase(&self, t: &Task) -> Phase {
        match self.stage_at(t.stage) {
            0 => Phase::Todo,
            n if n + 1 == self.stages.len() => Phase::Done,
            _ => Phase::Doing,
        }
    }

    pub fn done(&self, t: &Task) -> bool {
        self.phase(t) == Phase::Done
    }

    /// `ids` with every archived task replaced by the ones it waited for.
    pub fn past_archived(&self, ids: &[i64]) -> Vec<i64> {
        let mut seen = HashSet::new();
        let mut out = vec![];
        let mut left: Vec<i64> = ids.iter().rev().copied().collect();
        while let Some(id) = left.pop() {
            if !seen.insert(id) {
                continue;
            }
            match self.task(id) {
                Ok(t) if t.live() => out.push(id),
                Ok(t) => left.extend(t.before.iter().rev()),
                Err(_) => {}
            }
        }
        out
    }

    /// Whether `task` waits for `other`, straight or through others.
    pub fn waits_for(&self, task: i64, other: i64) -> bool {
        let mut seen = HashSet::new();
        let mut left = vec![task];
        while let Some(id) = left.pop() {
            if id == other {
                return true;
            }
            if seen.insert(id) {
                left.extend(self.task(id).map(|t| t.before.clone()).unwrap_or_default());
            }
        }
        false
    }
}

pub fn items(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

/// Who waits for whom among the tasks that are not archived.
pub struct Graph {
    pub before: HashMap<i64, Vec<i64>>,
    pub after: HashMap<i64, Vec<i64>>,
    /// Every task behind the ones it waits for.
    pub order: Vec<i64>,
}

impl Graph {
    pub fn of(b: &Board) -> Graph {
        let before: HashMap<i64, Vec<i64>> = b.live().map(|t| (t.id, b.past_archived(&t.before))).collect();
        let mut after: HashMap<i64, Vec<i64>> = b.live().map(|t| (t.id, vec![])).collect();
        for t in b.live() {
            for p in &before[&t.id] {
                after.entry(*p).or_default().push(t.id);
            }
        }
        let mut open: HashMap<i64, usize> = before.iter().map(|(id, all)| (*id, all.len())).collect();
        let mut order: Vec<i64> = b.live().map(|t| t.id).filter(|id| open[id] == 0).collect();
        let mut at = 0;
        while at < order.len() {
            for next in &after[&order[at]] {
                if let Some(n) = open.get_mut(next) {
                    *n -= 1;
                    if *n == 0 {
                        order.push(*next);
                    }
                }
            }
            at += 1;
        }
        Graph { before, after, order }
    }

    /// Every task that comes after `id`, straight or through others.
    pub fn behind(&self, id: i64) -> Vec<i64> {
        let mut out: Vec<i64> = vec![];
        let mut left = self.after[&id].clone();
        while let Some(next) = left.pop() {
            if !out.contains(&next) {
                out.push(next);
                left.extend(&self.after[&next]);
            }
        }
        out
    }
}
