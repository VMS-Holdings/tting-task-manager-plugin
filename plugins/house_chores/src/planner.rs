//! Shares the tasks of the coming days out among the people. Only values in and out: the same house always gives the same plan.
use crate::clean::due_day;
use crate::time::{AHEAD, plus, weekday};
use chrono::{Datelike, NaiveDate};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

pub struct Who {
    pub id: i64,
    /// From Monday.
    pub points: [i64; 7],
}

#[derive(Clone, Default)]
pub struct Job {
    pub id: i64,
    pub effort: i64,
    /// Days between two times. With neither this nor `due` nobody plans it.
    pub period: Option<i64>,
    pub due: Option<NaiveDate>,
    pub last: Option<NaiveDate>,
    pub weekdays: Option<Vec<usize>>,
    pub months: Option<Vec<u32>>,
    pub must: bool,
    /// Who may do it, in the order they were made.
    pub able: Vec<i64>,
    /// Whose turn it is, for a task that goes round.
    pub turn: Option<i64>,
    pub waiting: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Slot {
    pub task: i64,
    pub member: i64,
    pub day: NaiveDate,
}

pub struct Ask<'a> {
    pub today: NaiveDate,
    /// The first day to plan freely. Before it only `only` is added.
    pub from: NaiveDate,
    pub only: Option<i64>,
    pub people: &'a [Who],
    pub jobs: &'a [Job],
    /// What stays where it is.
    pub fixed: &'a [Slot],
    /// Who did how much today.
    pub done: &'a [(i64, i64)],
    pub skips: &'a HashSet<(i64, NaiveDate)>,
}

pub fn after(able: &[i64], who: i64) -> Option<i64> {
    able.iter().find(|id| **id > who).or(able.first()).copied()
}

/// The next turn: after the one who did it, or after the one whose turn it was when somebody else did it.
pub fn next_turn(able: &[i64], did: i64, turn: i64) -> Option<i64> {
    after(able, if able.contains(&did) { did } else { turn })
}

/// How late a candidate is, as a fraction.
struct Late {
    group: u8,
    over: i64,
    of: i64,
}

impl Late {
    fn first(&self, other: &Late) -> Ordering {
        self.group.cmp(&other.group).then((other.over * self.of).cmp(&(self.over * other.of)))
    }
}

struct Board<'a> {
    ask: &'a Ask<'a>,
    slots: Vec<Slot>,
    load: HashMap<i64, i64>,
    used: HashMap<i64, i64>,
    last: HashMap<i64, NaiveDate>,
    turn: HashMap<i64, i64>,
}

