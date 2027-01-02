//! Readings that are not as usual, and what becomes of each until it is solved or dismissed.
use crate::assets::{self, Span};
use crate::common::{Cx, READING, choice, day_of, id, local, number, plus, text};
use crate::meters::{self, Reading};
use crate::{files, names, state, story};
use chrono::NaiveDate;
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::{Row, params};
use plugin_kit::serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap};

pub const RECENT: usize = 5;
const USUAL: usize = 60;
const LEAST: usize = 10;
const LEARN_DAYS: i64 = 14;
const KINDS: [&str; 3] = ["shift", "drift", "spike"];

// ---------- what is unusual ----------
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub kinds: Vec<&'static str>,
    pub high: bool,
    pub m: f64,
    pub s: f64,
    /// The index of the value it began with.
    pub since: usize,
}

fn middle(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n == 0 { 0.0 } else { (v[(n - 1) / 2] + v[n / 2]) / 2.0 }
}

/// What is usual and how far values spread around it. `places` is how many decimals the readings are written with.
pub fn usual(base: &[f64], places: i64) -> (f64, f64) {
    let m = middle(base.to_vec());
    let spread = middle(base.iter().map(|v| (v - m).abs()).collect());
    (m, (1.4826 * spread).max(m.abs() * 0.02).max(0.1_f64.powi(places as i32)))
}

/// How far a value is from what is usual, as steps of the spread. The small addition keeps a value on the edge on its edge.
pub fn far(value: f64, m: f64, s: f64) -> f64 {
    let z = (value - m) / s;
    z + 1e-9 * z.signum()
}

/// Where the values that say what is usual begin: 60 before the last 5, or as many as it takes to reach back 14 days.
fn base_from(at: &[i64]) -> usize {
    let cut = at.len().saturating_sub(RECENT);
    let mut from = cut.saturating_sub(USUAL);
    while from > 0 && days(at[from], at[cut - 1]) < LEARN_DAYS as f64 {
        from -= 1;
    }
    from
}

fn days(from: i64, to: i64) -> f64 {
    (local(to) - local(from)).num_minutes() as f64 / 1440.0
}

