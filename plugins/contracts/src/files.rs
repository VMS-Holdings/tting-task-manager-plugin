//! Files of contracts: on their way in, their words, their pages, and on their way out.
use crate::app::Cx;
use crate::db::{all as rows, count, one};
use crate::doc::{self, Doc};
use crate::fields::{len, named};
use crate::pdf::{self, Page};
use crate::rpc::{Out, Rpc, s, user};
use crate::{contracts, docx};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use encoding_rs::{BIG5, EUC_JP, EUC_KR, Encoding, GBK, SHIFT_JIS, WINDOWS_1252};
use hayro::vello_cpu::Pixmap;
use hayro::vello_cpu::color::PremulRgba8;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::{Cursor, Write};
use std::path::{Component, Path, PathBuf};
use unicode_normalization::UnicodeNormalization;

const BIGGEST: u64 = 50 * 1024 * 1024;
const MOST: i64 = 40;
/// Letters a file needs before the model has something to read.
pub const READABLE: usize = 20;
const PASTED: usize = 1_000_000;
const DAY: i64 = 24 * 60 * 60 * 1000;

pub struct File {
    pub id: i64,
    pub contract: i64,
    pub kind: String,
    pub title: String,
    pub label: String,
    pub name: String,
    pub path: String,
    pub doc: Doc,
}

// ---------- names and places ----------
/// Names from a Mac come with their letters taken apart.
pub fn whole(name: &str) -> String {
    name.nfc().collect()
}

/// The name of a file without its ending.
pub fn stem(name: &str) -> String {
    let name = whole(name);
    match name.rsplit_once('.') {
        Some((stem, end)) if !stem.trim().is_empty() && end.len() <= 5 => stem.trim().into(),
        _ => name.trim().into(),
    }
}

fn ending(name: &str) -> String {
    name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default()
}

/// A name every system can store.
fn safe(name: &str) -> String {
    let name: String = whole(name).chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
    let (stem, end) = name.rsplit_once('.').unwrap_or((&name, ""));
    let mut stem = stem.trim().trim_matches('.').trim().to_string();
    while stem.len() > 180 {
        stem.pop();
    }
    format!("{}.{end}", if stem.is_empty() { "file" } else { stem.trim() })
}

/// Keeps a file for the person to take. `name` has its ending; the same name is written over.
pub fn out(x: &Cx, name: &str, bytes: &[u8]) -> Out<String> {
    let name = safe(name);
    let dir = x.env.data.join("out");
    std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(dir.join(&name), bytes)).map_err(|_| user("error.storage"))?;
    Ok(format!("out/{name}"))
}

/// Goes only once the change is saved.
pub fn unlink(x: &Cx, path: &str) {
    let path = x.env.data.join(path);
    x.after(move || {
        let _ = std::fs::remove_file(path);
    });
}

fn bytes_of(x: &Cx, path: &str) -> Out<Vec<u8>> {
    std::fs::read(x.env.data.join(path)).map_err(|_| user("error.file_read"))
}

// ---------- what a file is ----------
/// pdf, png, jpg, bmp, docx, text: by what is in it, not by its name.
fn sort(name: &str, bytes: &[u8]) -> Out<&'static str> {
    if bytes.is_empty() {
        return Err(user("error.file_empty"));
    }
    if bytes[..bytes.len().min(1024)].windows(5).any(|w| w == b"%PDF-") {
        return Ok("pdf");
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Ok("png");
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Ok("jpg");
    }
    if bytes.starts_with(b"BM") && bitmap(bytes).is_some() {
        return Ok("bmp");
    }
    if bytes.starts_with(b"PK\x03\x04") {
        let zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| user("error.file_broken"))?;
        return if zip.file_names().flatten().any(|n| n == "word/document.xml") { Ok("docx") } else { Err(user("error.file_kind")) };
    }
    // A Word file with a password is wrapped in the older Office container.
    let wrapped: Vec<u8> = "EncryptedPackage".encode_utf16().flat_map(u16::to_le_bytes).collect();
    if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) && bytes.windows(wrapped.len()).any(|w| w == wrapped) {
        return Err(user("error.file_locked"));
    }
    match ending(name).as_str() {
        "txt" | "md" => Ok("text"),
        "pdf" | "png" | "jpg" | "jpeg" | "bmp" | "docx" => Err(user("error.file_broken")),
        _ => Err(user("error.file_kind")),
    }
}

