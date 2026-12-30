//! What leaves the plugin: a work as a PDF, a list of works as CSV, and labels with QR signs.
use crate::common::{Cx, id, ids, local, prefs};
use crate::{files, fonts, names, state};
use krilla::Document;
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Rect, Size, Transform};
use krilla::image::Image;
use krilla::metadata::Metadata;
use krilla::page::PageSettings;
use krilla::paint::Fill;
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::serde_json::{Value, json};

const A4: (f32, f32) = (595.276, 841.89);
const EDGE: f32 = 48.0;
const WIDE: f32 = A4.0 - 2.0 * EDGE;
const PHOTOS: usize = 6;
/// Red, green and blue.
type Ink = (u8, u8, u8);
const DARK: Ink = (34, 34, 34);
const SOFT: Ink = (110, 110, 110);
const RULE: Ink = (210, 210, 210);

enum Mark {
    Text { x: f32, y: f32, size: f32, weight: u16, color: Ink, words: String },
    Box { x: f32, y: f32, w: f32, h: f32, color: Ink },
    Photo { x: f32, y: f32, w: f32, h: f32, image: Image },
}

/// Pages filled from the top. `y` is where the next line stands.
struct Paper<'a> {
    lang: &'a str,
    pages: Vec<Vec<Mark>>,
    y: f32,
}

impl Paper<'_> {
    fn mark(&mut self, m: Mark) {
        self.pages.last_mut().expect("there is always a page").push(m);
    }

    fn room(&mut self, height: f32) {
        if self.y + height > A4.1 - EDGE {
            self.pages.push(vec![]);
            self.y = EDGE;
        }
    }

    fn text(&mut self, x: f32, y: f32, size: f32, weight: u16, color: Ink, words: &str) {
        self.mark(Mark::Text { x, y, size, weight, color, words: words.into() });
    }

    /// Text broken into lines of at most `wide`.
    fn lines(&self, words: &str, size: f32, weight: u16, wide: f32) -> Vec<String> {
        let mut out = vec![];
        for part in words.lines() {
            let mut line = String::new();
            for piece in pieces(part) {
                if !line.is_empty() && fonts::width(self.lang, weight, size, &format!("{line}{}", piece.trim_end())) > wide {
                    out.push(std::mem::take(&mut line).trim_end().to_string());
                }
                line += piece;
                // A word longer than the line.
                while fonts::width(self.lang, weight, size, &line) > wide && line.chars().count() > 1 {
                    let mut keep = String::new();
                    for c in line.chars() {
                        if !keep.is_empty() && fonts::width(self.lang, weight, size, &format!("{keep}{c}")) > wide {
                            break;
                        }
                        keep.push(c);
                    }
                    if keep.len() >= line.len() {
                        break;
                    }
                    line = line[keep.len()..].to_string();
                    out.push(keep);
                }
            }
            out.push(line.trim_end().to_string());
        }
        out
    }

    fn write(&mut self, words: &str, size: f32, weight: u16, color: Ink) {
        for line in self.lines(words, size, weight, WIDE) {
            self.room(size * 1.5);
            self.text(EDGE, self.y + size, size, weight, color, &line);
            self.y += size * 1.5;
        }
    }

    fn title(&mut self, words: &str) {
        self.room(48.0);
        self.y += 14.0;
        self.text(EDGE, self.y + 11.0, 11.0, 700, DARK, words);
        self.y += 20.0;
    }

    fn rule(&mut self) {
        self.mark(Mark::Box { x: EDGE, y: self.y, w: WIDE, h: 0.6, color: RULE });
        self.y += 6.0;
    }

    /// Cells side by side, the last one at the right edge. `parts` are shares of the width.
    fn row(&mut self, cells: &[String], parts: &[f32], weight: u16) {
        let lines: Vec<Vec<String>> = cells.iter().zip(parts).map(|(c, p)| self.lines(c, 9.5, weight, WIDE * p - 8.0)).collect();
        let most = lines.iter().map(Vec::len).max().unwrap_or(1).max(1);
        self.room(most as f32 * 14.0 + 4.0);
        let mut x = EDGE;
        for (n, (cell, part)) in lines.iter().zip(parts).enumerate() {
            for (i, line) in cell.iter().enumerate() {
                let own = fonts::width(self.lang, weight, 9.5, line);
                let at = if n > 0 && n + 1 == cells.len() { EDGE + WIDE - own } else { x };
                self.text(at, self.y + 10.0 + i as f32 * 14.0, 9.5, weight, DARK, line);
            }
            x += WIDE * part;
        }
        self.y += most as f32 * 14.0 + 4.0;
    }

    fn finish(self, title: &str) -> Out<Vec<u8>> {
        let broken = |e: String| {
            eprintln!("pdf: {e}");
            user("error.pdf")
        };
        if !fonts::any() {
            return Err(broken("no font on this computer".into()));
        }
        let fill = |(r, g, b): Ink| Some(Fill { paint: rgb::Color::new(r, g, b).into(), ..Fill::default() });
        let mut document = Document::new();
        for page in &self.pages {
            let mut sheet = document.start_page_with(PageSettings::from_wh(A4.0, A4.1).ok_or_else(|| broken("page size".into()))?);
            let mut on = sheet.surface();
            for m in page {
                match m {
                    Mark::Text { x, y, size, weight, color, words } => {
                        on.set_fill(fill(*color));
                        let mut at = *x;
                        for run in fonts::runs(self.lang, *weight, words) {
                            on.draw_glyphs(Point::from_xy(at, *y), &run.glyphs, run.font, words, *size, false);
                            at += size * run.width;
                        }
                    }
                    Mark::Box { x, y, w, h, color } => {
                        let mut path = PathBuilder::new();
                        if let Some(r) = Rect::from_xywh(*x, *y, *w, *h) {
                            path.push_rect(r);
                        }
                        on.set_fill(fill(*color));
                        if let Some(path) = path.finish() {
                            on.draw_path(&path);
                        }
                    }
                    Mark::Photo { x, y, w, h, image } => {
                        if let Some(size) = Size::from_wh(*w, *h) {
                            on.push_transform(&Transform::from_translate(*x, *y));
                            on.draw_image(image.clone(), size);
                            on.pop();
                        }
                    }
                }
            }
            on.finish();
            sheet.finish();
        }
        document.set_metadata(Metadata::new().language(self.lang.to_string()).title(title.to_string()));
        document.finish().map_err(|e| broken(format!("{e:?}")))
    }
}

