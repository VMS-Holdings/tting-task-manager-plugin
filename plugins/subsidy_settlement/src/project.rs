//! Projects: whose money it is, how long it may be spent, and which one the screen has open.
use crate::calc::{self, FUNDS, Funds, Settle};
use crate::rpc::{Out, bad, day, pick, text, user, won};
use crate::text::Say;
use crate::{checks, db, expense, files, util};
use rusqlite::{Connection, Row, params};
use serde_json::{Map, Value, json};
use std::path::Path;

const MOST: i64 = 50;
pub const LIMITS: [(&str, i64); 4] = [("goods_service", 20_000_000), ("build_general", 200_000_000), ("build_special", 100_000_000), ("build_other", 80_000_000)];
const SETTLE: [&str; 5] = ["interest", "income", "carry_in", "carry_in_used", "carry_out"];

#[derive(Debug, Clone, PartialEq)]
pub struct Project {
    pub id: i64,
    pub rev: i64,
    pub name: String,
    pub year: i64,
    pub start: String,
    pub end: String,
    pub taxed: bool,
    pub purpose: String,
    pub memo: String,
    pub sample: bool,
    pub due_months: i64,
    pub mode: String,
    pub unit: i64,
    pub funds: Funds,
    pub settle: Settle,
    pub limits: [i64; 4],
}

pub fn parse(s: &str) -> Value {
    serde_json::from_str(s).unwrap_or(Value::Null)
}

pub fn funds_of(v: &Value) -> Funds {
    FUNDS.map(|k| v[k].as_i64().unwrap_or(0))
}

/// Funds that hold something, for storage.
pub fn funds_text(f: &Funds) -> String {
    Value::Object(FUNDS.iter().zip(f).filter(|(_, n)| **n != 0).map(|(k, n)| (k.to_string(), json!(n))).collect()).to_string()
}

pub fn read_funds(v: &Value, at: &str) -> Out<Funds> {
    let mut out = Funds::default();
    for (i, k) in FUNDS.iter().enumerate() {
        out[i] = won(&v[*k], &format!("{at}.{k}"))?;
    }
    Ok(out)
}

impl Project {
    fn of(r: &Row<'_>) -> rusqlite::Result<Self> {
        let settle = parse(&r.get::<_, String>(14)?);
        let limits = parse(&r.get::<_, String>(15)?);
        let s = |k: &str| settle[k].as_i64().unwrap_or(0);
        Ok(Project {
            id: r.get(0)?,
            rev: r.get(1)?,
            name: r.get(2)?,
            year: r.get(3)?,
            start: r.get(4)?,
            end: r.get(5)?,
            taxed: r.get(6)?,
            purpose: r.get(7)?,
            memo: r.get(8)?,
            sample: r.get(9)?,
            due_months: r.get(10)?,
            mode: r.get(11)?,
            unit: r.get(12)?,
            funds: funds_of(&parse(&r.get::<_, String>(13)?)),
            settle: Settle { interest: s("interest"), income: s("income"), carry_in: s("carry_in"), carry_in_used: s("carry_in_used"), carry_out: s("carry_out") },
            limits: LIMITS.map(|(k, first)| limits[k].as_i64().unwrap_or(first)),
        })
    }

    /// The funds this project uses, and any other that `f` has money in.
    pub fn funds_json(&self, f: &Funds) -> Value {
        Value::Object((0..FUNDS.len()).filter(|i| self.funds[*i] > 0 || f[*i] != 0).map(|i| (FUNDS[i].to_string(), json!(f[i]))).collect())
    }

    pub fn settle_json(&self) -> Value {
        let s = self.settle;
        json!({ "interest": s.interest, "income": s.income, "carry_in": s.carry_in, "carry_in_used": s.carry_in_used, "carry_out": s.carry_out })
    }

    pub fn due(&self) -> String {
        calc::add_months(&self.end, self.due_months as u32)
    }

