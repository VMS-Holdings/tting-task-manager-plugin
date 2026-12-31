//! The lines of the cost table: material, operations and prices. A value is what was given (`base`) or what the person put in its
//! place (`own`); what is in neither comes from the part.
use crate::check::{self, choice, conflict, exec, gone, json_col, map_col, name_of, obj, text_of};
use crate::cost::{self, Cell, Fields, Price, Priced, Rates, Stuff, Sums, check_rate};
use crate::num::{self, LONGEST, NM, TOP, int, mm};
use crate::parts::{self, Part};
use crate::setup::{self, Process, Stock};
use plugin_kit::rpc::{Fault, Out, Rpc, s, user};
use plugin_kit::rusqlite::{self, Connection, Row, params};
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{Env, db, now_ms};
use std::hash::{DefaultHasher, Hash, Hasher};

pub const INSIDE: &str = "inside";
pub const OUTSIDE: &str = "outside";
pub const NAME: usize = 80;
const NOTE: usize = 1000;
pub const MOST_LINES: i64 = 50;
const MOST_PRICES: i64 = 20;
pub const TIME_UNITS: [&str; 3] = ["h", "m", "s"];
pub const METHODS: [&str; 4] = ["block", "bar", "sheet", "direct"];
pub const SCOPES: [&str; 4] = ["all", "material", "inside", "outside"];
pub const MODES: [&str; 2] = ["markup", "margin"];
/// 100,000 minutes.
pub const LONGEST_CS: i64 = 600_000_000;
const MOST_PEOPLE: i64 = 100;

pub fn fields_of(kind: &str) -> &'static [&'static str] {
    match kind {
        "inside" => &["setup_cs", "run_cs", "setup_rate_e4", "run_rate_e4", "efficiency_bp", "attended_bp", "labor_rate_e4", "crew"],
        "outside" => &["min_e4", "piece_e4", "area_rate_e4"],
        "block" => &["x", "y", "z", "allowance", "density", "price_e4"],
        "bar" => &["bar_length", "grip", "part_length", "kerf", "facing", "bar_e4"],
        "sheet" => &["sheet_l", "sheet_w", "part_l", "part_w", "gap", "sheet_e4"],
        _ => &["piece_e4"],
    }
}

/// Of the part itself: another part has its own.
const SIZES: [&str; 6] = ["x", "y", "z", "part_length", "part_l", "part_w"];

/// A value of a field in the form it is kept in.
pub fn value(field: &str, v: &Value) -> Out<Value> {
    let within = |least: i64, most: i64, error: &str| int(v).filter(|n| (least..=most).contains(n)).map(|n| json!(n)).ok_or_else(|| user(error));
    match field {
        "density" => v.as_f64().filter(|d| *d > 0.0 && *d <= 100.0).map(|d| json!((d * 1e6).round() / 1e6)).ok_or_else(|| user("error.bad_number")),
        "crew" => within(0, MOST_PEOPLE, "error.bad_number"),
        "efficiency_bp" => within(100, 10_000, "error.bad_rate"),
        "attended_bp" => within(0, 10_000, "error.bad_rate"),
        f if f.ends_with("_cs") => within(0, LONGEST_CS, "error.bad_time"),
        f if f.ends_with("_e4") => within(0, TOP, "error.bad_number"),
        f => {
            let least = i64::from(!matches!(f, "allowance" | "grip" | "kerf" | "facing" | "gap"));
            v.as_f64().and_then(|v| num::stored(v, NM as f64)).filter(|n| (least..=LONGEST).contains(n)).map(|n| mm(Some(n))).ok_or_else(|| user("error.bad_size"))
        }
    }
}

pub fn optional(field: &str, v: &Value) -> Rpc {
    if v.is_null() { Ok(Value::Null) } else { value(field, v) }
}

/// Of either table. `kind` is the method of a material line, the place of an operation.
#[derive(Clone)]
pub struct Line {
    pub id: i64,
    pub part: i64,
    pub pos: i64,
    pub rev: i64,
    pub name: String,
    pub kind: String,
    pub base: Fields,
    /// {"<field>": {"v", "at"}}
    pub own: Fields,
    /// {"<quantity>": amount}
    pub amounts: Fields,
    pub source: Value,
    pub note: String,
    /// Null for material.
    pub op: Option<Op>,
}

#[derive(Clone)]
pub struct Op {
    pub setup_unit: String,
    pub run_unit: String,
    pub actual_setup: Option<i64>,
    pub actual_run: Option<i64>,
    pub review: Option<i64>,
}

impl Line {
    fn read(r: &Row, kind: &str, op: Option<Op>) -> rusqlite::Result<Self> {
        Ok(Line {
            id: r.get("id")?,
            part: r.get("part_id")?,
            pos: r.get("pos")?,
            rev: r.get("rev")?,
            name: r.get("name")?,
            kind: r.get(kind)?,
            base: map_col(r, "base")?,
            own: map_col(r, "own")?,
            amounts: map_col(r, "amounts")?,
            source: json_col(r, "source")?,
            note: r.get("note")?,
            op,
        })
    }

    fn material(r: &Row) -> rusqlite::Result<Self> {
        Line::read(r, "method", None)
    }

    fn operation(r: &Row) -> rusqlite::Result<Self> {
        let op = Op { setup_unit: r.get("setup_unit")?, run_unit: r.get("run_unit")?, actual_setup: r.get("actual_setup_cs")?, actual_run: r.get("actual_run_cs")?, review: r.get("review_id")? };
        Line::read(r, "place", Some(op))
    }

    fn new(part: i64, name: String, kind: &str, base: Fields, source: Value) -> Self {
        let op = matches!(kind, INSIDE | OUTSIDE).then(|| Op { setup_unit: "m".into(), run_unit: "m".into(), actual_setup: None, actual_run: None, review: None });
        Line { id: 0, part, pos: i64::MAX, rev: 1, name, kind: kind.into(), base, own: Fields::new(), amounts: Fields::new(), source, note: String::new(), op }
    }

