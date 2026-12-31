//! Past work: what it cost, how long it really took, and what was learned.
use crate::check::{self, choice, conflict, gone, like, text_of};
use crate::lines::{self, Line};
use crate::num::{int, mm};
use crate::parts::{self, NOTE, OUTCOMES, PAST, Part};
use crate::files;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::db;

const PAGE: i64 = 50;

/// What was archived is a list of its own, also of parts that never were past work.
pub fn list(c: &Connection, args: &Value) -> Rpc {
    let (q, outcome) = (s(args, "q"), s(args, "outcome"));
    let which = if args["archived"] == true { "p.archived_at IS NOT NULL".to_string() } else { format!("p.archived_at IS NULL AND {PAST}") };
    let fits = format!(
        "{which} AND (?1 = '' OR p.outcome = ?1) AND (?2 = 0 OR p.has_actual = 0) AND (?3 = '' OR p.number LIKE ?4 ESCAPE '\\' OR p.name LIKE ?4 ESCAPE '\\' OR p.quote_number LIKE ?4 ESCAPE '\\'
         OR p.revision = ?3 OR EXISTS (SELECT 1 FROM files f WHERE f.part_id = p.id AND f.name LIKE ?4 ESCAPE '\\'))"
    );
    let filter = (&outcome, args["no_actual"] == true, &q, like(&q));
    let total = db::count(c, &format!("SELECT count(*) FROM parts p WHERE {fits}"), filter.clone())?;
    let offset = int(&args["offset"]).unwrap_or(0).max(0);
    let sql = format!("SELECT p.id FROM parts p WHERE {fits} ORDER BY coalesce(p.confirmed_at, p.created_at) DESC, p.id DESC LIMIT {PAGE} OFFSET {offset}");
    let ids: Vec<i64> = db::all(c, &sql, filter, |r| r.get(0))?;
    let items = ids.into_iter().map(|id| row(c, &parts::must(c, id)?)).collect::<Out<Vec<_>>>()?;
    Ok(json!({ "total": total, "items": items }))
}

/// The sum of what is written. `None` when nothing is.
fn sum(all: impl Iterator<Item = Option<i64>>) -> Option<i64> {
    all.flatten().reduce(|a, b| a.saturating_add(b))
}

fn row(c: &Connection, p: &Part) -> Rpc {
    let ops = lines::operations(c, p.id)?;
    let quoted = |k: &str| sum(ops.iter().filter(|l| l.kind == lines::INSIDE).map(|l| int(&l.get(k, p))));
    let real = |f: fn(&lines::Op) -> Option<i64>| sum(ops.iter().filter_map(|l| l.op.as_ref()).map(f));
    let (setup, run) = (quoted("setup_cs"), quoted("run_cs"));
    let (real_setup, real_run) = (real(|o| o.actual_setup), real(|o| o.actual_run));
    let timed = [setup, run, real_setup, real_run].iter().any(Option::is_some);
    let file: Option<(i64, String)> = db::one(c, "SELECT id, name FROM files WHERE part_id = ?1 ORDER BY is_main DESC, id LIMIT 1", [p.id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(json!({ "id": p.id, "number": p.number, "revision": p.revision, "name": p.name, "material": p.material, "x": mm(p.x), "y": mm(p.y), "z": mm(p.z), "unit": p.unit, "setup_cs": setup, "run_cs": run,
        "actual_setup_cs": real_setup, "actual_run_cs": real_run, "at": p.at(), "outcome": p.outcome, "file": file.as_ref().map(|f| f.0), "file_name": file.map(|f| f.1), "searchable": p.sorted().is_some() && timed, "archived": p.archived_at.is_some(), "sample": p.sample }))
}

fn operation(l: &Line, p: &Part) -> Option<Value> {
    let op = l.op.as_ref()?;
    let time = |k: &str| if l.kind == lines::INSIDE { l.get(k, p) } else { Value::Null };
    Some(json!({ "id": l.id, "name": l.name, "place": l.kind, "setup_cs": time("setup_cs"), "run_cs": time("run_cs"), "setup_unit": op.setup_unit, "run_unit": op.run_unit, "actual_setup_cs": op.actual_setup, "actual_run_cs": op.actual_run }))
}

pub fn job(c: &Connection, id: i64) -> Rpc {
    let Some(p) = parts::load(c, id)? else { return Ok(gone()) };
    let files = files::of_part(c, id)?;
    let (sums, unit, quantities) = if p.confirmed.is_null() {
        let t = lines::table(c, &p)?;
        (t.sums_json(), json!(t.price.unit_e4), json!(p.quantities))
    } else {
        let k = &p.confirmed;
        (json!({ "material": k["material"], "inside": k["inside"], "outside": k["outside"], "total": k["total"] }), k["unit_e4"].clone(), k["quantities"].clone())
    };
    let operations: Vec<Value> = lines::operations(c, id)?.iter().filter_map(|l| operation(l, &p)).collect();
    Ok(json!({ "job": { "id": p.id, "number": p.number, "revision": p.revision, "name": p.name, "material": p.material, "process": p.process, "x": mm(p.x), "y": mm(p.y), "z": mm(p.z), "unit": p.unit,
        "customer": p.customer, "quote_number": p.quote_number, "at": p.at(), "confirmed_at": p.confirmed_at, "outcome": p.outcome, "currency": p.currency, "digits": p.digits(), "quantities": quantities, "sums": sums,
        "unit_e4": unit, "operations": operations, "caution": p.caution, "note": p.note, "file": files.first().map(|f| f["id"].clone()), "files": files, "source": p.source, "archived": p.archived_at.is_some(), "sample": p.sample, "rev": p.rev } }))
}

/// Works on a confirmed part too: the times come after the price.
pub fn save_actuals(c: &Connection, args: &Value) -> Rpc {
    let Some(p) = parts::load(c, check::id(args, "part")?)? else { return Ok(gone()) };
    if int(&args["rev"]) != Some(p.rev) {
        let operations: Vec<Value> = lines::operations(c, p.id)?.iter().filter_map(|l| operation(l, &p)).map(|o| json!({ "id": o["id"], "setup_cs": o["actual_setup_cs"], "run_cs": o["actual_run_cs"] })).collect();
        let now = json!({ "lines": operations, "caution": p.caution, "outcome": p.outcome });
        let mut sent = args.as_object().cloned().unwrap_or_default();
        sent.retain(|k, _| matches!(k.as_str(), "lines" | "caution" | "outcome"));
        return Ok(conflict(p.rev, &sent, &now));
    }
    for l in args["lines"].as_array().into_iter().flatten() {
        let time = |k: &str| Ok::<_, plugin_kit::rpc::Fault>(lines::optional("setup_cs", &l[k])?.as_i64());
        let n = c.execute("UPDATE operations SET actual_setup_cs = ?3, actual_run_cs = ?4 WHERE id = ?1 AND part_id = ?2", (check::id(l, "id")?, p.id, time("setup_cs")?, time("run_cs")?))?;
        if n == 0 {
            return Err(user("error.gone"));
        }
    }
    if !args["caution"].is_null() {
        c.execute("UPDATE parts SET caution = ?2 WHERE id = ?1", (p.id, text_of(&args["caution"], NOTE)?))?;
    }
    if !args["outcome"].is_null() {
        c.execute("UPDATE parts SET outcome = ?2 WHERE id = ?1", (p.id, choice(&args["outcome"], &OUTCOMES)?))?;
    }
    lines::set_has_actual(c, p.id)?;
    parts::touch(c, p.id)?;
    parts::full(c, p.id)
}
