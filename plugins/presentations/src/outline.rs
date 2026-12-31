//! The outline: from words to items, and from an item to a slide, both without a model.
use crate::model::*;
use crate::{fit, forms, rules};
use plugin_kit::text::Texts;
use plugin_kit::LANGS;

const FRAME: usize = 10;

/// The language for words that go into a deck: its own when the screen speaks it too, else English.
pub fn lang_of(deck_lang: &str) -> &str {
    if LANGS.contains(&deck_lang) { deck_lang } else { "en" }
}

/// What to write about, for a person who starts from a topic without a model.
pub fn frame(texts: &Texts, lang: &str, topic: &str, count: usize) -> Vec<String> {
    let t = |key: &str, vars: &[(&str, String)]| texts.t(lang_of(lang), key, vars);
    let topic = topic.split_whitespace().collect::<Vec<_>>().join(" ");
    (0..count)
        .map(|n| {
            let title = match n {
                0 => topic.clone(),
                n if n == count - 1 => t("frame.last", &[]),
                n if n <= FRAME => t(&format!("frame.{n}"), &[]),
                n => t("frame.more", &[("n", n.to_string())]),
            };
            format!("{title}\n- ")
        })
        .collect()
}

/// The words of an item as blocks: points, tables and paragraphs in their order.
pub fn blocks(body: &str) -> Vec<Kind> {
    let mut out: Vec<Kind> = vec![];
    for line in body.lines() {
        if rules::is_row(line) {
            let cells: Vec<String> = line.trim().trim_matches('|').split('|').map(|c| c.trim().to_string()).collect();
            let rule = cells.iter().all(|c| !c.is_empty() && c.chars().all(|c| "-: ".contains(c)));
            match out.last_mut() {
                Some(Kind::Table { head, .. }) if rule => *head = true,
                Some(Kind::Table { rows, .. }) => rows.push(cells),
                _ => out.push(Kind::Table { head: false, rows: vec![cells] }),
            }
        } else if let Some(p) = rules::point(line) {
            if p.text.is_empty() {
                continue;
            }
            let item = ListItem { runs: runs(&p.text), lv: p.level, done: p.done };
            match out.last_mut() {
                Some(Kind::List { style, items }) if style == p.style || p.level > 0 => items.push(item),
                _ => out.push(Kind::List { style: p.style.into(), items: vec![item] }),
            }
        } else if let Some(title) = line.trim().strip_prefix('#') {
            out.push(Kind::Text { kind: "h4".into(), runs: runs(title.trim_start_matches('#').trim()) });
        } else if !line.trim().is_empty() {
            match out.last_mut() {
                Some(Kind::Text { kind, runs: words }) if kind == "body" => *words = runs(&format!("{}\n{}", plain(words), line.trim())),
                _ => out.push(Kind::Text { kind: "body".into(), runs: runs(line.trim()) }),
            }
        }
    }
    for k in &mut out {
        if let Kind::Table { rows, head } = k {
            let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
            rows.iter_mut().for_each(|r| r.resize(cols, String::new()));
            *head |= names_columns(rows);
        }
    }
    out.retain(|k| !matches!(k, Kind::Text { runs, .. } if runs.is_empty()));
    out
}

/// Whether the first row names the columns although no line of `---` says so: it has no digit, and below it stands a column of figures.
fn names_columns(rows: &[Vec<String>]) -> bool {
    let figure = |c: &String| c.contains(|c: char| c.is_ascii_digit());
    let Some((first, body)) = rows.split_first().filter(|(_, b)| !b.is_empty()) else { return false };
    !first.iter().any(figure) && (0..first.len()).any(|c| body.iter().all(|r| figure(&r[c])))
}

/// The layout by the first rule that fits. `n` is the place of the slide, from 0.
fn layout_for(kinds: &[Kind], n: usize, lang: &str) -> String {
    if n == 0 {
        return "cover".into();
    }
    if kinds.is_empty() {
        return "section".into();
    }
    if kinds.iter().any(|k| matches!(k, Kind::Table { .. })) {
        return "table".into();
    }
    match kinds {
        [Kind::List { style, items }] => {
            let top: Vec<String> = items.iter().filter(|i| i.lv == 0).map(|i| plain(&i.runs)).collect();
            let pairs: Vec<(&str, &str)> = top.iter().filter_map(|t| rules::pair(t).map(|(a, b)| (t[..a].trim(), t[b..].trim()))).collect();
            let all = pairs.len() == top.len();
            let values: Vec<(f64, String)> = pairs.iter().filter_map(|(_, v)| rules::number(v, lang)).collect();
            if (2..=6).contains(&top.len()) && all && top.len() == items.len() && values.len() == top.len() && values.iter().all(|v| v.1 == values[0].1) {
                let rings = matches!(values[0].1.as_str(), "%" | "％") && values.len() <= 4 && values.iter().all(|v| v.0 >= 0.0);
                return if rings { "rings".into() } else { "chart".into() };
            }
            if top.len() > 1 && (style == "num" || top.iter().all(|t| rules::is_when(t))) {
                return "timeline".into();
            }
            if (2..=4).contains(&top.len()) && all && style == "dot" {
                return if (n + 1).is_multiple_of(2) { "boxes".into() } else { format!("cols{}", top.len()) };
            }
            "body".into()
        }
        [Kind::Text { runs, .. }] if quote(&plain(runs)).is_some() => "quote".into(),
        _ => "body".into(),
    }
}