    fn table(&self) -> &'static str {
        if self.op.is_some() { "operations" } else { "material_lines" }
    }

    pub fn per(&self) -> &str {
        self.base.get("per").and_then(Value::as_str).unwrap_or("kg")
    }

    /// The value without what the person put in its place.
    fn calc(&self, k: &str, p: &Part) -> Value {
        if let Some(v) = self.base.get(k).filter(|v| !v.is_null()) {
            return v.clone();
        }
        let sorted = p.sorted();
        match k {
            "x" => mm(p.x),
            "y" => mm(p.y),
            "z" => mm(p.z),
            "part_length" | "part_l" => mm(sorted.map(|s| s[2])),
            "part_w" => mm(sorted.map(|s| s[1])),
            "efficiency_bp" | "attended_bp" => json!(10_000),
            "labor_rate_e4" => json!(0),
            "crew" => json!(1),
            _ => Value::Null,
        }
    }

    pub fn get(&self, k: &str, p: &Part) -> Value {
        self.own.get(k).map_or_else(|| self.calc(k, p), |o| o["v"].clone())
    }

    pub fn values(&self, p: &Part) -> Fields {
        fields_of(&self.kind).iter().map(|k| (k.to_string(), self.get(k, p))).filter(|(_, v)| !v.is_null()).collect()
    }

    fn json(&self, p: &Part, amounts: &[Cell]) -> Value {
        let fields: Fields = fields_of(&self.kind).iter().map(|k| {
            let own = self.own.get(*k);
            (k.to_string(), json!({ "calc": self.calc(k, p), "own": own.map(|o| o["v"].clone()), "at": own.map(|o| o["at"].clone()) }))
        }).collect();
        json!({ "id": self.id, "rev": self.rev, "name": self.name, "fields": fields, "amounts": self.cells(p, amounts), "source": self.source, "note": self.note })
    }

    fn cells(&self, p: &Part, amounts: &[Cell]) -> Vec<Value> {
        p.quantities.iter().zip(amounts).map(|(q, a)| json!({ "v": a.ok(), "own": self.amounts.contains_key(&q.to_string()), "missing": a.err() })).collect()
    }

    fn row(&self) -> Value {
        let mut v = json!({ "part": self.part, "pos": self.pos, "rev": self.rev, "name": self.name, "kind": self.kind, "base": self.base, "own": self.own, "amounts": self.amounts, "source": self.source, "note": self.note });
        if let Some(op) = &self.op {
            v["op"] = json!({ "setup_unit": op.setup_unit, "run_unit": op.run_unit, "actual_setup_cs": op.actual_setup, "actual_run_cs": op.actual_run, "review": op.review });
        }
        v
    }

    /// From what `row` gave the screen. It comes back from there, so it is checked like any input.
    fn from_row(v: &Value) -> Out<Self> {
        let is_op = !v["op"].is_null();
        let kind = if is_op { choice(&v["kind"], &[INSIDE, OUTSIDE])? } else { choice(&v["kind"], &METHODS)? };
        let mut l = Line::new(check::id(v, "part")?, name_of(&v["name"], NAME)?, &kind, Fields::new(), clean_source(&v["source"]));
        l.pos = int(&v["pos"]).unwrap_or(i64::MAX);
        l.rev = int(&v["rev"]).unwrap_or(1).max(1);
        l.note = text_of(&v["note"], NOTE)?;
        for k in fields_of(&kind) {
            if !v["base"][*k].is_null() {
                l.base.insert(k.to_string(), value(k, &v["base"][*k])?);
            }
            if !v["own"][*k].is_null() {
                l.own.insert(k.to_string(), json!({ "v": value(k, &v["own"][*k]["v"])?, "at": int(&v["own"][*k]["at"]) }));
            }
        }
        if !v["base"]["per"].is_null() {
            l.base.insert("per".into(), json!(choice(&v["base"]["per"], &["kg", "cm3"])?));
        }
        for (q, a) in v["amounts"].as_object().into_iter().flatten() {
            l.amounts.insert(q.clone(), amount(a)?);
        }
        if let Some(op) = &mut l.op {
            let o = &v["op"];
            let time = |k: &str| Ok::<_, Fault>(optional("setup_cs", &o[k])?.as_i64());
            *op = Op { setup_unit: choice(&o["setup_unit"], &TIME_UNITS)?, run_unit: choice(&o["run_unit"], &TIME_UNITS)?, actual_setup: time("actual_setup_cs")?, actual_run: time("actual_run_cs")?, review: int(&o["review"]) };
        }
        Ok(l)
    }
}

fn clean_source(v: &Value) -> Value {
    let known = ["kind", "part", "number", "at", "other_material"];
    Value::Object(v.as_object().into_iter().flatten().filter(|(k, v)| known.contains(&k.as_str()) && !v.is_object() && !v.is_array()).map(|(k, v)| (k.clone(), v.clone())).collect())
}

fn amount(v: &Value) -> Rpc {
    int(v).filter(|n| (0..=TOP).contains(n)).map(|n| json!(n)).ok_or_else(|| user("error.bad_number"))
}

pub fn materials(c: &Connection, part: i64) -> Out<Vec<Line>> {
    Ok(db::all(c, "SELECT * FROM material_lines WHERE part_id = ?1 ORDER BY pos, id", [part], Line::material)?)
}

pub fn operations(c: &Connection, part: i64) -> Out<Vec<Line>> {
    Ok(db::all(c, "SELECT * FROM operations WHERE part_id = ?1 ORDER BY pos, id", [part], Line::operation)?)
}

pub fn line(c: &Connection, id: i64, op: bool) -> Out<Option<Line>> {
    Ok(if op { db::one(c, "SELECT * FROM operations WHERE id = ?1", [id], Line::operation)? } else { db::one(c, "SELECT * FROM material_lines WHERE id = ?1", [id], Line::material)? })
}

/// Puts a line where it says, after the others when that is past the end. `id`: the one it had.
fn put(c: &Connection, l: &Line, id: Option<i64>) -> Out<i64> {
    let table = l.table();
    let n = db::count(c, &format!("SELECT count(*) FROM {table} WHERE part_id = ?1"), [l.part])?;
    if n >= MOST_LINES {
        return Err(user("error.too_many"));
    }
    let pos = l.pos.clamp(0, n);
    if pos < n {
        exec(c, &format!("UPDATE {table} SET pos = pos + 1 WHERE part_id = ?1 AND pos >= ?2"), (l.part, pos))?;
    }
    let [base, own, amounts] = [&l.base, &l.own, &l.amounts].map(|m| json!(m).to_string());
    match &l.op {
        None => exec(
        c,
        "INSERT INTO material_lines (id, part_id, pos, name, method, base, own, amounts, source, note, rev) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![id, l.part, pos, l.name, l.kind, base, own, amounts, l.source.to_string(), l.note, l.rev],
        )?,
        Some(op) => exec(
        c,
        "INSERT INTO operations (id, part_id, pos, name, place, base, own, amounts, source, note, setup_unit, run_unit, actual_setup_cs, actual_run_cs, review_id, rev)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            params![id, l.part, pos, l.name, l.kind, base, own, amounts, l.source.to_string(), l.note, op.setup_unit, op.run_unit, op.actual_setup, op.actual_run, op.review, l.rev],
        )?,
    };
    Ok(c.last_insert_rowid())
}

pub fn put_new(c: &Connection, part: i64, name: &str, kind: &str, base: Fields, source: Value) -> Out<i64> {
    put(c, &Line::new(part, name.into(), kind, base, source), None)
}

