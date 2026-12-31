//! Meters, what was read from them, and the rules that make a request or a work when a reading calls for it.
use crate::assets::{self, Span};
use crate::common::{Cx, HOUR, READING, choice, id, ids, local, moment, number, number_or_null, plus, start_of, text, units};
use crate::parts::name_of;
use crate::{alerts, app, files, state, story};
use chrono::Months;
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::{Row, params};
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

/// How many of the last readings are enough for the list, the rules' marks and what is unusual.
const RECENT: i64 = 3000;

// ---------- rules ----------
#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    pub id: i64,
    pub meter: i64,
    pub test: String,
    pub value: i64,
    pub times: String,
    pub n: i64,
    pub m: i64,
    pub minutes: i64,
    pub base: Option<i64>,
    pub act: String,
    pub priority: String,
    pub only_after: bool,
    pub active: bool,
    /// It has fired and what it looks for has not ended yet. When counting up or down: it fired on the last reading.
    pub held: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    pub id: i64,
    pub at: i64,
    pub value: i64,
    pub places: i64,
}

impl Rule {
    pub fn counts_up_or_down(&self) -> bool {
        self.test.starts_with("every")
    }

    fn over(&self, v: i64) -> bool {
        match self.test.as_str() {
            "above" => v > self.value,
            "below" => v < self.value,
            "equal" => v == self.value,
            _ => false,
        }
    }

    /// Whether the last of these readings is what the rule looks for. They are the oldest first.
    pub fn holds(&self, rows: &[Reading]) -> bool {
        let Some(last) = rows.last() else { return false };
        match self.times.as_str() {
            "m_of_n" => rows.iter().rev().take(self.n as usize).filter(|r| self.over(r.value)).count() as i64 >= self.m,
            "lasting" => {
                let first = rows.iter().rev().take_while(|r| self.over(r.value)).last();
                first.is_some_and(|first| first.at < last.at && last.at - first.at >= self.minutes * 60_000)
            }
            _ => self.over(last.value),
        }
    }

    /// Takes the last of these readings in, and gives whether the rule fires on it.
    pub fn fires(&mut self, rows: &[Reading]) -> bool {
        let Some(v) = rows.last().map(|r| r.value) else { return false };
        if self.counts_up_or_down() {
            let way = if self.test == "every_up" { 1 } else { -1 };
            self.held = false;
            let Some(base) = self.base else {
                self.base = Some(v);
                return false;
            };
            let gone = (v - base) * way;
            if gone < 0 {
                self.base = Some(v);
                return false;
            }
            let steps = gone / self.value;
            self.base = Some(base + steps * self.value * way);
            self.held = steps > 0;
            return self.held;
        }
        let holds = self.holds(rows);
        let fires = holds && (self.times == "each" || !self.held);
        self.held = holds;
        fires
    }
}

const RULE: &str = "id, meter_id, test, value, times, n, m, minutes, base, act, priority, only_after, active, held";

fn read_rule(r: &Row) -> plugin_kit::rusqlite::Result<Rule> {
    Ok(Rule {
        id: r.get(0)?,
        meter: r.get(1)?,
        test: r.get(2)?,
        value: r.get(3)?,
        times: r.get(4)?,
        n: r.get(5)?,
        m: r.get(6)?,
        minutes: r.get(7)?,
        base: r.get(8)?,
        act: r.get(9)?,
        priority: r.get(10)?,
        only_after: r.get(11)?,
        active: r.get(12)?,
        held: r.get(13)?,
    })
}

fn rules(x: &Cx, meter: Option<i64>) -> Out<Vec<Rule>> {
    Ok(db::all(x.c, &format!("SELECT {RULE} FROM rules WHERE ?1 IS NULL OR meter_id = ?1 ORDER BY id"), [meter], read_rule)?)
}

