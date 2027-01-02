//! What the screen shows, made anew from the storage each time.
use crate::app::App;
use crate::book::{self, Book};
use crate::calc::{Cell, Line, Sheet};
use crate::item::{Item, Kind};
use crate::ledger::{self, Ledger};
use crate::rpc::{Out, Rpc, s, user};
use crate::say::{Say, wire};
use crate::{calc, day, db, diff, draft, issue, item, review, sample};
use rusqlite::Connection;
use serde_json::{Map, Value, json};

fn value_of(i: &Item, n: i64) -> Value {
    if matches!(i.kind, Kind::Hours | Kind::Days) { wire(n) } else { json!(n) }
}

fn cell_json(i: &Item, c: &Cell) -> Value {
    let mut v = json!({ "amount": c.amount });
    if let Some(n) = c.value {
        v["value"] = value_of(i, n);
    }
    if c.set.is_some() {
        v["set"] = json!(true);
    }
    if c.part {
        v["part"] = json!(true);
    }
    v
}

fn line_json(sheet: &Sheet, l: &Line, was: Option<Option<&Line>>) -> Value {
    let cells: Map<String, Value> = l
        .cells
        .iter()
        .filter(|c| c.amount != 0 || c.value.is_some() || c.set.is_some())
        .filter_map(|c| Some((c.item.to_string(), cell_json(sheet.item(c.item)?, c))))
        .collect();
    json!({
        "staff": l.staff.id, "name": l.staff.name, "number": l.staff.number, "dept": l.staff.dept, "title": l.staff.title, "no_terms": l.terms.is_none(), "cells": cells,
        "pay": l.pay, "deduct": l.deduct, "net": l.net, "taxable": l.taxable, "free": l.free, "hourly": l.hourly, "days": l.part.then_some([l.days.0, l.days.1]), "late": l.late && l.part,
        "diff": was.flatten().map(|w| l.net - w.net), "new": was.is_some_and(|w| w.is_none()),
    })
}

fn ledger_json(c: &Connection, book: &Book, l: &Ledger, say: &Say) -> Rpc {
    let entries = ledger::entries(c, &l.month)?;
    let sheet = ledger::sheet(c, book, l)?;
    let prev = ledger::before(c, book, &l.month)?;
    let was = |id: i64| prev.as_ref().map(|p| p.line(id));
    let mut sums: Map<String, Value> = Map::new();
    for i in &sheet.items {
        let cells = || sheet.lines.iter().filter_map(|x| x.cell(i.id));
        let hours: i64 = if matches!(i.kind, Kind::Hours | Kind::Days) { cells().filter_map(|c| c.value).sum() } else { 0 };
        sums.insert(i.id.to_string(), json!({ "amount": cells().map(|c| c.amount).sum::<i64>(), "value": (hours > 0).then(|| wire(hours)) }));
    }
    let out: Vec<Value> = l.left_out.iter().filter_map(|id| book.person(*id)).filter(|p| day::employed(&l.month, &p.joined, p.left.as_deref()).0 > 0).map(|p| json!({ "staff": p.id, "name": p.name })).collect();
    let gone: Vec<Value> = prev.iter().flat_map(|p| &p.lines).filter(|w| sheet.line(w.staff.id).is_none()).map(|w| json!({ "staff": w.staff.id, "name": w.staff.name, "net": w.net })).collect();
    let issues = issue::list(book, l, &sheet, prev.as_ref());
    Ok(json!({
        "month": l.month, "pay_day": l.pay_day, "closed": l.closed(), "closed_at": l.closed_at, "memo": l.memo, "word": l.word, "sample": l.sample,
        "totals": sheet.totals(), "prev": prev.as_ref().map(|p| json!({ "month": p.month, "totals": p.totals() })),
        "items": sheet.items.iter().map(|i| i.json(say)).collect::<Vec<_>>(), "sums": sums,
        "lines": sheet.lines.iter().map(|x| line_json(&sheet, x, was(x.staff.id))).collect::<Vec<_>>(),
        "gone": gone, "out": out, "issues": issues.iter().map(|i| i.json(say)).collect::<Vec<_>>(),
        "draft": draft::view(book, l, &entries, &sheet, say), "applied": draft::applied(l), "review": review::view(l, &sheet, prev.as_ref(), say),
        "sample_text": (l.sample && !l.closed() && l.draft.is_null() && l.undo.is_null() && entries.records.is_empty()).then(|| sample::text(say, &l.month)),
    }))
}

