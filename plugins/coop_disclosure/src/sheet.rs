//! One step of the disclosure in the order of the site, to copy over.
use crate::business;
use crate::items;
use crate::view::View;
use plugin_kit::Env;
use plugin_kit::serde_json::{Value, json};

/// The site asks for profit or loss first and takes the amount without a sign.
const UNSIGNED: [&str; 2] = ["gross", "pretax"];

struct Row {
    label: String,
    value: String,
    shown: String,
    source: String,
    state: &'static str,
}

pub fn commas(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(d);
    }
    if n < 0 { format!("-{out}") } else { out }
}

pub fn label(env: &Env, v: &View, key: &str) -> String {
    let t = |k: &str, vars: &[(&str, String)]| env.texts.t(&env.lang, k, vars);
    let Some((id, part)) = key.strip_prefix("biz.").and_then(|k| k.split_once('.')) else { return t(&format!("item.{key}"), &[]) };
    let row = v.tables.iter().flat_map(|t| t.rows.iter().map(move |b| (t, b))).find(|(_, b)| b.id.to_string() == id);
    let Some((table, b)) = row else { return key.into() };
    let name = if business::is_fixed(&table.kind) { t(if b.main { "row.vulnerable" } else { "row.others" }, &[]) } else if b.name.is_empty() { t("item.unnamed", &[]) } else { b.name.clone() };
    t(&format!("item.{part}_{}", if business::is_money(&table.basis) { "cost" } else { "amount" }), &[("name", name)])
}

struct Sheet<'a> {
    env: &'a Env,
    v: &'a View,
    rows: Vec<Row>,
}

