//! The form of a mail: reads one that was saved as a file, and writes one that is sent.
use crate::files::decode;
use base64::Engine;
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD as BASE64};
use base64::{alphabet, engine::DecodePaddingMode};

const LOOSE: GeneralPurpose = GeneralPurpose::new(&alphabet::STANDARD, GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent).with_decode_allow_trailing_bits(true));
/// Parts inside parts. A real mail has three or four.
const DEEP: u8 = 12;

fn loose_base64(bytes: &[u8]) -> Vec<u8> {
    let clean: Vec<u8> = bytes.iter().copied().filter(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/')).collect();
    LOOSE.decode(clean).unwrap_or_default()
}

/// `=EA=B0=80`. In a header an underscore is a space.
fn unquote(bytes: &[u8], header: bool) -> Vec<u8> {
    let (mut out, mut at) = (vec![], 0);
    let hex = |b: Option<&u8>| b.and_then(|b| (*b as char).to_digit(16));
    while at < bytes.len() {
        match bytes[at] {
            b'=' if bytes[at + 1..].starts_with(b"\r\n") => at += 3,
            b'=' if bytes[at + 1..].starts_with(b"\n") => at += 2,
            b'=' => match (hex(bytes.get(at + 1)), hex(bytes.get(at + 2))) {
                (Some(a), Some(b)) => {
                    out.push((a * 16 + b) as u8);
                    at += 3;
                }
                _ => {
                    out.push(b'=');
                    at += 1;
                }
            },
            b'_' if header => {
                out.push(b' ');
                at += 1;
            }
            b => {
                out.push(b);
                at += 1;
            }
        }
    }
    out
}

fn in_charset(bytes: &[u8], charset: &str) -> String {
    match encoding_rs::Encoding::for_label(charset.trim().as_bytes()) {
        Some(e) if !charset.eq_ignore_ascii_case("us-ascii") => e.decode(bytes).0.into_owned(),
        _ => decode(bytes),
    }
}

/// `=?UTF-8?B?7ZWc?=` as text. Encoded words next to each other belong together, also when a character was cut in two.
fn header_text(raw: &str) -> String {
    let (mut out, mut left) = (String::new(), raw);
    let mut waiting: Option<(String, Vec<u8>)> = None;
    while let Some(at) = left.find("=?") {
        let (before, rest) = left.split_at(at);
        let parts: Vec<&str> = rest[2..].splitn(4, '?').collect();
        let word = match parts.as_slice() {
            [charset, how, data, after] if after.starts_with('=') => Some((*charset, *how, *data, &after[1..])),
            _ => None,
        };
        let Some((charset, how, data, after)) = word else {
            break;
        };
        if !before.trim().is_empty() {
            if let Some((charset, bytes)) = waiting.take() {
                out.push_str(&in_charset(&bytes, &charset));
            }
            out.push_str(before);
        } else if waiting.is_none() {
            out.push_str(before);
        }
        let bytes = if how.eq_ignore_ascii_case("b") { loose_base64(data.as_bytes()) } else { unquote(data.as_bytes(), true) };
        match &mut waiting {
            Some((same, all)) if same.eq_ignore_ascii_case(charset) => all.extend(bytes),
            _ => {
                if let Some((charset, bytes)) = waiting.replace((charset.to_string(), bytes)) {
                    out.push_str(&in_charset(&bytes, &charset));
                }
            }
        }
        left = after;
    }
    if let Some((charset, bytes)) = waiting {
        out.push_str(&in_charset(&bytes, &charset));
    }
    out.push_str(left);
    out
}

struct Part<'a> {
    headers: Vec<(String, String)>,
    body: &'a [u8],
}

fn split_head(bytes: &[u8]) -> (&[u8], &[u8]) {
    let mut at = 0;
    while at < bytes.len() {
        let end = bytes[at..].iter().position(|b| *b == b'\n').map_or(bytes.len(), |n| at + n + 1);
        if bytes[at..end].iter().all(|b| matches!(b, b'\r' | b'\n')) {
            return (&bytes[..at], &bytes[end..]);
        }
        at = end;
    }
    (bytes, &[])
}

