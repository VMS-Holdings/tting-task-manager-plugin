//! What to look into: a missing time, an absence, a request that waits, and so on, each with a name that stays the same.
use crate::accrual;
use crate::book::{Book, Stage};
use crate::day;
use crate::form::number;
use crate::judge::{Month, cell};
use crate::record::{Rec, Records};
use chrono::{NaiveDate, NaiveDateTime};
use serde_json::{Value, json};

/// The kinds a person can mark as right.
const CAN_SEE: [&str; 4] = ["absent", "leave_work", "week", "holiday"];

pub fn on_day(kind: &str, staff: i64, d: NaiveDate) -> String {
    format!("{kind}:{staff}:{}", day::write(d))
}

pub fn holiday(d: NaiveDate) -> String {
    format!("holiday:{}", day::write(d))
}

/// Whether the name is one that can be marked as seen, and the person it is about.
pub fn seen_staff(id: &str) -> Option<Option<i64>> {
    let (kind, rest) = id.split_once(':').filter(|(k, _)| CAN_SEE.contains(k))?;
    if kind == "holiday" {
        return day::read(rest).map(|_| None);
    }
    let (staff, d) = rest.split_once(':')?;
    day::read(d)?;
    staff.parse().ok().map(Some)
}

/// Days on which everyone who should have worked has neither a record nor leave: at least two people.
fn empty_days(b: &Book, r: &Records, m: &Month, now: NaiveDateTime) -> Vec<(NaiveDate, usize)> {
    let Some((from, to)) = r.judged(m.first, now.date()) else { return vec![] };
    let empty = |d: NaiveDate| {
        let who: Vec<_> = b.staff.iter().filter(|s| b.workday(s, d)).collect();
        let none = who.iter().all(|s| r.get(s.id, d).is_none() && !b.leaves.iter().any(|l| l.staff == s.id && l.stage.holds() && l.on(d)));
        (who.len() > 1 && none).then_some((d, who.len()))
    };
    day::each(from, to).filter_map(empty).collect()
}

/// By day. Requests that wait and leave that is short are there in every month.
pub fn list(b: &Book, r: &Records, m: &Month, now: NaiveDateTime) -> Vec<Value> {
    let mut out: Vec<(NaiveDate, Value)> = vec![];
    let empty = empty_days(b, r, m, now);
    for (d, n) in empty.iter().filter(|(d, _)| !b.seen.contains(&holiday(*d))) {
        out.push((*d, json!({ "id": holiday(*d), "kind": "holiday", "staff": null, "name": "", "day": day::write(*d), "n": n })));
    }
    for l in &m.lines {
        let base = |id: String, kind: &str, d: NaiveDate| json!({ "id": id, "kind": kind, "staff": l.staff.id, "name": l.staff.name, "day": day::write(d) });
        for x in &l.cells {
            let times = x.rec.map(Rec::times).unwrap_or_default();
            let with_times = |mut v: Value| {
                for k in ["came", "went", "next"] {
                    v[k] = times[k].clone();
                }
                v
            };
            if let Some(kind) = x.missing {
                let mut v = with_times(base(on_day(kind, l.staff.id, x.day), kind, x.day));
                v["plan"] = x.plan.map_or(Value::Null, |p| p.json());
                out.push((x.day, v));
            }
            let id = on_day(x.state, l.staff.id, x.day);
            if b.seen.contains(&id) {
                continue;
            }
            if x.state == "absent" && x.pending.is_empty() && !b.seen.contains(&holiday(x.day)) && !empty.iter().any(|e| e.0 == x.day) {
                let mut v = base(id, "absent", x.day);
                v["days"] = number(x.absent);
                v["plan"] = x.plan.map_or(Value::Null, |p| p.json());
                out.push((x.day, v));
            } else if x.state == "leave_work" {
                let mut v = with_times(base(id, "leave_work", x.day));
                v["leave"] = x.leaves.first().map_or(Value::Null, |l| b.leave_json(l));
                out.push((x.day, v));
            }
        }
        for w in l.weeks.iter().filter(|w| b.rules.week_limit > 0 && w.worked > b.rules.week_limit * 60) {
            let id = on_day("week", l.staff.id, w.from);
            if !b.seen.contains(&id) {
                let mut v = base(id, "week", w.from);
                v["from"] = json!(day::write(w.from));
                v["to"] = json!(day::write(w.to()));
                v["worked"] = json!(w.worked);
                v["limit"] = json!(b.rules.week_limit);
                out.push((w.from, v));
            }
        }
    }
    for l in b.leaves.iter().filter(|l| l.stage == Stage::Pending) {
        let Some(s) = b.person(l.staff) else { continue };
        let absent = b.workdays(l).into_iter().any(|d| cell(b, r, s, d, now).state == "absent");
        out.push((l.first, json!({ "id": format!("pending:{}", l.id), "kind": "pending", "staff": s.id, "name": s.name, "day": day::write(l.first), "leave": b.leave_json(l), "absent": absent })));
    }
    out.sort_by_key(|x| x.0);
    let mut out: Vec<Value> = out.into_iter().map(|x| x.1).collect();
    for s in &b.staff {
        let short = accrual::short(b, s, |l| l.stage == Stage::Approved);
        if short > 0 {
            out.push(json!({ "id": format!("short:{}", s.id), "kind": "short", "staff": s.id, "name": s.name, "day": null, "days": number(short) }));
        }
    }
    out
}

/// How much there is to look into in all months together.
pub struct Counts {
    pub no_in: i64,
    pub no_out: i64,
    /// Days, times 100.
    pub absent: i64,
    pub pending: i64,
    pub staff: i64,
}

impl Counts {
    pub fn of(b: &Book, r: &Records, now: NaiveDateTime) -> Self {
        let mut n = Counts { no_in: 0, no_out: 0, absent: 0, pending: b.leaves.iter().filter(|l| l.stage == Stage::Pending).count() as i64, staff: b.staff.len() as i64 };
        for x in r.each().filter_map(|x| Some(cell(b, r, b.person(x.staff)?, x.day, now))) {
            n.no_in += i64::from(x.missing == Some("no_in"));
            n.no_out += i64::from(x.missing == Some("no_out"));
        }
        for (from, to) in r.months().into_iter().filter_map(|m| r.judged(m, now.date())) {
            n.absent += b.staff.iter().flat_map(|s| day::each(from, to).map(move |d| (s, d))).filter(|(s, d)| r.get(s.id, *d).is_none()).map(|(s, d)| cell(b, r, s, d, now).absent).sum::<i64>();
        }
        n
    }

    pub fn changed(&self, to: &Self) -> Vec<Value> {
        let all = [("no_in", self.no_in * 100, to.no_in * 100), ("no_out", self.no_out * 100, to.no_out * 100), ("absent", self.absent, to.absent), ("pending", self.pending * 100, to.pending * 100), ("staff", self.staff * 100, to.staff * 100)];
        all.into_iter().filter(|(_, a, b)| a != b).map(|(what, a, b)| json!({ "what": what, "from": number(a), "to": number(b) })).collect()
    }
}
