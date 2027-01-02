//! The rules an expense is checked by, what they find, and what the person did about it. A finding is a thing to look at,
//! never a verdict on whether the spending is allowed.
use crate::budget::{self, Budget};
use crate::calc::{self, Funds, Needs, sum};
use crate::expense::{self, Expense, Part, brief};
use crate::project::parse;
use crate::rpc::{Out, bad, day, pick, strings, text, user, won};
use crate::text::Say;
use crate::util::comma;
use crate::{db, files, parse as reading, util};
use rusqlite::{Connection, params};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

pub const GROUPS: [&str; 6] = ["dup", "missing", "period", "budget", "money", "vendor"];
pub const RULES: [(&str, &str); 20] = [
    ("same_evidence", "dup"),
    ("same_day", "dup"),
    ("none", "missing"),
    ("unclear", "missing"),
    ("number", "missing"),
    ("docs", "missing"),
    ("quotes", "missing"),
    ("period", "period"),
    ("carry", "period"),
    ("no_item", "budget"),
    ("over", "budget"),
    ("before_change", "budget"),
    ("needs_approval", "budget"),
    ("vat", "money"),
    ("gap", "money"),
    ("overused", "money"),
    ("refund", "money"),
    ("withholding", "money"),
    ("holder", "vendor"),
    ("sector", "vendor"),
];

#[derive(Debug, Clone, Default)]
pub struct Rule {
    pub rev: i64,
    pub on: bool,
    pub confirmed: String,
    pub value: Value,
    pub basis: String,
}

struct Note {
    stamp: String,
    note: String,
    acted_on: String,
}

/// Everything the rules look at, read at once.
pub struct Book {
    pub budget: Budget,
    /// By id.
    pub expenses: Vec<Expense>,
    rules: HashMap<&'static str, Rule>,
    notes: HashMap<String, Note>,
}

impl Book {
    pub fn load(c: &Connection, budget: Budget) -> Out<Self> {
        let project = budget.project.id;
        let notes = db::all(c, "SELECT key, stamp, note, acted_on FROM finding_notes WHERE project_id = ?1", [project], |r| {
            Ok((r.get(0)?, Note { stamp: r.get(1)?, note: r.get(2)?, acted_on: r.get(3)? }))
        })?;
        Ok(Book { expenses: expense::load(c, project, None)?, rules: rules(c, project)?, notes: notes.into_iter().collect(), budget })
    }

    pub fn get(&self, id: i64) -> Option<&Expense> {
        self.expenses.binary_search_by_key(&id, |e| e.id).ok().map(|i| &self.expenses[i])
    }

    /// A rule gives results only after the person confirmed it against the project's guidelines.
    pub fn active(&self, rule: &str) -> bool {
        self.rules.get(rule).is_some_and(|r| r.on && !r.confirmed.is_empty())
    }

    pub fn value(&self, rule: &str) -> &Value {
        self.rules.get(rule).map_or(&Value::Null, |r| &r.value)
    }

    fn number(&self, rule: &str, k: &str) -> i64 {
        self.value(rule)[k].as_i64().unwrap_or(0)
    }

    pub fn unconfirmed(&self) -> usize {
        self.rules.values().filter(|r| r.on && r.confirmed.is_empty()).count()
    }

    /// How many rules give results now.
    pub fn working(&self) -> usize {
        self.rules.values().filter(|r| r.on && !r.confirmed.is_empty()).count()
    }

    pub fn percent(&self) -> i64 {
        self.number("needs_approval", "percent")
    }
}

pub struct Finding {
    /// `rule:target`. The same target keeps the same key.
    pub key: String,
    pub rule: &'static str,
    pub group: &'static str,
    tone: &'static str,
    pub text: String,
    pub amount: i64,
    pub expenses: Vec<i64>,
    line_id: Option<i64>,
    change_id: Option<i64>,
    same: Vec<&'static str>,
    field: String,
    /// Of the values the rule saw.
    pub stamp: String,
    pub acted: bool,
    note: String,
    acted_on: String,
}

impl Finding {
    pub fn json(&self, book: &Book) -> Value {
        json!({ "key": self.key, "rule": self.rule, "group": self.group, "tone": self.tone, "text": self.text, "amount": self.amount,
            "expenses": self.expenses.iter().filter_map(|id| book.get(*id)).map(brief).collect::<Vec<_>>(), "line_id": self.line_id, "change_id": self.change_id,
            "same": self.same, "field": self.field, "state": if self.acted { "acted" } else { "need" }, "note": self.note, "acted_on": self.acted_on })
    }
}

/// A number without the spaces and hyphens people put in it.
pub fn plain(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace() && *c != '-').collect::<String>().to_lowercase()
}

fn squeezed(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase()
}

/// What a rule found, before the note about it is looked up.
#[derive(Default)]
struct Hit {
    target: String,
    text: String,
    amount: i64,
    expenses: Vec<i64>,
    line_id: Option<i64>,
    change_id: Option<i64>,
    same: Vec<&'static str>,
    field: String,
    seen: Vec<String>,
}

struct Finder<'a> {
    book: &'a Book,
    say: Say<'a>,
    out: Vec<Finding>,
}

