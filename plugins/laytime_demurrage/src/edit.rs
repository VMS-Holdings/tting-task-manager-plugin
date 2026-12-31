//! Every change of a calculation. What comes in is checked here, whoever sends it.
use crate::calc::{self, Cause, Row};
use crate::doc::{self, BEGINS, Case, Ids, MOST_DAYS, MOST_PORTS, MOST_RECORDS, Own, TIMES, WEEK, list, port, port_mut, text};
use crate::num::{self, DAY, dec, dec_text};
use crate::begin;
use plugin_kit::rpc::{BAD_PARAMS, Fault, Out, user};
use plugin_kit::serde_json::{Map, Value, json};

const NAME: usize = 120;
const NOTE: usize = 4000;
pub const CLAUSE: usize = 20_000;
pub const WHY: usize = 300;
const MOST_TIERS: usize = 10;
/// Digits before the point of a rate.
const RATE_TOP: i128 = 1_000_000_000 * 1_000_000;
const MOST_HOLIDAYS: usize = 400;

pub fn bad(what: impl Into<String>) -> Fault {
    Fault(BAD_PARAMS, what.into())
}

#[derive(Clone, Copy, PartialEq)]
enum Scope {
    Calc,
    Port,
    Est,
    Pool,
}

/// In the order in which a whole calculation is put together: the despatch rate comes after `half`.
const CALC_KEYS: &[&str] = &[
    "name", "vessel", "voyage", "party", "role", "cp_date", "currency", "basis", "show", "round", "once", "minute", "cap", "agreed_dem", "agreed_des", "agreed_note", "note", "note_on", "clause", "tiers",
];
const PORT_KEYS: &[&str] = &[
    "kind", "name", "country", "tz", "cargo", "qty", "unit", "rate", "dem", "half", "des", "allowed", "term", "uu", "uu_pct", "begin", "arrived", "nor", "nor_ok", "start", "end", "note", "note_on",
];
const EST_KEYS: &[&str] = &["rate", "by", "const", "holidays", "worked", "uncounted", "margin"];
const POOL_KEYS: &[&str] = &["name", "way", "dem", "half", "des"];

/// The object a path such as `port/p1/est/rate` leads into, and the name in it.
fn slot<'a, 'b>(d: &'a mut Value, at: &'b str) -> Out<(Scope, &'a mut Value, &'b str)> {
    let parts: Vec<&str> = at.split('/').collect();
    let (scope, keys, holder) = match parts[..] {
        [_] => (Scope::Calc, CALC_KEYS, Some(d)),
        ["port", id, _] => (Scope::Port, PORT_KEYS, port_mut(d, id)),
        ["port", id, "est", _] => (Scope::Est, EST_KEYS, port_mut(d, id).map(|p| &mut p["est"])),
        ["pool", id, _] => (Scope::Pool, POOL_KEYS, pool_mut(d, id)),
        _ => return Err(bad(format!("there is no field `{at}`"))),
    };
    let key = parts[parts.len() - 1];
    if !keys.contains(&key) {
        return Err(bad(format!("there is no field `{at}`. The last part is one of: {}", keys.join(", "))));
    }
    holder.map(|h| (scope, h, key)).ok_or_else(|| user("error.gone"))
}

fn pool_mut<'a>(d: &'a mut Value, id: &str) -> Option<&'a mut Value> {
    d["pools"].as_array_mut()?.iter_mut().find(|p| p["id"] == id)
}

// ---------- values

fn words(v: &Value, most: usize) -> Out<Value> {
    let t = v.as_str().unwrap_or_default().trim();
    if t.chars().count() > most { Err(user("error.too_long")) } else { Ok(json!(t)) }
}

fn written(v: &Value) -> String {
    v.as_str().map_or_else(|| if v.is_number() { v.to_string() } else { String::new() }, |s| s.trim().to_string())
}

/// Decimal text or null. `hour`: given for an hour, kept for a day.
fn number(v: &Value, hour: bool) -> Out<Option<i128>> {
    let t = written(v);
    if t.is_empty() {
        return if v.is_null() || v.is_string() { Ok(None) } else { Err(user("error.number")) };
    }
    if t.strip_prefix('-').is_some_and(|t| num::typed(t).is_some()) {
        return Err(user("error.negative"));
    }
    num::typed(&t).map(|n| Some(if hour { n * 24 } else { n })).ok_or_else(|| user("error.number"))
}

fn rate(v: &Value, hour: bool) -> Out<Value> {
    match number(v, hour)? {
        Some(n) if n >= RATE_TOP => Err(user("error.number")),
        n => Ok(json!(n.map(dec_text))),
    }
}

/// A loading or discharging rate: nothing can be divided by zero.
fn speed(v: &Value, hour: bool) -> Out<Value> {
    if number(v, hour)? == Some(0) { Err(user("error.rate")) } else { rate(v, hour) }
}

