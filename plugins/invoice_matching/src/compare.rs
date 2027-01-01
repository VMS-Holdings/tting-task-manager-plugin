//! The rules: is an invoice right, and if not, what differs and by how much. Nothing here reads or writes the storage, and no AI is asked.
use crate::model::{Invoice, Limits, Line, Order, OrderLine, Reason};
use crate::num::{self, Dec, money_dec, money_text};
use crate::words;
use crate::world::{Billed, CostKey, Fleet, World, base_lines, base_total};
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

/// One row of order against invoice.
#[derive(Clone, Debug)]
pub struct Head {
    pub field: &'static str,
    pub order: Option<String>,
    pub invoice: Option<String>,
    pub diff: Option<String>,
    pub percent: Option<String>,
    /// `None`: nothing to compare.
    pub ok: Option<bool>,
}

/// What one line comes to beside its order line or its cost.
#[derive(Clone, Debug, Default)]
pub struct Seen {
    pub why: Vec<&'static str>,
    pub billed_before: Option<Dec>,
    pub left: Option<Dec>,
    pub diff: Option<i64>,
    pub percent: Option<Dec>,
    pub extra: bool,
}

#[derive(Clone, Debug)]
pub struct CostSeen {
    pub key: CostKey,
    pub id: Option<i64>,
    pub ship: String,
    pub voyage: String,
    pub revised: Option<i64>,
    pub before: i64,
    pub now: Option<i64>,
    pub left: Option<i64>,
    pub lines: Vec<i64>,
}

#[derive(Clone, Debug, Default)]
pub struct AccountSeen {
    /// same | first | changed | none
    pub status: &'static str,
    pub was: Option<String>,
    pub checked: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Found {
    /// ok | look | stop | none
    pub result: &'static str,
    pub reasons: Vec<Reason>,
    pub notes: Vec<Reason>,
    pub head: Vec<Head>,
    pub lines: Vec<Seen>,
    pub costs: Vec<CostSeen>,
    pub account: AccountSeen,
    pub base_total: Option<i64>,
    pub order_missing: bool,
    pub twin: Option<(i64, String, &'static str)>,
    /// Whether what was received is known for any line that is billed.
    pub received_known: bool,
}

impl Found {
    pub fn has(&self, codes: &[&str]) -> bool {
        self.reasons.iter().any(|r| codes.contains(&r.code.as_str()))
    }

    pub fn missing(&self) -> bool {
        self.has(&["missing"])
    }

    pub fn right(&self) -> usize {
        self.lines.iter().filter(|l| l.why.is_empty()).count()
    }
}

/// A reason with its place: the kind of trouble first, the larger amount first within it.
struct Ranked(u8, i128, Reason);

struct Check<'a> {
    v: &'a Invoice,
    w: &'a World,
    fleet: &'a Fleet,
    limits: &'a Limits,
    cur: &'a str,
    refund: bool,
    found: Found,
    ranked: Vec<Ranked>,
    /// A limit in money was left out for want of a rate.
    percent_only: bool,
}

pub fn compare(v: &Invoice, w: &World, fleet: &Fleet, limits: &Limits) -> Found {
    let refund = v.total.or_else(|| v.line_sum()).is_some_and(|t| t < 0);
    let mut k = Check { v, w, fleet, limits, cur: &v.currency, refund, found: Found { lines: vec![Seen::default(); v.lines.len()], ..Found::default() }, ranked: vec![], percent_only: false };
    k.found.base_total = base_total(v, &limits.base);
    k.found.order_missing = w.order_missing;
    k.account();
    k.twins();
    k.missing();
    if let Some(o) = &w.order {
        k.order_lines(o);
    }
    k.head();
    k.costs();
    k.sums();
    k.finish()
}

/// Order and invoice in one currency, and both written.
fn comparable(o: &Order, cur: &str) -> bool {
    !cur.is_empty() && o.currency == cur
}

/// What one piece cost, for the comparison with the price of the order. The written price counts when it explains the amount.
pub fn real_price(l: &Line, order_price: Dec, cur: &str) -> Option<Dec> {
    let (net, qty) = (l.net(cur), l.qty.map(Dec::abs).filter(|q| !q.is_zero()));
    let (Some(net), Some(qty)) = (net.map(|n| money_dec(n.into(), cur).abs()), qty) else {
        return if l.qty.is_some_and(Dec::is_zero) { None } else { l.price.map(Dec::abs) };
    };
    let explains = |p: Dec| p.mul(qty).and_then(|x| x.round(num::digits(cur))).and_then(|x| x.sub(net)).is_some_and(|d| d.abs() <= num::slack(Some(p), Some(qty)));
    match l.price.map(Dec::abs) {
        Some(p) if explains(p) => Some(p),
        _ if explains(order_price) => Some(order_price),
        _ => net.div(qty, 8),
    }
}

impl Check<'_> {
    fn say(&mut self, rank: u8, size: i128, r: Reason) {
        self.ranked.push(Ranked(rank, size, r));
    }

