//! A whole slide: its background, the picture at its side, the title, the blocks under it, and what stands at the edges.
use super::shape::{Area, Drawing, Ink, Line, Mark, Para, Photo, Shape, Spot, Words, rounded, slice};
use super::text::{self, Kind as Letters};
use super::tone::{Rgb, Tone, WHITE, best, contrast, mix, parse};
use super::{Mode, PicInfo, Pics, Place, Scene};
use crate::fonts::{self, Face};
use crate::model::{Block, Corner, Kind, Look, Run, Slide, runs};
use crate::themes::{self, Theme};

/// The heights at a scale of 1.
pub const TITLE: f32 = 46.0;
const COVER: f32 = 115.0;
const SECTION: f32 = 84.0;
const TOP: f32 = 64.0;
/// Between the title and what is under it, and between blocks.
const UNDER_TITLE: f32 = 28.0;
pub const GAP: f32 = 24.0;

pub struct Pen<'a> {
    pub slide: &'a Slide,
    pub look: &'a Look,
    pub theme: &'static Theme,
    pub tone: Tone,
    pub pics: &'a Pics,
    pub mode: Mode,
    pub w: f32,
    pub h: f32,
    /// The size of plain text at a scale of 1.
    pub base: f32,
    /// What every size under the title is multiplied by.
    pub k: f32,
    /// Only measuring: nothing is kept.
    pub dry: bool,
    pub shapes: Vec<Shape>,
    pub spots: Vec<Spot>,
    /// How many words were cut since this was last set to 0.
    cuts: usize,
    missing: Vec<i64>,
}

/// A text to put somewhere.
pub struct Put<'a> {
    pub part: String,
    pub kind: &'static str,
    pub runs: &'a [Run],
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub size: f32,
    pub lh: f32,
    pub face: Face,
    pub bold: bool,
    pub color: Rgb,
    /// What is behind it.
    pub on: Rgb,
    pub align: &'static str,
}

