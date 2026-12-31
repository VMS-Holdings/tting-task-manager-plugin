//! A report as a row of blocks. One description makes the pages of a PDF here and a Word file in `docx`.
use crate::fonts;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    Plain,
    Good,
    Warn,
    Bad,
    Quiet,
}

impl Tone {
    pub fn color(self) -> &'static str {
        match self {
            Tone::Plain => "#1b1f23",
            Tone::Good => "#1d7a46",
            Tone::Warn => "#8a5a00",
            Tone::Bad => "#b3261e",
            Tone::Quiet => "#66707a",
        }
    }
}

pub type Picture = Arc<Vec<u8>>;

pub enum Block {
    Title(String, String),
    /// A state that must not be overlooked, such as "in progress".
    Mark(String, Tone),
    Facts(Vec<(String, String)>),
    Head(String),
    Text(String),
    /// A question with its answer, and what was written under it.
    Answer { ask: String, said: String, tone: Tone, more: Vec<String> },
    /// The first row is the head. The widths are parts of the whole.
    Table(Vec<f32>, Vec<Vec<String>>),
    Photos(Vec<(Picture, String)>),
    Sign { who: String, at: String, drawn: Option<Picture> },
}

pub enum Op {
    Text { x: f32, y: f32, size: f32, weight: u16, color: &'static str, words: String },
    Rect { x: f32, y: f32, w: f32, h: f32, color: &'static str },
    Image { x: f32, y: f32, w: f32, h: f32, picture: Picture },
}

pub struct Page {
    pub size: (f32, f32),
    pub ops: Vec<Op>,
}

pub const A4: (f32, f32) = (595.276, 841.89);
pub const A5: (f32, f32) = (419.528, 595.276);
const SIDE: f32 = 48.0;
const TOP: f32 = 48.0;
const FOOT: f32 = 44.0;
const LINE: &str = "#d9dde1";
const SOFT: &str = "#f3f5f6";

fn alone(c: char) -> bool {
    matches!(c as u32, 0x2e80..=0x9fff | 0xf900..=0xfaff | 0xff00..=0xffef | 0x20000..=0x3ffff)
}

/// Lines no wider than `wide`: cut at spaces, between Chinese and Japanese letters, and inside a word only when it is longer than a line.
pub fn wrap(lang: &str, weight: u16, size: f32, wide: f32, text: &str) -> Vec<String> {
    let width = |s: &str| fonts::width(lang, weight, size, s);
    let mut out = vec![];
    for para in text.lines() {
        let mut line = String::new();
        let mut word = String::new();
        let mut words: Vec<String> = vec![];
        for c in para.chars() {
            if alone(c) && !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
            word.push(c);
            if alone(c) || c == ' ' {
                words.push(std::mem::take(&mut word));
            }
        }
        words.push(word);
        for w in words {
            if width(line.trim_start()) + width(w.trim_end()) <= wide {
                line += &w;
                continue;
            }
            if !line.trim().is_empty() {
                out.push(std::mem::take(&mut line).trim_end().to_string());
            }
            line.clear();
            for c in w.chars() {
                if width(&line) + width(&c.to_string()) > wide && !line.is_empty() {
                    out.push(std::mem::take(&mut line));
                }
                line.push(c);
            }
        }
        out.push(line.trim_end().to_string());
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

struct Sheet<'a> {
    lang: &'a str,
    pages: Vec<Page>,
    y: f32,
}

impl Sheet<'_> {
    fn wide(&self) -> f32 {
        A4.0 - 2.0 * SIDE
    }

    fn turn(&mut self) {
        self.pages.push(Page { size: A4, ops: vec![] });
        self.y = TOP;
    }

    /// Begins a new page when less than this is left.
    fn room(&mut self, h: f32) {
        if self.y + h > A4.1 - FOOT && self.y > TOP {
            self.turn();
        }
    }

    fn put(&mut self, op: Op) {
        self.pages.last_mut().expect("a page is open").ops.push(op);
    }

    fn line(&mut self, x: f32, size: f32, weight: u16, color: &'static str, words: &str) {
        self.put(Op::Text { x, y: self.y + size * 0.86, size, weight, color, words: words.to_string() });
    }

    fn text(&mut self, x: f32, wide: f32, (size, weight): (f32, u16), color: &'static str, words: &str) {
        for l in wrap(self.lang, weight, size, wide, words) {
            self.room(size * 1.45);
            self.line(x, size, weight, color, &l);
            self.y += size * 1.45;
        }
    }

    fn rule(&mut self) {
        self.put(Op::Rect { x: SIDE, y: self.y, w: self.wide(), h: 0.6, color: LINE });
    }

    fn picture(&mut self, x: f32, most: (f32, f32), picture: &Picture) -> f32 {
        let Some((w, h)) = crate::pdf::picture_size(picture) else { return 0.0 };
        let by = (most.0 / w).min(most.1 / h);
        self.put(Op::Image { x, y: self.y, w: w * by, h: h * by, picture: picture.clone() });
        h * by
    }

    fn row(&mut self, parts: &[f32], cells: &[String], head: bool) {
        let whole: f32 = parts.iter().sum();
        let (size, weight) = (9.0, if head { 600 } else { 400 });
        let wide = self.wide();
        let mut x = SIDE;
        let cells: Vec<(f32, Vec<String>)> = parts
            .iter()
            .zip(cells)
            .map(|(p, c)| {
                let w = wide * p / whole;
                x += w;
                (x - w + 5.0, wrap(self.lang, weight, size, w - 10.0, c))
            })
            .collect();
        let tall = cells.iter().map(|c| c.1.len()).max().unwrap_or(1);
        // A row longer than a page goes on over the next ones.
        let mut from = 0;
        while from < tall {
            self.room((tall - from).min(4) as f32 * 13.0 + 8.0);
            let fits = (((A4.1 - FOOT - self.y - 8.0) / 13.0) as usize).max(1).min(tall - from);
            let h = fits as f32 * 13.0 + 8.0;
            if head {
                self.put(Op::Rect { x: SIDE, y: self.y, w: wide, h, color: SOFT });
            }
            for (x, lines) in &cells {
                for (i, l) in lines.iter().skip(from).take(fits).enumerate() {
                    self.put(Op::Text { x: *x, y: self.y + 4.0 + 13.0 * i as f32 + 9.0, size, weight, color: Tone::Plain.color(), words: l.clone() });
                }
            }
            self.y += h;
            self.rule();
            from += fits;
        }
    }

    fn block(&mut self, b: &Block) {
        let wide = self.wide();
        match b {
            Block::Title(title, sub) => {
                self.text(SIDE, wide, (18.0, 700), Tone::Plain.color(), title);
                self.text(SIDE, wide, (9.5, 400), Tone::Quiet.color(), sub);
                self.y += 8.0;
            }
            Block::Mark(words, tone) => {
                self.room(30.0);
                self.put(Op::Rect { x: SIDE, y: self.y, w: wide, h: 24.0, color: SOFT });
                self.put(Op::Rect { x: SIDE, y: self.y, w: 3.0, h: 24.0, color: tone.color() });
                self.y += 6.0;
                self.line(SIDE + 12.0, 11.0, 700, tone.color(), words);
                self.y += 26.0;
            }
            Block::Facts(facts) => {
                for (label, value) in facts.iter().filter(|f| !f.1.trim().is_empty()) {
                    let names = wrap(self.lang, 400, 9.5, 100.0, label);
                    self.room(14.0 * names.len() as f32);
                    let top = self.y;
                    for n in &names {
                        self.line(SIDE, 9.5, 400, Tone::Quiet.color(), n);
                        self.y += 13.8;
                    }
                    let (page, under) = (self.pages.len(), self.y);
                    self.y = top;
                    self.text(SIDE + 110.0, wide - 110.0, (9.5, 400), Tone::Plain.color(), value);
                    if self.pages.len() == page {
                        self.y = self.y.max(under);
                    }
                }
                self.y += 6.0;
            }
            Block::Head(words) => {
                self.room(100.0);
                self.y += 12.0;
                self.text(SIDE, wide, (12.5, 700), Tone::Plain.color(), words);
                self.rule();
                self.y += 7.0;
            }
            Block::Text(words) => {
                self.text(SIDE, wide, (10.0, 400), Tone::Plain.color(), words);
                self.y += 4.0;
            }
            Block::Answer { ask, said, tone, more } => {
                self.room(34.0);
                let (page, top) = (self.pages.len(), self.y);
                self.text(SIDE, wide * 0.62, (10.0, 400), Tone::Plain.color(), ask);
                let (after, under) = (self.pages.len(), self.y);
                if after == page {
                    self.y = top;
                }
                self.text(SIDE + wide * 0.66, wide * 0.34, (10.0, 600), tone.color(), said);
                if self.pages.len() == after {
                    self.y = self.y.max(under);
                }
                for m in more.iter().filter(|m| !m.trim().is_empty()) {
                    self.text(SIDE + 10.0, wide - 10.0, (9.0, 400), Tone::Quiet.color(), m);
                }
                self.y += 3.0;
                self.rule();
                self.y += 5.0;
            }
            Block::Table(parts, rows) => {
                for (i, r) in rows.iter().enumerate() {
                    self.row(parts, r, i == 0);
                }
                self.y += 6.0;
            }
            Block::Photos(photos) => {
                let each = (wide - 12.0) / 2.0;
                for pair in photos.chunks(2) {
                    self.room(190.0);
                    let top = self.y;
                    let tall = pair.iter().enumerate().map(|(i, (p, _))| self.picture(SIDE + i as f32 * (each + 12.0), (each, 165.0), p)).fold(0.0, f32::max);
                    self.y = top + tall + 4.0;
                    for (i, (_, words)) in pair.iter().enumerate() {
                        let line = wrap(self.lang, 400, 8.5, each, words).swap_remove(0);
                        self.line(SIDE + i as f32 * (each + 12.0), 8.5, 400, Tone::Quiet.color(), &line);
                    }
                    self.y += 20.0;
                }
            }
            Block::Sign { who, at, drawn } => {
                self.room(62.0);
                self.line(SIDE, 10.0, 600, Tone::Plain.color(), who);
                let top = self.y;
                self.y += 14.0;
                self.line(SIDE, 8.5, 400, Tone::Quiet.color(), at);
                self.y = top;
                if let Some(p) = drawn {
                    self.picture(SIDE + wide * 0.5, (wide * 0.5, 46.0), p);
                }
                self.y = top + 50.0;
                self.rule();
                self.y += 6.0;
            }
        }
    }
}

/// A4 pages, each with `foot` and its number at the bottom.
pub fn pages(lang: &str, blocks: &[Block], foot: &str) -> Vec<Page> {
    let mut on = Sheet { lang, pages: vec![], y: 0.0 };
    on.turn();
    blocks.iter().for_each(|b| on.block(b));
    let n = on.pages.len();
    for (i, p) in on.pages.iter_mut().enumerate() {
        let number = format!("{} / {n}", i + 1);
        let x = A4.0 - SIDE - fonts::width(lang, 400, 8.0, &number);
        let mut put = |x, words| p.ops.push(Op::Text { x, y: A4.1 - 24.0, size: 8.0, weight: 400, color: Tone::Quiet.color(), words });
        put(SIDE, wrap(lang, 400, 8.0, A4.0 - 2.0 * SIDE - 60.0, foot).swap_remove(0));
        put(x, number);
    }
    on.pages
}

/// What hangs at the place of work: A5, readable from a few steps away.
pub struct Tag {
    pub kind: String,
    pub no: String,
    pub title: String,
    pub facts: Vec<(String, String)>,
    /// Shown large when the work may not go on.
    pub mark: Option<String>,
    pub code: String,
    pub under_code: String,
}

pub fn tag(lang: &str, t: &Tag) -> Page {
    let (side, wide) = (30.0, A5.0 - 60.0);
    let mut ops = vec![Op::Rect { x: 0.0, y: 0.0, w: A5.0, h: 62.0, color: if t.mark.is_some() { Tone::Bad.color() } else { "#0f4c4a" } }];
    let mut text = |x: f32, y: f32, size: f32, weight: u16, color: &'static str, words: String| ops.push(Op::Text { x, y, size, weight, color, words });
    text(side, 39.0, 22.0, 700, "#ffffff", t.kind.clone());
    text(A5.0 - side - fonts::width(lang, 700, 16.0, &t.no), 38.0, 16.0, 700, "#ffffff", t.no.clone());
    let mut y = 92.0;
    if let Some(mark) = &t.mark {
        text(side, y + 10.0, 30.0, 700, Tone::Bad.color(), mark.clone());
        y += 40.0;
    }
    for l in wrap(lang, 700, 24.0, wide, &t.title).into_iter().take(3) {
        text(side, y + 4.0, 24.0, 700, Tone::Plain.color(), l);
        y += 32.0;
    }
    y += 6.0;
    for (label, value) in t.facts.iter().filter(|f| !f.1.is_empty()) {
        text(side, y, 12.0, 400, Tone::Quiet.color(), label.clone());
        for l in wrap(lang, 600, 16.0, wide - 90.0, value).into_iter().take(2) {
            text(side + 90.0, y + 1.0, 16.0, 600, Tone::Plain.color(), l);
            y += 22.0;
        }
        y += 8.0;
    }
    let edge = 130.0;
    let top = (A5.1 - 30.0 - edge).max(y);
    for (i, l) in wrap(lang, 400, 9.0, wide - edge - 16.0, &t.under_code).into_iter().take(6).enumerate() {
        text(side, top + 12.0 + 13.0 * i as f32, 9.0, 400, Tone::Quiet.color(), l);
    }
    if let Ok(code) = qrcode::QrCode::with_error_correction_level(t.code.as_bytes(), qrcode::EcLevel::M) {
        let n = code.width();
        let dot = edge / n as f32;
        for (i, _) in code.to_colors().iter().enumerate().filter(|(_, c)| **c == qrcode::Color::Dark) {
            // A hair wider, so that no white lines show between the dots.
            ops.push(Op::Rect { x: A5.0 - side - edge + (i % n) as f32 * dot, y: top + (i / n) as f32 * dot, w: dot + 0.15, h: dot + 0.15, color: "#000000" });
        }
    }
    Page { size: A5, ops }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_words_and_long_reports_stay_on_the_paper() {
        for text in ["가".repeat(300), "word ".repeat(80), "x".repeat(400), "点検の結果".repeat(40)] {
            let lines = wrap("ko", 400, 10.0, 200.0, &text);
            assert!(lines.len() > 1 && lines.iter().all(|l| fonts::width("ko", 400, 10.0, l) <= 200.5));
            assert_eq!(lines.concat().replace(' ', ""), text.replace(' ', ""));
        }
        assert_eq!(wrap("ko", 400, 10.0, 200.0, "a\n\nb"), ["a", "", "b"]);
        let long = Block::Table(vec![1.0, 2.0], vec![vec!["a".into(), "b".into()], vec!["x".into(), "가나다 ".repeat(3000)]]);
        let answers = (0..80).map(|i| Block::Answer { ask: format!("{i} {}", "질문 ".repeat(30)), said: "아니요".into(), tone: Tone::Bad, more: vec!["메모".into()] });
        let pages = pages("ko", &answers.chain([long]).collect::<Vec<_>>(), "foot");
        assert!(pages.len() > 3);
        for op in pages.iter().flat_map(|p| &p.ops) {
            if let Op::Text { y, .. } = op {
                assert!(*y <= A4.1 - 20.0, "{y}");
            }
        }
    }
}