pub fn rule_save(x: &Cx, a: &Value) -> Rpc {
    let known = a["id"].as_i64();
    let old = match known {
        Some(id) => match db::one(x.c, &format!("SELECT {RULE} FROM rules WHERE id = ?1"), [id], read_rule)? {
            None => return Ok(json!({ "gone": true })),
            found => found,
        },
        None => None,
    };
    let has = |key: &str| old.is_none() || a.get(key).is_some();
    let mut r = old.clone().unwrap_or_else(|| Rule {
        id: 0,
        meter: a["meter"].as_i64().unwrap_or(0),
        test: String::new(),
        value: 0,
        times: "crossing".into(),
        n: 1,
        m: 1,
        minutes: 0,
        base: None,
        act: String::new(),
        priority: "none".into(),
        only_after: true,
        active: true,
        held: false,
    });
    let meter = one(x, r.meter)?.ok_or_else(|| user("error.gone"))?;
    if has("test") {
        r.test = choice(a, "test", &["above", "below", "equal", "every_up", "every_down"])?;
    }
    if has("value") {
        r.value = units(&a["value"], READING).ok_or_else(|| user("bad.value"))?;
    }
    if a.get("times").is_some_and(|v| !v.is_null()) {
        r.times = choice(a, "times", &["each", "crossing", "m_of_n", "lasting"])?;
    }
    for (key, to) in [("n", &mut r.n), ("m", &mut r.m), ("minutes", &mut r.minutes)] {
        if a.get(key).is_some_and(|v| !v.is_null()) {
            *to = a[key].as_i64().ok_or_else(|| user(format!("bad.{key}")))?;
        }
    }
    if has("act") {
        r.act = choice(a, "act", &["request", "work"])?;
    }
    if a.get("priority").is_some_and(|v| !v.is_null()) {
        r.priority = choice(a, "priority", &["none", "low", "medium", "high"])?;
    }
    r.only_after = a["only_after"].as_bool().unwrap_or(r.only_after);
    r.active = a["active"].as_bool().unwrap_or(r.active);
    if r.counts_up_or_down() {
        r.times = "each".into();
        if r.value <= 0 {
            return Err(user("bad.value"));
        }
    } else if r.times == "m_of_n" {
        if !(1..=20).contains(&r.n) {
            return Err(user("bad.n"));
        }
        if !(1..=r.n).contains(&r.m) {
            return Err(user("bad.m"));
        }
    } else if r.times == "lasting" && !(1..=525_600).contains(&r.minutes) {
        return Err(user("bad.minutes"));
    }
    let last = recent(x, r.meter)?.last().map(|l| l.value);
    let looks_for = |r: &Rule| (r.test.clone(), r.value, r.times.clone(), r.n, r.m, r.minutes, r.active);
    // What came while the rule was off is not counted, unless the person gives another beginning.
    let back_on = old.as_ref().is_some_and(|o| !o.active && r.active && (a["base"].is_null() || units(&a["base"], READING) == o.base));
    if !r.counts_up_or_down() {
        r.base = None;
    } else if back_on {
        r.base = last;
    } else if a.get("base").is_some_and(|v| !v.is_null()) {
        r.base = Some(units(&a["base"], READING).ok_or_else(|| user("bad.base"))?);
    } else if r.base.is_none() || old.as_ref().is_some_and(|o| o.test != r.test) {
        r.base = last;
    }
    if old.as_ref().is_none_or(|o| looks_for(o) != looks_for(&r)) {
        r.held = false;
    }
    if old.is_none() {
        x.c.execute("INSERT INTO rules (meter_id, test, value, act, created) VALUES (?1, ?2, ?3, ?4, ?5)", params![r.meter, r.test, r.value, r.act, x.now])?;
        r.id = x.c.last_insert_rowid();
    }
    let sql = "UPDATE rules SET test = ?2, value = ?3, times = ?4, n = ?5, m = ?6, minutes = ?7, base = ?8, act = ?9, priority = ?10, only_after = ?11, active = ?12, held = ?13 WHERE id = ?1";
    x.c.execute(sql, params![r.id, r.test, r.value, r.times, r.n, r.m, r.minutes, r.base, r.act, r.priority, r.only_after, r.active, r.held])?;
    let what = if old.is_none() { "rule_made" } else { "rule_changed" };
    story::tell(x, "meter", r.meter, what, json!({ "rule": says(x, &r, &meter) }))?;
    Ok(json!({ "id": r.id }))
}