/// Compares the last 5 values with those before them.
pub fn find(values: &[f64], places: i64) -> Option<Found> {
    let cut = values.len().checked_sub(RECENT)?;
    let (m, s) = usual(&values[..cut], places);
    let z: Vec<f64> = values[cut..].iter().map(|v| far(*v, m, s)).collect();
    let last = *z.last()?;
    let n = values.len();
    let mut found: Vec<(&'static str, bool, usize)> = vec![];
    if z.iter().all(|z| *z >= 2.0) || z.iter().all(|z| *z <= -2.0) {
        found.push(("shift", last > 0.0, cut));
    }
    if n >= 8 {
        let w = &values[n - 8..];
        let pairs: i32 = (0..8).flat_map(|i| (i + 1..8).map(move |j| (i, j))).map(|(i, j)| (w[j] > w[i]) as i32 - (w[j] < w[i]) as i32).sum();
        let way = if pairs > 0 { w[7] - w[0] } else { w[0] - w[7] };
        if pairs.abs() >= 20 && way >= 3.0 * s - 1e-9 {
            found.push(("drift", pairs > 0, n - 8));
        }
    }
    if last.abs() >= 5.0 {
        found.push(("spike", last > 0.0, n - 1));
    }
    let high = found.first()?.1;
    found.retain(|f| f.1 == high);
    Some(Found { kinds: found.iter().map(|f| f.0).collect(), high, m, s, since: found.iter().map(|f| f.2).min().unwrap_or(n - 1) })
}

/// How many more readings it takes until there is enough to compare with. 0: enough.
pub fn learning(at: &[i64]) -> i64 {
    let need = (LEAST + RECENT) as i64 - at.len() as i64;
    if need > 0 {
        return need;
    }
    let cut = at.len() - RECENT;
    let base = &at[base_from(at)..cut];
    let days = days(base[0], base[base.len() - 1]);
    if days >= LEARN_DAYS as f64 {
        return 0;
    }
    let each = days / (base.len() - 1) as f64;
    if each <= 0.0 { 1 } else { (((LEARN_DAYS as f64 - days) / each).ceil() as i64).max(1) }
}

/// Without the values from while the machine stood still or was not tracked.
pub fn running(rows: &[Reading], spans: &[Span]) -> Vec<Reading> {
    let state = |at: i64| spans.iter().rev().find(|s| s.from <= at).map(|s| s.state.as_str());
    rows.iter().filter(|r| state(r.at).is_none_or(|s| s == "up")).cloned().collect()
}

/// Different days in a row on which values were as usual again. A value that is not begins the count anew.
pub fn calm_days(rows: &[(i64, f64)]) -> i64 {
    let mut days: BTreeSet<NaiveDate> = BTreeSet::new();
    for (at, z) in rows {
        if z.abs() < 2.0 {
            days.insert(day_of(*at));
        } else {
            days.clear();
        }
    }
    days.len() as i64
}

fn natural(v: i64) -> f64 {
    v as f64 / READING as f64
}

// ---------- alerts ----------
#[derive(Debug, Clone)]
struct Alert {
    id: i64,
    version: i64,
    meter: i64,
    asset: Option<i64>,
    status: String,
    observed: String,
    todo: String,
    written: String,
    reason: String,
    note: String,
    work: Option<i64>,
    normal_days: i64,
    checked_from: Option<i64>,
    created: i64,
    updated: i64,
    closed: Option<i64>,
    sample: bool,
}

const COLUMNS: &str = "id, version, meter_id, asset_id, status, observed, todo, written, reason, note, work_id, normal_days, checked_from, created, updated, closed, sample";

fn read_row(r: &Row) -> plugin_kit::rusqlite::Result<Alert> {
    Ok(Alert {
        id: r.get(0)?,
        version: r.get(1)?,
        meter: r.get(2)?,
        asset: r.get(3)?,
        status: r.get(4)?,
        observed: r.get(5)?,
        todo: r.get(6)?,
        written: r.get(7)?,
        reason: r.get(8)?,
        note: r.get(9)?,
        work: r.get(10)?,
        normal_days: r.get(11)?,
        checked_from: r.get(12)?,
        created: r.get(13)?,
        updated: r.get(14)?,
        closed: r.get(15)?,
        sample: r.get(16)?,
    })
}

impl Alert {
    fn is_closed(&self) -> bool {
        matches!(self.status.as_str(), "solved" | "dismissed")
    }
}

fn one(x: &Cx, id: i64) -> Out<Alert> {
    db::one(x.c, &format!("SELECT {COLUMNS} FROM alerts WHERE id = ?1"), [id], read_row)?.ok_or_else(|| user("error.gone"))
}

/// The one that is still open for a machine, or for a meter without one.
fn open_one(x: &Cx, asset: Option<i64>, meter: i64) -> Out<Option<Alert>> {
    let sql = format!(
        "SELECT {COLUMNS} FROM alerts WHERE status NOT IN ('solved', 'dismissed') AND (asset_id = ?1 OR (?1 IS NULL AND asset_id IS NULL AND meter_id = ?2)) ORDER BY id DESC LIMIT 1"
    );
    Ok(db::one(x.c, &sql, params![asset, meter], read_row)?)
}

#[derive(Debug, Clone)]
struct Seen {
    id: i64,
    alert: i64,
    meter: i64,
    kinds: Vec<String>,
    high: bool,
    m: f64,
    s: f64,
    since: i64,
    until: Option<i64>,
    value: i64,
}

fn finds(x: &Cx, alert: Option<i64>) -> Out<Vec<Seen>> {
    let sql = "SELECT id, alert_id, meter_id, kinds, high, m, s, since, until, value FROM alert_finds WHERE ?1 IS NULL OR alert_id = ?1 ORDER BY id";
    Ok(db::all(x.c, sql, [alert], |r| {
        Ok(Seen {
            id: r.get(0)?,
            alert: r.get(1)?,
            meter: r.get(2)?,
            kinds: plugin_kit::serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or_default(),
            high: r.get(4)?,
            m: r.get(5)?,
            s: r.get(6)?,
            since: r.get(7)?,
            until: r.get(8)?,
            value: r.get(9)?,
        })
    })?)
}

/// Another status, kept in the story.
fn set_status(x: &Cx, a: &Alert, to: &str) -> Out<()> {
    if a.status == to {
        return Ok(());
    }
    let closed = matches!(to, "solved" | "dismissed").then_some(x.now);
    x.c.execute("UPDATE alerts SET status = ?2, closed = ?3, updated = ?4, version = version + 1 WHERE id = ?1", params![a.id, to, closed, x.now])?;
    story::tell(x, "alert", a.id, "changed", json!({ "field": "status", "from": a.status, "to": to }))
}

/// Joins a work to an alert.
pub fn join(x: &Cx, alert: i64, work: i64) -> Out<()> {
    let a = one(x, alert)?;
    if a.is_closed() {
        return Err(user("error.alert_closed"));
    }
    if a.status == "open" && a.work.is_some_and(|w| w != work) {
        return Err(user("error.alert_has_work"));
    }
    let found = db::one(x.c, "SELECT status, done, alert_id FROM works WHERE id = ?1 AND deleted IS NULL", [work], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, Option<i64>>(1)?, r.get::<_, Option<i64>>(2)?))
    })?;
    let (status, done, before) = found.ok_or_else(|| user("error.gone"))?;
    if status == "cancelled" {
        return Err(user("error.alert_work_cancelled"));
    }
    if let Some(other) = before.filter(|other| *other != alert)
        && db::count(x.c, "SELECT COUNT(*) FROM alerts WHERE id = ?1 AND work_id = ?2 AND status IN ('open', 'checking')", [other, work])? > 0
    {
        return Err(user("error.work_has_alert"));
    }
    x.c.execute("UPDATE works SET alert_id = ?2 WHERE id = ?1", [work, alert])?;
    let checked_from = if status == "done" { done.or(Some(x.now)) } else { None };
    x.c.execute("UPDATE alerts SET work_id = ?2, checked_from = ?3, normal_days = 0 WHERE id = ?1", params![alert, work, checked_from])?;
    set_status(x, &a, if status == "done" { "checking" } else { "open" })?;
    if status == "done" { follow(x, &one(x, alert)?).map(|_| ()) } else { Ok(()) }
}

