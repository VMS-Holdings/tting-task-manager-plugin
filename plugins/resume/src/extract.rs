//! The words of a PDF or a Word file. A file nobody can read says why.
use crate::rpc::{Out, user};
use pdf_extract::{Dictionary, Document, MediaBox, Object, OutputDev, OutputError, Transform, output_doc_page};
use std::io::{Cursor, Read};
use std::sync::mpsc;
use std::time::Duration;

pub const FILE_MAX: usize = 10 * 1024 * 1024;
const PAGES_MAX: usize = 30;
/// What the packed text of a Word file may unpack to.
const XML_MAX: u64 = 30 * 1024 * 1024;
const WAIT: Duration = Duration::from_secs(40);

pub fn read(bytes: Vec<u8>) -> Out<String> {
    if bytes.len() > FILE_MAX {
        return Err(user("error.import_size"));
    }
    if bytes.starts_with(b"PK\x03\x04") {
        return docx(&bytes);
    }
    if bytes[..bytes.len().min(1024)].windows(5).any(|w| w == b"%PDF-") {
        return pdf(bytes);
    }
    // A Word file with a password is wrapped in the older Office container.
    let locked: Vec<u8> = "EncryptedPackage".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let old = bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]);
    Err(user(if old && bytes.windows(locked.len()).any(|w| w == locked) { "error.import_locked" } else { "error.import_type" }))
}

/// The reader stops with a panic at what it does not know, and some files keep it busy for long: it works on its own thread.
fn pdf(bytes: Vec<u8>) -> Out<String> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(std::panic::catch_unwind(|| pdf_text(&bytes)).unwrap_or_else(|_| Err(user("error.import_broken"))));
    });
    rx.recv_timeout(WAIT).unwrap_or_else(|_| Err(user("error.import_broken")))
}

fn pdf_text(bytes: &[u8]) -> Out<String> {
    let load = Document::load_mem(bytes);
    let encrypted = matches!(&load, Err(pdf_extract::Error::Decryption(_) | pdf_extract::Error::InvalidPassword));
    let mut doc = load.map_err(|_| user(if encrypted { "error.import_locked" } else { "error.import_broken" }))?;
    if doc.is_encrypted() && doc.decrypt("").is_err() {
        return Err(user("error.import_locked"));
    }
    let pages: Vec<u32> = doc.get_pages().into_keys().collect();
    if pages.is_empty() {
        return Err(user("error.import_broken"));
    }
    if pages.len() > PAGES_MAX {
        return Err(user("error.import_pages"));
    }
    spell_out_widths(&mut doc);
    let mut text = String::new();
    for n in pages {
        let read = std::panic::AssertUnwindSafe(|| {
            let mut page = Lines::default();
            let _ = output_doc_page(&doc, &mut page, n);
            page.end();
            page.text
        });
        text += &std::panic::catch_unwind(read).unwrap_or_default();
        text.push('\n');
    }
    if text.chars().filter(|c| c.is_alphanumeric()).count() < 10 { Err(user("error.import_scan")) } else { Ok(text) }
}

