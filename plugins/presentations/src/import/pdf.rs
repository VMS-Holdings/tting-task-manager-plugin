//! The words of a PDF. It holds letters at places, so lines and paragraphs are put back together here.
use flate2::read::ZlibDecoder;
use pdf_extract::content::{Content, Operation};
use pdf_extract::{ColorSpace, Dictionary, Document, MediaBox, Object, ObjectId, OutputDev, OutputError, Path, PathOp, Stream, Transform, decode_text_string, output_doc_page};
use plugin_kit::rpc::{Out, user};
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use unicode_normalization::UnicodeNormalization;

/// What one packed stream, and all of them, may unpack to.
const STREAM_MAX: u64 = 64 * 1024 * 1024;
const STREAMS_MAX: u64 = 400 * 1024 * 1024;

pub fn read(bytes: &[u8], quit: &AtomicBool) -> Out<String> {
    if bursts(bytes, quit) {
        return Err(user("error.file_size"));
    }
    let load = Document::load_mem(bytes);
    let locked = matches!(&load, Err(pdf_extract::Error::Decryption(_) | pdf_extract::Error::InvalidPassword));
    let mut doc = load.map_err(|_| user(if locked { "error.file_locked" } else { "error.file_broken" }))?;
    if doc.is_encrypted() && doc.decrypt("").is_err() {
        return Err(user("error.file_locked"));
    }
    let numbers = doc.get_pages();
    if numbers.is_empty() {
        return Err(user("error.file_broken"));
    }
    spell_out_widths(&mut doc);
    let mut pages = vec![];
    for n in numbers.into_keys() {
        if quit.load(Ordering::Relaxed) {
            break;
        }
        // A page the reader stumbles on keeps the words it had until then.
        let mut page = Page { meant: tell_meant(&mut doc, n), ..Page::default() };
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = output_doc_page(&doc, &mut page, n);
        }));
        page.end();
        pages.push(page.lines);
    }
    let text = whole(&join(pages));
    if text.chars().filter(|c| c.is_alphanumeric()).count() < 10 { Err(user("error.file_scan")) } else { Ok(text) }
}

/// Letters a file spells in parts or with look-alikes, such as `ﬁ`, the way people type them.
fn whole(text: &str) -> String {
    let looks = |c: char| matches!(c, '\u{fb00}'..='\u{fb06}' | '\u{2e80}'..='\u{2fdf}');
    text.chars().flat_map(|c| if looks(c) { c.nfkc().collect::<Vec<_>>() } else { vec![c] }).nfc().collect()
}

/// Whether a packed stream would fill the memory: the reader itself has no limit. Pictures are never unpacked.
fn bursts(bytes: &[u8], quit: &AtomicBool) -> bool {
    let (mut all, mut at) = (0, 0);
    while let Some(i) = seek(&bytes[at..], b"stream") {
        let start = at + i;
        at = start + 6;
        if bytes[..start].ends_with(b"end") || quit.load(Ordering::Relaxed) {
            continue;
        }
        let data = &bytes[at + bytes[at..].iter().take(2).take_while(|b| matches!(b, b'\r' | b'\n')).count()..];
        let before = &bytes[start.saturating_sub(600)..start];
        let own = &before[before.windows(4).rposition(|w| w == b" obj").unwrap_or(0)..];
        if data.first().is_none_or(|b| b & 15 != 8) || seek(own, b"/Image").is_some() {
            continue;
        }
        let mut stream = ZlibDecoder::new(data).take(STREAM_MAX + 1);
        let mut room = [0; 16384];
        let mut size = 0;
        while let Ok(n @ 1..) = stream.read(&mut room) {
            size += n as u64;
        }
        all += size;
        if size > STREAM_MAX || all > STREAMS_MAX {
            return true;
        }
        // Its own bytes may hold the word too.
        at += (stream.into_inner().total_in() as usize).min(bytes.len() - at);
    }
    false
}

fn seek(bytes: &[u8], word: &[u8]) -> Option<usize> {
    bytes.windows(word.len()).position(|w| w == word)
}

