use crate::amount::{Money, Num, Style, key, pct, rate, read, read_qty, signed_pct, typed_qty};
use crate::app::App;
use crate::contract::{EDIT_AMOUNTS, EDIT_OWED, EDIT_STOCK, EDIT_TODOS, SAMPLE, SETTINGS};
use crate::mcp::Server;
use crate::rpc::lock;
use crate::view::{self, View};
use crate::{LANGS, book, contract, day, find_app_env, look, reader, sample, tools};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const TODAY: &str = "2026-12-29";
const NOV: &str = "2026-11";

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn state(app: &App, month: &str) -> Value {
    call(app, "state", json!({ "month": month }))
}

/// Puts `answer` in place of the app's model.
fn answers(app: &App, answer: Value) {
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| Ok(json!({ "value": answer }))));
}

fn fails(app: &App) {
    *lock(&app.host.stand_in) = Some(Arc::new(|_| Err("no model".into())));
}

fn until(app: &App, ready: impl Fn(&Value) -> bool) -> Value {
    for _ in 0..400 {
        let s = call(app, "state", json!({ "month": NOV }));
        if ready(&s) {
            return s;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("nothing came");
}

fn read_text(app: &App, text: &str) -> Value {
    call(app, "read", json!({ "text": text, "csv": false }));
    until(app, |s| s["draft"]["status"] != "reading")["draft"].clone()
}

fn view(app: &App, month: &str) -> View {
    app.view(&app.db().unwrap(), Some(month)).unwrap()
}

fn month(app: &App, m: &str, groups: Value) -> Value {
    let mut full = json!({});
    for g in book::GROUPS {
        let rows: Vec<Value> = groups[g].as_object().into_iter().flatten().map(|(n, a)| json!({ "name": n, "amount_text": a.to_string() })).collect();
        full[g] = json!({ "rows": rows, "none": groups[g] == "none" });
    }
    call(app, "month.save", json!({ "month": m, "groups": full, "people_text": "" }))
}

fn owe(app: &App, m: &str, name: &str, balance: &str, oldest: &str) -> Value {
    call(app, "receivable.save", json!({ "month": m, "name": name, "balance_text": balance, "oldest": oldest }))
}

fn have(app: &App, m: &str, name: &str, qty: &str, price: &str, amount: &str, safety: &str) -> Value {
    call(app, "stock.save", json!({ "month": m, "name": name, "qty_text": qty, "price_text": price, "amount_text": amount, "safety_text": safety, "not_stock": false }))
}

fn kinds(s: &Value) -> Vec<String> {
    s["signals"].as_array().unwrap().iter().map(|x| x["kind"].as_str().unwrap().to_string()).collect()
}

/// What a good model says about the sample reports. Lines are counted from 1.
fn sample_answer() -> Value {
    let col = |n: i64, means: &str| json!({ "col": n, "means": means, "month": "", "group": "" });
    let line = |n: i64, role: &str, group: &str, of: &str| json!({ "line": n, "role": role, "group": group, "of": of });
    let mut pl = vec![line(3, "total", "", "sales"), line(7, "total", "", "cogs"), line(11, "total", "", "gross"), line(12, "total", "", "expenses"), line(18, "total", "", "profit")];
    pl.extend((8..=10).map(|n| line(n, "item", "cogs", "")));
    pl.extend((13..=14).map(|n| line(n, "item", "labor", "")));
    pl.extend((15..=17).map(|n| line(n, "item", "other", "")));
    let table = |block: i64, kind: &str, header: i64, month: &str, as_of: &str, group: &str, columns: Vec<Value>, lines: Vec<Value>| {
        json!({ "block": block, "kind": kind, "header": header, "unit": 1, "style": "1,234.5", "month": month, "as_of": as_of, "group": group, "columns": columns, "lines": lines })
    };
    json!({
        "tables": [
            table(1, "amounts", 2, NOV, "", "sales", vec![col(1, "item"), col(2, "amount")], pl),
            table(2, "amounts", 21, "", "", "purchase", vec![col(1, "date"), col(2, "item"), col(3, "amount"), col(4, "skip"), col(5, "skip")], vec![]),
            table(3, "receivables", 29, "", "2026-11-30", "", vec![col(1, "customer"), col(2, "balance"), col(3, "oldest")], vec![]),
            table(4, "stock", 37, "", "2026-11-30", "", vec![col(1, "product"), col(2, "quantity"), col(3, "price"), col(4, "value")], vec![line(42, "not_stock", "", "")]),
        ],
        "sentences": [{ "line": 44, "kind": "people", "group": "", "name": "", "month": NOV, "number": "7", "quote": "직원은 7명이에요" }],
        "renamed": []
    })
}

/// The whole sample, with the reports of November read and put in.
fn november() -> Arc<App> {
    let app = App::test("ko", TODAY);
    call(&app, "sample.load", json!({}));
    let text = state(&app, NOV)["draft"]["text"].as_str().unwrap().to_string();
    answers(&app, sample_answer());
    let draft = read_text(&app, &text);
    assert_eq!(call(&app, "apply", json!({ "cards": draft["cards"] })), json!({ "month": NOV }));
    app
}

fn won(s: &str) -> Option<i64> {
    Money { cur: "KRW".into(), lang: "ko".into() }.typed(s)
}

#[test]
fn reads_numbers_as_people_write_them() {
    for (text, n) in [("1억 2천만", 120_000_000), ("1.2억", 120_000_000), ("850만", 8_500_000), ("(1,234)", -1234), ("-1,234", -1234), ("−1,234", -1234), ("△1,234", -1234), ("▲1,234", -1234), ("12,000원", 12_000), ("₩ 12,000", 12_000)] {
        assert_eq!(won(text), Some(n), "{text}");
    }
    for text in ["", "-", "책상", "12a3"] {
        assert_eq!(won(text), None, "{text}");
    }
    let minor = |s: &str, lang: &str, cur: &str| Money { cur: cur.into(), lang: lang.into() }.typed(s);
    assert_eq!(minor("1.234,50 €", "es", "EUR"), Some(123_450));
    assert_eq!(minor("$1.5k", "en", "USD"), Some(150_000));
    assert_eq!(minor("120万", "ja", "JPY"), Some(1_200_000));
    let times = |s: &str| read(s, Style::Comma).and_then(|n: Num| if n.worded { Some(n) } else { n.times(1000) });
    let krw = Money { cur: "KRW".into(), lang: "ko".into() };
    assert_eq!(times("47,500").and_then(|n| krw.minor(n)), Some(47_500_000));
    assert_eq!(times("850만").and_then(|n| krw.minor(n)), Some(8_500_000));
    assert_eq!(read_qty("-36", Style::Comma).and_then(|n| n.qty()), Some(-36_000));
    assert_eq!(typed_qty("1.5", "ko"), Some(1500));
}

#[test]
fn writes_amounts_the_way_of_the_language() {
    let show = |n, cur: &str, lang: &str| Money { cur: cur.into(), lang: lang.into() }.show(n);
    assert_eq!(show(-1_234_000, "KRW", "ko"), "-1,234,000원");
    assert_eq!(show(123_450, "USD", "en"), "$1,234.50");
    assert_eq!(show(123_400, "USD", "en"), "$1,234");
    assert_eq!(show(123_450, "EUR", "es"), "1.234,50\u{a0}€");
    assert_eq!(show(-123_450, "BRL", "pt-BR"), "-R$\u{a0}1.234,50");
    // Half goes away from 0.
    assert_eq!((rate(1, 2000), rate(-1, 2000), rate(5, 0)), (Some(1), Some(-1), None));
    assert_eq!((pct(98, "ko"), signed_pct(98, "fr"), signed_pct(-485, "en")), ("9.8%".into(), "+9,8\u{a0}%".into(), "-48.5%".into()));
}

#[test]
fn takes_names_for_one() {
    assert_eq!(key("(주)별마루 인테리어"), key("별마루인테리어㈜"));
    assert_eq!(key("Oak Desk"), key("oak-desk"));
    assert_ne!(key("나사 1.5"), key("나사 15"));
}

#[test]
fn reads_days_of_reports() {
    let today = day::read(TODAY).unwrap();
    let d = |s: &str, lang: &str| day::read_any(s, lang, today).map(|r| r.map_or_else(|m| m, day::write));
    for (text, lang, want) in [("2026-11-04", "ko", "2026-11-04"), ("20261104", "ko", "2026-11-04"), ("26.11.04", "ko", "2026-11-04"), ("2026년 11월 4일", "ko", "2026-11-04"), ("11/04", "ko", "2026-11-04"), ("12/30", "ko", "2025-12-30"), ("04/11/2026", "fr", "2026-11-04"), ("11/04/2026", "en", "2026-11-04"), ("2026-11", "ko", "2026-11"), ("11월", "ko", "2026-11")] {
        assert_eq!(d(text, lang).as_deref(), Some(want), "{text}");
    }
    assert_eq!(d("합계", "ko"), None);
}

#[test]
fn splits_blocks_lines_and_cells() {
    let cells = |text: &str, csv| reader::rows(text, csv).into_iter().map(|r| (r.line, r.block, r.cells)).collect::<Vec<_>>();
    let row = |line, block, cells: &[&str]| (line, block, cells.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    assert_eq!(cells("가\t1\n\n나   2", false), [row(1, 1, &["가", "1"]), row(3, 2, &["나", "2"])]);
    assert_eq!(cells("| a | b |\n|---|---|\n| c | 1,000 |", false), [row(1, 1, &["a", "b"]), row(3, 1, &["c", "1,000"])]);
    assert_eq!(cells("a,b\nc,\"1,000\"", true), [row(1, 1, &["a", "b"]), row(2, 1, &["c", "1,000"])]);
    assert_eq!(cells("책상, 47,500,000", false), [row(1, 1, &["책상, 47,500,000"])]);
    assert_eq!(reader::mask("김하늘 900101-1234567, 2026-1234567"), "김하늘 ***, 2026-1234567");
}

/// The table of sums in the plan, in thousands of won.
#[test]
fn adds_up_the_sample() {
    let app = november();
    let want = [
        ("sales", [82_000, 84_000, 84_000, 89_000, 92_000, 101_000]),
        ("purchase", [48_600, 50_056, 49_876, 53_492, 54_968, 67_476]),
        ("receivables", [23_000, 24_000, 25_000, 26_000, 28_000, 40_000]),
        ("stock", [11_148, 11_404, 11_480, 12_172, 12_540, 15_816]),
        ("labor", [18_200, 18_100, 18_300, 18_700, 18_700, 20_400]),
    ];
    let s = state(&app, NOV);
    for (card, (id, sums)) in s["cards"].as_array().unwrap().iter().zip(want) {
        let bars: Vec<i64> = card["bars"].as_array().unwrap().iter().map(|b| b["amount"].as_i64().unwrap() / 1000).collect();
        assert_eq!((card["id"].as_str().unwrap(), &bars[..]), (id, &sums[..]));
    }
    let row = |k: &str| s["pl"][k]["cells"].as_array().unwrap().iter().map(|n| n.as_i64().unwrap() / 1000).collect::<Vec<_>>();
    assert_eq!(row("gross"), [33_400, 34_200, 34_200, 36_200, 37_400, 36_800]);
    assert_eq!(row("profit"), [7_600, 8_200, 8_100, 9_300, 10_300, 5_300]);
}

#[test]
fn finds_nothing_wrong_before_november() {
    let app = november();
    for m in ["2026-07", "2026-08", "2026-09", "2026-10"] {
        assert_eq!(state(&app, m)["signals"], json!([]), "{m}");
    }
    let s = state(&app, "2026-10");
    let rates: Vec<&Value> = s["cards"].as_array().unwrap().iter().map(|c| &c["rate"]).collect();
    assert_eq!(json!(rates), json!([34, 28, 77, 30, 0]));
    assert_eq!((&s["profit"]["rate"], &s["profit"]["value"]), (&json!(108), &json!(10_300_000)));
}

#[test]
fn tells_what_happened_in_november() {
    let app = november();
    let s = state(&app, NOV);
    let rates: Vec<&Value> = s["cards"].as_array().unwrap().iter().map(|c| &c["rate"]).collect();
    assert_eq!(json!(rates), json!([98, 228, 429, 261, 91]));
    assert_eq!((&s["cards"][4]["labor_rate"], &s["cards"][4]["people"], &s["cards"][3]["left_out"]), (&json!(202), &json!(7), &json!(2)));
    assert_eq!((&s["profit"]["value"], &s["profit"]["rate"], &s["profit"]["margin"]), (&json!(5_300_000), &json!(-485), &json!(52)));
    let texts: Vec<&str> = s["signals"].as_array().unwrap().iter().map(|x| x["text"].as_str().unwrap()).collect();
    assert_eq!(texts, [
        "매출은 9.8% 늘었는데 이익은 48.5% 줄었어요",
        "매출총이익률이 40.7%에서 36.4%로 떨어졌어요",
        "광고선전비, 지난달보다 2,100,000원(+84.0%) 늘었어요",
        "미수금이 42.9% 늘었어요. 매출은 +9.8%예요",
        "솔방울 학원에서 6,000,000원을 111일째 못 받았어요",
        "미수금의 48.8%가 별마루 인테리어 한 곳에 몰려 있어요",
        "재고가 26.1% 늘었어요. 매출은 +9.8%예요",
        "메시 의자 14개 남았어요. 안전재고는 25개예요",
    ]);
    let chairs = s["pl"]["groups"]["sales"]["rows"].as_array().unwrap().iter().find(|r| r["name"] == "의자").unwrap();
    assert_eq!((&chairs["margin"][4], &chairs["margin"][5]), (&json!(400), &json!(300)));
}

#[test]
fn reads_the_sample_reports() {
    let app = App::test("ko", TODAY);
    call(&app, "sample.load", json!({}));
    let s = state(&app, "2026-10");
    assert_eq!((&s["profit"]["value"], &s["draft"]["sample"], &s["draft"]["status"]), (&json!(10_300_000), &json!(true), &json!("text")));
    let text = s["draft"]["text"].as_str().unwrap().to_string();
    let said = Arc::new(Mutex::new(Value::Null));
    let heard = said.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |p| {
        *lock(&heard) = p.clone();
        Ok(json!({ "value": sample_answer() }))
    }));
    let d = read_text(&app, &text);
    let input = lock(&said)["input"].as_str().unwrap().to_string();
    assert!(input.contains("4: [1] 책상 [2] 47,500,000") && input.contains("# block 5"), "{input}");
    let cards = d["cards"].as_array().unwrap();
    let heads: Vec<(&str, &str, i64, usize)> = cards.iter().map(|c| (c["kind"].as_str().unwrap(), c["group"].as_str().unwrap(), c["sum"].as_i64().unwrap(), c["rows"].as_array().unwrap().len())).collect();
    assert_eq!(heads, [
        ("amounts", "sales", 101_000_000, 3), ("amounts", "purchase", 67_476_000, 3), ("amounts", "cogs", 64_200_000, 3), ("amounts", "labor", 20_400_000, 2), ("amounts", "other", 11_100_000, 3),
        ("receivables", "", 40_000_000, 5), ("stock", "", 15_816_000, 5), ("people", "", 7, 0),
    ]);
    assert!(cards.iter().all(|c| c["bad"].is_null() && c["month"] == NOV && c["on"] == true), "{cards:#?}");
    let checks: Vec<&Value> = cards.iter().flat_map(|c| c["checks"].as_array().unwrap()).chain(d["checks"].as_array().unwrap()).collect();
    assert_eq!((checks.len(), checks.iter().all(|c| c["ok"] == true)), (5, true), "{checks:?}");
    let names: Vec<(&str, i64)> = cards[1]["rows"].as_array().unwrap().iter().map(|r| (r["name"].as_str().unwrap(), r["amount"].as_i64().unwrap())).collect();
    assert_eq!(names, [("나무결 목재", 28_860_000), ("든든 부품", 27_696_000), ("반짝 조명", 10_920_000)]);
    let stock = &cards[6]["rows"];
    assert_eq!((&stock[3]["marks"], &stock[4]["not_stock"], &stock[1]["marks"]), (&json!(["no_price"]), &json!(true), &json!(["low"])));
    let skipped: Vec<i64> = d["skipped"].as_array().unwrap().iter().map(|x| x["line"].as_i64().unwrap()).collect();
    assert_eq!(skipped, [1, 20, 28, 36]);
}

#[test]
fn keeps_days_the_model_passed_over() {
    let app = App::test("ko", TODAY);
    call(&app, "sample.load", json!({}));
    let text = state(&app, NOV)["draft"]["text"].as_str().unwrap().to_string();
    let mut said = sample_answer();
    said["tables"][2]["columns"][2]["means"] = json!("skip");
    answers(&app, said);
    let d = read_text(&app, &text);
    assert_eq!(d["cards"][5]["rows"][1]["oldest"], "2026-08-11");
}

#[test]
fn keeps_the_text_when_reading_fails() {
    let app = App::test("ko", TODAY);
    fails(&app);
    let d = read_text(&app, "책상\t1,000");
    assert_eq!((&d["status"], &d["text"]), (&json!("failed"), &json!("책상\t1,000")));
    assert_eq!(app.call("read", &json!({ "text": " " })).unwrap_err().1, "error.nothing");
    assert_eq!(app.call("read", &json!({ "text": "a\n".repeat(601) })).unwrap_err().1, "error.too_long");
    assert_eq!(app.call("read", &json!({ "text": "a".repeat(30_001) })).unwrap_err().1, "error.too_long");
}

#[test]
fn stopping_drops_what_comes_later() {
    let app = App::test("ko", TODAY);
    *lock(&app.host.stand_in) = Some(Arc::new(|_| {
        std::thread::sleep(Duration::from_millis(150));
        Ok(json!({ "value": sample_answer() }))
    }));
    call(&app, "read", json!({ "text": "책상\t1,000" }));
    assert_eq!(app.call("read", &json!({ "text": "x" })).unwrap_err().1, "error.busy");
    call(&app, "read.stop", json!({}));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(state(&app, NOV)["draft"]["status"], "text");
}

#[test]
fn adds_up_payroll_without_names() {
    let app = App::test("ko", TODAY);
    let col = |n: i64, means: &str| json!({ "col": n, "means": means, "month": "", "group": "" });
    answers(&app, json!({ "tables": [{ "block": 1, "kind": "payroll", "header": 2, "unit": 1, "style": "1,234.5", "month": NOV, "as_of": "", "group": "", "columns": [col(1, "skip"), col(2, "pay")], "lines": [{ "line": 5, "role": "total", "group": "", "of": "labor" }] }], "sentences": [], "renamed": [] }));
    let d = read_text(&app, "11월 급여대장\n이름\t지급액\n김하늘\t3,000,000\n이바다\t2,500,000\n합계\t5,500,000");
    assert_eq!((&d["cards"][0]["group"], &d["cards"][0]["rows"][0]["name"], &d["cards"][0]["sum"]), (&json!("labor"), &json!("직원급여"), &json!(5_500_000)));
    assert_eq!((&d["cards"][1]["kind"], &d["cards"][1]["sum"]), (&json!("people"), &json!(2)));
    assert!(!d["cards"].to_string().contains("김하늘"));
    call(&app, "apply", json!({ "cards": d["cards"] }));
    let path = app.env().db;
    drop(app);
    let kept = std::fs::read(&path).unwrap();
    let c = rusqlite::Connection::open(&path).unwrap();
    let n: i64 = c.query_row("SELECT count(*) FROM lines WHERE name LIKE '%김하늘%'", [], |r| r.get(0)).unwrap();
    assert_eq!((n, kept.is_empty()), (0, false));
}

#[test]
fn asks_for_a_month_that_is_not_written() {
    let app = App::test("ko", TODAY);
    let col = |n: i64, means: &str| json!({ "col": n, "means": means, "month": "", "group": "" });
    answers(&app, json!({ "tables": [{ "block": 1, "kind": "amounts", "header": 0, "unit": 1000, "style": "1,234.5", "month": "", "as_of": "", "group": "sales", "columns": [col(1, "item"), col(2, "amount")], "lines": [] }], "sentences": [], "renamed": [] }));
    let d = read_text(&app, "책상\t47,500\n의자\t모름");
    let mut cards = d["cards"].clone();
    assert_eq!((&cards[0]["bad"], &cards[0]["sum"]), (&json!("bad.month"), &json!(47_500_000)));
    assert_eq!(d["skipped"], json!([{ "line": 2, "text": "의자 모름", "unread": true }]));
    assert_eq!(call(&app, "apply", json!({ "cards": cards }))["wrong"], true);
    assert_eq!(state(&app, NOV)["empty"], true);
    cards[0]["month"] = json!("2027-01");
    assert_eq!(call(&app, "draft.update", json!({ "cards": cards }))["draft"]["cards"][0]["bad"], "bad.month_late");
    cards[0]["month"] = json!(NOV);
    cards[0]["rows"][0]["amount_text"] = json!("4천만");
    assert_eq!(call(&app, "apply", json!({ "cards": cards })), json!({ "month": NOV }));
    assert_eq!(state(&app, NOV)["cards"][0]["amount"], 40_000_000);
}

#[test]
fn merges_replaces_and_takes_back() {
    let app = App::test("ko", TODAY);
    month(&app, NOV, json!({ "sales": { "책상": 100, "의자": 200 } }));
    let col = |n: i64, means: &str| json!({ "col": n, "means": means, "month": "", "group": "" });
    answers(&app, json!({ "tables": [{ "block": 1, "kind": "amounts", "header": 0, "unit": 1, "style": "1,234.5", "month": NOV, "as_of": "", "group": "sales", "columns": [col(1, "item"), col(2, "amount")], "lines": [] }], "sentences": [], "renamed": [] }));
    let mut cards = read_text(&app, "책상\t150\n조명\t50")["cards"].clone();
    assert_eq!((&cards[0]["now"], &cards[0]["after"], &cards[0]["gone"]), (&json!({ "n": 2, "sum": 300 }), &json!(200), &json!(1)));
    cards[0]["how"] = json!("merge");
    assert_eq!(call(&app, "draft.update", json!({ "cards": cards }))["draft"]["cards"][0]["after"], 400);
    call(&app, "apply", json!({ "cards": cards }));
    assert_eq!(state(&app, NOV)["cards"][0]["amount"], 400);
    call(&app, "undo", json!({}));
    let s = state(&app, NOV);
    assert_eq!((&s["cards"][0]["amount"], &s["draft"]["status"], &s["undo"]), (&json!(300), &json!("ready"), &Value::Null));
    cards[0]["how"] = json!("keep");
    assert_eq!(app.call("apply", &json!({ "cards": cards })).unwrap_err().1, "error.nothing_on");
    cards[0]["how"] = json!("replace");
    month(&app, NOV, json!({ "sales": { "책상": 100, "의자": 900 } }));
    let r = call(&app, "apply", json!({ "cards": cards }));
    assert_eq!((&r["changed"], &r["draft"]["cards"][0]["now"], &state(&app, NOV)["cards"][0]["amount"]), (&json!(true), &json!({ "n": 2, "sum": 1000 }), &json!(1000)), "it was agreed to replace 300");
    call(&app, "apply", json!({ "cards": r["draft"]["cards"] }));
    assert_eq!(state(&app, NOV)["cards"][0]["amount"], 200);
    owe(&app, NOV, "별마루", "100", "");
    assert_eq!(app.call("undo", &json!({})).unwrap_err().1, "error.no_undo");
}

#[test]
fn works_out_no_profit_from_half_the_data() {
    let app = App::test("ko", TODAY);
    month(&app, NOV, json!({ "sales": { "상품": 255_000_000 }, "other": { "수수료": 70_000 } }));
    let p = state(&app, NOV)["profit"].clone();
    assert_eq!((&p["value"], &p["missing"]), (&Value::Null, &json!(["cogs", "labor"])));
    call(&app, "none.set", json!({ "month": NOV, "group": "cogs", "on": true }));
    call(&app, "none.set", json!({ "month": NOV, "group": "labor", "on": true }));
    assert_eq!(state(&app, NOV)["profit"]["value"], 254_930_000);
}

#[test]
fn counts_receivables_and_months_late() {
    let app = App::test("ko", TODAY);
    owe(&app, NOV, "가", "5,000,000", "2026-09-02");
    owe(&app, NOV, "나", "3,000,000", "2026-10-17");
    owe(&app, NOV, "다", "-1,000,000", "");
    let o = state(&app, NOV)["receivables"].clone();
    assert_eq!((&o["sum"], &o["advance"], &o["as_of"]), (&json!(8_000_000), &json!(1_000_000), &json!("2026-11-30")));
    assert_eq!((&o["rows"][0]["days"], &o["rows"][0]["late"], &o["rows"][1]["late"]), (&json!(89), &json!(30), &json!(15)));
    assert!(!kinds(&state(&app, NOV)).contains(&"old".to_string()));
    let id = o["rows"][0]["id"].clone();
    let saved = call(&app, "receivable.save", json!({ "month": NOV, "id": id, "name": "가", "balance_text": "5,000,000", "oldest": "2026-09-01" }));
    assert_eq!(saved["id"], id);
    assert!(kinds(&state(&app, NOV)).contains(&"old".to_string()));
    assert_eq!(owe(&app, NOV, "가", "1", "")["wrong"][0]["key"], "bad.same_name");
    assert_eq!(owe(&app, NOV, "라", "1", "2026-12-01")["wrong"][0]["key"], "bad.oldest");
    assert_eq!(call(&app, "as_of.set", json!({ "what": "receivables", "month": NOV, "date": "2026-12-01" }))["wrong"][0]["key"], "bad.as_of");
}

#[test]
fn leaves_doubtful_stock_out_of_the_sum() {
    let app = App::test("ko", TODAY);
    have(&app, NOV, "가", "10", "5,000", "", "10");
    have(&app, NOV, "나", "-8", "60,000", "", "");
    have(&app, NOV, "다", "1,300", "0", "", "");
    let s = state(&app, NOV)["stock"].clone();
    assert_eq!((&s["sum"], &s["out"]), (&json!(50_000), &json!({ "negative": 1, "no_price": 1, "not_stock": 0 })));
    assert_eq!(s["low_n"], 0);
    call(&app, "item.set", json!({ "name": "가", "safety_text": "10.5" }));
    let s = state(&app, NOV)["stock"].clone();
    let first = s["rows"].as_array().unwrap().iter().find(|r| r["name"] == "가").unwrap();
    assert_eq!((&first["short"], &first["marks"]), (&json!(500), &json!(["low"])));
    have(&app, NOV, "라", "3", "100", "500", "");
    let s = state(&app, NOV)["stock"].clone();
    let last = s["rows"].as_array().unwrap().iter().find(|r| r["name"] == "라").unwrap();
    assert_eq!((&last["amount"], &last["marks"]), (&json!(500), &json!(["mismatch"])));
}

#[test]
fn does_not_compare_a_month_that_goes_on() {
    let app = App::test("ko", TODAY);
    month(&app, NOV, json!({ "sales": { "가": 1000 }, "cogs": "none", "labor": "none", "other": { "임차료": 100 } }));
    month(&app, "2026-12", json!({ "sales": { "가": 10 }, "cogs": "none", "labor": "none", "other": { "임차료": 500 } }));
    let s = state(&app, "2026-12");
    assert_eq!((&s["in_progress"], &s["cards"][0]["show"], &s["cards"][0]["last"]), (&json!(true), &json!("last"), &json!(1000)));
    assert_eq!(s["signals"], json!([]));
    call(&app, "clock.set", json!({ "date": "2027-01-02" }));
    assert_eq!(kinds(&state(&app, "2026-12")), ["loss", "sales_down", "cost"]);
}

#[test]
fn saves_a_month_whole_or_not_at_all() {
    let app = App::test("ko", TODAY);
    let rows = json!([{ "name": "가", "amount_text": "1" }, { "name": "", "amount_text": "" }, { "name": "가", "amount_text": "2" }, { "name": "", "amount_text": "x" }]);
    let out = call(&app, "month.save", json!({ "month": NOV, "groups": { "sales": { "rows": rows } }, "people_text": "1.5" }));
    let wrong: Vec<(i64, &str)> = out["wrong"].as_array().unwrap().iter().map(|w| (w["row"].as_i64().unwrap_or(-1), w["key"].as_str().unwrap())).collect();
    assert_eq!(wrong, [(2, "bad.same_name"), (3, "bad.amount"), (3, "bad.name"), (-1, "bad.people")]);
    assert_eq!(state(&app, NOV)["empty"], true);
    month(&app, NOV, json!({ "sales": { "가": 5 } }));
    assert_eq!(call(&app, "month.get", json!({ "month": "2026-12" }))["last_names"]["sales"], json!(["가"]));
    assert_eq!(app.call("settings.save", &json!({ "currency": "USD" })).unwrap_err().1, "error.currency_fixed");
    call(&app, "month.delete", json!({ "month": NOV, "parts": ["amounts"] }));
    call(&app, "settings.save", json!({ "currency": "USD", "old_days_text": "60" }));
    let s = state(&app, NOV);
    assert_eq!((&s["currency"], &s["old_days"], &s["empty"]), (&json!("USD"), &json!(60), &json!(true)));
}

fn act(why: &str) -> Value {
    json!({ "signals": ["s8", "s99"], "title": "의자부터 채우기", "why": why, "do": "의자를 주문하세요." })
}

#[test]
fn lets_no_made_up_number_through() {
    let app = november();
    let v = view(&app, NOV);
    let signals = v.signals();
    let facts = look::facts(&v, &signals);
    let at = facts.iter().position(|f| f.0 == "pieces of \"메시 의자\" in stock, this month").unwrap() + 1;
    assert_eq!(facts[at - 1].1, "14");
    let good = json!({ "summary": "의자가 모자라요. 이익은 99원이에요.", "acts": [act(&format!("의자가 {{f{at}}}개예요. 30% 줄었어요.")), act("{f9999}개예요."), { "signals": [], "title": "가", "why": "나", "do": "다" }] });
    let out = look::checked(&v, &signals, &facts, &good).unwrap();
    assert_eq!((&out["summary"], out["acts"].as_array().unwrap().len()), (&json!("의자가 모자라요."), 1));
    assert_eq!((&out["acts"][0]["why"], out["acts"][0]["signals"].as_array().unwrap().len()), (&json!("의자가 14개예요."), 1));
    assert!(look::checked(&v, &signals, &facts, &json!({ "summary": "가", "acts": [act("3배예요.")] })).is_none());
    // The particle fits the value, not the code.
    let sales = facts.iter().position(|f| f.0 == "sales, increase in percent").unwrap() + 1;
    let josa = look::checked(&v, &signals, &facts, &json!({ "summary": format!("{{f1}}로 {{f{sales}}}이에요. {{f{at}}}으로 {{f{at}}}은 {{f1}}가 가요."), "acts": [act("가")] })).unwrap();
    assert_eq!(josa["summary"], "101,000,000원으로 9.8%예요. 14로 14는 101,000,000원이 가요.");
}

#[test]
fn looks_keeps_and_grows_old() {
    let app = november();
    fails(&app);
    call(&app, "look", json!({ "month": NOV }));
    let s = until(&app, |s| s["looking"] == false);
    assert_eq!((&s["look_failed"], &s["look"]), (&json!(true), &Value::Null));
    answers(&app, json!({ "summary": "의자가 모자라요.", "acts": [act("잘 팔렸어요.")] }));
    call(&app, "look", json!({ "month": NOV }));
    let s = until(&app, |s| !s["look"].is_null());
    assert_eq!((&s["look_failed"], &s["look"]["old"], &s["look"]["acts"][0]["kept"]), (&json!(false), &json!(false), &json!(false)));
    call(&app, "look.keep", json!({ "month": NOV, "n": 0 }));
    call(&app, "look.keep", json!({ "month": NOV, "n": 0 }));
    let s = state(&app, NOV);
    assert_eq!((s["todos"].as_array().unwrap().len(), &s["todos"][0]["body"], &s["look"]["acts"][0]["kept"]), (1, &json!("의자를 주문하세요."), &json!(true)));
    assert!(call(&app, "summary", json!({ "month": NOV }))["text"].as_str().unwrap().contains("의자부터 채우기"));
    owe(&app, "2026-10", "새 거래처", "1", "");
    assert_eq!(state(&app, NOV)["look"]["old"], true);
    assert!(!call(&app, "summary", json!({ "month": NOV }))["text"].as_str().unwrap().contains("의자부터 채우기"));
}

#[test]
fn does_not_ask_the_model_when_nothing_stands_out() {
    let app = november();
    *lock(&app.host.stand_in) = Some(Arc::new(|_| panic!("asked")));
    assert!(app.look("2026-10").unwrap().is_none());
}

#[test]
fn clears_the_sample_and_leaves_the_rest() {
    let app = november();
    call(&app, "todo.add", json!({ "title": "내 일", "body": "", "month": NOV }));
    owe(&app, NOV, "내 거래처", "1,000", "");
    month(&app, "2026-12", json!({ "sales": { "가": 5 } }));
    assert_eq!(state(&app, NOV)["sample"], json!({ "on": true, "own": 1 }));
    assert_eq!(app.call("sample.load", &json!({})).unwrap_err().1, "error.not_empty");
    call(&app, "sample.clear", json!({}));
    let s = call(&app, "state", json!({}));
    assert_eq!((&s["months"], &s["sample"]["on"], &s["todos"][0]["title"]), (&json!(["2026-12"]), &json!(false), &json!("내 일")));
    assert!(view(&app, NOV).items.is_empty());
}

#[test]
fn sample_of_every_language_reads_back() {
    for lang in LANGS {
        let app = App::test(lang, TODAY);
        call(&app, "sample.load", json!({}));
        let v = view(&app, "2026-10");
        let text = sample::text(&v.say, &v.money, v.today);
        let rows = reader::rows(&text, false);
        assert_eq!((rows.len(), rows.last().unwrap().line, rows.last().unwrap().block), (40, 44, 5), "{lang}\n{text}");
        let scale = if v.money.places() == 0 { 1 } else { 10 };
        assert_eq!(view::profit(v.now()).value, Some(10_300_000 / scale), "{lang}");
        assert!(v.signals().is_empty(), "{lang}");
        let mut said = sample_answer();
        for t in said["tables"].as_array_mut().unwrap() {
            t["style"] = json!(if scale == 1 || ["en", "zh-Hans"].contains(&lang) { "1,234.5" } else if lang == "fr" { "1 234,5" } else { "1.234,5" });
        }
        said["sentences"] = json!([]);
        let parts = reader::assemble(&v, &json!({}), &text, false, &said);
        let sum = |g: &str| parts["cards"].as_array().unwrap().iter().find(|c| c["group"] == g).unwrap()["rows"].as_array().unwrap().iter().map(|r| v.money.typed(r["amount_text"].as_str().unwrap()).unwrap()).sum::<i64>();
        assert_eq!((sum("sales"), sum("purchase")), (101_000_000 / scale, 67_476_000 / scale), "{lang}");
    }
}

#[test]
fn copies_a_table_that_no_spreadsheet_runs() {
    let app = App::test("ko", TODAY);
    owe(&app, NOV, "=SUM(A1)", "1,234,567", "");
    let text = call(&app, "table", json!({ "what": "receivables", "month": NOV }))["text"].as_str().unwrap().to_string();
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines[0].starts_with("거래처\t잔액") && lines[1].starts_with("'=SUM(A1)\t1234567\t100.0%"), "{text}");
    let text = call(&november(), "table", json!({ "what": "profit", "month": NOV, "span": 3 }))["text"].as_str().unwrap().to_string();
    assert!(text.lines().any(|l| l == "영업손익\t9300000\t10300000\t5300000\t24900000"), "{text}");
}

