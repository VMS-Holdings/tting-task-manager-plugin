//! A script as plain text, a Word file and a PDF.
use crate::count::{self, Marks};
use crate::{files, fonts};
use krilla::Document;
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Rect, Transform};
use krilla::metadata::Metadata;
use krilla::page::PageSettings;
use krilla::paint::Fill;
use krilla::surface::Surface;
use plugin_kit::rpc::{Fault, Out, user};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{Cursor, Write as _};
use unicode_segmentation::UnicodeSegmentation;
use zip::write::SimpleFileOptions;

const NAME_MOST: usize = 60;
const DEEPEST: usize = 3;

type Span = (String, bool, bool);

#[derive(Debug, Clone, PartialEq, Default)]
struct Line {
    heading: bool,
    marks: Marks,
    depth: usize,
    spans: Vec<Span>,
    /// An empty line comes before it.
    apart: bool,
}

fn lines(text: &str, headings: bool) -> Vec<Line> {
    let (mut out, mut apart) = (vec![], false);
    for line in text.lines() {
        if let Some(title) = count::heading(line) {
            if headings && !title.is_empty() {
                out.push(Line { heading: true, spans: count::spans(title), apart: true, ..Line::default() });
            }
            apart = !headings;
            continue;
        }
        let (marks, words) = count::marks(line);
        if words.trim().is_empty() {
            apart = true;
            continue;
        }
        let blanks: usize = line.chars().take_while(|c| c.is_whitespace()).map(|c| if c == '\t' { 4 } else { 1 }).sum();
        let depth = if marks.dot || marks.number.is_some() { (blanks / 2).min(DEEPEST) } else { 0 };
        out.push(Line { heading: false, marks, depth, spans: count::spans(words), apart });
        apart = false;
    }
    out
}

/// The words alone, without any marks. Directions in brackets stay.
pub fn plain(text: &str, headings: bool) -> String {
    let bare = |line: &str| {
        let title = count::heading(line);
        let words = title.unwrap_or_else(|| count::marks(line).1);
        if title.is_some() && !headings { String::new() } else { count::spans(words).into_iter().map(|s| s.0).collect() }
    };
    files::tidy(&text.lines().map(bare).collect::<Vec<_>>().join("\n"))
}

pub fn file_name(title: &str, otherwise: &str, ext: &str) -> String {
    let safe: String = title.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '-' } else { c }).collect();
    let mut name = String::new();
    for letter in safe.trim().trim_start_matches('.').graphemes(true) {
        if name.chars().count() + letter.chars().count() > NAME_MOST {
            break;
        }
        name.push_str(letter);
    }
    // Windows drops these at the end and keeps some names for its devices.
    let name = name.trim_end_matches([' ', '.']);
    let device = ["con", "prn", "aux", "nul"].contains(&name.to_lowercase().as_str());
    let name = if name.trim_matches(['-', ' ', '.']).is_empty() || device { otherwise } else { name };
    format!("{name}.{ext}")
}

// ---------- Word ----------

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const TYPES: &str = r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/><Override PartName="/word/fontTable.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.fontTable+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>"#;
const LINKS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#;
const WORD_LINKS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/fontTable" Target="fontTable.xml"/></Relationships>"#;

