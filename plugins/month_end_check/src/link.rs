//! Pairs of a row and a bank transaction: the ones that make themselves, and the ones a person makes and takes apart.
use crate::change::{Change, log};
use crate::read::{self, num, tight};
use crate::rows::{self, Get, Names, Row, load, row};
use crate::words::Say;
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::tell;
use std::collections::{HashMap, HashSet};

/// A deposit belongs to a payment this many days before or after it.
pub const SHARE_DAYS: i64 = 7;
/// And a transaction to a voucher.
pub const BOOK_DAYS: i64 = 3;

/// The first and the last day a deposit for this entry may have. Without a day, around its whole month.
pub fn reach(entry: &Row) -> (i64, i64) {
    let (from, to) = match num(entry.s("date")) {
        Some(d) => (d, d),
        None => {
            let (a, b) = read::ends(entry.s("month"));
            (num(&read::iso(a)).unwrap_or(0), num(&read::iso(b)).unwrap_or(0))
        }
    };
    (from - SHARE_DAYS, to + SHARE_DAYS)
}

/// Members by what a deposit can say about them.
pub struct Known {
    by_no: HashMap<String, i64>,
    pub by_name: HashMap<String, Vec<i64>>,
    pub by_payer: HashMap<String, Vec<i64>>,
}
impl Known {
    pub fn new(members: &[Row]) -> Known {
        let mut k = Known { by_no: HashMap::new(), by_name: HashMap::new(), by_payer: HashMap::new() };
        for m in members {
            let id = m.i("id");
            k.by_no.insert(read::half(m.s("no")).trim().to_uppercase(), id);
            k.by_name.entry(tight(m.s("name"))).or_default().push(id);
            if !m.s("payer").is_empty() {
                k.by_payer.entry(tight(m.s("payer"))).or_default().push(id);
            }
        }
        k
    }

    /// Members whose number stands in the text by itself: neither a letter nor a digit right before or after it.
    pub fn in_text(&self, text: &str) -> Vec<i64> {
        let t: Vec<char> = read::half(text).to_uppercase().chars().collect();
        let edge = |i: usize| i == 0 || i == t.len() || !t[i - 1].is_alphanumeric() || !t[i].is_alphanumeric();
        let edges: Vec<usize> = (0..=t.len()).filter(|i| edge(*i)).collect();
        let mut found = vec![];
        for (n, a) in edges.iter().enumerate() {
            for b in edges[n + 1..].iter().take_while(|b| **b - a <= 60) {
                if let Some(id) = self.by_no.get(&t[*a..*b].iter().collect::<String>())
                    && !found.contains(id)
                {
                    found.push(*id);
                }
            }
        }
        found
    }

    /// Whose deposit it surely is, with the reason. A number decides over a name, and a name only one member has.
    fn sure(&self, tx: &Row) -> (Vec<i64>, &'static str) {
        let numbered = self.in_text(tx.s("memo"));
        if !numbered.is_empty() {
            return (numbered, "no_amount");
        }
        match self.by_name.get(&tight(tx.s("payer"))).map(Vec::as_slice) {
            Some([one]) => (vec![*one], "name_amount"),
            _ => (vec![], ""),
        }
    }
}

#[derive(Clone, Copy)]
struct Edge {
    row: usize,
    tx: usize,
    why: &'static str,
}

/// Edges whose two ends have no other.
fn only(edges: &[Edge]) -> impl Iterator<Item = &Edge> {
    let (mut rows, mut txs) = (HashMap::new(), HashMap::new());
    for e in edges {
        *rows.entry(e.row).or_insert(0) += 1;
        *txs.entry(e.tx).or_insert(0) += 1;
    }
    edges.iter().filter(move |e| rows[&e.row] == 1 && txs[&e.tx] == 1)
}

