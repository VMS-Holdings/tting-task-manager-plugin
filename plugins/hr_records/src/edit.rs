//! Every change to what is saved. Each one is written, read back and checked against all the rules before it is kept.
use crate::app::App;
use crate::book::{Attrs, Book, COMPANY, Kind, LEAVES, Move, Org, Person, Problem, Ref, Set};
use crate::day::{self, Day};
use crate::rpc::{Out, Rpc, s, user};
use crate::words::{Diff, Say};
use crate::{db, state};
use chrono::Datelike;
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::collections::{BTreeSet, HashMap, HashSet};

pub const NAME_MAX: usize = 40;
pub const TITLE_MAX: usize = 80;
pub const NOTE_MAX: usize = 500;
const LABELS_MAX: usize = 10;

// ---------- answers ----------

pub fn blocked(problems: &[Problem]) -> Value {
    json!({ "ok": false, "problems": problems.iter().map(Problem::json).collect::<Vec<_>>() })
}

pub fn problem(code: &'static str, by: Ref, vars: Vec<(&'static str, String)>) -> Problem {
    Problem { code, by, vars, fix: None }
}

fn long(field: &'static str, text: &str, max: usize, by: Ref, out: &mut Vec<Problem>) {
    if text.chars().count() > max {
        out.push(problem("too_long", by, vec![("field", field.into()), ("n", max.to_string())]));
    }
}

/// The title and the note of a batch. It is about no row, so nobody is to blame.
pub fn heading(title: &str, note: &str) -> Vec<Value> {
    let mut out = vec![];
    long("title", title, TITLE_MAX, Ref::Org(COMPANY), &mut out);
    long("note", note, NOTE_MAX, Ref::Org(COMPANY), &mut out);
    out.iter().map(|p| with(p.json(), "by", Value::Null)).collect()
}

pub fn with(mut v: Value, key: &str, value: Value) -> Value {
    v[key] = value;
    v
}

pub fn labels(v: &Value) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for l in v.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::trim) {
        if !l.is_empty() && out.len() < LABELS_MAX && !out.iter().any(|x| x == l) {
            out.push(l.into());
        }
    }
    out
}

/// What one person or move breaks by itself, without looking at the others.
pub fn person_alone(p: &Person) -> Vec<Problem> {
    let (by, mut out) = (Ref::Hire(p.id), vec![]);
    if p.name.is_empty() {
        out.push(problem("name_missing", by, vec![]));
    }
    let number = p.number.as_deref().unwrap_or_default();
    for (f, text, max) in [("name", p.name.as_str(), NAME_MAX), ("number", number, 20), ("email", &p.email, 120), ("phone", &p.phone, 40), ("memo", &p.memo, 2000)] {
        long(f, text, max, by, &mut out);
    }
    attrs_alone([Some(&p.base.post), Some(&p.base.rank), Some(&p.base.job)], by, &mut out);
    p.labels.iter().for_each(|l| long("labels", l, 20, by, &mut out));
    if !p.email.is_empty() && !p.email.contains('@') {
        out.push(problem("email_bad", by, vec![]));
    }
    out
}

fn attrs_alone(values: [Option<&String>; 3], by: Ref, out: &mut Vec<Problem>) {
    for (f, v) in ["post", "rank", "job"].into_iter().zip(values) {
        v.into_iter().for_each(|v| long(f, v, NAME_MAX, by, out));
    }
}

pub fn move_alone(m: &Move) -> Vec<Problem> {
    let (by, mut out) = (Ref::Move(m.id), vec![]);
    if m.kind == Kind::Change && m.set == Set::default() {
        out.push(problem("nothing", by, vec![]));
    }
    if m.kind == Kind::Note && m.title.is_empty() {
        out.push(problem("title_missing", by, vec![]));
    }
    for (f, text, max) in [("reason", &m.reason, 200), ("note_title", &m.title, TITLE_MAX), ("note_body", &m.body, NOTE_MAX)] {
        long(f, text, max, by, &mut out);
    }
    attrs_alone([m.set.post.as_ref(), m.set.rank.as_ref(), m.set.job.as_ref()], by, &mut out);
    m.labels.iter().for_each(|l| long("labels", l, 20, by, &mut out));
    out
}

