//! What the screens and the tools read, in the shapes both know.
use crate::book::{self, Book, Check, Standing, is_gap};
use crate::coop::{Data, Deposit, Kind, Member, Refund, norm};
use crate::day;
use crate::matching::{self, Cand, Names};
use crate::rpc::{Out, user};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

pub const TODO_MOST: usize = 10;
const FOUND: usize = 20;

pub struct View<'a> {
    pub data: &'a Data,
    pub today: &'a str,
    /// Today's figures: candidates and people outside a dated list go by them.
    pub book: Book,
    pub names: Names<'a>,
    gaps: HashMap<i64, Vec<i64>>,
}

/// The day asked for. Empty or later than today: today.
pub fn day_of(text: &str, today: &str) -> Out<String> {
    if text.is_empty() {
        return Ok(today.into());
    }
    let d = day::parse(text).map(day::text).ok_or_else(|| user("error.date_bad"))?;
    Ok(if d.as_str() > today { today.into() } else { d })
}

/// A first day: empty is the beginning.
pub fn from_of(text: &str) -> Out<String> {
    if text.is_empty() { Ok(String::new()) } else { day::parse(text).map(day::text).ok_or_else(|| user("error.date_bad")) }
}

pub fn person(m: &Member, s: &Standing) -> Value {
    json!({ "id": m.id, "no": m.no, "name": m.name, "phone4": m.phone4, "status": s.status() })
}

fn total<'a>(rows: impl Iterator<Item = &'a Standing>) -> Value {
    let (mut shares, mut book, mut confirmed) = (0, 0, 0);
    for s in rows {
        shares += s.shares;
        book += s.book;
        confirmed += s.confirmed();
    }
    json!({ "shares": shares, "book": book, "confirmed": confirmed, "gap": confirmed - book })
}

fn meets(q: &str, texts: &[&str]) -> bool {
    q.is_empty() || texts.iter().any(|t| norm(t).contains(q))
}

fn finds(m: &Member, q: &str) -> bool {
    meets(q, &[&m.name, &m.no, &m.phone4]) || m.aliases.iter().any(|a| norm(a).contains(q))
}

/// `50,000` finds amounts that begin with it.
fn sum_like(q: &str, amount: i64, digits: u32) -> bool {
    let bare: String = q.chars().filter(|c| !matches!(c, ',' | '.' | '원' | '₩' | '$' | '€' | '¥')).collect();
    let whole = amount / 10i64.pow(digits);
    !bare.is_empty() && bare.chars().all(|c| c.is_ascii_digit()) && (whole.to_string().starts_with(&bare) || amount.to_string() == bare)
}

type HeldFor = HashMap<i64, (i64, Vec<i64>)>;

impl<'a> View<'a> {
    pub fn new(data: &'a Data, today: &'a str) -> Self {
        let book = Book::new(data, today);
        let gaps = matching::by_gap(data, &book);
        View { data, today, names: Names::new(data), book, gaps }
    }

    pub fn person(&self, id: i64) -> Value {
        self.data.members.get(&id).map_or(Value::Null, |m| {
            let mut v = person(m, self.book.get(id));
            v["same_name"] = json!(matching::same_name(&self.names, m));
            v
        })
    }

    fn standing(&self, at: &str) -> Book {
        Book::new(self.data, at)
    }

    fn held_for(&self, at: &str) -> HeldFor {
        matching::held_for(self.data, &self.names, &self.book, at)
    }

    pub fn state(&self, rev: i64, lang: &str) -> Value {
        let d = self.data;
        let own = crate::coop::currency_of(lang);
        let setup = d.setup.as_ref().map(|s| json!({ "kind": s.kind, "unit": s.unit, "currency": s.currency }));
        json!({
            "rev": rev, "today": self.today, "digits": crate::coop::digits(d.setup.as_ref().map_or(own, |s| &s.currency)), "setup": setup,
            "sample": d.has_sample(), "can_sample": d.can_sample(), "has_money": d.has_money(), "currency": own,
            "counts": { "members": self.book.totals().0, "deposits": d.deposits.len(), "refunds": d.refunds.len(), "held": d.deposits.values().filter(|d| d.held()).count(), "gaps": self.book.gap_counts(d)["gap"] }
        })
    }

