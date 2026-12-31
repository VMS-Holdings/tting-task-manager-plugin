//! The words of one slide, flat and simple: what a model writes, what a tool sends and reads, and what the outline gives.
use crate::model::*;
use crate::{fit, forms, rules};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct ItemWords {
    pub title: String,
    pub text: String,
    pub value: String,
    pub icon: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct SlideWords {
    pub layout: String,
    pub title: String,
    /// Paragraphs, one on each line.
    pub text: String,
    /// Two spaces in front for each level. `1. ` numbers them, `[ ] ` and `[x] ` make a list of things to do.
    pub points: Vec<String>,
    pub items: Vec<ItemWords>,
    pub quote: String,
    pub by: String,
    /// The kind of chart `rows` are for. Empty: they are a table.
    pub chart: String,
    pub rows: Vec<Vec<String>>,
    pub notes: String,
    pub picture: String,
}

pub fn list(points: &[String]) -> Option<Kind> {
    let read: Vec<rules::Point> = points
        .iter()
        .filter(|p| !p.trim().is_empty())
        .map(|p| {
            let level = (p.len() - p.trim_start_matches(' ').len()) / 2;
            rules::point(p).unwrap_or_else(|| rules::Point { style: "dot", level: level.min(3) as u8, done: false, text: p.trim().into() })
        })
        .collect();
    let first = read.first()?;
    let style = if read.iter().all(|p| p.style == first.style || p.level > 0) { first.style } else { "dot" };
    Some(Kind::List { style: style.into(), items: read.into_iter().map(|p| ListItem { runs: runs(&p.text), lv: p.level, done: p.done }).collect() })
}

impl SlideWords {
    /// What the blocks are, whatever layout was asked for.
    fn natural(&self) -> &'static str {
        if !self.items.is_empty() {
            return match self.items.len() {
                1 | 2 => "cols2",
                3 => "cols3",
                4 => "cols4",
                _ => "boxes",
            };
        }
        if !self.quote.trim().is_empty() {
            "quote"
        } else if self.rows.iter().flatten().any(|c| !c.trim().is_empty()) {
            if self.chart.is_empty() { "table" } else { "chart" }
        } else if self.text.trim().is_empty() && self.points.iter().all(|p| p.trim().is_empty()) {
            "section"
        } else {
            "body"
        }
    }

    /// Everything that was written is on the slide. A layout that cannot hold it gives way to one that can.
    pub fn slide(&self, lang: &str) -> Slide {
        let (title, over) = fit::title(&self.title);
        let mut s = Slide { title: runs(title), notes: self.notes.trim().chars().take(TEXT_MAX).collect(), picture: self.picture.trim().to_string(), ..Slide::default() };
        let asked = self.layout.as_str();
        let natural = self.natural();
        if !over.is_empty() {
            s.push(Kind::Text { kind: "body".into(), runs: runs(over) });
        }
        if !self.text.trim().is_empty() {
            let kind = if asked == "cover" { "large" } else { "body" };
            s.push(Kind::Text { kind: kind.into(), runs: runs(self.text.trim()) });
        }
        if let Some(points) = list(&self.points) {
            s.push(points);
        }
        if !self.items.is_empty() {
            let items: Vec<GroupItem> = self
                .items
                .iter()
                .map(|i| GroupItem { title: runs(i.title.trim()), text: runs(i.text.trim()), value: i.value.trim().into(), icon: if ICONS.contains(&i.icon.as_str()) { i.icon.clone() } else { String::new() }, pic: 0 })
                .collect();
            s.push(Kind::Group { form: "boxes".into(), items });
        }
        if !self.quote.trim().is_empty() {
            let words = rules::quoted(&self.quote).unwrap_or_else(|| self.quote.trim().into());
            s.push(Kind::Quote { runs: runs(&words), by: runs(self.by.trim().trim_start_matches(['—', '-', '–']).trim()) });
        }
        if self.rows.iter().flatten().any(|c| !c.trim().is_empty()) {
            let cols = self.rows.iter().map(Vec::len).max().unwrap_or(0);
            let rows: Vec<Vec<String>> = self.rows.iter().map(|r| (0..cols).map(|c| r.get(c).map(|c| c.trim().to_string()).unwrap_or_default()).collect()).collect();
            let kind = CHARTS.iter().find(|k| **k == self.chart);
            s.push(match kind.filter(|_| forms::chart_rows(&rows, true, lang).is_some()) {
                Some(kind) => Kind::Chart { kind: (*kind).into(), rows },
                None => Kind::Table { head: true, rows },
            });
        }
        for k in fit::fit(std::mem::take(&mut s.blocks).into_iter().map(|b| b.kind).collect()) {
            s.push(k);
        }
        let has_group = !self.items.is_empty();
        s.layout = if has_group { "boxes".into() } else { natural.into() };
        if natural == "chart" && !s.blocks.iter().any(|b| matches!(b.kind, Kind::Chart { .. })) {
            s.layout = "table".into();
        }
        let wanted = if LAYOUTS.contains(&asked) && !asked.is_empty() && !["blank", "free"].contains(&asked) { asked } else { natural };
        let bare = |l: &str| l == "section" && !s.blocks.is_empty();
        if (bare(wanted) || forms::shift(&mut s, wanted, lang).is_err()) && forms::shift(&mut s, natural, lang).is_err() {
            s.layout = "body".into();
        }
        if let Some(Kind::Group { form, .. }) = s.blocks.iter_mut().map(|b| &mut b.kind).find(|k| matches!(k, Kind::Group { .. })) {
            *form = s.layout.clone();
        }
        fit::sure(s)
    }

    /// The words that count for the amount: not what stands in tables and charts, and not the notes.
    pub fn count(&self) -> usize {
        let items: usize = self.items.iter().map(|i| rules::words(&i.title) + rules::words(&i.text) + rules::words(&i.value)).sum();
        rules::words(&self.title) + rules::words(&self.text) + self.points.iter().map(|p| rules::words(p)).sum::<usize>() + items + rules::words(&self.quote) + rules::words(&self.by)
    }

    pub fn is_empty(&self) -> bool {
        self.count() == 0 && self.rows.iter().flatten().all(|c| c.trim().is_empty())
    }

    /// Everything a listener sees, one piece on each line.
    pub fn shown(&self) -> String {
        let mut out = vec![self.title.clone(), self.text.clone()];
        out.extend(self.points.iter().cloned());
        out.extend(self.items.iter().map(|i| [i.title.as_str(), i.value.as_str(), i.text.as_str()].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ")));
        out.extend([self.quote.clone(), self.by.clone()]);
        out.extend(self.rows.iter().map(|r| r.join(" ")));
        out.retain(|l| !l.trim().is_empty());
        out.join("\n")
    }

    /// Charts, tables and measured bars only with numbers the source has. Else what they say becomes points.
    pub fn keep_known_numbers(&mut self, source: &str, lang: &str) {
        let made = |cells: &str| !rules::made_up(cells, source, 0).is_empty();
        if self.rows.iter().flatten().any(|c| made(c)) {
            let rows = std::mem::take(&mut self.rows);
            let mut s = SlideWords { rows, ..SlideWords::default() }.slide(lang);
            let _ = forms::shift(&mut s, "body", lang);
            self.points.extend(of(&s).points);
            self.chart.clear();
            self.layout = "body".into();
        }
        if ["bars", "rings"].contains(&self.layout.as_str()) && self.items.iter().any(|i| made(&i.value)) {
            self.layout = "body".into();
        }
    }
}

fn marked(i: &ListItem, style: &str, n: usize) -> String {
    let mark = match style {
        "num" => format!("{}. ", n + 1),
        "todo" if i.done => "[x] ".into(),
        "todo" => "[ ] ".into(),
        _ => String::new(),
    };
    format!("{}{mark}{}", "  ".repeat(i.lv as usize), plain(&i.runs))
}

pub fn of(s: &Slide) -> SlideWords {
    let mut w = SlideWords { layout: s.layout.clone(), title: plain(&s.title), notes: s.notes.clone(), picture: s.picture.clone(), ..SlideWords::default() };
    let mut text = vec![];
    for b in &s.blocks {
        match &b.kind {
            Kind::Text { runs, .. } => text.push(plain(runs)),
            Kind::List { style, items } => w.points.extend(items.iter().enumerate().map(|(n, i)| marked(i, style, n))),
            Kind::Group { items, .. } => {
                w.items.extend(items.iter().map(|i| ItemWords { title: plain(&i.title), text: plain(&i.text), value: i.value.clone(), icon: i.icon.clone() }));
            }
            Kind::Fold { title, runs, .. } => w.items.push(ItemWords { title: plain(title), text: plain(runs), ..ItemWords::default() }),
            Kind::Quote { runs, by } if w.quote.is_empty() => (w.quote, w.by) = (plain(runs), plain(by)),
            Kind::Quote { runs, by } => text.extend([plain(runs), plain(by)]),
            Kind::Table { rows, .. } if w.rows.is_empty() => w.rows = rows.clone(),
            Kind::Chart { rows, kind } if w.rows.is_empty() => (w.rows, w.chart) = (rows.clone(), kind.clone()),
            Kind::Table { rows, .. } | Kind::Chart { rows, .. } => text.extend(rows.iter().map(|r| r.join(" "))),
            Kind::Picture { .. } => {}
        }
    }
    text.retain(|t| !t.trim().is_empty());
    w.text = text.join("\n");
    w
}

/// Every piece of formatted words on the slide.
pub fn pieces(s: &Slide) -> Vec<&Runs> {
    let mut out = vec![&s.title];
    for b in &s.blocks {
        match &b.kind {
            Kind::Text { runs, .. } => out.push(runs),
            Kind::List { items, .. } => out.extend(items.iter().map(|i| &i.runs)),
            Kind::Group { items, .. } => out.extend(items.iter().flat_map(|i| [&i.title, &i.text])),
            Kind::Quote { runs, by } => out.extend([runs, by]),
            Kind::Fold { title, runs, .. } => out.extend([title, runs]),
            _ => {}
        }
    }
    out
}

pub fn pieces_mut(s: &mut Slide) -> Vec<&mut Runs> {
    let mut out = vec![&mut s.title];
    for b in &mut s.blocks {
        match &mut b.kind {
            Kind::Text { runs, .. } => out.push(runs),
            Kind::List { items, .. } => out.extend(items.iter_mut().map(|i| &mut i.runs)),
            Kind::Group { items, .. } => out.extend(items.iter_mut().flat_map(|i| [&mut i.title, &mut i.text])),
            Kind::Quote { runs, by } => out.extend([runs, by]),
            Kind::Fold { title, runs, .. } => out.extend([title, runs]),
            _ => {}
        }
    }
    out
}

/// The slide with new words. Its pictures, ground and place stay, and so does the look of words that are the same.
pub fn rewrite(old: &Slide, w: &SlideWords, lang: &str) -> Slide {
    let mut s = w.slide(lang);
    let had: Vec<&Runs> = pieces(old).into_iter().filter(|r| r.iter().any(|r| *r != Run { t: r.t.clone(), ..Run::default() })).collect();
    for p in pieces_mut(&mut s) {
        if let Some(same) = had.iter().find(|h| plain(h) == plain(p)) {
            *p = (*same).clone();
        }
    }
    let old_pics: Vec<i64> = old.blocks.iter().filter_map(|b| if let Kind::Group { items, .. } = &b.kind { Some(items.iter().map(|i| i.pic)) } else { None }).flatten().collect();
    let mut left = old_pics.clone();
    for b in &mut s.blocks {
        if let Kind::Group { form, items } = &mut b.kind
            && (form.starts_with("pics") || form == "gallery")
        {
            for (i, pic) in items.iter_mut().zip(&old_pics) {
                i.pic = *pic;
                left.retain(|p| p != pic);
            }
        }
    }
    for (at, b) in old.blocks.iter().enumerate() {
        if matches!(b.kind, Kind::Picture { .. }) {
            s.push(b.kind.clone());
            let b = s.blocks.pop().expect("just added");
            s.blocks.insert(at.min(s.blocks.len()), b);
        }
    }
    while s.blocks.len() > BLOCKS_MAX {
        let Some(at) = s.blocks.iter().rposition(|b| matches!(b.kind, Kind::Picture { .. })) else { break };
        if let Kind::Picture { pic, .. } = s.blocks.remove(at).kind {
            left.push(pic.pic);
        }
    }
    s.spare = old.spare.iter().chain(left.iter().filter(|p| **p != 0)).copied().collect();
    s.accent = Accent { at: if s.accent.at == "none" { old.accent.at.clone() } else { s.accent.at }, pic: old.accent.pic.clone() };
    s.last_block = s.last_block.max(old.last_block);
    if w.notes.trim().is_empty() {
        s.notes = old.notes.clone();
    }
    if w.picture.trim().is_empty() {
        s.picture = old.picture.clone();
    }
    Slide {
        id: old.id, rev: old.rev, title_align: old.title_align.clone(), title_rev: old.title_rev, ground: old.ground.clone(), valign: old.valign.clone(), hidden: old.hidden, no_header: old.no_header,
        numbers: old.numbers.clone(), ..s
    }
}
