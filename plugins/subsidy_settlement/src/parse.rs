//! Dates, amounts and names as people write them.
use chrono::{Datelike, Local, NaiveDate};
use std::ops::Range;

pub const MONEY_MAX: i64 = 999_999_999_999;

#[derive(Debug, Clone, PartialEq)]
pub enum Money {
    Empty,
    Won(i64),
    Bad,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    pub iso: String,
    /// The year was not written and the project period does not settle it.
    pub unsure: bool,
}

/// Something found in a text and where.
#[derive(Debug, Clone, PartialEq)]
pub struct Seen<T> {
    pub at: Range<usize>,
    pub val: T,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Won {
    pub won: i64,
    /// Written as money: a comma, a currency sign or a unit.
    pub sure: bool,
}

/// macOS hands over file names with Hangul split into its letters.
pub fn nfc(s: &str) -> String {
    let mut out: Vec<char> = Vec::with_capacity(s.len());
    for c in s.chars() {
        let last = out.last().map_or(0, |c| *c as u32);
        let n = c as u32;
        let joined = match n {
            0x1161..=0x1175 if (0x1100..=0x1112).contains(&last) => Some(0xAC00 + ((last - 0x1100) * 21 + n - 0x1161) * 28),
            0x11A8..=0x11C2 if (0xAC00..=0xD7A3).contains(&last) && (last - 0xAC00).is_multiple_of(28) => Some(last + n - 0x11A7),
            _ => None,
        };
        match joined.and_then(char::from_u32) {
            Some(c) => *out.last_mut().unwrap_or(&mut ' ') = c,
            None => out.push(c),
        }
    }
    out.into_iter().collect()
}

/// Full-width signs to the plain ones.
fn plain(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            '\u{3000}' | '\u{A0}' => ' ',
            '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
            c => c,
        })
        .collect()
}

pub fn digits(s: &str) -> String {
    plain(s).chars().filter(char::is_ascii_digit).collect()
}

/// A number with or without commas at the start: its value and length.
fn number(s: &str) -> Option<(i64, usize)> {
    let run = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let mut len = run(s);
    if len == 0 {
        return None;
    }
    if len <= 3 {
        while s[len..].starts_with(',') && run(&s[len + 1..]) == 3 {
            len += 4;
        }
    }
    Some((s[..len].replace(',', "").parse().ok()?, len))
}

pub fn money(s: &str) -> Money {
    let t: String = plain(&nfc(s)).chars().filter(|c| !c.is_whitespace()).collect();
    let t = t.trim_start_matches(['₩', '￦', '\\']).trim_end_matches('정');
    let t = t.strip_suffix('원').unwrap_or(t);
    let t = t.trim_start_matches(['₩', '￦', '\\']);
    // An accounting sheet shows zero as a dash.
    if t.is_empty() || t == "-" {
        return Money::Empty;
    }
    match number(t) {
        Some((n, len)) if len == t.len() && n <= MONEY_MAX => Money::Won(n),
        _ => Money::Bad,
    }
}

struct Ymd {
    y: Option<i32>,
    m: u32,
    d: u32,
    unsure: bool,
}

fn run(s: &str) -> (u32, usize) {
    let len = s.bytes().take_while(u8::is_ascii_digit).count();
    (s[..len.min(9)].parse().unwrap_or(0), len)
}

/// Goes over one separator: a sign or the Korean word for the part before it.
fn over(s: &str, word: char) -> Option<(char, &str)> {
    let t = s.trim_start_matches(' ');
    let c = t.chars().next()?;
    if c == word || matches!(c, '.' | '/' | '-') {
        return Some((c, t[c.len_utf8()..].trim_start_matches(' ')));
    }
    (t.len() < s.len()).then_some((' ', t))
}

fn full(y: i32, m: u32, d: u32) -> Option<Ymd> {
    let y = if y < 100 { y + 2000 } else { y };
    NaiveDate::from_ymd_opt(y, m, d).filter(|_| (1900..2200).contains(&y)).map(|_| Ymd { y: Some(y), m, d, unsure: false })
}

