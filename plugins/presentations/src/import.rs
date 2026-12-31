//! The words of a file somebody already has.
use plugin_kit::rpc::{Out, user};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

mod office;
mod pdf;
#[cfg(test)]
mod tests;

pub const FILE_MAX: usize = 20 * 1024 * 1024;
const TEXT_MAX: usize = 100_000;
const WAIT: Duration = Duration::from_secs(40);
/// Files nest as deep as their maker likes, and a stack that runs out ends the whole program.
const STACK: usize = 64 * 1024 * 1024;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Taken {
    /// Slides and pages are parted by a line with `---`.
    pub text: String,
    /// Only the beginning was taken: how many letters there were.
    pub cut_from: Option<usize>,
}

/// Errors: `error.file_type`, `error.file_old`, `error.file_size`, `error.file_locked`, `error.file_scan`, `error.file_broken`, `error.file_empty`.
/// `stop` says whether the person has stopped it: then the answer is empty.
pub fn read(_name: &str, bytes: &[u8], stop: &dyn Fn() -> bool) -> Out<Taken> {
    if bytes.len() > FILE_MAX {
        return Err(user("error.file_size"));
    }
    let bytes = bytes.to_vec();
    within(WAIT, "error.file_broken", stop, move |quit| words(&bytes, quit))
}

/// Runs `work` on its own thread: a reader may panic at what it does not know, or never end. Then the answer is the error `lost`.
pub(crate) fn within(wait: Duration, lost: &str, stop: &dyn Fn() -> bool, work: impl FnOnce(&AtomicBool) -> Out<Taken> + Send + 'static) -> Out<Taken> {
    let broken = || user(lost);
    let quit = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();
    let theirs = quit.clone();
    let run = move || {
        let _ = tx.send(work(&theirs));
    };
    std::thread::Builder::new().stack_size(STACK).spawn(run).map_err(|_| broken())?;
    let until = Instant::now() + wait;
    let answer = loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(answer) => break answer,
            // The thread ended with a panic.
            Err(RecvTimeoutError::Disconnected) => break Err(broken()),
            Err(RecvTimeoutError::Timeout) if stop() => break Ok(Taken::default()),
            Err(RecvTimeoutError::Timeout) if Instant::now() > until => break Err(broken()),
            Err(RecvTimeoutError::Timeout) => {}
        }
    };
    quit.store(true, Ordering::Relaxed);
    answer
}

fn words(bytes: &[u8], quit: &AtomicBool) -> Out<Taken> {
    if bytes.is_empty() {
        return Err(user("error.file_empty"));
    }
    let text = if bytes.starts_with(b"PK\x03\x04") {
        office::read(bytes)?
    } else if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        return Err(user(office::why_old(bytes)));
    } else if bytes[..bytes.len().min(1024)].windows(5).any(|w| w == b"%PDF-") {
        pdf::read(bytes, quit)?
    } else {
        letters(bytes).ok_or_else(|| user("error.file_type"))?
    };
    let text = tidy(&text);
    if text.chars().any(char::is_alphanumeric) { Ok(cut(text)) } else { Err(user("error.file_empty")) }
}

/// The text of a plain file, `None` when it is something else.
fn letters(bytes: &[u8]) -> Option<String> {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(256)]).trim_start_matches('\u{feff}').trim_start().to_lowercase();
    if ["{\\rtf", "<!doctype html", "<html", "<?xml", "<svg"].iter().any(|m| head.starts_with(m)) {
        return None;
    }
    let text = if let Some((encoding, _)) = encoding_rs::Encoding::for_bom(bytes) {
        encoding.decode(bytes).0.into_owned()
    } else {
        // Every other encoding would read a file of zeros as text too.
        if bytes.contains(&0) {
            return None;
        }
        plain(bytes)?
    };
    let odd = text.chars().filter(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t' | '\u{c}')).count();
    (odd * 100 <= text.chars().count()).then_some(text)
}

/// Text whose encoding nobody named: UTF-8, else the first older one it fits without a mistake.
pub(crate) fn plain(bytes: &[u8]) -> Option<String> {
    if let Ok(t) = std::str::from_utf8(bytes) {
        return Some(t.into());
    }
    [encoding_rs::EUC_KR, encoding_rs::SHIFT_JIS, encoding_rs::GB18030].iter().find_map(|e| e.decode_without_bom_handling_and_without_replacement(bytes)).map(|t| t.into_owned())
}

/// One kind of line end, no letters that cannot be seen, and at most one empty line in a row.
pub(crate) fn tidy(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace(['\r', '\u{c}', '\u{b}'], "\n");
    let mut out = String::with_capacity(text.len());
    let mut empty = 0;
    for line in text.lines() {
        let line: String = line.chars().filter(|c| !matches!(c, '\u{feff}' | '\u{200b}' | '\u{ad}') && (*c == '\t' || !c.is_control())).collect();
        let line = line.trim_end();
        empty = if line.is_empty() { empty + 1 } else { 0 };
        if empty < 2 && !(line.is_empty() && out.is_empty()) {
            out.push_str(line);
            out.push('\n');
        }
    }
    out.truncate(out.trim_end().len());
    out
}

/// Keeps the beginning of a long text, up to the end of a line when one is near.
pub(crate) fn cut(mut text: String) -> Taken {
    let all = text.chars().count();
    if all <= TEXT_MAX {
        return Taken { text, cut_from: None };
    }
    let end = text.char_indices().nth(TEXT_MAX).map_or(text.len(), |(i, _)| i);
    text.truncate(end);
    if let Some(line) = text.rfind('\n').filter(|i| text[*i..].chars().count() < 2000) {
        text.truncate(line);
    }
    Taken { text, cut_from: Some(all) }
}
