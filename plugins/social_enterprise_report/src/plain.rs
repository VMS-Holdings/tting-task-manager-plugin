//! The text of a file: TXT, CSV, XLSX, XLS, DOCX and HWPX. A file is what somebody else made, so every size is limited while it is unpacked.
use calamine::{Data, DataType, Reader};
use plugin_kit::rpc::{Out, user};
use quick_xml::events::Event;
use std::io::{Cursor, Read};

pub const FILE_TOP: usize = 10 * 1024 * 1024;
/// All parts of one file together, unpacked.
const UNPACKED_TOP: u64 = if cfg!(test) { 20 } else { 200 } * 1024 * 1024;
const PARTS_TOP: usize = 5000;
/// More is never read: a staff list ends at 2,000 lines, and its columns are few.
const ROWS_TOP: usize = 20_000;
const COLS_TOP: usize = 200;
const SHEETS_TOP: usize = 20;

pub enum Kind {
    Text,
    Csv,
    Xlsx,
    Xls,
    Docx,
    Hwpx,
}

fn broken<E: std::fmt::Display>(e: E) -> plugin_kit::rpc::Fault {
    eprintln!("file: {e}");
    user("error.file_broken")
}

/// The name says what a file is, its first bytes whether that is so.
pub fn kind(name: &str, bytes: &[u8]) -> Out<Kind> {
    let end = name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    let (zip, ole) = (bytes.starts_with(b"PK"), bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]));
    let kind = match end.as_str() {
        "txt" | "md" => Kind::Text,
        "csv" | "tsv" => Kind::Csv,
        "xlsx" | "xlsm" => Kind::Xlsx,
        "xls" if zip => Kind::Xlsx,
        "xls" => Kind::Xls,
        "docx" => Kind::Docx,
        "hwpx" => Kind::Hwpx,
        _ => return Err(user("error.file_kind")),
    };
    let fits = match kind {
        Kind::Text | Kind::Csv => !zip && !ole && !bytes.starts_with(b"%PDF"),
        Kind::Xls => ole,
        _ => zip,
    };
    if fits { Ok(kind) } else { Err(user("error.file_broken")) }
}

/// UTF-8, UTF-16 with its mark, or the Korean code page that Excel writes CSV files in.
pub fn decode(bytes: &[u8]) -> Out<String> {
    let text = if let Some((e, skip)) = encoding_rs::Encoding::for_bom(bytes) {
        e.decode(&bytes[skip..]).0.into_owned()
    } else if let Ok(s) = std::str::from_utf8(bytes) {
        s.to_string()
    } else {
        let (s, _, bad) = encoding_rs::EUC_KR.decode(bytes);
        if bad {
            return Err(user("error.file_broken"));
        }
        s.into_owned()
    };
    if text.contains('\0') { Err(user("error.file_broken")) } else { Ok(compose(&text)) }
}

/// File names and texts of a Mac may hold Hangul taken apart into its letters. Puts them together, as everybody writes them.
pub fn compose(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        let last = out.chars().next_back().map_or(0, |c| c as u32);
        let joined = match c as u32 {
            v @ 0x1161..=0x1175 if (0x1100..=0x1112).contains(&last) => Some(0xAC00 + ((last - 0x1100) * 21 + v - 0x1161) * 28),
            t @ 0x11A8..=0x11C2 if (0xAC00..=0xD7A3).contains(&last) && (last - 0xAC00).is_multiple_of(28) => Some(last + t - 0x11A7),
            _ => None,
        };
        match joined.and_then(char::from_u32) {
            Some(j) => { out.pop(); out.push(j) }
            None => out.push(c),
        }
    }
    out
}

/// Unpacks every part once, because the sizes a file gives of itself may be wrong.
fn unpacked(bytes: &[u8]) -> Out<zip::ZipArchive<Cursor<&[u8]>>> {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).map_err(broken)?;
    if z.len() > PARTS_TOP {
        return Err(user("error.file_big"));
    }
    let mut left = UNPACKED_TOP;
    for i in 0..z.len() {
        let part = z.by_index(i).map_err(broken)?;
        let n = std::io::copy(&mut part.take(left + 1), &mut std::io::sink()).map_err(broken)?;
        left = left.checked_sub(n).ok_or_else(|| user("error.file_big"))?;
    }
    Ok(z)
}

