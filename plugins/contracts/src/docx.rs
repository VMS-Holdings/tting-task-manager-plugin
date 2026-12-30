//! Word files in and out. Heads, lists, tables, bold and the like stay; pictures, heads and feet of pages do not.
use crate::doc::{Block, Doc, Span, dress};
use crate::rpc::{Fault, Out, user};
use roxmltree::{Document, Node, ParsingOptions};
use std::collections::HashMap;
use std::io::{Cursor, Read, Write};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

/// Words of one part of a file. A small file can unpack into a huge one.
const MAX_PART: u64 = 60 * 1024 * 1024;
const DEEP: usize = 40;
/// Twentieths of a point for one step in.
const STEP: i64 = 425;

fn part(zip: &mut ZipArchive<Cursor<&[u8]>>, name: &str) -> Option<String> {
    let mut out = vec![];
    zip.by_name(name).ok()?.take(MAX_PART + 1).read_to_end(&mut out).ok()?;
    (out.len() as u64 <= MAX_PART).then(|| String::from_utf8_lossy(&out).trim_start_matches('\u{feff}').to_string())
}

fn parse(text: &str) -> Option<Document<'_>> {
    Document::parse_with_options(text, ParsingOptions { allow_dtd: false, nodes_limit: 5_000_000, ..ParsingOptions::default() }).ok()
}

fn kid<'a>(n: Node<'a, 'a>, name: &str) -> Option<Node<'a, 'a>> {
    n.children().find(|c| c.tag_name().name() == name)
}
fn attr<'a>(n: Node<'a, 'a>, name: &str) -> Option<&'a str> {
    n.attributes().find(|a| a.name() == name).map(|a| a.value())
}
fn val<'a>(n: Node<'a, 'a>, name: &str) -> Option<&'a str> {
    kid(n, name).and_then(|k| attr(k, "val"))
}
/// `<w:b/>` is on, `<w:b w:val="0"/>` is off.
fn on(n: Node, name: &str) -> Option<bool> {
    kid(n, name).map(|k| !matches!(attr(k, "val"), Some("0" | "false" | "none" | "off")))
}

#[derive(Clone, Default)]
struct Style {
    level: Option<usize>,
    title: bool,
    bold: bool,
    num: Option<(String, usize)>,
    align: String,
}

fn align(v: Option<&str>) -> Option<String> {
    Some(match v? {
        "center" => "c".into(),
        "right" | "end" => "r".into(),
        "both" | "distribute" => "j".into(),
        _ => String::new(),
    })
}

fn num_of(p: Node) -> Option<(Option<String>, Option<usize>)> {
    let n = kid(p, "numPr")?;
    Some((val(n, "numId").map(String::from), val(n, "ilvl").and_then(|v| v.parse().ok())))
}

fn styles(xml: &str) -> HashMap<String, Style> {
    let Some(d) = parse(xml) else { return HashMap::new() };
    let raw: HashMap<&str, Node> = d.root_element().children().filter(|n| n.tag_name().name() == "style").filter_map(|n| Some((attr(n, "styleId")?, n))).collect();
    let mut out = HashMap::new();
    for id in raw.keys() {
        let mut chain = vec![];
        let mut at = Some(*id);
        while let Some(n) = at.and_then(|i| raw.get(i)).filter(|_| chain.len() < DEEP) {
            chain.push(*n);
            at = val(*n, "basedOn");
        }
        let mut s = Style::default();
        for n in chain.into_iter().rev() {
            let name = val(n, "name").unwrap_or_default().to_lowercase();
            s.title |= name == "title";
            if let Some(l) = name.strip_prefix("heading ").and_then(|l| l.parse::<usize>().ok()) {
                s.level = Some(l);
            }
            if let Some(p) = kid(n, "pPr") {
                if let Some(l) = val(p, "outlineLvl").and_then(|l| l.parse::<usize>().ok()).filter(|l| *l < 9) {
                    s.level = Some(l + 1);
                }
                if let Some((id, level)) = num_of(p) {
                    let id = id.or(s.num.take().map(|n| n.0));
                    s.num = id.map(|id| (id, level.unwrap_or(0)));
                }
                if let Some(a) = align(val(p, "jc")) {
                    s.align = a;
                }
            }
            if let Some(b) = kid(n, "rPr").and_then(|r| on(r, "b")) {
                s.bold = b;
            }
        }
        out.insert(id.to_string(), s);
    }
    out
}

