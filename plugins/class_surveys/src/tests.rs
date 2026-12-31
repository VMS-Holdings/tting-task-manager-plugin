//! The sums of the spec with its own numbers, and the whole of the app through `App::call`.
use crate::app::{App, METHODS};
use crate::dates::{self, Day, add};
use crate::plan;
use crate::rpc::{Fault, user};
use crate::rules::{self, Draft, KINDS, Terms};
use crate::store::{Item, Port};
use crate::{contract, notices, tools};
use serde_json::{Value, json};
use std::sync::Arc;

const TODAY: &str = "2026-12-30";

fn d(s: &str) -> Day {
    dates::read(s).expect(s)
}

fn call(app: &Arc<App>, name: &str, args: Value) -> Value {
    app.call(name, &args)
        .unwrap_or_else(|e| panic!("{name} {args}: {e:?}"))
}

fn id(v: &Value) -> i64 {
    v["id"].as_i64().unwrap_or_else(|| panic!("no id: {v}"))
}

fn rows(v: &Value) -> &Vec<Value> {
    v.as_array().unwrap_or_else(|| panic!("no list: {v}"))
}

fn vessel(app: &Arc<App>, name: &str) -> i64 {
    id(&call(app, "vessel.save", json!({ "name": name })))
}

fn cert(app: &Arc<App>, vessel: i64, kind: &str, issued: &str, expires: &str) -> i64 {
    id(&call(
        app,
        "cert.save",
        json!({ "vessel": vessel, "kind": kind, "issued": issued, "expires": expires }),
    ))
}

fn rev(app: &Arc<App>, what: &str, id: i64) -> i64 {
    let v = call(app, what, json!({ "id": id }));
    let own = if what == "booking" { &v } else { &v[what] };
    own["rev"].as_i64().unwrap_or_else(|| panic!("{v}"))
}

/// The item of a certificate whose name in the rules is `key`, done or not.
fn item(app: &Arc<App>, cert: i64, key: &str) -> Value {
    let all: Vec<Item> =
        crate::store::rows(&app.db().unwrap(), "WHERE cert_id = ?1", [cert]).unwrap();
    let found = all
        .iter()
        .find(|i| i.key() == key)
        .unwrap_or_else(|| panic!("no {key}"));
    call(app, "item", json!({ "id": found.id }))["item"].clone()
}

fn complete(app: &Arc<App>, item: &Value, date: &str, cert: Value) -> Value {
    call(
        app,
        "item.complete",
        json!({ "id": item["id"], "rev": rev(app, "item", id(item)), "date": date, "cert": cert }),
    )
}

fn book(app: &Arc<App>, vessel: i64, items: &[&Value]) -> Value {
    let ids: Vec<&Value> = items.iter().map(|i| &i["id"]).collect();
    call(
        app,
        "booking.save",
        json!({ "vessel": vessel, "items": ids, "office": "부산 지부", "attend": "2027-01-10" }),
    )
}

fn terms(kind: &str, issued: &str, expires: &str) -> Terms {
    Terms {
        kind: kind.into(),
        form: "full".into(),
        issued: dates::read(issued),
        expires: dates::read(expires),
        cycle: None,
        extended: None,
    }
}

fn span(d: &Draft) -> String {
    format!(
        "{} {}~{}",
        dates::write(d.base),
        dates::write(d.opens),
        dates::write(d.due)
    )
}

fn spans(kind: &str, issued: &str, expires: &str, of: &str) -> Vec<String> {
    terms(kind, issued, expires)
        .drafts()
        .iter()
        .filter(|d| d.kind == of)
        .map(span)
        .collect()
}

// ---------- days ----------
#[test]
fn days_are_read_strictly_and_months_end_where_they_end() {
    for odd in [
        "2027-1-02",
        "2027-02-29",
        "02/01/2027",
        "2027-01-02T00:00",
        "0001-01-01",
        "9999-12-31",
        "+2027-01-02",
        "",
    ] {
        assert_eq!(dates::read(odd), None, "{odd}");
    }
    assert_eq!(add(d("2026-05-31"), -3), d("2026-02-28"));
    assert_eq!(add(d("2028-05-31"), -3), d("2028-02-29"));
    assert_eq!(add(d("2028-02-29"), 60), d("2033-02-28"));
    assert_eq!(dates::left(d(TODAY), d("2027-01-12")), 13);
    assert_eq!(dates::left(d(TODAY), d("2027-03-20")), 80);
    assert_eq!(dates::left(d(TODAY), d(TODAY)), 0);
    assert_eq!(dates::left(d(TODAY), d("2026-12-18")), -12);
}

#[test]
fn states_change_on_the_right_day() {
    let state = |o: &str, e: &str| rules::state(d(TODAY), 30, dates::read(o), dates::read(e), None);
    assert_eq!(state("2026-09-29", "2026-12-29"), "overdue");
    assert_eq!(state("2026-09-30", "2026-12-30"), "soon");
    assert_eq!(state("2026-10-29", "2027-01-29"), "soon");
    assert_eq!(state("2026-10-30", "2027-01-30"), "due");
    assert_eq!(state("2026-12-30", "2027-03-30"), "due");
    assert_eq!(state("2026-12-31", "2027-03-31"), "later");
    assert_eq!(state("", "2027-06-01"), "due");
    assert_eq!(state("2026-01-01", ""), "none");
    // Late comes before not open yet, whatever the person wrote.
    assert_eq!(state("2027-01-05", "2027-01-10"), "soon");
    let rest = Some((d("2026-11-01"), d("2027-06-01")));
    let mid = |on: &str| {
        rules::state(
            d(on),
            30,
            Some(d("2026-05-01")),
            Some(d("2027-12-01")),
            rest,
        )
    };
    assert_eq!(
        [
            mid("2026-11-01"),
            mid("2026-11-02"),
            mid("2027-05-31"),
            mid("2027-06-01")
        ],
        ["due", "later", "later", "due"]
    );
}

#[test]
fn five_years_begin_where_the_old_ones_did() {
    let start = |i: &str, e: &str| dates::write(terms("class", i, e).cycle().unwrap());
    assert_eq!(start("2024-06-20", "2029-06-15"), "2024-06-15");
    assert_eq!(start("2024-04-02", "2029-06-15"), "2024-06-15");
    assert_eq!(start("2023-03-01", "2028-02-29"), "2023-02-28");
    assert_eq!(start("2026-02-10", "2029-06-15"), "2026-02-10");
    assert_eq!(start("", "2029-06-15"), "2024-06-15");
    assert_eq!(
        dates::write(terms("passenger", "", "2027-06-15").cycle().unwrap()),
        "2026-06-15"
    );
    assert_eq!(
        dates::write(terms("other", "", "2029-06-15").cycle().unwrap()),
        "2024-06-15"
    );
}

#[test]
fn windows_are_three_months_around_the_day() {
    let annual = |i: &str, e: &str| spans("load_line", i, e, "annual");
    assert_eq!(
        annual("2024-04-02", "2029-06-15"),
        [
            "2025-06-15 2025-03-15~2025-09-15",
            "2026-06-15 2026-03-15~2026-09-15",
            "2027-06-15 2027-03-15~2027-09-15",
            "2028-06-15 2028-03-15~2028-09-15"
        ]
    );
    assert_eq!(
        annual("2025-05-31", "2030-05-31"),
        [
            "2026-05-31 2026-02-28~2026-08-31",
            "2027-05-31 2027-02-28~2027-08-31",
            "2028-05-31 2028-02-29~2028-08-31",
            "2029-05-31 2029-02-28~2029-08-31"
        ]
    );
    let bases = |i: &str, e: &str| {
        annual(i, e)
            .iter()
            .map(|s| s[..10].to_string())
            .collect::<Vec<_>>()
    };
    // The certificate was issued a day after the anniversary the five years begin on.
    assert_eq!(
        bases("2023-03-01", "2028-02-29"),
        ["2024-02-29", "2025-02-28", "2026-02-28", "2027-02-28"]
    );
    assert_eq!(
        bases("2025-09-10", "2028-09-10"),
        ["2026-09-10", "2027-09-10"]
    );
    assert_eq!(bases("2026-06-15", "2028-06-15"), ["2027-06-15"]);
    assert_eq!(bases("2026-10-01", "2027-10-01"), Vec::<String>::new());
    let renewal = |i: &str, e: &str, k: &str| spans(k, i, e, "renewal").concat();
    assert_eq!(
        renewal("2024-04-02", "2029-06-15", "class"),
        "2029-06-15 2029-03-15~2029-06-15"
    );
    assert_eq!(
        renewal("2025-05-31", "2030-05-31", "class"),
        "2030-05-31 2030-02-28~2030-05-31"
    );
    assert_eq!(
        renewal("2023-03-01", "2028-02-29", "class"),
        "2028-02-29 2027-11-29~2028-02-29"
    );
    assert_eq!(
        renewal("2026-10-05", "2027-04-05", "sanitation"),
        "2027-04-05 2027-03-05~2027-04-05"
    );
    let mut longer = terms("class", "2024-04-02", "2029-06-15");
    longer.extended = Some(d("2029-08-01"));
    assert_eq!(longer.drafts().last().unwrap().due, d("2029-08-01"));
}

#[test]
fn every_kind_brings_the_items_of_its_shape() {
    let years = |k: &str| (1..=4).map(|n| format!("{k}:{n}")).collect::<Vec<_>>();
    for k in &KINDS {
        let months = k.months.unwrap_or(60);
        let issued = d("2026-06-15");
        let mut t = terms(k.code, "2026-06-15", "");
        t.expires = Some(add(issued, months));
        t.form = rules::default_form(k.code).into();
        let mut keys: Vec<String> = t
            .drafts()
            .iter()
            .map(|d| crate::store::item_key(d.kind, d.nth))
            .collect();
        keys.sort();
        let mut want: Vec<String> = match k.code {
            "class" | "safety_construction" | "iopp" | "nls" | "iapp" | "bwm" | "ibc" | "igc" => {
                [years("annual"), vec!["intermediate".into()]].concat()
            }
            "safety_equipment" => [years("annual"), vec!["periodical".into()]].concat(),
            "safety_radio" => years("periodical"),
            "load_line" => years("annual"),
            "doc" => years("audit_annual"),
            "smc" | "issc" | "mlc" => vec!["audit_mid".into()],
            _ => vec![],
        };
        if !["tonnage", "iee", "afs"].contains(&k.code) {
            want.push("renewal".into());
        }
        want.sort();
        assert_eq!(keys, want, "{}", k.code);
        for form in ["interim", "short"] {
            t.form = form.into();
            assert_eq!(t.drafts().len(), 1, "{} {form}", k.code);
        }
    }
    let audits: Vec<&str> = KINDS.iter().filter(|k| k.audit).map(|k| k.code).collect();
    assert_eq!(audits, ["doc", "smc", "issc", "mlc"]);
}

#[test]
fn the_middle_survey_has_two_windows_and_a_rest() {
    let mid = |k: &str, i: &str, e: &str| {
        terms(k, i, e)
            .drafts()
            .into_iter()
            .find(|d| d.nth.is_none() && d.kind != "renewal")
    };
    let oil = mid("iopp", "2024-06-15", "2029-06-15").unwrap();
    assert_eq!(span(&oil), "2027-06-15 2026-03-15~2027-09-15");
    assert_eq!(oil.gap, Some((d("2026-09-15"), d("2027-03-15"))));
    for k in ["class", "safety_construction"] {
        assert_eq!(mid(k, "2024-06-15", "2029-06-15").unwrap().gap, None, "{k}");
    }
    let two = mid("iopp", "2025-09-10", "2028-09-10").unwrap();
    assert_eq!(
        (span(&two), two.gap),
        ("2027-09-10 2027-06-10~2027-12-10".into(), None)
    );
    assert_eq!(mid("iopp", "2026-06-15", "2028-06-15"), None);
    let audit = mid("smc", "2024-06-15", "2029-06-15").unwrap();
    assert_eq!(span(&audit), "2027-06-15 2026-06-15~2027-06-15");
    assert_eq!(mid("smc", "2025-09-10", "2028-09-10"), None);
    assert!(terms("smc", "2025-09-10", "2028-09-10").short_mid());
    assert!(!terms("smc", "2024-06-15", "2029-06-15").short_mid());
}

#[test]
fn the_rest_between_two_windows_is_never_shown_as_time() {
    let app = App::test_on(TODAY);
    let v = vessel(&app, "하나");
    let c = cert(&app, v, "iopp", "2024-05-20", "2029-05-20");
    let mid = item(&app, c, "intermediate");
    let two = |a: &str, b: &str| json!([a, b]);
    let last = two("2027-02-20", "2027-08-20");
    assert_eq!(mid["windows"], json!([last]));
    let one = call(&app, "vessel", json!({ "id": v }));
    let seen = rows(&one["items"]).iter().find(|i| i["id"] == mid["id"]);
    assert_eq!(seen.unwrap()["windows"], json!([last]));
    let letter = |attend: Option<&str>| {
        let draft = json!({ "vessel": v, "items": [mid["id"]], "attend": attend });
        let got = call(
            &app,
            "letter.write",
            json!({ "draft": draft, "lang": "ko" }),
        );
        got["body"].as_str().unwrap().to_string()
    };
    for on in [None, Some("2027-03-02")] {
        let body = letter(on);
        assert!(
            body.contains("2027-02-20") && body.contains("2027-08-20"),
            "{body}"
        );
        assert!(!body.contains("2026-02-20"), "{body}");
    }
    app.set_now("2026-05-01T10:00:00");
    assert_eq!(
        item(&app, c, "intermediate")["windows"],
        json!([two("2026-02-20", "2026-08-20"), last])
    );
    assert!(letter(None).contains("2026-08-20"));
}

