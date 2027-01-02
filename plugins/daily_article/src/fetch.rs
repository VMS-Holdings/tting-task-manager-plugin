use crate::store::{Source, now, url_id};
use crate::text::{clip, domain};
use chrono::{DateTime, Utc};
use scraper::{ElementRef, Html, Selector};
use std::io::{self, Read};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs};
use std::sync::OnceLock;
use std::time::Duration;

const MAX_BODY: u64 = 8 * 1024 * 1024;
/// Limits for addresses the model suggested: shorter waits, smaller bodies, few redirects.
const LOOKUP_BODY: u64 = 4 * 1024 * 1024;
const LOOKUP_CONNECT: Duration = Duration::from_secs(8);
const LOOKUP_TOTAL: Duration = Duration::from_secs(15);
const LOOKUP_REDIRECTS: u32 = 5;
const AGENT: &str = "Mozilla/5.0 (compatible; tting-task-manager daily_article; +https://github.com/VMS-Holdings/tting-task-manager-plugin)"; // only a link
/// The most of one post that is read and translated.
const MAX_TEXT: usize = 40_000;
const TITLE_MAX: usize = 300;
/// Feed text shorter than this is a teaser, not the post.
pub const FEED_TEXT_MIN: usize = 800;
const EXCERPT: usize = 600;
const FEED_PATHS: [&str; 5] = ["/feed", "/rss.xml", "/atom.xml", "/index.xml", "/feed.xml"];
const SKIP_ANCESTORS: [&str; 7] = [
    "nav", "aside", "footer", "header", "form", "script", "style",
];

/// What a request says about the network.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Net {
    /// Nothing answered.
    Silent,
    /// Something answered. It may be a hotspot's sign-in page, or a machine on the same network.
    Near,
    /// A host on the open internet answered.
    Open,
}

/// Whether the network is down, from what addresses said that were asked together.
pub fn is_down(asked: &[(&str, Net)]) -> bool {
    let silent = |(_, net): &&(&str, Net)| *net == Net::Silent;
    let quiet = asked.iter().filter(silent);
    !asked.iter().any(|(_, net)| *net == Net::Open)
        && (quiet.clone().any(|(url, _)| tls(url))
            || (!asked.is_empty() && quiet.count() == asked.len()))
}

/// A hotspot can answer for an address without TLS. The blogs of the tests have none.
fn tls(url: &str) -> bool {
    url.starts_with("https://") || cfg!(test)
}

pub struct Page {
    pub url: String,
    pub content_type: String,
    pub body: String,
    /// It came from an address on the open internet.
    public: bool,
}

impl Page {
    fn net(&self) -> Net {
        if self.public && tls(&self.url) {
            Net::Open
        } else {
            Net::Near
        }
    }
}

/// Why an address gave no page. `again`: it may give one at the next try.
#[derive(Clone, Debug, PartialEq)]
pub struct NoPage {
    pub why: String,
    pub net: Net,
    pub again: bool,
}

impl NoPage {
    fn never(why: String, net: Net) -> Self {
        NoPage {
            why,
            net,
            again: false,
        }
    }

    fn from(e: ureq::Error) -> Self {
        use ureq::ErrorKind::{ConnectionFailed, Dns, Io, ProxyConnect};
        let why = e.to_string();
        let silent = match e {
            ureq::Error::Status(code, resp) => {
                let page = Page {
                    url: resp.get_url().to_string(),
                    content_type: String::new(),
                    body: String::new(),
                    public: public(&resp),
                };
                return NoPage {
                    why,
                    net: page.net(),
                    again: code == 429 || code >= 500,
                };
            }
            ureq::Error::Transport(t) => {
                // A name that leads to this network is what a hotspot answers for every host, unless it says so itself.
                let refused = std::error::Error::source(&t)
                    .and_then(|s| s.downcast_ref::<io::Error>())
                    .is_some_and(|s| s.kind() == io::ErrorKind::PermissionDenied);
                matches!(t.kind(), Dns | ConnectionFailed | Io | ProxyConnect)
                    && !(refused && t.url().is_none_or(local_name))
            }
        };
        NoPage {
            why,
            net: if silent { Net::Silent } else { Net::Near },
            again: silent,
        }
    }
}

/// The address itself names a machine on this network.
fn local_name(url: &url::Url) -> bool {
    match url.host() {
        Some(url::Host::Domain(d)) => !d.contains('.') || d.ends_with(".local"),
        _ => true,
    }
}

fn public(resp: &ureq::Response) -> bool {
    is_public(resp.remote_addr().ip()) || (cfg!(test) && resp.has("x-public"))
}