fn store(c: &Connection, l: &Line) -> Out<()> {
    let [base, own, amounts] = [&l.base, &l.own, &l.amounts].map(|m| json!(m).to_string());
    let kind = if l.op.is_some() { "place" } else { "method" };
    let sql = format!("UPDATE {} SET name = ?2, {kind} = ?3, base = ?4, own = ?5, amounts = ?6, source = ?7, note = ?8, rev = rev + 1 WHERE id = ?1", l.table());
    exec(c, &sql, params![l.id, l.name, l.kind, base, own, amounts, l.source.to_string(), l.note])?;
    if let Some(op) = &l.op {
        exec(c, "UPDATE operations SET setup_unit = ?2, run_unit = ?3 WHERE id = ?1", (l.id, &op.setup_unit, &op.run_unit))?;
    }
    Ok(())
}

fn close_gap(c: &Connection, l: &Line) -> Out<()> {
    exec(c, &format!("UPDATE {} SET pos = pos - 1 WHERE part_id = ?1 AND pos > ?2", l.table()), (l.part, l.pos))?;
    Ok(())
}

pub struct PriceLine {
    pub id: i64,
    pub part: i64,
    pub rev: i64,
    pub name: String,
    pub scope: String,
    pub mode: String,
    pub bp: i64,
    /// {"<quantity>": bp}
    pub own: Fields,
    pub fixed: bool,
}

impl PriceLine {
    fn read(r: &Row) -> rusqlite::Result<Self> {
        Ok(PriceLine { id: r.get("id")?, part: r.get("part_id")?, rev: r.get("rev")?, name: r.get("name")?, scope: r.get("scope")?, mode: r.get("mode")?, bp: r.get("bp")?, own: map_col(r, "own")?, fixed: r.get("fixed")? })
    }

    fn rate(&self, q: i64) -> i64 {
        self.own.get(&q.to_string()).and_then(int).unwrap_or(self.bp)
    }

    fn row(&self) -> Value {
        json!({ "part": self.part, "name": self.name, "scope": self.scope, "mode": self.mode, "bp": self.bp, "own": self.own, "fixed": self.fixed })
    }

    fn store(&self, c: &Connection) -> Out<()> {
        exec(c, "UPDATE price_lines SET name = ?2, scope = ?3, mode = ?4, bp = ?5, own = ?6, rev = rev + 1 WHERE id = ?1", params![self.id, self.name, self.scope, self.mode, self.bp, json!(self.own).to_string()])?;
        Ok(())
    }
}

pub fn price_lines(c: &Connection, part: i64) -> Out<Vec<PriceLine>> {
    Ok(db::all(c, "SELECT * FROM price_lines WHERE part_id = ?1 ORDER BY pos, id", [part], PriceLine::read)?)
}

pub fn price_line(c: &Connection, id: i64) -> Out<Option<PriceLine>> {
    Ok(db::one(c, "SELECT * FROM price_lines WHERE id = ?1", [id], PriceLine::read)?)
}

fn put_price(c: &Connection, part: i64, v: &Value, fixed: bool) -> Out<i64> {
    let n = db::count(c, "SELECT count(*) FROM price_lines WHERE part_id = ?1", [part])?;
    if n >= MOST_PRICES {
        return Err(user("error.too_many"));
    }
    let mode = choice(&v["mode"], &MODES)?;
    let rate = |v: &Value| check_rate(&mode, int(v).ok_or_else(|| user("error.bad_rate"))?);
    let own = v["own"].as_object().into_iter().flatten().map(|(q, bp)| Ok((q.clone(), json!(rate(bp)?)))).collect::<Out<Fields>>()?;
    exec(
        c,
        "INSERT INTO price_lines (part_id, pos, name, scope, mode, bp, own, fixed) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![part, n, name_of(&v["name"], NAME)?, choice(&v["scope"], &SCOPES)?, mode, rate(&v["bp"])?, json!(own).to_string(), fixed],
    )?;
    Ok(c.last_insert_rowid())
}

/// The line over the whole cost, which every part has.
pub fn add_all_line(c: &Connection, part: i64, bp: i64) -> Out<()> {
    put_price(c, part, &json!({ "name": setup::all_name(c)?, "scope": "all", "mode": "margin", "bp": bp }), true).map(|_| ())
}

/// The whole table of a part, worked out.
pub struct Table {
    pub makes: Vec<i64>,
    pub materials: Vec<(Line, Stuff)>,
    pub operations: Vec<(Line, Vec<Cell>)>,
    pub sums: Sums,
    pub lines: Vec<PriceLine>,
    pub added: Vec<Vec<i64>>,
    pub price: Price,
    pub stamp: String,
}

fn with_own(l: &Line, p: &Part, found: Vec<Cell>) -> Vec<Cell> {
    p.quantities.iter().zip(found).map(|(q, a)| l.amounts.get(&q.to_string()).and_then(int).map_or(a, Ok)).collect()
}

fn makes(p: &Part) -> Out<Vec<i64>> {
    p.quantities.iter().map(|q| cost::make(*q, p.yield_bp)).collect()
}

fn work_out(p: &Part, l: &Line, makes: &[i64]) -> Out<Stuff> {
    let v = l.values(p);
    let mut out = if l.op.is_some() {
        Stuff { amounts: cost::operation(&l.kind, &v, p.area, &p.quantities, makes, p.digits())?, ..Stuff::default() }
    } else {
        cost::material(&l.kind, l.per(), &v, makes, p.digits())?
    };
    out.amounts = with_own(l, p, out.amounts);
    Ok(out)
}

pub fn table(c: &Connection, p: &Part) -> Out<Table> {
    let makes = makes(p)?;
    let mut sums = Sums::new(p.quantities.len());
    let mut stamp = DefaultHasher::new();
    (p.x, p.y, p.z, p.material_id, &p.material, p.process_id, &p.currency).hash(&mut stamp);
    let mut found = |lines: Vec<Line>| {
        lines.into_iter().map(|l| {
            (l.table(), l.id, l.rev, l.pos).hash(&mut stamp);
            let out = work_out(p, &l, &makes)?;
            sums.take(if l.op.is_some() { &l.kind } else { "material" }, &out.amounts)?;
            Ok((l, out))
        }).collect::<Out<Vec<_>>>()
    };
    let materials = found(materials(c, p.id)?)?;
    let operations = found(operations(c, p.id)?)?.into_iter().map(|(l, s)| (l, s.amounts)).collect();
    let lines = price_lines(c, p.id)?;
    let (added, price) = priced(p, &sums, &lines)?;
    Ok(Table { makes, materials, operations, sums, lines, added, price, stamp: format!("{:x}", stamp.finish()) })
}

