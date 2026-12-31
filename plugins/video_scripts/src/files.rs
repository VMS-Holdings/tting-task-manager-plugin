//! The text inside a file a person gave.
use encoding_rs::{EUC_KR, Encoding, GB18030, SHIFT_JIS, UTF_8, WINDOWS_1252};
use pdf_extract::{Error as PdfError, OutputError};
use plugin_kit::rpc::{Out, user};
use roxmltree::Node;
use std::io::{Cursor, Read};
use std::sync::mpsc;
use std::time::Duration;
use zip::result::ZipError;

const MOST: usize = 10 * 1024 * 1024;
/// What one part of a docx may unpack to.
const UNPACKED: u64 = 40 * 1024 * 1024;
const NODES: u32 = 3_000_000;
const PDF_WAIT: Duration = Duration::from_secs(60);
const STACK: usize = 64 * 1024 * 1024;
const WORD: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const OLE: &[u8] = b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1";

pub fn text_of(name: &str, bytes: &[u8]) -> Out<String> {
    let kind = name.rsplit_once('.').map(|n| n.1.trim().to_lowercase()).unwrap_or_default();
    if !["pdf", "docx", "txt", "md", "csv", "json"].contains(&kind.as_str()) {
        return Err(user(if kind == "doc" { "error.file_doc" } else { "error.file_type" }));
    }
    if bytes.len() > MOST {
        return Err(user("error.file_big"));
    }
    let text = match kind.as_str() {
        "pdf" => pdf(bytes.to_vec())?,
        "docx" => docx(bytes)?,
        _ => plain(bytes)?,
    };
    let text = tidy(&text);
    if text.chars().any(char::is_alphanumeric) { Ok(text) } else { Err(user("error.file_no_text")) }
}

fn plain(bytes: &[u8]) -> Out<String> {
    let marked = Encoding::for_bom(bytes).is_some();
    if bytes.contains(&0) && !marked { Err(user("error.file_type")) } else { Ok(decode(bytes)) }
}

fn share(text: &str, of: impl Fn(char) -> bool) -> f64 {
    let (mut all, mut some) = (0.0, 0.0);
    for c in text.chars().filter(|c| !c.is_ascii()) {
        all += 1.0;
        some += f64::from(u8::from(of(c)));
    }
    if all > 0.0 { some / all } else { 0.0 }
}

/// Text of an unknown encoding.
pub fn decode(bytes: &[u8]) -> String {
    if let Some((encoding, mark)) = Encoding::for_bom(bytes) {
        return encoding.decode_without_bom_handling(&bytes[mark..]).0.into_owned();
    }
    let by = |e: &'static Encoding| e.decode_without_bom_handling_and_without_replacement(bytes).map(|t| t.into_owned());
    // Accented letters stand alone between plain ones; the bytes of East Asian letters come in runs.
    let high = |at: usize| bytes.get(at).is_some_and(|b| *b >= 0x80);
    let alone = (0..bytes.len()).filter(|i| high(*i) && !high(i + 1) && !(*i > 0 && high(i - 1))).count();
    let latin = alone * 10 > bytes.iter().filter(|b| **b >= 0x80).count() * 8;
    by(UTF_8)
        .or_else(|| latin.then(|| WINDOWS_1252.decode(bytes).0.into_owned()))
        .or_else(|| by(EUC_KR).filter(|t| share(t, |c| ('가'..='힣').contains(&c)) > 0.6))
        .or_else(|| by(SHIFT_JIS).filter(|t| share(t, |c| ('\u{3041}'..='\u{30ff}').contains(&c)) > 0.2))
        .or_else(|| by(GB18030))
        .unwrap_or_else(|| WINDOWS_1252.decode(bytes).0.into_owned())
}

/// Lines without blanks at their ends, and at most one empty line in a row.
pub fn tidy(text: &str) -> String {
    let mut out = String::new();
    for line in text.replace("\r\n", "\n").replace(['\r', '\u{c}'], "\n").split('\n').map(str::trim_end) {
        if !(line.is_empty() && (out.is_empty() || out.ends_with("\n\n"))) {
            out.push_str(line);
            out.push('\n');
        }
    }
    out.truncate(out.trim_end().len());
    out.replace('\0', "")
}

