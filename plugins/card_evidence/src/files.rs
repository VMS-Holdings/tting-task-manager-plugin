//! Proofs: the files and the document numbers, and which card uses they belong to. Files are in `files/` of the data folder. What the
//! app puts there for the plugin is in `drops/`, and what a person gets is in `out/`.
use crate::book::{Book, File, PROOFS};
use crate::edit::{self, Skipped};
use crate::undo::Keep;
use crate::{cards, dates, inbox, money, pictures};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use plugin_kit::db::{all, bump, count, one};
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{Env, now_ms, unique};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

const MANY: usize = 5;
const BIG: i64 = 50 * 1024 * 1024;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const SMALL: u32 = 260;
const LARGE: u32 = 1800;

fn disk(e: std::io::Error) -> plugin_kit::rpc::Fault {
    eprintln!("file: {e}");
    user("error.storage")
}

/// A name every system takes, without the folders before it.
pub fn clean_name(name: &str) -> String {
    let last = crate::fonts::tidy(name.rsplit(['/', '\\']).next().unwrap_or_default());
    let clean: String = last
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let clean = clean.trim().trim_matches('.').trim();
    let (stem, end) = clean
        .rsplit_once('.')
        .filter(|(stem, end)| !stem.is_empty() && end.len() <= 5)
        .map_or((clean, None), |(s, e)| (s, Some(e)));
    // File systems count bytes, up to 255 of them.
    let mut short = String::new();
    for c in stem.chars() {
        if short.len() + c.len_utf8() > 200 {
            break;
        }
        short.push(c);
    }
    let reserved = ["con", "prn", "aux", "nul"].contains(&short.to_lowercase().as_str());
    let stem = if short.trim().is_empty() || reserved {
        format!("file{short}")
    } else {
        short
    };
    end.map_or(stem.clone(), |end| format!("{stem}.{end}"))
}

/// A file somebody names. Only what is in the data folder is read, also when a link in it leads elsewhere.
pub fn inside(env: &Env, path: &str) -> Out<PathBuf> {
    let gone = || user("error.file_wait");
    let root = fs::canonicalize(&env.data).map_err(|_| gone())?;
    let real = fs::canonicalize(root.join(path)).map_err(|_| gone())?;
    let ours = real
        .strip_prefix(&root)
        .ok()
        .and_then(|p| p.components().next())
        .is_some_and(
            |c| matches!(c, Component::Normal(n) if n == "drops" || n == "files" || n == "out"),
        );
    if ours && real.is_file() {
        Ok(real)
    } else {
        Err(gone())
    }
}

/// The bytes of a file the app put into `drops/`, no more than `most`.
pub fn dropped(env: &Env, path: &str, most: i64, bad: &str) -> Out<Vec<u8>> {
    let real = inside(env, path)?;
    if fs::metadata(&real).map_err(disk)?.len() > most as u64 {
        return Err(user(bad));
    }
    fs::read(&real).map_err(disk)
}

pub fn decode(data: &str, most: i64, bad: &str) -> Out<Vec<u8>> {
    if data.len() as i64 / 4 * 3 > most + 3 {
        return Err(user(bad));
    }
    BASE64
        .decode(data.trim())
        .map_err(|_| user("error.file_wait"))
}

/// Puts a made file where the app takes it from. Gives its path under the data folder.
pub fn hand_out(env: &Env, name: &str, bytes: &[u8]) -> Out<String> {
    let folder = Path::new("out").join(unique());
    fs::create_dir_all(env.data.join(&folder)).map_err(disk)?;
    let path = folder.join(clean_name(name));
    fs::write(env.data.join(&path), bytes).map_err(disk)?;
    Ok(path.to_string_lossy().replace('\\', "/"))
}

