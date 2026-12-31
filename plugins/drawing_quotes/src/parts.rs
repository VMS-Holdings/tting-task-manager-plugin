//! A part to quote: what it is, its state, and everything the screen shows of it at once.
use crate::check::{self, choice, conflict, exec, gone, json_col, like, map_col, name_of, obj, text_of};
use crate::cost;
use crate::num::{self, LONGEST, NM, int, mm, thousandth};
use crate::setup::{self, Process, Stock};
use crate::{files, finding, lines, read, rules, similar};
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::types::Value as Sql;
use plugin_kit::rusqlite::{self, Connection, Row, params, params_from_iter};
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{Env, db, now_ms};

pub const STATUSES: [&str; 5] = ["new", "active", "hold", "done", "no_quote"];
pub const OUTCOMES: [&str; 3] = ["unknown", "won", "lost"];
pub const NOTE: usize = 4000;
/// Rows of the list of parts.
const SHOWN: i64 = 200;
/// Rows of one answer. `offset` gives the ones after them.
const MOST_SHOWN: i64 = 1000;
const WIDGET: i64 = 30;
const KNOWN: i64 = 100;
const STATEMENTS: usize = 64;
const MOST_FINISHES: usize = 20;
/// 10^12 mm² in 1/1000 mm².
const LARGEST_AREA: i64 = 1_000_000_000_000_000;
pub const TEXTS: [(&str, usize); 8] = [("number", 80), ("revision", 20), ("name", 200), ("customer", 120), ("quote_number", 60), ("assignee", 80), ("note", NOTE), ("material", 200)];

/// Past work: confirmed, with actual times, or from old records.
pub const PAST: &str = "(p.confirmed_at IS NOT NULL OR p.has_actual = 1 OR p.source = 'import')";
/// What the list of parts holds.
const LISTED: &str = "p.archived_at IS NULL AND p.source <> 'import'";

pub struct Part {
    pub id: i64,
    pub rev: i64,
    pub number: String,
    pub revision: String,
    pub name: String,
    pub customer: String,
    pub customer_ref: Value,
    pub quote_number: String,
    pub assignee: String,
    pub status: String,
    pub source: String,
    pub material_id: Option<i64>,
    pub material: String,
    pub family: String,
    pub process_id: Option<i64>,
    pub process: String,
    pub finishes: Value,
    pub x: Option<i64>,
    pub y: Option<i64>,
    pub z: Option<i64>,
    pub volume: Option<i64>,
    pub area: Option<i64>,
    pub unit: String,
    pub drawing_unit: String,
    pub drawing_unit_set: bool,
    pub quantities: Vec<i64>,
    pub yield_bp: i64,
    pub currency: String,
    pub decimals: Option<i64>,
    pub unit_prices: Map<String, Value>,
    pub note: String,
    pub caution: String,
    pub outcome: String,
    pub confirmed_at: Option<i64>,
    pub confirmed: Value,
    pub draft_from: Option<i64>,
    pub archived_at: Option<i64>,
    pub sample: bool,
    pub created_at: i64,
    /// The `rev` at which each field was last changed.
    changes: Map<String, Value>,
}

