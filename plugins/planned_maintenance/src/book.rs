//! Everything the lists are counted from, read once and kept until something is saved or the day changes.
//! Due days are never saved: they are counted while this is made.
use crate::app::{App, Env};
use crate::calc::{self, Base, Date, Due, Facts, Interval, Reading, Stay, Unit, Warn};
use crate::db::{all, one, setting};
use crate::rpc::{Out, lock};
use crate::store;
use rusqlite::{Connection, Row, TransactionBehavior};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone)]
pub struct Settings {
    pub me: String,
    pub approve_moves: bool,
    /// None: no limit.
    pub max_moves: Option<i64>,
    pub currency: String,
    pub notify: bool,
    pub notify_at: String,
}

impl Settings {
    pub fn read(c: &Connection, e: &Env) -> Out<Self> {
        let kept = setting(c, "settings")?;
        let usual = match e.lang.as_str() {
            "ko" => "KRW",
            "ja" => "JPY",
            "zh-Hans" => "CNY",
            "es" | "fr" => "EUR",
            "pt-BR" => "BRL",
            _ => "USD",
        };
        Ok(Settings {
            me: store::me(c, e)?,
            approve_moves: kept["approve_moves"] != false,
            max_moves: kept.get("max_moves").map_or(Some(3), Value::as_i64),
            currency: kept["currency"].as_str().unwrap_or(usual).into(),
            notify: kept["notify"] != false,
            notify_at: kept["notify_at"].as_str().unwrap_or("09:00").into(),
        })
    }

    pub fn json(&self) -> Value {
        json!({ "me": self.me, "approve_moves": self.approve_moves, "max_moves": self.max_moves, "currency": self.currency, "notify": self.notify, "notify_at": self.notify_at })
    }
}

pub struct Rank {
    pub id: i64,
    pub abbr: String,
    pub name: String,
    pub dept: Option<i64>,
}

pub struct Vessel {
    pub id: i64,
    pub no: i64,
    pub name: String,
    pub kind: String,
    pub team: String,
    pub photo: Option<String>,
    pub budget: Option<f64>,
    pub sample: bool,
    pub rev: i64,
}

pub struct Part {
    pub id: i64,
    pub vessel: Option<i64>,
    pub parent: Option<i64>,
    pub name: String,
    pub ord: i64,
    pub fleet_id: Option<i64>,
    pub critical: bool,
    pub class: bool,
    pub class_code: String,
    pub location: String,
    pub maker: String,
    pub serial: String,
    pub counter: bool,
    pub condition: String,
    pub condition_on: Option<Date>,
    pub sample: bool,
    pub rev: i64,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Flags {
    pub critical: bool,
    pub class: bool,
    pub safety: bool,
    pub env: bool,
    pub approval: bool,
}

impl Flags {
    pub fn has(self, name: &str) -> bool {
        match name {
            "critical" => self.critical,
            "class" => self.class,
            "safety" => self.safety,
            "env" => self.env,
            "approval" => self.approval,
            _ => false,
        }
    }

    pub fn json(self) -> Value {
        json!({ "critical": self.critical, "class": self.class, "safety": self.safety, "env": self.env, "approval": self.approval })
    }
}

pub struct Def {
    pub id: i64,
    pub component: i64,
    pub name: String,
    pub rank: Option<i64>,
    pub by: String,
    pub timing: String,
    pub start: Option<Date>,
    pub warn_n: f64,
    pub warn_unit: String,
    pub code: String,
    pub staff: Option<i64>,
    pub minutes: i64,
    pub cost: Option<f64>,
    pub description: String,
    pub checklist: Vec<String>,
    pub parts: Value,
    pub intervals: Vec<Interval>,
    pub flags: Flags,
    pub files: i64,
    pub sample: bool,
    pub rev: i64,
}

impl Def {
    pub fn warn(&self) -> Warn {
        Warn { n: self.warn_n, unit: Unit::read(&self.warn_unit) }
    }

    pub fn needs_counter(&self) -> bool {
        self.intervals.iter().any(|i| matches!(i, Interval::Hours(_)))
    }

