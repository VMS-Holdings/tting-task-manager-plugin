//! Every change of one project. A change works on the project in memory; `edit` then pushes the tasks behind it, saves all of it at
//! once and keeps the way back.
use crate::board::{Board, Check, Graph, Label, Person, Phase, Stage, Task, items};
use crate::ctx::{Cal, Ctx, day_of, fits, iso, line, lines, needed, same, squeeze, user_with};
use crate::day::{Day, Off};
use crate::db;
use crate::rpc::{Out, user};
use rusqlite::Connection;
use serde_json::{Value, json};

pub const NAME_MAX: usize = 40;
pub const GOAL_MAX: usize = 5000;
pub const SHORT_MAX: usize = 20;
pub const ROLE_MAX: usize = 60;
pub const TITLE_MAX: usize = 120;
pub const NOTE_MAX: usize = 5000;
pub const CHECK_MAX: usize = 120;
pub const WHY_MAX: usize = 200;
pub const PROJECTS: usize = 30;
pub const PEOPLE: usize = 20;
pub const LABELS: usize = 12;
pub const STAGES: usize = 8;
pub const TASKS: usize = 200;
pub const ROWS: usize = 50;
pub const BEFORES: usize = 10;
pub const CHECKS: usize = 50;
const COLORS: i64 = 8;
/// Tasks named in one note.
const NAMED: usize = 3;

// ---------- the change around the change ----------

