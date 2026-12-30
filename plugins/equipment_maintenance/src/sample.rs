//! Made-up records to look around with, dated back from the day they are put in, and taking them away again.
use crate::common::{Cx, HOUR, day_of, kept_ids, keep_ids, local, moment, plus, prefs};
use crate::{app, files, meters, names, story};
use chrono::NaiveTime;
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

/// Tables whose rows are marked as samples. The first ones are records that others can point at.
const TABLES: [&str; 13] =
    ["names", "assets", "requests", "works", "causes", "parts", "orders", "meters", "alerts", "rules", "asset_status", "readings", "stock_log"];
/// What the number of samples counts.
const COUNTED: usize = 10;

// ---------- making ----------
type Ids = HashMap<&'static str, i64>;

/// A stop of the machine a work is about: (planned, hours, the place of the reason in the list a new plugin starts with).
type Stop = Option<(bool, i64, usize)>;

struct Work {
    key: &'static str,
    asset: &'static str,
    kind: &'static str,
    priority: &'static str,
    /// Days ago.
    made: i64,
    done: i64,
    parts: &'static [(&'static str, i64)],
    minutes: i64,
    who: &'static str,
    stop: Stop,
}

#[allow(clippy::too_many_arguments)]
const fn fixed(key: &'static str, asset: &'static str, made: i64, done: i64, parts: &'static [(&'static str, i64)], minutes: i64, who: &'static str, stop: Stop) -> Work {
    Work { key, asset, kind: "reactive", priority: "high", made, done, parts, minutes, who, stop }
}

#[allow(clippy::too_many_arguments)]
const fn cared(key: &'static str, asset: &'static str, made: i64, done: i64, parts: &'static [(&'static str, i64)], minutes: i64, who: &'static str, stop: Stop) -> Work {
    Work { key, asset, kind: "preventive", priority: "medium", made, done, parts, minutes, who, stop }
}

const fn broken(hours: i64, reason: usize) -> Stop {
    Some((false, hours, reason))
}

const fn planned(hours: i64) -> Stop {
    Some((true, hours, 5))
}

/// Finished work that began without a request, a reading or an alert.
const DONE: &[Work] = &[
    fixed("belt1_old", "conveyor1", 175, 174, &[("belt", 2)], 90, "taemin", broken(5, 0)),
    cared("press_oil", "press", 170, 165, &[("press_oil", 2)], 120, "doyun", planned(4)),
    cared("air_oil", "compressor", 160, 158, &[("air_oil", 1)], 60, "taemin", None),
    cared("battery", "forklift", 150, 149, &[], 30, "areum", None),
    fixed("roller", "conveyor2", 141, 140, &[("bearing", 4)], 150, "sora", broken(9, 0)),
    fixed("seal", "pump", 128, 126, &[("seal", 1)], 100, "doyun", broken(6, 0)),
    fixed("packing", "press", 118, 117, &[("packing", 2)], 120, "doyun", broken(11, 0)),
    cared("drain", "dryer", 110, 108, &[], 45, "areum", None),
    cared("grease", "conveyor1", 101, 99, &[], 40, "taemin", None),
    fixed("sensor", "conveyor2", 92, 91, &[("sensor", 1)], 35, "sora", broken(2, 1)),
    cared("filter", "compressor", 84, 82, &[("filter", 1)], 30, "taemin", planned(1)),
    Work { key: "fan", asset: "", kind: "other", priority: "low", made: 76, done: 74, parts: &[], minutes: 50, who: "areum", stop: None },
    fixed("belt2_old", "conveyor2", 66, 65, &[("belt", 2), ("bolt", 8)], 95, "sora", broken(7, 0)),
    fixed("hose", "press", 38, 37, &[("press_oil", 1)], 110, "doyun", broken(8, 0)),
    cared("tension", "conveyor1", 27, 26, &[("belt", 1)], 45, "taemin", planned(1)),
];

/// (days ago, value) of the hours the compressor has run.
const HOURS_RUN: [(i64, f64); 13] = [
    (86, 8240.0),
    (79, 8310.0),
    (72, 8375.0),
    (65, 8440.0),
    (58, 8505.0),
    (51, 8575.0),
    (44, 8640.0),
    (37, 8700.0),
    (30, 8765.0),
    (23, 8830.0),
    (16, 8900.0),
    (9, 8965.0),
    (2, 9030.0),
];
const WARM: [f64; 14] = [62.0, 63.0, 61.0, 62.0, 64.0, 62.0, 61.0, 63.0, 62.0, 63.0, 62.0, 61.0, 63.0, 62.0];
const HOT: [f64; 5] = [67.0, 68.0, 67.0, 68.0, 67.0];
const CURRENT: [f64; 7] = [4.2, 4.1, 4.3, 4.2, 4.2, 4.3, 4.1];
/// Days ago on which the current of the motor jumped.
const JUMP: i64 = 45;

type Do<'a> = Box<dyn FnOnce(&Maker, &Cx, &mut Ids) -> Out<()> + 'a>;

struct Maker<'a> {
    x: &'a Cx<'a>,
    reasons: Vec<i64>,
    /// What one of the round prices below is worth in the person's currency.
    worth: f64,
    steps: std::cell::RefCell<Vec<(i64, Do<'a>)>>,
}

impl<'a> Maker<'a> {
    /// The moment `days` days ago at `hour` o'clock.
    fn at(&self, days: i64, hour: u32) -> i64 {
        moment(plus(self.x.today(), -days).and_time(NaiveTime::from_hms_opt(hour, 0, 0).unwrap_or_default()))
    }

