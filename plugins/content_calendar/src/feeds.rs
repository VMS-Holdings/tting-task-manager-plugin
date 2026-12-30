//! Feeds of other sites, for material. RSS, RDF and Atom are read alike; texts are kept without their markup.
use crate::app::App;
use crate::ideas::name_of;
use crate::model::{Cx, clip, ids, line};
use crate::net::{self, Page, Reach};
use crate::rpc::{Fault, Out, Rpc, user};
use crate::{db, rules, when};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use serde_json::{Value, json};

const BODY_MOST: u64 = 2 * 1024 * 1024;
const FEEDS_MOST: i64 = 50;
const GROUPS_MOST: i64 = 50;
const ITEMS_MOST: usize = 50;
const PAGE: usize = 50;
const AT_ONCE: usize = 17;

/// Public feeds to start from, two for each topic. Each one was read with this code when it was added.
pub fn explore() -> Value {
    let topic = |topic: &str, feeds: [(&str, &str); 2]| json!({ "topic": topic, "feeds": feeds.map(|(title, url)| json!({ "title": title, "url": url })) });
    json!([
        topic("design", [("Smashing Magazine", "https://www.smashingmagazine.com/feed/"), ("A List Apart", "https://alistapart.com/main/feed/")]),
        topic("tech", [("Ars Technica", "https://feeds.arstechnica.com/arstechnica/index"), ("TechCrunch", "https://techcrunch.com/feed/")]),
        topic("business", [("BBC News: Business", "https://feeds.bbci.co.uk/news/business/rss.xml"), ("Entrepreneur", "https://feeds.feedburner.com/entrepreneur/latest")]),
        topic("food", [("Smitten Kitchen", "https://smittenkitchen.com/feed/"), ("Budget Bytes", "https://www.budgetbytes.com/feed/")]),
        topic("travel", [("Nomadic Matt", "https://www.nomadicmatt.com/feed/"), ("Atlas Obscura", "https://www.atlasobscura.com/feeds/latest")]),
        topic("writing", [("Jane Friedman", "https://www.janefriedman.com/feed/"), ("Literary Hub", "https://lithub.com/feed/")]),
    ])
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Item {
    pub title: String,
    pub summary: String,
    pub url: String,
    pub at: Option<i64>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Feed {
    pub title: String,
    pub site: String,
    pub items: Vec<Item>,
}

fn entity(name: &str) -> Option<String> {
    let number = name.strip_prefix('#').and_then(|n| n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok()));
    if let Some(c) = number.and_then(char::from_u32) {
        return Some(c.into());
    }
    let known = [
        ("amp", "&"), ("lt", "<"), ("gt", ">"), ("quot", "\""), ("apos", "'"), ("nbsp", " "), ("hellip", "…"), ("mdash", "—"), ("ndash", "–"), ("lsquo", "‘"), ("rsquo", "’"), ("ldquo", "“"),
        ("rdquo", "”"), ("middot", "·"), ("bull", "•"), ("copy", "©"), ("reg", "®"), ("trade", "™"), ("laquo", "«"), ("raquo", "»"), ("eacute", "é"), ("egrave", "è"), ("agrave", "à"),
        ("ccedil", "ç"), ("ntilde", "ñ"), ("aacute", "á"), ("iacute", "í"), ("oacute", "ó"), ("uacute", "ú"), ("atilde", "ã"), ("otilde", "õ"), ("ouml", "ö"), ("uuml", "ü"), ("euro", "€"),
    ];
    known.iter().find(|k| k.0 == name).map(|k| k.1.into())
}

fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out += &rest[..at];
        rest = &rest[at..];
        let found = rest.find(';').filter(|n| *n < 12).and_then(|n| Some((entity(&rest[1..n])?, n + 1)));
        let (text, len) = found.unwrap_or(("&".into(), 1));
        out += &text;
        rest = &rest[len..];
    }
    out + rest
}