    fn note(&mut self, code: &str) {
        self.found.notes.push(Reason::new(code, json!({})));
    }

    fn account(&mut self) {
        let v = self.v;
        let key = words::account_key(&v.account);
        if key.is_empty() {
            self.found.account.status = "none";
            return;
        }
        let known = &self.w.accounts;
        if known.is_empty() {
            self.found.account.status = "first";
            self.found.notes.push(Reason::new("first_account", json!({})).field("account"));
        } else if known.iter().any(|a| a.key == key) {
            self.found.account.status = "same";
        } else {
            let checked = words::account_key(&v.account_ok) == key;
            self.found.account = AccountSeen { status: "changed", was: known.first().map(|a| a.account.clone()), checked };
            if !checked {
                self.say(0, 0, Reason::new("account_changed", json!({})).field("account"));
            }
        }
    }

    fn twins(&mut self) {
        let vars = |t: &crate::world::Twin| json!({ "number": t.number, "id": t.id });
        let find = |same: bool, rejected: bool| self.w.twins.iter().find(|t| t.same_number == same && t.rejected == rejected);
        let (same, alike, rejected) = (find(true, false), find(false, false), find(true, true));
        if let Some(t) = same {
            self.found.twin = Some((t.id, t.number.clone(), "same_number"));
            self.say(3, 0, Reason::new("same_number", vars(t)).field("number"));
        } else if let Some(t) = alike {
            self.found.twin = Some((t.id, t.number.clone(), "alike"));
            self.say(3, 0, Reason::new("alike", vars(t)).field("number"));
        } else if let Some(t) = rejected {
            self.found.notes.push(Reason::new("same_rejected", vars(t)).field("number"));
        }
    }

    fn missing(&mut self) {
        let v = self.v;
        let fields = [
            ("supplier", v.supplier_id.is_none()), ("number", v.number.is_empty()), ("order_no", v.mode == "order" && v.order_no.is_empty()), ("issued", v.issued.is_none()),
            ("currency", v.currency.is_empty()), ("total", v.total.is_none()), ("lines", v.lines.is_empty()),
        ];
        for (f, _) in fields.iter().filter(|(_, empty)| *empty) {
            self.say(4, 0, Reason::new("missing", json!({ "field": f })).field(f));
        }
        for l in v.lines.iter().filter(|l| l.net(self.cur).is_none()) {
            self.say(4, 0, Reason::new("missing", json!({ "field": "amount" })).line(l.id).field("amount"));
        }
    }

    fn money(&self, minor: i128) -> String {
        money_text(minor, self.cur)
    }

    /// Whether `excess` over `whole` is beyond the limit for amounts.
    fn beyond_amount(&mut self, excess: Dec, whole: Dec) -> bool {
        if excess <= Dec::ZERO {
            return false;
        }
        let percent = num::beyond(excess, whole, self.limits.percent);
        if self.limits.how == "percent" {
            return percent;
        }
        let Some(rate) = self.v.rate_into(&self.limits.base) else {
            self.percent_only = true;
            return percent;
        };
        let most = money_dec(self.limits.money.into(), &self.limits.base);
        let money = excess.mul(rate).is_none_or(|e| e > most);
        if self.limits.how == "money" { money } else { percent || money }
    }