    /// The moment `days` days before two hours ago, for what is read every day.
    fn read_at(&self, days: i64) -> i64 {
        let now = local(self.x.now - 2 * HOUR);
        moment(plus(now.date(), -days).and_time(now.time()))
    }

    fn t(&self, key: &str) -> String {
        let key = format!("sample.{key}");
        let text = self.x.t(&key, &[]);
        if text == key { String::new() } else { text }
    }

    fn price(&self, n: f64) -> f64 {
        n * self.worth
    }

    /// To be done at `at`. Everything is done in the order of its time, so that numbers and stock follow each other.
    fn then(&self, at: i64, what: impl FnOnce(&Maker, &Cx, &mut Ids) -> Out<()> + 'a) {
        self.steps.borrow_mut().push((at, Box::new(what)));
    }
}

fn made(out: &Value) -> Out<i64> {
    out["id"].as_i64().ok_or_else(|| user("error.failed"))
}

fn opt(ids: &Ids, key: &str) -> Value {
    ids.get(key).map_or(Value::Null, |id| json!(id))
}

pub fn load(x: &Cx, _: &Value) -> Rpc {
    if db::count(x.c, "SELECT COUNT(*) FROM assets WHERE sample = 1", [])? > 0 {
        return Err(user("error.sample_there"));
    }
    let mut last = vec![];
    for table in TABLES {
        last.push(db::count(x.c, &format!("SELECT COALESCE(MAX(id), 0) FROM {table}"), [])?);
    }
    let currency = prefs(x)?.currency;
    let worth = match currency.as_str() {
        "KRW" | "CLP" => 1000.0,
        "JPY" => 100.0,
        "VND" => 20_000.0,
        "CNY" | "BRL" => 5.0,
        _ => 1.0,
    };
    let reasons = db::all(x.c, "SELECT id FROM names WHERE list = 'reasons' ORDER BY seq, id", [], |r| r.get(0))?;
    let m = Maker { x, reasons, worth, steps: Default::default() };
    let mut ids = Ids::new();
    let start = Cx { c: x.c, env: x.env, now: m.at(182, 8) };
    people_and_places(&m, &start, &mut ids)?;
    assets(&m, &start, &mut ids)?;
    parts(&m, &start, &mut ids)?;
    past_works(&m);
    readings(&m, &start, &mut ids)?;
    orders(&m);
    requests(&m);
    open_works(&m);
    let mut steps = m.steps.take();
    steps.sort_by_key(|s| s.0);
    for (at, step) in steps {
        step(&m, &Cx { c: x.c, env: x.env, now: at.min(x.now) }, &mut ids)?;
    }
    for (table, last) in TABLES.iter().zip(last) {
        x.c.execute(&format!("UPDATE {table} SET sample = 1 WHERE id > ?1"), [last])?;
    }
    let n = plan(x)?;
    Ok(json!({ "sample": n.delete + n.keep }))
}

fn people_and_places(m: &Maker, x: &Cx, ids: &mut Ids) -> Out<()> {
    for (list, keys) in [
        ("locations", &["line1", "line2", "utility", "packing"][..]),
        ("people", &["sora", "taemin", "doyun", "areum", "team"][..]),
        ("vendors", &["belt", "bearing", "fluid"][..]),
        ("asset_types", &["moving", "air", "press", "carrier"][..]),
        ("part_types", &["belt", "filter", "bearing", "oil", "electric"][..]),
        ("categories", &["machine", "electric", "safety"][..]),
    ] {
        for key in keys {
            let id = names::find_or_make(x, list, &m.t(&format!("{list}.{key}")))?;
            ids.insert(name_key(list, key), id);
        }
    }
    let sample = |id: i64| -> Out<bool> { Ok(db::count(x.c, "SELECT COUNT(*) FROM names WHERE id = ?1 AND contact = '' AND team = 0 AND team_id IS NULL", [id])? > 0) };
    let team = ids["person_team"];
    if sample(team)? {
        app::write(x, "name.save", &json!({ "id": team, "team": true }))?;
        for key in ["person_sora", "person_taemin", "person_doyun"] {
            if sample(ids[key])? {
                app::write(x, "name.save", &json!({ "id": ids[key], "team_id": team }))?;
            }
        }
    }
    for (key, vendor) in [("belt", "vendor_belt"), ("bearing", "vendor_bearing"), ("fluid", "vendor_fluid")] {
        if sample(ids[vendor])? {
            app::write(x, "name.save", &json!({ "id": ids[vendor], "contact": m.t(&format!("vendors.{key}_contact")), "note": m.t("vendors.note") }))?;
        }
    }
    // Work for "me" needs a me: while there is none, one of the made-up people stands in until the samples are taken away.
    let me = match prefs(x)?.me {
        Some(me) => me,
        None => {
            app::write(x, "prefs.save", &json!({ "me": ids["person_sora"] }))?;
            db::put_setting(x.c, "sample_me", &json!(ids["person_sora"]))?;
            ids["person_sora"]
        }
    };
    ids.insert("me", me);
    Ok(())
}

fn name_key(list: &str, key: &str) -> &'static str {
    match (list, key) {
        ("locations", "line1") => "line1",
        ("locations", "line2") => "line2",
        ("locations", "utility") => "utility",
        ("locations", _) => "packing_place",
        ("people", "sora") => "person_sora",
        ("people", "taemin") => "person_taemin",
        ("people", "doyun") => "person_doyun",
        ("people", "areum") => "person_areum",
        ("people", _) => "person_team",
        ("vendors", "belt") => "vendor_belt",
        ("vendors", "bearing") => "vendor_bearing",
        ("vendors", _) => "vendor_fluid",
        ("asset_types", "moving") => "type_moving",
        ("asset_types", "air") => "type_air",
        ("asset_types", "press") => "type_press",
        ("asset_types", _) => "type_carrier",
        ("part_types", "belt") => "type_belt",
        ("part_types", "filter") => "type_filter",
        ("part_types", "bearing") => "type_bearing",
        ("part_types", "oil") => "type_oil",
        ("part_types", _) => "type_electric",
        (_, "machine") => "category_machine",
        (_, "electric") => "category_electric",
        _ => "category_safety",
    }
}

