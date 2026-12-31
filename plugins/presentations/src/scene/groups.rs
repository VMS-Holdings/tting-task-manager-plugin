//! The eighteen forms of a group.
use super::numbers::{bars, filled, number};
use super::page::{GAP, Pen, Put};
use super::shape::{Area, Ink, Shape, polygon, rounded, slice};
use super::tone::{Rgb, best, mix};
use super::{blocks::p_like, icons};
use crate::fonts::Face;
use crate::model::{GroupItem, Pic, Run, runs};

fn blank(runs: &[Run]) -> bool {
    runs.iter().all(|r| r.t.is_empty())
}

/// How the words of an item look.
struct Style {
    title: f32,
    text: f32,
    color: Rgb,
    /// Of the title.
    head: Rgb,
    on: Rgb,
    align: &'static str,
    /// The value stands above the title, for the forms that do not draw it themselves.
    value: bool,
}

impl<'a> Pen<'a> {
    fn style(&self, on: Rgb, align: &'static str) -> Style {
        Style { title: 27.0, text: self.base, color: self.seen(self.tone.pale, on, 4.5), head: self.tone.ink, on, align, value: true }
    }

    /// The title and the text of an item under each other. Gives their height.
    fn item(&mut self, part: &str, item: &GroupItem, x: f32, y: f32, w: f32, s: &Style) -> f32 {
        let (k, mut at) = (self.k, y);
        if s.value && !item.value.is_empty() {
            let value = runs(&item.value);
            let color = self.seen(self.tone.accent, s.on, 3.0);
            at += self.put(&Put { part: format!("{part}.value"), kind: "value", runs: &value, x, y: at, w, size: 34.0 * k, lh: 1.2, face: self.face(), bold: true, color, on: s.on, align: s.align });
        }
        let title = Put { part: format!("{part}.title"), kind: "runs", runs: &item.title, x, y: at, w, size: s.title * k, lh: 1.25, face: self.face(), bold: true, color: s.head, on: s.on, align: s.align };
        let h = self.put(&title);
        at += h;
        if h > 0.0 && (self.editing() || !blank(&item.text)) {
            at += 8.0 * k;
        }
        // Without a title the text is all there is, so it is said in full color.
        let color = if blank(&item.title) { self.tone.ink } else { s.color };
        at += self.put(&Put { part: format!("{part}.text"), kind: "runs", runs: &item.text, x, y: at, w, size: s.text * k, lh: 1.5, face: Face::Sans, bold: false, color, on: s.on, align: s.align });
        at - y
    }

    /// Cells in rows. `draw` gets the index, the place and the height to fill, 0 when only its own height is asked.
    #[allow(clippy::too_many_arguments)]
    fn grid(&mut self, n: usize, per: usize, wide_last: bool, x: f32, y: f32, w: f32, want: f32, gap: f32, draw: &mut dyn FnMut(&mut Self, usize, Area) -> f32) -> f32 {
        let per = per.clamp(1, n.max(1));
        let rows = n.div_ceil(per);
        let cell = |i: usize| {
            let row = i / per;
            let here = if wide_last { (n - row * per).min(per) } else { per };
            let wide = (w - gap * (here - 1) as f32) / here as f32;
            (row, x + (i % per) as f32 * (wide + gap), wide)
        };
        let mut heights = vec![0.0_f32; rows];
        for i in 0..n {
            let (row, x, wide) = cell(i);
            let h = self.measure(|pen| draw(pen, i, Area::new(x, 0.0, wide, 0.0)));
            heights[row] = heights[row].max(h);
        }
        // Rows that are nearly the same are made the same, so that they stand evenly under each other.
        let (low, high) = heights.iter().fold((f32::MAX, 0.0_f32), |(l, h), v| (l.min(*v), h.max(*v)));
        if per == 1 && high <= low * 2.2 {
            heights.fill(high);
        }
        let own = heights.iter().sum::<f32>() + gap * rows.saturating_sub(1) as f32;
        if want > own {
            // Rows of the same kind look calm when they are equally high.
            let each = (want - gap * (rows - 1) as f32) / rows as f32;
            if heights.iter().all(|h| *h <= each) {
                heights.fill(each);
            } else {
                heights.iter_mut().for_each(|h| *h += (want - own) / rows as f32);
            }
        }
        if !self.dry {
            for i in 0..n {
                let (row, x, wide) = cell(i);
                let top = y + heights[..row].iter().sum::<f32>() + gap * row as f32;
                draw(self, i, Area::new(x, top, wide, heights[row]));
            }
        }
        heights.iter().sum::<f32>() + gap * rows.saturating_sub(1) as f32
    }

