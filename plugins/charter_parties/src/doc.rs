//! The terms of a charter as they are stored: which fields there are, what fits in each, and how a changed one is found by its name.
use crate::clock;
use crate::num;
use plugin_kit::serde_json::{Map, Value, json};

pub const NAME: usize = 120;
pub const NOTE: usize = 8_000;
pub const SOURCE: usize = 40_000;
pub const TOLS: &[&str] = &["MOLOO", "MOLCO", "MOO", "MCO", "LOO", "LCO", "NOOPT", "MNMX", "MNMXO", "MNMXC"];
/// The largest amount or quantity a person can write.
const TOP: i64 = 999_999_999_999;

/// What fits in a field. Everything that comes in goes through `clean`, whoever sends it.
pub enum Ty {
    Text(usize),
    Date,
    Stamp,
    /// A day alone is the end of that day.
    StampEnd,
    Num { min: i64, max: i64, places: usize },
    Int(i64, i64),
    Bool(bool),
    /// One of these; the first is what a new charter has.
    One(&'static [&'static str]),
    /// One of these or nothing.
    Maybe(&'static [&'static str]),
    Currency,
    Zone,
    Cycle,
    /// `first`, `last` or a day.
    When,
    /// Written by the plugin itself when an option is exercised, to take it back.
    Kept,
    Obj(&'static [Field]),
    Rows(&'static [Field], usize),
    /// Kinds of fuel with a quantity.
    Fuels,
}

pub struct Field(pub &'static str, pub Ty);

const RATE: Ty = Ty::Num { min: 0, max: TOP, places: 4 };
const QTY: Ty = Ty::Num { min: 0, max: TOP, places: 3 };
const SIGNED: Ty = Ty::Num { min: -TOP, max: TOP, places: 4 };
const PCT: Ty = Ty::Num { min: 0, max: 100, places: 4 };
const DAYS: Ty = Ty::Num { min: 0, max: 3650, places: 4 };
const HOURS: Ty = Ty::Num { min: 0, max: 100_000, places: 4 };

const LAYCAN: &[Field] = &[Field("from", Ty::Stamp), Field("to", Ty::StampEnd), Field("firm", Ty::Bool(false)), Field("narrow_from", Ty::Stamp), Field("narrow_to", Ty::StampEnd)];
const PORT: &[Field] =
    &[Field("port", Ty::Text(NAME)), Field("tz", Ty::Zone), Field("est", Ty::Stamp), Field("proj", Ty::Stamp), Field("act", Ty::Stamp), Field("note", Ty::Text(NOTE))];
const COMM: &[Field] = &[
    Field("name", Ty::Text(NAME)), Field("address", Ty::Bool(false)), Field("rate", RATE), Field("unit", Ty::Maybe(&["pct", "day", "lump"])), Field("how", Ty::One(&["deduct", "apart"])),
    Field("from", Ty::Stamp), Field("to", Ty::Stamp), Field("note", Ty::Text(NOTE)),
];
const PERIOD: &[Field] = &[
    Field("min", DAYS), Field("min_unit", Ty::One(&["month", "day"])), Field("max", DAYS), Field("max_unit", Ty::One(&["month", "day"])), Field("less", DAYS), Field("more", DAYS),
    Field("first", Ty::Stamp), Field("first_lock", Ty::Bool(false)), Field("last", Ty::Stamp), Field("last_lock", Ty::Bool(false)), Field("basis", Ty::One(&["max", "min", "min_net", "mid", "custom", "option"])),
    Field("basis_days", DAYS),
];
const HIRE: &[Field] = &[
    Field("rate", RATE), Field("unit", Ty::One(&["day", "month"])), Field("from", Ty::Stamp), Field("to", Ty::Stamp), Field("own_from", Ty::Bool(false)), Field("own_to", Ty::Bool(false)),
    Field("note", Ty::Text(NOTE)), Field("ext", Ty::Maybe(&[])),
];
const EXTRA: &[Field] = &[
    Field("name", Ty::Text(NAME)), Field("unit", Ty::One(&["lump", "per30", "average", "month"])), Field("amount", SIGNED), Field("comm", Ty::Bool(false)), Field("from", Ty::Stamp),
    Field("to", Ty::Stamp), Field("on", Ty::When), Field("note", Ty::Text(NOTE)),
];
const FUEL: &[Field] =
    &[Field("name", Ty::Text(NAME)), Field("del_est", QTY), Field("del_act", QTY), Field("red_est", QTY), Field("red_act", QTY), Field("del_price", RATE), Field("red_price", RATE)];
const SEA: &[Field] = &[Field("speed", Ty::Num { min: 0, max: 40, places: 2 }), Field("state", Ty::One(&["ballast", "laden"])), Field("fuels", Ty::Fuels)];
const STAY: &[Field] = &[Field("what", Ty::One(&["load", "discharge", "idle_on", "idle_off"])), Field("fuels", Ty::Fuels)];
const LIMITS: &[Field] =
    &[Field("wind", Ty::Num { min: 0, max: 12, places: 0 }), Field("wave", Ty::Num { min: 0, max: 9, places: 0 }), Field("swell", Ty::Num { min: 0, max: 9, places: 0 })];
const FOLLOW: &[Field] = &[Field("delivery", Ty::One(&["est", "off", "act"])), Field("redelivery", Ty::One(&["est", "off", "act"]))];
const NOTICE: &[Field] = &[
    Field("at", Ty::One(&["redelivery", "delivery"])), Field("days", Ty::Int(0, 365)), Field("date", Ty::Date), Field("name", Ty::Text(NAME)), Field("send", Ty::Bool(true)), Field("sent", Ty::Date),
];
const EXT: &[Field] = &[
    Field("n", Ty::Num { min: 0, max: 3650, places: 6 }), Field("unit", Ty::One(&["month", "day"])), Field("rate", RATE), Field("rate_unit", Ty::One(&["day", "month"])), Field("start", Ty::Stamp),
    Field("end", Ty::Stamp), Field("own_start", Ty::Bool(false)), Field("own_end", Ty::Bool(false)), Field("deadline", Ty::Date), Field("remind", Ty::Num { min: 0, max: 365, places: 0 }), Field("note", Ty::Text(NOTE)),
    Field("state", Ty::One(&["open", "used", "declined"])), Field("told", Ty::Date), Field("kept", Ty::Kept),
];
const BUY: &[Field] = &[
    Field("what", Ty::One(&["right", "duty", "other"])), Field("deadline", Ty::Date), Field("price_date", Ty::Date), Field("price", RATE), Field("currency", Ty::Currency), Field("told", Ty::Date),
    Field("remind", Ty::Num { min: 0, max: 365, places: 0 }), Field("note", Ty::Text(NOTE)), Field("state", Ty::One(&["open", "used", "declined"])),
];
const CALL: &[Field] = &[
    Field("way", Ty::One(&["load", "dis"])), Field("port", Ty::Text(NAME)), Field("berth", Ty::Text(NAME)), Field("cargo", Ty::Text(NAME)), Field("qty", QTY), Field("rate", RATE),
    Field("terms", Ty::Text(NAME)), Field("turn", HOURS),
];
const FREIGHT: &[Field] = &[
    Field("load", Ty::Text(1000)), Field("dis", Ty::Text(1000)), Field("cargo", Ty::Text(NAME)), Field("unit", Ty::One(&["ton", "lump", "day"])), Field("rate", RATE), Field("note", Ty::Text(NOTE)),
];
const SUR: &[Field] = &[
    Field("what", Ty::One(&["other", "deadfreight", "overage", "bunker", "port"])), Field("name", Ty::Text(NAME)), Field("unit", Ty::One(&["lump", "pct", "ton"])), Field("amount", SIGNED),
    Field("note", Ty::Text(NOTE)),
];
const DEM: &[Field] = &[
    Field("load_dem", RATE), Field("load_des", RATE), Field("dis_dem", RATE), Field("dis_des", RATE), Field("per", Ty::One(&["day", "hour"])), Field("load_hours", HOURS), Field("dis_hours", HOURS),
    Field("reversible", Ty::Bool(false)),
];
const CLAIM: &[Field] = &[Field("who", Ty::Text(NAME)), Field("days", Ty::Int(0, 3650)), Field("from", Ty::Text(NAME))];
const NAMED: &[Field] = &[Field("name", Ty::Text(NAME))];
const NOM: &[Field] =
    &[Field("name", Ty::Text(NAME)), Field("due", Ty::Int(-365, 365)), Field("start", Ty::Int(-365, 365)), Field("important", Ty::Bool(false)), Field("note", Ty::Text(NOTE))];

const ALL: &[Field] = &[
    Field("vessel", Ty::Text(NAME)), Field("party", Ty::Text(NAME)), Field("cp_date", Ty::Date), Field("form", Ty::Text(NAME)), Field("place", Ty::Text(NAME)), Field("currency", Ty::Currency),
    Field("coordinator", Ty::Text(NAME)), Field("area", Ty::Text(NAME)), Field("ref", Ty::Text(NAME)), Field("voyage", Ty::Text(NAME)), Field("pay_terms", Ty::Text(NOTE)), Field("invoice_pct", PCT),
    Field("note", Ty::Text(NOTE)), Field("handover", Ty::Text(NOTE)), Field("source", Ty::Text(SOURCE)), Field("laycan", Ty::Obj(LAYCAN)), Field("comms", Ty::Rows(COMM, 20)),
];
const TC: &[Field] = &[
    Field("delivery", Ty::Obj(PORT)), Field("redelivery", Ty::Obj(PORT)), Field("period", Ty::Obj(PERIOD)), Field("cycle", Ty::Cycle), Field("natural", Ty::Bool(false)), Field("advance", Ty::Bool(true)),
    Field("offhire_days", DAYS), Field("hire", Ty::Rows(HIRE, 40)), Field("extras", Ty::Rows(EXTRA, 30)), Field("fuels", Ty::Rows(FUEL, 8)), Field("fuel_in_hire", Ty::Bool(true)),
    Field("sea", Ty::Rows(SEA, 20)), Field("stay", Ty::Rows(STAY, 20)), Field("limits", Ty::Obj(LIMITS)), Field("follow", Ty::Obj(FOLLOW)), Field("notices", Ty::Rows(NOTICE, 100)),
    Field("extensions", Ty::Rows(EXT, 40)), Field("purchases", Ty::Rows(BUY, 40)),
];
const CARGO: &[Field] = &[
    Field("cargo", Ty::Text(NAME)), Field("qty", QTY), Field("unit", Ty::Text(12)), Field("tol_pct", PCT), Field("tol", Ty::One(TOLS)), Field("min", QTY), Field("max", QTY), Field("ports", Ty::Rows(CALL, 40)),
    Field("options", Ty::Rows(CALL, 40)), Field("freight", Ty::Rows(FREIGHT, 40)), Field("surcharges", Ty::Rows(SUR, 40)), Field("dem", Ty::Obj(DEM)), Field("claims", Ty::Rows(CLAIM, 40)),
    Field("vessel_type", Ty::Text(NAME)), Field("nominated", Ty::Text(NAME)), Field("draft", Ty::Num { min: 0, max: 100, places: 3 }), Field("min_invoice", QTY), Field("destination", Ty::Text(NAME)),
    Field("supplier", Ty::Text(NAME)), Field("receiver", Ty::Text(NAME)), Field("stowage", Ty::Num { min: 0, max: 100, places: 4 }),
];
const VOYAGE: &[Field] = &[Field("use_coa", Ty::Bool(false))];
const COA: &[Field] = &[
    Field("start", Ty::Date), Field("end", Ty::Date), Field("firm", Ty::Num { min: 0, max: 200, places: 0 }), Field("optional", Ty::Num { min: 0, max: 200, places: 0 }), Field("per_lifting", QTY),
    Field("cargoes", Ty::Rows(NAMED, 40)), Field("ship_types", Ty::Rows(NAMED, 40)), Field("noms", Ty::Rows(NOM, 40)), Field("template", Ty::Int(1, i64::MAX)),
];

/// The fields of a kind of charter, in their order on the screen.
pub fn fields(kind: &str) -> impl Iterator<Item = &'static Field> {
    let own: [&[Field]; 2] = match kind {
        "tc" => [TC, &[]],
        "voyage" => [CARGO, VOYAGE],
        _ => [CARGO, COA],
    };
    ALL.iter().chain(own[0]).chain(own[1])
}

pub fn field(kind: &str, name: &str) -> Option<&'static Ty> {
    fields(kind).find(|f| f.0 == name).map(|f| &f.1)
}

