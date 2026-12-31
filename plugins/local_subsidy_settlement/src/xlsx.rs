//! The report and the review as Excel files: A4 upright, one page wide, the head on every page. Text is always written as text, so
//! nothing a bank or a person wrote can become a formula.
use crate::form::place;
use crate::report::{Report, Table};
use crate::review::Review;
use crate::store::{Book, today, tr};
use plugin_kit::Env;
use plugin_kit::rpc::{Fault, Out, s, user};
use plugin_kit::serde_json::{Value, json};
use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder, Workbook, Worksheet, XlsxError};
use std::collections::HashSet;
use std::fs;

/// The most characters Excel keeps in a cell.
const CELL: usize = 32_000;

fn broken(e: XlsxError) -> Fault {
    eprintln!("the workbook was not made: {e}");
    user("error.failed")
}

struct Looks {
    title: Format,
    small: Format,
    head: Format,
}

fn cell_format(align: char, bold: bool) -> Format {
    let to = match align {
        'l' => FormatAlign::Left,
        'r' => FormatAlign::Right,
        _ => FormatAlign::Center,
    };
    let f = Format::new().set_font_size(10).set_border(FormatBorder::Thin).set_align(to).set_align(FormatAlign::VerticalCenter).set_text_wrap().set_num_format("#,##0");
    if bold { f.set_bold().set_background_color(Color::RGB(0xF2F4F7)) } else { f }
}

impl Looks {
    fn new() -> Self {
        Looks {
            title: Format::new().set_bold().set_font_size(14).set_align(FormatAlign::VerticalCenter),
            small: Format::new().set_font_size(10).set_align(FormatAlign::VerticalCenter),
            head: Format::new().set_bold().set_font_size(10).set_border(FormatBorder::Thin).set_background_color(Color::RGB(0xE6EEF7)).set_align(FormatAlign::Center).set_align(FormatAlign::VerticalCenter).set_text_wrap(),
        }
    }
}

/// A name Excel takes: at most 31 characters, none of `[]:*?/\`, no quote at either end, and not the same as another.
fn sheet_name(asked: &str, taken: &mut HashSet<String>) -> String {
    let plain: String = asked.chars().map(|c| if "[]:*?/\\".contains(c) || c.is_control() { '_' } else { c }).collect();
    let plain = plain.trim().trim_matches('\'').trim();
    let plain = if plain.is_empty() || plain.eq_ignore_ascii_case("history") { "표" } else { plain };
    // Excel counts in UTF-16.
    let cut = |most: usize| {
        let mut n = 0;
        plain.chars().take_while(|c| { n += c.len_utf16(); n <= most }).collect::<String>().trim_end_matches('\'').to_string()
    };
    let mut name = cut(31);
    let mut n = 2;
    while !taken.insert(name.to_lowercase()) {
        let end = format!(" ({n})");
        name = cut(31 - end.len()) + &end;
        n += 1;
    }
    name
}

fn page(w: &mut Worksheet) {
    w.set_portrait().set_paper_size(9).set_print_fit_to_pages(1, 0).set_margins(0.5, 0.5, 0.6, 0.6, 0.3, 0.3);
}

fn write(w: &mut Worksheet, r: u32, c: u16, v: &Value, f: &Format) -> Result<(), XlsxError> {
    match v {
        Value::Number(n) => w.write_number_with_format(r, c, n.as_f64().unwrap_or(0.0), f)?,
        Value::String(t) if !t.is_empty() => w.write_string_with_format(r, c, t.chars().take(CELL).collect::<String>(), f)?,
        _ => w.write_blank(r, c, f)?,
    };
    Ok(())
}

