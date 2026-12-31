//! The blocks that are not groups or charts: words, lists, pictures, tables, quotes and folds.
use super::Mode;
use super::numbers::amount;
use super::page::{Pen, Put, side};
use super::shape::{Area, Ink, Para, Seg, Shape, Table, polygon};
use super::tone::mix;
use crate::fonts::Face;
use crate::model::{Block, Kind, ListItem, Run, runs};

impl Block {
    /// How many times its own height a block may take when there is room. 0: it does not grow.
    pub fn stretch(&self) -> f32 {
        match &self.kind {
            Kind::Picture { .. } | Kind::Chart { .. } => 9.0,
            Kind::Table { .. } => 1.5,
            Kind::Group { form, .. } => match form.as_str() {
                "pics2" | "pics3" | "pics4" | "gallery" => 9.0,
                "cols2" | "cols3" | "cols4" | "boxes" => 1.3,
                "steps" => 1.5,
                "timeline" | "points" | "bars" => 2.2,
                "funnel" | "pyramid" | "rings" => 2.0,
                _ => 1.01,
            },
            _ => 0.0,
        }
    }
    /// It takes the height that is left wherever the words stand.
    pub fn fills(&self) -> bool {
        matches!(&self.kind, Kind::Picture { .. } | Kind::Chart { .. }) || matches!(&self.kind, Kind::Group { form, .. } if form.starts_with("pics") || form == "gallery")
    }
}