/// The words of a text file: UTF-8, UTF-16, or what was used in Korea, Japan, China and the West before.
fn decode(bytes: &[u8]) -> Out<String> {
    let clean = |t: &str| !t.chars().any(|c| c == '\u{fffd}' || (c.is_control() && !c.is_whitespace() && c != '\u{1a}'));
    let done = |t: String| if clean(&t) { Ok(t) } else { Err(user("error.file_broken")) };
    if let Some((marked, _)) = Encoding::for_bom(bytes) {
        return done(marked.decode(bytes).0.into_owned());
    }
    if let Ok(t) = std::str::from_utf8(bytes)
        && clean(t)
    {
        return Ok(t.to_string());
    }
    let zeros = |odd: usize| bytes.iter().skip(odd).step_by(2).filter(|b| **b == 0).count();
    if zeros(0) + zeros(1) > 0 {
        let marked = if zeros(1) >= zeros(0) { encoding_rs::UTF_16LE } else { encoding_rs::UTF_16BE };
        return done(marked.decode_without_bom_handling(bytes).0.into_owned());
    }
    let share = |t: &str, good: &dyn Fn(char) -> i64| t.chars().map(good).sum::<i64>();
    let hangul = |c| if matches!(c, '가'..='힣') { 2 } else { -((matches!(c, '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}') as i64) * 3) };
    let kana = |c| matches!(c, 'ぁ'..='ん' | 'ァ'..='ヶ') as i64 * 3;
    let common = |c| "的一是不在有人合同方甲乙第条為为期本应應内及其日年月金额額规定權权利务務双雙者或协議议以上之于於由支付保密责責任".contains(c) as i64 * 4;
    let tries: [(&'static Encoding, &dyn Fn(char) -> i64); 5] = [(EUC_KR, &hangul), (SHIFT_JIS, &kana), (EUC_JP, &kana), (GBK, &common), (BIG5, &common)];
    let read = tries.iter().filter_map(|(e, good)| {
        let t = e.decode_without_bom_handling_and_without_replacement(bytes)?.into_owned();
        Some((share(&t, good), t))
    });
    match read.max_by_key(|r| r.0) {
        Some((score, t)) if score > 0 => done(t),
        _ => done(WINDOWS_1252.decode_without_bom_handling(bytes).0.into_owned()),
    }
}

fn doc_of(name: &str, bytes: Vec<u8>) -> Out<Doc> {
    Ok(match sort(name, &bytes)? {
        "pdf" => doc::plain(&flow(&pdf::words(bytes)?)),
        "docx" => docx::read(&bytes)?,
        "text" => doc::plain(&decode(&bytes)?),
        _ => Doc::default(),
    })
}

// ---------- lines of a PDF ----------
/// Does a line start something of its own: a clause, a paragraph, an item?
fn starts(line: &str) -> bool {
    let t = line.trim_start();
    let mut c = t.chars();
    let Some(first) = c.next() else { return true };
    if matches!(first, '①'..='⑳' | '㉑'..='㉟' | '•' | '·' | '■' | '□' | '○' | '●' | '◆' | '※' | '▪' | '【') {
        return true;
    }
    if "-–*".contains(first) {
        return c.next() == Some(' ');
    }
    // "제2조에 따라" and "Section 7 of this" go on with a sentence.
    let numeral = |c: char| c.is_numeric() || "一二三四五六七八九十百〇".contains(c);
    let ends_head = |rest: &str| rest.is_empty() || rest.starts_with(|c: char| c.is_whitespace() || "([（【〔:：.".contains(c));
    let after = |rest: &str| rest.trim_start().trim_start_matches(numeral).trim_start().to_string();
    for (sign, ends) in [('제', "조항장절관"), ('第', "条條章节節項项")] {
        let rest = t.strip_prefix(sign).map(|r| (r.trim_start().starts_with(numeral), after(r)));
        if let Some((true, rest)) = rest
            && let Some(rest) = rest.strip_prefix(|c| ends.contains(c))
        {
            let rest = rest.strip_prefix(['의', 'の']).filter(|r| r.starts_with(numeral)).map_or(rest, |r| r.trim_start_matches(numeral));
            return ends_head(rest);
        }
    }
    if ["부칙", "전문", "附則", "附则", "前文"].iter().any(|w| t.strip_prefix(w).is_some_and(ends_head)) {
        return true;
    }
    let low = t.to_lowercase();
    for word in ["article", "section", "clause", "artículo", "cláusula", "sección", "artigo", "seção"] {
        if let Some(rest) = low.strip_prefix(word).and_then(|r| r.strip_prefix(' ')) {
            let rest = &t[t.len() - rest.len()..];
            let left = rest.trim_start_matches(|c: char| c.is_ascii_digit() || "IVXivx.ºª°".contains(c));
            let next = left.trim_start().chars().next();
            return left.len() < rest.len() && next.is_none_or(|c| !c.is_lowercase() && !",;".contains(c));
        }
    }
    // (1) (a) 1. 1) 1.1 가. a) i.
    let (open, inner) = t.strip_prefix(['(', '（']).map_or((false, t), |r| (true, r));
    let mark: String = inner.chars().take_while(|c| c.is_alphanumeric() || (!open && *c == '.')).collect();
    let rest = &inner[mark.len()..];
    let bare = mark.trim_end_matches('.');
    let number = !bare.is_empty() && bare.split('.').all(|p| !p.is_empty() && p.len() <= 2 && p.bytes().all(|b| b.is_ascii_digit()));
    let letter = bare.chars().count() == 1 && bare.chars().all(|c| c.is_ascii_alphabetic() || "가나다라마바사아자차카타파하".contains(c)) || (!bare.is_empty() && bare.len() <= 4 && bare.chars().all(|c| "ivx".contains(c)));
    if !number && !letter {
        return false;
    }
    if open { rest.starts_with([')', '）']) } else { rest.starts_with([')', '）']) || (rest.is_empty() || rest.starts_with(' ')) && (mark.ends_with('.') || bare.contains('.')) }
}

/// The page's own lines: its number, and what stands at the top or foot of every page.
fn margins(pages: &[Page]) -> Vec<String> {
    let bare = |t: String| t.chars().filter(|c| !c.is_whitespace() && !c.is_numeric()).collect::<String>();
    let mut seen: Vec<(String, usize)> = vec![];
    for p in pages {
        for t in edges(p).into_iter().map(|n| bare(p.lines[n].text())) {
            match seen.iter_mut().find(|s| s.0 == t) {
                Some(s) => s.1 += 1,
                None => seen.push((t, 1)),
            }
        }
    }
    seen.into_iter().filter(|(t, n)| *n >= 3 && *n * 3 > pages.len() * 2 && !t.is_empty()).map(|s| s.0).collect()
}

/// The highest and the lowest line of a page.
fn edges(p: &Page) -> Vec<usize> {
    let by = |a: &usize, b: &usize| p.lines[*a].y().total_cmp(&p.lines[*b].y());
    let all = 0..p.lines.len();
    let mut out: Vec<usize> = all.clone().min_by(by).into_iter().chain(all.max_by(by)).collect();
    out.dedup();
    out
}

/// Puts the lines of a PDF back into paragraphs: a line goes on when the one before it was full and it starts nothing of its own.
pub fn flow(pages: &[Page]) -> String {
    let own = margins(pages);
    let bare = |t: &str| t.chars().filter(|c| !c.is_whitespace() && !c.is_numeric()).collect::<String>();
    let page_number = |t: &str| t.chars().any(char::is_numeric) && t.chars().count() <= 12 && bare(t).chars().all(|c| "-–—/|".contains(c));
    let spaced = pages.iter().flat_map(|p| &p.lines).any(|l| l.text().ends_with(' '));
    let wide = |c: char| matches!(c, '\u{3000}'..='\u{9fff}' | '\u{ff00}'..='\u{ffef}');
    let mut out: Vec<String> = vec![];
    // Whether the line before was full, and where it stood when it is on the same page.
    let (mut full_before, mut stood) = (false, None::<f64>);
    for p in pages {
        let edge = edges(p);
        let lines: Vec<&pdf::Line> = p.lines.iter().enumerate().filter(|(n, l)| !(edge.contains(n) && (page_number(l.text().trim()) || own.contains(&bare(&l.text()))))).map(|(_, l)| l).collect();
        let right = lines.iter().map(|l| l.to()).fold(p.w * 0.7, f64::max);
        let step = lines.windows(2).map(|w| w[1].y() - w[0].y()).filter(|d| *d > 4.0).fold(f64::MAX, f64::min);
        for (n, l) in lines.iter().enumerate() {
            let raw = l.text();
            let text = raw.trim();
            let near = stood.is_none_or(|y| l.y() > y && l.y() - y <= step.max(l.size()) * 1.3);
            let ends_it = text.starts_with(|c: char| ".,)」』、。，）;:".contains(c));
            let goes_on = full_before && near && !text.contains('\t') && (ends_it || !starts(text));
            match out.last_mut().filter(|_| goes_on) {
                Some(last) => {
                    let (a, b) = (last.chars().last().unwrap_or(' '), text.chars().next().unwrap_or(' '));
                    // Where the file writes its spaces out, a line without one was cut inside a word.
                    let cut = spaced && !last.ends_with(' ') && matches!(a, '가'..='힣') && matches!(b, '가'..='힣');
                    if !(ends_it || wide(a) && wide(b) || cut || a == '-' || last.ends_with(' ')) {
                        last.push(' ');
                    }
                    last.push_str(raw.trim_start());
                }
                None => out.push(raw.trim_start().to_string()),
            }
            let next = lines.get(n + 1).copied();
            let word = next.map_or(0.0, first_word);
            full_before = !text.contains('\t') && l.to() + l.size() * 0.3 + word > right - l.size() * 0.5;
            stood = Some(l.y());
        }
        stood = None;
    }
    out.iter().map(|l| l.trim_end()).collect::<Vec<_>>().join("\n")
}

/// How wide the first word of a line is: what did not fit on the line before.
fn first_word(l: &pdf::Line) -> f64 {
    let mut end = l.from();
    for c in l.0.iter().skip_while(|c| c.x.trim().is_empty()) {
        if c.x.trim().is_empty() || c.from - end > c.size * 0.15 {
            break;
        }
        end = c.to;
        if c.x.chars().any(|c| matches!(c, '\u{3000}'..='\u{9fff}')) {
            break;
        }
    }
    end - l.from()
}

// ---------- pictures ----------
/// Width, height, and the dots of a plain BMP as RGB from the top.
fn bitmap(b: &[u8]) -> Option<(u32, u32, Vec<[u8; 3]>)> {
    let long = |at: usize| Some(i32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?));
    let (start, head, w, h) = (long(10)? as usize, long(14)? as usize, long(18)?, long(22)?);
    let bits = u16::from_le_bytes(b.get(28..30)?.try_into().ok()?) as usize;
    let packed = long(30)?;
    let (wide, high) = (usize::try_from(w).ok()?, h.unsigned_abs() as usize);
    if head < 40 || wide == 0 || high == 0 || wide > 20_000 || high > 20_000 || !(packed == 0 || packed == 3 && bits == 32) || ![1, 4, 8, 24, 32].contains(&bits) {
        return None;
    }
    let line = (wide * bits).div_ceil(32) * 4;
    b.get(start..start.checked_add(line.checked_mul(high)?)?)?;
    let color = |n: usize| b.get(14 + head + n * 4..14 + head + n * 4 + 3).map_or([0; 3], |c| [c[2], c[1], c[0]]);
    let mut dots = Vec::with_capacity(wide * high);
    for y in 0..high {
        let row = &b[start + line * if h > 0 { high - 1 - y } else { y }..];
        for i in 0..wide {
            dots.push(match bits {
                24 | 32 => {
                    let at = i * bits / 8;
                    [row[at + 2], row[at + 1], row[at]]
                }
                _ => color((row[i * bits / 8] >> (8 - bits - i * bits % 8)) as usize & ((1 << bits) - 1)),
            });
        }
    }
    Some((w as u32, high as u32, dots))
}

/// Width and height out of the head of a PNG or JPG.
fn measure(b: &[u8]) -> (u32, u32) {
    let short = |at: usize| b.get(at..at + 2).map_or(0, |v| u16::from_be_bytes([v[0], v[1]]) as u32);
    if b.starts_with(b"\x89PNG") {
        return ((short(16) << 16) + short(18), (short(20) << 16) + short(22));
    }
    let mut at = 2;
    while at + 9 < b.len() && b[at] == 0xFF {
        if matches!(b[at + 1], 0xC0..=0xCF) && !matches!(b[at + 1], 0xC4 | 0xC8 | 0xCC) {
            return (short(at + 7), short(at + 5));
        }
        at += 2 + short(at + 2).max(2) as usize;
    }
    (0, 0)
}

fn page(x: &Cx, id: i64, n: usize, width: f64) -> Rpc {
    let f = get(x, id)?;
    let bytes = bytes_of(x, &f.path)?;
    let url = |kind: &str, bytes: &[u8]| format!("data:image/{kind};base64,{}", STANDARD.encode(bytes));
    let (src, w, h, pages) = match sort(&f.name, &bytes)? {
        "pdf" => {
            let (png, w, h, pages) = pdf::picture(bytes, n, width.clamp(200.0, 2400.0))?;
            (url("png", &png), w, h, pages)
        }
        "bmp" => {
            let broken = || user("error.file_broken");
            let (w, h, dots) = bitmap(&bytes).ok_or_else(broken)?;
            let mut map = Pixmap::new(w as u16, h as u16);
            for (to, [r, g, b]) in map.data_mut().iter_mut().zip(dots) {
                *to = PremulRgba8 { r, g, b, a: 255 };
            }
            (url("png", &map.into_png().map_err(|_| broken())?), w, h, 1)
        }
        kind @ ("png" | "jpg") => {
            let (w, h) = measure(&bytes);
            (url(if kind == "jpg" { "jpeg" } else { kind }, &bytes), w, h, 1)
        }
        _ => return Err(user("error.file_kind")),
    };
    Ok(json!({ "src": src, "w": w, "h": h, "pages": pages }))
}

// ---------- files of a contract ----------
const COLS: &str = "SELECT id, contract, kind, title, label, name, path, doc FROM files";

fn read(r: &rusqlite::Row<'_>) -> rusqlite::Result<File> {
    let doc: String = r.get(7)?;
    Ok(File { id: r.get(0)?, contract: r.get(1)?, kind: r.get(2)?, title: r.get(3)?, label: r.get(4)?, name: r.get(5)?, path: r.get(6)?, doc: Doc::read(&doc) })
}

pub fn of(x: &Cx, contract: i64) -> Out<Vec<File>> {
    Ok(rows(x.c, &format!("{COLS} WHERE contract = ?1 ORDER BY ord, id"), [contract], read)?)
}

pub fn get(x: &Cx, id: i64) -> Out<File> {
    one(x.c, &format!("{COLS} WHERE id = ?1"), [id], read)?.ok_or_else(|| user("error.gone"))
}

fn view_of(name: &str, path: &str) -> &'static str {
    match ending(name).as_str() {
        "pdf" if !path.is_empty() => "pdf",
        "png" | "jpg" | "jpeg" | "bmp" if !path.is_empty() => "image",
        _ => "paper",
    }
}

