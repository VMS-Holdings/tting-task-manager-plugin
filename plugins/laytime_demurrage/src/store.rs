//! Calculations in the plugin's SQLite file. One call is one step back, and the newest 50 steps stay.
use crate::doc::{list, text, title};
use crate::num;
use crate::view;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::{Connection, Row, params, types::Value as Sql};
use plugin_kit::serde_json::{Value, from_str, json};
use plugin_kit::{App, Env, db, now_ms};

pub const MOST_CALCS: i64 = 2000;
const STEPS: i64 = 50;
/// Results another plugin gets at once.
const RESULTS: usize = 500;

pub struct Calc {
    pub id: i64,
    pub v: i64,
    pub sample: bool,
    pub doc: Value,
}

pub fn load(c: &Connection, id: i64) -> Out<Calc> {
    let row = db::one(c, "SELECT v, sample, doc FROM calcs WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?)))?;
    let (v, sample, doc) = row.ok_or_else(|| user("error.gone"))?;
    let doc = from_str(&doc).map_err(|e| {
        eprintln!("calculation {id}: {e}");
        user("error.storage")
    })?;
    Ok(Calc { id, v, sample, doc })
}

pub fn id_of(args: &Value) -> Out<i64> {
    args["id"].as_i64().ok_or_else(|| user("error.gone"))
}

pub fn view(c: &Connection, env: &Env, id: i64) -> Rpc {
    let k = load(c, id)?;
    view::view(c, env, id, k.v, k.sample, &k.doc)
}

fn put(c: &Connection, id: i64, doc: &Value) -> Out<()> {
    let brief = view::brief(doc);
    c.execute(
        "UPDATE calcs SET doc = ?2, v = v + 1, name = ?3, vessel = ?4, voyage = ?5, party = ?6, brief = ?7, ended_on = ?8, updated_at = ?9 WHERE id = ?1",
        params![id, doc.to_string(), title(doc), text(doc, "vessel"), text(doc, "voyage"), text(doc, "party"), brief.to_string(), brief["ended"].as_str(), now_ms()],
    )?;
    Ok(db::bump(c)?)
}

fn keep(c: &Connection, id: i64, redo: bool, doc: &Value) -> Out<()> {
    c.execute("INSERT INTO history (calc, redo, doc) VALUES (?1, ?2, ?3)", params![id, redo, doc.to_string()])?;
    c.execute("DELETE FROM history WHERE calc = ?1 AND redo = ?2 AND id NOT IN (SELECT id FROM history WHERE calc = ?1 AND redo = ?2 ORDER BY id DESC LIMIT ?3)", params![id, redo, STEPS])?;
    Ok(())
}

/// One change in the open transaction. Nothing is written when nothing changed.
pub fn change<T>(c: &Connection, id: i64, work: impl FnOnce(&mut Value) -> Out<T>) -> Out<T> {
    let was = load(c, id)?;
    let mut doc = was.doc.clone();
    let out = work(&mut doc)?;
    if doc != was.doc {
        keep(c, id, false, &was.doc)?;
        c.execute("DELETE FROM history WHERE calc = ?1 AND redo = 1", [id])?;
        put(c, id, &doc)?;
        if doc["currency"] != was.doc["currency"] {
            db::put_setting(c, "currency", &doc["currency"])?;
        }
    }
    Ok(out)
}

/// Undo, or with `redo` the way back.
pub fn step(c: &Connection, id: i64, redo: bool) -> Out<()> {
    let now = load(c, id)?;
    let last = db::one(c, "SELECT id, doc FROM history WHERE calc = ?1 AND redo = ?2 ORDER BY id DESC LIMIT 1", (id, redo), |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    let (step, doc) = last.ok_or_else(|| user("error.nothing_undo"))?;
    let doc: Value = from_str(&doc).map_err(|_| user("error.storage"))?;
    c.execute("DELETE FROM history WHERE id = ?1", [step])?;
    keep(c, id, !redo, &now.doc)?;
    put(c, id, &doc)
}

pub fn currency(c: &Connection) -> Out<String> {
    Ok(db::setting(c, "currency")?.as_str().unwrap_or("USD").to_string())
}

pub fn insert(c: &Connection, doc: &Value, sample: bool) -> Out<i64> {
    if db::count(c, "SELECT count(*) FROM calcs", [])? >= MOST_CALCS {
        return Err(user("error.limit_calcs"));
    }
    let now = now_ms();
    c.execute("INSERT INTO calcs (doc, v, sample, name, brief, created_at, updated_at) VALUES ('{}', 0, ?1, '', '{}', ?2, ?2)", params![sample, now])?;
    let id = c.last_insert_rowid();
    put(c, id, doc)?;
    if !sample {
        db::put_setting(c, "currency", &doc["currency"])?;
    }
    Ok(id)
}

/// The copy starts without what was agreed on the first one.
pub fn copy(c: &Connection, env: &Env, id: i64) -> Out<i64> {
    let mut doc = load(c, id)?.doc;
    let shown = view::shown_title(env, &doc);
    let stem = shown.rsplit_once(" (").filter(|(_, n)| n.strip_suffix(')').is_some_and(|n| n.parse::<u32>().is_ok())).map_or(shown.as_str(), |(s, _)| s);
    let stem: String = stem.chars().take(110).collect();
    let taken = db::all(c, "SELECT name FROM calcs", [], |r| r.get::<_, String>(0))?;
    let name = (2..).map(|n| format!("{stem} ({n})")).find(|n| !taken.contains(n));
    doc["name"] = json!(name);
    for key in ["agreed_dem", "agreed_des"] {
        doc[key] = Value::Null;
    }
    doc["agreed_note"] = json!("");
    insert(c, &doc, false)
}

pub fn delete(c: &Connection, ids: &[i64]) -> Out<usize> {
    let mut n = 0;
    for id in ids {
        c.execute("DELETE FROM history WHERE calc = ?1", [id])?;
        n += c.execute("DELETE FROM calcs WHERE id = ?1", [id])?;
    }
    if n > 0 {
        db::bump(c)?;
    }
    Ok(n)
}

pub fn samples(c: &Connection) -> Out<Vec<i64>> {
    Ok(db::all(c, "SELECT id FROM calcs WHERE sample ORDER BY id", [], |r| r.get(0))?)
}

// ---------- lists

fn brief(env: &Env, r: &Row<'_>) -> plugin_kit::rusqlite::Result<Value> {
    let kept: Value = from_str(&r.get::<_, String>(6)?).unwrap_or_default();
    let title = Some(r.get::<_, String>(1)?).filter(|t| !t.is_empty()).unwrap_or_else(|| env.texts.t(&env.lang, "list.untitled", &[]));
    let more = json!({ "id": r.get::<_, i64>(0)?, "title": title, "vessel": r.get::<_, String>(2)?, "voyage": r.get::<_, String>(3)?, "party": r.get::<_, String>(4)?, "sample": r.get::<_, bool>(5)? });
    Ok(view::with(kept, more))
}

fn briefs(c: &Connection, env: &Env, only: &str, p: Vec<Sql>) -> Out<Vec<Value>> {
    let sql = format!("SELECT id, name, vessel, voyage, party, sample, brief FROM calcs {only}");
    Ok(db::all(c, &sql, plugin_kit::rusqlite::params_from_iter(p), |r| brief(env, r))?)
}

/// Above zero for demurrage, below for despatch.
fn signed(b: &Value) -> Option<i64> {
    let n = b["amount"].as_i64()?;
    Some(if b["kind"] == "despatch" { -n } else { n })
}

/// Every calculation that holds the words of `q`, sorted. What is not known stands last either way.
pub fn find(c: &Connection, env: &Env, args: &Value) -> Out<Vec<Value>> {
    let q = text(args, "q").to_lowercase();
    let mut rows = briefs(c, env, "ORDER BY updated_at DESC, id DESC", vec![])?;
    let holds = |b: &Value| {
        let all = ["title", "vessel", "voyage", "party"].map(|k| text(b, k).to_lowercase()).join("\n");
        q.split_whitespace().all(|w| all.contains(w))
    };
    rows.retain(holds);
    let sort = args["sort"].as_str().unwrap_or("updated");
    let down = args["desc"].as_bool().unwrap_or(sort == "updated");
    let last = |a: bool, b: bool, o: std::cmp::Ordering| a.cmp(&b).then(if down { o.reverse() } else { o });
    match sort {
        "name" | "party" | "ended" => {
            let key = |b: &Value| text(b, if sort == "name" { "title" } else { sort }).to_lowercase();
            rows.sort_by_cached_key(key);
            rows.sort_by(|a, b| last(key(a).is_empty(), key(b).is_empty(), key(a).cmp(&key(b))));
        }
        "amount" => rows.sort_by(|a, b| last(signed(a).is_none(), signed(b).is_none(), signed(a).cmp(&signed(b)))),
        _ if !down => rows.reverse(),
        _ => {}
    }
    Ok(rows)
}

pub fn listed(app: &App, args: &Value) -> Rpc {
    let (c, env) = (app.db()?, app.env());
    let mut rows = find(&c, &env, args)?;
    for r in &mut rows {
        if let Some(r) = r.as_object_mut() {
            ["stays", "agreed", "role"].iter().for_each(|k| {
                r.remove(*k);
            });
        }
    }
    Ok(json!({ "rev": db::rev(&c)?, "total": db::count(&c, "SELECT count(*) FROM calcs", [])?, "sample": db::count(&c, "SELECT count(*) FROM calcs WHERE sample", [])?, "currency": currency(&c)?, "rows": rows }))
}

/// Ports in which laytime runs now, the one that goes on demurrage first in front.
pub fn running(c: &Connection, env: &Env) -> Rpc {
    let mut rows: Vec<(i64, Value)> = vec![];
    for b in briefs(c, env, "WHERE json_extract(brief, '$.running')", vec![])? {
        for s in list(&b, "stays") {
            let offset = num::offset(text(s, "tz"));
            let left = s["dem_at"].as_str().and_then(num::at).map(|t| t - num::now(offset));
            let row = json!({ "calc": b["id"], "port": s["port"], "vessel": b["vessel"], "port_name": s["port_name"], "tz": s["tz"], "dem_at": s["dem_at"], "on": left.is_some_and(|l| l <= 0),
                "left_min": left.filter(|_| offset.is_some()), "sample": b["sample"] });
            rows.push((left.unwrap_or(i64::MAX), row));
        }
    }
    rows.sort_by_key(|r| r.0);
    Ok(json!({ "rows": rows.into_iter().map(|r| r.1).collect::<Vec<_>>() }))
}

/// Settled calculations whose last port ended between two days, both included.
pub fn results(c: &Connection, env: &Env, from: &str, to: &str) -> Rpc {
    let all = briefs(c, env, "WHERE NOT sample AND ended_on BETWEEN ?1 AND ?2 ORDER BY ended_on, id", vec![from.to_string().into(), to.to_string().into()])?;
    let row = |b: &Value| {
        let settled = signed(b)?;
        let last = b["agreed"].as_i64().unwrap_or(settled);
        (last != 0).then(|| {
            json!({ "id": b["id"], "vessel": b["vessel"], "voyage": b["voyage"], "party": b["party"], "role": b["role"], "ended_on": b["ended"], "kind": if last > 0 { "demurrage" } else { "despatch" },
                "amount": last.abs(), "agreed": b["agreed"].is_i64(), "currency": b["currency"] })
        })
    };
    let mut rows: Vec<Value> = all.iter().filter_map(row).collect();
    let more = rows.len() > RESULTS;
    rows.truncate(RESULTS);
    Ok(json!({ "rows": rows, "more": more }))
}

// ---------- the person's own terms

pub fn terms(c: &Connection) -> Out<Vec<Value>> {
    let row = |r: &Row<'_>| {
        let windows: Value = from_str(&r.get::<_, String>(2)?).unwrap_or_default();
        Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "windows": windows, "holidays": r.get::<_, bool>(3)? }))
    };
    Ok(db::all(c, "SELECT id, name, windows, holidays FROM terms ORDER BY name, id", [], row)?)
}

