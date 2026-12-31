//! Titles and views of videos, from what YouTube gives without a key: oEmbed and the feed of a channel.
use crate::count;
use crate::net::{self, Lost, Reach};
use plugin_kit::rpc::{Out, user};
use plugin_kit::serde_json::{self, Value};
use std::time::{Duration, Instant};
use url::Url;

const SITE: &str = "https://www.youtube.com";
const HOSTS: [&str; 4] = ["youtube.com", "www.youtube.com", "m.youtube.com", "youtu.be"];
/// The feed answers 503 more often than not.
const AGAIN: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(3)];
/// All tries for one channel together; the app gives a call 120 seconds.
const WHOLE: Duration = Duration::from_secs(60);
const WEEK: i64 = 7 * 24 * 3600;
const BEST: usize = 10;
const FEW: usize = 3;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Video {
    pub title: String,
    pub channel: String,
    pub url: String,
    pub thumb: String,
    pub views: Option<i64>,
    pub times: Option<f64>,
    pub short: bool,
    /// Seconds since 1970.
    pub published: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum What {
    Video(String),
    Channel(String),
    Neither,
}

fn is_id(id: &str, long: usize) -> bool {
    id.len() == long && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn is_name(name: &str) -> bool {
    !name.is_empty() && name.chars().count() <= 100 && name.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | '·' | '%'))
}

/// The address of one video or one channel in its usual form.
pub fn what(text: &str) -> What {
    read_what(text).unwrap_or(What::Neither)
}

fn read_what(text: &str) -> Option<What> {
    let text = text.trim();
    if let Some(name) = text.strip_prefix('@') {
        return is_name(name).then(|| What::Channel(format!("{SITE}/@{name}")));
    }
    let url = if text.contains("://") { Url::parse(text) } else { Url::parse(&format!("https://{text}")) }.ok()?;
    let host = url.host_str().filter(|h| HOSTS.contains(h) && matches!(url.scheme(), "http" | "https"))?;
    let mut parts = url.path_segments()?.filter(|p| !p.is_empty());
    let (first, second) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
    let video = |id: &str| is_id(id, 11).then(|| What::Video(format!("{SITE}/watch?v={id}")));
    if host == "youtu.be" {
        return video(first);
    }
    match first {
        "watch" => video(&url.query_pairs().find(|(k, _)| k == "v")?.1),
        "live" | "embed" | "v" => video(second),
        "shorts" => is_id(second, 11).then(|| What::Video(format!("{SITE}/shorts/{second}"))),
        "channel" => channel_id(second).map(|id| What::Channel(format!("{SITE}/channel/{id}"))),
        "c" | "user" => is_name(second).then(|| What::Channel(format!("{SITE}/{first}/{second}"))),
        _ => first.strip_prefix('@').filter(|n| is_name(n)).map(|n| What::Channel(format!("{SITE}/@{n}"))),
    }
}

fn channel_id(text: &str) -> Option<&str> {
    Some(text).filter(|id| id.starts_with("UC") && is_id(id, 24))
}

pub fn is_short(url: &str) -> bool {
    matches!(what(url), What::Video(url) if url.contains("/shorts/"))
}

fn id_of(url: &str) -> &str {
    url.rsplit(['/', '=']).next().unwrap_or_default()
}

/// Where the answers come from and how long to wait between tries. Tests bring their own.
struct From<'a> {
    site: &'a str,
    reach: Reach,
    again: [Duration; 2],
}

const YOUTUBE: From = From { site: SITE, reach: Reach::Public, again: AGAIN };