/// Makes every pair that is sure and takes apart those that no longer are. What a person paired or took apart stays, and so does
/// what belongs to a closed month.
pub fn pair_up(c: &Connection, org: i64) -> Out<()> {
    let closed: HashSet<String> = db::all(c, "SELECT month FROM months WHERE org = ?1 AND closed = 1", [org], |r| r.get(0))?.into_iter().collect();
    let links = load(c, "links", "WHERE org = ?1", [org])?;
    let txs = load(c, "bank_txs", "WHERE org = ?1", [org])?;
    let mut made: HashMap<String, i64> = HashMap::new();
    for kind in ["share", "book"] {
        let table = if kind == "share" { "share_entries" } else { "vouchers" };
        let ends = load(c, table, if kind == "share" { "WHERE org = ?1 AND kind = 'pay'" } else { "WHERE org = ?1 AND dir <> 'none'" }, [org])?;
        let month = |r: &Row| if kind == "share" { r.s("month").to_string() } else { read::month_of(r.s("date")) };
        let shut: HashSet<i64> = ends.iter().filter(|r| closed.contains(&month(r))).map(|r| r.i("id")).collect();
        let mine = || links.iter().filter(|l| l.s("kind") == kind);
        let fixed = || mine().filter(|l| !l.b("undone") && (l.s("by") != "auto" || shut.contains(&l.i("row"))));
        let (busy_rows, busy_txs): (HashSet<i64>, HashSet<i64>) = fixed().map(|l| (l.i("row"), l.i("tx"))).unzip();
        let apart: HashSet<(i64, i64)> = mine().filter(|l| l.b("undone")).map(|l| (l.i("row"), l.i("tx"))).collect();
        let row_ids: Vec<(i64, bool)> = ends.iter().map(|r| (r.i("id"), busy_rows.contains(&r.i("id")))).collect();
        let tx_ids: Vec<(i64, bool)> = txs.iter().map(|t| (t.i("id"), busy_txs.contains(&t.i("id")))).collect();
        let free = |e: &Edge| {
            let ((r, busy), (t, taken)) = (row_ids[e.row], tx_ids[e.tx]);
            !busy && !taken && (apart.is_empty() || !apart.contains(&(r, t)))
        };
        let sure: Vec<Edge> = if kind == "share" {
            let edges: Vec<Edge> = share_edges(c, org, &ends, &txs)?.into_iter().filter(free).collect();
            only(&edges).copied().collect()
        } else {
            sure_books(&ends, &txs, free)
        };
        let mut want: HashMap<(i64, i64), (i64, &str, String)> = HashMap::new();
        for e in sure {
            let r = &ends[e.row];
            if !shut.contains(&r.i("id")) {
                want.insert((r.i("id"), txs[e.tx].i("id")), (r.i("amount"), e.why, month(r)));
            }
        }
        for l in mine().filter(|l| !l.b("undone") && l.s("by") == "auto" && !shut.contains(&l.i("row"))) {
            let same = want.get(&(l.i("row"), l.i("tx"))).is_some_and(|w| w.0 == l.i("amount"));
            if same {
                want.remove(&(l.i("row"), l.i("tx")));
                continue;
            }
            c.execute("DELETE FROM links WHERE id = ?1", [l.i("id")])?;
            if let Some(r) = rows::get(c, table, l.i("row"))? {
                let what = Names::load(c, org)?.label(table, &r);
                log(c, org, &month(&r), &rows::key_of(table, &r), "auto", "unlink_auto", json!({ "what": what }))?;
            }
        }
        let mut want: Vec<_> = want.into_iter().collect();
        want.sort_unstable();
        for ((r, t), (amount, why, month)) in want {
            c.prepare_cached("INSERT INTO links (org, kind, row, tx, amount, by, why) VALUES (?1, ?2, ?3, ?4, ?5, 'auto', ?6)")?.execute((org, kind, r, t, amount, why))?;
            *made.entry(month).or_default() += 1;
        }
    }
    for (month, n) in made {
        log(c, org, &month, "", "auto", "auto_link", json!({ "n": n }))?;
    }
    Ok(())
}

