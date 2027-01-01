//! What goes in from and out to files: uploads in pieces, exports, and the bundle that is attached to a mail.
use crate::bundle::{self, Item, deflated, stuck};
use crate::data::{self, Report, Ship};
use crate::say::{self, Say};
use crate::{calc, mail, paper, pdf, sheet, store};
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use plugin_kit::App;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use std::fs;
use std::io::{Cursor, Write};
use std::path::PathBuf;
use std::time::{Duration, SystemTime};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

/// The largest file that can come in: the bundle of another ship.
pub const BIGGEST: u64 = 50 * 1024 * 1024;
/// Names inside a bundle.
pub const DATA: &str = "voyage-reports-data.txt";
const WORDS: &str = "reports.txt";

/// A folder below the data folder, without what was left there a day ago.
fn folder(app: &App, name: &str) -> Out<PathBuf> {
    let dir = app.env().data.join(name);
    fs::create_dir_all(&dir).map_err(stuck)?;
    let old = |p: &fs::DirEntry| {
        p.metadata().and_then(|m| m.modified()).is_ok_and(|t| {
            SystemTime::now()
                .duration_since(t)
                .is_ok_and(|d| d > Duration::from_secs(24 * 60 * 60))
        })
    };
    for f in fs::read_dir(&dir).map_err(stuck)?.flatten().filter(old) {
        let _ = fs::remove_file(f.path());
    }
    Ok(dir)
}

fn plain(token: &str) -> Out<&str> {
    let ok = !token.is_empty()
        && token.len() <= 80
        && token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if ok {
        Ok(token)
    } else {
        Err(user("error.failed"))
    }
}

/// A file the person dropped: the app has put it below the data folder, and nothing outside of that is read.
fn dropped(app: &App, path: &str) -> Out<Vec<u8>> {
    let lost = |_| user("error.failed");
    let data = app.env().data.canonicalize().map_err(lost)?;
    let path = data.join(path).canonicalize().map_err(lost)?;
    if !path.starts_with(&data) || !path.is_file() {
        return Err(user("error.failed"));
    }
    if fs::metadata(&path).map_err(stuck)?.len() > BIGGEST {
        return Err(user("error.bundle_big"));
    }
    fs::read(&path).map_err(stuck)
}

pub fn upload(app: &App, args: &Value) -> Rpc {
    let token = s(args, "token");
    let dir = folder(app, "uploads")?;
    let path = dir.join(plain(&token)?);
    let bytes = if args["path"].is_string() {
        dropped(app, &s(args, "path"))?
    } else {
        BASE64_STANDARD
            .decode(s(args, "data"))
            .map_err(|_| user("error.failed"))?
    };
    let so_far = fs::metadata(&path).map_or(0, |m| m.len());
    if so_far + bytes.len() as u64 > BIGGEST {
        let _ = fs::remove_file(&path);
        return Err(user("error.bundle_big"));
    }
    if so_far == 0 {
        fs::write(path.with_extension("name"), s(args, "name")).map_err(stuck)?;
    }
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(stuck)?;
    file.write_all(&bytes).map_err(stuck)?;
    Ok(json!({ "token": token }))
}

/// The name and the bytes of an upload. It stays for another try until a day has passed.
pub fn take(app: &App, token: &str) -> Out<(String, Vec<u8>)> {
    let path = app.env().data.join("uploads").join(plain(token)?);
    let bytes = fs::read(&path).map_err(|_| user("error.failed"))?;
    if bytes.is_empty() {
        return Err(user("error.nothing"));
    }
    Ok((
        fs::read_to_string(path.with_extension("name")).unwrap_or_default(),
        bytes,
    ))
}

fn keep(app: &App, name: &str, bytes: &[u8]) -> Out<String> {
    fs::write(folder(app, "exports")?.join(name), bytes).map_err(stuck)?;
    Ok(format!("exports/{name}"))
}

