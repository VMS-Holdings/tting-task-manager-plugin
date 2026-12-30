//! A column of lines and how it is cut into pages.
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Text { t: String, x: f64, y: f64, size: f64, face: usize, color: String, skew: bool },
    Rect { x: f64, y: f64, w: f64, h: f64, color: String },
    /// `d` is drawn in a 24x24 box with its corner at x, y.
    Shape { x: f64, y: f64, size: f64, color: String, d: &'static str },
    Photo { x: f64, y: f64, w: f64, h: f64 },
    Link { x: f64, y: f64, w: f64, h: f64, url: String },
}

impl Item {
    pub fn down(&mut self, by: f64) {
        match self {
            Item::Text { y, .. } | Item::Rect { y, .. } | Item::Shape { y, .. } | Item::Photo { y, .. } | Item::Link { y, .. } => *y += by,
        }
    }
}

/// Words that can be edited where they stand.
#[derive(Debug, Clone, PartialEq)]
pub struct Spot {
    pub page: usize,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub part: String,
    pub field: String,
    pub n: Option<usize>,
    pub size: f64,
    pub face: usize,
    pub color: String,
    pub align: &'static str,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub page: usize,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub part: String,
}

/// One line of the column. Everything in it is placed from its own top.
#[derive(Debug, Clone, Default)]
pub struct Row {
    /// Room above it, left out at the top of a page.
    pub before: f64,
    /// Drawn in that room, from its top.
    pub above: Vec<Item>,
    pub h: f64,
    pub items: Vec<Item>,
    pub spots: Vec<Spot>,
    /// Stays on the page of the next row.
    pub keep: bool,
    pub section: String,
    pub entry: String,
    /// The x and color of the line that ties promotions together. It also fills `before`.
    pub bar: Option<(f64, String)>,
}

#[derive(Debug, Clone, Default)]
pub struct Page {
    pub items: Vec<Item>,
    /// Where its last line ends.
    pub used: f64,
}

#[derive(Debug, Clone, Default)]
pub struct Paper {
    pub w: f64,
    pub h: f64,
    pub top: f64,
    pub pages: Vec<Page>,
    /// Pages in all, also when fewer were asked for.
    pub n: usize,
    pub over: bool,
    /// How many pages of words there are, with the last one counted by how full it is.
    pub extent: f64,
    pub missing: Vec<char>,
    pub spots: Vec<Spot>,
    pub blocks: Vec<Block>,
}

pub struct Sheet {
    pub w: f64,
    pub h: f64,
    pub top: f64,
    pub side: f64,
    /// Drawn on every page.
    pub stamp: Vec<Item>,
}

/// Longer resumes are cut here and not exported.
pub const PAGES_MAX: usize = 10;

