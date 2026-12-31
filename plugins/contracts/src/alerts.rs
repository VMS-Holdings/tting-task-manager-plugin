//! Alerts: some days around a date of the contracts, a regular look at what ends soon, and events of no contract.
use crate::app::Cx;
use crate::contracts::{self, Contract};
use crate::db::{all, count, one};
use crate::rpc::{Out, Rpc, s, user};
use crate::{dates, fields, filter};
use chrono::{Datelike, Local, NaiveDate, TimeZone};
use rusqlite::Row;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

const DAY: i64 = 86_400_000;
/// The app ticks once a minute; what is later than this was missed.
const LATE: i64 = 5 * 60_000;
/// What was missed longer ago than this is only written down.
const OLD: i64 = 7 * DAY;
const SENT: i64 = 200;
pub const REACH: i64 = 180;
const GROUPS: [(i64, i64); 5] = [(0, 7), (8, 30), (31, 60), (61, 90), (91, 180)];

pub struct Alert {
    pub id: i64,
    pub kind: String,
    pub active: bool,
    pub plan: Value,
    pub why: String,
    pub since: i64,
    pub sample: bool,
}

fn view(r: &Row<'_>) -> rusqlite::Result<Alert> {
    let plan: String = r.get(3)?;
    Ok(Alert { id: r.get(0)?, kind: r.get(1)?, active: r.get(2)?, plan: serde_json::from_str(&plan).unwrap_or_default(), why: r.get(4)?, since: r.get(5)?, sample: r.get(6)? })
}

pub fn list(x: &Cx) -> Out<Vec<Alert>> {
    Ok(all(x.c, "SELECT id, kind, active, plan, why, since, sample FROM alerts ORDER BY id", [], view)?)
}

fn get(x: &Cx, id: i64) -> Out<Alert> {
    one(x.c, "SELECT id, kind, active, plan, why, since, sample FROM alerts WHERE id = ?1", [id], view)?.ok_or_else(|| user("error.gone"))
}

pub fn day_of(at: i64) -> Option<NaiveDate> {
    Local.timestamp_millis_opt(at).single().map(|t| t.date_naive())
}

// ---------- what alerts and rules have in common ----------

/// Registered, not ended, not made up, and what the plan asks for.
pub fn aims(x: &Cx, plan: &Value, c: &Contract) -> bool {
    c.state == "ok"
        && !c.ended
        && !c.sample
        && (plan["folder"].is_null() || filter::in_folder(x, plan["folder"].as_i64(), c))
        && plan["type"].as_i64().is_none_or(|t| t == c.type_)
        && (plan["filter"].is_null() || filter::fits(x, &plan["filter"], c))
}

pub fn date_of(c: &Contract, key: &str) -> Option<NaiveDate> {
    dates::parse(&c.vals.get(key)?.value)
}

/// What a plan can point at now.
pub struct Known {
    folders: BTreeSet<i64>,
    types: BTreeSet<i64>,
    dates: BTreeSet<String>,
    fields: BTreeSet<String>,
}

impl Known {
    pub fn of(x: &Cx) -> Out<Self> {
        let ids = |sql: &str| all(x.c, sql, [], |r| r.get(0)).map(BTreeSet::from_iter);
        let every = fields::all(x)?;
        Ok(Known {
            folders: ids("SELECT id FROM folders")?,
            types: ids("SELECT id FROM types")?,
            dates: every.iter().filter(|f| f.kind == "date").map(|f| f.key.clone()).collect(),
            fields: every.into_iter().map(|f| f.key).chain(["name", "folder", "type", "no", "created", "status"].map(String::from)).collect(),
        })
    }

    fn filtered(&self, v: &Value) -> bool {
        match v["items"].as_array() {
            Some(items) => items.iter().all(|i| self.filtered(i)),
            None => v["key"].as_str().is_none_or(|k| self.fields.contains(k)),
        }
    }

