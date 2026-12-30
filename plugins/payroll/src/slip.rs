//! The payslip of one person. How each amount was made is the text of the calculation itself.
use crate::book::Book;
use crate::calc::{Cell, Line, Sheet};
use crate::item::{Item, Kind};
use crate::ledger::{self, Ledger};
use crate::rpc::{Out, Rpc, user, user_with};
use crate::say::Say;
use crate::day;
use rusqlite::Connection;
use serde_json::{Value, json};

/// Names in one message.
const NAMED: usize = 5;

/// The first and the last day of the month that the person was employed.
fn span(month: &str, l: &Line) -> (String, String) {
    let edge = |d: Option<chrono::NaiveDate>| d.map(day::write).unwrap_or_default();
    let (from, to) = (edge(day::first(month)), edge(day::last(month)));
    (l.staff.joined.clone().max(from), l.staff.left.clone().map_or(to.clone(), |d| d.min(to)))
}

fn row(i: &Item, c: &Cell, say: &Say) -> Value {
    let value = match i.kind {
        Kind::Hours => c.value.map(|n| say.t("common.hours", &[("n", say.num(n))])),
        Kind::Days => c.value.map(|n| say.t("common.days", &[("n", say.num(n))])),
        _ => None,
    };
    let how = if c.set.is_some() { say.t("step.set", &[]) } else { c.steps.first().map(|s| say.step(s)).unwrap_or_default() };
    json!({ "name": i.shown(say), "value": value, "amount": c.amount, "how": how })
}

/// Items without an amount are left out.
pub fn of(l: &Ledger, sheet: &Sheet, x: &Line, say: &Say) -> Value {
    let rows = |pay: bool| {
        let items = sheet.items.iter().filter(|i| i.pay == pay).filter_map(|i| Some((i, x.cell(i.id)?)));
        items.filter(|(_, c)| c.amount != 0).map(|(i, c)| row(i, c, say)).collect::<Vec<_>>()
    };
    let (from, to) = span(&sheet.month, x);
    let p = &x.staff;
    json!({
        "month": sheet.month, "staff": p.id, "heading": say.t("slip.heading", &[("month", say.month(&sheet.month))]), "company": sheet.company, "closed": l.closed(), "word": l.word,
        "name": p.name, "number": p.number, "dept": p.dept, "title": p.title, "joined": p.joined, "pay_day": sheet.pay_day, "from": from, "to": to,
        "totals": { "pay": x.pay, "deduct": x.deduct, "net": x.net }, "pay": rows(true), "deduct": rows(false),
    })
}

pub fn view(c: &Connection, book: &Book, month: &str, staff: i64, say: &Say) -> Rpc {
    let l = ledger::get(c, month)?;
    let sheet = ledger::sheet(c, book, &l)?;
    let x = sheet.line(staff).ok_or_else(|| user("error.not_in_ledger"))?;
    if x.terms.is_none() {
        return Err(user("error.slip_no_terms"));
    }
    Ok(of(&l, &sheet, x, say))
}

fn text_at<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}

/// Who and when, each with its label. What is empty is left out.
pub fn facts(v: &Value, say: &Say) -> Vec<(String, String)> {
    let span = say.t("slip.span", &[("from", say.day(text_at(v, "from"))), ("to", say.day(text_at(v, "to")))]);
    let all = [
        ("common.name", text_at(v, "name").into()), ("common.number", text_at(v, "number").into()), ("common.dept", text_at(v, "dept").into()), ("common.title", text_at(v, "title").into()),
        ("common.joined", say.day(text_at(v, "joined"))), ("slip.pay_day", say.day(text_at(v, "pay_day"))), ("slip.period", span),
    ];
    all.into_iter().filter(|(_, s): &(_, String)| !s.is_empty()).map(|(k, s)| (say.t(k, &[]), s)).collect()
}

fn lines(v: &Value, side: &str, say: &Say) -> Vec<String> {
    let won = |n: &Value| say.won(n.as_i64().unwrap_or(0));
    let mut out = vec![format!("[{}] {}", say.t(&format!("total.{side}"), &[]), won(&v["totals"][side]))];
    for r in v[side].as_array().into_iter().flatten() {
        let name = [text_at(r, "name"), text_at(r, "value")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
        let how = Some(text_at(r, "how")).filter(|s| !s.is_empty()).map(|s| format!(" ({s})")).unwrap_or_default();
        out.push(format!("- {name}: {}{how}", won(&r["amount"])));
    }
    out
}

/// For a message to the person.
pub fn write(v: &Value, say: &Say) -> String {
    let mut head = vec![text_at(v, "heading").to_string()];
    if v["closed"] != true {
        head.push(format!("[{}] {}", say.t("slip.draft", &[]), say.t("slip.draft_note", &[])));
    }
    head.extend(Some(text_at(v, "company")).filter(|s| !s.is_empty()).map(String::from));
    head.extend(facts(v, say).into_iter().map(|(k, s)| format!("{k}: {s}")));
    let net = format!("{}: {}", say.t("total.net", &[]), say.won(v["totals"]["net"].as_i64().unwrap_or(0)));
    let parts = [head, vec![net], lines(v, "pay", say), lines(v, "deduct", say), vec![text_at(v, "word").to_string()]];
    parts.iter().map(|p| p.join("\n")).filter(|p| !p.is_empty()).collect::<Vec<_>>().join("\n\n")
}

pub fn text(c: &Connection, book: &Book, month: &str, staff: i64, say: &Say) -> Rpc {
    Ok(json!({ "text": write(&view(c, book, month, staff, say)?, say) }))
}

/// Everyone asked for, or the whole ledger. Nobody without terms: there is nothing to tell them yet.
pub fn many(c: &Connection, book: &Book, month: &str, ids: &[i64], say: &Say) -> Out<Vec<Value>> {
    let l = ledger::get(c, month)?;
    let sheet = ledger::sheet(c, book, &l)?;
    if ids.iter().any(|id| sheet.line(*id).is_none()) {
        return Err(user("error.not_in_ledger"));
    }
    let chosen: Vec<&Line> = sheet.lines.iter().filter(|x| ids.is_empty() || ids.contains(&x.staff.id)).collect();
    let without: Vec<&str> = chosen.iter().filter(|x| x.terms.is_none()).map(|x| x.staff.name.as_str()).collect();
    if !without.is_empty() {
        let more = if without.len() > NAMED { format!(" +{}", without.len() - NAMED) } else { String::new() };
        let names = without.iter().take(NAMED).copied().collect::<Vec<_>>().join(", ") + &more;
        return Err(user_with("error.slips_no_terms", json!({ "names": names })));
    }
    Ok(chosen.into_iter().map(|x| of(&l, &sheet, x, say)).collect())
}
