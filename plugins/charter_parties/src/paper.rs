//! The report on A4 pages. The preview and the PDF are drawn from the same list of words and lines.
use crate::fonts;
use crate::report::{Part, Words};
use crate::store::{self, Rec};
use crate::{clock, files, view};
use krilla::Document;
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point};
use krilla::metadata::Metadata;
use krilla::page::PageSettings;
use krilla::paint::{Fill, Stroke};
use krilla::surface::Surface;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, LANGS};
use std::fmt::Write;

const W: f32 = 595.0;
const H: f32 = 842.0;
const SIDE: f32 = 42.0;
const WIDE: f32 = W - 2.0 * SIDE;
const FOOT: f32 = H - 46.0;
const LINE: f32 = 12.0;
const BODY: f32 = 8.5;
const LABEL: f32 = 104.0;
const INK: u8 = 0x1f;
const PALE: u8 = 0x70;
const RULE: u8 = 0xd4;

enum Op {
    Text { x: f32, y: f32, size: f32, bold: bool, ink: u8, right: bool, s: String },
    Line { x1: f32, x2: f32, y: f32, ink: u8 },
}

struct Sheet<'a> {
    lang: &'a str,
    pages: Vec<Vec<Op>>,
    y: f32,
}

fn weight(bold: bool) -> u16 {
    if bold { 600 } else { 400 }
}