/// Text without tags, scripts and styles, on one line.
pub fn plain(html: &str, most: usize) -> String {
    let low = html.to_ascii_lowercase();
    let mut out = String::new();
    let mut at = 0;
    while let Some(open) = html[at..].find('<').map(|n| at + n) {
        out += &html[at..open];
        let tag = &low[open + 1..];
        if !tag.starts_with(|c: char| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?')) {
            out.push('<');
            at = open + 1;
            continue;
        }
        let end = if let Some(name) = ["script", "style"].into_iter().find(|n| tag.starts_with(n)) {
            low[open..].find(&format!("</{name}")).and_then(|n| low[open + n..].find('>').map(|m| open + n + m + 1))
        } else if tag.starts_with("!--") {
            low[open..].find("-->").map(|n| open + n + 3)
        } else {
            low[open..].find('>').map(|n| open + n + 1)
        };
        out.push(' ');
        at = end.unwrap_or(html.len());
    }
    out += &html[at..];
    line(&unescape(&out), most)
}

fn read_when(text: &str) -> Option<i64> {
    use chrono::{DateTime, NaiveDate};
    let text = text.trim();
    let at = DateTime::parse_from_rfc3339(text).or_else(|_| DateTime::parse_from_rfc2822(text)).map(|d| d.timestamp_millis()).ok();
    // A wrong weekday makes the whole date unreadable, so it is left out.
    let at = at.or_else(|| DateTime::parse_from_rfc2822(text.split_once(", ")?.1).ok().map(|d| d.timestamp_millis()));
    at.or_else(|| NaiveDate::parse_from_str(text.get(..10)?, "%Y-%m-%d").ok().map(|d| d.and_hms_opt(12, 0, 0).unwrap_or_default().and_utc().timestamp_millis()))
}

fn attribute(e: &BytesStart, name: &str) -> Option<String> {
    let found = e.attributes().with_checks(false).flatten().find(|a| a.key.as_ref().eq_ignore_ascii_case(name.as_bytes()))?;
    Some(unescape(&String::from_utf8_lossy(&found.value)).trim().to_string())
}

/// The page as text, by what it says of itself.
fn decode(page: &Page) -> String {
    let head = String::from_utf8_lossy(&page.body[..page.body.len().min(1024)]).to_lowercase();
    let said = head.split_once("encoding=").or_else(|| head.split_once("charset=")).map(|h| h.1.trim_start_matches(['"', '\'']));
    let said = said.and_then(|h| h.split(['"', '\'', '>', ' ', ';', '?']).next()).unwrap_or_default();
    let by = |label: &str| encoding_rs::Encoding::for_label(label.as_bytes());
    by(&page.charset).or_else(|| by(said)).unwrap_or(encoding_rs::UTF_8).decode(&page.body).0.into_owned()
}

/// None when it is not a feed. References to other files are never followed: the reader does not know them.
pub fn parse(xml: &str) -> Option<Feed> {
    let mut reader = Reader::from_str(xml.trim_start_matches('\u{feff}').trim_start());
    reader.config_mut().check_end_names = false;
    let (mut feed, mut item): (Feed, Option<Item>) = Default::default();
    let mut path: Vec<String> = vec![];
    let mut text = String::new();
    let mut is_feed = false;
    // A long text and a short one can both be there: the summary is the short one.
    let mut long = String::new();
    loop {
        let event = match reader.read_event() {
            Ok(Event::Eof) | Err(_) => break,
            Ok(e) => e,
        };
        let name = |e: &BytesStart| String::from_utf8_lossy(e.name().as_ref()).to_lowercase();
        let (start, empty) = match &event {
            Event::Start(e) => (Some(e), false),
            Event::Empty(e) => (Some(e), true),
            _ => (None, false),
        };
        if let Some(e) = start {
            let name = name(e);
            if path.is_empty() {
                is_feed = matches!(name.as_str(), "rss" | "feed" | "rdf:rdf");
                if !is_feed {
                    return None;
                }
            }
            if matches!(name.as_str(), "item" | "entry") {
                item = Some(Item::default());
                long.clear();
            }
            if name == "link"
                && let Some(href) = attribute(e, "href")
                && attribute(e, "rel").is_none_or(|r| r == "alternate")
            {
                match &mut item {
                    Some(i) if i.url.is_empty() => i.url = href,
                    None if feed.site.is_empty() => feed.site = href,
                    _ => {}
                }
            }
            if !empty {
                path.push(name);
                text.clear();
            }
            continue;
        }
        match event {
            Event::Text(t) => text += &t.decode().unwrap_or_default(),
            Event::CData(t) => text += &String::from_utf8_lossy(&t),
            Event::GeneralRef(r) => {
                let name = String::from_utf8_lossy(&r).into_owned();
                text += &entity(&name).unwrap_or_else(|| format!("&{name};"));
            }
            Event::End(_) => {
                let name = path.pop().unwrap_or_default();
                let up = path.last().map(String::as_str).unwrap_or_default();
                let got = text.trim();
                match (&mut item, name.as_str()) {
                    (Some(_), "item" | "entry") => {
                        let mut i = item.take().unwrap_or_default();
                        if i.summary.is_empty() {
                            i.summary = plain(&long, 400);
                        }
                        if i.title.is_empty() {
                            i.title = clip(&i.summary, 80);
                        }
                        if !i.title.is_empty() || !i.url.is_empty() {
                            feed.items.push(i);
                        }
                    }
                    (Some(i), field) if matches!(up, "item" | "entry") => match field {
                        "title" => i.title = plain(got, 300),
                        "link" if i.url.is_empty() => i.url = got.into(),
                        "guid" if i.url.is_empty() && rules::is_address(got) => i.url = got.into(),
                        "description" | "summary" => i.summary = plain(got, 400),
                        "content:encoded" | "content" => long = got.into(),
                        "pubdate" | "published" | "dc:date" | "date" => i.at = read_when(got).or(i.at),
                        "updated" if i.at.is_none() => i.at = read_when(got),
                        _ => {}
                    },
                    (None, "title") if matches!(up, "channel" | "feed") => feed.title = plain(got, 120),
                    (None, "link") if up == "channel" && feed.site.is_empty() => feed.site = got.into(),
                    _ => {}
                }
                text.clear();
            }
            _ => {}
        }
    }
    is_feed.then_some(feed)
}

