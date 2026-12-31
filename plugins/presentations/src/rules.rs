//! The rules that need no model: how many slides, where a text is cut, how many words, which numbers.
use crate::model::{Deck, Slide};
use crate::scene::numbers;
use plugin_kit::rpc::{Out, user};
use regex_lite::Regex;
use std::collections::HashMap;
use std::sync::LazyLock;

/// Slides one draft or one file can have.
pub const COUNT_MAX: usize = 100;
pub const ITEMS_MAX: usize = 200;
pub const ITEM_MAX: usize = 5000;
/// A first line longer than this is a sentence and not a title.
const TITLE_LINE_MAX: usize = 60;
const QUOTE_MAX: usize = 120;

pub fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a pattern of our own")
}

/// The buttons next to the number of slides, and a number typed there.
pub fn count_step(count: i64, by: i64, typed: Option<&str>) -> i64 {
    let most = COUNT_MAX as i64;
    if let Some(typed) = typed {
        return typed.trim().parse::<f64>().ok().filter(|n| n.is_finite()).map_or(count, |n| n as i64).clamp(1, most);
    }
    let count = count.clamp(1, most);
    let five = count % 5 == 0;
    let step = if (by > 0 && five && count >= 15) || (by < 0 && five && count >= 20) { 5 } else { 1 };
    (count + step * by.signum()).clamp(1, most)
}

fn is_cut(line: &str) -> bool {
    line.trim() == "---"
}

/// The pieces between lines that are `---`. Empty ones do not count.
pub fn split_marks(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut now: Vec<&str> = vec![];
    for line in text.lines().chain(["---"]) {
        if !is_cut(line) {
            now.push(line);
            continue;
        }
        let piece = now.join("\n");
        if !piece.trim().is_empty() {
            out.push(piece.trim_matches('\n').trim_end().to_string());
        }
        now.clear();
    }
    out
}

/// The mark of a point: dot, number or box, and what follows it.
#[derive(Debug, PartialEq, Clone)]
pub struct Point {
    pub style: &'static str,
    pub level: u8,
    pub done: bool,
    pub text: String,
}

static POINT: LazyLock<Regex> = LazyLock::new(|| regex(r"^([ \t]*)(?:([-*•·])[ \t]+(?:\[([ xX]?)\][ \t]+)?|(\d{1,3})[.)][ \t]+|\[([ xX]?)\][ \t]+)(.*)$"));

pub fn point(line: &str) -> Option<Point> {
    if is_cut(line) {
        return None;
    }
    // A mark with nothing after it is a point still to be written.
    let line = if ["-", "*", "•"].contains(&line.trim()) { format!("{} ", line.trim_end()) } else { line.to_string() };
    let m = POINT.captures(&line)?;
    let level = m[1].chars().map(|c| if c == '\t' { 2 } else { 1 }).sum::<usize>() / 2;
    let mark = m.get(3).or(m.get(5));
    let style = if mark.is_some() { "todo" } else if m.get(4).is_some() { "num" } else { "dot" };
    Some(Point { style, level: level.min(3) as u8, done: mark.is_some_and(|x| x.as_str().eq_ignore_ascii_case("x")), text: m[6].trim().to_string() })
}

/// The title of an outline item and the rest of it. A first line that is a point or a long sentence belongs to the rest.
pub fn title_of(text: &str) -> (String, String) {
    let text = text.trim_matches(['\n', '\r']);
    let (first, rest) = text.split_once('\n').unwrap_or((text, ""));
    let title = first.trim().trim_start_matches('#').trim();
    if point(first).is_some() || is_row(first) || title.chars().count() > TITLE_LINE_MAX {
        return (String::new(), text.to_string());
    }
    (title.to_string(), rest.trim_matches(['\n', '\r']).to_string())
}

pub fn is_row(line: &str) -> bool {
    let line = line.trim();
    line.len() > 2 && line.starts_with('|') && line.ends_with('|')
}

/// How many slides a text gives.
pub fn count_of(text: &str, split: &str, count: usize) -> usize {
    if split == "mine" { split_marks(text).len() } else if text.trim().is_empty() { 0 } else { count }
}

