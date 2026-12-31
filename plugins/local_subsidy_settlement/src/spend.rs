//! The books: spendings, what was cancelled of them, and which bank line paid for or brought back each one.
use crate::bank;
use crate::lines;
use crate::money::{A, add, sub, sum};
use crate::store::{self, Book, Line, Spending, bad, conflict, date, funds, given, gone, int, list, refuse_at, text, tr};
use crate::undo::{Keep, new_id};
use plugin_kit::Env;
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, s};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use std::collections::{BTreeSet, HashSet};

pub const TEXT: usize = 300;
pub const PARTY: usize = 200;
const PARTS: usize = 500;
const PICK: usize = 100;
const UNPAID: usize = 500;

pub fn insert(c: &Connection, x: &Spending) -> Out<()> {
    let sql = "INSERT INTO spendings (id, project, line, date, text, party, pay, number, category, a1, a2, a3, d1, d2, d3, opinion) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)";
    let (a, d) = (x.amount, x.denied);
    c.prepare_cached(sql)?.execute((x.id, x.project, x.line, &x.date, &x.text, &x.party, &x.pay, &x.number, x.category, a[0], a[1], a[2], d[0], d[1], d[2], &x.opinion))?;
    Ok(())
}

fn update(c: &Connection, x: &Spending) -> Out<()> {
    let sql = "UPDATE spendings SET line = ?1, date = ?2, text = ?3, party = ?4, pay = ?5, number = ?6, category = ?7, a1 = ?8, a2 = ?9, a3 = ?10, d1 = ?11, d2 = ?12, d3 = ?13, opinion = ?14 WHERE id = ?15";
    let (a, d) = (x.amount, x.denied);
    c.prepare_cached(sql)?.execute((x.line, &x.date, &x.text, &x.party, &x.pay, &x.number, x.category, a[0], a[1], a[2], d[0], d[1], d[2], &x.opinion, x.id))?;
    Ok(())
}

/// What the screen read of a spending, to put beside what it was about to save.
fn now(c: &Connection, project: i64, id: i64) -> Out<Value> {
    let b = Book::load(c, project)?;
    b.spending(id).map(|n| lines::spending(&b, n)).ok_or_else(gone)
}

fn read(c: &Connection, a: &Value, id: &str, rev: &str) -> Out<Spending> {
    let x = store::spending(c, int(a, id)?)?;
    if a[rev].as_i64() == Some(x.rev) { Ok(x) } else { Err(conflict(now(c, x.project, x.id)?)) }
}

fn read_line(c: &Connection, env: &Env, a: &Value) -> Out<(i64, Line)> {
    let (project, l) = store::line(c, int(a, "line")?)?;
    if a["line_rev"].as_i64() == Some(l.rev) { Ok((project, l)) } else { Err(conflict(lines::now(c, env, project, &l.id.to_string())?)) }
}

fn over(field: &str, amount: i64) -> plugin_kit::rpc::Fault {
    refuse_at(field, "error.over_spending", json!({ "amount": amount }))
}

/// What was cancelled and what was not accepted must fit into the amount, each fund by itself.
fn must_hold(c: &Connection, id: i64, field: &str) -> Out<()> {
    let x = store::spending(c, id)?;
    let net = sub(x.amount, store::cancelled(&store::cancels_by(c, "spending", id)?));
    match sub(x.denied, net).into_iter().chain(sub([0; 3], net)).max() {
        Some(most) if most > 0 => Err(over(field, most)),
        _ => Ok(()),
    }
}

/// Takes a spending out of the books with what was cancelled of it.
fn drop_one(c: &Connection, keep: &mut Keep, id: i64) -> Out<()> {
    for k in store::cancels_by(c, "spending", id)? {
        if let Some(l) = k.line {
            keep.touch("lines", l)?;
        }
        keep.delete("cancels", k.id)?;
    }
    keep.delete("spendings", id)
}

