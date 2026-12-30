//! Many expenses from one table: which column is what, what is wrong with a row, and putting the good ones in.
//! The assistant's `add` goes through the same check.
use crate::budget::Budget;
use crate::calc::{FUNDS, Funds, payable, sum};
use crate::expense::{self, Expense, KINDS, PAYS, SUBS, VENDOR_TYPES};
use crate::parse::{self as reading, Money, money, vendor_key};
use crate::project::{Project, parse, read_funds};
use crate::rpc::{Out, bad, user};
use crate::text::{Say, Texts};
use crate::util::comma;
use crate::{LANGS, ai, checks, db, extract, files, util};
use rusqlite::{Connection, params};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

const MOST: usize = 500;
const COLS: [&str; 19] = [
    "group", "purpose", "kind", "number", "date", "issued", "amount", "vendor", "vendor_type", "biz_no", "sector", "holder", "pay_method", "paid", "category", "item", "goods", "supply", "vat",
];
pub const MUST: [&str; 6] = ["purpose", "kind", "date", "vendor", "item", "supply"];
pub const MONEY: [&str; 4] = ["amount", "supply", "vat", "withholding"];
/// Fields of the expense, not of one of its lines: rows of one group have to agree on them.
const WHOLE: [&str; 13] = ["purpose", "vendor", "kind", "number", "date", "issued", "amount", "vendor_type", "biz_no", "sector", "holder", "pay_method", "paid"];
const LONGEST: [(&str, usize); 8] = [("purpose", 200), ("vendor", 100), ("number", 60), ("biz_no", 30), ("sector", 100), ("holder", 100), ("goods", 200), ("memo", 1000)];
/// What people call them besides the names here.
const KINDS_TOO: [(&str, &str); 5] = [("기타증빙", "other"), ("세금계산서", "etax"), ("계산서", "einvoice"), ("카드", "card"), ("보조금카드", "card")];

type Texted = HashMap<String, String>;

/// The columns of a project, with their titles: a column for each fund it uses.
pub fn cols(p: &Project, say: Say) -> Vec<(String, String)> {
    let one = |k: &str| (k.to_string(), say.t(&format!("col.{k}")));
    let mut out: Vec<(String, String)> = COLS.iter().map(|k| one(k)).collect();
    out.extend((0..FUNDS.len()).filter(|i| p.funds[*i] > 0).map(|i| (format!("fund_{}", FUNDS[i]), say.t(&format!("fund.{}", FUNDS[i])))));
    out.extend([one("withholding"), one("memo")]);
    out
}

fn bare(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase()
}

/// Codes by the names they have in any language.
struct Names(HashMap<(&'static str, String), String>);

impl Names {
    fn new(texts: &Texts) -> Self {
        let mut out = HashMap::new();
        let mut put = |of: &'static str, group: &str, codes: &[&str]| {
            for code in codes {
                out.insert((of, bare(code)), code.to_string());
                for lang in LANGS {
                    out.entry((of, bare(&texts.t(lang, &format!("{group}.{code}"), &[])))).or_insert(code.to_string());
                }
            }
        };
        put("kind", "evidence", &KINDS);
        put("sub", "sub", &SUBS);
        put("vendor_type", "vendor_type", &VENDOR_TYPES);
        put("pay_method", "pay", &PAYS);
        for (name, code) in KINDS_TOO {
            out.entry(("kind", name.into())).or_insert(code.into());
        }
        Names(out)
    }

    fn code(&self, of: &'static str, said: &str) -> Option<String> {
        self.0.get(&(of, bare(said))).cloned()
    }
}

/// One row as it was typed, by column.
pub struct Row {
    pub n: i64,
    pub texts: Texted,
    /// What the person chose; without a choice good rows are on and doubles are off.
    pub on: Option<bool>,
}

#[derive(Default)]
pub struct Seen {
    pub n: i64,
    pub group: String,
    pub status: &'static str,
    pub on: bool,
    pub errors: Vec<String>,
    values: Texted,
    funds: Option<Funds>,
    /// The budget line it names is there.
    placed: bool,
    line: Value,
    whole: Value,
}

impl Seen {
    fn json(&self, p: &Project) -> Value {
        json!({ "n": self.n, "group": self.group, "status": self.status, "on": self.on, "errors": self.errors, "values": self.values, "funds": self.funds.map(|f| p.funds_json(&f)) })
    }
}

struct Checker<'a> {
    b: &'a Budget,
    names: Names,
    titles: HashMap<String, String>,
    say: Say<'a>,
}