impl Sheet<'_> {
    fn t(&self, key: &str) -> String {
        self.env.texts.t(&self.env.lang, key, &[])
    }
    fn put(&mut self, label: String, value: String, source: String) {
        let state = if value.is_empty() { "empty" } else { "ok" };
        self.rows.push(Row { label, shown: value.clone(), value, source, state });
    }
    fn text(&mut self, key: &str) {
        let x = self.v.kept.texts.get(key).cloned().unwrap_or_default();
        let value = match (key, x.value.as_str()) {
            ("bizno", "none") => self.t("text.none"),
            ("microloan", yes) if !yes.is_empty() => self.t(&format!("text.{yes}")),
            ("targets" | "organs", words) => {
                let list = if key == "targets" { "target" } else { "organ" };
                words.split(',').filter(|w| !w.is_empty()).map(|w| self.t(&format!("{list}.{w}"))).collect::<Vec<_>>().join(", ")
            }
            (_, text) => text.to_string(),
        };
        self.put(self.t(&format!("text.{key}")), value, place(&x.doc, &x.spot));
    }
    fn item(&mut self, key: &str) {
        let Some(e) = self.v.items.get(key) else { return };
        let label = label(self.env, self.v, key);
        let Some(n) = e.used else {
            let state = if e.status == "empty" { "empty" } else { "decide" };
            return self.rows.push(Row { label, value: String::new(), shown: self.t(if state == "empty" { "sheet.none" } else { "sheet.decide" }), source: String::new(), state });
        };
        let from = e.sides.iter().filter(|s| s.value == n).find_map(|s| s.cell.as_ref());
        let source = from.map_or_else(String::new, |c| place(&c.doc, &c.spot));
        let unsigned = UNSIGNED.contains(&key);
        let shown = if unsigned && n < 0 { self.env.texts.t(&self.env.lang, "sheet.loss_amount", &[("n", commas(-n))]) } else { commas(n) };
        self.rows.push(Row { label, value: if unsigned { n.abs() } else { n }.to_string(), shown, source, state: "ok" });
    }
    fn records(&mut self, kind: &str) {
        let lines: Vec<String> = self.v.kept.records.iter().filter(|r| r["kind"] == kind).map(|r| format!("{} {}", r["day"].as_str().unwrap_or_default(), r["body"].as_str().unwrap_or_default())).collect();
        self.put(self.t(&format!("record.{kind}")), lines.join("\n"), String::new());
    }

    fn one(&mut self) {
        let f = self.v.kept.filing.clone();
        self.put(self.t("sheet.year"), f.year().to_string(), String::new());
        self.put(self.t("sheet.period"), format!("{} ~ {}", f.start, f.end), String::new());
        for key in ["name", "founded", "trade_kind", "trade_type", "permit", "bizno", "targets", "targets_other", "address", "branch1", "branch2", "phone", "web", "purpose", "organs"] {
            if !matches!(key, "targets_other" | "branch1" | "branch2" | "web") || self.v.has(key) {
                self.text(key);
            }
        }
        self.records("history");
        for o in self.v.kept.officers.clone() {
            let post = o["post"].as_str().unwrap_or_default();
            let post = self.t(&if post == "chair" && items::is_union(&f.kind) { "post.chair_union".into() } else { format!("post.{post}") });
            let line = [&o["name"], &o["career"]].iter().filter_map(|x| x.as_str()).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
            self.put(post, line, String::new());
        }
        for key in items::MEMBERS.iter().chain(&["members_total"]).chain(items::STAFF.iter()).chain(&["dividend"]) {
            self.item(key);
        }
    }

    fn three(&mut self) {
        for kind in ["general", "delegates", "board", "other"] {
            for m in self.v.kept.meetings.clone().iter().filter(|m| m.side == "activity" && m.kind == kind) {
                let num = |n: Option<i64>| n.map_or_else(String::new, commas);
                let line = self.env.texts.t(&self.env.lang, "sheet.meeting_line", &[("day", m.day.clone()), ("time", m.time.clone()), ("place", m.place.clone()), ("total", num(m.total)), ("present", num(m.present)), ("decided", m.decided.clone())]);
                self.put(self.t(&format!("meeting.{kind}")), line, place(&m.doc, &m.spot));
            }
        }
    }

    fn four(&mut self) {
        let kind = self.v.kept.filing.kind.clone();
        if kind == "social" {
            let v = self.v;
            for table in v.tables.iter().filter(|t| t.live) {
                self.put(self.t(&format!("type.{}", table.kind)), self.t(&format!("basis.{}", table.basis)), String::new());
                for b in &table.rows {
                    self.item(&format!("biz.{}.plan", b.id));
                    self.item(&format!("biz.{}.done", b.id));
                }
                for (key, sum) in [("sheet.planned", &table.plan), ("sheet.done", &table.done)] {
                    let share = sum.tenths().map_or_else(String::new, |n| format!("{}.{}%", n / 10, n % 10));
                    self.put(self.t(key), share, String::new());
                }
            }
            if v.unmet_needed() || v.has("unmet") {
                self.text("unmet");
            }
            self.text("microloan");
        } else {
            self.text("plan");
            self.text("result");
        }
        self.records("community");
        self.records("oversight");
    }
}

fn place(doc: &str, spot: &str) -> String {
    [doc, spot].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ")
}

pub fn sheet(env: &Env, v: &View, step: i64) -> Value {
    let mut s = Sheet { env, v, rows: vec![] };
    match step {
        1 => s.one(),
        2 => ["assets", "debt", "equity", "capital", "reserve", "sales", "gross", "sga", "operating", "nonop_income", "pretax", "tax", "net", "reserve_put"].iter().for_each(|k| s.item(k)),
        3 => s.three(),
        _ => s.four(),
    }
    let text: Vec<String> = s.rows.iter().map(|r| format!("{}\t{}", r.label, if r.state == "ok" && !r.shown.starts_with(|c: char| c.is_ascii_digit() || c == '-') { &r.shown } else { &r.value })).collect();
    let rows: Vec<Value> = s.rows.iter().map(|r| json!({ "label": r.label, "value": r.value, "shown": r.shown, "source": r.source, "state": r.state })).collect();
    json!({ "step": step, "rows": rows, "text": text.join("\n") })
}
