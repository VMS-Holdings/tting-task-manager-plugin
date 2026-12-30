//! Reading what is kept. A `Book` is everything about one person that the limits need: what a day holds and what is wrong with it
//! are asked of it, and hours that are not saved can be put in to see what they would do.
use crate::calc::{self, DayCheck, DayEx, Rule, Spans};
use crate::db::{self, all};
use crate::rpc::{Out, user};
use crate::time::{self, CELLS, Day, Now};
use rusqlite::{Connection, Row, Transaction, TransactionBehavior};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq, Hash)]
pub struct Crew {
    pub id: i64,
    pub name: String,
    pub dept: String,
    pub sample: bool,
    pub touched_at: Option<i64>,
    pub rev: i64,
}

#[derive(Debug, Clone, PartialEq, Hash)]
pub struct Assignment {
    pub id: i64,
    pub crew_id: i64,
    pub rank: String,
    pub start: Day,
    pub end: Option<Day>,
    pub watch: bool,
    pub may_vary: bool,
    pub note: String,
    pub rev: i64,
}

impl Assignment {
    pub fn holds(&self, d: Day) -> bool {
        d >= self.start && self.end.is_none_or(|e| d <= e)
    }

    pub fn json(&self) -> Value {
        json!({ "id": self.id, "crew_id": self.crew_id, "rank": self.rank, "start": time::text(self.start), "end": self.end.map(time::text),
            "watch": self.watch, "may_vary": self.may_vary, "note": self.note, "rev": self.rev })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Hash)]
pub struct Cause {
    pub activity: Option<String>,
    pub action: Option<String>,
    pub remark: String,
}

impl Cause {
    pub fn done(&self) -> bool {
        self.activity.is_some() && self.action.is_some()
    }

    pub fn json(&self) -> Value {
        json!({ "activity": self.activity, "action": self.action, "remark": self.remark })
    }
}

/// A day somebody wrote.
#[derive(Debug, Clone, PartialEq, Hash)]
pub struct Written {
    /// None: put back to the schedule.
    pub spans: Option<Spans>,
    pub rev: i64,
    pub at: i64,
}

#[derive(Debug, Clone, PartialEq, Hash)]
pub struct Schedule {
    pub id: i64,
    pub from: Day,
    /// Monday first.
    pub week: Vec<Spans>,
}

/// Every rule, and which one holds for whom from when.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rules {
    pub list: Vec<Rule>,
    /// Rank ('' is the ship) → from which day which rule, in order. None: the ship's rule again.
    pub uses: HashMap<String, Vec<(Day, Option<i64>)>>,
}

impl Rules {
    pub fn get(&self, id: i64) -> Option<&Rule> {
        self.list.iter().find(|r| r.id == id)
    }

    /// The rule a rank has of its own on a day.
    pub fn own(&self, rank: &str, d: Day) -> Option<&Rule> {
        self.uses.get(rank)?.iter().rev().find(|(from, _)| *from <= d).and_then(|(_, id)| self.get((*id)?))
    }

    pub fn of(&self, rank: &str, d: Day) -> &Rule {
        self.own(rank, d).or_else(|| self.own("", d)).unwrap_or(&self.list[0])
    }
}

/// What a person can do now.
#[derive(Debug, Clone, PartialEq)]
pub struct State {
    pub working: bool,
    /// Work now breaks a rule, or one quarter hour of work would.
    pub bad: bool,
    pub exception: bool,
    /// None: longer than a week ago.
    pub since: Option<i64>,
    pub work_until: Option<(Day, i32)>,
    pub rest_until: Option<(Day, i32)>,
    /// Minutes until either.
    pub left: i64,
}

#[derive(Clone)]
struct ExKept {
    assignment: i64,
    first: Day,
    /// Decided up to this day, without it.
    until: Day,
    days: Rc<Vec<DayEx>>,
}

#[derive(Clone)]
pub struct Book {
    pub crew: Crew,
    /// By start.
    pub assignments: Vec<Assignment>,
    /// Assignment → by day.
    pub schedules: HashMap<i64, Vec<Schedule>>,
    pub days: BTreeMap<Day, Written>,
    pub notes: BTreeMap<Day, String>,
    pub causes: BTreeMap<Day, Cause>,
    pub rules: Rc<Rules>,
    /// Work that is going on: since when.
    pub clock: Option<i64>,
    pub ended: Option<i64>,
    pub now: Now,
    /// Days with the same week behind them have the same answer.
    kept: Rc<RefCell<HashMap<u64, DayCheck>>>,
    ex: RefCell<Option<ExKept>>,
    /// Of days that were put in and not saved: the rev they are kept with.
    drafted: BTreeMap<Day, String>,
}

