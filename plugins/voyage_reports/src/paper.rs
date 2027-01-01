//! The abstract of a voyage and a report as pages of A4, laid down once for the screen, HTML, PDF, pictures, text and spreadsheets.
use crate::calc;
use crate::data::{self, Leg, LegFuel, Report, Ship, Used, Voyage};
use crate::fonts;
use crate::mail;
use crate::model::{self, Kind, Type};
use crate::say::{self, Say};
use crate::sheet::{self, Rows};
use crate::value::{self, DAY};
use crate::view;
use plugin_kit::rpc::{Out, Rpc};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, db};
use std::fmt::Write;

/// Dots of a page, its margins, and what is left for the text.
pub const PAGE: (f32, f32) = (1123.0, 794.0);
pub const MARGIN: (f32, f32) = (38.0, 34.0);
pub const WIDE: f32 = PAGE.0 - 2.0 * MARGIN.0;
/// The number of the page stands below this.
const TALL: f32 = PAGE.1 - 2.0 * MARGIN.1 - 18.0;

pub const LINE: f32 = 14.0;
pub const ROW: f32 = 24.0;
pub const SMALL: f32 = 11.0;
pub const NOTE: f32 = 12.0;
/// Between a border and the letters.
pub const PAD: f32 = 4.0;

/// Next to `ui/paper.css` in a file, where no other style of the plugin is.
const ALONE: &str = "body{margin:0;background:#e9e7e3;font-family:system-ui,sans-serif}.paper,.paper *{box-sizing:border-box}.paper{box-shadow:none;margin:16px auto}.paper table{font-size:11px}\
.paper h2{font-size:13px;margin:12px 0 6px}.paper td.t{padding:3px 2px;white-space:nowrap}.paper .note{font-size:12px;margin:10px 0 0;white-space:pre-wrap;overflow-wrap:anywhere}\
.paper .no{font-size:10px;text-align:right;margin:8px 0 0;color:#5b5855}.paper .box{height:44px}\
@page{size:A4 landscape;margin:0}@media print{body{background:#fff}.paper{margin:0;break-after:page;min-height:0;height:794px}}";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Look {
    /// Written by a person: to the right.
    Plain,
    /// Words: to the left.
    Left,
    /// Worked out.
    Count,
    Head,
}

#[derive(Debug, Clone)]
pub struct Cell {
    pub text: String,
    pub look: Look,
    pub wide: usize,
    pub tall: usize,
    /// The report to open to fill in what is missing.
    pub report: Option<i64>,
    pub num: Option<(i64, u32)>,
}

impl Cell {
    fn new(text: impl Into<String>, look: Look) -> Cell {
        Cell {
            text: text.into(),
            look,
            wide: 1,
            tall: 1,
            report: None,
            num: None,
        }
    }

    fn head(text: impl Into<String>, wide: usize, tall: usize) -> Cell {
        Cell {
            wide,
            tall,
            ..Cell::new(text, Look::Head)
        }
    }

    fn left(text: impl Into<String>) -> Cell {
        Cell::new(text, Look::Left)
    }

    fn blank() -> Cell {
        Cell::new("", Look::Plain)
    }

    fn or(mut self, report: Option<i64>) -> Cell {
        self.report = report.filter(|_| self.text.is_empty());
        self
    }
}

#[derive(Debug, Clone, Default)]
pub struct Row {
    pub cells: Vec<Cell>,
    pub total: bool,
    /// Stays on the page of the row before.
    pub joined: bool,
    pub height: f32,
}

#[derive(Debug, Clone)]
pub struct Table {
    pub name: String,
    pub cols: Vec<f32>,
    pub head: Vec<Row>,
    pub rows: Vec<Row>,
}

#[derive(Debug, Clone)]
pub enum Block {
    Title(String),
    /// Names on the left, the voyage in the middle, boxes to sign in on the right.
    Top {
        left: Vec<(String, String)>,
        mid: Vec<(String, String)>,
        boxes: Vec<String>,
    },
    Caption(String),
    Table(Table),
    /// Lines that already fit the page.
    Note(Vec<String>),
    Break,
}

pub struct Paper {
    pub title: String,
    pub blocks: Vec<Block>,
    /// `{n} / {all}`
    number: String,
}

pub const TITLE: f32 = 42.0;
pub const CAPTION: f32 = 32.0;
pub const TOP_ROW: f32 = 19.0;
pub const GAP: f32 = 14.0;

// ---------- lines and pages ----------