impl<'a> Part<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        let (head, body) = split_head(bytes);
        let mut headers: Vec<(String, String)> = vec![];
        for line in decode(head).lines() {
            if line.starts_with([' ', '\t']) {
                if let Some((_, value)) = headers.last_mut() {
                    value.push(' ');
                    value.push_str(line.trim());
                }
            } else if let Some((name, value)) = line.split_once(':') {
                headers.push((name.trim().to_lowercase(), value.trim().to_string()));
            }
        }
        Part { headers, body }
    }

    fn header(&self, name: &str) -> &str {
        self.headers.iter().find(|(n, _)| n == name).map_or("", |(_, v)| v)
    }

    fn param(&self, header: &str, name: &str) -> String {
        let value = self.header(header);
        let mut parts = value.split(';').skip(1).filter_map(|p| p.split_once('='));
        parts.find(|(n, _)| n.trim().eq_ignore_ascii_case(name)).map(|(_, v)| v.trim().trim_matches('"').to_string()).unwrap_or_default()
    }

    fn text(&self) -> String {
        let bytes = match self.header("content-transfer-encoding").to_lowercase().as_str() {
            "base64" => loose_base64(self.body),
            "quoted-printable" => unquote(self.body, false),
            _ => self.body.to_vec(),
        };
        in_charset(&bytes, &self.param("content-type", "charset"))
    }

    fn inside(&self) -> Vec<&'a [u8]> {
        let mark = format!("--{}", self.param("content-type", "boundary"));
        let (mut out, mut from, mut at) = (vec![], None, 0);
        while at < self.body.len() {
            let end = self.body[at..].iter().position(|b| *b == b'\n').map_or(self.body.len(), |n| at + n + 1);
            let line = self.body[at..end].trim_ascii_end();
            if line.starts_with(mark.as_bytes()) {
                if let Some(from) = from {
                    out.push(&self.body[from..at]);
                }
                from = Some(end);
                if line.ends_with(b"--") && line.len() > mark.len() {
                    return out;
                }
            }
            at = end;
        }
        // A mail that was cut off has no last mark.
        out.extend(from.map(|from| &self.body[from..]));
        out
    }

    /// The text of the part and whether it is plain text.
    fn read(&self, deep: u8) -> Option<(String, bool)> {
        let kind = self.header("content-type").split(';').next().unwrap_or_default().trim().to_lowercase();
        if self.header("content-disposition").to_lowercase().starts_with("attachment") || deep > DEEP {
            return None;
        }
        if kind.starts_with("multipart/") {
            let parts: Vec<(String, bool)> = self.inside().into_iter().filter_map(|p| Part::new(p).read(deep + 1)).collect();
            if kind == "multipart/alternative" {
                return parts.iter().find(|p| p.1 && !p.0.trim().is_empty()).or_else(|| parts.last()).cloned();
            }
            let all: Vec<String> = parts.into_iter().map(|p| p.0).collect();
            return (!all.is_empty()).then(|| (all.join("\n\n"), true));
        }
        match kind.as_str() {
            "text/html" => Some((strip(&self.text()), false)),
            "" | "text/plain" => Some((self.text(), true)),
            _ => None,
        }
    }
}

/// The words of a page without its tags.
fn strip(html: &str) -> String {
    let (mut out, mut left) = (String::new(), html);
    while let Some(at) = left.find('<') {
        out.push_str(&left[..at].split_whitespace().collect::<Vec<_>>().join(" "));
        let rest = &left[at..];
        let name: String = rest[1..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '/').collect::<String>().to_lowercase();
        let end = match name.as_str() {
            "style" | "script" | "head" => rest.to_ascii_lowercase().find(&format!("</{name}")).map(|n| n + 1),
            _ => Some(0),
        };
        match name.trim_matches('/') {
            "br" | "p" | "div" | "tr" | "li" | "h1" | "h2" | "h3" | "table" => out.push('\n'),
            "td" | "th" => out.push('\t'),
            _ => out.push(' '),
        }
        let Some(close) = end.and_then(|from| rest[from..].find('>').map(|n| from + n + 1)) else {
            left = "";
            break;
        };
        left = &rest[close..];
    }
    out.push_str(left.trim());
    let named = [("&nbsp;", " "), ("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&amp;", "&")];
    let text = named.iter().fold(out, |t, (from, to)| t.replace(from, to));
    let mut lines: Vec<&str> = vec![];
    for line in text.lines().map(str::trim) {
        if !(line.is_empty() && lines.last().is_none_or(|l| l.is_empty())) {
            lines.push(line);
        }
    }
    lines.join("\n")
}

