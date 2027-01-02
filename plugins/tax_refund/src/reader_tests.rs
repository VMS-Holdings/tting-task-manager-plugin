//! What comes out of pasted text, with an answer put in the model's place and without one.
use crate::amount::{Is, mask, scan};
use crate::app::App;
use crate::calc_tests::data;
use crate::model::Data;
use crate::reader;
use crate::rpc::lock;
use crate::rules::Words;
use serde_json::{Value, json};
use std::sync::Arc;

fn read(app: &App, d: &Data, text: &str) -> Value {
    reader::read(app, d, text).unwrap_or_else(|e| panic!("{e:?}"))
}

fn by_rules(lang: &str, text: &str) -> Value {
    let out = read(&App::test(lang), &Data::default(), text);
    assert_eq!(out["by"], "rules");
    out
}

/// Reads `text` with `answer` in place of the app's model.
fn answered(d: &Data, text: &str, answer: Value) -> Value {
    let app = App::test("ko");
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| Ok(json!({ "value": answer }))));
    read(&app, d, text)
}

fn sample() -> String {
    App::test("ko").env().texts.t("ko", "sample.text", &[])
}

/// Category, amount, refund, months, and whether the months are a guess.
fn spends(out: &Value) -> Vec<(String, i64, i64, i64, i64, bool)> {
    let n = |v: &Value| v.as_i64().unwrap_or(-1);
    let row = |i: &Value| {
        let v = &i["value"];
        (v["category"].as_str().unwrap_or("?").to_string(), n(&v["amount"]), n(&v["refunded"]), n(&v["from"]), n(&v["to"]), i["guessed"] == json!(["from", "to"]))
    };
    out["items"].as_array().unwrap().iter().filter(|i| i["type"] == "spend").map(row).collect()
}

fn reasons(out: &Value) -> Vec<(i64, String)> {
    out["left"].as_array().unwrap().iter().map(|x| (x["line"].as_i64().unwrap(), x["reason"].as_str().unwrap().to_string())).collect()
}

fn unread(out: &Value) -> Vec<i64> {
    out["unread"].as_array().unwrap().iter().map(|x| x["line"].as_i64().unwrap()).collect()
}

fn is_sample(out: &Value) {
    let want = [
        ("rent", 6_600_000, 0, 1, 12, false),
        ("card_debit", 382_000, 0, 11, 11, false),
        ("card_transit", 64_000, 0, 12, 12, false),
        ("glasses", 180_000, 0, 3, 3, false),
        ("medical", 2_100_000, 400_000, 7, 7, false),
        ("pension_saving", 300_000, 0, 12, 12, false),
        ("housing_sub", 1_200_000, 0, 1, 12, true),
    ];
    assert_eq!(spends(out), want.map(|w| (w.0.to_string(), w.1, w.2, w.3, w.4, w.5)));
    assert_eq!(reasons(out), [(9, "not_deductible".into()), (10, "not_deductible".into())]);
    assert_eq!(out["unread"], json!([]));
    for i in out["items"].as_array().unwrap() {
        assert_eq!((&i["check"], &i["on"], &i["value"]["person"]), (&json!([]), &json!(true), &json!(0)), "{i}");
    }
}

fn spend(lines: Value, category: &str, amount: i64, from: i64, to: i64) -> Value {
    json!({ "lines": lines, "type": "spend", "guessed": [], "job": null, "side": null, "family": null,
        "spend": { "category": category, "title": category, "amount": amount, "from_month": from, "to_month": to, "person": "me", "refunded": null } })
}

const SLIP: &str = "11월 급여명세서\n기본급 3,800,000\n식대 200,000 (비과세)\n국민연금 180,500\n건강보험 136,610\n장기요양 17,950\n고용보험 34,200\n소득세 195,960\n지방소득세 19,590";

fn slip_job(name: &str, lines: Value, month: i64) -> Value {
    json!({ "lines": lines, "type": "job", "guessed": [], "job": { "name": name, "match_id": null, "from_month": month, "to_month": month, "pay_kind": "month", "pay": 3_800_000, "bonus": 0, "held_kind": "month",
        "pension": 180_500, "health": 154_560, "employment": 34_200, "income_tax": 195_960, "local_tax": 19_590 } })
}

