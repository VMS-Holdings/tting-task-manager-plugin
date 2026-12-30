//! Files for the person to keep, written to the plugin's own folder: the app then puts them in the downloads.
use crate::app::App;
use crate::book::{Book, Staff};
use crate::calc::Line;
use crate::item::{Item, Kind};
use crate::rpc::{Out, Rpc, s, user};
use crate::say::Say;
use crate::{day, ledger, slip};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;

const FOLDER: &str = "tmp/export";
const KEPT: Duration = Duration::from_secs(3600);

// ---------- sheets ----------

/// Typed by a person: a spreadsheet must not take it for a formula.
fn typed(s: &str) -> String {
    if s.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{s}") } else { s.into() }
}

fn csv(rows: &[Vec<String>]) -> String {
    let cell = |s: &String| if s.contains(['"', ',', ';', '\t', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.clone() };
    let lines = rows.iter().map(|r| r.iter().map(cell).collect::<Vec<_>>().join(",") + "\r\n");
    // The mark makes spreadsheets read it as UTF-8.
    format!("\u{feff}{}", lines.collect::<String>())
}

/// Hundredths with a point in any language.
fn plain(n: i64) -> String {
    if n % 100 == 0 { (n / 100).to_string() } else { format!("{}.{:02}", n / 100, n % 100).trim_end_matches('0').into() }
}

fn heads(say: &Say, keys: &[&str]) -> Vec<String> {
    keys.iter().map(|k| say.t(k, &[])).collect()
}

fn ledger_rows(c: &Connection, book: &Book, month: &str, say: &Say) -> Out<Vec<Vec<String>>> {
    let sheet = ledger::sheet(c, book, &ledger::get(c, month)?)?;
    if sheet.lines.is_empty() {
        return Err(user("error.export_nobody"));
    }
    let side = |pay: bool| sheet.items.iter().filter(|i| i.pay == pay).collect::<Vec<&Item>>();
    let (pays, takes) = (side(true), side(false));
    let timed: Vec<&Item> = pays.iter().filter(|i| matches!(i.kind, Kind::Hours | Kind::Days)).copied().collect();
    let shown = |i: &&Item| typed(&i.shown(say));
    let unit = |i: &&Item| typed(&say.t(if i.kind == Kind::Hours { "export.hours" } else { "export.days" }, &[("item", i.shown(say))]));
    let amount = |l: &Line, i: &Item| l.cell(i.id).map_or(0, |c| c.amount);
    let value = |l: &Line, i: &Item| l.cell(i.id).and_then(|c| c.value).unwrap_or(0);

    let mut head = heads(say, &["export.month", "common.name", "common.number", "common.dept", "common.title"]);
    head.extend(pays.iter().map(shown).chain(timed.iter().map(unit)).chain(heads(say, &["total.pay", "total.free", "total.taxable"])));
    head.extend(takes.iter().map(shown).chain(heads(say, &["total.deduct", "total.net"])));

    let width = head.len() - 5;
    let numbers = |lines: &[&Line]| {
        let sum = |f: &dyn Fn(&Line) -> i64| lines.iter().map(|l| f(l)).sum::<i64>();
        let of = |all: &[&Item]| all.iter().map(|i| sum(&|l| amount(l, i)).to_string()).collect::<Vec<_>>();
        let mut out = of(&pays);
        out.extend(timed.iter().map(|i| plain(sum(&|l| value(l, i)))));
        out.extend([sum(&|l| l.pay), sum(&|l| l.free), sum(&|l| l.taxable)].map(|n| n.to_string()));
        out.extend(of(&takes));
        out.extend([sum(&|l| l.deduct), sum(&|l| l.net)].map(|n| n.to_string()));
        out
    };
    let mut rows = vec![head];
    for l in &sheet.lines {
        let p = &l.staff;
        let who = [sheet.month.clone(), typed(&p.name), typed(&p.number), typed(&p.dept), typed(&p.title)];
        // Nothing is known of someone without terms, which is not the same as 0.
        let rest = if l.terms.is_none() { vec![String::new(); width] } else { numbers(&[l]) };
        rows.push(who.into_iter().chain(rest).collect());
    }
    let all: Vec<&Line> = sheet.lines.iter().collect();
    rows.push([sheet.month.clone(), say.t("export.sum", &[]), String::new(), String::new(), String::new()].into_iter().chain(numbers(&all)).collect());
    Ok(rows)
}

/// The heads are the ones the pasted list is read by, so the file can be changed and come back.
fn staff_rows(book: &Book, ids: &[i64], month: &str, say: &Say) -> Out<Vec<Vec<String>>> {
    let items: Vec<&Item> = book.items.iter().filter(|i| i.active && i.in_terms()).collect();
    let mut head = heads(say, &["common.name", "common.number", "common.dept", "common.title", "common.joined", "common.left"]);
    head.extend(items.iter().map(|i| typed(&i.shown(say))));
    head.extend(heads(say, &["staff.family", "staff.infants", "staff.kids"]));
    let row = |p: &Staff| {
        let mut out = vec![typed(&p.name), typed(&p.number), typed(&p.dept), typed(&p.title), p.joined.clone(), p.left.clone().unwrap_or_default()];
        match book.terms_at(p.id, month) {
            Some(t) => out.extend(items.iter().map(|i| t.amount(i.id)).chain([t.family, t.infants, t.kids]).map(|n| n.to_string())),
            None => out.extend(vec![String::new(); items.len() + 3]),
        }
        out
    };
    let rows: Vec<Vec<String>> = book.staff.iter().filter(|p| ids.is_empty() || ids.contains(&p.id)).map(row).collect();
    if rows.is_empty() { Err(user("error.export_nobody")) } else { Ok([head].into_iter().chain(rows).collect()) }
}

// ---------- payslips ----------

const STYLE: &str = "@page{size:A4;margin:14mm}*{box-sizing:border-box}body{margin:0;background:#e9ebee;color:#1c2126;font:10.5pt/1.5 'Apple SD Gothic Neo','Malgun Gothic','Noto Sans KR','Noto Sans CJK KR','Hiragino Sans','Microsoft YaHei',system-ui,sans-serif;-webkit-print-color-adjust:exact;print-color-adjust:exact}\
section{width:210mm;min-height:297mm;margin:8mm auto;padding:14mm;background:#fff;break-after:page}section:last-child{break-after:auto}\
header{display:flex;justify-content:space-between;align-items:flex-end;gap:8mm;border-bottom:2px solid #1c2126;padding-bottom:3mm}h1{margin:0;font-size:18pt;line-height:1.3}.co{font-weight:600;text-align:right;overflow-wrap:anywhere}\
.draft{margin:5mm 0 0;padding:3mm;border:2px dashed #b3261e;color:#b3261e;text-align:center}.draft b{display:block;font-size:26pt;line-height:1.3;letter-spacing:.2em}\
dl{display:grid;grid-template-columns:1fr 1fr;gap:1.5mm 8mm;margin:5mm 0}dl div{display:flex;gap:3mm}dt{flex:0 0 24mm;color:#5a636d}dd{margin:0;overflow-wrap:anywhere}\
.sums{display:flex;border:1px solid #c9ced4;margin:0 0 6mm}.sums div{flex:1;padding:3mm 4mm;border-left:1px solid #c9ced4}.sums div:first-child{border-left:0}.sums span{display:block;color:#5a636d;font-size:9pt}.sums b{font-size:13pt;font-variant-numeric:tabular-nums}.sums .net{background:#eef2f6}\
table{width:100%;border-collapse:collapse;margin:0 0 6mm;table-layout:fixed}th,td{padding:1.6mm 2mm;border-bottom:1px solid #dde1e5;text-align:left;vertical-align:top;overflow-wrap:anywhere}thead th{background:#f4f6f8;border-top:1px solid #1c2126;font-size:9pt}tr{break-inside:avoid}\
.n{text-align:right;font-variant-numeric:tabular-nums}.how{color:#5a636d;font-size:9pt}tfoot th,tfoot td{border-bottom:1px solid #1c2126;font-weight:600}.word{white-space:pre-line;border-left:3px solid #c9ced4;padding-left:4mm;margin:0;overflow-wrap:anywhere}\
@media print{body{background:#fff}section{width:auto;min-height:0;margin:0;padding:0}}";

fn safe(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

fn table(v: &Value, side: &str, say: &Say) -> String {
    let text = |r: &Value, k: &str| safe(r[k].as_str().unwrap_or_default());
    let won = |n: &Value| safe(&say.won(n.as_i64().unwrap_or(0)));
    let word = |k: &str| safe(&say.t(k, &[]));
    let pay = side == "pay";
    let value = |cell: String| if pay { cell } else { String::new() };
    let row = |r: &Value| {
        let time = value(format!("<td class=\"n\">{}</td>", text(r, "value")));
        format!("<tr><td>{}</td>{time}<td class=\"n\">{}</td><td class=\"how\">{}</td></tr>", text(r, "name"), won(&r["amount"]), text(r, "how"))
    };
    let rows: String = v[side].as_array().into_iter().flatten().map(row).collect();
    let time = value(format!("<th class=\"n\" style=\"width:16%\">{}</th>", word("slip.value")));
    format!(
        "<table><thead><tr><th style=\"width:26%\">{}</th>{time}<th class=\"n\" style=\"width:20%\">{}</th><th>{}</th></tr></thead><tbody>{rows}</tbody><tfoot><tr><th>{}</th>{}<td class=\"n\">{}</td><td></td></tr></tfoot></table>",
        word(&format!("slip.{side}")), word("slip.amount"), word("slip.how"), word(&format!("total.{side}")), value("<td></td>".into()), won(&v["totals"][side]),
    )
}

fn page(v: &Value, say: &Say) -> String {
    let text = |k: &str| safe(v[k].as_str().unwrap_or_default());
    let word = |k: &str| safe(&say.t(k, &[]));
    let draft = if v["closed"] == true { String::new() } else { format!("<p class=\"draft\"><b>{}</b>{}</p>", word("slip.draft"), word("slip.draft_note")) };
    let facts: String = slip::facts(v, say).iter().map(|(k, s)| format!("<div><dt>{}</dt><dd>{}</dd></div>", safe(k), safe(s))).collect();
    let sum = |k: &str| format!("<div class=\"{k}\"><span>{}</span><b>{}</b></div>", word(&format!("total.{k}")), safe(&say.won(v["totals"][k].as_i64().unwrap_or(0))));
    let note = if v["word"] == "" { String::new() } else { format!("<p class=\"word\">{}</p>", text("word")) };
    format!(
        "<section><header><h1>{}</h1><div class=\"co\">{}</div></header>{draft}<dl>{facts}</dl><div class=\"sums\">{}{}{}</div>{}{}{note}</section>",
        text("heading"), text("company"), sum("pay"), sum("deduct"), sum("net"), table(v, "pay", say), table(v, "deduct", say),
    )
}

/// One page of A4 for each person. The rule in the head keeps it from loading anything.
fn html(title: &str, slips: &[Value], say: &Say) -> String {
    let pages: String = slips.iter().map(|v| page(v, say)).collect();
    format!(
        "<!doctype html>\n<html lang=\"{}\"><head><meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\"><meta name=\"viewport\" content=\"width=device-width\"><title>{}</title><style>{STYLE}</style></head><body>{pages}</body></html>\n",
        safe(&say.lang), safe(title),
    )
}

// ---------- files ----------

/// Files the person has saved or left by now.
fn sweep(folder: &Path) {
    for f in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if f.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e > KEPT)) {
            let _ = std::fs::remove_dir_all(f.path());
        }
    }
}

