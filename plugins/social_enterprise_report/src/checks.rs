//! What is still to be looked at. `blank`: something that must be there is not. `fix`: a limit is not met or two values do not fit.
//! `look`: a person decides. It never says that a report is right: the office may see it differently.
use crate::calc::{Calc, reaches, staff_out, tenths, weak};
use crate::catalog::{self, FIELDS, MUST_DOCS, PARTNER_SUMS, SECTIONS};
use crate::day;
use crate::evidence::comma;
use crate::store::{Book, Line};
use chrono::Datelike;
use plugin_kit::rpc::Out;
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::db;
use plugin_kit::text::Texts;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

const DOC_MB: i64 = 10;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Level {
    Blank,
    Fix,
    Look,
}
impl Level {
    pub fn name(self) -> &'static str {
        match self {
            Level::Blank => "blank",
            Level::Fix => "fix",
            Level::Look => "look",
        }
    }
}
use Level::*;

pub struct Check {
    /// Unlike any other in the report. What a person passed is remembered by it.
    pub key: String,
    /// The texts: `checks.<id>` and `checks.<id>_why`.
    pub id: &'static str,
    pub section: &'static str,
    pub level: Level,
    /// `field` names a field by its key, `doc` a document, `group` and `kind` a code. Everything else is a number or a text of the person's.
    pub vars: Map<String, Value>,
    /// Where it is corrected: a field, or a line.
    pub field: Option<String>,
    pub line: Option<i64>,
    /// What shows how it was calculated.
    pub evidence: Option<String>,
    /// The question it is answered by: a field `ask.*`.
    pub ask: Option<&'static str>,
    pub passed: bool,
    /// What the person wrote when it was passed.
    pub memo: String,
    /// More that a person looked at when they passed it. Never shown: it can be a birthday.
    about: String,
}
impl Check {
    fn new(id: &'static str, section: &'static str, level: Level) -> Self {
        Check { key: id.into(), id, section, level, vars: Map::new(), field: None, line: None, evidence: None, ask: None, passed: false, memo: String::new(), about: String::new() }
    }
    fn var(mut self, k: &str, v: impl Into<Value>) -> Self {
        self.vars.insert(k.into(), v.into());
        self
    }
    /// `sub` tells apart checks of the same rule.
    fn sub(mut self, sub: impl std::fmt::Display) -> Self {
        self.key = format!("{}:{sub}", self.id);
        self
    }
    fn field(mut self, f: &str) -> Self {
        self.field = Some(f.into());
        self
    }
    fn line(mut self, l: &Line) -> Self {
        self.line = Some(l.id);
        self.sub(l.id)
    }
    fn by(mut self, evidence: impl Into<String>) -> Self {
        self.evidence = Some(evidence.into());
        self
    }
    /// With these values of the line changed, what was passed is looked at again.
    fn about(mut self, l: &Line, keys: &[&str]) -> Self {
        self.about = keys.iter().map(|k| l.data[*k].to_string()).collect::<Vec<_>>().join(" ");
        self
    }
    fn stamp(&self) -> String {
        let mut h = DefaultHasher::new();
        (Value::Object(self.vars.clone()).to_string(), &self.about).hash(&mut h);
        format!("{:x}", h.finish())
    }
    pub fn json(&self) -> Value {
        json!({ "key": self.key, "id": self.id, "section": self.section, "level": self.level.name(), "vars": self.vars, "field": self.field, "line": self.line, "evidence": self.evidence, "ask": self.ask, "passed": self.passed, "memo": self.memo })
    }
}

/// The title and the reason of a check in one language.
pub fn said(texts: &Texts, lang: &str, k: &Check) -> (String, String) {
    let vars: Vec<(&str, String)> = k
        .vars
        .iter()
        .map(|(name, v)| {
            let text = match (name.as_str(), v) {
                ("field", Value::String(f)) => texts.t(lang, &format!("f.{f}"), &[]),
                ("kind", Value::String(c)) => texts.t(lang, &format!("code.{c}"), &[]),
                ("date" | "due" | "told", Value::String(d)) => day::said(d, lang),
                (_, Value::String(s)) => s.clone(),
                (_, v) => v.as_i64().map_or_else(String::new, comma),
            };
            (name.as_str(), text)
        })
        .collect();
    (texts.t(lang, &format!("checks.{}", k.id), &vars), texts.t(lang, &format!("checks.{}_why", k.id), &vars))
}

