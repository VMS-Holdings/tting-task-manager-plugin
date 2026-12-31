use crate::app::{App, METHODS};
use crate::book::{fiscal_year, rate};
use crate::mcp::Server;
use crate::text::Texts;
use crate::{LANGS, dates, db, edit, find_app_env, sample, tools};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

fn call(app: &App, method: &str, args: Value) -> Value {
    let out = app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"));
    assert!(!edit::broken(&app.db().unwrap()).unwrap(), "{method} broke the ledger");
    out
}

/// A call that has to save.
fn save(app: &App, method: &str, args: Value) -> Value {
    let out = call(app, method, args);
    assert!(out["stop"].is_null(), "{method}: {out}");
    out
}

fn fails(app: &App, method: &str, args: Value) -> String {
    let rev = call(app, "rev", json!({}));
    let e = app.call(method, &args).unwrap_err().1;
    assert_eq!(call(app, "rev", json!({})), rev);
    e
}

fn stops(app: &App, method: &str, args: Value) -> Value {
    let rev = call(app, "rev", json!({}));
    let out = call(app, method, args);
    assert!(out["stop"].is_string(), "{method}: {out}");
    assert_eq!(call(app, "rev", json!({})), rev);
    out
}

/// Whole money as the hundredths the ledger keeps.
fn won(v: i64) -> i64 {
    v * 100
}

fn with(mut a: Value, more: Value) -> Value {
    a.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    a
}

fn new_id(v: &Value) -> i64 {
    v["ids"][0].as_i64().unwrap()
}

/// One project with one item and the third of the first funds, in 2026.
struct Desk {
    app: Arc<App>,
    project: i64,
    item: i64,
    other: i64,
    fund: i64,
}

impl Desk {
    fn new() -> Self {
        let app = App::test("ko");
        let project = new_id(&save(&app, "project.save", json!({ "name": "돌봄", "start": 1 })));
        let item = new_id(&save(&app, "account.save", json!({ "side": "out", "name": "사업비" })));
        let other = new_id(&save(&app, "account.save", json!({ "side": "out", "name": "운영비" })));
        let fund = call(&app, "state", json!({}))["funds"][2]["id"].as_i64().unwrap();
        Desk { app, project, item, other, fund }
    }

    fn cell(&self) -> Value {
        json!({ "project": self.project, "year": 2026, "account": self.item, "fund": self.fund })
    }

    fn budget(&self, account: i64, amount: i64, was: i64) -> Value {
        json!({ "project": self.project, "year": 2026, "cells": [{ "account": account, "fund": self.fund, "amount": won(amount), "was": won(was) }] })
    }

    fn change(&self, kind: &str, lines: &[(i64, i64)]) -> i64 {
        let lines: Vec<Value> = lines.iter().map(|(x, v)| json!({ "account": x, "fund": self.fund, "amount": won(*v) })).collect();
        new_id(&save(&self.app, "change.save", json!({ "project": self.project, "year": 2026, "kind": kind, "title": "증액", "lines": lines })))
    }

    fn approve(&self, id: i64) -> Value {
        call(&self.app, "change.approve", json!({ "id": id, "rev": self.rev("change", id), "day": "2026-03-12", "note": "" }))
    }

    fn rev(&self, kind: &str, id: i64) -> i64 {
        crate::views::one(&self.app.db().unwrap(), kind, id).unwrap().unwrap()["rev"].as_i64().unwrap()
    }

    fn paper(&self, amount: i64) -> Value {
        with(self.cell(), json!({ "day": "2026-06-01", "amount": won(amount), "what": "천막", "vendor": "한빛" }))
    }

    fn order(&self, amount: i64) -> i64 {
        new_id(&save(&self.app, "order.save", with(self.paper(amount), json!({ "over_ok": true }))))
    }

    fn spend(&self, amount: i64, more: Value) -> i64 {
        new_id(&save(&self.app, "spend.save", with(with(self.paper(amount), json!({ "over_ok": true })), more)))
    }

    /// Budget, spent, open and left of an item.
    fn sums(&self, account: i64) -> [i64; 4] {
        let v = call(&self.app, "cell", with(self.cell(), json!({ "account": account })));
        ["budget", "spent", "open", "left"].map(|k| v[k].as_i64().unwrap() / 100)
    }
}

#[test]
fn follows_the_seven_steps() {
    let d = Desk::new();
    save(&d.app, "budget.save", d.budget(d.item, 16_000_000, 0));
    assert_eq!(d.sums(d.item), [16_000_000, 0, 0, 16_000_000]);
    d.approve(d.change("adjust", &[(d.item, 2_000_000)]));
    assert_eq!(d.sums(d.item), [18_000_000, 0, 0, 18_000_000]);
    let waiting = d.change("adjust", &[(d.item, 3_000_000)]);
    assert_eq!(d.sums(d.item), [18_000_000, 0, 0, 18_000_000]);
    d.spend(5_000_000, json!({}));
    assert_eq!(d.sums(d.item), [18_000_000, 5_000_000, 0, 13_000_000]);
    let first = d.order(4_000_000);
    assert_eq!(d.sums(d.item), [18_000_000, 5_000_000, 4_000_000, 9_000_000]);
    d.spend(1_500_000, json!({ "order": first }));
    assert_eq!(d.sums(d.item), [18_000_000, 6_500_000, 2_500_000, 9_000_000]);
    d.order(2_500_000);
    assert_eq!(d.sums(d.item), [18_000_000, 6_500_000, 5_000_000, 6_500_000]);
    let report = call(&d.app, "report", with(d.cell(), json!({ "account": null, "fund": null, "by": "account" })));
    assert_eq!((&report["total"]["rate"], &report["wait"], &report["short"]), (&json!(361), &json!(won(3_000_000)), &json!(0)));
    let seen = call(&d.app, "cell", d.cell());
    assert_eq!((&seen["base"], &seen["changes"], &seen["wait"]), (&json!(won(16_000_000)), &json!(won(2_000_000)), &json!(won(3_000_000))));

    // Paying more than was ordered.
    let more = save(&d.app, "spend.save", with(d.paper(2_700_000), json!({ "order": first })));
    assert_eq!(d.sums(d.item), [18_000_000, 9_200_000, 2_500_000, 6_300_000]);
    call(&d.app, "undo", json!({ "batch": more["batch"] }));
    // Closing gives the rest back, opening again takes it.
    let state = |to: &str| json!({ "id": first, "rev": d.rev("order", first), "to": to });
    save(&d.app, "order.state", state("closed"));
    assert_eq!(d.sums(d.item), [18_000_000, 6_500_000, 2_500_000, 9_000_000]);
    let back = with(d.paper(500_000), json!({ "order": first, "refund": true }));
    let refund = save(&d.app, "spend.save", back.clone());
    assert_eq!(d.sums(d.item)[3], 9_500_000);
    call(&d.app, "undo", json!({ "batch": refund["batch"] }));
    save(&d.app, "order.state", state("open"));
    assert_eq!(d.sums(d.item)[3], 6_500_000);
    // Money back from an open order can be spent on it again.
    let refund = save(&d.app, "spend.save", back);
    assert_eq!(d.sums(d.item), [18_000_000, 6_000_000, 5_500_000, 6_500_000]);
    call(&d.app, "undo", json!({ "batch": refund["batch"] }));
    // Too much ordered is below zero, not zero.
    let third = d.order(7_000_000);
    assert_eq!(d.sums(d.item), [18_000_000, 6_500_000, 12_000_000, -500_000]);
    save(&d.app, "delete", json!({ "kind": "order", "ids": [third] }));
    d.approve(waiting);
    assert_eq!(d.sums(d.item), [21_000_000, 6_500_000, 5_000_000, 9_500_000]);
    save(&d.app, "change.unapprove", json!({ "id": waiting, "rev": d.rev("change", waiting) }));
    d.approve(d.change("move", &[(d.item, -1_000_000), (d.other, 1_000_000)]));
    assert_eq!((d.sums(d.item)[3], d.sums(d.other)[3]), (5_500_000, 1_000_000));
    assert_eq!(call(&d.app, "report", json!({ "project": d.project, "year": 2026, "by": "project" }))["total"]["left"], won(6_500_000));
}

#[test]
fn counts_money_that_came_back_and_cells_without_a_budget() {
    let d = Desk::new();
    save(&d.app, "budget.save", d.budget(d.item, 1_000_000, 0));
    d.spend(200_000, json!({ "refund": true }));
    assert_eq!(d.sums(d.item), [1_000_000, -200_000, 0, 1_200_000]);
    d.spend(300_000, json!({ "account": d.other }));
    assert_eq!(d.sums(d.other), [0, 300_000, 0, -300_000]);
    let rows = call(&d.app, "report", json!({ "project": 0, "year": 2026, "by": "account" }))["rows"].clone();
    assert_eq!((&rows[0]["rate"], &rows[1]["rate"], &rows[1]["short"]), (&json!(-200), &json!(null), &json!(1)));
    assert_eq!((rate(18, 6), rate(0, 5), rate(-1, 5), rate(1000, 5), rate(2000, 1)), (Some(333), None, None, Some(5), Some(1)));
}

fn sampled(lang: &str) -> Arc<App> {
    let app = App::test(lang);
    assert_eq!(save(&app, "sample.load", json!({}))["added"], true);
    app
}

fn this_year() -> i64 {
    dates::today()[..4].parse().unwrap()
}

/// Left of the rows of the first level, by name.
fn lefts(report: &Value) -> Vec<(String, i64)> {
    let rows = report["rows"].as_array().unwrap().iter().filter(|r| r["depth"] == 1);
    rows.map(|r| (r["name"].as_str().unwrap().to_string(), r["left"].as_i64().unwrap() / 100)).collect()
}

fn list(rows: &[(&str, i64)]) -> Vec<(String, i64)> {
    rows.iter().map(|(n, v)| (n.to_string(), *v)).collect()
}

