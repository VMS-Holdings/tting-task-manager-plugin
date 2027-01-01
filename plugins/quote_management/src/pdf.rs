//! Prints papers. First everything gets its place on pages, then the pages are drawn: only then is it known how many there are.
use crate::fonts::{Drawn, Fonts, tidy};
use crate::files;
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Rect, Size, Transform};
use krilla::image::Image;
use krilla::metadata::Metadata;
use krilla::page::PageSettings;
use krilla::paint::Fill;
use krilla::surface::Surface;
use krilla::text::{GlyphId, KrillaGlyph};
use plugin_kit::App;
use plugin_kit::rpc::{Out, s, user};
use plugin_kit::serde_json::Value;

type Color = (u8, u8, u8);
const INK: Color = (0x2a, 0x28, 0x26);
const QUIET: Color = (0x6a, 0x65, 0x61);
const LINE: Color = (0xde, 0xda, 0xd6);
const HEAD: Color = (0xf3, 0xf0, 0xec);
const PART: Color = (0xfa, 0xf8, 0xf6);
const WHITE: Color = (0xff, 0xff, 0xff);

const SIDE: f32 = 38.0;
const TOP: f32 = 38.0;
const BOTTOM: f32 = 46.0;
const TITLE: f32 = 16.0;
const LARGE: f32 = 12.0;
const BODY: f32 = 9.0;
/// Between the edge of a cell and its text.
const IN_X: f32 = 6.0;
const IN_Y: f32 = 5.5;

fn lead(size: f32) -> f32 {
    (size * 1.45).ceil()
}

enum Mark {
    Text { x: f32, y: f32, size: f32, bold: bool, color: Color, text: String },
    Box { x: f32, y: f32, w: f32, h: f32, color: Color },
    Picture { which: &'static str, x: f32, y: f32, w: f32, h: f32 },
}

/// The pictures a paper may have, with their size in points.
#[derive(Default)]
struct Pictures {
    logo: Option<Image>,
    sign: Option<Image>,
}

impl Pictures {
    fn read(app: &App) -> Out<Self> {
        let one = |which: &str| -> Out<Option<Image>> { files::picture(app, which)?.map(|bytes| files::image(&bytes)).transpose() };
        Ok(Pictures { logo: one("logo")?, sign: one("sign")? })
    }

    fn of(&self, which: &str) -> Option<&Image> {
        if which == "logo" { self.logo.as_ref() } else { self.sign.as_ref() }
    }
}

/// How large a picture is drawn, inside the given size.
fn within(image: &Image, w: f32, h: f32) -> (f32, f32) {
    let (iw, ih) = image.size();
    let by = (w / iw as f32).min(h / ih as f32).min(1.0);
    (iw as f32 * by, ih as f32 * by)
}

fn is_wide_script(c: char) -> bool {
    matches!(c as u32, 0x2E80..=0x2FFF | 0x3001..=0x30FF | 0x31F0..=0x31FF | 0x3400..=0x9FFF | 0xF900..=0xFAFF | 0xFF01..=0xFFEF | 0x20000..=0x3FFFF)
}

/// Marks that do not begin a line.
fn stays_behind(c: char) -> bool {
    "、。，．・：；？！」』）】〉》〕］｝ー々ぁぃぅぇぉっゃゅょァィゥェォッャュョ,.)]}!?:;%".contains(c)
}

fn opens(c: char) -> bool {
    "「『（【〈《〔［｛([{".contains(c)
}

/// Lines no wider than `wide`. Breaks at spaces, between Chinese and Japanese characters, and inside a word only when it is longer
/// than a line.
fn wrap(fonts: &Fonts, text: &str, size: f32, bold: bool, wide: f32) -> Vec<String> {
    let mut out = vec![];
    for line in tidy(text).split('\n') {
        let chars: Vec<char> = line.trim_end().chars().collect();
        let (mut from, mut at, mut used, mut cut) = (0, 0, 0.0f32, None);
        while at < chars.len() {
            let c = chars[at];
            if at > from {
                let before = chars[at - 1];
                if before == ' ' || ((is_wide_script(c) || is_wide_script(before)) && !stays_behind(c) && !opens(before)) {
                    cut = Some(at);
                }
            }
            let w = fonts.find(c, bold).wide * size;
            if used + w > wide + 0.01 && at > from && c != ' ' {
                let end = cut.take().unwrap_or(at);
                out.push(chars[from..end].iter().collect::<String>().trim_end().to_string());
                from = end;
                used = fonts.width(&chars[from..at].iter().collect::<String>(), size, bold);
                continue;
            }
            used += w;
            at += 1;
        }
        out.push(chars[from..].iter().collect::<String>().trim_end().to_string());
    }
    while out.len() > 1 && out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    out
}

struct Layout<'a> {
    fonts: &'a Fonts,
    pages: Vec<Vec<Mark>>,
    width: f32,
    height: f32,
    y: f32,
}