pub fn save(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let project = store::project(c, int(a, "project")?)?.id;
    let parts = list(a, "parts");
    if parts.is_empty() || parts.len() > PARTS {
        return Err(bad("parts"));
    }
    let line = given(a, "line").map(|_| read_line(c, env, a)).transpose()?;
    if let Some((of, l)) = &line {
        if *of != project {
            return Err(gone());
        }
        bank::must_fit("spend", l.money_in > 0)?;
    } else if parts.len() != 1 {
        return Err(bad("parts"));
    }
    let l = line.as_ref().map(|x| &x.1);
    let categories: HashSet<i64> = store::categories(c, project)?.iter().map(|k| k.id).collect();
    let (mut new, mut seen) = (vec![], HashSet::new());
    for part in parts {
        let old = given(part, "id").map(|_| read(c, part, "id", "rev")).transpose()?;
        if let Some(x) = &old
            && (x.project != project || !seen.insert(x.id) || l.is_some_and(|l| x.line.is_some_and(|on| on != l.id)))
        {
            return Err(bad("parts"));
        }
        let amount = funds(&part["amount"], "amount")?;
        if sum(&amount) == 0 {
            return Err(refuse_at("amount", "error.no_amount", json!({})));
        }
        let category = part["category"].as_i64().filter(|k| categories.contains(k)).ok_or_else(|| refuse_at("category", "error.no_category", json!({})))?;
        let on = match (given(part, "date"), &old, l) {
            (Some(_), ..) => date(part, "date")?,
            (None, Some(x), _) => x.date.clone(),
            (None, None, Some(l)) => l.date.clone(),
            _ => date(part, "date")?,
        };
        let pay = match given(part, "pay") {
            None => old.as_ref().map_or("transfer", |x| &x.pay),
            Some(p) => p.as_str().filter(|p| ["card", "transfer", "other"].contains(p)).ok_or_else(|| bad("pay"))?,
        };
        let word = |k: &str, most: usize, was: Option<&String>| Ok::<_, plugin_kit::rpc::Fault>(text(part, k, most)?.or(was.cloned()).unwrap_or_default());
        new.push((
            old.is_none(),
            Spending {
                id: old.as_ref().map_or(0, |x| x.id),
                rev: 1,
                project,
                line: l.map(|l| l.id).or(old.as_ref().and_then(|x| x.line)),
                date: on,
                text: word("text", TEXT, old.as_ref().map(|x| &x.text))?,
                party: word("party", PARTY, old.as_ref().map(|x| &x.party))?,
                pay: pay.to_string(),
                number: word("number", 100, old.as_ref().map(|x| &x.number))?,
                category,
                amount,
                denied: given(part, "denied").map(|v| funds(v, "denied")).transpose()?.or(old.as_ref().map(|x| x.denied)).unwrap_or([0; 3]),
                opinion: word("opinion", 1000, old.as_ref().map(|x| &x.opinion))?,
            },
        ));
    }
    if let Some(l) = l {
        let off = new.iter().map(|(_, x)| sum(&x.amount)).sum::<i64>() - l.money_out;
        if off != 0 {
            return Err(refuse_at("amount", "error.sum_line", json!({ "amount": off.abs() })));
        }
    }
    let mut keep = Keep::new(c, Some(project));
    if let Some(l) = l {
        keep.touch("lines", l.id)?;
        c.execute("UPDATE lines SET kind = 'spend', guess = NULL WHERE id = ?1", [l.id])?;
        for x in store::spendings_of(c, l.id)?.iter().filter(|x| !seen.contains(&x.id)) {
            drop_one(c, &mut keep, x.id)?;
        }
    }
    let mut ids = vec![];
    for (fresh, mut x) in new {
        if fresh {
            x.id = new_id(c, "spendings")?;
            insert(c, &x)?;
            keep.added("spendings", x.id);
        } else {
            keep.touch("spendings", x.id)?;
            update(c, &x)?;
        }
        must_hold(c, x.id, "amount")?;
        // Changed by itself while a bank line pays for it.
        if let (None, Some(on)) = (l, x.line) {
            let (_, paid) = store::line(c, on)?;
            let more = store::spendings_of(c, on)?.iter().map(|x| sum(&x.amount)).sum::<i64>() - paid.money_out;
            if more > 0 {
                return Err(refuse_at("amount", "error.over_line", json!({ "amount": more })));
            }
            keep.touch("lines", on)?;
        }
        ids.push(x.id);
    }
    db::bump(c)?;
    let b = Book::load(c, project)?;
    let used: BTreeSet<usize> = ids.iter().filter_map(|id| b.category(b.spendings[b.spending(*id)?].category)).collect();
    let over: Vec<Value> = used.into_iter().filter(|k| b.over(*k) > 0).map(|k| json!({ "name": b.categories[k].name, "amount": b.over(k) })).collect();
    Ok(json!({ "ok": true, "ids": ids, "undo": keep.done()?, "over": over }))
}

