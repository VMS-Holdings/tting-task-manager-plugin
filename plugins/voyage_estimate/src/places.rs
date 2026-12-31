//! Ports: those that come with the plugin and the person's own, and the distances the person wrote.
use crate::ctx::Ctx;
use crate::diff;
use crate::sea::{self, Rules, Spot, sea};
use crate::shape::{self, Reading, Shape};
use crate::val::{n, rows, text};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Value, json};
use std::collections::HashSet;

const PORT: &Shape = &Shape::Is(&[
    ("name", &Shape::Text(80)),
    ("country", &Shape::Text(60)),
    ("lat", &Shape::Num(-90.0, 90.0)),
    ("lon", &Shape::Num(-180.0, 180.0)),
    ("tz", &Shape::Text(60)),
    ("zone", &Shape::Flag),
]);
const DISTANCE: &Shape = &Shape::Is(&[
    ("a", &Shape::Text(80)),
    ("b", &Shape::Text(80)),
    ("canals", &Shape::Text(40)),
    ("miles", &Shape::Num(0.0, 1e5)),
    ("zone_miles", &Shape::Zero(0.0, 1e5)),
]);

pub struct Place {
    pub id: Option<i64>,
    pub name: String,
    pub country: String,
    pub tz: String,
    pub spot: Option<Spot>,
    pub zone: bool,
    pub hidden: bool,
}

impl Place {
    /// Whether the port lies in one of the zones that count.
    pub fn zone_in(&self, zones: u8) -> bool {
        self.zone || self.spot.as_ref().is_some_and(|s| sea().zones_at(s.at) & zones != 0)
    }

    pub fn json(&self) -> Value {
        json!({ "id": self.id, "name": self.name, "country": self.country, "lat": self.spot.as_ref().map(|s| s.at.0), "lon": self.spot.as_ref().map(|s| s.at.1), "tz": self.tz,
            "zone": self.zone_in(u8::MAX), "mine": self.id.is_some(), "hidden": self.hidden })
    }
}

/// The person's own ports come first: one with the same name takes the place of ours.
pub struct Places(pub Vec<Place>);

impl Places {
    pub fn load(c: &Connection) -> Out<Self> {
        let mut all = db::all(c, "SELECT id, name, country, lat, lon, tz, zone FROM ports WHERE deleted_at IS NULL ORDER BY name COLLATE NOCASE, id", [], |r| {
            let at = r.get::<_, Option<f64>>(3)?.zip(r.get::<_, Option<f64>>(4)?);
            Ok(Place { id: Some(r.get(0)?), name: r.get(1)?, country: r.get(2)?, tz: r.get(5)?, spot: at.map(|at| sea().place(at, false)), zone: r.get(6)?, hidden: false })
        })?;
        let hidden: HashSet<String> = db::all(c, "SELECT name FROM hidden_ports", [], |r| r.get(0))?.into_iter().collect();
        let own: HashSet<String> = all.iter().map(|p| p.name.to_lowercase()).collect();
        for p in sea().ports.iter().filter(|p| !own.contains(&p.name.to_lowercase())) {
            all.push(Place { id: None, name: p.name.clone(), country: p.country.clone(), tz: p.tz.clone(), spot: Some(p.spot.clone()), zone: false, hidden: hidden.contains(&p.name) });
        }
        Ok(Places(all))
    }

    pub fn find(&self, name: &str) -> Option<&Place> {
        let name = name.trim().to_lowercase();
        self.0.iter().find(|p| !name.is_empty() && p.name.to_lowercase() == name)
    }

    pub fn names(&self) -> Vec<String> {
        self.0.iter().map(|p| p.name.clone()).collect()
    }
}

pub fn list(x: &Ctx, a: &Value) -> Rpc {
    let q = s(a, "q").to_lowercase();
    let most = a["limit"].as_u64().unwrap_or(60).clamp(1, 500) as usize;
    let all = Places::load(x.c)?;
    let fits = |p: &&Place| {
        (a["mine"] != true || p.id.is_some()) && (a["hidden"] == true || !p.hidden) && q.split_whitespace().all(|w| p.name.to_lowercase().contains(w) || p.country.to_lowercase() == w)
    };
    let mut found: Vec<&Place> = all.0.iter().filter(fits).collect();
    if !q.is_empty() {
        found.sort_by_key(|p| !p.name.to_lowercase().starts_with(&q));
    }
    Ok(json!({ "rows": found.iter().take(most).map(|p| p.json()).collect::<Vec<_>>(), "more": found.len() > most }))
}