/// Breaks a text where it gets too wide: at spaces, and inside of words that are longer than a line. `whole`: words of
/// letters stay whole, as in the head of a table, where they are drawn smaller instead.
pub fn wrap(lang: &str, weight: u16, size: f32, text: &str, wide: f32, whole: bool) -> Vec<String> {
    let width = |t: &str| fonts::width(lang, weight, size, t);
    let mut out = vec![];
    for para in text.lines() {
        let mut line = String::new();
        for word in para.split_inclusive(|c: char| c.is_whitespace()) {
            if width(line.as_str()) + width(word.trim_end()) <= wide {
                line.push_str(word);
                continue;
            }
            if !line.trim().is_empty() {
                out.push(std::mem::take(&mut line).trim_end().to_string());
            }
            line.clear();
            for c in word.chars() {
                let may = !whole || c >= '\u{1100}' || line.ends_with(|c| c >= '\u{1100}');
                if may
                    && !line.is_empty()
                    && width(&line) + width(c.encode_utf8(&mut [0; 4])) > wide
                {
                    out.push(std::mem::take(&mut line));
                }
                line.push(c);
            }
        }
        out.push(line.trim_end().to_string());
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

pub fn weight(look: Look, total: bool) -> u16 {
    match (look, total) {
        (_, true) => 700,
        (Look::Head, _) => 600,
        _ => 400,
    }
}

/// Where each cell of these rows begins: a tall cell above moves the ones below it.
pub fn places(rows: &[Row], cols: usize) -> Vec<Vec<usize>> {
    let mut taken = vec![0_usize; cols];
    rows.iter()
        .map(|r| {
            let mut x = 0;
            let mut out = vec![];
            for c in &r.cells {
                while x < cols && taken[x] > 0 {
                    x += 1;
                }
                out.push(x);
                for t in taken.iter_mut().skip(x).take(c.wide) {
                    *t = c.tall;
                }
                x += c.wide;
            }
            for t in &mut taken {
                *t = t.saturating_sub(1);
            }
            out
        })
        .collect()
}

impl Table {
    fn new(name: String, cols: Vec<f32>, head: Vec<Row>) -> Table {
        // Whole tables are as wide as the page.
        let all: f32 = cols.iter().sum();
        Table {
            name,
            cols: cols.iter().map(|c| c * WIDE / all).collect(),
            head,
            rows: vec![],
        }
    }

    /// Rows get as tall as their words need.
    fn measured(mut self, lang: &str) -> Table {
        let cols = self.cols.clone();
        for rows in [&mut self.head, &mut self.rows] {
            let at = places(rows, cols.len());
            for (r, at) in rows.iter_mut().zip(at) {
                let lines = |(c, x): (&Cell, &usize)| {
                    let wide: f32 = cols.iter().skip(*x).take(c.wide).sum();
                    let n = if c.look == Look::Plain || c.look == Look::Count {
                        1
                    } else {
                        wrap(
                            lang,
                            weight(c.look, r.total),
                            SMALL,
                            &c.text,
                            wide - 2.0 * PAD,
                            c.look == Look::Head,
                        )
                        .len()
                    };
                    n.div_ceil(c.tall)
                };
                let most = r.cells.iter().zip(&at).map(lines).max().unwrap_or(1);
                r.height = r.height.max((most as f32 * LINE + 8.0).max(ROW));
            }
        }
        self
    }

    fn part(&self, rows: &[Row]) -> Table {
        Table {
            name: self.name.clone(),
            cols: self.cols.clone(),
            head: self.head.clone(),
            rows: rows.to_vec(),
        }
    }
}

fn tall(rows: &[Row]) -> f32 {
    rows.iter().map(|r| r.height).sum()
}

impl Block {
    pub fn height(&self) -> f32 {
        match self {
            Block::Title(_) => TITLE,
            Block::Top { left, mid, boxes } => {
                let boxes = if boxes.is_empty() { 0.0 } else { ROW + 44.0 };
                (left.len().max(mid.len()) as f32 * TOP_ROW).max(boxes) + GAP
            }
            Block::Caption(_) => CAPTION,
            Block::Table(t) => tall(&t.head) + tall(&t.rows),
            Block::Note(lines) => lines.len() as f32 * (LINE + 3.0) + 18.0,
            Block::Break => 0.0,
        }
    }
}

impl Paper {
    /// The blocks page by page. A table goes on with its head on the next one.
    pub fn pages(&self) -> Vec<Vec<Block>> {
        let mut out: Vec<Vec<Block>> = vec![vec![]];
        let mut used = 0.0;
        let turn = |out: &mut Vec<Vec<Block>>, used: &mut f32| {
            if !out.last().is_some_and(Vec::is_empty) {
                out.push(vec![]);
            }
            *used = 0.0;
        };
        for (i, b) in self.blocks.iter().enumerate() {
            match b {
                Block::Break => turn(&mut out, &mut used),
                Block::Table(t) => {
                    let mut from = 0;
                    while from < t.rows.len() || from == 0 {
                        let room = TALL - used - tall(&t.head);
                        let mut fits = from;
                        let mut end = from;
                        let mut height = 0.0;
                        while end < t.rows.len() {
                            height += t.rows[end].height;
                            if height > room {
                                break;
                            }
                            end += 1;
                            if t.rows.get(end).is_none_or(|r| !r.joined) {
                                fits = end;
                            }
                        }
                        if fits == from && used > 0.0 && !t.rows.is_empty() {
                            turn(&mut out, &mut used);
                            continue;
                        }
                        // A group longer than a page is cut where the page ends.
                        let stop = if fits > from {
                            fits
                        } else {
                            end.max(from + 1).min(t.rows.len())
                        };
                        let part = Block::Table(t.part(&t.rows[from..stop]));
                        used += part.height();
                        out.last_mut().expect("never empty").push(part);
                        from = stop;
                        if from >= t.rows.len() {
                            break;
                        }
                        turn(&mut out, &mut used);
                    }
                }
                Block::Note(lines) => {
                    let mut rest = &lines[..];
                    while !rest.is_empty() {
                        let n = ((TALL - used - 18.0) / (LINE + 3.0)).floor().max(0.0) as usize;
                        if n == 0 {
                            turn(&mut out, &mut used);
                            continue;
                        }
                        let part = Block::Note(rest[..n.min(rest.len())].to_vec());
                        used += part.height();
                        out.last_mut().expect("never empty").push(part);
                        rest = &rest[n.min(rest.len())..];
                    }
                }
                b => {
                    // A caption does not stay behind alone.
                    let next = if matches!(b, Block::Caption(_)) {
                        self.blocks
                            .get(i + 1)
                            .map_or(0.0, |n| n.height().min(4.0 * ROW))
                    } else {
                        0.0
                    };
                    if used + b.height() + next > TALL {
                        turn(&mut out, &mut used);
                    }
                    used += b.height();
                    out.last_mut().expect("never empty").push(b.clone());
                }
            }
        }
        out.retain(|p| !p.is_empty());
        out
    }

    pub fn number(&self, n: usize, all: usize) -> String {
        self.number
            .replace("{n}", &n.to_string())
            .replace("{all}", &all.to_string())
    }
}

// ---------- HTML ----------

pub fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn html_rows(out: &mut String, rows: &[Row], buttons: bool) {
    for r in rows {
        let _ = write!(
            out,
            "<tr{} style=\"height:{:.0}px\">",
            if r.total { " class=\"ttl\"" } else { "" },
            r.height
        );
        for c in &r.cells {
            let tag = if c.look == Look::Head { "th" } else { "td" };
            let class = match c.look {
                Look::Head => "",
                Look::Plain => " class=\"t\"",
                Look::Left => " class=\"l\"",
                Look::Count => " class=\"t c\"",
            };
            let _ = write!(out, "<{tag}{class}");
            if c.wide > 1 {
                let _ = write!(out, " colspan=\"{}\"", c.wide);
            }
            if c.tall > 1 {
                let _ = write!(out, " rowspan=\"{}\"", c.tall);
            }
            out.push('>');
            match c.report.filter(|_| buttons) {
                Some(id) => {
                    let _ = write!(
                        out,
                        "<button type=\"button\" data-report=\"{id}\">—</button>"
                    );
                }
                None => out.push_str(&escaped(&c.text).replace('\n', "<br>")),
            }
            let _ = write!(out, "</{tag}>");
        }
        out.push_str("</tr>");
    }
}

fn html_block(out: &mut String, b: &Block, buttons: bool) {
    let list = |out: &mut String, rows: &[(String, String)]| {
        out.push_str("<dl>");
        for (k, v) in rows {
            let _ = write!(out, "<dt>{}</dt><dd>{}</dd>", escaped(k), escaped(v));
        }
        out.push_str("</dl>");
    };
    match b {
        Block::Title(t) => {
            let _ = write!(out, "<h1>{}</h1>", escaped(t));
        }
        Block::Top { left, mid, boxes } => {
            out.push_str("<div class=\"phead\">");
            list(out, left);
            list(out, mid);
            if !boxes.is_empty() {
                out.push_str("<table><tr>");
                for b in boxes {
                    let _ = write!(out, "<th>{}</th>", escaped(b));
                }
                out.push_str("</tr><tr class=\"box\">");
                out.push_str(&"<td></td>".repeat(boxes.len()));
                out.push_str("</tr></table>");
            }
            out.push_str("</div>");
        }
        Block::Caption(t) => {
            let _ = write!(out, "<h2>{}</h2>", escaped(t));
        }
        Block::Table(t) => {
            out.push_str("<table><colgroup>");
            for w in &t.cols {
                let _ = write!(out, "<col width=\"{w:.0}\">");
            }
            out.push_str("</colgroup>");
            html_rows(out, &t.head, false);
            html_rows(out, &t.rows, buttons);
            out.push_str("</table>");
        }
        Block::Note(lines) => {
            let _ = write!(out, "<p class=\"note\">{}</p>", escaped(&lines.join("\n")));
        }
        Block::Break => {}
    }
}

pub fn html(paper: &Paper, buttons: bool) -> String {
    let pages = paper.pages();
    let mut out = String::new();
    for (i, p) in pages.iter().enumerate() {
        out.push_str("<div class=\"paper\">");
        for b in p {
            html_block(&mut out, b, buttons);
        }
        let _ = write!(
            out,
            "<p class=\"no\">{}</p></div>",
            escaped(&paper.number(i + 1, pages.len()))
        );
    }
    out
}

/// A page of its own, for a file.
pub fn page(lang: &str, paper: &Paper) -> String {
    format!(
        "<!doctype html><html lang=\"{lang}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>{}</title><style>{}{ALONE}</style></head><body>{}</body></html>",
        escaped(&paper.title),
        include_str!("../ui/paper.css"),
        html(paper, false)
    )
}

// ---------- text and spreadsheets ----------

/// One name for each column: that of the group, then its own.
fn heads(t: &Table) -> Vec<String> {
    let mut out = vec![String::new(); t.cols.len()];
    for (r, at) in t.head.iter().zip(places(&t.head, t.cols.len())) {
        for (c, x) in r.cells.iter().zip(at) {
            for o in out.iter_mut().skip(x).take(c.wide) {
                if !o.is_empty() && !c.text.is_empty() {
                    o.push(' ');
                }
                o.push_str(&c.text);
            }
        }
    }
    out
}

fn grid<T: Clone>(t: &Table, none: T, of: impl Fn(&Cell) -> T) -> Vec<Vec<T>> {
    let at = places(&t.rows, t.cols.len());
    t.rows
        .iter()
        .zip(at)
        .map(|(r, at)| {
            let mut row = vec![none.clone(); t.cols.len()];
            for (c, x) in r.cells.iter().zip(at) {
                row[x] = of(c);
            }
            row
        })
        .collect()
}

pub fn sheets(paper: &Paper) -> Vec<(String, Rows)> {
    let tables = paper.blocks.iter().filter_map(|b| {
        if let Block::Table(t) = b {
            Some(t)
        } else {
            None
        }
    });
    tables
        .map(|t| {
            let mut rows: Rows = vec![heads(t).into_iter().map(sheet::Cell::Text).collect()];
            rows.extend(grid(t, sheet::Cell::Empty, |c| {
                c.num.map_or_else(
                    || sheet::Cell::text(c.text.clone()),
                    |(v, dec)| sheet::Cell::Num(v, dec),
                )
            }));
            (t.name.clone(), rows)
        })
        .collect()
}

pub fn text(paper: &Paper) -> String {
    // Letters of East Asia are two columns wide where every letter has the same width.
    let size = |t: &str| {
        t.chars()
            .map(|c| if (c as u32) < 0x1100 { 1 } else { 2 })
            .sum::<usize>()
    };
    let mut out = String::new();
    for b in &paper.blocks {
        match b {
            Block::Title(t) => out.push_str(&format!("{t}\n\n")),
            Block::Top { left, mid, .. } => {
                for (k, v) in mid.iter().chain(left).filter(|(_, v)| !v.is_empty()) {
                    out.push_str(&format!("{k}: {v}\n"));
                }
                out.push('\n');
            }
            Block::Caption(t) => out.push_str(&format!("[{t}]\n")),
            Block::Table(t) => {
                let mut rows = vec![heads(t)];
                rows.extend(grid(t, String::new(), |c| c.text.replace('\n', " ")));
                let wide: Vec<usize> = (0..t.cols.len())
                    .map(|x| rows.iter().map(|r| size(&r[x])).max().unwrap_or(0))
                    .collect();
                for r in rows {
                    let line: Vec<String> = r
                        .iter()
                        .zip(&wide)
                        .map(|(c, w)| format!("{c}{}", " ".repeat(w - size(c))))
                        .collect();
                    out.push_str(line.join(" | ").trim_end());
                    out.push('\n');
                }
                out.push('\n');
            }
            Block::Note(lines) => out.push_str(&format!("{}\n\n", lines.join("\n"))),
            Block::Break => {}
        }
    }
    out.trim_end().to_string() + "\n"
}

// ---------- the abstract ----------

struct Draw<'a> {
    say: &'a Say<'a>,
}

impl Draw<'_> {
    fn t(&self, key: &str) -> String {
        self.say.t(key)
    }

    fn head(&self, key: &str, wide: usize, tall: usize) -> Cell {
        Cell::head(self.t(key), wide, tall)
    }

    fn num(&self, v: Option<i64>, dec: u32, keep: u32, look: Look) -> Cell {
        let mut c = Cell::new(
            v.map(|v| self.say.grouped(v, dec, keep))
                .unwrap_or_default(),
            look,
        );
        c.num = v.map(|v| (v, dec));
        c
    }

    /// Days, hours and minutes.
    fn span(&self, min: Option<i64>, report: Option<i64>) -> Vec<Cell> {
        let part = |f: fn(i64) -> i64| self.num(min.map(f), 0, 0, Look::Count);
        let mut out = vec![part(|m| m / DAY), part(|m| m % DAY / 60), part(|m| m % 60)];
        out[0] = out[0].clone().or(report);
        out
    }

    /// `12-20 16:00`
    fn when(&self, t: Option<i64>, offset: i64) -> Cell {
        let text = t.map(|t| {
            let whole = self.say.time(t, offset);
            let (day, clock) = whole.split_once(' ').unwrap_or((&whole, ""));
            let day = if day.contains('/') {
                &day[..5]
            } else {
                &day[5..]
            };
            format!("{day} {clock}")
        });
        Cell::new(text.unwrap_or_default(), Look::Plain)
    }

    fn port(&self, r: &Report) -> String {
        r.port("port")
            .map(|(code, name)| crate::ports::label(code, name, self.say.lang))
            .unwrap_or_default()
    }

    fn long_span(&self, min: i64) -> String {
        self.say.tv(
            "log.span",
            &[
                ("d", (min / DAY).to_string()),
                ("h", (min % DAY / 60).to_string()),
                ("m", (min % 60).to_string()),
            ],
        )
    }
}

