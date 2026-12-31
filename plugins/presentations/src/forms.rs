//! From one way to lay a slide out to another. No word is lost on the way, whatever the two are.
use crate::model::*;
use crate::check::{self, CHART_COLS, CHART_ROWS, GROUP_MAX, ROWS_MAX};
use crate::rules;
use plugin_kit::rpc::{Out, user};

/// Forms that show a value large and by itself.
const VALUED: [&str; 3] = ["numbers", "bars", "rings"];
/// Text blocks that are words of the slide and not headings in it.
const PROSE: [&str; 3] = ["small", "body", "large"];

/// The part of `runs` between two places of its plain text, in bytes.
pub fn slice(runs: &[Run], from: usize, to: usize) -> Runs {
    let mut at = 0;
    let mut out = vec![];
    for r in runs {
        let (a, b) = (from.max(at), to.min(at + r.t.len()));
        if a < b {
            out.push(Run { t: r.t[a - at..b - at].to_string(), ..r.clone() });
        }
        at += r.t.len();
    }
    out
}

fn trim(runs: &[Run]) -> Runs {
    let text = plain(runs);
    let from = text.len() - text.trim_start().len();
    slice(runs, from, from + text.trim().len())
}

pub fn lines(all: &[Run]) -> Vec<Runs> {
    let text = plain(all);
    let mut at = 0;
    text.split('\n')
        .map(|l| {
            let part = slice(all, at, at + l.len());
            at += l.len() + 1;
            part
        })
        .collect()
}

pub fn join(parts: Vec<Runs>, between: &str) -> Runs {
    let mut out: Runs = vec![];
    for p in parts.into_iter().filter(|p| !p.is_empty()) {
        if !out.is_empty() {
            out.push(Run { t: between.into(), ..Run::default() });
        }
        out.extend(p);
    }
    out
}

/// `Name: words` as an item with a title.
pub fn item(all: &[Run]) -> GroupItem {
    let text = plain(all);
    match rules::pair(&text) {
        Some((a, b)) => GroupItem { title: trim(&slice(all, 0, a)), text: trim(&slice(all, b, text.len())), ..GroupItem::default() },
        None => GroupItem { text: trim(all), ..GroupItem::default() },
    }
}

fn list_items(items: &[ListItem]) -> Vec<GroupItem> {
    let mut out: Vec<GroupItem> = vec![];
    for i in items {
        match out.last_mut().filter(|_| i.lv > 0) {
            Some(last) => last.text = join(vec![std::mem::take(&mut last.text), i.runs.clone()], "\n"),
            None => out.push(item(&i.runs)),
        }
    }
    out
}

fn filled(row: &[String]) -> Vec<&str> {
    row.iter().map(|c| c.trim()).filter(|c| !c.is_empty()).collect()
}

/// The rows as items, and the words of the head, which are no item.
fn row_items(rows: &[Vec<String>], head: bool, lang: &str) -> (Vec<GroupItem>, String) {
    let (top, rest) = if head && !rows.is_empty() { rows.split_at(1) } else { rows.split_at(0) };
    let items = rest
        .iter()
        .filter(|r| !filled(r).is_empty())
        .map(|r| {
            let more = filled(r.get(1..).unwrap_or_default());
            let title = runs(r[0].trim());
            match more.split_first() {
                Some((first, more)) if rules::number(first, lang).is_some() => GroupItem { title, value: first.to_string(), text: runs(&more.join(", ")), ..GroupItem::default() },
                _ => GroupItem { title, text: runs(&more.join(", ")), ..GroupItem::default() },
            }
        })
        .collect();
    (items, top.first().map(|r| filled(r).join(" · ")).unwrap_or_default())
}

fn is_prose(k: &Kind) -> bool {
    matches!(k, Kind::Text { kind, runs } if PROSE.contains(&kind.as_str()) && !plain(runs).trim().is_empty())
}

type Same = fn(&Kind) -> bool;
/// What becomes the items, the first that is there.
const SOURCES: [Same; 6] = [
    |k| matches!(k, Kind::Group { items, .. } if !items.is_empty()),
    |k| matches!(k, Kind::List { items, .. } if !items.is_empty()),
    |k| matches!(k, Kind::Table { .. } | Kind::Chart { .. }),
    |k| matches!(k, Kind::Fold { .. }),
    |k| matches!(k, Kind::Quote { .. }),
    is_prose,
];