impl Part {
    fn read(r: &Row) -> rusqlite::Result<Self> {
        Ok(Part {
            id: r.get("id")?,
            rev: r.get("rev")?,
            number: r.get("number")?,
            revision: r.get("revision")?,
            name: r.get("name")?,
            customer: r.get("customer")?,
            customer_ref: json_col(r, "customer_ref")?,
            quote_number: r.get("quote_number")?,
            assignee: r.get("assignee")?,
            status: r.get("status")?,
            source: r.get("source")?,
            material_id: r.get("material_id")?,
            material: r.get("material")?,
            family: r.get("family")?,
            process_id: r.get("process_id")?,
            process: r.get("process")?,
            finishes: json_col(r, "finishes")?,
            x: r.get("x")?,
            y: r.get("y")?,
            z: r.get("z")?,
            volume: r.get("volume")?,
            area: r.get("area")?,
            unit: r.get("unit")?,
            drawing_unit: r.get("drawing_unit")?,
            drawing_unit_set: r.get("drawing_unit_set")?,
            quantities: json_col(r, "quantities")?.as_array().into_iter().flatten().filter_map(int).collect(),
            yield_bp: r.get("yield_bp")?,
            currency: r.get("currency")?,
            decimals: r.get("decimals")?,
            unit_prices: map_col(r, "unit_prices")?,
            note: r.get("note")?,
            caution: r.get("caution")?,
            outcome: r.get("outcome")?,
            confirmed_at: r.get("confirmed_at")?,
            confirmed: json_col(r, "confirmed")?,
            draft_from: r.get("draft_from")?,
            archived_at: r.get("archived_at")?,
            sample: r.get("sample")?,
            created_at: r.get("created_at")?,
            changes: map_col(r, "changes")?,
        })
    }

    pub fn digits(&self) -> u32 {
        num::digits(&self.currency)
    }

    /// Decimals of a unit price.
    pub fn places(&self) -> u32 {
        self.decimals.and_then(|d| u32::try_from(d).ok()).unwrap_or(self.digits())
    }

    pub fn sides(&self) -> Option<[i64; 3]> {
        Some([self.x?, self.y?, self.z?])
    }

    /// The three from small to large.
    pub fn sorted(&self) -> Option<[i64; 3]> {
        let mut all = self.sides()?;
        all.sort_unstable();
        Some(all)
    }

    pub fn at(&self) -> i64 {
        self.confirmed_at.unwrap_or(self.created_at)
    }

    pub fn open(self) -> Out<Self> {
        if self.confirmed_at.is_some() { Err(user("error.confirmed")) } else { Ok(self) }
    }

    /// Without what other tables hold.
    pub fn json(&self) -> Out<Value> {
        let removal = self.volume.zip(self.sides()).map(|(v, s)| cost::removal(v, s)).transpose()?;
        Ok(json!({ "id": self.id, "rev": self.rev, "number": self.number, "revision": self.revision, "name": self.name, "customer": self.customer,
            "customer_ref": self.customer_ref, "quote_number": self.quote_number, "assignee": self.assignee, "status": self.status, "source": self.source,
            "material_id": self.material_id, "material": self.material, "family": self.family, "process_id": self.process_id, "process": self.process,
            "finishes": self.finishes, "x": mm(self.x), "y": mm(self.y), "z": mm(self.z), "volume": thousandth(self.volume), "removal_bp": removal,
            "area": thousandth(self.area), "unit": self.unit, "drawing_unit": self.drawing_unit, "drawing_unit_set": self.drawing_unit_set,
            "quantities": self.quantities, "yield_bp": self.yield_bp, "currency": self.currency, "digits": self.digits(), "decimals": self.decimals,
            "note": self.note, "caution": self.caution, "outcome": self.outcome, "confirmed_at": self.confirmed_at, "archived_at": self.archived_at, "sample": self.sample }))
    }
}

pub fn load(c: &Connection, id: i64) -> Out<Option<Part>> {
    Ok(db::one(c, "SELECT * FROM parts WHERE id = ?1", [id], Part::read)?)
}

pub fn must(c: &Connection, id: i64) -> Out<Part> {
    load(c, id)?.ok_or_else(|| user("error.gone"))
}

/// One that may be changed.
pub fn open(c: &Connection, id: i64) -> Out<Part> {
    must(c, id)?.open()
}

pub fn full(c: &Connection, id: i64) -> Rpc {
    let Some(p) = load(c, id)? else { return Ok(gone()) };
    let mut v = p.json()?;
    v["twin"] = twin(c, &p)?;
    v["files"] = json!(files::of_part(c, id)?);
    v["suggestions"] = read::suggestions(c, id)?;
    v["findings"] = json!(finding::of_part(c, id)?);
    v["reviews"] = json!(rules::reviews(c, id)?);
    v["cost"] = lines::table(c, &p)?.json(c, &p)?;
    v["similar"] = similar::count(c, &p)?;
    Ok(json!({ "part": v }))
}

