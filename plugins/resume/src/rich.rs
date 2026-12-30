//! One sentence with bold, italic, underline and links, kept as a small HTML: `<b> <i> <u> <a href="">` and nothing else.
use unicode_normalization::UnicodeNormalization;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub under: bool,
    pub href: Option<String>,
}

impl Span {
    pub fn plain(text: impl Into<String>) -> Self {
        Span { text: text.into(), ..Span::default() }
    }

    fn same_look(&self, o: &Span) -> bool {
        self.bold == o.bold && self.italic == o.italic && self.under == o.under && self.href == o.href
    }
}

/// `http`, `https` and `mailto` are links. Anything else is not.
pub fn link(url: &str) -> Option<String> {
    let url = url.trim();
    let low = url.to_ascii_lowercase();
    let ok = ["http://", "https://", "mailto:"].iter().any(|p| low.len() > p.len() && low.starts_with(p));
    (ok && !url.contains(char::is_whitespace)).then(|| url.to_string())
}

fn entity(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "nbsp" => Some(' '),
        _ => {
            let n = name.strip_prefix('#')?;
            let code = n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok())?;
            char::from_u32(code)
        }
    }
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.char_indices().take(10).find(|(_, c)| *c == ';').map(|(i, _)| i);
        match end.and_then(|e| Some((e, entity(&rest[1..e])?))) {
            Some((e, c)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Reads it leniently: unknown tags are dropped and their text stays, `<` that starts no tag is text.
pub fn parse(html: &str) -> Vec<Span> {
    let (mut b, mut i, mut u) = (0i32, 0i32, 0i32);
    let mut links: Vec<Option<String>> = vec![];
    let mut spans: Vec<Span> = vec![];
    let mut push = |text: &str, b: i32, i: i32, u: i32, links: &[Option<String>]| {
        let text: String = unescape(text).nfc().map(|c| if c.is_control() || c == '\u{a0}' { ' ' } else { c }).filter(|c| *c != '\u{200b}' && *c != '\u{feff}').collect();
        if text.is_empty() {
            return;
        }
        let span = Span { text, bold: b > 0, italic: i > 0, under: u > 0, href: links.iter().rev().flatten().next().cloned() };
        match spans.last_mut() {
            Some(last) if last.same_look(&span) => last.text.push_str(&span.text),
            _ => spans.push(span),
        }
    };
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        let tail = &rest[at + 1..];
        let named = tail.strip_prefix('/').unwrap_or(tail).starts_with(|c: char| c.is_ascii_alphabetic());
        let Some(end) = tail.find('>').filter(|_| named) else {
            push(&rest[..=at], b, i, u, &links);
            rest = tail;
            continue;
        };
        push(&rest[..at], b, i, u, &links);
        let tag = &tail[..end];
        rest = &tail[end + 1..];
        let closing = tag.starts_with('/');
        let name = tag.trim_start_matches('/').split([' ', '/', '\t', '\n']).next().unwrap_or_default().to_ascii_lowercase();
        let step = if closing { -1 } else { 1 };
        match name.as_str() {
            "b" | "strong" => b = (b + step).max(0),
            "i" | "em" => i = (i + step).max(0),
            "u" => u = (u + step).max(0),
            "a" if closing => {
                links.pop();
            }
            "a" => links.push(tag.split_once("href=").and_then(|(_, v)| {
                let quote = v.chars().next().filter(|c| matches!(c, '"' | '\''));
                let v = quote.map_or(v, |q| v[1..].split(q).next().unwrap_or_default());
                link(&unescape(v))
            })),
            "br" => push(" ", b, i, u, &links),
            _ => {}
        }
    }
    push(rest, b, i, u, &links);
    spans
}

pub fn write(spans: &[Span]) -> String {
    let mut out = String::new();
    for s in spans {
        let mut t = escape(&s.text);
        if s.under {
            t = format!("<u>{t}</u>");
        }
        if s.italic {
            t = format!("<i>{t}</i>");
        }
        if s.bold {
            t = format!("<b>{t}</b>");
        }
        if let Some(h) = &s.href {
            t = format!("<a href=\"{}\">{t}</a>", escape(h).replace('"', "&quot;"));
        }
        out.push_str(&t);
    }
    out
}

/// What is kept: only the known tags, one space between words, no space at the ends.
pub fn clean(html: &str) -> String {
    let mut spans = parse(html);
    let mut space = true;
    for s in &mut spans {
        let mut text = String::new();
        for c in s.text.chars() {
            if c.is_whitespace() {
                if !space {
                    text.push(' ');
                }
                space = true;
            } else {
                text.push(c);
                space = false;
            }
        }
        s.text = text;
    }
    while let Some(last) = spans.last_mut() {
        let cut = last.text.trim_end().len();
        last.text.truncate(cut);
        if !last.text.is_empty() {
            break;
        }
        spans.pop();
    }
    spans.retain(|s| !s.text.is_empty());
    write(&spans)
}

/// The words alone.
pub fn plain(html: &str) -> String {
    parse(html).into_iter().map(|s| s.text).collect()
}

/// Plain words made safe to keep as rich text.
pub fn from_plain(text: &str) -> String {
    clean(&escape(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_four_marks_and_drops_the_rest() {
        assert_eq!(clean("  <strong>Cut</strong> <font color=red>costs</font><br> by&nbsp;<em>5%</em> "), "<b>Cut</b> costs by <i>5%</i>");
        assert_eq!(clean("<a href=\"javascript:x\">a</a> <a href='https://example.com/?a=1&amp;b=2'>b</a>"), "a <a href=\"https://example.com/?a=1&amp;b=2\">b</a>");
        assert_eq!(clean("<script>x</script>"), "x");
        assert_eq!(clean("<b> </b>"), "");
    }

    #[test]
    fn keeps_what_only_looks_like_a_mark() {
        assert_eq!(plain("5 < 6 & R&D [__]"), "5 < 6 & R&D [__]");
        assert_eq!(from_plain("a <b> & c"), "a &lt;b&gt; &amp; c");
        assert_eq!(plain(&from_plain("a <b> & c")), "a <b> & c");
        assert_eq!(clean(&clean("1 &lt; 2 <u>x</u>")), clean("1 &lt; 2 <u>x</u>"));
    }

    #[test]
    fn joins_korean_letters_written_apart() {
        assert_eq!(plain("\u{1112}\u{1161}\u{11ab}"), "한");
    }
}