/// After a work that belongs to an alert changed: `how` is done, open (again), cancelled or deleted.
pub fn work_changed(x: &Cx, work: i64, how: &str) -> Out<()> {
    let sql = format!("SELECT {COLUMNS} FROM alerts WHERE id = (SELECT alert_id FROM works WHERE id = ?1)");
    let Some(a) = db::one(x.c, &sql, [work], read_row)?.filter(|a| a.status != "dismissed") else { return Ok(()) };
    let ours = a.work == Some(work);
    match how {
        "done" if ours && !a.is_closed() => {
            x.c.execute("UPDATE alerts SET checked_from = ?2, normal_days = 0 WHERE id = ?1", [a.id, x.now])?;
            set_status(x, &a, "checking")
        }
        "open" if ours || (a.work.is_none() && !a.is_closed()) => {
            if a.is_closed() && open_one(x, a.asset, a.meter)?.is_some() {
                return Ok(());
            }
            x.c.execute("UPDATE alerts SET work_id = ?2, checked_from = NULL, normal_days = 0 WHERE id = ?1", [a.id, work])?;
            set_status(x, &a, "open")
        }
        "cancelled" | "deleted" if ours && !a.is_closed() => {
            x.c.execute("UPDATE alerts SET work_id = NULL, checked_from = NULL, normal_days = 0 WHERE id = ?1", [a.id])?;
            set_status(x, &a, "needed")
        }
        _ => Ok(()),
    }
}