pub struct Candidate {
    pub id: String,
    pub url: String,
    pub title: String,
    pub published: Option<DateTime<Utc>>,
    pub excerpt: String,
    pub text: Option<String>,
}

/// What an article page holds.
#[derive(Default)]
pub struct Article {
    pub title: String,
    pub text: String,
    /// Address of the picture the page shows for itself.
    pub image: Option<String>,
    /// The post goes on after `text`.
    pub cut: bool,
}

/// Which hosts a request may reach.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reach {
    /// Addresses the model suggested, and the posts of feeds found that way: public hosts only, at every redirect.
    Public,
    /// Addresses the person gave, which may be on their own network.
    Any,
    /// The same limits without the address check, for tests that serve pages on this machine.
    #[cfg(test)]
    Local,
}

/// Connections are not kept: a blog is read once a day, and ureq fails on one the server has reset meanwhile.
fn builder() -> ureq::AgentBuilder {
    ureq::AgentBuilder::new()
        .max_idle_connections(0)
        .user_agent(AGENT)
}

fn agent() -> &'static ureq::Agent {
    static AGENT_: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT_.get_or_init(|| {
        builder()
            .timeout_connect(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .build()
    })
}

fn lookup_builder() -> ureq::AgentBuilder {
    builder()
        .timeout_connect(LOOKUP_CONNECT)
        .timeout(LOOKUP_TOTAL)
        .redirects(LOOKUP_REDIRECTS)
}

fn public_agent() -> &'static ureq::Agent {
    static AGENT_: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT_.get_or_init(|| lookup_builder().resolver(public_addrs).build())
}

#[cfg(test)]
fn local_agent() -> &'static ureq::Agent {
    static AGENT_: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT_.get_or_init(|| lookup_builder().build())
}

fn public_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_documentation()
        || o[0] == 0
        || o[0] >= 240
        || (o[0] == 100 && (64..128).contains(&o[1]))
        || (o[0] == 192 && o[1] == 0 && o[2] == 0)
        || (o[0] == 198 && (o[1] == 18 || o[1] == 19)))
}

fn public_v6(ip: Ipv6Addr) -> bool {
    let s = ip.segments();
    if let Some(v4) = ip.to_ipv4_mapped() {
        return public_v4(v4);
    }
    if s[0] == 0x64 && s[1] == 0xff9b {
        return public_v4(Ipv4Addr::new(
            (s[6] >> 8) as u8,
            s[6] as u8,
            (s[7] >> 8) as u8,
            s[7] as u8,
        ));
    }
    !(ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (s[0] & 0xfe00) == 0xfc00
        || (s[0] & 0xffc0) == 0xfe80
        || (s[0] == 0x2001 && s[1] == 0x0db8))
}

/// An address on the open internet: not this machine, a private network, a link-local or a reserved range.
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => public_v4(v4),
        IpAddr::V6(v6) => public_v6(v6),
    }
}

/// Name lookup for [`Reach::Public`]: every address of the host must be public, so a name cannot point a
/// request at this machine or the local network. The agent asks again at every redirect.
fn public_addrs(netloc: &str) -> io::Result<Vec<SocketAddr>> {
    let addrs: Vec<SocketAddr> = netloc.to_socket_addrs()?.collect();
    if addrs.is_empty() || addrs.iter().any(|a| !is_public(a.ip())) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{netloc}: not a public address"),
        ));
    }
    Ok(addrs)
}

fn read(resp: ureq::Response, max: u64) -> Result<Page, NoPage> {
    let final_url = resp.get_url().to_string();
    let content_type = resp.content_type().to_ascii_lowercase();
    let public = public(&resp);
    let mut bytes = Vec::new();
    resp.into_reader()
        .take(max)
        .read_to_end(&mut bytes)
        .map_err(|e| NoPage {
            why: format!("{final_url}: {e}"),
            net: Net::Silent,
            again: true,
        })?;
    Ok(Page {
        url: final_url,
        content_type,
        body: String::from_utf8_lossy(&bytes).into_owned(),
        public,
    })
}

pub fn get(url: &str) -> Result<Page, NoPage> {
    let resp = agent().get(url).call().map_err(NoPage::from)?;
    read(resp, MAX_BODY)
}

/// An address on the web: http or https, with a host.
pub fn web_address(url: &str) -> Option<url::Url> {
    url::Url::parse(url)
        .ok()
        .filter(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some())
}