#[derive(Clone, Default)]
struct Level {
    kind: String,
    text: String,
    start: u32,
}

#[derive(Default)]
struct Nums {
    /// Number of a list, its kind of list, and levels that start anew.
    nums: HashMap<String, (String, HashMap<usize, u32>)>,
    levels: HashMap<String, Vec<Level>>,
    counts: HashMap<String, Vec<Option<u32>>>,
    begun: Vec<String>,
}

fn nums(xml: &str) -> Nums {
    let mut out = Nums::default();
    let Some(d) = parse(xml) else { return out };
    for n in d.root_element().children() {
        match n.tag_name().name() {
            "abstractNum" => {
                let mut levels = vec![Level::default(); 9];
                for l in n.children().filter(|l| l.tag_name().name() == "lvl") {
                    if let Some(at) = attr(l, "ilvl").and_then(|i| i.parse::<usize>().ok()).filter(|i| *i < 9) {
                        levels[at] = Level {
                            kind: val(l, "numFmt").unwrap_or("decimal").into(),
                            text: val(l, "lvlText").unwrap_or_default().into(),
                            start: val(l, "start").and_then(|s| s.parse().ok()).unwrap_or(1),
                        };
                    }
                }
                out.levels.insert(attr(n, "abstractNumId").unwrap_or_default().into(), levels);
            }
            "num" => {
                let anew = n.children().filter(|o| o.tag_name().name() == "lvlOverride").filter_map(|o| Some((attr(o, "ilvl")?.parse().ok()?, val(o, "startOverride")?.parse().ok()?)));
                out.nums.insert(attr(n, "numId").unwrap_or_default().into(), (val(n, "abstractNumId").unwrap_or_default().into(), anew.collect()));
            }
            _ => {}
        }
    }
    out
}

fn letters(n: u32) -> String {
    let c = char::from(b'a' + ((n.max(1) - 1) % 26) as u8);
    c.to_string().repeat(((n.max(1) - 1) / 26 + 1).min(5) as usize)
}