pub fn spans_of(v: &Value) -> Spans {
    v.as_array().into_iter().flatten().filter_map(|s| Some((s[0].as_i64()? as i32, s[1].as_i64()? as i32))).collect()
}

fn hash(of: &impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    h.finish()
}

impl Book {
    /// The assignment of a day.
    pub fn on(&self, d: Day) -> Option<&Assignment> {
        self.assignments.iter().find(|a| a.holds(d))
    }

    /// The assignment of today, or else the next one, or else the last.
    pub fn main(&self) -> Option<&Assignment> {
        let today = self.now.day;
        self.on(today).or_else(|| self.assignments.iter().find(|a| a.start > today)).or_else(|| self.near(today))
    }

    /// The assignment of a day, or the one nearest to it.
    pub fn near(&self, d: Day) -> Option<&Assignment> {
        self.assignments.iter().min_by_key(|a| if a.holds(d) { 0 } else { (a.start - d).max(a.end.map_or(0, |e| d - e)) })
    }

    pub fn schedule(&self, d: Day) -> Option<&Schedule> {
        self.schedules.get(&self.on(d)?.id)?.iter().rev().find(|s| s.from <= d)
    }

    /// What the schedule says. None: there is none.
    pub fn plan(&self, d: Day) -> Option<Spans> {
        Some(self.schedule(d)?.week[time::weekday(d)].clone())
    }

    pub fn written(&self, d: Day) -> Option<&Written> {
        self.days.get(&d).filter(|w| w.spans.is_some())
    }

    /// What is kept for a day, without the work that is going on.
    pub fn kept_spans(&self, d: Day) -> Spans {
        if self.on(d).is_none() {
            return vec![];
        }
        match self.written(d) {
            Some(w) => w.spans.clone().unwrap_or_default(),
            None => self.plan(d).unwrap_or_default(),
        }
    }

    /// The work of a day.
    pub fn spans(&self, d: Day) -> Spans {
        let kept = self.kept_spans(d);
        match self.clocked(d) {
            Some(s) if self.on(d).is_some() => calc::add(&kept, &[s]),
            _ => kept,
        }
    }

    /// The part of the work going on that falls on a day.
    fn clocked(&self, d: Day) -> Option<(i32, i32)> {
        let start = time::at(self.clock?);
        let from = if d == start.day { start.cell } else { 0 };
        let to = if d == self.now.day { self.now.cell + 1 } else { CELLS };
        (d >= start.day && d <= self.now.day && to > from).then_some((from, to))
    }

    fn draft(&mut self, d: Day) {
        let rev = self.rev(d);
        self.drafted.entry(d).or_insert(rev);
    }

