use super::*;
use crate::amounts::{When, holds, quantity, when};
use crate::codes::{barcode, check_digit};
use crate::items::{combine, status};
use crate::num::{self, PRICE, QTY};
use crate::safety::{due, week, window};
use crate::{LANGS, find_app_env, history, sheet};
use std::collections::BTreeMap;

fn q(n: f64) -> i64 {
    num::given(&json!(n), QTY).unwrap()
}

#[test]
fn counts_in_whole_numbers() {
    assert_eq!(num::qty(q(0.1) * 3), json!(0.3));
    assert_eq!(num::qty(q(1.0) - q(0.2) - q(0.1)), json!(0.7));
    assert_eq!(num::given(&json!(0.00001), QTY), None);
    assert_eq!(num::given(&json!(1.0005), PRICE), None);
    assert_eq!(num::given(&json!(1.005), PRICE), Some(1005));
    assert_eq!(num::given(&json!(999_999_999), QTY), Some(9_999_999_990_000));
    assert_eq!(num::given(&json!(1_000_000_000), QTY), None);
    assert_eq!((num::parse("1e-4", QTY), num::parse("1.50", QTY), num::parse("1e30", QTY), num::parse("x", QTY)), (Some(1), Some(15000), None, None));
    assert_eq!((num::show(-15000, QTY), num::show(0, QTY)), ("-1.5".into(), "0".into()));
    assert_eq!((num::cell("1,200", QTY, false), num::cell(" 1.200,5 ", QTY, true), num::cell("12,00", QTY, false)), (Some(12_000_000), Some(12_005_000), None));
}

#[test]
fn tells_low_soon_and_over_apart() {
    let of = |stock: f64, safety: f64| status(q(stock), Some(q(safety))).unwrap();
    for (safety, stock, want) in [(200.0, 136.0, "low"), (27.0, 27.0, "low"), (0.0, 0.0, "low"), (0.0, -2.0, "low"), (300.0, 318.0, "soon"), (100.0, 120.0, "soon"), (100.0, 120.0001, "ok"), (0.5, 0.6, "soon"), (0.0, 1.0, "ok"), (20.0, 139.0, "over"), (20.0, 60.0, "ok"), (20.0, 60.0001, "over"), (0.0, 999.0, "ok")] {
        assert_eq!(of(stock, safety), want, "{safety}/{stock}");
    }
    assert_eq!(status(-1, None), None);
}

#[test]
fn makes_codes() {
    assert_eq!(barcode(9_606_940_045), "2096069400453");
    assert_eq!(barcode(0), "2000000000008");
    assert_eq!(check_digit("209606940045"), 3);
}

#[test]
fn combines_options() {
    let v = |t: &str| t.split(' ').map(String::from).collect::<Vec<_>>();
    assert_eq!(combine(&[(1, v("a b c d e")), (2, v("x y z"))]).len(), 15);
    assert_eq!(combine(&[(1, v("a a b")), (2, vec![])]), vec![vec![(1, "a".to_string())], vec![(1, "b".to_string())]]);
    assert_eq!(combine(&[(1, vec![])]).len(), 1);
}

#[test]
fn suggests_a_week_of_what_went_out() {
    assert_eq!((week(q(90.0), 30), week(q(20.0), 10), week(q(1.0), 30), week(q(5.0), 7), week(0, 30)), (Some(21), Some(14), Some(1), Some(5), None));
    let now = clock::now();
    assert_eq!((window(now, now), window(now - 10 * DAY, now), window(now - 90 * DAY, now)), (7, 10, 30));
}

#[test]
fn reads_quantities() {
    let read = |t: &str| {
        let r = quantity(t, "ko");
        (r.qty.map(|n| n / 10_000), r.check)
    };
    for (text, want) in [
        ("24개", (Some(24), false)),
        ("2박스", (Some(2), true)),
        ("2박스(24개)", (Some(24), false)),
        ("x3 12,000원", (Some(3), false)),
        ("× 3", (Some(3), false)),
        ("₩1,200 5", (Some(5), false)),
        ("1,200개", (Some(1200), false)),
        ("0개", (None, true)),
        ("-5개", (None, true)),
        ("", (None, true)),
        ("12/28 입고 7", (Some(7), false)),
        ("12개 x 2", (Some(12), true)),
        ("전화 02-000-0001", (None, true)),
        ("10 pcs", (Some(10), false)),
        ("５個", (Some(5), false)),
        ("3 boxes", (Some(3), true)),
    ] {
        assert_eq!(read(text), want, "{text}");
    }
    for (lang, text) in [("en", "4 units"), ("ja", "4個"), ("zh-Hans", "4个"), ("ko", "4개"), ("es", "4 unidades"), ("fr", "4 pièces"), ("pt-BR", "4 peças")] {
        assert_eq!(quantity(text, lang).qty, Some(40_000), "{lang}");
        assert!(holds(text, 40_000, lang) && !holds(text, 80_000, lang), "{lang}");
    }
    assert!(!holds("2박스", 20_000, "ko"));
}

