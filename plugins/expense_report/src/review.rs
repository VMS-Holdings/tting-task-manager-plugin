//! The check before approval: what the rules found in each expense, and what the model says about it. The model can add something to
//! look at, never wave a broken rule through.
use crate::app::{Act, App};
use crate::ask;
use crate::db;
use crate::limits::{Calc, Violation};
use crate::model::{Data, Expense};
use crate::rpc::{Out, Rpc, user};
use crate::state::View;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

pub struct Saved {
    /// `model`, `rules`, or empty when the expense was only marked as fine.
    pub by: String,
    pub at: i64,
    pub print: String,
    pub answer: Value,
    pub fine: bool,
}

pub fn load(c: &Connection) -> Out<HashMap<i64, Saved>> {
    let rows = db::all(c, "SELECT expense, by, at, print, answer, fine FROM reviews", [], |r| {
        Ok((r.get(0)?, Saved { by: r.get(1)?, at: r.get(2)?, print: r.get(3)?, answer: serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or(Value::Null), fine: r.get(5)? }))
    })?;
    Ok(rows.into_iter().collect())
}

/// Changes when anything the review looked at changes.
pub fn print(d: &Data, e: &Expense, calc: &Calc) -> String {
    let all = json!([e.shop, e.kind, e.amount, e.currency, e.base, e.date, e.time, d.category_name(e), e.memo, e.method, e.attendees, e.receipts, e.approval_no,
        calc.violations.iter().map(Violation::json).collect::<Vec<_>>(), calc.odd.iter().map(|o| o.json()).collect::<Vec<_>>()]);
    let mut h = DefaultHasher::new();
    all.to_string().hash(&mut h);
    format!("{:x}", h.finish())
}

fn badges(calc: &Calc) -> Vec<&'static str> {
    let is_receipt = |v: &Violation| matches!(v.kind.as_str(), "receipt" | "real_receipt");
    let mut out = vec![];
    if calc.violations.iter().any(is_receipt) {
        out.push("receipt");
    }
    if calc.violations.iter().any(|v| !is_receipt(v)) {
        out.push("policy");
    }
    if !calc.odd.is_empty() {
        out.push("odd");
    }
    out
}

/// The badges with what the model added while the expense is still what it looked at.
fn all_badges(calc: &Calc, answer: Option<&Value>) -> Vec<&'static str> {
    let mut out = badges(calc);
    if out.is_empty() && answer.is_some_and(|a| a["look"] == true) {
        out.push("odd");
    }
    out
}

pub fn mark(d: &Data, e: &Expense, calc: &Calc, saved: Option<&Saved>) -> Value {
    let Some(s) = saved else { return Value::Null };
    let same = s.print == print(d, e, calc);
    if s.by.is_empty() && !same {
        return Value::Null;
    }
    json!({ "badge": all_badges(calc, same.then_some(&s.answer)).first().unwrap_or(&"pass"), "fine": s.fine && same, "stale": !same })
}

/// Why a rule was broken, in the person's language.
fn why_broken(a: &Act<'_>, d: &Data, e: &Expense, v: &Violation) -> String {
    let money = |n: i64| a.env.money_with(n, &d.base);
    let vars = [
        ("n", e.attendees.len().to_string()),
        ("amount", money(e.base)),
        ("category", v.category.map(|c| d.full_name(c)).filter(|n| !n.is_empty()).unwrap_or_else(|| d.category_name(e))),
        ("limit", v.limit.map(money).unwrap_or_default()),
        ("from", v.from.clone()),
        ("to", v.to.clone()),
        ("time", e.time.clone()),
        ("shop", e.shop.clone()),
        ("person", v.person.and_then(|p| d.person(p)).map(|p| p.name.clone()).unwrap_or_default()),
    ];
    a.env.t(&format!("why.{}", v.kind), &vars)
}

fn why_odd(a: &Act<'_>, d: &Data, e: &Expense, o: &crate::limits::Odd) -> String {
    let vars = [("shop", e.shop.clone()), ("limit", o.limit.map(|n| a.env.money_with(n, &d.base)).unwrap_or_default()), ("date", e.date.clone()), ("time", e.time.clone())];
    a.env.t(&format!("why.{}", o.kind), &vars)
}

/// The sentences about one expense that need no model.
pub fn reasons(a: &Act<'_>, d: &Data, e: &Expense, calc: &Calc) -> (Vec<String>, Vec<String>) {
    (calc.violations.iter().map(|v| why_broken(a, d, e, v)).collect(), calc.odd.iter().map(|o| why_odd(a, d, e, o)).collect())
}

