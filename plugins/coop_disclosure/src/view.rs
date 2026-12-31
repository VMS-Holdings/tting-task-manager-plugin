//! One filing as the screen and the tools see it: everything kept, and everything that follows from it.
use crate::business::{self, Sum};
use crate::compare::{self, Decision, Eval, Inner, Input};
use crate::items::{self, Item};
use crate::meetings::{self, Pair};
use crate::store::{self, Kept, Meeting};
use crate::{dates, rules};
use plugin_kit::Env;
use plugin_kit::rpc::Out;
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// What the readers need to know about the filing.
pub struct Ctx {
    pub kind: String,
    pub start: String,
    pub end: String,
    pub purpose: String,
    pub types: Vec<String>,
}

pub const BASICS: [&str; 8] = ["name", "founded", "trade_kind", "trade_type", "bizno", "permit", "address", "phone"];
/// Below this many members a cooperative may go without a board.
const BOARD_FROM: i64 = 10;
/// From this many days before the deadline a missing general assembly comes first.
const CLOSING_FIRST: i64 = 30;
const TODO: usize = 5;

#[derive(Debug, Clone)]
pub struct Reserve {
    pub min: Option<i64>,
    pub put: Option<i64>,
    pub short: i64,
    pub advice: bool,
    pub rate: i64,
    pub retained: Option<i64>,
    pub capital: Option<i64>,
    pub reserve: Option<i64>,
    pub capped: bool,
    pub approved_basis: bool,
}

pub struct Table {
    pub kind: String,
    pub basis: String,
    pub live: bool,
    pub ver: i64,
    pub rows: Vec<store::Business>,
    pub plan: Sum,
    pub done: Sum,
}

