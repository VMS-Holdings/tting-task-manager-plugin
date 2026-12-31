//! Files a person puts in, kept as copies in the data folder, and pages of them as pictures.
use crate::invoices::order_line_json;
use crate::model::{self, Invoice, Order};
use crate::num::money_text;
use crate::reader;
use crate::recheck::{self, Touch, event};
use crate::words;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use hayro::hayro_interpret::InterpreterSettings;
use hayro::{RenderCache, RenderSettings};
use plugin_kit::App;
use plugin_kit::db::{all, one};
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::{Connection, Row, params};
use plugin_kit::serde_json::{self, Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

const LARGEST: usize = 20 * 1024 * 1024;
pub const PASTE_MAX: usize = 400_000;
/// Drawing and reading a strange file may go deep. A thread of its own keeps that from taking the plugin down.
const STACK: usize = 64 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct File {
    pub id: i64,
    pub what: String,
    pub invoice: Option<i64>,
    pub name: String,
    /// pdf | image | text | sheet | doc
    pub kind: String,
    pub path: String,
    pub text: String,
    pub pages: i64,
}

fn row(r: &Row) -> plugin_kit::rusqlite::Result<File> {
    Ok(File {
        id: r.get("id")?, what: r.get("what")?, invoice: r.get("invoice_id")?, name: r.get("name")?, kind: r.get("type")?, path: r.get("path")?, text: r.get("text")?, pages: r.get("pages")?,
    })
}

impl File {
    fn json(&self) -> Value {
        json!({ "id": self.id, "name": self.name, "what": self.what, "type": self.kind, "pages": self.pages })
    }

    pub fn bytes(&self, data: &Path) -> Out<Vec<u8>> {
        fs::read(data.join(&self.path)).map_err(|_| user("error.broken"))
    }

    pub fn mime(&self) -> &'static str {
        if self.kind == "pdf" { "application/pdf" } else if self.path.ends_with(".png") { "image/png" } else { "image/jpeg" }
    }
}

pub fn get(c: &Connection, id: i64) -> Out<File> {
    one(c, "SELECT * FROM files WHERE id = ?1", [id], row)?.ok_or_else(|| user("error.not_there"))
}

/// The file an invoice is read from.
pub fn source(c: &Connection, invoice: i64) -> Out<Option<File>> {
    Ok(one(c, "SELECT * FROM files WHERE invoice_id = ?1 AND what = 'invoice' ORDER BY id LIMIT 1", [invoice], row)?)
}

/// The order's own files, or the copy drawn as a document.
pub fn of_order(c: &Connection, o: &Order) -> Out<Vec<Value>> {
    let mut found = all(c, "SELECT * FROM files WHERE order_id = ?1 ORDER BY what = 'note', id", [o.id], row)?;
    if found.iter().all(|f| f.what != "order") {
        found.insert(0, File { id: 0, what: "order".into(), invoice: None, name: o.number.clone(), kind: "doc".into(), path: String::new(), text: String::new(), pages: 1 });
    }
    Ok(found.iter().map(|f| {
        let mut j = f.json();
        if f.id == 0 {
            j["id"] = json!(format!("order:{}", o.id));
        }
        j
    }).collect())
}

pub fn of_invoice(c: &Connection, v: &Invoice) -> Out<Vec<Value>> {
    let mut out: Vec<Value> = all(c, "SELECT * FROM files WHERE invoice_id = ?1 ORDER BY what <> 'invoice', id", [v.id], row)?.iter().map(File::json).collect();
    if let Some(o) = v.order_id.map(|id| model::order(c, id)).transpose()?.flatten() {
        out.extend(of_order(c, &o)?);
    }
    Ok(out)
}

pub fn paths(c: &Connection, owner: &str, id: i64) -> Out<Vec<String>> {
    let sql = if owner == "order_id" { "SELECT path FROM files WHERE order_id = ?1 AND path <> ''" } else { "SELECT path FROM files WHERE invoice_id = ?1 AND path <> ''" };
    Ok(all(c, sql, [id], |r| r.get(0))?)
}

