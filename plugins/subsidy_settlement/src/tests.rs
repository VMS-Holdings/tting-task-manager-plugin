use crate::app::App;
use crate::calc::{self, Move, Needs, Settle, back, corrected, give_back, needs, payable, rate, split, split_vat};
use crate::rpc::lock;
use crate::sample::year_of;
use crate::tools;
use crate::{LANGS, util};
use base64::Engine;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::ops::Deref;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

struct Desk(Arc<App>);

impl Deref for Desk {
    type Target = App;
    fn deref(&self) -> &App {
        &self.0
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.data());
    }
}

impl Desk {
    fn new() -> Self {
        Self::speaking("ko")
    }

    fn speaking(lang: &str) -> Self {
        let app = App::test(lang);
        app.db().unwrap();
        Desk(app)
    }

    fn sample() -> Self {
        let a = Self::new();
        a.ok("sample.load", json!({}));
        a
    }

    fn data(&self) -> PathBuf {
        self.env().data
    }

    fn ok(&self, name: &str, args: Value) -> Value {
        self.call(name, &args).unwrap_or_else(|e| panic!("{name} {args}: {}", e.1))
    }

    fn no(&self, name: &str, args: Value) -> String {
        match self.call(name, &args) {
            Ok(v) => panic!("{name} went through: {v}"),
            Err(e) => e.1,
        }
    }

    fn rev(&self) -> i64 {
        n(&self.ok("rev", json!({}))["rev"])
    }

    fn answers(&self, f: impl Fn(&Value) -> Result<Value, String> + Send + Sync + 'static) {
        *lock(&self.host.stand_in) = Some(Arc::new(f));
    }

    fn off(&self) {
        self.answers(|_| Err("off".into()));
    }

    /// A project of 10,000,000 in 6:2:2 with two lines of 5,000,000, all checks confirmed.
    fn project(taxed: bool) -> (Self, [i64; 2]) {
        let a = Self::new();
        a.ok("project.save", json!({ "name": "사업", "year": 2026, "start": "2026-03-01", "end": "2026-12-31", "taxed": taxed, "funds": [
            { "kind": "national", "total": 6_000_000 }, { "kind": "metro", "total": 2_000_000 }, { "kind": "own", "total": 2_000_000 }] }));
        let base = json!({ "national": 3_000_000, "metro": 1_000_000, "own": 1_000_000 });
        let ids = a.ok("budget.save", json!({ "lines": [{ "code": "210-01", "category": "운영비", "item": "일반수용비", "base": base }, { "code": "220-01", "category": "여비", "item": "국내여비", "base": base }] }));
        a.ok("rule.confirm", json!({ "rules": "all" }));
        (a, [n(&ids["ids"][0]), n(&ids["ids"][1])])
    }

    fn spend(&self, line: i64, date: &str, supply: i64, vat: i64) -> i64 {
        self.save(json!({ "purpose": format!("용도 {supply}"), "vendor": format!("거래처 {date}"), "evidence": { "kind": "etax", "number": digits(date, supply), "date": date }, "lines": [{ "line_id": line, "supply": supply, "vat": vat, "auto": true }] }))
    }

    fn save(&self, e: Value) -> i64 {
        n(&self.ok("expense.save", json!({ "expense": e }))["id"])
    }

    fn get(&self, id: i64) -> Value {
        self.ok("expense", json!({ "id": id }))["expense"].clone()
    }

    fn found(&self) -> BTreeMap<String, usize> {
        let mut out = BTreeMap::new();
        for f in self.findings() {
            *out.entry(f["rule"].as_str().unwrap().to_string()).or_default() += 1;
        }
        out
    }

    fn findings(&self) -> Vec<Value> {
        self.ok("check", json!({}))["groups"].as_array().unwrap().iter().flat_map(|g| g["findings"].as_array().unwrap().clone()).collect()
    }

    fn finding(&self, rule: &str) -> Option<Value> {
        self.findings().into_iter().find(|f| f["rule"] == rule)
    }

    fn drop_file(&self, name: &str, text: &str) -> i64 {
        let dir = self.data().join("drops").join(util::batch());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("x"), text).unwrap();
        n(&self.ok("file.take", json!({ "items": [{ "name": name, "path": dir.join("x") }] }))["files"][0]["id"])
    }

    fn tool(&self, name: &str, args: Value) -> Value {
        tools::call(self, &format!("subsidy_settlement_{name}"), &args, None, false).unwrap_or_else(|e| panic!("{name} {args}: {}", e.1))
    }

    fn act(&self, tool: &str, args: Value) -> Result<Value, String> {
        tools::call(self, &format!("subsidy_settlement_{tool}"), &args, None, false).map_err(|e| e.1)
    }

    /// The card, then the work with the card's stamp.
    fn card(&self, tool: &str, args: Value) -> Value {
        let tool = &format!("subsidy_settlement_{tool}");
        let card = tools::card(self, tool, &args, "ko").unwrap_or_else(|e| panic!("card {args}: {}", e.1));
        assert!(!card["title"].as_str().unwrap().is_empty() && !card["title"].as_str().unwrap().starts_with("card."), "{card}");
        tools::call(self, tool, &args, Some(&card["stamp"]), false).unwrap_or_else(|e| panic!("{args}: {}", e.1));
        card
    }
}

fn n(v: &Value) -> i64 {
    v.as_i64().unwrap_or_else(|| panic!("not a number: {v}"))
}

fn digits(date: &str, n: i64) -> String {
    format!("{}{n:016}", date.replace('-', ""))
}

fn len(v: &Value) -> usize {
    v.as_array().map_or(0, Vec::len)
}

// ---------- the sums of the spec ----------
#[test]
fn vat_and_payable() {
    assert_eq!((payable(true, 100_000, 10_000), payable(false, 100_000, 10_000)), (100_000, 110_000));
    for (total, want) in [(110_000, (100_000, 10_000)), (333_333, (303_030, 30_303)), (0, (0, 0)), (1, (1, 0))] {
        assert_eq!(split_vat(total), want);
    }
}

#[test]
fn dividing_over_the_funds() {
    let by = [6, 2, 0, 0, 0, 2];
    assert_eq!(split(1_000_001, &by, 1), Some([600_001, 200_000, 0, 0, 0, 200_000]));
    assert_eq!(split(1_000_009, &by, 10), Some([600_009, 200_000, 0, 0, 0, 200_000]));
    assert_eq!(split(0, &by, 1), Some([0; 6]));
    assert_eq!(split(1, &[1, 1, 1], 1), Some([1, 0, 0]));
    assert_eq!(split(1, &[0, 0, 0], 1), None);
    // The most the entry takes in one amount, over the largest budget.
    assert_eq!(split(crate::rpc::WON_MAX, &[crate::rpc::WON_MAX; 3], 1).map(|p| p.iter().sum::<i64>()), Some(crate::rpc::WON_MAX));
}

#[test]
fn giving_back_over_the_funds() {
    assert_eq!(give_back(200_000, &[300_000, 100_000, 0, 0, 0, 100_000]), [120_000, 40_000, 0, 0, 0, 40_000]);
    assert_eq!(give_back(2, &[1, 1, 0, 0, 0, 1]), [1, 1, 0, 0, 0, 0]);
    assert_eq!(give_back(500_000, &[300_000, 100_000, 0, 0, 0, 100_000]), [300_000, 100_000, 0, 0, 0, 100_000]);
}

#[test]
fn rates_and_dates() {
    assert_eq!(rate(13_100_000, 12_000_000), Some(109.2));
    assert_eq!(rate(46_000_000, 50_000_000), Some(92.0));
    assert_eq!((rate(1, 0), rate(0, 10)), (None, Some(0.0)));
    for (day, months, want) in [("2026-12-31", 2, "2027-02-28"), ("2027-12-31", 2, "2028-02-29"), ("2026-12-31", 1, "2027-01-31"), ("2027-01-31", 1, "2027-02-28"), ("2028-02-29", 1, "2028-03-29"), ("2026-12-31", 0, "2026-12-31")] {
        assert_eq!(calc::add_months(day, months), want);
    }
    assert!(calc::date("2026-02-30").is_none());
    for (today, want) in [("2026-03-01", 2026), ("2026-02-28", 2025), ("2026-01-01", 2025), ("2026-12-31", 2026)] {
        assert_eq!(year_of(today), want);
    }
}

#[test]
fn when_a_change_needs_approval() {
    let moves = |to: i64, from: i64| {
        let m = |category, item, before, delta| Move { category, item, before, delta };
        vec![m("운영비", "가", 11_000_000, to), m("운영비", "나", 15_000_000, -from), m("여비", "다", 4_000_000, 0)]
    };
    assert_eq!(needs(&moves(7_800_000, 7_800_000), 30), None);
    assert!(matches!(needs(&moves(7_800_001, 7_800_001), 30), Some(Needs::Percent { .. })));
    assert!(matches!(needs(&moves(1, 0), 30), Some(Needs::Category(_))));
    let mut new = moves(0, 1);
    new.push(Move { category: "운영비", item: "라", before: 0, delta: 1 });
    assert!(matches!(needs(&new, 30), Some(Needs::NewItem(i)) if i == "라"));
}

#[test]
fn money_to_give_back() {
    let s = Settle { interest: 50_000, ..Default::default() };
    let plan = [30_000_000, 10_000_000, 10_000_000];
    let b = back(&plan, 46_000_000, &s);
    assert_eq!((b.left, b.target, b.parts), (4_000_000, 4_050_000, Some([2_430_000, 810_000, 810_000])));
    let over = back(&plan, 50_500_000, &Settle::default());
    assert_eq!((over.target, over.parts), (-500_000, None));
    assert_eq!(back(&[0; 3], 0, &s).parts, None);
    assert_eq!(back(&[1, 1, 0], 1, &Settle::default()).parts, Some([1, 0, 0]));
    let carried = Settle { income: 10, carry_in: 100, carry_in_used: 40, carry_out: 30, ..Default::default() };
    assert_eq!(back(&[100, 0, 0], 50, &carried).target, 90);
    let fixed = corrected(&[30_000_000, 10_000_000, 0, 0, 0, 5], &[28_000_000, 9_000_000, 0, 0, 0, 7]).unwrap();
    assert_eq!(fixed[..2], [27_750_000, 9_250_000]);
    assert_eq!(corrected(&[0, 0, 0, 0, 0, 5], &[0; 6]), None);
}