/// The head and the rows from line `from` on. Gives the line behind them.
fn body(w: &mut Worksheet, t: &Table, from: u32, looks: &Looks) -> Result<u32, XlsxError> {
    let wide = t.align.len();
    // Every cell first: merging keeps the border of the others.
    for (r, at, h) in place(&t.head, wide).unwrap_or_default() {
        let (r1, c1) = (from + r as u32, at as u16);
        if h.cols * h.rows > 1 {
            w.merge_range(r1, c1, r1 + h.rows as u32 - 1, c1 + h.cols as u16 - 1, &h.t, &looks.head)?;
        } else {
            w.write_string_with_format(r1, c1, &h.t, &looks.head)?;
        }
    }
    let first = from + t.head.len() as u32;
    let (plain, bold): (Vec<Format>, Vec<Format>) = t.align.iter().map(|a| (cell_format(*a, false), cell_format(*a, true))).unzip();
    for (n, row) in t.rows.iter().enumerate() {
        let f = if row.kind == "row" { &plain } else { &bold };
        for (c, v) in row.cells.iter().enumerate().take(wide) {
            write(w, first + n as u32, c as u16, v, &f[c])?;
        }
    }
    Ok(first + t.rows.len() as u32)
}

pub fn report(b: &Book, r: &Report) -> Out<Vec<u8>> {
    let mut book = Workbook::new();
    let (looks, mut taken) = (Looks::new(), HashSet::new());
    let mut put = |t: &Table| -> Result<(), XlsxError> {
        let w = book.add_worksheet();
        w.set_name(sheet_name(&t.sheet, &mut taken))?;
        page(w);
        let whole = t.widths.iter().sum::<f64>().max(1.0);
        for (n, x) in t.widths.iter().enumerate() {
            // Shares of the paper in our own forms, and characters in the form of a city.
            w.set_column_width(n as u16, if t.titles.is_some() { *x } else { (x / whole * 110.0).max(7.0) })?;
        }
        let above = match &t.titles {
            Some(titles) => titles.clone(),
            None => {
                let unit = if t.unit.is_empty() { String::new() } else { format!("   (단위: {})", t.unit) };
                vec![format!("{}. {}", t.no.unwrap_or(1), t.title), format!("{} · 사업명: {}{unit}", r.title, b.p.name)]
            }
        };
        for (n, text) in above.iter().enumerate() {
            w.write_string_with_format(n as u32, 0, text.as_str(), if n == 0 { &looks.title } else { &looks.small })?;
        }
        let from = above.len() as u32;
        w.set_repeat_rows(from, from + t.head.len() as u32 - 1)?;
        body(w, t, from, &looks)?;
        Ok(())
    };
    r.tables.iter().try_for_each(&mut put).map_err(broken)?;
    book.save_to_buffer().map_err(broken)
}

/// One sheet of the review, written from top to bottom.
struct Down<'a> {
    w: &'a mut Worksheet,
    looks: &'a Looks,
    at: u32,
}

impl Down<'_> {
    fn line(&mut self, text: &str) -> Result<(), XlsxError> {
        self.w.write_string_with_format(self.at, 0, text.chars().take(CELL).collect::<String>(), &self.looks.small)?;
        self.at += 1;
        Ok(())
    }

    /// `columns`: title and align.
    fn table(&mut self, columns: &[(String, char)], rows: &[(bool, Vec<Value>)]) -> Result<(), XlsxError> {
        for (c, (title, _)) in columns.iter().enumerate() {
            self.w.write_string_with_format(self.at, c as u16, title, &self.looks.head)?;
        }
        let of = |bold| columns.iter().map(|c| cell_format(c.1, bold)).collect::<Vec<_>>();
        let (plain, bold) = (of(false), of(true));
        for (n, (strong, cells)) in rows.iter().enumerate() {
            for (c, v) in cells.iter().enumerate().take(columns.len()) {
                write(self.w, self.at + 1 + n as u32, c as u16, v, &if *strong { &bold } else { &plain }[c])?;
            }
        }
        self.at += rows.len() as u32 + 2;
        Ok(())
    }
}

