//! Reads the writing out of a file. Pictures and scans have none.
use crate::parse::nfc;
use crate::rpc::{Fault, Out, user};
use crate::text::Texts;
use calamine::{Data, Reader as _, SheetVisible, Xlsx};
use encoding_rs::{EUC_KR, UTF_16BE, UTF_16LE};
use quick_xml::events::{BytesStart, Event};
use std::collections::{BTreeMap, HashMap};
use std::io::{Cursor, Read};
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;
use zip::ZipArchive;

/// A small file can unpack into gigabytes.
const UNPACKED_MAX: u64 = if cfg!(test) { 8 } else { 200 } * 1024 * 1024;
const PDF_WAIT: Duration = Duration::from_secs(40);
const ROWS_MAX: usize = 50_000;
const COLS_MAX: u32 = 512;

type Zip<'a> = ZipArchive<Cursor<&'a [u8]>>;

fn no_text() -> Fault {
    user("error.no_text")
}

fn bad(e: impl std::fmt::Display) -> Fault {
    eprintln!("file: {e}");
    user("error.bad_file")
}

fn load(path: &Path) -> Out<Vec<u8>> {
    std::fs::read(path).map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { user("error.file_missing") } else { bad(e) })
}

fn ext(name: &str) -> String {
    Path::new(name).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub fn text(path: &Path, name: &str) -> Out<String> {
    let kind = ext(name);
    let table = |rows: &Table| {
        let flat = |c: &String| c.split_whitespace().collect::<Vec<_>>().join(" ");
        rows.iter().map(|r| r.iter().map(flat).collect::<Vec<_>>().join("\t").trim_end().to_string()).collect::<Vec<_>>().join("\n")
    };
    let read = match kind.as_str() {
        "txt" => decode(&load(path)?)?,
        // Amounts side by side would read as one number with commas in it.
        "csv" => table(&rows_of(&nfc(&decode(&load(path)?)?))),
        "xlsx" => sheets(&load(path)?)?.iter().map(table).collect::<Vec<_>>().join("\n\n"),
        "docx" => docx(&load(path)?)?,
        "hwpx" => hwpx(&load(path)?)?,
        "pdf" => pdf(load(path)?)?,
        _ => return Err(no_text()),
    };
    let read = nfc(&read).replace("\r\n", "\n").replace(['\r', '\u{c}'], "\n").replace('\0', "");
    let read = read.trim_matches(|c: char| c.is_whitespace() || c == '\u{FEFF}');
    if read.is_empty() { Err(no_text()) } else { Ok(read.to_string()) }
}

pub fn rows(path: &Path, name: &str) -> Out<Vec<Vec<String>>> {
    match ext(name).as_str() {
        "csv" => Ok(rows_of(&nfc(&decode(&load(path)?)?))),
        "xlsx" => Ok(pick(sheets(&load(path)?)?)),
        _ => Err(no_text()),
    }
}

/// UTF-8, UTF-16 or the older Korean encoding.
fn decode(bytes: &[u8]) -> Out<String> {
    if let Some(rest) = bytes.strip_prefix(b"\xEF\xBB\xBF") {
        return Ok(String::from_utf8_lossy(rest).into_owned());
    }
    // Without a mark, UTF-16 still shows by its zero bytes: line ends, digits and commas have one.
    let head = &bytes[..bytes.len().min(4000)];
    let zeros = |odd: usize| head.iter().skip(odd).step_by(2).filter(|b| **b == 0).count();
    let some = head.len() / 40 + 1;
    let wide = if bytes.starts_with(b"\xFF\xFE") || (zeros(1) >= some && zeros(1) > zeros(0) * 2) {
        Some(UTF_16LE)
    } else if bytes.starts_with(b"\xFE\xFF") || (zeros(0) >= some && zeros(0) > zeros(1) * 2) {
        Some(UTF_16BE)
    } else {
        None
    };
    if let Some(e) = wide {
        return Ok(e.decode(bytes).0.into_owned());
    }
    if bytes.contains(&0) {
        return Err(bad("not a text"));
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return Ok(s.to_string());
    }
    let s = EUC_KR.decode_without_bom_handling(bytes).0;
    let broken = s.chars().filter(|c| *c == '\u{FFFD}').count();
    if broken * 50 > s.chars().count() { Err(bad("unknown encoding")) } else { Ok(s.into_owned()) }
}

/// Counts what comes out rather than trusting the sizes the file states.
fn open(bytes: &[u8]) -> Out<Zip<'_>> {
    let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(bad)?;
    let mut left = UNPACKED_MAX;
    for i in 0..zip.len() {
        let mut part = zip.by_index(i).map_err(bad)?;
        left -= std::io::copy(&mut (&mut part).take(left), &mut std::io::sink()).map_err(bad)?;
        if left == 0 {
            return Err(bad("unpacks too large"));
        }
    }
    Ok(zip)
}

