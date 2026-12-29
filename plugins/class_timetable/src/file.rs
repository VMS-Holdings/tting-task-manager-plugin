//! The text of a chosen file: TXT as it is, PDF without its pictures.
use crate::reader::LETTERS;
use crate::rpc::{Out, Rpc, user};
use base64::Engine;
use serde_json::{Value, json};
use std::panic::{AssertUnwindSafe, catch_unwind};

const BYTES: usize = 5 * 1024 * 1024;

/// UTF-8, UTF-16 with its mark, else EUC-KR, which Korean Windows programs still write.
pub fn decode(bytes: &[u8]) -> String {
    if let Some((enc, _)) = encoding_rs::Encoding::for_bom(bytes) {
        return enc.decode(bytes).0.into_owned();
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => encoding_rs::EUC_KR.decode(bytes).0.into_owned(),
    }
}

/// PDFs printed by browsers write a space as a control character.
pub fn tidy(text: &str) -> String {
    let text: String = text.chars().map(|c| if c.is_control() && c != '\n' { ' ' } else { c }).collect();
    let mut lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    lines.dedup_by(|a, b| a.is_empty() && b.is_empty());
    lines.join("\n").trim().to_string()
}

fn pdf(bytes: &[u8]) -> Out<String> {
    // pdf-extract panics on some broken files.
    let text = catch_unwind(AssertUnwindSafe(|| pdf_extract::extract_text_from_mem(bytes)));
    let text = text.map_err(|_| user("error.file_broken"))?.map_err(|_| user("error.file_broken"))?;
    Ok(tidy(&text))
}

pub fn text(args: &Value) -> Rpc {
    let name = args["name"].as_str().unwrap_or_default().to_lowercase();
    let is_pdf = name.ends_with(".pdf");
    if !is_pdf && !name.ends_with(".txt") {
        return Err(user("error.file_kind"));
    }
    let data = args["data"].as_str().unwrap_or_default();
    if data.len() > BYTES.div_ceil(3) * 4 {
        return Err(user("error.file_big"));
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(|_| user("error.file_broken"))?;
    if bytes.len() > BYTES {
        return Err(user("error.file_big"));
    }
    if !is_pdf {
        return Ok(json!({ "text": decode(&bytes), "cut": false }));
    }
    let text = pdf(&bytes)?;
    if !text.chars().any(char::is_alphanumeric) {
        return Err(user("error.file_no_text"));
    }
    let cut = text.chars().count() > LETTERS;
    Ok(json!({ "text": text.chars().take(LETTERS).collect::<String>(), "cut": cut }))
}
