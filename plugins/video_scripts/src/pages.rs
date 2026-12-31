//! The words of a web page, and the first paragraphs of an encyclopedia.
use crate::files;
use crate::net::{self, Reach};
use plugin_kit::rpc::{Out, user};
use plugin_kit::serde_json::{self, Value};
use scraper::node::Element;
use scraper::{ElementRef, Html, Node, Selector};
use std::collections::HashMap;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Page {
    pub title: String,
    pub text: String,
}

const SKIPPED: [&str; 19] = ["script", "style", "noscript", "template", "nav", "footer", "aside", "form", "button", "select", "svg", "iframe", "canvas", "video", "audio", "object", "dialog", "head", "textarea"];
const SKIPPED_ROLES: [&str; 7] = ["navigation", "banner", "contentinfo", "complementary", "search", "menu", "dialog"];
const SKIPPED_NAMES: [&str; 20] = ["mw-editsection", "noprint", "references", "nav", "gnb", "lnb", "menu", "footer", "sidebar", "breadcrumb", "breadcrumbs", "comments", "related", "share", "sns", "ads", "advertisement", "popup", "cookie", "toc"];
const BLOCKS: [&str; 27] = ["p", "div", "section", "article", "main", "header", "ul", "ol", "li", "h1", "h2", "h3", "h4", "h5", "h6", "blockquote", "pre", "table", "tr", "figure", "figcaption", "dl", "dt", "dd", "hr", "details", "summary"];
const APART: [&str; 14] = ["p", "ul", "ol", "h1", "h2", "h3", "h4", "h5", "h6", "blockquote", "pre", "table", "figure", "dl"];
/// Fewer letters than this without `article` or `main` are a menu or a notice, not a text.
const FEWEST: usize = 80;
const FEWEST_TOLD: usize = 10;
/// A page nested on purpose can keep the parser busy for minutes.
const PARSE_WAIT: Duration = Duration::from_secs(20);

fn skipped(e: &Element, own_header: bool) -> bool {
    let name = |n: &str| SKIPPED_NAMES.iter().any(|s| n.eq_ignore_ascii_case(s));
    SKIPPED.contains(&e.name())
        || (!own_header && e.name() == "header")
        || e.attr("hidden").is_some()
        || e.attr("aria-hidden") == Some("true")
        || e.attr("role").is_some_and(|r| SKIPPED_ROLES.contains(&r))
        || e.id().is_some_and(name)
        || (e.name() != "body" && e.classes().any(name))
}

/// Visits what is under an element and is not skipped, when it opens and when it closes. Not a function that calls itself,
/// because a page may be tens of thousands of elements deep.
fn walk<'a>(root: ElementRef<'a>, own_header: bool, mut see: impl FnMut(ElementRef<'a>, Option<&'a str>, bool)) {
    let (mut node, mut opening) = (*root, true);
    loop {
        let mut inside = None;
        if let Some(e) = ElementRef::wrap(node) {
            if !opening || node == *root || !skipped(e.value(), own_header) {
                see(e, None, opening);
                inside = node.first_child().filter(|_| opening);
                if opening && inside.is_none() {
                    see(e, None, false);
                }
            }
        } else if let (Node::Text(text), Some(holder)) = (node.value(), node.parent().and_then(ElementRef::wrap)) {
            see(holder, Some(text), true);
        }
        if let Some(child) = inside {
            (node, opening) = (child, true);
            continue;
        }
        if node == *root {
            return;
        }
        match (node.next_sibling(), node.parent()) {
            (Some(next), _) => (node, opening) = (next, true),
            (None, Some(up)) => (node, opening) = (up, false),
            (None, None) => return,
        }
    }
}

fn end_line(out: &mut String, lines: usize) {
    out.truncate(out.trim_end_matches([' ', '\t']).len());
    let have = out.len() - out.trim_end_matches('\n').len();
    if !out.is_empty() {
        out.extend(std::iter::repeat_n('\n', lines.saturating_sub(have)));
    }
}

