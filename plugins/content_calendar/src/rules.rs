//! What each service allows: how letters are counted, what must be there, and how a long text is cut.
use chrono::NaiveDate;
use serde_json::{Map, Value};
use std::sync::OnceLock;
use unicode_segmentation::UnicodeSegmentation;

pub const PARTS_MOST: usize = 25;
const LINK_WEIGHT: usize = 23;

pub fn services() -> &'static Value {
    static ALL: OnceLock<Value> = OnceLock::new();
    ALL.get_or_init(|| serde_json::from_str(include_str!("services.json")).unwrap_or_default())
}

pub fn service(id: &str) -> &'static Value {
    services().as_array().into_iter().flatten().find(|s| s["id"] == id).unwrap_or(&Value::Null)
}

pub fn limit(service: &Value) -> usize {
    service["limit"].as_u64().unwrap_or(u64::MAX) as usize
}

/// The asked kind when the service has it, else its first one, else nothing.
pub fn kind<'a>(service: &'a Value, asked: &str) -> &'a Value {
    let kinds = service["kinds"].as_array();
    kinds.and_then(|k| k.iter().find(|k| k["id"] == asked).or(k.first())).unwrap_or(&Value::Null)
}

fn is_link(text: &str) -> bool {
    let after = |start: &str| text.get(..start.len()).filter(|t| t.eq_ignore_ascii_case(start)).and_then(|_| text[start.len()..].chars().next());
    after("https://").or_else(|| after("http://")).is_some_and(|c| !c.is_whitespace())
}

/// Where links are, as byte ranges. A link ends at a blank.
pub fn links(text: &str) -> Vec<(usize, usize)> {
    let mut found = vec![];
    let mut from = 0;
    while let Some(at) = text[from..].char_indices().map(|(i, _)| from + i).find(|i| is_link(&text[*i..])) {
        let end = text[at..].find(char::is_whitespace).map_or(text.len(), |n| at + n);
        found.push((at, end));
        from = end;
    }
    found
}

fn is_emoji(g: &str) -> bool {
    let marks = |c: char| matches!(c as u32, 0xA9 | 0xAE | 0xFE0F | 0x20E3 | 0x1F3FB..=0x1F3FF | 0x1F1E6..=0x1F1FF);
    g.chars().any(marks) || (g.contains('\u{200D}') && g.chars().any(|c| matches!(c as u32, 0x2100..=0x2BFF | 0x1F000..=0x1FAFF)))
}

/// Letters written in pieces weigh as the one letter they make.
fn weight(before: Option<char>, c: char) -> usize {
    match c as u32 {
        0x1160..=0x11FF if before.is_some_and(|b| matches!(b as u32, 0x1100..=0x11FF)) => 0,
        0x300..=0x36F if before.is_some_and(char::is_alphabetic) => 0,
        0x3099 | 0x309A if before.is_some() => 0,
        0..=0x10FF | 0x2000..=0x200D | 0x2010..=0x201F | 0x2032..=0x2037 => 1,
        _ => 2,
    }
}

fn weighted(text: &str) -> usize {
    let one = |g: &str| g.chars().scan(None, |before, c| Some(weight(before.replace(c), c))).sum::<usize>();
    text.graphemes(true).map(|g| if is_emoji(g) { 2 } else { one(g) }).sum()
}

/// Letters as the service counts them.
pub fn count(service: &Value, text: &str) -> usize {
    if service["count"] != "weighted" {
        return text.graphemes(true).count();
    }
    let (mut n, mut from) = (0, 0);
    for (a, b) in links(text) {
        n += weighted(&text[from..a]) + LINK_WEIGHT;
        from = b;
    }
    n + weighted(&text[from..])
}

/// Hashtags as byte ranges. `#1` is a number, not a tag.
pub fn hashtags(text: &str) -> Vec<(usize, usize)> {
    let mut found = vec![];
    for (at, _) in text.match_indices('#') {
        let rest = &text[at + 1..];
        let len = rest.find(|c: char| !(c.is_alphanumeric() || c == '_' || is_mark(c))).unwrap_or(rest.len());
        if rest[..len].chars().any(|c| !c.is_numeric()) {
            found.push((at, at + 1 + len));
        }
    }
    found
}

/// Accents that follow their letter: decomposed Hangul is alphabetic already, Latin and Indic marks are not.
fn is_mark(c: char) -> bool {
    matches!(c as u32, 0x300..=0x36F | 0x483..=0x487 | 0x591..=0x5BD | 0x610..=0x61A | 0x64B..=0x65F | 0x93C | 0x94D | 0x3099 | 0x309A | 0xE31..=0xE4E | 0xFE0F)
}

pub fn is_address(text: &str) -> bool {
    let text = text.trim();
    !text.contains(char::is_whitespace) && url::Url::parse(text).is_ok_and(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some_and(|h| !h.is_empty()))
}

/// The parts of a post as one text.
pub fn whole(parts: &[String]) -> String {
    parts.join("\n\n")
}

/// Whether the service has this box for the kind.
pub fn has_field(service: &Value, kind_id: &str, id: &str) -> bool {
    let field = service["extra"].as_array().into_iter().flatten().find(|f| f["id"] == id);
    field.is_some_and(|f| f["kinds"].as_array().is_none_or(|k| k.contains(&kind(service, kind_id)["id"])))
}