/// The reader takes `first last width` of a font's widths for something else, and every letter lands on the one before.
/// `first [width …]` says the same and is read right.
fn spell_out_widths(doc: &mut Document) {
    let widths = |d: &Dictionary| -> Option<Vec<Object>> {
        d.get(b"W").ok().and_then(|w| doc.dereference(w).ok()).and_then(|(_, w)| w.as_array().ok()).cloned()
    };
    let spelled = |w: Vec<Object>| {
        let (mut out, mut i) = (vec![], 0);
        while i + 1 < w.len() {
            match (&w[i], &w[i + 1], w.get(i + 2)) {
                (first, list, _) if doc.dereference(list).is_ok_and(|(_, l)| l.as_array().is_ok()) => {
                    out.extend([first.clone(), doc.dereference(list).map_or(Object::Null, |(_, l)| l.clone())]);
                    i += 2;
                }
                (Object::Integer(a), Object::Integer(b), Some(width)) => {
                    let n = (b - a + 1).clamp(0, 65536) as usize;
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

/// Letters that follow each other without a gap.
struct Run {
    x: f64,
    end: f64,
    text: String,
}

/// Puts the letters of a page back into lines: a date at the right edge stays on the line of its job.
#[derive(Default)]
struct Lines {
    text: String,
    runs: Vec<Run>,
    y: f64,
    size: f64,
}

impl Lines {
    fn end(&mut self) {
        self.runs.sort_by(|a, b| a.x.total_cmp(&b.x));
        let mut end = None;
        for r in self.runs.drain(..) {
            if let Some(e) = end {
                self.text.push(if r.x - e > self.size * 2.0 { '\t' } else { ' ' });
            }
            self.text.push_str(&r.text);
            end = Some(r.end);
        }
        self.text.push('\n');
    }
}

impl OutputDev for Lines {
    fn begin_page(&mut self, _: u32, _: &MediaBox, _: Option<(f64, f64, f64, f64)>) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_page(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn output_character(&mut self, at: &Transform, width: f64, _: f64, font_size: f64, c: &str) -> Result<(), OutputError> {
        let size = (at.m22 * font_size).abs().max(1.0);
        let (x, y, end) = (at.m31, at.m32, at.m31 + width * (at.m11 * font_size).abs());
        if !self.runs.is_empty() && (y - self.y).abs() > size.max(self.size) * 0.5 {
            if (y - self.y).abs() > size.max(self.size) * 2.2 {
                self.end();
            }
            self.end();
        }
        if self.runs.is_empty() {
            (self.y, self.size) = (y, size);
        }
        match self.runs.last_mut() {
            Some(r) if (x - r.end).abs() < size * 0.15 => {
                r.text.push_str(c);
                r.end = end;
            }
            _ => self.runs.push(Run { x, end, text: c.into() }),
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

fn docx(bytes: &[u8]) -> Out<String> {
    let broken = || user("error.import_broken");
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| broken())?;
    let mut names: Vec<String> = zip.file_names().filter(|n| n.starts_with("word/header") && n.ends_with(".xml")).map(String::from).collect();
    if !zip.file_names().any(|n| n == "word/document.xml") {
        return Err(user("error.import_type"));
    }
    names.sort();
    names.push("word/document.xml".into());
    let mut left = XML_MAX;
    let mut out = String::new();
    for name in names {
        let mut xml = Vec::new();
        // The size a file claims may be a lie, so the reading itself is limited.
        let n = zip.by_name(&name).map_err(|_| broken())?.take(left + 1).read_to_end(&mut xml).map_err(|_| broken())? as u64;
        left = left.checked_sub(n).ok_or_else(|| user("error.import_size"))?;
        let text = paragraphs(&String::from_utf8_lossy(&xml));
        // The same header may be there for the first and for the other pages.
        if !out.contains(text.trim()) {
            out += &text;
        }
    }
    if out.chars().any(char::is_alphanumeric) { Ok(out) } else { Err(user("error.import_empty")) }
}

/// The text of the paragraphs of `document.xml`. Cells of a table row are parted by a tab.
fn paragraphs(xml: &str) -> String {
    let mut out = String::new();
    let (mut in_text, mut fallback, mut fresh) = (false, 0, true);
    // Paragraphs seen in each open cell.
    let mut cells: Vec<usize> = vec![];
    for piece in xml.split('<').skip(1) {
        let Some((tag, text)) = piece.split_once('>') else { continue };
        let name = tag.split([' ', '/', '\t', '\n', '\r']).find(|n| !n.is_empty()).unwrap_or_default();
        let (closing, empty) = (tag.starts_with('/'), tag.ends_with('/'));
        match (name, closing) {
            // The same text box again, for older programs.
            ("mc:Fallback", false) if !empty => fallback += 1,
            ("mc:Fallback", true) => fallback -= 1,
            _ if fallback > 0 => {}
            ("w:p", false) => fresh = true,
            ("w:p", true) => {
                out.push('\n');
                if let Some(n) = cells.last_mut() {
                    *n += 1;
                }
            }
            ("w:numPr", false) if fresh => {
                out.push_str("• ");
                fresh = false;
            }
            ("w:pStyle", false) if fresh && tag.contains("ListBullet") => {
                out.push_str("• ");
                fresh = false;
            }
            ("w:tc", false) => cells.push(0),
            ("w:tc", true) => {
                if cells.pop() == Some(1) && out.ends_with('\n') {
                    out.pop();
                    out.push('\t');
                }
            }
            ("w:tr", true) => out.push('\n'),
            ("w:tab", false) if !tag.contains("w:val") => out.push('\t'),
            ("w:br" | "w:cr", false) => out.push('\n'),
            ("w:t", false) => in_text = !empty,
            ("w:t", true) => in_text = false,
            _ => {}
        }
        if in_text && fallback == 0 && !text.is_empty() {
            fresh = false;
            let text = text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&");
            out.push_str(&text);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn pack(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(Cursor::new(vec![]));
        for (name, bytes) in files {
            z.start_file(*name, SimpleFileOptions::default()).unwrap();
            z.write_all(bytes).unwrap();
        }
        z.finish().unwrap().into_inner()
    }

    #[test]
    fn reads_paragraphs_tabs_lists_and_tables() {
        let xml = "<w:document><w:body><w:p><w:pPr><w:tabs><w:tab w:val=\"right\"/></w:tabs></w:pPr><w:r><w:t>A &amp; B</w:t><w:tab/><w:t xml:space=\"preserve\">2020 </w:t></w:r></w:p>
            <w:p><w:pPr><w:numPr><w:ilvl w:val=\"0\"/></w:numPr></w:pPr><w:r><w:t>일 &lt;하나&gt;</w:t></w:r></w:p>
            <w:tbl><w:tr><w:tc><w:p><w:r><w:t>왼쪽</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>오른쪽</w:t></w:r></w:p></w:tc></w:tr></w:tbl><mc:Fallback><w:p><w:r><w:t>again</w:t></w:r></w:p></mc:Fallback></w:body></w:document>";
        let text = read(pack(&[("word/document.xml", xml.as_bytes())])).unwrap();
        assert_eq!(text, "A & B\t2020 \n• 일 <하나>\n왼쪽\t오른쪽\t\n");
    }

    #[test]
    fn says_why_a_file_cannot_be_read() {
        let why = |b: Vec<u8>| read(b).unwrap_err().1;
        assert_eq!(why(b"some words".to_vec()), "error.import_type");
        assert_eq!(why(b"%PDF-1.7 nothing".to_vec()), "error.import_broken");
        assert_eq!(why(b"PK\x03\x04 nothing".to_vec()), "error.import_broken");
        assert_eq!(why(pack(&[("xl/workbook.xml", b"x")])), "error.import_type");
        assert_eq!(why(vec![0; FILE_MAX + 1]), "error.import_size");
        assert_eq!(why(pack(&[("word/document.xml", &vec![b' '; XML_MAX as usize + 10])])), "error.import_size");
        let mut locked = vec![0xD0, 0xCF, 0x11, 0xE0, 0, 0];
        assert_eq!(why(locked.clone()), "error.import_type");
        locked.extend("EncryptedPackage".encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(why(locked), "error.import_locked");
    }
}