fn is_slip(out: &Value) {
    let items = out["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "{out}");
    let (i, v) = (&items[0], &items[0]["value"]);
    assert_eq!([&v["pay"], &v["bonus"], &v["pension"], &v["health"], &v["employment"], &v["income_tax"], &v["local_tax"]].map(Value::as_i64), [Some(3_800_000), None, Some(180_500), Some(154_560), Some(34_200), Some(195_960), Some(19_590)]);
    assert_eq!((&v["pay_kind"], &v["held_kind"], &v["from"], &v["to"], &v["name"]), (&json!("month"), &json!("month"), &json!(1), &json!(12), &json!("월급")));
    assert_eq!((&i["guessed"], &i["check"], unread(out).len(), reasons(out).len()), (&json!(["from", "name", "to"]), &json!([]), 0, 0), "{out}");
}

#[test]
fn the_sample_text_without_the_model() {
    let out = by_rules("ko", &sample());
    is_sample(&out);
    let titles: Vec<&str> = out["items"].as_array().unwrap().iter().map(|i| i["value"]["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["월세", "체크카드", "대중교통", "내 안경 맞춤", "새봄치과 임플란트", "연금저축", "청약저축"]);
    assert_eq!((&out["items"][0]["key"], &out["items"][0]["lines"], &out["items"][0]["source"]), (&json!("p1"), &json!([2]), &json!("월세 55만원씩 12개월")));
}

#[test]
fn the_sample_text_with_the_model() {
    let mut dentist = spend(json!([6]), "medical", 2_100_000, 7, 7);
    dentist["spend"]["refunded"] = json!(400_000);
    let answer = json!({
        "items": [spend(json!([2]), "rent", 6_600_000, 1, 12), spend(json!([3]), "card_debit", 382_000, 11, 11), spend(json!([4]), "card_transit", 64_000, 12, 12), spend(json!([5]), "glasses", 180_000, 3, 3),
            dentist, spend(json!([7]), "pension_saving", 300_000, 12, 12), spend(json!([8]), "housing_sub", 1_200_000, 1, 12)],
        "ignored": [{ "line": 1, "reason": "unreadable" }, { "line": 9, "reason": "not_deductible" }, { "line": 10, "reason": "not_deductible" }],
    });
    let out = answered(&Data::default(), &sample(), answer);
    assert_eq!(out["by"], "model");
    is_sample(&out);
}

#[test]
fn a_payslip() {
    is_slip(&by_rules("ko", SLIP));
    is_slip(&answered(&Data::default(), SLIP, json!({ "items": [slip_job("", json!([1, 2, 3, 4, 5, 6, 7, 8, 9]), 11)], "ignored": [] })));
    is_slip(&by_rules("ko", "급여명세서 기본급 3,800,000 식대 200,000 (비과세) 국민연금 180,500 건강보험 136,610 장기요양 17,950 고용보험 34,200 소득세 195,960 지방소득세 19,590"));
    let with = |title: &str| {
        let text = format!("{title} 급여명세서\n입사일 2020-03-02\n{}", SLIP.split_once('\n').unwrap().1);
        answered(&Data::default(), &text, json!({ "items": [slip_job("", json!([1, 2, 3, 4, 5, 6, 7, 8, 9, 10]), 11)], "ignored": [] }))["items"].as_array().unwrap().len()
    };
    assert_eq!((with("11월"), with("2026년 11월"), with("2025년 11월")), (1, 1, 0));
    let more = by_rules("ko", &format!("별숲문구 {SLIP}\n공제합계 584,810\n실수령액 3,415,190\n\n병원 3만원"));
    assert_eq!((&more["items"][0]["value"]["name"], reasons(&more)), (&json!("별숲문구"), vec![(10, "sum".into()), (11, "sum".into())]));
    assert_eq!(spends(&more), [("medical".into(), 30_000, 0, 1, 12, true)]);
}

#[test]
fn payslips_of_one_company_are_one_job() {
    let other = SLIP.replace("11월", "10월").replace("3,800,000", "3,600,000");
    let text = format!("별숲문구 {other}\n\n별숲문구 {SLIP}");
    let mut first = slip_job("별숲문구", json!([1, 2, 3, 4, 5, 6, 7, 8, 9]), 10);
    first["job"]["pay"] = json!(3_600_000);
    let answer = json!({ "items": [first, slip_job("별숲 문구", json!([11, 12, 13, 14, 15, 16, 17, 18, 19]), 11)], "ignored": [] });
    for out in [by_rules("ko", &text), answered(&Data::default(), &text, answer)] {
        assert_eq!(out["items"].as_array().unwrap().len(), 1, "{out}");
        let i = &out["items"][0];
        assert_eq!((&i["value"]["pay"], &i["value"]["pension"], &i["computed"], &i["check"]), (&json!(3_700_000), &json!(180_500), &json!(["pay"]), &json!([])));
        assert_eq!((&i["value"]["from"], &i["value"]["to"], i["lines"].as_array().unwrap().len()), (&json!(1), &json!(12), 18));
    }
    let year: Vec<String> = (1..=12).map(|m| SLIP.replace("11월", &format!("{m}월"))).collect();
    let out = by_rules("ko", &year.join("\n"));
    let i = &out["items"][0];
    assert_eq!((&i["value"]["pay"], &i["value"]["pay_kind"], &i["value"]["held_kind"], &i["value"]["income_tax"], &i["guessed"]), (&json!(45_600_000), &json!("total"), &json!("total"), &json!(2_351_520), &json!(["name"])));
    // Two companies stay two jobs.
    let two = by_rules("ko", &format!("별숲문구 {SLIP}\n달빛상사 {SLIP}"));
    assert_eq!(two["items"].as_array().unwrap().len(), 2);
}

#[test]
fn side_income_is_worked_back_from_what_was_received() {
    let text = "디자인 외주 3/12 1,450,500원 입금 (3.3% 떼고)";
    let side = |gross: Value, net: Value| {
        let out = answered(&Data::default(), text, json!({ "items": [{ "lines": [1], "type": "side", "side": { "name": "디자인 외주", "month": 3, "gross": gross, "net": net } }], "ignored": [] }));
        let i = out["items"][0].clone();
        (i["value"]["gross"].as_i64(), i["value"]["month"].as_i64(), i["computed"].clone(), i["check"].clone(), i["guessed"].clone())
    };
    let right = (Some(1_500_000), Some(3), json!(["gross"]), json!([]), json!([]));
    assert_eq!(side(json!(null), json!(1_450_500)), right);
    assert_eq!(side(json!(1_500_000), json!(1_450_500)), right);
    assert_eq!(side(json!(1_600_000), json!(1_450_500)).3, json!(["gross"]));
    // Words alone do not tell income: the line is shown as it is.
    let out = by_rules("ko", text);
    assert_eq!((unread(&out), &out["unread"][0]["refund"], out["items"].as_array().unwrap().len()), (vec![1], &json!(false), 0));
}

#[test]
fn a_family_member() {
    let text = "아버지 1953년생, 장애 있음, 소득 없음";
    let family = |born: i64| json!({ "items": [{ "lines": [1], "type": "family", "family": { "relation": "parent", "name": "", "birth_year": born, "disabled": true, "low_income": true } }], "ignored": [] });
    let out = answered(&Data::default(), text, family(1953));
    let i = &out["items"][0];
    assert_eq!(i["value"], json!({ "relation": "parent", "name": "", "birth_year": 1953, "disabled": true, "low_income": "yes", "claimed": "unknown", "born": "no", "docs": [] }));
    assert_eq!(i["check"], json!([]));
    assert_eq!(answered(&Data::default(), text, family(1954))["items"][0]["check"], json!(["birth_year"]));
    assert_eq!(answered(&Data::default(), text, family(1853))["items"][0]["value"]["birth_year"], Value::Null);
    let out = by_rules("ko", &format!("{text}\n병원 3만원"));
    assert_eq!((unread(&out), spends(&out).len()), (vec![1], 1));
}

#[test]
fn what_is_not_of_this_year_or_not_deductible() {
    let old = json!({ "items": [spend(json!([1]), "rent", 550_000, 12, 12)], "ignored": [] });
    for text in ["작년 12월 월세 55만원", "2025년 12월 월세 55만원", "25년 12월 월세 55만원", "2025-12-05 월세 55만원"] {
        for out in [by_rules("ko", text), answered(&Data::default(), text, old.clone())] {
            assert_eq!((spends(&out).len(), reasons(&out)), (0, vec![(1, "other_year".into())]), "{text}");
        }
    }
    let out = by_rules("ko", "교회 헌금 매달 5만원");
    assert_eq!(spends(&out), [("religious".into(), 600_000, 0, 1, 12, true)]);
    let dinner = answered(&Data::default(), "어제 저녁 32,000원", json!({ "items": [], "ignored": [{ "line": 1, "reason": "not_deductible" }] }));
    assert_eq!((spends(&dinner).len(), reasons(&dinner)), (0, vec![(1, "not_deductible".into())]));
    let out = by_rules("ko", "어제 저녁 32,000원");
    assert_eq!((spends(&out).len(), unread(&out)), (0, vec![1]));
}

#[test]
fn a_wrong_answer_does_not_get_through() {
    let text = "11월 체크카드 38만 2천원\n병원 3만원\n\n실손보험에서 2만원 받음";
    let read = |items: Value| answered(&Data::default(), text, json!({ "items": items, "ignored": [] }));
    // Lines that are not there, and an empty one.
    let out = read(json!([spend(json!([0, 9, 3]), "medical", 30_000, 1, 12), spend(json!([1, 77]), "card_debit", 382_000, 11, 11)]));
    assert_eq!((spends(&out).len(), &out["items"][0]["lines"], unread(&out)), (1, &json!([1]), vec![2, 4]));
    assert_eq!((&out["unread"][0]["refund"], &out["unread"][1]["refund"]), (&json!(false), &json!(true)));
    // A type and a category of its own.
    let mut odd = spend(json!([1]), "card_debit", 382_000, 11, 11);
    odd["type"] = json!("loan");
    assert_eq!(unread(&read(json!([odd]))), [1, 2, 4]);
    assert_eq!(read(json!([spend(json!([1]), "lottery", 382_000, 11, 11)]))["items"][0]["value"]["category"], Value::Null);
    // Amounts: made up, below zero, too big. Months: turned round.
    assert_eq!(read(json!([spend(json!([1]), "card_debit", 999_000, 11, 11)]))["items"][0]["check"], json!(["amount"]));
    assert_eq!(read(json!([spend(json!([1]), "card_debit", -5, 11, 11)]))["items"][0]["value"]["amount"], Value::Null);
    let big = read(json!([spend(json!([1]), "card_debit", 10_000_000_001, 11, 11)]));
    assert_eq!(big["items"][0]["value"]["amount"], json!(10_000_000_001_i64));
    assert!(by_rules("ko", "병원 99999999억원씩 12개월")["items"][0]["value"]["amount"].as_i64().unwrap() > crate::model::TOP);
    assert_eq!(spends(&read(json!([spend(json!([1]), "card_debit", 382_000, 11, 3)])))[0], ("card_debit".into(), 382_000, 0, 1, 12, true));
    // Someone who is not there, and a refund taken for a spending.
    let mut other = spend(json!([2]), "medical", 30_000, 1, 12);
    other["spend"]["person"] = json!("id:5");
    let out = read(json!([other, spend(json!([4]), "medical", 20_000, 1, 12)]));
    assert_eq!((&out["items"][0]["value"]["person"], &out["items"][0]["guessed"], spends(&out).len()), (&json!(0), &json!(["from", "person", "to"]), 1));
    // Not a list: the words read it.
    for answer in [json!({ "items": "none" }), json!([]), Value::Null] {
        let out = answered(&Data::default(), text, answer);
        assert_eq!((&out["by"], spends(&out).len(), unread(&out)), (&json!("rules"), 2, vec![4]));
    }
}

#[test]
fn a_monthly_price_left_as_it_is_gets_a_mark() {
    let read = |text: &str, amount: i64| answered(&Data::default(), text, json!({ "items": [spend(json!([1]), "rent", amount, 1, 12)], "ignored": [] }))["items"][0]["check"].clone();
    assert_eq!(read("월세 매달 55만원", 550_000), json!(["amount"]));
    assert_eq!(read("월세 매달 55만원", 6_600_000), json!([]));
    assert_eq!(read("월세 12개월 660만원", 6_600_000), json!([]));
    let out = answered(&Data::default(), "월세 55만원씩 8개월", json!({ "items": [spend(json!([1]), "rent", 4_400_000, 1, 12)], "ignored": [] }));
    assert_eq!(spends(&out), [("rent".into(), 4_400_000, 0, 1, 8, true)]);
}

#[test]
fn someone_only_named_in_a_spending_is_not_a_family_member() {
    let mother = json!({ "lines": [1], "type": "family", "family": { "relation": "parent", "name": "", "birth_year": null, "disabled": false, "low_income": null } });
    let mut aid = spend(json!([1]), "medical", 1_800_000, 1, 12);
    aid["spend"]["person"] = json!("line:1");
    let out = answered(&Data::default(), "어머니 보청기 180만원", json!({ "items": [mother.clone(), aid], "ignored": [] }));
    assert_eq!((out["items"].as_array().unwrap().len(), &out["items"][0]["value"]["person"], &out["items"][0]["guessed"]), (1, &json!(0), &json!(["from", "person", "to"])));
    let out = answered(&Data::default(), "어머니", json!({ "items": [mother], "ignored": [] }));
    assert_eq!(out["items"].as_array().unwrap().len(), 1);
}

#[test]
fn people_are_tied_to_the_family() {
    let d = data(json!({ "family": [{ "relation": "child", "birth_year": 2004 }] }));
    let mut fee = spend(json!([1]), "tuition", 3_000_000, 3, 3);
    fee["spend"]["person"] = json!("id:1");
    let mut pills = spend(json!([3]), "medical", 50_000, 4, 4);
    pills["spend"]["person"] = json!("line:2");
    let mother = json!({ "lines": [2], "type": "family", "family": { "relation": "parent", "name": "", "birth_year": 1959, "disabled": false, "low_income": null } });
    let out = answered(&d, "3월 딸 등록금 300만원\n어머니 1959년생\n4월 어머니 약국 5만원", json!({ "items": [fee, pills, mother], "ignored": [] }));
    let v = |n: usize, k: &str| out["items"][n]["value"][k].clone();
    assert_eq!((v(0, "person"), v(0, "stage"), v(1, "person"), v(2, "low_income")), (json!(1), json!("univ"), json!("p3"), json!("unknown")));
    let job = json!({ "lines": [1], "type": "job", "job": { "name": "", "match_id": 1, "from_month": null, "to_month": null, "pay_kind": "annual", "pay": 48_000_000, "held_kind": "total" } });
    let d = data(json!({ "jobs": [{ "name": "별숲문구", "pay": 1 }] }));
    let out = answered(&d, "올해 연봉 4,800만", json!({ "items": [job], "ignored": [] }));
    assert_eq!((&out["items"][0]["value"]["name"], &out["items"][0]["guessed"], &out["items"][0]["match_id"]), (&json!("별숲문구"), &json!(["from", "name", "to"]), &json!(1)));
}

#[test]
fn a_left_out_line_becomes_a_spending() {
    let app = App::test("ko");
    let i = reader::line(&app, 7, "작년 12월 월세 55만원 900101-1234567");
    assert_eq!((&i["key"], &i["type"], &i["lines"], &i["source"]), (&json!("line7"), &json!("spend"), &json!([7]), &json!("작년 12월 월세 55만원 ****")));
    assert_eq!((&i["value"]["category"], &i["value"]["amount"], &i["value"]["from"]), (&json!("rent"), &json!(550_000), &json!(12)));
    let i = reader::line(&app, 2, "친구 선물");
    assert_eq!((&i["value"]["category"], &i["value"]["amount"], &i["value"]["title"]), (&Value::Null, &Value::Null, &json!("친구 선물")));
}

#[test]
fn text_of_other_languages() {
    let d = |lang: &str, line: &str| {
        let texts = App::test(lang).env().texts;
        let words = Words::new(&texts, lang);
        crate::rules::Line::new(line, &words).won().iter().map(|w| w.value).collect::<Vec<_>>()
    };
    for (lang, line, won) in [("en", "Rent 550,000 won x 12 months", 550_000), ("en", "pharmacy 55k", 55_000), ("ja", "家賃 55万ウォン", 550_000), ("zh-Hans", "房租 3千韩元", 3_000), ("zh-Hans", "房租 2萬", 20_000), ("es", "alquiler 550 mil wones", 550_000), ("es", "1.234.567 wones", 1_234_567), ("fr", "loyer 550 000 wons", 550_000), ("pt-BR", "aluguel 1,5 milhão de wons", 1_500_000)] {
        assert_eq!(d(lang, line), [won], "{line}");
    }
}

/// The rules hold for any language whose file has its own words in the same places.
#[test]
fn the_words_of_another_language() {
    let dir = std::env::temp_dir().join(format!("tax_refund-words-{}", crate::day::now_ms()));
    std::fs::create_dir_all(dir.join("locales")).unwrap();
    std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/locales/ko.json"), dir.join("locales/ko.json")).unwrap();
    let words = json!({
        "months": "January/Jan|February/Feb|March/Mar|April/Apr|May|June/Jun|July/Jul|August/Aug|September/Sep|October/Oct|November/Nov|December/Dec",
        "for_months": "months|month", "monthly": "every month|each month|a month|monthly", "received": "back|refunded|reimbursed", "other_year": "last year|next year", "insurer": "insurance|insurer",
        "left_out": "wedding gift|subscription to|streaming", "rent": "rent", "pension_saving": "pension savings", "housing_sub": "housing subscription", "glasses": "glasses", "medical": "dental|hospital", "card_transit": "public transport", "card_debit": "debit card",
    });
    std::fs::write(dir.join("locales/en.json"), json!({ "words": words, "note_words": { "born_in": "born in|born" } }).to_string()).unwrap();
    let app = App::test("en");
    app.handle("activate", &json!({ "host": { "data_dir": dir, "dir": dir, "lang": "en" } })).unwrap();
    let text = "Notes on 2026 spending\nRent 550,000 won x 12 months\nNovember debit card 382,000 won\nPublic transport in December, 64,000 won\nGot my glasses in March, 180,000 won\nSaebom Dental implant 7/14 2,100,000 won, 400,000 won back from insurance\nPut 300,000 won more in pension savings in December\nHousing subscription savings 100,000 won every month\nFriend's wedding gift 100,000 won\nVideo streaming 13,500 won a month";
    is_sample(&read(&app, &Data::default(), text));
    let more = read(&app, &Data::default(), "Rent last year 550,000 won\nParent, apparent\nGlasses for Ann born 2015, 90k won in May\n월세 55만원씩 12개월\nInsurance paid back 400,000 won");
    assert_eq!((spends(&more), unread(&more)), (vec![("glasses".into(), 90_000, 0, 5, 5, false), ("rent".into(), 6_600_000, 0, 1, 12, false)], vec![5]));
    assert_eq!((reasons(&more), &more["unread"][0]["refund"]), (vec![(1, "other_year".into())], &json!(true)));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn numbers_people_write() {
    let texts = App::test("ko").env().texts;
    let words = Words::new(&texts, "ko");
    let won = |text: &str| scan(text, &words).into_iter().filter_map(|t| if let Is::Won { value, .. } = t.is { Some(value) } else { None }).collect::<Vec<_>>();
    for (text, value) in [
        ("382,000", 382_000), ("38만 2천원", 382_000), ("210만원", 2_100_000), ("1.2억", 120_000_000), ("4,800만", 48_000_000), ("4,800만 원", 48_000_000), ("50000", 50_000), ("50000원씩", 50_000), ("3억 5천만", 350_000_000), ("3만5천", 35_000),
        ("₩12,000", 12_000), ("KRW 9,000", 9_000), ("500원", 500), ("３８만원", 380_000), ("소득세 0", 0), ("99999999999999999999999억", i64::MAX), ("1.234원", 1_234), ("월세 550000에 계약", 550_000), ("-30,000", 30_000),
    ] {
        assert_eq!(won(text), [value], "{text}");
    }
    for text in ["2026년", "3월", "7/14", "12개월", "301호", "3.3%", "2025", "1953년생", "2026-07-14", "$50", "1,500달러", "3명", "5회"] {
        assert_eq!(won(text), [0i64; 0], "{text}");
    }
    let months = |text: &str| crate::rules::Line::new(text, &words).months();
    assert_eq!((months("1~6월"), months("1월부터 10월까지"), months("14/7"), months("2026.3.5"), months("11월 3일")), (vec![1, 6], vec![1, 10], vec![7], vec![3], vec![11]));
}

#[test]
fn rules_multiply_and_find_months() {
    let one = |text: &str| spends(&by_rules("ko", text)).into_iter().next().map(|s| (s.0, s.1, s.3, s.4, s.5));
    for (text, want) in [
        ("월세 55만원씩 8개월", ("rent", 4_400_000, 1, 8, true)),
        ("3월부터 매달 청약 10만원", ("housing_sub", 1_000_000, 3, 12, false)),
        ("3~8월 매달 태권도 15만원", ("academy", 900_000, 3, 8, false)),
        ("1월부터 10월까지 체크카드 420만원", ("card_debit", 4_200_000, 1, 10, false)),
        ("11월 월세 55만원", ("rent", 550_000, 11, 11, false)),
        ("월세 12개월 660만원", ("rent", 6_600_000, 1, 12, false)),
        ("IRP에 300만원", ("irp", 3_000_000, 1, 12, true)),
    ] {
        let got = one(text);
        let guessed = text.starts_with("3월부터") || want.4;
        assert_eq!(got.as_ref().map(|g| (g.0.as_str(), g.1, g.2, g.3)), Some((want.0, want.1, want.2, want.3)), "{text}");
        assert_eq!(got.map(|g| g.4), Some(guessed && !text.starts_with("3월부터")), "{text}");
    }
    assert_eq!(unread(&by_rules("ko", "병원 3만원\nIRP 300\n약국 2만원")), [2]);
    let out = by_rules("ko", "9월 지출\n병원 3만원\n\n약국 2만원, 렌즈 5만원\n신용카드 300달러\n보험금 환급 받음");
    assert_eq!(spends(&out)[0], ("medical".into(), 30_000, 0, 9, 9, true));
    assert_eq!((spends(&out)[1].1, spends(&out)[2].1, unread(&out)), (20_000, 50_000, vec![6, 7]));
}

#[test]
fn a_long_text_is_asked_in_parts() {
    let app = App::test("ko");
    let sizes = Arc::new(std::sync::Mutex::new(vec![]));
    let kept = sizes.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |p| {
        let input: Value = serde_json::from_str(p["input"].as_str().unwrap_or_default()).unwrap();
        let lines: Vec<i64> = input["lines"].as_array().unwrap().iter().filter(|l| l["text"] != "").map(|l| l["line"].as_i64().unwrap()).collect();
        lock(&kept).push(input["lines"].as_array().unwrap().len());
        Ok(json!({ "value": { "items": lines.iter().map(|n| spend(json!([n]), "medical", 30_000, 3, 3)).collect::<Vec<_>>(), "ignored": [] } }))
    }));
    let text = vec!["3월 병원 3만원"; 150].join("\n").replacen("3월 병원 3만원\n3월", "3월 병원 3만원\n\n3월", 1);
    let out = read(&app, &Data::default(), &text);
    assert_eq!((out["items"].as_array().unwrap().len(), unread(&out).len(), &out["items"][149]["lines"]), (150, 0, &json!([151])));
    assert!(lock(&sizes).len() == 3 && lock(&sizes).iter().sum::<usize>() == 151);
}

#[test]
fn sizes_and_hidden_numbers() {
    let app = App::test("ko");
    let error = |text: &str| reader::read(&app, &Data::default(), text).unwrap_err().1;
    assert_eq!(error(" \n "), "error.nothing");
    assert_eq!(error(&"가\n".repeat(201)), "error.too_long");
    assert_eq!(error(&"가".repeat(15_001)), "error.too_long");
    assert!(reader::read(&app, &Data::default(), &"가\n".repeat(200)).is_ok());
    for (text, shown) in [
        ("주민번호 900101-1234567", "주민번호 ****"),
        ("계좌 110-234-567890 월세 55만원", "계좌 **** 월세 55만원"),
        ("010-1234-5678", "****"),
        ("승인 1234567890", "승인 ****"),
        ("카드 1234 5678 1234 5678", "카드 ****"),
        ("연봉 1000000000원", "연봉 1000000000원"),
        ("1234567890 ₩5,000", "**** ₩5,000"),
        ("2026-12-20 병원 4000원", "2026-12-20 병원 4000원"),
        ("me@mail.example.com 로", "**** 로"),
    ] {
        assert_eq!(mask(text), shown);
    }
    // Only the hidden text goes out.
    let seen = Arc::new(std::sync::Mutex::new(String::new()));
    let kept = seen.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |p| {
        *lock(&kept) = p["input"].as_str().unwrap_or_default().into();
        Err("off".into())
    }));
    let out = read(&app, &Data::default(), "월세 55만원씩 12개월 110-234-567890");
    assert!(lock(&seen).contains("월세") && !lock(&seen).contains("567890"));
    assert_eq!(out["items"][0]["source"], "월세 55만원씩 12개월 ****");
}

