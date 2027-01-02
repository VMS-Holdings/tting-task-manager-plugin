//! The calculation and the ledger, with the numbers of the made-up company.
use crate::app::App;
use crate::book::Book;
use crate::calc::Sheet;
use crate::{day, find_app_env, ledger, sample};
use serde_json::{Value, json};

pub fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

pub fn fails(app: &App, method: &str, args: Value) -> String {
    app.call(method, &args).unwrap_err().1
}

/// The made-up company as if today were 2026-12-29.
pub fn company(lang: &str) -> std::sync::Arc<App> {
    let app = App::test(lang);
    let mut c = app.db().unwrap();
    let tx = c.transaction().unwrap();
    sample::load(&tx, &app.say(), day::read("2026-12-29").unwrap()).unwrap();
    tx.commit().unwrap();
    app
}

pub fn sheet(app: &App, month: &str) -> Sheet {
    let c = app.db().unwrap();
    ledger::sheet(&c, &Book::load(&c).unwrap(), &ledger::get(&c, month).unwrap()).unwrap()
}

pub fn item(app: &App, code: &str) -> i64 {
    Book::load(&app.db().unwrap()).unwrap().code(code).unwrap().id
}

pub fn put(app: &App, month: &str, staff: i64, code: &str, value: Value) {
    call(app, "record.set", json!({ "month": month, "staff": staff, "item": item(app, code), "value": value }));
}

/// Pay, taxable, the seven deductions with the club, all deductions, net.
fn rows(app: &App, month: &str) -> Vec<Vec<i64>> {
    let ids: Vec<i64> = ["pension", "health", "care", "employ", "tax", "local", "club"].map(|c| item(app, c)).to_vec();
    let s = sheet(app, month);
    s.lines.iter().map(|l| [l.pay, l.taxable].into_iter().chain(ids.iter().map(|i| l.cell(*i).unwrap().amount)).chain([l.deduct, l.net]).collect()).collect()
}

fn sums(app: &App, month: &str) -> (i64, i64, i64) {
    let t = sheet(app, month).totals();
    (t.pay, t.deduct, t.net)
}

fn apply_chat(app: &App) {
    put(app, "2026-12", 1, "bonus", json!(500_000));
    put(app, "2026-12", 2, "holiday", json!(6));
    put(app, "2026-12", 3, "overtime", json!(8));
    put(app, "2026-12", 5, "other", json!(20_000));
}

fn issues(app: &App, month: &str) -> Vec<String> {
    call(app, "state", json!({ "month": month }))["ledger"]["issues"].as_array().unwrap().iter().map(|i| i["id"].as_str().unwrap().to_string()).collect()
}

