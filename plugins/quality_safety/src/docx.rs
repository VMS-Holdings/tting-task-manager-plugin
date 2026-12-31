//! The blocks of `paper` as a Word file.
use crate::paper::{Block, Picture, Tone};
use std::fmt::Write as _;
use std::io::{Cursor, Write};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

const XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const TYPES: &str = "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"png\" ContentType=\"image/png\"/><Default Extension=\"jpg\" ContentType=\"image/jpeg\"/><Default Extension=\"webp\" ContentType=\"image/webp\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/><Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/></Types>";
const RELS: &str = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>";
const STYLES: &str = "<w:styles xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:docDefaults><w:rPrDefault><w:rPr><w:sz w:val=\"20\"/><w:szCs w:val=\"20\"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after=\"60\" w:line=\"288\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/></w:style><w:style w:type=\"paragraph\" w:styleId=\"Title\"><w:name w:val=\"Title\"/><w:basedOn w:val=\"Normal\"/><w:rPr><w:b/><w:sz w:val=\"36\"/></w:rPr></w:style><w:style w:type=\"paragraph\" w:styleId=\"Heading1\"><w:name w:val=\"heading 1\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:keepNext/><w:spacing w:before=\"280\" w:after=\"80\"/><w:outlineLvl w:val=\"0\"/></w:pPr><w:rPr><w:b/><w:sz w:val=\"25\"/></w:rPr></w:style></w:styles>";
/// The width between the margins, in twentieths of a point.
const WIDE: f32 = 9638.0;
const EMU: f32 = 12_700.0;

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            '\n' => out += "</w:t><w:br/><w:t xml:space=\"preserve\">",
            '\t' | ' '..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'.. => out.push(c),
            _ => {}
        }
    }
    out
}

fn run(words: &str, bold: bool, tone: Tone) -> String {
    format!("<w:r><w:rPr>{}<w:color w:val=\"{}\"/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>", if bold { "<w:b/>" } else { "" }, &tone.color()[1..], esc(words))
}

fn para(style: &str, runs: &str) -> String {
    let style = if style.is_empty() { String::new() } else { format!("<w:pPr><w:pStyle w:val=\"{style}\"/></w:pPr>") };
    format!("<w:p>{style}{runs}</w:p>")
}

fn table(parts: &[f32], rows: &[Vec<String>], head: bool) -> String {
    let whole: f32 = parts.iter().sum();
    let wide: Vec<i64> = parts.iter().map(|p| (WIDE * p / whole) as i64).collect();
    let borders: String = ["top", "bottom", "insideH"].map(|n| format!("<w:{n} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"D9DDE1\"/>")).concat();
    let grid: String = wide.iter().map(|w| format!("<w:gridCol w:w=\"{w}\"/>")).collect();
    let mut body = String::new();
    for (i, r) in rows.iter().enumerate() {
        let first = head && i == 0;
        body += if first { "<w:tr><w:trPr><w:tblHeader/></w:trPr>" } else { "<w:tr>" };
        for (n, w) in wide.iter().enumerate() {
            let shade = if first { "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"F3F5F6\"/>" } else { "" };
            let words = r.get(n).map(String::as_str).unwrap_or_default();
            let _ = write!(body, "<w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/>{shade}</w:tcPr>{}</w:tc>", para("", &run(words, first, Tone::Plain)));
        }
        body += "</w:tr>";
    }
    format!("<w:tbl><w:tblPr><w:tblW w:w=\"{}\" w:type=\"dxa\"/><w:tblBorders>{borders}</w:tblBorders><w:tblLayout w:type=\"fixed\"/></w:tblPr><w:tblGrid>{grid}</w:tblGrid>{body}</w:tbl><w:p/>", WIDE as i64)
}

#[derive(Default)]
struct Media {
    parts: Vec<(String, Picture)>,
}

