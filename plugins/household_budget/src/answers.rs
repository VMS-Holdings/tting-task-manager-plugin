//! What the tools of the assistant that only read answer with. Amounts are in the usual notation, days are YYYY-MM-DD.
use crate::acts::done;
use crate::amount::Money;
use crate::app::App;
use crate::ledger::{self, Entry};
use crate::rpc::{Rpc, opt, s};
use crate::tools::{MOST, tell};
use crate::{cats, day, look, offers, sample};
use rusqlite::Connection;
use serde_json::{Value, json};

pub fn shown(e: &Entry, money: &Money) -> Value {
    json!({ "id": e.id, "kind": e.kind, "date": e.date, "time": e.time, "amount": money.plain(e.amount), "category": e.category, "method": e.method, "memo": e.memo, "sample": e.sample })
}

pub fn month(app: &App, c: &Connection, money: &Money, args: &Value) -> Rpc {
    let m = app.month(c, opt(args, "month").as_deref()).map_err(|_| tell("`month` must be YYYY-MM"))?;
    let texts = app.env().texts;
    let names = |kind: &str| cats::of(kind).iter().map(|id| json!({ "id": id, "name": texts.t(&money.lang, &format!("cat.{id}"), &[]) })).collect::<Vec<_>>();
    let plain = |n: i64| money.plain(n);
    let compare = m.before_any.then(|| {
        json!({ "before": plain(m.before), "difference": plain(m.spend - m.before),
            "with": if m.now.is_some() { "the month before, until the same day" } else { "the whole month before" } })
    });
    let budgets: Vec<Value> = m
        .bars()
        .iter()
        .map(|b| {
            let n = |k: &str| plain(b[k].as_i64().unwrap_or(0));
            json!({ "target": b["target"], "budget": n("budget"), "spent": n("spent"), "percent": b["percent"], "left": n("left"), "over": b["over"] })
        })
        .collect();
    let by: Vec<Value> = m.shares().iter().map(|x| json!({ "category": x["id"], "amount": plain(x["amount"].as_i64().unwrap_or(0)), "percent": x["percent"] })).collect();
    let (entries, sample_budgets) = sample::count(c)?;
    let look = look::kept(c, &m)?;
    let on_screen = look["cards"].as_array().map(|cards| {
        let group = |g: &Value| g.is_object().then(|| json!({ "label": g["label"], "count": g["count"], "amount": g["sum"].as_i64().map(plain) }));
        json!({ "cards": cards.iter().map(|x| json!({ "fact": x["fact"], "sentence": x["sentence"], "group": group(&x["group"]) })).collect::<Vec<_>>(), "outdated": look["changed"] })
    });
    Ok(json!({ "summary": format!("{}: spending {}, income {}.", m.name, money.show(m.spend), money.show(m.income)), "result": {
        "month": m.name, "today": day::write(app.today()), "currency": money.cur, "income": plain(m.income), "spending": plain(m.spend), "net": plain(m.income - m.spend),
        "compare": compare, "forecast": m.forecast().map(plain), "may_spend_a_day": m.a_day().map(plain), "by_category": by, "budgets": budgets,
        "facts": m.facts(money).iter().map(|f| f.plain(money)).collect::<Vec<_>>(), "on_screen": on_screen, "sample": entries + sample_budgets > 0,
        "categories": { "expense": names("expense"), "income": names("income") } } }))
}

pub fn entries(app: &App, c: &Connection, money: &Money, args: &Value) -> Rpc {
    let date = |k: &str| opt(args, k).map(|d| day::read(&d).ok_or_else(|| tell(format!("`{k}` must be a day as YYYY-MM-DD")))).transpose();
    let from = date("from")?;
    let to = date("to")?.unwrap_or_else(|| day::last_of(from.unwrap_or_else(|| app.today())));
    let from = from.unwrap_or_else(|| day::month(&day::month_of(app.today().min(to))).map_or(to, |x| x.0));
    if from > to {
        return Err(tell("`from` is after `to`"));
    }
    let (category, kind, words) = (opt(args, "category"), opt(args, "kind"), opt(args, "text").map(|t| ledger::same(&t)));
    let fits = |e: &Entry| {
        category.as_ref().is_none_or(|x| *x == e.category)
            && kind.as_ref().is_none_or(|x| *x == e.kind)
            && words.as_ref().is_none_or(|w| w.split(' ').all(|w| ledger::same(&e.memo).contains(w)))
    };
    let found: Vec<Entry> = ledger::between(c, from, to)?.into_iter().filter(fits).collect();
    let some: Vec<Value> = found.iter().take(MOST).map(|e| shown(e, money)).collect();
    let more = found.len() - some.len();
    Ok(json!({ "summary": format!("{} entries from {} to {}{}.", some.len(), day::write(from), day::write(to), if more > 0 { format!(", {more} more left out") } else { String::new() }),
        "result": { "from": day::write(from), "to": day::write(to), "currency": money.cur, "entries": some, "more": more } }))
}