fn facts(a: &Act<'_>, d: &Data, e: &Expense, calc: &Calc) -> Vec<Value> {
    let money = |n: Option<i64>| a.env.money_with(n.unwrap_or(0), &d.base);
    let mut out: Vec<(&str, String)> = vec![];
    let mut linked: Vec<i64> = vec![];
    for v in &calc.violations {
        let limit = money(v.limit);
        match v.kind.as_str() {
            "each" | "day" | "month" => out.push(("rule", a.env.t("limit.sum", &[("kind", a.env.t(&format!("limit.{}", v.kind), &[])), ("amount", limit)]))),
            "hours" => {
                out.push(("rule", format!("{}~{}", v.from, v.to)));
                out.push(("time", e.time.clone()));
            }
            "duplicate" => linked.extend(&v.others),
            "receipt" | "real_receipt" if v.limit.is_none() => out.push(("rule", a.env.t("fact.receipt_always", &[]))),
            kind => out.push(("rule", a.env.t(&format!("fact.{kind}"), &[("limit", limit)]))),
        }
    }
    for o in &calc.odd {
        match o.kind.as_str() {
            "split_pay" => {
                out.push(("rule", a.env.t("fact.max", &[("limit", money(o.limit))])));
                linked.extend(&o.others);
            }
            "trade" => out.push(("trade", if e.kind.is_empty() { e.shop.clone() } else { e.kind.clone() })),
            "holiday" => out.push(("time", e.date.clone())),
            _ => out.push(("time", e.time.clone())),
        }
    }
    if !out.is_empty() || !linked.is_empty() {
        out.push(("amount", a.env.money_with(e.amount, &e.currency)));
    }
    for other in linked.iter().filter_map(|id| d.expense(*id)) {
        out.push(("linked", format!("{} {} {}", other.date, other.shop, a.env.money_with(other.amount, &other.currency))));
    }
    let mut seen: Vec<(&str, String)> = vec![];
    for f in out {
        if !f.1.is_empty() && !seen.contains(&f) {
            seen.push(f);
        }
    }
    seen.into_iter().map(|(kind, text)| json!({ "kind": kind, "text": text })).collect()
}

fn item(a: &Act<'_>, v: &View, e: &Expense, use_saved: bool) -> Value {
    let calc = v.calc(e.id);
    let saved = v.reviews.get(&e.id).filter(|s| s.print == print(&v.d, e, &calc));
    let answer = saved.filter(|s| use_saved && s.by == "model").map(|s| &s.answer);
    let badges = all_badges(&calc, answer);
    let said = |k: &str| answer.and_then(|a| a[k].as_str()).filter(|t| !t.is_empty()).map(String::from);
    let (broken, odd) = reasons(a, &v.d, e, &calc);
    let by_rules = broken.into_iter().chain(odd).collect::<Vec<_>>().join(" ");
    let why = if badges.is_empty() { a.env.t("why.pass", &[]) } else { said("why").unwrap_or(by_rules) };
    let question = match badges.first() {
        None => String::new(),
        Some(_) if calc.violations.iter().any(|v| v.kind == "duplicate") => a.env.t("why.ask_duplicate", &[]),
        Some(&"policy") => {
            let broke = |kinds: &[&str]| calc.violations.iter().any(|v| kinds.contains(&v.kind.as_str()));
            let ask = if broke(&["each", "day", "month", "max", "guest_year"]) { "policy" } else if broke(&["memo"]) { "memo" } else { "odd" };
            a.env.t(&format!("why.ask_{ask}"), &[])
        }
        Some(b) => a.env.t(&format!("why.ask_{b}"), &[]),
    };
    let draft = if badges.is_empty() { String::new() } else { a.env.t("why.draft", &[("shop", e.shop.clone()), ("amount", a.env.money_with(e.amount, &e.currency)), ("why", why.clone())]) };
    json!({ "expense": e.id, "report": e.report, "badge": badges.first().unwrap_or(&"pass"), "badges": badges, "fine": saved.is_some_and(|s| s.fine), "why": why,
        "facts": facts(a, &v.d, e, &calc), "ask": if badges.is_empty() { String::new() } else { said("ask").unwrap_or(question) }, "draft": if badges.is_empty() { draft } else { said("draft").unwrap_or(draft) } })
}

/// Expenses of one report, or of all that wait for approval.
fn scope<'a>(d: &'a Data, report: &Value) -> Out<Vec<&'a Expense>> {
    if !report.is_null() {
        return Ok(d.of_report(d.need_report(report)?.id));
    }
    Ok(d.reports.iter().filter(|r| r.state == "review").flat_map(|r| d.of_report(r.id)).collect())
}

