//! The same resume as a Word file: real headings, lists and tabs, so it can go on being written there.
//! Word breaks the lines itself with fonts of the reader's computer, so they may fall elsewhere than on our paper.
use super::layout::{full_url, sheet, short_url};
use super::looks::{Plan, template};
use crate::dates;
use crate::doc::{Doc, Entry, is_cjk, roles};
use crate::rich::{self, Span};
use crate::text::Texts;
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;

const DIM: &str = "5B6470";
/// Word's lines come out a little taller than ours. Drawn this much tighter, a full page stays one page.
const TIGHT: f64 = 0.95;

fn esc(s: &str) -> String {
    let clean: String = s.chars().filter(|c| !c.is_control()).collect();
    clean.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn fonts(font: &str, lang: &str) -> (&'static str, &'static str) {
    let latin = match font {
        "serif" | "classic" => "Times New Roman",
        "hand" => "Comic Sans MS",
        "typewriter" => "Courier New",
        "mono" => "Consolas",
        _ => "Calibri",
    };
    let serif = matches!(font, "serif" | "classic");
    let east = match (lang, serif) {
        ("ja", true) => "Yu Mincho",
        ("ja", false) => "Yu Gothic",
        ("zh-Hans", true) => "SimSun",
        ("zh-Hans", false) => "Microsoft YaHei",
        (_, true) => "바탕",
        (_, false) => "맑은 고딕",
    };
    (latin, east)
}

/// Words in one look.
#[derive(Clone)]
struct Bit {
    span: Span,
    color: String,
    size: f64,
}

#[derive(Clone, Default)]
struct Para {
    style: &'static str,
    bits: Vec<Bit>,
    /// After a tab that ends at the right edge.
    right: Vec<Bit>,
    center: bool,
    list: bool,
    keep: bool,
    before: f64,
    /// Line height in pt.
    line: f64,
    indent: f64,
    /// `(side, color, space)`
    borders: Vec<(&'static str, String, u32)>,
    shade: Option<String>,
}

struct Word<'a> {
    doc: &'a Doc,
    texts: &'a Texts,
    links: Vec<String>,
    accent: String,
    ink: String,
    size: f64,
    plan: Plan,
    width: f64,
}

fn twips(pt: f64) -> i64 {
    (pt * 20.0).round() as i64
}

fn color(hex: &str) -> String {
    hex.trim_start_matches('#').to_uppercase()
}

impl Word<'_> {
    fn say(&self, key: &str, v: &str) -> String {
        self.texts.t(&self.doc.about.lang, &format!("paper.{key}"), &[("v", v.to_string())])
    }

    fn bit(&self, text: &str, size: f64, bold: bool) -> Vec<Bit> {
        let text = text.trim();
        if text.is_empty() { vec![] } else { vec![Bit { span: Span { bold, ..Span::plain(text) }, color: self.ink.clone(), size }] }
    }

    fn rich(&self, html: &str, size: f64) -> Vec<Bit> {
        rich::parse(html).into_iter().map(|s| Bit { span: Span { under: s.under || s.href.is_some(), ..s }, color: self.ink.clone(), size }).collect()
    }

    fn join(&self, parts: Vec<Vec<Bit>>, with: &str) -> Vec<Bit> {
        let mut out: Vec<Bit> = vec![];
        for p in parts.into_iter().filter(|p| !p.is_empty()) {
            if let Some(last) = out.last() {
                let glue = Bit { span: Span { bold: last.span.bold, ..Span::plain(with) }, ..last.clone() };
                out.push(glue);
            }
            out.extend(p);
        }
        out
    }

    fn run(&mut self, b: &Bit) -> String {
        let s = &b.span;
        let on = |yes: bool, tag: &str| if yes { format!("<w:{tag}/>") } else { String::new() };
        let look = format!(
            "<w:rPr>{}{}{}<w:color w:val=\"{}\"/><w:sz w:val=\"{2}\"/><w:szCs w:val=\"{2}\"/></w:rPr>",
            on(s.bold, "b") + &on(s.bold, "bCs"),
            on(s.italic, "i"),
            (b.size * 2.0).round() as i64,
            b.color,
        );
        let look = if s.under { look.replace("</w:rPr>", "<w:u w:val=\"single\"/></w:rPr>") } else { look };
        let run = format!("<w:r>{look}<w:t xml:space=\"preserve\">{}</w:t></w:r>", esc(&s.text));
        match &s.href {
            Some(url) => {
                self.links.push(url.clone());
                format!("<w:hyperlink r:id=\"link{}\">{run}</w:hyperlink>", self.links.len())
            }
            None => run,
        }
    }

    fn para(&mut self, p: &Para) -> String {
        let mut look = String::new();
        if !p.style.is_empty() {
            look += &format!("<w:pStyle w:val=\"{}\"/>", p.style);
        }
        if p.keep {
            look += "<w:keepNext/>";
        }
        if p.list {
            look += "<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr>";
        }
        if !p.borders.is_empty() {
            let mut b = p.borders.clone();
            b.sort_by_key(|(side, ..)| ["top", "left", "bottom"].iter().position(|s| s == side));
            let lines: String = b.iter().map(|(side, color, space)| format!("<w:{side} w:val=\"single\" w:sz=\"6\" w:space=\"{space}\" w:color=\"{color}\"/>")).collect();
            look += &format!("<w:pBdr>{lines}</w:pBdr>");
        }
        if let Some(c) = &p.shade {
            look += &format!("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{c}\"/>");
        }
        if !p.right.is_empty() {
            look += &format!("<w:tabs><w:tab w:val=\"right\" w:pos=\"{}\"/></w:tabs>", twips(self.width));
        }
        look += &format!("<w:spacing w:before=\"{}\" w:after=\"0\" w:line=\"{}\" w:lineRule=\"atLeast\"/>", twips(p.before * TIGHT), twips(p.line * TIGHT));
        if p.list {
            look += &format!("<w:ind w:left=\"{}\" w:hanging=\"{}\"/>", twips(p.indent + 9.0), twips(9.0));
        } else if p.indent > 0.0 {
            look += &format!("<w:ind w:left=\"{}\"/>", twips(p.indent));
        }
        if p.center {
            look += "<w:jc w:val=\"center\"/>";
        }
        let left: String = p.bits.iter().map(|b| self.run(b)).collect();
        let right: String = if p.right.is_empty() { String::new() } else { format!("<w:r><w:tab/></w:r>{}", p.right.iter().map(|b| self.run(b)).collect::<String>()) };
        format!("<w:p><w:pPr>{look}</w:pPr>{left}{right}</w:p>")
    }

    /// Cells side by side without lines around them.
    fn table(&self, cells: &[(f64, String)], stand: &str) -> String {
        let grid: String = cells.iter().map(|(w, _)| format!("<w:gridCol w:w=\"{}\"/>", twips(*w))).collect();
        let row: String = cells
            .iter()
            .map(|(w, inside)| {
                let inside = if inside.is_empty() { "<w:p/>" } else { inside };
                format!("<w:tc><w:tcPr><w:tcW w:w=\"{}\" w:type=\"dxa\"/><w:vAlign w:val=\"{stand}\"/></w:tcPr>{inside}</w:tc>", twips(*w))
            })
            .collect();
        format!(
            "<w:tbl><w:tblPr><w:tblW w:w=\"{}\" w:type=\"dxa\"/><w:tblLayout w:type=\"fixed\"/><w:tblCellMar><w:left w:w=\"0\" w:type=\"dxa\"/><w:right w:w=\"120\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr><w:tblGrid>{grid}</w:tblGrid><w:tr>{row}</w:tr></w:tbl>",
            twips(self.width)
        )
    }

    fn head(&mut self) -> String {
        let c = &self.doc.contact;
        let center = matches!(self.plan, Plan::TwoLines | Plan::OneLine | Plan::Center | Plan::Academic) && !self.doc.look.photo;
        let mut out = String::new();
        let name = if self.plan == Plan::Columns { c.name.to_uppercase() } else { c.name.clone() };
        let big = if self.plan == Plan::Stripe { 2.1 } else { 1.65 } * self.size;
        let mut bits = self.bit(&name, big, true);
        bits.iter_mut().for_each(|b| b.color = self.accent.clone());
        if !bits.is_empty() {
            out += &self.para(&Para { style: "Title", bits, center, line: big * 1.35, ..Para::default() });
        }
        if matches!(self.plan, Plan::Stripe | Plan::Columns) {
            let bits = self.bit(&c.title, self.size, true);
            if !bits.is_empty() {
                out += &self.para(&Para { bits, line: self.size * 1.4, ..Para::default() });
            }
        }
        let small = 0.75 * self.size;
        let shown = |v: &str, hide: bool| if hide { String::new() } else { v.trim().to_string() };
        let mut place = vec![shown(&c.city, c.hide_city), shown(&c.state, c.hide_state), shown(&c.country, c.hide_country)];
        let cjk = is_cjk(&self.doc.about.lang);
        if cjk {
            place.reverse();
        }
        place.retain(|p| !p.is_empty());
        let link = |bits: Vec<Bit>, url: Option<String>| bits.into_iter().map(|b| Bit { span: Span { href: url.clone(), ..b.span }, ..b }).collect::<Vec<_>>();
        let me = c.linkedin.trim();
        let mail = c.email.trim();
        let parts = vec![
            self.bit(&place.join(if cjk { " " } else { ", " }), small, false),
            link(self.bit(mail, small, false), if mail.contains('@') { rich::link(&format!("mailto:{mail}")) } else { None }),
            self.bit(&c.phone, small, false),
            link(self.bit(&if me.is_empty() { String::new() } else { format!("in/{me}") }, small, false), rich::link(&format!("https://www.linkedin.com/in/{me}"))),
            link(self.bit(&short_url(&c.website), small, false), full_url(&c.website)),
        ];
        let bits = self.join(parts, " • ");
        if !bits.is_empty() {
            out += &self.para(&Para { bits, center, line: small * 1.5, ..Para::default() });
        }
        out
    }

    fn under(&mut self, kind: &str, e: &Entry, indent: f64) -> String {
        let body = 0.85 * self.size;
        let line = body * self.doc.look.line;
        let part = |f: &str| e.get(f).to_string();
        let parts: Vec<String> = match kind {
            "education" => ["minor", "gpa"].map(|f| if part(f).is_empty() { String::new() } else { self.say(f, &part(f)) }).into(),
            "coursework" => vec![part("skill")],
            "references" => {
                let relation = part("relation");
                let relation = if matches!(relation.as_str(), "personal" | "work") { self.say(&relation, "") } else { relation };
                vec![part("title"), relation, part("email"), part("phone")]
            }
            _ => vec![],
        };
        let bits = self.join(parts.iter().map(|p| self.bit(p, body, false)).collect(), " • ");
        if bits.is_empty() { String::new() } else { self.para(&Para { bits, line, indent, keep: true, ..Para::default() }) }
    }

    fn entry(&mut self, kind: &str, e: &Entry, indent: f64, first: bool, tied: Option<bool>) -> String {
        let [front, back, start, end, place] = roles(kind);
        let (size, body) = (self.size, 0.85 * self.size);
        let line = body * self.doc.look.line;
        let bar = if tied.is_some() { vec![("left", self.accent.clone(), 6)] } else { vec![] };
        let indent = if tied.is_some() { indent + 7.5 } else { indent };
        let before = if first { 0.0 } else { 8.25 };
        let when = if end.is_empty() { dates::shown(e.get(start), &self.doc.about.lang) } else { dates::range(e.get(start), e.get(end), &self.doc.about.lang) };
        let at = if place == "url" { short_url(e.get("url")) } else { e.get(place).to_string() };
        let (mut f, mut b) = (e.get(front).to_string(), if tied == Some(false) || tied.is_none() { e.get(back).to_string() } else { String::new() });
        let mut out = String::new();
        if tied == Some(false) {
            let bits = self.bit(&b, size, true);
            out += &self.para(&Para { bits, line: size * 1.35, indent: indent - 7.5, before, keep: true, ..Para::default() });
            b.clear();
        }
        if f.is_empty() {
            std::mem::swap(&mut f, &mut b);
        }
        let about = if e.about_on && tied != Some(true) { e.get("about").to_string() } else { String::new() };
        let head = |me: &mut Self, bits: Vec<Bit>, right: Vec<Bit>, big: bool, before: f64| {
            let line = if big { size * 1.35 } else { line };
            me.para(&Para { bits, right, line, indent, before, keep: true, borders: bar.clone(), ..Para::default() })
        };
        let before = if out.is_empty() { before } else { 0.0 };
        match self.plan {
            Plan::OneLine | Plan::Stripe | Plan::BandOneLine => {
                let bits = self.join([f, b, at, when].iter().map(|p| self.bit(p, size, true)).collect(), " | ");
                out += &head(self, bits, vec![], true, before);
            }
            Plan::Left => {
                let mut fb = self.bit(&f, size, true);
                fb.iter_mut().for_each(|x| x.color = self.accent.clone());
                let bits = self.join(vec![fb, self.bit(&b, size, true)], " | ");
                out += &head(self, bits, vec![], true, before);
                let mut dim = self.join(vec![self.bit(&when, body, false), self.bit(&at, body, false)], ", ");
                dim.iter_mut().for_each(|x| x.color = DIM.into());
                if !dim.is_empty() {
                    out += &head(self, dim, vec![], false, 0.0);
                }
            }
            Plan::Columns => {
                let side = 0.25 * self.width;
                let mut left = self.para(&Para { bits: self.bit(&f, size, true), line: size * 1.35, before, ..Para::default() });
                let mut dim = self.bit(&when, body, false);
                dim.iter_mut().for_each(|x| x.color = DIM.into());
                left += &self.para(&Para { bits: dim, line, ..Para::default() });
                let bits = self.join(vec![self.bit(&b, size, true), self.bit(&at, size, false)], ", ");
                let mut right = if bits.is_empty() { String::new() } else { self.para(&Para { bits, line: size * 1.35, before, ..Para::default() }) };
                right += &self.rest(kind, e, 0.0, &about, &bar);
                return out + &self.table(&[(side, left), (self.width - side, right)], "top");
            }
            Plan::Center | Plan::Academic if !f.is_empty() && !b.is_empty() => {
                out += &head(self, self.bit(&b, size, true), self.bit(&at, size, true), true, before);
                out += &head(self, self.bit(&f, body, true), self.bit(&when, body, true), false, 0.0);
            }
            _ => {
                let right = self.join(vec![self.bit(&when, body, true), self.bit(&at, body, true)], ", ");
                if b.is_empty() {
                    out += &head(self, self.bit(&f, size, true), right, true, before);
                } else {
                    out += &head(self, self.bit(&f, size, true), vec![], true, before);
                    out += &head(self, self.bit(&b, body, true), right, false, 0.0);
                }
            }
        }
        out + &self.rest(kind, e, indent, &about, &bar)
    }

    fn rest(&mut self, kind: &str, e: &Entry, indent: f64, about: &str, bar: &[(&'static str, String, u32)]) -> String {
        let body = 0.85 * self.size;
        let line = body * self.doc.look.line;
        let mut out = String::new();
        let mut bits = self.bit(about, body, false);
        bits.iter_mut().for_each(|b| b.span.italic = true);
        if !bits.is_empty() {
            out += &self.para(&Para { bits, line, indent, keep: true, ..Para::default() });
        }
        out += &self.under(kind, e, indent);
        for did in e.did.iter().filter(|d| !rich::plain(d).trim().is_empty()) {
            let bits = self.rich(did, body);
            out += &self.para(&Para { style: "ListBullet", bits, list: true, line, indent, borders: bar.to_vec(), ..Para::default() });
        }
        out
    }

    fn body(&mut self) -> String {
        let look = &self.doc.look;
        let (size, body) = (self.size, 0.85 * self.size);
        let line = body * look.line;
        let indent = if look.indent { 9.75 } else { 0.0 };
        let mut out = String::new();
        for s in self.doc.sections.iter().filter(|s| s.shown) {
            let mut inside = String::new();
            if s.kind == "summary" {
                let bits = self.rich(&self.doc.summary.text, body);
                if bits.iter().any(|b| !b.span.text.trim().is_empty()) {
                    inside = self.para(&Para { bits, line, indent, ..Para::default() });
                }
            }
            let seen: Vec<&Entry> = s.entries.iter().filter(|e| !e.hidden).collect();
            let firm = |e: &Entry| e.get("company").to_lowercase();
            let tie = |a: Option<&&Entry>, e: &Entry| look.promo && s.kind == "experience" && !firm(e).is_empty() && a.is_some_and(|a| firm(a) == firm(e));
            for (n, e) in seen.iter().enumerate() {
                if s.kind == "skills" {
                    let text = e.get("text");
                    let cut = text.find([':', '：']).map_or(0, |at| at + text[at..].chars().next().map_or(1, char::len_utf8));
                    let span = |t: &str, bold| Bit { span: Span { bold, ..Span::plain(t) }, color: self.ink.clone(), size: body };
                    let bits = vec![span(&text[..cut], true), span(&text[cut..], false)];
                    inside += &self.para(&Para { bits, line, indent, before: if n == 0 { 0.0 } else { 5.0 }, ..Para::default() });
                    continue;
                }
                let (after, before) = (tie(n.checked_sub(1).and_then(|k| seen.get(k)), e), tie(seen.get(n + 1), e));
                inside += &self.entry(&s.kind, e, indent, n == 0, if after { Some(true) } else if before { Some(false) } else { None });
            }
            if inside.is_empty() {
                continue;
            }
            let mut title = if s.title.trim().is_empty() { self.say(&s.kind, "") } else { s.title.clone() };
            if !is_cjk(&self.doc.about.lang) {
                title = title.to_uppercase();
            }
            let mut bits = self.bit(&title, 1.15 * size, true);
            let band = matches!(self.plan, Plan::Band | Plan::BandOneLine);
            let on = color(super::layout::on_band(&look.accent));
            bits.iter_mut().for_each(|b| b.color = if band { on.clone() } else { self.accent.clone() });
            let mut borders = vec![];
            if look.rule && !band {
                borders.push(("top", "E2E8F0".to_string(), 4));
            }
            if matches!(self.plan, Plan::TwoLines | Plan::OneLine | Plan::Academic | Plan::Columns | Plan::Stripe) {
                borders.push(("bottom", self.accent.clone(), 1));
            }
            out += &self.para(&Para {
                style: "Heading1",
                bits,
                center: matches!(self.plan, Plan::Center | Plan::Academic),
                keep: true,
                before: look.gap * size + if look.rule && !band { 1.0 } else { 6.0 },
                line: 1.15 * size * 1.35,
                borders,
                shade: band.then(|| self.accent.clone()),
                ..Para::default()
            });
            out += &inside;
        }
        out
    }
}

const NS: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"";
const XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn picture() -> String {
    let (w, h) = (67.5 * 12700.0, 81.0 * 12700.0);
    format!(
        "<w:p><w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{w}\" cy=\"{h}\"/><wp:docPr id=\"1\" name=\"photo\"/><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic><pic:nvPicPr><pic:cNvPr id=\"1\" name=\"photo.jpg\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"photo\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{w}\" cy=\"{h}\"/></a:xfrm><a:prstGeom prst=\"roundRect\"><a:avLst><a:gd name=\"adj\" fmla=\"val 6700\"/></a:avLst></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"
    )
}

fn styles(latin: &str, east: &str, lang: &str, size: f64) -> String {
    let lang = match lang {
        "ko" => "ko-KR",
        "ja" => "ja-JP",
        "zh-Hans" => "zh-CN",
        "es" => "es-ES",
        "fr" => "fr-FR",
        "pt-BR" => "pt-BR",
        _ => "en-US",
    };
    let half = (size * 0.85 * 2.0).round() as i64;
    let style = |id: &str, name: &str, more: &str| format!("<w:style w:type=\"paragraph\" w:styleId=\"{id}\"><w:name w:val=\"{name}\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/>{more}</w:style>");
    format!(
        "{XML}<w:styles {NS}><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"{latin}\" w:hAnsi=\"{latin}\" w:cs=\"{latin}\" w:eastAsia=\"{east}\"/><w:sz w:val=\"{half}\"/><w:lang w:val=\"{lang}\" w:eastAsia=\"{lang}\"/></w:rPr></w:rPrDefault><w:pPrDefault/></w:docDefaults><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style>{}{}{}</w:styles>",
        style("Title", "Title", ""),
        style("Heading1", "heading 1", "<w:pPr><w:keepNext/><w:outlineLvl w:val=\"0\"/></w:pPr>"),
        style("ListBullet", "List Bullet", ""),
    )
}

pub fn docx(doc: &Doc, photo: Option<&[u8]>) -> Result<Vec<u8>, String> {
    let texts = super::texts();
    let s = sheet(doc);
    let width = s.w - 2.0 * s.side;
    let photo = photo.filter(|_| doc.look.photo);
    let plan = template(&doc.look.template).plan;
    let mut w = Word { doc, texts: &texts, links: vec![], accent: color(&doc.look.accent), ink: color(&doc.look.ink), size: doc.look.size, plan, width };
    let head = w.head();
    let head = if photo.is_some() { w.table(&[(79.5, picture()), (width - 79.5, head)], "bottom") } else { head };
    let body = w.body();
    let edge = if plan == Plan::Stripe { format!("<w:pgBorders w:offsetFrom=\"page\"><w:top w:val=\"single\" w:sz=\"72\" w:space=\"0\" w:color=\"{}\"/></w:pgBorders>", w.accent) } else { String::new() };
    let document = format!(
        "{XML}<w:document {NS}><w:body>{head}{body}<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"20\" w:lineRule=\"exact\"/></w:pPr></w:p><w:sectPr><w:pgSz w:w=\"{}\" w:h=\"{}\"/><w:pgMar w:top=\"{3}\" w:right=\"{2}\" w:bottom=\"{3}\" w:left=\"{2}\" w:header=\"0\" w:footer=\"0\" w:gutter=\"0\"/>{edge}</w:sectPr></w:body></w:document>",
        twips(s.w),
        twips(s.h),
        twips(s.side),
        twips(s.top),
    );
    let (latin, east) = fonts(&doc.look.font, &doc.about.lang);
    let mut rels = format!("<Relationship Id=\"styles\" Type=\"{REL}/styles\" Target=\"styles.xml\"/><Relationship Id=\"numbering\" Type=\"{REL}/numbering\" Target=\"numbering.xml\"/>");
    if photo.is_some() {
        rels += &format!("<Relationship Id=\"photo\" Type=\"{REL}/image\" Target=\"media/photo.jpg\"/>");
    }
    for (n, url) in w.links.iter().enumerate() {
        rels += &format!("<Relationship Id=\"link{}\" Type=\"{REL}/hyperlink\" Target=\"{}\" TargetMode=\"External\"/>", n + 1, esc(url));
    }
    let pack = |inside: &str| format!("{XML}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{inside}</Relationships>");
    let core = format!(
        "{XML}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>{}</dc:title><dc:creator>{}</dc:creator></cp:coreProperties>",
        esc(&doc.about.name),
        esc(&doc.contact.name)
    );
    let types = format!(
        "{XML}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"jpg\" ContentType=\"image/jpeg\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/><Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/><Override PartName=\"/word/numbering.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml\"/><Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/></Types>"
    );
    let numbering = format!(
        "{XML}<w:numbering {NS}><w:abstractNum w:abstractNumId=\"0\"><w:multiLevelType w:val=\"hybridMultilevel\"/><w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"bullet\"/><w:lvlText w:val=\"•\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"180\" w:hanging=\"180\"/></w:pPr><w:rPr><w:color w:val=\"{}\"/></w:rPr></w:lvl></w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num></w:numbering>",
        w.ink
    );
    let top = format!(
        "<Relationship Id=\"doc\" Type=\"{REL}/officeDocument\" Target=\"word/document.xml\"/><Relationship Id=\"core\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/>"
    );
    let mut files: Vec<(&str, Vec<u8>)> = vec![
        ("[Content_Types].xml", types.into()),
        ("_rels/.rels", pack(&top).into()),
        ("docProps/core.xml", core.into()),
        ("word/document.xml", document.into()),
        ("word/_rels/document.xml.rels", pack(&rels).into()),
        ("word/styles.xml", styles(latin, east, &doc.about.lang, doc.look.size).into()),
        ("word/numbering.xml", numbering.into()),
    ];
    if let Some(jpg) = photo {
        files.push(("word/media/photo.jpg", jpg.to_vec()));
    }
    let mut z = zip::ZipWriter::new(Cursor::new(vec![]));
    let write = |z: &mut zip::ZipWriter<Cursor<Vec<u8>>>| -> zip::result::ZipResult<()> {
        for (name, bytes) in &files {
            z.start_file(*name, SimpleFileOptions::default())?;
            z.write_all(bytes)?;
        }
        Ok(())
    };
    write(&mut z).map_err(|e| e.to_string())?;
    Ok(z.finish().map_err(|e| e.to_string())?.into_inner())
}