pub fn offers(app: &App, c: &Connection, money: &Money, args: &Value) -> Rpc {
    let m = app.month(c, opt(args, "month").as_deref()).map_err(|_| tell("`month` must be YYYY-MM"))?;
    offers::refresh(app, &m.name)?;
    let found = offers::of(c, money, &m, app.today())?;
    let rows: Vec<Value> = found
        .rows
        .iter()
        .map(|o| {
            json!({ "id": o.id(), "plugin": o.source.id, "name": o.name, "amount": o.amount.map(|n| money.plain(n)), "entry": o.entry(), "may_be": o.twin.as_ref().map(|e| shown(e, money)) })
        })
        .collect();
    let planned = found.planned.as_ref().map(|p| {
        json!({ "count": p.count, "amount": money.plain(p.amount), "left_after": p.left.map(|n| money.plain(n)), "already_written": p.written,
            "unsure": { "count": p.unsure, "amount": money.plain(p.unsure_amount) } })
    });
    let aside: Vec<Value> = offers::put_aside(c, &m.name)?.into_iter().map(|(id, _, name)| json!({ "id": id, "name": name })).collect();
    let sums = found.json();
    Ok(json!({ "summary": format!("{} offers for {}.", rows.len(), m.name), "result": { "month": m.name, "currency": money.cur, "offers": rows, "planned_subscriptions": planned,
        "left_out_other_currency": sums["other"], "read_on": sums["late"], "put_aside": aside } }))
}

/// Every budget there can be, next to what was spent for it last month.
pub fn budgets(app: &App, c: &Connection, money: &Money) -> Rpc {
    let (m, there, texts) = (app.month(c, None)?, ledger::budgets(c)?, app.env().texts);
    let row = |target: &str| {
        let budget = there.iter().find(|b| b.target == target);
        let (name, last) = if target == "total" { ("budget.total".to_string(), m.last.values().sum()) } else { (format!("cat.{target}"), m.last.get(target).copied().unwrap_or(0)) };
        json!({ "target": target, "name": texts.t(&money.lang, &name, &[]), "budget": budget.map(|b| money.plain(b.amount)), "sample": budget.is_some_and(|b| b.sample), "spent_last_month": money.plain(last) })
    };
    let rows: Vec<Value> = std::iter::once("total").chain(cats::EXPENSE).map(row).collect();
    done(format!("{} budgets are set.", there.len()), json!({ "currency": money.cur, "budgets": rows }))
}

pub fn learned(c: &Connection, args: &Value) -> Rpc {
    let words = opt(args, "text").map(|t| ledger::same(&t));
    let mut found = ledger::all_learned(c)?;
    found.retain(|(memo, ..)| words.as_ref().is_none_or(|w| w.split(' ').all(|w| memo.contains(w))));
    let more = found.len().saturating_sub(MOST);
    let rows: Vec<Value> = found.iter().take(MOST).map(|(memo, kind, category)| json!({ "memo": memo, "kind": kind, "category": category })).collect();
    done(format!("{} memos have a category of their own.", found.len()), json!({ "memos": rows, "more": more }))
}

/// The sums other plugins get, with a line that says them.
fn total(money: &Money, days: &str, sums: Value) -> Rpc {
    let show = |k: &str| money.show(sums[k].as_i64().unwrap_or(0));
    done(format!("{days}: income {}, spending {}, without sample entries.", show("income"), show("expense")), sums)
}

pub fn month_total(app: &App, money: &Money, args: &Value) -> Rpc {
    let sums = app.month_total(args)?;
    total(money, &s(&sums, "month"), sums)
}

pub fn period_total(app: &App, money: &Money, args: &Value) -> Rpc {
    let sums = app.period_total(args)?;
    let (from, to) = (s(&sums, "from"), s(&sums, "to"));
    if from > to {
        return Err(tell("`from` is after `to`"));
    }
    total(money, &format!("{from} to {to}"), sums)
}