/// The review on four sheets: the bank against the settlement with the rows behind it, the funds, what was divided, and what goes back.
pub fn review(env: &Env, b: &Book, r: &Review) -> Out<Vec<u8>> {
    let t = |key: &str| tr(env, &format!("review.{key}"), &[]);
    let fund = |n: usize| tr(env, &format!("fund.{n}"), &[]);
    let sum_word = tr(env, "word.sum", &[]);
    let unit = tr(env, "word.unit", &[]);
    let (looks, mut taken, mut book) = (Looks::new(), HashSet::new(), Workbook::new());
    let mut sheet = |title: &str, widths: &[f64], fill: &dyn Fn(&mut Down) -> Result<(), XlsxError>| -> Result<(), XlsxError> {
        let w = book.add_worksheet();
        w.set_name(sheet_name(title, &mut taken))?;
        page(w);
        for (n, x) in widths.iter().enumerate() {
            w.set_column_width(n as u16, *x)?;
        }
        w.write_string_with_format(0, 0, format!("{title} {unit}"), &looks.title)?;
        w.write_string_with_format(1, 0, &b.p.name, &looks.small)?;
        fill(&mut Down { w, looks: &looks, at: 3 })
    };
    let made = (|| {
        sheet(&t("title"), &[24.0, 14.0, 44.0, 18.0], &|d| {
            // Every row behind the difference, not only those the screen shows.
            let bank = crate::review::bank(b, usize::MAX);
            let numbers = ["balance", "settle", "diff"].map(|k| (k == "diff", vec![json!(t(if k == "balance" { "bank" } else { k })), bank[k].clone()]));
            d.table(&[(t("item"), 'l'), (sum_word.clone(), 'r')], &numbers)?;
            if let Some(why) = bank["missing"].as_str() {
                d.line(&t(&format!("missing_{why}")))?;
            }
            let groups = bank["groups"].as_array().map_or(&[][..], Vec::as_slice);
            let name = |g: &Value| t(&format!("group.{}", s(g, "key")));
            d.table(&[(t("item"), 'l'), (sum_word.clone(), 'r')], &groups.iter().map(|g| (false, vec![json!(name(g)), g["amount"].clone()])).collect::<Vec<_>>())?;
            let mut rows: Vec<(bool, Vec<Value>)> = vec![];
            for g in groups {
                if g["key"] == "other" && bank["opening"] != 0 {
                    rows.push((false, vec![json!(name(g)), json!(""), json!(t("opening")), bank["opening"].clone()]));
                }
                rows.extend(g["rows"].as_array().into_iter().flatten().map(|x| (false, vec![json!(name(g)), x["date"].clone(), x["text"].clone(), x["amount"].clone()])));
            }
            if !rows.is_empty() {
                let word = |k: &str| tr(env, k, &[]);
                d.table(&[(t("item"), 'l'), (word("word.date"), 'c'), (word("bank.memo"), 'l'), (sum_word.clone(), 'r')], &rows)?;
            }
            if !bank["gap"].is_null() {
                let amount = bank["gap"]["amount"].as_i64().unwrap_or(0);
                d.line(&tr(env, "review.gap", &[("date", s(&bank["gap"], "date")), ("amount", commas(amount))]))?;
            }
            if b.p.memo.is_empty() { Ok(()) } else { d.line(&format!("{}: {}", t("memo"), b.p.memo)) }
        })?;
        sheet(&t("funds"), &[16.0, 18.0, 14.0, 18.0, 14.0, 18.0], &|d| {
            let columns = [(tr(env, "fund.label", &[]), 'c'), (t("grant"), 'r'), (t("grant_ratio"), 'c'), (t("spent"), 'r'), (t("spent_ratio"), 'c'), (t("left"), 'r')];
            let percent = |v: &Value| v.as_i64().map_or(Value::Null, |n| json!(format!("{n}%")));
            let cells = |name: String, x: &Value| vec![json!(name), x["grant"].clone(), percent(&x["ratio"]), x["spent"].clone(), percent(&x["spent_ratio"]), x["left"].clone()];
            let mut rows: Vec<(bool, Vec<Value>)> = r.funds.iter().enumerate().map(|(n, x)| (false, cells(fund(n + 1), x))).collect();
            rows.push((true, cells(sum_word.clone(), &r.sum)));
            d.table(&columns, &rows)?;
            d.line(&t("round_note"))
        })?;
        sheet(&t("returns"), &[22.0, 16.0, 16.0, 16.0, 16.0, 36.0], &|d| {
            let rows: Vec<(bool, Vec<Value>)> = r
                .returns
                .iter()
                .map(|x| {
                    let part = |n: usize| x.split.map_or(json!(t("undecided")), |a| json!(a[n]));
                    let note = [x.reason.clone(), if x.reinvested { t("reinvested") } else { String::new() }].into_iter().filter(|y| !y.is_empty()).collect::<Vec<_>>().join(" · ");
                    (false, vec![json!(t(&format!("return.{}", x.kind))), json!(x.amount()), part(0), part(1), part(2), json!(note)])
                })
                .collect();
            d.table(&[(t("item"), 'l'), (sum_word.clone(), 'r'), (fund(1), 'r'), (fund(2), 'r'), (fund(3), 'r'), (tr(env, "form.map.note", &[]), 'l')], &rows)
        })?;
        sheet(&t("back"), &[30.0, 18.0, 18.0, 18.0], &|d| {
            let or_open = |v: &Value| if v.is_null() { json!(t("undecided")) } else { v.clone() };
            let cells = |name: String, a: &Value| {
                let whole = a.as_array().map(|x| x.iter().filter_map(Value::as_i64).sum::<i64>());
                vec![json!(name), or_open(&a[0]), or_open(&a[1]), or_open(&json!(whole))]
            };
            let mut rows: Vec<(bool, Vec<Value>)> = r.back["rows"].as_array().into_iter().flatten().map(|x| (false, cells(t(&s(x, "key")), &x["amount"]))).collect();
            rows.push((true, cells(t("back"), &r.back["total"])));
            for (key, word) in [("returned", "returned"), ("left", "to_return")] {
                rows.push((key == "left", vec![json!(t(word)), json!(""), json!(""), or_open(&r.back[key])]));
            }
            d.table(&[(t("item"), 'l'), (fund(1), 'r'), (fund(2), 'r'), (sum_word.clone(), 'r')], &rows)?;
            let method = s(&r.back, "method");
            d.line(&format!("{}: {}", t(&method), t(&format!("{method}_note"))))?;
            if b.p.floor10 {
                d.line(&t("floor10"))?;
            }
            d.line(&t("method_note"))
        })
    })();
    made.map_err(broken)?;
    book.save_to_buffer().map_err(broken)
}