/// `voyage-reports-SOLBIT-2026-12-25-2026-12-31`
fn bundle_name(ship: &Ship, all: &[Report]) -> String {
    let days: Vec<&String> = all.iter().filter_map(|r| r.base_day.as_ref()).collect();
    let mut parts = vec![
        "voyage-reports",
        if ship.short.is_empty() {
            &ship.name
        } else {
            &ship.short
        },
    ];
    parts.extend(days.first().map(|d| d.as_str()));
    parts.extend(days.last().map(|d| d.as_str()));
    say::file_name(&parts.join("-"))
}

fn attachments(c: &Connection, r: &Report) -> Out<Vec<(String, String, Vec<u8>)>> {
    store::files(c, r.id)?
        .iter()
        .map(|f| Ok((f.name.clone(), f.mime.clone(), store::file_bytes(c, f)?)))
        .collect()
}

/// Two attachments may have the same name.
fn inside(report: usize, file: usize, name: &str) -> String {
    format!("files/{}/{}-{}", report + 1, file + 1, say::file_name(name))
}

/// The zip that carries reports. Attachments go in as they are: pictures and PDFs hardly get smaller, and the size is known before.
fn parcel(c: &Connection, reports: &[Report], words: &str, attach: bool) -> Out<Vec<u8>> {
    let mut zip = ZipWriter::new(Cursor::new(vec![]));
    let (mut items, mut paths) = (vec![], vec![]);
    for (n, r) in reports.iter().enumerate() {
        let mut own = vec![];
        for (i, (name, _, bytes)) in if attach { attachments(c, r)? } else { vec![] }.iter().enumerate() {
            let path = inside(n, i, name);
            zip.start_file(path.as_str(), SimpleFileOptions::default().compression_method(CompressionMethod::Stored)).map_err(stuck)?;
            zip.write_all(bytes).map_err(stuck)?;
            own.push(path);
        }
        paths.push(own);
        items.push(Item::of(c, r)?);
    }
    zip.start_file(DATA, deflated()).map_err(stuck)?;
    zip.write_all(bundle::write(&items, &paths)?.as_bytes()).map_err(stuck)?;
    zip.start_file(WORDS, deflated()).map_err(stuck)?;
    // The mark tells old Windows programs that this is UTF-8.
    zip.write_all(format!("\u{feff}{}", words.replace('\n', "\r\n")).as_bytes()).map_err(stuck)?;
    Ok(zip.finish().map_err(stuck)?.into_inner())
}

/// Bytes of the file with the attachments and without them.
pub fn sizes(c: &Connection, reports: &[Report], words: &str) -> Out<[u64; 2]> {
    if reports.is_empty() {
        return Ok([0, 0]);
    }
    let bare = parcel(c, reports, words, false)?.len() as u64;
    let mut whole = bare;
    for (n, r) in reports.iter().enumerate() {
        for (i, f) in store::files(c, r.id)?.iter().enumerate() {
            // What a zip writes around a file: 30 bytes before it, 46 in the list at the end, its name in both.
            whole += f.size as u64 + 76 + 2 * inside(n, i, &f.name).len() as u64;
        }
    }
    Ok([whole, bare])
}

pub fn send_file(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let ready = mail::ready(&c, &mail::ids(args))?;
    if ready.reports.is_empty() {
        return Err(user("error.blocked"));
    }
    let env = app.env();
    let lang = mail::language(app, args, &ready.ship);
    let words = mail::words(&Say::mail(&env, &lang), &c, &ready.reports, mail::chosen(args, &ready.ship))?;
    let bytes = parcel(&c, &ready.reports, &words, args["attach"].as_bool().unwrap_or(true))?;
    let name = format!("{}.zip", bundle_name(&ready.ship, &ready.reports));
    let file = keep(app, &name, &bytes)?;
    Ok(json!({ "file": file, "name": name, "size": bytes.len() }))
}

