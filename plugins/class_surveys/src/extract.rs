//! Words out of files, and dates, times and lengths out of words. Dates are always read here, never taken from the model.
use calamine::{Data, DataRef, DataType, Reader, Xls, Xlsx};
use chrono::{Datelike, Days, NaiveDate};
use encoding_rs::{EUC_KR, Encoding, GB18030, SHIFT_JIS, WINDOWS_1252};
use std::io::Cursor;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Why a file gives no text. The value is the locale key of the note.
pub const PHOTO: &str = "read.photo_pdf";
pub const BAD: &str = "read.bad_file";

/// More than is ever read. Keeps a sheet that repeats itself from filling the memory.
const TEXT_TOP: usize = 600_000;
const MAX_UNPACKED: u64 = 512 << 20;

/// The text of a file, one line for each line or row, cells parted by tabs. What the file is, its bytes say.
pub fn text(bytes: &[u8], lang: &str) -> Result<String, &'static str> {
    // Both readers can panic on a broken file.
    let guarded = |f: &dyn Fn() -> Result<String, &'static str>| {
        catch_unwind(AssertUnwindSafe(f)).unwrap_or(Err(BAD))
    };
    let out = if bytes[..bytes.len().min(1024)]
        .windows(5)
        .any(|w| w == b"%PDF-")
    {
        guarded(&|| pdf(bytes))
    } else if bytes.starts_with(b"PK\x03\x04") {
        guarded(&|| xlsx(bytes))
    } else if bytes.starts_with(b"\xD0\xCF\x11\xE0") {
        guarded(&|| xls(bytes))
    } else if is_picture(bytes) {
        Err(PHOTO)
    } else {
        plain(bytes, lang)
    }?;
    Ok(tidy(&out))
}

fn is_picture(b: &[u8]) -> bool {
    b.starts_with(b"\x89PNG")
        || b.starts_with(b"\xff\xd8\xff")
        || b.starts_with(b"GIF8")
        || (b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP"))
        || b.get(4..8) == Some(b"ftyp")
}

/// Trims lines and leaves one empty line at most between them.
fn tidy(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut empty = true;
    for line in text
        .split(['\n', '\r', '\u{c}'])
        .map(|l| l.trim_end().trim_start_matches(' '))
    {
        if line.trim().is_empty() {
            if !empty {
                out.push('\n');
            }
            empty = true;
        } else {
            out.push_str(line);
            out.push('\n');
            empty = false;
        }
    }
    out.trim_end().to_string()
}

fn pdf(bytes: &[u8]) -> Result<String, &'static str> {
    let text = pdf_extract::extract_text_from_mem(bytes).map_err(|_| BAD)?;
    // A scan often carries a page number or a stamp as text.
    if text
        .chars()
        .filter(|c| c.is_alphanumeric())
        .take(20)
        .count()
        < 20
    {
        Err(PHOTO)
    } else {
        Ok(text)
    }
}

fn cell(d: &Data) -> String {
    match d {
        Data::DateTime(t) if t.is_datetime() => moment(t.as_f64(), t.as_datetime()),
        Data::DateTimeIso(s) => s.strip_suffix("T00:00:00").unwrap_or(s).to_string(),
        Data::Empty | Data::Error(_) => String::new(),
        d => d
            .as_string()
            .unwrap_or_else(|| d.to_string())
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" "),
    }
}

fn moment(serial: f64, at: Option<chrono::NaiveDateTime>) -> String {
    let Some(at) = at else { return String::new() };
    match (serial < 1.0, at.format("%H:%M").to_string()) {
        (true, time) => time,
        (_, time) if time == "00:00" => at.format("%Y-%m-%d").to_string(),
        (_, time) => format!("{} {time}", at.format("%Y-%m-%d")),
    }
}

#[derive(Default)]
struct Sheet {
    out: String,
    row: u32,
    col: u32,
}

impl Sheet {
    fn put(&mut self, (row, col): (u32, u32), text: &str) {
        if text.is_empty() {
            return;
        }
        if row != self.row {
            self.out.push('\n');
            (self.row, self.col) = (row, 0);
        }
        // A gap of many empty columns says no more than a few tabs.
        for _ in 0..col.saturating_sub(self.col).min(30) {
            self.out.push('\t');
        }
        self.col = col;
        self.out.push_str(text);
    }
}

fn xlsx(bytes: &[u8]) -> Result<String, &'static str> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| BAD)?;
    let mut size = 0u64;
    for i in 0..zip.len() {
        size = size.saturating_add(zip.by_index_raw(i).map_err(|_| BAD)?.size());
    }
    if size > MAX_UNPACKED {
        return Err(BAD);
    }
    let mut book = Xlsx::new(Cursor::new(bytes)).map_err(|_| BAD)?;
    let mut out = String::new();
    for name in book.sheet_names() {
        // Cell by cell: a sheet with one cell in the last corner would claim a table of billions.
        let Ok(mut cells) = book.worksheet_cells_reader(&name) else {
            continue;
        };
        let mut sheet = Sheet::default();
        while let Ok(Some(c)) = cells.next_cell() {
            let text = match c.get_value() {
                DataRef::SharedString(s) => s.split_whitespace().collect::<Vec<_>>().join(" "),
                v => cell(&Data::from(v.clone())),
            };
            sheet.put(c.get_position(), &text);
            if out.len() + sheet.out.len() > TEXT_TOP {
                break;
            }
        }
        out.push_str(&sheet.out);
        out.push_str("\n\n");
    }
    Ok(out)
}