    /// Why a plan cannot go on: something it points at was deleted.
    pub fn lost(&self, plan: &Value) -> Option<&'static str> {
        let key = plan["key"].as_str().unwrap_or_default();
        if plan["folder"].as_i64().is_some_and(|id| !self.folders.contains(&id)) {
            return Some("srv3.why.folder");
        }
        if plan["type"].as_i64().is_some_and(|id| !self.types.contains(&id)) {
            return Some("srv3.why.type");
        }
        (key != "due" && !self.dates.contains(key) || !self.filtered(&plan["filter"])).then_some("srv3.why.field")
    }
}

/// The part of a plan that says which contracts, checked.
pub fn scope(a: &Value) -> Out<Map<String, Value>> {
    let id = |k: &str| match &a[k] {
        Value::Null => Ok(Value::Null),
        v => v.as_i64().map(Value::from).ok_or_else(|| user("error.bad_value")),
    };
    let filter = match a["filter"]["items"].as_array() {
        Some(items) if !items.is_empty() => a["filter"].clone(),
        Some(_) => Value::Null,
        None if a["filter"].is_null() => Value::Null,
        None => return Err(user("error.bad_value")),
    };
    Ok(Map::from_iter([("folder".into(), id("folder")?), ("type".into(), id("type")?), ("filter".into(), filter)]))
}

/// Days from the date: less than 0 is before it.
pub fn offset(p: &Value) -> Out<i64> {
    let n = p["n"].as_i64().unwrap_or(0);
    if !(0..=REACH).contains(&n) {
        return Err(user("error.bad_value"));
    }
    match p["side"].as_str().unwrap_or("before") {
        "before" | "on" => Ok(-n),
        "after" => Ok(n),
        _ => Err(user("error.bad_value")),
    }
}

pub fn side(off: i64) -> &'static str {
    match off {
        0 => "on",
        n if n < 0 => "before",
        _ => "after",
    }
}

/// Words with a number in them: `<key>_1` when it is one, for the languages that say it differently.
pub fn counted(x: &Cx, key: &str, n: i64) -> String {
    x.t(&if n == 1 { format!("{key}_1") } else { key.to_string() }, &[("n", n.to_string())])
}

fn when(x: &Cx, off: i64) -> String {
    match side(off) {
        "on" => x.t("srv3.when.on", &[]),
        k => counted(x, &format!("srv3.when.{k}"), off.abs()),
    }
}

// ---------- plans ----------

fn time(v: &Value) -> Out<String> {
    let text = v.as_str().unwrap_or_default();
    let t = chrono::NaiveTime::parse_from_str(text, "%H:%M").map_err(|_| user("bad.time"))?;
    Ok(t.format("%H:%M").to_string())
}

fn points(a: &Value) -> Out<Vec<(i64, String)>> {
    let given = a["points"].as_array().map(Vec::as_slice).unwrap_or_default();
    if !(1..=5).contains(&given.len()) {
        return Err(user("bad.points"));
    }
    let out = given.iter().map(|p| Ok((offset(p)?, time(&p["time"])?))).collect::<Out<Vec<_>>>()?;
    if out.iter().collect::<BTreeSet<_>>().len() < out.len() {
        return Err(user("bad.same_point"));
    }
    Ok(out)
}

/// The plan as it is kept, or what is wrong with it.
fn clean(x: &Cx, kind: &str, a: &Value) -> Out<Value> {
    let kept = |all: Vec<(i64, String)>| all.into_iter().map(|(off, time)| json!({ "n": off.abs(), "side": side(off), "time": time })).collect::<Vec<_>>();
    if kind == "event" {
        let name = s(a, "name");
        if name.is_empty() {
            return Err(user("error.name_empty"));
        }
        if name.chars().count() > 80 {
            return Err(user("error.name_long"));
        }
        let date = dates::parse(&s(a, "date")).ok_or_else(|| user("error.date_bad"))?;
        return Ok(json!({ "name": name, "date": dates::iso(date), "points": kept(points(a)?) }));
    }
    let mut plan = scope(a)?;
    plan.insert("key".into(), json!(s(a, "key")));
    match kind {
        "before" => {
            plan.insert("points".into(), json!(kept(points(a)?)));
        }
        "regular" => {
            let every = s(a, "every");
            let (day, within) = (a["day"].as_i64().unwrap_or(-1), a["within"].as_i64().unwrap_or(0));
            let fits = match every.as_str() {
                "week" => (0..=6).contains(&day),
                "month" => (1..=31).contains(&day),
                _ => false,
            };
            if !fits || !(1..=REACH).contains(&within) {
                return Err(user("error.bad_value"));
            }
            for (k, v) in [("every", json!(every)), ("day", json!(day)), ("time", json!(time(&a["time"])?)), ("within", json!(within)), ("empty", json!(a["empty"] != false))] {
                plan.insert(k.into(), v);
            }
        }
        _ => return Err(user("error.bad_value")),
    }
    let plan = Value::Object(plan);
    if plan["key"] == "due" {
        return Err(user("error.bad_value"));
    }
    match Known::of(x)?.lost(&plan) {
        Some(why) => Err(user(why)),
        None => Ok(plan),
    }
}

