//! Everything that is saved, in memory, and what follows from it for any day. The employee list and the org chart are never saved:
//! both are computed here from the hires and the moves, so they cannot disagree.
use crate::day::{self, Day};
use crate::db;
use crate::rpc::Out;
use chrono::Datelike;
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

pub const COMPANY: i64 = 1;
pub const DEPTH_MAX: usize = 20;
pub const WORKS: [&str; 8] = ["regular", "contract", "dispatched", "daily", "freelance", "commissioned", "executive", "executive_unregistered"];
pub const LEAVES: [&str; 6] = ["child", "sick", "family", "military", "study", "other"];
/// Fields that only a move changes, in the order they are shown.
pub const FIELDS: [&str; 6] = ["org", "lead", "post", "rank", "job", "work"];

/// 직책 is `post` (the seat), 직위 is `rank` (the grade), 직무 is `job` (the work), 근로 유형 is `work`.
#[derive(Debug, Clone, PartialEq, Hash)]
pub struct Attrs {
    pub org: Option<i64>,
    pub lead: bool,
    pub post: String,
    pub rank: String,
    pub job: String,
    pub work: String,
}

impl Default for Attrs {
    fn default() -> Self {
        Attrs { org: None, lead: false, post: String::new(), rank: String::new(), job: String::new(), work: "regular".into() }
    }
}

/// Only what changes. `org: Some(None)` takes a person out of every org.
#[derive(Debug, Clone, PartialEq, Default, Hash)]
pub struct Set {
    pub org: Option<Option<i64>>,
    pub lead: Option<bool>,
    pub post: Option<String>,
    pub rank: Option<String>,
    pub job: Option<String>,
    pub work: Option<String>,
}

impl Set {
    /// A key that is not there does not change. `"org": null` means no org.
    pub fn of(v: &Value) -> Set {
        let text = |k: &str| v[k].as_str().map(|s| s.trim().to_string());
        Set {
            org: v.get("org").filter(|o| o.is_null() || o.is_i64()).map(Value::as_i64),
            lead: v["lead"].as_bool(),
            post: text("post"),
            rank: text("rank"),
            job: text("job"),
            work: text("work").filter(|w| WORKS.contains(&w.as_str())),
        }
    }

    pub fn json(&self) -> Value {
        let mut m = Map::new();
        if let Some(o) = self.org {
            m.insert("org".into(), json!(o));
        }
        if let Some(l) = self.lead {
            m.insert("lead".into(), json!(l));
        }
        for (k, v) in [("post", &self.post), ("rank", &self.rank), ("job", &self.job), ("work", &self.work)] {
            if let Some(v) = v {
                m.insert(k.into(), json!(v));
            }
        }
        Value::Object(m)
    }

    pub fn apply(&self, a: &mut Attrs) {
        if let Some(o) = self.org {
            a.org = o;
        }
        if let Some(l) = self.lead {
            a.lead = l;
        }
        for (from, to) in [(&self.post, &mut a.post), (&self.rank, &mut a.rank), (&self.job, &mut a.job), (&self.work, &mut a.work)] {
            if let Some(v) = from {
                to.clone_from(v);
            }
        }
    }

    /// Moving to another org ends the lead and the post of the old one, unless the move says otherwise.
    pub fn settle(&mut self, before: &Attrs) {
        if self.org.is_some_and(|o| o != before.org) {
            if self.lead.is_none() && before.lead {
                self.lead = Some(false);
            }
            if self.post.is_none() && !before.post.is_empty() {
                self.post = Some(String::new());
            }
        }
    }
}

impl Attrs {
    pub fn of(v: &Value) -> Attrs {
        let mut a = Attrs::default();
        Set::of(v).apply(&mut a);
        a
    }