fn twin(c: &Connection, p: &Part) -> Rpc {
    if p.number.is_empty() {
        return Ok(Value::Null);
    }
    let found = db::one(c, "SELECT id, number FROM parts WHERE number = ?1 AND revision = ?2 AND id <> ?3 AND sample = ?4 ORDER BY id DESC LIMIT 1", (&p.number, &p.revision, p.id, p.sample), |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "number": r.get::<_, String>(1)? }))
    })?;
    Ok(found.unwrap_or(Value::Null))
}

pub fn touch(c: &Connection, part: i64) -> Out<()> {
    exec(c, "UPDATE parts SET rev = rev + 1, changed_at = ?2 WHERE id = ?1", (part, now_ms()))?;
    Ok(db::bump(c)?)
}

/// Work on the cost has begun.
pub fn begin(c: &Connection, p: &Part) -> Out<()> {
    if p.status == "new" { set_status(c, p.id, "active") } else { Ok(()) }
}

pub fn set_status(c: &Connection, part: i64, status: &str) -> Out<()> {
    exec(
        c,
        "UPDATE parts SET status_before = CASE WHEN ?2 = 'no_quote' AND status <> 'no_quote' THEN status WHEN ?2 = 'no_quote' THEN status_before END, status = ?2 WHERE id = ?1",
        (part, status),
    )?;
    touch(c, part)
}

/// One part. `set` has the fields of `part.change`, and `process` by its name.
pub fn insert(c: &Connection, set: &Value, source: &str, batch: &str) -> Out<i64> {
    // Two thousand old records come in at once, each with more statements than are kept without this.
    c.set_prepared_statement_cache_capacity(STATEMENTS);
    let d = setup::of_new_part(c)?;
    let now = now_ms();
    exec(
        c,
        "INSERT INTO parts (source, batch, currency, drawing_unit, unit, quantities, created_at, changed_at) VALUES (?1, ?2, ?3, ?4, ?4, ?5, ?6, ?6)",
        params![source, batch, d["currency"].as_str(), d["drawing_unit"].as_str(), d["quantities"].to_string(), now],
    )?;
    let id = c.last_insert_rowid();
    lines::add_all_line(c, id, 0)?;
    let mut set = set.as_object().cloned().unwrap_or_default();
    let process = set.remove("process");
    if set.is_empty() {
        db::bump(c)?;
    } else {
        apply(c, &must(c, id)?, &set)?;
    }
    if let Some(name) = process {
        let name = text_of(&name, 200)?;
        let known: Option<i64> = db::one(c, "SELECT id FROM processes WHERE name = ?1 COLLATE NOCASE AND sample = 0", [&name], |r| r.get(0))?;
        exec(c, "UPDATE parts SET process = ?2, process_id = ?3 WHERE id = ?1", (id, name, known))?;
    }
    Ok(id)
}

pub fn add(c: &Connection, env: &Env) -> Rpc {
    let id = insert(c, &json!({}), "blank", "")?;
    rules::look(c, env, id)?;
    full(c, id)
}

/// Saves the sent fields when none of them was changed since `rev`. Another field that changed does not stand in the way: a drawing
/// that is being read moves `rev` while the person types.
pub fn change(c: &Connection, env: &Env, args: &Value) -> Rpc {
    let Some(p) = load(c, check::id(args, "id")?)? else { return Ok(gone()) };
    let set = obj(&args["set"])?;
    let p = p.open()?;
    let seen = int(&args["rev"]).unwrap_or(0);
    let newer = |k: &String| p.changes.get(k).and_then(int).is_some_and(|at| at > seen);
    if seen > p.rev || set.keys().any(newer) {
        return Ok(conflict(p.rev, set, &p.json()?));
    }
    apply(c, &p, set)?;
    lines::settle(c, p.id)?;
    rules::look(c, env, p.id)?;
    full(c, p.id)
}