/// Whether the kind of certificate has the section: `must`, `may` or `off`.
pub fn use_of(b: &Book, section: &str) -> &'static str {
    let t = b.s("company.cert_type");
    match section {
        "services" => match t {
            "service" | "mixed" => "must",
            "local_a" if b.s("company.local_basis") == "service" => "must",
            _ => "may",
        },
        "local" if t.starts_with("local_") => "must",
        "other" if t == "other" => "must",
        "local" | "other" => "off",
        "support" | "partners" => "may",
        _ => "must",
    }
}

/// `need`: must, case, change or free. `on`: it is needed for this report. `why`: the text that says so, with a day.
pub fn docs(b: &Book) -> Vec<Value> {
    let changed = articles(b).into_iter().filter_map(|l| l.date("changed")).max();
    let served = !Calc::new(b).services().is_empty();
    let row = |key: &str| {
        let (need, on, why) = match key {
            "doc.articles" => ("change", changed.is_some(), if changed.is_some() { "docs.why_articles" } else { "" }),
            "doc.branches" => ("case", b.yes("company.has_branches"), if b.yes("company.has_branches") { "docs.why_branches" } else { "" }),
            "doc.service" => ("case", served, if served { "docs.why_service" } else { "" }),
            "doc.etc" => ("free", b.yes("company.is_unit"), if b.yes("company.is_unit") { "docs.why_unit" } else { "" }),
            _ => ("must", true, ""),
        };
        let status = b.s(key);
        json!({ "key": key, "need": need, "on": on, "why": why, "date": changed.map(day::write), "status": if status.is_empty() { "todo" } else { status } })
    };
    ["doc.biz_reg", "doc.statements", "doc.plan", "doc.payroll", "doc.contracts", "doc.minutes", "doc.registry", "doc.articles", "doc.branches", "doc.service", "doc.etc"].map(row).to_vec()
}
/// Changes of the articles in the year of the report.
pub fn articles(b: &Book) -> Vec<&Line> {
    b.of("article").filter(|l| l.date("changed").is_some_and(|d| day::in_year(d, b.year()))).collect()
}

pub struct File {
    pub id: i64,
    pub doc: String,
    pub name: String,
    pub size: i64,
}
pub fn files(c: &Connection, report: i64) -> Out<Vec<File>> {
    Ok(db::all(c, "SELECT id, doc, name, size FROM files WHERE report = ?1 ORDER BY id", [report], |r| Ok(File { id: r.get(0)?, doc: r.get(1)?, name: r.get(2)?, size: r.get(3)? }))?)
}

pub fn run(c: &Connection, b: &Book) -> Out<Vec<Check>> {
    let mut out = by_rules(b);
    let files = files(c, b.report.id)?;
    for f in &files {
        let look = |id| Check::new(id, "documents", Look).sub(f.id).var("name", f.name.clone()).field(&f.doc);
        if f.size > DOC_MB * 1024 * 1024 {
            out.push(look("doc_large").var("mb", DOC_MB));
        }
        if files.iter().any(|o| o.id < f.id && o.name == f.name && o.doc != f.doc) {
            out.push(look("doc_same_name"));
        }
        let end = f.name.rsplit('.').next().unwrap_or_default().to_lowercase();
        if !["pdf", "hwp", "hwpx"].contains(&end.as_str()) {
            out.push(look("doc_kind"));
        }
    }
    for (id, key, kind, quote, said) in db::all(c, "SELECT id, key, kind, quote, said FROM remarks WHERE report = ?1 ORDER BY id", [b.report.id], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?))
    })? {
        let id_of = match kind.as_str() { "missing" => "text_missing", "number" => "text_number", _ => "text_unknown" };
        // What only another kind of certificate asks for stays, and is not shown.
        if use_of(b, catalog::section(&key)) != "off" {
            out.push(Check::new(id_of, "texts", Look).sub(id).var("field", key.clone()).var("quote", quote).var("said", said).field(&key));
        }
    }
    let mut passed: HashMap<String, (String, String)> = db::all(c, "SELECT key, stamp, memo FROM passed WHERE report = ?1", params![b.report.id], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?.into_iter().collect();
    for k in &mut out {
        if let Some((_, memo)) = passed.remove(&k.key).filter(|(s, _)| k.level == Look && *s == k.stamp()) {
            (k.passed, k.memo) = (true, memo);
        }
    }
    Ok(out)
}
/// False when there is nothing to pass under this key.
pub fn pass(c: &Connection, b: &Book, key: &str, memo: &str, on: bool) -> Out<bool> {
    let all = run(c, b)?;
    let Some(k) = all.iter().find(|k| k.key == key && k.level == Look) else { return Ok(false) };
    if on {
        c.execute("INSERT INTO passed (report, key, stamp, memo) VALUES (?1, ?2, ?3, ?4) ON CONFLICT (report, key) DO UPDATE SET stamp = excluded.stamp, memo = excluded.memo", params![b.report.id, key, k.stamp(), memo])?;
    } else {
        c.execute("DELETE FROM passed WHERE report = ?1 AND key = ?2", params![b.report.id, key])?;
    }
    Ok(true)
}