fn priced(p: &Part, sums: &Sums, lines: &[PriceLine]) -> Out<(Vec<Vec<i64>>, Price)> {
    let rates: Vec<Rates> = lines.iter().map(|l| Rates { scope: l.scope.clone(), mode: l.mode.clone(), bp: p.quantities.iter().map(|q| l.rate(*q)).collect() }).collect();
    let own: Vec<Option<i64>> = p.quantities.iter().map(|q| p.unit_prices.get(&q.to_string()).and_then(int)).collect();
    cost::price(&Priced { quantities: &p.quantities, sums, lines: &rates, own: &own, digits: p.digits(), places: p.places(), confirmed: p.confirmed_at.is_some() })
}

impl Table {
    /// How many lines lack a value.
    pub fn missing(&self) -> usize {
        self.materials.iter().map(|(_, s)| &s.amounts).chain(self.operations.iter().map(|(_, a)| a)).filter(|a| a.iter().any(Result::is_err)).count()
    }

    pub fn sums_json(&self) -> Value {
        json!({ "material": self.sums.material, "inside": self.sums.inside, "outside": self.sums.outside, "total": self.sums.total })
    }

    pub fn lines_json(&self, p: &Part) -> Vec<Value> {
        self.lines.iter().zip(&self.added).map(|(l, added)| {
            let rates: Vec<Value> = p.quantities.iter().map(|q| json!({ "bp": l.rate(*q), "own": l.own.contains_key(&q.to_string()) })).collect();
            json!({ "id": l.id, "rev": l.rev, "name": l.name, "scope": l.scope, "mode": l.mode, "bp": l.bp, "rates": rates, "added": added, "fixed": l.fixed })
        }).collect()
    }

    pub fn price_json(&self) -> Value {
        let p = &self.price;
        json!({ "total": p.total, "unit_e4": p.unit_e4, "unit_own": p.unit_own, "profit": p.profit, "markup_bp": p.markup_bp, "margin_bp": p.margin_bp, "below": p.below })
    }

    pub fn materials_json(&self, p: &Part) -> Vec<Value> {
        self.materials.iter().map(|(l, s)| {
            let mut v = l.json(p, &s.amounts);
            v["method"] = json!(l.kind);
            v["per"] = json!(l.per());
            for (k, x) in [("counts", json!(s.counts)), ("pieces", json!(s.pieces)), ("weight", json!(s.weight)), ("warn", json!(s.warn))] {
                v[k] = x;
            }
            v
        }).collect()
    }

    pub fn operations_json(&self, p: &Part) -> Vec<Value> {
        self.operations.iter().filter_map(|(l, a)| {
            let op = l.op.as_ref()?;
            let mut v = l.json(p, a);
            v["place"] = json!(l.kind);
            for (k, x) in [("setup_unit", json!(op.setup_unit)), ("run_unit", json!(op.run_unit)), ("actual_setup_cs", json!(op.actual_setup)), ("actual_run_cs", json!(op.actual_run)), ("from_review", json!(op.review.is_some()))] {
                v[k] = x;
            }
            Some(v)
        }).collect()
    }

    pub fn json(&self, c: &Connection, p: &Part) -> Rpc {
        let undo = p.confirmed_at.is_none() && db::count(c, "SELECT count(*) FROM cost_undo WHERE part_id = ?1", [p.id])? > 0;
        let last = p.draft_from.map(|id| db::one(c, "SELECT caution, id, number FROM parts WHERE id = ?1 AND caution <> ''", [id], |r| {
            Ok(json!({ "text": r.get::<_, String>(0)?, "part": r.get::<_, i64>(1)?, "number": r.get::<_, String>(2)? }))
        })).transpose()?.flatten();
        Ok(json!({ "quantities": p.quantities, "make": self.makes, "missing": self.missing(), "undo": undo, "stamp": self.stamp, "last": last,
            "materials": self.materials_json(p), "operations": self.operations_json(p), "sums": self.sums_json(), "lines": self.lines_json(p), "price": self.price_json() }))
    }
}

/// After every change of a cost: an amount too large to show stops the change.
pub fn settle(c: &Connection, part: i64) -> Out<()> {
    table(c, &parts::must(c, part)?).map(|_| ())
}

/// The end of a change of the cost of an open part.
fn changed(c: &Connection, part: i64) -> Rpc {
    set_has_actual(c, part)?;
    parts::begin(c, &parts::must(c, part)?)?;
    parts::touch(c, part)?;
    settle(c, part)?;
    parts::full(c, part)
}

fn with(mut answer: Value, k: &str, v: Value) -> Value {
    answer[k] = v;
    answer
}

/// What a line of a method starts with.
fn usual(c: &Connection, method: &str, stock: Option<&Stock>, currency: &str) -> Out<Fields> {
    let d = setup::defaults(c)?;
    let mut base = Fields::new();
    match method {
        "block" => {
            base.insert("allowance".into(), d["allowance"].clone());
            if let Some(s) = stock {
                base.extend(s.fields(currency));
                base.insert("per".into(), json!(s.per));
            }
        }
        "bar" => base.extend([("kerf", d["kerf"].clone()), ("grip", json!(0)), ("facing", json!(0))].map(|(k, v)| (k.to_string(), v))),
        "sheet" => {
            base.insert("gap".into(), d["kerf"].clone());
        }
        _ => {}
    }
    Ok(base)
}

pub fn add_material(c: &Connection, args: &Value) -> Rpc {
    let p = parts::open(c, check::id(args, "part")?)?;
    let method = choice(&args["method"], &METHODS)?;
    let stock = int(&args["material_id"]).or(p.material_id).map(|id| setup::stock(c, id)).transpose()?.flatten();
    let base = usual(c, &method, stock.as_ref(), &p.currency)?;
    let source = json!({ "kind": if stock.is_some() && method == "block" { "materials" } else { "person" } });
    let name = stock.map_or_else(|| p.material.clone(), |s| s.name);
    let id = put(c, &Line::new(p.id, name, &method, base, source), None)?;
    Ok(with(changed(c, p.id)?, "id", json!(id)))
}

fn template(c: &Connection, p: &Part) -> Out<Option<Process>> {
    p.process_id.map(|id| setup::process(c, id)).transpose().map(Option::flatten)
}

pub fn add_operation(c: &Connection, args: &Value) -> Rpc {
    let p = parts::open(c, check::id(args, "part")?)?;
    let (name, place) = (name_of(&args["name"], NAME)?, choice(&args["place"], &[INSIDE, OUTSIDE])?);
    let known = template(c, &p)?.and_then(|t| t.operation(&name, &place, &p.currency)).filter(|f| !f.is_empty());
    let source = json!({ "kind": if known.is_some() { "process" } else { "person" } });
    let id = put(c, &Line::new(p.id, name, &place, known.unwrap_or_default(), source), None)?;
    Ok(with(changed(c, p.id)?, "id", json!(id)))
}

