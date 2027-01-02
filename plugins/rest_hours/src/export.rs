//! Files for the person to keep, written to the plugin's own folder: the app then puts them in the downloads.
use crate::app::{App, Env, batch};
use crate::cause;
use crate::rpc::{Rpc, s, user};
use crate::text::Texts;
use crate::time::{self, CELLS, Day, clock};
use crate::view;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;

const FOLDER: &str = "tmp/export";
const KEPT: Duration = Duration::from_secs(3600);
const WORDS_TOP: usize = 4000;

// ---------- words ----------

/// `#able_seaman` in a language. Any other rank is as it was typed.
pub fn rank_name(texts: &Texts, lang: &str, rank: &str) -> String {
    rank.strip_prefix('#').map_or(rank.to_string(), |id| texts.t(lang, &format!("rank.{id}"), &[]))
}

pub fn date_words(lang: &str, d: Day) -> String {
    let (y, m, day) = time::ymd(d);
    match lang {
        "ko" => format!("{y}년 {m}월 {day}일"),
        "ja" => format!("{y}年{m}月{day}日"),
        "zh-Hans" => format!("{y}年{m}月{day}日"),
        _ => time::text(d),
    }
}

/// 08:00-12:00. Past midnight the end is the time of the next day.
pub fn span_text((from, to): (i32, i32)) -> String {
    format!("{}-{}", clock(from), clock(to))
}

fn spans(v: &Value) -> Vec<String> {
    crate::store::spans_of(v).into_iter().map(span_text).collect()
}

/// Hours with a point in any language: 34 → 8.5.
fn hours(q: i64) -> String {
    format!("{}", q as f64 / 4.0)
}

fn rule_name(env: &Env, rule: &Value) -> String {
    rule["key"].as_str().map_or(rule["name"].as_str().unwrap_or_default().to_string(), |k| env.texts.t(&env.lang, &format!("rule.name.{k}"), &[]))
}

struct Say<'a>(&'a Env);

impl Say<'_> {
    fn t(&self, key: &str) -> String {
        self.0.texts.t(&self.0.lang, key, &[])
    }

    fn cause(&self, cause: &Value, k: &str) -> String {
        cause[k].as_str().map_or(String::new(), |id| self.t(&format!("{k}.{id}")))
    }
}

// ---------- files ----------

/// Typed by a person: a spreadsheet must not take it for a formula.
fn typed(s: &str) -> String {
    if s.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{s}") } else { s.into() }
}

fn csv(rows: &[Vec<String>]) -> String {
    let cell = |s: &String| if s.contains(['"', ',', ';', '\t', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.clone() };
    let lines = rows.iter().map(|r| r.iter().map(|s| cell(&typed(s))).collect::<Vec<_>>().join(",") + "\r\n");
    // The mark makes spreadsheets read it as UTF-8.
    format!("\u{feff}{}", lines.collect::<String>())
}

fn file_name(name: &str) -> String {
    let safe: String = name.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c }).collect();
    safe.trim().trim_start_matches('.').chars().take(120).collect()
}

/// The folder the files of an answer are named from.
pub fn folder(app: &App) -> PathBuf {
    app.env().db.parent().map(Path::to_path_buf).unwrap_or_default()
}

fn sweep(dir: &Path) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let old = e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|age| age > KEPT));
        if old {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

fn write(app: &App, name: &str, ext: &str, text: &str) -> Rpc {
    let (root, name) = (folder(app), format!("{}.{ext}", file_name(name)));
    sweep(&root.join(FOLDER));
    let file = format!("{FOLDER}/{}/{name}", batch());
    let path = root.join(&file);
    let made = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&path, text));
    made.map_err(|e| {
        eprintln!("file: {e}");
        user("error.storage")
    })?;
    Ok(json!({ "files": [file], "names": [name] }))
}

// ---------- the record of a month ----------

pub fn record(app: &App, args: &Value) -> Rpc {
    let env = app.env();
    let r = view::record(app, &app.db()?, args)?;
    let month = r["rows"][0]["date"].as_str().map_or(String::new(), |d| d[..7].to_string());
    let name = format!("{}_{}_{month}", Say(&env).t("record.file"), r["crew"]["name"].as_str().unwrap_or_default());
    if s(args, "kind") == "csv" { write(app, &name, "csv", &csv(&record_rows(&env, &r))) } else { write(app, &name, "html", &paper(&env, &r, &month)) }
}