fn ask(out: &mut Vec<Check>, b: &Book, key: &'static str, id: &'static str, section: &'static str) {
    let level = match b.s(key) { "yes" => return, "no" => Fix, _ => Look };
    let mut k = Check::new(id, section, level).field(key).var("answer", b.s(key));
    k.ask = Some(key);
    out.push(k);
}

fn by_rules(b: &Book) -> Vec<Check> {
    let mut out = vec![];
    company(b, &mut out);
    meetings(b, &mut out);
    reinvest(b, &mut out);
    support(b, &mut out);
    finance(b, &mut out);
    staff(b, &mut out);
    services(b, &mut out);
    local(b, &mut out);
    partners(b, &mut out);
    for d in docs(b) {
        if d["on"] == true && d["status"] == "todo" {
            let key = d["key"].as_str().unwrap_or_default();
            out.push(Check::new(if MUST_DOCS.contains(&key) { "doc_must" } else { "doc_case" }, "documents", Blank).sub(key).var("field", key).field(key));
        }
    }
    let profit = Calc::new(b).profit().is_some_and(|p| p > 0);
    if profit && matches!(b.s("company.org_form"), "company" | "limited_union" | "coop" | "farm_company" | "farm_union") && b.s("plan.reinvest").is_empty() {
        out.push(Check::new("plan_reinvest", "plan", Blank).field("plan.reinvest").by("plan.base"));
    }
    for f in FIELDS.iter().filter(|f| matches!(f.kind, catalog::K::Long(_)) && f.key != "plan.memo" && use_of(b, catalog::section(f.key)) != "off") {
        // Drafts leave 「[…]」 and 「(…?)」 where a person has to go on.
        let left = b.s(f.key).lines().map(str::trim).find(|l| l.starts_with('[') && l.trim_end_matches('.').ends_with(']') || l.starts_with('(') && l.ends_with("?)"));
        if let Some(l) = left {
            out.push(Check::new("text_left", "texts", Look).sub(f.key).var("field", f.key).var("quote", l).field(f.key));
        }
    }
    for s in SECTIONS {
        let n = FIELDS.iter().filter(|f| catalog::section(f.key) == s && b.fields.get(f.key).is_some_and(|f| f.origin == "last")).count()
            + b.lines.iter().filter(|l| l.origin == "last" && catalog::section_of_line(&l.kind) == s).count();
        if n > 0 && use_of(b, s) != "off" {
            out.push(Check::new("from_last", s, Look).sub(s).var("n", n));
        }
    }
    out
}

fn missing(out: &mut Vec<Check>, b: &Book, section: &'static str, keys: &[&str]) {
    for key in keys.iter().filter(|k| b.get(k).is_null()) {
        out.push(Check::new("field_blank", section, Blank).sub(key).var("field", *key).field(key));
    }
}

