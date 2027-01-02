//! Slides and documents of the office programs: XML files in a zip.
use plugin_kit::rpc::{Out, user};
use roxmltree::{Document, Node, ParsingOptions};
use std::collections::HashMap;
use std::io::{Cursor, Read};

/// What all the parts that are read may unpack to, together.
pub const XML_MAX: u64 = 100 * 1024 * 1024;
const NODES_MAX: u32 = 4_000_000;
const DEEP: usize = 200;

type Rels = HashMap<String, String>;

struct Pack<'a> {
    zip: zip::ZipArchive<Cursor<&'a [u8]>>,
    left: u64,
}

fn broken() -> plugin_kit::rpc::Fault {
    user("error.file_broken")
}

/// Which error a file of the older container deserves.
pub fn why_old(bytes: &[u8]) -> &'static str {
    let holds = |name: &str| {
        let name: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
        bytes.windows(name.len()).any(|w| w == name)
    };
    if holds("EncryptedPackage") {
        "error.file_locked"
    } else if holds("WordDocument") || holds("PowerPoint Document") {
        "error.file_old"
    } else {
        "error.file_type"
    }
}

pub fn read(bytes: &[u8]) -> Out<String> {
    let mut pack = Pack { zip: zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| broken())?, left: XML_MAX };
    if pack.zip.index_for_name("[Content_Types].xml").is_none() {
        return Err(user("error.file_type"));
    }
    let main = pack.rels("")?.into_values().find(|p| ["ppt/presentation.xml", "word/document.xml"].contains(&p.as_str()));
    let main = main.or_else(|| pack.zip.file_names().find(|n| n.starts_with("ppt/presentation") || n.starts_with("word/document")).filter(|n| n.ends_with(".xml")).map(String::from));
    let main = main.ok_or_else(|| user("error.file_type"))?;
    if main.starts_with("ppt/") { slides(&mut pack, &main) } else { document(&mut pack, &main) }
}

impl Pack<'_> {
    fn has(&self, name: &str) -> bool {
        self.zip.index_for_name(name).is_some()
    }

    fn part(&mut self, name: &str) -> Out<String> {
        let file = self.zip.by_name(name).map_err(|e| match e {
            zip::result::ZipError::UnsupportedArchive(zip::result::ZipError::PASSWORD_REQUIRED) => user("error.file_locked"),
            _ => broken(),
        })?;
        let mut xml = Vec::new();
        // The size a file claims may be a lie, so the reading itself is limited.
        let n = file.take(self.left + 1).read_to_end(&mut xml).map_err(|_| broken())? as u64;
        self.left = self.left.checked_sub(n).ok_or_else(|| user("error.file_size"))?;
        Ok(match encoding_rs::Encoding::for_bom(&xml) {
            Some((encoding, _)) => encoding.decode(&xml).0.into_owned(),
            None => String::from_utf8_lossy(&xml).into_owned(),
        })
    }

    /// The parts a part points at, by the name it gives them.
    fn rels(&mut self, of: &str) -> Out<Rels> {
        let (folder, file) = of.rsplit_once('/').unwrap_or(("", of));
        let name = format!("{folder}{}_rels/{file}.rels", if folder.is_empty() { "" } else { "/" });
        if !self.has(&name) {
            return Ok(Rels::new());
        }
        let xml = self.part(&name)?;
        let doc = parse(&xml)?;
        let inside = |n: &Node| n.tag_name().name() == "Relationship" && n.attribute("TargetMode") != Some("External");
        Ok(doc.descendants().filter(inside).filter_map(|n| Some((n.attribute("Id")?.to_string(), resolve(folder, n.attribute("Target")?)))).collect())
    }
}

fn parse(xml: &str) -> Out<Document<'_>> {
    Document::parse_with_options(xml, ParsingOptions { allow_dtd: false, nodes_limit: NODES_MAX, ..ParsingOptions::default() }).map_err(|_| broken())
}