/// The words under an element: a line for each block, an empty line around paragraphs.
fn words(root: ElementRef, own_header: bool) -> String {
    let (mut out, mut kept) = (String::new(), 0usize);
    walk(root, own_header, |e, text, opening| {
        let name = e.value().name();
        if let Some(text) = text {
            if kept > 0 {
                out.push_str(text);
                return;
            }
            for (at, word) in text.split(char::is_whitespace).enumerate() {
                if at > 0 && !out.is_empty() && !out.ends_with([' ', '\n', '\t']) {
                    out.push(' ');
                }
                out.push_str(word);
            }
            return;
        }
        if name == "pre" {
            kept = if opening { kept + 1 } else { kept.saturating_sub(1) };
        }
        if name == "br" && opening {
            out.push('\n');
        } else if BLOCKS.contains(&name) {
            // The first block of a list line stays on the line of its mark.
            if !(opening && out.ends_with("- ")) {
                end_line(&mut out, if APART.contains(&name) { 2 } else { 1 });
            }
            if opening && name == "li" {
                out.push_str("- ");
            }
        } else if matches!(name, "td" | "th") && !opening {
            out.push('\t');
        }
    });
    let lines: Vec<&str> = out.lines().filter(|l| l.trim() != "-").collect();
    files::tidy(&lines.join("\n"))
}

fn select<'a>(page: &'a Html, css: &str) -> Vec<ElementRef<'a>> {
    page.select(&Selector::parse(css).expect("a fixed selector")).collect()
}

/// The element whose own paragraphs hold the most words, for pages that do not say where their text is.
fn densest(page: &Html) -> Option<ElementRef<'_>> {
    let body = *select(page, "body").first()?;
    let (mut order, mut held) = (vec![], HashMap::new());
    // The blocks that are open now, with the letters right in them, and how many links are open.
    let (mut open, mut links): (Vec<(ElementRef, usize)>, usize) = (vec![], 0);
    walk(body, false, |e, text, opening| {
        let name = e.value().name();
        if let Some(text) = text {
            if let Some(top) = open.last_mut().filter(|_| links == 0) {
                top.1 += text.trim().chars().count();
            }
        } else if name == "a" {
            links = if opening { links + 1 } else { links.saturating_sub(1) };
        } else if BLOCKS.contains(&name) || matches!(name, "body" | "td") {
            if opening {
                order.push(e);
                open.push((e, 0));
            } else if let Some((e, own)) = open.pop() {
                // A paragraph speaks for the box it is in, and a little for the box around that.
                let up = |n: usize| open.len().checked_sub(n).map(|i| open[i].0);
                let holders = if name == "p" { [up(1), up(2)] } else { [Some(e), up(1)] };
                for (holder, part) in holders.into_iter().zip([1, 2]) {
                    if let Some(holder) = holder {
                        *held.entry(holder.id()).or_insert(0) += own / part;
                    }
                }
            }
        }
    });
    let most = *held.values().max()?;
    // In the order of the page, so that the same page always gives the same text.
    order.into_iter().find(|e| held.get(&e.id()) == Some(&most))
}

fn maown_header(page: &Html) -> String {
    let longest = |css: &str, own_header: bool| select(page, css).into_iter().map(|e| words(e, own_header)).max_by_key(|t| t.chars().count()).unwrap_or_default();
    // The header of an article is its title; the header of a page is a menu, even inside `main`.
    let (article, main) = (longest("article, [itemprop='articleBody']", true), longest("main, [role='main']", false));
    let (a, m) = (article.chars().count(), main.chars().count());
    // A list of many short articles is read as a whole.
    let told = if a * 3 >= m { article } else { main };
    if told.chars().filter(|c| c.is_alphanumeric()).count() >= FEWEST_TOLD {
        return told;
    }
    densest(page).map(|e| words(e, false)).filter(|t| t.chars().count() >= FEWEST).unwrap_or_default()
}

fn title(page: &Html) -> String {
    let named = |css: &str| select(page, css).first().and_then(|e| e.attr("content")).unwrap_or_default().to_string();
    let inside = |css: &str| select(page, css).first().map(|e| e.text().collect::<String>()).unwrap_or_default();
    let found = [named("meta[property='og:title']"), inside("head title"), inside("h1")];
    found.iter().map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ")).find(|t| !t.is_empty()).unwrap_or_default()
}