impl Checker<'_> {
    fn wrong(&self, col: &str, key: &str) -> String {
        format!("{}: {}", self.titles.get(col).cloned().unwrap_or_else(|| self.say.t(&format!("col.{col}"))), self.say.t(&format!("bad.{key}")))
    }

    fn row(&self, given: &Texted) -> Seen {
        let (b, say) = (self.b, self.say);
        let mut s = Seen { values: given.iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (k.clone(), v.clone())).collect(), ..Default::default() };
        let of = |col: &str| given.get(col).map_or("", |v| v.trim());
        s.group = of("group").to_string();
        for col in MUST.iter().filter(|c| of(c).is_empty()) {
            s.errors.push(self.wrong(col, "required"));
        }
        for (col, most) in LONGEST {
            if of(col).chars().count() > most {
                s.errors.push(self.wrong(col, "long"));
            }
        }
        let mut codes: HashMap<&str, String> = HashMap::new();
        let mut subs: Vec<String> = vec![];
        for (col, group) in [("kind", "evidence"), ("vendor_type", "vendor_type"), ("pay_method", "pay")] {
            if of(col).is_empty() {
                continue;
            }
            let sub = if col == "kind" { self.names.code("sub", of(col)) } else { None };
            match self.names.code(col, of(col)) {
                Some(code) => {
                    s.values.insert(col.into(), say.t(&format!("{group}.{code}")));
                    codes.insert(col, code);
                }
                None if sub.is_some() => {
                    codes.insert(col, "other".into());
                    subs.extend(sub);
                }
                None => s.errors.push(self.wrong(col, "choice")),
            }
        }
        for said in of("subs").split(',').filter(|x| !x.trim().is_empty()) {
            match self.names.code("sub", said) {
                Some(code) if !subs.contains(&code) => subs.push(code),
                Some(_) => {}
                None => s.errors.push(self.wrong("kind", "choice")),
            }
        }
        let mut days: HashMap<&str, String> = HashMap::new();
        for col in ["date", "issued", "paid"] {
            if of(col).is_empty() {
                continue;
            }
            match reading::date(of(col), &b.project.start, &b.project.end) {
                Some(d) => {
                    s.values.insert(col.into(), d.iso.clone());
                    days.insert(col, d.iso);
                }
                None => s.errors.push(self.wrong(col, "date")),
            }
        }
        let mut won: HashMap<String, i64> = HashMap::new();
        for col in MONEY.iter().map(|c| c.to_string()).chain(FUNDS.iter().map(|k| format!("fund_{k}"))) {
            match money(of(&col)) {
                Money::Empty => {}
                Money::Won(n) => {
                    s.values.insert(col.clone(), comma(n));
                    won.insert(col, n);
                }
                Money::Bad => s.errors.push(self.wrong(&col, "money")),
            }
        }
        let line = self.line(of("category"), of("item"), &mut s.errors);
        s.placed = line.is_some();
        let (supply, vat) = (won.get("supply").copied().unwrap_or(0), won.get("vat").copied().unwrap_or(0));
        let date = days.get("date").cloned().unwrap_or_default();
        let own: Vec<usize> = (0..FUNDS.len()).filter(|i| won.contains_key(&format!("fund_{}", FUNDS[*i]))).collect();
        s.line = json!({ "line_id": line, "goods": of("goods"), "supply": supply, "vat": vat, "auto": own.is_empty() });
        if own.is_empty() {
            s.funds = Some(expense::divide(b, line, &date, supply, vat));
        } else {
            let mut funds = Funds::default();
            for i in own {
                funds[i] = won[&format!("fund_{}", FUNDS[i])];
            }
            let exec = payable(b.project.taxed, supply, vat);
            if sum(&funds) != exec {
                s.errors.push(say.with("bulk.funds_differ", &[("sum", comma(sum(&funds))), ("exec", comma(exec))]));
            }
            s.line["funds"] = parse(&crate::project::funds_text(&funds));
            s.funds = Some(funds);
        }
        let code = |k: &str| codes.get(k).cloned().unwrap_or_default();
        let on = |k: &str| days.get(k).cloned().unwrap_or_default();
        s.whole = json!({ "purpose": of("purpose"), "vendor": of("vendor"), "vendor_type": code("vendor_type"), "biz_no": of("biz_no"), "sector": of("sector"), "holder": of("holder"),
            "pay_method": code("pay_method"), "paid": on("paid"), "withholding": won.get("withholding").copied().unwrap_or(0), "memo": of("memo"),
            "evidence": { "kind": code("kind"), "number": of("number"), "date": date, "issued": on("issued"), "amount": won.get("amount"), "subs": subs } });
        s
    }

    /// The budget line a row names, by its item, its code, or category and item.
    fn line(&self, category: &str, item: &str, errors: &mut Vec<String>) -> Option<i64> {
        if item.is_empty() {
            return None;
        }
        let same = |a: &str, b: &str| bare(a) == bare(b);
        let mut hits: Vec<_> = self.b.lines.iter().filter(|l| same(&l.item, item) || same(&l.code, item) || same(&l.key(), item)).collect();
        if !category.is_empty() {
            hits.retain(|l| same(&l.category, category));
        }
        match hits[..] {
            [l] => return Some(l.id),
            [] => errors.push(self.say.with("finding.no_item", &[("item", item.to_string())])),
            _ => errors.push(self.say.with("bulk.item_twice", &[("item", item.to_string())])),
        }
        None
    }
}

