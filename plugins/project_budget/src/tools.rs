//! What an assistant can do here: the same data and actions as the screen. What cannot be taken back, or changes the approved budget,
//! shows a card first. The card and the work are one plan, made again when it runs: when what it would touch is no longer what the
//! card showed, nothing happens. Amounts are plain numbers here and hundredths everywhere else.
use crate::app::App;
use crate::book::{Account, Base, Key, OUT, cells};
use crate::journal::{self, Pen, STOP};
use crate::rpc::{Fault, Out, Rpc, USER_ERROR, s};
use crate::text::Texts;
use crate::views::{self, Query, cell_name, flag, id, int, pays};
use crate::{advise, amounts, dates, edit, export, sample};
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::hash::{DefaultHasher, Hash, Hasher};

const STATUS: &str = "project_budget_status";
const CHECK: &str = "project_budget_check";
const FIND: &str = "project_budget_find";
const ADD: &str = "project_budget_add";
const EDIT: &str = "project_budget_edit";
/// Rows of one call.
const MOST: usize = 100;
const ROWS: usize = 300;
/// Cells of one `set_budget`: a card has to show every one.
const CELLS: usize = 20;
/// Rows named on a card.
const NAMED: usize = 5;
const KINDS: [&str; 6] = ["spend", "order", "change", "project", "account", "fund"];

/// One action of `project_budget_edit`.
struct Act {
    name: &'static str,
    does: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
    /// A person approves it on a card.
    asks: bool,
}

const ACTS: [Act; 12] = [
    Act { name: "update", does: "Changes one payment, order, waiting change, project, item or fund. Give `rev` as project_budget_find showed it: when someone changed the row since, nothing happens.", needs: &["kind", "id", "rev", "values"], may: &["allow_over"], asks: false },
    Act { name: "set_budget", does: "Sets first budgets, 1 to 20 cells of one project and year. To change a budget that is approved already, add a `change` instead.", needs: &["project", "cells"], may: &["year"], asks: true },
    Act { name: "approve", does: "Approves a waiting change, so that it counts.", needs: &["id"], may: &["day", "note"], asks: true },
    Act { name: "unapprove", does: "Puts an approved change back to waiting.", needs: &["id"], may: &[], asks: true },
    Act { name: "close_order", does: "Ends an order: what is not paid yet is free again.", needs: &["id"], may: &[], asks: false },
    Act { name: "cancel_order", does: "Cancels an order without payments.", needs: &["id"], may: &[], asks: false },
    Act { name: "reopen_order", does: "Opens a closed or canceled order again.", needs: &["id"], may: &[], asks: false },
    Act { name: "delete", does: "Deletes 1 to 100 rows of one kind. A project goes with everything in it.", needs: &["kind", "ids"], may: &[], asks: true },
    Act { name: "undo", does: "Takes back one earlier call, when nothing in it changed since.", needs: &["batch"], may: &[], asks: false },
    Act { name: "export", does: "Makes an Excel file of the report, changes, orders and payments of one year.", needs: &[], may: &["project", "year", "by", "spread", "text"], asks: false },
    Act { name: "load_sample", does: "Adds three made-up projects to look around.", needs: &[], may: &[], asks: false },
    Act { name: "clear_sample", does: "Removes the made-up projects with everything in them.", needs: &[], may: &[], asks: true },
];

/// An error for the assistant, in plain English.
fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