impl Finder<'_> {
    fn put(&mut self, rule: &'static str, hit: Hit) {
        let key = format!("{rule}:{}", hit.target);
        let stamp = util::sha(hit.seen.join("\u{1f}").as_bytes())[..16].to_string();
        let group = RULES.iter().find(|(r, _)| *r == rule).map_or("", |(_, g)| g);
        let tone = match rule {
            "none" | "over" => "bad",
            "unclear" => "unsure",
            _ => "need",
        };
        let note = self.book.notes.get(&key);
        let acted = note.is_some_and(|n| !n.acted_on.is_empty() && n.stamp == stamp);
        self.out.push(Finding {
            key, rule, group, tone, stamp, acted, text: hit.text, amount: hit.amount, expenses: hit.expenses, line_id: hit.line_id, change_id: hit.change_id, same: hit.same, field: hit.field,
            note: note.map(|n| n.note.clone()).unwrap_or_default(), acted_on: note.filter(|_| acted).map(|n| n.acted_on.clone()).unwrap_or_default(),
        });
    }

    /// A finding about one expense.
    fn one(&mut self, rule: &'static str, e: &Expense, text: String, amount: i64, field: &str, seen: Vec<String>) {
        self.put(rule, Hit { target: e.id.to_string(), text, amount, expenses: vec![e.id], field: field.into(), seen, ..Default::default() });
    }

    fn duplicates(&mut self, all: &[&Expense], names: &HashMap<i64, String>) {
        let say = self.say;
        let equal = |of: &[&Expense], fields: &[&'static str]| -> Vec<&'static str> {
            let value = |e: &Expense, k: &str| match k {
                "vendor" => names[&e.id].clone(),
                "date" => e.evidence.date.clone(),
                "number" => plain(&e.evidence.number),
                _ => e.exec().to_string(),
            };
            fields.iter().copied().filter(|k| !value(of[0], k).is_empty() && of.iter().all(|e| value(e, k) == value(of[0], k))).collect()
        };
        let seen = |of: &[&Expense], extra: &str| {
            let mut seen: Vec<String> = of.iter().map(|e| format!("{} {} {} {}", e.id, e.evidence.id, e.exec(), names[&e.id])).collect();
            seen.push(extra.into());
            seen
        };
        if self.book.active("same_evidence") {
            let mut by_number: HashMap<String, Vec<&Expense>> = HashMap::new();
            let mut by_file: HashMap<&str, Vec<&Expense>> = HashMap::new();
            for e in all {
                let (v, number) = (&e.evidence, plain(&e.evidence.number));
                if !v.kind.is_empty() && !number.is_empty() && (v.kind != "card" || !v.date.is_empty()) {
                    let day = if v.kind == "card" { v.date.as_str() } else { "" };
                    by_number.entry(format!("{}/{day}/{number}", v.kind)).or_default().push(e);
                }
                for f in e.files.iter().filter(|f| !f.shared) {
                    let of = by_file.entry(&f.sha).or_default();
                    if of.last().is_none_or(|x| x.id != e.id) {
                        of.push(e);
                    }
                }
            }
            // Several expenses on one evidence are a split, not a second use.
            let twice = |of: &Vec<&Expense>| of.iter().any(|e| e.evidence.id != of[0].evidence.id);
            let mut told: HashSet<Vec<i64>> = HashSet::new();
            let ids = |of: &[&Expense]| of.iter().map(|e| e.id).collect::<Vec<_>>();
            for (target, of) in by_number.into_iter().filter(|(_, of)| twice(of)) {
                told.insert(ids(&of));
                let text = say.with("finding.same_evidence", &[("n", of.len().to_string())]);
                let hit = Hit { text, amount: of.iter().map(|e| e.exec()).sum(), expenses: ids(&of), same: equal(&of, &["vendor", "date", "number", "exec"]), field: "evidence.number".into(), seen: seen(&of, &target), target, ..Default::default() };
                self.put("same_evidence", hit);
            }
            for (sha, of) in by_file.into_iter().filter(|(_, of)| twice(of)) {
                if told.contains(&ids(&of)) {
                    continue;
                }
                let name = of[0].files.iter().find(|f| f.sha == sha).map(|f| f.name.clone()).unwrap_or_default();
                let text = say.with("finding.same_file", &[("file", name), ("n", of.len().to_string())]);
                let hit = Hit { text, amount: of.iter().map(|e| e.exec()).sum(), expenses: ids(&of), same: equal(&of, &["vendor", "date", "number", "exec"]), field: "files".into(), seen: seen(&of, sha), target: format!("file/{sha}"), ..Default::default() };
                self.put("same_evidence", hit);
            }
        }
        if self.book.active("same_day") {
            let mut by_day: HashMap<&str, Vec<&Expense>> = HashMap::new();
            for e in all.iter().filter(|e| !e.pay_day().is_empty() && !names[&e.id].is_empty()) {
                by_day.entry(e.pay_day()).or_default().push(e);
            }
            for (date, day) in by_day.into_iter().filter(|(_, d)| d.len() > 1) {
                for of in same_vendors(&day, names) {
                    let same = equal(&of, &["vendor", "date", "exec"]);
                    let key = if same.contains(&"exec") { "finding.same_day" } else { "finding.same_day_differs" };
                    let text = say.with(key, &[("date", date.into()), ("vendor", of[0].vendor.clone()), ("n", of.len().to_string())]);
                    let who = of.iter().map(|e| plain(&e.biz_no)).filter(|b| !b.is_empty()).min().unwrap_or_else(|| names[&of[0].id].clone());
                    let hit = Hit { target: format!("day/{date}/{who}"), text, amount: of.iter().map(|e| e.exec()).sum(), expenses: of.iter().map(|e| e.id).collect(), same, field: "paid".into(), seen: seen(&of, date), ..Default::default() };
                    self.put("same_day", hit);
                }
            }
        }
    }

    fn evidence(&mut self, e: &Expense, docs: &[(String, String, i64)]) {
        let (book, say, v) = (self.book, self.say, &e.evidence);
        let exec = e.exec();
        let files = e.files.len().to_string();
        let none = v.kind.is_empty() || (v.kind == "other" && e.files.is_empty());
        if none && book.active("none") {
            let (key, field) = if v.kind.is_empty() { ("finding.none_kind", "evidence.kind") } else { ("finding.none", "files") };
            self.one("none", e, say.t(key), exec, field, vec![v.kind.clone(), files]);
        }
        if !none && v.kind == "other" && v.subs == ["etc"] && book.active("unclear") {
            self.one("unclear", e, say.t("finding.unclear"), exec, "evidence.subs", vec![v.sub_text.clone()]);
        }
        if ["etax", "einvoice", "card"].contains(&v.kind.as_str()) && book.active("number") {
            let (found, digits) = (plain(&v.number).chars().count() as i64, book.number("number", "digits"));
            let kind = ("kind", say.t(&format!("evidence.{}", v.kind)));
            let text = if found == 0 {
                Some(say.with("finding.number_empty", &[kind]))
            } else if v.kind != "card" && found != digits {
                Some(say.with("finding.number", &[kind, ("digits", digits.to_string()), ("found", found.to_string())]))
            } else {
                None
            };
            if let Some(text) = text {
                self.one("number", e, text, exec, "evidence.number", vec![v.kind.clone(), v.number.clone(), digits.to_string()]);
            }
        }
        if book.active("docs") {
            let missing = missing(&book.budget, docs, e);
            if !missing.is_empty() {
                let labels = missing.iter().map(|l| say.t(&format!("label.{l}"))).collect::<Vec<_>>().join(", ");
                self.one("docs", e, say.with("finding.docs", &[("labels", labels)]), exec, "files", missing);
            }
        }
        if book.active("quotes") {
            let (from, count) = (book.number("quotes", "from"), book.number("quotes", "count"));
            let of = |label: &str| e.files.iter().filter(|f| f.label == label).count() as i64;
            let (total, found) = (e.gross(), of("quote"));
            if total > 0 && total >= from && found < count && of("sole_source") == 0 {
                let text = say.with("finding.quotes", &[("total", comma(total)), ("from", comma(from)), ("found", found.to_string()), ("count", count.to_string())]);
                self.one("quotes", e, text, exec, "files", vec![total.to_string(), from.to_string(), found.to_string(), count.to_string()]);
            }
        }
    }

    fn period(&mut self, e: &Expense) {
        let (book, say) = (self.book, self.say);
        let (start, end) = (&book.budget.project.start, &book.budget.project.end);
        let date_name = say.name("date_name", &e.evidence.kind);
        let days = [("evidence.date", date_name, &e.evidence.date), ("contracted", say.t("finding.contracted"), &e.contracted), ("delivered", say.t("finding.delivered"), &e.delivered)];
        let out: Vec<_> = days.iter().filter(|(_, _, d)| !d.is_empty() && (*d < start || *d > end)).collect();
        let Some((field, ..)) = out.first() else { return };
        let seen: Vec<String> = days.iter().map(|d| d.2.clone()).chain([start.clone(), end.clone()]).collect();
        let late = &e.evidence.date;
        let carried = out.len() == 1
            && *field == "evidence.date"
            && late > end
            && *late <= calc::add_months(end, book.number("carry", "months") as u32)
            && e.lines.iter().all(|l| l.line_id.and_then(|id| book.budget.line(id)).is_some_and(|l| l.next_month));
        if carried && book.active("carry") {
            self.one("carry", e, say.with("finding.carry", &[("date", late.clone())]), e.exec(), field, seen);
        } else if book.active("period") {
            let text = out.iter().map(|(_, name, d)| say.with("finding.period_date", &[("name", name.clone()), ("date", d.to_string()), ("start", start.clone()), ("end", end.clone())]));
            self.one("period", e, text.collect::<Vec<_>>().join(" "), e.exec(), field, seen);
        }
    }

    fn budget(&mut self, all: &[&Expense]) {
        let (book, say) = (self.book, self.say);
        let b = &book.budget;
        let mut by_line: HashMap<i64, Vec<(&Expense, i64)>> = HashMap::new();
        for e in all {
            for (n, l) in e.lines.iter().enumerate() {
                let Some(id) = l.line_id else { continue };
                let of = by_line.entry(id).or_default();
                match of.last_mut().filter(|(x, _)| x.id == e.id) {
                    Some((_, exec)) => *exec += l.exec(),
                    None => {
                        of.push((e, l.exec()));
                        if !b.known(id) && book.active("no_item") {
                            let item = b.line(id).map(|l| l.item.clone()).unwrap_or_default();
                            self.put("no_item", Hit { target: format!("{}-{id}", e.id), text: say.with("finding.no_item", &[("item", item)]), amount: e.exec(), expenses: vec![e.id], line_id: Some(id), field: format!("lines.{n}.line_id"), seen: vec![id.to_string()], ..Default::default() });
                        }
                    }
                }
            }
        }
        for l in &b.lines {
            let Some(mut of) = by_line.remove(&l.id) else { continue };
            of.retain(|(_, exec)| *exec > 0);
            of.sort_by(|a, b| a.0.order().cmp(&b.0.order()));
            let last = sum(&b.now(l.id));
            let (mut spent, mut past) = (0, vec![]);
            for (e, exec) in of {
                spent += exec;
                let (id, date) = (e.id, &e.evidence.date);
                let then = sum(&b.on(l.id, date));
                if spent > last {
                    past.push(id);
                } else if spent > then && !date.is_empty() && book.active("before_change") {
                    let text = say.with("finding.before_change", &[("date", date.clone()), ("item", l.item.clone()), ("budget", comma(then)), ("sum", comma(spent))]);
                    self.put("before_change", Hit { target: format!("{id}-{}", l.id), text, amount: exec, expenses: vec![id], line_id: Some(l.id), field: "evidence.date".into(), seen: vec![date.clone(), then.to_string(), spent.to_string()], ..Default::default() });
                }
            }
            let told = !b.known(l.id) && book.active("no_item");
            if !past.is_empty() && !told && book.active("over") {
                let waiting = b.changes.iter().any(|h| h.state == "requested" && h.rows.iter().any(|(id, d)| *id == l.id && sum(d) > 0));
                let key = if waiting { "finding.over_waiting" } else { "finding.over" };
                let text = say.with(key, &[("item", l.item.clone()), ("exec", comma(spent)), ("budget", comma(last)), ("over", comma(spent - last))]);
                self.put("over", Hit { target: format!("line-{}", l.id), text, amount: spent - last, expenses: past, line_id: Some(l.id), seen: vec![spent.to_string(), last.to_string()], ..Default::default() });
            }
        }
        if book.active("needs_approval") {
            for h in b.changes.iter().filter(|h| h.state == "applied") {
                let percent = book.percent();
                let text = match b.needs(h, percent) {
                    None => continue,
                    Some(Needs::NewItem(item)) => say.with("finding.needs_new_item", &[("item", item)]),
                    Some(Needs::Category(category)) => say.with("finding.needs_category", &[("category", category)]),
                    Some(Needs::Percent { category, moved, limit }) => say.with("finding.needs_percent", &[("category", category), ("moved", comma(moved)), ("limit", comma(limit)), ("percent", percent.to_string())]),
                };
                let seen = h.rows.iter().map(|(id, d)| format!("{id} {d:?}")).chain([h.date.clone(), percent.to_string()]).collect();
                self.put("needs_approval", Hit { target: format!("change-{}", h.id), text, amount: budget::moved(h), change_id: Some(h.id), seen, ..Default::default() });
            }
        }
    }

    fn money(&mut self, all: &[&Expense]) {
        let (book, say) = (self.book, self.say);
        let taxed = book.budget.project.taxed;
        let mut on: HashMap<i64, Vec<&Expense>> = HashMap::new();
        for e in all {
            on.entry(e.evidence.id).or_default().push(e);
            let of = |f: &dyn Fn(&Part) -> i64| -> (i64, usize) { (e.lines.iter().map(|l| f(l).max(0)).sum(), e.lines.iter().position(|l| f(l) > 0).unwrap_or(0)) };
            if taxed && book.active("vat") {
                let (over, n) = of(&|l| l.exec() - l.left_supply());
                if over > 0 {
                    self.one("vat", e, say.with("finding.vat", &[("over", comma(over))]), over, &format!("lines.{n}.supply"), vec![over.to_string()]);
                }
            }
            if !taxed && book.active("gap") {
                let (left, n) = of(&|l| l.left_supply() + l.left_vat() - l.exec());
                if left > 0 {
                    let gross = e.lines.iter().map(|l| l.left_supply() + l.left_vat()).sum::<i64>();
                    self.one("gap", e, say.with("finding.gap_exempt", &[("gross", comma(gross)), ("left", comma(left))]), left, &format!("lines.{n}.supply"), vec![gross.to_string(), left.to_string()]);
                }
            }
            if book.active("refund") {
                for r in &e.refunds {
                    let back = r.supply + r.vat;
                    let hit = |kind: &str, text: String, amount: i64| Hit { target: format!("refund-{}-{kind}", r.id), text, amount, expenses: vec![e.id], field: "refund".into(), seen: vec![r.fee.to_string(), r.received.clone(), back.to_string(), r.date.clone()], ..Default::default() };
                    if r.fee > 0 {
                        self.put("refund", hit("fee", say.with("finding.refund_fee", &[("fee", comma(r.fee))]), r.fee));
                    }
                    if r.received.is_empty() {
                        self.put("refund", hit("wait", say.with("finding.refund_wait", &[("date", r.date.clone()), ("back", comma(back))]), back));
                    }
                }
            }
            if e.withholding > 0 && book.active("withholding") && e.files.iter().all(|f| f.label != "withholding_receipt") {
                self.one("withholding", e, say.with("finding.withholding", &[("amount", comma(e.withholding))]), e.withholding, "files", vec![e.withholding.to_string()]);
            }
        }
        for (id, of) in on {
            let Some(amount) = of[0].evidence.amount else { continue };
            let used: i64 = of.iter().map(|e| e.gross()).sum();
            let left = amount - used;
            let (rule, text) = match left {
                0 => continue,
                1.. => ("gap", say.with("finding.gap", &[("amount", comma(amount)), ("left", comma(left))])),
                _ => ("overused", say.with("finding.overused", &[("amount", comma(amount)), ("used", comma(used)), ("over", comma(-left))])),
            };
            if book.active(rule) {
                self.put(rule, Hit { target: format!("evidence-{id}"), text, amount: left.abs(), expenses: of.iter().map(|e| e.id).collect(), field: "evidence.amount".into(), seen: vec![amount.to_string(), used.to_string()], ..Default::default() });
            }
        }
    }

    fn vendor(&mut self, e: &Expense, name: &str, words: &[(String, String)]) {
        let (book, say) = (self.book, self.say);
        // Without a way of paying, two names that differ are still worth a look.
        if matches!(e.pay_method.as_str(), "" | "vendor") && !e.holder.is_empty() && !name.is_empty() && book.active("holder") && reading::vendor_key(&e.holder) != name {
            let text = say.with("finding.holder", &[("vendor", e.vendor.clone()), ("holder", e.holder.clone())]);
            self.one("holder", e, text, e.exec(), "holder", vec![e.vendor.clone(), e.holder.clone()]);
        }
        if book.active("sector") {
            let (sector, vendor) = (squeezed(&e.sector), squeezed(&e.vendor));
            if let Some((word, _)) = words.iter().find(|(_, w)| sector.contains(w)).or_else(|| words.iter().find(|(_, w)| vendor.contains(w))) {
                self.one("sector", e, say.with("finding.sector", &[("word", word.clone())]), e.exec(), "sector", vec![e.sector.clone(), e.vendor.clone(), word.clone()]);
            }
        }
    }
}

