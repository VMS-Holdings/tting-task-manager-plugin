//! What a slide is drawn of. `paint` turns it into SVG and `export::pptx` into the shapes of PowerPoint.
use super::tone::Rgb;
use crate::fonts::Font;
use plugin_kit::serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    Move(f32, f32),
    Line(f32, f32),
    Curve(f32, f32, f32, f32, f32, f32),
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Area {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Area {
        Area { x, y, w, h }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ink {
    pub fill: Option<Rgb>,
    /// 0 to 1, of the fill.
    pub solid: f32,
    pub line: Option<(Rgb, f32)>,
    pub dashed: bool,
}

impl Ink {
    pub fn fill(c: Rgb) -> Ink {
        Ink { fill: Some(c), solid: 1.0, ..Ink::default() }
    }
    pub fn line(c: Rgb, wide: f32) -> Ink {
        Ink { line: Some((c, wide)), solid: 1.0, ..Ink::default() }
    }
}

/// Letters of one font and one look on one line.
#[derive(Clone, Debug)]
pub struct Piece {
    pub x: f32,
    pub w: f32,
    pub text: String,
    pub font: Option<&'static Font>,
    pub bold: bool,
    pub italic: bool,
    pub under: bool,
    pub strike: bool,
    pub color: Rgb,
    pub mark: Option<Rgb>,
    pub link: String,
}

#[derive(Clone, Debug, Default)]
pub struct Line {
    /// Of the baseline.
    pub y: f32,
    pub w: f32,
    pub pieces: Vec<Piece>,
    /// The spaces that were dropped where the line broke.
    pub tail: String,
    /// It ends because the person broke it there.
    pub hard: bool,
    /// It ends inside a word that is wider than the room.
    pub cut: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Dot(u8),
    Number(usize),
    Todo(bool),
}

#[derive(Clone, Debug)]
pub struct Para {
    pub lines: Vec<Line>,
    /// The room above it.
    pub gap: f32,
    pub indent: f32,
    pub mark: Option<Mark>,
}

/// One run of paragraphs that can be edited together.
#[derive(Clone, Debug)]
pub struct Words {
    pub part: String,
    pub area: Area,
    /// left, center or right.
    pub align: &'static str,
    pub size: f32,
    /// The height of a line, in times of the size.
    pub lh: f32,
    /// The color of the marks of a list.
    pub mark: Rgb,
    pub paras: Vec<Para>,
    /// The font names for PowerPoint: Latin, East Asian, Thai.
    pub office: [String; 3],
}

#[derive(Clone, Debug)]
pub struct Table {
    pub area: Area,
    pub cols: Vec<f32>,
    pub rows: Vec<f32>,
    /// By row, then by column: the background and the words.
    pub cells: Vec<Vec<(Rgb, Words)>>,
    pub head: bool,
    pub line: Rgb,
}

#[derive(Clone, Debug)]
pub struct Photo {
    pub part: String,
    pub id: i64,
    /// What is seen.
    pub area: Area,
    pub round: f32,
    /// Where the whole picture stands; what is outside of `area` is cut.
    pub whole: Area,
    pub alt: String,
}

#[derive(Clone, Debug)]
pub struct Drawing {
    pub part: String,
    pub area: Area,
    /// The shapes, with colors instead of names.
    pub svg: String,
    pub view: Area,
    pub alt: String,
}

#[derive(Clone, Debug)]
pub enum Shape {
    Rect(Area, f32, Ink),
    /// The center and the radius.
    Circle(f32, f32, f32, Ink),
    Path(Vec<Seg>, Ink),
    Words(Words),
    Table(Table),
    Photo(Photo),
    Drawing(Drawing),
}

/// A place that can be pressed.
#[derive(Clone, Debug)]
pub struct Spot {
    pub part: String,
    pub kind: &'static str,
    pub area: Area,
    pub size: f32,
    pub weight: u16,
    pub lh: f32,
    pub align: &'static str,
    pub color: Option<Rgb>,
    pub family: String,
    pub level: f32,
    /// For a chart: `minus` when values below 0 were left out, `empty` when there is nothing to draw.
    pub note: &'static str,
}

impl Spot {
    pub fn json(&self) -> Value {
        let r = |v: f32| (f64::from(v) * 100.0).round() / 100.0;
        let mut v = json!({ "part": self.part, "kind": self.kind, "x": r(self.area.x), "y": r(self.area.y), "w": r(self.area.w), "h": r(self.area.h), "size": r(self.size), "weight": self.weight, "lh": r(self.lh),
            "align": self.align, "color": self.color.map(|c| c.to_string()).unwrap_or_default(), "family": self.family, "level": r(self.level) });
        if !self.note.is_empty() {
            v["note"] = json!(self.note);
        }
        v
    }
}

/// How far the handles of a curve stand to make a quarter of a circle.
const ROUND: f32 = 0.552_285;

pub fn polygon(points: &[(f32, f32)]) -> Vec<Seg> {
    let mut out: Vec<Seg> = points.iter().enumerate().map(|(i, p)| if i == 0 { Seg::Move(p.0, p.1) } else { Seg::Line(p.0, p.1) }).collect();
    out.push(Seg::Close);
    out
}

/// A rectangle whose corners have their own radius: top left, top right, bottom right, bottom left.
pub fn rounded(a: Area, r: [f32; 4]) -> Vec<Seg> {
    let (x2, y2, k) = (a.x + a.w, a.y + a.h, 1.0 - ROUND);
    vec![
        Seg::Move(a.x + r[0], a.y),
        Seg::Line(x2 - r[1], a.y),
        Seg::Curve(x2 - r[1] * k, a.y, x2, a.y + r[1] * k, x2, a.y + r[1]),
        Seg::Line(x2, y2 - r[2]),
        Seg::Curve(x2, y2 - r[2] * k, x2 - r[2] * k, y2, x2 - r[2], y2),
        Seg::Line(a.x + r[3], y2),
        Seg::Curve(a.x + r[3] * k, y2, a.x, y2 - r[3] * k, a.x, y2 - r[3]),
        Seg::Line(a.x, a.y + r[0]),
        Seg::Curve(a.x, a.y + r[0] * k, a.x + r[0] * k, a.y, a.x + r[0], a.y),
        Seg::Close,
    ]
}

/// The curves of an arc around a point, from one angle to another in turns, 0 at the top and clockwise. The pen is already at its start.
fn arc(out: &mut Vec<Seg>, (cx, cy): (f32, f32), r: f32, from: f32, to: f32) {
    let steps = ((to - from).abs() * 8.0).ceil().max(1.0);
    let step = (to - from) / steps;
    let k = 4.0 / 3.0 * (step * std::f32::consts::TAU / 4.0).tan() * r;
    for i in 0..steps as usize {
        let (a, b) = ((from + step * i as f32) * std::f32::consts::TAU, (from + step * (i + 1) as f32) * std::f32::consts::TAU);
        let (p, q) = ((cx + r * a.sin(), cy - r * a.cos()), (cx + r * b.sin(), cy - r * b.cos()));
        out.push(Seg::Curve(p.0 + k * a.cos(), p.1 + k * a.sin(), q.0 - k * b.cos(), q.1 - k * b.sin(), q.0, q.1));
    }
}

/// A piece of a pie, or of a ring when `inner` is over 0. Angles in turns.
pub fn slice(cx: f32, cy: f32, r: f32, inner: f32, from: f32, to: f32) -> Vec<Seg> {
    let at = |r: f32, t: f32| (cx + r * (t * std::f32::consts::TAU).sin(), cy - r * (t * std::f32::consts::TAU).cos());
    let whole = to - from >= 0.9999;
    let start = at(r, from);
    let mut out = vec![Seg::Move(start.0, start.1)];
    arc(&mut out, (cx, cy), r, from, to);
    if inner > 0.0 {
        let back = at(inner, to);
        // A whole ring is two circles, the inner one turned the other way so that it stays empty.
        if whole {
            out.push(Seg::Close);
            out.push(Seg::Move(back.0, back.1));
        } else {
            out.push(Seg::Line(back.0, back.1));
        }
        arc(&mut out, (cx, cy), inner, to, from);
    } else if !whole {
        out.push(Seg::Line(cx, cy));
    }
    out.push(Seg::Close);
    out
}

/// The same path at another place and size.
pub fn moved(path: &[Seg], x: f32, y: f32, k: f32) -> Vec<Seg> {
    let p = |a: f32, b: f32| (x + a * k, y + b * k);
    path.iter()
        .map(|s| match *s {
            Seg::Move(a, b) => Seg::Move(p(a, b).0, p(a, b).1),
            Seg::Line(a, b) => Seg::Line(p(a, b).0, p(a, b).1),
            Seg::Curve(a, b, c, d, e, f) => Seg::Curve(p(a, b).0, p(a, b).1, p(c, d).0, p(c, d).1, p(e, f).0, p(e, f).1),
            Seg::Close => Seg::Close,
        })
        .collect()
}
