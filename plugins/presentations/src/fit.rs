//! Makes room for whatever is written: what is over a limit is parted into more blocks or becomes plain text. No word is dropped.
use crate::check::{self, CELL_MAX, CHART_COLS, CHART_ROWS, COLS_MAX, GROUP_MAX, LIST_MAX, ROWS_MAX};
use crate::model::*;
use crate::{forms, words};

/// Blocks kept as they are when a slide has too many: the rest joins in one text after them.
const KEPT: usize = BLOCKS_MAX - 2;

/// Where a text is cut to be at most `most` letters long: after a line, else after a word.
fn cut(text: &str, most: usize) -> usize {
    let Some((end, _)) = text.char_indices().nth(most) else { return text.len() };
    let head = &text[..end];
    head.rfind('\n').or_else(|| head.rfind(' ')).map_or(end, |at| at + 1)
}

fn chunks(all: &[Run]) -> Vec<Runs> {
    let text = plain(all);
    let mut out = vec![];
    let mut from = 0;
    while from < text.len() {
        let to = from + cut(&text[from..], TEXT_MAX);
        out.push(forms::slice(all, from, to));
        from = to;
    }
    if out.is_empty() { vec![vec![]] } else { out }
}

/// A title, and what is too much for one.
pub fn title(all: &str) -> (&str, &str) {
    let (title, over) = all.trim().split_at(cut(all.trim(), TITLE_MAX));
    (title.trim_end(), over)
}

fn text(all: &str) -> Vec<Kind> {
    if all.is_empty() {
        return vec![];
    }
    chunks(&runs(all)).into_iter().map(|runs| Kind::Text { kind: "body".into(), runs }).collect()
}

/// The words of the blocks in their order, one piece on each line.
fn said(kinds: Vec<Kind>) -> String {
    let of = |k| {
        let mut s = Slide::default();
        s.push(k);
        words::of(&s).shown()
    };
    kinds.into_iter().map(of).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n")
}

/// The first column stands in front of every part of a wide table, and the head above every part of a long one.
fn tables(head: bool, rows: &[Vec<String>]) -> Vec<Kind> {
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
    let cell = |r: &Vec<String>, c: usize| r.get(c).cloned().unwrap_or_default();
    let sides: Vec<Vec<usize>> = if cols <= COLS_MAX { vec![(0..cols).collect()] } else { (1..cols).collect::<Vec<_>>().chunks(COLS_MAX - 1).map(|c| [&[0], c].concat()).collect() };
    let (top, body) = rows.split_at(usize::from(head).min(rows.len()));
    let mut out = vec![];
    for side in sides {
        let part = |all: &[Vec<String>]| all.iter().map(|r| side.iter().map(|c| cell(r, *c)).collect()).collect::<Vec<Vec<String>>>();
        if body.is_empty() {
            out.push(Kind::Table { head, rows: part(top) });
        }
        out.extend(body.chunks(ROWS_MAX - top.len()).map(|b| Kind::Table { head, rows: [part(top), part(b)].concat() }));
    }
    out
}

fn item(mut i: GroupItem) -> GroupItem {
    if check::longer(&i.value, check::VALUE_MAX) {
        forms::hide_value(&mut i);
    }
    if check::longer(&plain(&i.title), TITLE_MAX) {
        i.text = forms::join(vec![std::mem::take(&mut i.title), std::mem::take(&mut i.text)], "\n");
    }
    i
}

fn parts(kind: Kind) -> Vec<Kind> {
    let long = |rows: &[Vec<String>]| rows.iter().flatten().any(|c| check::longer(c, CELL_MAX));
    let out = match kind {
        Kind::Table { ref rows, .. } | Kind::Chart { ref rows, .. } if long(rows) => text(&said(vec![kind])),
        Kind::Table { head, rows } => tables(head, &rows),
        Kind::Chart { rows, .. } if rows.len() > CHART_ROWS || rows.iter().any(|r| r.len() > CHART_COLS) => tables(true, &rows),
        Kind::List { style, items } => {
            let items: Vec<ListItem> = items.into_iter().flat_map(|i| chunks(&i.runs).into_iter().map(move |runs| ListItem { runs, lv: i.lv, done: i.done })).collect();
            items.chunks(LIST_MAX).map(|c| Kind::List { style: style.clone(), items: c.to_vec() }).collect()
        }
        Kind::Group { form, items } => items.into_iter().map(item).collect::<Vec<_>>().chunks(GROUP_MAX).map(|c| Kind::Group { form: form.clone(), items: c.to_vec() }).collect(),
        Kind::Text { kind, runs } => chunks(&runs).into_iter().map(|runs| Kind::Text { kind: kind.clone(), runs }).collect(),
        kind => vec![kind],
    };
    out.into_iter().flat_map(|k| if check::kind(&k).is_ok() { vec![k] } else { text(&said(vec![k])) }).collect()
}

/// The same words in blocks a slide may hold.
pub fn fit(kinds: Vec<Kind>) -> Vec<Kind> {
    let split: Vec<Vec<Kind>> = kinds.iter().cloned().map(parts).collect();
    if split.iter().map(Vec::len).sum::<usize>() <= BLOCKS_MAX {
        return split.into_iter().flatten().collect();
    }
    let mut out: Vec<Kind> = vec![];
    let mut whole = 0;
    for part in split {
        if out.len() + part.len() > KEPT {
            break;
        }
        out.extend(part);
        whole += 1;
    }
    out.extend(text(&said(kinds[whole..].to_vec())));
    out
}

/// The slide itself when it may be stored, else its words as plain text.
pub fn sure(mut s: Slide) -> Slide {
    if check::slide(&mut s).is_ok() {
        return s;
    }
    let whole = plain(&s.title);
    let (title, over) = title(&whole);
    let mut out = Slide { title: runs(title), notes: s.notes.chars().take(check::NOTE_MAX).collect(), state: s.state, outline: s.outline, ..Slide::default() };
    let body = [over.to_string(), said(s.blocks.into_iter().map(|b| b.kind).collect())].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n");
    for k in text(&body).into_iter().take(BLOCKS_MAX) {
        out.push(k);
    }
    out
}