/// Sets and clears fields of a line that is not saved yet.
fn edit(c: &Connection, l: &mut Line, p: &Part, args: &Value) -> Out<()> {
    let set = args["set"].as_object();
    if let Some(kind) = set.and_then(|s| s.get(if l.op.is_some() { "place" } else { "method" })) {
        l.kind = choice(kind, if l.op.is_some() { &[INSIDE, OUTSIDE] } else { &METHODS })?;
        if l.op.is_none() {
            let stock = setup::stock_named(c, &l.name, p.sample)?;
            for (k, v) in usual(c, &l.kind, stock.as_ref(), &p.currency)? {
                l.base.entry(k).or_insert(v);
            }
        }
    }
    for (k, v) in set.into_iter().flatten() {
        match (k.as_str(), &mut l.op) {
            ("name", _) => l.name = name_of(v, NAME)?,
            ("note", _) => l.note = text_of(v, NOTE)?,
            ("place", Some(_)) | ("method", None) => {}
            ("setup_unit", Some(op)) => op.setup_unit = choice(v, &TIME_UNITS)?,
            ("run_unit", Some(op)) => op.run_unit = choice(v, &TIME_UNITS)?,
            ("per", None) => {
                l.base.insert("per".into(), json!(choice(v, &["kg", "cm3"])?));
            }
            ("amounts", _) => {
                for (q, a) in obj(v)? {
                    if !q.parse().is_ok_and(|q| p.quantities.contains(&q)) {
                        return Err(user("error.bad_quantity"));
                    }
                    if a.is_null() { l.amounts.remove(q) } else { l.amounts.insert(q.clone(), amount(a)?) };
                }
            }
            (k, _) if fields_of(&l.kind).contains(&k) => set_field(l, p, k, v)?,
            _ => return Err(user("error.failed")),
        }
    }
    for k in args["clear"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        l.own.remove(k);
    }
    Ok(())
}

fn set_field(l: &mut Line, p: &Part, k: &str, v: &Value) -> Out<()> {
    // Emptying takes back what the person put over a value, and only then the value itself.
    if v.is_null() {
        if l.own.remove(k).is_none() {
            l.base.remove(k);
        }
        return Ok(());
    }
    let v = value(k, v)?;
    let calc = l.calc(k, p);
    if calc.is_null() {
        l.base.insert(k.into(), v);
        if l.source["kind"].is_null() {
            l.source = json!({ "kind": "person" });
        }
    } else if calc == v {
        l.own.remove(k);
    } else {
        l.own.insert(k.into(), json!({ "v": v, "at": now_ms() }));
    }
    Ok(())
}

fn now_of(l: &Line, p: &Part) -> Value {
    let mut now = json!({ "name": l.name, "note": l.note, "amounts": l.amounts, "per": l.per(), "method": l.kind, "place": l.kind });
    for k in fields_of(&l.kind) {
        now[*k] = l.get(k, p);
    }
    if let Some(op) = &l.op {
        now["setup_unit"] = json!(op.setup_unit);
        now["run_unit"] = json!(op.run_unit);
    }
    now
}

pub fn change(c: &Connection, args: &Value, op: bool) -> Rpc {
    let Some(mut l) = line(c, check::id(args, "id")?, op)? else { return Ok(gone()) };
    let p = parts::open(c, l.part)?;
    if int(&args["rev"]) != Some(l.rev) {
        let mut sent = args["set"].as_object().cloned().unwrap_or_default();
        sent.extend(args["clear"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|k| (k.to_string(), Value::Null)));
        return Ok(conflict(l.rev, &sent, &now_of(&l, &p)));
    }
    if args["set"].as_object().is_none_or(Map::is_empty) && args["clear"].as_array().is_none_or(Vec::is_empty) {
        return Err(user("error.nothing"));
    }
    edit(c, &mut l, &p, args)?;
    store(c, &l)?;
    changed(c, p.id)
}

/// What a change would come to, without saving it.
pub fn preview(c: &Connection, args: &Value) -> Rpc {
    let op = !args["operation"].is_null();
    let mut l = line(c, check::id(args, if op { "operation" } else { "material_line" })?, op)?.ok_or_else(|| user("error.gone"))?;
    let p = parts::must(c, l.part)?;
    edit(c, &mut l, &p, args)?;
    let out = work_out(&p, &l, &makes(&p)?)?;
    Ok(json!({ "amounts": l.cells(&p, &out.amounts), "counts": out.counts, "pieces": out.pieces, "weight": out.weight, "warn": out.warn }))
}

pub fn delete(c: &Connection, id: i64, op: bool) -> Rpc {
    let l = line(c, id, op)?.ok_or_else(|| user("error.gone"))?;
    parts::open(c, l.part)?;
    exec(c, &format!("DELETE FROM {} WHERE id = ?1", l.table()), [id])?;
    close_gap(c, &l)?;
    Ok(with(changed(c, l.part)?, "removed", l.row()))
}

pub fn restore(c: &Connection, removed: &Value, op: bool) -> Rpc {
    let mut l = Line::from_row(removed)?;
    if l.op.is_some() != op {
        return Err(user("error.failed"));
    }
    let p = parts::open(c, l.part)?;
    l.amounts.retain(|q, _| q.parse().is_ok_and(|q| p.quantities.contains(&q)));
    put(c, &l, None)?;
    changed(c, l.part)
}

pub fn move_operation(c: &Connection, id: i64, to: i64) -> Rpc {
    let l = line(c, id, true)?.ok_or_else(|| user("error.gone"))?;
    parts::open(c, l.part)?;
    let last = db::count(c, "SELECT count(*) - 1 FROM operations WHERE part_id = ?1", [l.part])?;
    let to = to.clamp(0, last);
    close_gap(c, &l)?;
    exec(c, "UPDATE operations SET pos = pos + 1 WHERE part_id = ?1 AND pos >= ?2 AND id <> ?3", (l.part, to, id))?;
    exec(c, "UPDATE operations SET pos = ?2 WHERE id = ?1", (id, to))?;
    changed(c, l.part)
}

/// Saves the prices of a line for later parts.
pub fn keep(c: &Connection, args: &Value) -> Rpc {
    let op = !args["operation"].is_null();
    let l = line(c, check::id(args, if op { "operation" } else { "material_line" })?, op)?.ok_or_else(|| user("error.gone"))?;
    let p = parts::must(c, l.part)?;
    let values = l.values(&p);
    if op {
        return setup::keep_operation(c, p.process_id, &p.currency, &l.name, &l.kind, &values);
    }
    if l.kind != "block" {
        return Err(user("error.nothing"));
    }
    let listed = setup::stock_named(c, &l.name, p.sample)?.map(|s| s.id);
    setup::keep_material(c, listed, &p.currency, l.per(), &values)
}