fn part(zip: &mut Zip, name: &str) -> Out<String> {
    let mut bytes = Vec::new();
    zip.by_name(name).map_err(bad)?.read_to_end(&mut bytes).map_err(bad)?;
    decode(&bytes)
}

/// The text between tags with `&amp;` and the like put back.
fn said(event: &Event) -> Option<String> {
    match event {
        Event::Text(t) => Some(t.xml10_content().into_owned()),
        Event::CData(t) => Some(t.xml10_content().into_owned()),
        Event::GeneralRef(r) => Some(match r.resolve_char_ref() {
            Ok(Some(c)) => c.to_string(),
            _ => match &*r.xml10_content() {
                "lt" => "<",
                "gt" => ">",
                "amp" => "&",
                "quot" => "\"",
                "apos" => "'",
                _ => "",
            }
            .to_string(),
        }),
        _ => None,
    }
}

fn attr(tag: &BytesStart, name: &str) -> Option<usize> {
    tag.attributes().flatten().find(|a| a.key.local_name().as_ref() == name)?.value.parse().ok()
}

/// Text of a word processor file: paragraphs are lines, table rows are lines with tabs between cells.
#[derive(Default)]
struct Flow {
    /// The page, then the cell being read, then a cell of a table inside it.
    pages: Vec<String>,
    rows: Vec<Vec<String>>,
    /// Column and width of the cells being read.
    cells: Vec<(Option<usize>, usize)>,
}

impl Flow {
    fn put(&mut self, s: &str) {
        if let Some(page) = self.pages.last_mut() {
            page.push_str(s);
        }
    }

    fn line(&mut self) {
        if self.pages.last().is_some_and(|p| !p.is_empty() && !p.ends_with('\n')) {
            self.put("\n");
        }
    }

    fn cell_end(&mut self) {
        let text = if self.pages.len() > 1 { self.pages.pop().unwrap_or_default() } else { String::new() };
        let (col, span) = self.cells.pop().unwrap_or((None, 1));
        if let Some(row) = self.rows.last_mut() {
            // A cell merged downwards is missing from the rows below it, so the column decides the place.
            while col.is_some_and(|c| c < 1000 && row.len() < c) {
                row.push(String::new());
            }
            row.push(text.split_whitespace().collect::<Vec<_>>().join(" "));
            row.extend((1..span.min(100)).map(|_| String::new()));
        }
    }

    fn row_end(&mut self) {
        let row = self.rows.pop().unwrap_or_default().join("\t");
        self.put(row.trim_end());
        self.put("\n");
    }
}

