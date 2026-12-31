//! Pages and pictures of addresses a person wrote. Nothing goes to this computer or the network it is in.
use crate::import::{Taken, cut, plain, tidy, within};
use plugin_kit::rpc::{Fault, Out, user};
use scraper::node::Element;
use scraper::{ElementRef, Html, Node};
use std::io::{self, Read};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

const PAGE_WAIT: Duration = Duration::from_secs(15);
const FILE_WAIT: Duration = Duration::from_secs(30);
const PAGE_MAX: u64 = 5 * 1024 * 1024;
const MOVES: u32 = 5;
const DEEP: usize = 250;
pub(crate) const AGENT: &str = "presentations-plugin/0.1";

/// Errors: `error.url_bad`, `error.url_private`, `error.url_late`, `error.url_gone`, `error.url_empty`, `error.url_type`.
pub fn page(url: &str) -> Out<Taken> {
    let url = address(url)?;
    let r = get(&url, PAGE_WAIT, "text/html,application/xhtml+xml,text/plain;q=0.8,*/*;q=0.5")?;
    let kind = r.header("content-type").unwrap_or_default().to_lowercase();
    let mut bytes = vec![];
    // What came before a page became too long is still worth reading.
    r.into_reader().take(PAGE_MAX).read_to_end(&mut bytes).map_err(|e| slow(&e))?;
    within(PAGE_WAIT, "error.url_late", &|| false, move |_| words(&bytes, &kind))
}

/// The bytes behind an address, at most `most` of them. More is `error.picture_size`.
pub fn bytes(url: &str, most: usize) -> Out<Vec<u8>> {
    let r = get(&address(url)?, FILE_WAIT, "image/jpeg,image/png,image/webp,image/gif,*/*;q=0.5")?;
    let mut bytes = vec![];
    r.into_reader().take(most as u64 + 1).read_to_end(&mut bytes).map_err(|e| slow(&e))?;
    if bytes.len() > most { Err(user("error.picture_size")) } else { Ok(bytes) }
}

/// An address as people write it: `https://` may be missing.
fn address(url: &str) -> Out<String> {
    let bad = || user("error.url_bad");
    let url = url.trim();
    let full = if url.contains("://") { url.to_string() } else { format!("https://{url}") };
    let mut u = url::Url::parse(&full).map_err(|_| bad())?;
    let named = match u.host() {
        Some(url::Host::Domain(d)) => d.contains('.') || d.eq_ignore_ascii_case("localhost"),
        Some(_) => true,
        None => false,
    };
    if !matches!(u.scheme(), "http" | "https") || !named || url.contains(char::is_whitespace) {
        return Err(bad());
    }
    u.set_fragment(None);
    Ok(u.into())
}

/// Whether anyone on the internet can be meant by this address.
fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, c, _] = v4.octets();
            !(matches!(a, 0 | 10 | 127 | 224..=255)
                || (a == 100 && (64..=127).contains(&b))
                || (a == 169 && b == 254)
                || (a == 172 && (16..=31).contains(&b))
                || (a == 192 && (b == 168 || (b == 0 && matches!(c, 0 | 2))))
                || (a == 198 && (matches!(b, 18 | 19) || (b == 51 && c == 100)))
                || (a == 203 && b == 0 && c == 113))
        }
        IpAddr::V6(v6) => {
            let s = v6.segments();
            let tail = |i: usize| public(IpAddr::V4(Ipv4Addr::from((u32::from(s[i]) << 16) | u32::from(s[i + 1]))));
            match s {
                // An older address inside a newer one: mapped, or translated by the network.
                [0, 0, 0, 0, 0, 0xffff, ..] | [0x64, 0xff9b, 0, 0, 0, 0, ..] => tail(6),
                [0x2002, ..] => tail(1),
                [0x2001, 0 | 0xdb8, ..] => false,
                _ => v6 != Ipv6Addr::UNSPECIFIED && s[0] & 0xe000 == 0x2000,
            }
        }
    }
}