/// What is written for a quantity goes with it.
pub fn keep_quantities(c: &Connection, p: &Part, now: &[i64]) -> Out<()> {
    let stays = |q: &String| q.parse().is_ok_and(|q| now.contains(&q));
    for mut l in materials(c, p.id)?.into_iter().chain(operations(c, p.id)?) {
        if !l.amounts.keys().all(stays) {
            l.amounts.retain(|q, _| stays(q));
            store(c, &l)?;
        }
    }
    for mut l in price_lines(c, p.id)? {
        if !l.own.keys().all(stays) {
            l.own.retain(|q, _| stays(q));
            l.store(c)?;
        }
    }
    let units: Fields = p.unit_prices.iter().filter(|(q, _)| stays(q)).map(|(q, v)| (q.clone(), v.clone())).collect();
    exec(c, "UPDATE parts SET unit_prices = ?2 WHERE id = ?1", (p.id, json!(units).to_string()))?;
    Ok(())
}

/// Amounts of another currency mean nothing: they go, the times stay. `undo` brings them back.
pub fn drop_money(c: &Connection, p: &Part) -> Out<()> {
    snapshot(c, p, true)?;
    for mut l in materials(c, p.id)?.into_iter().chain(operations(c, p.id)?) {
        l.base.retain(|k, _| !k.ends_with("_e4"));
        l.own.retain(|k, _| !k.ends_with("_e4"));
        l.amounts.clear();
        store(c, &l)?;
    }
    exec(c, "UPDATE parts SET unit_prices = '{}' WHERE id = ?1", [p.id])?;
    Ok(())
}

/// Keeps the cost as it is, for `undo`. `prices`: what follows changes the prices too. Otherwise a margin set after it stays.
pub fn snapshot(c: &Connection, p: &Part, prices: bool) -> Out<()> {
    let ids = |all: &[Line]| all.iter().map(|l| with(l.row(), "id", json!(l.id))).collect::<Vec<_>>();
    let price_rows: Option<Vec<Value>> = if prices { Some(price_lines(c, p.id)?.iter().map(PriceLine::row).collect()) } else { None };
    let units = prices.then_some(&p.unit_prices);
    let body = json!({ "material_id": p.material_id, "material": p.material, "family": p.family, "process_id": p.process_id, "process": p.process, "yield_bp": p.yield_bp, "currency": p.currency,
        "draft_from": p.draft_from, "unit_prices": units, "materials": ids(&materials(c, p.id)?), "operations": ids(&operations(c, p.id)?), "prices": price_rows });
    exec(c, "INSERT INTO cost_undo (part_id, body, at) VALUES (?1, ?2, ?3) ON CONFLICT (part_id) DO UPDATE SET body = excluded.body, at = excluded.at", (p.id, body.to_string(), now_ms()))?;
    Ok(())
}

pub fn undo(c: &Connection, env: &Env, part: i64) -> Rpc {
    let p = parts::open(c, part)?;
    let b = db::one(c, "SELECT body FROM cost_undo WHERE part_id = ?1", [p.id], |r| json_col(r, "body"))?.ok_or_else(|| user("error.nothing"))?;
    let now: Vec<Line> = materials(c, p.id)?.into_iter().chain(operations(c, p.id)?).collect();
    for table in ["material_lines", "operations"] {
        exec(c, &format!("DELETE FROM {table} WHERE part_id = ?1"), [p.id])?;
    }
    for v in b["materials"].as_array().into_iter().chain(b["operations"].as_array()).flatten() {
        let mut l = Line::from_row(v)?;
        let id = int(&v["id"]);
        // 1 says that nobody touched the line. Another `rev` must not come twice with other values.
        if l.rev > 1 {
            l.rev = 1 + now.iter().filter(|n| Some(n.id) == id && n.op.is_some() == l.op.is_some()).map(|n| n.rev).fold(l.rev, i64::max);
        }
        put(c, &l, id)?;
    }
    if !b["prices"].is_null() {
        exec(c, "DELETE FROM price_lines WHERE part_id = ?1", [p.id])?;
    }
    for v in b["prices"].as_array().into_iter().flatten() {
        put_price(c, p.id, v, v["fixed"] == true)?;
    }
    exec(
        c,
        "UPDATE parts SET material_id = (SELECT id FROM materials WHERE id = ?2), material = ?3, family = ?4, process_id = (SELECT id FROM processes WHERE id = ?5), process = ?6,
           yield_bp = ?7, currency = ?8, draft_from = (SELECT id FROM parts WHERE id = ?9), unit_prices = coalesce(?10, unit_prices) WHERE id = ?1",
        params![p.id, int(&b["material_id"]), s(&b, "material"), s(&b, "family"), int(&b["process_id"]), s(&b, "process"), int(&b["yield_bp"]), s(&b, "currency"), int(&b["draft_from"]), Some(&b["unit_prices"]).filter(|u| !u.is_null()).map(Value::to_string)],
    )?;
    keep_quantities(c, &parts::must(c, p.id)?, &p.quantities)?;
    exec(c, "DELETE FROM cost_undo WHERE part_id = ?1", [p.id])?;
    crate::rules::look(c, env, p.id)?;
    changed(c, p.id)
}

fn has_lines(c: &Connection, part: i64) -> Out<bool> {
    Ok(db::count(c, "SELECT (SELECT count(*) FROM material_lines WHERE part_id = ?1) + (SELECT count(*) FROM operations WHERE part_id = ?1)", [part])? > 0)
}

/// The operations and the price lines of a template in place of those there are. What an answered review added stays.
pub fn from_process(c: &Connection, p: &Part, t: &Process) -> Out<()> {
    if has_lines(c, p.id)? {
        snapshot(c, p, true)?;
    }
    exec(c, "DELETE FROM operations WHERE part_id = ?1 AND review_id IS NULL", [p.id])?;
    for (pos, l) in operations(c, p.id)?.iter().enumerate() {
        exec(c, "UPDATE operations SET pos = ?2 WHERE id = ?1", (l.id, pos as i64))?;
    }
    set_has_actual(c, p.id)?;
    for (pos, o) in t.operations.iter().enumerate() {
        let mut l = Line::new(p.id, s(o, "name"), o["place"].as_str().unwrap_or(INSIDE), t.fields(o, &p.currency), json!({ "kind": "process" }));
        l.pos = pos as i64;
        if let Some(op) = &mut l.op {
            op.setup_unit = o["setup_unit"].as_str().unwrap_or("m").into();
            op.run_unit = o["run_unit"].as_str().unwrap_or("m").into();
        }
        put(c, &l, None)?;
    }
    if t.prices.is_empty() {
        return Ok(());
    }
    exec(c, "DELETE FROM price_lines WHERE part_id = ?1", [p.id])?;
    let all = t.prices.iter().position(|v| v["scope"] == "all" && v["mode"] == "margin");
    if all.is_none() {
        add_all_line(c, p.id, 0)?;
    }
    for (i, v) in t.prices.iter().enumerate() {
        put_price(c, p.id, v, Some(i) == all)?;
    }
    Ok(())
}

/// Where the values of a line came from.
pub fn source_of(kind: &str, p: &Part) -> Value {
    json!({ "kind": kind, "part": p.id, "number": p.number, "at": p.at() })
}