/// Splits the expenses of one day into groups of one vendor, leaving out vendors with a single one. Two are the same vendor by
/// their business numbers, or by name when either has none.
fn same_vendors<'a>(day: &[&'a Expense], names: &HashMap<i64, String>) -> Vec<Vec<&'a Expense>> {
    let mut group: Vec<usize> = (0..day.len()).collect();
    let biz: Vec<String> = day.iter().map(|e| plain(&e.biz_no)).collect();
    let mut join = |of: &[usize]| {
        let ids: HashSet<usize> = of.iter().map(|i| group[*i]).collect();
        let to = *ids.iter().min().unwrap_or(&0);
        if ids.len() > 1 {
            group.iter_mut().filter(|g| ids.contains(g)).for_each(|g| *g = to);
        }
    };
    let mut by_biz: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut by_name: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, e) in day.iter().enumerate() {
        if !biz[i].is_empty() {
            by_biz.entry(&biz[i]).or_default().push(i);
        }
        by_name.entry(&names[&e.id]).or_default().push(i);
    }
    by_biz.values().filter(|v| v.len() > 1).for_each(|v| join(v));
    by_name.values().filter(|v| v.len() > 1 && v.iter().any(|i| biz[*i].is_empty())).for_each(|v| join(v));
    let mut out: HashMap<usize, Vec<&Expense>> = HashMap::new();
    for (i, e) in day.iter().enumerate() {
        out.entry(group[i]).or_default().push(e);
    }
    out.into_values().filter(|v| v.len() > 1).collect()
}

