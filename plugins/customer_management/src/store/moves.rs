//! A deal going to another stage, and its place among the cards there.
use super::rows::Row;
use super::stages::{Stage, stages};
use super::work::Table::{Records, StageLog};
use super::{How, Res, Stop, Work, act_change, ids_of, int, links, records, stop, value_text};
use crate::cx::iso;
use plugin_kit::db;
use plugin_kit::rpc::Out;
use plugin_kit::serde_json::{Value, json};
use std::collections::BTreeSet;

/// Closer than this, two cards leave no room between them.
const TIGHT: f64 = 1e-6;

pub fn deal_move(w: &Work, a: &Value) -> Res<Value> {
    let ids = ids_of(&a["ids"]);
    let rows = records::all_live(w, &ids)?;
    let Some(to) = stage_of(w, &a["stage"])?.filter(|_| rows.iter().all(|r| r.kind == "deal")) else { return super::bad("stage", "bad.stage") };
    if let ([row], Some(was)) = (rows.as_slice(), int(&a["was"]))
        && row.int("stage") != Some(was)
    {
        let now = &row.v["stage"];
        return stop(json!({ "clash": { "field": "stage", "now": now, "now_text": value_text(w.cx, w.c, "deal", "stage", now) } }));
    }
    let places = places(w, to.id, a.get("before"), &ids)?;
    let mut set = super::object(&a["fill"]);
    set.insert("stage".into(), json!(to.id));
    let mut missing = BTreeSet::new();
    for (row, pos) in rows.iter().zip(places) {
        match records::change(w, row, &set, &json!({}), Some(pos)) {
            Err(Stop::Answer(v)) if v["missing"].is_array() => {
                missing.extend(v["missing"].as_array().into_iter().flatten().filter_map(|k| k.as_str().map(String::from)))
            }
            other => other?,
        }
    }
    if missing.is_empty() { Ok(json!({ "batch": w.batch })) } else { stop(json!({ "missing": missing, "stage": to.id })) }
}

pub fn stage_of(w: &Work, id: &Value) -> Out<Option<Stage>> {
    let id = int(id);
    Ok(stages(w.c)?.into_iter().find(|s| Some(s.id) == id))
}

/// Fields the stage asks for that `r` does not have.
pub fn missing(r: &Row, stage: &Stage) -> Vec<String> {
    let has = |key: &str| match key {
        "contact" => r.contact.is_some(),
        "company" => r.company.is_some(),
        _ => r.v.get(key).is_some_and(|v| !v.is_null()),
    };
    stage.required.iter().filter(|k| !has(k)).cloned().collect()
}

/// Where `moving` go, in order: before a card, at the end for null, at the top when nothing is said.
pub fn places(w: &Work, stage: i64, before: Option<&Value>, moving: &[i64]) -> Out<Vec<f64>> {
    let n = moving.len() as f64;
    let read = || {
        db::all(w.c, "SELECT id, ifnull(pos, 0) FROM records WHERE stage = ?1 ORDER BY pos, id DESC", [stage], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, f64>(1)?))
        })
    };
    let mut lane = read()?;
    let spot = |lane: &[(i64, f64)]| {
        let rest: Vec<&(i64, f64)> = lane.iter().filter(|d| !moving.contains(&d.0)).collect();
        let at = match before {
            Some(Value::Null) => rest.len(),
            Some(id) => rest.iter().position(|d| Some(d.0) == int(id)).unwrap_or(0),
            None => 0,
        };
        let after = rest.get(at).map(|d| d.1);
        let from = at.checked_sub(1).map(|i| rest[i].1).or(after.map(|a| a - n - 1.0)).unwrap_or(0.0);
        (from, after.unwrap_or(from + n + 1.0))
    };
    let (mut from, mut to) = spot(&lane);
    if to - from < TIGHT * (n + 1.0) {
        for (i, d) in lane.iter_mut().enumerate() {
            d.1 = i as f64;
            w.c.prepare_cached("UPDATE records SET pos = ?2 WHERE id = ?1")?.execute(*d)?;
        }
        (from, to) = spot(&lane);
    }
    Ok((1..=moving.len()).map(|i| from + (to - from) * i as f64 / (n + 1.0)).collect())
}

pub fn put_at(w: &Work, deal: i64, pos: f64) -> Out<()> {
    w.touch((Records, deal, 0))?;
    w.c.prepare_cached("UPDATE records SET pos = ?2 WHERE id = ?1")?.execute((deal, pos))?;
    Ok(())
}

/// The change of stage with all that follows from it. `dated`: the person gave the closing day too.
pub fn shift(w: &Work, r: &Row, to: &Stage, pos: Option<f64>, dated: bool) -> Res<()> {
    let from = stages(w.c)?.into_iter().find(|s| Some(s.id) == r.int("stage"));
    records::put(w, r.id, "stage", &r.v["stage"], &json!(to.id), w.cx.how)?;
    let open: Vec<i64> = db::all(w.c, "SELECT id FROM stage_log WHERE deal = ?1 AND out_at IS NULL", [r.id], |r| r.get(0))?;
    for id in open {
        w.touch((StageLog, id, 0))?;
        w.c.execute("UPDATE stage_log SET out_at = ?2 WHERE id = ?1", (id, w.cx.now))?;
    }
    enter(w, r.id, to.id, w.cx.now)?;
    let pos = match pos {
        Some(pos) => pos,
        None => places(w, to.id, None, &[r.id])?[0],
    };
    put_at(w, r.id, pos)?;
    if !to.is_open() && !dated {
        records::put(w, r.id, "close", &r.v["close"], &json!(iso(w.cx.today())), How::Auto)?;
    }
    act_change::auto_line(w, r.id, &json!({ "what": "stage", "from": from.map(|s| s.tag()), "to": to.tag(), "name": null }))?;
    links::advance(w, r.id)
}

pub fn enter(w: &Work, deal: i64, stage: i64, at: i64) -> Out<()> {
    w.c.prepare_cached("INSERT INTO stage_log (deal, stage, in_at) VALUES (?1, ?2, ?3)")?.execute((deal, stage, at))?;
    w.made((StageLog, w.c.last_insert_rowid(), 0));
    Ok(())
}