/// The lines of `from` in place of those of `to`. `sizes`: the parts are of one size, so sizes written in the lines hold too.
pub fn copy(c: &Connection, from: &Part, to: &Part, sizes: bool) -> Out<()> {
    for table in ["material_lines", "operations"] {
        exec(c, &format!("DELETE FROM {table} WHERE part_id = ?1"), [to.id])?;
    }
    let same_money = from.currency == to.currency;
    for l in materials(c, from.id)?.into_iter().chain(operations(c, from.id)?) {
        let takes = |k: &str| (same_money || !k.ends_with("_e4")) && (sizes || !SIZES.contains(&k));
        let given = |k: &&&str| takes(k) && (l.own.contains_key(**k) || l.base.contains_key(**k));
        let mut base: Fields = fields_of(&l.kind).iter().filter(given).map(|k| (k.to_string(), l.get(k, from))).collect();
        if let Some(per) = l.base.get("per") {
            base.insert("per".into(), per.clone());
        }
        let mut new = Line::new(to.id, l.name.clone(), &l.kind, base, source_of("quote", from));
        if same_money {
            new.amounts = l.amounts.iter().filter(|(q, _)| q.parse().is_ok_and(|q| to.quantities.contains(&q))).map(|(q, v)| (q.clone(), v.clone())).collect();
        }
        if let (Some(op), Some(old)) = (&mut new.op, &l.op) {
            (op.setup_unit, op.run_unit) = (old.setup_unit.clone(), old.run_unit.clone());
        }
        put(c, &new, None)?;
    }
    Ok(())
}

pub fn copy_cost(c: &Connection, env: &Env, part: i64, from: i64) -> Rpc {
    let (p, old) = (parts::open(c, part)?, parts::must(c, from)?);
    if part == from {
        return Err(user("error.failed"));
    }
    snapshot(c, &p, false)?;
    copy(c, &old, &p, false)?;
    exec(
        c,
        "UPDATE parts SET (material_id, material, family, process_id, process, yield_bp) = (SELECT material_id, material, family, process_id, process, yield_bp FROM parts WHERE id = ?2), draft_from = ?2 WHERE id = ?1",
        (part, from),
    )?;
    crate::rules::look(c, env, part)?;
    changed(c, part)
}

pub fn add_from_review(c: &Connection, part: i64, name: &str, outside: bool, review: i64) -> Out<i64> {
    let p = parts::open(c, part)?;
    let place = if outside { OUTSIDE } else { INSIDE };
    let known = template(c, &p)?.and_then(|t| t.operation(name, place, &p.currency));
    let mut l = Line::new(part, name.into(), place, known.unwrap_or_default(), json!({ "kind": "review" }));
    if let Some(op) = &mut l.op {
        op.review = Some(review);
    }
    let id = put(c, &l, None)?;
    settle(c, part)?;
    Ok(id)
}

pub fn drop_untouched(c: &Connection, review: i64) -> Out<()> {
    for l in db::all(c, "SELECT * FROM operations WHERE review_id = ?1 AND rev = 1 AND actual_setup_cs IS NULL AND actual_run_cs IS NULL", [review], Line::operation)? {
        exec(c, "DELETE FROM operations WHERE id = ?1", [l.id])?;
        close_gap(c, &l)?;
    }
    Ok(())
}

pub fn add_past(c: &Connection, part: i64, name: &str, setup_cs: Option<i64>, run_cs: Option<i64>) -> Out<i64> {
    let mut l = Line::new(part, name.into(), INSIDE, Fields::new(), json!({ "kind": "person" }));
    if let Some(op) = &mut l.op {
        (op.actual_setup, op.actual_run) = (setup_cs, run_cs);
    }
    let id = put(c, &l, None)?;
    set_has_actual(c, part)?;
    Ok(id)
}

pub fn set_has_actual(c: &Connection, part: i64) -> Out<()> {
    exec(c, "UPDATE parts SET has_actual = EXISTS (SELECT 1 FROM operations WHERE part_id = ?1 AND (actual_setup_cs IS NOT NULL OR actual_run_cs IS NOT NULL)) WHERE id = ?1", [part])?;
    Ok(())
}

/// A line of a draft that was chosen, put in or over the line it was made for.
pub fn take_draft(c: &Connection, p: &Part, target: Option<i64>, name: &str, to: &Fields, source: &Value) -> Out<()> {
    let is_op = to.contains_key("place");
    let kind = to.get(if is_op { "place" } else { "method" }).and_then(Value::as_str).unwrap_or(INSIDE).to_string();
    let old = target.map(|id| line(c, id, is_op)).transpose()?.flatten();
    let mut l = old.clone().unwrap_or_else(|| Line::new(p.id, name.into(), &kind, Fields::new(), Value::Null));
    for (k, v) in to {
        if fields_of(&l.kind).contains(&k.as_str()) || k == "per" {
            l.base.insert(k.clone(), v.clone());
            l.own.remove(k);
        }
    }
    if let Some(op) = &mut l.op {
        for (k, unit) in [("setup_unit", &mut op.setup_unit), ("run_unit", &mut op.run_unit)] {
            if let Some(u) = to.get(k).and_then(Value::as_str) {
                *unit = u.into();
            }
        }
    }
    l.source = source.clone();
    if old.is_some() { store(c, &l) } else { put(c, &l, None).map(|_| ()) }
}

// The price table.

pub fn preview_margin(c: &Connection, part: i64, bp: &Value) -> Rpc {
    let p = parts::must(c, part)?;
    let mut t = table(c, &p)?;
    set_margin(&mut t.lines, bp)?;
    (t.added, t.price) = priced(&p, &t.sums, &t.lines)?;
    Ok(json!({ "lines": t.lines_json(&p), "price": t.price_json() }))
}

fn set_margin(lines: &mut [PriceLine], bp: &Value) -> Out<()> {
    let bp = check_rate("margin", int(bp).ok_or_else(|| user("error.bad_rate"))?)?;
    let l = lines.iter_mut().find(|l| l.fixed).ok_or_else(|| user("error.storage"))?;
    (l.mode, l.bp, l.own) = ("margin".into(), bp, Fields::new());
    Ok(())
}

pub fn margin(c: &Connection, part: i64, bp: &Value) -> Rpc {
    let p = parts::open(c, part)?;
    let mut lines = price_lines(c, p.id)?;
    set_margin(&mut lines, bp)?;
    for l in lines.iter().filter(|l| l.fixed) {
        l.store(c)?;
    }
    changed(c, p.id)
}

pub fn add_price(c: &Connection, args: &Value) -> Rpc {
    let p = parts::open(c, check::id(args, "part")?)?;
    let id = put_price(c, p.id, args, false)?;
    Ok(with(changed(c, p.id)?, "id", json!(id)))
}

