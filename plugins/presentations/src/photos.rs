//! Photos of Wikimedia Commons that may be used by anyone.
use plugin_kit::rpc::{Out, user};
use plugin_kit::serde_json::{self, Value};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::Read;
use std::time::Duration;

const API: &str = "https://commons.wikimedia.org/w/api.php";
const PAGES: &str = "https://commons.wikimedia.org/w/rest.php/v1/search/page";
const MOST: usize = 24;
const SHORT_SIDE: u64 = 600;
const WIDE: u64 = 1280;
const WIDE_TEXT: &str = "1280";
const PAUSE: Duration = Duration::from_secs(3);

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Photo {
    pub title: String,
    /// The version 1280 px wide.
    pub url: String,
    /// About 320 px wide, for the list.
    pub small: String,
    pub w: u32,
    pub h: u32,
    pub author: String,
    pub license: String,
    /// The address of the photo's own page. The same photo has the same page.
    pub page: String,
}

/// Up to 24, the freest licenses first. Errors: `error.photo_busy`, `error.photo_offline`.
pub fn search(words: &str) -> Out<Vec<Photo>> {
    let words: String = words.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect();
    if words.is_empty() {
        return Ok(vec![]);
    }
    for turn in 0..2 {
        if turn > 0 {
            std::thread::sleep(PAUSE);
        }
        if let Some(found) = by_search(&words)? {
            return Ok(found);
        }
        // The search of the pages often answers while the one above is too busy.
        if let Some(found) = by_pages(&words)?.filter(|f| !f.is_empty()) {
            return Ok(found);
        }
    }
    Err(user("error.photo_busy"))
}

const ASKED: [(&str, &str); 7] = [
    ("action", "query"),
    ("format", "json"),
    ("formatversion", "2"),
    ("prop", "imageinfo"),
    ("iiprop", "url|size|mime|extmetadata"),
    ("iiextmetadatafilter", "Artist|LicenseShortName"),
    ("iiurlwidth", WIDE_TEXT),
];

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(15)).user_agent(crate::web::AGENT).build()
}

fn by_search(words: &str) -> Out<Option<Vec<Photo>>> {
    let words = format!("{words} filetype:bitmap");
    let search = [("generator", "search"), ("gsrnamespace", "6"), ("gsrlimit", "50"), ("gsrsearch", &words)];
    Ok(heard(agent().get(API).query_pairs(ASKED).query_pairs(search).call())?.map(|a| photos(&a)))
}

/// Finds the names first and asks about them after, which is no search and so is never too busy.
fn by_pages(words: &str) -> Out<Option<Vec<Photo>>> {
    let words = format!("{words} filetype:bitmap");
    let Some(found) = heard(agent().get(PAGES).query_pairs([("q", words.as_str()), ("limit", "50")]).call())? else { return Ok(None) };
    let names = names(&found);
    if names.is_empty() {
        return Ok(Some(vec![]));
    }
    let titles = names.join("|");
    let form: Vec<(&str, &str)> = ASKED.into_iter().chain([("titles", titles.as_str())]).collect();
    Ok(heard(agent().post(API).send_form(&form))?.map(|a| photos(&in_order(a, &names))))
}

/// The names of the files among the pages that were found, best first.
fn names(found: &Value) -> Vec<String> {
    let all = found["pages"].as_array().into_iter().flatten().filter_map(|p| p["key"].as_str());
    all.filter(|k| k.starts_with("File:")).map(|k| k.replace('_', " ")).take(50).collect()
}

/// An answer about names comes in any order: gives each page its place among them.
fn in_order(mut answer: Value, names: &[String]) -> Value {
    for page in answer["query"]["pages"].as_array_mut().into_iter().flatten() {
        let at = names.iter().position(|n| page["title"] == n.as_str());
        page["index"] = at.unwrap_or(names.len()).into();
    }
    answer
}

/// What the service said, `None` when it is busy. Asked to slow down, nothing more is sent.
fn heard(answer: Result<ureq::Response, ureq::Error>) -> Out<Option<Value>> {
    let offline = || user("error.photo_offline");
    let body = match answer {
        Ok(r) => {
            let mut body = String::new();
            r.into_reader().take(4 * 1024 * 1024).read_to_string(&mut body).map_err(|_| offline())?;
            body
        }
        Err(ureq::Error::Status(429, _)) => return Err(user("error.photo_busy")),
        Err(ureq::Error::Status(500..=599, _)) => return Ok(None),
        Err(_) => return Err(offline()),
    };
    // Under load it also answers with nothing at all, or with an error inside a good answer.
    Ok(serde_json::from_str::<Value>(&body).ok().filter(|a| a["error"].is_null()))
}