/// The first feed a web page names.
fn named_in(html: &str, base: &str) -> Option<String> {
    let low = html.to_ascii_lowercase();
    let mut from = 0;
    while let Some(at) = low[from..].find("<link").map(|n| from + n) {
        let end = low[at..].find('>').map_or(low.len(), |n| at + n);
        let tag = html[at + 1..end].trim_end_matches('/');
        let e = BytesStart::from_content(tag, 4);
        // Pages leave quotes out, which the checks of a well made document would refuse.
        let has = |name: &str| {
            e.html_attributes().with_checks(false).flatten().find(|a| a.key.as_ref().eq_ignore_ascii_case(name.as_bytes())).map(|a| unescape(&String::from_utf8_lossy(&a.value)).trim().to_string())
        };
        let kind = has("type").unwrap_or_default().to_ascii_lowercase();
        if has("rel").is_some_and(|r| r.to_ascii_lowercase().split_whitespace().any(|r| r == "alternate"))
            && (kind.contains("rss") || kind.contains("atom"))
            && let Some(url) = has("href").and_then(|h| url::Url::parse(base).ok()?.join(&h).ok())
        {
            return Some(url.into());
        }
        from = end;
    }
    None
}

fn absolute(base: &str, link: &str) -> String {
    let joined = url::Url::parse(base).and_then(|b| b.join(link.trim())).map(String::from).unwrap_or_default();
    if rules::is_address(&joined) { joined } else { String::new() }
}

/// The feed at an address or the one the page there names, its own address, and where that led.
fn fetch(url: &str, reach: Reach) -> Out<([String; 2], Feed)> {
    let page = net::get(url, BODY_MOST, net::WAIT, reach)?;
    let text = decode(&page);
    let (own, page, mut feed) = match parse(&text) {
        Some(feed) => (url.trim().to_string(), page, feed),
        None => {
            let next = named_in(&text, &page.url).ok_or_else(|| user("error.no_feed"))?;
            let page = net::get(&next, BODY_MOST, net::WAIT, reach)?;
            let feed = parse(&decode(&page)).ok_or_else(|| user("error.no_feed"))?;
            (next, page, feed)
        }
    };
    feed.site = absolute(&page.url, &feed.site);
    for i in &mut feed.items {
        i.url = absolute(&page.url, &i.url);
    }
    if feed.title.is_empty() {
        feed.title = url::Url::parse(&page.url).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_default();
    }
    feed.items.sort_by_key(|i| std::cmp::Reverse(i.at));
    feed.items.truncate(ITEMS_MOST);
    Ok(([own, page.url], feed))
}

// ---------- what is kept ----------