fn person(who: &str) -> &'static str {
    name_key("people", who)
}

fn assets(m: &Maker, x: &Cx, ids: &mut Ids) -> Out<()> {
    for (key, place, criticality, kind, parent, art, model, year) in [
        ("conveyor1", "line1", "important", "type_moving", "", "conveyor", "SB-600", 2019),
        ("conveyor2", "line2", "critical", "type_moving", "", "conveyor", "SB-600", 2021),
        ("motor", "line2", "important", "type_moving", "conveyor2", "motor", "SM-22", 2021),
        ("compressor", "utility", "critical", "type_air", "", "compressor", "SC-37", 2020),
        ("dryer", "utility", "normal", "type_air", "compressor", "other", "SD-10", 2020),
        ("press", "line1", "critical", "type_press", "", "press", "SP-80", 2017),
        ("forklift", "packing_place", "normal", "type_carrier", "", "forklift", "SF-15", 2018),
        ("pump", "utility", "important", "", "", "pump", "SW-05", 2016),
    ] {
        let kinds: Vec<Value> = ids.get(kind).map(|k| json!(k)).into_iter().collect();
        let args = json!({
            "name": m.t(&format!("assets.{key}.name")), "about": m.t(&format!("assets.{key}.about")), "location": ids[place], "criticality": criticality, "types": kinds,
            "parent": opt(ids, parent), "art": art, "maker": m.t("maker"), "model": model, "serial": format!("{model}-{year}07"), "year": year, "assignees": [ids["person_team"]],
        });
        ids.insert(key, made(&app::write(x, "asset.save", &args)?)?);
    }
    Ok(())
}

fn parts(m: &Maker, x: &Cx, ids: &mut Ids) -> Out<()> {
    let critical: Option<i64> = db::one(x.c, "SELECT id FROM names WHERE list = 'part_types' AND critical = 1 ORDER BY id", [], |r| r.get(0))?;
    type Row = (&'static str, &'static str, bool, &'static str, &'static [&'static str], &'static str, f64, i64, Option<i64>, f64);
    let rows: [Row; 10] = [
        ("belt", "part_belt", true, "type_belt", &["conveyor1", "conveyor2"], "vendor_belt", 3.0, 4, Some(10), 86.0),
        ("filter", "part_filter", false, "type_filter", &["compressor"], "vendor_belt", 6.0, 4, Some(12), 32.0),
        ("bearing", "part_bearing", false, "type_bearing", &["conveyor1", "conveyor2", "pump"], "vendor_bearing", 2.0, 6, Some(30), 7.2),
        ("packing", "part_packing", true, "", &["press"], "vendor_fluid", 2.0, 2, Some(6), 41.5),
        ("air_oil", "part_air_oil", false, "type_oil", &["compressor"], "vendor_fluid", 7.0, 2, Some(8), 98.0),
        ("bolt", "part_bolt", false, "", &[], "vendor_bearing", 248.0, 50, None, 0.15),
        ("press_oil", "part_press_oil", false, "type_oil", &["press"], "vendor_fluid", 5.0, 2, Some(6), 72.0),
        ("sensor", "part_sensor", false, "type_electric", &["conveyor1", "conveyor2"], "vendor_bearing", 4.0, 1, Some(5), 24.0),
        ("pad", "part_pad", false, "", &["forklift"], "vendor_bearing", 2.0, 1, Some(4), 38.0),
        ("seal", "part_seal", false, "", &["pump"], "vendor_fluid", 3.0, 1, Some(4), 27.0),
    ];
    for (n, (key, own, is_critical, kind, used_in, vendor, stock, low, high, price)) in rows.into_iter().enumerate() {
        let kinds: Vec<i64> = critical.filter(|_| is_critical).into_iter().chain(ids.get(kind).copied()).collect();
        let assets: Vec<i64> = used_in.iter().map(|a| ids[a]).collect();
        let args = json!({
            "name": m.t(&format!("parts.{key}")), "code": format!("SP-{:03}", n + 1), "types": kinds, "bin": m.x.t("sample.parts.shelf", &[("n", format!("{}-{}", n / 4 + 1, n % 4 + 1))]),
            "stock": stock, "low": low, "high": high, "price": m.price(price), "vendor": ids[vendor], "vendor_code": format!("VX-{}", 1040 + n * 7), "assets": assets, "force_same": true,
        });
        ids.insert(own, made(&app::write(x, "part.save", &args)?)?);
    }
    Ok(())
}

fn part_key(key: &str) -> &'static str {
    match key {
        "belt" => "part_belt",
        "filter" => "part_filter",
        "bearing" => "part_bearing",
        "packing" => "part_packing",
        "air_oil" => "part_air_oil",
        "bolt" => "part_bolt",
        "press_oil" => "part_press_oil",
        "sensor" => "part_sensor",
        "pad" => "part_pad",
        _ => "part_seal",
    }
}