/// Text that XML can hold.
fn xml(text: &str) -> String {
    let allowed = |c: &char| matches!(c, '\t' | '\u{20}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..);
    text.chars().filter(allowed).collect::<String>().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn full_code(lang: &str) -> &str {
    match lang {
        "ko" => "ko-KR",
        "ja" => "ja-JP",
        "zh-Hans" => "zh-CN",
        "en" => "en-US",
        "es" => "es-ES",
        "fr" => "fr-FR",
        "de" => "de-DE",
        "it" => "it-IT",
        "id" => "id-ID",
        "vi" => "vi-VN",
        "hi" => "hi-IN",
        other => other,
    }
}

/// The East Asian font of this computer first, then the one of the others.
fn east(lang: &str) -> ((&'static str, &'static str), &'static str) {
    let (mac, windows, code) = match lang {
        "ja" => ("Hiragino Sans", "Yu Gothic", "ja-JP"),
        l if l.starts_with("zh") => ("PingFang SC", "Microsoft YaHei", "zh-CN"),
        _ => ("Apple SD Gothic Neo", "Malgun Gothic", "ko-KR"),
    };
    (if cfg!(target_os = "macos") { (mac, windows) } else { (windows, mac) }, code)
}

fn font_table(lang: &str) -> String {
    let ((here, there), _) = east(lang);
    let font = |name: &str, other: &str| format!(r#"<w:font w:name="{name}"><w:altName w:val="{other}"/></w:font>"#);
    let signs = if cfg!(target_os = "macos") { font(DEVANAGARI.0, DEVANAGARI.1) } else { font(DEVANAGARI.1, DEVANAGARI.0) };
    format!(r#"<w:fonts xmlns:w="{W}">{}{signs}</w:fonts>"#, font(here, there))
}

/// On a Mac, and on Windows.
const DEVANAGARI: (&str, &str) = ("Kohinoor Devanagari", "Nirmala UI");

fn styles(lang: &str) -> String {
    let code = xml(full_code(lang));
    let ((east, _), east_code) = east(lang);
    let signs = if cfg!(target_os = "macos") { DEVANAGARI.0 } else { DEVANAGARI.1 };
    let style = |id: &str, name: &str, paragraph: &str, run: &str| format!(r#"<w:style w:type="paragraph" w:styleId="{id}"><w:name w:val="{name}"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr>{paragraph}</w:pPr><w:rPr>{run}</w:rPr></w:style>"#);
    let mut out = format!(
        r#"<w:styles xmlns:w="{W}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:eastAsia="{east}" w:cs="{signs}"/><w:sz w:val="22"/><w:szCs w:val="22"/><w:lang w:val="{code}" w:eastAsia="{east_code}" w:bidi="hi-IN"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="40" w:line="336" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>"#
    );
    out += &style("Title", "Title", r#"<w:spacing w:after="240"/>"#, r#"<w:b/><w:bCs/><w:sz w:val="40"/><w:szCs w:val="40"/>"#);
    out += &style("Heading1", "heading 1", r#"<w:keepNext/><w:spacing w:before="360" w:after="80"/><w:outlineLvl w:val="0"/>"#, r#"<w:b/><w:bCs/><w:sz w:val="28"/><w:szCs w:val="28"/>"#);
    out += &style("Quote", "Quote", r#"<w:pBdr><w:left w:val="single" w:sz="18" w:space="10" w:color="BFBFBF"/></w:pBdr><w:ind w:left="360"/>"#, r#"<w:color w:val="595959"/>"#);
    out + "</w:styles>"
}

/// List 1 has dots. Every numbered list after it is one of its own, so that it starts where the text says.
fn numbering(starts: &[u32]) -> String {
    let level = |n: usize, format: &str, mark: &str| {
        let left = 400 * (n + 1);
        format!(r#"<w:lvl w:ilvl="{n}"><w:start w:val="1"/><w:numFmt w:val="{format}"/><w:lvlText w:val="{mark}"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="{left}" w:hanging="400"/></w:pPr></w:lvl>"#)
    };
    let dots: String = (0..=DEEPEST).map(|n| level(n, "bullet", "•")).collect();
    let numbers: String = (0..=DEEPEST).map(|n| level(n, "decimal", &format!("%{}.", n + 1))).collect();
    let mut out = format!(r#"<w:numbering xmlns:w="{W}"><w:abstractNum w:abstractNumId="0"><w:multiLevelType w:val="hybridMultilevel"/>{dots}</w:abstractNum><w:abstractNum w:abstractNumId="1"><w:multiLevelType w:val="hybridMultilevel"/>{numbers}</w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>"#);
    for (at, start) in starts.iter().enumerate() {
        let levels: String = (0..=DEEPEST).map(|n| format!(r#"<w:lvlOverride w:ilvl="{n}"><w:startOverride w:val="{start}"/></w:lvlOverride>"#)).collect();
        let _ = write!(out, r#"<w:num w:numId="{}"><w:abstractNumId w:val="1"/>{levels}</w:num>"#, at + 2);
    }
    out + "</w:numbering>"
}

fn word_line(line: &Line, list: usize) -> String {
    let mut look = String::new();
    if line.heading {
        look += r#"<w:pStyle w:val="Heading1"/>"#;
    } else if line.marks.quote {
        look += r#"<w:pStyle w:val="Quote"/>"#;
    }
    if list > 0 {
        let _ = write!(look, r#"<w:numPr><w:ilvl w:val="{}"/><w:numId w:val="{list}"/></w:numPr>"#, line.depth);
    }
    if line.apart && !line.heading {
        look += r#"<w:spacing w:before="200"/>"#;
    }
    let run = |(text, bold, italic): &Span| {
        let look = format!("{}{}", if *bold { "<w:b/><w:bCs/>" } else { "" }, if *italic { "<w:i/><w:iCs/>" } else { "" });
        format!(r#"<w:r><w:rPr>{look}</w:rPr><w:t xml:space="preserve">{}</w:t></w:r>"#, xml(text))
    };
    format!("<w:p><w:pPr>{look}</w:pPr>{}</w:p>", line.spans.iter().map(run).collect::<String>())
}

pub fn docx(title: &str, text: &str, headings: bool, lang: &str) -> Out<Vec<u8>> {
    let mut body = format!(r#"<w:p><w:pPr><w:pStyle w:val="Title"/></w:pPr><w:r><w:t xml:space="preserve">{}</w:t></w:r></w:p>"#, xml(title));
    let mut starts: Vec<u32> = vec![];
    // The list and the last number at each depth.
    let mut going: HashMap<usize, (usize, u32)> = HashMap::new();
    for line in lines(text, headings) {
        let list = match line.marks {
            Marks { dot: true, .. } => 1,
            Marks { number: Some(n), .. } => {
                let same = going.get(&line.depth).filter(|(_, last)| last + 1 == n).map(|g| g.0);
                let list = same.unwrap_or_else(|| {
                    starts.push(n);
                    starts.len() + 1
                });
                going.retain(|depth, _| *depth < line.depth);
                going.insert(line.depth, (list, n));
                list
            }
            _ => 0,
        };
        body += &word_line(&line, list);
    }
    let document = format!(r#"<w:document xmlns:w="{W}"><w:body>{body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr></w:body></w:document>"#);
    let core = format!(r#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{}</dc:title><dc:language>{}</dc:language></cp:coreProperties>"#, xml(title), xml(full_code(lang)));
    let parts = [("[Content_Types].xml", TYPES.to_string()), ("_rels/.rels", LINKS.to_string()), ("word/document.xml", document), ("word/_rels/document.xml.rels", WORD_LINKS.to_string()), ("word/styles.xml", styles(lang)), ("word/numbering.xml", numbering(&starts)), ("word/fontTable.xml", font_table(lang)), ("docProps/core.xml", core)];
    pack(&parts).map_err(|e| broken(&e.to_string()))
}

fn pack(parts: &[(&str, String)]) -> zip::result::ZipResult<Vec<u8>> {
    let mut out = zip::ZipWriter::new(Cursor::new(vec![]));
    for (name, body) in parts {
        out.start_file(*name, SimpleFileOptions::default())?;
        out.write_all(HEAD.as_bytes())?;
        out.write_all(body.as_bytes())?;
    }
    Ok(out.finish()?.into_inner())
}

fn broken(why: &str) -> Fault {
    eprintln!("paper: {why}");
    user("error.failed")
}

// ---------- PDF ----------

/// A4 in points.
const A4: (f32, f32) = (595.276, 841.89);
const SIDE: f32 = 68.0;
const TOP: f32 = 72.0;
const BOTTOM: f32 = 76.0;
const INDENT: f32 = 18.0;
const BLACK: u8 = 26;
const GREY: u8 = 96;

struct Look {
    size: f32,
    tall: f32,
    before: f32,
    bold: bool,
    grey: u8,
    left: f32,
    /// Lines that must fit below, so that a heading does not end a page.
    room: f32,
}

/// Something to draw: text with its baseline, or the bar beside a quote.
enum Mark {
    Text { x: f32, y: f32, size: f32, grey: u8, span: Span },
    Bar { x: f32, y: f32, tall: f32 },
}

fn no_font() -> Fault {
    user("error.no_font")
}

fn weight(bold: bool) -> u16 {
    if bold { 700 } else { 400 }
}

fn is_cjk(letter: &str) -> bool {
    letter.chars().next().is_some_and(|c| matches!(c as u32, 0x2e80..=0x2fdf | 0x3000..=0x30ff | 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xf900..=0xfaff | 0xff00..=0xffef | 0x20000..=0x3ffff))
}

const NOT_FIRST: &str = "、。，．！？：；）」』】〕〉》”’…‥・ー～々ぁぃぅぇぉっゃゅょゎァィゥェォッャュョヮヵヶ!?.,:;)]}%％»";
const NOT_LAST: &str = "（「『【〔〈《“‘([{«￥＄";

/// Whether a line may end between two letters.
fn may_break(before: &str, after: &str) -> bool {
    let holds = |c: char| matches!(c, '\u{a0}' | '\u{202f}' | '\u{2060}');
    let blank = |l: &str| l.chars().all(|c| c.is_whitespace() && !holds(c));
    if blank(after) || after.contains(holds) || before.contains(holds) {
        return false;
    }
    blank(before) || ((is_cjk(before) || is_cjk(after)) && !NOT_FIRST.contains(after) && !NOT_LAST.contains(before))
}

/// How wide a text is at size 1, by language and weight. None when no font has a letter of it.
type Measure = fn(&str, u16, &str) -> Option<f32>;

/// Text cut into lines no wider than `wide`.
struct Setter<'a> {
    lang: &'a str,
    measure: Measure,
    widths: HashMap<(String, bool), f32>,
}

impl Setter<'_> {
    fn width(&mut self, text: &str, bold: bool) -> Out<f32> {
        let key = (text.to_string(), bold);
        if let Some(known) = self.widths.get(&key) {
            return Ok(*known);
        }
        let wide = (self.measure)(self.lang, weight(bold), text).ok_or_else(no_font)?;
        self.widths.insert(key, wide);
        Ok(wide)
    }

    fn set(&mut self, spans: &[Span], size: f32, wide: f32) -> Out<Vec<Vec<Span>>> {
        let whole: String = spans.iter().map(|s| s.0.as_str()).collect();
        let ends: Vec<usize> = spans.iter().scan(0, |at, s| { *at += s.0.len(); Some(*at) }).collect();
        let letters: Vec<(usize, &str)> = whole.grapheme_indices(true).collect();
        let look = |at: usize| spans.get(ends.partition_point(|e| *e <= at)).map_or((false, false), |s| (s.1, s.2));
        let mut out: Vec<Vec<Span>> = vec![vec![]];
        let (mut used, mut from) = (0.0, 0);
        for at in 0..letters.len() {
            if letters.get(at + 1).is_some_and(|next| !may_break(letters[at].1, next.1)) {
                continue;
            }
            let mut pieces: Vec<Span> = vec![];
            for (place, letter) in &letters[from..=at] {
                let (bold, italic) = look(*place);
                let letter = if letter.trim().is_empty() && *letter != "\u{202f}" { " " } else { letter };
                match pieces.last_mut() {
                    Some(last) if (last.1, last.2) == (bold, italic) => last.0.push_str(letter),
                    _ => pieces.push((letter.to_string(), bold, italic)),
                }
            }
            from = at + 1;
            let (mut all, mut seen) = (0.0, 0.0);
            for (n, piece) in pieces.iter().enumerate() {
                let end = if n + 1 == pieces.len() { piece.0.trim_end() } else { &piece.0 };
                seen = all + self.width(end, piece.1)? * size;
                all += self.width(&piece.0, piece.1)? * size;
            }
            if used + seen > wide && used > 0.0 {
                out.push(vec![]);
                used = 0.0;
            }
            if seen <= wide {
                used += all;
                pieces.into_iter().for_each(|p| push(&mut out, p));
                continue;
            }
            // A word longer than a line, such as an address, is cut anywhere.
            for (text, bold, italic) in pieces {
                for letter in text.graphemes(true) {
                    let one = self.width(letter, bold)? * size;
                    if used + one > wide && used > 0.0 {
                        out.push(vec![]);
                        used = 0.0;
                    }
                    used += one;
                    push(&mut out, (letter.to_string(), bold, italic));
                }
            }
        }
        Ok(out)
    }
}

fn push(lines: &mut [Vec<Span>], piece: Span) {
    let Some(line) = lines.last_mut() else { return };
    match line.last_mut() {
        Some(last) if (last.1, last.2) == (piece.1, piece.2) => last.0.push_str(&piece.0),
        _ => line.push(piece),
    }
}

struct Pages<'a> {
    setter: Setter<'a>,
    pages: Vec<Vec<Mark>>,
    y: f32,
}

impl Pages<'_> {
    fn add(&mut self, spans: &[Span], look: &Look, mark: Option<&str>, quote: bool) -> Out<()> {
        let spans: Vec<Span> = spans.iter().map(|(t, b, i)| (t.clone(), *b || look.bold, *i)).collect();
        let lines = self.setter.set(&spans, look.size, A4.0 - SIDE * 2.0 - look.left)?;
        if self.y > TOP {
            self.y += look.before;
        }
        for (n, line) in lines.into_iter().enumerate() {
            let need = if n == 0 { look.room.max(look.tall) } else { look.tall };
            if self.y + need > A4.1 - BOTTOM && self.y > TOP {
                self.pages.push(vec![]);
                self.y = TOP;
            }
            let page = self.pages.last_mut().expect("starts with one");
            let (mut x, y) = (SIDE + look.left, self.y + look.tall / 2.0 + look.size * 0.36);
            if quote {
                page.push(Mark::Bar { x: SIDE, y: self.y, tall: look.tall });
            }
            if let Some(mark) = mark.filter(|_| n == 0) {
                let span = (mark.to_string(), false, false);
                page.push(Mark::Text { x: x - INDENT, y, size: look.size, grey: look.grey, span });
            }
            for span in line {
                let wide = self.setter.width(&span.0, span.1)? * look.size;
                page.push(Mark::Text { x, y, size: look.size, grey: look.grey, span });
                x += wide;
            }
            self.y += look.tall;
        }
        Ok(())
    }
}

fn lay(title: &str, text: &str, headings: bool, lang: &str, measure: Measure) -> Out<Vec<Vec<Mark>>> {
    let mut on = Pages { setter: Setter { lang, measure, widths: HashMap::new() }, pages: vec![vec![]], y: TOP };
    let title: String = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if !title.is_empty() {
        on.add(&[(title, false, false)], &Look { size: 20.0, tall: 28.0, before: 0.0, bold: true, grey: BLACK, left: 0.0, room: 0.0 }, None, false)?;
        on.y += 10.0;
    }
    for line in lines(text, headings) {
        if line.heading {
            on.add(&line.spans, &Look { size: 14.0, tall: 22.0, before: 18.0, bold: true, grey: BLACK, left: 0.0, room: 62.0 }, None, false)?;
            on.y += 3.0;
            continue;
        }
        let mark = if line.marks.dot { Some("•".to_string()) } else { line.marks.number.map(|n| format!("{n}.")) };
        let left = INDENT * (line.depth + usize::from(mark.is_some())) as f32 + if line.marks.quote { 14.0 } else { 0.0 };
        let look = Look { size: 11.0, tall: 18.5, before: if line.apart { 9.0 } else { 1.0 }, bold: false, grey: if line.marks.quote { GREY } else { BLACK }, left, room: 0.0 };
        on.add(&line.spans, &look, mark.as_deref(), line.marks.quote)?;
    }
    let all = on.pages.len();
    for (n, page) in on.pages.iter_mut().enumerate() {
        let text = format!("{} / {all}", n + 1);
        let wide = on.setter.width(&text, false)? * 9.0;
        page.push(Mark::Text { x: (A4.0 - wide) / 2.0, y: A4.1 - 40.0, size: 9.0, grey: GREY, span: (text, false, false) });
    }
    Ok(on.pages)
}

fn draw(on: &mut Surface, lang: &str, mark: &Mark) -> Out<()> {
    let fill = |grey: u8| Some(Fill { paint: rgb::Color::new(grey, grey, grey).into(), ..Fill::default() });
    match mark {
        Mark::Bar { x, y, tall } => {
            let mut path = PathBuilder::new();
            path.push_rect(Rect::from_xywh(*x, *y, 2.5, *tall).ok_or_else(|| broken("an empty bar"))?);
            on.set_fill(fill(191));
            on.draw_path(&path.finish().ok_or_else(|| broken("an empty path"))?);
        }
        Mark::Text { x, y, size, grey, span: (text, bold, italic) } => {
            on.set_fill(fill(*grey));
            // East Asian fonts have no italic, so every language gets the same slant.
            if *italic {
                on.push_transform(&Transform::from_row(1.0, 0.0, -0.2, 1.0, 0.2 * y, 0.0));
            }
            let mut at = *x;
            for run in fonts::runs(lang, weight(*bold), text).ok_or_else(no_font)? {
                on.draw_glyphs(Point::from_xy(at, *y), &run.glyphs, run.font, text, *size, false);
                at += size * run.width;
            }
            if *italic {
                on.pop();
            }
        }
    }
    Ok(())
}

pub fn pdf(title: &str, text: &str, headings: bool, lang: &str) -> Out<Vec<u8>> {
    if !fonts::any() {
        return Err(no_font());
    }
    let mut document = Document::new();
    for page in lay(title, text, headings, lang, fonts::width)? {
        let mut sheet = document.start_page_with(PageSettings::from_wh(A4.0, A4.1).ok_or_else(|| broken("page size"))?);
        let mut on = sheet.surface();
        for mark in &page {
            draw(&mut on, lang, mark)?;
        }
        on.finish();
        sheet.finish();
    }
    document.set_metadata(Metadata::new().language(lang.to_string()).title(title.to_string()));
    document.finish().map_err(|e| broken(&format!("{e:?}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "## 여는 말\n**불은** 가장 *세게* & <뒤>\n[화면: 달걀]\n\n> 인용\n- 하나\n  - 안쪽\n1. 첫째\n2. 둘째\n\n5. 다섯째\n끝";

    #[test]
    fn plain_text_has_no_marks() {
        assert_eq!(plain(TEXT, true), "여는 말\n불은 가장 세게 & <뒤>\n[화면: 달걀]\n\n인용\n하나\n안쪽\n첫째\n둘째\n\n다섯째\n끝");
        assert_eq!(plain("## 가\n\n나\n\n## 다\n라", false), "나\n\n라");
        assert_eq!((plain("", true), plain("## 가", false)), (String::new(), String::new()));
    }

    #[test]
    fn file_names_are_safe() {
        assert_eq!(file_name("왜? 달걀/7분: \"끝\"", "대본", "pdf"), "왜- 달걀-7분- -끝-.pdf");
        for title in ["", "  ", "???", "...", "con"] {
            assert_eq!(file_name(title, "대본", "docx"), "대본.docx", "{title}");
        }
        assert_eq!(file_name(&"가".repeat(80), "대본", "txt").chars().count(), 64);
        assert_eq!(file_name(".숨김\n이름. ", "대본", "txt"), "숨김-이름.txt");
        assert_eq!(file_name(&format!("{}👩‍🍳", "가".repeat(58)), "x", "txt"), format!("{}.txt", "가".repeat(58)));
    }

    fn part(file: &[u8], name: &str) -> String {
        std::io::read_to_string(zip::ZipArchive::new(Cursor::new(file)).unwrap().by_name(name).unwrap()).unwrap()
    }

    #[test]
    fn a_word_file_keeps_its_shape() {
        let file = docx("달걀 & 물\u{1}", TEXT, true, "ko").unwrap();
        assert_eq!(files::text_of("a.docx", &file).unwrap(), "달걀 & 물\n여는 말\n불은 가장 세게 & <뒤>\n[화면: 달걀]\n인용\n하나\n안쪽\n첫째\n둘째\n다섯째\n끝");
        let body = part(&file, "word/document.xml");
        for (mark, times) in [("w:val=\"Title\"", 1), ("w:val=\"Heading1\"", 1), ("w:val=\"Quote\"", 1), ("<w:b/>", 1), ("<w:i/>", 1), ("<w:numId w:val=\"1\"/>", 2), ("<w:ilvl w:val=\"1\"/>", 1), ("<w:numId w:val=\"2\"/>", 2), ("<w:numId w:val=\"3\"/>", 1)] {
            assert_eq!(body.matches(mark).count(), times, "{mark}");
        }
        assert!(part(&file, "word/numbering.xml").contains("<w:startOverride w:val=\"5\"/>"));
        for (lang, font) in [("ko", "Malgun Gothic"), ("ja", "Yu Gothic"), ("zh-Hans", "Microsoft YaHei")] {
            let file = docx("a", "b", true, lang).unwrap();
            assert!(part(&file, "word/styles.xml").contains(&format!("w:eastAsia=\"{}\"", east(lang).0.0)));
            assert!(part(&file, "word/fontTable.xml").contains(font));
            for name in ["[Content_Types].xml", "_rels/.rels", "word/_rels/document.xml.rels", "word/styles.xml", "word/numbering.xml", "word/fontTable.xml", "docProps/core.xml"] {
                roxmltree::Document::parse(&part(&file, name)).unwrap();
            }
        }
        assert!(!part(&docx("a", TEXT, false, "ko").unwrap(), "word/document.xml").contains("여는 말"));
    }

    fn drawn(page: &[Mark]) -> Vec<(f32, f32, &str)> {
        page.iter().filter_map(|m| if let Mark::Text { x, y, span, .. } = m { Some((*x, *y, span.0.as_str())) } else { None }).collect()
    }

    /// Widths that are the same on every computer, whatever fonts it has.
    fn even(_: &str, _: u16, text: &str) -> Option<f32> {
        Some(text.chars().map(|c| if c.is_ascii() { 0.5 } else { 1.0 }).sum())
    }

    #[test]
    fn long_texts_go_on_to_the_next_page() {
        // More lines before it each time, so that the heading comes to every place of a page, its foot too.
        for before in 0..40 {
            let long = format!("{}## 절\n{}", "줄\n".repeat(before), "달걀을 냉장고에서 꺼내 바로 끓는 물에 넣고 시간을 재요. ".repeat(100));
            let pages = lay("제목", &long, true, "ko", even).unwrap();
            assert!(pages.len() > 1);
            for page in &pages {
                let texts = drawn(page);
                assert!(texts.iter().all(|(x, y, _)| *x >= SIDE && *y > TOP && *y < A4.1 - 30.0));
                let (last, number) = (texts[texts.len() - 2].2, texts[texts.len() - 1].2);
                assert!(last != "절" && number.ends_with(&format!("/ {}", pages.len())));
            }
        }
    }

    /// A Linux computer may have fonts and none with Korean letters: such a text is refused, never drawn as boxes.
    #[test]
    fn a_pdf_is_made_only_with_fonts_that_have_its_letters() {
        for (lang, text, word) in [("en", "Boil the eggs for seven minutes. ", "seven"), ("ko", "달걀을 냉장고에서 꺼내요. ", "냉장고")] {
            let long = text.repeat(400);
            match (pdf(word, &long, true, lang), fonts::width(lang, 400, text).and(fonts::width(lang, 700, word))) {
                (Ok(file), Some(_)) => assert!(file.starts_with(b"%PDF") && files::text_of("a.pdf", &file).unwrap().contains(word), "{lang}"),
                (made, has) => assert_eq!((made.unwrap_err().1.as_str(), has), ("error.no_font", None), "{lang}"),
            }
        }
        assert_eq!(pdf("a", "\u{10fffd}", true, "ko").unwrap_err().1, "error.no_font");
        assert_eq!(pdf("", "", true, "en").is_ok(), fonts::any());
    }

    #[test]
    fn lines_break_where_people_break_them() {
        let set = |lang: &'static str, text: &str, wide: f32| -> Vec<String> {
            let lines = Setter { lang, measure: even, widths: HashMap::new() }.set(&[(text.to_string(), false, false)], 10.0, wide).unwrap();
            lines.into_iter().map(|l| l.into_iter().map(|s| s.0).collect()).collect()
        };
        assert_eq!(set("ko", "달걀을 삶아요", 35.0), ["달걀을 ", "삶아요"]);
        for letters in 3..9 {
            let ja = set("ja", "卵を茹でました。「はい」と言いました。", letters as f32 * 10.0 + 2.0);
            assert!(ja.len() > 2 && ja.iter().all(|l| !l.starts_with(['。', '」']) && !l.ends_with('「')), "{ja:?}");
        }
        let url = format!("https://example.com/{}", "a".repeat(80));
        let cut = set("en", &format!("see {url} now"), 100.0);
        assert!(cut.len() > 3 && cut.concat() == format!("see {url} now"));
        let fr = set("fr", "non oui\u{a0}! non", 45.0);
        assert!(fr.iter().any(|l| l.contains("oui !") || l.contains("oui\u{a0}!")), "{fr:?}");
    }

    /// Leaves the files in the folder that `PAPER_OUT` names, to be looked at.
    #[test]
    fn files_to_look_at() {
        let Ok(folder) = std::env::var("PAPER_OUT") else { return };
        let more = "\n\n> 인용 引用 citation\n\n- 하나 *기울임 italic*\n  - **굵게 bold** ***둘 다***\n1. 😀 👩‍🍳 🇰🇷 ❤️ ①\n2. [화면: 달걀]\n\nhttps://example.com/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        for (lang, title, text) in [
            ("ko", "반숙 달걀, 1분 차이로 달라지는 것", "## 여는 말\n반숙 달걀이 어려운 건 솜씨 때문이 아니에요. 딱 **1분** 때문이에요. 같은 날 산 달걀 다섯 개를 1분씩 다르게 삶아 봤어요. 불도 같고 냄비도 같았는데, 시간만 달랐어요."),
            ("ja", "半熟卵、1分の差で変わること", "## はじめに\n半熟卵が難しいのは腕のせいではありません。たった**1分**のせいです。同じ日に買った卵を五つ、1分ずつ変えて茹でてみました。「火」も「鍋」も同じなのに、時間だけが違いました。直骨海"),
            ("zh-Hans", "溏心蛋：一分钟的差别", "## 开场\n溏心蛋难做，不是因为手艺，而是因为**一分钟**。我们把同一天买的五个鸡蛋，每个相差一分钟煮好。火一样，锅也一样，只有时间不同。直骨海“引号”，你看！"),
            ("fr", "L’œuf mollet, à une minute près", "## Accroche\nL’œuf mollet n’est pas une question de talent. Tout se joue à **une minute** près : même jour, même casserole, même feu… Et 1\u{202f}200 essais, c’est où ? Ça alors !"),
            ("en", "Soft-boiled eggs: one minute apart", "## Hook\nSoft-boiled eggs are not hard because of skill. It is just **one minute**. We bought five eggs on the same day and boiled each a minute longer."),
            ("es", "El huevo pasado por agua", "## Gancho\n¿Por qué es difícil? No es la mano, es **un minuto**. El niño comió señor."),
            ("pt-BR", "Ovo mole, um minuto de diferença", "## Abertura\nNão é questão de talento: é **um minuto**. Coração, pão, às vezes."),
            ("hi", "अंडा उबालने का सही समय", "## शुरुआत\nअंडा उबालना मुश्किल नहीं है, बस **एक मिनट** का फ़र्क़ है। हमने पाँच अंडे ख़रीदे और हिन्दी में प्रयोग किया। AI और 7 मिनट।"),
            ("vi", "Trứng lòng đào, chỉ khác một phút", "## Mở đầu\nTrứng lòng đào không khó vì tay nghề. Chỉ là **một phút** thôi. Những quả trứng được luộc khác nhau."),
        ] {
            let text = format!("{text}{more}\n\n{}", format!("{text}\n\n").repeat(5));
            let at = std::path::Path::new(&folder);
            std::fs::write(at.join(format!("{lang}.pdf")), pdf(title, &text, true, lang).unwrap()).unwrap();
            std::fs::write(at.join(format!("{lang}.docx")), docx(title, &text, true, lang).unwrap()).unwrap();
        }
    }
}