fn resolve(folder: &str, target: &str) -> String {
    let mut path: Vec<&str> = if target.starts_with('/') { vec![] } else { folder.split('/').filter(|p| !p.is_empty()).collect() };
    for step in target.split('/') {
        match step {
            "" | "." => {}
            ".." => {
                path.pop();
            }
            s => path.push(s),
        }
    }
    path.join("/")
}

/// The strict and the usual files differ in their namespaces, so only the names count.
fn attr<'a>(n: Node<'a, '_>, name: &str) -> Option<&'a str> {
    n.attributes().find(|a| a.name() == name).map(|a| a.value())
}
fn kid<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|c| c.tag_name().name() == name)
}
fn find<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    n.descendants().find(|c| c.tag_name().name() == name)
}
fn on(n: Option<Node>) -> bool {
    n.is_some_and(|n| !matches!(attr(n, "val"), Some("0" | "false" | "off")))
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn row(cells: &[String]) -> String {
    let cells: Vec<String> = cells.iter().map(|c| one_line(c).replace('|', "｜")).collect();
    format!("| {} |\n", cells.join(" | "))
}

fn table(out: &mut String, rows: &[Vec<String>]) {
    if rows.iter().flatten().all(|c| c.trim().is_empty()) {
        return;
    }
    out.push('\n');
    rows.iter().for_each(|r| out.push_str(&row(r)));
    out.push('\n');
}

/// Counts of the numbered lists that are open, by level.
#[derive(Default)]
struct Counts(HashMap<(String, usize), usize>);
impl Counts {
    fn next(&mut self, list: &str, level: usize, start: usize) -> usize {
        self.0.retain(|(l, lv), _| l != list || *lv <= level);
        *self.0.entry((list.into(), level)).and_modify(|n| *n += 1).or_insert(start)
    }
}

fn slides(pack: &mut Pack, main: &str) -> Out<String> {
    let xml = pack.part(main)?;
    let doc = parse(&xml)?;
    let rels = pack.rels(main)?;
    let list = find(doc.root(), "sldIdLst");
    let ids: Vec<&str> = list.iter().flat_map(|l| l.children()).filter_map(|n| n.attributes().find(|a| a.name() == "id" && a.namespace().is_some()).map(|a| a.value())).collect();
    let mut out: Vec<String> = vec![];
    for name in ids.iter().filter_map(|id| rels.get(*id)) {
        if !pack.has(name) {
            continue;
        }
        let xml = pack.part(name)?;
        let doc = parse(&xml)?;
        let mut slide = Slide { rels: pack.rels(name)?, ..Slide::default() };
        if let Some(tree) = find(doc.root(), "spTree") {
            slide.shapes(pack, tree, 0)?;
        }
        let title = if slide.title.is_empty() { String::new() } else { format!("# {}\n\n", slide.title) };
        out.push(format!("{title}{}", slide.body.trim()));
    }
    Ok(out.join("\n\n---\n\n"))
}

#[derive(Default)]
struct Slide {
    rels: Rels,
    title: String,
    body: String,
}

impl Slide {
    fn shapes(&mut self, pack: &mut Pack, tree: Node, deep: usize) -> Out<()> {
        if deep > DEEP {
            return Ok(());
        }
        for n in tree.children() {
            match n.tag_name().name() {
                "sp" => self.shape(n),
                "grpSp" => self.shapes(pack, n, deep + 1)?,
                "AlternateContent" => {
                    if let Some(first) = kid(n, "Choice").or_else(|| kid(n, "Fallback")) {
                        self.shapes(pack, first, deep + 1)?;
                    }
                }
                "graphicFrame" => {
                    if let Some(t) = find(n, "tbl") {
                        let cell = |c: Node| if on_flag(c, "hMerge") || on_flag(c, "vMerge") { String::new() } else { kid(c, "txBody").map(|b| said(b, " ")).unwrap_or_default() };
                        let rows: Vec<Vec<String>> = named(t, "tr").map(|r| named(r, "tc").map(cell).collect()).collect();
                        table(&mut self.body, &rows);
                    } else if let Some(name) = find(n, "relIds").and_then(|r| attr(r, "dm")).and_then(|id| self.rels.get(id)).filter(|p| pack.has(p)).cloned() {
                        self.diagram(&pack.part(&name)?)?;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// The words of a diagram are in a part of their own, one point for each shape.
    fn diagram(&mut self, xml: &str) -> Out<()> {
        let doc = parse(xml)?;
        for p in doc.descendants().filter(|n| n.tag_name().name() == "pt").filter_map(|p| kid(p, "t")) {
            let text = one_line(&said(p, " "));
            if !text.is_empty() {
                self.body.push_str(&format!("- {text}\n"));
            }
        }
        self.body.push('\n');
        Ok(())
    }

    fn shape(&mut self, sp: Node) {
        let place = kid(sp, "nvSpPr").and_then(|n| find(n, "ph"));
        let kind = place.map(|p| attr(p, "type").unwrap_or("obj"));
        let Some(body) = kid(sp, "txBody") else { return };
        match kind {
            Some("dt" | "ftr" | "sldNum" | "hdr") => return,
            Some("title" | "ctrTitle") if self.title.is_empty() => {
                self.title = one_line(&said(body, " "));
                return;
            }
            _ => {}
        }
        let listed = matches!(kind, Some("obj" | "body"));
        let mut counts = Counts::default();
        for p in named(body, "p") {
            let text = said(p, "\n");
            if text.trim().is_empty() {
                continue;
            }
            let look = kid(p, "pPr");
            let level = look.and_then(|l| attr(l, "lvl")).and_then(|l| l.parse().ok()).unwrap_or(0usize).min(8);
            let has = |name| look.is_some_and(|l| kid(l, name).is_some());
            if has("buAutoNum") {
                let start = look.and_then(|l| kid(l, "buAutoNum")).and_then(|b| attr(b, "startAt")).and_then(|s| s.parse().ok()).unwrap_or(1);
                let n = counts.next("", level, start);
                self.body.push_str(&format!("{}{n}. {}\n", "  ".repeat(level), one_line(&text)));
            } else if (listed && !has("buNone")) || has("buChar") || has("buBlip") {
                self.body.push_str(&format!("{}- {}\n", "  ".repeat(level), one_line(&text)));
            } else {
                self.body.push_str(text.trim());
                self.body.push('\n');
            }
        }
        self.body.push('\n');
    }
}

fn on_flag(n: Node, name: &str) -> bool {
    matches!(attr(n, name), Some("1" | "true"))
}

fn named<'a, 'i: 'a>(n: Node<'a, 'i>, name: &'static str) -> impl Iterator<Item = Node<'a, 'i>> {
    n.children().filter(move |c| c.tag_name().name() == name)
}

/// The words of drawing paragraphs. `br` stands for a line break inside one.
fn said(n: Node, br: &str) -> String {
    let mut out = String::new();
    for c in n.descendants() {
        match c.tag_name().name() {
            "p" if !out.is_empty() => out.push_str(br),
            "br" => out.push_str(br),
            "t" if c.first_element_child().is_none() => out.push_str(c.text().unwrap_or_default()),
            _ => {}
        }
    }
    out
}

/// What a named style says of the paragraphs that have it.
#[derive(Default, Clone)]
struct Style {
    base: String,
    name: String,
    outline: Option<usize>,
    list: Option<String>,
    level: Option<usize>,
}

struct Doc {
    styles: HashMap<String, Style>,
    /// The number format and the first number, by list and level.
    lists: HashMap<(String, usize), (bool, usize)>,
    counts: Counts,
    out: String,
}

fn document(pack: &mut Pack, main: &str) -> Out<String> {
    let folder = main.rsplit_once('/').map_or("", |(f, _)| f).to_string();
    let mut doc = Doc { styles: HashMap::new(), lists: HashMap::new(), counts: Counts::default(), out: String::new() };
    let styles = format!("{folder}/styles.xml");
    if pack.has(&styles) {
        doc.styles = read_styles(&pack.part(&styles)?)?;
    }
    let numbers = format!("{folder}/numbering.xml");
    if pack.has(&numbers) {
        doc.lists = read_lists(&pack.part(&numbers)?)?;
    }
    let xml = pack.part(main)?;
    let tree = parse(&xml)?;
    if let Some(body) = find(tree.root(), "body") {
        doc.blocks(body, 0);
    }
    Ok(doc.out)
}

fn read_styles(xml: &str) -> Out<HashMap<String, Style>> {
    let val = |n: Option<Node>| n.and_then(|n| attr(n, "val")).map(String::from);
    let style = |s: Node| {
        let look = kid(s, "pPr");
        let list = look.and_then(|p| kid(p, "numPr"));
        Style {
            base: val(kid(s, "basedOn")).unwrap_or_default(),
            name: val(kid(s, "name")).unwrap_or_default().to_lowercase(),
            outline: val(look.and_then(|p| kid(p, "outlineLvl"))).and_then(|v| v.parse().ok()),
            list: val(list.and_then(|l| kid(l, "numId"))),
            level: val(list.and_then(|l| kid(l, "ilvl"))).and_then(|v| v.parse().ok()),
        }
    };
    let doc = parse(xml)?;
    Ok(doc.descendants().filter(|n| n.tag_name().name() == "style").filter_map(|s| Some((attr(s, "styleId")?.to_string(), style(s)))).collect())
}

fn read_lists(xml: &str) -> Out<HashMap<(String, usize), (bool, usize)>> {
    let doc = parse(xml)?;
    let root = doc.root_element();
    let mut shapes: HashMap<&str, Vec<(usize, bool, usize)>> = HashMap::new();
    for a in named(root, "abstractNum") {
        let levels = named(a, "lvl").filter_map(|l| {
            let kind = kid(l, "numFmt").and_then(|f| attr(f, "val")).unwrap_or("decimal");
            let start = kid(l, "start").and_then(|s| attr(s, "val")).and_then(|s| s.parse().ok()).unwrap_or(1);
            Some((attr(l, "ilvl")?.parse().ok()?, !matches!(kind, "bullet" | "none"), start))
        });
        shapes.insert(attr(a, "abstractNumId").unwrap_or_default(), levels.collect());
    }
    let mut out = HashMap::new();
    for n in named(root, "num") {
        let (Some(id), Some(of)) = (attr(n, "numId"), kid(n, "abstractNumId").and_then(|a| attr(a, "val"))) else { continue };
        for (level, numbered, start) in shapes.get(of).into_iter().flatten() {
            out.insert((id.to_string(), *level), (*numbered, *start));
        }
    }
    Ok(out)
}

impl Doc {
    fn blocks(&mut self, n: Node, deep: usize) {
        if deep > DEEP {
            return;
        }
        for c in n.children() {
            match c.tag_name().name() {
                "p" => self.paragraph(c, deep),
                "tbl" => self.table(c, deep),
                "sdt" if find(c, "docPartGallery").and_then(|g| attr(g, "val")) == Some("Table of Contents") => {}
                "sdt" | "sdtContent" | "ins" | "moveTo" | "customXml" | "smartTag" => self.blocks(c, deep + 1),
                "AlternateContent" => {
                    if let Some(first) = kid(c, "Choice").or_else(|| kid(c, "Fallback")) {
                        self.blocks(first, deep + 1);
                    }
                }
                _ => {}
            }
        }
    }

    /// A style and the ones it is based on, nearest first.
    fn chain(&self, id: &str) -> Vec<&Style> {
        let mut out: Vec<&Style> = vec![];
        let mut next = self.styles.get(id);
        while let Some(s) = next.filter(|_| out.len() < 12) {
            out.push(s);
            next = self.styles.get(&s.base);
        }
        out
    }

    fn paragraph(&mut self, p: Node, deep: usize) {
        let look = kid(p, "pPr");
        let of = |name: &str| look.and_then(|l| kid(l, name));
        let val = |n: Option<Node>| n.and_then(|n| attr(n, "val")).map(String::from);
        let id = val(of("pStyle")).unwrap_or_default();
        let chain = self.chain(&id);
        if chain.first().is_some_and(|s| s.name.starts_with("toc ")) {
            return;
        }
        let named = chain.iter().find_map(|s| match s.name.strip_prefix("heading ") {
            Some(n) => n.trim().parse::<usize>().ok(),
            None => (s.name == "title").then_some(1),
        });
        // A level of 9 means plain words.
        let outline = val(of("outlineLvl")).and_then(|v| v.parse().ok()).or_else(|| chain.iter().find_map(|s| s.outline)).filter(|l| *l < 9).map(|l| l + 1);
        let head = named.or(outline);
        let direct = of("numPr");
        let list = val(direct.and_then(|n| kid(n, "numId"))).or_else(|| chain.iter().find_map(|s| s.list.clone())).filter(|l| l != "0");
        let level = val(direct.and_then(|n| kid(n, "ilvl"))).and_then(|v| v.parse().ok()).or_else(|| chain.iter().find_map(|s| s.level)).unwrap_or(0usize).min(8);

        let mut text = String::new();
        let mut boxes = vec![];
        runs(p, &mut text, &mut boxes, 0);
        if text.trim().is_empty() {
            self.out.push('\n');
        } else if let Some(h) = head {
            self.out.push_str(&format!("\n{} {}\n\n", "#".repeat(h.clamp(1, 4)), one_line(&text)));
        } else if let Some(list) = list {
            let (numbered, start) = self.lists.get(&(list.clone(), level)).copied().unwrap_or((false, 1));
            let mark = if numbered { format!("{}.", self.counts.next(&list, level, start)) } else { "-".into() };
            self.out.push_str(&format!("{}{mark} {}\n", "  ".repeat(level), one_line(&text)));
        } else {
            self.out.push_str(text.trim());
            self.out.push('\n');
        }
        for b in boxes {
            self.blocks(b, deep + 1);
        }
    }

    fn table(&mut self, t: Node, deep: usize) {
        let rows: Vec<Vec<Node>> = named(t, "tr").map(|r| r.descendants().filter(|c| c.tag_name().name() == "tc" && c.ancestors().find(|a| a.tag_name().name() == "tr") == Some(r)).collect()).collect();
        // One cell is a frame around words, not a table.
        if rows.len() == 1 && rows[0].len() == 1 {
            return self.blocks(rows[0][0], deep + 1);
        }
        let mut said = vec![];
        for r in &rows {
            let mut line = vec![];
            for c in r {
                let look = kid(*c, "tcPr");
                let under = look.and_then(|l| kid(l, "vMerge")).is_some_and(|m| attr(m, "val") != Some("restart"));
                line.push(if under { String::new() } else { cell(*c) });
                let wide = look.and_then(|l| kid(l, "gridSpan")).and_then(|g| attr(g, "val")).and_then(|v| v.parse().ok()).unwrap_or(1usize);
                line.extend((1..wide.min(60)).map(|_| String::new()));
            }
            said.push(line);
        }
        table(&mut self.out, &said);
    }
}

/// The words of a cell, a table inside it too.
fn cell(c: Node) -> String {
    let mut out = String::new();
    for p in c.descendants().filter(|n| n.tag_name().name() == "p" && !n.ancestors().any(|a| a.tag_name().name() == "Fallback")) {
        runs(p, &mut out, &mut vec![], 0);
        out.push(' ');
    }
    out
}

/// The words of one paragraph. Text boxes that hang on it are put into `boxes`.
fn runs<'a, 'i>(n: Node<'a, 'i>, out: &mut String, boxes: &mut Vec<Node<'a, 'i>>, deep: usize) {
    if deep > DEEP {
        return;
    }
    for c in n.children() {
        match c.tag_name().name() {
            "r" if on(kid(c, "rPr").and_then(|l| kid(l, "vanish"))) => {}
            "t" => out.push_str(c.text().unwrap_or_default()),
            "tab" => out.push('\t'),
            "noBreakHyphen" => out.push('-'),
            "br" | "cr" => out.push('\n'),
            "txbxContent" => boxes.push(c),
            "pPr" | "rPr" | "del" | "moveFrom" | "instrText" | "Fallback" | "rt" => {}
            _ => runs(c, out, boxes, deep + 1),
        }
    }
}