fn company(b: &Book, out: &mut Vec<Check>) {
    let due = day::write(day::due(b.year()));
    let ended = matches!(b.s("company.cert_status"), "returned" | "cancelled") && !b.s("company.cert_end").is_empty() && b.s("company.cert_end") <= due.as_str();
    if b.s("company.cert_date") > day::write(day::base(b.year())).as_str() || b.s("company.cert_status") == "pre" || ended {
        out.push(Check::new("not_asked", "company", Look).var("day", b.s("company.cert_date")).var("status", b.s("company.cert_status")).field("company.cert_status"));
    }
    let must: Vec<&str> = FIELDS.iter().filter(|f| f.must && catalog::section(f.key) == "company").map(|f| f.key).collect();
    missing(out, b, "company", &must);
    if b.get("contact.work_phone").is_null() && b.get("contact.mobile").is_null() {
        out.push(Check::new("contact_phone", "company", Blank).field("contact.work_phone"));
    }
    if b.s("company.cert_type") == "local_a" {
        missing(out, b, "company", &["company.local_basis"]);
    }
    if b.of("owner").next().is_none() {
        out.push(Check::new("no_owner", "company", Blank).field("owner"));
    } else {
        let sum = b.of("owner").filter_map(|l| l.n("share")).sum::<i64>();
        if sum != 10_000 {
            out.push(Check::new("owner_sum", "company", Fix).var("sum", percent(sum)).var("off", percent((10_000 - sum).abs())).field("owner").by("owners.sum"));
        }
    }
    ask(out, b, "ask.cert_same", "ask_cert_same", "company");
    let changed = articles(b);
    if b.s("company.articles_changed") == "yes" && changed.is_empty() {
        out.push(Check::new("no_article", "company", Blank).field("article"));
    }
    if b.s("company.articles_changed") == "yes" {
        for l in changed {
            let Some(due) = l.date("changed").map(day::articles_due) else { continue };
            let told = if l.data["reported"] == true { l.date("reported_on") } else { None };
            let check = |id, level| Check::new(id, "company", level).line(l).var("due", day::write(due)).var("kind", format!("article.{}", l.s("kind"))).field("article");
            match told {
                Some(d) if d > due => out.push(check("article_late", Fix).var("told", day::write(d))),
                Some(_) => {}
                None if l.data["reported"] == true => out.push(check("article_no_day", Blank)),
                None if b.today > due => out.push(check("article_untold", Fix)),
                None => out.push(check("article_soon", Look)),
            }
        }
    }
}
/// Hundredths of a percent as a person writes them.
pub fn percent(hundredths: i64) -> String {
    let (whole, rest) = (hundredths / 100, hundredths % 100);
    match rest {
        0 => whole.to_string(),
        r if r % 10 == 0 => format!("{whole}.{}", r / 10),
        r => format!("{whole}.{r:02}"),
    }
}

fn meetings(b: &Book, out: &mut Vec<Check>) {
    let calc = Calc::new(b);
    let s = "meetings";
    let body = calc.main_body();
    let main: Vec<&Line> = body.map(|m| calc.meetings(m.id)).unwrap_or_default();
    if main.is_empty() {
        out.push(Check::new("no_meeting", s, Blank).field("meeting"));
    }
    for m in b.of("meeting") {
        let n = crate::calc::role_count(m, "ask");
        if n > 0 {
            out.push(Check::new("role_ask", s, Blank).line(m).var("date", m.s("date")).var("n", n).field("meeting"));
        }
    }
    let Some(body) = body else { return };
    if !main.is_empty() {
        let (first, second) = calc.halves(body.id);
        let over = |month: u32| b.today >= if month == 7 { day::ymd(b.year(), 7, 1) } else { day::ymd(b.year() + 1, 1, 1) };
        for (id, n, end) in [("no_first_half", first, 7), ("no_second_half", second, 1)] {
            if n == 0 {
                out.push(Check::new(id, s, if over(end) { Fix } else { Look }).field("meeting").by(format!("meet.{}.count", body.id)));
            }
        }
        if calc.attended(body.id, "worker") == 0 {
            out.push(Check::new("no_worker", s, Fix).field("meeting").by(format!("meet.{}.worker", body.id)));
        }
        if ["user", "local", "other"].iter().all(|r| calc.attended(body.id, r) == 0) {
            out.push(Check::new("no_outside", s, Fix).field("meeting").by(format!("meet.{}.other", body.id)));
        }
        for m in &main {
            let n: i64 = catalog::COUNTED.iter().map(|r| crate::calc::role_count(m, r)).sum();
            if n < 3 {
                out.push(Check::new("few_people", s, Look).line(m).var("date", m.s("date")).var("n", n).field("meeting"));
            }
        }
        ask(out, b, "ask.outside_ok", "ask_outside", s);
        if body.s("kind") == "board" {
            ask(out, b, "ask.registered", "ask_registered", s);
        }
    }
    if matches!(b.s("company.org_form"), "civil_corp" | "civil_union" | "company" | "limited_union") && body.s("kind") != "board" {
        out.push(Check::new("body_not_board", s, Look).var("name", body.s("name")).field("body"));
    }
}