/// Fields of a part as `part.change` has them, without asking what was seen.
pub fn set(c: &Connection, part: i64, set: &Value) -> Out<()> {
    apply(c, &open(c, part)?, obj(set)?)
}

/// Fields that change together: a change of one is a change of the other for whoever still sees the old value.
fn moves(field: &str) -> &[&str] {
    match field {
        "material" | "material_id" => &["material", "material_id"],
        "volume" | "removal_bp" => &["volume", "removal_bp"],
        "customer" | "customer_ref" => &["customer", "customer_ref"],
        _ => &[],
    }
}

fn side(v: &Value) -> Out<Option<i64>> {
    if v.is_null() {
        return Ok(None);
    }
    let nm = v.as_f64().and_then(|v| num::stored(v, NM as f64)).filter(|n| (1..=LONGEST).contains(n));
    nm.map(Some).ok_or_else(|| user("error.bad_size"))
}

fn space(v: &Value, most: i64) -> Out<Option<i64>> {
    if v.is_null() {
        return Ok(None);
    }
    let n = v.as_f64().and_then(|v| num::stored(v, 1000.0)).filter(|n| (1..=most).contains(n));
    n.map(Some).ok_or_else(|| user("error.bad_size"))
}

fn apply(c: &Connection, p: &Part, set: &Map<String, Value>) -> Out<()> {
    let mut cols: Vec<(&str, Sql)> = vec![];
    let mut sides = [p.x, p.y, p.z];
    let mut volume = p.volume;
    for (k, v) in set {
        match k.as_str() {
            "material" => {}
            "status" => {
                let status = choice(v, &["new", "active", "hold", "no_quote"])?;
                if status != p.status {
                    set_status(c, p.id, &status)?;
                }
            }
            "customer_ref" => {
                let kept = match v {
                    Value::Null => Sql::Null,
                    v => Sql::Text(json!({ "plugin": name_of(&v["plugin"], 80)?, "id": name_of(&v["id"], 200)? }).to_string()),
                };
                cols.push(("customer_ref", kept));
            }
            "material_id" => {
                let found = int(v).map(|id| setup::stock(c, id)?.ok_or_else(|| user("error.gone"))).transpose()?;
                cols.extend(material_cols(found.as_ref(), ""));
            }
            "finishes" => {
                let all = v.as_array().ok_or_else(|| user("error.failed"))?;
                if all.len() > MOST_FINISHES {
                    return Err(user("error.too_many"));
                }
                let all = all.iter().map(|f| name_of(f, 80)).collect::<Out<Vec<_>>>()?;
                cols.push(("finishes", Sql::Text(json!(all).to_string())));
            }
            "x" => sides[0] = side(v)?,
            "y" => sides[1] = side(v)?,
            "z" => sides[2] = side(v)?,
            "volume" => volume = space(v, i64::MAX)?,
            "removal_bp" => {}
            "area" => cols.push(("area", space(v, LARGEST_AREA)?.into())),
            "unit" => cols.push(("unit", choice(v, &setup::UNITS)?.into())),
            "drawing_unit" => cols.extend([("drawing_unit", Sql::Text(choice(v, &setup::UNITS)?)), ("drawing_unit_set", 1.into())]),
            "quantities" => {
                let all = check::quantities(v)?;
                lines::keep_quantities(c, p, &all)?;
                cols.push(("quantities", Sql::Text(json!(all).to_string())));
            }
            "yield_bp" => cols.push(("yield_bp", check::yield_bp(v)?.into())),
            "currency" => {
                let to = setup::currency(v)?;
                if to != p.currency {
                    lines::drop_money(c, p)?;
                    cols.push(("currency", to.into()));
                }
            }
            "outcome" => cols.push(("outcome", choice(v, &OUTCOMES)?.into())),
            other => {
                let (field, most) = TEXTS.iter().find(|(f, _)| *f == other).ok_or_else(|| user("error.failed"))?;
                cols.push((field, text_of(v, *most)?.into()));
            }
        }
    }
    if let Some(v) = set.get("material").filter(|_| set.get("material_id").is_none_or(Value::is_null)) {
        let name = text_of(v, 200)?;
        let found = if name.is_empty() { None } else { setup::stock_named(c, &name, p.sample)? };
        cols.extend(material_cols(found.as_ref(), &name));
    }
    if set.contains_key("customer") && !set.contains_key("customer_ref") {
        cols.push(("customer_ref", Sql::Null));
    }
    let whole = if let [Some(x), Some(y), Some(z)] = sides { Some([x, y, z]) } else { None };
    if let Some(v) = set.get("removal_bp").filter(|_| !set.contains_key("volume")) {
        volume = match int(v) {
            None => None,
            Some(bp) if !(0..10_000).contains(&bp) => return Err(user("error.bad_rate")),
            Some(bp) => Some(cost::volume_after(bp, whole.ok_or_else(|| user("error.bad_size"))?)?),
        };
    }
    if let Some((v, sides)) = volume.zip(whole) && !cost::holds(v, sides)? {
        return Err(user("error.bad_volume"));
    }
    let mut sorted = whole;
    if let Some(s) = &mut sorted {
        s.sort_unstable();
    }
    cols.extend([("x", sides[0].into()), ("y", sides[1].into()), ("z", sides[2].into()), ("volume", volume.into())]);
    cols.extend(["dim_s", "dim_m", "dim_l"].into_iter().enumerate().map(|(i, k)| (k, sorted.map(|s| s[i]).into())));
    let rev = db::count(c, "SELECT rev FROM parts WHERE id = ?1", [p.id])? + 1;
    let mut changes = p.changes.clone();
    for k in set.keys() {
        changes.insert(k.clone(), json!(rev));
        changes.extend(moves(k).iter().map(|k| (k.to_string(), json!(rev))));
    }
    cols.push(("changes", Sql::Text(Value::Object(changes).to_string())));
    let names: Vec<String> = cols.iter().enumerate().map(|(i, (k, _))| format!("{k} = ?{}", i + 1)).collect();
    let sql = format!("UPDATE parts SET {} WHERE id = ?{}", names.join(", "), names.len() + 1);
    exec(c, &sql, params_from_iter(cols.into_iter().map(|(_, v)| v).chain([p.id.into()])))?;
    touch(c, p.id)
}