fn share_edges(c: &Connection, org: i64, entries: &[Row], txs: &[Row]) -> Out<Vec<Edge>> {
    let known = Known::new(&load(c, "members", "WHERE org = ?1", [org])?);
    let mut of: HashMap<i64, Vec<usize>> = HashMap::new();
    for (i, e) in entries.iter().enumerate() {
        of.entry(e.i("member")).or_default().push(i);
    }
    let mut out = vec![];
    for (t, tx) in txs.iter().enumerate().filter(|(_, t)| t.s("dir") == "in") {
        let (members, why) = known.sure(tx);
        let Some(day) = num(tx.s("date")) else { continue };
        for e in members.iter().filter_map(|m| of.get(m)).flatten() {
            let (from, to) = reach(&entries[*e]);
            if entries[*e].i("amount") == tx.i("amount") && (from..=to).contains(&day) {
                out.push(Edge { row: *e, tx: t, why });
            }
        }
    }
    Ok(out)
}

/// A voucher and a transaction that have only each other. Of several with the same amount, the two that also share a name.
/// There can be millions of possible pairs, so they are counted and not listed.
fn sure_books(vouchers: &[Row], txs: &[Row], free: impl Fn(&Edge) -> bool) -> Vec<Edge> {
    let mut by: HashMap<(&str, i64), Vec<(i64, usize)>> = HashMap::new();
    let mut names: HashMap<String, usize> = HashMap::new();
    let mut payer = vec![None; txs.len()];
    for (n, t) in txs.iter().enumerate() {
        by.entry((t.s("dir"), t.i("amount"))).or_default().push((num(t.s("date")).unwrap_or(0), n));
        let name = tight(t.s("payer"));
        if !name.is_empty() {
            let next = names.len();
            payer[n] = Some(*names.entry(name).or_insert(next));
        }
    }
    by.values_mut().for_each(|v| v.sort_unstable());
    let lengths: HashSet<usize> = names.keys().map(|n| n.chars().count()).collect();
    let near: Vec<_> = vouchers
        .iter()
        .map(|v| {
            let day = num(v.s("date")).unwrap_or(0);
            let all = by.get(&(v.s("dir"), v.i("amount"))).map_or(&[][..], Vec::as_slice);
            let all = &all[all.partition_point(|x| x.0 < day - BOOK_DAYS)..all.partition_point(|x| x.0 <= day + BOOK_DAYS)];
            if all.is_empty() {
                return (all, HashSet::new());
            }
            let text: Vec<char> = tight(v.s("summary")).chars().collect();
            let parts = lengths.iter().flat_map(|n| text.windows(*n)).filter_map(|w| names.get(&w.iter().collect::<String>()).copied());
            (all, parts.collect())
        })
        .collect();
    let each = |f: &mut dyn FnMut(usize, usize, bool)| {
        for (v, (all, said)) in near.iter().enumerate() {
            for (_, t) in all.iter().filter(|(_, t)| free(&Edge { row: v, tx: *t, why: "" })) {
                f(v, *t, !said.is_empty() && payer[*t].is_some_and(|p| said.contains(&p)));
            }
        }
    };
    let (mut of_v, mut of_t) = (vec![[0u32; 2]; vouchers.len()], vec![[0u32; 2]; txs.len()]);
    each(&mut |v, t, named| {
        for k in 0..=usize::from(named) {
            of_v[v][k] += 1;
            of_t[t][k] += 1;
        }
    });
    let mut out = vec![];
    each(&mut |v, t, named| {
        if of_v[v][0] == 1 && of_t[t][0] == 1 {
            out.push(Edge { row: v, tx: t, why: "date_amount" });
        } else if named && of_v[v][1] == 1 && of_t[t][1] == 1 {
            out.push(Edge { row: v, tx: t, why: "name_in_summary" });
        }
    });
    out
}

// ---------- by hand ----------
fn table_of(kind: &str) -> Out<&'static str> {
    match kind {
        "share" => Ok("share_entries"),
        "book" => Ok("vouchers"),
        _ => Err(tell("`kind` must be share or book")),
    }
}

