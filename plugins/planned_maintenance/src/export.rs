//! Sheets and the page to print, written below the data folder. The app copies them to the downloads.
use crate::app::{App, Env};
use crate::files::{safe_name, sweep};
use crate::reader::all;
use crate::rpc::{Fault, Out, Rpc, s, user};
use crate::store::batch;
use chrono::{DateTime, Datelike, Local, NaiveDate, Timelike};
use rust_xlsxwriter::{ExcelDateTime, Format, FormatAlign, FormatBorder, Workbook, XlsxError};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

/// The most a cell of a sheet can hold.
const CELL: usize = 32_767;
const FLAGS: [&str; 5] = ["critical", "class", "safety", "env", "approval"];

fn broken(e: impl std::fmt::Display) -> Fault {
    eprintln!("export: {e}");
    user("error.storage")
}

/// A new folder for each file, so the name a person sees stays the same.
fn place(app: &App, name: &str) -> Out<(String, PathBuf)> {
    sweep(app);
    let path = format!("out/{}/{}", batch(), safe_name(name));
    let full = app.env().data.join(&path);
    fs::create_dir_all(full.parent().unwrap_or(&full)).map_err(broken)?;
    Ok((path, full))
}

#[derive(Clone, PartialEq, Debug)]
pub enum Cell {
    None,
    Text(String),
    Num(f64),
    Day(NaiveDate),
    /// Milliseconds.
    Moment(i64),
}

fn txt(v: &Value) -> Cell {
    v.as_str().filter(|t| !t.is_empty()).map_or(Cell::None, |t| Cell::Text(t.into()))
}

fn num(v: &Value) -> Cell {
    v.as_f64().map_or(Cell::None, Cell::Num)
}

fn day(v: &Value) -> Cell {
    v.as_str().and_then(|d| d.parse().ok()).map_or(Cell::None, Cell::Day)
}

impl Cell {
    pub fn text(self) -> String {
        match self {
            Cell::None | Cell::Moment(_) => String::new(),
            Cell::Text(t) => t,
            Cell::Num(n) => n.to_string(),
            Cell::Day(d) => d.to_string(),
        }
    }
}

/// The words and names that sheets, pages and cards are written with.
pub struct Words {
    e: Env,
    vessels: HashMap<i64, String>,
    ranks: HashMap<i64, String>,
    currency: String,
}

impl Words {
    pub fn load(app: &App, lang: &str) -> Out<Words> {
        let state = app.call("state", &json!({}))?;
        let names = |key: &str| state[key].as_array().into_iter().flatten().filter_map(|r| Some((r["id"].as_i64()?, s(r, "name")))).collect();
        let e = Env { lang: lang.into(), ..app.env() };
        Ok(Words { e, vessels: names("vessels"), ranks: names("ranks"), currency: s(&state["settings"], "currency") })
    }

    pub fn t(&self, key: &str) -> String {
        self.with(key, &[])
    }

    pub fn with(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.e.texts.t(&self.e.lang, key, vars)
    }

    /// The word for a value such as `state.overdue`, or the value itself when there is none.
    fn word(&self, group: &str, value: &Value) -> Cell {
        let Some(value) = value.as_str().filter(|v| !v.is_empty()) else { return Cell::None };
        let key = format!("{group}{value}");
        let text = self.t(&key);
        Cell::Text(if text == key { value.into() } else { text })
    }

    pub fn vessel(&self, v: &Value) -> Cell {
        v.as_i64().and_then(|id| self.vessels.get(&id)).map_or(Cell::None, |n| Cell::Text(n.clone()))
    }

    fn rank(&self, v: &Value) -> Cell {
        v.as_i64().and_then(|id| self.ranks.get(&id)).map_or(Cell::None, |n| Cell::Text(n.clone()))
    }

    fn flags(&self, v: &Value) -> Cell {
        let on: Vec<String> = FLAGS.iter().filter(|k| v[**k] == true).map(|k| self.t(&format!("flag.{k}"))).collect();
        if on.is_empty() { Cell::None } else { Cell::Text(on.join(", ")) }
    }