pub fn leave_kind(v: &Value) -> String {
    v.as_str().filter(|l| LEAVES.contains(l)).unwrap_or("other").into()
}

/// A day a person wrote. `Err` is the problem to show.
pub fn read_day(v: &Value, by: Ref) -> Result<Option<Day>, Problem> {
    match v.as_str().unwrap_or_default().trim() {
        "" => Ok(None),
        d => day::read(d).map(Some).ok_or_else(|| problem("date_bad", by, vec![("text", d.into())])),
    }
}

/// Puts the keys of `patch` into a person. A key that is not there does not change.
pub fn fill(p: &mut Person, patch: &Value) -> Vec<Problem> {
    let mut out = vec![];
    let text = |k: &str| patch.get(k).map(|v| v.as_str().unwrap_or_default().trim().to_string());
    if let Some(v) = text("name") {
        p.name = v;
    }
    if let Some(v) = text("number") {
        p.number = Some(v).filter(|v| !v.is_empty());
    }
    for (k, to) in [("email", &mut p.email), ("phone", &mut p.phone), ("memo", &mut p.memo)] {
        if let Some(v) = text(k) {
            *to = v;
        }
    }
    let by = Ref::Hire(p.id);
    for (k, to) in [("probation", &mut p.probation), ("contract", &mut p.contract)] {
        if let Some(v) = patch.get(k) {
            read_day(v, by).map_or_else(|e| out.push(e), |d| *to = d);
        }
    }
    if let Some(v) = patch.get("joined") {
        read_day(v, by).map_or_else(|e| out.push(e), |d| p.joined = d.unwrap_or(p.joined));
    }
    out
}

/// What `fill` changed. Days stay `YYYY-MM-DD`.
pub fn info_diffs(a: &Person, b: &Person) -> Vec<Diff> {
    let d = |d: Option<Day>| d.map(day::write).unwrap_or_default();
    [
        ("name", a.name.clone(), b.name.clone()),
        ("number", a.number.clone().unwrap_or_default(), b.number.clone().unwrap_or_default()),
        ("joined", day::write(a.joined), day::write(b.joined)),
        ("email", a.email.clone(), b.email.clone()),
        ("phone", a.phone.clone(), b.phone.clone()),
        ("probation", d(a.probation), d(b.probation)),
        ("contract", d(a.contract), d(b.contract)),
        ("memo", a.memo.clone(), b.memo.clone()),
    ]
    .into_iter()
    .filter(|(_, from, to)| from != to)
    .map(|(f, from, to)| Diff { f, from, to })
    .collect()
}

// ---------- rows ----------

pub fn put_org(c: &Connection, o: &Org) -> Out<i64> {
    c.prepare_cached("INSERT INTO orgs (name, parent, about, starts, ends, pos, batch, sample) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)")?
        .execute((&o.name, o.parent, &o.about, o.starts.map(day::write), o.ends.map(day::write), o.pos, o.batch, o.sample))?;
    Ok(c.last_insert_rowid())
}

fn save_org(c: &Connection, o: &Org) -> Out<()> {
    c.prepare_cached("UPDATE orgs SET name = ?2, parent = ?3, about = ?4, starts = ?5, ends = ?6, pos = ?7 WHERE id = ?1")?
        .execute((o.id, &o.name, o.parent, &o.about, o.starts.map(day::write), o.ends.map(day::write), o.pos))?;
    Ok(())
}

pub fn put_batch(c: &Connection, title: &str, note: &str, at: i64, sample: bool) -> Out<i64> {
    c.prepare_cached("INSERT INTO batches (title, note, at, sample) VALUES (?1, ?2, ?3, ?4)")?.execute((title, note, at, sample))?;
    Ok(c.last_insert_rowid())
}

pub fn put_person(c: &Connection, p: &Person) -> Out<i64> {
    let (probation, contract) = (p.probation.map(day::write), p.contract.map(day::write));
    c.prepare_cached("INSERT INTO people (name, number, joined, base, email, phone, probation, contract, memo, labels, quote, batch, sample) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)")?
        .execute((&p.name, &p.number, day::write(p.joined), p.base.json().to_string(), &p.email, &p.phone, probation, contract, &p.memo, json!(p.labels).to_string(), &p.quote, p.batch, p.sample))?;
    Ok(c.last_insert_rowid())
}