fn flow(xml: &str, out: &mut Flow) -> Out<()> {
    let mut reader = quick_xml::Reader::from_str(xml);
    // `t` holds the words, `r` is a run: a tab outside a run only describes tab stops.
    let (mut words, mut run, mut skip) = (0usize, 0usize, 0usize);
    loop {
        let event = reader.read_event().map_err(bad)?;
        let (tag, opens, closes) = match &event {
            Event::Start(t) => (t.local_name(), true, false),
            Event::Empty(t) => (t.local_name(), true, true),
            Event::End(t) => (t.local_name(), false, true),
            Event::Eof => return Ok(()),
            _ => {
                if words > 0 && skip == 0 && let Some(s) = said(&event) {
                    out.put(&s.replace('\n', " "));
                }
                continue;
            }
        };
        let tag = tag.into_inner();
        if opens && closes {
            if skip == 0 && run > 0 {
                match tag {
                    "tab" => out.put("\t"),
                    "br" | "cr" | "lineBreak" => out.put("\n"),
                    "nbSpace" | "fwSpace" => out.put(" "),
                    "noBreakHyphen" => out.put("-"),
                    _ => {}
                }
            }
            if let (Event::Empty(t), Some(cell)) = (&event, out.cells.last_mut()) {
                match tag {
                    "cellAddr" => cell.0 = attr(t, "colAddr"),
                    "cellSpan" => cell.1 = attr(t, "colSpan").unwrap_or(1),
                    "gridSpan" => cell.1 = attr(t, "val").unwrap_or(1),
                    _ => {}
                }
            }
            continue;
        }
        let step = |n: &mut usize| *n = if opens { *n + 1 } else { n.saturating_sub(1) };
        match tag {
            // The same drawing again for older programs.
            "Fallback" => step(&mut skip),
            _ if skip > 0 => {}
            "t" => step(&mut words),
            "r" | "run" => step(&mut run),
            "tab" if opens && run > 0 => out.put("\t"),
            "lineBreak" if opens => out.put("\n"),
            "p" if closes => out.line(),
            "tbl" => out.line(),
            "tr" if opens => out.rows.push(Vec::new()),
            "tr" => out.row_end(),
            "tc" if opens => {
                out.pages.push(String::new());
                out.cells.push((None, 1));
            }
            "tc" => out.cell_end(),
            _ => {}
        }
    }
}

fn docx(bytes: &[u8]) -> Out<String> {
    let xml = part(&mut open(bytes)?, "word/document.xml")?;
    let mut out = Flow { pages: vec![String::new()], ..Flow::default() };
    flow(&xml, &mut out)?;
    Ok(out.pages.swap_remove(0))
}

fn hwpx(bytes: &[u8]) -> Out<String> {
    let mut zip = open(bytes)?;
    let number = |n: &str| n.strip_prefix("Contents/section")?.strip_suffix(".xml")?.parse::<u32>().ok();
    let mut sections: Vec<(u32, String)> = zip.file_names().flatten().filter_map(|n| Some((number(&n)?, n.to_string()))).collect();
    sections.sort();
    if sections.is_empty() {
        return Err(bad("no sections"));
    }
    let mut out = Flow { pages: vec![String::new()], ..Flow::default() };
    for (_, name) in sections {
        flow(&part(&mut zip, &name)?, &mut out)?;
    }
    Ok(out.pages.swap_remove(0))
}

/// The reader panics on some files and can loop on broken ones, so it works on a thread of its own.
fn pdf(bytes: Vec<u8>) -> Out<String> {
    if !bytes[..bytes.len().min(1024)].windows(5).any(|w| w == b"%PDF-") {
        return Err(bad("not a pdf"));
    }
    let (tx, rx) = mpsc::channel();
    let work = move || {
        let read = std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem(&bytes));
        let _ = tx.send(read.map_err(|_| "pdf: panicked".to_string()).and_then(|r| r.map_err(|e| e.to_string())));
    };
    std::thread::Builder::new().stack_size(64 * 1024 * 1024).spawn(work).map_err(bad)?;
    rx.recv_timeout(PDF_WAIT).map_err(bad)?.map_err(bad)
}

type Table = Vec<Vec<String>>;

