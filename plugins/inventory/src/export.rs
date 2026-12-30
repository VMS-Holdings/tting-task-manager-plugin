//! Spreadsheets and PDFs for a person to take out.
use crate::app::Cx;
use crate::clock;
use crate::items::{Item, Shelf, Which};
use crate::num::{PRICE, QTY};
use crate::rpc::{Out, Rpc, ids, s, strings, user, yes};
use crate::sheet::{self, Cell};
use crate::{db, drafts, files, history, num, partners, pdf, safety, summary, txs};
use serde_json::{Value, json};
use std::collections::HashMap;

const PAGES_TOP: usize = 300;

struct Page {
    head: Vec<String>,
    rows: Vec<Vec<Cell>>,
    /// The day in the name of the file.
    day: i64,
}

fn text(v: &Value) -> Cell {
    Cell::Text(v.as_str().unwrap_or_default().to_string())
}

/// A quantity as `num::json` gave it.
fn amount(v: &Value) -> Cell {
    num::parse(&v.to_string(), QTY).map_or_else(|| Cell::from(""), |n| Cell::Num(n, QTY))
}

fn time(v: &Value) -> Cell {
    Cell::Text(v.as_i64().map(clock::stamp).unwrap_or_default())
}

pub fn make(cx: &Cx, args: &Value) -> Rpc {
    let what = s(args, "what");
    let page = match what.as_str() {
        "items" => items(cx, args)?,
        "low" => low(cx, args)?,
        "summary" => totals(cx, args)?,
        "history" => records(cx, args)?,
        "tx" => record(cx, args)?,
        "drafts" => unfinished(cx, args)?,
        "partners" => people(cx, args)?,
        _ => return Err(user("error.failed")),
    };
    let title = cx.say(&format!("file.{}", if what == "tx" { "history" } else { &what }), &[]);
    let data = sheet::write(&cx.say("name", &[]), &page.head, &page.rows)?;
    files::export(cx.env, &format!("{title}_{}.xlsx", clock::compact(page.day)), &data)
}

fn items(cx: &Cx, args: &Value) -> Out<Page> {
    let mut shelf = Shelf::load(cx, Which::Live)?;
    if args["ids"].is_array() {
        let order: HashMap<i64, usize> = ids(args, "ids").into_iter().enumerate().map(|(n, id)| (id, n)).collect();
        shelf.items.retain(|i| order.contains_key(&i.id));
        shelf.items.sort_by_key(|i| order[&i.id]);
    }
    let mut columns = strings(args, "columns");
    if columns.is_empty() {
        columns = ["name", "sku", "barcode", "stock", "safety", "buy", "sell"].map(String::from).to_vec();
        columns.extend(shelf.attrs.iter().map(|a| format!("attr:{}", a.id)));
        columns.push("created".into());
    } else if !columns.iter().any(|c| c == "name") {
        columns.insert(0, "name".into());
    }
    let attr = |c: &str| c.strip_prefix("attr:").and_then(|id| id.parse::<i64>().ok()).and_then(|id| shelf.attrs.iter().find(|a| a.id == id));
    columns.retain(|c| ["name", "sku", "barcode", "stock", "safety", "buy", "sell", "created", "created_at"].contains(&c.as_str()) || attr(c).is_some());
    let head = columns.iter().map(|c| attr(c).map_or_else(|| cx.say(&format!("field.{}", c.trim_end_matches("_at")), &[]), |a| a.name.clone())).collect();
    let cell = |i: &Item, c: &str| match c {
        "name" => i.name.as_str().into(),
        "sku" => i.sku.as_str().into(),
        "barcode" => i.barcode.as_str().into(),
        "stock" => Cell::Num(i.stock, QTY),
        "safety" => i.safety.map_or_else(|| "".into(), |n| Cell::Num(n, QTY)),
        "buy" => Cell::Num(i.buy, PRICE),
        "sell" => Cell::Num(i.sell, PRICE),
        _ => match attr(c) {
            Some(a) => {
                let v = shelf.value(i, a);
                // Longer than a cell can hold exactly: it goes in as text.
                match num::parse(&v, 6).filter(|n| a.kind == "number" && n.abs() < 1_000_000_000_000_000) {
                    Some(n) => Cell::Num(n, 6),
                    None => v.into(),
                }
            }
            None => clock::day(i.created_at).to_string().into(),
        },
    };
    let rows = shelf.items.iter().map(|i| columns.iter().map(|c| cell(i, c)).collect()).collect();
    Ok(Page { head, rows, day: cx.now })
}