pub fn save_person(c: &Connection, p: &Person) -> Out<()> {
    let (probation, contract) = (p.probation.map(day::write), p.contract.map(day::write));
    c.prepare_cached("UPDATE people SET name = ?2, number = ?3, joined = ?4, base = ?5, email = ?6, phone = ?7, probation = ?8, contract = ?9, memo = ?10, labels = ?11, edited = ?12 WHERE id = ?1")?
        .execute((p.id, &p.name, &p.number, day::write(p.joined), p.base.json().to_string(), &p.email, &p.phone, probation, contract, &p.memo, json!(p.labels).to_string(), p.edited))?;
    Ok(())
}

/// Two people may swap numbers, so all of them are let go first.
pub fn save_people(c: &Connection, people: &[&Person]) -> Out<()> {
    for p in people {
        c.prepare_cached("UPDATE people SET number = NULL WHERE id = ?1")?.execute([p.id])?;
    }
    people.iter().try_for_each(|p| save_person(c, p))
}

pub fn put_move(c: &Connection, m: &Move) -> Out<i64> {
    c.prepare_cached("INSERT INTO moves (batch, person, kind, date, changed, leave, until, reason, title, body, labels, quote) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)")?
        .execute((m.batch, m.person, m.kind.id(), day::write(m.date), m.set.json().to_string(), &m.leave, m.until.map(day::write), &m.reason, &m.title, &m.body, json!(m.labels).to_string(), &m.quote))?;
    Ok(c.last_insert_rowid())
}

pub fn save_move(c: &Connection, m: &Move) -> Out<()> {
    c.prepare_cached("UPDATE moves SET date = ?2, changed = ?3, leave = ?4, until = ?5, reason = ?6, title = ?7, body = ?8, labels = ?9, edited = ?10 WHERE id = ?1")?
        .execute((m.id, day::write(m.date), m.set.json().to_string(), &m.leave, m.until.map(day::write), &m.reason, &m.title, &m.body, json!(m.labels).to_string(), m.edited))?;
    Ok(())
}

pub fn drop_person(c: &Connection, id: i64) -> Out<()> {
    c.prepare_cached("DELETE FROM moves WHERE person = ?1")?.execute([id])?;
    c.prepare_cached("DELETE FROM people WHERE id = ?1")?.execute([id])?;
    Ok(())
}

/// Batches that hold nothing any more.
pub fn sweep(c: &Connection) -> Out<()> {
    c.execute("DELETE FROM batches WHERE info = '[]' AND id NOT IN (SELECT batch FROM moves) AND id NOT IN (SELECT batch FROM people WHERE batch IS NOT NULL)", [])?;
    Ok(())
}

/// The smallest number of the year that nobody has: `HR2026002`. None after 999.
pub struct Numbers {
    prefix: String,
    used: HashSet<String>,
    next: HashMap<i32, u32>,
}

impl Numbers {
    pub fn new(prefix: &str, used: impl Iterator<Item = String>) -> Self {
        Numbers { prefix: prefix.into(), used: used.collect(), next: HashMap::new() }
    }

    pub fn give(&mut self, joined: Day) -> Option<String> {
        let next = self.next.entry(joined.year()).or_insert(1);
        while *next <= 999 {
            let number = format!("{}{}{:03}", self.prefix, joined.year(), *next);
            *next += 1;
            if self.used.insert(number.clone()) {
                return Some(number);
            }
        }
        None
    }
}

// ---------- what a change does ----------

/// Days on which a move shows in the list or the chart.
fn shows(m: &Move) -> Vec<Day> {
    match m.kind {
        Kind::Exit => vec![day::plus(m.date, 1)],
        Kind::Leave => [m.date].into_iter().chain(m.until.map(|u| day::plus(u, 1))).collect(),
        Kind::Change | Kind::Return => vec![m.date],
        Kind::Note => vec![],
    }
}

/// People touched by a change, and the days to look at.
#[derive(Default)]
struct Touched {
    days: Vec<(i64, BTreeSet<Day>)>,
    edited: HashSet<i64>,
    /// A move put on another day: the text of both days.
    moved: Option<Diff>,
}

