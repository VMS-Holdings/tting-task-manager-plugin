//! Columns, bars, lines, pies and donuts, with the values written on them instead of an axis.
use super::groups::bar;
use super::numbers::{bars, number, percent, read, shares, short};
use super::page::{Pen, Put};
use super::shape::{Area, Ink, Seg, Shape, Spot, slice};
use super::tone::{Rgb, mix};
use crate::fonts::Face;
use crate::model::runs;

impl<'a> Pen<'a> {
    /// The color of a series or of a piece of a pie.
    fn paint(&self, i: usize) -> Rgb {
        let t = &self.tone;
        [t.accent, t.second, t.third, mix(t.pale, t.paper, 0.75), mix(t.accent, t.paper, 0.55), mix(t.second, t.paper, 0.55), mix(t.third, t.paper, 0.55), mix(t.pale, t.paper, 0.4)][i % 8]
    }

    #[allow(clippy::too_many_arguments)]
    fn label(&mut self, text: &str, x: f32, y: f32, w: f32, size: f32, bold: bool, color: Rgb, align: &'static str) {
        let mut p = Put { part: String::new(), kind: "", runs: &[], x, y, w, size, lh: 1.3, face: Face::Sans, bold, color, on: self.tone.paper, align };
        let line = self.one_line(&p, text, w);
        p.runs = &line;
        if !line.is_empty() {
            self.put(&p);
        }
    }
    fn wide(&self, text: &str, size: f32, bold: bool) -> f32 {
        let r = runs(text);
        let p = Put { part: String::new(), kind: "", runs: &r, x: 0.0, y: 0.0, w: f32::MAX, size, lh: 1.3, face: Face::Sans, bold, color: self.tone.ink, on: self.tone.paper, align: "left" };
        self.lines(&p).first().map_or(0.0, |l| l.w)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn chart(&mut self, part: &str, kind: &str, rows: &[Vec<String>], x: f32, y: f32, w: f32, want: f32) -> f32 {
        let size = (18.0 * self.k).min(24.0);
        let round_chart = matches!(kind, "pie" | "donut");
        let least = (if kind == "bar" { 90.0 + rows.len() as f32 * 34.0 } else { 260.0 }) * self.k.min(1.0);
        let h = if want > 0.0 { want.max(least).min(if round_chart { 470.0 } else { 520.0 }) } else { least };
        if self.dry {
            return h;
        }
        let lang = self.look.lang.clone();
        let names: Vec<&str> = rows.iter().skip(1).map(|r| r.first().map_or("", String::as_str)).collect();
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0).saturating_sub(1).min(4);
        let cell = |s: usize, i: usize| rows[i + 1].get(s + 1).map_or("", String::as_str);
        let values: Vec<Vec<Option<f64>>> = (0..columns).map(|s| (0..names.len()).map(|i| number(cell(s, i), &lang)).collect()).collect();
        let written = |s: usize, i: usize| {
            let own = cell(s, i).trim();
            // As the person wrote it. Only over a trillion is it said shorter, with what stands around it.
            match read(own, &lang) {
                Some(r) if r.value.abs() >= 1e12 && own.chars().count() > 9 => format!("{}{}{}", r.before, short(r.value, &lang), r.after),
                _ => own.to_string(),
            }
        };
        let a = Area::new(x, y, w, h);
        let none = values.iter().flatten().all(Option::is_none);
        let mut note = if none { "empty" } else { "" };
        if round_chart {
            let first = values.first().cloned().unwrap_or_else(|| vec![None; names.len()]);
            if first.iter().flatten().any(|v| *v < 0.0) {
                note = "minus";
            }
            if first.iter().flatten().all(|v| *v <= 0.0) {
                note = "empty";
            }
            self.round_chart(kind == "donut", &names, &first, &|i| written(0, i), a, size);
        } else if !names.is_empty() && columns > 0 {
            let mut top = y;
            if columns > 1 {
                let titles: Vec<String> = (0..columns).map(|s| rows[0].get(s + 1).cloned().unwrap_or_default()).collect();
                top += self.legend(&titles, x, y, w, size) + 14.0;
            }
            let plot = Area::new(x, top, w, y + h - top);
            match kind {
                "bar" => self.lying(&names, &values, &written, plot, size),
                "line" => self.line(&names, &values, &written, plot, size),
                _ => self.standing(&names, &values, &written, plot, size),
            }
        }
        self.spot(Spot { part: part.into(), kind: "chart", area: a, size, weight: 400, lh: 1.3, align: "left", color: None, family: String::new(), level: 0.0, note });
        h
    }