    /// The days that were put in and not saved.
    pub fn drafts(&self) -> impl Iterator<Item = Day> + '_ {
        self.drafted.keys().copied()
    }

    /// Changes when an assignment or a schedule does.
    pub fn schedule_rev(&self) -> String {
        let lists: Vec<_> = self.assignments.iter().map(|a| (a, self.schedules.get(&a.id))).collect();
        format!("{:x}", hash(&lists))
    }

    /// The same person under other rules.
    pub fn with_rules(&self, rules: &Rc<Rules>) -> Book {
        Book { rules: Rc::clone(rules), ex: RefCell::default(), ..self.clone() }
    }

    /// Hours that are not saved.
    pub fn put(&mut self, d: Day, s: Spans) {
        self.draft(d);
        let old = self.days.get(&d);
        let (rev, at) = old.map_or((0, 0), |w| (w.rev, w.at));
        self.days.insert(d, Written { spans: Some(s), rev, at });
        self.ex.take();
    }

    /// Cells of `from` up to but not `to`.
    pub fn cells(&self, from: Day, to: Day) -> Vec<bool> {
        let day = CELLS as usize;
        let mut out = vec![false; (to - from).max(0) as usize * day];
        for d in from..to {
            let at = (d - from) as usize * day;
            calc::paint(&mut out[at..at + day], &self.spans(d));
        }
        out
    }

    pub fn rule(&self, d: Day) -> &Rule {
        self.rules.of(self.near(d).map_or("", |a| &a.rank), d)
    }

    /// The rank has a rule of its own.
    pub fn rank_rule(&self, d: Day) -> bool {
        self.near(d).is_some_and(|a| self.rules.own(&a.rank, d).is_some())
    }

    pub fn check(&self, d: Day) -> DayCheck {
        if self.spans(d).is_empty() {
            return DayCheck::default();
        }
        let rule = self.rule(d);
        let ex = (rule.ex_day || rule.ex_week).then(|| self.exceptions(d)).flatten();
        let week: Vec<Spans> = (d - 7..=d).map(|x| self.spans(x)).collect();
        let key = hash(&(rule, &week, &ex));
        if let Some(found) = self.kept.borrow().get(&key) {
            return found.clone();
        }
        let out = calc::check(&self.cells(d - 7, d + 1), rule, ex.as_ref());
        self.kept.borrow_mut().insert(key, out.clone());
        out
    }

    fn exceptions(&self, d: Day) -> Option<DayEx> {
        let a = self.on(d)?;
        let hit = |k: &ExKept| (k.assignment == a.id && d >= k.first && d < k.until).then(|| k.days[(d - k.first) as usize].clone());
        if let Some(found) = self.ex.borrow().as_ref().and_then(hit) {
            return Some(found);
        }
        // Before the first schedule and the first written day there is only rest.
        let begun = self.schedules.get(&a.id).and_then(|s| Some(s.first()?.from));
        let first = [begun, self.days.range(a.start..).next().map(|(d, _)| *d), self.clock.map(|ms| time::at(ms).day)];
        let first = first.into_iter().flatten().min().unwrap_or(d).clamp(a.start, d);
        // A stretch of work that begins on the last day may go on into the next, which decides about it.
        let until = d.max(self.now.day) + 40;
        let days = Rc::new(calc::exceptions(&self.cells(first, until + 1), first, |x| self.rules.of(&a.rank, x)));
        let out = days[(d - first) as usize].clone();
        *self.ex.borrow_mut() = Some(ExKept { assignment: a.id, first, until, days });
        Some(out)
    }

    pub fn note(&self, d: Day) -> &str {
        self.notes.get(&d).map_or("", String::as_str)
    }

    pub fn cause(&self, d: Day) -> Option<&Cause> {
        self.causes.get(&d)
    }

    /// Changes when the day, or the schedule it goes by, is saved anew.
    pub fn rev(&self, d: Day) -> String {
        if let Some(rev) = self.drafted.get(&d) {
            return rev.clone();
        }
        let n = self.days.get(&d).map_or(0, |w| w.rev);
        if self.written(d).is_some() { format!("{n}") } else { format!("{n}:{:x}", hash(&self.plan(d)) as u32) }
    }

    /// A day up to today that broke a rule and nobody has said why.
    pub fn missing(&self, d: Day, today: Day) -> bool {
        d <= today && !self.cause(d).is_some_and(Cause::done) && !self.check(d).red.is_empty()
    }

    /// Days up to today, the oldest first.
    pub fn all_missing(&self, from: Day, today: Day) -> Vec<Day> {
        self.boarded(from, today).filter(|d| self.missing(*d, today)).collect()
    }

    /// Days on board within a range.
    pub fn boarded(&self, from: Day, to: Day) -> impl Iterator<Item = Day> + '_ {
        self.assignments.iter().flat_map(move |a| a.start.max(from)..=a.end.unwrap_or(to).min(to))
    }

    /// Work ended in this very quarter hour.
    pub fn stopped(&self) -> bool {
        self.ended.is_some_and(|ms| time::at(ms).day == self.now.day && time::at(ms).cell == self.now.cell)
    }

    pub fn state(&self) -> State {
        let now = self.now;
        let here = self.cells(now.day - 8, now.day + 1);
        let at = 8 * CELLS as usize + now.cell as usize;
        let next = 8 * CELLS as usize + now.next() as usize;
        let rule = self.rule(now.day);
        let stopped = self.stopped();
        let working = here[at] && !stopped;
        let today = self.check(now.day);
        let inside = |s: &Spans| s.iter().any(|(a, b)| (*a..*b).contains(&now.cell));
        let work = calc::work_left(&here[..next], rule);
        let exception = working && inside(&today.amber) && !inside(&today.red);
        let bad = if working { inside(&today.red) } else { work == Some(0) };
        let point = |n: i32| {
            let c = now.next() + n;
            (now.day + c.div_euclid(CELLS), c.rem_euclid(CELLS))
        };
        // A time of 00:00 reads better as the end of the day before.
        let ended = |(d, c): (Day, i32)| if c == 0 && d > now.day { (d - 1, CELLS) } else { (d, c) };
        let work_until = work.filter(|_| !bad).map(|n| ended(point(n)));
        let rest_until = if bad { calc::rest_left(&here[..next], rule).map(|n| ended(point(n))) } else { None };
        let same = here[..=at].iter().rev().take_while(|c| **c == working).count() as i32;
        let since = (same <= 7 * CELLS).then(|| time::ms(now.day, (now.cell + 1 - same) * 15));
        let since = since.map(|s| self.clock.filter(|c| working && s == time::ms(time::at(*c).day, time::at(*c).cell * 15)).unwrap_or(s));
        let since = if stopped { self.ended } else { since };
        let left = work_until.or(rest_until).map_or(0, |(d, c)| ((time::ms(d, c * 15) - now.ms) / 60_000).max(0));
        State { working, bad, exception, since, work_until, rest_until, left }
    }
}

