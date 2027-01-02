//! Work a person wrote down, or that a contract of affreightment asks for with every lifting. With a base its days follow that date.
use crate::cargo::laycan;
use crate::clock;
use crate::doc::{Bad, NAME, NOTE, Ty, clean, rows, text};
use crate::period;
use crate::store::{self, Rec};
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::{self, Connection, Row, params};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{db, now_ms};

const BASES: &[&str] = &["none", "laycan", "delivery", "redelivery"];
const STATES: &[&str] = &["todo", "doing", "done"];

#[derive(Debug, Clone)]
pub struct Task {
    pub id: i64,
    pub contract: Option<i64>,
    pub nom: Option<String>,
    pub name: String,
    pub base: String,
    pub days: Option<i64>,
    pub start_days: Option<i64>,
    pub date: Option<String>,
    pub start: Option<String>,
    pub state: String,
    pub important: bool,
    pub coordinator: String,
    pub note: String,
    pub sample: bool,
}

const TASK: &str = "SELECT id, contract, nom, name, base, days, start_days, date, start, state, important, coordinator, note, sample FROM tasks";

fn task(r: &Row) -> rusqlite::Result<Task> {
    Ok(Task {
        id: r.get(0)?,
        contract: r.get(1)?,
        nom: r.get(2)?,
        name: r.get(3)?,
        base: r.get(4)?,
        days: r.get(5)?,
        start_days: r.get(6)?,
        date: r.get(7)?,
        start: r.get(8)?,
        state: r.get(9)?,
        important: r.get(10)?,
        coordinator: r.get(11)?,
        note: r.get(12)?,
        sample: r.get(13)?,
    })
}

pub fn all(c: &Connection) -> Out<Vec<Task>> {
    Ok(db::all(c, &format!("{TASK} ORDER BY id"), [], task)?)
}

pub fn of(c: &Connection, contract: i64) -> Out<Vec<Task>> {
    Ok(db::all(c, &format!("{TASK} WHERE contract = ?1 ORDER BY id"), [contract], task)?)
}

pub fn get(c: &Connection, id: i64) -> Out<Option<Task>> {
    Ok(db::one(c, &format!("{TASK} WHERE id = ?1"), [id], task)?)
}

/// The day the days of a task count from.
pub fn base_day(base: &str, r: &Rec) -> Option<chrono::NaiveDate> {
    match base {
        "laycan" => laycan(&r.doc).0.map(clock::day_of),
        "delivery" if r.kind == "tc" => period::span(&r.doc).start.map(clock::local_day),
        "redelivery" if r.kind == "tc" => period::span(&r.doc).end.map(clock::local_day),
        _ => None,
    }
}

impl Task {
    /// Deadline and first day. What is finished keeps the days it had.
    pub fn days(&self, r: Option<&Rec>) -> (Option<String>, Option<String>) {
        if self.base == "none" || self.state == "done" {
            return (self.date.clone(), self.start.clone());
        }
        let base = r.and_then(|r| base_day(&self.base, r));
        let on = |n: Option<i64>| base.zip(n).map(|(b, n)| clock::show_day(clock::plus(b, n)));
        (on(self.days), on(self.start_days))
    }

    pub fn json(&self, r: Option<&Rec>) -> Value {
        let (date, start) = self.days(r);
        json!({ "id": self.id, "contract": self.contract, "nom": self.nom, "name": self.name, "base": self.base, "days": self.days, "start_days": self.start_days, "waits": self.base != "none" && date.is_none(),
            "date": date, "start": start, "state": self.state, "important": self.important, "coordinator": self.coordinator, "note": self.note })
    }
}

fn holder(c: &Connection, t: &Task) -> Out<Option<Rec>> {
    t.contract.map_or(Ok(None), |id| store::get(c, id))
}

fn write(c: &Connection, t: &Task) -> Out<i64> {
    c.execute(
        "INSERT INTO tasks (id, contract, nom, name, base, days, start_days, date, start, state, important, coordinator, note, sample, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
         ON CONFLICT (id) DO UPDATE SET contract = excluded.contract, nom = excluded.nom, name = excluded.name, base = excluded.base, days = excluded.days, start_days = excluded.start_days, date = excluded.date,
           start = excluded.start, state = excluded.state, important = excluded.important, coordinator = excluded.coordinator, note = excluded.note, sample = excluded.sample",
        params![(t.id > 0).then_some(t.id), t.contract, t.nom, t.name, t.base, t.days, t.start_days, t.date, t.start, t.state, t.important, t.coordinator, t.note, t.sample, now_ms()],
    )?;
    db::bump(c)?;
    Ok(if t.id > 0 { t.id } else { c.last_insert_rowid() })
}

