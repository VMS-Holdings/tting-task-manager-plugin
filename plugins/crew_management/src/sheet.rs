//! The lists as `.xlsx`, filtered the way they are on the screen.
use crate::book::Book;
use crate::cx::Cx;
use crate::rpc::{Fault, Out, Rpc, s, user};
use crate::rules::{day, seat_name};
use crate::{certs, files, people, stints};
use chrono::Datelike;
use rust_xlsxwriter::{ExcelDateTime, Format, Workbook, XlsxError};
use serde_json::Value;

impl From<XlsxError> for Fault {
    fn from(e: XlsxError) -> Self {
        eprintln!("sheet: {e}");
        user("error.failed")
    }
}

enum Cell {
    /// Never read as a formula, whatever it begins with.
    Text(String),
    Number(f64),
    Day(String),
}

fn text(v: &Value) -> Cell {
    Cell::Text(v.as_str().unwrap_or_default().to_string())
}

fn date(v: &Value) -> Cell {
    Cell::Day(v.as_str().unwrap_or_default().to_string())
}

fn book(title: &str, heads: &[(String, f64)], rows: &[Vec<Cell>]) -> Out<Vec<u8>> {
    let mut wb = Workbook::new();
    let sheet = wb.add_worksheet();
    // A sheet's name is at most 31 letters.
    sheet.set_name(files::clean(title).replace(['[', ']'], " ").chars().take(31).collect::<String>())?;
    let (head, days) = (Format::new().set_bold(), Format::new().set_num_format("yyyy-mm-dd"));
    for (c, (name, width)) in heads.iter().enumerate() {
        sheet.set_column_width(c as u16, *width)?;
        sheet.write_string_with_format(0, c as u16, name, &head)?;
    }
    for (r, row) in rows.iter().enumerate() {
        for (c, cell) in row.iter().enumerate() {
            let (r, c) = (r as u32 + 1, c as u16);
            match cell {
                Cell::Text(t) if t.is_empty() => {}
                Cell::Text(t) => {
                    sheet.write_string(r, c, t)?;
                }
                Cell::Number(n) => {
                    sheet.write_number(r, c, *n)?;
                }
                Cell::Day(t) => {
                    // The first day a sheet can hold is in 1900, and so is ours.
                    if let Some(d) = day(t) {
                        sheet.write_datetime_with_format(r, c, ExcelDateTime::from_ymd(d.year() as u16, d.month() as u8, d.day() as u8)?, &days)?;
                    }
                }
            }
        }
    }
    sheet.set_freeze_panes(1, 0)?;
    Ok(wb.save_to_buffer()?)
}

pub fn export(x: &Cx, args: &Value) -> Rpc {
    let filters = &args["filters"];
    let t = |key: &str| x.t(key, &[]);
    let head = |cols: &[(&str, f64)]| -> Vec<(String, f64)> { cols.iter().map(|(k, w)| (t(k), *w)).collect() };
    let country = |code: &Value| {
        let code = code.as_str().unwrap_or_default();
        let name = t(&format!("country.{code}"));
        Cell::Text(if name.starts_with("country.") { code.to_string() } else { name })
    };
    let (file, heads, rows) = match s(args, "what").as_str() {
        "board" => {
            let seat = |r: &Value| {
                Cell::Text(seat_name(r["rank"].as_str().unwrap_or_default(), r["seat"].as_i64().unwrap_or(1), r["seats"].as_i64().unwrap_or(1)))
            };
            let line = |r: &Value| {
                let (a, b) = (&r["stint"], &r["next"]);
                vec![
                    Cell::Number(r["no"].as_f64().unwrap_or(0.0)),
                    text(&r["vessel"]),
                    seat(r),
                    if a.is_null() { Cell::Text(t("board.vacant")) } else { text(&a["name"]) },
                    text(&a["agency"]),
                    date(&a["on"]),
                    date(&a["due"]),
                    date(&b["on"]),
                    text(&b["name"]),
                    text(&b["agency"]),
                ]
            };
            let rows: Vec<Vec<Cell>> = stints::board(x, filters)?["rows"].as_array().into_iter().flatten().map(line).collect();
            let cols = [
                ("col.no", 6.0),
                ("col.vessel", 18.0),
                ("col.rank", 9.0),
                ("col.name", 20.0),
                ("col.agency", 14.0),
                ("col.on", 12.0),
                ("col.due", 14.0),
                ("col.next_on", 14.0),
                ("col.next", 20.0),
                ("col.next_agency", 14.0),
            ];
            ("board_file", head(&cols), rows)
        }
        "certs" => {
            let line = |r: &Value| {
                let copies: Vec<&str> = r["copies"].as_array().into_iter().flatten().filter_map(|c| c["name"].as_str()).collect();
                vec![
                    text(&r["code"]),
                    text(&r["name"]),
                    Cell::Text(crate::rules::short(r["rank"].as_str().unwrap_or_default()).to_string()),
                    text(&r["type"]),
                    date(&r["issued"]),
                    date(&r["expires"]),
                    text(&r["vessel"]),
                    Cell::Text(if r["aboard"] == true { t("aboard.yes") } else { t("aboard.no") }),
                    text(&r["number"]),
                    Cell::Text(copies.join(", ")),
                ]
            };
            let rows = certs::rows(&Book::load(x)?, filters).0.iter().map(line).collect();
            let cols = [
                ("col.code", 12.0),
                ("col.name", 20.0),
                ("col.rank", 9.0),
                ("col.type", 24.0),
                ("col.issued", 12.0),
                ("col.expires", 12.0),
                ("col.vessel", 18.0),
                ("col.aboard", 10.0),
                ("col.number", 18.0),
                ("col.copies", 24.0),
            ];
            ("certs_file", head(&cols), rows)
        }
        "people" => {
            let line = |r: &Value| {
                vec![
                    text(&r["code"]),
                    text(&r["name"]),
                    text(&r["name_en"]),
                    Cell::Text(crate::rules::short(r["rank"].as_str().unwrap_or_default()).to_string()),
                    text(&r["agency"]),
                    country(&r["nationality"]),
                    Cell::Text(t(&format!("status.{}", r["status"].as_str().unwrap_or("idle")))),
                    text(&r["vessel"]),
                ]
            };
            let rows = people::rows(&Book::load(x)?, filters).iter().map(line).collect();
            let cols = [
                ("col.code", 12.0),
                ("col.name", 20.0),
                ("person.name_en", 22.0),
                ("col.rank", 9.0),
                ("col.agency", 14.0),
                ("col.nationality", 14.0),
                ("col.status", 12.0),
                ("col.vessel", 18.0),
            ];
            ("people_file", head(&cols), rows)
        }
        _ => return Err(user("error.failed")),
    };
    let title = t(&format!("paper.{file}"));
    files::hand(x.env, &format!("{title}_{}.xlsx", x.today.format("%Y%m%d")), &book(&title, &heads, &rows)?)
}