/// A field that does not fit: its name and the key of what to say about it.
#[derive(Debug, Clone, PartialEq)]
pub struct Bad {
    pub at: String,
    pub key: &'static str,
}

impl Bad {
    pub fn new(at: impl Into<String>, key: &'static str) -> Self {
        Bad { at: at.into(), key }
    }

    pub fn json(&self) -> Value {
        json!({ "at": self.at, "key": self.key })
    }
}

/// What the person or the model wrote, as it is stored. Numbers become decimal text. What does not fit is told and left empty.
pub fn clean(ty: &Ty, v: &Value, at: &str, bad: &mut Vec<Bad>) -> Value {
    let word = match v {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    };
    let mut fail = |key: &'static str| {
        bad.push(Bad::new(at, key));
        Value::Null
    };
    match ty {
        Ty::Text(max) => {
            let text: String = word.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect();
            if text.chars().count() > *max {
                fail("long");
                return json!(text.chars().take(*max).collect::<String>());
            }
            json!(text)
        }
        Ty::Bool(first) => json!(v.as_bool().unwrap_or(*first)),
        Ty::One(all) => all.iter().find(|x| **x == word).map_or_else(|| json!(all[0]), |x| json!(x)),
        // The id of an exercised option is no word of a list.
        Ty::Maybe([]) => if id_fits(&word) { json!(word) } else { Value::Null },
        Ty::Maybe(all) => all.iter().find(|x| **x == word).map_or(Value::Null, |x| json!(x)),
        Ty::Kept => if v.is_object() && v.to_string().len() < 20_000 { v.clone() } else { Value::Null },
        Ty::Obj(all) => object(all, v, at, bad),
        Ty::Rows(all, _) => {
            let mut rows: Vec<Value> = vec![];
            for (n, r) in v.as_array().into_iter().flatten().enumerate() {
                let id = r["id"].as_str().filter(|id| id_fits(id) && rows.iter().all(|x| x["id"] != **id)).map_or_else(|| free_id(&rows, n), String::from);
                rows.push(row(all, r, &id, &format!("{at}/{id}"), bad));
            }
            Value::Array(rows)
        }
        Ty::Fuels => {
            let rows = v.as_array().into_iter().flatten().take(8).enumerate();
            rows.map(|(n, f)| json!({ "name": clean(&Ty::Text(NAME), &f["name"], &format!("{at}/{n}/name"), bad), "qty": clean(&QTY, &f["qty"], &format!("{at}/{n}/qty"), bad) })).collect()
        }
        Ty::Currency => {
            let up = word.to_ascii_uppercase();
            if up.is_empty() {
                json!("USD")
            } else if up.len() == 3 && up.bytes().all(|b| b.is_ascii_uppercase()) {
                json!(up)
            } else {
                fail("currency")
            }
        }
        Ty::Cycle => match word.as_str() {
            "" => json!("15"),
            "month" => json!("month"),
            w => w.parse::<i64>().ok().filter(|n| (1..=365).contains(n)).map_or_else(|| fail("range"), |n| json!(n.to_string())),
        },
        Ty::Zone => if word.is_empty() || clock::tz(&word).is_some() { json!(word) } else { fail("zone"); json!("") },
        _ if word.is_empty() => if matches!(ty, Ty::When) { json!("first") } else { Value::Null },
        Ty::Date | Ty::When => {
            if matches!(ty, Ty::When) && matches!(word.as_str(), "first" | "last") {
                return json!(word);
            }
            match clock::day(word.split(' ').next().unwrap_or_default()) {
                Some(d) if !clock::year_fits(chrono::Datelike::year(&d)) => fail("year"),
                Some(d) => json!(clock::show_day(d)),
                None => fail("date"),
            }
        }
        Ty::Stamp | Ty::StampEnd => {
            let end = if matches!(ty, Ty::StampEnd) { clock::DAY - 1 } else { 0 };
            match clock::stamp(&word).or_else(|| clock::day(&word).map(|d| clock::start_of(d) + end)) {
                Some(m) if !clock::year_fits(clock::year(m)) => fail("year"),
                Some(m) => json!(clock::show(m)),
                None => fail("time"),
            }
        }
        Ty::Int(min, max) => match word.parse::<i64>() {
            Ok(n) if (*min..=*max).contains(&n) => json!(n),
            Ok(_) => fail("range"),
            Err(_) => fail("number"),
        },
        Ty::Num { min, max, places } => {
            let plain = word.replace(',', "");
            match num::dec(&plain) {
                // A number too long to read is a number all the same.
                None if plain.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'-')) && plain.bytes().any(|b| b.is_ascii_digit()) => fail("range"),
                None => fail("number"),
                Some(n) if n < num::Frac::int((*min).into()) || n > num::Frac::int((*max).into()) => fail("range"),
                Some(_) if num::trim(&plain).split_once('.').is_some_and(|(_, p)| p.len() > *places) => fail("range"),
                Some(n) => json!(n.text(*places as u32)),
            }
        }
    }
}

