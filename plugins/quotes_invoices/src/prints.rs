//! What leaves the plugin: pages of paper, PDF files, and lists as CSV or XLSX. Files go to `out/`, where the app takes them from.
use crate::app::Cx;
use crate::calc;
use crate::db::one;
use crate::docs::{self, label};
use crate::fmt::decimals;
use crate::rpc::{Out, Rpc, s, user};
use crate::save::ids;
use crate::sheet::{self, Cell};
use crate::{notes, paper, pays, pdf, people, report, sample, settings};
use serde_json::{Value, json};
use std::path::PathBuf;

const NAME: usize = 120;

/// A name every system can store: no path, no signs a file name cannot have.
pub fn file_name(text: &str) -> String {
    let base = text.rsplit(['/', '\\']).next().unwrap_or_default();
    let safe: String = base.chars().map(|c| if c.is_control() || "<>:\"|?*".contains(c) { '_' } else { c }).collect();
    let safe = safe.trim().trim_start_matches('.').trim_end_matches(['.', ' ']);
    if safe.chars().count() <= NAME {
        return if safe.is_empty() { "file".into() } else { safe.to_string() };
    }
    let (stem, end) = safe.rsplit_once('.').filter(|(_, e)| e.len() <= 8).unwrap_or((safe, ""));
    let stem: String = stem.chars().take(NAME - end.len()).collect();
    if end.is_empty() { stem } else { format!("{stem}.{end}") }
}

/// Parts of a name joined, each free of what would split it into folders.
fn joined(parts: &[&str], end: &str) -> String {
    let clean: Vec<String> = parts.iter().filter(|p| !p.is_empty()).map(|p| p.replace(['/', '\\'], "_")).collect();
    file_name(&format!("{}.{end}", clean.join("_")))
}

/// Where a file is made, and how the app names that place.
pub fn out_file(x: &Cx, name: &str) -> Out<(PathBuf, String)> {
    let dir = x.env.data.join("out");
    std::fs::create_dir_all(&dir).map_err(|_| user("error.storage"))?;
    notes::sweep_folder(&dir);
    Ok((dir.join(name), format!("out/{name}")))
}

// ---------- what is on the paper ----------
/// What a document says about the person, the customer and the look, as it is now.
pub fn now_printed(x: &Cx, contact: Option<i64>) -> Rpc {
    let set = settings::load(x)?;
    let to = match contact {
        Some(id) => people::contact(x, id)?.unwrap_or_default(),
        None => Value::Null,
    };
    Ok(json!({ "me": set["me"], "to": { "name": s(&to, "name"), "company": s(&to, "company"), "address": s(&to, "billing") }, "look": set["look"] }))
}

/// The same for one document: as it was when it was sent.
pub fn printed(x: &Cx, id: i64) -> Rpc {
    let kept = one(x.c, "SELECT frozen, contact_id FROM docs WHERE id = ?1", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<i64>>(1)?)))?;
    let (frozen, contact) = kept.ok_or_else(|| user("error.gone"))?;
    match serde_json::from_str(&frozen) {
        Ok(v) => Ok(v),
        Err(_) => now_printed(x, contact),
    }
}

fn sheet_of(x: &Cx, id: i64) -> Out<(Value, String)> {
    let row = docs::must(x, id)?;
    let doc = docs::form(x, id)?.ok_or_else(|| user("error.gone"))?;
    let digits = decimals(&row.currency);
    let print = printed(x, id)?;
    let paid = row.paid(&x.today);
    let shows_paid = row.billed() && paid > 0;
    let logo = settings::logo(x, &s(&print["me"], "logo"))?;
    let mut sheet = json!({
        "kind": row.kind, "number": row.number, "ref": row.reference, "date": row.date, "due": row.due, "currency": row.currency, "inclusive": doc["inclusive"], "me": print["me"],
        "to": print["to"], "look": print["look"], "void": row.status == "void", "note": doc["note"], "conditions": doc["conditions"], "lines": doc["lines"],
        "totals": calc::totals(&doc, digits).json(digits), "adjust_name": doc["adjust_name"], "paid": if shows_paid { row.money(paid) } else { String::new() },
        "balance": if shows_paid { row.money(row.left(&x.today)) } else { String::new() },
    });
    sheet["me"]["logo"] = json!(logo);
    Ok((sheet, logo))
}

fn pages(x: &Cx, sheet: &Value) -> Vec<Value> {
    paper::pages(&x.env.texts, &x.env.lang, sheet)
}

pub fn paper(x: &Cx, args: &Value) -> Rpc {
    if args["sample"] == true {
        let mut set = settings::shown(x)?;
        for part in ["me", "look"] {
            for (k, v) in args[part].as_object().into_iter().flatten() {
                set[part][k] = v.clone();
            }
        }
        let sheet = sample::sheet(x, &set)?;
        return Ok(json!({ "pages": pages(x, &sheet), "logo": set["me"]["logo"], "state": "sent", "days": 0 }));
    }
    let id = args["id"].as_i64().unwrap_or(0);
    let row = docs::must(x, id)?;
    let (sheet, logo) = sheet_of(x, id)?;
    Ok(json!({ "pages": pages(x, &sheet), "logo": logo, "state": row.state(&x.today), "days": row.late(&x.today) }))
}

