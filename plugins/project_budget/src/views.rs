//! What the screen and the tools read. Every sum comes from `book::cells`; the lists are the rows behind the sums.
use crate::book::{self, Base, IN, Key, OUT, PAID, Sums, cells, fiscal_year, rate};
use crate::journal::Pen;
use crate::rpc::{Out, Rpc, s, user};
use crate::{amounts, dates, db};
use rusqlite::{Connection, Params, Row};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};

const LIST_MAX: usize = 200;
const SPENDS_MAX: usize = 1000;
const FOUND_MAX: usize = 50;
/// Currencies without a smaller part.
const WHOLE: [&str; 16] = ["BIF", "CLP", "DJF", "GNF", "ISK", "JPY", "KMF", "KRW", "PYG", "RWF", "UGX", "UYI", "VND", "XAF", "XOF", "XPF"];

pub fn int(a: &Value, k: &str) -> Option<i64> {
    a[k].as_i64().or_else(|| a[k].as_f64().filter(|f| f.fract() == 0.0 && f.abs() < 9e15).map(|f| f as i64))
}

/// A row's id. 0 stands for none.
pub fn id(a: &Value, k: &str) -> Option<i64> {
    int(a, k).filter(|v| *v != 0)
}

pub fn flag(a: &Value, k: &str) -> bool {
    a[k].as_bool().unwrap_or(false)
}

/// The fiscal year a call is about.
pub fn year(a: &Value) -> Out<i64> {
    int(a, "year").filter(|y| (1900..=2999).contains(y)).ok_or_else(|| user("error.day"))
}

pub fn cell_name(base: &Base, k: &Key) -> String {
    let parts = [base.project(k.project).map(|p| &p.name), base.account(k.account).map(|a| &a.name), base.fund(k.fund).map(|f| &f.name)];
    parts.into_iter().flatten().map(String::as_str).collect::<Vec<_>>().join(" · ")
}

/// Whether the cell is one money goes out of.
pub fn pays(base: &Base, k: &Key) -> bool {
    base.account(k.account).is_some_and(|a| a.side == OUT)
}

fn scope(project: i64) -> Option<i64> {
    (project != 0).then_some(project)
}

// ---------- the rows ----------

#[derive(Debug, Clone)]
pub struct Spend {
    pub id: i64,
    pub rev: i64,
    pub no: i64,
    pub day: String,
    pub key: Key,
    pub year: i64,
    pub amount: i64,
    pub refund: bool,
    pub what: String,
    pub vendor: String,
    pub order: Option<i64>,
    pub order_what: Option<String>,
    pub sample: bool,
}

impl Spend {
    pub fn no(&self) -> String {
        format!("{}-{:03}", self.year, self.no)
    }

    /// Money that came back counts against what was spent.
    pub fn net(&self) -> i64 {
        if self.refund { -self.amount } else { self.amount }
    }

    pub fn json(&self) -> Value {
        json!({ "id": self.id, "rev": self.rev, "no": self.no(), "day": self.day, "project": self.key.project, "year": self.year, "account": self.key.account,
            "fund": self.key.fund, "amount": self.amount, "refund": self.refund, "what": self.what, "vendor": self.vendor, "order": self.order,
            "order_what": self.order_what, "sample": self.sample })
    }
}

/// `cond` speaks of `s`, the payment. The newest come first.
pub fn spends(c: &Connection, cond: &str, p: impl Params) -> Out<Vec<Spend>> {
    let sql = format!(
        "SELECT s.id, s.rev, s.no, s.day, s.project, s.account, s.fund, s.year, s.amount, s.refund, s.what, s.vendor, s.order_id, o.what, s.sample
         FROM spends s LEFT JOIN orders o ON o.id = s.order_id WHERE {cond} ORDER BY s.day DESC, s.id DESC"
    );
    let read = |r: &Row<'_>| {
        Ok(Spend {
            id: r.get(0)?, rev: r.get(1)?, no: r.get(2)?, day: r.get(3)?, key: Key { project: r.get(4)?, account: r.get(5)?, fund: r.get(6)? }, year: r.get(7)?,
            amount: r.get(8)?, refund: r.get(9)?, what: r.get(10)?, vendor: r.get(11)?, order: r.get(12)?, order_what: r.get(13)?, sample: r.get(14)?,
        })
    };
    Ok(db::all(c, &sql, p, read)?)
}

#[derive(Debug, Clone)]
pub struct Order {
    pub id: i64,
    pub rev: i64,
    pub day: String,
    pub key: Key,
    pub year: i64,
    pub vendor: String,
    pub what: String,
    pub no: String,
    pub amount: i64,
    pub status: String,
    pub paid: i64,
    pub pays: i64,
    pub sample: bool,
}