/// Whether rows of this table can be paired.
pub fn pairs(table: &str) -> bool {
    matches!(table, "share_entries" | "bank_txs" | "vouchers")
}

/// What is not paired yet of a row (`end` "row") or of a transaction ("tx").
pub fn rest(c: &Connection, kind: &str, end: &str, r: &Row) -> Out<i64> {
    let sql = format!("SELECT coalesce(sum(amount), 0) FROM links WHERE kind = ?1 AND {end} = ?2 AND undone = 0");
    Ok(r.i("amount") - db::count(c, &sql, (kind, r.i("id")))?)
}

/// Whether a pair that comes back still has room beside what people have paired since.
pub fn fits(c: &Connection, l: &Row) -> Out<bool> {
    let table = table_of(l.s("kind"))?;
    let (Some(r), Some(t)) = (rows::get(c, table, l.i("row"))?, rows::get(c, "bank_txs", l.i("tx"))?) else { return Ok(false) };
    let others = |end: &str, id: i64| db::count(c, &format!("SELECT coalesce(sum(amount), 0) FROM links WHERE kind = ?1 AND {end} = ?2 AND undone = 0 AND by <> 'auto' AND id <> ?3"), (l.s("kind"), id, l.i("id")));
    Ok(others("row", r.i("id"))? + l.i("amount") <= r.i("amount") && others("tx", t.i("id"))? + l.i("amount") <= t.i("amount"))
}

/// What the ledger of the month says was paid, less what is paired.
pub fn month_diff(c: &Connection, org: i64, month: &str) -> Out<i64> {
    let want = db::count(c, "SELECT coalesce(sum(amount), 0) FROM share_entries WHERE org = ?1 AND month = ?2 AND kind = 'pay'", (org, month))?;
    let have = db::count(
        c,
        "SELECT coalesce(sum(l.amount), 0) FROM links l JOIN share_entries e ON e.id = l.row WHERE l.kind = 'share' AND l.undone = 0 AND e.org = ?1 AND e.month = ?2 AND e.kind = 'pay'",
        (org, month),
    )?;
    Ok(want - have)
}

fn pair(ch: &mut Change, kind: &str, r: &Row, tx: &Row, amount: i64) -> Out<()> {
    for old in load(ch.c, "links", "WHERE kind = ?1 AND row = ?2 AND tx = ?3 AND undone = 1", (kind, r.i("id"), tx.i("id")))? {
        ch.remove("links", &old)?;
    }
    ch.add("links", row(json!({ "kind": kind, "row": r["id"], "tx": tx["id"], "amount": amount, "by": ch.by, "why": ch.by, "undone": false })))?;
    let table = table_of(kind)?;
    let what = Names::load(ch.c, ch.org)?.label(table, r);
    let month = rows::counts_in(ch.c, table, r)?.unwrap_or_default();
    ch.log(&month, &rows::key_of(table, r), "link", json!({ "what": what, "amount": amount }))
}

/// Which transactions to pair with a row, each with the `rev` the person saw and how much of it.
pub struct Pick {
    pub id: i64,
    pub rev: Option<i64>,
    pub amount: Option<i64>,
}
impl Pick {
    pub fn all(v: &Value) -> Vec<Pick> {
        v.as_array().into_iter().flatten().map(|t| Pick { id: t["id"].as_i64().unwrap_or(0), rev: t["rev"].as_i64(), amount: t["amount"].as_i64() }).collect()
    }
}

