//! Files the plugin writes: workbooks, CSV and PDF.
use crate::rpc::{Out, user};
use rust_xlsxwriter::{Format, Workbook, XlsxError};

pub enum Cell {
    Text(String),
    /// A number shown with this many decimals: the integer of the smallest unit and the decimals.
    Money(i64, u32),
    Int(i64),
}

pub struct Book {
    pub sheet: String,
    pub heads: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
}

/// Decimals in text, exact.
fn decimals(n: i64, digits: u32) -> String {
    let digits = digits.min(18) as usize;
    let all = format!("{:0width$}", n.unsigned_abs(), width = digits + 1);
    let (whole, part) = all.split_at(all.len() - digits);
    format!("{}{whole}{}{part}", if n < 0 { "-" } else { "" }, if digits > 0 { "." } else { "" })
}

pub fn xlsx(book: &Book) -> Out<Vec<u8>> {
    workbook(book).map_err(|e| {
        eprintln!("workbook: {e}");
        user("error.failed")
    })
}

fn workbook(book: &Book) -> Result<Vec<u8>, XlsxError> {
    const LONGEST: usize = 32_767;
    let clip = |t: &str| t.chars().take(LONGEST).collect::<String>();
    let head = Format::new().set_bold();
    let mut out = Workbook::new();
    let sheet = out.add_worksheet();
    sheet.set_name(sheet_name(&book.sheet))?;
    let mut widths: Vec<usize> = vec![];
    let mut widen = |col: usize, w: usize| {
        if widths.len() <= col {
            widths.resize(col + 1, 0);
        }
        widths[col] = widths[col].max(w);
    };
    for (c, text) in book.heads.iter().enumerate() {
        sheet.write_string_with_format(0, c as u16, clip(text), &head)?;
        widen(c, wide(text));
    }
    for (r, row) in book.rows.iter().enumerate() {
        let r = r as u32 + 1;
        for (c, cell) in row.iter().enumerate() {
            let col = c as u16;
            match cell {
                Cell::Text(t) => {
                    sheet.write_string(r, col, clip(t))?;
                    widen(c, wide(t));
                }
                Cell::Int(n) => {
                    sheet.write_number(r, col, *n as f64)?;
                    widen(c, n.to_string().len());
                }
                Cell::Money(n, digits) => {
                    let text = decimals(*n, *digits);
                    let look = if *digits == 0 { "#,##0".to_string() } else { format!("#,##0.{}", "0".repeat(*digits as usize)) };
                    sheet.write_number_with_format(r, col, text.parse().unwrap_or(0.0), &Format::new().set_num_format(look))?;
                    widen(c, text.len() + text.len() / 3);
                }
            }
        }
    }
    for (c, w) in widths.iter().enumerate() {
        sheet.set_column_width(c as u16, (*w + 2).clamp(8, 50) as f64)?;
    }
    sheet.set_freeze_panes(1, 0)?;
    out.save_to_buffer()
}

fn sheet_name(name: &str) -> String {
    let clean: String = name.chars().filter(|c| !"[]:*?/\\".contains(*c) && !c.is_control()).take(31).collect();
    let clean = clean.trim_matches(['\'', ' ']);
    if clean.is_empty() || clean.eq_ignore_ascii_case("history") { "Sheet1".into() } else { clean.into() }
}

/// Letters of Korean, Japanese and Chinese take two places.
fn wide(text: &str) -> usize {
    text.lines().map(|l| l.chars().map(|c| if c as u32 >= 0x1100 { 2 } else { 1 }).sum()).max().unwrap_or(0)
}