pub fn paginate(rows: Vec<Row>, sheet: &Sheet, most: usize) -> Paper {
    let room = sheet.h - 2.0 * sheet.top;
    let mut paper = Paper { w: sheet.w, h: sheet.h, top: sheet.top, ..Paper::default() };
    let mut page = Page { items: sheet.stamp.clone(), used: sheet.top };
    let mut y = 0.0;
    let mut at = 0;
    let mut rows: Vec<Option<Row>> = rows.into_iter().map(Some).collect();
    let height = |rows: &[Option<Row>], from: usize| {
        let mut h = 0.0;
        for (n, r) in rows[from..].iter().flatten().enumerate() {
            h += r.h + if n == 0 { 0.0 } else { r.before };
            if !r.keep {
                break;
            }
        }
        h
    };
    let mut new_group = true;
    for n in 0..rows.len() {
        let group = if new_group { height(&rows, n) } else { 0.0 };
        let Some(mut row) = rows[n].take() else { continue };
        let fits = |need: f64| y + row.before + need <= room + 0.01;
        if y > 0.0 && (!fits(row.h) || (new_group && group <= room && !fits(group))) {
            paper.pages.push(std::mem::replace(&mut page, Page { items: sheet.stamp.clone(), used: sheet.top }));
            at += 1;
            y = 0.0;
        }
        new_group = !row.keep;
        let first = y == 0.0;
        if first {
            row.before = 0.0;
            row.above.clear();
        }
        let head = sheet.top + y;
        let top = head + row.before;
        for i in &mut row.above {
            i.down(head);
        }
        for i in &mut row.items {
            i.down(top);
        }
        if let Some((x, color)) = row.bar.take() {
            page.items.push(Item::Rect { x, y: head, w: 0.75, h: row.before + row.h, color });
        }
        page.items.append(&mut row.above);
        page.items.append(&mut row.items);
        for mut s in row.spots {
            s.page = at;
            s.y += top;
            match paper.spots.iter_mut().rev().take(12).find(|p| p.page == at && p.part == s.part && p.field == s.field && p.n == s.n && !matches!(s.field.as_str(), "")) {
                Some(p) => {
                    let (r, b) = ((p.x + p.w).max(s.x + s.w), (p.y + p.h).max(s.y + s.h));
                    (p.x, p.y) = (p.x.min(s.x), p.y.min(s.y));
                    (p.w, p.h) = (r - p.x, b - p.y);
                }
                None => paper.spots.push(s),
            }
        }
        for part in [&row.section, &row.entry] {
            if part.is_empty() {
                continue;
            }
            match paper.blocks.iter_mut().rev().find(|b| b.page == at && b.part == *part) {
                Some(b) => b.h = top + row.h - b.y,
                None => paper.blocks.push(Block { page: at, x: sheet.side, y: top, w: sheet.w - 2.0 * sheet.side, h: row.h, part: part.clone() }),
            }
        }
        y += row.before + row.h;
        page.used = sheet.top + y;
    }
    paper.extent = at as f64 + y / room;
    paper.pages.push(page);
    paper.n = paper.pages.len();
    paper.over = paper.n > PAGES_MAX;
    paper.pages.truncate(most.clamp(1, PAGES_MAX));
    let kept = paper.pages.len();
    paper.spots.retain(|s| s.page < kept);
    paper.blocks.retain(|b| b.page < kept);
    paper
}

fn r(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

impl Paper {
    /// `first_only`: a picture of the first page, with nothing to press.
    pub fn json(&self, first_only: bool) -> Value {
        let item = |i: &Item| match i {
            Item::Text { t, x, y, size, face, color, skew } => {
                let mut v = json!(["t", r(*x), r(*y), r(*size), super::font::FACES[*face].0, color, t]);
                if *skew {
                    v.as_array_mut().unwrap().push(json!(1));
                }
                v
            }
            Item::Rect { x, y, w, h, color } => json!(["r", r(*x), r(*y), r(*w), r(*h), color]),
            Item::Shape { x, y, size, color, d } => json!(["d", r(*x), r(*y), r(*size), color, d]),
            Item::Photo { x, y, w, h } => json!(["p", r(*x), r(*y), r(*w), r(*h)]),
            Item::Link { x, y, w, h, url } => json!(["a", r(*x), r(*y), r(*w), r(*h), url]),
        };
        let pages: Vec<Value> = self
            .pages
            .iter()
            .take(if first_only { 1 } else { usize::MAX })
            .map(|p| json!({ "used": r(p.used), "items": p.items.iter().filter(|i| !matches!(i, Item::Link { .. })).map(item).collect::<Vec<_>>() }))
            .collect();
        let mut out = json!({ "w": r(self.w), "h": r(self.h), "top": r(self.top), "pages": pages, "n": self.n, "over": self.over });
        if !first_only {
            out["missing"] = self.missing.iter().map(char::to_string).collect::<Vec<_>>().into();
            out["spots"] = self
                .spots
                .iter()
                .map(|s| {
                    json!({ "p": s.page, "x": r(s.x), "y": r(s.y), "w": r(s.w), "h": r(s.h), "part": s.part, "field": s.field, "n": s.n,
                        "size": r(s.size), "face": super::font::FACES[s.face].0, "color": s.color, "align": s.align })
                })
                .collect::<Vec<_>>()
                .into();
            out["blocks"] = self.blocks.iter().map(|b| json!({ "p": b.page, "x": r(b.x), "y": r(b.y), "w": r(b.w), "h": r(b.h), "part": b.part })).collect::<Vec<_>>().into();
        }
        out
    }
}
