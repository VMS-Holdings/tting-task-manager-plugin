//! A file or a mail as text, with what is attached: only as much of the mail formats as reports come in.
use base64::Engine;
use base64::alphabet::STANDARD;
use base64::engine::DecodePaddingMode;
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig};
use encoding_rs::{EUC_KR, Encoding, GB18030, SHIFT_JIS, UTF_8, UTF_16BE, UTF_16LE, WINDOWS_1252};

/// Parts of a mail, and parts inside of parts.
const MOST_PARTS: usize = 200;
const DEEPEST: usize = 8;

#[derive(Debug, Default)]
pub struct Letter {
    pub text: String,
    /// Name and bytes.
    pub files: Vec<(String, Vec<u8>)>,
}

/// Text of an unknown encoding.
pub fn decode(bytes: &[u8]) -> String {
    let marked = [
        (&b"\xef\xbb\xbf"[..], UTF_8),
        (&b"\xff\xfe"[..], UTF_16LE),
        (&b"\xfe\xff"[..], UTF_16BE),
    ];
    if let Some((mark, e)) = marked.iter().find(|(m, _)| bytes.starts_with(m)) {
        return e
            .decode_without_bom_handling(&bytes[mark.len()..])
            .0
            .into_owned();
    }
    if let Ok(t) = std::str::from_utf8(bytes) {
        return t.to_string();
    }
    // A sign like ° stands alone among plain letters; the letters of East Asia come in pairs.
    let high = |i: usize| bytes.get(i).is_some_and(|b| *b >= 0x80);
    let alone = (0..bytes.len()).all(|i| !high(i) || (!high(i + 1) && (i == 0 || !high(i - 1))));
    let guesses: &[&'static Encoding] = if alone {
        &[WINDOWS_1252]
    } else {
        &[EUC_KR, SHIFT_JIS, GB18030]
    };
    let fits = |e: &&'static Encoding| {
        e.decode_without_bom_handling_and_without_replacement(bytes)
            .map(|t| t.into_owned())
    };
    guesses
        .iter()
        .find_map(fits)
        .unwrap_or_else(|| WINDOWS_1252.decode(bytes).0.into_owned())
}

fn in_charset(bytes: &[u8], name: Option<&str>) -> String {
    match name.and_then(|n| Encoding::for_label(n.trim().as_bytes())) {
        Some(e) => e.decode(bytes).0.into_owned(),
        None => decode(bytes),
    }
}

fn base64(bytes: &[u8]) -> Vec<u8> {
    let forgiving = GeneralPurpose::new(
        &STANDARD,
        GeneralPurposeConfig::new()
            .with_decode_padding_mode(DecodePaddingMode::Indifferent)
            .with_decode_allow_trailing_bits(true),
    );
    let mut plain: Vec<u8> = bytes
        .iter()
        .copied()
        .filter(|b| b.is_ascii_alphanumeric() || *b == b'+' || *b == b'/')
        .collect();
    // One letter too many is what a cut leaves.
    if plain.len() % 4 == 1 {
        plain.pop();
    }
    forgiving.decode(plain).unwrap_or_default()
}

fn quoted_printable(bytes: &[u8], in_header: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let hex = |b: Option<&u8>| b.and_then(|b| char::from(*b).to_digit(16)).map(|d| d as u8);
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'=' => {
                let rest = &bytes[i + 1..];
                if let (Some(a), Some(b)) = (hex(rest.first()), hex(rest.get(1))) {
                    out.push(a * 16 + b);
                    i += 3;
                } else if let Some(end) = rest
                    .iter()
                    .position(|b| *b == b'\n')
                    .filter(|e| rest[..*e].iter().all(u8::is_ascii_whitespace))
                {
                    i += end + 2;
                } else {
                    out.push(b'=');
                    i += 1;
                }
            }
            b'_' if in_header => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    out
}

/// `=?utf-8?B?…?=`
fn header_text(value: &str) -> String {
    let mut out = String::new();
    let mut rest = value;
    let mut coded = false;
    while let Some(at) = rest.find("=?") {
        let mut parts = rest[at + 2..].splitn(4, '?');
        let (Some(set), Some(how), Some(body), Some(tail)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            break;
        };
        let Some(tail) = tail.strip_prefix('=') else {
            break;
        };
        // White space between two coded words is not there.
        if !(coded && rest[..at].trim().is_empty()) {
            out.push_str(&rest[..at]);
        }
        let bytes = if how.eq_ignore_ascii_case("b") {
            base64(body.as_bytes())
        } else {
            quoted_printable(body.as_bytes(), true)
        };
        out.push_str(&in_charset(
            &bytes,
            Some(set.split('*').next().unwrap_or(set)),
        ));
        coded = true;
        rest = tail;
    }
    out.push_str(rest);
    out
}

struct Head(Vec<(String, String)>);

