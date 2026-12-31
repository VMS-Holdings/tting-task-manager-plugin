//! The plain text inside a file, without AI.
use crate::files::{self, File};
use calamine::{Data, Reader};
use plugin_kit::rpc::{Out, user};
use plugin_kit::serde_json;
use std::io::Cursor;
use std::path::Path;

const ROWS_MAX: usize = 3000;
const TEXT_MAX: usize = 400_000;

/// UTF-8, UTF-16 with its mark, then the encodings old Korean, Japanese and western programs write.
pub fn decode(bytes: &[u8]) -> String {
    if let Some((enc, skip)) = encoding_rs::Encoding::for_bom(bytes) {
        return enc.decode(&bytes[skip..]).0.into_owned();
    }
    if let Ok(t) = std::str::from_utf8(bytes) {
        return t.to_string();
    }
    for enc in [encoding_rs::EUC_KR, encoding_rs::SHIFT_JIS] {
        if let (t, _, false) = enc.decode(bytes) {
            return t.into_owned();
        }
    }
    encoding_rs::WINDOWS_1252.decode(bytes).0.into_owned()
}

/// The first sheet with anything in it, as rows parted by tabs.
fn sheet(bytes: Vec<u8>) -> Option<String> {
    let mut book = calamine::Xlsx::new(Cursor::new(bytes)).ok()?;
    let cell = |d: &Data| match d {
        Data::Empty | Data::Error(_) => String::new(),
        Data::DateTime(d) => {
            let (y, m, d, ..) = d.to_ymd_hms_milli();
            format!("{y:04}-{m:02}-{d:02}")
        }
        d => d.to_string().replace(['\t', '\n', '\r'], " "),
    };
    for name in book.sheet_names() {
        let Ok(range) = book.worksheet_range(&name) else { continue };
        let rows: Vec<String> = range.rows().take(ROWS_MAX).map(|r| r.iter().map(cell).collect::<Vec<_>>().join("\t")).filter(|r| !r.trim().is_empty()).collect();
        if !rows.is_empty() {
            return Some(rows.join("\n"));
        }
    }
    Some(String::new())
}

/// `None`: the file cannot be opened at all.
fn pdf(bytes: Vec<u8>) -> Option<String> {
    let copy = bytes.clone();
    let text = files::guarded(move || pdf_extract::extract_text_from_mem(&copy).ok());
    // A scan has no text and is fine. One that cannot be drawn either is broken or locked.
    text.or_else(|| files::guarded(move || hayro::hayro_syntax::Pdf::new(bytes).ok().filter(|p| !p.pages().is_empty()).map(|_| String::new())))
}

pub fn text(f: &File, data: &Path) -> Out<String> {
    let found = match f.kind.as_str() {
        "doc" => files::doc_text(&serde_json::from_str(&f.text).unwrap_or_default()),
        "image" => String::new(),
        // Pasted, not a file.
        _ if f.path.is_empty() => f.text.clone(),
        "pdf" => pdf(f.bytes(data)?).ok_or_else(|| user("error.broken"))?,
        "sheet" if f.path.ends_with(".xlsx") => {
            let bytes = f.bytes(data)?;
            files::guarded(move || sheet(bytes)).ok_or_else(|| user("error.broken"))?
        }
        _ => decode(&f.bytes(data)?),
    };
    Ok(found.chars().filter(|c| *c != '\0').take(TEXT_MAX).collect())
}
