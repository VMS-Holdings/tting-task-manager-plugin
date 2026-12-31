//! Four made-up vessels to try the plugin on, with half a year behind them. Days are set around the day they are added.
use crate::app::{App, Env};
use crate::calc::{self, Date, Reading, Unit, plus, round1};
use crate::db::{all, count, one, put_setting, setting};
use crate::rpc::{Out, Rpc};
use crate::store;
use chrono::Datelike;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::collections::HashMap;

const DAY_MS: i64 = 86_400_000;

/// Places of parts in `sample.parts`, each with the one it hangs from.
const PARTS: [Option<usize>; 20] = [
    None, Some(0), Some(1), Some(2), Some(2), Some(0), Some(0), Some(0), Some(0), None, Some(9), Some(9), Some(9), None, Some(13), Some(13), Some(13), Some(0), Some(0), Some(0),
];
const ENGINE: usize = 1;
const CYLINDER: usize = 2;
const GEN_1: usize = 5;
const GEN_2: usize = 6;
/// On every vessel, in the order of a tree.
const COMMON: [usize; 14] = [0, 1, 2, 3, 4, 5, 6, 7, 9, 10, 11, 13, 14, 15];

/// One entry of `sample.jobs`.
struct Task {
    part: usize,
    every: Every,
    rank: &'static str,
    /// Key letters: critical, class, safety, env, approval.
    flags: &'static str,
    minutes: i64,
    staff: i64,
    /// In won.
    cost: f64,
    timing: &'static str,
    /// How many finished ones each vessel has.
    past: usize,
}

#[derive(Clone, Copy)]
enum Every {
    Done(i64, Unit),
    Weekly,
    Hours(f64),
    MonThu,
    Yearly,
    Once,
    Call,
    Never,
}

const fn task(part: usize, every: Every, (rank, flags): (&'static str, &'static str), (minutes, staff, cost): (i64, i64, f64), timing: &'static str, past: usize) -> Task {
    Task { part, every, rank, flags, minutes, staff, cost, timing, past }
}

const TASKS: [Task; 18] = [
    task(ENGINE, Every::Hours(2000.0), ("ce", "critical class approval"), (480, 3, 900_000.0), "port", 1),
    task(4, Every::Hours(2000.0), ("e2", "critical class"), (240, 2, 650_000.0), "port", 1),
    task(CYLINDER, Every::Done(1, Unit::Month), ("e3", ""), (90, 2, 120_000.0), "any", 2),
    task(GEN_1, Every::Hours(500.0), ("e3", ""), (60, 1, 180_000.0), "any", 2),
    task(7, Every::MonThu, ("e3", ""), (15, 1, 0.0), "sea", 3),
    task(10, Every::Done(3, Unit::Month), ("bsn", ""), (120, 2, 80_000.0), "port", 1),
    task(11, Every::Weekly, ("o3", "critical class safety approval"), (45, 2, 0.0), "any", 4),
    task(12, Every::Done(6, Unit::Month), ("bsn", "class"), (180, 3, 240_000.0), "port", 1),
    task(14, Every::Done(2, Unit::Week), ("eto", ""), (30, 1, 0.0), "any", 3),
    task(15, Every::Done(90, Unit::Day), ("eto", "critical safety"), (60, 1, 30_000.0), "any", 2),
    task(8, Every::Call, ("e2", ""), (300, 2, 1_100_000.0), "port", 1),
    task(GEN_1, Every::Hours(250.0), ("e3", ""), (40, 1, 60_000.0), "any", 3),
    task(3, Every::Never, ("e2", ""), (360, 3, 400_000.0), "port", 0),
    task(16, Every::Done(30, Unit::Day), ("o2", ""), (30, 1, 0.0), "sea", 1),
    task(9, Every::Once, ("co", "class"), (960, 4, 4_500_000.0), "dock", 0),
    task(19, Every::Done(2, Unit::Week), ("o3", "safety"), (20, 1, 0.0), "any", 1),
    task(18, Every::Done(1, Unit::Month), ("e2", "env"), (45, 1, 50_000.0), "any", 1),
    task(17, Every::Yearly, ("e3", "class"), (90, 1, 150_000.0), "any", 1),
];
const SHARED: [usize; 10] = [0, 1, 2, 3, 4, 5, 6, 8, 9, 11];

