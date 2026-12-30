//! Files for the download folder, made in the plugin's `tmp/`.
use crate::app::App;
use crate::ops::on_paper;
use crate::rpc::{Out, user};
use crate::show::PAGES;
use crate::{clean, paper, store};
use std::path::Path;
use std::time::{Duration, SystemTime};

const KEPT: Duration = Duration::from_secs(24 * 60 * 60);

/// Files of earlier days: the app has copied them to the download folder.
pub fn sweep(data: &Path) {
    let old = |at: SystemTime| SystemTime::now().duration_since(at).is_ok_and(|d| d > KEPT);
    for dir in std::fs::read_dir(data.join("tmp")).into_iter().flatten().flatten() {
        if dir.metadata().and_then(|m| m.modified()).is_ok_and(old) {
            let _ = std::fs::remove_dir_all(dir.path());
        }
    }
}

/// Makes the file and gives its path inside the data folder. The state it was made of is kept as a version.
pub fn make(app: &App, id: i64, kind: &str) -> Out<String> {
    if !matches!(kind, "pdf" | "docx") {
        return Err(user("error.failed"));
    }
    let mut c = app.db()?;
    let r = store::load(&c, id)?;
    let doc = on_paper(&c, &r)?;
    if paper::lay(&doc, PAGES).over {
        return Err(user("error.too_many_pages"));
    }
    let photo = if doc.look.photo { store::photo(&c, id)? } else { None };
    let bytes = if kind == "pdf" { paper::pdf(&doc, photo.as_deref()) } else { paper::docx(&doc, photo.as_deref()) };
    let bytes = bytes.map_err(|e| {
        eprintln!("export: {e}");
        user("error.export")
    })?;
    let at = format!("tmp/{:x}", chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default());
    let file = format!("{at}/{}.{kind}", clean::file_name(&doc.about.name));
    let data = app.env().data;
    let written = std::fs::create_dir_all(data.join(&at)).and_then(|()| std::fs::write(data.join(&file), bytes));
    written.map_err(|e| {
        eprintln!("export: {e}");
        user("error.storage")
    })?;
    let tx = c.transaction()?;
    store::keep(&tx, id, &r.doc, kind)?;
    tx.commit()?;
    Ok(file)
}