/// Takes copies away that no row names any more.
pub fn remove(c: &Connection, data: &Path, paths: &[String]) -> Out<()> {
    for p in paths {
        if one(c, "SELECT 1 FROM files WHERE path = ?1", [p], |r| r.get::<_, i64>(0))?.is_none() {
            let _ = fs::remove_file(data.join(p));
        }
    }
    Ok(())
}

/// Runs what may panic or go too deep in a foreign file.
pub fn guarded<T: Send + 'static>(work: impl FnOnce() -> Option<T> + Send + 'static) -> Option<T> {
    std::thread::Builder::new().stack_size(STACK).spawn(work).ok()?.join().ok().flatten()
}

/// What a file is, by its name and by what is inside. Both must agree.
fn kind_of(name: &str, bytes: &[u8], sheets: bool) -> Option<(&'static str, &'static str)> {
    let low = name.to_lowercase();
    let end = low.rsplit_once('.').map(|(_, e)| e)?;
    let starts = |m: &[u8]| bytes.starts_with(m);
    let text = || starts(&[0xff, 0xfe]) || starts(&[0xfe, 0xff]) || !bytes.contains(&0);
    match end {
        "pdf" => bytes[..bytes.len().min(1024)].windows(5).any(|w| w == b"%PDF-").then_some(("pdf", "pdf")),
        "png" => starts(b"\x89PNG\r\n\x1a\n").then_some(("image", "png")),
        "jpg" | "jpeg" => starts(&[0xff, 0xd8, 0xff]).then_some(("image", "jpg")),
        "txt" => text().then_some(("text", "txt")),
        "csv" if sheets => text().then_some(("sheet", "csv")),
        "xlsx" if sheets => starts(b"PK\x03\x04").then_some(("sheet", "xlsx")),
        _ => None,
    }
}

/// The bytes of a file the app copied into the data folder, and of no file outside it.
fn dropped(data: &Path, path: &str) -> Out<Vec<u8>> {
    let gone = |_| user("error.not_there");
    let (root, file) = (data.canonicalize().map_err(gone)?, data.join(path).canonicalize().map_err(gone)?);
    if !file.starts_with(&root) || !file.is_file() {
        return Err(user("error.not_there"));
    }
    if fs::metadata(&file).map_err(gone)?.len() > LARGEST as u64 {
        return Err(user("error.too_big"));
    }
    fs::read(&file).map_err(gone)
}

fn page_count(bytes: &[u8]) -> i64 {
    let bytes = bytes.to_vec();
    guarded(move || hayro::hayro_syntax::Pdf::new(bytes).ok().map(|p| p.pages().len() as i64)).unwrap_or(0)
}

struct New {
    name: String,
    kind: &'static str,
    path: String,
    sha: String,
    pages: i64,
}

fn keep(data: &Path, name: &str, bytes: &[u8], sheets: bool) -> Out<New> {
    if bytes.is_empty() {
        return Err(user("error.empty_file"));
    }
    if bytes.len() > LARGEST {
        return Err(user("error.too_big"));
    }
    let (kind, end) = kind_of(name, bytes, sheets).ok_or_else(|| user(if sheets { "error.order_type" } else { "error.type" }))?;
    let sha: String = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
    let path = format!("files/{}-{}.{end}", &sha[..12], plugin_kit::unique());
    let failed = |_| user("error.storage");
    fs::create_dir_all(data.join("files")).map_err(failed)?;
    fs::write(data.join(&path), bytes).map_err(failed)?;
    Ok(New { name: words::flat(name, 200), kind, path, sha, pages: if kind == "pdf" { page_count(bytes) } else { 1 } })
}

