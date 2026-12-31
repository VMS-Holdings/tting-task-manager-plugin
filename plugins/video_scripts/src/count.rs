//! How long a script is, how its sections share the time, and which of its numbers nobody gave.
use similar::{Algorithm, DiffOp, capture_diff_slices_deadline};
use std::collections::HashSet;
use std::time::{Duration, Instant};
use unicode_segmentation::UnicodeSegmentation;

const DIFF_WAIT: Duration = Duration::from_secs(3);

fn by_letters(lang: &str) -> bool {
    lang.starts_with("ko") || lang.starts_with("ja") || lang.starts_with("zh")
}

pub fn unit(lang: &str) -> &'static str {
    if by_letters(lang) { "chars" } else { "words" }
}

pub fn per_minute(lang: &str) -> i64 {
    match lang {
        l if l.starts_with("zh") => 260,
        l if by_letters(l) => 350,
        _ => 160,
    }
}

/// The title of a heading line: one to six `#` and a space.
pub fn heading(line: &str) -> Option<&str> {
    let line = line.trim_start();
    let rest = line.trim_start_matches('#');
    ((1..=6).contains(&(line.len() - rest.len())) && rest.starts_with(char::is_whitespace)).then(|| rest.trim())
}

/// What a line is besides its words.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Marks {
    pub quote: bool,
    pub dot: bool,
    pub number: Option<u32>,
}

pub fn marks(line: &str) -> (Marks, &str) {
    let (mut found, mut rest) = (Marks::default(), line.trim());
    let after = |text: &'_ str, mark: char| text.strip_prefix(mark).filter(|r| r.is_empty() || r.starts_with(char::is_whitespace)).map(|r| text.len() - r.trim_start().len());
    while let Some(at) = after(rest, '>') {
        found.quote = true;
        rest = &rest[at..];
    }
    if let Some(at) = ['-', '*', '+'].into_iter().find_map(|m| after(rest, m)) {
        found.dot = true;
        return (found, &rest[at..]);
    }
    // Four digits are a year at the start of a sentence, not a place in a list.
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if (1..=3).contains(&digits)
        && let Some(at) = after(&rest[digits..], '.')
    {
        found.number = rest[..digits].parse().ok();
        rest = &rest[digits + at..];
    }
    (found, rest)
}

/// Pieces of one line with the `*` marks taken out: the text, bold, italic.
pub fn spans(line: &str) -> Vec<(String, bool, bool)> {
    let letters: Vec<char> = line.chars().collect();
    let mut gone = vec![false; letters.len()];
    let (mut bold, mut italic) = (vec![0i32; letters.len() + 1], vec![0i32; letters.len() + 1]);
    let mut open: Vec<(usize, usize)> = vec![];
    let mut at = 0;
    while at < letters.len() {
        if letters[at] != '*' {
            at += 1;
            continue;
        }
        let end = at + letters[at..].iter().take_while(|c| **c == '*').count();
        let (mut from, mut left) = (at, end - at);
        if at > 0 && !letters[at - 1].is_whitespace() {
            while left > 0
                && let Some((start, count)) = open.pop()
            {
                let used = left.min(count).min(2);
                let inner = start + count;
                gone[inner - used..inner].fill(true);
                gone[from..from + used].fill(true);
                let style = if used == 2 { &mut bold } else { &mut italic };
                style[inner] += 1;
                style[from] -= 1;
                if count > used {
                    open.push((start, count - used));
                }
                (from, left) = (from + used, left - used);
            }
        }
        if left > 0 && letters.get(end).is_some_and(|c| !c.is_whitespace()) {
            open.push((from, left));
        }
        at = end;
    }
    let mut out: Vec<(String, bool, bool)> = vec![];
    let (mut b, mut i) = (0, 0);
    for (at, c) in letters.into_iter().enumerate() {
        (b, i) = (b + bold[at], i + italic[at]);
        if gone[at] {
            continue;
        }
        match out.last_mut() {
            Some((text, was_bold, was_italic)) if (*was_bold, *was_italic) == (b > 0, i > 0) => text.push(c),
            _ => out.push((c.to_string(), b > 0, i > 0)),
        }
    }
    out
}