fn material_cols(found: Option<&Stock>, name: &str) -> [(&'static str, Sql); 3] {
    [("material_id", found.map(|f| f.id).into()), ("material", found.map_or(name, |f| &f.name).to_string().into()), ("family", found.map_or("", |f| &f.family).to_string().into())]
}

/// `keep`: only the process changes, the lines stay.
pub fn set_process(c: &Connection, part: i64, process: i64, keep: bool) -> Out<()> {
    let p = open(c, part)?;
    let to = setup::process(c, process)?.ok_or_else(|| user("error.gone"))?;
    if !keep {
        lines::from_process(c, &p, &to)?;
    }
    let rev = p.rev + 1;
    let mut changes = p.changes.clone();
    changes.insert("process".into(), json!(rev));
    let yield_bp = if keep { p.yield_bp } else { to.yield_bp };
    exec(c, "UPDATE parts SET process_id = ?2, process = ?3, yield_bp = ?4, changes = ?5 WHERE id = ?1", (part, to.id, &to.name, yield_bp, Value::Object(changes).to_string()))?;
    touch(c, part)
}

pub fn process(c: &Connection, env: &Env, args: &Value) -> Rpc {
    let Some(p) = load(c, check::id(args, "id")?)? else { return Ok(gone()) };
    let p = p.open()?;
    let seen = int(&args["rev"]).unwrap_or(0);
    if seen > p.rev || p.changes.get("process").and_then(int).is_some_and(|at| at > seen) {
        return Ok(json!({ "conflict": { "rev": p.rev, "now": { "process": p.process_id } } }));
    }
    set_process(c, p.id, check::id(args, "process")?, args["how"] == "keep")?;
    lines::settle(c, p.id)?;
    rules::look(c, env, p.id)?;
    full(c, p.id)
}

pub fn suggestion(c: &Connection, env: &Env, args: &Value) -> Rpc {
    let Some(p) = load(c, check::id(args, "id")?)? else { return Ok(gone()) };
    let p = p.open()?;
    let (field, state) = (s(args, "field"), choice(&args["state"], &["accepted", "rejected", "open"])?);
    let found: String = db::one(c, "SELECT value FROM suggestions WHERE part_id = ?1 AND field = ?2", (p.id, &field), |r| r.get(0))?.ok_or_else(|| user("error.gone"))?;
    if state == "accepted" {
        let value = if args["value"].is_null() { json!(found) } else { args["value"].clone() };
        let value = match field.as_str() {
            "x" | "y" | "z" => match &value {
                Value::String(t) => json!(t.trim().parse::<f64>().map_err(|_| user("error.bad_number"))?),
                v => v.clone(),
            },
            "material" => {
                let name = name_of(&value, 200)?;
                if setup::stock_named(c, &name, p.sample)?.is_none() {
                    setup::add_stock(c, &name, p.sample)?;
                }
                json!(name)
            }
            _ => value,
        };
        apply(c, &p, &Map::from_iter([(field.clone(), value)]))?;
    }
    exec(c, "UPDATE suggestions SET state = ?3 WHERE part_id = ?1 AND field = ?2", (p.id, field, state))?;
    touch(c, p.id)?;
    lines::settle(c, p.id)?;
    rules::look(c, env, p.id)?;
    full(c, p.id)
}

pub fn archive(c: &Connection, id: i64, on: bool) -> Rpc {
    must(c, id)?;
    exec(c, "UPDATE parts SET archived_at = ?2 WHERE id = ?1", (id, on.then(now_ms)))?;
    touch(c, id)?;
    Ok(json!({ "ok": true }))
}

/// Only what is archived. Gives the folders nothing refers to any more.
pub fn delete(c: &Connection, id: i64) -> Out<Vec<String>> {
    if must(c, id)?.archived_at.is_none() {
        return Err(user("error.not_archived"));
    }
    let folders = files::folders(c, id)?;
    exec(c, "DELETE FROM parts WHERE id = ?1", [id])?;
    db::bump(c)?;
    Ok(folders)
}

/// A new part with the cost of a past one, without its prices, files and actual times.
pub fn from_history(c: &Connection, env: &Env, from: i64) -> Rpc {
    let old = must(c, from)?;
    let now = now_ms();
    exec(
        c,
        "INSERT INTO parts (number, revision, name, customer, customer_ref, source, material_id, material, family, process_id, process, finishes, x, y, z, dim_s, dim_m, dim_l,
           volume, area, unit, drawing_unit, drawing_unit_set, quantities, yield_bp, currency, draft_from, sample, created_at, changed_at)
         SELECT number, revision, name, customer, customer_ref, 'history', material_id, material, family, process_id, process, finishes, x, y, z, dim_s, dim_m, dim_l,
           volume, area, unit, drawing_unit, drawing_unit_set, quantities, yield_bp, currency, id, sample, ?2, ?2 FROM parts WHERE id = ?1",
        (from, now),
    )?;
    let id = c.last_insert_rowid();
    lines::add_all_line(c, id, 0)?;
    lines::copy(c, &old, &must(c, id)?, true)?;
    rules::look(c, env, id)?;
    db::bump(c)?;
    full(c, id)
}