/// The state a job is put into. Days are counted from today.
#[derive(Clone, Copy)]
enum Put {
    Due(i64),
    /// Finished yesterday, waiting for approval.
    Waiting(i64),
    /// Was due, moved to, and asked to move again to.
    Moved(i64, i64, Option<i64>),
    /// Late by the state of its part, with a move asked for.
    Worn,
    Late,
    Soon,
}
use Put::{Due, Late, Moved, Soon, Waiting, Worn};

/// The ship, the task and the part something in the sample is about.
#[derive(Clone, Copy)]
struct At {
    ship: i64,
    i: usize,
    part: i64,
}

struct Ship {
    kind: &'static str,
    team: usize,
    budget: Option<f64>,
    more: &'static [usize],
    cylinders: usize,
    /// Task, part, state.
    jobs: &'static [(usize, usize, Put)],
    /// Hours the engine and the generators show.
    hours: [f64; 3],
    /// Dock or call, port, first and last day.
    stays: &'static [(&'static str, usize, i64, i64)],
    /// Part, state, how many days ago.
    worn: &'static [(usize, &'static str, i64)],
    /// Moved, late and critical two weeks ago, and now.
    trend: [[i64; 3]; 2],
}

const SHIPS: [Ship; 4] = [
    Ship {
        kind: "container",
        team: 0,
        budget: Some(3_000_000.0),
        more: &[16],
        cylinders: 1,
        jobs: &[
            (0, ENGINE, Waiting(3)), (1, 4, Due(-6)), (2, CYLINDER, Moved(-14, -8, Some(6))), (3, GEN_1, Due(-4)), (3, GEN_2, Due(4)), (4, 7, Late), (5, 10, Moved(-3, 4, None)), (6, 11, Due(-2)),
            (8, 14, Due(-3)), (9, 15, Due(0)), (11, GEN_1, Due(9)), (11, GEN_2, Due(-2)), (13, 16, Due(12)), (14, 9, Due(80)),
        ],
        hours: [12_240.0, 8_460.0, 7_910.0],
        stays: &[("call", 2, 11, 13), ("dock", 1, 68, 93)],
        worn: &[(4, "bad", 12), (ENGINE, "fair", 20)],
        trend: [[0, 1, 4], [2, 5, 2]],
    },
    Ship {
        kind: "bulk",
        team: 0,
        budget: None,
        more: &[8, 12],
        cylinders: 1,
        jobs: &[
            (0, ENGINE, Due(45)), (1, 4, Due(30)), (2, CYLINDER, Due(5)), (3, GEN_1, Due(15)), (3, GEN_2, Due(22)), (4, 7, Soon), (5, 10, Due(-7)), (6, 11, Due(3)), (8, 14, Due(2)), (9, 15, Due(40)),
            (11, GEN_1, Due(-3)), (11, GEN_2, Due(8)), (10, 8, Due(12)), (7, 12, Due(60)),
        ],
        hours: [21_580.0, 15_320.0, 14_870.0],
        stays: &[("call", 4, 10, 12), ("dock", 1, 166, 202)],
        worn: &[(15, "fair", 30)],
        trend: [[0, 4, 0], [0, 2, 0]],
    },
    Ship {
        kind: "tanker",
        team: 1,
        budget: Some(5_000_000.0),
        more: &[18, 19],
        cylinders: 3,
        jobs: &[
            (0, ENGINE, Due(-3)), (1, 4, Due(-12)), (2, CYLINDER, Due(-2)), (2, CYLINDER, Due(-6)), (2, CYLINDER, Due(-10)), (3, GEN_1, Due(-5)), (3, GEN_2, Due(-9)), (4, 7, Late), (5, 10, Worn),
            (6, 11, Waiting(1)), (8, 14, Due(4)), (9, 15, Due(-8)), (11, GEN_1, Due(-4)), (11, GEN_2, Due(2)), (16, 18, Due(5)), (15, 19, Due(9)),
        ],
        hours: [33_150.0, 20_640.0, 19_980.0],
        stays: &[("call", 0, 6, 8)],
        worn: &[(4, "bad", 15), (10, "fair", 19)],
        trend: [[1, 2, 0], [1, 8, 3]],
    },
    Ship {
        kind: "general",
        team: 1,
        budget: None,
        more: &[17],
        cylinders: 1,
        jobs: &[
            (0, ENGINE, Due(20)), (1, 4, Due(41)), (2, CYLINDER, Due(12)), (3, GEN_1, Due(18)), (3, GEN_2, Due(25)), (4, 7, Soon), (5, 10, Due(25)), (6, 11, Due(2)), (8, 14, Due(10)), (9, 15, Due(33)),
            (11, GEN_1, Due(7)), (11, GEN_2, Due(12)), (17, 17, Due(0)), (12, 3, Due(0)),
        ],
        hours: [9_730.0, 6_210.0, 5_880.0],
        stays: &[("call", 3, 20, 21)],
        worn: &[],
        trend: [[0, 2, 0], [0, 0, 0]],
    },
];

