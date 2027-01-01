//! Tables somebody gives: a workbook, a CSV of any of the usual encodings, or cells that were copied.
use calamine::{Data, Reader, Xlsx};
use encoding_rs::{EUC_KR, Encoding, GB18030, SHIFT_JIS, UTF_8, UTF_16BE, UTF_16LE, WINDOWS_1252};
use plugin_kit::rpc::{Out, user};
use std::io::Cursor;

/// Rows of one table, the headings not counted.
pub const ROWS: usize = 5000;
const COLUMNS: usize = 100;
const CELL: usize = 500;

pub struct Sheet {
    pub name: String,
    pub rows: Vec<Vec<String>>,
}

fn has_utf16(bytes: &[u8], word: &str) -> bool {
    let word: Vec<u8> = word.encode_utf16().flat_map(u16::to_le_bytes).collect();
    bytes.windows(word.len()).any(|w| w == word)
}

pub fn read(bytes: Vec<u8>, lang: &str) -> Out<Vec<Sheet>> {
    if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        // A workbook with a password is kept in the same container as the old ones.
        return Err(user(if has_utf16(&bytes, "EncryptedPackage") {
            "error.locked_file"
        } else {
            "error.old_xls"
        }));
    }
    let sheets = if bytes.starts_with(b"PK") {
        crate::pictures::guard(move || workbook(bytes)).ok_or_else(|| user("error.no_table"))?
    } else {
        let text = decode(&bytes, lang);
        // Card companies give web pages under the name of an old workbook.
        if text.trim_start().starts_with('<') {
            return Err(user("error.old_xls"));
        }
        vec![Sheet {
            name: String::new(),
            rows: cells(&text),
        }]
    };
    checked(sheets)
}

pub fn paste(text: &str) -> Out<Vec<Sheet>> {
    checked(vec![Sheet {
        name: String::new(),
        rows: cells(text),
    }])
}

fn checked(mut sheets: Vec<Sheet>) -> Out<Vec<Sheet>> {
    for sheet in &mut sheets {
        sheet.rows.retain(|r| r.iter().any(|c| !c.is_empty()));
        for row in &mut sheet.rows {
            row.truncate(COLUMNS);
        }
    }
    sheets.retain(|s| s.rows.len() > 1);
    if sheets.is_empty() {
        return Err(user("error.no_table"));
    }
    if sheets.iter().all(|s| s.rows.len() > ROWS + 20) {
        return Err(user("bad.table_big"));
    }
    Ok(sheets)
}

fn cell(d: &Data) -> String {
    let text = match d {
        Data::Empty | Data::Error(_) => String::new(),
        Data::Bool(b) => b.to_string(),
        Data::Int(n) => n.to_string(),
        Data::Float(n) => n.to_string(),
        Data::DateTime(at) if at.is_datetime() => match at.as_datetime() {
            // Below 1 it is a time without a day.
            Some(t) if at.as_f64() < 1.0 => t.format("%H:%M:%S").to_string(),
            Some(t) if at.as_f64().fract() == 0.0 => t.format("%Y-%m-%d").to_string(),
            Some(t) => t.format("%Y-%m-%d %H:%M:%S").to_string(),
            None => String::new(),
        },
        other => other.to_string(),
    };
    tidy(&text)
}

fn tidy(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control() && *c != '\u{feff}')
        .take(CELL)
        .collect()
}

fn workbook(bytes: Vec<u8>) -> Option<Vec<Sheet>> {
    let mut book: Xlsx<_> = Xlsx::new(Cursor::new(bytes)).ok()?;
    let names = book.sheet_names().to_vec();
    Some(
        names
            .into_iter()
            .filter_map(|name| {
                Some(Sheet {
                    rows: book
                        .worksheet_range(&name)
                        .ok()?
                        .rows()
                        .map(|r| r.iter().map(cell).collect())
                        .collect(),
                    name,
                })
            })
            .collect(),
    )
}