#[test]
fn writes_boxes_again_for_another_language() {
    let app = App::test("ko", TODAY);
    call(&app, "sample.load", json!({}));
    let text = state(&app, NOV)["draft"]["text"].as_str().unwrap().to_string();
    answers(&app, sample_answer());
    let before = read_text(&app, &text);
    app.handle("lang_changed", &json!({ "lang": "es" })).unwrap();
    let after = state(&app, NOV)["draft"].clone();
    assert_eq!((&before["cards"][0]["rows"][0]["amount_text"], &after["cards"][0]["rows"][0]["amount_text"]), (&json!("47,500,000"), &json!("47.500.000")));
    assert_eq!(before["cards"][0]["sum"], after["cards"][0]["sum"]);
}

fn tool(app: &App, name: &str, args: Value) -> Result<Value, String> {
    tools::call(app, name, &args, None, false).map_err(|e| e.1)
}

/// Shows the card and allows it.
fn allowed(app: &App, name: &str, args: Value) -> (Value, Value) {
    let card = tools::card(app, name, &args, "ko").unwrap_or_else(|e| panic!("{args}: {e:?}"));
    let out = tools::call(app, name, &args, Some(&card["stamp"]), false).unwrap_or_else(|e| panic!("{args}: {e:?}"));
    (card, out)
}

