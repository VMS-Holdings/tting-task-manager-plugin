//! A PowerPoint file whose words, tables and shapes can be changed there.
mod parts;

use super::{Files, Order, pixels, together, zip};
use crate::paint::{self, escape};
use crate::scene::Scene;
use crate::scene::shape::{Area, Ink, Mark, Para, Photo, Piece, Seg, Shape, Table, Words};
use crate::scene::tone::Rgb;
use plugin_kit::rpc::Out;
use std::collections::BTreeMap;
use std::fmt::Write;

/// The units of PowerPoint for a pixel.
const UNIT: f32 = 9525.0;
/// PowerPoint measures letters a little differently, so every box is a little wider than its lines.
const SLACK: f32 = 0.012;

/// What one slide adds to the file.
struct Sheet {
    xml: String,
    rels: String,
    notes: Option<String>,
    media: BTreeMap<String, Vec<u8>>,
}

pub fn make(order: &Order, scenes: &[Scene], files: &Files) -> Out<Vec<u8>> {
    let sheets = together(scenes.len(), order.done, &|i| {
        let slide = &order.deck.slides[order.slides[i]];
        Pen::new(&scenes[i], files, &order.deck.look.lang).sheet(i, slide.hidden, &slide.notes)
    })?;
    let mut out = parts::frame(order, &sheets, scenes[0].w);
    let mut media = BTreeMap::new();
    for (i, sheet) in sheets.into_iter().enumerate() {
        let n = i + 1;
        out.push((format!("ppt/slides/slide{n}.xml"), sheet.xml.into_bytes()));
        out.push((format!("ppt/slides/_rels/slide{n}.xml.rels"), sheet.rels.into_bytes()));
        if let Some(notes) = sheet.notes {
            out.push((format!("ppt/notesSlides/notesSlide{n}.xml"), notes.into_bytes()));
            out.push((format!("ppt/notesSlides/_rels/notesSlide{n}.xml.rels"), parts::notes_rels(n).into_bytes()));
        }
        media.extend(sheet.media);
    }
    out.extend(media.into_iter().map(|(name, bytes)| (format!("ppt/media/{name}"), bytes)));
    zip(&out, true)
}

struct Pen<'a> {
    scene: &'a Scene,
    files: &'a Files<'a>,
    lang: &'a str,
    /// A slide that grew is made smaller to fit in the page of the others.
    k: f32,
    left: f32,
    out: String,
    next: usize,
    /// Of the slide's relations: the kind, the target and whether it is outside of the file.
    rels: Vec<(&'static str, String, bool)>,
    media: BTreeMap<String, Vec<u8>>,
}

fn tag(lang: &str) -> &'static str {
    match lang {
        "ko" => "ko-KR",
        "ja" => "ja-JP",
        "zh-Hans" => "zh-CN",
        "es" => "es-ES",
        "fr" => "fr-FR",
        "pt-BR" => "pt-BR",
        "de" => "de-DE",
        "it" => "it-IT",
        "id" => "id-ID",
        "vi" => "vi-VN",
        "th" => "th-TH",
        "tr" => "tr-TR",
        _ => "en-US",
    }
}