fn object(all: &[Field], v: &Value, at: &str, bad: &mut Vec<Bad>) -> Value {
    Value::Object(all.iter().map(|Field(name, ty)| (name.to_string(), clean(ty, &v[*name], &format!("{at}/{name}"), bad))).collect())
}

pub fn row(all: &[Field], v: &Value, id: &str, at: &str, bad: &mut Vec<Bad>) -> Value {
    let mut r = object(all, v, at, bad);
    r["id"] = json!(id);
    if v["remind"].is_null() && r.get("remind").is_some() {
        r["remind"] = json!("30");
    }
    r
}

fn id_fits(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// An id no row has yet.
fn free_id(rows: &[Value], from: usize) -> String {
    (from + 1..).map(|n| format!("r{n}")).find(|id| rows.iter().all(|r| r["id"] != **id)).unwrap_or_default()
}

/// All terms of a charter: what is not there gets its first value, what is not known is left out.
pub fn whole(kind: &str, v: &Value, bad: &mut Vec<Bad>) -> Value {
    let mut out: Map<String, Value> = fields(kind).map(|Field(name, ty)| (name.to_string(), clean(ty, &v[*name], name, bad))).collect();
    if out.get("unit").is_some_and(|u| u == "") {
        out.insert("unit".into(), json!("MT"));
    }
    Value::Object(out)
}

pub fn rows<'a>(doc: &'a Value, name: &str) -> &'a [Value] {
    doc[name].as_array().map_or(&[], Vec::as_slice)
}