fn reinvest(b: &Book, out: &mut Vec<Check>) {
    let (calc, s) = (Calc::new(b), "reinvest");
    missing(out, b, s, &["profit.prev_net", "profit.prev_reserve", "profit.reserve", "profit.undistributed", "profit.dividend"]);
    let (sum, form) = (calc.reinvested(), b.s("company.org_form"));
    if let (Some(profit), Some(base)) = (calc.prev_profit(), calc.reinvest_base()) {
        let level = match form { "company" | "limited_union" => Some(Fix), "coop" | "farm_company" | "farm_union" => Some(Look), _ => None };
        if let Some(level) = level && profit > 0 && sum < base {
            out.push(Check::new("reinvest_short", s, level).var("short", base - sum).var("base", base).var("sum", sum).field("reinvest").by("reinvest.short"));
        }
        if sum > profit {
            out.push(Check::new("reinvest_over", s, Fix).var("sum", sum).var("profit", profit).field("reinvest").by("reinvest.sum"));
        }
    }
    if let (Some(limit), Some(paid)) = (calc.dividend_limit(), b.n("profit.dividend")) && matches!(form, "company" | "limited_union") && paid > limit {
        out.push(Check::new("dividend_over", s, Fix).var("paid", paid).var("limit", limit).field("profit.dividend").by("dividend.limit"));
    }
    if b.of("reinvest").next().is_some() {
        ask(out, b, "ask.no_bonus", "ask_no_bonus", s);
    }
}

fn support(b: &Book, out: &mut Vec<Check>) {
    let sum = Calc::new(b).support_income();
    if let Some(income) = b.n("finance.other_income") && income != sum {
        out.push(Check::new("support_diff", "support", Look).var("diff", (income - sum).abs()).var("income", income).var("sum", sum).field("support").by("support.diff"));
    }
}

fn finance(b: &Book, out: &mut Vec<Check>) {
    let (calc, s) = (Calc::new(b), "finance");
    let sheet = ["finance.materials", "finance.expenses", "finance.labor"];
    let must: Vec<&str> = FIELDS.iter().filter(|f| f.must && f.key.starts_with("finance.") && !(b.yes("finance.no_sheet") && sheet.contains(&f.key))).map(|f| f.key).collect();
    missing(out, b, s, &must);
    for (id, part, all) in [
        ("public_over", "finance.public_sales", "finance.sales"), ("goods_over", "finance.goods_cogs", "finance.cogs"), ("staff_cost_over", "finance.staff_cost", "finance.sga"),
    ] {
        if let (Some(p), Some(a)) = (b.n(part), b.n(all)) && p > a {
            out.push(Check::new(id, s, Fix).var("part", p).var("all", a).field(part));
        }
    }
    if let (Some(income), Some(labor)) = (calc.income(), calc.labor()) {
        if labor > 0 && !reaches(income, labor, 50) {
            out.push(Check::new("income_low", s, Fix).var("ratio", one(tenths(income, labor))).field("finance.sales").by("finance.ratio"));
        }
        if labor == 0 && !calc.staff().is_empty() {
            out.push(Check::new("labor_none", s, Look).var("n", calc.staff().len()).field("finance.staff_cost").by("finance.labor_all"));
        }
    }
    if b.n("finance.sales").is_some_and(|n| n > 0) && b.n("finance.mixed_support").is_none() {
        // Yes and no are both fine here. With yes the amount is asked for.
        match b.s("ask.mixed") {
            "no" => {}
            "yes" => out.push(Check::new("mixed_amount", s, Blank).field("finance.mixed_support")),
            _ => {
                let mut k = Check::new("ask_mixed", s, Look).field("ask.mixed");
                k.ask = Some("ask.mixed");
                out.push(k);
            }
        }
    }
}
/// Tenths as text with one decimal.
pub fn one(tenths: Option<i64>) -> String {
    tenths.map_or_else(|| "—".into(), |t| format!("{}{}.{}", if t < 0 { "-" } else { "" }, t.abs() / 10, t.abs() % 10))
}