/// The words of one XML part. A paragraph is a line, and the cells of a table row are kept apart by tabs.
fn words_of(xml: &str, top: usize) -> Out<String> {
    let mut r = quick_xml::Reader::from_str(xml);
    let (mut out, mut inside, mut cells) = (String::new(), 0, vec![]);
    let (mut deep, mut n) = (0_usize, 0_usize);
    loop {
        match r.read_event().map_err(broken)? {
            Event::Eof => break,
            Event::Start(e) => match e.local_name().as_ref() {
                b"t" => inside += 1,
                // The same words once more, for old programs.
                b"Fallback" => {
                    r.read_to_end(e.name()).map_err(broken)?;
                }
                b"tr" => cells.push(0),
                b"tc" => {
                    deep += 1;
                    if let Some(c) = cells.last_mut() {
                        if *c > 0 { out.push('\t') }
                        *c += 1;
                    }
                }
                _ => {}
            },
            Event::Empty(e) => match e.local_name().as_ref() {
                b"tab" => out.push('\t'),
                b"br" | b"lineBreak" => out.push('\n'),
                _ => {}
            },
            Event::End(e) => match e.local_name().as_ref() {
                b"t" => inside -= 1,
                b"p" if deep == 0 => out.push('\n'),
                b"p" => out.push(' '),
                b"tc" => {
                    deep = deep.saturating_sub(1);
                    out.truncate(out.trim_end_matches(' ').len());
                }
                b"tr" => {
                    cells.pop();
                    out.push(if deep == 0 { '\n' } else { ' ' });
                }
                _ => {}
            },
            Event::Text(t) if inside > 0 => {
                let t = t.decode().map_err(broken)?;
                n += t.chars().count();
                out.push_str(&t);
            }
            Event::CData(t) if inside > 0 => out.push_str(&t.decode().map_err(broken)?),
            Event::GeneralRef(e) if inside > 0 => {
                if let Ok(Some(c)) = e.resolve_char_ref() {
                    out.push(c);
                } else {
                    out.push_str(match e.decode().map_err(broken)?.as_ref() { "amp" => "&", "lt" => "<", "gt" => ">", "quot" => "\"", "apos" => "'", _ => "" });
                }
            }
            _ => {}
        }
        // The text is refused anyway when it is longer.
        if n > top { break }
    }
    Ok(out)
}

fn part(z: &mut zip::ZipArchive<Cursor<&[u8]>>, name: &str) -> Out<String> {
    let mut s = String::new();
    z.by_name(name).map_err(broken)?.read_to_string(&mut s).map_err(broken)?;
    Ok(s)
}

/// `top`: reading may stop once there are more letters than this.
pub fn read(name: &str, bytes: &[u8], top: usize) -> Out<String> {
    let text = match kind(name, bytes)? {
        Kind::Text => decode(bytes)?,
        Kind::Docx => words_of(&part(&mut unpacked(bytes)?, "word/document.xml")?, top)?,
        Kind::Hwpx => {
            let mut z = unpacked(bytes)?;
            let mut names: Vec<String> = z.file_names().filter_map(|n| n.ok().map(|n| n.into_owned())).filter(|n| n.starts_with("Contents/section") && n.ends_with(".xml")).collect();
            names.sort_by_key(|n| (n.len(), n.clone()));
            if names.is_empty() {
                return Err(user("error.file_broken"));
            }
            let mut out = String::new();
            for n in names {
                out.push_str(&words_of(&part(&mut z, &n)?, top)?);
            }
            out
        }
        _ => {
            let mut out = String::new();
            for i in 0..sheets(name, bytes)?.len().min(SHEETS_TOP) {
                for row in rows(name, bytes, i)? {
                    let line = row.join("\t");
                    if !line.trim().is_empty() {
                        out.push_str(line.trim_end());
                        out.push('\n');
                    }
                }
                if out.chars().count() > top { break }
            }
            out
        }
    };
    let text = compose(&text.replace("\r\n", "\n").replace('\u{a0}', " "));
    // Rows of empty paragraphs say nothing.
    let mut lines: Vec<&str> = vec![];
    for l in text.lines().map(str::trim_end) {
        if !(l.trim().is_empty() && lines.last().is_none_or(|p| p.trim().is_empty())) { lines.push(l) }
    }
    Ok(lines.join("\n").trim_end().to_string())
}