// ---------- after a new reading ----------
/// Marks when a find ended or goes on, and counts the days since the repair. Gives whether the alert is solved now.
fn follow(x: &Cx, a: &Alert) -> Out<bool> {
    let mut least = i64::MAX;
    let mut again = false;
    for f in finds(x, Some(a.id))? {
        let rows = meters::since(x, f.meter, f.since)?;
        let rows = running(&rows, &spans(x, a.asset, f.since)?);
        let z: Vec<(i64, f64)> = rows.iter().map(|r| (r.at, far(natural(r.value), f.m, f.s))).collect();
        let calm = z.iter().rev().take_while(|(_, z)| z.abs() < 2.0).last().map(|(at, _)| *at);
        if calm != f.until {
            x.c.execute("UPDATE alert_finds SET until = ?2 WHERE id = ?1", params![f.id, calm])?;
        }
        if let Some(from) = a.checked_from {
            let after: Vec<(i64, f64)> = z.into_iter().filter(|(at, _)| *at > from).collect();
            least = least.min(calm_days(&after));
            again |= after.last().is_some_and(|(_, z)| z.abs() >= 2.0);
        }
    }
    if a.status != "checking" || least == i64::MAX {
        return Ok(false);
    }
    if again && a.normal_days > 0 {
        story::tell(x, "alert", a.id, "alert_again", json!({}))?;
    }
    if least != a.normal_days {
        x.c.execute("UPDATE alerts SET normal_days = ?2, updated = ?3 WHERE id = ?1", [a.id, least.min(3), x.now])?;
    }
    if least >= 3 {
        set_status(x, a, "solved")?;
    }
    Ok(least >= 3)
}

fn spans(x: &Cx, asset: Option<i64>, from: i64) -> Out<Vec<Span>> {
    match asset {
        Some(asset) => assets::spans(x, Some(asset), from, x.now),
        None => Ok(vec![]),
    }
}

/// After a dismissal the same thing is not told again until values were as usual on 3 days. Gives whether to stay silent.
fn hushed(x: &Cx, meter: i64, rows: &[Reading], found: Option<&Found>) -> Out<bool> {
    let kept: String = db::one(x.c, "SELECT hush FROM meters WHERE id = ?1", [meter], |r| r.get(0))?.unwrap_or_default();
    let Ok(h) = plugin_kit::serde_json::from_str::<Value>(&kept) else { return Ok(false) };
    let (Some(from), Some(m), Some(s)) = (h["from"].as_i64(), h["m"].as_f64(), h["s"].as_f64()) else { return Ok(false) };
    let after: Vec<(i64, f64)> = rows.iter().filter(|r| r.at > from).map(|r| (r.at, far(natural(r.value), m, s))).collect();
    let best = (1..=after.len()).map(|n| calm_days(&after[..n])).max().unwrap_or(0);
    if best >= 3 {
        x.c.execute("UPDATE meters SET hush = '' WHERE id = ?1", [meter])?;
        return Ok(false);
    }
    Ok(found.is_some_and(|f| json!(f.high) == h["high"]))
}

/// Looks at a meter after a new reading. Gives the alert it made or added to.
pub fn look(x: &Cx, meter: i64) -> Out<Option<i64>> {
    let Some(m) = meters::one(x, meter)? else { return Ok(None) };
    if m.kind != "gauge" {
        return Ok(None);
    }
    let mut open = open_one(x, m.asset, meter)?;
    if let Some(a) = &open
        && follow(x, a)?
    {
        open = None;
    }
    if !m.watch {
        return Ok(None);
    }
    let rows = meters::recent(x, meter)?;
    let rows: Vec<Reading> = rows.into_iter().filter(|r| m.learn_from.is_none_or(|from| r.at >= from)).collect();
    let Some(first) = rows.first() else { return Ok(None) };
    let rows = running(&rows, &spans(x, m.asset, first.at)?);
    let at: Vec<i64> = rows.iter().map(|r| r.at).collect();
    if learning(&at) > 0 {
        return Ok(None);
    }
    let from = base_from(&at);
    let (used, at) = (&rows[from..], &at[from..]);
    let values: Vec<f64> = used.iter().map(|r| natural(r.value)).collect();
    let found = find(&values, used.iter().map(|r| r.places).max().unwrap_or(0));
    if hushed(x, meter, &rows, found.as_ref())? {
        return Ok(None);
    }
    let Some(found) = found else { return Ok(None) };
    let value = values[values.len() - 1];
    // After a long time away from the usual, the values before the last 5 are the unusual ones: coming back is no news.
    let past = finds(x, None)?.into_iter().filter(|f| f.meter == meter && m.learn_from.is_none_or(|from| f.since > from));
    let back = past.filter(|f| f.until.is_none_or(|until| until >= used[0].at)).any(|f| far(value, f.m, f.s).abs() < 2.0);
    if back {
        return Ok(None);
    }
    keep(x, &m, open, &found, at[found.since], rows[rows.len() - 1].value)
}