pub fn find<'a>(doc: &'a Value, name: &str, id: &str) -> Option<&'a Value> {
    rows(doc, name).iter().find(|r| r["id"] == *id)
}

pub fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}

/// The first field with more rows than it takes.
pub fn too_many(kind: &str, doc: &Value) -> bool {
    fields(kind).any(|Field(name, ty)| matches!(ty, Ty::Rows(_, max) if rows(doc, name).len() > *max))
}

// ---------- changing one field ----------
/// What a name such as `hire/h1/rate` points at.
#[derive(Debug, PartialEq)]
pub enum Spot<'a> {
    Whole,
    Field(&'a str),
    Part(&'a str, &'a str),
    Row(&'a str, &'a str),
    Cell(&'a str, &'a str, &'a str),
    Add(&'a str),
    Order(&'a str),
}

pub fn spot<'a>(kind: &str, at: &'a str) -> Option<Spot<'a>> {
    if at == "*" {
        return Some(Spot::Whole);
    }
    let parts: Vec<&str> = at.split('/').collect();
    let has = |all: &'static [Field], name: &str| all.iter().any(|f| f.0 == name);
    match (parts.as_slice(), field(kind, parts[0])?) {
        ([name], _) => Some(Spot::Field(name)),
        ([name, part], Ty::Obj(all)) if has(all, part) => Some(Spot::Part(name, part)),
        ([name, "+"], Ty::Rows(..)) => Some(Spot::Add(name)),
        ([name, "="], Ty::Rows(..)) => Some(Spot::Order(name)),
        ([name, id], Ty::Rows(..)) => Some(Spot::Row(name, id)),
        ([name, id, cell], Ty::Rows(all, _)) if has(all, cell) => Some(Spot::Cell(name, id, cell)),
        _ => None,
    }
}

/// The type behind a spot that holds one value.
fn ty_of(kind: &str, s: &Spot) -> Option<&'static Ty> {
    match (s, field(kind, match s { Spot::Field(n) | Spot::Part(n, _) | Spot::Row(n, _) | Spot::Cell(n, ..) | Spot::Add(n) | Spot::Order(n) => n, Spot::Whole => return None })?) {
        (Spot::Field(_), ty) => Some(ty),
        (Spot::Part(_, p), Ty::Obj(all)) | (Spot::Cell(_, _, p), Ty::Rows(all, _)) => all.iter().find(|f| f.0 == *p).map(|f| &f.1),
        _ => None,
    }
}