/// A saved mail as text: who wrote it, when, about what, and what it says.
pub fn read(bytes: &[u8]) -> String {
    let mail = Part::new(bytes);
    let head: Vec<String> = ["From", "Date", "Subject"].iter().map(|n| (n, header_text(mail.header(&n.to_lowercase())))).filter(|(_, v)| !v.is_empty()).map(|(n, v)| format!("{n}: {v}")).collect();
    let body = mail.read(0).map(|b| b.0).unwrap_or_default();
    format!("{}\n\n{}", head.join("\n"), body.replace("\r\n", "\n").trim())
}

pub struct Letter {
    pub from: (String, String),
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub subject: String,
    pub body: String,
    pub files: Vec<(String, Vec<u8>)>,
}

/// One line, whatever was typed: a line break in a header would begin another header.
fn one_line(text: &str) -> String {
    text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().to_string()
}

/// Plain when it can be, else in encoded words of 75 characters at most.
fn encoded(text: &str) -> String {
    let text = one_line(text);
    if text.is_ascii() && !text.contains("=?") && text.len() < 900 {
        return text;
    }
    let mut words = vec![String::new()];
    for c in text.chars() {
        if words.last().is_some_and(|w| w.len() + c.len_utf8() > 45) {
            words.push(String::new());
        }
        if let Some(w) = words.last_mut() {
            w.push(c);
        }
    }
    words.iter().map(|w| format!("=?UTF-8?B?{}?=", BASE64.encode(w))).collect::<Vec<_>>().join("\r\n ")
}

fn address(name: &str, mail: &str) -> String {
    let (name, mail) = (one_line(name), one_line(mail));
    match name.as_str() {
        "" => mail,
        name if name.chars().all(|c| c.is_ascii_alphanumeric() || c == ' ') => format!("{name} <{mail}>"),
        name if name.is_ascii() => format!("\"{}\" <{mail}>", name.replace(['"', '\\'], "")),
        name => format!("{} <{mail}>", encoded(name)),
    }
}

fn wrapped(bytes: &[u8]) -> String {
    let text = BASE64.encode(bytes);
    let mut out = String::with_capacity(text.len() + text.len() / 38 + 2);
    for line in text.as_bytes().chunks(76) {
        out.push_str(&String::from_utf8_lossy(line));
        out.push_str("\r\n");
    }
    out
}

fn percent(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn kind_of(name: &str) -> &'static str {
    match name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).as_deref() {
        Some("pdf") => "application/pdf",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("xlsx") => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        _ => "application/octet-stream",
    }
}

/// The mail as it goes to the server. Who gets a blind copy is not in it. `mark` is unlike any other mail's.
pub fn write(l: &Letter, mark: &str, date: &str) -> String {
    let domain = l.from.1.rsplit_once('@').map_or("localhost", |(_, d)| d);
    let to = |all: &[String]| all.iter().map(|m| one_line(m)).collect::<Vec<_>>().join(",\r\n ");
    let mut out = format!("Date: {date}\r\nFrom: {}\r\nTo: {}\r\n", address(&l.from.0, &l.from.1), to(&l.to));
    if !l.cc.is_empty() {
        out.push_str(&format!("Cc: {}\r\n", to(&l.cc)));
    }
    out.push_str(&format!("Message-ID: <{mark}@{}>\r\nSubject: {}\r\nMIME-Version: 1.0\r\n", one_line(domain), encoded(&l.subject)));
    let text = format!("Content-Type: text/plain; charset=UTF-8\r\nContent-Transfer-Encoding: base64\r\n\r\n{}", wrapped(l.body.replace("\r\n", "\n").replace('\n', "\r\n").as_bytes()));
    if l.files.is_empty() {
        return out + &text;
    }
    let line = format!("part-{mark}");
    out.push_str(&format!("Content-Type: multipart/mixed; boundary=\"{line}\"\r\n\r\n--{line}\r\n{text}"));
    for (name, bytes) in &l.files {
        let name = one_line(name).replace('"', "'");
        out.push_str(&format!(
            "--{line}\r\nContent-Type: {}; name=\"{}\"\r\nContent-Transfer-Encoding: base64\r\nContent-Disposition: attachment;\r\n filename*=UTF-8''{}\r\n\r\n{}",
            kind_of(&name), encoded(&name), percent(&name), wrapped(bytes)
        ));
    }
    out + &format!("--{line}--\r\n")
}