/// Where a part stands, or what is in the way of its price.
fn why(c: &Connection, r: &Listed) -> Out<Value> {
    let (key, n) = match r.status.as_str() {
        "done" | "hold" | "no_quote" => (r.status.as_str(), 0),
        _ if r.reading => ("reading", 0),
        _ if r.bare => ("no_info", 0),
        _ if r.reviews > 0 => ("reviews", r.reviews),
        _ if r.lines == 0 || lines::table(c, &must(c, r.id)?)?.missing() > 0 => ("no_cost", 0),
        _ => ("price", 0),
    };
    Ok(json!({ "key": key, "n": n }))
}

struct Listed {
    id: i64,
    status: String,
    reading: bool,
    bare: bool,
    reviews: i64,
    lines: i64,
    row: Value,
}

const LIST: &str = "SELECT p.id, p.status, p.number, p.revision, p.name, p.customer, p.quote_number, p.sample, p.confirmed_at,
    p.material = '' OR p.process = '' OR p.dim_s IS NULL AS bare,
    EXISTS (SELECT 1 FROM files f WHERE f.part_id = p.id AND f.state = 'reading') AS reading,
    (SELECT f.id FROM files f WHERE f.part_id = p.id ORDER BY f.is_main DESC, f.id LIMIT 1) AS file,
    (SELECT f.name FROM files f WHERE f.part_id = p.id ORDER BY f.is_main DESC, f.id LIMIT 1) AS file_name,
    (SELECT count(*) FROM reviews v WHERE v.part_id = p.id AND v.state = 'open') AS reviews,
    (SELECT count(*) FROM material_lines m WHERE m.part_id = p.id) + (SELECT count(*) FROM operations o WHERE o.part_id = p.id) AS lines
    FROM parts p";