// ---------- the sample ----------
#[test]
fn the_sample_adds_up() {
    let a = Desk::sample();
    let b = a.ok("budget", json!({}));
    assert_eq!((n(&b["total"]["before"]) + n(&b["total"]["submitted"]), n(&b["total"]["left"]), &b["total"]["rate"]), (46_000_000, 4_000_000, &json!(92.0)));
    let by: BTreeMap<&str, i64> = b["lines"].as_array().unwrap().iter().map(|l| (l["code"].as_str().unwrap(), n(&l["before"]) + n(&l["submitted"]))).collect();
    assert_eq!(by, BTreeMap::from([("110-01", 18_400_000), ("210-01", 13_100_000), ("210-07", 11_000_000), ("220-01", 3_500_000)]));
    let back = a.ok("report", json!({ "kind": "back" }));
    assert_eq!((&back["target"], &back["parts"]), (&json!(4_050_000), &json!({ "grant": 2_430_000, "local": 810_000, "own": 810_000 })));

    let want = [("over", 1), ("before_change", 1), ("period", 1), ("vat", 1), ("gap", 1), ("withholding", 1), ("none", 1), ("unclear", 1), ("number", 1), ("docs", 2), ("quotes", 1), ("same_evidence", 1), ("same_day", 1), ("holder", 1), ("sector", 1)];
    assert_eq!(a.found(), want.map(|(k, n)| (k.to_string(), n)).into());
    let of = |rule: &str| a.finding(rule).map(|f| (f["amount"].clone(), f["expenses"].as_array().unwrap().iter().map(|e| n(&e["id"])).collect::<Vec<_>>())).unwrap();
    assert_eq!(of("over").0, 1_100_000);
    for (rule, amount, ids) in [("vat", 81_818, vec![30]), ("gap", 45_000, vec![22]), ("same_evidence", 600_000, vec![26, 27]), ("before_change", 9_100_000, vec![29]), ("period", 900_000, vec![32])] {
        assert_eq!(of(rule), (json!(amount), ids), "{rule}");
    }
    let s = a.ok("state", json!({}));
    assert_eq!(s["counts"], json!({ "need": 16, "acted": 0, "unconfirmed": 0, "active": 20, "rules": 20, "fix": 1 }));
    let state = |id: i64| a.get(id)["state"].clone();
    assert_eq!([state(30), state(31), state(10), state(19), state(24)], ["submitted", "ready", "draft", "draft", "ready"]);

    // Files are there and no two are the same.
    let files = a.ok("files", json!({}))["items"].as_array().unwrap().clone();
    assert!(files.iter().all(|f| f["missing_on_disk"] == false));
    let on_disk: std::collections::HashSet<Vec<u8>> = std::fs::read_dir(a.data().join("files")).unwrap().map(|f| std::fs::read(f.unwrap().path()).unwrap()).collect();
    assert_eq!(on_disk.len(), files.len());

    assert_eq!(a.ok("sample.load", json!({}))["added"], false);
    a.ok("project.save", json!({ "name": "내 것", "start": "2026-01-01", "end": "2026-12-31", "taxed": true, "funds": [] }));
    a.ok("sample.clear", json!({}));
    let s = a.ok("state", json!({}));
    assert_eq!((len(&s["projects"]), &s["project"]["name"]), (1, &json!("내 것")));
    assert_eq!(std::fs::read_dir(a.data().join("files")).unwrap().count(), 0);
}

#[test]
fn every_language_works() {
    let keys: Vec<Vec<String>> = LANGS.iter().map(|lang| {
        let a = Desk::speaking(lang);
        a.ok("sample.load", json!({}));
        assert_eq!(a.findings().len(), 16, "{lang}");
        for f in a.findings() {
            let text = f["text"].as_str().unwrap();
            assert!(!text.starts_with("finding.") && !text.contains('{'), "{lang}: {text}");
        }
        for kind in ["all", "findings", "checklist", "template"] {
            let file = a.ok("export", json!({ "kind": kind }));
            assert!(a.data().join(file["file"].as_str().unwrap()).is_file(), "{lang} {kind}");
        }
        // The form of one language is read back, without its example row.
        assert_eq!(a.no("import.read", json!({ "file_id": form(&a) })), "error.no_rows", "{lang}");
        a.findings().iter().map(|f| f["key"].as_str().unwrap().to_string()).collect()
    }).collect();
    assert!(keys.iter().all(|k| *k == keys[0]));
}

fn form(a: &Desk) -> i64 {
    let file = a.ok("export", json!({ "kind": "template" }));
    let dir = a.data().join("drops").join(util::batch());
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(a.data().join(file["file"].as_str().unwrap()), dir.join("x")).unwrap();
    n(&a.ok("file.take", json!({ "items": [{ "name": "form.xlsx", "path": dir.join("x") }] }))["files"][0]["id"])
}

// ---------- checks ----------
#[test]
fn the_period_has_both_its_days() {
    let (a, [use_, _]) = Desk::project(true);
    for (date, want) in [("2026-02-28", 1), ("2026-03-01", 0), ("2026-12-31", 0), ("2027-01-01", 1)] {
        let id = a.spend(use_, date, 1_000, 100);
        assert_eq!(a.found().get("period").copied().unwrap_or(0), want, "{date}");
        a.ok("expense.delete", json!({ "ids": [id] }));
    }
    // The day it was issued or paid does not count, the days of the contract and the delivery do.
    let id = a.spend(use_, "2026-12-31", 1_000, 100);
    let mut e = a.get(id);
    e["evidence"]["issued"] = json!("2027-01-04");
    e["paid"] = json!("2027-01-10");
    a.save(e);
    assert!(a.finding("period").is_none());
    let mut e = a.get(id);
    e["contracted"] = json!("2026-02-01");
    a.save(e);
    assert!(a.finding("period").is_some());
}

#[test]
fn billed_in_the_month_after() {
    let (a, [use_, _]) = Desk::project(true);
    let line = a.ok("budget", json!({}))["lines"][0].clone();
    a.ok("budget.save", json!({ "lines": [{ "id": use_, "rev": line["rev"], "category": "운영비", "item": "일반수용비", "code": "210-01", "next_month": true, "base": line["base"] }] }));
    a.spend(use_, "2027-01-31", 1_000, 100);
    assert_eq!((a.finding("carry").is_some(), a.finding("period").is_some()), (true, false));
    a.spend(use_, "2027-02-01", 2_000, 200);
    assert_eq!((a.found()["carry"], a.found()["period"]), (1, 1));
}

#[test]
fn budget_of_the_day() {
    let (a, [use_, trip]) = Desk::project(true);
    a.ok("change.save", json!({ "reason": "변경", "state": "requested", "date": "", "rows": [{ "line_id": trip, "delta": { "national": -600_000, "metro": -200_000, "own": -200_000 } }, { "line_id": use_, "delta": { "national": 600_000, "metro": 200_000, "own": 200_000 } }] }));
    let id = a.spend(use_, "2026-07-10", 6_000_000, 600_000);
    let over = a.finding("over").unwrap();
    assert_eq!((&over["amount"], &over["line_id"]), (&json!(1_000_000), &json!(use_)));
    let c = a.ok("changes", json!({}))["items"][0].clone();
    let approve = |date: &str| {
        let c = a.ok("changes", json!({}))["items"][0].clone();
        a.ok("change.save", json!({ "id": c["id"], "rev": c["rev"], "reason": c["reason"], "state": "approved", "date": date, "rows": c["rows"] }));
    };
    assert_eq!(c["needs"], "category");
    approve("2026-07-10");
    assert_eq!((a.finding("over").is_some(), a.finding("before_change").is_some()), (false, false));
    approve("2026-07-11");
    assert_eq!(a.finding("before_change").unwrap()["expenses"][0]["id"], id);
    // 6:2:2 stays, so the division is that of the day.
    assert_eq!(a.get(id)["lines"][0]["funds"], json!({ "national": 3_600_000, "metro": 1_200_000, "own": 1_200_000 }));
    let c = a.ok("changes", json!({}))["items"][0].clone();
    a.ok("change.save", json!({ "id": c["id"], "rev": c["rev"], "reason": c["reason"], "state": "applied", "date": "2026-07-01", "rows": c["rows"] }));
    assert!(a.finding("needs_approval").is_some());
}

#[test]
fn money_that_does_not_fit() {
    // Free of tax: 500,000 and 50,000, but 505,000 from the funds.
    let (a, [use_, _]) = Desk::project(false);
    let own = json!({ "national": 303_000, "metro": 101_000, "own": 101_000 });
    a.save(json!({ "purpose": "가", "vendor": "나", "evidence": { "kind": "etax", "number": digits("2026-05-01", 1), "date": "2026-05-01", "amount": 550_000 }, "lines": [{ "line_id": use_, "supply": 500_000, "vat": 50_000, "auto": false, "funds": own }] }));
    assert_eq!(a.finding("gap").unwrap()["amount"], 45_000);
    assert!(a.finding("vat").is_none());

    // One evidence for two expenses, used for more than it says.
    let (a, [use_, _]) = Desk::project(true);
    let first = a.save(json!({ "purpose": "가", "vendor": "나", "evidence": { "kind": "etax", "number": digits("2026-05-01", 1), "date": "2026-05-01", "amount": 1_000_000 }, "lines": [{ "line_id": use_, "supply": 600_000, "vat": 0, "auto": true }] }));
    let evidence = a.get(first)["evidence"].clone();
    assert_eq!(a.finding("gap").unwrap()["amount"], 400_000);
    assert_eq!(a.ok("evidences", json!({ "q": "" }))["items"][0]["left"], 400_000);
    a.save(json!({ "purpose": "다", "vendor": "나", "paid": "2026-05-02", "evidence": evidence, "lines": [{ "line_id": use_, "supply": 500_000, "vat": 0, "auto": true }] }));
    assert_eq!(a.finding("overused").unwrap()["amount"], 100_000);
    assert!(a.finding("same_evidence").is_none(), "one evidence shared is no double");
}

#[test]
fn quotes_from_the_amount_on() {
    let (a, [use_, _]) = Desk::project(true);
    a.spend(use_, "2026-05-01", 9_090_909, 909_090);
    assert!(a.finding("quotes").is_none());
    let id = a.spend(use_, "2026-05-02", 9_090_909, 909_091);
    let f = a.finding("quotes").unwrap();
    assert_eq!(f["expenses"][0]["id"], id);
    a.ok("file.edit", json!({ "id": a.drop_file("사유서.txt", "하나"), "label": "sole_source", "link": [id] }));
    assert!(a.finding("quotes").is_none());
}