/// What the name of a file tells: `20261230_푸른렌터카_88,000원.jpg`.
fn from_name(name: &str, lang: &str, currency: &str) -> Map<String, Value> {
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
    let mut out = Map::new();
    let today = dates::today();
    let parts: Vec<&str> = stem
        .split(|c: char| c.is_whitespace() || matches!(c, '_' | '(' | ')' | '[' | ']'))
        .filter(|p| !p.is_empty())
        .collect();
    for part in &parts {
        let digits = part.chars().filter(char::is_ascii_digit).count();
        let whole = part
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '-' | '.'));
        if whole && matches!(digits, 6 | 8) && !out.contains_key("day") {
            if let Some(day) = dates::read_day(part, lang, today)
                .filter(|d| *d <= today && *d > dates::plus(today, -3650))
            {
                out.insert("day".into(), json!(dates::iso(day)));
            }
        } else if money::currency_in(part, lang).is_some() || part.contains(',') {
            let named = money::currency_in(part, lang).unwrap_or_else(|| currency.to_string());
            if let Some(n) = money::digits(&named)
                .and_then(|d| money::parse(part, d))
                .filter(|n| *n > 0)
            {
                out.insert("amount".into(), json!(n));
                out.insert("currency".into(), json!(named));
            }
        }
    }
    out
}

/// The currency most card uses have. Before there is one, that of the language.
pub fn usual_currency(c: &Connection, env: &Env) -> Out<String> {
    let found: Option<String> = one(
        c,
        "SELECT currency FROM cards GROUP BY currency ORDER BY count(*) DESC LIMIT 1",
        [],
        |r| r.get(0),
    )?;
    Ok(found.unwrap_or_else(|| env.texts.t(&env.lang, "sampledata.currency", &[])))
}

pub fn store(c: &Connection, env: &Env, name: &str, bytes: &[u8], kind: &str) -> Out<i64> {
    let (mime, end) = pictures::mime(bytes).ok_or_else(|| user("bad.file_kind"))?;
    let pages = pictures::pages(bytes).ok_or_else(|| user("bad.file_kind"))?;
    let hash: String = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let path = format!("files/{}.{end}", unique());
    fs::create_dir_all(env.data.join("files")).map_err(disk)?;
    fs::write(env.data.join(&path), bytes).map_err(disk)?;
    let currency = usual_currency(c, env)?;
    let name = clean_name(name);
    let mut set = json!({ "kind": kind, "path": path, "mime": mime, "size": bytes.len(), "hash": hash, "pages": pages, "currency": currency, "at": now_ms() }).as_object().cloned().unwrap_or_default();
    set.extend(from_name(&name, &env.lang, &currency));
    set.insert("name".into(), json!(name));
    edit::insert(c, "files", &set)
}

