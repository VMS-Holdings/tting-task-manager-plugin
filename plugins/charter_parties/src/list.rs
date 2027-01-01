//! The table of charters: looking for them, sorting and grouping, and the views a person keeps.
use crate::cargo::{self, laycan};
use crate::clock;
use crate::doc::{NAME, rows, text};
use crate::due::{self, Due};
use crate::hire::Hire;
use crate::store::{self, All, Rec};
use crate::{period, view};
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Value, from_str, json};
use plugin_kit::{App, db, now_ms};
use std::cmp::Ordering;
use std::collections::HashMap;

pub const COLS: &[&str] = &["no", "kind", "title", "party", "cp_date", "term", "rate", "next", "broker", "coordinator", "area", "status"];
const FIRST: &[&str] = &["no", "kind", "title", "party", "cp_date", "term", "rate", "next", "status"];
const GROUPS: &[&str] = &["vessel", "party", "status"];
const VIEWS: i64 = 30;

/// The first broker, not the counterparty's own commission.
fn broker(doc: &Value) -> &str {
    rows(doc, "comms").iter().find(|r| r["address"] != true && !text(r, "name").is_empty()).map_or("", |r| text(r, "name"))
}

/// Rate and unit that count now.
pub fn rate(all: &All, r: &Rec) -> (Value, Value) {
    if r.kind == "tc" {
        let hire = Hire::new(&r.doc, &period::span(&r.doc), store::rules(&all.settings));
        return hire.rate_now().map_or((Value::Null, Value::Null), |x| (x["rate"].clone(), x["unit"].clone()));
    }
    let coa = r.coa.and_then(|id| all.get(id)).filter(|_| r.doc["use_coa"] == true);
    let freight = rows(coa.map_or(&r.doc, |c| &c.doc), "freight");
    let row = cargo::fits(&r.doc, freight).or(if r.kind == "coa" { freight.first() } else { None });
    row.map_or((Value::Null, Value::Null), |x| (x["rate"].clone(), x["unit"].clone()))
}

fn term(r: &Rec) -> (Value, Value) {
    match r.kind.as_str() {
        "tc" => {
            let s = period::span(&r.doc);
            (clock::wide(s.start), clock::wide(s.end))
        }
        "voyage" => {
            let (a, b) = laycan(&r.doc);
            (clock::wide(a), clock::wide(b))
        }
        _ => (r.doc["start"].clone(), r.doc["end"].clone()),
    }
}

pub fn brief(all: &All, r: &Rec, next: Option<&Due>) -> Value {
    let (from, to) = term(r);
    let (rate, unit) = rate(all, r);
    let coa = r.coa.and_then(|id| all.get(id));
    json!({
        "id": r.id, "no": r.no, "kind": r.kind, "side": r.side, "coa": coa.map(|c| json!({ "id": c.id, "no": c.no, "name": view::title("coa", &c.doc) })), "title": view::title(&r.kind, &r.doc),
        "vessel": r.doc["vessel"], "cargo": r.doc["cargo"].as_str().unwrap_or_default(), "qty": r.doc["qty"], "unit": r.doc["unit"], "party": r.doc["party"], "broker": broker(&r.doc), "cp_date": r.doc["cp_date"],
        "from": from, "to": to, "laycan": r.kind == "voyage", "rate": rate, "rate_unit": unit, "currency": r.doc["currency"],
        "next": next.map(|d| json!({ "what": d.what, "vars": d.vars, "date": d.date, "left": d.left })), "coordinator": r.doc["coordinator"], "area": r.doc["area"], "status": r.status, "sample": r.sample,
    })
}

pub fn is_live(r: &Rec) -> bool {
    !matches!(r.status.as_str(), "cancelled" | "withdrawn" | "redelivered" | "closed")
}

/// Values of a filter as words; a single one may come without its list.
fn words(v: &Value) -> Vec<&str> {
    let many = v.as_array().into_iter().flatten().filter_map(Value::as_str);
    v.as_str().into_iter().chain(many).filter(|w| !w.is_empty()).collect()
}

