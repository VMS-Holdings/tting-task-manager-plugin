//! Where the project is going: the days tasks will take as things stand, how far it is and what is late. Nothing here is saved.
use crate::board::{Board, Graph, Phase, Task};
use crate::ctx::{Cal, Ctx};
use crate::day::{self, Day, Off};
use std::collections::{HashMap, HashSet};

/// Lines of one kind among what is late.
const SPOTS: usize = 5;
/// Fewer days than this with two tasks at once are not worth a word.
const OVERLAP: i64 = 3;
const SOON: i64 = 7;

/// Expected first and last day of every open task with days.
pub type Dates = HashMap<i64, (Day, Day)>;

/// What changes of the schedule ask for. The tasks themselves stay as they are saved.
#[derive(Debug, Default, Clone)]
pub struct Wish {
    /// Days left for a task.
    pub days: HashMap<i64, i64>,
    /// The day a task begins, in place of the saved one.
    pub start: HashMap<i64, Day>,
    /// A task and one it no longer waits for.
    pub beside: HashSet<(i64, i64)>,
    /// Tasks left out.
    pub gone: HashSet<i64>,
}

impl Wish {
    fn frees(&self, id: i64) -> bool {
        self.beside.iter().any(|(t, _)| *t == id)
    }

    fn changes(&self, id: i64) -> bool {
        self.days.contains_key(&id) || self.start.contains_key(&id) || self.gone.contains(&id) || self.frees(id)
    }
}

/// Working days left free on purpose between a task and the open ones it waits for, by the saved days. 0: right behind them.
pub fn apart(b: &Board, g: &Graph, off: &Off, t: &Task) -> Option<i64> {
    let until = g.before[&t.id].iter().filter_map(|p| b.task(*p).ok()).filter(|p| !b.done(p)).filter_map(|p| p.due).max()?;
    let begin = t.begin()?;
    Some(if begin <= off.next(until) { 0 } else { off.between(day::plus(until, 1), day::plus(begin, -1)) })
}

/// The first day the tasks before `id` leave free. One it need not wait for, or that is left out, counts from its own first day.
fn free_from(g: &Graph, off: &Off, dates: &Dates, wish: &Wish, id: i64) -> Option<Day> {
    let one = |p: &i64| {
        let (gone, beside) = (wish.gone.contains(p), wish.beside.contains(&(id, *p)));
        let own = dates.get(p).map(|(from, to)| if gone || beside { off.work(*from) } else { off.next(*to) });
        own.max(if gone && !beside { free_from(g, off, dates, wish, *p) } else { None })
    };
    g.before[&id].iter().filter_map(one).max()
}

/// Expected days, with the changes of `wish` in them. Only what comes behind a changed task is ever pulled closer, and only when it
/// was saved right behind the one it waits for.
pub fn forecast(b: &Board, g: &Graph, cal: &Cal, wish: &Wish) -> Dates {
    let (off, base) = (&cal.off, cal.base());
    let (mut out, mut moving) = (Dates::new(), HashSet::new());
    for id in &g.order {
        let Ok(t) = b.task(*id) else { continue };
        let (Some(begin), Some(due), Some(span)) = (t.begin(), t.due, t.span(off)) else {
            continue;
        };
        if b.done(t) {
            continue;
        }
        let behind = g.before[id].iter().any(|p| moving.contains(p));
        if behind || wish.changes(*id) {
            moving.insert(*id);
        }
        let days = wish.days.get(id);
        let dates = if b.phase(t) == Phase::Doing {
            let to = days.map_or(due.max(base), |n| off.end(base, *n));
            (begin.min(to), to)
        } else {
            let first = match wish.start.get(id) {
                Some(d) => off.work(*d),
                None if (behind || wish.frees(*id)) && apart(b, g, off, t) == Some(0) => base,
                None => begin,
            };
            let from = first.max(base).max(free_from(g, off, &out, wish, *id).unwrap_or(base));
            match days {
                None if from == begin => (begin, due),
                n => (from, off.end(from, *n.unwrap_or(&span))),
            }
        };
        out.insert(*id, dates);
    }
    out.retain(|id, _| !wish.gone.contains(id));
    out
}