/// Where a line may break: after a space, and after each letter of Chinese and Japanese.
fn pieces(text: &str) -> Vec<&str> {
    let free = |c: char| matches!(c, '\u{3040}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}');
    let (mut out, mut from) = (vec![], 0);
    for (i, c) in text.char_indices() {
        let next = i + c.len_utf8();
        if c.is_whitespace() || free(c) {
            out.push(&text[from..next]);
            from = next;
        }
    }
    out.push(&text[from..]);
    out
}

fn picture(name: &str, bytes: Vec<u8>) -> Option<Image> {
    match name.rsplit_once('.')?.1.to_lowercase().as_str() {
        "png" => Image::from_png(bytes.into(), true).ok(),
        "webp" => Image::from_webp(bytes.into(), true).ok(),
        "jpg" | "jpeg" => Image::from_jpeg(bytes.into(), true).ok(),
        _ => None,
    }
}

/// 2026-12-30 14:05, read the same in every language.
fn when(v: &Value) -> String {
    v.as_i64().map(|ms| local(ms).format("%Y-%m-%d %H:%M").to_string()).unwrap_or_else(|| "–".into())
}

fn plain(v: &Value) -> String {
    match v {
        Value::Number(n) => grouped(&n.to_string()),
        Value::String(s) if !s.is_empty() => s.clone(),
        _ => "–".into(),
    }
}