fn plain(v: &Value) -> Out<Value> {
    Ok(json!(number(v, false)?.map(dec_text)))
}

fn one_of(v: &Value, of: &[&str], at: &str) -> Out<Value> {
    if v.as_str().is_some_and(|s| of.contains(&s)) { Ok(v.clone()) } else { Err(bad(format!("`{at}` is one of: {}", of.join(", ")))) }
}

fn flag(v: &Value) -> Out<Value> {
    if v.is_boolean() { Ok(v.clone()) } else { Err(bad("true or false")) }
}

/// Null, or the time as it is kept.
fn time(v: &Value) -> Out<Value> {
    match v.as_str().map(str::trim) {
        None if v.is_null() => Ok(Value::Null),
        Some("") => Ok(Value::Null),
        t => t.and_then(num::at).map(|t| json!(num::at_text(t))).ok_or_else(|| user("error.date")),
    }
}

fn moment(v: &Value) -> Out<i64> {
    v.as_str().and_then(|t| num::at(t.trim())).ok_or_else(|| user("error.date"))
}

fn percent(v: &Value) -> Out<i64> {
    v.as_i64().or_else(|| written(v).parse().ok()).filter(|p| (0..=100).contains(p)).ok_or_else(|| user("error.pct"))
}

/// 1 to 7 stretches of the week that a term leaves out.
pub fn term_windows(v: &Value) -> Out<Value> {
    let all = v.as_array().filter(|a| (1..=7).contains(&a.len())).ok_or_else(|| user("error.windows"))?;
    let fine = |w: &Value| {
        let (a, b) = (w[0].as_i64()?, w[1].as_i64()?);
        ((0..WEEK).contains(&a) && (0..=WEEK).contains(&b) && a != b).then(|| json!([a, b]))
    };
    all.iter().map(fine).collect::<Option<Vec<_>>>().map(Value::from).ok_or_else(|| user("error.windows"))
}

pub fn term_name(v: &Value) -> Out<Value> {
    let name = words(v, NAME)?;
    if name == "" { Err(user("error.nothing")) } else { Ok(name) }
}

fn term(v: &Value) -> Out<Value> {
    let key = text(v, "key");
    if key == "own" {
        return Ok(json!({ "key": "own", "name": words(&v["name"], NAME)?, "windows": term_windows(&v["windows"])?, "holidays": v["holidays"] != false }));
    }
    doc::term(key).ok_or_else(|| bad(format!("`term` is {{key}} with one of: {}, or {{term}} with the id of one of the person's own terms", doc::TERMS.iter().map(|t| t.0).collect::<Vec<_>>().join(", "))))
}

fn tiers(v: &Value, hour: bool) -> Out<Value> {
    let all = v.as_array().filter(|a| a.len() <= MOST_TIERS).ok_or_else(|| user("error.number"))?;
    let tier = |(n, t): (usize, &Value)| {
        let days = number(&t["days"], false)?;
        let last = n + 1 == all.len();
        if last != days.is_none() || days == Some(0) {
            return Err(user("error.number"));
        }
        Ok(json!({ "days": days.map(dec_text), "dem": rate(&t["dem"], hour)?, "des": rate(&t["des"], hour)? }))
    };
    Ok(Value::from(all.iter().enumerate().map(tier).collect::<Out<Vec<_>>>()?))
}