    /// What to do next about one member. Only for a difference, and for money still to be given back.
    fn next(&self, m: &Member, book: &Book, held: &HeldFor) -> Value {
        let (s, state) = (book.get(m.id), book.state(m));
        let next = |key: &str, n: i64, money: i64| json!({ "key": key, "n": n, "money": money });
        if state == "pending" {
            return next("refund", 0, s.pending(book.unit));
        }
        if !is_gap(state) {
            return Value::Null;
        }
        let odd = s.gap() - s.pending(book.unit);
        let waits = held.get(&m.id).map_or(0, |h| h.0);
        if s.confirmed() < 0 || s.closed > s.reduced * book.unit {
            next("over", 0, s.gap().abs())
        } else if odd < 0 && waits > 0 {
            next("held", waits, -odd)
        } else if odd < 0 {
            next("wait", 0, -odd)
        } else if book.unit > 0 && odd % book.unit == 0 {
            next("add", odd / book.unit, odd)
        } else {
            next("fee", 0, odd)
        }
    }

    pub fn member(&self, m: &Member, book: &Book, held: &HeldFor) -> Value {
        let s = book.get(m.id);
        let mut v = person(m, s);
        let more = json!({
            "ver": m.ver, "aliases": m.aliases, "due": m.due, "note": m.note, "joined": s.joined, "left": s.left, "shares": s.shares, "book": s.book,
            "confirmed": s.confirmed(), "gap": s.gap(), "state": book.state(m), "pending": s.pending(book.unit), "same_name": matching::same_name(&self.names, m), "next": self.next(m, book, held)
        });
        v.as_object_mut().unwrap().extend(more.as_object().cloned().unwrap_or_default());
        v
    }

    pub fn members(&self, args: &Value) -> Out<Value> {
        let get = |k: &str| args[k].as_str().unwrap_or_default().trim();
        let at = day_of(get("at"), self.today)?;
        let (from, to) = (from_of(get("joined_from"))?, from_of(get("joined_to"))?);
        let book = self.standing(&at);
        let held = self.held_for(&at);
        let q = norm(get("q"));
        let there: Vec<&Member> = self.data.ordered().into_iter().filter(|m| book.get(m.id).joined.as_ref().is_some_and(|j| *j <= at)).collect();
        let status = |m: &Member| book.get(m.id).status();
        let within = |m: &Member| book.get(m.id).joined.as_ref().is_some_and(|j| (from.is_empty() || *j >= from) && (to.is_empty() || *j <= to));
        let want = get("status");
        let rows: Vec<&&Member> = there.iter().filter(|m| (want.is_empty() || want == "all" || want == status(m)) && within(m) && finds(m, &q)).collect();
        let ins = there.iter().filter(|m| status(m) == "in").count();
        let (members, shares, amount) = book.totals();
        Ok(json!({
            "at": at, "counts": { "in": ins, "out": there.len() - ins, "all": there.len() },
            "rows": rows.iter().map(|m| self.member(m, &book, &held)).collect::<Vec<_>>(),
            "total": total(rows.iter().map(|m| book.get(m.id))), "day": { "members": members, "shares": shares, "amount": amount }
        }))
    }

    /// For picking one. Nothing typed yet: those with a difference first.
    pub fn people(&self, q: &str) -> Value {
        let q = norm(q);
        let mut all: Vec<&Member> = self.data.ordered().into_iter().filter(|m| finds(m, &q)).collect();
        all.sort_by_key(|m| {
            let name = norm(&m.name);
            let fits = if q.is_empty() || name == q || m.no == q { 0 } else { 1 + u8::from(!name.starts_with(&q)) };
            (fits, !is_gap(self.book.state(m)), !self.book.get(m.id).is_in)
        });
        json!({ "rows": all.iter().take(FOUND).map(|m| self.person(m.id)).collect::<Vec<_>>() })
    }