impl Touched {
    fn add(&mut self, person: i64, days: impl IntoIterator<Item = Day>) {
        match self.days.iter_mut().find(|(p, _)| *p == person) {
            Some((_, all)) => all.extend(days),
            None => self.days.push((person, days.into_iter().collect())),
        }
    }

    /// For each person the first of those days, or today, on which something differs.
    fn effects(&self, say: &Say, old: &Book, new: &Book) -> Value {
        let today = day::today();
        let (mut effects, mut later) = (vec![], 0);
        for (id, days) in &self.days {
            let (Some(a), Some(b)) = (old.person(*id), new.person(*id)) else { continue };
            let mut diffs: Vec<Diff> = self.moved.iter().cloned().chain(info_diffs(a, b)).collect();
            let on = |d: &Day| {
                let mut out = say.attrs(new, &old.attrs(a, *d), &new.attrs(b, *d));
                let (from, to) = (say.status(&old.status(a, *d)), say.status(&new.status(b, *d)));
                if from != to {
                    out.push(Diff { f: "status", from, to });
                }
                out
            };
            // Between the two days of a moved one the change only looks undone.
            let now = self.moved.is_none().then_some(&today);
            diffs.extend(days.iter().chain(now).map(on).find(|d| !d.is_empty()).unwrap_or_default());
            if !diffs.is_empty() {
                effects.push(json!({ "name": b.name, "diffs": state::list(&diffs) }));
            }
            let stays = |m: &&Move| !self.edited.contains(&m.id) && old.get(m.id).is_some_and(|x| !x.canceled);
            later += new.live(*id).filter(stays).filter(|m| say.diffs(old, m) != say.diffs(new, m)).count();
        }
        json!({ "effects": effects, "later": later, "people": 0, "orgs": 0, "moves": 0 })
    }
}

/// Reads everything again and checks it. `Err` is the answer to give instead.
fn verify(app: &App, c: &Connection, fresh: &HashSet<Ref>) -> Out<Result<Book, Vec<Problem>>> {
    let book = app.book(c)?;
    let problems = book.check(fresh);
    Ok(if problems.is_empty() { Ok(book) } else { Err(problems) })
}

fn done(mut effects: Value) -> Value {
    effects["ok"] = json!(true);
    effects
}

fn dry(args: &Value) -> bool {
    args["dry"] == json!(true)
}

// ---------- one move ----------

/// `set` is laid over what is there, then the keys of `unset` are taken out.
fn patched(set: &Value, patch: &Value) -> Set {
    let mut m = set.as_object().cloned().unwrap_or_default();
    m.extend(Set::of(&patch["set"]).json().as_object().cloned().unwrap_or_default());
    for k in patch["unset"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        m.remove(k);
    }
    Set::of(&Value::Object(m))
}

/// An org in `set` that is not there.
fn org_gone(book: &Book, set: &Value) -> bool {
    set["org"].as_i64().is_some_and(|o| book.org(o).is_none())
}

