//! Everything with a date that waits for the person, from all charters in one list.
use crate::cargo::laycan;
use crate::clock;
use crate::doc::{rows, text};
use crate::hire::Hire;
use crate::num::minor;
use crate::store::{self, All, Cut, Rec};
use crate::{period, save, view};
use chrono::Datelike;
use plugin_kit::App;
use plugin_kit::rpc::{Out, lock};
use plugin_kit::serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex};

/// Installments further away than this are not listed.
const AHEAD: i64 = 60;
pub const KINDS: &[&str] = &["hire", "notice", "option", "nomination", "laycan", "task"];

#[derive(Debug, Clone)]
pub struct Due {
    pub key: String,
    pub kind: &'static str,
    pub contract: Option<i64>,
    pub row: Value,
    pub what: &'static str,
    pub vars: Value,
    /// The moment in GMT, or in the time of the port, or only the day.
    pub date: String,
    pub time: Option<String>,
    pub base: &'static str,
    /// Days from today. The day is that of this computer, or of the port.
    pub left: i64,
    pub amount: Option<String>,
    pub act: &'static str,
    pub tab: &'static str,
    pub important: bool,
    /// Days before, on which the person asked to be told.
    pub remind: Option<i64>,
    pub start: Option<String>,
}

fn left(date: &str, today: chrono::NaiveDate) -> i64 {
    clock::day(date).map_or(0, |d| (d - today).num_days())
}

impl Due {
    fn new(key: String, kind: &'static str, contract: i64, row: Value, what: &'static str) -> Self {
        Due {
            key,
            kind,
            contract: Some(contract),
            row,
            what,
            vars: json!({}),
            date: String::new(),
            time: None,
            base: "utc",
            left: 0,
            amount: None,
            act: "open",
            tab: "basic",
            important: false,
            remind: None,
            start: None,
        }
    }

    /// A moment in GMT, counted in days of this computer.
    fn at(mut self, min: i64) -> Self {
        self.date = clock::show_day(clock::day_of(min));
        self.time = Some(clock::show_time(min));
        self.left = (clock::local_day(min) - clock::today()).num_days();
        self
    }

    fn on(mut self, day: &str) -> Self {
        self.date = day.into();
        self.base = "local";
        self.left = left(day, clock::today());
        self
    }

    pub fn json(&self, all: &All) -> Value {
        let r = self.contract.and_then(|id| all.get(id));
        json!({
            "key": self.key, "kind": self.kind, "contract": self.contract, "row": self.row, "what": self.what, "vars": self.vars, "vessel": r.map_or(String::new(), |r| view::title(&r.kind, &r.doc)),
            "party": r.map_or("", |r| text(&r.doc, "party")), "no": r.map_or("", |r| &r.no), "date": self.date, "time": self.time, "base": self.base, "left": self.left, "amount": self.amount,
            "currency": self.amount.as_ref().and(r).map(|r| r.doc["currency"].clone()), "important": self.important, "side": r.map(|r| r.side.clone()), "act": self.act,
            "place": self.contract.map_or(String::new(), |id| format!("contracts/{id}/{}", self.tab)),
        })
    }
}