fn roman(mut n: u32) -> String {
    let mut out = String::new();
    for (v, s) in [(100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")] {
        while n >= v && out.len() < 30 {
            out.push_str(s);
            n -= v;
        }
    }
    out
}

fn chinese(n: u32) -> String {
    let d: Vec<char> = "〇一二三四五六七八九".chars().collect();
    match n {
        0..=9 => d[n as usize].to_string(),
        10..=99 => format!("{}十{}", if n < 20 { String::new() } else { d[(n / 10) as usize].to_string() }, if n.is_multiple_of(10) { String::new() } else { d[(n % 10) as usize].to_string() }),
        _ => n.to_string(),
    }
}

fn counted(kind: &str, n: u32) -> String {
    let nth = |s: &str| s.chars().nth(((n.max(1) - 1) as usize) % s.chars().count()).unwrap_or(' ').to_string();
    match kind {
        "lowerLetter" => letters(n),
        "upperLetter" => letters(n).to_uppercase(),
        "lowerRoman" => roman(n),
        "upperRoman" => roman(n).to_uppercase(),
        "decimalEnclosedCircle" | "decimalEnclosedCircleChinese" if (1..=20).contains(&n) => char::from_u32('①' as u32 + n - 1).unwrap_or('①').to_string(),
        "ganada" => nth("가나다라마바사아자차카타파하"),
        "chosung" => nth("ㄱㄴㄷㄹㅁㅂㅅㅇㅈㅊㅋㅌㅍㅎ"),
        "chineseCounting" | "chineseCountingThousand" | "japaneseCounting" | "ideographDigital" | "taiwaneseCountingThousand" => chinese(n),
        "decimalFullWidth" => n.to_string().chars().map(|c| char::from_u32(c as u32 + 0xFEE0).unwrap_or(c)).collect(),
        "decimalZero" => format!("{n:02}"),
        "aiueoFullWidth" | "aiueo" => nth("アイウエオカキクケコサシスセソ"),
        _ => n.to_string(),
    }
}

impl Nums {
    /// The mark of the next item of a list, and whether it is a plain list a reader can count itself.
    fn next(&mut self, id: &str, level: usize) -> Option<(String, &'static str)> {
        let (kind, anew) = self.nums.get(id)?.clone();
        let levels = self.levels.get(&kind)?.clone();
        let l = levels.get(level)?;
        let counts = self.counts.entry(kind).or_insert_with(|| vec![None; 9]);
        if !self.begun.iter().any(|b| b == id) {
            self.begun.push(id.into());
            for (at, n) in anew.iter().filter(|a| *a.0 < 9) {
                counts[*at] = n.checked_sub(1);
            }
        }
        counts[level] = Some(counts[level].map_or(l.start, |n| n + 1));
        counts[level + 1..].fill(None);
        if l.kind == "bullet" {
            return Some((String::new(), "dot"));
        }
        if l.kind == "none" {
            return None;
        }
        let mut text = l.text.clone();
        for (n, one) in levels.iter().enumerate() {
            text = text.replace(&format!("%{}", n + 1), &counted(&one.kind, counts[n].unwrap_or(one.start)));
        }
        let simple = l.kind == "decimal" && [format!("%{}.", level + 1), format!("%{})", level + 1)].contains(&l.text);
        Some((text, if simple { "num" } else { "" }))
    }
}

struct Reader {
    styles: HashMap<String, Style>,
    nums: Nums,
    out: Vec<Block>,
}

const SKIP: [&str; 8] = ["del", "moveFrom", "drawing", "pict", "object", "instrText", "Fallback", "rPrChange"];

impl Reader {
    /// Words of a paragraph, a new list of spans for each line of it.
    fn runs(&self, n: Node, look: &Span, lines: &mut Vec<Vec<Span>>, deep: usize) {
        for c in n.children().filter(|_| deep < DEEP) {
            let name = c.tag_name().name();
            if SKIP.contains(&name) {
                continue;
            }
            let mut put = |x: &str| {
                if let Some(l) = lines.last_mut() {
                    match l.last_mut() {
                        Some(s) if (s.b, s.i, s.u) == (look.b, look.i, look.u) => s.x.push_str(x),
                        _ => l.push(Span { x: x.into(), ..look.clone() }),
                    }
                }
            };
            match name {
                "r" => {
                    let mut own = look.clone();
                    if let Some(p) = kid(c, "rPr") {
                        if on(p, "vanish") == Some(true) {
                            continue;
                        }
                        own.b = on(p, "b").unwrap_or(look.b);
                        own.i = on(p, "i").unwrap_or(false);
                        own.u = on(p, "u").unwrap_or(false);
                    }
                    self.runs(c, &own, lines, deep + 1);
                }
                "t" => put(&c.text().unwrap_or_default().replace(['\n', '\r'], " ")),
                "tab" if n.tag_name().name() == "r" => put(" "),
                "noBreakHyphen" => put("-"),
                "br" | "cr" => lines.push(vec![]),
                "pPr" | "rPr" => {}
                _ => self.runs(c, look, lines, deep + 1),
            }
        }
    }

    fn paragraph(&mut self, p: Node) {
        let own = kid(p, "pPr");
        let style = own.and_then(|o| val(o, "pStyle")).and_then(|s| self.styles.get(s)).cloned().unwrap_or_default();
        let level = own.and_then(|o| val(o, "outlineLvl")).and_then(|l| l.parse::<usize>().ok()).map_or(style.level, |l| (l < 9).then_some(l + 1));
        let num = match own.and_then(num_of) {
            Some((id, l)) => id.or(style.num.as_ref().map(|n| n.0.clone())).map(|id| (id, l.unwrap_or(0))),
            None => style.num.clone(),
        };
        let mark = num.filter(|n| n.0 != "0").and_then(|(id, l)| self.nums.next(&id, l).map(|(m, k)| (m, k, l)));
        let head = style.title || level.is_some_and(|l| l <= 3);
        let mut lines = vec![vec![]];
        self.runs(p, &Span { b: style.bold && !head, ..Span::default() }, &mut lines, 0);
        let in_by = own.and_then(|o| kid(o, "ind")).and_then(|i| attr(i, "left").or(attr(i, "start"))).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
        let align = own.and_then(|o| align(val(o, "jc"))).unwrap_or(style.align);
        let mut first = true;
        for mut s in lines {
            if s.iter().all(|s| s.x.trim().is_empty()) {
                continue;
            }
            if let Some(f) = s.first_mut() {
                f.x = f.x.trim_start().into();
            }
            if let Some(l) = s.last_mut() {
                l.x = l.x.trim_end().into();
            }
            let mut b = Block { t: if style.title { "h1" } else if head { "h2" } else { "p" }.into(), align: if head { String::new() } else { align.clone() }, s, ..Block::default() };
            match &mark {
                Some((_, kind @ ("dot" | "num"), l)) if !head => {
                    if first {
                        (b.t, b.list, b.indent) = ("li".into(), (*kind).into(), (*l).min(4) as u8);
                    } else {
                        b.indent = (*l + 1).min(4) as u8;
                    }
                }
                Some((m, _, _)) if first && !m.is_empty() => b.s.insert(0, Span { x: format!("{m} "), b: b.s[0].b, ..Span::default() }),
                _ => b.indent = if head { 0 } else { (in_by / STEP as f64).round().clamp(0.0, 4.0) as u8 },
            }
            b.s.retain(|s| !s.x.is_empty());
            self.out.push(b);
            first = false;
        }
        let ruled = own.and_then(|o| kid(o, "pBdr")).is_some_and(|b| kid(b, "bottom").is_some() || kid(b, "top").is_some());
        if first && ruled {
            self.out.push(Block { t: "hr".into(), ..Block::default() });
        }
    }

    fn cell(&self, c: Node) -> Vec<Span> {
        let mut out: Vec<Span> = vec![];
        for p in c.descendants().filter(|n| n.tag_name().name() == "p" && !n.ancestors().any(|a| SKIP.contains(&a.tag_name().name()))) {
            let mut lines = vec![vec![]];
            self.runs(p, &Span::default(), &mut lines, 0);
            for l in lines.into_iter().filter(|l| l.iter().any(|s| !s.x.trim().is_empty())) {
                if !out.is_empty() {
                    out.push(Span { x: " ".into(), ..Span::default() });
                }
                out.extend(l);
            }
        }
        out
    }

    fn body(&mut self, n: Node, deep: usize) {
        for c in n.children().filter(|_| deep < DEEP) {
            match c.tag_name().name() {
                "p" => self.paragraph(c),
                "tbl" => {
                    let under = |n: Node<'_, '_>, name: &str| n.ancestors().skip(1).find(|a| matches!(a.tag_name().name(), "tbl" | "tr")).is_some_and(|a| a.tag_name().name() == name);
                    let rows: Vec<Vec<Vec<Span>>> = c
                        .descendants()
                        .filter(|r| r.tag_name().name() == "tr" && r.ancestors().skip(1).find(|a| a.tag_name().name() == "tbl") == Some(c))
                        .map(|r| r.descendants().filter(|t| t.tag_name().name() == "tc" && under(*t, "tr") && t.ancestors().find(|a| a.tag_name().name() == "tr") == Some(r)).map(|t| self.cell(t)).collect())
                        .filter(|r: &Vec<Vec<Span>>| !r.is_empty())
                        .collect();
                    // A table of one cell is only a frame around words.
                    if rows.len() == 1 && rows[0].len() == 1 {
                        for t in c.descendants().filter(|t| t.tag_name().name() == "tc").take(1) {
                            self.body(t, deep + 1);
                        }
                    } else if !rows.is_empty() {
                        self.out.push(Block { t: "table".into(), rows, ..Block::default() });
                    }
                }
                name if SKIP.contains(&name) || name == "sectPr" => {}
                _ if c.is_element() => self.body(c, deep + 1),
                _ => {}
            }
        }
    }
}

pub fn read(bytes: &[u8]) -> Out<Doc> {
    // Word keeps a file with a password in the old container.
    if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        return Err(user("error.file_locked"));
    }
    let broken = || user("error.file_broken");
    let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|_| broken())?;
    let text = part(&mut zip, "word/document.xml").ok_or_else(broken)?;
    let mut r = Reader {
        styles: part(&mut zip, "word/styles.xml").map(|t| styles(&t)).unwrap_or_default(),
        nums: part(&mut zip, "word/numbering.xml").map(|t| nums(&t)).unwrap_or_default(),
        out: vec![],
    };
    let d = parse(&text).ok_or_else(broken)?;
    let body = kid(d.root_element(), "body").ok_or_else(broken)?;
    r.body(body, 0);
    let mut doc = Doc { b: r.out };
    let heads: Vec<usize> = doc.b.iter().enumerate().filter(|(_, b)| b.t == "h1").map(|(n, _)| n).collect();
    heads.into_iter().skip(1).for_each(|n| doc.b[n].t = "h2".into());
    dress(&mut doc);
    Ok(doc)
}

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | ' '..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'.. => out.push(c),
            _ => {}
        }
    }
    out
}