impl Head {
    fn get(&self, name: &str) -> &str {
        self.0
            .iter()
            .find(|(k, _)| k == name)
            .map_or("", |(_, v)| v.as_str())
    }

    /// `charset` out of `text/plain; charset="utf-8"`.
    fn param(&self, header: &str, name: &str) -> Option<String> {
        let mut rest = self.get(header);
        while let Some(at) = rest.find(';') {
            rest = rest[at + 1..].trim_start();
            let (key, value) = rest.split_once('=')?;
            let value = value.trim_start();
            let text = match value.strip_prefix('"') {
                Some(v) => v.split('"').next().unwrap_or(v),
                None => value.split(';').next().unwrap_or(value).trim(),
            };
            let key = key.trim().to_lowercase();
            if key == name {
                return Some(header_text(text));
            }
            // filename*=UTF-8''%ED%95%9C
            if key.trim_end_matches('*').trim_end_matches("*0") == name && text.contains("''") {
                let (set, coded) = text.split_once("''")?;
                return Some(in_charset(
                    &quoted_printable(coded.replace('%', "=").as_bytes(), false),
                    Some(set),
                ));
            }
            rest = &value[value.strip_prefix('"').map_or(0, |_| text.len() + 1)..];
        }
        None
    }
}

/// The headers and where the body begins. None: this does not begin with headers.
fn head(bytes: &[u8]) -> Option<(Head, usize)> {
    let mut out: Vec<(String, String)> = vec![];
    let mut at = 0;
    while at < bytes.len() {
        let end = bytes[at..]
            .iter()
            .position(|b| *b == b'\n')
            .map_or(bytes.len(), |e| at + e + 1);
        let line = decode(&bytes[at..end]);
        let line = line.trim_end_matches(['\r', '\n']);
        at = end;
        if line.is_empty() {
            return Some((Head(out), at));
        }
        if line.starts_with([' ', '\t']) {
            let last = out.last_mut()?;
            last.1.push(' ');
            last.1.push_str(line.trim());
            continue;
        }
        let (name, value) = line.split_once(':')?;
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            // `From someone Mon …` of a mail box.
            if out.is_empty() && line.starts_with("From ") {
                continue;
            }
            return None;
        }
        out.push((name.to_lowercase(), value.trim().to_string()));
    }
    Some((Head(out), at))
}

fn without_tags(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at].replace(['\r', '\n'], " "));
        let tag = rest[at + 1..].to_ascii_lowercase();
        let name: String = tag
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '/' || *c == '!')
            .collect();
        if [
            "br", "/p", "/div", "/tr", "/li", "br/", "/h1", "/h2", "/h3", "/pre",
        ]
        .contains(&name.as_str())
        {
            out.push('\n');
        } else if name == "/td" || name == "/th" {
            out.push(' ');
        }
        // What stands in these is not for reading.
        let close = ["style", "script", "head"]
            .iter()
            .find(|n| **n == name)
            .map(|n| format!("</{n}"));
        let from = close.and_then(|c| tag.find(&c)).unwrap_or(0);
        rest = match tag[from..].find('>') {
            Some(e) => &rest[at + 1 + from + e + 1..],
            None => "",
        };
    }
    out.push_str(rest);
    for (code, sign) in [
        ("&nbsp;", " "),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&deg;", "°"),
        ("&amp;", "&"),
    ] {
        out = out.replace(code, sign);
    }
    out
}

fn part(bytes: &[u8], depth: usize, count: &mut usize, out: &mut Letter) {
    *count += 1;
    if depth > DEEPEST || *count > MOST_PARTS {
        return;
    }
    let Some((head, at)) = head(bytes) else {
        return;
    };
    let body = &bytes[at..];
    let kind = head
        .get("content-type")
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_lowercase();
    if let Some(edge) = head
        .param("content-type", "boundary")
        .filter(|b| kind.starts_with("multipart/") && !b.is_empty())
    {
        let texts = pieces(body, &edge);
        if kind == "multipart/alternative" {
            // The same words twice: the plain ones when there are any.
            let each: Vec<Letter> = texts
                .iter()
                .map(|p| {
                    let mut one = Letter::default();
                    part(p, depth + 1, count, &mut one);
                    one
                })
                .collect();
            let best = each
                .iter()
                .find(|l| !l.text.trim().is_empty())
                .map(|l| l.text.clone())
                .unwrap_or_default();
            out.text.push_str(&best);
            out.files.extend(each.into_iter().flat_map(|l| l.files));
        } else {
            for p in texts {
                part(p, depth + 1, count, out);
            }
        }
        return;
    }
    let how = head.get("content-transfer-encoding").trim().to_lowercase();
    let plain = match how.as_str() {
        "base64" => base64(body),
        "quoted-printable" => quoted_printable(body, false),
        _ => body.to_vec(),
    };
    let name = head
        .param("content-disposition", "filename")
        .or_else(|| head.param("content-type", "name"));
    let attached = name.is_some()
        || head
            .get("content-disposition")
            .to_lowercase()
            .starts_with("attachment");
    let charset = head.param("content-type", "charset");
    if kind == "message/rfc822" {
        let inner = read(&plain);
        out.text.push_str(&inner.text);
        out.files.extend(inner.files);
    } else if attached {
        out.files.push((name.unwrap_or_default(), plain));
    } else if kind.is_empty() || kind.starts_with("text/") {
        let text = in_charset(&plain, charset.as_deref());
        let text = if kind == "text/html" {
            without_tags(&text)
        } else {
            text
        };
        out.text.push_str(&text);
        out.text.push('\n');
    }
}

