//! Lets only plain shapes in the theme's colors through. What the model wrote is never kept as it came: it is written anew.
use crate::themes::{Theme, theme};
use roxmltree::{Document, Node};
use std::fmt::Write;

const SHAPES_MAX: usize = 80;
const TEXT_MAX: usize = 40 * 1024;
const TAIL: usize = 200;
const SHAPES_MIN: usize = 3;
const DEEP: usize = 20;
const W: f64 = 400.0;
const H: f64 = 300.0;

const LOOKS: [&str; 10] = ["fill", "stroke", "stroke-width", "stroke-linecap", "stroke-linejoin", "opacity", "fill-opacity", "stroke-opacity", "fill-rule", "transform"];

fn names(t: &Theme) -> [(&'static str, &'static str); 8] {
    [("paper", t.paper), ("desk", t.desk), ("ink", t.ink), ("pale", t.pale), ("accent", t.accent), ("on_accent", t.on_accent), ("second", t.second), ("third", t.third)]
}

/// The drawing with the colors of a theme in place of their names.
pub fn painted(svg: &str, t: &Theme) -> String {
    names(t).iter().fold(svg.to_string(), |s, (name, color)| s.replace(&format!("=\"{name}\""), &format!("=\"{color}\"")))
}

/// `None` when too little is left to be a picture.
pub fn clean(svg: &str) -> Option<String> {
    let from = svg.find("<svg")?;
    let to = svg.rfind("</svg>")? + 6;
    let svg = svg.get(from..to).filter(|s| s.len() <= TEXT_MAX * 10)?;
    // A name without its address stops the reader, and models forget it.
    let named = if svg.contains("xlink:") && !svg.contains("xmlns:xlink") { svg.replacen("<svg", "<svg xmlns:xlink=\"http://www.w3.org/1999/xlink\"", 1) } else { svg.into() };
    let doc = Document::parse(&named).ok()?;
    let root = doc.root_element();
    let mut pen = Pen { out: String::new(), parts: 0, shapes: 0 };
    pen.out.push_str("<svg viewBox=\"0 0 400 300\"><g fill=\"ink\">");
    let (fit, closing) = frame(root).map_or((String::new(), ""), |f| (format!("<g transform=\"{f}\">"), "</g>"));
    pen.out.push_str(&fit);
    let looks = looks(root);
    let _ = write!(pen.out, "<g{looks}>");
    pen.inside(root, 0);
    let _ = write!(pen.out, "</g>{closing}</g></svg>");
    (pen.shapes >= SHAPES_MIN).then_some(pen.out)
}

/// How to bring a drawing of another size into 400 by 300.
fn frame(root: Node) -> Option<String> {
    let size = |name: &str| root.attribute(name).and_then(|v| number(v, 0.0)).filter(|n| *n > 0.0);
    let given: Option<Vec<f64>> = root.attribute("viewBox").and_then(|v| v.split([' ', ',', '\n', '\t']).filter(|p| !p.is_empty()).map(|p| number(p, 0.0)).collect());
    let (x, y, w, h) = match given.as_deref() {
        Some([x, y, w, h]) if *w > 0.0 && *h > 0.0 => (*x, *y, *w, *h),
        _ => (0.0, 0.0, size("width").unwrap_or(W), size("height").unwrap_or(H)),
    };
    if (x, y, w, h) == (0.0, 0.0, W, H) {
        return None;
    }
    let k = (W / w).min(H / h);
    Some(format!("translate({} {}) scale({})", tell((W - w * k) / 2.0 - x * k), tell((H - h * k) / 2.0 - y * k), (k * 1e5).round() / 1e5))
}

struct Pen {
    out: String,
    parts: usize,
    shapes: usize,
}

impl Pen {
    fn inside(&mut self, n: Node, deep: usize) {
        for c in n.children().filter(Node::is_element) {
            let name = c.tag_name().name();
            let unseen = said(c, "display").as_deref() == Some("none") || said(c, "visibility").as_deref() == Some("hidden");
            if self.parts >= SHAPES_MAX || unseen || c.tag_name().namespace().is_some_and(|n| n != "http://www.w3.org/2000/svg") {
                continue;
            }
            if name == "g" {
                if deep < DEEP {
                    self.group(c, deep);
                }
            } else if let Some(shape) = shape(c, name) {
                let part = format!("<{name}{shape}{}/>", looks(c));
                if self.out.len() + part.len() + TAIL <= TEXT_MAX {
                    self.out.push_str(&part);
                    self.parts += 1;
                    self.shapes += 1;
                }
            }
        }
    }