#[test]
fn calculates_the_sample_months() {
    let app = company("ko");
    let nam = vec![4_700_000, 4_500_000, 213_750, 161_770, 21_250, 40_500, 150_020, 15_000, 10_000, 612_290, 4_087_710];
    let ha = vec![3_800_000, 3_600_000, 171_000, 129_420, 17_000, 32_400, 139_440, 13_940, 10_000, 513_200, 3_286_800];
    let sim = vec![3_400_000, 3_000_000, 142_500, 107_850, 14_170, 27_000, 31_940, 3_190, 10_000, 336_650, 3_063_350];
    let yeo = vec![1_535_485, 1_425_807, 0, 0, 0, 12_830, 7_320, 730, 0, 20_880, 1_514_605];
    assert_eq!(
        rows(&app, "2026-11"),
        [
            nam.clone(),
            ha.clone(),
            vec![3_600_482, 3_400_482, 156_750, 122_240, 16_060, 30_600, 114_990, 11_490, 10_000, 462_130, 3_138_352],
            sim.clone(),
            vec![3_433_497, 3_033_497, 137_750, 109_050, 14_330, 27_300, 58_560, 5_850, 10_000, 362_840, 3_070_657],
        ]
    );
    assert_eq!(sheet(&app, "2026-11").lines.iter().map(|l| l.hourly).collect::<Vec<_>>(), [22_489, 18_182, 16_747, 15_312, 14_833]);
    assert_eq!(sums(&app, "2026-11"), (18_933_979, 2_287_110, 16_646_869));
    assert_eq!(
        rows(&app, "2026-12"),
        [
            nam,
            ha,
            vec![3_500_000, 3_300_000, 156_750, 118_630, 15_580, 29_700, 102_770, 10_270, 10_000, 443_700, 3_056_300],
            sim.clone(),
            vec![3_300_000, 2_900_000, 137_750, 104_250, 13_690, 26_100, 47_860, 4_780, 10_000, 344_430, 2_955_570],
            yeo.clone(),
        ]
    );
    assert_eq!(sums(&app, "2026-12"), (20_235_485, 2_271_150, 17_964_335));
    apply_chat(&app);
    assert_eq!(
        rows(&app, "2026-12"),
        [
            vec![5_200_000, 5_000_000, 213_750, 179_750, 23_620, 45_000, 217_020, 21_700, 10_000, 710_840, 4_489_160],
            vec![3_963_638, 3_763_638, 171_000, 135_300, 17_770, 33_870, 163_920, 16_390, 10_000, 548_250, 3_415_388],
            vec![3_700_964, 3_500_964, 156_750, 125_850, 16_530, 31_500, 127_220, 12_720, 10_000, 480_570, 3_220_394],
            sim,
            vec![3_300_000, 2_900_000, 137_750, 104_250, 13_690, 26_100, 47_860, 4_780, 10_000, 364_430, 2_935_570],
            yeo,
        ]
    );
    assert_eq!(sums(&app, "2026-12"), (21_100_087, 2_461_620, 18_638_467));
    put(&app, "2026-12", 5, "overtime", json!(5));
    let l = sheet(&app, "2026-12").lines[4].clone();
    assert_eq!((l.cell(item(&app, "overtime")).unwrap().amount, l.deduct, l.net), (111_248, 379_850, 3_031_398));
    assert_eq!(sums(&app, "2026-12"), (21_211_335, 2_477_040, 18_734_295));
}

#[test]
fn makes_the_month_after_with_its_own_rates() {
    let app = company("ko");
    assert_eq!(call(&app, "ledger.new", json!({}))["month"], "2027-01");
    assert_eq!(sums(&app, "2027-01"), (21_500_000, 2_601_770, 18_898_230));
    let all = rows(&app, "2027-01");
    assert_eq!((all[2][2], all[2][4], all[2][9], all[2][10]), (165_000, 16_490, 452_860, 3_047_140));
    assert_eq!(all[5], [2_800_000, 2_600_000, 130_000, 93_470, 12_990, 23_400, 39_690, 3_960, 0, 303_510, 2_496_490]);
    assert!(issues(&app, "2027-01").contains(&"rates:0:0".to_string()));
}

#[test]
fn finds_what_to_look_at() {
    let app = company("ko");
    let over = item(&app, "overtime");
    assert_eq!(issues(&app, "2026-12"), [format!("missing:3:{over}"), format!("missing:5:{over}"), "midmonth:6:0".into()]);
    apply_chat(&app);
    assert_eq!(issues(&app, "2026-12").len(), 2);
    put(&app, "2026-12", 5, "overtime", json!(5));
    assert_eq!(issues(&app, "2026-12"), ["midmonth:6:0"]);
    call(&app, "issue.see", json!({ "month": "2026-12", "id": "midmonth:6:0" }));
    let seen = |app: &App| call(app, "state", json!({}))["ledger"]["issues"][0]["seen"].clone();
    assert_eq!(seen(&app), true);
    call(&app, "staff.save", json!({ "id": 6, "joined": "2026-12-16" }));
    assert_eq!(seen(&app), false);
}