/// Runs a reader on a thread of its own: a broken file can make it panic, go very deep or never end.
pub fn apart<T: Send + 'static>(wait: Duration, read: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tell, told) = mpsc::channel();
    let started = std::thread::Builder::new().stack_size(STACK).spawn(move || {
        let _ = tell.send(read());
    });
    started.map_err(|e| e.to_string()).and_then(|_| told.recv_timeout(wait).map_err(|e| e.to_string())).map_err(|e| eprintln!("reader: {e}")).ok()
}

fn pdf(bytes: Vec<u8>) -> Out<String> {
    match apart(PDF_WAIT, move || pdf_extract::extract_text_from_mem(&bytes)) {
        Some(Ok(text)) => Ok(text),
        Some(Err(OutputError::PdfError(PdfError::Decryption(_) | PdfError::InvalidPassword))) => Err(user("error.file_locked")),
        Some(Err(e)) => {
            eprintln!("pdf: {e}");
            Err(user("error.file_no_text"))
        }
        None => Err(user("error.file_no_text")),
    }
}

fn docx(bytes: &[u8]) -> Out<String> {
    // Word keeps a file with a password in the box of its old files.
    if bytes.starts_with(OLE) {
        let locked: Vec<u8> = "EncryptedPackage".encode_utf16().flat_map(u16::to_le_bytes).collect();
        return Err(user(if bytes.windows(locked.len()).any(|w| w == locked) { "error.file_locked" } else { "error.file_doc" }));
    }
    let broken = |e: ZipError| {
        eprintln!("docx: {e}");
        user(if matches!(e, ZipError::InvalidPassword | ZipError::UnsupportedArchive(ZipError::PASSWORD_REQUIRED)) { "error.file_locked" } else { "error.file_type" })
    };
    let mut parts = zip::ZipArchive::new(Cursor::new(bytes)).map_err(broken)?;
    let part = parts.by_name("word/document.xml").map_err(broken)?;
    let mut xml = String::new();
    part.take(UNPACKED + 1).read_to_string(&mut xml).map_err(|e| {
        eprintln!("docx: {e}");
        user("error.file_type")
    })?;
    if xml.len() as u64 > UNPACKED {
        return Err(user("error.file_big"));
    }
    let options = roxmltree::ParsingOptions { nodes_limit: NODES, ..Default::default() };
    let doc = roxmltree::Document::parse_with_options(&xml, options).map_err(|e| {
        eprintln!("docx: {e}");
        user(if matches!(e, roxmltree::Error::NodesLimitReached) { "error.file_big" } else { "error.file_type" })
    })?;
    let mut out = String::new();
    for paragraph in doc.descendants().filter(|n| n.has_tag_name((WORD, "p")) && !unread(*n)) {
        // A text box is a paragraph inside a paragraph and comes on its own.
        for piece in paragraph.descendants().filter(|n| owner(*n) == Some(paragraph) && !unread(*n)) {
            match piece.tag_name().name() {
                "t" => out.push_str(piece.text().unwrap_or_default()),
                "tab" if piece.parent().is_some_and(|p| p.has_tag_name((WORD, "r"))) => out.push('\t'),
                "br" | "cr" => out.push('\n'),
                _ => {}
            }
        }
        out.push('\n');
    }
    Ok(out)
}

fn owner<'a, 'i>(node: Node<'a, 'i>) -> Option<Node<'a, 'i>> {
    node.ancestors().skip(1).find(|n| n.has_tag_name((WORD, "p")))
}