/// Whether so much more still goes to a card use.
fn room(c: &Connection, card: i64, files: usize, bytes: i64) -> Out<()> {
    if one(c, "SELECT 1 FROM cards WHERE id = ?1", [card], |_| Ok(()))?.is_none() {
        return Err(user("error.gone"));
    }
    if one(
        c,
        "SELECT 1 FROM splits WHERE card = ?1 AND state = 'settled' LIMIT 1",
        [card],
        |_| Ok(()),
    )?
    .is_some()
    {
        return Err(user("error.locked"));
    }
    let (n, size) = one(c, "SELECT count(*), coalesce(sum(f.size), 0) FROM links l JOIN files f ON f.id = l.file WHERE l.card = ?1", [card], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?.unwrap_or((0, 0));
    if n as usize + files > MANY {
        return Err(user("bad.file_many"));
    }
    if size + bytes > BIG {
        Err(user("bad.file_big"))
    } else {
        Ok(())
    }
}

/// False when it was there already.
pub fn tie(c: &Connection, keep: &mut Keep, file: i64, card: i64) -> Out<bool> {
    if one(
        c,
        "SELECT 1 FROM links WHERE file = ?1 AND card = ?2",
        [file, card],
        |_| Ok(()),
    )?
    .is_some()
    {
        return Ok(false);
    }
    let size = one(c, "SELECT size FROM files WHERE id = ?1", [file], |r| {
        r.get(0)
    })?
    .ok_or_else(|| user("error.gone"))?;
    room(c, card, 1, size)?;
    keep.hold(c, "links", &[json!(file), json!(card)])?;
    c.execute("INSERT INTO links (file, card, pos) VALUES (?1, ?2, (SELECT coalesce(max(pos), 0) + 1 FROM links WHERE card = ?2))", [file, card])?;
    edit::touch(c, keep, "cards", card)?;
    Ok(true)
}

fn proof_kind(args: &Value) -> Out<String> {
    match s(args, "kind") {
        k if k.is_empty() => Ok("receipt".into()),
        k if PROOFS.contains(&k.as_str()) => Ok(k),
        _ => Err(user("error.failed")),
    }
}

/// Adds files that were read already: `(name, bytes)`.
fn put_all(c: &Connection, env: &Env, args: &Value, given: Vec<(String, Vec<u8>)>) -> Rpc {
    let kind = proof_kind(args)?;
    if given.is_empty() {
        return Err(user("error.file_wait"));
    }
    let bytes = given.iter().map(|(_, b)| b.len() as i64).sum();
    if given.iter().any(|(_, b)| b.len() as i64 > BIG) {
        return Err(user("bad.file_big"));
    }
    if given.iter().any(|(_, b)| pictures::mime(b).is_none()) {
        return Err(user("bad.file_kind"));
    }
    let card = args["card"].as_i64();
    if let Some(card) = card {
        room(c, card, given.len(), bytes)?;
    }
    let (mut keep, mut ids) = (Keep::default(), vec![]);
    for (name, bytes) in &given {
        let id = store(c, env, name, bytes, &kind)?;
        keep.made("files", id);
        if let Some(card) = card {
            tie(c, &mut keep, id, card)?;
        }
        ids.push(id);
    }
    let undo = keep.done(c)?;
    let book = Book::read(c)?;
    Ok(
        json!({ "files": ids.iter().filter_map(|id| book.files.get(id)).map(|f| cards::file(&book, f)).collect::<Vec<_>>(), "undo": undo }),
    )
}

pub fn take(c: &Connection, env: &Env, args: &Value) -> Rpc {
    let items = args["items"]
        .as_array()
        .ok_or_else(|| user("error.file_wait"))?;
    if items.len() > edit::MOST {
        return Err(user("error.too_many"));
    }
    let mut given = vec![];
    for item in items {
        let path = s(item, "path");
        let name = Some(s(item, "name"))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| path.clone());
        given.push((name, dropped(env, &path, BIG, "bad.file_big")?));
    }
    let out = put_all(c, env, args, given)?;
    // The copies the app made are not needed any more.
    for path in items
        .iter()
        .filter_map(|i| inside(env, &s(i, "path")).ok())
        .filter(|p| p.components().any(|c| c.as_os_str() == "drops"))
    {
        let _ = fs::remove_file(path);
    }
    Ok(out)
}

pub fn put(c: &Connection, env: &Env, args: &Value) -> Rpc {
    let bytes = decode(
        args["data"].as_str().unwrap_or_default(),
        BIG,
        "bad.file_big",
    )?;
    put_all(c, env, args, vec![(s(args, "name"), bytes)])
}

fn doc_state(v: &Value) -> Out<Value> {
    match v.as_str().filter(|t| !t.is_empty()) {
        None => Ok(Value::Null),
        Some(t) if ["waiting", "going", "done"].contains(&t) => Ok(json!(t)),
        Some(_) => Err(user("error.failed")),
    }
}

fn doc_number(v: &Value) -> Out<String> {
    let number = v.as_str().unwrap_or_default().trim().to_string();
    if number.chars().count() > 60 {
        Err(user("bad.doc_number"))
    } else {
        Ok(number)
    }
}