pub fn fits(r: &Rec, f: &Value, q: &str) -> bool {
    let any = |key: &str, mine: &str| {
        let all = words(&f[key]);
        all.is_empty() || all.contains(&mine)
    };
    let same = |key: &str, mine: &str| {
        let all = words(&f[key]);
        all.is_empty() || all.iter().any(|w| w.to_lowercase() == mine.to_lowercase())
    };
    let day = text(&r.doc, "cp_date");
    let ship = words(&f["vessel"]);
    any("kind", &r.kind)
        && any("side", &r.side)
        && any("status", &r.status)
        && (ship.is_empty() || ship.iter().any(|v| store::ship_key(v) == store::ship_key(text(&r.doc, "vessel"))))
        && same("party", text(&r.doc, "party"))
        && same("coordinator", text(&r.doc, "coordinator"))
        && (f["live"] != true || is_live(r))
        && f["cp_from"].as_str().is_none_or(|d| d.is_empty() || (!day.is_empty() && day >= d))
        && f["cp_to"].as_str().is_none_or(|d| d.is_empty() || (!day.is_empty() && day <= d))
        && (q.is_empty() || {
            let mut all: Vec<&str> = vec![&r.no, broker(&r.doc)];
            all.extend(["vessel", "party", "cargo", "coordinator", "area", "ref", "voyage", "nominated"].iter().map(|k| text(&r.doc, k)));
            let ports = rows(&r.doc, "ports").iter().map(|p| text(p, "port")).chain(["delivery", "redelivery"].iter().map(|p| text(&r.doc[*p], "port")));
            let all = all.into_iter().chain(ports).collect::<Vec<_>>().join("\n").to_lowercase();
            q.split_whitespace().all(|w| all.contains(w))
        })
}

/// The first deadline of each charter.
pub fn first_dues(dues: &[Due]) -> HashMap<i64, &Due> {
    let mut out = HashMap::new();
    for d in dues {
        if let Some(id) = d.contract {
            out.entry(id).or_insert(d);
        }
    }
    out
}

/// Charters that fit, in the order asked for.
fn found<'a>(all: &'a All, dues: &[Due], look: &Value, q: &str) -> Vec<&'a Rec> {
    let q = q.trim().to_lowercase();
    let mut out: Vec<&Rec> = all.charters().filter(|r| fits(r, &look["filter"], &q)).collect();
    let (col, down) = (look["sort"][0].as_str().unwrap_or_default(), look["sort"][1] == true);
    if COLS.contains(&col) {
        let next = first_dues(dues);
        let steps: Vec<&str> = view::VOYAGE.iter().chain(view::COA).chain(view::TC).copied().collect();
        let key = |r: &Rec| -> (Option<crate::num::Frac>, String) {
            let word = |s: &str| (None, s.to_lowercase());
            match col {
                "no" => word(&r.no),
                "kind" => word(&format!("{} {}", r.kind, r.side)),
                "title" => word(&view::title(&r.kind, &r.doc)),
                "term" => word(term(r).0.as_str().unwrap_or_default()),
                "rate" => (rate(all, r).0.as_str().and_then(crate::num::dec), String::new()),
                "next" => word(next.get(&r.id).map_or("", |d| &d.date)),
                "broker" => word(broker(&r.doc)),
                "status" => word(&format!("{:02}", steps.iter().position(|s| *s == r.status).unwrap_or(99))),
                col => word(text(&r.doc, col)),
            }
        };
        let mut keyed: Vec<_> = out.into_iter().map(|r| (key(r), r)).collect();
        // What is empty stays at the end, whichever way it goes.
        let empty = |k: &(Option<crate::num::Frac>, String)| k.0.is_none() && k.1.is_empty();
        keyed.sort_by(|(a, x), (b, y)| {
            let by = a.cmp(b);
            empty(a).cmp(&empty(b)).then(if down { by.reverse() } else { by }).then(x.id.cmp(&y.id))
        });
        out = keyed.into_iter().map(|x| x.1).collect();
    }
    if let Some(group) = look["group"].as_str().filter(|g| GROUPS.contains(g)) {
        let names = groups(&out, group);
        let at: HashMap<&str, usize> = names.iter().enumerate().map(|(i, g)| (g.0.as_str(), i)).collect();
        out.sort_by_key(|r| at.get(group_key(r, group).as_str()).copied().unwrap_or(usize::MAX));
    }
    out
}