    pub fn json(&self) -> Value {
        json!({ "org": self.org, "lead": self.lead, "post": self.post, "rank": self.rank, "job": self.job, "work": self.work })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Org {
    pub id: i64,
    pub name: String,
    pub parent: Option<i64>,
    pub about: String,
    pub starts: Option<Day>,
    /// The last day it is used.
    pub ends: Option<Day>,
    pub pos: i64,
    pub batch: Option<i64>,
    pub sample: bool,
}

impl Org {
    pub fn on(&self, d: Day) -> bool {
        self.starts.is_none_or(|s| s <= d) && self.ends.is_none_or(|e| d <= e)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Person {
    pub id: i64,
    pub name: String,
    pub number: Option<String>,
    pub joined: Day,
    pub base: Attrs,
    pub email: String,
    pub phone: String,
    pub probation: Option<Day>,
    pub contract: Option<Day>,
    pub memo: String,
    pub labels: Vec<String>,
    pub quote: String,
    pub edited: bool,
    pub batch: Option<i64>,
    pub sample: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Change,
    Leave,
    Return,
    Exit,
    Note,
}

impl Kind {
    pub fn of(s: &str) -> Option<Kind> {
        Some(match s {
            "change" => Kind::Change,
            "leave" => Kind::Leave,
            "return" => Kind::Return,
            "exit" => Kind::Exit,
            "note" => Kind::Note,
            _ => return None,
        })
    }

    pub fn id(self) -> &'static str {
        match self {
            Kind::Change => "change",
            Kind::Leave => "leave",
            Kind::Return => "return",
            Kind::Exit => "exit",
            Kind::Note => "note",
        }
    }
}

/// A move of one person. Its id is also the order of registering.
#[derive(Debug, Clone, PartialEq)]
pub struct Move {
    pub id: i64,
    pub batch: i64,
    pub person: i64,
    pub kind: Kind,
    /// The last day of work for `Exit`, the first day back for `Return`.
    pub date: Day,
    pub set: Set,
    /// One of `LEAVES`, for `Leave`.
    pub leave: String,
    /// The last day of the leave.
    pub until: Option<Day>,
    pub reason: String,
    pub title: String,
    pub body: String,
    pub labels: Vec<String>,
    pub quote: String,
    pub edited: bool,
    pub canceled: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Batch {
    pub id: i64,
    pub title: String,
    pub note: String,
    pub at: i64,
    pub notice: Value,
    /// `[{ "person", "before": {…}, "after": {…} }]`
    pub info: Value,
    pub sample: bool,
}

/// What a problem or a row is about. Joining is the person itself. On the screen: `h12`, `m34`, `o5`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Ref {
    Hire(i64),
    Move(i64),
    Org(i64),
}

impl Ref {
    pub fn id(self) -> String {
        match self {
            Ref::Hire(n) => format!("h{n}"),
            Ref::Move(n) => format!("m{n}"),
            Ref::Org(n) => format!("o{n}"),
        }
    }

    pub fn of(s: &str) -> Option<Ref> {
        let n = s.get(1..)?.parse().ok()?;
        Some(match s.as_bytes().first()? {
            b'h' => Ref::Hire(n),
            b'm' => Ref::Move(n),
            b'o' => Ref::Org(n),
            _ => return None,
        })
    }
}

/// A rule that would be broken. The text is `block.<code>` with `vars`. Days in `vars` are `YYYY-MM-DD`: whoever shows them writes them out.
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub code: &'static str,
    /// The new or changed thing that breaks it.
    pub by: Ref,
    pub vars: Vec<(&'static str, String)>,
    /// `two_leads`: whose lead ends on which day would solve it.
    pub fix: Option<(i64, Day)>,
}

impl Problem {
    pub fn json(&self) -> Value {
        let vars: Map<String, Value> = self.vars.iter().map(|(k, v)| (k.to_string(), json!(v))).collect();
        json!({ "code": self.code, "by": self.by.id(), "vars": vars, "fix": self.fix.map(|(p, d)| json!({ "person": p, "date": day::write(d) })) })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    /// Joins later.
    Planned,
    Left,
    Leave(String),
    Probation,
    Active,
}

impl Status {
    pub fn id(&self) -> &'static str {
        match self {
            Status::Planned => "planned",
            Status::Left => "left",
            Status::Leave(_) => "leave",
            Status::Probation => "probation",
            Status::Active => "active",
        }
    }
}

/// A stretch of days with the same values. `to` is the last day.
#[derive(Debug, Clone)]
pub struct Span {
    pub from: Day,
    pub to: Option<Day>,
    pub attrs: Attrs,
    /// What set the org or the lead of this stretch.
    pub by: Ref,
}

#[derive(Debug, Clone)]
pub struct LeaveSpan {
    pub from: Day,
    pub to: Option<Day>,
    pub kind: String,
    pub id: i64,
    /// Ended by a `Return` and not by its own last day.
    pub returned: bool,
}

#[derive(Debug, Clone)]
pub struct MonthRow {
    pub end: Day,
    pub total: usize,
    pub came: Vec<i64>,
    pub left: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Todo {
    /// `lead`, `org`, `probation` or `contract`.
    pub kind: &'static str,
    pub org: Option<i64>,
    pub person: Option<i64>,
    /// `lead`: the first day without one, when there is one today. Else the last day.
    pub date: Option<Day>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Coming {
    pub date: Day,
    /// `hire`, a `Kind`, or `anniversary`.
    pub kind: &'static str,
    pub person: i64,
    /// None: it follows from something else, as an anniversary or the end of a leave.
    pub id: Option<Ref>,
    pub years: i32,
}

#[derive(Debug, Clone, Default)]
pub struct Book {
    pub orgs: Vec<Org>,
    pub people: Vec<Person>,
    pub moves: Vec<Move>,
    pub batches: Vec<Batch>,
    /// Places in `moves` of each person, not canceled, by day and then by order of registering.
    live: HashMap<i64, Vec<usize>>,
    person_at: HashMap<i64, usize>,
    org_at: HashMap<i64, usize>,
}

fn days(s: Option<String>) -> Option<Day> {
    s.and_then(|s| day::read(&s))
}

fn words(s: &str) -> Vec<String> {
    serde_json::from_str(s).unwrap_or_default()
}

fn overlap(a: (Day, Option<Day>), b: (Day, Option<Day>)) -> bool {
    a.1.is_none_or(|e| b.0 <= e) && b.1.is_none_or(|e| a.0 <= e)
}

impl Book {
    pub fn load(c: &Connection) -> Out<Book> {
        let never = Day::default();
        let orgs = db::all(c, "SELECT id, name, parent, about, starts, ends, pos, batch, sample FROM orgs ORDER BY pos, id", [], |r| {
            Ok(Org { id: r.get(0)?, name: r.get(1)?, parent: r.get(2)?, about: r.get(3)?, starts: days(r.get(4)?), ends: days(r.get(5)?), pos: r.get(6)?, batch: r.get(7)?, sample: r.get(8)? })
        })?;
        let people = db::all(c, "SELECT id, name, number, joined, base, email, phone, probation, contract, memo, labels, quote, edited, batch, sample FROM people ORDER BY id", [], |r| {
            Ok(Person {
                id: r.get(0)?,
                name: r.get(1)?,
                number: r.get(2)?,
                joined: days(r.get(3)?).unwrap_or(never),
                base: Attrs::of(&serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or_default()),
                email: r.get(5)?,
                phone: r.get(6)?,
                probation: days(r.get(7)?),
                contract: days(r.get(8)?),
                memo: r.get(9)?,
                labels: words(&r.get::<_, String>(10)?),
                quote: r.get(11)?,
                edited: r.get(12)?,
                batch: r.get(13)?,
                sample: r.get(14)?,
            })
        })?;
        let moves = db::all(c, "SELECT id, batch, person, kind, date, changed, leave, until, reason, title, body, labels, quote, edited, canceled FROM moves ORDER BY id", [], |r| {
            Ok(Move {
                id: r.get(0)?,
                batch: r.get(1)?,
                person: r.get(2)?,
                kind: Kind::of(&r.get::<_, String>(3)?).unwrap_or(Kind::Note),
                date: days(r.get(4)?).unwrap_or(never),
                set: Set::of(&serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or_default()),
                leave: r.get(6)?,
                until: days(r.get(7)?),
                reason: r.get(8)?,
                title: r.get(9)?,
                body: r.get(10)?,
                labels: words(&r.get::<_, String>(11)?),
                quote: r.get(12)?,
                edited: r.get(13)?,
                canceled: r.get(14)?,
            })
        })?;
        let batches = db::all(c, "SELECT id, title, note, at, notice, info, sample FROM batches ORDER BY id", [], |r| {
            let value = |s: String| serde_json::from_str(&s).unwrap_or(Value::Null);
            Ok(Batch { id: r.get(0)?, title: r.get(1)?, note: r.get(2)?, at: r.get(3)?, notice: value(r.get(4)?), info: value(r.get(5)?), sample: r.get(6)? })
        })?;
        let mut book = Book { orgs, people, moves, batches, ..Book::default() };
        book.index();
        Ok(book)
    }

    /// After anything was put in, changed or taken out by hand.
    pub fn index(&mut self) {
        self.moves.sort_by_key(|m| m.id);
        self.person_at = self.people.iter().enumerate().map(|(n, p)| (p.id, n)).collect();
        self.org_at = self.orgs.iter().enumerate().map(|(n, o)| (o.id, n)).collect();
        self.live.clear();
        for (n, m) in self.moves.iter().enumerate().filter(|(_, m)| !m.canceled) {
            self.live.entry(m.person).or_default().push(n);
        }
        for list in self.live.values_mut() {
            list.sort_by_key(|n| (self.moves[*n].date, self.moves[*n].id));
        }
    }

    pub fn person(&self, id: i64) -> Option<&Person> {
        self.person_at.get(&id).map(|n| &self.people[*n])
    }

    pub fn org(&self, id: i64) -> Option<&Org> {
        self.org_at.get(&id).map(|n| &self.orgs[*n])
    }

    pub fn get(&self, id: i64) -> Option<&Move> {
        self.moves.binary_search_by_key(&id, |m| m.id).ok().map(|n| &self.moves[n])
    }

    pub fn batch(&self, id: i64) -> Option<&Batch> {
        self.batches.binary_search_by_key(&id, |b| b.id).ok().map(|n| &self.batches[n])
    }

    /// Moves that count, by day.
    pub fn live(&self, person: i64) -> impl Iterator<Item = &Move> + Clone {
        self.live.get(&person).into_iter().flatten().map(|n| &self.moves[*n])
    }

    // ---------- one person ----------

    /// The values on a day. Before joining, what the person will join as.
    pub fn attrs(&self, p: &Person, d: Day) -> Attrs {
        let mut a = p.base.clone();
        for m in self.live(p.id).filter(|m| m.kind == Kind::Change && m.date <= d) {
            m.set.apply(&mut a);
        }
        a
    }

    /// The values right before a move, and right after it.
    pub fn around(&self, m: &Move) -> (Attrs, Attrs) {
        let mut a = self.person(m.person).map(|p| p.base.clone()).unwrap_or_default();
        for x in self.live(m.person).filter(|x| x.kind == Kind::Change && (x.date, x.id) < (m.date, m.id)) {
            x.set.apply(&mut a);
        }
        let mut b = a.clone();
        m.set.apply(&mut b);
        (a, b)
    }

    /// `attrs(p, d).org`, without the rest.
    pub fn org_on(&self, p: &Person, d: Day) -> Option<i64> {
        self.live(p.id).filter(|m| m.kind == Kind::Change && m.date <= d).filter_map(|m| m.set.org).last().unwrap_or(p.base.org)
    }

    /// `Set::settle` for new changes, in the order they take effect: one may follow from another.
    pub fn settle(&mut self, new: &HashSet<i64>) {
        let mut todo: Vec<(Day, i64)> = self.moves.iter().filter(|m| m.kind == Kind::Change && !m.canceled && new.contains(&m.id)).map(|m| (m.date, m.id)).collect();
        todo.sort_unstable();
        for (_, id) in todo {
            let Ok(n) = self.moves.binary_search_by_key(&id, |m| m.id) else { continue };
            let before = self.around(&self.moves[n]).0;
            self.moves[n].set.settle(&before);
        }
    }

    /// The last day of work, and the move that says so.
    pub fn exit(&self, p: i64) -> Option<(Day, i64)> {
        self.live(p).find(|m| m.kind == Kind::Exit).map(|m| (m.date, m.id))
    }

    /// Leaves by day, ended by a return, their own last day or the exit.
    pub fn leaves(&self, p: i64) -> Vec<LeaveSpan> {
        let exit = self.exit(p).map(|e| e.0);
        let mut out: Vec<LeaveSpan> = vec![];
        for m in self.live(p) {
            match m.kind {
                Kind::Leave => out.push(LeaveSpan { from: m.date, to: m.until, kind: m.leave.clone(), id: m.id, returned: false }),
                Kind::Return => {
                    if let Some(l) = out.last_mut().filter(|l| l.from < m.date && l.to.is_none_or(|t| m.date <= day::plus(t, 1))) {
                        l.to = Some(day::plus(m.date, -1));
                        l.returned = true;
                    }
                }
                _ => {}
            }
        }
        for l in &mut out {
            if let Some(e) = exit.filter(|e| l.to.is_none_or(|t| t > *e)) {
                l.to = Some(e);
            }
        }
        out
    }

    pub fn status(&self, p: &Person, d: Day) -> Status {
        if d < p.joined {
            return Status::Planned;
        }
        if self.exit(p.id).is_some_and(|(e, _)| d > e) {
            return Status::Left;
        }
        if let Some(l) = self.leaves(p.id).into_iter().find(|l| l.from <= d && l.to.is_none_or(|t| d <= t)) {
            return Status::Leave(l.kind);
        }
        if p.probation.is_some_and(|x| d <= x) { Status::Probation } else { Status::Active }
    }

    /// Counted in the headcount: joined and not left. A leave counts.
    pub fn here(&self, p: &Person, d: Day) -> bool {
        p.joined <= d && self.exit(p.id).is_none_or(|(e, _)| d <= e)
    }

    /// Whole months of service. None before joining and in the first month.
    pub fn tenure(&self, p: &Person, d: Day) -> Option<i32> {
        let end = self.exit(p.id).map(|(e, _)| day::plus(e, 1)).filter(|e| *e < d).unwrap_or(d);
        Some(day::months_between(p.joined, end)).filter(|n| *n > 0)
    }

    /// From joining to the exit, cut wherever the org or the lead changes.
    pub fn spans(&self, p: &Person) -> Vec<Span> {
        let exit = self.exit(p.id).map(|e| e.0);
        let mut out = vec![Span { from: p.joined, to: exit, attrs: p.base.clone(), by: Ref::Hire(p.id) }];
        for m in self.live(p.id).filter(|m| m.kind == Kind::Change) {
            let mut a = out[out.len() - 1].attrs.clone();
            m.set.apply(&mut a);
            let last = out.len() - 1;
            let same = (a.org, a.lead) == (out[last].attrs.org, out[last].attrs.lead);
            if same || out[last].from >= m.date {
                out[last].attrs = a;
                if !same {
                    out[last].by = Ref::Move(m.id);
                }
            } else {
                out[last].to = Some(day::plus(m.date, -1));
                out.push(Span { from: m.date, to: exit, attrs: a, by: Ref::Move(m.id) });
            }
        }
        out
    }

    // ---------- orgs ----------

    pub fn children(&self, id: i64) -> impl Iterator<Item = &Org> {
        self.orgs.iter().filter(move |o| o.parent == Some(id))
    }

    /// The org and everything under it.
    pub fn under(&self, id: i64) -> HashSet<i64> {
        let mut out = HashSet::from([id]);
        let mut next = vec![id];
        while let Some(x) = next.pop() {
            next.extend(self.children(x).map(|o| o.id).filter(|o| out.insert(*o)));
        }
        out
    }

    /// From the top down to the org itself. Ends at a loop instead of running forever.
    pub fn line(&self, id: i64) -> Vec<&Org> {
        let mut out = vec![];
        let mut at = self.org(id);
        while let Some(o) = at.filter(|_| out.len() <= self.orgs.len()) {
            out.push(o);
            at = o.parent.and_then(|p| self.org(p));
        }
        out.reverse();
        out
    }

    /// Direct members on a day, the lead first.
    pub fn members(&self, id: i64, d: Day) -> Vec<&Person> {
        let mut out: Vec<(&Person, bool)> = self.people.iter().filter(|p| self.here(p, d)).map(|p| (p, self.attrs(p, d))).filter(|(_, a)| a.org == Some(id)).map(|(p, a)| (p, a.lead)).collect();
        out.sort_by_key(|(p, lead)| (!lead, p.joined, p.id));
        out.into_iter().map(|(p, _)| p).collect()
    }

    /// Was anyone ever in it, or will be? Canceled moves do not count.
    pub fn used(&self, id: i64) -> bool {
        self.people.iter().any(|p| p.base.org == Some(id) || self.live(p.id).any(|m| m.set.org == Some(Some(id))))
    }

    /// Everyone counted on a day. With an org, only those in it and under it.
    pub fn crowd(&self, org: Option<i64>, d: Day) -> HashSet<i64> {
        let inside = org.filter(|o| *o != COMPANY).map(|o| self.under(o));
        self.people.iter().filter(|p| self.here(p, d)).filter(|p| inside.as_ref().is_none_or(|i| self.org_on(p, d).is_some_and(|o| i.contains(&o)))).map(|p| p.id).collect()
    }

    /// The five months before and this one. `total` = the one before + came − left, always.
    pub fn months(&self, org: Option<i64>, today: Day) -> Vec<MonthRow> {
        let first = today.with_day(1).unwrap_or(today);
        let end = |back: i32| if back == 0 { today } else { day::last_of_month(day::plus_months(first, -back)) };
        let mut before = self.crowd(org, end(6));
        (0..6)
            .rev()
            .map(|back| {
                let now = self.crowd(org, end(back));
                let pick = |a: &HashSet<i64>, b: &HashSet<i64>| {
                    let mut v: Vec<i64> = a.difference(b).copied().collect();
                    v.sort_unstable();
                    v
                };
                let row = MonthRow { end: end(back), total: now.len(), came: pick(&now, &before), left: pick(&before, &now) };
                before = now;
                row
            })
            .collect()
    }

    /// Days after today on which the chart changes, and by how many moves. An exit shows on the day after.
    pub fn dates(&self, today: Day) -> Vec<(Day, usize)> {
        let mut out: std::collections::BTreeMap<Day, usize> = Default::default();
        let mut add = |d: Day| if d > today { *out.entry(d).or_default() += 1 };
        for p in &self.people {
            add(p.joined);
            for m in self.live(p.id) {
                match m.kind {
                    Kind::Exit => add(day::plus(m.date, 1)),
                    Kind::Change => {
                        let (a, b) = self.around(m);
                        if (a.org, a.lead, &a.post, &a.rank) != (b.org, b.lead, &b.post, &b.rank) {
                            add(m.date);
                        }
                    }
                    _ => {}
                }
            }
        }
        for o in &self.orgs {
            o.starts.into_iter().for_each(&mut add);
            o.ends.into_iter().for_each(|e| add(day::plus(e, 1)));
        }
        out.into_iter().collect()
    }

    /// A day after everything that is planned.
    pub fn far(&self, today: Day) -> Day {
        let moves = self.moves.iter().filter(|m| !m.canceled).map(|m| m.date);
        let orgs = self.orgs.iter().flat_map(|o| [o.starts, o.ends]).flatten();
        day::plus(self.people.iter().map(|p| p.joined).chain(moves).chain(orgs).max().unwrap_or(today).max(today), 1)
    }

    pub fn todo(&self, today: Day) -> Vec<Todo> {
        let far = self.far(today);
        let mut out = vec![];
        let mut late: HashMap<i64, bool> = HashMap::new();
        let mut ends: HashMap<i64, Day> = HashMap::new();
        for p in &self.people {
            if self.here(p, far) {
                let a = self.attrs(p, far);
                a.org.into_iter().for_each(|o| *late.entry(o).or_default() |= a.lead);
            }
            for (o, to) in self.spans(p).iter().filter(|s| s.attrs.lead).filter_map(|s| s.attrs.org.zip(s.to)) {
                let e = ends.entry(o).or_insert(to);
                *e = to.max(*e);
            }
        }
        for o in self.orgs.iter().filter(|o| o.on(far) && late.get(&o.id) == Some(&false)) {
            let date = ends.get(&o.id).map(|e| day::plus(*e, 1)).filter(|d| *d > today);
            out.push(Todo { kind: "lead", org: Some(o.id), person: None, date });
        }
        for p in self.people.iter().filter(|p| self.here(p, today)) {
            let planned = self.live(p.id).any(|m| m.date > today && matches!(m.set.org, Some(Some(_))));
            if self.attrs(p, today).org.is_none() && !planned {
                out.push(Todo { kind: "org", org: None, person: Some(p.id), date: None });
            }
        }
        let soon = day::plus(today, 30);
        for p in self.people.iter().filter(|p| self.here(p, today)) {
            if let Some(d) = p.probation.filter(|d| (today..=soon).contains(d)) {
                out.push(Todo { kind: "probation", org: None, person: Some(p.id), date: Some(d) });
            }
        }
        for p in self.people.iter().filter(|p| self.here(p, today) && self.exit(p.id).is_none()) {
            if let Some(d) = p.contract.filter(|d| *d <= soon) {
                out.push(Todo { kind: "contract", org: None, person: Some(p.id), date: Some(d) });
            }
        }
        out
    }

    /// From tomorrow, for 30 days.
    pub fn coming(&self, today: Day) -> Vec<Coming> {
        let soon = day::plus(today, 30);
        let near = |d: Day| d > today && d <= soon;
        let mut out = vec![];
        for p in &self.people {
            if near(p.joined) {
                out.push(Coming { date: p.joined, kind: "hire", person: p.id, id: Some(Ref::Hire(p.id)), years: 0 });
            }
            for m in self.live(p.id).filter(|m| m.kind != Kind::Note && near(m.date)) {
                out.push(Coming { date: m.date, kind: m.kind.id(), person: p.id, id: Some(Ref::Move(m.id)), years: 0 });
            }
            for back in self.returns(p.id).into_iter().map(|(d, _)| d).filter(|d| near(*d)) {
                out.push(Coming { date: back, kind: "return", person: p.id, id: None, years: 0 });
            }
            for years in (soon.year() - p.joined.year() - 1).max(1)..=(soon.year() - p.joined.year()) {
                let d = day::plus_months(p.joined, years * 12);
                if near(d) && self.here(p, d) {
                    out.push(Coming { date: d, kind: "anniversary", person: p.id, id: None, years });
                }
            }
        }
        out.sort_by_key(|x| (x.date, x.person));
        out
    }

    /// Days on which a leave with a last day ends by itself, and that leave. None when the person leaves before.
    pub fn returns(&self, p: i64) -> Vec<(Day, i64)> {
        let exit = self.exit(p).map(|e| e.0);
        self.leaves(p).into_iter().filter(|l| !l.returned).filter_map(|l| Some((day::plus(l.to?, 1), l.id))).filter(|(d, _)| exit.is_none_or(|e| *d <= e)).collect()
    }

    // ---------- rules ----------

    /// Every rule over everything, as it would be after the change. `fresh` is what is new or changed: it takes the blame.
    pub fn check(&self, fresh: &HashSet<Ref>) -> Vec<Problem> {
        let mut out = vec![];
        self.check_orgs(fresh, &mut out);
        let mut leads: HashMap<i64, Vec<(Span, i64)>> = HashMap::new();
        for p in &self.people {
            self.check_person(p, fresh, &mut out);
            for s in self.spans(p).into_iter().filter(|s| s.to.is_none_or(|t| s.from <= t)) {
                match s.attrs.org {
                    None if s.attrs.lead => out.push(Problem { code: "lead_no_org", by: s.by, vars: vec![("name", p.name.clone())], fix: None }),
                    None => {}
                    Some(o) => {
                        self.check_period(p, &s, o, fresh, &mut out);
                        if s.attrs.lead {
                            leads.entry(o).or_default().push((s, p.id));
                        }
                    }
                }
            }
        }
        for (org, mut list) in leads {
            list.sort_by_key(|(s, p)| (s.from, *p));
            // One of the others is enough to say why.
            let mut told = HashSet::new();
            for (n, (a, pa)) in list.iter().enumerate() {
                for (b, pb) in list.iter().skip(n + 1).filter(|(b, pb)| pb != pa && overlap((a.from, a.to), (b.from, b.to))) {
                    let blame_a = fresh.contains(&a.by) && (!fresh.contains(&b.by) || a.by > b.by);
                    let ((mine, me), other) = if blame_a { ((a, pa), pb) } else { ((b, pb), pa) };
                    if !told.insert(mine.by) {
                        continue;
                    }
                    let name = |id: i64| self.person(id).map(|p| p.name.clone()).unwrap_or_default();
                    let from = a.from.max(b.from);
                    let vars = vec![("name", name(*me)), ("other", name(*other)), ("org", self.org(org).map(|o| o.name.clone()).unwrap_or_default()), ("date", day::write(from))];
                    out.push(Problem { code: "two_leads", by: mine.by, vars, fix: Some((*other, from)) });
                }
            }
        }
        self.check_numbers(fresh, &mut out);
        self.blame(fresh, &mut out);
        let mut seen = HashSet::new();
        out.retain(|p| seen.insert((p.code, p.by, p.vars.clone())));
        out
    }

    fn check_numbers(&self, fresh: &HashSet<Ref>, out: &mut Vec<Problem>) {
        let mut taken: HashMap<&str, &Person> = HashMap::new();
        for p in &self.people {
            let Some(number) = p.number.as_deref() else { continue };
            let Some(first) = taken.insert(number, p) else { continue };
            let (by, other) = if fresh.contains(&Ref::Hire(first.id)) && !fresh.contains(&Ref::Hire(p.id)) { (first, p) } else { (p, first) };
            out.push(Problem { code: "number_taken", by: Ref::Hire(by.id), vars: vec![("number", number.into()), ("name", other.name.clone())], fix: None });
        }
    }

    /// Something saved earlier may be what breaks a rule now. Then what is new for the same person made it so.
    fn blame(&self, fresh: &HashSet<Ref>, out: &mut [Problem]) {
        let whose = |r: Ref| match r {
            Ref::Hire(p) => Some(p),
            Ref::Move(m) => self.get(m).map(|m| m.person),
            Ref::Org(_) => None,
        };
        for p in out.iter_mut().filter(|p| !fresh.is_empty() && !fresh.contains(&p.by)) {
            let latest = |who: i64| fresh.iter().copied().filter(|r| whose(*r) == Some(who)).max();
            if let Some(r) = whose(p.by).and_then(latest).or_else(|| p.fix.and_then(|(other, _)| latest(other))) {
                p.by = r;
            }
        }
    }

    fn check_person(&self, p: &Person, fresh: &HashSet<Ref>, out: &mut Vec<Problem>) {
        let hire = Ref::Hire(p.id);
        let blame = |r: Ref| if fresh.contains(&r) || !fresh.contains(&hire) { r } else { hire };
        let exit = self.exit(p.id);
        for end in [p.probation, p.contract].into_iter().flatten().filter(|d| *d < p.joined) {
            out.push(Problem { code: "end_before_joined", by: hire, vars: vec![("name", p.name.clone()), ("date", day::write(end)), ("joined", day::write(p.joined))], fix: None });
        }
        let mut open: Option<(Day, Option<Day>, i64)> = None;
        for m in self.live(p.id) {
            let id = Ref::Move(m.id);
            let mut vars = vec![("name", p.name.clone()), ("date", day::write(m.date))];
            let mut add = |code, by, mut more: Vec<(&'static str, String)>| {
                more.extend(vars.clone());
                out.push(Problem { code, by, vars: more, fix: None });
            };
            if m.date < p.joined {
                add("before_joined", blame(id), vec![("joined", day::write(p.joined))]);
            }
            if let Some((e, exit_id)) = exit.filter(|(_, x)| *x != m.id) {
                let more = vec![("exit", day::write(e))];
                if m.kind == Kind::Exit {
                    let first_is_new = !fresh.contains(&id) && fresh.contains(&Ref::Move(exit_id));
                    let (by, other) = if first_is_new { (Ref::Move(exit_id), m.date) } else { (id, e) };
                    add("exit_twice", by, vec![("exit", day::write(other))]);
                } else if m.date > e {
                    let by_exit = fresh.contains(&Ref::Move(exit_id)) && !fresh.contains(&id);
                    if by_exit { add("exit_has_later", Ref::Move(exit_id), more) } else { add("after_exit", id, more) }
                }
            }
            match m.kind {
                Kind::Leave => {
                    if m.until.is_some_and(|u| u < m.date) {
                        add("leave_ends_early", id, vec![]);
                    }
                    if let Some((from, to, open_id)) = open.filter(|(_, to, _)| to.is_none_or(|t| m.date <= t)) {
                        let first_is_new = !fresh.contains(&id) && fresh.contains(&Ref::Move(open_id));
                        let (by, from, to) = if first_is_new { (Ref::Move(open_id), m.date, m.until) } else { (id, from, to) };
                        add(if to.is_some() { "leave_overlap" } else { "leave_open" }, by, vec![("from", day::write(from)), ("to", to.map(day::write).unwrap_or_default())]);
                    }
                    open = Some((m.date, m.until, m.id));
                }
                Kind::Return => match &mut open {
                    Some((from, to, _)) if *from < m.date && to.is_none_or(|t| m.date <= day::plus(t, 1)) => *to = Some(day::plus(m.date, -1)),
                    Some((from, _, _)) if *from >= m.date => add("return_early", id, vec![("from", day::write(*from))]),
                    _ => add("not_on_leave", id, vec![]),
                },
                Kind::Change if fresh.contains(&id) => {
                    let (a, b) = self.around(m);
                    if a == b {
                        add("no_change", id, vec![]);
                    }
                }
                _ => {}
            }
            vars.clear();
        }
    }

    fn check_period(&self, p: &Person, s: &Span, org: i64, fresh: &HashSet<Ref>, out: &mut Vec<Problem>) {
        let Some(o) = self.org(org) else { return };
        let by = if fresh.contains(&Ref::Org(org)) && !fresh.contains(&s.by) { Ref::Org(org) } else { s.by };
        let vars = |d: Day| vec![("name", p.name.clone()), ("org", o.name.clone()), ("date", day::write(d))];
        if let Some(x) = o.starts.filter(|x| s.from < *x) {
            out.push(Problem { code: if matches!(by, Ref::Org(_)) { "org_people_before" } else { "org_not_started" }, by, vars: vars(x), fix: None });
        }
        if let Some(x) = o.ends.filter(|x| s.to.is_none_or(|t| t > *x)) {
            out.push(Problem { code: if matches!(by, Ref::Org(_)) { "org_people_after" } else { "org_ended" }, by, vars: vars(x), fix: None });
        }
    }

    fn check_orgs(&self, fresh: &HashSet<Ref>, out: &mut Vec<Problem>) {
        for o in self.orgs.iter().filter(|o| o.id != COMPANY) {
            let by = Ref::Org(o.id);
            let mut add = |code, by, vars: Vec<(&'static str, String)>| out.push(Problem { code, by, vars: vars.into_iter().chain([("org", o.name.clone())]).collect(), fix: None });
            let line = self.line(o.id);
            if line.first().is_none_or(|top| top.id != COMPANY) {
                add("org_loop", by, vec![]);
                continue;
            }
            if line.len() > DEPTH_MAX {
                add("org_deep", by, vec![("n", DEPTH_MAX.to_string())]);
            }
            if o.starts.zip(o.ends).is_some_and(|(s, e)| s > e) {
                add("org_ends_early", by, vec![]);
            }
            let Some(up) = o.parent.and_then(|p| self.org(p)) else { continue };
            let starts_before = up.starts.is_some_and(|s| o.starts.is_none_or(|x| x < s));
            let ends_after = up.ends.is_some_and(|e| o.ends.is_none_or(|x| x > e));
            if starts_before || ends_after {
                let blamed = if fresh.contains(&Ref::Org(up.id)) && !fresh.contains(&by) { Ref::Org(up.id) } else { by };
                add("org_outside", blamed, vec![("parent", up.name.clone())]);
            }
            if self.children(up.id).any(|x| x.id < o.id && x.name == o.name) {
                add("org_same_name", by, vec![("parent", up.name.clone())]);
            }
        }
    }
}