#[test]
fn tools_put_in_and_never_write_over_silently() {
    let app = App::test("ko", TODAY);
    let put = json!({ "action": "put_amounts", "month": NOV, "group": "sales", "lines": [{ "name": "책상", "amount": 1000 }, { "name": "의자", "amount": 500 }], "people": 3 });
    assert_eq!(tool(&app, EDIT_AMOUNTS, put.clone()).unwrap()["result"]["sum"], 1500);
    assert!(tool(&app, EDIT_AMOUNTS, put).unwrap_err().contains("\"책상\" 1000"));
    tool(&app, EDIT_AMOUNTS, json!({ "action": "put_amounts", "month": NOV, "group": "sales", "lines": [{ "name": "의자", "amount": 700 }], "merge": true })).unwrap();
    assert_eq!(state(&app, NOV)["cards"][0]["amount"], 1700);
    let replace = json!({ "action": "replace_amounts", "month": NOV, "group": "sales", "lines": [{ "name": "의자", "amount": 900 }] });
    assert!(tool(&app, EDIT_AMOUNTS, replace.clone()).unwrap_err().contains("approval"));
    let (card, _) = allowed(&app, EDIT_AMOUNTS, replace);
    assert_eq!((&card["title"], &card["rows"][0]["value"], &card["rows"][2]["value"]), (&json!("2026년 11월 매출 바꾸기"), &json!("2줄, 1,700원"), &json!("책상")));
    tool(&app, EDIT_OWED, json!({ "action": "put_receivables", "month": NOV, "customers": [{ "name": "별마루", "balance": 100, "oldest": "2026-08-01" }] })).unwrap();
    tool(&app, EDIT_STOCK, json!({ "action": "put_stock", "as_of": "2026-11-30", "products": [{ "name": "의자 A", "quantity": 1.5, "price": 100, "safety_stock": 3 }, { "name": "의자 B", "quantity": 2 }] })).unwrap();
    let s = state(&app, NOV);
    assert_eq!((&s["receivables"]["rows"][0]["days"], &s["stock"]["sum"], &s["stock"]["low_n"]), (&json!(121), &json!(150), &json!(1)));
    let two = tool(&app, EDIT_STOCK, json!({ "action": "set_items", "items": [{ "name": "의자", "safety_stock": 1 }] })).unwrap_err();
    assert!(two.contains("의자 A") && two.contains("의자 B"), "{two}");
    let (card, _) = allowed(&app, EDIT_STOCK, json!({ "action": "edit_line", "month": NOV, "name": "의자 B", "price": 50 }));
    assert_eq!(card["rows"][1]["value"], "- → 50원");
    for bad in [json!({ "month": "2027-01" }), json!({ "month": "11" }), json!({ "lines": [] }), json!({ "group": "x" }), json!({ "lines": [{ "name": "가", "amount": "많이" }] })] {
        let mut args = json!({ "action": "put_amounts", "month": NOV, "group": "cogs", "lines": [{ "name": "가", "amount": 1 }] });
        args.as_object_mut().unwrap().extend(bad.as_object().unwrap().clone());
        assert!(tool(&app, EDIT_AMOUNTS, args.clone()).is_err(), "{args}");
    }
}

