//! Lines: where words may be parted and what stands on each line.
use super::font::{self, Fonts, Mark, Style, is_silent, is_wide};

/// Words in one look. `tag` says which field of the resume they are, for editing them where they stand.
#[derive(Debug, Clone, Default)]
pub struct Bit {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub under: bool,
    pub href: Option<String>,
    pub color: String,
    pub tag: Option<usize>,
}

/// Part of a line drawn with one face.
#[derive(Debug, Clone)]
pub struct Run {
    pub text: String,
    pub x: f64,
    pub w: f64,
    pub face: usize,
    pub skew: bool,
    pub bit: usize,
}

#[derive(Debug, Clone, Default)]
pub struct Line {
    pub runs: Vec<Run>,
    pub w: f64,
}

struct Cell {
    c: char,
    m: Mark,
    bit: usize,
    w: f64,
}

/// These do not begin a line.
const NOT_FIRST: &str = "、。，．・：；？！）］｝〉》」』】〕〗〙’”‰′″℃%ー々ぁぃぅぇぉっゃゅょゎァィゥェォッャュョヮヵヶ)]}.,:;!?…—～〜•";
/// These do not end one.
const NOT_LAST: &str = "（［｛〈《「『【〔〖〘‘“([{•";

/// Korean is parted between words, Chinese and Japanese between characters.
fn may_part(a: &Cell, b: &Cell) -> bool {
    let (x, y) = (a.c, b.c);
    if y == ' ' || NOT_FIRST.contains(y) || NOT_LAST.contains(x) {
        return false;
    }
    if x == ' ' {
        return true;
    }
    let ideograph = |c: char| is_wide(c) && !font::is_hangul(c);
    ideograph(x) || ideograph(y) || (matches!(x, '-' | '/' | '–') && y.is_alphabetic())
}

/// Parts `bits` into lines of at most `room`. A word longer than the line is parted between its characters.
pub fn lines(fonts: &mut Fonts, bits: &[Bit], base: usize, size: f64, room: f64, missing: &mut Vec<char>) -> Vec<Line> {
    let mut cells: Vec<Cell> = vec![];
    for (n, b) in bits.iter().enumerate() {
        let style = Style { base, bold: b.bold, italic: b.italic };
        for c in b.text.chars().filter(|c| !is_silent(*c)) {
            let mut m = fonts.mark(c, style);
            // A space between two words of the same face stays in it, so the words stay one run.
            if c == ' '
                && let Some(last) = cells.last().filter(|l| l.bit == n && l.c != ' ' && is_wide(l.c))
            {
                let (lead, skew) = (last.m.face, last.m.skew);
                if let Some(s) = fonts.space_in(lead) {
                    m = Mark { face: lead, skew, ..s };
                }
            }
            if m.missing && !missing.contains(&c) {
                missing.push(c);
            }
            cells.push(Cell { c: if m.missing { '□' } else { c }, w: m.wide * size, m, bit: n });
        }
    }
    let mut out = vec![];
    let mut from = 0;
    while from < cells.len() {
        while from < cells.len() && cells[from].c == ' ' && !out.is_empty() {
            from += 1;
        }
        let (mut w, mut to, mut good) = (0.0, from, None);
        while to < cells.len() {
            let c = &cells[to];
            if to > from && may_part(&cells[to - 1], c) {
                good = Some(to);
            }
            if c.c != ' ' && w + c.w > room + 0.001 && to > from {
                break;
            }
            w += c.w;
            to += 1;
        }
        let end = if to == cells.len() { to } else { good.unwrap_or(to) };
        if end > from {
            out.push(line(&cells[from..end]));
        }
        from = end.max(from + 1).min(cells.len());
    }
    out
}

fn line(cells: &[Cell]) -> Line {
    let end = cells.iter().rposition(|c| c.c != ' ').map_or(0, |n| n + 1);
    let mut l = Line::default();
    for c in &cells[..end] {
        match l.runs.last_mut() {
            Some(r) if r.face == c.m.face && r.skew == c.m.skew && r.bit == c.bit => {
                r.text.push(c.c);
                r.w += c.w;
            }
            _ => l.runs.push(Run { text: c.c.to_string(), x: l.w, w: c.w, face: c.m.face, skew: c.m.skew, bit: c.bit }),
        }
        l.w += c.w;
    }
    l
}