pub fn export(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let env = app.env();
    let asked = s(args, "lang");
    let lang = if plugin_kit::LANGS.contains(&asked.as_str()) {
        asked
    } else {
        env.lang.clone()
    };
    let say = Say::paper(&env, &lang);
    let format = s(args, "format");
    let voyage = if s(args, "what") == "voyage" {
        Some(calc::voyage(
            &c,
            args["first"].as_i64().unwrap_or_default(),
        )?)
    } else {
        None
    };
    let reports = match &voyage {
        Some(v) => v.reports.clone(),
        None => mail::reports(&c, &mail::ids(args))?,
    };
    let ship = data::ship(&c, reports[0].ship_id)?;
    let scope = if voyage.is_none() && reports.len() > 1 { Some(paper::scope(&say, &c, &reports)?) } else { None };
    let base = match (&voyage, reports.as_slice()) {
        (Some(v), _) => say::file_name(
            &[
                "voyage-abstract",
                if ship.short.is_empty() {
                    &ship.name
                } else {
                    &ship.short
                },
                &v.no,
            ]
            .join("-"),
        ),
        (None, [r]) if !r.number.is_empty() => say::file_name(&r.number),
        _ => bundle_name(&ship, &reports),
    };
    let doc = || match &voyage {
        Some(v) => Ok(paper::abstract_of(&say, v)),
        None => paper::reports(&say, &c, &reports, scope.as_deref()),
    };
    let mut note = Value::Null;
    let files = match format.as_str() {
        "pdf" => vec![keep(
            app,
            &format!("{base}.pdf"),
            &pdf::write(&lang, &doc()?)?,
        )?],
        "png" => {
            let pages = pdf::pictures(&pdf::write(&lang, &doc()?)?, usize::MAX)?;
            let one = pages.len() == 1;
            pages
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    keep(
                        app,
                        &if one {
                            format!("{base}.png")
                        } else {
                            format!("{base}-{}.png", i + 1)
                        },
                        p,
                    )
                })
                .collect::<Out<Vec<_>>>()?
        }
        "html" => vec![keep(
            app,
            &format!("{base}.html"),
            paper::page(&lang, &doc()?).as_bytes(),
        )?],
        "txt" => {
            let text = match &voyage {
                Some(_) => paper::text(&doc()?),
                None => scope.iter().map(|s| format!("{s}\n\n")).collect::<String>() + &mail::words(&say, &c, &reports, None)?,
            };
            vec![keep(
                app,
                &format!("{base}.txt"),
                format!("\u{feff}{}", text.replace('\n', "\r\n")).as_bytes(),
            )?]
        }
        "csv" => vec![keep(
            app,
            &format!("{base}.csv"),
            sheet::csv(&sheet::all(&say, &c, &reports)?).as_bytes(),
        )?],
        "xlsx" => {
            let mut sheets = if voyage.is_some() {
                paper::sheets(&doc()?)
            } else {
                vec![]
            };
            sheets.push((say.t("card.reports"), sheet::all(&say, &c, &reports)?));
            vec![keep(app, &format!("{base}.xlsx"), &sheet::xlsx(&sheets, scope.as_deref())?)?]
        }
        "emission" => {
            let (rows, later) = sheet::emission(&c, &reports)?;
            if later {
                note = json!("standby_later");
            }
            vec![keep(
                app,
                &format!("emission-{base}.csv"),
                sheet::csv(&rows).as_bytes(),
            )?]
        }
        _ => return Err(user("error.failed")),
    };
    Ok(json!({ "files": files, "note": note }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fonts;
    use crate::say::tests::made;

    #[test]
    fn a_dropped_file_comes_from_the_data_folder_only() {
        let m = made("ko");
        let data = m.app.env().data;
        fs::create_dir_all(data.join("dropped")).unwrap();
        fs::write(data.join("dropped/a.txt"), "NOON").unwrap();
        let send = |path: String| upload(&m.app, &json!({ "token": "d1", "name": "a.txt", "path": path, "last": true }));
        send(data.join("dropped/a.txt").display().to_string()).unwrap();
        assert_eq!(take(&m.app, "d1").unwrap(), ("a.txt".to_string(), b"NOON".to_vec()));
        assert!(send("/etc/hosts".into()).is_err());
        assert!(send("../../../../../../../../etc/hosts".into()).is_err());
    }

    #[test]
    fn everything_can_be_exported() {
        let m = made("ko");
        fonts::with_and_without(|| {
            for (format, start) in [
                ("pdf", &b"%PDF"[..]),
                ("png", b"\x89PNG"),
                ("html", b"<!doc"),
                ("txt", b"\xef\xbb\xbf"),
                ("csv", b"\xef\xbb\xbf"),
                ("emission", b"\xef\xbb\xbfship,imo"),
                ("xlsx", b"PK"),
            ] {
                for args in [
                    json!({ "what": "reports", "ids": m.ids }),
                    json!({ "what": "reports", "ids": [m.ids[4]] }),
                    json!({ "what": "voyage", "ship": m.ship, "first": m.ids[0] }),
                ] {
                    let mut args = args;
                    args["format"] = json!(format);
                    if matches!(format, "pdf" | "png") && fonts::lacks("ko", 400, "정오 보고") {
                        assert_eq!(export(&m.app, &args).unwrap_err().1, "error.font", "{format}");
                        continue;
                    }
                    let v = export(&m.app, &args).unwrap();
                    let files = v["files"].as_array().unwrap();
                    assert!(!files.is_empty(), "{format}");
                    for f in files {
                        let bytes = fs::read(m.app.env().data.join(f.as_str().unwrap())).unwrap();
                        assert!(bytes.starts_with(start), "{format} {f}");
                    }
                }
            }
        });
        let one = export(
            &m.app,
            &json!({ "what": "reports", "ids": [m.ids[3]], "format": "emission" }),
        )
        .unwrap();
        assert_eq!(one["note"], "standby_later");
        assert_eq!(
            export(
                &m.app,
                &json!({ "what": "reports", "ids": [], "format": "pdf" })
            )
            .unwrap_err()
            .1,
            "error.empty_out"
        );
    }

    #[test]
    fn several_reports_say_what_was_picked() {
        let m = made("ko");
        let get = |ids: &[i64], format: &str| {
            let v = export(&m.app, &json!({ "what": "reports", "ids": ids, "format": format })).unwrap();
            fs::read_to_string(m.app.env().data.join(v["files"][0].as_str().unwrap())).unwrap()
        };
        let line = |text: &str| text.lines().find(|l| l.contains(" · ")).map(str::to_string);
        let said = line(&get(&m.ids, "txt")).unwrap();
        assert!(said.contains("솔빛호 · 20") && said.contains(" ~ ") && said.ends_with(&format!("출항, 정오, 입항 · {}건", m.ids.len())), "{said}");
        assert!(get(&m.ids, "html").contains(said.trim_start_matches('\u{feff}')));
        assert_eq!((line(&get(&m.ids, "csv")), line(&get(&m.ids[..1], "html"))), (None, None));
    }

    #[test]
    fn what_was_left_a_day_ago_goes() {
        let m = made("ko");
        let dir = folder(&m.app, "exports").unwrap();
        let old = dir.join("old.pdf");
        fs::write(&old, "x").unwrap();
        fs::File::options()
            .write(true)
            .open(&old)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(25 * 60 * 60))
            .unwrap();
        fs::write(dir.join("new.pdf"), "x").unwrap();
        folder(&m.app, "exports").unwrap();
        assert!(!old.exists() && dir.join("new.pdf").exists());
    }

    #[test]
    fn an_upload_comes_in_pieces_and_blocked_reports_make_no_bundle() {
        let m = made("ko");
        for part in ["ab", "cd"] {
            upload(
                &m.app,
                &json!({ "token": "t-1", "name": "a.txt", "data": BASE64_STANDARD.encode(part) }),
            )
            .unwrap();
        }
        assert_eq!(
            take(&m.app, "t-1").unwrap(),
            ("a.txt".to_string(), b"abcd".to_vec())
        );
        let open = crate::say::tests::report(&m.app, m.ship, "noon", &[("at", "2026-12-27 12:00")]);
        assert_eq!(
            send_file(&m.app, &json!({ "ids": [open] })).unwrap_err().1,
            "error.blocked"
        );
        assert_eq!(
            send_file(&m.app, &json!({ "ids": [] })).unwrap_err().1,
            "error.empty_out"
        );
    }
}
