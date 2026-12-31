//! Tables out of workbooks, delimited files and pasted text, and the text of a Word file.
use crate::dates;
use crate::util::{failed, halves, line};
use calamine::{DataRef, Reader, Xlsx};
use plugin_kit::rpc::{Out, user};
use quick_xml::events::{BytesDecl, Event};
use std::collections::BTreeMap;
use std::io::{Cursor, Read};

pub const FILE_TOP: usize = 5 * 1024 * 1024;
/// Rows of any list, with what may stand above it.
const ROWS_TOP: usize = 10_100;
const COLUMNS_TOP: usize = 60;
/// A small file can unpack into a huge one.
const PART_TOP: u64 = 40 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cell {
    pub text: String,
    /// A number cell of a workbook, as it is kept there.
    pub num: Option<f64>,
}

impl Cell {
    pub fn text(s: &str) -> Self {
        Cell { text: line(s), num: None }
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
}

/// Rows with the line they stand on.
#[derive(Clone, Debug, Default)]
pub struct Table {
    pub rows: Vec<(usize, Vec<Cell>)>,
}

impl Table {
    pub fn width(&self) -> usize {
        self.rows.iter().map(|r| r.1.len()).max().unwrap_or(0)
    }
}

/// Text cut at `by`. A quoted cell may hold the mark and line ends.
pub fn cut(text: &str, by: char) -> Table {
    let mut rows = vec![];
    let (mut row, mut cell) = (vec![], String::new());
    let (mut quoted, mut at, mut begun) = (false, 1, 1);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            '"' if quoted => quoted = false,
            '"' if cell.trim().is_empty() => {
                cell.clear();
                quoted = true;
            }
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' | '\r' if !quoted => {
                row.push(Cell::text(&std::mem::take(&mut cell)));
                rows.push((begun, std::mem::take(&mut row)));
                at += 1;
                begun = at;
            }
            c if c == by && !quoted => {
                let done = Cell::text(&std::mem::take(&mut cell));
                if row.len() < COLUMNS_TOP {
                    row.push(done);
                }
            }
            c => {
                at += usize::from(c == '\n');
                cell.push(c);
            }
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(Cell::text(&cell));
        rows.push((begun, row));
    }
    Table { rows }
}

/// Whichever mark cuts the first lines into the most columns alike. None when none does.
pub fn delimiter(text: &str) -> Option<char> {
    let part: String = text.lines().filter(|l| !l.trim().is_empty()).take(30).collect::<Vec<_>>().join("\n");
    let score = |by: char| {
        let mut widths: Vec<usize> = cut(&part, by).rows.iter().map(|r| r.1.len()).filter(|n| *n > 1).collect();
        widths.sort_unstable();
        (widths.chunk_by(|a, b| a == b).map(|c| c.len() * (c[0] - 1)).max().unwrap_or(0), by == '\t')
    };
    [',', ';', '|', '\t'].into_iter().max_by_key(|by| score(*by)).filter(|by| score(*by).0 > 0)
}

/// Bytes of an old encoding as text. None when they are not in it.
fn old(data: &[u8], encoding: &str) -> Option<String> {
    let encoding = BytesDecl::new("1.0", Some(encoding), None).encoder()?;
    encoding.decode_without_bom_handling_and_without_replacement(data).map(|s| s.into_owned())
}

pub fn decode(data: &[u8], lang: &str) -> Out<String> {
    let wide = |of: fn([u8; 2]) -> u16| String::from_utf16_lossy(&data[2..].as_chunks::<2>().0.iter().map(|b| of(*b)).collect::<Vec<_>>());
    if data.starts_with(&[0xFF, 0xFE]) {
        return Ok(wide(u16::from_le_bytes));
    }
    if data.starts_with(&[0xFE, 0xFF]) {
        return Ok(wide(u16::from_be_bytes));
    }
    if data.contains(&0) {
        return Err(user("error.file_type"));
    }
    if let Ok(s) = std::str::from_utf8(data) {
        return Ok(s.trim_start_matches('\u{FEFF}').into());
    }
    let own = match lang {
        "ja" => "shift_jis",
        "zh-Hans" => "gb18030",
        "es" | "fr" | "pt-BR" => "windows-1252",
        _ => "euc-kr",
    };
    [own, "euc-kr", "windows-1252"].iter().find_map(|e| old(data, e)).ok_or_else(|| user("error.file_type"))
}

