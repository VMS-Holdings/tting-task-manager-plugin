//! The figures of a month, each with the rows that make it: the values of the rows always add up to the figure.
use crate::check::Month;
use crate::read;
use crate::rows::{self, Get, Names, Row, load};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const FIXED: &[&str] = &[
    "shares_in", "shares_fit", "shares_back", "shares_total", "members", "card_paid", "shared", "people", "visits", "minutes", "signed", "bank_in", "bank_out", "balance",
];
/// Rows the screen gets at a time.
pub const PAGE: usize = 200;

pub struct Figure {
    pub id: String,
    pub project: Option<String>,
    pub unit: &'static str,
    pub value: Option<i64>,
    /// For signatures: how many there should be.
    pub of: Option<i64>,
    /// Whether the month has what this is counted from. Another document is held only against a figure that is known.
    pub known: bool,
    pub rows: Vec<(&'static str, i64, i64)>,
}

/// Whether a value of another document can be about this figure.
pub fn exists(c: &Connection, org: i64, id: &str) -> Out<bool> {
    if FIXED.contains(&id) {
        return Ok(true);
    }
    let Some(project) = id.strip_prefix("spent.").or_else(|| id.strip_prefix("left.")).and_then(|n| n.parse::<i64>().ok()) else { return Ok(false) };
    Ok(db::count(c, "SELECT count(*) FROM projects WHERE org = ?1 AND id = ?2", (org, project))? > 0)
}

/// What each member has paid in until the end of the month: the newest carried balance, else what the member started with, then
/// every payment and refund after it.
fn shares_total(c: &Connection, m: &Month) -> Out<Vec<(&'static str, i64, i64)>> {
    let mut of: HashMap<i64, Vec<Row>> = HashMap::new();
    for e in load(c, "share_entries", "WHERE org = ?1 AND month <= ?2 ORDER BY month, date, id", (m.org, &m.month))? {
        of.entry(e.i("member")).or_default().push(e);
    }
    let mut out = vec![];
    for member in &m.members {
        let mine = of.remove(&member.i("id")).unwrap_or_default();
        // Without a day a carried balance stands at the start of its month, and a payment at the end.
        let at = |e: &Row| if e.s("date").is_empty() { format!("{}-{}", e.s("month"), if e.s("kind") == "carry" { "00" } else { "99" }) } else { e.s("date").to_string() };
        let start = mine.iter().filter(|e| e.s("kind") == "carry").max_by_key(|e| (at(e), e.i("id")));
        let from = start.map(at).unwrap_or_default();
        match start {
            Some(e) => out.push(("share_entries", e.i("id"), e.i("amount"))),
            None => out.extend(member.oi("opening").map(|n| ("members", member.i("id"), n))),
        }
        for e in mine.iter().filter(|e| e.s("kind") != "carry" && at(e) >= from) {
            out.push(("share_entries", e.i("id"), if e.s("kind") == "refund" { -e.i("amount") } else { e.i("amount") }));
        }
    }
    Ok(out)
}

/// What each project got until the end of the month.
pub fn spent(c: &Connection, org: i64, month: &str) -> Out<HashMap<i64, Vec<(i64, i64)>>> {
    let sql = "SELECT a.project, a.id, a.amount FROM allocations a WHERE a.org = ?1
        AND coalesce((SELECT min(substr(p.date, 1, 7)) FROM card_payments p WHERE p.org = a.org AND p.code = a.code), a.month) <= ?2 ORDER BY a.id";
    let mut out: HashMap<i64, Vec<(i64, i64)>> = HashMap::new();
    for (project, id, n) in db::all(c, sql, (org, month), |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))? {
        out.entry(project).or_default().push((id, n));
    }
    Ok(out)
}