pub fn link(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let (project, l) = read_line(c, env, a)?;
    bank::must_fit("spend", l.money_in > 0)?;
    let (mut chosen, mut seen) = (vec![], HashSet::new());
    for x in list(a, "spendings") {
        let x = read(c, x, "id", "rev")?;
        if x.project != project {
            return Err(gone());
        }
        // Paid by another line since it was offered.
        if x.line.is_some_and(|on| on != l.id) {
            return Err(conflict(now(c, project, x.id)?));
        }
        if seen.insert(x.id) {
            chosen.push(x);
        }
    }
    let off = chosen.iter().map(|x| sum(&x.amount)).sum::<i64>() - l.money_out;
    if off != 0 {
        return Err(refuse_at("spendings", "error.sum_line", json!({ "amount": off.abs() })));
    }
    let mut keep = Keep::new(c, Some(project));
    keep.touch("lines", l.id)?;
    c.execute("UPDATE lines SET kind = 'spend', guess = NULL WHERE id = ?1", [l.id])?;
    for x in store::spendings_of(c, l.id)?.iter().filter(|x| !seen.contains(&x.id)) {
        keep.touch("spendings", x.id)?;
        c.execute("UPDATE spendings SET line = NULL WHERE id = ?1", [x.id])?;
    }
    for x in &chosen {
        keep.touch("spendings", x.id)?;
        c.execute("UPDATE spendings SET line = ?1 WHERE id = ?2", (l.id, x.id))?;
    }
    db::bump(c)?;
    Ok(json!({ "ok": true, "undo": keep.done()? }))
}

pub fn unlink(c: &Connection, _: &Env, a: &Value) -> Rpc {
    let x = read(c, a, "id", "rev")?;
    let mut keep = Keep::new(c, Some(x.project));
    keep.touch("spendings", x.id)?;
    c.execute("UPDATE spendings SET line = NULL WHERE id = ?1", [x.id])?;
    if let Some(l) = x.line {
        keep.touch("lines", l)?;
    }
    db::bump(c)?;
    Ok(json!({ "ok": true, "undo": keep.done()? }))
}

pub fn delete(c: &Connection, _: &Env, a: &Value) -> Rpc {
    let x = read(c, a, "id", "rev")?;
    let mut keep = Keep::new(c, Some(x.project));
    if let Some(l) = x.line {
        keep.touch("lines", l)?;
    }
    drop_one(c, &mut keep, x.id)?;
    db::bump(c)?;
    Ok(json!({ "ok": true, "undo": keep.done()? }))
}

// ---------- cancels ----------

fn put_cancel(c: &Connection, keep: &mut Keep, id: Option<i64>, spending: i64, line: Option<i64>, on: &str, amount: A) -> Out<i64> {
    let id = match id {
        Some(id) => {
            keep.touch("cancels", id)?;
            c.execute("UPDATE cancels SET spending = ?1, line = ?2, date = ?3, a1 = ?4, a2 = ?5, a3 = ?6 WHERE id = ?7", (spending, line, on, amount[0], amount[1], amount[2], id))?;
            id
        }
        None => {
            let id = new_id(c, "cancels")?;
            c.execute("INSERT INTO cancels (id, spending, line, date, a1, a2, a3) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)", (id, spending, line, on, amount[0], amount[1], amount[2]))?;
            keep.added("cancels", id);
            id
        }
    };
    keep.touch("spendings", spending)?;
    Ok(id)
}

