//! A calculation: the document that is stored, and `Case`, the same thing in numbers for `calc`.
use crate::num::{self, DAY, dec};
use plugin_kit::serde_json::{Value, json};
use std::collections::BTreeMap;

pub const MOST_PORTS: usize = 20;
pub const MOST_RECORDS: usize = 500;
/// Longest time in port.
pub const MOST_DAYS: i64 = 400;
pub const WEEK: i64 = 7 * DAY;

/// Laytime terms, with the minutes of the week they leave out, from Monday 00:00.
pub const TERMS: &[(&str, &[(i64, i64)])] = &[
    ("shinc", &[]),
    ("sun", &[(6 * DAY, WEEK)]),
    ("sat12", &[(5 * DAY + 720, WEEK)]),
    ("sat12_mon8", &[(5 * DAY + 720, 480)]),
    ("satsun", &[(5 * DAY, WEEK)]),
    ("fri17", &[(4 * DAY + 1020, WEEK)]),
    ("satsun_mon8", &[(5 * DAY, 480)]),
    ("fri17_mon8", &[(4 * DAY + 1020, 480)]),
    ("fri", &[(4 * DAY, 5 * DAY)]),
    ("wed17_sat8", &[(2 * DAY + 1020, 5 * DAY + 480)]),
    ("fri15_sat2230", &[(4 * DAY + 900, 5 * DAY + 1350)]),
    ("cqd", &[]),
];

pub const BEGINS: &[&str] = &[
    "nor", "6h", "12h", "24h", "cal7", "cal8", "work7", "work730", "work8", "shift7", "shift8", "two", "or_work7", "or_work8", "or_work9", "or_6h", "or_12h",
];

pub const TIMES: &[&str] = &["arrived", "nor", "nor_ok", "start", "end"];

/// The two terms under which time counts all week.
pub fn counts_all(key: &str) -> bool {
    matches!(key, "shinc" | "cqd")
}

pub fn term(key: &str) -> Option<Value> {
    let (_, windows) = TERMS.iter().find(|(k, _)| *k == key)?;
    Some(json!({ "key": key, "name": "", "windows": windows, "holidays": !counts_all(key) }))
}

pub fn new_calc(currency: &str, port_name: &str) -> Value {
    json!({
        "name": "", "vessel": "", "voyage": "", "party": "", "role": "charterer", "cp_date": null, "currency": currency,
        "basis": "day", "show": "dhm", "round": "none", "once": true, "minute": "up",
        "cap": null, "agreed_dem": null, "agreed_des": null, "agreed_note": "", "note": "", "note_on": true, "clause": "",
        "tiers": [], "ports": [new_port("p1", "load", port_name)], "pools": []
    })
}

pub fn new_port(id: &str, kind: &str, name: &str) -> Value {
    json!({
        "id": id, "kind": kind, "name": name, "country": "", "tz": "", "cargo": "", "qty": null, "unit": "MT",
        "rate": null, "dem": null, "des": null, "half": true, "allowed": null,
        "term": term("shinc"), "uu": "none", "uu_pct": 0,
        "begin": "12h", "arrived": null, "nor": null, "nor_ok": null, "start": null, "end": null,
        "holidays": [], "est": { "rate": null, "by": "count", "const": "2.625", "holidays": "0", "worked": "0", "uncounted": "0", "margin": "0" },
        "pool": null, "note": "", "note_on": true, "records": [], "rows": []
    })
}

pub fn list<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v[key].as_array().map_or(&[], Vec::as_slice)
}

pub fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}

pub fn port<'a>(doc: &'a Value, id: &str) -> Option<&'a Value> {
    list(doc, "ports").iter().find(|p| p["id"] == id)
}

pub fn port_mut<'a>(doc: &'a mut Value, id: &str) -> Option<&'a mut Value> {
    doc["ports"].as_array_mut()?.iter_mut().find(|p| p["id"] == id)
}

/// The name, else vessel and voyage. Empty when there is none of them.
pub fn title(doc: &Value) -> String {
    let name = text(doc, "name");
    if name.is_empty() { format!("{} {}", text(doc, "vessel"), text(doc, "voyage")).trim().to_string() } else { name.to_string() }
}

/// Short ids that no part of the calculation has yet: `p3`, `r12`.
pub struct Ids(i64);

impl Ids {
    pub fn of(doc: &Value) -> Self {
        let n = |v: &Value| text(v, "id").get(1..).and_then(|n| n.parse::<i64>().ok()).unwrap_or(0);
        let ports = list(doc, "ports").iter().flat_map(|p| list(p, "records").iter().chain(list(p, "rows")).map(n).chain([n(p)]));
        Ids(ports.chain(list(doc, "pools").iter().map(n)).max().unwrap_or(0))
    }

    pub fn next(&mut self, letter: char) -> String {
        self.0 += 1;
        format!("{letter}{}", self.0)
    }
}

// ---------- in numbers

#[derive(Debug, Clone)]
pub struct Rec {
    pub id: String,
    pub kind: String,
    pub from: i64,
    pub to: i64,
    pub pct: i64,
    pub why: String,
}