#[test]
fn reads_days() {
    let day = |y, m, d| chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap();
    let now = clock::at(day(2027, 1, 2), 15, 30);
    let noon = |y, m, d| When::At(clock::at(day(y, m, d), 12, 0));
    let read = |t: &str| when(&[t], "ko", now);
    assert_eq!(read("2026-12-28"), noon(2026, 12, 28));
    assert_eq!(read("12/28"), noon(2026, 12, 28));
    assert_eq!(read("12월 28일"), noon(2026, 12, 28));
    assert_eq!(read("1월 1일"), noon(2027, 1, 1));
    assert_eq!(read("오늘"), When::At(now));
    assert_eq!(read("어제"), noon(2027, 1, 1));
    assert_eq!(read("12월 28일 3시"), noon(2026, 12, 28));
    assert_eq!(read("12월 28일 오후 3시"), When::At(clock::at(day(2026, 12, 28), 15, 0)));
    assert_eq!(read("2026-12-28 09:40"), When::At(clock::at(day(2026, 12, 28), 9, 40)));
    assert_eq!((read("2027-02-01"), read("2026-02-30"), read("수세미 3개")), (When::Bad, When::Bad, When::Nothing));
    assert_eq!(when(&["28/12"], "fr", now), noon(2026, 12, 28));
}

#[test]
fn finds_tags() {
    assert_eq!(history::tags_of("#급함, 오늘 (#행사) #a#b #A # x"), ["급함", "행사", "a", "b"]);
}

#[test]
fn rings_once_a_day_for_each_time() {
    let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
    let times: Vec<String> = ["09:00", "13:00"].map(String::from).to_vec();
    let mut done = BTreeMap::new();
    assert!(due(clock::at(day, 8, 59), &times, &done).is_empty());
    assert_eq!(due(clock::at(day, 9, 0), &times, &done), ["09:00"]);
    assert_eq!(due(clock::at(day, 18, 0), &times, &done).len(), 2);
    done.insert("2026-12-30".to_string(), times.clone());
    assert!(due(clock::at(day, 9, 0), &times, &done).is_empty());
    assert_eq!(due(clock::at(day.succ_opt().unwrap(), 9, 30), &times, &done), ["09:00"]);
}

#[test]
fn sends_one_notice_for_missed_times() {
    let app = App::test("ko");
    let names = ["주방세제 500ml", "수세미 3개입", "컵", "솔", "봉투"];
    for n in names {
        let id = item(&app, n, json!(1));
        call(&app, "safety.save", json!({ "rows": [{ "id": id, "safety": 1, "seen": null }] }));
    }
    call(&app, "alarm.save", json!({ "on": true, "times": ["13:00", "9:00", "09:00"] }));
    let rev = call(&app, "rev", json!({}));
    let tomorrow = clock::day(clock::now()).succ_opt().unwrap();
    let tick = |h, m| crate::safety::tick(&app, clock::at(tomorrow, h, m)).unwrap();
    assert_eq!([tick(8, 0), tick(14, 0), tick(14, 1), tick(9, 0)], [false, true, false, false]);
    let sent = lock(&app.host.notices).clone();
    assert_eq!(sent, [json!({ "text": "재고가 부족한 품목이 5개예요: 주방세제 500ml, 수세미 3개입 외 3개" })]);
    assert_eq!(call(&app, "rev", json!({})), rev);
    assert_eq!(call(&app, "state", json!({}))["alarm"]["times"], json!(["09:00", "13:00"]));
    assert_eq!(wrong(&app, "alarm.save", json!({ "on": true, "times": [] })), "bad.times_empty");
    assert_eq!(wrong(&app, "alarm.save", json!({ "on": true, "times": ["1:00", "2:00", "3:00", "4:00", "5:00", "6:00"] })), "bad.times_many");
}

#[test]
fn a_time_set_after_it_passed_is_not_missed() {
    let app = App::test("ko");
    let id = item(&app, "컵", json!(0));
    call(&app, "safety.save", json!({ "rows": [{ "id": id, "safety": 1 }] }));
    let noon = clock::at(clock::day(clock::now()), 12, 0);
    at(&app, noon, |cx| crate::safety::save_alarm(cx, &json!({ "on": true, "times": ["08:00", "18:00"] })));
    assert!(!crate::safety::tick(&app, noon + 60_000).unwrap());
    assert!(crate::safety::tick(&app, noon + 7 * 3_600_000).unwrap());
}

#[test]
fn reads_old_encodings() {
    for (e, lang, text) in [
        (encoding_rs::EUC_KR, "ko", "품목명,수량\n주방세제,3"),
        (encoding_rs::EUC_KR, "en", "품목명,수량\n주방세제,3"),
        (encoding_rs::SHIFT_JIS, "ja", "商品名,数量\nせっけん,3"),
        (encoding_rs::GBK, "zh-Hans", "品名,数量\n洗洁精,3"),
        (encoding_rs::GBK, "ko", "商品名称,数量\n洗洁精,3"),
        (encoding_rs::WINDOWS_1252, "es", "descripción,cantidad\njabón,3"),
        (encoding_rs::UTF_8, "ko", "품목,3"),
    ] {
        assert_eq!(sheet::decode(&e.encode(text).0, lang), text, "{} {lang}", e.name());
    }
    let wide: Vec<u8> = [0xff, 0xfe].into_iter().chain("품목,3".encode_utf16().flat_map(u16::to_le_bytes)).collect();
    assert_eq!(sheet::decode(&wide, "ko"), "품목,3");
    assert_eq!(sheet::decode("\u{feff}품목".as_bytes(), "ko"), "품목");
}

#[test]
fn notices_leave_the_plugin_name_to_the_app() {
    let texts = App::test("en").env().texts;
    for lang in LANGS {
        let notice = texts.t(lang, "notice.low", &[]);
        assert!(notice.contains("{text}") && !notice.contains(&texts.t(lang, "name", &[])), "{lang}: {notice}");
        let text = texts.t(lang, "notice.low_text", &[]);
        assert!(text.contains("{n}") && text.contains("{names}"), "{lang}: {text}");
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
