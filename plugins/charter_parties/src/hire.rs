//! Installments of hire. They are never stored: they follow from the terms each time, and only what a person handled is kept as it was.
use crate::clock;
use crate::doc::{rows, text};
use crate::num::{self, Frac, frac, money};
use crate::period::{self, DAYS, Row, Span, days};
use crate::store::{Cut, Mark};
use plugin_kit::serde_json::{Value, json};

pub const MOST: usize = 400;

/// What of the settings the amounts depend on.
#[derive(Debug, Clone, Copy)]
pub struct Rules {
    pub whole_month: bool,
    pub soon: i64,
}

pub struct Hire<'a> {
    doc: &'a Value,
    span: Span,
    rows: Vec<Row>,
    /// Start and end of every installment.
    pub turns: Vec<(i64, i64)>,
    pub too_many: bool,
    pub why: Option<&'static str>,
    digits: u32,
    rules: Rules,
}

/// Part of a month or whole months of a monthly amount.
fn monthly(amount: Frac, a: i64, b: i64, whole: bool) -> Frac {
    if whole && b - a == clock::month_days(a) * clock::DAY {
        return amount;
    }
    pieces(a, b, clock::next_month).fold(Frac::ZERO, |sum, (x, y)| sum + amount * days(x, y).over(clock::month_days(x).into()))
}

fn average(amount: Frac, a: i64, b: i64) -> Frac {
    pieces(a, b, clock::next_year).fold(Frac::ZERO, |sum, (x, y)| sum + amount * Frac::int(12) * days(x, y).over(clock::year_days(x).into()))
}

fn pieces(a: i64, b: i64, next: impl Fn(i64) -> i64) -> impl Iterator<Item = (i64, i64)> {
    let mut at = a;
    std::iter::from_fn(move || {
        (at < b).then(|| {
            let x = at;
            at = next(at).clamp(x + 1, b);
            (x, at)
        })
    })
}

fn overlap(a: (i64, i64), b: (i64, i64)) -> Option<(i64, i64)> {
    let (x, y) = (a.0.max(b.0), a.1.min(b.1));
    (x < y).then_some((x, y))
}

fn period(r: &Value) -> (i64, i64) {
    (clock::at(&r["from"]).unwrap_or(i64::MIN), clock::at(&r["to"]).unwrap_or(i64::MAX))
}

#[derive(Default)]
struct Sums {
    hire: i128,
    comm: i128,
    extra: i128,
    fuel: Option<i128>,
    cut: Option<i128>,
    apart: Option<i128>,
}

impl<'a> Hire<'a> {
    pub fn new(doc: &'a Value, span: &Span, rules: Rules) -> Self {
        let rows = period::hire(doc, span);
        let digits = num::digits(text(doc, "currency"));
        let mut out = Hire { doc, span: span.clone(), rows, turns: vec![], too_many: false, why: None, digits, rules };
        let (Some(start), Some(end)) = (span.start, span.end) else {
            out.why = Some(if span.start.is_none() { "turns.need_delivery" } else { "turns.need_end" });
            return out;
        };
        let Some(covered) = out.rows.iter().map(|r| r.to).max() else {
            out.why = Some("turns.need_hire");
            return out;
        };
        let end = end.min(covered);
        let every = text(doc, "cycle").parse::<i64>().ok().filter(|n| *n > 0);
        let natural = doc["natural"] == true;
        let mut a = start;
        let mut k = 0_u32;
        while a < end {
            if out.turns.len() >= MOST {
                out.too_many = true;
                break;
            }
            k += 1;
            let b = match every {
                Some(n) => start + n * clock::DAY * i64::from(k),
                None if natural => clock::add_months(clock::next_month(start), k - 1),
                None => clock::add_months(start, k),
            };
            let b = b.clamp(a + 1, end);
            out.turns.push((a, b));
            a = b;
        }
        out
    }

    pub fn due(&self, n: usize) -> i64 {
        self.turns.get(n).map_or(0, |t| if self.doc["advance"] == false { t.1 } else { t.0 })
    }

    pub fn state(&self, n: usize) -> (&'static str, i64) {
        let left = (clock::local_day(self.due(n)) - clock::today()).num_days();
        (if left < 0 { "late" } else if left <= self.rules.soon { "soon" } else { "plan" }, left)
    }