/// What makes two expenses look like the same one.
fn mark(date: &str, vendor: &str, supply: i64, number: &str) -> (String, String, i64, String) {
    (date.to_string(), vendor_key(vendor), supply, checks::plain(number))
}

/// Checks rows against the budget and the expenses already there.
pub fn check(b: &Budget, all: &[Expense], rows: &[Row], say: Say) -> Vec<Seen> {
    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, r) in rows.iter().enumerate() {
        let g = r.texts.get("group").map_or("", |g| g.trim());
        groups.entry(if g.is_empty() { format!("\0{i}") } else { g.to_string() }).or_default().push(i);
    }
    let checker = Checker { b, names: Names::new(say.texts), titles: cols(&b.project, say).into_iter().collect(), say };
    let there: std::collections::HashSet<_> = all.iter().map(|e| mark(&e.evidence.date, &e.vendor, e.lines.iter().map(|l| l.supply).sum(), &e.evidence.number)).collect();
    let mut out: Vec<Option<Seen>> = rows.iter().map(|_| None).collect();
    for of in groups.values() {
        // A cell left empty in the later rows of a group is the same as above.
        let mut first: Texted = HashMap::new();
        for col in WHOLE {
            if let Some(v) = of.iter().filter_map(|i| rows[*i].texts.get(col)).find(|v| !v.trim().is_empty()) {
                first.insert(col.into(), v.clone());
            }
        }
        let mut seen: Vec<Seen> = of
            .iter()
            .map(|i| {
                let mut texts = rows[*i].texts.clone();
                if of.len() > 1 {
                    for (col, v) in &first {
                        let cell = texts.entry(col.clone()).or_default();
                        if cell.trim().is_empty() {
                            *cell = v.clone();
                        }
                    }
                }
                let mut s = checker.row(&texts);
                if of.len() > 1 {
                    // Shown as it was typed: what was filled in from above stays out of the cell.
                    s.values.retain(|k, _| rows[*i].texts.get(k).is_some_and(|v| !v.trim().is_empty()));
                }
                s.n = rows[*i].n;
                s
            })
            .collect();
        if of.len() > 1 {
            let agree = |s: &Seen| {
                let mut w = s.whole.clone();
                w["memo"] = Value::Null;
                w["withholding"] = Value::Null;
                w
            };
            let same = seen.iter().all(|s| agree(s) == agree(&seen[0]));
            for s in &mut seen {
                if !same {
                    s.errors.push(say.t("bulk.group_differs"));
                }
                if of.len() > 50 {
                    s.errors.push(say.t("bad.lines"));
                }
            }
        }
        let gross: i64 = seen.iter().map(|s| s.line["supply"].as_i64().unwrap_or(0) + s.line["vat"].as_i64().unwrap_or(0)).sum();
        let withheld: i64 = seen.iter().map(|s| s.whole["withholding"].as_i64().unwrap_or(0)).sum();
        if withheld > gross {
            seen[0].errors.push(checker.wrong("withholding", "withholding"));
        }
        let broken = seen.iter().any(|s| !s.errors.is_empty());
        let supply: i64 = seen.iter().map(|s| s.line["supply"].as_i64().unwrap_or(0)).sum();
        let w = &seen[0].whole;
        let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
        let dup = there.contains(&mark(&text(&w["evidence"]["date"]), &text(&w["vendor"]), supply, &text(&w["evidence"]["number"])));
        let chosen = of.iter().find_map(|i| rows[*i].on);
        for (s, i) in seen.into_iter().zip(of) {
            let mut s = s;
            if broken && s.errors.is_empty() {
                s.errors.push(say.t("bulk.group_error"));
            }
            s.status = if broken { "error" } else if dup { "dup" } else { "ok" };
            s.on = !broken && chosen.unwrap_or(!dup);
            if broken {
                s.funds = None;
            }
            out[*i] = Some(s);
        }
    }
    out.into_iter().flatten().collect()
}

