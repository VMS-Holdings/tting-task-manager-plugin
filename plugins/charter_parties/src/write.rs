//! Words for others: a notice to send, and what operations have to know. The model writes; code holds every ship, port, day and number
//! against the charter, and has words of its own when the model does not answer or says something else.
use crate::ask::{self, strict};
use crate::doc::{self, find, text};
use crate::report::Words;
use crate::store::{self, Rec};
use crate::{clock, paper, period, view};
use chrono::Datelike;
use plugin_kit::App;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::serde_json::{Value, json};
use std::collections::HashSet;

const MONTHS: [&str; 12] = ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"];
const NOTICE: &str = "Write a short notice mail in shipping style in the language `lang`: who it is to, a subject line, one or two sentences, and a closing without a name.
Use ship, port, date and time exactly as they stand in the input. Say nothing that is not in the input. When a value is empty, leave it out. English mails are in capitals. Plain text, no Markdown.";
const HANDOVER: &str = "`facts` are the terms of a ship charter. Write what the operations team needs, in the language `lang`, as short plain lines: delivery and redelivery, dates, notices, speed and fuel, ports and laytime, and warnings from the note such as cargo that is not allowed.
Leave out money. Copy names, numbers and dates exactly. Say nothing that is not in the facts. 없는 내용이나 뺀 내용은 적지 않는다. Plain text, no Markdown.";

pub fn write(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let r = store::need(&c, args["id"].as_i64().unwrap_or(0))?;
    let around = view::around(&c, &r)?;
    let settings = store::settings(&c)?;
    drop(c);
    if args["what"] == "handover" { handover(app, args, &r, &settings, &around) } else { notice(app, args, &r) }
}

fn squeeze(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").to_uppercase()
}

/// Every run of digits, without the zeros in front.
fn digits(s: &str) -> HashSet<String> {
    let runs = s.split(|c: char| !c.is_ascii_digit()).filter(|r| !r.is_empty());
    runs.map(|r| r.trim_start_matches('0').to_string()).collect()
}

/// Mails and fields show marks such as `**` as they are, so they go.
fn plain(text: &str) -> String {
    let line = |l: &str| {
        let l = l.replace("**", "").replace("__", "");
        let head = l.trim_start_matches('#');
        let l = if head.len() < l.len() && head.starts_with(' ') { head.trim_start().to_string() } else { l };
        l.strip_prefix("* ").map(|r| format!("- {r}")).unwrap_or(l)
    };
    text.trim().lines().map(line).collect::<Vec<_>>().join("\n")
}

/// The words of the model, when they are there and hold no number of its own.
fn answer(app: &App, system: &str, input: &Value) -> Option<String> {
    let a = ask::text(app, system, input, &strict(json!({ "text": { "type": "string" } })))?;
    let words = plain(a["text"].as_str()?);
    let known = digits(&input.to_string());
    (!words.is_empty() && words.chars().count() <= doc::NOTE && digits(&words).is_subset(&known)).then_some(words)
}

/// What a notice says, as it stands in the mail.
struct Said {
    to: String,
    ship: String,
    /// Empty when the notice counts no days.
    days: String,
    back: bool,
    port: String,
    date: String,
    time: String,
}

fn said(r: &Rec, id: &str, lang: &str) -> Out<Said> {
    if r.kind != "tc" {
        return Err(user("error.failed"));
    }
    let row = find(&r.doc, "notices", id).ok_or_else(|| user("error.row_gone"))?;
    let back = row["at"] != "delivery";
    let span = period::span(&r.doc);
    let which = if back { "redelivery" } else { "delivery" };
    let acted = text(&r.doc["follow"], which) == "act";
    let at = match (back, acted) {
        (false, true) => span.start,
        (false, false) => clock::at(&r.doc["delivery"]["est"]).or(span.start),
        (true, true) => span.end,
        (true, false) => span.est.or(span.end),
    };
    let day = |m: i64| {
        let d = clock::day_of(m);
        if lang == "en" { format!("{} {} {}", d.day(), MONTHS[d.month0() as usize], d.year()) } else { clock::show_day(d) }
    };
    Ok(Said {
        to: text(&r.doc, "party").into(),
        ship: text(&r.doc, "vessel").into(),
        days: row["days"].as_i64().filter(|n| *n > 0).map(|n| n.to_string()).unwrap_or_default(),
        back,
        port: text(&r.doc[which], "port").into(),
        date: at.map(day).unwrap_or_default(),
        time: at.map(|m| format!("{} GMT", clock::show_time(m))).unwrap_or_default(),
    })
}

impl Said {
    /// The English of ship mails is the same whatever the language of the app, so it is not among its texts.
    fn english(&self) -> String {
        let up = |s: &str| s.to_uppercase();
        let what = if self.back { "REDELIVERY" } else { "DELIVERY" };
        let days = if self.days.is_empty() { String::new() } else { format!("{} DAYS ", self.days) };
        let port = if self.port.is_empty() { String::new() } else { format!(" AT {}", up(&self.port)) };
        let when = if self.date.is_empty() { " ON A DATE TO BE ADVISED".to_string() } else { format!(" ON {} AT {}", self.date, self.time) };
        format!("TO: {}\n\nRE: MV {ship} - {days}{what} NOTICE\n\nPLEASE BE ADVISED THAT MV {ship} IS EXPECTED TO BE {}{port}{when}.\n\nBEST REGARDS", up(&self.to), if self.back { "REDELIVERED" } else { "DELIVERED" }, ship = up(&self.ship))
    }