#[test]
fn an_unconfirmed_check_says_nothing() {
    let (a, [use_, _]) = Desk::project(true);
    let id = a.spend(use_, "2026-05-02", 9_090_909, 909_091);
    a.ok("rule.save", json!({ "rule": "quotes", "value": { "from": 1, "count": 3 } }));
    assert_eq!(a.finding("quotes"), None);
    assert_eq!(a.ok("rules", json!({}))["unconfirmed"], 1);
    a.ok("rule.confirm", json!({ "rules": ["quotes"] }));
    assert_eq!(a.finding("quotes").unwrap()["expenses"][0]["id"], id);
    a.ok("rule.save", json!({ "rule": "quotes", "on": false }));
    assert_eq!(a.finding("quotes"), None);
}

#[test]
fn looked_into_until_it_changes() {
    let a = Desk::sample();
    let f = a.finding("gap").unwrap();
    assert_eq!(a.no("finding.act", json!({ "key": f["key"], "note": "", "confirm": true })), "bad.required@note");
    a.ok("finding.act", json!({ "key": f["key"], "note": "식비를 뺌", "confirm": false }));
    assert_eq!(a.finding("gap").unwrap()["note"], "식비를 뺌");
    a.ok("finding.act", json!({ "key": f["key"], "note": "식비를 뺌", "confirm": true }));
    let c = a.ok("check", json!({}));
    assert_eq!((&c["counts"]["need"], &c["acted"][0]["key"], a.finding("gap")), (&json!(15), &f["key"], None));
    // The amount the check saw is another one, so it is open again. This expense is in the portal, so the evidence stands still until it is reopened.
    a.ok("expense.state", json!({ "ids": [22], "state": "draft", "reason": "금액" }));
    let mut e = a.get(22);
    e["evidence"]["amount"] = json!(890_000);
    a.save(e);
    assert_eq!(a.finding("gap").unwrap()["amount"], 40_000);
    assert_eq!(a.finding("gap").unwrap()["state"], "need");
}

// ---------- saving, and two people at once ----------
#[test]
fn a_stale_save_changes_nothing() {
    let (a, [use_, _]) = Desk::project(true);
    let id = a.spend(use_, "2026-05-01", 1_000, 100);
    let old = a.get(id);
    let mut e = old.clone();
    e["memo"] = json!("하나");
    a.save(e);
    let rev = a.rev();
    let mut e = old;
    e["memo"] = json!("둘");
    let out = a.ok("expense.save", json!({ "expense": e }));
    assert_eq!(out["conflict"]["now"]["memo"], "하나");
    assert_eq!((a.rev(), &a.get(id)["memo"]), (rev, &json!("하나")));
    a.ok("expense.delete", json!({ "ids": [id] }));
    assert_eq!(a.ok("expense.save", json!({ "expense": e }))["gone"], true);
    assert_eq!(a.no("expense", json!({ "id": id })), "error.gone");

    let line = a.ok("budget", json!({}))["lines"][0].clone();
    let put = |rev: i64| a.ok("budget.save", json!({ "lines": [{ "id": use_, "rev": rev, "code": "210-01", "category": "운영비", "item": "일반수용비", "basis": "새 글", "base": line["base"] }] }));
    assert!(put(n(&line["rev"]) + 5)["conflict"]["now"].is_object());
    assert!(put(n(&line["rev"]))["ids"].is_array());
}

#[test]
fn what_is_wrong_names_its_field() {
    let (a, [use_, _]) = Desk::project(true);
    let bad = |mut v: Value| {
        v["purpose"] = json!("가");
        a.no("expense.save", json!({ "expense": v }))
    };
    assert_eq!(bad(json!({ "lines": [{ "line_id": use_, "supply": -1, "vat": 0 }] })), "bad.money@lines.0.supply");
    assert_eq!(bad(json!({ "withholding": 200, "lines": [{ "line_id": use_, "supply": 100, "vat": 0 }] })), "bad.withholding@withholding");
    assert_eq!(bad(json!({ "evidence": { "date": "2026-02-30" }, "lines": [{ "supply": 100 }] })), "bad.date@evidence.date");
    let rev = a.rev();
    assert!(a.no("adds", json!({ "who": "ai", "expenses": [{ "purpose": "가", "lines": [{ "supply": 1 }] }, { "purpose": "나", "lines": [{ "supply": -1 }] }] })).contains("@expenses.1."));
    assert_eq!((a.rev(), &a.ok("expenses", json!({}))["count"]), (rev, &json!(0)));
}

#[test]
fn what_is_in_the_portal_is_locked() {
    let a = Desk::sample();
    for (k, v) in [("paid", json!("2026-04-21")), ("vendor", json!("다른 곳"))] {
        let mut e = a.get(25);
        e[k] = v;
        assert_eq!(a.no("expense.save", json!({ "expense": e })).split('@').next(), Some("error.locked"), "{k}");
    }
    let mut e = a.get(25);
    e["memo"] = json!("메모는 됨");
    a.save(e);
    let out = a.ok("expense.delete", json!({ "ids": [25] }));
    assert_eq!((&out["n"], len(&out["skipped"])), (&json!(0), 1));
    assert!(a.call("expense.state", &json!({ "ids": [25], "state": "draft" })).is_err(), "a reason is needed");
    a.ok("expense.state", json!({ "ids": [25], "state": "draft", "reason": "잘못 넣음" }));
    let h = a.ok("expense", json!({ "id": 25 }))["history"].clone();
    assert!(h.to_string().contains("잘못 넣음"));
}

#[test]
fn states_go_with_open_findings_only_when_told() {
    let (a, [use_, _]) = Desk::project(true);
    let id = a.spend(use_, "2027-05-01", 1_000, 100);
    let out = a.ok("expense.state", json!({ "ids": [id], "state": "ready" }));
    assert!(n(&out["ask"]["need"]) >= 1);
    assert_eq!(a.get(id)["state"], "draft");
    a.ok("expense.state", json!({ "ids": [id], "state": "ready", "force": true }));
    assert_eq!(a.get(id)["state"], "ready");
    // What still lacks something does not go.
    let bare = a.save(json!({ "purpose": "가", "lines": [{ "supply": 1, "vat": 0, "auto": true }] }));
    assert_eq!(len(&a.ok("expense.state", json!({ "ids": [bare], "state": "ready", "force": true }))["skipped"]), 1);
}

#[test]
fn spent_money_stays_in_its_group_of_funds() {
    let a = Desk::sample();
    let with = |funds: Value| {
        let mut e = a.get(12);
        e["lines"][0]["auto"] = json!(false);
        e["lines"][0]["funds"] = funds;
        a.call("expense.save", &json!({ "expense": e }))
    };
    assert_eq!(with(json!({ "national": 640_000, "metro": 220_000, "own": 240_000 })).unwrap_or_else(|e| json!(e.1)), "error.fund_locked@lines.0.funds");
    assert_eq!(a.get(12)["lines"][0]["funds"]["national"], 660_000);
    a.ok("expense.state", json!({ "ids": [12], "state": "draft", "reason": "재원" }));
    assert!(with(json!({ "national": 640_000, "metro": 220_000, "own": 240_000 })).is_ok());
}

#[test]
fn a_change_takes_no_more_than_there_is() {
    let (a, [use_, trip]) = Desk::project(true);
    let save = |n: i64| a.call("change.save", &json!({ "reason": "가", "state": "approved", "date": "2026-05-01", "rows": [{ "line_id": use_, "delta": { "national": n } }, { "line_id": trip, "delta": { "national": -n } }] }));
    assert_eq!(save(3_000_001).unwrap_or_else(|e| json!(e.1)), "error.negative@rows");
    assert!(save(3_000_000).is_ok());
}

#[test]
fn taxed_or_not_divides_again() {
    let (a, [use_, _]) = Desk::project(true);
    let id = a.spend(use_, "2026-05-01", 100_000, 10_000);
    assert_eq!((n(&a.get(id)["exec"]), n(&a.get(id)["lines"][0]["outside"]), n(&a.get(id)["receive"])), (100_000, 10_000, 110_000));
    let mut p = a.ok("state", json!({}))["project"].clone();
    p["taxed"] = json!(false);
    assert_eq!(a.ok("project.save", p.clone())["ask"]["recalc"], 1);
    assert_eq!(a.get(id)["exec"], 100_000);
    p["recalc"] = json!(true);
    a.ok("project.save", p);
    assert_eq!(a.get(id)["exec"], 110_000);
}

// ---------- refunds and taking back ----------
#[test]
fn refunds_give_back_what_was_paid() {
    let (a, [use_, _]) = Desk::project(false);
    let own = json!({ "national": 300_000, "metro": 100_000, "own": 100_000 });
    let id = a.save(json!({ "purpose": "가", "vendor": "나", "evidence": { "kind": "etax", "date": "2026-05-01" }, "lines": [{ "line_id": use_, "supply": 454_545, "vat": 45_455, "auto": false, "funds": own }] }));
    let refund = |supply: i64, vat: i64| json!({ "expense_id": id, "supply": supply, "vat": vat, "reason": "일부 취소", "date": "2026-05-10", "received": "2026-05-10" });
    assert!(a.call("refund.save", &refund(0, 0)).is_err());
    assert!(a.call("refund.save", &refund(454_546, 0)).is_err());
    let r = a.ok("refund.save", refund(181_818, 18_182));
    let e = a.get(id);
    assert_eq!((&e["exec"], &e["lines"][0]["refunded"], &e["cancelled"]), (&json!(300_000), &json!(200_000), &json!(false)));
    let gone = a.ok("refund.delete", json!({ "id": r["id"] }));
    assert_eq!(a.get(id)["exec"], 500_000);
    a.ok("refund.restore", json!({ "removed": gone["removed"] }));
    assert_eq!(a.get(id)["exec"], 300_000);
    a.ok("refund.save", refund(272_727, 27_273));
    let e = a.get(id);
    assert_eq!((&e["exec"], &e["cancelled"]), (&json!(0), &json!(true)));
    assert!(a.found().is_empty(), "a cancelled one is not checked: {:?}", a.found());
}