pub fn one(app: &App, args: &Value) -> Rpc {
    let (say, patch) = (app.say(), &args["patch"]);
    let id = Ref::of(&s(args, "id")).ok_or(user("error.gone"))?;
    app.change(dry(args), |c| {
        let old = app.book(c)?;
        if org_gone(&old, &patch["set"]) {
            return Err(user("error.gone"));
        }
        let given = if patch.get("date").is_some() { read_day(&patch["date"], id) } else { Ok(None) };
        let given = match given {
            Ok(d) => d,
            Err(p) => return Ok(blocked(&[p])),
        };
        if patch.get("date").is_some() && given.is_none() {
            return Ok(blocked(&[problem("date_missing", id, vec![])]));
        }
        let mut touched = Touched::default();
        let mut problems;
        let mut fresh = HashSet::from([id]);
        match id {
            Ref::Hire(p) => {
                let was = old.person(p).ok_or(user("error.gone"))?;
                let mut now = was.clone();
                now.joined = given.unwrap_or(now.joined);
                now.base = Attrs::default();
                patched(&was.base.json(), patch).apply(&mut now.base);
                if patch.get("labels").is_some() {
                    now.labels = labels(&patch["labels"]);
                }
                now.edited |= now != *was;
                problems = person_alone(&now);
                touched.add(p, [was.joined, now.joined]);
                save_person(c, &now)?;
            }
            Ref::Move(m) => {
                let was = old.get(m).filter(|m| !m.canceled).ok_or(user("error.gone"))?;
                let mut now = was.clone();
                now.date = given.unwrap_or(now.date);
                if now.kind == Kind::Change {
                    now.set = patched(&was.set.json(), patch);
                    if now.set.org != was.set.org {
                        now.set.settle(&old.around(&now).0);
                    }
                }
                problems = vec![];
                if now.kind == Kind::Leave {
                    if patch.get("leave").is_some() {
                        now.leave = leave_kind(&patch["leave"]);
                    }
                    if let Some(v) = patch.get("until") {
                        read_day(v, id).map_or_else(|e| problems.push(e), |d| now.until = d);
                    }
                }
                for (k, to) in [("reason", &mut now.reason), ("title", &mut now.title), ("body", &mut now.body)] {
                    if patch.get(k).is_some() {
                        *to = s(patch, k);
                    }
                }
                if patch.get("labels").is_some() {
                    now.labels = labels(&patch["labels"]);
                }
                now.edited |= now != *was;
                problems.extend(move_alone(&now));
                if now.date == was.date {
                    touched.add(now.person, shows(was).into_iter().chain(shows(&now)));
                } else {
                    touched.add(now.person, shows(if now.date > was.date { &now } else { was }));
                    touched.moved = Some(Diff { f: "date", from: day::long(&say.lang, was.date), to: day::long(&say.lang, now.date) });
                }
                touched.edited.insert(m);
                // A saved change that no longer changes anything can still get a label.
                if (now.date, &now.set, now.until) == (was.date, &was.set, was.until) {
                    fresh.clear();
                }
                save_move(c, &now)?;
            }
            Ref::Org(_) => return Err(user("error.gone")),
        }
        if !problems.is_empty() {
            return Ok(blocked(&problems));
        }
        Ok(match verify(app, c, &fresh)? {
            Ok(new) => done(touched.effects(&say, &old, &new)),
            Err(problems) => blocked(&problems),
        })
    })
}

// ---------- taking back ----------

/// A leave takes the return that ended it along.
fn return_of(book: &Book, leave: &Move) -> Option<i64> {
    let after = book.live(leave.person).skip_while(|m| m.id != leave.id).skip(1);
    after.take_while(|m| m.kind != Kind::Leave).find(|m| m.kind == Kind::Return).map(|m| m.id)
}

