//! What comes in from the person's files and the web, and the files a deck is saved as.
use crate::cx::{Cx, id};
use crate::jobs::{self, End, Job};
use crate::model::*;
use crate::scene::{Mode, Pics};
use crate::store::{self, bad};
use crate::{check, drafts, export, import, make, photos, pictures, rules, view, web};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use plugin_kit::rpc::{Fault, Out, Rpc, lock, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{App, db, now_ms};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The screen sends 1 MB at a time.
const PART_MAX: usize = 2 << 20;
const UPLOADS_MAX: usize = 50;
/// An upload that has not gone on for this long was broken off.
const BROKEN_OFF: Duration = Duration::from_secs(10 * 60);
const KEPT_EXPORTS: Duration = Duration::from_secs(24 * 3600);

fn broken(e: std::io::Error) -> Fault {
    eprintln!("file: {e}");
    user("error.file_storage")
}

fn upload_path(data: &Path, name: &str) -> Out<PathBuf> {
    let safe = !name.is_empty() && name.len() <= 64 && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if safe { Ok(data.join("tmp").join(name)) } else { Err(bad()) }
}

/// Forgets uploads that were broken off, and the oldest one when there are still too many.
fn make_room(data: &Path, all: &mut HashMap<String, (usize, Instant)>) {
    let mut old: Vec<String> = all.iter().filter(|(_, (_, at))| at.elapsed() > BROKEN_OFF).map(|(name, _)| name.clone()).collect();
    if all.len() - old.len() >= UPLOADS_MAX {
        old.extend(all.iter().min_by_key(|(_, (_, at))| *at).map(|(name, _)| name.clone()));
    }
    for name in old {
        all.remove(&name);
        let _ = upload_path(data, &name).map(std::fs::remove_file);
    }
}

/// One part of a file, in order.
pub fn upload(cx: &Cx, a: &Value) -> Rpc {
    let name = a["id"].as_str().unwrap_or_default();
    let path = upload_path(&cx.env.data, name)?;
    let part = a["part"].as_u64().ok_or_else(bad)? as usize;
    let text = a["data"].as_str().unwrap_or_default();
    if text.len() > PART_MAX {
        return Err(user("error.file_size"));
    }
    let bytes = STANDARD.decode(text).map_err(|_| user("error.upload_broken"))?;
    let mut all = lock(&cx.state.uploads);
    let next = if part == 0 { 0 } else { all.get(name).ok_or_else(|| user("error.upload_broken"))?.0 };
    if part != next {
        return Err(user("error.upload_broken"));
    }
    if part == 0 && !all.contains_key(name) {
        make_room(&cx.env.data, &mut all);
    }
    std::fs::create_dir_all(path.parent().ok_or_else(bad)?).map_err(broken)?;
    let mut file = std::fs::OpenOptions::new().create(true).write(true).truncate(part == 0).append(part != 0).open(&path).map_err(broken)?;
    if file.metadata().map_err(broken)?.len() as usize + bytes.len() > import::FILE_MAX {
        all.remove(name);
        drop(file);
        let _ = std::fs::remove_file(&path);
        return Err(user("error.file_size"));
    }
    file.write_all(&bytes).map_err(broken)?;
    if a["last"] == true { all.remove(name) } else { all.insert(name.into(), (part + 1, Instant::now())) };
    Ok(json!({ "got": part }))
}

/// The bytes of an upload, which is used up, or of a file the app put into the plugin's folder.
fn given(cx: &Cx, a: &Value) -> Out<Vec<u8>> {
    let data = &cx.env.data;
    let (path, own) = match (a["upload"].as_str(), a["path"].as_str()) {
        (Some(name), _) => (upload_path(data, name)?, true),
        (_, Some(path)) => (PathBuf::from(path), false),
        _ => return Err(bad()),
    };
    let real = path.canonicalize().map_err(|_| user("error.file_gone"))?;
    let home = data.canonicalize().map_err(broken)?;
    if !real.starts_with(&home) {
        return Err(user("error.file_outside"));
    }
    let size = real.metadata().map_err(broken)?;
    if !size.is_file() {
        return Err(user("error.file_gone"));
    }
    if size.len() as usize > import::FILE_MAX {
        return Err(user("error.file_size"));
    }
    let bytes = std::fs::read(&real).map_err(broken)?;
    if own {
        let _ = std::fs::remove_file(&real);
    }
    Ok(bytes)
}

fn taken(t: import::Taken) -> Value {
    json!({ "text": t.text.chars().take(check::INPUT_MAX).collect::<String>(), "cut_from": t.cut_from })
}

pub fn read_file(app: &App, cx: &Cx, a: &Value) -> Rpc {
    let bytes = given(cx, a)?;
    let name = a["name"].as_str().or(a["path"].as_str()).unwrap_or_default().to_string();
    let job = jobs::start(cx, Some(app), &format!("read:{}", cx.state.jobs.next()), 1, move |_, _, job| {
        let got = import::read(&name, &bytes, &|| job.stopped())?;
        job.step(1);
        Ok(taken(got).into())
    })?;
    Ok(json!({ "job": job.json() }))
}

pub fn read_page(app: &App, cx: &Cx, url: &str) -> Rpc {
    let url = address(url)?;
    let job = jobs::start(cx, Some(app), &format!("read:{}", cx.state.jobs.next()), 1, move |_, _, job| {
        let got = web::page(&url)?;
        job.step(1);
        Ok(taken(got).into())
    })?;
    Ok(json!({ "job": job.json() }))
}

/// Reads a page and puts its words into a draft, a new one when `draft` is 0.
pub fn page_to_draft(cx: &Cx, url: String, draft: i64) -> Out<Arc<Job>> {
    jobs::start(cx, None, &format!("read:{}", cx.state.jobs.next()), 1, move |app, cx, job| {
        let got = web::page(&url)?;
        let set = json!({ "way": "text", "input": taken(got)["text"], "source": url.chars().take(2000).collect::<String>() });
        let id = store::write(app, |c| if job.stopped() { Ok(0) } else { Ok(drafts::save(cx, c, draft, &set)?.map_or(0, |p| p.id)) })?;
        job.step(1);
        Ok(json!({ "draft": id }).into())
    })
}

/// An address of the web as a person writes it, also without `https://`.
pub fn address(url: &str) -> Out<String> {
    let url = url.trim();
    let full = if url.contains("://") { url.to_string() } else { format!("https://{url}") };
    let web = full.starts_with("http://") || full.starts_with("https://");
    if url.is_empty() || !web || !check::is_link(&full) || full.contains(char::is_whitespace) { Err(user("error.url_bad")) } else { Ok(full) }
}


fn alt(a: &Value) -> String {
    a["alt"].as_str().unwrap_or_default().trim().chars().take(check::ALT_MAX).collect()
}

fn keep(app: &App, cx: &Cx, bytes: &[u8], alt: &str) -> Rpc {
    let folder = pictures::folder(&cx.env.data);
    Ok(json!({ "picture": store::write(app, |c| pictures::add_own(c, &folder, bytes, alt))? }))
}

pub fn add_picture(app: &App, cx: &Cx, a: &Value) -> Rpc {
    keep(app, cx, &given(cx, a)?, &alt(a))
}

pub fn picture_from_url(app: &App, cx: &Cx, a: &Value) -> Rpc {
    let bytes = web::bytes(&address(a["url"].as_str().unwrap_or_default())?, pictures::FILE_MAX)?;
    keep(app, cx, &bytes, &alt(a))
}

pub fn search(words: &str) -> Rpc {
    let words: String = words.trim().chars().take(200).collect();
    if words.is_empty() {
        return Err(user("error.search_empty"));
    }
    Ok(json!({ "photos": photos::search(&words)? }))
}

pub fn take_photo(app: &App, a: &Value) -> Rpc {
    let photo: photos::Photo = crate::cx::arg(a, "photo")?;
    Ok(json!({ "picture": make::take(app, &photo)? }))
}

pub fn picture_info(c: &Connection, ids: &[i64]) -> Rpc {
    let mut out = Map::new();
    for id in ids.iter().take(500) {
        let row = db::one(c, "SELECT w, h, source, alt, author, license, page FROM pictures WHERE id = ?1", [id], |r| {
            Ok(json!({ "w": r.get::<_, i64>(0)?, "h": r.get::<_, i64>(1)?, "source": r.get::<_, String>(2)?, "alt": r.get::<_, String>(3)?, "author": r.get::<_, String>(4)?, "license": r.get::<_, String>(5)?, "page": r.get::<_, String>(6)? }))
        })?;
        if let Some(row) = row {
            out.insert(id.to_string(), row);
        }
    }
    Ok(json!({ "pictures": out }))
}


fn format_of(name: &str) -> Out<export::Format> {
    match name {
        "pdf" => Ok(export::Format::Pdf),
        "pptx" => Ok(export::Format::Pptx),
        "png" => Ok(export::Format::Png),
        _ => Err(bad()),
    }
}

/// Places in the deck: all that are shown, or the ones asked for.
fn chosen(d: &Deck, which: &Value, hidden_too: bool) -> Out<Vec<usize>> {
    let all: Vec<usize> = match which {
        Value::Null => (0..d.slides.len()).filter(|n| hidden_too || !d.slides[*n].hidden).collect(),
        Value::String(s) if s.trim().is_empty() => return Err(user("error.range_empty")),
        Value::String(s) => rules::range(s, d.slides.len())?,
        Value::Array(ids) => (0..d.slides.len()).filter(|n| ids.contains(&json!(d.slides[*n].id))).collect(),
        _ => return Err(bad()),
    };
    if all.is_empty() {
        return Err(user(if d.slides.is_empty() { "error.no_slides" } else if which.is_null() { "error.all_hidden" } else { "error.slide_gone" }));
    }
    if all.len() > rules::COUNT_MAX { Err(user("error.export_many")) } else { Ok(all) }
}

pub fn check_export(cx: &Cx, c: &Connection, a: &Value) -> Rpc {
    let d = store::deck(c, id(a, "deck")?)?;
    let hidden = d.slides.iter().filter(|s| s.hidden).count();
    match chosen(&d, &a["slides"], a["format"] == "pptx") {
        Ok(at) => {
            let over = view::overs(cx, c, &d, &at, Mode::File, Some(Duration::from_millis(700)))?;
            let ids: Vec<i64> = at.iter().zip(over).filter(|(_, o)| *o == Some(true)).map(|(n, _)| d.slides[*n].id).collect();
            Ok(json!({ "count": at.len(), "hidden": hidden, "over": ids, "bad": null }))
        }
        Err(Fault(_, bad)) => Ok(json!({ "count": 0, "hidden": hidden, "over": [], "bad": bad })),
    }
}

/// The result names the file inside the plugin's data folder.
pub fn start_export(cx: &Cx, c: &Connection, here: Option<&App>, a: &Value) -> Out<Arc<Job>> {
    let d = store::deck(c, id(a, "deck")?)?;
    let format = format_of(a["format"].as_str().unwrap_or("pdf"))?;
    let quality = a["quality"].as_u64().unwrap_or(2);
    if !(1..=3).contains(&quality) {
        return Err(bad());
    }
    let at = chosen(&d, &a["slides"], format == export::Format::Pptx)?;
    let mut ids = vec![];
    store::pics_in(&json!(d.look), &mut ids);
    at.iter().for_each(|n| store::pics_in(&json!(d.slides[*n]), &mut ids));
    ids.sort_unstable();
    ids.dedup();
    let pics = if ids.is_empty() { Pics::default() } else { pictures::info(c, &ids)? };
    let key = format!("export:{}", cx.state.jobs.next());
    jobs::start(cx, here, &key, at.len(), move |_, cx, job| {
        let data = &cx.env.data;
        clear_exports(data);
        let order = export::Order { deck: &d, slides: &at, format, quality: quality as u8, pics: &pics, folder: &pictures::folder(data), done: &|n| { job.step(n); !job.stopped() } };
        let (bytes, ending) = export::make(&order)?;
        let name = rules::file_name(&rules::name_of(&d));
        let name = format!("{}.{ending}", if name.is_empty() { cx.t("what.file", &[]) } else { name });
        let folder = format!("exports/{}", now_ms());
        std::fs::create_dir_all(data.join(&folder)).map_err(broken)?;
        let file = format!("{folder}/{name}");
        std::fs::write(data.join(&file), bytes).map_err(broken)?;
        Ok(End { result: json!({ "file": file, "name": name }), notice: Some(("notice.exported", json!({ "name": name }))) })
    })
}

/// Files the app has long moved away or nobody took.
pub fn clear_exports(data: &Path) {
    let Ok(all) = std::fs::read_dir(data.join("exports")) else { return };
    let old = |p: &Path| p.file_name().and_then(|n| n.to_str()?.parse::<i64>().ok()).is_none_or(|at| now_ms() - at > KEPT_EXPORTS.as_millis() as i64);
    for e in all.flatten().filter(|e| old(&e.path())) {
        let _ = std::fs::remove_dir_all(e.path());
    }
}

/// Uploads nobody finished.
pub fn clear_uploads(data: &Path) {
    let Ok(all) = std::fs::read_dir(data.join("tmp")) else { return };
    for e in all.flatten() {
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|t| t > KEPT_EXPORTS);
        if old {
            let _ = std::fs::remove_file(e.path());
        }
    }
}