#[test]
fn the_sample_reads_by_rules_in_every_language() {
    for lang in crate::LANGS {
        let text = App::test(lang).env().texts.t(lang, "sample.text", &[]);
        let out = by_rules(lang, &text);
        is_sample(&out);
        assert_eq!(out["left"].as_array().unwrap().len(), 2, "{lang}");
    }
}

#[test]
fn a_line_of_several_things_is_read_piece_by_piece() {
    let words_of = |text: &str| {
        let app = App::test("ko");
        let env = app.env();
        crate::pieces::pasted(text, &crate::rules::Words::new(&env.texts, "ko"))
    };
    for (text, want) in [
        ("신용카드 1,500만원 썼다. 월세 60만원씩 12개월 냈다. 내년 1월에 IRP 300만원 넣을 예정이다.", 3),
        ("프리랜서로 웹디자인 일을 하고 3.3% 떼고 받은 돈이 올해 모두 2,000만원. 작년 수입은 1,800만원.", 2),
        ("신용카드 1,500만원, 월세 60만원씩 12개월", 2),
        ("치과 210만원 냈다. 7월이었다.", 1),
        ("치과에서 210만원 냈다. 실손보험에서 40만원 받았다.", 1),
        ("새봄치과 임플란트 7/14 210만원, 실손보험에서 40만원 받음", 1),
        ("1. 월세 55만원", 1),
        ("2026. 3. 14 병원 3만원", 1),
        ("작년 12월 월세 55만원", 1),
    ] {
        assert_eq!(words_of(text).len(), want, "{text}: {:?}", words_of(text));
    }
    let out = by_rules("ko", "신용카드 1,500만원 썼다. 월세 60만원씩 12개월 냈다. 내년 1월에 IRP 300만원 넣을 예정이다.");
    assert_eq!(spends(&out).iter().map(|s| (s.0.as_str(), s.1)).collect::<Vec<_>>(), [("card_credit", 15_000_000), ("rent", 7_200_000)]);
    assert_eq!((reasons(&out), &out["left"][0]["text"]), (vec![(3, "other_year".into())], &json!("내년 1월에 IRP 300만원 넣을 예정이다.")));
}