/// A row of the timetable a person changed. Without `pct` it only cuts, or only says why.
#[derive(Debug, Clone)]
pub struct Own {
    pub id: String,
    pub from: i64,
    pub to: i64,
    pub pct: Option<i64>,
    pub why: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Est {
    pub rate: Option<i128>,
    pub by_const: bool,
    pub per_week: i128,
    pub holidays: i128,
    pub worked: i128,
    pub uncounted: i128,
    pub margin: i128,
}

#[derive(Debug, Clone)]
pub struct Port {
    pub id: String,
    pub qty: Option<i128>,
    pub rate: Option<i128>,
    pub dem: Option<i128>,
    pub des: Option<i128>,
    /// Allowed minutes typed by hand.
    pub hand: Option<i64>,
    pub key: String,
    pub windows: Vec<(i64, i64)>,
    pub skips_holidays: bool,
    /// How much of the work in left-out time counts.
    pub uu: i64,
    pub begin: String,
    pub arrived: Option<i64>,
    pub nor: Option<i64>,
    pub start: Option<i64>,
    pub end: Option<i64>,
    /// The chosen holidays by day.
    pub holidays: BTreeMap<i64, String>,
    pub est: Est,
    pub pool: Option<String>,
    pub records: Vec<Rec>,
    pub own: Vec<Own>,
}

#[derive(Debug, Clone)]
pub struct Pool {
    pub id: String,
    pub reversible: bool,
    pub dem: Option<i128>,
    pub des: Option<i128>,
}

#[derive(Debug, Clone)]
pub struct Tier {
    pub days: Option<i128>,
    pub dem: Option<i128>,
    pub des: Option<i128>,
}

#[derive(Debug, Clone)]
pub struct Case {
    pub once: bool,
    pub round: String,
    pub minute: String,
    pub digits: u32,
    pub cap: Option<i128>,
    /// Demurrage is above zero, despatch below.
    pub agreed: Option<i128>,
    pub tiers: Vec<Tier>,
    pub ports: Vec<Port>,
    pub pools: Vec<Pool>,
}

fn number(v: &Value, key: &str) -> Option<i128> {
    v[key].as_str().and_then(dec)
}

fn time(v: &Value, key: &str) -> Option<i64> {
    v[key].as_str().and_then(num::at)
}

fn string(v: &Value, key: &str) -> String {
    text(v, key).to_string()
}

/// Despatch is half of the demurrage rate while `half` is on.
fn rates(v: &Value) -> (Option<i128>, Option<i128>) {
    let dem = number(v, "dem");
    (dem, if v["half"] == true { dem.map(|d| d / 2) } else { number(v, "des") })
}

pub fn uu(port: &Value) -> i64 {
    match text(port, "uu") {
        "all" => 100,
        "half" => 50,
        "own" => port["uu_pct"].as_i64().unwrap_or(0),
        _ => 0,
    }
}

pub fn windows(v: &Value) -> Vec<(i64, i64)> {
    list(v, "windows").iter().filter_map(|w| Some((w[0].as_i64()?, w[1].as_i64()?))).collect()
}

impl Port {
    fn of(p: &Value) -> Self {
        let (dem, des) = rates(p);
        let e = &p["est"];
        let zero = |key: &str| number(e, key).unwrap_or(0);
        Port {
            id: string(p, "id"),
            qty: number(p, "qty"),
            rate: number(p, "rate").filter(|r| *r > 0),
            dem,
            des,
            hand: p["allowed"].as_i64(),
            key: string(&p["term"], "key"),
            windows: windows(&p["term"]),
            skips_holidays: p["term"]["holidays"] == true,
            uu: uu(p),
            begin: string(p, "begin"),
            arrived: time(p, "arrived"),
            nor: time(p, "nor"),
            start: time(p, "start"),
            end: time(p, "end"),
            holidays: list(p, "holidays").iter().filter(|h| h["on"] == true).filter_map(|h| Some((num::day_of(text(h, "date"))?, string(h, "name")))).collect(),
            est: Est {
                rate: number(e, "rate").filter(|r| *r > 0),
                by_const: e["by"] == "const",
                per_week: zero("const"),
                holidays: zero("holidays"),
                worked: zero("worked"),
                uncounted: zero("uncounted"),
                margin: zero("margin"),
            },
            pool: p["pool"].as_str().map(String::from),
            records: list(p, "records")
                .iter()
                .filter_map(|r| Some(Rec { id: string(r, "id"), kind: string(r, "kind"), from: time(r, "from")?, to: time(r, "to")?, pct: r["pct"].as_i64()?, why: string(r, "why") }))
                .collect(),
            own: list(p, "rows")
                .iter()
                .filter_map(|r| Some(Own { id: string(r, "id"), from: time(r, "from")?, to: time(r, "to")?, pct: r["pct"].as_i64(), why: r["why"].as_str().map(String::from) }))
                .collect(),
        }
    }
}

impl Case {
    pub fn of(doc: &Value) -> Self {
        let agreed = number(doc, "agreed_dem").or_else(|| number(doc, "agreed_des").map(|n| -n));
        Case {
            once: doc["once"] != false,
            round: string(doc, "round"),
            minute: string(doc, "minute"),
            digits: num::digits(text(doc, "currency")),
            cap: number(doc, "cap"),
            agreed,
            tiers: list(doc, "tiers").iter().map(|t| Tier { days: number(t, "days"), dem: number(t, "dem"), des: number(t, "des") }).collect(),
            ports: list(doc, "ports").iter().map(Port::of).collect(),
            pools: list(doc, "pools")
                .iter()
                .map(|p| {
                    let (dem, des) = rates(p);
                    Pool { id: string(p, "id"), reversible: p["way"] == "reversible", dem, des }
                })
                .collect(),
        }
    }
}