fn port_row(x: &Ctx, id: i64) -> Out<Value> {
    db::one(x.c, "SELECT name, country, lat, lon, tz, zone FROM ports WHERE id = ?1 AND deleted_at IS NULL", [id], |r| {
        Ok(json!({ "name": r.get::<_, String>(0)?, "country": r.get::<_, String>(1)?, "lat": r.get::<_, Option<f64>>(2)?, "lon": r.get::<_, Option<f64>>(3)?, "tz": r.get::<_, String>(4)?, "zone": r.get::<_, bool>(5)? }))
    })?
    .ok_or_else(|| user("error.gone"))
}

/// Only the names a shape knows, the missing ones as `under` has them.
pub fn over(shape: &'static Shape, under: &Value, given: &Value) -> Out<Value> {
    let mut v = under.clone();
    for (k, x) in given.as_object().into_iter().flatten().filter(|(k, _)| shape::at(shape, k).is_some()) {
        v[k] = x.clone();
    }
    shape::clean(shape, &v, &mut Reading { tz: "", notes: vec![] })
}

pub fn save(x: &Ctx, a: &Value) -> Rpc {
    let id = a["id"].as_i64();
    let now = id.map(|id| port_row(x, id)).transpose()?.unwrap_or_else(|| shape::blank(PORT));
    let mut v = over(PORT, &now, &a["values"])?;
    if a["old"].is_object() {
        match diff::merge(PORT, &now, &over(PORT, &now, &a["old"])?, &v) {
            Ok(merged) => v = merged,
            Err(clash) => return Ok(json!({ "conflicts": clash })),
        }
    }
    if text(&v["name"]).is_empty() {
        return Err(user("bad.name"));
    }
    if v["lat"].is_null() != v["lon"].is_null() || !(text(&v["tz"]).is_empty() || crate::clock::known(text(&v["tz"]))) {
        return Err(user("bad.range"));
    }
    let set = params![id, text(&v["name"]), text(&v["country"]), v["lat"].as_f64(), v["lon"].as_f64(), text(&v["tz"]), v["zone"] == true];
    if id.is_some() {
        x.c.execute("UPDATE ports SET name = ?2, country = ?3, lat = ?4, lon = ?5, tz = ?6, zone = ?7 WHERE id = ?1", set)?;
    } else {
        x.c.execute("INSERT INTO ports (id, name, country, lat, lon, tz, zone) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)", set)?;
    }
    db::bump(x.c)?;
    Ok(json!({ "id": id.unwrap_or_else(|| x.c.last_insert_rowid()) }))
}

pub fn hide(x: &Ctx, a: &Value) -> Rpc {
    let name = s(a, "name");
    let ours = sea().ports.iter().find(|p| p.name.eq_ignore_ascii_case(&name)).ok_or_else(|| user("error.gone"))?;
    let sql = if a["hidden"] == false { "DELETE FROM hidden_ports WHERE name = ?1" } else { "INSERT OR IGNORE INTO hidden_ports (name) VALUES (?1)" };
    x.c.execute(sql, [&ours.name])?;
    db::bump(x.c)?;
    Ok(json!({}))
}

// ---------- distances ----------

pub fn canals_text(canals: &Value) -> String {
    sea::CANALS.into_iter().filter(|c| canals[*c] == true).collect::<Vec<_>>().join(",")
}

pub fn distances(x: &Ctx, a: &Value) -> Rpc {
    let q = s(a, "q").to_lowercase();
    let all = db::all(x.c, "SELECT id, a, b, canals, miles, zone_miles, at FROM distances WHERE deleted_at IS NULL ORDER BY at DESC, id DESC", [], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "a": r.get::<_, String>(1)?, "b": r.get::<_, String>(2)?, "canals": r.get::<_, String>(3)?, "miles": r.get::<_, f64>(4)?, "zone_miles": r.get::<_, f64>(5)?, "at": r.get::<_, i64>(6)? }))
    })?;
    let fits = |r: &Value| q.split_whitespace().all(|w| format!("{} {}", text(&r["a"]), text(&r["b"])).to_lowercase().contains(w));
    Ok(json!({ "rows": all.into_iter().filter(fits).collect::<Vec<_>>() }))
}