/// 1234567.5 as 1,234,567.5.
fn grouped(n: &str) -> String {
    let (sign, n) = n.strip_prefix('-').map_or(("", n), |n| ("-", n));
    let (whole, rest) = n.split_once('.').map_or((n, String::new()), |(w, r)| (w, format!(".{r}")));
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    format!("{sign}{out}{rest}")
}

pub fn work(x: &Cx, a: &Value) -> Rpc {
    let id = id(a, "id")?;
    let w = state::detail(x, &json!({ "kind": "work", "id": id }))?;
    let (people, places, vendors) = (names::all(x, "people")?, names::all(x, "locations")?, names::all(x, "vendors")?);
    let currency = prefs(x)?.currency;
    let money = |v: &Value| format!("{} {currency}", plain(v));
    let name = |all: &std::collections::HashMap<i64, String>, v: &Value| v.as_i64().and_then(|i| all.get(&i).cloned()).unwrap_or_else(|| "–".into());
    let asset = match w["asset"].as_i64() {
        Some(a) => db::one(x.c, "SELECT name FROM assets WHERE id = ?1", [a], |r| r.get::<_, String>(0))?.unwrap_or_default(),
        None => "–".into(),
    };
    let word = |space: &str, v: &Value| x.t(&format!("{space}.{}", v.as_str().unwrap_or("none")), &[]);
    let mut p = Paper { lang: &x.env.lang, pages: vec![vec![]], y: EDGE };
    p.write(&format!("#{}", w["number"]), 10.0, 400, SOFT);
    p.write(w["title"].as_str().unwrap_or_default(), 18.0, 700, DARK);
    p.y += 6.0;
    p.rule();
    let who: Vec<String> = ids(&w["assignees"]).iter().filter_map(|i| people.get(i).cloned()).collect();
    let facts = [
        ("status", word("work_status", &w["status"])),
        ("priority", word("priority", &w["priority"])),
        ("kind", word("kind", &w["kind"])),
        ("asset", asset),
        ("location", name(&places, &w["location"])),
        ("assignees", if who.is_empty() { "–".into() } else { who.join(", ") }),
        ("due", when(&w["due"])),
        ("done", when(&w["done"])),
        ("vendor", name(&vendors, &w["vendor"])),
    ];
    for pair in facts.chunks(2) {
        let cell = |f: &(&str, String)| format!("{}: {}", x.t(&format!("pdf.{}", f.0), &[]), f.1);
        let y = p.y;
        let mut low = y;
        for (n, f) in pair.iter().enumerate() {
            for (i, line) in p.lines(&cell(f), 10.0, 400, WIDE / 2.0 - 10.0).into_iter().enumerate() {
                p.text(EDGE + n as f32 * WIDE / 2.0, y + 11.0 + i as f32 * 15.0, 10.0, 400, DARK, &line);
                low = low.max(y + (i + 1) as f32 * 15.0);
            }
        }
        p.y = low + 2.0;
    }
    for key in ["about", "diagnosis", "repair", "trouble"] {
        if let Some(words) = w[key].as_str().filter(|t| !t.is_empty()) {
            p.title(&x.t(&format!("pdf.{key}"), &[]));
            p.write(words, 10.0, 400, DARK);
        }
    }
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let head = |p: &mut Paper, keys: &[&str], parts: &[f32]| {
        p.row(&keys.iter().map(|k| x.t(&format!("pdf.{k}"), &[])).collect::<Vec<_>>(), parts, 700);
        p.rule();
    };
    let (parts, times, costs) = (list(&w["parts"]), list(&w["times"]), list(&w["costs"]));
    if !parts.is_empty() {
        p.title(&x.t("pdf.parts", &[]));
        let shares = [0.45, 0.15, 0.2, 0.2];
        head(&mut p, &["name", "qty", "price", "amount"], &shares);
        for r in &parts {
            p.row(&[plain(&r["name"]), format!("{} {}", plain(&r["qty"]), r["unit"].as_str().unwrap_or_default()), plain(&r["price"]), money(&r["amount"])], &shares, 400);
        }
    }
    if !times.is_empty() {
        p.title(&x.t("pdf.times", &[]));
        let shares = [0.45, 0.25, 0.1, 0.2];
        head(&mut p, &["name", "person", "minutes", "amount"], &shares);
        for r in &times {
            let about = [word("time_kind", &r["kind"]), r["about"].as_str().unwrap_or_default().to_string()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ");
            p.row(&[about, name(&people, &r["person"]), plain(&r["minutes"]), money(&r["amount"])], &shares, 400);
        }
    }
    if !costs.is_empty() {
        p.title(&x.t("pdf.costs", &[]));
        let shares = [0.5, 0.3, 0.2];
        head(&mut p, &["name", "person", "amount"], &shares);
        for r in &costs {
            let about = [word("cost_kind", &r["kind"]), r["about"].as_str().unwrap_or_default().to_string()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ");
            p.row(&[about, name(&people, &r["person"]), money(&r["amount"])], &shares, 400);
        }
    }
    if parts.len() + times.len() + costs.len() > 0 {
        p.rule();
        p.row(&[x.t("pdf.total", &[]), money(&w["sums"]["total"])], &[0.6, 0.4], 700);
    }
    let photos = list(&w["files"]);
    let photos: Vec<Image> = photos.iter().filter_map(|f| files::bytes(x, f["id"].as_i64()?).ok()).filter_map(|(name, bytes)| picture(&name, bytes)).take(PHOTOS).collect();
    if !photos.is_empty() {
        p.title(&x.t("pdf.photos", &[]));
        for pair in photos.chunks(2) {
            let wide = WIDE / 2.0 - 6.0;
            let fitted: Vec<(f32, f32)> = pair.iter().map(|i| { let (w, h) = i.size(); let k = (wide / w.max(1) as f32).min(240.0 / h.max(1) as f32); (w as f32 * k, h as f32 * k) }).collect();
            let tall = fitted.iter().map(|s| s.1).fold(0.0, f32::max);
            p.room(tall + 12.0);
            for (n, (image, (w, h))) in pair.iter().zip(fitted).enumerate() {
                p.mark(Mark::Photo { x: EDGE + n as f32 * (wide + 12.0), y: p.y, w, h, image: image.clone() });
            }
            p.y += tall + 12.0;
        }
    }
    let title = format!("#{} {}", w["number"], w["title"].as_str().unwrap_or_default());
    let bytes = p.finish(&title)?;
    files::give(x.env, &[(format!("{title}.pdf"), bytes)])
}

/// A cell a spreadsheet does not run as a formula.
fn cell(text: &str) -> String {
    if text.starts_with(['=', '+', '-', '@', '\t']) && text.parse::<f64>().is_err() { format!("'{text}") } else { text.into() }
}

pub fn works(x: &Cx, a: &Value) -> Rpc {
    let wanted = ids(&a["ids"]);
    let rows = crate::works::rows(x)?;
    let (people, places, groups) = (names::all(x, "people")?, names::all(x, "locations")?, names::all(x, "categories")?);
    let assets: std::collections::HashMap<i64, String> = db::all(x.c, "SELECT id, name FROM assets", [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
    let broken = |e: csv::Error| {
        eprintln!("csv: {e}");
        user("error.storage")
    };
    let mut out = csv::Writer::from_writer(vec![]);
    let heads = ["number", "title", "status", "priority", "kind", "assignees", "due", "asset", "location", "categories", "created", "done", "total"];
    out.write_record(heads.map(|k| x.t(&format!("pdf.{k}"), &[]))).map_err(broken)?;
    let by_id: std::collections::HashMap<i64, &Value> = rows.iter().filter_map(|w| Some((w["id"].as_i64()?, w))).collect();
    for w in wanted.iter().filter_map(|id| by_id.get(id)) {
        let named = |all: &std::collections::HashMap<i64, String>, key: &str| match &w[key] {
            Value::Array(_) => ids(&w[key]).iter().filter_map(|i| all.get(i).cloned()).collect::<Vec<_>>().join(", "),
            v => v.as_i64().and_then(|i| all.get(&i).cloned()).unwrap_or_default(),
        };
        let time = |key: &str| w[key].as_i64().map(|ms| local(ms).format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default();
        let word = |space: &str, key: &str| x.t(&format!("{space}.{}", w[key].as_str().unwrap_or("none")), &[]);
        let row = [
            w["number"].to_string(), w["title"].as_str().unwrap_or_default().into(), word("work_status", "status"), word("priority", "priority"), word("kind", "kind"),
            named(&people, "assignees"), time("due"), named(&assets, "asset"), named(&places, "location"), named(&groups, "categories"), time("created"), time("done"), w["total"].to_string(),
        ];
        out.write_record(row.map(|c| cell(&c))).map_err(broken)?;
    }
    // Excel reads a CSV as UTF-8 only with this mark.
    let mut bytes = "\u{feff}".as_bytes().to_vec();
    bytes.extend(out.into_inner().map_err(|e| broken(e.into_error().into()))?);
    files::give(x.env, &[(format!("{} {}.csv", x.t("pdf.works_file", &[]), x.today()), bytes)])
}

/// A4 sheets of 3 by 8 labels.
pub fn labels(x: &Cx, a: &Value) -> Rpc {
    let wanted = ids(&a["ids"]);
    let mut p = Paper { lang: &x.env.lang, pages: vec![], y: EDGE };
    let (across, down) = ((A4.0 - 36.0) / 3.0, (A4.1 - 48.0) / 8.0);
    let mut n = 0;
    for id in wanted {
        let Some((name, code)) = db::one(x.c, "SELECT name, code FROM assets WHERE id = ?1 AND deleted IS NULL", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? else { continue };
        if n % 24 == 0 {
            p.pages.push(vec![]);
        }
        let (left, top) = (18.0 + (n % 3) as f32 * across, 24.0 + (n % 24 / 3) as f32 * down);
        let squares = files::squares(&code);
        let side = 76.0 / squares.len().max(1) as f32;
        for (r, row) in squares.iter().enumerate() {
            // Neighbors as one box: single squares show hairlines between them.
            let mut from = 0;
            while from < row.len() {
                let long = row[from..].iter().take_while(|on| **on).count();
                if long > 0 {
                    p.mark(Mark::Box { x: left + 8.0 + from as f32 * side, y: top + 12.0 + r as f32 * side, w: long as f32 * side, h: side + 0.05, color: (0, 0, 0) });
                }
                from += long.max(1);
            }
        }
        // A code of up to 100 letters has to stay beside its own sign.
        let long = fonts::width(p.lang, 400, 9.0, &code) > across - 104.0;
        let size = if long { 7.0 } else { 9.0 };
        let code = p.lines(&code, size, 400, across - 104.0);
        let step = size + 1.5;
        let low = top + 86.0 - (code.len().saturating_sub(1)) as f32 * step;
        let room = ((low - size - top - 14.0) / 13.0).clamp(1.0, 4.0) as usize;
        for (i, line) in p.lines(&name, 9.5, 700, across - 104.0).iter().take(room).enumerate() {
            p.text(left + 94.0, top + 20.0 + i as f32 * 13.0, 9.5, 700, DARK, line);
        }
        for (i, line) in code.iter().enumerate() {
            p.text(left + 94.0, low + i as f32 * step, size, 400, SOFT, line);
        }
        n += 1;
    }
    if n == 0 {
        return Err(user("error.gone"));
    }
    let name = x.t("pdf.labels_file", &[]);
    let bytes = p.finish(&name)?;
    files::give(x.env, &[(format!("{name}.pdf"), bytes)])
}