fn text(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

fn number(about: &str) -> Value {
    json!({ "type": "number", "description": about })
}

fn whole(about: &str) -> Value {
    json!({ "type": "integer", "description": about })
}

fn yes(about: &str) -> Value {
    json!({ "type": "boolean", "description": about })
}

fn one_of(names: &[&str]) -> Value {
    json!({ "type": "string", "enum": names })
}

const PROJECT: &str = "Name or id.";
const ACCOUNT: &str = "Budget item: name, path (`Top > Lower`) or id. Amounts go only on the lowest items.";
const FUND: &str = "Where the money comes from: name or id.";
const YEAR: &str = "Fiscal year, the one it begins in. The current one when left out.";
const OVER: &str = "Only after the person said it may go below zero.";

/// The fields of a row, for `add` and `update`.
fn fields() -> Value {
    let line = schema(json!({ "account": text(ACCOUNT), "fund": text(FUND), "amount": number("Plus adds to the budget, minus takes away.") }), &["account", "fund", "amount"]);
    json!({
        "project": text("Name or id. For spend, order, change."), "account": text(&format!("For spend, order. {ACCOUNT}")), "fund": text("Name or id. For spend, order."),
        "day": text("YYYY-MM-DD. For spend, order. Today when left out."), "amount": number("Above 0. For spend, order."), "what": text("What it is for. For spend, order."),
        "vendor": text("Who is paid. For spend, order."), "refund": yes("spend: money that came back."),
        "order": whole("spend: id of the order it pays. The payment then takes the order's project, item, fund and year. 0 for none."),
        "reopen": yes("spend: open the closed order it pays again."), "no": text("order: number of the order."),
        "title": text("change."), "reason": text("change."), "year": whole(&format!("change. {YEAR}")),
        "move": yes("change: moves money between items, so the lines of each fund add up to 0."), "lines": { "type": "array", "items": line, "description": "change: what each cell gets or gives." },
        "name": text("For project, account, fund."), "start_month": whole("project: first month of its fiscal year, 1 to 12. 1 when left out."),
        "parent": text("account: the item above it, name, path or id."), "side": { "type": "string", "enum": ["out", "in"], "description": "account without a parent: `out` for spending (default), `in` for income." },
        "carry": yes("account: move the amounts of the parent to this new item."),
    })
}

/// `outside`: for assistants outside the app, where no card can be shown.
pub fn list(outside: bool) -> Vec<Value> {
    let acts: Vec<&Act> = ACTS.iter().filter(|a| !outside || !a.asks).collect();
    let marks = |names: &[&str]| names.iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ");
    let line = |a: &&Act| {
        let needs = if a.needs.is_empty() { String::new() } else { format!(" Needs {}.", marks(a.needs)) };
        let may = if a.may.is_empty() { String::new() } else { format!(" Can take {}.", marks(a.may)) };
        format!("- `{}`: {}{needs}{may}{}", a.name, a.does, if a.asks { " The user approves it on a card." } else { "" })
    };
    let cell = schema(json!({ "account": text(ACCOUNT), "fund": text(FUND), "amount": number("0 clears the cell."), "was": number("The amount it replaces. When it is another one by now, nothing happens.") }), &["account", "fund", "amount"]);
    let by = json!({ "type": "string", "enum": ["account", "project", "fund"], "description": "What the rows of the report stand for. `account` when left out." });
    let all = json!({
        "kind": one_of(&KINDS), "id": whole("From project_budget_find."), "rev": whole("From project_budget_find."), "ids": { "type": "array", "items": { "type": "integer" }, "minItems": 1, "maxItems": MOST },
        "values": schema(fields(), &[]), "allow_over": yes(OVER), "project": text(PROJECT), "year": whole(YEAR),
        "cells": { "type": "array", "items": cell, "minItems": 1, "maxItems": CELLS }, "day": text("Day of the approval, YYYY-MM-DD, not after today. Today when left out."), "note": text("Who approved it, or how."),
        "batch": text("From the answer of the call to take back."), "by": by, "spread": { "type": "string", "enum": export::SPREADS, "description": "Adds a column for each fund with this amount." }, "text": text("Sentences to put above the report."),
    });
    let mut props = Map::from_iter([("action".to_string(), one_of(&acts.iter().map(|a| a.name).collect::<Vec<_>>()))]);
    for k in acts.iter().flat_map(|a| a.needs.iter().chain(a.may)) {
        props.insert(k.to_string(), all[*k].clone());
    }
    let asking: Vec<&str> = acts.iter().filter(|a| a.asks).map(|a| a.name).collect();
    let mut edit = json!({ "name": EDIT, "description": format!("Changes the budget ledger.\n{}", acts.iter().map(line).collect::<Vec<_>>().join("\n")),
        "inputSchema": schema(Value::Object(props), &["action"]), "annotations": { "readOnlyHint": false, "destructiveHint": !asking.is_empty() } });
    if !asking.is_empty() {
        edit["ask"] = json!(asking);
    }
    let read = json!({ "readOnlyHint": true });
    vec![
        json!({ "name": STATUS, "description": "The budget report: budget, spent, ordered but not paid (`open`) and `left` for each budget item, project or fund, the cells that are short, and the changes that wait for approval. left = budget - spent - open. Waiting changes do not count yet.",
            "annotations": read, "inputSchema": schema(json!({ "project": text("Name or id. All projects when left out."), "year": whole(YEAR), "by": by, "account": text("Only this budget item and what is under it."), "fund": text("Only this fund."), "short_only": yes("Only cells with less than nothing left.") }), &[]) }),
        json!({ "name": CHECK, "description": "Whether an amount can still be spent from a budget cell: what is left before and after, and when it is short, which items of the same project and fund could give the money.",
            "annotations": read, "inputSchema": schema(json!({ "project": text(PROJECT), "account": text(ACCOUNT), "fund": text(FUND), "amount": number("What it would cost. 0 to see what is left."), "year": whole(YEAR) }), &["project", "account", "fund", "amount"]) }),
        json!({ "name": FIND, "description": "Finds payments (`spend`), orders, budget changes, projects, budget items (`account`) and funds, with the `id` and `rev` that project_budget_edit needs. 100 at a time, the newest first; `next_page` is there when more follow.",
            "annotations": read, "inputSchema": schema(json!({ "kind": one_of(&KINDS), "q": text("Words of the name, vendor or number, or an amount. All rows when left out."), "project": text(PROJECT), "year": whole("Fiscal year. All years when left out."), "account": text("This budget item and what is under it."), "fund": text(FUND),
                "status": { "type": "string", "enum": ["wait", "ok", "open", "paid", "closed", "canceled"], "description": "change: wait, ok (approved). order: open, paid, closed, canceled." }, "page": whole("From 1.") }), &["kind"]) }),
        json!({ "name": ADD, "description": "Adds 1 to 100 rows of one kind, all or none, and gives the `batch` that `undo` takes. A change always waits for approval. When a payment or an order takes more than is left, nothing is saved and the answer says how much is short: ask the person, and call again with `allow_over` only when they agree.",
            "annotations": { "readOnlyHint": false }, "inputSchema": schema(json!({ "kind": one_of(&KINDS), "items": { "type": "array", "items": schema(fields(), &[]), "minItems": 1, "maxItems": MOST }, "allow_over": yes(OVER) }), &["kind", "items"]) }),
        edit,
    ]
}

// ---------- names and amounts ----------

/// The hundredths of a plain number.
fn hundredths(v: &Value) -> Out<i64> {
    let n = v.as_f64().or_else(|| v.as_str()?.replace(',', "").trim().parse().ok()).ok_or_else(|| tell(format!("`{v}` is not an amount")))?;
    let cents = (n * 100.0).round();
    if (n * 100.0 - cents).abs() > 1e-3 {
        return Err(tell(format!("`{v}` has more than two decimals")));
    }
    if cents.abs() > edit::ONE_MAX as f64 {
        return Err(tell(format!("`{v}` is too large")));
    }
    Ok(cents as i64)
}

fn plain(v: i64) -> Value {
    if v % 100 == 0 { json!(v / 100) } else { json!(v as f64 / 100.0) }
}

/// Writes amounts as plain numbers and puts names beside the ids.
fn shown(base: &Base, v: &mut Value) {
    const MONEY: [&str; 18] = ["amount", "budget", "spent", "open", "left", "paid", "base", "changes", "wait", "up", "down", "now", "was", "budget_before", "budget_after", "left_before", "left_after", "sum"];
    match v {
        Value::Array(all) => all.iter_mut().for_each(|x| shown(base, x)),
        Value::Object(row) => {
            for (k, x) in row.iter_mut() {
                match x.as_i64() {
                    Some(n) if MONEY.contains(&k.as_str()) => *x = plain(n),
                    _ => shown(base, x),
                }
            }
            let of = |k: &str| row.get(k).and_then(Value::as_i64);
            let names = [
                ("project_name", of("project").and_then(|p| base.project(p)).map(|p| p.name.clone())),
                ("account_name", of("account").filter(|x| base.account(*x).is_some()).map(|x| path(base, x))),
                ("fund_name", of("fund").and_then(|f| base.fund(f)).map(|f| f.name.clone())),
            ];
            row.extend(names.into_iter().filter_map(|(k, n)| Some((k.to_string(), json!(n?)))));
        }
        _ => {}
    }
}

fn path(base: &Base, account: i64) -> String {
    base.line(account).iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(" > ")
}

/// The one row `v` names, by name, by path or by id. `all`: id, name, path.
fn named(what: &str, v: &Value, all: &[(i64, String, String)]) -> Out<i64> {
    let said = v.as_str().map_or_else(|| v.to_string(), |t| t.split('>').map(str::trim).collect::<Vec<_>>().join(" > "));
    let same = |t: &String| t.to_lowercase() == said.to_lowercase();
    let list = |rows: &[&(i64, String, String)]| rows.iter().take(40).map(|(id, _, path)| format!("{path} (id {id})")).collect::<Vec<_>>().join("; ");
    let hits: Vec<_> = all.iter().filter(|(_, name, path)| v.is_string() && (same(name) || same(path))).collect();
    match hits[..] {
        [one] => Ok(one.0),
        [] => match said.parse::<i64>().ok().and_then(|n| all.iter().find(|(id, ..)| *id == n)) {
            Some(one) => Ok(one.0),
            None if all.is_empty() => Err(tell(format!("There is no {what} to use yet. Add one first."))),
            None => Err(tell(format!("No {what} `{said}` can be used here. There are: {}", list(&all.iter().collect::<Vec<_>>())))),
        },
        _ => Err(tell(format!("More than one {what} is called `{said}`. Use the id: {}", list(&hits)))),
    }
}

fn project(base: &Base, v: &Value) -> Out<i64> {
    named("project", v, &base.projects.iter().map(|p| (p.id, p.name.clone(), p.name.clone())).collect::<Vec<_>>())
}

fn fund(base: &Base, v: &Value) -> Out<i64> {
    named("fund", v, &base.funds.iter().map(|f| (f.id, f.name.clone(), f.name.clone())).collect::<Vec<_>>())
}

fn account(base: &Base, v: &Value, fits: impl Fn(&Account) -> bool) -> Out<i64> {
    named("budget item", v, &base.accounts.iter().filter(|x| fits(x)).map(|x| (x.id, x.name.clone(), path(base, x.id))).collect::<Vec<_>>())
}

/// The filters of a reading call, as ids. A name that is not there is an error, not an empty answer.
fn filters(base: &Base, a: &Value) -> Out<(Option<i64>, Option<i64>, Option<i64>)> {
    let given = |k: &str| Some(&a[k]).filter(|v| !v.is_null() && *v != "" && *v != 0);
    Ok((
        given("project").map(|v| project(base, v)).transpose()?,
        given("account").map(|v| account(base, v, |_| true)).transpose()?,
        given("fund").map(|v| fund(base, v)).transpose()?,
    ))
}

fn year(base: &Base, a: &Value, project: i64) -> i64 {
    int(a, "year").unwrap_or_else(|| views::this_year(base, project))
}

/// What the assistant sent as the row the screen would send, over `old`.
fn row(base: &Base, kind: &str, sent: &Value, old: Value) -> Out<Value> {
    let mut to = old;
    let pays = kind == "spend" || kind == "order";
    for (k, v) in sent.as_object().into_iter().flatten().filter(|(_, v)| !v.is_null()) {
        let (k, v) = match k.as_str() {
            "project" => ("project", json!(project(base, v)?)),
            "account" => ("account", json!(account(base, v, |x| base.leaf(x.id) && (!pays || x.side == OUT))?)),
            "fund" => ("fund", json!(fund(base, v)?)),
            "parent" => ("parent", json!(account(base, v, |_| true)?)),
            "amount" => ("amount", json!(hundredths(v)?)),
            "start_month" => ("start", v.clone()),
            "move" => ("kind", json!(if v == true { "move" } else { "adjust" })),
            "lines" => ("lines", v.as_array().into_iter().flatten().map(|l| row(base, "change", l, json!({}))).collect::<Out<Value>>()?),
            k => (k, v.clone()),
        };
        to[k] = v;
    }
    Ok(to)
}

// ---------- reading ----------

fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

fn status(app: &App, c: &Connection, a: &Value) -> Rpc {
    let base = Base::load(c)?;
    let (project, account, fund) = filters(&base, a)?;
    let at = project.unwrap_or(0);
    let year = year(&base, a, at);
    let mut all = views::report(c, &json!({ "project": at, "year": year, "by": a["by"], "short": a["short_only"], "account": account, "fund": fund }))?;
    let waits = views::changes(c, "h.status = 'wait' AND (?1 IS NULL OR h.project = ?1) AND h.year = ?2", (project, year))?;
    let mine = |k: &Key| pays(&base, k) && account.is_none_or(|t| base.within(k.account, t)) && fund.is_none_or(|f| k.fund == f);
    let short: Vec<Value> = cells(c, project, year)?.iter().filter(|(k, v)| mine(k) && v.left() < 0).map(|(k, v)| json!({ "cell": cell_name(&base, k), "left": v.left() })).collect();
    let tidy = |r: &mut Value| {
        let rate = r["rate"].as_i64();
        if let Some(r) = r.as_object_mut() {
            r.retain(|k, v| !v.is_null() && !["key", "rate", "funds", "path"].contains(&k.as_str()));
            r.insert("spent_percent".into(), json!(rate.map(|v| v as f64 / 10.0)));
        }
    };
    let rows = all["rows"].as_array_mut().map(std::mem::take).unwrap_or_default();
    let n = rows.len();
    let rows: Vec<Value> = rows.into_iter().take(ROWS).map(|mut r| { tidy(&mut r); r }).collect();
    tidy(&mut all["total"]);
    let mut out = json!({ "year": year, "currency": views::currency(c, &app.lang())?, "total": all["total"], "rows": rows, "rows_left_out": n - rows.len(), "short_cells": short,
        "waiting": { "adds": all["wait"], "changes": waits.iter().take(MOST).map(|h| h.json(&base)).collect::<Vec<_>>(), "n": waits.len() } });
    out["waiting"]["adds"] = plain(all["wait"].as_i64().unwrap_or(0));
    shown(&base, &mut out);
    done(format!("{year}: budget {}, spent {}, ordered but not paid {}, left {}. {} short, {} changes waiting.", out["total"]["budget"], out["total"]["spent"], out["total"]["open"], out["total"]["left"], short.len(), waits.len()), out)
}

fn check(c: &Connection, a: &Value) -> Rpc {
    let base = Base::load(c)?;
    let k = Key { project: project(&base, &a["project"])?, account: account(&base, &a["account"], |x| base.leaf(x.id) && x.side == OUT)?, fund: fund(&base, &a["fund"])? };
    let (amount, year) = (hundredths(&a["amount"])?, year(&base, a, k.project));
    if amount < 0 {
        return Err(tell("`amount` must be 0 or more"));
    }
    let before = cells(c, Some(k.project), year)?.get(&k).copied().unwrap_or_default();
    let after = before.left() - amount;
    let (short, lines, rest) = advise::fill_plan(c, &base, k.project, year, k.account, k.fund, amount)?;
    let from: Vec<Value> = lines.iter().map(|(x, v)| json!({ "account": x, "amount": v })).collect();
    let mut out = json!({ "cell": cell_name(&base, &k), "year": year, "ok": after >= 0, "budget": before.budget(), "spent": before.spent, "open": before.open, "left_before": before.left(), "left_after": after });
    if short > 0 {
        (out["short_by"], out["could_move_from"], out["still_short"]) = (plain(short), json!(from), plain(rest));
    }
    shown(&base, &mut out);
    let said = if after >= 0 { format!("Yes. {} would be left in {}.", plain(after), out["cell"]) } else { format!("No. {} is short by {}.", out["cell"], plain(-after)) };
    done(said, out)
}

fn find(c: &Connection, a: &Value) -> Rpc {
    let base = Base::load(c)?;
    let (project, account, fund) = filters(&base, a)?;
    let (q, year, status) = (Query::new(&s(a, "q")), int(a, "year"), s(a, "status"));
    let cell = |k: &Key| account.is_none_or(|t| base.within(k.account, t)) && fund.is_none_or(|f| f == k.fund);
    let at = |p: i64, y: i64, st: &str| project.is_none_or(|x| x == p) && year.is_none_or(|x| x == y) && (status.is_empty() || status == st);
    let named = |rows: Vec<Value>| rows.into_iter().filter(|r| q.hits(&[r["name"].as_str().unwrap_or_default()], &[])).collect::<Vec<_>>();
    let rows = match s(a, "kind").as_str() {
        "spend" => views::spends(c, "1", [])?.iter().filter(|x| at(x.key.project, x.year, &status) && cell(&x.key) && q.hits(&[&x.what, &x.vendor, &x.no()], &[x.amount])).map(|x| x.json()).collect(),
        "order" => views::orders(c, "1", [])?.iter().filter(|x| at(x.key.project, x.year, x.shown()) && cell(&x.key) && q.hits(&[&x.what, &x.vendor, &x.no], &[x.amount])).map(|x| x.json()).collect(),
        "change" => {
            let fits = |h: &&views::Change| {
                let amounts: Vec<i64> = h.lines.iter().map(|l| l.amount).collect();
                let touches = h.lines.iter().any(|l| cell(&Key { project: h.project, account: l.account, fund: l.fund }));
                at(h.project, h.year, &h.status) && touches && q.hits(&[&h.title, &h.reason, &h.approve_note], &amounts)
            };
            let full = |h: &views::Change| {
                let mut v = h.json(&base);
                v["lines"] = h.lines.iter().map(|l| json!({ "account": l.account, "fund": l.fund, "amount": l.amount })).collect();
                v
            };
            views::changes(c, "1", [])?.iter().filter(fits).map(full).collect()
        }
        "project" => named(views::projects(c, &base)?),
        "fund" => named(views::funds(c, &base)?),
        "account" => {
            let mut rows = named(views::accounts(c, &base)?);
            rows.retain(|r| account.is_none_or(|t| r["id"].as_i64().is_some_and(|x| base.within(x, t))));
            rows.iter_mut().for_each(|r| r["path"] = json!(path(&base, r["id"].as_i64().unwrap_or(0))));
            rows
        }
        _ => return Err(tell(format!("`kind` must be one of: {}", KINDS.join(", ")))),
    };
    let (n, page) = (rows.len(), int(a, "page").unwrap_or(1).clamp(1, 1_000_000) as usize);
    let mut rows: Value = rows.into_iter().skip((page - 1) * MOST).take(MOST).collect();
    shown(&base, &mut rows);
    done(format!("{n} found."), json!({ "rows": rows, "n": n, "next_page": (page * MOST < n).then_some(page + 1) }))
}

// ---------- changing ----------

type Work = Box<dyn FnOnce(&Pen) -> Rpc>;

struct Plan {
    title: String,
    rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    stamp: String,
    work: Work,
}

fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

fn act(a: &Value) -> Out<&'static Act> {
    let name = s(a, "action");
    let act = ACTS.iter().find(|x| x.name == name).ok_or_else(|| tell(format!("`action` must be one of: {}", ACTS.map(|x| x.name).join(", "))))?;
    match act.needs.iter().find(|k| a[**k].is_null()) {
        Some(k) => Err(tell(format!("`{name}` needs `{k}`"))),
        None => Ok(act),
    }
}