#[test]
fn the_sample_adds_up_whichever_way_it_is_grouped() {
    let app = sampled("ko");
    let by = |by: &str| call(&app, "report", json!({ "project": 0, "year": this_year(), "by": by }));
    let (accounts, projects, funds) = (by("account"), by("project"), by("fund"));
    assert_eq!(lefts(&projects), list(&[("마을 돌봄", 19_840_000), ("동네 카페", 11_890_000), ("마을 축제", 7_950_000)]));
    assert_eq!(lefts(&accounts), list(&[("사업비", 30_050_000), ("운영비", 7_230_000), ("시설비", 2_400_000)]));
    assert_eq!(lefts(&funds), list(&[("보조금", 20_900_000), ("자부담금", 3_230_000), ("후원금", 8_550_000), ("수익사업", 7_000_000)]));
    for r in [&accounts, &projects, &funds] {
        let t = &r["total"];
        assert_eq!(["budget", "spent", "open", "left"].map(|k| t[k].as_i64().unwrap() / 100), [108_800_000, 59_620_000, 9_500_000, 39_680_000]);
        assert_eq!((&t["rate"], &t["short"], &r["short"], &r["wait"]), (&json!(548), &json!(1), &json!(1), &json!(won(3_000_000))));
        let across: i64 = t["funds"].as_object().unwrap().values().map(|f| f["left"].as_i64().unwrap()).sum();
        assert_eq!(across, won(39_680_000));
    }
    let state = call(&app, "state", json!({}));
    let id = |list: &str, name: &str| state[list].as_array().unwrap().iter().find(|x| x["name"] == name && x["leaf"] != false).unwrap()["id"].clone();
    for (project, account, fund, want) in [
        ("마을 돌봄", "프로그램 운영", "후원금", [18_000_000, 6_500_000, 5_000_000, 6_500_000]),
        ("마을 돌봄", "강사비", "보조금", [24_000_000, 14_400_000, 0, 9_600_000]),
        ("마을 돌봄", "임차료", "보조금", [12_000_000, 9_000_000, 0, 3_000_000]),
        ("마을 돌봄", "사무용품", "자부담금", [1_800_000, 1_060_000, 0, 740_000]),
        ("동네 카페", "재료비", "수익사업", [17_000_000, 11_000_000, 0, 6_000_000]),
        ("동네 카페", "장비 구입", "보조금", [9_000_000, 3_300_000, 3_300_000, 2_400_000]),
        ("동네 카페", "임차료", "자부담금", [8_400_000, 6_300_000, 0, 2_100_000]),
        ("동네 카페", "사무용품", "자부담금", [600_000, 210_000, 0, 390_000]),
        ("동네 카페", "사무용품", "수익사업", [1_000_000, 0, 0, 1_000_000]),
        ("마을 축제", "프로그램 운영", "보조금", [10_000_000, 4_100_000, 0, 5_900_000]),
        ("마을 축제", "홍보비", "후원금", [3_000_000, 2_250_000, 1_200_000, -450_000]),
        ("마을 축제", "강사비", "후원금", [4_000_000, 1_500_000, 0, 2_500_000]),
    ] {
        let v = call(&app, "cell", json!({ "project": id("projects", project), "year": this_year(), "account": id("accounts", account), "fund": id("funds", fund) }));
        assert_eq!(["budget", "spent", "open", "left"].map(|k| v[k].as_i64().unwrap() / 100), want, "{project} {account} {fund}");
    }
    let short = call(&app, "report", json!({ "project": 0, "year": this_year(), "by": "account", "short": true }));
    assert_eq!((&short["total"]["left"], short["rows"].as_array().unwrap().len()), (&json!(won(-450_000)), 3));
    let sums = |view: &str| { let v = call(&app, "budget", json!({ "project": 0, "year": this_year(), "side": "out", "view": view })); (v["sum_in"].as_i64().unwrap() / 100, v["sum_out"].as_i64().unwrap() / 100) };
    assert_eq!((sums("base"), sums("budget"), sums("wait")), ((106_800_000, 106_800_000), (108_800_000, 108_800_000), (3_000_000, 3_000_000)));
    assert_eq!(state["counts"], json!({ "wait": 1, "open": 4 }));
    // The one waiting change, once approved.
    let h = call(&app, "changes", json!({ "project": 0, "year": this_year() }))["rows"][0].clone();
    save(&app, "change.approve", json!({ "id": h["id"], "rev": h["rev"], "day": dates::today(), "note": "" }));
    assert_eq!(by("account")["total"]["left"], won(42_680_000));
}

#[test]
fn the_sample_lies_between_the_first_day_and_today() {
    for today in ["2026-01-01", "2026-01-02", "2026-12-31"] {
        let app = App::test("ko");
        app.write(|pen| sample::load(pen, &app.env(), today)).unwrap();
        let c = app.db().unwrap();
        for sql in ["SELECT day FROM spends", "SELECT day FROM orders", "SELECT approved_on FROM changes WHERE status = 'ok'", "SELECT date(made / 1000, 'unixepoch', 'localtime') FROM changes"] {
            for day in db::all(&c, sql, [], |r| r.get::<_, String>(0)).unwrap() {
                assert!(*day >= *"2026-01-01" && *day <= *today, "{day} is not up to {today}");
            }
        }
        assert_eq!(db::count(&c, "SELECT count(*) FROM spends s JOIN orders o ON o.id = s.order_id WHERE s.day < o.day", []).unwrap(), 0);
        assert!(!edit::broken(&c).unwrap());
    }
}

#[test]
fn starts_with_five_funds_only_and_clears_the_sample_but_not_what_the_person_uses() {
    let app = App::test("ko");
    let first = call(&app, "state", json!({}));
    assert_eq!((first["funds"].as_array().unwrap().len(), &first["accounts"], &first["projects"]), (5, &json!([]), &json!([])));
    assert_eq!((&first["currency"], &first["rev"]), (&json!({ "code": "KRW", "digits": 0 }), &json!(0)));

    let mine = new_id(&save(&app, "project.save", json!({ "name": "마을 돌봄" })));
    save(&app, "sample.load", json!({}));
    assert_eq!(call(&app, "sample.load", json!({}))["added"], false);
    let state = call(&app, "state", json!({}));
    assert_eq!((state["projects"].as_array().unwrap().len(), &state["projects"][1]["name"]), (4, &json!("마을 돌봄 2")));
    assert_eq!(state["funds"].as_array().unwrap().len(), 5);
    let leaf = |name: &str| state["accounts"].as_array().unwrap().iter().find(|x| x["name"] == name).unwrap()["id"].clone();
    let row = |project: &Value| json!({ "project": project, "account": leaf("홍보비"), "fund": state["funds"][0]["id"], "day": dates::today(), "amount": 100, "what": "x", "over_ok": true });
    save(&app, "spend.save", row(&json!(mine)));
    let own = save(&app, "spend.save", row(&state["projects"][1]["id"]));
    assert_eq!(stops(&app, "sample.clear", json!({})), json!({ "stop": "own", "n": 1 }));
    save(&app, "undo", json!({ "batch": own["batch"] }));
    let cleared = save(&app, "sample.clear", json!({}));
    let after = call(&app, "state", json!({}));
    let names: Vec<&str> = after["accounts"].as_array().unwrap().iter().map(|x| x["name"].as_str().unwrap()).collect();
    assert_eq!((names, after["projects"].as_array().unwrap().len(), &after["sample"]), (vec!["사업비", "프로그램비", "홍보비"], 1, &json!(false)));
    save(&app, "undo", json!({ "batch": cleared["batch"] }));
    let again = call(&app, "state", json!({}));
    assert_eq!((again["accounts"].as_array().unwrap().len(), again["projects"].as_array().unwrap().len()), (16, 4));
}

#[test]
fn the_sample_leaves_the_items_of_the_person_alone() {
    let d = Desk::new();
    // An amount sits where the sample wants items below, so it makes its own beside it.
    save(&d.app, "budget.save", d.budget(d.item, 1000, 0));
    save(&d.app, "sample.load", json!({}));
    let state = call(&d.app, "state", json!({}));
    let tops: Vec<&str> = state["accounts"].as_array().unwrap().iter().filter(|x| x["depth"] == 1 && x["side"] == "out").map(|x| x["name"].as_str().unwrap()).collect();
    assert_eq!(tops, ["사업비", "운영비", "사업비 2", "시설비"]);
    assert_eq!(d.sums(d.item)[0], 1000);
}

#[test]
fn moves_between_items_have_to_come_out_even_for_each_fund() {
    let d = Desk::new();
    let line = |account: i64, fund: i64, v: i64| json!({ "account": account, "fund": fund, "amount": won(v) });
    let change = |kind: &str, lines: Value| json!({ "project": d.project, "year": 2026, "kind": kind, "title": "옮기기", "lines": lines });
    let two = json!([line(d.item, d.fund, -500), line(d.other, d.fund - 1, 500)]);
    assert_eq!(fails(&d.app, "change.save", change("move", two.clone())), "error.unbalanced");
    save(&d.app, "change.save", change("adjust", two));
    let ins = new_id(&save(&d.app, "account.save", json!({ "side": "in", "name": "수입" })));
    assert_eq!(fails(&d.app, "change.save", change("move", json!([line(d.item, d.fund, -500), line(ins, d.fund, 500)]))), "error.move_in");
    save(&d.app, "change.save", change("adjust", json!([line(ins, d.fund, 500)])));
    assert_eq!(fails(&d.app, "change.save", change("adjust", json!([line(d.item, d.fund, 0)]))), "error.lines");
    assert_eq!(fails(&d.app, "change.save", with(change("adjust", json!([line(d.item, d.fund, 5)])), json!({ "title": " " }))), "error.title");
}