fn read_cancel(c: &Connection, a: &Value) -> Out<store::Cancel> {
    let k = store::cancel(c, int(a, "id")?)?;
    if a["rev"].as_i64() == Some(k.rev) {
        return Ok(k);
    }
    let x = store::spending(c, k.spending)?;
    let at = now(c, x.project, x.id)?;
    Err(conflict(list(&at, "cancels").iter().find(|y| y["id"] == k.id).cloned().unwrap_or(at)))
}

fn some(v: &Value) -> Out<A> {
    let amount = funds(v, "amount")?;
    if sum(&amount) == 0 { Err(refuse_at("amount", "error.no_amount", json!({}))) } else { Ok(amount) }
}

/// Which spendings a line brought back: replaces all of its cancels.
pub fn refund(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let (project, l) = read_line(c, env, a)?;
    bank::must_fit("refund", l.money_in > 0)?;
    let parts = list(a, "parts");
    if parts.len() > PARTS {
        return Err(bad("parts"));
    }
    let mut keep = Keep::new(c, Some(project));
    keep.touch("lines", l.id)?;
    c.execute("UPDATE lines SET kind = 'refund', guess = NULL WHERE id = ?1", [l.id])?;
    let olds = parts.iter().map(|x| given(x, "id").map(|_| read_cancel(c, x)).transpose()).collect::<Out<Vec<_>>>()?;
    let stay: HashSet<i64> = olds.iter().flatten().map(|k| k.id).collect();
    if olds.iter().flatten().any(|k| k.line.is_some_and(|on| on != l.id)) || stay.len() < olds.iter().flatten().count() {
        return Err(bad("parts"));
    }
    for k in store::cancels_by(c, "line", l.id)?.iter().filter(|k| !stay.contains(&k.id)) {
        keep.delete("cancels", k.id)?;
        keep.touch("spendings", k.spending)?;
    }
    let (mut total, mut touched) = (0, BTreeSet::new());
    for (part, old) in parts.iter().zip(&olds) {
        let x = store::spending(c, int(part, "spending")?)?;
        if x.project != project {
            return Err(gone());
        }
        let amount = some(&part["amount"])?;
        total += sum(&amount);
        if let Some(k) = old.as_ref().filter(|k| k.spending != x.id) {
            keep.touch("spendings", k.spending)?;
        }
        put_cancel(c, &mut keep, old.as_ref().map(|k| k.id), x.id, Some(l.id), &l.date, amount)?;
        touched.insert(x.id);
    }
    if total > l.money_in {
        return Err(refuse_at("amount", "error.over_line", json!({ "amount": total - l.money_in })));
    }
    for id in touched {
        must_hold(c, id, "amount")?;
    }
    db::bump(c)?;
    Ok(json!({ "ok": true, "left": l.money_in - total, "undo": keep.done()? }))
}

pub fn cancel(c: &Connection, _: &Env, a: &Value) -> Rpc {
    let old = given(a, "id").map(|_| read_cancel(c, a)).transpose()?;
    let x = read(c, a, "spending", "spending_rev")?;
    if old.as_ref().is_some_and(|k| k.spending != x.id) {
        return Err(bad("spending"));
    }
    let (on, amount) = (date(a, "date")?, some(&a["amount"])?);
    let mut keep = Keep::new(c, Some(x.project));
    let line = old.as_ref().and_then(|k| k.line);
    let id = put_cancel(c, &mut keep, old.map(|k| k.id), x.id, line, &on, amount)?;
    must_hold(c, x.id, "amount")?;
    if let Some(l) = line {
        let more = sum(&store::cancelled(&store::cancels_by(c, "line", l)?)) - store::line(c, l)?.1.money_in;
        if more > 0 {
            return Err(refuse_at("amount", "error.over_line", json!({ "amount": more })));
        }
        keep.touch("lines", l)?;
    }
    db::bump(c)?;
    Ok(json!({ "ok": true, "id": id, "undo": keep.done()? }))
}