fn xls(bytes: &[u8]) -> Result<String, &'static str> {
    let mut book = Xls::new(Cursor::new(bytes)).map_err(|_| BAD)?;
    let mut out = String::new();
    for name in book.sheet_names() {
        let Ok(range) = book.worksheet_range(&name) else {
            continue;
        };
        let mut sheet = Sheet::default();
        for (row, col, d) in range.used_cells() {
            sheet.put((row as u32, col as u32), &cell(d));
            if out.len() + sheet.out.len() > TEXT_TOP {
                break;
            }
        }
        out.push_str(&sheet.out);
        out.push_str("\n\n");
    }
    Ok(out)
}

fn plain(bytes: &[u8], lang: &str) -> Result<String, &'static str> {
    let text = decode(bytes, lang);
    let odd = text
        .chars()
        .filter(|c| {
            c.is_control() && !matches!(c, '\n' | '\r' | '\t' | '\u{c}') || *c == '\u{fffd}'
        })
        .count();
    if odd * 20 > text.chars().count() {
        return Err(BAD);
    }
    let start: String = text
        .trim_start()
        .chars()
        .take(3000)
        .collect::<String>()
        .to_lowercase();
    if start.starts_with("<!doctype") || start.starts_with("<html") {
        return Ok(untag(&text));
    }
    let head = start.lines().take_while(|l| !l.trim().is_empty());
    let is_mail = head
        .filter(|l| {
            [
                "from:",
                "to:",
                "subject:",
                "date:",
                "mime-version:",
                "received:",
                "content-type:",
            ]
            .iter()
            .any(|h| l.starts_with(h))
        })
        .count()
        >= 3;
    // Only a mail file has these; a mail pasted or saved as text has no coded parts.
    if is_mail && (start.contains("content-type:") || start.contains("mime-version:")) {
        Ok(mail(bytes, lang))
    } else {
        Ok(text)
    }
}

/// UTF-8, UTF-16, else the old encoding that the language of the screen makes most likely.
fn decode(bytes: &[u8], lang: &str) -> String {
    if let Some((enc, _)) = Encoding::for_bom(bytes) {
        return enc.decode(bytes).0.into_owned();
    }
    let zeros = |from: usize| {
        bytes
            .iter()
            .skip(from)
            .step_by(2)
            .filter(|b| **b == 0)
            .count()
    };
    let (even, odd) = (zeros(0), zeros(1));
    if even + odd > bytes.len() / 5 {
        let enc = if odd > even {
            encoding_rs::UTF_16LE
        } else {
            encoding_rs::UTF_16BE
        };
        return enc.decode_without_bom_handling(bytes).0.into_owned();
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    let mut order = [EUC_KR, SHIFT_JIS, GB18030];
    match lang {
        "ja" => order.swap(0, 1),
        "zh-Hans" => order.swap(0, 2),
        _ => {}
    }
    // Accented letters stand alone between plain ones; letters of East Asia come in pairs.
    let high = bytes.iter().filter(|b| **b >= 0x80).count();
    let paired = bytes
        .windows(2)
        .filter(|w| w[0] >= 0x80 && w[1] >= 0x80)
        .count();
    if ["ko", "ja", "zh-Hans"].contains(&lang) || paired * 2 > high {
        for enc in order {
            let (text, bad) = enc.decode_without_bom_handling(bytes);
            if !bad {
                return text.into_owned();
            }
        }
    }
    WINDOWS_1252
        .decode_without_bom_handling(bytes)
        .0
        .into_owned()
}

/// The words of a web page, a line for each block and a tab between cells.
fn untag(html: &str) -> String {
    let (mut out, mut rest) = (String::with_capacity(html.len() / 2), html);
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at].replace(['\n', '\r', '\t'], " "));
        rest = &rest[at..];
        let end = rest.find('>').map_or(rest.len(), |e| e + 1);
        let tag: String = rest[1..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '/' || *c == '!')
            .collect::<String>()
            .to_ascii_lowercase();
        let closing = match tag.as_str() {
            "style" => "</style",
            "script" => "</script",
            "!" if rest.starts_with("<!--") => "-->",
            _ => "",
        };
        if !closing.is_empty() {
            let skip = rest
                .to_ascii_lowercase()
                .find(closing)
                .unwrap_or(rest.len());
            rest = &rest[skip..];
            rest = &rest[rest.find('>').map_or(rest.len(), |e| e + 1)..];
            continue;
        }
        match tag.trim_matches('/') {
            "td" | "th" if tag.starts_with('/') => out.push('\t'),
            "br" | "p" | "div" | "tr" | "li" | "h1" | "h2" | "h3" | "h4" | "table" | "title" => {
                out.push('\n')
            }
            _ => {}
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    [
        ("&nbsp;", " "),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&amp;", "&"),
    ]
    .iter()
    .fold(out, |s, (a, b)| s.replace(a, b))
}

// ---------- mail files ----------