fn ids(a: &Value) -> Out<BTreeSet<i64>> {
    let ids: BTreeSet<i64> = a["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
    if ids.is_empty() || ids.len() > MOST { Err(tell(format!("`ids` must hold 1 to {MOST} ids"))) } else { Ok(ids) }
}

fn there(c: &Connection, kind: &str, id: i64) -> Rpc {
    if !KINDS.contains(&kind) {
        return Err(tell(format!("`kind` must be one of: {}", KINDS.join(", "))));
    }
    views::one(c, kind, id)?.ok_or_else(|| tell(format!("There is no {kind} {id}. Nothing was changed.")))
}

/// What an action a person approves would do now. The card is in `lang`, the language the person reads.
fn plan(c: &Connection, act: &Act, a: &Value, texts: &Texts, lang: &str) -> Out<Plan> {
    let base = Base::load(c)?;
    let say = |key: &str, vars: &[(&str, String)]| texts.t(lang, key, vars);
    let money = |v: i64| amounts::show(v, lang);
    let from_to = |cell: String, before: i64, after: i64| say("card.from_to", &[("cell", cell), ("before", money(before)), ("after", money(after))]);
    let some = |mut lines: Vec<String>, most: usize| {
        let more = lines.len().saturating_sub(most);
        lines.truncate(most);
        if more > 0 {
            lines.push(say("card.more", &[("n", more.to_string())]));
        }
        if lines.is_empty() { say("card.none", &[]) } else { lines.join("\n") }
    };
    Ok(match act.name {
        "set_budget" => {
            let at = project(&base, &a["project"])?;
            let year = year(&base, a, at);
            let given: Vec<&Value> = a["cells"].as_array().into_iter().flatten().collect();
            if given.is_empty() || given.len() > CELLS {
                return Err(tell(format!("`cells` must hold 1 to {CELLS} cells")));
            }
            let all = cells(c, Some(at), year)?;
            let (mut set, mut lines, mut seen) = (vec![], vec![], BTreeSet::new());
            for x in given {
                let k = Key { project: at, account: account(&base, &x["account"], |x| base.leaf(x.id))?, fund: fund(&base, &x["fund"])? };
                if !seen.insert(k) {
                    return Err(tell(format!("{} is in `cells` twice", cell_name(&base, &k))));
                }
                let (now, to) = (all.get(&k).map_or(0, |v| v.base), hundredths(&x["amount"])?);
                let was = if x["was"].is_null() { now } else { hundredths(&x["was"])? };
                lines.push(from_to(cell_name(&base, &k), now, to));
                set.push(json!({ "account": k.account, "fund": k.fund, "amount": to, "was": was, "now": now }));
            }
            let args = json!({ "project": at, "year": year, "cells": set });
            let rows = vec![(say("top.year", &[]), year.to_string()), (say("card.cells", &[]), lines.join("\n"))];
            Plan { title: say("card.budget", &[]), rows, stamp: stamp(&args.to_string()), work: Box::new(move |pen| edit::budget_save(pen, &args)) }
        }
        "approve" | "unapprove" => {
            let approve = act.name == "approve";
            let h = views::change(c, id(a, "id").unwrap_or(0))?.ok_or_else(|| tell("There is no such change."))?;
            if h.ok() == approve {
                return Err(tell(if approve { "This change is approved already." } else { "This change is not approved." }));
            }
            let seen = views::detail(c, &base, &h)?;
            let (mut lines, mut shorts) = (vec![], vec![]);
            for l in seen["lines"].as_array().into_iter().flatten() {
                let n = |k: &str| l[k].as_i64().unwrap_or(0);
                let k = Key { project: h.project, account: n("account"), fund: n("fund") };
                let (from, to) = if approve { ("before", "after") } else { ("after", "before") };
                let ends = |of: &str| (n(&format!("{of}_{from}")), n(&format!("{of}_{to}")));
                let ((before, after), (left, less)) = (ends("budget"), ends("left"));
                lines.push(from_to(cell_name(&base, &k), before, after));
                if less < 0 && less < left {
                    shorts.push(format!("{}: {}", cell_name(&base, &k), money(less)));
                }
            }
            let day = if !approve { h.approved_on.clone() } else if a["day"].is_null() { dates::today() } else { s(a, "day") };
            let rows = vec![(say("card.title", &[]), h.title.clone()), (say("card.day", &[]), day.clone()), (say("card.cells", &[]), some(lines, CELLS)), (say("card.short", &[]), some(shorts, CELLS))];
            // The card names the cells that run short, so a yes to it is a yes to them.
            let args = json!({ "id": h.id, "rev": h.rev, "day": day, "note": s(a, "note"), "over_ok": true });
            let work: Work = if approve { Box::new(move |pen| edit::change_approve(pen, &args)) } else { Box::new(move |pen| edit::change_unapprove(pen, &args)) };
            Plan { title: say(if approve { "card.approve" } else { "card.unapprove" }, &[]), rows, stamp: stamp(&(seen.to_string(), day)), work }
        }
        "delete" => {
            let kind = s(a, "kind");
            let found = ids(a)?.into_iter().map(|x| there(c, &kind, x)).collect::<Out<Vec<Value>>>()?;
            let name = |r: &Value| match kind.as_str() {
                "spend" | "order" => format!("{} · {} · {}", s(r, "day"), s(r, "what"), money(int(r, "amount").unwrap_or(0))),
                "change" => s(r, "title"),
                "account" => path(&base, int(r, "id").unwrap_or(0)),
                _ => s(r, "name"),
            };
            let mut rows = vec![(say("card.count", &[]), found.len().to_string()), (say("card.which", &[]), some(found.iter().map(name).collect(), NAMED))];
            let mut under = 0;
            if kind == "project" {
                for r in &found {
                    under += edit::usage(c, "project", int(r, "id").unwrap_or(0))?.iter().filter_map(|u| u["n"].as_i64()).sum::<i64>();
                }
                rows.push((say("card.together", &[]), under.to_string()));
            }
            let args = json!({ "kind": kind, "ids": found.iter().map(|r| r["id"].clone()).collect::<Vec<_>>() });
            let title = say(if kind == "project" { "card.delete_project" } else { "card.delete" }, &[]);
            Plan { title, rows, stamp: stamp(&(json!(found).to_string(), under)), work: Box::new(move |pen| edit::delete(pen, &args)) }
        }
        _ => {
            let names: Vec<String> = base.projects.iter().filter(|p| p.sample).map(|p| p.name.clone()).collect();
            if names.is_empty() {
                return Err(tell("There is no sample to remove."));
            }
            let own = sample::own(c)?;
            let stamp = stamp(&(&names, own));
            let rows = vec![(say("card.which", &[]), some(names, NAMED)), (say("card.own", &[]), if own == 0 { say("card.none", &[]) } else { own.to_string() })];
            Plan { title: say("card.clear_sample", &[]), rows, stamp, work: Box::new(|pen| sample::clear(pen, &json!({ "force": true }))) }
        }
    })
}

fn add(app: &App, a: &Value) -> Rpc {
    let kind = s(a, "kind");
    if !KINDS.contains(&kind.as_str()) {
        return Err(tell(format!("`kind` must be one of: {}", KINDS.join(", "))));
    }
    let items = a["items"].as_array().filter(|x| (1..=MOST).contains(&x.len())).ok_or_else(|| tell(format!("`items` must hold 1 to {MOST} rows")))?;
    let e = app.env();
    let one = |pen: &Pen, item: &Value| -> Out<Value> {
        let base = Base::load(pen.c)?;
        let mut x = row(&base, &kind, item, json!({}))?;
        if x["day"].is_null() {
            x["day"] = json!(dates::today());
        }
        if kind == "change" && x["year"].is_null() {
            x["year"] = json!(views::this_year(&base, int(&x, "project").unwrap_or(0)));
        }
        x["over_ok"] = json!(true);
        save(pen, &kind, &x).map(|v| v["ids"][0].clone())
    };
    let out = app.write(|pen| {
        let mut years = BTreeSet::new();
        for x in items.iter().filter(|_| kind == "spend" || kind == "order") {
            let day = if x["day"].is_null() { json!(dates::today()) } else { x["day"].clone() };
            years.extend(edit::reach(pen.c, "spends", &json!({ "day": day, "order": x["order"] }))?);
        }
        edit::guarded(pen.c, years, flag(a, "allow_over"), || {
            let mut ids = vec![];
            for (n, x) in items.iter().enumerate() {
                ids.push(one(pen, x).map_err(|f| if f.0 == STOP { f } else { tell(format!("Nothing was saved. Item {}: {}", n + 1, worded(f, &e.texts, &e.lang).1)) })?);
            }
            Ok(json!({ "ids": ids }))
        })
    })?;
    answer(app, out, &format!("{} added.", items.len()))
}

fn save(pen: &Pen, kind: &str, x: &Value) -> Rpc {
    match kind {
        "spend" => edit::spend_save(pen, x),
        "order" => edit::order_save(pen, x),
        "change" => edit::change_save(pen, x),
        "project" => edit::project_save(pen, x),
        "account" => edit::account_save(pen, x),
        _ => edit::fund_save(pen, x),
    }
}

fn update(pen: &Pen, a: &Value) -> Rpc {
    let (kind, base) = (s(a, "kind"), Base::load(pen.c)?);
    let old = there(pen.c, &kind, id(a, "id").unwrap_or(0))?;
    let values = &a["values"];
    if values.as_object().is_none_or(|v| v.is_empty()) {
        return Err(tell("`values` must hold what to change"));
    }
    if id(&old, "order").is_some() && values["order"].is_null() && ["project", "account", "fund"].iter().any(|k| !values[*k].is_null()) {
        return Err(tell(format!("This payment pays order {}, so it stays in the order's project, item and fund. Change the order, or give `order`: 0 to take the payment off it.", old["order"])));
    }
    let mut x = row(&base, &kind, values, old)?;
    (x["rev"], x["over_ok"]) = (a["rev"].clone(), a["allow_over"].clone());
    save(pen, &kind, &x)
}

/// What a call that saved, or could not, tells the assistant.
fn answer(app: &App, out: Value, said: &str) -> Rpc {
    if out["stop"].is_null() {
        return done(said, out);
    }
    let base = Base::load(&app.db()?)?;
    let list = |key: &str| out["cells"].as_array().into_iter().flatten().map(|x| format!("{} ({})", s(x, "name"), plain(int(x, key).unwrap_or(0)))).collect::<Vec<_>>().join("; ");
    Err(tell(match s(&out, "stop").as_str() {
        "short" => {
            let cells: Vec<Value> = out["cells"].as_array().into_iter().flatten().map(|x| json!({ "cell": x["name"], "short_by": plain(-int(x, "left").unwrap_or(0)) })).collect();
            return done("Nothing was saved: the money left is not enough. Tell the person how much is short, and call again with `allow_over`: true only when they agree.", json!({ "saved": false, "short": cells }));
        }
        "negative" => format!("Nothing was saved. The budget would go below zero in: {}", list("amount")),
        "conflict" => {
            let mut now = out["now"].clone();
            shown(&base, &mut now);
            format!("Nothing was saved: the row changed since that `rev`. It is now: {now}")
        }
        "clash" => {
            let at = |x: &Value| base.account(int(x, "account").unwrap_or(0)).map_or("", |a| a.name.as_str()).to_string();
            let cells = out["cells"].as_array().into_iter().flatten().map(|x| format!("{} is {}", at(x), plain(int(x, "now").unwrap_or(0)))).collect::<Vec<_>>();
            format!("Nothing was saved: another amount is there than `was` says. {}", cells.join("; "))
        }
        "order_closed" => format!("Nothing was saved: order {} ({}) is closed or canceled. Ask the person, and call again with `reopen`: true to open it again.", out["order"]["id"], s(&out["order"], "what")),
        "carry" => format!("Nothing was saved: `{}` holds amounts, and they would move to the new item under it. Ask the person, and call again with `carry`: true.", s(&out, "name")),
        "used" => {
            let by = out["by"].as_array().into_iter().flatten().map(|x| format!("{} {}", x["n"], s(x, "what"))).collect::<Vec<_>>();
            format!("Nothing was deleted: it is in use ({}).", by.join(", "))
        }
        "stale" => "Nothing was taken back: something in it changed since, or it is too old.".into(),
        _ => "Nothing was saved: the row was deleted meanwhile.".into(),
    }))
}

/// The screen's error texts, for faults that carry only a key.
fn worded(f: Fault, texts: &Texts, lang: &str) -> Fault {
    if f.1.starts_with("error.") { Fault(f.0, texts.t(lang, &f.1, &[])) } else { f }
}

fn edit(app: &App, a: &Value, given: Option<&Value>, outside: bool) -> Rpc {
    let act = act(a)?;
    let e = app.env();
    if act.asks {
        if outside {
            return Err(tell(format!("`{}` works only in a conversation inside the app, where the user can approve it", act.name)));
        }
        let out = app.write(|pen| {
            let plan = plan(pen.c, act, a, &e.texts, &e.lang)?;
            if given != Some(&json!(plan.stamp)) {
                return Err(tell(if given.is_some() {
                    "What this would change is no longer what the user approved, so nothing was done. Call it again to show a new card."
                } else {
                    "This needs the user's approval on a card in the app. Nothing was done."
                }));
            }
            (plan.work)(pen)
        })?;
        return answer(app, out, "Done.");
    }
    let state = |to: &str| {
        app.write(|pen| {
            let now = there(pen.c, "order", id(a, "id").unwrap_or(0))?;
            edit::order_state(pen, &json!({ "id": now["id"], "rev": now["rev"], "to": to }))
        })
    };
    let out = match act.name {
        "update" => app.write(|pen| update(pen, a))?,
        "close_order" => state("closed")?,
        "cancel_order" => state("canceled")?,
        "reopen_order" => state("open")?,
        "undo" => app.tx(|c| journal::undo(c, &s(a, "batch")))?,
        "load_sample" => app.write(|pen| sample::load(pen, &e, &dates::today()))?,
        _ => {
            let c = app.db()?;
            let base = Base::load(&c)?;
            let at = filters(&base, &json!({ "project": a["project"] }))?.0.unwrap_or(0);
            let made = export::make(app, &json!({ "project": at, "year": year(&base, a, at), "by": a["by"], "spread": a["spread"], "text": a["text"] }))?;
            if outside {
                let paths: Vec<String> = made["files"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|f| e.data.join(f).to_string_lossy().into()).collect();
                return done("The file is made.", json!({ "paths": paths }));
            }
            return Ok(json!({ "summary": "The file is saved in Downloads.", "files": made["files"], "result": { "names": made["names"] } }));
        }
    };
    let said = match out["added"].as_bool() {
        Some(true) => "Sample projects added. They are made up.",
        Some(false) => "The sample is there already.",
        None => "Done.",
    };
    answer(app, out, said)
}

pub fn call(app: &App, name: &str, args: &Value, stamp: Option<&Value>, outside: bool) -> Rpc {
    let run = || match name {
        STATUS => status(app, &app.db()?, args),
        CHECK => check(&app.db()?, args),
        FIND => find(&app.db()?, args),
        ADD => add(app, args),
        EDIT => edit(app, args, stamp, outside),
        _ => Err(tell(format!("unknown tool: {name}"))),
    };
    let e = app.env();
    run().map_err(|f| worded(f, &e.texts, &e.lang))
}

/// What the person reads before allowing a call. The work is tried first and thrown away: nobody is asked about what cannot be done.
pub fn card(app: &App, name: &str, args: &Value, lang: &str) -> Rpc {
    if name != EDIT {
        return Err(tell(format!("unknown tool: {name}")));
    }
    let e = app.env();
    let made = || -> Rpc {
        let act = act(args)?;
        if !act.asks {
            return Err(tell(format!("`{}` needs no card", act.name)));
        }
        let mut c = app.db()?;
        let tx = c.transaction()?;
        let plan = plan(&tx, act, args, &e.texts, lang)?;
        let rows: Vec<Value> = plan.rows.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        let tried = match journal::write(&tx, plan.work) {
            Err(Fault(STOP, why)) => serde_json::from_str(&why).unwrap_or(Value::Null),
            out => out?,
        };
        drop(tx);
        answer(app, tried, "")?;
        Ok(json!({ "title": plan.title, "rows": rows, "stamp": plan.stamp }))
    };
    made().map_err(|f| worded(f, &e.texts, &e.lang))
}