    /// Nothing but running hours, so a part without a counter can never be due.
    pub fn only_hours(&self) -> bool {
        only_hours(&self.intervals)
    }
}

pub fn only_hours(intervals: &[Interval]) -> bool {
    !intervals.is_empty() && intervals.iter().all(|i| matches!(i, Interval::Hours(_)))
}

pub struct Job {
    pub id: i64,
    pub def: i64,
    pub part: i64,
    pub vessel: i64,
    pub start_on: Option<Date>,
    pub base: Base,
    pub created: Date,
    pub created_hours: Option<f64>,
    pub moved_on: Option<Date>,
    pub moved_hours: Option<f64>,
    pub moves: i64,
    pub vendor: String,
    pub visit_on: Option<Date>,
    pub visit_days: Option<i64>,
    pub visit_ok: bool,
    pub comments: i64,
    /// A finished job that waits for approval.
    pub pending: Option<i64>,
    /// A move that waits for approval.
    pub asked: Option<i64>,
    pub sample: bool,
    pub rev: i64,
    pub due: Due,
    pub state: &'static str,
    pub flags: Flags,
}

impl Job {
    pub fn is_moved(&self) -> bool {
        self.asked.is_some() || self.moved_on.is_some() || self.moved_hours.is_some()
    }

    pub fn is_late(&self) -> bool {
        self.state == "overdue"
    }
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Tally {
    pub moved: i64,
    pub overdue: i64,
    pub critical: i64,
    pub soon: i64,
    pub jobs: i64,
}

impl Tally {
    pub fn add(&mut self, j: &Job) {
        if j.due.ended {
            return;
        }
        self.jobs += 1;
        self.moved += i64::from(j.is_moved());
        self.soon += i64::from(j.state == "soon");
        self.critical += i64::from(j.is_late() && j.flags.critical);
        self.overdue += i64::from(j.is_late() && !j.flags.critical);
    }
}

pub struct Book {
    pub rev: i64,
    pub today: Date,
    pub lang: String,
    pub settings: Settings,
    pub depts: Vec<(i64, String)>,
    pub ranks: Vec<Rank>,
    /// By number.
    pub vessels: Vec<Vessel>,
    pub parts: HashMap<i64, Part>,
    /// Parts below a part in their order. The tops are under `(vessel, None)`.
    below: HashMap<(Option<i64>, Option<i64>), Vec<i64>>,
    pub defs: HashMap<i64, Def>,
    /// In the order of the lists: what is due first, critical ones first, then by name. Without a day at the end.
    pub jobs: Vec<Job>,
    at: HashMap<i64, usize>,
    pub readings: HashMap<i64, Vec<Reading>>,
    pub stays: HashMap<i64, Vec<Stay>>,
}

fn date(r: &Row, i: usize) -> rusqlite::Result<Option<Date>> {
    Ok(r.get_ref(i)?.as_str_or_null().ok().flatten().and_then(calc::day))
}

impl Book {
    pub fn load(c: &Connection, e: &Env, today: Date) -> Out<Self> {
        let word = |group: &str, key: String, name: String| if name.is_empty() { e.texts.t(&e.lang, &format!("{group}.{key}"), &[]) } else { name };
        let depts = all(c, "SELECT id, key, name FROM depts ORDER BY ord, id", [], |r| Ok((r.get(0)?, word("dept", r.get(1)?, r.get(2)?))))?;
        let ranks = all(c, "SELECT id, key, name, abbr, dept FROM ranks ORDER BY ord, id", [], |r| {
            Ok(Rank { id: r.get(0)?, name: word("rank", r.get(1)?, r.get(2)?), abbr: r.get(3)?, dept: r.get(4)? })
        })?;
        let vessels = all(c, "SELECT id, no, name, kind, team, photo, budget, sample, rev FROM vessels ORDER BY no, id", [], |r| {
            Ok(Vessel { id: r.get(0)?, no: r.get(1)?, name: r.get(2)?, kind: r.get(3)?, team: r.get(4)?, photo: r.get(5)?, budget: r.get(6)?, sample: r.get(7)?, rev: r.get(8)? })
        })?;
        let mut below: HashMap<_, Vec<i64>> = HashMap::new();
        let mut parts = HashMap::new();
        let sql = "SELECT id, vessel, parent, name, ord, fleet_id, critical, class, class_code, location, maker, serial, counter, sample, rev FROM components ORDER BY ord, id";
        let mut found = c.prepare_cached(sql)?;
        let mut rows = found.query([])?;
        while let Some(r) = rows.next()? {
            let p = Part {
                id: r.get(0)?,
                vessel: r.get(1)?,
                parent: r.get(2)?,
                name: r.get(3)?,
                ord: r.get(4)?,
                fleet_id: r.get(5)?,
                critical: r.get(6)?,
                class: r.get(7)?,
                class_code: r.get(8)?,
                location: r.get(9)?,
                maker: r.get(10)?,
                serial: r.get(11)?,
                counter: r.get(12)?,
                condition: String::new(),
                condition_on: None,
                sample: r.get(13)?,
                rev: r.get(14)?,
            };
            below.entry((p.vessel, p.parent)).or_default().push(p.id);
            parts.insert(p.id, p);
        }
        for (part, day, condition) in all(c, "SELECT component, day, condition FROM conditions ORDER BY component, day, id", [], |r| Ok((r.get::<_, i64>(0)?, date(r, 1)?, r.get::<_, String>(2)?)))? {
            if let Some(p) = parts.get_mut(&part) {
                (p.condition, p.condition_on) = (condition, day);
            }
        }
        let mut readings: HashMap<i64, Vec<Reading>> = HashMap::new();
        for (part, on, hours) in all(c, "SELECT component, day, hours FROM readings ORDER BY component, day", [], |r| Ok((r.get(0)?, date(r, 1)?, r.get(2)?)))? {
            readings.entry(part).or_default().push(Reading { on: on.unwrap_or(today), hours });
        }
        let mut stays: HashMap<i64, Vec<Stay>> = HashMap::new();
        for (vessel, stay) in all(c, "SELECT vessel, id, kind, place, start_on, end_on FROM stays ORDER BY start_on, end_on, id", [], |r| {
            Ok((r.get(0)?, Stay { id: r.get(1)?, kind: r.get(2)?, place: r.get(3)?, start: date(r, 4)?.unwrap_or(today), end: date(r, 5)?.unwrap_or(today) }))
        })? {
            stays.entry(vessel).or_default().push(stay);
        }
        let mut book = Book {
            rev: crate::db::rev(c)?,
            today,
            lang: e.lang.clone(),
            settings: Settings::read(c, e)?,
            depts,
            ranks,
            vessels,
            parts,
            below,
            defs: defs(c)?,
            jobs: vec![],
            at: HashMap::new(),
            readings,
            stays,
        };
        let mut jobs = jobs(c, &book)?;
        for j in &mut jobs {
            j.flags = book.flags(&book.defs[&j.def], &book.parts[&j.part]);
            j.due = calc::due(&book.facts(j));
            j.state = book.state(j);
        }
        jobs.sort_by_cached_key(|j| {
            let day = j.due.on.or(j.due.over.then_some(today)).unwrap_or(Date::MAX);
            (day, !j.flags.critical, book.defs[&j.def].name.clone(), j.id)
        });
        book.at = jobs.iter().enumerate().map(|(i, j)| (j.id, i)).collect();
        book.jobs = jobs;
        Ok(book)
    }