/// Which comment is about which job of which vessel, by whom, and how many hours ago.
const COMMENTS: [(usize, usize, usize, i64); 6] = [(0, 1, 1, 52), (0, 1, 4, 47), (2, 6, 2, 21), (1, 11, 0, 75), (1, 10, 4, 98), (2, 2, 1, 30)];

/// One time a job was finished.
struct Past {
    on: Date,
    due: Date,
    hours: Option<f64>,
    due_hours: Option<f64>,
}

struct Words {
    all: HashMap<&'static str, Vec<String>>,
}

impl Words {
    fn read(e: &Env) -> Self {
        let keys = ["ships", "teams", "people", "parts", "makers", "places", "ports", "vendors", "jobs", "text", "checks", "needs", "units", "memos", "comments", "reasons"];
        let read = |key| e.texts.t(&e.lang, &format!("sample.{key}"), &[]).split('|').map(String::from).collect();
        Words { all: keys.into_iter().map(|key| (key, read(key))).collect() }
    }

    /// Goes round when there are fewer.
    fn get(&self, key: &str, i: usize) -> &str {
        let list = &self.all[key];
        &list[i % list.len()]
    }
}

struct Make<'a> {
    c: &'a Connection,
    w: Words,
    today: Date,
    now: i64,
    ranks: HashMap<String, i64>,
    /// How many of the money of the settings one won is.
    rate: f64,
    past: usize,
}

/// A part of a vessel that was just made: its row and the shared part it stands for.
type Made = Vec<(usize, i64)>;

