//! Quotes side by side: what each line costs with its share of the charges, who is cheapest, and the ranks with their reasons.
use crate::books::cases;
use crate::books::cx::{Cx, Row, fault, id, list as items};
use crate::books::fields;
use crate::books::quotes::{self, Quote, has_price};
use crate::books::sums::{self, Sum};
use crate::books::{clock, lines, orders};
use crate::num;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

struct Side {
    asked: Row,
    quote: Quote,
    rate: Option<i64>,
    rate_date: Option<String>,
    total_base: Option<i64>,
    /// Lines without a price.
    missing: usize,
    whole: bool,
    expired: bool,
}

impl Side {
    fn id(&self) -> i64 {
        self.asked.n("id")
    }

    /// A line's unit price in the base currency, before any rounding for the eye.
    fn value(&self, line: &Row, charges: bool) -> Option<i128> {
        let spread = charges.then_some((self.quote.sum.total, self.quote.sum.lines));
        num::compared(
            line.n("price"),
            line.o("discount"),
            line.o("discount_pct"),
            spread,
            self.rate?,
        )
    }
}

struct Table {
    doc: Row,
    lines: Vec<Row>,
    sides: Vec<Side>,
}

fn same_unit(line: &Row, quoted: &Row) -> bool {
    line.s("unit").eq_ignore_ascii_case(quoted.s("unit"))
}

fn table(cx: &Cx, request: i64) -> Out<Table> {
    let doc = cx.need("quote_requests", request)?;
    let lines = lines::of(cx, &lines::QUOTE, request)?;
    let rates = quotes::rates(cx, request)?;
    let mut sides = vec![];
    for asked in quotes::suppliers_of(cx, request)?
        .into_iter()
        .filter(|a| matches!(a.s("state"), "quoted" | "lost"))
    {
        let Some(quote) = quotes::quote(cx, asked.n("id"), 0)? else {
            continue;
        };
        let currency = quote.head.s("currency").to_string();
        let kept = rates.get(&currency);
        let rate = sums::rate(&currency, doc.s("base"), kept.map(|r| r.n("rate")));
        let has = lines
            .iter()
            .filter(|l| quote.line(l.n("id")).is_some_and(has_price))
            .count();
        sides.push(Side {
            rate,
            rate_date: kept.and_then(|r| r.d("date")).map(String::from),
            total_base: rate
                .and_then(|r| num::exchange(quote.sum.total, &currency, r, doc.s("base"))),
            missing: lines.len() - has,
            whole: !lines.is_empty()
                && lines.iter().all(|l| {
                    quote
                        .line(l.n("id"))
                        .is_some_and(|q| has_price(q) && same_unit(l, q))
                }),
            expired: quote.expired(&cx.day),
            asked,
            quote,
        });
    }
    Ok(Table { doc, lines, sides })
}

impl Table {
    fn side(&self, asked: i64) -> Option<&Side> {
        self.sides.iter().find(|s| s.id() == asked)
    }

    /// The side chosen by itself for a line. Free, in another unit, out of date, hidden or without a rate is left to people.
    fn cheapest(&self, line: &Row, charges: bool) -> Option<i64> {
        let fair = self
            .sides
            .iter()
            .filter(|s| !s.asked.on("hidden") && !s.expired)
            .filter_map(|s| {
                let q = s
                    .quote
                    .line(line.n("id"))
                    .filter(|q| has_price(q) && same_unit(line, q))?;
                let value = s.value(q, charges).filter(|v| *v > 0)?;
                Some((value, q.o("days").unwrap_or(i64::MAX), s.id()))
            });
        // The first of equals stays, so the left one wins.
        fair.reduce(|a, b| if (b.0, b.1) < (a.0, a.1) { b } else { a })
            .map(|x| x.2)
    }

