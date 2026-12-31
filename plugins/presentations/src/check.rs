//! What may be stored: lengths, ranges and names. Everything that changes a deck or a draft passes here.
use crate::model::*;
use crate::rules::{COUNT_MAX, ITEM_MAX, ITEMS_MAX};
use crate::store::{Plan, bad};
use crate::themes;
use plugin_kit::rpc::{Out, user};

pub const TOPIC_MAX: usize = 500;
pub const INPUT_MAX: usize = 100_000;
pub const TONE_MAX: usize = 500;
pub const EXTRA_MAX: usize = 5000;
pub const NOTE_MAX: usize = 5000;
pub const ALT_MAX: usize = 150;
const CORNER_MAX: usize = 100;
pub const CELL_MAX: usize = 500;
/// Rows of a table with its head.
pub const ROWS_MAX: usize = 12;
pub const COLS_MAX: usize = 8;
/// 12 names and the row above them, 4 series and the names.
pub const CHART_ROWS: usize = 13;
pub const CHART_COLS: usize = 5;
pub const LIST_MAX: usize = 100;
pub const GROUP_MAX: usize = 40;
pub const VALUE_MAX: usize = 60;
const LINK_MAX: usize = 2000;

pub fn longer(text: &str, most: usize) -> bool {
    text.len() > most && text.chars().count() > most
}

fn within(text: &str, most: usize) -> Out<()> {
    if longer(text, most) { Err(user("error.too_long")) } else { Ok(()) }
}

fn one_of(value: &str, all: &[&str]) -> Out<()> {
    if all.contains(&value) { Ok(()) } else { Err(bad()) }
}

