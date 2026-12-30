//! Numbers nobody gave become a blank `[__]`. What the model writes never brings a number of its own into a resume.
use std::collections::HashSet;

pub const BLANK: &str = "[__]";

fn half(s: &str) -> String {
    s.chars().map(|c| if ('０'..='９').contains(&c) { char::from_u32(c as u32 - 0xFEE0).unwrap_or(c) } else { c }).collect()
}

/// The length of the number at the start: digits, commas before groups of three, a decimal part.
fn number(s: &str) -> usize {
    let run = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let mut n = run(s);
    while n > 0 && s[n..].starts_with(',') && run(&s[n + 1..]) == 3 {
        n += 4;
    }
    if n > 0 && s[n..].starts_with('.') && run(&s[n + 1..]) > 0 {
        n += 1 + run(&s[n + 1..]);
    }
    n
}

fn norm(n: &str) -> String {
    let n = n.replace(',', "");
    let short = n.trim_start_matches('0');
    if short.is_empty() || short.starts_with('.') { format!("0{short}") } else { short.into() }
}

/// The text cut into numbers and what is between them.
fn cut(s: &str) -> Vec<(bool, &str)> {
    let mut out = vec![];
    let (mut from, mut at) = (0, 0);
    while at < s.len() {
        let n = number(&s[at..]);
        if n > 0 {
            out.push((false, &s[from..at]));
            out.push((true, &s[at..at + n]));
            at += n;
            from = at;
        } else {
            at += s[at..].chars().next().map_or(1, char::len_utf8);
        }
    }
    out.push((false, &s[from..]));
    out
}

pub fn numbers(s: &str) -> HashSet<String> {
    cut(&half(s)).into_iter().filter(|p| p.0).map(|p| norm(p.1)).collect()
}

/// Puts a blank in place of every number of `text` that is not in `given`.
pub fn fill(text: &str, given: &str) -> String {
    let have = numbers(given);
    let text = half(text);
    let mut out = String::new();
    let parts = cut(&text);
    for (i, (is_number, part)) in parts.iter().enumerate() {
        let after = parts.get(i + 1).map_or("", |p| p.1);
        let word = out.ends_with(|c: char| c.is_ascii_alphabetic());
        let term = ["2D", "3D", "4G", "5G"].iter().any(|t| t[..1] == **part && after.starts_with(&t[1..]) && !after[1..].starts_with(|c: char| c.is_ascii_alphanumeric()));
        out.push_str(if *is_number && !word && !term && !have.contains(&norm(part)) { BLANK } else { part });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blanks_what_nobody_gave() {
        for (text, given, want) in [
            ("이메일 열람률을 22% 올리고 3개월 만에 회원 1,200명을 모았다", "회원 1200명 모음", "이메일 열람률을 [__]% 올리고 [__]개월 만에 회원 1,200명을 모았다"),
            ("열람률을 22% 올리고 3개월 만에 회원 1,200명을 모았다", "회원 1200명 모음", "열람률을 [__]% 올리고 [__]개월 만에 회원 1,200명을 모았다"),
            ("Cut B2B churn by 15.5% using GA4 and 3D models in 2023", "2023 GA4", "Cut B2B churn by [__]% using GA4 and 3D models in 2023"),
            ("매출 ５억 원 달성", "매출 5억", "매출 5억 원 달성"),
            ("Grew sales $5M in Q3", "", "Grew sales $[__]M in Q3"),
            ("Answered 1,000, then 20 calls", "20 calls", "Answered [__], then 20 calls"),
            ("2019, 2020년 3월", "2020-03", "[__], 2020년 3월"),
            ("4G 망 40곳", "", "4G 망 [__]곳"),
            ("[__]% 개선", "", "[__]% 개선"),
        ] {
            assert_eq!(fill(text, given), want);
        }
    }
}
