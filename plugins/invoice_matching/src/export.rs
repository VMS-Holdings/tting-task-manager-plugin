//! The list as a sheet in the data folder: one page with the invoices, one with their lines beside the order.
use crate::dates;
use crate::invoices;
use crate::list;
use crate::model::{self, Invoice, Line};
use crate::num::{Dec, money_text};
use crate::say::Say;
use crate::world;
use plugin_kit::App;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::serde_json::{Value, json};
use rust_xlsxwriter::{Format, Workbook, Worksheet, XlsxError};
use std::fs;

enum Cell {
    Text(String),
    Number(String),
}

fn text(t: impl Into<String>) -> Cell {
    Cell::Text(t.into())
}

fn dec(d: Option<Dec>) -> Cell {
    d.map_or_else(|| text(""), |d| Cell::Number(d.to_string()))
}

fn money(n: Option<i64>, currency: &str) -> Cell {
    n.map_or_else(|| text(""), |n| Cell::Number(money_text(n.into(), currency)))
}

fn page(sheet: &mut Worksheet, name: &str, head: &[String], rows: &[Vec<Cell>]) -> Result<(), XlsxError> {
    sheet.set_name(name)?;
    let bold = Format::new().set_bold();
    for (x, h) in (0u16..).zip(head) {
        sheet.write_string_with_format(0, x, h, &bold)?;
        sheet.set_column_width(x, 16)?;
    }
    sheet.set_freeze_panes(1, 0)?;
    for (y, row) in (1u32..).zip(rows) {
        for (x, cell) in (0u16..).zip(row) {
            match cell {
                Cell::Text(t) if t.is_empty() => {}
                Cell::Text(t) => {
                    sheet.write_string(y, x, t)?;
                }
                // A sheet keeps its numbers this way. Nothing is worked out with them here.
                Cell::Number(t) => match t.parse::<f64>() {
                    Ok(n) => {
                        let places = t.split_once('.').map_or(0, |(_, p)| p.len());
                        let look = if places == 0 { "#,##0".to_string() } else { format!("#,##0.{}", "0".repeat(places)) };
                        sheet.write_number_with_format(y, x, n, &Format::new().set_num_format(look))?;
                    }
                    Err(_) => {
                        sheet.write_string(y, x, t)?;
                    }
                },
            }
        }
    }
    Ok(())
}

const HEAD: [&str; 17] = [
    "field.number", "field.received", "field.issued", "field.supplier", "field.order_no", "field.ship", "field.voyage", "field.currency", "field.subtotal", "field.tax", "field.total", "field.rate", "field.base_total", "list.state",
    "card.result", "card.why", "field.due",
];
const LINES: [&str; 17] = [
    "sheet.file", "field.supplier", "field.text", "field.part_no", "field.qty", "field.unit", "field.price", "field.discount", "field.amount", "sheet.order_qty", "sheet.order_price", "sheet.order_amount", "inv.diff", "card.why", "field.ship",
    "field.voyage", "field.kind",
];

fn invoice_row(v: &Invoice, base: &str, say: &Say) -> Vec<Cell> {
    let why: Vec<String> = v.reasons.iter().map(|r| say.reason(r)).collect();
    vec![
        text(&v.number), text(&v.received), text(v.issued.clone().unwrap_or_default()), text(&v.supplier), text(&v.order_no), text(&v.ship), text(&v.voyage), text(&v.currency), money(v.subtotal, &v.currency),
        money(v.tax, &v.currency), money(v.total, &v.currency), dec(v.rate_into(base)), money(world::base_total(v, base), base), text(say.word("state", &v.state)), text(say.word("result", &v.result)), text(why.join("\n")),
        text(v.due.clone().unwrap_or_default()),
    ]
}

fn line_row(v: &Invoice, l: &Line, seen: &crate::compare::Seen, order: Option<&model::Order>, why: &str, say: &Say) -> Vec<Cell> {
    let on = l.order_line.and_then(|id| order?.line(id));
    let cur = order.map(|o| o.currency.as_str()).unwrap_or_default();
    vec![
        text(&v.number), text(&v.supplier), text(&l.text), text(&l.part_no), dec(l.qty), text(&l.unit), dec(l.price), money(l.discount, &v.currency), money(l.net(&v.currency), &v.currency), dec(on.and_then(|o| o.qty)),
        dec(on.and_then(|o| o.price)), money(on.and_then(|o| o.net(cur)), cur), money(seen.diff, &v.currency), text(why), text(v.ship_of(l)), text(v.voyage_of(l)), text(say.kind(&l.kind)),
    ]
}

fn book(app: &App, filter: &Value) -> Out<(Workbook, usize)> {
    let (env, c) = (app.env(), app.db()?);
    let base = world::limits(&c)?.base;
    let say = Say::new(&c, &env.texts, &env.lang)?;
    let every = list::rows(&c, dates::today())?;
    let mine = every.iter().any(|r| !r.sample);
    let (mut heads, mut lines) = (vec![], vec![]);
    for r in list::filtered(&c, filter, &every)?.iter().filter(|r| r.sample != mine) {
        let v = model::get(&c, r.id)?;
        let (w, f) = invoices::found(&c, &v)?;
        heads.push(invoice_row(&v, &base, &say));
        for (l, seen) in v.lines.iter().zip(&f.lines) {
            let why: Vec<String> = f.reasons.iter().filter(|x| x.line == Some(l.id)).map(|x| say.reason(x)).collect();
            lines.push(line_row(&v, l, seen, w.order.as_ref(), &why.join("\n"), &say));
        }
    }
    let names = |keys: &[&str]| keys.iter().map(|k| say.t(k, &[("base", base.clone())])).collect::<Vec<_>>();
    let mut out = Workbook::new();
    page(out.add_worksheet(), &say.t("sheet.invoices", &[]), &names(&HEAD), &heads).and_then(|()| page(out.add_worksheet(), &say.t("sheet.lines", &[]), &names(&LINES), &lines)).map_err(|_| user("error.failed"))?;
    Ok((out, heads.len()))
}

pub fn write(app: &App, filter: &Value) -> Rpc {
    let (mut book, n) = book(app, filter)?;
    let data = app.env().data;
    let name = format!("invoices-{}.xlsx", chrono::Local::now().format("%Y-%m-%d-%H%M%S"));
    let file = format!("exports/{name}");
    let failed = || user("error.storage");
    fs::create_dir_all(data.join("exports")).map_err(|_| failed())?;
    book.save(data.join(&file)).map_err(|_| failed())?;
    Ok(json!({ "file": file, "name": name, "path": data.join(&file).to_string_lossy(), "n": n }))
}