fn doc_rows(book: &Book) -> Vec<(String, String, i64)> {
    let rows = book.value("docs")["rows"].as_array().into_iter().flatten();
    rows.map(|r| (r["item"].as_str().unwrap_or_default().into(), r["label"].as_str().unwrap_or_default().into(), r["from"].as_i64().unwrap_or(0))).collect()
}

fn missing(b: &Budget, docs: &[(String, String, i64)], e: &Expense) -> Vec<String> {
    let keys: Vec<String> = e.lines.iter().filter_map(|l| b.line(l.line_id?)).map(|l| l.key()).collect();
    let gross = e.gross();
    let mut out: Vec<String> = vec![];
    for (item, label, from) in docs {
        if gross >= *from && (item.is_empty() || keys.contains(item)) && !out.contains(label) && e.files.iter().all(|f| f.label != *label) {
            out.push(label.clone());
        }
    }
    out
}

/// Documents an expense still needs. Nothing while the rule is off or not confirmed.
pub fn missing_docs(book: &Book, e: &Expense) -> Vec<String> {
    if book.active("docs") && !e.cancelled() { missing(&book.budget, &doc_rows(book), e) } else { vec![] }
}

/// Every finding, in the order of the rules. Expenses cancelled in full are left out.
pub fn run(book: &Book, say: Say) -> Vec<Finding> {
    let all: Vec<&Expense> = book.expenses.iter().filter(|e| !e.cancelled()).collect();
    let names: HashMap<i64, String> = all.iter().map(|e| (e.id, reading::vendor_key(&e.vendor))).collect();
    let words: Vec<(String, String)> = strings(&book.value("sector")["words"]).into_iter().map(|w| (w.clone(), squeezed(&w))).filter(|(_, w)| !w.is_empty()).collect();
    let docs = doc_rows(book);
    let mut f = Finder { book, say, out: vec![] };
    f.duplicates(&all, &names);
    f.budget(&all);
    f.money(&all);
    for e in &all {
        f.evidence(e, &docs);
        f.period(e);
        f.vendor(e, &names[&e.id], &words);
    }
    let place: HashMap<&str, usize> = RULES.iter().enumerate().map(|(i, (r, _))| (*r, i)).collect();
    f.out.sort_by(|a, b| (place[a.rule], &a.expenses, &a.key).cmp(&(place[b.rule], &b.expenses, &b.key)));
    f.out
}