pub fn change_price(c: &Connection, args: &Value) -> Rpc {
    let Some(mut l) = price_line(c, check::id(args, "id")?)? else { return Ok(gone()) };
    let p = parts::open(c, l.part)?;
    let set = obj(&args["set"])?;
    if int(&args["rev"]) != Some(l.rev) {
        return Ok(conflict(l.rev, set, &l.row()));
    }
    for (k, v) in set {
        match k.as_str() {
            "name" => l.name = name_of(v, NAME)?,
            "scope" => l.scope = choice(v, &SCOPES)?,
            "mode" => l.mode = choice(v, &MODES)?,
            "bp" => l.bp = int(v).ok_or_else(|| user("error.bad_rate"))?,
            "own" => {
                for (q, bp) in obj(v)? {
                    if !q.parse().is_ok_and(|q| p.quantities.contains(&q)) {
                        return Err(user("error.bad_quantity"));
                    }
                    if bp.is_null() { l.own.remove(q) } else { l.own.insert(q.clone(), json!(int(bp).ok_or_else(|| user("error.bad_rate"))?)) };
                }
            }
            _ => return Err(user("error.failed")),
        }
    }
    if l.fixed && l.scope != "all" {
        return Err(user("error.fixed_line"));
    }
    for bp in std::iter::once(l.bp).chain(l.own.values().filter_map(int)) {
        check_rate(&l.mode, bp)?;
    }
    l.store(c)?;
    changed(c, p.id)
}

pub fn delete_price(c: &Connection, id: i64) -> Rpc {
    let l = price_line(c, id)?.ok_or_else(|| user("error.gone"))?;
    parts::open(c, l.part)?;
    if l.fixed {
        return Err(user("error.fixed_line"));
    }
    exec(c, "DELETE FROM price_lines WHERE id = ?1", [id])?;
    Ok(with(changed(c, l.part)?, "removed", l.row()))
}

pub fn restore_price(c: &Connection, removed: &Value) -> Rpc {
    let p = parts::open(c, check::id(removed, "part")?)?;
    put_price(c, p.id, removed, false)?;
    keep_quantities(c, &p, &p.quantities)?;
    changed(c, p.id)
}

/// Sets, raises or lowers the rates of the chosen quantities. A rate past an end stays at the end, and `clamped` counts those.
pub fn rates(c: &Connection, args: &Value) -> Rpc {
    let p = parts::open(c, check::id(args, "part")?)?;
    let how = choice(&args["how"], &["set", "up", "down"])?;
    let by = int(&args["bp"]).filter(|bp| (0..=cost::MARKUP_MOST_BP).contains(bp)).ok_or_else(|| user("error.bad_rate"))?;
    let chosen = check::quantities(&args["quantities"])?;
    if !chosen.iter().all(|q| p.quantities.contains(q)) {
        return Err(user("error.bad_quantity"));
    }
    let own_too = args["own_too"] == true;
    let mut clamped = 0;
    for mut l in price_lines(c, p.id)? {
        let most = if l.mode == "margin" { cost::MARGIN_MOST_BP } else { cost::MARKUP_MOST_BP };
        let mut now = Vec::with_capacity(p.quantities.len());
        for q in &p.quantities {
            let own = l.own.contains_key(&q.to_string());
            let rate = l.rate(*q);
            if !chosen.contains(q) || (own && !own_too) {
                now.push((*q, rate, own));
                continue;
            }
            let to = match how.as_str() {
                "set" => by,
                "up" => rate + by,
                _ => rate - by,
            };
            clamped += i64::from(!(0..=most).contains(&to));
            now.push((*q, to.clamp(0, most), true));
        }
        if now.iter().all(|(_, bp, _)| *bp == now[0].1) {
            (l.bp, l.own) = (now[0].1, Fields::new());
        } else {
            l.own = now.into_iter().filter(|(_, bp, own)| *own && *bp != l.bp).map(|(q, bp, _)| (q.to_string(), json!(bp))).collect();
        }
        l.store(c)?;
    }
    Ok(with(changed(c, p.id)?, "clamped", json!(clamped)))
}

pub fn unit(c: &Connection, args: &Value) -> Rpc {
    let mut p = parts::open(c, check::id(args, "part")?)?;
    let q = int(&args["quantity"]).filter(|q| p.quantities.contains(q)).ok_or_else(|| user("error.bad_quantity"))?;
    if args["e4"].is_null() {
        p.unit_prices.remove(&q.to_string());
    } else {
        let step = 10_i64.pow(4 - p.places());
        let e4 = int(&args["e4"]).filter(|v| (0..=TOP).contains(v) && v % step == 0).ok_or_else(|| user("error.bad_number"))?;
        p.unit_prices.insert(q.to_string(), json!(e4));
    }
    exec(c, "UPDATE parts SET unit_prices = ?2 WHERE id = ?1", (p.id, json!(p.unit_prices).to_string()))?;
    changed(c, p.id)
}

pub fn decimals(c: &Connection, args: &Value) -> Rpc {
    let p = parts::open(c, check::id(args, "part")?)?;
    let digits = int(&args["digits"]);
    if !(args["digits"].is_null() || digits.is_some_and(|d| (2..=4).contains(&d))) {
        return Err(user("error.bad_number"));
    }
    exec(c, "UPDATE parts SET decimals = ?2 WHERE id = ?1", (p.id, digits))?;
    changed(c, p.id)
}

pub fn confirm(c: &Connection, args: &Value) -> Rpc {
    let Some(p) = parts::load(c, check::id(args, "part")?)? else { return Ok(gone()) };
    let mut p = p.open()?;
    if int(&args["rev"]) != Some(p.rev) {
        return Ok(json!({ "conflict": { "rev": p.rev, "now": {} } }));
    }
    confirm_at(c, &mut p, now_ms())?;
    parts::full(c, p.id)
}

pub fn confirm_at(c: &Connection, p: &mut Part, at: i64) -> Out<()> {
    p.confirmed_at = Some(at);
    let t = table(c, p)?;
    let kept = json!({ "quantities": p.quantities, "make": t.makes, "material": t.sums.material, "inside": t.sums.inside, "outside": t.sums.outside, "total": t.sums.total, "unit_e4": t.price.unit_e4, "price": t.price.total });
    exec(c, "UPDATE parts SET confirmed_at = ?2, confirmed = ?3 WHERE id = ?1", (p.id, at, kept.to_string()))?;
    parts::set_status(c, p.id, "done")
}

pub fn reopen(c: &Connection, env: &Env, part: i64) -> Rpc {
    if parts::must(c, part)?.confirmed_at.is_none() {
        return Err(user("error.nothing"));
    }
    exec(c, "UPDATE parts SET confirmed_at = NULL, confirmed = NULL WHERE id = ?1", [part])?;
    parts::set_status(c, part, "active")?;
    crate::rules::look(c, env, part)?;
    parts::full(c, part)
}
