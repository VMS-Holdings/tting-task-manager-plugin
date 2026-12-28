//! Companies and what they pay in a month.
use crate::app::App;
use crate::calc::{clip, company_key, money, now, squeeze};
use crate::db::{all, count, one, run};
use crate::requests;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, id, s, user, yes};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub const METHODS: &[&str] = &["list", "get", "save", "look", "paste", "remove"];
const NAME: usize = 80;

pub fn by_name(c: &Connection, name: &str) -> Out<Option<i64>> {
    Ok(one(c, "SELECT id FROM companies WHERE key = ?1", [company_key(name)], |r| r.get(0))?)
}

/// The company of a name, made when nobody knows it. `revenue` counts only where none is filled in.
pub fn find_or_make(c: &Connection, name: &str, revenue: Option<i64>, sample: bool) -> Out<Option<i64>> {
    let name = clip(&squeeze(name), NAME);
    if name.is_empty() {
        return Ok(None);
    }
    if let Some(id) = by_name(c, &name)? {
        if revenue.is_some() {
            run(c, "UPDATE companies SET revenue = ?2 WHERE id = ?1 AND revenue IS NULL", params![id, revenue])?;
        }
        return Ok(Some(id));
    }
    run(c, "INSERT INTO companies (name, key, revenue, sample, created_at) VALUES (?1, ?2, ?3, ?4, ?5)", params![name, company_key(&name), revenue, sample, now()])?;
    Ok(Some(c.last_insert_rowid()))
}

pub fn list(c: &Connection) -> Rpc {
    let mut said: HashMap<i64, Vec<(i64, i64, i64)>> = HashMap::new();
    for (company, request, n, at) in all(c, "SELECT company_id, request_id, count(*), max(said_at) FROM evidence WHERE company_id IS NOT NULL GROUP BY company_id, request_id", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?)))? {
        said.entry(company).or_default().push((n, at, request));
    }
    let titles: HashMap<i64, String> = all(c, "SELECT id, title FROM requests", [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
    let rows = all(c, "SELECT id, name, revenue FROM companies ORDER BY revenue IS NULL, revenue DESC, name", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<i64>>(2)?)))?;
    Ok(json!(
        rows.into_iter()
            .map(|(id, name, revenue)| {
                let of = said.get(&id);
                let top = of.and_then(|x| x.iter().max()).map(|x| json!({ "id": x.2, "title": titles.get(&x.2) }));
                json!({ "id": id, "name": name, "revenue": revenue, "requests": of.map_or(0, Vec::len), "top": top })
            })
            .collect::<Vec<_>>()
    ))
}

/// A company with the requests it spoke for, by votes.
fn get(c: &Connection, company: i64) -> Rpc {
    let (name, revenue): (String, Option<i64>) = one(c, "SELECT name, revenue FROM companies WHERE id = ?1", [company], |r| Ok((r.get(0)?, r.get(1)?)))?.ok_or_else(|| user("error.no_company"))?;
    let said: HashSet<i64> = all(c, "SELECT DISTINCT request_id FROM evidence WHERE company_id = ?1", [company], |r| r.get(0))?.into_iter().collect();
    let mut rows = requests::rows(c)?;
    requests::sort(&mut rows, "votes");
    let rows: Vec<Value> = rows.iter().filter(|r| said.contains(&r.id)).map(requests::Row::json).collect();
    Ok(json!({ "id": company, "name": name, "revenue": revenue, "requests": rows }))
}

/// Hundredths from what was typed or from a number. Empty takes the revenue away.
fn amount(v: &Value) -> Out<Option<i64>> {
    match v {
        Value::Null => Ok(None),
        Value::String(t) if t.trim().is_empty() => Ok(None),
        Value::String(t) => money(t).map(Some).ok_or_else(|| user("error.money")),
        v => v.as_f64().filter(|n| (0.0..=1e15).contains(n)).map(|n| Some((n * 100.0).round() as i64)).ok_or_else(|| user("error.money")),
    }
}