pub fn term_save(c: &Connection, args: &Value) -> Out<i64> {
    let (name, windows, holidays) = (crate::edit::term_name(&args["name"])?, crate::edit::term_windows(&args["windows"])?, args["holidays"] != false);
    let (name, windows) = (text_of(&name), windows.to_string());
    let id = match args["term"].as_i64() {
        Some(id) => {
            if c.execute("UPDATE terms SET name = ?2, windows = ?3, holidays = ?4 WHERE id = ?1", params![id, name, windows, holidays])? == 0 {
                return Err(user("error.changed"));
            }
            id
        }
        None => {
            c.execute("INSERT INTO terms (name, windows, holidays) VALUES (?1, ?2, ?3)", params![name, windows, holidays])?;
            c.last_insert_rowid()
        }
    };
    db::bump(c)?;
    Ok(id)
}

fn text_of(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

pub fn term_delete(c: &Connection, ids: &[i64]) -> Out<usize> {
    let mut n = 0;
    for id in ids {
        n += c.execute("DELETE FROM terms WHERE id = ?1", [id])?;
    }
    db::bump(c)?;
    Ok(n)
}

/// `{term: id}` stands for one of the person's own terms: the calculation gets a copy of it.
pub fn resolve(c: &Connection, value: &Value) -> Out<Value> {
    let Some(id) = value["term"].as_i64() else { return Ok(value.clone()) };
    let own = terms(c)?.into_iter().find(|t| t["id"] == id).ok_or_else(|| user("error.changed"))?;
    Ok(json!({ "key": "own", "name": own["name"], "windows": own["windows"], "holidays": own["holidays"] }))
}