    fn legend(&mut self, names: &[String], x: f32, y: f32, w: f32, size: f32) -> f32 {
        let mut left = x;
        let dot = size * 0.7;
        for (i, name) in names.iter().enumerate() {
            let room = (w / names.len() as f32 - dot - 34.0).max(20.0);
            let wide = self.wide(name, size, false).min(room);
            let color = self.paint(i);
            let round = if self.round() == 0.0 { 0.0 } else { dot / 2.0 };
            self.rect(Area::new(left, y + size * 0.65 - dot / 2.0, dot, dot), round, Ink::fill(color));
            self.label(name, left + dot + 8.0, y, wide + 2.0, size, false, self.tone.ink, "left");
            left += dot + 8.0 + wide + 26.0;
        }
        size * 1.3
    }

    fn standing(&mut self, names: &[&str], values: &[Vec<Option<f64>>], written: &dyn Fn(usize, usize) -> String, a: Area, size: f32) {
        let (n, m) = (names.len(), values.len());
        let all: Vec<Option<f64>> = values.iter().flatten().copied().collect();
        let (lengths, zero) = bars(&all);
        let below = lengths.iter().any(|l| *l < 0.0);
        let label = size * 1.3;
        // Room for the values above the highest bar, and under the lowest one.
        let (top, foot) = (a.y + label + 6.0, a.y + a.h - label - 12.0 - if below { label + 6.0 } else { 0.0 });
        let tall = (foot - top).max(20.0);
        let ground = foot - zero as f32 * tall;
        let slot = a.w / n as f32;
        let thick = ((slot * 0.72 - 4.0 * (m - 1) as f32) / m as f32).clamp(2.0, 110.0);
        let group = thick * m as f32 + 4.0 * (m - 1) as f32;
        let widest = (0..m).flat_map(|s| (0..n).map(move |i| (s, i))).map(|(s, i)| self.wide(&written(s, i), size, true)).fold(1.0, f32::max);
        // All of them in one size, so small only that the longest still fits.
        let small = size * (if m == 1 { slot - 6.0 } else { thick + 4.0 } / widest).min(1.0);
        let shown = small >= 8.0;
        let r = self.round().min(8.0);
        for i in 0..n {
            let left = a.x + slot * i as f32 + (slot - group) / 2.0;
            for s in 0..m {
                let long = lengths[s * n + i] as f32 * tall;
                let x = left + s as f32 * (thick + 4.0);
                let color = self.paint(s);
                if long.abs() > 0.5 {
                    let bar = if long > 0.0 { bar(Area::new(x, ground - long, thick, long), r, "up") } else { bar(Area::new(x, ground, thick, -long), r, "down") };
                    self.add(Shape::Path(bar, Ink::fill(color)));
                }
                if shown && values[s][i].is_some() {
                    let y = if long < 0.0 { ground - long + 4.0 } else { ground - long - small * 1.3 - 4.0 };
                    let room = if m == 1 { slot } else { thick + 8.0 };
                    self.label(&written(s, i), x + thick / 2.0 - room / 2.0, y, room, small, true, self.tone.ink, "center");
                }
            }
            self.label(names[i], a.x + slot * i as f32 + 3.0, a.y + a.h - label, slot - 6.0, size, false, self.tone.pale, "center");
        }
        let line = mix(self.tone.ink, self.tone.paper, 0.35);
        self.rect(Area::new(a.x, ground - 1.0, a.w, 2.0), 0.0, Ink::fill(line));
    }