fn staff(b: &Book, out: &mut Vec<Check>) {
    let (calc, s, year) = (Calc::new(b), "staff", b.year());
    let people = calc.staff();
    let kind = b.s("company.cert_type");
    if people.is_empty() {
        out.push(Check::new("no_staff", s, Fix).field("staff").by("staff.all.n"));
    }
    // Who has no day of joining cannot be counted, so they are looked at apart.
    let no_day = b.of("staff").filter(|l| staff_out(l, year) == Some("no_joined")).count();
    for key in ["joined", "birth", "gender", "group", "job", "hours", "wage", "form", "social_job", "other_support"] {
        let n = if key == "joined" { no_day } else { people.iter().filter(|l| l.data[key].is_null()).count() };
        if n > 0 {
            out.push(Check::new("staff_blank", s, Blank).sub(key).var("n", n).var("field", format!("staff.{key}")).field("staff"));
        }
    }
    let (all, weak_n) = (people.len() as i64, calc.staff_of("weak").len() as i64);
    let (local, unknown) = calc.staff_local();
    if all > 0 {
        let need = match kind { "job" => 30, "mixed" => 20, _ => 0 };
        if need > 0 && !reaches(weak_n, all, need) {
            out.push(Check::new("staff_ratio", s, Fix).var("need", need).var("ratio", one(tenths(weak_n, all))).field("staff").by("staff.ratio"));
        }
        if kind == "local_a" && b.s("company.local_basis") == "jobs" && !reaches(local, all, 20) {
            out.push(Check::new("staff_local_ratio", s, Fix).var("need", 20).var("ratio", one(tenths(local, all))).var("unknown", unknown).field("staff").by("staff.local_ratio"));
        }
    }
    let mut seen: HashMap<(&str, &str), i64> = HashMap::new();
    for l in &people {
        let look = |id| Check::new(id, s, Look).line(l).var("name", l.s("name")).field("staff");
        if !l.s("birth").is_empty() && seen.insert((l.s("name"), l.s("birth")), l.id).is_some() {
            out.push(look("staff_twice"));
        }
        if l.n("hours").is_some_and(|h| h > 520) {
            out.push(look("staff_hours").var("hours", one(l.n("hours"))));
        }
        if l.date("joined").is_some_and(|d| d.year() == year && d.month() == 12) && l.s("wage_from") != "contract" {
            out.push(look("staff_new_wage").about(l, &["joined", "wage", "wage_from"]));
        }
        if let Some(birth) = l.date("birth") {
            let age = year - birth.year();
            if age >= 55 && l.s("group") == "none" {
                out.push(look("staff_elder").about(l, &["birth", "group"]));
            }
            if age < 55 && l.s("group") == "elder" {
                out.push(look("staff_not_elder").about(l, &["birth", "group"]));
            }
        }
        if l.s("group") == "low_income" && !weak(l, year) {
            out.push(look("staff_low_income").about(l, &["group_since", "joined"]));
        }
    }
}

