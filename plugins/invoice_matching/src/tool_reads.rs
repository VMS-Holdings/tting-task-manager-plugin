//! The tools that only look. No bank account leaves here in full.
use crate::dates;
use crate::invoices;
use crate::model;
use crate::num;
use crate::say::Say;
use crate::tools::{ASK, BILLED, COSTS, DUE, EXPORT, INVOICES, MOST, MOST_LINES, ORDERS, OVERVIEW, RATE, SUPPLIERS};
use crate::words;
use crate::world;
use crate::{ask, costs, export, limits, list, orders, rates, suppliers};
use plugin_kit::App;
use plugin_kit::db::all;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::{done, tell};

const DUE_MOST: usize = 500;

pub fn run(app: &App, name: &str, args: &Value) -> Rpc {
    match name {
        OVERVIEW => overview(app),
        INVOICES if args["id"].is_i64() => invoice(app, args),
        INVOICES => list_invoices(app, args),
        ASK => {
            let lang = Some(s(args, "lang")).filter(|l| !l.is_empty()).unwrap_or_else(|| app.env().lang);
            done("Not sent. Give the text to the person.", ask::letter(app, args["id"].as_i64().unwrap_or_default(), &lang)?)
        }
        RATE => {
            let r = rates::rate(app, args)?;
            done(format!("{} on {}.", r["rate"].as_str().unwrap_or_default(), r["date"].as_str().unwrap_or_default()), r)
        }
        ORDERS => find_orders(app, args),
        COSTS => find_costs(app, args),
        SUPPLIERS => find_suppliers(app, args),
        EXPORT => {
            let r = export::write(app, args)?;
            done(format!("{} invoices written to {}.", r["n"], r["path"].as_str().unwrap_or_default()), r)
        }
        DUE => due_dates(app, args),
        BILLED => billed(app, args),
        _ => Err(tell(format!("unknown tool: {name}"))),
    }
}

fn offset(args: &Value) -> usize {
    args["offset"].as_u64().unwrap_or(0) as usize
}

fn overview(app: &App) -> Rpc {
    let c = app.db()?;
    let (state, limits) = (list::state(&c)?, limits::get(&c)?);
    let mut out = list::figures(&c, &list::rows(&c, dates::today())?)?;
    let suppliers = out["suppliers"].as_array().map_or(0, Vec::len);
    if let Some(all) = out["suppliers"].as_array_mut() {
        all.truncate(100);
    }
    out["suppliers_more"] = json!(suppliers > 100);
    out["today"] = state["today"].clone();
    out["ships"] = state["ships"].clone();
    out["limits"] = limits;
    let n = |k: &str| out["tiles"][k]["n"].as_u64().unwrap_or(0);
    let said = format!("{} new, {} on hold, {} rejected, {} approved. {} to look at, {} late.{}", n("new"), n("hold"), n("rejected"), n("approved"), n("look"), n("late"), if out["figures"] == "sample" { " Made-up sample." } else { "" });
    done(said, out)
}

fn list_invoices(app: &App, args: &Value) -> Rpc {
    let (c, env) = (app.db()?, app.env());
    let say = Say::new(&c, &env.texts, &env.lang)?;
    let base = world::limits(&c)?.base;
    let found = list::filtered(&c, args, &list::rows(&c, dates::today())?)?;
    let from = offset(args);
    let rows: Vec<Value> = found.iter().skip(from).take(MOST).map(|r| {
        let mut j = r.json(&base);
        j["why"] = json!(r.why().iter().map(|x| say.reason(x)).collect::<Vec<_>>());
        if let Some(j) = j.as_object_mut() {
            j.remove("first");
            j.remove("reasons");
        }
        j
    }).collect();
    done(format!("{} invoices, {} shown.", found.len(), rows.len()), json!({ "base": base, "invoices": rows, "count": found.len(), "more": found.len() > from.saturating_add(MOST) }))
}

/// The end of an account, enough to tell two apart.
fn masked(account: &str) -> Value {
    if account.is_empty() { Value::Null } else { json!(format!("…{}", words::tail(account))) }
}