/// The reader takes `first last width` of a font's widths for something else, and every letter lands on the one before.
/// `first [width …]` says the same and is read right.
fn spell_out_widths(doc: &mut Document) {
    let widths = |d: &Dictionary| -> Option<Vec<Object>> { d.get(b"W").ok().and_then(|w| doc.dereference(w).ok()).and_then(|(_, w)| w.as_array().ok()).cloned() };
    let spelled = |w: Vec<Object>| {
        let (mut out, mut i) = (vec![], 0);
        while i + 1 < w.len() {
            match (&w[i], &w[i + 1], w.get(i + 2)) {
                (first, list, _) if doc.dereference(list).is_ok_and(|(_, l)| l.as_array().is_ok()) => {
                    out.extend([first.clone(), doc.dereference(list).map_or(Object::Null, |(_, l)| l.clone())]);
                    i += 2;
                }
                (Object::Integer(a), Object::Integer(b), Some(width)) => {
                    let n = b.saturating_sub(*a).saturating_add(1).clamp(0, 65536) as usize;
                    out.extend([Object::Integer(*a), Object::Array(vec![width.clone(); n])]);
                    i += 3;
                }
                _ => break,
            }
        }
        out
    };
    let fixed: Vec<_> = doc.objects.iter().filter_map(|(id, o)| Some((*id, spelled(widths(o.as_dict().ok()?)?)))).collect();
    for (id, w) in fixed {
        if let Some(d) = doc.objects.get_mut(&id).and_then(|o| o.as_dict_mut().ok()) {
            d.set("W", w);
        }
    }
}

/// Where a line is drawn that only `tell_meant` puts on a page.
const SIGN: f64 = -987_654.0;

/// Some letters are drawn with a shape of another one, and the file says beside them what is meant. The reader drops that, so a line
/// at a place no page has is drawn before and after, which the reader does pass on. Returns what is meant, by the number of the line.
fn tell_meant(doc: &mut Document, page: u32) -> Vec<String> {
    let found = || -> Option<(ObjectId, Content, Vec<String>)> {
        let id = *doc.get_pages().get(&page)?;
        let bytes = doc.get_page_content(id).ok()?;
        seek(&bytes, b"/ActualText")?;
        let content = Content::decode(&bytes).ok()?;
        let (mut out, mut meant, mut open) = (vec![], vec![], vec![]);
        let sign = |n: usize| [Operation::new("m", vec![Object::Real(SIGN as f32), Object::Integer(n as i64)]), Operation::new("S", vec![])];
        for op in content.operations {
            match op.operator.as_str() {
                "BDC" | "BMC" => {
                    let text = op.operands.get(1).and_then(|o| o.as_dict().ok()).and_then(|d| d.get(b"ActualText").ok()).and_then(|t| decode_text_string(t).ok());
                    open.push(text.is_some());
                    if let Some(t) = text {
                        meant.push(t);
                        out.extend(sign(meant.len()));
                    }
                    out.push(op);
                }
                "EMC" => {
                    out.push(op);
                    if open.pop() == Some(true) {
                        out.extend(sign(0));
                    }
                }
                _ => out.push(op),
            }
        }
        (!meant.is_empty()).then_some((id, Content { operations: out }, meant))
    };
    let Some((id, content, meant)) = found() else { return vec![] };
    let Ok(bytes) = content.encode() else { return vec![] };
    let stream = doc.add_object(Stream::new(Dictionary::new(), bytes));
    match doc.get_object_mut(id).and_then(|p| p.as_dict_mut()) {
        Ok(p) => p.set("Contents", Object::Reference(stream)),
        Err(_) => return vec![],
    }
    meant
}

/// Letters that follow each other without a gap.
struct Piece {
    x: f64,
    end: f64,
    text: String,
}

#[derive(Debug, Clone, Default)]
pub struct Line {
    pub x: f64,
    pub end: f64,
    pub y: f64,
    pub size: f64,
    pub text: String,
}

/// Puts the letters of a page back into lines, in the order the page has them: columns stay apart.
#[derive(Default)]
struct Page {
    lines: Vec<Line>,
    pieces: Vec<Piece>,
    y: f64,
    size: f64,
    meant: Vec<String>,
    /// What the shapes that come now mean. Empty after the first one, which stands for all.
    now: Option<String>,
}

