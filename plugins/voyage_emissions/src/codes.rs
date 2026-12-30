//! Text of files that are not UTF-8: the old encodings of Korean, Japanese and Chinese, and Windows-1252 for the rest.
/// The 94 by 94 characters of KS X 1001, JIS X 0208 and GB 2312.
const KO: &str = include_str!("codes/ko.txt");
const JA: &str = include_str!("codes/ja.txt");
const ZH: &str = include_str!("codes/zh.txt");
const HOLE: char = '\u{fffd}';
const W1252: [char; 32] = [
    '€', HOLE, '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', HOLE, 'Ž', HOLE, HOLE, '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', HOLE, 'ž', 'Ÿ',
];

fn western(b: u8) -> char {
    if (0x80..0xa0).contains(&b) { W1252[b as usize - 0x80] } else { b as char }
}

fn utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> String {
    String::from_utf16_lossy(&bytes.as_chunks::<2>().0.iter().map(|p| unit(*p)).collect::<Vec<_>>())
}

struct Plane {
    rows: Vec<Vec<char>>,
    /// The Hangul that KS X 1001 leaves out, in the order CP949 adds them.
    more: Vec<char>,
}

impl Plane {
    fn of(text: &str) -> Plane {
        Plane { rows: text.split('\n').map(|l| l.chars().collect()).collect(), more: vec![] }
    }

    fn at(&self, row: usize, col: usize) -> char {
        self.rows.get(row).and_then(|r| r.get(col)).copied().unwrap_or(HOLE)
    }
}

fn korean() -> Plane {
    let mut p = Plane::of(KO);
    let had: std::collections::HashSet<char> = KO.chars().collect();
    p.more = ('가'..='힣').filter(|c| !had.contains(c)).collect();
    p
}

/// Where CP949 puts the Hangul it adds: 178 to a row up to 0xA0, then 84.
fn added(a: u8, b: u8) -> Option<usize> {
    let col = match b {
        0x41..=0x5a => b - 0x41,
        0x61..=0x7a => b - 0x61 + 26,
        0x81..=0xfe => b - 0x81 + 52,
        _ => return None,
    } as usize;
    match a {
        0x81..=0xa0 => Some((a - 0x81) as usize * 178 + col),
        0xa1..=0xc6 if col < 84 => Some(32 * 178 + (a - 0xa1) as usize * 84 + col),
        _ => None,
    }
}

fn pair(lang: &str, p: &Plane, a: u8, b: u8) -> Option<char> {
    let c = match lang {
        "ja" => {
            let (hi, lo) = (if a >= 0xe0 { a.checked_sub(0xc1)? } else { a.checked_sub(0x81)? } as usize, match b {
                0x40..=0x7e => b - 0x40,
                0x80..=0xfc => b - 0x41,
                _ => return None,
            } as usize);
            p.at(hi * 2 + lo / 94, lo % 94)
        }
        _ if a >= 0xa1 && b >= 0xa1 => p.at((a - 0xa1) as usize, (b - 0xa1) as usize),
        "ko" => *p.more.get(added(a, b)?)?,
        _ => HOLE,
    };
    Some(c)
}

/// `lang`: the language of the screen, which says what an old file most likely is in.
pub fn read(bytes: &[u8], lang: &str) -> String {
    match bytes {
        [0xef, 0xbb, 0xbf, rest @ ..] => return String::from_utf8_lossy(rest).into_owned(),
        [0xff, 0xfe, rest @ ..] => return utf16(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => return utf16(rest, u16::from_be_bytes),
        _ => {}
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    let lang = lang.get(..2).unwrap_or_default();
    let plane = match lang {
        "ko" => korean(),
        "ja" => Plane::of(JA),
        "zh" => Plane::of(ZH),
        _ => return bytes.iter().map(|b| western(*b)).collect(),
    };
    let mut out = String::new();
    let mut i = 0;
    while i < bytes.len() {
        let a = bytes[i];
        i += 1;
        if a < 0x80 {
            out.push(a as char);
        } else if lang == "ja" && (0xa1..=0xdf).contains(&a) {
            // Half-width katakana.
            out.push(char::from_u32(0xff61 + (a - 0xa1) as u32).unwrap_or(HOLE));
        } else {
            let c = bytes.get(i).and_then(|b| pair(lang, &plane, a, *b));
            i += usize::from(c.is_some());
            out.push(c.unwrap_or(HOLE));
        }
    }
    out
}

/// None when it is not base64.
pub fn base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut n) = (0u32, 0);
    for b in text.bytes().filter(|b| !b.is_ascii_whitespace() && *b != b'=') {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        (bits, n) = (bits << 6 | u32::from(v), n + 6);
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
            bits &= (1 << n) - 1;
        }
    }
    Some(out)
}
