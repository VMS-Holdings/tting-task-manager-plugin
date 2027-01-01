//! What the numbers say. Everything here is counted by code: which videos took off, which own reels won, how the versions of a trial
//! compare, and what to do next. The model is only asked why.
use crate::rpc::Out;
use crate::store::{self, Account, Idea, Measure, Reel, Ref};
use rusqlite::Connection;
use serde_json::{Value, json};

pub const HOUR: i64 = 3_600_000;
/// First numbers of a reel are in after about a day (help.instagram.com/1013292530224018).
pub const SETTLED: i64 = 24 * HOUR;
/// A video took off when it got this many times what its account usually gets.
pub const HIT_TIMES: f64 = 5.0;
/// Used when nobody knows what the account usually gets.
pub const HIT_VIEWS: i64 = 500_000;
/// Fewer own reels than this have no middle worth comparing with.
pub const ENOUGH: usize = 4;
const WIN_TIMES: f64 = 2.0;
const WIN_LEAST: i64 = 10;
/// Numbers taken further apart than this are not of the same age.
const APART: i64 = 12 * HOUR;
const LEAD_TIMES: f64 = 1.3;
const LEAD_VIEWS: i64 = 200;
const COLLECT: usize = 3;
const EACH_FORMAT: usize = 2;
const NEXT: usize = 3;

pub fn times(r: &Ref) -> Option<f64> {
    match (r.views, r.usual) {
        (Some(v), Some(u)) if u > 0 => Some(v as f64 / u as f64),
        _ => None,
    }
}

pub fn hit(r: &Ref) -> bool {
    times(r).map_or(r.views.is_some_and(|v| v >= HIT_VIEWS), |t| t >= HIT_TIMES)
}

impl Measure {
    /// Shares and saves together. Nothing when neither is known.
    pub fn score(&self) -> Option<i64> {
        (self.shares.is_some() || self.saves.is_some()).then(|| self.shares.unwrap_or(0) + self.saves.unwrap_or(0))
    }

    pub fn rate(&self) -> Option<f64> {
        let views = self.views.filter(|v| *v > 0)?;
        Some(self.score()? as f64 * 1000.0 / views as f64)
    }
}

impl Reel {
    pub fn last(&self) -> Option<&Measure> {
        self.measures.last().filter(|m| m.views.is_some() || m.score().is_some())
    }

    /// The last numbers, once the reel was up for a day.
    pub fn settled(&self) -> Option<&Measure> {
        self.last().filter(|m| m.at - self.posted_at >= SETTLED)
    }

    pub fn name(&self) -> &str {
        [&self.title, &self.hook, &self.url].into_iter().find(|x| !x.is_empty()).map_or("", |x| x.as_str())
    }
}

pub fn middle(mut of: Vec<f64>) -> Option<f64> {
    of.sort_by(f64::total_cmp);
    let n = of.len();
    match n {
        0 => None,
        _ if n % 2 == 1 => Some(of[n / 2]),
        _ => Some((of[n / 2 - 1] + of[n / 2]) / 2.0),
    }
}

/// What the own reels usually get. Trial reels are left out: only people who do not follow see them.
#[derive(Debug, Clone, Default)]
pub struct Usual {
    pub n: usize,
    pub views: Option<f64>,
    pub score: Option<f64>,
    pub rate: Option<f64>,
}

pub fn usual<'a>(reels: impl Iterator<Item = &'a Reel>) -> Usual {
    let all: Vec<&Measure> = reels.filter(|r| !r.trial).filter_map(Reel::settled).collect();
    let mid = |f: &dyn Fn(&Measure) -> Option<f64>| middle(all.iter().filter_map(|m| f(m)).collect());
    Usual { n: all.len(), views: mid(&|m| m.views.map(|v| v as f64)), score: mid(&|m| m.score().map(|v| v as f64)), rate: mid(&Measure::rate) }
}