fn hex(c: Rgb) -> String {
    format!("{c}")[1..].to_string()
}
fn color(c: Rgb) -> String {
    format!(r#"<a:solidFill><a:srgbClr val="{}"/></a:solidFill>"#, hex(c))
}

impl<'a> Pen<'a> {
    fn new(scene: &'a Scene, files: &'a Files, lang: &'a str) -> Pen<'a> {
        let k = (720.0 / scene.h).min(1.0);
        Pen { scene, files, lang, k, left: scene.w * (1.0 - k) / 2.0, out: String::new(), next: 2, rels: vec![("slideLayout", "../slideLayouts/slideLayout1.xml".into(), false)], media: BTreeMap::new() }
    }

    fn unit(&self, v: f32) -> i64 {
        (v * self.k * UNIT).round() as i64
    }
    fn at(&self, a: Area) -> String {
        let x = ((a.x * self.k + self.left) * UNIT).round() as i64;
        format!(r#"<a:off x="{x}" y="{}"/><a:ext cx="{}" cy="{}"/>"#, self.unit(a.y), self.unit(a.w).max(0), self.unit(a.h).max(0))
    }
    fn id(&mut self) -> usize {
        self.next += 1;
        self.next - 1
    }
    fn rel(&mut self, kind: &'static str, target: String, outside: bool) -> String {
        let known = self.rels.iter().position(|(k, t, _)| *k == kind && *t == target);
        let n = known.unwrap_or_else(|| {
            self.rels.push((kind, target, outside));
            self.rels.len() - 1
        });
        format!("rId{}", n + 1)
    }

    fn sheet(mut self, index: usize, hidden: bool, notes: &str) -> Out<Sheet> {
        let scene = self.scene;
        let mut shapes = scene.shapes.as_slice();
        let mut ground = Rgb(255, 255, 255);
        if let [Shape::Rect(a, _, Ink { fill: Some(c), .. }), rest @ ..] = shapes
            && a.w >= scene.w
            && a.h >= scene.h
        {
            (ground, shapes) = (*c, rest);
        }
        for (n, shape) in shapes.iter().enumerate() {
            self.shape(shape, index, n)?;
        }
        let notes = (!notes.trim().is_empty()).then(|| {
            self.rel("notesSlide", format!("../notesSlides/notesSlide{}.xml", index + 1), false);
            parts::notes(notes, tag(self.lang))
        });
        let show = if hidden { r#" show="0""# } else { "" };
        let xml = format!(
            r#"{}<p:sld {}{show}><p:cSld><p:bg><p:bgPr>{}<a:effectLst/></p:bgPr></p:bg><p:spTree>{}{}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"#,
            parts::HEAD, parts::NAMES, color(ground), parts::TREE, self.out
        );
        Ok(Sheet { xml, rels: parts::rels(&self.rels), notes, media: self.media })
    }

    fn shape(&mut self, shape: &Shape, index: usize, n: usize) -> Out<()> {
        match shape {
            Shape::Rect(a, r, ink) => {
                let r = r / a.w.min(a.h).max(0.01);
                let form = if r > 0.0 { format!(r#"<a:prstGeom prst="roundRect"><a:avLst><a:gd name="adj" fmla="val {}"/></a:avLst></a:prstGeom>"#, (r * 100_000.0).min(50_000.0) as i64) } else { r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#.into() };
                self.solid(*a, &form, ink);
            }
            Shape::Circle(x, y, r, ink) => self.solid(Area::new(x - r, y - r, r * 2.0, r * 2.0), r#"<a:prstGeom prst="ellipse"><a:avLst/></a:prstGeom>"#, ink),
            Shape::Path(path, ink) => self.path(path, ink),
            Shape::Words(w) => self.words(w),
            Shape::Table(t) => self.table(t),
            Shape::Photo(p) => self.photo(p),
            Shape::Drawing(d) => {
                let svg = paint::drawing(d);
                let bytes = pixels(self.files, &svg, d.area.w, d.area.h, (d.area.w * 2.0).clamp(64.0, 2000.0) as u32)?;
                let name = format!("drawing{}-{n}.png", index + 1);
                self.media.insert(name.clone(), bytes);
                self.picture(name, d.area, d.area, 0.0, &d.alt);
            }
        }
        Ok(())
    }

    fn ink(&self, ink: &Ink) -> String {
        let mut out = match ink.fill {
            Some(c) if ink.solid < 1.0 => format!(r#"<a:solidFill><a:srgbClr val="{}"><a:alpha val="{}"/></a:srgbClr></a:solidFill>"#, hex(c), (ink.solid * 100_000.0) as i64),
            Some(c) => color(c),
            None => "<a:noFill/>".into(),
        };
        match ink.line {
            Some((c, wide)) => {
                let dash = if ink.dashed { r#"<a:prstDash val="dash"/>"# } else { "" };
                let _ = write!(out, r#"<a:ln w="{}" cap="rnd">{}{dash}<a:round/></a:ln>"#, self.unit(wide), color(c));
            }
            None => out.push_str("<a:ln><a:noFill/></a:ln>"),
        }
        out
    }

    fn solid(&mut self, a: Area, form: &str, ink: &Ink) {
        let id = self.id();
        let (at, ink) = (self.at(a), self.ink(ink));
        let _ = write!(self.out, r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="Shape {id}"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm>{at}</a:xfrm>{form}{ink}</p:spPr></p:sp>"#);
    }

    fn path(&mut self, path: &[Seg], ink: &Ink) {
        let mut points: Vec<(f32, f32)> = vec![];
        for s in path {
            match *s {
                Seg::Move(x, y) | Seg::Line(x, y) => points.push((x, y)),
                Seg::Curve(a, b, c, d, x, y) => points.extend([(a, b), (c, d), (x, y)]),
                Seg::Close => {}
            }
        }
        let edge = |pick: fn(&(f32, f32)) -> f32, start: f32, best: fn(f32, f32) -> f32| points.iter().map(pick).fold(start, best);
        if points.is_empty() {
            return;
        }
        let (x, y) = (edge(|p| p.0, f32::MAX, f32::min), edge(|p| p.1, f32::MAX, f32::min));
        let a = Area::new(x, y, edge(|p| p.0, f32::MIN, f32::max) - x, edge(|p| p.1, f32::MIN, f32::max) - y);
        let pt = |px: f32, py: f32| format!(r#"<a:pt x="{}" y="{}"/>"#, self.unit(px - x), self.unit(py - y));
        let mut d = String::new();
        for s in path {
            let _ = match *s {
                Seg::Move(x, y) => write!(d, "<a:moveTo>{}</a:moveTo>", pt(x, y)),
                Seg::Line(x, y) => write!(d, "<a:lnTo>{}</a:lnTo>", pt(x, y)),
                Seg::Curve(a, b, c, e, x, y) => write!(d, "<a:cubicBezTo>{}{}{}</a:cubicBezTo>", pt(a, b), pt(c, e), pt(x, y)),
                Seg::Close => write!(d, "<a:close/>"),
            };
        }
        let fill = if ink.fill.is_none() { r#" fill="none""# } else { "" };
        let form = format!(
            r#"<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l="0" t="0" r="r" b="b"/><a:pathLst><a:path w="{}" h="{}"{fill}>{d}</a:path></a:pathLst></a:custGeom>"#,
            self.unit(a.w), self.unit(a.h)
        );
        self.solid(a, &form, ink);
    }

    fn photo(&mut self, p: &Photo) {
        let Some(photo) = self.files.photo(p.id) else { return };
        let name = format!("photo{}.{}", p.id, if photo.jpeg { "jpeg" } else { "png" });
        self.media.entry(name.clone()).or_insert_with(|| photo.bytes.to_vec());
        self.picture(name, p.area, p.whole, p.round, &p.alt);
    }

    fn picture(&mut self, name: String, a: Area, whole: Area, round: f32, alt: &str) {
        let id = self.id();
        let rel = self.rel("image", format!("../media/{name}"), false);
        let cut = |over: f32, of: f32| ((over / of.max(0.01)).clamp(0.0, 1.0) * 100_000.0).round() as i64;
        let crop = [cut(a.x - whole.x, whole.w), cut(a.y - whole.y, whole.h), cut(whole.x + whole.w - a.x - a.w, whole.w), cut(whole.y + whole.h - a.y - a.h, whole.h)];
        let form = if round > 0.0 { format!(r#"<a:prstGeom prst="roundRect"><a:avLst><a:gd name="adj" fmla="val {}"/></a:avLst></a:prstGeom>"#, (round / a.w.min(a.h).max(0.01) * 100_000.0).min(50_000.0) as i64) } else { r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#.into() };
        let at = self.at(a);
        let _ = write!(
            self.out,
            r#"<p:pic><p:nvPicPr><p:cNvPr id="{id}" name="Picture {id}" descr="{}"/><p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="{rel}"/><a:srcRect l="{}" t="{}" r="{}" b="{}"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm>{at}</a:xfrm>{form}</p:spPr></p:pic>"#,
            escape(alt), crop[0], crop[1], crop[2], crop[3]
        );
    }

    fn words(&mut self, w: &Words) {
        let id = self.id();
        let title = w.part == "title";
        // PowerPoint puts all the room of a line above its letters, a browser half of it.
        let own = w.paras.iter().flat_map(|p| &p.lines).flat_map(|l| &l.pieces).find_map(|p| p.font).map_or(1.2, |f| f.up + f.down);
        let up = (w.lh - own) / 2.0 * w.size;
        let more = w.area.w * SLACK + 2.0;
        let x = w.area.x - match w.align {
            "center" => more / 2.0,
            "right" => more,
            _ => 0.0,
        };
        // The marks of a list stand inside the box, left of where its words start.
        let marks = if w.paras.iter().any(|p| p.mark.is_some()) { (w.size * 1.35).round() } else { 0.0 };
        let at = self.at(Area::new(x - marks, w.area.y - up, w.area.w + more + marks, w.area.h));
        let text = self.paragraphs(w);
        let (name, kind) = if title { ("Title", r#"<p:cNvSpPr/><p:nvPr><p:ph type="title"/></p:nvPr>"#) } else { ("Text", r#"<p:cNvSpPr txBox="1"/><p:nvPr/>"#) };
        let _ = write!(
            self.out,
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{name} {id}"/>{kind}</p:nvSpPr><p:spPr><a:xfrm>{at}</a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/></p:spPr><p:txBody><a:bodyPr wrap="square" lIns="0" tIns="0" rIns="0" bIns="0" rtlCol="0" anchor="t"><a:noAutofit/></a:bodyPr><a:lstStyle/>{text}</p:txBody></p:sp>"#
        );
    }

    fn paragraphs(&mut self, w: &Words) -> String {
        let mut out = String::new();
        for para in &w.paras {
            self.paragraph(&mut out, w, para);
        }
        if out.is_empty() {
            let _ = write!(out, r#"<a:p><a:endParaRPr lang="{}" sz="{}"/></a:p>"#, tag(self.lang), self.size(w.size));
        }
        out
    }

    fn size(&self, size: f32) -> i64 {
        ((size * self.k * 75.0).round() as i64).clamp(100, 400_000)
    }

    fn paragraph(&mut self, out: &mut String, w: &Words, para: &Para) {
        let align = match w.align {
            "center" => "ctr",
            "right" => "r",
            _ => "l",
        };
        let points = |v: f32| ((v * self.k * 75.0).round() as i64).clamp(0, 158_400);
        let level = para.mark.as_ref().map_or(0, |_| (para.indent / (w.size * 1.35).round()).round() as i64).clamp(0, 8);
        let step = self.unit((w.size * 1.35).round());
        let bullet = match &para.mark {
            None => "<a:buNone/>".to_string(),
            Some(mark) => {
                let look = |sign: &str, font: &str| format!(r#"<a:buClr><a:srgbClr val="{}"/></a:buClr><a:buFont typeface="{font}"/>{sign}"#, hex(w.mark));
                match mark {
                    Mark::Dot(0) => look(r#"<a:buChar char="•"/>"#, "Arial"),
                    Mark::Dot(1) => look(r#"<a:buChar char="◦"/>"#, "Arial"),
                    Mark::Dot(_) => look(r#"<a:buChar char="–"/>"#, "Arial"),
                    Mark::Number(_) => look(r#"<a:buAutoNum type="arabicPeriod"/>"#, "+mj-lt"),
                    Mark::Todo(true) => look(r#"<a:buChar char="☑"/>"#, "Segoe UI Symbol"),
                    Mark::Todo(false) => look(r#"<a:buChar char="☐"/>"#, "Segoe UI Symbol"),
                }
            }
        };
        let place = if para.mark.is_some() { format!(r#" marL="{}" indent="-{step}""#, step * (level + 1)) } else { r#" marL="0" indent="0""#.into() };
        // Korean breaks between words, as it does on the slide.
        let keep = if self.lang == "ko" { r#" eaLnBrk="0" latinLnBrk="0""# } else { "" };
        let _ = write!(
            out,
            r#"<a:p><a:pPr{place} lvl="{level}" algn="{align}"{keep}><a:lnSpc><a:spcPts val="{}"/></a:lnSpc><a:spcBef><a:spcPts val="{}"/></a:spcBef><a:spcAft><a:spcPts val="0"/></a:spcAft>{bullet}</a:pPr>"#,
            points(w.size * w.lh), points(para.gap)
        );
        // The pieces of all lines are one text again; only a change of the look or a line the person broke starts a new run.
        let mut runs: Vec<Option<(&Piece, String)>> = vec![];
        for (i, line) in para.lines.iter().enumerate() {
            for p in &line.pieces {
                match runs.last_mut() {
                    Some(Some((last, text))) if same(last, p) => text.push_str(&p.text),
                    _ => runs.push(Some((p, p.text.clone()))),
                }
            }
            if let Some(Some((_, text))) = runs.last_mut() {
                text.push_str(&line.tail);
            }
            if line.hard && i + 1 < para.lines.len() {
                runs.push(None);
            }
        }
        for run in runs {
            let Some((p, text)) = run else {
                let _ = write!(out, r#"<a:br><a:rPr lang="{}" sz="{}"/></a:br>"#, tag(self.lang), self.size(w.size));
                continue;
            };
            let mut look = format!(r#"lang="{}" altLang="en-US" sz="{}" b="{}" i="{}""#, tag(self.lang), self.size(w.size), u8::from(p.bold), u8::from(p.italic));
            if p.under && p.link.is_empty() {
                look.push_str(r#" u="sng""#);
            }
            if p.strike {
                look.push_str(r#" strike="sngStrike""#);
            }
            let mark = p.mark.map(|c| format!(r#"<a:highlight><a:srgbClr val="{}"/></a:highlight>"#, hex(c))).unwrap_or_default();
            let [latin, east, thai] = &w.office;
            let link = crate::check::link(&p.link).map(|to| format!(r#"<a:hlinkClick r:id="{}"/>"#, self.rel("hyperlink", to, true))).unwrap_or_default();
            let _ = write!(
                out,
                r#"<a:r><a:rPr {look} dirty="0">{}{mark}<a:latin typeface="{}"/><a:ea typeface="{}"/><a:cs typeface="{}"/>{link}</a:rPr><a:t>{}</a:t></a:r>"#,
                color(p.color), escape(latin), escape(east), escape(thai), escape(&text)
            );
        }
        let _ = write!(out, r#"<a:endParaRPr lang="{}" sz="{}" dirty="0"/></a:p>"#, tag(self.lang), self.size(w.size));
    }

    fn table(&mut self, t: &Table) {
        let id = self.id();
        let at = self.at(t.area);
        let mut body = String::new();
        for w in &t.cols {
            let _ = write!(body, r#"<a:gridCol w="{}"/>"#, self.unit(*w));
        }
        body.push_str("</a:tblGrid>");
        for (r, cells) in t.cells.iter().enumerate() {
            let _ = write!(body, r#"<a:tr h="{}">"#, self.unit(t.rows[r]));
            let mut left = t.area.x;
            for (c, (fill, w)) in cells.iter().enumerate() {
                let pad = self.unit(w.area.x - left);
                left += t.cols[c];
                let text = self.paragraphs(w);
                let none = |side: &str| format!(r#"<a:{side} w="0"><a:noFill/></a:{side}>"#);
                let under = if t.head && r == 0 { none("lnB") } else { format!(r#"<a:lnB w="{}">{}</a:lnB>"#, self.unit(1.0), color(t.line)) };
                let _ = write!(
                    body,
                    r#"<a:tc><a:txBody><a:bodyPr/><a:lstStyle/>{text}</a:txBody><a:tcPr marL="{pad}" marR="{}" marT="0" marB="0" anchor="ctr">{}{}{}{under}{}</a:tcPr></a:tc>"#,
                    pad / 2, none("lnL"), none("lnR"), none("lnT"), color(*fill)
                );
            }
            body.push_str("</a:tr>");
        }
        let _ = write!(
            self.out,
            r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="{id}" name="Table {id}"/><p:cNvGraphicFramePr><a:graphicFrameLocks noGrp="1"/></p:cNvGraphicFramePr><p:nvPr/></p:nvGraphicFramePr><p:xfrm>{at}</p:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table"><a:tbl><a:tblPr firstRow="{}" bandRow="1"/><a:tblGrid>{body}</a:tbl></a:graphicData></a:graphic></p:graphicFrame>"#,
            u8::from(t.head)
        );
    }
}

fn same(a: &Piece, b: &Piece) -> bool {
    (a.bold, a.italic, a.under, a.strike, a.color, a.mark, &a.link) == (b.bold, b.italic, b.under, b.strike, b.color, b.mark, &b.link)
}