/// Reads an address the model suggested. Only http and https, public hosts, a short wait and a capped body.
pub fn get_from(reach: Reach, url: &str) -> Result<Page, NoPage> {
    if reach == Reach::Any {
        return get(url);
    }
    if web_address(url).is_none() {
        return Err(NoPage::never(
            format!("{url}: not an http address"),
            Net::Near,
        ));
    }
    let agent = match reach {
        Reach::Public | Reach::Any => public_agent(),
        #[cfg(test)]
        Reach::Local => local_agent(),
    };
    let resp = agent.get(url).call().map_err(NoPage::from)?;
    read(resp, LOOKUP_BODY)
}

pub fn resolve(base: &str, href: &str) -> Option<String> {
    let url = url::Url::parse(base).ok()?.join(href.trim()).ok()?;
    web_address(url.as_str()).map(String::from)
}

pub fn is_feed(page: &Page) -> bool {
    let head: String = page
        .body
        .trim_start()
        .chars()
        .take(600)
        .collect::<String>()
        .to_ascii_lowercase();
    page.content_type.contains("rss")
        || page.content_type.contains("atom")
        || page.content_type.contains("feed+json")
        || ((head.starts_with("<?xml") || head.starts_with("<rss") || head.starts_with("<feed"))
            && (head.contains("<rss") || head.contains("<feed") || head.contains("<rdf")))
        || (head.starts_with('{') && head.contains("jsonfeed.org"))
}