fn unquote(bytes: &[u8]) -> Vec<u8> {
    let hex = |b: Option<&u8>| b.and_then(|b| (*b as char).to_digit(16)).map(|d| d as u8);
    let (mut out, mut i) = (Vec::with_capacity(bytes.len()), 0);
    while i < bytes.len() {
        if bytes[i] == b'=' {
            if let (Some(a), Some(b)) = (hex(bytes.get(i + 1)), hex(bytes.get(i + 2))) {
                out.push(a * 16 + b);
                i += 3;
                continue;
            }
            let end = bytes[i..].iter().position(|b| *b == b'\n');
            if let Some(end) = end.filter(|e| *e <= 3) {
                i += end + 1;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

fn unbase(bytes: &[u8]) -> Vec<u8> {
    use base64::Engine;
    let bare: Vec<u8> = bytes
        .iter()
        .copied()
        .filter(|b| b.is_ascii_alphanumeric() || b"+/".contains(b))
        .collect();
    base64::engine::general_purpose::STANDARD_NO_PAD
        .decode(&bare[..bare.len() - usize::from(bare.len() % 4 == 1)])
        .unwrap_or_default()
}

fn charset(name: &str, bytes: &[u8], lang: &str) -> String {
    match Encoding::for_label(name.trim_matches(['"', '\'', ' ']).as_bytes()) {
        Some(enc) => enc.decode(bytes).0.into_owned(),
        None => decode(bytes, lang),
    }
}

/// `=?utf-8?B?...?=` in a header.
fn header(value: &str, lang: &str) -> String {
    let (mut out, mut rest) = (String::new(), value);
    while let Some(at) = rest.find("=?") {
        let word: Vec<&str> = rest[at + 2..].splitn(4, '?').collect();
        let [set, how, coded, tail] = word[..] else {
            break;
        };
        let Some(tail) = tail.strip_prefix('=') else {
            break;
        };
        if !rest[..at].trim().is_empty() {
            out.push_str(&rest[..at]);
        }
        let bytes = if how.eq_ignore_ascii_case("b") {
            unbase(coded.as_bytes())
        } else {
            unquote(coded.replace('_', " ").as_bytes())
        };
        out.push_str(&charset(set, &bytes, lang));
        rest = tail;
    }
    out + rest
}

fn mail(bytes: &[u8], lang: &str) -> String {
    let mut out = String::new();
    let (head, _) = halves(bytes);
    for name in ["from", "date", "subject"] {
        if let Some(v) = field(&head, name) {
            out.push_str(&format!("{name}: {}\n", header(&v, lang)));
        }
    }
    out.push('\n');
    out.push_str(&part(bytes, lang, 0));
    out
}

fn halves(bytes: &[u8]) -> (String, &[u8]) {
    let (mut at, mut start) = (bytes.len(), bytes.len());
    for i in 0..bytes.len() {
        if bytes[i..].starts_with(b"\r\n\r\n") {
            (at, start) = (i, i + 4);
            break;
        }
        if bytes[i..].starts_with(b"\n\n") {
            (at, start) = (i, i + 2);
            break;
        }
    }
    (
        String::from_utf8_lossy(&bytes[..at])
            .replace("\r\n", "\n")
            .replace("\n ", " ")
            .replace("\n\t", " "),
        &bytes[start..],
    )
}

fn field(head: &str, name: &str) -> Option<String> {
    head.lines().find_map(|l| {
        l.split_once(':')
            .filter(|(k, _)| k.trim().eq_ignore_ascii_case(name))
            .map(|(_, v)| v.trim().to_string())
    })
}

fn param(value: &str, name: &str) -> Option<String> {
    value.split(';').skip(1).find_map(|p| {
        p.split_once('=')
            .filter(|(k, _)| k.trim().eq_ignore_ascii_case(name))
            .map(|(_, v)| v.trim().trim_matches('"').to_string())
    })
}

fn part(bytes: &[u8], lang: &str, depth: usize) -> String {
    let (head, body) = halves(bytes);
    let kind = field(&head, "content-type").unwrap_or_else(|| "text/plain".into());
    let what = kind
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_lowercase();
    if what.starts_with("multipart/") && depth < 5 {
        let Some(mark) = param(&kind, "boundary")
            .filter(|b| !b.is_empty())
            .map(|b| format!("--{b}").into_bytes())
        else {
            return String::new();
        };
        let mut starts: Vec<usize> = (0..body.len())
            .filter(|i| body[*i..].starts_with(&mark) && (*i == 0 || body[*i - 1] == b'\n'))
            .collect();
        starts.push(body.len());
        let parts = starts
            .windows(2)
            .map(|w| &body[(w[0] + mark.len()).min(w[1])..w[1]])
            .filter(|p| !p.starts_with(b"--"));
        let parts = parts.map(|p| {
            part(
                p.strip_prefix(b"\r\n")
                    .or(p.strip_prefix(b"\n"))
                    .unwrap_or(p),
                lang,
                depth + 1,
            )
        });
        let mut parts = parts.filter(|t| !t.trim().is_empty());
        // The alternatives say the same thing; the first is the plainest.
        return if what == "multipart/alternative" {
            parts.next().unwrap_or_default()
        } else {
            parts.collect::<Vec<_>>().join("\n\n")
        };
    }
    let attached = field(&head, "content-disposition")
        .is_some_and(|d| d.to_lowercase().starts_with("attachment"));
    if attached || !what.starts_with("text/") {
        return String::new();
    }
    let coding = field(&head, "content-transfer-encoding")
        .unwrap_or_default()
        .to_lowercase();
    let raw = match coding.trim() {
        "base64" => unbase(body),
        "quoted-printable" => unquote(body),
        _ => body.to_vec(),
    };
    let text = charset(&param(&kind, "charset").unwrap_or_default(), &raw, lang);
    if what == "text/html" {
        untag(&text)
    } else {
        text
    }
}

// ---------- dates ----------

/// Whether day and month could be told apart. `Either` holds the day-first reading.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Order {
    Sure,
    DayFirst,
    MonthFirst,
    Either,
}

/// A date as written, with what was not written left out. `at..end` is its place in the text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Found {
    pub at: usize,
    pub end: usize,
    pub y: Option<i32>,
    pub m: Option<u32>,
    pub d: Option<u32>,
    pub order: Order,
}

impl Found {
    /// Day and month, and whether they were a guess. `day_first` is how the rest of the text writes them.
    pub fn parts(&self, day_first: Option<bool>) -> (Option<u32>, Option<u32>, bool) {
        match (self.order, day_first) {
            (Order::Either, Some(false)) => (self.d, self.m, false),
            (Order::Either, first) => (self.m, self.d, first.is_none() && self.m != self.d),
            _ => (self.m, self.d, false),
        }
    }

    pub fn date(&self, day_first: Option<bool>) -> Option<(NaiveDate, bool)> {
        let (m, d, guess) = self.parts(day_first);
        Some((NaiveDate::from_ymd_opt(self.y?, m?, d?)?, guess))
    }

    /// Every full date this can stand for.
    pub fn readings(&self) -> impl Iterator<Item = NaiveDate> {
        [Some(true), Some(false)]
            .into_iter()
            .filter_map(|f| self.date(f))
            .map(|(d, _)| d)
    }

    /// The date with what is missing taken from the first day it can be on or after `from`.
    pub fn after(&self, from: NaiveDate, day_first: Option<bool>) -> Option<(NaiveDate, bool)> {
        if self.y.is_some() && self.m.is_some() && self.d.is_some() {
            return self.date(day_first);
        }
        let (m, d, _) = self.parts(day_first);
        let d = d?;
        let fits = |day: &NaiveDate| {
            day.day() == d
                && m.is_none_or(|m| day.month() == m)
                && self.y.is_none_or(|y| day.year() == y)
        };
        // Eight years reach the next 29 February in any case.
        (0..=366 * 8)
            .filter_map(|n| from.checked_add_days(Days::new(n)))
            .find(fits)
            .map(|day| (day, true))
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(u32, usize),
    Word(String),
    /// 년, 월, 일 after a number: `y`, `m`, `d`.
    Mark(char),
    Sep(char),
}

struct Piece {
    tok: Tok,
    at: usize,
    end: usize,
    gap: bool,
}

fn digit(c: char) -> Option<u32> {
    let c = if ('０'..='９').contains(&c) {
        char::from_u32(c as u32 - '０' as u32 + '0' as u32)?
    } else {
        c
    };
    c.to_digit(10)
}

fn tokens(text: &str) -> Vec<Piece> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let place = |i: usize| chars.get(i).map_or(text.len(), |c| c.0);
    let (mut out, mut i, mut gap): (Vec<Piece>, usize, bool) = (vec![], 0, false);
    while let Some(&(at, c)) = chars.get(i) {
        let start = i;
        let tok = if digit(c).is_some() {
            let mut n = 0u32;
            while let Some(d) = chars.get(i).and_then(|c| digit(c.1)) {
                n = n.saturating_mul(10).saturating_add(d);
                i += 1;
            }
            Tok::Num(n, i - start)
        } else if c.is_alphabetic() {
            let mark = match c {
                '년' | '年' => Some('y'),
                '월' | '月' => Some('m'),
                '일' | '日' => Some('d'),
                _ => None,
            };
            let after_number = matches!(
                out.last(),
                Some(Piece {
                    tok: Tok::Num(..),
                    ..
                })
            );
            let ends = !chars.get(i + 1).is_some_and(|c| c.1.is_alphabetic());
            if let Some(m) = mark.filter(|_| after_number && (!gap || ends)) {
                i += 1;
                Tok::Mark(m)
            } else {
                let latin = |c: char| (c as u32) < 0x250;
                while chars
                    .get(i)
                    .is_some_and(|x| x.1.is_alphabetic() && latin(x.1) == latin(c))
                {
                    i += 1;
                }
                Tok::Word(
                    chars[start..i]
                        .iter()
                        .flat_map(|c| c.1.to_lowercase())
                        .collect(),
                )
            }
        } else {
            i += 1;
            if c.is_whitespace() && c != '\n' {
                gap = true;
                continue;
            }
            Tok::Sep(match c {
                '／' => '/',
                '－' | '‐' | '‑' | '–' | '—' | '−' => '-',
                '．' => '.',
                '～' | '〜' | '∼' => '~',
                c => c,
            })
        };
        out.push(Piece {
            tok,
            at,
            end: place(i),
            gap,
        });
        gap = false;
    }
    out
}

const MONTHS: [&[&str]; 12] = [
    &[
        "jan", "january", "ene", "enero", "janv", "janvier", "janeiro",
    ],
    &[
        "feb",
        "february",
        "febrero",
        "fev",
        "fév",
        "févr",
        "février",
        "fevrier",
        "fevereiro",
    ],
    &["mar", "march", "marzo", "mars", "março", "marco"],
    &["apr", "april", "abr", "abril", "avr", "avril"],
    &["may", "mayo", "mai", "maio"],
    &["jun", "june", "junio", "juin", "junho"],
    &["jul", "july", "julio", "juil", "juillet", "julho"],
    &["aug", "august", "ago", "agosto", "août", "aout"],
    &[
        "sep",
        "sept",
        "september",
        "septiembre",
        "septembre",
        "set",
        "setembro",
    ],
    &[
        "oct", "october", "octubre", "octobre", "out", "outubro", "okt",
    ],
    &["nov", "november", "noviembre", "novembre", "novembro"],
    &[
        "dec",
        "december",
        "dic",
        "diciembre",
        "déc",
        "décembre",
        "decembre",
        "dez",
        "dezembro",
    ],
];

const LABELS: [&str; 7] = ["eta", "etb", "etd", "ets", "etc", "ata", "atd"];
/// What after `30일` makes it a length or a limit and not a day.
const NOT_DAY: [&str; 11] = [
    "간", "間", "동안", "이내", "이상", "이하", "전", "후", "前", "後", "뒤",
];

struct Scan<'a> {
    p: &'a [Piece],
    /// Also takes days that no calendar has.
    loose: bool,
}

type Hit = (usize, Vec<Found>);

impl Scan<'_> {
    fn num(&self, i: usize) -> Option<(u32, usize)> {
        match self.p.get(i)?.tok {
            Tok::Num(n, len) => Some((n, len)),
            _ => None,
        }
    }

    fn sep(&self, i: usize) -> Option<char> {
        match self.p.get(i)?.tok {
            Tok::Sep(c) => Some(c),
            _ => None,
        }
    }

    fn word(&self, i: usize) -> Option<&str> {
        match &self.p.get(i)?.tok {
            Tok::Word(w) => Some(w),
            _ => None,
        }
    }

    fn mark(&self, i: usize, c: char) -> bool {
        matches!(self.p.get(i), Some(Piece { tok: Tok::Mark(m), .. }) if *m == c)
    }

    fn glued(&self, i: usize) -> bool {
        self.p.get(i).is_some_and(|p| !p.gap)
    }

    fn day(&self, i: usize) -> Option<u32> {
        self.num(i)
            .filter(|(n, len)| *len <= 2 && (1..=31).contains(n))
            .map(|x| x.0)
    }

    fn month(&self, i: usize) -> Option<u32> {
        self.num(i)
            .filter(|(n, len)| *len <= 2 && (1..=12).contains(n))
            .map(|x| x.0)
    }

    fn long_year(&self, i: usize) -> Option<i32> {
        // `2000 LT` is a time.
        let clock = self
            .word(i + 1)
            .is_some_and(|w| ["lt", "hrs", "hr", "h", "utc", "z", "local"].contains(&w));
        self.num(i)
            .filter(|(n, len)| *len == 4 && (1950..2150).contains(n) && !clock)
            .map(|x| x.0 as i32)
    }

    fn name(&self, i: usize) -> Option<u32> {
        let w = self.word(i)?;
        MONTHS
            .iter()
            .position(|m| m.contains(&w))
            .map(|n| n as u32 + 1)
    }

    /// The part of a longer number such as `EX-12-04-27`, which only looks like a date.
    fn inside_number(&self, i: usize) -> bool {
        if i == 0 || !self.glued(i) {
            return false;
        }
        let before = |j: usize| {
            self.glued(j)
                && j > 0
                && matches!(self.p[j - 1].tok, Tok::Num(..) | Tok::Word(_))
                && !self.word(j - 1).is_some_and(|w| LABELS.contains(&w))
        };
        match &self.p[i - 1].tok {
            Tok::Num(..) => true,
            Tok::Word(w) => {
                w.chars().all(|c| (c as u32) < 0x250)
                    && !LABELS.contains(&w.as_str())
                    && w != "t"
                    && self.name(i - 1).is_none()
            }
            Tok::Sep('-' | '/' | '.') => before(i - 1),
            _ => false,
        }
    }

    fn runs_on(&self, i: usize, same: char) -> bool {
        self.sep(i) == Some(same)
            && same != '.'
            && self.glued(i)
            && self.glued(i + 1)
            && self.num(i + 1).is_some()
    }

    fn found(
        &self,
        from: usize,
        to: usize,
        y: Option<i32>,
        m: Option<u32>,
        d: Option<u32>,
        order: Order,
    ) -> Option<Found> {
        if let (Some(m), Some(d), false) = (m, d, self.loose) {
            NaiveDate::from_ymd_opt(y.unwrap_or(2024), m, d)?;
        }
        Some(Found {
            at: self.p[from].at,
            end: self.p[to - 1].end,
            y,
            m,
            d,
            order,
        })
    }

    /// `~ 16` after a full date.
    fn bare_end(&self, i: usize) -> Option<Hit> {
        let c = self.sep(i)?;
        let joined = c == '~'
            || (c == '-' && !(self.glued(i) && self.glued(i + 1)))
            || (c == '/' && self.glued(i) && self.glued(i + 1));
        let d = self.day(i + 1).filter(|_| joined)?;
        let goes_on = matches!(
            self.p.get(i + 2).map(|p| &p.tok),
            Some(Tok::Mark(_) | Tok::Sep('/' | '-' | '.' | ':'))
        ) || self.name(i + 2).is_some();
        (!goes_on)
            .then(|| {
                Some((
                    i + 2,
                    vec![self.found(i + 1, i + 2, None, None, Some(d), Order::Sure)?],
                ))
            })
            .flatten()
    }

    /// `-3/3` after `2027/3/1`: month and day in the order of the date before, which gives the year.
    fn short_end(&self, i: usize, start: &Found) -> Option<Hit> {
        self.long_year(i.checked_sub(5)?)?;
        let c = self.sep(i - 2).filter(|c| "-/.".contains(*c))?;
        let joined = matches!(self.sep(i), Some('~')) || (self.sep(i) == Some('-') && c != '-');
        let loose = self.sep(i) == Some('-') && !self.glued(i + 1);
        let m = self.month(i + 1).filter(|_| joined || loose)?;
        let d = self
            .day(i + 3)
            .filter(|_| self.sep(i + 2) == Some(c) && !self.runs_on(i + 4, c))?;
        let next = (Some(m), Some(d)) < (start.m, start.d);
        let y = start.y? + i32::from(next);
        let f = self.found(i + 1, i + 4, Some(y), Some(m), Some(d), Order::Sure)?;
        Some((i + 4, vec![f]))
    }

    /// A year right after day and month, and the place behind it.
    fn year_after(&self, i: usize) -> (Option<i32>, usize) {
        let mut j = i;
        let mut parted = false;
        while matches!(self.sep(j), Some('.' | ',' | '-' | '/' | '\'' | '’'))
            || matches!(self.word(j), Some("de" | "of" | "del"))
        {
            parted |=
                matches!(self.sep(j), Some('-' | '/' | '\'' | '’')) && self.num(j + 1).is_some();
            j += 1;
            if j > i + 2 {
                return (None, i);
            }
        }
        if let Some(y) = self.long_year(j) {
            return (Some(y), j + 1);
        }
        let more = matches!(self.sep(j + 1), Some(':' | '/' | '-' | '~'))
            || self
                .word(j + 1)
                .is_some_and(|w| ["h", "hr", "hrs", "lt", "시", "am", "pm"].contains(&w))
            || self.name(j + 1).is_some();
        match self.num(j) {
            Some((n, 2)) if !more && (parted || (j == i && n >= 20 && self.p[j].gap)) => {
                (Some(2000 + n as i32), j + 1)
            }
            _ => (None, i),
        }
    }

    fn at(&self, i: usize) -> Option<Hit> {
        let one = |to: usize, f: Option<Found>| f.map(|f| (to, vec![f]));
        if let Some(m) = self.name(i) {
            return self.month_first(i, m);
        }
        let (n, len) = self.num(i)?;
        if self.inside_number(i) {
            return None;
        }
        // 2029년 6월 15일, 令和11年6月15日
        if self.mark(i + 1, 'y') {
            let era = if i > 0 {
                self.word(i - 1).map_or(0, |w| {
                    if w.ends_with("令和") {
                        2018
                    } else if w.ends_with("平成") {
                        1988
                    } else {
                        0
                    }
                })
            } else {
                0
            };
            let y = if era > 0 {
                era + n as i32
            } else if len == 2 {
                2000 + n as i32
            } else {
                self.long_year(i)?
            };
            let m = self.month(i + 2).filter(|_| self.mark(i + 3, 'm'))?;
            return match self.day(i + 4) {
                Some(d) => one(
                    i + 5 + usize::from(self.mark(i + 5, 'd')),
                    self.found(
                        i,
                        i + 5 + usize::from(self.mark(i + 5, 'd')),
                        Some(y),
                        Some(m),
                        Some(d),
                        Order::Sure,
                    ),
                ),
                None => one(
                    i + 4,
                    self.found(i, i + 4, Some(y), Some(m), None, Order::Sure),
                ),
            };
        }
        if self.mark(i + 1, 'm') {
            let m = self.month(i)?;
            return match self.day(i + 2).filter(|_| self.mark(i + 3, 'd')) {
                Some(d) => one(
                    i + 4,
                    self.found(i, i + 4, None, Some(m), Some(d), Order::Sure),
                ),
                None => one(
                    i + 2,
                    self.found(i, i + 2, None, Some(m), None, Order::Sure),
                ),
            };
        }
        if self.mark(i + 1, 'd') {
            let length = self
                .word(i + 2)
                .is_some_and(|w| NOT_DAY.iter().any(|x| w.starts_with(x)));
            return if length {
                None
            } else {
                one(
                    i + 2,
                    self.found(i, i + 2, None, None, Some(self.day(i)?), Order::Sure),
                )
            };
        }
        // 2029-06-15, 2029. 6. 15., 2029-JUN-15, 2029 June 15
        if let Some(y) = self.long_year(i) {
            let c = self.sep(i + 1).filter(|c| "-/.".contains(*c));
            let j = i + 1 + usize::from(c.is_some());
            if let Some(m) = self.name(j) {
                let k = j + 1 + usize::from(self.sep(j + 1).is_some_and(|c| "-/.".contains(c)));
                return one(
                    k + 1,
                    self.found(i, k + 1, Some(y), Some(m), Some(self.day(k)?), Order::Sure),
                );
            }
            let c = c?;
            let (m, d) = (
                self.month(j)?,
                self.day(j + 2).filter(|_| self.sep(j + 1) == Some(c)),
            );
            let d = d?;
            return if self.runs_on(j + 3, c) && c == '-' {
                None
            } else {
                one(
                    j + 3,
                    self.found(i, j + 3, Some(y), Some(m), Some(d), Order::Sure),
                )
            };
        }
        // 20290615
        if len == 8 {
            let (y, m, d) = ((n / 10000) as i32, n / 100 % 100, n % 100);
            let alone = !matches!(self.sep(i + 1), Some('-' | '/')) || !self.glued(i + 1);
            return if (1950..2150).contains(&y) && (1..=12).contains(&m) && d > 0 && alone {
                one(
                    i + 1,
                    self.found(i, i + 1, Some(y), Some(m), Some(d), Order::Sure),
                )
            } else {
                None
            };
        }
        if len > 2 {
            return None;
        }
        self.day_name(i).or_else(|| self.numbers(i))
    }

    /// `15 June 2029`, `15-JUN-29`, `15 de junio de 2029`, `14-16 Jan 2027`.
    fn day_name(&self, i: usize) -> Option<Hit> {
        let d = self.day(i)?;
        let mut j = i + 1;
        let mut end = None;
        let range = matches!(self.sep(j), Some('-' | '~' | '/' | '&'))
            || matches!(
                self.word(j),
                Some("to" | "and" | "al" | "au" | "a" | "y" | "et" | "e")
            );
        if let Some(d2) = self.day(j + 1).filter(|_| range) {
            end = Some((j + 1, d2));
            j += 2;
        }
        while matches!(self.sep(j), Some('.' | '-' | '/' | ',' | 'º' | '°'))
            || matches!(
                self.word(j),
                Some("st" | "nd" | "rd" | "th" | "er" | "º" | "de" | "of" | "ª")
            )
        {
            j += 1;
            if j > i + 6 {
                return None;
            }
        }
        let m = self.name(j)?;
        let (y, to) = self.year_after(j + 1);
        let mut all = vec![self.found(
            i,
            end.map_or(to, |_| i + 1),
            y,
            Some(m),
            Some(d),
            Order::Sure,
        )?];
        if let Some((at, d2)) = end {
            all.push(self.found(at, to, y, Some(m), Some(d2), Order::Sure)?);
        }
        Some((to, all))
    }

    /// `JUN 15, 2029`, `Jan 14-16, 2027`, `March 2027`.
    fn month_first(&self, i: usize, m: u32) -> Option<Hit> {
        let mut j = i + 1;
        while matches!(self.sep(j), Some('.' | '-' | '/')) && j < i + 3 {
            j += 1;
        }
        let long = self.long_year(j).or_else(|| {
            self.word(j)
                .filter(|w| *w == "de")
                .and_then(|_| self.long_year(j + 1))
        });
        if let Some(y) = long {
            let to = j + 1 + usize::from(self.long_year(j).is_none());
            return self
                .found(i, to, Some(y), Some(m), None, Order::Sure)
                .map(|f| (to, vec![f]));
        }
        let d = self.day(j)?;
        if self.sep(j + 1) == Some(':')
            || self
                .word(j + 1)
                .is_some_and(|w| ["h", "hrs", "am", "pm"].contains(&w))
        {
            return None;
        }
        let mut k = j + 1;
        if matches!(self.word(k), Some("st" | "nd" | "rd" | "th")) {
            k += 1;
        }
        let end = match (self.sep(k), self.day(k + 1)) {
            (Some('-' | '~' | '&'), Some(d2))
                if self.name(k + 2).is_none() && !matches!(self.sep(k + 2), Some(':')) =>
            {
                Some((k + 1, d2))
            }
            _ => None,
        };
        let (y, to) = self.year_after(end.map_or(k, |e| e.0 + 1));
        let mut all =
            vec![self.found(i, end.map_or(to, |_| k), y, Some(m), Some(d), Order::Sure)?];
        if let Some((at, d2)) = end {
            all.push(self.found(at, to, y, Some(m), Some(d2), Order::Sure)?);
        }
        Some((to, all))
    }

    /// `15/06/2029`, `15.06.29`, `29-06-15`, `1/14`.
    fn numbers(&self, i: usize) -> Option<Hit> {
        let c = self.sep(i + 1).filter(|c| "-/.".contains(*c))?;
        let ((a, _), (b, _)) = (self.num(i)?, self.num(i + 2).filter(|x| x.1 <= 2)?);
        if self.sep(i + 3) == Some(c) && self.num(i + 4).is_some_and(|x| x.1 == 2 || x.1 == 4) {
            if self.runs_on(i + 5, c) {
                return None;
            }
            if a > 31 {
                let f = self.found(
                    i,
                    i + 5,
                    Some(2000 + a as i32),
                    Some(self.month(i + 2)?),
                    Some(self.day(i + 4)?),
                    Order::Sure,
                )?;
                return Some((i + 5, vec![f]));
            }
            let y = self.long_year(i + 4).or_else(|| {
                self.num(i + 4)
                    .filter(|x| x.1 == 2)
                    .map(|x| 2000 + x.0 as i32)
            })?;
            return self.pair(i, i + 5, Some(y), a, b);
        }
        // Without a year only a slash makes a date: `1.14` is a number.
        if c != '/' || !self.glued(i + 1) || !self.glued(i + 2) || self.runs_on(i + 3, '/') {
            return None;
        }
        self.pair(i, i + 3, None, a, b)
    }

    fn pair(&self, from: usize, to: usize, y: Option<i32>, a: u32, b: u32) -> Option<Hit> {
        let (d, m, order) = match (a, b) {
            (0, _) | (_, 0) => return None,
            (13.., 1..=12) => (a, b, Order::DayFirst),
            (1..=12, 13..) => (b, a, Order::MonthFirst),
            (1..=12, 1..=12) => (a, b, Order::Either),
            _ => return None,
        };
        Some((to, vec![self.found(from, to, y, Some(m), Some(d), order)?]))
    }
}