    fn state(&self, j: &Job) -> &'static str {
        match &j.due {
            _ if j.pending.is_some() => "waiting",
            d if d.over => "overdue",
            d if calc::soon(d, self.defs[&j.def].warn(), self.today) => "soon",
            d if d.on.is_some() => "planned",
            _ => "none",
        }
    }

    /// Critical and class count when either the part or the definition has them.
    pub fn flags(&self, d: &Def, p: &Part) -> Flags {
        Flags { critical: d.flags.critical || p.critical, class: d.flags.class || p.class, ..d.flags }
    }

    pub fn facts<'a>(&'a self, j: &Job) -> Facts<'a> {
        let d = &self.defs[&j.def];
        Facts {
            start: j.start_on.or(d.start),
            base: j.base,
            created: j.created,
            created_hours: j.created_hours,
            moved_on: j.moved_on,
            moved_hours: j.moved_hours,
            ..self.fresh(&d.intervals, Some(j.part), Some(j.vessel))
        }
    }

    /// The facts of a job made today.
    pub fn fresh<'a>(&'a self, intervals: &'a [Interval], part: Option<i64>, vessel: Option<i64>) -> Facts<'a> {
        let readings = part.and_then(|p| self.counter(p)).map(|c| self.readings_of(c));
        Facts {
            today: self.today,
            intervals,
            start: None,
            base: Base::default(),
            created: self.today,
            created_hours: readings.and_then(|r| r.last()).map(|r| r.hours),
            moved_on: None,
            moved_hours: None,
            readings,
            condition: part.and_then(|p| self.parts.get(&p)).and_then(|p| Some((calc::level(&p.condition), p.condition_on?))),
            stays: vessel.and_then(|v| self.stays.get(&v)).map_or(&[], Vec::as_slice),
        }
    }

    /// The part whose counter applies: itself, or the nearest above it.
    pub fn counter(&self, part: i64) -> Option<i64> {
        self.line(part).find(|p| p.counter).map(|p| p.id)
    }

    pub fn readings_of(&self, counter: i64) -> &[Reading] {
        self.readings.get(&counter).map_or(&[], Vec::as_slice)
    }

    pub fn hours_now(&self, part: i64) -> Option<f64> {
        Some(self.readings_of(self.counter(part)?).last()?.hours)
    }

    /// The part and everything above it, upwards.
    pub fn line(&self, part: i64) -> impl Iterator<Item = &Part> {
        std::iter::successors(self.parts.get(&part), |p| self.parts.get(&p.parent?))
    }

    /// The names above a part, from the top.
    pub fn path(&self, part: i64) -> Vec<&str> {
        let mut names: Vec<&str> = self.line(part).skip(1).map(|p| p.name.as_str()).collect();
        names.reverse();
        names
    }

    pub fn children(&self, vessel: Option<i64>, parent: Option<i64>) -> &[i64] {
        self.below.get(&(vessel, parent)).map_or(&[], Vec::as_slice)
    }

    /// Below a part, or the whole tree, from the top down.
    pub fn tree(&self, vessel: Option<i64>, parent: Option<i64>) -> Vec<&Part> {
        let mut out = vec![];
        let mut next: Vec<i64> = self.children(vessel, parent).iter().rev().copied().collect();
        while let Some(id) = next.pop() {
            out.push(&self.parts[&id]);
            next.extend(self.children(vessel, Some(id)).iter().rev());
        }
        out
    }

    /// A part and all below it.
    pub fn with_below(&self, part: i64) -> Vec<i64> {
        let vessel = self.parts.get(&part).and_then(|p| p.vessel);
        std::iter::once(part).chain(self.tree(vessel, Some(part)).iter().map(|p| p.id)).collect()
    }

    pub fn vessel(&self, id: i64) -> Option<&Vessel> {
        self.vessels.iter().find(|v| v.id == id)
    }

    pub fn job(&self, id: i64) -> Option<&Job> {
        self.at.get(&id).map(|i| &self.jobs[*i])
    }

    pub fn is_sample(&self, vessel: Option<i64>) -> bool {
        vessel.and_then(|v| self.vessel(v)).is_some_and(|v| v.sample)
    }

    pub fn rank_name(&self, id: Option<i64>) -> Value {
        json!(id.and_then(|id| self.ranks.iter().find(|r| r.id == id)).map(|r| &r.name))
    }

    pub fn tallies(&self) -> HashMap<i64, Tally> {
        let mut out: HashMap<i64, Tally> = self.vessels.iter().map(|v| (v.id, Tally::default())).collect();
        for j in &self.jobs {
            out.entry(j.vessel).or_default().add(j);
        }
        out
    }
}