#[test]
fn what_is_left_of_the_funds_adds_up_after_a_refund() {
    let (a, [l, _]) = Desk::project(true);
    let id = a.spend(l, "2026-05-12", 454_545, 45_455);
    let e = a.get(id);
    a.ok("refund.save", json!({ "expense_id": id, "expense_rev": e["rev"], "line_id": e["lines"][0]["id"], "supply": 200_000, "vat": 0, "fee": 0, "reason": "일부 취소", "date": "2026-05-20", "received": "" }));
    let line = a.get(id)["lines"][0].clone();
    assert_eq!((&line["left_exec"], line["left_funds"].as_object().unwrap().values().map(n).sum::<i64>()), (&json!(254_545), 254_545));
}

#[test]
fn a_holder_that_differs_is_found_without_a_way_of_paying() {
    let (a, [l, _]) = Desk::project(true);
    let paid_to = |way: &str, holder: &str| {
        let id = a.save(json!({ "purpose": "임차료", "vendor": "자차빌딩", "holder": holder, "pay_method": way, "evidence": { "kind": "etax", "number": digits("2026-05-12", 1000), "date": "2026-05-12" }, "lines": [{ "line_id": l, "supply": 1000, "vat": 100, "auto": true }] }));
        let found = a.finding("holder").is_some();
        a.ok("expense.delete", json!({ "ids": [id] }));
        found
    };
    assert_eq!(["", "vendor", "grant", "card", "etc"].map(|way| paid_to(way, "홍길동")), [true, true, false, false, false]);
    assert!(!paid_to("", "") && !paid_to("", "자차빌딩"));
}

#[test]
fn a_save_says_how_many_rules_looked() {
    let a = Desk::new();
    a.ok("project.save", json!({ "name": "사업", "year": 2026, "start": "2026-03-01", "end": "2026-12-31", "taxed": true, "funds": [{ "kind": "national", "total": 1_000_000 }] }));
    let e = json!({ "expense": { "purpose": "문구", "vendor": "가온문구", "lines": [] } });
    let active = |v: &Value| n(&v["active"]);
    assert_eq!((active(&a.ok("expense.save", e.clone())), active(&a.ok("state", json!({}))["counts"])), (0, 0));
    a.ok("rule.confirm", json!({ "rules": ["holder", "none"] }));
    assert_eq!((active(&a.ok("expense.save", e.clone())), active(&a.ok("state", json!({}))["counts"])), (2, 2));
    // A window goes by its own project, also while another one is open.
    let (first, second) = (a.ok("state", json!({}))["project"]["id"].clone(), a.ok("project.save", json!({ "name": "다른 사업", "year": 2026, "start": "2026-03-01", "end": "2026-12-31", "funds": [] }))["id"].clone());
    a.ok("project.open", json!({ "id": second }));
    let of = |v: &Value| (active(v), n(&v["unconfirmed"]));
    let with = |project: &Value| json!({ "project": project, "expense": e["expense"] });
    assert_eq!((of(&a.ok("expense.preview", with(&first))), of(&a.ok("expense.save", with(&first)))), ((2, 18), (2, 18)));
    assert_eq!((of(&a.ok("expense.preview", with(&second))), of(&a.ok("expense.save", with(&second)))), ((0, 20), (0, 20)));
    let add = |project: &Value| active(&a.ok("adds", json!({ "project": project, "who": "me", "expenses": [e["expense"]] })));
    assert_eq!((add(&first), add(&second)), (2, 0));
}

#[test]
fn the_answer_goes_by_what_is_ticked_on_the_screen() {
    let a = Desk::sample();
    let sent = Arc::new(std::sync::Mutex::new(String::new()));
    let kept = sent.clone();
    a.answers(move |p| { *lock(&kept) = p["input"].as_str().unwrap_or_default().to_string(); Err("off".into()) });
    a.ok("ai.answer", json!({ "review_id": 1, "todos": [{ "text": "사진 붙이기", "done": true }] }));
    let input: Value = serde_json::from_str(&lock(&sent)).unwrap();
    assert_eq!(input["todos"], json!([{ "text": "사진 붙이기", "done": true }]));
}

#[test]
fn a_full_refund_takes_the_vat_out_too() {
    let a = Desk::sample();
    a.ok("refund.save", json!({ "expense_id": 30, "supply": 818_182, "vat": 81_818, "reason": "취소", "date": "2026-08-22" }));
    assert_eq!((&a.get(30)["exec"], &a.get(30)["cancelled"]), (&json!(0), &json!(true)));
}

#[test]
fn a_deleted_expense_comes_back_whole() {
    let a = Desk::sample();
    a.ok("expense.state", json!({ "ids": [22, 25], "state": "draft", "reason": "지우려고" }));
    let before: Vec<Value> = [22, 25].iter().map(|id| a.ok("expense", json!({ "id": id }))).collect();
    let all = a.ok("check", json!({}));
    let gone = a.ok("expense.delete", json!({ "ids": [22, 25] }));
    assert_eq!((&gone["n"], n(&a.ok("budget", json!({}))["total"]["left"])), (&json!(2), 4_000_000 + 850_000 + 300_000));
    assert_eq!(len(&a.ok("reviews", json!({}))["items"]), 0);
    assert_eq!(a.ok("expense.restore", json!({ "removed": gone["removed"] }))["n"], 2);
    for (id, was) in [22, 25].iter().zip(&before) {
        let now = a.ok("expense", json!({ "id": id }));
        for k in ["findings", "reviews"] {
            assert_eq!(now[k], was[k], "{id} {k}");
        }
        let h = now["history"].as_array().unwrap();
        assert_eq!((&h[0]["what"], &h[1..]), (&json!("restored"), &was["history"].as_array().unwrap()[..]));
        let bare = |v: &Value| { let mut e = v["expense"].clone(); e["rev"] = Value::Null; e };
        assert_eq!(bare(&now), bare(was));
    }
    assert_eq!(a.ok("check", json!({}))["counts"], all["counts"]);
    assert!(a.get(25)["files"].as_array().unwrap().iter().all(|f| f["missing_on_disk"] == false));
}

#[test]
fn undoing_a_batch_leaves_what_was_touched() {
    let (a, [use_, _]) = Desk::project(true);
    let one = |p: &str| json!({ "purpose": p, "lines": [{ "line_id": use_, "supply": 10, "vat": 1, "auto": true }] });
    let out = a.ok("adds", json!({ "who": "ai", "expenses": [one("가"), one("나")] }));
    let mut e = a.get(n(&out["ids"][0]));
    assert_eq!(a.ok("expense", json!({ "id": out["ids"][0] }))["history"][0]["who"], "ai");
    e["memo"] = json!("고침");
    a.save(e);
    let back = a.ok("undo", json!({ "batch": out["batch"] }));
    assert_eq!((&back["n"], &back["kept"]), (&json!(1), &json!(1)));
}

// ---------- files ----------
#[test]
fn files_only_from_the_data_folder() {
    let (a, [use_, _]) = Desk::project(true);
    let id = a.spend(use_, "2026-05-01", 1_000, 100);
    let outside = std::env::temp_dir().join(format!("{}.txt", util::batch()));
    std::fs::write(&outside, "밖").unwrap();
    std::fs::create_dir_all(a.data().join("drops")).unwrap();
    std::os::unix::fs::symlink(&outside, a.data().join("drops/link")).unwrap();
    for path in [outside.clone(), a.data().join("drops/../../../etc/hosts"), a.data().join("drops/link"), a.data().join("test.sqlite")] {
        assert!(a.call("file.take", &json!({ "items": [{ "name": "a.txt", "path": path }] })).is_err(), "{path:?}");
    }
    assert!(outside.is_file());
    let _ = std::fs::remove_file(outside);

    let f = a.drop_file("../../../견적서.txt", "견적");
    let kept: Vec<_> = std::fs::read_dir(a.data().join("files")).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
    assert!(kept.len() == 1 && !kept[0].contains("견적"), "{kept:?}");
    a.ok("file.edit", json!({ "id": f, "label": "quote", "link": [id] }));
    assert_eq!(a.get(id)["files"][0]["label"], "quote");
    assert_eq!(a.no("file.delete", json!({ "id": f })), "error.file_linked");
    let out = a.ok("file.export", json!({ "id": f }));
    let path = out["file"].as_str().unwrap();
    assert!(path.starts_with("out/") && a.data().join(path).canonicalize().unwrap().starts_with(a.data().canonicalize().unwrap()));
    assert_eq!(a.ok("file.data", json!({ "file": path }))["data"], base64::engine::general_purpose::STANDARD.encode("견적"));
    for path in ["test.sqlite", "out/../test.sqlite", "/etc/hosts", "files/x"] {
        assert!(a.call("file.data", &json!({ "file": path })).is_err(), "{path}");
    }

    // The same content on another expense is a double.
    let other = a.spend(use_, "2026-06-01", 2_000, 200);
    let twin = a.drop_file("사본.txt", "견적");
    a.ok("file.edit", json!({ "id": twin, "link": [other] }));
    assert!(a.finding("same_evidence").is_some());

    // Gone from the disk.
    std::fs::remove_dir_all(a.data().join("files")).unwrap();
    assert_eq!(a.get(id)["files"][0]["missing_on_disk"], true);
    assert!(a.no("file.export", json!({ "id": f })).starts_with("error."));
}

#[test]
fn a_file_in_pieces() {
    let (a, _) = Desk::project(true);
    let b64 = |s: &str| base64::engine::general_purpose::STANDARD.encode(s);
    let first = a.ok("file.put", json!({ "name": "가.txt", "data": b64("하나 "), "done": false }));
    assert!(a.call("file.put", &json!({ "name": "가.txt", "data": b64("x"), "upload": "../../x", "done": true })).is_err());
    let f = a.ok("file.put", json!({ "name": "가.txt", "data": b64("둘"), "upload": first["upload"], "done": true }));
    let seen = a.ok("file.look", json!({ "id": f["file"]["id"] }));
    assert_eq!((&seen["kind"], &seen["text"]), (&json!("text"), &json!("하나 둘")));
}

