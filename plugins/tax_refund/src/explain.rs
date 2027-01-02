//! The result and every step to it, for the screen and the tools.
use crate::calc::{self, Calc, Names, Path, calc};
use crate::claims;
use crate::model::*;
use crate::y2026 as y;
use serde_json::{Value, json};

fn sub(key: &str, amount: i64) -> Option<Value> {
    (amount != 0).then(|| json!({ "key": key, "amount": amount }))
}
fn step(key: &str, amount: i64, minus: bool, subs: Vec<Option<Value>>) -> Value {
    json!({ "key": key, "amount": amount, "minus": minus, "sub": subs.into_iter().flatten().collect::<Vec<_>>() })
}

fn steps(d: &Data, c: &Calc) -> Vec<Value> {
    let side = c.side_gross > 0;
    let named = |key: &str, name: &str, amount: i64| Some(json!({ "key": key, "name": name, "vars": { "name": name }, "amount": amount }));
    let mut earned: Vec<Option<Value>> = d.jobs.iter().map(|j| named("pay", &j.body.name, calc::job_gross(&j.body))).collect();
    earned.push(sub("side", c.side_gross));
    let mut out = vec![step("earned", c.g + c.side_gross, false, earned)];
    if c.g > 0 || !d.jobs.is_empty() {
        out.push(step("job_deduction", c.job_deduction, true, vec![Some(json!({ "key": "job_income", "amount": c.ei }))]));
    }
    if side {
        out.push(step("side_expense", c.side_expense.min(c.side_gross), true, vec![Some(json!({ "key": "side_income", "amount": c.fi })), if d.jobs.is_empty() { None } else { sub("all_income", c.income) }]));
    }
    out.push(step("income_deduct", c.persons() + c.pension + c.worker(), true, vec![
        Some(json!({ "key": "basic", "vars": { "n": c.basic_n }, "amount": c.basic_n * y::BASIC })),
        sub("senior", c.senior), sub("disabled", c.disabled), sub("single_parent", c.single_parent), sub("woman", c.woman), sub("pension", c.pension), sub("health", c.health),
        sub("housing_sub", c.housing_sub), sub("jeonse_loan", c.jeonse_loan), sub("mortgage", c.mortgage), sub("card", c.card), sub("income_cap", -c.worker_over),
    ]));
    out.push(step("base", c.base, false, vec![]));
    out.push(step("gross_tax", c.gross_tax, false, vec![]));
    let parts = [c.sme, c.job_credit, c.child, c.birth, c.marriage, c.pension_saving, c.hometown, c.insurance, c.medical, c.tuition, c.rent, c.donation, c.standard];
    let taken = c.gross_tax - c.decided;
    let keys = ["sme", "job_credit", "child", "birth", "marriage", "pension_saving", "hometown", "insurance", "medical", "tuition", "rent", "donation", "standard"];
    let mut credits: Vec<Option<Value>> = keys.iter().zip(parts).map(|(k, n)| sub(k, n)).collect();
    credits.push(sub("tax_cap", taken - parts.iter().sum::<i64>()));
    out.push(step("credit", taken, true, credits));
    out.push(step("tax", c.tax(), false, vec![Some(json!({ "key": "decided", "amount": c.decided })), Some(json!({ "key": "local", "amount": c.local }))]));
    if let Some(paid) = c.paid {
        let mut held: Vec<Option<Value>> = d.jobs.iter().map(|j| named("held", &j.body.name, calc::job_held(&j.body).unwrap_or(0))).collect();
        held.push(sub("side_held", calc::side_held(c.side_gross)));
        out.push(step("paid", paid, false, held));
        out.push(step("result", paid - c.tax(), false, vec![]));
    }
    out
}

/// What was guessed because it was left empty.
fn guessed(d: &Data, c: &Calc) -> Vec<Note> {
    let mut out = vec![];
    for j in &d.jobs {
        let g = calc::job_guess(&j.body);
        for (key, field) in [("est.pension", "pension"), ("est.health", "health"), ("est.employment", "employment"), ("est.local", "local_tax")] {
            if let Some(n) = g[field].as_i64() {
                out.push(note(key, json!({ "name": j.body.name, "amount": won(n) })));
            }
        }
    }
    if c.side_gross > 0 && d.me.side_expense.is_none() && !c.side_lacks {
        out.push(note("est.side_rate", json!({ "amount": won(c.side_expense) })));
    }
    out
}

/// What is written but not in the sum, with the first reason. A kind that is out as a whole is told once.
fn left(d: &Data, c: &Calc, names: &Names) -> Vec<Value> {
    let mut out: Vec<Value> = vec![];
    for p in &d.family {
        if let (false, Some(n)) = claims::basic(d, p.id, names) {
            out.push(json!({ "name": names.get(&p.id), "note": n }));
        }
    }
    for s in &d.spends {
        let (counted, notes) = claims::spend_seen(d, c, &s.body, names);
        if let (0, Some(n)) = (counted, notes.first()) {
            let whole = n.key.ends_with("_floor") || n.key == "why.standard";
            let name = if whole { json!({ "t": format!("area.{}", s.body.category.area()) }) } else if s.body.title.is_empty() { json!({ "t": format!("cat.{}", s.body.category.key()) }) } else { json!(s.body.title) };
            let row = json!({ "name": name, "note": n });
            if !whole || !out.contains(&row) {
                out.push(row);
            }
        }
    }
    out
}

pub fn result(d: &Data, names: &Names) -> Value {
    if !calc::has_income(d) {
        return Value::Null;
    }
    let c = calc(d);
    let short = calc::short(d);
    let back = |c: &Calc| c.paid.map(|p| p - c.tax());
    let split = !d.jobs.is_empty() && !d.sides.is_empty();
    let feb = split.then(|| back(&calc(&claims::with(d, |x| x.sides.clear())))).flatten();
    json!({
        "kind": short["kind"], "amount": short["amount"], "paid": c.known, "tax": c.tax(),
        "income_deduct": c.persons() + c.pension + c.worker(), "credit": c.gross_tax - c.decided,
        "path": if c.path == Path::Standard { "standard" } else { "itemized" }, "standard": c.standard,
        "need_held": d.jobs.iter().filter(|j| j.body.income_tax.is_none()).map(|j| j.body.name.clone()).collect::<Vec<_>>(),
        "feb": feb, "may": feb.zip(back(&c)).map(|(f, all)| all - f), "may_only": d.jobs.is_empty(), "many_jobs": d.jobs.len() > 1, "side_expense_missing": c.side_lacks,
        "guessed": guessed(d, &c), "left": left(d, &c, names), "steps": steps(d, &c),
    })
}