impl Page {
    fn end(&mut self) {
        self.pieces.sort_by(|a, b| a.x.total_cmp(&b.x));
        let mut line = Line { y: self.y, size: self.size, ..Line::default() };
        for p in self.pieces.drain(..) {
            if line.text.is_empty() {
                line.x = p.x;
            } else if p.x - line.end > self.size * 2.0 {
                line.text.push('\t');
            } else if !line.text.ends_with(' ') && !p.text.starts_with(' ') {
                line.text.push(' ');
            }
            line.text.push_str(&p.text);
            if !p.text.trim().is_empty() {
                line.end = p.end;
            }
        }
        if !line.text.trim().is_empty() {
            self.lines.push(line);
        }
    }
}

impl OutputDev for Page {
    fn begin_page(&mut self, _: u32, _: &MediaBox, _: Option<(f64, f64, f64, f64)>) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_page(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn output_character(&mut self, at: &Transform, width: f64, _: f64, font_size: f64, c: &str) -> Result<(), OutputError> {
        let size = (at.m22 * font_size).abs().max(1.0);
        let (x, y, end) = (at.m31, at.m32, at.m31 + width * (at.m11 * font_size).abs());
        if !self.pieces.is_empty() && (y - self.y).abs() > size.max(self.size) * 0.5 {
            self.end();
        }
        if self.pieces.is_empty() {
            (self.y, self.size) = (y, size);
        }
        let told = self.now.as_mut().map(std::mem::take);
        // A letter without a shape is a space that a browser printed.
        let c = told.as_deref().unwrap_or(if c.chars().all(char::is_control) { " " } else { c });
        match self.pieces.last_mut() {
            Some(p) if (x - p.end).abs() < size * 0.15 => {
                p.text.push_str(c);
                p.end = end;
            }
            _ => self.pieces.push(Piece { x, end, text: c.into() }),
        }
        Ok(())
    }
    fn stroke(&mut self, _: &Transform, _: &ColorSpace, _: &[f64], path: &Path) -> Result<(), OutputError> {
        if let Some(PathOp::MoveTo(x, n)) = path.ops.last()
            && *x == SIGN
        {
            self.now = (*n as usize).checked_sub(1).and_then(|n| self.meant.get(n)).cloned();
        }
        Ok(())
    }
    fn begin_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_line(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
}

/// Splits a mark such as `•` or `3.` from the words after it.
fn mark(text: &str) -> Option<(String, &str)> {
    let text = text.trim();
    let first = text.chars().next()?;
    if "•◦▪▫‣●○■□◆◇▶►➢✓✔∙·\u{f0b7}\u{f0a7}\u{f0d8}\u{f076}\u{f0fc}".contains(first) {
        let rest = text[first.len_utf8()..].trim_start();
        return (!rest.is_empty()).then(|| ("-".into(), rest));
    }
    let (head, rest) = text.split_once([' ', '\t'])?;
    if matches!(head, "-" | "–" | "—" | "*") {
        return Some(("-".into(), rest.trim_start()));
    }
    let number = head.strip_suffix(['.', ')'])?;
    (number.len() <= 2 && number.bytes().all(|b| b.is_ascii_digit()) && !number.is_empty()).then(|| (format!("{number}."), rest.trim_start()))
}

/// Chinese and Japanese letters, which have no space between words.
fn dense(c: char) -> bool {
    matches!(c, '\u{3000}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ff60}')
}
fn hangul(c: char) -> bool {
    matches!(c, '\u{ac00}'..='\u{d7a3}')
}

/// Whether the file keeps the space a line was broken at. Then a line without one was broken inside a word.
fn keeps_spaces(pages: &[Vec<Line>]) -> bool {
    pages.iter().flatten().filter(|l| l.text.ends_with(' ')).take(3).count() == 3
}

pub fn join(mut pages: Vec<Vec<Line>>) -> String {
    let count = pages.len();
    for (i, p) in pages.iter_mut().enumerate() {
        let number = [format!("{}", i + 1), format!("- {} -", i + 1), format!("{}/{count}", i + 1), format!("{} / {count}", i + 1)];
        let is = |l: Option<&Line>| l.is_some_and(|l| number.iter().any(|n| n == l.text.trim()));
        if p.len() > 1 && is(p.last()) {
            p.pop();
        } else if p.len() > 1 && is(p.first()) {
            p.remove(0);
        }
    }
    let spaces = keeps_spaces(&pages);
    let pages: Vec<String> = pages.iter().map(|p| paragraphs(p, spaces)).filter(|p| !p.trim().is_empty()).collect();
    pages.join("\n\n---\n\n")
}

fn paragraphs(lines: &[Line], spaces: bool) -> String {
    let mut out = String::new();
    // Where the marks of the open lists stand, and where the words after the last one end up.
    let mut marks: Vec<f64> = vec![];
    let mut in_list = false;
    // From one line to the next inside a paragraph.
    let steps = lines.windows(2).filter(|w| (w[0].size - w[1].size).abs() < w[0].size * 0.12).map(|w| (w[0].y - w[1].y) / w[0].size);
    let step = steps.filter(|s| *s > 0.9).fold(f64::MAX, f64::min).min(2.2);
    for (i, l) in lines.iter().enumerate() {
        let before = i.checked_sub(1).map(|b| &lines[b]);
        let marked = mark(&l.text);
        if let Some(b) = before {
            if marked.is_none() && (b.y - l.y) < l.size * step * 1.3 && follows(lines, b, l, in_list) {
                glue(&mut out, b, l, spaces);
                continue;
            }
            out.push('\n');
            let gap = b.y - l.y;
            if marked.is_none() && (in_list || gap > l.size.max(b.size) * step * 1.3 || gap < 0.0) {
                out.push('\n');
            }
        }
        in_list = marked.is_some();
        match marked {
            Some((m, rest)) => {
                marks.retain(|x| *x < l.x - l.size * 0.5);
                out.push_str(&format!("{}{m} {}", "  ".repeat(marks.len().min(3)), spread(rest)));
                marks.push(l.x);
            }
            None => {
                marks.clear();
                out.push_str(&spread(l.text.trim()));
            }
        }
    }
    out
}

fn spread(text: &str) -> String {
    text.trim().replace('\t', "  ")
}

/// Whether a line goes on with the sentence of the line before.
fn follows(lines: &[Line], b: &Line, l: &Line, in_list: bool) -> bool {
    let size = b.size.max(l.size);
    let step = b.y - l.y;
    if (b.size - l.size).abs() > size * 0.12 || step <= 0.0 || b.text.trim().contains('\t') || l.text.trim().contains('\t') {
        return false;
    }
    // The lines of the same column say how far a full one goes.
    let near = |o: &&Line| (o.y - l.y).abs() < size * 14.0 && o.x < b.end && o.end > b.x && (o.size - l.size).abs() < size * 0.12;
    let right = lines.iter().filter(near).map(|o| o.end).fold(b.end, f64::max);
    let left = lines.iter().filter(near).map(|o| o.x).fold(l.x, f64::min);
    let full = right - b.end < (right - left) * 0.18 && right - left > size * 12.0;
    let first = l.text.trim().split(' ').next().unwrap_or_default().chars().count() as f64;
    let wide = first * size * if l.text.trim().starts_with(|c: char| hangul(c) || dense(c)) { 0.9 } else { 0.45 };
    let starts = l.x > left + size * 0.8 && l.x > b.x + size * 0.8 && !in_list;
    // The next word would have had room, so somebody ended the line there.
    (full || right - b.end < wide) && !starts && right - left > size * 8.0
}

fn glue(out: &mut String, b: &Line, l: &Line, spaces: bool) {
    let next = l.text.trim();
    let (Some(last), Some(first)) = (out.chars().last(), next.chars().next()) else { return };
    let kept = b.text.ends_with(' ') || l.text.starts_with(' ');
    let word = last.is_alphanumeric() && first.is_alphanumeric();
    let split = last == '-' && first.is_lowercase() && out.chars().rev().nth(1).is_some_and(char::is_alphabetic);
    if split || last == '\u{ad}' {
        out.pop();
    } else if kept || !(dense(last) && dense(first) || spaces && word && (hangul(last) || hangul(first))) {
        out.push(' ');
    }
    out.push_str(&spread(next));
}