    fn lying(&mut self, names: &[&str], values: &[Vec<Option<f64>>], written: &dyn Fn(usize, usize) -> String, a: Area, size: f32) {
        let (n, m) = (names.len(), values.len());
        let all: Vec<Option<f64>> = values.iter().flatten().copied().collect();
        let (lengths, zero) = bars(&all);
        let left = names.iter().map(|t| self.wide(t, size, false)).fold(0.0, f32::max).min(a.w * 0.32) + 18.0;
        let slot = a.h / n as f32;
        let thick = ((slot * 0.74 - 3.0 * (m - 1) as f32) / m as f32).clamp(2.0, 54.0);
        let small = size.min((thick + 3.0) / 1.1).max(9.0);
        let right = (0..m).flat_map(|s| (0..n).map(move |i| (s, i))).map(|(s, i)| self.wide(&written(s, i), small, true)).fold(0.0, f32::max) + 12.0;
        let before = if zero > 0.0 { right } else { 0.0 };
        let long = (a.w - left - right - before).max(20.0);
        let ground = a.x + left + before + zero as f32 * long;
        let group = thick * m as f32 + 3.0 * (m - 1) as f32;
        let r = self.round().min(8.0);
        for i in 0..n {
            let top = a.y + slot * i as f32 + (slot - group) / 2.0;
            self.label(names[i], a.x, a.y + slot * (i as f32 + 0.5) - size * 0.65, left - 16.0, size, false, self.tone.ink, "left");
            for s in 0..m {
                let wide = lengths[s * n + i] as f32 * long;
                let y = top + s as f32 * (thick + 3.0);
                if wide.abs() > 0.5 {
                    let bar = if wide > 0.0 { bar(Area::new(ground, y, wide, thick), r, "right") } else { bar(Area::new(ground + wide, y, -wide, thick), r, "left") };
                    self.add(Shape::Path(bar, Ink::fill(self.paint(s))));
                }
                if values[s][i].is_some() {
                    let at = y + thick / 2.0 - small * 0.65;
                    if wide < 0.0 {
                        self.label(&written(s, i), ground + wide - right, at, right - 8.0, small, true, self.tone.ink, "right");
                    } else {
                        self.label(&written(s, i), ground + wide + 8.0, at, right - 8.0, small, true, self.tone.ink, "left");
                    }
                }
            }
        }
        let line = mix(self.tone.ink, self.tone.paper, 0.35);
        self.rect(Area::new(ground - 1.0, a.y, 2.0, a.h), 0.0, Ink::fill(line));
    }

    fn line(&mut self, names: &[&str], values: &[Vec<Option<f64>>], written: &dyn Fn(usize, usize) -> String, a: Area, size: f32) {
        let (n, m) = (names.len(), values.len());
        let all: Vec<Option<f64>> = values.iter().flatten().copied().collect();
        let (lengths, zero) = bars(&all);
        let label = size * 1.3;
        let (top, foot) = (a.y + label + 10.0, a.y + a.h - label - 12.0);
        let tall = (foot - top).max(20.0);
        let ground = foot - zero as f32 * tall;
        let slot = a.w / n as f32;
        let widest = (0..n).map(|i| self.wide(&written(0, i), size, true)).fold(1.0, f32::max);
        let small = size * ((slot - 6.0) / widest).min(1.0);
        let grid = mix(self.tone.ink, self.tone.paper, 0.1);
        for i in 0..4 {
            self.rect(Area::new(a.x, top + tall * i as f32 / 4.0 - 0.5, a.w, 1.0), 0.0, Ink::fill(grid));
        }
        self.rect(Area::new(a.x, ground - 1.0, a.w, 2.0), 0.0, Ink::fill(mix(self.tone.ink, self.tone.paper, 0.35)));
        for s in (0..m).rev() {
            let color = self.paint(s);
            let at = |i: usize| (a.x + slot * (i as f32 + 0.5), ground - lengths[s * n + i] as f32 * tall);
            let mut path = vec![];
            for i in 0..n {
                if values[s][i].is_some() {
                    // An empty cell leaves a hole in the line.
                    let open = i > 0 && values[s][i - 1].is_some();
                    path.push(if open { Seg::Line(at(i).0, at(i).1) } else { Seg::Move(at(i).0, at(i).1) });
                }
            }
            if path.len() > 1 {
                self.add(Shape::Path(path, Ink::line(color, 4.0)));
            }
            for i in (0..n).filter(|i| values[s][*i].is_some()) {
                let (x, y) = at(i);
                self.add(Shape::Circle(x, y, 6.0, Ink { line: Some((self.tone.paper, 2.0)), ..Ink::fill(color) }));
                if m == 1 && small >= 8.0 {
                    // In a dip the line itself stands above the point.
                    let near = |j: Option<usize>| j.and_then(|j| values[s].get(j).copied().flatten()).is_none_or(|v| Some(v) > values[s][i]);
                    let dip = n > 1 && near(i.checked_sub(1)) && near(Some(i + 1)) && y + label + 10.0 < foot;
                    self.label(&written(s, i), x - slot / 2.0, if dip { y + 10.0 } else { y - small * 1.3 - 10.0 }, slot, small, true, self.tone.ink, "center");
                }
            }
        }
        for (i, name) in names.iter().enumerate() {
            self.label(name, a.x + slot * i as f32 + 3.0, a.y + a.h - label, slot - 6.0, size, false, self.tone.pale, "center");
        }
    }

