//! Hides resident registration numbers, phone numbers and e-mail addresses. A hidden text has the same length and lines.

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Rrn,
    Phone,
    Mail,
}

const DOT: char = '●';

/// Reads groups of digits from `i`: how many digits each may have, and what may stand between them.
fn groups(c: &[char], mut i: usize, sizes: &[std::ops::RangeInclusive<usize>], needs_mark: bool) -> Option<usize> {
    for (k, size) in sizes.iter().enumerate() {
        if k > 0 {
            let from = i;
            while i - from < 3 && c.get(i).is_some_and(|c| matches!(c, '-' | '−' | '–' | '.' | ' ' | ')')) {
                i += 1;
            }
            if needs_mark && i == from {
                return None;
            }
        }
        // A last group already hidden with stars still belongs to the number.
        let n = c[i.min(c.len())..]
            .iter()
            .take(*size.end())
            .take_while(|c| c.is_ascii_digit() || (k > 0 && (**c == '*' || **c == DOT)))
            .count();
        if n < *size.start() {
            return None;
        }
        i += n;
    }
    (!c.get(i).is_some_and(char::is_ascii_digit)).then_some(i)
}

fn rrn(c: &[char], i: usize) -> Option<usize> {
    let two = |k: usize| c.get(i + k)?.to_digit(10).zip(c.get(i + k + 1)?.to_digit(10)).map(|(a, b)| a * 10 + b);
    let born = (1..=12).contains(&two(2)?) && (1..=31).contains(&two(4)?);
    let before: String = c[i.saturating_sub(12)..i].iter().collect();
    // A corporation's registration number has the same shape and is public.
    groups(c, i, &[6..=6, 7..=7], false).filter(|_| born && !before.contains("법인"))
}

fn phone(c: &[char], i: usize) -> Option<usize> {
    if c[i] == '+' {
        return (c.get(i + 1) == Some(&'8') && c.get(i + 2) == Some(&'2'))
            .then(|| groups(c, i + 3, &[0..=0, 1..=3, 3..=4, 4..=4], false))
            .flatten();
    }
    match (c[i], c.get(i + 1)?) {
        ('0', '1') => groups(c, i, &[3..=3, 4..=4, 4..=4], false).or_else(|| groups(c, i, &[3..=3, 3..=3, 4..=4], false)),
        ('0', _) => groups(c, i, &[2..=3, 3..=4, 4..=4], true).or_else(|| groups(c, i, &[4..=4, 3..=4, 4..=4], true)),
        ('1', '5' | '6' | '8') => groups(c, i, &[4..=4, 4..=4], true).filter(|_| c.get(i + 4) == Some(&'-')),
        _ => None,
    }
}

fn mail(c: &[char], at: usize) -> Option<(usize, usize)> {
    let word = |c: &char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+' | '%');
    let from = at - c[..at].iter().rev().take_while(|c| word(c)).count();
    let host = c[at + 1..].iter().take_while(|c| word(c)).count();
    (from < at && c[at + 1..at + 1 + host].contains(&'.')).then_some((from, at + 1 + host))
}

fn spans(text: &str) -> Vec<(Kind, usize, usize)> {
    let c: Vec<char> = text.chars().collect();
    let mut out = vec![];
    let mut i = 0;
    while i < c.len() {
        if c[i] == '@'
            && let Some((from, to)) = mail(&c, i)
        {
            out.push((Kind::Mail, from, to));
            i = to;
            continue;
        }
        let fresh = i == 0 || !(c[i - 1].is_ascii_digit() || (matches!(c[i - 1], '-' | ',' | '.') && i > 1 && c[i - 2].is_ascii_digit()));
        if fresh && (c[i].is_ascii_digit() || c[i] == '+') {
            let hit =
                if c[i] == '+' { None } else { rrn(&c, i).map(|to| (Kind::Rrn, to)) }.or_else(|| phone(&c, i).map(|to| (Kind::Phone, to)));
            if let Some((kind, to)) = hit {
                out.push((kind, i, to));
                i = to;
                continue;
            }
        }
        i += 1;
    }
    out
}

pub fn hide(text: &str) -> String {
    let mut c: Vec<char> = text.chars().collect();
    for (_, from, to) in spans(text) {
        c[from..to].iter_mut().filter(|c| c.is_alphanumeric() || **c == '*').for_each(|c| *c = DOT);
    }
    c.into_iter().collect()
}

pub fn count(text: &str, kind: Kind) -> usize {
    spans(text).iter().filter(|s| s.0 == kind).count()
}

pub fn has_rrn(text: &str) -> bool {
    count(text, Kind::Rrn) > 0
}