pub fn rule_delete(x: &Cx, a: &Value) -> Rpc {
    let id = id(a, "id")?;
    let r = db::one(x.c, &format!("SELECT {RULE} FROM rules WHERE id = ?1"), [id], read_rule)?.ok_or_else(|| user("error.gone"))?;
    if let Some(m) = one(x, r.meter)? {
        story::tell(x, "meter", r.meter, "rule_deleted", json!({ "rule": says(x, &r, &m) }))?;
    }
    drop_rules(x, "id", id)?;
    Ok(json!({ "id": id }))
}

fn drop_rules(x: &Cx, column: &str, id: i64) -> Out<()> {
    let of = format!("SELECT id FROM rules WHERE {column} = ?1");
    x.c.execute(&format!("DELETE FROM rule_log WHERE rule_id IN ({of})"), [id])?;
    x.c.execute(&format!("UPDATE requests SET rule_id = NULL WHERE rule_id IN ({of})"), [id])?;
    x.c.execute(&format!("UPDATE works SET rule_id = NULL WHERE rule_id IN ({of})"), [id])?;
    x.c.execute(&format!("DELETE FROM rules WHERE {column} = ?1"), [id])?;
    Ok(())
}

/// The condition of a rule as a short text, such as "Temperature above 80℃".
fn says(x: &Cx, r: &Rule, m: &Meter) -> String {
    let vars = [("name", m.name.clone()), ("value", number(r.value, READING).to_string()), ("unit", m.unit.clone())];
    x.t(&format!("record.rule_{}", r.test), &vars)
}

/// The request or work a rule made last, while it is not finished: (kind, id).
fn unfinished(x: &Cx, rule: i64) -> Out<Option<(String, i64)>> {
    let last = "SELECT made_kind, made_id FROM rule_log WHERE rule_id = ?1 AND outcome <> 'waiting' AND made_id IS NOT NULL ORDER BY id DESC LIMIT 1";
    let Some((kind, id)) = db::one(x.c, last, [rule], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? else { return Ok(None) };
    let sql = if kind == "work" {
        "SELECT COUNT(*) FROM works WHERE id = ?1 AND deleted IS NULL AND status IN ('open', 'hold', 'doing')"
    } else {
        "SELECT COUNT(*) FROM requests r WHERE id = ?1 AND (status = 'pending' OR status = 'approved' AND EXISTS (SELECT 1 FROM works w WHERE w.id = r.work_id AND w.deleted IS NULL))"
    };
    Ok((db::count(x.c, sql, [id])? > 0).then_some((kind, id)))
}

struct Run<'a> {
    x: &'a Cx<'a>,
    meter: &'a Meter,
    rules: Vec<Rule>,
    /// Rules that made something in this call already: one paste makes at most one thing for each rule.
    made_by: Vec<i64>,
    made: Vec<Value>,
}

impl Run<'_> {
    fn make(&mut self, r: &Rule, at: Reading) -> Out<(String, i64)> {
        let (x, m) = (self.x, self.meter);
        let vars = [
            ("rule", says(x, r, m)),
            ("name", m.name.clone()),
            ("value", number(at.value, READING).to_string()),
            ("unit", m.unit.clone()),
            ("at", local(at.at).format("%Y-%m-%d %H:%M").to_string()),
        ];
        let kind = if r.counts_up_or_down() { "preventive" } else { "reactive" };
        let title: String = says(x, r, m).chars().take(255).collect();
        let asset = assets::living(x, m.asset)?;
        let args = json!({ "title": title, "about": x.t("record.rule_about", &vars), "priority": r.priority, "asset": asset, "location": m.location, "rule": r.id });
        let made = if r.act == "work" {
            let mut args = args;
            args["kind"] = json!(kind);
            app::write(x, "work.save", &args)?
        } else {
            app::write(x, "request.save", &args)?
        };
        let id = made["id"].as_i64().ok_or_else(|| user("error.failed"))?;
        self.made_by.push(r.id);
        self.made.push(json!({ "kind": r.act, "id": id, "number": made["number"] }));
        Ok((r.act.clone(), id))
    }

    /// Lets every rule look at the last of these readings.
    fn step(&mut self, rows: &[Reading]) -> Out<()> {
        let Some(at) = rows.last() else { return Ok(()) };
        let mut fired: Vec<Rule> = self.rules.iter_mut().filter(|r| r.active).filter_map(|r| r.fires(rows).then(|| r.clone())).collect();
        fired.sort_by_key(|r| r.act != "work");
        let mut work: Option<(String, i64)> = None;
        for r in fired {
            let before = if r.only_after { unfinished(self.x, r.id)? } else { None };
            let (outcome, made) = if let Some(work) = work.clone().filter(|_| r.act == "request") {
                ("joined", Some(work))
            } else if before.is_some() || self.made_by.contains(&r.id) {
                ("waiting", None)
            } else {
                ("made", Some(self.make(&r, at.clone())?))
            };
            if r.act == "work" {
                work = work.or(made.clone()).or(before);
            }
            let (kind, id) = made.unzip();
            let sql = "INSERT INTO rule_log (rule_id, at, value, outcome, made_kind, made_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6)";
            self.x.c.execute(sql, params![r.id, at.at, at.value, outcome, kind, id])?;
        }
        Ok(())
    }
}

