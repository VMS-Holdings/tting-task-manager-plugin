//! How long each text may be, and what is kept of what was typed or pasted.
use crate::doc::Contact;
use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

pub const NAME_MAX: usize = 100;
pub const LINE_MAX: usize = 200;
pub const POST_MAX: usize = 10_000;
pub const SUMMARY_MAX: usize = 2000;
pub const DID_MAX: usize = 500;
pub const DIDS_MAX: usize = 20;
pub const ENTRIES_MAX: usize = 50;
pub const RESUMES_MAX: usize = 200;

pub fn max_of(kind: &str, field: &str) -> usize {
    match (kind, field) {
        ("skills", "text") => 500,
        ("experience", "about") => 300,
        _ => LINE_MAX,
    }
}

/// One line, one space between words.
pub fn line(s: &str) -> String {
    let s: String = s.nfc().filter(|c| !matches!(c, '\u{200b}' | '\u{feff}')).map(|c| if c.is_control() { ' ' } else { c }).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Several lines, for the text of a job posting.
pub fn lines(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n").nfc().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect::<String>().trim().to_string()
}

/// A sentence without the mark that stood before it in a list.
pub fn unbullet(s: &str) -> &str {
    let s = s.trim();
    let marks = ['•', '-', '*', '·', '▪', '●', '◦', '‣', '■', '□', '○', '–', '—', '・', '\u{f0b7}', '\u{f0a7}'];
    let rest = s.trim_start_matches(marks);
    let marked = rest.len() < s.len();
    // `-5%` is a number, and so is `*` right before a word a footnote.
    if marked && (rest.starts_with(char::is_whitespace) || !s.starts_with(['-', '*', '–'])) { rest.trim_start() } else { s }
}

/// What comes after `linkedin.com/in/`, also when the whole address was pasted.
pub fn linkedin(s: &str) -> String {
    let s = line(s);
    let low = s.to_ascii_lowercase();
    let from = low.rfind("linkedin.com/in/").map(|i| i + 16).or_else(|| low.starts_with("in/").then_some(3)).unwrap_or(0);
    let id = &s[from..];
    let id = if from > 0 { id.split(['/', '?', '#']).next().unwrap_or_default() } else { id };
    id.trim_start_matches('@').trim_end_matches('/').to_string()
}

pub const CONTACT: [&str; 9] = ["name", "email", "phone", "linkedin", "website", "title", "country", "state", "city"];

pub fn contact_field<'a>(c: &'a mut Contact, field: &str) -> Option<&'a mut String> {
    Some(match field {
        "name" => &mut c.name,
        "email" => &mut c.email,
        "phone" => &mut c.phone,
        "linkedin" => &mut c.linkedin,
        "website" => &mut c.website,
        "title" => &mut c.title,
        "country" => &mut c.country,
        "state" => &mut c.state,
        "city" => &mut c.city,
        _ => return None,
    })
}

/// Puts the given fields over the ones there.
pub fn contact(into: &mut Contact, given: &Value) {
    for field in CONTACT {
        if let (Some(v), Some(slot)) = (given[field].as_str(), contact_field(into, field)) {
            *slot = if field == "linkedin" { linkedin(v) } else { line(v) };
        }
    }
    for (key, slot) in [("hide_country", &mut into.hide_country), ("hide_state", &mut into.hide_state), ("hide_city", &mut into.hide_city)] {
        if let Some(v) = given[key].as_bool() {
            *slot = v;
        }
    }
}

/// A name a file can have on every system.
pub fn file_name(name: &str) -> String {
    let s: String = name.nfc().map(|c| if c.is_control() || matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '_' } else { c }).collect();
    let s = s.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if s.is_empty() { "resume".into() } else { s.into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_the_id_of_a_profile() {
        for (given, id) in [("https://www.linkedin.com/in/ha-neul-kim/?utm=1", "ha-neul-kim"), ("kr.linkedin.com/in/ha", "ha"), ("in/ha/", "ha"), ("ha-neul", "ha-neul"), (" ", "")] {
            assert_eq!(linkedin(given), id);
        }
    }

    #[test]
    fn makes_safe_file_names() {
        for (given, want) in [("a/b:c*?.pdf", "a_b_c__.pdf"), (" .지원서. ", "지원서"), ("...", "resume"), ("한\n줄", "한_줄"), ("", "resume")] {
            assert_eq!(file_name(given), want);
        }
    }

    #[test]
    fn drops_the_marks_of_a_list() {
        for (given, want) in [("• 매출 달성", "매출 달성"), ("- one", "one"), ("·하나", "하나"), ("-5% churn", "-5% churn"), ("** x", "x")] {
            assert_eq!(unbullet(given), want);
        }
    }
}