    /// One mark for each line, which changes with anything in its quotes that an order would take over.
    fn stamp(&self) -> String {
        let mark = |l: &Row| {
            let mut text = format!("{}|{}|{}", l.n("id"), l.n("qty"), l.s("unit"));
            for s in &self.sides {
                if let Some(q) = s.quote.line(l.n("id")) {
                    let h = &s.quote.head;
                    text += &json!([
                        s.id(),
                        q.v("price"),
                        q.v("discount"),
                        q.v("discount_pct"),
                        q.v("qty"),
                        q.v("unit"),
                        q.v("days"),
                        q.v("declined"),
                        h.v("currency"),
                        h.v("discount"),
                        h.v("discount_pct"),
                        h.v("packing"),
                        h.v("freight"),
                        h.v("extras"),
                        h.v("valid_until")
                    ])
                    .to_string();
                }
            }
            let hash = text.bytes().fold(0x811c_9dc5_u32, |h, b| {
                (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
            });
            format!("{hash:x}")
        };
        self.lines.iter().map(mark).collect::<Vec<_>>().join("-")
    }
}

struct Pick {
    line: i64,
    asked: i64,
    qty: Option<i64>,
}

fn picks(cx: &Cx, args: &Value) -> Out<Vec<Pick>> {
    let mut out: Vec<Pick> = vec![];
    for v in items(args, "picks") {
        let pick = Pick {
            line: id(v, "line_id")?,
            asked: id(v, "asked_id")?,
            qty: fields::qty(cx, "qty", &v["qty"])?,
        };
        if pick.qty == Some(0) {
            return Err(user("bad.qty"));
        }
        if out.iter().any(|p| p.line == pick.line) {
            return Err(user("bad.line_twice"));
        }
        out.push(pick);
    }
    Ok(out)
}

/// What a supplier gets when only some of its lines are taken: a discount in percent stays, one as an amount shrinks with the lines,
/// freight and the like stay whole.
fn part_of(quote: &Quote, lines: i64) -> Out<(Row, Sum)> {
    let mut head = quote.head.clone();
    if let Some(off) = head.o("discount") {
        head.put(
            "discount",
            num::spread(off, &[lines, (quote.sum.lines - lines).max(0)])[0],
        );
    }
    let sum = sums::sum(&head, lines)?;
    Ok((head, sum))
}

fn says(key: &str, vars: Value) -> Value {
    json!({ "key": format!("reason.{key}"), "vars": vars })
}

/// The day the last line comes when it is ordered today.
fn arrives(cx: &Cx, side: &Side) -> Option<String> {
    side.quote
        .days()
        .map(|n| clock::plus(cx.today, n).to_string())
}

/// 0 in time, 1 unknown, 2 late.
fn in_time(needed: Option<&str>, arrives: Option<&str>) -> i32 {
    match (needed, arrives) {
        (None, _) => 0,
        (_, None) => 1,
        (Some(n), Some(a)) => i32::from(a > n) * 2,
    }
}

fn reasons(cx: &Cx, t: &Table, side: &Side, charges: bool, lowest: Option<i64>) -> Vec<Value> {
    let mut out = vec![if side.missing > 0 {
        says("missing", json!({ "n": side.missing }))
    } else {
        says("all_lines", json!({}))
    }];
    let day = |s: Option<&str>| s.and_then(clock::day);
    match (day(t.doc.d("needed")), day(arrives(cx, side).as_deref())) {
        (Some(needed), Some(comes)) => {
            let n = (needed - comes).num_days();
            out.push(match n {
                0 => says("on_the_day", json!({})),
                1.. => says("in_time", json!({ "n": n })),
                _ => says("late", json!({ "n": -n })),
            });
        }
        (_, None) => out.push(says("no_days", json!({}))),
        _ => {}
    }
    if side.rate.is_none() {
        out.push(says(
            "no_rate",
            json!({ "currency": side.quote.head.s("currency") }),
        ));
    } else if side.total_base.is_some() && side.total_base == lowest {
        out.push(says("lowest", json!({})));
    }
    if side.expired {
        out.push(says("expired", json!({})));
    }
    if charges && side.quote.sum.lines == 0 {
        out.push(says("no_spread", json!({})));
    }
    out
}

/// The place of each side among those that can be ranked, by its id.
fn ranks(cx: &Cx, t: &Table) -> HashMap<i64, usize> {
    let mut all: Vec<(usize, i32, i64, i64, usize, i64)> = t
        .sides
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.asked.on("hidden"))
        .filter_map(|(i, s)| {
            let time = in_time(t.doc.d("needed"), arrives(cx, s).as_deref());
            Some((
                s.missing,
                time,
                s.total_base?,
                s.quote.days().unwrap_or(i64::MAX),
                i,
                s.id(),
            ))
        })
        .collect();
    all.sort_unstable();
    all.into_iter()
        .enumerate()
        .map(|(i, s)| (s.5, i + 1))
        .collect()
}