fn listed(c: &Connection, sql: &str, p: impl rusqlite::Params) -> Out<Vec<Value>> {
    let rows = db::all(c, sql, p, |r| {
        let row = json!({ "id": r.get::<_, i64>("id")?, "number": r.get::<_, String>("number")?, "revision": r.get::<_, String>("revision")?, "name": r.get::<_, String>("name")?,
            "customer": r.get::<_, String>("customer")?, "quote_number": r.get::<_, String>("quote_number")?, "status": r.get::<_, String>("status")?,
            "file": r.get::<_, Option<i64>>("file")?, "file_name": r.get::<_, Option<String>>("file_name")?, "sample": r.get::<_, bool>("sample")?, "confirmed_at": r.get::<_, Option<i64>>("confirmed_at")? });
        Ok(Listed { id: r.get("id")?, status: r.get("status")?, reading: r.get("reading")?, bare: r.get("bare")?, reviews: r.get("reviews")?, lines: r.get("lines")?, row })
    })?;
    rows.into_iter()
        .map(|mut r| {
            r.row["why"] = why(c, &r)?;
            Ok(r.row)
        })
        .collect()
}

/// The rows of the list, how many there are, and whether there are more after them.
pub fn list(c: &Connection, args: &Value) -> Out<(Vec<Value>, i64, bool)> {
    let limit = int(&args["limit"]).unwrap_or(SHOWN).clamp(1, MOST_SHOWN);
    let offset = int(&args["offset"]).unwrap_or(0).max(0);
    let (q, status, customer) = (s(args, "q"), s(args, "status"), s(args, "customer"));
    let fits = format!(
        "{LISTED} AND (?1 = '' OR p.status = ?1) AND (?2 = '' OR p.customer = ?2)
         AND (?3 = '' OR p.number LIKE ?4 ESCAPE '\\' OR p.name LIKE ?4 ESCAPE '\\' OR p.customer LIKE ?4 ESCAPE '\\' OR p.quote_number LIKE ?4 ESCAPE '\\'
              OR EXISTS (SELECT 1 FROM files f WHERE f.part_id = p.id AND f.name LIKE ?4 ESCAPE '\\'))"
    );
    let total = db::count(c, &format!("SELECT count(*) FROM parts p WHERE {fits}"), (&status, &customer, &q, like(&q)))?;
    let rows = listed(c, &format!("{LIST} WHERE {fits} ORDER BY p.created_at DESC, p.id DESC LIMIT {limit} OFFSET {offset}"), (&status, &customer, &q, like(&q)))?;
    let more = offset + (rows.len() as i64) < total;
    Ok((rows, total, more))
}

