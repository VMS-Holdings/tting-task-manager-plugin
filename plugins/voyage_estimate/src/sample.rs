//! The made-up estimate and voyages to look around with. Rows keep fixed ids: cargo `c1`, route `l1` to `l3`, speed sets `s1` and `s2`.
use crate::clock;
use crate::ctx::{By, Ctx};
use crate::shape;
use crate::store::{self, parse};
use crate::val::{DAY, n, text};
use crate::{estimates, voyage};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc};
use plugin_kit::rusqlite::params;
use plugin_kit::serde_json::{Value, json};

const HOME: &str = "Asia/Singapore";

fn over(mut under: Value, more: Value) -> Value {
    more.as_object().into_iter().flatten().for_each(|(k, v)| under[k] = v.clone());
    under
}

fn row(list: &str, more: Value) -> Value {
    over(shape::blank_row(list).map(|r| r.1).unwrap_or_default(), more)
}

/// Eight in the morning at the first port, `days` from today.
fn morning(x: &Ctx, days: i64) -> i64 {
    let today = clock::day_start(&clock::day(x.now)).unwrap_or(x.now);
    // 08:00 there is midnight in UTC.
    today + days * DAY as i64
}

fn set(id: &str, name: String, speed: [f64; 2], burn: [f64; 2]) -> Value {
    let main = |fuel: &str| json!({ "fuel": fuel, "ballast": burn[0], "laden": burn[1], "idle": 3, "work": 5 });
    let aux = |fuel: &str| json!({ "fuel": fuel, "sea": 0.1, "idle": 0.1, "work": 0.1 });
    json!({ "id": id, "name": name, "ballast": speed[0], "laden": speed[1], "main": main("VLSFO"), "main_zone": main(""), "aux": aux("MGO"), "aux_zone": aux("") })
}

fn ship(x: &Ctx, name: &str, more: Value) -> Value {
    let sets = [set("s1", x.t("sample.full", &[]), [13.0, 12.5], [24.0, 27.0]), set("s2", x.t("sample.eco", &[]), [11.5, 11.0], [16.5, 18.5])];
    let v = json!({ "name": x.t(name, &[]), "dwt": 58000, "draft": 12.8, "tpc": 56, "built": 2014, "type": x.t("sample.type", &[]), "grain": 71000, "bale": 68000, "gt": 32500, "sets": sets });
    over(over(shape::blank_vessel(""), v), more)
}

fn money(v: f64) -> Value {
    json!({ "v": v, "cur": null })
}

/// The sheet all the others start from.
fn sheet(x: &Ctx, kind: &str, vessel: &Value, start: i64) -> Value {
    let leg = |id: &str, kind: &str, port: &str, tz: &str, more: Value| over(row("legs", json!({ "id": id, "type": kind, "port": port, "tz": tz })), more);
    let charge = |v: f64| over(row("legs", json!({}))["charge"].clone(), json!({ "one": money(v) }));
    let mut b = over(shape::blank_body(kind, "USD", ""), json!({ "start": start, "vessel": vessel, "hire": 12000, "hire_comm": 3.75, "prices": { "VLSFO": 560, "MGO": 740 }, "hold": money(5000.0) }));
    b["comms"] = json!({ "by": "month", "amount": money(1500.0) });
    b["loadable"] = json!({ "sf": 1.25, "sf_unit": "m3", "space": "bale", "fuel": 900, "water": 300, "constants": 250, "other": 0, "limits": [] });
    b["legs"] = json!([leg("l1", "start", "Singapore", HOME, json!({}))]);
    if kind == "tc" {
        b["tc"] = over(shape::blank_tc(), json!({ "before": 2.4, "days": 30, "account": x.t("sample.account", &[]), "address": 5, "hold": money(4500.0), "comms": money(1500.0), "delivery": "Taboneo", "redelivery": "Gwangyang" }));
        b["tc"]["steps"][0]["rate"] = json!(14500);
        return b;
    }
    (b["margin_sea"], b["margin_port"]) = (json!(1), json!(0.5));
    b["loadable"]["limits"] = json!([{ "id": "x1", "leg": "l2", "draft": 12.2, "unit": "m" }]);
    let far = |miles: f64, rate: f64, idle: f64, cost: f64| json!({ "miles": miles, "zone_miles": 0, "by": "hand", "weather": 5, "rate": rate, "idle": idle, "charge": charge(cost) });
    b["legs"] = json!([
        b["legs"][0],
        leg("l2", "load", "Taboneo", "Asia/Makassar", far(880.0, 10000.0, 1.0, 45000.0)),
        leg("l3", "discharge", "Gwangyang", "Asia/Seoul", far(2520.0, 20000.0, 0.5, 85000.0)),
    ]);
    let mut c = row("cargo", json!({ "id": "c1", "account": x.t("sample.account", &[]), "name": x.t("sample.cargo", &[]), "load": "Taboneo", "discharge": "Gwangyang", "qty": 55000, "terms_text": "FIO",
        "rate": 14.5, "address": 3.75, "broker": 1.25, "leg_load": "l2", "leg_discharge": "l3" }));
    if kind == "relet" {
        c["out"] = over(shape::blank_terms(), json!({ "account": x.t("sample.account_b", &[]), "rate": 13.9, "address": 3.75 }));
    }
    b["cargo"] = json!([c]);
    b
}