fn moment(base: NaiveDate, off: i64, time: &str) -> Option<(NaiveDate, i64)> {
    let day = dates::add_days(base, off)?;
    Some((day, dates::moment(day, time)?))
}

/// The days and moments an event tells at, in the order of its points.
fn event_days(plan: &Value) -> Vec<(NaiveDate, i64)> {
    let date = dates::parse(&s(plan, "date"));
    let each = points(plan).unwrap_or_default();
    date.map(|d| each.iter().filter_map(|(off, t)| moment(d, *off, t)).collect()).unwrap_or_default()
}

fn regular_day(plan: &Value, d: NaiveDate) -> bool {
    let day = plan["day"].as_i64().unwrap_or(-1);
    if plan["every"] == "week" {
        return i64::from(d.weekday().num_days_from_sunday()) == day;
    }
    let last = dates::month_ends(d.year(), d.month()).map_or(31, |(_, e)| e.day());
    i64::from(d.day()) == day.min(i64::from(last))
}

// ---------- what goes out ----------

#[derive(Clone)]
pub struct Named {
    pub contract: Option<i64>,
    pub name: String,
    pub date: NaiveDate,
}

/// Who is told at each point, in days from the date.
type ByPoint = BTreeMap<i64, Vec<Named>>;

/// `from` and `to` are the days left, and are not there when the title says enough.
struct Group {
    key: String,
    from: Option<i64>,
    to: Option<i64>,
    rows: Vec<Named>,
}

/// One alert at one moment.
pub struct Fire {
    alert: Option<i64>,
    at: i64,
    /// Kept in `fired`.
    marks: Vec<String>,
    title: String,
    groups: Vec<Group>,
    empty: bool,
}

impl Fire {
    pub fn rows(&self) -> impl Iterator<Item = &Named> {
        self.groups.iter().flat_map(|g| &g.rows)
    }
}

fn by_date(rows: &mut [Named]) {
    rows.sort_by(|a, b| (a.date, &a.name).cmp(&(b.date, &b.name)));
}

fn title(x: &Cx, plan: &Value, when: &str) -> Out<String> {
    let key = plan["key"].as_str().unwrap_or_default();
    let field = fields::all(x)?.into_iter().find(|f| f.key == key).map(|f| f.name).unwrap_or_default();
    Ok(x.t("srv3.title.alert", &[("field", field), ("when", when.to_string())]))
}

/// What of the contracts ends within the plan's days, seen from `day`, near ones first.
fn regular(x: &Cx, a: &Alert, day: NaiveDate, at: i64, every: &[Contract]) -> Out<Fire> {
    let within = a.plan["within"].as_i64().unwrap_or(0);
    let key = a.plan["key"].as_str().unwrap_or_default();
    let mut found: Vec<Named> = every.iter().filter(|c| aims(x, &a.plan, c)).filter_map(|c| Some(Named { contract: Some(c.id), name: c.name.clone(), date: date_of(c, key)? })).collect();
    by_date(&mut found);
    let groups = GROUPS.iter().filter(|(from, _)| *from <= within).map(|&(from, to)| {
        let to = to.min(within);
        let rows = found.iter().filter(|r| (from..=to).contains(&dates::left(day, r.date))).cloned().collect();
        Group { key: to.to_string(), from: Some(from), to: Some(to), rows }
    });
    let groups: Vec<Group> = groups.filter(|g| !g.rows.is_empty()).collect();
    Ok(Fire { alert: Some(a.id), at, marks: vec![format!("a{}:{day}:{}", a.id, s(&a.plan, "time"))], title: title(x, &a.plan, &counted(x, "srv3.when.within", within))?, empty: a.plan["empty"] != false, groups })
}

