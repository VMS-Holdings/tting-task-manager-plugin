//! Breaking text into lines: Korean between words, Japanese and Chinese between letters, Thai between groups of letters.
use super::shape::{Line, Piece};
use super::tone::Rgb;
use crate::fonts::{self, Face, Font};
use crate::model::Run;

/// How the letters of one run look.
#[derive(Clone, Debug)]
pub struct Look {
    pub color: Rgb,
    pub mark: Option<Rgb>,
}

pub struct Kind<'a> {
    pub face: Face,
    pub lang: &'a str,
    pub bold: bool,
    pub size: f32,
    /// By run.
    pub looks: &'a [Look],
}

impl Kind<'_> {
    pub fn weight(&self, bold: bool) -> u16 {
        if bold { self.face.bold() } else { 400 }
    }
}

struct Letter {
    text: String,
    run: usize,
    font: Option<&'static Font>,
    /// A line may end after it.
    ends: bool,
}

/// Letters that stay with the one before them.
fn joins(c: char) -> bool {
    matches!(c, '\u{0300}'..='\u{036f}' | '\u{0591}'..='\u{05bd}' | '\u{064b}'..='\u{065f}' | '\u{0900}'..='\u{0903}' | '\u{093a}'..='\u{094f}' | '\u{0e31}' | '\u{0e34}'..='\u{0e3a}' | '\u{0e47}'..='\u{0e4e}'
        | '\u{1160}'..='\u{11ff}' | '\u{1ab0}'..='\u{1aff}' | '\u{200d}' | '\u{20d0}'..='\u{20ff}' | '\u{3099}'..='\u{309a}' | '\u{fe00}'..='\u{fe0f}' | '\u{1f3fb}'..='\u{1f3ff}' | '\u{e0020}'..='\u{e007f}')
}

fn letters(runs: &[Run], kind: &Kind) -> Vec<Letter> {
    let flag = |c: char| matches!(c, '\u{1f1e6}'..='\u{1f1ff}');
    let mut out: Vec<Letter> = vec![];
    for (run, r) in runs.iter().enumerate() {
        for c in r.t.chars().filter(|c| *c == '\n' || !c.is_control()) {
            if let Some(last) = out.last_mut().filter(|l| l.text != "\n" && c != '\n')
                && (joins(c) || last.text.ends_with('\u{200d}') || (flag(c) && last.text.chars().count() == 1 && last.text.chars().all(flag)))
            {
                last.text.push(c);
                continue;
            }
            out.push(Letter { text: c.into(), run, font: None, ends: false });
        }
    }
    let mut before = None;
    for l in &mut out {
        let set = fonts::set(kind.face, kind.lang, kind.weight(kind.bold || runs[l.run].b));
        let near = before.filter(|(weight, _)| *weight == (kind.bold || runs[l.run].b)).map(|(_, f)| f);
        l.font = set.pick(&l.text, near);
        before = l.font.map(|f| (kind.bold || runs[l.run].b, f));
    }
    for i in 0..out.len().saturating_sub(1) {
        out[i].ends = may_end(&out[i].text, &out[i + 1].text, kind.lang);
    }
    // One or two letters of a Thai phrase never stand alone at its start or end.
    let is_thai = |i: usize| out.get(i).is_some_and(|l| l.text.starts_with(thai));
    let short: Vec<usize> = (0..out.len().saturating_sub(1)).filter(|&i| is_thai(i) && is_thai(i + 1) && (i == 0 || !is_thai(i - 1) || !is_thai(i + 2) || !is_thai(i + 3))).collect();
    for i in short {
        out[i].ends = false;
    }
    out
}

/// Written without spaces between words. Hangul is not.
fn unspaced(c: char) -> bool {
    matches!(c, '\u{2e80}'..='\u{303f}' | '\u{3040}'..='\u{30ff}' | '\u{31f0}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{ff01}'..='\u{ff9f}' | '\u{20000}'..='\u{3ffff}')
}
fn thai(c: char) -> bool {
    matches!(c, '\u{0e00}'..='\u{0e7f}')
}

/// Never at the start of a line, and never at its end.
const NOT_FIRST: &str = "、。，．・：；？！ゝゞ々ー）」』】〕〉》’”)]}〟ぁぃぅぇぉっゃゅょゎァィゥェォッャュョヮヵヶ％‰°,.:;!?…‥%、｡｣ｰ";
const NOT_LAST: &str = "（「『【〔〈《‘“([{〝｢$¥￥₩€£";

fn may_end(a: &str, b: &str, lang: &str) -> bool {
    let (Some(last), Some(next)) = (a.chars().next(), b.chars().next()) else { return false };
    let space = |c: char| c.is_whitespace() && !matches!(c, '\u{a0}' | '\u{202f}' | '\u{2007}');
    if space(next) || next == '\u{200b}' {
        return false;
    }
    if space(last) || last == '\u{200b}' {
        return true;
    }
    if NOT_FIRST.contains(next) || NOT_LAST.contains(last) || matches!(next, '\u{a0}' | '\u{202f}' | '\u{2060}') || matches!(last, '\u{a0}' | '\u{202f}' | '\u{2060}') {
        return false;
    }
    if thai(last) && thai(next) {
        // Without a dictionary only these are sure to be between syllables: before a vowel that is written first, and after a silent letter or a repeat.
        return matches!(next, '\u{0e40}'..='\u{0e44}') || a.ends_with(['\u{0e4c}', '\u{0e46}']);
    }
    if unspaced(last) || unspaced(next) {
        return lang != "ko";
    }
    matches!(last, '-' | '\u{2013}' | '\u{2014}') && next.is_alphanumeric()
}