fn keep(x: &Cx, m: &meters::Meter, open: Option<Alert>, found: &Found, since: i64, value: i64) -> Out<Option<i64>> {
    let insert = "INSERT INTO alert_finds (alert_id, meter_id, kinds, high, m, s, since, value) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)";
    let kinds = json!(found.kinds).to_string();
    let Some(a) = open else {
        x.c.execute("INSERT INTO alerts (meter_id, asset_id, created, updated) VALUES (?1, ?2, ?3, ?3)", params![m.id, m.asset, x.now])?;
        let id = x.c.last_insert_rowid();
        x.c.execute(insert, params![id, m.id, kinds, found.high, found.m, found.s, since, value])?;
        let (observed, todo) = sentences(x, id)?;
        x.c.execute("UPDATE alerts SET observed = ?2, todo = ?3, written = 'rules' WHERE id = ?1", params![id, observed, todo])?;
        story::tell(x, "alert", id, "alert_found", json!({ "name": m.name }))?;
        return Ok(Some(id));
    };
    let before = finds(x, Some(a.id))?.into_iter().find(|f| f.meter == m.id && f.high == found.high);
    if let Some(f) = before {
        let fresh: Vec<&&str> = found.kinds.iter().filter(|k| !f.kinds.iter().any(|had| had == *k)).collect();
        if fresh.is_empty() {
            return Ok(None);
        }
        let all: Vec<&str> = KINDS.into_iter().filter(|k| f.kinds.iter().any(|had| had == k) || found.kinds.contains(k)).collect();
        x.c.execute("UPDATE alert_finds SET kinds = ?2, since = MIN(since, ?3), value = ?4 WHERE id = ?1", params![f.id, json!(all).to_string(), since, value])?;
    } else {
        x.c.execute(insert, params![a.id, m.id, kinds, found.high, found.m, found.s, since, value])?;
    }
    if a.written == "rules" {
        let (observed, todo) = sentences(x, a.id)?;
        x.c.execute("UPDATE alerts SET observed = ?2, todo = ?3 WHERE id = ?1", params![a.id, observed, todo])?;
    }
    x.c.execute("UPDATE alerts SET updated = ?2, version = version + 1 WHERE id = ?1", [a.id, x.now])?;
    story::tell(x, "alert", a.id, "alert_more", json!({ "name": m.name }))?;
    Ok(Some(a.id))
}

/// What was seen and what to do, from the numbers alone: (observed, todo).
pub fn sentences(x: &Cx, alert: i64) -> Out<(String, String)> {
    let a = one(x, alert)?;
    let mut lines = vec![];
    let mut high = true;
    for f in finds(x, Some(alert))? {
        let Some(m) = meters::one(x, f.meter)? else { continue };
        let rows = meters::recent(x, f.meter)?;
        let last: Vec<i64> = rows.iter().rev().take(RECENT).map(|r| r.value).collect();
        let (low, top) = (last.iter().min().copied().unwrap_or(f.value), last.iter().max().copied().unwrap_or(f.value));
        let usual = number((f.m * READING as f64).round() as i64, READING).to_string();
        let vars = [("name", m.name.clone()), ("unit", m.unit.clone()), ("usual", usual), ("low", number(low, READING).to_string()), ("high", number(top, READING).to_string())];
        lines.push(x.t(if low == top { "record.alert_seen_same" } else { "record.alert_seen" }, &vars));
        high = f.high;
    }
    let asset: Option<String> = db::one(x.c, "SELECT name FROM assets WHERE id = ?1", [a.asset], |r| r.get(0))?;
    let key = match (asset.is_some(), high) {
        (true, true) => "record.alert_todo_high",
        (true, false) => "record.alert_todo_low",
        (false, _) => "record.alert_todo",
    };
    Ok((lines.join("\n"), x.t(key, &[("asset", asset.unwrap_or_default())])))
}

