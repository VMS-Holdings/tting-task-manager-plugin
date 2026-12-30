//! The report as an Excel file for the person: four sheets, laid out for A4 paper.
use crate::advise::{scope, year_name};
use crate::app::App;
use crate::book::Key;
use crate::reader::Cx;
use crate::rpc::{Out, Rpc, clip, user};
use crate::{dates, views};
use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder, Workbook, Worksheet, XlsxError};
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;

/// The app copies a file to Downloads right after it is made.
const KEEP: Duration = Duration::from_secs(3600);

impl From<XlsxError> for crate::rpc::Fault {
    fn from(e: XlsxError) -> Self {
        eprintln!("workbook: {e}");
        user("error.failed")
    }
}

/// What the columns of the funds can hold.
pub const SPREADS: [&str; 4] = ["left", "budget", "spent", "open"];

enum Cell {
    Text(String),
    /// Hundredths.
    Money(i64),
    /// Thousandths.
    Rate(Option<i64>),
}

struct Row {
    cells: Vec<Cell>,
    indent: u8,
    /// A row that sums up others.
    bold: bool,
}

struct Looks {
    head: Format,
    note: Format,
    /// Plain and bold.
    text: [Format; 2],
    money: [Format; 2],
    rate: [Format; 2],
    sum: [Format; 3],
}

impl Looks {
    fn new(digits: i64) -> Self {
        let zeros = if digits > 0 { format!(".{}", "0".repeat(digits as usize)) } else { String::new() };
        let base = || Format::new().set_font_size(10.0).set_border_bottom(FormatBorder::Hair).set_align(FormatAlign::VerticalCenter);
        let two = |f: Format| [f.clone(), f.set_bold()];
        let money = |f: Format| f.set_num_format(format!("#,##0{zeros};[Red]-#,##0{zeros}")).set_align(FormatAlign::Right);
        let rate = |f: Format| f.set_num_format("0.0%;[Red]-0.0%").set_align(FormatAlign::Right);
        let total = || Format::new().set_font_size(10.0).set_bold().set_border_top(FormatBorder::Thin).set_border_bottom(FormatBorder::Thin).set_background_color(Color::RGB(0xF2F2F2));
        Looks {
            head: Format::new().set_font_size(10.0).set_bold().set_background_color(Color::RGB(0xE4ECEC)).set_border_bottom(FormatBorder::Thin).set_align(FormatAlign::Center).set_align(FormatAlign::VerticalCenter).set_text_wrap(),
            note: Format::new().set_font_size(10.0).set_text_wrap().set_align(FormatAlign::Top),
            text: two(base()),
            money: two(money(base())),
            rate: two(rate(base())),
            sum: [total(), money(total()), rate(total())],
        }
    }
}

/// How wide a text stands: letters of East Asia take two.
fn wide(s: &str) -> usize {
    s.chars().map(|c| if c as u32 >= 0x1100 { 2 } else { 1 }).sum()
}

/// `note` stands above the titles, `total` is the last row.
fn fill(sheet: &mut Worksheet, looks: &Looks, note: Option<[&str; 2]>, heads: &[String], rows: &[Row], total: Option<&Row>) -> Out<()> {
    let last = heads.len() as u16 - 1;
    let mut widths: Vec<usize> = heads.iter().map(|h| h.lines().map(wide).max().unwrap_or(0) + 2).collect();
    for r in rows.iter().chain(total) {
        for (i, c) in r.cells.iter().enumerate() {
            let w = match c {
                Cell::Text(t) => wide(t) + 2 + usize::from(r.indent) * 2 * usize::from(i == 0),
                Cell::Money(v) => (v / 100).to_string().len() * 4 / 3 + 5,
                Cell::Rate(_) => 8,
            };
            widths[i] = widths[i].max(w);
        }
    }
    let widths: Vec<usize> = widths.into_iter().map(|w| w.clamp(8, 44)).collect();
    for (i, w) in widths.iter().enumerate() {
        sheet.set_column_width(i as u16, *w as f64)?;
    }
    let mut at = 0u32;
    if let Some([text, about]) = note {
        // A merged cell does not grow by itself.
        let lines: usize = text.split('\n').map(|l| wide(l) * 11 / 10 / widths.iter().sum::<usize>() + 1).sum();
        sheet.merge_range(0, 0, 0, last, text, &looks.note)?.set_row_height(0, (lines.min(24) * 15 + 4) as f64)?;
        sheet.merge_range(1, 0, 1, last, about, &looks.note)?;
        at = 2;
    }
    for (i, h) in heads.iter().enumerate() {
        sheet.write_string_with_format(at, i as u16, h, &looks.head)?;
    }
    sheet.set_freeze_panes(at + 1, 1)?.set_repeat_rows(at, at)?;
    for (n, r) in rows.iter().chain(total).enumerate() {
        let (y, b) = (at + 1 + n as u32, usize::from(r.bold));
        let sum = n == rows.len();
        for (i, c) in r.cells.iter().enumerate() {
            let x = i as u16;
            // Always a string, so a text that begins like a formula stays a text.
            match c {
                Cell::Text(t) if sum => sheet.write_string_with_format(y, x, t, &looks.sum[0])?,
                Cell::Text(t) if i == 0 && r.indent > 0 => sheet.write_string_with_format(y, x, t, &looks.text[b].clone().set_indent(r.indent))?,
                Cell::Text(t) => sheet.write_string_with_format(y, x, t, &looks.text[b])?,
                Cell::Money(v) => sheet.write_number_with_format(y, x, *v as f64 / 100.0, if sum { &looks.sum[1] } else { &looks.money[b] })?,
                Cell::Rate(Some(v)) => sheet.write_number_with_format(y, x, *v as f64 / 1000.0, if sum { &looks.sum[2] } else { &looks.rate[b] })?,
                Cell::Rate(None) => sheet.write_string_with_format(y, x, "-", if sum { &looks.sum[2] } else { &looks.rate[b] })?,
            };
        }
    }
    sheet.set_paper_size(9).set_landscape().set_print_fit_to_pages(1, 0).set_margins(0.4, 0.4, 0.5, 0.6, 0.3, 0.3).set_footer("&C&P / &N");
    Ok(())
}

