//! Requests for leave: what they would take, what stops them, and saying yes or no.
use crate::accrual::{self, Balance};
use crate::book::{Book, Kind, Leave, Stage};
use crate::day;
use crate::form::{self, Bad, bad, bad_with, number, say};
use crate::rpc::{Out, Rpc, user};
use chrono::{NaiveDate, NaiveDateTime};
use rusqlite::Connection;
use serde_json::{Value, json};

const LONGEST: i64 = 366;
pub const REASON: usize = 200;
pub const LABEL: usize = 40;

/// What the leave takes, and what can be asked for before and after it on the day it can first matter.
pub struct Checked {
    pub days: i64,
    pub workdays: i64,
    pub as_of: NaiveDate,
    pub before: i64,
    pub after: i64,
}

impl Checked {
    pub fn json(&self) -> Value {
        json!({ "days": number(self.days), "workdays": number(self.workdays), "as_of": day::write(self.as_of), "before": number(self.before), "after": number(self.after) })
    }
}

/// Reads a request that waits. `id` 0 is a new one.
pub fn read(b: &Book, v: &Value) -> Result<Leave, Bad> {
    let mut wrong = Bad::new();
    let staff = v["staff"].as_i64().filter(|id| b.person(*id).is_some());
    if staff.is_none() {
        wrong.extend(bad("staff", "bad.staff_empty"));
    }
    let kind = v["kind"].as_str().and_then(Kind::read).unwrap_or(Kind::Annual);
    let label = if kind == Kind::Other { form::clip(&form::line(v["label"].as_str().unwrap_or_default()), LABEL) } else { String::new() };
    if kind == Kind::Other && label.is_empty() {
        wrong.extend(bad("label", "bad.label_empty"));
    }
    let first = form::date(&v["from"]);
    if first.is_none() {
        wrong.extend(bad("from", "bad.day"));
    }
    // Half a day is on one day, whatever else is written.
    let last = if kind.whole() && form::given(v, "to").is_some() { form::date(&v["to"]) } else { first };
    match first.zip(last) {
        None if first.is_some() => wrong.extend(bad("to", "bad.day")),
        Some((first, last)) if last < first => wrong.extend(bad("to", "bad.range")),
        Some((first, last)) if day::days(first, last) >= LONGEST => wrong.extend(bad("to", "bad.range_long")),
        _ => {}
    }
    if !wrong.is_empty() {
        return Err(wrong);
    }
    let reason = form::clip(v["reason"].as_str().unwrap_or_default(), REASON);
    let (first, last) = (first.unwrap_or_default(), last.unwrap_or_default());
    Ok(Leave { id: v["id"].as_i64().unwrap_or(0), staff: staff.unwrap_or(0), kind, label, first, last, reason, stage: Stage::Pending, why: String::new(), sample: false })
}

/// The leave whose days this one would share. A morning and an afternoon of one day do not meet.
fn meets<'a>(b: &'a Book, l: &Leave) -> Option<&'a Leave> {
    let halves = |x: &Leave| x.first == l.first && !x.kind.whole() && !l.kind.whole() && x.kind != l.kind;
    b.leaves.iter().find(|x| x.id != l.id && x.staff == l.staff && x.stage.holds() && x.first <= l.last && l.first <= x.last && !halves(x))
}

/// Everything that waits or is approved counts: it holds its days.
pub fn check(b: &Book, l: &Leave, now: NaiveDateTime) -> Result<Checked, Bad> {
    let Some(s) = b.person(l.staff) else { return Err(bad("staff", "bad.staff_empty")) };
    let (days, workdays) = b.cost(l);
    if workdays == 0 {
        return Err(bad("from", "bad.no_workday"));
    }
    if let Some(x) = meets(b, l) {
        return Err(bad_with("from", "bad.overlap", json!({ "from": day::write(x.first), "to": day::write(x.last) })));
    }
    let mut without = b.clone();
    without.leaves.retain(|x| x.id != l.id);
    let mut with = without.clone();
    with.leaves.push(l.clone());
    let more = accrual::short(&with, s, |x| x.stage.holds()) - accrual::short(b, s, |x| x.stage.holds());
    if more > 0 {
        return Err(bad_with("from", "bad.short", json!({ "n": number(more) })));
    }
    let as_of = l.first.max(now.date());
    Ok(Checked { days, workdays, as_of, before: Balance::of(&without, s, as_of).free(), after: Balance::of(&with, s, as_of).free() })
}

pub fn put(c: &Connection, l: &Leave) -> Out<i64> {
    let (kind, first, last) = (l.kind.name(), day::write(l.first), day::write(l.last));
    if l.id > 0 {
        c.execute(
            "UPDATE leaves SET staff = ?2, kind = ?3, label = ?4, first = ?5, last = ?6, reason = ?7, state = ?8 WHERE id = ?1",
            (l.id, l.staff, kind, &l.label, first, last, &l.reason, l.stage.name()),
        )?;
        return Ok(l.id);
    }
    c.execute(
        "INSERT INTO leaves (staff, kind, label, first, last, reason, state, sample) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        (l.staff, kind, &l.label, first, last, &l.reason, l.stage.name(), l.sample),
    )?;
    Ok(c.last_insert_rowid())
}