fn run(s: &[Span], bold: bool) -> String {
    s.iter()
        .map(|s| {
            let look = [(s.b || bold, "<w:b/>"), (s.i, "<w:i/>"), (s.u, "<w:u w:val=\"single\"/>")].iter().filter(|l| l.0).map(|l| l.1).collect::<String>();
            format!("<w:r><w:rPr>{look}</w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>", esc(&s.x))
        })
        .collect()
}

fn para(b: &Block, list: usize) -> String {
    let mut p = match b.t.as_str() {
        "h1" => "<w:pStyle w:val=\"Title\"/>".to_string(),
        "h2" => "<w:pStyle w:val=\"Heading1\"/>".to_string(),
        _ => String::new(),
    };
    if b.t == "li" {
        p.push_str(&format!("<w:numPr><w:ilvl w:val=\"{}\"/><w:numId w:val=\"{}\"/></w:numPr>", b.indent, if b.list == "num" { list + 1 } else { 1 }));
    }
    if b.t == "hr" {
        p.push_str("<w:pBdr><w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"1\" w:color=\"999999\"/></w:pBdr>");
    }
    if b.t != "li" && b.indent > 0 {
        p.push_str(&format!("<w:ind w:left=\"{}\"/>", i64::from(b.indent) * STEP));
    }
    if let Some(jc) = [("c", "center"), ("r", "right"), ("j", "both")].iter().find(|a| a.0 == b.align) {
        p.push_str(&format!("<w:jc w:val=\"{}\"/>", jc.1));
    }
    format!("<w:p><w:pPr>{p}</w:pPr>{}</w:p>", run(&b.s, false))
}