fn services(b: &Book, out: &mut Vec<Check>) {
    let (calc, s) = (Calc::new(b), "services");
    let kind = b.s("company.cert_type");
    let must = use_of(b, s) == "must";
    for l in b.of("service").filter(|l| l.s("excluded").is_empty() && (l.s("from").is_empty() || l.data["times"].is_null() || l.data["targets"].as_array().is_none_or(Vec::is_empty) || l.data["targets"].as_array().into_iter().flatten().any(|t| t["n"].is_null()))) {
        out.push(Check::new("service_open", s, Blank).line(l).var("name", l.s("name")).field("service"));
    }
    if calc.services().is_empty() {
        // A line that is not finished has a check of its own.
        if must && b.of("service").all(|l| !l.s("excluded").is_empty()) {
            out.push(Check::new("no_service", s, Blank).field("service"));
        }
        return;
    }
    let (weak, local, all) = calc.served_sums();
    let need = match kind { "service" => 30, "mixed" => 20, _ => 0 };
    if need > 0 && !reaches(weak, all, need) {
        out.push(Check::new("service_ratio", s, Fix).var("need", need).var("ratio", one(tenths(weak, all))).field("service").by("services.ratio"));
    }
    if kind == "local_a" && must && !reaches(local, all, 20) {
        out.push(Check::new("service_local_ratio", s, Fix).var("need", 20).var("ratio", one(tenths(local, all))).field("service").by("services.local_ratio"));
    }
    for l in calc.services() {
        if l.data["confirmed"] != true {
            out.push(Check::new("service_unconfirmed", s, Look).line(l).var("name", l.s("name")).field("service"));
        }
        if [l.date("from"), l.date("to")].into_iter().flatten().any(|d| !day::in_year(d, b.year())) {
            out.push(Check::new("service_outside", s, Look).line(l).var("name", l.s("name")).field("service").about(l, &["from", "to", "targets", "times"]));
        }
    }
}

fn local(b: &Book, out: &mut Vec<Check>) {
    if use_of(b, "local") == "must" {
        missing(out, b, "local", &["local.sido", "local.gugun", "local.text"]);
        if matches!(b.s("company.cert_type"), "local_b" | "local_c") {
            missing(out, b, "local", &["local.basis", "local.total", "local.main"]);
            if let (Some(main), Some(total)) = (b.n("local.main"), b.n("local.total")) {
                if main > total {
                    out.push(Check::new("local_over", "local", Fix).var("main", main).var("total", total).field("local.main").by("local.ratio"));
                } else if total > 0 && !reaches(main, total, 40) {
                    out.push(Check::new("local_ratio", "local", Fix).var("need", 40).var("ratio", one(tenths(main, total))).field("local.main").by("local.ratio"));
                }
            }
        }
    }
    if use_of(b, "other") == "must" {
        missing(out, b, "other", &["other.target", "other.text"]);
    }
}

fn partners(b: &Book, out: &mut Vec<Check>) {
    // "㈜가상", "주식회사 가상" and "가상" are one company.
    let plain = |s: &str| s.replace("주식회사", "").replace("(주)", "").replace('㈜', "").split_whitespace().collect::<String>();
    let given: Vec<String> = b.of("support").map(|l| plain(l.s("what"))).collect();
    for l in b.of("partner").filter(|l| l.n("finance").is_some_and(|n| n > 0)) {
        let name = plain(l.s("name"));
        if !given.iter().any(|g| !name.is_empty() && g.contains(&name)) {
            out.push(Check::new("partner_not_in_support", "partners", Look).line(l).var("name", l.s("name")).var("sum", l.n("finance")).field("partner"));
        }
    }
    let sum = Calc::new(b).partner_sum(PARTNER_SUMS[2]);
    if let Some(sales) = b.n("finance.sales") && sum > sales {
        out.push(Check::new("outsourcing_over", "partners", Fix).var("sum", sum).var("sales", sales).field("partner").by("partners.outsourcing"));
    }
}

/// The state of each of the ten sections: `off`, `fix`, `blank`, `look`, `free` (nothing there, and nothing asked for) or `full`.
pub fn states(b: &Book, checks: &[Check]) -> Value {
    let state = |s: &str| {
        if use_of(b, s) == "off" {
            return "off";
        }
        let has = |level| checks.iter().any(|k| k.section == s && k.level == level && !k.passed);
        let filled = b.lines.iter().any(|l| catalog::section_of_line(&l.kind) == s) || b.fields.keys().any(|k| catalog::section(k) == s && !k.starts_with("ask."));
        match () {
            () if has(Fix) => "fix",
            () if has(Blank) => "blank",
            () if has(Look) => "look",
            () if !filled => "free",
            () => "full",
        }
    };
    Value::Object(SECTIONS.iter().map(|s| (s.to_string(), json!(state(s)))).collect())
}
/// `(blank, fix, look)`, without what a person passed.
pub fn counts(checks: &[Check]) -> (usize, usize, usize) {
    let n = |level| checks.iter().filter(|k| k.level == level && !k.passed).count();
    (n(Blank), n(Fix), n(Look))
}