fn photos(answer: &Value) -> Vec<Photo> {
    let mut found: Vec<(u8, i64, Photo)> = answer["query"]["pages"].as_array().into_iter().flatten().filter_map(photo).collect();
    found.sort_by_key(|(rank, index, _)| (*rank, *index));
    let mut seen = HashSet::new();
    found.into_iter().map(|(_, _, p)| p).filter(|p| seen.insert(p.page.clone())).take(MOST).collect()
}

fn photo(page: &Value) -> Option<(u8, i64, Photo)> {
    let info = &page["imageinfo"][0];
    let (w, h) = (info["width"].as_u64()?, info["height"].as_u64()?);
    if !matches!(info["mime"].as_str()?, "image/jpeg" | "image/png" | "image/webp") || w.min(h) < SHORT_SIDE {
        return None;
    }
    let license = text_of(info["extmetadata"]["LicenseShortName"]["value"].as_str()?);
    let rank = rank(&license)?;
    let full = bare(info["url"].as_str()?);
    // A narrow one is given as it is, with a size it does not have.
    let (url, w, h) = if w > WIDE { (bare(info["thumburl"].as_str()?), WIDE, info["thumbheight"].as_u64()?) } else { (full.clone(), w, h) };
    let name = page["title"].as_str()?;
    let title = name.split_once(':').map_or(name, |(_, n)| n);
    let title = title.rsplit_once('.').map_or(title, |(n, _)| n).replace('_', " ");
    let photo = Photo {
        title,
        small: small(&full).unwrap_or_else(|| url.clone()),
        url,
        w: u32::try_from(w).ok()?,
        h: u32::try_from(h).ok()?,
        author: author(info["extmetadata"]["Artist"]["value"].as_str().unwrap_or_default()),
        license,
        page: info["descriptionurl"].as_str()?.into(),
    };
    Some((rank, page["index"].as_i64().unwrap_or(i64::MAX), photo))
}

/// 0 for the ones that ask for nothing or a name, 1 for the ones that ask to share alike, `None` for every other.
fn rank(license: &str) -> Option<u8> {
    let l = license.to_lowercase().replace('-', " ");
    let first = |s: &str| l == s || l.starts_with(&format!("{s} "));
    if first("public domain") || first("cc0") || l == "pd" {
        Some(0)
    } else if l.contains(" nc") || l.contains(" nd") {
        None
    } else if first("cc by sa") {
        Some(1)
    } else {
        first("cc by").then_some(0)
    }
}

/// Without the note about where it was found.
fn bare(url: &str) -> String {
    url.split('?').next().unwrap_or_default().into()
}

/// `…/commons/a/ab/Name.jpg` has its small version at `…/commons/thumb/a/ab/Name.jpg/330px-Name.jpg`. Only some widths exist.
fn small(full: &str) -> Option<String> {
    let (_, path) = full.split_once("/wikipedia/commons/")?;
    let name = path.rsplit('/').next()?;
    Some(format!("https://upload.wikimedia.org/wikipedia/commons/thumb/{path}/330px-{name}"))
}

fn text_of(html: &str) -> String {
    let doc = scraper::Html::parse_fragment(html);
    let hidden = |t: &str| t.trim().is_empty();
    let words: Vec<&str> = doc.root_element().text().filter(|t| !hidden(t)).flat_map(str::split_whitespace).collect();
    words.join(" ").replace(" ,", ",")
}

fn author(html: &str) -> String {
    let name = text_of(html);
    if matches!(name.to_lowercase().as_str(), "unknown" | "unknown author" | "unknown author unknown author" | "anonymous") {
        return String::new();
    }
    if name.chars().count() > 80 { name.chars().take(79).chain(['…']).collect() } else { name }
}

#[cfg(test)]
mod tests {
    use super::*;
    use plugin_kit::serde_json::json;