    fn show(&self, minor: i128) -> String {
        money(minor, self.digits)
    }

    /// The installment at `n` (from 0) by today's terms. `cuts` are those of this installment.
    pub fn turn(&self, n: usize, cuts: &[&Cut]) -> Value {
        self.count(n, cuts, true)
    }

    /// The `total` of `seen` alone. Lists of all charters need nothing else, and building the rest is most of the work.
    pub fn total(&self, n: usize, mark: Option<&Mark>, cuts: &[&Cut]) -> Option<String> {
        let kept = mark.filter(|m| m.kept["n"].is_number()).map(|m| m.kept["total"].clone());
        kept.unwrap_or_else(|| self.count(n, cuts, false)).as_str().map(String::from)
    }

    /// All of an installment when `full`, else its total.
    fn count(&self, n: usize, cuts: &[&Cut], full: bool) -> Value {
        let Some(&(a, b)) = self.turns.get(n) else { return Value::Null };
        let whole = self.rules.whole_month;
        let last = n + 1 == self.turns.len();
        let mut lines: Vec<Value> = vec![];
        let mut warn: Vec<Value> = vec![];
        let mut sum = Sums::default();
        let mut open = false;
        let line = |what: &str, name: &str, days: Option<Frac>, rate: &Value, unit: &str, amount: Option<i128>, id: &Value| {
            if !full {
                return Value::Null;
            }
            json!({ "what": what, "name": name, "days": days.map(|d| d.text(DAYS)), "rate": rate, "unit": unit, "amount": amount.map(|x| self.show(x)), "id": id })
        };

        let mut parts: Vec<(i64, i64, i128)> = vec![];
        let mut covered = 0;
        for r in &self.rows {
            let (Some((x, y)), Some(row)) = (overlap((a, b), (r.from, r.to)), crate::doc::find(self.doc, "hire", &r.id)) else { continue };
            covered += y - x;
            let unit = text(row, "unit");
            let amount = frac(&row["rate"]).map(|rate| if unit == "month" { monthly(rate, x, y, whole) } else { rate * days(x, y) }.round(self.digits));
            match amount {
                Some(m) => {
                    sum.hire = sum.hire.saturating_add(m);
                    parts.push((x, y, m));
                }
                None => open = true,
            }
            lines.push(line("hire", text(row, "note"), Some(days(x, y)), &row["rate"], unit, amount, &row["id"]));
        }
        if open {
            warn.push(json!({ "key": "rate_open" }));
        }
        if covered < b - a {
            warn.push(json!({ "key": "no_line", "days": Frac::new((b - a - covered).into(), clock::DAY.into()).text(DAYS) }));
        }

        let mut extras: Vec<Value> = vec![];
        for r in rows(self.doc, "extras") {
            let Some(amount) = frac(&r["amount"]) else { continue };
            let unit = text(r, "unit");
            let (value, x, y) = if unit == "lump" {
                let at = self.lump_day(r);
                if self.holder(at) != Some(n) {
                    continue;
                }
                (amount, at.max(a), at.max(a) + 1)
            } else {
                let Some((x, y)) = overlap((a, b), period(r)) else { continue };
                let value = match unit {
                    "per30" => amount * days(x, y).over(30),
                    "average" => average(amount, x, y),
                    _ => monthly(amount, x, y, whole),
                };
                (value, x, y)
            };
            let minor = value.round(self.digits);
            sum.extra = sum.extra.saturating_add(minor);
            if r["comm"] == true {
                parts.push((x, y, minor));
            }
            extras.push(line("extra", text(r, "name"), (unit != "lump").then(|| days(x, y)), &r["amount"], unit, Some(minor), &r["id"]));
        }

        for r in rows(self.doc, "comms") {
            let Some(rate) = frac(&r["rate"]) else { continue };
            let when = period(r);
            let unit = period::comm_unit("tc", r);
            let covers = overlap((a, b), when);
            let value = match unit {
                "pct" => parts.iter().fold(Frac::ZERO, |all, &(x, y, m)| {
                    overlap((x, y), when).map_or(all, |(p, q)| all + Frac::int(m) * Frac::new((q - p).into(), (y - x).into()))
                }) * rate.over(100),
                "day" => covers.map_or(Frac::ZERO, |(p, q)| rate * days(p, q)) * Frac::int(10_i128.pow(self.digits)),
                _ => {
                    let at = when.0.max(self.turns.first().map_or(a, |t| t.0));
                    if self.holder(at) != Some(n) {
                        continue;
                    }
                    rate * Frac::int(10_i128.pow(self.digits))
                }
            };
            let minor = value.round(0);
            if minor == 0 && covers.is_none() {
                continue;
            }
            let length = (unit == "day").then(|| covers.map_or(Frac::ZERO, |(p, q)| days(p, q)));
            if r["how"] == "apart" {
                sum.apart = Some(sum.apart.unwrap_or(0).saturating_add(minor));
                lines.push(line("apart", text(r, "name"), length, &r["rate"], unit, Some(minor), &r["id"]));
            } else {
                sum.comm = sum.comm.saturating_sub(minor);
                lines.push(line("comm", text(r, "name"), length, &r["rate"], unit, Some(-minor), &r["id"]));
            }
        }
        lines.append(&mut extras);

        if self.doc["fuel_in_hire"] != false {
            for (on, what, act, est, price, sign) in [(n == 0, "fuel_in", "del_act", "del_est", "del_price", 1), (last, "fuel_out", "red_act", "red_est", "red_price", -1)] {
                if !on {
                    continue;
                }
                for r in rows(self.doc, "fuels") {
                    let Some(qty) = frac(&r[act]).or_else(|| frac(&r[est])).filter(|q| !q.is_zero()) else { continue };
                    let Some(rate) = frac(&r[price]) else {
                        warn.push(json!({ "key": "price_open", "name": r["name"] }));
                        continue;
                    };
                    let minor = (qty * rate).round(self.digits) * sign;
                    sum.fuel = Some(sum.fuel.unwrap_or(0).saturating_add(minor));
                    lines.push(line(what, text(r, "name"), None, &r[price], "ton", Some(minor), &r["id"]));
                }
            }
        }
        for c in cuts {
            let minor = num::minor(&c.amount, self.digits).unwrap_or(0);
            sum.cut = Some(sum.cut.unwrap_or(0).saturating_sub(minor));
            lines.push(line("cut", &c.why, None, &Value::Null, "lump", Some(-minor), &json!(c.id)));
        }

        let total = [sum.hire, sum.comm, sum.extra, sum.fuel.unwrap_or(0), sum.cut.unwrap_or(0)].into_iter().fold(0_i128, i128::saturating_add);
        if !full {
            return if open { Value::Null } else { json!(self.show(total)) };
        }
        let (state, left) = self.state(n);
        let due = self.due(n);
        json!({
            "n": n + 1, "from": clock::show(a), "to": clock::show(b), "days": days(a, b).text(DAYS), "due": clock::show(due), "due_date": clock::show_day(clock::local_day(due)),
            "hire": self.show(sum.hire), "comm": self.show(sum.comm), "extra": self.show(sum.extra), "fuel": sum.fuel.map(|x| self.show(x)), "cut": sum.cut.map(|x| self.show(x)),
            "total": (!open).then(|| self.show(total)), "apart": sum.apart.map(|x| self.show(x)), "state": state, "left": left, "lines": lines, "warn": warn, "drift": null,
            "cuts": cuts.iter().map(|c| c.json(self.digits)).collect::<Vec<_>>(), "marked": null,
        })
    }