pub fn cancel(app: &App, args: &Value) -> Rpc {
    let say = app.say();
    app.change(dry(args), |c| {
        let old = app.book(c)?;
        let (mut moves, mut people, mut orgs) = (BTreeSet::new(), BTreeSet::new(), vec![]);
        let mut infos: Vec<Person> = vec![];
        let mut touched = Touched::default();
        if let Some(id) = args["batch"].as_i64() {
            let batch = old.batch(id).ok_or(user("error.gone"))?;
            moves.extend(old.moves.iter().filter(|m| m.batch == id && !m.canceled).map(|m| m.id));
            people.extend(old.people.iter().filter(|p| p.batch == Some(id)).map(|p| p.id));
            orgs = state::top_down(&old).into_iter().filter(|o| o.batch == Some(id)).map(|o| o.id).collect();
            let problems = held(&old, id, &people, &orgs);
            if !problems.is_empty() {
                return Ok(blocked(&problems));
            }
            for i in batch.info.as_array().into_iter().flatten() {
                let Some(p) = i["person"].as_i64().and_then(|p| old.person(p)).filter(|p| !people.contains(&p.id)) else { continue };
                infos.push(put_back(p, i));
                touched.add(p.id, [p.joined]);
            }
            c.execute("UPDATE batches SET info = '[]' WHERE id = ?1", [id])?;
        } else {
            for r in args["ids"].as_array().into_iter().flatten() {
                match r.as_str().and_then(Ref::of) {
                    Some(Ref::Move(m)) if old.get(m).is_some_and(|m| !m.canceled) => _ = moves.insert(m),
                    Some(Ref::Hire(p)) if old.person(p).is_some() => _ = people.insert(p),
                    _ => return Err(user("error.gone")),
                }
            }
            if moves.is_empty() && people.is_empty() {
                return Err(user("error.need"));
            }
        }
        let asked = moves.len();
        let returns: Vec<i64> = moves.iter().filter_map(|m| old.get(*m)).filter(|m| m.kind == Kind::Leave).filter_map(|m| return_of(&old, m)).collect();
        moves.extend(returns);
        let mut along = moves.len() - asked;
        for m in moves.iter().filter_map(|m| old.get(*m)) {
            touched.add(m.person, shows(m));
            c.prepare_cached("UPDATE moves SET canceled = 1 WHERE id = ?1")?.execute([m.id])?;
        }
        for p in &people {
            along += old.live(*p).filter(|m| !moves.contains(&m.id)).count();
            drop_person(c, *p)?;
        }
        // Someone else may have got the old number since.
        for n in 0..infos.len() {
            let taken = old.people.iter().any(|x| x.number.is_some() && x.number == infos[n].number && !people.contains(&x.id) && !infos.iter().any(|i| i.id == x.id));
            if taken {
                infos[n].number = old.person(infos[n].id).and_then(|p| p.number.clone());
            }
        }
        save_people(c, &infos.iter().collect::<Vec<_>>())?;
        for o in orgs.iter().rev() {
            c.execute("DELETE FROM orgs WHERE id = ?1", [o])?;
        }
        sweep(c)?;
        Ok(match verify(app, c, &HashSet::new())? {
            Ok(new) => {
                let mut out = done(touched.effects(&say, &old, &new));
                (out["people"], out["orgs"], out["moves"]) = (json!(people.len()), json!(orgs.len()), json!(along));
                out
            }
            Err(problems) => blocked(&problems),
        })
    })
}

/// What keeps a batch from being taken back: others that hang on the people and orgs it made.
fn held(book: &Book, batch: i64, people: &BTreeSet<i64>, orgs: &[i64]) -> Vec<Problem> {
    let mut out = vec![];
    for p in people {
        for m in book.live(*p).filter(|m| m.batch != batch) {
            let name = book.person(*p).map(|p| p.name.clone()).unwrap_or_default();
            out.push(problem("batch_later", Ref::Move(m.id), vec![("name", name), ("date", day::write(m.date))]));
        }
    }
    for o in orgs {
        let hired = book.people.iter().any(|p| p.base.org == Some(*o) && !people.contains(&p.id));
        let moved = book.moves.iter().any(|m| !m.canceled && m.batch != batch && m.set.org == Some(Some(*o)));
        if hired || moved || book.children(*o).any(|x| !orgs.contains(&x.id)) {
            out.push(problem("batch_org", Ref::Org(*o), vec![("org", book.org(*o).map(|o| o.name.clone()).unwrap_or_default())]));
        }
    }
    out
}

/// Gives a person the values from before a batch, but not over what was changed after it.
fn put_back(p: &Person, info: &Value) -> Person {
    let mut now = p.clone();
    let mut patch = Map::new();
    let have = info_of(p);
    for (k, after) in info["after"].as_object().into_iter().flatten() {
        if have[k] == *after {
            patch.insert(k.clone(), info["before"][k].clone());
        }
    }
    fill(&mut now, &Value::Object(patch));
    now
}

/// The fields `batches.info` keeps.
pub fn info_of(p: &Person) -> Value {
    json!({ "name": p.name, "number": p.number.clone().unwrap_or_default(), "email": p.email, "phone": p.phone, "joined": day::write(p.joined),
            "probation": p.probation.map(day::write).unwrap_or_default(), "contract": p.contract.map(day::write).unwrap_or_default() })
}

/// What is left out stays, so the title a tool changed is not put back by someone who changed the note.
pub fn batch(app: &App, args: &Value) -> Rpc {
    let given = |k: &str| args[k].is_string().then(|| s(args, k));
    let (title, note) = (given("title"), given("note"));
    if title.as_deref() == Some("") {
        return Err(user("error.need"));
    }
    let problems = heading(title.as_deref().unwrap_or_default(), note.as_deref().unwrap_or_default());
    if !problems.is_empty() {
        return Ok(json!({ "ok": false, "problems": problems }));
    }
    app.change(dry(args), |c| {
        let id = args["id"].as_i64().ok_or(user("error.gone"))?;
        match c.execute("UPDATE batches SET title = coalesce(?2, title), note = coalesce(?3, note) WHERE id = ?1", (id, title, note))? {
            0 => Err(user("error.gone")),
            _ => Ok(done(Touched::default().effects(&app.say(), &Book::default(), &Book::default()))),
        }
    })
}