fn text(kind: &str, runs: Runs) -> Kind {
    Kind::Text { kind: kind.into(), runs }
}

/// Takes the blocks the items come from out of the slide. Gives the items and where they stood.
fn take_items(s: &mut Slide, lang: &str) -> (Vec<GroupItem>, usize) {
    // The remarks under a chart are about its rows: the rows come first and take them back.
    let charted = ["chart", "table"].contains(&s.layout.as_str()) && s.blocks.iter().any(|b| matches!(b.kind, Kind::Chart { .. } | Kind::Table { .. }));
    let first: Option<&Same> = charted.then_some(&SOURCES[2]);
    let Some(is) = first.or_else(|| SOURCES.iter().find(|is| s.blocks.iter().any(|b| is(&b.kind)))) else { return (vec![], s.blocks.len()) };
    let at = s.blocks.iter().position(|b| is(&b.kind)).unwrap_or_default();
    let (from, stay): (Vec<Block>, Vec<Block>) = std::mem::take(&mut s.blocks).into_iter().partition(|b| is(&b.kind));
    s.blocks = stay;
    let mut out = vec![];
    let mut heads = vec![];
    for b in from {
        match b.kind {
            Kind::Group { items, .. } => out.extend(items),
            Kind::List { items, .. } => out.extend(list_items(&items)),
            Kind::Table { head, rows } => {
                let (items, head) = row_items(&rows, head, lang);
                out.extend(items);
                heads.push(head);
            }
            Kind::Chart { rows, .. } => {
                let (items, head) = row_items(&rows, true, lang);
                out.extend(items);
                heads.push(head);
            }
            Kind::Fold { title, runs, .. } => out.push(GroupItem { title, text: runs, ..GroupItem::default() }),
            Kind::Quote { runs, by } => out.push(GroupItem { title: by, text: runs, ..GroupItem::default() }),
            Kind::Text { runs, .. } => out.extend(lines(&runs).iter().filter(|l| !plain(l).trim().is_empty()).map(|l| item(l))),
            Kind::Picture { .. } => {}
        }
    }
    let mut at = at.min(s.blocks.len());
    if charted {
        take_remarks(s, at, &mut out);
    }
    heads.dedup();
    for head in heads.into_iter().filter(|h| !h.is_empty()) {
        put(s, at, text("small", runs(&head)));
        at += 1;
    }
    (out, at)
}

/// Puts the list `to_chart` left under a chart back into the items it came from.
fn take_remarks(s: &mut Slide, at: usize, items: &mut [GroupItem]) {
    let Some(Kind::List { items: remarks, .. }) = s.blocks.get(at).map(|b| &b.kind) else { return };
    let remarks = list_items(remarks);
    let place = |r: &GroupItem| items.iter().position(|i| !i.title.is_empty() && plain(&i.title) == plain(&r.title) && i.text.is_empty());
    let places: Vec<usize> = remarks.iter().filter_map(place).collect();
    if places.len() != remarks.len() || !places.is_sorted_by(|a, b| a < b) {
        return;
    }
    for (n, r) in places.into_iter().zip(remarks) {
        items[n].text = r.text;
    }
    s.blocks.remove(at);
}

fn put(s: &mut Slide, at: usize, kind: Kind) {
    s.push(kind);
    let b = s.blocks.pop().expect("just added");
    s.blocks.insert(at.min(s.blocks.len()), b);
}

/// Stands between a value and the text after it.
const BETWEEN: &str = ", ";

/// The value goes in front of the text, for a list or a fold, which have no value.
pub fn hide_value(i: &mut GroupItem) {
    if !i.value.trim().is_empty() {
        i.text = join(vec![runs(i.value.trim()), std::mem::take(&mut i.text)], BETWEEN);
    }
    i.value.clear();
}

