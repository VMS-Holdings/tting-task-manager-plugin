//! What a sheet may hold: every cell with its limits, and what a new row starts as.
use crate::clock;
use plugin_kit::rpc::{Out, user};
use plugin_kit::serde_json::{Map, Value, json};

pub enum Shape {
    /// A number that may be left blank.
    Num(f64, f64),
    /// A number that is 0 when it is left blank.
    Zero(f64, f64),
    Speed,
    Text(usize),
    /// The name of a fuel. It is a name in paths too.
    Fuel,
    Flag,
    Pick(&'static [&'static str]),
    Maybe(&'static [&'static str]),
    Money,
    /// UTC milliseconds, written as the local time of the port.
    Time,
    /// The id of another row, or null.
    Row,
    Points,
    Is(&'static [(&'static str, &'static Shape)]),
    /// An object that may be missing.
    May(&'static [(&'static str, &'static Shape)]),
    List(&'static Shape, usize),
    /// By name: a value of null takes the name away.
    By(&'static Shape, usize),
    /// The server keeps it.
    Kept,
}
use Shape::*;

const BIG: f64 = 1e12;
const AMOUNT: &Shape = &Num(-BIG, BIG);
const PRICE: &Shape = &Num(0.0, 1e9);
const TONS: &Shape = &Num(0.0, 1e9);
const PERCENT: &Shape = &Zero(0.0, 100.0);
const DAYS: &Shape = &Zero(0.0, 9999.0);
const MILES: &Shape = &Num(0.0, 1e5);
const BURN: &Shape = &Num(0.0, 999.0);
const NAME: &Shape = &Text(80);
const LONG: &Shape = &Text(4000);
const LOT: &Shape = &Is(&[("qty", &Zero(0.0, 1e6)), ("price", PRICE)]);
const LOTS: &Shape = &By(LOT, 12);
const ROB: &Shape = &By(&Num(0.0, 1e6), 12);

const MAIN: &Shape = &Is(&[("fuel", &Fuel), ("ballast", BURN), ("laden", BURN), ("idle", BURN), ("work", BURN)]);
const AUX: &Shape = &Is(&[("fuel", &Fuel), ("sea", BURN), ("idle", BURN), ("work", BURN)]);
const SET: &Shape = &Is(&[("id", &Kept), ("name", &Text(40)), ("ballast", &Speed), ("laden", &Speed), ("main", MAIN), ("main_zone", MAIN), ("aux", AUX), ("aux_zone", AUX)]);
pub const VESSEL: &Shape = &Is(&[
    ("id", &Kept),
    ("name", NAME),
    ("dwt", &Num(0.0, 1e6)),
    ("draft", &Num(0.0, 40.0)),
    ("tpc", &Num(0.0, 1000.0)),
    ("built", &Num(1900.0, 2100.0)),
    ("type", NAME),
    ("grain", &Num(0.0, 1e7)),
    ("bale", &Num(0.0, 1e7)),
    ("gt", &Num(0.0, 1e6)),
    ("suez", &Num(0.0, 1e6)),
    ("panama", &Num(0.0, 1e6)),
    ("sets", &List(SET, 5)),
]);

const SPLIT: &Shape = &Is(&[("id", &Kept), ("leg", &Kept), ("qty", &Zero(0.0, 1e9))]);
const LINER_BY: &Shape = &Pick(&["sum", "mt"]);
const TERMS: &Shape = &May(&[
    ("account", NAME), ("rate", PRICE), ("total", PRICE), ("address", PERCENT), ("broker", PERCENT), ("tax", PERCENT),
    ("liner", &Money), ("liner_by", LINER_BY), ("dem", &Money), ("des", &Money),
]);
const CARGO: &Shape = &Is(&[
    ("id", &Kept), ("account", NAME), ("name", NAME), ("load", NAME), ("discharge", NAME), ("qty", TONS), ("unit", &Text(12)), ("terms_text", &Text(400)),
    ("rate", PRICE), ("total", PRICE), ("address", PERCENT), ("broker", PERCENT), ("tax", PERCENT),
    ("liner", &Money), ("liner_by", LINER_BY), ("dem", &Money), ("des", &Money),
    ("leg_load", &Row), ("leg_discharge", &Row), ("splits", &List(SPLIT, 30)), ("fixed", &Flag), ("out", TERMS),
]);

const ITEM: &Shape = &Is(&[("id", &Kept), ("name", NAME), ("amount", &Money)]);
const TOLL_STEP: &Shape = &Is(&[("id", &Kept), ("to", TONS), ("rate", PRICE)]);
pub const TOLL: &Shape = &May(&[("steps", &List(TOLL_STEP, 12)), ("tons", TONS), ("sdr", &Num(0.0, 1e6)), ("extra", AMOUNT)]);
const CHARGE: &Shape = &Is(&[("mode", &Pick(&["one", "items"])), ("one", &Money), ("items", &List(ITEM, 30)), ("agent", NAME), ("note", &Text(1000)), ("toll", TOLL)]);
const FINAL: &Shape = &Is(&[("amount", &Money), ("state", &Maybe(&["done", "none"]))]);
const RECORD: &Shape = &May(&[
    ("arrived", &Time), ("sailed", &Time), ("rob_in", ROB), ("rob_out", ROB), ("took", LOTS), ("miles", MILES), ("zone_miles", MILES), ("idle", &Num(0.0, 9999.0)),
    ("charge", FINAL), ("dem", FINAL), ("des", FINAL), ("skip", &Is(&[("rob_in", &Flag), ("rob_out", &Flag)])),
]);
pub const LEG_TYPES: &[&str] = &["start", "load", "discharge", "bunker", "canal", "pass"];
const LAYTIME: &Shape = &Is(&[("id", &Kept), ("name", NAME), ("kind", &Text(20)), ("amount", &Money)]);
const LEG: &Shape = &Is(&[
    ("id", &Kept), ("type", &Pick(LEG_TYPES)), ("port", NAME), ("tz", &Text(60)), ("zone_port", &Flag),
    ("miles", MILES), ("zone_miles", MILES), ("by", &Maybe(&["hand", "past", "guess", "route"])), ("via", &Points), ("weather", PERCENT),
    ("set", &Row), ("speed", &Num(0.1, 40.0)), ("rate", PRICE), ("idle", DAYS), ("work", &Num(0.0, 9999.0)), ("group", &Kept),
    ("dem", &Money), ("des", &Money), ("charge", CHARGE), ("supply_in", LOTS), ("supply_out", LOTS), ("laytime", &List(LAYTIME, 50)), ("record", RECORD),
]);

const STEP: &Shape = &Is(&[("id", &Kept), ("days", &Num(0.0, 9999.0)), ("until", &Time), ("rate", PRICE)]);
const TC: &Shape = &May(&[
    ("before", DAYS), ("after", DAYS), ("before_zone", DAYS), ("after_zone", DAYS), ("days", DAYS), ("account", NAME), ("steps", &List(STEP, 6)),
    ("address", PERCENT), ("broker", PERCENT), ("bonus", &Money), ("hold", &Money), ("comms", &Money), ("delivery", NAME), ("redelivery", NAME),
]);
const LIMIT: &Shape = &Is(&[("id", &Kept), ("leg", &Row), ("draft", &Num(0.0, 200.0)), ("unit", &Pick(&["m", "ft"]))]);
pub const LOADABLE: &Shape = &Is(&[
    ("sf", &Num(0.0, 1000.0)), ("sf_unit", &Pick(&["m3", "cbf"])), ("space", &Pick(&["grain", "bale"])), ("fuel", TONS), ("water", TONS), ("constants", TONS), ("other", TONS),
    ("limits", &List(LIMIT, 10)),
]);
const OTHER: &Shape = &Is(&[("id", &Kept), ("name", NAME), ("amount", &Money), ("side", &Pick(&["in", "out"]))]);
const RATE: &Shape = &Is(&[("rate", &Num(0.0, 1e9)), ("date", &Text(10)), ("by", &Pick(&["hand", "day"]))]);
pub const BODY: &Shape = &Is(&[
    ("currency", &Kept),
    ("rates", &By(RATE, 6)),
    ("start", &Time),
    ("vessel", VESSEL),
    ("set", &Row),
    ("margin_sea", &Zero(0.0, 99.0)),
    ("margin_port", &Zero(0.0, 99.0)),
    ("hire", PRICE),
    ("hire_comm", &Zero(0.0, 99.999)),
    ("lock", &May(&[("what", &Pick(&["profit", "daily"])), ("value", AMOUNT)])),
    ("canals", &Is(&[("suez", &Flag), ("panama", &Flag), ("kiel", &Flag)])),
    ("zones", &Is(&[("north_sea", &Flag), ("baltic", &Flag), ("north_america", &Flag), ("us_caribbean", &Flag), ("mediterranean", &Flag)])),
    ("route", &Pick(&["plain", "less", "least", "cheap"])),
    ("cargo", &List(CARGO, 10)),
    ("legs", &List(LEG, 30)),
    ("prices", &By(PRICE, 12)),
    ("stock", &Is(&[("use", &Flag), ("how", &Pick(&crate::fuel::WAYS)), ("start", LOTS)])),
    ("comms", &Is(&[("by", &Pick(&["sum", "month", "calendar"])), ("amount", &Money)])),
    ("hold", &Money),
    ("ballast_bonus", &Money),
    ("routing", &Money),
    ("emission", &Money),
    ("other", &List(OTHER, 30)),
    ("tc", TC),
    ("loadable", LOADABLE),
    ("note", LONG),
    ("note_on_paper", &Flag),
    ("reason", LONG),
]);
pub const OFFHIRE: &Shape =
    &Is(&[("where", &Pick(&["port", "sea"])), ("leg", &Row), ("reason", &Text(400)), ("from", &Time), ("to", &Time), ("pct", &Num(0.0, 100.0)), ("fuel", &Money), ("extra", &Money)]);

/// The shape at a path, and whether null takes the name away there.
pub fn at(root: &'static Shape, path: &str) -> Option<(&'static Shape, bool)> {
    path.split('/').try_fold((root, false), |(s, _), k| match s {
        Is(f) | May(f) => f.iter().find(|(name, _)| *name == k).map(|(_, s)| (*s, false)),
        List(row, _) => Some((*row, false)),
        By(v, _) => (!k.is_empty() && k.chars().count() <= 20).then_some((*v, true)),
        _ => None,
    })
}

/// What an empty cell holds.
pub fn blank(s: &Shape) -> Value {
    match s {
        Zero(..) => json!(0),
        Text(_) | Fuel => json!(""),
        Flag => json!(false),
        Pick(of) => json!(of[0]),
        Points | List(..) => json!([]),
        By(..) => json!({}),
        Is(f) => Value::Object(f.iter().map(|(k, s)| (k.to_string(), blank(s))).collect()),
        _ => Value::Null,
    }
}

/// How a time the person wrote was read.
pub struct Reading<'a> {
    pub tz: &'a str,
    pub notes: Vec<Value>,
}

fn number(v: &Value) -> Out<f64> {
    let read = v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().replace(',', "").parse().ok()));
    read.filter(|x| x.is_finite()).ok_or_else(|| user("bad.number"))
}