/// Every date in the text, in the order they stand.
pub fn dates(text: &str) -> Vec<Found> {
    scan(text, false)
}

/// Whether something is written like a day but is none: `31 Feb 2028`.
pub fn no_day(text: &str) -> bool {
    scan(text, true)
        .iter()
        .any(|f| matches!((f.y, f.m, f.d), (y, Some(m), Some(d)) if NaiveDate::from_ymd_opt(y.unwrap_or(2024), m, d).is_none()))
}

fn scan(text: &str, loose: bool) -> Vec<Found> {
    let p = tokens(text);
    let scan = Scan { p: &p, loose };
    let (mut out, mut i): (Vec<Found>, usize) = (vec![], 0);
    while i < p.len() {
        let hit = scan.at(i);
        match hit {
            Some((to, all)) => {
                let last = all
                    .last()
                    .copied()
                    .filter(|f| f.m.is_some() && f.d.is_some());
                out.extend(all);
                i = to.max(i + 1);
                let end = last.and_then(|f| scan.short_end(i, &f).or_else(|| scan.bare_end(i)));
                if let Some((to, all)) = end {
                    out.extend(all);
                    i = to;
                }
            }
            None => i += 1,
        }
    }
    // `14 Jan - 16 Jan 2027`: the year at the end is for both.
    for i in (1..out.len()).rev() {
        let (a, b) = (out[i - 1], out[i]);
        let between = text[a.end..b.at].trim().to_lowercase();
        let joined = [
            "-", "–", "~", "～", "to", "/", "/etd", "/ etd", "etd", "al", "au", "a", "부터",
        ]
        .contains(&between.trim_end_matches(':').trim());
        if let (None, Some(am), Some(_), Some(y), Some(bm), true) =
            (a.y, a.m, a.d, b.y, b.m, joined)
        {
            out[i - 1].y = Some(if am > bm { y - 1 } else { y });
        }
    }
    out
}