/// The value as it is kept.
fn clean(scope: Scope, key: &str, v: &Value, hour: bool) -> Out<Value> {
    match (scope, key) {
        (Scope::Port, "name") => term_name(v),
        (_, "name" | "vessel" | "voyage" | "party" | "cargo") => words(v, NAME),
        (_, "unit") => words(v, 20),
        (_, "note" | "agreed_note") => words(v, NOTE),
        (_, "clause") => words(v, CLAUSE),
        (_, "role") => one_of(v, &["charterer", "owner"], key),
        (_, "basis") => one_of(v, &["day", "hour"], key),
        (_, "show") => one_of(v, &["dhm", "days"], key),
        (_, "round") => one_of(v, &["none", "up", "down"], key),
        (_, "minute") => one_of(v, &["up", "half", "down"], key),
        (_, "way") => one_of(v, &["average", "reversible"], key),
        (_, "kind") => one_of(v, &["load", "dis"], key),
        (_, "uu") => one_of(v, &["none", "all", "half", "own"], key),
        (_, "begin") => one_of(v, BEGINS, key),
        (_, "by") => one_of(v, &["const", "count"], key),
        (_, "once" | "note_on" | "half") => flag(v),
        (_, "uu_pct") => percent(v).map(Value::from),
        (_, "cp_date") if v.is_null() || v == "" => Ok(Value::Null),
        (_, "cp_date") => v.as_str().filter(|d| num::date(d).is_some()).map(Value::from).ok_or_else(|| user("error.date")),
        (_, "currency") => {
            let code = written(v).to_uppercase();
            if code.len() == 3 && code.bytes().all(|b| b.is_ascii_uppercase()) { Ok(json!(code)) } else { Err(bad("`currency` is an ISO code of three letters")) }
        }
        (_, "country") => {
            let code = written(v).to_uppercase();
            if code.is_empty() || (code.len() == 2 && code.bytes().all(|b| b.is_ascii_uppercase())) { Ok(json!(code)) } else { Err(user("error.country")) }
        }
        (_, "tz") => {
            let tz = written(v);
            if tz.is_empty() || num::offset(&tz).is_some() { Ok(json!(tz)) } else { Err(bad("`tz` is like +09:00")) }
        }
        (_, "tiers") => tiers(v, hour),
        (_, "term") => term(v),
        (_, "rate") => speed(v, hour),
        (_, "dem" | "des") => rate(v, hour),
        (_, "qty") => match number(v, false)? {
            Some(n) if n > 9_999_999_999_000 || n % 1000 != 0 => Err(user("error.number")),
            n => Ok(json!(n.map(dec_text))),
        },
        (_, "cap" | "agreed_dem" | "agreed_des") => plain(v),
        (_, "allowed") if v.is_null() => Ok(Value::Null),
        (_, "allowed") => match v.as_i64() {
            Some(n) if n < 0 => Err(user("error.negative")),
            Some(n) if n > MOST_DAYS * DAY => Err(user("error.limit_days")),
            Some(n) => Ok(json!(n)),
            None => Err(user("error.number")),
        },
        (Scope::Est, _) => {
            let n = number(v, false)?.unwrap_or(0);
            if n > (if key == "const" { 7 } else { 10_000 }) * 1_000_000 { Err(user("error.number")) } else { Ok(json!(dec_text(n))) }
        }
        _ => time(v),
    }
}

/// Keeps the despatch rate at half of the demurrage rate while `half` is on.
fn halve(holder: &mut Value) {
    if holder["half"] == true {
        let half = dec(text(holder, "dem")).map(|d| dec_text(d / 2));
        holder["des"] = json!(half);
    }
}

pub fn get(d: &mut Value, at: &str) -> Out<Value> {
    let (_, holder, key) = slot(d, at)?;
    Ok(holder[key].clone())
}

fn put(d: &mut Value, at: &str, v: &Value, hour: bool) -> Out<()> {
    let (scope, holder, key) = slot(d, at)?;
    let v = clean(scope, key, v, hour)?;
    if key == "des" && holder["half"] == true && v != holder["des"] {
        holder["half"] = json!(false);
    }
    holder[key] = v;
    if matches!(key, "dem" | "half") {
        halve(holder);
    }
    Ok(())
}

/// What only shows once all fields of a change are in.
fn whole(d: &Value, touched: &[&str]) -> Out<()> {
    if !d["agreed_dem"].is_null() && !d["agreed_des"].is_null() {
        return Err(user("error.both"));
    }
    let case = Case::of(d);
    for p in &case.ports {
        let touches = |keys: &[&str]| touched.iter().any(|at| at.strip_prefix(&format!("port/{}/", p.id)).is_some_and(|k| keys.contains(&k)));
        let start = p.start.or_else(|| begin::auto(p).map(|a| a.0));
        if let (true, Some(s), Some(e)) = (touches(&["start", "end"]), start, p.end) {
            if e < s {
                return Err(user("error.end_before"));
            }
            if e - s > MOST_DAYS * DAY {
                return Err(user("error.limit_days"));
            }
        }
        if touches(&["est/worked", "est/holidays", "est/by", "est/const", "est/rate"]) && p.key != "shinc" {
            let holidays = if p.est.by_const { calc::est_actual(p).map(|a| calc::est_holidays(p, a)) } else { Some(calc::est_holidays(p, num::Frac::ZERO)) };
            if holidays.is_some_and(|h| (num::Frac::micro(p.est.worked) - h).positive()) {
                return Err(user("error.worked"));
            }
        }
    }
    Ok(())
}

/// One field that is to change: `old` is what the person saw there.
pub struct Set {
    pub at: String,
    pub old: Option<Value>,
    pub value: Value,
    pub hour: bool,
}

/// Fields that changed somewhere else in the meantime are left alone and given back.
pub fn save(d: &mut Value, sets: &[Set]) -> Out<Vec<Value>> {
    let mut conflict = vec![];
    let mut done = vec![];
    for s in sets {
        let (scope, holder, key) = slot(d, &s.at)?;
        let now = holder[key].clone();
        let mine = clean(scope, key, &s.value, s.hour)?;
        let seen = |old: &Value| *old == now || [false, s.hour].iter().any(|h| clean(scope, key, old, *h).is_ok_and(|o| o == now));
        if s.old.as_ref().is_none_or(seen) || mine == now {
            put(d, &s.at, &s.value, s.hour)?;
            done.push(s.at.as_str());
        } else {
            conflict.push(json!({ "at": s.at, "now": now, "mine": mine }));
        }
    }
    whole(d, &done)?;
    Ok(conflict)
}