/// Only a request that waits can be changed.
fn waiting(b: &Book, v: &Value) -> Out<()> {
    match v["id"].as_i64().map(|id| b.leaves.iter().find(|l| l.id == id)) {
        Some(None) => Err(user("error.gone")),
        Some(Some(l)) if l.stage != Stage::Pending => Err(user("bad.not_pending")),
        _ => Ok(()),
    }
}

pub fn peek(c: &Connection, v: &Value, now: NaiveDateTime) -> Rpc {
    let b = Book::load(c)?;
    waiting(&b, v)?;
    Ok(read(&b, v).and_then(|l| check(&b, &l, now)).map_or_else(|bad| json!({ "bad": bad }), |x| x.json()))
}

/// Keeps the request as `stage`: waiting, or approved at once.
pub fn save(c: &Connection, v: &Value, now: NaiveDateTime, stage: Stage) -> Rpc {
    let b = Book::load(c)?;
    waiting(&b, v)?;
    let long = v["reason"].as_str().is_some_and(|r| r.trim().chars().count() > REASON).then(|| bad("reason", "bad.note_long"));
    let read = read(&b, v).and_then(|l| long.map_or(Ok(l), Err));
    let (mut l, x) = match read.and_then(|l| check(&b, &l, now).map(|x| (l, x))) {
        Ok(found) => found,
        Err(bad) => return Ok(json!({ "bad": bad })),
    };
    l.stage = stage;
    Ok(json!({ "id": put(c, &l)?, "before": number(x.before), "after": number(x.after), "as_of": day::write(x.as_of) }))
}

/// What stops one step for one leave. Approving looks at what is approved already: of two that wait for the last day, the first can
/// still be approved.
fn stops(b: &Book, l: &Leave, to: Stage) -> Option<Value> {
    let from = l.stage;
    let fits = matches!((from, to), (Stage::Pending, Stage::Approved | Stage::Rejected | Stage::Cancelled) | (Stage::Approved, Stage::Cancelled));
    if !fits {
        return Some(say("bad.not_pending", json!({})));
    }
    if to != Stage::Approved {
        return None;
    }
    if b.workdays(l).is_empty() {
        return Some(say("bad.no_workday", json!({})));
    }
    let s = b.person(l.staff)?;
    let short = |with: bool| accrual::short(b, s, |x| x.stage == Stage::Approved || (with && x.id == l.id));
    let more = short(true) - short(false);
    (more > 0).then(|| say("bad.short", json!({ "n": number(more) })))
}

pub struct Failed {
    pub id: i64,
    pub name: String,
    pub from: Option<NaiveDate>,
    pub say: Value,
}

/// One by one, by day. What cannot be done is left as it is. The book follows, so that each sees the ones before it.
pub fn decide(b: &mut Book, ids: &[i64], to: Stage) -> (Vec<Leave>, Vec<Failed>) {
    let (mut done, mut failed) = (vec![], vec![]);
    let mut ids: Vec<i64> = ids.to_vec();
    ids.sort_by_key(|id| (b.leaves.iter().find(|l| l.id == *id).map(|l| l.first), *id));
    ids.dedup();
    for id in ids {
        let Some(at) = b.leaves.iter().position(|l| l.id == id) else {
            failed.push(Failed { id, name: String::new(), from: None, say: say("error.gone", json!({})) });
            continue;
        };
        let l = b.leaves[at].clone();
        match stops(b, &l, to) {
            Some(say) => failed.push(Failed { id, name: b.name(l.staff).into(), from: Some(l.first), say }),
            None => {
                b.leaves[at].stage = to;
                done.push(l);
            }
        }
    }
    (done, failed)
}

pub fn keep_decision(c: &Connection, done: &[Leave], to: Stage, why: &str) -> Out<()> {
    for l in done {
        c.execute("UPDATE leaves SET state = ?2, why = ?3 WHERE id = ?1", (l.id, to.name(), form::clip(why, REASON)))?;
    }
    Ok(())
}

pub fn decide_all(c: &Connection, v: &Value) -> Rpc {
    let to = v["to"].as_str().and_then(Stage::read).filter(|s| *s != Stage::Pending).ok_or(user("error.failed"))?;
    let ids: Vec<i64> = v["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
    let (done, failed) = decide(&mut Book::load(c)?, &ids, to);
    keep_decision(c, &done, to, v["why"].as_str().unwrap_or_default())?;
    let failed: Vec<Value> = failed.into_iter().map(|f| json!({ "id": f.id, "name": f.name, "from": f.from.map(day::write), "say": f.say })).collect();
    Ok(json!({ "done": done.iter().map(|l| l.id).collect::<Vec<_>>(), "failed": failed }))
}