// ---------- readings ----------
/// How many decimals a value is written with.
fn places(value: i64) -> i64 {
    (0..4).find(|p| value % 10_i64.pow(4 - *p as u32) == 0).unwrap_or(4)
}

fn read_reading(r: &Row) -> plugin_kit::rusqlite::Result<Reading> {
    Ok(Reading { id: r.get(0)?, at: r.get(1)?, value: r.get(2)?, places: r.get(3)? })
}

/// The last readings, the oldest first.
pub fn recent(x: &Cx, meter: i64) -> Out<Vec<Reading>> {
    let sql = "SELECT id, at, value, places FROM readings WHERE meter_id = ?1 ORDER BY at DESC LIMIT ?2";
    let mut rows = db::all(x.c, sql, [meter, RECENT], read_reading)?;
    rows.reverse();
    Ok(rows)
}

/// The readings from a moment on, the oldest first.
pub fn since(x: &Cx, meter: i64, from: i64) -> Out<Vec<Reading>> {
    Ok(db::all(x.c, "SELECT id, at, value, places FROM readings WHERE meter_id = ?1 AND at >= ?2 ORDER BY at", [meter, from], read_reading)?)
}

pub fn readings(x: &Cx, a: &Value) -> Rpc {
    let meter = id(a, "meter")?;
    one(x, meter)?.ok_or_else(|| user("error.gone"))?;
    let days = a["days"].as_i64().unwrap_or(0);
    let from = if days > 0 { start_of(plus(x.today(), -days)) } else { i64::MIN };
    let all = since(x, meter, i64::MIN)?;
    let rules: Vec<Rule> = rules(x, Some(meter))?.into_iter().filter(|r| r.active).collect();
    let fired = db::all(x.c, "SELECT l.at FROM rule_log l JOIN rules r ON r.id = l.rule_id WHERE r.meter_id = ?1 AND r.test LIKE 'every%'", [meter], |r| r.get::<_, i64>(0))?;
    let rows: Vec<Value> = (0..all.len())
        .filter(|n| all[*n].at >= from)
        .map(|n| {
            let r = &all[n];
            let breaks = fired.contains(&r.at) || rules.iter().any(|rule| rule.holds(&all[..=n]));
            json!({ "id": r.id, "at": r.at, "value": number(r.value, READING), "breaks": breaks })
        })
        .collect();
    Ok(json!({ "rows": rows }))
}

fn read_value(a: &Value) -> Out<i64> {
    units(&a["value"], READING).ok_or_else(|| user("bad.value"))
}

