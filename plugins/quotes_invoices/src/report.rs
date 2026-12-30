//! The money still to come in: by how late it is, by contact, a contact's statement, and whom to look after first.
use crate::app::Cx;
use crate::calc::{self, days};
use crate::db::{all, put_setting, setting};
use crate::docs::{self, Row, average_days, currencies, usual_late};
use crate::fmt::{self, decimals};
use crate::people;
use crate::rpc::{Out, Rpc, s, user};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

const BUCKETS: [&str; 5] = ["current", "b1", "b2", "b3", "b4"];

/// Which bucket an age in days falls in.
fn bucket(age: i64, span: i64) -> usize {
    if age <= 0 { 0 } else { ((age - 1) / span + 1).min(4) as usize }
}

struct Open {
    row: Row,
    age: i64,
    left: i128,
}

/// What was unpaid at the end of `day`.
fn open_on(rows: &[Row], day: &str, by_date: bool, currency: &str) -> Vec<Open> {
    let of = |r: &&Row| r.billed() && r.date.as_str() <= day && r.currency == currency && r.left(day) > 0;
    rows.iter().filter(of).map(|r| Open { row: r.clone(), age: days(if by_date { &r.date } else { &r.due }, day), left: r.left(day) }).collect()
}

fn sums(open: &[&Open], span: i64, digits: u32) -> Map<String, Value> {
    let mut by = [0i128; 5];
    open.iter().for_each(|o| by[bucket(o.age, span)] += o.left);
    let mut out: Map<String, Value> = BUCKETS.iter().zip(by).map(|(k, n)| (k.to_string(), json!(calc::text(n, digits)))).collect();
    out.insert("total".into(), json!(calc::text(by.iter().sum(), digits)));
    out
}

pub fn aging(x: &Cx, args: &Value) -> Rpc {
    let asked = s(args, "as_of");
    let day = if calc::date(&asked).is_some() && asked < x.today { asked } else { x.today.clone() };
    let span = if args["span"].as_i64() == Some(30) { 30 } else { 15 };
    let rows = docs::rows(x, "d.kind = 'invoice'", [])?;
    let (currency, currencies) = currencies(x, &rows, &day, &s(args, "currency"))?;
    let digits = decimals(&currency);
    let mut open = open_on(&rows, &day, s(args, "by") == "date", &currency);
    open.sort_by(|a, b| b.age.cmp(&a.age).then(a.row.id.cmp(&b.row.id)));
    let every: Vec<&Open> = open.iter().collect();

    let mut contacts: Vec<(Option<i64>, i128)> = vec![];
    for o in &open {
        match contacts.iter_mut().find(|c| c.0 == o.row.contact_id) {
            Some(c) => c.1 += o.left,
            None => contacts.push((o.row.contact_id, o.left)),
        }
    }
    contacts.sort_by_key(|c| -c.1);
    let contacts: Vec<Value> = contacts
        .iter()
        .map(|(id, _)| {
            let of: Vec<&Open> = open.iter().filter(|o| o.row.contact_id == *id).collect();
            let mut out = Map::from_iter([("contact_id".to_string(), json!(id)), ("contact".to_string(), json!(of[0].row.label()))]);
            out.extend(sums(&of, span, digits));
            Value::Object(out)
        })
        .collect();
    let groups: Vec<Value> = (0..5)
        .rev()
        .filter_map(|b| {
            let of: Vec<&Open> = open.iter().filter(|o| bucket(o.age, span) == b).collect();
            let rows: Vec<Value> = of
                .iter()
                .map(|o| {
                    let r = &o.row;
                    json!({ "id": r.id, "date": r.date, "due": r.due, "number": r.number, "state": r.state(&day), "days": r.late(&day), "contact": r.label(), "contact_id": r.contact_id,
                        "age": o.age.max(0), "total": r.money(r.total), "balance": r.money(o.left) })
                })
                .collect();
            let sum = |f: fn(&Open) -> i128| calc::text(of.iter().map(|o| f(o)).sum(), digits);
            (!of.is_empty()).then(|| json!({ "bucket": BUCKETS[b], "total": sum(|o| o.row.total), "balance": sum(|o| o.left), "rows": rows }))
        })
        .collect();
    Ok(json!({ "as_of": day, "currency": currency, "currencies": currencies, "contacts": contacts, "sum": sums(&every, span, digits), "groups": groups }))
}