/// What a change leaves for `edit` to finish.
#[derive(Default)]
pub struct Acts {
    pub ids: Vec<i64>,
    /// Tasks whose days or earlier tasks were set by the person.
    pub dated: Vec<i64>,
    /// Earlier tasks that are still open though a later one goes on.
    pub waits: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Moved {
    pub id: i64,
    pub title: String,
    pub was: (Option<Day>, Option<Day>),
    pub now: (Option<Day>, Option<Day>),
}

impl Moved {
    pub fn json(&self) -> Value {
        // A task with only a due day is shown as that one day.
        let pair = |(start, due): (Option<Day>, Option<Day>)| json!([iso(start.or(due)), iso(due)]);
        json!({ "id": self.id, "title": self.title, "from": pair(self.was), "to": pair(self.now) })
    }
}

pub struct Did {
    pub undo: Option<i64>,
    pub notes: Vec<String>,
    pub pushed: usize,
    pub ids: Vec<i64>,
    /// Every task whose saved days are others now.
    pub moved: Vec<Moved>,
    pub board: Board,
}

pub fn result(undo: Option<i64>, notes: &[String], pushed: usize, ids: &[i64]) -> Value {
    json!({ "undo": undo, "notes": notes, "pushed": pushed, "ids": ids })
}

impl Did {
    pub fn json(&self) -> Value {
        result(self.undo, &self.notes, self.pushed, &self.ids)
    }
}

/// One change of a project. `back`: whether it can be undone. When it cannot, the way back of this project ends.
pub fn edit(c: &Connection, ctx: &Ctx, project: i64, back: bool, work: impl FnOnce(&mut Board, &mut Acts) -> Out<()>) -> Out<Did> {
    let was = Board::load(c, project)?;
    let (mut b, mut acts) = (was.clone(), Acts::default());
    work(&mut b, &mut acts)?;
    let pushed = push(&mut b, &ctx.cal.off, &acts.dated);
    let mut notes = pushed.notes(ctx);
    if !pushed.moved.is_empty() {
        notes.push(ctx.count("note.pushed", pushed.moved.len() as i64));
    }
    if !acts.waits.is_empty() {
        notes.push(ctx.say("note.waits", &[("title", named(ctx, &acts.waits))]));
    }
    let (before, after) = (was.data(), b.data());
    let mut undo = None;
    if before != after {
        b.rev += 1;
        b.save(c)?;
        undo = keep_back(c, &b, back.then_some(&before))?;
        db::bump(c)?;
    } else if was.offer != b.offer {
        b.save(c)?;
        db::bump(c)?;
    }
    let moved = moved(&was, &b);
    Ok(Did { undo, notes, pushed: pushed.moved.len(), ids: acts.ids, moved, board: b })
}

fn keep_back(c: &Connection, b: &Board, before: Option<&Value>) -> Out<Option<i64>> {
    let Some(before) = before else {
        c.execute("DELETE FROM undo WHERE project = ?1", [b.id])?;
        return Ok(None);
    };
    c.execute("DELETE FROM undo", [])?;
    c.execute("INSERT INTO undo (project, rev, data) VALUES (?1, ?2, ?3)", (b.id, b.rev, before.to_string()))?;
    Ok(Some(c.last_insert_rowid()))
}

/// The change that can be undone now, with its project.
pub fn last(c: &Connection) -> Out<Option<(i64, i64)>> {
    Ok(db::one(c, "SELECT u.id, u.project FROM undo u JOIN projects p ON p.id = u.project AND p.rev = u.rev", [], |r| Ok((r.get(0)?, r.get(1)?)))?)
}

pub fn undo(c: &Connection, id: Option<i64>) -> Out<Did> {
    let (row, project) = last(c)?.filter(|(row, _)| id.is_none_or(|id| id == *row)).ok_or_else(|| user("error.undo_gone"))?;
    let data: String = db::one(c, "SELECT data FROM undo WHERE id = ?1", [row], |r| r.get(0))?.ok_or_else(|| user("error.undo_gone"))?;
    let was = Board::load(c, project)?;
    let mut b = was.clone();
    b.put_back(&serde_json::from_str(&data).map_err(|_| user("error.undo_gone"))?);
    b.rev += 1;
    b.save(c)?;
    c.execute("DELETE FROM undo", [])?;
    db::bump(c)?;
    Ok(Did { undo: None, notes: vec![], pushed: 0, ids: vec![], moved: moved(&was, &b), board: b })
}

pub fn moved(was: &Board, now: &Board) -> Vec<Moved> {
    now.tasks
        .iter()
        .filter_map(|t| {
            let old = was.task(t.id).ok()?;
            let (was, now) = ((old.start, old.due), (t.start, t.due));
            (was != now).then(|| Moved { id: t.id, title: t.title.clone(), was, now })
        })
        .collect()
}

/// Up to three titles, and how many more.
fn named(ctx: &Ctx, titles: &[String]) -> String {
    let mut out = titles.iter().take(NAMED).cloned().collect::<Vec<_>>().join(", ");
    if titles.len() > NAMED {
        out = format!("{out}, {}", ctx.count("common.more", (titles.len() - NAMED) as i64));
    }
    out
}

/// The project a row of `table` belongs to.
pub fn project_of(c: &Connection, table: &str, id: i64) -> Out<i64> {
    let sql = match table {
        "checks" => "SELECT t.project FROM checks k JOIN tasks t ON t.id = k.task WHERE k.id = ?1".into(),
        "projects" => "SELECT id FROM projects WHERE id = ?1".into(),
        _ => format!("SELECT project FROM {table} WHERE id = ?1"),
    };
    db::one(c, &sql, [id], |r| r.get(0))?.ok_or_else(|| user("error.gone"))
}

// ---------- pushing later tasks ----------

#[derive(Default)]
pub struct Pushed {
    /// Tasks the person set too early, with the title of the one they wait for.
    pub placed: Vec<(i64, String)>,
    pub moved: Vec<i64>,
}

impl Pushed {
    pub fn notes(&self, ctx: &Ctx) -> Vec<String> {
        let mut titles: Vec<&String> = self.placed.iter().map(|(_, title)| title).collect();
        titles.dedup();
        titles.iter().take(NAMED).map(|title| ctx.say("note.after", &[("title", (*title).clone())])).collect()
    }
}

/// Moves what has not begun behind the tasks it waits for: the `dated` ones and all that come after them. Only as far as they
/// overlap, and never earlier.
pub fn push(b: &mut Board, off: &Off, dated: &[i64]) -> Pushed {
    let mut out = Pushed::default();
    if dated.is_empty() {
        return out;
    }
    let g = Graph::of(b);
    let mut changed = dated.to_vec();
    for id in &g.order {
        let own = dated.contains(id);
        if !own && !g.before[id].iter().any(|p| changed.contains(p)) {
            continue;
        }
        let Ok(t) = b.task(*id) else { continue };
        let (Phase::Todo, Some(begin), Some(span)) = (b.phase(t), t.begin(), t.span(off)) else { continue };
        let open = g.before[id].iter().filter_map(|p| b.task(*p).ok()).filter(|p| !b.done(p));
        let Some((until, title)) = open.filter_map(|p| Some((p.due?, p.title.clone()))).max_by_key(|p| p.0) else { continue };
        if begin > until {
            continue;
        }
        let start = off.next(until);
        if let Ok(t) = b.task_mut(*id) {
            t.start = t.start.map(|_| start);
            t.due = Some(off.end(start, span));
        }
        if own {
            out.placed.push((*id, title));
        } else {
            changed.push(*id);
            out.moved.push(*id);
        }
    }
    out
}

// ---------- the project ----------

pub fn new_project(c: &Connection, ctx: &Ctx, args: &Value) -> Out<Board> {
    let goal = lines(&args["goal"], GOAL_MAX)?;
    let mut name = line(&args["name"], NAME_MAX)?;
    if name.is_empty() {
        name = crate::ctx::clip(goal.lines().next().unwrap_or_default(), NAME_MAX);
    }
    let name = needed(name, "error.name_needed")?;
    let start = day_of(&args["start"])?.unwrap_or(ctx.cal.today);
    let due = day_of(&args["due"])?;
    if due.is_some_and(|d| d < start) {
        return Err(user("error.goal_day_first"));
    }
    room(c)?;
    let stages = ["stage.todo", "stage.doing", "stage.check", "stage.done"].map(|k| ctx.say(k, &[]));
    let mut b = Board::new(c, name, goal, start, due, stages.into())?;
    for (name, role) in people_in(&args["people"])? {
        let id = b.fresh();
        b.people.push(Person { id, name, role });
    }
    Ok(b)
}

/// Saves a new project. What was changed before it can no longer be undone.
pub fn finish_new(c: &Connection, b: &Board) -> Out<()> {
    b.save(c)?;
    c.execute("DELETE FROM undo", [])?;
    Ok(db::bump(c)?)
}

pub fn room(c: &Connection) -> Out<()> {
    if db::count(c, "SELECT count(*) FROM projects", [])? >= PROJECTS as i64 { Err(user("error.many_projects")) } else { Ok(()) }
}

pub fn set_project(b: &mut Board, f: &Value) -> Out<()> {
    if !f["name"].is_null() {
        b.name = needed(line(&f["name"], NAME_MAX)?, "error.name_needed")?;
    }
    if !f["goal"].is_null() {
        b.goal = lines(&f["goal"], GOAL_MAX)?;
    }
    if f.get("start").is_some() {
        b.start = day_of(&f["start"])?.ok_or_else(|| user("error.bad_date"))?;
    }
    if f.get("due").is_some() {
        b.due = day_of(&f["due"])?;
    }
    if b.due.is_some_and(|d| d < b.start) { Err(user("error.goal_day_first")) } else { Ok(()) }
}

/// `하린 디자인, 민재 개발`, or a list of `{ name, role }`. The first word is the name.
pub fn people_in(v: &Value) -> Out<Vec<(String, String)>> {
    let mut all: Vec<(String, String)> = match v {
        Value::Array(rows) => rows.iter().map(|p| (squeeze(p["name"].as_str().unwrap_or_default()), squeeze(p["role"].as_str().unwrap_or_default()))).collect(),
        _ => {
            let parts = v.as_str().unwrap_or_default().split(['\n', ',', ';', '、', '，', '；']).map(squeeze);
            parts.map(|p| p.split_once(' ').map_or((p.clone(), String::new()), |(name, role)| (name.into(), role.into()))).collect()
        }
    };
    all.retain(|(name, _)| !name.is_empty());
    if all.len() > PEOPLE {
        return Err(user("error.many_people"));
    }
    for (i, (name, role)) in all.iter().enumerate() {
        fits(name.clone(), SHORT_MAX)?;
        fits(role.clone(), ROLE_MAX)?;
        if all[..i].iter().any(|(other, _)| same(other, name)) {
            return Err(user("error.same_name"));
        }
    }
    Ok(all)
}

fn fresh_name<'a>(v: &Value, id: i64, mut there: impl Iterator<Item = (i64, &'a str)>) -> Out<String> {
    let name = needed(line(v, SHORT_MAX)?, "error.name_needed")?;
    if there.any(|(other, taken)| other != id && same(taken, &name)) { Err(user("error.same_name")) } else { Ok(name) }
}