    #[allow(clippy::too_many_arguments)]
    pub fn group(&mut self, part: &str, form: &str, items: &'a [GroupItem], x: f32, y: f32, w: f32, want: f32, align: &'static str) -> f32 {
        let shown: Vec<(String, &GroupItem)> = items.iter().enumerate()
            .filter(|(_, i)| self.editing() || !blank(&i.title) || !blank(&i.text) || !i.value.is_empty() || i.pic != 0)
            .map(|(n, i)| (format!("{part}.i{n}"), i)).collect();
        let n = shown.len();
        if n == 0 {
            return 0.0;
        }
        let gap = GAP * self.k.min(1.0);
        // How many cells of this width stand beside each other.
        let fit = |least: f32| (((w + gap) / (least + gap)).floor() as usize).max(1);
        // Four in rows of three would leave one alone.
        let even = |per: usize| if n == 4 && per == 3 { 2 } else { per };
        let photos = form.starts_with("pics") || form == "gallery";
        let form = if photos && !self.editing() && !shown.iter().any(|(_, i)| self.has(i.pic)) { "cols" } else { form };
        let at = Area::new(x, y, w, want);
        match form {
            "pics2" | "pics3" | "pics4" => {
                let per = form[4..].parse().unwrap_or(3);
                self.pictures(&shown, fit(170.0).min(per), at, gap, align)
            }
            "gallery" => self.gallery(&shown, match n { 0..=3 => n, 4 => 2, 5 | 6 => 3, _ => 4 }.min(fit(170.0)), at, gap),
            "boxes" => self.boxes(&shown, match n { 1..=3 => n, 4 => 2, _ => 3 }.min(fit(230.0)), at, gap, align),
            "icons" => self.icon_cells(&shown, even(match n { 1..=4 => n, _ => 3 }.min(fit(200.0))), at, gap, align),
            "points" => self.points(&shown, at),
            "timeline" => self.timeline(&shown, at),
            "steps" => self.steps(&shown, fit(170.0), at, gap, align),
            "arrows" => self.arrows(&shown, even(match n { 1..=5 => n, _ => 3 }.min(fit(170.0))), at),
            "numbers" => self.numbers(&shown, even(match n { 1..=4 => n, _ => 3 }.min(fit(200.0))), at, gap, align),
            "bars" => self.stat_bars(&shown, at),
            "rings" => self.rings(&shown, at, gap),
            "funnel" | "pyramid" => self.funnel(&shown, form == "funnel", at),
            _ => {
                let per = form.strip_prefix("cols").and_then(|n| n.parse().ok()).unwrap_or(n.min(4));
                self.columns(&shown, fit(170.0).min(per), at, gap, align)
            }
        }
    }

    fn columns(&mut self, items: &[(String, &GroupItem)], per: usize, a: Area, gap: f32, align: &'static str) -> f32 {
        let card = self.tone.card;
        let style = self.style(card, align);
        self.grid(items.len(), per, false, a.x, a.y, a.w, a.h, gap, &mut |pen, i, c| {
            let pad = (28.0 * pen.k.min(1.2)).min(c.w * 0.1);
            pen.card(c, card, Some(pen.seen(pen.tone.accent, pen.tone.paper, 1.5)));
            let h = pen.item(&items[i].0, items[i].1, c.x + pad, c.y + pad + 8.0, c.w - pad * 2.0, &style);
            h + pad * 2.0 + 8.0
        })
    }

    fn boxes(&mut self, items: &[(String, &GroupItem)], per: usize, a: Area, gap: f32, align: &'static str) -> f32 {
        self.grid(items.len(), per, true, a.x, a.y, a.w, a.h, gap, &mut |pen, i, c| {
            let color = pen.turn(i);
            let on = mix(color, pen.tone.paper, 0.13);
            let pad = (28.0 * pen.k.min(1.2)).min(c.w * 0.1);
            let style = Style { head: pen.seen(color, on, 4.5), color: pen.tone.ink, ..pen.style(on, align) };
            pen.card(c, on, None);
            let own = pen.measure(|pen| pen.item(&items[i].0, items[i].1, 0.0, 0.0, c.w - pad * 2.0, &style));
            let down = ((c.h - own) / 2.0).max(pad);
            pen.item(&items[i].0, items[i].1, c.x + pad, c.y + down, c.w - pad * 2.0, &style);
            own + pad * 2.0
        })
    }