pub fn counts(c: &Connection) -> Rpc {
    let mut out = json!({});
    for k in STATUSES {
        out[k] = json!(0);
    }
    for (status, n) in db::all(c, &format!("SELECT p.status, count(*) FROM parts p WHERE {LISTED} GROUP BY p.status"), [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
        out[status] = json!(n);
    }
    out["archived"] = json!(db::count(c, "SELECT count(*) FROM parts WHERE archived_at IS NOT NULL", [])?);
    out["history"] = json!(db::count(c, &format!("SELECT count(*) FROM parts p WHERE p.archived_at IS NULL AND {PAST}"), [])?);
    Ok(out)
}

pub fn samples(c: &Connection) -> Out<i64> {
    Ok(db::count(c, "SELECT count(*) FROM parts WHERE sample = 1", [])?)
}

pub fn today(c: &Connection) -> Out<String> {
    Ok(c.query_row("SELECT date('now', 'localtime')", [], |r| r.get(0))?)
}

pub fn day_of(c: &Connection, ms: i64) -> Out<String> {
    Ok(c.query_row("SELECT date(?1, 'unixepoch', 'localtime')", [ms / 1000], |r| r.get(0))?)
}

/// Names written before, the last ones first.
fn known(c: &Connection, from: &str) -> Out<Vec<String>> {
    Ok(db::all(c, &format!("SELECT name FROM ({from}) WHERE name <> '' GROUP BY name ORDER BY max(id) DESC LIMIT {KNOWN}"), [], |r| r.get(0))?)
}

pub fn known_people(c: &Connection) -> Out<Vec<String>> {
    known(c, "SELECT assignee AS name, id FROM parts UNION ALL SELECT assignee, 0 FROM rules UNION ALL SELECT assignee, 0 FROM reviews")
}

pub fn state(c: &Connection, args: &Value) -> Rpc {
    let (parts, total, more) = list(c, args)?;
    let currencies: Vec<Value> = num::CURRENCIES.iter().map(|(code, digits)| json!({ "code": code, "digits": digits })).collect();
    Ok(json!({ "rev": db::rev(c)?, "today": today(c)?, "defaults": setup::defaults(c)?, "counts": counts(c)?, "sample": samples(c)?, "total": total, "parts": parts, "more": more,
        "processes": setup::processes(c)?.iter().map(Process::json).collect::<Vec<_>>(), "materials": setup::stocks(c)?.iter().map(Stock::json).collect::<Vec<_>>(),
        "currencies": currencies, "known": { "customers": known(c, "SELECT customer AS name, id FROM parts")?, "people": known_people(c)? }, "searches": similar::searches(c)? }))
}

/// For the widget: what still needs a price, the oldest first. Made-up parts count only when there are no others.
pub fn summary(c: &Connection) -> Rpc {
    let waiting = format!("{LISTED} AND p.status IN ('new', 'active') AND p.sample = ?1");
    let count = |sample: bool| db::count(c, &format!("SELECT count(*) FROM parts p WHERE {waiting}"), [sample]);
    let own = db::count(c, "SELECT count(*) FROM parts WHERE sample = 0", [])?;
    let sample = own == 0;
    let open = count(sample)?;
    let rows = listed(c, &format!("{LIST} WHERE {waiting} ORDER BY p.created_at, p.id LIMIT {WIDGET}"), [sample])?;
    let items: Vec<Value> = rows.iter().map(|r| json!({ "id": r["id"], "number": r["number"], "name": r["name"], "file_name": r["file_name"], "why": r["why"] })).collect();
    Ok(json!({ "open": open, "sample": if sample { open } else { 0 }, "items": items }))
}