/// The expenses of the rows that are on, each with the numbers of its rows.
pub fn expenses(seen: &[Seen]) -> Vec<(Vec<i64>, Value)> {
    let mut out: Vec<(Vec<i64>, String, Value)> = vec![];
    for s in seen.iter().filter(|s| s.on) {
        if let Some((ns, _, v)) = out.iter_mut().find(|(_, g, _)| !s.group.is_empty() && *g == s.group) {
            ns.push(s.n);
            if let Some(lines) = v["lines"].as_array_mut() {
                lines.push(s.line.clone());
            }
            v["withholding"] = json!(v["withholding"].as_i64().unwrap_or(0) + s.whole["withholding"].as_i64().unwrap_or(0));
            let (had, more) = (v["memo"].as_str().unwrap_or_default(), s.whole["memo"].as_str().unwrap_or_default());
            if !more.is_empty() && !had.contains(more) {
                let both = format!("{had} {more}");
                v["memo"] = json!(both.trim().chars().take(1000).collect::<String>());
            }
            continue;
        }
        let mut v = s.whole.clone();
        v["lines"] = json!([s.line]);
        out.push((vec![s.n], s.group.clone(), v));
    }
    out.into_iter().map(|(ns, _, v)| (ns, v)).collect()
}

// ---------- the table of a project, kept until it is saved or cleared ----------
/// `{name, truncated, titles, map: {index: col}, rows: [{n, cells, edits, on, placed}], next, done: [{batch, rows, of: [[expense, [n]]]}]}`
fn kept(c: &Connection, project: i64) -> Out<Value> {
    let data: Option<String> = db::one(c, "SELECT data FROM imports WHERE project_id = ?1", [project], |r| r.get(0))?;
    Ok(data.map_or(Value::Null, |s| parse(&s)))
}

fn some(c: &Connection, project: i64) -> Out<Value> {
    let v = kept(c, project)?;
    if v.is_null() { Err(user("error.changed")) } else { Ok(v) }
}

fn put(c: &Connection, project: i64, v: &Value) -> Out<()> {
    c.execute("INSERT INTO imports (project_id, data) VALUES (?1, ?2) ON CONFLICT (project_id) DO UPDATE SET data = excluded.data", params![project, v.to_string()])?;
    Ok(())
}

fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

/// What a kept table says, cell by cell: the column's text unless the person typed over it.
fn rows_of(v: &Value) -> Vec<Row> {
    let map: Vec<(usize, &str)> = v["map"].as_object().into_iter().flatten().filter_map(|(i, col)| Some((i.parse().ok()?, col.as_str().filter(|c| !c.is_empty())?))).collect();
    list(&v["rows"])
        .map(|r| {
            let mut texts: Texted = map.iter().map(|(i, col)| (col.to_string(), r["cells"][*i].as_str().unwrap_or_default().trim().to_string())).collect();
            for (col, x) in r["edits"].as_object().into_iter().flatten() {
                texts.insert(col.clone(), x.as_str().unwrap_or_default().trim().to_string());
            }
            Row { n: r["n"].as_i64().unwrap_or(0), texts, on: r["on"].as_bool() }
        })
        .collect()
}