fn cell(t: &Table, line: &Row, side: &Side, charges: bool, cheapest: Option<i64>) -> Value {
    let base = t.doc.s("base");
    let q = side.quote.line(line.n("id"));
    let empty = Row::default();
    let r = q.unwrap_or(&empty);
    let priced = q.is_some_and(has_price);
    let state = if priced {
        "price"
    } else if r.s("declined").is_empty() {
        "none"
    } else {
        "declined"
    };
    let net = || {
        num::text(
            num::net_price(r.n("price"), r.o("discount"), r.o("discount_pct")).into(),
            num::PRICE,
        )
    };
    let quality = if r.s("quality").is_empty() {
        "unknown"
    } else {
        r.s("quality")
    };
    json!({ "asked_id": side.id(), "state": state, "price": priced.then(net), "currency": side.quote.head.v("currency"),
        "value": if priced { side.value(r, charges).map(|v| num::shown(v, base)) } else { None }, "days": r.v("days"), "quality": quality,
        "unit": q.map_or(line.v("unit"), |q| q.v("unit")), "qty": num::qty(q.map_or(line.n("qty"), |q| q.n("qty"))),
        "unit_differs": q.is_some_and(|q| !same_unit(line, q)), "free": priced && r.n("price") == 0, "declined": r.s("declined"),
        "was": r.j("was").as_array().cloned().unwrap_or_default(), "cheapest": cheapest == Some(side.id()) })
}

pub fn compare(cx: &Cx, args: &Value) -> Rpc {
    let t = table(cx, id(args, "id")?)?;
    let base = t.doc.s("base");
    let charges = args["charges"] != false;
    let best: Vec<Option<i64>> = t.lines.iter().map(|l| t.cheapest(l, charges)).collect();
    let chosen: Vec<Pick> = if args["cheapest"] == true {
        t.lines
            .iter()
            .zip(&best)
            .filter_map(|(l, b)| {
                Some(Pick {
                    line: l.n("id"),
                    asked: (*b)?,
                    qty: None,
                })
            })
            .collect()
    } else {
        // What is not there any more, or was hidden, is no longer picked.
        let can = |p: &Pick| {
            t.side(p.asked).is_some_and(|s| {
                !s.asked.on("hidden") && s.quote.line(p.line).is_some_and(has_price)
            })
        };
        picks(cx, args)?.into_iter().filter(can).collect()
    };
    let ranks = ranks(cx, &t);
    let open = t.sides.iter().filter(|s| !s.asked.on("hidden"));
    let lowest = open.clone().filter_map(|s| s.total_base).min();
    let suppliers: Vec<Value> = t
        .sides
        .iter()
        .map(|s| {
            let currency = s.quote.head.s("currency");
            json!({ "asked_id": s.id(), "supplier_id": s.asked.v("supplier_id"), "name": s.asked.v("name"), "currency": currency,
                "hidden": s.asked.on("hidden"), "rank": ranks.get(&s.id()), "reasons": reasons(cx, &t, s, charges, lowest),
                "total": num::money(s.quote.sum.total, currency), "total_base": s.total_base.map(|n| num::money(n, base)), "days": s.quote.days(),
                "arrives": arrives(cx, s), "valid_until": s.quote.head.v("valid_until"), "expired": s.expired, "missing": s.missing, "whole": s.whole })
        })
        .collect();
    let rows: Vec<Value> = t
        .lines
        .iter()
        .zip(&best)
        .map(|(l, b)| {
            let cells: Vec<Value> = t.sides.iter().map(|s| cell(&t, l, s, charges, *b)).collect();
            json!({ "id": l.v("id"), "no": l.v("no"), "name": l.v("name"), "number": l.v("number"), "maker": l.v("maker"), "spec": l.v("spec"),
                "gear": l.v("gear"), "part_id": l.v("part_id"), "qty": num::qty(l.n("qty")), "unit": l.v("unit"), "cells": cells })
        })
        .collect();

    let (mut suppliers_picked, mut all, mut freight_note) = (0, Some(0_i64), false);
    for side in &t.sides {
        let own: Vec<&Row> = chosen
            .iter()
            .filter(|p| p.asked == side.id())
            .filter_map(|p| side.quote.line(p.line))
            .collect();
        if own.is_empty() {
            continue;
        }
        suppliers_picked += 1;
        let currency = side.quote.head.s("currency");
        let amounts: Vec<i64> = own
            .iter()
            .map(|l| sums::line(l, currency))
            .collect::<Out<_>>()?;
        // A negative charge can be more than the few lines picked: nothing sensible to add up then.
        let part = part_of(&side.quote, sums::add(amounts)?)
            .ok()
            .map(|p| p.1.total);
        let in_base = part
            .zip(side.rate)
            .and_then(|(n, r)| num::exchange(n, currency, r, base));
        all = all.zip(in_base).and_then(|(a, b)| sums::add([a, b]).ok());
        freight_note |= side.quote.head.n("freight") > 0 && own.len() < side.quote.priced().count();
    }
    let one = open.filter(|s| s.whole).filter_map(|s| s.total_base).min();
    let complete = !chosen.is_empty() && chosen.len() == t.lines.len();
    let saving = one
        .zip(all)
        .filter(|_| complete)
        .map(|(one, all)| one - all);
    let case = cx.need("cases", t.doc.n("case_id"))?;
    let can_order = case.d("closed_on").is_none()
        && t.doc.s("state") == "sent"
        && t.sides.iter().any(|s| s.quote.priced().next().is_some());
    let money = |n: i64| num::money(n, base);
    Ok(
        json!({ "id": t.doc.v("id"), "number": t.doc.v("number"), "title": t.doc.v("title"), "ship": cx.ship(case.n("ship_id"))?,
        "needed": t.doc.v("needed"), "base": base, "state": t.doc.v("state"), "charges": charges, "stamp": t.stamp(), "can_order": can_order,
        "rates": quotes::rates_view(cx, t.doc.n("id"))?, "suppliers": suppliers, "lines": rows,
        "picks": chosen.iter().map(|p| json!({ "line_id": p.line, "asked_id": p.asked })).collect::<Vec<_>>(),
        "sum": { "picked": chosen.len(), "of": t.lines.len(), "suppliers": suppliers_picked,
            "total_base": all.filter(|_| !chosen.is_empty()).map(money), "one_total": one.map(money), "saving": saving.map(money),
            "freight_note": freight_note } }),
    )
}