// ---------- sheets ----------
type Xlsx<'a> = calamine::Xlsx<Cursor<&'a [u8]>>;
type Xls<'a> = calamine::Xls<Cursor<&'a [u8]>>;

fn xlsx(bytes: &[u8]) -> Out<Xlsx<'_>> {
    unpacked(bytes)?;
    calamine::Xlsx::new(Cursor::new(bytes)).map_err(broken)
}
/// The names of the sheets. A CSV file is one sheet without a name.
pub fn sheets(name: &str, bytes: &[u8]) -> Out<Vec<String>> {
    match kind(name, bytes)? {
        Kind::Xlsx => Ok(xlsx(bytes)?.sheet_names()),
        Kind::Xls => Ok(Xls::new(Cursor::new(bytes)).map_err(broken)?.sheet_names()),
        Kind::Csv | Kind::Text => Ok(vec![String::new()]),
        _ => Err(user("error.file_kind")),
    }
}

/// A cell as a person reads it. Dates become YYYY-MM-DD.
fn shown(v: &Data) -> String {
    match v {
        Data::Empty | Data::Error(_) => String::new(),
        Data::DateTime(_) | Data::DateTimeIso(_) => v.as_date().map_or_else(|| v.to_string(), |d| d.format("%Y-%m-%d").to_string()),
        Data::Float(f) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{f:.0}"),
        _ => compose(v.to_string().trim()),
    }
}
/// The rows of one sheet with the empty ones, so that a row has the number it has in the file.
pub fn rows(name: &str, bytes: &[u8], sheet: usize) -> Out<Vec<Vec<String>>> {
    let mut out: Vec<Vec<String>> = vec![];
    let mut put = |row: usize, col: usize, v: String| {
        if v.is_empty() || row >= ROWS_TOP || col >= COLS_TOP { return }
        if out.len() <= row { out.resize(row + 1, vec![]) }
        if out[row].len() <= col { out[row].resize(col + 1, String::new()) }
        out[row][col] = v;
    };
    match kind(name, bytes)? {
        // Cell by cell: a sheet with one cell in its last corner would otherwise be filled up to there.
        Kind::Xlsx => {
            let mut book = xlsx(bytes)?;
            let name = book.sheet_names().get(sheet).cloned().ok_or_else(|| user("error.roster_empty"))?;
            let mut cells = book.worksheet_cells_reader(&name).map_err(broken)?;
            while let Some(c) = cells.next_cell().map_err(broken)? {
                let (row, col) = c.get_position();
                put(row as usize, col as usize, shown(&Data::from(c.get_value().clone())));
            }
        }
        Kind::Xls => {
            let mut book = Xls::new(Cursor::new(bytes)).map_err(broken)?;
            let range = book.worksheet_range_at(sheet).ok_or_else(|| user("error.roster_empty"))?.map_err(broken)?;
            let (top, left) = range.start().unwrap_or_default();
            for (r, c, v) in range.used_cells() {
                put(r + top as usize, c + left as usize, shown(v));
            }
        }
        Kind::Csv | Kind::Text => {
            let text = decode(bytes)?;
            let first = text.lines().next().unwrap_or_default();
            let mark = (*b",\t;").into_iter().max_by_key(|m| (first.matches(*m as char).count(), *m == b',')).unwrap_or(b',');
            let mut r = csv::ReaderBuilder::new().has_headers(false).flexible(true).delimiter(mark).from_reader(text.as_bytes());
            // The reader leaves empty lines out. They count here.
            let mut record = csv::StringRecord::new();
            let mut row = 0;
            while row < ROWS_TOP && r.read_record(&mut record).map_err(broken)? {
                let from = record.position().map_or(0, |p| p.byte() as usize);
                let left = &text[from..];
                let empty = &left[..left.len() - left.trim_start_matches(['\r', '\n']).len()];
                // The end of the line before may be cut in two.
                let empty = if text[..from].ends_with('\r') { empty.strip_prefix('\n').unwrap_or(empty) } else { empty };
                row += empty.matches('\n').count();
                for (col, v) in record.iter().enumerate() {
                    put(row, col, v.trim().to_string());
                }
                row += 1;
            }
        }
        _ => return Err(user("error.file_kind")),
    }
    Ok(out)
}