impl Media {
    fn put(&mut self, p: &Picture, most: (f32, f32)) -> String {
        let Some((w, h)) = crate::pdf::picture_size(p) else { return String::new() };
        let kind = match p.first() {
            Some(0x89) => "png",
            Some(b'R') => "webp",
            _ => "jpg",
        };
        let n = self.parts.len() + 1;
        self.parts.push((format!("p{n}.{kind}"), p.clone()));
        let by = (most.0 / w).min(most.1 / h);
        let (cx, cy) = ((w * by * EMU) as i64, (h * by * EMU) as i64);
        format!(
            "<w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:docPr id=\"{n}\" name=\"p{n}\"/><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic><pic:nvPicPr><pic:cNvPr id=\"{n}\" name=\"p{n}\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"p{n}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"
        )
    }
}

fn block(b: &Block, media: &mut Media) -> String {
    match b {
        Block::Title(title, sub) => para("Title", &run(title, true, Tone::Plain)) + &para("", &run(sub, false, Tone::Quiet)),
        Block::Mark(words, tone) => para("", &run(words, true, *tone)),
        Block::Facts(facts) => {
            let rows: Vec<Vec<String>> = facts.iter().filter(|f| !f.1.trim().is_empty()).map(|(a, b)| vec![a.clone(), b.clone()]).collect();
            if rows.is_empty() { String::new() } else { table(&[1.0, 3.6], &rows, false) }
        }
        Block::Head(words) => para("Heading1", &run(words, true, Tone::Plain)),
        Block::Text(words) => para("", &run(words, false, Tone::Plain)),
        Block::Answer { ask, said, tone, more } => {
            let more: String = more.iter().filter(|m| !m.trim().is_empty()).map(|m| para("", &run(m, false, Tone::Quiet))).collect();
            para("", &(run(&format!("{ask}  "), false, Tone::Plain) + &run(said, true, *tone))) + &more
        }
        Block::Table(parts, rows) => table(parts, rows, true),
        Block::Photos(photos) => photos.iter().map(|(p, words)| para("", &media.put(p, (300.0, 220.0))) + &para("", &run(words, false, Tone::Quiet))).collect(),
        Block::Sign { who, at, drawn } => {
            let picture = drawn.as_ref().map(|p| para("", &media.put(p, (200.0, 60.0)))).unwrap_or_default();
            para("", &(run(&format!("{who}  "), true, Tone::Plain) + &run(at, false, Tone::Quiet))) + &picture
        }
    }
}

pub fn write(blocks: &[Block]) -> Result<Vec<u8>, String> {
    let mut media = Media::default();
    let body: String = blocks.iter().map(|b| block(b, &mut media)).collect();
    let document = format!(
        "{XML}<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><w:body>{body}<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" w:left=\"1134\" w:header=\"567\" w:footer=\"567\" w:gutter=\"0\"/></w:sectPr></w:body></w:document>"
    );
    let kind = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let pictures: String = media.parts.iter().enumerate().map(|(i, (name, _))| format!("<Relationship Id=\"p{}\" Type=\"{kind}/image\" Target=\"media/{name}\"/>", i + 1)).collect();
    let links = format!("{XML}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{kind}/styles\" Target=\"styles.xml\"/>{pictures}</Relationships>");
    let mut zip = ZipWriter::new(Cursor::new(vec![]));
    let look = SimpleFileOptions::default();
    let mut put = |name: &str, bytes: &[u8]| zip.start_file(name, look).map_err(|e| e.to_string()).and_then(|()| zip.write_all(bytes).map_err(|e| e.to_string()));
    put("[Content_Types].xml", format!("{XML}{TYPES}").as_bytes())?;
    put("_rels/.rels", format!("{XML}{RELS}").as_bytes())?;
    put("word/document.xml", document.as_bytes())?;
    put("word/styles.xml", format!("{XML}{STYLES}").as_bytes())?;
    put("word/_rels/document.xml.rels", links.as_bytes())?;
    for (name, picture) in &media.parts {
        put(&format!("word/media/{name}"), picture)?;
    }
    zip.finish().map(Cursor::into_inner).map_err(|e| e.to_string())
}