    pub fn hours(&self, v: &Value) -> String {
        self.with("unit.h", &[("n", v.to_string())])
    }

    fn minutes(&self, minutes: i64) -> String {
        let of = |key: &str, n: i64| (n > 0).then(|| self.with(key, &[("n", n.to_string())]));
        [of("unit.h", minutes / 60), of("unit.min", minutes % 60)].into_iter().flatten().collect::<Vec<_>>().join(" ")
    }

    fn weekday(&self, n: i64) -> &'static str {
        let names = match self.e.lang.as_str() {
            "ko" => ["월", "화", "수", "목", "금", "토", "일"],
            "ja" => ["月", "火", "水", "木", "金", "土", "日"],
            "zh-Hans" => ["一", "二", "三", "四", "五", "六", "日"],
            "es" => ["lun", "mar", "mié", "jue", "vie", "sáb", "dom"],
            "fr" => ["lun", "mar", "mer", "jeu", "ven", "sam", "dim"],
            "pt-BR" => ["seg", "ter", "qua", "qui", "sex", "sáb", "dom"],
            _ => ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
        };
        names[(n.clamp(1, 7) - 1) as usize]
    }

    /// The words of `interval.every_…` need plural forms, which only the screen can make.
    fn interval(&self, i: &Value) -> String {
        let t = |key: &str, name: &str, value: String| self.with(key, &[(name, value)]);
        let joined = |key: &str| i[key].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join(", ");
        let n = i["n"].as_i64().unwrap_or(0);
        match i["kind"].as_str().unwrap_or_default() {
            "every" => format!("{n} {}", self.t(&format!("unit.{}", s(i, "unit")))),
            "hours" => t("interval.hours", "n", i["n"].to_string()),
            "yearly" => t("interval.yearly", "dates", joined("dates")),
            "weekday" => t("interval.weekday", "days", i["days"].as_array().into_iter().flatten().filter_map(Value::as_i64).map(|d| self.weekday(d)).collect::<Vec<_>>().join(", ")),
            "condition" => format!("{} {n} {}", self.t(&format!("condition.{}", s(i, "at"))), self.t("unit.day")),
            "once" => t("interval.once", "on", s(i, "on")),
            _ => self.t("interval.call"),
        }
    }

    /// A value in the list of changes as a person reads it.
    pub fn value(&self, field: &str, v: &Value) -> Cell {
        match (field, v) {
            (_, Value::Null) => Cell::None,
            ("photo", _) => Cell::Text(self.t("change.photo")),
            (_, Value::Bool(on)) => Cell::Text(self.t(if *on { "card.on" } else { "card.off" })),
            ("rank", _) => self.rank(v),
            ("minutes", _) => Cell::Text(self.minutes(v.as_i64().unwrap_or(0))),
            (_, Value::Number(_)) => num(v),
            ("flags", Value::Object(_)) => self.flags(v),
            ("intervals", Value::Array(some)) => Cell::Text(some.iter().map(|i| self.interval(i)).collect::<Vec<_>>().join(", ")),
            (_, Value::Array(some)) => {
                let names: Vec<String> = some.iter().map(|x| x.as_str().map_or_else(|| s(x, "name"), String::from)).collect();
                Cell::Text(names.join(", "))
            }
            (_, Value::String(text)) => {
                let date = day(v);
                let groups: &[&str] = match field {
                    "kind" => &["kind.", "stay."],
                    "condition" => &["condition."],
                    "by" => &["def.by_"],
                    "timing" => &["def.when_"],
                    _ => &[],
                };
                let word = groups.iter().map(|g| (format!("{g}{text}"), self.t(&format!("{g}{text}")))).find(|(key, word)| key != word);
                match word {
                    Some((_, word)) => Cell::Text(word),
                    None if date != Cell::None => date,
                    None => txt(v),
                }
            }
            (_, Value::Object(_)) => txt(&v["name"]),
        }
    }
}