fn look(c: &Connection, b: &Budget, v: &Value, say: Say) -> Out<Vec<Seen>> {
    Ok(check(b, &expense::load(c, b.project.id, None)?, &rows_of(v), say))
}

fn json_of(b: &Budget, v: &Value, seen: &[Seen], say: Say) -> Value {
    if v.is_null() || seen.is_empty() {
        return Value::Null;
    }
    let columns: Vec<Value> = list(&v["titles"]).enumerate().map(|(i, t)| json!({ "index": i, "title": t, "col": v["map"][i.to_string()].as_str().unwrap_or_default() })).collect();
    let cols: Vec<Value> = cols(&b.project, say).into_iter().map(|(col, title)| json!({ "must": MUST.contains(&col.as_str()), "col": col, "title": title })).collect();
    let n = |status: &str| seen.iter().filter(|s| s.status == status).count();
    json!({ "name": v["name"], "truncated": v["truncated"], "columns": columns, "cols": cols, "counts": { "all": seen.len(), "ok": n("ok"), "error": n("error"), "dup": n("dup") },
        "rows": seen.iter().map(|s| s.json(&b.project)).collect::<Vec<_>>() })
}

pub fn now(c: &Connection, b: &Budget, say: Say) -> Out<Value> {
    let v = kept(c, b.project.id)?;
    Ok(json_of(b, &v, &look(c, b, &v, say)?, say))
}

/// Keeps a changed table and which of its rows had their budget line, then answers with it.
fn store(c: &Connection, b: &Budget, mut v: Value, say: Say) -> Out<Value> {
    let seen = look(c, b, &v, say)?;
    for (r, s) in v["rows"].as_array_mut().into_iter().flatten().zip(&seen) {
        r["placed"] = json!(s.placed);
    }
    put(c, b.project.id, &v)?;
    Ok(json_of(b, &v, &seen, say))
}

/// Titles in every language, so a form taken in one can be read in another.
fn all_titles(p: &Project, texts: &Texts) -> Vec<(String, String)> {
    LANGS.iter().flat_map(|lang| cols(p, Say { texts, lang })).collect()
}

pub fn read(c: &Connection, data: &Path, b: &Budget, args: &Value, say: Say) -> Out<Value> {
    let (name, table) = match args["text"].as_str() {
        Some(text) if text.trim().is_empty() => return Err(user("error.nothing")),
        Some(text) => (String::new(), extract::rows_of(&reading::nfc(text))),
        None => files::rows_of(c, data, &args["file_id"])?,
    };
    let known = all_titles(&b.project, say.texts);
    let table: Vec<Vec<String>> = table.into_iter().filter(|r| r.iter().any(|x| !x.trim().is_empty())).collect();
    if table.is_empty() {
        return Err(user("error.no_rows"));
    }
    let matched: Vec<Vec<String>> = table.iter().take(10).map(|r| ai::columns_by_title(r, &known)).collect();
    let hits = |i: usize| matched[i].iter().filter(|c| !c.is_empty()).count();
    let best = (0..matched.len()).rev().max_by_key(|i| hits(*i)).unwrap_or(0);
    let words = |r: &[String]| r.iter().filter(|x| x.chars().any(char::is_alphabetic)).count();
    // A table of its own making may name every column in a way not known here.
    let head = if hits(best) >= 2 { best } else { table.iter().take(10).position(|r| words(r) >= 2 && !r.iter().any(|x| matches!(money(x), Money::Won(_)))).ok_or_else(|| user("error.no_header"))? };
    let map: Map<String, Value> = matched[head].iter().enumerate().filter(|(_, col)| !col.is_empty()).map(|(i, col)| (i.to_string(), json!(col))).collect();
    let group = matched[head].iter().position(|col| col == "group");
    let samples: Vec<String> = LANGS.iter().map(|l| say.texts.t(l, "sample.tag", &[])).collect();
    let made_up = |r: &Vec<String>| group.and_then(|i| r.get(i)).is_some_and(|g| samples.iter().any(|s| s == g.trim()));
    let body: Vec<&Vec<String>> = table[head + 1..].iter().filter(|r| !made_up(r)).collect();
    if body.is_empty() {
        return Err(user("error.no_rows"));
    }
    let rows: Vec<Value> = body.iter().take(MOST).enumerate().map(|(i, cells)| json!({ "n": i + 1, "cells": cells, "edits": {}, "on": null })).collect();
    if let Some(id) = args["file_id"].as_i64()
        && files::get(c, id)?.is_some_and(|(f, _)| f.links == 0 && !f.shared)
    {
        files::delete(c, data, &args["file_id"])?;
    }
    let titles: Vec<&str> = table[head].iter().map(|t| t.trim()).collect();
    store(c, b, json!({ "name": name, "truncated": body.len().saturating_sub(MOST), "titles": titles, "map": map, "next": rows.len() + 1, "rows": rows, "done": [] }), say)
}