/// One of the things left before closing.
pub fn is_left(e: &Expense, what: &str, need: bool) -> bool {
    match what {
        "draft" | "ready" => e.state == what && !e.cancelled(),
        "unpaid" => e.paid.is_empty() && !e.cancelled(),
        "need" => need,
        "review" => e.review == "requested",
        "refund" => e.refunds.iter().any(|r| r.received.is_empty()),
        _ => false,
    }
}

pub fn counts(book: &Book, found: &[Finding]) -> Value {
    let acted = found.iter().filter(|f| f.acted).count();
    json!({ "need": found.len() - acted, "acted": acted, "unconfirmed": book.unconfirmed(), "active": book.working(), "rules": RULES.len(), "fix": book.expenses.iter().filter(|e| e.review == "requested").count() })
}

/// The counts of a project, for the menu and for what a save came to.
pub fn need(c: &Connection, b: Budget, say: Say) -> Out<usize> {
    let book = Book::load(c, b)?;
    Ok(run(&book, say).iter().filter(|f| !f.acted).count())
}

pub fn check(c: &Connection, book: &Book, say: Say) -> Out<Value> {
    let found = run(book, say);
    let groups: Vec<Value> = GROUPS.iter().map(|g| json!({ "group": g, "findings": found.iter().filter(|f| f.group == *g && !f.acted).map(|f| f.json(book)).collect::<Vec<_>>() })).collect();
    let acted: Vec<Value> = found.iter().filter(|f| f.acted).map(|f| f.json(book)).collect();
    let mut left = Map::new();
    for what in ["draft", "ready", "unpaid", "review", "refund"] {
        left.insert(what.into(), json!(book.expenses.iter().filter(|e| is_left(e, what, false)).count()));
    }
    left.insert("need".into(), json!(found.len() - acted.len()));
    let last = db::setting(c, &format!("look:{}", book.budget.project.id))?;
    let looks = db::all(c, "SELECT k.expense_id, k.reason, k.state FROM looks k JOIN expenses e ON e.id = k.expense_id WHERE e.project_id = ?1 ORDER BY k.expense_id", [book.budget.project.id], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
    })?;
    let looks: Vec<Value> = looks.into_iter().filter_map(|(id, reason, state)| Some(json!({ "expense": brief(book.get(id)?), "reason": reason, "state": state }))).collect();
    Ok(json!({ "counts": counts(book, &found), "groups": groups, "acted": acted, "left": left, "expenses": book.expenses.len(),
        "looks": { "by": last["by"].as_str().unwrap_or_default(), "at": last["at"].as_i64().unwrap_or(0), "items": looks } }))
}