fn part(r: &Value) -> Cell {
    let name = r["component_name"].as_str().or(r["name"].as_str()).unwrap_or_default();
    let above = r["path"].as_array().into_iter().flatten().filter_map(Value::as_str);
    txt(&json!(above.chain([name]).collect::<Vec<_>>().join(" > ")))
}

type Rows = (Vec<String>, Vec<Vec<Cell>>);

fn rows(app: &App, w: &Words, what: &str, args: &Value) -> Out<Rows> {
    let heads = |keys: &[&str]| keys.iter().map(|k| w.t(k)).collect::<Vec<_>>();
    let cost = format!("{} ({})", w.t("col.cost"), w.currency);
    Ok(match what {
        "jobs" => (
            heads(&["col.vessel", "col.job", "col.part", "col.rank", "col.condition", "col.due", "col.due_hours", "col.counter", "col.last", "col.class_code", "col.flags", "col.moves"]),
            all(app, "jobs.list", args)?.iter().map(|r| {
                vec![txt(&r["vessel_name"]), txt(&r["name"]), part(r), w.rank(&r["rank"]), w.word("state.", &r["state"]), day(&r["due"]), num(&r["due_hours"]), num(&r["counter"]), day(&r["last_on"]),
                    txt(&r["class_code"]), w.flags(&r["flags"]), num(&r["moves"])]
            }).collect(),
        ),
        "history" => {
            let mut h = heads(&["col.done_on", "completion.approval", "col.vessel", "col.job", "col.part", "col.due", "col.late", "col.due_hours", "col.done_hours", "col.condition", "col.by"]);
            h.extend([cost, w.t("col.memo")]);
            (h, all(app, "history.list", args)?.iter().map(|r| {
                let approval = if r["approval"] == "none" { Cell::None } else { w.word("completion.approval_", &r["approval"]) };
                vec![day(&r["done_on"]), approval, txt(&r["vessel_name"]), txt(&r["name"]), part(r), day(&r["due_on"]), num(&r["late"]), num(&r["due_hours"]), num(&r["done_hours"]), w.word("condition.", &r["condition"]),
                    txt(&r["by"]), num(&r["cost"]), txt(&r["memo"])]
            }).collect())
        }
        "overdue" => (
            heads(&["report.which", "col.vessel", "col.job", "col.part", "col.due", "col.due_hours", "col.done_on", "col.late", "col.flags", "col.moves", "col.reason"]),
            all(app, "report.overdue", args)?.iter().map(|r| {
                let which = if r["done_on"].is_null() { "report.open" } else { "report.late" };
                vec![Cell::Text(w.t(which)), w.vessel(&r["vessel"]), txt(&r["name"]), txt(&r["component_name"]), day(&r["due"]), num(&r["due_hours"]), day(&r["done_on"]), num(&r["late"]),
                    w.flags(&json!({ "critical": r["critical"] })), num(&r["moves"]), txt(&r["reason"])]
            }).collect(),
        ),
        "hours" => {
            let year = args["year"].as_i64().unwrap_or(i64::from(app.today().year()));
            let mut h = heads(&["col.vessel", "col.part"]);
            h.extend((1..=12).map(|m| format!("{year}-{m:02}")));
            h.push(w.t("col.total"));
            (h, all(app, "hours.monthly", &json!({ "year": year, "vessel": args["vessel"] }))?.iter().map(|r| {
                let mut row = vec![w.vessel(&r["vessel"]), txt(&r["name"])];
                row.extend((0..12).map(|m| num(&r["months"][m])));
                row.push(num(&r["total"]));
                row
            }).collect())
        }
        "critical" => (
            heads(&["col.vessel", "col.part", "col.class_code", "col.condition", "report.overdue_n", "col.next", "col.jobs"]),
            all(app, "report.critical", args)?.iter().map(|r| {
                vec![w.vessel(&r["vessel"]), part(r), txt(&r["class_code"]), w.word("condition.", &r["condition"]), num(&r["overdue"]), day(&r["next_due"]), num(&r["jobs"])]
            }).collect(),
        ),
        "conditions" => (
            heads(&["col.vessel", "col.part", "col.condition", "report.since", "report.overdue_n", "col.jobs"]),
            all(app, "report.conditions", args)?.iter().map(|r| vec![w.vessel(&r["vessel"]), part(r), w.word("condition.", &r["condition"]), day(&r["on"]), num(&r["overdue"]), num(&r["jobs"])]).collect(),
        ),
        "changes" => (
            heads(&["col.when", "col.who", "report.ai", "filter.type_label", "col.what", "col.vessel", "col.field", "col.from", "col.to"]),
            all(app, "changes.list", args)?.iter().map(|r| {
                let field = s(r, "field");
                vec![r["at"].as_i64().map_or(Cell::None, Cell::Moment), txt(&r["by"]), if r["ai"] == true { Cell::Text(w.t("report.ai")) } else { Cell::None }, w.word("target.", &r["target"]), txt(&r["name"]),
                    w.vessel(&r["vessel"]), w.word("change.", &r["field"]), w.value(&field, &r["was"]), w.value(&field, &r["now"])]
            }).collect(),
        ),
        _ => return Err(Fault(crate::rpc::USER_ERROR, format!("unknown table: {what}"))),
    })
}