#[test]
fn unused_files_go_when_the_plugin_starts() {
    let a = Desk::sample();
    let long_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(7200);
    let age = || {
        a.db().unwrap().execute("UPDATE files SET created_at = created_at - 7200000", []).unwrap();
        for f in std::fs::read_dir(a.data().join("files")).unwrap() {
            std::fs::File::options().write(true).open(f.unwrap().path()).unwrap().set_modified(long_ago).unwrap();
        }
    };
    let start = || crate::files::sweep(&a.db().unwrap(), &a.data()).unwrap_or_else(|e| panic!("{}", e.1));
    let count = || (len(&a.ok("files", json!({}))["items"]), std::fs::read_dir(a.data().join("files")).unwrap().count());
    let all = count();
    a.drop_file("남음.txt", "아무 데도 안 붙음");
    age();
    let gone = a.ok("expense.delete", json!({ "ids": [32] }));
    std::fs::write(a.data().join("files/stray"), "x").unwrap();
    start();
    assert_eq!(count(), (all.0, all.1 + 1), "the deleted expense may still come back, and the stray file is young");
    a.ok("expense.restore", json!({ "removed": gone["removed"] }));
    assert_eq!(a.ok("expense.restore", json!({ "removed": gone["removed"] }))["n"], 0, "only once");
    assert!(a.get(32)["files"].as_array().unwrap().iter().all(|f| f["missing_on_disk"] == false));
    a.ok("expense.delete", json!({ "ids": [32] }));
    age();
    start();
    assert_eq!(count(), (all.0 - len(&gone["removed"][0]["files"]), all.1 - len(&gone["removed"][0]["files"])));
}

#[test]
fn a_file_too_big_is_refused() {
    let (a, _) = Desk::project(true);
    let path = a.data().join("drops/x");
    std::fs::create_dir_all(a.data().join("drops")).unwrap();
    std::fs::File::create(&path).unwrap().set_len(50 * 1024 * 1024 + 1).unwrap();
    assert_eq!(a.no("file.take", json!({ "items": [{ "name": "x", "path": path }] })), "error.file_big");
}

// ---------- many at once ----------
const TABLE: &str = "용도\t증빙 종류\t승인번호\t작성일자\t거래처\t세목\t공급가액\t부가세
포스터\t전자세금계산서\t\t2026-02-30\t가나\t일반수용비\t120,000원\t12,000
활동복\t보조금전용카드\t30220011\t26.8.20\t옷집\t일반수용비\t50000\t5000
여비\t기타증빙\t\t2026-09-01\t김하늘\t없는 세목\t-5\t1.5
다과\t전자세금계산서\t\t2026-09-02\t다과집\t210-01\t1000\t";

#[test]
fn a_table_becomes_expenses() {
    let (a, [use_, trip]) = Desk::project(true);
    a.save(json!({ "purpose": "먼저", "vendor": "(주)옷집", "evidence": { "kind": "card", "number": "3022-0011", "date": "2026-08-20" }, "lines": [{ "line_id": use_, "supply": 50_000, "vat": 5_000, "auto": true }] }));
    let rev = a.rev();
    let t = a.ok("import.read", json!({ "text": TABLE }));
    assert_eq!(t["counts"], json!({ "all": 4, "ok": 1, "error": 2, "dup": 1 }));
    let row = |t: &Value, i: usize| t["rows"][i].clone();
    assert_eq!(row(&t, 1)["on"], false);
    assert_eq!(len(&row(&t, 0)["errors"]), 1);
    assert_eq!(len(&row(&t, 2)["errors"]), 3, "{}", row(&t, 2));
    assert_eq!((&row(&t, 1)["values"]["date"], &row(&t, 1)["values"]["supply"]), (&json!("2026-08-20"), &json!("50,000")));
    assert_eq!(a.rev(), rev, "looking at a table changes nothing");

    let t = a.ok("import.edit", json!({ "n": 1, "values": { "date": "2026-02-28" } }));
    assert_eq!(row(&t, 0)["status"], "ok");
    a.ok("import.pick", json!({ "n": 2, "on": true }));
    let t = a.ok("import.pick", json!({ "n": 3, "on": true }));
    assert_eq!((&row(&t, 1)["on"], &row(&t, 2)["on"]), (&json!(true), &json!(false)));
    // The item goes away while the table stands open.
    let t = a.ok("import.edit", json!({ "n": 4, "values": { "item": "국내여비" } }));
    assert_eq!(row(&t, 3)["status"], "ok");
    a.ok("budget.delete", json!({ "id": trip }));
    assert_eq!(a.ok("import.save", json!({}))["ask"]["gone"], 1);
    let out = a.ok("import.save", json!({ "drop_gone": true }));
    assert_eq!(out["n"], 2);
    let left = a.ok("import", json!({}));
    assert_eq!(left["rows"].as_array().unwrap().iter().map(|r| n(&r["n"])).collect::<Vec<_>>(), [3, 4]);
    assert_eq!(a.ok("undo", json!({ "batch": out["batch"] }))["n"], 2);
    assert_eq!(len(&a.ok("import", json!({}))["rows"]), 4);
    let t = a.ok("import.add", json!({}));
    assert_eq!(row(&t, 4)["n"], 5);
    assert_eq!(a.ok("import.clear", json!({})), Value::Null);
    assert_eq!(a.ok("import", json!({})), Value::Null);
}

#[test]
fn rows_of_a_group_are_one_expense() {
    let (a, [_, trip]) = Desk::project(true);
    let table = |vendor: &str, funds: &str| format!("묶음 번호\t용도\t증빙 종류\t증빙 날짜\t거래처\t세목\t공급가액\t부가세\t국고보조금\t지방비(광역)\t자기부담금\nA\t캠프\t기타증빙\t2026-05-01\t김하늘\t일반수용비\t1000\t100\t{funds}\nA\t\t\t\t{vendor}\t국내여비\t500\t\t\t\t\n");
    let t = a.ok("import.read", json!({ "text": table("", "600\t200\t200") }));
    assert_eq!(t["counts"]["ok"], 2, "{t}");
    a.ok("import.save", json!({}));
    let id = n(&a.ok("expenses", json!({}))["rows"][0]["id"]);
    let e = a.get(id);
    assert_eq!((len(&e["lines"]), &e["exec"], &e["lines"][1]["line_id"]), (2, &json!(1_500), &json!(trip)));
    let t = a.ok("import.read", json!({ "text": table("다른 사람", "600\t200\t200") }));
    assert_eq!(t["counts"]["error"], 2);
    let t = a.ok("import.read", json!({ "text": table("", "600\t\t") }));
    assert_eq!((len(&t["rows"][0]["errors"]), len(&t["rows"][1]["errors"])), (1, 1));
}

#[test]
fn only_the_first_500_rows() {
    let (a, _) = Desk::project(true);
    let rows: String = (0..503).map(|i| format!("일 {i}\t기타증빙\t2026-05-01\t김하늘\t일반수용비\t{}\n", i + 1)).collect();
    let t = a.ok("import.read", json!({ "text": format!("용도\t증빙 종류\t증빙 날짜\t거래처\t세목\t공급가액\n{rows}") }));
    assert_eq!((&t["truncated"], &t["counts"]["all"]), (&json!(3), &json!(500)));
    assert_eq!(a.no("import.read", json!({ "text": "용도\t세목\n" })), "error.no_rows");
    assert_eq!(a.no("import.read", json!({ "text": " " })), "error.nothing");
}

#[test]
fn a_formula_stays_a_text() {
    let (a, _) = Desk::project(true);
    let t = a.ok("import.read", json!({ "text": "용도\t증빙 종류\t증빙 날짜\t거래처\t세목\t공급가액\n=1+1\t기타증빙\t2026-05-01\t김하늘\t일반수용비\t=5" }));
    assert_eq!((&t["rows"][0]["values"]["purpose"], &t["rows"][0]["status"]), (&json!("=1+1"), &json!("error")));
}

// ---------- the model ----------
#[test]
fn without_the_model_the_rest_works() {
    let a = Desk::sample();
    for nonsense in [None, Some(json!("?")), Some(json!({ "rows": [{ "x": 1 }], "items": 5, "expenses": [null, 3, {}], "ids": "a" })), Some(json!([]))] {
        let said = nonsense.clone();
        a.answers(move |_| said.clone().map(|v| json!({ "value": v })).ok_or("off".into()));
        let text = "전자세금계산서\n공급자 맑은손\n작성일자 2026-08-14\n품목 강의실 청소\n공급가액 80,000 세액 8,000\n승인번호 20260814-00000000-00000041";
        let d = a.ok("ai.expenses", json!({ "text": text }));
        assert!(d["items"].is_array() && d["by"].is_string(), "{d}");
        if nonsense.is_none() {
            assert_eq!((&d["by"], &d["items"][0]["expense"]["gross"], &d["items"][0]["expense"]["evidence"]["amount"]), (&json!("rules"), &json!(88_000), &json!(88_000)));
            let i = a.ok("ai.items", json!({ "drafts": [{ "purpose": "임차", "goods": "", "vendor": a.get(11)["vendor"] }, { "purpose": "x", "goods": "", "vendor": "모르는 곳" }] }));
            assert_eq!((&i["by"], &i["items"][0]["line_id"], &i["items"][1]["line_id"]), (&json!("rules"), &a.get(11)["lines"][0]["line_id"], &Value::Null));
        }
        a.ok("ai.items", json!({ "expense_ids": [1, 2] }));
        a.ok("ai.rules", json!({ "text": "사업기간은 2026-03-01부터이다." }));
        a.ok("ai.budget", json!({ "text": "비목\t세목\t국고\n운영비\t임차료\t1,000" }));
        a.ok("ai.review", json!({ "text": "증빙을 다시 내세요" }));
        a.ok("ai.answer", json!({ "review_id": 1 }));
        a.ok("ai.look", json!({}));
        a.ok("ai.pair", json!({ "file_ids": [1] }));
        a.ok("import.read", json!({ "text": TABLE }));
        a.ok("ai.columns", json!({}));
        assert_eq!(a.found().values().sum::<usize>(), 16);
    }
    assert_eq!(a.no("ai.expenses", json!({ "text": "  " })), "error.nothing");
    a.off();
    assert_eq!(a.ok("ai.look", json!({})), json!({ "by": "none", "n": 0 }));
    assert_eq!(a.ok("check", json!({}))["looks"]["by"], "none");
}

#[test]
fn nothing_is_locked_while_the_model_thinks() {
    let a = Desk::sample();
    let (other, wrote) = (a.0.clone(), Arc::new(Mutex::new(0)));
    let seen = wrote.clone();
    a.answers(move |_| {
        other.call("view.keep", &json!({ "view": { "page": "x" } })).map_err(|e| e.1)?;
        *lock(&seen) += 1;
        Err("off".into())
    });
    for (m, args) in [("ai.look", json!({})), ("ai.expenses", json!({ "text": "카드 1,000원" })), ("ai.items", json!({ "expense_ids": [1] })), ("ai.review", json!({ "text": "가" }))] {
        *lock(&wrote) = 0;
        a.ok(m, args);
        assert!(*lock(&wrote) > 0, "{m}");
    }
}