fn sel(s: &str) -> Selector {
    Selector::parse(s).expect("static selector")
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn meta(doc: &Html, key: &str) -> Option<String> {
    let s = sel(&format!("meta[property=\"{key}\"], meta[name=\"{key}\"]"));
    doc.select(&s)
        .find_map(|m| m.value().attr("content"))
        .map(squash)
        .filter(|v| !v.is_empty())
}

/// A title on one line, cut where nobody reads on. A page can put anything there.
fn title_of(text: &str) -> String {
    clip(&squash(text), TITLE_MAX)
}

pub fn page_title(doc: &Html) -> String {
    meta(doc, "og:title")
        .map(|t| title_of(&t))
        .or_else(|| {
            doc.select(&sel("title"))
                .next()
                .map(|t| title_of(&t.text().collect::<String>()))
        })
        .or_else(|| {
            doc.select(&sel("h1"))
                .next()
                .map(|t| title_of(&t.text().collect::<String>()))
        })
        .unwrap_or_default()
}

fn skipped(el: &ElementRef, blocks: &[&str]) -> bool {
    el.ancestors()
        .filter_map(|n| n.value().as_element())
        .any(|e| SKIP_ANCESTORS.contains(&e.name()) || blocks.contains(&e.name()))
}

/// The words of an element on one line, with short code in backticks. Not by recursion: a page can be nested deeper
/// than the stack.
fn words(el: ElementRef) -> String {
    let mut out = String::new();
    let mut left: Vec<_> = el.children().rev().collect();
    while let Some(node) = left.pop() {
        if let Some(t) = node.value().as_text() {
            out.push_str(t);
        } else if let Some(c) = ElementRef::wrap(node) {
            match c.value().name() {
                "script" | "style" | "noscript" => {}
                "br" => out.push(' '),
                "code" => {
                    let code = squash(&c.text().collect::<String>());
                    if code.is_empty() || code.contains('`') {
                        out.push_str(&code);
                    } else {
                        out.push_str(&format!("`{code}`"));
                    }
                }
                _ => left.extend(c.children().rev()),
            }
        }
    }
    squash(&out)
}

fn text_blocks(root: ElementRef) -> Vec<String> {
    const BLOCKS: [&str; 9] = [
        "p",
        "h1",
        "h2",
        "h3",
        "h4",
        "li",
        "pre",
        "blockquote",
        "figcaption",
    ];
    let s = sel(&BLOCKS.join(","));
    root.select(&s)
        .filter(|el| !skipped(el, &BLOCKS))
        .map(|el| match el.value().name() {
            "pre" => {
                let code: String = el.text().collect();
                let code = code.trim_matches('\n').trim_end();
                if code.trim().is_empty() || code.contains("```") {
                    code.to_string()
                } else {
                    format!("```\n{code}\n```")
                }
            }
            "h1" | "h2" | "h3" | "h4" => format!("## {}", words(el)),
            "li" => format!("- {}", words(el)),
            "blockquote" => format!("> {}", words(el)),
            _ => words(el),
        })
        .filter(|t| t.trim_start_matches(['#', '-', '>', ' ']).chars().count() > 1)
        .collect()
}

fn text_len(blocks: &[String]) -> usize {
    blocks.iter().map(|b| b.chars().count()).sum()
}

/// Joins blocks up to [`MAX_TEXT`], never inside one, and says whether any were left out.
fn join(blocks: &[String]) -> (String, bool) {
    let mut out = String::new();
    let mut n = 0;
    for b in blocks {
        n += b.chars().count() + 2;
        if n > MAX_TEXT && !out.is_empty() {
            return (out, true);
        }
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str(b);
    }
    match out.char_indices().nth(MAX_TEXT) {
        Some((at, _)) => (out[..at].to_string(), true),
        None => (out, false),
    }
}

/// The picture a page gives for itself. Only https: the app's page may not load anything else.
fn picture(doc: &Html, base: &str) -> Option<String> {
    ["og:image:secure_url", "og:image", "twitter:image"]
        .iter()
        .filter_map(|k| meta(doc, k))
        .filter_map(|src| resolve(base, &src))
        .find(|u| u.starts_with("https://") && u.len() < 1000)
}

/// Main text of an article page: `article`, then `main`, then the element holding the most paragraph text.
pub fn extract(html: &str, base: &str) -> Article {
    let doc = Html::parse_document(html);
    let title = page_title(&doc);
    let mut best: Vec<String> = Vec::new();
    for s in ["article", "main", "[role=main]"] {
        for el in doc.select(&sel(s)) {
            let blocks = text_blocks(el);
            if text_len(&blocks) > text_len(&best) {
                best = blocks;
            }
        }
        if text_len(&best) >= 500 {
            break;
        }
    }
    if text_len(&best) < 500 {
        let p = sel("p");
        let mut score: Vec<(usize, ElementRef)> = Vec::new();
        for para in doc.select(&p) {
            if let Some(parent) = para.parent().and_then(ElementRef::wrap) {
                let n = squash(&para.text().collect::<String>()).chars().count();
                match score.iter_mut().find(|(_, e)| e.id() == parent.id()) {
                    Some(entry) => entry.0 += n,
                    None => score.push((n, parent)),
                }
            }
        }
        if let Some((_, el)) = score.into_iter().max_by_key(|(n, _)| *n) {
            let blocks = text_blocks(el);
            if text_len(&blocks) > text_len(&best) {
                best = blocks;
            }
        }
    }
    // The page's own title at the top of the text would be read twice.
    if best
        .first()
        .is_some_and(|b| b.starts_with("## ") && same(&b[3..], &title))
    {
        best.remove(0);
    }
    let (text, cut) = join(&best);
    Article {
        title,
        text,
        image: picture(&doc, base),
        cut,
    }
}

fn same(a: &str, b: &str) -> bool {
    let plain = |s: &str| -> String {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    };
    let (a, b) = (plain(a), plain(b));
    !a.is_empty() && (a == b || b.starts_with(&a))
}

pub fn html_text(fragment: &str) -> String {
    let doc = Html::parse_fragment(fragment);
    let blocks = text_blocks(doc.root_element());
    let text = if blocks.is_empty() {
        squash(&doc.root_element().text().collect::<String>())
    } else {
        blocks.join("\n\n")
    };
    join(&[text]).0
}

fn single_article(doc: &Html) -> bool {
    meta(doc, "og:type").is_some_and(|t| t == "article") || {
        let articles: Vec<_> = doc.select(&sel("article")).collect();
        articles.len() == 1 && text_len(&text_blocks(articles[0])) >= 1500
    }
}

fn feed_link(doc: &Html, base: &str) -> Option<String> {
    doc.select(&sel("link[rel~=alternate][href]"))
        .find_map(|l| {
            let ty = l
                .value()
                .attr("type")
                .unwrap_or_default()
                .to_ascii_lowercase();
            let ok = [
                "application/rss+xml",
                "application/atom+xml",
                "application/feed+json",
                "application/rdf+xml",
            ]
            .contains(&ty.as_str());
            if ok {
                resolve(base, l.value().attr("href")?)
            } else {
                None
            }
        })
}

fn feed_title(body: &str) -> Option<String> {
    let feed = feed_rs::parser::parse(body.as_bytes()).ok()?;
    feed.title
        .map(|t| squash(&t.content))
        .filter(|t| !t.is_empty())
}

fn source(url: &str, kind: &str, feed_url: Option<String>, title: String) -> Source {
    Source {
        id: url_id(url),
        url: url.to_string(),
        kind: kind.into(),
        feed_url,
        title: if title.is_empty() { domain(url) } else { title },
        added_at: now(),
        ..Default::default()
    }
}

/// Why a suggested address is not a feed the plugin can follow.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Miss {
    /// The address, or every feed address tried, did not answer.
    Unreachable,
    /// The page answered but has no feed, or the feed has no posts.
    NoFeed,
}

/// What a feed says about itself, read from the feed alone.
pub struct Facts {
    pub title: String,
    /// The site the feed says it belongs to.
    pub site: Option<String>,
    /// Post titles and dates, newest first; undated posts keep the feed's order after the dated ones.
    pub posts: Vec<(String, Option<DateTime<Utc>>)>,
}

