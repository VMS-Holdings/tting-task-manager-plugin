//! The workbook to download: the register, what moved, held deposits and differences of one day.
use crate::app::App;
use crate::book::Book;
use crate::coop::Data;
use crate::day;
use crate::rpc::{Fault, Rpc, user};
use crate::views::{View, day_of};
use rust_xlsxwriter::{Format, FormatAlign, Workbook, Worksheet, XlsxError};
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;

const FOLDER: &str = "exports";
/// The app copies a file right after it is made. A second one asked for at the same time leaves it alone.
const KEEP: Duration = Duration::from_secs(600);

enum Cell {
    Text(String),
    Count(i64),
    Money(i64),
}

impl Cell {
    fn of(v: &Value) -> Self {
        Cell::Text(v.as_str().unwrap_or_default().to_string())
    }
}

struct Style {
    head: Format,
    title: Format,
    text: Format,
    count: Format,
    money: Format,
    bold_count: Format,
    bold_money: Format,
    digits: u32,
}

impl From<XlsxError> for Fault {
    fn from(e: XlsxError) -> Self {
        eprintln!("workbook: {e}");
        user("error.storage")
    }
}

/// Text always goes in as text: a name that begins with `=` is no formula.
fn put(ws: &mut Worksheet, st: &Style, r: u32, cells: &[Cell], bold: bool) -> Result<(), XlsxError> {
    for (c, cell) in cells.iter().enumerate() {
        let c = c as u16;
        match cell {
            Cell::Text(s) => ws.write_string_with_format(r, c, s, if bold { &st.title } else { &st.text })?,
            Cell::Count(n) => ws.write_number_with_format(r, c, *n as f64, if bold { &st.bold_count } else { &st.count })?,
            Cell::Money(n) => ws.write_number_with_format(r, c, *n as f64 / 10f64.powi(st.digits as i32), if bold { &st.bold_money } else { &st.money })?,
        };
    }
    Ok(())
}

fn page(book: &mut Workbook, st: &Style, name: &str, line: &str, heads: &[(String, f64)], rows: Vec<Vec<Cell>>, total: Option<Vec<Cell>>) -> Result<(), XlsxError> {
    let ws = book.add_worksheet();
    let name: String = name.chars().filter(|c| !"[]:*?/\\'".contains(*c)).take(31).collect();
    ws.set_name(&name)?;
    ws.write_string_with_format(0, 0, line, &st.text)?;
    for (c, (text, width)) in heads.iter().enumerate() {
        ws.write_string_with_format(1, c as u16, text, &st.head)?;
        ws.set_column_width(c as u16, *width)?;
    }
    ws.set_freeze_panes(2, 0)?;
    let last = rows.len() as u32 + 2;
    for (i, row) in rows.iter().enumerate() {
        put(ws, st, i as u32 + 2, row, false)?;
    }
    if let Some(total) = total {
        put(ws, st, last, &total, true)?;
    }
    Ok(())
}