fn nav_table(d: &Draw) -> Table {
    let mut top = vec![d.head("log.port", 2, 2), d.head("log.when", 1, 2)];
    top.extend(
        [
            ("log.in_port", 3),
            ("log.sailing", 5),
            ("log.run", 5),
            ("log.standby", 4),
            ("log.draft", 2),
        ]
        .map(|(k, n)| d.head(k, n, 1)),
    );
    top.push(d.head("log.cargo", 1, 2));
    top.push(d.head("log.anchor", 4, 1));
    top.extend(["log.engine_speed", "log.rpm", "log.slip"].map(|k| d.head(k, 1, 2)));
    let time = ["log.d", "log.h", "log.m"];
    let mut low: Vec<&str> = time.into();
    low.extend(time.iter().chain(&["log.miles", "log.knots"]));
    low.extend(time.iter().chain(&["log.miles", "log.knots"]));
    low.extend(time.iter().chain(&["log.miles"]));
    low.extend(["log.fore", "log.aft", "log.place"].iter().chain(&time));
    let head = vec![
        Row {
            cells: top,
            ..Row::default()
        },
        Row {
            cells: low.into_iter().map(|k| d.head(k, 1, 1)).collect(),
            ..Row::default()
        },
    ];
    let t = 23.0;
    let cols = vec![
        90.0, 20.0, 74.0, t, t, t, t, t, t, 44.0, 40.0, t, t, t, 44.0, 40.0, t, t, t, 38.0, 37.0,
        37.0, 54.0, 56.0, t, t, t, 47.0, 42.0, 40.0,
    ];
    Table::new(d.t("log.nav"), cols, head)
}

/// Of a voyage or a leg: what the columns from sailing to standby hold.
struct Way {
    sail: Option<i64>,
    run: Option<i64>,
    sb: Option<i64>,
    run_dist: Option<i64>,
    sb_dist: Option<i64>,
    avg: Option<i64>,
    speed: Option<i64>,
}