    fn order_lines(&mut self, o: &Order) {
        let mut groups: Vec<(&OrderLine, Vec<usize>)> = vec![];
        for (i, l) in self.v.lines.iter().enumerate() {
            match l.order_line.and_then(|id| o.line(id)) {
                Some(on) => match groups.iter_mut().find(|(x, _)| x.id == on.id) {
                    Some((_, of)) => of.push(i),
                    None => groups.push((on, vec![i])),
                },
                None => {
                    let net = l.net(self.cur);
                    self.found.lines[i] = Seen { why: vec!["extra_line"], extra: true, diff: net, ..Seen::default() };
                    self.say(6, net.unwrap_or(0).into(), Reason::new("extra_line", json!({ "text": l.text })).line(l.id));
                }
            }
        }
        for (on, of) in &groups {
            self.pair(o, on, of);
        }
        let short = |l: &OrderLine| {
            let before = self.w.earlier.lines.get(&l.id).copied().unwrap_or_default();
            match groups.iter().find(|(x, _)| x.id == l.id) {
                Some((_, of)) => self.found.lines[of[0]].left.is_some_and(|n| n > Dec::ZERO),
                None => l.qty.map_or(before.amount == 0, |q| before.qty < q),
            }
        };
        if !self.refund && !groups.is_empty() && o.lines.iter().any(short) {
            self.note("partial");
        }
    }

    /// All lines of the invoice that stand for one line of the order.
    fn pair(&mut self, o: &Order, on: &OrderLine, of: &[usize]) {
        let (v, cur) = (self.v, self.cur);
        let before = self.w.earlier.lines.get(&on.id).copied().unwrap_or_default();
        let (first, money) = (&v.lines[of[0]], comparable(o, cur));
        let mut why: Vec<Vec<&'static str>> = vec![vec![]; of.len()];
        let units: Vec<bool> = of.iter().map(|i| words::same_unit(&on.unit, &v.lines[*i].unit)).collect();
        for (n, i) in of.iter().enumerate() {
            let l = &v.lines[*i];
            if !units[n] {
                why[n].push("line_unit");
                self.say(6, 0, Reason::new("line_unit", json!({ "text": l.text, "order": on.unit, "invoice": l.unit })).line(l.id));
            } else if money && let Some(code) = self.price(*i, on) {
                why[n].push(code);
            }
        }
        let qty = of.iter().zip(&units).filter(|(_, same)| **same).try_fold(before.qty, |sum, (i, _)| sum.add(v.lines[*i].signed_qty(cur)?));
        let known = units.iter().all(|same| *same);
        for (code, most) in [("line_qty", on.qty), ("line_received", on.received)] {
            if let (Some(sum), Some(most), true, false) = (qty, most, known, self.refund)
                && sum > most
            {
                let over = sum.sub(most).unwrap_or(Dec::ZERO).trim();
                why.iter_mut().for_each(|w| w.push(code));
                self.say(6, 0, Reason::new(code, json!({ "text": first.text, "qty": over.to_string() })).line(first.id));
            }
        }
        self.found.received_known |= on.received.is_some();
        let over = if money { self.amount(on, of, &before) } else { None };
        if over.is_some_and(|(_, beyond)| beyond) {
            why.iter_mut().for_each(|w| w.push("line_amount"));
        }
        for (n, i) in of.iter().enumerate() {
            let l = &v.lines[*i];
            let expected = on.price.zip(l.qty).and_then(|(p, q)| p.mul(q.abs())?.minor(num::digits(cur)));
            let diff = match (over, l.net(cur), expected) {
                _ if !money => None,
                (Some((excess, _)), _, _) if excess > 0 && of.len() == 1 && before.amount != 0 => Some(excess),
                (_, Some(net), Some(x)) if units[n] => i64::try_from(i128::from(net) - if net < 0 { -x } else { x }).ok(),
                (_, Some(net), _) => on.net(cur).map(|x| net.saturating_sub(x)),
                _ => None,
            };
            let seen = &mut self.found.lines[*i];
            seen.why.append(&mut why[n]);
            seen.billed_before = Some(before.qty.trim()).filter(|q| !q.is_zero());
            seen.left = if known { on.qty.zip(qty).and_then(|(all, sum)| all.sub(sum)).map(Dec::trim) } else { None };
            seen.diff = diff;
        }
    }

