//! The lists of documents: one page of rows, with how many there are in each state and under each flag.
use crate::books::cx::{Cx, Row, list as items, opt_id};
use crate::books::{cases, clock, fields};
use crate::num;
use plugin_kit::rpc::{Out, s};
use plugin_kit::rusqlite::params_from_iter;
use plugin_kit::rusqlite::types::Value as Sql;
use plugin_kit::serde_json::{Map, Value, json};

pub const PAGE: i64 = 50;

pub fn offset(args: &Value) -> i64 {
    args["offset"].as_i64().unwrap_or(0).max(0)
}

/// For `LIKE … ESCAPE '\'`: the text anywhere.
pub fn like(text: &str) -> String {
    format!(
        "%{}%",
        text.replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    )
}

/// Something to filter by. `shown`: also written on the row.
pub struct Flag {
    pub key: &'static str,
    pub sql: String,
    pub shown: bool,
}

pub fn flag(key: &'static str, sql: impl Into<String>, shown: bool) -> Flag {
    Flag {
        key,
        sql: sql.into(),
        shown,
    }
}

pub struct List {
    /// Everything after FROM. `d` is the document, `k` its case and `h` the ship.
    pub from: String,
    /// Further columns of a row.
    pub more: &'static str,
    pub number: &'static str,
    pub title: &'static str,
    /// True for a row that holds the text, which is `?1`.
    pub text: &'static str,
    /// The day to sort by for `due`.
    pub due: &'static str,
    pub states: &'static [&'static str],
    pub flags: Vec<Flag>,
    /// The flag that makes a row late, and the day it is late since.
    pub late: Option<(&'static str, &'static str)>,
    pub page: i64,
}

/// The rows as the contract has them, each with what was read for it.
pub struct Page {
    pub rows: Vec<(Value, Row)>,
    pub out: Map<String, Value>,
}

