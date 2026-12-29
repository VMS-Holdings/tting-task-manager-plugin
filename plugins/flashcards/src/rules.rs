//! The rules of the plugin: boxes and days, how an answer is compared, scores, and how a table is split. No storage here.
use crate::day;
use chrono::NaiveDate;
use unicode_normalization::UnicodeNormalization;

/// Days until a card comes back, by box.
pub const DAYS: [i64; 5] = [1, 3, 7, 14, 30];
pub const FRONT_MAX: usize = 200;
pub const BACK_MAX: usize = 500;
pub const EXAMPLE_MAX: usize = 300;
pub const SPLIT_LINES: usize = 300;

/// The box and the day after an answer on `day`.
pub fn move_box(from: i64, day: NaiveDate, right: bool) -> (i64, NaiveDate) {
    let to = if right { (from + 1).min(DAYS.len() as i64) } else { 1 };
    (to, day::plus(day, DAYS[(to - 1) as usize]))
}

/// Whole percent, a half rounded up. None when nothing is decided.
pub fn percent(right: i64, decided: i64) -> Option<i64> {
    (decided > 0).then(|| (200 * right + decided) / (2 * decided))
}

pub fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn clip(s: &str, max: usize) -> String {
    s.trim().chars().take(max).collect::<String>().trim_end().to_string()
}

/// Like `clip`, but ends after a whole sentence, or after a whole word when even the first one is too long.
pub fn sentences(s: &str, max: usize) -> String {
    if s.trim().chars().count() <= max {
        return s.trim().into();
    }
    let head = clip(s, max - 1);
    let end = head.char_indices().rev().find(|(i, c)| match c {
        '。' | '！' | '？' => true,
        '.' | '!' | '?' => head[i + 1..].starts_with(' '),
        _ => false,
    });
    match end {
        Some((i, c)) => head[..i + c.len_utf8()].into(),
        None => format!("{}…", head.rsplit_once(' ').map_or(head.as_str(), |(whole, _)| whole)),
    }
}

fn is_space(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{feff}')
}

/// Unicode punctuation as far as it is met in cards. Signs such as + and # carry meaning (C, C++ and C#), so they are not in it.
fn is_punct(c: char) -> bool {
    match c {
        '+' | '<' | '=' | '>' | '$' | '^' | '`' | '|' | '~' | '#' | '%' => false,
        '¡' | '§' | '«' | '¶' | '·' | '»' | '¿' | '\u{2010}'..='\u{2027}' | '\u{2030}'..='\u{205e}' => true,
        '\u{3001}'..='\u{3003}' | '\u{3008}'..='\u{3011}' | '\u{3014}'..='\u{301f}' | '\u{30fb}' => true,
        _ => c.is_ascii_punctuation(),
    }
}

/// Signs are taken as a keyboard writes them, and 1,000 as 1000.
fn fold(s: &str) -> String {
    let plain = |c| match c {
        '‘' | '’' => '\'',
        '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
        '\u{2044}' => '/',
        _ => c,
    };
    let s: Vec<char> = s.nfkc().map(plain).collect();
    let number = |i: usize| match s[i] {
        ',' if in_number(&s, i) && s[i + 1..].iter().take_while(|c| c.is_numeric()).count() == 3 => None,
        '·' | '・' if in_number(&s, i) => Some('.'),
        c => Some(c),
    };
    (0..s.len()).filter_map(number).collect::<String>().to_lowercase()
}

/// The sign at `i` is part of a number: 1.5, 1/2, 10:30 or -273.
fn in_number(s: &[char], i: usize) -> bool {
    let before = i.checked_sub(1).map(|n| s[n]);
    let minus = s[i] == '-' && !before.is_some_and(char::is_alphanumeric);
    s.get(i + 1).is_some_and(|c| c.is_numeric()) && (minus || before.is_some_and(char::is_numeric))
}

/// Without spaces and punctuation, except what makes a number.
fn bare(folded: &str) -> String {
    let s: Vec<char> = folded.chars().collect();
    let stays = |i: usize| !is_space(s[i]) && (!is_punct(s[i]) || in_number(&s, i));
    (0..s.len()).filter(|i| stays(*i)).map(|i| s[i]).collect()
}

