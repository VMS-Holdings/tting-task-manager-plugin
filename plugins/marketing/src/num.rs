//! Reads counts the way people write them: `50만`, `1.2M`, `12 mil`, `1,234`.

pub const TOP: i64 = 100_000_000_000;

/// Longer ones first: `mil` would otherwise be read as `m`.
const UNITS: [(&str, f64); 24] = [
    ("millones", 1e6),
    ("millions", 1e6),
    ("milhões", 1e6),
    ("million", 1e6),
    ("millón", 1e6),
    ("milhão", 1e6),
    ("mille", 1e3),
    ("mill", 1e6),
    ("mil", 1e3),
    ("mi", 1e6),
    ("md", 1e9),
    ("k", 1e3),
    ("m", 1e6),
    ("b", 1e9),
    ("천", 1e3),
    ("千", 1e3),
    ("백", 1e2),
    ("百", 1e2),
    ("만", 1e4),
    ("万", 1e4),
    ("萬", 1e4),
    ("억", 1e8),
    ("億", 1e8),
    ("亿", 1e8),
];

fn skip(c: &[char], mut at: usize) -> usize {
    while c.get(at).is_some_and(|x| x.is_whitespace()) {
        at += 1;
    }
    at
}

/// The units after a number, multiplied: `천만` is ten million.
fn units(c: &[char], from: usize) -> (f64, usize) {
    let (mut times, mut at) = (1.0, from);
    loop {
        let start = skip(c, at);
        let found = UNITS.iter().find_map(|(name, by)| {
            let len = name.chars().count();
            let here = c.get(start..start + len)?;
            let same = here.iter().flat_map(|x| x.to_lowercase()).eq(name.chars());
            // `12 minutes` is not twelve million.
            let ends = !name.is_ascii() && !name.starts_with('m') || !c.get(start + len).is_some_and(|x| x.is_alphabetic() && (*x as u32) < 0x2000);
            (same && ends).then_some((by, start + len))
        });
        match found {
            Some((by, end)) => (times, at) = (times * by, end),
            None => return (times, at),
        }
    }
}

/// Digits with their separators, as groups. A space separates only before three digits.
fn digits(c: &[char], from: usize) -> (Vec<String>, Vec<char>, usize) {
    let is = |i: usize| c.get(i).is_some_and(char::is_ascii_digit);
    let (mut groups, mut marks, mut at) = (vec![String::new()], vec![], from);
    while at < c.len() {
        if is(at) {
            groups.last_mut().expect("one group").push(c[at]);
        } else if matches!(c[at], '.' | ',') && is(at + 1) || matches!(c[at], ' ' | '\u{a0}' | '\u{202f}' | '\'' | '’') && is(at + 1) && is(at + 2) && is(at + 3) && !is(at + 4) {
            marks.push(c[at]);
            groups.push(String::new());
        } else {
            break;
        }
        at += 1;
    }
    (groups, marks, at)
}

fn part(c: &[char], from: usize) -> Option<(f64, f64, usize)> {
    let (groups, marks, end) = digits(c, from);
    let (times, end) = units(c, end);
    let last = groups.last()?;
    let thousands = |g: &[String]| g[0].len() <= 3 && g[1..].iter().all(|x| x.len() == 3);
    let n: f64 = if groups.len() == 1 || thousands(&groups) {
        groups.concat().parse().ok()?
    } else if times > 1.0 && last.len() <= 2 && thousands(&groups[..groups.len() - 1]) && marks[..marks.len() - 1].iter().all(|m| Some(m) != marks.last()) {
        format!("{}.{last}", groups[..groups.len() - 1].concat()).parse().ok()?
    } else {
        return None;
    };
    Some((n * times, times, end))
}

/// The number that begins at `from`, and where it ends. `1만 2천` is one number.
fn number(c: &[char], from: usize) -> Option<(i64, usize)> {
    let (mut sum, mut last, mut end) = part(c, from)?;
    while last >= 100.0 && c[end - 1] as u32 > 0x2000 {
        let next = skip(c, end);
        let Some((n, times, to)) = c.get(next).filter(|x| x.is_ascii_digit()).and_then(|_| part(c, next)).filter(|p| p.1 < last && p.0 < last) else { break };
        (sum, last, end) = (sum + n, times, to);
    }
    let n = sum.round() as i64;
    (n <= TOP).then_some((n, end))
}

/// Every number in a text, with where it begins and ends.
pub fn all(c: &[char]) -> Vec<(i64, usize, usize)> {
    let (mut out, mut at) = (vec![], 0);
    while at < c.len() {
        if !c[at].is_ascii_digit() {
            at += 1;
            continue;
        }
        match number(c, at) {
            Some((n, end)) => {
                out.push((n, at, end));
                at = end;
            }
            None => at = digits(c, at).2,
        }
    }
    out
}

/// One count, with whatever words are around it. Two numbers are not one count.
pub fn read(text: &str) -> Option<i64> {
    let c: Vec<char> = text.chars().collect();
    let first = c.iter().position(char::is_ascii_digit)?;
    if first > 0 && matches!(c[first - 1], '-' | '−' | '.' | ',') {
        return None;
    }
    let (n, end) = number(&c, first)?;
    (!c[end..].iter().any(char::is_ascii_digit)).then_some(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_counts_of_every_language() {
        let cases = [
            ("50만", 500_000),
            ("조회수 120만 회", 1_200_000),
            ("1만 2천", 12_000),
            ("1만 2,300회", 12_300),
            ("2천만", 20_000_000),
            ("1억 2천만", 120_000_000),
            ("1,234만", 12_340_000),
            ("3.5만", 35_000),
            ("1.2M views", 1_200_000),
            ("12K", 12_000),
            ("1,234,567", 1_234_567),
            ("1.234.567", 1_234_567),
            ("1 234 567", 1_234_567),
            ("12 345 vues", 12_345),
            ("12 mil", 12_000),
            ("1,2 M", 1_200_000),
            ("1,5 millones", 1_500_000),
            ("1,2 mil millones", 1_200_000_000),
            ("2,3 mi", 2_300_000),
            ("3億", 300_000_000),
            ("20万", 200_000),
            ("20萬次播放", 200_000),
            ("0", 0),
            ("8 200", 8_200),
            ("12 minutes", 12),
            ("3 billets", 3),
        ];
        for (text, n) in cases {
            assert_eq!(read(text), Some(n), "{text}");
        }
    }

    #[test]
    fn does_not_guess() {
        for text in ["", "많음", "50만~60만", "-3", "12.5", "1,23", "1.2.3M", "99999999999999"] {
            assert_eq!(read(text), None, "{text}");
        }
    }

    #[test]
    fn finds_each_number_in_a_text() {
        let c: Vec<char> = "평소 1만인데 이번엔 52만, 저장 3,100".chars().collect();
        assert_eq!(all(&c).iter().map(|x| x.0).collect::<Vec<_>>(), [10_000, 520_000, 3_100]);
    }
}