    fn icon_cells(&mut self, items: &[(String, &GroupItem)], per: usize, a: Area, gap: f32, align: &'static str) -> f32 {
        let paper = self.tone.paper;
        let above = items.len() <= per;
        let style = self.style(paper, align);
        let gap = gap * 1.4;
        self.grid(items.len(), per, false, a.x, a.y, a.w, a.h, gap, &mut |pen, i, c| {
            let size = (if above { 84.0 } else { 60.0 }) * pen.k.min(1.2);
            let (dx, dy) = if above { (0.0, size + 22.0 * pen.k) } else { (size + 20.0, 0.0) };
            let own = pen.measure(|pen| pen.item(&items[i].0, items[i].1, 0.0, 0.0, c.w - dx, &style)) + dy;
            let top = c.y;
            let left = if above && align == "center" { c.x + (c.w - size) / 2.0 } else { c.x };
            let color = pen.turn(i);
            let on = mix(color, paper, 0.16);
            let round = if pen.round() == 0.0 { 0.0 } else { (pen.round() * 2.0).min(size / 2.0) };
            pen.rect(Area::new(left, top, size, size), round, Ink::fill(on));
            let ink = pen.seen(color, on, 3.0);
            match icons::path(&items[i].1.icon) {
                Some(path) => {
                    let side = size * 0.52;
                    let path = super::shape::moved(path, left + (size - side) / 2.0, top + (size - side) / 2.0, side / 24.0);
                    pen.add(Shape::Path(path, Ink::line(ink, side / 12.0)));
                }
                None => pen.number(i + 1, left + size / 2.0, top + size / 2.0, size * 0.42, ink, on),
            }
            pen.item(&items[i].0, items[i].1, c.x + dx, top + dy, c.w - dx, &style);
            own.max(size)
        })
    }

    /// A number in the middle of a point.
    fn number(&mut self, n: usize, cx: f32, cy: f32, size: f32, color: Rgb, on: Rgb) {
        let text = runs(&n.to_string());
        self.put(&Put { part: String::new(), kind: "", runs: &text, x: cx - 60.0, y: cy - size * 0.6, w: 120.0, size, lh: 1.2, face: Face::Sans, bold: true, color, on, align: "center" });
    }

    /// The height of the longest words in the row of an item, so that the pictures of a row are equally high.
    fn tallest(&mut self, items: &[(String, &GroupItem)], i: usize, per: usize, w: f32, style: &Style) -> f32 {
        let row = i / per * per;
        items[row..(row + per).min(items.len())].iter().map(|(part, item)| self.measure(|pen| pen.item(part, item, 0.0, 0.0, w, style))).fold(0.0, f32::max)
    }

    fn pictures(&mut self, items: &[(String, &GroupItem)], per: usize, a: Area, gap: f32, align: &'static str) -> f32 {
        let paper = self.tone.paper;
        let style = Style { title: 25.0, ..self.style(paper, align) };
        self.grid(items.len(), per, false, a.x, a.y, a.w, a.h, gap, &mut |pen, i, c| {
            let (part, item) = (&items[i].0, items[i].1);
            let words = pen.tallest(items, i, per, c.w, &style);
            let under = if words > 0.0 { words + 14.0 * pen.k } else { 0.0 };
            if !pen.has(item.pic) && !pen.editing() {
                pen.item(part, item, c.x, c.y, c.w, &style);
                return words;
            }
            let least = 130.0 * pen.k.min(1.0);
            let tall = (c.h - under).max(least).min(c.w * 1.15);
            let round = pen.round();
            pen.picture(&format!("{part}.pic"), "picture", &Pic { pic: item.pic, ..Pic::default() }, Area::new(c.x, c.y, c.w, tall), round);
            pen.item(part, item, c.x, c.y + tall + 14.0 * pen.k, c.w, &style);
            tall + under
        })
    }

    fn gallery(&mut self, items: &[(String, &GroupItem)], per: usize, a: Area, gap: f32) -> f32 {
        let paper = self.tone.paper;
        let gap = gap * 0.67;
        let style = Style { title: 19.0, text: 17.0, ..self.style(paper, "left") };
        self.grid(items.len(), per, true, a.x, a.y, a.w, a.h, gap, &mut |pen, i, c| {
            let (part, item) = (&items[i].0, items[i].1);
            let k = pen.k;
            pen.k = k.min(1.0);
            let words = pen.tallest(items, i, per, c.w, &style);
            let under = if words > 0.0 { words + 8.0 } else { 0.0 };
            let tall = (c.h - under).max(90.0 * pen.k);
            let round = pen.round();
            if pen.has(item.pic) || pen.editing() {
                pen.picture(&format!("{part}.pic"), "picture", &Pic { pic: item.pic, ..Pic::default() }, Area::new(c.x, c.y, c.w, tall), round);
            }
            pen.item(part, item, c.x, c.y + tall + 8.0, c.w, &style);
            pen.k = k;
            tall + under
        })
    }