    fn round_chart(&mut self, hollow: bool, names: &[&str], values: &[Option<f64>], written: &dyn Fn(usize) -> String, a: Area, size: f32) {
        let parts = shares(values);
        let n = names.len();
        let across = a.h.min(a.w * 0.46);
        let r = across / 2.0;
        let gap = 56.0_f32.min(a.w * 0.05);
        let list = (a.w - across - gap).min(560.0);
        let left = a.x + ((a.w - across - gap - list) / 2.0).max(0.0);
        let (cx, cy) = (left + r, a.y + a.h / 2.0);
        let inner = if hollow { r * 0.6 } else { 0.0 };
        if parts.iter().all(|p| *p == 0.0) {
            let line = mix(self.tone.pale, self.tone.paper, 0.6);
            self.add(Shape::Circle(cx, cy, r - 2.0, Ink { dashed: true, ..Ink::line(line, 2.0) }));
        }
        let mut from = 0.0;
        for (i, share) in parts.iter().enumerate().filter(|(_, s)| **s > 0.0) {
            let to = from + *share as f32;
            let ink = Ink { line: (*share < 0.9999).then_some((self.tone.paper, 3.0)), ..Ink::fill(self.paint(i)) };
            self.add(Shape::Path(slice(cx, cy, r, inner, from, to), ink));
            from = to;
        }
        let row = (a.h / n.max(1) as f32).min(size * 2.6);
        let size = size.min(row / 1.3);
        let x = left + across + gap;
        let top = cy - row * n as f32 / 2.0;
        let much = parts.iter().enumerate().map(|(i, p)| self.wide(&percent(*p), size, true).max(if i == 0 { 0.0 } else { size })).fold(0.0, f32::max) + 4.0;
        // Values that are percents already are not written twice.
        let own: Vec<String> = (0..n).map(|i| { let t = written(i); if t == percent(parts[i]) { String::new() } else { t } }).collect();
        let mid = own.iter().map(|t| self.wide(t, size, false)).fold(0.0, f32::max).min(list * 0.5);
        for i in 0..n {
            let y = top + row * i as f32 + (row - size * 1.3) / 2.0;
            let dot = size * 0.7;
            let round = if self.round() == 0.0 { 0.0 } else { dot / 2.0 };
            let color = self.paint(i);
            self.rect(Area::new(x, y + size * 0.65 - dot / 2.0, dot, dot), round, Ink::fill(color));
            let room = list - dot - 12.0 - much - mid - 32.0;
            self.label(names[i], x + dot + 12.0, y, room, size, false, self.tone.ink, "left");
            self.label(&own[i], x + list - much - 16.0 - mid - 2.0, y, mid + 2.0, size, false, self.tone.pale, "right");
            self.label(&percent(parts[i]), x + list - much, y, much, size, true, self.tone.ink, "right");
        }
    }
}