/// What one supplier would get.
struct Share<'t> {
    side: &'t Side,
    /// The line asked for, the one quoted, and how many of it.
    lines: Vec<(&'t Row, Row)>,
    head: Row,
    sum: Sum,
}

fn shares<'t>(cx: &Cx, t: &'t Table, args: &Value) -> Out<Vec<Share<'t>>> {
    let picks = picks(cx, args)?;
    if picks.is_empty() {
        return Err(user("error.no_picks"));
    }
    if picks
        .iter()
        .any(|p| t.side(p.asked).is_none() || !t.lines.iter().any(|l| l.n("id") == p.line))
    {
        return Err(user("error.pick_gone"));
    }
    let mut out = vec![];
    for side in &t.sides {
        let mut own = vec![];
        for l in &t.lines {
            let Some(p) = picks
                .iter()
                .find(|p| p.line == l.n("id") && p.asked == side.id())
            else {
                continue;
            };
            let mut q = side
                .quote
                .line(p.line)
                .filter(|q| has_price(q))
                .ok_or_else(|| user("error.pick_gone"))?
                .clone();
            if let Some(qty) = p.qty {
                q.put("qty", qty);
            }
            own.push((l, q));
        }
        if own.is_empty() {
            continue;
        }
        let currency = side.quote.head.s("currency");
        let amounts: Vec<i64> = own
            .iter()
            .map(|(_, q)| sums::line(q, currency))
            .collect::<Out<_>>()?;
        let (head, sum) = part_of(&side.quote, sums::add(amounts)?)?;
        out.push(Share {
            side,
            lines: own,
            head,
            sum,
        });
    }
    Ok(out)
}

pub fn plan(cx: &Cx, args: &Value) -> Rpc {
    let t = table(cx, id(args, "id")?)?;
    let shares = shares(cx, &t, args)?;
    let base = t.doc.s("base");
    let picked: usize = shares.iter().map(|s| s.lines.len()).sum();
    let mut out = vec![];
    for s in &shares {
        let currency = s.head.s("currency");
        let mut rows = vec![];
        for (l, q) in &s.lines {
            let net = num::net_price(q.n("price"), q.o("discount"), q.o("discount_pct"));
            rows.push(json!({ "line_id": l.v("id"), "name": l.v("name"), "qty": num::qty(q.n("qty")), "unit": q.v("unit"),
                "price": num::text(net.into(), num::PRICE), "amount": num::money(sums::line(q, currency)?, currency) }));
        }
        let total = s
            .side
            .rate
            .and_then(|r| num::exchange(s.sum.total, currency, r, base));
        out.push(json!({ "asked_id": s.side.id(), "supplier": quotes::supplier_view(&s.side.asked), "lines": rows,
            "sum": sums::view(&s.head, &s.sum, base, s.side.rate, s.side.rate_date.as_deref()), "needs_approval": orders::over_limit(cx, base, total)? }));
    }
    Ok(json!({ "orders": out, "left_out": t.lines.len() - picked }))
}