#[test]
fn an_approval_waits_for_its_day_and_never_goes_below_zero() {
    let d = Desk::new();
    save(&d.app, "budget.save", d.budget(d.item, 1_000_000, 0));
    d.spend(800_000, json!({}));
    let cut = d.change("adjust", &[(d.item, -500_000)]);
    let ask = |more: Value| with(json!({ "id": cut, "rev": d.rev("change", cut), "day": "2026-03-01", "note": "" }), more);
    assert_eq!(fails(&d.app, "change.approve", ask(json!({ "day": "2999-01-01" }))), "error.future");
    assert_eq!(fails(&d.app, "change.approve", ask(json!({ "day": "2026-02-30" }))), "error.day");
    let seen = call(&d.app, "change", json!({ "id": cut }));
    assert_eq!((&seen["lines"][0]["left_before"], &seen["lines"][0]["left_after"]), (&json!(won(200_000)), &json!(won(-300_000))));
    assert_eq!(seen["shorts"], json!([{ "name": "돌봄 · 사업비 · 후원금", "left": won(-300_000) }]));
    assert_eq!(stops(&d.app, "change.approve", ask(json!({})))["cells"], seen["shorts"]);
    save(&d.app, "change.approve", ask(json!({ "over_ok": true })));
    assert_eq!(d.sums(d.item), [500_000, 800_000, 0, -300_000]);
    // The approved one shows what was there without it.
    let seen = call(&d.app, "change", json!({ "id": cut }));
    assert_eq!((&seen["lines"][0]["budget_before"], &seen["lines"][0]["budget_after"]), (&json!(won(1_000_000)), &json!(won(500_000))));
    let row = json!({ "id": cut, "rev": d.rev("change", cut), "project": d.project, "year": 2026, "kind": "adjust", "title": "x", "lines": [{ "account": d.item, "fund": d.fund, "amount": 1 }] });
    assert_eq!(fails(&d.app, "change.save", row), "error.approved");
    assert_eq!(fails(&d.app, "delete", json!({ "kind": "change", "ids": [cut] })), "error.approved");

    let deep = d.change("adjust", &[(d.item, -600_000)]);
    assert_eq!(d.approve(deep), json!({ "stop": "negative", "cells": [{ "name": "돌봄 · 사업비 · 후원금", "amount": won(-100_000) }] }));
    assert_eq!(stops(&d.app, "budget.save", d.budget(d.item, 400_000, 1_000_000))["stop"], "negative");
    // Taking an approval back can leave another one without the money it moved.
    let more = d.change("adjust", &[(d.other, 100)]);
    d.approve(more);
    d.approve(d.change("adjust", &[(d.other, -100)]));
    assert_eq!(stops(&d.app, "change.unapprove", json!({ "id": more, "rev": d.rev("change", more) }))["stop"], "negative");
}

#[test]
fn puts_a_day_in_its_fiscal_year() {
    for (day, start, year) in [("2026-12-31", 1, 2026), ("2027-01-01", 1, 2027), ("2027-02-28", 3, 2026), ("2027-03-01", 3, 2027), ("2028-02-29", 3, 2027), ("2026-12-31", 12, 2026), ("2026-11-30", 12, 2025)] {
        assert_eq!(fiscal_year(day, start), year, "{day} from month {start}");
    }
    assert_eq!(dates::span(2027, 3), ("2027-03-01".into(), "2028-02-29".into()));
    assert_eq!(dates::span(2026, 3), ("2026-03-01".into(), "2027-02-28".into()));
    let d = Desk::new();
    let school = new_id(&save(&d.app, "project.save", json!({ "name": "어린이집", "start": 3 })));
    let spend = |day: &str| save(&d.app, "spend.save", with(d.paper(10), json!({ "project": school, "day": day, "over_ok": true })));
    spend("2028-02-29");
    spend("2028-03-01");
    assert_eq!(fails(&d.app, "spend.save", with(d.paper(10), json!({ "day": "2027-02-29" }))), "error.day");
    for y in [2027, 2028] {
        let v = call(&d.app, "spends", json!({ "project": school, "year": y, "group": "day" }));
        assert_eq!((&v["n"], &v["groups"][0]["rows"][0]["no"]), (&json!(1), &json!(format!("{y}-001"))));
    }
    assert_eq!(fails(&d.app, "project.save", json!({ "id": school, "rev": 1, "name": "어린이집", "start": 1 })), "error.start_locked");
    save(&d.app, "project.save", json!({ "id": school, "rev": 1, "name": "어린이집 2", "start": 3 }));
}

#[test]
fn an_order_keeps_its_year_and_its_payments_follow_it() {
    let d = Desk::new();
    let order = d.order(1000);
    let pay = d.spend(400, json!({ "order": order, "day": "2027-01-05", "project": null, "account": null, "fund": null }));
    let seen = |id: i64| crate::views::one(&d.app.db().unwrap(), "spend", id).unwrap().unwrap();
    assert_eq!((&seen(pay)["year"], &seen(pay)["no"]), (&json!(2026), &json!("2026-001")));
    let other = new_id(&save(&d.app, "project.save", json!({ "name": "카페" })));
    let moved = with(d.paper(1000), json!({ "id": order, "rev": d.rev("order", order), "project": other, "account": d.other, "day": "2025-03-01", "over_ok": true }));
    let look = call(&d.app, "preview", with(moved.clone(), json!({ "kind": "order", "seen_year": 2026 })));
    assert_eq!((&look["moves_pays"], &look["year"], &look["out_of_year"], &look["before"], &look["after"]), (&json!(1), &json!(2025), &json!(true), &json!(0), &json!(won(-1000))));
    let done = save(&d.app, "order.save", moved);
    assert_eq!((&seen(pay)["project"], &seen(pay)["account"], &seen(pay)["no"]), (&json!(other), &json!(d.other), &json!("2025-001")));
    save(&d.app, "undo", json!({ "batch": done["batch"] }));
    assert_eq!((&seen(pay)["project"], &seen(pay)["no"]), (&json!(d.project), &json!("2026-001")));
    // Payments of an order stay in place, the rest move.
    let free = d.spend(5, json!({}));
    let v = save(&d.app, "spends.move", json!({ "ids": [pay, free], "account": d.other }));
    assert_eq!((&v["n"], &v["skipped"], &seen(free)["account"]), (&json!(1), &json!(1), &json!(d.other)));
    // Taken off the order, the payment stays in the cell and the order is owed again.
    save(&d.app, "spend.save", with(d.paper(400), json!({ "id": pay, "rev": d.rev("spend", pay), "over_ok": true })));
    assert_eq!(call(&d.app, "order", json!({ "id": order }))["left"], won(1000));
}

#[test]
fn a_closed_order_takes_no_new_payment_until_it_is_opened() {
    let d = Desk::new();
    let order = d.order(1000);
    let pay = d.spend(400, json!({ "order": order }));
    let state = |to: &str| json!({ "id": order, "rev": d.rev("order", order), "to": to });
    assert_eq!(fails(&d.app, "order.state", state("canceled")), "error.order_pays");
    assert_eq!(fails(&d.app, "delete", json!({ "kind": "order", "ids": [order] })), "error.order_pays");
    save(&d.app, "order.state", state("closed"));
    let new = with(d.paper(100), json!({ "order": order, "over_ok": true }));
    assert_eq!(stops(&d.app, "spend.save", new.clone()), json!({ "stop": "order_closed", "order": { "id": order, "what": "천막" } }));
    // What is there can still be corrected.
    save(&d.app, "spend.save", with(d.paper(300), json!({ "id": pay, "rev": d.rev("spend", pay), "order": order, "over_ok": true })));
    save(&d.app, "spend.save", with(new, json!({ "reopen": true })));
    let seen = call(&d.app, "order", json!({ "id": order }));
    assert_eq!((&seen["status"], &seen["left"], &seen["pays"]), (&json!("open"), &json!(won(600)), &json!(2)));
    d.spend(600, json!({ "order": order }));
    let lists = |done: bool| call(&d.app, "orders", json!({ "project": 0, "year": 2026, "done": done }));
    assert_eq!((&lists(false)["n_open"], &lists(true)["rows"][0]["shown"], &lists(true)["rows"][0]["status"]), (&json!(0), &json!("paid"), &json!("open")));
}

#[test]
fn never_more_back_than_was_paid() {
    let d = Desk::new();
    let (order, second) = (d.order(1000), d.order(1000));
    let pay = d.spend(400, json!({ "order": order }));
    let back = |v: i64| with(d.paper(v), json!({ "order": order, "refund": true, "over_ok": true }));
    assert_eq!(fails(&d.app, "spend.save", back(401)), "error.refund_max");
    save(&d.app, "spend.save", back(400));
    let edit = |v: i64, order: i64| with(d.paper(v), json!({ "id": pay, "rev": d.rev("spend", pay), "order": order, "over_ok": true }));
    assert_eq!(fails(&d.app, "spend.save", edit(399, order)), "error.refund_max");
    assert_eq!(fails(&d.app, "spend.save", edit(400, second)), "error.refund_max");
    assert_eq!(fails(&d.app, "delete", json!({ "kind": "spend", "ids": [pay] })), "error.refund_max");
}

#[test]
fn asks_before_a_cell_runs_short() {
    let d = Desk::new();
    save(&d.app, "budget.save", d.budget(d.item, 1000, 0));
    let v = stops(&d.app, "spend.save", d.paper(1200));
    assert_eq!(v, json!({ "stop": "short", "cells": [{ "name": "돌봄 · 사업비 · 후원금", "left": won(-200) }] }));
    let id = new_id(&save(&d.app, "spend.save", with(d.paper(1200), json!({ "over_ok": true }))));
    // Other words on a row that is short already are nothing to ask about.
    let words = with(d.paper(1200), json!({ "id": id, "rev": 1, "what": "큰 천막" }));
    save(&d.app, "spend.save", words);
    assert_eq!(stops(&d.app, "order.save", d.paper(1))["cells"][0]["left"], won(-201));
    // A payment of an order takes nothing more, unless it is over.
    let order = d.order(100);
    save(&d.app, "spend.save", with(d.paper(100), json!({ "order": order })));
    assert_eq!(stops(&d.app, "spend.save", with(d.paper(1), json!({ "order": order })))["stop"], "short");
}