pub struct Book {
    pub now: i64,
    pub aim: String,
    pub formats: Vec<String>,
    pub account: Account,
    pub refs: Vec<Ref>,
    pub reels: Vec<Reel>,
    pub ideas: Vec<Idea>,
    pub usual: Usual,
}

/// One reel of a trial: the original or a version of it.
struct Row<'a> {
    idea: Option<&'a Idea>,
    reel: Option<&'a Reel>,
    /// The numbers taken when it was as old as the others.
    at: Option<&'a Measure>,
}

impl Row<'_> {
    fn age(&self) -> Option<i64> {
        Some(self.at?.at - self.reel?.posted_at)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    Todo,
    /// Posted, but not for a day yet, or without numbers.
    Waiting,
    /// Only the original is there to compare with, and it was seen by followers too.
    Mixed,
    /// Only the original is there to compare with, and its numbers are of another age.
    Apart,
    Few,
    Close,
    /// The idea that leads. Nothing: the original does.
    Lead(Option<i64>),
}

impl Verdict {
    fn name(&self) -> &'static str {
        match self {
            Verdict::Todo => "todo",
            Verdict::Waiting => "waiting",
            Verdict::Mixed => "mixed",
            Verdict::Apart => "apart",
            Verdict::Few => "few",
            Verdict::Close => "close",
            Verdict::Lead(_) => "lead",
        }
    }
}

pub struct Trial<'a> {
    pub base: &'a Reel,
    rows: Vec<Row<'a>>,
    pub verdict: Verdict,
}

pub struct Step {
    pub key: &'static str,
    pub name: String,
    pub n: usize,
    pub tab: &'static str,
    pub id: Option<i64>,
}

impl Book {
    pub fn read(c: &Connection, now: i64) -> Out<Book> {
        let reels = store::reels(c)?;
        Ok(Book {
            now,
            aim: store::aim(c)?,
            formats: store::formats(c)?,
            account: store::account(c)?,
            refs: store::refs(c)?,
            usual: usual(reels.iter()),
            reels,
            ideas: store::ideas(c)?,
        })
    }

    pub fn empty(&self) -> bool {
        self.aim.is_empty() && self.refs.is_empty() && self.reels.is_empty() && self.ideas.is_empty()
    }

    pub fn reel(&self, id: i64) -> Option<&Reel> {
        self.reels.iter().find(|r| r.id == id)
    }

    /// Ideas and versions made from a reel go with it.
    pub fn made_from<'a>(&'a self, reels: &'a [i64]) -> impl Iterator<Item = &'a Idea> {
        self.ideas.iter().filter(|i| i.from_id.is_some_and(|id| reels.contains(&id)))
    }

    pub fn sample(&self) -> usize {
        self.refs.iter().filter(|x| x.sample).count() + self.reels.iter().filter(|x| x.sample).count() + self.ideas.iter().filter(|x| x.sample).count()
    }

    /// Shared and saved at least twice as much as usual, and not only because more people saw it.
    pub fn won(&self, r: &Reel) -> bool {
        if self.usual.n < ENOUGH || r.trial {
            return false;
        }
        let Some(m) = r.settled() else { return false };
        let (Some(score), Some(mid)) = (m.score(), self.usual.score) else { return false };
        score >= WIN_LEAST && score as f64 >= mid * WIN_TIMES && m.rate().zip(self.usual.rate).is_none_or(|(a, b)| a >= b)
    }

    pub fn winners(&self) -> Vec<&Reel> {
        let mut all: Vec<&Reel> = self.reels.iter().filter(|r| self.won(r)).collect();
        all.sort_by_key(|r| std::cmp::Reverse(r.settled().and_then(Measure::score)));
        all
    }

    /// Posted a day ago or more, and nobody wrote the numbers down.
    fn no_numbers(&self) -> Vec<&Reel> {
        self.reels.iter().filter(|r| self.now - r.posted_at >= SETTLED && r.settled().is_none()).collect()
    }

    pub fn todo(&self, version: bool) -> impl Iterator<Item = &Idea> {
        self.ideas.iter().filter(move |i| i.version == version && !i.suggested && i.reel_id.is_none())
    }

