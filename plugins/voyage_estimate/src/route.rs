//! Distances of a sheet: filling them in, the row of a canal, and what the map shows.
use crate::ctx::Ctx;
use crate::edit::Sheet;
use crate::places::{self, Places};
use crate::sea::{Rules, Way, Weigh, ZONES, sea};
use crate::store::{Doc, rules};
use crate::val::{at, find_mut, n, rows, same, spot, text};
use crate::{calc, fuel};
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::serde_json::{Value, json};

pub const ROUTES: [&str; 4] = ["plain", "less", "least", "cheap"];
/// An estimate of a leg shorter than this is often far off.
pub const SHORT: f64 = 500.0;

/// What the fuel of a mile costs on the way to a row, outside and inside a zone.
fn mile_cost(b: &Value, i: usize) -> (f64, f64) {
    let legs = rows(&b["legs"]);
    let pace = fuel::pace(b, &legs[i], calc::laden(legs)[i]);
    let cost = |u: &fuel::Used| u.iter().map(|(f, q)| q * n(&b["prices"][f])).sum::<f64>();
    pace.a_mile().map_or((0.0, 0.0), |(out, inside)| (cost(&out), cost(&inside)))
}

fn weigh(b: &Value, i: usize, route: &str) -> Weigh {
    match route {
        "less" => Weigh(1.0, 1.5),
        "least" => Weigh(1.0, 10.0),
        "cheap" => match mile_cost(b, i) {
            (out, inside) if out > 0.0 && inside > 0.0 => Weigh(out, inside),
            _ => Weigh(1.0, 1.0),
        },
        _ => Weigh(1.0, 1.0),
    }
}

/// The way to a row over the points the person drew. None when a port has no place or no way is left.
pub fn way(b: &Value, i: usize, via: &Value, route: &str, places: &Places, rules: &Rules) -> Option<Way> {
    let legs = rows(&b["legs"]);
    let port = |l: &Value| places.find(text(&l["port"])).and_then(|p| p.spot.clone());
    let mut spots = vec![port(&legs[i.checked_sub(1)?])?];
    spots.extend(rows(via).iter().map(|p| sea().place((n(&p[0]), n(&p[1])), true)));
    spots.push(port(&legs[i])?);
    sea().way(&spots, rules, weigh(b, i, route))
}

/// Fills the distances that are blank or guessed. How many, and whether the canals that are off left no way somewhere.
pub fn fill(x: &Ctx, sheet: &mut Sheet, b: &mut Value) -> Out<usize> {
    let canals = places::canals_text(&b["canals"]);
    let (rules, route) = (rules(b), text(&b["route"]).to_string());
    let (mut filled, mut lost) = (0, false);
    for i in 1..rows(&b["legs"]).len() {
        let (from, l) = (&b["legs"][i - 1], &b["legs"][i]);
        if !(l["miles"].is_null() || l["by"] == "guess") || text(&from["port"]).is_empty() || text(&l["port"]).is_empty() {
            continue;
        }
        let past = places::past(x, text(&from["port"]), text(&l["port"]), &canals)?;
        let known = [from, l].iter().all(|l| sheet.places.find(text(&l["port"])).is_some_and(|p| p.spot.is_some()));
        let found = past.map(|(m, z)| (m, z, "past")).or_else(|| way(b, i, &Value::Null, &route, sheet.places, &rules).map(|w| (w.miles.round(), w.zone_miles.round().min(w.miles.round()), "guess")));
        lost |= found.is_none() && known;
        filled += found.is_some() as usize;
        let l = &mut b["legs"][i];
        (l["miles"], l["zone_miles"], l["by"], l["via"]) = found.map_or((Value::Null, Value::Null, Value::Null, json!([])), |(m, z, by)| (json!(m), json!(z), json!(by), json!([])));
    }
    if lost {
        sheet.notes.push(json!({ "key": "note.no_route", "vars": {} }));
    }
    Ok(filled)
}

/// Puts the row of a canal before `leg` and shares the distance between the two parts.
pub fn canal_row(sheet: &mut Sheet, b: &mut Value, leg: &str, canal: &str) -> Out<()> {
    let name = match canal {
        "suez" => "Suez Canal",
        "panama" => "Panama Canal",
        "kiel" => "Kiel Canal",
        _ => return Err(user("bad.path")),
    };
    let i = spot(&b["legs"], leg).filter(|i| *i > 0).ok_or_else(|| user("error.gone"))?;
    let was = b["legs"][i].clone();
    let before = b["legs"][i - 1]["id"].clone();
    let id = sheet.add(b, "legs", "", &before, &json!({ "type": "canal", "port": name }))?;
    let r = rules(b);
    let mut on = r.clone();
    on.canals = crate::sea::CANALS.to_vec();
    let parts = [i, i + 1].map(|i| way(b, i, &Value::Null, "plain", sheet.places, &on));
    let ([Some(p), Some(q)], Some(miles)) = (parts, was["miles"].as_f64()) else { return Ok(()) };
    let share = |a: f64, b: f64| if a + b > 0.0 { a / (a + b) } else { 0.0 };
    let first = miles * share(p.miles, q.miles);
    let zone = (n(&was["zone_miles"]) * share(p.zone_miles, q.zone_miles)).min(first).max(n(&was["zone_miles"]) - (miles - first));
    // Not written by hand any more, so it is not remembered as such, but a fill must not replace what came from it.
    let by = if was["by"] == "hand" || was["by"] == "past" { "past" } else { "guess" };
    for (id, m, z) in [(id.as_str(), first, zone), (leg, miles - first, n(&was["zone_miles"]) - zone)] {
        if let Some(l) = find_mut(&mut b["legs"], id) {
            (l["miles"], l["zone_miles"], l["by"], l["via"]) = (json!(m), json!(z), json!(by), json!([]));
        }
    }
    Ok(())
}