pub struct Step {
    pub need: usize,
    pub missing: Vec<(&'static str, String)>,
}

pub struct Paper {
    pub key: &'static str,
    pub step: i64,
    pub need: &'static str,
    pub open: &'static str,
    pub kept: Option<store::Paper>,
}
impl Paper {
    pub fn ready(&self) -> bool {
        self.kept.as_ref().is_some_and(|p| p.on && (self.open != "public" || p.cleaned))
    }
}

pub struct Check {
    pub key: &'static str,
    pub step: i64,
    pub auto: bool,
    pub ok: bool,
    pub go: String,
}
impl Check {
    /// Still to do. Some are in one of the other counts already, or are the last step itself.
    fn left(&self) -> bool {
        !self.ok && !matches!(self.key, "basics" | "members" | "resolved" | "minutes" | "texts" | "microloan" | "private" | "submitted")
    }
}

#[derive(Default)]
pub struct Counts {
    pub decide: usize,
    pub write: usize,
    pub check: usize,
    pub files: usize,
    pub checks: usize,
}

pub struct View {
    pub kept: Kept,
    pub today: String,
    pub items: BTreeMap<String, Eval>,
    pub order: Vec<(&'static str, Vec<String>)>,
    pub inner: Vec<Inner>,
    pub pairs: Vec<Pair>,
    pub tables: Vec<Table>,
    pub reserve: Reserve,
    pub steps: Vec<Step>,
    pub papers: Vec<Paper>,
    pub checks: Vec<Check>,
    pub warn: Vec<(&'static str, String)>,
    pub counts: Counts,
    pub judge: rules::Judge,
    pub members: Option<i64>,
    pub members_from: Option<&'static str>,
}

/// The items of a filing with these businesses and tables.
pub fn items_of(k: &Kept) -> Vec<Item> {
    let dividend = k.cells.get("dividend").is_some_and(|s| s.values().any(|c| c.value != 0));
    let mut all = items::list(&k.filing.kind, dividend);
    if k.filing.kind == "social" {
        for t in k.tables.iter().filter(|t| t.live) {
            all.extend(k.businesses.iter().filter(|b| b.kind == t.kind).flat_map(|b| business::items(b.id, &t.kind, &t.basis)));
        }
    }
    all
}

/// The cost of the results against the cost of sales and administration of the books. Only when one table alone is about cost.
fn spend_total(k: &Kept, items: &BTreeMap<String, Eval>) -> Option<Eval> {
    let cost: Vec<_> = k.tables.iter().filter(|t| t.live && t.basis == "cost").collect();
    let [table] = cost[..] else { return None };
    let ids: Vec<i64> = k.businesses.iter().filter(|b| b.kind == table.kind).map(|b| b.id).collect();
    let side = |side, parts: Vec<(i64, i64)>| compare::Side { side, value: parts.iter().map(|p| p.0).sum(), unit: parts.iter().map(|p| p.1).filter(|u| *u > 1).sum::<i64>().max(1), cell: None };
    let mut sides = vec![];
    if let (Some(a), Some(b)) = (items["cogs"].side(items::BOOK), items["sga"].side(items::BOOK)) {
        sides.push(side(items::BOOK, vec![(a.value, a.unit), (b.value, b.unit)]));
    }
    let done: Option<Vec<(i64, i64)>> = ids.iter().map(|id| items.get(&format!("biz.{id}.done")).and_then(|e| Some((e.used?, e.unit)))).collect();
    if let Some(done) = done.filter(|d| !d.is_empty()) {
        sides.push(side(items::RESULT, done));
    }
    let it = Item { key: "spend_total".into(), group: "business", money: true, sides: &[items::BOOK, items::RESULT], need: false, parts: &[], check: true };
    let none = vec![];
    Some(compare::settle(&it, sides, None, vec![], true, k.decisions.get("spend_total").unwrap_or(&none)))
}

fn staff_inner(items: &BTreeMap<String, Eval>) -> Vec<Inner> {
    let used = |k: &str| items.get(k).and_then(|e| e.used);
    let Some(total) = used("staff_total") else { return vec![] };
    [("staff_sex", "staff_male", "staff_female"), ("staff_contract", "staff_regular", "staff_temp"), ("staff_group", "staff_vulnerable", "staff_other")]
        .into_iter()
        .filter_map(|(key, a, b)| Some((key, used(a)? + used(b)?)))
        .filter(|(_, sum)| *sum != total)
        .map(|(key, sum)| Inner { side: items::ONLY, item: key.into(), printed: total, sum })
        .collect()
}

fn reserve(k: &Kept, items: &BTreeMap<String, Eval>, inner: &[Inner]) -> Reserve {
    let f = &k.filing;
    let approved = |key: &str| items[key].side(items::APPROVED).map(|s| s.value);
    let pick = |key: &str| items[key].used.or_else(|| approved(key));
    // A printed amount that is not the sum may hold corrections of earlier years: it counts as printed.
    let printed = inner.iter().find(|i| i.item == "retained" && i.side == items::APPROVED && items["retained"].decision.is_none()).map(|i| i.printed);
    let approved_basis = printed.is_none() && items["retained"].used.is_none();
    let retained = printed.or_else(|| pick("retained"));
    let (capital, kept, put) = (pick("capital"), pick("reserve"), pick("reserve_put"));
    let rate = rules::reserve_rate(&f.kind, f.nonprofit);
    let least = retained.map(|r| rules::reserve_min(r, rate, capital, kept));
    let min = least.map(|l| l.0);
    Reserve {
        min,
        put,
        short: min.zip(put).map_or(0, |(m, p)| (m - p).max(0)),
        advice: pick("net").is_some_and(|n| n < 0) && retained.is_some_and(|r| r > 0),
        rate,
        retained,
        capital,
        reserve: kept,
        capped: least.is_some_and(|l| l.1),
        approved_basis,
    }
}

/// How many members the duty is judged by: the decided number, also when only its kinds were decided, else the roster, else the approved report.
fn members(kind: &str, items: &BTreeMap<String, Eval>) -> (Option<i64>, Option<&'static str>) {
    if kind == "general_union" {
        let n = items.get("members_all").and_then(|e| e.used);
        return (n, n.map(|_| items::ONLY));
    }
    let e = &items["members_total"];
    let by_kind = || e.used.is_some() && items::MEMBERS.iter().any(|k| items.get(*k).is_some_and(|p| p.decision.is_some()));
    if e.decision.is_some() || by_kind() {
        return (e.used, Some("decided"));
    }
    for side in [items::ROSTER, items::APPROVED] {
        if let Some(s) = e.side(side) {
            return (Some(s.value), Some(side));
        }
    }
    (None, None)
}

pub fn outside(k: &Kept, m: &Meeting) -> bool {
    m.day < k.filing.start || (m.day > k.filing.end && !(m.closing_ok && m.assembly()))
}

impl View {
    pub fn load(c: &Connection, id: i64, today: &str) -> Out<View> {
        Ok(Self::of(store::kept(c, id)?, today))
    }

    pub fn of(kept: Kept, today: &str) -> View {
        let list = items_of(&kept);
        let (mut items, mut inner) = compare::run(&Input { items: &list, cells: &kept.cells, decisions: &kept.decisions });
        inner.extend(staff_inner(&items));
        let mut order: Vec<(&'static str, Vec<String>)> = vec![];
        for group in ["closing", "people", "business", "staff"] {
            let keys: Vec<String> = list.iter().filter(|i| i.group == group).map(|i| i.key.clone()).collect();
            if !keys.is_empty() {
                order.push((group, keys));
            }
        }
        if kept.filing.kind == "social" && let Some(e) = spend_total(&kept, &items) {
            if let Some((_, keys)) = order.iter_mut().find(|(g, _)| *g == "business") {
                keys.push("spend_total".into());
            }
            items.insert("spend_total".into(), e);
        }
        let pairs = meetings::pairs(&kept.meetings, kept.filing.no_board);
        let tables = tables(&kept, &items);
        let reserve = reserve(&kept, &items, &inner);
        let (members, members_from) = members(&kept.filing.kind, &items);
        let judge = rules::judge(&kept.filing.kind, members, items["capital"].side(items::APPROVED).map(|s| s.value));
        let mut v = View {
            today: today.into(), items, order, inner, pairs, tables, reserve, steps: vec![], papers: vec![], checks: vec![], warn: vec![],
            counts: Counts::default(), judge, members, members_from, kept,
        };
        v.papers = v.make_papers();
        v.steps = v.make_steps();
        v.warn = v.make_warn();
        v.checks = v.make_checks();
        v.counts = v.count();
        v
    }

    pub fn used(&self, key: &str) -> Option<i64> {
        self.items.get(key).and_then(|e| e.used)
    }
    pub fn has(&self, key: &str) -> bool {
        self.kept.texts.get(key).is_some_and(|t| !t.value.is_empty())
    }
    pub fn text(&self, key: &str) -> &str {
        self.kept.texts.get(key).map_or("", |t| &t.value)
    }
    fn live(&self) -> impl Iterator<Item = &Table> {
        self.tables.iter().filter(|t| t.live && self.kept.filing.kind == "social")
    }
    fn enough(&self, part: fn(&Table) -> &Sum) -> Option<bool> {
        business::enough(&self.live().map(|t| part(t).clone()).collect::<Vec<_>>())
    }
    pub fn plan_ok(&self) -> Option<bool> {
        self.enough(|t| &t.plan)
    }
    pub fn done_ok(&self) -> Option<bool> {
        self.enough(|t| &t.done)
    }
    fn done_nothing(&self) -> bool {
        self.live().any(|t| t.done.nothing())
    }
    pub fn unmet_needed(&self) -> bool {
        self.done_ok() == Some(false) || self.done_nothing()
    }
    /// The assembly that approved the plan or the closing. The list of activities comes before the minutes.
    pub fn approval(&self, plan: bool) -> Option<&Meeting> {
        let of = |side: &str| self.kept.meetings.iter().find(|m| m.side == side && m.assembly() && if plan { m.plan_ok } else { m.closing_ok });
        of("activity").or_else(|| of("minutes"))
    }
    fn closing_early(&self) -> bool {
        self.approval(false).is_some_and(|m| m.day <= self.kept.filing.end)
    }
    pub fn due(&self) -> String {
        rules::due(&self.kept.filing.end)
    }
    pub fn left(&self) -> i64 {
        dates::between(&self.today, &self.due())
    }
    pub fn closing_first(&self) -> bool {
        !self.kept.filing.locked() && self.judge.verdict != "no" && self.kept.filing.end < self.today && self.left() <= CLOSING_FIRST && self.approval(false).is_none()
    }
    pub fn can_no_board(&self) -> bool {
        self.used("members_total").or(self.members.filter(|_| self.kept.filing.kind != "general_union")).is_some_and(|n| n < BOARD_FROM)
    }
    pub fn no_dividend(&self) -> bool {
        let f = &self.kept.filing;
        !items::is_general(&f.kind) && (f.kind != "mixed_union" || f.nonprofit)
    }

    fn make_papers(&self) -> Vec<Paper> {
        let f = &self.kept.filing;
        let mut all = vec![("bylaws", 1, "must", "public"), ("closing_report", 2, "must", "public"), ("statements", 2, "must", "public"), ("minutes_plan", 3, "must", "private"), ("minutes_closing", 3, "must", "private")];
        if !f.no_board {
            all.push(("minutes_board", 3, "advised", "unknown"));
        }
        if f.kind == "social" {
            all.push(("evidence", 4, "advised", "private"));
            if self.text("microloan") == "yes" {
                all.push(("microloan_report", 4, "must", "unknown"));
            }
        }
        all.into_iter().map(|(key, step, need, open)| Paper { key, step, need, open, kept: self.kept.papers.get(key).cloned() }).collect()
    }

    fn make_steps(&self) -> Vec<Step> {
        let missing_text = |keys: &[&str]| keys.iter().filter(|k| !self.has(k)).map(|k| ("text", k.to_string())).collect::<Vec<_>>();
        let missing_item = |keys: &[&str]| keys.iter().filter(|k| self.used(k).is_none()).map(|k| ("item", k.to_string())).collect::<Vec<_>>();
        let mut one = missing_text(&BASICS);
        if self.kept.officers.is_empty() {
            one.push(("officers", String::new()));
        }
        one.extend(missing_item(&["members_total"]));
        if items::STAFF.iter().any(|k| self.used(k).is_none()) {
            one.push(("staff", String::new()));
        }
        let money = ["debt", "equity", "capital", "reserve", "reserve_put"];
        let three = [("plan", true), ("closing", false)].into_iter().filter(|(_, plan)| self.approval(*plan).is_none()).map(|(k, _)| ("meeting", k.to_string())).collect();
        let (need, four);
        if self.kept.filing.kind == "social" {
            let texts: &[&str] = if self.unmet_needed() { &["microloan", "unmet"] } else { &["microloan"] };
            let rows: Vec<String> = self.live().flat_map(|t| &t.rows).flat_map(|b| [format!("biz.{}.plan", b.id), format!("biz.{}.done", b.id)]).collect();
            let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
            need = texts.len() + rows.len();
            four = [missing_text(texts), missing_item(&rows)].concat();
        } else {
            need = 2;
            four = missing_text(&["plan", "result"]);
        }
        vec![
            Step { need: BASICS.len() + 3, missing: one },
            Step { need: money.len(), missing: missing_item(&money) },
            Step { need: 2, missing: three },
            Step { need, missing: four },
        ]
    }

    fn make_warn(&self) -> Vec<(&'static str, String)> {
        let mut out: Vec<(&'static str, String)> = self.items.values().filter(|e| e.status == "check").map(|e| ("item", e.item.key.clone())).collect();
        let mut days: Vec<String> = self.kept.meetings.iter().filter(|m| outside(&self.kept, m) && !(m.kind == "board" && self.kept.filing.no_board)).map(|m| format!("{}/{}", m.kind, m.day)).collect();
        days.sort();
        days.dedup();
        out.extend(days.into_iter().map(|d| ("outside", d)));
        if self.closing_early() {
            out.push(("closing_early", "closing_early".into()));
        }
        if self.kept.filing.no_board && !self.can_no_board() {
            out.push(("board", "board".into()));
        }
        if self.no_dividend() && self.items.contains_key("dividend") {
            out.push(("dividend", "dividend".into()));
        }
        out
    }

    fn make_checks(&self) -> Vec<Check> {
        let f = &self.kept.filing;
        let general = items::is_general(&f.kind);
        let mut out: Vec<Check> = vec![];
        let auto = |out: &mut Vec<Check>, key, step, ok, go: &str| out.push(Check { key, step, auto: true, ok, go: go.into() });
        let person = |out: &mut Vec<Check>, key, step| out.push(Check { key, step, auto: false, ok: self.kept.checks.contains(key), go: "files".into() });
        let count = |post: &str| self.kept.officers.iter().filter(|o| o["post"] == post).count();
        let organs: Vec<&str> = self.text("organs").split(',').collect();
        auto(&mut out, "basics", 1, BASICS.iter().all(|k| self.has(k)), "items/1");
        person(&mut out, "founded", 1);
        person(&mut out, "purpose", 1);
        auto(&mut out, "organs", 1, organs.contains(&"general") && (f.no_board || organs.contains(&"board")), "items/1");
        auto(&mut out, "officers", 1, count("chair") == 1 && count("chair") + count("director") >= 3 && count("auditor") >= 1, "items/1");
        let people = ["members_total"].iter().chain(items::MEMBERS.iter()).filter_map(|k| self.items.get(*k)).all(|e| !e.undecided() && (e.status != "derived" || e.used.is_some()));
        auto(&mut out, "members", 1, people && self.used("members_total").is_some(), "compare/members_total");
        auto(&mut out, "staff", 1, items::STAFF.iter().all(|k| self.used(k).is_some()) && !self.inner.iter().any(|i| i.side == items::ONLY), "items/1");
        if general {
            auto(&mut out, "dividend", 1, self.used("dividend").is_some(), "items/1");
        }
        let undecided = self.items.values().find(|e| e.undecided()).map(|e| e.item.key.clone());
        auto(&mut out, "resolved", 2, undecided.is_none(), &undecided.map_or("compare".into(), |k| format!("compare/{k}")));
        let r = &self.reserve;
        auto(&mut out, "reserve", 2, r.min.is_some() && r.put.is_some() && (r.short == 0 || r.advice), "compare/reserve_put");
        person(&mut out, "nonop", 2);
        person(&mut out, "form", 2);
        // The number of people is counted from a roster, which has no single line to point at.
        let bare = self.items.values().find(|e| e.sides.iter().filter_map(|s| Some((s.side, s.cell.as_ref()?))).any(|(side, c)| if side == items::ROSTER { c.doc.is_empty() } else { c.spot.is_empty() })).map(|e| e.item.key.clone());
        let bare_at = bare.as_deref().map_or("compare".into(), |k| if k.starts_with("staff_") { "items/1".into() } else { format!("compare/{k}") });
        auto(&mut out, "spots", 2, bare.is_none() && !self.kept.cells.is_empty(), &bare_at);
        let named = |plan| self.approval(plan).is_some_and(|m| matches!(m.note.as_str(), "regular" | "special"));
        auto(&mut out, "meetings", 3, named(true) && named(false), "items/3");
        auto(&mut out, "minutes", 3, !self.pairs.is_empty() && !self.pairs.iter().any(Pair::open), "compare");
        person(&mut out, "sealed", 3);
        if f.kind != "social" {
            auto(&mut out, "texts", 4, self.has("plan") && self.has("result"), "items/4");
        }
        if general {
            for key in ["must_edu", "must_coop", "must_pr"] {
                person(&mut out, key, 4);
            }
        } else {
            person(&mut out, "community", 4);
        }
        if f.kind == "social" {
            let plans: Vec<&Eval> = self.items.iter().filter(|(k, _)| k.ends_with(".plan")).map(|(_, e)| e).collect();
            auto(&mut out, "plan_match", 4, !plans.is_empty() && plans.iter().all(|e| matches!(e.status, "same" | "decided")), "compare");
            auto(&mut out, "ratio", 4, self.done_ok() == Some(true) || (self.unmet_needed() && self.has("unmet")), "items/4");
            if self.live().any(|t| t.kind == "entrusted") {
                person(&mut out, "entrusted", 4);
            }
            auto(&mut out, "microloan", 4, self.has("microloan"), "items/4");
        }
        auto(&mut out, "private", 5, self.papers.iter().filter(|p| p.open == "public").all(|p| p.kept.as_ref().is_some_and(|k| k.cleaned)), "files");
        auto(&mut out, "submitted", 5, f.locked(), "files");
        out
    }

    /// Needed and in no source at all. What only waits for a decision is counted there.
    pub fn to_write(&self, step: &Step) -> usize {
        step.missing.iter().filter(|(what, key)| *what != "item" || self.items.get(key).is_none_or(|e| e.status == "empty")).count()
    }

    fn count(&self) -> Counts {
        Counts {
            decide: self.items.values().filter(|e| e.undecided()).count() + self.pairs.iter().filter(|p| p.open()).count(),
            write: self.steps.iter().map(|s| self.to_write(s)).sum(),
            check: self.warn.len(),
            files: self.papers.iter().filter(|p| p.need == "must" && !p.ready()).count(),
            checks: self.checks.iter().filter(|c| c.left()).count(),
        }
    }

    pub fn finished(&self) -> bool {
        let c = &self.counts;
        c.decide + c.write + c.check + c.files + c.checks == 0
    }

    pub fn todo(&self) -> Vec<Value> {
        let line = |what: &str, key: Option<&str>, diff: Option<i64>, n: usize, step: Option<usize>, go: String| json!({ "what": what, "key": key, "diff": diff, "n": n, "step": step, "go": go });
        let mut out = vec![];
        if self.closing_first() {
            out.push(line("closing_first", None, None, 1, Some(3), "items/3".into()));
        }
        let mut open: Vec<&Eval> = self.items.values().filter(|e| e.undecided()).collect();
        open.sort_by_key(|e| (!e.item.money, std::cmp::Reverse(e.diff.unwrap_or(0).abs())));
        out.extend(open.iter().map(|e| line("item", Some(&e.item.key), e.diff, 1, None, format!("compare/{}", e.item.key))));
        out.extend(self.pairs.iter().filter(|p| p.open()).map(|p| line("pair", Some(&format!("{}/{}", p.kind, p.day)), None, 1, Some(3), format!("compare/{}", pair_key(p)))));
        if let Some(step) = self.steps.iter().position(|s| self.to_write(s) > 0) {
            out.push(line("write", None, None, self.counts.write, Some(step + 1), format!("items/{}", step + 1)));
        }
        let looked = self.warn.iter().filter(|w| w.0 == "item").count();
        for (what, key) in &self.warn {
            let go = match *what {
                "item" => format!("compare/{key}"),
                "board" | "outside" | "closing_early" => "items/3".into(),
                _ => "compare/dividend".into(),
            };
            if *what != "item" || looked == 1 {
                out.push(line("check", Some(if *what == "outside" { "outside" } else { key }), None, 1, None, go));
            }
        }
        if looked > 1 {
            out.push(line("check", None, None, looked, None, "compare".into()));
        }
        if self.counts.files > 0 {
            out.push(line("files", None, None, self.counts.files, None, "files".into()));
        }
        if self.counts.checks > 0 {
            out.push(line("checks", None, None, self.counts.checks, None, "files".into()));
        }
        out.truncate(TODO);
        out
    }

    pub fn fixed(&self) -> Vec<String> {
        let mut all: Vec<String> = self.kept.revisions.iter().flat_map(|r| r.2.clone()).collect();
        all.sort();
        all.dedup();
        all
    }

    pub fn judge_json(&self, told: bool) -> Value {
        let approved = self.items["members_total"].side(items::APPROVED).map(|s| s.value);
        let differs = self.members_from == Some(items::ROSTER) && approved.is_some_and(|a| (a >= rules::MEMBERS_FROM) != self.members.is_some_and(|m| m >= rules::MEMBERS_FROM));
        json!({ "verdict": self.judge.verdict, "why": self.judge.why, "missing": self.judge.missing, "members": self.members, "members_from": self.members_from,
            "capital": self.items["capital"].side(items::APPROVED).map(|s| s.value), "approved_differs": items::is_general(&self.kept.filing.kind) && differs, "tell_office": told })
    }

    pub fn json(&self, env: &Env, tell_office: bool) -> Value {
        let k = &self.kept;
        let f = &k.filing;
        let fixed = self.fixed();
        let due = self.due();
        let mut out = f.json();
        let sum = |s: &Sum| json!({ "main": s.main, "other": s.other, "total": s.total(), "tenths": s.tenths(), "ok": s.ok(), "blank": s.blank });
        let r = &self.reserve;
        let live = self.live().count();
        let more = json!({
            "late": if f.submitted_on.is_empty() { 0 } else { dates::between(&due, &f.submitted_on).max(0) },
            "can_no_board": self.can_no_board(),
            "judge": self.judge_json(tell_office),
            "due": rules::due_json(&f.end, &self.today),
            "timeline": { "end": f.end, "closing": self.approval(false).map(|m| &m.day), "today": self.today, "due": due },
            "closing_first": self.closing_first(),
            "name": self.text("name"),
            "texts": k.texts.iter().map(|(key, t)| (key.clone(), t.json())).collect::<Map<_, _>>(),
            "officers": k.officers,
            "records": k.records,
            "items": self.items.iter().map(|(key, e)| (key.clone(), eval_json(e, fixed.contains(key)))).collect::<Map<_, _>>(),
            "order": self.order.iter().map(|(group, items)| json!({ "group": group, "items": items })).collect::<Vec<_>>(),
            "inner": self.inner.iter().map(|i| json!({ "side": i.side, "item": i.item, "printed": i.printed, "sum": i.sum, "diff": i.printed - i.sum })).collect::<Vec<_>>(),
            "reserve": { "min": r.min, "put": r.put, "short": r.short, "advice": r.advice, "rate": r.rate, "retained": r.retained, "capital": r.capital, "reserve": r.reserve,
                "capped": r.capped, "approved_basis": r.approved_basis, "no_cap": r.capital.is_none() || r.reserve.is_none() },
            "meetings": k.meetings.iter().map(|m| { let mut j = m.json(); j["outside"] = json!(outside(k, m)); j }).collect::<Vec<_>>(),
            "pairs": self.pairs.iter().map(|p| json!({ "kind": p.kind, "day": p.day, "minutes": p.minutes, "activity": p.activity, "state": p.state, "fields": p.fields })).collect::<Vec<_>>(),
            "approvals": { "plan": self.approval(true).map(|m| m.id), "closing": self.approval(false).map(|m| m.id), "closing_early": self.closing_early() },
            "tables": self.tables.iter().map(|t| json!({ "type": t.kind, "basis": t.basis, "live": t.live, "money": business::is_money(&t.basis), "ver": t.ver,
                "rows": t.rows.iter().map(|b| json!({ "id": b.id, "main": b.main, "name": b.name, "ver": b.ver })).collect::<Vec<_>>(), "plan": sum(&t.plan), "done": sum(&t.done) })).collect::<Vec<_>>(),
            "ratio": (live > 0).then(|| json!({ "plan": { "ok": self.plan_ok() }, "done": { "ok": self.done_ok(), "none": self.done_nothing() }, "many": live > 1 })),
            "unmet_needed": self.unmet_needed(),
            "attachments": self.papers.iter().map(|p| { let a = p.kept.clone().unwrap_or_default(); json!({ "key": p.key, "step": p.step, "need": p.need, "open": p.open, "ready": p.ready(),
                "on": a.on, "file": a.file, "cleaned": a.cleaned, "note": a.note, "ver": p.kept.as_ref().map(|a| a.ver) }) }).collect::<Vec<_>>(),
            "checks": self.checks.iter().map(|c| json!({ "key": c.key, "step": c.step, "auto": c.auto, "ok": c.ok, "go": c.go, "left": c.left() })).collect::<Vec<_>>(),
            "steps": self.steps.iter().enumerate().map(|(n, s)| json!({ "step": n + 1, "filled": s.need - s.missing.len(), "need": s.need,
                "missing": s.missing.iter().map(|(what, key)| json!({ "what": what, "key": key })).collect::<Vec<_>>() })).collect::<Vec<_>>(),
            "counts": self.counts_json(),
            "todo": self.todo(),
            "done": self.finished(),
            "warn": self.warn.iter().map(|(what, key)| json!({ "what": what, "key": key })).collect::<Vec<_>>(),
            "offers": offers_json(env, &k.offers),
            "revisions": k.revisions.iter().map(|(day, reason, changed)| json!({ "day": day, "reason": reason, "changed": changed })).collect::<Vec<_>>(),
            "fixed": fixed,
        });
        if let (Value::Object(out), Value::Object(more)) = (&mut out, more) {
            out.extend(more);
        }
        out
    }

    pub fn counts_json(&self) -> Value {
        let c = &self.counts;
        json!({ "decide": c.decide, "write": c.write, "check": c.check, "files": c.files, "checks": c.checks })
    }
}

/// With the name of the plugin it came from.
pub fn offers_json(env: &Env, offers: &[Value]) -> Vec<Value> {
    let name = |o: &Value| env.texts.t(&env.lang, &format!("offer.{}", o["plugin"].as_str().unwrap_or_default()), &[]);
    offers.iter().map(|o| { let mut with = o.clone(); with["plugin_name"] = json!(name(o)); with }).collect()
}

pub fn pair_key(p: &Pair) -> String {
    let id = |id: Option<i64>| id.map_or(String::new(), |n| n.to_string());
    format!("pair-{}-{}", id(p.minutes), id(p.activity))
}

fn tables(k: &Kept, items: &BTreeMap<String, Eval>) -> Vec<Table> {
    k.tables
        .iter()
        .map(|t| {
            let rows: Vec<store::Business> = k.businesses.iter().filter(|b| b.kind == t.kind).cloned().collect();
            let sum = |part: &str| Sum::of(&rows.iter().map(|b| (b.id, b.main, items.get(&format!("biz.{}.{part}", b.id)).and_then(|e| e.used))).collect::<Vec<_>>());
            Table { kind: t.kind.clone(), basis: t.basis.clone(), live: t.live, ver: t.ver, plan: sum("plan"), done: sum("done"), rows }
        })
        .collect()
}

fn decision_json(d: &Decision) -> Value {
    json!({ "side": d.side, "value": d.value, "reason": d.reason, "day": d.day })
}

pub fn eval_json(e: &Eval, fixed: bool) -> Value {
    let sides: Map<String, Value> = e
        .sides
        .iter()
        .map(|s| {
            let c = s.cell.clone().unwrap_or_default();
            (s.side.to_string(), json!({ "value": s.value, "unit": s.unit, "doc": c.doc, "spot": c.spot, "around": c.around, "by": c.by, "ver": s.cell.as_ref().map(|c| c.ver), "calc": s.cell.is_none() }))
        })
        .collect();
    json!({
        "group": e.item.group, "check": e.item.check, "money": e.item.money, "calc": !e.item.parts.is_empty() || e.item.key == "spend_total", "need": e.item.need, "status": e.status,
        "sides": sides, "allowed": e.item.sides, "use": e.used, "use_unit": e.unit, "kind": e.kind, "diff": e.diff,
        "hints": e.hints.iter().map(|(how, item, side)| json!({ "how": how, "item": item, "side": side })).collect::<Vec<_>>(),
        "waits": e.waits, "stamp": e.stamp, "decision": e.decision.as_ref().map(decision_json), "past": e.past.iter().map(decision_json).collect::<Vec<_>>(), "fixed": fixed,
    })
}

/// The filing meant when none is named: the person's own with the nearest deadline that is not submitted, else the newest of
/// their own, else the sample.
pub fn usual(c: &Connection) -> Out<Option<i64>> {
    let all = store::filings(c)?;
    let own = || all.iter().filter(|f| !f.sample);
    let open = own().filter(|f| !f.locked()).min_by(|a, b| rules::due(&a.end).cmp(&rules::due(&b.end)));
    Ok(open.or_else(|| own().next()).or_else(|| all.first()).map(|f| f.id))
}

/// Whether 200 members are new: the filing before had fewer, or there is none.
pub fn tell_office(c: &Connection, v: &View) -> Out<bool> {
    let f = &v.kept.filing;
    if !items::is_general(&f.kind) || v.members.is_none_or(|n| n < rules::MEMBERS_FROM) {
        return Ok(false);
    }
    let before = store::filings(c)?.into_iter().find(|o| o.sample == f.sample && o.end < f.start);
    Ok(match before {
        Some(b) => View::load(c, b.id, &v.today)?.members.is_none_or(|n| n < rules::MEMBERS_FROM),
        None => true,
    })
}