impl From<'_> {
    fn get(&self, path: &str, until: Instant) -> Result<net::Page, Lost> {
        let mut waits = self.again.iter();
        loop {
            let left = until.saturating_duration_since(Instant::now()).min(net::WAIT);
            match (net::get(&format!("{}{path}", self.site), left, self.reach), waits.next()) {
                (Err(Lost::Busy), Some(wait)) if Instant::now() + *wait < until => std::thread::sleep(*wait),
                (got, _) => return got,
            }
        }
    }

    fn channel(&self, address: &str) -> Out<(String, Vec<Video>)> {
        let (until, lost) = (Instant::now() + WHOLE, || user("error.channel_read"));
        let path = address.strip_prefix(SITE).unwrap_or_default();
        let id = match path.strip_prefix("/channel/") {
            Some(id) => id.to_string(),
            None => {
                let page = self.get(path, until).map_err(|_| lost())?;
                feed_id(&String::from_utf8_lossy(&page.body)).ok_or_else(lost)?
            }
        };
        let page = self.get(&format!("/feeds/videos.xml?channel_id={id}"), until).map_err(|_| lost())?;
        feed(&String::from_utf8_lossy(&page.body), now()).ok_or_else(lost)
    }

    fn video(&self, url: &str) -> Out<Video> {
        let asked: String = url::form_urlencoded::byte_serialize(url.as_bytes()).collect();
        let page = self.get(&format!("/oembed?url={asked}&format=json"), Instant::now() + WHOLE)?;
        let (mut video, channel) = embedded(&page.body, url).ok_or_else(|| user("error.network"))?;
        // Views are an extra: without the feed the video still has its title.
        if let What::Channel(address) = what(&channel)
            && let Ok((_, videos)) = self.channel(&address)
            && let Some(same) = videos.into_iter().find(|v| id_of(&v.url) == id_of(url))
        {
            (video.views, video.times, video.published) = (same.views, same.times, same.published);
            video.short |= same.short;
        }
        Ok(video)
    }
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// What oEmbed says of a video, and the address of its channel.
fn embedded(body: &[u8], url: &str) -> Option<(Video, String)> {
    let said: Value = serde_json::from_slice(body).ok()?;
    let part = |key: &str| said[key].as_str().unwrap_or_default().trim().to_string();
    let title = Some(part("title")).filter(|t| !t.is_empty())?;
    let thumb = Some(part("thumbnail_url")).filter(|t| t.starts_with("https://")).unwrap_or_default();
    Some((Video { title, channel: part("author_name"), url: url.to_string(), thumb, short: is_short(url), ..Video::default() }, part("author_url")))
}

/// The channel a page belongs to, by the feed it names.
fn feed_id(page: &str) -> Option<String> {
    let page = scraper::Html::parse_document(page);
    let pick = |css: &str, mark: &str| {
        let css = scraper::Selector::parse(css).expect("a fixed selector");
        page.select(&css).filter_map(|link| link.attr("href")?.split_once(mark)).find_map(|(_, id)| channel_id(id.split(['&', '/', '?']).next()?).map(str::to_string))
    };
    pick("link[type='application/rss+xml']", "channel_id=").or_else(|| pick("link[rel='canonical']", "/channel/"))
}

/// The name of a channel and its latest videos, newest first.
fn feed(xml: &str, now: i64) -> Option<(String, Vec<Video>)> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| eprintln!("feed: {e}")).ok()?;
    let root = Some(doc.root_element()).filter(|r| r.has_tag_name((ATOM, "feed")))?;
    let text = |of: roxmltree::Node, name: &str| of.children().find(|c| c.tag_name().name() == name).and_then(|c| c.text()).unwrap_or_default().trim().to_string();
    let name = text(root, "title");
    let one = |entry: roxmltree::Node| {
        let attr = |tag: &str, key: &str| entry.descendants().find(|n| n.tag_name().name() == tag).and_then(|n| n.attribute(key)).unwrap_or_default().to_string();
        let link = attr("link", "href");
        let What::Video(url) = what(&link) else { return None };
        Some(Video {
            title: text(entry, "title"),
            channel: name.clone(),
            thumb: Some(attr("thumbnail", "url")).filter(|t| t.starts_with("https://")).unwrap_or_default(),
            views: attr("statistics", "views").parse().ok(),
            times: None,
            short: is_short(&url),
            published: chrono::DateTime::parse_from_rfc3339(&text(entry, "published")).ok().map(|t| t.timestamp()),
            url,
        })
    };
    let mut videos: Vec<Video> = root.children().filter(|c| c.has_tag_name((ATOM, "entry"))).filter_map(one).filter(|v| !v.title.is_empty()).collect();
    weigh(&mut videos, now);
    Some((name, videos))
}

const ATOM: &str = "http://www.w3.org/2005/Atom";

fn weigh(videos: &mut [Video], now: i64) {
    let settled: Vec<Option<i64>> = videos.iter().map(|v| v.views.filter(|_| v.published.is_some_and(|p| now - p >= WEEK))).collect();
    for (at, video) in videos.iter_mut().enumerate() {
        let others: Vec<i64> = settled.iter().enumerate().filter(|(i, _)| *i != at).filter_map(|(_, v)| *v).collect();
        video.times = video.views.and_then(|v| count::times(v, &others));
    }
}

pub fn video(url: &str) -> Out<Video> {
    match what(url) {
        What::Video(url) => YOUTUBE.video(&url),
        _ => Err(user("error.address")),
    }
}

pub fn channel(text: &str) -> Out<(String, Vec<Video>)> {
    match what(text) {
        What::Channel(address) => YOUTUBE.channel(&address),
        _ => Err(user("error.address")),
    }
}