/// Items keep their id while the feed still has them.
fn keep(cx: &Cx, id: i64, feed: &Feed) -> Out<()> {
    cx.execute("UPDATE feeds SET site = ?2, fetched = ?3, error = NULL WHERE id = ?1", (id, &feed.site, cx.now))?;
    let mut old: Vec<(i64, String, String)> = db::all(cx, "SELECT id, url, title FROM feed_items WHERE feed_id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    for (n, i) in feed.items.iter().enumerate() {
        // Without a time of its own an item gets one no other has, so that pages do not cut between equals.
        let made_up = cx.now - n as i64;
        match old.iter().position(|(_, url, title)| if i.url.is_empty() { *title == i.title } else { *url == i.url }) {
            Some(at) => {
                cx.execute("UPDATE feed_items SET title = ?2, summary = ?3, at = coalesce(?4, at) WHERE id = ?1", (old.remove(at).0, &i.title, &i.summary, i.at))?;
            }
            None => {
                cx.execute("INSERT INTO feed_items (feed_id, title, summary, url, at) VALUES (?1, ?2, ?3, ?4, ?5)", (id, &i.title, &i.summary, &i.url, i.at.unwrap_or(made_up)))?;
            }
        }
    }
    for (gone, ..) in old {
        cx.execute("DELETE FROM feed_items WHERE id = ?1", [gone])?;
    }
    Ok(())
}

/// The asked group, else the first, else a new one.
fn group(cx: &Cx, asked: &Value) -> Out<i64> {
    let asked = asked.as_i64().unwrap_or(0);
    let found = db::one(cx, "SELECT id FROM feed_groups ORDER BY id <> ?1, pos, id LIMIT 1", [asked], |r| r.get(0))?;
    if let Some(id) = found {
        return Ok(id);
    }
    cx.execute("INSERT INTO feed_groups (name, pos) VALUES (?1, 0)", [cx.t("feeds.mine")])?;
    Ok(cx.last_insert_rowid())
}

fn insert(cx: &Cx, url: &str, title: &str, into: &Value) -> Out<i64> {
    if db::count(cx, "SELECT count(*) FROM feeds", [])? >= FEEDS_MOST {
        return Err(user("error.full"));
    }
    if db::count(cx, "SELECT count(*) FROM feeds WHERE url = ?1", [url])? > 0 {
        return Err(user("error.same_feed"));
    }
    let to = group(cx, into)?;
    cx.execute("INSERT INTO feeds (group_id, url, title) VALUES (?1, ?2, ?3)", (to, url, line(title, 120)))?;
    Ok(cx.last_insert_rowid())
}

pub fn add(app: &App, args: &Value) -> Rpc {
    let mut asked = args["url"].as_str().unwrap_or_default().trim().to_string();
    if !asked.contains("://") && asked.contains('.') && !asked.contains(char::is_whitespace) {
        asked = format!("https://{asked}");
    }
    let known = |url: &str| app.read(|cx| Ok(db::count(cx, "SELECT count(*) FROM feeds WHERE url = ?1", [url])? > 0));
    if known(&asked)? {
        return Err(user("error.same_feed"));
    }
    let ([url, led], feed) = fetch(&asked, app.reach)?;
    if known(&led)? {
        return Err(user("error.same_feed"));
    }
    app.write(|cx| {
        let id = insert(cx, &url, &feed.title, &args["group"])?;
        keep(cx, id, &feed)?;
        Ok(json!({ "id": id, "title": feed.title }))
    })
}

/// Adds the feeds a list names. They are read by the next refresh.
fn opml(cx: &Cx, args: &Value) -> Rpc {
    let text = args["text"].as_str().unwrap_or_default();
    let mut reader = Reader::from_str(text.trim_start_matches('\u{feff}').trim_start());
    reader.config_mut().check_end_names = false;
    let (mut is_opml, mut n, mut left) = (false, 0, 0);
    loop {
        match reader.read_event() {
            Ok(Event::Eof) | Err(_) => break,
            Ok(Event::Start(e) | Event::Empty(e)) => {
                is_opml |= e.name().as_ref().eq_ignore_ascii_case(b"opml");
                if !is_opml || !e.name().as_ref().eq_ignore_ascii_case(b"outline") {
                    continue;
                }
                let Some(url) = attribute(&e, "xmlUrl") else { continue };
                let title = attribute(&e, "title").or_else(|| attribute(&e, "text")).filter(|t| !t.is_empty()).unwrap_or_else(|| url.clone());
                match if rules::is_address(&url) { insert(cx, &url, &title, &args["group"]) } else { Err(user("error.address")) } {
                    Ok(_) => n += 1,
                    Err(Fault(_, why)) if why == "error.storage" => return Err(user(why)),
                    Err(_) => left += 1,
                }
            }
            _ => {}
        }
    }
    if is_opml { Ok(json!({ "n": n, "left_out": left })) } else { Err(user("error.opml")) }
}