/// An invoice that already came from, or already holds, a file with the same content.
fn same(c: &Connection, sha: &str, what: &str, invoice: Option<i64>) -> Out<Option<Value>> {
    let sql = "SELECT i.id, i.number FROM files f JOIN invoices i ON i.id = f.invoice_id WHERE f.sha = ?1 AND (?2 IS NULL AND f.what = 'invoice' OR i.id = ?2) ORDER BY i.id LIMIT 1";
    if what != "invoice" && invoice.is_none() {
        return Ok(None);
    }
    Ok(one(c, sql, params![sha, invoice], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "number": r.get::<_, String>(1)? })))?)
}

pub fn add(app: &App, args: &Value) -> Rpc {
    let data = app.env().data;
    let what = args["what"].as_str().filter(|w| ["extra", "order", "note"].contains(w)).unwrap_or("invoice");
    let (invoice, order) = (args["invoice"].as_i64(), args["order"].as_i64());
    let mut name = s(args, "name");
    let bytes = match args["path"].as_str() {
        Some(p) => {
            if name.is_empty() {
                name = Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            }
            dropped(&data, p)?
        }
        None => {
            let text = args["data"].as_str().unwrap_or_default();
            if text.len() > LARGEST / 3 * 4 + 8 {
                return Err(user("error.too_big"));
            }
            STANDARD.decode(text).map_err(|_| user("error.broken"))?
        }
    };
    let new = keep(&data, &name, &bytes, matches!(what, "order" | "note"))?;
    let path = data.join(&new.path);
    let made = app.write(|c| {
        if let Some(same) = same(c, &new.sha, what, invoice)? {
            return Ok(json!({ "file": null, "invoice": null, "same": same }));
        }
        let ai = reader::may_ask(c, args["ai"].as_bool())?;
        put(c, &new, what, invoice, order, ai)
    });
    if !made.as_ref().is_ok_and(|m| m["same"].is_null()) {
        let _ = fs::remove_file(path);
    }
    let made = made?;
    if what == "invoice" && invoice.is_none() && made["same"].is_null() {
        reader::wake(app);
    }
    Ok(made)
}

fn put(c: &Connection, new: &New, what: &str, invoice: Option<i64>, order: Option<i64>, ai: bool) -> Rpc {
    let mut what = what;
    let owner = match (what, invoice) {
        ("invoice", None) => Some(reader::begin(c, ai, false, "me")?),
        ("invoice" | "extra", Some(id)) => {
            let v = model::get(c, id)?;
            if v.decided() {
                return Err(user("error.locked"));
            }
            if what == "invoice" && source(c, id)?.is_some() {
                what = "extra";
            }
            Some(id)
        }
        ("extra", None) => return Err(user("error.not_there")),
        _ => None,
    };
    let order = order.filter(|_| owner.is_none());
    if let Some(id) = order {
        crate::orders::get(c, id)?;
    }
    if what == "note" && order.is_none() {
        return Err(user("error.not_there"));
    }
    c.execute(
        "INSERT INTO files (what, invoice_id, order_id, name, type, sha, path, pages, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![what, owner, order, new.name, new.kind, new.sha, new.path, new.pages, plugin_kit::now_ms()],
    )?;
    let file = get(c, c.last_insert_rowid())?;
    if let Some(id) = owner {
        event(c, id, "me", "file", "", "", &new.name)?;
    }
    plugin_kit::db::bump(c)?;
    Ok(json!({ "file": file.json(), "invoice": if invoice.is_none() { owner.map(|id| json!({ "id": id })) } else { None }, "same": null }))
}

/// A pasted text as a new invoice. The text is its own document.
pub fn paste(c: &Connection, text: &str, ai: bool, sample: bool, who: &str) -> Out<i64> {
    if text.trim().is_empty() {
        return Err(user("error.nothing"));
    }
    if text.len() > PASTE_MAX {
        return Err(user("error.too_long"));
    }
    let id = reader::begin(c, ai, sample, who)?;
    let name = words::flat(text.trim().lines().next().unwrap_or_default(), 40);
    c.execute("INSERT INTO files (what, invoice_id, name, type, text, sample, at) VALUES ('invoice', ?1, ?2, 'text', ?3, ?4, ?5)", params![id, format!("{name}.txt"), text, sample, plugin_kit::now_ms()])?;
    Ok(id)
}