fn full(n: usize, max: usize, error: &str) -> Out<()> {
    if n > max { Err(user(error)) } else { Ok(()) }
}

pub fn add_person(b: &mut Board, f: &Value, acts: &mut Acts) -> Out<()> {
    let name = fresh_name(&f["name"], 0, b.people.iter().map(|p| (p.id, p.name.as_str())))?;
    let role = line(&f["role"], ROLE_MAX)?;
    full(b.people.len() + 1, PEOPLE, "error.many_people")?;
    let id = b.fresh();
    b.people.push(Person { id, name, role });
    acts.ids.push(id);
    Ok(())
}

pub fn set_person(b: &mut Board, id: i64, f: &Value) -> Out<()> {
    let name = if f["name"].is_null() { None } else { Some(fresh_name(&f["name"], id, b.people.iter().map(|p| (p.id, p.name.as_str())))?) };
    let role = if f["role"].is_null() { None } else { Some(line(&f["role"], ROLE_MAX)?) };
    let p = b.people.iter_mut().find(|p| p.id == id).ok_or_else(|| user("error.gone"))?;
    p.name = name.unwrap_or_else(|| p.name.clone());
    p.role = role.unwrap_or_else(|| p.role.clone());
    Ok(())
}

pub fn delete_person(b: &mut Board, id: i64) -> Out<()> {
    b.person(id).ok_or_else(|| user("error.gone"))?;
    b.people.retain(|p| p.id != id);
    b.tasks.iter_mut().filter(|t| t.person == Some(id)).for_each(|t| t.person = None);
    Ok(())
}