/// With a BOM. A text that begins with `=`, `+`, `-` or `@` gets an apostrophe in front.
pub fn csv(book: &Book) -> Vec<u8> {
    let quote = |t: &str| if t.contains([',', '"', '\n', '\r']) { format!("\"{}\"", t.replace('"', "\"\"")) } else { t.to_string() };
    let text = |t: &str| quote(&if t.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{t}") } else { t.to_string() });
    let mut out = String::from("\u{FEFF}");
    let mut line = |cells: Vec<String>| {
        out.push_str(&cells.join(","));
        out.push_str("\r\n");
    };
    line(book.heads.iter().map(|h| text(h)).collect());
    for row in &book.rows {
        line(
            row.iter()
                .map(|cell| match cell {
                    Cell::Text(t) => text(t),
                    Cell::Money(n, digits) => decimals(*n, *digits),
                    Cell::Int(n) => n.to_string(),
                })
                .collect(),
        );
    }
    out.into_bytes()
}

/// Width, height and number of colors that a JPEG says it has.
fn jpeg(bytes: &[u8]) -> Option<(u32, u32, u8)> {
    if !bytes.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut at = 2;
    loop {
        let head = bytes.get(at..at + 4)?;
        if head[0] != 0xFF {
            return None;
        }
        let long = usize::from(u16::from_be_bytes([head[2], head[3]]));
        match head[1] {
            0xFF => at += 1,
            0xC0..=0xCF if ![0xC4, 0xC8, 0xCC].contains(&head[1]) => {
                let b = bytes.get(at + 5..at + 10)?;
                let pair = |i: usize| u32::from(u16::from_be_bytes([b[i], b[i + 1]]));
                return (pair(0) > 0 && pair(2) > 0).then(|| (pair(2), pair(0), b[4]));
            }
            _ => at += 2 + long,
        }
    }
}

/// One A4 page for each JPEG of `width` x `height` pixels.
pub fn pdf(pages: &[Vec<u8>], width: u32, height: u32) -> Vec<u8> {
    const A4: (f64, f64) = (595.28, 841.89);
    let count = pages.len().max(1);
    let mut out: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut starts = vec![];
    let mut object = |head: String, stream: Option<&[u8]>| {
        starts.push(out.len());
        out.extend(format!("{} 0 obj\n{head}\n", starts.len()).bytes());
        if let Some(s) = stream {
            out.extend(b"stream\n");
            out.extend(s);
            out.extend(b"\nendstream\n");
        }
        out.extend(b"endobj\n");
    };
    object("<< /Type /Catalog /Pages 2 0 R >>".into(), None);
    let kids: Vec<String> = (0..count).map(|i| format!("{} 0 R", 3 + i * 3)).collect();
    object(format!("<< /Type /Pages /Count {count} /Kids [{}] >>", kids.join(" ")), None);
    for i in 0..count {
        let bytes = pages.get(i).map(Vec::as_slice).unwrap_or_default();
        let (content, picture) = (4 + i * 3, 5 + i * 3);
        object(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /XObject << /P {picture} 0 R >> >> /Contents {content} 0 R >>", A4.0, A4.1), None);
        let said = bytes.starts_with(&[0xFF, 0xD8]) && width > 0 && height > 0;
        let Some((w, h, colors)) = jpeg(bytes).or(said.then_some((width, height, 3))) else {
            object("<< /Length 0 >>".into(), Some(b""));
            object("null".into(), None);
            continue;
        };
        let scale = (A4.0 / f64::from(w)).min(A4.1 / f64::from(h));
        let (dw, dh) = (f64::from(w) * scale, f64::from(h) * scale);
        let draw = format!("q {dw:.2} 0 0 {dh:.2} {:.2} {:.2} cm /P Do Q", (A4.0 - dw) / 2.0, A4.1 - dh);
        object(format!("<< /Length {} >>", draw.len()), Some(draw.as_bytes()));
        let space = match colors {
            1 => "/DeviceGray",
            4 => "/DeviceCMYK",
            _ => "/DeviceRGB",
        };
        object(format!("<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace {space} /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>", bytes.len()), Some(bytes));
    }
    let table = out.len();
    let size = starts.len() + 1;
    out.extend(format!("xref\n0 {size}\n0000000000 65535 f \n").bytes());
    for s in starts {
        out.extend(format!("{s:010} 00000 n \n").bytes());
    }
    out.extend(format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n").bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    use base64::prelude::BASE64_STANDARD;
    use calamine::{Data, Reader, Xlsx};

    /// 2 x 3 pixels, in color and in gray.
    const RED: &str = "/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDABsSFBcUERsXFhceHBsgKEIrKCUlKFE6PTBCYFVlZF9VXVtqeJmBanGQc1tdhbWGkJ6jq62rZ4C8ybqmx5moq6T/2wBDARweHigjKE4rK06kbl1upKSkpKSkpKSkpKSkpKSkpKSkpKSkpKSkpKSkpKSkpKSkpKSkpKSkpKSkpKSkpKSkpKT/wAARCAADAAIDASIAAhEBAxEB/8QAHwAAAQUBAQEBAQEAAAAAAAAAAAECAwQFBgcICQoL/8QAtRAAAgEDAwIEAwUFBAQAAAF9AQIDAAQRBRIhMUEGE1FhByJxFDKBkaEII0KxwRVS0fAkM2JyggkKFhcYGRolJicoKSo0NTY3ODk6Q0RFRkdISUpTVFVWV1hZWmNkZWZnaGlqc3R1dnd4eXqDhIWGh4iJipKTlJWWl5iZmqKjpKWmp6ipqrKztLW2t7i5usLDxMXGx8jJytLT1NXW19jZ2uHi4+Tl5ufo6erx8vP09fb3+Pn6/8QAHwEAAwEBAQEBAQEBAQAAAAAAAAECAwQFBgcICQoL/8QAtREAAgECBAQDBAcFBAQAAQJ3AAECAxEEBSExBhJBUQdhcRMiMoEIFEKRobHBCSMzUvAVYnLRChYkNOEl8RcYGRomJygpKjU2Nzg5OkNERUZHSElKU1RVVldYWVpjZGVmZ2hpanN0dXZ3eHl6goOEhYaHiImKkpOUlZaXmJmaoqOkpaanqKmqsrO0tba3uLm6wsPExcbHyMnK0tPU1dbX2Nna4uPk5ebn6Onq8vP09fb3+Pn6/9oADAMBAAIRAxEAPwCjRRRXOewf/9k=";
    const GRAY: &str = "/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDABsSFBcUERsXFhceHBsgKEIrKCUlKFE6PTBCYFVlZF9VXVtqeJmBanGQc1tdhbWGkJ6jq62rZ4C8ybqmx5moq6T/wAALCAADAAIBAREA/8QAHwAAAQUBAQEBAQEAAAAAAAAAAAECAwQFBgcICQoL/8QAtRAAAgEDAwIEAwUFBAQAAAF9AQIDAAQRBRIhMUEGE1FhByJxFDKBkaEII0KxwRVS0fAkM2JyggkKFhcYGRolJicoKSo0NTY3ODk6Q0RFRkdISUpTVFVWV1hZWmNkZWZnaGlqc3R1dnd4eXqDhIWGh4iJipKTlJWWl5iZmqKjpKWmp6ipqrKztLW2t7i5usLDxMXGx8jJytLT1NXW19jZ2uHi4+Tl5ufo6erx8vP09fb3+Pn6/9oACAEBAAA/AKlf/9k=";

    fn picture(b64: &str) -> Vec<u8> {
        BASE64_STANDARD.decode(b64).unwrap()
    }

    fn book() -> Book {
        let text = |t: &str| Cell::Text(t.into());
        Book {
            sheet: "분개 [12/24]".into(),
            heads: ["상호", "금액", "수"].map(String::from).to_vec(),
            rows: vec![vec![text("한빛, \"분식\""), Cell::Money(1_234_550, 2), Cell::Int(3)], vec![text("=1+1"), Cell::Money(-23_000, 0), Cell::Int(-1)], vec![text("두 줄\n글"), Cell::Money(5, 2)]],
        }
    }

    #[test]
    fn decimals_are_exact() {
        for (n, d, t) in [(5, 2, "0.05"), (-5, 2, "-0.05"), (0, 0, "0"), (1234, 3, "1.234"), (999_999_999_999, 2, "9999999999.99"), (i64::MIN, 0, "-9223372036854775808")] {
            assert_eq!(decimals(n, d), t);
        }
    }

    #[test]
    fn a_workbook_reads_back() {
        let mut x: Xlsx<_> = calamine::open_workbook_from_rs(std::io::Cursor::new(xlsx(&book()).unwrap())).unwrap();
        assert_eq!(x.sheet_names(), ["분개 1224"]);
        let r = x.worksheet_range("분개 1224").unwrap();
        assert_eq!(r.get_value((0, 0)), Some(&Data::String("상호".into())));
        assert_eq!(r.get_value((1, 1)), Some(&Data::Float(12345.5)));
        assert_eq!(r.get_value((2, 0)), Some(&Data::String("=1+1".into())));
        assert_eq!(r.get_value((2, 1)), Some(&Data::Float(-23000.0)));
        let odd = Book { sheet: "[]".repeat(40), heads: vec![], rows: vec![vec![Cell::Text("a\u{0}\u{1F}".into()), Cell::Text("가".repeat(40_000))], vec![]] };
        assert!(!xlsx(&odd).unwrap().is_empty());
    }

    #[test]
    fn csv_is_safe_to_open() {
        let text = String::from_utf8(csv(&book())).unwrap();
        assert_eq!(text, "\u{FEFF}상호,금액,수\r\n\"한빛, \"\"분식\"\"\",12345.50,3\r\n'=1+1,-23000,-1\r\n\"두 줄\n글\",0.05\r\n");
        for bad in ["+1", "-1", "@a", "=a"] {
            let b = Book { sheet: String::new(), heads: vec![bad.into()], rows: vec![] };
            assert_eq!(csv(&b), format!("\u{FEFF}'{bad}\r\n").into_bytes());
        }
    }

    #[test]
    fn a_page_for_each_picture() {
        let out = pdf(&[picture(RED), picture(GRAY), b"not a picture".to_vec()], 2, 3);
        let text = String::from_utf8_lossy(&out);
        assert!(text.starts_with("%PDF-1.4") && text.ends_with("%%EOF\n"));
        assert!(text.contains("/Count 3") && text.contains("/DeviceRGB") && text.contains("/DeviceGray") && text.contains("/Width 2 /Height 3"));
        let table: usize = text.rsplit("startxref\n").next().unwrap().lines().next().unwrap().parse().unwrap();
        assert!(out[table..].starts_with(b"xref\n0 12\n"));
        let first = String::from_utf8_lossy(&out[table..]).lines().nth(3).unwrap()[..10].parse::<usize>().unwrap();
        assert!(out[first..].starts_with(b"1 0 obj"));
        for odd in [vec![], vec![vec![]], vec![vec![0xFF, 0xD8]], vec![vec![0xFF, 0xD8, 0xFF, 0xC0, 0, 0, 0]], vec![[0xFF, 0xD8, 0xFF, 0xE0].repeat(9)]] {
            assert!(pdf(&odd, 0, 0).ends_with(b"%%EOF\n"));
            assert!(pdf(&odd, 1654, 2339).ends_with(b"%%EOF\n"));
        }
    }

    /// `FILES_FROM` holds JPEGs; the files made of them are looked at by hand.
    #[test]
    #[ignore = "writes files to look at"]
    fn to_look_at() {
        let dir = std::path::PathBuf::from(std::env::var("FILES_FROM").unwrap());
        let mut names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "jpg")).collect();
        names.sort();
        let pages: Vec<_> = names.iter().map(|p| std::fs::read(p).unwrap()).collect();
        std::fs::write(dir.join("out.pdf"), pdf(&pages, 1654, 2339)).unwrap();
        std::fs::write(dir.join("out.xlsx"), xlsx(&book()).unwrap()).unwrap();
        std::fs::write(dir.join("out.csv"), csv(&book())).unwrap();
    }
}