/// The page a feed or a post stands for, not the feed itself or a file beside it.
fn page_link(links: &[feed_rs::model::Link]) -> Option<&feed_rs::model::Link> {
    links
        .iter()
        .find(|l| l.rel.as_deref().is_none_or(|r| r == "alternate"))
}

/// When a post came out, or was changed when that is all the feed says.
fn dated(entry: &feed_rs::model::Entry) -> Option<DateTime<Utc>> {
    entry
        .published
        .as_ref()
        .or(entry.updated.as_ref())
        .and_then(|z| DateTime::from_timestamp(z.timestamp().as_second(), 0))
}

pub fn feed_facts(body: &str, base: &str) -> Option<Facts> {
    let feed = feed_rs::parser::parse(body.as_bytes()).ok()?;
    let site = page_link(&feed.links).and_then(|l| resolve(base, &l.href));
    let mut posts: Vec<(String, Option<DateTime<Utc>>)> = feed
        .entries
        .into_iter()
        .map(|e| {
            let at = dated(&e);
            (
                e.title.map(|t| title_of(&t.content)).unwrap_or_default(),
                at,
            )
        })
        .collect();
    posts.sort_by_key(|(_, at)| std::cmp::Reverse(*at));
    Some(Facts {
        title: feed.title.map(|t| title_of(&t.content)).unwrap_or_default(),
        site,
        posts,
    })
}

/// Finds the feed of a suggested address: the address itself, the page's `link[rel~=alternate]`, then the usual
/// feed paths at the site root and beside the page. Returns the feed page and what it holds.
pub fn find_feed(reach: Reach, url: &str) -> Result<(Page, Facts), Miss> {
    let page = get_from(reach, url).map_err(|_| Miss::Unreachable)?;
    let with_posts = |p: Page| -> Option<(Page, Facts)> {
        let facts = feed_facts(&p.body, &p.url).filter(|f| !f.posts.is_empty())?;
        Some((p, facts))
    };
    if is_feed(&page) {
        return with_posts(page).ok_or(Miss::NoFeed);
    }
    let linked = feed_link(&Html::parse_document(&page.body), &page.url);
    let at_root = FEED_PATHS.iter().filter_map(|p| resolve(&page.url, p));
    let folder = if page.url.ends_with('/') {
        page.url.clone()
    } else {
        format!("{}/", page.url)
    };
    let beside = FEED_PATHS
        .iter()
        .filter_map(|p| resolve(&folder, p.trim_start_matches('/')));
    let mut tried: Vec<String> = Vec::new();
    for candidate in linked.into_iter().chain(at_root).chain(beside) {
        if tried.contains(&candidate) {
            continue;
        }
        tried.push(candidate.clone());
        if let Ok(f) = get_from(reach, &candidate)
            && is_feed(&f)
            && let Some(found) = with_posts(f)
        {
            return Ok(found);
        }
    }
    Err(Miss::NoFeed)
}

pub fn detect(url: &str) -> Result<Source, String> {
    detect_with(&|u| get(u).map_err(|e| e.why), url)
}

/// What an address the person typed is: a blog to follow or one post. `fetch` reads a page.
/// The feed is looked for first. A page that says it is an article (`og:type`, or one long `<article>`) is still
/// the blog when it is the site's front page: front pages often carry the same marks as posts.
fn detect_with(fetch: &dyn Fn(&str) -> Result<Page, String>, url: &str) -> Result<Source, String> {
    let page = fetch(url)?;
    if is_feed(&page) {
        return Ok(source(
            url,
            "blog",
            Some(page.url.clone()),
            feed_title(&page.body).unwrap_or_default(),
        ));
    }
    let doc = Html::parse_document(&page.body);
    let title = page_title(&doc);
    let guesses = FEED_PATHS.iter().filter_map(|p| resolve(&page.url, p));
    let feed = feed_link(&doc, &page.url)
        .into_iter()
        .chain(guesses)
        .find_map(|candidate| fetch(&candidate).ok().filter(is_feed));
    let Some(feed) = feed else {
        return Ok(source(url, "article", None, title));
    };
    let one_post =
        is_post(url, &page, &feed) || (single_article(&doc) && !is_front(&page.url, &feed));
    if one_post {
        return Ok(source(url, "article", None, title));
    }
    Ok(source(
        url,
        "blog",
        Some(feed.url.clone()),
        feed_title(&feed.body).unwrap_or(title),
    ))
}