/// What the first bytes say a file is, when it is one nobody here can read.
fn refuse(data: &[u8], name: &str, other: &'static str) -> Out<()> {
    let name = name.to_lowercase();
    if data.len() > FILE_TOP {
        return Err(user("error.file_big"));
    }
    // The old binary format of office files, and what a password turns a new one into.
    if data.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        return Err(user(if [".xls", ".doc", ".hwp", ".ppt"].iter().any(|e| name.ends_with(e)) { other } else { "error.file_locked" }));
    }
    if data.starts_with(b"%PDF") { Err(user(other)) } else { Ok(()) }
}

pub struct Book {
    pub table: Table,
    pub sheets: Vec<String>,
    pub sheet: Option<String>,
}

fn digits(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 9e15 { format!("{}", n as i64) } else { n.to_string() }
}

/// Cell by cell: one stray cell far away must not cost memory for all between.
fn workbook(data: &[u8], sheet: Option<&str>) -> Out<Book> {
    let bad = |e: String| {
        failed("workbook", e);
        user("error.file_broken")
    };
    let mut book: Xlsx<_> = Xlsx::new(Cursor::new(data)).map_err(|e| if e.to_string().to_lowercase().contains("password") { user("error.file_locked") } else { bad(e.to_string()) })?;
    let sheets = book.sheet_names().to_vec();
    let mut table = Table::default();
    let mut chosen = None;
    // Without a choice, the first sheet that holds anything.
    for name in sheets.iter().filter(|s| sheet.is_none_or(|x| x == *s)) {
        let mut cells = book.worksheet_cells_reader(name).map_err(|e| bad(e.to_string()))?;
        let mut rows: BTreeMap<u32, Vec<Cell>> = BTreeMap::new();
        while let Some(cell) = cells.next_cell().map_err(|e| bad(e.to_string()))? {
            let (r, c) = cell.get_position();
            let value = match cell.get_value() {
                DataRef::Empty | DataRef::Error(_) => continue,
                DataRef::Int(n) => Cell { text: n.to_string(), num: Some(*n as f64) },
                DataRef::Float(n) => Cell { text: digits(*n), num: Some(*n) },
                DataRef::String(s) => Cell::text(s),
                DataRef::SharedString(s) => Cell::text(s),
                DataRef::Bool(b) => Cell::text(if *b { "true" } else { "false" }),
                DataRef::DateTime(d) => {
                    let n = d.as_f64();
                    let day = dates::serial(n).unwrap_or_default();
                    let time = if n.fract() == 0.0 { String::new() } else { dates::clock(n) };
                    Cell::text(&format!("{day} {time}"))
                }
                DataRef::DateTimeIso(s) | DataRef::DurationIso(s) => Cell::text(s),
            };
            if value.is_empty() || c as usize >= COLUMNS_TOP {
                continue;
            }
            if rows.len() >= ROWS_TOP && !rows.contains_key(&r) {
                return Err(user("error.too_many"));
            }
            let row = rows.entry(r).or_default();
            if row.len() <= c as usize {
                row.resize(c as usize + 1, Cell::default());
            }
            row[c as usize] = value;
        }
        if chosen.is_none() || !rows.is_empty() {
            table = Table { rows: rows.into_iter().map(|(r, cells)| (r as usize + 1, cells)).collect() };
            chosen = Some(name.clone());
        }
        if !table.rows.is_empty() {
            break;
        }
    }
    Ok(Book { table, sheets, sheet: chosen })
}

/// A workbook, or the text of a file that has none.
pub enum File {
    Book(Book),
    Text(String),
}

pub fn file(data: &[u8], name: &str, sheet: Option<&str>, lang: &str) -> Out<File> {
    refuse(data, name, "error.file_type")?;
    if data.starts_with(b"PK") { workbook(data, sheet).map(File::Book) } else { decode(data, lang).map(File::Text) }
}