#[derive(Clone)]
struct Styled {
    text: String,
    bold: bool,
    color: Color,
}

struct Column {
    key: String,
    label: String,
    num: bool,
    x: f32,
    wide: f32,
}

impl Layout<'_> {
    fn right(&self) -> f32 {
        self.width - SIDE
    }

    fn inside(&self) -> f32 {
        self.width - 2.0 * SIDE
    }

    fn end(&self) -> f32 {
        self.height - BOTTOM
    }

    fn mark(&mut self, mark: Mark) {
        if let Some(page) = self.pages.last_mut() {
            page.push(mark);
        }
    }

    fn page(&mut self) {
        self.pages.push(vec![]);
        self.y = TOP;
    }

    /// Goes on to the next page when less than `h` is left.
    fn room(&mut self, h: f32) {
        if self.y + h > self.end() && self.y > TOP {
            self.page();
        }
    }

    /// One line whose box begins at `y`.
    fn text(&mut self, x: f32, y: f32, text: &str, size: f32, bold: bool, color: Color) {
        if !text.is_empty() {
            let y = y + (lead(size) - size) / 2.0 + size * 0.85;
            self.mark(Mark::Text { x, y, size, bold, color, text: text.to_string() });
        }
    }

    fn text_right(&mut self, right: f32, y: f32, text: &str, size: f32, bold: bool, color: Color) {
        let x = right - self.fonts.width(text, size, bold);
        self.text(x, y, text, size, bold, color);
    }

    fn fill(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        self.mark(Mark::Box { x, y, w, h, color });
    }

    /// Lines under each other, broken at `wide`. Gives where they end.
    fn block(&mut self, x: f32, y: f32, wide: f32, of: &[Styled], size: f32) -> f32 {
        let mut y = y;
        for t in of {
            for line in wrap(self.fonts, &t.text, size, t.bold, wide) {
                self.text(x, y, &line, size, t.bold, t.color);
                y += lead(size);
            }
        }
        y
    }

    fn block_right(&mut self, y: f32, wide: f32, text: &str, size: f32, bold: bool, color: Color) -> f32 {
        let mut y = y;
        for line in wrap(self.fonts, text, size, bold, wide) {
            self.text_right(self.right(), y, &line, size, bold, color);
            y += lead(size);
        }
        y
    }
}

fn plain(text: impl Into<String>) -> Styled {
    Styled { text: text.into(), bold: false, color: INK }
}

fn quiet(text: impl Into<String>) -> Styled {
    Styled { color: QUIET, ..plain(text) }
}

fn strong(text: impl Into<String>) -> Styled {
    Styled { bold: true, ..plain(text) }
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn color_of(text: &str) -> Option<Color> {
    let hex = text.strip_prefix('#').filter(|h| h.len() == 6 && h.is_ascii())?;
    let part = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).ok();
    Some((part(0)?, part(2)?, part(4)?))
}