pub fn reading_add(x: &Cx, a: &Value) -> Rpc {
    let id = id(a, "meter")?;
    let meter = one(x, id)?.ok_or_else(|| user("error.gone"))?;
    let given = a["rows"].as_array().filter(|r| !r.is_empty()).ok_or_else(|| user("bad.value"))?;
    let mut rows = vec![];
    for r in given {
        let at = if r["at"].is_null() { x.now } else { r["at"].as_i64().ok_or_else(|| user("bad.at"))? };
        if at > x.now {
            return Err(user("bad.at"));
        }
        rows.push((at, read_value(r)?));
    }
    rows.sort_by_key(|r| r.0);
    let mut known = since(x, id, i64::MIN)?;
    let mut newest = known.last().map_or(i64::MIN, |r| r.at);
    let mut run = Run { x, meter: &meter, rules: rules(x, Some(id))?, made_by: vec![], made: vec![] };
    let before = run.rules.clone();
    let mut added = 0;
    for (at, value) in &rows {
        let sql = "INSERT INTO readings (meter_id, at, value, places) VALUES (?1, ?2, ?3, ?4) ON CONFLICT (meter_id, at) DO NOTHING";
        if x.c.prepare_cached(sql)?.execute([id, *at, *value, places(*value)])? == 0 {
            continue;
        }
        added += 1;
        let row = Reading { id: x.c.last_insert_rowid(), at: *at, value: *value, places: places(*value) };
        if *at < newest {
            // Kept in order: rules that count or measure time look back over these.
            known.insert(known.partition_point(|r| r.at < *at), row);
            continue;
        }
        newest = *at;
        known.push(row);
        run.step(&known)?;
    }
    for (r, _) in run.rules.iter().zip(&before).filter(|(now, before)| now != before) {
        x.c.execute("UPDATE rules SET held = ?2, base = ?3 WHERE id = ?1", params![r.id, r.held, r.base])?;
    }
    let alert = if added > 0 { alerts::look(x, id)? } else { None };
    Ok(json!({ "added": added, "skipped": rows.len() - added, "made": run.made, "alert": alert }))
}

pub fn reading_save(x: &Cx, a: &Value) -> Rpc {
    let id = id(a, "id")?;
    let found = db::one(x.c, "SELECT meter_id, at, value FROM readings WHERE id = ?1", [id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)))?;
    let Some((meter, old_at, old)) = found else { return Ok(json!({ "gone": true })) };
    let at = if a.get("at").is_some() { a["at"].as_i64().filter(|at| *at <= x.now).ok_or_else(|| user("bad.at"))? } else { old_at };
    let value = if a.get("value").is_some() { read_value(a)? } else { old };
    if db::count(x.c, "SELECT COUNT(*) FROM readings WHERE meter_id = ?1 AND at = ?2 AND id <> ?3", [meter, at, id])? > 0 {
        return Err(user("error.reading_there"));
    }
    x.c.execute("UPDATE readings SET at = ?2, value = ?3, places = ?4 WHERE id = ?1", [id, at, value, places(value)])?;
    if value != old {
        story::tell(x, "meter", meter, "reading_changed", json!({ "from": number(old, READING), "to": number(value, READING) }))?;
    }
    Ok(json!({ "id": id }))
}

pub fn reading_delete(x: &Cx, a: &Value) -> Rpc {
    let ids = ids(&a["ids"]);
    let mut meters: HashMap<i64, i64> = HashMap::new();
    for id in &ids {
        let Some(meter) = db::one(x.c, "DELETE FROM readings WHERE id = ?1 RETURNING meter_id", [id], |r| r.get::<_, i64>(0))? else { continue };
        *meters.entry(meter).or_default() += 1;
    }
    for (meter, n) in meters {
        story::tell(x, "meter", meter, "reading_deleted", json!({ "n": n }))?;
    }
    Ok(json!({ "ids": ids }))
}

// ---------- meters ----------
#[derive(Debug, Clone, Default)]
pub struct Meter {
    pub id: i64,
    pub version: i64,
    pub name: String,
    pub unit: String,
    pub kind: String,
    pub asset: Option<i64>,
    pub location: Option<i64>,
    pub every: String,
    pub every_n: i64,
    pub warn: Option<i64>,
    pub alarm: Option<i64>,
    pub side: String,
    pub watch: bool,
    pub learn_from: Option<i64>,
    pub created: i64,
    pub updated: i64,
    pub sample: bool,
}

const COLUMNS: &str = "id, version, name, unit, kind, asset_id, location_id, every, every_n, warn, alarm, side, watch, learn_from, created, updated, sample";