// ---------- tools ----------
const EDITS: [&str; 10] = ["edit_project", "edit_budget", "edit_expense", "edit_file", "edit_finding", "edit_review", "edit_rule", "edit_checklist", "edit_import", "sample"];

#[test]
fn outside_the_app_nothing_that_needs_a_card() {
    let a = Desk::sample();
    let names = |outside: bool| tools::list(outside).iter().map(|t| t["name"].as_str().unwrap().trim_start_matches("subsidy_settlement_").to_string()).collect::<Vec<_>>();
    assert_eq!(names(false), ["overview", "expenses", "files", "check", "reviews", "import", "report"].iter().chain(&EDITS).map(ToString::to_string).collect::<Vec<_>>());
    // Every action of the checklist is approved on a card.
    assert_eq!(names(true), names(false).into_iter().filter(|n| n != "edit_checklist").collect::<Vec<_>>());
    assert!(tools::list(true).iter().all(|t| t["ask"].is_null() && t["covers"].is_null() && t["annotations"]["destructiveHint"] != true));
    for t in tools::list(false) {
        for act in t["ask"].as_array().into_iter().flatten() {
            let whole = json!({ "action": act, "ids": [1], "project": 1, "rules": ["over"], "id": 1 });
            for args in [json!({ "action": act }), whole] {
                for (stamp, outside) in [(None, true), (Some(json!("x")), true), (None, false), (Some(json!("x")), false)] {
                    assert!(tools::call(&a, t["name"].as_str().unwrap(), &args, stamp.as_ref(), outside).is_err(), "{act}");
                }
            }
        }
    }
    assert_eq!(a.ok("state", json!({}))["project"]["expenses"], 32);
}

#[test]
fn every_method_and_table_is_accounted_for() {
    let a = Desk::new();
    let said = tools::contract();
    let all = said["tools"].as_array().unwrap();
    let covered: Vec<&str> = all.iter().flat_map(|t| t["covers"].as_array().unwrap()).map(|m| m.as_str().unwrap()).collect();
    for m in crate::app::METHODS {
        assert_ne!(covered.contains(m), said["left_out"][m].is_string(), "{m} belongs either to a tool or to `left_out`");
    }
    let left = said["left_out"].as_object().unwrap().keys().map(String::as_str);
    let asks = said["asks"].as_array().unwrap().iter().map(|m| m.as_str().unwrap());
    assert!(covered.iter().copied().chain(left).chain(asks).all(|m| crate::app::METHODS.contains(&m)));
    let mut named: Vec<&String> = said["data"].as_object().unwrap().keys().collect();
    let c = a.db().unwrap();
    let mut tables: Vec<String> = c.prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
    tables.sort();
    named.sort();
    assert_eq!(named, tables.iter().collect::<Vec<_>>());
}

#[test]
fn the_tools_read_what_the_screen_shows() {
    let a = Desk::sample();
    let name = a.ok("state", json!({}))["project"]["name"].clone();
    for (tool, args) in [("overview", json!({})), ("expenses", json!({ "q": "인쇄" })), ("expenses", json!({ "id": 22 })), ("check", json!({ "group": "dup", "month": "2026-10" })), ("files", json!({})), ("reviews", json!({})), ("import", json!({})), ("report", json!({ "kind": "findings" }))] {
        let out = a.tool(tool, args);
        assert_eq!(out["result"]["project"]["name"], name, "{tool}");
        assert!(out["summary"].as_str().unwrap().contains(name.as_str().unwrap()));
    }
    let out = a.tool("overview", json!({}));
    assert_eq!((&out["result"]["total"]["left"], &out["result"]["counts"]["need"]), (&json!(4_000_000), &json!(16)));
    let out = a.tool("check", json!({}));
    assert!(out["summary"].as_str().unwrap().contains("not a verdict"));
    for kind in ["summary", "daily", "index", "funds", "back", "findings"] {
        let out = a.tool("report", json!({ "kind": kind, "save": true }));
        assert!(a.data().join(out["files"][0].as_str().unwrap()).is_file(), "{kind}");
        assert!(out["result"]["path"].is_null());
    }
    let out = tools::call(&a, "subsidy_settlement_report", &json!({ "kind": "back", "save": true }), None, true).unwrap_or_else(|e| panic!("{}", e.1));
    assert!(PathBuf::from(out["result"]["path"].as_str().unwrap()).is_absolute());
}

#[test]
fn adding_through_the_tool() {
    let (a, [_, trip]) = Desk::project(true);
    let one = json!({ "purpose": "출장", "date": "2026-05-01", "vendor": "김하늘", "kind": "other", "subs": ["travel"], "supply": 900_000, "item": "국내여비" });
    let mut wrong = one.clone();
    wrong["item"] = json!("없는 것");
    wrong["vendor"] = json!("다른 이");
    let mut funded = one.clone();
    funded["purpose"] = json!("재원 직접");
    funded["vendor"] = json!("이바다");
    funded["funds"] = json!({ "own": 900_000 });
    let out = a.tool("edit_expense", json!({ "action": "add", "expenses": [one, wrong, funded] }))["result"].clone();
    assert_eq!((len(&out["added"]), len(&out["skipped"]), &out["skipped"][0]["row"]), (2, 1, &json!(1)), "{out}");
    assert!(out["new_findings"].to_string().contains("none:"), "{out}");
    let e = a.get(n(&out["added"][0]["id"]));
    assert_eq!((&e["state"], &e["lines"][0]["line_id"], &e["evidence"]["subs"]), (&json!("draft"), &json!(trip), &json!(["travel"])));
    assert_eq!(a.get(n(&out["added"][1]["id"]))["lines"][0]["funds"], json!({ "national": 0, "metro": 0, "own": 900_000 }));
    assert_eq!(a.ok("expense", json!({ "id": e["id"] }))["history"][0]["who"], "ai");
    let again = a.tool("edit_expense", json!({ "action": "add", "expenses": [one] }))["result"].clone();
    assert_eq!((len(&again["added"]), len(&again["skipped"])), (0, 1));
    assert!(a.act("edit_expense", json!({ "action": "add", "expenses": [] })).is_err());
}

#[test]
fn editing_through_the_tool() {
    let a = Desk::sample();
    let e = a.get(32);
    let edit = |rev: &Value, fields: Value| a.act("edit_expense", json!({ "action": "update", "id": 32, "rev": rev, "fields": fields }));
    edit(&e["rev"], json!({ "date": "2026-12-20", "supply": 800_000, "vat": 80_000, "amount": 880_000 })).unwrap();
    let now = a.get(32);
    assert_eq!((&now["exec"], &now["evidence"]["date"], &now["vendor"], len(&now["files"])), (&json!(800_000), &json!("2026-12-20"), &e["vendor"], len(&e["files"])));
    assert!(edit(&e["rev"], json!({ "memo": "늦음" })).unwrap_err().contains("changed since"));
    assert!(edit(&Value::Null, json!({ "memo": "x" })).is_err());
    assert!(edit(&now["rev"], json!({ "date": "2026-02-30" })).unwrap_err().contains("`date` must be a day"));
    let locked = a.get(25);
    let no = a.act("edit_expense", json!({ "action": "update", "id": 25, "rev": locked["rev"], "fields": { "supply": 1 } })).unwrap_err();
    assert!(!no.starts_with("error."), "{no}");

    a.act("edit_expense", json!({ "action": "set_state", "ids": [32], "state": "ready", "force": true })).unwrap();
    assert!(a.act("edit_expense", json!({ "action": "set_state", "ids": [32], "state": "submitted", "force": true })).is_err());
    assert!(a.act("edit_expense", json!({ "action": "set_state", "ids": [25], "state": "draft" })).is_err());
    let f = a.finding("gap").unwrap();
    a.act("edit_finding", json!({ "action": "note", "key": f["key"], "note": "적음" })).unwrap();
    assert_eq!((&a.finding("gap").unwrap()["note"], &a.finding("gap").unwrap()["state"]), (&json!("적음"), &json!("need")));
    a.act("edit_rule", json!({ "action": "set", "rule": "quotes", "value": { "from": 5, "count": 2 } })).unwrap();
    assert_eq!(a.ok("rules", json!({}))["unconfirmed"], 1);
    a.act("edit_expense", json!({ "action": "add_refund", "expense_id": 31, "supply": 1_000, "vat": 0, "reason": "일부", "date": "2026-09-20" })).unwrap();
    assert_eq!(a.get(31)["exec"], 99_000);
    a.act("edit_review", json!({ "action": "save", "expense_id": 3, "content": "확인", "state": "requested", "date": "2026-12-01" })).unwrap();
    let r = a.ok("reviews", json!({}))["items"].as_array().unwrap().iter().find(|r| r["expense_id"] == 3).unwrap().clone();
    a.act("edit_review", json!({ "action": "answer", "id": r["id"], "rev": r["rev"], "ours": "noted", "answer": "읽음" })).unwrap();
    let r = a.ok("reviews", json!({}))["items"].as_array().unwrap().iter().find(|r| r["expense_id"] == 3).unwrap().clone();
    assert_eq!((&r["ours"], &r["action"]), (&json!("noted"), &json!("읽음")));
    let p = a.ok("state", json!({}))["project"].clone();
    a.act("edit_project", json!({ "action": "save", "fields": { "id": 1, "rev": p["rev"], "memo": "새 메모" } })).unwrap();
    let now = a.ok("state", json!({}))["project"].clone();
    assert_eq!((&now["memo"], &now["funds"], &now["end"]), (&json!("새 메모"), &p["funds"], &p["end"]));
    let line = a.ok("budget", json!({}))["lines"][0].clone();
    a.act("edit_budget", json!({ "action": "save_lines", "lines": [{ "id": line["id"], "rev": line["rev"], "basis": "근거" }] })).unwrap();
    let after = a.ok("budget", json!({}))["lines"][0].clone();
    assert_eq!((&after["basis"], &after["item"], &after["base"]), (&json!("근거"), &line["item"], &line["base"]));
    a.act("edit_file", json!({ "action": "update", "file_id": 1, "label": "result" })).unwrap();
    a.act("sample", json!({ "action": "load" })).unwrap();
    assert!(a.act("edit_file", json!({ "action": "nope" })).is_err());
    assert!(a.act("edit_finding", json!({ "action": "note", "key": "x" })).unwrap_err().contains("`note`"));
}