/// Cut at `signs`, but not inside brackets or a number.
fn pieces(folded: &str, signs: &[char]) -> Vec<String> {
    let s: Vec<char> = folded.chars().collect();
    let (mut out, mut piece, mut depth) = (vec![], String::new(), 0_usize);
    for (i, c) in s.iter().enumerate() {
        match c {
            '(' if s[i..].contains(&')') => depth += 1,
            '[' if s[i..].contains(&']') => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth == 0 && signs.contains(c) && !in_number(&s, i) {
            out.push(std::mem::take(&mut piece));
        } else {
            piece.push(*c);
        }
    }
    out.push(piece);
    out
}

fn without_brackets(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(open) = rest.find(['(', '[']) {
        let close = if rest[open..].starts_with('(') { ')' } else { ']' };
        let Some(end) = rest[open..].find(close) else { break };
        out.push_str(&rest[..open]);
        rest = &rest[open + end + 1..];
    }
    out + rest
}

/// Front seen, back said: the letters alone show that it is right.
pub fn back_matches(kind: &str, back: &str, said: &str) -> bool {
    let (back, whole) = (fold(back), fold(said));
    let said = bare(&whole);
    if said.is_empty() {
        // The back may be a sign itself.
        return !whole.trim().is_empty() && whole.trim() == back.trim();
    }
    let short = without_brackets(&back);
    let same = |s: &str| bare(s) == said;
    let any = |s: &str| pieces(s, &[',', ';', '/', '·', '・', '、', '،', '\n']).iter().any(|p| same(p));
    same(&back) || same(&short) || (kind == "word" && (any(&back) || any(&short)))
}

/// Nothing is left of the answer to compare or to grade.
pub fn is_blank(said: &str) -> bool {
    bare(&fold(said)).is_empty()
}

/// A front as it is compared: with other fronts of a deck, and with what is written for it.
pub fn front_key(s: &str) -> String {
    let whole = fold(s).split(is_space).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ");
    let key = whole.trim_end_matches(|c| is_space(c) || is_punct(c));
    if key.is_empty() { whole } else { key.to_string() }
}

/// Back seen, front written.
pub fn front_matches(kind: &str, front: &str, said: &str) -> bool {
    let said = front_key(said);
    !said.is_empty() && (front_key(front) == said || (kind == "word" && pieces(&fold(front), &['/']).iter().any(|p| front_key(p) == said)))
}

#[derive(Debug, Default, PartialEq)]
pub struct Split {
    /// Front, back, example.
    pub rows: Vec<(String, String, String)>,
    /// Numbers of the lines that could not be split, from 1.
    pub skipped: Vec<usize>,
    pub cut: bool,
}

fn split_line(line: &str) -> Option<(String, String, String)> {
    let (front, back, example) = if let Some((front, rest)) = line.split_once('\t') {
        let mut cells = rest.split('\t');
        (front, cells.next().unwrap_or(""), cells.next().unwrap_or(""))
    } else {
        let dash = line.char_indices().find(|(i, c)| {
            matches!(c, '-' | '–' | '—') && line[..*i].ends_with(char::is_whitespace) && line[i + c.len_utf8()..].starts_with(char::is_whitespace)
        });
        let (at, len) = dash.or_else(|| line.char_indices().find(|(_, c)| matches!(c, ':' | '：'))).map(|(i, c)| (i, c.len_utf8()))?;
        (&line[..at], &line[at + len..], "")
    };
    let front = squash(front);
    let (back, example) = (clip(&squash(back), BACK_MAX), clip(&squash(example), EXAMPLE_MAX));
    (!front.is_empty() && !back.is_empty() && front.chars().count() <= FRONT_MAX).then_some((front, back, example))
}

/// One card a line, without the model.
pub fn split(text: &str) -> Split {
    let mut out = Split::default();
    for (seen, (n, line)) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()).enumerate() {
        if seen == SPLIT_LINES {
            out.cut = true;
            break;
        }
        match split_line(line) {
            Some(row) => out.rows.push(row),
            None => out.skipped.push(n + 1),
        }
    }
    out
}

/// Parts of at most `max` letters, cut at an empty line, else at a line, else anywhere. A list of words is cut every
/// `items` lines instead, because the model gives at most that many cards for a part.
pub fn parts(text: &str, max: usize, items: usize) -> Vec<String> {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let short = lines.iter().filter(|l| l.chars().count() <= 40 && !l.trim_end().ends_with(['.', '!', '?', '。', '！', '？'])).count();
    if lines.len() > items && short * 10 >= lines.len() * 8 {
        return lines.chunks(items).flat_map(|c| by_size(&c.join("\n"), max)).collect();
    }
    by_size(text, max)
}

fn by_size(text: &str, max: usize) -> Vec<String> {
    let mut out = vec![];
    let mut rest = text.trim();
    while let Some((end, _)) = rest.char_indices().nth(max) {
        let head = &rest[..end];
        let blank = head.match_indices('\n').filter(|(i, _)| head[i + 1..].split_once('\n').is_some_and(|(l, _)| l.trim().is_empty())).map(|(i, _)| i).next_back();
        let cut = blank.or_else(|| head.rfind('\n')).filter(|i| *i > 0).unwrap_or(end);
        out.push(rest[..cut].trim().to_string());
        rest = rest[cut..].trim_start();
    }
    if !rest.is_empty() {
        out.push(rest.to_string());
    }
    out
}