pub fn clear(c: &Connection, project: i64) -> Out<Value> {
    c.execute("DELETE FROM imports WHERE project_id = ?1", [project])?;
    Ok(Value::Null)
}

/// `{map: {index: col}}`: only the columns named change, and a field sits on one column.
pub fn map(c: &Connection, b: &Budget, args: &Value, say: Say) -> Out<Value> {
    let mut v = some(c, b.project.id)?;
    let known: Vec<String> = cols(&b.project, say).into_iter().map(|c| c.0).collect();
    for (i, col) in args["map"].as_object().into_iter().flatten() {
        let col = col.as_str().unwrap_or_default();
        if !col.is_empty() && !known.iter().any(|k| k == col) || i.parse::<usize>().is_ok_and(|i| i >= list(&v["titles"]).count()) {
            return Err(bad("choice", "map"));
        }
        if let Some(m) = v["map"].as_object_mut() {
            m.retain(|_, c| c.as_str() != Some(col));
            if !col.is_empty() {
                m.insert(i.clone(), json!(col));
            } else {
                m.remove(i);
            }
        }
    }
    store(c, b, v, say)
}

fn row_mut<'a>(v: &'a mut Value, n: &Value) -> Out<&'a mut Value> {
    v["rows"].as_array_mut().into_iter().flatten().find(|r| r["n"] == *n).ok_or_else(|| user("error.gone"))
}

pub fn edit(c: &Connection, b: &Budget, args: &Value, say: Say) -> Out<Value> {
    let mut v = some(c, b.project.id)?;
    let known: Vec<String> = cols(&b.project, say).into_iter().map(|c| c.0).collect();
    let row = row_mut(&mut v, &args["n"])?;
    for (col, x) in args["values"].as_object().into_iter().flatten() {
        if !known.contains(col) {
            return Err(bad("choice", "values"));
        }
        row["edits"][col] = json!(x.as_str().map_or_else(|| if x.is_null() { String::new() } else { x.to_string() }, |s| s.chars().take(2000).collect()));
    }
    store(c, b, v, say)
}

pub fn add(c: &Connection, b: &Budget, say: Say) -> Out<Value> {
    let mut v = some(c, b.project.id)?;
    let n = v["next"].as_i64().unwrap_or(1);
    if list(&v["rows"]).count() >= MOST {
        return Err(user("error.too_many_expenses"));
    }
    v["next"] = json!(n + 1);
    if let Some(rows) = v["rows"].as_array_mut() {
        rows.push(json!({ "n": n, "cells": [], "edits": {}, "on": null }));
    }
    store(c, b, v, say)
}

pub fn remove(c: &Connection, b: &Budget, args: &Value, say: Say) -> Out<Value> {
    let mut v = some(c, b.project.id)?;
    if let Some(rows) = v["rows"].as_array_mut() {
        rows.retain(|r| r["n"] != args["n"]);
    }
    store(c, b, v, say)
}

/// Rows of one group go in together or not at all.
pub fn pick(c: &Connection, b: &Budget, args: &Value, say: Say) -> Out<Value> {
    let mut v = some(c, b.project.id)?;
    let rows = rows_of(&v);
    let group = |r: &Row| r.texts.get("group").map_or(String::new(), |g| g.trim().to_string());
    let mine = rows.iter().find(|r| args["n"] == r.n).map(group).ok_or_else(|| user("error.gone"))?;
    for r in rows.iter().filter(|r| args["n"] == r.n || (!mine.is_empty() && group(r) == mine)) {
        row_mut(&mut v, &json!(r.n))?["on"] = json!(args["on"] == true);
    }
    store(c, b, v, say)
}