/// Sets fields without looking at what was there.
pub fn set(d: &mut Value, fields: &[(String, Value)]) -> Out<()> {
    let sets: Vec<Set> = fields.iter().map(|(at, value)| Set { at: at.clone(), old: None, value: value.clone(), hour: false }).collect();
    save(d, &sets).map(|_| ())
}

/// A new calculation from the fields of another one, which may be gone by now.
pub fn build(currency: &str, port_name: &str, given: &Value) -> Out<Value> {
    let mut d = doc::new_calc(currency, port_name);
    let Some(given) = given.as_object() else { return Ok(d) };
    if let Some(ports) = given.get("ports").and_then(Value::as_array).filter(|p| !p.is_empty()) {
        if ports.len() > MOST_PORTS {
            return Err(user("error.limit_ports"));
        }
        let mut fresh = Ids::of(&json!({ "ports": ports, "pools": given.get("pools") }));
        let mut pools = vec![];
        for p in given.get("pools").and_then(Value::as_array).into_iter().flatten() {
            let members = ports.iter().any(|x| x["pool"] == p["id"]);
            if members && p["id"].is_string() {
                pools.push(json!({ "id": p["id"], "name": "", "way": "average", "dem": null, "des": null, "half": true }));
            }
        }
        let mut made = vec![];
        for p in ports {
            let id = fresh.next('p');
            let mut new = doc::new_port(&id, "load", port_name);
            new["pool"] = if pools.iter().any(|x| x["id"] == p["pool"]) { p["pool"].clone() } else { Value::Null };
            new["holidays"] = holidays(&p["holidays"])?;
            new["records"] = Value::from(list(p, "records").iter().map(|r| Ok(crate::view::with(record(r)?, json!({ "id": fresh.next('r') })))).collect::<Out<Vec<_>>>()?);
            if list(&new, "records").len() > MOST_RECORDS {
                return Err(user("error.limit_records"));
            }
            new["rows"] = Value::from(
                list(p, "rows")
                    .iter()
                    .map(|r| {
                        let pct = if r["pct"].is_null() { None } else { Some(percent(&r["pct"])?) };
                        let why = if r["why"].is_null() { Value::Null } else { words(&r["why"], WHY)? };
                        Ok(json!({ "id": fresh.next('w'), "from": num::at_text(moment(&r["from"])?), "to": num::at_text(moment(&r["to"])?), "pct": pct, "why": why }))
                    })
                    .collect::<Out<Vec<_>>>()?,
            );
            made.push((new, p));
        }
        let ids: Vec<String> = made.iter().map(|(n, _)| text(n, "id").to_string()).collect();
        d["ports"] = made.iter().map(|(n, _)| n.clone()).collect();
        d["pools"] = Value::from(pools);
        let fill = |d: &mut Value, prefix: String, keys: &[&str], from: &Value| {
            keys.iter().filter(|k| !from[**k].is_null()).try_for_each(|k| put(d, &format!("{prefix}{k}"), &from[*k], false))
        };
        for (id, (_, p)) in ids.iter().zip(&made) {
            fill(&mut d, format!("port/{id}/"), PORT_KEYS, p)?;
            fill(&mut d, format!("port/{id}/est/"), EST_KEYS, &p["est"])?;
        }
        for p in given.get("pools").and_then(Value::as_array).into_iter().flatten().filter(|p| pools_have(&d, &p["id"])).cloned().collect::<Vec<_>>() {
            fill(&mut d, format!("pool/{}/", text(&p, "id")), POOL_KEYS, &p)?;
        }
    }
    for key in CALC_KEYS {
        if let Some(v) = given.get(*key) {
            put(&mut d, key, v, false)?;
        }
    }
    let paths: Vec<&String> = given.keys().filter(|k| k.contains('/')).collect();
    for at in &paths {
        put(&mut d, at, &given[at.as_str()], false)?;
    }
    if let Some(unknown) = given.keys().find(|k| !k.contains('/') && !CALC_KEYS.contains(&k.as_str()) && !["ports", "pools", "id", "v", "sample"].contains(&k.as_str())) {
        return Err(bad(format!("there is no field `{unknown}`")));
    }
    whole(&d, &paths.iter().map(|p| p.as_str()).collect::<Vec<_>>())?;
    Ok(d)
}

fn pools_have(d: &Value, id: &Value) -> bool {
    list(d, "pools").iter().any(|p| p["id"] == *id)
}

// ---------- ports and pools

fn ports(d: &mut Value) -> &mut Vec<Value> {
    if !d["ports"].is_array() {
        d["ports"] = json!([]);
    }
    d["ports"].as_array_mut().expect("just made")
}