/// Days left of a task: all of it before it starts, from now on when it is going.
pub fn left(b: &Board, cal: &Cal, t: &Task, dates: &Dates) -> Option<i64> {
    let (_, to) = dates.get(&t.id)?;
    if b.phase(t) == Phase::Doing { Some(cal.off.span(cal.base(), *to)) } else { t.span(&cal.off) }
}

pub fn finish(dates: &Dates) -> Option<Day> {
    dates.values().map(|(_, to)| *to).max()
}

/// The tasks that decide when the project ends: the last ones, and what each of them really waits for.
pub fn spine(b: &Board, g: &Graph, cal: &Cal, dates: &Dates) -> HashSet<i64> {
    let end = finish(dates);
    let mut out = HashSet::new();
    let mut next: Vec<i64> = dates.iter().filter(|(_, d)| Some(d.1) == end).map(|(id, _)| *id).collect();
    while let Some(id) = next.pop() {
        if !out.insert(id) || b.task(id).is_ok_and(|t| b.phase(t) == Phase::Doing) {
            continue;
        }
        let from = dates[&id].0;
        next.extend(g.before[&id].iter().filter(|p| dates.get(p).is_some_and(|(_, to)| cal.off.next(*to) == from)));
    }
    out
}

/// Working days a person still has, over all tasks.
pub fn days_of(b: &Board, cal: &Cal, dates: &Dates, person: Option<i64>) -> i64 {
    let base = cal.base();
    b.live().filter(|t| t.person == person).filter_map(|t| dates.get(&t.id)).map(|(from, to)| cal.off.between(base.max(*from), *to)).sum()
}

/// Working days from now on with two tasks or more.
pub fn overlap_of(b: &Board, cal: &Cal, dates: &Dates, person: i64) -> i64 {
    let spans: Vec<(Day, Day)> = b.live().filter(|t| t.person == Some(person)).filter_map(|t| dates.get(&t.id).copied()).collect();
    let mut ends: Vec<Day> = spans.iter().map(|s| s.1).collect();
    ends.sort_unstable();
    let Some(last) = ends.len().checked_sub(2).map(|i| ends[i]) else {
        return 0;
    };
    let (mut d, mut n) = (cal.base(), 0);
    while d <= last {
        n += i64::from(spans.iter().filter(|(from, to)| *from <= d && d <= *to).count() > 1);
        d = cal.off.next(d);
    }
    n
}

/// Halves go up, and only everything is 100.
pub fn percent(done: usize, total: usize) -> usize {
    if total == 0 {
        return 0;
    }
    let p = (200 * done + total) / (2 * total);
    if done < total { p.min(99) } else { p }
}

pub struct Spot {
    pub kind: &'static str,
    pub text: String,
    pub task: Option<i64>,
    pub person: Option<i64>,
}

pub struct Load {
    /// None: nobody has these.
    pub id: Option<i64>,
    pub name: String,
    pub open: usize,
    pub days: i64,
    pub late: usize,
    pub overlap: i64,
}

pub struct Status {
    pub percent: usize,
    pub done: usize,
    pub total: usize,
    /// Tasks that were due before today, and those of them that are done.
    pub should: (usize, usize),
    pub finish: Option<Day>,
    pub gap: Option<i64>,
    pub last_done: Option<Day>,
    pub late: usize,
    pub spots: Vec<Spot>,
    pub people: Vec<Load>,
}

impl Status {
    pub fn all_done(&self) -> bool {
        self.total > 0 && self.done == self.total
    }
}

pub fn status(b: &Board, g: &Graph, ctx: &Ctx, dates: &Dates) -> Status {
    let cal = &ctx.cal;
    let is_late = |t: &Task| !b.done(t) && t.due.is_some_and(|d| d < cal.today);
    let (total, done) = (b.live().count(), b.live().filter(|t| b.done(t)).count());
    let should: Vec<&Task> = b.live().filter(|t| t.due.is_some_and(|d| d < cal.today)).collect();
    let end = finish(dates);
    let load = |id: Option<i64>, name: String| {
        let open: Vec<&Task> = b.live().filter(|t| t.person == id && !b.done(t)).collect();
        let overlap = id.map_or(0, |id| overlap_of(b, cal, dates, id));
        Load { id, name, open: open.len(), days: days_of(b, cal, dates, id), late: open.iter().filter(|t| is_late(t)).count(), overlap }
    };
    let mut people: Vec<Load> = b.people.iter().map(|p| load(Some(p.id), p.name.clone())).collect();
    people.extend(Some(load(None, String::new())).filter(|l| l.open > 0));
    Status {
        percent: percent(done, total),
        done,
        total,
        should: (should.iter().filter(|t| b.done(t)).count(), should.len()),
        finish: end,
        gap: b.due.zip(end).map(|(due, end)| cal.gap(due, end)),
        last_done: b.live().filter_map(|t| t.done_on).max(),
        late: b.live().filter(|t| is_late(t)).count(),
        spots: spots(b, g, ctx, dates, &people),
        people,
    }
}