/// Every sheet people can see, without its empty rows.
fn sheets(bytes: &[u8]) -> Out<Vec<Table>> {
    let mut zip = open(bytes)?;
    let mut book: Xlsx<_> = calamine::open_workbook_from_rs(Cursor::new(bytes)).map_err(|e: calamine::XlsxError| bad(e))?;
    let mut names: Vec<String> = book.sheets_metadata().iter().filter(|s| s.visible == SheetVisible::Visible).map(|s| s.name.clone()).collect();
    if names.is_empty() {
        names = book.sheet_names();
    }
    let mut long = None;
    let mut out = Vec::new();
    for name in names {
        // A chart sheet has no cells.
        let Ok(mut cells) = book.worksheet_cells_reader(&name) else { continue };
        let mut table: BTreeMap<u32, BTreeMap<u32, String>> = BTreeMap::new();
        while let Some(cell) = cells.next_cell().map_err(bad)? {
            let (row, col) = cell.get_position();
            let value = Data::from(cell.get_value().clone());
            let text = match value {
                Data::Float(n) if n.abs() >= 1e15 => {
                    let long = long.get_or_insert_with(|| long_numbers(&mut zip));
                    long.get(&(row, col, n.to_bits())).cloned().unwrap_or_else(|| format!("{n:e}"))
                }
                value => shown(&value),
            };
            if !text.is_empty() && col < COLS_MAX {
                table.entry(row).or_default().insert(col, text);
                if table.len() > ROWS_MAX {
                    break;
                }
            }
        }
        drop(cells);
        // A formula nobody has worked out yet has no value: its text shows that something is there.
        if let Ok(mut cells) = book.worksheet_cells_reader(&name) {
            while let Ok(Some(cell)) = cells.next_formula() {
                let (row, col) = cell.get_position();
                if !cell.get_value().is_empty() && col < COLS_MAX && table.len() < ROWS_MAX {
                    table.entry(row).or_default().entry(col).or_insert_with(|| format!("={}", cell.get_value()));
                }
            }
        }
        let first = table.values().filter_map(|r| r.keys().next()).min().copied().unwrap_or(0);
        let last = table.values().filter_map(|r| r.keys().last()).max().copied().unwrap_or(0);
        let line = |r: BTreeMap<u32, String>| (first..=last).map(|c| r.get(&c).cloned().unwrap_or_default()).collect();
        out.push(table.into_values().map(line).collect::<Table>());
    }
    out.retain(|t| !t.is_empty());
    Ok(out)
}

fn shown(value: &Data) -> String {
    match value {
        Data::Int(n) => n.to_string(),
        // 0.1 + 0.2 in a formula leaves a crumb behind.
        Data::Float(n) if (n - n.round()).abs() < 1e-6 => format!("{:.0}", n.round()).replace("-0", "0"),
        Data::Float(n) => n.to_string(),
        Data::String(s) => nfc(s.trim()),
        Data::Bool(b) => b.to_string().to_uppercase(),
        Data::DateTime(d) if d.is_datetime() => {
            let (y, m, day, hour, minute, ..) = d.to_ymd_hms_milli();
            if d.as_f64() < 1.0 { format!("{hour:02}:{minute:02}") } else { format!("{y:04}-{m:02}-{day:02}") }
        }
        Data::DateTime(d) => d.as_f64().to_string(),
        Data::DateTimeIso(s) => s.split('T').next().unwrap_or_default().to_string(),
        Data::DurationIso(s) => s.clone(),
        Data::Error(_) | Data::Empty => String::new(),
    }
}

/// Numbers too long for a float, as the file writes them: an approval number has 24 digits.
fn long_numbers(zip: &mut Zip) -> HashMap<(u32, u32, u64), String> {
    let names: Vec<String> = zip.file_names().flatten().filter(|n| n.starts_with("xl/worksheets/") && n.ends_with(".xml")).map(String::from).collect();
    let mut out = HashMap::new();
    for name in names {
        let Ok(xml) = part(zip, &name) else { continue };
        let mut reader = quick_xml::Reader::from_str(&xml);
        let (mut at, mut inside) = (None, false);
        loop {
            match reader.read_event() {
                Ok(Event::Start(t)) if t.local_name().as_ref() == "c" => {
                    at = t.attributes().flatten().find(|a| a.key.as_ref() == "r").and_then(|a| place(&a.value));
                }
                Ok(Event::Start(t)) => inside = t.local_name().as_ref() == "v",
                Ok(Event::Text(t)) if inside => {
                    let s = t.xml10_content().trim().to_string();
                    if let (Some((row, col)), true, Ok(n)) = (at, s.bytes().all(|b| b.is_ascii_digit()), s.parse::<f64>()) {
                        out.insert((row, col, n.to_bits()), s);
                    }
                }
                Ok(Event::End(_)) => inside = false,
                Ok(Event::Eof) | Err(_) => break,
                _ => {}
            }
        }
    }
    out
}

