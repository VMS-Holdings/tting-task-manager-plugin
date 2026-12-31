//! One month of one organization held against itself: the four comparisons, and an item for each thing a person has to look at.
//! Everything is counted from the rows each time; only a closed month keeps its answer.
use crate::figures::{self, Figure};
use crate::link::{BOOK_DAYS, Known, reach};
use crate::read::{self, num, tight};
use crate::rows::{Get, Names, Row, load, spend_key};
use plugin_kit::db;
use plugin_kit::rpc::Out;
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{self, Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};

pub const GROUPS: [&str; 5] = ["shares", "spending", "signs", "book", "docs"];

pub struct Issue {
    pub key: String,
    pub group: &'static str,
    pub kind: &'static str,
    pub amount: Option<i64>,
    pub vars: Value,
    /// What was compared. A decision holds only for the values it was made on.
    pub seen: String,
    pub state: String,
    pub came_back: bool,
    pub decision: Value,
}
impl Issue {
    pub fn json(&self) -> Value {
        json!({ "key": self.key, "group": self.group, "kind": self.kind, "amount": self.amount, "vars": self.vars, "state": self.state,
            "came_back": self.came_back, "decision": self.decision })
    }
}

/// An approval code: what was paid with the card, and what the projects got of it.
#[derive(Default)]
pub struct Code {
    pub code: String,
    pub payments: Vec<Row>,
    pub shares: Vec<Row>,
}
impl Code {
    pub fn paid(&self) -> i64 {
        self.payments.iter().map(|p| p.i("amount")).sum()
    }
    pub fn cancelled(&self) -> i64 {
        self.payments.iter().map(|p| p.i("cancelled")).sum()
    }
    pub fn net(&self) -> i64 {
        self.paid() - self.cancelled()
    }
    pub fn shared(&self) -> i64 {
        self.shares.iter().map(|a| a.i("amount")).sum()
    }
    pub fn diff(&self) -> i64 {
        self.shared() - self.net()
    }
    pub fn case(&self) -> &'static str {
        match () {
            () if self.net() < 0 => "negative",
            () if self.payments.is_empty() => "no_card",
            () if self.shares.is_empty() => "none",
            () if self.diff() > 0 => "over",
            () => "under",
        }
    }
    fn wrong(&self) -> bool {
        self.net() < 0 || self.diff() != 0
    }
}

#[derive(Default)]
struct Pairs {
    of_row: HashMap<i64, i64>,
    of_tx: HashMap<i64, i64>,
}
impl Pairs {
    fn left(&self, r: &Row) -> i64 {
        r.i("amount") - self.of_row.get(&r.i("id")).unwrap_or(&0)
    }
    fn free(&self, tx: &Row) -> i64 {
        tx.i("amount") - self.of_tx.get(&tx.i("id")).unwrap_or(&0)
    }
}

/// Where to look for the other side of a row, so that a month with thousands of equal amounts stays quick.
#[derive(Default)]
struct Index {
    /// Day and place in `near_txs`, in the order of days, by what is free of it.
    deposits: HashMap<i64, Vec<(i64, usize)>>,
    books: HashMap<(bool, i64), Vec<(i64, usize)>>,
    /// The days the payments of a member reach.
    reaches: HashMap<i64, Vec<(i64, i64)>>,
}

fn between(all: Option<&Vec<(i64, usize)>>, from: i64, to: i64) -> &[(i64, usize)] {
    let all = all.map_or(&[][..], Vec::as_slice);
    &all[all.partition_point(|x| x.0 < from)..all.partition_point(|x| x.0 <= to)]
}

pub struct Month {
    pub org: i64,
    pub month: String,
    pub names: Names,
    pub members: Vec<Row>,
    pub known: Known,
    /// Entries of this month and the two beside it.
    near_entries: Vec<Row>,
    /// Transactions of this month and the days around it that its rows can be paired with.
    near_txs: Vec<Row>,
    near_vouchers: Vec<Row>,
    share: Pairs,
    book: Pairs,
    index: Index,
    pub codes: Vec<Code>,
    pub projects: Vec<Row>,
    pub services: Vec<Row>,
    pub approvals: Vec<Row>,
    pub reported: Vec<Row>,
    pub row: Option<Row>,
    /// The last transaction until the end of the month: its balance is the one of the bank.
    pub last_tx: Option<Row>,
    decisions: HashMap<String, Row>,
    pub figures: Vec<Figure>,
    pub issues: Vec<Issue>,
    pub needed: i64,
    pub signed: i64,
}