/// The address as every program reads it, with what may not stand in one written as `%20`. `None` when it opens no page and no letter.
pub fn link(address: &str) -> Option<String> {
    let address = address.trim();
    if longer(address, LINK_MAX) || address.contains(char::is_control) {
        return None;
    }
    let url = url::Url::parse(address).ok()?;
    let opens = match url.scheme() {
        "http" | "https" => url.has_host(),
        "mailto" => url.path().contains('@'),
        _ => false,
    };
    let (start, rest) = url.as_str().split_at(url[..url::Position::BeforePath].len());
    let safe: String = rest.chars().map(|c| if r#" []{}|\^`"<>"#.contains(c) { format!("%{:02X}", c as u32) } else { c.to_string() }).collect();
    opens.then(|| format!("{start}{safe}"))
}

pub fn is_link(address: &str) -> bool {
    link(address).is_some()
}

/// Links stored before they were checked as now lose their address, so that the slide can still be changed. A new one is refused.
pub fn drop_dead_links(s: &mut Slide, stored: &[Slide]) {
    for r in crate::words::pieces_mut(s).into_iter().flatten().filter(|r| !r.a.is_empty() && !is_link(&r.a)) {
        if stored.iter().any(|o| crate::words::pieces(o).into_iter().flatten().any(|x| x.a == r.a)) {
            r.a.clear();
        }
    }
}

fn words(all: &[Run], most: usize) -> Out<()> {
    if all.iter().map(|r| r.t.chars().count()).sum::<usize>() > most {
        return Err(user("error.too_long"));
    }
    if all.iter().any(|r| r.c > 5 || r.h > 5) {
        return Err(bad());
    }
    if all.iter().any(|r| !r.a.is_empty() && !is_link(&r.a)) { Err(user("error.link_bad")) } else { Ok(()) }
}

fn picture(p: &Pic) -> Out<()> {
    within(&p.alt, ALT_MAX)?;
    if p.pic < 0 || p.cx > 100 || p.cy > 100 {
        return Err(bad());
    }
    one_of(&p.fit, &["cover", "contain"])
}

fn cells(rows: &[Vec<String>], chart: bool) -> Out<()> {
    let cols = rows.first().map(Vec::len).unwrap_or(0);
    if rows.iter().any(|r| r.len() != cols) || cols == 0 {
        return Err(bad());
    }
    let (most_rows, most_cols) = if chart { (CHART_ROWS, CHART_COLS) } else { (ROWS_MAX, COLS_MAX) };
    if rows.len() > most_rows || cols > most_cols {
        return Err(user("error.table_big"));
    }
    rows.iter().flatten().try_for_each(|c| within(c, CELL_MAX))
}

fn block(b: &Block) -> Out<()> {
    one_of(&b.align, &["", "left", "center", "right"])?;
    kind(&b.kind)
}

pub fn kind(k: &Kind) -> Out<()> {
    match k {
        Kind::Text { kind, runs } => {
            one_of(kind, &TEXT_KINDS)?;
            words(runs, TEXT_MAX)
        }
        Kind::List { style, items } => {
            one_of(style, &["dot", "num", "todo"])?;
            if items.len() > LIST_MAX {
                return Err(user("error.too_long"));
            }
            if items.iter().any(|i| i.lv > 3) {
                return Err(bad());
            }
            items.iter().try_for_each(|i| words(&i.runs, TEXT_MAX))
        }
        Kind::Picture { pic, width } => {
            if !(25..=100).contains(width) {
                return Err(bad());
            }
            picture(pic)
        }
        Kind::Table { rows, .. } => cells(rows, false),
        Kind::Chart { kind, rows } => {
            one_of(kind, &CHARTS)?;
            cells(rows, true)
        }
        Kind::Group { form, items } => {
            one_of(form, &FORMS)?;
            if items.len() > GROUP_MAX {
                return Err(user("error.layout_many"));
            }
            items.iter().try_for_each(|i| {
                words(&i.title, TITLE_MAX)?;
                words(&i.text, TEXT_MAX)?;
                within(&i.value, VALUE_MAX)?;
                if i.pic < 0 {
                    return Err(bad());
                }
                if i.icon.is_empty() { Ok(()) } else { one_of(&i.icon, &ICONS) }
            })
        }
        Kind::Quote { runs, by } => {
            words(runs, TEXT_MAX)?;
            words(by, TITLE_MAX)
        }
        Kind::Fold { title, runs, .. } => {
            words(title, TITLE_MAX)?;
            words(runs, TEXT_MAX)
        }
    }
}

pub fn slide(s: &mut Slide) -> Out<()> {
    one_of(&s.layout, &LAYOUTS)?;
    words(&s.title, TITLE_MAX)?;
    one_of(&s.title_align, &["", "left", "center", "right"])?;
    one_of(&s.valign, &["", "top", "middle", "bottom"])?;
    one_of(&s.accent.at, &["none", "left", "right", "top"])?;
    one_of(&s.state, &["wait", "done", "outline"])?;
    picture(&s.accent.pic)?;
    within(&s.notes, NOTE_MAX)?;
    let color = &s.ground.color;
    let hex = color.len() == 7 && color.starts_with('#') && color[1..].bytes().all(|b| b.is_ascii_hexdigit());
    if !(color.is_empty() || hex || ["1", "2", "3", "4", "5"].contains(&color.as_str())) || s.ground.dim > 100 || s.ground.pic < 0 {
        return Err(bad());
    }
    if s.blocks.len() > BLOCKS_MAX {
        return Err(user("error.blocks_many"));
    }
    let highest = s.blocks.iter().map(|b| b.id).max().unwrap_or(0);
    s.last_block = s.last_block.max(highest);
    s.spare.retain(|p| *p > 0);
    s.numbers.truncate(50);
    s.picture = s.picture.chars().take(500).collect();
    s.blocks.iter().try_for_each(block)
}

pub fn deck(d: &Deck) -> Out<()> {
    within(&d.title, TITLE_MAX)?;
    let l = &d.look;
    one_of(&l.ratio, &RATIOS)?;
    one_of(&l.lang, &DECK_LANGS)?;
    one_of(&l.amount, &AMOUNTS)?;
    if !themes::THEMES.iter().any(|t| t.id == l.theme) || l.header.from > 9999 {
        return Err(bad());
    }
    let h = &l.header;
    [&h.tl, &h.tc, &h.tr, &h.bl, &h.bc, &h.br].into_iter().try_for_each(|c| {
        within(&c.text, CORNER_MAX)?;
        if c.size > 4 || c.pic < 0 {
            return Err(bad());
        }
        one_of(&c.kind, &["", "text", "picture", "number"])
    })
}

pub fn plan(p: &Plan) -> Out<()> {
    let d = &p.draft;
    one_of(&d.way, &["topic", "text", "file"])?;
    one_of(&d.split, &SPLITS)?;
    one_of(&d.handling, &HANDLINGS)?;
    one_of(&d.amount, &AMOUNTS)?;
    one_of(&d.lang, &DECK_LANGS)?;
    one_of(&d.ratio, &RATIOS)?;
    one_of(&d.pictures, &PICTURES)?;
    if !themes::THEMES.iter().any(|t| t.id == d.theme) || !(1..=COUNT_MAX as u16).contains(&d.count) {
        return Err(bad());
    }
    within(&d.input, INPUT_MAX)?;
    within(&d.tone, TONE_MAX)?;
    within(&d.audience, TONE_MAX)?;
    within(&d.extra, EXTRA_MAX)?;
    within(&d.source, LINK_MAX)?;
    if p.items.len() > ITEMS_MAX {
        return Err(user("error.items_many"));
    }
    p.items.iter().try_for_each(|i| {
        within(&i.text, ITEM_MAX)?;
        if i.layout.is_empty() { Ok(()) } else { one_of(&i.layout, &LAYOUTS) }
    })
}