/// Working time, the parts taken out and what was done, in the texts of `key`.
fn finish(m: &Maker, x: &Cx, ids: &Ids, work: i64, key: &str, who: &str, minutes: i64) -> Out<()> {
    let rate = m.price(30.0);
    app::write(x, "work.time", &json!({ "work": work, "kind": "work", "minutes": minutes, "rate": rate, "person": ids[person(who)], "day": day_of(x.now).to_string() }))?;
    let text = |field: &str| m.t(&format!("works.{key}.{field}"));
    app::write(x, "work.complete", &json!({ "id": work, "diagnosis": text("diagnosis"), "repair": text("repair"), "trouble": text("trouble"), "up": false }))?;
    Ok(())
}

fn lines(ids: &Ids, parts: &[(&str, i64)]) -> Vec<Value> {
    parts.iter().map(|(p, qty)| json!({ "part": ids[part_key(p)], "qty": qty })).collect()
}

fn stand_still(m: &Maker, asset: &'static str, from: i64, stop: Stop) {
    let Some((planned, hours, reason)) = stop else { return };
    m.then(from, move |m, x, ids| {
        let args = json!({ "id": ids[asset], "state": "down", "planned": planned, "reason": m.reasons.get(reason), "since": x.now });
        app::write(x, "asset.status", &args).map(|_| ())
    });
    m.then(from + hours * HOUR, move |_, x, ids| app::write(x, "asset.status", &json!({ "id": ids[asset], "state": "up", "since": x.now })).map(|_| ()));
}

fn past_works(m: &Maker) {
    for w in DONE {
        m.then(m.at(w.made, 9), move |m, x, ids| {
            let text = |field: &str| m.t(&format!("works.{}.{field}", w.key));
            let category = if w.key == "sensor" { "category_electric" } else { "category_machine" };
            let args = json!({
                "title": text("title"), "about": text("about"), "kind": w.kind, "priority": w.priority, "asset": opt(ids, w.asset), "location": if w.asset.is_empty() { json!(ids["packing_place"]) } else { Value::Null },
                "assignees": [ids[person(w.who)]], "categories": [ids[category]], "due": m.at(w.done - 1, 12), "estimate": w.minutes / 30 * 30, "parts": lines(ids, w.parts),
            });
            ids.insert(w.key, made(&app::write(x, "work.save", &args)?)?);
            Ok(())
        });
        stand_still(m, w.asset, m.at(w.done, 10), w.stop);
        m.then(m.at(w.done, 10) + w.stop.map_or(2, |s| s.1) * HOUR + HOUR / 4, move |m, x, ids| {
            if w.key == "hose" {
                let cost = json!({ "work": ids[w.key], "kind": "travel", "amount": m.price(50.0), "about": m.t("outside") });
                app::write(x, "work.cost", &cost)?;
            }
            finish(m, x, ids, ids[w.key], w.key, w.who, w.minutes)?;
            if matches!(w.key, "roller" | "packing") { cause(m, x, ids, w) } else { Ok(()) }
        });
    }
}