fn pieces<'a>(body: &'a [u8], edge: &str) -> Vec<&'a [u8]> {
    let mark = format!("--{edge}").into_bytes();
    let mut starts = vec![];
    let mut at = 0;
    while at < body.len() {
        let end = body[at..]
            .iter()
            .position(|b| *b == b'\n')
            .map_or(body.len(), |e| at + e + 1);
        if body[at..end].starts_with(&mark) {
            starts.push((at, end, body[at + mark.len()..end].starts_with(b"--")));
        }
        at = end;
    }
    let stop = |i: usize| starts.get(i + 1).map_or(body.len(), |n| n.0);
    starts
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.2)
        .map(|(i, s)| &body[s.1..stop(i).max(s.1)])
        .collect()
}

/// A saved mail when the bytes are one, else the bytes as text.
pub fn read(bytes: &[u8]) -> Letter {
    let known = [
        "mime-version",
        "content-type",
        "received",
        "message-id",
        "return-path",
    ];
    match head(bytes).filter(|(h, _)| known.iter().any(|k| !h.get(k).is_empty())) {
        Some((h, _)) => {
            let mut out = Letter::default();
            let subject = header_text(h.get("subject"));
            if !subject.is_empty() {
                out.text = format!("Subject: {subject}\n\n");
            }
            part(bytes, 0, &mut 0, &mut out);
            out
        }
        None => Letter {
            text: decode(bytes),
            files: vec![],
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_mail_of_several_parts() {
        let korean = EUC_KR.encode("비고: 이상 없음").0.into_owned();
        let coded = base64::prelude::BASE64_STANDARD.encode(&korean);
        let mail = format!(
            "Received: by x\r\nSubject: =?utf-8?B?64Kg7JSo?=\r\n =?utf-8?Q?_NOON_=C2=B0?=\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed;\r\n boundary=\"a b\"\r\n\r\npreamble\r\n--a b\r\n\
            Content-Type: multipart/alternative; boundary=in\r\n\r\n--in\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\nDIST 328 =\r\nNM =C2=B0\r\n\
            --in\r\nContent-Type: text/html\r\n\r\n<p>DIST 1</p>\r\n--in--\r\n--a b\r\nContent-Type: text/plain; charset=\"euc-kr\"\r\nContent-Transfer-Encoding: base64\r\n\r\n{coded}\r\n\
            --a b\r\nContent-Type: application/zip\r\nContent-Disposition: attachment; filename*=UTF-8''%ED%95%9C.zip\r\nContent-Transfer-Encoding: base64\r\n\r\nUEsDBA==\r\n--a b--\r\n"
        );
        let l = read(mail.as_bytes());
        assert!(l.text.starts_with("Subject: 날씨 NOON °\n"), "{}", l.text);
        assert!(
            l.text.contains("DIST 328 NM °")
                && !l.text.contains("DIST 1")
                && l.text.contains("비고: 이상 없음")
                && !l.text.contains("preamble"),
            "{}",
            l.text
        );
        assert_eq!(l.files, [("한.zip".to_string(), b"PK\x03\x04".to_vec())]);
    }

    #[test]
    fn guesses_an_encoding() {
        assert_eq!(decode(b"POS 03\xb045N"), "POS 03°45N");
        assert_eq!(decode(&EUC_KR.encode("정오 보고").0), "정오 보고");
        assert_eq!(decode(b"\xff\xfeA\x00"), "A");
        assert_eq!(
            read("Subject: NOON\nDIST: 5".as_bytes()).text,
            "Subject: NOON\nDIST: 5"
        );
    }

    #[test]
    fn a_page_reads_as_lines() {
        let html = "<html><head><style>p{}</style></head><body><table><tr><td>DIST</td><td>328&nbsp;NM</td></tr><tr><td>ROB</td></tr></table>a &amp; b</body></html>";
        let text = without_tags(html);
        assert_eq!(
            text.split_whitespace().collect::<Vec<_>>().join(" "),
            "DIST 328 NM ROB a & b"
        );
        assert!(text.contains("NM \n"));
    }
}