#[test]
fn does_not_write_over_what_someone_else_changed() {
    let d = Desk::new();
    let id = d.spend(100, json!({}));
    let edit = |rev: i64, v: i64| with(d.paper(v), json!({ "id": id, "rev": rev, "over_ok": true }));
    save(&d.app, "spend.save", edit(1, 200));
    let v = stops(&d.app, "spend.save", edit(1, 300));
    assert_eq!((&v["stop"], &v["now"]["amount"], &v["now"]["rev"], &v["mine"]["amount"]), (&json!("conflict"), &json!(won(200)), &json!(2), &json!(won(300))));
    save(&d.app, "spend.save", edit(2, 300));
    save(&d.app, "delete", json!({ "kind": "spend", "ids": [id] }));
    assert_eq!(stops(&d.app, "spend.save", edit(3, 400)), json!({ "stop": "gone" }));
    // A deleted id is never given to a new row.
    assert_ne!(new_id(&save(&d.app, "spend.save", with(edit(3, 400), json!({ "id": null, "rev": null })))), id);

    save(&d.app, "budget.save", d.budget(d.item, 1000, 0));
    let mut both = d.budget(d.item, 3000, 500);
    both["cells"].as_array_mut().unwrap().push(json!({ "account": d.other, "fund": d.fund, "amount": won(7), "was": 0 }));
    assert_eq!(stops(&d.app, "budget.save", both), json!({ "stop": "clash", "cells": [{ "account": d.item, "fund": d.fund, "was": won(500), "now": won(1000) }] }));
    assert_eq!((d.sums(d.item)[0], d.sums(d.other)[0]), (1000, 0));

    // The lines of a change count as the change.
    let h = d.change("adjust", &[(d.item, 5)]);
    let row = json!({ "id": h, "rev": 1, "project": d.project, "year": 2026, "kind": "adjust", "title": "증액", "lines": [{ "account": d.item, "fund": d.fund, "amount": won(6) }] });
    save(&d.app, "change.save", row);
    let v = stops(&d.app, "change.approve", json!({ "id": h, "rev": 1, "day": "2026-03-01", "note": "" }));
    assert_eq!((&v["stop"], &v["now"]["lines"][0]["amount"]), (&json!("conflict"), &json!(won(6))));
}

#[test]
fn takes_back_only_what_nobody_touched_since() {
    let d = Desk::new();
    let made = save(&d.app, "spend.save", with(d.paper(100), json!({ "over_ok": true })));
    let id = new_id(&made);
    save(&d.app, "spend.save", with(d.paper(200), json!({ "id": id, "rev": 1, "over_ok": true })));
    assert_eq!(stops(&d.app, "undo", json!({ "batch": made["batch"] })), json!({ "stop": "stale" }));
    let gone = save(&d.app, "delete", json!({ "kind": "spend", "ids": [id] }));
    let next = d.spend(1, json!({}));
    assert_eq!(save(&d.app, "undo", json!({ "batch": gone["batch"] }))["n"], 1);
    // Someone took number 1 meanwhile.
    let nos: Vec<Value> = call(&d.app, "spends", json!({ "project": 0, "year": 2026, "group": "day" }))["groups"][0]["rows"].as_array().unwrap().iter().map(|r| json!([r["id"], r["no"]])).collect();
    assert_eq!(nos, [json!([next, "2026-001"]), json!([id, "2026-002"])]);
    assert_eq!(stops(&d.app, "undo", json!({ "batch": gone["batch"] }))["stop"], "stale");
    assert_eq!(stops(&d.app, "undo", json!({ "batch": "none" }))["stop"], "stale");

    // An order whose cell changed cannot go back once another payment followed it.
    let order = d.order(1000);
    let moved = save(&d.app, "order.save", with(d.paper(1000), json!({ "id": order, "rev": 1, "account": d.other, "over_ok": true })));
    d.spend(10, json!({ "order": order }));
    assert_eq!(stops(&d.app, "undo", json!({ "batch": moved["batch"] }))["stop"], "stale");
    // Nor a project that is in use by now.
    let p = save(&d.app, "project.save", json!({ "name": "새 사업" }));
    d.spend(1, json!({ "project": new_id(&p) }));
    assert_eq!(stops(&d.app, "undo", json!({ "batch": p["batch"] }))["stop"], "stale");
    // Nor a first budget an approved cut stands on.
    let b = save(&d.app, "budget.save", d.budget(d.item, 1000, 0));
    assert!(d.approve(d.change("adjust", &[(d.item, -50)]))["stop"].is_null());
    assert_eq!(stops(&d.app, "undo", json!({ "batch": b["batch"] }))["stop"], "stale");
}

#[test]
fn deletes_a_project_with_everything_in_it_and_brings_it_back() {
    let app = sampled("ko");
    let state = call(&app, "state", json!({}));
    let look = || call(&app, "report", json!({ "project": 0, "year": this_year(), "by": "project" }));
    let before = look();
    let gone = save(&app, "delete", json!({ "kind": "project", "ids": [state["projects"][0]["id"]] }));
    assert_eq!((&gone["n"], &look()["total"]["left"]), (&json!(1), &json!(won(19_840_000))));
    save(&app, "undo", json!({ "batch": gone["batch"] }));
    assert_eq!(look(), before);
}

#[test]
fn keeps_two_hundred_batches() {
    let d = Desk::new();
    let first = save(&d.app, "spend.save", with(d.paper(1), json!({ "over_ok": true })));
    for _ in 0..200 {
        d.spend(1, json!({}));
    }
    assert_eq!(db::count(&d.app.db().unwrap(), "SELECT count(DISTINCT batch) FROM journal", []).unwrap(), 200);
    assert_eq!(stops(&d.app, "undo", json!({ "batch": first["batch"] }))["stop"], "stale");
}

#[test]
fn an_item_with_amounts_hands_them_to_the_first_item_below() {
    let d = Desk::new();
    save(&d.app, "budget.save", d.budget(d.item, 1000, 0));
    let order = d.order(300);
    d.spend(100, json!({ "order": order }));
    d.approve(d.change("adjust", &[(d.item, 50)]));
    let new = json!({ "side": "in", "parent": d.item, "name": "프로그램비" });
    assert_eq!(stops(&d.app, "account.save", new.clone()), json!({ "stop": "carry", "name": "사업비" }));
    let made = save(&d.app, "account.save", with(new, json!({ "carry": true })));
    assert_eq!((d.sums(new_id(&made)), d.sums(d.item)), ([1050, 100, 200, 750], [1050, 100, 200, 750]));
    assert_eq!(fails(&d.app, "budget.save", d.budget(d.item, 1, 0)), "error.account_leaf");
    assert_eq!(stops(&d.app, "delete", json!({ "kind": "account", "ids": [d.item] }))["by"], json!([{ "what": "children", "n": 1 }]));
    let by = stops(&d.app, "delete", json!({ "kind": "account", "ids": made["ids"] }))["by"].clone();
    assert_eq!(by, json!([{ "what": "budget", "n": 1 }, { "what": "change", "n": 1 }, { "what": "order", "n": 1 }, { "what": "spend", "n": 1 }]));
    save(&d.app, "undo", json!({ "batch": made["batch"] }));
    assert_eq!(call(&d.app, "state", json!({}))["accounts"][0]["used"], 4);
}

#[test]
fn holds_names_and_counts_to_their_limits() {
    let d = Desk::new();
    let app = &d.app;
    assert_eq!(fails(app, "project.save", json!({ "name": "  " })), "error.name");
    assert_eq!(fails(app, "project.save", json!({ "name": "가".repeat(61) })), "error.name_long");
    assert_eq!(fails(app, "project.save", json!({ "name": " 돌봄 " })), "error.name_taken");
    assert_eq!(fails(app, "account.save", json!({ "side": "out", "name": "사업비" })), "error.name_taken");
    save(app, "account.save", json!({ "side": "in", "name": "사업비" }));
    let mut parent = d.item;
    for n in 2..=4 {
        parent = new_id(&save(app, "account.save", json!({ "parent": parent, "name": format!("{n}단계") })));
    }
    assert_eq!(fails(app, "account.save", json!({ "parent": parent, "name": "5단계" })), "error.depth");
    for n in 6..=12 {
        save(app, "fund.save", json!({ "name": format!("재원 {n}") }));
    }
    assert_eq!(fails(app, "fund.save", json!({ "name": "재원 13" })), "error.funds_max");
    let funds: Vec<Value> = call(app, "state", json!({}))["funds"].as_array().unwrap().iter().map(|f| f["id"].clone()).collect();
    assert_eq!(fails(app, "delete", json!({ "kind": "fund", "ids": funds })), "error.funds_min");
    save(app, "delete", json!({ "kind": "fund", "ids": funds[1..] }));

    let spend = |v: Value| with(d.paper(1), json!({ "account": d.other, "fund": funds[0], "amount": v, "over_ok": true }));
    for (v, want) in [(json!(0), "amount"), (json!(-5), "amount"), (json!(null), "amount"), (json!(won(1_000_000_000_000)), "amount_max"), (json!(150), "amount_part")] {
        assert_eq!(fails(app, "spend.save", spend(v)), format!("error.{want}"));
    }
    let most = won(999_999_999_999);
    for _ in 0..90 {
        save(app, "spend.save", spend(json!(most)));
    }
    assert_eq!(fails(app, "spend.save", spend(json!(most))), "error.total_max");
    assert_eq!(fails(app, "spend.save", with(spend(json!(100)), json!({ "account": 999 }))), "error.account");
    let income = call(app, "state", json!({}))["accounts"].as_array().unwrap().iter().find(|x| x["side"] == "in").unwrap()["id"].clone();
    assert_eq!(fails(app, "spend.save", with(spend(json!(100)), json!({ "account": income }))), "error.account_side");
}

#[test]
fn a_currency_without_cents_waits_until_there_are_none() {
    let d = Desk::new();
    save(&d.app, "currency", json!({ "code": "USD" }));
    let id = new_id(&save(&d.app, "spend.save", with(d.paper(1), json!({ "amount": 150, "over_ok": true }))));
    assert_eq!(fails(&d.app, "currency", json!({ "code": "JPY" })), "error.currency_part");
    save(&d.app, "delete", json!({ "kind": "spend", "ids": [id] }));
    save(&d.app, "currency", json!({ "code": "JPY" }));
    assert_eq!(call(&d.app, "state", json!({}))["currency"], json!({ "code": "JPY", "digits": 0 }));
    assert_eq!(call(&App::test("fr"), "state", json!({}))["currency"], json!({ "code": "EUR", "digits": 2 }));
}