fn spots(b: &Board, g: &Graph, ctx: &Ctx, dates: &Dates, people: &[Load]) -> Vec<Spot> {
    let cal = &ctx.cal;
    let mut order: Vec<&Task> = b.live().filter(|t| !b.done(t)).collect();
    order.sort_by_key(|t| b.stage_at(t.stage));
    let mut out = vec![];
    let mut put = |mut all: Vec<Spot>| {
        let more = all.len().saturating_sub(SPOTS);
        all.truncate(SPOTS);
        out.extend(all);
        if more > 0 {
            out.push(Spot { kind: "more", text: ctx.count("common.more", more as i64), task: None, person: None });
        }
    };
    let of = |kind: &'static str, t: &Task, text: String| Spot { kind, text, task: Some(t.id), person: None };
    let title = |t: &Task| ("title", t.title.clone());

    let mut late: Vec<(i64, &Task)> = order.iter().filter_map(|t| Some((cal.late(t.due?), *t))).filter(|(n, _)| *n > 0).collect();
    late.sort_by_key(|(n, t)| (-n, t.due));
    let slips = |id: &i64| {
        let Ok(t) = b.task(*id) else { return false };
        dates.get(id).is_some_and(|(from, to)| Some(*from) > t.begin() || Some(*to) > t.due)
    };
    let line = |(n, t): &(i64, &Task)| {
        let mut text = ctx.say("signal.late", &[("n", n.to_string()), title(t)]);
        let pushed = g.behind(t.id).iter().filter(|id| slips(id)).count();
        if pushed > 0 {
            text = format!("{text} {}", ctx.count("signal.late_push", pushed as i64));
        }
        of("late", t, text)
    };
    put(late.iter().map(line).collect());

    let mut idle: Vec<(Day, &Task)> =
        order.iter().filter(|t| b.phase(t) == Phase::Todo && t.due.is_some_and(|d| cal.late(d) == 0)).filter_map(|t| Some((t.begin()?, *t))).filter(|(d, _)| *d < cal.today).collect();
    idle.sort_by_key(|(d, _)| *d);
    let line = |(d, t): &(Day, &Task)| {
        let yesterday = day::plus(*d, 1) == cal.today;
        let text = if yesterday { ctx.say("signal.not_started_yesterday", &[title(t)]) } else { ctx.say("signal.not_started", &[title(t), ("day", ctx.day(*d))]) };
        of("not_started", t, text)
    };
    put(idle.iter().map(line).collect());

    put(order.iter().filter(|t| !t.blocked.is_empty()).map(|t| of("blocked", t, ctx.say("signal.blocked", &[title(t), ("why", t.blocked.clone())]))).collect());

    let mut busy: Vec<&Load> = people.iter().filter(|p| p.overlap >= OVERLAP).collect();
    busy.sort_by_key(|p| -p.overlap);
    let line = |p: &&Load| Spot { kind: "overlap", text: ctx.say("signal.overlap", &[("n", p.overlap.to_string()), ("name", p.name.clone())]), task: None, person: p.id };
    put(busy.iter().map(line).collect());

    // Also a task that is going on already and has nobody.
    let soon = day::plus(cal.today, SOON);
    let mut nobody: Vec<(Day, &Task)> = order.iter().filter(|t| t.person.is_none()).filter_map(|t| Some((dates.get(&t.id)?.0, *t))).filter(|(from, _)| *from <= soon).collect();
    nobody.sort_by_key(|(from, _)| *from);
    put(nobody.iter().map(|(_, t)| of("nobody", t, ctx.say("signal.nobody", &[title(t)]))).collect());

    let undated = order.iter().filter(|t| t.due.is_none()).count();
    if undated > 0 {
        put(vec![Spot { kind: "no_date", text: ctx.count("signal.no_date", undated as i64), task: None, person: None }]);
    }
    out
}