// ---------- what the person did about a finding ----------
pub fn act(c: &Connection, book: &Book, v: &Value, say: Say) -> Out<Value> {
    let key = v["key"].as_str().unwrap_or_default();
    let note = text(&v["note"], 500, "note")?;
    let confirm = v["confirm"] == true;
    if confirm && note.is_empty() {
        return Err(bad("required", "note"));
    }
    let found = run(book, say);
    let f = found.iter().find(|f| f.key == key).ok_or_else(|| user("error.changed"))?;
    let (stamp, on) = if confirm { (f.stamp.clone(), util::today()) } else if f.acted { (f.stamp.clone(), f.acted_on.clone()) } else { Default::default() };
    c.execute(
        "INSERT INTO finding_notes (project_id, key, stamp, note, acted_on) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (project_id, key) DO UPDATE SET stamp = excluded.stamp, note = excluded.note, acted_on = excluded.acted_on",
        params![book.budget.project.id, key, stamp, note, on],
    )?;
    Ok(json!({}))
}

pub fn reopen(c: &Connection, project: i64, key: &str) -> Out<Value> {
    c.execute("UPDATE finding_notes SET acted_on = '', stamp = '' WHERE project_id = ?1 AND key = ?2", params![project, key])?;
    Ok(json!({}))
}

/// Drops the notes about something that is deleted, since its id may be given out again. Gives them back for `remember`.
pub fn forget(c: &Connection, project: i64, target: &str) -> Out<Value> {
    let of = "project_id = ?1 AND (substr(key, instr(key, ':') + 1) = ?2 OR substr(key, instr(key, ':') + 1, length(?2) + 1) = ?2 || '-')";
    let notes = db::all(c, &format!("SELECT key, stamp, note, acted_on FROM finding_notes WHERE {of}"), params![project, target], |r| {
        Ok(json!({ "key": r.get::<_, String>(0)?, "stamp": r.get::<_, String>(1)?, "note": r.get::<_, String>(2)?, "acted_on": r.get::<_, String>(3)? }))
    })?;
    c.execute(&format!("DELETE FROM finding_notes WHERE {of}"), params![project, target])?;
    Ok(json!(notes))
}

pub fn remember(c: &Connection, project: i64, notes: &Value) -> Out<()> {
    for n in notes.as_array().into_iter().flatten() {
        let s = |k: &str| n[k].as_str().unwrap_or_default();
        c.execute("INSERT OR IGNORE INTO finding_notes (project_id, key, stamp, note, acted_on) VALUES (?1, ?2, ?3, ?4, ?5)", params![project, s("key"), s("stamp"), s("note"), s("acted_on")])?;
    }
    Ok(())
}

pub fn mark_look(c: &Connection, expense: i64, state: &str) -> Out<Value> {
    c.execute("UPDATE looks SET state = ?2 WHERE expense_id = ?1", params![expense, state])?;
    Ok(json!({}))
}

// ---------- the rules themselves ----------
fn first_value(rule: &str, say: Say) -> Value {
    match rule {
        "carry" => json!({ "months": 1 }),
        "needs_approval" => json!({ "percent": 30 }),
        "number" => json!({ "digits": 24 }),
        "quotes" => json!({ "from": 10_000_000, "count": 2 }),
        "sector" => json!({ "words": say.list("sector_words") }),
        "docs" => {
            let row = |item: &str, label: &str, from: i64| json!({ "item": item, "label": label, "from": from });
            json!({ "rows": [row("", "approval", 0), row("210-01", "quote", 0), row("210-14", "quote", 0), row("210-14", "result", 0), row("", "contract", 10_000_000)] })
        }
        _ => json!({}),
    }
}

/// A new project starts with every rule on and none confirmed.
pub fn seed(c: &Connection, project: i64, say: Say) -> Out<()> {
    for (rule, _) in RULES {
        c.execute("INSERT INTO rules (project_id, rule, value) VALUES (?1, ?2, ?3)", params![project, rule, first_value(rule, say).to_string()])?;
    }
    Ok(())
}

fn rules(c: &Connection, project: i64) -> Out<HashMap<&'static str, Rule>> {
    let rows = db::all(c, "SELECT rule, rev, \"on\", confirmed, value, basis FROM rules WHERE project_id = ?1", [project], |r| {
        Ok((r.get::<_, String>(0)?, Rule { rev: r.get(1)?, on: r.get(2)?, confirmed: r.get(3)?, value: parse(&r.get::<_, String>(4)?), basis: r.get(5)? }))
    })?;
    Ok(rows.into_iter().filter_map(|(k, r)| Some((RULES.iter().find(|(n, _)| *n == k)?.0, r))).collect())
}

pub fn percent(c: &Connection, project: i64) -> Out<i64> {
    Ok(rules(c, project)?.get("needs_approval").and_then(|r| r.value["percent"].as_i64()).unwrap_or(30))
}

/// The items a document rule can be about: every line of the budget, and items a rule names that are not in it.
fn doc_items(b: &Budget, all: &HashMap<&str, Rule>, say: Say) -> Vec<(String, String)> {
    let mut items = vec![(String::new(), say.t("rules.docs_all"))];
    items.extend(b.lines.iter().map(|l| (l.key(), l.item.clone())));
    let std: Vec<(String, String)> = budget::standard(say).into_iter().flat_map(|s| s.items.into_iter().chain([(s.code, s.name)])).collect();
    for r in all.get("docs").and_then(|r| r.value["rows"].as_array()).into_iter().flatten() {
        let key = r["item"].as_str().unwrap_or_default();
        if items.iter().all(|(k, _)| k != key) {
            let name = std.iter().find(|(k, _)| k == key).map_or(key, |(_, n)| n);
            items.push((key.into(), name.into()));
        }
    }
    items
}

