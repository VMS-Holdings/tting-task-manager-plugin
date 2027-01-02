//! Writes pages as a DOCX file: a zip of a few XML parts. A4, tables with lines, and a Korean font by its name.
use crate::out::{Block, Cell};
use plugin_kit::rpc::{Fault, Out, user};
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;

/// Twentieths of a point: A4 without margins of 2 cm.
const WIDTH: usize = 11906 - 2 * 1134;

const TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>"#;
const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
const DOC_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#;
const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="맑은 고딕" w:hAnsi="맑은 고딕" w:eastAsia="맑은 고딕"/><w:sz w:val="18"/><w:szCs w:val="18"/><w:lang w:val="ko-KR" w:eastAsia="ko-KR"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:before="0" w:after="0"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style><w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/><w:basedOn w:val="Normal"/><w:pPr><w:spacing w:after="240"/><w:jc w:val="center"/></w:pPr><w:rPr><w:b/><w:sz w:val="32"/><w:szCs w:val="32"/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:pPr><w:keepNext/><w:spacing w:before="240" w:after="80"/><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:b/><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr></w:style></w:styles>"#;

fn failed(e: impl std::fmt::Display) -> Fault {
    eprintln!("docx: {e}");
    user("error.failed")
}
/// Escaped, without the control characters XML has no place for.
fn esc(s: &str) -> String {
    let clean: String = s.chars().filter(|c| !c.is_control() && !matches!(c, '\u{fffe}' | '\u{ffff}')).collect();
    quick_xml::escape::escape(clean).into_owned()
}
fn runs(text: &str, props: &str) -> String {
    let lines: Vec<String> = text.split('\n').map(|l| format!(r#"<w:t xml:space="preserve">{}</w:t>"#, esc(l))).collect();
    format!("<w:r>{props}{}</w:r>", lines.join("<w:br/>"))
}
fn paragraph(text: &str, style: &str, props: &str) -> String {
    let style = if style.is_empty() { r#"<w:pPr><w:spacing w:before="60" w:after="60"/></w:pPr>"#.into() } else { format!(r#"<w:pPr><w:pStyle w:val="{style}"/></w:pPr>"#) };
    format!("<w:p>{style}{}</w:p>", runs(text, props))
}

/// The cells of each row by the column they stand in. `None`: the cell above goes on, over so many columns.
fn grid(rows: &[Vec<Cell>]) -> Vec<Vec<(usize, usize, Option<&Cell>)>> {
    // Column → rows still covered from above, and how wide.
    let mut open: Vec<(usize, usize, usize)> = vec![];
    let mut out = vec![];
    for row in rows {
        let mut line = vec![];
        let mut next = vec![];
        let mut col = 0;
        let mut cells = row.iter().peekable();
        loop {
            if let Some(i) = open.iter().position(|o| o.0 == col) {
                let (at, left, wide) = open.remove(i);
                line.push((at, wide, None));
                if left > 1 { next.push((at, left - 1, wide)) }
                col += wide;
                continue;
            }
            let Some(c) = cells.next() else { break };
            let wide = c.cols.max(1);
            line.push((col, wide, Some(c)));
            if c.rows > 1 { next.push((col, c.rows - 1, wide)) }
            col += wide;
        }
        open = next;
        out.push(line);
    }
    out
}
/// How wide each column is, by the longest text that stands in it alone.
fn widths(lines: &[Vec<(usize, usize, Option<&Cell>)>]) -> Vec<usize> {
    let n = lines.iter().flatten().map(|(col, wide, _)| col + wide).max().unwrap_or(1);
    let mut need = vec![5; n];
    for (col, wide, cell) in lines.iter().flatten() {
        if let (1, Some(c)) = (wide, cell) {
            need[*col] = need[*col].max(c.v.chars().count().min(24));
        }
    }
    let all: usize = need.iter().sum();
    need.iter().map(|w| w * WIDTH / all).collect()
}
fn table(rows: &[Vec<Cell>]) -> String {
    let lines = grid(rows);
    let widths = widths(&lines);
    let edge = |side: &str| format!(r#"<w:{side} w:val="single" w:sz="4" w:space="0" w:color="808080"/>"#);
    let edges: String = ["top", "left", "bottom", "right", "insideH", "insideV"].map(edge).concat();
    let columns: String = widths.iter().map(|w| format!(r#"<w:gridCol w:w="{w}"/>"#)).collect();
    let mut out = format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="{WIDTH}" w:type="dxa"/><w:tblBorders>{edges}</w:tblBorders><w:tblLayout w:type="fixed"/><w:tblCellMar><w:left w:w="70" w:type="dxa"/><w:right w:w="70" w:type="dxa"/></w:tblCellMar></w:tblPr><w:tblGrid>{columns}</w:tblGrid>"#
    );
    for (i, line) in lines.iter().enumerate() {
        // The headings are written again on every page of a long list.
        let head = i == 0 && rows.len() > 10 && rows[0].iter().all(|c| c.th && c.rows < 2);
        out.push_str(if head { "<w:tr><w:trPr><w:cantSplit/><w:tblHeader/></w:trPr>" } else { "<w:tr>" });
        for (col, wide, cell) in line {
            let w: usize = widths[*col..col + wide].iter().sum();
            let span = if *wide > 1 { format!(r#"<w:gridSpan w:val="{wide}"/>"#) } else { String::new() };
            let merge = match cell { None => "<w:vMerge/>", Some(c) if c.rows > 1 => r#"<w:vMerge w:val="restart"/>"#, _ => "" };
            let fill = match cell { Some(c) if c.th => r#"<w:shd w:val="clear" w:color="auto" w:fill="F0F0F0"/>"#, Some(c) if c.open => r#"<w:shd w:val="clear" w:color="auto" w:fill="FFF6CC"/>"#, _ => "" };
            let place = match cell { Some(c) if c.n => r#"<w:pPr><w:jc w:val="right"/></w:pPr>"#, Some(c) if c.th => r#"<w:pPr><w:jc w:val="center"/></w:pPr>"#, _ => "" };
            let text = cell.map_or(String::new(), |c| runs(&c.v, if c.th { "<w:rPr><w:b/></w:rPr>" } else { "" }));
            out.push_str(&format!(r#"<w:tc><w:tcPr><w:tcW w:w="{w}" w:type="dxa"/>{span}{merge}{fill}<w:vAlign w:val="center"/></w:tcPr><w:p>{place}{text}</w:p></w:tc>"#));
        }
        out.push_str("</w:tr>");
    }
    // Two tables without a paragraph between them become one.
    out + r#"</w:tbl><w:p><w:pPr><w:spacing w:line="120" w:lineRule="exact"/></w:pPr></w:p>"#
}

pub fn write(pages: &[Vec<Block>]) -> Out<Vec<u8>> {
    let mut body = String::new();
    for (i, page) in pages.iter().enumerate() {
        if i > 0 {
            body.push_str(r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#);
        }
        for b in page {
            body.push_str(&match b {
                Block::Title(s) => paragraph(s, "Title", ""),
                Block::Head(s) => paragraph(s, "Heading1", ""),
                Block::Text(s) => paragraph(s, "", ""),
                Block::Table(rows) => table(rows),
            });
        }
    }
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1134" w:right="1134" w:bottom="1134" w:left="1134" w:header="567" w:footer="567" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    );
    let mut z = zip::ZipWriter::new(Cursor::new(vec![]));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, text) in [("[Content_Types].xml", TYPES), ("_rels/.rels", RELS), ("word/document.xml", &document), ("word/_rels/document.xml.rels", DOC_RELS), ("word/styles.xml", STYLES)] {
        z.start_file(name, options).map_err(failed)?;
        z.write_all(text.as_bytes()).map_err(failed)?;
    }
    Ok(z.finish().map_err(failed)?.into_inner())
}