impl Order {
    /// Ordered and still to pay.
    pub fn left(&self) -> i64 {
        if self.status == "open" { (self.amount - self.paid).max(0) } else { 0 }
    }

    pub fn shown(&self) -> &str {
        if self.status == "open" && self.left() == 0 { "paid" } else { &self.status }
    }

    pub fn json(&self) -> Value {
        json!({ "id": self.id, "rev": self.rev, "day": self.day, "project": self.key.project, "year": self.year, "account": self.key.account, "fund": self.key.fund,
            "vendor": self.vendor, "what": self.what, "no": self.no, "amount": self.amount, "status": self.status, "shown": self.shown(), "paid": self.paid,
            "left": self.left(), "pays": self.pays, "sample": self.sample })
    }
}

/// `cond` speaks of `o`, the order. The newest come first.
pub fn orders(c: &Connection, cond: &str, p: impl Params) -> Out<Vec<Order>> {
    let sql = format!(
        "SELECT o.id, o.rev, o.day, o.project, o.account, o.fund, o.year, o.vendor, o.what, o.no, o.amount, o.status, {PAID},
         (SELECT count(*) FROM spends s WHERE s.order_id = o.id), o.sample FROM orders o WHERE {cond} ORDER BY o.day DESC, o.id DESC"
    );
    let read = |r: &Row<'_>| {
        Ok(Order {
            id: r.get(0)?, rev: r.get(1)?, day: r.get(2)?, key: Key { project: r.get(3)?, account: r.get(4)?, fund: r.get(5)? }, year: r.get(6)?, vendor: r.get(7)?,
            what: r.get(8)?, no: r.get(9)?, amount: r.get(10)?, status: r.get(11)?, paid: r.get(12)?, pays: r.get(13)?, sample: r.get(14)?,
        })
    };
    Ok(db::all(c, &sql, p, read)?)
}

#[derive(Debug, Clone)]
pub struct Line {
    pub account: i64,
    pub fund: i64,
    pub amount: i64,
}

#[derive(Debug, Clone)]
pub struct Change {
    pub id: i64,
    pub rev: i64,
    pub project: i64,
    pub year: i64,
    pub kind: String,
    pub title: String,
    pub reason: String,
    pub status: String,
    pub approved_on: String,
    pub approve_note: String,
    pub hint_on: String,
    /// The day it was written.
    pub made: String,
    pub sample: bool,
    pub lines: Vec<Line>,
}

impl Change {
    pub fn ok(&self) -> bool {
        self.status == "ok"
    }

    pub fn day(&self) -> &str {
        if self.ok() { &self.approved_on } else { &self.made }
    }

    /// What the lines of the spending side add and take away.
    pub fn up_down(&self, base: &Base) -> (i64, i64) {
        let out = self.lines.iter().filter(|l| base.account(l.account).is_some_and(|a| a.side == OUT)).map(|l| l.amount);
        out.fold((0, 0), |(up, down), v| (up + v.max(0), down + v.min(0)))
    }

    pub fn json(&self, base: &Base) -> Value {
        let (up, down) = self.up_down(base);
        json!({ "id": self.id, "rev": self.rev, "project": self.project, "year": self.year, "kind": self.kind, "title": self.title, "reason": self.reason,
            "status": self.status, "approved_on": self.approved_on, "approve_note": self.approve_note, "hint_on": self.hint_on, "up": up, "down": down, "sample": self.sample })
    }
}

/// `cond` speaks of `h`, the change. The waiting ones come first, then the newest.
pub fn changes(c: &Connection, cond: &str, p: impl Params) -> Out<Vec<Change>> {
    let sql = format!(
        "SELECT h.id, h.rev, h.project, h.year, h.kind, h.title, h.reason, h.status, h.approved_on, h.approve_note, h.hint_on,
         date(h.made / 1000, 'unixepoch', 'localtime'), h.sample FROM changes h WHERE {cond} ORDER BY h.status = 'wait' DESC, h.approved_on DESC, h.id DESC"
    );
    let read = |r: &Row<'_>| {
        Ok(Change {
            id: r.get(0)?, rev: r.get(1)?, project: r.get(2)?, year: r.get(3)?, kind: r.get(4)?, title: r.get(5)?, reason: r.get(6)?, status: r.get(7)?,
            approved_on: r.get(8)?, approve_note: r.get(9)?, hint_on: r.get(10)?, made: r.get(11)?, sample: r.get(12)?, lines: vec![],
        })
    };
    let mut all = db::all(c, &sql, p, read)?;
    for h in &mut all {
        h.lines = db::all(c, "SELECT account, fund, amount FROM change_lines WHERE change = ?1 ORDER BY id", [h.id], |r| Ok(Line { account: r.get(0)?, fund: r.get(1)?, amount: r.get(2)? }))?;
    }
    Ok(all)
}

