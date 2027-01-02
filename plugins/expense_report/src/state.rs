//! What the screens draw, as JSON.
use crate::app::Act;
use crate::db;
use crate::limits::{self, Calc};
use crate::model::{Category, Data, Expense, Line, Report};
use crate::review::{self, Saved};
use crate::rpc::{Out, Rpc};
use crate::{money, setup};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::HashMap;

/// The data with everything counted from it.
pub struct View {
    pub d: Data,
    pub calcs: HashMap<i64, Calc>,
    pub reviews: HashMap<i64, Saved>,
}

impl View {
    pub fn load(a: &Act<'_>) -> Out<Self> {
        let d = a.data()?;
        Ok(View { calcs: limits::compute(&d), reviews: review::load(a.c)?, d })
    }

    pub fn calc(&self, id: i64) -> Calc {
        self.calcs.get(&id).cloned().unwrap_or_default()
    }

    pub fn expense(&self, e: &Expense) -> Value {
        let d = &self.d;
        let empty = Calc::default();
        let calc = self.calcs.get(&e.id).unwrap_or(&empty);
        let line = e.card_line.and_then(|id| d.line(id));
        let attendees: Vec<Value> =
            e.attendees.iter().enumerate().map(|(i, (p, share))| json!({ "person": p, "share": share, "counted": calc.counted.get(i).copied().unwrap_or(0) })).collect();
        json!({
            "id": e.id, "rev": e.rev, "sample": e.sample, "state": d.state(e), "report": e.report, "shop": e.shop, "amount": e.amount, "currency": e.currency,
            "rate": e.rate, "base": e.base, "vat": e.vat, "vat_manual": e.vat_manual, "biz_no": e.biz_no, "kind": e.kind, "address": e.address,
            "date": e.date, "time": e.time, "method": e.method, "last4": e.last4, "card_name": d.card(&e.last4).map_or("", |c| &c.name),
            "approval_no": e.approval_no, "person": e.person, "category": e.category, "category_name": d.category_name(e), "category_by": e.category_by,
            "memo": e.memo, "attendees": attendees, "share_mode": e.share_mode, "refund": e.refund, "refund_amount": calc.refund, "refund_max": calc.refund_max,
            "refund_manual": e.refund_manual, "limit": calc.limit.as_ref().map(|(kind, amount)| json!({ "kind": kind, "amount": amount })),
            "source": e.source, "card_line": e.card_line, "locked": e.card_line.is_some(), "receipts": e.receipts, "fine_print": e.fine_print,
            "notes": notes(d, e, line), "doubts": e.doubts, "violations": calc.violations.iter().map(|v| v.json()).collect::<Vec<_>>(),
            "odd": calc.odd.iter().map(|o| o.json()).collect::<Vec<_>>(),
            "returned": e.returned_on.as_ref().map(|date| json!({ "date": date, "reason": e.return_reason })),
            "exported_on": e.exported_on, "split_of": e.split_of, "trashed_at": e.trashed_at, "created_at": e.created_at, "updated_at": e.updated_at,
            "review": review::mark(d, e, calc, self.reviews.get(&e.id)),
        })
    }

    pub fn report(&self, r: &Report, files: &[(i64, Value)], comments: &HashMap<i64, i64>) -> Value {
        self.report_of(r, &self.d.of_report(r.id), files, comments)
    }