impl Make<'_> {
    fn ago(&self, on: Date) -> i64 {
        self.now - (self.today - on).num_days().max(0) * DAY_MS - 3_600_000
    }

    /// Two digits are enough for a made-up price.
    fn money(&self, won: f64) -> f64 {
        let n = won * self.rate;
        if n <= 0.0 {
            return 0.0;
        }
        let step = 10f64.powf(n.log10().floor() - 1.0).max(0.1);
        round1((n / step).round() * step)
    }

    fn part(&self, vessel: Option<i64>, parent: Option<i64>, i: usize, name: &str, ord: usize, fleet: Option<i64>) -> Out<i64> {
        let marked = |flag: &str| TASKS.iter().any(|t| t.part == i && t.flags.contains(flag));
        let class = marked("class");
        let own = |text: String| if vessel.is_some() { text } else { String::new() };
        let serial = own(format!("SN-{}{:03}", vessel.unwrap_or(0) % 10, 100 + 7 * ord));
        self.c.execute(
            "INSERT INTO components (vessel, parent, name, ord, fleet_id, critical, class, class_code, location, maker, serial, counter, sample) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,1)",
            params![
                vessel, parent, name, ord as i64, fleet, marked("critical"), class, if class { format!("C-{:02}", i + 1) } else { String::new() }, own(self.w.get("places", i).into()),
                own(self.w.get("makers", i).into()), serial, [ENGINE, GEN_1, GEN_2].contains(&i)
            ],
        )?;
        Ok(self.c.last_insert_rowid())
    }

    /// A tree of the parts in `which`, whose order puts each below one before it.
    fn tree(&self, vessel: Option<i64>, which: &[usize], cylinders: usize, shared: &Made) -> Out<Made> {
        let mut made: Made = vec![];
        for (ord, i) in which.iter().enumerate() {
            let find = |list: &Made, i: usize| list.iter().find(|m| m.0 == i).map(|m| m.1);
            let parent = PARTS[*i].and_then(|p| find(&made, p));
            // The second generator stands for the same shared part as the first.
            let fleet = find(shared, if *i == GEN_2 { GEN_1 } else { *i });
            let name = self.w.get("parts", *i);
            made.push((*i, self.part(vessel, parent, *i, name, ord, fleet)?));
            for n in 2..=if *i == CYLINDER { cylinders } else { 1 } {
                made.push((*i, self.part(vessel, parent, *i, &name.replace('1', &n.to_string()), ord, fleet)?));
            }
        }
        Ok(made)
    }

    fn def(&self, i: usize, part: i64, vendor: bool) -> Out<i64> {
        let t = &TASKS[i];
        let every = |n: i64, unit: &str| json!({ "kind": "every", "n": n, "unit": unit, "base": "done" });
        let intervals = match t.every {
            Every::Done(n, unit) => {
                let mut list = vec![every(n, ["day", "week", "month", "year"][unit as usize])];
                if i == 5 {
                    list.push(json!({ "kind": "condition", "at": "fair", "n": 14 }));
                }
                list
            }
            Every::Weekly => vec![json!({ "kind": "every", "n": 1, "unit": "week", "base": "fixed" })],
            Every::Hours(n) if i == 0 => vec![json!({ "kind": "hours", "n": n }), every(12, "month")],
            Every::Hours(n) => vec![json!({ "kind": "hours", "n": n })],
            Every::MonThu => vec![json!({ "kind": "weekday", "days": [1, 4] })],
            Every::Yearly => vec![json!({ "kind": "yearly", "dates": ["03-31", "09-30"] })],
            Every::Once => vec![json!({ "kind": "once", "on": plus(self.today, 80) })],
            Every::Call => vec![json!({ "kind": "call" })],
            Every::Never => vec![],
        };
        let (warn, unit) = if i == 11 { (50, "hour") } else { (7, "day") };
        let has = |flag: &str| t.flags.contains(flag);
        let checks: Vec<&str> = (0..if t.minutes < 40 { 2 } else { 4 }).map(|n| self.w.get("checks", n)).collect();
        let needs: Vec<Value> = if t.cost == 0.0 { vec![] } else { (0..2).map(|n| json!({ "name": self.w.get("needs", i + n), "n": 1 + (i + n) % 3, "unit": self.w.get("units", i + n) })).collect() };
        self.c.execute(
            "INSERT INTO definitions (component, name, rank, by, timing, warn_n, warn_unit, code, staff, minutes, cost, description, checklist, parts, intervals, critical, class, safety, env, approval, sample)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,1)",
            params![
                part, self.w.get("jobs", i), self.ranks.get(t.rank), if vendor { "vendor" } else { "crew" }, t.timing, warn, unit, format!("PM-{:03}", i + 1), t.staff, t.minutes,
                Some(self.money(t.cost)).filter(|n| *n > 0.0), self.w.get("text", 0), json!(checks).to_string(), json!(needs).to_string(), json!(intervals).to_string(),
                has("critical"), has("class"), has("safety"), has("env"), has("approval")
            ],
        )?;
        Ok(self.c.last_insert_rowid())
    }

    /// Seven values 30 days apart, the last one of yesterday. Over the last four the counter runs at `speed` hours a day.
    fn readings(&self, part: i64, last: f64, speed: f64, by: &str) -> Out<Vec<Reading>> {
        let away = [0.0, 32.0, 58.0, 90.0, 121.0, 148.0, 179.0];
        let mut out: Vec<Reading> = away.iter().enumerate().map(|(n, days)| Reading { on: plus(self.today, -1 - 30 * n as i64), hours: round1(last - speed * days) }).collect();
        out.reverse();
        for r in &out {
            self.c.execute("INSERT INTO readings (component, day, hours, by, at) VALUES (?1,?2,?3,?4,?5)", params![part, r.on.to_string(), r.hours, by, self.ago(r.on)])?;
        }
        Ok(out)
    }

    /// When a job was finished before, the latest first, so that it is next due as `put` says.
    fn past(&mut self, task: &Task, put: Put, readings: Option<&[Reading]>) -> Vec<Past> {
        let due = match put {
            Due(n) | Waiting(n) | Moved(n, ..) => n,
            Worn => 40,
            Late => -7,
            Soon => 0,
        };
        let mut out: Vec<Past> = vec![];
        for k in 0..task.past {
            self.past += 1;
            let late = if self.past % 8 == 3 { 2 + (self.past % 5) as i64 } else { 0 };
            let to = plus(self.today, due);
            let before = out.last().map_or(self.today, |p| p.on);
            let past = |on: Date, late: i64| Past { on, due: plus(on, -late), hours: None, due_hours: None };
            out.push(match task.every {
                Every::Done(n, unit) => past(unit.add(to, -n * (k as i64 + 1)), late),
                Every::Weekly => {
                    let day = plus(to, -7 * (k as i64 + 1));
                    let on = plus(day, late.min(3)).min(plus(self.today, -1));
                    Past { on, due: day, hours: None, due_hours: None }
                }
                Every::MonThu | Every::Yearly => {
                    let fits = |d: Date| if matches!(task.every, Every::Yearly) { [(3, 31), (9, 30)].contains(&(d.month(), d.day())) } else { [1, 4].contains(&d.weekday().number_from_monday()) };
                    let latest = |d: Date| (0..366).map(|n| plus(d, -n)).find(|d| fits(*d)).unwrap_or(d);
                    let on = latest(if k == 0 { plus(self.today, due.min(-1)) } else { plus(before, -1) });
                    Past { due: if late > 0 { latest(plus(on, -1)) } else { on }, ..past(on, 0) }
                }
                Every::Hours(n) => {
                    let readings = readings.unwrap_or_default();
                    let speed = calc::per_day(readings).unwrap_or(1.0);
                    let last = readings.last().map_or(0.0, |r| r.hours);
                    let hours = round1(last + speed * (due + 1) as f64 - n * (k + 1) as f64);
                    let on = day_at(readings, hours, speed);
                    Past { hours: Some(hours), due_hours: Some(round1(hours - speed * late as f64)), ..past(on, late) }
                }
                Every::Call | Every::Once | Every::Never => past(plus(self.today, -40), 0),
            });
        }
        out
    }

    /// One job with what was done before and what is going on with it.
    fn job(&mut self, ship: i64, i: usize, def: i64, part: i64, put: Put, readings: Option<&[Reading]>) -> Out<i64> {
        let (task, at) = (&TASKS[i], At { ship, i, part });
        let past = self.past(task, put, readings);
        let day = |n: i64| plus(self.today, n);
        let created = match (task.every, put) {
            // The weekly days are counted from here.
            (Every::Weekly, Due(n) | Waiting(n)) => day(n - 26 * 7),
            _ => day(-200),
        };
        let base = past.first();
        let vendor = [(14, 1, Some((78, 3, true))), (10, 0, Some((10, 1, false)))].into_iter().find(|v| v.0 == i);
        let visit = vendor.and_then(|v| v.2);
        let moved = if let Moved(_, to, _) = put { Some(day(to)) } else { None };
        self.c.execute(
            "INSERT INTO jobs (definition, component, base_on, base_hours, base_due, created_on, created_hours, moved_on, moves, vendor, visit_on, visit_days, visit_ok, sample)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,1)",
            params![
                def, part, base.map(|p| p.on.to_string()), base.and_then(|p| p.hours), base.map(|p| p.due.to_string()), created.to_string(), readings.and_then(|r| r.first()).map(|r| r.hours),
                moved.map(|d| d.to_string()), i64::from(moved.is_some()), vendor.map_or("", |v| self.w.get("vendors", v.1)), visit.map(|v| day(v.0).to_string()), visit.map(|v| v.1),
                visit.is_some_and(|v| v.2)
            ],
        )?;
        let job = self.c.last_insert_rowid();
        for (k, p) in past.iter().enumerate() {
            let approval = if task.flags.contains("approval") { "ok" } else { "none" };
            let id = self.completion(at, job, p, approval, past.get(k + 1), created)?;
            if k == 0 {
                self.c.execute("INSERT INTO conditions (component, day, condition, completion, at) VALUES (?1,?2,'good',?3,?4)", params![part, p.on.to_string(), id, self.ago(p.on)])?;
            }
        }
        match put {
            Waiting(n) => {
                let hours = readings.and_then(|r| r.last()).map(|r| r.hours);
                let due_hours = hours.map(|h| round1(h + (n + 1) as f64 * readings.and_then(calc::per_day).unwrap_or(0.0)));
                self.completion(at, job, &Past { on: day(-1), due: day(n), hours, due_hours }, "wait", None, created)?;
            }
            Moved(from, to, again) => {
                self.moved(at, job, day(from), day(to), 0, true)?;
                if let Some(again) = again {
                    self.moved(at, job, day(to), day(again), 1, false)?;
                }
            }
            Worn => self.moved(at, job, day(-5), day(5), 2, false)?,
            _ => {}
        }
        Ok(job)
    }

    fn completion(&self, at: At, job: i64, p: &Past, approval: &str, before: Option<&Past>, created: Date) -> Out<i64> {
        let At { ship, i, part } = at;
        let (task, n) = (&TASKS[i], self.past + job as usize);
        let late = p.on > p.due;
        let memo = if late { self.w.get("memos", if n.is_multiple_of(2) { 5 } else { 13 }) } else if n.is_multiple_of(3) { "" } else { self.w.get("memos", memos(i)[n % 2]) };
        let who = self.w.get("people", match task.rank {
            "ce" => 0,
            "eto" => 3,
            rank if rank.starts_with('e') => 1,
            _ => 2,
        });
        let mut names: Vec<String> = vec![];
        let mut above = one(self.c, "SELECT parent FROM components WHERE id = ?1", [part], |r| r.get::<_, Option<i64>>(0))?.flatten();
        while let Some(id) = above {
            let (name, next) = self.c.query_row("SELECT name, parent FROM components WHERE id = ?1", [id], |r| Ok((r.get::<_, String>(0)?, r.get(1)?)))?;
            names.insert(0, name);
            above = next;
        }
        let checks: Vec<Value> = (0..if task.minutes < 40 { 2 } else { 4 }).map(|c| json!({ "text": self.w.get("checks", c), "ok": true })).collect();
        let was = json!({ "base_on": before.map(|b| b.on), "base_hours": before.and_then(|b| b.hours), "base_due": before.map(|b| b.due), "created_on": created, "moves": 0 });
        let decided = (approval == "ok").then(|| self.w.get("people", 4));
        let cost = Some(self.money(task.cost * [1.0, 1.1, 0.9, 1.0][n % 4])).filter(|c| *c > 0.0 && approval != "wait");
        self.c.execute(
            "INSERT INTO completions (job, component, vessel, name, component_name, path, rank, critical, class, minutes, done_on, done_hours, due_on, due_hours, memo, condition, checks, by, cost, approval,
                decided_by, decided_at, before, at, sample) VALUES (?1,?2,?3,?4,(SELECT name FROM components WHERE id = ?2),?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,1)",
            params![
                job, part, ship, self.w.get("jobs", i), json!(names).to_string(), self.ranks.get(task.rank), task.flags.contains("critical"), task.flags.contains("class"), task.minutes, p.on.to_string(), p.hours,
                p.due.to_string(), p.due_hours, memo, if approval == "wait" { "" } else { "good" }, json!(checks).to_string(), who, cost, approval, decided, decided.map(|_| self.ago(p.on)),
                (approval != "wait").then(|| was.to_string()), self.ago(p.on)
            ],
        )?;
        let id = self.c.last_insert_rowid();
        if approval == "wait" {
            self.told(at, ("completion", id), who, "completed", [Value::Null, json!(p.on)])?;
        }
        Ok(id)
    }

    fn moved(&self, about: At, job: i64, from: Date, to: Date, reason: usize, decided: bool) -> Out<()> {
        let (by, boss) = (self.w.get("people", reason), self.w.get("people", 4));
        let at = self.now - (3 + reason as i64 + if decided { 144 } else { 0 }) * 3_600_000;
        self.c.execute(
            "INSERT INTO moves (job, from_on, to_on, reason, state, by, at, decided_by, decided_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![job, from.to_string(), to.to_string(), self.w.get("reasons", reason), if decided { "ok" } else { "wait" }, by, at, decided.then_some(boss), decided.then_some(at + 3_600_000)],
        )?;
        let id = self.c.last_insert_rowid();
        self.told(about, ("move", id), by, "due", [json!(from), json!(to)])
    }

    fn told(&self, At { ship, i, part }: At, (target, id): (&str, i64), by: &str, field: &str, [was, now]: [Value; 2]) -> Out<()> {
        self.c.execute(
            "INSERT INTO changes (at, by, target, target_id, vessel, component, name, field, was, now, sample) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,1)",
            params![self.now - 3_600_000, by, target, id, ship, part, self.w.get("jobs", i), field, (!was.is_null()).then(|| was.to_string()), now.to_string()],
        )?;
        Ok(())
    }

    fn ship(&mut self, n: usize, no: i64, shared: &Made, defs: &HashMap<usize, i64>) -> Out<Vec<(usize, i64)>> {
        let s = &SHIPS[n];
        self.c.execute(
            "INSERT INTO vessels (no, name, kind, team, budget, sample) VALUES (?1,?2,?3,?4,?5,1)",
            params![no, self.w.get("ships", n), s.kind, self.w.get("teams", s.team), s.budget.map(|b| self.money(b))],
        )?;
        let ship = self.c.last_insert_rowid();
        let which: Vec<usize> = COMMON.iter().chain(s.more).copied().collect();
        let parts = self.tree(Some(ship), &which, s.cylinders, shared)?;
        let part = |i: usize| parts.iter().find(|p| p.0 == i).map_or(0, |p| p.1);
        let by = self.w.get("people", 1).to_string();
        let mut counters = HashMap::new();
        for (i, last, speed) in [(ENGINE, s.hours[0], 20.0), (GEN_1, s.hours[1], 12.0), (GEN_2, s.hours[2], 12.0)] {
            counters.insert(i, self.readings(part(i), last, speed, &by)?);
        }
        let mut cylinders = parts.iter().filter(|p| p.0 == CYLINDER);
        let mut jobs = vec![];
        for (i, at, put) in s.jobs {
            let on = if *at == CYLINDER { cylinders.next().map_or(0, |p| p.1) } else { part(*at) };
            let def = match defs.get(i) {
                Some(def) => *def,
                None => self.def(*i, on, matches!(i, 10 | 14))?,
            };
            let readings = match TASKS[*i].every {
                Every::Hours(_) => counters.get(if [GEN_1, GEN_2].contains(at) { at } else { &ENGINE }).map(Vec::as_slice),
                _ => None,
            };
            jobs.push((*i, self.job(ship, *i, def, on, *put, readings)?));
        }
        for (i, state, days) in s.worn {
            let on = plus(self.today, -days);
            self.c.execute("INSERT INTO conditions (component, day, condition, at) VALUES (?1,?2,?3,?4)", params![part(*i), on.to_string(), state, self.ago(on)])?;
        }
        for (kind, port, from, to) in s.stays {
            self.c.execute(
                "INSERT INTO stays (vessel, kind, place, start_on, end_on) VALUES (?1,?2,?3,?4,?5)",
                params![ship, kind, self.w.get("ports", *port), plus(self.today, *from).to_string(), plus(self.today, *to).to_string()],
            )?;
        }
        for ago in 0..16 {
            let [then, now] = s.trend;
            let on = |i: usize| (now[i] as f64 + (then[i] - now[i]) as f64 * ago as f64 / 15.0).round() as i64;
            self.c.execute("INSERT INTO daily (day, vessel, moved, overdue, critical) VALUES (?1,?2,?3,?4,?5)", params![plus(self.today, -ago).to_string(), ship, on(0), on(1), on(2)])?;
        }
        Ok(jobs)
    }
}