fn readable(text: &str) -> bool {
    text.chars().filter(|c| !c.is_whitespace()).nth(READABLE - 1).is_some()
}

/// Files as the page of a contract shows them, without their words.
pub fn list(x: &Cx, contract: i64) -> Out<Vec<Value>> {
    let row = |r: &rusqlite::Row<'_>| {
        let (name, path, text): (String, String, String) = (r.get(4)?, r.get(5)?, r.get(8)?);
        Ok(json!({ "id": r.get::<_, i64>(0)?, "kind": r.get::<_, String>(1)?, "title": r.get::<_, String>(2)?, "label": r.get::<_, String>(3)?, "name": name, "size": r.get::<_, i64>(6)?,
            "view": view_of(&name, &path), "pages": r.get::<_, i64>(7)?, "has_text": readable(&text), "at": r.get::<_, i64>(9)? }))
    };
    Ok(rows(x.c, "SELECT id, kind, title, label, name, path, size, pages, text, at FROM files WHERE contract = ?1 ORDER BY ord, id", [contract], row)?)
}

fn short(text: &str, most: usize) -> Out<String> {
    let text = text.trim();
    if len(text) > most { Err(user("error.too_long")) } else { Ok(text.into()) }
}

fn cut(text: &str, most: usize) -> String {
    let mut out: String = text.trim().chars().take(most).collect();
    while len(&out) > most {
        out.pop();
    }
    out
}