#[test]
fn counts_times_days_and_halves() {
    let app = company("ko");
    let amount = |code: &str, value: Value| {
        put(&app, "2026-12", 3, code, value);
        sheet(&app, "2026-12").line(3).unwrap().cell(item(&app, code)).unwrap().amount
    };
    assert_eq!(amount("overtime", json!(1.25)), 31_401);
    assert_eq!(amount("night", json!(3)), 25_121);
    assert_eq!(amount("holiday_over", json!("2")), 66_988);
    assert_eq!(amount("leave", json!(1.5)), 200_964);
    let bad = |code: &str, value: Value| fails(&app, "record.set", json!({ "month": "2026-12", "staff": 3, "item": item(&app, code), "value": value }));
    assert_eq!([bad("leave", json!(1.3)), bad("overtime", json!(300.01)), bad("overtime", json!(1.255)), bad("bonus", json!(-1))], ["bad.days", "bad.hours", "bad.number_only", "bad.amount"]);
    put(&app, "2026-12", 3, "yearend", json!(-50_000));
}

#[test]
fn keeps_the_pension_within_its_limits() {
    let app = company("ko");
    let of = |base: i64| {
        call(&app, "terms.save", json!({ "staff": 3, "since": "2026-12", "pension_base": base }));
        rows(&app, "2026-12")[2][2]
    };
    assert_eq!((of(300_000), of(7_000_000)), (19_470, 313_020));
}

#[test]
fn an_amount_put_in_by_hand_changes_what_follows_from_it() {
    let app = company("ko");
    let (base, tax) = (item(&app, "base"), item(&app, "tax"));
    call(&app, "amount.set", json!({ "month": "2026-12", "staff": 3, "item": base, "amount": 3_000_000, "why": "무급 휴가" }));
    let l = sheet(&app, "2026-12").line(3).unwrap().clone();
    assert_eq!((l.taxable, l.hourly, l.cell(base).unwrap().calc, l.cell(tax).unwrap().amount), (3_000_000, 16_747, 3_300_000, 74_350));
    call(&app, "amount.set", json!({ "month": "2026-12", "staff": 3, "item": tax, "amount": 100_000 }));
    assert_eq!(rows(&app, "2026-12")[2][7], 10_000);
    call(&app, "amount.set", json!({ "month": "2026-12", "staff": 3, "item": tax, "amount": null }));
    call(&app, "amount.set", json!({ "month": "2026-12", "staff": 3, "item": base, "amount": null }));
    assert_eq!(rows(&app, "2026-12")[2][10], 3_056_300);
}

#[test]
fn a_closed_ledger_stays_as_it_was() {
    let app = company("ko");
    assert_eq!(call(&app, "ledger.close", json!({ "month": "2026-12" })), json!({ "closed": false, "issues": 3 }));
    call(&app, "ledger.close", json!({ "month": "2026-12", "anyway": true }));
    let base = item(&app, "base").to_string();
    call(&app, "terms.save", json!({ "staff": 3, "since": "2026-12", "amounts": { base: 4_000_000 } }));
    assert_eq!(sums(&app, "2026-12").2, 17_964_335);
    assert_eq!(fails(&app, "record.set", json!({ "month": "2026-12", "staff": 3, "item": 6, "value": 1 })), "error.closed");
    assert_eq!(fails(&app, "ledger.delete", json!({ "month": "2026-12" })), "error.delete_closed");
    assert_eq!(fails(&app, "staff.delete", json!({ "id": 3 })), "error.staff_closed");
    let check = call(&app, "ledger.reopen_check", json!({ "month": "2026-12" }));
    assert_eq!((check["changes"].as_array().unwrap().len(), &check["changes"][0]["from"]), (1, &json!(3_056_300)));
    call(&app, "ledger.reopen", json!({ "month": "2026-12" }));
    assert!(sums(&app, "2026-12").2 > 17_964_335);
    call(&app, "ledger.delete", json!({ "month": "2026-12" }));
    assert_eq!(call(&app, "state", json!({}))["ledger"]["month"], "2026-11");
}

