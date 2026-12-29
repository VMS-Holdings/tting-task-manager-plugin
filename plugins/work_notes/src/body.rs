//! The body of a note as lines: `# `, `- `, `1. `, `> `, `---` and `**bold**`. Each line may be linked to lines of the source.
use regex_lite::Regex;
use std::collections::{HashMap, VecDeque};
use std::sync::LazyLock;

pub type Links = Vec<Vec<i64>>;

static NUMBER: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^\d{1,3}\. ").ok());
static TODO: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^\s*(?:- )?\[([ xX])\](?:\s+(.*))?$").ok());

/// A line without what makes it a heading or a list.
pub fn plain(line: &str) -> String {
    let line = line.trim();
    let line = ["# ", "- ", "> "].iter().find_map(|m| line.strip_prefix(m)).unwrap_or(line);
    let end = NUMBER.as_ref().and_then(|r| r.find(line)).map_or(0, |m| m.end());
    if line == "---" { String::new() } else { line[end..].replace("**", "").trim().to_string() }
}

/// Whether a line is a thing to do, whether it is done, and its text.
pub fn todo(line: &str) -> Option<(bool, String)> {
    let c = TODO.as_ref()?.captures(line)?;
    Some((!c[1].trim().is_empty(), c.get(2).map_or("", |m| m.as_str()).trim().to_string()))
}

pub fn unix(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

pub struct Split {
    pub body: String,
    pub links: Links,
    /// Done or not, and the text.
    pub todos: Vec<(bool, String)>,
}

/// The body to keep: no `[ ]` lines, no empty lines at the ends, and a link entry for each line.
pub fn split(body: &str, links: &[Vec<i64>]) -> Split {
    let mut todos = vec![];
    let mut kept: Vec<(String, Vec<i64>)> = vec![];
    for (n, line) in unix(body).split('\n').enumerate() {
        match todo(line) {
            Some((_, text)) if text.is_empty() => {}
            Some(t) => todos.push(t),
            None => kept.push((line.trim_end().to_string(), links.get(n).cloned().unwrap_or_default())),
        }
    }
    let first = kept.iter().position(|l| !l.0.is_empty()).unwrap_or(kept.len());
    let last = kept.iter().rposition(|l| !l.0.is_empty()).map_or(first, |n| n + 1);
    let kept = &kept[first..last];
    Split { body: kept.iter().map(|l| l.0.as_str()).collect::<Vec<_>>().join("\n"), links: kept.iter().map(|l| l.1.clone()).collect(), todos }
}

/// Links of a changed body: a line whose words are the same keeps its link, in the order the lines had.
pub fn relink(old: &str, links: &[Vec<i64>], new: &str) -> Links {
    let mut by_text: HashMap<String, VecDeque<&Vec<i64>>> = HashMap::new();
    for (line, link) in old.split('\n').zip(links) {
        by_text.entry(plain(line)).or_default().push_back(link);
    }
    unix(new).split('\n').map(|line| by_text.get_mut(&plain(line)).and_then(VecDeque::pop_front).cloned().unwrap_or_default()).collect()
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Head,
    Text,
    Item,
    Step(Option<usize>),
    Quote,
}

pub struct Block {
    pub kind: Kind,
    pub text: String,
    pub lines: Vec<i64>,
}

/// Writes blocks as lines and tells which line each block became.
pub fn write(blocks: &[Block]) -> (String, Links, Vec<usize>) {
    let (mut lines, mut links, mut places): (Vec<String>, Links, Vec<usize>) = (vec![], vec![], vec![]);
    let mut step = 0;
    let mut before = None;
    for b in blocks {
        if b.kind == Kind::Text && before == Some(Kind::Text) {
            lines.push(String::new());
            links.push(vec![]);
        }
        step = match b.kind {
            Kind::Step(given) => given.unwrap_or(step + 1),
            _ => 0,
        };
        places.push(lines.len());
        lines.push(match b.kind {
            Kind::Head => format!("# {}", b.text),
            Kind::Text => b.text.clone(),
            Kind::Item => format!("- {}", b.text),
            Kind::Step(_) => format!("{step}. {}", b.text),
            Kind::Quote => format!("> {}", b.text),
        });
        links.push(b.lines.clone());
        before = Some(b.kind);
    }
    (lines.join("\n"), links, places)
}