    pub fn trials(&self) -> Vec<Trial<'_>> {
        let mut out: Vec<Trial> = vec![];
        for idea in self.ideas.iter().filter(|i| i.version && !i.suggested) {
            let Some(base) = idea.from_id.and_then(|id| self.reel(id)) else { continue };
            if !out.iter().any(|t| t.base.id == base.id) {
                out.push(self.trial(base));
            }
        }
        out
    }

    fn trial<'a>(&'a self, base: &'a Reel) -> Trial<'a> {
        let mut rows = vec![Row { idea: None, reel: Some(base), at: None }];
        let versions = self.ideas.iter().rev().filter(|i| i.version && !i.suggested && i.from_id == Some(base.id));
        rows.extend(versions.map(|i| Row { idea: Some(i), reel: i.reel_id.and_then(|id| self.reel(id)), at: None }));
        let ages = |r: &Reel| r.measures.iter().filter(|m| m.views.is_some()).map(|m| m.at - r.posted_at).filter(|a| *a >= SETTLED).max();
        // Compared as old as the youngest one is.
        let age = rows.iter().filter_map(|x| ages(x.reel?)).min();
        for x in &mut rows {
            let (Some(r), Some(age)) = (x.reel, age) else { continue };
            let old = |m: &&Measure| m.views.is_some() && m.at - r.posted_at >= SETTLED;
            x.at = r.measures.iter().filter(old).min_by_key(|m| (m.at - r.posted_at - age).abs());
        }
        let verdict = verdict(&rows);
        Trial { base, rows, verdict }
    }

    fn formats_json(&self) -> Vec<Value> {
        let mut names = self.formats.clone();
        for r in &self.reels {
            if !r.format.is_empty() && !names.iter().any(|n| n.to_lowercase() == r.format.to_lowercase()) {
                names.push(r.format.clone());
            }
        }
        let mut all: Vec<(String, Usual)> = names.into_iter().map(|n| {
            let u = usual(self.reels.iter().filter(|r| r.format.to_lowercase() == n.to_lowercase()));
            (n, u)
        }).collect();
        all.sort_by(|a, b| (b.1.n >= EACH_FORMAT, b.1.views.unwrap_or(-1.0)).partial_cmp(&(a.1.n >= EACH_FORMAT, a.1.views.unwrap_or(-1.0))).unwrap_or(std::cmp::Ordering::Equal));
        all.iter().map(|(n, u)| json!({ "name": n, "listed": self.formats.contains(n), "n": u.n, "views": whole(u.views), "rate": u.rate, "enough": u.n >= EACH_FORMAT })).collect()
    }

    pub fn next(&self, token_ended: bool) -> Vec<Step> {
        let step = |key, tab| Step { key, name: String::new(), n: 0, tab, id: None };
        let mut out = vec![];
        if token_ended {
            out.push(step("reconnect", "aim"));
        }
        if self.aim.is_empty() {
            out.push(step("aim", "aim"));
        }
        let winners = self.winners();
        if let Some(r) = winners.iter().find(|r| r.why.is_empty()) {
            out.push(Step { name: r.name().into(), id: Some(r.id), ..step("why", "wins") });
        }
        let tried = |r: &Reel| self.ideas.iter().any(|i| i.version && i.from_id == Some(r.id));
        if self.account.trial() != Some(false)
            && let Some(r) = winners.iter().find(|r| !tried(r))
        {
            out.push(Step { name: r.name().into(), id: Some(r.id), ..step("trial", "trials") });
        }
        let blank = self.no_numbers();
        if let Some(r) = blank.first() {
            out.push(Step { name: r.name().into(), n: blank.len(), id: Some(r.id), ..step("numbers", "wins") });
        }
        let used = |r: &Ref| self.ideas.iter().any(|i| i.ref_id == Some(r.id));
        if let Some(r) = self.refs.iter().find(|r| hit(r) && !r.hook.is_empty() && !used(r)) {
            out.push(Step { name: if r.creator.is_empty() { store::line(&r.hook, 40) } else { r.creator.clone() }, id: Some(r.id), ..step("idea", "refs") });
        }
        let hits = self.refs.iter().filter(|r| hit(r)).count();
        if hits < COLLECT {
            out.push(Step { n: COLLECT - hits, ..step("collect", "refs") });
        }
        let todo = self.todo(false).count();
        if todo > 0 {
            out.push(Step { n: todo, ..step("shoot", "ideas") });
        }
        if self.formats.len() < 2 {
            out.push(step("formats", "aim"));
        }
        out.truncate(NEXT);
        out
    }

    pub fn ref_json(&self, r: &Ref) -> Value {
        let ideas = self.ideas.iter().filter(|i| i.ref_id == Some(r.id) && !i.suggested).count();
        json!({ "id": r.id, "url": r.url, "creator": r.creator, "views": r.views, "usual": r.usual, "times": times(r), "hit": hit(r), "hook": r.hook, "place": r.place,
            "flow": r.flow, "format": r.format, "note": r.note, "ideas": ideas, "sample": r.sample })
    }

    pub fn reel_json(&self, r: &Reel) -> Value {
        let m = r.last();
        let get = |f: fn(&Measure) -> Option<i64>| m.and_then(f);
        json!({
            "id": r.id, "insta": r.media_id.is_some(), "url": r.url, "title": r.title, "name": r.name(), "posted_at": r.posted_at, "posted": store::write_time(r.posted_at),
            "hook": r.hook, "topic": r.topic, "format": r.format, "place": r.place, "flow": r.flow, "trial": r.trial, "follows": r.follows, "why": r.why, "why_by": r.why_by, "sample": r.sample,
            "views": get(|m| m.views), "reach": get(|m| m.reach), "likes": get(|m| m.likes), "comments": get(|m| m.comments), "shares": get(|m| m.shares), "saves": get(|m| m.saves),
            "score": m.and_then(Measure::score), "rate": m.and_then(Measure::rate), "measured_at": m.map(|m| m.at), "settled": r.settled().is_some(),
            "hours_left": ((SETTLED - (self.now - r.posted_at)).max(0) + HOUR - 1) / HOUR, "won": self.won(r),
            "times": r.settled().and_then(|m| m.score()).zip(self.usual.score).filter(|_| self.usual.n >= ENOUGH && !r.trial).and_then(|(a, b)| (b > 0.0).then(|| a as f64 / b)),
        })
    }

    pub fn idea_json(&self, i: &Idea) -> Value {
        let from = i.from_id.and_then(|id| self.reel(id));
        json!({ "id": i.id, "version": i.version, "suggested": i.suggested, "ref_id": i.ref_id, "from_id": i.from_id, "from": from.map(Reel::name), "changed": i.changed, "title": i.title,
            "hook": i.hook, "place": i.place, "flow": i.flow, "format": i.format, "credit": i.credit, "reel_id": i.reel_id, "sample": i.sample })
    }

    pub fn trial_json(&self, t: &Trial) -> Value {
        let compares = matches!(t.verdict, Verdict::Lead(_) | Verdict::Close | Verdict::Few);
        let row = |x: &Row| {
            let out = first(&t.rows).filter(|_| compares && x.at.is_some()).and_then(|f| left_out(x, f));
            let state = match (x.reel, x.at) {
                (None, _) => "todo",
                (_, Some(_)) => "ready",
                (Some(r), None) if self.now - r.posted_at >= SETTLED => "no_numbers",
                _ => "waiting",
            };
            json!({ "idea_id": x.idea.map(|i| i.id), "reel_id": x.reel.map(|r| r.id), "changed": x.idea.and_then(|i| i.changed.clone()),
                "text": x.idea.and_then(|i| Some(i.part(i.changed.as_deref()?))), "state": state, "left_out": out, "trial": x.reel.map(|r| r.trial), "url": x.reel.map(|r| r.url.clone()),
                "hours_left": x.reel.map(|r| ((SETTLED - (self.now - r.posted_at)).max(0) + HOUR - 1) / HOUR), "age_hours": x.age().map(|a| a / HOUR),
                "views": x.at.and_then(|m| m.views), "score": x.at.and_then(Measure::score), "rate": x.at.and_then(Measure::rate), "follows": x.reel.and_then(|r| r.follows) })
        };
        let lead = if let Verdict::Lead(id) = &t.verdict { json!(id) } else { Value::Null };
        json!({ "base_id": t.base.id, "name": t.base.name(), "verdict": t.verdict.name(), "lead": lead, "rows": t.rows.iter().map(row).collect::<Vec<_>>() })
    }

    pub fn json(&self, token_ended: bool) -> Value {
        let next = self.next(token_ended);
        json!({
            "now": self.now, "empty": self.empty(), "sample": self.sample(), "aim": self.aim, "account": self.account.json(), "formats": self.formats_json(),
            "refs": self.refs.iter().map(|r| self.ref_json(r)).collect::<Vec<_>>(), "reels": self.reels.iter().map(|r| self.reel_json(r)).collect::<Vec<_>>(),
            "ideas": self.ideas.iter().map(|i| self.idea_json(i)).collect::<Vec<_>>(), "trials": self.trials().iter().map(|t| self.trial_json(t)).collect::<Vec<_>>(),
            "winners": self.winners().iter().map(|r| r.id).collect::<Vec<_>>(),
            "usual": { "n": self.usual.n, "enough": ENOUGH, "views": whole(self.usual.views), "score": whole(self.usual.score), "rate": self.usual.rate },
            "next": next.iter().map(|s| json!({ "key": s.key, "name": s.name, "n": s.n, "tab": s.tab, "id": s.id })).collect::<Vec<_>>(),
        })
    }
}