/// The value there now. None: the row is gone.
pub fn get(doc: &Value, s: &Spot) -> Option<Value> {
    match s {
        Spot::Whole => Some(doc.clone()),
        Spot::Field(n) => Some(doc[*n].clone()),
        Spot::Part(n, p) => Some(doc[*n][*p].clone()),
        Spot::Row(n, id) => find(doc, n, id).cloned(),
        Spot::Cell(n, id, p) => find(doc, n, id).map(|r| r[*p].clone()),
        Spot::Add(_) => None,
        Spot::Order(n) => Some(rows(doc, n).iter().map(|r| r["id"].clone()).collect()),
    }
}

/// `v` in the form it is stored in at this spot.
pub fn fit(kind: &str, s: &Spot, v: &Value, at: &str, bad: &mut Vec<Bad>) -> Value {
    match (s, ty_of(kind, s)) {
        (_, Some(ty)) => clean(ty, v, at, bad),
        (Spot::Row(n, id), _) => match field(kind, n) {
            Some(Ty::Rows(all, _)) if v.is_object() => row(all, v, id, at, bad),
            _ => Value::Null,
        },
        _ => v.clone(),
    }
}

/// Puts a value that went through `fit`. Adding gives the id of the new row.
pub fn put(kind: &str, doc: &mut Value, s: &Spot, v: Value, bad: &mut Vec<Bad>) -> Option<String> {
    match s {
        Spot::Whole => *doc = v,
        Spot::Field(n) => doc[*n] = v,
        Spot::Part(n, p) => doc[*n][*p] = v,
        Spot::Cell(n, id, p) => {
            if let Some(r) = doc[*n].as_array_mut().and_then(|a| a.iter_mut().find(|r| r["id"] == **id)) {
                r[*p] = v;
            }
        }
        Spot::Row(n, id) => {
            let a = doc[*n].as_array_mut()?;
            let i = a.iter().position(|r| r["id"] == **id)?;
            if v.is_null() {
                a.remove(i);
            } else {
                a[i] = v;
            }
        }
        Spot::Add(n) => {
            let Some(Ty::Rows(all, _)) = field(kind, n) else { return None };
            let a = doc[*n].as_array_mut()?;
            let id = v["id"].as_str().filter(|id| id_fits(id) && a.iter().all(|r| r["id"] != **id)).map_or_else(|| free_id(a, a.len()), String::from);
            let r = row(all, &v, &id, &format!("{n}/{id}"), bad);
            a.push(r);
            return Some(id);
        }
        Spot::Order(n) => {
            let ids: Vec<&str> = v.as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            // A row the sender did not know of stays behind the ones they did.
            doc[*n].as_array_mut()?.sort_by_key(|r| ids.iter().position(|id| r["id"] == **id).unwrap_or(usize::MAX));
        }
    }
    None
}