/// The color the fewest labels have. Gray says the least, so it comes last.
fn spare_color(b: &Board) -> i64 {
    (1..=COLORS).map(|c| c % COLORS).min_by_key(|c| b.labels.iter().filter(|l| l.color == *c).count()).unwrap_or(0)
}

fn color_in(v: &Value) -> Option<i64> {
    v.as_i64().filter(|c| (0..COLORS).contains(c))
}

pub fn add_label(b: &mut Board, f: &Value, acts: &mut Acts) -> Out<()> {
    let name = fresh_name(&f["name"], 0, b.labels.iter().map(|l| (l.id, l.name.as_str())))?;
    full(b.labels.len() + 1, LABELS, "error.many_labels")?;
    let (id, color) = (b.fresh(), color_in(&f["color"]).unwrap_or_else(|| spare_color(b)));
    b.labels.push(Label { id, name, color });
    acts.ids.push(id);
    Ok(())
}

pub fn set_label(b: &mut Board, id: i64, f: &Value) -> Out<()> {
    let name = if f["name"].is_null() { None } else { Some(fresh_name(&f["name"], id, b.labels.iter().map(|l| (l.id, l.name.as_str())))?) };
    let l = b.labels.iter_mut().find(|l| l.id == id).ok_or_else(|| user("error.gone"))?;
    l.name = name.unwrap_or_else(|| l.name.clone());
    l.color = color_in(&f["color"]).unwrap_or(l.color);
    Ok(())
}

pub fn delete_label(b: &mut Board, id: i64) -> Out<()> {
    b.label(id).ok_or_else(|| user("error.gone"))?;
    b.labels.retain(|l| l.id != id);
    b.tasks.iter_mut().filter(|t| t.label == Some(id)).for_each(|t| t.label = None);
    Ok(())
}

fn stage_place(b: &Board, id: i64) -> Out<usize> {
    b.stages.iter().position(|s| s.id == id).ok_or_else(|| user("error.gone"))
}