/// Black or white, whichever is easier to read on `ground`.
fn ink_on(ground: Color) -> Color {
    let light = |c: Color| {
        let one = |v: u8| { let v = f32::from(v) / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
        0.2126 * one(c.0) + 0.7152 * one(c.1) + 0.0722 * one(c.2)
    };
    let contrast = |a: f32, b: f32| (a.max(b) + 0.05) / (a.min(b) + 0.05);
    let ground = light(ground);
    if contrast(ground, light(INK)) >= contrast(ground, 1.0) { INK } else { WHITE }
}

fn paper_size(size: &Value, lying: bool) -> (f32, f32) {
    let (w, h) = if size == "letter" { (612.0, 792.0) } else { (595.28, 841.89) };
    if lying { (h, w) } else { (w, h) }
}

/// How wide each column would like to be, with its padding.
fn wishes(fonts: &Fonts, p: &Value, size: f32) -> Vec<f32> {
    list(&p["columns"]).iter().map(|c| {
        let key = s(c, "key");
        let head = fonts.width(&s(c, "label"), size, true);
        let name = key == "item";
        let detail = |r: &Value| if name { r["detail"].as_str().unwrap_or_default().lines().map(|l| fonts.width(l, size, false)).fold(0.0, f32::max) } else { 0.0 };
        let cells = list(&p["rows"]).iter().filter(|r| r["part"] != true).map(|r| fonts.width(&s(&r["cells"], &key), size, name).max(detail(r)));
        cells.chain([head, fonts.width(&s(&p["foot"], &key), size, true)]).fold(0.0, f32::max) + 2.0 * IN_X + 0.5
    }).collect()
}

/// The columns side by side in `inside`. What is too much goes from the texts first, then from all.
fn columns(fonts: &Fonts, p: &Value, inside: f32, size: f32) -> Vec<Column> {
    let given = list(&p["columns"]);
    let mut wide = wishes(fonts, p, size);
    let num: Vec<bool> = given.iter().map(|c| c["num"] == true).collect();
    let main = given.iter().position(|c| c["key"] == "item").or_else(|| (0..given.len()).filter(|i| !num[*i]).max_by(|a, b| wide[*a].total_cmp(&wide[*b]))).unwrap_or(0);
    let sum: f32 = wide.iter().sum();
    if sum <= inside {
        if let Some(w) = wide.get_mut(main) {
            *w += inside - sum;
        }
    } else {
        for num_too in [false, true] {
            let least = if num_too { 34.0 } else { 78.0 };
            let over = wide.iter().sum::<f32>() - inside;
            let can: f32 = wide.iter().zip(&num).filter(|(_, n)| num_too || !**n).map(|(w, _)| (w - least).max(0.0)).sum();
            if over <= 0.0 || can <= 0.0 {
                continue;
            }
            let by = (over / can).min(1.0);
            for (w, n) in wide.iter_mut().zip(&num) {
                if num_too || !*n {
                    *w -= (*w - least).max(0.0) * by;
                }
            }
        }
        let still = inside / wide.iter().sum::<f32>();
        if still < 1.0 {
            wide.iter_mut().for_each(|w| *w *= still);
        }
    }
    let mut x = SIDE;
    given.iter().zip(wide).map(|(c, wide)| {
        let column = Column { key: s(c, "key"), label: s(c, "label"), num: c["num"] == true, x, wide };
        x += wide;
        column
    }).collect()
}

/// One row of the table: the lines of each cell.
struct Row {
    cells: Vec<Vec<Styled>>,
    part: bool,
    count: usize,
}

struct Table {
    columns: Vec<Column>,
    size: f32,
    ground: Color,
    ink: Color,
}

impl Table {
    fn row(&self, l: &Layout, cells: &Value, detail: &str, bold: bool, part: bool) -> Row {
        let broken = |text: &str, bold: bool, color: Color, wide: f32| wrap(l.fonts, text, self.size, bold, wide - 2.0 * IN_X).into_iter().map(move |text| Styled { text, bold, color });
        let cells: Vec<Vec<Styled>> = if part {
            let mut lines: Vec<Styled> = broken(&s(cells, "item"), true, INK, l.inside()).collect();
            if !detail.is_empty() {
                lines.extend(broken(detail, false, QUIET, l.inside()));
            }
            vec![lines]
        } else {
            self.columns.iter().map(|c| {
                let mut lines: Vec<Styled> = broken(&s(cells, &c.key), bold || c.key == "item", INK, c.wide).collect();
                if c.key == "item" && !detail.is_empty() {
                    lines.extend(broken(detail, false, QUIET, c.wide));
                }
                lines
            }).collect()
        };
        let count = cells.iter().map(Vec::len).max().unwrap_or(1);
        Row { cells, part, count }
    }

    fn high(&self, lines: usize) -> f32 {
        lines as f32 * lead(self.size) + 2.0 * IN_Y
    }

    fn head(&self, l: &mut Layout) {
        let labels: Vec<Vec<String>> = self.columns.iter().map(|c| wrap(l.fonts, &c.label, self.size, true, c.wide - 2.0 * IN_X)).collect();
        let h = self.high(labels.iter().map(Vec::len).max().unwrap_or(1));
        let (x, y, w) = (SIDE, l.y, l.inside());
        l.fill(x, y, w, h, self.ground);
        for (c, lines) in self.columns.iter().zip(labels) {
            for (n, line) in lines.iter().enumerate() {
                self.put(l, c, n, line, true, self.ink);
            }
        }
        l.y += h;
    }

    fn put(&self, l: &mut Layout, c: &Column, n: usize, text: &str, bold: bool, color: Color) {
        let y = l.y + IN_Y + n as f32 * lead(self.size);
        if c.num { l.text_right(c.x + c.wide - IN_X, y, text, self.size, bold, color) } else { l.text(c.x + IN_X, y, text, self.size, bold, color) }
    }

    fn next_page(&self, l: &mut Layout) {
        l.page();
        self.head(l);
    }

    /// Draws a row, `with` the lines that have to stand under it on the same page. A row longer than a page goes on over the next.
    fn draw(&self, l: &mut Layout, row: &Row, with: usize) {
        let whole = self.high(row.count) + if with > 0 { self.high(with) } else { 0.0 };
        let page = l.end() - TOP - 2.0 * self.high(1);
        if l.y + whole > l.end() && (whole <= page || l.y + self.high(3) > l.end()) {
            self.next_page(l);
        }
        let mut from = 0;
        while from < row.count {
            let fit = (((l.end() - l.y - 2.0 * IN_Y) / lead(self.size)).floor() as usize).max(1);
            let to = row.count.min(from + fit);
            let h = self.high(to - from);
            if row.part {
                let (y, w) = (l.y, l.inside());
                l.fill(SIDE, y, w, h, PART);
            }
            for (at, lines) in row.cells.iter().enumerate() {
                for (n, line) in lines.iter().enumerate().take(to).skip(from) {
                    if row.part { l.text(SIDE + IN_X, l.y + IN_Y + (n - from) as f32 * lead(self.size), &line.text, self.size, line.bold, line.color) } else { self.put(l, &self.columns[at], n - from, &line.text, line.bold, line.color) }
                }
            }
            l.y += h;
            let (y, w) = (l.y, l.inside());
            l.fill(SIDE, y - 0.6, w, 0.6, LINE);
            from = to;
            if from < row.count {
                self.next_page(l);
            }
        }
    }
}

fn top(l: &mut Layout, p: &Value, pictures: &Pictures) {
    let company = &p["company"];
    let (left, right) = (l.inside() * 0.54, l.inside() * 0.42);
    let mut y = l.y;
    if let Some(logo) = pictures.logo.as_ref().filter(|_| p["logo"] == true) {
        let (w, h) = within(logo, 126.0, 44.0);
        l.mark(Mark::Picture { which: "logo", x: SIDE, y, w, h });
        y += h + 7.0;
    }
    y = l.block(SIDE, y, left, &[strong(s(company, "name"))], LARGE);
    let about: Vec<Styled> = list(&company["lines"]).iter().map(|t| quiet(t.as_str().unwrap_or_default())).collect();
    y = l.block(SIDE, y + 1.0, left, &about, BODY);
    let mut r = l.y;
    r = l.block_right(r, right, &s(p, "title"), TITLE, true, INK);
    r = l.block_right(r, right, &s(p, "number"), BODY, false, QUIET);
    if p["big"].is_object() {
        r = l.block_right(r + 6.0, right, &s(&p["big"], "label"), BODY, false, QUIET);
        r = l.block_right(r, right, &s(&p["big"], "value"), LARGE, true, INK);
    }
    l.y = y.max(r) + 18.0;
}

fn who(l: &mut Layout, p: &Value) {
    let facts = list(&p["facts"]);
    let label_wide = facts.iter().map(|f| l.fonts.width(&s(f, "label"), BODY, false)).fold(0.0, f32::max).min(l.inside() * 0.2);
    let value_wide = facts.iter().map(|f| l.fonts.width(&s(f, "value"), BODY, false)).fold(0.0, f32::max).min(l.inside() * 0.22) + 0.5;
    let facts_wide = if facts.is_empty() { 0.0 } else { label_wide + 12.0 + value_wide };
    let left = l.inside() - facts_wide - 16.0;
    let texts = |v: &Value| list(&v["lines"]).iter().map(|t| plain(t.as_str().unwrap_or_default())).collect::<Vec<_>>();
    let filled = |t: &Styled| !t.text.is_empty();
    let to: Vec<Styled> = [quiet(s(&p["to"], "label")), strong(s(&p["to"], "name"))].into_iter().chain(texts(&p["to"])).filter(filled).collect();
    let both = p["ship"].is_object();
    let half = if both { left / 2.0 - 8.0 } else { left };
    let from = l.y;
    let named = to.len() > usize::from(!s(&p["to"], "label").is_empty());
    let mut y = if named { l.block(SIDE, from, half, &to, BODY) } else { from };
    if both {
        let ship: Vec<Styled> = std::iter::once(quiet(s(&p["ship"], "label"))).chain(texts(&p["ship"])).collect();
        y = y.max(l.block(SIDE + left / 2.0 + 4.0, from, half, &ship, BODY));
    }
    let mut fy = from;
    for f in facts {
        let after = l.block(l.right() - facts_wide, fy, label_wide + 0.5, &[quiet(s(f, "label"))], BODY);
        fy = after.max(l.block_right(fy, value_wide, &s(f, "value"), BODY, false, INK));
    }
    l.y = y.max(fy) + 14.0;
}

fn table(l: &mut Layout, p: &Value, size: f32) {
    if list(&p["columns"]).is_empty() {
        return;
    }
    let ground = p["color"].as_str().and_then(color_of);
    let t = Table { columns: columns(l.fonts, p, l.inside(), size), size, ground: ground.unwrap_or(HEAD), ink: ground.map_or(INK, ink_on) };
    let rows: Vec<Row> = list(&p["rows"]).iter().map(|r| t.row(l, &r["cells"], &s(r, "detail"), false, r["part"] == true)).collect();
    l.room(t.high(1) * 2.0);
    t.head(l);
    for (n, row) in rows.iter().enumerate() {
        let under = if row.part { rows.get(n + 1).map_or(0, |r| r.count.min(4)) } else { 0 };
        t.draw(l, row, under);
    }
    if p["foot"].is_object() {
        let foot = t.row(l, &p["foot"], "", true, false);
        t.draw(l, &foot, 0);
    }
}

fn sums(l: &mut Layout, p: &Value) {
    let sums = list(&p["sums"]);
    if sums.is_empty() {
        return;
    }
    let size = |r: &Value| if r["strong"] == true { LARGE } else { BODY };
    let value_wide = sums.iter().map(|r| l.fonts.width(&s(r, "value"), size(r), r["strong"] == true)).fold(0.0, f32::max);
    let label_wide = sums.iter().map(|r| l.fonts.width(&s(r, "label"), size(r), r["strong"] == true)).fold(0.0, f32::max).min((l.inside() - value_wide - 40.0).min(l.inside() * 0.5)).max(40.0) + 0.5;
    let right = l.right() - IN_X;
    let x = right - value_wide - 24.0 - label_wide;
    let high = |r: &Value, l: &Layout| wrap(l.fonts, &s(r, "label"), size(r), r["strong"] == true, label_wide).len() as f32 * lead(size(r)) + if r["strong"] == true { 9.0 } else { 4.0 };
    let whole: f32 = sums.iter().map(|r| high(r, l)).sum();
    l.y += 9.0;
    l.room(whole);
    for r in sums {
        let (bold, h) = (r["strong"] == true, high(r, l));
        if bold {
            let y = l.y + 1.0;
            l.fill(x, y, right - x, 0.6, LINE);
            l.y += 5.0;
        }
        let y = l.y;
        l.text_right(right, y, &s(r, "value"), size(r), bold, INK);
        l.block(x, y, label_wide, &[Styled { text: s(r, "label"), bold, color: INK }], size(r));
        l.y += h - if bold { 5.0 } else { 0.0 };
    }
}

/// Paragraphs may go on over pages. A label never stands alone at the end of one.
fn notes(l: &mut Layout, p: &Value) {
    let closing = Some(s(p, "closing")).filter(|t| !t.is_empty()).map(|t| (String::new(), t));
    let given = list(&p["notes"]).iter().map(|n| (s(n, "label"), s(n, "text"))).chain(closing);
    for (n, (label, text)) in given.collect::<Vec<_>>().into_iter().enumerate() {
        l.y += if n == 0 { 18.0 } else { 10.0 };
        let lines = wrap(l.fonts, &text, BODY, false, l.inside());
        l.room(lead(BODY) * (1 + lines.len().min(2)) as f32);
        if !label.is_empty() {
            l.y = l.block(SIDE, l.y, l.inside(), &[quiet(label)], BODY);
        }
        for line in lines {
            l.room(lead(BODY));
            let y = l.y;
            l.text(SIDE, y, &line, BODY, false, INK);
            l.y += lead(BODY);
        }
    }
}

fn sign(l: &mut Layout, p: &Value, pictures: &Pictures) {
    let picture = pictures.sign.as_ref().filter(|_| p["sign"] == true);
    let label = s(p, "sign_label");
    if picture.is_none() && label.is_empty() {
        return;
    }
    l.y += 20.0;
    l.room(56.0);
    let y = l.y;
    if !label.is_empty() {
        let wide = l.fonts.width(&label, BODY, false).min(l.inside() * 0.25) + 0.5;
        l.block(SIDE, y + 28.0, wide, &[quiet(label)], BODY);
        l.fill(SIDE + wide + 10.0, y + 42.0, 130.0, 0.8, QUIET);
    }
    if let Some(picture) = picture {
        let (w, h) = within(picture, 94.0, 50.0);
        let x = l.right() - w;
        l.mark(Mark::Picture { which: "sign", x, y: y + (50.0 - h) / 2.0, w, h });
        let name = s(&p["company"], "name");
        let lines = wrap(l.fonts, &name, BODY, true, l.inside() * 0.3);
        let from = y + 25.0 - lines.len() as f32 * lead(BODY) / 2.0;
        for (n, line) in lines.iter().enumerate() {
            l.text_right(x - 10.0, from + n as f32 * lead(BODY), line, BODY, true, INK);
        }
    }
    l.y += 54.0;
}

struct Printed {
    width: f32,
    height: f32,
    pages: Vec<Vec<Mark>>,
}

fn lay_out(fonts: &Fonts, p: &Value, pictures: &Pictures) -> Printed {
    let small = if p["wide"] == true { 8.0 } else { BODY };
    let lying = p["wide"] == true && wishes(fonts, p, small).iter().sum::<f32>() > paper_size(&p["size"], false).0 - 2.0 * SIDE;
    let (width, height) = paper_size(&p["size"], lying);
    let mut l = Layout { fonts, pages: vec![], width, height, y: 0.0 };
    l.page();
    top(&mut l, p, pictures);
    who(&mut l, p);
    table(&mut l, p, small);
    sums(&mut l, p);
    notes(&mut l, p);
    sign(&mut l, p, pictures);
    let many = l.pages.len();
    if many > 1 {
        let (middle, y) = (width / 2.0, height - BOTTOM + 14.0);
        let number = s(p, "number");
        for (n, page) in l.pages.iter_mut().enumerate() {
            let text = if number.is_empty() { format!("{} / {many}", n + 1) } else { format!("{number} · {} / {many}", n + 1) };
            let x = middle - fonts.width(&text, 8.0, false) / 2.0;
            page.push(Mark::Text { x, y: y + 8.0, size: 8.0, bold: false, color: QUIET, text });
        }
    }
    Printed { width, height, pages: l.pages }
}

fn paint(surface: &mut Surface, color: Color) {
    surface.set_fill(Some(Fill { paint: rgb::Color::new(color.0, color.1, color.2).into(), ..Fill::default() }));
}

/// Neighbours of the same font go together, so that the text can be found and copied.
fn write(surface: &mut Surface, fonts: &Fonts, x: f32, y: f32, size: f32, bold: bool, text: &str) {
    let mut x = x;
    let mut run: (String, Vec<KrillaGlyph>, Option<Drawn>) = (String::new(), vec![], None);
    let mut flush = |run: &mut (String, Vec<KrillaGlyph>, Option<Drawn>)| {
        let (text, glyphs, of) = std::mem::take(run);
        if let Some(d) = of {
            surface.draw_glyphs(Point::from_xy(x, y), &glyphs, d.face.font.clone(), &text, size, false);
            x += glyphs.iter().map(|g| g.x_advance).sum::<f32>() * size;
        }
    };
    for c in text.chars() {
        let d = fonts.find(c, bold);
        if run.2.is_some_and(|of| !std::ptr::eq(of.face, d.face)) {
            flush(&mut run);
        }
        let from = run.0.len();
        run.0.push(c);
        run.1.push(KrillaGlyph::new(GlyphId::new(d.glyph), d.wide, 0.0, 0.0, 0.0, from..run.0.len(), None));
        run.2 = Some(d);
    }
    flush(&mut run);
}

fn draw(surface: &mut Surface, fonts: &Fonts, pictures: &Pictures, mark: &Mark) {
    match mark {
        Mark::Text { x, y, size, bold, color, text } => {
            paint(surface, *color);
            write(surface, fonts, *x, *y, *size, *bold, text);
        }
        Mark::Box { x, y, w, h, color } => {
            paint(surface, *color);
            let mut path = PathBuilder::new();
            if let Some(rect) = Rect::from_xywh(*x, *y, *w, *h) {
                path.push_rect(rect);
            }
            if let Some(path) = path.finish() {
                surface.draw_path(&path);
            }
        }
        Mark::Picture { which, x, y, w, h } => {
            if let (Some(image), Some(size)) = (pictures.of(which), Size::from_wh(*w, *h)) {
                surface.push_transform(&Transform::from_translate(*x, *y));
                surface.draw_image(image.clone(), size);
                surface.pop();
            }
        }
    }
}

pub fn print(app: &App, papers: &[Value]) -> Out<Vec<u8>> {
    let mut document = krilla::Document::new();
    let pictures = if papers.iter().any(|p| p["logo"] == true || p["sign"] == true) { Pictures::read(app)? } else { Pictures::default() };
    let failed = |e: String| {
        eprintln!("pdf: {e}");
        user("error.pdf")
    };
    if let Some(first) = papers.first() {
        let title = [s(first, "title"), s(first, "number")].join(" ").trim().to_string();
        document.set_metadata(Metadata::new().title(title).language(s(first, "lang")).authors(vec![s(&first["company"], "name")]));
    }
    for p in papers {
        let fonts = Fonts::new(&s(p, "lang")).ok_or_else(|| user("error.no_fonts"))?;
        let printed = lay_out(&fonts, p, &pictures);
        for marks in &printed.pages {
            let settings = PageSettings::from_wh(printed.width, printed.height).ok_or_else(|| failed("size of the page".into()))?;
            let mut page = document.start_page_with(settings);
            let mut surface = page.surface();
            for mark in marks {
                draw(&mut surface, &fonts, &pictures, mark);
            }
            surface.finish();
            page.finish();
        }
    }
    document.finish().map_err(|e| failed(format!("{e:?}")))
}

/// Whether the pixels of a picture can be read. They are only when it is drawn.
pub fn can_draw(picture: &Image) -> bool {
    let mut document = krilla::Document::new();
    let mut page = document.start_page();
    let mut surface = page.surface();
    if let Some(size) = Size::from_wh(10.0, 10.0) {
        surface.draw_image(picture.clone(), size);
    }
    surface.finish();
    page.finish();
    document.finish().is_ok()
}

/// Prints the papers into one file. Gives its path under the data folder.
pub fn save(app: &App, name: &str, papers: &[Value]) -> Out<String> {
    files::hand_out(app, name, "pdf", &print(app, papers)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use plugin_kit::serde_json::json;

    fn paper(rows: Vec<Value>) -> Value {
        json!({ "title": "청구서", "lang": "ko", "number": "INV-1", "color": "#1d5a8a", "logo": false, "sign": false, "size": "A4", "company": { "name": "한들", "lines": ["주소"] }, "big": null, "to": { "label": "청구처", "name": "모아", "lines": [] }, "ship": null, "facts": [],
            "columns": [{ "key": "n", "label": "#", "num": false }, { "key": "item", "label": "품목", "num": false }, { "key": "amount", "label": "금액", "num": true }], "rows": rows, "sums": [{ "label": "합계", "value": "1", "strong": true }], "notes": [], "sign_label": null, "closing": "" })
    }

    fn row(n: usize, detail: &str) -> Value {
        json!({ "part": false, "detail": detail, "cells": { "n": n.to_string(), "item": format!("품목{n}"), "amount": "1,000" } })
    }

    fn texts(page: &[Mark]) -> Vec<(String, f32, f32)> {
        page.iter().filter_map(|m| if let Mark::Text { text, x, y, .. } = m { Some((text.clone(), *x, *y)) } else { None }).collect()
    }

    fn pages(p: &Value) -> Vec<Vec<(String, f32, f32)>> {
        let fonts = Fonts::new("ko").unwrap();
        let printed = lay_out(&fonts, p, &Pictures::default());
        for (text, x, y) in printed.pages.iter().flat_map(|p| texts(p)) {
            assert!(x >= SIDE - 0.1 && y < printed.height - 20.0, "{text} is outside");
        }
        printed.pages.iter().map(|p| texts(p)).collect()
    }

    fn has(page: &[(String, f32, f32)], text: &str) -> bool {
        page.iter().any(|(t, ..)| t == text)
    }

    #[test]
    fn long_tables_repeat_their_head_and_number_the_pages() {
        let pages = pages(&paper((1..=90).map(|n| row(n, "")).collect()));
        assert!(pages.len() > 2);
        for (n, page) in pages.iter().enumerate() {
            assert!(has(page, "품목") && has(page, &format!("INV-1 · {} / {}", n + 1, pages.len())));
        }
        let rows: usize = pages.iter().flatten().filter(|(t, ..)| t.starts_with("품목") && t != "품목").count();
        assert_eq!(rows, 90);
        assert!(!pages_have_number(&paper(vec![row(1, "")])));
    }

    fn pages_have_number(p: &Value) -> bool {
        pages(p).iter().flatten().any(|(t, ..)| t.contains(" / "))
    }

    #[test]
    fn a_heading_stands_with_what_is_under_it() {
        for before in 10..40 {
            let mut rows: Vec<Value> = (1..=before).map(|n| row(n, "")).collect();
            rows.push(json!({ "part": true, "detail": "", "cells": { "item": "소제목" } }));
            rows.extend((90..95).map(|n| row(n, "두 줄째")));
            let pages = pages(&paper(rows));
            assert!(pages.iter().any(|p| has(p, "소제목") && has(p, "품목90")), "after {before} rows");
        }
    }

    #[test]
    fn a_row_longer_than_a_page_goes_on() {
        let long = (0..200).map(|n| format!("줄{n}")).collect::<Vec<_>>().join("\n");
        let pages = pages(&paper(vec![row(1, "짧은 것"), row(2, &long), row(3, "")]));
        let all: Vec<&String> = pages.iter().flatten().map(|(t, ..)| t).filter(|t| t.starts_with('줄')).collect();
        assert_eq!((all.len(), all[199].as_str()), (200, "줄199"));
    }

    #[test]
    fn lines_break_where_a_reader_expects_it() {
        let fonts = Fonts::new("ko").unwrap();
        let wide = |t: &str| fonts.width(t, 10.0, false) + 0.5;
        assert_eq!(wrap(&fonts, "사무용 의자 여덟 개", 10.0, false, wide("사무용 의자 여")), ["사무용 의자", "여덟 개"]);
        assert_eq!(wrap(&fonts, "納品後七日以内。", 10.0, false, wide("納品後七日以内")), ["納品後七日以", "内。"]);
        assert_eq!(wrap(&fonts, "ABCDEFGH", 10.0, false, wide("ABCD")).concat(), "ABCDEFGH");
        assert_eq!(wrap(&fonts, "가\n\n나\n", 10.0, false, 100.0), ["가", "", "나"]);
    }

    #[test]
    fn text_on_the_accent_colour_can_be_read() {
        assert_eq!([ink_on((255, 213, 74)), ink_on((29, 90, 138)), ink_on((255, 255, 255)), ink_on((0, 0, 0))], [INK, WHITE, INK, WHITE]);
        assert_eq!((color_of("#1d5a8a"), color_of("red"), color_of("#가나")), (Some((29, 90, 138)), None, None));
    }

    #[test]
    fn a_wide_report_lies_down() {
        let fonts = Fonts::new("ko").unwrap();
        let mut p = paper(vec![]);
        p["wide"] = json!(true);
        assert!(lay_out(&fonts, &p, &Pictures::default()).width < 600.0);
        p["columns"] = (0..12).map(|n| json!({ "key": format!("k{n}"), "label": "세금 포함 금액", "num": true })).collect();
        assert!(lay_out(&fonts, &p, &Pictures::default()).width > 800.0);
    }
}