/// How wide a text is, where a Chinese, Japanese or Korean sign takes two.
fn wide(text: &str) -> usize {
    text.lines().map(|l| l.chars().map(|c| if c < '\u{1100}' { 1 } else { 2 }).sum()).max().unwrap_or(0)
}

fn local(ms: i64) -> Option<chrono::NaiveDateTime> {
    Some(DateTime::from_timestamp_millis(ms)?.with_timezone(&Local).naive_local())
}

fn write(name: &str, (heads, rows): &Rows) -> Result<Vec<u8>, XlsxError> {
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    sheet.set_name(name)?;
    let head = Format::new().set_bold().set_border_bottom(FormatBorder::Thin).set_align(FormatAlign::VerticalCenter);
    let (days, moments) = (Format::new().set_num_format("yyyy-mm-dd"), Format::new().set_num_format("yyyy-mm-dd hh:mm"));
    let numbers = Format::new().set_num_format("#,##0.##;-#,##0.##;0");
    let whole = Format::new().set_num_format("#,##0");
    let mut widths: Vec<usize> = heads.iter().map(|h| wide(h) + 4).collect();
    for (c, h) in heads.iter().enumerate() {
        sheet.write_string_with_format(0, c as u16, h, &head)?;
    }
    for (r, row) in rows.iter().enumerate() {
        for (c, cell) in row.iter().enumerate() {
            let (y, x) = (r as u32 + 1, c as u16);
            let width = match cell {
                Cell::None => 0,
                // `write_string` never makes a formula of `=…` or `+…`.
                Cell::Text(t) => {
                    sheet.write_string(y, x, t.chars().take(CELL).collect::<String>())?;
                    wide(t)
                }
                Cell::Num(n) => {
                    sheet.write_number_with_format(y, x, *n, if n.fract() == 0.0 { &whole } else { &numbers })?;
                    10
                }
                Cell::Day(d) => {
                    sheet.write_datetime_with_format(y, x, ExcelDateTime::from_ymd(d.year() as u16, d.month() as u8, d.day() as u8)?, &days)?;
                    11
                }
                Cell::Moment(ms) => {
                    if let Some(at) = local(*ms) {
                        let date = ExcelDateTime::from_ymd(at.year() as u16, at.month() as u8, at.day() as u8)?;
                        sheet.write_datetime_with_format(y, x, date.and_hms(at.hour() as u16, at.minute() as u8, at.second() as u8)?, &moments)?;
                    }
                    17
                }
            };
            widths[c] = widths[c].max(width + 2);
        }
    }
    for (c, w) in widths.iter().enumerate() {
        sheet.set_column_width(c as u16, (*w).clamp(8, 60) as f64)?;
    }
    sheet.set_freeze_panes(1, 0)?;
    sheet.autofilter(0, 0, rows.len() as u32, heads.len() as u16 - 1)?;
    book.save_to_buffer()
}