/// `{ taken }` when somebody has paired one of the transactions elsewhere since: nothing is changed then.
pub fn link(mut ch: Change, kind: &str, id: i64, rev: Option<i64>, picks: &[Pick], set_normal: bool) -> Rpc {
    let table = table_of(kind)?;
    let r = rows::own(ch.c, table, ch.org, id)?;
    ch.may(table, &r)?;
    if picks.is_empty() {
        return Err(user("error.nothing"));
    }
    if rev.is_some_and(|v| v != r.i("rev")) || (kind == "share" && r.s("kind") != "pay") {
        return Err(user("error.gone"));
    }
    let mut left = rest(ch.c, kind, "row", &r)?;
    if left <= 0 {
        return Err(user("error.linked_elsewhere"));
    }
    let mut todo: Vec<(Row, i64)> = vec![];
    for p in picks {
        let tx = rows::own(ch.c, "bank_txs", ch.org, p.id)?;
        if p.rev.is_some_and(|v| v != tx.i("rev")) || todo.iter().any(|(t, _)| t.i("id") == p.id) {
            return Err(user("error.gone"));
        }
        if tx.s("dir") != if kind == "share" { "in" } else { r.s("dir") } {
            return Err(tell("The transaction goes the other way: a payment needs a deposit, a voucher a transaction of its own `dir`. Nothing was paired."));
        }
        let free = rest(ch.c, kind, "tx", &tx)?;
        if free <= 0 {
            return taken(ch.c, ch.org, kind, p.id);
        }
        let amount = p.amount.unwrap_or(free.min(left));
        if amount < 1 || amount > free || amount > left {
            return Err(user("error.too_much"));
        }
        left -= amount;
        todo.push((tx, amount));
    }
    for (tx, amount) in &todo {
        pair(&mut ch, kind, &r, tx, *amount)?;
    }
    if set_normal && kind == "share" {
        let m = rows::own(ch.c, "members", ch.org, r.i("member"))?;
        if m.s("status") == "pending" {
            ch.set("members", &m, row(json!({ "status": "normal" })))?;
            ch.note("members", m.i("id"), "status", "pending", "normal", "")?;
            let what = Names::load(ch.c, ch.org)?.label("members", &m);
            ch.log(r.s("month"), &rows::key_of(table, &r), "status", json!({ "what": what }))?;
        }
    }
    let (c, org) = (ch.c, ch.org);
    let undo = ch.done(true)?;
    let diff = if kind == "share" { month_diff(c, org, r.s("month"))? } else { rest(c, kind, "row", &r)? };
    Ok(json!({ "undo": undo, "diff": diff, "state": if diff == 0 { "fit" } else { "look" } }))
}

/// Who has the transaction.
fn taken(c: &Connection, org: i64, kind: &str, tx: i64) -> Rpc {
    let l = load(c, "links", "WHERE kind = ?1 AND tx = ?2 AND undone = 0 LIMIT 1", (kind, tx))?.pop().ok_or_else(|| user("error.gone"))?;
    let r = rows::own(c, table_of(kind)?, org, l.i("row"))?;
    let (no, name) = if kind == "share" { Names::load(c, org)?.members.get(&r.i("member")).cloned().unwrap_or_default() } else { (r.s("date").into(), r.s("summary").into()) };
    Ok(json!({ "taken": { "name": name, "no": no } }))
}

pub fn unlink(mut ch: Change, id: i64) -> Rpc {
    let l = rows::own(ch.c, "links", ch.org, id)?;
    if l.b("undone") {
        return Err(user("error.gone"));
    }
    let table = table_of(l.s("kind"))?;
    let r = rows::own(ch.c, table, ch.org, l.i("row"))?;
    ch.may(table, &r)?;
    ch.set("links", &l, row(json!({ "undone": true })))?;
    let what = Names::load(ch.c, ch.org)?.label(table, &r);
    let month = rows::counts_in(ch.c, table, &r)?.unwrap_or_default();
    ch.log(&month, &rows::key_of(table, &r), "unlink", json!({ "what": what }))?;
    let (c, org) = (ch.c, ch.org);
    let undo = ch.done(true)?;
    let diff = if table == "share_entries" { month_diff(c, org, &month)? } else { rest(c, "book", "row", &r)? };
    Ok(json!({ "undo": undo, "diff": diff }))
}