#[test]
fn moves_a_row_one_step_among_its_own_kind() {
    let app = App::test("ko");
    save(&app, "accounts.starter", json!({}));
    let names = |depth: i64| call(&app, "state", json!({}))["accounts"].as_array().unwrap().iter().filter(|x| x["depth"] == depth && x["side"] == "out").map(|x| x["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(names(1), ["사업비", "운영비", "시설비"]);
    let item = |name: &str| call(&app, "state", json!({}))["accounts"].as_array().unwrap().iter().find(|x| x["name"] == name).unwrap().clone();
    let up = |x: &Value, dir: i64| save(&app, "place", json!({ "kind": "account", "id": x["id"], "dir": dir }));
    let rent = item("운영비");
    let done = up(&rent, -1);
    assert_eq!((names(1), &item("운영비")["rev"]), (vec!["운영비".to_string(), "사업비".into(), "시설비".into()], &rent["rev"]));
    assert_eq!(up(&rent, -1)["batch"], Value::Null);
    save(&app, "undo", json!({ "batch": done["batch"] }));
    assert_eq!(names(1), ["사업비", "운영비", "시설비"]);
}

#[test]
fn shows_the_cell_before_and_after_without_saving() {
    let d = Desk::new();
    save(&d.app, "budget.save", d.budget(d.item, 1000, 0));
    let order = d.order(400);
    let pay = d.spend(100, json!({ "order": order }));
    let look = |more: Value| call(&d.app, "preview", with(with(d.paper(0), json!({ "kind": "spend", "seen_year": 2026 })), more));
    let ends = |v: &Value| (v["before"].as_i64().unwrap() / 100, v["after"].as_i64().unwrap() / 100);
    assert_eq!(ends(&look(json!({ "amount": won(700) }))), (600, -100));
    assert_eq!(ends(&look(json!({}))), (600, 600));
    assert_eq!(ends(&look(json!({ "amount": won(50), "refund": true }))), (600, 650));
    let v = look(json!({ "amount": won(350), "order": order, "day": "2027-01-02" }));
    assert_eq!((ends(&v), &v["over_order"], &v["order_left"], &v["year_of_order"], &v["year"]), ((600, 550), &json!(won(50)), &json!(won(300)), &json!(2026), &json!(2026)));
    // A row that is being changed does not count twice.
    let v = look(json!({ "id": pay, "amount": won(100), "order": order }));
    assert_eq!((ends(&v), &v["order_left"]), ((600, 600), &json!(won(400))));
    let v = look(json!({ "kind": "order", "id": order, "amount": won(500) }));
    assert_eq!((ends(&v), &v["moves_pays"]), ((900, 500), &json!(0)));
    assert_eq!(look(json!({ "account": null }))["before"], Value::Null);
    assert_eq!((look(json!({ "day": "2999-01-01" }))["future"].clone(), look(json!({ "day": "" }))["year"].clone()), (json!(true), json!(2026)));
    assert_eq!(d.sums(d.item), [1000, 100, 300, 600]);
}

#[test]
fn finds_rows_by_word_number_and_amount() {
    let app = sampled("ko");
    let y = this_year();
    let found = |q: &str| call(&app, "find", json!({ "q": q }))["rows"].as_array().unwrap().iter().map(|r| format!("{} {}", r["kind"].as_str().unwrap(), r["name"].as_str().unwrap())).collect::<Vec<_>>();
    assert_eq!(found("한빛천막"), ["spend 행사 천막 선금", "order 행사 천막"]);
    assert_eq!(found("1,200,000"), ["order 현수막"]);
    assert_eq!(found("증액 가을"), ["change 2차 후원금 증액"]);
    assert_eq!(found(&format!("{y}-001")).len(), 3);
    assert!(found(" ").is_empty() && found("없는 말").is_empty());
    let hint = call(&app, "vendor", json!({ "name": "다온문구", "project": 0 }));
    let hinted = call(&app, "vendor", json!({ "name": "다온문구", "project": call(&app, "state", json!({}))["projects"][0]["id"] }));
    assert_ne!(hint["project"], hinted["project"]);
    assert_eq!(call(&app, "vendor", json!({ "name": "", "project": 0 })), Value::Null);

    let spends = |more: Value| call(&app, "spends", with(json!({ "project": 0, "year": y, "group": "vendor" }), more));
    let all = spends(json!({}));
    assert_eq!((&all["n"], &all["sum"], &all["more"]), (&json!(15), &json!(won(59_620_000)), &json!(false)));
    assert_eq!(spends(json!({ "vendor": "원두상회" }))["sum"], won(14_300_000));
    assert_eq!(spends(json!({ "vendor": "-" }))["n"], 0);
    let top = call(&app, "state", json!({}))["accounts"][0]["id"].clone();
    assert_eq!(spends(json!({ "account": top, "group": "account" }))["groups"].as_array().unwrap().iter().map(|g| g["name"].as_str().unwrap()).collect::<Vec<_>>(), ["프로그램 운영", "강사비", "재료비", "홍보비"]);
}

#[test]
fn saves_the_checked_rows_all_or_none() {
    let d = Desk::new();
    let many = |rows: Value, more: Value| with(json!({ "rows": rows, "heads": [{ "kind": "move", "title": "옮기기", "project": null }], "project": d.project, "year": 2026 }), more);
    let row = |kind: &str, account: Value, amount: i64| json!({ "kind": kind, "head": 0, "day": "2026-05-01", "project": null, "account": account, "path": [], "fund": d.fund, "amount": won(amount), "what": "x", "vendor": "y" });
    let first = |path: Value, fund: Value, amount: i64| with(row("budget", Value::Null, amount), json!({ "path": path, "fund": if fund.is_null() { json!(d.fund) } else { Value::Null }, "fund_name": fund }));
    let v = save(&d.app, "save_many", many(json!([first(json!(["새 관", "새 목"]), Value::Null, 700), first(json!(["새 관", "새 목"]), Value::Null, 300), first(json!(["새 관", "둘째"]), json!("새 재원"), 50), row("budget", json!(d.item), 2000)]), json!({})));
    assert_eq!((&v["n"], &v["kinds"]), (&json!(4), &json!({ "budget": 4 })));
    let state = call(&d.app, "state", json!({}));
    assert_eq!((state["accounts"].as_array().unwrap().len(), &state["funds"][5]["name"]), (5, &json!("새 재원")));
    assert_eq!(call(&d.app, "report", json!({ "project": 0, "year": 2026, "by": "account" }))["total"]["budget"], won(3050));

    let rows = json!([row("spend", json!(d.item), 100), row("order", json!(d.item), 200), row("change", json!(d.item), -50), row("change", json!(d.other), 50)]);
    let v = save(&d.app, "save_many", many(rows, json!({})));
    assert_eq!((&v["n"], &v["kinds"], d.sums(d.item)), (&json!(4), &json!({ "change": 1, "order": 1, "spend": 1 }), [2000, 100, 200, 1700]));
    save(&d.app, "undo", json!({ "batch": v["batch"] }));
    assert_eq!(d.sums(d.item), [2000, 0, 0, 2000]);

    let bad = json!([row("spend", json!(d.item), 1), row("spend", Value::Null, 1)]);
    assert_eq!(stops(&d.app, "save_many", many(bad, json!({}))), json!({ "stop": "row", "row": 1, "error": "error.account" }));
    let uneven = json!([row("spend", json!(d.item), 1), row("change", json!(d.item), 1)]);
    assert_eq!(stops(&d.app, "save_many", many(uneven, json!({}))), json!({ "stop": "row", "row": 1, "error": "error.unbalanced" }));
    let much = json!([row("spend", json!(d.item), 1500), row("spend", json!(d.item), 600)]);
    assert_eq!(stops(&d.app, "save_many", many(much.clone(), json!({})))["cells"][0]["left"], won(-100));
    save(&d.app, "save_many", many(much, json!({ "over_ok": true })));
}

#[test]
fn remembers_where_the_person_was() {
    let app = sampled("ko");
    let p = call(&app, "state", json!({}))["projects"][1]["id"].clone();
    call(&app, "state", json!({ "project": p, "year": 2020 }));
    call(&app, "keep", json!({ "ui": { "tab": "orders" } }));
    let rev = call(&app, "rev", json!({}));
    let back = call(&app, "state", json!({}));
    assert_eq!((&back["project"], &back["year"], &back["ui"]["tab"], &back["rev"]), (&p, &json!(2020), &json!("orders"), &rev["rev"]));
    assert_eq!(back["years"], json!([2019, 2020, 2021, this_year() - 1, this_year(), this_year() + 1]));
    save(&app, "delete", json!({ "kind": "project", "ids": [p] }));
    assert_eq!(call(&app, "state", json!({}))["project"], 0);
}

#[test]
fn a_lone_project_is_open_by_itself() {
    let app = App::test("ko");
    assert_eq!(call(&app, "state", json!({}))["project"], 0);
    save(&app, "project.save", json!({ "name": "하나", "start": 1 }));
    let state = call(&app, "state", json!({ "project": 0 }));
    assert_eq!(state["project"], state["projects"][0]["id"]);
    save(&app, "project.save", json!({ "name": "둘", "start": 1 }));
    assert_eq!(call(&app, "state", json!({ "project": 0 }))["project"], 0);
}

#[test]
fn answers_every_method_it_names_whatever_it_is_sent() {
    let app = App::test("en");
    for name in METHODS {
        for args in [json!(null), json!({}), json!([1]), json!({ "id": -1, "ids": ["x"], "project": "a", "year": 1e300, "kind": 7, "rows": [null], "cells": [{}], "heads": 3, "text": 5, "file": { "b64": 1 } })] {
            if let Err(e) = app.call(name, &args) {
                assert!(e.1.starts_with("error."), "{name}: {e:?}");
            }
        }
    }
    assert_eq!(app.call("nothing", &json!({})).unwrap_err().0, crate::rpc::NOT_FOUND);
}

// ---------- the tools ----------

fn tool(app: &App, name: &str, args: Value) -> Value {
    tools::call(app, &format!("project_budget_{name}"), &args, None, false).unwrap_or_else(|e| panic!("{name} {args}: {}", e.1))["result"].clone()
}

fn refused(app: &App, name: &str, args: Value) -> String {
    let rev = call(app, "rev", json!({}));
    let e = tools::call(app, &format!("project_budget_{name}"), &args, None, false).unwrap_err().1;
    assert_eq!(call(app, "rev", json!({})), rev);
    e
}

fn card(app: &App, name: &str, args: &Value) -> Value {
    let rev = call(app, "rev", json!({}));
    let card = tools::card(app, &format!("project_budget_{name}"), args, "ko").unwrap_or_else(|e| panic!("{args}: {}", e.1));
    assert_eq!(call(app, "rev", json!({})), rev, "a card saved something");
    card
}

fn allowed(app: &App, name: &str, args: &Value, card: &Value) -> Result<Value, String> {
    tools::call(app, &format!("project_budget_{name}"), args, Some(&card["stamp"]), false).map(|v| v["result"].clone()).map_err(|e| e.1)
}

/// The value beside a label of a card.
fn at<'a>(card: &'a Value, label: &str) -> &'a str {
    card["rows"].as_array().unwrap().iter().find(|r| r["label"] == label).unwrap_or_else(|| panic!("{label}: {card}"))["value"].as_str().unwrap()
}