/// The front page of the site: its root, or the address the feed gives as the site it belongs to.
fn is_front(page_url: &str, feed: &Page) -> bool {
    let at_root = url::Url::parse(page_url).is_ok_and(|u| u.path().trim_matches('/').is_empty());
    at_root
        || feed_facts(&feed.body, &feed.url)
            .and_then(|f| f.site)
            .is_some_and(|site| url_id(&site) == url_id(page_url))
}

/// A page of a blog that is one of the feed's entries, or reads like a dated post.
fn is_post(url: &str, page: &Page, feed: &Page) -> bool {
    let ids = [url_id(url), url_id(&page.url)];
    let listed = feed_entries(&feed.body, &feed.url)
        .is_ok_and(|entries| entries.iter().any(|e| ids.contains(&e.id)));
    listed || (post_path(&page.url) && extract(&page.body, &page.url).text.chars().count() >= 1500)
}

fn post_path(url: &str) -> bool {
    let Ok(u) = url::Url::parse(url) else {
        return false;
    };
    let segments: Vec<&str> = u.path().split('/').filter(|s| !s.is_empty()).collect();
    let dated = segments.windows(2).any(|w| {
        w[0].len() == 4
            && w[0].parse::<u16>().is_ok()
            && w[1].parse::<u8>().is_ok_and(|m| (1..=12).contains(&m))
    });
    let last = segments.last().copied().unwrap_or_default();
    dated || last.ends_with(".html") || (segments.len() >= 2 && last.matches('-').count() >= 2)
}

pub fn feed_entries(body: &str, base: &str) -> Result<Vec<Candidate>, String> {
    let feed = feed_rs::parser::parse(body.as_bytes()).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for entry in feed.entries {
        let published = dated(&entry);
        let link = page_link(&entry.links)
            .or(entry.links.first())
            .map(|l| l.href.clone())
            .or_else(|| entry.id.starts_with("http").then(|| entry.id.clone()));
        let Some(url) = link.and_then(|l| resolve(base, &l)) else {
            continue;
        };
        let html = entry
            .content
            .and_then(|c| c.body)
            .or(entry.summary.map(|s| s.content))
            .unwrap_or_default();
        let text = html_text(&html);
        out.push(Candidate {
            id: url_id(&url),
            title: entry
                .title
                .map(|t| title_of(&t.content))
                .unwrap_or_default(),
            published,
            excerpt: text.chars().take(EXCERPT).collect(),
            text: (text.chars().count() >= FEED_TEXT_MIN).then_some(text),
            url,
        });
    }
    Ok(out)
}