pub fn spend(c: &Connection, id: i64) -> Out<Option<Spend>> {
    Ok(spends(c, "s.id = ?1", [id])?.pop())
}

pub fn order(c: &Connection, id: i64) -> Out<Option<Order>> {
    Ok(orders(c, "o.id = ?1", [id])?.pop())
}

pub fn change(c: &Connection, id: i64) -> Out<Option<Change>> {
    Ok(changes(c, "h.id = ?1", [id])?.pop())
}

/// How many rows hang on each project, item or fund. `col` names which.
fn used(c: &Connection, col: &str) -> Out<HashMap<i64, i64>> {
    let lines = if col == "project" { "SELECT project FROM changes".into() } else { format!("SELECT {col} FROM change_lines") };
    let sql = format!("SELECT {col}, count(*) FROM (SELECT {col} FROM budgets UNION ALL {lines} UNION ALL SELECT {col} FROM orders UNION ALL SELECT {col} FROM spends) GROUP BY 1");
    Ok(db::all(c, &sql, [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect())
}

pub fn projects(c: &Connection, base: &Base) -> Out<Vec<Value>> {
    let n = used(c, "project")?;
    Ok(base.projects.iter().map(|p| json!({ "id": p.id, "name": p.name, "start": p.start, "rev": p.rev, "sample": p.sample, "used": n.get(&p.id).unwrap_or(&0) })).collect())
}

pub fn funds(c: &Connection, base: &Base) -> Out<Vec<Value>> {
    let n = used(c, "fund")?;
    Ok(base.funds.iter().map(|f| json!({ "id": f.id, "name": f.name, "rev": f.rev, "sample": f.sample, "used": n.get(&f.id).unwrap_or(&0) })).collect())
}

pub fn accounts(c: &Connection, base: &Base) -> Out<Vec<Value>> {
    let n = used(c, "account")?;
    let row = |a: &book::Account| {
        json!({ "id": a.id, "side": a.side, "parent": a.parent, "name": a.name, "depth": base.depth(a.id), "leaf": base.leaf(a.id), "rev": a.rev, "sample": a.sample,
            "used": n.get(&a.id).unwrap_or(&0) })
    };
    Ok(base.accounts.iter().map(row).collect())
}

/// One row as its list shows it.
pub fn one(c: &Connection, kind: &str, id: i64) -> Out<Option<Value>> {
    let base = Base::load(c)?;
    let named = |rows: Vec<Value>| rows.into_iter().find(|r| r["id"] == id);
    Ok(match kind {
        "spend" => spend(c, id)?.map(|s| s.json()),
        "order" => order(c, id)?.map(|o| o.json()),
        "change" => change(c, id)?.map(|h| detail(c, &base, &h)).transpose()?,
        "project" => named(projects(c, &base)?),
        "fund" => named(funds(c, &base)?),
        "account" => named(accounts(c, &base)?),
        _ => return Err(user("error.failed")),
    })
}

// ---------- the frame ----------

pub fn digits(code: &str) -> i64 {
    if WHOLE.contains(&code) { 0 } else { 2 }
}

/// The year today falls in, for one project or for the first of all.
pub fn this_year(base: &Base, project: i64) -> i64 {
    fiscal_year(&dates::today(), base.project(project).or(base.projects.first()).map_or(1, |p| p.start))
}

pub fn state(c: &Connection, lang: &str, ai: bool, a: &Value) -> Rpc {
    let base = Base::load(c)?;
    let last = db::setting(c, "last")?;
    let asked = |k| int(a, k).or_else(|| int(&last, k));
    // The only project there is stands open, so its budget can be written at once.
    let only = if let [p] = base.projects.as_slice() { p.id } else { 0 };
    let project = asked("project").filter(|p| base.project(*p).is_some()).unwrap_or(only);
    let year = asked("year").filter(|y| (1900..=2999).contains(y)).unwrap_or_else(|| this_year(&base, project));
    let here = json!({ "project": project, "year": year });
    if here != last {
        db::put_setting(c, "last", &here)?;
    }
    let sql = "SELECT DISTINCT year FROM (SELECT project, year FROM budgets UNION SELECT project, year FROM changes UNION SELECT project, year FROM orders UNION SELECT project, year FROM spends)
               WHERE ?1 IS NULL OR project = ?1";
    let mut years: BTreeSet<i64> = db::all(c, sql, [scope(project)], |r| r.get(0))?.into_iter().collect();
    // One step more on both sides, so any year can be reached.
    years.extend([year - 1, year, year + 1]);
    let mine = base.projects.iter().filter(|p| project == 0 || p.id == project).map(|p| this_year(&base, p.id));
    for now in mine.chain([this_year(&base, project)]) {
        years.extend([now - 1, now, now + 1]);
    }
    let wait = db::count(c, "SELECT count(*) FROM changes WHERE status = 'wait' AND (?1 IS NULL OR project = ?1) AND year = ?2", (scope(project), year))?;
    let open = orders(c, "o.status = 'open' AND (?1 IS NULL OR o.project = ?1) AND o.year = ?2", (scope(project), year))?.iter().filter(|o| o.left() > 0).count();
    let code = currency(c, lang)?;
    let ui = db::setting(c, "ui")?;
    Ok(json!({ "rev": db::rev(c)?, "today": dates::today(), "currency": { "code": code, "digits": digits(&code) }, "ai": ai, "project": project, "year": year, "years": years,
        "projects": projects(c, &base)?, "funds": funds(c, &base)?, "accounts": accounts(c, &base)?, "counts": { "wait": wait, "open": open },
        "sample": base.projects.iter().any(|p| p.sample), "ui": if ui.is_object() { ui } else { json!({}) } }))
}

/// For the widget: what each project can still spend in the year today falls in.
pub fn brief(c: &Connection, lang: &str) -> Rpc {
    let base = Base::load(c)?;
    let mut rows = vec![];
    for p in &base.projects {
        let (mut sum, mut short) = (Sums::default(), 0);
        for (_, v) in cells(c, Some(p.id), this_year(&base, p.id))?.iter().filter(|(k, _)| pays(&base, k)) {
            sum.add(v);
            short += i64::from(v.left() < 0);
        }
        if (sum.budget(), sum.spent, sum.open) != (0, 0, 0) {
            rows.push(json!({ "id": p.id, "name": p.name, "budget": sum.budget(), "spent": sum.spent, "open": sum.open, "left": sum.left(), "short": short }));
        }
    }
    let code = currency(c, lang)?;
    Ok(json!({ "rev": db::rev(c)?, "today": dates::today(), "currency": code, "rows": rows }))
}

pub fn currency(c: &Connection, lang: &str) -> Out<String> {
    let first = match lang {
        "ko" => "KRW",
        "ja" => "JPY",
        "zh-Hans" => "CNY",
        "es" | "fr" => "EUR",
        "pt-BR" => "BRL",
        _ => "USD",
    };
    Ok(db::setting(c, "currency")?.as_str().unwrap_or(first).to_string())
}

// ---------- the report ----------

#[derive(Default)]
struct Tally {
    all: Sums,
    short: i64,
    funds: BTreeMap<i64, Sums>,
}

impl Tally {
    fn add(&mut self, k: &Key, v: &Sums) {
        self.all.add(v);
        self.short += i64::from(v.left() < 0);
        self.funds.entry(k.fund).or_default().add(v);
    }

    /// `who`: what this row stands for, over the empty row.
    fn row(&self, key: String, name: &str, depth: usize, leaf: bool, who: Value) -> Value {
        let part = |v: &Sums| json!({ "budget": v.budget(), "spent": v.spent, "open": v.open, "left": v.left() });
        let mut row = json!({ "key": key, "account": null, "project": null, "fund": null, "name": name, "path": [], "depth": depth, "leaf": leaf,
            "rate": rate(self.all.budget(), self.all.spent), "short": self.short, "funds": self.funds.iter().map(|(f, v)| (f.to_string(), part(v))).collect::<Map<_, _>>() });
        for more in [part(&self.all), who] {
            if let (Some(row), Value::Object(more)) = (row.as_object_mut(), more) {
                row.extend(more);
            }
        }
        row
    }
}

/// The names above an item.
pub fn above(base: &Base, account: i64) -> Vec<&str> {
    let mut line: Vec<&str> = base.line(account).into_iter().map(|a| a.name.as_str()).collect();
    line.pop();
    line
}

/// `account` and `fund` narrow it down for the tools; the screen leaves them out.
pub fn report(c: &Connection, a: &Value) -> Rpc {
    let base = Base::load(c)?;
    let (project, year, by) = (int(a, "project").unwrap_or(0), year(a)?, s(a, "by"));
    let (account, fund, only) = (id(a, "account"), id(a, "fund"), flag(a, "short"));
    let mut all = cells(c, scope(project), year)?;
    all.retain(|k, _| pays(&base, k) && account.is_none_or(|t| base.within(k.account, t)) && fund.is_none_or(|f| k.fund == f));
    let wait: i64 = all.values().map(|v| v.wait).sum();
    let short = all.values().filter(|v| v.left() < 0).count();
    all.retain(|_, v| (v.base, v.changes, v.spent, v.open) != (0, 0, 0, 0) && (!only || v.left() < 0));
    let mut total = Tally::default();
    all.iter().for_each(|(k, v)| total.add(k, v));
    let mut rows = vec![];
    if by == "project" || by == "fund" {
        let of = |k: &Key| if by == "project" { k.project } else { k.fund };
        let tops: Vec<(i64, &str)> = if by == "project" { base.projects.iter().map(|p| (p.id, p.name.as_str())).collect() } else { base.funds.iter().map(|f| (f.id, f.name.as_str())).collect() };
        for (top, name) in tops {
            let (mut sum, mut under) = (Tally::default(), HashMap::<i64, Tally>::new());
            for (k, v) in all.iter().filter(|(k, _)| of(k) == top) {
                sum.add(k, v);
                under.entry(k.account).or_default().add(k, v);
            }
            if under.is_empty() {
                continue;
            }
            let (p, by) = (&by[..1], by.as_str());
            rows.push(sum.row(format!("{p}{top}"), name, 1, false, json!({ by: top })));
            for x in &base.accounts {
                if let Some(t) = under.get(&x.id) {
                    rows.push(t.row(format!("{p}{top}a{}", x.id), &x.name, 2, true, json!({ by: top, "account": x.id, "path": above(&base, x.id) })));
                }
            }
        }
    } else {
        let mut tree = HashMap::<i64, Tally>::new();
        for (k, v) in &all {
            base.line(k.account).iter().for_each(|x| tree.entry(x.id).or_default().add(k, v));
        }
        for x in &base.accounts {
            if let Some(t) = tree.get(&x.id) {
                rows.push(t.row(format!("a{}", x.id), &x.name, base.depth(x.id), base.leaf(x.id), json!({ "account": x.id })));
            }
        }
    }
    Ok(json!({ "rows": rows, "total": total.row("total".into(), "", 0, false, json!({})), "short": short, "wait": wait }))
}

/// One cell, or everything under a higher item, with the rows behind each number.
pub fn cell(c: &Connection, a: &Value) -> Rpc {
    let base = Base::load(c)?;
    let (project, year, account, fund) = (int(a, "project").unwrap_or(0), year(a)?, id(a, "account"), id(a, "fund"));
    let wanted = |k: &Key| account.map_or_else(|| pays(&base, k), |t| base.within(k.account, t)) && fund.is_none_or(|f| f == k.fund);
    let mut sum = Sums::default();
    cells(c, scope(project), year)?.iter().filter(|(k, _)| wanted(k)).for_each(|(_, v)| sum.add(v));
    let at = (scope(project), year);
    let (mut done, mut waits) = (vec![], vec![]);
    for h in changes(c, "(?1 IS NULL OR h.project = ?1) AND h.year = ?2", at)? {
        let mine: Vec<i64> = h.lines.iter().filter(|l| wanted(&Key { project: h.project, account: l.account, fund: l.fund })).map(|l| l.amount).collect();
        if !mine.is_empty() {
            let by = base.project(h.project).map(|p| p.name.as_str());
            let line = json!({ "kind": "change", "id": h.id, "day": h.day(), "name": h.title, "by": by, "amount": mine.iter().sum::<i64>() });
            if h.ok() { &mut done } else { &mut waits }.push(line);
        }
    }
    let spent = spends(c, "(?1 IS NULL OR s.project = ?1) AND s.year = ?2", at)?;
    let spent = spent.iter().filter(|x| wanted(&x.key)).map(|x| json!({ "kind": "spend", "id": x.id, "day": x.day, "name": x.what, "by": x.vendor, "amount": x.net() }));
    let open = orders(c, "(?1 IS NULL OR o.project = ?1) AND o.year = ?2", at)?;
    let open = open.iter().filter(|x| wanted(&x.key) && x.left() > 0).map(|x| json!({ "kind": "order", "id": x.id, "day": x.day, "name": x.what, "by": x.vendor, "amount": x.left() }));
    let mut lists = json!({});
    let mut more = json!({});
    for (name, mut rows) in [("changes", done), ("waits", waits), ("spends", spent.collect()), ("orders", open.collect())] {
        more[name] = json!(rows.len().saturating_sub(LIST_MAX));
        rows.truncate(LIST_MAX);
        lists[name] = json!(rows);
    }
    let name = match (account, fund) {
        (Some(x), _) => base.account(x).map(|x| x.name.as_str()),
        (_, Some(f)) => base.fund(f).map(|f| f.name.as_str()),
        _ => base.project(project).map(|p| p.name.as_str()),
    };
    Ok(json!({ "name": name.unwrap_or_default(), "path": account.map(|x| above(&base, x)).unwrap_or_default(), "base": sum.base, "changes": sum.changes, "wait": sum.wait,
        "budget": sum.budget(), "spent": sum.spent, "open": sum.open, "left": sum.left(), "lists": lists, "more": more }))
}

// ---------- the lists ----------

pub fn budget(c: &Connection, a: &Value) -> Rpc {
    let base = Base::load(c)?;
    let (project, year, view) = (int(a, "project").unwrap_or(0), year(a)?, s(a, "view"));
    let side = if s(a, "side") == IN { IN } else { OUT };
    let pick = |v: &Sums| match view.as_str() {
        "changes" => v.changes,
        "wait" => v.wait,
        "budget" => v.budget(),
        _ => v.base,
    };
    let (mut at, mut ins, mut outs, mut touched) = (BTreeMap::<(i64, i64), i64>::new(), 0, 0, false);
    for (k, v) in cells(c, scope(project), year)? {
        let amount = pick(&v);
        *if pays(&base, &k) { &mut outs } else { &mut ins } += amount;
        touched |= v.changes != 0 || v.spent != 0;
        if amount != 0 && pays(&base, &k) == (side == OUT) {
            *at.entry((k.account, k.fund)).or_default() += amount;
        }
    }
    let rows: Vec<Value> = at.iter().map(|((account, fund), amount)| json!({ "account": account, "fund": fund, "amount": amount })).collect();
    let edit = project != 0 && !["changes", "wait", "budget"].contains(&view.as_str());
    Ok(json!({ "cells": rows, "sum_in": ins, "sum_out": outs, "touched": touched, "edit": edit }))
}

pub fn change_list(c: &Connection, a: &Value) -> Rpc {
    let base = Base::load(c)?;
    let rows = changes(c, "(?1 IS NULL OR h.project = ?1) AND h.year = ?2", (scope(int(a, "project").unwrap_or(0)), year(a)?))?;
    Ok(json!({ "rows": rows.iter().map(|h| h.json(&base)).collect::<Vec<_>>() }))
}

/// A change with what its approval does to each cell.
pub fn detail(c: &Connection, base: &Base, h: &Change) -> Rpc {
    let now = cells(c, Some(h.project), h.year)?;
    let (mut lines, mut shorts) = (vec![], vec![]);
    for l in &h.lines {
        let k = Key { project: h.project, account: l.account, fund: l.fund };
        let v = now.get(&k).copied().unwrap_or_default();
        let (before, after) = if h.ok() { (-l.amount, 0) } else { (0, l.amount) };
        let out = pays(base, &k);
        let left = |by: i64| if out { v.left() + by } else { 0 };
        if left(after) < 0 && l.amount < 0 {
            shorts.push(json!({ "name": cell_name(base, &k), "left": left(after) }));
        }
        lines.push(json!({ "account": l.account, "fund": l.fund, "amount": l.amount, "side": if out { OUT } else { IN }, "budget_before": v.budget() + before,
            "budget_after": v.budget() + after, "left_before": left(before), "left_after": left(after) }));
    }
    let mut out = h.json(base);
    (out["lines"], out["shorts"]) = (json!(lines), json!(shorts));
    Ok(out)
}

pub fn order_list(c: &Connection, a: &Value) -> Rpc {
    let all = orders(c, "(?1 IS NULL OR o.project = ?1) AND o.year = ?2", (scope(int(a, "project").unwrap_or(0)), year(a)?))?;
    let (open, done): (Vec<_>, Vec<_>) = all.iter().partition(|o| o.shown() == "open");
    let rows = if flag(a, "done") { &done } else { &open };
    Ok(json!({ "rows": rows.iter().map(|o| o.json()).collect::<Vec<_>>(), "open_sum": open.iter().map(|o| o.left()).sum::<i64>(), "n_open": open.len(), "n_done": done.len() }))
}

pub fn order_view(c: &Connection, id: i64) -> Rpc {
    let mut out = order(c, id)?.ok_or_else(|| user("error.gone"))?.json();
    out["list"] = json!(spends(c, "s.order_id = ?1", [id])?.iter().map(Spend::json).collect::<Vec<_>>());
    Ok(out)
}

pub fn spend_list(c: &Connection, a: &Value) -> Rpc {
    let base = Base::load(c)?;
    // One payment is found wherever it is now, also after its day moved it to another year.
    let mut all = match id(a, "id") {
        Some(one) => spends(c, "s.id = ?1", [one])?,
        None => spends(c, "(?1 IS NULL OR s.project = ?1) AND s.year = ?2", (scope(int(a, "project").unwrap_or(0)), year(a)?))?,
    };
    let vendors: BTreeSet<String> = all.iter().map(|x| x.vendor.clone()).filter(|v| !v.is_empty()).collect();
    let (from, to, vendor, group) = (s(a, "from"), s(a, "to"), s(a, "vendor"), s(a, "group"));
    let (account, fund) = (id(a, "account"), id(a, "fund"));
    all.retain(|x| {
        (from.is_empty() || x.day >= from)
            && (to.is_empty() || x.day <= to)
            && account.is_none_or(|t| base.within(x.key.account, t))
            && fund.is_none_or(|f| x.key.fund == f)
            && (vendor.is_empty() || if vendor == "-" { x.vendor.is_empty() } else { x.vendor == vendor })
    });
    // Items in the order of the tree, vendors by name with the nameless last.
    let place: HashMap<i64, usize> = base.accounts.iter().enumerate().map(|(n, x)| (x.id, n)).collect();
    let mut groups: BTreeMap<(usize, &str), Vec<&Spend>> = BTreeMap::new();
    for x in &all {
        let key = match group.as_str() {
            "account" => (place.get(&x.key.account).copied().unwrap_or(0), base.account(x.key.account).map_or("", |a| a.name.as_str())),
            "vendor" => (usize::from(x.vendor.is_empty()), x.vendor.as_str()),
            _ => (0, ""),
        };
        groups.entry(key).or_default().push(x);
    }
    let sum = |rows: &[&Spend]| rows.iter().map(|x| x.net()).sum::<i64>();
    let mut room = SPENDS_MAX;
    let mut shown = vec![];
    for ((_, name), rows) in &groups {
        let part: Vec<Value> = rows.iter().take(room).map(|x| x.json()).collect();
        room -= part.len();
        shown.push(json!({ "name": name, "n": rows.len(), "sum": sum(rows), "rows": part }));
    }
    Ok(json!({ "groups": shown, "n": all.len(), "sum": sum(&all.iter().collect::<Vec<_>>()), "more": all.len() > SPENDS_MAX, "vendors": vendors }))
}

/// Where the last payment to the same vendor went, in this project first.
pub fn vendor(c: &Connection, a: &Value) -> Rpc {
    let sql = "SELECT project, account, fund FROM spends WHERE vendor = ?1 AND vendor <> '' ORDER BY project = ?2 DESC, day DESC, id DESC LIMIT 1";
    let row = db::one(c, sql, (s(a, "name"), int(a, "project")), |r| Ok(json!({ "project": r.get::<_, i64>(0)?, "account": r.get::<_, i64>(1)?, "fund": r.get::<_, i64>(2)? })))?;
    Ok(row.unwrap_or(Value::Null))
}

/// Every word has to be somewhere in the row, or the whole is its amount.
pub struct Query {
    words: Vec<String>,
    amount: Option<i64>,
}

impl Query {
    pub fn new(q: &str) -> Self {
        Query { words: q.to_lowercase().split_whitespace().map(String::from).collect(), amount: amounts::read(q) }
    }

    pub fn hits(&self, texts: &[&str], amount: &[i64]) -> bool {
        let text = texts.join("\n").to_lowercase();
        self.words.iter().all(|w| text.contains(w.as_str())) || self.amount.is_some_and(|v| amount.iter().any(|a| a.abs() == v.abs()))
    }
}

pub fn find(c: &Connection, a: &Value) -> Rpc {
    let q = Query::new(&s(a, "q"));
    if q.words.is_empty() {
        return Ok(json!({ "rows": [], "more": 0 }));
    }
    let base = Base::load(c)?;
    let sub = |parts: [&str; 2]| parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · ");
    let mut rows = vec![];
    for x in spends(c, "1", [])?.iter().filter(|x| q.hits(&[&x.what, &x.vendor, &x.no()], &[x.amount])) {
        rows.push((x.day.clone(), json!({ "kind": "spend", "id": x.id, "day": x.day, "name": x.what, "sub": sub([&x.no(), &x.vendor]), "amount": x.net(), "project": x.key.project, "year": x.year })));
    }
    for x in orders(c, "1", [])?.iter().filter(|x| q.hits(&[&x.what, &x.vendor, &x.no], &[x.amount])) {
        rows.push((x.day.clone(), json!({ "kind": "order", "id": x.id, "day": x.day, "name": x.what, "sub": sub([&x.no, &x.vendor]), "amount": x.amount, "project": x.key.project, "year": x.year })));
    }
    for h in changes(c, "1", [])? {
        let (up, down) = h.up_down(&base);
        let lines: Vec<i64> = h.lines.iter().map(|l| l.amount).chain([up, down]).collect();
        if q.hits(&[&h.title, &h.reason, &h.approve_note], &lines) {
            let amount = if up != 0 { up } else if down != 0 { down } else { h.lines.iter().map(|l| l.amount).sum() };
            rows.push((h.day().into(), json!({ "kind": "change", "id": h.id, "day": h.day(), "name": h.title, "sub": h.reason, "amount": amount, "project": h.project, "year": h.year })));
        }
    }
    rows.sort_by(|a, b| b.0.cmp(&a.0));
    let more = rows.len().saturating_sub(FOUND_MAX);
    Ok(json!({ "rows": rows.into_iter().take(FOUND_MAX).map(|(_, r)| r).collect::<Vec<_>>(), "more": more }))
}

/// What saving would do to the cell. It really writes the row, in a transaction the caller throws away.
pub fn preview(c: &Connection, a: &Value) -> Rpc {
    let base = Base::load(c)?;
    let pen = Pen::new(c);
    let (day, seen, spending) = (s(a, "day"), int(a, "seen_year"), s(a, "kind") != "order");
    let day = if dates::valid(&day) { Some(day) } else { None };
    let to = if spending { id(a, "order").map(|o| order(c, o)).transpose()?.flatten() } else { None };
    let project = to.as_ref().map(|o| o.key.project).or_else(|| id(a, "project")).and_then(|p| base.project(p));
    let by_day = day.as_deref().zip(project).map(|(d, p)| fiscal_year(d, p.start));
    let year = to.as_ref().map(|o| o.year).or(by_day).or(seen).unwrap_or_else(|| this_year(&base, project.map_or(0, |p| p.id)));
    let mut out = json!({ "year": year, "before": null, "after": null, "over_order": 0, "year_of_order": to.as_ref().map(|o| o.year).filter(|y| by_day.is_some_and(|d| d != *y)),
        "out_of_year": seen.is_some_and(|y| y != year), "future": day.as_deref().is_some_and(|d| *d > *dates::today()), "order_left": 0, "moves_pays": 0 });
    let account = id(a, "account").filter(|x| base.leaf(*x));
    let fund = id(a, "fund").filter(|f| base.fund(*f).is_some());
    let key = match (&to, project, account, fund) {
        (Some(o), ..) => o.key,
        (_, Some(p), Some(account), Some(fund)) => Key { project: p.id, account, fund },
        _ => return Ok(out),
    };
    let left = || -> Out<i64> { Ok(cells(c, Some(key.project), year)?.get(&key).copied().unwrap_or_default().left()) };
    let amount = int(a, "amount").unwrap_or(0).clamp(0, crate::edit::ONE_MAX);
    let at = json!({ "project": key.project, "year": year, "account": key.account, "fund": key.fund, "day": day.unwrap_or_default(), "amount": amount });
    let with = |more: Value| {
        let mut cols = at.clone();
        if let (Some(cols), Value::Object(more)) = (cols.as_object_mut(), more) {
            cols.extend(more);
        }
        cols
    };
    if spending {
        let refund = flag(a, "refund");
        let old = id(a, "id").map(|x| spend(c, x)).transpose()?.flatten();
        if let Some(old) = &old {
            pen.delete("spends", old.id)?;
        }
        let kept = to.is_some() && old.and_then(|x| x.order) == to.as_ref().map(|o| o.id);
        out["before"] = json!(left()?);
        if let Some(o) = to.as_ref().map(|o| order(c, o.id)).transpose()?.flatten() {
            out["order_left"] = json!((o.amount - o.paid).max(0));
            if !refund {
                out["over_order"] = json!((o.paid + amount - o.amount).max(0));
            }
            if !refund && !kept && amount > 0 {
                pen.update("orders", o.id, json!({ "status": "open" }), false)?;
            }
        }
        if amount > 0 {
            pen.insert("spends", with(json!({ "refund": refund, "order_id": to.as_ref().map(|o| o.id), "no": -1 })))?;
        }
    } else {
        let old = id(a, "id").map(|x| order(c, x)).transpose()?.flatten();
        if let Some(o) = &old {
            pen.update("orders", o.id, json!({ "status": "canceled" }), false)?;
            out["order_left"] = json!((amount - o.paid).max(0));
            out["over_order"] = json!((o.paid - amount).max(0));
        }
        out["before"] = json!(left()?);
        match old {
            Some(o) => {
                if (o.key, o.year) != (key, year) {
                    out["moves_pays"] = json!(o.pays);
                    for x in spends(c, "s.order_id = ?1", [o.id])? {
                        pen.update("spends", x.id, json!({ "project": key.project, "year": year, "account": key.account, "fund": key.fund, "no": -x.id }), false)?;
                    }
                }
                pen.update("orders", o.id, with(json!({ "status": o.status, "amount": amount.max(1) })), false)?;
            }
            None if amount > 0 => {
                pen.insert("orders", at.clone())?;
            }
            None => {}
        }
    }
    out["after"] = json!(left()?);
    Ok(out)
}