    fn points(&mut self, items: &[(String, &GroupItem)], a: Area) -> f32 {
        let paper = self.tone.paper;
        let style = Style { title: 29.0, ..self.style(paper, "left") };
        let line = mix(self.tone.ink, paper, 0.14);
        self.grid(items.len(), 1, false, a.x, a.y, a.w, a.h, 0.0, &mut |pen, i, c| {
            let (part, item) = (&items[i].0, items[i].1);
            let k = pen.k;
            let dot = 16.0 * k.min(1.3);
            let dx = dot + 24.0 * k.min(1.3);
            // On a wide slide the title stands beside its text.
            let beside = c.w > 760.0 && !blank(&item.title) && !blank(&item.text);
            let pad = 9.0 * k;
            let (own, left) = if beside {
                let left = (c.w - dx) * 0.36;
                (pen.beside_height(part, item, left, c.w - dx - left, &style), left)
            } else {
                (pen.measure(|pen| pen.item(part, item, 0.0, 0.0, c.w - dx, &style)), 0.0)
            };
            let top = c.y + ((c.h - own) / 2.0).max(pad);
            if i > 0 {
                pen.rect(Area::new(c.x, c.y - 0.75, c.w, 1.5), 0.0, Ink::fill(line));
            }
            let first = if blank(&item.title) { style.text * k * 1.5 } else { style.title * k * 1.25 };
            let middle = if beside { top + own / 2.0 } else { top + first / 2.0 };
            pen.rect(Area::new(c.x, middle - dot / 2.0, dot, dot), if pen.round() == 0.0 { 0.0 } else { dot / 2.0 }, Ink::fill(pen.tone.accent));
            if beside {
                pen.beside(part, item, c.x + dx, top, own, left, c.w - dx - left, &style);
            } else {
                pen.item(part, item, c.x + dx, top, c.w - dx, &style);
            }
            own + pad * 2.0
        })
    }

    /// Many rows on a wide slide have their text beside the title, so that both can be big.
    fn side_by_side(&self, items: &[(String, &GroupItem)], w: f32) -> bool {
        items.len() >= 4 && w > 900.0 && items.iter().all(|(_, i)| !blank(&i.title) && !blank(&i.text))
    }

    fn beside_height(&mut self, part: &str, item: &GroupItem, left: f32, right: f32, s: &Style) -> f32 {
        let title = self.measure(|pen| pen.item(part, &GroupItem { text: vec![], ..item.clone() }, 0.0, 0.0, left - 24.0, s));
        let text = self.measure(|pen| pen.item(part, &GroupItem { title: vec![], value: String::new(), ..item.clone() }, 0.0, 0.0, right, s));
        title.max(text)
    }

    /// The title at the left and the text at the right, both in the middle of a height.
    #[allow(clippy::too_many_arguments)]
    fn beside(&mut self, part: &str, item: &GroupItem, x: f32, y: f32, h: f32, left: f32, right: f32, s: &Style) {
        let k = self.k;
        let value = if s.value && !item.value.is_empty() { 34.0 * k * 1.2 } else { 0.0 };
        let head = Put { part: format!("{part}.title"), kind: "runs", runs: &item.title, x, y, w: left - 24.0, size: s.title * k, lh: 1.25, face: self.face(), bold: true, color: s.head, on: s.on, align: "left" };
        let own = self.measure(|pen| pen.put(&head));
        let mut top = y + (h - own - value) / 2.0;
        if value > 0.0 {
            let number = runs(&item.value);
            let color = self.seen(self.tone.accent, s.on, 3.0);
            self.put(&Put { part: format!("{part}.value"), kind: "value", runs: &number, y: top, size: 34.0 * k, lh: 1.2, color, ..p_like(&head) });
            top += value;
        }
        self.put(&Put { y: top, runs: &item.title, ..p_like(&head) });
        let text = Put { part: format!("{part}.text"), kind: "runs", runs: &item.text, x: x + left, y, w: right, size: s.text * k, lh: 1.5, face: Face::Sans, bold: false, color: s.color, on: s.on, align: "left" };
        let own = self.measure(|pen| pen.put(&text));
        self.put(&Put { y: y + (h - own) / 2.0, runs: &item.text, ..p_like(&text) });
    }