pub fn state(app: &App, v: &Value) -> Rpc {
    let c = app.db()?;
    let (book, say) = (Book::load(&c)?, app.say());
    let month = ledger::pick(&c, &s(v, "month"))?;
    let months: Vec<Value> = db::all(&c, "SELECT month, pay_day, closed_at IS NOT NULL, sample FROM ledgers ORDER BY month DESC", [], |r| {
        Ok(json!({ "month": r.get::<_, String>(0)?, "pay_day": r.get::<_, String>(1)?, "closed": r.get::<_, bool>(2)?, "sample": r.get::<_, bool>(3)? }))
    })?;
    let ledger = month.as_deref().map(|m| ledger_json(&c, &book, &ledger::get(&c, m)?, &say)).transpose()?;
    let sampled = sample::here(&c)?;
    Ok(json!({
        "rev": db::rev(&c)?, "today": day::write(day::today()), "sample": sampled, "can_sample": book.staff.is_empty() && months.is_empty(), "staff": book.staff.len(), "next_month": ledger::next_month(&c)?,
        "months": months, "ledger": ledger, "settings": book.settings, "jobs": { "read": app.job("read", month.as_deref()), "review": app.job("review", month.as_deref()) },
    }))
}

/// What the widget shows of the latest ledger. No amount and no name: anyone who passes by sees the desktop.
pub fn glance(app: &App) -> Rpc {
    let c = app.db()?;
    let book = Book::load(&c)?;
    let ledger = |month: String| -> Rpc {
        let l = ledger::get(&c, &month)?;
        let left = if l.closed() { 0 } else { issue::list(&book, &l, &ledger::sheet(&c, &book, &l)?, ledger::before(&c, &book, &month)?.as_ref()).iter().filter(|i| !i.seen).count() };
        Ok(json!({ "month": month, "pay_day": l.pay_day, "closed": l.closed(), "to_check": left, "sample": l.sample }))
    };
    let latest = ledger::pick(&c, "")?.map(ledger).transpose()?;
    Ok(json!({ "rev": db::rev(&c)?, "ledger": latest, "staff": !book.staff.is_empty() }))
}

/// Every ledger with its sums, the latest first.
pub fn months(c: &Connection, book: &Book) -> Out<Vec<Value>> {
    let all = db::all(c, "SELECT month FROM ledgers ORDER BY month DESC", [], |r| r.get::<_, String>(0))?;
    all.iter()
        .map(|m| {
            let l = ledger::get(c, m)?;
            Ok(json!({ "month": m, "pay_day": l.pay_day, "closed": l.closed(), "sample": l.sample, "totals": ledger::totals(c, book, m)? }))
        })
        .collect()
}

