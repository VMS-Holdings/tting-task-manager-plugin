//! CSV files that a spreadsheet opens, in the plugin's own folder: the app then asks where to save them.
use crate::app::App;
use crate::book::{Book, Kind, Leave};
use crate::day::{self, DAY};
use crate::judge::{self, Month};
use crate::rpc::{Rpc, user};
use crate::state;
use crate::text::Texts;
use chrono::{Datelike, NaiveDate, NaiveDateTime};
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;

const FOLDER: &str = "tmp/export";
const KEPT: Duration = Duration::from_secs(3600);

/// A day in the app's language, by one of the `date.*` texts.
pub fn day_words(texts: &Texts, lang: &str, key: &str, d: NaiveDate) -> String {
    let pick = |key: &str, n: usize| texts.t(lang, key, &[]).split('|').nth(n).unwrap_or_default().to_string();
    let vars = [
        ("y", d.year().to_string()), ("m", d.month().to_string()), ("d", d.day().to_string()), ("month", pick("date.months", d.month0() as usize)),
        ("weekday", pick("date.weekdays", d.weekday().num_days_from_monday() as usize)),
    ];
    texts.t(lang, key, &vars)
}

/// Typed by a person: a spreadsheet must not take it for a formula.
fn typed(s: &str) -> String {
    if s.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{s}") } else { s.into() }
}

fn csv(rows: &[Vec<String>]) -> String {
    let cell = |s: &String| if s.contains(['"', ',', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.clone() };
    let lines = rows.iter().map(|r| r.iter().map(cell).collect::<Vec<_>>().join(",") + "\r\n");
    format!("\u{feff}{}", lines.collect::<String>())
}

fn some(n: i64, text: impl Fn(i64) -> String) -> String {
    if n == 0 { String::new() } else { text(n) }
}

pub fn kind_name(texts: &Texts, lang: &str, l: &Leave) -> String {
    if l.kind == Kind::Other && !l.label.is_empty() { l.label.clone() } else { texts.t(lang, &format!("kind.{}", l.kind.name()), &[]) }
}

/// Files the person has saved or left by now.
fn sweep(folder: &Path) {
    for f in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let old = f.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e > KEPT));
        if old {
            let _ = std::fs::remove_dir_all(f.path());
        }
    }
}

pub fn write(app: &App, v: &Value, now: NaiveDateTime) -> Rpc {
    let e = app.env();
    let c = app.db()?;
    let b = Book::load(&c)?;
    let month = state::month(&c, v["month"].as_str(), now)?;
    let r = judge::records(&c, &b, month)?;
    let m = Month::of(&b, &r, month, now);
    let say = |key: &str| e.texts.t(&e.lang, key, &[]);
    let days = |n: i64| crate::form::number(n).to_string();
    let what = v["what"].as_str().unwrap_or_default();
    let (head, rows): (&[&str], Vec<Vec<String>>) = match what {
        "sums" => (
            &["month.staff", "sum.workdays", "sum.came", "sum.worked", "sum.extra", "sum.late", "export.late_min", "sum.early", "export.early_min", "sum.absent", "sum.missing", "sum.leave"],
            m.lines.iter().map(|l| {
                let s = &l.sum;
                vec![
                    typed(&l.staff.name), s.workdays.to_string(), s.came.to_string(), day::write_length(s.worked), day::write_length(s.extra), s.late.0.to_string(), s.late.1.to_string(), s.early.0.to_string(),
                    s.early.1.to_string(), days(s.absent), s.missing.to_string(), days(s.leave),
                ]
            }).collect(),
        ),
        "records" => (
            &["month.staff", "person.day", "person.came", "person.went", "common.next_day", "person.rest", "person.worked", "person.extra", "export.late_min", "export.early_min", "person.verdict", "person.note"],
            m.lines.iter().flat_map(|l| l.cells.iter().filter_map(move |x| Some((l, x, x.rec?)))).map(|(l, x, r)| {
                let time = |t: Option<i64>| t.map(day::write_time).unwrap_or_default();
                let next = if r.went.is_some_and(|w| w >= DAY) { say("common.next_day_short") } else { String::new() };
                vec![
                    typed(&l.staff.name), day::write(x.day), time(r.came), time(r.went), next, r.rest.map(|n| n.to_string()).unwrap_or_default(), x.worked.map(day::write_length).unwrap_or_default(),
                    some(x.extra, day::write_length), some(x.late, |n| n.to_string()), some(x.early, |n| n.to_string()), say(&format!("cell.{}", x.state)), typed(&r.note),
                ]
            }).collect(),
        ),
        "leaves" => {
            let mut all: Vec<&Leave> = b.leaves.iter().collect();
            all.sort_by_key(|l| (l.first, l.id));
            let row = |l: &&Leave| {
                let kind = typed(&kind_name(&e.texts, &e.lang, l));
                vec![typed(b.name(l.staff)), kind, day::write(l.first), day::write(l.last), days(b.cost(l).0), typed(&l.reason), say(&format!("status.{}", l.stage.name())), typed(&l.why)]
            };
            (&["leave.staff", "leave.kind", "leave.from", "leave.to", "export.days", "leave.reason", "leave.state", "leave.why"], all.iter().map(row).collect())
        }
        _ => return Err(user("error.failed")),
    };
    if rows.is_empty() {
        return Err(user("error.no_export"));
    }
    let n = rows.len();
    let table: Vec<Vec<String>> = [head.iter().map(|k| say(k)).collect()].into_iter().chain(rows).collect();
    let when = if what == "leaves" { day::write(now.date()) } else { day::write_month(month) };
    let name: String = say(&format!("export.file_{what}")).chars().map(|c| if c.is_alphanumeric() || "-_ ".contains(c) { c } else { '-' }).collect();
    sweep(&e.data.join(FOLDER));
    let file = format!("{FOLDER}/{}/{name}-{when}.csv", day::batch());
    let path = e.data.join(&file);
    let kept = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&path, csv(&table)));
    if let Err(e) = kept {
        eprintln!("export: {e}");
        return Err(user("error.storage"));
    }
    Ok(json!({ "file": file, "n": n }))
}