/// Fit for any computer, and unlike the ones before it whatever the capitals.
fn file_name(name: &str, kind: &str, used: &mut Vec<String>) -> String {
    let clean: String = name.chars().map(|c| if c.is_alphanumeric() || "-_ ".contains(c) { c } else { '-' }).collect();
    let mut n = 1;
    loop {
        let one = if n == 1 { format!("{}.{kind}", clean.trim()) } else { format!("{} ({n}).{kind}", clean.trim()) };
        if !used.contains(&one.to_lowercase()) {
            used.push(one.to_lowercase());
            return one;
        }
        n += 1;
    }
}

pub fn write(app: &App, v: &Value) -> Rpc {
    let (c, say, data) = (app.db()?, app.say(), app.env().data);
    let book = Book::load(&c)?;
    let month = s(v, "month");
    let ids: Vec<i64> = v["staff"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
    let name = |key: &str, when: &str| format!("{}-{when}", say.t(key, &[]));
    let mut used = vec![];
    let (n, files): (usize, Vec<(String, String)>) = match v["what"].as_str().unwrap_or_default() {
        "ledger" => {
            let rows = ledger_rows(&c, &book, &month, &say)?;
            (rows.len() - 2, vec![(file_name(&name("export.file_ledger", &month), "csv", &mut used), csv(&rows))])
        }
        "staff" => {
            let today = day::today();
            let rows = staff_rows(&book, &ids, &ledger::work_month(&c)?, &say)?;
            (rows.len() - 1, vec![(file_name(&name("export.file_staff", &day::write(today)), "csv", &mut used), csv(&rows))])
        }
        "slips" => {
            let slips = slip::many(&c, &book, &month, &ids, &say)?;
            if slips.is_empty() {
                return Err(user("error.export_nobody"));
            }
            let title = name("export.file_slips", &month);
            let one = |v: &Value| {
                let title = format!("{title}-{}", v["name"].as_str().unwrap_or_default());
                (file_name(&title, "html", &mut used), html(&title, std::slice::from_ref(v), &say))
            };
            (slips.len(), if v["each"] == true { slips.iter().map(one).collect() } else { vec![(file_name(&title, "html", &mut used), html(&title, &slips, &say))] })
        }
        _ => return Err(user("error.failed")),
    };
    sweep(&data.join(FOLDER));
    let folder = format!("{FOLDER}/{}", day::batch());
    let kept = std::fs::create_dir_all(data.join(&folder)).and_then(|()| files.iter().try_for_each(|(name, text)| std::fs::write(data.join(&folder).join(name), text)));
    if let Err(e) = kept {
        eprintln!("export: {e}");
        return Err(user("error.storage"));
    }
    Ok(json!({ "files": files.iter().map(|(name, _)| format!("{folder}/{name}")).collect::<Vec<_>>(), "n": n }))
}