    fn group(&mut self, g: Node, deep: usize) {
        let open = format!("<g{}>", looks(g));
        if self.out.len() + open.len() + TAIL > TEXT_MAX {
            return;
        }
        let (at, before) = (self.out.len(), self.shapes);
        self.out.push_str(&open);
        self.parts += 1;
        self.inside(g, deep + 1);
        if self.shapes == before {
            self.out.truncate(at);
        } else {
            self.out.push_str("</g>");
        }
    }
}

/// Where and how big a shape is. `None` for what is no shape, or one that would not be seen.
fn shape(n: Node, name: &str) -> Option<String> {
    let (numbers, needed): (&[&str], &[&str]) = match name {
        "rect" => (&["x", "y", "width", "height", "rx", "ry"], &["width", "height"]),
        "circle" => (&["cx", "cy", "r"], &["r"]),
        "ellipse" => (&["cx", "cy", "rx", "ry"], &["rx", "ry"]),
        "line" => (&["x1", "y1", "x2", "y2"], &[]),
        "path" => {
            let d = n.attribute("d")?.trim();
            return (d.starts_with(['M', 'm']) && digits(d) && d.chars().all(|c| "MmLlHhVvCcSsQqTtAaZz".contains(c) || plain(c))).then(|| format!(" d=\"{}\"", flat(d)));
        }
        "polygon" | "polyline" => {
            let p = n.attribute("points")?.trim();
            return (!p.is_empty() && digits(p) && p.chars().all(plain)).then(|| format!(" points=\"{}\"", flat(p)));
        }
        _ => return None,
    };
    let mut out = String::new();
    for a in numbers {
        let whole = if matches!(*a, "y" | "height" | "cy" | "ry" | "y1" | "y2") { H } else { W };
        let value = n.attribute(*a).and_then(|v| number(v, whole)).filter(|v| *v >= 0.0 || !matches!(*a, "width" | "height" | "r" | "rx" | "ry"));
        if needed.contains(a) && value.is_none_or(|v| v == 0.0) {
            return None;
        }
        if let Some(v) = value {
            let _ = write!(out, " {a}=\"{}\"", tell(v));
        }
    }
    Some(out)
}

fn plain(c: char) -> bool {
    c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | '+') || c.is_ascii_whitespace()
}
fn flat(text: &str) -> String {
    text.split_ascii_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether there is a digit, and no number too big to draw.
fn digits(text: &str) -> bool {
    let (mut run, mut behind, mut any) = (0, false, false);
    for c in text.chars() {
        if c.is_ascii_digit() {
            any = true;
            run += usize::from(!behind);
            if run > 6 {
                return false;
            }
        } else {
            behind = c == '.';
            run = 0;
        }
    }
    any
}

/// A value of an attribute, or of the same name inside `style`, which wins.
fn said(n: Node, name: &str) -> Option<String> {
    let style = n.attribute("style").and_then(|s| s.rsplit(';').filter_map(|p| p.split_once(':')).find(|(k, _)| k.trim() == name)).map(|(_, v)| v.trim().trim_end_matches("!important").trim().to_string());
    style.or_else(|| n.attribute(name).map(|v| v.trim().to_string()))
}

fn looks(n: Node) -> String {
    let mut out = String::new();
    for name in LOOKS {
        let Some(v) = said(n, name) else { continue };
        let one_of = |all: &[&str]| all.contains(&v.as_str()).then(|| v.clone());
        let value = match name {
            "fill" | "stroke" => color(&v).map(String::from),
            "stroke-width" => number(&v, W).filter(|v| *v >= 0.0).map(tell),
            "stroke-linecap" => one_of(&["butt", "round", "square"]),
            "stroke-linejoin" => one_of(&["miter", "round", "bevel"]),
            "fill-rule" => one_of(&["nonzero", "evenodd"]),
            "transform" => moves(&v),
            _ => number(&v, 1.0).map(|v| tell(v.clamp(0.0, 1.0))),
        };
        if let Some(value) = value {
            let _ = write!(out, " {name}=\"{value}\"");
        }
    }
    out
}

fn moves(v: &str) -> Option<String> {
    let mut rest = v.trim();
    while !rest.is_empty() {
        let (name, after) = rest.split_once('(')?;
        let (numbers, next) = after.split_once(')')?;
        if !matches!(name.trim(), "matrix" | "translate" | "scale" | "rotate" | "skewX" | "skewY") || !digits(numbers) || !numbers.chars().all(plain) {
            return None;
        }
        rest = next.trim_start_matches(|c: char| c == ',' || c.is_ascii_whitespace());
    }
    (!v.trim().is_empty()).then(|| flat(v))
}

/// A number, `px` allowed, `%` of the whole.
fn number(v: &str, whole: f64) -> Option<f64> {
    let v = v.trim();
    let n = match v.strip_suffix('%') {
        Some(p) => p.trim().parse::<f64>().ok()? * whole / 100.0,
        None => v.strip_suffix("px").unwrap_or(v).trim().parse().ok()?,
    };
    (n.is_finite() && n.abs() <= 100_000.0).then_some(n)
}
fn tell(n: f64) -> String {
    let n = (n * 1000.0).round() / 1000.0;
    // No `-0`.
    (n + 0.0).to_string()
}

/// The name of the theme's color that is meant, or that comes nearest. `None` leaves it as it is around.
fn color(v: &str) -> Option<&'static str> {
    let v = v.to_lowercase();
    let v = v.strip_prefix("var(").map_or(v.as_str(), |r| r.split([',', ')']).next().unwrap_or_default()).trim();
    let name = v.trim_start_matches('-').replace('-', "_");
    let all = names(theme("paper"));
    if let Some((own, _)) = all.iter().find(|(n, _)| *n == name) {
        return Some(own);
    }
    let rgb = match name.as_str() {
        "none" | "transparent" => return Some("none"),
        "inherit" | "" => return None,
        "currentcolor" => return Some("ink"),
        n if n.starts_with("url(") => return Some("accent"),
        _ => rgb(v)?,
    };
    let far = |hex: &str| hex_rgb(&hex[1..]).map_or(i32::MAX, |c| c.iter().zip(rgb).map(|(a, b)| (a - b).pow(2)).sum());
    all.iter().min_by_key(|(_, hex)| far(hex)).map(|(n, _)| *n)
}