fn time_charter(all: &All, r: &Rec, ahead: i64, out: &mut Vec<Due>) {
    let agreed = r.status != "subjects";
    let span = period::span(&r.doc);
    let (out_act, back_act) = (!r.doc["delivery"]["act"].is_null(), !r.doc["redelivery"]["act"].is_null());
    if agreed {
        let hire = Hire::new(&r.doc, &span, store::rules(&all.settings));
        let marks = all.marks(r.id);
        for n in 0..hire.turns.len() {
            let mark = marks.iter().find(|m| m.n == n as i64 + 1);
            if mark.is_some_and(|m| m.state == "paid") {
                continue;
            }
            let kept = mark.and_then(|m| clock::at(&m.kept["due"]));
            let mut d = Due::new(format!("hire:{}:{}", r.id, n + 1), "hire", r.id, json!(n + 1), if r.side == "in" { "hire_in" } else { "hire_out" }).at(kept.unwrap_or_else(|| hire.due(n)));
            if d.left > ahead {
                break;
            }
            let own: Vec<&Cut> = all.cuts(r.id).iter().filter(|c| c.n == n as i64 + 1).collect();
            d.amount = hire.total(n, mark, &own);
            (d.vars, d.act, d.tab) = (json!({ "n": n + 1 }), "paid", "turns");
            out.push(d);
        }
        for x in rows(&r.doc, "notices").iter().filter(|x| x["sent"].is_null()) {
            let at = text(x, "at");
            if if at == "delivery" { out_act } else { back_act } {
                continue;
            }
            let (Some(day), min) = period::notice(&r.doc, &span, x) else { continue };
            let id = text(x, "id");
            let d = Due::new(format!("notice:{}:{id}", r.id), "notice", r.id, json!(id), if x["send"] == false { "notice_get" } else { "notice_send" });
            let mut d = min.map_or_else(|| d.clone().on(&day), |m| d.clone().at(m));
            (d.vars, d.act, d.tab) = (json!({ "at": at, "days": x["days"], "name": x["name"] }), "sent", "notices");
            out.push(d);
        }
        for (list, head, what) in [("extensions", "option", "ext_deadline"), ("purchases", "buy", "buy_deadline")] {
            for x in rows(&r.doc, list).iter().filter(|x| x["state"] == "open" && !back_act) {
                let Some(day) = x["deadline"].as_str() else { continue };
                let id = text(x, "id");
                let mut d = Due::new(format!("{head}:{}:{id}", r.id), "option", r.id, json!(id), what).on(day);
                d.vars = if list == "extensions" { json!({ "n": x["n"], "unit": x["unit"], "rate": x["rate"], "rate_unit": x["rate_unit"] }) } else { json!({ "n": null, "unit": null, "rate": x["price"] }) };
                (d.act, d.tab, d.remind) = ("decide", "options", x["remind"].as_str().and_then(|n| n.parse().ok()));
                out.push(d);
            }
        }
        if let Some(last) = span.last.filter(|_| r.status == "delivered") {
            out.push(Due::new(format!("last:{}", r.id), "laycan", r.id, Value::Null, "last_redelivery").at(last));
        }
    }
    if !out_act {
        laycan_end(r, text(&r.doc["delivery"], "tz"), out);
    }
}

fn laycan_end(r: &Rec, zone: &str, out: &mut Vec<Due>) {
    let Some(to) = laycan(&r.doc).1 else { return };
    if r.laycan_ok.as_ref().is_some_and(|ok| *ok == save::laycan_key(&r.doc)) {
        return;
    }
    let mut d = Due::new(format!("laycan:{}", r.id), "laycan", r.id, Value::Null, "laycan_end");
    d.date = clock::show_day(clock::day_of(to));
    d.time = Some(clock::show_time(to));
    (d.base, d.act) = ("port", "ok");
    d.left = left(&d.date, clock::today_in(zone));
    out.push(d);
}

/// `ahead`: days from today for which installments are listed.
pub fn build(all: &All, ahead: i64) -> Vec<Due> {
    let mut out = vec![];
    for r in all.charters().filter(|r| !r.dead()) {
        if r.kind == "tc" {
            time_charter(all, r, ahead, &mut out);
        } else if r.kind == "voyage" && r.status != "scheduled" {
            laycan_end(r, "", &mut out);
        }
    }
    for t in all.tasks.iter().filter(|t| t.state != "done") {
        let r = t.contract.and_then(|id| all.get(id));
        if t.contract.is_some() && r.is_none_or(|r| r.dead() || r.template.is_some()) {
            continue;
        }
        let (Some(day), start) = t.days(r) else { continue };
        let kind = if t.nom.is_some() { "nomination" } else { "task" };
        let mut d = Due::new(format!("task:{}", t.id), kind, 0, json!(t.id), "own").on(&day);
        d.contract = t.contract;
        (d.vars, d.act, d.important, d.start) = (json!({ "name": t.name }), "done", t.important, start);
        d.tab = if r.is_some_and(|r| r.kind == "voyage") { "tasks" } else { "more" };
        out.push(d);
    }
    out.sort_by(|a, b| (&a.date, &a.time, a.contract, &a.key).cmp(&(&b.date, &b.time, b.contract, &b.key)));
    out
}

type Kept = (i64, i64, Arc<Vec<Due>>);
static KEPT: LazyLock<Mutex<HashMap<PathBuf, Kept>>> = LazyLock::new(Mutex::default);

/// The list as of now. It is kept until something is saved, and for ten minutes at most, for days begin at different times in ports.
pub fn all(app: &App, everything: &All) -> Arc<Vec<Due>> {
    let path = app.env().db;
    let slot = clock::now().div_euclid(10);
    if let Some(d) = lock(&KEPT).get(&path).filter(|k| k.0 == everything.rev && k.1 == slot).map(|k| k.2.clone()) {
        return d;
    }
    let new = Arc::new(build(everything, AHEAD));
    lock(&KEPT).insert(path, (everything.rev, slot, new.clone()));
    new
}