pub fn add_doc(x: &Cx, contract: i64, kind: &str, title: &str, label: &str, doc: &Doc) -> Out<i64> {
    contracts::get(x, contract)?;
    if count(x.c, "SELECT count(*) FROM files WHERE contract = ?1", [contract])? >= MOST {
        return Err(user("error.files_full"));
    }
    x.c.execute(
        "INSERT INTO files (contract, kind, title, label, doc, text, ord, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, (SELECT ifnull(max(ord), 0) + 1 FROM files WHERE contract = ?1), ?7)",
        (contract, kind, named(title, 120)?, short(label, 120)?, doc.json().to_string(), doc.text(), x.now),
    )?;
    Ok(x.c.last_insert_rowid())
}

pub fn write(x: &Cx, contract: i64, title: &str, label: &str, body: &str) -> Out<i64> {
    if len(body) > contracts::BODY {
        return Err(user("error.too_long"));
    }
    add_doc(x, contract, "text", title, label, &doc::plain(body))
}

fn put_doc(x: &Cx, id: i64, doc: &Doc) -> Out<()> {
    x.c.execute("UPDATE files SET doc = ?2, text = ?3 WHERE id = ?1", (id, doc.json().to_string(), doc.text()))?;
    Ok(())
}

/// Moves what was put in to a contract. `doc` is what `read_up` gave.
pub fn keep_up(x: &Cx, contract: i64, up: i64, label: &str, doc: &Doc) -> Out<i64> {
    let u = up_of(x, up)?;
    let bytes = bytes_of(x, &u.path)?;
    let pages = match sort(&u.name, &bytes)? {
        "pdf" => pdf::pages(bytes.clone())? as i64,
        "png" | "jpg" | "bmp" => 1,
        _ => 0,
    };
    let title = Some(cut(&stem(&u.name), 120)).filter(|t| !t.is_empty()).unwrap_or_else(|| u.name.clone());
    let id = add_doc(x, contract, "up", &title, label, doc)?;
    let path = format!("files/{id}.{}", ending(&safe(&u.name)));
    std::fs::create_dir_all(x.env.data.join("files")).and_then(|()| std::fs::write(x.env.data.join(&path), &bytes)).map_err(|_| user("error.storage"))?;
    x.c.execute("UPDATE files SET name = ?2, path = ?3, size = ?4, hash = ?5, pages = ?6 WHERE id = ?1", (id, &u.name, path, bytes.len() as i64, &u.hash, pages))?;
    x.c.execute("DELETE FROM ups WHERE id = ?1", [up])?;
    unlink(x, &u.path);
    Ok(id)
}