#[test]
fn terms_count_from_their_month() {
    let app = company("ko");
    let base = item(&app, "base").to_string();
    let terms = json!({ "staff": 3, "since": "2027-01", "amounts": { base: 3_500_000 } });
    assert_eq!(call(&app, "trial", json!({ "method": "terms.save", "args": terms }))["months"], json!([]));
    call(&app, "terms.save", terms);
    assert_eq!(sums(&app, "2026-12").2, 17_964_335);
    call(&app, "ledger.new", json!({}));
    assert_eq!(rows(&app, "2027-01")[2][0], 3_700_000);
}

#[test]
fn will_not_close_what_cannot_be_paid() {
    let app = company("ko");
    call(&app, "staff.save", json!({ "name": "새 사람", "joined": "2026-12-01" }));
    assert!(fails(&app, "ledger.close", json!({ "month": "2026-12", "anyway": true })).starts_with("error.close_no_terms|"));
    call(&app, "ledger.save", json!({ "month": "2026-12", "leave_out": [7] }));
    put(&app, "2026-12", 6, "other", json!(5_000_000));
    assert!(fails(&app, "ledger.close", json!({ "month": "2026-12", "anyway": true })).starts_with("error.close_negative|"));
}

#[test]
fn a_trial_keeps_nothing() {
    let app = company("ko");
    let over = item(&app, "overtime");
    let v = call(&app, "trial", json!({ "method": "record.set", "args": { "month": "2026-12", "staff": 3, "item": over, "value": 8 } }));
    assert_eq!((&v["months"][0]["from"], &v["months"][0]["lines"][0]["to"]), (&json!(17_964_335), &json!(3_220_394)));
    assert_eq!(sums(&app, "2026-12").2, 17_964_335);
}

#[test]
fn says_how_an_amount_was_made() {
    let app = company("ko");
    put(&app, "2026-12", 3, "overtime", json!(8));
    let v = call(&app, "basis", json!({ "month": "2026-12", "staff": 3, "item": item(&app, "overtime") }));
    assert_eq!(v["formula"], "통상시급 16,747원 × 1.5배 × 8시간 = 200,964원");
    assert_eq!(v["steps"], json!(["통상시급 16,747원 = 통상임금 3,500,000원 ÷ 209시간, 원 미만 올림"]));
    assert_eq!((&v["prev"]["amount"], &v["value_prev"], &v["value"]), (&json!(100_482), &json!(4), &json!(8)));
    let v = call(&app, "basis", json!({ "month": "2026-12", "staff": 6, "item": item(&app, "pension") }));
    assert_eq!(v["formula"], "입사한 달이라 다음 달부터 떼요");
}

#[test]
fn compares_with_the_month_before() {
    let app = company("ko");
    apply_chat(&app);
    let v = call(&app, "compare", json!({ "month": "2026-12" }));
    assert_eq!(v["now"]["net"].as_i64().unwrap() - v["was"]["net"].as_i64().unwrap(), 1_991_598);
    let of = |id: i64| v["lines"].as_array().unwrap().iter().find(|l| l["staff"] == id).unwrap().clone();
    assert_eq!([1, 2, 3, 4, 5, 6].map(|n| of(n)["kind"].as_str().unwrap().to_string()), ["changed", "changed", "changed", "same", "changed", "new"]);
    assert_eq!((&of(1)["why"], &of(3)["why"], &of(5)["why"]), (&json!(["once_this_month"]), &json!(["hours"]), &json!(["hours", "once_this_month"])));
}