/// The fields of a task out of what a person or an assistant sent, over what is there.
fn filled(args: &Value, was: Option<&Task>, bad: &mut Vec<Bad>) -> Task {
    let mut pick = |key: &str, ty: Ty, now: Value| if args.get(key).is_some() || was.is_none() { clean(&ty, &args[key], key, bad) } else { now };
    let word = |v: Value| v.as_str().unwrap_or_default().to_string();
    let some = |v: Value| v.as_str().map(String::from);
    let old = was.cloned().unwrap_or(Task {
        id: 0,
        contract: None,
        nom: None,
        name: String::new(),
        base: "none".into(),
        days: None,
        start_days: None,
        date: None,
        start: None,
        state: "todo".into(),
        important: false,
        coordinator: String::new(),
        note: String::new(),
        sample: false,
    });
    Task {
        name: word(pick("name", Ty::Text(NAME), json!(old.name))),
        base: word(pick("base", Ty::One(BASES), json!(old.base))),
        days: pick("days", Ty::Int(-3650, 3650), json!(old.days)).as_i64(),
        start_days: pick("start_days", Ty::Int(-3650, 3650), json!(old.start_days)).as_i64(),
        date: some(pick("date", Ty::Date, json!(old.date))),
        start: some(pick("start", Ty::Date, json!(old.start))),
        state: word(pick("state", Ty::One(STATES), json!(old.state))),
        important: pick("important", Ty::Bool(false), json!(old.important)) == true,
        coordinator: word(pick("coordinator", Ty::Text(NAME), json!(old.coordinator))),
        note: word(pick("note", Ty::Text(NOTE), json!(old.note))),
        contract: if args.get("contract").is_some() { args["contract"].as_i64() } else { old.contract },
        ..old
    }
}

pub fn save(c: &Connection, args: &Value) -> Rpc {
    let was = match args["task"].as_i64() {
        Some(id) => Some(get(c, id)?.ok_or_else(|| user("error.task_gone"))?),
        None => None,
    };
    let mut bad = vec![];
    let mut t = filled(args, was.as_ref(), &mut bad);
    let holder = match t.contract {
        Some(id) => Some(store::need(c, id)?),
        None => None,
    };
    t.sample = holder.as_ref().map_or(t.sample && was.is_some(), |r| r.sample);
    if t.name.is_empty() {
        return Err(user("error.name"));
    }
    // A deadline that follows the start of a laycan takes a first day the same way.
    if t.base != "none" && t.start_days.is_none() && args["start"].as_str().is_some() {
        let base = holder.as_ref().and_then(|r| base_day(&t.base, r));
        t.start_days = base.zip(clock::date(&args["start"])).map(|(b, d)| (d - b).num_days());
    }
    if t.base == "none" {
        (t.days, t.start_days) = (None, None);
        if t.date.is_none() {
            bad.push(Bad::new("date", "need_date"));
        }
    } else {
        if t.days.is_none() {
            bad.push(Bad::new("days", "need_date"));
        }
        if holder.is_none() {
            bad.push(Bad::new("contract", "need_contract"));
        }
    }
    let late = if t.base == "none" { t.date.is_some() && t.start > t.date } else { t.days.is_some() && t.start_days > t.days };
    if late {
        bad.push(Bad::new("start", "start_late"));
    }
    if !bad.is_empty() {
        return Ok(json!({ "bad": bad.iter().map(Bad::json).collect::<Vec<_>>(), "task": null }));
    }
    freeze(&mut t, was.as_ref(), holder.as_ref());
    t.id = write(c, &t)?;
    let undo = match &was {
        Some(old) => json!({ "method": "task.restore", "args": { "task": raw(old) } }),
        None => json!({ "method": "task.delete", "args": { "task": t.id } }),
    };
    Ok(json!({ "task": t.json(holder.as_ref()), "undo": undo }))
}

/// Keeps the days a task had when it was finished, and lets them go when it is open again.
fn freeze(t: &mut Task, was: Option<&Task>, r: Option<&Rec>) {
    if t.base == "none" {
        return;
    }
    if t.state != "done" {
        (t.date, t.start) = (None, None);
    } else if was.is_none_or(|w| w.state != "done" || w.base != t.base || w.days != t.days || w.start_days != t.start_days) {
        t.state = "todo".into();
        (t.date, t.start) = t.days(r);
        t.state = "done".into();
    }
}