// ---------- what the person does ----------
fn put_words(x: &Cx, a: &Alert, args: &Value) -> Out<()> {
    let word = |key: &str, had: &str| -> Out<String> { if args[key].is_string() { text(args, key, 4000) } else { Ok(had.to_string()) } };
    let (observed, todo) = (word("observed", &a.observed)?, word("todo", &a.todo)?);
    if (&observed, &todo) == (&a.observed, &a.todo) {
        return Ok(());
    }
    let written = if args["written"] == "ai" { "ai" } else { "own" };
    let sql = "UPDATE alerts SET observed = ?2, todo = ?3, written = ?4, updated = ?5, version = version + 1 WHERE id = ?1";
    x.c.execute(sql, params![a.id, observed, todo, written, x.now])?;
    story::tell(x, "alert", a.id, "alert_words", json!({}))
}

pub fn review(x: &Cx, args: &Value) -> Rpc {
    let id = id(args, "id")?;
    let act = choice(args, "act", &["need", "watch", "link"])?;
    let a = one(x, id)?;
    if a.is_closed() {
        return Err(user("error.alert_closed"));
    }
    put_words(x, &a, args)?;
    match act.as_str() {
        "link" => join(x, id, args["work"].as_i64().ok_or_else(|| user("bad.work"))?)?,
        _ if a.work.is_some() => return Err(user("error.alert_has_work")),
        "need" => set_status(x, &a, "needed")?,
        _ => set_status(x, &a, "watching")?,
    }
    Ok(json!({ "id": id }))
}

pub fn write(x: &Cx, args: &Value) -> Rpc {
    let id = id(args, "id")?;
    let Ok(a) = one(x, id) else { return Ok(json!({ "gone": true })) };
    if let Some(answer) = state::clash(x, args, "alert", id, a.version)? {
        return Ok(answer);
    }
    put_words(x, &a, args)?;
    Ok(json!({ "id": id }))
}

pub fn dismiss(x: &Cx, args: &Value) -> Rpc {
    let id = id(args, "id")?;
    let reason = choice(args, "reason", &["nothing", "known", "minor"])?;
    let note = text(args, "note", 1000)?;
    let a = one(x, id)?;
    if a.is_closed() {
        return Err(user("error.alert_closed"));
    }
    x.c.execute("UPDATE alerts SET reason = ?2, note = ?3 WHERE id = ?1", params![id, reason, note])?;
    set_status(x, &a, "dismissed")?;
    for f in finds(x, Some(id))? {
        if reason == "known" {
            x.c.execute("UPDATE meters SET learn_from = ?2, hush = '' WHERE id = ?1", [f.meter, f.since])?;
        } else {
            let hush = json!({ "from": x.now, "high": f.high, "m": f.m, "s": f.s }).to_string();
            x.c.execute("UPDATE meters SET hush = ?2 WHERE id = ?1", params![f.meter, hush])?;
        }
    }
    Ok(json!({ "id": id }))
}

