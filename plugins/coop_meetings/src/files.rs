//! Files to download: workbooks of the roster, the review and the results, the minutes as a Word file, and empty lists to fill in.
use crate::check::{self, Book};
use crate::rows::What;
use crate::rules::Rule;
use crate::sign::Desk;
use crate::store::{self, Acc};
use crate::util::{Ctx, failed, flag, id, line};
use crate::{accounts, import, minutes};
use plugin_kit::rpc::{Fault, Out, Rpc, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, db, unique};
use rust_xlsxwriter::{Format, FormatAlign, Workbook, Worksheet, XlsxError};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const FOLDER: &str = "out";
const KEEP: Duration = Duration::from_secs(86_400);

fn storage(what: &str, e: impl std::fmt::Display) -> Fault {
    failed(what, e);
    user("error.storage")
}

/// A name every system takes, without the ending.
fn clean(name: &str) -> String {
    let s: String = line(name).chars().map(|c| if "/\\:*?\"<>|".contains(c) { ' ' } else { c }).take(80).collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let s = s.trim_matches('.').trim();
    if s.is_empty() { "file".into() } else { s.into() }
}

/// A new folder for one file, so that its name can be the one the person sees. Those of the day before go.
fn place(ctx: &Ctx, name: &str) -> Out<(PathBuf, String)> {
    let all = ctx.env.data.join(FOLDER);
    for old in fs::read_dir(&all).into_iter().flatten().flatten() {
        let age = old.metadata().and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok());
        if age.is_some_and(|a| a > KEEP) {
            let _ = fs::remove_dir_all(old.path());
        }
    }
    let one = unique();
    fs::create_dir_all(all.join(&one)).map_err(|e| storage("folder", e))?;
    Ok((all.join(&one).join(name), format!("{FOLDER}/{one}/{name}")))
}

// ---------- workbooks ----------
enum Cell {
    Text(String),
    Number(i64),
    Empty,
}

fn cell(v: &Value) -> Cell {
    match v {
        Value::String(s) => Cell::Text(s.clone()),
        Value::Number(n) => n.as_i64().map_or(Cell::Empty, Cell::Number),
        _ => Cell::Empty,
    }
}

struct Sheet {
    name: String,
    /// Lines above the heads of the columns.
    notes: Vec<String>,
    heads: Vec<(String, f64)>,
    rows: Vec<Vec<Cell>>,
}

fn page(ws: &mut Worksheet, sheet: &Sheet) -> Result<(), XlsxError> {
    let head = Format::new().set_bold().set_background_color(0xE8F3ED).set_align(FormatAlign::Center);
    let (text, number) = (Format::new().set_text_wrap().set_align(FormatAlign::Top), Format::new().set_num_format("#,##0").set_align(FormatAlign::Top));
    let name: String = sheet.name.chars().filter(|c| !"[]:*?/\\'".contains(*c)).take(31).collect();
    ws.set_name(&name)?;
    for (r, note) in sheet.notes.iter().enumerate() {
        ws.write_string(r as u32, 0, note)?;
    }
    let top = sheet.notes.len() as u32;
    for (c, (title, width)) in sheet.heads.iter().enumerate() {
        ws.write_string_with_format(top, c as u16, title, &head)?;
        ws.set_column_width(c as u16, *width)?;
    }
    ws.set_freeze_panes(top + 1, 0)?;
    for (r, row) in sheet.rows.iter().enumerate() {
        for (c, x) in row.iter().enumerate() {
            let (r, c) = (top + 1 + r as u32, c as u16);
            // Text always goes in as text: a name that begins with `=` is no formula.
            match x {
                Cell::Text(s) if !s.is_empty() => ws.write_string_with_format(r, c, s.chars().take(32_000).collect::<String>(), &text)?,
                Cell::Number(n) => ws.write_number_with_format(r, c, *n as f64, &number)?,
                _ => ws,
            };
        }
    }
    Ok(())
}