/// `1234567` as `1,234,567`.
pub fn commas(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let grouped: Vec<&str> = digits.as_bytes().rchunks(3).rev().filter_map(|x| std::str::from_utf8(x).ok()).collect();
    format!("{}{}", if n < 0 { "-" } else { "" }, grouped.join(","))
}

/// Keeps a file in `out/` until the app has taken it. What earlier ones left behind goes first.
pub fn keep(env: &Env, project: &str, what: &str, bytes: &[u8]) -> Out<(String, String)> {
    let out = env.data.join("out");
    let failed = |e: std::io::Error| {
        eprintln!("out/ cannot be written: {e}");
        user("error.storage")
    };
    fs::create_dir_all(&out).map_err(failed)?;
    for old in fs::read_dir(&out).map_err(failed)?.flatten() {
        let _ = fs::remove_file(old.path());
    }
    let plain: String = project.chars().map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c }).collect();
    // Names of files are counted in bytes.
    let plain = &plain[..plain.floor_char_boundary(150)];
    let plain = plain.trim().trim_start_matches('.').trim_end_matches('.').trim();
    let name = format!("{}_{what}_{}.xlsx", if plain.is_empty() { "_" } else { plain }, today().format("%Y%m%d"));
    fs::write(out.join(&name), bytes).map_err(failed)?;
    Ok((format!("out/{name}"), name))
}