// ---------- reading ----------

fn day(r: &Row<'_>, i: usize) -> rusqlite::Result<Day> {
    Ok(time::parse(&r.get::<_, String>(i)?).unwrap_or(-700_000))
}

fn value(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or(Value::Null)
}

pub fn rules(c: &Connection) -> Out<Rules> {
    let list = all(c, "SELECT id, key, name, about, basis, cont, per_day, per_week, split, opa, opa_day, opa_three, ex_day, ex_week, rev FROM rules ORDER BY id", [], |r| {
        Ok(Rule {
            id: r.get(0)?,
            key: r.get(1)?,
            name: r.get(2)?,
            about: r.get(3)?,
            rest: r.get::<_, String>(4)? == "rest",
            cont: r.get(5)?,
            day: r.get(6)?,
            week: r.get(7)?,
            split: r.get(8)?,
            opa: r.get(9)?,
            opa_day: r.get(10)?,
            opa_three: r.get(11)?,
            ex_day: r.get(12)?,
            ex_week: r.get(13)?,
            rev: r.get(14)?,
        })
    })?;
    let mut uses: HashMap<String, Vec<(Day, Option<i64>)>> = HashMap::new();
    for (rank, from, id) in all(c, "SELECT rank, from_date, rule_id FROM rule_use ORDER BY rank, from_date", [], |r| Ok((r.get(0)?, day(r, 1)?, r.get(2)?)))? {
        uses.entry(rank).or_default().push((from, id));
    }
    Ok(Rules { list, uses })
}