pub fn xlsx(app: &App, args: &Value) -> Rpc {
    let (w, what) = (Words::load(app, &app.env().lang)?, s(args, "what"));
    // The page of the list on the screen is no filter.
    let mut asked = args["args"].as_object().cloned().unwrap_or_default();
    asked.remove("limit");
    asked.remove("offset");
    let asked = Value::Object(asked);
    let table = rows(app, &w, &what, &asked)?;
    let name = w.t(&format!("sheet_name.{what}"));
    let of = asked["vessel"].as_i64().and_then(|v| w.vessels.get(&v)).map(|v| format!("{v} ")).unwrap_or_default();
    let (file, full) = place(app, &format!("{of}{name} {}.xlsx", app.today()))?;
    fs::write(full, write(&name, &table).map_err(broken)?).map_err(broken)?;
    Ok(json!({ "file": file, "rows": table.1.len() }))
}

fn escape(text: &str) -> String {
    text.chars().fold(String::new(), |mut out, c| {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
        out
    })
}

const STYLE: &str = "@page{size:A4;margin:14mm}*{box-sizing:border-box}body{font:11pt/1.5 system-ui,sans-serif;color:#111;max-width:182mm;margin:8mm auto;padding:0 4mm;overflow-wrap:anywhere}\
h1{font-size:18pt;line-height:1.3;margin:2mm 0 1mm}h2{font-size:11pt;margin:6mm 0 1.5mm}p{margin:0}.top{display:flex;justify-content:space-between;gap:6mm;font-size:9.5pt;color:#444}\
.hint{background:#f1f1f1;padding:2mm 3mm;margin-bottom:5mm;font-size:9.5pt}dl{display:grid;grid-template-columns:1fr 1fr;border-top:1px solid #999;margin:4mm 0 0}dl div{display:grid;grid-template-columns:30mm 1fr;border-bottom:1px solid #ccc;padding:1.2mm 0}\
dt{color:#444}dd{margin:0}.text{white-space:pre-wrap}ul{list-style:none;margin:0;padding:0}li{display:flex;gap:3mm;padding:1mm 0;break-inside:avoid}.box{flex:none;width:4.5mm;height:4.5mm;border:1.2px solid #111;margin-top:.7mm}\
table{border-collapse:collapse;width:100%}th,td{border-bottom:1px solid #ccc;text-align:left;padding:1.2mm 2mm 1.2mm 0}th{color:#444;font-weight:400}.write{display:grid;grid-template-columns:1fr 1fr;gap:4mm;break-inside:avoid}\
.write div,.signs div{border:1px solid #999;padding:1.5mm 2.5mm;min-height:16mm;font-size:9.5pt;color:#444}.write .wide{grid-column:1/-1;min-height:28mm}.signs{display:grid;grid-template-columns:repeat(3,1fr);gap:4mm;break-inside:avoid}.signs div{min-height:26mm}\
@media print{body{margin:0;padding:0;max-width:none}.hint{display:none}}";