/// A PDF may take long to read, and nobody can write meanwhile: its words come after the file is there.
fn attach(x: &Cx, contract: i64, up: i64, label: &str) -> Out<i64> {
    let u = up_of(x, up)?;
    let late = sort(&u.name, &bytes_of(x, &u.path)?)? == "pdf";
    let doc = if late { Doc::default() } else { read_up(x, up)?.1 };
    let id = keep_up(x, contract, up, label, &doc)?;
    if late {
        let app = x.app.clone();
        x.after(move || {
            std::thread::spawn(move || {
                let mut doc = Doc::default();
                let read = app.read(|x| {
                    let f = get(x, id)?;
                    doc = doc_of(&f.name, bytes_of(x, &f.path)?)?;
                    Ok(Value::Null)
                });
                if read.and_then(|_| app.write(|x| put_doc(x, id, &doc).map(|()| Value::Null))).is_err() {
                    eprintln!("file {id}: no words");
                }
            });
        });
    }
    Ok(id)
}

fn delete(x: &Cx, id: i64) -> Out<()> {
    let f = get(x, id)?;
    x.c.execute("UPDATE vals SET file = NULL, quote = '' WHERE file = ?1", [id])?;
    x.c.execute("DELETE FROM files WHERE id = ?1", [id])?;
    if !f.path.is_empty() {
        unlink(x, &f.path);
    }
    note(x, f.contract, "file_removed", &f.title)
}

fn note(x: &Cx, contract: i64, what: &str, name: &str) -> Out<()> {
    contracts::log(x, contract, x.by, &x.t(&format!("srv1.log.{what}"), &[("name", name.to_string())]))?;
    contracts::touch(x, contract, x.by)
}

fn find(x: &Cx, id: i64, quote: &str) -> Rpc {
    let f = get(x, id)?;
    let at: Vec<Value> = doc::find(&f.doc, quote, "").iter().map(|a| json!({ "block": a.block, "from": a.from, "to": a.to })).collect();
    let mut out = json!({ "at": at });
    if view_of(&f.name, &f.path) == "pdf"
        && let Ok(pages) = pdf::words(bytes_of(x, &f.path)?)
        && let Some((page, boxes)) = pdf::find(&pages, quote)
    {
        out["page"] = json!(page);
        out["boxes"] = json!(boxes);
    }
    Ok(out)
}

/// What was put in goes out as it came; what was written here as Word.
fn save(x: &Cx, a: &Value) -> Rpc {
    let mut made: Vec<String> = vec![];
    for id in a["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64) {
        let f = get(x, id)?;
        let (name, bytes) = if !f.path.is_empty() {
            (f.name.clone(), bytes_of(x, &f.path)?)
        } else if a["as"] == "txt" {
            (format!("{}.txt", f.title), f.doc.text().into_bytes())
        } else {
            (format!("{}.docx", f.title), docx::write(&f.doc, &[])?)
        };
        let (stem, end) = name.rsplit_once('.').unwrap_or((&name, ""));
        let names = std::iter::once(name.clone()).chain((2..).map(|n| format!("{stem} ({n}).{end}")));
        let name = names.map(|n| safe(&n)).find(|n| !made.contains(&format!("out/{n}"))).unwrap_or_default();
        made.push(out(x, &name, &bytes)?);
    }
    Ok(json!({ "files": made }))
}

// ---------- on their way in ----------
pub struct Up {
    pub name: String,
    pub path: String,
    size: i64,
    pub hash: String,
}

pub fn up_of(x: &Cx, id: i64) -> Out<Up> {
    let row = |r: &rusqlite::Row<'_>| Ok(Up { name: r.get(0)?, path: r.get(1)?, size: r.get(2)?, hash: r.get(3)? });
    one(x.c, "SELECT name, path, size, hash FROM ups WHERE id = ?1", [id], row)?.ok_or_else(|| user("error.file_read"))
}

/// Name and words of what was put in. A scan or a photo has no words.
pub fn read_up(x: &Cx, up: i64) -> Out<(String, Doc)> {
    let u = up_of(x, up)?;
    let doc = doc_of(&u.name, bytes_of(x, &u.path)?)?;
    Ok((u.name, doc))
}

fn up_start(x: &Cx, name: &str, size: i64) -> Out<i64> {
    // Left behind by a screen that was closed. What an import still wants stays.
    let old = "FROM ups WHERE at < ?1 AND id NOT IN (SELECT up FROM import_files WHERE up IS NOT NULL AND state IN ('run', 'fail'))";
    for path in rows(x.c, &format!("SELECT path {old}"), [x.now - DAY], |r| r.get::<_, String>(0))? {
        unlink(x, &path);
    }
    x.c.execute(&format!("DELETE {old}"), [x.now - DAY])?;
    let name = whole(name.rsplit(['/', '\\']).next().unwrap_or_default());
    x.c.execute("INSERT INTO ups (name, path, size, at) VALUES (?1, '', ?2, ?3)", (cut(&name, 255), size, x.now))?;
    let id = x.c.last_insert_rowid();
    x.c.execute("UPDATE ups SET path = 'up/' || id WHERE id = ?1", [id])?;
    std::fs::create_dir_all(x.env.data.join("up")).and_then(|()| std::fs::write(x.env.data.join(format!("up/{id}")), b"")).map_err(|_| user("error.storage"))?;
    Ok(id)
}

fn up_part(x: &Cx, id: i64, data: &str) -> Out<()> {
    let path = x.env.data.join(up_of(x, id)?.path);
    let bytes = STANDARD.decode(data).map_err(|_| user("error.file_read"))?;
    let there = path.metadata().map_err(|_| user("error.file_read"))?.len();
    if there + bytes.len() as u64 > BIGGEST {
        return Err(user("error.file_big"));
    }
    std::fs::OpenOptions::new().append(true).open(path).and_then(|mut f| f.write_all(&bytes)).map_err(|_| user("error.storage"))
}