fn within(v: &Value, lo: f64, hi: f64) -> Out<Value> {
    let x = number(v)?;
    if x < lo || x > hi {
        return Err(user("bad.range"));
    }
    Ok(if v.is_number() { v.clone() } else { json!(x) })
}

/// The value as the sheet keeps it, or why it cannot. Missing names of an object get what an empty cell holds.
pub fn clean(s: &Shape, v: &Value, r: &mut Reading) -> Out<Value> {
    let blank_text = v.as_str().is_some_and(|t| t.trim().is_empty());
    Ok(match s {
        Num(..) | Time if v.is_null() || blank_text => Value::Null,
        Num(lo, hi) => within(v, *lo, *hi)?,
        Zero(..) if v.is_null() || blank_text => json!(0),
        Zero(lo, hi) => within(v, *lo, *hi)?,
        Speed if v.is_null() => Value::Null,
        Speed => {
            let x = number(v).map_err(|_| user("bad.speed"))?;
            if x <= 0.0 || x > 40.0 {
                return Err(user("bad.speed"));
            }
            json!(x)
        }
        Text(most) => {
            let t = v.as_str().map(String::from).or_else(|| v.as_f64().map(|x| x.to_string())).unwrap_or_default();
            if t.chars().count() > *most {
                return Err(user("error.too_many"));
            }
            json!(if *most > 400 { t } else { t.trim().to_string() })
        }
        Fuel => json!(v.as_str().unwrap_or_default().replace('/', " ").trim().chars().take(20).collect::<String>()),
        Flag => json!(v.as_bool().unwrap_or(false)),
        Pick(of) => json!(of.iter().find(|p| v == **p).ok_or_else(|| user("bad.path"))?),
        Maybe(_) if v.is_null() => Value::Null,
        Maybe(of) => json!(of.iter().find(|p| v == **p).ok_or_else(|| user("bad.path"))?),
        Money if v.is_null() || (v.is_object() && v["v"].is_null()) => Value::Null,
        Money => {
            let (amount, cur) = if v.is_object() { (&v["v"], v["cur"].as_str().filter(|c| !c.is_empty())) } else { (v, None) };
            json!({ "v": within(amount, -BIG, BIG)?, "cur": cur.map(currency).transpose()? })
        }
        Time if v.is_i64() || v.is_u64() || v.is_f64() => json!(v.as_f64().unwrap_or(0.0).round() as i64),
        Time => {
            let (at, note) = clock::read(v.as_str().unwrap_or_default(), r.tz).ok_or_else(|| user("bad.number"))?;
            r.notes.extend(note.map(|key| json!({ "key": key, "vars": {} })));
            json!(at)
        }
        Row => json!(v.as_str().filter(|t| !t.is_empty() && t.len() <= 40)),
        Points => {
            let ok = |p: &Value| p[0].as_f64().is_some_and(|y| y.abs() <= 90.0) && p[1].as_f64().is_some_and(|x| x.abs() <= 180.0);
            let all = v.as_array().filter(|a| a.len() <= 30 && a.iter().all(ok)).ok_or_else(|| user("bad.range"))?;
            json!(all.iter().map(|p| json!([p[0], p[1]])).collect::<Vec<_>>())
        }
        May(_) if v.is_null() => Value::Null,
        Is(f) | May(f) => {
            let given = v.as_object().ok_or_else(|| user("bad.path"))?;
            if given.keys().any(|k| f.iter().all(|(name, _)| name != k)) {
                return Err(user("bad.path"));
            }
            let mut o = Map::new();
            for (k, s) in *f {
                o.insert(k.to_string(), given.get(*k).map_or_else(|| Ok(blank(s)), |v| clean(s, v, r))?);
            }
            Value::Object(o)
        }
        List(row, most) => {
            let all = v.as_array().ok_or_else(|| user("bad.path"))?;
            if all.len() > *most {
                return Err(user("error.too_many"));
            }
            let mut out: Vec<Value> = all.iter().map(|v| clean(row, v, r)).collect::<Out<_>>()?;
            for i in 0..out.len() {
                if !(out[i]["id"].is_string() || out[i]["id"].is_number()) || out[..i].iter().any(|o| o["id"] == out[i]["id"]) {
                    out[i]["id"] = json!(new_id("r"));
                }
            }
            json!(out)
        }
        By(row, most) => {
            let given = v.as_object().ok_or_else(|| user("bad.path"))?;
            if given.len() > *most {
                return Err(user("error.too_many"));
            }
            let kept = given.iter().filter(|(k, v)| !v.is_null() && !k.contains('/') && !k.is_empty());
            Value::Object(kept.map(|(k, v)| Ok((k.clone(), clean(row, v, r)?))).collect::<Out<_>>()?)
        }
        Kept => v.clone(),
    })
}