pub fn list(app: &App, kind: &str, q: &str, limit: usize) -> Out<Value> {
    let a = store::all(app)?;
    let dues = all(app, &a);
    let q = q.trim().to_lowercase();
    let hit = |d: &&Due| {
        q.is_empty() || {
            let r = d.contract.and_then(|id| a.get(id));
            let words = r.map_or(String::new(), |r| format!("{} {} {}", r.no, view::title(&r.kind, &r.doc), text(&r.doc, "party")));
            format!("{words} {} {}", text(&d.vars, "name"), app.t(&format!("due_kind.{}", d.kind), &[])).to_lowercase().contains(&q)
        }
    };
    let found: Vec<&Due> = dues.iter().filter(hit).collect();
    let mut counts = json!({ "all": found.len() });
    for k in KINDS {
        counts[*k] = json!(found.iter().filter(|d| d.kind == *k).count());
    }
    let shown: Vec<&&Due> = found.iter().filter(|d| kind.is_empty() || kind == "all" || d.kind == kind).collect();
    Ok(json!({ "rev": a.rev, "today": clock::show_day(clock::today()), "count": a.charters().count(), "counts": counts, "rows": shown.iter().take(limit).map(|d| d.json(&a)).collect::<Vec<_>>(), "more": shown.len() > limit }))
}

pub fn urgent(dues: &[Due]) -> usize {
    dues.iter().filter(|d| d.left <= 0).count()
}

pub fn next(app: &App) -> Out<Value> {
    let a = store::all(app)?;
    let dues = all(app, &a);
    Ok(json!({ "today": clock::show_day(clock::today()), "count": a.charters().count(), "upto": urgent(&dues), "rows": dues.iter().take(8).map(|d| d.json(&a)).collect::<Vec<_>>() }))
}

/// Hire due in this month, by currency.
pub fn month(app: &App) -> Out<Value> {
    let a = store::all(app)?;
    let today = clock::today();
    // Two sides of paid and left, and how many have no rate yet.
    let mut sums: BTreeMap<String, ([[i128; 2]; 2], usize)> = BTreeMap::new();
    for r in a.charters().filter(|r| r.kind == "tc" && !r.dead() && r.status != "subjects") {
        let hire = Hire::new(&r.doc, &period::span(&r.doc), store::rules(&a.settings));
        let currency = text(&r.doc, "currency");
        for n in 0..hire.turns.len() {
            let mark = a.marks(r.id).iter().find(|m| m.n == n as i64 + 1);
            let due = mark.and_then(|m| clock::at(&m.kept["due"])).unwrap_or_else(|| hire.due(n));
            let day = clock::local_day(due);
            if (day.year(), day.month()) != (today.year(), today.month()) {
                continue;
            }
            let own: Vec<&Cut> = a.cuts(r.id).iter().filter(|c| c.n == n as i64 + 1).collect();
            let sum = sums.entry(currency.into()).or_default();
            match hire.total(n, mark, &own).and_then(|t| minor(&t, crate::num::digits(currency))) {
                Some(m) => {
                    let to = &mut sum.0[usize::from(r.side == "out")][usize::from(mark.is_none_or(|m| m.state != "paid"))];
                    *to = to.saturating_add(m);
                }
                None => sum.1 += 1,
            }
        }
    }
    let rows: Vec<Value> = sums
        .iter()
        .map(|(currency, (s, open))| {
            let show = |x: [i128; 2]| json!({ "paid": crate::num::money(x[0], crate::num::digits(currency)), "left": crate::num::money(x[1], crate::num::digits(currency)) });
            json!({ "currency": currency, "in": show(s[0]), "out": show(s[1]), "open": open })
        })
        .collect();
    let next = all(app, &a).iter().find(|d| d.kind == "hire").map(|d| d.json(&a));
    Ok(json!({ "month": today.format("%Y-%m").to_string(), "count": a.charters().count(), "sums": rows, "next": next }))
}

/// Name of a deadline in the person's language, such as `Redelivery notice 30 days`.
pub fn said(t: impl Fn(&str, &[(&str, String)]) -> String, d: &Due) -> String {
    named(t, d.what, &d.vars)
}

pub fn named(t: impl Fn(&str, &[(&str, String)]) -> String, what: &str, vars: &Value) -> String {
    let name = match text(vars, "name") {
        "" if what.starts_with("notice") => {
            let days = vars["days"].as_i64().unwrap_or(0);
            t(&format!("notice_name.{}{}", text(vars, "at"), if days == 0 { "_day" } else { "" }), &[("days", days.to_string())])
        }
        name => name.to_string(),
    };
    t(&format!("due.{what}"), &[("n", vars["n"].as_i64().unwrap_or(0).to_string()), ("name", name)])
}