/// The words of a document, a line for each paragraph.
pub fn document(data: &[u8], name: &str, lang: &str) -> Out<String> {
    refuse(data, name, "error.file_doc")?;
    if !data.starts_with(b"PK") {
        return decode(data, lang).map_err(|_| user("error.file_doc"));
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(data)).map_err(|e| {
        failed("document", e);
        user("error.file_broken")
    })?;
    let mut xml = vec![];
    zip.by_name("word/document.xml").map_err(|_| user("error.file_doc"))?.take(PART_TOP).read_to_end(&mut xml).map_err(|e| {
        failed("document", e);
        user("error.file_broken")
    })?;
    let mut r = quick_xml::Reader::from_reader(xml.as_slice());
    let (mut out, mut buf) = (String::new(), vec![]);
    let (mut inside, mut gone) = (false, 0);
    loop {
        match r.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => match e.local_name().as_ref() {
                "t" => inside = true,
                "del" => gone += 1,
                _ => {}
            },
            Ok(Event::End(e)) => match e.local_name().as_ref() {
                "t" => inside = false,
                "del" => gone -= 1,
                "p" => out.push('\n'),
                "tc" => out.push(' '),
                _ => {}
            },
            Ok(Event::Empty(e)) => match e.local_name().as_ref() {
                "tab" => out.push(' '),
                "br" => out.push('\n'),
                _ => {}
            },
            Ok(Event::Text(e)) if inside && gone == 0 => out.push_str(&e),
            Ok(Event::GeneralRef(e)) if inside && gone == 0 => {
                match e.resolve_char_ref() {
                    Ok(Some(c)) => out.push(c),
                    _ => out.push_str(quick_xml::escape::resolve_predefined_entity(&e).unwrap_or_default()),
                }
            }
            Ok(Event::Eof) => return Ok(out),
            Err(e) => {
                failed("document", e);
                return Err(user("error.file_broken"));
            }
            _ => {}
        }
        buf.clear();
    }
}

/// An amount in won times `unit`. Money that is less has a triangle, brackets or a minus.
pub fn amount(cell: &Cell, unit: i64) -> Option<i64> {
    let whole = |n: f64| {
        let n = n * unit as f64;
        ((n - n.round()).abs() < 1e-3 && n.abs() <= crate::rows::AMOUNT_TOP as f64).then_some(n.round() as i64)
    };
    if let Some(n) = cell.num {
        return whole(n);
    }
    let mut s: String = halves(&cell.text).chars().filter(|c| !c.is_whitespace()).collect();
    if matches!(s.as_str(), "-" | "–" | "—" | "−") {
        return Some(0);
    }
    let mut minus = false;
    for w in ["KRW", "₩", "￦", "원", "円", "元", "¥", "$", "€", "R$"] {
        s = s.replace(w, "");
    }
    if let Some(inner) = s.strip_prefix('(').and_then(|x| x.strip_suffix(')')) {
        (s, minus) = (inner.to_string(), true);
    }
    for m in ["-", "−", "–", "△", "▲"] {
        if let Some(rest) = s.strip_prefix(m) {
            (s, minus) = (rest.to_string(), true);
            break;
        }
    }
    let (n, part) = match s.split_once('.') {
        Some((n, p)) if n.contains(',') || p.len() < 3 || unit > 1 => (n.to_string(), p.to_string()),
        // Points between threes, as some countries write them.
        Some(_) if s.split('.').skip(1).all(|g| g.len() == 3) => (s.replace('.', ","), String::new()),
        Some(_) => return None,
        None => (s, String::new()),
    };
    let groups: Vec<&str> = n.split(',').collect();
    let threes = groups.len() == 1 || ((1..=3).contains(&groups[0].len()) && groups[1..].iter().all(|g| g.len() == 3));
    let all = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if !threes || groups[0].is_empty() || !groups.iter().all(|g| all(g)) || !all(&part) || groups.concat().len() > 15 {
        return None;
    }
    let n = whole(format!("{}.{part}0", groups.concat()).parse().ok()?)?;
    Some(if minus { -n } else { n })
}
