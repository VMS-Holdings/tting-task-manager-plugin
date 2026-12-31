//! What a calculated number is made of: the calculation, the lines in it, the lines left out and why, and the words of the material.
use crate::calc::{Calc, people, staff_out, tenths, thousands, weak};
use crate::catalog::{COUNTED, PARTNER_SUMS};
use crate::checks::{one, percent};
use crate::day;
use crate::store::{Book, Line};
use plugin_kit::rpc::{Out, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::db;

/// 1234567 → "1,234,567", with − below 0.
pub fn comma(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("−{out}") } else { out }
}
/// Lines whose numbers are written out in the sum before it is cut short.
const WRITTEN: usize = 12;

fn plus(ns: &[i64]) -> String {
    let sum: i64 = ns.iter().sum();
    let mut parts: Vec<String> = ns.iter().take(WRITTEN).map(|n| comma(*n)).collect();
    if ns.len() > WRITTEN {
        parts.push("…".into());
    }
    if parts.is_empty() { "0".into() } else { format!("{} = {}", parts.join(" + "), comma(sum)) }
}
fn person(l: &Line) -> Value {
    json!({ "line": l.id, "kind": "staff", "name": l.s("name") })
}

/// `{ key, unit, value, formula, used, left, sources }`. `unit`: won, people, times, percent (tenths), share (hundredths) or hours (tenths).
/// An entry of `used` and `left` has `line` and `kind` or `field`, with `name`, `date`, `n`, `text` or `why` (a key under `evidence.why`).
pub fn of(c: &Connection, b: &Book, key: &str) -> Out<Value> {
    let calc = Calc::new(b);
    let all = calc.json();
    let value = all.get(key).cloned().unwrap_or(Value::Null);
    let year = b.year();
    let parts: Vec<&str> = key.split('.').collect();
    let mut left: Vec<Value> = vec![];
    let field = |k: &str| json!({ "field": k, "n": b.n(k) });
    let shown = |k: &str| b.n(k).map_or_else(|| "?".into(), comma);
    let total = |k: &str| all[k].as_i64().map_or_else(|| "?".into(), comma);
    // Two or three values and a sign between them.
    let sum = |a: &str, sign: &str, z: &str| format!("{a} {sign} {z}");
    let share = |part: i64, whole: i64| format!("{} ÷ {} = {}%", comma(part), comma(whole), one(tenths(part, whole)));
    let (unit, formula, used): (&str, String, Vec<Value>) = match parts.as_slice() {
        ["meet", body, role] => {
            let id: i64 = body.parse().map_err(|_| user("error.no_evidence"))?;
            let mut list = calc.meetings(id);
            if matches!(*role, "count" | "first" | "second") {
                let half = |m: &Line| if m.date("date").is_some_and(|d| d < day::ymd(year, 7, 1)) { "first" } else { "second" };
                list.retain(|m| *role == "count" || half(m) == *role);
                let used = list.iter().map(|m| json!({ "line": m.id, "kind": "meeting", "date": m.s("date") })).collect();
                ("times", plus(&vec![1; list.len()]), used)
            } else if COUNTED.contains(role) {
                let mut used = vec![];
                let mut ns = vec![];
                for m in &list {
                    let who = |r: &str| m.data["people"].as_array().into_iter().flatten().filter(|p| p["role"] == r).map(|p| p["name"].as_str().unwrap_or_default().to_string()).collect::<Vec<_>>();
                    let names = who(role);
                    if !names.is_empty() {
                        ns.push(names.len() as i64);
                        used.push(json!({ "line": m.id, "kind": "meeting", "date": m.s("date"), "n": names.len(), "text": names.join(", ") }));
                    }
                    for r in ["skip", "ask"] {
                        left.extend(who(r).into_iter().map(|n| json!({ "line": m.id, "kind": "meeting", "date": m.s("date"), "name": n, "why": format!("role_{r}") })));
                    }
                }
                ("people", plus(&ns), used)
            } else {
                return Err(user("error.no_evidence"));
            }
        }
        ["staff", which @ ("weak" | "rest" | "all"), col] => {
            let list = calc.staff_of(which);
            left = b.of("staff").filter_map(|l| staff_out(l, year).map(|why| json!({ "line": l.id, "kind": "staff", "name": l.s("name"), "why": format!("staff_{why}") }))).collect();
            let on = |l: &&&Line| match *col {
                "paid" => matches!(l.s("social_job"), "jobs" | "experts"),
                "other" => l.s("other_support") == "yes",
                "own" => !matches!(l.s("social_job"), "jobs" | "experts") && l.s("other_support") != "yes",
                "wage" | "hours" => l.n(col).is_some(),
                _ => true,
            };
            let picked: Vec<&Line> = list.iter().filter(on).copied().collect();
            let used = picked.iter().map(|l| { let mut p = person(l); if matches!(*col, "wage" | "hours") { p["n"] = json!(l.n(col)); } p }).collect();
            match *col {
                "wage" | "hours" => {
                    left.extend(list.iter().filter(|l| l.n(col).is_none()).map(|l| json!({ "line": l.id, "kind": "staff", "name": l.s("name"), "why": "staff_empty" })));
                    let s: i64 = picked.iter().filter_map(|l| l.n(col)).sum();
                    let (unit, s, v) = if *col == "wage" { ("won", comma(s), value.as_i64().map_or("—".into(), comma)) } else { ("hours", one(Some(s)), one(value.as_i64())) };
                    (unit, format!("{s} ÷ {} = {v}", picked.len()), used)
                }
                "own" => {
                    let c = calc.crew(which);
                    let both = list.iter().filter(|l| matches!(l.s("social_job"), "jobs" | "experts") && l.s("other_support") == "yes").count() as i64;
                    ("people", format!("{} − ({} + {} − {both}) = {}", c.n, c.paid, c.other, c.own), used)
                }
                "n" | "paid" | "other" => ("people", comma(picked.len() as i64), used),
                _ => return Err(user("error.no_evidence")),
            }
        }
        ["staff", "ratio"] => {
            let list = calc.staff_of("weak");
            left = calc.staff_of("all").iter().filter(|l| !weak(l, year) && !matches!(l.s("group"), "none")).map(|l| json!({ "line": l.id, "kind": "staff", "name": l.s("name"), "why": if l.s("group").is_empty() { "group_open" } else { "group_later" } })).collect();
            ("percent", share(list.len() as i64, calc.staff().len() as i64), list.into_iter().map(person).collect())
        }
        ["staff", "local_ratio"] => {
            let list = calc.staff_of("weak");
            left = list.iter().filter(|l| l.data["local"] != true).map(|l| json!({ "line": l.id, "kind": "staff", "name": l.s("name"), "why": if l.data["local"].is_null() { "local_open" } else { "local_no" } })).collect();
            ("percent", share(calc.staff_local().0, calc.staff().len() as i64), list.into_iter().filter(|l| l.data["local"] == true).map(person).collect())
        }
        ["served", _] | ["served_all"] | ["served_weak"] | ["services", _] => {
            let (w, l, a) = calc.served_sums();
            let on = |who: &str| match key { "served_all" => true, "served_weak" | "services.ratio" | "services.local_ratio" => who != "none", _ => parts.get(1) == Some(&who) };
            let (mut used, mut ns) = (vec![], vec![]);
            for s in calc.services() {
                for t in s.data["targets"].as_array().into_iter().flatten().filter(|t| on(t["who"].as_str().unwrap_or_default())) {
                    let col = if key == "services.local_ratio" { "local" } else { "n" };
                    let n = people(s, t, col);
                    ns.push(n);
                    used.push(json!({ "line": s.id, "kind": "service", "name": s.s("name"), "who": t["who"], "n": n, "text": format!("{} × {} = {}", comma(t[col].as_i64().unwrap_or(0)), s.n("times").unwrap_or(1), comma(n)) }));
                }
            }
            left = b.of("service").filter(|s| !s.s("excluded").is_empty()).map(|s| json!({ "line": s.id, "kind": "service", "name": s.s("name"), "why": format!("service_{}", s.s("excluded")) })).collect();
            match key { "services.ratio" => ("percent", share(w, a), used), "services.local_ratio" => ("percent", share(l, a), used), _ => ("people", plus(&ns), used) }
        }
        ["finance", what] => {
            let row = |keys: &[&str]| keys.iter().map(|k| field(k)).collect::<Vec<_>>();
            let made = |k: &str| json!({ "calc": k, "n": all[k] });
            let end = value.as_i64().map_or_else(|| "?".into(), comma);
            match *what {
                "private" => ("won", format!("{} = {end}", sum(&shown("finance.sales"), "−", &shown("finance.public_sales"))), row(&["finance.sales", "finance.public_sales"])),
                "gross" => ("won", format!("{} = {end}", sum(&shown("finance.sales"), "−", &shown("finance.cogs"))), row(&["finance.sales", "finance.cogs"])),
                "operating" => ("won", format!("{} = {end}", sum(&total("finance.gross"), "−", &shown("finance.sga"))), vec![made("finance.gross"), field("finance.sga")]),
                "pretax" => ("won", format!("{} + {} − {} = {end}", total("finance.operating"), shown("finance.other_income"), shown("finance.other_cost")), vec![made("finance.operating"), field("finance.other_income"), field("finance.other_cost")]),
                "net" => ("won", format!("{} = {end}", sum(&total("finance.pretax"), "−", &shown("finance.tax"))), vec![made("finance.pretax"), field("finance.tax")]),
                "income" => ("won", format!("{} − {} = {end}", shown("finance.sales"), comma(b.n("finance.mixed_support").unwrap_or(0))), row(&["finance.sales", "finance.mixed_support"])),
                "labor_all" => {
                    let labor = if b.yes("finance.no_sheet") { "0".into() } else { shown("finance.labor") };
                    ("won", format!("{} + {labor} = {end}", shown("finance.staff_cost")), row(&["finance.staff_cost", "finance.labor"]))
                }
                "ratio" => ("percent", format!("{} ÷ {} = {}%", total("finance.income"), total("finance.labor_all"), one(value.as_i64())), vec![made("finance.income"), made("finance.labor_all")]),
                _ => return Err(user("error.no_evidence")),
            }
        }
        ["reinvest" | "plan" | "dividend", what] => {
            let lines = || b.of("reinvest").map(|l| json!({ "line": l.id, "kind": "reinvest", "code": l.s("kind"), "name": l.s("what"), "n": l.n("amount") })).collect::<Vec<_>>();
            let end = value.as_i64().map_or_else(|| "?".into(), comma);
            match (parts[0], *what) {
                ("reinvest", "sum") => ("won", plus(&b.of("reinvest").filter_map(|l| l.n("amount")).collect::<Vec<_>>()), lines()),
                ("reinvest", "profit") => ("won", format!("max(0, {} − {}) = {end}", shown("profit.prev_net"), shown("profit.prev_reserve")), vec![field("profit.prev_net"), field("profit.prev_reserve")]),
                ("reinvest", "base") => ("won", format!("{} × 2 ÷ 3 = {end}", total("reinvest.profit")), vec![field("profit.prev_net"), field("profit.prev_reserve")]),
                ("reinvest", "short") => {
                    let mut used = vec![json!({ "calc": "reinvest.base", "n": all["reinvest.base"] })];
                    used.extend(lines());
                    ("won", format!("max(0, {} − {}) = {end}", total("reinvest.base"), total("reinvest.sum")), used)
                }
                ("plan", "profit") => ("won", format!("max(0, {} − {}) = {end}", total("finance.net"), shown("profit.reserve")), vec![json!({ "calc": "finance.net", "n": all["finance.net"] }), field("profit.reserve")]),
                ("plan", "base") => ("won", format!("{} × 2 ÷ 3 = {end}", total("plan.profit")), vec![json!({ "calc": "plan.profit", "n": all["plan.profit"] })]),
                ("dividend", "limit") => ("won", format!("{} ÷ 3 = {end}", total("plan.profit")), vec![json!({ "calc": "plan.profit", "n": all["plan.profit"] })]),
                _ => return Err(user("error.no_evidence")),
            }
        }
        ["support", what] => {
            let on = |l: &&Line| match *what { "gov" | "priv" => l.s("kind").starts_with(what), _ => !matches!(l.s("kind"), "gov_fund" | "priv_finance") };
            let entry = |l: &Line| json!({ "line": l.id, "kind": "support", "code": l.s("kind"), "name": l.s("what"), "n": l.n("amount") });
            let lines: Vec<&Line> = b.of("support").filter(on).collect();
            let text = plus(&lines.iter().filter_map(|l| l.n("amount")).collect::<Vec<_>>());
            let used: Vec<Value> = lines.iter().map(|l| entry(l)).collect();
            match *what {
                "gov" | "priv" => ("won", text, used),
                "income" | "diff" => {
                    left = b.of("support").filter(|l| !on(l)).map(|l| { let mut e = entry(l); e["why"] = json!("support_loan"); e }).collect();
                    if *what == "income" { ("won", text, used) } else {
                        let mut with = vec![field("finance.other_income")];
                        with.extend(used);
                        ("won", format!("{} − {} = {}", shown("finance.other_income"), total("support.income"), total("support.diff")), with)
                    }
                }
                _ => return Err(user("error.no_evidence")),
            }
        }
        ["partners", col] if PARTNER_SUMS.contains(col) => {
            let lines: Vec<&Line> = b.of("partner").filter(|l| l.n(col).is_some()).collect();
            ("won", plus(&lines.iter().filter_map(|l| l.n(col)).collect::<Vec<_>>()), lines.iter().map(|l| json!({ "line": l.id, "kind": "partner", "name": l.s("name"), "n": l.n(col) })).collect())
        }
        ["owners", "sum"] => {
            let lines: Vec<&Line> = b.of("owner").collect();
            let text = format!("{} = {}%", lines.iter().take(WRITTEN).map(|l| percent(l.n("share").unwrap_or(0))).collect::<Vec<_>>().join(" + "), percent(calc.shares()));
            ("share", text, lines.iter().map(|l| json!({ "line": l.id, "kind": "owner", "name": l.s("name"), "n": l.n("share") })).collect())
        }
        ["local", "ratio"] => ("percent", format!("{} ÷ {} = {}%", shown("local.main"), shown("local.total"), one(value.as_i64())), vec![field("local.main"), field("local.total")]),
        _ => return Err(user("error.no_evidence")),
    };
    let sources = sources(c, b, &used)?;
    Ok(json!({ "key": key, "unit": unit, "value": value, "thousands": value.as_i64().filter(|_| unit == "won").map(thousands), "formula": formula, "used": used, "left": left, "sources": sources }))
}

/// The words of the materials the used lines and fields came from.
fn sources(c: &Connection, b: &Book, used: &[Value]) -> Out<Vec<Value>> {
    let mut out: Vec<Value> = vec![];
    for u in used {
        let (material, quote) = match (u["line"].as_i64(), u["field"].as_str()) {
            (Some(id), _) => b.lines.iter().find(|l| l.id == id).map_or((None, ""), |l| (l.material, l.quote.as_str())),
            (_, Some(k)) => b.fields.get(k).map_or((None, ""), |f| (f.material, f.quote.as_str())),
            _ => (None, ""),
        };
        let Some(id) = material else { continue };
        if out.len() < 20 && !out.iter().any(|s| s["material"] == id && s["quote"] == quote) {
            // `null`: the material was removed. What came from it stayed.
            let name: Option<String> = db::one(c, "SELECT name FROM materials WHERE id = ?1", [id], |r| r.get(0))?;
            out.push(json!({ "material": id, "name": name, "quote": quote }));
        }
    }
    Ok(out)
}
