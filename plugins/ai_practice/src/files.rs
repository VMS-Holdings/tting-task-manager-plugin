//! Files that come in, as text for the model, and files that go out for the person to keep.
use crate::app::Cx;
use crate::db::one;
use crate::rpc::{Out, Rpc, s, user};
use base64::Engine;
use chrono::{Local, TimeZone};
use roxmltree::{Document, Node, ParsingOptions};
use serde_json::{Value, json};
use std::io::{Cursor, Read};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Component, Path, PathBuf};
use zip::ZipArchive;

const MB: u64 = 1024 * 1024;
/// Text kept of a file. The model reads less than this.
const LETTERS: usize = 60_000;
/// What one part of an office file, and all parts together, may unpack to.
const PART: u64 = 20 * MB;
const PARTS: u64 = 60 * MB;
const NAME: usize = 100;
/// Empty cells are filled in only this far to the right.
const COLUMNS: usize = 200;

// ---------- names and places ----------
/// A name every system can store.
fn safe_name(text: &str) -> String {
    let safe: String = text.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
    let safe = safe.trim().trim_matches('.').trim();
    if safe.is_empty() { "file".into() } else { safe.into() }
}

fn short(text: &str) -> String {
    safe_name(&text.chars().take(NAME).collect::<String>())
}

/// Writes a file for the person into `out/`, where the app takes it from. `title` becomes its name.
pub fn out(x: &Cx, title: &str, end: &str, text: &str) -> Rpc {
    let name = format!("{}.{end}", short(title));
    let dir = x.env.data.join("out");
    std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(dir.join(&name), text)).map_err(|_| user("error.storage"))?;
    Ok(json!({ "file": format!("out/{name}"), "name": name }))
}