/// One text in quotation marks, and who said it when that is on the next line after a dash.
fn quote(text: &str) -> Option<(String, String)> {
    let (first, by) = text.split_once('\n').unwrap_or((text, ""));
    let by = by.trim();
    if !by.is_empty() && (by.contains('\n') || !by.starts_with(['—', '–', '-'])) {
        return None;
    }
    Some((rules::quoted(first)?, by.trim_start_matches(['—', '–', '-']).trim().to_string()))
}

/// The item as a slide with every word it has, however long it is, laid out by `layout` or, when that is empty or does not fit, by the rules.
pub fn slide(text: &str, n: usize, layout: &str, lang: &str) -> Slide {
    let (title, body) = rules::title_of(text);
    let kinds = fit::fit(blocks(&body));
    let by_rule = layout_for(&kinds, n, lang);
    let mut s = Slide { title: runs(&title), layout: "free".into(), ..Slide::default() };
    if by_rule == "quote"
        && let [Kind::Text { runs: words, .. }] = &kinds[..]
        && let Some((words, by)) = quote(&plain(words))
    {
        s.push(Kind::Quote { runs: runs(&words), by: runs(&by) });
        s.layout = "quote".into();
    } else {
        for k in kinds {
            s.push(k);
        }
        // Tables stay tables: only what the layout is about changes.
        s.layout = if by_rule == "table" { "table".into() } else { "free".into() };
    }
    let wanted = if LAYOUTS.contains(&layout) && !["blank", "free"].contains(&layout) { layout } else { &by_rule };
    if forms::shift(&mut s, wanted, lang).is_err() && forms::shift(&mut s, &by_rule, lang).is_err() {
        s.layout = "body".into();
    }
    if s.layout == "cover" {
        for b in &mut s.blocks {
            if let Kind::Text { kind, .. } = &mut b.kind
                && kind == "body"
            {
                *kind = "large".into();
            }
        }
    }
    fit::sure(s)
}

/// Gives body slides and the cover a side for a picture, right and left in turn. `turn` counts them.
pub fn give_place(s: &mut Slide, turn: &mut usize) {
    if !["cover", "body"].contains(&s.layout.as_str()) {
        return;
    }
    let right = turn.is_multiple_of(2);
    *turn += 1;
    s.accent.at = if right { "right" } else { "left" }.into();
    if s.layout == "body" {
        s.layout = if right { "text_pic" } else { "pic_text" }.into();
    }
}

/// An item from what a model or a tool gives.
pub fn item_text(title: &str, points: &[String]) -> String {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = vec![title.trim_start_matches('#').trim().to_string()];
    for p in points.iter().filter(|p| !p.trim().is_empty()) {
        let line = p.trim_end();
        out.push(if rules::point(line).is_some() || rules::is_row(line) || !line.contains(char::is_alphanumeric) { line.to_string() } else {
            let level = line.len() - line.trim_start().len();
            format!("{}- {}", " ".repeat(level.min(6)), line.trim_start())
        });
    }
    out.join("\n").chars().take(rules::ITEM_MAX).collect()
}

/// Parts too long for one item go on in the next one, cut at the end of a line, a sentence or a word.
pub fn fit_items(parts: Vec<String>) -> Vec<String> {
    let mut out = vec![];
    for part in parts {
        let mut rest = part.as_str();
        while let Some((end, _)) = rest.char_indices().nth(rules::ITEM_MAX) {
            let head = &rest[..end];
            let cut = head.rfind('\n').or_else(|| head.rfind(['.', '。', '!', '?']).map(|n| n + head[n..].chars().next().map_or(1, char::len_utf8))).or_else(|| head.rfind(' '));
            let cut = cut.filter(|n| *n > 0).unwrap_or(end);
            out.push(head[..cut].trim_end().to_string());
            rest = rest[cut..].trim_start_matches([' ', '\n']);
        }
        out.push(rest.to_string());
    }
    out
}