fn decode(bytes: &[u8], lang: &str) -> String {
    let by = |e: &'static Encoding| e.decode(bytes).0.into_owned();
    if let Some((e, _)) = Encoding::for_bom(bytes) {
        return by(e);
    }
    // Text of two bytes without a mark: every other byte of its spaces and digits is empty.
    let empty = |at: usize| {
        bytes
            .iter()
            .skip(at)
            .step_by(2)
            .take(200)
            .filter(|b| **b == 0)
            .count()
    };
    if empty(1) > 20 || empty(0) > 20 {
        return by(if empty(1) > empty(0) {
            UTF_16LE
        } else {
            UTF_16BE
        });
    }
    if !UTF_8.decode_without_bom_handling(bytes).1 {
        return by(UTF_8);
    }
    let own = match lang {
        "ja" => SHIFT_JIS,
        "zh-Hans" => GB18030,
        "ko" => EUC_KR,
        _ => WINDOWS_1252,
    };
    [own, EUC_KR, SHIFT_JIS]
        .into_iter()
        .find(|e| !e.decode_without_bom_handling(bytes).1)
        .map_or_else(|| by(own), by)
}

/// The sign between cells: what the first lines have the most of, a tab before all others.
fn sign(text: &str) -> char {
    let head: Vec<&str> = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .take(10)
        .collect();
    let n = |c: char| head.iter().map(|l| l.matches(c).count()).sum::<usize>();
    if n('\t') > 0 {
        return '\t';
    }
    // Where a comma stands before the cents, cells are apart by a semicolon.
    [';', ',', '|']
        .into_iter()
        .max_by_key(|c| (n(*c), *c == ';'))
        .unwrap_or(',')
}

fn cells(text: &str) -> Vec<Vec<String>> {
    let sign = sign(text);
    let (mut rows, mut row, mut now, mut quoted) = (vec![], vec![], String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                now.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if now.trim().is_empty() => {
                quoted = true;
                now.clear();
            }
            c if c == sign && !quoted => row.push(tidy(&std::mem::take(&mut now))),
            '\r' if !quoted => {}
            '\n' if !quoted => {
                row.push(tidy(&std::mem::take(&mut now)));
                rows.push(std::mem::take(&mut row));
            }
            c => now.push(c),
        }
        if rows.len() > ROWS + 100 {
            break;
        }
    }
    if !now.is_empty() || !row.is_empty() {
        row.push(tidy(&now));
        rows.push(row);
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_quotes_and_signs() {
        assert_eq!(
            cells("a,b\n\"1,234\",\"x \"\"y\"\"\nz\"\n"),
            [["a", "b"], ["1,234", "x \"y\" z"]]
        );
        assert_eq!(cells("a\tb, c\r\n1\t2"), [["a", "b, c"], ["1", "2"]]);
        assert_eq!(
            cells("Fecha;Importe\n30/12/2026;12,50"),
            [["Fecha", "Importe"], ["30/12/2026", "12,50"]]
        );
    }

    #[test]
    fn reads_other_encodings() {
        let text = "승인일자,가맹점명\n2026-12-30,푸른렌터카\n";
        for e in [UTF_8, EUC_KR] {
            assert_eq!(
                read(e.encode(text).0.into_owned(), "ko").unwrap()[0].rows[1][1],
                "푸른렌터카"
            );
        }
        let two: Vec<u8> = "a\tb\n1234567890\t1234567890\n1234567890\t2\n"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(read(two, "ko").unwrap()[0].rows[1][0], "1234567890");
    }

    #[test]
    fn says_what_it_cannot_read() {
        let why = |bytes: Vec<u8>| read(bytes, "ko").err().unwrap().1;
        let old = [0xD0, 0xCF, 0x11, 0xE0, 0, 0];
        assert_eq!(why(old.to_vec()), "error.old_xls");
        assert_eq!(
            why(old
                .into_iter()
                .chain("EncryptedPackage".encode_utf16().flat_map(u16::to_le_bytes))
                .collect()),
            "error.locked_file"
        );
        assert_eq!(why(b"<html><table>".to_vec()), "error.old_xls");
        assert_eq!(why(b"PK\x03\x04 no workbook".to_vec()), "error.no_table");
        assert_eq!(why(vec![]), "error.no_table");
        assert_eq!(why("a,b\n".repeat(ROWS + 30).into_bytes()), "bad.table_big");
    }
}