fn workbook(ctx: &Ctx, name: &str, sheets: &[Sheet]) -> Rpc {
    let name = format!("{}.xlsx", clean(name));
    let (path, file) = place(ctx, &name)?;
    let write = |path: &Path| -> Result<(), XlsxError> {
        let mut book = Workbook::new();
        for s in sheets {
            page(book.add_worksheet(), s)?;
        }
        book.save(path)
    };
    write(&path).map_err(|e| storage("workbook", e))?;
    Ok(json!({ "file": file, "name": name }))
}

fn width(field: &str) -> f64 {
    match field {
        "name" | "principal" | "holder" | "item" => 18.0,
        "memo" => 30.0,
        _ => 13.0,
    }
}

fn heads(ctx: &Ctx, what: What) -> Vec<(String, f64)> {
    import::fields(what).iter().map(|f| (ctx.say(f.1), width(f.0))).collect()
}

/// An empty list with the heads the import reads back, in the person's language.
pub fn template(app: &App, args: &Value) -> Rpc {
    let what = What::of(&args["what"])?;
    let ctx = Ctx::new(app, &app.db()?)?;
    let (name, note) = match what {
        What::Member => ("sheet.members", None),
        What::Proxy => ("sheet.proxy", Some("record.proxy_means")),
        What::Attend => ("sheet.attend", Some("record.name_means")),
        What::Account => (if args["side"] == "before" { "sheet.before" } else { "sheet.after" }, None),
        What::Item => return Err(user("error.kind")),
    };
    let name = ctx.say(name);
    let notes = note.map(|n| ctx.say(n)).into_iter().collect();
    workbook(&ctx, &name, &[Sheet { name: name.clone(), notes, heads: heads(&ctx, what), rows: vec![] }])
}

fn members(ctx: &Ctx, book: &Book) -> Sheet {
    let mut heads = heads(ctx, What::Member);
    heads.push((ctx.say("member.vote"), 12.0));
    let rows = book.members.iter().zip(&book.out.votes).map(|(m, vote)| {
        let row = m.json(*vote);
        let word = |key: &str| row[key].as_str().filter(|s| !s.is_empty()).map_or(Cell::Empty, |s| Cell::Text(ctx.say(&format!("member.{s}"))));
        import::fields(What::Member)
            .iter()
            .map(|f| if matches!(f.0, "kind" | "status" | "role") { word(f.0) } else { cell(&row[f.0]) })
            .chain([Cell::Text(ctx.say(if *vote { "sheet.yes" } else { "sheet.no" }))])
            .collect()
    });
    Sheet { name: ctx.say("sheet.members"), notes: vec![], heads, rows: rows.collect() }
}

/// The count in one line, or what is missing for one.
fn count_line(ctx: &Ctx, book: &Book) -> String {
    let t = &book.out.tally;
    if let Some(why) = t.why {
        return ctx.say(&format!("tally.why_{why}"));
    }
    let mut out = vec![format!("{} {}", ctx.say("tally.voters"), t.voters)];
    for (key, n) in [("need", t.need), ("direct", Some(t.direct)), ("proxy", Some(t.proxy)), ("sure", Some(t.sure)), ("most", Some(t.most))] {
        if let Some(n) = n {
            out.push(format!("{} {n}", ctx.say(&format!("tally.{key}"))));
        }
    }
    out.push(ctx.say(&if t.state == "met" && t.open > 0 { "tally.met_open".to_string() } else { format!("tally.{}", t.state) }));
    out.join(" · ")
}

fn local(c: &Connection, ms: i64) -> Out<String> {
    Ok(db::one(c, "SELECT strftime('%Y-%m-%d %H:%M', ?1 / 1000, 'unixepoch', 'localtime')", [ms], |r| r.get(0))?.unwrap_or_default())
}