pub fn view(a: &Act<'_>, v: &View, report: &Value, use_saved: bool) -> Rpc {
    let all = scope(&v.d, report)?;
    let items: Vec<Value> = all.iter().map(|e| item(a, v, e, use_saved)).collect();
    let saved: Vec<(&Expense, &Saved)> = all.iter().filter_map(|e| Some((*e, v.reviews.get(&e.id).filter(|s| use_saved && !s.by.is_empty())?))).collect();
    let stale = !saved.is_empty() && (saved.len() < all.len() || saved.iter().any(|(e, s)| s.print != print(&v.d, e, &v.calc(e.id))));
    let by_model = saved.iter().any(|(_, s)| s.by == "model");
    let passed = items.iter().filter(|i| i["badge"] == "pass" || i["fine"] == true).count();
    Ok(json!({ "by": if by_model { "model" } else { "rules" }, "at": saved.iter().map(|(_, s)| s.at).max(), "stale": stale, "checked": items.len(), "passed": passed,
        "to_check": items.len() - passed, "items": items }))
}

pub fn rules(a: &Act<'_>, args: &Value) -> Rpc {
    view(a, &View::load(a)?, &args["report"], false)
}

const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

fn for_model(a: &Act<'_>, v: &View, e: &Expense) -> Value {
    // Names of guests stay here, so the reason with a name in it is told without one.
    let mut calc = v.calc(e.id);
    for violation in &mut calc.violations {
        if violation.kind == "guest_year" {
            violation.person = None;
        }
    }
    let (broken, odd) = reasons(a, &v.d, e, &calc);
    let weekday = crate::dates::parse(&e.date).map_or("", |n| DAYS[crate::dates::weekday(n) as usize]);
    json!({ "id": e.id, "shop": e.shop, "kind": e.kind, "amount": a.env.money_with(e.amount, &e.currency), "date": e.date, "time": e.time, "weekday": weekday,
        "category": v.d.category_name(e), "memo": e.memo, "people": e.attendees.len(), "broken": broken, "odd": odd })
}

/// Asks the model outside of any transaction, and keeps what it said only of expenses that did not change meanwhile.
pub fn run(app: &App, args: &Value) -> Rpc {
    let (list, prints) = app.read(|a| {
        let v = View::load(a)?;
        let all = scope(&v.d, &args["report"])?;
        let prints: HashMap<i64, String> = all.iter().map(|e| (e.id, print(&v.d, e, &v.calc(e.id)))).collect();
        Ok((all.iter().map(|e| for_model(a, &v, e)).collect::<Vec<_>>(), prints))
    })?;
    if list.is_empty() {
        return Err(user("error.empty_report"));
    }
    let said: HashMap<i64, ask::Said> = ask::review(app, &list).unwrap_or_default().into_iter().map(|s| (s.expense, s)).collect();
    app.act("person", |a| {
        let v = View::load(a)?;
        for (id, before) in &prints {
            let Some(e) = v.d.expense(*id) else { continue };
            if print(&v.d, e, &v.calc(*id)) != *before {
                continue;
            }
            if !said.contains_key(id) && v.reviews.get(id).is_some_and(|s| s.by == "model" && s.print == *before) {
                continue;
            }
            let answer = said.get(id).map(|s| json!({ "look": s.look, "why": s.why, "ask": s.ask, "draft": s.draft }));
            keep(a, *id, if answer.is_some() { "model" } else { "rules" }, before, &answer.unwrap_or_else(|| json!({})))?;
        }
        view(a, &View::load(a)?, &args["report"], true)
    })
}

fn keep(a: &Act<'_>, id: i64, by: &str, print: &str, answer: &Value) -> Out<()> {
    a.c.execute(
        "INSERT INTO reviews (expense, by, at, print, answer) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (expense) DO UPDATE SET by = excluded.by, at = excluded.at, answer = excluded.answer, fine = CASE WHEN print = excluded.print THEN fine ELSE 0 END, print = excluded.print",
        (id, by, a.now, print, answer.to_string()),
    )?;
    Ok(())
}

pub fn fine(a: &Act<'_>, args: &Value) -> Rpc {
    let v = View::load(a)?;
    let e = args["expense"].as_i64().and_then(|id| v.d.expense(id)).ok_or_else(|| user("error.gone"))?;
    let now = print(&v.d, e, &v.calc(e.id));
    if v.reviews.get(&e.id).is_none_or(|s| s.print != now) {
        keep(a, e.id, "", &now, &json!({}))?;
    }
    a.c.execute("UPDATE reviews SET fine = ?2 WHERE expense = ?1", (e.id, args["on"] != false))?;
    Ok(Value::Null)
}