pub fn home(x: &Cx, args: &Value) -> Rpc {
    let day = x.today.as_str();
    let mut rows = docs::rows(x, "true", [])?;
    let mut found = aging(x, &json!({ "currency": s(args, "currency") }))?;
    let mut buckets = found["sum"].take();
    let total = buckets.as_object_mut().and_then(|b| b.remove("total"));
    rows.sort_by(|a, b| (&b.date, b.id).cmp(&(&a.date, a.id)));
    let recent: Vec<Value> = rows.iter().take(5).map(|r| r.json(day)).collect();
    rows.retain(|r| r.unpaid(day) && r.due.as_str() >= day);
    rows.sort_by(|a, b| (&a.due, a.id).cmp(&(&b.due, b.id)));
    let soon: Vec<Value> = rows.iter().take(5).map(|r| r.json(day)).collect();
    Ok(json!({ "aging": { "currency": found["currency"], "currencies": found["currencies"], "total": total, "buckets": buckets }, "recent": recent, "soon": soon }))
}

// ---------- a contact's statement ----------
struct Entry {
    date: String,
    /// Of one day: what was billed, what was paid, what was given up.
    order: u8,
    row: usize,
    amount: i128,
}

pub fn statement(x: &Cx, args: &Value) -> Rpc {
    let id = args["contact_id"].as_i64().unwrap_or(0);
    if people::contact(x, id)?.is_none() {
        return Err(user("error.contact_gone"));
    }
    let (from, to) = (s(args, "from"), s(args, "to"));
    if calc::date(&from).is_none() || calc::date(&to).is_none() {
        return Err(user("bad.date"));
    }
    if to < from {
        return Err(user("bad.span"));
    }
    let mut rows = docs::rows(x, "d.kind = 'invoice' AND d.status = 'sent' AND d.contact_id = ?1", [id])?;
    let base = crate::settings::currency(x)?;
    let mut currencies: Vec<String> = vec![];
    for r in &rows {
        if !currencies.contains(&r.currency) {
            currencies.push(r.currency.clone());
        }
    }
    currencies.sort_by_key(|c| (*c != base, c.clone()));
    if currencies.is_empty() {
        currencies.push(base);
    }
    let asked = s(args, "currency");
    let currency = currencies.iter().find(|c| **c == asked).unwrap_or(&currencies[0]).clone();
    rows.retain(|r| r.currency == currency);
    let digits = decimals(&currency);
    let m = |n: i128| calc::text(n, digits);

    let mut all: Vec<Entry> = vec![];
    for (row, r) in rows.iter().enumerate() {
        all.push(Entry { date: r.date.clone(), order: 0, row, amount: r.total });
        all.extend(r.pays.iter().filter(|p| p.0 <= x.today).map(|p| Entry { date: p.0.clone(), order: 1, row, amount: -p.1 }));
        if r.writeoff > 0 {
            all.push(Entry { date: r.written_off_on().to_string(), order: 2, row, amount: -r.writeoff });
        }
    }
    all.sort_by(|a, b| (&a.date, a.order, rows[a.row].id).cmp(&(&b.date, b.order, rows[b.row].id)));
    let opening: i128 = all.iter().filter(|e| e.date < from).map(|e| e.amount).sum();
    all.retain(|e| e.date >= from && e.date <= to);
    let mut balance = opening;
    let lines: Vec<Value> = all
        .iter()
        .map(|e| {
            balance += e.amount;
            let what = ["invoice", "payment", "writeoff"][e.order as usize];
            json!({ "date": e.date, "what": what, "number": rows[e.row].number, "doc_id": rows[e.row].id,
                "charge": m(e.amount.max(0)), "credit": m((-e.amount).max(0)), "balance": m(balance) })
        })
        .collect();
    let sum = |order: u8| all.iter().filter(|e| e.order == order).map(|e| e.amount.abs()).sum::<i128>();
    Ok(json!({ "currency": currency, "currencies": currencies, "contact_id": id, "from": from, "to": to, "opening": m(opening), "rows": lines, "invoiced": m(sum(0)), "received": m(sum(1)),
        "written_off": m(sum(2)), "closing": m(balance) }))
}

