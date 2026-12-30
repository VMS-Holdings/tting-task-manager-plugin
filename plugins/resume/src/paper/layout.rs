//! From what is written to the rows of the paper. Sizes are in pt; the px of the design are 0.75 of one.
use super::flow::{Item, Row, Sheet, Spot};
use super::font::{self, Fonts};
use super::looks::{Plan, template};
use super::text::{Bit, Line, lines};
use crate::dates;
use crate::doc::{Contact, Doc, Entry, Look, Section, is_cjk, roles};
use crate::rich;
use crate::text::Texts;
use unicode_normalization::UnicodeNormalization;

const PX: f64 = 0.75;
const CM: f64 = 72.0 / 2.54;
const PALE: &str = "#e2e8f0";
const DIM: &str = "#5b6470";
/// Sentences up to this many lines are not parted between pages.
const WHOLE: usize = 5;

const PIN: &str = "M12 2C8 2 5 5 5 9C5 14 12 22 12 22C12 22 19 14 19 9C19 5 16 2 12 2ZM12 6.3C13.5 6.3 14.7 7.5 14.7 9C14.7 10.5 13.5 11.7 12 11.7C10.5 11.7 9.3 10.5 9.3 9C9.3 7.5 10.5 6.3 12 6.3Z";
const MAIL: &str = "M2 5L22 5L22 7.2L12 13.6L2 7.2ZM2 9.6L12 16L22 9.6L22 19L2 19Z";
const PHONE: &str = "M7.5 1.5L16.5 1.5C17.6 1.5 18.5 2.4 18.5 3.5L18.5 20.5C18.5 21.6 17.6 22.5 16.5 22.5L7.5 22.5C6.4 22.5 5.5 21.6 5.5 20.5L5.5 3.5C5.5 2.4 6.4 1.5 7.5 1.5ZM7.5 4.5L16.5 4.5L16.5 17.5L7.5 17.5ZM10.8 19.2L13.2 19.2L13.2 20.8L10.8 20.8Z";
const PERSON: &str = "M12 3C14.5 3 16.5 5 16.5 7.5C16.5 10 14.5 12 12 12C9.5 12 7.5 10 7.5 7.5C7.5 5 9.5 3 12 3ZM3.5 21C3.5 16.5 7.5 13.8 12 13.8C16.5 13.8 20.5 16.5 20.5 21Z";
const WINDOW: &str = "M2 4L22 4L22 20L2 20ZM4 9L20 9L20 18L4 18ZM4.2 5.8L6 5.8L6 7.2L4.2 7.2ZM7.4 5.8L9.2 5.8L9.2 7.2L7.4 7.2Z";

/// Which field a word belongs to.
#[derive(Clone)]
struct Tag {
    part: String,
    field: String,
    n: Option<usize>,
}

struct Lay<'a> {
    doc: &'a Doc,
    texts: &'a Texts,
    look: &'a Look,
    lang: &'a str,
    plan: Plan,
    fonts: Fonts,
    base: usize,
    tags: Vec<Tag>,
    missing: Vec<char>,
    left: f64,
    width: f64,
}

/// How a paragraph stands.
struct Para {
    x: f64,
    w: f64,
    size: f64,
    line: f64,
    align: &'static str,
    /// Room above its first line.
    before: f64,
    /// Its spots are as wide as the column, for long text.
    wide: bool,
}

pub fn sheet(doc: &Doc) -> Sheet {
    let (w, h) = if doc.look.paper == "letter" { (612.0, 792.0) } else { (21.0 * CM, 29.7 * CM) };
    let stamp = if template(&doc.look.template).plan == Plan::Stripe { vec![Item::Rect { x: 0.0, y: 0.0, w, h: 12.0 * PX, color: doc.look.accent.clone() }] } else { vec![] };
    Sheet { w, h, top: 1.3 * CM, side: 1.4 * CM, stamp }
}

fn luminance(hex: &str) -> f64 {
    let n = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
    let part = |shift: u32| {
        let v = f64::from((n >> shift) & 255) / 255.0;
        if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0)
}

