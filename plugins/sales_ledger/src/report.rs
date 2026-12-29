use crate::check::int;
use crate::cx::Cx;
use crate::rpc::{Out, Rpc, opt, s};
use crate::sales::Sums;
use crate::{day, db, money, state};
use chrono::{Datelike, NaiveDate};
use rusqlite::params;
use serde_json::{Value, json};
use std::collections::HashMap;

pub const GROUPS: [&str; 4] = ["customer", "item", "day", "month"];

type Span = (NaiveDate, NaiveDate);

/// The days asked for, up to today, and the ones they are compared with.
pub fn spans(cx: &Cx, args: &Value) -> Out<(Span, Span)> {
    let (today, first) = (cx.today, day::first_of(cx.today));
    let given = |k: &str| day::read(&s(args, k));
    let period = opt(args, "period").unwrap_or(if given("from").is_some() || given("to").is_some() { "custom" } else { "three_months" }.into());
    let back = |(from, to): Span, by: i32| (day::months(from, -by), day::months(to, -by));
    Ok(match period.as_str() {
        "this_month" => ((first, today), back((first, today), 1)),
        "last_month" => {
            let month = |by: i32| (day::months(first, -by), day::last_of(day::months(first, -by)));
            (month(1), month(2))
        }
        "year" => {
            let now = (NaiveDate::from_ymd_opt(today.year(), 1, 1).unwrap_or(first), today);
            (now, back(now, 12))
        }
        "custom" => {
            let to = given("to").unwrap_or(today).min(today);
            let oldest: Option<String> = db::one(cx.c, "SELECT min(date) FROM sales", [], |r| r.get(0))?.flatten();
            let from = given("from").or(oldest.and_then(|d| day::read(&d))).unwrap_or(to);
            let (from, to) = (from.min(to), from.max(to).min(today));
            let days = (to - from).num_days() + 1;
            ((from, to), (day::ago(from, days), day::ago(from, 1)))
        }
        _ => {
            let now = (day::months(first, -2), today);
            (now, back(now, 3))
        }
    })
}

struct Sold {
    sale: i64,
    date: String,
    back: bool,
    customer: (i64, String),
    item: Option<i64>,
    name: String,
    unit: String,
    qty: i64,
    sums: Sums,
}

/// Every line sold in these days, under the filters for a customer and an item.
fn sold(cx: &Cx, args: &Value, (from, to): Span) -> Out<Vec<Sold>> {
    let sql = "SELECT s.id, s.date, s.is_return, s.customer_id, c.name, l.item_id, coalesce(i.name, l.name), coalesce(i.unit, l.unit), l.qty, l.supply, l.tax, l.total
        FROM sales s JOIN customers c ON c.id = s.customer_id JOIN sale_lines l ON l.sale_id = s.id LEFT JOIN items i ON i.id = l.item_id
        WHERE s.date BETWEEN ?1 AND ?2 AND (?3 IS NULL OR s.customer_id = ?3) AND (?4 IS NULL OR l.item_id = ?4) AND (?5 IS NULL OR (l.item_id IS NULL AND l.name = ?5))
        ORDER BY s.date, s.seq, l.pos";
    let given = params![day::write(from), day::write(to), int(&args["customer_id"]), int(&args["item_id"]), opt(args, "item_name")];
    Ok(db::all(cx.c, sql, given, |r| {
        Ok(Sold {
            sale: r.get(0)?,
            date: r.get(1)?,
            back: r.get(2)?,
            customer: (r.get(3)?, r.get(4)?),
            item: r.get(5)?,
            name: r.get(6)?,
            unit: r.get(7)?,
            qty: r.get(8)?,
            sums: Sums { supply: r.get(9)?, tax: r.get(10)?, total: r.get(11)? },
        })
    })?)
}

#[derive(Default)]
struct Group<'a> {
    lines: Vec<&'a Sold>,
    sums: Sums,
    count: i64,
}

fn grouped<'a>(lines: impl Iterator<Item = &'a Sold>, by: &str) -> Vec<(String, Group<'a>)> {
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut out: Vec<(String, Group)> = vec![];
    for line in lines {
        let key = match by {
            "item" => line.item.map_or_else(|| format!("n{}", line.name), |id| format!("i{id}")),
            "day" => line.date.clone(),
            "month" => line.date[..7].to_string(),
            _ => line.customer.0.to_string(),
        };
        let n = *at.entry(key.clone()).or_insert_with(|| {
            out.push((key, Group::default()));
            out.len() - 1
        });
        let group = &mut out[n].1;
        // Lines come sale by sale, so a new sale is one the last line was not of.
        group.count += i64::from(group.lines.last().is_none_or(|l| l.sale != line.sale));
        group.sums.add(&line.sums);
        group.lines.push(line);
    }
    match by {
        "day" | "month" => out.sort_by(|a, b| b.0.cmp(&a.0)),
        _ => {
            let name = |g: &Group<'a>| if by == "item" { &g.lines[0].name } else { &g.lines[0].customer.1 };
            out.sort_by(|a, b| b.1.sums.supply.cmp(&a.1.sums.supply).then_with(|| name(&a.1).cmp(name(&b.1))));
        }
    }
    out
}