#[test]
fn does_only_what_the_card_showed() {
    let app = november();
    let args = json!({ "action": "delete", "month": NOV, "names": ["솔방울"] });
    let card = tools::card(&app, EDIT_OWED, &args, "ko").unwrap();
    assert_eq!(card["rows"][1], json!({ "label": "미수금", "value": "1줄, 6,000,000원" }));
    allowed(&app, EDIT_OWED, json!({ "action": "edit_line", "month": NOV, "name": "솔방울 학원", "balance": 1 }));
    assert!(tools::call(&app, EDIT_OWED, &args, Some(&card["stamp"]), false).unwrap_err().1.contains("no longer"));
    allowed(&app, EDIT_OWED, args);
    assert_eq!(state(&app, NOV)["receivables"]["rows"].as_array().unwrap().len(), 4);
    allowed(&app, EDIT_AMOUNTS, json!({ "action": "delete", "month": NOV, "group": "other" }));
    assert_eq!(state(&app, NOV)["profit"]["missing"], json!(["other"]));
    allowed(&app, EDIT_AMOUNTS, json!({ "action": "delete_month", "month": NOV }));
    assert_eq!(state(&app, "2026-10")["months"][0], "2026-10");
    tool(&app, EDIT_TODOS, json!({ "action": "add_todos", "todos": [{ "title": "가" }, { "title": "나" }] })).unwrap();
    let ids: Vec<Value> = state(&app, NOV)["todos"].as_array().unwrap().iter().map(|t| t["id"].clone()).collect();
    tool(&app, EDIT_TODOS, json!({ "action": "update_todos", "todos": [{ "id": ids[0], "done": true }] })).unwrap();
    assert_eq!(state(&app, NOV)["todos"][1]["done"], true);
    allowed(&app, EDIT_TODOS, json!({ "action": "delete_todos", "ids": ids }));
    allowed(&app, SETTINGS, json!({ "action": "change_settings", "old_days": 30 }));
    assert!(tool(&app, SETTINGS, json!({ "action": "change_settings", "currency": "USD" })).unwrap_err().contains("KRW"));
    let (card, _) = allowed(&app, SAMPLE, json!({ "action": "clear_sample" }));
    assert_eq!(card["title"], "예시 지우기");
    assert_eq!(state(&app, NOV)["empty"], true);
    assert!(tool(&app, SAMPLE, json!({ "action": "load_sample" })).is_ok());
}