/// Looks the name up for at most 5 seconds and keeps only the public places. Every move to another address comes here too.
fn places(netloc: &str, private: &AtomicBool) -> io::Result<Vec<SocketAddr>> {
    let (tx, rx) = mpsc::channel();
    let name = netloc.to_string();
    std::thread::spawn(move || tx.send(name.to_socket_addrs().map(|a| a.collect::<Vec<_>>())));
    let all = rx.recv_timeout(Duration::from_secs(5)).map_err(|_| io::Error::from(io::ErrorKind::TimedOut))??;
    let open: Vec<SocketAddr> = all.iter().filter(|a| public(a.ip())).copied().collect();
    if open.is_empty() && !all.is_empty() {
        private.store(true, Ordering::Relaxed);
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(open)
}

fn get(url: &str, wait: Duration, accept: &str) -> Out<ureq::Response> {
    let private = Arc::new(AtomicBool::new(false));
    let seen = private.clone();
    let agent = ureq::AgentBuilder::new()
        .timeout(wait)
        .timeout_connect(Duration::from_secs(8))
        // The first request counts too.
        .redirects(MOVES + 1)
        .user_agent(&format!("Mozilla/5.0 (compatible; {AGENT})"))
        .resolver(move |netloc: &str| places(netloc, &seen))
        .build();
    let ask = std::panic::AssertUnwindSafe(|| agent.get(url).set("Accept", accept).set("Accept-Language", "*").call().map_err(Box::new));
    // The client panics when a page sends it to an address without a host, such as `file:///`.
    let Ok(answer) = std::panic::catch_unwind(ask) else { return Err(user("error.url_gone")) };
    match answer {
        Ok(r) if r.status() < 300 => Ok(r),
        Err(_) if private.load(Ordering::Relaxed) => Err(user("error.url_private")),
        Err(e) => match *e {
            ureq::Error::Transport(t) => Err(match std::error::Error::source(&t).and_then(|s| s.downcast_ref::<io::Error>()) {
                Some(e) => slow(e),
                None if matches!(t.kind(), ureq::ErrorKind::InvalidUrl | ureq::ErrorKind::UnknownScheme) => user("error.url_bad"),
                None => user("error.url_gone"),
            }),
            ureq::Error::Status(..) => Err(user("error.url_gone")),
        },
        _ => Err(user("error.url_gone")),
    }
}

fn slow(e: &io::Error) -> Fault {
    user(if matches!(e.kind(), io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock) { "error.url_late" } else { "error.url_gone" })
}

/// The text of what came, by its `Content-Type`.
fn words(bytes: &[u8], kind: &str) -> Out<Taken> {
    let mime = kind.split(';').next().unwrap_or_default().trim();
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(512)]).trim_start_matches('\u{feff}').trim_start().to_lowercase();
    let markup = matches!(mime, "text/html" | "application/xhtml+xml") || mime.is_empty() && head.starts_with('<');
    if !markup && !matches!(mime, "text/plain" | "text/markdown") || bytes.starts_with(b"%PDF-") {
        return Err(user("error.url_type"));
    }
    let text = decode(bytes, kind, markup);
    let text = tidy(&if markup { article(&text) } else { text });
    let seen = text.chars().filter(|c| c.is_alphanumeric()).count();
    if seen < if markup { 60 } else { 1 } { Err(user("error.url_empty")) } else { Ok(cut(text)) }
}

/// The encoding: the mark at the start, then the answer's head, then the page's own word, then what fits.
fn decode(bytes: &[u8], kind: &str, markup: bool) -> String {
    let name = |text: &str| -> Option<&'static encoding_rs::Encoding> {
        let after = &text[text.find("charset")? + 7..];
        let label: String = after.trim_start().strip_prefix('=')?.trim_start().trim_start_matches(['"', '\'']).chars().take_while(|c| c.is_ascii_alphanumeric() || "-_:".contains(*c)).collect();
        encoding_rs::Encoding::for_label(label.as_bytes())
    };
    let own = || markup.then(|| name(&String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]).to_lowercase())).flatten();
    match encoding_rs::Encoding::for_bom(bytes).map(|(e, _)| e).or_else(|| name(kind)).or_else(own) {
        Some(e) => e.decode(bytes).0.into_owned(),
        None => plain(bytes).unwrap_or_else(|| String::from_utf8_lossy(bytes).into_owned()),
    }
}

fn hidden(e: &Element) -> bool {
    matches!(
        e.name(),
        "nav" | "footer" | "script" | "style" | "aside" | "noscript" | "template" | "svg" | "math" | "iframe" | "button" | "select" | "textarea" | "input" | "head" | "video" | "audio" | "canvas" | "dialog" | "link" | "meta" | "object"
    ) || e.attr("hidden").is_some()
        || e.attr("aria-hidden") == Some("true")
        || matches!(e.attr("role"), Some("navigation" | "complementary" | "contentinfo" | "search" | "dialog" | "menu"))
        || e.attr("style").is_some_and(|s| s.replace(' ', "").to_lowercase().contains("display:none"))
        || e.classes().any(|c| matches!(c, "mw-editsection" | "sr-only" | "visually-hidden" | "breadcrumb"))
}