/// How this text writes day and month, from the dates that can only be read one way.
pub fn day_first(text: &str) -> Option<bool> {
    let all = dates(text);
    let has = |o: Order| all.iter().any(|f| f.order == o);
    match (has(Order::DayFirst), has(Order::MonthFirst)) {
        (true, false) => Some(true),
        (false, true) => Some(false),
        _ => None,
    }
}

/// `30` or `ETA 30`: a day alone, where a day is asked for.
pub fn bare_day(text: &str) -> Option<Found> {
    let p = tokens(text);
    let mut nums = p.iter().filter(|p| matches!(p.tok, Tok::Num(..)));
    let first = nums.next()?;
    let time = nums.next().is_some();
    let scan = Scan {
        p: &p,
        loose: false,
    };
    let i = p.iter().position(|x| x.at == first.at)?;
    if (time && scan.sep(i + 1).is_some_and(|c| c != ','))
        || scan
            .word(i + 1)
            .is_some_and(|w| ["am", "pm", "시", "時", "点"].contains(&w))
    {
        return None;
    }
    Some(Found {
        at: first.at,
        end: first.end,
        y: None,
        m: None,
        d: Some(scan.day(i)?),
        order: Order::Sure,
    })
}

/// `2일간`, `for 2 days`: how many days.
pub fn lasting(text: &str) -> Option<i64> {
    let p = tokens(text);
    let scan = Scan {
        p: &p,
        loose: false,
    };
    (0..p.len()).find_map(|i| {
        let (n, _) = scan.num(i).filter(|x| (1..=90).contains(&x.0))?;
        let days = scan.mark(i + 1, 'd')
            && scan
                .word(i + 2)
                .is_some_and(|w| ["간", "間", "동안"].iter().any(|x| w.starts_with(x)));
        let words = scan.word(i + 1).is_some_and(|w| {
            ["day", "days", "día", "días", "dias", "dia", "jour", "jours"].contains(&w)
                || w.starts_with('天')
        });
        (days || words).then_some(n as i64)
    })
}