fn grouped(x: &Cx, a: &Alert, at: i64, by: ByPoint, marks: Vec<String>) -> Out<Fire> {
    let words: Vec<String> = by.keys().map(|off| when(x, *off)).collect();
    let title = if a.kind == "event" { s(&a.plan, "name") } else { title(x, &a.plan, &words.join(", "))? };
    let left = |off: i64| (a.kind != "event" && off <= 0).then_some(-off);
    let groups = by.into_iter().rev().map(|(off, mut rows)| {
        by_date(&mut rows);
        Group { key: (-off).to_string(), from: left(off), to: left(off), rows }
    });
    Ok(Fire { alert: Some(a.id), at, marks, title, groups: groups.collect(), empty: false })
}

/// Everything of one alert whose moment is after `from` and not after `now`, and did not go out yet.
fn fires(x: &Cx, a: &Alert, from: i64, now: i64, every: &[Contract]) -> Out<Vec<Fire>> {
    let new = |mark: &str| Ok::<bool, crate::rpc::Fault>(count(x.c, "SELECT count(*) FROM fired WHERE what = ?1", [mark])? == 0);
    if a.kind == "regular" {
        let (Some(mut day), Some(last)) = (day_of(from), day_of(now)) else { return Ok(vec![]) };
        let mut out = vec![];
        while day <= last {
            let at = regular_day(&a.plan, day).then(|| dates::moment(day, &s(&a.plan, "time"))).flatten();
            if let Some(at) = at.filter(|at| (from + 1..=now).contains(at)) {
                let fire = regular(x, a, day, at, every)?;
                if new(&fire.marks[0])? {
                    out.push(fire);
                }
            }
            day = dates::add_days(day, 1).unwrap_or(NaiveDate::MAX);
        }
        return Ok(out);
    }
    let key = a.plan["key"].as_str().unwrap_or_default();
    let whom: Vec<Named> = if a.kind == "event" {
        dates::parse(&s(&a.plan, "date")).map(|date| Named { contract: None, name: s(&a.plan, "name"), date }).into_iter().collect()
    } else {
        every.iter().filter(|c| aims(x, &a.plan, c)).filter_map(|c| Some(Named { contract: Some(c.id), name: c.name.clone(), date: date_of(c, key)? })).collect()
    };
    let mut at: BTreeMap<i64, (ByPoint, Vec<String>)> = BTreeMap::new();
    for (off, time) in points(&a.plan).unwrap_or_default() {
        for r in &whom {
            let Some((_, t)) = moment(r.date, off, &time).filter(|(_, t)| (from + 1..=now).contains(t)) else { continue };
            let mark = format!("a{}:{}:{}:{off}:{time}", a.id, r.contract.unwrap_or(0), r.date);
            if new(&mark)? {
                let (by, marks) = at.entry(t).or_default();
                by.entry(off).or_default().push(r.clone());
                marks.push(mark);
            }
        }
    }
    at.into_iter().map(|(t, (by, marks))| grouped(x, a, t, by, marks)).collect()
}

fn write(x: &Cx, f: &Fire, now: i64, test: bool) -> Out<()> {
    let row = |r: &Named| json!({ "contract": r.contract, "name": r.name, "date": dates::iso(r.date) });
    let groups: Vec<Value> = f.groups.iter().map(|g| json!({ "key": g.key, "from": g.from, "to": g.to, "rows": g.rows.iter().map(row).collect::<Vec<_>>() })).collect();
    x.c.execute(
        "INSERT INTO sent (at, alert, title, test, late, body) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        (now, f.alert, &f.title, test, !test && now - f.at > LATE, json!(groups).to_string()),
    )?;
    x.c.execute("DELETE FROM sent WHERE id <= (SELECT max(id) FROM sent) - ?1", [SENT])?;
    Ok(())
}