pub fn delete_cancel(c: &Connection, _: &Env, a: &Value) -> Rpc {
    let k = read_cancel(c, a)?;
    let mut keep = Keep::new(c, Some(store::spending(c, k.spending)?.project));
    keep.delete("cancels", k.id)?;
    keep.touch("spendings", k.spending)?;
    if let Some(l) = k.line {
        keep.touch("lines", l)?;
    }
    db::bump(c)?;
    Ok(json!({ "ok": true, "undo": keep.done()? }))
}

pub fn deny(c: &Connection, _: &Env, a: &Value) -> Rpc {
    let x = read(c, a, "spending", "rev")?;
    let d = funds(&a["amount"], "amount")?;
    let opinion = text(a, "opinion", 1000)?.unwrap_or_default();
    c.execute("UPDATE spendings SET d1 = ?1, d2 = ?2, d3 = ?3, opinion = ?4, rev = rev + 1 WHERE id = ?5", (d[0], d[1], d[2], opinion, x.id))?;
    must_hold(c, x.id, "amount")?;
    db::bump(c)?;
    Ok(json!({ "ok": true }))
}

// ---------- choosing ----------

fn has(x: &Spending, category: &str, q: &str) -> bool {
    q.is_empty() || [x.text.as_str(), &x.party, &x.number, category].iter().any(|t| t.to_lowercase().contains(q))
}

/// Spendings of which something is left to cancel, the latest first.
pub fn to_cancel(c: &Connection, _: &Env, a: &Value) -> Rpc {
    let b = Book::load(c, int(a, "project")?)?;
    let (q, before) = (s(a, "q").trim().to_lowercase(), s(a, "before"));
    let fits = |n: &usize| {
        let x = &b.spendings[*n];
        b.net(*n) != [0; 3] && (before.is_empty() || x.date <= before) && has(x, b.category_name(x.category), &q)
    };
    let items: Vec<Value> = (0..b.spendings.len()).rev().filter(fits).take(PICK).map(|n| lines::spending(&b, n)).collect();
    Ok(json!({ "items": items }))
}

pub fn unpaid(c: &Connection, _: &Env, a: &Value) -> Rpc {
    let b = Book::load(c, int(a, "project")?)?;
    let q = s(a, "q").trim().to_lowercase();
    let fits = |n: &usize| b.spendings[*n].line.is_none() && has(&b.spendings[*n], b.category_name(b.spendings[*n].category), &q);
    let items: Vec<Value> = (0..b.spendings.len()).filter(fits).take(UNPAID).map(|n| lines::spending(&b, n)).collect();
    Ok(json!({ "items": items }))
}

/// For the assistant: every spending that fits, a page at a time.
pub fn find(c: &Connection, a: &Value) -> Rpc {
    let b = Book::load(c, int(a, "project")?)?;
    let (q, from, to) = (s(a, "q").trim().to_lowercase(), s(a, "from"), s(a, "to"));
    let show = a["show"].as_str().unwrap_or("all");
    let fits = |n: &usize| {
        let x = &b.spendings[*n];
        let shown = match show {
            "unpaid" => x.line.is_none(),
            "cancelled" => b.cancelled[*n] != [0; 3],
            "denied" => x.denied != [0; 3],
            _ => true,
        };
        shown && a["category"].as_i64().is_none_or(|k| k == x.category) && (from.is_empty() || x.date >= from) && (to.is_empty() || x.date <= to) && has(x, b.category_name(x.category), &q)
    };
    let found: Vec<usize> = (0..b.spendings.len()).filter(fits).collect();
    let offset = a["offset"].as_u64().unwrap_or(0) as usize;
    let rows: Vec<Value> = found.iter().skip(offset).take(lines::PAGE).map(|n| lines::spending(&b, *n)).collect();
    let net = found.iter().fold([0; 3], |a, n| add(a, b.net(*n)));
    let end = offset.saturating_add(rows.len());
    Ok(json!({ "spendings": rows, "total": found.len(), "net": net, "next_offset": (end < found.len()).then_some(end) }))
}

// ---------- which spending a line belongs to ----------

