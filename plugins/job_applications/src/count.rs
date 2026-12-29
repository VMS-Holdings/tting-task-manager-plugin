//! How long an answer is, in the four ways companies count, and what state that leaves the question in.
use std::ops::Range;

/// Line breaks are one `\n` first. Without `spaces` every white space is left out; `words` never asks about them.
pub fn count(text: &str, unit: &str, spaces: bool) -> i64 {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    if unit == "words" {
        return text.split_whitespace().count() as i64;
    }
    let size = |c: char| match unit {
        "bytes2" => 1 + usize::from(!c.is_ascii()),
        "bytes3" => c.len_utf8(),
        _ => 1,
    };
    text.chars().filter(|c| spaces || !c.is_whitespace()).map(size).sum::<usize>() as i64
}

/// `empty`, `over`, `blank` (a `〔…〕` is left) or `done`, the first that holds.
pub fn status(answer: &str, most: Option<i64>, unit: &str, spaces: bool) -> &'static str {
    if answer.trim().is_empty() {
        "empty"
    } else if most.is_some_and(|m| count(answer, unit, spaces) > m) {
        "over"
    } else if blanks(answer) > 0 {
        "blank"
    } else {
        "done"
    }
}

/// How many `〔…〕` are left to fill.
pub fn blanks(text: &str) -> usize {
    text.split('〔').skip(1).filter(|rest| rest.contains('〕')).count()
}

pub fn clip(text: &str, most: usize) -> String {
    text.trim().chars().take(most).collect::<String>().trim_end().to_string()
}

fn digit(c: Option<&char>) -> Option<u64> {
    c.and_then(|c| crate::dates::fold(*c).to_digit(10)).map(u64::from)
}

/// The numbers of a text and where they stand. `1,000`, `1.000` and `1 000` with a narrow space are one number.
pub fn numbers(c: &[char]) -> Vec<(Range<usize>, u64)> {
    let run = |from: usize| (from..c.len()).take_while(|i| digit(c.get(*i)).is_some()).count();
    let mut out = vec![];
    let mut i = 0;
    while i < c.len() {
        let first = run(i);
        if first == 0 {
            i += 1;
            continue;
        }
        let mut end = i + first;
        while first <= 3 && matches!(c.get(end), Some(',' | '，' | '.' | '\u{a0}' | '\u{202f}')) && run(end + 1) == 3 {
            end += 4;
        }
        let value = c[i..end].iter().filter_map(|c| digit(Some(c))).fold(0u64, |n, d| n.saturating_mul(10).saturating_add(d));
        out.push((i..end, value));
        i = end;
    }
    out
}