impl Sheet<'_> {
    fn put(&mut self, op: Op) {
        if let Some(page) = self.pages.last_mut() {
            page.push(op);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, x: f32, y: f32, size: f32, bold: bool, ink: u8, right: bool, s: &str) {
        if !s.trim().is_empty() {
            self.put(Op::Text { x, y, size, bold, ink, right, s: s.to_string() });
        }
    }

    fn turn(&mut self) {
        self.pages.push(vec![]);
        self.y = SIDE + 8.0;
    }

    /// Goes to a new page when this much does not fit any more.
    fn room(&mut self, need: f32) -> bool {
        let full = self.y + need > FOOT;
        if full {
            self.turn();
        }
        full
    }

    fn wide(&self, bold: bool, s: &str) -> f32 {
        fonts::width(self.lang, weight(bold), BODY, s)
    }

    /// Breaks at spaces, and inside a word that is longer than the line.
    fn wrap(&self, s: &str, bold: bool, max: f32) -> Vec<String> {
        let mut out = vec![];
        for line in s.lines() {
            let (mut now, mut wide) = (String::new(), 0.0);
            for word in line.split_inclusive(' ') {
                let w = self.wide(bold, word);
                if wide + self.wide(bold, word.trim_end()) > max && !now.is_empty() {
                    out.push(std::mem::take(&mut now));
                    wide = 0.0;
                }
                if w <= max {
                    now += word;
                    wide += w;
                    continue;
                }
                for c in word.chars() {
                    let w = self.wide(bold, c.encode_utf8(&mut [0; 4]));
                    if wide + w > max && !now.is_empty() {
                        out.push(std::mem::take(&mut now));
                        wide = 0.0;
                    }
                    now.push(c);
                    wide += w;
                }
            }
            out.push(now);
        }
        if out.is_empty() { vec![String::new()] } else { out }
    }

    fn title(&mut self, s: &str) {
        // A title does not stay alone at the foot of a page.
        self.room(58.0);
        self.y += 12.0;
        self.text(SIDE, self.y, 10.5, true, INK, false, s);
        self.y += 5.0;
        self.put(Op::Line { x1: SIDE, x2: W - SIDE, y: self.y, ink: RULE });
        self.y += 13.0;
    }

    /// Two columns of names and values. What is long takes the whole width.
    fn pairs(&mut self, all: &[(String, String)]) {
        let half = WIDE / 2.0;
        let mut left: Option<f32> = None;
        for (name, value) in all {
            let label = if name.is_empty() { 0.0 } else { LABEL };
            let whole = name.is_empty() || value.contains('\n') || self.wide(false, value) > (half - label - 8.0) * 2.0;
            let max = if whole { WIDE - label } else { half - label - 8.0 };
            let (names, values) = (self.wrap(name, false, LABEL - 8.0), self.wrap(value, false, max));
            let high = names.len().max(values.len()) as f32 * LINE;
            if let Some(end) = left.filter(|_| whole) {
                self.y = end;
                left = None;
            }
            let x = if let Some(end) = left {
                // Its neighbour on the left began at this height.
                if self.y + high > FOOT {
                    self.y = end;
                    left = None;
                    SIDE
                } else {
                    SIDE + half
                }
            } else {
                SIDE
            };
            if x == SIDE && high < FOOT / 2.0 {
                self.room(high);
            }
            let start = self.y;
            for (i, line) in names.iter().enumerate() {
                self.text(x, start + i as f32 * LINE, BODY, false, PALE, false, line);
            }
            for line in &values {
                self.room(0.0);
                self.text(x + label, self.y, BODY, false, INK, false, line);
                self.y += LINE;
            }
            let end = if self.y < start { self.y } else { start + high };
            if whole {
                self.y = end;
            } else if let Some(other) = left.take() {
                self.y = end.max(other);
            } else {
                self.y = start;
                left = Some(end);
            }
        }
        if let Some(end) = left {
            self.y = end;
        }
    }

    fn table(&mut self, heads: &[(String, bool)], body: &[Vec<String>]) {
        const GAP: f32 = 7.0;
        let want: Vec<f32> = (0..heads.len())
            .map(|i| body.iter().filter_map(|r| r.get(i)).map(|c| c.lines().map(|l| self.wide(false, l)).fold(0.0, f32::max)).fold(self.wide(true, &heads[i].0), f32::max).max(14.0) + 1.0)
            .collect();
        let room = WIDE - GAP * heads.len().saturating_sub(1) as f32;
        let total: f32 = want.iter().sum();
        let wide: Vec<f32> = if total <= room {
            // What is left goes to the columns with words.
            let words = heads.iter().filter(|h| !h.1).count().max(1) as f32;
            let more = ((room - total) / words).min(60.0);
            want.iter().zip(heads).map(|(w, h)| if h.1 { *w } else { w + more }).collect()
        } else {
            // Short columns keep what they need; the long ones share the rest.
            let fair = room / heads.len() as f32;
            let short: f32 = want.iter().filter(|w| **w <= fair).sum();
            let long: f32 = want.iter().filter(|w| **w > fair).sum();
            want.iter().map(|w| if *w <= fair { *w } else { w * (room - short) / long }).collect()
        };
        let row = |on: &mut Self, cells: &[Vec<String>], head: bool| {
            let mut x = SIDE;
            for (i, lines) in cells.iter().enumerate() {
                let right = heads[i].1;
                for (k, line) in lines.iter().enumerate() {
                    on.text(if right { x + wide[i] } else { x }, on.y + k as f32 * LINE, BODY, head, if head { PALE } else { INK }, right, line.trim_end());
                }
                x += wide[i] + GAP;
            }
            on.y += cells.iter().map(Vec::len).max().unwrap_or(1) as f32 * LINE;
        };
        let names: Vec<Vec<String>> = heads.iter().zip(&wide).map(|(h, w)| self.wrap(&h.0, true, *w)).collect();
        row(self, &names, true);
        for r in body {
            let mut cells: Vec<Vec<String>> = r.iter().zip(&wide).map(|(c, w)| self.wrap(c, false, *w)).collect();
            // A cell longer than a page goes on over the next ones.
            loop {
                let high = cells.iter().map(Vec::len).max().unwrap_or(1);
                if self.room((high as f32 * LINE).min(FOOT / 2.0)) {
                    row(self, &names, true);
                }
                let fits = (((FOOT - self.y) / LINE) as usize).max(1);
                let rest: Vec<Vec<String>> = cells.iter_mut().map(|c| c.split_off(fits.min(c.len()))).collect();
                row(self, &cells, false);
                if rest.iter().all(Vec::is_empty) {
                    break;
                }
                self.turn();
                row(self, &names, true);
                cells = rest;
            }
            self.put(Op::Line { x1: SIDE, x2: W - SIDE, y: self.y - 8.5, ink: 0xec });
            self.y += 3.0;
        }
    }
}

fn pages(w: &Words, r: &Rec, parts: &[Part]) -> Vec<Vec<Op>> {
    let mut on = Sheet { lang: w.lang, pages: vec![vec![]], y: SIDE + 14.0 };
    let name = view::title(&r.kind, &r.doc);
    on.text(SIDE, on.y, 17.0, true, INK, false, &w.t("report.title"));
    on.text(W - SIDE, on.y, BODY, false, PALE, true, &clock::show_day(clock::today()));
    on.y += 17.0;
    let head = [r.no.as_str(), &name].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" · ");
    for line in on.wrap(&head, true, WIDE * BODY / 10.5) {
        on.text(SIDE, on.y, 10.5, true, INK, false, &line);
        on.y += 14.0;
    }
    for p in parts {
        on.title(&p.title);
        on.pairs(&p.pairs);
        if let Some((heads, body)) = &p.table {
            on.table(heads, body);
        }
    }
    let n = on.pages.len();
    let short: String = head.chars().take(80).collect();
    for (i, page) in on.pages.iter_mut().enumerate() {
        page.push(Op::Text { x: SIDE, y: H - 26.0, size: 7.5, bold: false, ink: PALE, right: false, s: short.clone() });
        page.push(Op::Text { x: W - SIDE, y: H - 26.0, size: 7.5, bold: false, ink: PALE, right: true, s: format!("{} / {n}", i + 1) });
    }
    on.pages
}