/// The first time of day as `HH:MM`, and whether a time was there that cannot be told (`3시`).
pub fn clock(text: &str) -> (Option<String>, bool) {
    const AM: [&str; 5] = ["am", "오전", "午前", "上午", "a"];
    const PM: [&str; 5] = ["pm", "오후", "午後", "下午", "p"];
    let p = tokens(text);
    let scan = Scan {
        p: &p,
        loose: false,
    };
    let mut unsure = false;
    for i in 0..p.len() {
        let Some((h, len)) = scan.num(i).filter(|x| x.1 <= 2 || x.1 == 4) else {
            continue;
        };
        if scan.inside_number(i) || (i > 0 && scan.sep(i - 1) == Some(':') && scan.glued(i)) {
            continue;
        }
        let unit = |j: usize| {
            scan.word(j)
                .is_some_and(|w| ["시", "時", "点"].iter().any(|x| w.starts_with(x)))
        };
        let two = |j: usize| scan.num(j).filter(|x| x.1 == 2 && x.0 < 60).map(|x| x.0);
        // How it is written: 24-hour, an hour that may be either half of the day, or a bare number.
        #[derive(PartialEq)]
        enum Form {
            Full,
            Hour,
            Bare,
        }
        let (h, m, to, form) = if len == 4 {
            let hours = scan
                .word(i + 1)
                .is_some_and(|w| ["lt", "hrs", "hr", "h", "utc", "z", "local"].contains(&w));
            if !hours || h / 100 > 23 || h % 100 > 59 {
                continue;
            }
            (h / 100, h % 100, i + 1, Form::Full)
        } else if let (Some(':'), Some(m)) = (scan.sep(i + 1), two(i + 2)) {
            (h, m, i + 3, if len == 2 { Form::Full } else { Form::Hour })
        } else if unit(i + 1) {
            let half = scan.word(i + 2) == Some("반")
                || scan.word(i + 1).is_some_and(|w| w.ends_with('半'));
            let m = scan
                .num(i + 2)
                .filter(|x| {
                    x.0 < 60
                        && scan
                            .word(i + 3)
                            .is_some_and(|w| w.starts_with(['분', '分']))
                })
                .map(|x| x.0);
            (h, m.unwrap_or(if half { 30 } else { 0 }), i + 2, Form::Hour)
        } else {
            (h, 0, i + 1, Form::Bare)
        };
        // `p.m.` comes as `p`, `.`, `m`.
        let after = scan.word(to).filter(|w| {
            w.len() > 1 || (scan.sep(to + 1) == Some('.') && scan.word(to + 2) == Some("m"))
        });
        let before = if i > 0 { scan.word(i - 1) } else { None };
        let is = |list: [&str; 5]| {
            after.is_some_and(|w| list.contains(&w))
                || before.is_some_and(|w| list.iter().any(|x| x.len() > 2 && w.ends_with(x)))
        };
        let h = match (is(AM), is(PM)) {
            (true, _) if (1..=12).contains(&h) => h % 12,
            (_, true) if (1..=12).contains(&h) => h % 12 + 12,
            _ if h > 23 || form == Form::Bare => continue,
            _ if form == Form::Full || h > 12 => h,
            _ => {
                unsure = true;
                continue;
            }
        };
        return (Some(format!("{h:02}:{m:02}")), false);
    }
    (None, unsure)
}