pub fn list(c: &Connection, b: &Budget, say: Say) -> Out<Value> {
    let all = rules(c, b.project.id)?;
    let items: Vec<Value> = RULES
        .iter()
        .filter_map(|(rule, group)| all.get(rule).map(|r| json!({ "rule": rule, "group": group, "on": r.on, "confirmed": r.confirmed, "value": r.value, "basis": r.basis, "rev": r.rev })))
        .collect();
    let docs: Vec<Value> = doc_items(b, &all, say).into_iter().map(|(key, name)| json!({ "key": key, "name": name })).collect();
    Ok(json!({ "items": items, "docs_items": docs, "unconfirmed": all.values().filter(|r| r.on && r.confirmed.is_empty()).count() }))
}

/// What the model is given to read guidelines against.
pub fn for_reading(c: &Connection, b: &Budget, say: Say) -> Out<(Value, Vec<(String, String)>)> {
    let all = rules(c, b.project.id)?;
    let now: Map<String, Value> = RULES.iter().filter_map(|(k, _)| Some((k.to_string(), all.get(k)?.value.clone()))).collect();
    Ok((Value::Object(now), doc_items(b, &all, say)))
}

/// The value of a rule in the one shape it may have.
pub fn read_value(rule: &str, v: &Value) -> Out<Value> {
    let whole = |k: &str, from: i64, to: i64, error: &str| v[k].as_i64().filter(|n| (from..=to).contains(n)).ok_or_else(|| bad(error, &format!("value.{k}")));
    Ok(match rule {
        "carry" => json!({ "months": whole("months", 0, 12, "number")? }),
        "needs_approval" => json!({ "percent": whole("percent", 0, 100, "percent")? }),
        "number" => json!({ "digits": whole("digits", 1, 60, "number")? }),
        "quotes" => json!({ "from": won(&v["from"], "value.from")?, "count": whole("count", 1, 10, "number")? }),
        "sector" => {
            let mut words: Vec<String> = vec![];
            for w in strings(&v["words"]) {
                let w = text(&json!(w), 40, "value.words")?;
                if !w.is_empty() && !words.contains(&w) {
                    words.push(w);
                }
            }
            if words.len() > 300 {
                return Err(bad("long", "value.words"));
            }
            json!({ "words": words })
        }
        "docs" => {
            let mut rows = vec![];
            for (n, r) in v["rows"].as_array().into_iter().flatten().take(300).enumerate() {
                let label = pick(&r["label"], &files::LABELS, &format!("value.rows.{n}.label"))?;
                if label.is_empty() {
                    return Err(bad("required", &format!("value.rows.{n}.label")));
                }
                let row = json!({ "item": text(&r["item"], 210, &format!("value.rows.{n}.item"))?, "label": label, "from": won(&r["from"], &format!("value.rows.{n}.from"))? });
                if !rows.contains(&row) {
                    rows.push(row);
                }
            }
            json!({ "rows": rows })
        }
        _ => json!({}),
    })
}

/// A new value has to be confirmed again.
pub fn save_rule(c: &Connection, project: i64, v: &Value) -> Out<Value> {
    let all = rules(c, project)?;
    let (name, old) = all.iter().find(|(k, _)| v["rule"] == **k).ok_or_else(|| bad("choice", "rule"))?;
    if v["rev"].as_i64().is_some_and(|rev| rev != old.rev) {
        return Ok(json!({ "conflict": { "now": { "rule": name, "on": old.on, "confirmed": old.confirmed, "value": old.value, "basis": old.basis, "rev": old.rev } } }));
    }
    let value = if v["value"].is_null() { old.value.clone() } else { read_value(name, &v["value"])? };
    let basis = if v["basis"].is_null() { old.basis.clone() } else { text(&v["basis"], 5000, "basis")? };
    let confirmed = if value == old.value { old.confirmed.as_str() } else { "" };
    c.execute(
        "UPDATE rules SET rev = rev + 1, \"on\" = ?3, confirmed = ?4, value = ?5, basis = ?6 WHERE project_id = ?1 AND rule = ?2",
        params![project, name, v["on"].as_bool().unwrap_or(old.on), confirmed, value.to_string(), basis],
    )?;
    Ok(json!({}))
}

/// The rules named, or with `"all"` every rule that is on and waits.
pub fn chosen_rules(c: &Connection, project: i64, v: &Value) -> Out<Vec<&'static str>> {
    let all = rules(c, project)?;
    if *v == "all" {
        return Ok(RULES.iter().map(|(k, _)| *k).filter(|k| all.get(k).is_some_and(|r| r.on && r.confirmed.is_empty())).collect());
    }
    strings(v).iter().map(|s| RULES.iter().map(|(k, _)| *k).find(|k| k == s).ok_or_else(|| bad("choice", "rules"))).collect()
}

pub fn confirm(c: &Connection, project: i64, names: &[&str]) -> Out<Value> {
    for name in names {
        c.execute("UPDATE rules SET rev = rev + 1, \"on\" = 1, confirmed = ?3 WHERE project_id = ?1 AND rule = ?2", params![project, name, util::today()])?;
    }
    Ok(json!({}))
}

/// A budget line got another code or name: document rules about it go along.
pub fn rename_item(c: &Connection, project: i64, old: &str, new: &str) -> Out<()> {
    let Some(mut value) = rules(c, project)?.remove("docs").map(|r| r.value) else { return Ok(()) };
    for r in value["rows"].as_array_mut().into_iter().flatten().filter(|r| r["item"] == old) {
        r["item"] = json!(new);
    }
    c.execute("UPDATE rules SET value = ?2 WHERE project_id = ?1 AND rule = 'docs'", params![project, value.to_string()])?;
    Ok(())
}

// ---------- the monthly checklist ----------
const ITEMS: [&str; 21] = ["i1", "i2", "i3", "i4", "i5", "i6", "i7", "i8", "i9", "i10", "i11", "i12", "i13", "i14", "i15", "d1", "d2", "d3", "d4", "d5", "d6"];