    fn timeline(&mut self, items: &[(String, &GroupItem)], a: Area) -> f32 {
        let paper = self.tone.paper;
        let style = Style { title: 29.0, ..self.style(paper, "left") };
        let r = 24.0 * self.k.min(1.2);
        let last = items.len() - 1;
        let beside = self.side_by_side(items, a.w);
        let line = if super::tone::contrast(self.tone.card, paper) >= 1.12 { self.tone.card } else { mix(self.tone.ink, paper, 0.14) };
        self.grid(items.len(), 1, false, a.x, a.y, a.w, a.h, 0.0, &mut |pen, i, c| {
            let (part, item) = (&items[i].0, items[i].1);
            let dx = r * 2.0 + 28.0;
            let left = (c.w - dx) * 0.36;
            let own = if beside { pen.beside_height(part, item, left, c.w - dx - left, &style) } else { pen.measure(|pen| pen.item(part, item, 0.0, 0.0, c.w - dx, &style)) };
            let first = if blank(&item.title) { style.text * pen.k * 1.5 } else { style.title * pen.k * 1.25 };
            let gap = if i < last || beside { 14.0 * pen.k } else { 0.0 };
            let middle = c.y + if beside { ((c.h - gap) / 2.0).max(r).max(own / 2.0) } else { r.max(first / 2.0) };
            if i < last {
                pen.rect(Area::new(c.x + r - 2.0, middle, 4.0, c.h), 0.0, Ink::fill(line));
            }
            pen.add(Shape::Circle(c.x + r, middle, r, Ink::fill(pen.tone.accent)));
            pen.number(i + 1, c.x + r, middle, r * 0.92, pen.tone.on_accent, pen.tone.accent);
            if beside {
                pen.beside(part, item, c.x + dx, middle - own / 2.0, own, left, c.w - dx - left, &style);
                return own.max(r * 2.0) + gap;
            }
            pen.item(part, item, c.x + dx, middle - first / 2.0, c.w - dx, &style);
            (own + (r - first / 2.0).max(0.0)).max(r * 2.0) + gap
        })
    }

    fn steps(&mut self, items: &[(String, &GroupItem)], per: usize, a: Area, gap: f32, align: &'static str) -> f32 {
        let card = self.tone.card;
        let n = items.len();
        let style = self.style(card, align);
        let gap = gap * 0.67;
        // Each step stands higher than the one before it, as long as they are all in one row.
        let rise = if per >= n { (34.0 * self.k).min(150.0 / n as f32) } else { 0.0 };
        self.grid(n, per.min(n), true, a.x, a.y, a.w, a.h, gap, &mut |pen, i, c| {
            let (part, item) = (&items[i].0, items[i].1);
            let off = rise * (n - 1 - i) as f32;
            let pad = (24.0 * pen.k.min(1.2)).min(c.w * 0.1);
            let big = 54.0 * pen.k.min(1.3);
            let (on, share) = (pen.tone.accent, if n > 1 { i as f32 / (n - 1) as f32 } else { 1.0 });
            let fill = mix(on, pen.tone.paper, 0.1 + share * 0.16);
            let color = pen.seen(on, fill, 3.0);
            pen.card(Area::new(c.x, c.y + off, c.w, (c.h - off).max(0.0)), fill, None);
            let number = runs(&(i + 1).to_string());
            pen.put(&Put { part: String::new(), kind: "", runs: &number, x: c.x + pad, y: c.y + off + pad * 0.7, w: c.w - pad * 2.0, size: big, lh: 1.15, face: pen.face(), bold: true, color, on: fill, align });
            let h = pen.item(part, item, c.x + pad, c.y + off + pad * 0.7 + big * 1.15 + 10.0, c.w - pad * 2.0, &Style { on: fill, ..style_like(&style) });
            off + pad * 1.7 + big * 1.15 + 10.0 + h
        })
    }