#[test]
fn tools_read_what_the_screen_shows_in_plain_numbers() {
    let app = sampled("ko");
    let v = tool(&app, "status", json!({}));
    assert_eq!((&v["total"]["left"], &v["total"]["spent_percent"], &v["currency"], &v["rows"][0]["left"]), (&json!(39_680_000), &json!(54.8), &json!("KRW"), &json!(30_050_000)));
    assert_eq!(v["short_cells"], json!([{ "cell": "마을 축제 · 홍보비 · 후원금", "left": -450_000 }]));
    assert_eq!((&v["waiting"]["adds"], &v["waiting"]["changes"][0]["up"]), (&json!(3_000_000), &json!(3_000_000)));
    let v = tool(&app, "status", json!({ "project": "마을 돌봄", "account": "사업비", "fund": "후원금", "by": "project" }));
    assert_eq!((&v["total"]["left"], &v["rows"][1]["account_name"], &v["short_cells"]), (&json!(6_500_000), &json!("사업비 > 프로그램비 > 프로그램 운영"), &json!([])));
    assert!(refused(&app, "status", json!({ "project": "없는 사업" })).contains("마을 돌봄"));

    let cell = |amount: i64| json!({ "project": "마을 돌봄", "account": "프로그램 운영", "fund": "후원금", "amount": amount });
    let v = tool(&app, "check", cell(6_500_000));
    assert_eq!((&v["ok"], &v["left_before"], &v["left_after"], &v["short_by"]), (&json!(true), &json!(6_500_000), &json!(0), &Value::Null));
    let v = tool(&app, "check", json!({ "project": "마을 축제", "account": "홍보비", "fund": "후원금", "amount": 100_000 }));
    assert_eq!((&v["ok"], &v["short_by"], &v["still_short"]), (&json!(false), &json!(550_000), &json!(0)));
    assert_eq!((&v["could_move_from"][0]["account_name"], &v["could_move_from"][0]["amount"]), (&json!("사업비 > 프로그램비 > 강사비"), &json!(550_000)));

    let found = |name: &str, a: Value| tool(&app, name, a);
    assert_eq!(found("spends", json!({ "project": "동네 카페" }))["n"], 5);
    let v = found("orders", json!({ "status": "open", "q": "천막" }));
    assert_eq!((&v["n"], &v["rows"][0]["left"], &v["rows"][0]["project_name"]), (&json!(1), &json!(2_500_000), &json!("마을 돌봄")));
    assert_eq!(found("changes", json!({ "status": "wait" }))["rows"][0]["lines"][0]["amount"], 3_000_000);
    assert_eq!((&found("funds", json!({}))["n"], &found("accounts", json!({ "q": "강사비" }))["rows"][0]["path"]), (&json!(5), &json!("사업비 > 프로그램비 > 강사비")));
}

#[test]
fn tools_show_a_hundred_rows_at_a_time() {
    let d = Desk::new();
    let items: Vec<Value> = (1..=100).map(|n| json!({ "project": "돌봄", "account": "사업비", "fund": "후원금", "amount": n, "what": "x", "day": "2026-05-01" })).collect();
    tool(&d.app, "edit_spend", json!({ "action": "add", "items": items, "allow_over": true }));
    tool(&d.app, "edit_spend", json!({ "action": "add", "items": items[..5], "allow_over": true }));
    let v = tool(&d.app, "spends", json!({}));
    assert_eq!((v["rows"].as_array().unwrap().len(), &v["next_page"]), (100, &json!(2)));
    let v = tool(&d.app, "spends", json!({ "page": 2 }));
    assert_eq!((v["rows"].as_array().unwrap().len(), &v["next_page"]), (5, &Value::Null));
    assert!(refused(&d.app, "edit_spend", json!({ "action": "add", "items": vec![items[0].clone(); 101] })).contains("1 to 100"));
}

#[test]
fn tools_add_all_or_none_and_ask_before_a_cell_runs_short() {
    let app = App::test("ko");
    tool(&app, "edit_project", json!({ "action": "add", "items": [{ "name": "마당", "start_month": 3 }] }));
    tool(&app, "edit_account", json!({ "action": "add", "items": [{ "name": "사업비" }, { "name": "강사비", "parent": "사업비" }, { "name": "수입", "side": "in" }] }));
    let item = |amount: Value| json!({ "project": "마당", "account": "사업비 > 강사비", "fund": "보조금", "amount": amount, "what": "강의", "vendor": "김강사", "day": "2026-02-10" });
    let short = tool(&app, "edit_spend", json!({ "action": "add", "items": [item(json!(300)), item(json!(200))] }));
    assert_eq!(short, json!({ "saved": false, "short": [{ "cell": "마당 · 강사비 · 보조금", "short_by": 500 }] }));
    assert!(refused(&app, "edit_spend", json!({ "action": "add", "items": [item(json!(1)), item(json!(-1))], "allow_over": true })).contains("Item 2: 금액은 0보다"));
    assert!(refused(&app, "edit_spend", json!({ "action": "add", "items": [item(json!(1.234))] })).contains("two decimals"));
    let made = tool(&app, "edit_spend", json!({ "action": "add", "items": [item(json!(300))], "allow_over": true }));
    // February belongs to the year before in a year that begins in March.
    assert_eq!(tool(&app, "spends", json!({}))["rows"][0]["year"], 2025);
    let change = json!({ "project": "마당", "title": "증액", "year": 2025, "lines": [{ "account": "강사비", "fund": "보조금", "amount": 1000 }] });
    let h = tool(&app, "edit_change", json!({ "action": "add", "items": [change] }));
    assert_eq!(tool(&app, "changes", json!({ "status": "wait" }))["rows"][0]["id"], h["ids"][0]);
    let order = tool(&app, "edit_order", json!({ "action": "add", "items": [item(json!(700))], "allow_over": true }))["ids"][0].clone();
    tool(&app, "edit_order", json!({ "action": "close", "id": order }));
    let pay = json!({ "order": order, "amount": 100, "what": "선금" });
    assert!(refused(&app, "edit_spend", json!({ "action": "add", "items": [pay] })).contains("`reopen`"));
    tool(&app, "edit_spend", json!({ "action": "add", "items": [with(pay, json!({ "reopen": true }))], "allow_over": true }));
    assert_eq!(refused(&app, "edit_order", json!({ "action": "cancel", "id": order })), "지급이 이어진 발주는 취소하거나 지울 수 없어요. 대신 끝낼 수 있어요.");
    assert!(refused(&app, "edit_account", json!({ "action": "add", "items": [{ "name": "새 목", "parent": "강사비" }] })).contains("`carry`"));
    tool(&app, "undo", json!({ "batch": made["batch"] }));
    assert!(refused(&app, "undo", json!({ "batch": made["batch"] })).contains("too old"));
}

#[test]
fn tools_change_a_row_only_as_it_was_seen() {
    let d = Desk::new();
    let id = d.spend(100, json!({}));
    let args = |rev: i64, values: Value| json!({ "action": "update", "id": id, "rev": rev, "values": values, "allow_over": true });
    tool(&d.app, "edit_spend", args(1, json!({ "amount": 250.0, "account": "운영비" })));
    let row = tool(&d.app, "spends", json!({}))["rows"][0].clone();
    assert_eq!((&row["amount"], &row["account_name"], &row["what"], &row["rev"]), (&json!(250), &json!("운영비"), &json!("천막"), &json!(2)));
    assert!(refused(&d.app, "edit_spend", args(1, json!({ "amount": 1 }))).contains("changed since"));
    assert!(refused(&d.app, "edit_spend", json!({ "action": "update", "id": id })).contains("needs `rev`"));
    let order = d.order(500);
    tool(&d.app, "edit_spend", args(2, json!({ "order": order })));
    assert!(refused(&d.app, "edit_spend", args(3, json!({ "fund": "보조금" }))).contains("pays order"));
    tool(&d.app, "edit_spend", args(3, json!({ "fund": "보조금", "order": 0 })));
    let h = d.change("adjust", &[(d.item, 5)]);
    tool(&d.app, "edit_change", json!({ "action": "update", "id": h, "rev": 1, "values": { "title": "새 제목" } }));
    let row = tool(&d.app, "changes", json!({}))["rows"][0].clone();
    assert_eq!((&row["title"], &row["lines"][0]["amount"]), (&json!("새 제목"), &json!(5)));
}