/// A proof of which only the number is known. One document can be the proof of many card uses.
pub fn doc(c: &Connection, args: &Value) -> Rpc {
    let (card, kind, number, state) = (
        edit::id(args, "card")?,
        proof_kind(args)?,
        doc_number(&args["doc_number"])?,
        doc_state(&args["doc_state"])?,
    );
    if number.is_empty() {
        return Err(user("bad.doc_number"));
    }
    let mut keep = Keep::default();
    let there: Option<i64> = one(
        c,
        "SELECT id FROM files WHERE kind = ?1 AND doc_number = ?2 ORDER BY id LIMIT 1",
        (&kind, &number),
        |r| r.get(0),
    )?;
    let id = match there {
        // Other card uses, settled ones too, show its state: only `file.save` changes that.
        Some(id) => id,
        None => {
            let set =
                json!({ "kind": kind, "doc_number": number, "doc_state": state, "at": now_ms() });
            let id = edit::insert(c, "files", set.as_object().unwrap_or(&Map::new()))?;
            keep.made("files", id);
            id
        }
    };
    tie(c, &mut keep, id, card)?;
    let undo = keep.done(c)?;
    let book = Book::read(c)?;
    let files: Vec<Value> = book
        .card(card)
        .into_iter()
        .flat_map(|c| &c.files)
        .filter_map(|f| book.files.get(f))
        .map(|f| cards::file(&book, f))
        .collect();
    let kept = there
        .and_then(|id| book.files.get(&id))
        .map(|f| json!(f.doc_state));
    Ok(json!({ "files": files, "there": there.is_some(), "kept": kept, "undo": undo }))
}

pub fn save(c: &Connection, args: &Value) -> Rpc {
    let id = edit::id(args, "id")?;
    let book = Book::read(c)?;
    let f = book.files.get(&id).ok_or_else(|| user("error.gone"))?;
    let now = cards::file(&book, f);
    let given = &args["set"];
    let mut set = Map::new();
    for (key, v) in given.as_object().into_iter().flatten() {
        let v = match key.as_str() {
            "kind" => json!(proof_kind(given)?),
            "doc_number" => json!(doc_number(v)?),
            "doc_state" => doc_state(v)?,
            "day" => edit::day(v)?,
            "time" => edit::time(v)?,
            "shop" => json!(
                Some(s(given, "shop"))
                    .filter(|t| t.chars().count() <= 100)
                    .ok_or_else(|| user("bad.shop"))?
            ),
            "amount" if v.is_null() => Value::Null,
            "amount" => json!(
                v.as_i64()
                    .filter(|n| n.abs() < money::MOST)
                    .ok_or_else(|| user("bad.amount"))?
            ),
            "currency" => {
                let code = s(given, "currency").to_uppercase();
                money::digits(&code).ok_or_else(|| user("bad.currency"))?;
                json!(code)
            }
            "approval" => json!(
                Some(s(given, "approval"))
                    .filter(|t| t.chars().count() <= 30)
                    .ok_or_else(|| user("bad.text"))?
            ),
            "turn" => json!(
                v.as_i64()
                    .filter(|n| n % 90 == 0)
                    .ok_or_else(|| user("error.failed"))?
                    .rem_euclid(360)
            ),
            _ => continue,
        };
        set.insert(key.clone(), v);
    }
    set.retain(|k, v| now[k.as_str()] != *v);
    if set.is_empty() {
        return Err(user("error.nothing"));
    }
    if book.is_locked(f) {
        return Err(user("error.locked"));
    }
    if f.path.is_none() && set.get("doc_number").is_some_and(|n| n == "") {
        return Err(user("bad.doc_number"));
    }
    if let Some(found) = edit::conflict(args, &set, &now) {
        return Ok(found);
    }
    let mut keep = Keep::default();
    edit::touch(c, &mut keep, "files", id)?;
    edit::update(c, "files", id, &set)?;
    let undo = keep.done(c)?;
    let book = Book::read(c)?;
    Ok(json!({ "file": book.files.get(&id).map(|f| cards::file(&book, f)), "undo": undo }))
}