/// `B3` → (2, 1).
fn place(s: &str) -> Option<(u32, u32)> {
    let letters = s.bytes().take_while(u8::is_ascii_uppercase).count();
    let col = s[..letters].bytes().try_fold(0u32, |n, b| n.checked_mul(26)?.checked_add((b - b'A') as u32 + 1))?;
    Some((s[letters..].parse::<u32>().ok()?.checked_sub(1)?, col.checked_sub(1)?))
}

/// The sheet with a heading for the kind of evidence, or the first that looks like a table.
fn pick(sheets: Vec<Table>) -> Table {
    let texts = Texts::load(&crate::plugin_dir());
    let mut titles: Vec<String> = crate::LANGS.iter().map(|l| texts.t(l, "col.kind", &[])).collect();
    titles.push("증빙 종류".into());
    let bare = |s: &str| s.trim_end_matches(['*', ' ']).replace(' ', "").to_lowercase();
    let titles: Vec<String> = titles.iter().map(|t| bare(t)).collect();
    let filled = |r: &Vec<String>| r.iter().filter(|c| !c.is_empty()).count();
    // The explaining sheet of the form names the column too, but in a row of its own.
    let ours = |t: &Table| t.iter().take(10).any(|r| filled(r) >= 5 && r.iter().any(|c| titles.contains(&bare(c))));
    let table = |t: &Table| t.iter().filter(|r| filled(r) >= 2).count() >= 2;
    let at = sheets.iter().position(ours).or_else(|| sheets.iter().position(table)).unwrap_or(0);
    sheets.into_iter().nth(at).unwrap_or_default()
}

fn split(text: &str, by: char, quotes: bool) -> (Table, bool) {
    let (mut rows, mut row, mut cell) = (Vec::new(), Vec::new(), String::new());
    let mut open = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if open {
            match c {
                '"' if chars.peek() == Some(&'"') => cell.extend(chars.next()),
                '"' => open = false,
                c => cell.push(c),
            }
        } else if c == '"' && quotes && cell.trim().is_empty() {
            cell.clear();
            open = true;
        } else if c == by {
            row.push(std::mem::take(&mut cell));
        } else if c == '\n' {
            row.push(std::mem::take(&mut cell));
            rows.push(std::mem::take(&mut row));
        } else {
            cell.push(c);
        }
    }
    row.push(cell);
    rows.push(row);
    (rows, open)
}

