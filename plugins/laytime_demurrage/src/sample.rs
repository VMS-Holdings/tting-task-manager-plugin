//! Three made-up calculations. The dates move by whole weeks, so that the days of the week stay what they are.
use crate::doc::{self, list, port_mut};
use crate::num::{self, DAY, at_text, day_of, day_text};
use crate::store;
use plugin_kit::rpc::Out;
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{Env, now_ms};

type Records<'a> = &'a [(&'a str, &'a str, &'a str, i64, &'a str)];

struct Port<'a> {
    kind: &'a str,
    name: &'a str,
    tz: &'a str,
    cargo: &'a str,
    qty: &'a str,
    rate: &'a str,
    dem: &'a str,
    term: &'a str,
    /// Arrived, notice of readiness, and its acceptance.
    before: [&'a str; 3],
    start: &'a str,
    end: &'a str,
    records: Records<'a>,
}

fn put(d: &mut Value, id: &str, p: &Port, t: &dyn Fn(&str) -> String, move_by: i64) {
    let at = |s: &str| num::at(s).map(|x| at_text(x + move_by));
    if doc::port(d, id).is_none() {
        d["ports"].as_array_mut().expect("a new calculation has ports").push(doc::new_port(id, p.kind, ""));
    }
    let records: Vec<Value> = p.records.iter().enumerate().map(|(n, r)| json!({ "id": format!("r{}{n}", &id[1..]), "kind": r.0, "from": at(r.1), "to": at(r.2), "pct": r.3, "why": t(r.4), "quote": "", "src": "hand" })).collect();
    let fields = json!({
        "kind": p.kind, "name": t(p.name), "tz": p.tz, "cargo": t(p.cargo), "qty": p.qty, "rate": p.rate, "dem": p.dem, "des": num::dec(p.dem).map(|n| num::dec_text(n / 2)),
        "term": doc::term(p.term), "arrived": at(p.before[0]), "nor": at(p.before[1]), "nor_ok": at(p.before[2]), "start": at(p.start), "end": at(p.end), "records": records,
    });
    if let Some(port) = port_mut(d, id) {
        *port = crate::view::with(port.take(), fields);
        port["est"]["rate"] = json!(p.rate);
    }
}

fn start_follows(d: &mut Value) {
    for id in list(d, "ports").iter().map(|p| doc::text(p, "id").to_string()).collect::<Vec<_>>() {
        if let Some(p) = port_mut(d, &id) {
            p["start"] = Value::Null;
        }
    }
}

/// The calculations as they would be put in on `today`.
pub fn docs(env: &Env, today: i64) -> [Value; 3] {
    let t = |key: &str| {
        let key = format!("sample.{key}");
        // A text that is not there yet stays empty.
        Some(env.texts.t(&env.lang, &key, &[])).filter(|v| *v != key).unwrap_or_default()
    };
    // The last of them ended on 2026-12-10, and must have ended before today.
    let weeks = (today - 1 - day_of("2026-12-10").unwrap_or(today)).div_euclid(7) * 7 * DAY;
    let new = |vessel: &str, voyage: &str, party: &str| {
        let d = doc::new_calc("USD", "");
        crate::view::with(d, json!({ "vessel": t(vessel), "voyage": voyage, "party": t(party) }))
    };
    let mut one = new("vessel1", "2611", "party1");
    let load = Port {
        kind: "load", name: "port1", tz: "+09:00", cargo: "cargo1", qty: "48000", rate: "10000", dem: "14000", term: "shinc",
        before: ["2026-11-03 05:30", "2026-11-03 09:00", "2026-11-03 10:00"], start: "2026-11-03 21:00", end: "2026-11-10 16:30",
        records: &[("stop", "2026-11-05 13:00", "2026-11-05 19:30", 0, "rain"), ("stop", "2026-11-07 02:00", "2026-11-07 10:00", 0, "rain"), ("delay", "2026-11-08 08:00", "2026-11-08 20:00", 75, "crane")],
    };
    let dis = Port {
        kind: "dis", name: "port2", rate: "16000", term: "sun", before: ["2026-11-23 22:00", "2026-11-24 02:00", "2026-11-24 02:30"], start: "2026-11-24 14:00", end: "2026-11-29 09:00",
        records: &[("stop", "2026-11-26 09:00", "2026-11-26 15:00", 0, "rain")], ..load
    };
    put(&mut one, "p1", &load, &t, weeks);
    put(&mut one, "p2", &dis, &t, weeks);
    one["pools"] = json!([{ "id": "g9", "name": env.texts.t(&env.lang, "pool.reversible", &[]), "way": "reversible", "dem": "14000", "des": "7000", "half": true }]);
    one["ports"].as_array_mut().into_iter().flatten().for_each(|p| p["pool"] = json!("g9"));

    let mut two = new("vessel2", "88", "party1");
    let short = Port {
        name: "port3", cargo: "cargo2", qty: "30000", rate: "8000", dem: "9000", term: "sat12", before: ["2026-12-07 02:00", "2026-12-07 06:00", "2026-12-07 06:30"], start: "2026-12-07 18:00", end: "2026-12-10 20:00",
        records: &[("stop", "2026-12-08 04:00", "2026-12-08 09:00", 0, "rain")], ..load
    };
    put(&mut two, "p1", &short, &t, weeks);

    let mut three = new("vessel3", "0127", "party2");
    let start = (today - 3) * DAY + 20 * 60;
    let hour = |h: i64| at_text(start + h * 60);
    let (arrived, nor, ok, begin, rain, dry) = (hour(-15), hour(-12), hour(-11), hour(0), hour(31), hour(39));
    let records = [("stop", rain.as_str(), dry.as_str(), 0, "rain")];
    let open = Port { name: "port4", cargo: "cargo3", qty: "42000", rate: "9000", dem: "12000", term: "sun", before: [&arrived, &nor, &ok], start: &begin, end: "", records: &records, ..load };
    put(&mut three, "p1", &open, &t, 0);
    let (first, last) = (start.div_euclid(DAY), start.div_euclid(DAY) + 30);
    let new_year = (first..=last).find(|d| day_text(*d).ends_with("-01-01"));
    if let (Some(day), Some(p)) = (new_year, port_mut(&mut three, "p1")) {
        p["holidays"] = json!([{ "date": day_text(day), "name": t("new_year"), "on": true, "from": "hand", "part": false }]);
    }
    let mut all = [one, two, three];
    for (d, signed) in all.iter_mut().zip(["2026-10-20", "2026-11-20"]) {
        d["cp_date"] = json!(day_text(day_of(signed).unwrap_or(today) + weeks / DAY));
    }
    // 12 hours after the notice is what the term gives.
    all.iter_mut().for_each(start_follows);
    all
}

/// Adds them, or leaves the ones that are there.
pub fn load(c: &Connection, env: &Env) -> Out<(bool, Vec<i64>)> {
    let there = store::samples(c)?;
    if !there.is_empty() {
        return Ok((false, there));
    }
    let made = docs(env, num::today()).iter().map(|d| store::insert(c, d, true)).collect::<Out<Vec<_>>>()?;
    // The list shows the newest first: the first sample stands on top.
    for (n, id) in made.iter().enumerate() {
        c.execute("UPDATE calcs SET updated_at = ?2 WHERE id = ?1", (id, now_ms() - n as i64))?;
    }
    Ok((true, made))
}