/// Why this cannot go on the schedule: `(problem.<key>, number)`. `files` are the kinds of the attached files, in order.
pub fn problems(service: &Value, kind_id: &str, parts: &[String], extra: &Map<String, Value>, files: &[&str]) -> Vec<(String, usize)> {
    let mut found: Vec<(String, usize)> = vec![];
    let mut add = |key: &str, n: usize| found.push((key.into(), n));
    let kind = kind(service, kind_id);
    let of = |key: &str| if kind[key].is_null() { &service[key] } else { &kind[key] };
    if parts.iter().all(|p| p.trim().is_empty()) && files.is_empty() {
        add("empty", 0);
    }
    let used = &files[..files.len().min(of("files").as_u64().unwrap_or(10) as usize)];
    match of("need").as_str() {
        Some("video") if !used.contains(&"video") => add("video", 0),
        Some("media") if used.is_empty() => add("media", 0),
        _ => {}
    }
    let thread = service["thread"] == true;
    let texts = if thread { parts.to_vec() } else { vec![whole(parts)] };
    if texts.len() > PARTS_MOST {
        add("parts", 0);
    }
    if let Some(n) = texts.iter().map(|p| count(service, p)).max().and_then(|n| n.checked_sub(limit(service))).filter(|n| *n > 0) {
        add("too_long", n);
    }
    let over = |text: &str, most: &Value| most.as_u64().and_then(|m| hashtags(text).len().checked_sub(m as usize)).filter(|n| *n > 0);
    if let Some(n) = over(&whole(parts), &service["tags"]) {
        add("tags", n);
    }
    let text = |id: &str| extra.get(id).and_then(Value::as_str).unwrap_or_default().trim();
    for field in service["extra"].as_array().into_iter().flatten() {
        let id = field["id"].as_str().unwrap_or_default();
        if field["kinds"].as_array().is_some_and(|k| !k.contains(&kind["id"])) {
            continue;
        }
        let value = text(id);
        let unless = field["unless"].as_object();
        let must = kind["need_extra"].as_array().is_some_and(|n| n.iter().any(|x| x == id))
            || unless.is_some_and(|u| !u.iter().any(|(k, v)| v.as_array().is_some_and(|v| v.iter().any(|x| x == text(k)))));
        if value.is_empty() {
            if must {
                add(id, 0);
            }
            continue;
        }
        if field["max"].as_u64().is_some_and(|m| value.graphemes(true).count() > m as usize) {
            add(if id == "comment" { "comment" } else { "field" }, 0);
        }
        if let Some(n) = over(value, &field["tags"]) {
            add("comment_tags", n);
        }
        if field["type"] == "url" && !is_address(value) {
            add("url", 0);
        }
        if field["type"] == "date" && NaiveDate::parse_from_str(value, "%Y-%m-%d").is_err() {
            add(id, 0);
        }
    }
    let day = |id: &str| NaiveDate::parse_from_str(text(id), "%Y-%m-%d").ok();
    if kind["need_extra"].as_array().is_some_and(|n| n.iter().any(|x| x == "end")) && day("end").zip(day("start")).is_some_and(|(e, s)| e < s) {
        add("dates", 0);
    }
    found
}

/// The longest beginning within `most` that ends where a paragraph, a sentence or a word ends, in that order.
fn cut(service: &Value, text: &str, most: usize) -> usize {
    let mut fits = 0;
    let in_link = |at: usize| links(text).iter().any(|(a, b)| at > *a && at < *b);
    let ends: Vec<usize> = text.grapheme_indices(true).map(|(i, g)| i + g.len()).collect();
    // Counting grows with the text, so the last end that fits can be searched for.
    let (mut lo, mut hi) = (0, ends.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if count(service, &text[..ends[mid - 1]]) <= most { lo = mid } else { hi = mid - 1 }
    }
    if lo > 0 {
        fits = ends[lo - 1];
    }
    if fits == text.len() {
        return fits;
    }
    let head = &text[..fits];
    let half = fits / 3;
    let after = |marks: &[&str]| marks.iter().filter_map(|m| head.rfind(m).map(|i| i + m.len())).filter(|i| *i > half && !in_link(*i)).max();
    let sentence = || {
        let ends = head.char_indices().filter(|(i, c)| {
            let next = text[i + c.len_utf8()..].chars().next();
            matches!(c, '。' | '！' | '？' | '\n') || (matches!(c, '.' | '!' | '?' | '…') && next.is_none_or(char::is_whitespace))
        });
        ends.map(|(i, c)| i + c.len_utf8()).filter(|i| *i > half && !in_link(*i)).max()
    };
    let word = || head.char_indices().filter(|(i, c)| c.is_whitespace() && *i > 0).map(|(i, c)| i + c.len_utf8()).max();
    after(&["\n\n"]).or_else(sentence).or_else(word).unwrap_or(fits)
}

/// A long text as parts of a thread. What does not fit in the last allowed part stays there.
pub fn split(service: &Value, text: &str) -> Vec<String> {
    let mut parts = vec![];
    let mut rest = text.trim();
    while !rest.is_empty() {
        let at = if parts.len() + 1 == PARTS_MOST { rest.len() } else { cut(service, rest, limit(service)) };
        if at == 0 {
            parts.push(rest.into());
            break;
        }
        parts.push(rest[..at].trim_end().into());
        rest = rest[at..].trim_start();
    }
    if parts.is_empty() { vec![String::new()] } else { parts }
}

/// The beginning of a text that fits the service.
pub fn shorten(service: &Value, text: &str) -> String {
    text[..cut(service, text, limit(service))].trim_end().into()
}

/// The text with only its first `most` hashtags.
pub fn first_hashtags(text: &str, most: usize) -> String {
    let mut out = String::new();
    let mut from = 0;
    for (a, b) in hashtags(text).into_iter().skip(most) {
        out += text[from..a].trim_end_matches(' ');
        from = b;
    }
    out += &text[from..];
    out.trim_end().into()
}