/// A moment in this computer's time zone.
pub fn when(at: i64) -> String {
    Local.timestamp_millis_opt(at).single().map(|t| t.format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default()
}

/// A plain file inside the plugin's data folder. Links that lead outside do not count.
fn inside(data: &Path, path: &str) -> Option<PathBuf> {
    let given = Path::new(path);
    if given.components().any(|c| c == Component::ParentDir) {
        return None;
    }
    let root = data.canonicalize().ok()?;
    let real = root.join(given).canonicalize().ok()?;
    (real.starts_with(&root) && real.is_file()).then_some(real)
}

// ---------- coming in ----------
/// `use`: a course is written from it (`learn`), or it is handed in (`task`), readable or not.
fn most(a: &Value) -> Out<u64> {
    match s(a, "use").as_str() {
        "learn" => Ok(10 * MB),
        "task" => Ok(50 * MB),
        _ => Err(user("error.bad_value")),
    }
}

pub fn take(x: &Cx, a: &Value) -> Rpc {
    let most = most(a)?;
    let from = inside(&x.env.data, &s(a, "path")).ok_or_else(|| user("error.file_wait"))?;
    if from.metadata().map_err(|_| user("error.file_wait"))?.len() > most {
        return Err(user("error.file_big"));
    }
    keep(x, a, std::fs::read(&from).map_err(|_| user("error.file_wait"))?)
}

pub fn put(x: &Cx, a: &Value) -> Rpc {
    let most = most(a)?;
    let data = a["data"].as_str().unwrap_or_default();
    if data.len() as u64 > most.div_ceil(3) * 4 {
        return Err(user("error.file_big"));
    }
    keep(x, a, base64::engine::general_purpose::STANDARD.decode(data).map_err(|_| user("error.file_wait"))?)
}

/// Words given by an assistant, as if they came in a file.
pub fn from_text(x: &Cx, text: &str) -> Out<i64> {
    let file = keep(x, &json!({ "name": "source.txt", "use": "learn" }), text.as_bytes().to_vec())?;
    Ok(file["id"].as_i64().unwrap_or(0))
}

fn keep(x: &Cx, a: &Value, bytes: Vec<u8>) -> Rpc {
    let name = safe_name(&s(a, "name"));
    let learn = s(a, "use") == "learn";
    let text = match read(&name, &bytes, &x.env.lang) {
        Ok(text) => Some(text),
        Err(e) if learn => return Err(e),
        Err(_) => None,
    };
    x.c.execute("INSERT INTO files (name, path, size, text, at) VALUES (?1, '', ?2, ?3, ?4)", (&name, bytes.len() as i64, &text, x.now))?;
    let id = x.c.last_insert_rowid();
    let path = format!("files/{id}-{}", name.chars().rev().take(NAME).collect::<Vec<_>>().into_iter().rev().collect::<String>());
    let to = x.env.data.join(&path);
    std::fs::create_dir_all(x.env.data.join("files")).and_then(|()| std::fs::write(to, &bytes)).map_err(|_| user("error.storage"))?;
    x.c.execute("UPDATE files SET path = ?2 WHERE id = ?1", (id, path))?;
    view(x, id)
}

pub fn view(x: &Cx, id: i64) -> Rpc {
    let row = |r: &rusqlite::Row<'_>| Ok(json!({ "id": id, "name": r.get::<_, String>(0)?, "size": r.get::<_, i64>(1)?, "readable": r.get::<_, bool>(2)? }));
    one(x.c, "SELECT name, size, text IS NOT NULL FROM files WHERE id = ?1", [id], row)?.ok_or_else(|| user("error.gone"))
}

/// The text of a file, or nothing for one that cannot be read.
pub fn text(x: &Cx, id: i64) -> Out<Option<String>> {
    one(x.c, "SELECT text FROM files WHERE id = ?1", [id], |r| r.get(0))?.ok_or_else(|| user("error.gone"))
}

pub fn remove(x: &Cx, id: i64) -> Out<()> {
    if let Some(path) = one(x.c, "SELECT path FROM files WHERE id = ?1", [id], |r| r.get::<_, String>(0))? {
        let _ = std::fs::remove_file(x.env.data.join(path));
    }
    x.c.execute("DELETE FROM files WHERE id = ?1", [id])?;
    Ok(())
}

// ---------- reading ----------
fn unreadable<E>(_: E) -> crate::rpc::Fault {
    user("error.file_kind")
}

/// The words of a file, from its start.
pub fn read(name: &str, bytes: &[u8], lang: &str) -> Out<String> {
    let end = name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    let text = match end.as_str() {
        "txt" | "md" | "csv" => decode(bytes, lang),
        "docx" => office(bytes, |n| n == "word/document.xml", paragraphs)?,
        "pptx" => office(bytes, |n| n.starts_with("ppt/slides/slide") && n.ends_with(".xml"), paragraphs)?,
        "xlsx" => sheets(bytes)?,
        // The reader of PDF files panics on some broken ones.
        "pdf" => catch_unwind(AssertUnwindSafe(|| pdf_extract::extract_text_from_mem(bytes))).map_err(unreadable)?.map_err(unreadable)?,
        _ => return Err(user("error.file_kind")),
    };
    let text = tidy(&text);
    if text.chars().any(char::is_alphanumeric) { Ok(text) } else { Err(user("error.file_empty")) }
}

/// UTF-8, a marked UTF-16, else an old encoding that reads it without a wrong letter, that of the person's language first.
fn decode(bytes: &[u8], lang: &str) -> String {
    if let Some((enc, _)) = encoding_rs::Encoding::for_bom(bytes) {
        return enc.decode(bytes).0.into_owned();
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.into();
    }
    use encoding_rs::{EUC_KR, GB18030, SHIFT_JIS, WINDOWS_1252};
    let old = match lang {
        "ko" => vec![EUC_KR, SHIFT_JIS, GB18030],
        "ja" => vec![SHIFT_JIS, EUC_KR, GB18030],
        "zh-Hans" => vec![GB18030, EUC_KR, SHIFT_JIS],
        _ => vec![WINDOWS_1252],
    };
    let read = old.iter().map(|e| e.decode(bytes)).find(|(_, _, wrong)| !wrong);
    read.map_or_else(|| WINDOWS_1252.decode(bytes).0.into_owned(), |(text, ..)| text.into_owned())
}

fn tidy(text: &str) -> String {
    let text: String = text.chars().filter(|c| *c != '\r').map(|c| if c.is_control() && c != '\n' && c != '\t' { ' ' } else { c }).take(LETTERS).collect();
    let mut lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    lines.dedup_by(|a, b| a.is_empty() && b.is_empty());
    lines.join("\n").trim().to_string()
}

struct Office {
    zip: ZipArchive<Cursor<Vec<u8>>>,
    left: u64,
}

impl Office {
    fn open(bytes: &[u8]) -> Out<Self> {
        Ok(Office { zip: ZipArchive::new(Cursor::new(bytes.to_vec())).map_err(unreadable)?, left: PARTS })
    }

    /// Reads one part. A small file that unpacks to a huge one is stopped on the way.
    fn part(&mut self, name: &str) -> Out<String> {
        let most = PART.min(self.left);
        let mut text = String::new();
        self.zip.by_name(name).map_err(unreadable)?.take(most + 1).read_to_string(&mut text).map_err(unreadable)?;
        if text.len() as u64 > most {
            return Err(user("error.file_big"));
        }
        self.left -= text.len() as u64;
        Ok(text)
    }

    /// Parts of the same kind in the order of their numbers: slide2 before slide10.
    fn names(&self, wanted: impl Fn(&str) -> bool) -> Vec<String> {
        let mut names: Vec<String> = self.zip.file_names().flatten().map(|n| n.into_owned()).filter(|n| wanted(n)).collect();
        names.sort_by_key(|n| (n.len(), n.clone()));
        names
    }
}

fn parse(xml: &str) -> Out<Document<'_>> {
    Document::parse_with_options(xml, ParsingOptions { allow_dtd: false, nodes_limit: 2_000_000, ..ParsingOptions::default() }).map_err(unreadable)
}