#[test]
fn a_company_holds_only_its_own_certificates() {
    let app = App::test_on(TODAY);
    let make = |kind: &str| {
        let args =
            json!({ "vessel": null, "kind": kind, "custom": "장부", "expires": "2029-06-15" });
        call(&app, "cert.save", args)
    };
    assert_eq!(
        make("class")["bad"],
        json!([{ "field": "kind", "key": "bad.company_kind" }])
    );
    assert!(make("doc")["id"].is_i64() && make("other")["id"].is_i64());
}

#[test]
fn the_next_end_follows_the_old_one_only_in_the_last_three_months() {
    let next = |e: &str, on: &str| terms("class", "", e).next_expires(d(on)).map(dates::write);
    for (e, on, want) in [
        ("2029-06-15", "2029-04-02", "2034-06-15"),
        ("2029-06-15", "2029-03-15", "2034-06-15"),
        ("2029-06-15", "2029-03-14", "2034-03-14"),
        ("2029-06-15", "2029-01-20", "2034-01-20"),
        ("2029-06-15", "2029-07-01", "2034-06-15"),
        ("2029-05-31", "2029-02-28", "2034-05-31"),
        ("2028-02-29", "2028-02-10", "2033-02-28"),
    ] {
        assert_eq!(next(e, on).as_deref(), Some(want), "{e} {on}");
    }
    assert_eq!(next("2020-01-10", TODAY), None);
    let other = |k: &str, e: &str, on: &str| terms(k, "", e).next_expires(d(on)).map(dates::write);
    assert_eq!(
        other("sanitation", "2026-09-10", "2026-08-31").unwrap(),
        "2027-02-28"
    );
    assert_eq!(
        other("sanitation", "2026-11-01", "2026-10-05").unwrap(),
        "2027-04-05"
    );
    assert_eq!(
        other("bunker", "2027-02-20", "2026-10-05").unwrap(),
        "2028-02-20"
    );
    assert_eq!(other("other", "2027-02-20", "2026-10-05"), None);
}

#[test]
fn the_bottom_is_seen_twice_in_five_years() {
    let bottom = |last: &str, e: &str, x: &str| {
        dates::write(dates::bottom(
            d(last),
            dates::read(e).map(|e| (e, dates::read(x))),
        ))
    };
    for (last, e, x, want) in [
        ("2024-06-10", "2029-06-15", "", "2027-06-10"),
        ("2026-12-10", "2029-06-15", "", "2029-06-15"),
        ("2028-06-20", "2029-06-15", "", "2031-06-20"),
        ("2026-07-01", "2029-06-15", "2029-09-15", "2029-07-01"),
        ("2028-03-14", "2029-06-15", "", "2029-06-15"),
        ("2028-03-15", "2029-06-15", "", "2031-03-15"),
        ("2024-02-29", "", "", "2027-02-28"),
    ] {
        assert_eq!(bottom(last, e, x), want, "{last}");
    }
    assert_eq!(rules::own_opens(d("2027-06-10"), None), d("2027-03-10"));
    assert_eq!(rules::own_opens(d("2027-06-10"), Some(6)), d("2027-05-10"));
}

#[test]
fn the_last_digit_of_the_ship_number_is_checked() {
    assert!(rules::imo_ok("9074729"));
    for n in ["9074720", "0000000", "907472", "90747290", "abcdefg"] {
        assert!(!rules::imo_ok(n), "{n}");
    }
}

// ---------- together ----------
fn window(id: i64, opens: &str, due: &str) -> Item {
    Item {
        id,
        rev: 1,
        sample: false,
        since: None,
        vessel: Some(1),
        cert: None,
        kind: "annual".into(),
        nth: None,
        name: None,
        opens: dates::read(opens),
        base: None,
        due: dates::read(due),
        gap: None,
        manual: false,
        recheck: false,
        repeat: None,
        last_on: None,
        handled: "open".into(),
        done_on: None,
    }
}

const A: i64 = 1;
const B: i64 = 2;
const C: i64 = 3;
const D: i64 = 4;
const E: i64 = 5;

fn three() -> Vec<Item> {
    vec![
        window(A, "2027-03-15", "2027-09-15"),
        window(B, "2027-02-20", "2027-08-20"),
        window(C, "2026-06-15", "2027-06-15"),
    ]
}

#[test]
fn what_overlaps_is_put_together() {
    let groups = |list: &[Item]| {
        let list: Vec<&Item> = list.iter().collect();
        plan::groups(d(TODAY), &list)
            .into_iter()
            .map(|g| {
                (
                    g.now,
                    dates::write(g.from),
                    g.to.map(dates::write).unwrap_or_default(),
                    g.items,
                )
            })
            .collect::<Vec<_>>()
    };
    let one = |now: bool, from: &str, to: &str, items: &[i64]| {
        (now, from.to_string(), to.to_string(), items.to_vec())
    };
    assert_eq!(
        groups(&three()),
        [one(false, "2027-03-15", "2027-06-15", &[C, B, A])]
    );
    let late = window(D, "2026-08-01", "2026-12-20");
    let more = [
        three(),
        vec![late.clone(), window(E, "2027-10-01", "2028-04-01")],
    ]
    .concat();
    assert_eq!(
        groups(&more),
        [
            one(true, TODAY, "2027-06-15", &[D, C]),
            one(false, "2027-03-15", "2027-08-20", &[B, A]),
            one(false, "2027-10-01", "2028-04-01", &[E])
        ]
    );
    assert_eq!(groups(&[late]), [one(true, TODAY, "", &[D])]);
    assert_eq!(groups(&[]), []);
    // Between two windows the second one counts.
    let mut mid = window(A, "2026-03-15", "2027-09-15");
    mid.gap = Some((d("2026-09-15"), d("2027-03-15")));
    assert_eq!(
        groups(&[mid]),
        [one(false, "2027-03-15", "2027-09-15", &[A])]
    );
}

#[test]
fn ports_are_put_in_order_of_what_they_miss() {
    let port = |id: i64, arrive: &str, depart: &str| Port {
        id,
        rev: 1,
        sample: false,
        vessel: 1,
        port: id.to_string(),
        arrive: d(arrive),
        depart: d(depart),
        note: String::new(),
    };
    let list = [
        port(1, "2027-02-01", "2027-02-04"),
        port(2, "2027-03-20", "2027-03-22"),
        port(3, "2027-06-20", "2027-06-24"),
        port(4, "2026-12-01", "2026-12-29"),
    ];
    let stays = |items: &[Item], ports: &[Port]| {
        let (items, ports): (Vec<&Item>, Vec<&Port>) =
            (items.iter().collect(), ports.iter().collect());
        plan::stays(d(TODAY), &items, &ports)
            .into_iter()
            .map(|s| (s.port, s.can, s.miss))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        stays(&three(), &list),
        [
            (2, vec![A, B, C], vec![]),
            (1, vec![C], vec![]),
            (3, vec![A, B], vec![C])
        ]
    );
    let late = window(D, "2026-08-01", "2026-12-20");
    assert_eq!(stays(&[late], &list[..1]), [(1, vec![D], vec![])]);
    let mut mid = window(A, "2026-03-15", "2027-09-15");
    mid.gap = Some((d("2027-01-15"), d("2027-03-15")));
    assert_eq!(stays(&[mid.clone()], &list[..1])[0].1, Vec::<i64>::new());
    assert_eq!(
        stays(&[mid], &[port(1, "2027-01-15", "2027-01-20")])[0].1,
        [A]
    );
    // Already there: only the days from today count.
    assert_eq!(
        stays(
            &[window(A, "2026-12-01", "2026-12-31")],
            &[port(1, "2026-12-20", "2027-01-02")]
        )[0]
        .1,
        [A]
    );
}

#[test]
fn a_plan_leaves_out_what_is_booked_and_marks_the_other_year() {
    let app = App::test_on("2026-07-01");
    let v = vessel(&app, "하나");
    let oil = cert(&app, v, "iopp", "2024-06-15", "2029-06-15");
    let plan = call(&app, "plan", json!({ "vessel": v }));
    let second = rows(&plan["groups"][0]["items"])
        .iter()
        .find(|i| i["kind"] == "annual")
        .unwrap()
        .clone();
    assert_eq!(
        (&second["id"], &second["or_mid"]),
        (&item(&app, oil, "annual:2")["id"], &json!(true))
    );
    assert_eq!(plan["pick"], Value::Null);
    book(&app, v, &[&second]);
    let after = call(&app, "plan", json!({ "vessel": v }));
    assert!(
        !after["groups"]
            .to_string()
            .contains(&format!("\"id\":{},", second["id"]))
    );
}

// ---------- the sample ----------
#[test]
fn the_sample_comes_out_the_same_on_any_day() {
    for today in [TODAY, "2027-02-28", "2027-05-31", "2028-02-29"] {
        let app = App::test_on(today);
        call(&app, "sample.load", json!({}));
        let list = call(&app, "vessels", json!({}));
        let states: Vec<&str> = rows(&list["rows"])
            .iter()
            .map(|v| v["state"].as_str().unwrap())
            .collect();
        assert_eq!(
            states,
            [
                "overdue", "soon", "due", "due", "later", "later", "later", "none"
            ],
            "{today}"
        );
        let home = call(&app, "home", json!({}));
        assert_eq!(
            home["counts"],
            json!({ "overdue": 1, "soon": 1, "due": 2, "later": 3, "none": 1 })
        );
        assert_eq!(
            (&home["total"], &home["requested"], &home["ongoing"]),
            (&json!(8), &json!(2), &json!(1))
        );
        assert_eq!(
            (&home["company"]["state"], &home["company"]["warn"]),
            (&json!("later"), &json!(false))
        );
        assert_eq!(home["bookings_total"], 6);
        let shell = call(&app, "shell", json!({}));
        assert_eq!(
            (
                &shell["unread"],
                &shell["fleets"][0]["n"],
                &shell["fleets"][1]["n"]
            ),
            (&json!(5), &json!(3), &json!(2)),
            "{today}"
        );
        assert_eq!(
            (
                &shell["sample"]["vessels"],
                &shell["sample"]["bookings"],
                &shell["sample"]["mine"]
            ),
            (&json!(8), &json!(6), &json!(0))
        );
        // Every window that closed before has a day.
        for v in rows(&list["rows"]) {
            let one = call(&app, "vessel", json!({ "id": v["id"] }));
            assert_eq!(one["norecord"], json!([]), "{today} {}", v["name"]);
            assert!(
                rows(&one["done"])
                    .iter()
                    .all(|i| i["done_on"].as_str().is_none_or(|on| on <= today)),
                "{today}"
            );
        }
        let late = &home["first"][0];
        assert_eq!(late["left"], -12, "{today}");
        assert_eq!(home["first"][1]["left"], 13, "{today}");
        // The late one can be done with two more, in the first of its ports.
        let ship = &rows(&list["rows"])[0]["id"];
        let first = call(&app, "plan", json!({ "vessel": ship }));
        let (group, ports) = (&first["groups"][0], rows(&first["ports"]));
        assert_eq!(
            (&group["now"], rows(&group["items"]).len()),
            (&json!(true), 3)
        );
        assert_eq!(
            (ports.len(), rows(&ports[0]["can"]).len()),
            (2, 3),
            "{today}"
        );
        // Three can be done in one port, and no visit is outside its window.
        let third = call(
            &app,
            "plan",
            json!({ "vessel": rows(&list["rows"])[2]["id"] }),
        );
        assert_eq!(rows(&third["ports"][0]["can"]).len(), 3, "{today}");
        assert_eq!(rows(&third["ports"]).len(), 3);
        for b in rows(&call(&app, "bookings", json!({}))["rows"]) {
            let i = &b["items"][0];
            let on = b["attend"].as_str().unwrap();
            assert!(
                i["opens"].as_str().unwrap() <= on && on <= i["due"].as_str().unwrap(),
                "{today} {b}"
            );
        }
    }
}