/// The posts of a source, and what reading it says about the network.
pub fn candidates(source: &Source, reach: Reach) -> Result<(Vec<Candidate>, Net), NoPage> {
    match (source.kind.as_str(), &source.feed_url) {
        ("blog", Some(feed)) => {
            let page = get_from(reach, feed)?;
            match feed_entries(&page.body, &page.url) {
                // No hotspot answers with a feed.
                Ok(posts) => Ok((posts, if page.public { Net::Open } else { Net::Near })),
                Err(e) => Err(NoPage::never(e, page.net())),
            }
        }
        _ => {
            let post = Candidate {
                id: url_id(&source.url),
                url: source.url.clone(),
                title: source.title.clone(),
                published: None,
                excerpt: String::new(),
                text: None,
            };
            Ok((vec![post], Net::Near))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POST: &str = r#"<html><head><title>Site</title><meta property="og:title" content="Real title">
        <link rel="alternate" type="application/rss+xml" href="/feed.xml"></head><body>
        <nav><p>Home About Contact links</p></nav>
        <article><h1>Real title</h1><p>First paragraph of the post with enough words.</p>
        <ul><li><p>Nested item text</p></li></ul><pre>let x = 1;
let y = 2;</pre></article><footer><p>Copyright footer text</p></footer></body></html>"#;

    #[test]
    fn a_connection_the_server_reset_does_not_fail_the_next_read() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/feed", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut s in listener.incoming().flatten() {
                std::thread::spawn(move || {
                    // Closing with a part of the request unread resets the connection.
                    let _ = s.read(&mut [0; 8]);
                    let _ = io::Write::write_all(
                        &mut s,
                        b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\nok",
                    );
                    std::thread::sleep(Duration::from_millis(100));
                });
            }
        });
        for reach in [Reach::Any, Reach::Local] {
            for _ in 0..2 {
                assert_eq!(get_from(reach, &url).unwrap().body, "ok");
                std::thread::sleep(Duration::from_millis(250));
            }
        }
    }

    #[test]
    fn only_a_place_that_does_not_answer_is_silent() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/post", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = s.read(&mut [0; 512]);
            let _ = io::Write::write_all(
                &mut s,
                b"HTTP/1.1 403 Forbidden\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
            );
        });
        let silent = |reach, url: &str| get_from(reach, url).err().unwrap().net == Net::Silent;
        assert!(!silent(Reach::Any, &url));
        // The listener is gone after one answer.
        std::thread::sleep(Duration::from_millis(50));
        assert!(silent(Reach::Any, &url));
        assert!(silent(Reach::Any, "http://no-such-host.invalid/"));
        assert!(!silent(Reach::Public, &url));
        assert!(!silent(Reach::Public, "ftp://a.dev/"));
    }

    #[test]
    fn a_hotspot_or_a_machine_next_door_is_not_the_internet() {
        let (gone, open) = (
            ("https://a.dev/", Net::Silent),
            ("https://b.dev/", Net::Open),
        );
        let near = ("http://c.dev/", Net::Near);
        assert!(is_down(&[gone, near]) && is_down(&[gone]));
        assert!(!is_down(&[gone, near, open]) && !is_down(&[near]) && !is_down(&[]));
        let at = |u: &str| local_name(&url::Url::parse(u).unwrap());
        assert!(at("http://localhost:3000/x") && at("http://10.0.0.1/") && at("http://nas.local/"));
        assert!(!at("https://a.dev/"));
    }

    #[test]
    fn a_page_nested_without_end_is_read() {
        let deep = format!("<article><p>{}text</p></article>", "<span>".repeat(30_000));
        assert_eq!(extract(&deep, "https://a.dev/").text, "text");
    }

    #[test]
    fn extracts_article_text_without_chrome() {
        let a = extract(POST, "https://blog.dev/2026/post");
        assert_eq!(a.title, "Real title");
        assert!(a.text.starts_with("First paragraph"), "{}", a.text);
        assert!(a.text.contains("- Nested item text"));
        assert!(a.text.contains("```\nlet x = 1;\nlet y = 2;\n```"));
        assert!(!a.text.contains("Copyright") && !a.text.contains("Home About"));
        assert!(!a.cut && a.image.is_none());
    }

    #[test]
    fn keeps_short_code_the_picture_and_says_when_a_post_goes_on() {
        let p = "word ".repeat(1000);
        let html = format!(
            r#"<meta property="og:image" content="/cover.png"><article><p>Call <code>a.b()</code> <b>now</b>.</p><blockquote>Said so</blockquote>{}</article>"#,
            format!("<p>{p}</p>").repeat(12)
        );
        let a = extract(&html, "https://a.dev/post");
        assert!(a.text.starts_with("Call `a.b()` now.\n\n> Said so"));
        assert_eq!(a.image.as_deref(), Some("https://a.dev/cover.png"));
        assert!(a.cut && a.text.chars().count() <= MAX_TEXT);
        // The app's page loads pictures over https only.
        assert!(extract(&html, "http://a.dev/post").image.is_none());
        assert!(!join(&["a".into(), "b".into()]).1);
        assert!(join(&["a".repeat(MAX_TEXT + 1)]).1);
    }

    #[test]
    fn finds_alternate_feed_links() {
        let doc = Html::parse_document(POST);
        assert_eq!(
            feed_link(&doc, "https://blog.dev/2026/post").as_deref(),
            Some("https://blog.dev/feed.xml")
        );
        assert!(!single_article(&doc));
        let og = Html::parse_document(r#"<meta property="og:type" content="article">"#);
        assert!(single_article(&og));
    }

    #[test]
    fn recognizes_post_paths() {
        assert!(post_path(
            "https://blog.rust-lang.org/2026/11/16/enabling-parallel-frontend-on-nightly/"
        ));
        assert!(post_path("https://a.dev/posts/how-we-cut-build-times"));
        assert!(post_path("https://a.dev/notes/2026.html"));
        assert!(!post_path("https://blog.rust-lang.org/"));
        assert!(!post_path("https://a.dev/blog"));
        assert!(!post_path("https://a.dev/tags/rust"));
    }

    fn page(url: &str, content_type: &str, body: &str) -> Page {
        Page {
            url: url.into(),
            content_type: content_type.into(),
            body: body.into(),
            public: true,
        }
    }

    /// Reads from `pages`; anything else does not exist.
    fn site(
        pages: Vec<(&'static str, &'static str, String)>,
    ) -> impl Fn(&str) -> Result<Page, String> {
        move |url: &str| {
            pages
                .iter()
                .find(|(u, _, _)| *u == url)
                .map(|(u, ty, body)| page(u, ty, body))
                .ok_or_else(|| format!("{url}: 404"))
        }
    }

    const FEED: &str = r#"<?xml version="1.0"?><rss version="2.0"><channel><title>Lab notes</title>
        <link>https://lab.dev/notes/</link>
        <item><title>Newest</title><link>https://lab.dev/notes/newest-post-title</link></item></channel></rss>"#;

    fn html(head: &str, body: &str) -> String {
        format!("<html><head><title>Lab</title>{head}</head><body>{body}</body></html>")
    }

    #[test]
    fn a_front_page_that_calls_itself_an_article_is_still_the_blog() {
        const OG: &str = r#"<meta property="og:type" content="article">"#;
        const LINK: &str = r#"<link href="/rss.xml" rel="alternate" type="application/rss+xml">"#;
        let long = format!("<article><p>{}</p></article>", "word ".repeat(600));
        let feed = (
            "https://lab.dev/rss.xml",
            "application/xml",
            FEED.to_string(),
        );

        // The site root says og:type=article and links its feed.
        let root = site(vec![
            (
                "https://lab.dev/",
                "text/html",
                html(&format!("{OG}{LINK}"), ""),
            ),
            feed.clone(),
        ]);
        let s = detect_with(&root, "https://lab.dev/").unwrap();
        assert_eq!(
            (s.kind.as_str(), s.feed_url.as_deref(), s.title.as_str()),
            ("blog", Some("https://lab.dev/rss.xml"), "Lab notes")
        );

        // A front page that shows its latest post in full, with the feed at a usual path and no link.
        let full = site(vec![
            ("https://lab.dev/", "text/html", html("", &long)),
            feed.clone(),
        ]);
        assert_eq!(detect_with(&full, "https://lab.dev/").unwrap().kind, "blog");

        // The blog lives under a folder, and the feed names that folder as its site.
        let folder = site(vec![
            (
                "https://lab.dev/notes/",
                "text/html",
                html(&format!("{OG}{LINK}"), ""),
            ),
            feed.clone(),
        ]);
        assert_eq!(
            detect_with(&folder, "https://lab.dev/notes/").unwrap().kind,
            "blog"
        );

        // One post stays one post: listed in the feed, or an older one that says it is an article.
        let listed = site(vec![
            (
                "https://lab.dev/notes/newest-post-title",
                "text/html",
                html(LINK, ""),
            ),
            feed.clone(),
        ]);
        assert_eq!(
            detect_with(&listed, "https://lab.dev/notes/newest-post-title")
                .unwrap()
                .kind,
            "article"
        );
        let older = site(vec![
            (
                "https://lab.dev/notes/old",
                "text/html",
                html(&format!("{OG}{LINK}"), ""),
            ),
            feed.clone(),
        ]);
        let s = detect_with(&older, "https://lab.dev/notes/old").unwrap();
        assert_eq!((s.kind.as_str(), s.feed_url), ("article", None));

        // No feed anywhere: the address is one post, even at the root.
        let alone = site(vec![("https://lab.dev/", "text/html", html(OG, ""))]);
        assert_eq!(
            detect_with(&alone, "https://lab.dev/").unwrap().kind,
            "article"
        );

        // The address is the feed itself.
        let direct = site(vec![feed]);
        let s = detect_with(&direct, "https://lab.dev/rss.xml").unwrap();
        assert_eq!(
            (s.kind.as_str(), s.feed_url.as_deref()),
            ("blog", Some("https://lab.dev/rss.xml"))
        );
        assert!(detect_with(&direct, "https://lab.dev/").is_err());
    }

    #[test]
    fn reads_rss_and_atom_entries() {
        let rss = r#"<?xml version="1.0"?><rss version="2.0"><channel><title>Blog</title>
            <item><title>One</title><link>/one</link><pubDate>Mon, 07 Dec 2026 10:00:00 GMT</pubDate><description>short</description></item>
            </channel></rss>"#;
        let page = Page {
            url: "https://blog.dev/rss".into(),
            content_type: "text/xml".into(),
            body: rss.into(),
            public: true,
        };
        assert!(is_feed(&page));
        let items = feed_entries(rss, "https://blog.dev/rss").unwrap();
        assert_eq!(items[0].url, "https://blog.dev/one");
        assert!(items[0].published.is_some() && items[0].text.is_none());
        let atom = r#"<feed xmlns="http://www.w3.org/2005/Atom"><title>A</title><entry><title>Two</title>
            <link rel="alternate" href="https://a.dev/two"/><updated>2026-12-08T00:00:00Z</updated><id>x</id></entry></feed>"#;
        assert_eq!(
            feed_entries(atom, "https://a.dev/atom").unwrap()[0].url,
            "https://a.dev/two"
        );
        assert!(resolve("https://a.dev/x", "javascript:alert(1)").is_none());
    }
}
