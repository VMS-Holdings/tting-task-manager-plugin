//! The shapes of a slide as SVG.
use crate::scene::Scene;
use crate::scene::shape::{Area, Drawing, Ink, Mark, Photo, Seg, Shape, Table, Words};
use crate::scene::tone::Rgb;
use std::fmt::Write;
use std::hash::{DefaultHasher, Hash, Hasher};

/// A number with at most two digits after the point.
pub fn n(v: f32) -> String {
    let v = if v.is_finite() { v } else { 0.0 };
    let text = format!("{v:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".into() } else { text.into() }
}

/// For the text and the attributes of XML. Letters XML does not allow are left out.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(' '),
            '\u{fffe}' | '\u{ffff}' => {}
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

pub fn svg(scene: &Scene) -> String {
    let mut out = String::with_capacity(8192);
    let _ = write!(out, r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {} {}">"#, n(scene.w), n(scene.h));
    for shape in &scene.shapes {
        draw(&mut out, shape, &scene.key);
    }
    out.push_str("</svg>");
    out
}

/// One drawing alone, for the files that cannot hold its shapes.
pub fn drawing(d: &Drawing) -> String {
    let mut out = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {} {}">"#, n(d.area.w), n(d.area.h));
    nested(&mut out, d, Area::new(0.0, 0.0, d.area.w, d.area.h));
    out.push_str("</svg>");
    out
}

fn nested(out: &mut String, d: &Drawing, a: Area) {
    let _ = write!(out, r#"<svg x="{}" y="{}" width="{}" height="{}" viewBox="{} {} {} {}" preserveAspectRatio="xMidYMid meet">{}</svg>"#, n(a.x), n(a.y), n(a.w), n(a.h), n(d.view.x), n(d.view.y), n(d.view.w), n(d.view.h), d.svg);
}

fn look(ink: &Ink) -> String {
    let mut out = match ink.fill {
        Some(c) if ink.solid < 1.0 => format!(r#" fill="{c}" fill-opacity="{}""#, n(ink.solid)),
        Some(c) => format!(r#" fill="{c}""#),
        None => r#" fill="none""#.into(),
    };
    if let Some((c, wide)) = ink.line {
        let _ = write!(out, r#" stroke="{c}" stroke-width="{}" stroke-linejoin="round" stroke-linecap="round""#, n(wide));
        if ink.dashed {
            let _ = write!(out, r#" stroke-dasharray="{} {}""#, n(wide * 4.0), n(wide * 4.0));
        }
    }
    out
}

fn path(segs: &[Seg]) -> String {
    let mut d = String::new();
    for s in segs {
        let _ = match *s {
            Seg::Move(x, y) => write!(d, "M{} {}", n(x), n(y)),
            Seg::Line(x, y) => write!(d, "L{} {}", n(x), n(y)),
            Seg::Curve(a, b, c, e, x, y) => write!(d, "C{} {} {} {} {} {}", n(a), n(b), n(c), n(e), n(x), n(y)),
            Seg::Close => write!(d, "Z"),
        };
    }
    d
}

fn draw(out: &mut String, shape: &Shape, key: &str) {
    let _ = match shape {
        Shape::Rect(a, r, ink) => {
            let round = if *r > 0.0 { format!(r#" rx="{}""#, n(*r)) } else { String::new() };
            write!(out, r#"<rect x="{}" y="{}" width="{}" height="{}"{round}{}/>"#, n(a.x), n(a.y), n(a.w), n(a.h), look(ink))
        }
        Shape::Circle(x, y, r, ink) => write!(out, r#"<circle cx="{}" cy="{}" r="{}"{}/>"#, n(*x), n(*y), n(*r), look(ink)),
        Shape::Path(segs, ink) => write!(out, r#"<path d="{}"{}/>"#, path(segs), look(ink)),
        Shape::Words(w) => {
            words(out, w);
            Ok(())
        }
        Shape::Table(t) => {
            table(out, t);
            Ok(())
        }
        Shape::Photo(p) => {
            photo(out, p, key);
            Ok(())
        }
        Shape::Drawing(d) => {
            let _ = write!(out, r#"<g data-part="{}"{}>"#, escape(&d.part), named(&d.alt));
            nested(out, d, d.area);
            write!(out, "</g>")
        }
    };
}

fn named(alt: &str) -> String {
    if alt.is_empty() { String::new() } else { format!(r#" role="img" aria-label="{}""#, escape(alt)) }
}

fn photo(out: &mut String, p: &Photo, key: &str) {
    let image = format!(r#"<image href="pic:{}" x="{}" y="{}" width="{}" height="{}" preserveAspectRatio="none"/>"#, p.id, n(p.whole.x), n(p.whole.y), n(p.whole.w), n(p.whole.h));
    let _ = write!(out, r#"<g data-part="{}"{}>"#, escape(&p.part), named(&p.alt));
    if p.whole == p.area && p.round == 0.0 {
        out.push_str(&image);
    } else {
        // The name holds the place itself, so two slides on one page can only share a name when they cut the same way.
        let cut = format!(r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{}"/>"#, n(p.area.x), n(p.area.y), n(p.area.w), n(p.area.h), n(p.round));
        let mut hash = DefaultHasher::new();
        cut.hash(&mut hash);
        let id = format!("{key}-cut-{:x}", hash.finish());
        let _ = write!(out, r##"<clipPath id="{id}">{cut}</clipPath><g clip-path="url(#{id})">{image}</g>"##);
    }
    out.push_str("</g>");
}

fn table(out: &mut String, t: &Table) {
    let mut y = t.area.y;
    for (r, (cells, h)) in t.cells.iter().zip(&t.rows).enumerate() {
        if let Some((fill, _)) = cells.first() {
            let _ = write!(out, r#"<rect x="{}" y="{}" width="{}" height="{}" fill="{fill}"/>"#, n(t.area.x), n(y), n(t.area.w), n(*h));
        }
        y += h;
        if !(t.head && r == 0) {
            let _ = write!(out, r#"<rect x="{}" y="{}" width="{}" height="1" fill="{}"/>"#, n(t.area.x), n(y - 0.5), n(t.area.w), t.line);
        }
        for (_, w) in cells {
            words(out, w);
        }
    }
}

fn words(out: &mut String, w: &Words) {
    if w.part.is_empty() {
        out.push_str("<g>");
    } else {
        let _ = write!(out, r#"<g data-part="{}">"#, escape(&w.part));
    }
    for para in &w.paras {
        if let (Some(mark), Some(first)) = (&para.mark, para.lines.first()) {
            list_mark(out, w, mark, w.area.x + para.indent, first.y);
        }
        for line in &para.lines {
            letters(out, w, line);
        }
    }
    out.push_str("</g>");
}

fn list_mark(out: &mut String, w: &Words, mark: &Mark, x: f32, y: f32) {
    let (size, color) = (w.size, w.mark);
    let middle = y - size * 0.34;
    match mark {
        Mark::Dot(lv) => {
            let (cx, r) = (x - size * 0.8, size * 0.15);
            let _ = match lv {
                0 => write!(out, r#"<circle cx="{}" cy="{}" r="{}" fill="{color}"/>"#, n(cx), n(middle), n(r)),
                1 => write!(out, r#"<circle cx="{}" cy="{}" r="{}" fill="none" stroke="{color}" stroke-width="{}"/>"#, n(cx), n(middle), n(r * 0.85), n(size * 0.07)),
                _ => write!(out, r#"<rect x="{}" y="{}" width="{}" height="{}" fill="{color}"/>"#, n(cx - size * 0.16), n(middle - size * 0.04), n(size * 0.32), n(size * 0.08)),
            };
        }
        Mark::Number(number) => {
            let font = w.paras.iter().flat_map(|p| &p.lines).flat_map(|l| &l.pieces).find_map(|p| p.font);
            let text = format!("{number}.");
            let wide = font.map_or(text.len() as f32 * 0.55, |f| crate::fonts::width(f, &text)) * size;
            let family = font.map(|f| format!(r#" font-family="'{}'" font-weight="{}""#, escape(&f.family), f.weight)).unwrap_or_default();
            // Up against the text, so that 9 and 10 end at the same place.
            let _ = write!(out, r#"<text x="{}" y="{}" font-size="{}"{family} fill="{color}">{text}</text>"#, n(x - wide - size * 0.35), n(y), n(size));
        }
        Mark::Todo(done) => {
            let side = size * 0.82;
            let (left, top) = (x - size * 1.22, middle - side / 2.0);
            let fill = if *done { color.to_string() } else { "none".into() };
            let _ = write!(out, r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{}" fill="{fill}" stroke="{color}" stroke-width="{}"/>"#, n(left), n(top), n(side), n(side), n(size * 0.16), n(size * 0.08));
            if *done {
                let white = crate::scene::tone::best(color, &[crate::scene::tone::WHITE, crate::scene::tone::BLACK]);
                let _ = write!(out, r#"<path d="M{} {}L{} {}L{} {}" fill="none" stroke="{white}" stroke-width="{}" stroke-linecap="round" stroke-linejoin="round"/>"#, n(left + side * 0.24), n(top + side * 0.52), n(left + side * 0.43), n(top + side * 0.7), n(left + side * 0.77), n(top + side * 0.32), n(size * 0.1));
            }
        }
    }
}

fn letters(out: &mut String, w: &Words, line: &crate::scene::shape::Line) {
    let (size, y) = (w.size, line.y);
    for p in &line.pieces {
        if let Some(c) = p.mark {
            let _ = write!(out, r#"<rect x="{}" y="{}" width="{}" height="{}" fill="{c}"/>"#, n(p.x), n(y - size * 0.95), n(p.w), n(size * 1.25));
        }
    }
    let slanted = line.pieces.iter().any(|p| p.italic);
    // A line in one color and font is one element; the pieces of others each say where they start.
    let open = |out: &mut String, extra: &str| {
        let _ = write!(out, r#"<text xml:space="preserve" font-size="{}"{extra}>"#, n(size));
    };
    if !slanted {
        open(out, &format!(r#" y="{}""#, n(y)));
    }
    for p in &line.pieces {
        let font = p.font.map(|f| format!(r#" font-family="'{}'" font-weight="{}""#, escape(&f.family), f.weight)).unwrap_or_default();
        let text = escape(&p.text);
        if slanted {
            // Few fonts of the East have an italic, so all of them are slanted the same way here.
            let lean = if p.italic { format!(r#" transform="matrix(1 0 -0.21 1 {} 0)""#, n(y * 0.21)) } else { String::new() };
            open(out, &format!(r#" x="{}" y="{}" fill="{}"{font}{lean}"#, n(p.x), n(y), p.color));
            let _ = write!(out, "{text}</text>");
        } else {
            let _ = write!(out, r#"<tspan x="{}" fill="{}"{font}>{text}</tspan>"#, n(p.x), p.color);
        }
    }
    if !slanted {
        out.push_str("</text>");
    }
    for p in &line.pieces {
        let thick = (size * 0.06).max(1.0);
        let mut rule = |at: f32, c: Rgb| {
            let _ = write!(out, r#"<rect x="{}" y="{}" width="{}" height="{}" fill="{c}"/>"#, n(p.x), n(at), n(p.w), n(thick));
        };
        if p.under {
            rule(y + size * 0.12, p.color);
        }
        if p.strike {
            rule(y - size * 0.32, p.color);
        }
    }
}