    /// The moment a single amount falls on.
    fn lump_day(&self, r: &Value) -> i64 {
        let ends = (self.turns.first().map_or(0, |t| t.0), self.turns.last().map_or(0, |t| t.1 - 1));
        match text(r, "on") {
            "last" => ends.1,
            day => clock::day(day).map_or(ends.0, |d| clock::start_of(d).clamp(ends.0, ends.1.max(ends.0))),
        }
    }

    fn holder(&self, at: i64) -> Option<usize> {
        self.turns.iter().position(|t| t.0 <= at && at < t.1)
    }

    /// The installment as the person sees it: a handled one as it was kept, with what today's terms would make of it.
    pub fn seen(&self, n: usize, mark: Option<&Mark>, cuts: &[&Cut]) -> Value {
        let now = self.turn(n, cuts);
        let Some(m) = mark else { return now };
        let mut kept = if m.kept["n"].is_number() { m.kept.clone() } else { now.clone() };
        let drift = self.drift(m, &now);
        for key in ["left", "cuts"] {
            kept[key] = now[key].clone();
        }
        kept["state"] = json!(m.state);
        kept["drift"] = drift.filter(|d| *d != 0).map_or(Value::Null, |d| json!(self.show(d)));
        kept["marked"] = json!(clock::show(m.at.div_euclid(60_000)));
        kept
    }