/// Says what stands in the way of a file, and which contract has the same one.
fn up_done(x: &Cx, id: i64) -> Rpc {
    let u = up_of(x, id)?;
    let bytes = bytes_of(x, &u.path)?;
    let fine = || -> Out<()> {
        if u.size.max(bytes.len() as i64) as u64 > BIGGEST {
            return Err(user("error.file_big"));
        }
        if (bytes.len() as i64) < u.size {
            return Err(user("error.file_read"));
        }
        match sort(&u.name, &bytes)? {
            "pdf" => pdf::pages(bytes.clone()).map(|_| ()),
            "text" => decode(&bytes).map(|_| ()),
            _ => Ok(()),
        }
    };
    let why = fine().err().map(|e| e.1).unwrap_or_default();
    let hash: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    x.c.execute("UPDATE ups SET size = ?2, hash = ?3 WHERE id = ?1", (id, bytes.len() as i64, &hash))?;
    let same = one(x.c, "SELECT c.id, c.name FROM files f JOIN contracts c ON c.id = f.contract WHERE f.hash = ?1 AND f.hash <> '' ORDER BY c.id LIMIT 1", [&hash], |r| {
        Ok(json!({ "contract": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)? }))
    })?;
    Ok(json!({ "up": id, "name": u.name, "size": u.size.max(bytes.len() as i64), "why": why, "same": same.filter(|_| why.is_empty()) }))
}

/// A plain file inside the plugin's data folder. Links that lead outside do not count.
fn inside(data: &Path, path: &str) -> Option<PathBuf> {
    if Path::new(path).components().any(|c| c == Component::ParentDir) {
        return None;
    }
    let root = data.canonicalize().ok()?;
    let real = root.join(path).canonicalize().ok()?;
    (real.starts_with(&root) && real.is_file()).then_some(real)
}

fn up_path(x: &Cx, a: &Value) -> Rpc {
    let from = inside(&x.env.data, &s(a, "path")).ok_or_else(|| user("error.file_read"))?;
    let size = from.metadata().map_err(|_| user("error.file_read"))?.len();
    let id = up_start(x, &s(a, "name"), size as i64)?;
    if size <= BIGGEST {
        std::fs::copy(&from, x.env.data.join(format!("up/{id}"))).map_err(|_| user("error.storage"))?;
    }
    up_done(x, id)
}