    fn report_of(&self, r: &Report, inside: &[&Expense], files: &[(i64, Value)], comments: &HashMap<i64, i64>) -> Value {
        let s = limits::sums(inside, &self.calcs);
        let count = |f: &dyn Fn(&Calc) -> bool| inside.iter().filter(|e| self.calcs.get(&e.id).is_some_and(f)).count();
        json!({
            "id": r.id, "rev": r.rev, "sample": r.sample, "title": r.title, "title_auto": r.title_auto, "state": r.state, "submitter": r.submitter,
            "approver": r.approver, "submitted_on": r.submitted_on, "resubmitted_on": r.resubmitted_on, "returned_on": r.returned_on,
            "return_reason": r.return_reason, "approved_on": r.approved_on, "exported_on": r.exported_on,
            "expenses": inside.iter().map(|e| e.id).collect::<Vec<_>>(), "total": s.total, "refund": s.refund, "over": s.over,
            "violations": count(&|c| !c.violations.is_empty()), "odd": count(&|c| !c.odd.is_empty()),
            "from": inside.iter().map(|e| &e.date).min(), "to": inside.iter().map(|e| &e.date).max(),
            "files": files.iter().filter(|(id, _)| *id == r.id).map(|(_, f)| f).collect::<Vec<_>>(), "comments": comments.get(&r.id).copied().unwrap_or(0),
        })
    }

    /// Of one person, category and the day or month of `on`. `only` leaves everything but one expense out.
    pub fn usage(&self, person: i64, category: i64, on: &str, only: Option<i64>) -> Value {
        let d = &self.d;
        let c = d.category(category);
        let kind = c.map_or("none", |c| c.limit_kind.as_str());
        let limit = c.and_then(|c| c.limit).filter(|_| kind != "none");
        let month = on.get(..7).unwrap_or_default();
        let (from, to) = if kind == "day" { (on.to_string(), on.to_string()) } else { (format!("{month}-01"), last_day(month)) };
        let mut sums = [0i64; 3];
        let mut past = 0;
        let mut rows = vec![];
        for e in d.expenses.iter().filter(|e| e.trashed_at.is_none() && e.date >= from && e.date <= to && only.is_none_or(|id| id == e.id)) {
            if d.limit_of(e).map(|l| l.category).or(e.category) != Some(category) {
                continue;
            }
            let Some(i) = e.attendees.iter().position(|a| a.0 == person) else { continue };
            let calc = self.calc(e.id);
            let part = |v: &[i64]| v.get(i).copied().unwrap_or(0);
            let (share, over) = (part(&calc.shares), part(&calc.over));
            let state = d.state(e);
            sums[match state {
                "approved" => 0,
                "review" => 1,
                _ => 2,
            }] += share;
            past += over;
            let r = e.report.and_then(|r| d.report(r));
            rows.push(json!({ "expense": e.id, "date": e.date, "shop": e.shop, "base": e.base, "share": share, "counted": part(&calc.counted), "person": e.person,
                "report": e.report, "state": state, "submitted_on": r.and_then(|r| r.resubmitted_on.as_ref().or(r.submitted_on.as_ref())), "over": over }));
        }
        let used: i64 = sums.iter().sum();
        let each = kind == "each" && only.is_none();
        json!({ "person": person, "category": category, "kind": kind, "limit": limit, "from": from, "to": to, "approved": sums[0], "review": sums[1], "open": sums[2],
            "used": used, "left": limit.map(|l| if each { l } else { (l - used).max(0) }), "over": limit.map_or(0, |l| if each { past } else { (used - l).max(0) }), "rows": rows })
    }
}

fn last_day(month: &str) -> String {
    (28..=31).rev().map(|d| format!("{month}-{d}")).find(|d| crate::dates::parse(d).is_some()).unwrap_or_default()
}

fn notes(d: &Data, e: &Expense, line: Option<&Line>) -> Vec<String> {
    let has = |name: &str| e.notes.iter().any(|n| n == name);
    let c = e.category.and_then(|id| d.category(id));
    let all = [
        ("manual", e.source == "manual"),
        ("edited", has("edited")),
        ("split", has("split")),
        ("partial_cancel", has("partial_cancel") || !has("card_canceled") && line.is_some_and(|l| l.total > 0 && d.lines.iter().any(|c| c.cancels == Some(l.id)))),
        ("ai_read", has("ai_read")),
        ("no_time", e.time.is_empty() && c.is_some_and(|c| !c.from.is_empty())),
        ("card_canceled", has("card_canceled")),
    ];
    all.iter().filter(|(_, on)| *on).map(|(n, _)| n.to_string()).collect()
}

