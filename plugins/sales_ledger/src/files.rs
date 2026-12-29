//! Files made for the person: tables as `.csv`, papers as `.html`. The app moves them to the downloads.
use crate::check::int;
use crate::cx::Cx;
use crate::rpc::{Out, Rpc, s, user};
use crate::{customers, day, ledger, money, owed, report, sales};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// Keeps the file under the data folder and gives `Made`.
pub fn make(cx: &Cx, stem: &str, ext: &str, text: String) -> Rpc {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    sweep(&cx.data);
    let clean: String = stem.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c }).collect();
    // File systems take 255 bytes, and a name can be 80 letters of three bytes.
    let mut cut = clean.len().min(200);
    while !clean.is_char_boundary(cut) {
        cut -= 1;
    }
    let name = format!("{}.{ext}", clean[..cut].trim());
    let dir = format!("tmp/export/{}-{}-{}", day::now_ms(), std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed));
    let write = || {
        std::fs::create_dir_all(cx.data.join(&dir))?;
        std::fs::write(cx.data.join(&dir).join(&name), &text)
    };
    write().map_err(|e| {
        eprintln!("file: {e}");
        user("error.file")
    })?;
    Ok(json!({ "file": format!("{dir}/{name}"), "name": name, "text": text }))
}

/// Files handed to the app an hour ago are done with. Newer ones may still be on their way from the MCP server.
pub fn sweep(data: &Path) {
    for f in std::fs::read_dir(data.join("tmp/export")).into_iter().flatten().flatten() {
        let old = f.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|t| t > Duration::from_secs(3600));
        if old {
            let _ = std::fs::remove_dir_all(f.path());
        }
    }
}

pub enum Cell {
    Text(String),
    Number(String),
}

/// A table a spreadsheet opens: the mark in front tells it the text is UTF-8.
pub fn csv(rows: &[Vec<Cell>]) -> String {
    let mut out = String::from("\u{feff}");
    for row in rows {
        let cells: Vec<String> = row
            .iter()
            .map(|cell| {
                let text = match cell {
                    Cell::Number(n) => n.clone(),
                    // A text that begins like a formula would be run as one.
                    Cell::Text(t) if t.starts_with(['=', '+', '-', '@', '\t', '\r']) => format!("'{t}"),
                    Cell::Text(t) => t.clone(),
                };
                if text.contains([',', '"', '\n', '\r']) { format!("\"{}\"", text.replace('"', "\"\"")) } else { text }
            })
            .collect();
        out.push_str(&cells.join(","));
        out.push_str("\r\n");
    }
    out
}

struct Sheet<'a> {
    cx: &'a Cx<'a>,
    rows: Vec<Vec<Cell>>,
}

impl Sheet<'_> {
    fn new<'a>(cx: &'a Cx<'a>, heads: &[&str]) -> Sheet<'a> {
        Sheet { cx, rows: vec![heads.iter().map(|k| Cell::Text(cx.t(k, &[]))).collect()] }
    }

    fn money(&self, v: &Value) -> Cell {
        Cell::Number(int(v).map(|n| money::plain(n, self.cx.places())).unwrap_or_default())
    }

    fn price(&self, fine: i64) -> Cell {
        let places = self.cx.places();
        let whole = fine % money::PRICE == 0;
        Cell::Number(if whole { money::plain(fine / money::PRICE, places) } else { money::plain(fine, places + money::FINE).trim_end_matches('0').into() })
    }
}

fn text(v: &Value) -> Cell {
    Cell::Text(v.as_str().unwrap_or_default().into())
}

fn number(v: &Value) -> Cell {
    Cell::Number(int(v).map(|n| n.to_string()).unwrap_or_default())
}

/// Thousandths as a plain number: `10`, `1.5`.
fn qty(v: &Value) -> Cell {
    Cell::Number(int(v).map(|n| money::plain(n, 3).trim_end_matches('0').trim_end_matches('.').to_string()).unwrap_or_default())
}

pub fn export(cx: &Cx, args: &Value) -> Rpc {
    let what = s(args, "what");
    let (sheet, who) = match what.as_str() {
        "sales" => (sales_sheet(cx, args)?, String::new()),
        "receivables" => (receivables_sheet(cx, args)?, String::new()),
        "ledger" => ledger_sheet(cx, args)?,
        "report" => (report_sheet(cx, args)?, String::new()),
        _ => return Err(user("error.failed")),
    };
    let stem: Vec<String> = [cx.t(&format!("csv.{what}"), &[]), who, day::write(cx.today)].into_iter().filter(|p| !p.is_empty()).collect();
    make(cx, &stem.join("_"), "csv", csv(&sheet.rows))
}