fn month(date: &str) -> &str {
    date.get(..7).unwrap_or_default()
}

/// Rules whose findings stand next to an item.
fn item_rules(item: &str) -> &'static [&'static str] {
    match item {
        "i1" => &["none", "unclear", "number", "docs"],
        "i2" => &["holder"],
        "i5" => &["quotes"],
        "i6" => &["over"],
        "i7" => &["no_item", "before_change", "needs_approval"],
        "i9" => &["sector"],
        "i11" => &["same_evidence", "same_day"],
        _ => &[],
    }
}

/// Vendors paid in parts that each stay below the amount from which quotes are needed, and together do not.
fn paid_in_parts(of: &[&Expense], from: i64) -> (usize, Vec<i64>) {
    let mut by: HashMap<String, Vec<&Expense>> = HashMap::new();
    for e in of {
        let name = reading::vendor_key(&e.vendor);
        if !name.is_empty() && from > 0 {
            by.entry(name).or_default().push(e);
        }
    }
    by.retain(|_, v| v.len() > 1 && v.iter().all(|e| e.gross() < from) && v.iter().map(|e| e.gross()).sum::<i64>() >= from);
    let mut ids: Vec<i64> = by.values().flatten().map(|e| e.id).collect();
    ids.sort_unstable();
    (by.len(), ids)
}

pub fn checklist(c: &Connection, book: &Book, asked: &str, say: Say) -> Out<Value> {
    let project = &book.budget.project;
    let all: Vec<&Expense> = book.expenses.iter().filter(|e| !e.cancelled()).collect();
    let kept = db::all(c, "SELECT month, item, result, action, date FROM checklist WHERE project_id = ?1", [project.id], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?))
    })?;
    let mut months: Vec<String> = all.iter().filter(|e| !e.evidence.date.is_empty()).map(|e| month(&e.evidence.date).to_string()).chain(kept.iter().map(|k| k.0.clone())).collect();
    months.sort();
    months.dedup();
    let today = util::today();
    let latest = || months.iter().rev().find(|m| m.as_str() <= month(&today)).or(months.first()).cloned().unwrap_or_default();
    let now = if asked.is_empty() { latest() } else { asked.to_string() };
    let of: Vec<&Expense> = all.iter().copied().filter(|e| month(&e.evidence.date) == now && !now.is_empty()).collect();
    let here: HashSet<i64> = of.iter().map(|e| e.id).collect();
    let found = run(book, say);
    let changed: HashSet<i64> = book.budget.changes.iter().filter(|h| month(&h.date) == now).map(|h| h.id).collect();
    let rows: Vec<Value> = ITEMS
        .iter()
        .map(|item| {
            let rules = item_rules(item);
            let (mut auto, mut keys, mut ids): (Option<usize>, Vec<&str>, Vec<i64>) = (None, vec![], vec![]);
            if rules.iter().any(|r| book.active(r)) {
                let hits = found.iter().filter(|f| !f.acted && rules.contains(&f.rule) && (f.expenses.iter().any(|id| here.contains(id)) || f.change_id.is_some_and(|id| changed.contains(&id))));
                for f in hits {
                    keys.push(&f.key);
                    ids.extend(f.expenses.iter().filter(|id| here.contains(id)));
                }
                auto = Some(keys.len());
            }
            match *item {
                "i4" => {
                    let limit = |e: &Expense| match e.contract_kind.as_str() {
                        "goods" | "service" => project.limits[0],
                        "build_general" => project.limits[1],
                        "build_special" => project.limits[2],
                        "build_other" => project.limits[3],
                        _ => i64::MAX,
                    };
                    ids = of.iter().filter(|e| e.gross() > limit(e)).map(|e| e.id).collect();
                    auto = Some(ids.len());
                }
                "i8" => {
                    let (n, all) = paid_in_parts(&of, book.number("quotes", "from"));
                    (auto, ids) = (Some(n), all);
                }
                "i15" => {
                    ids = of.iter().filter(|e| e.asset).map(|e| e.id).collect();
                    auto = Some(ids.len());
                }
                _ => {}
            }
            ids.sort_unstable();
            ids.dedup();
            let k = kept.iter().find(|k| k.0 == now && k.1 == *item);
            json!({ "item": item, "auto": auto, "keys": keys, "expenses": ids, "result": k.map_or("", |k| &k.2), "action": k.map_or("", |k| &k.3) })
        })
        .collect();
    let date = kept.iter().find(|k| k.0 == now).map_or("", |k| &k.4);
    Ok(json!({ "months": months, "month": now, "date": date, "rows": rows }))
}

pub fn save_checklist(c: &Connection, project: i64, v: &Value) -> Out<Value> {
    let month = v["month"].as_str().filter(|m| calc::date(&format!("{m}-01")).is_some()).ok_or_else(|| bad("date", "month"))?;
    let date = day(&v["date"], "date")?;
    let date = if date.is_empty() { util::today() } else { date };
    for (n, r) in v["rows"].as_array().into_iter().flatten().enumerate() {
        let item = pick(&r["item"], &ITEMS, &format!("rows.{n}.item"))?;
        if item.is_empty() {
            return Err(bad("choice", &format!("rows.{n}.item")));
        }
        c.execute(
            "INSERT INTO checklist (project_id, month, item, result, action, date) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (project_id, month, item) DO UPDATE SET result = excluded.result, action = excluded.action",
            params![project, month, item, pick(&r["result"], &["fine", "need"], &format!("rows.{n}.result"))?, text(&r["action"], 500, &format!("rows.{n}.action"))?, date],
        )?;
    }
    c.execute("UPDATE checklist SET date = ?3 WHERE project_id = ?1 AND month = ?2", params![project, month, date])?;
    Ok(json!({}))
}

/// What each fund paid, for reports.
pub fn paid(all: &[&Expense]) -> Funds {
    all.iter().flat_map(|e| &e.lines).fold(Funds::default(), |f, l| calc::plus(&f, &l.left()))
}