// ---------- for an assistant ----------
fn shape(ty: &Ty) -> String {
    let parts = |all: &[Field]| all.iter().filter(|f| !matches!(f.1, Ty::Kept)).map(|f| f.0.to_string() + &shape(&f.1)).collect::<Vec<_>>().join(", ");
    match ty {
        Ty::Text(_) => String::new(),
        Ty::Date => ":day".into(),
        Ty::Stamp | Ty::StampEnd => ":time".into(),
        Ty::Num { .. } | Ty::Int(..) => ":number".into(),
        Ty::Bool(_) => ":bool".into(),
        Ty::One(all) | Ty::Maybe(all) => format!(":{}", all.join("|")),
        Ty::Currency => ":USD".into(),
        Ty::Zone => ":Asia/Seoul".into(),
        Ty::Cycle => ":days|month".into(),
        Ty::When => ":first|last|day".into(),
        Ty::Kept => String::new(),
        Ty::Obj(all) => format!("/{{{}}}", parts(all)),
        Ty::Rows(all, _) => format!("[{}]", parts(all)),
        Ty::Fuels => ":[{name, qty}]".into(),
    }
}

/// The named fields of all kinds in one line each, with what fits in them. `keep` picks the fields.
pub fn described(keep: impl Fn(&str) -> bool) -> String {
    let line = |label: &str, all: &[Field]| format!("{label}: {}.", all.iter().filter(|f| keep(f.0)).map(|f| f.0.to_string() + &shape(&f.1)).collect::<Vec<_>>().join(", "));
    [line("All kinds", ALL), line("tc", TC), line("voyage and coa", CARGO), line("voyage", VOYAGE), line("coa", COA)].join(" ")
}