/// Takes the pairs of a row apart because the row changes or goes. With `all` false only those a person made: the others are made
/// anew by themselves. A pair with a row of a closed month cannot go.
pub fn let_go(ch: &mut Change, table: &str, r: &Row, all: bool) -> Out<usize> {
    let of = match table {
        "share_entries" => "kind = 'share' AND row = ?1",
        "vouchers" => "kind = 'book' AND row = ?1",
        "bank_txs" => "tx = ?1",
        _ => return Ok(0),
    };
    let links = load(ch.c, "links", &format!("WHERE {of}"), [r.i("id")])?;
    if links.is_empty() {
        return Ok(0);
    }
    let names = Names::load(ch.c, ch.org)?;
    let mut n = 0;
    for l in links {
        let end = table_of(l.s("kind"))?;
        let Some(e) = rows::get(ch.c, end, l.i("row"))? else { continue };
        if !l.b("undone") {
            ch.may(end, &e)?;
            n += 1;
        }
        if !all && (l.s("by") == "auto" || l.b("undone")) {
            continue;
        }
        ch.remove("links", &l)?;
        if !l.b("undone") && !(all && table == end) {
            let month = rows::counts_in(ch.c, end, &e)?.unwrap_or_default();
            ch.log(&month, &rows::key_of(end, &e), "unlink_auto", json!({ "what": names.label(end, &e) }))?;
        }
    }
    Ok(n)
}

/// Puts a deposit into the ledger of a member and pairs the two.
pub fn add_entry(mut ch: Change, tx: i64, member: i64) -> Rpc {
    let tx = rows::own(ch.c, "bank_txs", ch.org, tx)?;
    let m = rows::own(ch.c, "members", ch.org, member)?;
    let (month, free) = (read::month_of(tx.s("date")), rest(ch.c, "share", "tx", &tx)?);
    ch.open(&month)?;
    if tx.s("dir") != "in" {
        return Err(tell("Only a deposit can become a payment. Nothing was added."));
    }
    if free <= 0 {
        return Err(user("error.linked_elsewhere"));
    }
    let id = ch.add("share_entries", row(json!({ "member": m["id"], "month": month, "date": tx["date"], "kind": "pay", "amount": free })))?;
    ch.log(&month, "", "add", json!({ "table": "share_entries", "n": 1 }))?;
    let r = rows::own(ch.c, "share_entries", ch.org, id)?;
    pair(&mut ch, "share", &r, &tx, free)?;
    let (c, org) = (ch.c, ch.org);
    let undo = ch.done(true)?;
    Ok(json!({ "undo": undo, "diff": month_diff(c, org, &month)? }))
}

/// The voucher a transaction would have.
pub fn draft(say: &Say, tx: &Row, free: i64) -> Row {
    let bank = say.t("sample.deposit", &[]);
    let (debit, credit) = if tx.s("dir") == "in" { (bank, String::new()) } else { (String::new(), bank) };
    let summary = [tx.s("payer"), tx.s("memo")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
    row(json!({ "date": tx["date"], "summary": summary.chars().take(200).collect::<String>(), "debit": debit, "credit": credit, "amount": free, "dir": tx["dir"] }))
}

pub fn add_voucher(mut ch: Change, tx: i64, values: &Value) -> Rpc {
    let tx = rows::own(ch.c, "bank_txs", ch.org, tx)?;
    let free = rest(ch.c, "book", "tx", &tx)?;
    if free <= 0 {
        return Err(user("error.linked_elsewhere"));
    }
    let mut v = draft(&Say::of(ch.env), &tx, free);
    v.extend(crate::save::fields("vouchers", values)?);
    if v["dir"] != tx["dir"] {
        return Err(tell("`dir` must be the one of the transaction. Nothing was added."));
    }
    ch.may("vouchers", &row(json!({ "date": v["date"] })))?;
    let id = ch.add("vouchers", v)?;
    let r = rows::own(ch.c, "vouchers", ch.org, id)?;
    ch.log(&read::month_of(r.s("date")), "", "add", json!({ "table": "vouchers", "n": 1 }))?;
    pair(&mut ch, "book", &r, &tx, free.min(r.i("amount")))?;
    Ok(json!({ "undo": ch.done(true)? }))
}