fn middle(b: &Board, id: i64) -> Out<usize> {
    let at = stage_place(b, id)?;
    if at == 0 || at + 1 == b.stages.len() { Err(user("error.stage_fixed")) } else { Ok(at) }
}

pub fn add_stage(b: &mut Board, f: &Value, acts: &mut Acts) -> Out<()> {
    let name = fresh_name(&f["name"], 0, b.stages.iter().map(|s| (s.id, s.name.as_str())))?;
    let last = b.stages.len() - 1;
    let after = f["after"].as_i64().map_or(Ok(last), |id| stage_place(b, id))?;
    full(b.stages.len() + 1, STAGES, "error.many_stages")?;
    let id = b.fresh();
    b.stages.insert((after + 1).min(last), Stage { id, name, folded: false });
    acts.ids.push(id);
    Ok(())
}

pub fn rename_stage(b: &mut Board, id: i64, name: &Value) -> Out<()> {
    let name = fresh_name(name, id, b.stages.iter().map(|s| (s.id, s.name.as_str())))?;
    let at = stage_place(b, id)?;
    b.stages[at].name = name;
    Ok(())
}

/// Folding is no change of the project: it cannot be undone and does not end the way back.
pub fn fold(c: &Connection, id: i64, folded: bool) -> Out<()> {
    c.execute("UPDATE stages SET folded = ?2 WHERE id = ?1", (id, folded))?;
    Ok(db::bump(c)?)
}

pub fn move_stage(b: &mut Board, id: i64, by: i64) -> Out<()> {
    let at = middle(b, id)?;
    let to = at.saturating_add_signed(by.signum() as isize).clamp(1, b.stages.len() - 2);
    b.stages.swap(at, to);
    Ok(())
}

pub fn delete_stage(b: &mut Board, cal: &Cal, id: i64, to: Option<i64>) -> Out<()> {
    middle(b, id)?;
    let here: Vec<i64> = b.live().filter(|t| t.stage == Some(id)).map(|t| t.id).collect();
    if !here.is_empty() {
        let to = to.filter(|to| *to != id).ok_or_else(|| user("error.stage_to"))?;
        stage_place(b, to)?;
        put_in(b, cal, &here, Some(to), None)?;
    }
    b.tasks.iter_mut().filter(|t| t.stage == Some(id)).for_each(|t| t.stage = None);
    b.stages.retain(|s| s.id != id);
    Ok(())
}

// ---------- tasks ----------

fn touch(b: &mut Board, id: i64) -> Out<()> {
    let sample = b.sample;
    b.task_mut(id)?.touched |= sample;
    Ok(())
}

pub fn live(b: &Board, id: i64) -> Out<&Task> {
    let t = b.task(id)?;
    if t.live() { Ok(t) } else { Err(user("error.gone")) }
}

/// Only a first day is a task of that day.
fn dates(start: Option<Day>, due: Option<Day>) -> Out<(Option<Day>, Option<Day>)> {
    match (start, due) {
        (Some(s), Some(d)) if d < s => Err(user("error.due_first")),
        (Some(s), None) => Ok((Some(s), Some(s))),
        both => Ok(both),
    }
}

fn check_texts(v: &Value) -> Out<Vec<String>> {
    let all = items(v).filter_map(Value::as_str).flat_map(str::lines).map(squeeze).filter(|t| !t.is_empty());
    all.map(|t| fits(t, CHECK_MAX)).collect()
}

fn add_checks(b: &mut Board, id: i64, texts: Vec<String>) -> Out<Vec<i64>> {
    full(b.task(id)?.checks.len() + texts.len(), CHECKS, "error.many_checks")?;
    let new: Vec<Check> = texts.into_iter().map(|text| Check { id: b.fresh(), text, done: false }).collect();
    let ids = new.iter().map(|c| c.id).collect();
    b.task_mut(id)?.checks.extend(new);
    Ok(ids)
}