/// How one amount was made. `item`: an id, or `pay`, `deduct`, `net`, `taxable`.
pub fn basis(c: &Connection, book: &Book, v: &Value, say: &Say) -> Rpc {
    let l = ledger::get(c, &s(v, "month"))?;
    let sheet = ledger::sheet(c, book, &l)?;
    let x = v["staff"].as_i64().and_then(|id| sheet.line(id)).ok_or_else(|| user("error.not_in_ledger"))?;
    let prev = ledger::before(c, book, &l.month)?;
    let was = prev.as_ref().and_then(|p| p.line(x.staff.id));
    let head = |name: String, amount: i64, was: Option<i64>| {
        json!({ "month": l.month, "staff": x.staff.id, "who": x.staff.name, "name": name, "amount": amount, "closed": l.closed(), "prev": prev.as_ref().map(|p| json!({ "month": p.month, "amount": was })) })
    };
    let won = |n: i64| say.won(n);
    if let Some(which) = v["item"].as_str() {
        let (now, before, step) = match which {
            "pay" => (x.pay, was.map(|w| w.pay), "sum_pay"),
            "deduct" => (x.deduct, was.map(|w| w.deduct), "sum_deduct"),
            "net" => (x.net, was.map(|w| w.net), "sum_net"),
            "taxable" => (x.taxable, was.map(|w| w.taxable), "sum_taxable"),
            _ => return Err(user("error.no_item")),
        };
        let mut out = head(say.t(&format!("total.{which}"), &[]), now, before);
        out["item"] = json!(which);
        out["formula"] = json!(format!("{} = {}", say.t(&format!("step.{step}"), &[("pay", won(x.pay)), ("deduct", won(x.deduct)), ("free", won(x.free))]), won(now)));
        out["steps"] = json!([]);
        return Ok(out);
    }
    let i = v["item"].as_i64().and_then(|id| sheet.item(id)).ok_or_else(|| user("error.no_item"))?;
    let k = x.cell(i.id).ok_or_else(|| user("error.no_item"))?;
    let mut out = head(i.shown(say), k.amount, was.map(|w| w.cell(i.id).map_or(0, |c| c.amount)));
    let first = k.steps.first().map(|x| say.step(x));
    // A sentence has no result to show; a formula has.
    let sum = k.steps.first().is_some_and(|x| !["late", "not_insured", "once"].contains(&x.key.as_str()));
    out["item"] = json!(i.id);
    out["side"] = json!(if i.pay { "pay" } else { "deduct" });
    out["kind"] = json!(i.kind.name());
    out["code"] = json!(i.code);
    out["formula"] = json!(first.map(|f| if sum { format!("{f} = {}", won(k.calc)) } else { f }));
    out["steps"] = json!(k.steps.iter().skip(1).map(|x| say.step(x)).collect::<Vec<_>>());
    out["calc"] = json!(k.calc);
    out["value"] = json!(k.value.map(|n| value_of(i, n)));
    out["value_prev"] = json!(was.and_then(|w| w.cell(i.id)).and_then(|c| c.value).map(|n| value_of(i, n)));
    out["set"] = json!(k.set);
    out["quotes"] = json!(k.quotes);
    // Where the numbers come from.
    let from = if k.set.is_some() {
        Some(say.t("from.set", &[]))
    } else if k.value.is_some() {
        Some(say.t(if k.quotes.is_empty() { "from.hand" } else { "from.quote" }, &[]))
    } else if i.in_terms() && k.calc != 0 {
        x.terms.as_ref().map(|t| say.t("from.terms", &[("month", say.month(&t.since))]))
    } else if i.kind == Kind::Law && ["pension", "health", "care", "employ"].contains(&i.code.as_str()) && sum {
        Some(say.t("from.rates", &[("month", say.month(&sheet.rate.since))]))
    } else {
        None
    };
    out["from"] = json!(from);
    if !i.free.is_empty() && k.amount > 0 {
        let limit = if i.free == "child" { 200_000 * x.terms.as_ref().map_or(0, |t| t.infants) } else { 200_000 };
        out["free"] = json!(say.t("step.free", &[("won", won(limit))]));
    }
    Ok(out)
}

/// The difference from the month before, person by person. `prev` is null when there is no such ledger.
pub fn compare(c: &Connection, book: &Book, month: &str, say: &Say) -> Rpc {
    let l = ledger::get(c, month)?;
    let sheet = ledger::sheet(c, book, &l)?;
    match ledger::before(c, book, month)? {
        Some(prev) => Ok(diff::json(&sheet, &prev, say)),
        None => Ok(json!({ "month": month, "prev": null, "now": sheet.totals(), "was": null, "lines": [] })),
    }
}

pub fn people(app: &App) -> Rpc {
    let c = app.db()?;
    let (book, say) = (Book::load(&c)?, app.say());
    let today = day::write(day::today());
    let month = day::month_of(day::today()).max(item::FIRST_MONTH.into());
    let used = |f: fn(&book::Staff) -> &String| {
        let mut all: Vec<&String> = book.staff.iter().map(f).filter(|s| !s.is_empty()).collect();
        all.sort();
        all.dedup();
        json!(all)
    };
    let closed: Vec<String> = db::all(&c, "SELECT month FROM ledgers WHERE closed_at IS NOT NULL ORDER BY month", [], |r| r.get(0))?;
    let open = ledger::open_months(&c)?;
    Ok(json!({
        "rev": db::rev(&c)?, "month": month, "people": book::people(&book, &month, &today), "depts": used(|p| &p.dept), "titles": used(|p| &p.title),
        "items": book.items.iter().filter(|i| i.active && i.in_terms()).map(|i| i.json(&say)).collect::<Vec<_>>(), "since": open.first().unwrap_or(&month), "closed": closed, "blank": book::Terms::default().json(),
    }))
}

pub fn setup(app: &App) -> Rpc {
    let c = app.db()?;
    let (book, say) = (Book::load(&c)?, app.say());
    let latest = calc::rates_unsure(&book.rate_at("2099-12"), "2099-12");
    Ok(json!({
        "rev": db::rev(&c)?, "items": book.items.iter().map(|i| i.json(&say)).collect::<Vec<_>>(), "rates": book.rates.iter().map(item::Rate::json).collect::<Vec<_>>(),
        "first": item::first_rates() == book.rates, "past": latest.is_some(), "settings": book.settings,
    }))
}