/// A line without its `[ … ]` directions. `[text](address)` is a link and stays.
fn undirected(line: &str) -> String {
    let bytes = line.as_bytes();
    let (mut open, mut cuts) = (vec![], vec![]);
    for (at, b) in bytes.iter().enumerate() {
        match b {
            b'[' => open.push(at),
            b']' => {
                if let Some(from) = open.pop()
                    && bytes.get(at + 1) != Some(&b'(')
                {
                    // An outer direction covers the ones inside it.
                    while cuts.last().is_some_and(|(inner, _)| *inner > from) {
                        cuts.pop();
                    }
                    cuts.push((from, at + 1));
                }
            }
            _ => {}
        }
    }
    let (mut out, mut from) = (String::new(), 0);
    for (start, end) in cuts {
        out.push_str(&line[from..start]);
        out.push(' ');
        from = end;
    }
    out + &line[from..]
}

fn spoken_line(line: &str) -> String {
    if heading(line).is_some() {
        return String::new();
    }
    let line = undirected(line);
    let text: String = spans(marks(&line).1).into_iter().map(|s| s.0).collect();
    // The spaces that hold "1 200" and "5 %" together in French stay.
    let breaks = |c: char| c.is_whitespace() && !matches!(c, '\u{a0}' | '\u{202f}');
    text.split(breaks).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

pub fn spoken(text: &str) -> String {
    text.lines().map(spoken_line).collect::<Vec<_>>().join("\n").trim().to_string()
}

pub fn count(text: &str, lang: &str) -> i64 {
    let text = spoken(text);
    let said = |piece: &&str| piece.chars().any(char::is_alphanumeric);
    // French puts a space before `?` and `:`, and a sign alone is not a word.
    let n = if by_letters(lang) { text.graphemes(true).filter(said).count() } else { text.split_whitespace().filter(said).count() };
    n as i64
}

pub fn seconds(count: i64, lang: &str) -> i64 {
    let per = per_minute(lang);
    (count.max(0).saturating_mul(60).saturating_add(per / 2)) / per
}

pub fn target(seconds: i64, lang: &str) -> i64 {
    seconds.max(0).saturating_mul(per_minute(lang)).saturating_add(30) / 60
}

pub fn rounded(seconds: i64) -> i64 {
    match seconds {
        ..=0 => 0,
        1..=2 => 5,
        _ => seconds.saturating_add(2) / 5 * 5,
    }
}

pub fn hms(seconds: i64) -> (i64, i64, i64) {
    let s = seconds.max(0);
    (s / 3600, s / 60 % 60, s % 60)
}

pub fn clock(seconds: i64) -> String {
    match hms(seconds) {
        (0, m, s) => format!("{m}:{s:02}"),
        (h, m, s) => format!("{h}:{m:02}:{s:02}"),
    }
}

pub fn split(total: i64, shares: &[i64]) -> Vec<i64> {
    let total = i128::from(total.max(0));
    let mut shares: Vec<i128> = shares.iter().map(|s| i128::from((*s).max(0))).collect();
    if shares.iter().sum::<i128>() == 0 {
        shares.fill(1);
    }
    let sum: i128 = shares.iter().sum();
    let mut out: Vec<i64> = shares.iter().map(|s| (total * s / sum) as i64).collect();
    let given: i64 = out.iter().sum();
    if let Some(last) = out.last_mut() {
        *last += total as i64 - given;
    }
    out
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Section {
    pub title: String,
    pub body: String,
}

/// The text cut at its headings. Without a heading all of it is one section, and an empty text has none.
pub fn sections(text: &str) -> Vec<Section> {
    let mut out: Vec<(Option<&str>, Vec<&str>)> = vec![(None, vec![])];
    for line in text.lines() {
        match heading(line) {
            Some(title) => out.push((Some(title), vec![])),
            None => out.last_mut().expect("starts with one").1.push(line),
        }
    }
    let made = out.into_iter().map(|(title, lines)| {
        let first = lines.iter().position(|l| !l.trim().is_empty()).unwrap_or(lines.len());
        (title, lines[first..].join("\n").trim_end().to_string())
    });
    made.filter(|(title, body)| title.is_some() || !body.is_empty()).map(|(title, body)| Section { title: title.unwrap_or_default().to_string(), body }).collect()
}

pub fn join(sections: &[Section]) -> String {
    let one = |(at, s): (usize, &Section)| {
        let head = if s.title.is_empty() && at == 0 { String::new() } else { format!("## {}\n", s.title) };
        (head + &s.body).trim_end_matches('\n').to_string()
    };
    sections.iter().enumerate().map(one).collect::<Vec<_>>().join("\n\n")
}

/// The shares of new sections: a kept title keeps its share, a renamed one takes the share of its place, an added one the average.
pub fn carry_shares(old: &[(String, i64)], new_titles: &[String]) -> Vec<i64> {
    let mut from: Vec<Option<usize>> = vec![None; new_titles.len()];
    let mut used = vec![false; old.len()];
    for (new, title) in new_titles.iter().enumerate() {
        if let Some(at) = (0..old.len()).find(|o| !used[*o] && old[*o].0.trim() == title.trim()) {
            used[at] = true;
            from[new] = Some(at);
        }
    }
    let mut take = |from: &mut Vec<Option<usize>>, new: usize, place: Option<usize>| {
        if let Some(at) = place.filter(|at| from[new].is_none() && used.get(*at) == Some(&false)) {
            used[at] = true;
            from[new] = Some(at);
        }
    };
    for new in 0..new_titles.len() {
        let place = if new == 0 { Some(0) } else { from[new - 1].map(|o| o + 1) };
        take(&mut from, new, place);
    }
    for new in (0..new_titles.len()).rev() {
        let place = if new + 1 == new_titles.len() { old.len().checked_sub(1) } else { from[new + 1].and_then(|o| o.checked_sub(1)) };
        take(&mut from, new, place);
    }
    let kept: Vec<i64> = from.iter().flatten().map(|o| old[*o].1.max(0)).collect();
    let average = if kept.is_empty() { 1 } else { (kept.iter().sum::<i64>() as f64 / kept.len() as f64).round() as i64 };
    from.into_iter().map(|o| o.map_or(average, |o| old[o].1.max(0))).collect()
}

/// How many times the usual views of the channel, when there are enough other videos to say so.
pub fn times(views: i64, others: &[i64]) -> Option<f64> {
    let mut others = others.to_vec();
    others.sort_unstable();
    let half = others.len() / 2;
    if others.len() < 4 {
        return None;
    }
    let middle = if others.len() % 2 == 1 { others[half] as f64 } else { (others[half - 1] as f64 + others[half] as f64) / 2.0 };
    (middle > 0.0).then(|| (views.max(0) as f64 / middle * 10.0).round() / 10.0)
}

pub fn strength(times: f64) -> &'static str {
    match times {
        t if t >= 5.0 => "very",
        t if t >= 2.0 => "strong",
        t if t >= 1.5 => "fair",
        _ => "weak",
    }
}

pub fn percent(done_steps: i64, sections_done: i64, sections: i64) -> i64 {
    let all = sections.max(1);
    let written = if sections > 0 { sections_done.clamp(0, sections) } else { 0 };
    ((done_steps.clamp(0, 8) * all + written) * 100 / (8 * all)).min(100)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Doubt {
    pub number: String,
    pub sentence: String,
}

const PERCENT: [&str; 8] = ["%", "％", "퍼센트", "パーセント", "percent", "por ciento", "por cento", "pour cent"];

/// Numbers of a text: as written, and as compared (no commas, `%` in one form).
fn numbers(text: &str) -> Vec<(String, String)> {
    let letters: Vec<(usize, char)> = text.char_indices().collect();
    let digit = |i: usize| letters.get(i).and_then(|(_, c)| if ('０'..='９').contains(c) { Some((b'0' + (*c as u32 - '０' as u32) as u8) as char) } else { c.is_ascii_digit().then_some(*c) });
    let place = |i: usize| letters.get(i).map_or(text.len(), |l| l.0);
    let (mut out, mut at) = (vec![], 0);
    while at < letters.len() {
        if digit(at).is_none() {
            at += 1;
            continue;
        }
        let (start, mut same) = (at, String::new());
        let mut dots: Vec<(usize, usize)> = vec![];
        loop {
            if let Some(d) = digit(at) {
                same.push(d);
                at += 1;
                continue;
            }
            let thousands = (1..=3).all(|n| digit(at + n).is_some()) && digit(at + 4).is_none();
            match letters.get(at).map(|l| l.1) {
                Some(',' | '，') if digit(at + 1).is_some() => {}
                // French writes thousands with a narrow space.
                Some('\u{a0}' | '\u{202f}') if thousands => {}
                Some('.' | '．') if digit(at + 1).is_some() => {
                    dots.push((at, same.len()));
                    same.push('.');
                }
                _ => break,
            }
            at += 1;
        }
        // Two points are a date or a version, so each part is a number of its own.
        if dots.len() > 1 {
            let mut from = (start, 0);
            for (end, end_same) in dots.into_iter().chain([(at, same.len())]) {
                out.push((text[place(from.0)..place(end)].to_string(), same[from.1..end_same].to_string()));
                from = (end + 1, end_same + 1);
            }
            continue;
        }
        let rest = &text[place(at)..];
        let near = rest.trim_start_matches([' ', '\u{a0}', '\u{202f}']);
        let sign = PERCENT.iter().find(|p| near.get(..p.len()).is_some_and(|n| n.eq_ignore_ascii_case(p)));
        let end = place(at) + sign.map_or(0, |p| rest.len() - near.len() + p.len());
        if sign.is_some() {
            same.push('%');
        }
        out.push((text[place(start)..end].to_string(), same));
    }
    out
}

pub fn doubts(text: &str, grounds: &str) -> Vec<Doubt> {
    let mut known: HashSet<String> = HashSet::new();
    for (_, same) in numbers(grounds) {
        known.insert(same.trim_end_matches('%').to_string());
        known.insert(same);
    }
    let mut out: Vec<Doubt> = vec![];
    let mut told = HashSet::new();
    for sentence in spoken(text).lines().flat_map(|l| l.unicode_sentences().map(str::trim).collect::<Vec<_>>()) {
        for (number, same) in numbers(sentence) {
            let worth = same.ends_with('%') || same.contains('.') || same.len() > 1;
            if worth && !known.contains(&same) && told.insert((same, sentence.to_string())) {
                out.push(Doubt { number, sentence: sentence.to_string() });
            }
        }
    }
    out
}

/// What was cut and added, word by word. A word or two left standing between changes is part of the change, so that text
/// without spaces does not come out as single letters.
pub fn compare(a: &str, b: &str) -> Vec<(&'static str, String)> {
    let (old, new): (Vec<&str>, Vec<&str>) = (a.split_word_bounds().collect(), b.split_word_bounds().collect());
    let ops = capture_diff_slices_deadline(Algorithm::Myers, &old, &new, Some(Instant::now() + DIFF_WAIT));
    let last = ops.len().saturating_sub(1);
    let mut out: Vec<(&'static str, String)> = vec![];
    let (mut cut, mut add) = (String::new(), String::new());
    for (at, op) in ops.iter().enumerate() {
        let (was, is) = (old[op.old_range()].concat(), new[op.new_range()].concat());
        let small = at > 0 && at < last && !is.contains('\n') && is.chars().filter(|c| c.is_alphanumeric()).count() <= 2;
        if matches!(op, DiffOp::Equal { .. }) && !small {
            flush(&mut out, &mut cut, &mut add);
            out.push(("same", is));
        } else {
            cut += &was;
            add += &is;
        }
    }
    flush(&mut out, &mut cut, &mut add);
    out
}

fn flush(out: &mut Vec<(&'static str, String)>, cut: &mut String, add: &mut String) {
    for (kind, text) in [("cut", cut), ("add", add)] {
        if !text.is_empty() {
            out.push((kind, std::mem::take(text)));
        }
    }
}

pub fn same_title(a: &str, b: &str) -> bool {
    let plain = |t: &str| t.unicode_words().collect::<String>().to_lowercase();
    match (plain(a), plain(b)) {
        (a_plain, b_plain) if a_plain.is_empty() && b_plain.is_empty() => a.trim() == b.trim(),
        (a, b) => a == b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENGLISH: &str = "## Hook\nYour plant is not thirsty. It is drowning.\n[B-ROLL: soggy soil]\n## Signs of root rot\nPull it out and look at the roots.";
    const KOREAN: &str = "## 여는 말\n몬스테라가 시드는 건 물이 모자라서가 아니에요.\n[화면: 젖은 흙]\n**지금** 화분을 들어 보세요.";

    #[test]
    fn counts_what_is_read_aloud() {
        assert_eq!((count(ENGLISH, "en"), count(KOREAN, "ko")), (16, 30));
        assert_eq!((count("", "ko"), count("## 여는 말\n[화면]\n", "ko"), count("## A\n[b]", "en")), (0, 0, 0));
        assert_eq!(count("#1 이유는", "ko"), 4);
        assert_eq!((count("Quoi ? Oui : c'est 7 !", "fr"), count("eggs — & 3 * 4", "en"), count("? !", "fr")), (4, 3, 0));
        assert_eq!(count("####### a", "en"), 1);
        assert_eq!(count("[열린 말", "ko"), 3);
        assert_eq!(count("我们，2次！", "zh-Hans"), 4);
        assert_eq!(count("\u{1112}\u{1161}\u{11ab}글", "ko"), 2);
        assert_eq!((unit("ja"), unit("zh-Hans"), unit("pt-BR"), unit("hi")), ("chars", "chars", "words", "words"));
    }

    #[test]
    fn leaves_only_words() {
        assert_eq!(spoken("## 제목\n가 [화면: 나] 다\n\n> **라** *마*\n- 바\n1. 사\n2026. 아"), "가 다\n\n라 마\n바\n사\n2026. 아");
        assert_eq!(spoken("[글](https://a.b) [자막 [작게] 끝] 가 [[나] 다"), "[글](https://a.b) 가 [ 다");
        assert_eq!(spoken("3 * 4 는 12, **열린 말"), "3 * 4 는 12, **열린 말");
        assert_eq!(spoken("***둘 다***와 **\"말\"**은"), "둘 다와 \"말\"은");
        assert_eq!(spoken(&"[".repeat(100_000)).len(), 100_000);
        assert_eq!(spans("a **b *c***d"), [("a ".into(), false, false), ("b ".into(), true, false), ("c".into(), true, true), ("d".into(), false, false)]);
    }

    #[test]
    fn time_follows_the_language() {
        assert_eq!((seconds(16, "en"), seconds(30, "ko"), seconds(2310, "ko"), seconds(0, "ko"), seconds(-1, "en")), (6, 5, 396, 0, 0));
        assert_eq!((target(960, "en"), target(480, "ko"), target(480, "ja"), target(480, "zh-Hans"), target(0, "en")), (2560, 2800, 2800, 2080, 0));
        assert_eq!([0, -3, 1, 2, 3, 6, 7, 8, 40, 58, 396, 3600].map(rounded), [0, 0, 5, 5, 5, 5, 5, 10, 40, 60, 395, 3600]);
        assert_eq!((hms(395), hms(3725), hms(-1)), ((0, 6, 35), (1, 2, 5), (0, 0, 0)));
        assert_eq!((clock(18), clock(60), clock(3725)), ("0:18".into(), "1:00".into(), "1:02:05".into()));
    }

    #[test]
    fn shares_add_up_to_the_whole() {
        assert_eq!(split(2800, &[8, 24, 24, 24, 12, 8]), [224, 672, 672, 672, 336, 224]);
        assert_eq!((split(100, &[0, 0, 0]), split(100, &[-5, 1, 1]), split(100, &[]), split(0, &[1, 2])), (vec![33, 33, 34], vec![0, 50, 50], vec![], vec![0, 0]));
    }

    #[test]
    fn sections_and_text_turn_into_each_other() {
        let text = "앞 글\n\n## 하나\n- 가\n  - 나\n\n## 둘\n\n## 셋\n끝";
        let cut = sections(text);
        assert_eq!(cut.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), ["", "하나", "둘", "셋"]);
        assert_eq!(cut[1].body, "- 가\n  - 나");
        assert_eq!(join(&cut), text);
        assert_eq!(sections(&join(&cut)), cut);
        assert_eq!((sections(" \n"), sections("소제목 없음").len(), join(&[])), (vec![], 1, String::new()));
        let unnamed = sections("## 가\n\n## \n나");
        assert_eq!(sections(&join(&unnamed)), unnamed);
    }

    #[test]
    fn shares_follow_their_sections() {
        let old: Vec<(String, i64)> = [("가", 10), ("나", 30), ("다", 20)].map(|(t, s)| (t.to_string(), s)).into();
        let carry = |new: &[&str]| carry_shares(&old, &new.iter().map(|t| t.to_string()).collect::<Vec<_>>());
        assert_eq!(carry(&["가", "나", "다"]), [10, 30, 20]);
        assert_eq!(carry(&["가", "새 이름", "다"]), [10, 30, 20]);
        assert_eq!(carry(&["라", "마", "바"]), [10, 30, 20]);
        assert_eq!(carry(&["새 절", "가", "나", "다"]), [20, 10, 30, 20]);
        assert_eq!(carry(&["가", "나", "새 절", "다"]), [10, 30, 20, 20]);
        assert_eq!(carry(&["다", "가"]), [20, 10]);
        assert_eq!(carry(&["가", "나", "다", "새 절"]), [10, 30, 20, 20]);
        assert_eq!((carry(&[]), carry_shares(&[], &["가".into(), "나".into()])), (vec![], vec![1, 1]));
    }

    #[test]
    fn times_need_enough_other_videos() {
        assert_eq!(times(74_000, &[9_000, 10_000, 10_000, 50_000]), Some(7.4));
        assert_eq!(times(30, &[10, 20, 40, 50, 30]), Some(1.0));
        assert_eq!((times(5, &[1, 2, 3]), times(5, &[0, 0, 0, 9]), times(0, &[1, 1, 1, 1])), (None, None, Some(0.0)));
        assert_eq!([7.4, 5.0, 4.9, 2.0, 1.5, 1.4, 0.0].map(strength), ["very", "very", "strong", "strong", "fair", "weak", "weak"]);
    }

    #[test]
    fn percent_is_cut_not_rounded() {
        assert_eq!((percent(4, 3, 6), percent(4, 0, 0), percent(0, 0, 5), percent(8, 0, 0), percent(4, 9, 6)), (56, 50, 0, 100, 62));
    }

    #[test]
    fn doubts_are_numbers_nobody_gave() {
        let found = |text: &str, grounds: &str| doubts(text, grounds).into_iter().map(|d| d.number).collect::<Vec<_>>();
        assert_eq!(doubts("1200명이 봤어요. 그중 37%가 웃었어요.", "모두 1,200"), [Doubt { number: "37%".into(), sentence: "그중 37%가 웃었어요.".into() }]);
        assert_eq!(found("## 10가지\n[화면 20초]\n3번, 4.5점, 5 %, 12,000원", ""), ["4.5", "5 %", "12,000"]);
        assert_eq!(found("12. 달걀 １５개", ""), ["１５"]);
        assert_eq!(found("2026.12.31 에", "2026-12-31"), Vec::<String>::new());
        assert_eq!(found("37 percent, 40퍼센트", "37% 40%"), Vec::<String>::new());
        assert_eq!(found("37% de 1\u{202f}200", "37명, 1200"), ["37%"]);
        assert_eq!(found("50개. 50개 그리고 50개.", ""), ["50", "50"]);
    }

    #[test]
    fn compares_words_not_letters() {
        let parts = compare("오늘은 달걀을 삶아요. 끝.", "오늘은 감자를 삶아요. 끝.");
        assert_eq!(parts, [("same", "오늘은 ".into()), ("cut", "달걀을".into()), ("add", "감자를".into()), ("same", " 삶아요. 끝.".into())]);
        assert_eq!((compare("가", "가"), compare("", "가"), compare("가", ""), compare("", "")), (vec![("same", "가".into())], vec![("add", "가".into())], vec![("cut", "가".into())], vec![]));
        for (a, b) in [("今天我们来做一个简单的实验，看看鸡蛋。", "今天大家一起试一个有趣的实验，看看土豆。"), ("今日は卵を一分ずつ茹でてみました。", "今日はじゃがいもを三分ずつ焼いてみました。"), ("a b c d", "a x c y")] {
            let parts = compare(a, b);
            let side = |skip: &str| parts.iter().filter(|p| p.0 != skip).map(|p| p.1.as_str()).collect::<String>();
            assert_eq!((side("add"), side("cut")), (a.to_string(), b.to_string()));
            assert!(parts.len() <= 8, "{parts:?}");
        }
    }

    #[test]
    fn long_texts_are_compared_in_time() {
        let text = |seed: u64| (0..100_000u64).map(|n| char::from_u32(0x4e00 + (n.wrapping_mul(seed) % 7919) as u32).unwrap()).collect::<String>();
        let begun = Instant::now();
        assert!(!compare(&text(7), &text(13)).is_empty());
        assert!(begun.elapsed() < DIFF_WAIT * 4);
    }

    #[test]
    fn titles_are_the_same_without_signs() {
        assert!(same_title("왜, 달걀은 7분일까?", "왜 달걀은 7분 일까"));
        assert!(same_title("Why EGGS?", "why eggs"));
        assert!(!same_title("달걀 6분", "달걀 7분") && !same_title("?!", "…"));
    }
}