fn office(bytes: &[u8], wanted: impl Fn(&str) -> bool, read: impl Fn(&Document) -> String) -> Out<String> {
    let mut file = Office::open(bytes)?;
    let mut out = vec![];
    for name in file.names(wanted) {
        out.push(read(&parse(&file.part(&name)?)?));
    }
    Ok(out.join("\n\n"))
}

fn is(n: &Node, name: &str) -> bool {
    n.tag_name().name() == name
}

/// Every paragraph on its own line; the cells of a table row side by side.
fn paragraphs(doc: &Document) -> String {
    let words = |p: Node| -> String {
        p.descendants()
            .filter_map(|n| match n.tag_name().name() {
                "t" => n.text().map(String::from),
                "tab" => Some("\t".into()),
                "br" => Some("\n".into()),
                _ => None,
            })
            .collect()
    };
    let mut out = String::new();
    for n in doc.descendants() {
        if is(&n, "tr") && !n.ancestors().skip(1).any(|a| is(&a, "tr")) {
            let cells: Vec<String> = n.children().filter(|c| is(c, "tc")).map(|c| c.descendants().filter(|p| is(p, "p")).map(words).collect::<Vec<_>>().join(" ")).collect();
            out += &format!("| {} |\n", cells.join(" | "));
        } else if is(&n, "p") && !n.ancestors().any(|a| is(&a, "tr")) {
            out += &words(n);
            out.push('\n');
        }
    }
    out
}

/// `C7` is in column 3.
fn column(name: &str) -> usize {
    name.bytes().take_while(u8::is_ascii_uppercase).take(3).fold(0, |n, b| n * 26 + (b - b'A') as usize + 1)
}

fn sheets(bytes: &[u8]) -> Out<String> {
    let mut file = Office::open(bytes)?;
    let words = |n: Node| -> String { n.descendants().filter(|t| is(t, "t") && !t.ancestors().any(|a| is(&a, "rPh"))).filter_map(|t| t.text()).collect() };
    let shared: Vec<String> = match file.names(|n| n == "xl/sharedStrings.xml").first() {
        Some(name) => parse(&file.part(name)?)?.descendants().filter(|n| is(n, "si")).map(words).collect(),
        None => vec![],
    };
    let mut out = vec![];
    for name in file.names(|n| n.starts_with("xl/worksheets/sheet") && n.ends_with(".xml")) {
        let xml = file.part(&name)?;
        let doc = parse(&xml)?;
        let mut text = String::new();
        for row in doc.descendants().filter(|n| is(n, "row")) {
            let cell = |c: Node| {
                let v = c.children().find(|n| is(n, "v")).and_then(|n| n.text()).unwrap_or_default();
                match c.attribute("t") {
                    Some("s") => v.parse::<usize>().ok().and_then(|i| shared.get(i).cloned()).unwrap_or_default(),
                    Some("inlineStr") => words(c),
                    _ => v.to_string(),
                }
            };
            let mut cells: Vec<String> = vec![];
            for c in row.children().filter(|c| is(c, "c")) {
                // Empty cells are left out of the file: the place of a cell is in its name.
                let place = column(c.attribute("r").unwrap_or_default()).min(COLUMNS);
                cells.resize(cells.len().max(place.saturating_sub(1)), String::new());
                cells.push(cell(c));
            }
            if cells.iter().any(|c| !c.is_empty()) {
                text += &format!("{}\n", cells.join("\t"));
            }
        }
        out.push(text);
    }
    Ok(out.join("\n"))
}
