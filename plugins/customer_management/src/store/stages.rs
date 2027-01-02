//! The steps a deal goes through.
use super::text::filled;
use super::work::{fresh_id, retire_id};
use super::{Res, Work, bad, check, id_of, int, stop};
use crate::fields::REQUIRABLE;
use plugin_kit::db;
use plugin_kit::rpc::Out;
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{self, Value, json};
use std::collections::HashSet;

const MOST_OPEN: usize = 12;
const NAME: usize = 40;

#[derive(Debug, Clone)]
pub struct Stage {
    pub id: i64,
    pub name: String,
    /// open, won or lost.
    pub kind: String,
    pub prob: i64,
    pub color: i64,
    pub required: Vec<String>,
    pub folded: bool,
}

impl Stage {
    pub fn is_open(&self) -> bool {
        self.kind == "open"
    }

    /// `own` is the chance written on the deal itself.
    pub fn chance(&self, own: Option<i64>) -> i64 {
        if self.is_open() { own.unwrap_or(self.prob) } else { self.prob }
    }

    pub fn tag(&self) -> Value {
        json!({ "id": self.id, "name": self.name })
    }
}

/// In the order of the board: the open ones, won, lost.
pub fn stages(c: &Connection) -> Out<Vec<Stage>> {
    let sql = "SELECT id, name, kind, prob, color, required, folded FROM stages ORDER BY CASE kind WHEN 'open' THEN 0 WHEN 'won' THEN 1 ELSE 2 END, pos, id";
    let all = db::all(c, sql, [], |r| {
        let required: String = r.get(5)?;
        let required = serde_json::from_str(&required).unwrap_or_default();
        Ok(Stage { id: r.get(0)?, name: r.get(1)?, kind: r.get(2)?, prob: r.get(3)?, color: r.get(4)?, required, folded: r.get(6)? })
    })?;
    Ok(all)
}

pub fn json(c: &Connection) -> Out<Value> {
    let mut out = vec![];
    for (pos, s) in stages(c)?.into_iter().enumerate() {
        let deals = deals_in(c, s.id)?;
        out.push(json!({ "id": s.id, "name": s.name, "kind": s.kind, "prob": s.prob, "color": s.color, "pos": pos, "required": s.required, "folded": s.folded, "deals": deals }));
    }
    Ok(out.into())
}

/// Also those in the trash: they come back to their stage.
fn deals_in(c: &Connection, stage: i64) -> Out<i64> {
    Ok(db::count(c, "SELECT count(*) FROM records WHERE stage = ?1", [stage])?)
}

/// `was`: the stages the person had in front of them. When they are others by now, nothing is saved.
pub fn save(w: &Work, a: &Value) -> Res<Value> {
    let had = stages(w.c)?;
    let Some(rows) = a["stages"].as_array() else { return bad("stages", "bad.empty") };
    let shown = |s: &Stage| json!({ "id": s.id, "name": s.name, "prob": s.prob, "color": s.color, "required": s.required });
    if a["was"].is_array() && a["was"] != json!(had.iter().map(shown).collect::<Vec<_>>()) {
        return stop(json!({ "changed": true }));
    }
    let of = |row: &Value| int(&row["id"]).and_then(|id| had.iter().find(|s| s.id == id));
    if rows.iter().any(|r| !r["id"].is_null() && of(r).is_none()) {
        return bad("stages", "bad.stage");
    }
    let stay: HashSet<i64> = rows.iter().filter_map(|r| Some(of(r)?.id)).collect();
    let open = rows.iter().filter(|r| of(r).is_none_or(Stage::is_open)).count();
    if open == 0 || open > MOST_OPEN || stay.len() != rows.iter().filter(|r| of(r).is_some()).count() {
        return bad("stages", "bad.stage_count");
    }
    for gone in had.iter().filter(|s| s.is_open() && !stay.contains(&s.id)) {
        let n = deals_in(w.c, gone.id)?;
        if n > 0 {
            return stop(json!({ "blocked": { "id": gone.id, "name": gone.name, "n": n } }));
        }
        retire_id(w.c, "stages", gone.id)?;
        w.c.execute("DELETE FROM stages WHERE id = ?1", [gone.id])?;
    }
    for (pos, row) in rows.iter().enumerate() {
        put(w, pos as i64, row, of(row))?;
    }
    Ok(json!({ "stages": json(w.c)? }))
}

fn put(w: &Work, pos: i64, row: &Value, was: Option<&Stage>) -> Res<()> {
    let given = |k: &str| row.get(k).filter(|v| !v.is_null());
    let name = match given("name") {
        Some(v) => filled(v.as_str().unwrap_or_default()),
        None => was.map(|s| s.name.clone()),
    };
    let Some(name) = name else { return bad("name", "bad.empty") };
    if let Err(e) = check::plain(&name, NAME) {
        return bad("name", e);
    }
    let fixed = was.is_some_and(|s| !s.is_open());
    let prob = if fixed { was.map(|s| s.prob) } else { given("prob").map_or(was.map(|s| s.prob), int) };
    let Some(prob) = prob.filter(|p| (0..=100).contains(p)) else { return bad("prob", "bad.percent") };
    let color = given("color").map_or(Some(was.map_or(1, |s| s.color)), int);
    let Some(color) = color.filter(|c| (1..=8).contains(c)) else { return bad("color", "bad.choice") };
    let required = match given("required") {
        Some(v) => v.as_array().into_iter().flatten().filter_map(|k| k.as_str().map(String::from)).collect(),
        None => was.map(|s| s.required.clone()).unwrap_or_default(),
    };
    if required.iter().any(|k| !REQUIRABLE.contains(&k.as_str())) {
        return bad("required", "bad.choice");
    }
    let id = was.map_or_else(|| fresh_id(w.c, "stages"), |s| Ok(s.id))?;
    w.c.execute(
        "INSERT INTO stages (id, name, kind, prob, color, pos, required) VALUES (?1, ?2, 'open', ?3, ?4, ?5, ?6)
         ON CONFLICT (id) DO UPDATE SET name = excluded.name, prob = excluded.prob, color = excluded.color, pos = excluded.pos, required = excluded.required",
        (id, name, prob, color, pos, json!(required).to_string()),
    )?;
    Ok(())
}

pub fn fold(w: &Work, a: &Value) -> Res<Value> {
    w.c.execute("UPDATE stages SET folded = ?2 WHERE id = ?1", (id_of(a, "id")?, a["on"] == true))?;
    Ok(json!({}))
}