    fn arrows(&mut self, items: &[(String, &GroupItem)], per: usize, a: Area) -> f32 {
        let paper = self.tone.paper;
        let (on, ink) = (self.tone.accent, self.tone.on_accent);
        let n = items.len();
        self.grid(n, per, false, a.x, a.y, a.w, a.h, 14.0, &mut |pen, i, c| {
            let (part, item) = (&items[i].0, items[i].1);
            let k = pen.k;
            let tip = 26.0 * k.min(1.2);
            let bare = blank(&item.title) && !pen.editing();
            let number = runs(&(i + 1).to_string());
            let title = Put { part: if bare { String::new() } else { format!("{part}.title") }, kind: "runs", runs: if bare { &number } else { &item.title }, x: c.x + tip + 14.0, y: 0.0, w: c.w - tip * 2.0 - 18.0, size: 24.0 * k, lh: 1.2, face: pen.face(), bold: true, color: ink, on, align: "left" };
            // As high as the highest in its row.
            let row = i / per * per;
            let most = (row..(row + per).min(n)).map(|j| pen.measure(|pen| pen.put(&Put { runs: if blank(&items[j].1.title) { &number } else { &items[j].1.title }, ..p_like(&title) }))).fold(0.0, f32::max);
            let tall = (most + 40.0 * k).max(96.0 * k);
            let (x, y, r, b) = (c.x, c.y, c.x + c.w, c.y + tall);
            pen.add(Shape::Path(polygon(&[(x, y), (r - tip, y), (r, y + tall / 2.0), (r - tip, b), (x, b), (x + tip, y + tall / 2.0)]), Ink::fill(on)));
            let own = pen.measure(|pen| pen.put(&title));
            pen.put(&Put { y: y + (tall - own) / 2.0, runs: title.runs, ..p_like(&title) });
            let style = pen.style(paper, "left");
            let rest = GroupItem { title: vec![], ..item.clone() };
            let under = 20.0 * k;
            let h = pen.after_title(part, &rest, x + 6.0, b + under, c.w - tip - 10.0, &style);
            tall + if h > 0.0 { under + h } else { 0.0 }
        })
    }

    /// The value and the text of an item whose title stands somewhere else.
    fn after_title(&mut self, part: &str, item: &GroupItem, x: f32, y: f32, w: f32, s: &Style) -> f32 {
        let (k, mut at) = (self.k, y);
        if s.value && !item.value.is_empty() {
            let value = runs(&item.value);
            let color = self.seen(self.tone.accent, s.on, 3.0);
            at += self.put(&Put { part: format!("{part}.value"), kind: "value", runs: &value, x, y: at, w, size: 34.0 * k, lh: 1.2, face: self.face(), bold: true, color, on: s.on, align: s.align });
        }
        at += self.put(&Put { part: format!("{part}.text"), kind: "runs", runs: &item.text, x, y: at, w, size: s.text * k, lh: 1.5, face: Face::Sans, bold: false, color: self.tone.ink, on: s.on, align: s.align });
        at - y
    }

    /// The size at which a short text stands on one line.
    fn shrunk(&self, text: &str, face: Face, size: f32, room: f32) -> f32 {
        let r = runs(text);
        let p = Put { part: String::new(), kind: "", runs: &r, x: 0.0, y: 0.0, w: f32::MAX, size, lh: 1.0, face, bold: true, color: self.tone.ink, on: self.tone.paper, align: "left" };
        let wide = self.lines(&p).iter().map(|l| l.w).fold(1.0, f32::max);
        (size * (room / wide).min(1.0)).max(14.0)
    }

    fn numbers(&mut self, items: &[(String, &GroupItem)], per: usize, a: Area, gap: f32, align: &'static str) -> f32 {
        let paper = self.tone.paper;
        let face = self.face();
        let line = mix(self.tone.ink, paper, 0.2);
        let wide = (a.w - gap * 1.5 * (per - 1) as f32) / per as f32;
        // One size for all of them, by the longest.
        let size = items.iter().map(|(_, i)| self.shrunk(&i.value, face, 92.0 * self.k.min(1.25), wide)).fold(f32::MAX, f32::min);
        self.grid(items.len(), per, false, a.x, a.y, a.w, a.h, gap * 1.5, &mut |pen, i, c| {
            let (part, item) = (&items[i].0, items[i].1);
            let color = pen.turn(i);
            pen.rect(Area::new(c.x, c.y, c.w, 3.0), 0.0, Ink::fill(line));
            pen.rect(Area::new(if align == "center" { c.x + (c.w - 64.0) / 2.0 } else { c.x }, c.y, 64.0_f32.min(c.w), 3.0), 0.0, Ink::fill(color));
            let value = runs(&item.value);
            let mut y = c.y + 22.0 * pen.k;
            y += pen.put(&Put { part: format!("{part}.value"), kind: "value", runs: &value, x: c.x, y, w: c.w + 1.0, size, lh: 1.15, face, bold: true, color, on: paper, align });
            y += 6.0;
            let style = Style { value: false, ..pen.style(paper, align) };
            y += pen.item(part, item, c.x, y, c.w, &style);
            y - c.y
        })
    }