fn read_row(r: &Row) -> plugin_kit::rusqlite::Result<Meter> {
    Ok(Meter {
        id: r.get(0)?,
        version: r.get(1)?,
        name: r.get(2)?,
        unit: r.get(3)?,
        kind: r.get(4)?,
        asset: r.get(5)?,
        location: r.get(6)?,
        every: r.get(7)?,
        every_n: r.get(8)?,
        warn: r.get(9)?,
        alarm: r.get(10)?,
        side: r.get(11)?,
        watch: r.get(12)?,
        learn_from: r.get(13)?,
        created: r.get(14)?,
        updated: r.get(15)?,
        sample: r.get(16)?,
    })
}

pub fn one(x: &Cx, id: i64) -> Out<Option<Meter>> {
    Ok(db::one(x.c, &format!("SELECT {COLUMNS} FROM meters WHERE id = ?1"), [id], read_row)?)
}

fn shown(x: &Cx, m: &Meter) -> Out<Vec<(&'static str, Value, bool)>> {
    let asset: Option<String> = db::one(x.c, "SELECT name FROM assets WHERE id = ?1", [m.asset], |r| r.get(0))?;
    let location: Option<String> = db::one(x.c, "SELECT name FROM names WHERE id = ?1", [m.location], |r| r.get(0))?;
    Ok(vec![
        ("name", json!(m.name), true),
        ("unit", json!(m.unit), true),
        ("asset", json!(asset), true),
        ("location", json!(location), true),
        ("warn", number_or_null(m.warn, READING), true),
        ("alarm", number_or_null(m.alarm, READING), true),
        ("watch", json!(m.watch), true),
    ])
}

pub fn meter_save(x: &Cx, a: &Value) -> Rpc {
    let known = a["id"].as_i64();
    let old = match known {
        Some(id) => match one(x, id)? {
            None => return Ok(json!({ "gone": true })),
            Some(m) => m,
        },
        None => Meter { kind: "gauge".into(), every: "none".into(), every_n: 1, side: "high".into(), watch: true, ..Meter::default() },
    };
    if let Some(id) = known
        && let Some(answer) = state::clash(x, a, "meter", id, old.version)?
    {
        return Ok(answer);
    }
    let mut m = old.clone();
    let has = |key: &str| a.get(key).is_some();
    if has("name") {
        m.name = text(a, "name", 255)?;
    }
    if has("unit") {
        m.unit = text(a, "unit", 20)?;
    }
    if m.name.is_empty() {
        return Err(user("bad.name"));
    }
    if m.unit.is_empty() {
        return Err(user("bad.unit"));
    }
    for (key, of, to) in [
        ("kind", &["gauge", "counter"][..], &mut m.kind),
        ("every", &["none", "hour", "day", "week", "month", "year"][..], &mut m.every),
        ("side", &["high", "low"][..], &mut m.side),
    ] {
        if has(key) {
            *to = choice(a, key, of)?;
        }
    }
    if has("asset") {
        m.asset = assets::pick(x, a, "asset", old.asset)?;
    }
    if has("location") {
        m.location = name_of(x, a, "location", "locations")?;
    }
    if a.get("every_n").is_some_and(|v| !v.is_null()) {
        m.every_n = a["every_n"].as_i64().filter(|n| (1..=1000).contains(n)).ok_or_else(|| user("bad.every_n"))?;
    }
    for (key, to) in [("warn", &mut m.warn), ("alarm", &mut m.alarm)] {
        if has(key) {
            let empty = a[key].is_null() || a[key].as_str().is_some_and(|s| s.trim().is_empty());
            *to = if empty { None } else { Some(units(&a[key], READING).ok_or_else(|| user(format!("bad.{key}")))?) };
        }
    }
    if m.warn.zip(m.alarm).is_some_and(|(warn, alarm)| if m.side == "high" { alarm <= warn } else { alarm >= warn }) {
        return Err(user("bad.alarm"));
    }
    m.watch = a["watch"].as_bool().unwrap_or(m.watch);
    if known.is_some() {
        story::tell_changes(x, "meter", m.id, &shown(x, &old)?, &shown(x, &m)?)?;
    } else {
        x.c.execute("INSERT INTO meters (name, unit, created, updated) VALUES (?1, ?2, ?3, ?3)", params![m.name, m.unit, x.now])?;
        m.id = x.c.last_insert_rowid();
        story::tell(x, "meter", m.id, "made", json!({}))?;
    }
    let sql = "UPDATE meters SET name = ?2, unit = ?3, kind = ?4, asset_id = ?5, location_id = ?6, every = ?7, every_n = ?8, warn = ?9, alarm = ?10, side = ?11, watch = ?12,
        updated = ?13, version = version + ?14 WHERE id = ?1";
    let later = i64::from(known.is_some());
    x.c.execute(sql, params![m.id, m.name, m.unit, m.kind, m.asset, m.location, m.every, m.every_n, m.warn, m.alarm, m.side, m.watch, x.now, later])?;
    files::attach(x, "meter", m.id, &a["files"])?;
    Ok(json!({ "id": m.id }))
}