fn by_day(tx: &Row) -> i64 {
    num(tx.s("date")).unwrap_or(0)
}

impl Month {
    pub fn load(c: &Connection, org: i64, month: &str) -> Out<Month> {
        let (first, last) = read::ends(month);
        let around = |days: u64| (org, read::iso(first - chrono::Days::new(days)), read::iso(last + chrono::Days::new(days)));
        let days = (org, read::iso(first), read::iso(last));
        let mut pairs = [Pairs::default(), Pairs::default()];
        for (kind, r, tx, n) in db::all(c, "SELECT kind, row, tx, amount FROM links WHERE org = ?1 AND undone = 0", [org], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?)))? {
            let p = &mut pairs[usize::from(kind == "book")];
            *p.of_row.entry(r).or_default() += n;
            *p.of_tx.entry(tx).or_default() += n;
        }
        let [share, book] = pairs;
        let members = load(c, "members", "WHERE org = ?1 ORDER BY no, id", [org])?;
        let mut m = Month {
            org,
            month: month.into(),
            names: Names::load(c, org)?,
            known: Known::new(&members),
            members,
            near_entries: load(c, "share_entries", "WHERE org = ?1 AND month BETWEEN ?2 AND ?3 ORDER BY month, date, id", (org, read::moved(month, -1), read::moved(month, 1)))?,
            near_txs: load(c, "bank_txs", "WHERE org = ?1 AND date BETWEEN ?2 AND ?3 ORDER BY date, time, id", around(40))?,
            near_vouchers: load(c, "vouchers", "WHERE org = ?1 AND date BETWEEN ?2 AND ?3 ORDER BY date, id", around(BOOK_DAYS as u64))?,
            share,
            book,
            index: Index::default(),
            codes: codes(c, org, month)?,
            projects: load(c, "projects", "WHERE org = ?1 ORDER BY id", [org])?,
            services: load(c, "services", "WHERE org = ?1 AND date BETWEEN ?2 AND ?3 ORDER BY date, id", days.clone())?,
            approvals: load(c, "approvals", "WHERE org = ?1 ORDER BY no, id", [org])?,
            reported: load(c, "reported", "WHERE org = ?1 AND month = ?2 ORDER BY id", (org, month))?,
            row: load(c, "months", "WHERE org = ?1 AND month = ?2", (org, month))?.pop(),
            last_tx: load(c, "bank_txs", "WHERE org = ?1 AND date <= ?2 ORDER BY date DESC, time DESC, id DESC LIMIT 1", (org, &days.2))?.pop(),
            decisions: load(c, "decisions", "WHERE org = ?1 AND (month = ?2 OR state = 'reason')", (org, month))?.into_iter().map(|d| (format!("{}/{}", d.s("month"), d.s("key")), d)).collect(),
            figures: vec![],
            issues: vec![],
            needed: 0,
            signed: 0,
        };
        m.index = m.indexed();
        let to_sign = m.to_sign().fold((0, 0), |(n, ok), s| (n + 1, ok + i64::from(s.b("signed"))));
        (m.needed, m.signed) = to_sign;
        m.figures = figures::of(c, &m)?;
        m.find_shares();
        m.find_spending();
        m.find_signs();
        m.find_book();
        m.find_docs();
        Ok(m)
    }

    // ---------- the rows of the month ----------
    pub fn entries(&self) -> impl Iterator<Item = &Row> {
        self.near_entries.iter().filter(|e| e.s("month") == self.month)
    }
    pub fn pays(&self) -> impl Iterator<Item = &Row> {
        self.entries().filter(|e| e.s("kind") == "pay")
    }
    pub fn txs(&self) -> impl Iterator<Item = &Row> {
        self.near_txs.iter().filter(|t| t.s("date").starts_with(&self.month))
    }
    pub fn vouchers(&self) -> impl Iterator<Item = &Row> {
        self.near_vouchers.iter().filter(|v| v.s("date").starts_with(&self.month))
    }
    /// Records that need a signature.
    pub fn to_sign(&self) -> impl Iterator<Item = &Row> {
        let needs: HashSet<i64> = self.projects.iter().filter(|p| p.b("needs_sign")).map(|p| p.i("id")).collect();
        self.services.iter().filter(move |s| !s.b("cancelled") && needs.contains(&s.i("project")))
    }
    pub fn linked(&self, entry: &Row) -> i64 {
        entry.i("amount") - self.share.left(entry)
    }
    pub fn unlinked(&self, table: &str, r: &Row) -> bool {
        match table {
            "share_entries" => r.s("kind") == "pay" && self.share.left(r) > 0,
            "vouchers" => r.s("dir") != "none" && self.book.left(r) > 0,
            _ => self.share.free(r) == r.i("amount") && self.book.free(r) == r.i("amount"),
        }
    }
    /// Deposits with nothing of the ledger on them.
    pub fn other_deposits(&self) -> usize {
        self.txs().filter(|t| t.s("dir") == "in" && self.share.free(t) == t.i("amount")).count()
    }

    pub fn has_data(&self) -> bool {
        self.entries().next().is_some() || self.txs().next().is_some() || self.vouchers().next().is_some() || !self.codes.is_empty() || !self.services.is_empty()
    }
    /// Whether the bank was brought in: for the days of this month, or at least for what is paired.
    pub fn has_bank(&self) -> bool {
        self.txs().next().is_some() || self.pays().any(|e| self.linked(e) > 0)
    }
    pub fn has_cards(&self) -> bool {
        self.codes.iter().any(|c| !c.payments.is_empty())
    }
    fn has_shares_of_cards(&self) -> bool {
        self.codes.iter().any(|c| !c.shares.is_empty())
    }

    pub fn want(&self) -> i64 {
        self.pays().map(|e| e.i("amount")).sum()
    }
    pub fn have(&self) -> i64 {
        self.pays().map(|e| self.linked(e)).sum()
    }
    pub fn refunds(&self) -> i64 {
        self.entries().filter(|e| e.s("kind") == "refund").map(|e| e.i("amount")).sum()
    }
    pub fn book_balance(&self) -> Option<i64> {
        self.row.as_ref().and_then(|r| r.oi("book_balance"))
    }
    pub fn bank_balance(&self) -> Option<i64> {
        self.last_tx.as_ref().and_then(|t| t.oi("balance"))
    }
    /// Book less bank, when the month has vouchers and transactions and both balances are known.
    pub fn balance_diff(&self) -> Option<i64> {
        let both = self.vouchers().next().is_some() && self.txs().next().is_some();
        self.book_balance().zip(self.bank_balance()).filter(|_| both).map(|(a, b)| a - b)
    }

    // ---------- candidates ----------
    fn indexed(&self) -> Index {
        let mut x = Index::default();
        for (n, t) in self.near_txs.iter().enumerate() {
            let (day, is_in) = (by_day(t), t.s("dir") == "in");
            if is_in && t.s("mark").is_empty() {
                x.deposits.entry(self.share.free(t)).or_default().push((day, n));
            }
            x.books.entry((is_in, self.book.free(t))).or_default().push((day, n));
        }
        for e in self.near_entries.iter().filter(|e| e.s("kind") == "pay") {
            x.reaches.entry(e.i("member")).or_default().push(reach(e));
        }
        x
    }
    fn near_deposits(&self, entry: &Row) -> &[(i64, usize)] {
        let (from, to) = reach(entry);
        between(self.index.deposits.get(&self.share.left(entry)), from, to)
    }
    fn near_books(&self, voucher: &Row) -> &[(i64, usize)] {
        let day = by_day(voucher);
        between(self.index.books.get(&(voucher.s("dir") == "in", self.book.left(voucher))), day - BOOK_DAYS, day + BOOK_DAYS)
    }
    /// Deposits that may be this payment, the likeliest first: what is left of both is the same, within the days.
    pub fn deposits(&self, entry: &Row) -> Vec<&Row> {
        let mut all: Vec<&Row> = self.near_deposits(entry).iter().map(|(_, n)| &self.near_txs[*n]).collect();
        all.sort_by_cached_key(|t| self.likely(entry, t));
        all
    }
    fn likely(&self, entry: &Row, tx: &Row) -> (bool, bool, bool, i64, i64) {
        let s = self.signs_of(entry, tx);
        (!s.0, !s.2, !s.1, self.days(entry, tx), tx.i("id"))
    }
    /// The payer is the one of the application; the member; the memo has the number of the member.
    fn signs_of(&self, entry: &Row, tx: &Row) -> (bool, bool, bool) {
        let id = entry.i("member");
        let payer = tight(tx.s("payer"));
        let among = |all: &HashMap<String, Vec<i64>>| all.get(&payer).is_some_and(|v| v.contains(&id));
        (among(&self.known.by_payer), among(&self.known.by_name), self.known.in_text(tx.s("memo")).contains(&id))
    }
    pub fn days(&self, row: &Row, tx: &Row) -> i64 {
        num(row.s("date")).map_or(0, |d| (by_day(tx) - d).abs())
    }
    /// A deposit beside a payment, as the screen shows it. `tx`: the dressed row.
    pub fn candidate(&self, entry: &Row, tx: &Row, dressed: Value) -> Value {
        let (same_payer, same_name, has_no) = self.signs_of(entry, tx);
        let free = self.share.free(tx);
        json!({ "tx": dressed, "free": free, "after": self.want() - self.have() - free.min(self.share.left(entry)), "same_payer": same_payer, "same_name": same_name,
            "has_no": has_no, "days": self.days(entry, tx), "no_voucher": self.vouchers().next().is_some() && self.book.free(tx) > 0 })
    }
    pub fn free(&self, kind: &str, tx: &Row) -> i64 {
        if kind == "share" { self.share.free(tx) } else { self.book.free(tx) }
    }
    /// Transactions that may be this voucher, the nearest first.
    pub fn txs_for(&self, voucher: &Row) -> Vec<&Row> {
        let mut all: Vec<&Row> = self.near_books(voucher).iter().map(|(_, n)| &self.near_txs[*n]).collect();
        all.sort_by_key(|t| (self.days(voucher, t), t.i("id")));
        all
    }
    pub fn vouchers_for(&self, tx: &Row) -> Vec<&Row> {
        let free = self.book.free(tx);
        let mut all: Vec<&Row> = self.near_vouchers.iter().filter(|v| v.s("dir") == tx.s("dir") && self.book.left(v) == free && self.days(v, tx) <= BOOK_DAYS).collect();
        all.sort_by_key(|v| (self.days(v, tx), v.i("id")));
        all
    }

    // ---------- items ----------
    fn raise(&mut self, key: String, group: &'static str, kind: &'static str, amount: Option<i64>, seen: String, vars: Value) {
        let found = self.decisions.get(&format!("{}/{key}", self.month));
        let holds = found.filter(|d| d.s("value") == seen);
        let state = holds.map_or("open", |d| d.s("state")).to_string();
        let decision = holds.map_or(Value::Null, |d| json!({ "text": d["text"], "person": d["person"], "at": d["at"] }));
        let came_back = found.is_some() && holds.is_none();
        self.issues.push(Issue { key, group, kind, amount, vars, seen, state, came_back, decision });
    }
    /// Settled as a difference with a reason, in whichever month it counts.
    fn reasoned(&self, month: &str, key: &str) -> bool {
        self.decisions.get(&format!("{month}/{key}")).is_some_and(|d| d.s("state") == "reason")
    }

    fn find_shares(&mut self) {
        if self.pays().next().is_none() || !self.has_bank() {
            return;
        }
        let mut found = vec![];
        for e in self.pays().filter(|e| self.share.left(e) > 0) {
            let candidates = self.near_deposits(e);
            let (no, name) = self.names.members.get(&e.i("member")).cloned().unwrap_or_default();
            let left = self.share.left(e);
            let payer = if let [(_, one)] = candidates { self.near_txs[*one].s("payer") } else { "" };
            found.push((format!("share-{}", e.i("id")), "share", left, format!("{}/{left}", e.i("amount")), json!({ "no": no, "name": name, "amount": e["amount"], "rest": left,
                "date": e["date"], "month": e["month"], "candidates": candidates.len(), "payer": payer })));
        }
        for t in self.txs().filter(|t| t.s("dir") == "in" && t.s("mark").is_empty() && self.share.free(t) == t.i("amount")) {
            let Some(id) = self.stray_of(t) else { continue };
            let (no, name) = self.names.members.get(&id).cloned().unwrap_or_default();
            found.push((format!("stray-{}", t.i("id")), "stray", t.i("amount"), t.i("amount").to_string(), json!({ "payer": t["payer"], "amount": t["amount"], "date": t["date"], "no": no, "name": name })));
        }
        for (key, kind, amount, seen, vars) in found {
            self.raise(key, "shares", kind, Some(amount), seen, vars);
        }
    }
    /// The member a deposit seems to come from, when the ledger has no line of such a member around that day.
    pub fn stray_of(&self, tx: &Row) -> Option<i64> {
        let payer = tight(tx.s("payer"));
        let who: Vec<i64> = [&self.known.by_name, &self.known.by_payer].iter().filter_map(|m| m.get(&payer)).flatten().copied().collect();
        if who.is_empty() {
            return None;
        }
        let day = by_day(tx);
        let listed = who.iter().filter_map(|id| self.index.reaches.get(id)).flatten().any(|(from, to)| (*from..=*to).contains(&day));
        if listed {
            return None;
        }
        let numbered = self.known.in_text(tx.s("memo"));
        who.iter().find(|id| numbered.contains(id)).or(who.first()).copied()
    }

    fn find_spending(&mut self) {
        if !self.has_cards() || !self.has_shares_of_cards() {
            return;
        }
        let found: Vec<_> = self
            .codes
            .iter()
            .filter(|c| c.wrong())
            .map(|c| {
                let parts: Vec<Value> = c.shares.iter().map(|a| json!({ "project": self.names.project(a.i("project")), "amount": a["amount"] })).collect();
                let vars = json!({ "code": c.code, "diff": c.diff(), "net": c.net(), "shared": c.shared(), "case": c.case(), "parts": parts });
                (spend_key(&c.code), c.diff(), format!("{}/{}", c.net(), c.shared()), vars)
            })
            .collect();
        for (key, diff, seen, vars) in found {
            self.raise(key, "spending", "spend", Some(diff), seen, vars);
        }
    }

    fn find_signs(&mut self) {
        let found: Vec<_> = self
            .to_sign()
            .filter(|s| !s.b("signed"))
            .map(|s| {
                (format!("sign-{}", s.i("id")), json!({ "user_no": s["user_no"], "date": s["date"], "minutes": s["minutes"], "project": self.names.project(s.i("project")), "journal": !s.s("journal").is_empty() }))
            })
            .collect();
        for (key, vars) in found {
            self.raise(key, "signs", "sign", None, "unsigned".into(), vars);
        }
    }

    fn find_book(&mut self) {
        if self.vouchers().next().is_none() {
            return;
        }
        if self.txs().next().is_some() {
            // A deposit an open item already asks about does not come up a second time.
            let mut asked: HashSet<i64> = HashSet::new();
            let id = |x: &(i64, usize)| self.near_txs[x.1].i("id");
            // Equal rows have equal candidates.
            let mut seen = HashSet::new();
            for e in self.near_entries.iter().filter(|e| e.s("kind") == "pay" && self.share.left(e) > 0 && !self.reasoned(e.s("month"), &format!("share-{}", e.i("id")))) {
                if seen.insert((true, self.share.left(e), e.s("month"), e.s("date"))) {
                    asked.extend(self.near_deposits(e).iter().map(id));
                }
            }
            asked.extend(self.issues.iter().filter(|i| i.kind == "stray" && i.state != "reason").filter_map(|i| i.key[6..].parse::<i64>().ok()));
            let mut found = vec![];
            for v in self.near_vouchers.iter().filter(|v| v.s("dir") != "none" && self.book.left(v) > 0) {
                let (candidates, key) = (self.near_books(v), format!("voucher-{}", v.i("id")));
                if !self.reasoned(&read::month_of(v.s("date")), &key) && seen.insert((false, self.book.left(v), v.s("dir"), v.s("date"))) {
                    asked.extend(candidates.iter().map(id));
                }
                if v.s("date").starts_with(&self.month) {
                    let vars = json!({ "date": v["date"], "summary": v["summary"], "amount": v["amount"], "dir": v["dir"], "candidates": candidates.len() });
                    found.push((key, "voucher", self.book.left(v), format!("{}/{}", v.i("amount"), self.book.left(v)), vars));
                }
            }
            for t in self.txs().filter(|t| t.s("mark").is_empty() && self.book.free(t) > 0 && !asked.contains(&t.i("id"))) {
                let vars = json!({ "date": t["date"], "payer": t["payer"], "memo": t["memo"], "amount": t["amount"], "dir": t["dir"] });
                found.push((format!("tx-{}", t.i("id")), "tx", self.book.free(t), format!("{}/{}", t.i("amount"), self.book.free(t)), vars));
            }
            for (key, kind, amount, seen, vars) in found {
                self.raise(key, "book", kind, Some(amount), seen, vars);
            }
        }
        if let (Some(diff @ (..=-1 | 1..)), Some(book), Some(bank)) = (self.balance_diff(), self.book_balance(), self.bank_balance()) {
            self.raise("balance".into(), "book", "balance", Some(diff), format!("{book}/{bank}"), json!({ "book": book, "bank": bank, "diff": diff }));
        }
        if self.approvals.is_empty() {
            return;
        }
        let status: HashMap<&str, &str> = self.approvals.iter().map(|a| (a.s("no"), a.s("status"))).collect();
        let found: Vec<_> = self
            .vouchers()
            .filter(|v| v.s("dir") == "out" && !v.s("approval_no").is_empty())
            .filter_map(|v| {
                let (no, now) = (v.s("approval_no"), status.get(v.s("approval_no")).copied());
                let case = if now.is_none() { "missing" } else { "waiting" };
                let vars = json!({ "no": no, "case": case, "status": now.unwrap_or(""), "amount": v["amount"], "date": v["date"], "summary": v["summary"] });
                (now != Some("approved")).then(|| (format!("approval-{}", v.i("id")), v.i("amount"), format!("{no}/{}", now.unwrap_or("")), vars))
            })
            .collect();
        for (key, amount, seen, vars) in found {
            self.raise(key, "book", "approval", Some(amount), seen, vars);
        }
    }

    fn find_docs(&mut self) {
        let mut found = vec![];
        for r in &self.reported {
            let Some(f) = self.figures.iter().find(|f| f.id == r.s("figure") && f.known) else { continue };
            let Some(now) = f.value.filter(|n| *n != r.i("value")) else { continue };
            let diff = r.i("value") - now;
            let vars = json!({ "doc": r["doc"], "figure": f.id, "project": f.project, "unit": f.unit, "value": r["value"], "now": now, "diff": diff });
            found.push((format!("doc-{}", r.i("id")), (f.unit == "won").then_some(diff), format!("{}/{now}", r.i("value")), vars));
        }
        for (key, amount, seen, vars) in found {
            self.raise(key, "docs", "doc", amount, seen, vars);
        }
    }

    // ---------- the sums on top ----------
    fn open_in(&self, group: &str) -> usize {
        self.issues.iter().filter(|i| i.group == group && i.state == "open").count()
    }

    fn strip(&self) -> Value {
        let cell = |group: &str, need: Option<&str>, more: Value| {
            // What is waited for or has its reason is no longer orange, and still not the same on both sides.
            let left = self.issues.iter().any(|i| i.group == group);
            let state = if left { "look" } else if need.is_some() { "none" } else { "fit" };
            let mut out = json!({ "group": group, "state": state, "open": self.open_in(group), "need": need });
            for (k, v) in more.as_object().into_iter().flatten() {
                out[k] = v.clone();
            }
            out
        };
        let first = |a: bool, an: &'static str, b: bool, bn: &'static str| if !a { Some(an) } else if !b { Some(bn) } else { None };
        let (want, have) = (self.want(), self.have());
        let (paid, shared) = (self.codes.iter().map(Code::net).sum::<i64>(), self.codes.iter().map(Code::shared).sum::<i64>());
        let pairs = self.vouchers().filter(|v| v.s("dir") != "none" && self.book.left(v) == 0).count();
        let open_rows = self.issues.iter().filter(|i| matches!(i.kind, "voucher" | "tx")).count();
        json!([
            cell("shares", first(want > 0, "share_entries", self.has_bank(), "bank_txs"), json!({ "have": have, "want": want, "diff": want - have, "refunds": self.refunds() })),
            cell("spending", first(self.has_cards(), "card_payments", self.has_shares_of_cards(), "allocations"), json!({ "diff": shared - paid, "paid": paid, "shared": shared })),
            cell("signs", first(!self.services.is_empty(), "services", true, ""), json!({ "signed": self.signed, "needed": self.needed, "percent": (self.needed > 0).then(|| self.signed * 100 / self.needed) })),
            cell("book", first(self.vouchers().next().is_some(), "vouchers", self.txs().next().is_some(), "bank_txs"), json!({ "pairs": pairs, "open_rows": open_rows, "balance_diff": self.balance_diff() })),
        ])
    }

    /// Rows that fit, by group: they are only counted, never listed among the items.
    pub fn fitting(&self, group: &str) -> Vec<(&'static str, &Row)> {
        match group {
            "shares" => self.pays().filter(|e| self.share.left(e) <= 0).map(|e| ("share_entries", e)).collect(),
            "spending" if self.has_cards() && self.has_shares_of_cards() => self.codes.iter().filter(|c| !c.wrong()).filter_map(|c| c.payments.first().map(|p| ("card_payments", p))).collect(),
            "signs" => self.to_sign().filter(|s| s.b("signed")).map(|s| ("services", s)).collect(),
            "book" => self.vouchers().filter(|v| v.s("dir") != "none" && self.book.left(v) <= 0).map(|v| ("vouchers", v)).collect(),
            _ => vec![],
        }
    }

    fn matched(&self) -> Value {
        let n = |g: &str| self.fitting(g).len();
        let (shares, spending, signs, book) = (n("shares"), n("spending"), n("signs"), n("book"));
        json!({ "total": shares + spending + signs + book, "shares": shares, "spending": spending, "signs": signs, "book": book })
    }

    fn counts(&self) -> Value {
        let n = |state: &str| self.issues.iter().filter(|i| i.state == state).count();
        let reasoned: i64 = self.issues.iter().filter(|i| i.state == "reason").filter_map(|i| i.amount).map(i64::abs).sum();
        json!({ "open": n("open"), "waiting": n("waiting"), "reason": n("reason"), "reason_amount": reasoned })
    }

    /// The row's item, for the dot beside it in the data.
    pub fn issue_of(&self) -> HashMap<(&'static str, i64), &str> {
        let mut out = HashMap::new();
        let entries: HashMap<i64, &Row> = self.entries().map(|e| (e.i("id"), e)).collect();
        let mut seen = HashSet::new();
        for i in self.issues.iter().filter(|i| i.state != "reason") {
            let id: i64 = i.key.rsplit('-').next().and_then(|s| s.parse().ok()).unwrap_or(0);
            let table = match i.kind {
                "share" => "share_entries",
                "stray" | "tx" => "bank_txs",
                "sign" => "services",
                "voucher" | "approval" => "vouchers",
                "doc" => "reported",
                "balance" => "",
                _ => continue,
            };
            if table.is_empty() {
                if let Some(t) = &self.last_tx {
                    out.entry(("bank_txs", t.i("id"))).or_insert(i.key.as_str());
                }
                continue;
            }
            out.insert((table, id), i.key.as_str());
            if i.kind == "share"
                && let Some(e) = entries.get(&id)
                && seen.insert((self.share.left(e), e.s("month"), e.s("date")))
            {
                for (_, n) in self.near_deposits(e) {
                    out.entry(("bank_txs", self.near_txs[*n].i("id"))).or_insert(i.key.as_str());
                }
            }
        }
        out
    }

    /// What `state` says about the month while it is open, and what is fixed when it closes.
    pub fn view(&self) -> Value {
        json!({ "strip": self.strip(), "issues": self.issues.iter().map(Issue::json).collect::<Vec<_>>(), "matched": self.matched(), "counts": self.counts() })
    }
}

fn codes(c: &Connection, org: i64, month: &str) -> Out<Vec<Code>> {
    const OF_MONTH: &str = "SELECT code FROM card_payments WHERE org = ?1 GROUP BY code HAVING min(substr(date, 1, 7)) = ?2";
    let mut out: BTreeMap<String, Code> = BTreeMap::new();
    for p in load(c, "card_payments", &format!("WHERE org = ?1 AND code IN ({OF_MONTH}) ORDER BY date, id"), (org, month))? {
        out.entry(p.s("code").into()).or_default().payments.push(p);
    }
    let alone = "month = ?2 AND code NOT IN (SELECT code FROM card_payments WHERE org = ?1)";
    for a in load(c, "allocations", &format!("WHERE org = ?1 AND (code IN ({OF_MONTH}) OR ({alone})) ORDER BY id"), (org, month))? {
        out.entry(a.s("code").into()).or_default().shares.push(a);
    }
    Ok(out.into_iter().map(|(code, x)| Code { code, ..x }).collect())
}

/// The answer a closed month was closed with.
pub fn frozen(row: Option<&Row>, column: &str) -> Option<Value> {
    row.map(|r| r.s(column)).filter(|s| !s.is_empty()).and_then(|s| serde_json::from_str(s).ok())
}