fn svg(page: &[Op]) -> String {
    let mut out = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {W} {H}\" font-family=\"'Helvetica Neue','Segoe UI','Apple SD Gothic Neo','Malgun Gothic',sans-serif\"><rect width=\"{W}\" height=\"{H}\" fill=\"#fff\"/>");
    for op in page {
        let _ = match op {
            Op::Text { x, y, size, bold, ink, right, s } => {
                let safe = s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
                write!(out, "<text x=\"{x:.1}\" y=\"{y:.1}\" font-size=\"{size}\" font-weight=\"{}\" fill=\"#{ink:02x}{ink:02x}{ink:02x}\"{}>{safe}</text>", weight(*bold), if *right { " text-anchor=\"end\"" } else { "" })
            }
            Op::Line { x1, x2, y, ink } => write!(out, "<path d=\"M{x1:.1} {y:.1}H{x2:.1}\" stroke=\"#{ink:02x}{ink:02x}{ink:02x}\" stroke-width=\".7\"/>"),
        };
    }
    out + "</svg>"
}

fn draw(on: &mut Surface, lang: &str, op: &Op) -> Option<()> {
    let grey = |ink: u8| rgb::Color::new(ink, ink, ink);
    match op {
        Op::Text { x, y, size, bold, ink, right, s } => {
            let runs = fonts::runs(lang, weight(*bold), s);
            let mut at = if *right { x - size * runs.iter().map(|r| r.width).sum::<f32>() } else { *x };
            on.set_fill(Some(Fill { paint: grey(*ink).into(), ..Fill::default() }));
            for run in runs {
                on.draw_glyphs(Point::from_xy(at, *y), &run.glyphs, run.font, s, *size, false);
                at += size * run.width;
            }
        }
        Op::Line { x1, x2, y, ink } => {
            let mut path = PathBuilder::new();
            path.move_to(*x1, *y);
            path.line_to(*x2, *y);
            on.set_fill(None);
            on.set_stroke(Some(Stroke { paint: grey(*ink).into(), width: 0.7, ..Stroke::default() }));
            on.draw_path(&path.finish()?);
            on.set_stroke(None);
        }
    }
    Some(())
}

fn pdf(pages: &[Vec<Op>], lang: &str, title: &str) -> Out<Vec<u8>> {
    // A computer without fonts for a language would leave its letters out and say nothing.
    if pages.iter().flatten().any(|op| matches!(op, Op::Text { bold, s, .. } if !fonts::draws(lang, weight(*bold), s))) {
        return Err(user("error.fonts"));
    }
    let failed = || user("error.failed");
    let mut document = Document::new();
    for page in pages {
        let mut sheet = document.start_page_with(PageSettings::from_wh(W, H).ok_or_else(failed)?);
        let mut on = sheet.surface();
        for op in page {
            draw(&mut on, lang, op);
        }
        on.finish();
        sheet.finish();
    }
    document.set_metadata(Metadata::new().language(lang.into()).title(title.into()));
    document.finish().map_err(|e| {
        eprintln!("pdf: {e:?}");
        failed()
    })
}

/// A language the texts are there for; English when nobody chose.
pub fn lang(args: &Value) -> &'static str {
    let want = s(args, "lang");
    LANGS.into_iter().find(|l| *l == want).unwrap_or("en")
}

fn laid(app: &App, args: &Value) -> Out<(Rec, Vec<Vec<Op>>)> {
    let c = app.db()?;
    let r = store::need(&c, args["id"].as_i64().unwrap_or(0))?;
    let around = view::around(&c, &r)?;
    let env = app.env();
    let words = Words { texts: &env.texts, lang: lang(args) };
    let parts = words.parts(&r, &store::settings(&c)?, &around, args["turns"] == true);
    let pages = pages(&words, &r, &parts);
    Ok((r, pages))
}

pub fn look(app: &App, args: &Value) -> Rpc {
    let (_, pages) = laid(app, args)?;
    Ok(json!({ "pages": pages.iter().map(|p| svg(p)).collect::<Vec<_>>() }))
}

pub fn save(app: &App, args: &Value) -> Rpc {
    let (r, pages) = laid(app, args)?;
    let title = [r.no.as_str(), &view::title(&r.kind, &r.doc)].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" ");
    let name = if title.is_empty() { "charter".into() } else { title };
    let bytes = pdf(&pages, lang(args), &name)?;
    files::export(&app.env(), &format!("{name}.pdf"), &bytes)
}