pub fn meter_delete(x: &Cx, a: &Value) -> Rpc {
    let id = id(a, "id")?;
    one(x, id)?.ok_or_else(|| user("error.gone"))?;
    remove(x, id)?;
    Ok(json!({ "id": id }))
}

/// Takes a meter away with all that is only about it. An alert about other meters too stays with those.
pub fn remove(x: &Cx, id: i64) -> Out<()> {
    drop_rules(x, "meter_id", id)?;
    x.c.execute("DELETE FROM alert_finds WHERE meter_id = ?1", [id])?;
    x.c.execute("UPDATE alerts SET meter_id = (SELECT meter_id FROM alert_finds f WHERE f.alert_id = alerts.id ORDER BY f.id LIMIT 1) WHERE meter_id = ?1 AND EXISTS (SELECT 1 FROM alert_finds f WHERE f.alert_id = alerts.id)", [id])?;
    for alert in db::all(x.c, "SELECT id FROM alerts WHERE meter_id = ?1", [id], |r| r.get::<_, i64>(0))? {
        x.c.execute("UPDATE works SET alert_id = NULL WHERE alert_id = ?1", [alert])?;
        story::forget(x, "alert", alert)?;
        files::attach(x, "alert", alert, &json!([]))?;
        x.c.execute("DELETE FROM alerts WHERE id = ?1", [alert])?;
    }
    x.c.execute("DELETE FROM readings WHERE meter_id = ?1", [id])?;
    story::forget(x, "meter", id)?;
    files::attach(x, "meter", id, &json!([]))?;
    x.c.execute("DELETE FROM meters WHERE id = ?1", [id])?;
    Ok(())
}

// ---------- the list and one meter ----------
/// When the next reading is due, by the calendar of this computer.
fn next(m: &Meter, last: i64) -> Option<i64> {
    let at = local(last);
    let n = m.every_n;
    let days = |n: i64| moment(plus(at.date(), n).and_time(at.time()));
    let months = |n: i64| at.checked_add_months(Months::new(n as u32)).map(moment);
    match m.every.as_str() {
        "hour" => Some(last + n * HOUR),
        "day" => Some(days(n)),
        "week" => Some(days(n * 7)),
        "month" => months(n),
        "year" => months(n * 12),
        _ => None,
    }
}

fn row(x: &Cx, m: &Meter, readings: &[Reading], rules: &[Rule], spans: &[Span]) -> Value {
    let last = readings.last();
    let caught = rules.iter().filter(|r| r.active && r.meter == m.id).any(|r| if r.counts_up_or_down() { r.held } else { r.holds(readings) });
    let learned: Vec<Reading> = readings.iter().filter(|r| m.learn_from.is_none_or(|from| r.at >= from)).cloned().collect();
    let spans: Vec<Span> = spans.iter().filter(|s| Some(s.asset) == m.asset).cloned().collect();
    let at: Vec<i64> = alerts::running(&learned, &spans).iter().map(|r| r.at).collect();
    let spark: Vec<Value> = readings[readings.len().saturating_sub(30)..].iter().map(|r| number(r.value, READING)).collect();
    json!({
        "id": m.id, "name": m.name, "unit": m.unit, "kind": m.kind, "asset": m.asset, "location": m.location,
        "last": last.map(|r| json!({ "at": r.at, "value": number(r.value, READING) })),
        "state": if last.is_none() { "empty" } else if caught { "caught" } else { "calm" },
        "overdue": next(m, last.map_or(m.created, |r| r.at)).is_some_and(|next| next < x.now),
        "spark": spark, "watch": m.watch && m.kind == "gauge", "learning": if m.kind == "gauge" { alerts::learning(&at) } else { 0 }, "sample": m.sample,
    })
}

