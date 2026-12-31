//! The rows of the route: how they follow the cargo, and what becomes of a distance when its two ports change.
use crate::places::Places;
use crate::shape;
use crate::val::{find, find_mut, list_mut, n, rows, text};
use plugin_kit::rpc::{Out, user};
use plugin_kit::serde_json::{Value, json};

pub const MOST: usize = 30;
const ENDS: [(&str, &str, &str); 2] = [("load", "leg_load", "load"), ("discharge", "leg_discharge", "discharge")];

pub fn new_leg(kind: &str) -> Value {
    let (prefix, mut row) = shape::blank_row("legs").expect("legs have rows");
    row["id"] = json!(shape::new_id(prefix));
    row["type"] = json!(kind);
    row
}

fn pair(a: &Value, b: &Value) -> Option<(String, String)> {
    let (a, b) = (text(&a["port"]).to_lowercase(), text(&b["port"]).to_lowercase());
    (!a.is_empty() && !b.is_empty()).then_some((a, b))
}

const WAY: [&str; 4] = ["miles", "zone_miles", "by", "via"];

fn clear(leg: &mut Value) {
    WAY.iter().for_each(|k| leg[*k] = if *k == "via" { json!([]) } else { Value::Null });
}

/// After rows were added, moved, taken away or got another port: a distance goes with its two ports, and is blank where they are new.
pub fn settle(old: &[Value], body: &mut Value) {
    let legs = list_mut(body, "legs");
    for i in 0..legs.len() {
        if i == 0 {
            clear(&mut legs[0]);
            continue;
        }
        let before = old.iter().position(|l| l["id"] == legs[i]["id"]);
        let was = before.and_then(|p| p.checked_sub(1).and_then(|q| pair(&old[q], &old[p])));
        let now = pair(&legs[i - 1], &legs[i]);
        let stays = match (&was, &now) {
            (Some(w), Some(n)) => w == n,
            // Written before the ports were.
            (None, _) => true,
            _ => false,
        };
        if stays {
            continue;
        }
        let known = now.and_then(|(a, b)| {
            old.windows(2).find_map(|w| match pair(&w[0], &w[1]) {
                Some((x, y)) if x == a && y == b => Some((w[1].clone(), false)),
                Some((x, y)) if x == b && y == a => Some((w[1].clone(), true)),
                _ => None,
            })
        });
        clear(&mut legs[i]);
        if let Some((from, turned)) = known {
            WAY.iter().for_each(|k| legs[i][*k] = from[*k].clone());
            if turned && let Some(via) = legs[i]["via"].as_array_mut() {
                via.reverse();
            }
        }
    }
    tidy_groups(body);
}

/// Rows worked as one have to be neighbours of the same kind.
pub fn tidy_groups(body: &mut Value) {
    let legs = list_mut(body, "legs");
    let key = |l: &Value| (l["group"].clone(), l["type"].clone());
    let alone: Vec<usize> = (0..legs.len())
        .filter(|&i| {
            let g = &legs[i]["group"];
            let all: Vec<usize> = (0..legs.len()).filter(|&j| legs[j]["group"] == *g).collect();
            !g.is_null() && (all.len() < 2 || all[all.len() - 1] - all[0] + 1 != all.len() || all.iter().any(|&j| key(&legs[j]) != key(&legs[i])))
        })
        .collect();
    alone.into_iter().for_each(|i| legs[i]["group"] = Value::Null);
}

/// Gives a row the time zone of its port and whether that lies in a zone.
pub fn know_port(leg: &mut Value, places: &Places, zones: u8) {
    let known = places.find(text(&leg["port"]));
    leg["tz"] = json!(known.map_or("", |p| p.tz.as_str()));
    leg["zone_port"] = json!(known.is_some_and(|p| p.zone_in(zones)));
}

fn users(body: &Value, leg: &str) -> usize {
    rows(&body["cargo"]).iter().map(|c| ENDS.iter().filter(|(_, k, _)| c[*k] == leg).count() + rows(&c["splits"]).iter().filter(|s| s["leg"] == leg).count()).sum()
}

/// Takes away the rows only a cargo that is gone or went elsewhere used. How many.
pub fn drop_unused(body: &mut Value, candidates: &[String]) -> usize {
    let gone: Vec<&String> = candidates.iter().filter(|id| users(body, id) == 0 && find(&body["legs"], id).is_some_and(|l| l["record"].is_null())).collect();
    let old = rows(&body["legs"]).to_vec();
    list_mut(body, "legs").retain(|l| !gone.iter().any(|g| l["id"] == g.as_str()));
    let went = old.len() - rows(&body["legs"]).len();
    if went > 0 {
        forget_legs(body);
        settle(&old, body);
    }
    went
}