/// The date a text starts with and its length. `loose` also takes `5.12` and `5-12`, which in running text are more often something else.
fn lead(s: &str, loose: bool) -> Option<(Ymd, usize)> {
    let at = |rest: &str| s.len() - rest.len();
    let (a, len) = run(s);
    let rest = &s[len..];
    let next = rest.chars().next();
    if matches!(len, 8 | 12 | 14) {
        let n: u64 = s[..8].parse().ok()?;
        let numbered = next == Some('-') && rest[1..].starts_with(|c: char| c.is_ascii_alphanumeric());
        if numbered || next.is_some_and(|c| c.is_ascii_alphanumeric()) {
            return None;
        }
        return full((n / 10000) as i32, (n / 100 % 100) as u32, (n % 100) as u32).filter(|x| x.y >= Some(1900)).map(|d| (d, len));
    }
    let part = |s: &str| {
        let (n, len) = run(s);
        (1..=2).contains(&len).then_some((n, len))
    };
    // The day, its closing word or dot, and nothing that makes it a longer number.
    let close = |rest: &str| -> Option<usize> {
        if rest.starts_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
        let word = rest.trim_start_matches(' ');
        if let Some(r) = word.strip_prefix('일') {
            return Some(at(r));
        }
        if rest.starts_with(['-', '/', '.']) && rest[1..].starts_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
        Some(at(rest))
    };
    if len == 4 || (len == 2 && over(rest, '년').is_some_and(|x| x.0 != ' ')) {
        let ymd = || {
            let (sep, r) = over(rest, '년')?;
            let (m, n) = part(r)?;
            let (sep2, r) = over(&r[n..], '월')?;
            let (d, n) = part(r)?;
            // `5-12` after a year needs the same sign twice, `3/2.5` is no date.
            if (sep == '년') != (sep2 == '월') || (sep != '년' && sep != sep2) {
                return None;
            }
            Some((full(a as i32, m, d), close(&r[n..])?))
        };
        if let Some((found, end)) = ymd() {
            if let Some(d) = found {
                return Some((d, end));
            }
            if len == 4 {
                return None;
            }
        }
        if len == 4 {
            return None;
        }
    }
    if !(1..=2).contains(&len) {
        return None;
    }
    let (sep, r) = over(rest, '월').filter(|x| x.0 != ' ')?;
    let (b, n) = part(r)?;
    let after = &r[n..];
    if sep != '월' && after.starts_with(sep) {
        let (y, n) = run(&after[1..]);
        if n != 4 || after[1 + n..].starts_with(|c: char| c.is_ascii_digit() || c == sep) {
            return None;
        }
        let (us, eu) = (full(y as i32, a, b), full(y as i32, b, a));
        let both = us.is_some() && eu.is_some() && a != b;
        return us.or(eu).map(|d| (Ymd { unsure: both, ..d }, at(&after[1 + n..])));
    }
    if sep == '월' && !after.trim_start_matches(' ').starts_with('일') {
        return None;
    }
    if !(loose || matches!(sep, '월' | '/')) {
        return None;
    }
    // A leap year lets 2/29 through; the year decides later.
    NaiveDate::from_ymd_opt(2024, a, b)?;
    Some((Ymd { y: None, m: a, d: b, unsure: false }, close(after)?))
}