fn need<'a>(d: &'a Value, id: &str) -> Out<&'a Value> {
    port(d, id).ok_or_else(|| user("error.gone"))
}

/// A pool lives as long as a port is in it.
fn drop_empty_pools(d: &mut Value) {
    let used: Vec<Value> = list(d, "ports").iter().map(|p| p["pool"].clone()).collect();
    if let Some(pools) = d["pools"].as_array_mut() {
        pools.retain(|p| used.contains(&p["id"]));
    }
}

/// `pool`: `None` when nothing was said. Then the port joins the pool that has all the others.
pub fn port_add(d: &mut Value, kind: Option<&str>, name: &str, pool: Option<&Value>) -> Out<String> {
    if list(d, "ports").len() >= MOST_PORTS {
        return Err(user("error.limit_ports"));
    }
    let id = Ids::of(d).next('p');
    let last = list(d, "ports").last().cloned().unwrap_or_default();
    let mut new = doc::new_port(&id, "dis", name);
    if !last.is_null() {
        for key in ["dem", "des", "half", "term", "uu", "uu_pct", "begin"] {
            new[key] = last[key].clone();
        }
    }
    let shared = list(d, "ports").iter().all(|p| p["pool"] == last["pool"]).then(|| last["pool"].clone());
    new["pool"] = pool.cloned().or(shared).unwrap_or_default();
    if !new["pool"].is_null() && !pools_have(d, &new["pool"]) {
        return Err(user("error.gone"));
    }
    ports(d).push(new);
    if let Some(kind) = kind {
        put(d, &format!("port/{id}/kind"), &json!(kind), false)?;
    }
    put(d, &format!("port/{id}/name"), &json!(name), false)?;
    Ok(id)
}

pub fn port_delete(d: &mut Value, id: &str) -> Out<()> {
    need(d, id)?;
    if list(d, "ports").len() == 1 {
        return Err(user("error.last_port"));
    }
    ports(d).retain(|p| p["id"] != id);
    drop_empty_pools(d);
    Ok(())
}

/// `to` counts from 0. `pool`: `None` leaves it where it is.
pub fn port_move(d: &mut Value, id: &str, to: Option<usize>, pool: Option<&Value>) -> Out<()> {
    let mut moved = need(d, id)?.clone();
    if let Some(pool) = pool {
        if !pool.is_null() && !pools_have(d, pool) {
            return Err(user("error.gone"));
        }
        moved["pool"] = pool.clone();
    }
    let all = ports(d);
    let at = all.iter().position(|p| p["id"] == id).unwrap_or(0);
    all.remove(at);
    all.insert(to.unwrap_or(at).min(all.len()), moved);
    drop_empty_pools(d);
    Ok(())
}

/// How a pool is called until a person names it.
pub type Named<'a> = &'a dyn Fn(&str, usize) -> String;

pub fn pool_save(d: &mut Value, pool: Option<&str>, given: &Value, named: Named) -> Out<String> {
    let count = list(d, "pools").len();
    let id = match pool {
        Some(id) if pools_have(d, &json!(id)) => id.to_string(),
        Some(_) => return Err(user("error.gone")),
        None => {
            let id = Ids::of(d).next('g');
            let first = list(given, "ports").first().and_then(|p| port(d, text_of(p))).ok_or_else(|| user("error.pool_ports"))?;
            let way = given["way"].as_str().unwrap_or("reversible");
            let name = named(way, count + 1);
            let new = json!({ "id": id, "name": name, "way": way, "dem": first["dem"], "des": first["des"], "half": first["half"] });
            if let Some(pools) = d["pools"].as_array_mut() {
                pools.push(new);
            }
            id
        }
    };
    for key in POOL_KEYS {
        if !given[*key].is_null() && (*key != "name" || !given[*key].as_str().unwrap_or_default().trim().is_empty()) {
            put(d, &format!("pool/{id}/{key}"), &given[*key], false)?;
        }
    }
    if let Some(members) = given["ports"].as_array() {
        if members.is_empty() {
            return Err(user("error.pool_ports"));
        }
        if members.iter().any(|m| port(d, text_of(m)).is_none()) {
            return Err(user("error.gone"));
        }
        for p in ports(d) {
            if members.contains(&p["id"]) {
                p["pool"] = json!(id);
            } else if p["pool"] == id.as_str() {
                p["pool"] = Value::Null;
            }
        }
        drop_empty_pools(d);
    }
    Ok(id)
}

