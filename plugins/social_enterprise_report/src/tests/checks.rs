use super::{Rig, day, person};
use crate::{checks, store};
use plugin_kit::rusqlite::params;
use plugin_kit::serde_json::{Value, json};

enum Do {
    Set(&'static str, Value),
    Add(&'static str, Value),
    /// The last line of the kind.
    Change(&'static str, Value),
    Today(&'static str),
}
use Do::*;

fn run(r: &mut Rig, steps: Vec<Do>) {
    for s in steps {
        match s {
            Set(k, v) => r.set(k, v),
            Add(k, v) => drop(r.add(k, v)),
            Change(k, v) => r.change(k, &v),
            Today(d) => r.today = Some(day(d)),
        }
    }
}
/// The first steps bring a check up at a level, the second take it away.
fn goes(id: &'static str, level: &'static str, on: Vec<Do>, off: Vec<Do>) {
    let mut r = Rig::new();
    run(&mut r, on);
    assert!(r.open().contains(&(id, level)), "{id} {level} is not in {:?}", r.open());
    run(&mut r, off);
    assert!(!r.open().contains(&(id, level)), "{id} is still there");
}
fn board() -> Do {
    Add("body", json!({ "kind": "board" }))
}
fn who(roles: &[&str]) -> Value {
    json!(roles.iter().map(|r| json!({ "name": "a", "role": r })).collect::<Vec<_>>())
}
fn staff(with: Value) -> Do {
    Add("staff", person("a", with))
}

#[test]
fn company() {
    goes("not_asked", "look", vec![Set("company.cert_date", json!("2026-01-01"))], vec![Set("company.cert_date", json!("2025-12-31"))]);
    goes("not_asked", "look", vec![Set("company.cert_status", json!("pre"))], vec![Set("company.cert_status", json!("certified"))]);
    goes("not_asked", "look", vec![Set("company.cert_status", json!("returned")), Set("company.cert_end", json!("2026-04-30"))], vec![Set("company.cert_end", json!("2026-05-01"))]);
    goes("contact_phone", "blank", vec![], vec![Set("contact.mobile", json!("010"))]);
    goes("no_owner", "blank", vec![], vec![Add("owner", json!({ "share": 10_000 }))]);
    goes("owner_sum", "fix", vec![Add("owner", json!({ "share": 9999 }))], vec![Change("owner", json!({ "share": 10_000 }))]);
    goes("no_article", "blank", vec![Set("company.articles_changed", json!("yes")), Add("article", json!({ "changed": "2024-12-31" }))], vec![Add("article", json!({ "changed": "2025-01-01" }))]);
}

#[test]
fn articles() {
    let told = |on: &str| json!({ "changed": "2025-09-10", "kind": "purpose", "reported": true, "reported_on": on });
    let yes = || Set("company.articles_changed", json!("yes"));
    goes("article_late", "fix", vec![yes(), Add("article", told("2025-09-25"))], vec![Change("article", told("2025-09-24"))]);
    goes("article_no_day", "blank", vec![yes(), Add("article", json!({ "changed": "2025-09-10", "reported": true }))], vec![Change("article", told("2025-09-24"))]);
    goes("article_untold", "fix", vec![yes(), Add("article", json!({ "changed": "2025-09-10" })), Today("2025-09-25")], vec![Today("2025-09-24")]);
    goes("article_soon", "look", vec![yes(), Add("article", json!({ "changed": "2025-09-10" })), Today("2025-09-24")], vec![Change("article", told("2025-09-24"))]);
}

#[test]
fn questions() {
    for (key, id, with) in [
        ("ask.cert_same", "ask_cert_same", vec![]),
        ("ask.outside_ok", "ask_outside", vec![board(), Add("meeting", json!({ "date": "2025-01-02" }))]),
        ("ask.registered", "ask_registered", vec![board(), Add("meeting", json!({ "date": "2025-01-02" }))]),
        ("ask.no_bonus", "ask_no_bonus", vec![Add("reinvest", json!({ "amount": 1 }))]),
    ] {
        let mut r = Rig::new();
        let mut body = 0;
        for s in with {
            match s {
                Add("meeting", mut m) => {
                    m["body"] = json!(body);
                    r.add("meeting", m);
                }
                Add(k, v) => body = r.add(k, v),
                s => run(&mut r, vec![s]),
            }
        }
        for (answer, level) in [(Value::Null, Some("look")), (json!("unknown"), Some("look")), (json!("no"), Some("fix")), (json!("yes"), None)] {
            r.set(key, answer.clone());
            assert_eq!(r.open().iter().find(|k| k.0 == id).map(|k| k.1), level, "{key} {answer}");
        }
    }
}

#[test]
fn meetings() {
    let r = Rig::new();
    let has = |r: &Rig, id: &str| r.open().iter().find(|k| k.0 == id).map(|k| k.1);
    assert_eq!(has(&r, "no_meeting"), Some("blank"));
    let body = r.add("body", json!({ "kind": "other", "name": "b" }));
    r.set("company.org_form", json!("company"));
    r.add("meeting", json!({ "body": body, "date": "2025-07-01", "people": who(&["exec", "skip", "ask"]) }));
    for (id, level) in [("no_meeting", None), ("role_ask", Some("blank")), ("no_first_half", Some("fix")), ("no_second_half", None), ("no_worker", Some("fix")), ("no_outside", Some("fix")), ("few_people", Some("look")), ("body_not_board", Some("look")), ("ask_registered", None)] {
        assert_eq!(has(&r, id), level, "{id}");
    }
    r.change("meeting", &json!({ "date": "2025-06-30", "people": who(&["exec", "worker", "user"]) }));
    r.set("company.org_form", json!("social_coop"));
    for id in ["role_ask", "no_first_half", "no_worker", "no_outside", "few_people", "body_not_board"] {
        assert_eq!(has(&r, id), None, "{id}");
    }
    let mut r = r;
    for (today, level) in [("2025-12-31", "look"), ("2026-01-01", "fix")] {
        r.today = Some(day(today));
        assert_eq!(has(&r, "no_second_half"), Some(level));
    }
}

#[test]
fn reinvested() {
    let base = |form: &str, amount: i64| {
        vec![Set("company.org_form", json!(form)), Set("profit.prev_net", json!(10_000_000)), Set("profit.prev_reserve", json!(0)), Add("reinvest", json!({ "amount": amount }))]
    };
    let to = |n: i64| vec![Change("reinvest", json!({ "amount": n }))];
    goes("reinvest_short", "fix", base("company", 6_666_666), to(6_666_667));
    goes("reinvest_short", "look", base("coop", 6_666_666), to(6_666_667));
    goes("reinvest_over", "fix", base("npo", 10_000_001), to(10_000_000));
    let mut r = Rig::new();
    run(&mut r, base("npo", 1));
    assert!(!r.open().iter().any(|k| k.0 == "reinvest_short"));
    let mut steps: Vec<Do> = ["cogs", "sga", "other_income", "other_cost", "tax"].map(|k| Set(Box::leak(format!("finance.{k}").into_boxed_str()), json!(0))).into();
    steps.extend([Set("finance.sales", json!(30)), Set("profit.reserve", json!(0)), Set("profit.dividend", json!(11)), Set("company.org_form", json!("company"))]);
    goes("dividend_over", "fix", steps, vec![Set("profit.dividend", json!(10))]);
}

#[test]
fn money() {
    goes("support_diff", "look", vec![Set("finance.other_income", json!(5))], vec![Add("support", json!({ "kind": "priv_etc", "amount": 5 })), Add("support", json!({ "kind": "gov_fund", "amount": 9 }))]);
    for (id, part, all) in [("public_over", "finance.public_sales", "finance.sales"), ("goods_over", "finance.goods_cogs", "finance.cogs"), ("staff_cost_over", "finance.staff_cost", "finance.sga")] {
        goes(id, "fix", vec![Set(part, json!(6)), Set(all, json!(5))], vec![Set(all, json!(6))]);
    }
    goes("income_low", "fix", vec![Set("finance.sales", json!(49_999_999)), Set("finance.staff_cost", json!(40_000_000)), Set("finance.labor", json!(60_000_000))], vec![Set("finance.sales", json!(50_000_000))]);
    goes("labor_none", "look", vec![Set("finance.sales", json!(1)), Set("finance.staff_cost", json!(0)), Set("finance.no_sheet", json!(true)), staff(json!({}))], vec![Set("finance.staff_cost", json!(1))]);
    goes("ask_mixed", "look", vec![Set("finance.sales", json!(1))], vec![Set("ask.mixed", json!("no"))]);
    goes("mixed_amount", "blank", vec![Set("finance.sales", json!(1)), Set("ask.mixed", json!("yes"))], vec![Set("finance.mixed_support", json!(1))]);
    goes("partner_not_in_support", "look", vec![Add("partner", json!({ "name": "㈜ 가상 나무", "finance": 5 }))], vec![Add("support", json!({ "kind": "priv_company", "what": "주식회사 가상나무 후원" }))]);
    goes("outsourcing_over", "fix", vec![Add("partner", json!({ "name": "a", "outsourcing": 5 })), Set("finance.sales", json!(4))], vec![Set("finance.sales", json!(5))]);
}

#[test]
fn staff_list() {
    goes("no_staff", "fix", vec![], vec![staff(json!({}))]);
    for key in ["joined", "birth", "gender", "group", "job", "hours", "wage", "form", "social_job", "other_support"] {
        goes("staff_blank", "blank", vec![staff(json!({ key: null }))], vec![Change("staff", person("a", json!({})))]);
    }
    goes("staff_twice", "look", vec![staff(json!({})), staff(json!({ "joined": "2024-05-01" }))], vec![Change("staff", json!({ "birth": "1991-01-01" }))]);
    goes("staff_hours", "look", vec![staff(json!({ "hours": 521 }))], vec![Change("staff", json!({ "hours": 520 }))]);
    goes("staff_new_wage", "look", vec![staff(json!({ "joined": "2025-12-01" }))], vec![Change("staff", json!({ "wage_from": "contract" }))]);
    goes("staff_elder", "look", vec![staff(json!({ "birth": "1970-12-31" }))], vec![Change("staff", json!({ "birth": "1971-01-01" }))]);
    goes("staff_not_elder", "look", vec![staff(json!({ "birth": "1971-01-01", "group": "elder" }))], vec![Change("staff", json!({ "birth": "1970-12-31" }))]);
    goes("staff_low_income", "look", vec![staff(json!({ "group": "low_income", "group_since": "2025-01-01" }))], vec![Change("staff", json!({ "group_since": null }))]);
    for (kind, id, share) in [("job", "staff_ratio", 3), ("mixed", "staff_ratio", 2)] {
        let mut on: Vec<Do> = (0..10).map(|i| staff(json!({ "group": if i < share - 1 { "elder" } else { "none" } }))).collect();
        on.push(Set("company.cert_type", json!(kind)));
        goes(id, "fix", on, vec![Change("staff", json!({ "group": "disabled" }))]);
    }
    let area = vec![Set("company.cert_type", json!("local_a")), Set("company.local_basis", json!("jobs")), staff(json!({ "group": "disabled" }))];
    goes("staff_local_ratio", "fix", area, vec![Change("staff", json!({ "local": true }))]);
}

#[test]
fn services() {
    let one = |who: &str, more: Value| {
        let mut v = json!({ "name": "a", "from": "2025-02-01", "by": "people", "confirmed": true, "targets": [{ "who": who, "n": 10 }] });
        for (k, x) in more.as_object().unwrap() {
            v[k] = x.clone();
        }
        Add("service", v)
    };
    goes("no_service", "blank", vec![Set("company.cert_type", json!("service"))], vec![one("elder", json!({}))]);
    goes("service_open", "blank", vec![one("elder", json!({ "targets": [] }))], vec![Change("service", json!({ "targets": [{ "who": "elder", "n": 0 }] }))]);
    goes("service_unconfirmed", "look", vec![one("elder", json!({ "confirmed": false }))], vec![Change("service", json!({ "confirmed": true }))]);
    goes("service_outside", "look", vec![one("elder", json!({ "from": "2024-12-31", "to": "2025-01-01" }))], vec![Change("service", json!({ "from": "2025-01-01" }))]);
    let elder = |n: i64| Change("service", json!({ "targets": [{ "who": "elder", "n": n, "local": n }, { "who": "none", "n": 100 - n }] }));
    for (kind, id, need) in [("service", "service_ratio", 30), ("mixed", "service_ratio", 20), ("local_a", "service_local_ratio", 20)] {
        goes(id, "fix", vec![Set("company.cert_type", json!(kind)), Set("company.local_basis", json!("service")), one("none", json!({})), elder(need - 1)], vec![elder(need)]);
    }
}

#[test]
fn by_kind_of_certificate() {
    let r = Rig::new();
    let of = |s: &str| checks::use_of(&r.book(), s);
    for (kind, basis, want) in [
        ("service", "", ["must", "off", "off"]), ("mixed", "", ["must", "off", "off"]), ("job", "", ["may", "off", "off"]), ("local_a", "service", ["must", "must", "off"]), ("local_a", "jobs", ["may", "must", "off"]),
        ("local_b", "", ["may", "must", "off"]), ("local_c", "", ["may", "must", "off"]), ("other", "", ["may", "off", "must"]),
    ] {
        r.set("company.cert_type", json!(kind));
        r.set("company.local_basis", json!(basis));
        assert_eq!(["services", "local", "other"].map(of), want, "{kind} {basis}");
    }
    let blank = |r: &Rig, key: &str| checks::run(&r.c(), &r.book()).unwrap().iter().any(|k| k.key == format!("field_blank:{key}"));
    r.set("company.cert_type", json!("local_b"));
    assert!(blank(&r, "local.text") && blank(&r, "local.total") && !blank(&r, "other.text"));
    r.set("company.cert_type", json!("other"));
    assert!(!blank(&r, "local.text") && blank(&r, "other.text"));
    let on = |n: i64| vec![Set("company.cert_type", json!("local_c")), Set("local.total", json!(100_000_000)), Set("local.main", json!(n))];
    goes("local_ratio", "fix", on(39_999_999), vec![Set("local.main", json!(40_000_000))]);
    goes("local_over", "fix", on(100_000_001), vec![Set("local.main", json!(100_000_000))]);
}

#[test]
fn documents() {
    let r = Rig::new();
    let on = |key: &str| checks::docs(&r.book()).iter().any(|d| d["key"] == key && d["on"] == true);
    assert!(on("doc.plan") && !on("doc.articles") && !on("doc.branches") && !on("doc.service") && !on("doc.etc"));
    r.add("article", json!({ "changed": "2025-01-01" }));
    r.set("company.has_branches", json!(true));
    r.set("company.is_unit", json!(true));
    r.add("service", json!({ "name": "a", "targets": [{ "who": "none", "n": 1 }] }));
    assert!(on("doc.articles") && on("doc.branches") && on("doc.service") && on("doc.etc"));
    goes("doc_must", "blank", vec![], ["doc.biz_reg", "doc.statements", "doc.plan", "doc.payroll", "doc.contracts", "doc.minutes", "doc.registry"].map(|k| Set(k, json!("ready"))).into());
    goes("doc_case", "blank", vec![Set("company.has_branches", json!(true))], vec![Set("doc.branches", json!("none"))]);

    for (doc, name, size) in [("doc.plan", "a.pdf", 10 << 20), ("doc.minutes", "a.pdf", (10 << 20) + 1), ("doc.etc", "b.xlsx", 1)] {
        r.c().execute("INSERT INTO files (report, doc, name, path, size, at) VALUES (?1, ?2, ?3, 'x', ?4, 0)", params![r.id, doc, name, size]).unwrap();
    }
    let of = |id: &str| r.open().iter().filter(|k| k.0 == id).count();
    assert_eq!(["doc_large", "doc_same_name", "doc_kind"].map(of), [1, 1, 1]);
}

#[test]
fn the_plan_needs_a_word_on_reinvestment() {
    let mut on: Vec<Do> = ["cogs", "sga", "other_income", "other_cost", "tax"].map(|k| Set(Box::leak(format!("finance.{k}").into_boxed_str()), json!(0))).into();
    on.extend([Set("finance.sales", json!(1)), Set("profit.reserve", json!(0)), Set("company.org_form", json!("coop"))]);
    goes("plan_reinvest", "blank", on, vec![Set("plan.reinvest", json!("a"))]);
}

#[test]
fn remarks() {
    let r = Rig::new();
    r.set("plan.work", json!("one two"));
    for (kind, quote) in [("missing", "one"), ("number", "two"), ("unknown", "one")] {
        r.c().execute("INSERT INTO remarks (report, key, kind, quote) VALUES (?1, 'plan.work', ?2, ?3)", params![r.id, kind, quote]).unwrap();
    }
    let of = |id: &str| r.open().iter().filter(|k| k.0 == id).count();
    assert_eq!(["text_missing", "text_number", "text_unknown"].map(of), [1, 1, 1]);
    store::set_field(&r.c(), r.id, "plan.work", None, &json!("two"), &store::From::hand()).unwrap();
    assert_eq!(["text_missing", "text_number", "text_unknown"].map(of), [0, 1, 0]);
}

#[test]
fn passing() {
    let r = Rig::new();
    let id = r.add("staff", person("a", json!({ "hours": 530, "birth": "1960-01-01" })));
    let pass = |key: &str| checks::pass(&r.c(), &r.book(), key, "", true).unwrap();
    let has = |id: &str| r.open().iter().any(|k| k.0 == id);
    assert!(pass(&format!("staff_hours:{id}")) && pass(&format!("staff_elder:{id}")) && !pass("no_owner"));
    assert!(!has("staff_hours") && !has("staff_elder"));
    r.change("staff", &json!({ "wage": 1 }));
    assert!(!has("staff_hours") && !has("staff_elder"));
    r.change("staff", &json!({ "hours": 540, "birth": "1961-01-01" }));
    assert!(has("staff_hours") && has("staff_elder"));
}

#[test]
fn said_in_words() {
    let app = super::open("ko");
    super::sample(&app);
    let c = app.db().unwrap();
    let id = crate::sample::id(&c).unwrap().unwrap();
    let texts = app.env().texts;
    for k in checks::run(&c, &store::book(&c, id).unwrap()).unwrap() {
        let (title, why) = checks::said(&texts, "ko", &k);
        assert!(!title.is_empty() && !why.is_empty() && !title.starts_with("checks.") && !why.starts_with("checks.") && !format!("{title}{why}").contains('{'), "{title} / {why}");
    }
}

#[test]
fn a_place_a_draft_left_open() {
    let r = Rig::new();
    let there = |r: &Rig| checks::run(&r.c(), &r.book()).unwrap().iter().filter(|k| k.id == "text_left").count();
    r.set("plan.mission", json!("미션\n[몇 년 뒤의 모습을 적는다]"));
    assert_eq!(there(&r), 1);
    r.set("plan.mission", json!("미션 [1]은 이렇다"));
    assert_eq!(there(&r), 0);
}