fn iso(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

/// Without a year: the one year that falls in the project period, or the year it starts, marked unsure.
fn settle(x: Ymd, start: &str, end: &str) -> Option<Day> {
    if let Some(y) = x.y {
        return Some(Day { iso: NaiveDate::from_ymd_opt(y, x.m, x.d)?.to_string(), unsure: x.unsure });
    }
    let (from, to) = (iso(start), iso(end));
    let first = from.or(to).map_or_else(|| Local::now().year(), |d| d.year());
    if let (Some(from), Some(to)) = (from, to) {
        let years = from.year()..=to.year().min(from.year() + 50);
        let fits: Vec<NaiveDate> = years.filter_map(|y| NaiveDate::from_ymd_opt(y, x.m, x.d)).filter(|d| (from..=to).contains(d)).collect();
        if let [only] = fits[..] {
            return Some(Day { iso: only.to_string(), unsure: false });
        }
    }
    Some(Day { iso: NaiveDate::from_ymd_opt(first, x.m, x.d)?.to_string(), unsure: true })
}

/// One cell or one typed value. A time after the date is dropped.
pub fn date(s: &str, start: &str, end: &str) -> Option<Day> {
    let t = plain(&nfc(s));
    let t = t.trim().trim_start_matches(['\'', '’', '‘']);
    let whole = t.split('.').next().unwrap_or_default();
    let all_digits = t.bytes().all(|b| b.is_ascii_digit() || b == b'.') && t.matches('.').count() <= 1;
    if all_digits && whole.len() == 5 {
        // Excel counts days from 1899-12-30.
        let day = NaiveDate::from_ymd_opt(1899, 12, 30)?.checked_add_signed(chrono::Duration::days(whole.parse().ok()?))?;
        return Some(Day { iso: day.to_string(), unsure: false });
    }
    if all_digits && t.len() == 6 {
        let n: u32 = t.parse().ok()?;
        return full((n / 10000) as i32, n / 100 % 100, n % 100).and_then(|x| settle(x, start, end));
    }
    let (found, len) = lead(t, true)?;
    let time = |c: char| c.is_ascii_digit() || c.is_whitespace() || ":.,()+TZAPMapm시분초오전후월화수목금토일요".contains(c);
    if !t[len..].chars().all(time) {
        return None;
    }
    settle(found, start, end)
}

/// Every date in a text, in order.
pub fn dates(text: &str, start: &str, end: &str, loose: bool) -> Vec<Seen<Day>> {
    let mut out = Vec::new();
    let (mut at, mut prev) = (0, ' ');
    while let Some(c) = text[at..].chars().next() {
        let begins = c.is_ascii_digit() && !(prev.is_ascii_alphanumeric() || matches!(prev, '-' | '.' | '/' | ','));
        if begins && let Some((x, len)) = lead(&text[at..], loose) && let Some(val) = settle(x, start, end) {
            out.push(Seen { at: at..at + len, val });
            prev = text[at..at + len].chars().last().unwrap_or(' ');
            at += len;
            continue;
        }
        prev = c;
        at += c.len_utf8();
    }
    out
}

/// `5백만`, `1억 5천만`, `일백만`: value and length. Needs a unit above the ones.
fn units(s: &str) -> Option<(i64, usize)> {
    let (mut total, mut part, mut num, mut unit) = (0i64, 0i64, None::<i64>, false);
    let (mut at, mut end) = (0, 0);
    while let Some(c) = s[at..].chars().next() {
        if c.is_ascii_digit() {
            let (n, len) = number(&s[at..])?;
            if num.replace(n).is_some() {
                break;
            }
            at += len;
            end = at;
            continue;
        }
        if let Some(n) = "일이삼사오육칠팔구".chars().position(|x| x == c) {
            if num.is_some() {
                break;
            }
            num = Some(n as i64 + 1);
        } else if let Some(n) = "십백천".chars().position(|x| x == c) {
            part = part.checked_add(num.take().unwrap_or(1).checked_mul(10i64.pow(n as u32 + 1))?)?;
            unit = true;
        } else if let Some(n) = "만억".chars().position(|x| x == c) {
            let sum = (part + num.take().unwrap_or(0)).max(1);
            total = total.checked_add(sum.checked_mul(10_000i64.pow(n as u32 + 1))?)?;
            part = 0;
            unit = true;
        } else if c == ' ' && s[at + 1..].starts_with(|c: char| c.is_ascii_digit() || "일이삼사오육칠팔구".contains(c)) && num.is_none() && unit {
            at += 1;
            continue;
        } else {
            break;
        }
        at += c.len_utf8();
        end = at;
    }
    let sum = total.checked_add(part)?.checked_add(num.unwrap_or(0))?;
    (unit && sum > 0).then_some((sum, end))
}

/// Every whole amount in a text. Parts of dates, phone and business numbers, percents and fractions are left out.
pub fn moneys(text: &str) -> Vec<Seen<Won>> {
    let mut out = Vec::new();
    let (mut at, mut prev, mut before) = (0, ' ', ' ');
    while let Some(c) = text[at..].chars().next() {
        let mut step = c.len_utf8();
        let signed = matches!(prev, '△' | '▲') || (prev == '-' && !before.is_ascii_digit());
        let joined = prev.is_ascii_alphanumeric() || matches!(prev, '.' | ',') || (prev == '-' && before.is_ascii_digit());
        let rest = &text[at..];
        if c.is_ascii_digit() && !joined {
            let found = units(rest).map(|(n, len)| (n, len, true)).or_else(|| number(rest).map(|(n, len)| (n, len, false)));
            step = rest.bytes().take_while(|b| b.is_ascii_digit() || *b == b',').count().max(1);
            if let Some((won, len, by_unit)) = found {
                step = len;
                let tail = &rest[len..];
                let near = tail.trim_start_matches(' ');
                let more = |c: char| tail.starts_with(c) && tail[1..].starts_with(|c: char| c.is_ascii_alphanumeric());
                let coin = matches!(prev, '₩' | '￦' | '\\') || near.starts_with('원');
                let part = more('.') || more('-') || more(',') || tail.starts_with(|c: char| c.is_ascii_alphanumeric()) || near.starts_with('%');
                if !part && !signed && won <= MONEY_MAX {
                    out.push(Seen { at: at..at + len, val: Won { won, sure: by_unit || coin || rest[..len].contains(',') } });
                }
            }
        } else if "일이삼사오육칠팔구십백천만".contains(c) && (!prev.is_alphanumeric() || prev == '금') && !text[..at].trim_end_matches([' ', ':', '：']).ends_with("단위")
            && let Some((won, len)) = units(rest) && rest[len..].trim_start_matches(' ').starts_with('원') && won <= MONEY_MAX {
                out.push(Seen { at: at..at + len, val: Won { won, sure: true } });
                step = len;
            }
        let gone = &rest[..step];
        let mut back = gone.chars().rev();
        let last = back.next().unwrap_or(' ');
        before = back.next().unwrap_or(prev);
        prev = last;
        at += step;
    }
    out
}

const COMPANY: [&str; 16] = ["(주)", "㈜", "주식회사", "(유)", "㈲", "유한회사", "(사)", "㈳", "사단법인", "(재)", "㈶", "재단법인", "유한책임회사", "(합)", "합자회사", "합명회사"];

/// Two spellings of one trader give the same key.
pub fn vendor_key(s: &str) -> String {
    let all: String = plain(&nfc(s)).chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
    let bare = COMPANY.iter().fold(all.clone(), |s, w| s.replace(w, ""));
    let bare: String = bare.chars().filter(|c| !"()[]{}<>「」".contains(*c)).collect();
    if bare.is_empty() { all } else { bare }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(s: &str, start: &str, end: &str) -> Option<(String, bool)> {
        date(s, start, end).map(|d| (d.iso, d.unsure))
    }

    #[test]
    fn money_as_written() {
        for (s, want) in [
            ("1,200원", Money::Won(1200)),
            (" ₩ 1,234,567 ", Money::Won(1_234_567)),
            ("１，２００", Money::Won(1200)),
            ("300000", Money::Won(300_000)),
            ("0", Money::Won(0)),
            ("999,999,999,999", Money::Won(MONEY_MAX)),
            ("1000000000000", Money::Bad),
            ("99999999999999999999999", Money::Bad),
            ("", Money::Empty),
            (" - ", Money::Empty),
            ("-1,200", Money::Bad),
            ("(1,200)", Money::Bad),
            ("△1,200", Money::Bad),
            ("1200.5", Money::Bad),
            ("1200.0", Money::Bad),
            ("1,20", Money::Bad),
            ("=1+2", Money::Bad),
            ("백원", Money::Bad),
        ] {
            assert_eq!(money(s), want, "{s}");
        }
    }

    #[test]
    fn dates_as_written() {
        let (a, b) = ("2026-03-01", "2026-12-31");
        for s in [
            "26.5.12", "2026년 5월 12일", "2026. 5. 12.", "5/12", "5월 12일", "5.12", "20260512", "260512", "2026-05-12", "2026/5/12", "46154", "46154.62", "2026-05-12 14:23:11", "2026.05.12(화) 오후 2:30",
            "2026-05-12T14:23:11+09:00", "20260512143022", "5/12 14:23", "'26.5.12", "26년 5월 12일", "5/12/2026", "2026 05 12", "２０２６．５．１２",
        ] {
            let got = day(s, a, b).unwrap_or_else(|| panic!("{s}"));
            assert_eq!(got.0, "2026-05-12", "{s}");
            assert_eq!(got.1, s == "5/12/2026", "{s}");
        }
        for s in ["2/30", "2026-02-30", "20260230", "26.2.30", "2026년 13월 1일", "", "내일", "2026-05", "5월", "2026-05-12 ~ 2026-05-14", "123-45-67890", "02-123-4567", "2026-05-123", "0/5", "1,200"] {
            assert_eq!(day(s, a, b), None, "{s}");
        }
    }

    #[test]
    fn a_missing_year() {
        assert_eq!(day("1/15", "2026-07-01", "2027-06-30"), Some(("2027-01-15".into(), false)));
        assert_eq!(day("8/15", "2026-07-01", "2027-06-30"), Some(("2026-08-15".into(), false)));
        // Both years fit, then none does: the year it starts.
        assert_eq!(day("8/15", "2026-07-01", "2027-12-31"), Some(("2026-08-15".into(), true)));
        assert_eq!(day("1/2", "2026-03-01", "2026-12-31"), Some(("2026-01-02".into(), true)));
        assert_eq!(day("2/29", "2026-03-01", "2026-12-31"), None);
        assert_eq!(day("2/29", "2027-03-01", "2028-12-31"), Some(("2028-02-29".into(), false)));
        assert_eq!(date("5/12", "", "").map(|d| d.unsure), Some(true));
    }

    #[test]
    fn dates_in_a_text() {
        let text = "작성일자 2026-05-12 승인 20260512-10000000-00000031 전화 02-123-4567 등록 123-45-67890 납품 5/20, 검수 5월 21일 비율 3.5 카드 20260522 14:20";
        let got: Vec<String> = dates(text, "2026-01-01", "2026-12-31", false).into_iter().map(|d| d.val.iso).collect();
        assert_eq!(got, ["2026-05-12", "2026-05-20", "2026-05-21", "2026-05-22"]);
        assert_eq!(&text[dates(text, "", "", false)[2].at.clone()], "5월 21일");
    }

    #[test]
    fn amounts_in_a_text() {
        let all = |s: &str| moneys(s).into_iter().map(|m| m.val.won).collect::<Vec<_>>();
        assert_eq!(all("5백만 원 이상"), [5_000_000]);
        assert_eq!(all("2천만원 이상, 500만원 미만, 1억 5천만원, 금일백만원정, 3만 원"), [20_000_000, 5_000_000, 150_000_000, 1_000_000, 30_000]);
        assert_eq!(all("공급가액 300,000 세액 30,000원 비율 30% 단가 10.5 등록 123-45-67890 환불 -5,000 △700"), [300_000, 30_000]);
        assert_eq!(all("(단위: 천원) 1,200"), [1200]);
        assert_eq!(all("202605121000000000000031"), Vec::<i64>::new());
        let text = "합계 1억 원";
        assert_eq!(&text[moneys(text)[0].at.clone()], "1억");
    }

    #[test]
    fn one_trader_two_spellings() {
        for s in ["(주) 가나인쇄", "㈜가나인쇄", "주식회사 가나 인쇄", "가나인쇄（주）", "[가나인쇄]"] {
            assert_eq!(vendor_key(s), "가나인쇄", "{s}");
        }
        assert_eq!(vendor_key("ABC Print"), vendor_key("abc print"));
        assert_ne!(vendor_key("가나인쇄"), vendor_key("가나문구"));
        assert_eq!(vendor_key("(주)"), "(주)");
        assert_eq!(digits("１２3-45"), "12345");
        assert_eq!(nfc("\u{1100}\u{1161}\u{1102}\u{1161}\u{11AB}"), "가난");
    }
}