fn load(c: &Connection, only: Option<i64>) -> Out<Vec<Book>> {
    // Another request may write between these queries: read all of them from one moment.
    let _moment = c.is_autocommit().then(|| Transaction::new_unchecked(c, TransactionBehavior::Deferred)).transpose()?;
    let now = time::now();
    let rules = Rc::new(rules(c)?);
    let kept = Rc::default();
    let mut books = all(c, "SELECT id, name, dept, sample, touched_at, rev FROM crew WHERE ?1 IS NULL OR id = ?1 ORDER BY id", [only], |r| {
        let crew = Crew { id: r.get(0)?, name: r.get(1)?, dept: r.get(2)?, sample: r.get(3)?, touched_at: r.get(4)?, rev: r.get(5)? };
        Ok(Book {
            crew,
            assignments: vec![],
            schedules: HashMap::new(),
            days: BTreeMap::new(),
            notes: BTreeMap::new(),
            causes: BTreeMap::new(),
            rules: rules.clone(),
            clock: None,
            ended: None,
            now,
            kept: Rc::clone(&kept),
            ex: RefCell::default(),
            drafted: BTreeMap::new(),
        })
    })?;
    let place: HashMap<i64, usize> = books.iter().enumerate().map(|(i, b)| (b.crew.id, i)).collect();
    let mut owner: HashMap<i64, usize> = HashMap::new();
    let sql = "SELECT id, crew_id, rank, start_date, end_date, watch, may_vary, note, rev FROM assignments WHERE ?1 IS NULL OR crew_id = ?1 ORDER BY start_date, id";
    for a in all(c, sql, [only], |r| {
        let end: Option<String> = r.get(4)?;
        Ok(Assignment {
            id: r.get(0)?,
            crew_id: r.get(1)?,
            rank: r.get(2)?,
            start: day(r, 3)?,
            end: end.and_then(|e| time::parse(&e)),
            watch: r.get(5)?,
            may_vary: r.get(6)?,
            note: r.get(7)?,
            rev: r.get(8)?,
        })
    })? {
        owner.insert(a.id, place[&a.crew_id]);
        books[place[&a.crew_id]].assignments.push(a);
    }
    let sql = "SELECT s.id, s.assignment_id, s.from_date, s.week FROM schedules s JOIN assignments a ON a.id = s.assignment_id WHERE ?1 IS NULL OR a.crew_id = ?1 ORDER BY s.from_date";
    for (id, assignment, from, week) in all(c, sql, [only], |r| Ok((r.get(0)?, r.get::<_, i64>(1)?, day(r, 2)?, r.get::<_, String>(3)?)))? {
        let mut week: Vec<Spans> = value(&week).as_array().into_iter().flatten().map(spans_of).collect();
        week.resize(7, vec![]);
        books[owner[&assignment]].schedules.entry(assignment).or_default().push(Schedule { id, from, week });
    }
    let sql = "SELECT crew_id, date, spans, rev, edited_at FROM days WHERE ?1 IS NULL OR crew_id = ?1";
    for (crew, d, spans, rev, at) in all(c, sql, [only], |r| Ok((r.get::<_, i64>(0)?, day(r, 1)?, r.get::<_, Option<String>>(2)?, r.get(3)?, r.get(4)?)))? {
        books[place[&crew]].days.insert(d, Written { spans: spans.map(|s| spans_of(&value(&s))), rev, at });
    }
    for (crew, d, text) in all(c, "SELECT crew_id, date, text FROM notes WHERE ?1 IS NULL OR crew_id = ?1", [only], |r| Ok((r.get::<_, i64>(0)?, day(r, 1)?, r.get(2)?)))? {
        books[place[&crew]].notes.insert(d, text);
    }
    let sql = "SELECT crew_id, date, activity, action, remark FROM causes WHERE ?1 IS NULL OR crew_id = ?1";
    for (crew, d, cause) in all(c, sql, [only], |r| Ok((r.get::<_, i64>(0)?, day(r, 1)?, Cause { activity: r.get(2)?, action: r.get(3)?, remark: r.get(4)? })))? {
        books[place[&crew]].causes.insert(d, cause);
    }
    for (crew, at, ended) in all(c, "SELECT crew_id, started_at, ended_at FROM clocks WHERE ?1 IS NULL OR crew_id = ?1", [only], |r| Ok((r.get::<_, i64>(0)?, r.get(1)?, r.get::<_, Option<i64>>(2)?)))? {
        let b = &mut books[place[&crew]];
        b.clock = ended.is_none().then_some(at);
        b.ended = ended;
    }
    books.sort_by(|a, b| a.crew.name.to_lowercase().cmp(&b.crew.name.to_lowercase()).then(a.crew.id.cmp(&b.crew.id)));
    Ok(books)
}

pub fn book(c: &Connection, crew_id: i64) -> Out<Book> {
    load(c, Some(crew_id))?.pop().ok_or_else(|| user("error.gone"))
}

/// Everyone, by name.
pub fn books(c: &Connection) -> Out<Vec<Book>> {
    load(c, None)
}

pub fn ship(c: &Connection) -> Out<Value> {
    let s = db::setting(c, "ship")?;
    let of = |k: &str| s[k].as_str().unwrap_or_default().to_string();
    Ok(json!({ "name": of("name"), "imo": of("imo"), "flag": of("flag"), "rev": s["rev"].as_i64().unwrap_or(0) }))
}

/// Ids in the order given, without doubles.
pub fn ids(v: &Value) -> Vec<i64> {
    let mut seen = HashSet::new();
    v.as_array().into_iter().flatten().filter_map(Value::as_i64).filter(|id| seen.insert(*id)).collect()
}

/// Puts what the screen painted and has not saved into the books it belongs to.
pub fn put_drafts(books: &mut [Book], drafts: &Value) {
    let mut over = vec![];
    for draft in drafts.as_array().into_iter().flatten() {
        let (Some(id), Some(d)) = (draft["crew_id"].as_i64(), draft["date"].as_str().and_then(time::parse)) else { continue };
        let spans = calc::join(&spans_of(&draft["spans"]));
        for b in books.iter_mut().filter(|b| b.crew.id == id && b.on(d).is_some()) {
            b.put(d, calc::cut(&spans, &[(CELLS, i32::MAX)]));
            let rest: Spans = calc::cut(&spans, &[(i32::MIN, CELLS)]).iter().map(|(x, y)| (x - CELLS, y - CELLS)).collect();
            if !rest.is_empty() && b.on(d + 1).is_some() {
                over.push((id, d + 1, rest));
            }
        }
    }
    for (id, d, rest) in over {
        for b in books.iter_mut().filter(|b| b.crew.id == id) {
            b.put(d, calc::add(&b.kept_spans(d), &rest));
        }
    }
}
