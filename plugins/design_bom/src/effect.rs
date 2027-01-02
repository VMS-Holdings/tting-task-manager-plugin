//! From when, and from which lot, each version is used. Everything but `set` and `of` is plain arithmetic on days and numbers.
use crate::app::Cx;
use crate::history::{self, Mark, Tab};
use crate::model::{self, day_arg, id, lot_name, plus};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::serde_json::{Value, json};

/// One released version. Of those a document change replaced, only the newest counts here.
#[derive(Clone, Debug, PartialEq)]
pub struct Rel {
    pub id: i64,
    pub rev: String,
    pub status: String,
    pub day: String,
    /// First day of this version and last day of the one before. Both or none.
    pub start: Option<String>,
    pub end: Option<String>,
    pub lot: Option<i64>,
}

/// What the day and the lots say at a moment.
#[derive(Clone, Debug)]
pub struct Now {
    pub today: String,
    pub next_lot: i64,
    /// The lowest number of a lot with the item that is not finished.
    pub oldest: Option<i64>,
}

impl Rel {
    fn lot_only(&self) -> bool {
        self.start.is_none() && self.lot.is_some()
    }

    fn first_day(&self) -> &str {
        self.start.as_deref().unwrap_or(&self.day)
    }

    /// The last day of the versions before this one.
    fn last_day_before(&self) -> String {
        self.end.clone().unwrap_or_else(|| plus(&self.day, -1))
    }

    /// By lot alone, the old version is over once every new lot is of this one and none before it is still running.
    fn took_over(&self, now: &Now) -> bool {
        self.lot.is_some_and(|lot| now.next_lot >= lot && now.oldest.is_none_or(|n| n >= lot))
    }
}

fn started(rels: &[Rel], i: usize, now: &Now) -> bool {
    let r = &rels[i];
    if r.lot_only() { i == 0 || r.took_over(now) } else { r.first_day() <= now.today.as_str() }
}

/// The version in use on this day: the latest one that has started.
pub fn current(rels: &[Rel], now: &Now) -> Option<usize> {
    (0..rels.len()).rev().find(|i| started(rels, *i, now))
}

pub fn phase(rels: &[Rel], i: usize, now: &Now) -> &'static str {
    let over = |j: &Rel| if j.lot_only() { j.took_over(now) } else { j.last_day_before() < now.today };
    if rels[i + 1..].iter().any(over) {
        "done"
    } else if started(rels, i, now) {
        "usable"
    } else {
        "soon"
    }
}

pub fn when(rels: &[Rel], now: &Now) -> Value {
    let at = current(rels, now);
    let ahead: Vec<&Rel> = (at.map_or(0, |i| i + 1)..rels.len()).filter(|i| !started(rels, *i, now)).map(|i| &rels[i]).collect();
    let next = |n: usize| ahead.get(n).map(|r| json!({ "rev": r.rev, "start": r.start, "lot": r.lot }));
    let kind = match (at, ahead.first()) {
        (None, None) => "none",
        (None, _) => "soon",
        (Some(_), Some(r)) if r.lot_only() => "lot",
        _ => "now",
    };
    let one = |(i, r): (usize, &Rel)| {
        json!({ "rel": r.id, "rev": r.rev, "status": r.status, "day": r.day, "start": r.start, "end": r.end, "lot": r.lot,
            "phase": phase(rels, i, now), "is_now": at == Some(i) })
    };
    json!({ "kind": kind, "rev": at.map_or("", |i| &rels[i].rev), "next": next(0), "next2": next(1), "uses": rels.iter().enumerate().map(one).collect::<Vec<_>>() })
}

/// The version of lot `n` made on this day. With a first lot, the days do not count. The flag says that none had started, so it is the
/// earliest one to come.
pub fn for_lot(rels: &[Rel], n: i64, today: &str) -> Option<(usize, bool)> {
    let takes = |r: &Rel| r.lot.map_or(r.first_day() <= today, |lot| n >= lot);
    if let Some(i) = (0..rels.len()).rev().find(|i| takes(&rels[*i])) {
        return Some((i, false));
    }
    let coming = |i: &usize| if rels[*i].lot_only() { (1, String::new()) } else { (0, rels[*i].first_day().to_string()) };
    (0..rels.len()).min_by_key(coming).map(|i| (i, true))
}

/// The version after the one a lot takes, as a hint when it is made.
pub fn change_ahead(rels: &[Rel], i: usize, n: i64, today: &str) -> Option<Value> {
    let r = rels[i + 1..].iter().find(|r| r.lot.map_or(r.first_day() > today, |lot| lot > n))?;
    Some(match r.lot {
        Some(lot) => json!({ "key": "lot_hint.from_lot", "vars": { "lot": lot_name(lot), "rev": r.rev } }),
        None => json!({ "key": "lot_hint.soon", "vars": { "day": r.start, "rev": r.rev } }),
    })
}