// ---------- reading ----------
fn row(a: &Alert, found: &[Seen], arts: &HashMap<i64, String>) -> Value {
    let main = found.iter().find(|f| f.meter == a.meter).or(found.first());
    let mut meters: Vec<i64> = vec![];
    for f in found {
        if !meters.contains(&f.meter) {
            meters.push(f.meter);
        }
    }
    json!({
        "id": a.id, "kinds": main.map(|f| f.kinds.clone()).unwrap_or_default(), "high": main.is_none_or(|f| f.high), "meter": main.map_or(a.meter, |f| f.meter), "meters": meters,
        "asset": a.asset, "status": a.status, "created": a.created, "updated": a.updated, "work": a.work, "sample": a.sample,
        "art": a.asset.and_then(|id| arts.get(&id).cloned()).unwrap_or_else(|| "sensor".into()),
    })
}

/// The drawing of every machine that has an alert.
fn arts(x: &Cx) -> Out<HashMap<i64, String>> {
    let types = names::all(x, "asset_types")?;
    let sql = "SELECT id, name, art, types FROM assets WHERE id IN (SELECT asset_id FROM alerts)";
    let found = db::all(x.c, sql, [], |r| Ok((r.get(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))?;
    Ok(found
        .into_iter()
        .map(|(id, name, own, kinds)| (id, assets::art(&own, &crate::common::kept_ids(&kinds).iter().filter_map(|t| types.get(t)).fold(name, |s, t| s + "\n" + t))))
        .collect())
}

/// Rows for `state`.
pub fn rows(x: &Cx) -> Out<Vec<Value>> {
    let arts = arts(x)?;
    let mut found: HashMap<i64, Vec<Seen>> = HashMap::new();
    for f in finds(x, None)? {
        found.entry(f.alert).or_default().push(f);
    }
    let all = db::all(x.c, &format!("SELECT {COLUMNS} FROM alerts ORDER BY created DESC, id DESC"), [], read_row)?;
    Ok(all.iter().map(|a| row(a, found.get(&a.id).map_or(&[], Vec::as_slice), &arts)).collect())
}

/// Old readings were corrected or removed since, so that nothing unusual is left of what was found.
fn is_gone(x: &Cx, a: &Alert, found: &[Seen]) -> Out<bool> {
    for f in found {
        let rows: Vec<f64> = running(&meters::since(x, f.meter, f.since)?, &spans(x, a.asset, f.since)?).iter().map(|r| natural(r.value)).collect();
        if rows.iter().any(|v| far(*v, f.m, f.s).abs() >= 2.0) {
            return Ok(false);
        }
        let (low, high) = rows.iter().fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
        if f.kinds == ["drift"] && high - low >= 3.0 * f.s - 1e-9 {
            return Ok(false);
        }
    }
    Ok(!found.is_empty())
}

pub fn detail(x: &Cx, id: i64) -> Rpc {
    let a = one(x, id)?;
    let found = finds(x, Some(id))?;
    let mut out = row(&a, &found, &arts(x)?);
    let mut told: Vec<Value> = vec![];
    let mut last = a.checked_from.unwrap_or(x.now);
    for f in &found {
        let Some(m) = meters::one(x, f.meter)? else { continue };
        last = last.max(meters::since(x, f.meter, f.since)?.last().map_or(0, |r| r.at));
        told.push(json!({
            "meter": f.meter, "name": m.name, "unit": m.unit, "kinds": f.kinds, "high": f.high, "m": f.m, "s": f.s, "since": f.since, "until": f.until, "value": number(f.value, READING),
        }));
    }
    let past = "SELECT f.since, f.until FROM alert_finds f WHERE f.alert_id < ?1 AND f.meter_id = ?2 ORDER BY f.since";
    let past = db::all(x.c, past, [id, a.meter], |r| Ok(json!({ "from": r.get::<_, i64>(0)?, "until": r.get::<_, Option<i64>>(1)? })))?;
    state::add(&mut out, json!({
        "version": a.version, "files": files::of(x, "alert", id)?, "story": story::of(x, "alert", id)?, "observed": a.observed, "todo": a.todo, "written": a.written,
        "reason": a.reason, "note": a.note, "closed": a.closed, "days_ok": a.normal_days.min(3), "finds": told, "past": past,
        "quiet": a.status == "checking" && plus(day_of(last), 7) <= x.today(),
        "gone": is_gone(x, &a, &found)?,
    }));
    Ok(out)
}