// ---------- whom to look after first ----------
/// Customers with late invoices, each by the one that weighs most, and quotes about to run out. These are the facts; `words` puts them
/// in order and writes the reasons.
fn care_facts(x: &Cx) -> Out<Vec<Value>> {
    let day = x.today.as_str();
    let rows = docs::rows(x, "true", [])?;
    let half_year = calc::date(day).and_then(|d| d.checked_sub_months(chrono::Months::new(6))).map(|d| d.to_string()).unwrap_or_default();
    // Of each contact and currency: billed in the last half year and due by now, and what came in for it.
    let mut sums: HashMap<(Option<i64>, &str), (i128, i128)> = HashMap::new();
    for r in rows.iter().filter(|r| r.billed() && r.date >= half_year && r.due.as_str() < day) {
        let sum = sums.entry((r.contact_id, &r.currency)).or_default();
        sum.0 += r.total;
        sum.1 += r.paid(day);
    }
    // The heaviest late invoice of each contact and currency, how many there are, and all of their money.
    let mut late: Vec<(&Row, i64, i128)> = vec![];
    let weight = |r: &Row| i128::from(r.late(day)) * r.left(day);
    for r in rows.iter().filter(|r| r.state(day) == "overdue" && !r.quiet(day)) {
        match late.iter_mut().find(|l| (l.0.contact_id, &l.0.currency) == (r.contact_id, &r.currency)) {
            Some(l) => *l = (if weight(r) > weight(l.0) { r } else { l.0 }, l.1 + 1, l.2 + r.left(day)),
            None => late.push((r, 1, r.left(day))),
        }
    }
    let row = |r: &Row, key: &str, title: &str, amount: i128, act: &str| {
        json!({ "key": format!("{key}:{}", r.id), "doc_id": r.id, "contact_id": r.contact_id, "title": title, "amount": r.money(amount), "currency": r.currency, "act": act })
    };
    let mut out: Vec<Value> = vec![];
    for (r, count, open) in late {
        let mut fact = row(r, "doc", r.label(), open, "remind");
        fact["due"] = json!(r.due);
        fact["days"] = json!(r.late(day));
        fact["count"] = json!(count);
        fact["reminders"] = json!(r.reminders);
        if let Some(more) = usual_late(&rows, r.contact_id, day).map(|usual| r.late(day) - usual).filter(|n| *n > 0) {
            fact["usual_over"] = json!(more);
        }
        if let Some((billed, paid)) = sums.get(&(r.contact_id, r.currency.as_str())).filter(|(billed, paid)| paid * 10 < billed * 7) {
            fact["paid_share"] = json!((paid * 100 / billed) as i64);
        }
        out.push(fact);
    }
    // Someone who is not late but has paid little of what they were billed.
    let mut slow: Vec<&(Option<i64>, &str)> = sums.iter().filter(|(_, (billed, paid))| paid * 10 < billed * 7).map(|(k, _)| k).collect();
    slow.sort();
    for key in slow {
        let mut open: Vec<&Row> = rows.iter().filter(|r| (r.contact_id, r.currency.as_str()) == *key && r.unpaid(day)).collect();
        open.sort_by_key(|r| (&r.due, r.id));
        let Some(first) = open.first().filter(|_| open.iter().all(|r| r.state(day) != "overdue")) else { continue };
        let (billed, paid) = sums[key];
        let mut fact = row(first, "contact", first.label(), open.iter().map(|r| r.left(day)).sum(), "open");
        fact["key"] = json!(format!("contact:{}", first.contact_id.unwrap_or(0)));
        fact["paid_share"] = json!((paid * 100 / billed) as i64);
        out.push(fact);
    }
    for r in rows.iter().filter(|r| r.state(day) == "sent" && !r.invoice() && !r.due.is_empty() && days(day, &r.due) <= 3) {
        let mut fact = row(r, "quote", &r.number, r.total, "open");
        fact["expires_in"] = json!(days(day, &r.due));
        out.push(fact);
    }
    let hidden = setting(x.c, "care_hidden")?;
    if hidden["date"] == x.today.as_str() {
        out.retain(|v| !hidden["keys"].as_array().is_some_and(|k| k.contains(&v["key"])));
    }
    Ok(out)
}

/// What a line of the list says besides its reason. When it is another one than was thought about, the reason is old.
fn care_mark(fact: &Value) -> String {
    ["amount", "days", "count", "reminders", "expires_in", "paid_share"].iter().map(|k| fact[*k].to_string()).collect::<Vec<_>>().join("|")
}

/// What was thought today, with what is new since then put in by weight and with a ready reason; None when nothing was thought.
fn thought(x: &Cx, facts: &[Value]) -> Out<Option<Value>> {
    let kept = setting(x.c, "care")?;
    if kept["date"] != x.today.as_str() || kept["lang"] != x.env.lang.as_str() {
        return Ok(None);
    }
    let seen = |f: &Value| kept["seen"][s(f, "key")] == care_mark(f).as_str();
    let old: Vec<&Value> = kept["rows"].as_array().into_iter().flatten().filter(|r| facts.iter().any(|f| f["key"] == r["key"] && seen(f))).collect();
    let ready = crate::words::care_all(&x.env.texts, &x.env.lang, facts);
    let place = |key: &Value| ready.iter().position(|r| r["key"] == *key).unwrap_or(ready.len());
    let mut rows: Vec<Value> = old.iter().map(|r| (*r).clone()).collect();
    for fresh in ready.iter().filter(|r| !old.iter().any(|o| o["key"] == r["key"])) {
        let known = facts.iter().any(|f| f["key"] == fresh["key"] && seen(f));
        // One that was thought about and left out stays behind; a new one goes before what weighs less.
        let at = if known { None } else { rows.iter().position(|r| place(&r["key"]) > place(&fresh["key"])) };
        rows.insert(at.unwrap_or(rows.len()), fresh.clone());
    }
    rows.truncate(3);
    Ok(Some(json!({ "by": if old.is_empty() { json!("rules") } else { kept["by"].clone() }, "rows": rows })))
}