fn table(rows: &[Vec<Vec<Span>>]) -> String {
    let wide = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
    let each = 9000 / wide;
    let line = |n: &str| format!("<w:{n} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"999999\"/>");
    let borders: String = ["top", "left", "bottom", "right", "insideH", "insideV"].map(line).concat();
    let grid = format!("<w:gridCol w:w=\"{each}\"/>").repeat(wide);
    let body: String = rows
        .iter()
        .map(|r| {
            let cells: String = (0..wide)
                .map(|n| format!("<w:tc><w:tcPr><w:tcW w:w=\"{each}\" w:type=\"dxa\"/></w:tcPr><w:p>{}</w:p></w:tc>", r.get(n).map(|c| run(c, false)).unwrap_or_default()))
                .collect();
            format!("<w:tr>{cells}</w:tr>")
        })
        .collect();
    format!("<w:tbl><w:tblPr><w:tblW w:w=\"9000\" w:type=\"dxa\"/><w:tblBorders>{borders}</w:tblBorders></w:tblPr><w:tblGrid>{grid}</w:tblGrid>{body}</w:tbl><w:p/>")
}

const NS: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";
const XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

fn numbering(lists: usize) -> String {
    let levels = |num: bool| -> String {
        (0..5)
            .map(|l| {
                let (kind, text) = if num { ("decimal", format!("%{}.", l + 1)) } else { ("bullet", "•".to_string()) };
                format!("<w:lvl w:ilvl=\"{l}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{kind}\"/><w:lvlText w:val=\"{text}\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{}\" w:hanging=\"{STEP}\"/></w:pPr></w:lvl>", (l + 1) * STEP)
            })
            .collect()
    };
    let anew: String = (0..5).map(|l| format!("<w:lvlOverride w:ilvl=\"{l}\"><w:startOverride w:val=\"1\"/></w:lvlOverride>")).collect();
    let nums: String = (0..lists).map(|n| format!("<w:num w:numId=\"{}\"><w:abstractNumId w:val=\"1\"/>{anew}</w:num>", n + 2)).collect();
    format!(
        "{XML}<w:numbering {NS}><w:abstractNum w:abstractNumId=\"0\">{}</w:abstractNum><w:abstractNum w:abstractNumId=\"1\">{}</w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num>{nums}</w:numbering>",
        levels(false),
        levels(true)
    )
}