/// A locale key and what goes into it. The app only fills in `{name}`, so a number picks its own sentence.
pub type Notice = (String, Value);

pub fn by_count(key: &str, n: usize) -> String {
    if n == 1 { format!("{key}_1") } else { key.into() }
}

/// How many things, and the nearest of them. A notice has no room for more.
fn told(key: &str, rows: &[&Named], today: NaiveDate) -> Option<Notice> {
    let n = rows.iter().map(|r| (r.contract, r.contract.is_none().then_some(&r.name))).collect::<BTreeSet<_>>().len();
    let near = rows.iter().min_by_key(|r| (r.date < today, dates::left(today, r.date).abs(), &r.name))?;
    Some((by_count(key, n), json!({ "n": n, "name": near.name, "date": dates::iso(near.date) })))
}

/// Writes down what is due and gives the notices to show. What was missed becomes one notice.
pub fn run(x: &Cx, ticked: Option<i64>, now: i64, every: &[Contract]) -> Out<(bool, Vec<Notice>)> {
    let mut out = vec![];
    for a in list(x)?.iter().filter(|a| a.active && !a.sample) {
        out.extend(fires(x, a, ticked.unwrap_or(a.since).max(a.since), now, every)?);
    }
    out.sort_by_key(|f| f.at);
    for f in &out {
        for mark in &f.marks {
            x.c.execute("INSERT OR IGNORE INTO fired (what, at) VALUES (?1, ?2)", (mark, now))?;
        }
        if f.empty || f.rows().next().is_some() {
            write(x, f, now, false)?;
        }
    }
    let today = day_of(now).unwrap_or(x.today);
    let missed: Vec<&Named> = out.iter().filter(|f| (LATE + 1..=OLD).contains(&(now - f.at))).flat_map(Fire::rows).collect();
    let fresh: Vec<&Fire> = out.iter().filter(|f| now - f.at <= LATE).collect();
    let mut notices: Vec<Notice> = told("notice.late", &missed, today).into_iter().collect();
    let (events, rows): (Vec<&Named>, Vec<&Named>) = fresh.iter().flat_map(|f| f.rows()).partition(|r| r.contract.is_none());
    notices.extend(told("notice.alert", &rows, today));
    notices.extend(events.iter().map(|e| ("notice.event".into(), json!({ "name": e.name, "date": dates::iso(e.date) }))));
    if rows.is_empty() && fresh.iter().any(|f| f.empty) {
        notices.push(("notice.none".into(), json!({})));
    }
    Ok((!out.is_empty(), notices))
}

/// Each contract at the next point it will be told about.
fn ahead(x: &Cx, a: &Alert, now: i64, every: &[Contract]) -> Out<(Option<NaiveDate>, ByPoint)> {
    let key = a.plan["key"].as_str().unwrap_or_default();
    let all = points(&a.plan)?;
    let (mut by, mut next) = (BTreeMap::<i64, Vec<Named>>::new(), None);
    for c in every.iter().filter(|c| aims(x, &a.plan, c)) {
        let Some(date) = date_of(c, key) else { continue };
        let soon = all.iter().filter_map(|(off, t)| moment(date, *off, t).map(|(day, at)| (at, day, *off))).filter(|(at, ..)| *at > now).min();
        if let Some((_, day, off)) = soon {
            next = Some(next.map_or(day, |n: NaiveDate| n.min(day)));
            by.entry(off).or_default().push(Named { contract: Some(c.id), name: c.name.clone(), date });
        }
    }
    Ok((next, by))
}