fn points(p: &[(f64, f64)]) -> Vec<Value> {
    p.iter().map(|(a, b)| json!([a, b])).collect()
}

pub fn map(x: &Ctx) -> Rpc {
    let ports: Vec<Value> = Places::load(x.c)?.0.iter().filter(|p| p.spot.is_some() && !p.hidden).map(|p| p.json()).collect();
    let zones: Value = sea().outlines.iter().map(|(k, o)| (k.clone(), json!(points(o)))).collect();
    Ok(json!({ "ports": ports, "zones": zones, "waypoints": points(&sea().points) }))
}

/// `map.route`: the ways of a sheet as they would be with other points, zones and another kind of route.
pub fn draw(x: &Ctx, d: &Doc, a: &Value) -> Rpc {
    let places = Places::load(x.c)?;
    let mut b = d.body.clone();
    for (z, _) in ZONES {
        if let Some(on) = a["zones"][z].as_bool() {
            b["zones"][z] = json!(on);
        }
    }
    if let Some(r) = ROUTES.iter().find(|r| a["route"] == **r) {
        b["route"] = json!(r);
    }
    let rules = rules(&b);
    let chosen = text(&b["route"]).to_string();
    let mut sets = vec![];
    let mut put = |path: String, new: Value| {
        let old = at(&d.body, &path);
        if !same(old, &new) {
            sets.push(json!({ "path": path, "old": old, "new": new }));
        }
    };
    ZONES.iter().for_each(|(z, _)| put(format!("zones/{z}"), b["zones"][*z].clone()));
    put("route".into(), b["route"].clone());
    let mut legs = vec![];
    let mut sums = [(0.0, 0.0, 0.0); 4];
    for (i, l) in rows(&b["legs"]).iter().enumerate().skip(1) {
        let id = text(&l["id"]);
        let moved = a["legs"].get(id).map(|m| &m["via"]);
        let via = moved.unwrap_or(&l["via"]);
        let found = way(&b, i, via, &chosen, &places, &rules);
        // What the person wrote stays until the way itself is moved.
        let kept = l["miles"].is_number() && (l["by"] == "hand" || l["by"] == "past") && moved.is_none();
        let (miles, zone) = if kept { (n(&l["miles"]), n(&l["zone_miles"])) } else { found.as_ref().map_or((0.0, 0.0), |w| (w.miles.round(), w.zone_miles.round().min(w.miles.round()))) };
        let by = if kept { l["by"].clone() } else if found.is_none() { Value::Null } else { json!(if rows(via).is_empty() { "guess" } else { "route" }) };
        if !kept {
            let known = found.is_some();
            // The points last: writing a distance forgets them.
            put(format!("legs/{id}/miles"), if known { json!(miles) } else { Value::Null });
            if known {
                put(format!("legs/{id}/zone_miles"), json!(zone));
                put(format!("legs/{id}/via"), if via.is_null() { json!([]) } else { via.clone() });
                put(format!("legs/{id}/by"), by.clone());
            }
        }
        let cost = mile_cost(&b, i);
        for (r, sum) in ROUTES.iter().zip(&mut sums) {
            let (m, z) = if kept { (miles, zone) } else { way(&b, i, via, r, &places, &rules).map_or((0.0, 0.0), |w| (w.miles, w.zone_miles)) };
            *sum = (sum.0 + m, sum.1 + z, sum.2 + (m - z) * cost.0 + z * cost.1);
        }
        let line = found.as_ref().map_or(vec![], |w| w.points.clone());
        legs.push(json!({ "id": id, "from": b["legs"][i - 1]["port"], "to": l["port"], "points": points(&line), "zone": points(&sea().zone_points(&line, rules.zones)), "miles": miles, "zone_miles": zone, "by": by,
            "short": found.is_some() && !kept && miles < SHORT, "none": found.is_none() && !kept, "canals": found.map_or(vec![], |w| w.canals) }));
    }
    let routes: Vec<Value> = ROUTES.iter().zip(sums).map(|(k, (m, z, c))| json!({ "key": k, "miles": m, "zone_miles": z, "cost": c })).collect();
    Ok(json!({ "legs": legs, "routes": routes, "sets": sets }))
}