/// Three letters, upper case.
pub fn currency(c: &str) -> Out<String> {
    let c = c.trim().to_uppercase();
    if c.len() == 3 && c.bytes().all(|b| b.is_ascii_uppercase()) { Ok(c) } else { Err(user("bad.no_currency")) }
}

/// Never one a sheet had before, so that a row taken back does not meet another with its id.
pub fn new_id(prefix: &str) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let mut x = (plugin_kit::now_ms() as u64) * 4096 + SEQ.fetch_add(1, Ordering::Relaxed) % 4096;
    let mut out = vec![];
    while x > 0 {
        out.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(x % 36) as usize]);
        x /= 36;
    }
    out.reverse();
    format!("{prefix}{}", String::from_utf8(out).unwrap_or_default())
}

pub fn blank_row(list: &str) -> Option<(&'static str, Value)> {
    let make = |prefix: &'static str, s: &Shape, more: Value| {
        let mut row = blank(s);
        more.as_object().into_iter().flatten().for_each(|(k, v)| row[k] = v.clone());
        Some((prefix, row))
    };
    match list {
        "cargo" => make("c", CARGO, json!({ "unit": "MT" })),
        "legs" => make("l", LEG, json!({ "type": "pass" })),
        "other" => make("o", OTHER, json!({ "side": "out" })),
        "sets" => make("s", SET, json!({})),
        "steps" => make("t", STEP, json!({})),
        "limits" => make("x", LIMIT, json!({})),
        "charge_items" => make("i", ITEM, json!({})),
        "splits" => make("p", SPLIT, json!({})),
        _ => None,
    }
}