fn invoice(app: &App, args: &Value) -> Rpc {
    let (c, env) = (app.db()?, app.env());
    let say = Say::new(&c, &env.texts, &env.lang)?;
    let v = model::get(&c, args["id"].as_i64().unwrap_or_default())?;
    let mut out = invoices::shown(&c, &v, None)?;
    let texts = |list: Vec<model::Reason>| list.iter().map(|r| say.reason(r)).collect::<Vec<_>>();
    let (_, f) = invoices::found(&c, &v)?;
    out["why"] = json!(texts(f.reasons.clone()));
    out["notes"] = json!(texts(v.notes.iter().chain(&f.notes).cloned().collect()));
    out["set"]["account"] = masked(&v.account);
    out["account"]["was"] = masked(f.account.was.as_deref().unwrap_or_default());
    for e in out["events"].as_array_mut().into_iter().flatten().filter(|e| e["field"] == "account" && e["what"] == "changed") {
        for k in ["was", "now"] {
            e[k] = masked(e[k].as_str().unwrap_or_default());
        }
    }
    if let Some(o) = out.as_object_mut() {
        for k in ["reasons", "prev", "next", "next_new", "origin", "checks"] {
            o.remove(k);
        }
    }
    let from = offset(args);
    let lines = out["lines"].as_array().cloned().unwrap_or_default();
    out["more"] = json!(lines.len() > from.saturating_add(MOST_LINES));
    out["lines"] = lines.into_iter().skip(from).take(MOST_LINES).collect();
    done(said(&c, &say, v.id)?, out)
}

/// One invoice in a sentence, for the answer of what changes it too.
pub fn said(c: &Connection, say: &Say, id: i64) -> Out<String> {
    let v = model::get(c, id)?;
    if !v.reading.is_empty() {
        return Ok(format!("Invoice {id}: reading is {}.", v.reading));
    }
    let why: Vec<String> = v.reasons.iter().map(|r| say.reason(r)).collect();
    let number = if v.number.is_empty() { "without a number" } else { &v.number };
    Ok(format!("Invoice {id} {number} ({}): state {}, result {}.{}{}", v.supplier, v.state, v.result, if why.is_empty() { "" } else { " " }, why.join(" ")))
}

fn find_orders(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let Some(id) = args["id"].as_i64() else {
        let out = orders::list(&c, args, MOST)?;
        return done(format!("{} orders.", out["count"]), out);
    };
    let mut out = orders::json(&c, id)?;
    let from = offset(args);
    let lines = out["lines"].as_array().cloned().unwrap_or_default();
    out["more"] = json!(lines.len() > from.saturating_add(MOST_LINES));
    out["lines"] = lines.into_iter().skip(from).take(MOST_LINES).collect();
    done(format!("Order {} with {} invoices.", out["number"].as_str().unwrap_or_default(), out["invoices"].as_array().map_or(0, Vec::len)), out)
}

fn find_costs(app: &App, args: &Value) -> Rpc {
    let (c, env) = (app.db()?, app.env());
    let say = Say::new(&c, &env.texts, &env.lang)?;
    let out = costs::list(&c, args, |k| say.kind(k))?;
    let rows: Vec<Value> = out["groups"].as_array().into_iter().flatten().flat_map(|g| g["rows"].as_array().cloned().unwrap_or_default()).collect();
    let own = all(&c, "SELECT key FROM kinds ORDER BY key", [], |r| r.get::<_, String>(0))?;
    let kinds: Vec<Value> = model::KINDS.iter().map(|k| (*k).to_string()).chain(own).map(|k| json!({ "key": k, "name": say.kind(&k) })).collect();
    let (n, from) = (rows.len(), offset(args));
    let shown: Vec<Value> = rows.into_iter().skip(from).take(MOST_LINES).collect();
    done(format!("{n} expected costs."), json!({ "base": out["base"], "costs": shown, "count": n, "more": n > from.saturating_add(MOST_LINES), "kinds": kinds }))
}

/// One supplier without the full numbers of its accounts.
pub fn supplier(c: &Connection, id: i64) -> Rpc {
    let mut out = suppliers::json(c, id)?;
    for a in out["accounts"].as_array_mut().into_iter().flatten() {
        a["account"] = masked(a["account"].as_str().unwrap_or_default());
    }
    Ok(out)
}