#[test]
fn a_card_shows_what_will_happen_and_nothing_else_does() {
    let d = Desk::new();
    let set = json!({ "action": "set", "project": "돌봄", "year": 2026, "cells": [{ "account": "사업비", "fund": "후원금", "amount": 1000 }] });
    assert!(refused(&d.app, "edit_budget", set.clone()).contains("approval"));
    let shown = card(&d.app, "edit_budget", &set);
    assert_eq!((&shown["title"], at(&shown, "바뀌는 칸")), (&json!("본예산 고치기"), "돌봄 · 사업비 · 후원금: 0 → 1,000"));
    save(&d.app, "budget.save", d.budget(d.item, 400, 0));
    assert!(allowed(&d.app, "edit_budget", &set, &shown).unwrap_err().contains("no longer"));
    allowed(&d.app, "edit_budget", &set, &card(&d.app, "edit_budget", &set)).unwrap();
    assert_eq!(d.sums(d.item)[0], 1000);

    d.spend(900, json!({}));
    let h = d.change("adjust", &[(d.item, -300)]);
    let yes = json!({ "action": "approve", "id": h, "day": "2026-03-02", "note": "이사회" });
    let shown = card(&d.app, "edit_change", &yes);
    assert_eq!((at(&shown, "제목"), at(&shown, "승인일"), at(&shown, "모자라게 되는 칸")), ("증액", "2026-03-02", "돌봄 · 사업비 · 후원금: -200"));
    d.spend(1, json!({}));
    assert!(allowed(&d.app, "edit_change", &yes, &shown).is_err());
    allowed(&d.app, "edit_change", &yes, &card(&d.app, "edit_change", &yes)).unwrap();
    assert_eq!(d.sums(d.item), [700, 901, 0, -201]);
    let no = json!({ "action": "unapprove", "id": h });
    let shown = card(&d.app, "edit_change", &no);
    assert_eq!((at(&shown, "바뀌는 칸"), at(&shown, "모자라게 되는 칸")), ("돌봄 · 사업비 · 후원금: 700 → 1,000", "없음"));
    allowed(&d.app, "edit_change", &no, &shown).unwrap();

    let gone = json!({ "action": "delete", "ids": [d.project] });
    let shown = card(&d.app, "edit_project", &gone);
    assert_eq!((&shown["title"], at(&shown, "지울 것"), at(&shown, "함께 지워지는 것")), (&json!("사업 지우기"), "돌봄", "4"));
    allowed(&d.app, "edit_project", &gone, &shown).unwrap();
    // Nobody is asked about what cannot be done.
    d.app.call("project.save", &json!({ "name": "둘째" })).unwrap();
    let again = json!({ "action": "set", "project": "둘째", "cells": [{ "account": "사업비", "fund": "후원금", "amount": 5, "was": 3 }] });
    assert!(tools::card(&d.app, "project_budget_edit_budget", &again, "ko").unwrap_err().1.contains("another amount"));
    assert!(tools::card(&d.app, "project_budget_undo", &json!({ "batch": "x" }), "ko").is_err());
}