pub fn link(c: &Connection, args: &Value) -> Rpc {
    let (mut keep, mut skipped, mut n) = (Keep::default(), Skipped::default(), 0);
    let sure = args["sure"] == true;
    let links: Vec<(i64, i64)> = if sure {
        inbox::sure(&Book::read(c)?)
    } else {
        args["links"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|l| Some((l["file"].as_i64()?, l["card"].as_i64()?)))
            .collect()
    };
    if links.is_empty() {
        return Err(user("error.nothing_picked"));
    }
    if links.len() > edit::MOST {
        return Err(user("error.too_many"));
    }
    for (file, card) in links {
        match tie(c, &mut keep, file, card) {
            Ok(true) => n += 1,
            Ok(false) => skipped.add(file, "open"),
            // Of many, one that does not fit does not hold up the others.
            Err(_) if sure => skipped.add(file, "changed"),
            Err(e) => return Err(e),
        }
    }
    let undo = if n == 0 { Value::Null } else { keep.done(c)? };
    Ok(json!({ "n": n, "skipped": skipped.0, "undo": undo }))
}

pub fn unlink(c: &Connection, args: &Value) -> Rpc {
    let (file, card) = (edit::id(args, "file")?, edit::id(args, "card")?);
    if one(
        c,
        "SELECT 1 FROM links WHERE file = ?1 AND card = ?2",
        [file, card],
        |_| Ok(()),
    )?
    .is_none()
    {
        return Err(user("error.gone"));
    }
    if one(
        c,
        "SELECT 1 FROM splits WHERE card = ?1 AND state = 'settled' LIMIT 1",
        [card],
        |_| Ok(()),
    )?
    .is_some()
    {
        return Err(user("error.locked"));
    }
    let mut keep = Keep::default();
    keep.hold(c, "links", &[json!(file), json!(card)])?;
    c.execute(
        "DELETE FROM links WHERE file = ?1 AND card = ?2",
        [file, card],
    )?;
    edit::touch(c, &mut keep, "cards", card)?;
    Ok(json!({ "undo": keep.done(c)? }))
}

/// Removes a proof and its file.
pub fn erase(c: &Connection, env: &Env, f: &File) -> Out<()> {
    c.execute("DELETE FROM files WHERE id = ?1", [f.id])?;
    if let Some(path) = &f.path {
        let _ = fs::remove_file(env.data.join(path));
        for size in ["small", "large"] {
            for n in 0..pictures::PAGES {
                let _ = fs::remove_file(looked(env, f, n, size));
            }
        }
    }
    Ok(())
}

pub fn delete(c: &Connection, env: &Env, args: &Value) -> Rpc {
    let ids = edit::ids(args, "ids")?;
    let book = Book::read(c)?;
    let going: Vec<&File> = ids.iter().filter_map(|id| book.files.get(id)).collect();
    if going.is_empty() {
        return Err(user("error.gone"));
    }
    if going.iter().any(|f| book.is_locked(f)) {
        return Err(user("error.locked"));
    }
    for f in &going {
        for card in &f.cards {
            edit::touch(c, &mut Keep::default(), "cards", *card)?;
        }
        erase(c, env, f)?;
    }
    bump(c)?;
    Ok(json!({ "n": going.len() }))
}

/// Copies under the names they came with, for the person to keep.
pub fn keep(c: &Connection, env: &Env, args: &Value) -> Rpc {
    let mut out = vec![];
    for id in edit::ids(args, "ids")? {
        let Some((name, Some(path))) =
            one(c, "SELECT name, path FROM files WHERE id = ?1", [id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
            })?
        else {
            continue;
        };
        out.push(hand_out(
            env,
            &name,
            &fs::read(inside(env, &path)?).map_err(disk)?,
        )?);
    }
    if out.is_empty() {
        Err(user("error.gone"))
    } else {
        Ok(json!({ "files": out }))
    }
}

fn looked(env: &Env, f: &File, page: usize, size: &str) -> PathBuf {
    env.data
        .join("looks")
        .join(format!("{}-{page}-{size}.jpg", f.hash))
}