fn find_suppliers(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    if let Some(id) = args["id"].as_i64() {
        let out = supplier(&c, id)?;
        return done(format!("{}.", out["name"].as_str().unwrap_or_default()), out);
    }
    let rows = suppliers::list(&c, &s(args, "q"))?["rows"].as_array().cloned().unwrap_or_default();
    let (n, from) = (rows.len(), offset(args));
    done(format!("{n} suppliers."), json!({ "suppliers": rows.into_iter().skip(from).take(MOST).collect::<Vec<_>>(), "count": n, "more": n > from.saturating_add(MOST) }))
}

fn due_dates(app: &App, args: &Value) -> Rpc {
    let day = |k: &str| dates::of(&s(args, k)).ok_or_else(|| tell(format!("`{k}` must be a date like 2026-01-31.")));
    let (from, to) = (day("from")?, day("to")?);
    if to < from || (to - from).num_days() > 366 {
        return Err(tell("`to` must be the same day as `from` or later, at most 366 days."));
    }
    let sql = "SELECT i.id, i.number, coalesce(s.name, ''), i.due, i.total, i.currency, i.state FROM invoices i LEFT JOIN suppliers s ON s.id = i.supplier_id
               WHERE i.due BETWEEN ?1 AND ?2 AND i.state <> 'rejected' AND i.sample = 0 ORDER BY i.due, i.id LIMIT ?3";
    let mut rows = all(&app.db()?, sql, params![dates::iso(from), dates::iso(to), DUE_MOST as i64 + 1], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "number": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?, "date": r.get::<_, String>(3)?, "amount": r.get::<_, Option<i64>>(4)?, "currency": r.get::<_, String>(5)?, "state": r.get::<_, String>(6)? }))
    })?;
    let more = rows.len() > DUE_MOST;
    rows.truncate(DUE_MOST);
    done(format!("{} invoices are due.", rows.len()), json!({ "dates": rows, "more": more }))
}

fn billed(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let key = words::number_key(&s(args, "order"));
    if key.is_empty() {
        return Err(user("error.order_number"));
    }
    let mut out = vec![];
    for id in all(&c, "SELECT id FROM orders WHERE number_key = ?1 AND sample = 0 ORDER BY id", [key], |r| r.get::<_, i64>(0))? {
        let o = orders::get(&c, id)?;
        let every = world::earlier(&c, &o, i64::MAX, false)?;
        let approved = approved(&c, &o)?;
        let line = |(n, l): (usize, &model::OrderLine)| {
            let b = every.lines.get(&l.id).copied().unwrap_or_default();
            let yes = approved.iter().filter(|(on, _)| *on == l.id).try_fold(num::Dec::ZERO, |sum, (_, q)| sum.add(*q)).unwrap_or(num::Dec::ZERO);
            json!({ "line": n + 1, "part_no": l.part_no, "text": l.text, "unit": l.unit, "billed": b.qty.trim().to_string(), "amount": b.amount, "approved": yes.trim().to_string() })
        };
        out.push(json!({ "number": o.number, "supplier": o.supplier, "currency": o.currency, "lines": o.lines.iter().enumerate().map(line).collect::<Vec<_>>() }));
    }
    done(format!("{} orders with this number.", out.len()), json!({ "orders": out }))
}

/// Quantities of approved invoices by order line, in the unit of the order.
fn approved(c: &Connection, o: &model::Order) -> Out<Vec<(i64, num::Dec)>> {
    let mut out = vec![];
    for id in all(c, "SELECT id FROM invoices WHERE order_id = ?1 AND state = 'approved' AND sample = 0", [o.id], |r| r.get::<_, i64>(0))? {
        let v = model::get(c, id)?;
        for l in &v.lines {
            if let (Some(on), Some(q)) = (l.order_line, l.signed_qty(&v.currency))
                && o.line(on).is_some_and(|x| words::same_unit(&x.unit, &l.unit))
            {
                out.push((on, q));
            }
        }
    }
    Ok(out)
}