pub fn set_state(c: &Connection, id: i64, state: &str) -> Rpc {
    let was = get(c, id)?.ok_or_else(|| user("error.task_gone"))?;
    if !STATES.contains(&state) {
        return Err(user("error.failed"));
    }
    let r = holder(c, &was)?;
    let mut t = Task { state: state.into(), ..was.clone() };
    freeze(&mut t, Some(&was), r.as_ref());
    write(c, &t)?;
    Ok(json!({ "task": t.json(r.as_ref()), "undo": { "method": "task.restore", "args": { "task": raw(&was) } } }))
}

/// A task as it is stored, to put it back.
fn raw(t: &Task) -> Value {
    json!({ "id": t.id, "contract": t.contract, "nom": t.nom, "name": t.name, "base": t.base, "days": t.days, "start_days": t.start_days, "date": t.date, "start": t.start, "state": t.state,
        "important": t.important, "coordinator": t.coordinator, "note": t.note })
}

pub fn delete(c: &Connection, id: i64) -> Rpc {
    let t = get(c, id)?.ok_or_else(|| user("error.task_gone"))?;
    c.execute("DELETE FROM tasks WHERE id = ?1", [id])?;
    db::bump(c)?;
    Ok(json!({ "undo": { "method": "task.restore", "args": { "task": raw(&t) } } }))
}

pub fn restore(c: &Connection, v: &Value) -> Rpc {
    let mut bad = vec![];
    let mut t = filled(v, None, &mut bad);
    t.id = v["id"].as_i64().unwrap_or(0).max(0);
    t.nom = v["nom"].as_str().filter(|n| n.len() <= 40).map(String::from);
    t.contract = v["contract"].as_i64();
    let r = holder(c, &t)?;
    if t.contract.is_some() && r.is_none() {
        return Err(user("error.gone"));
    }
    if t.name.is_empty() || !bad.is_empty() {
        return Err(user("error.failed"));
    }
    t.sample = r.as_ref().is_some_and(|r| r.sample);
    t.id = write(c, &t)?;
    Ok(json!({ "task": t.json(r.as_ref()) }))
}

// ---------- tasks every lifting gets ----------
fn from_nom(nom: &Value, lifting: &Rec) -> Task {
    Task {
        id: 0,
        contract: Some(lifting.id),
        nom: Some(text(nom, "id").into()),
        name: text(nom, "name").into(),
        base: "laycan".into(),
        days: nom["due"].as_i64(),
        start_days: nom["start"].as_i64(),
        date: None,
        start: None,
        state: "todo".into(),
        important: nom["important"] == true,
        coordinator: String::new(),
        note: text(nom, "note").into(),
        sample: lifting.sample,
    }
}

/// Gives a new lifting its tasks.
pub fn nominate(c: &Connection, coa: &Value, lifting: &Rec) -> Out<()> {
    for nom in rows(coa, "noms").iter().filter(|n| !text(n, "name").is_empty()) {
        write(c, &from_nom(nom, lifting))?;
    }
    Ok(())
}

/// Brings the open tasks of the liftings in line with the rows of their contract that changed.
pub fn follow(c: &Connection, was: &Value, now: &Value, lifts: &[Rec]) -> Out<()> {
    let gone = rows(was, "noms").iter().filter(|n| crate::doc::find(now, "noms", text(n, "id")).is_none());
    for nom in gone {
        c.execute("DELETE FROM tasks WHERE nom = ?1 AND state <> 'done' AND contract IN (SELECT id FROM contracts WHERE coa = ?2)", params![text(nom, "id"), lifts.first().and_then(|l| l.coa)])?;
    }
    for nom in rows(now, "noms").iter().filter(|n| !text(n, "name").is_empty() && crate::doc::find(was, "noms", text(n, "id")) != Some(n)) {
        for lifting in lifts.iter().filter(|l| !l.dead()) {
            let there = of(c, lifting.id)?.into_iter().find(|t| t.nom.as_deref() == nom["id"].as_str());
            let new = from_nom(nom, lifting);
            match there {
                Some(t) if t.state == "done" => {}
                Some(t) => {
                    write(c, &Task { id: t.id, state: t.state, coordinator: t.coordinator, ..new })?;
                }
                None => {
                    write(c, &new)?;
                }
            }
        }
    }
    Ok(())
}