/// left, center or right, or what the layout has.
pub fn side(chosen: &str, layout: &'static str) -> &'static str {
    match chosen {
        "left" => "left",
        "center" => "center",
        "right" => "right",
        _ => layout,
    }
}

impl<'a> Pen<'a> {
    pub fn new(slide: &'a Slide, look: &'a Look, pics: &'a Pics, mode: Mode) -> Pen<'a> {
        let theme = themes::theme(&look.theme);
        let base = if matches!(look.amount.as_str(), "much" | "most") { 18.0 } else { 21.0 };
        let w = if look.ratio == "4:3" { 960.0 } else { 1280.0 };
        Pen { slide, look, theme, tone: Tone::of(theme), pics, mode, w, h: 720.0, base, k: 1.0, dry: false, shapes: vec![], spots: vec![], cuts: 0, missing: vec![] }
    }

    pub fn grows(&self) -> bool {
        self.look.ratio == "grow"
    }
    pub fn face(&self) -> Face {
        Face::of(self.theme.face)
    }
    pub fn editing(&self) -> bool {
        self.mode == Mode::Edit
    }
    pub fn add(&mut self, shape: Shape) {
        if !self.dry {
            self.shapes.push(shape);
        }
    }
    pub fn rect(&mut self, a: Area, r: f32, ink: Ink) {
        self.add(Shape::Rect(a, r.min(a.w / 2.0).min(a.h / 2.0).max(0.0), ink));
    }
    /// The theme's rounding for something this big.
    pub fn round(&self) -> f32 {
        self.theme.round
    }
    pub fn spot(&mut self, spot: Spot) {
        if !self.dry {
            self.spots.push(spot);
        }
    }
    pub fn place(&mut self, part: &str, kind: &'static str, area: Area) {
        self.spot(Spot { part: part.into(), kind, area, size: 0.0, weight: 400, lh: 0.0, align: "left", color: None, family: String::new(), level: 0.0, note: "" });
    }
    /// Runs `f` without keeping what it draws.
    pub fn measure<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let before = std::mem::replace(&mut self.dry, true);
        let out = f(self);
        self.dry = before;
        out
    }
    /// A color that can be read on another, or the one next to it that can.
    pub fn seen(&self, c: Rgb, on: Rgb, least: f32) -> Rgb {
        let strong = best(on, &[self.tone.ink, self.tone.paper]);
        (0..=4).map(|i| mix(strong, c, 0.25 * i as f32)).find(|c| contrast(*c, on) >= least).unwrap_or(strong)
    }
    /// The colors that take turns.
    pub fn turn(&self, i: usize) -> Rgb {
        [self.tone.accent, self.tone.second, self.tone.third][i % 3]
    }

    fn looks(&self, runs: &[Run], color: Rgb, on: Rgb) -> Vec<text::Look> {
        runs.iter()
            .map(|r| {
                let own = self.tone.nth(r.c).filter(|c| contrast(*c, on) >= 2.0);
                let link = (!r.a.is_empty() && r.c == 0).then(|| self.seen(self.tone.accent, on, 3.0));
                text::Look { color: own.or(link).unwrap_or(color), mark: self.tone.nth(r.h).map(|c| mix(c, on, 0.24)) }
            })
            .collect()
    }

    pub fn lines(&self, p: &Put) -> Vec<Line> {
        let looks = self.looks(p.runs, p.color, p.on);
        text::lines(p.runs, &Letters { face: p.face, lang: &self.look.lang, bold: p.bold, size: p.size, looks: &looks }, p.w)
    }

    /// Where the baseline stands in a line, as a browser places it.
    pub fn baseline(&self, face: Face, bold: bool, size: f32, lh: f32) -> f32 {
        let first = fonts::set(face, &self.look.lang, if bold { face.bold() } else { 400 }).first();
        let (up, down) = first.map_or((0.9, 0.3), |f| (f.up, f.down));
        let (up, down) = ((up * size).round(), (down * size).round());
        (lh * size - up - down) / 2.0 + up
    }

    /// Moves lines to their place and gives the height they take.
    pub fn stand(&self, lines: &mut [Line], p: &Put, y: f32) -> f32 {
        let step = p.size * p.lh;
        let base = self.baseline(p.face, p.bold, p.size, p.lh);
        for (i, line) in lines.iter_mut().enumerate() {
            line.y = y + step * i as f32 + base;
            let x = p.x + match p.align {
                "center" => (p.w - line.w) / 2.0,
                "right" => p.w - line.w,
                _ => 0.0,
            };
            for piece in &mut line.pieces {
                piece.x += x;
            }
        }
        step * lines.len() as f32
    }

    /// The same text in the narrowest room that needs no more lines, so that no word is left alone on the last one.
    pub fn balanced<'b>(&self, p: Put<'b>) -> Put<'b> {
        let lines = self.lines(&p);
        if self.look.lang == "th" || !(2..=5).contains(&lines.len()) || lines.iter().any(|l| l.hard || l.cut) {
            return p;
        }
        let (mut low, mut high) = (p.w * 0.4, p.w);
        for _ in 0..7 {
            let w = (low + high) / 2.0;
            let now = self.lines(&Put { part: String::new(), w, ..p });
            if now.len() > lines.len() || now.iter().any(|l| l.cut) { low = w } else { high = w }
        }
        let x = p.x + match p.align {
            "center" => (p.w - high) / 2.0,
            "right" => p.w - high,
            _ => 0.0,
        };
        Put { x, w: high, ..p }
    }

    pub fn words(&self, p: &Put, h: f32, paras: Vec<Para>) -> Words {
        let office = fonts::set(p.face, &self.look.lang, if p.bold { p.face.bold() } else { 400 }).office();
        Words { part: p.part.clone(), area: Area::new(p.x, p.y, p.w, h), align: p.align, size: p.size, lh: p.lh, mark: self.seen(self.tone.accent, p.on, 2.5), paras, office }
    }

    pub fn spot_of(&self, p: &Put, h: f32) -> Spot {
        let set = fonts::set(p.face, &self.look.lang, if p.bold { p.face.bold() } else { 400 });
        let weight = set.first().map_or(400, |f| f.weight);
        Spot { part: p.part.clone(), kind: p.kind, area: Area::new(p.x, p.y, p.w, h), size: p.size, weight, lh: p.lh, align: p.align, color: Some(p.color), family: set.css(), level: 0.0, note: "" }
    }

    /// Puts a text and gives its height. An empty one takes a line in the editor and nothing anywhere else.
    pub fn put(&mut self, p: &Put) -> f32 {
        let empty = p.runs.iter().all(|r| r.t.is_empty());
        if empty && !self.editing() {
            return 0.0;
        }
        let mut lines = if empty { vec![] } else { self.lines(p) };
        self.cuts += lines.iter().filter(|l| l.cut && self.look.lang != "th").count();
        let h = self.stand(&mut lines, p, p.y).max(p.size * p.lh);
        if self.dry {
            return h;
        }
        if !empty {
            // Each line the person broke is a paragraph.
            let mut paras: Vec<Para> = vec![];
            let mut open = false;
            for line in lines {
                let hard = line.hard;
                match paras.last_mut().filter(|_| open) {
                    Some(para) => para.lines.push(line),
                    None => paras.push(Para { lines: vec![line], gap: 0.0, indent: 0.0, mark: None }),
                }
                open = !hard;
            }
            let words = self.words(p, h, paras);
            self.add(Shape::Words(words));
        }
        if !p.part.is_empty() {
            let spot = self.spot_of(p, h);
            self.spot(spot);
        }
        h
    }

    /// Whether there is something to draw for a picture's id.
    pub fn has(&mut self, id: i64) -> bool {
        let there = id != 0 && self.pics.contains_key(&id);
        if id != 0 && !there && !self.missing.contains(&id) {
            self.missing.push(id);
        }
        there
    }

    /// A picture in its place: a photo cut to it, a drawing whole in the middle of it, or the empty place to press.
    pub fn picture(&mut self, part: &str, kind: &'static str, pic: &crate::model::Pic, a: Area, round: f32) {
        let round = round.min(a.w / 2.0).min(a.h / 2.0);
        if self.has(pic.pic) {
            let info = &self.pics[&pic.pic];
            let alt = if pic.alt.is_empty() { info.alt.clone() } else { pic.alt.clone() };
            if info.svg.is_empty() {
                let (area, whole) = photo_place(info, a, pic);
                self.add(Shape::Photo(Photo { part: part.into(), id: pic.pic, area, round: if area == a { round } else { 0.0 }, whole, alt }));
                if !info.credit.is_empty() && !self.editing() {
                    self.credit(&info.credit, area);
                }
            } else {
                self.rect(a, round, Ink::fill(self.tone.card));
                let edge = (a.w.min(a.h) * 0.06).min(36.0);
                let (svg, view) = drawing(info, &self.tone);
                self.add(Shape::Drawing(Drawing { part: part.into(), area: Area::new(a.x + edge, a.y + edge, a.w - edge * 2.0, a.h - edge * 2.0), svg, view, alt }));
            }
        } else if self.editing() {
            self.rect(Area::new(a.x + 1.0, a.y + 1.0, (a.w - 2.0).max(0.0), (a.h - 2.0).max(0.0)), round, Ink { fill: Some(self.tone.card), solid: 0.45, line: Some((mix(self.tone.pale, self.tone.paper, 0.7), 2.0)), dashed: true });
        }
        self.place(part, kind, a);
    }

    fn credit(&mut self, text: &str, a: Area) {
        let (size, tall) = (11.0, 20.0);
        let line = runs(text);
        let mut p = Put { part: String::new(), kind: "", runs: &line, x: a.x + 8.0, y: a.y + a.h - tall, w: f32::MAX, size, lh: tall / size, face: Face::Sans, bold: false, color: WHITE, on: Rgb(0, 0, 0), align: "left" };
        // The name may be cut, the license after it has to be read.
        let cut = match text.rsplit_once(" · ").filter(|_| self.wide_of(&p, text) > a.w - 16.0) {
            Some((name, license)) => {
                let end = format!(" · {license}");
                let mut short = self.one_line(&p, name, (a.w - 16.0 - self.wide_of(&p, &end)).max(0.0));
                short.iter_mut().for_each(|r| r.t.push_str(&end));
                short
            }
            None => self.one_line(&p, text, a.w - 16.0),
        };
        p.runs = &cut;
        p.w = a.w - 16.0;
        self.rect(Area::new(a.x, a.y + a.h - tall, a.w, tall), 0.0, Ink { fill: Some(Rgb(0, 0, 0)), solid: 0.55, ..Ink::default() });
        self.put(&p);
    }

    /// How wide a text is on one line, in the look of `p`.
    fn wide_of(&self, p: &Put, text: &str) -> f32 {
        let r = runs(text);
        self.lines(&Put { part: String::new(), kind: "", runs: &r, x: 0.0, y: 0.0, w: f32::MAX, size: p.size, lh: p.lh, face: p.face, bold: p.bold, color: p.color, on: p.on, align: "left" }).first().map_or(0.0, |l| l.w)
    }

    /// The text cut with `…` to fit on one line.
    pub fn one_line(&self, p: &Put, text: &str, room: f32) -> Vec<Run> {
        // More than this never fits on the widest slide.
        let letters: Vec<char> = text.chars().take(600).map(|c| if c == '\n' { ' ' } else { c }).collect();
        let wide = |t: &str| self.wide_of(p, t);
        let whole: String = letters.iter().collect();
        if wide(&whole) <= room {
            return runs(&whole);
        }
        let shorter = |n: usize| format!("{}…", letters[..n].iter().collect::<String>().trim_end());
        let (mut fits, mut over) = (0, letters.len());
        while over - fits > 1 {
            let middle = (fits + over) / 2;
            if wide(&shorter(middle)) <= room { fits = middle } else { over = middle }
        }
        runs(&shorter(fits))
    }

    pub fn page(mut self, place: Place) -> Scene {
        let slide = self.slide;
        let hero = matches!(slide.layout.as_str(), "cover" | "section");
        let photo = slide.ground.pic != 0 && self.has(slide.ground.pic);
        let colored = parse(&slide.ground.color).is_some() || slide.ground.color.parse::<u8>().is_ok_and(|n| (1..=5).contains(&n));
        let plain = !photo && !colored;
        if slide.layout == "section" && plain {
            self.tone = self.tone.on(self.tone.accent);
            self.tone.ink = Tone::of(self.theme).on_accent;
        } else {
            self.tone = self.tone.grounded(&slide.ground);
        }

        // The room for the words, beside the picture.
        let edge = if self.w < 1000.0 { 56.0 } else { 72.0 };
        let (mut left, mut right, mut top) = (edge, self.w - edge, TOP);
        let at = slide.accent.at.as_str();
        let shown = matches!(at, "left" | "right" | "top") && (self.has(slide.accent.pic.pic) || self.editing());
        let side_w = (self.w * 0.37).round();
        if shown {
            match at {
                "left" => left = side_w + 54.0,
                "right" => right = self.w - side_w - 54.0,
                _ => top = (self.h * 0.38).round() + 40.0,
            }
        }
        let band = slide.layout == "cover" && plain && !shown;
        let band_w = if self.w < 1000.0 { 180.0 } else { 360.0 };
        if band {
            right = self.w - band_w - 54.0;
        }

        let kept = self.shapes.len();
        let (scale, over, bottom) = if hero { self.hero(left, right, top) } else { self.flow(left, right, top) };
        if self.grows() {
            self.h = (bottom + TOP).ceil().max(720.0);
        }
        let front = self.shapes.split_off(kept);

        let whole = Area::new(0.0, 0.0, self.w, self.h);
        self.rect(whole, 0.0, Ink::fill(self.tone.paper));
        if photo {
            let pic = crate::model::Pic { pic: slide.ground.pic, ..Default::default() };
            let info = &self.pics[&slide.ground.pic];
            let paper = Ink { fill: Some(self.tone.paper), solid: f32::from(slide.ground.dim.min(100)) / 100.0, ..Ink::default() };
            if info.svg.is_empty() {
                let (area, stands) = photo_place(info, whole, &pic);
                self.add(Shape::Photo(Photo { part: "ground".into(), id: pic.pic, area, round: 0.0, whole: stands, alt: String::new() }));
            } else {
                let (svg, view) = drawing(info, &self.tone);
                self.add(Shape::Drawing(Drawing { part: "ground".into(), area: whole, svg, view, alt: String::new() }));
            }
            self.rect(whole, 0.0, paper);
        }
        if band {
            self.band(band_w);
        }
        if slide.layout == "section" && plain && !shown {
            self.discs();
        }
        if shown {
            let a = match at {
                "left" => Area::new(0.0, 0.0, side_w, self.h),
                "right" => Area::new(self.w - side_w, 0.0, side_w, self.h),
                _ => Area::new(0.0, 0.0, self.w, (720.0_f32 * 0.38).round()),
            };
            self.picture("accent", "accent", &slide.accent.pic, a, 0.0);
        }
        self.shapes.extend(front);
        if photo && !self.editing() {
            let credit = self.pics[&slide.ground.pic].credit.clone();
            if !credit.is_empty() {
                self.credit(&credit, whole);
            }
        }
        if !slide.no_header {
            self.edges(place, left, right, if shown && at == "top" { top - 40.0 } else { 0.0 });
        }
        let key = format!("s{}-{}", slide.id, match self.mode {
            Mode::Edit => "e",
            Mode::Show => "v",
            Mode::File => "f",
        });
        Scene { w: self.w, h: self.h, scale, over, shapes: self.shapes, spots: self.spots, missing: self.missing, key }
    }

    /// The six places at the top and the bottom.
    fn edges(&mut self, place: Place, left: f32, right: f32, from: f32) {
        let header = &self.look.header;
        if (place.first && header.skip_first) || (place.last && header.skip_last) {
            return;
        }
        let room = (right - left - 32.0) / 3.0;
        let corners: [(&Corner, &'static str, bool); 6] =
            [(&header.tl, "left", true), (&header.tc, "center", true), (&header.tr, "right", true), (&header.bl, "left", false), (&header.bc, "center", false), (&header.br, "right", false)];
        for (corner, align, above) in corners {
            let middle = if above { from + 32.0 } else { self.h - 32.0 };
            let x = match align {
                "left" => left,
                "center" => left + room + 16.0,
                _ => right - room,
            };
            let text = match corner.kind.as_str() {
                "text" => corner.text.clone(),
                "number" if place.no > 0 => (place.no + usize::from(header.from)).saturating_sub(1).to_string(),
                "picture" if self.has(corner.pic) => {
                    let info = &self.pics[&corner.pic];
                    let tall = 16.0 + 8.0 * f32::from(corner.size.clamp(1, 4));
                    let wide = (tall * info.w.max(1) as f32 / info.h.max(1) as f32).min(room);
                    let x = match align {
                        "left" => x,
                        "center" => x + (room - wide) / 2.0,
                        _ => right - wide,
                    };
                    let a = Area::new(x, middle - tall / 2.0, wide, tall);
                    let pic = crate::model::Pic { pic: corner.pic, fit: "contain".into(), ..Default::default() };
                    let shape = if info.svg.is_empty() {
                        let (area, whole) = photo_place(info, a, &pic);
                        Shape::Photo(Photo { part: "header".into(), id: corner.pic, area, round: 0.0, whole, alt: info.alt.clone() })
                    } else {
                        let (svg, view) = drawing(info, &self.tone);
                        Shape::Drawing(Drawing { part: "header".into(), area: a, svg, view, alt: info.alt.clone() })
                    };
                    self.add(shape);
                    continue;
                }
                _ => continue,
            };
            let size = 14.0;
            let mut p = Put { part: String::new(), kind: "", runs: &[], x, y: middle - size * 0.75, w: room, size, lh: 1.5, face: Face::Sans, bold: false, color: self.tone.pale, on: self.tone.paper, align };
            let line = self.one_line(&p, &text, room);
            p.runs = &line;
            // Never a line of its own in the editor: an empty corner is not pressed on the slide.
            if !line.is_empty() {
                self.put(&p);
            }
        }
    }

    pub fn title(&self, x: f32, y: f32, w: f32, size: f32, align: &'static str) -> Put<'a> {
        let slide = self.slide;
        // The marks above and under the letters need more room between the lines.
        let lh = if matches!(self.look.lang.as_str(), "th" | "vi") { 1.3 } else { 1.1 };
        Put { part: "title".into(), kind: "runs", runs: &slide.title, x, y, w, size, lh, face: self.face(), bold: true, color: self.tone.ink, on: self.tone.paper, align: side(&slide.title_align, align) }
    }

    /// The room between two blocks: words that follow words stand closer.
    fn gap(&self, above: &Block, below: &Block) -> f32 {
        let words = |b: &Block| matches!(b.kind, Kind::Text { .. } | Kind::List { .. });
        if words(above) && words(below) { self.base * self.k * 0.5 } else { GAP * self.k.min(1.0) }
    }

    /// How high the blocks are, each with the room above it.
    fn heights(&mut self, w: f32, align: &'static str) -> Vec<(f32, f32)> {
        let slide = self.slide;
        let mut out: Vec<(f32, f32)> = vec![];
        let mut above: Option<&Block> = None;
        for b in &slide.blocks {
            let h = self.measure(|pen| pen.block(b, 0.0, 0.0, w, 0.0, align));
            let gap = above.filter(|_| h > 0.0).map_or(0.0, |a| self.gap(a, b));
            if h > 0.0 {
                above = Some(b);
            }
            out.push((gap, h));
        }
        out
    }

    /// A cover or a section: one big title in the middle of the height.
    fn hero(&mut self, left: f32, right: f32, top: f32) -> (f32, bool, f32) {
        let cover = self.slide.layout == "cover";
        // What stands under a big title follows its side.
        let align = side(&self.slide.title_align, if cover { "left" } else { "center" });
        let (w, room) = (right - left, self.h - TOP - top);
        let mut size: f32 = if cover { COVER } else { SECTION };
        loop {
            let p = self.title(left, 0.0, w, size, align);
            let lines = self.lines(&p);
            let wide = lines.iter().map(|l| l.w).fold(0.0, f32::max);
            if size <= TITLE || (lines.len() <= 3 && !lines.iter().any(|l| l.cut) && wide <= w) {
                break;
            }
            size = (size - 3.0).max(TITLE);
        }
        self.base = self.base.max(24.0);
        let mut found = None;
        for step in 0..=8 {
            let s = 1.0 - 0.05 * step as f32;
            self.k = s * 1.15;
            let title = self.title(left, 0.0, w, size * s, align);
            let title_h = self.measure(|pen| pen.put(&title));
            let blocks = self.heights(w, align);
            let below: f32 = blocks.iter().map(|(g, h)| g + h).sum();
            let gap = if title_h > 0.0 && below > 0.0 { (size * s * 0.32).max(20.0 * s) } else { 0.0 };
            let whole = title_h + gap + below;
            found = Some((s, title_h, gap, blocks, whole));
            if whole <= room || self.grows() {
                break;
            }
        }
        let Some((s, title_h, gap, blocks, whole)) = found else { return (1.0, false, top) };
        let left_over = (room - whole).max(0.0);
        let mut y = top + match self.slide.valign.as_str() {
            "top" => 0.0,
            "bottom" => left_over,
            _ => left_over / 2.0,
        };
        let title = Put { y, ..self.title(left, y, w, size * s, align) };
        self.put(&self.balanced(title));
        y += title_h + gap;
        let paled = std::mem::replace(&mut self.tone.ink, self.tone.pale);
        self.blocks(&blocks, &vec![0.0; blocks.len()], left, y, w, align);
        self.tone.ink = paled;
        (s, whole > room + 0.5 && !self.grows(), y + blocks.iter().map(|(g, h)| g + h).sum::<f32>())
    }

    fn blocks(&mut self, heights: &[(f32, f32)], more: &[f32], x: f32, mut y: f32, w: f32, align: &'static str) -> f32 {
        let slide = self.slide;
        for ((b, (gap, h)), more) in slide.blocks.iter().zip(heights).zip(more) {
            y += gap;
            y += self.block(b, x, y, w, if *more > 0.0 { h + more } else { 0.0 }, align);
        }
        y
    }

    /// Everything else: the title at the top and the blocks under it.
    fn flow(&mut self, left: f32, right: f32, top: f32) -> (f32, bool, f32) {
        let slide = self.slide;
        let (w, room) = (right - left, self.h - TOP - top);
        let quote = slide.layout == "quote";
        let measure = |pen: &mut Self, s: f32, more: f32| {
            pen.k = s * more;
            pen.cuts = 0;
            let title = pen.title(left, 0.0, w, TITLE * s, "left");
            let title_h = pen.measure(|pen| pen.put(&title));
            let blocks = pen.heights(w, "left");
            let below: f32 = blocks.iter().map(|(g, h)| g + h).sum();
            let gap = if title_h > 0.0 && below > 0.0 { UNDER_TITLE * s } else { 0.0 };
            (title_h, gap, blocks, below)
        };
        let mut s = 1.0;
        let mut found = measure(self, s, 1.0);
        for step in 1..=8 {
            if found.0 + found.1 + found.3 <= room || self.grows() {
                break;
            }
            s = 1.0 - 0.05 * step as f32;
            found = measure(self, s, 1.0);
        }
        let stretches = slide.blocks.iter().any(|b| b.stretch() > 0.0);
        let mut k = s;
        // A slide with few words says them bigger.
        if s >= 1.0 && self.base > 20.0 {
            let cuts = self.cuts;
            for more in [1.5, 1.4, 1.3, 1.25, 1.2, 1.15, 1.1, 1.05] {
                let bigger = measure(self, 1.0, more);
                if bigger.0 + bigger.1 + bigger.3 <= room * if stretches { 0.97 } else { 0.8 } && self.cuts <= cuts {
                    (found, k) = (bigger, more);
                    break;
                }
            }
        }
        self.k = k;
        let (title_h, gap, blocks, below) = found;
        let whole = title_h + gap + below;
        let mut spare = (room - whole).max(0.0);

        // What can use the height that is left takes it, each up to its own limit.
        let mut more = vec![0.0; blocks.len()];
        if slide.valign.is_empty() || slide.blocks.iter().any(Block::fills) {
            let mut open: Vec<usize> = (0..blocks.len()).filter(|i| slide.blocks[*i].stretch() > 0.0 && blocks[*i].1 > 0.0).collect();
            while spare > 1.0 && !open.is_empty() {
                let each = spare / open.len() as f32;
                open.retain(|i| {
                    let limit = blocks[*i].1 * (slide.blocks[*i].stretch() - 1.0) - more[*i];
                    let taken = each.min(limit);
                    more[*i] += taken;
                    spare -= taken;
                    taken < limit
                });
            }
        }

        let few = whole < room * 0.85;
        let (before, between) = match slide.valign.as_str() {
            "top" => (0.0, 0.0),
            "middle" => (spare / 2.0, 0.0),
            "bottom" => (spare, 0.0),
            _ if stretches && title_h > 0.0 => (0.0, spare * 0.45),
            _ if stretches || quote || few => (spare * 0.46, 0.0),
            _ => (0.0, 0.0),
        };
        let title = self.title(left, top + before, w, TITLE * s, "left");
        self.put(&title);
        let y = top + before + title_h + gap + between;
        let end = self.blocks(&blocks, &more, left, y, w, "left");
        (s, whole > room + 0.5 && !self.grows(), end)
    }

    /// The colored tiles at the side of a cover without a picture. Each theme has its own order.
    fn band(&mut self, wide: f32) {
        let turn = themes::THEMES.iter().position(|t| t.id == self.theme.id).unwrap_or(0);
        let cell = 180.0;
        let x0 = self.w - wide;
        let rows = (self.h / cell).ceil() as usize;
        let cols = (wide / cell) as usize;
        self.rect(Area::new(x0, 0.0, wide, self.h), 0.0, Ink::fill(self.tone.card));
        for row in 0..rows {
            for col in 0..cols {
                let n = row * 2 + col * 5 + turn * 3 + row / 2;
                let (x, y) = (x0 + col as f32 * cell, row as f32 * cell);
                let tall = cell.min(self.h - y);
                if tall < cell {
                    continue;
                }
                let color = [self.tone.accent, self.tone.second, self.tone.accent, self.tone.third, self.tone.accent][(row + col * 2 + turn) % 5];
                let ink = Ink::fill(color);
                match n % 7 {
                    0 => self.rect(Area::new(x, y, cell, cell), 0.0, ink),
                    1 => self.add(Shape::Path(slice(x, y + cell, cell, 0.0, 0.0, 0.25), ink)),
                    2 => self.add(Shape::Path(slice(x + cell, y, cell, 0.0, 0.5, 0.75), ink)),
                    3 => self.add(Shape::Circle(x + cell / 2.0, y + cell / 2.0, cell * 0.34, ink)),
                    4 => self.add(Shape::Path(slice(x + cell / 2.0, y, cell / 2.0, 0.0, 0.25, 0.75), ink)),
                    5 => self.add(Shape::Path(slice(x, y, cell, cell * 0.5, 0.25, 0.5), ink)),
                    _ => {}
                }
            }
        }
    }

    /// The two big quarters in the corners of a section.
    fn discs(&mut self) {
        let ink = Ink::fill(mix(self.tone.ink, self.tone.paper, 0.1));
        self.add(Shape::Path(slice(self.w, self.h, 330.0, 0.0, 0.75, 1.0), ink));
        self.add(Shape::Path(slice(0.0, 0.0, 210.0, 0.0, 0.25, 0.5), ink));
    }

    /// A card with the color of the desk and a strip of another at its top.
    pub fn card(&mut self, a: Area, fill: Rgb, strip: Option<Rgb>) {
        let r = self.round();
        self.rect(a, r, Ink::fill(fill));
        if let Some(c) = strip {
            let thick = 6.0;
            // Where a round corner is taller than the strip, the strip starts further in.
            let inset = if r > thick { r - (r * r - (r - thick).powi(2)).sqrt() } else { 0.0 };
            if inset > 0.5 {
                let start = (r - thick) / r;
                let turn = start.acos() / std::f32::consts::TAU;
                let mut path = slice(a.x + r, a.y + r, r, 0.0, 1.0 - turn, 1.0);
                path.truncate(path.len() - 2);
                let right = slice(a.x + a.w - r, a.y + r, r, 0.0, 0.0, turn);
                path.push(super::shape::Seg::Line(a.x + a.w - r, a.y));
                path.extend(right[1..right.len() - 2].iter().copied());
                path.push(super::shape::Seg::Close);
                self.add(Shape::Path(path, Ink::fill(c)));
            } else {
                self.add(Shape::Path(rounded(Area::new(a.x, a.y, a.w, thick), [r.min(thick), r.min(thick), 0.0, 0.0]), Ink::fill(c)));
            }
        }
    }

    pub fn mark_of(style: &str, lv: u8, done: bool, number: usize) -> Mark {
        match style {
            "num" => Mark::Number(number),
            "todo" => Mark::Todo(done),
            _ => Mark::Dot(lv),
        }
    }
}

/// The smallest size that covers the place, cut around the point that stays in sight, or the biggest that fits in it.
pub fn photo_place(info: &PicInfo, a: Area, pic: &crate::model::Pic) -> (Area, Area) {
    let (pw, ph) = (info.w.max(1) as f32, info.h.max(1) as f32);
    if pic.fit == "contain" {
        let k = (a.w / pw).min(a.h / ph);
        let whole = Area::new(a.x + (a.w - pw * k) / 2.0, a.y + (a.h - ph * k) / 2.0, pw * k, ph * k);
        return (whole, whole);
    }
    let k = (a.w / pw).max(a.h / ph);
    let share = |v: u8| f32::from(v.min(100)) / 100.0;
    (a, Area::new(a.x - (pw * k - a.w) * share(pic.cx), a.y - (ph * k - a.h) * share(pic.cy), pw * k, ph * k))
}

/// The shapes of a drawing in the colors of the slide, and the box they are drawn in.
fn drawing(info: &PicInfo, tone: &Tone) -> (String, Area) {
    let mut view = Area::new(0.0, 0.0, info.w.max(1) as f32, info.h.max(1) as f32);
    let mut body = info.svg.trim();
    if let Some(end) = body.starts_with("<svg").then(|| body.find('>')).flatten() {
        let open = &body[..end];
        if let Some(v) = open.split("viewBox=").nth(1).and_then(|v| v.get(1..)).and_then(|v| v.split(['"', '\'']).next()) {
            let n: Vec<f32> = v.split([' ', ',']).filter_map(|n| n.parse().ok()).collect();
            if let [x, y, w, h] = n[..] {
                view = Area::new(x, y, w.max(1.0), h.max(1.0));
            }
        }
        body = body[end + 1..].trim_end().strip_suffix("</svg>").unwrap_or("");
    }
    let mut out = String::with_capacity(body.len() + 64);
    let mut rest = body;
    // Only whole attribute values are names: `fill="accent"`.
    while let Some(at) = rest.find("=\"") {
        let (head, tail) = rest.split_at(at + 2);
        out.push_str(head);
        let end = tail.find('"').unwrap_or(tail.len());
        match tone.named(&tail[..end]) {
            Some(c) => out.push_str(&c.to_string()),
            None => out.push_str(&tail[..end]),
        }
        rest = &tail[end..];
        if let Some(after) = rest.strip_prefix('"') {
            out.push('"');
            rest = after;
        }
    }
    out.push_str(rest);
    (out, view)
}