/// Why it broke, in words from the lists a new plugin starts with.
fn cause(m: &Maker, x: &Cx, ids: &Ids, w: &Work) -> Out<()> {
    let nth = i64::from(w.key == "packing") * 2;
    let sql = "SELECT id, name FROM cause_choices WHERE kind = 'category' ORDER BY seq, id LIMIT 1 OFFSET ?1";
    let Some((category, name)) = db::one(x.c, sql, [nth], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? else { return Ok(()) };
    let mut args = json!({ "asset": ids[w.asset], "work": ids[w.key], "category": name, "note": m.t(&format!("cause_notes.{}", w.key)) });
    for (kind, key) in [("problem", "problems"), ("failure", "failures"), ("cause", "causes"), ("remedy", "remedies")] {
        // The second problem of the hydraulic list is the leak; elsewhere the first of each fits.
        let skip = i64::from(nth > 0 && kind == "problem");
        let sql = "SELECT name FROM cause_choices WHERE parent_id = ?1 AND kind = ?2 ORDER BY seq, id LIMIT 1 OFFSET ?3";
        let Some(word) = db::one(x.c, sql, (category, kind, skip), |r| r.get::<_, String>(0))? else { return Ok(()) };
        args[key] = json!([word]);
    }
    app::write(x, "cause.save", &args).map(|_| ())
}

fn readings(m: &Maker, x: &Cx, ids: &mut Ids) -> Out<()> {
    let first = Cx { c: x.c, env: x.env, now: m.at(90, 8) };
    let meter = |key: &str, more: Value| -> Out<i64> {
        let mut args = json!({ "name": m.t(&format!("meters.{key}")) });
        crate::state::add(&mut args, more);
        made(&app::write(&first, "meter.save", &args)?)
    };
    let temperature = meter("temperature", json!({ "unit": "℃", "asset": ids["compressor"], "location": ids["utility"], "every": "day", "warn": 70, "alarm": 80 }))?;
    let current = meter("current", json!({ "unit": "A", "asset": ids["motor"], "location": ids["line2"], "every": "day", "warn": 5.5, "alarm": 7 }))?;
    let hours = meter("hours", json!({ "unit": m.t("meters.hours_unit"), "kind": "counter", "asset": ids["compressor"], "location": ids["utility"], "every": "week" }))?;
    app::write(&first, "rule.save", &json!({ "meter": hours, "test": "every_up", "value": 500, "base": 8000, "act": "work", "priority": "medium" }))?;

    let add = move |x: &Cx, meter: i64, value: f64| app::write(x, "reading.add", &json!({ "meter": meter, "rows": [{ "at": x.now, "value": value }] }));
    for n in 0..40_usize {
        let value = if n < 35 { WARM[n % WARM.len()] } else { HOT[n - 35] };
        m.then(m.read_at(39 - n as i64), move |_, x, _| add(x, temperature, value).map(|_| ()));
    }
    for ago in 0..80_i64 {
        let value = if ago == JUMP { 5.9 } else { CURRENT[(ago % 7) as usize] };
        m.then(m.read_at(ago), move |m, x, ids| {
            let out = add(x, current, value)?;
            if let Some(alert) = out["alert"].as_i64() {
                let words = json!({ "id": alert, "act": "need", "observed": m.t("alert.observed"), "todo": m.t("alert.todo") });
                app::write(x, "alert.review", &words)?;
                ids.insert("alert", alert);
            }
            Ok(())
        });
    }
    // The next day at the desk: a work from the alert. It is solved once the values stay as usual.
    m.then(m.read_at(JUMP - 1) + HOUR, |m, x, ids| {
        let text = |field: &str| m.t(&format!("works.terminal.{field}"));
        let args = json!({
            "title": text("title"), "about": text("about"), "kind": "reactive", "priority": "high", "asset": ids["motor"], "assignees": [ids["me"]], "categories": [ids["category_electric"]],
            "alert": opt(ids, "alert"), "due": x.now + 24 * HOUR,
        });
        ids.insert("terminal", made(&app::write(x, "work.save", &args)?)?);
        Ok(())
    });
    m.then(m.read_at(JUMP - 1) + 3 * HOUR, |m, x, ids| finish(m, x, ids, ids["terminal"], "terminal", "sora", 70));

    for (ago, value) in HOURS_RUN {
        m.then(m.read_at(ago) - HOUR / 2, move |_, x, ids| {
            let out = add(x, hours, value)?;
            if let Some(work) = out["made"][0]["id"].as_i64() {
                let is_first = !ids.contains_key("hours_done");
                ids.insert(if is_first { "hours_done" } else { "hours_next" }, work);
                let who = if is_first { ids["person_taemin"] } else { ids["me"] };
                app::write(x, "work.set", &json!({ "ids": [work], "assignees": [who], "due": x.now + if is_first { 48 } else { 120 } * HOUR, "due_time": false }))?;
            }
            Ok(())
        });
    }
    stand_still(m, "compressor", m.at(56, 6), planned(2));
    m.then(m.at(56, 6) + 2 * HOUR + HOUR / 4, |m, x, ids| {
        let work = ids["hours_done"];
        app::write(x, "work.part", &json!({ "work": work, "part": ids["part_air_oil"], "qty": 1 }))?;
        finish(m, x, ids, work, "hours_done", "taemin", 60)
    });
    Ok(())
}

fn orders(m: &Maker) {
    let line = |ids: &Ids, part: &str, qty: i64, price: f64| json!({ "part": ids[part_key(part)], "qty": qty, "price": price });
    let receive = |x: &Cx, order: i64, lines: &[(usize, i64)], note: String| -> Out<()> {
        let items = db::all(x.c, "SELECT id FROM order_items WHERE order_id = ?1 ORDER BY seq", [order], |r| r.get::<_, i64>(0))?;
        let lines: Vec<Value> = lines.iter().map(|(n, qty)| json!({ "item": items[*n], "qty": qty })).collect();
        app::write(x, "order.receive", &json!({ "id": order, "lines": lines, "note": note })).map(|_| ())
    };
    m.then(m.at(50, 10), move |m, x, ids| {
        let args = json!({
            "vendor": ids["vendor_belt"], "due": plus(m.x.today(), -43).to_string(), "note": m.t("orders.done"), "items": [line(ids, "belt", 5, m.price(86.0)), line(ids, "bearing", 20, m.price(7.5))],
            "extras": [{ "name": m.t("orders.shipping"), "kind": "amount", "value": m.price(5.0) }],
        });
        ids.insert("order_done", made(&app::write(x, "order.save", &args)?)?);
        Ok(())
    });
    m.then(m.at(49, 9), |_, x, ids| app::write(x, "order.approve", &json!({ "id": ids["order_done"] })).map(|_| ()));
    m.then(m.at(43, 14), move |_, x, ids| receive(x, ids["order_done"], &[(0, 5), (1, 20)], String::new()));
    m.then(m.at(42, 9), |_, x, ids| app::write(x, "order.complete", &json!({ "id": ids["order_done"] })).map(|_| ()));

    m.then(m.at(12, 11), move |m, x, ids| {
        let args = json!({ "vendor": ids["vendor_fluid"], "due": plus(m.x.today(), 3).to_string(), "items": [line(ids, "packing", 4, m.price(41.5)), line(ids, "press_oil", 4, m.price(74.0))] });
        ids.insert("order_partial", made(&app::write(x, "order.save", &args)?)?);
        Ok(())
    });
    m.then(m.at(11, 9), |_, x, ids| app::write(x, "order.approve", &json!({ "id": ids["order_partial"] })).map(|_| ()));
    m.then(m.at(4, 15), move |m, x, ids| receive(x, ids["order_partial"], &[(1, 2)], m.t("orders.partial")));

    m.then(m.at(1, 15), move |m, x, ids| {
        let args = json!({
            "vendor": ids["vendor_belt"], "due": plus(m.x.today(), 8).to_string(), "note": m.t("orders.waiting"), "items": [line(ids, "belt", 7, m.price(86.0)), line(ids, "filter", 8, m.price(32.0))],
        });
        app::write(x, "order.save", &args).map(|_| ())
    });
}

/// A request in the words of `key`. The one about the sound also tells that the machine stopped just then.
fn ask(m: &Maker, x: &Cx, ids: &mut Ids, key: &'static str, asset: &str, priority: &str, who: &str) -> Out<i64> {
    let text = |field: &str| m.t(&format!("requests.{key}.{field}"));
    let mut args = json!({ "title": text("title"), "about": text("about"), "priority": priority, "asset": opt(ids, asset), "person": ids[person(who)] });
    if asset.is_empty() {
        args["location"] = json!(ids["packing_place"]);
    }
    if key == "sound" {
        args["stop"] = json!({ "planned": false, "reason": m.reasons.first(), "since": x.now });
    }
    let id = made(&app::write(x, "request.save", &args)?)?;
    ids.insert(key, id);
    Ok(id)
}

fn approve(m: &Maker, x: &Cx, ids: &mut Ids, request: &'static str, key: &'static str, more: Value) -> Out<()> {
    let mut work = json!({ "categories": [ids["category_machine"]] });
    let title = m.t(&format!("works.{key}.title"));
    if !title.is_empty() {
        work["title"] = json!(title);
    }
    crate::state::add(&mut work, more);
    let out = app::write(x, "request.approve", &json!({ "id": ids[request], "work": work }))?;
    app::write(x, "request.read", &json!({ "id": ids[request], "read": true }))?;
    ids.insert(key, out["work"].as_i64().ok_or_else(|| user("error.failed"))?);
    Ok(())
}

fn requests(m: &Maker) {
    m.then(m.at(31, 10), |m, x, ids| ask(m, x, ids, "horn", "forklift", "low", "areum").map(|_| ()));
    m.then(m.at(30, 10), |m, x, ids| {
        app::write(x, "request.decide", &json!({ "id": ids["horn"], "act": "reject", "reason": m.t("requests.horn.reason") }))?;
        app::write(x, "request.read", &json!({ "id": ids["horn"], "read": true })).map(|_| ())
    });
    m.then(m.at(9, 9), |m, x, ids| ask(m, x, ids, "clogged", "compressor", "medium", "doyun").map(|_| ()));
    m.then(m.at(9, 11), |m, x, ids| {
        let more = json!({ "assignees": [ids["person_taemin"]], "due": m.at(6, 12), "parts": lines(ids, &[("filter", 1)]) });
        // Kept under its own name: "clogged" is the request.
        approve(m, x, ids, "clogged", "clogged_work", more)
    });
    stand_still(m, "compressor", m.at(7, 5), broken(2, 2));
    m.then(m.at(7, 5) + 2 * HOUR + HOUR / 4, |m, x, ids| finish(m, x, ids, ids["clogged_work"], "clogged", "taemin", 40));
    m.then(m.at(6, 13), |m, x, ids| ask(m, x, ids, "leak", "press", "high", "doyun").map(|_| ()));
    m.then(m.at(6, 14), |m, x, ids| {
        let more = json!({ "assignees": [ids["person_team"]], "due": m.at(-3, 12), "parts": lines(ids, &[("packing", 2)]) });
        approve(m, x, ids, "leak", "leak_work", more)?;
        app::write(x, "asset.status", &json!({ "id": ids["press"], "state": "down", "planned": true, "reason": m.reasons.get(5), "since": x.now }))?;
        app::write(x, "work.set", &json!({ "ids": [ids["leak_work"]], "status": "hold" }))?;
        app::write(x, "comment.save", &json!({ "kind": "work", "of": ids["leak_work"], "text": m.t("comments.waiting") })).map(|_| ())
    });
    m.then(m.at(1, 11), |m, x, ids| ask(m, x, ids, "lamp", "", "low", "areum").map(|_| ()));
    m.then(m.x.now - 3 * HOUR, |m, x, ids| ask(m, x, ids, "noise", "conveyor2", "medium", "taemin").map(|_| ()));
    m.then(m.x.now - HOUR / 2, |m, x, ids| ask(m, x, ids, "sound", "conveyor2", "high", "doyun").map(|_| ()));
}

fn open_works(m: &Maker) {
    let make = |m: &Maker, x: &Cx, ids: &mut Ids, key: &'static str, asset: &str, more: Value| -> Out<i64> {
        let mut args = json!({
            "title": m.t(&format!("works.{key}.title")), "about": m.t(&format!("works.{key}.about")), "asset": ids[asset], "categories": [ids["category_machine"]],
        });
        crate::state::add(&mut args, more);
        let id = made(&app::write(x, "work.save", &args)?)?;
        ids.insert(key, id);
        Ok(id)
    };
    m.then(m.at(13, 9), move |m, x, ids| make(m, x, ids, "vibration", "pump", json!({ "kind": "other", "priority": "low", "assignees": [ids["person_doyun"]] })).map(|_| ()));
    m.then(m.at(12, 10), |m, x, ids| app::write(x, "work.cancel", &json!({ "id": ids["vibration"], "reason": m.t("works.vibration.reason") })).map(|_| ()));
    m.then(m.at(8, 9), move |m, x, ids| {
        let more = json!({ "kind": "reactive", "priority": "medium", "assignees": [ids["me"]], "due": m.at(2, 12), "parts": lines(ids, &[("pad", 1)]) });
        make(m, x, ids, "brake", "forklift", more).map(|_| ())
    });
    m.then(m.at(3, 9), move |m, x, ids| {
        let more = json!({ "kind": "preventive", "priority": "medium", "assignees": [ids["me"]], "start": m.at(-9, 0), "due": m.at(-10, 12), "parts": lines(ids, &[("belt", 3)]) });
        make(m, x, ids, "belt1_next", "conveyor1", more).map(|_| ())
    });
    m.then(m.at(1, 9), move |m, x, ids| {
        let more = json!({ "kind": "reactive", "priority": "high", "assignees": [ids["me"]], "due": m.at(-1, 12), "parts": lines(ids, &[("bearing", 2)]) });
        let id = make(m, x, ids, "align", "conveyor2", more)?;
        app::write(x, "work.set", &json!({ "ids": [id], "status": "doing" }))?;
        app::write(x, "work.part_state", &json!({ "work": id, "state": "reserved" }))?;
        app::write(x, "comment.save", &json!({ "kind": "work", "of": id, "text": m.t("comments.seen") })).map(|_| ())
    });
}