fn review(ctx: &Ctx, c: &Connection, book: &Book) -> Out<Sheet> {
    let target = |t: &str| Cell::Text(ctx.say(&format!("check.in_{t}")));
    let texts = |all: Vec<String>| Cell::Text(all.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n"));
    let paper = |i: usize| {
        let p = &book.proxies[i];
        texts(vec![
            format!("{} {} → {} {}", p.principal, p.principal_no, p.holder, p.holder_no).split_whitespace().collect::<Vec<_>>().join(" "),
            ctx.say(&format!("record.{}", p.relation)),
            ctx.say(if p.paper { "record.paper" } else { "record.no_paper" }),
            [&p.given_date, &p.given_time].into_iter().flatten().cloned().collect::<Vec<_>>().join(" "),
            p.memo.clone(),
        ])
    };
    let came = |i: usize| {
        let a = &book.attends[i];
        [a.name.clone(), a.no.clone(), ctx.say(if a.proxy { "record.proxy" } else { "record.direct" }), a.memo.clone()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ")
    };
    let mut rows = vec![];
    for r in &book.out.reviews {
        rows.push(vec![
            target(r.target),
            Cell::Text(r.no.clone()),
            Cell::Text(r.name.clone()),
            Cell::Text(check::reasons(ctx, &r.reasons)),
            texts(r.attends.iter().map(|i| came(*i)).collect()),
            r.proxy.map_or(Cell::Empty, paper),
            Cell::Text(ctx.say("sheet.waiting")),
            Cell::Empty,
            Cell::Empty,
        ]);
    }
    for i in book.out.settled.iter().rev() {
        let d = &book.decisions[*i];
        let (name, no) = book.about(d);
        let line = book.attends.iter().position(|a| d.target == "attend" && a.id == d.of);
        let proxy = book.proxies.iter().position(|p| d.target == "proxy" && p.id == d.of);
        rows.push(vec![
            target(&d.target),
            Cell::Text(no),
            Cell::Text(name),
            Cell::Text(check::reasons(ctx, &d.reasons)),
            line.map_or(Cell::Empty, |i| Cell::Text(came(i))),
            proxy.map_or(Cell::Empty, paper),
            Cell::Text(check::words(ctx, book, d)),
            Cell::Text(d.memo.clone()),
            Cell::Text(local(c, d.at)?),
        ]);
    }
    let heads = [("sheet.target", 10.0), ("member.no", 9.0), ("member.name", 16.0), ("sheet.reasons", 28.0), ("check.in_attend", 24.0), ("check.in_proxy", 28.0), ("sheet.state", 20.0), ("record.memo", 26.0), ("sheet.at", 17.0)];
    let notes = vec![format!("{} · {}", book.meeting.name, book.meeting.date.clone().unwrap_or_default()), count_line(ctx, book)];
    Ok(Sheet { name: ctx.say("sheet.review"), notes, heads: heads.iter().map(|h| (ctx.say(h.0), h.1)).collect(), rows })
}

fn results(ctx: &Ctx, c: &Connection, book: &Book) -> Out<Vec<Sheet>> {
    let desk = Desk::new(ctx, c, book)?;
    let mut rows = vec![];
    for i in &desk.items {
        let vote = i["kind"] == "vote";
        let n = |key: &str| if vote { cell(&i[key]) } else { Cell::Empty };
        let rule = Rule::read(&i["rule"]).map(|r| r.say(ctx)).unwrap_or_default();
        let out: Vec<&str> = i["excluded"].as_array().into_iter().flatten().filter_map(|e| e["name"].as_str()).collect();
        rows.push(vec![
            cell(&i["no"]),
            cell(&i["title"]),
            Cell::Text(ctx.say(&format!("item.{}", i["kind"].as_str().unwrap_or("other")))),
            Cell::Text(if vote { format!("{} ({rule})", ctx.say(&format!("item.{}", i["rule"]["as"].as_str().unwrap_or("ordinary")))) } else { String::new() }),
            if book.out.tally.settled() { n("present") } else { Cell::Empty },
            n("need"),
            n("yes"),
            n("no_"),
            n("abstain"),
            Cell::Text(ctx.say(&format!("result.{}", i["result"].as_str().unwrap_or("open")))),
            Cell::Text(out.join(", ")),
            cell(&i["excluded_why"]),
        ]);
    }
    let heads = [
        ("item.no_col", 7.0), ("item.name", 30.0), ("item.kind", 10.0), ("item.rule", 32.0), ("record.attends", 9.0), ("tally.need", 9.0), ("item.yes", 9.0), ("item.no", 9.0), ("item.abstain", 9.0), ("item.result", 24.0), ("item.excluded", 18.0),
        ("item.excluded_why", 26.0),
    ];
    let title = format!("{} · {}", book.meeting.name, book.meeting.date.clone().unwrap_or_default());
    let mut heads: Vec<(String, f64)> = heads.iter().map(|h| (ctx.say(h.0), h.1)).collect();
    heads[4].0 = ctx.say("doc.present");
    let mut out = vec![Sheet { name: ctx.say("sheet.results"), notes: vec![title, count_line(ctx, book)], heads, rows }];
    let all = store::accounts(c, book.meeting.id)?;
    let account_heads = self::heads(ctx, What::Account);
    let side = |before: bool| {
        let rows: Vec<Vec<Cell>> = all.iter().filter(|a| a.before == before).map(|a: &Acc| vec![Cell::Text(a.section.clone()), Cell::Text(a.item.clone()), Cell::Number(a.amount)]).collect();
        Sheet { name: ctx.say(if before { "sheet.before" } else { "sheet.after" }), notes: vec![], heads: account_heads.clone(), rows }
    };
    let diff = accounts::diff(&all);
    if !diff.lines.is_empty() {
        let amount = |a: Option<&Acc>| a.map_or(Cell::Empty, |a| Cell::Number(a.amount));
        let rows = diff
            .lines
            .iter()
            .map(|l| {
                let shown = l.after.or(l.before);
                vec![
                    Cell::Text(ctx.say(&format!("account.{}", l.code))),
                    Cell::Text(shown.map_or(String::new(), |a| a.section.clone())),
                    Cell::Text(shown.map_or(String::new(), |a| a.item.clone())),
                    amount(l.before),
                    amount(l.after),
                    l.change().map_or(Cell::Empty, Cell::Number),
                ]
            })
            .collect();
        let heads = [("sheet.state", 10.0), ("account.section", 14.0), ("account.item", 24.0), ("account.before", 16.0), ("account.after", 16.0), ("account.change", 14.0)];
        out.push(Sheet { name: ctx.say("account.diff"), notes: vec![], heads: heads.iter().map(|h| (ctx.say(h.0), h.1)).collect(), rows });
    }
    out.extend([side(true), side(false)].into_iter().filter(|s| !s.rows.is_empty()));
    Ok(out)
}

// ---------- the minutes ----------
fn xml(s: &str) -> String {
    s.chars().filter(|c| !c.is_control() || *c == '\t').collect::<String>().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn font(lang: &str) -> (&'static str, &'static str) {
    match lang {
        "ko" => ("Malgun Gothic", "ko-KR"),
        "ja" => ("Yu Gothic", "ja-JP"),
        "zh-Hans" => ("Microsoft YaHei", "zh-CN"),
        "es" => ("Malgun Gothic", "es-ES"),
        "fr" => ("Malgun Gothic", "fr-FR"),
        "pt-BR" => ("Malgun Gothic", "pt-BR"),
        _ => ("Malgun Gothic", "en-US"),
    }
}

fn styles(lang: &str) -> String {
    let (east, code) = font(lang);
    let latin = if matches!(lang, "ko" | "ja" | "zh-Hans") { east } else { "Calibri" };
    let style = |id: &str, name: &str, look: &str, run: &str| {
        format!(r#"<w:style w:type="paragraph" w:styleId="{id}"><w:name w:val="{name}"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr>{look}</w:pPr><w:rPr>{run}</w:rPr></w:style>"#)
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="{latin}" w:hAnsi="{latin}" w:eastAsia="{east}" w:cs="{latin}"/><w:sz w:val="21"/><w:szCs w:val="21"/><w:lang w:val="{code}" w:eastAsia="{code}"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="60" w:line="320" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>{}{}</w:styles>"#,
        style("Title", "Title", r#"<w:spacing w:after="320"/><w:jc w:val="center"/>"#, r#"<w:b/><w:sz w:val="34"/><w:szCs w:val="34"/>"#),
        style("Heading1", "heading 1", r#"<w:keepNext/><w:spacing w:before="280" w:after="80"/><w:outlineLvl w:val="0"/>"#, r#"<w:b/><w:sz w:val="24"/><w:szCs w:val="24"/>"#),
    )
}

fn document(ctx: &Ctx, m: &Value) -> String {
    let p = |style: &str, text: &str| {
        let look = if style.is_empty() { String::new() } else { format!(r#"<w:pPr><w:pStyle w:val="{style}"/></w:pPr>"#) };
        format!(r#"<w:p>{look}<w:r><w:t xml:space="preserve">{}</w:t></w:r></w:p>"#, xml(text))
    };
    let title = m["title"].as_str().unwrap_or_default();
    let mut body = p("Title", &if m["draft"] == true { format!("{title} {}", ctx.say("doc.draft_mark")) } else { title.to_string() });
    let shown = |x: &&Value| (x["skip"] != true || x["auto"] == true) && x["text"].as_str().is_some_and(|t| !t.is_empty());
    for para in m["paras"].as_array().into_iter().flatten().filter(shown) {
        if let Some(head) = para["head"].as_str() {
            body.push_str(&p("Heading1", head));
        }
        for l in para["text"].as_str().unwrap_or_default().lines() {
            body.push_str(&p("", l));
        }
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1300" w:bottom="1440" w:left="1300" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    )
}

const TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>"#;
const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
const DOC_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#;

fn word(ctx: &Ctx, m: &Value) -> Rpc {
    let name = format!("{}.docx", clean(m["file"].as_str().unwrap_or_default()));
    let (path, file) = place(ctx, &name)?;
    let write = || -> Result<(), Box<dyn std::error::Error>> {
        let mut zip = zip::ZipWriter::new(fs::File::create(&path)?);
        let how = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let (body, looks) = (document(ctx, m), styles(&ctx.env.lang));
        for (part, text) in [("[Content_Types].xml", TYPES), ("_rels/.rels", RELS), ("word/document.xml", &body), ("word/_rels/document.xml.rels", DOC_RELS), ("word/styles.xml", &looks)] {
            zip.start_file(part, how)?;
            zip.write_all(text.as_bytes())?;
        }
        zip.finish()?;
        Ok(())
    };
    write().map_err(|e| storage("document", e))?;
    Ok(json!({ "file": file, "name": name }))
}

pub fn export(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let ctx = Ctx::new(app, &c)?;
    let of = id(args, "meeting")?;
    if args["what"] == "minutes" {
        let asked = json!({ "meeting": of, "public": flag(args, "public")? });
        return word(&ctx, &minutes::get(&ctx, &c, &asked)?);
    }
    let book = Book::load(&c, of)?;
    let (key, sheets) = match args["what"].as_str() {
        Some("members") => ("sheet.members", vec![members(&ctx, &book)]),
        Some("review") => ("sheet.review", vec![review(&ctx, &c, &book)?]),
        Some("results") => ("sheet.results", results(&ctx, &c, &book)?),
        _ => return Err(user("error.kind")),
    };
    workbook(&ctx, &format!("{} {}", book.meeting.name, ctx.say(key)), &sheets)
}