    fn price(&mut self, i: usize, on: &OrderLine) -> Option<&'static str> {
        let l = &self.v.lines[i];
        let order = on.price?;
        let real = real_price(l, order, self.cur)?;
        let more = real.sub(order)?;
        let size = l.net(self.cur).unwrap_or(0).into();
        if order.is_zero() {
            if real > Dec::ZERO {
                self.say(6, size, Reason::new("line_price_new", json!({ "text": l.text })).line(l.id));
                return Some("line_price_new");
            }
            return None;
        }
        let percent = num::percent(more, order)?;
        self.found.lines[i].percent = Some(percent).filter(|p| !p.is_zero());
        if !num::beyond(more, order, self.limits.price) {
            return None;
        }
        let whole = more.mul(l.qty.unwrap_or(Dec::int(1)).abs()).and_then(|d| d.minor(num::digits(self.cur))).unwrap_or(0);
        self.say(6, whole, Reason::new("line_price", json!({ "text": l.text, "percent": percent.to_string(), "amount": more.trim().to_string() })).line(l.id));
        Some("line_price")
    }

    /// How far the order line is overbilled so far, and whether that is beyond the limit.
    fn amount(&mut self, on: &OrderLine, of: &[usize], before: &Billed) -> Option<(i64, bool)> {
        let v = self.v;
        let whole = on.net(self.cur)?;
        let sum = of.iter().try_fold(before.amount, |sum, i| sum.checked_add(v.lines[*i].net(self.cur)?))?;
        let excess = sum.checked_sub(whole)?;
        let slack = of.iter().try_fold(before.slack, |s, i| s.add(num::slack(v.lines[*i].price, v.lines[*i].qty)))?;
        let over = money_dec(excess.into(), self.cur);
        if self.refund || over <= slack || !self.beyond_amount(over, money_dec(whole.into(), self.cur)) {
            return Some((excess, false));
        }
        let first = &v.lines[of[0]];
        self.say(6, excess.into(), Reason::new("line_amount", json!({ "text": first.text, "amount": self.money(excess.into()), "currency": self.cur })).line(first.id));
        Some((excess, true))
    }

    fn head(&mut self) {
        let (v, w) = (self.v, self.w);
        let o = w.order.as_ref();
        let filled = |t: &str| Some(t.to_string()).filter(|t| !t.is_empty());
        let mut text = |field: &'static str, order: Option<String>, invoice: Option<String>, ok: Option<bool>| self.found.head.push(Head { field, order, invoice, diff: None, percent: None, ok });
        let both = |a: &Option<String>, b: &Option<String>, same: bool| (a.is_some() && b.is_some()).then_some(same);

        let (a, b) = (o.map(|o| o.number.clone()), filled(&v.order_no));
        let same = o.is_some_and(|o| words::number_key(&o.number) == words::number_key(&v.order_no));
        // Another number under an order a person chose is their decision, not a difference.
        let ok = both(&a, &b, same).filter(|ok| *ok || !v.order_hand);
        text("order_no", a, b, ok);

        let (a, b) = (o.and_then(|o| filled(&o.supplier)), filled(&v.supplier));
        let supplier = both(&a, &b, o.is_some_and(|o| o.supplier_id == v.supplier_id));
        text("supplier", a.clone(), b, supplier);
        let (sa, sb) = (o.and_then(|o| filled(&o.ship)), filled(&v.ship));
        let ship = both(&sa, &sb, o.is_some_and(|o| self.fleet.same(&o.ship, &v.ship)));
        text("ship", sa.clone(), sb, ship);
        let (ca, cb) = (o.and_then(|o| filled(&o.currency)), filled(&v.currency));
        let currency = both(&ca, &cb, ca == cb);
        text("currency", ca.clone(), cb, currency);

        if currency == Some(false) {
            self.say(2, 0, Reason::new("currency", json!({ "order": ca, "invoice": v.currency })).field("currency"));
        }
        if supplier == Some(false) {
            self.say(5, i128::MAX, Reason::new("supplier", json!({ "order": a })).field("supplier"));
        }
        if ship == Some(false) {
            self.say(5, i128::MAX, Reason::new("ship", json!({ "order": sa })).field("ship"));
        }
        self.head_amounts();
        let extra = self.found.lines.iter().any(|l| l.extra);
        let (n, m) = (v.lines.len(), o.map(|o| o.lines.len()));
        self.found.head.push(Head {
            field: "line_count", order: m.map(|m| m.to_string()), invoice: Some(n.to_string()), diff: m.filter(|m| *m != n).map(|m| (n as i64 - m as i64).to_string()), percent: None,
            ok: m.map(|_| !extra),
        });
        if w.earlier.count > 0 {
            let total = o.filter(|o| comparable(o, self.cur)).map(|_| self.money(w.earlier.total.into()));
            self.found.head.push(Head { field: "billed_before", order: None, invoice: total, diff: None, percent: None, ok: None });
        }
    }

    fn head_amounts(&mut self) {
        let (v, w) = (self.v, self.w);
        let o = w.order.as_ref();
        let order_cur = o.map(|o| o.currency.clone()).unwrap_or_default();
        let order_text = |n: Option<i64>| n.map(|n| money_text(n.into(), &order_cur));
        let same = o.is_some_and(|o| comparable(o, self.cur));
        let slack = v.lines.iter().try_fold(w.earlier.slack, |s, l| s.add(num::slack(l.price, l.qty))).unwrap_or(Dec::ZERO);
        // A tax only the invoice has makes the two totals different things.
        let untaxed = o.is_some_and(|o| o.tax.unwrap_or(0) == 0) && v.tax.unwrap_or(0) != 0;
        let rows = [
            ("subtotal", o.and_then(Order::sub_or_sum), v.sub_or_sum(), w.earlier.subtotal, 9, "over_subtotal", true),
            ("tax", o.and_then(|o| o.tax), v.tax, 0, 0, "", false),
            ("total", o.and_then(Order::total_or_sum), v.total, w.earlier.total, 5, "over_total", !untaxed),
        ];
        for (field, a, b, before, rank, code, held) in rows {
            let mut head = Head { field, order: order_text(a), invoice: b.map(|b| self.money(b.into())), diff: None, percent: None, ok: None };
            if let (Some(a), Some(b), true) = (a, b, same) {
                let diff = i128::from(before) + i128::from(b) - i128::from(a);
                if held || field == "tax" {
                    head.diff = (diff != 0).then(|| self.money(diff));
                }
                if held {
                    let (over, whole) = (money_dec(diff, self.cur), money_dec(a.into(), self.cur));
                    let percent = (a != 0).then(|| num::percent(over, whole)).flatten();
                    head.percent = percent.filter(|p| !p.is_zero()).map(|p| p.to_string());
                    let beyond = !self.refund && over > slack && self.beyond_amount(over, whole);
                    head.ok = Some(!beyond);
                    if beyond {
                        let vars = json!({ "amount": self.money(diff), "currency": self.cur, "percent": head.percent });
                        self.say(rank, diff, Reason::new(code, vars).field(field));
                    }
                }
            }
            self.found.head.push(head);
        }
    }

    fn costs(&mut self) {
        let v = self.v;
        let by_cost = v.mode == "cost";
        let amounts = base_lines(v, &self.limits.base);
        let mut groups: Vec<(CostKey, Vec<usize>)> = vec![];
        let mut blank = 0;
        for (i, l) in v.lines.iter().enumerate() {
            if l.kind.is_empty() {
                if by_cost {
                    self.found.lines[i].why.push("cost_blank");
                    blank += 1;
                }
                continue;
            }
            let key = self.fleet.cost_key(&v.ship_of(l), &v.voyage_of(l), &l.kind);
            match groups.iter_mut().find(|(k, _)| *k == key) {
                Some((_, of)) => of.push(i),
                None => groups.push((key, vec![i])),
            }
        }
        if blank > 0 {
            self.say(12, 0, Reason::new("cost_blank", json!({ "n": blank })).field("lines"));
        }
        if by_cost && !groups.is_empty() && v.rate_into(&self.limits.base).is_none() && !v.currency.is_empty() {
            self.say(11, 0, Reason::new("no_rate", json!({})).field("rate"));
        }
        for (key, of) in groups {
            self.cost(key, &of, &amounts);
        }
    }

    fn cost(&mut self, key: CostKey, of: &[usize], amounts: &[Option<i64>]) {
        let v = self.v;
        let known = self.w.costs.get(&key);
        let first = &v.lines[of[0]];
        let now = of.iter().try_fold(0i64, |n, i| n.checked_add(amounts[*i]?));
        let left = known.zip(now).and_then(|(k, n)| k.cost.now().checked_sub(k.before)?.checked_sub(n));
        let mut mark = |code: &'static str| of.iter().for_each(|i| self.found.lines[*i].why.push(code));
        if known.is_none() {
            mark("no_expected");
            self.say(10, 0, Reason::new("no_expected", json!({ "kind": key.2 })).line(first.id));
        } else if let (Some(left), Some(now), false) = (left, now, self.refund)
            && left < 0
            && now > 0
        {
            mark("cost_over");
            let base = &self.limits.base;
            let vars = json!({ "kind": key.2, "amount": money_text(-i128::from(left), base), "currency": base });
            self.say(6, -i128::from(left), Reason::new("cost_over", vars).line(first.id));
        }
        self.found.costs.push(CostSeen {
            id: known.map(|k| k.cost.id),
            ship: known.map_or_else(|| v.ship_of(first), |k| k.cost.ship.clone()),
            voyage: known.map_or_else(|| v.voyage_of(first), |k| k.cost.voyage.clone()),
            revised: known.map(|k| k.cost.now()),
            before: known.map_or(0, |k| k.before),
            now,
            left,
            lines: of.iter().map(|i| v.lines[*i].id).collect(),
            key,
        });
    }

    fn sums(&mut self) {
        let v = self.v;
        for (i, l) in v.lines.iter().enumerate() {
            let (Some(p), Some(q), Some(amount)) = (l.price, l.qty, l.amount) else { continue };
            let Some(x) = p.mul(q).and_then(|x| x.round(num::digits(self.cur))).and_then(|x| x.sub(money_dec(l.discount.unwrap_or(0).into(), self.cur))) else { continue };
            // Money given back is written with a minus at the amount, at the quantity or at neither of the two.
            let amount = money_dec(amount.into(), self.cur);
            let off = if amount.is_neg() && !x.is_neg() { x.sub(amount.abs()) } else { x.sub(amount) };
            if off.is_none_or(|d| d.abs() > num::slack(l.price, l.qty)) {
                self.found.lines[i].why.push("line_sum");
                self.say(7, 0, Reason::new("line_sum", json!({ "text": l.text })).line(l.id));
            }
        }
        let gap = |a: i64, b: i64| (i128::from(a) - i128::from(b)).abs();
        let vars = |k: &Self, n: i128| json!({ "amount": k.money(n), "currency": k.cur });
        if let (Some(sum), Some(sub)) = (v.line_sum(), v.subtotal)
            && sum != sub
        {
            let n = gap(sum, sub);
            self.say(8, n, Reason::new("sum_lines", vars(self, n)).field("subtotal"));
        }
        if let (Some(sub), Some(total)) = (v.sub_or_sum(), v.total) {
            let n = gap(sub.saturating_add(v.tax.unwrap_or(0)), total);
            if n > 0 && v.tax.is_none() {
                self.say(8, n, Reason::new("maybe_tax", json!({})).field("tax"));
            } else if n > 0 {
                self.say(8, n, Reason::new("sum_total", vars(self, n)).field("total"));
            }
        }
        if let (Some(due), Some(issued)) = (&v.due, &v.issued)
            && due < issued
        {
            self.found.notes.push(Reason::new("due_before", json!({})).field("due"));
        }
        if self.refund {
            self.note("refund");
        }
    }

    fn finish(mut self) -> Found {
        if self.percent_only {
            self.found.notes.push(Reason::new("percent_only", json!({})).field("rate"));
        }
        let nothing = self.w.order.is_none() && self.found.costs.is_empty();
        if nothing {
            self.say(1, 0, Reason::new("no_match", json!({})));
        }
        self.ranked.sort_by_key(|r| (r.0, std::cmp::Reverse(r.1)));
        self.found.reasons = self.ranked.into_iter().map(|r| r.2).collect();
        self.found.result = if self.found.has(&["account_changed"]) {
            "stop"
        } else if nothing {
            "none"
        } else if self.found.reasons.is_empty() {
            "ok"
        } else {
            "look"
        };
        self.found
    }
}