    fn stat_bars(&mut self, items: &[(String, &GroupItem)], a: Area) -> f32 {
        let paper = self.tone.paper;
        let values: Vec<Option<f64>> = items.iter().map(|(_, i)| number(&i.value, &self.look.lang)).collect();
        // Percents are shares of a whole that everybody knows; other numbers are measured against each other.
        let whole = items.iter().zip(&values).all(|((_, i), v)| i.value.trim_end().ends_with(['%', '％']) && v.is_none_or(|v| (0.0..=100.0).contains(&v)));
        let (lengths, zero) = if whole { (values.iter().map(|v| v.unwrap_or(0.0) / 100.0).collect(), 0.0) } else { bars(&values) };
        let back = if super::tone::contrast(self.tone.card, paper) >= 1.12 { self.tone.card } else { mix(self.tone.ink, paper, 0.14) };
        let n = items.len();
        let beside = self.side_by_side(items, a.w);
        self.grid(n, 1, false, a.x, a.y, a.w, a.h, 0.0, &mut |pen, i, c| {
            let (part, item) = (&items[i].0, items[i].1);
            let k = pen.k;
            let value = runs(&item.value);
            let size = 30.0 * k.min(1.3);
            let room = (pen.shrink_width(&item.value, size) * 1.12).min(c.w * 0.45);
            let style = Style { title: 24.0, value: false, ..pen.style(paper, "left") };
            let wide = c.w - room - 24.0;
            let left = wide * 0.36;
            let h = if beside { pen.beside_height(part, item, left, wide - left, &style) } else { pen.measure(|pen| pen.item(part, item, 0.0, 0.0, wide, &style)) };
            let words = h.max(size * 1.2);
            let thick = 26.0 * k.min(1.3);
            let own = words + 10.0 * k + thick;
            let last = if i + 1 < n { 14.0 * k } else { 0.0 };
            let y = c.y + ((c.h - own - last) / 2.0).max(0.0);
            if beside {
                pen.beside(part, item, c.x, y + words - h, h, left, wide - left, &style);
            } else {
                pen.item(part, item, c.x, y + words - h, wide, &style);
            }
            let color = pen.turn(i);
            let text = pen.seen(color, paper, 3.0);
            pen.put(&Put { part: format!("{part}.value"), kind: "value", runs: &value, x: c.x + c.w - room - 2.0, y: y + words - size * 1.2, w: room + 2.0, size, lh: 1.2, face: pen.face(), bold: true, color: text, on: paper, align: "right" });
            let track = Area::new(c.x, y + words + 10.0 * k, c.w, thick);
            let round = if pen.round() == 0.0 { 0.0 } else { thick / 2.0 };
            pen.rect(track, round, Ink::fill(back));
            let long = lengths[i] as f32 * c.w;
            let from = zero as f32 * c.w;
            if long.abs() > 0.5 {
                let left = if long < 0.0 { from + long } else { from };
                pen.rect(Area::new(c.x + left, track.y, long.abs(), thick), round, Ink::fill(color));
            }
            own + last
        })
    }

    fn shrink_width(&self, text: &str, size: f32) -> f32 {
        let r = runs(text);
        let p = Put { part: String::new(), kind: "", runs: &r, x: 0.0, y: 0.0, w: f32::MAX, size, lh: 1.0, face: self.face(), bold: true, color: self.tone.ink, on: self.tone.paper, align: "left" };
        self.lines(&p).iter().map(|l| l.w).fold(size * 1.5, f32::max)
    }