fn defs(c: &Connection) -> Out<HashMap<i64, Def>> {
    let list = |text: String| serde_json::from_str::<Value>(&text).unwrap_or_default();
    let sql = "SELECT id, component, name, rank, by, timing, start_on, warn_n, warn_unit, code, staff, minutes, cost, description, checklist, parts, intervals,
        critical, class, safety, env, approval, sample, rev FROM definitions";
    let rows = all(c, sql, [], |r| {
        let checklist = list(r.get(14)?);
        Ok(Def {
            id: r.get(0)?,
            component: r.get(1)?,
            name: r.get(2)?,
            rank: r.get(3)?,
            by: r.get(4)?,
            timing: r.get(5)?,
            start: date(r, 6)?,
            warn_n: r.get(7)?,
            warn_unit: r.get(8)?,
            code: r.get(9)?,
            staff: r.get(10)?,
            minutes: r.get(11)?,
            cost: r.get(12)?,
            description: r.get(13)?,
            checklist: checklist.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect(),
            parts: list(r.get(15)?),
            intervals: Interval::list(&list(r.get(16)?)).unwrap_or_default(),
            flags: Flags { critical: r.get(17)?, class: r.get(18)?, safety: r.get(19)?, env: r.get(20)?, approval: r.get(21)? },
            files: 0,
            sample: r.get(22)?,
            rev: r.get(23)?,
        })
    })?;
    let mut defs: HashMap<i64, Def> = rows.into_iter().map(|d| (d.id, d)).collect();
    for (id, n) in all(c, "SELECT owner_id, count(*) FROM files WHERE owner = 'definition' GROUP BY owner_id", [], |r| Ok((r.get::<_, i64>(0)?, r.get(1)?)))? {
        if let Some(d) = defs.get_mut(&id) {
            d.files = n;
        }
    }
    Ok(defs)
}