/// Without what a file or a sheet cannot be called.
fn plain(name: &str, max: usize) -> String {
    let name: String = name.chars().map(|c| if c.is_control() || r#"/\:*?"<>|[]"#.contains(c) { ' ' } else { c }).collect();
    clip(clip(&name, max).trim_matches(['.', ' ', '\'']), max)
}

fn sweep(dir: &Path) {
    for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let old = f.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age > KEEP);
        if old && f.path().is_file() {
            let _ = std::fs::remove_file(f.path());
        }
    }
}

pub fn make(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let cx = Cx::new(app, &c, args)?;
    let env = app.env();
    let t = |key: &str| env.texts.t(&env.lang, key, &[]);
    let looks = Looks::new(views::digits(&views::currency(&c, &env.lang)?));
    let by = args["by"].as_str().filter(|b| matches!(*b, "account" | "project" | "fund")).unwrap_or("account");
    let of = (Some(cx.project).filter(|p| *p != 0), cx.year);
    let text = |s: &str| Cell::Text(s.to_string());
    let place = |k: &Key| {
        let name = |n: Option<&String>| Cell::Text(n.cloned().unwrap_or_default());
        [name(cx.base.project(k.project).map(|p| &p.name)), Cell::Text(cx.path(k.account).join(" > ")), name(cx.base.fund(k.fund).map(|f| &f.name))]
    };
    let mut book = Workbook::new();
    let mut names: Vec<String> = vec![];
    let mut sheet = |key: &str| -> Out<Worksheet> {
        let mut name = plain(&t(key), 28);
        if names.contains(&name) || name.is_empty() {
            name = format!("{name} {}", names.len() + 1);
        }
        names.push(name.clone());
        let mut s = Worksheet::new();
        s.set_name(name)?;
        Ok(s)
    };

    let report = app.call("report", &json!({ "project": cx.project, "year": cx.year, "by": by, "short": false }))?;
    // One more column for each fund that has something, when the screen is spread that way.
    let spread = args["spread"].as_str().filter(|w| SPREADS.contains(w));
    let funds: Vec<_> = cx.base.funds.iter().map(|f| (f.id.to_string(), &f.name)).filter(|(f, _)| spread.is_some() && report["total"]["funds"].get(f).is_some()).collect();
    let line = |v: &Value, name: String, indent: u8| {
        let m = |v: &Value, k: &str| Cell::Money(v[k].as_i64().unwrap_or(0));
        let mut cells = vec![Cell::Text(name), m(v, "budget"), m(v, "spent"), m(v, "open"), m(v, "left"), Cell::Rate(v["rate"].as_i64())];
        cells.extend(funds.iter().map(|(f, _)| m(&v["funds"][f], spread.unwrap_or_default())));
        Row { cells, indent, bold: v["leaf"] != true }
    };
    let rows: Vec<Row> = report["rows"].as_array().into_iter().flatten().map(|r| line(r, r["name"].as_str().unwrap_or_default().into(), (r["depth"].as_u64().unwrap_or(1).clamp(1, 8) - 1) as u8 * 2)).collect();
    let heads = [&format!("field.{by}"), "money.budget", "money.spent", "money.open", "money.left", "money.rate"].map(t).into_iter().chain(funds.iter().map(|(_, name)| format!("{name}\n{}", t(&format!("money.{}", spread.unwrap_or_default()))))).collect::<Vec<_>>();
    let about = format!("{} · {} · {} {}", scope(&cx), year_name(&cx), t("sheet.made"), dates::today());
    let note = args["text"].as_str().unwrap_or_default().trim().chars().take(3000).collect::<String>();
    let mut s = sheet("sheet.report")?;
    fill(&mut s, &looks, Some([&note, &about]), &heads, &rows, Some(&line(&report["total"], t("money.total"), 0)))?;
    book.push_worksheet(s);

    let cond = |of: &str| format!("(?1 IS NULL OR {of}.project = ?1) AND {of}.year = ?2");
    let mut rows = vec![];
    for h in views::changes(&c, &cond("h"), of)? {
        for l in &h.lines {
            let [project, account, fund] = place(&Key { project: h.project, account: l.account, fund: l.fund });
            let status = t(if h.ok() { "sheet.ok" } else { "sheet.wait" });
            rows.push(Row { cells: vec![Cell::Text(status), text(&h.approved_on), text(&h.title), project, account, fund, Cell::Money(l.amount), text(&h.reason), text(&h.approve_note)], indent: 0, bold: false });
        }
    }
    let heads = ["field.status", "changes.approved_on", "field.title", "field.project", "field.account", "field.fund", "field.amount", "field.reason", "changes.note"].map(t);
    let mut s = sheet("sheet.changes")?;
    fill(&mut s, &looks, None, &heads, &rows, None)?;
    book.push_worksheet(s);

    let list = views::orders(&c, &cond("o"), of)?;
    let rows: Vec<Row> = list.iter().map(|o| {
        let [project, account, fund] = place(&o.key);
        let status = t(&format!("sheet.{}", o.shown()));
        Row { cells: vec![text(&o.day), text(&o.no), text(&o.what), text(&o.vendor), project, account, fund, Cell::Money(o.amount), Cell::Money(o.paid), Cell::Money(o.left()), Cell::Text(status)], indent: 0, bold: false }
    }).collect();
    let sum = |f: &dyn Fn(&views::Order) -> i64| Cell::Money(list.iter().map(f).sum());
    let none = || text("");
    let total = Row { cells: vec![Cell::Text(t("money.total")), none(), none(), none(), none(), none(), none(), sum(&|o| o.amount), sum(&|o| o.paid), sum(&|o| o.left()), none()], indent: 0, bold: true };
    let heads = ["field.day", "field.order_no", "field.content", "field.vendor", "field.project", "field.account", "field.fund", "orders.amount", "orders.paid", "money.open", "field.status"].map(t);
    let mut s = sheet("sheet.orders")?;
    fill(&mut s, &looks, None, &heads, &rows, Some(&total))?;
    book.push_worksheet(s);

    let list = views::spends(&c, &cond("s"), of)?;
    let rows: Vec<Row> = list.iter().map(|x| {
        let [project, account, fund] = place(&x.key);
        let refund = if x.refund { t("sheet.refund") } else { String::new() };
        Row { cells: vec![text(&x.no()), text(&x.day), text(&x.what), text(&x.vendor), project, account, fund, Cell::Money(x.net()), Cell::Text(refund), text(x.order_what.as_deref().unwrap_or_default())], indent: 0, bold: false }
    }).collect();
    let total = Row { cells: vec![Cell::Text(t("money.total")), none(), none(), none(), none(), none(), none(), Cell::Money(list.iter().map(|x| x.net()).sum()), none(), none()], indent: 0, bold: true };
    let heads = ["field.no", "field.day", "field.what", "field.vendor", "field.project", "field.account", "field.fund", "field.amount", "sheet.refund", "field.order"].map(t);
    let mut s = sheet("sheet.spends")?;
    fill(&mut s, &looks, None, &heads, &rows, Some(&total))?;
    book.push_worksheet(s);

    let dir = env.data.join("out");
    let failed = |e: std::io::Error| {
        eprintln!("out: {e}");
        user("error.storage")
    };
    std::fs::create_dir_all(&dir).map_err(failed)?;
    sweep(&dir);
    let who = if cx.project == 0 { String::new() } else { scope(&cx) };
    let name = format!("{}.xlsx", plain(&format!("{} {who} {}", t("sheet.file"), cx.year), 80));
    std::fs::write(dir.join(&name), book.save_to_buffer()?).map_err(failed)?;
    Ok(json!({ "files": [format!("out/{name}")], "names": [name] }))
}