    pub fn one(&self, id: i64, at: &str, log: Vec<Value>) -> Out<Value> {
        let m = self.data.members.get(&id).ok_or_else(|| user("error.gone"))?;
        let at = day_of(at, self.today)?;
        let book = self.standing(&at);
        let s = book.get(id);
        // The screen warns of a limit in Korean law.
        let pct = book.over_thirty(id).filter(|_| self.data.currency() == "KRW");
        let mut held = 0;
        let changes: Vec<Value> = self
            .data
            .history(id)
            .into_iter()
            .map(|c| {
                let delta = book::delta(c.kind, c.shares, held);
                held += delta;
                json!({ "id": c.id, "ver": c.ver, "date": c.date, "kind": c.kind.name(), "shares": c.shares, "delta": delta, "left": held })
            })
            .collect();
        let first = self.data.history(id).iter().find(|c| c.kind == Kind::Join).map(|c| c.id);
        let mine: Vec<&Deposit> = self.newest().into_iter().filter(|d| d.parts.iter().any(|p| p.member == Some(id))).collect();
        let deposits: Vec<Value> = mine
            .iter()
            .map(|d| {
                let mut v = self.deposit(d);
                v["mine"] = json!(d.parts.iter().filter(|p| p.member == Some(id) && p.kind == "share").map(|p| p.amount).sum::<i64>());
                v
            })
            .collect();
        let by_hand = self.data.fees.values().filter(|f| f.member == id).map(|f| json!({ "id": f.id, "ver": f.ver, "deposit_id": null, "date": f.date, "kind": f.kind, "amount": f.amount, "note": f.note }));
        let by_bank = mine.iter().flat_map(|d| {
            let fees = d.parts.iter().filter(|p| p.member == Some(id) && matches!(p.kind.as_str(), "fee" | "annual"));
            fees.map(|p| json!({ "id": null, "ver": d.ver, "deposit_id": d.id, "date": d.date, "kind": p.kind, "amount": p.amount, "note": p.note }))
        });
        let mut fees: Vec<Value> = by_hand.chain(by_bank).collect();
        fees.sort_by(|a, b| b["date"].as_str().cmp(&a["date"].as_str()));
        Ok(json!({
            "member": self.member(m, &book, &self.held_for(&at)), "pct": pct, "stake": s.closed - s.paid,
            "changes": changes, "first": first, "deposits": deposits, "refunds": self.refunds_of(|r| r.member == id), "fees": fees, "log": log
        }))
    }

    pub fn over_thirty(&self, id: i64, at: &str) -> Out<Option<i64>> {
        Ok(self.standing(&day_of(at, self.today)?).over_thirty(id))
    }