/// Rows `{ title, stage?, person?, label?, start?, due?, before?, checks?, note?, blocked? }`. A `before` may also be `{ "row": n }`,
/// another row of the same call.
pub fn add_tasks(b: &mut Board, cal: &Cal, rows: &Value, acts: &mut Acts) -> Out<()> {
    let rows: Vec<&Value> = items(rows).collect();
    if rows.is_empty() {
        return Err(user("error.title_needed"));
    }
    full(rows.len(), ROWS, "error.many_rows")?;
    full(b.live().count() + rows.len(), TASKS, "error.many_tasks")?;
    let ids: Vec<i64> = rows.iter().map(|_| b.fresh()).collect();
    for (id, r) in ids.iter().zip(&rows) {
        b.tasks.push(Task { id: *id, stage: Some(b.first()), title: needed(line(&r["title"], TITLE_MAX)?, "error.title_needed")?, ..Task::default() });
    }
    for (id, r) in ids.iter().zip(&rows) {
        let mut fields = (*r).clone();
        if let Some(all) = fields["before"].as_array_mut() {
            for p in all {
                if let Some(id) = p["row"].as_u64().and_then(|n| ids.get(n as usize)) {
                    *p = json!(id);
                }
            }
        }
        if fields["stage"].is_null() {
            fields["stage"] = json!(b.first());
        }
        set_task(b, cal, *id, &fields, &mut Acts::default())?;
        add_checks(b, *id, check_texts(&r["checks"])?)?;
    }
    acts.dated.extend(&ids);
    acts.ids.extend(ids);
    Ok(())
}

/// Changes only the fields that are given.
pub fn set_task(b: &mut Board, cal: &Cal, id: i64, f: &Value, acts: &mut Acts) -> Out<()> {
    live(b, id)?;
    let given = |k: &str| f.get(k).is_some();
    if given("title") {
        b.task_mut(id)?.title = needed(line(&f["title"], TITLE_MAX)?, "error.title_needed")?;
    }
    if given("note") {
        b.task_mut(id)?.note = lines(&f["note"], NOTE_MAX)?;
    }
    if given("person") {
        let person = f["person"].as_i64();
        if person.is_some_and(|p| b.person(p).is_none()) {
            return Err(user("error.gone"));
        }
        b.task_mut(id)?.person = person;
    }
    if given("label") {
        let label = f["label"].as_i64();
        if label.is_some_and(|l| b.label(l).is_none()) {
            return Err(user("error.gone"));
        }
        b.task_mut(id)?.label = label;
    }
    if let Some(stage) = f["stage"].as_i64().filter(|s| b.task(id).is_ok_and(|t| t.stage != Some(*s))) {
        move_tasks(b, cal, &[id], Some(stage), None, acts)?;
    }
    if given("start") || given("due") {
        let t = b.task(id)?;
        let start = if given("start") { day_of(&f["start"])? } else { t.start };
        let due = if given("due") { day_of(&f["due"])? } else { t.due };
        let new = dates(start, due)?;
        if new != (t.start, t.due) {
            let t = b.task_mut(id)?;
            (t.start, t.due) = new;
            acts.dated.push(id);
        }
    }
    if given("before") {
        let was = b.task(id)?.before.clone();
        set_before(b, id, &items(&f["before"]).filter_map(Value::as_i64).collect::<Vec<_>>())?;
        if b.task(id)?.before != was {
            acts.dated.push(id);
        }
    }
    if given("blocked") {
        b.task_mut(id)?.blocked = line(&f["blocked"], WHY_MAX)?;
    }
    if given("doneOn") {
        let day = day_of(&f["doneOn"])?.filter(|_| b.task(id).is_ok_and(|t| b.done(t))).ok_or_else(|| user("error.bad_date"))?;
        if day > cal.today {
            return Err(user("error.future_done"));
        }
        b.task_mut(id)?.done_on = Some(day);
    }
    if b.done(b.task(id)?) {
        b.task_mut(id)?.blocked.clear();
    }
    touch(b, id)
}