// ---------- taking away ----------
type Node = (&'static str, i64);

struct Plan {
    /// Samples that stay because the person's own records point at them.
    kept: HashSet<Node>,
    all: HashSet<Node>,
    delete: i64,
    keep: i64,
}

/// What each record points at: (from, to). `strong` ones also hold for a sample that stays.
fn edges(x: &Cx) -> Out<Vec<(Node, Node, bool)>> {
    const POINTERS: &[(&str, &str, &str, bool)] = &[
        ("requests", "SELECT id, asset_id FROM requests", "assets", true),
        ("requests", "SELECT id, location_id FROM requests", "names", true),
        ("requests", "SELECT id, person_id FROM requests", "names", true),
        ("requests", "SELECT id, reviewer_id FROM requests", "names", true),
        ("requests", "SELECT id, work_id FROM requests", "works", true),
        ("works", "SELECT id, asset_id FROM works", "assets", true),
        ("works", "SELECT id, location_id FROM works", "names", true),
        ("works", "SELECT id, vendor_id FROM works", "names", true),
        ("works", "SELECT id, by_id FROM works", "names", true),
        ("works", "SELECT id, done_by FROM works", "names", true),
        ("works", "SELECT id, alert_id FROM works", "alerts", true),
        ("works", "SELECT w.id, j.value FROM works w, json_each(w.assignees) j", "names", true),
        ("works", "SELECT w.id, j.value FROM works w, json_each(w.categories) j", "names", true),
        ("works", "SELECT work_id, part_id FROM work_parts", "parts", true),
        ("works", "SELECT work_id, person_id FROM work_times", "names", true),
        ("works", "SELECT work_id, person_id FROM work_costs", "names", true),
        ("assets", "SELECT id, location_id FROM assets", "names", true),
        ("assets", "SELECT id, vendor_id FROM assets", "names", true),
        ("assets", "SELECT id, parent_id FROM assets", "assets", true),
        ("assets", "SELECT a.id, j.value FROM assets a, json_each(a.types) j", "names", true),
        ("assets", "SELECT a.id, j.value FROM assets a, json_each(a.assignees) j", "names", true),
        ("assets", "SELECT asset_id, reason_id FROM asset_status", "names", true),
        ("assets", "SELECT asset_id, by_id FROM asset_status", "names", false),
        ("parts", "SELECT id, location_id FROM parts", "names", true),
        ("parts", "SELECT id, vendor_id FROM parts", "names", true),
        ("parts", "SELECT p.id, j.value FROM parts p, json_each(p.types) j", "names", true),
        ("parts", "SELECT p.id, j.value FROM parts p, json_each(p.assets) j", "assets", false),
        ("orders", "SELECT id, vendor_id FROM orders", "names", true),
        ("orders", "SELECT order_id, part_id FROM order_items", "parts", true),
        ("causes", "SELECT id, asset_id FROM causes", "assets", true),
        ("causes", "SELECT id, work_id FROM causes", "works", true),
        ("meters", "SELECT id, asset_id FROM meters", "assets", true),
        ("meters", "SELECT id, location_id FROM meters", "names", true),
        ("alerts", "SELECT id, asset_id FROM alerts", "assets", true),
        ("alerts", "SELECT alert_id, meter_id FROM alert_finds", "meters", true),
        ("alerts", "SELECT id, work_id FROM alerts", "works", false),
        ("names", "SELECT id, team_id FROM names", "names", true),
    ];
    let mut out = vec![];
    for (from, sql, to, strong) in POINTERS {
        for (a, b) in db::all(x.c, sql, [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?)))? {
            if let Some(b) = b {
                out.push(((*from, a), (*to, b), *strong));
            }
        }
    }
    for (kind, table) in [("request", "requests"), ("work", "works"), ("asset", "assets"), ("part", "parts"), ("order", "orders"), ("meter", "meters"), ("alert", "alerts")] {
        for (a, b) in db::all(x.c, "SELECT DISTINCT of_id, by_id FROM story WHERE kind = ?1 AND by_id IS NOT NULL", [kind], |r| Ok((r.get(0)?, r.get(1)?)))? {
            out.push(((table, a), ("names", b), false));
        }
    }
    Ok(out)
}