#[test]
fn cards_show_what_happens_and_hold_until_it_changes() {
    let a = Desk::sample();
    let card = |args: &Value| tools::card(&a, "subsidy_settlement_edit_expense", args, "ko").unwrap_or_else(|e| panic!("{args}: {}", e.1));
    // Changed between the card and the yes.
    let del = json!({ "action": "delete", "ids": [32] });
    let shown = card(&del);
    let mut e = a.get(32);
    e["memo"] = json!("그사이");
    a.save(e);
    let rev = a.rev();
    assert!(tools::call(&a, "subsidy_settlement_edit_expense", &del, Some(&shown["stamp"]), false).unwrap_err().1.contains("not what the user approved"));
    assert_eq!(a.rev(), rev);
    // The language of the card does not matter to it.
    let en = tools::card(&a, "subsidy_settlement_edit_expense", &del, "en").unwrap_or_else(|e| panic!("{}", e.1));
    assert_eq!(en["stamp"], card(&del)["stamp"]);

    a.card("edit_expense", del);
    assert_eq!(a.no("expense", json!({ "id": 32 })), "error.gone");
    let c = a.card("edit_expense", json!({ "action": "mark_submitted", "ids": [17, 18, 7, 8, 23, 31], "date": "2026-11-01" }));
    assert_eq!(c["rows"][2]["value"].as_str().unwrap().lines().count(), 6, "five, and how many more: {c}");
    assert_eq!((&a.get(17)["state"], &a.get(17)["submitted_on"]), (&json!("submitted"), &json!("2026-11-01")));
    a.card("edit_expense", json!({ "action": "reopen_submitted", "ids": [17], "reason": "다시" }));
    assert_eq!(a.get(17)["state"], "draft");
    a.act("edit_rule", json!({ "action": "set", "rule": "quotes", "value": { "from": 5_000_000, "count": 2 }, "basis": "제10조" })).unwrap();
    let c = a.card("edit_rule", json!({ "action": "confirm", "rules": ["quotes"] }));
    assert!(c.to_string().contains("5,000,000") && c.to_string().contains("제10조"), "{c}");
    let f = a.finding("holder").unwrap();
    a.card("edit_finding", json!({ "action": "confirm", "key": f["key"], "note": "가족 계좌" }));
    assert!(a.finding("holder").is_none());
    a.card("edit_checklist", json!({ "action": "save", "month": "2026-10", "results": [{ "item": "i3", "result": "fine", "action": "" }] }));
    let list = a.ok("checklist", json!({ "month": "2026-10" }));
    assert_eq!(list["rows"].as_array().unwrap().iter().find(|r| r["item"] == "i3").unwrap()["result"], "fine");
    a.card("edit_expense", json!({ "action": "delete_refund", "refund_id": 1 }));
    assert_eq!(a.get(25)["exec"], 500_000);
    a.card("edit_budget", json!({ "action": "delete_change", "id": 1 }));
    let f = a.drop_file("남는 것.txt", "x");
    a.card("edit_file", json!({ "action": "delete", "file_id": f }));
    let line = a.ok("budget.save", json!({ "lines": [{ "category": "새", "item": "것", "base": {} }] }))["ids"][0].clone();
    a.card("edit_budget", json!({ "action": "delete_line", "line_id": line }));
    assert!(tools::card(&a, "subsidy_settlement_edit_budget", &json!({ "action": "delete_line", "line_id": 1 }), "ko").is_err());
    a.card("sample", json!({ "action": "clear" }));
    a.ok("project.save", json!({ "name": "지울 것", "start": "2026-01-01", "end": "2026-12-31", "taxed": true, "funds": [] }));
    let id = a.ok("state", json!({}))["project"]["id"].clone();
    a.card("edit_project", json!({ "action": "delete", "project": id }));
    assert_eq!(a.ok("state", json!({}))["project"], Value::Null);
}

#[test]
fn a_null_argument_counts_as_left_out() {
    let a = Desk::sample();
    let nulls = |args: Value, tool: &str| {
        let mut args = args;
        for t in tools::list(false).iter().filter(|t| t["name"] == format!("subsidy_settlement_{tool}")) {
            for k in t["inputSchema"]["properties"].as_object().unwrap().keys() {
                if args[k].is_null() {
                    args[k] = Value::Null;
                }
            }
        }
        args
    };
    for tool in ["overview", "expenses", "files", "check", "reviews", "import"] {
        assert_eq!(a.tool(tool, nulls(json!({}), tool)), a.tool(tool, json!({})), "{tool}");
    }
    let kind = json!({ "kind": "back" });
    assert_eq!(a.tool("report", nulls(kind.clone(), "report")), a.tool("report", kind));
    let e = a.get(32);
    let fields = json!({ "memo": "메모", "vendor": null, "date": null, "supply": null, "vat": null, "subs": null, "evidence_id": null, "lines": null, "line_id": null });
    a.act("edit_expense", nulls(json!({ "action": "update", "id": 32, "rev": e["rev"], "fields": fields }), "edit_expense")).unwrap();
    let now = a.get(32);
    assert_eq!((&now["memo"], &now["vendor"], &now["evidence"], &now["lines"]), (&json!("메모"), &e["vendor"], &e["evidence"], &e["lines"]));
    let card = nulls(json!({ "action": "delete", "ids": [32] }), "edit_expense");
    a.card("edit_expense", card);
}

#[test]
fn what_a_tool_does_not_know_is_refused() {
    let a = Desk::sample();
    let rev = a.rev();
    for (tool, args, word) in [
        ("edit_expense", json!({ "action": "update", "id": 32, "rev": 1, "fields": { "company": "x" } }), "company"),
        ("edit_expense", json!({ "action": "update", "id": 32, "rev": 1, "fields": { "kind": "invoice" } }), "kind"),
        ("edit_expense", json!({ "action": "update", "id": 32, "rev": 1, "fields": { "number": 30012345 } }), "number"),
        ("edit_rule", json!({ "action": "set", "rule": "none", "basis": 1 }), "basis"),
        ("edit_expense", json!({ "action": "delete", "ids": [32], "note": "x" }), "note"),
        ("edit_expense", json!({ "action": "set_state", "ids": [32], "state": "submitted" }), "draft, ready"),
        ("edit_finding", json!({ "action": "mark_look", "expense_id": 1, "state": "bad" }), "fine"),
        ("edit_budget", json!({ "action": "save_lines", "lines": [{ "name": "x" }] }), "name"),
        ("expenses", json!({ "states": ["open"] }), "draft"),
        ("expenses", json!({ "finding": "bad" }), "need"),
        ("expenses", json!({ "fund": "own" }), "fund"),
        ("expenses", json!({ "from": "10/1" }), "YYYY-MM-DD"),
        ("expenses", json!({ "q": 30012345 }), "`q`"),
        ("expenses", json!({ "id": 32, "states": ["draft"] }), "states"),
        ("expenses", json!({ "evidence": true, "states": ["draft"] }), "states"),
        ("expenses", json!({ "id": 32, "project": 99 }), "project 1"),
        ("check", json!({ "group": "bad" }), "dup"),
        ("report", json!({ "kind": "bad" }), "summary"),
        ("report", json!({}), "kind"),
    ] {
        let said = a.act(tool, args.clone()).unwrap_err();
        assert!(said.contains(word) && !said.starts_with("error."), "{tool} {args}: {said}");
    }
    assert_eq!(a.rev(), rev);
}

#[test]
fn a_usual_item_named_in_english_is_the_one_on_the_screen() {
    let (a, [use_, _]) = Desk::project(true);
    let en = Desk::speaking("en").ok("std", json!({}));
    let cat = en["items"].as_array().unwrap().iter().find(|c| c["code"] == "210").unwrap();
    let line = |i: usize| json!({ "category": cat["name"], "item": cat["items"][i]["name"], "base": {} });
    let said = a.act("edit_budget", json!({ "action": "save_lines", "lines": [line(0)] })).unwrap_err();
    assert!(said.contains(&format!("line {use_}")), "{said}");
    assert_eq!(len(&a.ok("budget", json!({}))["lines"]), 2);
    // One that is not there yet gets the name of the screen.
    a.act("edit_budget", json!({ "action": "save_lines", "lines": [line(1)] })).unwrap();
    let ko = a.ok("std", json!({}))["items"].as_array().unwrap().iter().find(|c| c["code"] == "210").unwrap().clone();
    let new = a.ok("budget", json!({}))["lines"].as_array().unwrap().iter().find(|l| l["code"] == "210-02").unwrap().clone();
    assert_eq!((&new["category"], &new["item"]), (&ko["name"], &ko["items"][1]["name"]));
    // A name of the user's own stays as it was written.
    a.act("edit_budget", json!({ "action": "save_lines", "lines": [{ "category": "Snacks", "item": "Tea", "base": {} }] })).unwrap();
    assert!(a.ok("budget", json!({}))["lines"].to_string().contains("Snacks"));
}

#[test]
fn a_cut_list_says_how_many_there_are() {
    let (a, [use_, _]) = Desk::project(true);
    let rows: Vec<Value> = (0..230).map(|i| json!({ "purpose": format!("용도 {i}"), "vendor": format!("가게 {i}"), "evidence": { "kind": "card", "number": digits("2025-01-02", i), "date": "2025-01-02" }, "lines": [{ "line_id": use_, "supply": 10, "vat": 0, "auto": true }] })).collect();
    a.ok("adds", json!({ "who": "me", "expenses": rows }));
    let check = |args: Value| a.tool("check", args);
    let group = |v: &Value| v["result"]["groups"].as_array().unwrap().iter().find(|g| g["group"] == "period").unwrap().clone();
    let all = check(json!({ "group": "period" }));
    let g = group(&all);
    let total = n(&g["count"]);
    assert!(total >= 230 && len(&g["findings"]) == 200 && n(&g["left_out"]) == total - 200, "{total}");
    assert!(all["summary"].as_str().unwrap().contains(&format!("{total} findings to look at in `period`")), "{}", all["summary"]);
    assert!(check(json!({ "group": "vendor" }))["summary"].as_str().unwrap().contains(": 0 findings"));
    for f in a.findings().iter().filter(|f| f["group"] == "period") {
        a.ok("finding.act", json!({ "key": f["key"], "note": "봄", "confirm": true }));
    }
    let done = check(json!({}));
    assert_eq!((len(&done["result"]["acted"]), n(&done["result"]["acted_left_out"])), (200, total - 200));
    assert!(done["summary"].as_str().unwrap().contains(&format!("{total} looked into")));
    let found = a.tool("expenses", json!({}))["result"].clone();
    assert_eq!((&found["count"], len(&found["rows"])), (&json!(230), 100));
}