fn write(app: &App, data: &Data, at: &str, from: &str, today: &str, path: &Path) -> Result<(), Fault> {
    let e = app.env();
    let say = |key: &str| e.texts.t(&e.lang, key, &[]);
    let digits = data.digits();
    let number = if digits == 0 { "#,##0" } else { "#,##0.00" };
    let st = Style {
        head: Format::new().set_bold().set_background_color(0xE8F3ED).set_align(FormatAlign::Center),
        title: Format::new().set_bold(),
        text: Format::new(),
        count: Format::new().set_num_format("#,##0"),
        money: Format::new().set_num_format(number),
        bold_count: Format::new().set_bold().set_num_format("#,##0"),
        bold_money: Format::new().set_bold().set_num_format(number),
        digits,
    };
    let heads = |all: &[(&str, f64)]| all.iter().map(|(k, w)| (say(k), *w)).collect::<Vec<_>>();
    let as_of = e.texts.t(&e.lang, "sheet.as_of", &[("date", at.to_string())]);
    let v = View::new(data, today);
    let n = |r: &Value, k: &str| r[k].as_i64().unwrap_or(0);
    let sums = |t: &Value| [Cell::Count(n(t, "shares")), Cell::Money(n(t, "book")), Cell::Money(n(t, "confirmed")), Cell::Money(n(t, "gap"))];
    let state = |r: &Value| Cell::Text(say(&format!("state.{}", r["state"].as_str().unwrap_or("ok"))));
    let person = |r: &Value| [Cell::of(&r["no"]), Cell::of(&r["name"]), Cell::of(&r["phone4"])];
    let blank = |n: usize| (0..n).map(|_| Cell::Text(String::new()));
    let sum_word = || Cell::Text(say("moves.total"));
    let mut book = Workbook::new();

    let all = v.members(&json!({ "at": at, "status": "all" }))?;
    let rows = all["rows"].as_array().into_iter().flatten().map(|r| {
        let mut row: Vec<Cell> = person(r).into();
        row.extend([Cell::of(&r["joined"]), Cell::of(&r["left"])]);
        row.extend(sums(r));
        row.push(state(r));
        let aliases = r["aliases"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join(", ");
        row.extend([Cell::Text(aliases), Cell::of(&r["note"])]);
        row
    });
    let total = [sum_word()].into_iter().chain(blank(4)).chain(sums(&all["total"])).collect();
    let titles = heads(&[
        ("field.no", 9.0), ("field.name", 16.0), ("sheet.phone", 9.0), ("field.joined", 12.0), ("field.left", 12.0), ("members.shares", 9.0), ("members.book", 14.0), ("members.confirmed", 14.0), ("members.gap", 14.0),
        ("sheet.state", 14.0), ("field.aliases", 22.0), ("field.note", 32.0),
    ]);
    page(&mut book, &st, &say("sheet.members"), &as_of, &titles, rows.collect(), Some(total))?;

    let moves = v.moves(from, at)?;
    let unit = data.unit();
    let range = e.texts.t(&e.lang, "sheet.range", &[("from", from.to_string()), ("to", at.to_string())]);
    let four = |r: &Value| -> Vec<Cell> {
        let all = ["open", "up", "down", "close"].map(|k| n(r, k));
        all.iter().map(|n| Cell::Count(*n)).chain(all.iter().map(|n| Cell::Money(n * unit))).collect()
    };
    let rows = moves["rows"].as_array().into_iter().flatten().map(|r| person(&r["member"]).into_iter().chain(four(r)).collect());
    let mut titles = heads(&[("field.no", 9.0), ("field.name", 16.0), ("sheet.phone", 9.0)]);
    for of in ["moves.shares", "moves.amount"] {
        titles.extend(["moves.open", "moves.up", "moves.down", "moves.close"].map(|k| (format!("{} ({})", say(k), say(of)), 16.0)));
    }
    let total = [sum_word()].into_iter().chain(blank(2)).chain(four(&moves["total"])).collect();
    page(&mut book, &st, &say("sheet.moves"), &range, &titles, rows.collect(), Some(total))?;

    let mut held: Vec<_> = data.deposits.values().filter(|d| d.held() && d.date.as_str() <= at).collect();
    held.sort_by_key(|d| std::cmp::Reverse((&d.date, &d.time, d.id)));
    let rows = held.iter().map(|d| {
        let reasons = v.names.reasons(d);
        let why = reasons.iter().map(|r| say(&format!("reason.{r}"))).collect::<Vec<_>>().join(", ");
        let who = v.cands(d, &reasons).iter().map(|c| format!("{} ({})", data.members[&c.member].name, data.members[&c.member].no)).collect::<Vec<_>>().join(", ");
        vec![Cell::Text(d.date.clone()), Cell::Text(d.time.clone()), Cell::Text(d.name.clone()), Cell::Money(d.amount), Cell::Text(d.memo.clone()), Cell::Text(why), Cell::Text(who)]
    });
    let total = [sum_word()].into_iter().chain(blank(2)).chain([Cell::Money(held.iter().map(|d| d.amount).sum())]).collect();
    let titles = heads(&[("field.date", 12.0), ("field.time", 10.0), ("field.payer", 20.0), ("field.amount", 14.0), ("field.memo", 24.0), ("sheet.reason", 28.0), ("sheet.candidates", 36.0)]);
    page(&mut book, &st, &say("sheet.held"), &as_of, &titles, rows.collect(), Some(total))?;

    let day = Book::new(data, at);
    let gaps = data.ordered().into_iter().filter(|m| day.state(m) != "ok").map(|m| {
        let s = day.get(m.id);
        let word = say(&format!("state.{}", day.state(m)));
        let texts = [m.no.clone(), m.name.clone(), m.phone4.clone()].map(Cell::Text);
        texts.into_iter().chain([Cell::Count(s.shares), Cell::Money(s.book), Cell::Money(s.confirmed()), Cell::Money(s.gap()), Cell::Text(word), Cell::Money(s.pending(unit))]).collect()
    });
    let titles = heads(&[("field.no", 9.0), ("field.name", 16.0), ("sheet.phone", 9.0), ("gaps.shares", 9.0), ("gaps.book", 14.0), ("gaps.confirmed", 14.0), ("gaps.diff", 14.0), ("sheet.state", 14.0), ("gaps.pending", 14.0)]);
    page(&mut book, &st, &say("sheet.gaps"), &as_of, &titles, gaps.collect(), None)?;
    book.save(path)?;
    Ok(())
}

/// Writes the workbook into the plugin's own folder. Gives its path there and the name to download it under.
pub fn export(app: &App, at: &str, from: &str) -> Rpc {
    let data = Data::load(&app.db()?)?;
    let e = app.env();
    let today = app.today();
    let at = day_of(at, &today)?;
    let from = if from.trim().is_empty() { format!("{}-01-01", &at[..4]) } else { day::parse(from.trim()).map(day::text).ok_or_else(|| user("error.date_bad"))? };
    if from > at {
        return Err(user("error.date_bad"));
    }
    let folder = e.data.join(FOLDER);
    let fail = |e: std::io::Error| {
        eprintln!("exports: {e}");
        user("error.storage")
    };
    std::fs::create_dir_all(&folder).map_err(fail)?;
    let base: String = e.texts.t(&e.lang, "sheet.file", &[]).chars().map(|c| if c.is_whitespace() || "/\\:*?\"<>|".contains(c) { '-' } else { c }).collect();
    let name = format!("{base}_{at}.xlsx");
    write(app, &data, &at, &from, &today, &folder.join(&name))?;
    for old in std::fs::read_dir(&folder).into_iter().flatten().flatten().filter(|f| f.file_name() != name.as_str()) {
        if old.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|age| age > KEEP)) {
            let _ = std::fs::remove_file(old.path());
        }
    }
    Ok(json!({ "file": format!("{FOLDER}/{name}"), "name": name }))
}