// ---------- people ----------

pub fn person(app: &App, args: &Value) -> Rpc {
    let (say, patch) = (app.say(), &args["patch"]);
    if ["name", "joined"].iter().any(|k| patch.get(k).is_some() && s(patch, k).is_empty()) {
        return Err(user("error.need"));
    }
    app.change(dry(args), |c| {
        let old = app.book(c)?;
        let (mut wish, id) = (old.clone(), args["id"].as_i64().unwrap_or_default());
        let was = old.person(id).ok_or(user("error.gone"))?;
        let mut now = was.clone();
        let mut problems = fill(&mut now, patch);
        problems.extend(person_alone(&now));
        now.edited |= now.joined != was.joined;
        // The storage would refuse a number twice, without saying whose it is.
        wish.people.iter_mut().filter(|p| p.id == id).for_each(|p| p.clone_from(&now));
        let fresh = HashSet::from([Ref::Hire(id)]);
        problems.extend(wish.check(&fresh));
        if !problems.is_empty() {
            return Ok(blocked(&problems));
        }
        save_person(c, &now)?;
        let mut touched = Touched::default();
        touched.add(id, [was.joined, now.joined]);
        Ok(match verify(app, c, &fresh)? {
            Ok(new) => done(touched.effects(&say, &old, &new)),
            Err(problems) => blocked(&problems),
        })
    })
}

pub fn person_delete(app: &App, args: &Value) -> Rpc {
    let id = args["id"].as_i64().ok_or(user("error.gone"))?;
    cancel(app, &json!({ "ids": [Ref::Hire(id).id()], "dry": args["dry"] }))
}

// ---------- orgs ----------

/// Lays `args` over an org. `Err` is what a person has to correct.
fn org_fill(o: &mut Org, args: &Value) -> Vec<Problem> {
    let (by, mut out) = (Ref::Org(o.id), vec![]);
    for (k, to) in [("name", &mut o.name), ("about", &mut o.about)] {
        if args.get(k).is_some() {
            *to = s(args, k);
        }
    }
    for (k, to) in [("starts", &mut o.starts), ("ends", &mut o.ends)] {
        if let Some(v) = args.get(k) {
            read_day(v, by).map_or_else(|e| out.push(e), |d| *to = d);
        }
    }
    long("name", &o.name, NAME_MAX, by, &mut out);
    long("about", &o.about, 200, by, &mut out);
    out
}

fn last_place(book: &Book, parent: i64) -> i64 {
    book.children(parent).map(|o| o.pos + 1).max().unwrap_or(0)
}

pub fn org_add(app: &App, args: &Value) -> Rpc {
    if s(args, "name").is_empty() {
        return Err(user("error.need"));
    }
    app.change(dry(args), |c| {
        let book = app.book(c)?;
        let parent = args["parent"].as_i64().unwrap_or(COMPANY);
        book.org(parent).ok_or(user("error.gone"))?;
        let mut o = Org { id: 0, name: String::new(), parent: Some(parent), about: String::new(), starts: None, ends: None, pos: last_place(&book, parent), batch: None, sample: false };
        let problems = org_fill(&mut o, args);
        if !problems.is_empty() {
            return Ok(blocked(&problems));
        }
        let id = put_org(c, &o)?;
        Ok(match verify(app, c, &HashSet::from([Ref::Org(id)]))? {
            Ok(_) => json!({ "ok": true, "id": id }),
            Err(problems) => blocked(&problems),
        })
    })
}

