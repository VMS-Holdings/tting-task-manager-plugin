mod calc;
mod checks;
mod link;
mod store;
mod tools;

use crate::app::This;
use crate::store::{Book, From};
use crate::{catalog, day};
use chrono::NaiveDate;
use plugin_kit::App;
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use std::sync::Arc;

fn open(lang: &str) -> Arc<App> {
    App::test(This, env!("CARGO_MANIFEST_DIR"), lang)
}
fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}
/// The key of the text that says what is wrong.
fn wrong(app: &App, method: &str, args: Value) -> String {
    app.call(method, &args).expect_err(method).1
}
/// The sample, and its report as the screen reads it.
fn sample(app: &App) -> (i64, Value) {
    let id = call(app, "sample.load", json!({}))["id"].as_i64().unwrap();
    (id, call(app, "report", json!({ "id": id })))
}

/// A report of 2025 that begins empty.
struct Rig {
    app: Arc<App>,
    id: i64,
    today: Option<NaiveDate>,
}
impl Rig {
    fn new() -> Self {
        Self::of(2025)
    }
    fn of(year: i32) -> Self {
        let app = open("en");
        let id = crate::store::insert_report(&app.db().unwrap(), year, false).unwrap();
        Rig { app, id, today: None }
    }
    fn c(&self) -> Connection {
        self.app.db().unwrap()
    }
    fn set(&self, key: &str, v: Value) {
        crate::store::write_field(&self.c(), self.id, key, &catalog::clean_field(key, &v).unwrap(), &From::hand()).unwrap();
    }
    fn add(&self, kind: &str, v: Value) -> i64 {
        crate::store::add_line(&self.c(), self.id, kind, &v, &From::hand()).unwrap_or_else(|e| panic!("{kind} {v}: {e:?}"))["id"].as_i64().unwrap()
    }
    /// Changes the last line of a kind.
    fn change(&self, kind: &str, with: &Value) {
        let l = self.book().of(kind).last().unwrap().clone();
        let mut data = l.data;
        for (k, v) in with.as_object().unwrap() {
            data[k] = v.clone();
        }
        crate::store::change_line(&self.c(), l.id, None, &data).unwrap_or_else(|e| panic!("{kind} {data}: {e:?}"));
    }
    fn book(&self) -> Book {
        let mut b = crate::store::book(&self.c(), self.id).unwrap();
        b.today = self.today.unwrap_or(b.today);
        b
    }
    /// `(id, level)` of what is open.
    fn open(&self) -> Vec<(&'static str, &'static str)> {
        crate::checks::run(&self.c(), &self.book()).unwrap().iter().filter(|k| !k.passed).map(|k| (k.id, k.level.name())).collect()
    }
    fn calc(&self) -> Value {
        crate::calc::Calc::new(&self.book()).json()
    }
}
fn day(s: &str) -> NaiveDate {
    day::parse(s).unwrap()
}
fn person(name: &str, with: Value) -> Value {
    let mut p = json!({ "name": name, "birth": "1990-01-01", "gender": "f", "group": "none", "job": "office", "joined": "2024-01-02", "hours": 400, "wage": 2_000_000, "form": "regular", "social_job": "none", "other_support": "no" });
    for (k, v) in with.as_object().unwrap() {
        p[k] = v.clone();
    }
    p
}

#[test]
fn the_sample_has_five_things_to_look_at() {
    let app = open("ko");
    let (_, r) = sample(&app);
    let open: Vec<&str> = r["checks"].as_array().unwrap().iter().map(|k| k["key"].as_str().unwrap()).collect();
    assert_eq!(open, ["no_second_half", "reinvest_short", "support_diff", "doc_must:doc.plan", "doc_case:doc.articles"]);
    assert_eq!((&r["head"]["fix"], &r["head"]["look"], &r["head"]["blank"]), (&json!(2), &json!(1), &json!(2)));
}

#[test]
fn the_sample_adds_up_as_the_plan_says() {
    let app = open("ko");
    let (_, r) = sample(&app);
    for (key, want) in [
        ("staff.all.n", 10), ("staff.all.own", 7), ("staff.all.wage", 2_147_000), ("staff.all.hours", 364), ("staff.weak.wage", 1_922_500), ("staff.weak.hours", 350), ("staff.rest.wage", 2_296_667),
        ("staff.rest.hours", 373), ("staff.ratio", 400), ("served_all", 260), ("served_weak", 140), ("services.ratio", 538), ("finance.net", 30_000_000), ("finance.pretax", 33_000_000),
        ("finance.gross", 160_000_000), ("finance.ratio", 2000), ("reinvest.base", 20_000_000), ("reinvest.short", 3_000_000), ("dividend.limit", 9_000_000), ("support.diff", 500_000), ("owners.sum", 10_000),
    ] {
        assert_eq!(r["calc"][key], want, "{key}");
    }
}

#[test]
fn a_second_meeting_half_leaves_four() {
    let app = open("ko");
    let (id, r) = sample(&app);
    let body = r["lines"]["body"][0]["id"].clone();
    let who = json!([{ "name": "가온", "role": "exec" }, { "name": "나래", "role": "worker" }, { "name": "다솜", "role": "other" }]);
    call(&app, "line.add", json!({ "id": id, "kind": "meeting", "data": { "body": body, "date": format!("{}-10-14", r["head"]["year"]), "people": who } }));
    let r = call(&app, "report", json!({ "id": id }));
    assert_eq!(r["checks"].as_array().unwrap().len(), 4);
}