impl Draw<'_> {
    fn way(&self, w: &Way, fill: Option<i64>, dist: Option<i64>) -> Vec<Cell> {
        let both = w.run_dist.zip(w.sb_dist).map(|(a, b)| a + b);
        let mut out = self.span(w.sail, fill);
        out.extend([
            self.num(both, 1, 0, Look::Count).or(dist),
            self.num(w.avg, 2, 2, Look::Count),
        ]);
        out.extend(self.span(w.run, fill));
        out.extend([
            self.num(w.run_dist, 1, 0, Look::Count).or(dist),
            self.num(w.speed, 2, 2, Look::Count),
        ]);
        out.extend(self.span(w.sb, fill));
        out.push(self.num(w.sb_dist, 1, 0, Look::Count).or(fill));
        out
    }

    fn drafts(&self, r: &Report, fill: Option<i64>) -> [Cell; 2] {
        ["draft_f", "draft_a"].map(|k| self.num(r.num(k), 2, 2, Look::Plain).or(fill))
    }

    fn cargo(&self, r: &Report) -> Cell {
        let mut c = self.num(r.num("cargo"), 3, 0, Look::Plain);
        let unit = r.text("cargo_unit");
        if !c.text.is_empty() && !unit.is_empty() && unit != "MT" {
            c.text = format!("{} {}", c.text, self.say.unit(unit));
        }
        c
    }
}

fn navigation(d: &Draw, v: &Voyage) -> Table {
    let mut t = nav_table(d);
    let blanks = |n: usize| vec![Cell::blank(); n];
    let mark = |s: &str| Cell::new(s, Look::Head);
    if let Some(b) = &v.before {
        let mut cells = vec![
            Cell::left(d.port(b)),
            mark("S"),
            d.when(b.num("first_line").or(b.base_at), b.offset()),
        ];
        cells.extend(blanks(17));
        cells.extend(d.drafts(b, None));
        cells.extend(blanks(8));
        t.rows.push(Row {
            cells,
            ..Row::default()
        });
    }
    for l in &v.legs {
        let (dep, arr) = (l.dep.map(|i| &v.reports[i]), l.arr.map(|i| &v.reports[i]));
        if let Some(r) = dep {
            let mut cells = vec![
                Cell::left(d.port(r)).or(Some(r.id)),
                mark("D"),
                d.when(r.num("last_line"), r.offset()).or(Some(r.id)),
            ];
            cells.extend(d.span(l.port_min, None));
            cells.extend(blanks(14));
            cells.extend(d.drafts(r, Some(r.id)));
            cells.push(d.cargo(r).or(Some(r.id)));
            cells.extend(blanks(7));
            t.rows.push(Row {
                cells,
                ..Row::default()
            });
        }
        if arr.is_none() && l.noons.is_empty() {
            continue;
        }
        let last = arr.or_else(|| l.noons.last().map(|i| &v.reports[*i]));
        // Without its departure a leg has no time at all; there is no report to open for that.
        let fill = arr.map(|a| a.id);
        let gap = l.gap.map(|i| v.reports[i].id).or(fill);
        let mut cells = match arr {
            Some(a) => vec![
                Cell::left(d.port(a)).or(Some(a.id)),
                mark("A"),
                d.when(a.num("first_line"), a.offset()).or(Some(a.id)),
            ],
            None => vec![
                Cell::left(d.t("log.running")),
                mark(""),
                d.when(last.and_then(|r| r.base_at), last.map_or(0, Report::offset)),
            ],
        };
        cells.extend(blanks(3));
        // Under way the standby at the end is still to come.
        let way = Way {
            sail: l.sail_min,
            run: l.run_min,
            sb: l.sb_min,
            run_dist: l.run_dist,
            sb_dist: l.sb_dist,
            avg: l.avg_speed,
            speed: l.run_speed,
        };
        cells.extend(d.way(&way, None, gap));
        match arr {
            Some(a) => cells.extend(d.drafts(a, fill)),
            None => cells.extend(blanks(2)),
        }
        cells.push(Cell::blank());
        let places: Vec<&str> = arr
            .and_then(|a| a.fields.get("anchorages"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|p| p["place"].as_str())
            .filter(|p| !p.is_empty())
            .collect();
        cells.push(Cell::left(places.join(", ")));
        cells.extend(d.span(Some(l.anchor_min).filter(|m| *m > 0), None));
        let look = if l.by_hand { Look::Plain } else { Look::Count };
        cells.extend([l.engine_speed, l.rpm, l.slip].map(|n| d.num(n, 2, 2, look)));
        t.rows.push(Row {
            cells,
            joined: dep.is_some(),
            ..Row::default()
        });
    }
    let s = &v.total;
    let mut cells = vec![
        Cell {
            wide: 2,
            ..Cell::left(d.t("log.total"))
        },
        Cell::blank(),
    ];
    cells.extend(d.span(s.port_min, None));
    cells.extend(d.way(
        &Way {
            sail: s.sail_min,
            run: s.run_min,
            sb: s.sb_min,
            run_dist: s.run_dist,
            sb_dist: s.sb_dist,
            avg: s.avg_speed,
            speed: s.run_speed,
        },
        None,
        None,
    ));
    cells.extend(blanks(4));
    cells.extend(d.span(Some(s.anchor_min).filter(|m| *m > 0), None));
    cells.extend([s.engine_speed, s.rpm, s.slip].map(|n| d.num(n, 2, 2, Look::Count)));
    t.rows.push(Row {
        cells,
        total: true,
        joined: true,
        ..Row::default()
    });
    t.measured(d.say.lang)
}

/// `Busan - Singapore`
fn leg_name(d: &Draw, v: &Voyage, l: &Leg) -> String {
    let from = l
        .dep
        .map(|i| d.port(&v.reports[i]))
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| "?".into());
    let to = l
        .arr
        .map(|i| d.port(&v.reports[i]))
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| d.t("log.running"));
    format!("{from} - {to}")
}

/// The reports of each leg, as [`calc::assemble`] adds them up: from behind one arrival to the next, those that wait in port among them.
fn in_legs(v: &Voyage) -> Vec<Vec<&Report>> {
    let mut from = 0;
    v.legs
        .iter()
        .enumerate()
        .map(|(n, l)| {
            let next = v.legs.get(n + 1).and_then(|l| l.dep);
            let to = l.arr.map(|i| i + 1).or(next).unwrap_or(v.reports.len()).max(from);
            let waited = v.waited.iter().filter(|_| n == 0);
            let part = waited.chain(&v.reports[from..to]).collect();
            from = to;
            part
        })
        .collect()
}

/// Whether one report holds just this number and no other adds to it.
fn written(reports: &[&Report], key: &str, v: Option<i64>) -> bool {
    let all: Vec<i64> = reports.iter().filter_map(|r| r.num(key)).collect();
    all.len() == 1 && all.first().copied() == v
}