/// `wanted` is what the screen shows: the tasks before this one, past the archived. An archived one in between stays, so that it
/// takes its place again when it is restored.
pub fn set_before(b: &mut Board, id: i64, wanted: &[i64]) -> Out<()> {
    let mut all: Vec<i64> = vec![];
    for p in wanted {
        live(b, *p)?;
        if !all.contains(p) {
            all.push(*p);
        }
    }
    let was = b.task(id)?.before.clone();
    if all.len() > b.past_archived(&was).len() {
        full(all.len(), BEFORES, "error.many_before")?;
    }
    let mut new: Vec<i64> = vec![];
    let mut covered: Vec<i64> = vec![];
    for p in was.iter().filter(|p| b.task(**p).is_ok_and(|t| !t.live())) {
        let through = b.past_archived(&[*p]);
        if through.iter().all(|t| all.contains(t)) {
            new.push(*p);
            covered.extend(through);
        }
    }
    for p in all.iter().filter(|p| !covered.contains(p)) {
        if b.waits_for(*p, id) {
            return Err(user_with("error.loop", json!({ "title": b.task(*p)?.title })));
        }
        new.push(*p);
    }
    b.task_mut(id)?.before = new;
    Ok(())
}

/// Moves tasks to a stage, right above another task or to the bottom.
fn put_in(b: &mut Board, cal: &Cal, ids: &[i64], stage: Option<i64>, above: Option<i64>) -> Out<()> {
    let mut taken = vec![];
    for id in ids {
        let at = b.tasks.iter().position(|t| t.id == *id).ok_or_else(|| user("error.gone"))?;
        let mut t = b.tasks.remove(at);
        let was_done = b.done(&t);
        t.stage = stage.or(t.stage).or(Some(b.first()));
        if b.done(&t) {
            t.done_on = t.done_on.filter(|_| was_done).or(Some(cal.today));
            t.blocked.clear();
        } else {
            t.done_on = None;
        }
        taken.push(t);
    }
    let at = above.and_then(|a| b.tasks.iter().position(|t| t.id == a)).unwrap_or(b.tasks.len());
    b.tasks.splice(at..at, taken);
    Ok(())
}

pub fn move_tasks(b: &mut Board, cal: &Cal, ids: &[i64], stage: Option<i64>, above: Option<i64>, acts: &mut Acts) -> Out<()> {
    let mut all: Vec<i64> = vec![];
    for id in ids {
        live(b, *id)?;
        if !all.contains(id) {
            all.push(*id);
        }
    }
    if let Some(s) = stage {
        stage_place(b, s)?;
    }
    let above = above.filter(|a| !all.contains(a));
    let stage = match above {
        Some(a) => stage.or(live(b, a)?.stage),
        None => stage,
    };
    let was: Vec<usize> = all.iter().map(|id| b.stage_at(b.task(*id).ok().and_then(|t| t.stage))).collect();
    put_in(b, cal, &all, stage, above)?;
    let g = Graph::of(b);
    for (id, was) in all.iter().zip(was) {
        touch(b, *id)?;
        if b.stage_at(b.task(*id)?.stage) <= was {
            continue;
        }
        for p in g.before[id].iter().filter_map(|p| b.task(*p).ok()).filter(|p| !b.done(p)) {
            if !acts.waits.contains(&p.title) {
                acts.waits.push(p.title.clone());
            }
        }
    }
    Ok(())
}

/// One place up or down in its own stage.
pub fn nudge_task(b: &mut Board, id: i64, by: i64) -> Out<()> {
    let stage = live(b, id)?.stage;
    let here: Vec<usize> = b.tasks.iter().enumerate().filter(|(_, t)| t.live() && t.stage == stage).map(|(i, _)| i).collect();
    let at = here.iter().position(|i| b.tasks[*i].id == id).unwrap_or(0);
    if let Some(to) = at.checked_add_signed(by.signum() as isize).filter(|to| *to < here.len()) {
        b.tasks.swap(here[at], here[to]);
    }
    touch(b, id)
}

pub fn archive_tasks(b: &mut Board, cal: &Cal, ids: &[i64]) -> Out<()> {
    for id in ids {
        let t = b.task_mut(*id)?;
        t.archived_on = t.archived_on.or(Some(cal.today));
        touch(b, *id)?;
    }
    Ok(())
}