fn plan(x: &Cx) -> Out<Plan> {
    let mut all: HashSet<Node> = HashSet::new();
    for table in &TABLES[..COUNTED - 1] {
        all.extend(db::all(x.c, &format!("SELECT id FROM {table} WHERE sample = 1"), [], |r| r.get(0))?.into_iter().map(|id| (*table, id)));
    }
    let mut to: HashMap<Node, Vec<(Node, bool)>> = HashMap::new();
    let mut kept: HashSet<Node> = HashSet::new();
    let mut next: Vec<Node> = vec![];
    for (a, b, strong) in edges(x)? {
        if !all.contains(&b) {
            continue;
        }
        if all.contains(&a) {
            to.entry(a).or_default().push((b, strong));
        } else if kept.insert(b) {
            next.push(b);
        }
    }
    while let Some(node) = next.pop() {
        for (b, _) in to.get(&node).into_iter().flatten().filter(|(_, strong)| *strong) {
            if kept.insert(*b) {
                next.push(*b);
            }
        }
    }
    let rules = db::all(x.c, "SELECT meter_id FROM rules WHERE sample = 1", [], |r| r.get::<_, i64>(0))?;
    let rules_kept = rules.iter().filter(|m| kept.contains(&("meters", **m)) || !all.contains(&("meters", **m))).count();
    let keep = (kept.len() + rules_kept) as i64;
    Ok(Plan { delete: (all.len() + rules.len()) as i64 - keep, keep, kept, all })
}