/// The letters inside, and how many of them are links.
fn weigh(e: ElementRef) -> (usize, usize) {
    let (mut all, mut links) = (0, 0);
    let mut left = vec![(*e, false)];
    while let Some((n, linked)) = left.pop() {
        match n.value() {
            Node::Element(v) if hidden(v) => {}
            Node::Text(t) => {
                let n = t.chars().filter(|c| c.is_alphanumeric()).count();
                all += n;
                links += if linked { n } else { 0 };
            }
            v => {
                let linked = linked || v.as_element().is_some_and(|v| v.name() == "a");
                left.extend(n.children().map(|c| (c, linked)));
            }
        }
    }
    (all, links)
}
fn own(e: ElementRef) -> usize {
    let (all, links) = weigh(e);
    all - links
}

fn pick<'a>(doc: &'a Html, css: &str) -> Vec<ElementRef<'a>> {
    scraper::Selector::parse(css).map(|s| doc.select(&s).collect()).unwrap_or_default()
}
fn heaviest<'a>(doc: &'a Html, css: &str) -> Option<(ElementRef<'a>, usize)> {
    pick(doc, css).into_iter().take(200).map(|e| (e, own(e))).max_by_key(|(_, w)| *w)
}

/// The element that holds the article, and whether it was only guessed from where the most words are.
fn body(doc: &Html) -> Option<(ElementRef<'_>, bool)> {
    let whole = pick(doc, "body").first().copied()?;
    let all = own(whole);
    let main = heaviest(doc, "main, [role=main]").filter(|(_, w)| w * 4 > all);
    let least = main.map_or(all * 2 / 5, |(_, w)| w * 3 / 5);
    if let Some((e, _)) = heaviest(doc, "article").filter(|(_, w)| *w > 0 && *w >= least).or(main) {
        return Some((e, false));
    }
    let mut at = whole;
    for _ in 0..DEEP {
        match at.children().filter_map(ElementRef::wrap).filter(|c| !hidden(c.value())).find(|c| own(*c) * 10 > all * 6) {
            Some(c) if !matches!(c.value().name(), "p" | "table" | "ul" | "ol" | "pre") => at = c,
            _ => break,
        }
    }
    Some((at, true))
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The words of a page as headings, paragraphs, lists and tables.
fn article(html: &str) -> String {
    let doc = Html::parse_document(html);
    let Some((root, guessed)) = body(&doc) else { return String::new() };
    let mut w = Writer { guessed, ..Writer::default() };
    let line = |e: &ElementRef| one_line(e.text().collect::<String>().trim_end().trim_end_matches(['¶', '#']));
    let inside = pick(&doc, "h1").into_iter().filter(|h| h.ancestors().any(|a| a.id() == root.id())).map(|h| line(&h)).find(|t| !t.is_empty());
    let named = || pick(&doc, "meta[property='og:title']").first().and_then(|m| m.attr("content")).map(one_line).filter(|t| !t.is_empty());
    w.title = inside.or_else(named).or_else(|| pick(&doc, "title").first().map(line)).unwrap_or_default();
    if !w.title.is_empty() {
        w.out = format!("# {}\n\n", w.title);
    }
    let before = w.out.len();
    w.walk(root, 0);
    w.flush("\n\n");
    // A title alone is not an article.
    if w.out[before..].trim().is_empty() { String::new() } else { w.out }
}

#[derive(Default)]
struct Writer {
    out: String,
    title: String,
    /// The words of the paragraph that is being read.
    line: String,
    /// What stands before them: the mark of a list.
    mark: String,
    lists: usize,
    guessed: bool,
}

impl Writer {
    fn flush(&mut self, end: &str) {
        let line = std::mem::take(&mut self.line);
        let text = line.lines().map(one_line).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(if self.mark.is_empty() { "\n" } else { " " });
        if !text.is_empty() {
            self.out.push_str(&std::mem::take(&mut self.mark));
            self.out.push_str(&text);
            self.out.push_str(end);
        }
    }

    fn end(&self) -> &'static str {
        if self.lists > 0 { "\n" } else { "\n\n" }
    }

    fn walk(&mut self, e: ElementRef, deep: usize) {
        if deep > DEEP {
            return;
        }
        let mut number = e.attr("start").and_then(|s| s.parse::<i64>().ok()).unwrap_or(1);
        for n in e.children() {
            if let Node::Text(t) = n.value() {
                self.line.extend(t.chars().map(|c| if c.is_whitespace() { ' ' } else { c }));
            }
            let Some(c) = ElementRef::wrap(n) else { continue };
            let name = c.value().name();
            if hidden(c.value()) || self.guessed && (name == "header" || menu(c, 3, 3)) || menu(c, 10, 9) {
                continue;
            }
            match name {
                "br" => self.line.push('\n'),
                "sup" if c.text().next().is_some_and(|t| t.trim_start().starts_with('[')) => {}
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                    self.flush(self.end());
                    self.mark.clear();
                    let level = usize::from(name.as_bytes()[1] - b'0').clamp(2, 4);
                    self.walk(c, deep + 1);
                    let text = one_line(std::mem::take(&mut self.line).trim_end().trim_end_matches(['¶', '#']));
                    if !text.is_empty() && !(name == "h1" && text == self.title) {
                        self.out.push_str(&format!("\n{} {text}\n\n", "#".repeat(level)));
                    }
                }
                "ul" | "ol" => {
                    self.flush("\n");
                    self.lists += 1;
                    self.walk(c, deep + 1);
                    self.flush("\n");
                    self.lists -= 1;
                    if self.lists == 0 {
                        self.out.push('\n');
                    }
                }
                "li" => {
                    self.flush("\n");
                    let sign = if e.value().name() == "ol" { format!("{number}. ") } else { "- ".into() };
                    number += 1;
                    self.mark = "  ".repeat(self.lists.saturating_sub(1).min(8)) + &sign;
                    self.walk(c, deep + 1);
                    self.flush("\n");
                    self.mark.clear();
                }
                "pre" => {
                    self.flush(self.end());
                    self.out.push_str(c.text().collect::<String>().trim_matches('\n'));
                    self.out.push_str("\n\n");
                }
                "table" => {
                    self.flush(self.end());
                    match rows(c) {
                        Some(rows) => self.out.push_str(&format!("\n{rows}\n")),
                        None => self.walk(c, deep + 1),
                    }
                    self.flush("\n\n");
                }
                "rt" | "rp" | "img" => {}
                "address" | "article" | "blockquote" | "caption" | "center" | "dd" | "details" | "div" | "dl" | "dt" | "fieldset" | "figcaption" | "figure" | "form" | "header" | "hgroup" | "hr" | "legend" | "main" | "p"
                | "section" | "summary" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr" => {
                    self.flush(self.end());
                    self.walk(c, deep + 1);
                    self.flush(self.end());
                }
                _ => self.walk(c, deep + 1),
            }
        }
    }
}