pub fn rows_of(text: &str) -> Vec<Vec<String>> {
    let text = text.trim_start_matches('\u{FEFF}').replace("\r\n", "\n").replace('\r', "\n");
    let bare = split(&text, '\0', true).0.concat();
    let count = |by: char| bare.iter().take(20).map(|l| l.matches(by).count()).sum::<usize>();
    let by = if count('\t') > 0 {
        '\t'
    } else if count(';') > count(',') {
        ';'
    } else {
        ','
    };
    let (mut rows, open) = split(&text, by, true);
    if open {
        // A lone quote is an inch sign or a slip, not the start of a cell that swallows the rest.
        rows = split(&text, by, false).0;
    }
    for cell in rows.iter_mut().flatten() {
        *cell = cell.trim().to_string();
    }
    rows.retain(|r| r.iter().any(|c| !c.is_empty()));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_xlsxwriter::{Format, Formula, Workbook};
    use std::io::Write;
    use std::path::PathBuf;
    use zip::write::SimpleFileOptions;

    fn put(name: &str, bytes: &[u8]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("subsidy_settlement-{}", crate::util::batch()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn zipped(parts: &[(&str, &str)]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, body) in parts {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    fn read(name: &str, bytes: &[u8]) -> Out<String> {
        text(&put(name, bytes), name)
    }

    #[test]
    fn amounts_of_a_csv_stay_apart() {
        let path = std::env::temp_dir().join(format!("subsidy_settlement-{}.csv", crate::util::batch()));
        std::fs::write(&path, "보수,4000000,0,\"4,000,000\"\n").unwrap();
        assert_eq!(super::text(&path, "예산.csv").unwrap(), "보수\t4000000\t0\t4,000,000");
    }

    #[test]
    fn plain_text_in_any_encoding() {
        let want = "거래처,금액\n가나인쇄,\"300,000\"";
        let (cp949, _, _) = EUC_KR.encode(want);
        let wide = |mark: &[u8], f: fn(u16) -> [u8; 2]| [mark.to_vec(), want.encode_utf16().flat_map(f).collect()].concat();
        for bytes in [
            want.as_bytes().to_vec(),
            [b"\xEF\xBB\xBF", want.as_bytes()].concat(),
            cp949.into_owned(),
            wide(b"\xFF\xFE", u16::to_le_bytes),
            wide(b"\xFE\xFF", u16::to_be_bytes),
            wide(b"", u16::to_le_bytes),
        ] {
            assert_eq!(read("a.txt", &bytes), Ok(want.to_string()));
            assert_eq!(rows(&put("a.CSV", &bytes), "a.CSV").unwrap(), [["거래처", "금액"], ["가나인쇄", "300,000"]]);
        }
        // A letter only the wider CP949 has.
        let (more, _, broken) = EUC_KR.encode("똠방각하");
        assert!(!broken);
        assert_eq!(read("b.txt", &more), Ok("똠방각하".into()));
    }

    #[test]
    fn files_without_words() {
        assert_eq!(read("a.txt", b"  \n"), Err(user("error.no_text")));
        assert_eq!(read("a.jpg", b"\xFF\xD8\xFF"), Err(user("error.no_text")));
        assert_eq!(read("a.hwp", b"x"), Err(user("error.no_text")));
        assert_eq!(read("none", b"x"), Err(user("error.no_text")));
        for name in ["a.xlsx", "a.docx", "a.hwpx", "a.pdf"] {
            assert_eq!(read(name, b"\xD0\xCF\x11\xE0 locked"), Err(user("error.bad_file")), "{name}");
            assert_eq!(read(name, b""), Err(user("error.bad_file")), "{name}");
        }
        assert_eq!(read("a.txt", b"\x00\x01\x02\x03\x00\x00\x05"), Err(user("error.bad_file")));
        assert_eq!(read("a.pdf", b"%PDF-1.4\n1 0 obj << /Type /Catalog >>\ntrailer"), Err(user("error.bad_file")));
        assert_eq!(text(Path::new("/nowhere/a.txt"), "a.txt"), Err(user("error.file_missing")));
        assert_eq!(rows(&put("a.txt", b"a"), "a.txt"), Err(user("error.no_text")));
    }

    #[test]
    fn a_word_file() {
        let xml = r#"<?xml version="1.0"?><w:document xmlns:w="w" xmlns:mc="mc"><w:body>
<w:p><w:pPr><w:tabs><w:tab w:val="left"/></w:tabs></w:pPr><w:r><w:t>견적 </w:t></w:r><w:r><w:t xml:space="preserve">A&amp;B &#44032;</w:t></w:r></w:p>
<w:p><w:r><w:t>품목</w:t><w:tab/><w:t>금액</w:t><w:br/><w:t>끝</w:t></w:r></w:p>
<w:tbl><w:tr><w:tc><w:tcPr><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>운영비</w:t></w:r></w:p><w:p><w:r><w:t>둘째</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>1,000</w:t></w:r></w:p></w:tc></w:tr>
<w:tr><w:tc><w:p/></w:tc><w:tc><w:tbl><w:tr><w:tc><w:p><w:r><w:t>안</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>쪽</w:t></w:r></w:p></w:tc></w:tr></w:tbl></w:tc><w:tc><w:p><w:r><w:t>2</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
<w:p><w:r><mc:AlternateContent><mc:Choice><w:t>상자</w:t></mc:Choice><mc:Fallback><w:t>상자</w:t></mc:Fallback></mc:AlternateContent></w:r><w:del><w:r><w:delText>지움</w:delText></w:r></w:del></w:p>
</w:body></w:document>"#;
        assert_eq!(read("a.docx", &zipped(&[("word/document.xml", xml)])).unwrap(), "견적 A&B 가\n품목\t금액\n끝\n운영비 둘째\t\t1,000\n\t안 쪽\t2\n상자");
        assert_eq!(read("a.docx", &zipped(&[("word/other.xml", "<a/>")])), Err(user("error.bad_file")));
        assert_eq!(read("a.docx", &zipped(&[("word/document.xml", "<w:document><w:body/></w:document>")])), Err(user("error.no_text")));
        assert_eq!(read("a.docx", &zipped(&[("word/document.xml", "<a><b></a>")])), Err(user("error.bad_file")));
    }

    #[test]
    fn a_hangul_file() {
        let cell = |col: u32, row: u32, s: &str| {
            format!(r#"<hp:tc><hp:subList><hp:p><hp:run><hp:t>{s}</hp:t></hp:run></hp:p></hp:subList><hp:cellAddr colAddr="{col}" rowAddr="{row}"/><hp:cellSpan colSpan="1" rowSpan="1"/></hp:tc>"#)
        };
        let table = format!("<hp:tbl><hp:tr>{}{}</hp:tr><hp:tr>{}</hp:tr></hp:tbl>", cell(0, 0, "운영비"), cell(1, 0, "일반수용비"), cell(1, 1, "임차료"));
        let first = format!("<hs:sec><hp:p><hp:run><hp:t>사업<hp:tab/>기간<hp:lineBreak/>안내</hp:t></hp:run><hp:run>{table}</hp:run></hp:p></hs:sec>");
        let last = "<hs:sec><hp:p><hp:run><hp:t>열째</hp:t></hp:run></hp:p></hs:sec>";
        let second = "<hs:sec><hp:p><hp:run><hp:t>둘째</hp:t></hp:run></hp:p></hs:sec>";
        let bytes = zipped(&[("Contents/section10.xml", last), ("Contents/section0.xml", &first), ("Contents/section2.xml", second)]);
        assert_eq!(read("a.hwpx", &bytes).unwrap(), "사업\t기간\n안내\n운영비\t일반수용비\n\t임차료\n둘째\n열째");
    }

    #[test]
    fn a_file_that_swells() {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("word/document.xml", SimpleFileOptions::default()).unwrap();
        let block = vec![b' '; 1024 * 1024];
        for _ in 0..=UNPACKED_MAX / block.len() as u64 {
            zip.write_all(&block).unwrap();
        }
        let bytes = zip.finish().unwrap().into_inner();
        assert!(bytes.len() < 1024 * 1024);
        assert_eq!(read("a.docx", &bytes), Err(user("error.bad_file")));
    }

    #[test]
    fn a_workbook() {
        let mut book = Workbook::new();
        let guide = book.add_worksheet();
        guide.write_row(0, 0, ["칸", "설명"]).unwrap();
        guide.write_row(1, 0, ["증빙 종류", "네 가지"]).unwrap();
        let sheet = book.add_worksheet();
        sheet.write_row(1, 1, ["용도*", "증빙 종류*", "승인번호", "증빙 날짜*", "공급가액*", "메모", "셈"]).unwrap();
        sheet.write_row(3, 1, ["안내지 인쇄", "전자세금계산서", "202605120000000000000031"]).unwrap();
        sheet.write_number_with_format(3, 4, 46154.6, &Format::new().set_num_format("yyyy\"년\" m\"월\" d\"일\"")).unwrap();
        sheet.write_number(3, 5, 300000.0).unwrap();
        sheet.write_string(3, 6, "=1+2").unwrap();
        sheet.write_formula(3, 7, Formula::new("=1+2").set_result("3")).unwrap();
        sheet.write_number(4, 5, 1200.5).unwrap();
        let hidden = book.add_worksheet();
        hidden.write_string(0, 0, "숨김").unwrap();
        hidden.set_hidden(true);
        let path = put("a.xlsx", &book.save_to_buffer().unwrap());
        let got = rows(&path, "a.xlsx").unwrap();
        assert_eq!(got[1], ["안내지 인쇄", "전자세금계산서", "202605120000000000000031", "2026-05-12", "300000", "=1+2", "3"]);
        assert_eq!(got[2], ["", "", "", "", "1200.5", "", ""]);
        assert_eq!(got.len(), 3);
        let all = text(&path, "a.xlsx").unwrap();
        assert!(all.contains("칸\t설명") && all.contains("2026-05-12\t300000") && !all.contains("숨김"));
    }

    /// Other programs write such a number as a number, and only the file still has all its digits.
    #[test]
    fn a_long_number_keeps_its_digits() {
        let sheet = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1"><v>202605120000000000000031</v></c><c r="B1"><v>2.0260512E+23</v></c><c r="C1"><f>A1&amp;"x"</f></c></row></sheetData></worksheet>"#;
        let book = r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="s" sheetId="1" r:id="rId1"/></sheets></workbook>"#;
        let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#;
        let root = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;
        let bytes = zipped(&[("_rels/.rels", root), ("xl/workbook.xml", book), ("xl/_rels/workbook.xml.rels", rels), ("xl/worksheets/sheet1.xml", sheet)]);
        assert_eq!(rows(&put("a.xlsx", &bytes), "a.xlsx").unwrap(), [["202605120000000000000031", "2.0260512e23", "=A1&\"x\""]]);
    }

    #[test]
    fn a_pdf_with_letters() {
        let page = "BT /F1 24 Tf 72 700 Td (Total 88,000) Tj ET";
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".into(),
            format!("<< /Length {} >>\nstream\n{page}\nendstream", page.len()),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        ];
        let mut pdf = String::from("%PDF-1.4\n");
        let mut table = String::from("0000000000 65535 f \n");
        for (i, o) in objects.iter().enumerate() {
            table += &format!("{:010} 00000 n \n", pdf.len());
            pdf += &format!("{} 0 obj\n{o}\nendobj\n", i + 1);
        }
        let start = pdf.len();
        pdf += &format!("xref\n0 6\n{table}trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{start}\n%%EOF");
        assert_eq!(read("a.pdf", pdf.as_bytes()), Ok("Total 88,000".into()));
        let blank = pdf.replace("(Total 88,000)", "(            )");
        assert_eq!(read("a.pdf", blank.as_bytes()), Err(user("error.no_text")));
    }

    #[test]
    fn a_pasted_table() {
        assert_eq!(rows_of("a\tb\r\n\"1\n2\"\t\"say \"\"hi\"\"\"\r\n\r\n"), [["a", "b"], ["1\n2", "say \"hi\""]]);
        assert_eq!(rows_of("\u{FEFF}가;나\n1,000;2"), [["가", "나"], ["1,000", "2"]]);
        assert_eq!(rows_of("a,b\n\"1,000\",2"), [["a", "b"], ["1,000", "2"]]);
        assert_eq!(rows_of("a\t5\" pipe\n\"b\tc"), [["a", "5\" pipe"], ["\"b", "c"]]);
        assert_eq!(rows_of(" \n"), Vec::<Vec<String>>::new());
        assert_eq!(rows_of("=1+2,b"), [["=1+2", "b"]]);
    }
}
