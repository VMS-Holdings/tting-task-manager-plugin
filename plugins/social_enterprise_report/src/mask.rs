//! Takes resident registration numbers, phone numbers and e-mail addresses out of a text, before it is kept and before a model sees it.
use crate::day;
use chrono::NaiveDate;

const RESIDENT: &str = "[주민등록번호]";
const PHONE: &str = "[전화번호]";
const EMAIL: &str = "[이메일]";
/// The text without these marks: 「주민」 of the first is no title of a person.
pub fn unmarked(text: &str) -> String {
    [RESIDENT, PHONE, EMAIL].iter().fold(text.to_string(), |t, mark| t.replace(mark, " "))
}
/// Area codes and mobile prefixes. A business number (3-2-5 digits) never fits what follows them.
const PREFIXES: [&str; 28] = [
    "010", "011", "016", "017", "018", "019", "02", "031", "032", "033", "041", "042", "043", "044", "051", "052", "053", "054", "055", "061", "062", "063", "064", "070", "080", "0502", "0505", "0507",
];

/// Digits of the wide form are digits too.
fn digit(c: char) -> Option<u32> {
    match c {
        '０'..='９' => Some(c as u32 - '０' as u32),
        _ => c.to_digit(10),
    }
}
fn dash(c: char) -> bool {
    matches!(c, '-' | '‐' | '‑' | '–' | '—' | '−' | '－')
}
/// Exactly `n` digits from `i`.
fn digits(t: &[char], i: usize, n: usize) -> Option<String> {
    t.get(i..i + n)?.iter().map(|c| digit(*c).and_then(|d| char::from_digit(d, 10))).collect()
}

/// The birthday in the first seven digits of a registration number: the seventh says which century, and the gender.
pub fn birth(seven: &str) -> Option<(NaiveDate, &'static str)> {
    let n = |r: std::ops::Range<usize>| seven.get(r).and_then(|s| s.parse::<u32>().ok());
    let seventh = n(6..7)?;
    let century = match seventh { 9 | 0 => 1800, 1 | 2 | 5 | 6 => 1900, _ => 2000 };
    let date = NaiveDate::from_ymd_opt(century + n(0..2)? as i32, n(2..4)?, n(4..6)?)?;
    Some((date, if seventh % 2 == 1 { "m" } else { "f" }))
}

/// The end of what goes from `i`, when it is a registration number. The last six may be hidden already: 900101-1******.
fn resident(t: &[char], i: usize) -> Option<usize> {
    let front = digits(t, i, 6)?;
    let mut at = i + 6;
    while t.get(at).is_some_and(|c| *c == ' ') && at < i + 8 { at += 1 }
    let dashed = t.get(at).is_some_and(|c| dash(*c));
    if dashed { at += 1 }
    while t.get(at).is_some_and(|c| *c == ' ') && at < i + 10 { at += 1 }
    let seventh = digits(t, at, 1)?;
    birth(&format!("{front}{seventh}"))?;
    let rest = t.get(at + 1..at + 7)?;
    if !rest.iter().all(|c| digit(*c).is_some()) && !rest.iter().all(|c| matches!(c, '*' | '●' | '○' | '•' | 'X' | 'x' | '＊')) {
        return None;
    }
    let end = at + 7;
    // Thirteen digits in a row may be an amount.
    let won = t[end..].iter().find(|c| **c != ' ').is_some_and(|c| *c == '원');
    (at == i + 6 && won).then_some(()).map_or(Some(end), |()| None)
}

fn phone(t: &[char], i: usize) -> Option<usize> {
    let gap = |at: usize| {
        let mut n = at;
        while n < at + 3 && t.get(n).is_some_and(|c| dash(*c) || matches!(c, ' ' | '.' | ')')) { n += 1 }
        n
    };
    let abroad = if t[i] == '+' && digits(t, i + 1, 2).as_deref() == Some("82") { Some(gap(i + 3)) } else { None };
    let mut after = vec![];
    for p in PREFIXES {
        // From abroad the first 0 is left out.
        let (start, p) = match abroad { Some(at) => (at, p.trim_start_matches('0')), None => (i, p) };
        if digits(t, start, p.len()).as_deref() == Some(p) {
            after.push(gap(start + p.len()));
        }
    }
    for at in after {
        for n in [4, 3] {
            if digits(t, at, n).is_none() { continue }
            let last = gap(at + n);
            if digits(t, last, 4).is_some() && t.get(last + 4).is_none_or(|c| digit(*c).is_none()) {
                return Some(last + 4);
            }
        }
    }
    None
}

fn email(t: &[char], i: usize) -> Option<usize> {
    let part = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '%' | '+' | '-');
    let mut at = i;
    while t.get(at).is_some_and(|c| part(*c)) { at += 1 }
    if at == i || t.get(at) != Some(&'@') { return None }
    let host = at + 1;
    let mut end = host;
    while t.get(end).is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-')) { end += 1 }
    while end > host && matches!(t[end - 1], '.' | '-') { end -= 1 }
    let name: String = t[host..end].iter().collect();
    name.rsplit_once('.').is_some_and(|(a, z)| !a.is_empty() && z.len() >= 2 && z.chars().all(|c| c.is_ascii_alphabetic())).then_some(end)
}

pub fn mask(text: &str) -> String {
    let t: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < t.len() {
        let c = t[i];
        let before = i.checked_sub(1).map(|b| t[b]);
        // In the middle of a longer number nothing begins.
        let fresh = !before.is_some_and(|b| digit(b).is_some() || (matches!(b, ',' | '.') || dash(b)) && i >= 2 && digit(t[i - 2]).is_some());
        let numeric = fresh && (digit(c).is_some() || c == '+');
        let ends = |end: &usize| !t.get(*end).is_some_and(|c| digit(*c).is_some()) && !(t.get(*end) == Some(&',') && t.get(end + 1).is_some_and(|c| digit(*c).is_some()));
        let found = if numeric { resident(&t, i).filter(ends).map(|e| (e, RESIDENT)).or_else(|| phone(&t, i).filter(ends).map(|e| (e, PHONE))) } else { None };
        let letter = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '%' | '+' | '-');
        let found = found.or_else(|| (letter(c) && !before.is_some_and(letter)).then(|| email(&t, i)).flatten().map(|e| (e, EMAIL)));
        match found {
            Some((end, word)) => { out.push_str(word); i = end }
            None => { out.push(c); i += 1 }
        }
    }
    out
}

/// A cell of a staff list as it may be shown: also a number of thirteen digits that begins with no day is hidden.
pub fn cell(text: &str) -> String {
    let digits = text.chars().filter(|c| digit(*c).is_some()).count();
    let only = text.chars().all(|c| digit(c).is_some() || dash(c) || c == ' ');
    if only && (12..=13).contains(&digits) && day::parse(text).is_none() { RESIDENT.into() } else { mask(text) }
}