impl Board<'_> {
    fn late(&self, job: &Job, day: NaiveDate) -> Option<Late> {
        let taken = |s: &Slot| s.task == job.id;
        let off = job.waiting
            || job.months.as_ref().is_some_and(|m| !m.contains(&day.month()))
            || job.weekdays.as_ref().is_some_and(|w| !w.contains(&weekday(day)))
            || self.ask.skips.contains(&(job.id, day))
            || self.slots.iter().any(|s| taken(s) && s.day == day);
        if off {
            return None;
        }
        let group = |rest| if job.must { 0 } else { rest };
        if let Some(period) = job.period {
            // A line a person put on a later day already takes care of this time.
            let ahead = self.slots.iter().any(|s| taken(s) && s.day > day && (s.day - day).num_days() < period);
            let last = *self.last.get(&job.id)?;
            let due = due_day(last, period, job.weekdays.as_deref()) <= day;
            return (due && !ahead).then(|| Late { group: group(2), over: (day - last).num_days(), of: period });
        }
        let due = job.due?;
        (due <= day && !self.slots.iter().any(taken)).then(|| Late { group: group(1), over: (day - due).num_days(), of: 1 })
    }

    fn room(&self, who: &Who, day: NaiveDate) -> i64 {
        who.points[weekday(day)] - self.used.get(&who.id).unwrap_or(&0)
    }

    fn choose(&self, job: &Job, day: NaiveDate) -> Option<i64> {
        let turn = self.turn.get(&job.id).copied();
        let may = |w: &&Who| turn.map_or_else(|| job.able.contains(&w.id), |t| t == w.id);
        let able: Vec<&Who> = self.ask.people.iter().filter(may).collect();
        let fits = |w: &&&Who| w.points[weekday(day)] > 0 && (self.used.get(&w.id).unwrap_or(&0) == &0 || job.effort <= self.room(w, day));
        let mut found: Vec<&Who> = able.iter().filter(fits).copied().collect();
        if found.is_empty() && job.must {
            let most = able.iter().map(|w| self.room(w, day)).max()?;
            found = able.into_iter().filter(|w| self.room(w, day) == most).collect();
        }
        // Compares (load + effort) / points of the week. Nobody with a week of zeros comes before the others.
        let share = |w: &Who| (self.load.get(&w.id).unwrap_or(&0) + job.effort, w.points.iter().sum::<i64>());
        let even = |a: &Who, b: &Who| {
            let ((x, p), (y, q)) = (share(a), share(b));
            (p == 0).cmp(&(q == 0)).then(if p == 0 { Ordering::Equal } else { (x * q).cmp(&(y * p)) })
        };
        found.into_iter().min_by(|a, b| even(a, b).then(self.room(b, day).cmp(&self.room(a, day)))).map(|w| w.id)
    }

    /// Counts a line as done on its day, for what comes after it.
    fn pass(&mut self, job: &Job, slot: Slot) {
        *self.used.entry(slot.member).or_default() += job.effort;
        self.last.insert(job.id, slot.day);
        if let Some(turn) = self.turn.get_mut(&job.id) {
            *turn = next_turn(&job.able, slot.member, *turn).unwrap_or(*turn);
        }
    }
}

/// The lines to add to `fixed`, in the order they were chosen.
pub fn plan(ask: &Ask) -> Vec<Slot> {
    let jobs: HashMap<i64, &Job> = ask.jobs.iter().map(|j| (j.id, j)).collect();
    let mut b = Board {
        ask,
        slots: ask.fixed.iter().filter(|s| jobs.contains_key(&s.task)).copied().collect(),
        load: HashMap::new(),
        used: HashMap::new(),
        last: ask.jobs.iter().filter_map(|j| Some((j.id, j.last?))).collect(),
        turn: ask.jobs.iter().filter_map(|j| Some((j.id, j.turn?))).collect(),
    };
    let kept = b.slots.len();
    for (member, effort) in ask.done.iter().copied().chain(ask.fixed.iter().filter_map(|s| Some((s.member, jobs.get(&s.task)?.effort)))) {
        *b.load.entry(member).or_default() += effort;
    }
    for n in 0..AHEAD {
        let day = plus(ask.today, n as i64);
        b.used.clear();
        if n == 0 {
            for (member, effort) in ask.done {
                *b.used.entry(*member).or_default() += effort;
            }
        }
        for i in 0..kept {
            if b.slots[i].day == day {
                b.pass(jobs[&b.slots[i].task], b.slots[i]);
            }
        }
        let mut found: Vec<(Late, &Job)> = ask.jobs.iter().filter(|j| day >= ask.from || ask.only == Some(j.id)).filter_map(|j| Some((b.late(j, day)?, j))).collect();
        found.sort_by(|(x, a), (y, b)| x.first(y).then(b.effort.cmp(&a.effort)).then(a.id.cmp(&b.id)));
        for (_, job) in found {
            if let Some(member) = b.choose(job, day) {
                let slot = Slot { task: job.id, member, day };
                *b.load.entry(member).or_default() += job.effort;
                b.slots.push(slot);
                b.pass(job, slot);
            }
        }
    }
    b.slots.split_off(kept)
}