    fn page(index: i64, mime: &str, size: (u64, u64), license: &str) -> Value {
        let name = format!("Cup_{index}.jpg");
        let full = format!("https://upload.wikimedia.org/wikipedia/commons/a/ab/{name}?utm=x");
        json!({ "title": format!("File:Cup {index}.jpg"), "index": index, "imageinfo": [{ "width": size.0, "height": size.1, "mime": mime, "url": full, "thumbheight": 960,
            "thumburl": format!("https://thumb.wikimedia.org/wikipedia/commons/thumb/a/ab/{name}/1280px-{name}?utm=x"), "descriptionurl": format!("https://commons.wikimedia.org/wiki/File:{name}"),
            "extmetadata": { "LicenseShortName": { "value": license }, "Artist": { "value": "<a href=\"//x\">Kim &amp; Lee</a>" } } }] })
    }

    #[test]
    fn only_photos_anyone_may_use_the_freest_first() {
        let big = (4000, 3000);
        let answer = json!({ "query": { "pages": [
            page(1, "image/jpeg", big, "CC BY-SA 4.0"), page(2, "image/jpeg", big, "CC BY 2.0"), page(3, "image/svg+xml", big, "CC0"), page(4, "image/tiff", big, "CC0"), page(5, "image/jpeg", (4000, 599), "CC0"),
            page(6, "image/jpeg", big, "CC BY-NC 2.0"), page(7, "image/jpeg", big, "GFDL"), page(8, "image/png", (900, 600), "Public domain"), page(8, "image/png", (900, 600), "Public domain"), page(9, "image/jpeg", big, "Copyrighted free use"),
        ] } });
        let found = photos(&answer);
        assert_eq!(found.iter().map(|p| p.title.as_str()).collect::<Vec<_>>(), ["Cup 2", "Cup 8", "Cup 1"]);
        assert_eq!((found[0].url.as_str(), found[0].w, found[0].h), ("https://thumb.wikimedia.org/wikipedia/commons/thumb/a/ab/Cup_2.jpg/1280px-Cup_2.jpg", 1280, 960));
        assert_eq!((found[1].url.as_str(), found[1].w), ("https://upload.wikimedia.org/wikipedia/commons/a/ab/Cup_8.jpg", 900));
        assert_eq!(found[0].small, "https://upload.wikimedia.org/wikipedia/commons/thumb/a/ab/Cup_2.jpg/330px-Cup_2.jpg");
        assert_eq!((found[0].author.as_str(), found[0].license.as_str()), ("Kim & Lee", "CC BY 2.0"));
        assert!(photos(&json!({ "batchcomplete": true })).is_empty());
    }

    #[test]
    fn names_found_first_keep_their_order() {
        let found = json!({ "pages": [{ "key": "File:Cup_7.jpg" }, { "key": "Coffee" }, { "key": "File:Cup_2.jpg" }] });
        let names = names(&found);
        assert_eq!(names, ["File:Cup 7.jpg", "File:Cup 2.jpg"]);
        let page = |i| page(i, "image/jpeg", (4000, 3000), "CC0");
        let answer = in_order(json!({ "query": { "pages": [page(2), page(7)] } }), &names);
        assert_eq!(photos(&answer).iter().map(|p| p.title.as_str()).collect::<Vec<_>>(), ["Cup 7", "Cup 2"]);
    }

    #[test]
    fn busy_is_told_apart_from_asked_to_stop() {
        let say = |status, body: &str| {
            let r = ureq::Response::new(status, "x", body).unwrap();
            heard(if status < 400 { Ok(r) } else { Err(ureq::Error::Status(status, r)) })
        };
        assert_eq!(say(200, "{\"a\":1}").unwrap(), Some(json!({ "a": 1 })));
        assert_eq!(say(200, "").unwrap(), None);
        assert_eq!(say(200, "{\"error\":{\"code\":\"cirrussearch-too-busy-error\"}}").unwrap(), None);
        assert_eq!(say(503, "").unwrap(), None);
        assert_eq!(say(429, "").unwrap_err().1, "error.photo_busy");
        assert_eq!(say(403, "").unwrap_err().1, "error.photo_offline");
    }

    #[test]
    fn licenses() {
        for (l, want) in [("CC0", Some(0)), ("CC-BY-3.0", Some(0)), ("CC BY-SA 3.0 de", Some(1)), ("CC BY-ND 2.0", None), ("CC SA 1.0", None), ("No restrictions", None), ("Attribution", None), ("", None)] {
            assert_eq!(rank(l), want, "{l}");
        }
    }

    #[test]
    fn names_of_authors() {
        assert_eq!(author("<bdi><a href=x>Unknown author</a></bdi>"), "");
        assert_eq!(author("Ann, <a>Studio</a>"), "Ann, Studio");
        assert_eq!(author(&"가".repeat(200)).chars().count(), 80);
    }
}