/// Finds the value again in front of the text. A comma inside a number, as in `1,200`, has no space after it.
fn find_value(i: &mut GroupItem, lang: &str) {
    if !i.value.trim().is_empty() {
        return;
    }
    let all = plain(&i.text);
    let end = all.find(BETWEEN).unwrap_or(all.len());
    if rules::number(&all[..end], lang).is_some() {
        i.value = all[..end].trim().to_string();
        i.text = trim(&slice(&i.text, (end + BETWEEN.len()).min(all.len()), all.len()));
    }
}

fn keep_pictures(s: &mut Slide, items: &mut [GroupItem]) {
    for i in items {
        if i.pic != 0 {
            s.spare.push(std::mem::take(&mut i.pic));
        }
    }
}

fn to_list(items: Vec<GroupItem>, style: &str) -> Kind {
    let mut out = vec![];
    for mut i in items {
        hide_value(&mut i);
        let mut text = lines(&i.text).into_iter();
        out.push(ListItem { runs: join(vec![i.title, text.next().unwrap_or_default()], ": "), lv: 0, done: false });
        out.extend(text.map(|runs| ListItem { runs, lv: 1, done: false }));
    }
    Kind::List { style: style.into(), items: out }
}

/// The blocks the layout of this slide is about become a list or plain text. Others the person put there stay as they are.
fn flatten(s: &mut Slide, lang: &str) {
    let layout = s.layout.clone();
    if FORMS.contains(&layout.as_str()) || layout == "table" || layout == "chart" {
        let (mut items, at) = take_items(s, lang);
        keep_pictures(s, &mut items);
        if !items.is_empty() {
            put(s, at, to_list(items, if layout == "steps" || layout == "arrows" { "num" } else { "dot" }));
        }
    } else if layout == "quote" || layout == "fold" {
        for b in std::mem::take(&mut s.blocks) {
            match b.kind {
                Kind::Quote { runs: words, by } => {
                    s.push(text("large", words));
                    if !plain(&by).is_empty() {
                        s.push(text("small", join(vec![runs("—"), by], " ")));
                    }
                }
                Kind::Fold { title, runs, .. } => {
                    s.push(text("h4", title));
                    s.push(text("body", runs));
                }
                _ => s.blocks.push(b),
            }
        }
    }
}

fn accent(s: &mut Slide, at: &str) {
    s.accent.at = at.into();
    if at == "none" {
        if s.accent.pic.pic != 0 {
            s.spare.push(s.accent.pic.pic);
        }
        s.accent.pic = Pic::default();
    } else if s.accent.pic.pic == 0 && !s.spare.is_empty() {
        s.accent.pic.pic = s.spare.remove(0);
    }
}

const ICON_ORDER: [&str; 6] = ["star", "bulb", "target", "heart", "flag", "check"];

fn to_group(s: &mut Slide, form: &str, lang: &str) -> Out<()> {
    let (mut items, at) = take_items(s, lang);
    let pictured = form.starts_with("pics") || form == "gallery";
    if items.is_empty() {
        let n = match form {
            "cols2" | "pics2" => 2,
            "cols4" | "pics4" => 4,
            _ => 3,
        };
        items = vec![GroupItem::default(); n];
    }
    if items.len() > GROUP_MAX {
        return Err(user("error.layout_many"));
    }
    let blank = items.iter().all(|i| plain(&i.title).is_empty() && plain(&i.text).is_empty() && i.value.is_empty());
    match form {
        "funnel" | "pyramid" if items.len() < 3 => return Err(user("error.layout_few")),
        "funnel" | "pyramid" if items.len() > 5 => return Err(user("error.layout_many")),
        "rings" if items.len() > 4 => return Err(user("error.layout_many")),
        _ => {}
    }
    if !VALUED.contains(&form) && VALUED.contains(&s.layout.as_str()) {
        items.iter_mut().filter(|i| rules::number(&i.value, lang).is_some()).for_each(hide_value);
    }
    if VALUED.contains(&form) {
        items.iter_mut().for_each(|i| find_value(i, lang));
        if form != "numbers" && !blank && items.iter().any(|i| rules::number(&i.value, lang).is_none()) {
            return Err(user("error.layout_number"));
        }
    }
    if pictured {
        for i in items.iter_mut().filter(|i| i.pic == 0) {
            if s.spare.is_empty() {
                break;
            }
            i.pic = s.spare.remove(0);
        }
    } else {
        keep_pictures(s, &mut items);
    }
    if form == "icons" {
        for (n, i) in items.iter_mut().enumerate().filter(|(_, i)| i.icon.is_empty()) {
            i.icon = ICON_ORDER[n % ICON_ORDER.len()].into();
        }
    }
    put(s, at, Kind::Group { form: form.into(), items });
    Ok(())
}