fn sales_sheet<'a>(cx: &'a Cx<'a>, args: &Value) -> Out<Sheet<'a>> {
    let mut sheet = Sheet::new(
        cx,
        &["sales.date", "sales.number", "sales.customer", "form.item", "form.spec", "form.qty", "form.unit", "form.price", "form.tax_mode", "form.supply", "form.tax", "form.total", "form.note", "form.due", "paid.return", "form.memo"],
    );
    for id in sales::wanted(cx, args)? {
        let sale = sales::load(cx, id)?;
        for line in sales::lines(cx, id)? {
            sheet.rows.push(vec![
                Cell::Text(sale.date.clone()),
                Cell::Text(sale.number()),
                Cell::Text(sale.customer.clone()),
                Cell::Text(line.name),
                Cell::Text(line.spec),
                qty(&json!(line.qty)),
                Cell::Text(line.unit),
                sheet.price(line.price),
                Cell::Text(cx.t(&format!("tax.{}", sale.tax_mode), &[])),
                sheet.money(&json!(line.sums.supply)),
                sheet.money(&json!(line.sums.tax)),
                sheet.money(&json!(line.sums.total)),
                Cell::Text(line.note),
                Cell::Text(sale.due.clone()),
                Cell::Text(if sale.is_return { cx.t("csv.yes", &[]) } else { String::new() }),
                Cell::Text(sale.memo.clone()),
            ]);
        }
    }
    Ok(sheet)
}

fn receivables_sheet<'a>(cx: &'a Cx<'a>, args: &Value) -> Out<Sheet<'a>> {
    let mut sheet = Sheet::new(cx, &["receive.customer", "receive.balance", "receive.overdue", "receive.days", "receive.last_paid", "form.amount", "receive.limit"]);
    let (plain, find) = (s(args, "text").to_lowercase(), customers::key(&s(args, "text")));
    let hit = |name: &str| name.to_lowercase().contains(&plain) || customers::key(name).contains(&find);
    let mut rows = customers::shown(cx, None, &owed::books(cx, None, None)?)?;
    let only = int(&args["customer_id"]);
    rows.retain(|c| only.is_none_or(|id| c["id"] == json!(id)) && c["balance"] != json!(0) && hit(c["name"].as_str().unwrap_or_default()));
    rows.sort_by_key(|c| std::cmp::Reverse((int(&c["overdue"]), int(&c["balance"]))));
    for c in rows {
        sheet.rows.push(vec![
            text(&c["name"]),
            sheet.money(&c["balance"]),
            sheet.money(&c["overdue"]),
            number(&c["overdue_days"]),
            text(&c["last_paid"]["date"]),
            sheet.money(&c["last_paid"]["amount"]),
            sheet.money(&c["limit"]),
        ]);
    }
    Ok(sheet)
}

fn ledger_sheet<'a>(cx: &'a Cx<'a>, args: &Value) -> Out<(Sheet<'a>, String)> {
    let shown = ledger::show(cx, args)?;
    let mut sheet = Sheet::new(cx, &["ledger.date", "ledger.what", "sales.number", "sales.item", "ledger.sale", "ledger.payment", "ledger.balance", "form.memo"]);
    let blank = || Cell::Text(String::new());
    if ledger::has_carry(args) {
        sheet.rows.push(vec![blank(), Cell::Text(cx.t("ledger.carry", &[])), blank(), blank(), blank(), blank(), sheet.money(&shown["carry"]), blank()]);
    }
    for r in shown["rows"].as_array().into_iter().flatten() {
        let moved = |v: &Value| if *v == json!(0) { Cell::Text(String::new()) } else { sheet.money(v) };
        let row = vec![
            text(&r["date"]),
            Cell::Text(ledger::what(cx, r)),
            text(&r["number"]),
            Cell::Text(ledger::title(cx, r)),
            moved(&r["sale"]),
            moved(&r["paid"]),
            sheet.money(&r["balance"]),
            text(&r["memo"]),
        ];
        sheet.rows.push(row);
    }
    Ok((sheet, shown["customer"]["name"].as_str().unwrap_or_default().into()))
}

fn report_sheet<'a>(cx: &'a Cx<'a>, args: &Value) -> Out<Sheet<'a>> {
    let shown = report::show(cx, args)?;
    let group = opt_group(args, "group").unwrap_or("customer".into());
    let split = opt_group(args, "split").filter(|s| *s != group);
    let head = |group: &str| format!("report.by_{group}");
    let (group, inner) = (head(&group), head(split.as_deref().unwrap_or_default()));
    let mut heads = vec![group.as_str()];
    if split.is_some() {
        heads.push(&inner);
    }
    heads.extend(["report.count", "report.qty", "form.unit", "report.supply", "report.tax", "report.total", "report.share"]);
    let mut sheet = Sheet::new(cx, &heads);
    for row in shown["rows"].as_array().into_iter().flatten() {
        let parts = if split.is_some() { row["parts"].as_array().cloned().unwrap_or_default() } else { vec![Value::Null] };
        for part in &parts {
            let (r, mut line) = if split.is_some() { (part, vec![text(&row["name"]), text(&part["name"])]) } else { (row, vec![text(&row["name"])]) };
            line.extend([
                number(&r["count"]),
                qty(&r["qty"]),
                text(&r["unit"]),
                sheet.money(&r["supply"]),
                sheet.money(&r["tax"]),
                sheet.money(&r["total"]),
                Cell::Number(int(&r["share"]).map(|n| money::plain(n, 1)).unwrap_or_default()),
            ]);
            sheet.rows.push(line);
        }
    }
    Ok(sheet)
}

fn opt_group(args: &Value, field: &str) -> Option<String> {
    crate::rpc::opt(args, field).filter(|g| report::GROUPS.contains(&g.as_str()))
}