fn vessel(x: &Ctx, name: &str, more: Value) -> Out<Value> {
    let v = ship(x, name, more);
    let there = db::one(x.c, "SELECT id FROM vessels WHERE sample > 0 AND deleted_at IS NULL AND name = ?1", [text(&v["name"])], |r| r.get::<_, i64>(0))?;
    let id = match there {
        Some(id) => id,
        None => {
            x.c.execute("INSERT INTO vessels (name, body, sample, updated_at) VALUES (?1, ?2, 1, ?3)", params![text(&v["name"]), v.to_string(), x.now])?;
            x.c.last_insert_rowid()
        }
    };
    Ok(crate::vessels::get(x, id)?.unwrap_or(v))
}

/// Everything that is missing of the sample. What is there already stays as the person left it.
pub fn load(x: &Ctx) -> Rpc {
    // Nobody is told of a made-up result, whoever loads it.
    let x = &Ctx { by: By::Screen, ..*x };
    let there = db::one(x.c, "SELECT id FROM estimates WHERE sample > 0 AND deleted_at IS NULL ORDER BY id LIMIT 1", [], |r| r.get::<_, i64>(0))?;
    let (a, b) = (vessel(x, "sample.vessel_a", json!({}))?, vessel(x, "sample.vessel_b", json!({ "dwt": 57200, "built": 2011 }))?);
    let estimate = match there {
        Some(id) => id,
        None => estimate(x, &a)?,
    };
    let option = db::one(x.c, "SELECT main_id FROM estimates WHERE id = ?1", [estimate], |r| r.get::<_, Option<i64>>(0))?.flatten();
    let under = |no: &str| Ok::<_, plugin_kit::rpc::Fault>(db::one(x.c, "SELECT id FROM voyages WHERE sample > 0 AND no = ?1", [no], |r| r.get::<_, i64>(0))?);
    if under("2512")?.is_none() {
        finished(x, &b)?;
    }
    let open = match under("2601")? {
        Some(id) => id,
        None => running(x, &a, option)?,
    };
    db::bump(x.c)?;
    Ok(json!({ "estimate_id": estimate, "option_id": option, "voyage_id": open }))
}

fn estimate(x: &Ctx, vessel: &Value) -> Out<i64> {
    let start = morning(x, 7);
    let name = |n: usize| x.t("sample.option", &[("n", n.to_string())]);
    let first = sheet(x, "voyage", vessel, start);
    let (id, _) = estimates::make(x, &x.t("sample.estimate", &[]), "voyage", &name(1), &first, 1)?;
    estimates::insert(x, id, &name(2), "voyage", &over(first, json!({ "set": "s2" })))?;
    for kind in ["relet", "tc"] {
        estimates::insert(x, id, &x.t(&format!("kind.{kind}"), &[]), kind, &sheet(x, kind, vessel, start))?;
    }
    Ok(id)
}

/// Writes a voyage as it is after its records.
fn put(x: &Ctx, no: &str, option: Option<i64>, state: &str, first: &Value, body: Value, stops: &[Value]) -> Out<i64> {
    x.c.execute(
        "INSERT INTO voyages (no, option_id, kind, first, body, state, created_at, updated_at) VALUES (?1, ?2, 'voyage', ?3, ?4, ?5, ?6, ?6)",
        params![no, option, first.to_string(), body.to_string(), state, n(&first["start"]) as i64],
    )?;
    let id = x.c.last_insert_rowid();
    for o in stops {
        x.c.execute("INSERT INTO offhires (voyage_id, body) VALUES (?1, ?2)", params![id, o.to_string()])?;
    }
    let key = format!("voyage:{id}");
    voyage::save(x, &mut store::open(x, &key)?)?;
    x.c.execute("UPDATE voyages SET sample = 1 WHERE id = ?1", [id])?;
    Ok(id)
}

/// Loaded and on her way: longer in the first port than planned, and half a day off hire.
fn running(x: &Ctx, vessel: &Value, option: Option<i64>) -> Out<i64> {
    let first = sheet(x, "voyage", vessel, morning(x, -12));
    let k = voyage::before(&first, "voyage");
    let mut b = first.clone();
    let none = json!({ "amount": null, "state": "none" });
    let rec = |more: Value| over(over(shape::blank_record(), json!({ "charge": none, "dem": none, "des": none })), more);
    let (arrived, planned) = (k.legs[1].arrive.unwrap_or(x.now), k.legs[1].sail.unwrap_or(x.now));
    let sailed = planned + (1.2 * DAY) as i64;
    b["legs"][0]["record"] = rec(json!({ "sailed": first["start"], "rob_out": { "VLSFO": 600 } }));
    b["legs"][1]["record"] = rec(json!({ "arrived": arrived, "sailed": sailed, "rob_in": { "VLSFO": 528 }, "took": { "VLSFO": { "qty": 400, "price": 560 } }, "rob_out": { "VLSFO": 885 },
        "miles": 880, "zone_miles": 0, "charge": { "amount": money(52300.0), "state": "done" } }));
    let from = arrived + DAY as i64;
    let stop = over(shape::blank(shape::OFFHIRE), json!({ "where": "port", "leg": "l2", "reason": x.t("sample.offhire", &[]), "from": from, "to": from + (0.5 * DAY) as i64, "pct": 100 }));
    let id = put(x, "2601", option, "open", &first, b, &[stop])?;
    let stone = voyage::mark(x, id, &x.t("sample.milestone", &[]))?;
    x.c.execute("UPDATE milestones SET taken_at = ?2 WHERE id = ?1", params![stone, sailed])?;
    x.c.execute("UPDATE voyages SET sample = 1 WHERE id = ?1", [id])?;
    Ok(id)
}