fn to_quote(s: &mut Slide, lang: &str) {
    if s.blocks.iter().any(|b| matches!(b.kind, Kind::Quote { .. })) {
        return;
    }
    flatten(s, lang);
    let Some(at) = s.blocks.iter().position(|b| is_prose(&b.kind) || matches!(&b.kind, Kind::List { items, .. } if !items.is_empty())) else {
        s.push(Kind::Quote { runs: vec![], by: vec![] });
        return;
    };
    let words = match &mut s.blocks[at].kind {
        Kind::Text { runs, .. } => {
            let mut all = lines(runs);
            let first = all.iter().position(|l| !plain(l).trim().is_empty()).unwrap_or_default();
            let words = all.remove(first);
            *runs = join(all, "\n");
            words
        }
        Kind::List { items, .. } => items.remove(0).runs,
        _ => vec![],
    };
    if matches!(&s.blocks[at].kind, Kind::Text { runs, .. } if runs.is_empty()) || matches!(&s.blocks[at].kind, Kind::List { items, .. } if items.is_empty()) {
        s.blocks.remove(at);
    }
    // A line under the words that begins with a dash is who said them.
    let by = s.blocks.get(at).and_then(|b| match &b.kind {
        Kind::Text { runs, .. } => {
            let all = plain(runs);
            all.starts_with('—').then(|| trim(&slice(runs, '—'.len_utf8(), all.len())))
        }
        _ => None,
    });
    if by.is_some() {
        s.blocks.remove(at);
    }
    put(s, at, Kind::Quote { runs: words, by: by.unwrap_or_default() });
}

fn to_table(s: &mut Slide, lang: &str) -> Out<()> {
    if s.blocks.iter().any(|b| matches!(b.kind, Kind::Table { .. })) {
        return Ok(());
    }
    if let Some(b) = s.blocks.iter_mut().find(|b| matches!(b.kind, Kind::Chart { .. })) {
        let Kind::Chart { rows, .. } = &mut b.kind else { return Ok(()) };
        let mut rows = std::mem::take(rows);
        let head = rows.first().is_some_and(|r| !filled(r).is_empty());
        if !head && !rows.is_empty() {
            rows.remove(0);
        }
        if rows.len() > ROWS_MAX {
            return Err(user("error.layout_many"));
        }
        b.kind = Kind::Table { head, rows };
        return Ok(());
    }
    let (mut items, at) = take_items(s, lang);
    keep_pictures(s, &mut items);
    if items.len() > ROWS_MAX {
        return Err(user("error.layout_many"));
    }
    let all: Vec<[String; 3]> = items.iter().map(|i| [plain(&i.title), i.value.clone(), plain(&i.text)]).collect();
    let used: Vec<usize> = (0..3).filter(|c| all.iter().any(|r| !r[*c].trim().is_empty())).collect();
    let rows = if used.is_empty() { vec![vec![String::new(); 3]; 3] } else { all.into_iter().map(|r| used.iter().map(|c| r[*c].clone()).collect()).collect() };
    put(s, at, Kind::Table { head: used.is_empty(), rows });
    Ok(())
}

/// The rows of a table as a chart takes them, when every value is a number.
pub fn chart_rows(rows: &[Vec<String>], head: bool, lang: &str) -> Option<Vec<Vec<String>>> {
    let cols = rows.iter().map(Vec::len).max()?;
    let body = &rows[usize::from(head).min(rows.len())..];
    let numeric = body.iter().all(|r| r.iter().skip(1).all(|c| c.trim().is_empty() || rules::number(c, lang).is_some()));
    let some = body.iter().any(|r| r.iter().skip(1).any(|c| rules::number(c, lang).is_some()));
    if !(2..=CHART_COLS).contains(&cols) || !numeric || !some || body.len() >= CHART_ROWS {
        return None;
    }
    let mut out = if head { vec![] } else { vec![vec![String::new(); cols]] };
    out.extend(rows.iter().map(|r| (0..cols).map(|c| r.get(c).cloned().unwrap_or_default()).collect()));
    Some(out)
}

