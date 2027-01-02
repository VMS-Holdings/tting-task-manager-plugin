//! Scripts that leave the plugin: as a text, a Word file, a PDF, or read from the screen.
use crate::common;
use crate::{count, paper, scripts, texts};
use plugin_kit::App;
use plugin_kit::rpc::{Fault, Out, Rpc, user};
use plugin_kit::serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::time::Duration;

const FOLDER: &str = "exports";
/// The app takes a file right after it was made.
const KEPT_FOR: Duration = Duration::from_secs(24 * 60 * 60);

fn failed(e: std::io::Error) -> Fault {
    eprintln!("export: {e}");
    user("error.storage")
}

/// Files of the days before that nobody needs any more.
fn sweep(folder: &Path) {
    for old in fs::read_dir(folder).into_iter().flatten().flatten() {
        let age = old.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        if age.is_some_and(|age| age > KEPT_FOR)
            && let Err(e) = fs::remove_dir_all(old.path())
        {
            eprintln!("an old export stays: {e}");
        }
    }
}

fn write(app: &App, name: &str, bytes: &[u8]) -> Out<String> {
    let folder = app.env().data.join(FOLDER);
    sweep(&folder);
    let own = plugin_kit::unique();
    fs::create_dir_all(folder.join(&own)).map_err(failed)?;
    fs::write(folder.join(&own).join(name), bytes).map_err(failed)?;
    Ok(format!("{FOLDER}/{own}/{name}"))
}

pub fn make(app: &App, args: &Value) -> Rpc {
    let (side, format) = (common::side(args)?, common::one_of(args, "format", &["text", "docx", "pdf"])?);
    let headings = args["headings"].as_bool().unwrap_or(true);
    let (s, text) = {
        let c = app.db()?;
        let s = scripts::load(&c, common::id(args, "script")?)?;
        let text = texts::top(&c, s.id, side)?.text;
        (s, text)
    };
    if text.trim().is_empty() {
        return Err(user("error.no_text"));
    }
    let bytes = match format {
        "docx" => paper::docx(&s.title, &text, headings, &s.language)?,
        "pdf" => paper::pdf(&s.title, &text, headings, &s.language)?,
        _ => return Ok(json!({ "text": paper::plain(&text, headings) })),
    };
    let name = paper::file_name(&s.title, &app.t("export.file", &[]), format);
    Ok(json!({ "file": write(app, &name, &bytes)?, "name": name }))
}

/// Only what is said, a paragraph at a time.
pub fn prompter(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let s = scripts::load(&c, common::id(args, "script")?)?;
    let text = texts::top(&c, s.id, "script")?.text;
    let spoken = count::spoken(&text);
    let paragraphs: Vec<&str> = spoken.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if paragraphs.is_empty() {
        return Err(user("error.no_text"));
    }
    Ok(json!({ "title": s.title, "paragraphs": paragraphs, "seconds": count::seconds(count::count(&text, &s.language), &s.language) }))
}