/// The two of `sample.memos` that a task can have.
fn memos(task: usize) -> [usize; 2] {
    match task {
        1 => [3, 2],
        2 | 7 | 10 => [0, 4],
        0 | 5 | 12 => [2, 1],
        3 => [7, 4],
        4 => [6, 4],
        6 => [1, 4],
        8 => [8, 4],
        9 => [9, 9],
        11 => [10, 0],
        13 => [11, 11],
        15 | 16 => [12, 4],
        _ => [2, 4],
    }
}

/// The day a counter showed so many hours.
fn day_at(readings: &[Reading], hours: f64, speed: f64) -> Date {
    let Some(first) = readings.first() else { return Date::default() };
    if hours <= first.hours {
        return plus(first.on, -((first.hours - hours) / speed).ceil() as i64);
    }
    let next = readings.partition_point(|r| r.hours <= hours).min(readings.len() - 1);
    let (a, b) = (&readings[next - 1], &readings[next]);
    plus(a.on, ((hours - a.hours) / (b.hours - a.hours) * (b.on - a.on).num_days() as f64) as i64)
}

pub fn load(app: &App, a: &Value) -> Rpc {
    app.write(a, |c, _| {
        if one(c, "SELECT 1 FROM vessels WHERE sample", [], |_| Ok(()))?.is_some() {
            return Ok(json!({ "added": 0 }));
        }
        let (e, b) = (app.env(), app.book_in(c)?);
        let rate = match b.settings.currency.as_str() {
            "KRW" => 1.0,
            "JPY" => 0.1,
            "CNY" => 0.005,
            "BRL" => 0.004,
            _ => 0.0007,
        };
        let ranks = all(c, "SELECT key, id FROM ranks WHERE key <> ''", [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
        let mut m = Make { c, w: Words::read(&e), today: b.today, now: store::now(), ranks, rate, past: 0 };
        let which: Vec<usize> = COMMON.into_iter().filter(|i| *i != GEN_2).collect();
        let shared = m.tree(None, &which, 1, &vec![])?;
        let mut defs = HashMap::new();
        for i in SHARED {
            let part = shared.iter().find(|p| p.0 == TASKS[i].part).map_or(0, |p| p.1);
            defs.insert(i, m.def(i, part, false)?);
        }
        let first = b.vessels.iter().map(|v| v.no).max().unwrap_or(0) + 1;
        let mut jobs = vec![];
        for n in 0..SHIPS.len() {
            jobs.push(m.ship(n, first + n as i64, &shared, &defs)?);
        }
        for (n, (ship, task, by, hours)) in COMMENTS.iter().enumerate() {
            let job = jobs[*ship].iter().find(|j| j.0 == *task).map(|j| j.1);
            c.execute("INSERT INTO comments (job, by, at, text) VALUES (?1,?2,?3,?4)", params![job, m.w.get("people", *by), m.now - hours * 3_600_000, m.w.get("comments", n)])?;
        }
        // Stays carry no moment, so what a person adds later is told by its number.
        let top = count(c, "SELECT coalesce(max(id), 0) FROM stays", [])?;
        put_setting(c, "sample", &json!({ "at": m.now, "stay": top }))?;
        Ok(json!({ "added": SHIPS.len() }))
    })
}

/// How many vessels go, and how much a person put on them.
pub fn preview(app: &App) -> Rpc {
    let c = app.db()?;
    let kept = setting(&c, "sample")?;
    let (at, stay) = (kept["at"].as_i64().unwrap_or(0), kept["stay"].as_i64().unwrap_or(0));
    let ships = "(SELECT id FROM vessels WHERE sample)";
    let parts = format!("(SELECT id FROM components WHERE vessel IN {ships})");
    let added = count(
        &c,
        &format!(
            "SELECT (SELECT count(*) FROM components WHERE vessel IN {ships} AND NOT sample)
                + (SELECT count(*) FROM jobs WHERE component IN {parts} AND NOT sample)
                + (SELECT count(*) FROM completions WHERE vessel IN {ships} AND NOT sample)
                + (SELECT count(*) FROM readings WHERE component IN {parts} AND at >= ?1 AND id NOT IN (SELECT reading FROM completions WHERE reading IS NOT NULL))
                + (SELECT count(*) FROM comments WHERE job IN (SELECT id FROM jobs WHERE component IN {parts}) AND at >= ?1)
                + (SELECT count(*) FROM stays WHERE vessel IN {ships} AND id > ?2)"
        ),
        (at, stay),
    )?;
    Ok(json!({ "vessels": count(&c, "SELECT count(*) FROM vessels WHERE sample", [])?, "added": added }))
}

/// Takes the made-up vessels out with everything on them. A shared definition that another vessel uses stays, as a real one.
pub fn clear(app: &App, a: &Value) -> Rpc {
    let mut files = vec![];
    let out = app.write(a, |c, _| {
        let vessels = c.execute("DELETE FROM vessels WHERE sample", [])?;
        c.execute("DELETE FROM definitions WHERE sample AND NOT EXISTS (SELECT 1 FROM jobs WHERE definition = definitions.id)", [])?;
        // From the bottom up: a shared part stays while something hangs from it or stands for it.
        while c.execute(
            "DELETE FROM components WHERE sample AND vessel IS NULL AND NOT EXISTS (SELECT 1 FROM components k WHERE k.parent = components.id OR k.fleet_id = components.id)
             AND NOT EXISTS (SELECT 1 FROM definitions WHERE component = components.id)",
            [],
        )? > 0
        {}
        c.execute("UPDATE definitions SET sample = 0 WHERE sample", [])?;
        c.execute("UPDATE components SET sample = 0 WHERE sample", [])?;
        c.execute("DELETE FROM changes WHERE sample", [])?;
        c.execute("DELETE FROM settings WHERE key = 'sample'", [])?;
        files = store::sweep(c)?;
        Ok(json!({ "vessels": vessels }))
    });
    app.drop_files(&files);
    out
}