/// Where the rows of a list are in the body.
pub fn list_path(list: &str, leg: &str) -> Option<String> {
    Some(match list {
        "cargo" | "legs" | "other" => list.into(),
        "sets" => "vessel/sets".into(),
        "steps" => "tc/steps".into(),
        "limits" => "loadable/limits".into(),
        "charge_items" => format!("legs/{leg}/charge/items"),
        _ => return None,
    })
}

pub fn blank_record() -> Value {
    let Some((May(f), _)) = at(BODY, "legs/x/record") else { return Value::Null };
    Value::Object(f.iter().map(|(k, s)| (k.to_string(), blank(s))).collect())
}

pub fn blank_terms() -> Value {
    let May(f) = TERMS else { return Value::Null };
    Value::Object(f.iter().map(|(k, s)| (k.to_string(), blank(s))).collect())
}

pub fn blank_vessel(set_name: &str) -> Value {
    let mut v = blank(VESSEL);
    let mut set = blank(SET);
    set["id"] = json!("s1");
    set["name"] = json!(set_name);
    for (table, fuel) in [("main", "VLSFO"), ("aux", "MGO")] {
        set[table]["fuel"] = json!(fuel);
    }
    v["sets"] = json!([set]);
    v
}

/// A new sheet of a kind.
pub fn blank_body(kind: &str, currency: &str, set_name: &str) -> Value {
    let mut b = blank(BODY);
    let (_, mut start) = blank_row("legs").expect("legs have rows");
    start["id"] = json!("l1");
    start["type"] = json!("start");
    b["currency"] = json!(currency);
    b["vessel"] = blank_vessel(set_name);
    b["set"] = json!("s1");
    b["legs"] = json!([start]);
    b["canals"] = json!({ "suez": true, "panama": true, "kiel": false });
    b["zones"].as_object_mut().into_iter().flatten().for_each(|(_, v)| *v = json!(true));
    b["comms"]["by"] = json!("month");
    b["note_on_paper"] = json!(true);
    if kind == "tc" {
        b["tc"] = blank_tc();
    }
    b
}

pub fn blank_tc() -> Value {
    let May(f) = TC else { return Value::Null };
    let mut tc = Value::Object(f.iter().map(|(k, s)| (k.to_string(), blank(s))).collect());
    let (_, mut step) = blank_row("steps").expect("steps have rows");
    step["id"] = json!("t1");
    tc["steps"] = json!([step]);
    tc
}