/// The encoding the server names, or the page itself, or the one the bytes look like.
fn html(body: &[u8], charset: &str) -> String {
    let head = String::from_utf8_lossy(&body[..body.len().min(4096)]).to_lowercase();
    let said = head.split_once("charset=").map(|h| h.1.trim_start_matches(['"', '\'', ' ']));
    let said = said.and_then(|s| s.split(['"', '\'', ' ', ';', '>', '/']).next()).unwrap_or_default();
    let by = |label: &str| encoding_rs::Encoding::for_label(label.as_bytes());
    match by(charset).or_else(|| by(said)) {
        Some(encoding) => encoding.decode(body).0.into_owned(),
        None => files::decode(body),
    }
}

pub fn read(url: &str) -> Out<Page> {
    Ok(read_page(net::get(url, net::WAIT, Reach::Public)?))
}

fn read_page(page: net::Page) -> Page {
    let text = html(&page.body, &page.charset);
    match page.kind.as_str() {
        "text/plain" | "text/markdown" => Page { title: String::new(), text: files::tidy(&text) },
        "" | "text/html" | "application/xhtml+xml" => {
            let read = move || {
                let page = Html::parse_document(&text);
                Page { title: title(&page), text: maown_header(&page) }
            };
            files::apart(PARSE_WAIT, read).unwrap_or_default()
        }
        _ => Page::default(),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Wiki {
    pub title: String,
    pub summary: String,
    pub url: String,
    pub words: String,
}

const FOUND: usize = 3;

/// The language code of the encyclopedia.
fn edition(lang: &str) -> &str {
    lang.split('-').next().filter(|l| !l.is_empty() && l.bytes().all(|b| b.is_ascii_lowercase())).unwrap_or("en")
}

/// Up to three articles in the language, or in English when it has none.
pub fn wiki(lang: &str, words: &str) -> Out<Vec<Wiki>> {
    let words = words.trim();
    if words.is_empty() {
        return Ok(vec![]);
    }
    let ask = |edition: &str| {
        let more = [("gsrsearch", words), ("variant", if edition == "zh" { "zh-hans" } else { "" })];
        let url = url::Url::parse_with_params(&format!("https://{edition}.wikipedia.org/w/api.php?action=query&format=json&formatversion=2&generator=search&gsrlimit=6&prop=extracts%7Cinfo%7Cpageprops&ppprop=disambiguation&inprop=url&exintro=1&explaintext=1&exlimit=max"), more.iter().filter(|m| !m.1.is_empty()));
        let page = net::get(url.map_err(|_| user("error.network"))?.as_str(), net::WAIT, Reach::Public)?;
        articles(&page.body, words)
    };
    let edition = edition(lang);
    let found = ask(edition)?;
    if found.is_empty() && edition != "en" { ask("en") } else { Ok(found) }
}

fn articles(body: &[u8], words: &str) -> Out<Vec<Wiki>> {
    let wrong = |why: String| {
        eprintln!("wiki: {why}");
        user("error.network")
    };
    let said: Value = serde_json::from_slice(body).map_err(|e| wrong(e.to_string()))?;
    if !said["error"].is_null() {
        return Err(wrong(said["error"].to_string()));
    }
    let mut pages: Vec<&Value> = said["query"]["pages"].as_array().into_iter().flatten().filter(|p| p["pageprops"]["disambiguation"].is_null()).collect();
    pages.sort_by_key(|p| p["index"].as_i64());
    let text = |p: &Value, key: &str| p[key].as_str().unwrap_or_default().trim().to_string();
    let made = pages.into_iter().map(|p| Wiki { title: text(p, "title"), summary: files::tidy(&text(p, "extract")), url: text(p, "fullurl"), words: words.to_string() });
    Ok(made.filter(|w| !w.summary.is_empty() && !w.title.is_empty()).take(FOUND).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(kind: &str, charset: &str, body: &[u8]) -> Page {
        read_page(net::Page { kind: kind.into(), charset: charset.into(), body: body.to_vec() })
    }

    #[test]
    fn reads_the_text_and_not_what_is_around_it() {
        let page = "<html><head><title>달걀 | 부엌</title><meta property='og:title' content='달걀 &amp; 물'></head><body><header>로그인</header><nav>메뉴</nav><main><article><header><h1>달걀</h1></header><p>물이 <b>끓은</b>\n 뒤에<br>넣어요.</p><script>var a</script><ul><li>7분</li><li><p>8분</p></li></ul><div class='share'>퍼가기</div><pre>a\n  b</pre></article></main><footer>회사</footer></body></html>";
        let read = of("text/html", "", page.as_bytes());
        assert_eq!((read.title.as_str(), read.text.as_str()), ("달걀 & 물", "달걀\n\n물이 끓은 뒤에\n넣어요.\n\n- 7분\n- 8분\n\na\n  b"));
    }

    #[test]
    fn finds_the_text_when_the_page_does_not_say_where() {
        let long = "달걀을 냉장고에서 꺼내 바로 끓는 물에 넣고 시간을 재요. ".repeat(4);
        let page = format!("<title>글</title><body><div id='gnb'>{long}{long}</div><div><a href='/'>{long}{long}{long}</a></div><div class='wrap'><div class='c'><p>{long}</p><p>끝이에요.</p></div></div><footer>{long}</footer>");
        assert_eq!(of("", "", page.as_bytes()).text, format!("{}\n\n끝이에요.", long.trim()));
        assert_eq!(of("text/html", "", "<body><div id='root'></div><noscript>자바스크립트를 켜세요</noscript>".as_bytes()), Page::default());
        let cards: String = (0..9).map(|n| format!("<article><p>짧은 소식 {n} 이에요. 오늘 달걀 값이 조금 내렸어요.</p></article>")).collect();
        assert!(of("text/html", "", format!("<main>{cards}</main>").as_bytes()).text.contains("소식 8"));
        let deep = format!("<main>{}{long}", "<div>".repeat(5_000));
        assert_eq!(of("text/html", "", deep.as_bytes()).text, long.trim());
    }

    #[test]
    fn reads_older_encodings() {
        let page = |head: &str| format!("<html><head>{head}<title>봄 식빵</title></head><body><article>봄에 새로 나온 식빵이에요. 버터를 두 배로 넣고 천천히 구웠어요.</article>");
        for (charset, head) in [("euc-kr", ""), ("", "<meta charset='euc-kr'>"), ("", "<meta http-equiv=content-type content='text/html; charset=ks_c_5601-1987'>"), ("", "")] {
            let read = of("text/html", charset, &encoding_rs::EUC_KR.encode(&page(head)).0);
            assert!(read.title == "봄 식빵" && read.text.starts_with("봄에"), "{charset} {head}");
        }
        assert_eq!(of("text/plain", "", "하나\r\n둘".as_bytes()).text, "하나\n둘");
        assert_eq!(of("application/pdf", "", b"%PDF"), Page::default());
    }

    #[test]
    fn articles_come_in_the_order_they_were_found() {
        let body = r#"{"query":{"pages":[{"title":"둘","index":2,"extract":"두 번째","fullurl":"https://ko.wikipedia.org/wiki/2"},{"title":"하나","index":1,"extract":"첫 번째\n\n\n","fullurl":"https://ko.wikipedia.org/wiki/1"},{"title":"동음이의","index":0,"extract":"여러 뜻","pageprops":{"disambiguation":""}},{"title":"빈 글","index":3,"extract":""}]}}"#;
        let found = articles(body.as_bytes(), "달걀").unwrap();
        assert_eq!(found.iter().map(|w| (w.title.as_str(), w.summary.as_str())).collect::<Vec<_>>(), [("하나", "첫 번째"), ("둘", "두 번째")]);
        assert_eq!(articles(br#"{"batchcomplete":true}"#, "x"), Ok(vec![]));
        assert_eq!(articles(br#"{"error":{"code":"ratelimited"}}"#, "x").unwrap_err().1, "error.network");
        assert_eq!(articles(b"<html>", "x").unwrap_err().1, "error.network");
        assert_eq!(["ko", "zh-Hans", "pt-BR", "", "../"].map(edition), ["ko", "zh", "pt", "en", "en"]);
    }
}
