//! What the screen starts from, and what is set up the first time and cleared once in a while.
use super::{files, settings, stages, tasks, trash, views};
use crate::cx::{Cx, iso};
use crate::fields::{KINDS, of};
use plugin_kit::db::{self, put_setting};
use plugin_kit::rpc::{Out, Rpc};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};

/// Name, kind and chance.
const STAGES: [(&str, &str, i64); 7] = [
    ("stage.first", "open", 20),
    ("stage.needs", "open", 40),
    ("stage.offer", "open", 60),
    ("stage.terms", "open", 80),
    ("stage.contract", "open", 90),
    ("stage.won", "won", 100),
    ("stage.lost", "lost", 0),
];

/// In a transaction of its own, unless the caller has one already.
pub fn alone<T>(c: &Connection, work: impl FnOnce() -> Out<T>) -> Out<T> {
    if !c.is_autocommit() {
        return work();
    }
    let tx = c.unchecked_transaction()?;
    let out = work()?;
    db::bump(c)?;
    tx.commit()?;
    Ok(out)
}

/// The stages and views everyone starts with, in the language the plugin is first opened in.
pub fn ready(cx: &Cx, c: &Connection) -> Out<()> {
    let empty = || Ok::<_, plugin_kit::rpc::Fault>(db::count(c, "SELECT count(*) FROM stages", [])? == 0);
    if !empty()? {
        return Ok(());
    }
    alone(c, || {
        // Another request can have done it while this one waited.
        if empty()? { fill(cx, c) } else { Ok(()) }
    })
}

fn fill(cx: &Cx, c: &Connection) -> Out<()> {
    for (i, (key, kind, prob)) in STAGES.into_iter().enumerate() {
        let required = if kind == "lost" { r#"["lost_reason"]"# } else { "[]" };
        let color = match kind {
            "won" => 7,
            "lost" => 8,
            _ => i + 1,
        };
        let row = (cx.t(key, &[]), kind, prob, color as i64, i as i64, required);
        c.execute("INSERT INTO stages (name, kind, prob, color, pos, required) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", row)?;
    }
    put_setting(c, "currency", &json!(settings::currency(cx, c)))?;
    views::fill(c)
}

pub fn boot(cx: &Cx, c: &Connection) -> Rpc {
    trash::clear_old(cx, c)?;
    tasks::roll(cx, c)?;
    files::clear_old(cx);
    let counts = counts(c)?;
    let tasks = tasks::counts(cx, c)?;
    let fields: Map<String, Value> = KINDS.iter().map(|k| (k.to_string(), of(k).iter().map(|f| f.json()).collect())).collect();
    let sample = db::count(c, "SELECT count(*) FROM records WHERE sample = 1", [])? > 0;
    Ok(json!({
        "rev": db::rev(c)?, "today": iso(cx.today()), "now": cx.now, "sample": sample,
        "empty": KINDS.iter().all(|k| counts[*k] == 0), "fields": fields, "stages": stages::json(c)?, "views": views::json(c)?, "owners": settings::owners(c)?,
        "settings": settings::json(cx, c)?, "tasks": { "late": tasks["late"], "today": tasks["today"] }, "counts": counts,
    }))
}

fn counts(c: &Connection) -> Out<Value> {
    let mut out = json!({ "contact": 0, "company": 0, "deal": 0, "trash": trash::count(c)? });
    for (kind, n) in db::all(c, "SELECT kind, count(*) FROM records WHERE deleted_at IS NULL GROUP BY kind", [], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
    })? {
        out[kind] = json!(n);
    }
    Ok(out)
}