/// How much of a line of the quote request is in orders that still count, by the supplier asked.
fn ordered(cx: &Cx, request: i64) -> Out<Vec<Row>> {
    let sql = format!(
        "SELECT o.id AS order_id, o.asked_id, q.line_id, l.qty FROM orders o JOIN order_lines l ON l.order_id = o.id JOIN quote_lines q ON q.id = l.quote_line_id
        WHERE o.quote_request_id = ?1 AND o.state IN {}",
        cases::LIVE
    );
    cx.rows(&sql, [request])
}

pub fn make_orders(cx: &Cx, args: &Value) -> Rpc {
    let t = table(cx, id(args, "id")?)?;
    let case = cases::open_case(cx, &t.doc)?;
    let now = t.stamp();
    if let Some(seen) = args["stamp"].as_str().filter(|s| *s != now) {
        let (seen, now): (Vec<&str>, Vec<&str>) =
            (seen.split('-').collect(), now.split('-').collect());
        let changed = t
            .lines
            .iter()
            .enumerate()
            .filter(|(i, _)| seen.len() != now.len() || seen[*i] != now[*i]);
        return Ok(json!({ "changed": changed.map(|(_, l)| l.v("id")).collect::<Vec<_>>() }));
    }
    let shares = shares(cx, &t, args)?;
    // Pressed twice: the same lines are with the same suppliers already.
    let before = ordered(cx, t.doc.n("id"))?;
    let twin = |s: &Share, l: &Row, q: &Row| {
        before
            .iter()
            .find(|b| {
                b.o("asked_id") == Some(s.side.id())
                    && b.n("line_id") == l.n("id")
                    && b.n("qty") == q.n("qty")
            })
            .map(|b| b.n("order_id"))
    };
    let twins: Vec<Option<i64>> = shares
        .iter()
        .flat_map(|s| s.lines.iter().map(|(l, q)| twin(s, l, q)))
        .collect();
    if twins.iter().all(Option::is_some) {
        let mut ids: Vec<i64> = twins.into_iter().flatten().collect();
        ids.sort_unstable();
        ids.dedup();
        return Ok(json!({ "orders": ids }));
    }
    if t.doc.s("state") != "sent" {
        return Err(crate::books::requests::wrong_state(
            cx,
            "quote_request_state",
            &t.doc,
        ));
    }
    for s in &shares {
        for (l, q) in &s.lines {
            let there: i64 = before
                .iter()
                .filter(|b| b.n("line_id") == l.n("id"))
                .map(|b| b.n("qty"))
                .sum();
            if there > 0 && there + q.n("qty") > l.n("qty") {
                return Err(fault(
                    "error.already_ordered",
                    json!({ "name": l.s("name") }),
                ));
            }
        }
    }
    let requester = match t.doc.o("request_id") {
        Some(r) => cx
            .row("requests", r)?
            .map(|r| r.s("requester").to_string())
            .unwrap_or_default(),
        None => String::new(),
    };
    let mut ids = vec![];
    for s in &shares {
        let quoted = &s.side.quote.head;
        let mut head = s.head.only(&[
            "currency",
            "discount",
            "discount_pct",
            "packing",
            "freight",
            "extras",
            "payment",
        ]);
        for key in [
            "title",
            "port",
            "eta",
            "etd",
            "terms",
            "terms_place",
            "request_id",
            "base",
        ] {
            head.put(key, t.doc.v(key));
        }
        if !quoted.s("terms").is_empty() {
            head.put("terms", quoted.v("terms"));
        }
        let days = s.lines.iter().filter_map(|(_, q)| q.o("days")).max();
        head.put("quote_request_id", t.doc.v("id"));
        head.put("asked_id", s.side.id());
        head.put("supplier_id", s.side.asked.v("supplier_id"));
        head.put("contact", requester.clone());
        head.put("date", cx.day.clone());
        head.put("lead_days", days);
        head.put("due", days.map(|n| clock::plus(cx.today, n).to_string()));
        head.put("rate", s.side.rate);
        head.put("rate_date", s.side.rate_date.clone());
        let rows: Vec<Row> = s
            .lines
            .iter()
            .map(|(l, q)| {
                let mut row = l.only(lines::COLUMNS);
                for key in [
                    "qty",
                    "unit",
                    "price",
                    "discount",
                    "discount_pct",
                    "days",
                    "quality",
                ] {
                    row.put(key, q.v(key));
                }
                if !q.s("number").is_empty() {
                    row.put("number", q.v("number"));
                }
                row.put("request_line_id", l.v("request_line_id"));
                row.put("quote_line_id", q.v("id"));
                row
            })
            .collect();
        ids.push(orders::insert(cx, case.n("id"), None, head, &rows)?);
    }
    Ok(json!({ "orders": ids }))
}
