//! Rows as they are kept, and the journal that takes a change back.
use crate::db;
use crate::model::{Fuel, built_in};
use crate::ports::Port;
use crate::rpc::Out;
use rusqlite::types::{Value as Sql, ValueRef};
use rusqlite::{Connection, Row, params, params_from_iter};
use serde_json::{Map, Value, json};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ship {
    pub id: i64,
    pub name: String,
    pub imo: Option<String>,
    pub kind: String,
    pub gt: i64,
    pub dwt: Option<i64>,
    pub ice: String,
    pub lng_main: String,
    pub lng_aux: String,
    pub sample: bool,
    pub rev: i64,
}

impl Ship {
    fn of(r: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Ship { id: r.get(0)?, name: r.get(1)?, imo: r.get(2)?, kind: r.get(3)?, gt: r.get(4)?, dwt: r.get(5)?, ice: r.get(6)?, lng_main: r.get(7)?, lng_aux: r.get(8)?, sample: r.get(9)?, rev: r.get(10)? })
    }

    pub fn json(&self) -> Value {
        json!({ "id": self.id, "name": self.name, "imo": self.imo, "kind": self.kind, "gt": self.gt, "dwt": self.dwt, "ice": self.ice, "lng_main": self.lng_main, "lng_aux": self.lng_aux, "sample": self.sample, "rev": self.rev })
    }
}

/// Fuel used, in kilograms.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Use {
    pub fuel: String,
    pub machine: String,
    pub kg: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    pub id: i64,
    pub ship: i64,
    pub at: i64,
    pub kind: String,
    pub port: Option<Port>,
    pub to_port: Option<Port>,
    pub purpose: String,
    /// Tenths of a nautical mile.
    pub dist: Option<i64>,
    pub cargo: Option<f64>,
    pub shore: Option<i64>,
    pub voyage_no: String,
    pub note: String,
    pub used: Vec<Use>,
    pub rob: Vec<(String, i64)>,
    pub taken: Vec<(String, i64)>,
    pub via: String,
    pub sample: bool,
    pub rev: i64,
}

pub fn uses(kept: &str) -> Vec<Use> {
    let v: Value = serde_json::from_str(kept).unwrap_or_default();
    let of = |u: &Value| Some(Use { fuel: u["f"].as_str()?.into(), machine: u["m"].as_str().unwrap_or("none").into(), kg: u["kg"].as_f64()? });
    v.as_array().into_iter().flatten().filter_map(of).collect()
}

pub fn kept_uses(list: &[Use]) -> String {
    Value::Array(list.iter().map(|u| json!({ "f": u.fuel, "m": u.machine, "kg": u.kg.round() as i64 })).collect()).to_string()
}

fn stock(kept: &str) -> Vec<(String, i64)> {
    let v: Value = serde_json::from_str(kept).unwrap_or_default();
    v.as_array().into_iter().flatten().filter_map(|u| Some((u["f"].as_str()?.into(), u["kg"].as_i64()?))).collect()
}

fn kept_stock(list: &[(String, i64)]) -> String {
    Value::Array(list.iter().map(|(f, kg)| json!({ "f": f, "kg": kg })).collect()).to_string()
}

const REPORT: &str = "id, ship, at, kind, port, to_port, purpose, dist, cargo, shore, voyage_no, note, used, rob, taken, via, sample, rev";

impl Report {
    fn of(r: &Row<'_>) -> rusqlite::Result<Self> {
        let text = |n: usize| r.get::<_, String>(n);
        Ok(Report {
            id: r.get(0)?,
            ship: r.get(1)?,
            at: r.get(2)?,
            kind: r.get(3)?,
            port: Port::load(&text(4)?),
            to_port: Port::load(&text(5)?),
            purpose: r.get(6)?,
            dist: r.get(7)?,
            cargo: r.get(8)?,
            shore: r.get(9)?,
            voyage_no: r.get(10)?,
            note: r.get(11)?,
            used: uses(&text(12)?),
            rob: stock(&text(13)?),
            taken: stock(&text(14)?),
            via: r.get(15)?,
            sample: r.get(16)?,
            rev: r.get(17)?,
        })
    }