/// Reads the asked feeds again, or all. One that fails keeps what it had. This is no change the screens have to follow.
pub fn refresh(app: &App, args: &Value) -> Rpc {
    let asked = ids(&args["ids"]);
    let all: Vec<(i64, String)> = db::all(&app.db()?, "SELECT id, url FROM feeds ORDER BY id", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let list: Vec<(i64, String)> = all.into_iter().filter(|f| args["ids"].is_null() || asked.contains(&f.0)).collect();
    let mut failed = vec![];
    for some in list.chunks(AT_ONCE) {
        let got: Vec<(i64, Out<([String; 2], Feed)>)> = std::thread::scope(|s| {
            let jobs: Vec<_> = some.iter().map(|(id, url)| (*id, s.spawn(|| fetch(url, app.reach)))).collect();
            jobs.into_iter().map(|(id, j)| (id, j.join().unwrap_or_else(|_| Err(user("error.failed"))))).collect()
        });
        app.quiet(|cx| {
            for (id, got) in &got {
                match got {
                    // The feed may be gone by now.
                    Ok((_, feed)) if db::count(cx, "SELECT count(*) FROM feeds WHERE id = ?1", [id])? > 0 => keep(cx, *id, feed)?,
                    Ok(_) => {}
                    Err(e) => {
                        cx.execute("UPDATE feeds SET error = ?2 WHERE id = ?1", (id, &e.1))?;
                        failed.push(*id);
                    }
                }
            }
            Ok(())
        })?;
    }
    Ok(json!({ "failed": failed }))
}

pub fn list(cx: &Cx) -> Rpc {
    let feeds: Vec<(i64, Value)> = db::all(cx, "SELECT group_id, id, title, url, site, fetched, error FROM feeds ORDER BY id", [], |r| {
        Ok((r.get(0)?, json!({ "id": r.get::<_, i64>(1)?, "title": r.get::<_, String>(2)?, "url": r.get::<_, String>(3)?, "site": r.get::<_, String>(4)?, "fetched": r.get::<_, Option<i64>>(5)?, "error": r.get::<_, Option<String>>(6)? })))
    })?;
    let groups = db::all(cx, "SELECT id, name FROM feed_groups ORDER BY pos, id", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    let of = |g: i64| feeds.iter().filter(|f| f.0 == g).map(|f| f.1.clone()).collect::<Vec<_>>();
    Ok(json!({ "groups": groups.iter().map(|(id, name)| json!({ "id": id, "name": name, "feeds": of(*id) })).collect::<Vec<_>>() }))
}

/// Before the item with this id, or before this moment.
pub fn items(cx: &Cx, args: &Value) -> Rpc {
    const FIRST_MOMENT: i64 = 100_000_000_000;
    let (mut at, mut last) = (i64::MAX, i64::MAX);
    match args["before"].as_i64() {
        Some(moment) if moment > FIRST_MOMENT => (at, last) = (moment, 0),
        Some(id) => (at, last) = db::one(cx, "SELECT at, id FROM feed_items WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?.unwrap_or((at, last)),
        None => {}
    }
    let sql = "SELECT i.id, i.feed_id, i.title, i.summary, i.url, i.at FROM feed_items i JOIN feeds f ON f.id = i.feed_id
        WHERE (?1 IS NULL OR f.id = ?1) AND (?2 IS NULL OR f.group_id = ?2) AND (i.at < ?3 OR (i.at = ?3 AND i.id < ?4)) ORDER BY i.at DESC, i.id DESC LIMIT ?5";
    let mut found = db::all(cx, sql, (args["feed"].as_i64(), args["group"].as_i64(), at, last, PAGE as i64 + 1), |r| {
        let at: i64 = r.get(5)?;
        Ok(json!({ "id": r.get::<_, i64>(0)?, "feed": r.get::<_, i64>(1)?, "title": r.get::<_, String>(2)?, "summary": r.get::<_, String>(3)?, "url": r.get::<_, String>(4)?,
            "at": at, "date": when::date_of(at, cx.tz), "time": when::time_of(at, cx.tz) }))
    })?;
    let more = found.len() > PAGE;
    found.truncate(PAGE);
    Ok(json!({ "items": found, "more": more }))
}

pub fn group_save(cx: &Cx, args: &Value) -> Rpc {
    let name = name_of(args, 60)?;
    if let Some(id) = args["id"].as_i64() {
        if cx.execute("UPDATE feed_groups SET name = ?2 WHERE id = ?1", (id, name))? == 0 {
            return Err(user("error.gone"));
        }
        return Ok(json!({ "id": id }));
    }
    if db::count(cx, "SELECT count(*) FROM feed_groups", [])? >= GROUPS_MOST {
        return Err(user("error.full"));
    }
    cx.execute("INSERT INTO feed_groups (name, pos) VALUES (?1, (SELECT coalesce(max(pos), 0) + 1 FROM feed_groups))", [name])?;
    Ok(json!({ "id": cx.last_insert_rowid() }))
}

pub fn call(app: &App, name: &str, args: &Value) -> Rpc {
    let id = args["id"].as_i64();
    match name {
        "feeds" => app.read(list),
        "feed.items" => app.read(|cx| items(cx, args)),
        "feed.add" => add(app, args),
        "feed.refresh" => refresh(app, args),
        "feed.opml" => app.write(|cx| opml(cx, args)),
        "feed.group" => app.write(|cx| group_save(cx, args)),
        "feed.group_delete" => app.write(|cx| cx.execute("DELETE FROM feed_groups WHERE id = ?1", [id]).map(|_| json!({})).map_err(Fault::from)),
        _ => app.write(|cx| cx.execute("DELETE FROM feeds WHERE id = ?1", [id]).map(|_| json!({})).map_err(Fault::from)),
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::tests::{call, fails, seoul};
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// Serves these pages on this computer: `(path, content type, body)`. A body that is an address sends there.
    pub fn serve(pages: Vec<(&'static str, &'static str, String)>) -> String {
        let at = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", at.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in at.incoming() {
                let mut stream = stream.unwrap();
                let mut asked = [0; 2048];
                let n = stream.read(&mut asked).unwrap_or(0);
                let path = String::from_utf8_lossy(&asked[..n]).split(' ').nth(1).unwrap_or_default().to_string();
                let reply = match pages.iter().find(|p| p.0 == path) {
                    Some((_, "to", to)) => format!("HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
                    Some((_, kind, body)) => format!("HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()),
                    None => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(),
                };
                let _ = stream.write_all(reply.as_bytes());
            }
        });
        base
    }

    const RSS: &str = r#"<?xml version="1.0"?><!DOCTYPE rss [<!ENTITY x SYSTEM "file:///etc/passwd">]>
<rss version="2.0" xmlns:content="c" xmlns:media="m"><channel><title>빵 &amp; 버터</title><link>https://example.com</link><image><title>logo</title></image>
<item><title>첫 &lt;b&gt;글&lt;/b&gt; &x;</title><link>/a</link><description><![CDATA[<p>요약 <script>bad()</script>&amp; 둘</p>]]></description><pubDate>Tue, 29 Dec 2026 09:00:00 +0900</pubDate><media:title>other</media:title></item>
<item><title>B</title><guid>https://example.com/b</guid><content:encoded>긴 글</content:encoded><pubDate>Mon, 30 Dec 2026 09:00:00 GMT</pubDate></item></channel></rss>"#;
    const ATOM: &str = r#"<feed xmlns="http://www.w3.org/2005/Atom"><title type="html">A</title><link rel="self" href="https://e.com/self"/><link href="https://e.com/"/>
<entry><title>T</title><link rel="alternate" href="https://e.com/t"/><updated>2026-12-29T00:00:00Z</updated><summary>S</summary></entry></feed>"#;

    #[test]
    fn reads_rss_and_atom_as_text() {
        let f = parse(RSS).unwrap();
        assert_eq!((f.title.as_str(), f.site.as_str(), f.items.len()), ("빵 & 버터", "https://example.com", 2));
        assert_eq!((f.items[0].title.as_str(), f.items[0].summary.as_str()), ("첫 글 &x;", "요약 & 둘"));
        assert_eq!((f.items[1].url.as_str(), f.items[1].summary.as_str()), ("https://example.com/b", "긴 글"));
        assert!(f.items[1].at > f.items[0].at, "a wrong weekday does not matter");
        let f = parse(ATOM).unwrap();
        assert_eq!((f.title.as_str(), f.site.as_str(), f.items[0].url.as_str(), f.items[0].at.is_some()), ("A", "https://e.com/", "https://e.com/t", true));
        assert!(parse("<html><body>a</body></html>").is_none() && parse("plain").is_none());
        assert_eq!(plain("1 < 2 <br>&nbsp;<!-- x > y -->&#39;a&#39;", 99), "1 < 2 'a'");
    }

    #[test]
    fn finds_refreshes_and_forgets_feeds() {
        let mut app = seoul();
        let page = "<html><head><link rel=stylesheet href=a.css><LINK REL='alternate' type=\"application/rss+xml\" href=\"/feed?a=1&amp;b=2\"></head></html>";
        let base = serve(vec![("/", "text/html", page.into()), ("/feed?a=1&b=2", "application/rss+xml", RSS.into()), ("/none", "text/html", "<html></html>".into()), ("/old", "to", "/feed?a=1&b=2".into()), ("/in", "to", "file:///etc/passwd".into())]);
        assert_eq!(fails(&app, "feed.add", json!({ "url": base })), "error.private_address");
        std::sync::Arc::get_mut(&mut app).unwrap().reach = Reach::Anywhere;
        let added = call(&app, "feed.add", json!({ "url": base, "group": null }));
        assert_eq!(added["title"], "빵 & 버터");
        assert_eq!(fails(&app, "feed.add", json!({ "url": format!("{base}/old") })), "error.same_feed");
        assert_eq!(fails(&app, "feed.add", json!({ "url": format!("{base}/none") })), "error.no_feed");
        assert_eq!(fails(&app, "feed.add", json!({ "url": format!("{base}/in") })), "error.network");
        assert_eq!(fails(&app, "feed.add", json!({ "url": "a b" })), "error.address");
        let items = call(&app, "feed.items", json!({}));
        assert_eq!((items["items"].as_array().unwrap().len(), &items["items"][1]["url"], &items["items"][1]["time"]), (2, &json!(format!("{base}/a")), &json!("09:00")));
        let older = call(&app, "feed.items", json!({ "before": items["items"][0]["id"] }));
        assert_eq!((older["items"].as_array().unwrap().len(), &older["more"]), (1, &json!(false)));
        let list = format!("<opml version='1.0'><body><outline text='g'><outline text='Gone' xmlUrl='{base}/gone'/><outline xmlUrl='{base}/feed?a=1&amp;b=2'/><outline xmlUrl='ftp://a'/></outline></body></opml>");
        assert_eq!(call(&app, "feed.opml", json!({ "text": list })), json!({ "n": 1, "left_out": 2 }));
        assert_eq!(fails(&app, "feed.opml", json!({ "text": "<html/>" })), "error.opml");
        let failed = call(&app, "feed.refresh", json!({}))["failed"].clone();
        assert_eq!(failed.as_array().unwrap().len(), 1, "one that fails does not stop the others");
        assert_eq!(call(&app, "feed.items", json!({}))["items"], items["items"], "the same items keep their ids");
        let groups = call(&app, "feeds", json!({}))["groups"].clone();
        assert_eq!((&groups[0]["name"], &groups[0]["feeds"][1]["error"]), (&json!("내 묶음"), &json!("error.network")));
        call(&app, "feed.group_delete", json!({ "id": groups[0]["id"] }));
        assert_eq!(call(&app, "feed.items", json!({}))["items"], json!([]));
        assert_eq!(call(&app, "feed.group", json!({ "name": "new" }))["id"].as_i64().is_some(), true);
    }

    /// Reads the real addresses: `cargo test explore -- --ignored`.
    #[test]
    #[ignore]
    fn every_feed_to_explore_answers() {
        for feed in explore().as_array().unwrap().iter().flat_map(|t| t["feeds"].as_array().unwrap().clone()) {
            let (url, f) = fetch(feed["url"].as_str().unwrap(), Reach::Public).unwrap_or_else(|e| panic!("{feed}: {e:?}"));
            println!("{url:?} | {} | {} | {:?}", f.title, f.items.len(), f.items.first().map(|i| (&i.title, i.at)));
            assert!(!f.items.is_empty() && f.items[0].at.is_some());
        }
    }
}