fn fuel_tables(d: &Draw, v: &Voyage) -> Vec<Table> {
    let names: Vec<String> = v
        .legs
        .iter()
        .flat_map(|l| &l.fuels)
        .fold(vec![], |mut all, f| {
            if !all.contains(&f.name) {
                all.push(f.name.clone());
            }
            all
        });
    let parts = in_legs(v);
    let tons = |v: Option<i64>, look| d.num(v, 3, 1, look);
    names
        .chunks(3)
        .map(|names| {
            let mut top = vec![d.head("log.part", 2, 2)];
            top.extend(
                names
                    .iter()
                    .map(|n| Cell::head(format!("{n} ({})", d.say.unit("t")), 6, 1)),
            );
            let low = names
                .iter()
                .flat_map(|_| {
                    [
                        "fuel.me", "fuel.ge", "fuel.bl", "fuel.sum", "log.in", "log.rob",
                    ]
                    .map(|k| d.head(k, 1, 1))
                })
                .collect();
            let mut cols = vec![150.0, 64.0];
            cols.extend(vec![
                (WIDE - 214.0) / (6 * names.len()) as f32;
                6 * names.len()
            ]);
            let mut t = Table::new(
                d.t("log.fuel"),
                cols,
                vec![
                    Row {
                        cells: top,
                        ..Row::default()
                    },
                    Row {
                        cells: low,
                        ..Row::default()
                    },
                ],
            );
            for (l, reports) in v.legs.iter().zip(&parts) {
                let find = |n: &String| l.fuels.iter().find(|f| f.name == *n);
                for (i, phase) in ["port", "sb", "sea"].into_iter().enumerate() {
                    let of = |f: &LegFuel| match phase {
                        "port" => f.port,
                        "sb" => f.sb,
                        _ => f.sea,
                    };
                    let mut cells = if i == 0 {
                        vec![Cell {
                            tall: 3,
                            ..Cell::left(leg_name(d, v, l))
                        }]
                    } else {
                        vec![]
                    };
                    cells.push(Cell::left(d.t(&format!("fuel.{phase}"))));
                    for n in names {
                        let used = find(n).map(of).unwrap_or_default();
                        for (by, x) in [("me", used.me), ("ge", used.ge), ("bl", used.bl)] {
                            let own =
                                written(reports, &model::fuel_key(n, &format!("{phase}_{by}")), x);
                            cells.push(tons(x, if own { Look::Plain } else { Look::Count }));
                        }
                        cells.push(tons(used.all(), Look::Count));
                        if i == 0 {
                            let received = find(n).and_then(|f| f.received);
                            let look = if written(reports, &model::fuel_key(n, "in"), received) {
                                Look::Plain
                            } else {
                                Look::Count
                            };
                            cells.push(Cell {
                                tall: 3,
                                ..tons(received, look)
                            });
                            let last = reports.last().map(|r| r.id);
                            cells.push(Cell {
                                tall: 3,
                                ..tons(find(n).and_then(|f| f.rob), Look::Plain).or(last)
                            });
                        }
                    }
                    t.rows.push(Row {
                        cells,
                        joined: i > 0,
                        ..Row::default()
                    });
                }
            }
            let mut cells = vec![Cell {
                wide: 2,
                ..Cell::left(d.t("log.total"))
            }];
            for n in names {
                let all: Vec<&LegFuel> = v
                    .legs
                    .iter()
                    .flat_map(|l| &l.fuels)
                    .filter(|f| f.name == *n)
                    .collect();
                let gap = all.iter().any(|f| f.gap);
                let sum = |of: fn(&Used) -> Option<i64>| {
                    all.iter()
                        .filter(|_| !gap)
                        .flat_map(|f| [&f.port, &f.sb, &f.sea])
                        .filter_map(of)
                        .reduce(|a, b| a + b)
                };
                cells.extend(
                    [sum(|u| u.me), sum(|u| u.ge), sum(|u| u.bl), sum(Used::all)]
                        .map(|x| tons(x, Look::Count)),
                );
                cells.push(tons(
                    all.iter().filter_map(|f| f.received).reduce(|a, b| a + b),
                    Look::Count,
                ));
                cells.push(tons(all.last().and_then(|f| f.rob), Look::Plain));
            }
            t.rows.push(Row {
                cells,
                total: true,
                joined: true,
                ..Row::default()
            });
            t.measured(d.say.lang)
        })
        .collect()
}

fn lube_table(d: &Draw, v: &Voyage) -> Table {
    let oils = ["cyl", "mesys", "gesys"];
    let mut top = vec![d.head("log.part", 1, 2)];
    top.extend(oils.map(|o| {
        Cell::head(
            format!(
                "{} ({})",
                d.say.label(Kind::Noon, &format!("{o}_rob")),
                d.say.unit("L")
            ),
            3,
            1,
        )
    }));
    let low = oils
        .iter()
        .flat_map(|_| ["log.used", "log.in", "log.rob"].map(|k| d.head(k, 1, 1)))
        .collect();
    let mut cols = vec![254.0];
    cols.extend([88.0; 9]);
    let mut t = Table::new(
        d.t("log.lube"),
        cols,
        vec![
            Row {
                cells: top,
                ..Row::default()
            },
            Row {
                cells: low,
                ..Row::default()
            },
        ],
    );
    let parts = in_legs(v);
    let sum = |reports: &[&Report], keys: &[String]| {
        reports
            .iter()
            .flat_map(|r| keys.iter().filter_map(|k| r.num(k)))
            .reduce(|a, b| a + b)
    };
    let row = |name: Cell, reports: &[&Report], total: bool| {
        let mut cells = vec![name];
        for o in oils {
            let used = ["port", "sea", "sb"].map(|p| format!("{p}_{o}"));
            let all = sum(reports, &used);
            let own = !total
                && used.iter().any(|k| written(reports, k, all))
                && used
                    .iter()
                    .filter(|k| reports.iter().any(|r| r.num(k).is_some()))
                    .count()
                    == 1;
            cells.push(d.num(all, 1, 0, if own { Look::Plain } else { Look::Count }));
            let key = format!("{o}_in");
            let received = sum(reports, std::slice::from_ref(&key));
            cells.push(d.num(
                received,
                1,
                0,
                if written(reports, &key, received) && !total {
                    Look::Plain
                } else {
                    Look::Count
                },
            ));
            cells.push(
                d.num(
                    reports
                        .iter()
                        .rev()
                        .find_map(|r| r.num(&format!("{o}_rob"))),
                    1,
                    0,
                    Look::Plain,
                ),
            );
        }
        Row {
            cells,
            total,
            ..Row::default()
        }
    };
    for (l, reports) in v.legs.iter().zip(&parts) {
        t.rows
            .push(row(Cell::left(leg_name(d, v, l)), reports, false));
    }
    t.rows.push(Row {
        joined: true,
        ..row(Cell::left(d.t("log.total")), &parts.concat(), true)
    });
    t.measured(d.say.lang)
}

/// Hours the generators ran, as the reports say, in tenths. By leg and generator, only those that anybody wrote of.
pub struct Generators {
    pub keys: Vec<&'static str>,
    pub legs: Vec<Vec<Option<i64>>>,
    pub total: Vec<Option<i64>>,
    /// Reports without any hours.
    pub silent: usize,
}

pub fn generators(v: &Voyage) -> Option<Generators> {
    let parts = in_legs(v);
    let all = parts.concat();
    let keys: Vec<&str> = ["ge1", "ge2", "ge3", "ge4"].into_iter().filter(|k| all.iter().any(|r| r.num(k).is_some())).collect();
    if keys.is_empty() {
        return None;
    }
    let sums = |reports: &[&Report]| -> Vec<Option<i64>> { keys.iter().map(|k| reports.iter().filter_map(|r| r.num(k)).reduce(|a, b| a + b)).collect() };
    Some(Generators {
        legs: parts.iter().map(|part| sums(part)).collect(),
        total: sums(&all),
        silent: all.iter().filter(|r| keys.iter().all(|k| r.num(k).is_none())).count(),
        keys,
    })
}

fn generator_table(d: &Draw, v: &Voyage, g: &Generators) -> Table {
    let mut head = vec![d.head("log.part", 1, 1)];
    head.extend(g.keys.iter().map(|k| Cell::head(format!("{} ({})", d.say.label(Kind::Noon, k), d.say.unit("h")), 1, 1)));
    let mut cols = vec![254.0];
    cols.extend(g.keys.iter().map(|_| (WIDE - 254.0) / g.keys.len() as f32));
    let mut t = Table::new(d.t("log.generators"), cols, vec![Row { cells: head, ..Row::default() }]);
    let row = |name: String, hours: &[Option<i64>], total: bool| {
        let mut cells = vec![Cell::left(name)];
        cells.extend(hours.iter().map(|h| d.num(*h, 1, 1, Look::Count)));
        Row { cells, total, joined: total, ..Row::default() }
    };
    t.rows = v.legs.iter().zip(&g.legs).map(|(l, hours)| row(leg_name(d, v, l), hours, false)).collect();
    t.rows.push(row(d.t("log.total"), &g.total, true));
    t.measured(d.say.lang)
}