fn whole(n: Option<f64>) -> Option<i64> {
    n.map(|n| n.round() as i64)
}

/// Why a row with numbers is not compared: followers saw it too, only others saw it, or its numbers are of another age.
fn left_out(x: &Row, first: &Row) -> Option<&'static str> {
    let trial = |x: &Row| x.reel.is_some_and(|r| r.trial);
    match (trial(x), trial(first)) {
        (false, true) => Some("followers"),
        (true, false) => Some("trial"),
        _ => x.age().zip(first.age()).is_none_or(|(a, b)| (a - b).abs() > APART).then_some("age"),
    }
}

fn first<'a, 'b>(rows: &'b [Row<'a>]) -> Option<&'b Row<'a>> {
    rows.iter().find(|x| x.idea.is_some() && x.at.is_some())
}

/// Reels are compared only when they were as old and shown to the same kind of people.
fn verdict(rows: &[Row]) -> Verdict {
    if rows.iter().filter(|x| x.idea.is_some()).all(|x| x.reel.is_none()) {
        return Verdict::Todo;
    }
    let Some(first) = first(rows) else { return Verdict::Waiting };
    let mut all: Vec<&Row> = rows.iter().filter(|x| x.at.is_some() && left_out(x, first).is_none()).collect();
    if all.len() < 2 {
        return match rows.iter().find(|x| x.at.is_some() && x.idea.map(|i| i.id) != first.idea.map(|i| i.id)).map(|x| left_out(x, first)) {
            None => Verdict::Waiting,
            Some(Some("age")) => Verdict::Apart,
            Some(_) => Verdict::Mixed,
        };
    }
    let views = |x: &Row| x.at.and_then(|m| m.views).unwrap_or(0);
    let rate = |x: &Row| x.at.and_then(Measure::rate);
    all.sort_by_key(|x| std::cmp::Reverse(views(x)));
    let (top, second) = (all[0], all[1]);
    if views(top) < LEAD_VIEWS {
        return Verdict::Few;
    }
    let ahead = views(top) as f64 >= views(second) as f64 * LEAD_TIMES && rate(top).zip(rate(second)).is_none_or(|(a, b)| a >= b);
    if ahead { Verdict::Lead(top.idea.map(|i| i.id)) } else { Verdict::Close }
}