fn heads(cx: &Cx, keys: &[&str]) -> Vec<String> {
    keys.iter().map(|k| cx.say(k, &[])).collect()
}

fn low(cx: &Cx, args: &Value) -> Out<Page> {
    let mut shelf = Shelf::load(cx, Which::Live)?;
    if args["ids"].is_array() {
        let only = ids(args, "ids");
        shelf.items.retain(|i| only.contains(&i.id));
    }
    let mut head = heads(cx, &["field.kind", "field.name", "field.sku", "field.attrs", "field.safety", "field.stock"]);
    head.push(heads(cx, &["low.short", "low.spare"]).join(" / "));
    let mut rows = vec![];
    for (name, list) in safety::groups(&shelf) {
        let label = cx.say(&format!("status.{name}"), &[]);
        rows.extend(list.iter().map(|r| vec![label.clone().into(), text(&r["name"]), text(&r["sku"]), text(&r["line"]), amount(&r["safety"]), amount(&r["stock"]), amount(&r["gap"])]));
    }
    Ok(Page { head, rows, day: cx.now })
}

fn skus(cx: &Cx) -> Out<HashMap<i64, String>> {
    Ok(db::all(cx.c, "SELECT id, sku FROM items", [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect())
}

fn totals(cx: &Cx, args: &Value) -> Out<Page> {
    let (all, skus) = (summary::make(cx, args)?, skus(cx)?);
    let daily = yes(args, "daily");
    let mut head = heads(cx, &["field.item", "field.sku", "field.attrs", "summary.in", "summary.out", "summary.adjust", "summary.end"]);
    let line = |r: &Value, day: Option<&Value>| {
        let sku = r["item"]["id"].as_i64().and_then(|id| skus.get(&id).cloned()).unwrap_or_default();
        let mut row: Vec<Cell> = day.map(text).into_iter().collect();
        row.extend([text(&r["item"]["name"]), sku.into(), text(&r["item"]["line"]), amount(&r["in"]), amount(&r["out"]), amount(&r["adjust"]), amount(&r["end"])]);
        row
    };
    let list = |v: &Value| v["rows"].as_array().cloned().unwrap_or_default();
    let mut rows: Vec<Vec<Cell>> = vec![];
    if daily {
        head.insert(0, cx.say("field.date", &[]));
        for d in all["days"].as_array().into_iter().flatten() {
            rows.extend(list(d).iter().map(|r| line(r, Some(&d["day"]))));
        }
    } else {
        rows.extend(list(&all).iter().map(|r| line(r, None)));
        let t = &all["total"];
        rows.push(vec![cx.say("summary.total", &[]).into(), "".into(), "".into(), amount(&t["in"]), amount(&t["out"]), amount(&t["adjust"]), amount(&t["end"])]);
    }
    Ok(Page { head, rows, day: cx.now })
}

/// One row for each item of each record.
fn records(cx: &Cx, args: &Value) -> Out<Page> {
    let (after, people) = (summary::balances(cx)?, partners::references(cx.c)?);
    let names: HashMap<i64, (String, String)> = db::all(cx.c, "SELECT id, name, sku FROM items", [], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?.into_iter().collect();
    let mut rows = vec![];
    for id in history::matching(cx, &args["filter"], &s(args, "sort"))? {
        let Some(t) = txs::row(cx.c, id)? else { continue };
        let partner = t.partner.and_then(|p| people.get(&p)).map(|p| s(p, "name")).unwrap_or_default();
        let state = if t.deleted_at.is_some() {
            cx.say("history.deleted", &[])
        } else if t.version > 1 {
            cx.say("history.edited", &[])
        } else {
            String::new()
        };
        for (item, delta) in txs::deltas(cx.c, id)? {
            let (name, sku) = names.get(&item).cloned().unwrap_or_default();
            let left = after.get(&(id, item)).map_or_else(|| "".into(), |n| Cell::Num(*n, QTY));
            rows.push(vec![
                clock::stamp(t.at).into(),
                cx.say(&format!("kind.{}", t.kind), &[]).into(),
                partner.clone().into(),
                name.into(),
                sku.into(),
                Cell::Num(delta, QTY),
                left,
                t.memo.clone().into(),
                state.clone().into(),
            ]);
        }
    }
    let head = heads(cx, &["field.date", "field.kind", "field.partner", "field.item", "field.sku", "history.change", "history.after", "field.memo", "history.f_changed"]);
    Ok(Page { head, rows, day: cx.now })
}

fn record(cx: &Cx, args: &Value) -> Out<Page> {
    let t = txs::view(cx, args["id"].as_i64().unwrap_or_default(), args["version"].as_i64())?;
    let skus = skus(cx)?;
    let head = heads(cx, &["field.date", "field.kind", "field.partner", "field.item", "field.sku", "field.qty", "history.change", "history.after", "field.memo"]);
    let rows = t["lines"].as_array().into_iter().flatten().map(|l| {
        let sku = l["item"]["id"].as_i64().and_then(|id| skus.get(&id).cloned()).unwrap_or_default();
        let kind = cx.say(&format!("kind.{}", s(&t, "kind")), &[]);
        vec![time(&t["at"]), kind.into(), text(&t["partner"]["name"]), text(&l["item"]["name"]), sku.into(), amount(&l["qty"]), amount(&l["delta"]), amount(&l["after"]), text(&t["memo"])]
    });
    Ok(Page { head, rows: rows.collect(), day: t["at"].as_i64().unwrap_or(cx.now) })
}

fn unfinished(cx: &Cx, args: &Value) -> Out<Page> {
    let (all, skus, only) = (drafts::list(cx, args)?, skus(cx)?, ids(args, "ids"));
    let head = heads(cx, &["draft.made", "field.kind", "field.date", "field.partner", "field.item", "field.sku", "field.qty", "field.memo"]);
    let mut rows = vec![];
    for d in all["drafts"].as_array().into_iter().flatten().filter(|d| only.is_empty() || d["id"].as_i64().is_some_and(|id| only.contains(&id))) {
        let kind = cx.say(&format!("kind.{}", s(d, "kind")), &[]);
        let first = || vec![time(&d["created_at"]), kind.clone().into(), time(&d["at"]), text(&d["partner"]["name"])];
        let lines = d["lines"].as_array().cloned().unwrap_or_default();
        for l in &lines {
            let sku = l["item"]["id"].as_i64().and_then(|id| skus.get(&id).cloned()).unwrap_or_default();
            let mut row = first();
            row.extend([text(&l["item"]["name"]), sku.into(), amount(&l["qty"]), text(&d["memo"])]);
            rows.push(row);
        }
        if lines.is_empty() {
            let mut row = first();
            row.extend(["".into(), "".into(), "".into(), text(&d["memo"])]);
            rows.push(row);
        }
    }
    Ok(Page { head, rows, day: cx.now })
}

fn people(cx: &Cx, args: &Value) -> Out<Page> {
    let (kind, only) = (s(args, "kind"), ids(args, "ids"));
    let fits = |p: &Value| p["deleted_at"].is_null() && (kind.is_empty() || p["kind"] == kind.as_str()) && (only.is_empty() || p["id"].as_i64().is_some_and(|id| only.contains(&id)));
    let all = partners::list(cx.c)?;
    let rows = all.iter().filter(|p| fits(p)).map(|p| {
        let mut row = vec![Cell::from(cx.say(&format!("partner.{}", s(p, "kind")), &[]))];
        row.extend(["name", "phone", "email", "address", "memo"].map(|k| text(&p[k])));
        row
    });
    Ok(Page { rows: rows.collect(), head: heads(cx, &["field.kind", "field.name", "field.phone", "field.email", "field.address", "field.memo"]), day: cx.now })
}

/// The screen draws the pages, because only it has the letters of every language.
pub fn paper(cx: &Cx, args: &Value) -> Rpc {
    let pages = args["pages"].as_array().filter(|p| !p.is_empty() && p.len() <= PAGES_TOP).ok_or_else(|| user("error.failed"))?;
    let plain = |p: &Value| p.as_str().map(|t| t.rsplit(',').next().unwrap_or(t)).and_then(files::unpack);
    let pages = pages.iter().map(plain).collect::<Option<Vec<_>>>().ok_or_else(|| user("error.failed"))?;
    let day = args["id"].as_i64().map(|id| txs::row(cx.c, id)).transpose()?.flatten().map_or(cx.now, |t| t.at);
    files::export(cx.env, &format!("{}_{}.pdf", cx.say("file.history", &[]), clock::compact(day)), &pdf::make(&pages)?)
}

/// Where an exported file is on this computer, for assistants outside the app.
pub fn place(cx: &Cx, made: &Value) -> Value {
    json!(cx.env.data.join(s(made, "file")).to_string_lossy())
}