pub fn count(x: &Cx, _: &Value) -> Rpc {
    let p = plan(x)?;
    Ok(json!({ "delete": p.delete, "keep": p.keep }))
}

pub fn clear(x: &Cx, _: &Value) -> Rpc {
    let p = plan(x)?;
    let gone = |table: &str| -> Vec<i64> { p.all.iter().filter(|n| n.0 == table && !p.kept.contains(*n)).map(|n| n.1).collect() };
    for id in gone("meters") {
        meters::remove(x, id)?;
    }
    for (kind, table) in [("alert", "alerts"), ("request", "requests"), ("work", "works"), ("order", "orders"), ("part", "parts"), ("asset", "assets")] {
        for id in gone(table) {
            take_away(x, kind, table, id)?;
        }
    }
    for table in ["causes", "names"] {
        for id in gone(table) {
            x.c.execute(&format!("DELETE FROM {table} WHERE id = ?1"), [id])?;
        }
    }
    let me = db::setting(x.c, "sample_me")?;
    if me.is_i64() {
        if prefs(x)?.me == me.as_i64() {
            app::write(x, "prefs.save", &json!({ "me": null }))?;
        }
        x.c.execute("DELETE FROM settings WHERE key = 'sample_me'", [])?;
    }
    for table in TABLES {
        x.c.execute(&format!("UPDATE {table} SET sample = 0 WHERE sample = 1"), [])?;
    }
    let_go(x)?;
    Ok(json!({ "delete": p.delete, "keep": p.keep }))
}

fn take_away(x: &Cx, kind: &str, table: &str, id: i64) -> Out<()> {
    let also: &[&str] = match kind {
        "alert" => &["DELETE FROM alert_finds WHERE alert_id = ?1"],
        "work" => &["DELETE FROM work_parts WHERE work_id = ?1", "DELETE FROM work_times WHERE work_id = ?1", "DELETE FROM work_costs WHERE work_id = ?1"],
        "order" => &[
            "DELETE FROM receipt_items WHERE receipt_id IN (SELECT id FROM receipts WHERE order_id = ?1)",
            "DELETE FROM receipts WHERE order_id = ?1",
            "DELETE FROM order_items WHERE order_id = ?1",
        ],
        "part" => &["DELETE FROM stock_log WHERE part_id = ?1"],
        "asset" => &["DELETE FROM asset_status WHERE asset_id = ?1"],
        _ => &[],
    };
    if kind == "work" {
        for cost in db::all(x.c, "SELECT id FROM work_costs WHERE work_id = ?1", [id], |r| r.get::<_, i64>(0))? {
            files::attach(x, "cost", cost, &json!([]))?;
        }
    }
    for sql in also {
        x.c.execute(sql, [id])?;
    }
    story::forget(x, kind, id)?;
    files::attach(x, kind, id, &json!([]))?;
    x.c.execute(&format!("DELETE FROM {table} WHERE id = ?1"), [id])?;
    Ok(())
}

/// Ids are given out again, so nothing may go on pointing at a record that is gone.
fn let_go(x: &Cx) -> Out<()> {
    for sql in [
        "UPDATE requests SET work_id = NULL WHERE work_id NOT IN (SELECT id FROM works)",
        "UPDATE requests SET rule_id = NULL WHERE rule_id NOT IN (SELECT id FROM rules)",
        "UPDATE works SET rule_id = NULL WHERE rule_id NOT IN (SELECT id FROM rules)",
        "UPDATE works SET alert_id = NULL WHERE alert_id NOT IN (SELECT id FROM alerts)",
        "UPDATE alerts SET status = 'needed', checked_from = NULL WHERE status IN ('open', 'checking') AND work_id NOT IN (SELECT id FROM works)",
        "UPDATE alerts SET work_id = NULL WHERE work_id NOT IN (SELECT id FROM works)",
        "UPDATE stock_log SET ref_id = NULL WHERE why IN ('work', 'back') AND ref_id NOT IN (SELECT id FROM works)",
        "UPDATE stock_log SET ref_id = NULL WHERE why = 'order' AND ref_id NOT IN (SELECT id FROM orders)",
        "UPDATE rule_log SET made_id = NULL WHERE made_kind = 'work' AND made_id NOT IN (SELECT id FROM works)",
        "UPDATE rule_log SET made_id = NULL WHERE made_kind = 'request' AND made_id NOT IN (SELECT id FROM requests)",
        "UPDATE story SET by_id = NULL WHERE by_id NOT IN (SELECT id FROM names)",
        "UPDATE asset_status SET by_id = NULL WHERE by_id NOT IN (SELECT id FROM names)",
    ] {
        x.c.execute(sql, [])?;
    }
    let there: HashSet<i64> = db::all(x.c, "SELECT id FROM assets", [], |r| r.get(0))?.into_iter().collect();
    for (id, list) in db::all(x.c, "SELECT id, assets FROM parts WHERE assets <> '[]'", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
        let had = kept_ids(&list);
        let left: Vec<i64> = had.iter().copied().filter(|a| there.contains(a)).collect();
        if left.len() < had.len() {
            x.c.execute("UPDATE parts SET assets = ?2 WHERE id = ?1", (id, keep_ids(&left)))?;
        }
    }
    Ok(())
}