/// What is left of a payment after its cancellations: total and tax.
pub fn left(l: &Line, cancels: &[&Line]) -> (i64, i64) {
    let total = (l.total + cancels.iter().map(|c| c.total).sum::<i64>()).max(0);
    let vat = if total == 0 { 0 } else { (l.vat + cancels.iter().map(|c| c.vat).sum::<i64>()).clamp(0, total) };
    (total, vat)
}

pub fn lines(d: &Data) -> Vec<Value> {
    let mut expense_of: HashMap<i64, (bool, i64)> = HashMap::new();
    for e in &d.expenses {
        if let Some(line) = e.card_line {
            let found = (e.trashed_at.is_some(), e.id);
            expense_of.entry(line).and_modify(|f| *f = found.min(*f)).or_insert(found);
        }
    }
    let mut cancels: HashMap<i64, Vec<&Line>> = HashMap::new();
    for l in &d.lines {
        if let Some(of) = l.cancels {
            cancels.entry(of).or_default().insert(0, l);
        }
    }
    let line = |l: &Line| {
        let undone = cancels.get(&l.id).cloned().unwrap_or_default();
        let (total, vat) = if l.total < 0 { (l.total, l.vat) } else { left(l, &undone) };
        let expense = expense_of.get(&l.id).map(|f| f.1);
        let state = match () {
            _ if l.total < 0 => "orphan",
            _ if total == 0 => "canceled",
            _ if expense.is_some() => "converted",
            _ => "open",
        };
        let card = d.card(&l.last4);
        json!({ "id": l.id, "rev": l.rev, "sample": l.sample, "state": state, "date": l.date, "time": l.time, "issuer": l.issuer, "last4": l.last4,
            "approval_no": l.approval_no, "shop": l.shop, "biz_no": l.biz_no, "kind": l.kind, "address": l.address, "supply": l.supply, "vat": l.vat,
            "service": l.service, "total": l.total, "currency": l.currency, "left_total": total, "left_vat": vat, "partial": !undone.is_empty() && total > 0,
            "deductible": l.deductible, "remark": l.remark, "card_kind": card.map_or("personal_corp", |c| &c.kind), "person": card.and_then(|c| c.person),
            "receipt": l.receipt, "expense": expense,
            "cancels": undone.iter().map(|c| json!({ "id": c.id, "date": c.date, "time": c.time, "total": c.total, "vat": c.vat })).collect::<Vec<_>>() })
    };
    d.lines.iter().filter(|l| l.cancels.is_none()).map(line).collect()
}

pub fn category(d: &Data, c: &Category, uses: i64) -> Value {
    json!({ "id": c.id, "rev": c.rev, "parent": c.parent, "name": c.name, "full": d.full_name(c.id), "code": c.code, "code_used": d.code(c.id), "on": d.is_on(c),
        "limit_kind": c.limit_kind, "limit": c.limit, "from": c.from, "to": c.to, "no_deduct": c.no_deduct, "need_others": c.need_others, "need_memo": c.need_memo,
        "memo_hint": c.memo_hint, "receipt": c.receipt, "uses": uses, "children": d.categories.iter().filter(|x| x.parent == Some(c.id)).count() })
}

pub fn policy(d: &Data) -> Value {
    let mut p = d.policy.clone();
    p["rev"] = json!(d.policy_rev);
    p
}

pub fn settings(d: &Data) -> Value {
    json!({ "rev": d.rev, "base_currency": d.base, "digits": money::digits(&d.base).unwrap_or(2), "base_locked": !d.expenses.is_empty(), "vat_rate": d.vat_rate,
        "title_form": d.title_form, "country": d.country, "accounts": d.accounts,
        "currencies": money::CURRENCIES.iter().map(|(code, digits)| json!({ "code": code, "digits": digits })).collect::<Vec<_>>() })
}