/// White on a band, unless the band is too bright for it.
pub fn on_band(accent: &str) -> &'static str {
    if 1.05 / (luminance(accent) + 0.05) < 3.0 { "#000000" } else { "#ffffff" }
}

fn nfc(s: &str) -> String {
    s.trim().nfc().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

/// A web address as it is read: without the scheme, `www.` and the last slash.
pub fn short_url(url: &str) -> String {
    let u = url.trim();
    let low = u.to_ascii_lowercase();
    let cut = ["https://", "http://"].iter().find(|p| low.starts_with(**p)).map_or(0, |p| p.len());
    let u = &u[cut..];
    let u = if u.to_ascii_lowercase().starts_with("www.") { &u[4..] } else { u };
    u.trim_end_matches('/').to_string()
}

pub fn full_url(url: &str) -> Option<String> {
    let u = url.trim();
    if u.is_empty() {
        return None;
    }
    rich::link(u).or_else(|| if u.contains(':') && !u.contains('.') { None } else { rich::link(&format!("https://{u}")) })
}

impl<'a> Lay<'a> {
    fn say(&self, key: &str, v: &str) -> String {
        self.texts.t(self.lang, &format!("paper.{key}"), &[("v", v.to_string())])
    }

    fn tag(&mut self, part: &str, field: &str, n: Option<usize>) -> Option<usize> {
        self.tags.push(Tag { part: part.into(), field: field.into(), n });
        Some(self.tags.len() - 1)
    }

    fn body(&self) -> f64 {
        0.85 * self.look.size
    }

    fn ink(&self) -> String {
        self.look.ink.clone()
    }

    fn bit(&mut self, text: &str, part: &str, field: &str, bold: bool) -> Bit {
        Bit { text: nfc(text), bold, color: self.ink(), tag: self.tag(part, field, None), ..Bit::default() }
    }

    fn glue(&self, text: &str, bold: bool) -> Bit {
        Bit { text: text.into(), bold, color: self.ink(), ..Bit::default() }
    }

    fn rich(&mut self, html: &str, part: &str, field: &str, n: Option<usize>) -> Vec<Bit> {
        let tag = self.tag(part, field, n);
        let ink = self.ink();
        rich::parse(html)
            .into_iter()
            .map(|s| Bit { text: s.text, bold: s.bold, italic: s.italic, under: s.under || s.href.is_some(), href: s.href, color: ink.clone(), tag })
            .collect()
    }

    /// Places one line. Gives its things and the spots of its tagged words, from the top of the line.
    fn place(&self, l: &Line, bits: &[Bit], p: &Para) -> (Vec<Item>, Vec<Spot>) {
        let h = p.size * p.line;
        let base = h / 2.0 + 0.345 * p.size;
        let x0 = match p.align {
            "center" => p.x + (p.w - l.w) / 2.0,
            "right" => p.x + p.w - l.w,
            _ => p.x,
        };
        let (mut items, mut spots): (Vec<Item>, Vec<Spot>) = (vec![], vec![]);
        for r in &l.runs {
            let b = &bits[r.bit];
            let x = x0 + r.x;
            items.push(Item::Text { t: r.text.clone(), x, y: base, size: p.size, face: r.face, color: b.color.clone(), skew: r.skew });
            if b.under {
                items.push(Item::Rect { x, y: base + 0.11 * p.size, w: r.w, h: 0.055 * p.size, color: b.color.clone() });
            }
            if let Some(url) = &b.href {
                items.push(Item::Link { x, y: 0.0, w: r.w, h, url: url.clone() });
            }
            let Some(t) = b.tag.map(|t| &self.tags[t]) else { continue };
            match spots.iter_mut().find(|s| s.part == t.part && s.field == t.field && s.n == t.n) {
                Some(s) => s.w = x + r.w - s.x,
                None => spots.push(Spot {
                    page: 0,
                    x,
                    y: 0.0,
                    w: r.w,
                    h,
                    part: t.part.clone(),
                    field: t.field.clone(),
                    n: t.n,
                    size: p.size,
                    face: r.face,
                    color: b.color.clone(),
                    align: p.align,
                }),
            }
        }
        if p.wide {
            for s in &mut spots {
                (s.x, s.w) = (p.x, p.w);
            }
        }
        (items, spots)
    }

    fn para(&mut self, bits: &[Bit], p: &Para) -> Vec<Row> {
        let ls = lines(&mut self.fonts, bits, self.base, p.size, p.w, &mut self.missing);
        let n = ls.len();
        ls.iter()
            .enumerate()
            .map(|(k, l)| {
                let (items, spots) = self.place(l, bits, p);
                let glued = if n <= WHOLE { k + 1 < n } else { k == 0 || k + 2 == n };
                Row { before: if k == 0 { p.before } else { 0.0 }, h: p.size * p.line, items, spots, keep: glued, ..Row::default() }
            })
            .collect()
    }

    /// Two things on one line: what is on the left is parted where it would run into the right.
    fn sides(&mut self, left: &[Bit], right: &[Bit], p: &Para) -> Vec<Row> {
        if right.iter().all(|b| b.text.is_empty()) {
            return self.para(left, p);
        }
        let gap = p.size;
        let wide = |me: &mut Self, bits: &[Bit]| lines(&mut me.fonts, bits, me.base, p.size, f64::MAX, &mut vec![]).first().map_or(0.0, |l| l.w);
        let (lw, rw) = (wide(self, left), wide(self, right));
        let r_room = if lw + gap + rw <= p.w { rw } else { rw.min(p.w * 0.5) };
        let l_room = if lw == 0.0 { 0.0 } else { p.w - r_room - gap };
        let mut rows = if lw == 0.0 { vec![] } else { self.para(left, &Para { w: l_room, ..*p }) };
        let r_room = if lw == 0.0 { p.w } else { r_room + 0.01 };
        let rs = self.para(right, &Para { x: p.x + p.w - r_room, w: r_room, align: "right", ..*p });
        for (k, r) in rs.into_iter().enumerate() {
            match rows.get_mut(k) {
                Some(row) => {
                    row.items.extend(r.items);
                    row.spots.extend(r.spots);
                    row.keep |= r.keep;
                }
                None => rows.push(r),
            }
        }
        rows
    }

    fn joined(&self, parts: Vec<Vec<Bit>>, with: &str, bold: bool) -> Vec<Bit> {
        let mut out: Vec<Bit> = vec![];
        for p in parts.into_iter().filter(|p| p.iter().any(|b| !b.text.is_empty())) {
            if !out.is_empty() {
                out.push(self.glue(with, bold));
            }
            out.extend(p);
        }
        out
    }

    // ---------- the head ----------
    fn head(&mut self) -> Vec<Row> {
        let c = &self.doc.contact;
        let middle = matches!(self.plan, Plan::TwoLines | Plan::OneLine | Plan::Center | Plan::Academic) && !self.look.photo;
        let align = if middle { "center" } else { "left" };
        let photo = (90.0 * PX, 108.0 * PX);
        let (x, w) = if self.look.photo { (self.left + photo.0 + 15.0, self.width - photo.0 - 15.0) } else { (self.left, self.width) };
        let size = self.look.size;
        let mut rows = vec![];
        if !c.name.trim().is_empty() {
            let name = if self.plan == Plan::Columns { c.name.to_uppercase() } else { c.name.clone() };
            let mut b = self.bit(&name, "contact", "name", true);
            b.color = self.look.accent.clone();
            let grow = if self.plan == Plan::Stripe { 2.1 } else { 1.65 };
            rows.extend(self.para(&[b], &Para { x, w, size: grow * size, line: 1.35, align, before: 0.0, wide: false }));
        }
        if matches!(self.plan, Plan::Stripe | Plan::Columns) && !c.title.trim().is_empty() {
            let b = self.bit(&c.title, "contact", "title", true);
            rows.extend(self.para(&[b], &Para { x, w, size, line: 1.4, align, before: 0.0, wide: false }));
        }
        rows.extend(self.reach(c, x, w, align));
        if self.look.photo {
            let used: f64 = rows.iter().map(|r| r.h + r.before).sum();
            let photo_at = |y: f64| Item::Photo { x: self.left, y, w: photo.0, h: photo.1 };
            let push = (photo.1 - used).max(0.0);
            match rows.first_mut() {
                Some(first) => {
                    first.h += push;
                    first.items.iter_mut().for_each(|i| i.down(push));
                    first.spots.iter_mut().for_each(|s| s.y += push);
                    first.items.push(photo_at(0.0));
                }
                None => rows.push(Row { h: photo.1, items: vec![photo_at(0.0)], ..Row::default() }),
            }
        }
        for r in &mut rows {
            r.keep = true;
        }
        rows
    }

    /// Where the person can be reached. An item goes to the next line whole.
    fn reach(&mut self, c: &Contact, x: f64, w: f64, align: &'static str) -> Vec<Row> {
        let size = 0.75 * self.look.size;
        let mut all: Vec<(&'static str, Vec<Bit>)> = vec![];
        let shown = |v: &str, hide: bool| if hide { String::new() } else { v.to_string() };
        let (country, state, city) = (shown(&c.country, c.hide_country), shown(&c.state, c.hide_state), shown(&c.city, c.hide_city));
        let (order, with) = if is_cjk(self.lang) {
            ([("country", country), ("state", state), ("city", city)], " ")
        } else {
            ([("city", city), ("state", state), ("country", country)], ", ")
        };
        let place = order.map(|(f, v)| vec![self.bit(&v, "contact", f, false)]).to_vec();
        all.push((PIN, self.joined(place, with, false)));
        let mut linked = |icon: &'static str, field: &str, text: String, url: Option<String>| {
            let b = Bit { href: url, ..self.bit(&text, "contact", field, false) };
            all.push((icon, vec![b]));
        };
        let mail = c.email.trim();
        linked(MAIL, "email", mail.into(), mail.contains('@').then(|| rich::link(&format!("mailto:{mail}"))).flatten());
        linked(PHONE, "phone", c.phone.clone(), None);
        let me = c.linkedin.trim();
        linked(PERSON, "linkedin", if me.is_empty() { String::new() } else { format!("in/{me}") }, rich::link(&format!("https://www.linkedin.com/in/{me}")));
        linked(WINDOW, "website", short_url(&c.website), full_url(&c.website));
        all.retain(|(_, bits)| bits.iter().any(|b| !b.text.is_empty()));

        let (icon, near) = (0.9 * size, 0.3 * size);
        let lead = if self.look.icons { icon + near } else { 0.0 };
        let between = if self.look.icons { 0.9 * size } else { 0.0 };
        let dot = [self.glue(" • ", false)];
        let dot_w = lines(&mut self.fonts, &dot, self.base, size, w, &mut vec![]).first().map_or(0.0, |l| l.w) + 0.25 * size;
        // Lines of `(item, where it begins)`, and how much of each line is taken.
        type Placed = (Line, usize, f64);
        let mut packs: Vec<(Vec<Placed>, f64)> = vec![];
        for (n, (_, bits)) in all.iter().enumerate() {
            for (k, l) in lines(&mut self.fonts, bits, self.base, size, w - lead, &mut self.missing).into_iter().enumerate() {
                let (lw, sep) = (l.w + lead, if self.look.icons { between } else { dot_w });
                match packs.last_mut() {
                    Some((items, used)) if k == 0 && *used + sep + lw <= w => {
                        items.push((l, n, *used + sep));
                        *used += sep + lw;
                    }
                    _ => packs.push((vec![(l, n, 0.0)], lw)),
                }
            }
        }
        let line = 1.5;
        let mut rows = vec![];
        for (k, (items, used)) in packs.into_iter().enumerate() {
            let x0 = if align == "center" { x + (w - used) / 2.0 } else { x };
            let mut row = Row { before: if k == 0 { 0.2 * size } else { 0.0 }, h: size * line, ..Row::default() };
            for (l, n, at) in items {
                let p = Para { x: x0 + at + lead, w: l.w, size, line, align: "left", before: 0.0, wide: false };
                let (mut i, s) = self.place(&l, &all[n].1, &p);
                let base = size * line / 2.0;
                if self.look.icons {
                    row.items.push(Item::Shape { x: x0 + at, y: base - icon / 2.0, size: icon, color: self.ink(), d: all[n].0 });
                } else if at > 0.0 {
                    let dl = lines(&mut self.fonts, &dot, self.base, size, w, &mut vec![]);
                    if let Some(d) = dl.first() {
                        i.extend(self.place(d, &dot, &Para { x: x0 + at - dot_w, w: d.w, ..p }).0);
                    }
                }
                row.items.extend(i);
                row.spots.extend(s);
            }
            rows.push(row);
        }
        rows
    }

    // ---------- sections ----------
    fn title(&mut self, s: &Section) -> Vec<Row> {
        let size = 1.15 * self.look.size;
        let mut text = if s.title.trim().is_empty() { self.say(&s.kind, "") } else { s.title.clone() };
        if !is_cjk(self.lang) {
            text = text.to_uppercase();
        }
        let mut b = self.bit(&text, &s.kind, "title", true);
        b.color = self.look.accent.clone();
        let middle = matches!(self.plan, Plan::Center | Plan::Academic);
        let mut p = Para { x: self.left, w: self.width, size, line: 1.35, align: if middle { "center" } else { "left" }, before: 0.0, wide: false };
        let band = matches!(self.plan, Plan::Band | Plan::BandOneLine);
        if band {
            b.color = on_band(&self.look.accent).into();
            (p.x, p.w) = (p.x + 4.5, p.w - 9.0);
        }
        let mut rows = self.para(&[b], &p);
        let (left, width, accent) = (self.left, self.width, self.look.accent.clone());
        if band {
            for r in &mut rows {
                r.items.insert(0, Item::Rect { x: left, y: 0.0, w: width, h: r.h, color: accent.clone() });
            }
        }
        let lined = matches!(self.plan, Plan::TwoLines | Plan::OneLine | Plan::Academic | Plan::Columns | Plan::Stripe);
        if let Some(last) = rows.last_mut() {
            if lined {
                last.items.push(Item::Rect { x: left, y: last.h - 0.75, w: width, h: 0.75, color: accent });
            }
            last.h += if lined || band { 3.0 } else { 0.75 };
        }
        for r in &mut rows {
            r.keep = true;
        }
        rows
    }

    fn sentences(&mut self, e: &Entry, part: &str, x: f64, w: f64) -> Vec<Row> {
        let (size, line) = (self.body(), self.look.line);
        let dent = 0.95 * size;
        let mut rows = vec![];
        for (n, did) in e.did.iter().enumerate() {
            let bits = self.rich(did, part, "did", Some(n));
            if bits.iter().all(|b| b.text.trim().is_empty()) {
                continue;
            }
            let mut mine = self.para(&bits, &Para { x: x + dent, w: w - dent, size, line, align: "left", before: 0.0, wide: true });
            let dot = [self.glue("•", false)];
            let l = lines(&mut self.fonts, &dot, self.base, size, dent, &mut vec![]);
            if let (Some(l), Some(first)) = (l.first(), mine.first_mut()) {
                let (i, _) = self.place(l, &dot, &Para { x: x + 0.12 * size, w: dent, size, line, align: "left", before: 0.0, wide: false });
                first.items.splice(0..0, i);
            }
            rows.extend(mine);
        }
        rows
    }

    fn when(&mut self, kind: &str, e: &Entry, part: &str, bold: bool) -> Vec<Bit> {
        let [_, _, start, end, _] = roles(kind);
        let text = if end.is_empty() { dates::shown(e.get(start), self.lang) } else { dates::range(e.get(start), e.get(end), self.lang) };
        vec![self.bit(&text, part, if end.is_empty() { "year" } else { "dates" }, bold)]
    }

    fn at(&mut self, kind: &str, e: &Entry, part: &str, bold: bool) -> Vec<Bit> {
        let field = roles(kind)[4];
        if field == "url" {
            let b = self.bit(&short_url(e.get("url")), part, "url", bold);
            return vec![Bit { href: full_url(e.get("url")), ..b }];
        }
        vec![self.bit(e.get(field), part, field, bold)]
    }

    /// The small lines under the first ones.
    fn under(&mut self, kind: &str, e: &Entry, part: &str, x: f64, w: f64) -> Vec<Row> {
        let (size, line) = (self.body(), self.look.line);
        let p = Para { x, w, size, line, align: "left", before: 0.0, wide: false };
        let small: Vec<Vec<Bit>> = match kind {
            "education" => [("minor", "minor"), ("gpa", "gpa")]
                .map(|(f, key)| {
                    let v = e.get(f);
                    vec![if v.is_empty() { Bit::default() } else { self.bit(&self.say(key, v), part, f, false) }]
                })
                .into(),
            "coursework" => vec![vec![self.bit(e.get("skill"), part, "skill", false)]],
            "references" => {
                let relation = e.get("relation").to_string();
                let relation = if matches!(relation.as_str(), "personal" | "work") { self.say(&relation, "") } else { relation };
                let mail = e.get("email");
                vec![
                    vec![self.bit(e.get("title"), part, "title", false)],
                    vec![Bit { tag: None, ..self.bit(&relation, part, "relation", false) }],
                    vec![Bit { href: mail.contains('@').then(|| rich::link(&format!("mailto:{mail}"))).flatten(), ..self.bit(mail, part, "email", false) }],
                    vec![self.bit(e.get("phone"), part, "phone", false)],
                ]
            }
            _ => vec![],
        };
        let bits = self.joined(small, " • ", false);
        if bits.is_empty() { vec![] } else { self.para(&bits, &p) }
    }

    fn intro(&mut self, e: &Entry, part: &str, x: f64, w: f64) -> Vec<Row> {
        if !e.about_on || e.get("about").is_empty() {
            return vec![];
        }
        let b = Bit { italic: true, ..self.bit(e.get("about"), part, "about", false) };
        self.para(&[b], &Para { x, w, size: self.body(), line: self.look.line, align: "left", before: 0.0, wide: true })
    }

    /// `tied`: in a row of promotions. Then the company stands only above the first one.
    fn entry(&mut self, kind: &str, e: &Entry, part: &str, x: f64, w: f64, tied: bool) -> Vec<Row> {
        let [front, back, ..] = roles(kind);
        let (size, body, line) = (self.look.size, self.body(), self.look.line);
        let big = Para { x, w, size, line: 1.35, align: "left", before: 0.0, wide: false };
        let small = Para { x, w, size: body, line, align: "left", before: 0.0, wide: false };
        let mut f = vec![self.bit(e.get(front), part, front, true)];
        let mut b = if tied { vec![] } else { vec![self.bit(e.get(back), part, back, true)] };
        let empty = |v: &[Bit]| v.iter().all(|b| b.text.is_empty());
        if empty(&f) && !empty(&b) {
            std::mem::swap(&mut f, &mut b);
        }
        let when = self.when(kind, e, part, true);
        let place = self.at(kind, e, part, true);
        let mut rows = match self.plan {
            Plan::OneLine | Plan::Stripe | Plan::BandOneLine => {
                let bits = self.joined(vec![f, b, place, when], " | ", true);
                self.para(&bits, &big)
            }
            Plan::Left => {
                for x in &mut f {
                    x.color = self.look.accent.clone();
                }
                let bits = self.joined(vec![f, b], " | ", true);
                let mut rows = self.para(&bits, &big);
                let mut dim = self.joined(vec![when, place], ", ", false);
                for d in &mut dim {
                    (d.color, d.bold) = (DIM.into(), false);
                }
                if !empty(&dim) {
                    rows.extend(self.para(&dim, &small));
                }
                rows
            }
            Plan::Center | Plan::Academic if !empty(&f) && !empty(&b) => {
                let mut rows = self.sides(&b, &place, &big);
                rows.extend(self.sides(&f, &when, &small));
                rows
            }
            Plan::Columns => return self.columns(kind, e, part, x, w, (f, b, when, place)),
            _ => {
                let right = self.joined(vec![when, place], ", ", true);
                if empty(&b) {
                    // The smaller right side stands on the line of the larger left one.
                    self.sides(&f, &right, &big)
                } else {
                    let mut rows = self.para(&f, &big);
                    rows.extend(self.sides(&b, &right, &small));
                    rows
                }
            }
        };
        if !tied {
            rows.extend(self.intro(e, part, x, w));
        }
        rows.extend(self.under(kind, e, part, x, w));
        for r in &mut rows {
            r.keep = true;
        }
        rows.extend(self.sentences(e, part, x, w));
        rows
    }

    #[allow(clippy::type_complexity)]
    fn columns(&mut self, kind: &str, e: &Entry, part: &str, x: f64, w: f64, (f, b, when, place): (Vec<Bit>, Vec<Bit>, Vec<Bit>, Vec<Bit>)) -> Vec<Row> {
        let (size, body, line) = (self.look.size, self.body(), self.look.line);
        let side = 0.25 * w - 9.0;
        let (rx, rw) = (x + 0.25 * w, 0.75 * w);
        let mut left = self.para(&f, &Para { x, w: side, size, line: 1.35, align: "left", before: 0.0, wide: false });
        let mut dim = when;
        for d in &mut dim {
            (d.color, d.bold) = (DIM.into(), false);
        }
        left.extend(self.para(&dim, &Para { x, w: side, size: body, line, align: "left", before: 0.0, wide: false }));
        let mut place = place;
        for p in &mut place {
            p.bold = false;
        }
        let head = self.joined(vec![b, place], ", ", false);
        let mut rows = self.para(&head, &Para { x: rx, w: rw, size, line: 1.35, align: "left", before: 0.0, wide: false });
        rows.extend(self.intro(e, part, rx, rw));
        rows.extend(self.under(kind, e, part, rx, rw));
        for r in &mut rows {
            r.keep = true;
        }
        rows.extend(self.sentences(e, part, rx, rw));
        // The whole left column hangs from the first row, so it is read before the right one.
        let tall: f64 = left.iter().map(|r| r.h).sum();
        let mut have = 0.0;
        for r in &mut rows {
            if have >= tall {
                break;
            }
            have += r.h;
            r.keep = have < tall || r.keep;
        }
        if rows.is_empty() {
            rows.push(Row::default());
        }
        if have < tall
            && let Some(last) = rows.last_mut()
        {
            last.h += tall - have;
            last.keep = false;
        }
        let (mut items, mut spots, mut y) = (vec![], vec![], 0.0);
        for mut r in left {
            r.items.iter_mut().for_each(|i| i.down(y));
            r.spots.iter_mut().for_each(|s| s.y += y);
            items.append(&mut r.items);
            spots.append(&mut r.spots);
            y += r.h;
        }
        rows[0].items.splice(0..0, items);
        rows[0].spots.extend(spots);
        rows
    }

    fn section(&mut self, s: &Section) -> Vec<Row> {
        let dent = if self.look.indent { 13.0 * PX } else { 0.0 };
        let (x, w) = (self.left + dent, self.width - dent);
        let (size, line) = (self.body(), self.look.line);
        let mut out: Vec<Row> = vec![];
        if s.kind == "summary" {
            let bits = self.rich(&self.doc.summary.text, "summary", "text", None);
            if bits.iter().any(|b| !b.text.trim().is_empty()) {
                out = self.para(&bits, &Para { x, w, size, line, align: "left", before: 0.0, wide: true });
            }
        }
        let seen: Vec<&Entry> = s.entries.iter().filter(|e| !e.hidden).collect();
        let company = |e: &Entry| nfc(e.get("company")).to_lowercase();
        for (n, e) in seen.iter().enumerate() {
            let part = format!("{}/{}", s.kind, e.id);
            let same = |a: Option<&&Entry>| self.look.promo && s.kind == "experience" && !e.get("company").is_empty() && a.is_some_and(|a| company(a) == company(e));
            let (after, before) = (same(n.checked_sub(1).and_then(|k| seen.get(k))), same(seen.get(n + 1)));
            let mut rows = vec![];
            if s.kind == "skills" {
                let text = nfc(e.get("text"));
                let cut = text.find([':', '：']).map(|at| at + text[at..].chars().next().map_or(1, char::len_utf8));
                let (a, b) = text.split_at(cut.unwrap_or(0));
                let tag = self.tag(&part, "text", None);
                let mk = |t: &str, bold| Bit { text: t.into(), bold, color: self.look.ink.clone(), tag, ..Bit::default() };
                rows = self.para(&[mk(a, true), mk(b, false)], &Para { x, w, size, line, align: "left", before: 0.0, wide: true });
            } else if after || before {
                if !after {
                    let head = [self.bit(e.get("company"), &part, "company", true)];
                    rows = self.para(&head, &Para { x, w, size: self.look.size, line: 1.35, align: "left", before: 0.0, wide: false });
                    rows.extend(self.intro(e, &part, x, w));
                    rows.iter_mut().for_each(|r| r.keep = true);
                }
                let mut mine = self.entry(&s.kind, e, &part, x + 7.5, w - 7.5, true);
                if rows.is_empty()
                    && let Some(r) = mine.first_mut()
                {
                    r.before = 4.5;
                }
                let accent = self.look.accent.clone();
                mine.iter_mut().for_each(|r| r.bar = Some((x + 1.0, accent.clone())));
                rows.extend(mine);
            } else {
                rows = self.entry(&s.kind, e, &part, x, w, false);
            }
            if let Some(last) = rows.last_mut() {
                last.keep = false;
            }
            if let Some(first) = rows.first_mut()
                && !out.is_empty()
                && !after
            {
                first.before = if s.kind == "skills" { 6.75 * PX } else { 11.0 * PX };
            }
            rows.iter_mut().for_each(|r| r.entry = part.clone());
            out.extend(rows);
        }
        if out.is_empty() {
            return out;
        }
        let mut rows = self.title(s);
        rows.extend(out);
        rows.iter_mut().for_each(|r| r.section = s.kind.clone());
        rows
    }
}

pub fn rows(doc: &Doc, texts: &Texts, missing: &mut Vec<char>) -> Vec<Row> {
    let s = sheet(doc);
    let mut l = Lay {
        doc,
        texts,
        look: &doc.look,
        lang: &doc.about.lang,
        plan: template(&doc.look.template).plan,
        fonts: Fonts::new(&doc.about.lang),
        base: font::base(&doc.look.font),
        tags: vec![],
        missing: vec![],
        left: s.side,
        width: s.w - 2.0 * s.side,
    };
    let mut all = l.head();
    let gap = doc.look.gap * doc.look.size + 8.0 * PX;
    for s in doc.sections.iter().filter(|s| s.shown) {
        let mut rows = l.section(s);
        if let Some(first) = rows.first_mut()
            && !all.is_empty()
        {
            first.before = gap;
            if doc.look.rule {
                first.above.push(Item::Rect { x: l.left, y: gap * 0.45, w: l.width, h: 0.75, color: PALE.into() });
            }
        }
        all.extend(rows);
    }
    *missing = l.missing;
    all
}

/// How many lines a sentence of an entry takes.
pub fn count(doc: &Doc, did: &str) -> usize {
    let s = sheet(doc);
    let size = 0.85 * doc.look.size;
    let plan = template(&doc.look.template).plan;
    let width = (s.w - 2.0 * s.side) * if plan == Plan::Columns { 0.75 } else { 1.0 } - 0.95 * size - if doc.look.indent { 13.0 * PX } else { 0.0 };
    let bits: Vec<Bit> = rich::parse(did).into_iter().map(|s| Bit { text: s.text, bold: s.bold, italic: s.italic, ..Bit::default() }).collect();
    lines(&mut Fonts::new(&doc.about.lang), &bits, font::base(&doc.look.font), size, width, &mut vec![]).len()
}