/// What the model is asked about the columns: titles and the first rows.
pub fn sheet(c: &Connection, project: i64) -> Out<(Vec<String>, Vec<Vec<String>>)> {
    let v = some(c, project)?;
    let words = |v: &Value| list(v).map(|x| x.as_str().unwrap_or_default().to_string()).collect::<Vec<_>>();
    Ok((words(&v["titles"]), list(&v["rows"]).take(5).map(|r| words(&r["cells"])).collect()))
}

/// Puts the rows that are on in as drafts. Rows whose budget item went away since they were checked are asked about first.
pub fn save(c: &Connection, b: &Budget, args: &Value, say: Say) -> Out<Value> {
    let mut v = some(c, b.project.id)?;
    let seen = look(c, b, &v, say)?;
    let gone = list(&v["rows"]).zip(&seen).filter(|(r, s)| r["placed"] == true && !s.placed).count();
    if gone > 0 && args["drop_gone"] != true {
        return Ok(json!({ "ask": { "gone": gone }, "import": json_of(b, &v, &seen, say) }));
    }
    let of = expenses(&seen);
    if of.is_empty() {
        return Err(user("error.no_rows"));
    }
    let batch = util::batch();
    let values: Vec<Value> = of.iter().map(|x| x.1.clone()).collect();
    let ids = expense::add(c, b, &values, "import", &batch, say)?;
    let on: Vec<i64> = of.iter().flat_map(|x| x.0.clone()).collect();
    let is_on = |r: &Value| r["n"].as_i64().is_some_and(|n| on.contains(&n));
    let went: Vec<Value> = list(&v["rows"]).filter(|r| is_on(r)).cloned().collect();
    if let Some(rows) = v["rows"].as_array_mut() {
        rows.retain(|r| !is_on(r));
    }
    let pairs: Vec<Value> = ids.iter().zip(&of).map(|(id, (ns, _))| json!([id, ns])).collect();
    if let Some(done) = v["done"].as_array_mut() {
        done.push(json!({ "batch": batch, "rows": went, "of": pairs }));
    }
    store(c, b, v, say)?;
    Ok(json!({ "n": ids.len(), "batch": batch }))
}

/// After an undo: the rows of the expenses that were taken back stand in the table again.
pub fn back(c: &Connection, b: &Budget, batch: &str, say: Say) -> Out<()> {
    let mut v = kept(c, b.project.id)?;
    let Some(at) = list(&v["done"]).position(|d| d["batch"] == batch) else { return Ok(()) };
    let done = v["done"].as_array_mut().map(|d| d.remove(at)).unwrap_or_default();
    let mut ns: Vec<i64> = vec![];
    for x in list(&done["of"]) {
        if expense::project_of(c, x[0].as_i64().unwrap_or(0))?.is_none() {
            ns.extend(crate::rpc::ids(&x[1]));
        }
    }
    if let Some(rows) = v["rows"].as_array_mut() {
        rows.extend(list(&done["rows"]).filter(|r| r["n"].as_i64().is_some_and(|n| ns.contains(&n))).cloned());
        rows.sort_by_key(|r| r["n"].as_i64());
    }
    store(c, b, v, say)?;
    Ok(())
}

/// The flat fields an assistant sends, as a row of a table.
pub fn flat(n: i64, v: &Value) -> Row {
    let mut texts: Texted = HashMap::new();
    for (k, x) in v.as_object().into_iter().flatten() {
        let said = match x {
            Value::String(s) => s.trim().to_string(),
            Value::Null => continue,
            Value::Array(all) => all.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(","),
            x => x.to_string(),
        };
        texts.insert(k.clone(), said);
    }
    if let Ok(funds) = read_funds(&v["funds"], "funds") {
        texts.remove("funds");
        if v["funds"].is_object() {
            texts.extend(FUNDS.iter().zip(funds).filter(|(_, n)| *n > 0).map(|(k, n)| (format!("fund_{k}"), n.to_string())));
        }
    }
    Row { n, texts, on: None }
}