/// The last five different values a person chose by hand.
fn recent(d: &Data) -> Value {
    let mut by_age: Vec<&Expense> = d.expenses.iter().filter(|e| e.trashed_at.is_none()).collect();
    by_age.sort_by_key(|e| std::cmp::Reverse((e.updated_at, e.id)));
    let mut categories: Vec<i64> = vec![];
    let mut memos: Vec<&str> = vec![];
    let mut people: Vec<i64> = vec![];
    for e in by_age {
        if let Some(c) = e.category.filter(|c| e.category_by.is_empty() && categories.len() < 5 && !categories.contains(c) && d.category(*c).is_some_and(|c| d.is_on(c))) {
            categories.push(c);
        }
        if !e.memo.is_empty() && e.memo_by.is_empty() && memos.len() < 5 && !memos.contains(&e.memo.as_str()) {
            memos.push(&e.memo);
        }
        for (p, _) in &e.attendees {
            if *p != e.person && people.len() < 5 && !people.contains(p) && d.person(*p).is_some_and(|p| !p.hidden && !p.me) {
                people.push(*p);
            }
        }
    }
    json!({ "categories": categories, "memos": memos, "people": people })
}

pub fn report_files(c: &Connection) -> Out<Vec<(i64, Value)>> {
    Ok(db::all(c, "SELECT r.report, f.id, f.name, f.size, f.type FROM report_files r JOIN files f ON f.id = r.file ORDER BY r.report, r.sort", [], |r| {
        Ok((r.get(0)?, json!({ "id": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?, "size": r.get::<_, i64>(3)?, "type": r.get::<_, String>(4)? })))
    })?)
}