    // ---------- deposits ----------
    fn newest(&self) -> Vec<&'a Deposit> {
        let mut all: Vec<&Deposit> = self.data.deposits.values().collect();
        all.sort_by(|a, b| (&b.date, &b.time, b.id).cmp(&(&a.date, &a.time, a.id)));
        all
    }

    pub fn cands(&self, d: &Deposit, reasons: &[&str]) -> Vec<Cand> {
        self.names.cands(d, reasons, &self.book, &self.gaps)
    }

    fn cand(&self, d: &Deposit, c: &Cand) -> Value {
        let s = self.book.get(c.member);
        let mut vars = Map::new();
        let told = [("money", c.money.map(Value::from)), ("note", c.note.clone().map(Value::from)), ("date", c.date.clone().map(Value::from))];
        vars.extend(told.into_iter().filter_map(|(k, v)| Some((k.to_string(), v?))));
        json!({ "member": self.person(c.member), "book": s.book, "confirmed": s.confirmed(), "gap": s.gap(), "after": s.gap() + d.amount, "why": c.why, "vars": vars })
    }

    pub fn deposit(&self, d: &Deposit) -> Value {
        let who = |id: Option<i64>| id.map_or(Value::Null, |id| self.person(id));
        let parts: Vec<Value> = d.parts.iter().map(|p| json!({ "kind": p.kind, "member": who(p.member), "amount": p.amount, "note": p.note })).collect();
        let (mut reasons, mut cands, mut fill, mut hint) = (vec![], vec![], vec![], Value::Null);
        if d.held() {
            reasons = self.names.reasons(d);
            let found = self.cands(d, &reasons);
            fill = self.names.fill(d, &reasons, &found, &self.book).into_iter().map(|(kind, m, amount)| json!({ "kind": kind, "member": who(m), "amount": amount })).collect();
            cands = found.iter().map(|c| self.cand(d, c)).collect();
            if let Some(h) = &d.hint {
                let parts: Vec<Value> = h["parts"].as_array().into_iter().flatten().map(|p| json!({ "kind": p["kind"], "member": who(p["member"].as_i64()), "amount": p["amount"], "note": p["note"] })).collect();
                hint = json!({ "parts": parts, "why": h["why"] });
            }
        }
        json!({
            "id": d.id, "ver": d.ver, "date": d.date, "time": d.time, "name": d.name, "amount": d.amount, "memo": d.memo, "state": d.state(), "by": d.by,
            "reasons": reasons, "parts": parts, "cands": cands, "fill": fill, "hint": hint
        })
    }

    pub fn deposits(&self, args: &Value) -> Value {
        let get = |k: &str| args[k].as_str().unwrap_or_default().trim();
        let (state, reason, q) = (get("state"), get("reason"), norm(get("q")));
        let member = args["member_id"].as_i64();
        let most = args["limit"].as_u64().filter(|n| *n > 0).unwrap_or(100) as usize;
        let mut counts = json!({ "held": 0, "ok": 0, "out": 0, "all": self.data.deposits.len() });
        let mut why: std::collections::BTreeMap<&str, i64> = Default::default();
        let mut rows = vec![];
        let mut more = false;
        for d in self.newest() {
            let now = d.state();
            counts[now] = json!(counts[now].as_i64().unwrap_or(0) + 1);
            let reasons = if d.held() { self.names.reasons(d) } else { vec![] };
            for r in &reasons {
                *why.entry(r).or_default() += 1;
            }
            let linked = || d.parts.iter().filter_map(|p| p.member).any(|m| self.data.members.get(&m).is_some_and(|m| finds(m, &q)));
            let named = || match member {
                None => true,
                Some(m) if d.held() => self.cands(d, &reasons).iter().any(|c| c.member == m),
                Some(m) => d.parts.iter().any(|p| p.member == Some(m)),
            };
            let wanted = (state.is_empty() || state == "all" || state == now) && (reason.is_empty() || reasons.contains(&reason));
            if !wanted || !(meets(&q, &[&d.name, &d.memo]) || sum_like(&q, d.amount, self.data.digits()) || linked()) || !named() {
                continue;
            }
            if rows.len() < most { rows.push(self.deposit(d)) } else { more = true }
        }
        json!({ "counts": counts, "reasons": why, "rows": rows, "more": more })
    }

    // ---------- refunds ----------
    pub fn refund(&self, r: &Refund) -> Value {
        json!({ "id": r.id, "ver": r.ver, "date": r.date, "member": self.person(r.member), "paid": r.paid, "closed": r.closed, "note": r.note })
    }

    fn refunds_of(&self, keep: impl Fn(&Refund) -> bool) -> Vec<Value> {
        let mut all: Vec<&Refund> = self.data.refunds.values().filter(|r| keep(r)).collect();
        all.sort_by(|a, b| (&b.date, b.id).cmp(&(&a.date, a.id)));
        all.into_iter().map(|r| self.refund(r)).collect()
    }

    pub fn refunds(&self, q: &str) -> Value {
        let q = norm(q);
        let keep = |r: &Refund| meets(&q, &[&r.note]) || sum_like(&q, r.paid, self.data.digits()) || self.data.members.get(&r.member).is_some_and(|m| finds(m, &q));
        let kept: Vec<&Refund> = self.data.refunds.values().filter(|r| keep(r)).collect();
        json!({ "rows": self.refunds_of(keep), "paid": kept.iter().map(|r| r.paid).sum::<i64>(), "closed": kept.iter().map(|r| r.closed).sum::<i64>() })
    }

    pub fn refund_suggest(&self, member: i64, date: &str) -> Out<Value> {
        if !self.data.members.contains_key(&member) {
            return Err(user("error.gone"));
        }
        let book = self.standing(&day_of(date, self.today)?);
        let s = book.get(member);
        Ok(json!({ "pending": s.pending(book.unit), "confirmed": s.confirmed() }))
    }

    // ---------- the whole ----------
    pub fn home(&self, from: &str, to: &str, by_year: bool) -> Out<Value> {
        let to = day_of(to, self.today)?;
        let from = from_of(from)?;
        if from > to {
            return Err(user("error.date_bad"));
        }
        let book = self.standing(&to);
        let (members, shares, amount) = book.totals();
        let (mut joined, mut left, mut up, mut down) = (0, 0, 0, 0);
        for m in book::moves(self.data, &from, &to).values() {
            (joined, left, up, down) = (joined + m.joined, left + m.left, up + m.up, down + m.down);
        }
        let unit = book.unit;
        let held: Vec<Value> = self.newest().into_iter().filter(|d| d.held() && d.date <= to).take(5).map(|d| self.deposit(d)).collect();
        let (joins, net) = book::series(self.data, &to, by_year);
        let deposits = !self.data.deposits.is_empty();
        Ok(json!({
            "from": from, "to": to, "members": members, "shares": shares, "amount": amount, "joined": joined, "left": left, "shares_up": up, "shares_down": down,
            "amount_up": up * unit, "amount_down": down * unit, "check": Check::new(self.data, &to).json(), "gaps": book.gap_counts(self.data), "held": held, "joins": joins, "net": net,
            "steps": { "members": !self.data.members.is_empty(), "deposits": deposits, "held": deposits && !self.data.deposits.values().any(Deposit::held) }
        }))
    }

    pub fn gaps(&self, at: &str, show: &str, left: bool) -> Out<Value> {
        let at = day_of(at, self.today)?;
        let book = self.standing(&at);
        let held = self.held_for(&at);
        let there = |s: &Standing| s.joined.as_ref().is_some_and(|j| *j <= at) || s.gap() != 0;
        let wanted = |m: &Member| {
            let (s, state) = (book.get(m.id), book.state(m));
            match show {
                // Someone who left and is square is only in the way.
                "all" => there(s) && (left || s.is_in || state != "ok"),
                "pending" | "paying" => state == show,
                _ => is_gap(state),
            }
        };
        let rows: Vec<&Member> = self.data.ordered().into_iter().filter(|m| wanted(m)).collect();
        Ok(json!({
            "at": at, "counts": book.gap_counts(self.data), "rows": rows.iter().map(|m| self.member(m, &book, &held)).collect::<Vec<_>>(),
            "total": total(rows.iter().map(|m| book.get(m.id))), "check": Check::new(self.data, &at).json(), "todo": { "by": "rules", "rows": self.todo(&book, &held) }
        }))
    }

    /// The rules' own list, the most pressing kind first and the larger sum first.
    pub fn todo(&self, book: &Book, held: &HeldFor) -> Vec<Value> {
        let rank = |key: &str| ["over", "held", "wait", "add", "fee", "refund"].iter().position(|k| *k == key);
        let mut all: Vec<(usize, i64, Value)> = vec![];
        for m in self.data.ordered() {
            let next = self.next(m, book, held);
            if let Some(r) = next["key"].as_str().and_then(rank) {
                let deposit = held.get(&m.id).filter(|_| next["key"] == "held").and_then(|h| h.1.last());
                all.push((r, -next["money"].as_i64().unwrap_or(0), json!({ "text": null, "next": next, "member": self.person(m.id), "deposit_id": deposit })));
            }
        }
        all.sort_by_key(|(rank, money, _)| (*rank, *money));
        all.into_iter().take(TODO_MOST).map(|(_, _, v)| v).collect()
    }

    pub fn todo_at(&self, at: &str) -> Out<(Book, HeldFor)> {
        let at = day_of(at, self.today)?;
        Ok((self.standing(&at), self.held_for(&at)))
    }

    pub fn moves(&self, from: &str, to: &str) -> Out<Value> {
        let to = day_of(to, self.today)?;
        let from = from_of(from)?;
        if from > to {
            return Err(user("error.date_bad"));
        }
        let book = self.standing(&to);
        let all = book::moves(self.data, &from, &to);
        let (mut open, mut up, mut down) = (0, 0, 0);
        let mut rows = vec![];
        for m in self.data.ordered() {
            let Some(v) = all.get(&m.id).filter(|v| !v.lines.is_empty() || v.close() != 0) else { continue };
            (open, up, down) = (open + v.open, up + v.up, down + v.down);
            let lines: Vec<Value> = v.lines.iter().map(|(date, kind, delta)| json!({ "date": date, "kind": kind.name(), "delta": delta })).collect();
            rows.push(json!({ "member": person(m, book.get(m.id)), "open": v.open, "up": v.up, "down": v.down, "close": v.close(), "lines": lines }));
        }
        Ok(json!({ "from": from, "to": to, "unit": book.unit, "rows": rows, "total": { "open": open, "up": up, "down": down, "close": open + up - down } }))
    }
}