fn finished(x: &Ctx, vessel: &Value) -> Out<i64> {
    let mut first = sheet(x, "voyage", vessel, morning(x, -45));
    (first["cargo"][0]["rate"], first["hire"]) = (json!(13.8), json!(11500));
    let mut b = first.clone();
    voyage::as_planned(&mut b, &voyage::before(&first, "voyage"), &[("VLSFO", 900.0), ("MGO", 40.0)]);
    b["legs"][2]["record"]["charge"]["amount"] = money(91000.0);
    put(x, "2512", None, "done", &first, b, &[])
}

/// How many made-up things there are, and how many of them the person changed.
pub fn count(x: &Ctx) -> Out<Value> {
    let sql = "SELECT count(*), coalesce(sum(sample = 2), 0) FROM (SELECT sample FROM estimates WHERE sample > 0 AND deleted_at IS NULL UNION ALL SELECT sample FROM voyages WHERE sample > 0 UNION ALL SELECT sample FROM vessels WHERE sample > 0 AND deleted_at IS NULL)";
    Ok(db::one(x.c, sql, [], |r| Ok(json!({ "n": r.get::<_, i64>(0)?, "changed": r.get::<_, i64>(1)? })))?.unwrap_or_default())
}

/// Takes the sample away for good. With things the person changed in it, only when `force` is set.
pub fn clear(x: &Ctx, force: bool) -> Rpc {
    let found = count(x)?;
    if n(&found["changed"]) > 0.0 && !force {
        return Ok(json!({ "changed": found["changed"] }));
    }
    let ids = |sql: &str| db::all(x.c, sql, [], |r| r.get::<_, i64>(0));
    for id in ids("SELECT id FROM voyages WHERE sample > 0")? {
        voyage::erase(x, id)?;
    }
    for id in ids("SELECT id FROM estimates WHERE sample > 0")? {
        estimates::erase(x, id)?;
    }
    x.c.execute("DELETE FROM vessels WHERE sample > 0", [])?;
    db::bump(x.c)?;
    Ok(json!({ "n": found["n"] }))
}

/// What a port took on earlier calls, never from the sample: recorded amounts first, then the newest estimates.
pub fn past_charges(x: &Ctx, port: &str, but: &str) -> Rpc {
    let mut out: Vec<Value> = vec![];
    if port.trim().is_empty() {
        return Ok(json!({ "rows": out }));
    }
    let read = |r: &plugin_kit::rusqlite::Row| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, parse(r.get(2)?), r.get::<_, i64>(3)?));
    let voyages = db::all(x.c, "SELECT 'voyage:' || id, no, body, updated_at FROM voyages WHERE sample = 0 ORDER BY updated_at DESC", [], read)?;
    let options = db::all(x.c, "SELECT 'option:' || o.id, e.name, o.body, o.updated_at FROM options o JOIN estimates e ON e.id = o.estimate_id WHERE e.sample = 0 AND o.deleted_at IS NULL AND e.deleted_at IS NULL ORDER BY o.updated_at DESC", [], read)?;
    for (key, name, b, at) in voyages.into_iter().chain(options).filter(|(key, ..)| key != but) {
        let voyage = key.starts_with("voyage");
        for l in crate::val::rows(&b["legs"]).iter().filter(|l| text(&l["port"]).eq_ignore_ascii_case(port.trim())) {
            let rec = &l["record"];
            let done = voyage && rec["charge"]["state"] == "done";
            let amount = if done { crate::calc::main_amount(&b, &rec["charge"]["amount"]) } else { crate::calc::charge(&b, l) };
            let from = if voyage { format!("{} {name}", text(&b["vessel"]["name"])).trim().to_string() } else { name.clone() };
            let twin = out.iter().any(|r| r["from"] == from.as_str() && r["amount"] == json!(amount) && r["currency"] == b["currency"]);
            if amount <= 0.0 || twin || (voyage && !done) {
                continue;
            }
            let when = rec["sailed"].as_i64().or(rec["arrived"].as_i64()).unwrap_or(at);
            out.push(json!({ "amount": amount, "currency": b["currency"], "at": when, "vessel": b["vessel"]["name"], "dwt": b["vessel"]["dwt"], "done": done, "from": from }));
        }
    }
    out.truncate(20);
    Ok(json!({ "rows": out }))
}
