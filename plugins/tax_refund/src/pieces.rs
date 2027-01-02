//! Parts a line that tells several things, so that a year, a person or an amount in one of them is not taken for the others'.
use crate::rules::{Line, NOTES, Words};

/// Letters of an alphabet before a full stop that may be a shortened word: `Dr.`, `won.`
const SHORT: usize = 3;

fn is_latin(c: char) -> bool {
    c.is_alphabetic() && (c as u32) < 0x250
}

/// Whether the mark at `i` ends a sentence. `from`: where that sentence began.
fn ends(c: &[char], from: usize, i: usize) -> bool {
    if "。！？".contains(c[i]) {
        return true;
    }
    let (Some(before), Some(next)) = (i.checked_sub(1).map(|p| c[p]), c[i + 1..].iter().find(|x| !x.is_whitespace())) else { return false };
    let spaced = c[i + 1].is_whitespace();
    if !".!?".contains(c[i]) || i <= from {
        return false;
    }
    if before.is_ascii_digit() {
        // `1. 월세` is a list and `2026. 3. 14` a day.
        return spaced && !next.is_ascii_digit() && c[from..i].iter().any(|x| x.is_alphabetic());
    }
    if is_latin(before) {
        let word: Vec<char> = c[from..i].iter().rev().take_while(|x| is_latin(**x)).copied().collect();
        let title = word.len() <= SHORT && word.last().is_some_and(|x| x.is_uppercase());
        return spaced && !title && (next.is_uppercase() || (next.is_alphabetic() && !is_latin(*next)) || c[i] != '.');
    }
    // `썼다.월세` needs no space.
    spaced || (before.is_alphabetic() && next.is_alphabetic())
}

fn text(c: &[char]) -> String {
    c.iter().collect::<String>().trim().to_string()
}

fn sentences(line: &str) -> Vec<String> {
    let c: Vec<char> = line.chars().collect();
    let (mut out, mut from) = (vec![], 0);
    for i in 0..c.len() {
        if ends(&c, from, i) {
            let part = text(&c[from..=i]);
            from = i + 1;
            if !part.is_empty() {
                out.push(part);
            }
        }
    }
    let rest = text(&c[from..]);
    if !rest.is_empty() || out.is_empty() {
        out.push(rest);
    }
    out
}

/// Puts a sentence back to the one before it unless `apart` tells them to be two things.
fn joined(line: &str, words: &Words, apart: impl Fn(&Line, &Line) -> bool) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for next in sentences(line) {
        match out.last_mut() {
            Some(last) if !apart(&Line::new(last, words), &Line::new(&next, words)) => *last = format!("{last} {next}"),
            _ => out.push(next),
        }
    }
    out
}

/// Pieces of a pasted line. What goes on about the piece before it stays with it: the month of a payment, money that came back.
pub fn pasted(line: &str, words: &Words) -> Vec<String> {
    let own = |l: &Line| !l.won().is_empty() || l.born().is_some() || l.names_other_year(words);
    joined(line, words, |a, b| own(a) && own(b) && !b.is_refund(words)).iter().flat_map(|piece| by_commas(piece, words)).collect()
}

/// Pieces of a line on what happened this year. A sentence that names nothing of its own tells more of the one before it.
pub fn noted(line: &str, words: &Words) -> Vec<String> {
    let names = |l: &Line| l.tells_what(words) || !l.won().is_empty() || l.born().is_some() || NOTES.iter().any(|k| words.find(&l.c, &format!("note.{k}")).is_some());
    joined(line, words, |_, b| names(b))
}

/// `신용카드 1,500만원, 월세 60만원씩 12개월`: parted only where both sides name what was paid and how much.
fn by_commas(piece: &str, words: &Words) -> Vec<String> {
    let c: Vec<char> = piece.chars().collect();
    let cut = |i: &usize| {
        let number = *i > 0 && c[i - 1].is_ascii_digit() && c.get(i + 1).is_some_and(char::is_ascii_digit);
        "，、；;".contains(c[*i]) || (c[*i] == ',' && !number)
    };
    let own = |l: &Line| !l.won().is_empty() && l.tells_what(words);
    let (mut out, mut from, mut at) = (vec![], 0, 0);
    for end in (0..c.len()).filter(cut).chain([c.len()]) {
        if at > from {
            let (a, b) = (Line::new(&text(&c[from..at - 1]), words), Line::new(&text(&c[at..end]), words));
            if own(&a) && own(&b) && !b.is_refund(words) && b.received(words).is_none() {
                out.push(a.text);
                from = at;
            }
        }
        at = end + 1;
    }
    out.push(text(&c[from..]));
    out
}