/// The list of what must be there and what must fit.
pub fn checks(v: &Invoice, f: &Found) -> Value {
    let item = |key: &str, ok: Option<bool>, to: Option<String>| json!({ "key": key, "ok": ok, "to": to });
    let need = |key: &str, ok: Option<bool>| item(key, ok, Some(key.to_string()));
    let line_of = |codes: &[&str]| f.lines.iter().zip(&v.lines).find(|(s, _)| s.why.iter().any(|w| codes.is_empty() || codes.contains(w))).map(|(_, l)| format!("line:{}", l.id));
    let whole = !v.lines.is_empty() && v.lines.iter().all(|l| l.net(&v.currency).is_some());
    let needed = vec![
        need("order_no", (v.mode == "order").then_some(!v.order_no.is_empty())),
        need("supplier", Some(v.supplier_id.is_some())),
        need("account", (!v.account.is_empty()).then_some(true)),
        need("currency", Some(!v.currency.is_empty())),
        need("total", Some(v.total.is_some())),
        need("number", Some(!v.number.is_empty())),
        need("issued", Some(v.issued.is_some())),
        need("lines", Some(whole)),
    ];
    let mut fits = vec![];
    if v.mode == "order" {
        let bad = f.head.iter().find(|h| h.ok == Some(false) && h.field != "line_count").map(|h| h.field);
        let linked = f.head.iter().any(|h| h.field == "line_count" && h.order.is_some());
        fits.push(item("linked", Some(linked), Some("order_no".into())));
        fits.push(item("head", linked.then_some(bad.is_none()), Some(bad.unwrap_or("total").into())));
        fits.push(item("lines", linked.then(|| line_of(&[]).is_none()), Some(line_of(&[]).unwrap_or("lines".into()))));
    }
    if v.mode == "cost" || !f.costs.is_empty() {
        let bad = line_of(&["cost_over", "cost_blank", "no_expected"]);
        let ok = !v.lines.is_empty() && bad.is_none() && !f.has(&["no_rate"]);
        fits.push(item("cost", Some(ok), Some(bad.unwrap_or("lines".into()))));
    }
    let sums = f.reasons.iter().find(|r| ["sum_lines", "sum_total", "maybe_tax", "line_sum"].contains(&r.code.as_str()));
    let to = sums.map_or("subtotal".into(), |r| r.line.map_or_else(|| r.field.clone().unwrap_or_default(), |l| format!("line:{l}")));
    fits.push(item("sums", (whole && v.total.is_some()).then_some(sums.is_none()), Some(to)));
    fits.push(item("no_dup", Some(f.twin.is_none()), Some("number".into())));
    let over = line_of(&["line_received"]);
    let got = item("billed_received", f.received_known.then_some(over.is_none()), f.received_known.then(|| over.unwrap_or("lines".into())));
    json!([{ "key": "need", "items": needed }, { "key": "match", "items": fits }, { "key": "received", "items": [got] }])
}

/// What of each order line is still to be billed, this invoice counted.
pub fn left_of(v: &Invoice, w: &World) -> HashMap<i64, Dec> {
    let Some(o) = &w.order else { return HashMap::new() };
    let left = |l: &OrderLine| {
        let before = w.earlier.lines.get(&l.id).copied().unwrap_or_default().qty;
        let own = v.lines.iter().filter(|x| x.order_line == Some(l.id) && words::same_unit(&x.unit, &l.unit)).filter_map(|x| x.signed_qty(&v.currency));
        own.fold(l.qty?.sub(before), |n, q| n?.sub(q)).map(Dec::trim)
    };
    o.lines.iter().filter_map(|l| Some((l.id, left(l)?))).collect()
}