pub fn of(c: &Connection, m: &Month) -> Out<Vec<Figure>> {
    let mut out: Vec<Figure> = vec![];
    let mut add = |id: &str, unit: &'static str, known: bool, rows: Vec<(&'static str, i64, i64)>| {
        out.push(Figure { id: id.into(), project: None, unit, value: Some(rows.iter().map(|r| r.2).sum()), of: None, known, rows });
    };
    let entries = |kind: &str| m.entries().filter(|e| e.s("kind") == kind).map(|e| ("share_entries", e.i("id"), e.i("amount"))).collect::<Vec<_>>();
    let ledger = m.entries().next().is_some();
    add("shares_in", "won", ledger, entries("pay"));
    add("shares_fit", "won", ledger && m.has_bank(), m.pays().filter(|e| m.linked(e) > 0).map(|e| ("share_entries", e.i("id"), m.linked(e))).collect());
    add("shares_back", "won", ledger, entries("refund"));
    let total = shares_total(c, m)?;
    add("shares_total", "won", !total.is_empty(), total);
    let last = read::iso(read::ends(&m.month).1);
    add("members", "people", !m.members.is_empty(), m.members.iter().filter(|x| x.s("joined") <= last.as_str()).map(|x| ("members", x.i("id"), 1)).collect());
    add("card_paid", "won", m.has_cards(), m.codes.iter().flat_map(|c| &c.payments).map(|p| ("card_payments", p.i("id"), p.i("amount") - p.i("cancelled"))).collect());
    let shares: Vec<_> = m.codes.iter().flat_map(|c| &c.shares).map(|a| ("allocations", a.i("id"), a.i("amount"))).collect();
    add("shared", "won", !shares.is_empty(), shares);
    let spent = spent(c, m.org, &m.month)?;
    for p in &m.projects {
        let id = p.i("id");
        let rows: Vec<_> = spent.get(&id).into_iter().flatten().map(|(a, n)| ("allocations", *a, *n)).collect();
        let less: Vec<_> = rows.iter().map(|r| (r.0, r.1, -r.2)).collect();
        add(&format!("spent.{id}"), "won", !rows.is_empty(), rows);
        if let Some(plan) = p.oi("plan") {
            add(&format!("left.{id}"), "won", true, [("projects", id, plan)].into_iter().chain(less).collect());
        }
    }
    let done: Vec<&Row> = m.services.iter().filter(|s| !s.b("cancelled")).collect();
    let known = !m.services.is_empty();
    let mut seen = HashSet::new();
    add("people", "people", known, done.iter().filter(|s| seen.insert(s.s("user_no").trim())).map(|s| ("services", s.i("id"), 1)).collect());
    add("visits", "times", known, done.iter().map(|s| ("services", s.i("id"), 1)).collect());
    add("minutes", "minutes", known, done.iter().filter_map(|s| Some(("services", s.i("id"), s.oi("minutes")?))).collect());
    add("signed", "signs", known, m.to_sign().map(|s| ("services", s.i("id"), i64::from(s.b("signed")))).collect());
    let bank = |dir: &str| m.txs().filter(|t| t.s("dir") == dir).map(|t| ("bank_txs", t.i("id"), t.i("amount"))).collect::<Vec<_>>();
    let any = m.txs().next().is_some();
    add("bank_in", "won", any, bank("in"));
    add("bank_out", "won", any, bank("out"));
    let balance = m.bank_balance();
    let last_tx = m.last_tx.iter().filter_map(|t| Some(("bank_txs", t.i("id"), t.oi("balance")?))).collect();
    add("balance", "won", balance.is_some(), last_tx);
    for f in &mut out {
        if f.id == "signed" {
            f.of = Some(m.needed);
        }
        if f.id == "balance" {
            f.value = balance;
        }
        let project = f.id.split_once('.').and_then(|(_, id)| id.parse().ok());
        f.project = project.map(|id: i64| m.names.project(id).to_string());
    }
    Ok(out)
}

/// The figures as they are fixed at a closing: rows only by their ids and values, by table.
pub fn freeze(figures: &[Figure]) -> Value {
    let one = |f: &Figure| {
        let mut rows: Vec<(&str, Vec<[i64; 2]>)> = vec![];
        for (table, id, n) in &f.rows {
            match rows.last_mut().filter(|(t, _)| t == table) {
                Some((_, all)) => all.push([*id, *n]),
                None => rows.push((table, vec![[*id, *n]])),
            }
        }
        json!({ "id": f.id, "project": f.project, "unit": f.unit, "value": f.value, "of": f.of, "rows": rows })
    };
    Value::Array(figures.iter().map(one).collect())
}

fn count_rows(f: &Value) -> usize {
    f["rows"].as_array().into_iter().flatten().map(|r| r[1].as_array().map_or(0, Vec::len)).sum()
}

/// For the screen. `now`: frozen or just counted, both as `freeze` makes them. `before`: the closing to compare with.
pub fn shown(now: &Value, before: Option<&Value>, reported: &[Row]) -> Vec<Value> {
    let was = |id: &Value| before.and_then(|b| b["figures"].as_array()?.iter().find(|f| f["id"] == *id)).map(|f| f["value"].clone());
    now.as_array()
        .into_iter()
        .flatten()
        .map(|f| {
            let docs: Vec<Value> = reported
                .iter()
                .filter(|r| r["figure"] == f["id"])
                .map(|r| json!({ "id": r["id"], "rev": r["rev"], "doc": r["doc"], "value": r["value"], "diff": f["value"].as_i64().map(|n| r.i("value") - n) }))
                .collect();
            json!({ "id": f["id"], "project": f["project"], "unit": f["unit"], "value": f["value"], "of": f["of"], "rows": count_rows(f),
                "was": was(&f["id"]).filter(|w| *w != f["value"]), "reported": docs })
        })
        .collect()
}

/// The rows of one figure with what they are called, and the sum of all of them.
pub fn evidence(c: &Connection, org: i64, figures: &Value, id: &str) -> Rpc {
    let f = figures.as_array().into_iter().flatten().find(|f| f["id"] == id).ok_or_else(|| user("error.gone"))?;
    let names = Names::load(c, org)?;
    let all: Vec<(&str, i64, i64)> = f["rows"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|r| r[1].as_array().into_iter().flatten().map(|x| (r[0].as_str().unwrap_or_default(), x[0].as_i64().unwrap_or(0), x[1].as_i64().unwrap_or(0))))
        .collect();
    let mut out = vec![];
    for (table, id, value) in all.iter().take(PAGE) {
        let r = rows::get(c, table, *id)?.unwrap_or_default();
        let (label, sub) = match *table {
            "services" => (r.s("user_no").to_string(), names.project(r.i("project")).to_string()),
            "card_payments" => (r.s("code").into(), r.s("store").into()),
            "allocations" => (names.label(table, &r), r.s("used_for").into()),
            "bank_txs" => (names.label(table, &r), if r.s("payer").is_empty() { String::new() } else { r.s("memo").into() }),
            _ => (names.label(table, &r), String::new()),
        };
        let date = if *table == "members" { r.s("joined") } else { r.s("date") };
        out.push(json!({ "table": table, "id": id, "label": label, "sub": sub, "date": date, "value": value }));
    }
    Ok(json!({ "rows": out, "sum": all.iter().map(|r| r.2).sum::<i64>(), "more": all.len() > PAGE }))
}