fn statement_pages(x: &Cx, args: &Value) -> Out<(Value, Vec<Value>, String, String)> {
    let mut found = report::statement(x, args)?;
    let print = now_printed(x, args["contact_id"].as_i64())?;
    let logo = settings::logo(x, &s(&print["me"], "logo"))?;
    let mut sheet = json!({ "kind": "statement", "me": print["me"], "to": print["to"], "look": print["look"], "from": found["from"], "to_date": found["to"] });
    for k in ["currency", "opening", "rows", "invoiced", "received", "written_off", "closing"] {
        sheet[k] = found[k].clone();
    }
    sheet["me"]["logo"] = json!(logo);
    let to = label(&s(&print["to"], "name"), &s(&print["to"], "company")).to_string();
    found["pages"] = json!(pages(x, &sheet));
    found["logo"] = json!(logo);
    let pages = found["pages"].as_array().cloned().unwrap_or_default();
    Ok((found, pages, logo, to))
}

/// A contact's statement with its pages.
pub fn statement(x: &Cx, args: &Value) -> Rpc {
    Ok(statement_pages(x, args)?.0)
}

// ---------- files ----------
/// The name of the PDF of one document or statement.
pub fn pdf_name(x: &Cx, args: &Value) -> Out<String> {
    let of = &args["statement"];
    if of.is_object() {
        let c = people::contact(x, of["contact_id"].as_i64().unwrap_or(0))?.unwrap_or_default();
        return Ok(joined(&[label(&s(&c, "name"), &s(&c, "company")), &s(of, "from"), &s(of, "to")], "pdf"));
    }
    let row = docs::must(x, args["doc_id"].as_i64().unwrap_or(0))?;
    Ok(joined(&[&row.number, row.label()], "pdf"))
}

type Sheets = Vec<(Vec<Value>, String)>;

fn write_pdf(x: &Cx, name: &str, sheets: &Sheets) -> Out<(PathBuf, String)> {
    let (path, rel) = out_file(x, name)?;
    pdf::write(sheets, &path).map_err(|e| {
        eprintln!("pdf: {e}");
        user("error.pdf")
    })?;
    Ok((path, rel))
}

/// The PDFs of documents, in one file or in one each, or of a statement: their paths, places and names.
pub fn pdfs(x: &Cx, args: &Value) -> Out<Vec<(PathBuf, String, String)>> {
    let mut files: Vec<(String, Sheets)> = vec![];
    if args["statement"].is_object() {
        let (_, pages, logo, _) = statement_pages(x, &args["statement"])?;
        files.push((pdf_name(x, args)?, vec![(pages, logo)]));
    } else {
        for id in ids(args)? {
            let (sheet, logo) = sheet_of(x, id)?;
            files.push((pdf_name(x, &json!({ "doc_id": id }))?, vec![(pages(x, &sheet), logo)]));
        }
        if args["each"] != true && files.len() > 1 {
            let kind = docs::must(x, ids(args)?[0])?.kind;
            let name = joined(&[&x.t(&format!("kind.{kind}"), &[]), &x.today], "pdf");
            files = vec![(name, files.into_iter().flat_map(|f| f.1).collect())];
        }
    }
    if files.is_empty() {
        return Err(user("error.gone"));
    }
    files
        .into_iter()
        .map(|(name, sheets)| {
            let (path, rel) = write_pdf(x, &name, &sheets)?;
            Ok((path, rel, name))
        })
        .collect()
}

pub fn pdf(x: &Cx, args: &Value) -> Rpc {
    let made = pdfs(x, args)?;
    Ok(json!({ "files": made.iter().map(|m| &m.1).collect::<Vec<_>>(), "names": made.iter().map(|m| &m.2).collect::<Vec<_>>() }))
}

