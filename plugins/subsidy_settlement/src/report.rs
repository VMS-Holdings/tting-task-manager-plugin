//! The five settlement tables and the budget in use. Expenses cancelled in full are in none of them.
use crate::calc::{self, FUNDS, Funds, sum};
use crate::checks::{self, Book};
use crate::expense::Expense;
use crate::rpc::{Out, bad};
use crate::text::Say;
use crate::review;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::HashMap;

pub const KINDS: [&str; 5] = ["summary", "daily", "index", "funds", "back"];
/// From this much national money on, the settlement may have to be audited from outside.
const AUDIT: i64 = 100_000_000;

pub fn chosen(book: &Book, only_submitted: bool) -> Vec<&Expense> {
    book.expenses.iter().filter(|e| !e.cancelled() && (!only_submitted || e.state == "submitted")).collect()
}

pub fn make(c: &Connection, book: &Book, kind: &str, only_submitted: bool, say: Say) -> Out<Value> {
    let of = chosen(book, only_submitted);
    match kind {
        "summary" => Ok(summary(book, &of)),
        "daily" => Ok(daily(book, &of)),
        "index" => Ok(index(book, &of, say)),
        "funds" => Ok(funds(book, &of)),
        "back" => back(c, book, &of),
        _ => Err(bad("choice", "kind")),
    }
}

/// What each budget line paid; `None` holds the lines without an item.
fn by_line(of: &[&Expense]) -> HashMap<Option<i64>, i64> {
    let mut out = HashMap::new();
    for l in of.iter().flat_map(|e| &e.lines) {
        *out.entry(l.line_id).or_default() += l.exec();
    }
    out
}

fn summary(book: &Book, of: &[&Expense]) -> Value {
    let b = &book.budget;
    let paid = by_line(of);
    let row = |id: Option<i64>, category: &str, code: &str, item: &str, funds: &Funds, exec: i64| {
        let budget = sum(funds);
        let each: Vec<Value> = (0..FUNDS.len()).filter(|i| b.project.funds[*i] > 0 || funds[*i] != 0).map(|i| json!({ "fund": FUNDS[i], "budget": funds[i] })).collect();
        json!({ "line_id": id, "category": category, "code": code, "item": item, "funds": each, "budget": budget, "exec": exec, "left": budget - exec, "rate": calc::rate(exec, budget) })
    };
    let mut rows: Vec<Value> = b.lines.iter().map(|l| row(Some(l.id), &l.category, &l.code, &l.item, &b.now(l.id), paid.get(&Some(l.id)).copied().unwrap_or(0))).collect();
    if let Some(exec) = paid.get(&None) {
        rows.push(row(None, "", "", "", &Funds::default(), *exec));
    }
    let budget: i64 = b.lines.iter().map(|l| sum(&b.now(l.id))).sum();
    let exec: i64 = paid.values().sum();
    json!({ "rows": rows, "total": { "budget": budget, "exec": exec, "left": budget - exec, "rate": calc::rate(exec, budget) } })
}

fn daily(book: &Book, of: &[&Expense]) -> Value {
    let b = &book.budget;
    let mut by: HashMap<Option<i64>, Vec<&Expense>> = HashMap::new();
    for e in of {
        for l in &e.lines {
            let all = by.entry(l.line_id).or_default();
            if all.last().is_none_or(|x| x.id != e.id) {
                all.push(e);
            }
        }
    }
    let mut keys: Vec<Option<i64>> = by.keys().copied().collect();
    keys.sort_by_key(|id| b.place(*id));
    let groups: Vec<Value> = keys
        .into_iter()
        .map(|id| {
            let mut all = by.remove(&id).unwrap_or_default();
            all.sort_by(|x, y| x.order().cmp(&y.order()));
            let mut subtotal = 0;
            let rows: Vec<Value> = all
                .iter()
                .map(|e| {
                    let mine = || e.lines.iter().filter(|l| l.line_id == id);
                    let exec: i64 = mine().map(|l| l.exec()).sum();
                    subtotal += exec;
                    json!({ "expense_id": e.id, "date": e.evidence.date, "vendor": e.vendor, "exec": exec, "refund": mine().map(|l| sum(&l.back)).sum::<i64>(), "purpose": e.purpose })
                })
                .collect();
            let line = id.and_then(|id| b.line(id));
            json!({ "category": line.map_or("", |l| &l.category), "item": line.map_or("", |l| &l.item), "rows": rows, "subtotal": subtotal })
        })
        .collect();
    json!({ "groups": groups, "total": of.iter().map(|e| e.exec()).sum::<i64>() })
}