pub fn org(app: &App, args: &Value) -> Rpc {
    let patch = &args["patch"];
    if patch.get("name").is_some() && s(patch, "name").is_empty() {
        return Err(user("error.need"));
    }
    app.change(dry(args), |c| {
        let old = app.book(c)?;
        let mut o = args["id"].as_i64().and_then(|o| old.org(o)).ok_or(user("error.gone"))?.clone();
        let company = o.id == COMPANY;
        if company && ["parent", "starts", "ends"].iter().any(|k| !patch[k].is_null()) {
            return Err(user("error.failed"));
        }
        if let Some(up) = patch["parent"].as_i64().filter(|up| Some(*up) != o.parent) {
            old.org(up).ok_or(user("error.gone"))?;
            (o.parent, o.pos) = (Some(up), last_place(&old, up));
        }
        let problems = org_fill(&mut o, patch);
        if !problems.is_empty() {
            return Ok(blocked(&problems));
        }
        // The default name of the company is not saved: it follows the app's language.
        if company && patch.get("name").is_none() {
            o.name = db::one(c, "SELECT name FROM orgs WHERE id = 1", [], |r| r.get(0))?.unwrap_or_default();
        }
        save_org(c, &o)?;
        Ok(match verify(app, c, &HashSet::from([Ref::Org(o.id)]))? {
            Ok(new) => done(Touched::default().effects(&app.say(), &old, &new)),
            Err(problems) => {
                let mut out = blocked(&problems);
                if problems.iter().any(|p| p.code == "org_people_after") {
                    let after = |p: &&Person| old.spans(p).iter().any(|s| s.attrs.org == Some(o.id) && s.to.is_none_or(|t| o.ends.is_some_and(|e| t > e)));
                    out["people"] = old.people.iter().filter(after).map(|p| json!({ "id": p.id, "name": p.name })).collect();
                }
                out
            }
        })
    })
}

pub fn org_shift(app: &App, args: &Value) -> Rpc {
    app.change(dry(args), |c| {
        let book = app.book(c)?;
        let o = args["id"].as_i64().and_then(|o| book.org(o)).ok_or(user("error.gone"))?;
        let Some(up) = o.parent else { return Ok(json!({ "ok": true })) };
        let mut row: Vec<i64> = book.children(up).map(|x| x.id).collect();
        let at = row.iter().position(|x| *x == o.id).unwrap_or(0);
        let to = if args["by"].as_i64().unwrap_or(1) < 0 { at.saturating_sub(1) } else { (at + 1).min(row.len() - 1) };
        row.swap(at, to);
        for (pos, id) in row.iter().enumerate() {
            c.execute("UPDATE orgs SET pos = ?2 WHERE id = ?1", (id, pos as i64))?;
        }
        Ok(json!({ "ok": true }))
    })
}

pub fn org_delete(app: &App, args: &Value) -> Rpc {
    app.change(dry(args), |c| {
        let book = app.book(c)?;
        let id = args["id"].as_i64().filter(|o| book.org(*o).is_some()).ok_or(user("error.gone"))?;
        if id == COMPANY || book.used(id) || book.children(id).next().is_some() {
            return Ok(json!({ "ok": false, "problems": [], "used": true }));
        }
        c.execute("DELETE FROM orgs WHERE id = ?1", [id])?;
        Ok(json!({ "ok": true, "effects": [], "later": 0, "people": 0, "orgs": 1, "moves": 0 }))
    })
}

// ---------- settings ----------

pub fn settings(app: &App, args: &Value) -> Rpc {
    let prefix = args["prefix"].as_str().map(str::trim);
    if prefix.is_some_and(|p| p.len() > 10 || !p.chars().all(|c| c.is_ascii_alphanumeric())) {
        return Err(user("error.number"));
    }
    if let Some(name) = args["company"].as_str() {
        let mut problems = vec![];
        long("name", name.trim(), NAME_MAX, Ref::Org(COMPANY), &mut problems);
        if !problems.is_empty() {
            return Ok(blocked(&problems));
        }
    }
    app.write(|c| {
        if let Some(name) = args["company"].as_str() {
            c.execute("UPDATE orgs SET name = ?1 WHERE id = 1", [name.trim()])?;
        }
        if let Some(on) = args["auto"].as_bool() {
            db::put_setting(c, "auto", &json!(on))?;
        }
        if let Some(p) = prefix {
            db::put_setting(c, "prefix", &json!(p))?;
        }
        Ok(json!({}))
    })
}