#[test]
fn another_year_in_an_unparted_line_takes_only_its_own_amount() {
    let spend = |cat: &str, amount: i64| json!({ "lines": [1], "type": "spend", "spend": { "category": cat, "title": "", "amount": amount, "from_month": 1, "to_month": 12, "person": "me" } });
    let out = answered(&Data::default(), "신용카드 1,500만원 쓰고 내년에 IRP 300만원 넣는다", json!({ "items": [spend("card_credit", 15_000_000), spend("irp", 3_000_000)], "ignored": [] }));
    assert_eq!(spends(&out).iter().map(|s| s.0.as_str()).collect::<Vec<_>>(), ["card_credit"]);
    assert_eq!(out["left"], json!([{ "line": 1, "text": "내년에 IRP 300만원", "reason": "other_year" }]));
}

#[test]
fn people_told_in_one_line_are_told_apart() {
    let person = |relation: &str, called: &str, born: i64| json!({ "lines": [1], "type": "family", "family": { "relation": relation, "name": "", "birth_year": born, "called": called } });
    let fee = |called: &str, amount: i64| json!({ "lines": [1], "type": "spend", "spend": { "category": "tuition", "title": "수업료", "amount": amount, "from_month": 1, "to_month": 12, "person": "line:1", "called": called } });
    let text = "배우자 1990년생 큰애 2012년생 작은애 2015년생 큰애 수업료 100만원 작은애 수업료 80만원";
    let out = answered(&Data::default(), text, json!({ "items": [person("spouse", "배우자", 1990), person("child", "큰애", 2012), person("child", "작은애", 2015), fee("큰애", 1_000_000), fee("작은애", 800_000), fee("", 800_000)], "ignored": [] }));
    let who: Vec<&Value> = out["items"].as_array().unwrap()[3..].iter().map(|i| &i["value"]["person"]).collect();
    assert_eq!(who, [&json!("p2"), &json!("p3"), &json!(0)]);
    assert_eq!(out["items"][5]["guessed"], json!(["from", "person", "to"]));
}