/// Cuts letters into pieces of one font and one run, with their widths.
fn pieces(line: &[Letter], runs: &[Run], kind: &Kind) -> Vec<Piece> {
    let mut out: Vec<(usize, Piece)> = vec![];
    for l in line {
        let same = |p: &Piece| p.font.map(std::ptr::from_ref) == l.font.map(std::ptr::from_ref);
        if let Some((_, p)) = out.last_mut().filter(|(run, p)| *run == l.run && same(p)) {
            p.text.push_str(&l.text);
            continue;
        }
        let (r, look) = (&runs[l.run], &kind.looks[l.run]);
        out.push((l.run, Piece {
            x: 0.0, w: 0.0, text: l.text.clone(), font: l.font, bold: kind.bold || r.b, italic: r.i, under: r.u || !r.a.is_empty(), strike: r.s, color: look.color, mark: look.mark, link: r.a.clone(),
        }));
    }
    let mut x = 0.0;
    for (_, p) in &mut out {
        p.x = x;
        p.w = wide(p.font, &p.text) * kind.size;
        x += p.w;
    }
    out.into_iter().map(|(_, p)| p).collect()
}

fn wide(font: Option<&'static Font>, text: &str) -> f32 {
    font.map_or_else(|| text.chars().map(guess).sum(), |f| fonts::width(f, text))
}

/// How wide a letter is that no font of the computer has: the lines still have to break somewhere.
pub fn guess(c: char) -> f32 {
    match c {
        _ if joins(c) => 0.0,
        _ if unspaced(c) || matches!(c, '\u{1100}'..='\u{115f}' | '\u{3130}'..='\u{318f}' | '\u{ac00}'..='\u{d7a3}' | '\u{1f000}'..='\u{1faff}') => 1.0,
        _ => 0.55,
    }
}

fn width(line: &[Letter], size: f32) -> f32 {
    let mut out = 0.0;
    let mut rest = line;
    while let Some(first) = rest.first() {
        let same = |l: &&Letter| l.run == first.run && l.font.map(std::ptr::from_ref) == first.font.map(std::ptr::from_ref);
        let n = rest.iter().take_while(same).count();
        out += wide(first.font, &rest[..n].iter().map(|l| l.text.as_str()).collect::<String>());
        rest = &rest[n..];
    }
    out * size
}

fn trimmed(line: &[Letter]) -> &[Letter] {
    let end = line.iter().rposition(|l| !l.text.trim().is_empty()).map_or(0, |i| i + 1);
    &line[..end]
}

/// The lines of a text in a room, each starting at 0. A text that ends in a line break has an empty line at its end.
pub fn lines(runs: &[Run], kind: &Kind, room: f32) -> Vec<Line> {
    let all = letters(runs, kind);
    let mut out: Vec<Line> = vec![];
    let one = |line: &[Letter], hard: bool, cut: bool| {
        let seen = trimmed(line);
        let pieces = pieces(seen, runs, kind);
        let w = pieces.last().map_or(0.0, |p| p.x + p.w);
        Line { y: 0.0, w, pieces, tail: line[seen.len()..].iter().map(|l| l.text.as_str()).collect(), hard, cut }
    };
    let blocks: Vec<&[Letter]> = all.split(|l| l.text == "\n").collect();
    for (i, block) in blocks.iter().enumerate() {
        let hard = i + 1 < blocks.len();
        let (mut start, mut at, mut used) = (0, 0, 0.0);
        while at < block.len() {
            let end = block[at..].iter().position(|l| l.ends).map_or(block.len(), |n| at + n + 1);
            // So many letters fit on no line, and measuring them again and again would take long.
            let endless = end - at > 600;
            let (full, seen) = if endless { (f32::MAX, f32::MAX) } else { (width(&block[at..end], kind.size), width(trimmed(&block[at..end]), kind.size)) };
            if used + seen <= room + 0.01 {
                used += full;
                at = end;
                continue;
            }
            if start < at {
                out.push(one(&block[start..at], false, false));
                (start, used) = (at, 0.0);
                continue;
            }
            // One word that is wider than the room.
            let (mut fits, mut over) = (at + 1, end.min(at + 600) + 1);
            while over - fits > 1 {
                let middle = (fits + over) / 2;
                if width(&block[at..middle], kind.size) <= room { fits = middle } else { over = middle }
            }
            out.push(one(&block[at..fits], false, true));
            (start, at, used) = (fits, fits, 0.0);
        }
        if start < block.len() || block.is_empty() {
            out.push(one(&block[start..], hard, false));
        } else if let Some(last) = out.last_mut().filter(|_| hard) {
            last.hard = true;
        }
    }
    out
}
