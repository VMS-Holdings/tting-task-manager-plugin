//! The entries for the books: what each approved expense costs and what is owed for it.
use crate::app::Act;
use crate::model::{Data, Expense};
use crate::rpc::Rpc;
use crate::state::View;
use serde_json::{Value, json};

pub struct Entry<'a> {
    pub e: &'a Expense,
    pub pay: i64,
    pub vat: i64,
    /// `(code, name, amount, is tax)`
    pub debit: Vec<(String, String, i64, bool)>,
    pub credit: Option<(String, String, i64)>,
    pub missing: Vec<&'static str>,
}

fn account(d: &Data, key: &str) -> (String, String) {
    let text = |k: &str| d.accounts[key][k].as_str().unwrap_or_default().to_string();
    (text("code"), text("name"))
}

/// An entry that was exported stays as it went out; until then it follows the accounts and codes of today.
pub fn entry<'a>(d: &Data, e: &'a Expense) -> Entry<'a> {
    let n = |k: &str| e.frozen[k].as_i64().unwrap_or(0);
    let (pay, vat) = (n("pay"), n("vat"));
    let mut out = Entry { e, pay, vat, debit: vec![], credit: None, missing: vec![] };
    if pay <= 0 {
        return out;
    }
    let sent = &e.frozen["sent"];
    if sent.is_object() {
        let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
        out.debit = sent["debit"].as_array().into_iter().flatten().map(|r| (text(&r[0]), text(&r[1]), r[2].as_i64().unwrap_or(0), r[3] == true)).collect();
        out.credit = Some((text(&sent["credit"][0]), text(&sent["credit"][1]), pay));
    } else {
        let code = match e.category {
            Some(id) => d.code(id),
            None => e.held["code"].as_str().unwrap_or_default().into(),
        };
        if pay > vat {
            out.debit.push((code, d.category_name(e), pay - vat, false));
        }
        if vat > 0 {
            let (code, name) = account(d, "vat");
            out.debit.push((code, name, vat, true));
        }
        let (code, name) = account(d, &e.method);
        out.credit = Some((code, name, pay));
    }
    if d.category_name(e).is_empty() {
        out.missing.push("category");
    }
    let no_code = out.debit.iter().any(|r| r.0.is_empty() && (r.3 || !out.missing.contains(&"category"))) || out.credit.as_ref().is_some_and(|c| c.0.is_empty());
    if no_code {
        out.missing.push("code");
    }
    out
}

/// What is kept with an expense once its entry was exported.
pub fn sent(entry: &Entry<'_>) -> Value {
    json!({ "debit": entry.debit, "credit": entry.credit.as_ref().map(|c| json!([c.0, c.1])) })
}

pub fn json(d: &Data, entry: &Entry<'_>) -> Value {
    let (e, r) = (entry.e, entry.e.report.and_then(|r| d.report(r)));
    let debit: Vec<Value> = entry.debit.iter().map(|(code, name, amount, tax)| json!({ "code": code, "name": name, "amount": amount, "what": if *tax { "vat" } else { "cost" } })).collect();
    let credit: Vec<Value> = entry.credit.iter().map(|(code, name, amount)| json!({ "code": code, "name": name, "amount": amount })).collect();
    json!({ "expense": e.id, "report": e.report, "title": r.map(|r| &r.title), "date": e.date, "shop": e.shop, "memo": e.memo, "approved_on": r.and_then(|r| r.approved_on.as_ref()),
        "amount": e.base, "exported_on": e.exported_on, "none": entry.pay <= 0, "debit": debit, "credit": credit, "missing": entry.missing })
}

/// Approved expenses by day, the oldest first.
pub fn approved(d: &Data) -> Vec<&Expense> {
    let mut all: Vec<&Expense> = d.expenses.iter().filter(|e| d.state(e) == "approved").collect();
    all.sort_by_key(|e| (&e.date, e.id));
    all
}

pub fn list(a: &Act<'_>, args: &Value) -> Rpc {
    let v = View::load(a)?;
    let d = &v.d;
    let edge = |k: &str| args[k].as_str().filter(|t| !t.is_empty()).map(String::from);
    let (from, to, report) = (edge("from"), edge("to"), args["report"].as_i64());
    let exported = args["exported"].as_str().unwrap_or("all");
    let (mut debit, mut credit, mut rows) = (0, 0, vec![]);
    for e in approved(d) {
        let on = e.report.and_then(|r| d.report(r)?.approved_on.as_ref());
        let inside = from.as_ref().is_none_or(|f| on >= Some(f)) && to.as_ref().is_none_or(|t| on <= Some(t));
        let as_asked = match exported {
            "no" => e.exported_on.is_none(),
            "yes" => e.exported_on.is_some(),
            _ => true,
        };
        if !inside || !as_asked || report.is_some_and(|r| e.report != Some(r)) {
            continue;
        }
        let one = entry(d, e);
        debit += one.debit.iter().map(|r| r.2).sum::<i64>();
        credit += one.credit.as_ref().map_or(0, |c| c.2);
        rows.push(json(d, &one));
    }
    Ok(json!({ "n": rows.len(), "rows": rows, "debit": debit, "credit": credit }))
}
