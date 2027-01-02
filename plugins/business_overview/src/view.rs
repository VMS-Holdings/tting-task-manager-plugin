//! What the numbers of a month say: sums, comparisons, signals, and the summary and tables to copy. Nothing here writes.
use crate::amount::{self, Money, pct, rate, show_count, show_qty, show_tenths, signed_pct};
use crate::book::{self, COGS, GROUPS, Items, LABOR, List, Month, OTHER, Owed, PURCHASE, SALES, Stock};
use crate::rpc::Out;
use crate::text::Texts;
use crate::{day, db};
use chrono::{Datelike, NaiveDate};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};

/// What a cell of the copied table says.
type How<'a> = &'a dyn Fn(&Value) -> String;

const BARS: i32 = 6;
const COSTS_MOST: usize = 3;
const NAMED_MOST: usize = 5;

/// The app's language and its texts.
#[derive(Clone)]
pub struct Say {
    pub texts: Texts,
    pub lang: String,
}

impl Say {
    pub fn t(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.texts.t(&self.lang, key, vars)
    }

    pub fn group(&self, g: usize) -> String {
        self.t(&format!("group.{}", GROUPS[g]), &[])
    }

    fn month_name(&self, n: u32) -> String {
        self.texts.list(&self.lang, "date.months").get(n as usize - 1).cloned().unwrap_or_default()
    }

    pub fn month(&self, m: &str) -> String {
        day::first(m).map_or_else(|| m.to_string(), |d| self.t("date.month", &[("year", d.year().to_string()), ("month", self.month_name(d.month()))]))
    }