pub fn call(x: &Cx, name: &str, a: &Value) -> Rpc {
    let id = a["id"].as_i64().unwrap_or(0);
    let contract = a["contract"].as_i64().unwrap_or(0);
    let up = a["up"].as_i64().unwrap_or(0);
    match name {
        "up.start" => return Ok(json!({ "up": up_start(x, &s(a, "name"), a["size"].as_i64().unwrap_or(0))? })),
        "up.part" => up_part(x, up, a["data"].as_str().unwrap_or_default())?,
        "up.done" => return up_done(x, up),
        "up.path" => return up_path(x, a),
        "files.get" => {
            let f = get(x, id)?;
            let pages = count(x.c, "SELECT pages FROM files WHERE id = ?1", [id])?;
            let has_text = readable(&f.doc.text());
            return Ok(json!({ "id": id, "kind": f.kind, "title": f.title, "label": f.label, "name": f.name, "view": view_of(&f.name, &f.path), "pages": pages, "doc": f.doc.json(), "has_text": has_text }));
        }
        "files.page" => return page(x, id, a["n"].as_u64().unwrap_or(1) as usize, a["width"].as_f64().unwrap_or(1000.0)),
        "files.find" => return find(x, id, &s(a, "quote")),
        "files.save" => return save(x, a),
        "files.write" => {
            let id = write(x, contract, &s(a, "title"), &s(a, "label"), &s(a, "body"))?;
            note(x, contract, "file_added", &s(a, "title"))?;
            return Ok(json!({ "id": id }));
        }
        "files.attach" => {
            let name = up_of(x, up)?.name;
            let id = attach(x, contract, up, &s(a, "label"))?;
            note(x, contract, "file_added", &name)?;
            return Ok(json!({ "id": id }));
        }
        "files.set" => {
            let f = get(x, id)?;
            let title = if a["title"].is_string() { named(&s(a, "title"), 120)? } else { f.title };
            let label = if a["label"].is_string() { short(&s(a, "label"), 120)? } else { f.label };
            x.c.execute("UPDATE files SET title = ?2, label = ?3 WHERE id = ?1", (id, title, label))?;
            contracts::touch(x, f.contract, x.by)?;
        }
        "files.order" => {
            for (n, id) in a["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).enumerate() {
                x.c.execute("UPDATE files SET ord = ?3 WHERE id = ?1 AND contract = ?2", (id, contract, n as i64))?;
            }
            contracts::touch(x, contract, x.by)?;
        }
        "files.delete" => delete(x, id)?,
        "files.text" => {
            let f = get(x, id)?;
            let text = s(a, "text");
            if len(&text) > PASTED {
                return Err(user("error.too_long"));
            }
            put_doc(x, id, &doc::plain(&text))?;
            contracts::touch(x, f.contract, x.by)?;
        }
        _ => return Err(user("error.failed")),
    }
    Ok(json!({}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contracts::tests::{app, bad, put_in, wait};
    use crate::pdf::tests::paper;

    fn read(name: &str, bytes: &[u8]) -> Out<String> {
        doc_of(name, bytes.to_vec()).map(|d| d.text())
    }

    #[test]
    fn reads_old_encodings() {
        let ko = "제1조 (목적) 이 계약은 갑과 을 사이의 용역에 관한 사항을 정한다.";
        let ja = "第1条（目的）本契約は、甲が乙に委託する業務の内容を定めることを目的とする。";
        let zh = "第一条 甲方委托乙方提供服务，合同期限为一年，双方应当履行本合同规定的义务。";
        let fr = "Le présent contrat prend effet à la date de signature. Durée : dévouée à l’été.";
        for (e, t) in [(EUC_KR, ko), (SHIFT_JIS, ja), (EUC_JP, ja), (GBK, zh), (WINDOWS_1252, fr)] {
            assert_eq!(decode(&e.encode(t).0).unwrap(), t, "{}", e.name());
        }
        let wide = |t: &str, mark: bool| t.encode_utf16().flat_map(u16::to_le_bytes).fold(if mark { vec![0xFF, 0xFE] } else { vec![] }, |mut v, b| { v.push(b); v });
        assert_eq!(decode(&wide(ko, true)).unwrap(), ko);
        assert_eq!(decode(&wide("Section 1. Term", false)).unwrap(), "Section 1. Term");
        assert_eq!(decode("\u{feff}계약".as_bytes()).unwrap(), "계약");
        assert_eq!(decode(b"\x00\x01\x02\x03\x04binary").unwrap_err().1, "error.file_broken");
    }

    #[test]
    fn says_why_a_file_is_not_taken() {
        let why = |name: &str, b: &[u8]| sort(name, b).unwrap_err().1;
        assert_eq!(why("a.pdf", b""), "error.file_empty");
        assert_eq!(why("a.pdf", b"not one"), "error.file_broken");
        assert_eq!(why("a.hwp", b"HWP Document"), "error.file_kind");
        assert_eq!(why("a.zip", b"PK\x03\x04 nothing"), "error.file_broken");
        let mut locked = vec![0xD0, 0xCF, 0x11, 0xE0];
        assert_eq!(why("a.doc", &locked), "error.file_kind");
        locked.extend("EncryptedPackage".encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(why("a.docx", &locked), "error.file_locked");
        assert_eq!(read("a.pdf", b"%PDF-1.7 nothing").unwrap_err().1, "error.file_broken");
    }

    #[test]
    fn knows_where_a_line_starts_something() {
        for t in ["제2조 (목적)", "제 2 조", "제3조의2 (책임)", "제1항 갑은", "부칙", "① 이 계약은", "1. 대금", "1.1 Fees", "가. 물품", "(a) none", "(가) 하나", "2) 둘", "第1条（目的）", "第十二条 甲方", "Article 3", "Section 7. Term", "ARTICLE IV - TERM", "Cláusula 2ª Objeto", "Artículo 5. Precio", "- item", "a) b", "iii. third"] {
            assert!(starts(t), "{t}");
        }
        for t in ["제2조에 따라 지급한다", "제2조의 의무", "제1항의 기간", "第2条に定める", "第三条所述", "Section 7 of this Agreement", "Article 3, the", "30 days after", "24,000,000원을", "갑은 을에게", "may be 3.5 percent", "a contract", "부칙에서"] {
            assert!(!starts(t), "{t}");
        }
    }

    #[test]
    fn puts_lines_of_a_pdf_together() {
        let text = flow(&pdf::words(paper(&[
            &[(50, 760, "공급 계약서"), (50, 700, "제1조 (목적)"), (50, 680, "이 계약은 갑이 을에게 물품을 공급하는 조건을 정하고 서로 지킬 일을 적는"), (50, 660, "것을 목적으로 한다."), (50, 640, "제2조 (대금)"), (50, 30, "- 1 -")],
            &[(50, 760, "② 갑은 물품을 받은 날부터 30일 안에 대금을 을이 정한 계좌로 틀림없이 보"), (50, 740, "낸다."), (50, 30, "- 2 -")],
        ])).unwrap());
        assert_eq!(text, "공급 계약서\n제1조 (목적)\n이 계약은 갑이 을에게 물품을 공급하는 조건을 정하고 서로 지킬 일을 적는 것을 목적으로 한다.\n제2조 (대금)\n② 갑은 물품을 받은 날부터 30일 안에 대금을 을이 정한 계좌로 틀림없이 보 낸다.");
    }

    #[test]
    fn draws_photos() {
        // 2 x 2, 24 bits, from the bottom: red, green / blue, white.
        let mut b = b"BM".to_vec();
        for n in [70, 0, 54, 40, 2, 2] {
            b.extend(i32::to_le_bytes(n));
        }
        b.extend([1, 0, 24, 0]);
        b.extend([0; 24]);
        b.extend([0, 0, 255, 0, 255, 0, 0, 0, 255, 0, 0, 255, 255, 255, 0, 0]);
        let (w, h, dots) = bitmap(&b).unwrap();
        assert_eq!((w, h, dots), (2, 2, vec![[0, 0, 255], [255, 255, 255], [255, 0, 0], [0, 255, 0]]));
        assert!(bitmap(&b[..60]).is_none());
        let a = app("ko");
        let id = put_in(&a, "사진.bmp", &b);
        let c = a.call("contracts.add", &json!({ "name": "사진 계약" })).unwrap()["id"].clone();
        let f = a.call("files.attach", &json!({ "contract": c, "up": id, "label": "스캔" })).unwrap()["id"].clone();
        let p = a.call("files.page", &json!({ "id": f, "n": 1, "width": 800 })).unwrap();
        assert!(p["src"].as_str().unwrap().starts_with("data:image/png;base64,iVBOR"));
        assert_eq!((&p["w"], &p["h"], &p["pages"]), (&json!(2), &json!(2), &json!(1)));
        let g = a.call("files.get", &json!({ "id": f })).unwrap();
        assert_eq!((&g["view"], &g["has_text"], &g["title"]), (&json!("image"), &json!(false), &json!("사진")));
        a.call("files.text", &json!({ "id": f, "text": "제1조 (목적)\n이 계약은 사진에 적힌 대로 물품을 공급하는 것을 정한다." })).unwrap();
        assert_eq!(a.call("contracts.get", &json!({ "id": c })).unwrap()["has_text"], true);
    }

    #[test]
    fn attaches_a_pdf_and_finds_words_on_its_page() {
        let a = app("ko");
        let up = put_in(&a, "공급.pdf", &paper(&[&[(50, 700, "처음 쪽에는 다른 말이 있다")], &[(50, 760, "제3조 (금액)"), (50, 740, "금액은 24,000,000원으로 한다.")]]));
        let c = a.call("contracts.add", &json!({ "name": "공급" })).unwrap()["id"].clone();
        let f = a.call("files.attach", &json!({ "contract": c, "up": up, "label": "" })).unwrap()["id"].clone();
        wait(|| a.call("files.get", &json!({ "id": f })).unwrap()["has_text"] == true);
        let found = a.call("files.find", &json!({ "id": f, "quote": "금액은 24,000,000원" })).unwrap();
        assert_eq!((found["at"].as_array().unwrap().len(), &found["page"]), (1, &json!(2)));
        let b: Vec<f64> = found["boxes"][0].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        assert!((b[0] - 50.0 / 595.0).abs() < 0.01 && b[1] > 0.08 && b[1] < 0.13 && b[2] > 0.1 && b[2] < 0.5 && b[3] < 0.05, "{b:?}");
        let none = a.call("files.find", &json!({ "id": f, "quote": "없는 말" })).unwrap();
        assert_eq!(none, json!({ "at": [] }));
        let p = a.call("files.page", &json!({ "id": f, "n": 2, "width": 700 })).unwrap();
        assert_eq!((&p["w"], &p["pages"]), (&json!(700), &json!(2)));
        assert_eq!(bad(&a, "files.page", json!({ "id": f, "n": 3, "width": 700 })), "error.gone");
        // What was put in goes out as it was; two of one name part.
        let g = a.call("files.write", &json!({ "contract": c, "title": "공급.pdf", "label": "", "body": "본문" })).unwrap()["id"].clone();
        assert_eq!(a.call("files.save", &json!({ "ids": [f, f, g] })).unwrap()["files"], json!(["out/공급.pdf", "out/공급 (2).pdf", "out/공급.pdf.docx"]));
        a.call("files.delete", &json!({ "id": f })).unwrap();
        assert_eq!(std::fs::read_dir(a.env().data.join("files")).unwrap().count(), 0);
    }

    #[test]
    fn takes_files_in_parts() {
        let a = app("ko");
        let up = |name: &str, b: &[u8]| a.call("up.done", &json!({ "up": put_in(&a, name, b) })).unwrap();
        let done = up(&"계약서.txt".nfd().collect::<String>(), "계약서\n제1조 (목적) 이 계약은 시험이다.".as_bytes());
        // The letters of a Mac's file name are put together.
        assert_eq!((&done["name"], &done["why"], &done["same"]), (&json!("계약서.txt"), &json!(""), &Value::Null));
        assert_eq!(up("a.hwp", b"HWP")["why"], "error.file_kind");
        assert_eq!(up("a.pdf", b"%PDF-1.7 nothing")["why"], "error.file_broken");
        let big = a.call("up.start", &json!({ "name": "big.pdf", "size": 60 * 1024 * 1024 })).unwrap()["up"].clone();
        assert_eq!(a.call("up.done", &json!({ "up": big })).unwrap()["why"], "error.file_big");
        let c = a.call("contracts.add", &json!({ "name": "첫 계약" })).unwrap()["id"].clone();
        a.call("files.attach", &json!({ "contract": c, "up": done["up"], "label": "" })).unwrap();
        assert_eq!(up("다른 이름.txt", "계약서\n제1조 (목적) 이 계약은 시험이다.".as_bytes())["same"], json!({ "contract": c, "name": "첫 계약" }));
        // The app puts dropped files into the plugin's folder.
        let dir = a.env().data.join("drop");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("x.txt"), "떨어뜨린 계약서").unwrap();
        assert_eq!(a.call("up.path", &json!({ "path": "drop/x.txt", "name": "x.txt" })).unwrap()["why"], "");
        assert_eq!(bad(&a, "up.path", json!({ "path": "../x.txt", "name": "x" })), "error.file_read");
        assert_eq!(bad(&a, "up.path", json!({ "path": "/etc/hosts", "name": "x.txt" })), "error.file_read");
    }

    #[test]
    fn holds_forty_files() {
        let a = app("ko");
        let c = a.call("contracts.add", &json!({ "name": "많은 파일" })).unwrap()["id"].clone();
        let add = || a.call("files.write", &json!({ "contract": c, "title": "글", "label": "", "body": "본문" }));
        let ids: Vec<Value> = (0..40).map(|_| add().unwrap()["id"].clone()).collect();
        assert_eq!(add().unwrap_err().1, "error.files_full");
        let turned: Vec<&Value> = ids.iter().rev().collect();
        a.call("files.order", &json!({ "contract": c, "ids": turned })).unwrap();
        assert_eq!(a.call("contracts.get", &json!({ "id": c })).unwrap()["files"][0]["id"], ids[39]);
        assert_eq!(bad(&a, "files.set", json!({ "id": ids[0], "label": "가".repeat(121) })), "error.too_long");
        assert_eq!(bad(&a, "files.write", json!({ "contract": c, "title": "글", "body": "가".repeat(12_001) })), "error.too_long");
        assert_eq!(bad(&a, "files.write", json!({ "contract": 99, "title": "글", "body": "가" })), "error.gone");
    }

    #[test]
    fn makes_names_every_system_takes() {
        assert_eq!(safe("a/b:c?.docx"), "a_b_c_.docx");
        assert_eq!(safe("../..\\x.pdf"), "_.._x.pdf");
        assert_eq!(safe(&format!("{}.pdf", "가".repeat(200))).chars().count(), 64);
        assert_eq!((stem("새벽소프트_2026.pdf"), stem("v1.2 final draft")), ("새벽소프트_2026".into(), "v1.2 final draft".into()));
    }
}