    pub fn json(&self, c: &Connection) -> Out<Value> {
        let due = self.due();
        let funds: Vec<Value> = FUNDS.iter().zip(self.funds).filter(|(_, n)| *n > 0).map(|(k, n)| json!({ "kind": k, "total": n })).collect();
        let limits: Map<String, Value> = LIMITS.iter().zip(self.limits).map(|((k, _), n)| (k.to_string(), json!(n))).collect();
        Ok(json!({
            "id": self.id, "rev": self.rev, "name": self.name, "year": self.year, "start": self.start, "end": self.end, "taxed": self.taxed,
            "purpose": self.purpose, "memo": self.memo, "sample": self.sample,
            "due_months": self.due_months, "due_days": calc::days_between(&util::today(), &due), "due_date": due,
            "alloc": { "mode": self.mode, "unit": self.unit }, "funds": funds, "total": calc::sum(&self.funds),
            "settle": self.settle_json(), "limits": limits,
            "expenses": db::count(c, "SELECT count(*) FROM expenses WHERE project_id = ?1", [self.id])?,
            "files": db::count(c, "SELECT count(*) FROM files WHERE project_id = ?1", [self.id])?,
        }))
    }
}

const COLS: &str = "id, rev, name, year, start, \"end\", taxed, purpose, memo, sample, due_months, alloc_mode, alloc_unit, funds, settle, limits";

pub fn get(c: &Connection, id: i64) -> Out<Option<Project>> {
    Ok(db::one(c, &format!("SELECT {COLS} FROM projects WHERE id = ?1"), [id], Project::of)?)
}

pub fn list(c: &Connection) -> Out<Vec<Project>> {
    Ok(db::all(c, &format!("SELECT {COLS} FROM projects ORDER BY id DESC"), [], Project::of)?)
}

/// The project the screen has open, else the newest one.
pub fn current(c: &Connection) -> Out<Option<Project>> {
    match db::setting(c, "project")?.as_i64().map(|id| get(c, id)).transpose()?.flatten() {
        Some(p) => Ok(Some(p)),
        None => Ok(list(c)?.into_iter().next()),
    }
}

/// The project named in the arguments, else the open one.
pub fn asked(c: &Connection, args: &Value) -> Out<Project> {
    match args["project"].as_i64() {
        Some(id) => get(c, id)?.ok_or_else(|| user("error.gone")),
        None => current(c)?.ok_or_else(|| user("error.no_project")),
    }
}

pub fn open(c: &Connection, id: i64) -> Out<Value> {
    get(c, id)?.ok_or_else(|| user("error.gone"))?;
    db::put_setting(c, "project", &json!(id))?;
    Ok(json!({}))
}

fn number(v: &Value, or: i64, from: i64, to: i64, at: &str) -> Out<i64> {
    if v.is_null() {
        return Ok(or);
    }
    v.as_i64().filter(|n| (from..=to).contains(n)).ok_or_else(|| bad("number", at))
}

/// What was sent over what is saved: a field that was not sent stays.
fn read(v: &Value, old: Option<&Project>) -> Out<Project> {
    let fresh = Project {
        id: 0, rev: 1, name: String::new(), year: 0, start: String::new(), end: String::new(), taxed: true, purpose: String::new(), memo: String::new(), sample: false,
        due_months: 2, mode: "auto".into(), unit: 1, funds: Funds::default(), settle: Settle::default(), limits: LIMITS.map(|(_, n)| n),
    };
    let mut p = old.cloned().unwrap_or(fresh);
    let has = |k: &str| !v[k].is_null();
    if has("name") {
        p.name = text(&v["name"], 100, "name")?;
    }
    for (k, to) in [("start", &mut p.start), ("end", &mut p.end)] {
        if has(k) {
            *to = day(&v[k], k)?;
        }
        if to.is_empty() && !p.name.is_empty() {
            return Err(bad("required", k));
        }
    }
    if p.name.is_empty() {
        return Err(bad("required", "name"));
    }
    if p.end < p.start {
        return Err(bad("period", "end"));
    }
    if has("purpose") {
        p.purpose = text(&v["purpose"], 500, "purpose")?;
    }
    if has("memo") {
        p.memo = text(&v["memo"], 1000, "memo")?;
    }
    p.taxed = v["taxed"].as_bool().unwrap_or(p.taxed);
    let first_year = if p.year > 0 { p.year } else { p.start[..4].parse().unwrap_or(0) };
    p.year = number(&v["year"], first_year, 1900, 2199, "year")?;
    p.due_months = number(&v["due_months"], p.due_months, 0, 12, "due_months")?;
    let mode = pick(&v["alloc"]["mode"], &["auto", "direct"], "alloc.mode")?;
    if !mode.is_empty() {
        p.mode = mode;
    }
    p.unit = number(&v["alloc"]["unit"], p.unit, 1, 10, "alloc.unit")?;
    if p.unit != 1 && p.unit != 10 {
        return Err(bad("number", "alloc.unit"));
    }
    if let Some(rows) = v["funds"].as_array() {
        p.funds = Funds::default();
        for (n, row) in rows.iter().enumerate() {
            let i = FUNDS.iter().position(|k| row["kind"] == *k).ok_or_else(|| bad("choice", &format!("funds.{n}.kind")))?;
            p.funds[i] = won(&row["total"], &format!("funds.{n}.total"))?;
        }
    }
    for (i, (k, _)) in LIMITS.iter().enumerate() {
        if !v["limits"][*k].is_null() {
            p.limits[i] = won(&v["limits"][*k], &format!("limits.{k}"))?;
        }
    }
    Ok(p)
}