/// A list as it is filtered now, every page of it.
pub fn export(x: &Cx, args: &Value) -> Rpc {
    let what = s(args, "what");
    let word = |k: &str| x.t(k, &[]);
    let text = |v: &Value| Cell::Text(v.as_str().unwrap_or_default().to_string());
    let number = |v: &Value| Cell::Number(v.as_str().unwrap_or_default().to_string());
    let day = |v: &Value| Cell::Date(v.as_str().unwrap_or_default().to_string());
    // How many days late has a column of its own.
    let state = |r: &Value| Cell::Text(if r["state"] == "overdue" { word("bucket.late") } else if r["state"] == "sent" && r["kind"] == "invoice" { word("state.sent_invoice") } else { word(&format!("state.{}", s(r, "state"))) });
    let (title, heads, rows): (String, Vec<String>, Vec<Vec<Cell>>) = match what.as_str() {
        "quote" | "invoice" => {
            let invoice = what == "invoice";
            let mut args = args.clone();
            args["kind"] = json!(what);
            let mut heads = vec!["col.date", "col.number", if invoice { "col.ref_invoice" } else { "col.ref_quote" }, "col.contact", "col.state", if invoice { "col.due" } else { "col.expiry" }];
            heads.extend(["sheet.currency", "col.total"]);
            if invoice {
                heads.extend(["col.balance", "col.days"]);
            }
            let rows = docs::picked(x, &args)?
                .iter()
                .map(|r| {
                    let r = r.json(&x.today);
                    let mut row = vec![day(&r["date"]), text(&r["number"]), text(&r["ref"]), text(&r["contact"]), state(&r), day(&r["due"]), text(&r["currency"]), number(&r["total"])];
                    if invoice {
                        row.extend([number(&r["balance"]), Cell::Number(r["days"].to_string())]);
                    }
                    row
                })
                .collect();
            (word(&format!("nav.{what}")), heads.iter().map(|h| word(h)).collect(), rows)
        }
        "payment" => {
            let heads = ["col.date", "col.number", "col.contact", "kind.invoice", "col.method", "col.ref_quote", "sheet.currency", "col.amount", "col.fee", "col.note"];
            let rows = pays::picked(x, args)?
                .iter()
                .map(|p| {
                    let method = s(p, "method");
                    let method = if ["transfer", "cash", "check", "card"].contains(&method.as_str()) { word(&format!("method.{method}")) } else { method };
                    vec![day(&p["date"]), Cell::Number(p["no"].to_string()), text(&p["contact"]), text(&p["number"]), Cell::Text(method), text(&p["ref"]), text(&p["currency"]), number(&p["amount"]),
                        number(&p["fee"]), text(&p["note"])]
                })
                .collect();
            (word("nav.payments"), heads.map(word).to_vec(), rows)
        }
        "aging_contact" | "aging_invoice" => {
            let found = report::aging(x, args)?;
            let span = if args["span"].as_i64() == Some(30) { 30 } else { 15 };
            let bucket = |b: &str| match b {
                "current" => word("bucket.current"),
                "b4" => x.t("bucket.over", &[("n", (span * 3).to_string())]),
                _ => {
                    let n: i64 = b[1..].parse().unwrap_or(1);
                    x.t("bucket.days", &[("from", ((n - 1) * span + 1).to_string()), ("to", (n * span).to_string())])
                }
            };
            let every = |k: &str| found[k].as_array().cloned().unwrap_or_default();
            const KEYS: [&str; 6] = ["current", "b1", "b2", "b3", "b4", "total"];
            if what == "aging_contact" {
                let mut heads = vec![word("col.contact"), word("sheet.currency")];
                heads.extend(KEYS[..5].iter().map(|b| bucket(b)));
                heads.push(word("sums.total"));
                let line = |name: String, of: &Value| {
                    let mut row = vec![Cell::Text(name), text(&found["currency"])];
                    row.extend(KEYS.iter().map(|k| number(&of[*k])));
                    row
                };
                let mut rows: Vec<Vec<Cell>> = every("contacts").iter().map(|c| line(s(c, "contact"), c)).collect();
                rows.push(line(word("sums.total"), &found["sum"]));
                (word("nav.aging"), heads, rows)
            } else {
                let heads = ["bucket.late", "col.date", "col.due", "col.number", "col.state", "col.contact", "col.days", "sheet.currency", "col.total", "col.balance"];
                let (step, contact) = (s(args, "bucket"), args["contact_id"].as_i64());
                let rows = every("groups")
                    .iter()
                    .filter(|g| step.is_empty() || g["bucket"] == step.as_str())
                    .flat_map(|g| g["rows"].as_array().cloned().unwrap_or_default().into_iter().map(|r| (s(g, "bucket"), r)))
                    .filter(|(_, r)| contact.is_none() || r["contact_id"].as_i64() == contact)
                    .map(|(b, r)| {
                        vec![Cell::Text(bucket(&b)), day(&r["date"]), day(&r["due"]), text(&r["number"]), state(&r), text(&r["contact"]), Cell::Number(r["age"].to_string()), text(&found["currency"]),
                            number(&r["total"]), number(&r["balance"])]
                    })
                    .collect();
                (word("nav.aging"), heads.map(word).to_vec(), rows)
            }
        }
        _ => return Err(user("error.failed")),
    };
    let xlsx = s(args, "format") == "xlsx";
    let name = joined(&[&title, &x.today], if xlsx { "xlsx" } else { "csv" });
    let (path, rel) = out_file(x, &name)?;
    if xlsx { sheet::xlsx(&path, &heads, &rows) } else { sheet::csv(&path, &heads, &rows) }.map_err(|e| {
        eprintln!("export: {e}");
        user("error.storage")
    })?;
    Ok(json!({ "files": [rel], "names": [name] }))
}