/// A block of at least `most` links, with little else beside them, leads away from the page.
fn menu(e: ElementRef, most: usize, share: usize) -> bool {
    if !matches!(e.value().name(), "ul" | "ol" | "div" | "section" | "table" | "form") {
        return false;
    }
    let (all, links) = weigh(e);
    links * (share + 1) > all * share && e.descendants().filter_map(ElementRef::wrap).filter(|d| d.value().name() == "a").take(most).count() == most
}

/// The rows of a table of short words. `None` for one that only lays a page out.
fn rows(t: ElementRef) -> Option<String> {
    let mut out = String::new();
    let mut wide = 0;
    let within = |e: &ElementRef| e.ancestors().filter_map(ElementRef::wrap).find(|a| a.value().name() == "table").is_some_and(|a| a.id() == t.id());
    for r in t.descendants().filter_map(ElementRef::wrap).filter(|r| r.value().name() == "tr") {
        if !within(&r) {
            return None;
        }
        let mut cells = vec![];
        for c in r.children().filter_map(ElementRef::wrap).filter(|c| matches!(c.value().name(), "td" | "th")) {
            let mut w = Writer::default();
            w.walk(c, 0);
            w.flush(" ");
            let text = one_line(&w.out).replace('|', "｜");
            if text.chars().count() > 300 {
                return None;
            }
            cells.push(text);
        }
        wide = wide.max(cells.len());
        if cells.iter().any(|c| !c.is_empty()) {
            out.push_str(&format!("| {} |\n", cells.join(" | ")));
        }
    }
    (wide > 1).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn why<T: std::fmt::Debug>(r: Out<T>) -> String {
        r.unwrap_err().1
    }

    #[test]
    fn addresses_as_people_write_them() {
        assert_eq!(address(" example.com/a?b=1#c ").unwrap(), "https://example.com/a?b=1");
        assert_eq!(address("HTTP://example.com:8080").unwrap(), "http://example.com:8080/");
        assert_eq!(address("https://한국.kr/글").unwrap(), "https://xn--3e0b707e.kr/%EA%B8%80");
        for bad in ["", "hello", "two words.com", "ftp://example.com/a", "file:///etc/passwd", "javascript:alert(1)", "https://", "data://text/plain,x"] {
            assert_eq!(why(address(bad)), "error.url_bad", "{bad}");
        }
    }

    #[test]
    fn places_nobody_outside_can_reach_are_closed() {
        for ip in [
            "0.0.0.0", "10.1.2.3", "100.64.0.1", "100.127.255.255", "127.0.0.1", "169.254.169.254", "172.16.0.1", "172.31.9.9", "192.168.0.1", "192.0.0.1", "198.18.0.1", "224.0.0.1", "255.255.255.255", "::", "::1",
            "::ffff:127.0.0.1", "::ffff:10.0.0.1", "::127.0.0.1", "64:ff9b::7f00:1", "2002:7f00:1::", "2001:db8::1", "fe80::1", "fec0::1", "fc00::1", "fd12::1", "ff02::1",
        ] {
            assert!(!public(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["1.1.1.1", "100.63.0.1", "100.128.0.1", "172.32.0.1", "192.169.0.1", "2606:4700::1111", "::ffff:1.1.1.1", "64:ff9b::101:101"] {
            assert!(public(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn this_computer_is_never_asked() {
        for url in ["http://127.0.0.1:9/", "http://localhost:9/", "http://[::1]:9/", "http://2130706433:9/", "http://0x7f.1:9/", "http://[::ffff:127.0.0.1]:9/", "http://169.254.169.254/latest"] {
            assert_eq!(why(page(url)), "error.url_private", "{url}");
            assert_eq!(why(bytes(url, 10)), "error.url_private", "{url}");
        }
    }

    const LONG: &str = "이 글은 본문이라서 충분히 길어야 하고 그래서 같은 말을 조금 더 적어 둔다. 회의는 짧을수록 좋다는 이야기를 여러 번 되풀이해서 적어 두면 읽는 사람도 고개를 끄덕인다.";

    #[test]
    fn an_article_becomes_headings_paragraphs_lists_and_tables() {
        let html = format!(
            "<html><head><title>사이트 | 글</title><style>p{{}}</style></head><body><nav><a href=/>홈</a></nav><header>머리</header><main><aside>광고</aside><article><h1>좋은  회의</h1><p>{LONG}</p><p style='display: none'>숨음</p>
            <h2>준비</h2><ul><li>안건 <b>세</b> 개<ul><li>짧게</li></ul></li><li><p>시간</p></li></ul><ol start=3><li>셋</li></ol><p>한 줄<br>두 줄<sup>[1]</sup></p><table><tr><th>달</th><th>값</th></tr><tr><td>1월</td><td>3|4</td></tr></table><script>x()</script></article></main><footer>끝</footer></body></html>"
        );
        let want = format!("# 좋은 회의\n\n{LONG}\n\n## 준비\n\n- 안건 세 개\n  - 짧게\n- 시간\n\n3. 셋\n\n한 줄\n두 줄\n\n| 달 | 값 |\n| 1월 | 3｜4 |");
        assert_eq!(words(html.as_bytes(), "text/html; charset=utf-8").unwrap().text, want);
    }

    #[test]
    fn without_an_article_the_part_with_the_most_words_is_taken() {
        let html = format!("<title>제목</title><div id=top><a href=a>하나</a><a href=b>둘</a><a href=c>셋</a></div><div><div class=side><ul><li><a href=a>긴 이름의 다른 글</a><li><a href=b>또 다른 글</a><li><a href=c>세 번째 글</a></ul></div><div><p>{LONG}</p><p>{LONG}</p></div></div>");
        assert_eq!(words(html.as_bytes(), "text/html").unwrap().text, format!("# 제목\n\n{LONG}\n\n{LONG}"));
    }

    #[test]
    fn older_encodings_and_other_kinds() {
        let html = format!("<html><head><meta http-equiv=Content-Type content='text/html; charset=euc-kr'></head><body><article><p>{LONG}</p></article></body></html>");
        let old = encoding_rs::EUC_KR.encode(&html).0;
        assert_eq!(words(&old, "text/html").unwrap().text, LONG);
        assert_eq!(words(&encoding_rs::EUC_KR.encode("가나다").0, "text/plain; charset=EUC-KR").unwrap().text, "가나다");
        assert_eq!(why(words(b"%PDF-1.4", "application/pdf")), "error.url_type");
        assert_eq!(why(words(b"{}", "application/json")), "error.url_type");
        assert_eq!(why(words(b"<html><body><div id=app></div><script src=a.js></script></body></html>", "text/html")), "error.url_empty");
        assert_eq!(why(words(b"", "text/html")), "error.url_empty");
    }

    #[test]
    fn a_page_nested_without_end_does_not_end_the_program() {
        let html = format!("<body><article><p>{LONG}</p>{}x", "<div>".repeat(8000));
        assert!(words(html.as_bytes(), "text/html").unwrap().text.contains(LONG));
    }
}