fn ship_line(ship: &Ship) -> String {
    if ship.short.is_empty() {
        ship.name.clone()
    } else {
        format!("{} ({})", ship.name, ship.short)
    }
}

fn note(d: &Draw, text: &str) -> Block {
    Block::Note(wrap(d.say.lang, 400, NOTE, text, WIDE, false))
}

/// One line of the head of a paper, as wide as its place.
fn short(d: &Draw, text: String, wide: f32) -> String {
    let mut lines = wrap(d.say.lang, 600, NOTE, &text, wide, false);
    if lines.len() > 1 {
        format!("{}…", lines.remove(0))
    } else {
        text
    }
}

pub fn abstract_of(say: &Say, v: &Voyage) -> Paper {
    let d = &Draw { say };
    let named = |k: &str, own: &str| {
        v.reports
            .iter()
            .rev()
            .map(|r| r.text(k))
            .find(|t| !t.is_empty())
            .unwrap_or(own)
            .to_string()
    };
    let line = "_".repeat(16);
    let left = vec![
        (
            d.t("log.chief"),
            short(d, named("chief", &v.ship.chief), 150.0),
        ),
        (d.t("log.sign"), line.clone()),
        (
            d.t("log.master"),
            short(d, named("master", &v.ship.master), 150.0),
        ),
        (d.t("log.sign"), line),
    ];
    let last = v.reports.last();
    let arrived = v.reports.iter().rfind(|r| r.kind == Kind::Arr);
    let at = |t: Option<i64>, r: Option<&Report>| {
        t.map(|t| say.when(t, r.map_or(0, Report::offset)))
            .unwrap_or_default()
    };
    let reported = last.map(|r| {
        let port = if r.port("port").is_some() {
            d.port(r)
        } else {
            String::new()
        };
        let day = r
            .base_at
            .map(|b| say.day((b + r.offset()).div_euclid(DAY)))
            .unwrap_or_default();
        format!("{day} {port}").trim().to_string()
    });
    let mid = vec![
        (d.t("log.ship"), short(d, ship_line(&v.ship), 330.0)),
        (d.t("log.voyage"), v.no.clone()),
        (
            d.t("log.reported"),
            short(d, reported.unwrap_or_default(), 330.0),
        ),
        (
            d.t("log.begins"),
            at(v.begins, v.before.as_ref().or(v.reports.first())),
        ),
        (
            d.t("log.ends"),
            if v.running {
                d.t("log.running")
            } else {
                at(v.ends, arrived)
            },
        ),
        (
            d.t("log.total_time"),
            v.begins
                .zip(v.ends)
                .filter(|(a, b)| b >= a)
                .map(|(a, b)| d.long_span(b - a))
                .unwrap_or_default(),
        ),
    ];
    let boxes = ["received", "incharge", "review", "confirm", "approve"]
        .map(|k| d.t(&format!("log.{k}")))
        .into();
    let mut blocks = vec![
        Block::Title(d.t("log.title")),
        Block::Top { left, mid, boxes },
        Block::Table(navigation(d, v)),
    ];
    if !v.total.left_out.is_empty() {
        let legs: Vec<String> = v
            .total
            .left_out
            .iter()
            .filter_map(|i| v.legs.get(*i))
            .map(|l| leg_name(d, v, l))
            .collect();
        blocks.push(note(
            d,
            &say.tv("log.left_out", &[("legs", legs.join(", "))]),
        ));
    }
    blocks.push(Block::Break);
    for t in fuel_tables(d, v) {
        blocks.push(Block::Caption(d.t("group.fuel")));
        blocks.push(Block::Table(t));
    }
    blocks.push(Block::Caption(d.t("log.lube")));
    blocks.push(Block::Table(lube_table(d, v)));
    if let Some(g) = generators(v) {
        blocks.push(Block::Caption(d.t("log.generators")));
        blocks.push(Block::Table(generator_table(d, v, &g)));
        if g.silent > 0 {
            blocks.push(note(d, &say.tv("log.no_hours", &[("n", g.silent.to_string())])));
        }
    }
    let said: Vec<&str> = v
        .reports
        .iter()
        .filter(|r| r.kind == Kind::Arr)
        .map(|r| r.text("log_remarks"))
        .filter(|t| !t.trim().is_empty())
        .collect();
    if !said.is_empty() {
        blocks.push(Block::Caption(d.t("log.remarks")));
        blocks.push(note(d, &said.join("\n")));
    }
    Paper {
        title: format!("{} - {} - {}", d.t("log.title"), ship_line(&v.ship), v.no),
        blocks,
        number: d.t("log.page"),
    }
}

// ---------- reports ----------

/// Names and values side by side, three pairs a row, under the name of their group.
fn values(d: &Draw, r: &Report, run: &calc::Run) -> Table {
    let mut t = Table::new(
        d.t(&format!("mail.{}", r.kind.key())),
        [150.0, 199.0].repeat(3),
        vec![],
    );
    for group in model::GROUPS {
        let mut pairs: Vec<(String, Cell)> = vec![];
        for f in say::shown(r).filter(|f| f.group == group) {
            // The head of the page has the first four.
            let skip = matches!(f.kind, Type::Anchorages | Type::Long(_))
                || [
                    "voyage_no",
                    "offset",
                    "master",
                    "chief",
                    "cargo_unit",
                    "manual",
                    "own_speed",
                    "own_rpm",
                    "own_slip",
                    "eta_offset",
                ]
                .contains(&f.key);
            if let Some(v) = r.fields.get(f.key).filter(|_| !skip) {
                pairs.push((
                    d.say.label(r.kind, f.key),
                    Cell::left(d.say.with_unit(r, f.key, v)),
                ));
            }
        }
        if group == "run" {
            let by_hand = |k: &str| {
                if r.yes("manual") && r.fields.contains_key(k) {
                    Look::Left
                } else {
                    Look::Count
                }
            };
            for (key, own, v, unit) in [
                ("calc.speed", "own_speed", run.speed, "kn"),
                ("calc.rpm", "own_rpm", run.rpm, ""),
                ("calc.slip", "own_slip", run.slip, "%"),
            ] {
                if let Some(v) = v {
                    pairs.push((
                        d.t(key),
                        Cell::new(
                            format!("{} {}", d.say.grouped(v, 2, 2), d.say.unit(unit)).trim(),
                            by_hand(own),
                        ),
                    ));
                }
            }
        }
        if pairs.is_empty() {
            continue;
        }
        t.rows.push(Row {
            cells: vec![Cell::head(d.t(&format!("group.{group}")), 6, 1)],
            ..Row::default()
        });
        for three in pairs.chunks(3) {
            let mut cells: Vec<Cell> = three
                .iter()
                .flat_map(|(k, v)| [Cell::left(k.clone()), v.clone()])
                .collect();
            if cells.len() < 6 {
                cells.push(Cell {
                    wide: 6 - cells.len(),
                    ..Cell::blank()
                });
            }
            t.rows.push(Row {
                cells,
                joined: true,
                ..Row::default()
            });
        }
    }
    t.measured(d.say.lang)
}