    fn rings(&mut self, items: &[(String, &GroupItem)], a: Area, gap: f32) -> f32 {
        let paper = self.tone.paper;
        let back = if super::tone::contrast(self.tone.card, paper) >= 1.12 { self.tone.card } else { mix(self.tone.ink, paper, 0.14) };
        self.grid(items.len(), items.len(), false, a.x, a.y, a.w, a.h, gap, &mut |pen, i, c| {
            let (part, item) = (&items[i].0, items[i].1);
            let k = pen.k;
            let style = Style { title: 25.0, value: false, ..pen.style(paper, "center") };
            let words = pen.tallest(items, i, items.len(), c.w, &style);
            let under = if words > 0.0 { words + 20.0 * k } else { 0.0 };
            let wide = (c.h - under).max(170.0 * k.min(1.2)).min(c.w * 0.92).min(300.0);
            let top = c.y + ((c.h - under - wide) / 2.0).max(0.0);
            let (cx, cy, r) = (c.x + c.w / 2.0, top + wide / 2.0, wide / 2.0);
            let inner = r * 0.76;
            let color = pen.turn(i);
            pen.add(Shape::Path(slice(cx, cy, r, inner, 0.0, 1.0), Ink::fill(back)));
            let full = number(&item.value, &pen.look.lang).map_or(0.0, filled) as f32;
            if full > 0.0 {
                pen.add(Shape::Path(slice(cx, cy, r, inner, 0.0, full), Ink::fill(color)));
            }
            let size = pen.shrunk(&item.value, pen.face(), wide * 0.24, inner * 1.6);
            let value = runs(&item.value);
            pen.put(&Put { part: format!("{part}.value"), kind: "value", runs: &value, x: cx - inner * 0.85, y: cy - size * 0.6, w: inner * 1.7, size, lh: 1.2, face: pen.face(), bold: true, color: pen.tone.ink, on: paper, align: "center" });
            pen.item(part, item, c.x, top + wide + 20.0 * k, c.w, &style);
            wide + under
        })
    }

    fn funnel(&mut self, items: &[(String, &GroupItem)], down: bool, a: Area) -> f32 {
        let paper = self.tone.paper;
        let n = items.len();
        let side = (a.w * 0.4).min(460.0);
        let dx = side + 44.0;
        let line = mix(self.tone.ink, paper, 0.14);
        let gap = 6.0;
        self.grid(n, 1, false, a.x, a.y, a.w, a.h, gap, &mut |pen, i, c| {
            let (part, item) = (&items[i].0, items[i].1);
            let k = pen.k;
            let style = Style { title: 26.0, value: false, ..pen.style(paper, "left") };
            let own = pen.measure(|pen| pen.item(part, item, 0.0, 0.0, c.w - dx, &style));
            // From a narrow end to a wide one, straight through all rows.
            let at = |t: f32| if down { 1.0 - t * 0.72 } else { t };
            let (up, low) = (at(i as f32 / n as f32) * side / 2.0, at((i + 1) as f32 / n as f32) * side / 2.0);
            let cx = c.x + side / 2.0;
            let color = mix(pen.tone.accent, paper, 1.0 - 0.62 * i as f32 / n.max(1) as f32);
            pen.add(Shape::Path(polygon(&[(cx - up, c.y), (cx + up, c.y), (cx + low, c.y + c.h), (cx - low, c.y + c.h)]), Ink::fill(color)));
            let on = best(color, &[pen.tone.on_accent, pen.tone.ink, pen.tone.paper]);
            // The tip of a pyramid is widest near its foot.
            let middle = c.y + c.h * if !down && i == 0 { 0.66 } else { 0.5 };
            if item.value.is_empty() {
                pen.number(i + 1, cx, middle, (28.0 * k).min(c.h * 0.5).max(12.0), on, color);
            } else {
                let room = if !down && i == 0 { low } else { up + low } * 0.8;
                let size = pen.shrunk(&item.value, pen.face(), 28.0 * k.min(1.3), room);
                let value = runs(&item.value);
                pen.put(&Put { part: format!("{part}.value"), kind: "value", runs: &value, x: cx - room / 2.0, y: middle - size * 0.6, w: room, size, lh: 1.2, face: pen.face(), bold: true, color: on, on: color, align: "center" });
            }
            let edge = cx + (up + low) / 2.0 + 10.0;
            pen.rect(Area::new(edge, c.y + c.h / 2.0 - 0.75, (c.x + dx - 14.0 - edge).max(0.0), 1.5), 0.0, Ink::fill(line));
            pen.item(part, item, c.x + dx, c.y + ((c.h - own) / 2.0).max(0.0), c.w - dx, &style);
            (own + 18.0 * k).max(72.0 * k)
        })
    }
}

fn style_like(s: &Style) -> Style {
    Style { title: s.title, text: s.text, color: s.color, head: s.head, on: s.on, align: s.align, value: s.value }
}

/// A bar that is round only at the end away from 0.
pub fn bar(a: Area, r: f32, end: &str) -> Vec<super::shape::Seg> {
    let r = r.min(a.w / 2.0).min(a.h / 2.0).max(0.0);
    rounded(a, match end {
        "up" => [r, r, 0.0, 0.0],
        "down" => [0.0, 0.0, r, r],
        "left" => [r, 0.0, 0.0, r],
        _ => [0.0, r, r, 0.0],
    })
}