/// The videos worth learning from, the strongest first, and whether ones with fewer views had to be let in.
pub fn best(videos: &[Video], min_views: i64, shorts: bool) -> (Vec<Video>, bool) {
    let mut all: Vec<Video> = videos.iter().filter(|v| shorts || !v.short).cloned().collect();
    let seen = |v: &Video| v.views.unwrap_or(0) >= min_views;
    let enough = all.iter().filter(|v| seen(v)).count();
    let few = enough < FEW && enough < all.len();
    if !few {
        all.retain(seen);
    }
    all.sort_by(|a, b| b.times.unwrap_or(-1.0).total_cmp(&a.times.unwrap_or(-1.0)));
    all.truncate(BEST);
    (all, few)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_798_675_200;
    const ID: &str = "UCabcdefghijklmnopqrstuv";

    fn xml(videos: &[(&str, i64, i64)]) -> String {
        let entry = |(at, (path, views, days)): (usize, &(&str, i64, i64))| {
            let day = chrono::DateTime::from_timestamp(NOW - days * 24 * 3600, 0).unwrap().to_rfc3339();
            format!("<entry><title>달걀 &amp; {at}</title><link rel=\"alternate\" href=\"https://www.youtube.com/{path}\"/><published>{day}</published><media:group><media:title>x</media:title><media:thumbnail url=\"https://i.ytimg.com/{at}.jpg\"/><media:community><media:statistics views=\"{views}\"/></media:community></media:group></entry>")
        };
        let entries: String = videos.iter().enumerate().map(entry).collect();
        format!("<?xml version=\"1.0\"?><feed xmlns:media=\"http://search.yahoo.com/mrss/\" xmlns=\"http://www.w3.org/2005/Atom\"><title>느린 식탁</title><link rel=\"alternate\" href=\"x\"/>{entries}</feed>")
    }

    const SOME: [(&str, i64, i64); 6] = [("watch?v=aaaaaaaaaa1", 74_000, 1), ("watch?v=aaaaaaaaaa2", 9_000, 10), ("shorts/aaaaaaaaaa3", 10_000, 20), ("watch?v=aaaaaaaaaa4", 10_000, 30), ("watch?v=aaaaaaaaaa5", 50_000, 40), ("watch?v=aaaaaaaaaa6", 9_000_000, 6)];

    fn at(site: &str) -> From<'_> {
        From { site, reach: Reach::Anywhere, again: [Duration::from_millis(1); 2] }
    }

    #[test]
    fn tells_videos_from_channels() {
        let video = |text: &str| matches!(what(text), What::Video(u) if u == "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
        for text in ["https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=3s", "http://youtube.com/watch?list=a&v=dQw4w9WgXcQ", " https://m.youtube.com/watch?v=dQw4w9WgXcQ ", "youtu.be/dQw4w9WgXcQ?si=x", "https://www.youtube.com/live/dQw4w9WgXcQ"] {
            assert!(video(text), "{text}");
        }
        assert_eq!(what("https://youtube.com/shorts/dQw4w9WgXcQ?a=b"), What::Video("https://www.youtube.com/shorts/dQw4w9WgXcQ".into()));
        for (text, path) in [("@느린식탁", "@느린식탁"), ("https://www.youtube.com/@slow.table/videos", "@slow.table"), ("youtube.com/c/slow", "c/slow"), (&format!("https://www.youtube.com/channel/{ID}"), &format!("channel/{ID}"))] {
            assert_eq!(what(text), What::Channel(format!("https://www.youtube.com/{path}")), "{text}");
        }
        for text in ["", "@", "@a b", "@../x", "https://vimeo.com/1", "https://youtube.com.evil.example/watch?v=dQw4w9WgXcQ", "https://music.youtube.com/watch?v=dQw4w9WgXcQ", "https://www.youtube.com/watch?v=short", "https://www.youtube.com/", "ftp://youtu.be/dQw4w9WgXcQ", "https://www.youtube.com/channel/UCx"] {
            assert_eq!(what(text), What::Neither, "{text}");
        }
        assert!(is_short("https://youtube.com/shorts/dQw4w9WgXcQ") && !is_short("https://youtu.be/dQw4w9WgXcQ") && !is_short("https://e.com/shorts/dQw4w9WgXcQ"));
    }

    #[test]
    fn new_videos_do_not_move_the_middle() {
        let (name, videos) = feed(&xml(&SOME), NOW).unwrap();
        assert_eq!((name.as_str(), videos.len(), videos[0].title.as_str()), ("느린 식탁", 6, "달걀 & 0"));
        assert_eq!((videos[0].times, videos[1].times, videos[2].short, videos[0].published), (Some(7.4), None, true, Some(NOW - 24 * 3600)));
        assert_eq!(videos[0].thumb, "https://i.ytimg.com/0.jpg");
        assert_eq!(feed(&xml(&[]), NOW), Some(("느린 식탁".into(), vec![])));
        assert_eq!((feed("<html/>", NOW), feed("Error 503", NOW)), (None, None));
    }

    #[test]
    fn a_channel_is_tried_three_times() {
        let page = format!("<html><head><link rel=\"alternate\" type=\"application/rss+xml\" title=\"RSS\" href=\"https://www.youtube.com/feeds/videos.xml?channel_id={ID}\"></head></html>");
        let busy = || (503, String::new(), vec![]);
        let (site, asked) = net::serve(vec![(200, String::new(), page.clone().into_bytes()), busy(), busy(), (200, String::new(), xml(&SOME).into_bytes())]);
        assert_eq!(at(&site).channel("https://www.youtube.com/@slow").unwrap().1.len(), 6);
        assert_eq!(asked.iter().collect::<Vec<_>>()[..2], ["/@slow".to_string(), format!("/feeds/videos.xml?channel_id={ID}")]);
        let (site, asked) = net::serve(vec![busy(), busy(), busy()]);
        assert_eq!(at(&site).channel(&format!("https://www.youtube.com/channel/{ID}")).unwrap_err().1, "error.channel_read");
        assert_eq!(asked.iter().count(), 3);
        let (site, _asked) = net::serve(vec![(200, String::new(), b"<html>no feed</html>".to_vec())]);
        assert_eq!(at(&site).channel("https://www.youtube.com/@slow").unwrap_err().1, "error.channel_read");
        assert_eq!(channel("느린 식탁").unwrap_err().1, "error.address");
    }

    #[test]
    fn a_video_has_views_only_when_the_feed_has_it() {
        let said = format!("{{\"title\":\"여섯 번 삶은 달걀\",\"author_name\":\"느린 식탁\",\"author_url\":\"https://www.youtube.com/channel/{ID}\",\"thumbnail_url\":\"https://i.ytimg.com/a.jpg\"}}");
        let ok = |body: String| (200, String::new(), body.into_bytes());
        let (site, asked) = net::serve(vec![ok(said.clone()), ok(xml(&SOME))]);
        let video = at(&site).video("https://www.youtube.com/watch?v=aaaaaaaaaa1").unwrap();
        assert_eq!((video.title.as_str(), video.channel.as_str(), video.views), ("여섯 번 삶은 달걀", "느린 식탁", Some(74_000)));
        assert_eq!(asked.recv().unwrap(), "/oembed?url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3Daaaaaaaaaa1&format=json");
        let (site, _asked) = net::serve(vec![ok(said), (404, String::new(), vec![])]);
        let video = at(&site).video("https://www.youtube.com/watch?v=aaaaaaaaaa1").unwrap();
        assert_eq!((video.views, video.times), (None, None));
        let (site, _asked) = net::serve(vec![(404, String::new(), vec![])]);
        assert_eq!(at(&site).video("https://www.youtube.com/watch?v=aaaaaaaaaa1").unwrap_err().1, "error.network");
    }

    #[test]
    fn the_strongest_come_first() {
        let made = |n: usize, views: i64, short: bool| Video { title: n.to_string(), views: Some(views), times: Some(views as f64 / 1000.0), short, ..Video::default() };
        let videos: Vec<Video> = (0..15).map(|n| made(n, if n < 6 { 3_001 + n as i64 } else { 100 }, false)).collect();
        let (six, few) = best(&videos, 3_000, false);
        assert_eq!((six.len(), six[0].title.as_str(), few), (6, "5", false));
        assert_eq!((best(&videos[4..], 3_000, false).0.len(), best(&videos[4..], 3_000, false).1), (10, true));
        assert_eq!((best(&videos[..2], 3_000, false).0.len(), best(&videos[..2], 3_000, false).1), (2, false));
        assert_eq!(best(&[], 3_000, false), (vec![], false));
        let mixed = [made(1, 5_000, true), Video { times: None, ..made(2, 9_000, false) }, made(3, 4_000, false)];
        assert_eq!(best(&mixed, 0, false).0.iter().map(|v| v.title.as_str()).collect::<Vec<_>>(), ["3", "2"]);
        assert_eq!(best(&mixed, 0, true).0.len(), 3);
    }
}
