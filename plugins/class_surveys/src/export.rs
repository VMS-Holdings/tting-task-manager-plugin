//! What is handed to others: a ZIP with a list of certificates and their files, and the list as CSV.
use crate::app::App;
use crate::files;
use crate::rpc::{Out, user};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs::File;
use std::io::Write;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const STYLE: &str = "body{font:14px/1.5 system-ui,sans-serif;color:#1b2430;max-width:1100px;margin:32px auto;padding:0 24px}\
h1{font-size:22px;margin:0 0 4px}p{margin:0 0 4px;color:#4a5564}table{border-collapse:collapse;width:100%;margin-top:20px}\
th,td{text-align:left;vertical-align:top;padding:8px 10px;border-bottom:1px solid #d5dae1}th{border-bottom:2px solid #1d4a7a;font-size:13px}\
td{overflow-wrap:anywhere}.day{white-space:nowrap;font-variant-numeric:tabular-nums}.none{color:#a3262c}a{color:#1d4a7a}\
@media print{body{margin:0;padding:0;max-width:none;font-size:11px}thead{display:table-header-group}tr{break-inside:avoid}a{color:inherit;text-decoration:none}@page{margin:14mm}}";

fn esc(text: &str) -> String {
    text.chars()
        .fold(String::with_capacity(text.len()), |mut s, c| {
            match c {
                '&' => s.push_str("&amp;"),
                '<' => s.push_str("&lt;"),
                '>' => s.push_str("&gt;"),
                '"' => s.push_str("&quot;"),
                '\'' => s.push_str("&#39;"),
                c => s.push(c),
            }
            s
        })
}

fn link(path: &str) -> String {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"-_.~/".contains(&b);
    path.bytes()
        .map(|b| {
            if plain(b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// A cell that starts like a formula would run in a spreadsheet; the quote mark keeps it text.
fn cell(text: &str) -> String {
    let text = if text.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{text}")
    } else {
        text.to_string()
    };
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text
    }
}

struct Words<'a> {
    app: &'a App,
    lang: String,
}

impl Words<'_> {
    fn t(&self, key: &str) -> String {
        self.app.env().texts.t(&self.lang, key, &[])
    }

    fn whose(&self, c: &Value) -> String {
        c["vessel_name"]
            .as_str()
            .filter(|n| !n.is_empty())
            .map_or_else(|| self.t("common.company"), String::from)
    }

    fn expires(&self, c: &Value) -> String {
        match c["expires"].as_str() {
            Some(day) => day.to_string(),
            None if c["form"] == "none" => self.t("certs.never"),
            None => String::new(),
        }
    }

    fn csv(&self, certs: &[Value]) -> String {
        let head = [
            "vessel", "cert", "form", "number", "issuer", "issued", "expires", "files",
        ]
        .map(|k| self.t(&format!("table.{k}")));
        let mut lines = vec![head.iter().map(|h| cell(h)).collect::<Vec<_>>().join(",")];
        for c in certs {
            let text = |k: &str| c[k].as_str().unwrap_or_default().to_string();
            let form = c["form"]
                .as_str()
                .map_or(String::new(), |f| self.t(&format!("form.{f}")));
            let files = c["file_rows"]
                .as_array()
                .map_or(c["files"].as_u64().unwrap_or(0), |f| f.len() as u64)
                .to_string();
            let row = [
                self.whose(c),
                text("name"),
                form,
                text("number"),
                text("issuer"),
                text("issued"),
                text("expires"),
                files,
            ];
            lines.push(row.iter().map(|x| cell(x)).collect::<Vec<_>>().join(","));
        }
        format!("\u{feff}{}\r\n", lines.join("\r\n"))
    }
}

fn rows(c: &Value) -> impl Iterator<Item = &Value> {
    c["file_rows"].as_array().into_iter().flatten()
}

fn words(app: &App) -> Words<'_> {
    Words {
        app,
        lang: app.env().lang,
    }
}

fn stuck(e: impl std::fmt::Display) -> crate::rpc::Fault {
    eprintln!("export: {e}");
    user("error.storage")
}

/// `name.pdf`, then `name (2).pdf`. Systems that do not tell `A` from `a` unpack it too.
fn unique(taken: &mut HashSet<String>, name: &str) -> String {
    let name = files::safe_name(name);
    let (stem, ext) = name
        .rsplit_once('.')
        .map_or((name.clone(), String::new()), |(a, b)| {
            (a.to_string(), format!(".{b}"))
        });
    let mut n = 1;
    loop {
        let one = if n == 1 {
            name.clone()
        } else {
            format!("{stem} ({n}){ext}")
        };
        if taken.insert(one.to_lowercase()) {
            return one;
        }
        n += 1;
    }
}