#[test]
fn clears_the_sample_and_makes_a_file_through_the_tools() {
    let app = App::test("ko");
    assert!(tools::card(&app, "project_budget_sample", &json!({ "action": "clear" }), "ko").is_err());
    tool(&app, "sample", json!({ "action": "load" }));
    let made = tools::call(&app, "project_budget_export", &json!({ "project": "마을 돌봄" }), None, false).unwrap();
    let file = app.env().data.join(made["files"][0].as_str().unwrap());
    assert!(file.is_file() && made["result"]["paths"].is_null(), "{made}");
    let clear = json!({ "action": "clear" });
    let shown = card(&app, "sample", &clear);
    assert_eq!((at(&shown, "지울 것"), at(&shown, "직접 넣은 것")), ("마을 돌봄\n동네 카페\n마을 축제", "없음"));
    allowed(&app, "sample", &clear, &shown).unwrap();
    assert_eq!(call(&app, "state", json!({}))["sample"], false);
}

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let d = Desk::new();
    let server = Server(d.app.clone());
    let init = server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } })).unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    assert!(server.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
    let listed = server.handle(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" })).unwrap()["result"]["tools"].clone();
    let listed = listed.as_array().unwrap();
    assert!(listed.iter().all(|t| t["ask"].is_null() && t["covers"].is_null() && t["name"] != "project_budget_edit_budget"));
    let change = listed.iter().find(|t| t["name"] == "project_budget_edit_change").unwrap();
    assert_eq!(change["inputSchema"]["properties"]["action"]["enum"], json!(["add", "update"]));
    assert!(change["inputSchema"]["properties"]["ids"].is_null());
    assert_eq!(server.call("project_budget_edit_project", &json!({ "action": "delete", "ids": [d.project] }))["isError"], true);
    assert_eq!(server.call("project_budget_nothing", &json!({}))["isError"], true);
    let said = server.call("project_budget_export", &json!({}));
    let paths: Value = serde_json::from_str(said["content"][1]["text"].as_str().unwrap()).unwrap();
    assert!(Path::new(paths["paths"][0].as_str().unwrap()).is_file(), "{said}");
}

#[test]
fn every_method_and_table_has_its_tool_or_a_reason() {
    let app = App::test("en");
    let said = tools::contract();
    let all = said["tools"].as_array().unwrap();
    let covered: Vec<&str> = all.iter().flat_map(|t| t["covers"].as_array().unwrap()).map(|m| m.as_str().unwrap()).collect();
    for m in METHODS {
        assert_ne!(covered.contains(m), said["left_out"][m].is_string(), "{m} belongs either to a tool or to `left_out`");
    }
    let asks: Vec<&str> = said["asks"].as_array().unwrap().iter().map(|m| m.as_str().unwrap()).collect();
    assert_eq!(asks, ["budget.save", "change.approve", "change.unapprove", "delete", "sample.clear", "save_many"]);
    let left = said["left_out"].as_object().unwrap().keys().map(String::as_str);
    assert_eq!(covered.iter().copied().chain(asks).chain(left).filter(|m| !METHODS.contains(m)).collect::<Vec<_>>(), [""; 0]);
    let tables = db::all(&app.db().unwrap(), "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name", [], |r| r.get::<_, String>(0)).unwrap();
    let mut named: Vec<&String> = said["data"].as_object().unwrap().keys().collect();
    named.sort();
    assert_eq!(named, tables.iter().collect::<Vec<_>>());
}

#[test]
fn tools_refuse_what_they_do_not_know() {
    let d = Desk::new();
    for (name, args, said) in [
        ("status", json!({ "years": 2026 }), "`years`"),
        ("status", json!({ "by": "vendor" }), "account, project, fund"),
        ("status", json!({ "year": 26 }), "1900 to 2999"),
        ("check", json!({ "project": "돌봄" }), "needs `account`"),
        ("spends", json!({ "status": "open" }), "`status`"),
        ("spends", json!({ "from": "3월" }), "YYYY-MM-DD"),
        ("spends", json!({ "from": 20260301 }), "`from` must be text"),
        ("spends", json!({ "q": 46_500 }), "`q` must be text"),
        ("spends", json!({ "fund": 1.5 }), "`fund` must be"),
        ("edit_order", json!({ "action": "add", "items": [{ "no": 20261042 }] }), "`no` must be text"),
        ("orders", json!({ "id": 1, "q": "x" }), "leave `q` out"),
        ("orders", json!({ "status": "wait" }), "open, paid"),
        ("edit_order", json!({ "action": "approve", "id": 1 }), "close, cancel"),
        ("edit_fund", json!({ "action": "add", "items": [{ "name": "x", "parent": "y" }] }), "does not take `parent`"),
        ("edit_fund", json!({ "action": "add", "items": [{ "name": "x" }], "allow_over": true }), "does not take `allow_over`"),
        ("edit_project", json!({ "action": "add", "items": [{ "name": "x", "start_month": 13 }] }), "1 to 12"),
        ("edit_project", json!({ "action": "move", "id": 999, "direction": "up" }), "no project 999"),
        ("edit_account", json!({ "action": "update", "id": d.item, "rev": 1, "values": { "side": "in" } }), "does not take `side`"),
        ("edit_spend", json!({ "action": "move", "ids": [1] }), "`fund` or both"),
        ("edit_spend", json!({ "action": "add", "items": [{ "refund": "yes" }] }), "true or false"),
        ("edit_change", json!({ "action": "add", "items": [{ "lines": [{ "acount": 1 }] }] }), "`acount`"),
        ("currency", json!({ "code": "won" }), "KRW"),
        ("export", json!({ "action": "make" }), "`action`"),
        ("undo", json!({}), "needs `batch`"),
    ] {
        let e = refused(&d.app, name, args.clone());
        assert!(e.contains(said), "{name} {args}: {e}");
    }
}

/// Some assistants send every argument there is, `null` where they mean nothing.
#[test]
fn a_null_stands_for_nothing_and_clears_nothing() {
    let d = Desk::new();
    let blank = |own: Value| with(json!({ "id": null, "rev": null, "ids": null, "items": null, "values": null, "direction": null, "allow_over": null, "account": null, "fund": null, "day": null, "note": null }), own);
    let id = d.spend(50, json!({ "vendor": "김강사" }));
    let row = |d: &Desk| tool(&d.app, "spends", json!({ "project": null, "q": null, "from": null, "page": null }))["rows"][0].clone();
    let old = row(&d);
    let values = json!({ "project": null, "account": null, "fund": null, "day": null, "amount": 70, "what": null, "vendor": null, "refund": null, "order": null, "reopen": null });
    tool(&d.app, "edit_spend", blank(json!({ "action": "update", "id": id, "rev": old["rev"], "values": values, "allow_over": true })));
    let now = row(&d);
    assert_eq!(now["amount"], 70);
    for k in ["project", "account", "fund", "day", "what", "vendor", "refund", "order"] {
        assert_eq!(now[k], old[k], "{k}");
    }
    let empty = blank(json!({ "action": "update", "id": id, "rev": now["rev"], "values": { "vendor": null } }));
    assert!(refused(&d.app, "edit_spend", empty).contains("must hold what to change"));
    let gone = blank(json!({ "action": "delete", "ids": [id] }));
    allowed(&d.app, "edit_spend", &gone, &card(&d.app, "edit_spend", &gone)).unwrap();
    assert_eq!(tool(&d.app, "spends", json!({}))["n"], 0);
}

#[test]
fn tools_use_the_names_of_the_screens_language() {
    let app = App::test("en");
    app.handle("activate", &json!({ "host": { "data_dir": app.env().data, "dir": env!("CARGO_MANIFEST_DIR"), "lang": "en" } })).unwrap();
    app.handle("lang_changed", &json!({ "lang": "ko" })).unwrap();
    save(&app, "accounts.starter", json!({}));
    let names = |app: &App| tool(app, "accounts", json!({}))["rows"].clone();
    let before = names(&app);
    // The server for assistants outside the app starts without being told the language.
    let out = App::alone(app.env().data, std::path::Path::new(env!("CARGO_MANIFEST_DIR")));
    for app in [&app, &out] {
        tool(app, "edit_account", json!({ "action": "add_starter" }));
        assert_eq!(names(app), before);
    }
}

#[test]
fn status_filters_its_waiting_changes_and_counts_all_its_rows() {
    let app = sampled("ko");
    let waits = |a: Value| tool(&app, "status", a)["waiting"].clone();
    assert_eq!(waits(json!({ "account": "프로그램 운영", "fund": "후원금" }))["n"], 1);
    for a in [json!({ "account": "홍보비" }), json!({ "fund": "보조금" })] {
        let v = waits(a.clone());
        assert_eq!((&v["n"], &v["changes"], &v["adds"]), (&json!(0), &json!([]), &json!(0)), "{a}");
    }
    let v = tool(&app, "status", json!({}));
    assert_eq!(v["n"], v["rows"].as_array().unwrap().len());

    for part in 0..4 {
        let items: Vec<Value> = (0..100).map(|n| json!({ "name": format!("비목 {part}-{n}") })).collect();
        let made = tool(&app, "edit_account", json!({ "action": "add", "items": items }));
        let rows: Vec<Value> = made["ids"].as_array().unwrap().iter().map(|x| json!({ "project": "마을 돌봄", "account": x, "fund": "후원금", "amount": 1, "what": "x" })).collect();
        tool(&app, "edit_spend", json!({ "action": "add", "items": rows, "allow_over": true }));
    }
    let v = tool(&app, "status", json!({ "project": "마을 돌봄" }));
    let shown = v["rows"].as_array().unwrap().len();
    assert_eq!(shown, 300);
    assert_eq!(v["n"].as_u64().unwrap(), shown as u64 + v["rows_left_out"].as_u64().unwrap());
    assert!(v["n"].as_u64().unwrap() > 400);
    // Names in an answer are cut short too.
    assert!(refused(&app, "accounts", json!({ "account": "없는 비목" })).contains(" more"));
}

#[test]
fn tools_reach_everything_the_person_can_change() {
    let d = Desk::new();
    let names = |tool_name: &str| tool(&d.app, tool_name, json!({}))["rows"].as_array().unwrap().iter().map(|r| r["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    tool(&d.app, "edit_project", json!({ "action": "add", "items": [{ "name": "축제", "start_month": 3 }] }));
    let rows = tool(&d.app, "projects", json!({}))["rows"].clone();
    assert_eq!((&rows[1]["name"], &rows[1]["start_month"], &rows[1]["start"]), (&json!("축제"), &json!(3), &Value::Null));
    tool(&d.app, "edit_project", json!({ "action": "move", "id": rows[1]["id"], "direction": "up" }));
    assert_eq!(names("projects"), ["축제", "돌봄"]);
    tool(&d.app, "edit_project", json!({ "action": "update", "id": rows[1]["id"], "rev": 1, "values": { "name": "마을 축제" } }));
    assert_eq!(names("projects"), ["마을 축제", "돌봄"]);
    let fund = tool(&d.app, "edit_fund", json!({ "action": "add", "items": [{ "name": "새 재원" }] }))["ids"][0].clone();
    tool(&d.app, "edit_fund", json!({ "action": "update", "id": fund, "rev": 1, "values": { "name": "재단" } }));
    tool(&d.app, "edit_fund", json!({ "action": "move", "id": fund, "direction": "up" }));
    assert_eq!(names("funds")[4], "재단");
    let before = names("accounts").len();
    let made = tool(&d.app, "edit_account", json!({ "action": "add_starter" }));
    assert!(names("accounts").len() > before);
    tool(&d.app, "undo", json!({ "batch": made["batch"] }));
    assert_eq!(names("accounts").len(), before);

    tool(&d.app, "currency", json!({ "code": "USD" }));
    assert_eq!(tool(&d.app, "status", json!({}))["currency"], "USD");
    d.spend(1, json!({ "amount": 150 }));
    assert!(refused(&d.app, "currency", json!({ "code": "KRW" })).starts_with("소수가"));

    save(&d.app, "budget.save", d.budget(d.item, 100, 0));
    let loose = d.spend(50, json!({}));
    let order = d.order(30);
    let tied = d.spend(10, json!({ "order": order }));
    let to = json!({ "action": "move", "ids": [loose, tied], "account": "운영비" });
    assert_eq!(tool(&d.app, "edit_spend", to.clone())["short"], json!([{ "cell": "돌봄 · 운영비 · 후원금", "short_by": 50 }]));
    let moved = tool(&d.app, "edit_spend", with(to, json!({ "allow_over": true })));
    assert_eq!((&moved["n"], &moved["skipped"]), (&json!(1), &json!(1)));
    let stuck = json!({ "action": "move", "ids": [tied], "account": d.other, "allow_over": true });
    assert!(refused(&d.app, "edit_spend", stuck).contains("pays order"));
    let v = tool(&d.app, "spends", json!({ "account": "운영비", "from": "2026-06-01", "to": "2026-06-01" }));
    assert_eq!((&v["n"], &v["sum"]), (&json!(1), &json!(50)));
    assert_eq!(tool(&d.app, "spends", json!({ "to": "2026-05-31" }))["n"], 0);
    let v = tool(&d.app, "orders", json!({ "id": order }));
    assert_eq!((&v["left"], &v["list"][0]["id"], &v["list"][0]["amount"]), (&json!(20), &json!(tied), &json!(10)));
    tool(&d.app, "edit_order", json!({ "action": "close", "id": order }));
    assert_eq!(tool(&d.app, "orders", json!({ "status": "closed" }))["left_sum"], 0);
    tool(&d.app, "edit_order", json!({ "action": "reopen", "id": order }));
    assert_eq!(tool(&d.app, "orders", json!({ "status": "open" }))["left_sum"], 20);
}

#[test]
fn the_widget_says_what_the_report_says() {
    assert_eq!(call(&App::test("ko"), "brief", json!({}))["rows"], json!([]));
    let app = sampled("ko");
    let brief = call(&app, "brief", json!({}));
    let report = call(&app, "report", json!({ "project": 0, "year": this_year(), "by": "project" }));
    let tops: Vec<Value> = report["rows"].as_array().unwrap().iter().filter(|r| r["depth"] == 1).map(|r| json!([r["name"], r["budget"], r["spent"], r["open"], r["left"], r["short"]])).collect();
    let rows: Vec<Value> = brief["rows"].as_array().unwrap().iter().map(|r| json!([r["name"], r["budget"], r["spent"], r["open"], r["left"], r["short"]])).collect();
    assert_eq!(rows, tops);
}

#[test]
fn tools_read_the_budget_the_screen_shows() {
    let app = sampled("ko");
    let year = this_year();
    let all = tool(&app, "budgets", json!({}));
    for side in ["out", "in"] {
        for (view, key) in [("base", "first"), ("changes", "changes"), ("wait", "wait"), ("budget", "budget")] {
            let v = call(&app, "budget", json!({ "project": 0, "year": year, "side": side, "view": view }));
            assert_eq!(all["sums"][side][key], v[format!("sum_{side}")].as_i64().unwrap() / 100, "{side} {view}");
            let sum = |rows: &Value, k: &str| rows.as_array().unwrap().iter().filter(|r| r["side"].is_null() || r["side"] == side).map(|r| r[k].as_i64().unwrap()).sum::<i64>();
            assert_eq!(sum(&all["rows"], key), sum(&v["cells"], "amount") / 100, "{side} {view}");
        }
    }
    assert_eq!(tool(&app, "budgets", json!({ "side": "in", "project": "마을 돌봄" }))["rows"][0]["side"], "in");
    // The sample's change adds to spending and to income: only spending has something left.
    let wait = tool(&app, "changes", json!({ "status": "wait" }))["rows"][0]["id"].clone();
    let lines = tool(&app, "changes", json!({ "id": wait }))["lines"].clone();
    assert_eq!((&lines[0]["side"], &lines[0]["left_after"]), (&json!("out"), &json!(9_500_000)));
    assert_eq!((&lines[1]["side"], &lines[1]["left_after"], &lines[1]["budget_after"]), (&json!("in"), &Value::Null, &json!(21_000_000)));
    let v = tool(&app, "status", json!({ "short_only": true, "project": "마을 돌봄" }));
    assert_eq!((&v["total"]["budget"], &v["total"]["spent_percent"]), (&json!(0), &Value::Null));
}

/// Every key the server looks up, in every language, with the same places to fill in.
#[test]
fn has_every_text_in_every_language() {
    let texts = Texts::load(Path::new(env!("CARGO_MANIFEST_DIR")));
    let places = |t: &str| {
        let mut all: Vec<String> = t.split('{').skip(1).filter_map(|p| Some(p.split_once('}')?.0.to_string())).collect();
        all.sort();
        all
    };
    let ko: Value = serde_json::from_str(include_str!("../locales/ko.json")).unwrap();
    for part in ["card", "error", "seed", "sample"] {
        for key in ko[part].as_object().unwrap().keys().map(|k| format!("{part}.{k}")) {
            let own = texts.t("ko", &key, &[]);
            for lang in LANGS {
                let t = texts.t(lang, &key, &[]);
                assert!(t != key && places(&t) == places(&own), "{lang} {key}: {t}");
                assert_eq!(t.matches(['|', '>']).count(), own.matches(['|', '>']).count(), "{lang} {key}: {t}");
            }
        }
    }
}

#[test]
fn reads_the_variables_of_either_app() {
    for prefix in ["TTING_TASK_MANAGER_", "TTING_OS_"] {
        let read = |key: &str| (key == format!("{prefix}PLUGIN_DB")).then(|| prefix.into());
        assert_eq!(find_app_env("PLUGIN_DB", read).as_deref(), Some(prefix));
    }
    let empty_first = |key: &str| Some(if key.starts_with("TTING_OS_") { "os" } else { "" }.to_string());
    assert_eq!(find_app_env("PLUGIN_DB", empty_first).as_deref(), Some("os"));
    assert_eq!(find_app_env("PLUGIN_DB", |_| None), None);
}