fn report_fuels(d: &Draw, ship: &Ship, r: &Report) -> Option<Table> {
    let parts = say::parts(r);
    let fuels: Vec<String> = say::fuels(ship, r)
        .into_iter()
        .filter(|f| parts.iter().any(|p| r.fuel(f, p).is_some()))
        .collect();
    if fuels.is_empty() {
        return None;
    }
    let phases: Vec<&str> = ["port", "sb", "sea"]
        .into_iter()
        .filter(|p| parts.iter().any(|x| x.starts_with(&format!("{p}_"))))
        .collect();
    let of = |phase: &str| -> Vec<&str> {
        parts
            .iter()
            .copied()
            .filter(|p| p.starts_with(&format!("{phase}_")))
            .collect()
    };
    let mut top = vec![d.head("group.fuel", 1, 2), d.head("log.in", 1, 2)];
    top.extend(
        phases
            .iter()
            .map(|p| d.head(&format!("fuel.{p}"), of(p).len() + 1, 1)),
    );
    top.push(d.head("log.rob", 1, 2));
    let mut low = vec![];
    let mut cols = vec![120.0, 90.0];
    for p in &phases {
        low.extend(of(p).iter().map(|x| {
            d.head(
                &format!("fuel.{}", x.split('_').nth(1).unwrap_or_default()),
                1,
                1,
            )
        }));
        low.push(d.head("fuel.sum", 1, 1));
        cols.extend(vec![80.0; of(p).len() + 1]);
    }
    cols.push(90.0);
    let name = format!("{} ({})", d.t("group.fuel"), d.say.unit("t"));
    let mut t = Table::new(
        name,
        cols,
        vec![
            Row {
                cells: top,
                ..Row::default()
            },
            Row {
                cells: low,
                ..Row::default()
            },
        ],
    );
    for f in fuels {
        let tons = |v: Option<i64>, look| d.num(v, 3, 1, look);
        let mut cells = vec![Cell::left(f.clone()), tons(r.fuel(&f, "in"), Look::Plain)];
        for p in &phases {
            cells.extend(of(p).iter().map(|x| tons(r.fuel(&f, x), Look::Plain)));
            cells.push(tons(
                of(p)
                    .iter()
                    .filter_map(|x| r.fuel(&f, x))
                    .reduce(|a, b| a + b),
                Look::Count,
            ));
        }
        cells.push(tons(r.fuel(&f, "rob"), Look::Plain));
        t.rows.push(Row {
            cells,
            ..Row::default()
        });
    }
    Some(t.measured(d.say.lang))
}

fn anchorages(d: &Draw, r: &Report) -> Option<Table> {
    let rows = r
        .fields
        .get("anchorages")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty() && say::shown(r).any(|f| f.key == "anchorages"))?;
    let head = vec![Row {
        cells: vec![
            d.head("log.place", 1, 1),
            d.head("f.anchor_down", 1, 1),
            d.head("f.anchor_up", 1, 1),
        ],
        ..Row::default()
    }];
    let mut t = Table::new(d.t("log.anchor"), vec![447.0, 300.0, 300.0], head);
    let at = |v: &Value| {
        Cell::left(
            v.as_i64()
                .map(|t| d.say.time(t, r.offset()))
                .unwrap_or_default(),
        )
    };
    t.rows = rows
        .iter()
        .map(|a| Row {
            cells: vec![
                Cell::left(a["place"].as_str().unwrap_or_default()),
                at(&a["down"]),
                at(&a["up"]),
            ],
            ..Row::default()
        })
        .collect();
    Some(t.measured(d.say.lang))
}