/// The expenses in the order their evidence is filed in, numbered from 001.
fn index(book: &Book, of: &[&Expense], say: Say) -> Value {
    let b = &book.budget;
    let first = |e: &Expense| e.lines.iter().map(|l| b.place(l.line_id)).min().unwrap_or(usize::MAX);
    let mut all = of.to_vec();
    all.sort_by(|x, y| (first(x), x.order()).cmp(&(first(y), y.order())));
    let rows: Vec<Value> = all
        .iter()
        .enumerate()
        .map(|(n, e)| {
            let line = b.lines.get(first(e));
            let items = e.items(b);
            let name = line.map_or(String::new(), |l| l.item.clone());
            let item = if items.len() > 1 { say.with("spend.more_lines", &[("name", name), ("n", (items.len() - 1).to_string())]) } else { name };
            json!({ "no": format!("{:03}", n + 1), "expense_id": e.id, "date": e.evidence.date, "category": line.map_or("", |l| &l.category), "item": item, "vendor": e.vendor, "purpose": e.purpose,
                "exec": e.exec(), "kind": e.evidence.kind, "number": e.evidence.number, "files": e.files.iter().map(|f| json!({ "name": f.name, "label": f.label })).collect::<Vec<_>>(), "missing": checks::missing_docs(book, e) })
        })
        .collect();
    json!({ "rows": rows })
}

fn funds(book: &Book, of: &[&Expense]) -> Value {
    let plan = &book.budget.project.funds;
    let exec = checks::paid(of);
    let total = sum(plan);
    let fixed = calc::corrected(plan, &exec);
    let rows: Vec<Value> = (0..FUNDS.len())
        .filter(|i| plan[*i] > 0 || exec[*i] != 0)
        .map(|i| {
            // The own share is not divided again: it stays as it was paid.
            let own = i >= 4;
            let to = if own { Some(exec[i]) } else { fixed.map(|f| f[i]) };
            json!({ "fund": FUNDS[i], "plan": plan[i], "plan_rate": calc::rate(plan[i], total), "exec": exec[i], "left": plan[i] - exec[i],
                "delta": to.filter(|_| !own).map(|n| n - exec[i]), "fixed": to, "fixed_left": to.map(|n| plan[i] - n) })
        })
        .collect();
    json!({ "rows": rows, "total": { "plan": total, "exec": sum(&exec), "left": total - sum(&exec) } })
}

fn back(c: &Connection, book: &Book, of: &[&Expense]) -> Out<Value> {
    let p = &book.budget.project;
    let exec: i64 = of.iter().map(|e| e.exec()).sum();
    let out = calc::back(&calc::grouped(&p.funds), exec, &p.settle);
    let not_allowed = review::disallowed(c, p.id)?;
    Ok(json!({ "settle": p.settle_json(), "planned": sum(&p.funds), "exec": exec, "left": out.left, "target": out.target,
        "parts": out.parts.map(|[grant, local, own]| json!({ "grant": grant, "local": local, "own": own })), "negative": out.target < 0,
        "disallowed": of.iter().filter_map(|e| not_allowed.get(&e.id)).sum::<i64>(), "audit": p.funds[0] >= AUDIT }))
}

/// The budget as it is used, of all funds or of one.
pub fn usage(book: &Book, fund: &str, used: &std::collections::HashSet<i64>) -> Out<Value> {
    let b = &book.budget;
    let one = FUNDS.iter().position(|k| *k == fund);
    if one.is_none() && !fund.is_empty() {
        return Err(bad("choice", "fund"));
    }
    let of = |f: &Funds| one.map_or_else(|| sum(f), |i| f[i]);
    let mut paid: HashMap<i64, [i64; 2]> = HashMap::new();
    for e in &book.expenses {
        for l in &e.lines {
            if let Some(id) = l.line_id {
                paid.entry(id).or_default()[usize::from(e.state == "submitted")] += of(&l.left());
            }
        }
    }
    let row = |budget: i64, before: i64, submitted: i64| {
        let exec = before + submitted;
        json!({ "budget": budget, "before": before, "submitted": submitted, "left": budget - exec, "rate": calc::rate(exec, budget) })
    };
    let mut all = [0; 3];
    let mut planned = Funds::default();
    let lines: Vec<Value> = b
        .lines
        .iter()
        .map(|l| {
            let now = b.now(l.id);
            planned = calc::plus(&planned, &now);
            let [before, submitted] = paid.get(&l.id).copied().unwrap_or_default();
            let mut v = b.line_json(l, used);
            for (k, n) in row(of(&now), before, submitted).as_object().into_iter().flatten() {
                v[k] = n.clone();
            }
            all = [all[0] + of(&now), all[1] + before, all[2] + submitted];
            v
        })
        .collect();
    let gap = calc::minus(&b.project.funds, &planned);
    Ok(json!({ "lines": lines, "total": row(all[0], all[1], all[2]), "gap": sum(&gap), "by_fund_gap": b.project.funds_json(&gap) }))
}