#[test]
fn the_sample_comes_once_and_leaves_what_is_mine() {
    let app = App::test_on(TODAY);
    let mine = vessel(&app, "내 배");
    let first = call(&app, "sample.load", json!({}));
    let count = || call(&app, "shell", json!({}))["total"].clone();
    assert_eq!(count(), 9);
    assert_eq!(call(&app, "sample.load", json!({}))["undo"], Value::Null);
    assert_eq!(count(), 9);
    assert!(first["undo"].is_i64());
    let made_up = call(&app, "shell", json!({}))["vessels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == "가온 1호")
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    cert(&app, made_up, "ispp", "2026-01-01", "2031-01-01");
    let doc = id(&call(
        &app,
        "cert.save",
        json!({ "vessel": null, "kind": "doc", "issued": "2026-01-01", "expires": "2031-01-01" }),
    ));
    let shell = call(&app, "shell", json!({}));
    assert_eq!(
        (&shell["sample"]["mine"], &shell["company"]),
        (&json!(1), &json!("예시 해운"))
    );
    let gone = call(&app, "sample.clear", json!({}));
    let shell = call(&app, "shell", json!({}));
    assert_eq!(
        (
            &shell["total"],
            &shell["sample"],
            &shell["company"],
            &shell["unread"]
        ),
        (&json!(1), &Value::Null, &json!(""), &json!(0))
    );
    assert_eq!(rows(&shell["fleets"]).len(), 0);
    assert_eq!(
        (
            &call(&app, "vessel", json!({ "id": mine }))["vessel"]["name"],
            id(&call(&app, "cert", json!({ "id": doc }))["cert"])
        ),
        (&json!("내 배"), doc)
    );
    call(&app, "undo", json!({ "id": gone["undo"] }));
    let shell = call(&app, "shell", json!({}));
    assert_eq!(
        (&shell["total"], &shell["unread"], &shell["sample"]["mine"]),
        (&json!(9), &json!(5), &json!(1))
    );
}

// ---------- certificates ----------
#[test]
fn windows_closed_before_the_certificate_was_written_down_are_not_late() {
    let app = App::test_on(TODAY);
    let v = vessel(&app, "하나");
    let c = cert(&app, v, "load_line", "2024-04-02", "2029-06-15");
    let got = call(&app, "cert", json!({ "id": c }));
    let past: Vec<&Value> = rows(&got["past"]).iter().map(|p| &p["key"]).collect();
    assert_eq!(past, ["annual:1", "annual:2"]);
    let one = call(&app, "vessel", json!({ "id": v }));
    assert_eq!(
        (&one["state"], &one["norecord"]),
        (
            &json!("later"),
            &json!([{ "cert": c, "name": "만재흘수선", "n": 2 }])
        )
    );
    let saved = call(
        &app,
        "cert.save",
        json!({ "id": c, "rev": got["cert"]["rev"], "past": [{ "key": "annual:1", "done_on": "2025-06-01" }] }),
    );
    assert_eq!(id(&saved), c);
    assert_eq!(
        (
            &item(&app, c, "annual:1")["handled"],
            &item(&app, c, "annual:1")["done_on"]
        ),
        (&json!("done"), &json!("2025-06-01"))
    );
    assert_eq!(item(&app, c, "annual:2")["handled"], "norecord");
    // A window that closes later is late.
    app.set_now("2027-09-15T10:00:00");
    assert_eq!(item(&app, c, "annual:3")["state"], "soon");
    app.set_now("2027-09-16T10:00:00");
    assert_eq!(call(&app, "vessel", json!({ "id": v }))["state"], "overdue");
    // An expired certificate is late from the start.
    let old = cert(&app, v, "sanitation", "2026-01-01", "2026-07-01");
    assert_eq!(item(&app, old, "renewal")["state"], "overdue");
}

#[test]
fn the_middle_survey_stands_in_for_the_annual_one_of_its_year() {
    let app = App::test_on("2027-08-01");
    let v = vessel(&app, "하나");
    let make = |past: Value| {
        let saved = call(
            &app,
            "cert.save",
            json!({ "vessel": v, "kind": "class", "number": past.to_string(), "issued": "2024-06-15", "expires": "2029-06-15", "past": past }),
        );
        id(&saved)
    };
    let a = make(json!([]));
    let mid = item(&app, a, "intermediate");
    assert_eq!(
        complete(&app, &mid, "2027-07-01", Value::Null)["warn"],
        Value::Null
    );
    assert_eq!(item(&app, a, "annual:3")["handled"], "covered");
    assert_eq!(item(&app, a, "annual:2")["handled"], "norecord");
    let b = make(json!([]));
    complete(
        &app,
        &item(&app, b, "intermediate"),
        "2026-12-01",
        Value::Null,
    );
    assert_eq!(
        (
            &item(&app, b, "annual:2")["handled"],
            &item(&app, b, "annual:3")["handled"]
        ),
        (&json!("norecord"), &json!("open"))
    );
    // One that was done itself stays done.
    let c = make(json!([]));
    complete(&app, &item(&app, c, "annual:3"), "2027-06-20", Value::Null);
    complete(
        &app,
        &item(&app, c, "intermediate"),
        "2027-06-20",
        Value::Null,
    );
    assert_eq!(item(&app, c, "annual:3")["handled"], "done");
    // An oil certificate rests between its two windows.
    let oil = cert(&app, v, "iopp", "2024-06-15", "2029-06-15");
    assert_eq!(
        complete(
            &app,
            &item(&app, oil, "intermediate"),
            "2026-12-01",
            Value::Null
        )["warn"],
        "warn.outside"
    );
}

#[test]
fn new_dates_leave_alone_what_was_done_changed_or_booked() {
    let app = App::test_on("2027-07-01");
    let v = vessel(&app, "하나");
    let c = cert(&app, v, "load_line", "2024-06-15", "2029-06-15");
    complete(&app, &item(&app, c, "annual:3"), "2027-06-20", Value::Null);
    let fourth = item(&app, c, "annual:4");
    let by_hand = json!({ "id": fourth["id"], "rev": fourth["rev"], "opens": "2028-04-01", "due": "2028-08-01" });
    call(&app, "item.save", by_hand);
    assert_eq!(item(&app, c, "annual:4")["manual"], true);
    let new = json!({ "id": c, "rev": rev(&app, "cert", c), "issued": "2024-07-15", "expires": "2029-07-15" });
    let preview = call(
        &app,
        "cert.preview",
        json!({ "id": c, "vessel": v, "kind": "load_line", "form": "full", "issued": "2024-07-15", "expires": "2029-07-15" }),
    );
    let undo = call(&app, "cert.save", new)["undo"].clone();
    let (third, fourth, end) = (
        item(&app, c, "annual:3"),
        item(&app, c, "annual:4"),
        item(&app, c, "renewal"),
    );
    assert_eq!(
        (&third["due"], &third["recheck"], &third["handled"]),
        (&json!("2027-09-15"), &json!(true), &json!("done"))
    );
    assert_eq!(
        (&fourth["due"], &fourth["recheck"]),
        (&json!("2028-08-01"), &json!(true))
    );
    assert_eq!(
        (&end["due"], &end["recheck"]),
        (&json!("2029-07-15"), &json!(false))
    );
    let due = |list: &Value| {
        rows(list)
            .iter()
            .map(|i| i["due"].clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        due(&preview["items"]),
        due(&call(&app, "cert", json!({ "id": c }))["items"])
    );
    call(&app, "undo", json!({ "id": undo }));
    assert_eq!(item(&app, c, "renewal")["due"], "2029-06-15");
    let fourth = item(&app, c, "annual:4");
    call(
        &app,
        "item.reset",
        json!({ "id": fourth["id"], "rev": fourth["rev"] }),
    );
    let fourth = item(&app, c, "annual:4");
    assert_eq!(
        (&fourth["due"], &fourth["manual"]),
        (&json!("2028-09-15"), &json!(false))
    );
}

#[test]
fn a_look_ahead_saves_nothing() {
    let app = App::test_on(TODAY);
    let v = vessel(&app, "하나");
    let before = call(&app, "rev", json!({}));
    let got = call(
        &app,
        "cert.preview",
        json!({ "vessel": v, "kind": "smc", "form": null, "issued": "2025-09-10", "expires": "2028-09-10" }),
    );
    assert_eq!(
        (
            &got["form"],
            &got["short_mid"],
            &got["cycle_shown"],
            &got["cycle"]
        ),
        (
            &json!("full"),
            &json!(true),
            &json!(true),
            &json!("2025-09-10")
        )
    );
    assert_eq!(
        (rows(&got["items"]).len(), &got["items"][0]["id"]),
        (1, &Value::Null)
    );
    let empty = call(
        &app,
        "cert.preview",
        json!({ "vessel": v, "kind": "class", "issued": "2026-12-01" }),
    );
    assert_eq!(
        (&empty["expires"], &empty["items"]),
        (&json!("2031-12-01"), &json!([]))
    );
    assert_eq!(
        call(
            &app,
            "cert.preview",
            json!({ "vessel": v, "kind": "tonnage" })
        )["form"],
        "none"
    );
    assert_eq!(call(&app, "rev", json!({})), before);
    assert_eq!(call(&app, "certs", json!({}))["rows"], json!([]));
}

#[test]
fn a_shorter_certificate_can_say_where_its_five_years_began() {
    let app = App::test_on(TODAY);
    let v = vessel(&app, "하나");
    let new = json!({ "vessel": v, "kind": "class", "issued": "2026-02-10", "expires": "2029-06-15", "cycle": "2024-06-15" });
    let c = id(&call(&app, "cert.save", new));
    let got = call(&app, "cert", json!({ "id": c }));
    assert_eq!(
        (&got["cert"]["cycle"], &got["cert"]["cycle_shown"]),
        (&json!("2024-06-15"), &json!(true))
    );
    // 2026-06-15 is the second year now; the first one was before the certificate.
    assert_eq!(
        (&item(&app, c, "annual:2")["base"], rows(&got["past"]).len()),
        (&json!("2026-06-15"), 1)
    );
    // Nothing given for it: the number follows the new dates.
    let auto = id(&call(
        &app,
        "cert.save",
        json!({ "vessel": v, "kind": "iopp", "issued": "2026-02-10", "expires": "2029-06-15" }),
    ));
    call(
        &app,
        "cert.save",
        json!({ "id": auto, "rev": 1, "issued": "2026-03-01" }),
    );
    assert_eq!(
        call(&app, "cert", json!({ "id": auto }))["cert"]["cycle"],
        "2026-03-01"
    );
}

#[test]
fn only_the_latest_version_counts() {
    let app = App::test_on(TODAY);
    let v = vessel(&app, "하나");
    let old = cert(&app, v, "sanitation", "2026-01-01", "2026-07-01");
    let new = cert(&app, v, "sanitation", "2026-12-01", "2027-06-01");
    let older = cert(&app, v, "sanitation", "2025-06-01", "2025-12-01");
    assert_eq!(call(&app, "vessel", json!({ "id": v }))["state"], "later");
    let ids = |a: Value| {
        rows(&call(&app, "certs", a)["rows"])
            .iter()
            .map(id)
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(json!({})), [new]);
    assert_eq!(ids(json!({ "old": true })), [older, old, new]);
    let versions: Vec<i64> = rows(&call(&app, "cert", json!({ "id": new }))["older"])
        .iter()
        .map(id)
        .collect();
    assert_eq!(versions, [old, older]);
    let gone = call(&app, "delete", json!({ "what": "cert", "ids": [new] }));
    assert_eq!(call(&app, "vessel", json!({ "id": v }))["state"], "overdue");
    call(&app, "undo", json!({ "id": gone["undo"] }));
    assert_eq!(ids(json!({})), [new]);
    // Another kind, or a name of one's own, is another certificate.
    for name in ["크레인", "소화기"] {
        call(
            &app,
            "cert.save",
            json!({ "vessel": v, "kind": "other", "custom": name, "expires": "2027-06-01" }),
        );
    }
    assert_eq!(ids(json!({})).len(), 3);
}

// ---------- surveys that were done ----------
#[test]
fn a_renewal_brings_the_next_certificate() {
    let app = App::test_on("2029-04-10");
    let v = vessel(&app, "하나");
    let c = cert(&app, v, "class", "2024-04-02", "2029-06-15");
    let end = item(&app, c, "renewal");
    let look = call(
        &app,
        "complete.preview",
        json!({ "item": end["id"], "date": "2029-04-02" }),
    );
    assert_eq!(
        (&look["renewal"], &look["expires"], &look["warn"]),
        (&json!(true), &json!("2034-06-15"), &Value::Null)
    );
    assert_eq!(
        call(
            &app,
            "complete.preview",
            json!({ "item": end["id"], "date": "2029-01-20" })
        )["warn"],
        "warn.outside"
    );
    let args = |date: &str, cert: Value| json!({ "id": end["id"], "rev": end["rev"], "date": date, "cert": cert });
    assert_eq!(
        call(&app, "item.complete", args("2029-04-11", json!("later")))["bad"][0]["key"],
        "bad.done_future"
    );
    assert_eq!(
        call(&app, "item.complete", args("", json!("later")))["bad"][0]["key"],
        "bad.done_empty"
    );
    let wrong = call(
        &app,
        "item.complete",
        args(
            "2029-04-02",
            json!({ "issued": "2029-04-02", "expires": "2029-04-01" }),
        ),
    );
    assert_eq!(wrong["bad"][0]["key"], "bad.expires_order");
    let later = call(&app, "item.complete", args("2029-04-02", json!("later")));
    let waiting = item(&app, c, "renewal");
    assert_eq!(
        (&waiting["handled"], &waiting["left"], &waiting["state"]),
        (&json!("waiting"), &json!(66), &json!("due"))
    );
    call(&app, "undo", json!({ "id": later["undo"] }));
    let saved = call(
        &app,
        "item.complete",
        json!({ "id": end["id"], "rev": rev(&app, "item", id(&end)), "date": "2029-04-02", "cert": { "number": "N-2", "expires": "2034-06-15" } }),
    );
    let list = call(&app, "certs", json!({}));
    let new = &list["rows"][0];
    assert_eq!(
        (
            rows(&list["rows"]).len(),
            &new["number"],
            &new["issued"],
            &new["expires"]
        ),
        (1, &json!("N-2"), &json!("2029-04-02"), &json!("2034-06-15"))
    );
    assert_eq!(item(&app, id(new), "annual:1")["base"], "2030-06-15");
    assert_eq!(item(&app, c, "renewal")["handled"], "done");
    call(&app, "undo", json!({ "id": saved["undo"] }));
    assert_eq!(id(&call(&app, "certs", json!({}))["rows"][0]), c);
    // After the end the new one still counts from the old end.
    app.set_now("2029-07-01T10:00:00");
    let look = call(
        &app,
        "complete.preview",
        json!({ "item": end["id"], "date": "2029-07-01" }),
    );
    assert_eq!(
        (&look["expires"], &look["warn"]),
        (&json!("2034-06-15"), &json!("warn.after_expiry"))
    );
}

#[test]
fn items_of_ones_own_come_back() {
    let app = App::test_on(TODAY);
    let v = vessel(&app, "하나");
    let drill = json!({ "vessel": v, "kind": "other", "name": "소화 훈련", "last_on": "2026-11-15", "repeat": 3 });
    let one = id(&call(&app, "item.save", drill));
    let got = call(&app, "item", json!({ "id": one }))["item"].clone();
    assert_eq!(
        (&got["due"], &got["opens"], &got["state"]),
        (&json!("2027-02-15"), &json!("2027-01-15"), &json!("later"))
    );
    complete(&app, &got, "2026-12-30", Value::Null);
    let left = call(&app, "vessel", json!({ "id": v }));
    assert_eq!(
        (
            rows(&left["items"]).len(),
            &left["items"][0]["due"],
            &left["items"][0]["name"]
        ),
        (1, &json!("2027-03-30"), &json!("소화 훈련"))
    );
    let once = json!({ "vessel": v, "kind": "other", "name": "한 번", "due": "2027-03-01" });
    let once = id(&call(&app, "item.save", once));
    complete(
        &app,
        &call(&app, "item", json!({ "id": once }))["item"],
        "2026-12-30",
        Value::Null,
    );
    assert_eq!(
        rows(&call(&app, "vessel", json!({ "id": v }))["items"]).len(),
        1
    );
}

#[test]
fn the_bottom_follows_the_certificates() {
    let app = App::test_on(TODAY);
    let v = vessel(&app, "하나");
    let i = id(&call(
        &app,
        "item.save",
        json!({ "vessel": v, "kind": "bottom", "last_on": "2026-07-01" }),
    ));
    let due = || call(&app, "item", json!({ "id": i }))["item"]["due"].clone();
    assert_eq!(due(), "2029-07-01");
    let c = cert(&app, v, "class", "2024-04-02", "2029-06-15");
    assert_eq!(due(), "2029-06-15");
    call(
        &app,
        "cert.save",
        json!({ "id": c, "rev": 1, "extended": "2029-09-15" }),
    );
    assert_eq!(due(), "2029-07-01");
    cert(&app, v, "safety_construction", "2023-06-01", "2028-06-01");
    assert_eq!(due(), "2028-06-01");
    let bare = id(&call(
        &app,
        "item.save",
        json!({ "vessel": v, "kind": "bottom" }),
    ));
    assert_eq!(
        call(&app, "item", json!({ "id": bare }))["item"]["state"],
        "none"
    );
    complete(
        &app,
        &call(&app, "item", json!({ "id": i }))["item"],
        "2026-12-10",
        Value::Null,
    );
    let left = call(&app, "vessel", json!({ "id": v }));
    assert!(
        rows(&left["items"])
            .iter()
            .any(|x| x["kind"] == "bottom" && x["due"] == "2028-06-01" && x["id"] != i)
    );
}

// ---------- bookings ----------
#[test]
fn an_item_is_in_one_open_booking_only() {
    let app = App::test_on(TODAY);
    let v = vessel(&app, "하나");
    let c = cert(&app, v, "class", "2024-04-02", "2029-06-15");
    let (a, b) = (item(&app, c, "annual:3"), item(&app, c, "annual:4"));
    let first = id(&book(&app, v, &[&a]));
    assert_eq!(
        item(&app, c, "annual:3")["booking"],
        json!({ "id": first, "status": "requested" })
    );
    let twice = book(&app, v, &[&a, &b]);
    assert_eq!(
        (
            rows(&twice["taken"]).len(),
            &twice["taken_ids"][0],
            &twice["id"]
        ),
        (1, &a["id"], &Value::Null)
    );
    assert_eq!(rows(&call(&app, "bookings", json!({}))["rows"]).len(), 1);
    let status = |k: i64, to: &str| {
        call(
            &app,
            "booking.status",
            json!({ "id": k, "rev": rev(&app, "booking", k), "status": to }),
        )
    };
    assert_eq!(status(first, "done")["bad"][0]["key"], "bad.status");
    status(first, "ongoing");
    let canceled = status(first, "canceled");
    assert_eq!(item(&app, c, "annual:3")["booking"], Value::Null);
    let second = id(&book(&app, v, &[&a]));
    assert_eq!(
        status(first, "requested")["bad"],
        json!([{ "field": "items", "key": "bad.item_taken" }])
    );
    // The cancel cannot be taken back either while the item is asked for again.
    assert_eq!(
        app.call("undo", &json!({ "id": canceled["undo"] })),
        Err(user("error.undo_changed"))
    );
    status(second, "canceled");
    assert_eq!(id(&status(first, "requested")), first);
}

#[test]
fn finishing_a_booking_writes_down_what_was_done() {
    let app = App::test_on("2027-07-20");
    let v = vessel(&app, "하나");
    let c = cert(&app, v, "class", "2024-06-15", "2029-06-15");
    let line = cert(&app, v, "load_line", "2024-06-15", "2029-06-15");
    let (third, mid, other) = (
        item(&app, c, "annual:3"),
        item(&app, c, "intermediate"),
        item(&app, line, "annual:3"),
    );
    let k = id(&book(&app, v, &[&mid, &other]));
    let alone = id(&book(&app, v, &[&third]));
    let finish = |items: Value| {
        call(
            &app,
            "booking.complete",
            json!({ "id": k, "rev": rev(&app, "booking", k), "items": items }),
        )
    };
    let skipped =
        finish(json!([{ "id": mid["id"], "took": false }, { "id": other["id"], "took": false }]));
    assert_eq!(skipped["bad"][0]["key"], "bad.all_skipped");
    let wrong = finish(
        json!([{ "id": mid["id"], "took": true, "date": "2027-07-21" }, { "id": other["id"], "took": true, "date": "2027-07-10" }]),
    );
    assert_eq!(
        wrong["bad"],
        json!([{ "item": mid["id"], "field": "date", "key": "bad.done_future" }])
    );
    assert_eq!(item(&app, line, "annual:3")["handled"], "open");
    let done = finish(
        json!([{ "id": mid["id"], "took": true, "date": "2027-07-10" }, { "id": other["id"], "took": false }]),
    );
    assert_eq!(call(&app, "booking", json!({ "id": k }))["status"], "done");
    assert_eq!(
        (
            &item(&app, line, "annual:3")["handled"],
            &item(&app, line, "annual:3")["booking"]
        ),
        (&json!("open"), &Value::Null)
    );
    // The intermediate survey covered the only survey of the other booking.
    assert_eq!(item(&app, c, "annual:3")["handled"], "covered");
    assert_eq!(
        call(&app, "booking", json!({ "id": alone }))["status"],
        "canceled"
    );
    call(&app, "undo", json!({ "id": done["undo"] }));
    assert_eq!(
        (
            &call(&app, "booking", json!({ "id": k }))["status"],
            &call(&app, "booking", json!({ "id": alone }))["status"]
        ),
        (&json!("requested"), &json!("requested"))
    );
    assert_eq!(
        rows(&call(&app, "booking", json!({ "id": k }))["items"]).len(),
        2
    );
    // All of it received one by one ends it too.
    for (c, key) in [(c, "intermediate"), (line, "annual:3")] {
        complete(&app, &item(&app, c, key), "2027-07-10", Value::Null);
    }
    assert_eq!(call(&app, "booking", json!({ "id": k }))["status"], "done");
}

#[test]
fn a_booking_keeps_what_is_not_sent() {
    let app = App::test_on(TODAY);
    let v = vessel(&app, "하나");
    let c = cert(&app, v, "class", "2024-04-02", "2029-06-15");
    let k = id(&book(&app, v, &[&item(&app, c, "annual:3")]));
    let bad = |args: Value| {
        let mut all = json!({ "id": k, "rev": rev(&app, "booking", k) });
        for (key, v) in args.as_object().unwrap() {
            all[key] = v.clone();
        }
        call(&app, "booking.save", all)["bad"][0]["key"].clone()
    };
    assert_eq!(
        bad(json!({ "arrive": "2027-01-10", "depart": "2027-01-09" })),
        "bad.depart_order"
    );
    assert_eq!(bad(json!({ "attend_end": "2027-01-09" })), "bad.end_order");
    assert_eq!(bad(json!({ "time": "25:00" })), "bad.time");
    assert_eq!(bad(json!({ "items": [] })), "bad.items_empty");
    assert_eq!(bad(json!({ "items": [99_999] })), "bad.item_gone");
    assert_eq!(
        bad(
            json!({ "note": "메모", "prep": [{ "text": " 하나 ", "done": true }, { "text": "" }] })
        ),
        Value::Null
    );
    let got = call(&app, "booking", json!({ "id": k }));
    assert_eq!(
        (&got["office"], &got["note"], &got["prep"]),
        (
            &json!("부산 지부"),
            &json!("메모"),
            &json!([{ "text": "하나", "done": true }])
        )
    );
    assert_eq!(rows(&got["items"]).len(), 1);
}

// ---------- two at once, and taking back ----------
#[test]
fn an_old_number_is_refused_with_what_is_there_now() {
    let app = App::test_on(TODAY);
    let v = vessel(&app, "하나");
    call(
        &app,
        "vessel.save",
        json!({ "id": v, "rev": 1, "name": "둘" }),
    );
    let late = call(
        &app,
        "vessel.save",
        json!({ "id": v, "rev": 1, "name": "셋" }),
    );
    assert_eq!(
        (
            &late["conflict"]["now"]["name"],
            &late["conflict"]["now"]["rev"]
        ),
        (&json!("둘"), &json!(2))
    );
    let c = cert(&app, v, "class", "2024-04-02", "2029-06-15");
    let end = item(&app, c, "renewal");
    call(&app, "delete", json!({ "what": "vessel", "ids": [v] }));
    let gone = |m: &str, args: Value| call(&app, m, args)["conflict"].clone();
    assert_eq!(
        gone("vessel.save", json!({ "id": v, "rev": 2, "name": "셋" })),
        json!({ "gone": true, "closed": false })
    );
    assert_eq!(
        gone(
            "cert.save",
            json!({ "id": c, "rev": 1, "vessel": v, "kind": "class" })
        ),
        json!({ "gone": true, "closed": true })
    );
    assert_eq!(
        gone(
            "cert.save",
            json!({ "vessel": v, "kind": "class", "expires": "2029-06-15" })
        ),
        json!({ "gone": true, "closed": true })
    );
    assert_eq!(
        gone(
            "item.complete",
            json!({ "id": end["id"], "rev": 1, "date": TODAY })
        ),
        json!({ "gone": true, "closed": true })
    );
}

#[test]
fn a_deleted_vessel_comes_back_whole() {
    let app = App::test_on(TODAY);
    call(&app, "sample.load", json!({}));
    let v = id(&rows(&call(&app, "vessels", json!({}))["rows"])[2]);
    let all = |m: &str, args: Value| call(&app, m, args);
    let before = (
        all("vessel", json!({ "id": v })),
        all("schedule", json!({})),
        all("bookings", json!({})),
        all("notices", json!({})),
    );
    let look = all("delete.look", json!({ "what": "vessel", "id": v }));
    assert_eq!(
        (
            &look["vessels"],
            &look["certs"],
            &look["ports"],
            &look["bookings"]
        ),
        (&json!(1), &json!(4), &json!(3), &json!(1))
    );
    let gone = all("delete", json!({ "what": "vessel", "ids": [v] }));
    assert_eq!(
        app.call("vessel", &json!({ "id": v })),
        Err(user("error.gone"))
    );
    assert_eq!(all("shell", json!({}))["fleets"][0]["n"], 2);
    all("undo", json!({ "id": gone["undo"] }));
    let no_rev = |v: &Value| {
        let mut v = v.clone();
        strip(&mut v, "rev");
        v
    };
    let after = (
        all("vessel", json!({ "id": v })),
        all("schedule", json!({})),
        all("bookings", json!({})),
        all("notices", json!({})),
    );
    assert_eq!(no_rev(&before.0), no_rev(&after.0));
    assert_eq!(no_rev(&before.1), no_rev(&after.1));
    assert_eq!(no_rev(&before.2), no_rev(&after.2));
    assert_eq!(no_rev(&before.3), no_rev(&after.3));
    assert_eq!(
        app.call("undo", &json!({ "id": gone["undo"] })),
        Err(user("error.undo_gone"))
    );
}

fn strip(v: &mut Value, key: &str) {
    match v {
        Value::Object(m) => {
            m.remove(key);
            m.values_mut().for_each(|v| strip(v, key));
        }
        Value::Array(a) => a.iter_mut().for_each(|v| strip(v, key)),
        _ => {}
    }
}

#[test]
fn a_change_since_then_is_not_run_over() {
    let app = App::test_on(TODAY);
    let v = vessel(&app, "하나");
    let first = call(
        &app,
        "vessel.save",
        json!({ "id": v, "rev": 1, "name": "둘" }),
    );
    let second = call(
        &app,
        "vessel.save",
        json!({ "id": v, "rev": 2, "note": "메모" }),
    );
    assert_eq!(
        app.call("undo", &json!({ "id": first["undo"] })),
        Err(user("error.undo_changed"))
    );
    call(&app, "undo", json!({ "id": second["undo"] }));
    call(&app, "undo", json!({ "id": first["undo"] }));
    let now = call(&app, "vessel", json!({ "id": v }))["vessel"].clone();
    assert_eq!((&now["name"], &now["note"]), (&json!("하나"), &json!("")));
    // A screen that still has the number from before must not match by chance.
    assert!(now["rev"].as_i64().unwrap() > 3);
    let added = call(&app, "vessel.save", json!({ "name": "셋" }));
    cert(&app, id(&added), "class", "2024-04-02", "2029-06-15");
    assert_eq!(
        app.call("undo", &json!({ "id": added["undo"] })),
        Err(user("error.undo_changed"))
    );
}

#[test]
fn a_booking_that_lost_everything_is_canceled() {
    let app = App::test_on(TODAY);
    let v = vessel(&app, "하나");
    let (a, b) = (
        cert(&app, v, "class", "2024-04-02", "2029-06-15"),
        cert(&app, v, "iopp", "2024-04-02", "2029-06-15"),
    );
    let k = id(&book(
        &app,
        v,
        &[&item(&app, a, "annual:3"), &item(&app, b, "annual:3")],
    ));
    let look = call(&app, "delete.look", json!({ "what": "cert", "id": a }));
    assert_eq!(look["open"], json!(["하나 2027-01-10"]));
    call(&app, "delete", json!({ "what": "cert", "ids": [a] }));
    assert_eq!(
        call(&app, "booking", json!({ "id": k }))["status"],
        "requested"
    );
    let last = call(
        &app,
        "delete",
        json!({ "what": "item", "ids": [item(&app, b, "annual:3")["id"]] }),
    );
    assert_eq!(
        call(&app, "booking", json!({ "id": k }))["status"],
        "canceled"
    );
    call(&app, "undo", json!({ "id": last["undo"] }));
    let back = call(&app, "booking", json!({ "id": k }));
    assert_eq!(
        (&back["status"], rows(&back["items"]).len()),
        (&json!("requested"), 1)
    );
}

#[test]
fn many_can_write_at_once() {
    let app = App::test_on(TODAY);
    let v = vessel(&app, "하나");
    std::thread::scope(|s| {
        for n in 0..8 {
            let app = &app;
            s.spawn(move || {
                for k in 0..5 {
                    let port = json!({ "vessel": v, "port": format!("{n}-{k}"), "arrive": "2027-02-01", "sure": true });
                    call(app, "port.save", port);
                    call(app, "shell", json!({}));
                }
            });
        }
    });
    assert_eq!(
        rows(&call(&app, "vessel", json!({ "id": v }))["ports"]).len(),
        40
    );
    // Of all who hold the same number, one wins.
    let won = std::thread::scope(|s| {
        let tries: Vec<_> = (0..8)
            .map(|n| {
                s.spawn({
                    let app = &app;
                    move || {
                        call(
                            app,
                            "vessel.save",
                            json!({ "id": v, "rev": 1, "note": n.to_string() }),
                        )["id"]
                            .is_i64()
                    }
                })
            })
            .collect();
        tries
            .into_iter()
            .map(|t| t.join().unwrap())
            .filter(|w| *w)
            .count()
    });
    assert_eq!(won, 1);
}

// ---------- questions and mistakes ----------
#[test]
fn it_asks_before_it_saves_something_odd() {
    let app = App::test_on(TODAY);
    let v = vessel(&app, "하나");
    let ask = |m: &str, mut args: Value| {
        let first = call(&app, m, args.clone())["ask"][0]["key"].clone();
        args["sure"] = json!(true);
        assert!(call(&app, m, args)["id"].is_i64());
        first
    };
    assert_eq!(
        ask("vessel.save", json!({ "name": " 하나 " })),
        "ask.same_name"
    );
    assert_eq!(
        ask(
            "cert.save",
            json!({ "vessel": v, "kind": "class", "issued": "2024-06-15", "expires": "2029-09-16" })
        ),
        "ask.long_term"
    );
    assert_eq!(
        call(
            &app,
            "cert.save",
            json!({ "vessel": v, "kind": "class", "issued": "2024-06-15", "expires": "2029-09-15" })
        )["ask"],
        Value::Null
    );
    assert_eq!(
        ask(
            "cert.save",
            json!({ "vessel": v, "kind": "iopp", "issued": "2024-06-15", "expires": "2029-06-15", "extended": "2029-09-16" })
        ),
        "ask.extended_long"
    );
    call(
        &app,
        "port.save",
        json!({ "vessel": v, "port": "부산", "arrive": "2027-01-10", "depart": "2027-01-12" }),
    );
    assert_eq!(
        ask(
            "port.save",
            json!({ "vessel": v, "port": "울산", "arrive": "2027-01-12" })
        ),
        "ask.port_overlap"
    );
}

#[test]
fn mistakes_are_named_by_their_field() {
    let app = App::test_on(TODAY);
    let v = id(&call(
        &app,
        "vessel.save",
        json!({ "name": "하나", "imo": "IMO 9074729", "flag": "파나마" }),
    ));
    call(
        &app,
        "fleet.save",
        json!({ "name": "모두", "vessels": [v, 999] }),
    );
    let long = "가".repeat(2000);
    let cases = [
        (
            "vessel.save",
            json!({ "name": "  " }),
            "name",
            "bad.name_empty",
        ),
        (
            "vessel.save",
            json!({ "name": long }),
            "name",
            "bad.too_long",
        ),
        (
            "vessel.save",
            json!({ "name": "둘", "imo": "123" }),
            "imo",
            "bad.imo_shape",
        ),
        (
            "vessel.save",
            json!({ "name": "둘", "imo": "9074720" }),
            "imo",
            "bad.imo_check",
        ),
        (
            "vessel.save",
            json!({ "name": "둘", "imo": "9074729" }),
            "imo",
            "bad.imo_taken",
        ),
        (
            "vessel.save",
            json!({ "name": "둘", "gt": -5 }),
            "gt",
            "bad.gt",
        ),
        (
            "vessel.save",
            json!({ "name": "둘", "gt": 100_000_000 }),
            "gt",
            "bad.gt_big",
        ),
        (
            "vessel.save",
            json!({ "name": "둘", "built": "2027-13-01" }),
            "built",
            "bad.date",
        ),
        (
            "vessel.save",
            json!({ "name": "둘", "kind": "spaceship" }),
            "kind",
            "bad.choice",
        ),
        (
            "fleet.save",
            json!({ "name": "모두" }),
            "name",
            "bad.name_taken",
        ),
        (
            "cert.save",
            json!({ "kind": "class", "expires": "2029-06-15" }),
            "vessel",
            "bad.vessel_empty",
        ),
        (
            "cert.save",
            json!({ "vessel": v, "kind": "class" }),
            "expires",
            "bad.expires_empty",
        ),
        (
            "cert.save",
            json!({ "vessel": v, "kind": "class", "issued": "2029-06-15", "expires": "2029-06-15" }),
            "expires",
            "bad.expires_order",
        ),
        (
            "cert.save",
            json!({ "vessel": v, "kind": "class", "expires": "2029-06-15", "extended": "2029-06-15" }),
            "extended",
            "bad.extended_order",
        ),
        (
            "cert.save",
            json!({ "vessel": v, "kind": "other", "expires": "2029-06-15" }),
            "custom",
            "bad.name_empty",
        ),
        (
            "cert.save",
            json!({ "vessel": v, "kind": "class", "expires": "2029-06-15", "past": [{ "key": "annual:1", "done_on": "2027-01-01" }] }),
            "past",
            "bad.done_future",
        ),
        (
            "item.save",
            json!({ "vessel": v, "kind": "other", "name": "일" }),
            "due",
            "bad.due_empty",
        ),
        (
            "item.save",
            json!({ "vessel": v, "kind": "other", "due": "2027-01-01" }),
            "name",
            "bad.name_empty",
        ),
        (
            "item.save",
            json!({ "vessel": v, "kind": "other", "name": "일", "due": "2027-01-01", "opens": "2027-01-02" }),
            "due",
            "bad.due_order",
        ),
        (
            "item.save",
            json!({ "vessel": v, "kind": "other", "name": "일", "due": "2027-01-01", "repeat": 121 }),
            "repeat",
            "bad.repeat",
        ),
        (
            "item.save",
            json!({ "vessel": v, "kind": "bottom", "last_on": "2027-01-01" }),
            "last_on",
            "bad.done_future",
        ),
        (
            "port.save",
            json!({ "vessel": v, "arrive": "2027-01-01" }),
            "port",
            "bad.port_empty",
        ),
        (
            "port.save",
            json!({ "vessel": v, "port": "부산" }),
            "arrive",
            "bad.arrive_empty",
        ),
        (
            "port.save",
            json!({ "vessel": v, "port": "부산", "arrive": "2027-01-02", "depart": "2027-01-01" }),
            "depart",
            "bad.depart_order",
        ),
        (
            "booking.save",
            json!({ "vessel": v }),
            "items",
            "bad.items_empty",
        ),
        ("settings.save", json!({ "soon": 0 }), "soon", "bad.soon"),
        ("settings.save", json!({ "soon": 181 }), "soon", "bad.soon"),
        (
            "settings.save",
            json!({ "before": [1, 366] }),
            "before",
            "bad.before",
        ),
        (
            "settings.save",
            json!({ "before": [1, 2, 3, 4, 5, 6, 7, 8, 9] }),
            "before",
            "bad.before",
        ),
        ("settings.save", json!({ "at": "9:00" }), "at", "bad.time"),
        (
            "settings.save",
            json!({ "fleet": 77 }),
            "fleet",
            "bad.choice",
        ),
    ];
    let before = call(&app, "rev", json!({}));
    for (method, args, field, key) in cases {
        let out = call(&app, method, args.clone());
        assert_eq!(
            out["bad"][0],
            json!({ "field": field, "key": key }),
            "{method} {args}"
        );
    }
    assert_eq!(call(&app, "rev", json!({})), before);
    let moved = call(
        &app,
        "vessel.save",
        json!({ "id": v, "rev": 1, "flag": "라이베리아" }),
    );
    assert_eq!(
        (
            &moved["flag_changed"],
            &call(&app, "vessel", json!({ "id": v }))["vessel"]["imo"]
        ),
        (&json!(true), &json!("9074729"))
    );
    assert_eq!(call(&app, "shell", json!({}))["fleets"][0]["n"], 1);
}

#[test]
fn nonsense_is_answered_and_never_breaks_it() {
    let app = App::test_on(TODAY);
    call(&app, "sample.load", json!({}));
    let long = "x".repeat(300_000);
    let odd = [
        Value::Null,
        json!([]),
        json!("text"),
        json!(-1),
        json!({}),
        json!({ "id": -1, "rev": -1, "vessel": -1, "ids": [], "items": [], "rows": [], "files": [], "certs": [], "what": "vessel", "to": "x", "cert": -1, "job": -1 }),
        json!({ "id": "x", "rev": "y", "vessel": "z", "ids": "a", "items": "b", "rows": "c", "files": "d", "past": "e", "what": 5, "kind": 5, "name": 5, "cert": "x", "draft": "x", "before": "x" }),
        json!({ "id": 1, "rev": 1, "name": long, "note": long, "kind": long, "what": long, "to": long, "title": long, "recipient": long, "text": "", "lang": long }),
        json!({ "id": 9_223_372_036_854_775_807_i64, "rev": 1.5, "vessel": 1.5, "ids": [null, "x", -3, 1.5, 9_223_372_036_854_775_807_i64], "items": [null, {}, -1], "rows": [null, 1, "x", {}] }),
        json!({ "id": 1, "rev": 1, "vessel": 1, "kind": "class", "issued": "9999-99-99", "expires": "0000-00-00", "cycle": "-1", "extended": {}, "date": "2027-02-30", "item": 1, "arrive": [], "attend": 5, "time": "é9:00", "at": "한:글" }),
        json!({ "vessel": 1, "kind": "class", "issued": "1900-01-01", "expires": "2200-12-31", "sure": true, "name": "a", "port": "p", "arrive": "1900-01-01", "depart": "2200-12-31", "due": "2200-12-31", "last_on": "1900-01-01", "repeat": 120 }),
        json!({ "vessel": 1, "kind": [], "name": {}, "item": {}, "cert": [], "draft": [], "form": [], "reply": [], "rows": [[], { "type": "cert", "vessel": 1, "cert": [] }, { "type": "port", "vessel": 1, "port": [] }, { "type": "reply", "reply": [] }, { "type": "done", "vessel": 1, "survey": [] }] }),
        json!({ "id": null, "vessel": null, "items": [{ "id": 1, "took": true, "date": null, "cert": { "files": [{ "path": "../../etc/passwd", "name": "x" }] } }], "cert": { "files": [{}] }, "attach": true, "files": [{ "path": "/etc/passwd" }], "rows": [{ "type": "cert" }, { "type": "done", "vessel": 1 }, { "type": "reply" }, { "type": "port", "company": true }, { "type": "?", "vessel": 1 }] }),
    ];
    for method in METHODS
        .iter()
        .filter(|m| !["undo", "delete", "sample.clear"].contains(m))
    {
        for args in &odd {
            let run = std::panic::AssertUnwindSafe(|| app.call(method, args));
            let short: String = args.to_string().chars().take(200).collect();
            match std::panic::catch_unwind(run) {
                Ok(Ok(_)) => {}
                Ok(Err(Fault(_, key))) => assert!(
                    !key.is_empty() && key != "error.storage",
                    "{method} {short}: {key}"
                ),
                Err(_) => panic!("{method} {short}"),
            }
        }
    }
    for args in &odd {
        assert!(app.call("delete", args).is_err() || args["what"] == "vessel" || args["id"] == 1);
        assert!(app.call("undo", args).is_err() || args["id"] == 1);
        for tool in contract::list(false) {
            let name = tool["name"].as_str().unwrap();
            let props = &tool["inputSchema"]["properties"];
            let acts = props["action"]["enum"].as_array().cloned();
            for act in acts.unwrap_or(vec![Value::Null]) {
                // Only what the tool takes, so that it gets past the first look at the arguments.
                let mut some = json!({ "action": act });
                for (k, v) in args.as_object().into_iter().flatten() {
                    if props.get(k).is_some() {
                        some[k] = v.clone();
                    }
                }
                for args in [args, &some] {
                    let _ = tools::call(&app, name, args, None, true);
                    let _ = tools::card(&app, name, args, "ko");
                }
            }
        }
    }
    assert!(app.call("nothing", &json!({})).is_err());
    let shell = call(&app, "shell", json!({}));
    assert!(shell["total"].as_i64().unwrap() >= 8);
}

// ---------- the fleet and the settings ----------
#[test]
fn a_picked_fleet_narrows_every_list_but_the_company_stays() {
    let app = App::test_on(TODAY);
    call(&app, "sample.load", json!({}));
    let tankers = call(&app, "shell", json!({}))["fleets"][1]["id"].clone();
    call(&app, "fleet.pick", json!({ "id": tankers }));
    let (home, plan) = (
        call(&app, "home", json!({})),
        call(&app, "schedule", json!({})),
    );
    assert_eq!(
        (
            &home["total"],
            &home["counts"]["later"],
            &home["requested"],
            &home["ongoing"]
        ),
        (&json!(2), &json!(2), &json!(1), &json!(0))
    );
    assert!(home["company"].is_object());
    let names: Vec<&Value> = rows(&plan["rows"]).iter().map(|r| &r["id"]).collect();
    assert_eq!((names.len(), names[2]), (3, &json!("company")));
    assert_eq!(rows(&call(&app, "vessels", json!({}))["rows"]).len(), 2);
    assert!(
        rows(&call(&app, "certs", json!({}))["rows"])
            .iter()
            .all(|c| !c["vessel"].is_null())
    );
    let shell = call(&app, "shell", json!({}));
    assert_eq!(
        (
            &shell["total"],
            rows(&shell["vessels"]).len(),
            &shell["fleet"]
        ),
        (&json!(8), 8, &tankers)
    );
    call(&app, "delete", json!({ "what": "fleet", "ids": [tankers] }));
    assert_eq!(
        (
            &call(&app, "shell", json!({}))["fleet"],
            &call(&app, "home", json!({}))["total"]
        ),
        (&Value::Null, &json!(8))
    );
    assert_eq!(
        app.call("fleet.pick", &json!({ "id": 99 })),
        Err(user("error.gone"))
    );
}

#[test]
fn settings_change_what_soon_means() {
    let app = App::test_on(TODAY);
    let v = vessel(&app, "하나");
    cert(&app, v, "sanitation", "2026-08-15", "2027-02-10");
    let state = || call(&app, "vessel", json!({ "id": v }))["state"].clone();
    assert_eq!(state(), "later");
    assert_eq!(
        call(
            &app,
            "settings.save",
            json!({ "soon": 45, "before": [7, 30, 7], "company": " 우리 해운 ", "id": null, "sure": false })
        )["ok"],
        true
    );
    assert_eq!(state(), "soon");
    let s = call(&app, "settings", json!({}));
    assert_eq!(
        (&s["before"], &s["company"], &s["opens"], &s["at"]),
        (
            &json!([30, 7]),
            &json!("우리 해운"),
            &json!(true),
            &json!("09:00")
        )
    );
    let one = call(&app, "vessel", json!({ "id": "company" }));
    assert_eq!(
        (&one["vessel"]["id"], &one["vessel"]["name"], &one["state"]),
        (&json!("company"), &json!("우리 해운"), &json!("none"))
    );
}

// ---------- notices ----------
#[test]
fn it_tells_once_a_day_and_never_twice() {
    let app = App::test_on(TODAY);
    app.set_now("2026-12-30T08:59:00");
    let v = vessel(&app, "하나");
    cert(&app, v, "sanitation", "2026-07-20", "2027-01-19");
    assert_eq!(notices::daily(&app).unwrap(), None);
    app.set_now("2026-12-30T09:00:00");
    // Twenty days left: only the thirty day one.
    let (key, vars) = notices::daily(&app).unwrap().unwrap();
    assert_eq!(
        (&*key, &vars["vessel"], &vars["item"], &vars["n"]),
        (
            "notify.days",
            &json!("하나"),
            &json!("선박위생 갱신"),
            &json!(20)
        )
    );
    assert_eq!(notices::daily(&app).unwrap(), None);
    cert(&app, v, "ispp", "2021-12-28", "2026-12-28");
    cert(&app, v, "bunker", "2026-02-20", "2027-02-20");
    assert_eq!(notices::daily(&app).unwrap(), None);
    app.set_now("2026-12-29T12:00:00");
    assert_eq!(notices::daily(&app).unwrap(), None);
    // The app was off for days: what piled up comes as one.
    app.set_now("2027-01-13T23:00:00");
    let (key, vars) = notices::daily(&app).unwrap().unwrap();
    assert_eq!((&*key, &vars["n"]), ("notify.many", &json!(3)));
    let list = call(&app, "notices", json!({}));
    let got: Vec<(&str, i64)> = rows(&list["rows"])
        .iter()
        .map(|n| (n["why"].as_str().unwrap(), n["n"].as_i64().unwrap_or(0)))
        .collect();
    assert_eq!(got.len(), 4);
    assert!(
        got.contains(&("days", 6)) && got.contains(&("overdue", 0)) && got.contains(&("days", 38))
    );
    app.set_now("2027-01-14T10:00:00");
    assert_eq!(notices::daily(&app).unwrap(), None);
    assert_eq!(call(&app, "shell", json!({}))["unread"], 4);
    call(&app, "notices.read", json!({}));
    assert_eq!(call(&app, "shell", json!({}))["unread"], 0);
}

#[test]
fn a_new_due_day_is_told_again_and_a_booked_one_is_not() {
    let app = App::test_on(TODAY);
    let v = vessel(&app, "하나");
    let c = cert(&app, v, "sanitation", "2026-07-20", "2027-01-19");
    assert!(notices::daily(&app).unwrap().is_some());
    call(
        &app,
        "cert.save",
        json!({ "id": c, "rev": 1, "expires": "2027-01-20" }),
    );
    app.set_now("2026-12-31T10:00:00");
    assert_eq!(notices::daily(&app).unwrap().unwrap().1["n"], 20);
    let k = id(&call(
        &app,
        "booking.save",
        json!({ "vessel": v, "items": [item(&app, c, "renewal")["id"]], "attend": "2027-01-16" }),
    ));
    app.set_now("2027-01-14T10:00:00");
    assert_eq!(notices::daily(&app).unwrap(), None);
    app.set_now("2027-01-15T10:00:00");
    assert_eq!(notices::daily(&app).unwrap().unwrap().0, "notify.attend");
    app.set_now("2027-01-17T10:00:00");
    assert_eq!(notices::daily(&app).unwrap().unwrap().0, "notify.passed");
    // Late is told even when it is booked.
    app.set_now("2027-01-21T10:00:00");
    assert_eq!(notices::daily(&app).unwrap().unwrap().0, "notify.overdue");
    let shown = rows(&call(&app, "notices", json!({}))["rows"]).len();
    call(&app, "delete", json!({ "what": "booking", "ids": [k] }));
    assert_eq!(
        rows(&call(&app, "notices", json!({}))["rows"]).len(),
        shown - 2
    );
}

#[test]
fn a_window_that_opens_and_a_port_that_fits_are_told() {
    let app = App::test_on(TODAY);
    let v = vessel(&app, "하나");
    // Open already when they were written down: no news.
    let (a, b) = (
        cert(&app, v, "class", "2023-01-20", "2028-01-20"),
        cert(&app, v, "load_line", "2023-01-20", "2028-01-20"),
    );
    let line = cert(&app, v, "iopp", "2023-04-02", "2028-04-02");
    call(&app, "settings.save", json!({ "days": false }));
    assert_eq!(notices::daily(&app).unwrap(), None);
    call(
        &app,
        "port.save",
        json!({ "vessel": v, "port": "싱가포르", "arrive": "2027-01-20" }),
    );
    app.set_now("2026-12-31T10:00:00");
    let (key, vars) = notices::daily(&app).unwrap().unwrap();
    assert_eq!(
        (&*key, &vars["port"], &vars["n"]),
        ("notify.group", &json!("싱가포르"), &json!(3))
    );
    app.set_now("2027-01-02T10:00:00");
    let (key, vars) = notices::daily(&app).unwrap().unwrap();
    assert_eq!(
        (&*key, &vars["item"]),
        ("notify.opens", &json!("기름오염방지 (IOPP) 4차 연차 검사"))
    );
    assert!(a < b && b < line);
    // Off, or another fleet: nothing.
    let other = id(&call(&app, "fleet.save", json!({ "name": "빈 묶음" })));
    call(
        &app,
        "settings.save",
        json!({ "days": true, "fleet": other }),
    );
    app.set_now("2027-01-22T10:00:00");
    assert_eq!(notices::daily(&app).unwrap(), None);
    call(
        &app,
        "settings.save",
        json!({ "fleet": null, "notify": false }),
    );
    app.set_now("2027-01-23T10:00:00");
    assert_eq!(notices::daily(&app).unwrap(), None);
}

#[test]
fn the_sample_only_rings_the_bell() {
    let app = App::test_on(TODAY);
    call(&app, "sample.load", json!({}));
    let bell = call(&app, "notices", json!({}));
    let why: Vec<&Value> = rows(&bell["rows"]).iter().map(|n| &n["why"]).collect();
    assert_eq!(why, ["overdue", "days", "group", "group", "opens"]);
    assert_eq!(
        (&bell["rows"][2]["port"], &bell["rows"][2]["n"]),
        (&json!("싱가포르"), &json!(3))
    );
    app.set_now("2027-01-05T10:00:00");
    assert_eq!(notices::daily(&app).unwrap(), None);
    assert!(rows(&call(&app, "notices", json!({}))["rows"]).len() > 5);
}

#[test]
fn the_app_wakes_it_and_changes_its_language() {
    let app = App::test_on(TODAY);
    let v = vessel(&app, "하나");
    let c = cert(&app, v, "sanitation", "2026-07-20", "2027-01-19");
    app.handle("tick", &json!({})).unwrap();
    app.handle("tick", &json!({})).unwrap();
    assert_eq!(rows(&call(&app, "notices", json!({}))["rows"]).len(), 1);
    app.handle("lang_changed", &json!({ "lang": "xx" }))
        .unwrap();
    assert!(item(&app, c, "renewal")["name"].is_string());
    assert!(app.handle("nothing", &json!({})).is_err());
}

// ---------- files and what goes out ----------
#[test]
fn files_go_with_their_certificate_and_come_back() {
    let app = App::test_on(TODAY);
    let v = vessel(&app, "하나");
    let c = cert(&app, v, "class", "2024-04-02", "2029-06-15");
    let put = call(
        &app,
        "files.put",
        json!({ "name": "증서.txt", "data": "7ZWY64KY" }),
    );
    let add = || app.call("files.add", &json!({ "cert": c, "files": [put] }));
    let f = add().unwrap()["files"][0].clone();
    assert_eq!(
        (&f["name"], &f["size"], &f["image"]),
        (&json!("증서.txt"), &json!(6), &json!(false))
    );
    let out = call(&app, "files.save", json!({ "id": f["id"] }));
    assert!(out["file"].as_str().unwrap().starts_with("tmp/"));
    let gone = call(&app, "delete", json!({ "what": "vessel", "ids": [v] }));
    assert_eq!(
        app.call("files.save", &json!({ "id": f["id"] })),
        Err(user("error.gone"))
    );
    call(&app, "undo", json!({ "id": gone["undo"] }));
    call(&app, "files.save", json!({ "id": f["id"] }));
    let made = call(
        &app,
        "bundle.make",
        json!({ "ids": [c, 99], "to": "flag", "recipient": "기국", "title": "묶음" }),
    );
    assert_eq!(made["missing"], 0);
    assert_eq!(
        call(&app, "bundle.recall", json!({ "to": "flag" })),
        json!({ "certs": [c], "recipient": "기국", "title": "묶음" })
    );
    assert_eq!(
        call(&app, "bundle.recall", json!({ "to": "port" }))["certs"],
        json!([])
    );
    assert!(call(&app, "csv.make", json!({ "ids": [c] }))["file"].is_string());
    for _ in 1..20 {
        add().unwrap();
    }
    assert_eq!(add(), Err(user("bad.file_many")));
    assert_eq!(
        app.call(
            "files.add",
            &json!({ "cert": c, "files": [{ "path": "test.sqlite", "name": "x" }] })
        ),
        Err(user("error.file"))
    );
    // At the next start only the files still named stay.
    let first = call(&app, "files.delete", json!({ "id": f["id"] }));
    let e = app.env();
    let host = json!({ "data_dir": e.db.parent().unwrap(), "db_path": e.db, "lang": "ko", "dir": env!("CARGO_MANIFEST_DIR"), "config": {} });
    let on = app.handle("activate", &json!({ "host": host })).unwrap();
    assert_eq!(
        (
            &on["tick"],
            rows(&on["methods"]).len(),
            rows(&on["tools"]).len()
        ),
        (&json!(true), 49, 21)
    );
    assert_eq!(
        app.call("undo", &json!({ "id": first["undo"] })),
        Err(user("error.undo_gone"))
    );
    assert_eq!(
        std::fs::read_dir(e.db.parent().unwrap().join("files"))
            .unwrap()
            .count(),
        19
    );
}

#[test]
fn what_was_read_is_saved_whole_or_not_at_all() {
    let app = App::test_on(TODAY);
    let paper = |kind: &str, number: &str| json!({ "type": "cert", "new_vessel": "새 배", "vessel": null, "cert": { "kind": kind, "number": number, "issued": "2024-04-02", "expires": "2029-06-15" } });
    let port = json!({ "type": "port", "new_vessel": "새 배", "port": { "port": "부산", "arrive": "2027-02-01", "depart": null } });
    let done = json!({ "type": "done", "new_vessel": "새 배", "item": null, "done_on": "2026-06-01", "survey": { "kind": "annual", "cert": "class", "nth": null } });
    let bad = call(
        &app,
        "read.save",
        json!({ "rows": [paper("class", "A"), { "type": "port", "new_vessel": "새 배", "port": { "port": "" } }], "files": [], "attach": false }),
    );
    assert_eq!(bad["bad"], json!([{ "row": 1, "key": "bad.port_empty" }]));
    assert_eq!(call(&app, "shell", json!({}))["total"], 0);
    let put = call(
        &app,
        "files.put",
        json!({ "name": "a.txt", "data": "aGk=" }),
    );
    let saved = call(
        &app,
        "read.save",
        json!({ "rows": [done, paper("class", "A"), paper("iopp", "B"), port], "files": [put], "attach": true }),
    );
    assert_eq!(saved["n"], 4);
    let shell = call(&app, "shell", json!({}));
    assert_eq!(shell["total"], 1);
    let one = call(&app, "vessel", json!({ "id": shell["vessels"][0]["id"] }));
    assert_eq!(
        (
            rows(&one["certs"]).len(),
            rows(&one["ports"]).len(),
            &one["certs"][0]["files"]
        ),
        (2, 1, &json!(1))
    );
    assert_eq!(one["done"][0]["done_on"], "2026-06-01");
    let ship =
        json!({ "imo": null, "kind": "container", "class": "B Class", "flag": null, "gt": 54120 });
    let call_at = json!({ "type": "port", "new_vessel": "아홉", "ship": ship, "port": { "port": "부산", "arrive": "2027-03-01", "depart": "2027-03-03" } });
    call(&app, "read.save", json!({ "rows": [call_at] }));
    let list = call(&app, "vessels", json!({}));
    let nine = rows(&list["rows"]).iter().find(|v| v["name"] == "아홉");
    let nine = call(&app, "vessel", json!({ "id": nine.unwrap()["id"] }))["vessel"].clone();
    assert_eq!(
        (&nine["kind"], &nine["class"], &nine["gt"]),
        (&json!("container"), &json!("B Class"), &json!(54120))
    );
    // The answer of an office changes the booking it is about.
    let v = id(&shell["vessels"][0]);
    let k = id(&book(&app, v, &[&one["items"][0]]));
    let reply = json!({ "type": "reply", "reply": { "booking": k, "office": null, "attend": "2027-02-03", "attend_end": null, "time": "09:30", "status": "ongoing" } });
    call(&app, "read.save", json!({ "rows": [reply] }));
    let got = call(&app, "booking", json!({ "id": k }));
    assert_eq!(
        (&got["attend"], &got["time"], &got["status"], &got["office"]),
        (
            &json!("2027-02-03"),
            &json!("09:30"),
            &json!("ongoing"),
            &json!("부산 지부")
        )
    );
}

#[test]
fn a_letter_is_written_without_the_model_too() {
    let app = App::test_on(TODAY);
    call(&app, "sample.load", json!({}));
    let k = call(&app, "home", json!({}))["bookings"][0].clone();
    let mut draft = k.clone();
    draft["items"] = json!([k["items"][0]["id"]]);
    let letter = call(
        &app,
        "letter.write",
        json!({ "draft": draft, "lang": "ko" }),
    );
    assert_eq!(letter["by"], "rules");
    assert!(!letter["body"].as_str().unwrap().is_empty());
    assert!(rows(&call(&app, "prep.write", json!({ "draft": draft }))["lines"]).len() > 2);
    let third = rows(&call(&app, "vessels", json!({}))["rows"])[2]["id"].clone();
    let plan = call(&app, "plan", json!({ "vessel": third }));
    let said = call(&app, "plan.advise", json!({ "vessel": third }));
    assert_eq!(
        (&said["port"], &said["by"]),
        (&plan["pick"], &json!("rules"))
    );
    let all: Vec<&Value> = rows(&plan["groups"])
        .iter()
        .flat_map(|g| rows(&g["items"]))
        .collect();
    book(&app, third.as_i64().unwrap(), &all);
    let rest = call(&app, "plan", json!({ "vessel": third }));
    let said = call(&app, "plan.advise", json!({ "vessel": third }));
    assert!(!rows(&rest["ports"]).is_empty());
    assert_eq!((&rest["pick"], &said["port"]), (&Value::Null, &Value::Null));
}

// ---------- assistants ----------
fn tool(app: &Arc<App>, name: &str, args: Value) -> Result<Value, String> {
    tools::call(app, &format!("class_surveys_{name}"), &args, None, false)
        .map(|v| v["result"].clone())
        .map_err(|e| e.1)
}

fn card(app: &Arc<App>, name: &str, args: &Value) -> Value {
    tools::card(app, &format!("class_surveys_{name}"), args, "ko").unwrap()
}

/// The same call with the stamp of the card the person allowed.
fn allowed(app: &Arc<App>, name: &str, args: &Value, card: &Value) -> Result<Value, String> {
    tools::call(
        app,
        &format!("class_surveys_{name}"),
        args,
        Some(&card["stamp"]),
        false,
    )
    .map(|v| v["result"].clone())
    .map_err(|e| e.1)
}

#[test]
fn every_method_has_a_tool_or_a_reason() {
    let told = contract::all();
    let covered: Vec<&str> = rows(&told["tools"])
        .iter()
        .flat_map(|t| rows(&t["covers"]))
        .filter_map(Value::as_str)
        .collect();
    let left = told["left_out"].as_object().unwrap();
    for m in crate::app::METHODS {
        assert!(covered.contains(&m) != left.contains_key(m), "{m}");
    }
    let all = covered
        .iter()
        .copied()
        .chain(left.keys().map(String::as_str));
    for m in all.chain(rows(&told["asks"]).iter().filter_map(Value::as_str)) {
        assert!(crate::app::METHODS.contains(&m), "{m}");
    }
    assert_eq!(
        told["asks"],
        json!(["delete", "files.delete", "sample.clear"])
    );
}

#[test]
fn every_table_says_which_tools_reach_it() {
    let app = App::test_on(TODAY);
    let c = app.db().unwrap();
    let mut tables = crate::db::all(
        &c,
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE '\\_%' ESCAPE '\\'",
        [],
        |r| r.get::<_, String>(0),
    )
    .unwrap();
    let told = contract::all();
    let mut said: Vec<String> = told["data"].as_object().unwrap().keys().cloned().collect();
    tables.sort();
    said.sort();
    assert_eq!(said, tables);
    for (table, of) in told["data"].as_object().unwrap() {
        for (side, reads) in [("reads", true), ("changes", false)] {
            for name in rows(&of[side]) {
                let tool = rows(&told["tools"]).iter().find(|t| t["name"] == *name);
                let hint = &tool.unwrap_or_else(|| panic!("{table}: {name}"))["annotations"]["readOnlyHint"];
                assert_eq!(hint, &json!(reads), "{table}: {name}");
            }
        }
    }
}

#[test]
fn outside_the_app_nothing_that_needs_a_card_is_offered() {
    let (inside, outside) = (contract::list(false), contract::list(true));
    let asks: usize = inside
        .iter()
        .map(|t| t["ask"].as_array().map_or(0, Vec::len))
        .sum();
    assert_eq!(asks, 9);
    for t in &outside {
        assert!(t["ask"].is_null() && t["covers"].is_null(), "{}", t["name"]);
        let offered = t["inputSchema"]["properties"]["action"]["enum"].to_string();
        for act in ["delete", "delete_files", "replace_letter", "clear"] {
            assert!(
                !offered.contains(&format!("\"{act}\"")),
                "{} {act}",
                t["name"]
            );
        }
    }
    let app = App::test_on(TODAY);
    let v = vessel(&app, "하나");
    let args = json!({ "action": "delete", "ids": [v] });
    let shown = card(&app, "edit_vessel", &args);
    assert!(
        tools::call(
            &app,
            "class_surveys_edit_vessel",
            &args,
            Some(&shown["stamp"]),
            true
        )
        .is_err()
    );
    assert_eq!(call(&app, "shell", json!({}))["total"], 1);
}

#[test]
fn a_card_holds_only_for_what_it_showed() {
    let app = App::test_on(TODAY);
    let v = vessel(&app, "하나");
    let c = cert(&app, v, "class", "2024-04-02", "2029-06-15");
    book(&app, v, &[&item(&app, c, "annual:3")]);
    let args = json!({ "action": "delete", "ids": [v, v] });
    assert!(
        tool(&app, "edit_vessel", args.clone())
            .unwrap_err()
            .contains("approval")
    );
    let shown = card(&app, "edit_vessel", &args);
    let text = shown["rows"].to_string();
    assert_eq!(shown["title"], "배 지우기");
    assert!(
        text.contains("하나") && text.contains("증서 1") && text.contains("하나 2027-01-10"),
        "{text}"
    );
    cert(&app, v, "iopp", "2024-04-02", "2029-06-15");
    assert!(
        allowed(&app, "edit_vessel", &args, &shown)
            .unwrap_err()
            .contains("nothing was done")
    );
    // Nor for the same ids of another kind.
    let shown = card(&app, "edit_vessel", &args);
    assert!(allowed(&app, "edit_cert", &args, &shown).is_err());
    allowed(&app, "edit_vessel", &args, &shown).unwrap();
    assert_eq!(call(&app, "shell", json!({}))["total"], 0);
}

#[test]
fn a_tool_refuses_what_it_does_not_take() {
    let app = App::test_on(TODAY);
    let v = vessel(&app, "하나");
    let c = cert(&app, v, "class", "2024-04-02", "2029-06-15");
    let k = id(&book(&app, v, &[&item(&app, c, "annual:3")]));
    let before = call(&app, "rev", json!({}));
    let add = |row: Value| json!({ "action": "add", "rows": [row] });
    for (name, args, why) in [
        ("overview", json!({ "vessel": v }), "takes no `vessel`"),
        ("items", json!({ "state": "late" }), "overdue, soon"),
        ("items", json!({ "from": "x" }), "YYYY-MM-DD"),
        ("items", json!({ "fleet": 99 }), "class_surveys_fleets"),
        ("items", json!({ "offset": -1 }), "0 or more"),
        ("vessels", json!({ "id": "하나" }), "`company`"),
        ("certs", json!({ "id": "1" }), "integer"),
        ("plan", json!({}), "needs `vessel`"),
        ("edit_vessel", json!({}), "add, update, delete"),
        (
            "edit_vessel",
            json!({ "action": "complete" }),
            "add, update, delete",
        ),
        ("edit_vessel", json!({ "action": "add" }), "needs `rows`"),
        (
            "edit_vessel",
            json!({ "action": "add", "rows": [] }),
            "1 to 100",
        ),
        (
            "edit_vessel",
            json!({ "action": "add", "rows": vec![json!({ "name": "x" }); 101] }),
            "1 to 100",
        ),
        (
            "edit_vessel",
            add(json!({ "id": v, "name": "둘" })),
            "takes no `id`",
        ),
        (
            "edit_vessel",
            add(json!({ "name": "둘", "kind": "boat" })),
            "bulk",
        ),
        (
            "edit_vessel",
            json!({ "action": "update", "changes": [{ "id": v, "note": "x" }] }),
            "needs `rev`",
        ),
        (
            "edit_port",
            add(
                json!({ "vessel": v, "port": "부산", "arrive": "2027-01-10", "issued": "2027-01-10" }),
            ),
            "takes no `issued`",
        ),
        (
            "edit_item",
            json!({ "action": "complete", "date": TODAY }),
            "needs `item`",
        ),
        // Writing over a letter has its own card.
        (
            "edit_booking",
            json!({ "action": "update", "changes": [{ "id": k, "rev": 1, "body": "x" }] }),
            "takes no `body`",
        ),
        (
            "edit_booking",
            json!({ "action": "set_status", "booking": k, "status": "done" }),
            "requested, ongoing",
        ),
        (
            "edit_booking",
            json!({ "action": "complete", "booking": k, "items": [{ "id": 999, "date": TODAY }] }),
            "not in this booking",
        ),
        (
            "edit_settings",
            json!({ "action": "update", "set": { "sooner": 3 } }),
            "takes no `sooner`",
        ),
        (
            "export",
            json!({ "action": "csv", "certs": [c, 999] }),
            "no certificate 999",
        ),
        (
            "export",
            json!({ "action": "csv", "certs": [c], "to": "port" }),
            "takes no `to`",
        ),
        (
            "sample",
            json!({ "action": "load", "certs": [c] }),
            "takes no `certs`",
        ),
        ("look", json!({ "what": "overview" }), "unknown tool"),
    ] {
        let no = tool(&app, name, args.clone()).unwrap_err();
        assert!(no.contains(why), "{name} {args}: {no}");
    }
    assert_eq!(call(&app, "rev", json!({})), before);
}

#[test]
fn an_assistant_saves_all_or_nothing() {
    let app = App::test_on(TODAY);
    let ship = json!({ "name": "하나", "kind": "bulk" });
    let made = tool(
        &app,
        "edit_vessel",
        json!({ "action": "add", "rows": [ship] }),
    )
    .unwrap();
    assert_eq!(made["undo"], Value::Null);
    let v = &made["saved"][0]["id"];
    let paper = json!({ "vessel_name": "하나", "kind": "class", "number": "A-1", "issued": "2024-04-02", "expires": "2029-06-15" });
    let add = |rows: Value| json!({ "action": "add", "rows": rows });
    let wrong = tool(
        &app,
        "edit_cert",
        add(json!([paper, { "vessel_name": "둘", "kind": "class", "expires": "2029-06-15" }, { "vessel_name": "하나", "kind": "class" }, { "vessel": null, "kind": "doc", "expires": "2029-06-15" }])),
    )
    .unwrap_err();
    for why in [
        "rows[1]",
        "class_surveys_edit_vessel",
        "rows[2]",
        "bad.expires_empty",
        "rows[3]",
        "bad.vessel_empty",
    ] {
        assert!(wrong.contains(why), "{why}: {wrong}");
    }
    assert!(rows(&call(&app, "certs", json!({}))["rows"]).is_empty());
    let out = tool(
        &app,
        "edit_cert",
        add(json!([paper, { "vessel": "company", "kind": "doc", "expires": "2029-06-15" }])),
    )
    .unwrap();
    assert_eq!(
        (
            rows(&out["saved"]).len(),
            &out["saved"][0]["past"][0]["key"]
        ),
        (2, &json!("annual:1"))
    );
    // The same paper once more.
    let again = tool(&app, "edit_cert", add(json!([paper]))).unwrap();
    assert_eq!(
        (&again["saved"][0]["same"], &again["saved"][0]["id"]),
        (&json!(true), &out["saved"][0]["id"])
    );
    let change =
        |rev: i64| json!({ "action": "update", "changes": [{ "id": v, "rev": rev, "note": "x" }] });
    let stale = tool(&app, "edit_vessel", change(9)).unwrap_err();
    assert!(stale.contains("rev") && stale.contains("하나"), "{stale}");
    tool(&app, "edit_vessel", change(1)).unwrap();
    let kept = &tool(&app, "vessels", json!({ "id": v })).unwrap()["vessel"];
    assert_eq!(
        (&kept["note"], &kept["kind"]),
        (&json!("x"), &json!("bulk"))
    );
    assert!(
        tool(&app, "edit_vessel", add(json!([ship])))
            .unwrap_err()
            .contains("ask.same_name")
    );
    tool(
        &app,
        "edit_vessel",
        json!({ "action": "add", "rows": [ship], "sure": true }),
    )
    .unwrap();
}

#[test]
fn an_assistant_reads_what_the_screen_shows() {
    let app = App::test_on(TODAY);
    call(&app, "sample.load", json!({}));
    let over = tool(&app, "overview", json!({})).unwrap();
    assert_eq!(
        (&over["counts"]["due"], &over["today"]),
        (&json!(2), &json!(TODAY))
    );
    let late = tool(&app, "items", json!({ "state": "overdue" })).unwrap();
    assert_eq!(
        (&late["total"], &late["rows"][0]["left"]),
        (&json!(1), &json!(-12))
    );
    for name in [
        "vessels", "fleets", "certs", "items", "bookings", "ports", "notices",
    ] {
        let got = tool(&app, name, json!({})).unwrap();
        assert!(
            !rows(&got["rows"]).is_empty() && got["rev"].is_i64(),
            "{name}"
        );
    }
    for name in ["certs", "items", "bookings"] {
        let id = tool(&app, name, json!({})).unwrap()["rows"][0]["id"].clone();
        tool(&app, name, json!({ "id": id })).unwrap();
        assert!(
            tool(&app, name, json!({ "id": 999 }))
                .unwrap_err()
                .contains("error.gone")
        );
    }
    let page = tool(&app, "vessels", json!({ "offset": 6 })).unwrap();
    assert_eq!((rows(&page["rows"]).len(), &page["left"]), (2, &json!(0)));
    let fleet = over["fleets"][1]["id"].clone();
    assert_eq!(
        tool(&app, "vessels", json!({ "fleet": fleet })).unwrap()["total"],
        2
    );
    let soon = tool(
        &app,
        "items",
        json!({ "from": "2027-01-01", "to": "2027-01-31" }),
    )
    .unwrap();
    assert_eq!(soon["total"], 1);
    let v = &page["rows"][0]["id"];
    for id in [v, &json!("company")] {
        tool(&app, "vessels", json!({ "id": id })).unwrap();
        tool(&app, "plan", json!({ "vessel": id })).unwrap();
    }
    let off = json!({ "action": "update", "set": { "overdue": false } });
    tool(&app, "edit_settings", off).unwrap();
    let set = tool(&app, "settings", json!({})).unwrap();
    assert_eq!(
        (&set["soon"], &set["overdue"], &set["opens"]),
        (&json!(30), &json!(false), &json!(true))
    );
}

#[test]
fn an_assistant_changes_fleets_ports_and_items() {
    let app = App::test_on(TODAY);
    let v = vessel(&app, "하나");
    let saved = |out: Value| out["saved"][0]["id"].clone();
    let f = saved(
        tool(
            &app,
            "edit_fleet",
            json!({ "action": "add", "rows": [{ "name": "벌크", "vessels": [v] }] }),
        )
        .unwrap(),
    );
    tool(&app, "edit_fleet", json!({ "action": "pick", "fleet": f })).unwrap();
    assert_eq!(tool(&app, "fleets", json!({})).unwrap()["picked"], f);
    assert!(tool(&app, "edit_fleet", json!({ "action": "pick", "fleet": 99 })).is_err());
    tool(&app, "edit_fleet", json!({ "action": "pick" })).unwrap();
    assert_eq!(call(&app, "shell", json!({}))["fleet"], Value::Null);
    let gone = json!({ "action": "delete", "ids": [f] });
    let shown = card(&app, "edit_fleet", &gone);
    allowed(&app, "edit_fleet", &gone, &shown).unwrap();

    let p = saved(tool(&app, "edit_port", json!({ "action": "add", "rows": [{ "vessel": v, "port": "부산", "arrive": "2027-02-01" }] })).unwrap());
    let port = |app: &Arc<App>| tool(app, "ports", json!({})).unwrap()["rows"][0].clone();
    assert_eq!(
        (&port(&app)["id"], &port(&app)["vessel_name"]),
        (&p, &json!("하나"))
    );
    tool(&app, "edit_port", json!({ "action": "update", "changes": [{ "id": p, "rev": port(&app)["rev"], "depart": "2027-02-03" }] })).unwrap();
    assert_eq!(
        (&port(&app)["port"], &port(&app)["depart"]),
        (&json!("부산"), &json!("2027-02-03"))
    );

    // Dates set by hand go back to what the certificate gives.
    let c = cert(&app, v, "iopp", "2024-06-15", "2029-06-15");
    let i = item(&app, c, "intermediate");
    let (id, due) = (&i["id"], &i["due"]);
    let read = |k: &str| tool(&app, "items", json!({ "id": id })).unwrap()["item"][k].clone();
    let gap = (read("gap_from"), read("gap_to"));
    assert!(gap.0.is_string() && gap.1.is_string());
    tool(&app, "edit_item", json!({ "action": "update", "changes": [{ "id": id, "rev": read("rev"), "due": "2027-09-01" }] })).unwrap();
    assert_eq!(
        (
            read("manual"),
            read("due"),
            (read("gap_from"), read("gap_to"))
        ),
        (json!(true), json!("2027-09-01"), gap)
    );
    let back = tool(&app, "edit_item", json!({ "action": "reset", "item": id })).unwrap();
    assert_eq!(
        (&back["item"]["due"], &back["item"]["manual"]),
        (due, &Value::Null)
    );
    let own = saved(tool(&app, "edit_item", json!({ "action": "add", "rows": [{ "vessel_name": "하나", "kind": "bottom", "last_on": "2025-01-10" }] })).unwrap());
    let gone = json!({ "action": "delete", "ids": [own] });
    let shown = card(&app, "edit_item", &gone);
    allowed(&app, "edit_item", &gone, &shown).unwrap();
}

#[test]
fn an_assistant_deletes_a_file_only_with_a_card() {
    let app = App::test_on(TODAY);
    let v = vessel(&app, "하나");
    let c = cert(&app, v, "class", "2024-04-02", "2029-06-15");
    let put = call(
        &app,
        "files.put",
        json!({ "name": "증서.pdf", "data": "JVBERi0=" }),
    );
    call(&app, "files.add", json!({ "cert": c, "files": [put] }));
    let file = tool(&app, "certs", json!({ "id": c })).unwrap()["files"][0]["id"].clone();
    let out = tools::call(
        &app,
        "class_surveys_export",
        &json!({ "action": "file", "file": file }),
        None,
        false,
    )
    .unwrap();
    assert!(out["files"][0].as_str().unwrap().ends_with("증서.pdf"));
    let args = json!({ "action": "delete_files", "files": [file] });
    assert!(
        tool(&app, "edit_cert", args.clone())
            .unwrap_err()
            .contains("approval")
    );
    let shown = card(&app, "edit_cert", &args);
    assert!(
        shown["rows"][0]["value"]
            .as_str()
            .unwrap()
            .contains("증서.pdf (하나"),
        "{shown}"
    );
    allowed(&app, "edit_cert", &args, &shown).unwrap();
    assert!(rows(&call(&app, "cert", json!({ "id": c }))["files"]).is_empty());
    assert!(tools::card(&app, "class_surveys_edit_cert", &args, "ko").is_err());
}

#[test]
fn an_assistant_works_on_bookings_but_leaves_a_persons_letter() {
    let app = App::test_on("2027-07-20");
    let v = vessel(&app, "하나");
    let c = cert(&app, v, "class", "2024-06-15", "2029-06-15");
    let k = id(&book(&app, v, &[&item(&app, c, "annual:3")]));
    let letter = |more: Value| {
        let mut args = json!({ "action": "write_letter", "booking": k });
        for (k, v) in more.as_object().unwrap() {
            args[k] = v.clone();
        }
        tool(&app, "edit_booking", args)
    };
    letter(json!({ "subject": "S", "body": "B" })).unwrap();
    letter(json!({ "lang": "ko" })).unwrap();
    assert!(
        call(&app, "booking", json!({ "id": k }))["body"]
            .as_str()
            .unwrap()
            .contains("하나")
    );
    call(
        &app,
        "booking.save",
        json!({ "id": k, "rev": rev(&app, "booking", k), "body": "내 글", "letter_edited": true }),
    );
    assert!(letter(json!({})).unwrap_err().contains("edited"));
    let new = json!({ "action": "replace_letter", "booking": k, "subject": "새", "body": "새 글" });
    let shown = card(&app, "edit_booking", &new);
    assert!(shown["rows"].to_string().contains("내 글"));
    allowed(&app, "edit_booking", &new, &shown).unwrap();
    assert_eq!(call(&app, "booking", json!({ "id": k }))["body"], "새 글");
    for lines in [["하나", "둘"], ["둘", "셋"]] {
        tool(
            &app,
            "edit_booking",
            json!({ "action": "write_prep", "booking": k, "lines": lines }),
        )
        .unwrap();
    }
    let prep = |app: &Arc<App>| call(app, "booking", json!({ "id": k }))["prep"].clone();
    assert_eq!(rows(&prep(&app)).len(), 3);
    let ticked = json!([{ "text": "하나", "done": true }, { "text": "셋" }]);
    tool(&app, "edit_booking", json!({ "action": "update", "changes": [{ "id": k, "rev": rev(&app, "booking", k), "prep": ticked }] })).unwrap();
    assert_eq!(
        prep(&app),
        json!([{ "text": "하나", "done": true }, { "text": "셋", "done": false }])
    );
    let edit = |args: Value| tool(&app, "edit_booking", args);
    edit(json!({ "action": "set_status", "booking": k, "status": "ongoing" })).unwrap();
    assert!(edit(json!({ "action": "complete", "booking": k, "date": "2028-01-01" })).is_err());
    edit(json!({ "action": "complete", "booking": k, "date": "2027-07-10" })).unwrap();
    assert_eq!(item(&app, c, "annual:3")["done_on"], "2027-07-10");
    let made = tools::call(
        &app,
        "class_surveys_export",
        &json!({ "action": "zip", "certs": [c], "to": "port", "recipient": "부산항" }),
        None,
        false,
    )
    .unwrap();
    assert!(made["files"][0].as_str().unwrap().starts_with("tmp/"));
    let packed = tool(&app, "bundles", json!({})).unwrap()["rows"].clone();
    assert_eq!(
        packed,
        json!([{ "to": "port", "certs": [c], "recipient": "부산항" }])
    );
    tool(
        &app,
        "edit_settings",
        json!({ "action": "update", "set": { "soon": 10 } }),
    )
    .unwrap();
    assert_eq!(call(&app, "settings", json!({}))["soon"], 10);
    // A renewal without a certificate waits for it.
    app.set_now("2029-05-01T10:00:00");
    let end = item(&app, c, "renewal");
    let renew = |cert: Value| {
        tool(
            &app,
            "edit_item",
            json!({ "action": "complete", "item": end["id"], "date": "2029-04-20", "cert": cert }),
        )
    };
    renew(Value::Null).unwrap();
    assert_eq!(item(&app, c, "renewal")["handled"], "waiting");
    renew(json!({ "number": "N" })).unwrap();
    assert_eq!(
        call(&app, "certs", json!({}))["rows"][0]["expires"],
        "2034-06-15"
    );
    tools::call(
        &app,
        "class_surveys_edit_notices",
        &json!({ "action": "mark_read" }),
        None,
        false,
    )
    .unwrap();
    assert_eq!(call(&app, "shell", json!({}))["unread"], 0);
}

/// Some assistants send every argument there is, with null for those they do not mean.
#[test]
fn a_null_empties_only_what_the_schema_lets_it() {
    let app = App::test_on(TODAY);
    let v = vessel(&app, "하나");
    let c = cert(&app, v, "iopp", "2024-06-15", "2029-06-15");
    let change = |mut one: Value| {
        one["id"] = json!(c);
        one["rev"] = json!(rev(&app, "cert", c));
        tool(
            &app,
            "edit_cert",
            json!({ "action": "update", "changes": [one] }),
        )
        .unwrap()
    };
    change(json!({ "note": "메모", "issuer": "KR", "extended": "2029-08-15" }));
    change(
        json!({ "number": "N-1", "note": null, "issuer": null, "issued": null, "extended": null }),
    );
    let now = tool(&app, "certs", json!({ "id": c })).unwrap()["cert"].clone();
    assert_eq!(
        [
            &now["number"],
            &now["note"],
            &now["issuer"],
            &now["issued"],
            &now["extended"]
        ],
        ["N-1", "메모", "KR", "2024-06-15", "2029-08-15"],
        "{now}"
    );

    let fleet = id(&call(&app, "fleet.save", json!({ "name": "묶음" })));
    let set = |set: Value| {
        tool(
            &app,
            "edit_settings",
            json!({ "action": "update", "set": set }),
        )
        .unwrap()
    };
    set(json!({ "fleet": fleet, "soon": null }));
    assert_eq!(call(&app, "settings", json!({}))["fleet"], fleet);
    set(json!({ "fleet": null }));
    assert!(call(&app, "settings", json!({}))["fleet"].is_null());
}