/// The parts of a text without a model: by `---`, else by headings, else by the outermost numbers, else by paragraphs. With `most`
/// the two neighbors with the fewest letters are joined until it fits.
pub fn split_plain(text: &str, most: Option<usize>) -> Vec<String> {
    let mut parts = split_marks(text);
    if let [whole] = &parts[..] {
        // Without the marks at its beginning and its end.
        let text = whole.clone();
        let cut_at = |begins: &dyn Fn(&str) -> bool| {
            let mut out: Vec<Vec<&str>> = vec![vec![]];
            for line in text.lines() {
                if begins(line) && out.last().is_some_and(|p| p.iter().any(|l| !l.trim().is_empty())) {
                    out.push(vec![]);
                }
                out.last_mut().expect("never empty").push(line);
            }
            out.into_iter().map(|p| p.join("\n").trim_matches('\n').trim_end().to_string()).filter(|p| !p.trim().is_empty()).collect::<Vec<_>>()
        };
        let heading = |l: &str| l.starts_with("# ") || l.starts_with("## ");
        let number = |l: &str| l.starts_with(|c: char| c.is_ascii_digit()) && point(l).is_some();
        let has = |f: &dyn Fn(&str) -> bool| text.lines().any(f);
        parts = if has(&heading) {
            cut_at(&heading)
        } else if has(&number) {
            cut_at(&number).into_iter().map(|p| numberless(&p)).collect()
        } else {
            text.replace("\r\n", "\n").split("\n\n").map(|p| p.trim_matches('\n').trim_end().to_string()).filter(|p| !p.trim().is_empty()).collect()
        };
    }
    if let Some(most) = most {
        join_smallest(&mut parts, most.max(1));
    }
    parts
}

/// `1. Name` becomes the title `Name`.
fn numberless(part: &str) -> String {
    let (first, rest) = part.split_once('\n').unwrap_or((part, ""));
    match point(first).filter(|p| p.style == "num") {
        Some(p) if rest.is_empty() => p.text,
        Some(p) => format!("{}\n{rest}", p.text),
        None => part.to_string(),
    }
}

fn join_smallest(parts: &mut Vec<String>, most: usize) {
    let mut sizes: Vec<usize> = parts.iter().map(|p| p.chars().count()).collect();
    while parts.len() > most {
        let at = (0..parts.len() - 1).min_by_key(|i| (sizes[*i] + sizes[i + 1], *i)).expect("two parts at least");
        let next = parts.remove(at + 1);
        sizes[at] += sizes.remove(at + 1);
        parts[at] = format!("{}\n{next}", parts[at]);
    }
}

/// Whether to offer to cut a text the person has hardly cut. How many slides to offer, or 0.
pub fn ask_split(text: &str, split: &str, count: usize) -> usize {
    let lines = text.lines().filter(|l| !l.trim().is_empty() && !is_cut(l)).count();
    if split == "mine" && split_marks(text).len() <= 2 && lines >= 6 { count } else { 0 }
}

/// Words a slide should have and must not pass.
pub fn amount(id: &str) -> (&'static str, usize) {
    match id {
        "least" => ("30 to 40", 40),
        "much" => ("about 100", 150),
        "most" => ("200 to 300", 320),
        _ => ("60 to 80", 90),
    }
}

fn is_wide(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30ff}' | '\u{31f0}'..='\u{31ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{2ffff}')
}

/// What stands between spaces and has a letter or a number. Two letters of Chinese and Japanese are one word.
pub fn words(text: &str) -> usize {
    text.split_whitespace()
        .map(|w| {
            let wide = w.chars().filter(|c| is_wide(*c) && *c != '・').count();
            let rest = w.split(is_wide).filter(|p| p.chars().any(char::is_alphanumeric)).count();
            wide.div_ceil(2) + rest
        })
        .sum()
}

/// The number of each slide, by its place: hidden ones have 0.
pub fn page_numbers(slides: &[Slide]) -> Vec<usize> {
    let mut n = 0;
    slides.iter().map(|s| if s.hidden { 0 } else { n += 1; n }).collect()
}

/// `1-3, 5` as places in the deck from 0. `5-3` is `3-5`.
pub fn range(text: &str, total: usize) -> Out<Vec<usize>> {
    let mut out = vec![];
    for part in text.split([',', ' ', '、', '，']).map(str::trim).filter(|p| !p.is_empty()) {
        let read = |s: &str| s.trim().parse::<usize>().map_err(|_| user("error.range_bad"));
        let (a, b) = match part.split_once(['-', '–', '~']) {
            Some((a, b)) => (read(a)?, read(b)?),
            None => (read(part)?, read(part)?),
        };
        let (a, b) = (a.min(b), a.max(b));
        if a == 0 || b > total {
            return Err(user("error.range_gone"));
        }
        out.extend(a - 1..b);
    }
    if out.is_empty() {
        return Err(user("error.range_empty"));
    }
    out.sort_unstable();
    out.dedup();
    Ok(out)
}


const NUMBER_MAX: usize = 60;