fn hex_rgb(hex: &str) -> Option<[i32; 3]> {
    if !hex.is_ascii() {
        return None;
    }
    let two = |i: usize| i32::from_str_radix(hex.get(i..i + 2)?, 16).ok();
    let one = |i: usize| i32::from_str_radix(hex.get(i..i + 1)?, 16).ok().map(|n| n * 17);
    match hex.len() {
        6 | 8 => Some([two(0)?, two(2)?, two(4)?]),
        3 | 4 => Some([one(0)?, one(1)?, one(2)?]),
        _ => None,
    }
}

/// `#hex`, `rgb()`, `hsl()` and the usual names. A name nobody knows is drawn like a pencil would.
fn rgb(v: &str) -> Option<[i32; 3]> {
    if let Some(hex) = v.strip_prefix('#') {
        return hex_rgb(hex);
    }
    if let Some((kind, rest)) = v.split_once('(') {
        let parts: Vec<f64> = rest.trim_end_matches(')').split([',', ' ', '/']).filter(|p| !p.is_empty()).filter_map(|p| number(p.trim_end_matches("deg"), if kind.starts_with("rgb") { 255.0 } else { 1.0 })).collect();
        let [a, b, c] = *parts.get(..3)? else { return None };
        if kind.starts_with("rgb") {
            return Some([a, b, c].map(|n| n.clamp(0.0, 255.0) as i32));
        }
        let hue = |n: f64| {
            let k = (n + a / 30.0).rem_euclid(12.0);
            ((c - b * c.min(1.0 - c) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0).round() as i32
        };
        return kind.starts_with("hsl").then(|| [hue(0.0), hue(8.0), hue(4.0)]);
    }
    hex_rgb(match v {
        "white" | "snow" | "ivory" => "ffffff",
        "gray" | "grey" | "darkgray" | "darkgrey" | "slategray" | "dimgray" => "707070",
        "lightgray" | "lightgrey" | "silver" | "beige" | "gainsboro" | "whitesmoke" => "e0e0e0",
        "blue" | "navy" | "royalblue" | "steelblue" | "skyblue" | "lightblue" | "purple" | "indigo" | "violet" => "2f5bd8",
        "green" | "teal" | "lime" | "darkgreen" | "seagreen" | "cyan" | "turquoise" | "lightgreen" => "0e8a74",
        "red" | "orange" | "yellow" | "gold" | "brown" | "tomato" | "coral" | "pink" | "salmon" | "crimson" => "c2571a",
        _ => "1f2328",
    })
}