#[test]
fn items_in_use_stay_and_names_differ() {
    let app = company("ko");
    let (over, night) = (item(&app, "overtime"), item(&app, "night"));
    assert_eq!(fails(&app, "item.delete", json!({ "id": over })), "error.item_used");
    call(&app, "item.delete", json!({ "id": night }));
    assert_eq!(fails(&app, "item.save", json!({ "side": "pay", "kind": "month", "name": "기본급" })), "bad.item_same");
    assert_eq!(fails(&app, "item.save", json!({ "id": item(&app, "tax"), "name": "세금" })), "error.law_item");
    call(&app, "item.save", json!({ "id": over, "times": 1 }));
    assert!(issues(&app, "2026-12").contains(&format!("low_times:0:{over}")));
}

#[test]
fn a_free_allowance_is_taxed_above_its_limit() {
    let app = company("ko");
    let (meal, child) = (item(&app, "meal").to_string(), item(&app, "child").to_string());
    call(&app, "terms.save", json!({ "staff": 4, "since": "2026-12", "amounts": { meal: 300_000, child: 500_000 }, "infants": 2 }));
    let l = sheet(&app, "2026-12").line(4).unwrap().clone();
    assert_eq!((l.pay, l.free), (3_800_000, 600_000));
}

#[test]
fn the_sample_goes_and_the_rest_stays() {
    let app = company("ko");
    assert_eq!(fails(&app, "sample.load", json!({})), "error.sample_not_empty");
    call(&app, "staff.save", json!({ "name": "내 직원", "joined": "2026-12-01", "terms": { "since": "2026-12" } }));
    assert_eq!(call(&app, "sample.clear_check", json!({}))["own"], 1);
    call(&app, "sample.clear", json!({}));
    let s = call(&app, "state", json!({}));
    assert_eq!((&s["ledger"], &s["sample"], &s["staff"], &s["settings"]["company"]), (&Value::Null, &json!(false), &json!(1), &json!("")));
}

#[test]
fn the_sample_goes_in_without_an_item_that_was_deleted() {
    let app = App::test("ko");
    for code in ["overtime", "meal"] {
        call(&app, "item.delete", json!({ "id": item(&app, code) }));
    }
    call(&app, "sample.load", json!({}));
    assert_eq!(call(&app, "state", json!({}))["ledger"]["totals"]["people"], 6);
}

#[test]
fn the_sample_goes_in_when_its_last_month_cannot_be_closed() {
    let app = App::test("ko");
    for code in ["base", "position", "meal", "car", "child"] {
        call(&app, "item.save", json!({ "id": item(&app, code), "active": false }));
    }
    call(&app, "sample.load", json!({}));
    let v = call(&app, "state", json!({}));
    assert_eq!(v["ledger"]["totals"]["people"], 6);
    assert!(v["ledger"]["totals"]["net"].as_i64().unwrap() < 0);
}

#[test]
fn three_hundred_people_are_no_trouble() {
    let app = App::test("ko");
    let mut c = app.db().unwrap();
    let tx = c.transaction().unwrap();
    for n in 0..300 {
        crate::book::save_staff(&tx, &json!({ "name": format!("직원 {n}"), "joined": "2020-01-01", "terms": { "since": "2026-01", "amounts": { "1": 3_000_000 } } }), false).unwrap();
    }
    tx.commit().unwrap();
    call(&app, "ledger.new", json!({ "month": "2026-12" }));
    let at = std::time::Instant::now();
    assert_eq!(call(&app, "state", json!({}))["ledger"]["totals"]["people"], 300);
    assert!(at.elapsed().as_secs() < 3);
}

#[test]
fn reads_the_variables_of_either_app() {
    for prefix in ["TTING_TASK_MANAGER_", "TTING_OS_"] {
        let read = |key: &str| (key == format!("{prefix}PLUGIN_DB")).then(|| prefix.into());
        assert_eq!(find_app_env("PLUGIN_DB", read).as_deref(), Some(prefix));
    }
    assert_eq!(find_app_env("PLUGIN_DB", |_| None), None);
}