fn group_key(r: &Rec, group: &str) -> String {
    match group {
        "status" => r.status.clone(),
        "vessel" => store::ship_key(text(&r.doc, "vessel")),
        _ => text(&r.doc, group).to_lowercase(),
    }
}

/// Key, name and size of each group. Those without a name come last.
fn groups(rows: &[&Rec], group: &str) -> Vec<(String, String, usize)> {
    let mut out: Vec<(String, String, usize)> = vec![];
    let mut at: HashMap<String, usize> = HashMap::new();
    for r in rows {
        let key = group_key(r, group);
        match at.get(&key) {
            Some(i) => out[*i].2 += 1,
            None => {
                at.insert(key.clone(), out.len());
                out.push((key.clone(), if group == "status" { key } else { text(&r.doc, group).to_string() }, 1));
            }
        }
    }
    let steps: Vec<&str> = view::VOYAGE.iter().chain(view::COA).chain(view::TC).copied().collect();
    let rank = |k: &str| if group == "status" { steps.iter().position(|s| *s == k).unwrap_or(99) } else { usize::from(k.is_empty()) };
    out.sort_by(|a, b| match rank(&a.0).cmp(&rank(&b.0)) {
        Ordering::Equal => a.0.cmp(&b.0),
        o => o,
    });
    out
}

/// How a request looks at the table: a view that is kept, and what the person changed on top of it.
pub fn look(c: &Connection, args: &Value) -> Out<Value> {
    let mut out = json!({ "filter": {}, "sort": [], "group": null, "cols": FIRST });
    if !args["view"].is_null() && args["view"] != "" {
        let id = args["view"].as_str().map_or_else(|| args["view"].to_string(), String::from);
        let all = views(c)?;
        let found = all.iter().find(|v| v["id"].as_str().map_or_else(|| v["id"].to_string(), String::from) == id).ok_or_else(|| user("error.view_gone"))?;
        for key in ["filter", "sort", "group", "cols"] {
            out[key] = found[key].clone();
        }
    }
    for key in ["filter", "sort", "group"] {
        if let Some(v) = args.get(key).filter(|v| !v.is_null()) {
            out[key] = v.clone();
        }
    }
    Ok(out)
}

pub fn page(app: &App, args: &Value) -> Rpc {
    let look = look(&app.db()?, args)?;
    let all = store::all(app)?;
    let dues = due::all(app, &all);
    let rows = found(&all, &dues, &look, text(args, "q"));
    let at = usize::try_from(args["at"].as_i64().unwrap_or(0)).unwrap_or(0);
    let limit = usize::try_from(args["limit"].as_i64().unwrap_or(200)).unwrap_or(0).clamp(1, 500);
    let next = first_dues(&dues);
    let mut names: [Vec<&str>; 2] = Default::default();
    for (k, key) in ["vessel", "party"].iter().enumerate() {
        names[k] = all.charters().map(|r| text(&r.doc, key)).filter(|v| !v.is_empty()).collect();
        names[k].sort_unstable();
        names[k].dedup();
    }
    let groups = look["group"].as_str().filter(|g| GROUPS.contains(g)).map(|g| groups(&rows, g).into_iter().map(|(key, name, n)| json!({ "key": key, "name": name, "n": n })).collect::<Vec<_>>());
    Ok(json!({
        "rev": all.rev, "total": rows.len(), "all": all.charters().count(), "rows": rows.iter().skip(at).take(limit).map(|r| brief(&all, r, next.get(&r.id).copied())).collect::<Vec<_>>(),
        "groups": groups, "vessels": names[0], "parties": names[1],
    }))
}

/// Every row that fits, for a file.
pub fn every(app: &App, args: &Value) -> Out<Vec<Value>> {
    let look = look(&app.db()?, args)?;
    let all = store::all(app)?;
    let dues = due::all(app, &all);
    let next = first_dues(&dues);
    Ok(found(&all, &dues, &look, text(args, "q")).into_iter().map(|r| brief(&all, r, next.get(&r.id).copied())).collect())
}