fn rule_of<'a>(r: &'a Value, date: &str) -> &'a Value {
    let list = r["rules"].as_array().map_or(&[][..], Vec::as_slice);
    list.iter().rfind(|x| x["from"].as_str().is_some_and(|from| from <= date)).or(list.first()).map_or(&Value::Null, |x| &x["rule"])
}

/// Which of the two lowest rests broke the rule: the week only when its own limit did.
fn marks(r: &Value, row: &Value) -> (bool, bool) {
    if row["bad"] != true {
        return (false, false);
    }
    let rule = rule_of(r, row["date"].as_str().unwrap_or_default());
    let under = |min: &str, all: i32, limit: &str| {
        let (Some(min), Some(limit)) = (row[min].as_i64(), rule[limit].as_i64()) else { return false };
        if rule["basis"] == "work" { all as i64 - min > limit } else { min < limit }
    };
    let week = under("min7", 7 * CELLS, "week");
    (!week || under("min24", CELLS, "day"), week)
}

fn record_rows(env: &Env, r: &Value) -> Vec<Vec<String>> {
    let say = Say(env);
    let head = ["file.date", "file.crew", "file.rank", "file.work", "file.rest", "record.col_24", "record.col_7", "file.bad_time", "file.activity", "file.action", "file.remark", "file.note", "file.rule"];
    let mut out = vec![head.iter().map(|k| say.t(k)).collect::<Vec<_>>()];
    let (name, rank) = (r["crew"]["name"].as_str().unwrap_or_default().to_string(), rank_name(&env.texts, &env.lang, r["crew"]["rank"].as_str().unwrap_or_default()));
    for x in r["rows"].as_array().into_iter().flatten() {
        let date = x["date"].as_str().unwrap_or_default();
        let mut row = vec![date.to_string(), name.clone(), rank.clone()];
        if x["off"] == true || x["future"] == true {
            row.resize(head.len(), String::new());
        } else {
            let q = |k: &str| hours(x[k].as_i64().unwrap_or(0));
            let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
            let cause = &x["cause"];
            row.extend([spans(&x["spans"]).join(" "), q("rest"), q("min24"), q("min7"), spans(&x["red"]).join(" "), say.cause(cause, "activity"), say.cause(cause, "action"), text(&cause["remark"]), text(&x["note"]), rule_name(env, rule_of(r, date))]);
        }
        out.push(row);
    }
    out
}