    pub fn day(&self, d: NaiveDate) -> String {
        self.t("date.day", &[("month", self.month_name(d.month())), ("day", d.day().to_string())])
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Profit {
    pub gross: Option<i64>,
    pub value: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct Signal {
    pub kind: &'static str,
    pub text: String,
    /// Others of the same kind that are not listed.
    pub more: usize,
    pub tab: &'static str,
    pub group: Option<&'static str>,
    pub key: Option<String>,
}

impl Signal {
    pub fn json(&self, n: usize) -> Value {
        json!({ "id": format!("s{}", n + 1), "kind": self.kind, "text": self.text, "more": self.more, "to": { "tab": self.tab, "group": self.group, "key": self.key } })
    }
}

pub struct View {
    pub money: Money,
    pub say: Say,
    pub today: NaiveDate,
    pub old_days: i64,
    pub months: BTreeMap<String, Month>,
    pub items: Items,
    /// Months with data, the latest first.
    pub known: Vec<String>,
    pub month: String,
}

/// Now against the month before.
#[derive(Clone, Copy, Debug, Default)]
pub struct Change {
    pub last: Option<i64>,
    pub diff: Option<i64>,
    pub rate: Option<i64>,
}

pub fn change(now: Option<i64>, last: Option<i64>) -> Change {
    let diff = now.zip(last).map(|(n, l)| n - l);
    Change { last, diff, rate: diff.zip(last).and_then(|(d, l)| rate(d, l)) }
}

/// `a1/a0 - b1/b0 >= 10%p`, for amounts that grew.
fn faster((a0, a1): (i64, i64), (b0, b1): (i64, i64)) -> bool {
    let (a0, a1, b0, b1) = (a0 as i128, a1 as i128, b0 as i128, b1 as i128);
    a0 > 0 && b0 > 0 && a1 > a0 && ((a1 - a0) * b0 - (b1 - b0) * a0) * 10 >= a0 * b0
}

/// `p1/s1 - p0/s0 >= 2%p`.
fn points_up((p0, s0): (i64, i64), (p1, s1): (i64, i64)) -> bool {
    let (p0, s0, p1, s1) = (p0 as i128, s0 as i128, p1 as i128, s1 as i128);
    s0 > 0 && s1 > 0 && (p1 * s0 - p0 * s1) * 50 >= s0 * s1
}

pub fn profit(m: &Month) -> Profit {
    let gross = m.sum(SALES).zip(m.sum(COGS)).map(|(s, c)| s - c);
    let value = gross.zip(m.sum(LABOR)).zip(m.sum(OTHER)).map(|((g, l), o)| g - l - o);
    Profit { gross, value }
}

pub fn days(as_of: NaiveDate, r: &Owed) -> Option<i64> {
    r.oldest.map(|d| (as_of - d).num_days().max(0))
}

/// Tenths of a month of 30 days.
pub fn late(days: i64) -> i64 {
    amount::div_round(days as i128 * 10, 30)
}

impl View {
    pub fn read(c: &Connection, money: Money, say: Say, today: NaiveDate, asked: Option<&str>) -> Out<View> {
        let known = book::known(c)?;
        let this = day::month_of(today);
        let month = asked.filter(|m| day::first(m).is_some()).map_or_else(|| known.first().cloned().unwrap_or(this.clone()), String::from).min(this);
        let months = book::months(c, &day::shift(&month, -11), &month)?;
        Ok(View { money, say, today, old_days: book::old_days(c)?, months, items: book::items(c)?, known, month })
    }

    pub fn now(&self) -> &Month {
        &self.months[&self.month]
    }

    pub fn last(&self) -> &Month {
        &self.months[&day::shift(&self.month, -1)]
    }

    pub fn in_progress(&self) -> bool {
        self.month == day::month_of(self.today)
    }

    fn lang(&self) -> &str {
        &self.money.lang
    }

    /// The months up to this one, the oldest first.
    pub fn span(&self, n: i32) -> Vec<String> {
        (0..n).rev().map(|back| day::shift(&self.month, -back)).collect()
    }

    /// The five metrics: sales, purchase, receivables, stock, labor.
    pub fn metric(&self, id: &str, m: &Month) -> Option<i64> {
        match id {
            "receivables" => m.owed_sum(),
            "stock" => m.stock_sum(&self.items),
            _ => m.sum(book::group(id)?),
        }
    }

    pub fn compare(&self, id: &str) -> Change {
        change(self.metric(id, self.now()), self.metric(id, self.last()))
    }

    /// How a comparison is shown. A month that goes on is not compared with a whole one, except for balances.
    fn show(&self, now: Option<i64>, ch: Change, balance: bool) -> &'static str {
        match (now, ch.last) {
            (_, None) => "none",
            (_, Some(_)) if self.in_progress() && !balance => "last",
            (Some(_), _) => "diff",
            _ => "none",
        }
    }

    /// The boxes of a customer, as the panel shows them.
    pub fn owed_boxes(&self, r: &book::Owed) -> Value {
        json!({ "name": r.name, "balance_text": self.money.digits(r.balance, false), "oldest": r.oldest.map(day::write).unwrap_or_default() })
    }

    /// The boxes of a product.
    pub fn stock_boxes(&self, r: &Stock) -> Value {
        let item = self.items.get(&r.key);
        let digits = |n: Option<i64>| n.map_or(String::new(), |n| self.money.digits(n, false));
        json!({ "name": r.name, "qty_text": show_qty(r.qty, &self.money.lang), "price_text": digits(r.price), "amount_text": digits(r.given),
            "safety_text": item.and_then(|i| i.safety).map_or(String::new(), |n| show_qty(n, &self.money.lang)), "not_stock": item.is_some_and(|i| i.not_stock) })
    }

    fn bars(&self, of: impl Fn(&Month) -> Option<i64>, name: &str) -> Value {
        json!(self.span(BARS).iter().map(|m| json!({ "month": m, name: of(&self.months[m]) })).collect::<Vec<_>>())
    }

    fn cards(&self) -> Value {
        let ids = ["sales", "purchase", "receivables", "stock", "labor"];
        json!(ids
            .iter()
            .map(|id| {
                let now = self.metric(id, self.now());
                let ch = self.compare(id);
                let as_of = match *id {
                    "receivables" => self.now().owed.as_ref().map(|l| l.as_of),
                    "stock" => self.now().stock.as_ref().map(|l| l.as_of),
                    _ => None,
                };
                let mut card = json!({ "id": id, "amount": now, "as_of": as_of.map(day::write), "show": self.show(now, ch, ["receivables", "stock"].contains(id)),
                    "last": ch.last, "diff": ch.diff, "rate": ch.rate, "bars": self.bars(|m| self.metric(id, m), "amount") });
                if *id == "labor" {
                    card["labor_rate"] = json!(self.labor_rate(self.now()));
                    card["people"] = json!(self.now().people);
                }
                if *id == "stock" {
                    card["left_out"] = json!(self.out_counts().iter().map(|x| x.1).sum::<usize>());
                }
                card
            })
            .collect::<Vec<_>>())
    }

    pub fn labor_rate(&self, m: &Month) -> Option<i64> {
        m.sum(LABOR).zip(m.sum(SALES)).and_then(|(l, s)| rate(l, s))
    }

    pub fn missing(&self, m: &Month) -> Vec<&'static str> {
        [SALES, COGS, LABOR, OTHER].into_iter().filter(|g| m.sum(*g).is_none()).map(|g| GROUPS[g]).collect()
    }

    pub fn profit_json(&self) -> Value {
        let m = self.now();
        let p = profit(m);
        let ch = change(p.value, profit(self.last()).value);
        let of_sales = |x: Option<i64>| x.zip(m.sum(SALES)).and_then(|(x, s)| rate(x, s));
        json!({ "sales": m.sum(SALES), "cogs": m.sum(COGS), "labor": m.sum(LABOR), "other": m.sum(OTHER), "gross": p.gross, "value": p.value,
            "margin": of_sales(p.value), "gross_margin": of_sales(p.gross), "labor_rate": self.labor_rate(m), "missing": self.missing(m),
            "show": self.show(p.value, ch, false), "last": ch.last, "diff": ch.diff, "rate": ch.rate })
    }

    /// What does not fit, by rules only.
    pub fn signals(&self) -> Vec<Signal> {
        let (m, l) = (self.now(), self.last());
        let lang = self.lang();
        let say = |k: &str, vars: &[(&str, String)]| self.say.t(&format!("sig.{k}"), vars);
        let show = |n: i64| self.money.show(n);
        let mut out = vec![];
        let mut put = |kind: &'static str, text: String, tab: &'static str, group: Option<&'static str>, key: Option<String>| out.push(Signal { kind, text, more: 0, tab, group, key });
        let whole = !self.in_progress();
        let (p1, p0) = (profit(m), profit(l));
        let sales = m.sum(SALES).zip(l.sum(SALES));
        let grew = |now: i64, last: i64| rate(now - last, last).map_or_else(|| show((now - last).abs()), |r| pct(r.abs(), lang));
        let sales_moved = |s1: i64, s0: i64| rate(s1 - s0, s0).map_or_else(|| self.money.signed(s1 - s0), |r| signed_pct(r, lang));
        if whole {
            if let Some(v) = p1.value.filter(|v| *v < 0) {
                put("loss", say("loss", &[("amount", show(-v))]), "profit", None, None);
            }
            if let (Some((s1, s0)), Some(v1), Some(v0)) = (sales, p1.value, p0.value)
                && s1 > s0
                && v1 < v0
            {
                put("squeeze", say("squeeze", &[("sales", grew(s1, s0)), ("profit", grew(v1, v0))]), "profit", None, None);
            }
            if let Some((s1, s0)) = sales.filter(|(s1, s0)| *s0 > 0 && (s0 - s1) as i128 * 10 >= *s0 as i128) {
                put("sales_down", say("sales_down", &[("rate", grew(s1, s0)), ("before", show(s0)), ("now", show(s1))]), "profit", Some("sales"), None);
            }
            if let (Some((s1, s0)), Some(g1), Some(g0)) = (sales, p1.gross, p0.gross)
                && let (true, Some(r0), Some(r1)) = (points_up((g1, s1), (g0, s0)), rate(g0, s0), rate(g1, s1))
            {
                put("gross_margin", say("gross_margin", &[("before", pct(r0, lang)), ("now", pct(r1, lang))]), "profit", Some("cogs"), None);
            }
            if let (Some((s1, s0)), Some(l1), Some(l0)) = (sales, m.sum(LABOR), l.sum(LABOR))
                && let (true, Some(r0), Some(r1)) = (points_up((l0, s0), (l1, s1)), rate(l0, s0), rate(l1, s1))
            {
                put("labor_rate", say("labor_rate", &[("before", pct(r0, lang)), ("now", pct(r1, lang))]), "profit", Some("labor"), None);
            }
        }
        if let Some(s1) = m.sum(SALES).filter(|s| whole && *s > 0) {
            let was: HashMap<&str, i64> = l.groups[OTHER].iter().map(|x| (x.key.as_str(), x.amount)).collect();
            let mut up: Vec<(&book::Line, i64, i64)> = m.groups[OTHER]
                .iter()
                .filter_map(|x| Some((x, x.amount - was.get(x.key.as_str())?, *was.get(x.key.as_str())?)))
                .filter(|(_, d, w)| *w > 0 && *d as i128 * 5 >= *w as i128 && *d as i128 * 100 >= s1 as i128)
                .collect();
            up.sort_by_key(|(_, d, _)| -d);
            let more = up.len().saturating_sub(COSTS_MOST);
            for (x, d, w) in up.iter().take(COSTS_MOST) {
                let r = signed_pct(rate(*d, *w).unwrap_or(0), lang);
                put("cost", say("cost", &[("diff", show(*d)), ("rate", r), ("name", x.name.clone())]), "profit", Some("other"), Some(x.key.clone()));
            }
            if let Some(s) = out.last_mut().filter(|_| more > 0) {
                s.more = more;
            }
        }
        let mut put = |kind: &'static str, text: String, more: usize, tab: &'static str, key: Option<String>| out.push(Signal { kind, text, more, tab, group: None, key });
        if let (true, Some((s1, s0)), Some(r1), Some(r0)) = (whole, sales, m.owed_sum(), l.owed_sum())
            && faster((r0, r1), (s0, s1))
        {
            put("receivables_fast", say("receivables_fast", &[("rate", grew(r1, r0)), ("sales", sales_moved(s1, s0))]), 0, "receivables", None);
        }
        if let Some(owed) = &m.owed {
            let old = self.old(owed);
            for (n, (r, d)) in old.iter().take(NAMED_MOST).enumerate() {
                let more = if n + 1 == NAMED_MOST { old.len() - NAMED_MOST } else { 0 };
                put("old", say("old", &[("amount", show(r.balance)), ("days", show_count(*d, lang)), ("name", r.name.clone())]), more, "receivables", Some(r.key.clone()));
            }
            if let Some(r) = heavy(owed) {
                let share = rate(r.balance, m.owed_sum().unwrap_or(0)).unwrap_or(0);
                put("heavy", say("heavy", &[("share", pct(share, lang)), ("name", r.name.clone())]), 0, "receivables", Some(r.key.clone()));
            }
        }
        if let (true, Some((s1, s0)), Some(k1), Some(k0)) = (whole, sales, m.stock_sum(&self.items), l.stock_sum(&self.items))
            && faster((k0, k1), (s0, s1))
        {
            put("stock_fast", say("stock_fast", &[("rate", grew(k1, k0)), ("sales", sales_moved(s1, s0))]), 0, "stock", None);
        }
        let low = self.low(m);
        for (n, (r, safety)) in low.iter().take(NAMED_MOST).enumerate() {
            let more = if n + 1 == NAMED_MOST { low.len() - NAMED_MOST } else { 0 };
            put("low", say("low", &[("qty", show_qty(r.qty, lang)), ("safety", show_qty(*safety, lang)), ("name", r.name.clone())]), more, "stock", Some(r.key.clone()));
        }
        out
    }

    /// The largest first, with the days that have passed.
    fn old<'a>(&self, l: &'a List<Owed>) -> Vec<(&'a Owed, i64)> {
        let mut out: Vec<(&Owed, i64)> = l.rows.iter().filter(|r| r.balance > 0).filter_map(|r| Some((r, days(l.as_of, r)?))).filter(|(_, d)| *d >= self.old_days).collect();
        out.sort_by_key(|(r, _)| -r.balance);
        out
    }