#[test]
fn the_rest_of_the_screen_through_tools() {
    let a = Desk::sample();
    // What one `add` put in goes out again.
    let item = a.ok("budget", json!({}))["lines"][0]["item"].clone();
    let category = a.ok("budget", json!({}))["lines"][0]["category"].clone();
    let row = json!({ "purpose": "문구", "date": "2026-10-05", "vendor": "바다문구", "kind": "card", "number": "77", "supply": 1_000, "item": item, "category": category });
    let out = a.tool("edit_expense", json!({ "action": "add", "expenses": [row] }))["result"].clone();
    assert_eq!(len(&out["added"]), 1, "{out}");
    a.act("edit_expense", json!({ "action": "undo_add", "batch": out["batch"] })).unwrap();
    assert_eq!(a.no("expense", json!({ "id": out["added"][0]["id"] })), "error.gone");
    assert!(a.act("edit_expense", json!({ "action": "undo_add", "batch": out["batch"] })).is_err());
    // A refund: read with its expense, then changed.
    let e = a.tool("expenses", json!({ "id": 25 }))["result"]["expense"].clone();
    assert_eq!(e["refunds"][0]["id"], 1, "{e}");
    a.act("edit_expense", json!({ "action": "change_refund", "refund_id": 1, "rev": e["rev"], "received": "2026-12-01" })).unwrap();
    assert!(a.act("edit_expense", json!({ "action": "change_refund", "refund_id": 1, "rev": e["rev"], "received": "2026-12-02" })).unwrap_err().contains("changed since"));
    let now = a.ok("refunds", json!({ "expense_id": 25 }))["items"][0].clone();
    assert_eq!((&now["received"], &now["reason"], &now["supply"]), (&json!("2026-12-01"), &e["refunds"][0]["reason"], &e["refunds"][0]["supply"]));
    // A finding looked into, and open again.
    let key = a.finding("holder").unwrap()["key"].clone();
    a.card("edit_finding", json!({ "action": "confirm", "key": key, "note": "가족 계좌" }));
    a.act("edit_finding", json!({ "action": "reopen", "key": key })).unwrap();
    assert!(a.finding("holder").is_some());
    assert!(a.act("edit_finding", json!({ "action": "reopen", "key": key })).is_err());
    // What the AI pointed out.
    a.db().unwrap().execute("INSERT OR REPLACE INTO looks (expense_id, reason, at) VALUES (3, '목적과 달라 보임', 1)", []).unwrap();
    a.card("edit_finding", json!({ "action": "mark_look", "expense_id": 3, "state": "raised" }));
    assert!(a.tool("check", json!({}))["result"]["looks"]["items"].as_array().unwrap().iter().any(|k| k["expense"]["id"] == 3 && k["state"] == "raised"));
    // More evidence with money left than the entry form suggests at once.
    let of = a.ok("project.save", json!({ "name": "증빙 사업", "start": "2026-01-01", "end": "2026-12-31", "taxed": true, "funds": [] }))["id"].clone();
    let rows: Vec<Value> = (0..120).map(|i| json!({ "purpose": "나눔", "vendor": "들꽃", "evidence": { "kind": "card", "number": format!("E{i}"), "date": "2026-05-01", "amount": 100 }, "lines": [{ "supply": 10, "vat": 0 }] })).collect();
    a.ok("adds", json!({ "project": of, "who": "me", "expenses": rows }));
    let v = a.tool("expenses", json!({ "project": of, "evidence": true }))["result"].clone();
    assert_eq!((&v["count"], len(&v["evidence"]), &v["left_out"]), (&json!(120), 100, &json!(20)));
    a.ok("project.delete", json!({ "id": of }));
    // Files, by name and label only.
    let f = a.drop_file("흐린 영수증.txt", "속 내용");
    let files = a.tool("files", json!({ "loose": true }))["result"].clone();
    assert!(files["files"].as_array().unwrap().iter().any(|x| x["id"] == f) && !files.to_string().contains("속 내용"), "{files}");
    a.act("edit_file", json!({ "action": "update", "file_id": f, "link": [32] })).unwrap();
    assert!(!a.tool("files", json!({ "loose": true }))["result"].to_string().contains("흐린 영수증"));
    // An evidence two expenses are on.
    let (one, two) = (a.get(31), a.get(32));
    a.act("edit_expense", json!({ "action": "update", "id": 32, "rev": two["rev"], "fields": { "evidence_id": one["evidence"]["id"] } })).unwrap();
    assert_eq!(a.get(32)["evidence"]["id"], one["evidence"]["id"]);
    a.act("edit_expense", json!({ "action": "update", "id": 32, "rev": a.get(32)["rev"], "fields": { "evidence_id": 0 } })).unwrap();
    assert_ne!(a.get(32)["evidence"]["id"], one["evidence"]["id"]);
    a.act("edit_rule", json!({ "action": "set", "rule": "holder", "on": false })).unwrap();
    assert!(a.finding("holder").is_none());
    a.act("edit_project", json!({ "action": "open", "project": 1 })).unwrap();
    assert!(a.tool("overview", json!({ "usual_items": true }))["result"]["usual_items"].is_array());
}

#[test]
fn a_checklist_result_keeps_what_was_written() {
    let a = Desk::sample();
    a.card("edit_checklist", json!({ "action": "save", "month": "2026-10", "results": [{ "item": "i3", "result": "need", "action": "다시 보기" }] }));
    a.card("edit_checklist", json!({ "action": "save", "month": "2026-10", "results": [{ "item": "i3", "result": "fine" }] }));
    let list = a.ok("checklist", json!({ "month": "2026-10" }));
    let row = list["rows"].as_array().unwrap().iter().find(|r| r["item"] == "i3").unwrap();
    assert_eq!((&row["result"], &row["action"]), (&json!("fine"), &json!("다시 보기")));
}

#[test]
fn the_bulk_table_through_tools() {
    let (a, _) = Desk::project(true);
    assert!(a.act("edit_import", json!({ "action": "add_row" })).is_err());
    a.ok("import.read", json!({ "text": "용도\t증빙 종류\t증빙일\t거래처\t세목\t공급가액\n다과\t카드\t2026-05-01\t하늘가게\t일반수용비\t1000\n음료\t카드\t2026-05-02\t\t일반수용비\t2000" }));
    let v = a.tool("import", json!({}))["result"].clone();
    assert_eq!((&v["count"], &v["pages"], len(&v["rows"])), (&json!(2), &json!(1), 2), "{v}");
    let index = |col: &str| v["columns"].as_array().unwrap().iter().find(|c| c["col"] == col).map(|c| c["index"].clone());
    for (col, i) in [("purpose", 0), ("kind", 1), ("date", 2), ("vendor", 3), ("item", 4), ("supply", 5)] {
        if index(col).is_none() {
            a.act("edit_import", json!({ "action": "match_columns", "columns": [{ "index": i, "field": col }] })).unwrap();
        }
    }
    let rev = a.rev();
    let row = a.tool("import", json!({}))["result"]["rows"][1].clone();
    a.act("edit_import", json!({ "action": "update_row", "n": row["n"], "values": { "vendor": "바다가게" } })).unwrap();
    assert!(a.rev() > rev, "the open table has to hear of it");
    let out = a.act("edit_import", json!({ "action": "add_row" })).unwrap()["result"]["row"].clone();
    a.act("edit_import", json!({ "action": "remove_row", "n": out["n"] })).unwrap();
    a.act("edit_import", json!({ "action": "choose_row", "n": row["n"], "on": true })).unwrap();
    assert_eq!(a.act("edit_import", json!({ "action": "save" })).unwrap()["result"]["n"], 2);
    a.ok("import.read", json!({ "text": "용도\t거래처\n다과\t하늘가게" }));
    a.card("edit_import", json!({ "action": "clear" }));
    assert_eq!(a.ok("import", json!({})), Value::Null);
}

#[test]
fn the_widget_reads_the_open_project() {
    assert_eq!(Desk::new().ok("brief", json!({}))["project"], Value::Null);
    let a = Desk::sample();
    let v = a.ok("brief", json!({}))["project"].clone();
    assert_eq!((&v["left"], &v["budget"], &v["need"]), (&json!(4_000_000), &json!(50_000_000), &json!(16)));
}

// ---------- the rest ----------
#[test]
fn with_no_project_yet() {
    let a = Desk::new();
    let s = a.ok("state", json!({}));
    assert_eq!((&s["project"], &s["counts"]["need"]), (&Value::Null, &json!(0)));
    assert!(a.no("check", json!({})).starts_with("error."));
    assert_eq!(a.tool("overview", json!({}))["result"]["projects"], json!([]));
    assert!(a.call("nope", &json!({})).is_err());
}

/// `check`, `expenses` and `report` over 5,000 expenses. The limit counts for a release build.
#[test]
fn five_thousand_expenses() {
    let (a, [use_, trip]) = Desk::project(true);
    for round in 0..5 {
        let rows: Vec<Value> = (0..1_000).map(|i| {
            let k = round * 1_000 + i;
            let date = format!("2026-{:02}-{:02}", 3 + k % 10, 1 + k % 28);
            json!({ "purpose": format!("용도 {k}"), "vendor": format!("거래처 {}", k % 700), "evidence": { "kind": "etax", "number": digits(&date, k), "date": date }, "lines": [{ "line_id": if k % 2 == 0 { use_ } else { trip }, "supply": 1_000 + k, "vat": 100, "auto": true }] })
        }).collect();
        a.ok("adds", json!({ "who": "me", "expenses": rows }));
    }
    let one = |name: &str, args: Value| {
        let start = Instant::now();
        a.ok(name, args.clone());
        let took = start.elapsed();
        eprintln!("{name} {args}: {took:?}");
        assert!(cfg!(debug_assertions) || took.as_millis() < 300, "{name} {args}: {took:?}");
    };
    for (name, args) in [("check", json!({})), ("state", json!({})), ("expenses", json!({})), ("expenses", json!({ "finding": "need", "sort": "exec" })), ("budget", json!({})), ("expense", json!({ "id": 7 })), ("checklist", json!({ "month": "2026-05" }))] {
        one(name, args);
    }
    for kind in ["summary", "daily", "index", "funds", "back"] {
        one("report", json!({ "kind": kind }));
    }
    let one_more = json!({ "expense": { "purpose": "하나 더", "lines": [{ "supply": 1 }] } });
    assert_eq!(a.no("expense.save", one_more), "error.too_many_expenses");
}