pub fn save_distance(x: &Ctx, a: &Value) -> Rpc {
    let id = a["id"].as_i64();
    let now = match id {
        Some(id) => rows(&distances(x, &json!({}))?["rows"]).iter().find(|r| r["id"] == id).cloned().ok_or_else(|| user("error.gone"))?,
        None => json!({ "a": "", "b": "", "canals": "suez,panama", "miles": null, "zone_miles": 0 }),
    };
    let now: Value = ["a", "b", "canals", "miles", "zone_miles"].iter().map(|k| (k.to_string(), now[*k].clone())).collect();
    let v = over(DISTANCE, &now, &a["values"])?;
    let (p, q) = (text(&v["a"]), text(&v["b"]));
    if p.is_empty() || q.is_empty() {
        return Err(user("bad.name"));
    }
    if n(&v["miles"]) <= 0.0 {
        return Err(user("bad.number"));
    }
    if n(&v["zone_miles"]) > n(&v["miles"]) {
        return Err(user("bad.zone_miles"));
    }
    let given: Vec<&str> = text(&v["canals"]).split(',').map(str::trim).collect();
    let canals = sea::CANALS.into_iter().filter(|c| given.contains(c)).collect::<Vec<_>>().join(",");
    if let Some(id) = id {
        x.c.execute("DELETE FROM distances WHERE id = ?1", [id])?;
    }
    let id = remember(x, id, p, q, &canals, n(&v["miles"]), n(&v["zone_miles"]))?;
    db::bump(x.c)?;
    Ok(json!({ "id": id }))
}

/// Keeps one distance for two ports and a setting of the canals, the newest.
pub fn remember(x: &Ctx, id: Option<i64>, p: &str, q: &str, canals: &str, miles: f64, zone_miles: f64) -> Out<i64> {
    let (a, b) = if p.to_lowercase() <= q.to_lowercase() { (p, q) } else { (q, p) };
    x.c.execute("DELETE FROM distances WHERE a = ?1 COLLATE NOCASE AND b = ?2 COLLATE NOCASE AND canals = ?3 AND deleted_at IS NULL", params![a, b, canals])?;
    x.c.execute("INSERT INTO distances (id, a, b, canals, miles, zone_miles, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)", params![id, a, b, canals, miles, zone_miles, x.now])?;
    Ok(x.c.last_insert_rowid())
}

pub fn past(x: &Ctx, p: &str, q: &str, canals: &str) -> Out<Option<(f64, f64)>> {
    let sql = "SELECT miles, zone_miles FROM distances WHERE deleted_at IS NULL AND canals = ?3 AND ((a = ?1 COLLATE NOCASE AND b = ?2 COLLATE NOCASE) OR (a = ?2 COLLATE NOCASE AND b = ?1 COLLATE NOCASE)) ORDER BY at DESC, id DESC LIMIT 1";
    Ok(db::one(x.c, sql, params![p, q, canals], |r| Ok((r.get(0)?, r.get(1)?)))?)
}

/// What is remembered of two ports and what the ways give, for the assistant.
pub fn between(x: &Ctx, a: &Value) -> Rpc {
    let all = Places::load(x.c)?;
    let (from, to) = (s(a, "from"), s(a, "to"));
    let on = |c: &str| a["canals"].as_array().map_or(c != "kiel", |l| l.iter().any(|v| v == c));
    let canals = json!({ "suez": on("suez"), "panama": on("panama"), "kiel": on("kiel") });
    let zones: Value = sea::ZONES.iter().map(|(z, _)| (z.to_string(), json!(true))).collect();
    let rules = Rules::of(&zones, &canals);
    let past = past(x, &from, &to, &canals_text(&canals))?.map(|(m, z)| json!({ "miles": m, "zone_miles": z }));
    let spots = [&from, &to].iter().filter_map(|p| all.find(p)?.spot.clone()).collect::<Vec<_>>();
    let ways: Value = [("plain", 1.0), ("less", 1.5), ("least", 10.0)]
        .iter()
        .filter_map(|(key, k)| {
            let w = (spots.len() == 2).then(|| sea().way(&spots, &rules, sea::Weigh(1.0, *k))).flatten()?;
            Some((key.to_string(), json!({ "miles": w.miles, "zone_miles": w.zone_miles, "canals": w.canals })))
        })
        .collect();
    let unknown: Vec<&String> = [&from, &to].into_iter().filter(|p| all.find(p).is_none()).collect();
    Ok(json!({ "from": from, "to": to, "remembered": past, "estimates": ways, "unknown_ports": unknown }))
}