/// Takes the names of rows that are no longer there out of the cargo and the draft limits.
pub fn forget_legs(body: &mut Value) {
    let there: Vec<Value> = rows(&body["legs"]).iter().map(|l| l["id"].clone()).collect();
    for c in list_mut(body, "cargo") {
        for (_, k, _) in ENDS {
            if !there.contains(&c[k]) {
                c[k] = Value::Null;
            }
        }
        list_mut(c, "splits").retain(|s| there.contains(&s["leg"]));
    }
    list_mut(&mut body["loadable"], "limits").iter_mut().filter(|l| !there.contains(&l["leg"])).for_each(|l| l["leg"] = Value::Null);
}

/// The port of a cargo changed: its row follows, or it goes to a row that is there, or one is added. How many rows went away.
pub fn follow_cargo(body: &mut Value, cargo: &str, end: &str, places: &Places, zones: u8) -> Out<usize> {
    let Some((kind, key, port_key)) = ENDS.into_iter().find(|(k, _, _)| *k == end) else { return Ok(0) };
    let Some(c) = find(&body["cargo"], cargo) else { return Ok(0) };
    let port = text(&c[port_key]).to_string();
    let own = text(&c[key]).to_string();
    let old = rows(&body["legs"]).to_vec();
    let there = old.iter().find(|l| l["type"] == kind && !port.is_empty() && text(&l["port"]).eq_ignore_ascii_case(&port)).map(|l| text(&l["id"]).to_string());
    if there.as_deref() == Some(own.as_str()) {
        return Ok(0);
    }
    let link = |body: &mut Value, id: &str| {
        if let Some(c) = find_mut(&mut body["cargo"], cargo) {
            c[key] = json!(id);
        }
    };
    if let Some(id) = there {
        link(body, &id);
        return Ok(if own.is_empty() { 0 } else { drop_unused(body, &[own]) });
    }
    if !own.is_empty() && users(body, &own) == 1 {
        if let Some(l) = find_mut(&mut body["legs"], &own) {
            l["port"] = json!(port);
            know_port(l, places, zones);
        }
        settle(&old, body);
        return Ok(0);
    }
    if port.is_empty() {
        return Ok(0);
    }
    if old.len() >= MOST {
        return Err(user("error.too_many"));
    }
    let mut row = new_leg(kind);
    row["port"] = json!(port);
    know_port(&mut row, places, zones);
    let id = text(&row["id"]).to_string();
    let place = if kind == "load" { old.iter().rposition(|l| l["type"] == "load").map_or(1, |i| i + 1) } else { old.len() };
    list_mut(body, "legs").insert(place.min(old.len()), row);
    link(body, &id);
    settle(&old, body);
    Ok(0)
}

/// The port of a row was written: the cargo that uses it says the same.
pub fn tell_cargo(body: &mut Value, leg: &str) {
    let port = find(&body["legs"], leg).map(|l| l["port"].clone()).unwrap_or_default();
    for c in list_mut(body, "cargo") {
        for (_, k, name) in ENDS {
            if c[k] == leg {
                c[name] = port.clone();
            }
        }
    }
}

/// Works neighbouring rows as one, or not any more.
pub fn group(body: &mut Value, ids: &[String], on: bool, rate: &Value, idle: &Value) -> Out<()> {
    let legs = list_mut(body, "legs");
    let mut places: Vec<usize> = ids.iter().filter_map(|id| legs.iter().position(|l| l["id"] == id.as_str())).collect();
    places.sort_unstable();
    places.dedup();
    if !on {
        places.iter().for_each(|&i| legs[i]["group"] = Value::Null);
        tidy_groups(body);
        return Ok(());
    }
    let kind = places.first().map(|&i| legs[i]["type"].clone()).unwrap_or_default();
    let neighbours = places.len() >= 2 && places.windows(2).all(|w| w[1] == w[0] + 1) && places.iter().all(|&i| legs[i]["type"] == kind);
    if !neighbours || !(kind == "load" || kind == "discharge") {
        return Err(user("bad.neighbours"));
    }
    let name = shape::new_id("g");
    let first = places[0];
    let rate = if rate.is_null() { legs[first]["rate"].clone() } else { rate.clone() };
    let idle = if idle.is_null() { json!(places.iter().map(|&i| n(&legs[i]["idle"])).sum::<f64>()) } else { idle.clone() };
    for i in places {
        legs[i]["group"] = json!(name);
        legs[i]["rate"] = rate.clone();
        legs[i]["work"] = Value::Null;
        legs[i]["idle"] = if i == first { idle.clone() } else { json!(0) };
    }
    tidy_groups(body);
    Ok(())
}