const TYPES: &str = "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/><Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/><Override PartName=\"/word/numbering.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml\"/></Types>";
const RELS: &str = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>";
const DOC_RELS: &str = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering\" Target=\"numbering.xml\"/></Relationships>";
const STYLES: &str = "<w:docDefaults><w:rPrDefault><w:rPr><w:sz w:val=\"21\"/><w:szCs w:val=\"21\"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after=\"100\" w:line=\"340\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/></w:style><w:style w:type=\"paragraph\" w:styleId=\"Title\"><w:name w:val=\"Title\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:spacing w:after=\"360\"/><w:jc w:val=\"center\"/></w:pPr><w:rPr><w:b/><w:sz w:val=\"32\"/></w:rPr></w:style><w:style w:type=\"paragraph\" w:styleId=\"Heading1\"><w:name w:val=\"heading 1\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:keepNext/><w:spacing w:before=\"240\"/><w:outlineLvl w:val=\"0\"/></w:pPr><w:rPr><w:b/></w:rPr></w:style>";

/// `notes` stand after the paper on a page of their own: a name and words. One without words is a heading.
pub fn write(doc: &Doc, notes: &[(String, String)]) -> Out<Vec<u8>> {
    let mut body = String::new();
    let mut lists = 0;
    let mut open = false;
    for b in &doc.b {
        let num = b.t == "li" && b.list == "num";
        // Points under a numbered item do not end its list.
        if num && !open {
            lists += 1;
        }
        open = num || open && b.t == "li";
        body.push_str(&if b.t == "table" { table(&b.rows) } else { para(b, lists) });
    }
    if !notes.is_empty() {
        body.push_str("<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>");
        for (name, text) in notes {
            let span = |x: &str, b: bool| Span { x: x.into(), b, ..Span::default() };
            body.push_str(&if text.is_empty() { para(&Block::new("h2", name), 0) } else { para(&Block { t: "p".into(), s: vec![span(name, true), span(&format!("  {}", text.replace('\n', " ")), false)], ..Block::default() }, 0) });
        }
    }
    let page = "<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/></w:sectPr>";
    let files = [
        ("[Content_Types].xml", format!("{XML}{TYPES}")),
        ("_rels/.rels", format!("{XML}{RELS}")),
        ("word/document.xml", format!("{XML}<w:document {NS}><w:body>{body}{page}</w:body></w:document>")),
        ("word/_rels/document.xml.rels", format!("{XML}{DOC_RELS}")),
        ("word/styles.xml", format!("{XML}<w:styles {NS}>{STYLES}</w:styles>")),
        ("word/numbering.xml", numbering(lists)),
    ];
    let failed = |_| Fault::from_write();
    let mut zip = ZipWriter::new(Cursor::new(vec![]));
    for (name, text) in files {
        zip.start_file(name, SimpleFileOptions::default()).map_err(|_| Fault::from_write())?;
        zip.write_all(text.as_bytes()).map_err(failed)?;
    }
    Ok(zip.finish().map_err(|_| Fault::from_write())?.into_inner())
}