/// `certs`: rows of the `certs` method with `file_rows: [{name, path}]`, in the order to show. `missing` counts those without a file.
pub fn bundle(app: &App, certs: &[Value], to: &str, recipient: &str, title: &str) -> Out<Value> {
    let w = words(app);
    let title = Some(title.trim())
        .filter(|t| !t.is_empty())
        .map_or_else(|| w.t("bundle.default_subject"), String::from);
    let (inner, real) = files::outgoing(app, &format!("{title}.zip"))?;
    let mut zip = ZipWriter::new(File::create(real).map_err(stuck)?);
    let plain = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let (mut taken, mut missing, mut body) = (HashSet::new(), 0, String::new());
    for (n, c) in certs.iter().enumerate() {
        let mut links = vec![];
        for f in rows(c) {
            let Ok(from) = files::inside(app, f["path"].as_str().unwrap_or_default()) else {
                continue;
            };
            let name = unique(&mut taken, f["name"].as_str().unwrap_or_default());
            let mut from = File::open(from).map_err(stuck)?;
            zip.start_file(format!("files/{name}"), plain)
                .map_err(stuck)?;
            std::io::copy(&mut from, &mut zip).map_err(stuck)?;
            links.push(format!(
                "<a href=\"{}\">{}</a>",
                link(&format!("files/{name}")),
                esc(&name)
            ));
        }
        if links.is_empty() {
            missing += 1;
            links.push(format!(
                "<span class=\"none\">{}</span>",
                esc(&w.t("bundle.no_file"))
            ));
        }
        let text = |k: &str| esc(c[k].as_str().unwrap_or_default());
        body.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td class=\"day\">{}</td><td class=\"day\">{}</td><td>{}</td></tr>\n",
            n + 1,
            text("name"),
            esc(&w.whose(c)),
            text("number"),
            text("issuer"),
            text("issued"),
            esc(&w.expires(c)),
            links.join("<br>")
        ));
    }
    let place = ["charterer", "port", "flag", "insurer"]
        .contains(&to)
        .then(|| w.t(&format!("bundle.{to}")));
    let who: Vec<String> = place
        .into_iter()
        .chain(Some(recipient.trim().to_string()).filter(|r| !r.is_empty()))
        .collect();
    let line = |key: &str, value: &str| format!("<p>{}: {}</p>", esc(&w.t(key)), esc(value));
    let head = [
        "cert", "vessel", "number", "issuer", "issued", "expires", "files",
    ]
    .map(|k| {
        format!(
            "<th scope=\"col\">{}</th>",
            esc(&w.t(&format!("table.{k}")))
        )
    });
    let html = format!(
        "<!doctype html>\n<html lang=\"{}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>{}</title><style>{STYLE}</style></head>\n<body><h1>{}</h1>{}{}\n<table><thead><tr><th></th>{}</tr></thead><tbody>\n{body}</tbody></table></body></html>\n",
        esc(&w.lang),
        esc(&title),
        esc(&title),
        if who.is_empty() {
            String::new()
        } else {
            line("bundle.for", &who.join(" · "))
        },
        line(
            "bundle.made_on",
            &chrono::Local::now().format("%Y-%m-%d").to_string()
        ),
        head.join(""),
    );
    let list = files::safe_name(&w.t("bundle.list"));
    for (name, text) in [
        (format!("{list}.html"), html),
        (format!("{list}.csv"), w.csv(certs)),
    ] {
        zip.start_file(name, plain).map_err(stuck)?;
        zip.write_all(text.as_bytes()).map_err(stuck)?;
    }
    zip.finish().map_err(stuck)?;
    Ok(json!({ "file": inner, "missing": missing }))
}

pub fn csv(app: &App, certs: &[Value]) -> Out<Value> {
    let w = words(app);
    let (inner, real) = files::outgoing(app, &format!("{}.csv", w.t("bundle.list")))?;
    std::fs::write(real, w.csv(certs)).map_err(stuck)?;
    let missing = certs.iter().filter(|c| rows(c).next().is_none()).count();
    Ok(json!({ "file": inner, "missing": missing }))
}