pub fn comment_counts(c: &Connection) -> Out<HashMap<i64, i64>> {
    Ok(db::all(c, "SELECT report, COUNT(*) FROM comments GROUP BY report", [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect())
}

pub fn reports(a: &Act<'_>, v: &View) -> Out<Vec<Value>> {
    let (files, comments) = (report_files(a.c)?, comment_counts(a.c)?);
    let mut inside: HashMap<i64, Vec<&Expense>> = HashMap::new();
    for e in v.d.expenses.iter().filter(|e| e.trashed_at.is_none()) {
        if let Some(r) = e.report {
            inside.entry(r).or_default().push(e);
        }
    }
    for all in inside.values_mut() {
        all.sort_by_key(|e| (e.report_sort, e.id));
    }
    Ok(v.d.reports.iter().map(|r| v.report_of(r, inside.get(&r.id).map_or(&[], |e| e.as_slice()), &files, &comments)).collect())
}

pub fn categories(d: &Data) -> Vec<Value> {
    let mut uses: HashMap<i64, i64> = HashMap::new();
    for c in d.expenses.iter().filter(|e| e.trashed_at.is_none()).filter_map(|e| e.category) {
        *uses.entry(c).or_default() += 1;
    }
    d.categories.iter().map(|c| category(d, c, uses.get(&c.id).copied().unwrap_or(0))).collect()
}

pub fn people(d: &Data) -> Vec<Value> {
    let mut uses: HashMap<i64, i64> = HashMap::new();
    for e in &d.expenses {
        for p in e.attendees.iter().map(|a| a.0).chain((!e.attendees.iter().any(|a| a.0 == e.person)).then_some(e.person)) {
            *uses.entry(p).or_default() += 1;
        }
    }
    d.people
        .iter()
        .map(|p| json!({ "id": p.id, "rev": p.rev, "name": p.name, "team": p.team, "inside": p.inside, "me": p.me, "hidden": p.hidden, "uses": uses.get(&p.id).copied().unwrap_or(0) }))
        .collect()
}

pub fn state(a: &Act<'_>) -> Rpc {
    let v = View::load(a)?;
    let d = &v.d;
    let jobs = crate::receipts::jobs(a.c)?;
    let sample = d.expenses.iter().any(|e| e.sample) || d.lines.iter().any(|l| l.sample) || d.reports.iter().any(|r| r.sample);
    Ok(json!({
        "rev": d.rev, "today": d.today, "first": d.expenses.is_empty() && d.lines.is_empty() && d.reports.is_empty() && jobs.is_empty(), "sample": sample, "ai_notice": d.ai_notice,
        "settings": settings(d), "expenses": d.expenses.iter().map(|e| v.expense(e)).collect::<Vec<_>>(), "lines": lines(d), "reports": reports(a, &v)?,
        "categories": categories(d), "people": people(d),
        "cards": d.cards.iter().map(|c| json!({ "last4": c.last4, "name": c.name, "kind": c.kind, "person": c.person })).collect::<Vec<_>>(),
        "rules": d.rules.iter().map(|r| json!({ "id": r.id, "shop": r.shop, "category": r.category, "memo": r.memo })).collect::<Vec<_>>(),
        "fields": setup::fields(a.c)?, "forms": setup::forms(a.c)?, "jobs": jobs, "policy": policy(d), "recent": recent(d),
    }))
}


/// What is waiting to be done, as the widgets and the assistant's first look have it. Every number is one the screens show too.
pub fn overview(a: &Act<'_>) -> Rpc {
    let v = View::load(a)?;
    let d = &v.d;
    let sum = |state: &str| {
        let all: Vec<&Expense> = d.expenses.iter().filter(|e| d.state(e) == state).collect();
        json!({ "count": all.len(), "sum": all.iter().map(|e| e.base).sum::<i64>() })
    };
    let reports = reports(a, &v)?;
    let few = |r: &&Value| json!({ "id": r["id"], "title": r["title"], "submitter": r["submitter"], "total": r["total"], "count": r["expenses"].as_array().map_or(0, Vec::len), "violations": r["violations"], "submitted_on": r["resubmitted_on"].as_str().or(r["submitted_on"].as_str()) });
    let mut review: Vec<Value> = reports.iter().filter(|r| r["state"] == "review").map(|r| few(&r)).collect();
    review.sort_by_key(|r| (r["submitted_on"].as_str().unwrap_or_default().to_string(), r["id"].as_i64()));
    let returned: Vec<Value> = reports.iter().filter(|r| r["state"] == "draft" && !r["returned_on"].is_null()).map(|r| few(&r)).collect();
    let limits: Vec<Value> = d
        .categories
        .iter()
        .filter(|c| d.is_on(c) && matches!(c.limit_kind.as_str(), "day" | "month"))
        .map(|c| {
            let u = v.usage(d.me(), c.id, &d.today, None);
            json!({ "category": c.id, "name": c.name, "full": d.full_name(c.id), "kind": u["kind"], "limit": u["limit"], "used": u["used"], "left": u["left"], "over": u["over"] })
        })
        .collect();
    let jobs = crate::receipts::jobs(a.c)?;
    let waiting = jobs.iter().filter(|j| j["state"] == "ask" || j["state"] == "failed").count();
    let sample = d.expenses.iter().any(|e| e.sample) || d.lines.iter().any(|l| l.sample) || d.reports.iter().any(|r| r.sample);
    Ok(json!({ "rev": d.rev, "today": d.today, "sample": sample, "settings": settings(d), "empty": d.expenses.is_empty() && d.lines.is_empty() && d.reports.is_empty() && jobs.is_empty(),
        "expenses": { "loose": sum("loose"), "draft": sum("draft"), "review": sum("review"), "approved": sum("approved") }, "open_lines": lines(d).iter().filter(|l| l["state"] == "open").count(),
        "receipts_to_answer": waiting, "in_review": review, "returned": returned, "limits": limits }))
}