fn test(x: &Cx, a: &Alert) -> Rpc {
    let every = contracts::all(x)?;
    let mut fire = match a.kind.as_str() {
        "regular" => regular(x, a, x.today, x.now, &every)?,
        "event" => {
            let date = dates::parse(&s(&a.plan, "date")).unwrap_or(x.today);
            grouped(x, a, x.now, BTreeMap::from([(-dates::left(x.today, date), vec![Named { contract: None, name: s(&a.plan, "name"), date }])]), vec![])?
        }
        _ => {
            let (_, by) = ahead(x, a, x.now, &every)?;
            let named = points(&a.plan)?.into_iter().map(|(off, _)| (off, vec![])).collect();
            let title = grouped(x, a, x.now, named, vec![])?.title;
            let mut real: ByPoint = BTreeMap::new();
            for r in by.into_values().flatten() {
                real.entry(-dates::left(x.today, r.date)).or_default().push(r);
            }
            Fire { title, ..grouped(x, a, x.now, real, vec![])? }
        }
    };
    fire.groups.retain(|g| !g.rows.is_empty());
    fire.alert = (a.id > 0).then_some(a.id);
    write(x, &fire, x.now, true)?;
    let n = fire.rows().count();
    let rows: Vec<&Named> = fire.rows().collect();
    let (key, vars) = match told("notice.test", &rows, x.today) {
        Some((_, vars)) if a.kind == "event" => ("notice.test_event".into(), json!({ "name": vars["name"], "date": vars["date"] })),
        Some(notice) => notice,
        None => ("notice.test_none".into(), json!({})),
    };
    let app = x.app.clone();
    x.after(move || app.host.notify(&key, vars));
    Ok(json!({ "n": n }))
}

fn preview(x: &Cx, a: &Alert) -> Rpc {
    let iso = |d: Option<NaiveDate>| d.map(dates::iso);
    if a.kind == "event" {
        let days = event_days(&a.plan);
        let past: Vec<usize> = days.iter().enumerate().filter(|(_, (_, at))| *at <= x.now).map(|(i, _)| i).collect();
        let next = days.iter().filter(|(_, at)| *at > x.now).map(|(d, _)| *d).min();
        let ahead: BTreeSet<String> = days.iter().filter(|(_, at)| *at > x.now).map(|(d, _)| dates::iso(*d)).collect();
        return Ok(json!({ "dates": ahead, "past": past, "next": iso(next), "count": 1 }));
    }
    let every = contracts::all(x)?;
    let (next, n) = if a.kind == "regular" {
        let time = s(&a.plan, "time");
        let next = (0..=62).filter_map(|n| dates::add_days(x.today, n)).find(|d| regular_day(&a.plan, *d) && dates::moment(*d, &time).is_some_and(|at| at > x.now));
        (next, regular(x, a, x.today, x.now, &every)?.rows().count())
    } else {
        let (next, by) = ahead(x, a, x.now, &every)?;
        (next, by.values().map(Vec::len).sum())
    };
    Ok(json!({ "dates": iso(next).into_iter().collect::<Vec<_>>(), "past": [], "next": iso(next), "count": n }))
}

// ---------- what the screen calls ----------

impl Alert {
    /// An event whose points have all gone by.
    fn over(&self, now: i64) -> bool {
        self.kind == "event" && event_days(&self.plan).iter().all(|(_, at)| *at <= now)
    }

    fn json(&self, now: i64) -> Value {
        json!({ "id": self.id, "kind": self.kind, "active": self.active, "plan": self.plan, "why": self.why, "over": self.over(now), "sample": self.sample })
    }
}

/// What an alert is called where only its name can be shown.
pub fn label(x: &Cx, lang: &str, a: &Alert) -> Out<String> {
    if a.kind == "event" {
        return Ok(s(&a.plan, "name"));
    }
    let key = s(&a.plan, "key");
    let field = fields::all(x)?.into_iter().find(|f| f.key == key).map(|f| f.name).unwrap_or(key);
    Ok(x.env.texts.t(lang, &format!("card.alert_{}", a.kind), &[("field", field)]))
}

fn sent(x: &Cx) -> Out<Vec<Value>> {
    let view = |r: &Row<'_>| {
        let groups: String = r.get(6)?;
        Ok(json!({ "id": r.get::<_, i64>(0)?, "at": r.get::<_, i64>(1)?, "alert": r.get::<_, Option<i64>>(2)?, "title": r.get::<_, String>(3)?, "test": r.get::<_, bool>(4)?,
            "late": r.get::<_, bool>(5)?, "groups": serde_json::from_str::<Value>(&groups).unwrap_or_else(|_| json!([])) }))
    };
    Ok(all(x.c, "SELECT id, at, alert, title, test, late, body FROM sent ORDER BY id DESC LIMIT ?1", [SENT], view)?)
}