fn text_of(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

pub fn pool_delete(d: &mut Value, id: &str) -> Out<()> {
    if !pools_have(d, &json!(id)) {
        return Err(user("error.gone"));
    }
    for p in ports(d).iter_mut().filter(|p| p["pool"] == id) {
        p["pool"] = Value::Null;
    }
    drop_empty_pools(d);
    Ok(())
}

/// How the whole calculation is settled: each port by itself, or all of them in one pool.
pub fn way(d: &mut Value, way: &str, named: Named) -> Out<()> {
    one_of(&json!(way), &["port", "average", "reversible"], "way")?;
    if way == "port" {
        ports(d).iter_mut().for_each(|p| p["pool"] = Value::Null);
        drop_empty_pools(d);
        return Ok(());
    }
    let all: Vec<Value> = list(d, "ports").iter().map(|p| p["id"].clone()).collect();
    let Some(pool) = list(d, "pools").first().cloned() else {
        return pool_save(d, None, &json!({ "way": way, "ports": all }), named).map(|_| ());
    };
    let id = text(&pool, "id").to_string();
    // A name the plugin gave tells the way, so it changes along.
    let name = (1..=MOST_PORTS).find(|n| named(text(&pool, "way"), *n) == text(&pool, "name")).map(|n| named(way, n));
    pool_save(d, Some(&id), &json!({ "way": way, "ports": all, "name": name }), named).map(|_| ())
}

/// The way that is on now, for a clause that names another.
pub fn way_now(d: &Value) -> &str {
    list(d, "pools").first().map_or("port", |p| text(p, "way"))
}

// ---------- records

/// A checked record without its id.
pub fn record(v: &Value) -> Out<Value> {
    let kind = text(v, "kind");
    let usual = match kind {
        "stop" => 0,
        "delay" => 50,
        "work" => 100,
        _ => return Err(user("error.kind")),
    };
    let (from, to) = (moment(&v["from"])?, moment(&v["to"])?);
    if to < from {
        return Err(user("error.end_before"));
    }
    let pct = if v["pct"].is_null() { usual } else { percent(&v["pct"])? };
    let src = Some(text(v, "src")).filter(|s| ["paste", "ai"].contains(s)).unwrap_or("hand");
    let quote: String = text(v, "quote").chars().take(1000).collect();
    Ok(json!({ "kind": kind, "from": num::at_text(from), "to": num::at_text(to), "pct": pct, "why": words(&v["why"], WHY)?, "quote": quote, "src": src }))
}

/// Adds checked records.
pub fn add_records(d: &mut Value, id: &str, new: Vec<Value>) -> Out<Vec<String>> {
    if list(need(d, id)?, "records").len() + new.len() > MOST_RECORDS {
        return Err(user("error.limit_records"));
    }
    let mut ids = Ids::of(d);
    let mut made = vec![];
    if let Some(all) = port_mut(d, id).and_then(|p| p["records"].as_array_mut()) {
        for r in new {
            let id = ids.next('r');
            all.push(crate::view::with(r, json!({ "id": id })));
            made.push(id);
        }
        all.sort_by(|a, b| (text(a, "from"), text(a, "to")).cmp(&(text(b, "from"), text(b, "to"))));
    }
    Ok(made)
}

pub fn record_save(d: &mut Value, id: &str, given: &Value) -> Out<()> {
    let mut new = record(given)?;
    let Some(record) = given["record"].as_str() else {
        return add_records(d, id, vec![new]).map(|_| ());
    };
    need(d, id)?;
    let gone = || user("error.changed");
    let was = port_mut(d, id).and_then(|p| p["records"].as_array_mut()).and_then(|r| r.iter_mut().find(|r| r["id"] == record)).ok_or_else(gone)?;
    if given["old"].is_object() && ["kind", "from", "to", "pct", "why"].iter().any(|k| !given["old"][*k].is_null() && given["old"][*k] != was[*k]) {
        return Err(gone());
    }
    for (key, v) in new.as_object_mut().into_iter().flatten() {
        // Where a record came from does not change with it, and a rate nobody named stays.
        let kept = matches!(key.as_str(), "quote" | "src") || (key == "pct" && given["pct"].is_null() && given["kind"] == was["kind"]) || (key == "why" && given["why"].is_null());
        if !kept {
            was[key.as_str()] = v.take();
        }
    }
    Ok(())
}

pub fn record_delete(d: &mut Value, id: &str, gone: &[Value]) -> Out<usize> {
    need(d, id)?;
    let Some(all) = port_mut(d, id).and_then(|p| p["records"].as_array_mut()) else { return Ok(0) };
    let n = all.len();
    all.retain(|r| !gone.contains(&r["id"]));
    if n == all.len() { Err(user("error.changed")) } else { Ok(n - all.len()) }
}

/// Takes out what lies outside the time in port or has no length.
pub fn record_clean(d: &mut Value, only: Option<&str>) -> Out<usize> {
    if let Some(id) = only {
        need(d, id)?;
    }
    let case = Case::of(d);
    let mut n = 0;
    for (p, v) in case.ports.iter().zip(ports(d)).filter(|(p, _)| only.is_none_or(|id| id == p.id)) {
        let start = p.start.or_else(|| begin::auto(p).map(|a| a.0));
        let inside = |r: &Value| moment(&r["from"]).ok().zip(moment(&r["to"]).ok()).is_some_and(|(from, to)| !calc::outside(start, p.end, from, to));
        for key in ["records", "rows"] {
            if let Some(all) = v[key].as_array_mut() {
                let before = all.len();
                all.retain(inside);
                n += before - all.len();
            }
        }
    }
    Ok(n)
}

// ---------- rows of the timetable

/// The port as it is counted now, and one of its rows.
struct Found {
    index: usize,
    row: usize,
    rows: Vec<Row>,
    own: Vec<Own>,
    ids: Ids,
}

fn rows_of(d: &Value, index: usize) -> Vec<Row> {
    calc::run(&Case::of(d)).ports.swap_remove(index).rows
}

/// The row that was `from` to `to` at `pct` when the person opened it.
fn find(d: &Value, id: &str, key: &Value) -> Out<Found> {
    need(d, id)?;
    let index = list(d, "ports").iter().position(|p| p["id"] == id).unwrap_or(0);
    let rows = rows_of(d, index);
    let (from, to, pct) = (moment(&key["from"])?, moment(&key["to"])?, percent(&key["pct"])?);
    let row = rows.iter().position(|r| (r.from, r.to, r.pct) == (from, to, pct)).ok_or_else(|| user("error.changed"))?;
    Ok(Found { index, row, rows, own: Case::of(d).ports.swap_remove(index).own, ids: Ids::of(d) })
}

impl Found {
    fn carve(&mut self, from: i64, to: i64) {
        let mut out = vec![];
        for o in self.own.drain(..) {
            if o.to <= from || o.from >= to {
                out.push(o);
                continue;
            }
            let left = o.from < from;
            if left {
                out.push(Own { to: from, ..o.clone() });
            }
            if o.to > to {
                out.push(Own { from: to, id: if left { self.ids.next('w') } else { o.id.clone() }, ..o });
            }
        }
        self.own = out;
    }

    fn lay(&mut self, from: i64, to: i64, pct: Option<i64>, why: Option<String>) {
        self.carve(from, to);
        let id = self.ids.next('w');
        self.own.push(Own { id, from, to, pct, why });
        self.own.sort_by_key(|o| o.from);
    }

    fn save(self, d: &mut Value) {
        let row = |o: &Own| json!({ "id": o.id, "from": num::at_text(o.from), "to": num::at_text(o.to), "pct": o.pct, "why": o.why });
        d["ports"][self.index]["rows"] = self.own.iter().map(row).collect();
    }
}

pub fn row_set(d: &mut Value, id: &str, key: &Value) -> Out<()> {
    let set = &key["set"];
    let mut f = find(d, id, key)?;
    let r = f.rows[f.row].clone();
    let now = f.own.iter().find(|o| o.from <= r.from && o.to >= r.to).cloned();
    let mut pct = if set["pct"].is_null() { None } else { Some(percent(&set["pct"])?) };
    let mut why = if set["why"].is_null() { None } else { Some(text_of(&words(&set["why"], WHY)?).to_string()) };
    let to = if set["to"].is_null() { r.to } else { moment(&set["to"])? };
    if to != r.to {
        let midnight = (r.from.div_euclid(DAY) + 1) * DAY;
        let next = f.rows.get(f.row + 1);
        if to <= r.from || to > midnight || (to > r.to && next.is_none_or(|n| to >= n.to)) {
            return Err(user("error.row_end"));
        }
        let case = Case::of(d);
        let records = &case.ports[f.index].records;
        let stops = |r: &Row| r.records.iter().filter(|i| records[**i].kind != "work").copied().collect::<Vec<_>>();
        // The end of a row that is the end of one record is that record's own.
        let ends = match stops(&r)[..] {
            [i] if !r.own && records[i].to == r.to => Some(records[i].id.clone()),
            _ => None,
        };
        let free = to < r.to || next.is_some_and(|n| !n.own && stops(n).is_empty());
        if let Some(record) = ends.filter(|_| free) {
            f.carve(to.min(r.to), to.max(r.to));
            for x in d["ports"][f.index]["records"].as_array_mut().into_iter().flatten().filter(|x| x["id"] == record.as_str()) {
                x["to"] = json!(num::at_text(to));
            }
        } else if to > r.to {
            pct = pct.or(Some(r.pct));
            why = why.or_else(|| now.as_ref().and_then(|o| o.why.clone())).or(Some(r.why.clone()));
        } else if r.own {
            f.carve(to, r.to);
        } else if stops(&r).is_empty() {
            f.lay(to, r.to, None, None);
        } else {
            // The records go on, but the person says the stoppage does not: the rest counts by the term.
            let term = match r.cause {
                _ if r.late && case.once => 100,
                None => 100,
                Some(Cause::Worked) => case.ports[f.index].uu,
                Some(_) => 0,
            };
            f.lay(to, r.to, Some(term), Some(String::new()));
        }
    }
    if pct.is_some() || why.is_some() {
        let (was_pct, was_why) = now.map_or((None, None), |o| (o.pct, o.why));
        f.lay(r.from, to, pct.or(was_pct), why.or(was_why));
    }
    f.save(d);
    Ok(())
}

pub fn row_split(d: &mut Value, id: &str, key: &Value) -> Out<()> {
    let mut f = find(d, id, key)?;
    let r = f.rows[f.row].clone();
    let at = moment(&key["at"]).ok().filter(|t| *t > r.from && *t < r.to).ok_or_else(|| user("error.row_split"))?;
    let now = f.own.iter().find(|o| o.from <= r.from && o.to >= r.to).cloned();
    let (pct, why) = now.map_or((None, None), |o| (o.pct, o.why));
    if pct.is_some() || why.is_some() {
        f.lay(r.from, at, pct, why.clone());
    }
    f.lay(at, r.to, pct, why);
    f.save(d);
    Ok(())
}

/// Puts a row together with the one above it, which decides the rate and the reason.
pub fn row_merge(d: &mut Value, id: &str, key: &Value) -> Out<()> {
    let mut f = find(d, id, key)?;
    if f.row == 0 {
        return Err(user("error.row_first"));
    }
    let (above, r) = (f.rows[f.row - 1].clone(), f.rows[f.row].clone());
    // Where only a cut keeps them apart, taking it out is enough.
    let bare: Vec<Own> = f.own.iter().filter(|o| !(o.from == r.from && o.pct.is_none() && o.why.is_none())).cloned().collect();
    if bare.len() < f.own.len() {
        let kept = std::mem::replace(&mut f.own, bare);
        let mut without = d.clone();
        let index = f.index;
        Found { index, row: 0, rows: vec![], own: f.own.clone(), ids: Ids::of(d) }.save(&mut without);
        if rows_of(&without, index).iter().any(|x| (x.from, x.to) == (above.from, r.to)) {
            *d = without;
            return Ok(());
        }
        f.own = kept;
    }
    // A row ends at midnight, so the first row of a day only takes over the rate.
    let from = if r.from % DAY == 0 { r.from } else { above.from };
    f.lay(from, r.to, Some(above.pct), Some(above.why));
    f.save(d);
    Ok(())
}

/// Back to the rates of the term and the records. Reasons a person wrote stay.
pub fn rows_reset(d: &mut Value, only: Option<&str>) -> Out<()> {
    if let Some(id) = only {
        need(d, id)?;
    }
    for p in ports(d).iter_mut().filter(|p| only.is_none_or(|id| p["id"] == id)) {
        let kept = list(p, "rows").iter().filter(|r| r["why"].as_str().is_some_and(|w| !w.is_empty()));
        let kept: Vec<Value> = kept.cloned().map(|r| crate::view::with(r, json!({ "pct": null }))).collect();
        p["rows"] = Value::from(kept);
    }
    Ok(())
}

// ---------- holidays

/// One entry for each day, in order.
pub fn holidays(v: &Value) -> Out<Value> {
    let all = v.as_array().map_or(&[][..], Vec::as_slice);
    if all.len() > MOST_HOLIDAYS {
        return Err(user("error.too_long"));
    }
    let mut out: Map<String, Value> = Map::new();
    for h in all {
        let date = h["date"].as_str().filter(|d| num::date(d).is_some()).ok_or_else(|| user("error.date"))?;
        let from = if h["from"] == "net" { "net" } else { "hand" };
        out.insert(date.into(), json!({ "date": date, "name": words(&h["name"], NAME)?, "on": h["on"] != false, "from": from, "part": h["part"] == true }));
    }
    let mut days: Vec<Value> = out.into_iter().map(|(_, h)| h).collect();
    days.sort_by(|a, b| text(a, "date").cmp(text(b, "date")));
    Ok(Value::from(days))
}

/// The chosen days are the holidays of the estimate as well.
pub fn set_holidays(d: &mut Value, id: &str, days: &Value) -> Out<()> {
    need(d, id)?;
    let days = holidays(days)?;
    let on = days.as_array().into_iter().flatten().filter(|h| h["on"] == true).count() as i128 * 1_000_000;
    if let Some(p) = port_mut(d, id) {
        p["holidays"] = days;
        p["est"]["holidays"] = json!(dec_text(on));
        if dec(text(&p["est"], "worked")).is_some_and(|w| w > on) {
            p["est"]["worked"] = json!(dec_text(on));
        }
    }
    Ok(())
}

/// Whether `at` is one of the five times.
pub fn is_time(key: &str) -> bool {
    TIMES.contains(&key)
}