    /// Tonnes and nautical miles, as the screen shows them.
    pub fn json(&self) -> Value {
        let t = |kg: f64| kg / 1000.0;
        let stock = |l: &[(String, i64)]| l.iter().map(|(f, kg)| json!({ "fuel": f, "t": t(*kg as f64) })).collect::<Vec<_>>();
        json!({ "id": self.id, "ship": self.ship, "at": self.at, "kind": self.kind, "port": self.port.as_ref().map(Port::json), "to_port": self.to_port.as_ref().map(Port::json),
            "purpose": self.purpose, "dist": self.dist.map(|d| d as f64 / 10.0), "cargo": self.cargo, "shore": self.shore, "voyage_no": self.voyage_no, "note": self.note,
            "used": self.used.iter().map(|u| json!({ "fuel": u.fuel, "machine": u.machine, "t": t(u.kg) })).collect::<Vec<_>>(),
            "rob": stock(&self.rob), "taken": stock(&self.taken), "via": self.via, "sample": self.sample, "rev": self.rev })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Offhire {
    pub id: i64,
    pub ship: i64,
    pub start: i64,
    pub stop: i64,
    pub reason: String,
    /// None: by the share of time.
    pub used: Option<Vec<Use>>,
    pub note: String,
    pub sample: bool,
    pub rev: i64,
}

impl Offhire {
    pub fn json(&self) -> Value {
        let used = self.used.as_ref().map(|l| l.iter().map(|u| json!({ "fuel": u.fuel, "machine": u.machine, "t": u.kg / 1000.0 })).collect::<Vec<_>>());
        json!({ "id": self.id, "ship": self.ship, "start": self.start, "stop": self.stop, "reason": self.reason, "used": used, "note": self.note, "sample": self.sample, "rev": self.rev })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Party {
    pub id: i64,
    pub ship: i64,
    pub name: String,
    pub start: i64,
    pub stop: Option<i64>,
    /// 1 is all of it.
    pub share: f64,
    pub eu: bool,
    pub uk: bool,
    pub fueleu: bool,
    pub sample: bool,
    pub rev: i64,
}

impl Party {
    pub fn json(&self) -> Value {
        json!({ "id": self.id, "ship": self.ship, "name": self.name, "start": self.start, "stop": self.stop, "share": (self.share * 1e4).round() / 100.0, "eu": self.eu, "uk": self.uk, "fueleu": self.fueleu, "sample": self.sample, "rev": self.rev })
    }
}

pub fn ships(c: &Connection) -> Out<Vec<Ship>> {
    Ok(db::all(c, "SELECT id, name, imo, kind, gt, dwt, ice, lng_main, lng_aux, sample, rev FROM ships ORDER BY id", [], Ship::of)?)
}

pub fn ship(c: &Connection, id: i64) -> Out<Option<Ship>> {
    Ok(ships(c)?.into_iter().find(|s| s.id == id))
}

/// In the order of time.
pub fn reports(c: &Connection, ship: i64) -> Out<Vec<Report>> {
    Ok(db::all(c, &format!("SELECT {REPORT} FROM reports WHERE ship = ?1 ORDER BY at"), [ship], Report::of)?)
}

pub fn report(c: &Connection, id: i64) -> Out<Option<Report>> {
    Ok(db::one(c, &format!("SELECT {REPORT} FROM reports WHERE id = ?1"), [id], Report::of)?)
}

pub fn report_at(c: &Connection, ship: i64, at: i64) -> Out<Option<Report>> {
    Ok(db::one(c, &format!("SELECT {REPORT} FROM reports WHERE ship = ?1 AND at = ?2"), [ship, at], Report::of)?)
}

pub fn offhires(c: &Connection, ship: i64) -> Out<Vec<Offhire>> {
    Ok(db::all(c, "SELECT id, ship, start, stop, reason, used, note, sample, rev FROM offhires WHERE ship = ?1 ORDER BY start", [ship], |r| {
        let used: String = r.get(5)?;
        Ok(Offhire { id: r.get(0)?, ship: r.get(1)?, start: r.get(2)?, stop: r.get(3)?, reason: r.get(4)?, used: (!used.is_empty()).then(|| uses(&used)), note: r.get(6)?, sample: r.get(7)?, rev: r.get(8)? })
    })?)
}

pub fn parties(c: &Connection, ship: i64) -> Out<Vec<Party>> {
    Ok(db::all(c, "SELECT id, ship, name, start, stop, share, eu, uk, fueleu, sample, rev FROM parties WHERE ship = ?1 ORDER BY start, id", [ship], |r| {
        Ok(Party { id: r.get(0)?, ship: r.get(1)?, name: r.get(2)?, start: r.get(3)?, stop: r.get(4)?, share: r.get::<_, i64>(5)? as f64 / 1e4, eu: r.get(6)?, uk: r.get(7)?, fueleu: r.get(8)?, sample: r.get(9)?, rev: r.get(10)? })
    })?)
}

/// `(carry, deficits, rev)` of a ship's year.
pub fn ship_year(c: &Connection, ship: i64, year: i64) -> Out<(f64, i64, i64)> {
    Ok(db::one(c, "SELECT carry, deficits, rev FROM ship_years WHERE id = ?1", [format!("{ship}:{year}")], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.unwrap_or((0.0, 1, 0)))
}

/// `(id, reason)` of the checks a person said are right.
pub fn confirms(c: &Connection, ship: i64) -> Out<Vec<(String, String)>> {
    Ok(db::all(c, "SELECT id, reason FROM confirms WHERE ship = ?1", [ship], |r| Ok((r.get(0)?, r.get(1)?)))?)
}

pub fn fuels(c: &Connection) -> Out<Vec<Fuel>> {
    let mut list = built_in();
    let own = db::all(c, "SELECT id, name, class, co2, ch4, n2o, slip, lcv, e, certified, rev FROM fuels ORDER BY rowid", [], |r| {
        Ok(Fuel { id: r.get(0)?, name: r.get(1)?, class: r.get(2)?, co2: r.get(3)?, ch4: r.get(4)?, n2o: r.get(5)?, slip: r.get(6)?, lcv: r.get(7)?, e: r.get(8)?, wtt: 0.0, certified: r.get(9)?, own: true, rev: r.get(10)? })
    })?;
    for f in own {
        match list.iter_mut().find(|b| b.id == f.id) {
            Some(b) => (b.slip, b.rev) = (f.slip, f.rev),
            // A fossil fuel's E is its well-to-tank value.
            None => list.push(Fuel { wtt: f.e.unwrap_or(0.0), ..f }),
        }
    }
    Ok(list)
}

// ---------- changing, with a way back ----------

/// Every row an action touched, as it was before.
#[derive(Default)]
pub struct Journal(Vec<(String, Sql, Value)>);

pub fn batch() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    format!("{:x}-{:x}-{}", crate::time::now(), std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed) + 1)
}

fn sql(v: &Value) -> Sql {
    match v {
        Value::Null => Sql::Null,
        Value::Bool(b) => Sql::Integer(i64::from(*b)),
        Value::Number(n) => n.as_i64().map_or_else(|| Sql::Real(n.as_f64().unwrap_or(0.0)), Sql::Integer),
        Value::String(s) => Sql::Text(s.clone()),
        other => Sql::Text(other.to_string()),
    }
}

/// A whole row as JSON, by its `id`.
pub fn row(c: &Connection, table: &str, id: &Sql) -> Out<Value> {
    let mut q = c.prepare_cached(&format!("SELECT * FROM {table} WHERE id = ?1"))?;
    let names: Vec<String> = q.column_names().map(String::from).collect();
    let mut rows = q.query([id])?;
    let Some(r) = rows.next()? else { return Ok(Value::Null) };
    let mut out = Map::new();
    for (n, name) in names.into_iter().enumerate() {
        let v = match r.get_ref(n)? {
            ValueRef::Integer(i) => json!(i),
            ValueRef::Real(f) => json!(f),
            ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
            _ => Value::Null,
        };
        out.insert(name, v);
    }
    Ok(Value::Object(out))
}

impl Journal {
    fn note(&mut self, c: &Connection, table: &str, id: &Sql) -> Out<()> {
        if !self.0.iter().any(|(t, i, _)| t == table && i == id) {
            let before = row(c, table, id)?;
            self.0.push((table.into(), id.clone(), before));
        }
        Ok(())
    }

    /// Adds a row and gives its id. `cols` may name the `id`.
    pub fn insert(&mut self, c: &Connection, table: &str, cols: &[(&str, Value)]) -> Out<i64> {
        let names: Vec<&str> = cols.iter().map(|(k, _)| *k).collect();
        let marks = vec!["?"; cols.len()].join(", ");
        c.execute(&format!("INSERT INTO {table} ({}) VALUES ({marks})", names.join(", ")), params_from_iter(cols.iter().map(|(_, v)| sql(v))))?;
        let given = cols.iter().find(|(k, _)| *k == "id").map(|(_, v)| sql(v));
        let id = c.last_insert_rowid();
        self.0.push((table.into(), given.unwrap_or(Sql::Integer(id)), Value::Null));
        Ok(id)
    }

    /// Changes a row and counts its `rev` up.
    pub fn update(&mut self, c: &Connection, table: &str, id: impl Into<Sql>, cols: &[(&str, Value)]) -> Out<()> {
        let id = id.into();
        self.note(c, table, &id)?;
        let set: Vec<String> = cols.iter().map(|(k, _)| format!("{k} = ?")).collect();
        let values = cols.iter().map(|(_, v)| sql(v)).chain([id]);
        c.execute(&format!("UPDATE {table} SET {}, rev = rev + 1 WHERE id = ?", set.join(", ")), params_from_iter(values))?;
        Ok(())
    }

    pub fn delete(&mut self, c: &Connection, table: &str, id: impl Into<Sql>) -> Out<()> {
        let id = id.into();
        self.note(c, table, &id)?;
        c.execute(&format!("DELETE FROM {table} WHERE id = ?1"), [&id])?;
        Ok(())
    }

    /// Keeps what is needed to take it all back, and gives the token for `undo`. Counts the change.
    pub fn close(self, c: &Connection) -> Out<String> {
        db::bump(c)?;
        let mut rows = vec![];
        for (table, id, before) in self.0 {
            let after = row(c, &table, &id)?["rev"].clone();
            let id = match id {
                Sql::Integer(i) => json!(i),
                Sql::Text(t) => json!(t),
                _ => Value::Null,
            };
            rows.push(json!({ "table": table, "id": id, "before": before, "after": after }));
        }
        let token = batch();
        c.execute("INSERT INTO undo (id, at, data) VALUES (?1, ?2, ?3)", params![token, crate::time::now(), Value::Array(rows).to_string()])?;
        c.execute("DELETE FROM undo WHERE at < ?1", [crate::time::now() - crate::time::DAY])?;
        Ok(token)
    }
}

/// Does what is kept still hang together? Putting an old row back can meet what came after it.
fn sound(c: &Connection) -> Out<bool> {
    const ORPHANS: &str = "SELECT (SELECT count(*) FROM reports WHERE ship NOT IN (SELECT id FROM ships)) + (SELECT count(*) FROM offhires WHERE ship NOT IN (SELECT id FROM ships))
        + (SELECT count(*) FROM parties WHERE ship NOT IN (SELECT id FROM ships)) + (SELECT count(*) FROM ship_years WHERE ship NOT IN (SELECT id FROM ships))
        + (SELECT count(*) FROM offhires a JOIN offhires b ON a.ship = b.ship AND a.id < b.id AND a.start < b.stop AND b.start < a.stop)
        + (SELECT count(*) FROM statements a JOIN statements b ON a.no = b.no AND a.version = b.version AND a.id < b.id)";
    if db::count(c, ORPHANS, [])? > 0 {
        return Ok(false);
    }
    for s in ships(c)? {
        let list: Vec<_> = parties(c, s.id)?.iter().map(|p| (p.start, p.stop, p.share)).collect();
        if crate::edit::most_shared(&list) > 1.0 + 1e-9 {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Are the fuels of the rows that came back still there?
fn fuels_known(c: &Connection, rows: &[Value]) -> Out<bool> {
    let ids: Vec<String> = fuels(c)?.into_iter().map(|f| f.id).collect();
    let lists = rows.iter().filter(|r| r["table"] == "reports" || r["table"] == "offhires").flat_map(|r| ["used", "rob", "taken"].map(|k| &r["before"][k]));
    let known = |kept: &str| serde_json::from_str::<Value>(kept).unwrap_or_default().as_array().into_iter().flatten().all(|u| ids.iter().any(|id| u["f"] == json!(id)));
    Ok(lists.filter_map(Value::as_str).all(known))
}

/// Takes an action back, all of it or nothing. False when something it touched has been changed since, or what it brings back no longer fits.
pub fn undo(c: &Connection, token: &str) -> Out<bool> {
    let Some(data) = db::one(c, "SELECT data FROM undo WHERE id = ?1", [token], |r| r.get::<_, String>(0))? else { return Ok(false) };
    let rows: Vec<Value> = serde_json::from_str(&data).unwrap_or_default();
    for r in &rows {
        if row(c, r["table"].as_str().unwrap_or_default(), &sql(&r["id"]))?["rev"] != r["after"] {
            return Ok(false);
        }
    }
    for r in rows.iter().filter(|r| r["table"] == "fuels" && r["before"].is_null()) {
        if crate::edit::fuel_used(c, r["id"].as_str().unwrap_or_default())? {
            return Ok(false);
        }
    }
    c.execute_batch("SAVEPOINT back")?;
    let fits = match put_back(c, &rows) {
        Ok(()) => sound(c)? && fuels_known(c, &rows)?,
        Err(rusqlite::Error::SqliteFailure(e, _)) if e.code == rusqlite::ErrorCode::ConstraintViolation => false,
        Err(e) => return Err(e.into()),
    };
    if !fits {
        c.execute_batch("ROLLBACK TO back; RELEASE back")?;
        return Ok(false);
    }
    c.execute_batch("RELEASE back")?;
    c.execute("DELETE FROM undo WHERE id = ?1", [token])?;
    db::bump(c)?;
    Ok(true)
}

fn put_back(c: &Connection, rows: &[Value]) -> rusqlite::Result<()> {
    let table = |r: &Value| r["table"].as_str().unwrap_or_default().to_string();
    for r in rows.iter().rev() {
        c.execute(&format!("DELETE FROM {} WHERE id = ?1", table(r)), [sql(&r["id"])])?;
    }
    let mut again = vec![];
    for r in rows.iter().rev() {
        let Some(b) = r["before"].as_object() else { continue };
        let names: Vec<&str> = b.keys().map(String::as_str).collect();
        // Newer than any rev a screen may still hold, so that a form opened before the undo is told.
        let rev = b.get("rev").and_then(Value::as_i64).unwrap_or(1);
        let next = rev.max(r["after"].as_i64().unwrap_or(0)) + 1;
        let values = b.iter().map(|(k, v)| if k == "rev" { Sql::Integer(next) } else { sql(v) });
        c.execute(&format!("INSERT INTO {} ({}) VALUES ({})", table(r), names.join(", "), vec!["?"; names.len()].join(", ")), params_from_iter(values))?;
        if r["table"] == "reports" {
            again.push((format!(":{}:{rev}", r["id"]), format!(":{}:{next}", r["id"])));
        }
    }
    // The report is as it was, so what a person said about it holds again.
    for (was, now) in again {
        c.execute("UPDATE confirms SET id = replace(id, ?1, ?2) WHERE id LIKE '%' || ?1", [was, now])?;
    }
    Ok(())
}

/// The columns of a report, for the journal.
pub fn report_cols(r: &Report) -> Vec<(&'static str, Value)> {
    let port = |p: &Option<Port>| json!(p.as_ref().map(Port::kept).unwrap_or_default());
    vec![
        ("ship", json!(r.ship)),
        ("at", json!(r.at)),
        ("kind", json!(r.kind)),
        ("port", port(&r.port)),
        ("to_port", port(&r.to_port)),
        ("purpose", json!(r.purpose)),
        ("dist", json!(r.dist)),
        ("cargo", json!(r.cargo)),
        ("shore", json!(r.shore)),
        ("voyage_no", json!(r.voyage_no)),
        ("note", json!(r.note)),
        ("used", json!(kept_uses(&r.used))),
        ("rob", json!(kept_stock(&r.rob))),
        ("taken", json!(kept_stock(&r.taken))),
        ("via", json!(r.via)),
        ("sample", json!(r.sample)),
    ]
}
