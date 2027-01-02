//! Files for the person: written next to the database, from where the app puts them into Downloads.
use crate::app::App;
use crate::rpc::{Rpc, s, user};
use crate::{annual, csv, paper, store, time};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

/// A name every file system takes.
fn safe(name: &str) -> String {
    let one = |c: char| if c.is_control() || r#"/\:*?"<>|"#.contains(c) { '-' } else { c };
    let name: String = name.chars().map(one).take(120).collect();
    let name = name.trim_matches([' ', '.']);
    if name.is_empty() { "export".into() } else { name.into() }
}

fn put(app: &App, name: &str, body: &str) -> std::io::Result<Value> {
    let dir = app.env().db.parent().unwrap_or(Path::new(".")).join("export");
    fs::create_dir_all(&dir)?;
    // What was handed over is of no use here any more.
    for e in fs::read_dir(&dir)?.flatten() {
        let old = e.metadata().and_then(|m| m.modified()).is_ok_and(|t| SystemTime::now().duration_since(t).is_ok_and(|d| d > Duration::from_secs(86_400)));
        if old && e.path().is_dir() {
            let _ = fs::remove_dir_all(e.path());
        }
    }
    let batch = store::batch();
    let dir = dir.join(&batch);
    fs::create_dir_all(&dir)?;
    let file = dir.join(name);
    fs::write(&file, body)?;
    // The app takes only a path inside the data folder.
    Ok(json!({ "file": file, "save": format!("export/{batch}/{name}"), "name": name }))
}

pub fn export(app: &App, a: &Value) -> Rpc {
    let (c, e) = (app.db()?, app.env());
    let html = s(a, "format") == "html";
    let name = |key: &str, vars: &[(&str, String)]| e.texts.t(&e.lang, key, vars);
    let body = |d: crate::doc::Doc| if html { d.file() } else { d.csv() };
    let (name, body, page) = match s(a, "what").as_str() {
        "statement" => {
            let k = paper::get(&c, a["id"].as_i64().unwrap_or(0))?.ok_or_else(|| user("error.no_statement"))?;
            (name("file.statement", &[("no", k.no.clone()), ("version", k.version.to_string())]), body(k.doc(&e.texts)), html)
        }
        "annual" => {
            let x = annual::make(app, &c, a)?;
            let scheme = if s(a, "scheme") == "mrv" { "MRV" } else { "DCS" };
            let year = a["year"].as_i64().unwrap_or_else(|| time::year(time::now())).to_string();
            (name("file.annual", &[("scheme", scheme.into()), ("ship", x.ship), ("year", year)]), body(x.doc), html)
        }
        "template" => (name("file.template", &[]), csv::template(&store::fuels(&c)?), false),
        "reports" => (name("file.reports", &[("date", time::ymd(time::now()))]), csv::reports(&c, a["ship"].as_i64(), a["year"].as_i64())?, false),
        _ => return Err(user("error.failed")),
    };
    put(app, &format!("{}.{}", safe(&name), if page { "html" } else { "csv" }), &body).map_err(|e| {
        eprintln!("export: {e}");
        user("error.storage")
    })
}