// ---------- views ----------
fn own_views(c: &Connection) -> Out<Vec<Value>> {
    Ok(db::all(c, "SELECT id, name, look FROM views ORDER BY id", [], |r| {
        let look: Value = from_str(&r.get::<_, String>(2)?).unwrap_or_default();
        Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "own": true, "filter": look["filter"], "sort": look["sort"], "group": look["group"], "cols": look["cols"] }))
    })?)
}

pub fn views(c: &Connection) -> Out<Vec<Value>> {
    let first = [("open", json!({ "live": true })), ("all", json!({})), ("tc", json!({ "kind": ["tc"] })), ("voyage", json!({ "kind": ["voyage"] })), ("coa", json!({ "kind": ["coa"] }))];
    let mut out: Vec<Value> = first.into_iter().map(|(id, filter)| json!({ "id": id, "name": "", "own": false, "filter": filter, "sort": [], "group": null, "cols": FIRST })).collect();
    out.extend(own_views(c)?);
    Ok(out)
}

/// Only what a filter knows, so that nothing odd is kept.
fn clean_filter(f: &Value) -> Value {
    let mut out = json!({});
    for key in ["kind", "status"] {
        let all = words(&f[key]);
        if !all.is_empty() {
            out[key] = json!(all.into_iter().take(20).collect::<Vec<_>>());
        }
    }
    for key in ["side", "vessel", "party", "coordinator", "cp_from", "cp_to"] {
        if let Some(v) = f[key].as_str().filter(|v| !v.is_empty()) {
            out[key] = json!(v.chars().take(NAME).collect::<String>());
        }
    }
    if f["live"] == true {
        out["live"] = json!(true);
    }
    out
}

pub fn save_view(c: &Connection, args: &Value) -> Rpc {
    let id = args["view"].as_i64();
    let was = match id {
        Some(id) => Some(own_views(c)?.into_iter().find(|v| v["id"] == id).ok_or_else(|| user("error.view_gone"))?),
        None => None,
    };
    let pick = |key: &str| args.get(key).filter(|v| !v.is_null()).cloned().or_else(|| was.as_ref().map(|w| w[key].clone())).unwrap_or_default();
    let name: String = pick("name").as_str().unwrap_or_default().trim().chars().filter(|c| !c.is_control()).take(NAME).collect();
    if name.is_empty() {
        return Err(user("error.name"));
    }
    let known = |v: Value| -> Vec<Value> { v.as_array().into_iter().flatten().filter(|c| c.as_str().is_some_and(|c| COLS.contains(&c))).cloned().collect() };
    let cols = known(pick("cols"));
    let sort = pick("sort");
    let look = json!({
        "filter": clean_filter(&pick("filter")), "sort": if sort[0].as_str().is_some_and(|c| COLS.contains(&c)) { json!([sort[0], sort[1] == true]) } else { json!([]) },
        "group": args.get("group").cloned().unwrap_or_else(|| pick("group")).as_str().filter(|g| GROUPS.contains(g)), "cols": if cols.is_empty() { json!(FIRST) } else { json!(cols) },
    });
    let id = match id {
        Some(id) => {
            c.execute("UPDATE views SET name = ?2, look = ?3 WHERE id = ?1", params![id, name, look.to_string()])?;
            id
        }
        None => {
            if db::count(c, "SELECT count(*) FROM views", [])? >= VIEWS {
                return Err(user("error.limit_views"));
            }
            c.execute("INSERT INTO views (name, look, at) VALUES (?1, ?2, ?3)", params![name, look.to_string(), now_ms()])?;
            c.last_insert_rowid()
        }
    };
    db::bump(c)?;
    Ok(json!({ "id": id, "rows": views(c)? }))
}

pub fn delete_view(c: &Connection, id: i64) -> Rpc {
    let was = own_views(c)?.into_iter().find(|v| v["id"] == id).ok_or_else(|| user("error.view_gone"))?;
    c.execute("DELETE FROM views WHERE id = ?1", [id])?;
    db::bump(c)?;
    let undo = json!({ "name": was["name"], "filter": was["filter"], "sort": was["sort"], "group": was["group"], "cols": was["cols"] });
    Ok(json!({ "rows": views(c)?, "undo": { "method": "view.save", "args": undo } }))
}