/// The page is opened outside the app, so it carries everything it needs and nothing runs in it.
pub fn print(app: &App, args: &Value) -> Rpc {
    let j = app.call("job.get", &json!({ "id": args["id"] }))?;
    let w = Words::load(app, &app.env().lang)?;
    let (d, c) = (&j["definition_data"], &j["component_data"]);
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let due = [j["due"].as_str().map(String::from), j["due_hours"].is_number().then(|| w.hours(&j["due_hours"]))];
    let who = if d["by"] == "vendor" { Some(s(&j, "vendor")).filter(|v| !v.is_empty()).unwrap_or_else(|| w.t("def.by_vendor")) } else { w.rank(&j["rank"]).text() };
    let facts = [
        ("col.vessel", s(&j, "vessel_name")),
        ("col.part", part(&j).text()),
        ("change.location", s(c, "location")),
        ("col.class_code", s(c, "class_code")),
        ("change.maker", s(c, "maker")),
        ("change.serial", s(c, "serial")),
        ("col.due", due.into_iter().flatten().collect::<Vec<_>>().join(", ")),
        ("change.minutes", w.minutes(d["minutes"].as_i64().unwrap_or(0))),
        ("col.rank", who),
        ("def.staff", d["staff"].as_i64().map(|n| n.to_string()).unwrap_or_default()),
        ("def.when", w.word("def.when_", &d["timing"]).text()),
        ("col.flags", w.flags(&j["flags"]).text()),
        ("col.code", s(d, "code")),
        ("col.last", s(&j, "last_on")),
    ];
    let section = |key: &str, body: String| if body.is_empty() { body } else { format!("<h2>{}</h2>{body}", escape(&w.t(key))) };
    let facts: String = facts.iter().filter(|f| !f.1.is_empty()).map(|(key, v)| format!("<div><dt>{}</dt><dd>{}</dd></div>", escape(&w.t(key)), escape(v))).collect();
    let needs: String = list(&d["parts"]).iter().map(|p| format!("<tr><td>{}</td><td>{} {}</td></tr>", escape(&s(p, "name")), escape(&p["n"].to_string()), escape(&s(p, "unit")))).collect();
    let needs = if needs.is_empty() { needs } else { format!("<table><tr><th>{}</th><th>{}</th></tr>{needs}</table>", escape(&w.t("def.need_name")), escape(&w.t("def.need_n"))) };
    let checks: String = list(&d["checklist"]).iter().filter_map(Value::as_str).map(|l| format!("<li><span class=\"box\"></span><span>{}</span></li>", escape(l))).collect();
    let files: String = list(&j["files_list"]).iter().map(|f| format!("<li>{}</li>", escape(&s(f, "name")))).collect();
    let ul = |items: String| if items.is_empty() { items } else { format!("<ul>{items}</ul>") };
    let about = Some(s(d, "description")).filter(|t| !t.is_empty()).map(|t| format!("<p class=\"text\">{}</p>", escape(&t))).unwrap_or_default();
    let blank = |key: &str, class: &str| format!("<div{class}>{}</div>", escape(&w.t(key)));
    let hours = if j["needs_hours"] == true { blank("col.done_hours", "") } else { String::new() };
    let title = escape(&s(&j, "name"));
    let made = w.with("print.made", &[("on", app.today().to_string())]);
    let page = format!(
        "<!doctype html><html lang=\"{}\"><head><meta charset=\"utf-8\"><title>{title}</title><style>{STYLE}</style></head><body><p class=\"hint\">{}</p><div class=\"top\"><span>{}</span><span>{}</span></div><h1>{title}</h1><dl>{facts}</dl>{}{}{}{}\
         <h2>{}</h2><div class=\"write\">{}{hours}{}</div><h2>{}</h2><div class=\"signs\">{}{}{}</div></body></html>",
        w.e.lang,
        escape(&w.t("print.hint")),
        escape(&w.t("print.title")),
        escape(&made),
        section("def.description", about),
        section("def.parts", needs),
        section("def.checklist", ul(checks)),
        section("print.files", ul(files)),
        escape(&w.t("print.result")),
        blank("print.done_on", ""),
        blank("col.memo", " class=\"wide\""),
        escape(&w.t("print.signs")),
        blank("print.sign_done", ""),
        blank("print.sign_check", ""),
        blank("print.sign_office", ""),
    );
    let (file, full) = place(app, &format!("{} {} {}.html", s(&j, "vessel_name"), s(&j, "name"), app.today()))?;
    fs::write(full, page).map_err(broken)?;
    Ok(json!({ "file": file }))
}