pub struct Match {
    /// By their place in the book.
    pub spendings: Vec<usize>,
    pub why: String,
}

fn plain(t: &str) -> String {
    t.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

fn days(a: &str, b: &str) -> i64 {
    store::day(a).zip(store::day(b)).map_or(i64::MAX, |(a, b)| (a - b).num_days().abs())
}

/// What a line may belong to at all: for a refund what was spent before and is not smaller, for a payment what is not paid yet.
pub fn candidates(b: &Book, l: &Line) -> Vec<usize> {
    let mut out: Vec<usize> = (0..b.spendings.len())
        .filter(|n| {
            let x = &b.spendings[*n];
            if l.money_in > 0 { sum(&b.net(*n)) >= l.money_in && x.date <= l.date } else { x.line.is_none() && sum(&x.amount) <= l.money_out }
        })
        .collect();
    out.sort_by_key(|n| (days(&b.spendings[*n].date, &l.date), std::cmp::Reverse(*n)));
    out
}

/// Up to three sets, of `amounts` by place, that make up the whole amount. Gives up after a while: there can be very many.
fn sets(amounts: &[i64], whole: i64) -> Vec<Vec<usize>> {
    fn walk(amounts: &[i64], from: usize, left: i64, now: &mut Vec<usize>, out: &mut Vec<Vec<usize>>, steps: &mut u32) {
        if left == 0 {
            return out.push(now.clone());
        }
        for n in from..amounts.len() {
            *steps += 1;
            if out.len() >= 3 || *steps > 200_000 {
                return;
            }
            if amounts[n] <= left {
                now.push(n);
                walk(amounts, n + 1, left - amounts[n], now, out, steps);
                now.pop();
            }
        }
    }
    let mut out = vec![];
    if sum(amounts) == whole && !amounts.is_empty() {
        out.push((0..amounts.len()).collect());
    }
    walk(amounts, 0, whole, &mut vec![], &mut out, &mut 0);
    out.dedup();
    out.truncate(3);
    out
}

pub fn by_rule(env: &Env, b: &Book, l: &Line) -> Vec<Match> {
    let said = plain(&format!("{}{}", l.memo, l.party));
    let same_party = |n: usize| {
        let p = plain(&b.spendings[n].party);
        p.chars().count() > 1 && said.contains(&p)
    };
    let found = candidates(b, l);
    if l.money_out > 0 {
        let amounts: Vec<i64> = found.iter().take(60).map(|n| sum(&b.spendings[*n].amount)).collect();
        let why = |set: &[usize]| tr(env, if set.len() == 1 { "why.same_amount" } else { "why.sum" }, &[]);
        return sets(&amounts, l.money_out).into_iter().map(|set| Match { why: why(&set), spendings: set.into_iter().map(|n| found[n]).collect() }).collect();
    }
    let rank = |n: usize| if sum(&b.net(n)) == l.money_in { 0 } else if same_party(n) { 1 } else { 2 };
    let mut ranked: Vec<(i32, usize)> = found.into_iter().map(|n| (rank(n), n)).collect();
    ranked.sort_by_key(|x| x.0);
    // A date alone says little, so it only counts when there is nothing better.
    let best = ranked.first().map_or(2, |x| x.0);
    let key = ["why.same_amount", "why.same_party", "why.near_date"];
    ranked.into_iter().filter(|x| best == 2 || x.0 < 2).take(3).map(|(r, n)| Match { spendings: vec![n], why: tr(env, key[r as usize], &[]) }).collect()
}

pub fn shown(b: &Book, by: &str, found: &[Match]) -> Value {
    let items: Vec<Value> = found.iter().map(|m| json!({ "spendings": m.spendings.iter().map(|n| lines::spending(b, *n)).collect::<Vec<_>>(), "why": m.why })).collect();
    json!({ "by": if items.is_empty() { "none" } else { by }, "items": items })
}

/// Do these spendings add up to the payment?
pub fn pays(b: &Book, l: &Line, set: &[usize]) -> bool {
    set.iter().map(|n| sum(&b.spendings[*n].amount)).sum::<i64>() == l.money_out
}