fn jobs(c: &Connection, book: &Book) -> Out<Vec<Job>> {
    let pairs = |sql: &str| -> Out<HashMap<i64, i64>> { Ok(all(c, sql, [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect()) };
    let comments = pairs("SELECT job, count(*) FROM comments GROUP BY job")?;
    let pending = pairs("SELECT job, id FROM completions WHERE approval = 'wait' AND job IS NOT NULL")?;
    let asked = pairs("SELECT job, id FROM moves WHERE state = 'wait'")?;
    let sql = "SELECT id, definition, component, start_on, base_on, base_hours, base_due, created_on, created_hours, moved_on, moved_hours, moves,
        vendor, visit_on, visit_days, visit_ok, sample, rev FROM jobs";
    let rows = all(c, sql, [], |r| {
        let (id, part) = (r.get(0)?, r.get(2)?);
        Ok(Job {
            id,
            def: r.get(1)?,
            part,
            vessel: book.parts.get(&part).and_then(|p| p.vessel).unwrap_or_default(),
            start_on: date(r, 3)?,
            base: Base { on: date(r, 4)?, hours: r.get(5)?, due: date(r, 6)? },
            created: date(r, 7)?.unwrap_or(book.today),
            created_hours: r.get(8)?,
            moved_on: date(r, 9)?,
            moved_hours: r.get(10)?,
            moves: r.get(11)?,
            vendor: r.get(12)?,
            visit_on: date(r, 13)?,
            visit_days: r.get(14)?,
            visit_ok: r.get(15)?,
            comments: comments.get(&id).copied().unwrap_or(0),
            pending: pending.get(&id).copied(),
            asked: asked.get(&id).copied(),
            sample: r.get(16)?,
            rev: r.get(17)?,
            due: Due::default(),
            state: "none",
            flags: Flags::default(),
        })
    })?;
    Ok(rows)
}

impl App {
    /// What is saved now. Another process may have saved since, so the count of changes is asked every time.
    pub fn book(&self) -> Out<Arc<Book>> {
        let mut c = self.db()?;
        let (book, new) = {
            let tx = c.transaction_with_behavior(TransactionBehavior::Deferred)?;
            self.kept_book(&tx)?
        };
        if new {
            keep_day(&mut c, &book)?;
        }
        Ok(book)
    }

    /// The same inside a change that has not saved anything yet.
    pub fn book_in(&self, c: &Connection) -> Out<Arc<Book>> {
        Ok(self.kept_book(c)?.0)
    }

    fn kept_book(&self, c: &Connection) -> Out<(Arc<Book>, bool)> {
        let (today, env, rev) = (self.today(), self.env(), crate::db::rev(c)?);
        let mut kept = lock(&self.kept);
        if let Some(b) = kept.as_ref().filter(|b| b.rev == rev && b.today == today && b.lang == env.lang) {
            return Ok((b.clone(), false));
        }
        let book = Arc::new(Book::load(c, &env, today)?);
        *kept = Some(book.clone());
        Ok((book, true))
    }
}

/// The numbers of today, written over until the day ends. They are not a change, so nothing is counted.
fn keep_day(c: &mut Connection, book: &Book) -> Out<()> {
    let day = book.today.to_string();
    let had: HashMap<i64, (i64, i64, i64)> =
        all(c, "SELECT vessel, moved, overdue, critical FROM daily WHERE day = ?1", [&day], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))?.into_iter().collect();
    let mut now = book.tallies();
    now.retain(|v, t| had.get(v) != Some(&(t.moved, t.overdue, t.critical)));
    if now.is_empty() {
        return Ok(());
    }
    let tx = c.transaction()?;
    if crate::db::rev(&tx)? != book.rev {
        return Ok(());
    }
    for (v, t) in now {
        tx.prepare_cached("INSERT OR REPLACE INTO daily (day, vessel, moved, overdue, critical) VALUES (?1,?2,?3,?4,?5)")?.execute((&day, v, t.moved, t.overdue, t.critical))?;
    }
    Ok(tx.commit()?)
}

/// The latest count of a vessel a week ago or before.
pub fn week_ago(c: &Connection, book: &Book, vessel: i64) -> Out<Option<[i64; 3]>> {
    let day = calc::plus(book.today, -7).to_string();
    Ok(one(c, "SELECT moved, overdue, critical FROM daily WHERE vessel = ?1 AND day <= ?2 ORDER BY day DESC LIMIT 1", (vessel, day), |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?]))?)
}