fn safe(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

const STYLE: &str = "@page{size:A4 landscape;margin:7mm}*{box-sizing:border-box}html{-webkit-print-color-adjust:exact;print-color-adjust:exact}\
body{margin:0;background:#e9ebee;color:#16191d;font:7.5pt/1.25 'Apple SD Gothic Neo','Malgun Gothic','Noto Sans KR','Noto Sans CJK KR','Hiragino Sans','Yu Gothic','Microsoft YaHei',system-ui,sans-serif}\
section{width:283mm;height:195mm;margin:6mm auto;background:#fff;overflow:hidden;display:flex;flex-direction:column;break-after:page}section:last-of-type{break-after:auto}\
h1{margin:0 0 1mm;font-size:13pt;line-height:1.2;text-align:center}dl{display:grid;grid-template-columns:repeat(4,1fr);margin:0 0 1.5mm;border:1px solid #777;border-width:1px 0 0 1px}dl div{display:flex;border:1px solid #777;border-width:0 1px 1px 0;min-width:0}\
dt{flex:0 0 19mm;padding:.6mm 1mm;background:#eef0f2}dd{margin:0;padding:.6mm 1mm;flex:1;min-width:0;overflow-wrap:anywhere;font-weight:600}\
table{width:100%;border-collapse:collapse;table-layout:fixed}th,td{border:1px solid #777;padding:0 1mm;height:4.45mm;white-space:nowrap;overflow:hidden;font-weight:400;text-align:left}thead th{background:#eef0f2;height:6.5mm;white-space:normal;word-break:keep-all;overflow-wrap:anywhere;font-size:6.5pt;line-height:1.1}\
.h{padding:0!important}.h svg{display:block;width:100%;height:4.3mm}.hn{display:flex;font-size:6pt}.hn span{flex:1;text-align:left;padding-left:.4mm}.n{text-align:right;font-variant-numeric:tabular-nums}.bad{color:#c00;font-weight:700}.r{font-size:6.5pt;text-overflow:ellipsis}\
.off td,.off th{background:repeating-linear-gradient(135deg,#fff 0 1.2mm,#b9bec4 1.2mm 1.5mm)}.off .h{background:none}\
.sum{display:flex;gap:7mm;margin:1.5mm 0 0}.sum span:last-child{margin-left:auto}.sum b{font-size:9pt}.sign{display:flex;gap:12mm;margin:auto 0 0;padding:0 0 1mm}.sign div{flex:1;border-bottom:1px solid #16191d;height:9mm;display:flex;align-items:flex-end;padding:0 0 1mm}\
.more{height:auto;padding:0}.more h2{font-size:11pt;margin:0 0 3mm}.more p{margin:0 0 1.5mm;font-size:9pt;overflow-wrap:anywhere}@media print{body{background:#fff}section{margin:0 auto}}";

/// About how many narrow letters wide.
fn width(s: &str) -> usize {
    s.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum()
}
/// What fits into the column for remarks.
const REMARK: usize = 62;

fn cut(s: &str) -> String {
    let mut n = 0;
    let kept: String = s
        .chars()
        .take_while(|c| {
            n += if c.is_ascii() { 1 } else { 2 };
            n < REMARK
        })
        .collect();
    kept.trim_end().to_string() + "…"
}

/// Drawn, so that a printer that leaves out backgrounds still prints the hours.
fn bar(x: &Value, off: bool, blank: bool) -> String {
    let rect = |(a, b): (i32, i32), fill: &str| format!("<rect x=\"{a}\" y=\"1\" width=\"{}\" height=\"8\" fill=\"{fill}\"/>", b - a);
    let mut inner = String::new();
    if off {
        inner = (-10..96).step_by(3).map(|i| format!("<path d=\"M{i} 10L{} 0\" stroke=\"#9aa1a8\" stroke-width=\".5\"/>", i + 5)).collect();
    } else if !blank {
        inner.extend(crate::store::spans_of(&x["spans"]).into_iter().map(|s| rect(s, "#39424c")));
    }
    let lines: String = if off { String::new() } else { (1..24).map(|h| format!("<path d=\"M{0} 0V10\" stroke=\"#9aa1a8\" stroke-width=\"{1}\" vector-effect=\"non-scaling-stroke\"/>", h * 4, if h % 6 == 0 { "1" } else { ".5" })).collect() };
    let label = if off || blank { String::new() } else { spans(&x["spans"]).join(", ") };
    format!("<svg viewBox=\"0 0 96 10\" preserveAspectRatio=\"none\" role=\"img\" aria-label=\"{}\">{inner}{lines}</svg>", safe(&label))
}

fn paper(env: &Env, r: &Value, month: &str) -> String {
    let say = Say(env);
    let t = |k: &str| safe(&say.t(&format!("record.{k}")));
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let rules = r["rules"].as_array().cloned().unwrap_or_default();
    let rule = match &rules[..] {
        [one] => rule_name(env, &one["rule"]),
        many => many.iter().map(|x| env.texts.t(&env.lang, "record.rule_from", &[("date", text(&x["from"])), ("name", rule_name(env, &x["rule"]))])).collect::<Vec<_>>().join(", "),
    };
    let facts = [
        ("ship", text(&r["ship"]["name"])),
        ("imo", text(&r["ship"]["imo"])),
        ("flag", text(&r["ship"]["flag"])),
        ("month", month.to_string()),
        ("seafarer", text(&r["crew"]["name"])),
        ("rank", rank_name(&env.texts, &env.lang, r["crew"]["rank"].as_str().unwrap_or_default())),
        ("watch", say.t(if r["watch"] == true { "common.yes" } else { "common.no" })),
        ("rule", rule),
    ];
    let facts: String = facts.iter().map(|(k, v)| format!("<div><dt>{}</dt><dd>{}</dd></div>", t(k), safe(if v.is_empty() { "-" } else { v }))).collect();
    let mut long = vec![];
    let mut rows = String::new();
    for x in r["rows"].as_array().into_iter().flatten() {
        let (off, future) = (x["off"] == true, x["future"] == true);
        let date = text(&x["date"]);
        let (day, week) = if future { (false, false) } else { marks(r, x) };
        let q = |k: &str, bad: bool| {
            let shown = if off || future { String::new() } else { hours(x[k].as_i64().unwrap_or(0)) + if bad { "*" } else { "" } };
            format!("<td class=\"n{}\">{shown}</td>", if bad { " bad" } else { "" })
        };
        let words: Vec<String> = [text(&x["note"]), say.cause(&x["cause"], "activity"), say.cause(&x["cause"], "action"), text(&x["cause"]["remark"])].into_iter().filter(|w| !w.is_empty() && !future && !off).collect();
        let mut remark = words.join(", ");
        if width(&remark) > REMARK {
            long.push((date.clone(), remark.clone()));
            remark = cut(&remark);
        }
        let class = if off { " class=\"off\"" } else { "" };
        rows += &format!("<tr{class}><th scope=\"row\">{}</th><td class=\"h\">{}</td>{}<td class=\"r\">{}</td>{}{}</tr>", safe(&date), bar(x, off, future), q("rest", false), safe(&remark), q("min24", day), q("min7", week));
    }
    let names: String = (0..24).map(|h| format!("<span>{h}</span>")).collect();
    let total = |k: &str, v: String| format!("<span>{} <b>{}</b></span>", t(k), safe(&v));
    let sums = [("total_work", "work"), ("total_rest", "rest")].map(|(k, v)| total(k, view::long(&env.texts, &env.lang, r[v].as_i64().unwrap_or(0) as i32))).concat() + &total("bad_days", r["bad_days"].to_string());
    let more = if long.is_empty() {
        String::new()
    } else {
        let lines: String = long.iter().map(|(d, w)| format!("<p><b>{}</b> {}</p>", safe(d), safe(w))).collect();
        format!("<section class=\"more\"><h2>{}</h2>{lines}</section>", t("col_remark"))
    };
    format!(
        "<!doctype html><html lang=\"{}\"><head><meta charset=\"utf-8\"><title>{} {}</title><style>{STYLE}</style></head><body><section><h1>{}</h1><dl>{facts}</dl>\
<table><colgroup><col style=\"width:18mm\"><col><col style=\"width:13mm\"><col style=\"width:68mm\"><col style=\"width:17mm\"><col style=\"width:17mm\"></colgroup>\
<thead><tr><th>{}</th><th class=\"h\"><div class=\"hn\">{names}</div></th><th>{}</th><th>{}</th><th>{}</th><th>{}</th></tr></thead><tbody>{rows}</tbody></table>\
<div class=\"sum\">{sums}<span>{}</span></div><div class=\"sign\"><div>{}</div><div>{}</div></div></section>{more}</body></html>\n",
        safe(&env.lang),
        t("title"),
        safe(month),
        t("title"),
        t("col_date"),
        t("col_rest"),
        t("col_remark"),
        t("col_24"),
        t("col_7"),
        t("mark"),
        t("sign_crew"),
        t("sign_master"),
    )
}

// ---------- the days that broke a rule ----------

pub fn violations(app: &App, args: &Value) -> Rpc {
    let (env, c) = (app.env(), app.db()?);
    let (from, to) = view::range(args)?;
    let v = view::violations(app, &c, args)?;
    let rules = view::rules(&c)?;
    let say = Say(&env);
    let mut out = vec![["date", "crew", "rank", "work", "rest", "issues", "bad_time", "activity", "action", "remark", "note", "rule"].iter().map(|k| say.t(&format!("file.{k}"))).collect::<Vec<_>>()];
    let mut detail: Vec<&Value> = v["detail"].as_array().into_iter().flatten().filter(|r| r["future"] != true).collect();
    detail.sort_by_key(|r| cause::day_of(r));
    for r in detail {
        let (day, text) = (&r["day"], |v: &Value| v.as_str().unwrap_or_default().to_string());
        let issues = day["issues"].as_array().into_iter().flatten().filter(|i| i["level"] == "red");
        let issues: Vec<String> = issues.map(|i| format!("{} {}", span_text((i["from"].as_i64().unwrap_or(0) as i32, i["to"].as_i64().unwrap_or(0) as i32)), cause::issue_words(&env.texts, &env.lang, i))).collect();
        let rule = rules["rules"].as_array().into_iter().flatten().find(|x| x["id"] == day["rule_id"]).map_or(String::new(), |x| rule_name(&env, x));
        let why = &day["cause"];
        out.push(vec![
            text(&day["date"]),
            text(&r["name"]),
            rank_name(&env.texts, &env.lang, r["rank"].as_str().unwrap_or_default()),
            spans(&day["spans"]).join(" "),
            hours(day["rest"].as_i64().unwrap_or(0)),
            issues.join(" / "),
            hours(day["red_q"].as_i64().unwrap_or(0)),
            say.cause(why, "activity"),
            say.cause(why, "action"),
            text(&why["remark"]),
            text(&day["note"]),
            rule,
        ]);
    }
    let words: String = s(args, "text").chars().take(WORDS_TOP).collect();
    if !words.is_empty() {
        out.extend([vec![], vec![say.t("file.explain"), words]]);
    }
    let name = format!("{}_{}_{}", say.t("issues.file"), time::text(from), time::text(to));
    write(app, &name, "csv", &csv(&out))
}