fn given(x: &Cx, a: &Value) -> Out<Alert> {
    let kind = s(a, "kind");
    Ok(Alert { id: 0, plan: clean(x, &kind, &a["plan"])?, kind, active: true, why: String::new(), since: x.now, sample: false })
}

fn save(x: &Cx, a: &Value) -> Rpc {
    let old = a["id"].as_i64().map(|id| get(x, id)).transpose()?;
    let new = given(x, a)?;
    if let Some(old) = &old
        && !a["was"].is_null()
        && a["was"] != old.plan
    {
        return Ok(json!({ "conflict": { "now": old.plan } }));
    }
    if new.over(x.now) {
        return Err(user("bad.all_past"));
    }
    let Some(old) = old else {
        x.c.execute("INSERT INTO alerts (kind, plan, since) VALUES (?1, ?2, ?3)", (&new.kind, new.plan.to_string(), x.now))?;
        return Ok(json!({ "id": x.c.last_insert_rowid() }));
    };
    x.c.execute("UPDATE alerts SET kind = ?2, plan = ?3, why = '', since = ?4, sample = 0 WHERE id = ?1", (old.id, &new.kind, new.plan.to_string(), x.now))?;
    Ok(json!({ "id": old.id }))
}

/// Ids are used again, so nothing may be left under one that is gone.
fn delete(x: &Cx, id: i64) -> Rpc {
    get(x, id)?;
    x.c.execute("DELETE FROM alerts WHERE id = ?1", [id])?;
    x.c.execute("UPDATE sent SET alert = NULL WHERE alert = ?1", [id])?;
    x.c.execute("DELETE FROM fired WHERE what LIKE ?1", [format!("a{id}:%")])?;
    Ok(json!({}))
}

pub fn call(x: &Cx, name: &str, a: &Value) -> Rpc {
    let id = a["id"].as_i64().unwrap_or(0);
    match name {
        "alerts.list" => Ok(json!({ "rows": list(x)?.iter().map(|a| a.json(x.now)).collect::<Vec<_>>(), "sent": sent(x)? })),
        "alerts.save" => save(x, a),
        "alerts.toggle" => {
            let old = get(x, id)?;
            let on = a["active"] == true;
            if on && old.kind != "event"
                && let Some(why) = Known::of(x)?.lost(&old.plan)
            {
                return Err(user(why));
            }
            x.c.execute("UPDATE alerts SET active = ?2, why = '', since = CASE WHEN ?2 AND NOT active THEN ?3 ELSE since END WHERE id = ?1", (id, on, x.now))?;
            Ok(json!({}))
        }
        "alerts.delete" => delete(x, id),
        "alerts.test" => test(x, &if a["id"].is_null() { given(x, a)? } else { get(x, id)? }),
        "alerts.preview" => {
            let mut a = a.clone();
            if a["kind"] == "event" && s(&a["plan"], "name").is_empty() {
                a["plan"]["name"] = json!("-");
            }
            preview(x, &given(x, &a)?)
        }
        _ => Err(user("error.failed")),
    }
}

/// The alert that is there from the first day.
pub fn first(x: &Cx) -> Out<()> {
    let point = |n: i64| json!({ "n": n, "side": "before", "time": "09:00" });
    let plan = json!({ "folder": null, "type": null, "filter": null, "key": "ends", "points": [point(30), point(7)] });
    x.c.execute("INSERT INTO alerts (kind, plan, since) VALUES ('before', ?1, ?2)", (plan.to_string(), x.now))?;
    Ok(())
}

pub fn add_event(x: &Cx, name: &str, date: &str, days: i64, sample: bool) -> Out<i64> {
    let plan = clean(x, "event", &json!({ "name": name, "date": date, "points": [{ "n": days, "side": "before", "time": "09:00" }] }))?;
    x.c.execute("INSERT INTO alerts (kind, plan, since, sample) VALUES ('event', ?1, ?2, ?3)", (plan.to_string(), x.now, sample))?;
    Ok(x.c.last_insert_rowid())
}