/// Rows for `state`.
pub fn rows(x: &Cx) -> Out<Vec<Value>> {
    let meters = db::all(x.c, &format!("SELECT {COLUMNS} FROM meters ORDER BY name, id"), [], read_row)?;
    let sql = "SELECT id, at, value, places, meter_id FROM (SELECT *, ROW_NUMBER() OVER (PARTITION BY meter_id ORDER BY at DESC) AS n FROM readings) WHERE n <= ?1 ORDER BY at";
    let mut by_meter: HashMap<i64, Vec<Reading>> = HashMap::new();
    for (meter, r) in db::all(x.c, sql, [RECENT], |r| Ok((r.get(4)?, read_reading(r)?)))? {
        by_meter.entry(meter).or_default().push(r);
    }
    let rules = rules(x, None)?;
    let first = by_meter.values().filter_map(|r| r.first()).map(|r| r.at).min();
    let spans = match first {
        Some(first) => assets::spans(x, None, first, x.now)?,
        None => vec![],
    };
    Ok(meters.iter().map(|m| row(x, m, by_meter.get(&m.id).map_or(&[], Vec::as_slice), &rules, &spans)).collect())
}

pub fn detail(x: &Cx, id: i64) -> Rpc {
    let m = one(x, id)?.ok_or_else(|| user("error.gone"))?;
    let readings = recent(x, id)?;
    let spans = match (m.asset, readings.first()) {
        (Some(asset), Some(first)) => assets::spans(x, Some(asset), first.at, x.now)?,
        _ => vec![],
    };
    let rules = rules(x, Some(id))?;
    let mut out = row(x, &m, &readings, &rules, &spans);
    let log = "SELECT l.at, l.value, l.outcome, l.made_kind, l.made_id,
            CASE l.made_kind WHEN 'work' THEN (SELECT number FROM works WHERE id = l.made_id) ELSE (SELECT number FROM requests WHERE id = l.made_id) END
        FROM rule_log l WHERE l.rule_id = ?1 ORDER BY l.id DESC LIMIT 50";
    let mut told = vec![];
    for r in &rules {
        let log = db::all(x.c, log, [r.id], |l| {
            Ok(json!({
                "at": l.get::<_, i64>(0)?, "value": number(l.get(1)?, READING), "outcome": l.get::<_, String>(2)?, "made_kind": l.get::<_, Option<String>>(3)?,
                "made_id": l.get::<_, Option<i64>>(4)?, "made_number": l.get::<_, Option<i64>>(5)?,
            }))
        })?;
        told.push(json!({
            "id": r.id, "test": r.test, "value": number(r.value, READING), "times": r.times, "n": r.n, "m": r.m, "minutes": r.minutes, "base": number_or_null(r.base, READING),
            "act": r.act, "priority": r.priority, "only_after": r.only_after, "active": r.active, "log": log,
        }));
    }
    state::add(&mut out, json!({
        "version": m.version, "files": files::of(x, "meter", id)?, "story": story::of(x, "meter", id)?, "every": m.every, "every_n": m.every_n,
        "warn": number_or_null(m.warn, READING), "alarm": number_or_null(m.alarm, READING), "side": m.side, "created": m.created, "updated": m.updated,
        "readings_count": db::count(x.c, "SELECT COUNT(*) FROM readings WHERE meter_id = ?1", [id])?, "rules": told,
        "alerts": db::all(x.c, "SELECT DISTINCT alert_id FROM alert_finds WHERE meter_id = ?1 ORDER BY alert_id DESC", [id], |r| r.get::<_, i64>(0))?,
    }));
    Ok(out)
}