/// `{id}`, or `{ask}` when the change of the tax status would divide saved expenses again, or `{conflict}`, or `{gone}`.
pub fn save(c: &Connection, v: &Value, sample: bool, say: Say) -> Out<Value> {
    let old = match v["id"].as_i64() {
        Some(id) => match get(c, id)? {
            Some(p) => Some(p),
            None => return Ok(json!({ "gone": true })),
        },
        None => None,
    };
    if let Some(p) = &old
        && v["rev"].as_i64().is_some_and(|rev| rev != p.rev)
    {
        return Ok(json!({ "conflict": { "now": p.json(c)? } }));
    }
    let p = read(v, old.as_ref())?;
    let limits: Map<String, Value> = LIMITS.iter().zip(p.limits).map(|((k, _), n)| (k.to_string(), json!(n))).collect();
    let limits = Value::Object(limits).to_string();
    if let Some(old) = old {
        let again = if old.taxed == p.taxed { vec![] } else { expense::payable_changes(c, &p)? };
        if !again.is_empty() && v["recalc"] != true {
            return Ok(json!({ "ask": { "recalc": again.len() } }));
        }
        c.execute(
            "UPDATE projects SET rev = rev + 1, name = ?2, year = ?3, start = ?4, \"end\" = ?5, taxed = ?6, purpose = ?7, memo = ?8, due_months = ?9,
             alloc_mode = ?10, alloc_unit = ?11, funds = ?12, limits = ?13 WHERE id = ?1",
            params![p.id, p.name, p.year, p.start, p.end, p.taxed, p.purpose, p.memo, p.due_months, p.mode, p.unit, funds_text(&p.funds), limits],
        )?;
        expense::divide_again(c, &p, &again, say)?;
        return Ok(json!({ "id": p.id }));
    }
    if db::count(c, "SELECT count(*) FROM projects", [])? >= MOST {
        return Err(user("error.too_many_projects"));
    }
    c.execute(
        "INSERT INTO projects (name, year, start, \"end\", taxed, purpose, memo, sample, due_months, alloc_mode, alloc_unit, funds, limits, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![p.name, p.year, p.start, p.end, p.taxed, p.purpose, p.memo, sample, p.due_months, p.mode, p.unit, funds_text(&p.funds), limits, util::now_ms()],
    )?;
    let id = c.last_insert_rowid();
    checks::seed(c, id, say)?;
    db::put_setting(c, "project", &json!(id))?;
    Ok(json!({ "id": id }))
}

pub fn save_settle(c: &Connection, p: &Project, v: &Value) -> Out<Value> {
    let mut out = p.settle_json();
    for k in SETTLE.iter().filter(|k| !v[**k].is_null()) {
        out[*k] = json!(won(&v[*k], k)?);
    }
    c.execute("UPDATE projects SET settle = ?2 WHERE id = ?1", params![p.id, out.to_string()])?;
    Ok(json!({}))
}

/// Everything of it goes, its files too. There is no way back.
pub fn delete(c: &Connection, id: i64, data: &Path) -> Out<Value> {
    let paths = files::paths(c, id)?;
    // Expenses point at evidence and at budget lines, which the cascade of the project may reach first.
    c.execute("DELETE FROM expenses WHERE project_id = ?1", [id])?;
    c.execute("DELETE FROM changes WHERE project_id = ?1", [id])?;
    if c.execute("DELETE FROM projects WHERE id = ?1", [id])? == 0 {
        return Err(user("error.gone"));
    }
    for p in paths {
        files::drop_kept(data, &p);
    }
    Ok(json!({}))
}

pub fn sample_id(c: &Connection) -> Out<Option<i64>> {
    Ok(db::one(c, "SELECT id FROM projects WHERE sample ORDER BY id DESC", [], |r| r.get(0))?)
}