pub fn list(cx: &Cx, l: &List, args: &Value) -> Out<Page> {
    let mut vars = vec![Sql::Text(like(&s(args, "text")))];
    let mut wheres = vec![if s(args, "text").is_empty() {
        "?1 = ?1".to_string()
    } else {
        format!("({})", l.text)
    }];
    let mut add = |sql: &str, v: Sql| {
        vars.push(v);
        wheres.push(sql.replace('?', &format!("?{}", vars.len())));
    };
    if let Some(ship) = opt_id(args, "ship") {
        add("k.ship_id = ?", Sql::Integer(ship));
    }
    for (key, sql) in [("from", "d.date >= ?"), ("to", "d.date <= ?")] {
        if let Some(day) = fields::day(cx, key, &args[key])? {
            add(sql, Sql::Text(day));
        }
    }
    if args["closed"] != true {
        wheres.push("k.closed_on IS NULL".into());
    }
    let base = format!("FROM {} WHERE {}", l.from, wheres.join(" AND "));
    let sums: String = l
        .flags
        .iter()
        .enumerate()
        .map(|(i, f)| format!(", coalesce(sum({}), 0) AS f{i}", f.sql))
        .collect();
    let by_state = cx.rows(
        &format!("SELECT d.state, count(*) AS n{sums} {base} GROUP BY d.state"),
        params_from_iter(vars.clone()),
    )?;
    let n_of = |state: &str| {
        by_state
            .iter()
            .find(|r| r.s("state") == state)
            .map_or(0, |r| r.n("n"))
    };
    let states: Map<String, Value> = l
        .states
        .iter()
        .map(|s| (s.to_string(), json!(n_of(s))))
        .collect();
    let flags = l.flags.iter().enumerate().map(|(i, f)| {
        (
            f.key.to_string(),
            json!(by_state.iter().map(|r| r.n(&format!("f{i}"))).sum::<i64>()),
        )
    });
    let flags: Map<String, Value> = flags.collect();

    let mut only = String::new();
    let state = s(args, "state");
    if l.states.contains(&state.as_str()) {
        only += &format!(" AND d.state = '{state}'");
    }
    if let Some(f) = l.flags.iter().find(|f| f.key == args["flag"]) {
        only += &format!(" AND ({})", f.sql);
    }
    let total = cx.count(
        &format!("SELECT count(*) {base}{only}"),
        params_from_iter(vars.clone()),
    )?;
    let dir = if args["dir"] == "asc" { "ASC" } else { "DESC" };
    let sort = match args["sort"].as_str().unwrap_or("date") {
        "number" => format!("{} {dir}", l.number),
        "ship" => format!("h.name {dir}"),
        "title" => format!("{} COLLATE NOCASE {dir}", l.title),
        "state" => {
            let order: String = l
                .states
                .iter()
                .enumerate()
                .map(|(i, s)| format!(" WHEN '{s}' THEN {i}"))
                .collect();
            format!("CASE d.state{order} END {dir}")
        }
        "due" => format!("{0} IS NULL, {0} {dir}", l.due),
        _ => format!("d.date {dir}"),
    };
    let marks: String = l
        .flags
        .iter()
        .enumerate()
        .map(|(i, f)| format!(", ({}) AS f{i}", f.sql))
        .collect();
    let at = offset(args);
    let rows = cx.rows(
        &format!(
            "SELECT d.id, d.ver, {} AS number, d.state, d.date, {} AS title, k.id AS case_id, k.ship_id, h.name AS ship, k.sample, k.closed_on,
                EXISTS (SELECT 1 FROM requests u WHERE u.case_id = k.id AND u.urgency = 'high') AS urgent, {} AS due{}{marks}
            {base}{only} ORDER BY {sort}, d.date DESC, d.id DESC LIMIT {} OFFSET {at}",
            l.number, l.title, l.due, l.more, l.page
        ),
        params_from_iter(vars),
    )?;
    let facts = cases::facts(cx, &rows.iter().map(|r| r.n("case_id")).collect::<Vec<_>>())?;
    let more = at + (rows.len() as i64) < total;
    let rows = rows.into_iter().map(|r| {
        let on = |f: &(usize, &Flag)| r.on(&format!("f{}", f.0));
        let marks: Vec<&str> = l.flags.iter().enumerate().filter(|f| f.1.shown && on(f)).map(|f| f.1.key).collect();
        let late = l.late.filter(|(key, _)| l.flags.iter().enumerate().any(|f| f.1.key == *key && on(&f)));
        let currency = r.d("currency");
        let v = json!({ "id": r.v("id"), "ver": r.v("ver"), "number": r.v("number"), "state": r.v("state"), "flags": marks,
            "late_days": late.map_or(0, |(_, day)| clock::late(r.d(day), cx.today)), "date": r.v("date"),
            "ship": { "id": r.v("ship_id"), "name": r.v("ship") }, "title": r.v("title"), "supplier": r.v("supplier"),
            "total": currency.map(|c| num::money(r.n("total"), c)), "currency": currency, "steps": facts[&r.n("case_id")].short(),
            "urgent": r.on("urgent"), "sample": r.on("sample"), "closed": r.d("closed_on").is_some() });
        (v, r)
    });
    let rows = rows.collect();
    // Of the marked rows only those that still exist, also when the filter hides them.
    let marked: Vec<i64> = items(args, "chosen")
        .iter()
        .filter_map(Value::as_i64)
        .collect();
    let marked = marked
        .iter()
        .map(i64::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let chosen = cx.rows(
        &format!("SELECT d.id FROM {} WHERE d.id IN ({marked})", l.from),
        [],
    )?;
    let chosen: Vec<Value> = chosen.iter().map(|r| r.v("id")).collect();
    let mut out = vec![
        ("total", json!(total)),
        ("more", json!(more)),
        ("states", json!(states)),
        ("flags", json!(flags)),
    ];
    if args["chosen"].is_array() {
        out.push(("chosen", json!(chosen)));
    }
    Ok(Page {
        rows,
        out: out.into_iter().map(|(k, v)| (k.to_string(), v)).collect(),
    })
}

impl Page {
    /// The answer, with what `more` adds to each row.
    pub fn done(self, more: impl Fn(&mut Value, &Row)) -> Value {
        let mut out = self.out;
        let rows: Vec<Value> = self
            .rows
            .into_iter()
            .map(|(mut v, r)| {
                more(&mut v, &r);
                v
            })
            .collect();
        out.insert("rows".into(), json!(rows));
        Value::Object(out)
    }
}