// ---------- looking ----------

/// `order:7` is the copy of order 7 as a document.
fn of(c: &Connection, id: &Value) -> Out<File> {
    if let Some(order) = id.as_str().and_then(|t| t.strip_prefix("order:")).and_then(|t| t.parse::<i64>().ok()) {
        let o = crate::orders::get(c, order)?;
        let text = order_doc(&o).to_string();
        return Ok(File { id: 0, what: "order".into(), invoice: None, name: o.number, kind: "doc".into(), path: String::new(), text, pages: 1 });
    }
    get(c, id.as_i64().or_else(|| id.as_str()?.parse().ok()).unwrap_or_default())
}

pub fn order_doc(o: &Order) -> Value {
    let money = |n: Option<i64>| n.map(|n| money_text(n.into(), &o.currency));
    let facts: Vec<[&str; 2]> = [["Vessel", o.ship.as_str()]].into_iter().filter(|f| !f[1].is_empty()).collect();
    json!({ "title": "ORDER", "number": o.number, "from": o.supplier, "address": "", "facts": facts, "currency": o.currency, "lines": o.lines.iter().map(|l| order_line_json(l, &o.currency)).collect::<Vec<_>>(),
        "subtotal": money(o.sub_or_sum()), "tax": money(o.tax), "total": money(o.total_or_sum()), "account": "", "note": o.note })
}

pub fn view(app: &App, args: &Value) -> Rpc {
    let f = of(&app.db()?, &args["id"])?;
    let data = app.env().data;
    let mut out = json!({ "kind": "text", "name": f.name, "pages": f.pages, "image": null, "text": f.text, "doc": null });
    match f.kind.as_str() {
        "doc" => {
            out["kind"] = json!("doc");
            out["text"] = Value::Null;
            out["doc"] = serde_json::from_str(&f.text).unwrap_or_default();
        }
        "image" => {
            out["kind"] = json!("image");
            out["image"] = json!(format!("data:{};base64,{}", f.mime(), STANDARD.encode(f.bytes(&data)?)));
        }
        "pdf" => {
            out["kind"] = json!(if f.pages > 0 { "pages" } else { "text" });
            if f.text.is_empty() {
                out["text"] = json!(reader::text_of(&f, &data).unwrap_or_default());
            }
        }
        _ => out["text"] = json!(reader::text_of(&f, &data)?),
    }
    Ok(out)
}

pub fn page(app: &App, args: &Value) -> Rpc {
    let f = get(&app.db()?, args["id"].as_i64().unwrap_or_default())?;
    let broken = || user("error.page");
    if f.kind != "pdf" {
        return Err(broken());
    }
    let bytes = f.bytes(&app.env().data)?;
    let n = args["n"].as_u64().unwrap_or(1).max(1) as usize - 1;
    // Pixels only: no amount goes through here.
    let width = args["width"].as_u64().unwrap_or(1000).clamp(200, 2400) as f32;
    let png = guarded(move || {
        let pdf = hayro::hayro_syntax::Pdf::new(bytes).ok()?;
        let page = pdf.pages().get(n)?;
        let (w, h) = page.render_dimensions();
        if w <= 0.0 || h <= 0.0 {
            return None;
        }
        let scale = (width / w).min(9000.0 / h);
        let size = hayro::PixmapSettings { x_scale: scale, y_scale: scale, bg_color: hayro::vello_cpu::color::palette::css::WHITE };
        hayro::render(page, &RenderCache::new(), &InterpreterSettings::default(), &RenderSettings::default(), &size).into_png().ok()
    });
    Ok(json!({ "png": format!("data:image/png;base64,{}", STANDARD.encode(png.ok_or_else(broken)?)) }))
}