/// What a newer version means for a lot still running with an older one: red now, amber when it changes before the lot is due.
pub fn hits(newer: &Rel, n: i64, today: &str, due: &str) -> Option<(bool, &'static str)> {
    if let Some(lot) = newer.lot {
        return (lot <= n).then_some((true, "lot"));
    }
    let last = newer.last_day_before();
    if last.as_str() < today {
        Some((true, "date"))
    } else {
        (last.as_str() < due).then_some((false, "due"))
    }
}

/// `Warn` for a row of a running lot made with version `i`: the worst of all newer versions, the newest of equal ones.
pub fn warn(rels: &[Rel], i: usize, n: i64, today: &str, due: &str) -> Option<Value> {
    let found = rels[i + 1..].iter().filter_map(|r| hits(r, n, today, due).map(|(red, why)| (red, why, r)));
    let (red, why, r) = found.max_by_key(|x| x.0)?;
    let from = if why == "lot" { r.lot.map(lot_name) } else { Some(r.first_day().to_string()) };
    Some(json!({ "level": if red { "red" } else { "amber" }, "why": if r.status == "old" { "old" } else { why }, "rev": r.rev, "from": from }))
}

/// What the days are when they are first turned on: the new version from tomorrow, the old one until the day after.
pub fn first_days(today: &str) -> (String, String) {
    (plus(today, 1), plus(today, 2))
}

pub fn of(cx: &Cx, item: i64) -> Out<Vec<Rel>> {
    let sql = "SELECT id, rev, status, day, starts, ends, lot FROM releases WHERE item = ?1 AND replaced = 0 ORDER BY id";
    Ok(db::all(cx.c, sql, [item], |r| {
        Ok(Rel { id: r.get(0)?, rev: r.get(1)?, status: r.get(2)?, day: r.get(3)?, start: r.get(4)?, end: r.get(5)?, lot: r.get(6)? })
    })?)
}

/// Where a release stands among the versions. One that a document change replaced stands where its version is.
pub fn place(cx: &Cx, rels: &[Rel], rel: i64) -> Out<Option<usize>> {
    if let Some(i) = rels.iter().position(|r| r.id == rel) {
        return Ok(Some(i));
    }
    let was: Option<(String, String)> = db::one(cx.c, "SELECT rev, status FROM releases WHERE id = ?1", [rel], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(was.and_then(|(rev, status)| rels.iter().position(|r| r.rev == rev && r.status == status)))
}

/// `next_lot` is the same for every item, so the caller reads it once.
pub fn now(cx: &Cx, item: i64, rels: &[Rel], next_lot: i64) -> Out<Now> {
    let sql = "SELECT min(n) FROM lots l WHERE state <> 'done' AND (item = ?1 OR EXISTS (SELECT 1 FROM lot_rows r WHERE r.lot = l.id AND r.item = ?1 AND r.qty <> '0'))";
    let oldest = if rels.iter().any(Rel::lot_only) { db::one(cx.c, sql, [item], |r| r.get(0))?.flatten() } else { None };
    Ok(Now { today: cx.today.clone(), next_lot, oldest })
}

pub fn when_of(cx: &Cx, item: i64, next_lot: i64) -> Rpc {
    let rels = of(cx, item)?;
    Ok(when(&rels, &now(cx, item, &rels, next_lot)?))
}

/// Changes from when the last release is used, without an approval.
pub fn set(cx: &Cx, a: &Value) -> Rpc {
    let item = id(a, "item")?;
    let mut opened = a.clone();
    if model::open_change(cx, item)?.is_some() && model::item(cx, item)?.v == a["v"].as_i64().unwrap_or(-1) {
        opened["v"] = Value::Null;
    }
    if let Some(conflict) = history::stale(cx, Tab::Items, item, &opened)? {
        return Ok(conflict);
    }
    let i = model::item(cx, item)?;
    let rel = i.rel.ok_or(user("error.no_release"))?;
    let (start, end) = (day_arg(a, "start")?, day_arg(a, "end")?);
    if start.is_some() != end.is_some() {
        return Err(user("error.dates_both"));
    }
    if start > end {
        return Err(user("error.dates_order"));
    }
    let lot = a["lot"].as_i64();
    if lot.is_some_and(|n| n < 1) {
        return Err(user("error.lot_number"));
    }
    let was = of(cx, item)?.into_iter().find(|r| r.id == rel).ok_or(user("error.no_release"))?;
    let moved = |field: &str, old: Option<String>, new: &Option<String>| (old != *new).then(|| json!({ "field": field, "old": old, "new": new }));
    let extra: Vec<Value> = [
        moved("start", was.start.clone(), &start),
        moved("end", was.end.clone(), &end),
        moved("lot", was.lot.map(|n| n.to_string()), &lot.map(|n| n.to_string())),
    ]
    .into_iter()
    .flatten()
    .collect();
    if extra.is_empty() {
        return Ok(json!({ "id": item, "v": i.v }));
    }
    let v = history::edit(cx, item, Mark { kind: "effect", rel: Some(rel), extra, log: Some("effect"), ..Mark::default() }, || {
        cx.c.execute("UPDATE releases SET starts = ?2, ends = ?3, lot = ?4 WHERE id = ?1", (rel, &start, &end, lot))?;
        Ok(())
    })?;
    Ok(json!({ "id": item, "v": v }))
}