    /// The emptiest first, with the safety stock.
    fn low<'a>(&self, m: &'a Month) -> Vec<(&'a Stock, i64)> {
        let mut out: Vec<(&Stock, i64)> = m.stock.iter().flat_map(|l| &l.rows).filter_map(|r| {
            let i = self.items.get(&r.key);
            book::short(r.qty, i)?;
            Some((r, i?.safety?))
        }).collect();
        out.sort_by(|a, b| (a.0.qty as i128 * b.1 as i128).cmp(&(b.0.qty as i128 * a.1 as i128)));
        out
    }

    fn out_counts(&self) -> [(&'static str, usize); 3] {
        let rows = || self.now().stock.iter().flat_map(|l| &l.rows);
        ["negative", "no_price", "not_stock"].map(|why| (why, rows().filter(|r| r.out(self.items.get(&r.key)) == Some(why)).count()))
    }

    /// The months of the table with the items, sums and rates.
    pub fn pl(&self, span: i32) -> Value {
        let names = self.span(span);
        let months: Vec<&Month> = names.iter().map(|m| &self.months[m]).collect();
        let row = |cells: Vec<Option<i64>>| {
            let there: Vec<i64> = cells.iter().flatten().copied().collect();
            let missing = cells.len() - there.len();
            json!({ "cells": cells, "sum": (!there.is_empty()).then(|| there.iter().sum::<i64>()), "missing": missing })
        };
        // The rate over the months that have both.
        let rates = |top: &dyn Fn(&Month) -> Option<i64>, under: &dyn Fn(&Month) -> Option<i64>| {
            let pairs: Vec<Option<(i64, i64)>> = months.iter().map(|m| top(m).zip(under(m))).collect();
            let (a, b) = pairs.iter().flatten().fold((0, 0), |s, p| (s.0 + p.0, s.1 + p.1));
            let cells: Vec<Option<i64>> = pairs.iter().map(|p| p.and_then(|(x, y)| rate(x, y))).collect();
            json!({ "missing": cells.iter().filter(|c| c.is_none()).count(), "cells": cells, "sum": rate(a, b) })
        };
        let item = |m: &Month, g: usize, key: &str| m.groups[g].iter().find(|l| l.key == key).map(|l| l.amount);
        let mut groups = json!({});
        for (g, id) in GROUPS.iter().enumerate() {
            let mut seen: Vec<(&str, &str)> = vec![];
            for l in months.iter().rev().flat_map(|m| &m.groups[g]) {
                if !seen.iter().any(|s| s.0 == l.key) {
                    seen.push((&l.key, &l.name));
                }
            }
            let rows: Vec<Value> = seen
                .iter()
                .map(|(key, name)| {
                    let mut r = row(months.iter().map(|m| item(m, g, key)).collect());
                    r["key"] = json!(key);
                    r["name"] = json!(name);
                    if g == SALES && months.iter().any(|m| item(m, COGS, key).is_some()) {
                        let sold = |m: &Month| item(m, SALES, key).zip(item(m, COGS, key));
                        let x = rates(&|m| sold(m).map(|(s, c)| s - c), &|m| sold(m).map(|(s, _)| s));
                        r["margin"] = x["cells"].clone();
                        r["margin_sum"] = x["sum"].clone();
                    }
                    r
                })
                .collect();
            groups[id] = row(months.iter().map(|m| m.sum(g)).collect());
            groups[id]["rows"] = json!(rows);
            groups[id]["none"] = json!(months.iter().map(|m| m.none[g]).collect::<Vec<_>>());
        }
        json!({ "months": names, "groups": groups, "gross": row(months.iter().map(|m| profit(m).gross).collect()), "profit": row(months.iter().map(|m| profit(m).value).collect()),
            "margin": rates(&|m| profit(m).value, &|m| m.sum(SALES)), "labor_rate": rates(&|m| m.sum(LABOR), &|m| m.sum(SALES)),
            "people": { "cells": months.iter().map(|m| m.people).collect::<Vec<_>>() } })
    }

    fn latest(&self, c: &Connection, what: &str) -> Out<Value> {
        let row = db::one(c, "SELECT month, as_of FROM lists WHERE what = ?1 ORDER BY month DESC LIMIT 1", [what], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        Ok(row.map_or(Value::Null, |(m, d)| json!({ "month": m, "date": d })))
    }

    pub fn owed(&self, c: &Connection) -> Out<Value> {
        let (m, l) = (self.now(), self.last());
        let sum = m.owed_sum();
        let ch = change(sum, l.owed_sum());
        let mut rows = vec![];
        let (mut old_sum, mut old_n, mut advance) = (0, 0, 0);
        let past = |x: &Month, key: &str| x.owed.as_ref().map(|o| o.rows.iter().find(|r| r.key == key).map(|r| r.balance));
        if let Some(list) = &m.owed {
            let top = heavy(list).map(|r| r.key.clone());
            let mut sorted: Vec<&Owed> = list.rows.iter().collect();
            sorted.sort_by_key(|r| -r.balance);
            for r in sorted {
                let d = days(list.as_of, r);
                let mut marks = vec![];
                if r.balance > 0 && d.is_some_and(|d| d >= self.old_days) {
                    marks.push("old");
                    old_sum += r.balance;
                    old_n += 1;
                }
                if top.as_ref() == Some(&r.key) {
                    marks.push("heavy");
                }
                advance += (-r.balance).max(0);
                rows.push(json!({ "id": r.id, "key": r.key, "name": r.name, "balance": r.balance, "balance_text": self.money.digits(r.balance, false),
                    "share": (r.balance > 0).then(|| rate(r.balance, sum.unwrap_or(0))).flatten(), "diff": past(l, &r.key).map(|b| r.balance - b.unwrap_or(0)),
                    "oldest": r.oldest.map(day::write), "days": d, "late": d.map(late), "marks": marks, "bars": self.bars(|x| past(x, &r.key).flatten(), "amount") }));
            }
        }
        Ok(json!({ "as_of": m.owed.as_ref().map(|l| day::write(l.as_of)), "sum": sum, "last": ch.last, "diff": ch.diff, "rate": ch.rate,
            "old_sum": old_sum, "old_n": old_n, "advance": advance, "rows": rows, "latest": self.latest(c, "receivables")? }))
    }

    pub fn stock(&self, c: &Connection) -> Out<Value> {
        let (m, l) = (self.now(), self.last());
        let sum = m.stock_sum(&self.items);
        let ch = change(sum, l.stock_sum(&self.items));
        let past = |x: &Month, key: &str| x.stock.as_ref().map(|o| o.rows.iter().find(|r| r.key == key).map(|r| r.qty));
        let lang = self.lang();
        let mut rows: Vec<(bool, i64, Value)> = vec![];
        for r in m.stock.iter().flat_map(|l| &l.rows) {
            let item = self.items.get(&r.key);
            let marks = marks(r, item);
            let safety = item.and_then(|i| i.safety);
            let digits = |n: Option<i64>| n.map_or(String::new(), |n| self.money.digits(n, false));
            rows.push((marks.is_empty(), -r.amount().unwrap_or(0), json!({ "id": r.id, "key": r.key, "name": r.name, "qty": r.qty, "qty_text": show_qty(r.qty, lang), "price": r.price, "price_text": digits(r.price),
                "amount": r.amount(), "amount_text": digits(r.given), "safety": safety, "safety_text": safety.map_or(String::new(), |s| show_qty(s, lang)), "diff": past(l, &r.key).map(|q| r.qty - q.unwrap_or(0)),
                "marks": marks, "short": book::short(r.qty, item), "not_stock": item.is_some_and(|i| i.not_stock), "bars": self.bars(|x| past(x, &r.key).flatten(), "qty") })));
        }
        rows.sort_by_key(|r| (r.0, r.1));
        let out: Value = json!(self.out_counts().into_iter().collect::<HashMap<_, _>>());
        Ok(json!({ "as_of": m.stock.as_ref().map(|l| day::write(l.as_of)), "sum": sum, "last": ch.last, "diff": ch.diff, "rate": ch.rate, "low_n": self.low(m).len(), "out": out,
            "any_safety": self.items.values().any(|i| i.safety.is_some()), "rows": rows.into_iter().map(|r| r.2).collect::<Vec<_>>(), "latest": self.latest(c, "stock")? }))
    }

    /// Changes with every number a look is made from.
    pub fn print(&self) -> String {
        let mut h = DefaultHasher::new();
        for m in [self.last(), self.now()] {
            for g in 0..5 {
                (m.none[g], m.groups[g].iter().map(|l| (&l.name, l.amount)).collect::<Vec<_>>()).hash(&mut h);
            }
            m.people.hash(&mut h);
            m.owed.as_ref().map(|l| (l.as_of, l.rows.iter().map(|r| (&r.name, r.balance, r.oldest)).collect::<Vec<_>>())).hash(&mut h);
            for r in m.stock.iter().flat_map(|l| &l.rows) {
                let i = self.items.get(&r.key);
                (&r.name, r.qty, r.price, r.given, i.and_then(|i| i.safety), i.is_some_and(|i| i.not_stock)).hash(&mut h);
            }
            m.stock.as_ref().map(|l| l.as_of).hash(&mut h);
        }
        (self.old_days, self.in_progress()).hash(&mut h);
        format!("{:x}", h.finish())
    }

    pub fn state(&self, c: &Connection, span: i32) -> Out<Value> {
        Ok(json!({ "month": self.month, "in_progress": self.in_progress(), "months": self.known, "cards": self.cards(), "profit": self.profit_json(),
            "signals": self.signals().iter().enumerate().map(|(n, s)| s.json(n)).collect::<Vec<_>>(), "pl": self.pl(span), "receivables": self.owed(c)?, "stock": self.stock(c)? }))
    }

    fn versus(&self, now: Option<i64>, ch: Change, balance: bool) -> Option<String> {
        match self.show(now, ch, balance) {
            "diff" => Some(ch.rate.map_or_else(|| self.money.signed(ch.diff.unwrap_or(0)), |r| signed_pct(r, self.lang()))),
            "last" => Some(self.say.t("sum.before", &[("amount", self.money.show(ch.last?))])),
            _ => None,
        }
    }

    /// For a messenger. `look`: a look that is not out of date.
    pub fn summary(&self, look: Option<&Value>) -> String {
        let say = |k: &str| self.say.t(k, &[]);
        let m = self.now();
        let mut out = vec![self.say.t(if self.in_progress() { "sum.so_far" } else { "sum.title" }, &[("month", self.say.month(&self.month))]), String::new()];
        let mut line = |name: String, now: Option<i64>, notes: Vec<String>| {
            let amount = now.map_or_else(|| say("sum.none"), |n| self.money.show(n));
            out.push(format!("{name}: {amount}{}", if notes.is_empty() { String::new() } else { format!(" ({})", notes.join(", ")) }));
        };
        for id in ["sales", "purchase", "receivables", "stock", "labor"] {
            let now = self.metric(id, m);
            let mut notes = vec![];
            let as_of = match id {
                "receivables" => m.owed.as_ref().map(|l| l.as_of),
                "stock" => m.stock.as_ref().map(|l| l.as_of),
                _ => None,
            };
            notes.extend(as_of.map(|d| self.say.t("sum.as_of", &[("date", self.say.day(d))])));
            notes.extend(self.versus(now, self.compare(id), as_of.is_some()));
            if id == "labor" {
                notes.extend(self.labor_rate(m).map(|r| format!("{} {}", say("metric.labor_rate"), pct(r, self.lang()))));
                notes.extend(m.people.map(|n| self.say.t("sum.people", &[("n", show_count(n, self.lang()))])));
            }
            let name = book::group(id).map_or_else(|| say(&format!("metric.{id}")), |g| self.say.group(g));
            line(name, now, notes);
        }
        let p = profit(m).value;
        let mut notes: Vec<String> = self.versus(p, change(p, profit(self.last()).value), false).into_iter().collect();
        notes.extend(p.zip(m.sum(SALES)).and_then(|(p, s)| rate(p, s)).map(|r| format!("{} {}", say("metric.margin"), pct(r, self.lang()))));
        line(say("metric.profit"), p, notes);
        let signals = self.signals();
        if !signals.is_empty() {
            out.extend([String::new(), say("sum.signals")]);
            out.extend(signals.iter().map(|s| format!("- {}{}", s.text, if s.more > 0 { format!(" ({})", self.say.t("sig.more", &[("n", s.more.to_string())])) } else { String::new() })));
        }
        if let Some(l) = look {
            out.extend([String::new(), say("sum.look"), l["summary"].as_str().unwrap_or_default().to_string()]);
            out.extend(l["acts"].as_array().into_iter().flatten().enumerate().map(|(n, a)| format!("{}. {}: {}", n + 1, a["title"].as_str().unwrap_or_default(), a["do"].as_str().unwrap_or_default())));
        }
        out.join("\n")
    }

    /// Cells between tabs, to paste into a spreadsheet.
    pub fn table(&self, c: &Connection, what: &str, span: i32) -> Out<String> {
        let say = |k: &str| self.say.t(k, &[]);
        let lang = self.lang();
        let cell = |v: &Value| v.as_i64().map_or(String::new(), |n| self.money.cell(n));
        let tenths = |v: &Value| v.as_i64().map_or(String::new(), |n| show_tenths(n, lang).replace(['\u{202f}'], ""));
        let marks = |r: &Value| r["marks"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|m| say(&format!("mark.{m}"))).collect::<Vec<_>>().join(", ");
        let mut out: Vec<Vec<String>> = vec![];
        let head = |keys: &[&str]| keys.iter().map(|k| say(&format!("table.{k}"))).collect::<Vec<_>>();
        match what {
            "receivables" => {
                out.push(head(&["customer", "balance", "share", "diff", "oldest", "days", "late", "mark"]));
                for r in self.owed(c)?["rows"].as_array().into_iter().flatten() {
                    let share = Some(tenths(&r["share"])).filter(|s| !s.is_empty()).map_or(String::new(), |s| s + "%");
                    out.push(vec![guard(&r["name"]), cell(&r["balance"]), share, cell(&r["diff"]), r["oldest"].as_str().unwrap_or_default().into(), r["days"].as_i64().map_or(String::new(), |d| d.to_string()), tenths(&r["late"]), marks(r)]);
                }
            }
            "stock" => {
                let qty = |v: &Value| v.as_i64().map_or(String::new(), |n| amount::cell_qty(n, lang));
                out.push(head(&["product", "qty", "safety", "price", "amount", "diff", "mark"]));
                for r in self.stock(c)?["rows"].as_array().into_iter().flatten() {
                    let mark = if r["not_stock"] == true { say("mark.not_stock") } else { marks(r) };
                    out.push(vec![guard(&r["name"]), qty(&r["qty"]), qty(&r["safety"]), cell(&r["price"]), cell(&r["amount"]), qty(&r["diff"]), mark]);
                }
            }
            _ => {
                let pl = self.pl(span);
                let mut top = vec![say("table.item")];
                top.extend(pl["months"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from));
                top.push(say("sum.total"));
                out.push(top);
                let mut row = |name: String, r: &Value, how: How| {
                    let mut line = vec![name];
                    line.extend(r["cells"].as_array().into_iter().flatten().map(how));
                    line.push(how(&r["sum"]));
                    out.push(line);
                };
                let share = |v: &Value| Some(tenths(v)).filter(|s| !s.is_empty()).map_or(String::new(), |s| s + "%");
                let group = |g: usize, row: &mut dyn FnMut(String, &Value, How)| {
                    let x = &pl["groups"][GROUPS[g]];
                    row(self.say.group(g), x, &cell);
                    for r in x["rows"].as_array().into_iter().flatten() {
                        row(guard(&r["name"]), r, &cell);
                    }
                };
                group(SALES, &mut row);
                group(COGS, &mut row);
                row(say("metric.gross"), &pl["gross"], &cell);
                group(LABOR, &mut row);
                group(OTHER, &mut row);
                row(say("metric.profit"), &pl["profit"], &cell);
                row(say("metric.margin"), &pl["margin"], &share);
                row(say("metric.labor_rate"), &pl["labor_rate"], &share);
                group(PURCHASE, &mut row);
                row(say("metric.people"), &pl["people"], &|v| v.as_i64().map_or(String::new(), |n| n.to_string()));
            }
        }
        Ok(out.iter().map(|r| r.join("\t")).collect::<Vec<_>>().join("\n"))
    }
}

/// A name a spreadsheet would run as a formula is kept as text.
fn guard(v: &Value) -> String {
    let s = v.as_str().unwrap_or_default().replace(['\t', '\n'], " ");
    if s.starts_with(['=', '+', '-', '@']) { format!("'{s}") } else { s }
}

/// The one customer with 40% or more, when there are at least three.
fn heavy(l: &List<Owed>) -> Option<&Owed> {
    let owing: Vec<&Owed> = l.rows.iter().filter(|r| r.balance > 0).collect();
    let sum: i128 = owing.iter().map(|r| r.balance as i128).sum();
    owing.iter().copied().rev().max_by_key(|r| r.balance).filter(|r| owing.len() >= 3 && r.balance as i128 * 5 >= sum * 2)
}

pub fn marks(r: &Stock, item: Option<&book::Item>) -> Vec<&'static str> {
    let mut out = vec![];
    if item.is_some_and(|i| i.not_stock) {
        return out;
    }
    if book::short(r.qty, item).is_some() {
        out.push("low");
    }
    out.extend(r.out(item));
    if r.mismatch() {
        out.push("mismatch");
    }
    out
}