/// Changes a company by `id`, or adds one. With `known_too` a name that is there already is that company.
pub fn save(c: &Connection, args: &Value, known_too: bool) -> Out<i64> {
    let name = clip(&squeeze(&s(args, "name")), NAME);
    let same = if name.is_empty() { None } else { by_name(c, &name)? };
    let id = match args["id"].as_i64() {
        Some(id) => {
            if count(c, "SELECT count(*) FROM companies WHERE id = ?1", [id])? == 0 {
                return Err(user("error.no_company"));
            }
            if same.is_some_and(|x| x != id) {
                return Err(user("error.company_exists"));
            }
            if args["name"].is_string() {
                if name.is_empty() {
                    return Err(user("error.need_name"));
                }
                run(c, "UPDATE companies SET name = ?2, key = ?3 WHERE id = ?1", params![id, name, company_key(&name)])?;
            }
            id
        }
        None if name.is_empty() => return Err(user("error.need_name")),
        None => match same {
            Some(id) if known_too => id,
            Some(_) => return Err(user("error.company_exists")),
            None => find_or_make(c, &name, None, false)?.ok_or_else(|| user("error.need_name"))?,
        },
    };
    if args.get("revenue").is_some() {
        run(c, "UPDATE companies SET revenue = ?2 WHERE id = ?1", params![id, amount(&args["revenue"])?])?;
    }
    Ok(id)
}

struct Pasted {
    rows: Vec<(String, i64)>,
    /// Line number and which part could not be read.
    bad: Vec<(usize, &'static str)>,
}

fn read_lines(text: &str) -> Pasted {
    let mut out = Pasted { rows: vec![], bad: vec![] };
    for (i, line) in text.lines().enumerate().filter(|x| !x.1.trim().is_empty()) {
        let (name, amount) = line.split_once('\t').or_else(|| line.split_once(',')).unwrap_or((line, ""));
        let name = clip(&squeeze(name), NAME);
        match money(amount) {
            _ if name.is_empty() => out.bad.push((i + 1, "name")),
            None => out.bad.push((i + 1, "money")),
            Some(v) => {
                let key = company_key(&name);
                out.rows.retain(|r| company_key(&r.0) != key);
                out.rows.push((name, v));
            }
        }
    }
    out
}

fn look(c: &Connection, p: &Pasted) -> Rpc {
    let (mut new, mut changed, mut same) = (0, 0, 0);
    for (name, v) in &p.rows {
        match one(c, "SELECT revenue FROM companies WHERE key = ?1", [company_key(name)], |r| r.get::<_, Option<i64>>(0))? {
            None => new += 1,
            Some(was) if was == Some(*v) => same += 1,
            Some(_) => changed += 1,
        }
    }
    Ok(json!({ "new": new, "changed": changed, "same": same, "bad": p.bad.iter().map(|(line, why)| json!({ "line": line, "why": why })).collect::<Vec<_>>() }))
}

pub fn remove(c: &Connection, company: i64) -> Out<String> {
    let name: String = one(c, "SELECT name FROM companies WHERE id = ?1", [company], |r| r.get(0))?.ok_or_else(|| user("error.no_company"))?;
    if count(c, "SELECT count(*) FROM evidence WHERE company_id = ?1", [company])? > 0 {
        return Err(user("error.company_used"));
    }
    Ok(name)
}

pub fn call(app: &Arc<App>, m: &str, args: &Value) -> Rpc {
    let mut c = app.db()?;
    match m {
        "list" => list(&c),
        "get" => get(&c, id(args, "id")?),
        "save" => {
            let tx = c.transaction()?;
            let id = save(&tx, args, yes(args, "known_too"))?;
            tx.commit()?;
            get(&c, id)
        }
        "look" => look(&c, &read_lines(args["text"].as_str().unwrap_or_default())),
        "paste" => {
            let pasted = read_lines(args["text"].as_str().unwrap_or_default());
            let tx = c.transaction()?;
            let done = look(&tx, &pasted)?;
            for (name, v) in &pasted.rows {
                let id = find_or_make(&tx, name, None, false)?;
                run(&tx, "UPDATE companies SET revenue = ?2 WHERE id = ?1", params![id, v])?;
            }
            tx.commit()?;
            Ok(done)
        }
        "remove" => {
            let tx = c.transaction()?;
            let name = remove(&tx, id(args, "id")?)?;
            run(&tx, "DELETE FROM companies WHERE id = ?1", [id(args, "id")?])?;
            tx.commit()?;
            Ok(json!({ "removed": name }))
        }
        _ => Err(Fault(NOT_FOUND, format!("method not found: companies.{m}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_pasted_lines() {
        let p = read_lines("고래물류, 1,200,000\n\n두더지학원\t₩500,000\n이름만\n, 300\n㈜고래물류, 1300000\n솜사탕빵집, 120만");
        assert_eq!(p.rows, [("두더지학원".into(), 50_000_000), ("㈜고래물류".into(), 130_000_000)]);
        assert_eq!(p.bad, [(4, "money"), (5, "name"), (7, "money")]);
    }
}