impl Fault {
    fn from_write() -> Self {
        user("error.failed")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(document: &str, numbering: &str) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(vec![]));
        for (name, text) in [("word/document.xml", format!("<w:document {NS}><w:body>{document}</w:body></w:document>")), ("word/numbering.xml", format!("<w:numbering {NS}>{numbering}</w:numbering>"))] {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn comes_back_the_same() {
        let s = |x: &str| Span { x: x.into(), ..Span::default() };
        let li = |x: &str, list: &str, indent| Block { t: "li".into(), list: list.into(), indent, s: vec![s(x)], ..Block::default() };
        let doc = Doc {
            b: vec![
                Block::new("h1", "계약서 <초안> & \"본\""),
                Block { t: "p".into(), align: "r".into(), indent: 2, s: vec![s("앞 "), Span { b: true, ..s("굵게") }, Span { i: true, u: true, ..s(" 기울임") }], ..Block::default() },
                Block::new("h2", "제1조 (목적)"),
                li("하나", "num", 0),
                li("둘", "num", 0),
                li("속", "num", 1),
                Block::new("p", "사이"),
                li("다시 하나", "num", 0),
                li("점", "dot", 0),
                Block { t: "hr".into(), ..Block::default() },
                Block { t: "table".into(), rows: vec![vec![vec![s("가")], vec![s("나")]], vec![vec![s("1")], vec![Span { b: true, ..s("2") }]]], ..Block::default() },
            ],
        };
        let bytes = write(&doc, &[]).unwrap();
        assert_eq!(read(&bytes).unwrap(), doc);
        let with = read(&write(&doc, &[("코멘트".into(), String::new()), ("제1조".into(), "고쳐\n주세요".into())]).unwrap()).unwrap();
        assert_eq!(with.b.len(), 13);
        assert_eq!(with.b[12].text(), "제1조  고쳐 주세요");
    }

    #[test]
    fn reads_what_word_counts_itself() {
        let p = |num: &str, x: &str| format!("<w:p><w:pPr><w:numPr><w:ilvl w:val=\"{}\"/><w:numId w:val=\"{}\"/></w:numPr></w:pPr><w:r><w:t>{x}</w:t></w:r></w:p>", &num[..1], &num[1..]);
        let lvl = |l: u8, f: &str, t: &str| format!("<w:lvl w:ilvl=\"{l}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{f}\"/><w:lvlText w:val=\"{t}\"/></w:lvl>");
        let numbering = format!("<w:abstractNum w:abstractNumId=\"7\">{}{}{}</w:abstractNum><w:num w:numId=\"3\"><w:abstractNumId w:val=\"7\"/></w:num>", lvl(0, "decimal", "제%1조"), lvl(1, "decimalEnclosedCircle", "%2"), lvl(2, "decimal", "%3."));
        let body = ["<w:p><w:r><w:t>각서</w:t></w:r></w:p>".to_string(), p("03", "(목적)"), p("13", "첫째"), p("13", "둘째"), p("23", "호"), p("03", "(대금)"), p("13", "돈")].concat()
            + "<w:p><w:del><w:r><w:t>지움</w:t></w:r></w:del><w:ins><w:r><w:t>넣음</w:t><w:br/><w:t>다음 줄</w:t></w:r></w:ins></w:p>";
        let d = read(&file(&body, &numbering)).unwrap();
        assert_eq!(d.text(), "각서\n제1조 (목적)\n① 첫째\n② 둘째\n호\n제2조 (대금)\n① 돈\n넣음\n다음 줄");
        assert_eq!((d.b[0].t.as_str(), d.b[1].t.as_str(), d.b[4].list.as_str(), crate::doc::place(&d, 3)), ("h1", "h2", "num", "제1조 2항".into()));
    }

    #[test]
    fn says_why_it_cannot_read() {
        let why = |b: &[u8]| read(b).unwrap_err().1;
        assert_eq!(why(&[0xD0, 0xCF, 0x11, 0xE0, 1, 2]), "error.file_locked");
        assert_eq!(why(b"PK\x03\x04 nothing"), "error.file_broken");
        assert_eq!(why(&file("<w:p>", "")), "error.file_broken");
        assert_eq!(read(&file("", "")).unwrap(), Doc::default());
        let deep = "<w:sdt><w:sdtContent>".repeat(300) + &"</w:sdtContent></w:sdt>".repeat(300);
        assert!(read(&file(&deep, "")).is_ok());
    }
}