/// The rows of one level. `filter`: what `sales.list` needs to show the sales above this level.
fn rows<'a>(cx: &Cx, lines: impl Iterator<Item = &'a Sold>, by: &str, split: Option<&str>, all: i64, filter: &Value, span: Span) -> Out<Vec<Value>> {
    let groups = grouped(lines, by);
    let mut out = vec![];
    for (key, g) in &groups {
        let first = g.lines[0];
        let mut filter = filter.clone();
        let mut name = key.clone();
        match by {
            "item" => {
                name = first.name.clone();
                match first.item {
                    Some(id) => filter["item_id"] = json!(id),
                    None => filter["item_name"] = json!(first.name),
                }
                // Two sizes of one item need telling apart.
                if let Some(id) = first.item.filter(|id| groups.iter().any(|(_, o)| o.lines[0].item != Some(*id) && o.lines[0].name == name)) {
                    let spec: String = cx.c.query_row("SELECT spec FROM items WHERE id = ?1", [id], |r| r.get(0))?;
                    name = format!("{name} {spec}").trim().to_string();
                }
            }
            "day" => (filter["from"], filter["to"]) = (json!(key), json!(key)),
            "month" => {
                let first = day::read(&format!("{key}-01")).unwrap_or(span.0);
                (filter["from"], filter["to"]) = (json!(day::write(first.max(span.0))), json!(day::write(day::last_of(first).min(span.1))));
            }
            _ => {
                name = first.customer.1.clone();
                filter["customer_id"] = json!(first.customer.0);
            }
        }
        let parts = match split {
            Some(split) => rows(cx, g.lines.iter().copied(), split, None, all, &filter, span)?,
            None => vec![],
        };
        let item = by == "item";
        out.push(json!({
            "key": key, "name": name, "unit": if item { first.unit.as_str() } else { "" }, "count": g.count,
            "qty": item.then(|| g.lines.iter().map(|l| l.qty).sum::<i64>()), "supply": g.sums.supply, "tax": g.sums.tax, "total": g.sums.total,
            "share": (all > 0).then(|| money::div(g.sums.supply as i128 * 1000, all as i128)), "filter": filter, "parts": parts,
        }));
    }
    Ok(out)
}

pub fn show(cx: &Cx, args: &Value) -> Rpc {
    let (span, before) = spans(cx, args)?;
    let group = opt(args, "group").filter(|g| GROUPS.contains(&g.as_str())).unwrap_or("customer".into());
    let split = opt(args, "split").filter(|g| GROUPS.contains(&g.as_str()) && *g != group);
    let first = day::first_of(cx.today);
    let mut months = vec![];
    for by in (0..6).rev() {
        let month = day::months(first, -by);
        let supply: i64 = sold(cx, args, (month, day::last_of(month).min(cx.today)))?.iter().map(|l| l.sums.supply).sum();
        months.push(json!({ "month": day::write(month)[..7], "supply": supply, "on": month <= span.1 && day::last_of(month) >= span.0 }));
    }
    let lines = sold(cx, args, span)?;
    let had: i64 = sold(cx, args, before)?.iter().map(|l| l.sums.supply).sum();
    let mut sums = Sums::default();
    lines.iter().for_each(|l| sums.add(&l.sums));
    let mut filter = json!({ "from": day::write(span.0), "to": day::write(span.1) });
    for k in ["customer_id", "item_id", "item_name"].iter().filter(|k| !args[**k].is_null()) {
        filter[*k] = args[*k].clone();
    }
    let returns: i64 = lines.iter().filter(|l| l.back).map(|l| l.sums.supply).sum();
    let mut count: Vec<i64> = lines.iter().map(|l| l.sale).collect();
    count.dedup();
    Ok(json!({
        "from": day::write(span.0), "to": day::write(span.1), "before": { "from": day::write(before.0), "to": day::write(before.1) },
        "supply": sums.supply, "tax": sums.tax, "total": sums.total, "count": count.len(), "returns": returns, "supply_before": had, "change": state::change(sums.supply, had),
        "months": months, "rows": rows(cx, lines.iter(), &group, split.as_deref(), sums.supply, &filter, span)?,
    }))
}