/// A value that is a number, with its unit. The charts read it the same way, so what is one here has a bar there.
pub fn number(text: &str, lang: &str) -> Option<(f64, String)> {
    let read = Some(text).filter(|t| t.chars().count() <= NUMBER_MAX).and_then(|t| numbers::read(t, lang))?;
    Some((read.value, format!("{}{}", read.before, read.after)))
}

/// `Name: words`, also with ` - ` and ` — `. The name is at most 30 letters.
pub fn pair(text: &str) -> Option<(usize, usize)> {
    let at = [": ", "：", " - ", " — ", " – "].iter().filter_map(|m| text.find(m).map(|i| (i, i + m.len()))).min()?;
    let (name, rest) = (text[..at.0].trim(), text[at.1..].trim());
    (!name.is_empty() && !rest.is_empty() && name.chars().count() <= 30).then_some(at)
}

static WHEN: LazyLock<Regex> = LazyLock::new(|| {
    regex(r"(?i)^(\d{4}([-./年년]|\s|:|$)|\d{1,2}\s*[월月/.]\s*\d{0,2}|\d{1,2}\s*(단계|주차?|일차?|분기|시|時|日|週|周|段階|阶段)|(step|week|day|phase|stage|month|q|etapa|semana|día|dia|fase|étape|semaine|jour)\s*\d|(jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*\.?\s*\d*\b|제?\s*\d+\s*단계|第\s*\d+)")
});

/// Begins with a date, a year or the number of a step.
pub fn is_when(text: &str) -> bool {
    WHEN.is_match(text.trim())
}

/// A text in quotation marks, without them.
pub fn quoted(text: &str) -> Option<String> {
    let text = text.trim();
    let pairs = [('“', '”'), ('"', '"'), ('「', '」'), ('『', '』'), ('«', '»'), ('‘', '’')];
    let inner = pairs.iter().find_map(|(a, b)| text.strip_prefix(*a)?.strip_suffix(*b))?;
    (!inner.trim().is_empty() && inner.chars().count() <= QUOTE_MAX && !inner.contains('\n')).then(|| inner.trim().to_string())
}

static FIGURE: LazyLock<Regex> = LazyLock::new(|| regex(r"[₩$€£¥]?\d[\d,]*(?:\.\d+)?\s?[%％]?"));

fn bare(figure: &str) -> String {
    let n: String = figure.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect();
    let n = if n.contains('.') { n.trim_end_matches('0').trim_end_matches('.').to_string() } else { n };
    let short = n.trim_start_matches('0');
    if short.is_empty() || short.starts_with('.') { format!("0{short}") } else { short.to_string() }
}

/// Every number in a text, as written.
pub fn figures(text: &str) -> Vec<String> {
    FIGURE.find_iter(text).map(|m| m.as_str().trim().trim_end_matches(',').to_string()).collect()
}

/// The numbers of `text` that `source` does not have. `counted` is how many points the slide has: that number, and points counted
/// from 1, are no claim.
pub fn made_up(text: &str, source: &str, counted: usize) -> Vec<String> {
    let known: std::collections::HashSet<String> = figures(source).iter().map(|f| bare(f)).collect();
    let begins: Vec<usize> = text.lines().filter_map(|l| l.trim().split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()).collect();
    let listed = begins.len() > 1 && begins.iter().enumerate().all(|(i, n)| *n == i + 1);
    let mut out: Vec<String> = vec![];
    for f in figures(text) {
        let n = bare(&f);
        let plain = f.chars().all(|c| c.is_ascii_digit());
        let small = plain && n.parse::<usize>().is_ok_and(|n| n == counted || (listed && n <= begins.len()));
        if !known.contains(&n) && !small && !out.contains(&f) {
            out.push(f);
        }
    }
    out
}

/// What a deck is called: its title, else the title of its first slide.
pub fn name_of(deck: &Deck) -> String {
    let title = deck.title.trim();
    let first = || deck.slides.first().map(|s| crate::model::plain(&s.title)).unwrap_or_default();
    let name = if title.is_empty() { first() } else { title.to_string() };
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `name` as a file name every system takes.
pub fn file_name(name: &str) -> String {
    let safe: String = name.chars().map(|c| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { '_' } else { c }).take(80).collect();
    safe.trim().trim_matches('.').trim().to_string()
}

/// Letters and numbers only, to see whether two texts say the same.
pub fn letters(text: &str) -> HashMap<char, usize> {
    text.chars().filter(|c| c.is_alphanumeric()).fold(HashMap::new(), |mut m, c| {
        *m.entry(c).or_default() += 1;
        m
    })
}