/// One page as a picture, drawn once and kept.
pub fn image(c: &Connection, env: &Env, args: &Value) -> Rpc {
    let gone = || user("error.gone");
    let id = edit::id(args, "id")?;
    let book_file = one(
        c,
        "SELECT path, hash, pages FROM files WHERE id = ?1",
        [id],
        |r| {
            Ok((
                r.get::<_, Option<String>>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
            ))
        },
    )?;
    let (Some(path), hash, pages) = book_file.ok_or_else(gone)? else {
        return Err(gone());
    };
    let page = args["page"].as_i64().unwrap_or(1).max(1) - 1;
    if page >= pages {
        return Err(gone());
    }
    let size = if args["size"] == "small" {
        "small"
    } else {
        "large"
    };
    let kept = env
        .data
        .join("looks")
        .join(format!("{hash}-{page}-{size}.jpg"));
    let bytes = match fs::read(&kept) {
        Ok(bytes) => bytes,
        Err(_) => {
            let bytes = pictures::jpeg(
                fs::read(env.data.join(path)).map_err(|_| gone())?,
                page as usize,
                if size == "small" { SMALL } else { LARGE },
                0,
            )
            .ok_or_else(|| user("bad.file_kind"))?;
            let _ =
                fs::create_dir_all(env.data.join("looks")).and_then(|()| fs::write(&kept, &bytes));
            bytes
        }
    };
    Ok(json!({ "data": format!("data:image/jpeg;base64,{}", BASE64.encode(bytes)) }))
}

/// Takes away what nothing refers to any more: files of an undone or failed change, and yesterday's copies.
pub fn sweep(c: &Connection, env: &Env) -> Out<()> {
    let old = |p: &Path| {
        fs::metadata(p)
            .and_then(|m| m.modified())
            .is_ok_and(|at| at.elapsed().is_ok_and(|e| e > DAY))
    };
    let read = |folder: &str| {
        fs::read_dir(env.data.join(folder))
            .into_iter()
            .flatten()
            .filter_map(|e| Some(e.ok()?.path()))
            .collect::<Vec<_>>()
    };
    for folder in ["drops", "out"]
        .iter()
        .flat_map(|f| read(f))
        .filter(|p| old(p))
    {
        let _ = if folder.is_dir() {
            fs::remove_dir_all(folder)
        } else {
            fs::remove_file(folder)
        };
    }
    if count(c, "SELECT count(*) FROM files", [])? == 0 && read("files").is_empty() {
        return Ok(());
    }
    let rows = all(c, "SELECT coalesce(path, ''), hash FROM files", [], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    let (paths, hashes): (HashSet<String>, HashSet<String>) = rows.into_iter().unzip();
    let name = |p: &Path| {
        p.file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default()
    };
    for path in read("files")
        .into_iter()
        .filter(|p| !paths.contains(&format!("files/{}", name(p))) && old(p))
    {
        let _ = fs::remove_file(path);
    }
    for path in read("looks")
        .into_iter()
        .filter(|p| !hashes.contains(name(p).split('-').next().unwrap_or_default()))
    {
        let _ = fs::remove_file(path);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_safe() {
        assert_eq!(clean_name("../../a/b.pdf"), "b.pdf");
        assert_eq!(clean_name("a:b?.png"), "a_b_.png");
        assert_eq!(
            (
                clean_name("").as_str(),
                clean_name("CON.txt").as_str(),
                clean_name("...").as_str()
            ),
            ("file", "fileCON.txt", "file")
        );
        assert!(clean_name(&"가".repeat(300)).len() <= 200);
    }

    #[test]
    fn a_name_can_tell_the_day_and_the_amount() {
        let told = |n: &str| from_name(n, "ko", "KRW");
        assert_eq!(
            json!(told("20260105_푸른렌터카_88,000원.jpg")),
            json!({ "day": "2026-01-05", "amount": 88000, "currency": "KRW" })
        );
        assert_eq!(
            json!(told("2026-01-05 영수증.png")),
            json!({ "day": "2026-01-05" })
        );
        assert_eq!(json!(told("영수증 3.jpg")), json!({}));
        assert_eq!(json!(told("IMG_1234.jpg")), json!({}));
    }
}