/// The older copy of a drawing, and text that was moved away.
fn unread(node: Node) -> bool {
    node.ancestors().any(|n| matches!(n.tag_name().name(), "Fallback" | "moveFrom"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn error(name: &str, bytes: &[u8]) -> String {
        text_of(name, bytes).unwrap_err().1
    }

    fn zipped(name: &str, body: &[u8]) -> Vec<u8> {
        let mut out = zip::ZipWriter::new(Cursor::new(vec![]));
        out.start_file(name, SimpleFileOptions::default()).unwrap();
        out.write_all(body).unwrap();
        out.finish().unwrap().into_inner()
    }

    fn word(body: &str) -> Vec<u8> {
        zipped("word/document.xml", format!("<w:document xmlns:w=\"{WORD}\" xmlns:mc=\"mc\"><w:body>{body}</w:body></w:document>").as_bytes())
    }

    #[test]
    fn reads_older_encodings() {
        for (e, text) in [(EUC_KR, "글,날짜\n봄 신상 식빵"), (SHIFT_JIS, "本文\n春のパンを焼きました"), (GB18030, "正文\n春天的新面包"), (WINDOWS_1252, "Brioche de Noël à partager"), (UTF_8, "é글")] {
            assert_eq!(text_of("a.TXT", &e.encode(text).0).unwrap(), text, "{}", e.name());
        }
        assert_eq!(text_of("a.csv", b"\xff\xfea\0,\0b\0").unwrap(), "a,b");
        assert_eq!(text_of("a.md", "\u{feff}글\r\n\r\n\r\n\r\n둘 \r\n".as_bytes()).unwrap(), "글\n\n둘");
    }

    #[test]
    fn says_why_a_file_is_not_read() {
        assert_eq!((error("a.doc", b"x"), error("a.png", b"x"), error("이름", b"x"), error("a.txt", b"a\0b")), ("error.file_doc".into(), "error.file_type".into(), "error.file_type".into(), "error.file_type".into()));
        assert_eq!((error("a.txt", b" \n"), error("a.txt", &vec![b'a'; MOST + 1])), ("error.file_no_text".into(), "error.file_big".into()));
        assert_eq!((error("a.pdf", b"%PDF-1.4 broken"), error("a.docx", b"not a zip"), error("a.docx", &zipped("a", b"b"))), ("error.file_no_text".into(), "error.file_type".into(), "error.file_type".into()));
        let locked: Vec<u8> = OLE.iter().copied().chain("EncryptedPackage".encode_utf16().flat_map(u16::to_le_bytes)).collect();
        assert_eq!((error("a.docx", &locked), error("a.docx", OLE)), ("error.file_locked".into(), "error.file_doc".into()));
    }

    #[test]
    fn reads_the_paragraphs_of_a_word_file() {
        let box_in = "<mc:AlternateContent><mc:Choice><w:p><w:r><w:t>상자</w:t></w:r></w:p></mc:Choice><mc:Fallback><w:p><w:r><w:t>상자</w:t></w:r></w:p></mc:Fallback></mc:AlternateContent>";
        let made = word(&format!("<w:p><w:pPr><w:tabs><w:tab/></w:tabs></w:pPr><w:r><w:t>하나 </w:t></w:r><w:r><w:t>둘</w:t><w:tab/><w:t>셋</w:t><w:br/><w:t>넷</w:t></w:r><w:del><w:r><w:delText>지움</w:delText></w:r></w:del>{box_in}</w:p><w:tbl><w:tr><w:tc><w:p><w:r><w:t>칸</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"));
        assert_eq!(text_of("a.docx", &made).unwrap(), "하나 둘\t셋\n넷\n상자\n칸");
        assert_eq!(error("a.docx", &word("<w:p/>")), "error.file_no_text");
    }

    #[test]
    fn a_reader_that_breaks_does_not_break_the_rest() {
        assert_eq!(apart(STEP, || 1), Some(1));
        assert_eq!(apart(STEP, || -> i32 { panic!("broken file") }), None);
        assert_eq!(apart(STEP / 20, || std::thread::sleep(STEP)), None);
    }

    const STEP: Duration = Duration::from_secs(2);

    #[test]
    fn a_small_file_that_unpacks_to_a_huge_one_is_left() {
        let bomb = zipped("word/document.xml", &vec![b' '; UNPACKED as usize + 1]);
        assert!(bomb.len() < 100_000);
        assert_eq!(error("a.docx", &bomb), "error.file_big");
    }
}