/// What was picked: `Solbit · 2026-12-24 ~ 2026-12-31 · Departure, Noon · 8 reports`
pub fn scope(say: &Say, c: &Connection, all: &[Report]) -> Out<String> {
    let mut ships: Vec<String> = vec![];
    for r in all {
        let name = data::ship(c, r.ship_id)?.name;
        if !ships.contains(&name) {
            ships.push(name);
        }
    }
    let mut days: Vec<i64> = all.iter().filter_map(|r| Some((r.base_at? + r.offset()).div_euclid(DAY))).collect();
    days.sort_unstable();
    days.dedup();
    let days = match days.as_slice() {
        [] => String::new(),
        [one] => say.day(*one),
        [first, .., last] => format!("{} ~ {}", say.day(*first), say.day(*last)),
    };
    let kinds: Vec<String> = model::KINDS.iter().filter(|k| all.iter().any(|r| r.kind == **k)).map(|k| say.t(&format!("kind.{}", k.key()))).collect();
    let parts = [ships.join(", "), days, kinds.join(", "), say.tv("log.count", &[("n", all.len().to_string())])];
    Ok(parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · "))
}

/// Each report on its own page. `scope` stands under the first title.
pub fn reports(say: &Say, c: &Connection, all: &[Report], scope: Option<&str>) -> Out<Paper> {
    let d = &Draw { say };
    let mut blocks = vec![];
    let mut title = String::new();
    for r in all {
        let ship = data::ship(c, r.ship_id)?;
        let name = d.t(&format!("mail.{}", r.kind.key()));
        if title.is_empty() {
            title = format!("{name} - {} {}", ship_line(&ship), r.number);
        }
        blocks.extend((!blocks.is_empty()).then_some(Block::Break));
        let first = blocks.is_empty();
        blocks.push(Block::Title(name));
        if let Some(scope) = scope.filter(|_| first) {
            blocks.push(note(d, scope));
        }
        let when = r.base_at.map_or_else(
            || value::offset_text(r.offset()),
            |b| say.when(b, r.offset()),
        );
        let left = [
            ("log.voyage", "voyage_no"),
            ("log.master", "master"),
            ("log.chief", "chief"),
        ]
        .map(|(k, f)| (d.t(k), short(d, r.text(f).to_string(), 150.0)))
        .into();
        let mid = vec![
            (d.t("log.ship"), short(d, ship_line(&ship), 330.0)),
            (d.t("mail.number"), r.number.clone()),
            (d.t("group.times"), when),
        ];
        blocks.push(Block::Top {
            left,
            mid,
            boxes: vec![],
        });
        blocks.push(Block::Table(values(d, r, &mail::run(c, &ship, r)?)));
        for t in [report_fuels(d, &ship, r), anchorages(d, r)]
            .into_iter()
            .flatten()
        {
            blocks.push(Block::Caption(t.name.clone()));
            blocks.push(Block::Table(t));
        }
        for key in ["remarks", "log_remarks"] {
            if !r.text(key).trim().is_empty()
                && say::shown(r).any(|f| f.key == key)
                && (key == "remarks" || r.yes("last_port"))
            {
                blocks.push(Block::Caption(say.label(r.kind, key)));
                blocks.push(note(d, r.text(key)));
            }
        }
        let files: Vec<String> = db::all(
            c,
            "SELECT name FROM files WHERE report_id = ?1 ORDER BY id",
            [r.id],
            |x| x.get(0),
        )?;
        if !files.is_empty() {
            blocks.push(note(
                d,
                &format!("{}: {}", d.t("mail.files"), files.join(", ")),
            ));
        }
    }
    Ok(Paper {
        title,
        blocks,
        number: d.t("log.page"),
    })
}

pub fn voyage(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let v = calc::voyage(&c, args["first"].as_i64().unwrap_or_default())?;
    let env = app.env();
    let paper = abstract_of(&Say::paper(&env, &env.lang), &v);
    // Only ships that write here have reports to send.
    let unsent = v
        .reports
        .iter()
        .filter(|r| v.ship.own && ["draft", "changed"].contains(&r.status.as_str()))
        .count();
    Ok(
        json!({ "voyage": view::voyage(&env, &v), "html": html(&paper, true), "unsent": unsent, "running": v.running }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf;
    use crate::say::tests::made;

    #[test]
    fn the_abstract_has_its_rows_and_every_word_is_escaped() {
        let m = made("ko");
        let v = voyage(&m.app, &json!({ "ship": m.ship, "first": m.ids[0] })).unwrap();
        let html = v["html"].as_str().unwrap();
        assert!(html.contains("&lt;b&gt;이상 없이&lt;/b&gt;") && !html.contains("<b>"));
        for part in [
            "class=\"ttl\"",
            ">D</th>",
            ">A</th>",
            "class=\"t c\"",
            "1,240.0",
            "11.20",
            "52,000",
            "2611",
        ] {
            assert!(html.contains(part), "{part}");
        }
        assert_eq!(
            (
                html.matches("class=\"paper\"").count(),
                v["running"].as_bool(),
                v["unsent"].as_i64()
            ),
            (2, Some(false), Some(3))
        );
        let next = voyage(&m.app, &json!({ "ship": m.ship, "first": m.ids[3] })).unwrap();
        assert!(next["html"].as_str().unwrap().contains(">S</th>") && next["running"] == true);
    }

    #[test]
    fn an_empty_value_opens_its_report_on_the_screen_only() {
        let m = made("ko");
        crate::say::tests::change(
            &m.app,
            Some(m.ids[1]),
            m.ship,
            "noon",
            json!([{ "key": "dist", "to": "" }]),
        );
        let v = voyage(&m.app, &json!({ "first": m.ids[0] })).unwrap();
        assert!(
            v["html"]
                .as_str()
                .unwrap()
                .contains(&format!("data-report=\"{}\"", m.ids[1]))
        );
        let env = m.app.env();
        let paper = abstract_of(
            &Say::paper(&env, "ko"),
            &calc::voyage(&m.app.db().unwrap(), m.ids[0]).unwrap(),
        );
        assert!(!page("ko", &paper).contains("<button"));
        assert!(
            paper
                .blocks
                .iter()
                .any(|b| matches!(b, Block::Note(l) if l[0].contains(':')))
        );
    }

    #[test]
    fn a_total_is_the_sum_of_its_rows() {
        use crate::say::tests::{change, report};
        let m = made("ko");
        let hours = |i: usize, kind: &str, h: &str| change(&m.app, Some(m.ids[i]), m.ship, kind, json!([{ "key": "ge1", "to": h }]));
        hours(1, "noon", "24");
        // In port behind the last arrival, still under the old number: it counts for the next voyage.
        report(&m.app, m.ship, "noon", &[("place", "port"), ("voyage_no", "2611"), ("at", "2026-12-23 12:00"), ("ge1", "22")]);
        hours(4, "noon", "20");
        let c = m.app.db().unwrap();
        for first in [m.ids[0], m.ids[3]] {
            let g = generators(&calc::voyage(&c, first).unwrap()).unwrap();
            let sum = g.legs.iter().filter_map(|l| l[0]).reduce(|a, b| a + b);
            assert_eq!(g.total[0], sum, "{first}");
        }
        assert_eq!(generators(&calc::voyage(&c, m.ids[3]).unwrap()).unwrap().total[0], Some(420));
        // One report without what was burnt leaves the fuel without a sum.
        change(&m.app, Some(m.ids[1]), m.ship, "noon", json!([{ "key": "fuel.HFO.sea_me", "to": "" }, { "key": "fuel.HFO.sea_ge", "to": "" }]));
        let v = calc::voyage(&c, m.ids[0]).unwrap();
        assert!(v.legs[0].fuels.iter().any(|f| f.name == "HFO" && f.gap));
        let paper = abstract_of(&Say::paper(&m.app.env(), "ko"), &v);
        let sum = paper.blocks.iter().find_map(|b| match b {
            Block::Table(t) if t.rows.iter().any(|r| r.cells.iter().any(|c| c.tall == 3)) => t.rows.iter().find(|r| r.total),
            _ => None,
        }).unwrap();
        assert!(sum.cells[1].text.trim_matches(['-', ' ']).is_empty(), "{:?}", sum.cells.iter().map(|c| &c.text).collect::<Vec<_>>());
    }

    #[test]
    fn every_row_of_a_table_fills_its_columns_and_no_page_is_too_full() {
        let m = made("ko");
        let env = m.app.env();
        let c = m.app.db().unwrap();
        let mut v = calc::voyage(&c, m.ids[0]).unwrap();
        // Many legs and seven fuels.
        v.legs = std::iter::repeat_n(v.legs[0].clone(), 25).collect();
        for l in &mut v.legs {
            let one = l.fuels[0].clone();
            l.fuels = (0..7)
                .map(|i| LegFuel {
                    name: format!("F{i}"),
                    ..one.clone()
                })
                .collect();
        }
        let long = abstract_of(&Say::paper(&env, "ko"), &v);
        let plain = reports(
            &Say::paper(&env, "en"),
            &c,
            &mail::reports(&c, &m.ids).unwrap(),
            Some("x"),
        )
        .unwrap();
        for p in [&long, &plain] {
            for t in p.blocks.iter().filter_map(|b| {
                if let Block::Table(t) = b {
                    Some(t)
                } else {
                    None
                }
            }) {
                for rows in [&t.head, &t.rows] {
                    let mut taken = vec![0; t.cols.len()];
                    for r in rows {
                        let here: usize = taken.iter().filter(|t| **t > 0).count();
                        assert_eq!(
                            here + r.cells.iter().map(|c| c.wide).sum::<usize>(),
                            t.cols.len(),
                            "{}: {:?}",
                            t.name,
                            r.cells.iter().map(|c| &c.text).collect::<Vec<_>>()
                        );
                        let mut x = 0;
                        for c in &r.cells {
                            while taken[x] > 0 {
                                x += 1;
                            }
                            taken[x..x + c.wide].fill(c.tall);
                            x += c.wide;
                        }
                        taken
                            .iter_mut()
                            .for_each(|t: &mut usize| *t = t.saturating_sub(1));
                    }
                }
            }
            for page in p.pages() {
                assert!(page.iter().map(Block::height).sum::<f32>() <= TALL + 0.5);
            }
        }
        let heads = html(&long, false).matches(&escaped("항내")).count();
        assert!(long.pages().len() > 5 && heads > 5);
        assert_eq!(plain.pages().len(), 6);
    }

    /// Writes the papers to a folder to look at: `SHOW=<folder> cargo test show_papers -- --ignored`
    #[test]
    #[ignore]
    fn show_papers() {
        let dir = std::path::PathBuf::from(std::env::var("SHOW").unwrap());
        for lang in ["ko", "en", "ja"] {
            let m = made(lang);
            let env = m.app.env();
            let c = m.app.db().unwrap();
            let say = Say::paper(&env, lang);
            let all = mail::reports(&c, &m.ids).unwrap();
            for (name, paper) in [
                (
                    "voyage",
                    abstract_of(&say, &calc::voyage(&c, m.ids[0]).unwrap()),
                ),
                (
                    "running",
                    abstract_of(&say, &calc::voyage(&c, m.ids[3]).unwrap()),
                ),
                ("report", reports(&say, &c, &all, Some(&scope(&say, &c, &all).unwrap())).unwrap()),
            ] {
                let bytes = pdf::write(lang, &paper).unwrap();
                for (i, p) in pdf::pictures(&bytes, 9).unwrap().iter().enumerate() {
                    std::fs::write(dir.join(format!("{lang}-{name}-{}.png", i + 1)), p).unwrap();
                }
                std::fs::write(dir.join(format!("{lang}-{name}.pdf")), bytes).unwrap();
                std::fs::write(dir.join(format!("{lang}-{name}.html")), page(lang, &paper))
                    .unwrap();
                std::fs::write(dir.join(format!("{lang}-{name}.txt")), text(&paper)).unwrap();
            }
        }
    }
}