    /// Today's amount minus the kept one, without what already went into a later installment.
    pub fn drift(&self, m: &Mark, now: &Value) -> Option<i128> {
        let read = |v: &Value| v["total"].as_str().and_then(|t| num::minor(t, self.digits));
        read(now).zip(read(&m.kept)).map(|(a, b)| a.saturating_sub(b).saturating_sub(m.carried))
    }

    /// What of the time after the last row of hire is without a rate.
    pub fn gap(&self) -> Option<(i64, i64)> {
        let covered = self.rows.iter().map(|r| r.to).max()?;
        self.span.end.filter(|e| *e > covered).map(|e| (covered.max(self.span.start.unwrap_or(covered)), e)).filter(|(a, b)| a < b)
    }

    pub fn json(&self, marks: &[Mark], cuts: &[Cut]) -> Value {
        let mut all: Vec<Value> = Vec::with_capacity(self.turns.len());
        let mut sums = [(0_i128, 0); 3];
        for n in 0..self.turns.len() {
            let own: Vec<&Cut> = cuts.iter().filter(|c| c.n == n as i64 + 1).collect();
            let t = self.seen(n, marks.iter().find(|m| m.n == n as i64 + 1), &own);
            let k = match t["state"].as_str() {
                Some("paid") => 0,
                Some("late") => 2,
                _ => 1,
            };
            sums[k].0 = sums[k].0.saturating_add(t["total"].as_str().and_then(|x| num::minor(x, self.digits)).unwrap_or(0));
            sums[k].1 += 1;
            all.push(t);
        }
        let [paid, coming, late] = sums;
        json!({
            "digits": self.digits, "why": self.why, "rows": all,
            "total": { "paid": self.show(paid.0), "coming": self.show(coming.0), "late": self.show(late.0), "n_paid": paid.1, "n_coming": coming.1, "n_late": late.1 },
            "gap": self.gap().map(|(a, b)| json!({ "from": clock::show(a), "to": clock::show(b), "days": days(a, b).text(DAYS) })),
        })
    }

    /// Marks and cuts of installments there are no longer.
    pub fn gone(&self, marks: &[Mark], cuts: &[Cut]) -> Vec<Value> {
        let most = self.turns.len() as i64;
        let mut all: Vec<i64> = marks.iter().map(|m| m.n).chain(cuts.iter().map(|c| c.n)).filter(|n| *n > most).collect();
        all.sort_unstable();
        all.dedup();
        all.into_iter()
            .map(|n| {
                let m = marks.iter().find(|m| m.n == n);
                let kept = |key: &str| m.map_or(Value::Null, |m| m.kept[key].clone());
                json!({ "n": n, "from": kept("from"), "to": kept("to"), "total": kept("total"), "state": m.map(|m| m.state.clone()), "marked": m.map(|m| clock::show(m.at.div_euclid(60_000))),
                    "cuts": cuts.iter().filter(|c| c.n == n).map(|c| c.json(self.digits)).collect::<Vec<_>>() })
            })
            .collect()
    }

    /// The rate that counts now: the row today lies in, or the nearest one.
    pub fn rate_now(&self) -> Option<&'a Value> {
        let now = clock::now();
        let row = self.rows.iter().find(|r| r.from <= now && now < r.to).or_else(|| if self.rows.first().is_some_and(|r| now < r.from) { self.rows.first() } else { self.rows.last() });
        row.and_then(|r| crate::doc::find(self.doc, "hire", &r.id)).or_else(|| rows(self.doc, "hire").first())
    }
}