/// The facts to think about, or the answer that is there already.
pub fn care_before(x: &Cx, force: bool) -> Out<Result<Value, Vec<Value>>> {
    let facts = care_facts(x)?;
    if facts.is_empty() {
        return Ok(Ok(json!({ "by": "rules", "rows": [] })));
    }
    Ok(match thought(x, &facts)? {
        Some(found) if !force => Ok(found),
        _ => Err(facts),
    })
}

pub fn keep_care(x: &Cx, facts: &[Value], answer: &Value) -> Rpc {
    let seen: serde_json::Map<String, Value> = facts.iter().map(|f| (s(f, "key"), json!(care_mark(f)))).collect();
    put_setting(x.c, "care", &json!({ "date": x.today, "lang": x.env.lang, "by": answer["by"], "rows": answer["rows"], "seen": seen }))?;
    Ok(answer.clone())
}

pub fn care_list(x: &Cx, args: &Value) -> Rpc {
    Ok(match care_before(x, args["refresh"] == true)? {
        Ok(found) => found,
        Err(facts) => crate::words::care_ready(&x.env.texts, &x.env.lang, &facts),
    })
}

pub fn hide_care(x: &Cx, args: &Value) -> Rpc {
    let kept = setting(x.c, "care_hidden")?;
    let mut keys = if kept["date"] == x.today.as_str() { kept["keys"].as_array().cloned().unwrap_or_default() } else { vec![] };
    keys.push(args["key"].clone());
    put_setting(x.c, "care_hidden", &json!({ "date": x.today, "keys": keys }))?;
    Ok(json!({}))
}

// ---------- the notice of the day ----------
/// Once a day: how many invoices are late and what they add up to, in each currency. Made-up ones do not count.
pub fn notice(x: &Cx) -> Out<Option<Value>> {
    if setting(x.c, "noticed")? == x.today.as_str() || crate::settings::load(x)?["notify"] == false {
        return Ok(None);
    }
    put_setting(x.c, "noticed", &json!(x.today))?;
    let day = x.today.as_str();
    let mut late = docs::rows(x, "d.kind = 'invoice' AND d.status = 'sent' AND d.sample = 0", [])?;
    late.retain(|r| r.state(day) == "overdue" && !r.quiet(day));
    let mut sums: Vec<(String, i128)> = vec![];
    for r in &late {
        match sums.iter_mut().find(|c| c.0 == r.currency) {
            Some(c) => c.1 += r.left(day),
            None => sums.push((r.currency.clone(), r.left(day))),
        }
    }
    let written: Vec<String> = sums.iter().map(|(c, n)| fmt::money(&x.env.lang, c, &calc::text(*n, decimals(c)))).collect();
    Ok((!late.is_empty()).then(|| json!({ "n": late.len(), "amount": written.join(", ") })))
}

/// Unpaid money for the assistant: the sums, the usual wait, and both lists.
pub fn unpaid(x: &Cx, args: &Value) -> Rpc {
    let mut out = aging(x, args)?;
    let rows = docs::rows(x, "d.kind = 'invoice'", [])?;
    out["average_days_to_be_paid"] = json!(average_days(&rows, &x.today));
    out["look_after"] = care_list(x, &json!({}))?["rows"].take();
    Ok(out)
}

/// The client, the day and the amount of a payment.
type Paid = (i64, String, String);

/// Facts about open invoices, and payments already written down, to match a bank statement with.
pub fn for_bank(x: &Cx) -> Out<(Vec<crate::bank::Open>, Vec<Paid>)> {
    let names = all(x.c, "SELECT id, name, company FROM contacts", [], |r| Ok((r.get::<_, i64>(0)?, vec![r.get::<_, String>(1)?, r.get::<_, String>(2)?])))?;
    let open = docs::rows(x, "d.kind = 'invoice' AND d.status = 'sent'", [])?
        .into_iter()
        .filter(|r| r.room() > 0)
        .map(|r| crate::bank::Open {
            doc_id: r.id,
            contact_id: r.contact_id.unwrap_or(0),
            names: names.iter().find(|n| Some(n.0) == r.contact_id).map(|n| n.1.iter().filter(|n| !n.is_empty()).cloned().collect()).unwrap_or_default(),
            balance: r.money(r.room()),
            number: r.number,
            currency: r.currency,
            due: r.due,
        })
        .collect();
    let paid = all(x.c, "SELECT coalesce(d.contact_id, 0), p.date, p.amount FROM payments p JOIN docs d ON d.id = p.doc_id", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    Ok((open, paid))
}