fn to_chart(s: &mut Slide, lang: &str) -> Out<()> {
    if s.blocks.iter().any(|b| matches!(b.kind, Kind::Chart { .. })) {
        return Ok(());
    }
    if let Some(b) = s.blocks.iter_mut().find(|b| matches!(b.kind, Kind::Table { .. })) {
        let Kind::Table { head, rows } = &b.kind else { return Ok(()) };
        let rows = chart_rows(rows, *head, lang).ok_or_else(|| user("error.layout_number"))?;
        b.kind = Kind::Chart { kind: "column".into(), rows };
        return Ok(());
    }
    let (mut items, at) = take_items(s, lang);
    if items.is_empty() {
        put(s, at, Kind::Chart { kind: "column".into(), rows: vec![vec![String::new(); 2]; 4] });
        return Ok(());
    }
    keep_pictures(s, &mut items);
    items.iter_mut().for_each(|i| find_value(i, lang));
    if items.iter().any(|i| rules::number(&i.value, lang).is_none()) {
        return Err(user("error.layout_number"));
    }
    if items.len() >= CHART_ROWS {
        return Err(user("error.layout_many"));
    }
    let mut rows = vec![vec![String::new(); 2]];
    rows.extend(items.iter().map(|i| vec![plain(&i.title), i.value.clone()]));
    let said: Vec<GroupItem> = items.into_iter().filter(|i| !plain(&i.text).trim().is_empty()).map(|i| GroupItem { value: String::new(), ..i }).collect();
    put(s, at, Kind::Chart { kind: "column".into(), rows });
    if !said.is_empty() {
        put(s, at + 1, to_list(said, "dot"));
    }
    Ok(())
}

fn to_folds(s: &mut Slide, lang: &str) -> Out<()> {
    if s.blocks.iter().any(|b| matches!(b.kind, Kind::Fold { .. })) {
        return Ok(());
    }
    let (mut items, at) = take_items(s, lang);
    keep_pictures(s, &mut items);
    if items.is_empty() {
        items.push(GroupItem::default());
    }
    if s.blocks.len() + items.len() > BLOCKS_MAX {
        return Err(user("error.layout_many"));
    }
    for (n, mut i) in items.into_iter().enumerate() {
        hide_value(&mut i);
        let (title, runs) = if i.title.is_empty() { (i.text, vec![]) } else { (i.title, i.text) };
        put(s, at + n, Kind::Fold { title, runs, open: false });
    }
    Ok(())
}

/// Lays the slide out as `to`. `lang` is the language of the deck: it says how numbers are written. The error says why it cannot be: `error.layout_number`, `error.layout_few` or `error.layout_many`.
pub fn shift(slide: &mut Slide, to: &str, lang: &str) -> Out<()> {
    if !LAYOUTS.contains(&to) {
        return Err(user("error.bad_value"));
    }
    if slide.layout == to {
        return Ok(());
    }
    let mut s = slide.clone();
    let side = |l: &str| match l {
        "pic_text" => Some("left"),
        "text_pic" => Some("right"),
        "pic_top" => Some("top"),
        _ => None,
    };
    match to {
        "blank" | "free" => {}
        "cover" | "section" | "body" | "pic_text" | "text_pic" | "pic_top" => flatten(&mut s, lang),
        "quote" => to_quote(&mut s, lang),
        "table" => to_table(&mut s, lang)?,
        "chart" => to_chart(&mut s, lang)?,
        "fold" => to_folds(&mut s, lang)?,
        form => to_group(&mut s, form, lang)?,
    }
    match side(to) {
        Some(at) => accent(&mut s, at),
        None if side(&s.layout).is_some() && ["body", "section", "blank"].contains(&to) => accent(&mut s, "none"),
        None => {}
    }
    s.layout = to.into();
    check::slide(&mut s)?;
    *slide = s;
    Ok(())
}