/// A name that is safe as a file on every system.
fn plain(name: &str) -> String {
    let t: String = name.chars().map(|c| if c.is_alphanumeric() || ".-_ ()".contains(c) { c } else { '_' }).collect();
    words::clip(t.trim_matches(['.', ' ']), 120)
}

/// Where the file is, for the app to save it somewhere else. A drawn document is written out as text.
pub fn place(app: &App, args: &Value) -> Rpc {
    let f = of(&app.db()?, &args["id"])?;
    let data = app.env().data;
    let (file, name) = if f.path.is_empty() {
        let base = plain(f.name.trim_end_matches(".pdf").trim_end_matches(".txt"));
        let name = format!("{}.txt", if base.is_empty() { "document" } else { &base });
        fs::create_dir_all(data.join("exports")).and_then(|()| fs::write(data.join("exports").join(&name), reader::text_of(&f, &data).unwrap_or_default())).map_err(|_| user("error.storage"))?;
        (format!("exports/{name}"), name)
    } else {
        (f.path.clone(), f.name.clone())
    };
    let path: PathBuf = data.join(&file);
    if !path.is_file() {
        return Err(user("error.not_there"));
    }
    Ok(json!({ "file": file, "name": name, "path": path.to_string_lossy() }))
}

/// A drawn document as plain text. The reading of the sample starts from it too.
pub fn doc_text(d: &Value) -> String {
    let t = |k: &str| d[k].as_str().unwrap_or_default().to_string();
    let mut out = vec![t("title"), t("from"), t("address"), format!("No. {}", t("number"))];
    out.extend(d["facts"].as_array().into_iter().flatten().map(|f| format!("{}: {}", f[0].as_str().unwrap_or_default(), f[1].as_str().unwrap_or_default())));
    for l in d["lines"].as_array().into_iter().flatten() {
        out.push(["text", "part_no", "qty", "unit", "price", "amount"].iter().filter_map(|k| l[*k].as_str()).filter(|x| !x.is_empty()).collect::<Vec<_>>().join("  "));
    }
    for (label, k) in [("Subtotal", "subtotal"), ("Tax", "tax"), ("Total", "total"), ("Account", "account"), ("", "note")] {
        if !t(k).is_empty() {
            let cur = if ["subtotal", "tax", "total"].contains(&k) { format!(" {}", t("currency")) } else { String::new() };
            out.push(format!("{label}{}{}{cur}", if label.is_empty() { "" } else { ": " }, t(k)));
        }
    }
    out.retain(|l| !l.trim().is_empty());
    out.join("\n")
}

/// Extras and delivery notes only. An invoice's own file goes with the invoice.
pub fn deletable(c: &Connection, id: i64) -> Out<File> {
    let f = get(c, id)?;
    if !matches!(f.what.as_str(), "extra" | "note") {
        return Err(user("error.failed"));
    }
    if let Some(v) = f.invoice && model::get(c, v)?.decided() {
        return Err(user("error.locked"));
    }
    Ok(f)
}

pub fn delete(c: &Connection, id: i64, data: &Path, who: &str) -> Rpc {
    let f = deletable(c, id)?;
    recheck::around(c, Touch::default(), |c| {
        c.execute("DELETE FROM files WHERE id = ?1", [id])?;
        if let Some(v) = f.invoice {
            event(c, v, who, "file_gone", "", &f.name, "")?;
        }
        Ok(((), Touch::default()))
    })?;
    remove(c, data, &[f.path])?;
    Ok(json!({}))
}

/// Files that were put in for an order nobody saved, a day later.
pub fn sweep(c: &Connection, data: &Path) -> Out<()> {
    let sql = "SELECT id, path FROM files WHERE invoice_id IS NULL AND order_id IS NULL AND sample = 0 AND at < ?1";
    for (id, path) in all(c, sql, [plugin_kit::now_ms() - 86_400_000], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
        c.execute("DELETE FROM files WHERE id = ?1", [id])?;
        remove(c, data, &[path])?;
    }
    Ok(())
}