impl<'a> Pen<'a> {
    /// Draws a block at a place and gives its height. `want` is the height it may take, 0 for its own.
    pub fn block(&mut self, b: &'a Block, x: f32, y: f32, w: f32, want: f32, layout: &'static str) -> f32 {
        let align = side(&b.align, layout);
        let part = format!("b{}", b.id);
        match &b.kind {
            Kind::Text { kind, runs } => {
                let k = self.k;
                let big = kind.starts_with('h');
                let size = match kind.as_str() {
                    "small" => 18.0_f32.min(self.base),
                    "large" => 26.0,
                    "h4" => 29.0,
                    "h3" => 34.0,
                    "h2" => 40.0,
                    "h1" => 46.0,
                    _ => self.base,
                };
                // Headings are big already; they grow less than the words under them.
                let k = if big { k.min(1.0 + (k - 1.0) * 0.4) } else { k };
                let color = if kind == "small" { self.tone.pale } else { self.tone.ink };
                self.put(&Put { part, kind: "runs", runs, x, y, w, size: size * k, lh: if big { 1.2 } else { 1.5 }, face: if big { self.face() } else { Face::Sans }, bold: big, color, on: self.tone.paper, align })
            }
            Kind::List { style, items } => self.list(&part, style, items, x, y, w, align),
            Kind::Picture { pic, width } => {
                let there = self.has(pic.pic);
                if !there && !self.editing() {
                    return 0.0;
                }
                let wide = w * f32::from((*width).clamp(25, 100)) / 100.0;
                let info = self.pics.get(&pic.pic);
                let ratio = info.map_or(16.0 / 9.0, |i| (i.w.max(1) as f32 / i.h.max(1) as f32).clamp(0.2, 8.0));
                let whole = wide / ratio;
                let least = whole.min(if self.grows() { f32::MAX } else { 170.0 * self.k });
                let h = if want > 0.0 { want.clamp(least, whole.max(least)) } else { least };
                let wide = if pic.fit == "contain" { wide.min(h * ratio) } else { wide };
                let x = x + match side(&b.align, "center") {
                    "center" => (w - wide) / 2.0,
                    "right" => w - wide,
                    _ => 0.0,
                };
                let round = self.round();
                self.picture(&part, "picture", pic, Area::new(x, y, wide, h), round);
                h
            }
            Kind::Table { head, rows } => self.table(&part, *head, rows, x, y, w, want, &b.align),
            Kind::Chart { kind, rows } => self.chart(&part, kind, rows, x, y, w, want),
            Kind::Group { form, items } => self.group(&part, form, items, x, y, w, want, side(&b.align, "left")),
            Kind::Quote { runs, by } => self.quote(&part, runs, by, x, y, w, align),
            Kind::Fold { title, runs, open } => self.fold(&part, title, runs, *open || self.mode == Mode::File, x, y, w),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn list(&mut self, part: &str, style: &str, items: &[ListItem], x: f32, y: f32, w: f32, align: &'static str) -> f32 {
        let size = self.base * self.k;
        let step = (size * 1.35).round();
        let gap = size * 0.5;
        // In the middle a list keeps its left edge and stands in the middle as a whole.
        let mut p = Put { part: part.into(), kind: "list", runs: &[], x: x + step, y, w: w - step, size, lh: 1.5, face: Face::Sans, bold: false, color: self.tone.ink, on: self.tone.paper, align: "left" };
        let empty = items.iter().all(|i| i.runs.iter().all(|r| r.t.is_empty()));
        if empty && !self.editing() {
            return 0.0;
        }
        if align != "left" {
            let widest = items.iter().map(|i| {
                let q = Put { runs: &i.runs, w: w - step * f32::from(i.lv.min(3) + 1), ..p_like(&p) };
                self.lines(&q).iter().map(|l| l.w).fold(0.0, f32::max) + step * f32::from(i.lv.min(3))
            }).fold(size * 4.0, f32::max).min(w - step);
            p.x = x + step + (w - step - widest) * if align == "center" { 0.5 } else { 1.0 };
            p.w = widest + 1.0;
        }
        let (mut at, mut paras, mut counts, mut boxes) = (y, vec![], [0_usize; 4], vec![]);
        for (n, item) in items.iter().enumerate() {
            let lv = item.lv.min(3);
            let deep = usize::from(lv);
            // What is not shown is not counted: a file for PowerPoint counts by itself.
            if !self.editing() && item.runs.iter().all(|r| r.t.is_empty()) {
                continue;
            }
            counts[deep] += 1;
            counts[deep + 1..].fill(0);
            let indent = step * f32::from(lv);
            let above = if paras.is_empty() { 0.0 } else { gap * if lv > 0 { 0.6 } else { 1.0 } };
            let done = style == "todo" && item.done;
            let q = Put { runs: &item.runs, x: p.x + indent, w: (p.w - indent).max(size), color: if done { self.tone.pale } else { p.color }, ..p_like(&p) };
            let mut lines = self.lines(&q);
            if lines.is_empty() {
                lines.push(Default::default());
            }
            let h = self.stand(&mut lines, &q, at + above);
            boxes.push((n, Area::new(q.x - step, at + above, step * 0.85, size * 1.5)));
            paras.push(Para { lines, gap: above, indent, mark: Some(Self::mark_of(style, lv, item.done, counts[deep])) });
            at += above + h;
        }
        if paras.is_empty() {
            at += size * 1.5;
        }
        let h = at - y;
        let words = self.words(&p, h, paras);
        self.add(Shape::Words(words));
        let mut spot = self.spot_of(&p, h);
        spot.level = step;
        self.spot(spot);
        if style == "todo" {
            for (n, a) in boxes {
                self.place(&format!("{part}.l{n}.done"), "todo", a);
            }
        }
        h
    }

    #[allow(clippy::too_many_arguments)]
    fn quote(&mut self, part: &str, runs: &[Run], by: &[Run], x: f32, y: f32, w: f32, align: &'static str) -> f32 {
        if !self.editing() && runs.iter().chain(by).all(|r| r.t.is_empty()) {
            return 0.0;
        }
        let alone = self.slide.layout == "quote";
        let (k, long) = (self.k.min(1.15), crate::model::plain(runs).chars().count());
        let size = k * if !alone { 28.0 } else if long <= 60 { 50.0 } else if long <= 140 { 42.0 } else { 34.0 };
        let w = if alone { w.min(1000.0) } else { w };
        let tall = size * 0.9;
        let accent = self.tone.accent;
        let left = match align {
            "center" => x + (w - tall * 1.25) / 2.0,
            "right" => x + w - tall * 1.25,
            _ => x,
        };
        for i in 0..2 {
            let mark = [Seg::Move(0.52, 0.0), Seg::Curve(0.2, 0.12, 0.0, 0.42, 0.0, 0.74), Seg::Curve(0.0, 0.89, 0.11, 1.0, 0.26, 1.0), Seg::Curve(0.4, 1.0, 0.51, 0.89, 0.51, 0.75), Seg::Curve(0.51, 0.62, 0.42, 0.52, 0.29, 0.51),
                Seg::Curve(0.3, 0.36, 0.41, 0.2, 0.6, 0.11), Seg::Close];
            self.add(Shape::Path(super::shape::moved(&mark, left + i as f32 * tall * 0.68, y, tall), Ink::fill(accent)));
        }
        let mut at = y + tall + size * 0.35;
        let said = Put { part: part.into(), kind: "runs", runs, x, y: at, w, size, lh: 1.35, face: self.face(), bold: true, color: self.tone.ink, on: self.tone.paper, align };
        at += self.put(&self.balanced(said));
        let said = Put { part: format!("{part}.by"), kind: "runs", runs: by, x, y: at + size * 0.45, w, size: (size * 0.5).max(self.base * k), lh: 1.5, face: Face::Sans, bold: false, color: self.tone.pale, on: self.tone.paper, align };
        let h = self.put(&said);
        at + if h > 0.0 { size * 0.45 + h } else { 0.0 } - y
    }

    #[allow(clippy::too_many_arguments)]
    fn fold(&mut self, part: &str, title: &[Run], runs: &[Run], open: bool, x: f32, y: f32, w: f32) -> f32 {
        let size = 26.0 * self.k;
        let pad = 20.0 * self.k.min(1.2);
        let card = self.tone.card;
        let mark = size * 0.55;
        let inside = Area::new(x + pad + mark + 16.0, y + pad, w - pad * 2.0 - mark - 16.0, 0.0);
        let head = Put { part: format!("{part}.title"), kind: "runs", runs: title, x: inside.x, y: inside.y, w: inside.w, size, lh: 1.3, face: self.face(), bold: true, color: self.tone.ink, on: card, align: "left" };
        let head_h = self.measure(|pen| pen.put(&head)).max(size * 1.3);
        let body = Put { part: part.into(), kind: "runs", runs, x: inside.x, y: y + pad + head_h + 10.0 * self.k, w: inside.w, size: self.base * self.k, lh: 1.5, face: Face::Sans, bold: false, color: self.tone.ink, on: card, align: "left" };
        let body_h = if open { self.measure(|pen| pen.put(&body)) } else { 0.0 };
        let h = pad * 2.0 + head_h + if body_h > 0.0 { body_h + 10.0 * self.k } else { 0.0 };
        self.card(Area::new(x, y, w, h), card, None);
        let (cx, cy) = (x + pad + mark / 2.0, y + pad + size * 0.65);
        let (a, b) = (mark * 0.5, mark * 0.3);
        let points = if open { [(cx - a, cy - b), (cx + a, cy - b), (cx, cy + b * 1.2)] } else { [(cx - b, cy - a), (cx - b, cy + a), (cx + b * 1.2, cy)] };
        let ink = Ink::fill(self.seen(self.tone.accent, card, 3.0));
        self.add(Shape::Path(polygon(&points), ink));
        self.put(&head);
        if open {
            self.put(&body);
        }
        self.place(&format!("{part}.toggle"), "fold", Area::new(x + pad * 0.5, y + pad * 0.6, mark + pad, size * 1.3 + pad * 0.8));
        h
    }

    #[allow(clippy::too_many_arguments)]
    fn table(&mut self, part: &str, head: bool, rows: &[Vec<String>], x: f32, y: f32, w: f32, want: f32, chosen: &str) -> f32 {
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        if columns == 0 {
            return 0.0;
        }
        let size = (self.base * self.k).min(self.base * 1.25);
        let (pad, tall, lh) = ((14.0 * self.k.min(1.0)).min(w / columns as f32 / 5.0), 11.0 * self.k, 1.35);
        let blank = String::new();
        let cell = |r: usize, c: usize| rows[r].get(c).unwrap_or(&blank);
        let bold = |r: usize| head && r == 0;
        let put = |pen: &Self, r: usize, c: usize, runs: &'static [Run]| Put {
            part: format!("{part}.c{r}.{c}"), kind: "cell", runs, x: 0.0, y: 0.0, w: 0.0, size, lh, face: Face::Sans, bold: bold(r), color: if bold(r) { pen.tone.on_accent } else { pen.tone.ink }, on: pen.tone.paper, align: "left",
        };
        // Every column gets the width of its longest word, and the rest by how much is written in it.
        let mut least = vec![size * 1.6 + pad * 2.0; columns];
        let mut full = least.clone();
        for r in 0..rows.len() {
            for c in 0..columns {
                let text = runs(cell(r, c));
                let q = Put { runs: &text, ..put(self, r, c, &[]) };
                let one = |pen: &Self, w: f32| pen.lines(&Put { w, ..p_like(&q) }).iter().map(|l| l.w).fold(0.0, f32::max) + pad * 2.0 + 1.0;
                full[c] = full[c].max(one(self, f32::MAX));
                let word = cell(r, c).split_whitespace().max_by_key(|t| t.chars().count()).unwrap_or("").to_string();
                let word = runs(&word);
                least[c] = least[c].max((self.lines(&Put { runs: &word, w: f32::MAX, ..p_like(&q) }).first().map_or(0.0, |l| l.w) + pad * 2.0 + 1.0).min(w * 0.4));
            }
        }
        let (sum_least, sum_full): (f32, f32) = (least.iter().sum(), full.iter().sum());
        let cols: Vec<f32> = if sum_full <= w {
            full.iter().map(|f| f + (w - sum_full) / columns as f32).collect()
        } else if sum_least >= w {
            least.iter().map(|l| l * w / sum_least).collect()
        } else {
            let share = (w - sum_least) / (sum_full - sum_least);
            least.iter().zip(&full).map(|(l, f)| l + (f - l) * share).collect()
        };
        let numeric: Vec<bool> = (0..columns).map(|c| {
            let mut body = (usize::from(head)..rows.len()).map(|r| cell(r, c)).filter(|t| !t.trim().is_empty()).peekable();
            body.peek().is_some() && body.all(|t| amount(t, &self.look.lang))
        }).collect();
        let mut heights: Vec<f32> = (0..rows.len()).map(|r| {
            let most = (0..columns).map(|c| {
                let text = runs(cell(r, c));
                self.lines(&Put { runs: &text, w: cols[c] - pad * 2.0, ..put(self, r, c, &[]) }).len().max(1)
            }).max().unwrap_or(1);
            most as f32 * size * lh + tall * 2.0
        }).collect();
        let own: f32 = heights.iter().sum();
        if want > own {
            let more = (want - own) / rows.len() as f32;
            heights.iter_mut().for_each(|h| *h += more);
        }
        let h: f32 = heights.iter().sum();
        if self.dry {
            return h;
        }
        let line = mix(self.tone.ink, self.tone.paper, 0.16);
        let mut cells = vec![];
        let mut top = y;
        for (r, tall) in heights.iter().enumerate() {
            let on = if bold(r) { self.tone.accent } else if (r + usize::from(!head)) % 2 == 0 { mix(self.tone.card, self.tone.paper, 0.5) } else { self.tone.paper };
            let mut left = x;
            let mut row = vec![];
            for (c, wide) in cols.iter().enumerate() {
                let text = runs(cell(r, c));
                let align = side(chosen, if numeric[c] { "right" } else { "left" });
                let mut q = Put { runs: &text, x: left + pad, w: wide - pad * 2.0, on, align, ..put(self, r, c, &[]) };
                let mut lines = self.lines(&q);
                let high = lines.len().max(1) as f32 * size * lh;
                q.y = top + (tall - high) / 2.0;
                self.stand(&mut lines, &q, q.y);
                let paras = if text.is_empty() { vec![] } else { vec![Para { lines, gap: 0.0, indent: 0.0, mark: None }] };
                row.push((on, self.words(&q, high, paras)));
                let mut spot = self.spot_of(&q, high);
                spot.area = Area::new(q.x, q.y, q.w, high);
                self.spot(spot);
                left += wide;
            }
            cells.push(row);
            top += tall;
        }
        self.add(Shape::Table(Table { area: Area::new(x, y, w, h), cols, rows: heights, cells, head, line }));
        h
    }
}

/// The same look for other words.
pub fn p_like<'b>(p: &Put) -> Put<'b> {
    Put { part: p.part.clone(), kind: p.kind, runs: &[], x: p.x, y: p.y, w: p.w, size: p.size, lh: p.lh, face: p.face, bold: p.bold, color: p.color, on: p.on, align: p.align }
}