    fn fixed(&self, app: &App, lang: &str) -> String {
        if lang == "en" {
            return self.english();
        }
        let env = app.env();
        let t = |key: &str, vars: &[(&str, String)]| env.texts.t(lang, key, vars);
        let which = if self.back { "redelivery" } else { "delivery" };
        let name = t(&format!("notice_name.{which}{}", if self.days.is_empty() { "_day" } else { "" }), &[("days", self.days.clone())]);
        let mut out = vec![t("letter.to", &[("name", self.to.clone())]), format!("MV {} - {name}", self.ship), t(&format!("letter.{which}"), &[("vessel", format!("MV {}", self.ship))])];
        for (key, v) in [("letter.port", self.port.clone()), ("letter.when", format!("{} {}", self.date, self.time).trim().to_string())] {
            out.push(if v.is_empty() { t("letter.open", &[]) } else { t(key, &[("v", v)]) });
        }
        out.push(t("letter.end", &[]));
        out.join("\n\n")
    }

    /// Whether a text names this ship, port, day and hour.
    fn holds(&self, words: &str) -> bool {
        let words = squeeze(words);
        let other = MONTHS.iter().any(|m| !self.date.contains(m) && words.split(|c: char| !c.is_alphanumeric()).any(|w| w == *m));
        [&self.ship, &self.port, &self.date, &self.time, &self.days].into_iter().all(|v| words.contains(&squeeze(v))) && !other
    }
}

fn notice(app: &App, args: &Value, r: &Rec) -> Rpc {
    let lang = paper::lang(args);
    let x = said(r, &s(args, "notice"), lang)?;
    let input = json!({ "to": x.to, "ship": x.ship, "notice": if x.back { "redelivery" } else { "delivery" }, "days": x.days, "port": x.port, "date": x.date, "time": x.time, "lang": lang });
    let model = answer(app, NOTICE, &input).filter(|words| x.holds(words));
    Ok(json!({ "by": if model.is_some() { "model" } else { "rules" }, "text": model.unwrap_or_else(|| x.fixed(app, lang)) }))
}

/// Leaves out what the model says about its input, such as what is not in it. `noted`: a sentence without a value may be a warning
/// from the note in other words, so it stays.
fn told_only(answer: &str, facts: &str, noted: bool) -> String {
    let words = |s: &str| s.split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() > 1).map(str::to_lowercase).collect::<Vec<_>>();
    // What stands behind the names of the fields.
    let values: HashSet<String> = facts.lines().filter_map(|l| l.split_once(": ").or_else(|| l.split_once(" · "))).flat_map(|(_, v)| words(v)).collect();
    let remark = |l: &str| {
        let own = l.split(|c: char| !c.is_ascii_alphabetic()).any(|w| w.eq_ignore_ascii_case("facts"));
        let sentence = l.trim_end().ends_with(['.', '。']);
        own || (sentence && !noted && !l.chars().any(|c| c.is_ascii_digit()) && !words(l).iter().any(|w| values.contains(w)))
    };
    let mut out: Vec<String> = vec![];
    for part in answer.split("\n\n") {
        let kept: Vec<&str> = part.lines().filter(|l| !remark(l)).collect();
        // A heading with nothing left under it goes too.
        if !kept.is_empty() && (kept.len() == part.lines().count() || kept.len() > 1) {
            out.push(kept.join("\n"));
        }
    }
    out.join("\n\n").trim().to_string()
}

fn handover(app: &App, args: &Value, r: &Rec, settings: &Value, around: &view::Around) -> Rpc {
    let env = app.env();
    // It stays inside the company, so without a choice it is in the language of the app.
    let lang = if s(args, "lang").is_empty() { env.lang.clone() } else { paper::lang(args).to_string() };
    let words = Words { texts: &env.texts, lang: &lang };
    // Amounts never reach the model: what it is not given it cannot repeat.
    let money = ["report.del_price", "report.red_price", "report.rate", "f.dem_load_dem", "f.dem_load_des", "f.dem_dis_dem", "f.dem_dis_des", "f.pay_terms", "f.invoice_pct", "f.balance_pct"].map(|k| words.t(k));
    let who = words.t("report.who");
    let mut lines = vec![];
    for p in words.parts(r, settings, around, false).into_iter().filter(|p| p.ops) {
        if !lines.is_empty() {
            lines.push(String::new());
        }
        lines.push(format!("[{}]", p.title));
        lines.extend(p.pairs.iter().filter(|(k, _)| !money.contains(k)).map(|(k, v)| if k.is_empty() { v.clone() } else { format!("{k}: {v}") }));
        for (heads, row) in p.table.iter().flat_map(|t| t.1.iter().map(|r| (&t.0, r))) {
            let cells = heads.iter().zip(row).enumerate().filter(|(_, ((head, _), c))| !c.is_empty() && !money.contains(head));
            lines.push(format!("- {}", cells.map(|(i, ((head, _), c))| if i == 0 || *head == who { c.clone() } else { format!("{head} {c}") }).collect::<Vec<_>>().join(" · ")));
        }
    }
    let fixed: String = lines.join("\n").chars().take(doc::NOTE).collect();
    let noted = !text(&r.doc, "note").trim().is_empty();
    let model = answer(app, HANDOVER, &json!({ "facts": fixed, "lang": lang })).map(|a| told_only(&a, &fixed, noted)).filter(|a| !a.is_empty());
    Ok(json!({ "by": if model.is_some() { "model" } else { "rules" }, "text": model.unwrap_or(fixed) }))
}