#[test]
fn tools_read_what_the_screen_shows() {
    let app = november();
    let read = |name: &str, args: Value| tools::call(&app, &format!("business_overview_{name}"), &args, None, false).unwrap();
    let o = read("overview", json!({}));
    assert_eq!((&o["result"]["profit"]["operating_profit"], &o["result"]["profit"]["change_percent"]), (&json!(5_300_000), &json!(-48.5)));
    assert_eq!(o["summary"], call(&app, "summary", json!({ "month": NOV }))["text"]);
    let p = read("profit", json!({ "from": "2026-10", "to": NOV, "group": "sales" }));
    assert_eq!((&p["result"]["sales"]["sum"], &p["result"]["cogs"]), (&json!(193_000_000), &Value::Null));
    assert_eq!(read("receivables", json!({ "customer": "호텔" }))["result"]["customers"][0]["balance"], 8_500_000);
    let low = read("stock", json!({ "only": "low" }))["result"]["products"].clone();
    assert_eq!((low.as_array().unwrap().len(), &low[0]["quantity"], &low[0]["short_by"]), (1, &json!(14), &json!(11)));
    answers(&app, json!({ "summary": "의자가 모자라요.", "acts": [act("잘 팔렸어요.")] }));
    assert_eq!(read("look", json!({}))["result"]["acts"][0]["title"], "의자부터 채우기");
    assert_eq!(state(&app, NOV)["look"]["summary"], "의자가 모자라요.");
}

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let app = App::test("en", TODAY);
    let server = Server(app.clone());
    let init = server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } })).unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    assert!(server.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
    let names = |outside| contract::list(outside).iter().map(|t| t["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert!(contract::list(true).iter().all(|t| t["ask"].is_null()));
    assert_eq!((names(true).len(), names(false).len()), (10, 14));
    assert!(server.call(SAMPLE, &json!({ "action": "load_sample" }))["isError"].is_null());
    assert_eq!(server.call(SAMPLE, &json!({ "action": "clear_sample" }))["isError"], true);
    assert_eq!(server.call("business_overview_look", &json!({}))["isError"], true);
    assert_eq!(server.call(SAMPLE, &json!({ "action": "load_sample" }))["isError"], true);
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

fn said(kind: &str, header: i64, columns: &[&str], lines: Vec<Value>) -> Value {
    let cols: Vec<Value> = columns.iter().enumerate().map(|(n, m)| {
        let (means, month) = m.split_once(' ').unwrap_or((m, ""));
        json!({ "col": n + 1, "means": means, "month": month, "group": "" })
    }).collect();
    json!({ "tables": [{ "block": 1, "kind": kind, "header": header, "unit": 1, "style": "1,234.5", "month": "", "as_of": "", "group": "", "columns": cols, "lines": lines }], "sentences": [], "renamed": [] })
}

fn as_said(line: i64, role: &str, group: &str, of: &str) -> Value {
    json!({ "line": line, "role": role, "group": group, "of": of })
}

#[test]
fn finds_the_quantity_the_model_took_for_an_amount() {
    let app = App::test("ko", TODAY);
    for columns in [["item", "value", "amount"], ["item", "amount", "value"], ["product", "quantity", "value"]] {
        let mut answer = said("stock", 2, &columns, vec![as_said(5, "total", "", "stock")]);
        answer["tables"][0]["as_of"] = json!("2022-03-31");
        answers(&app, answer);
        let d = read_text(&app, "재고현황 2022-03-31 기준\n품목명\t재고수량\t재고금액\n무선마우스\t120\t3,600,000\n키보드\t80\t6,400,000\n합계\t\t10,000,000");
        let card = &d["cards"][0];
        assert_eq!((&card["month"], &card["sum"], &card["rows"][0]["qty"], &card["checks"][0]["ok"]), (&json!("2022-03"), &json!(10_000_000), &json!(120_000), &json!(true)), "{columns:?}");
        call(&app, "draft.drop", json!({}));
    }
}

#[test]
fn splits_a_comma_table_under_a_title() {
    let cells = |text: &str| reader::rows(text, false).into_iter().map(|r| r.cells.len()).collect::<Vec<_>>();
    assert_eq!(cells("거래처별 미수금 2022년 4월 30일 기준\n거래처,잔액,발생일\n나래상사,2000000,2022-04-20\n새거래처,500000,2022-04-25\n합계,2500000,"), [1, 3, 3, 3, 3]);
    assert_eq!(cells("미수금, 4월 30일 기준 (단위: 1,000원)\n거래처,잔액,발생일\n나래상사,\"2,000,000\",2022-04-20\n합계,2000000\n부가세 포함"), [1, 3, 3, 2, 1]);
    assert_eq!(cells("책상, 47,500,000\n의자, 1,200,000"), [1, 1]);
    assert_eq!(cells("이번 달 매출은 1억이에요\n인원은 7명, 퇴사는 없어요\n임차료는 그대로예요"), [1, 1, 1]);
}

#[test]
fn leaves_out_the_column_that_adds_up_the_months() {
    let app = App::test("ko", TODAY);
    let lines = || vec![as_said(2, "item", "sales", ""), as_said(3, "item", "cogs", ""), as_said(4, "total", "", "gross")];
    answers(&app, said("amounts", 1, &["item", "amount 2022-01", "amount 2022-02", "amount"], lines()));
    let d = read_text(&app, "계정명\t2022년 1월\t2022년 2월\t집계\n매출액\t50,000\t52,000\t102,000\n매출원가\t30,000\t31,000\t61,000\n매출총이익\t20,000\t21,000\t41,000");
    let heads: Vec<(&str, i64)> = d["cards"].as_array().unwrap().iter().map(|c| (c["month"].as_str().unwrap(), c["sum"].as_i64().unwrap())).collect();
    assert_eq!(heads, [("2022-01", 50_000), ("2022-01", 30_000), ("2022-02", 52_000), ("2022-02", 31_000)]);
    assert!(d["checks"].as_array().unwrap().iter().all(|c| c["ok"] == true) && d["checks"].as_array().unwrap().len() == 2);
    call(&app, "apply", json!({ "cards": d["cards"] }));

    // By group instead of by month: only the sum tells.
    let mut answer = said("amounts", 1, &["date", "amount", "amount", "amount"], vec![]);
    answer["tables"][0]["columns"][1]["group"] = json!("sales");
    answer["tables"][0]["columns"][2]["group"] = json!("other");
    answers(&app, answer);
    let d = read_text(&app, "월\t매출\t임차료\t계\n2022-04\t500\t100\t600\n2022-05\t700\t100\t800");
    assert_eq!(d["cards"].as_array().unwrap().len(), 4, "{d:#}");
}

#[test]
fn takes_the_last_day_of_a_period() {
    let today = day::read(TODAY).unwrap();
    let end = |s: &str, lang: &str| day::period(s, lang, today).map(|(_, d)| day::write(d));
    for (text, lang, want) in [
        ("2022/01/01 ~ 2022/03/31", "ko", "2022-03-31"), ("조회기간: 2022년 1월 1일(토)부터 2022년 3월 31일(목)까지", "ko", "2022-03-31"), ("2022-01-01~03-31 기준", "ko", "2022-03-31"), ("2022.01.01-2022.03.31", "ko", "2022-03-31"),
        ("2022년 1월 ~ 3월", "ko", "2022-03-31"), ("01/02/2022 - 31/03/2022", "fr", "2022-03-31"), ("2026-12-01 ~ 2026-12-31", "ko", TODAY),
    ] {
        assert_eq!(end(text, lang).as_deref(), Some(want), "{text}");
    }
    for text in ["2022-03-31 기준", "재고 - 2022-03-31", "2022년 3월", "02-1234-5678", "A ~ B"] {
        assert_eq!(end(text, "ko"), None, "{text}");
    }
    let app = App::test("ko", TODAY);
    answers(&app, said("receivables", 2, &["customer", "balance", "date"], vec![as_said(5, "total", "", "receivables")]));
    let d = read_text(&app, "2022/01/01 ~ 2022/03/31\n거래처명\t잔액\t최종거래일\n나래상사\t200,000\t2022/03/15\n새봄무역\t47,000\t-\n합계\t247,000\t");
    let card = &d["cards"][0];
    assert_eq!((&card["as_of"], &card["sum"], &card["bad"], &card["checks"][0]["ok"], &card["rows"][1]["bad"]), (&json!("2022-03-31"), &json!(247_000), &Value::Null, &json!(true), &Value::Null));
}

#[test]
fn asks_only_for_the_day_of_a_balance() {
    let app = App::test("ko", TODAY);
    answers(&app, said("receivables", 2, &["customer", "balance", "oldest"], vec![as_said(5, "total", "", "receivables")]));
    let d = read_text(&app, "거래처별 미수금\n거래처명\t잔액\t최종거래일\n나래상사\t200,000\t2022/03/15\n새봄무역\t47,000\t2022/02/10\n합계\t247,000\t");
    let mut cards = d["cards"].clone();
    assert_eq!((&cards[0]["bad"], &cards[0]["sum"], &cards[0]["checks"][0]["ok"]), (&json!("bad.no_as_of"), &json!(247_000), &json!(true)));
    assert!(cards[0]["rows"].as_array().unwrap().iter().all(|r| r["bad"].is_null()));
    cards[0]["as_of"] = json!("2022-03-31");
    let card = call(&app, "draft.update", json!({ "cards": cards }))["draft"]["cards"][0].clone();
    assert_eq!((&card["bad"], &card["month"], &card["checks"][0]["ok"]), (&Value::Null, &json!("2022-03"), &json!(true)));
}

/// What a panel held before it was changed. The rows of the screen have the same names.
fn boxes(row: &Value, keys: &[&str]) -> Value {
    keys.iter().map(|k| (k.to_string(), if row[*k].is_null() { json!("") } else { row[*k].clone() })).collect::<serde_json::Map<_, _>>().into()
}

fn with(was: &Value, more: Value) -> Value {
    let mut out = was.clone();
    out.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    out["was"] = was.clone();
    out
}

#[test]
fn never_saves_over_what_changed_meanwhile() {
    let app = App::test("ko", TODAY);
    have(&app, NOV, "의자", "28", "1,000", "", "20");
    owe(&app, NOV, "가", "100", "2026-11-01");
    let stock = |app: &App| state(app, NOV)["stock"]["rows"][0].clone();
    let keys = ["name", "qty_text", "price_text", "amount_text", "safety_text", "not_stock"];
    let was = boxes(&stock(&app), &keys);
    let id = stock(&app)["id"].clone();
    // Someone else counts 25 while the panel is open.
    call(&app, "stock.save", with(&was, json!({ "month": NOV, "id": id, "qty_text": "25" })));
    let mine = with(&was, json!({ "month": NOV, "id": id, "safety_text": "21" }));
    assert_eq!(call(&app, "stock.save", mine), json!({ "stale": true }));
    assert_eq!((&stock(&app)["qty_text"], &stock(&app)["safety_text"]), (&json!("25"), &json!("20")));
    call(&app, "stock.save", with(&boxes(&stock(&app), &keys), json!({ "month": NOV, "id": id, "safety_text": "21" })));
    assert_eq!((&stock(&app)["qty_text"], &stock(&app)["safety_text"]), (&json!("25"), &json!("21")));

    let typed = |was: &str| call(&app, "item.set", json!({ "name": "의자", "safety_text": "30", "was_safety": was }));
    assert_eq!((typed("20"), &stock(&app)["safety_text"]), (json!({ "stale": true }), &json!("21")));
    assert_eq!((typed("21"), &stock(&app)["safety_text"]), (json!({}), &json!("30")));
    call(&app, "item.set", json!({ "name": "의자", "safety_text": "3000" }));
    assert_eq!((typed("3000"), &stock(&app)["safety_text"]), (json!({}), &json!("30")), "what was typed before is not written as the box shows it");
    assert_eq!((typed(""), typed("x")), (json!({ "stale": true }), json!({ "stale": true })));

    let row = state(&app, NOV)["receivables"]["rows"][0].clone();
    let was = boxes(&row, &["name", "balance_text", "oldest"]);
    let save = with(&was, json!({ "month": NOV, "id": row["id"], "balance_text": "90" }));
    call(&app, "receivable.save", save.clone());
    assert_eq!(call(&app, "receivable.save", save.clone()), json!({ "stale": true }));
    call(&app, "receivable.delete", json!({ "month": NOV, "id": row["id"] }));
    assert_eq!(call(&app, "receivable.save", save), json!({ "stale": true }));

    let id = call(&app, "todo.add", json!({ "title": "전화", "body": "", "month": NOV }))["id"].clone();
    let save = with(&json!({ "title": "전화", "body": "" }), json!({ "id": id, "body": "오늘" }));
    assert_eq!(call(&app, "todo.update", save.clone()), json!({}));
    assert_eq!(call(&app, "todo.update", save), json!({ "stale": true }));

    month(&app, NOV, json!({ "sales": { "책상": 100 }, "cogs": "none" }));
    let was = call(&app, "month.get", json!({ "month": NOV }));
    month(&app, NOV, json!({ "sales": { "책상": 100, "의자": 50 }, "cogs": "none" }));
    let mut save = json!({ "month": NOV, "groups": was["groups"], "people_text": "7", "was": was });
    assert_eq!(call(&app, "month.save", save.clone()), json!({ "stale": true }));
    save["was"] = call(&app, "month.get", json!({ "month": NOV }));
    assert_eq!(call(&app, "month.save", save), json!({ "month": NOV }));
}