/// Back to the stage it was in, or to the first when that one is gone.
pub fn restore_tasks(b: &mut Board, ids: &[i64]) -> Out<()> {
    let mut back = vec![];
    for id in ids {
        if b.task(*id)?.live() {
            continue;
        }
        let at = b.tasks.iter().position(|t| t.id == *id).unwrap_or(0);
        let mut t = b.tasks.remove(at);
        (t.archived_on, t.touched) = (None, t.touched || b.sample);
        if t.stage.is_none() {
            (t.stage, t.done_on) = (Some(b.first()), None);
        }
        back.push(t);
    }
    b.tasks.extend(back);
    full(b.live().count(), TASKS, "error.many_tasks")
}

/// Only archived tasks. What came before them now comes before what waited for them.
pub fn delete_tasks(b: &mut Board, ids: &[i64]) -> Out<()> {
    for id in ids {
        let gone = b.task(*id)?;
        if gone.live() {
            return Err(user("error.gone"));
        }
        let through = gone.before.clone();
        for t in b.tasks.iter_mut().filter(|t| t.before.contains(id)) {
            let mut new: Vec<i64> = vec![];
            for p in t.before.iter().flat_map(|p| if p == id { through.clone() } else { vec![*p] }) {
                if !new.contains(&p) {
                    new.push(p);
                }
            }
            t.before = new;
        }
        b.tasks.retain(|t| t.id != *id);
    }
    Ok(())
}

// ---------- checklists ----------

pub fn add_check(b: &mut Board, task: i64, texts: &Value, acts: &mut Acts) -> Out<()> {
    live(b, task)?;
    let texts = check_texts(texts)?;
    if texts.is_empty() {
        return Err(user("error.title_needed"));
    }
    acts.ids.extend(add_checks(b, task, texts)?);
    touch(b, task)
}

/// Runs `work` on the checklist that holds `id`, with the place of it.
pub fn with_check(b: &mut Board, id: i64, work: impl FnOnce(&mut Vec<Check>, usize) -> Out<()>) -> Out<()> {
    let find = |t: &Task| t.checks.iter().position(|c| c.id == id).map(|at| (t.id, at));
    let (task, at) = b.live().find_map(find).ok_or_else(|| user("error.gone"))?;
    work(&mut b.task_mut(task)?.checks, at)?;
    touch(b, task)
}

pub fn set_check(b: &mut Board, id: i64, f: &Value) -> Out<()> {
    with_check(b, id, |all, at| {
        if !f["text"].is_null() {
            all[at].text = needed(line(&f["text"], CHECK_MAX)?, "error.title_needed")?;
        }
        all[at].done = f["done"].as_bool().unwrap_or(all[at].done);
        Ok(())
    })
}

pub fn move_check(b: &mut Board, id: i64, by: i64) -> Out<()> {
    with_check(b, id, |all, at| {
        if let Some(to) = at.checked_add_signed(by.signum() as isize).filter(|to| *to < all.len()) {
            all.swap(at, to);
        }
        Ok(())
    })
}

pub fn delete_check(b: &mut Board, id: i64) -> Out<()> {
    with_check(b, id, |all, at| {
        all.remove(at);
        Ok(())
    })
}

/// What dragging a bar would do. Nothing is saved.
pub fn preview(b: &Board, ctx: &Ctx, id: i64, start: &Value, due: &Value) -> Out<Value> {
    let mut b = b.clone();
    let mut acts = Acts::default();
    set_task(&mut b, &ctx.cal, id, &json!({ "start": start, "due": due }), &mut acts)?;
    let pushed = push(&mut b, &ctx.cal.off, &acts.dated);
    let row = |id: &i64| b.task(*id).map(|t| json!({ "id": t.id, "title": t.title, "start": iso(t.start), "due": iso(t.due) }));
    let t = b.task(id)?;
    Ok(json!({ "start": iso(t.start), "due": iso(t.due), "pushed": pushed.moved.iter().map(row).collect::<Out<Vec<_>>>()?, "notes": pushed.notes(ctx) }))
}
