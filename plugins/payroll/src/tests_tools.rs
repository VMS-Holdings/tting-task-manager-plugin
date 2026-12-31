//! Payslips, files, the text before paying and the tools, with the made-up company.
use crate::app::App;
use crate::{contract, tools};
use crate::tests::{call, company, fails, item, put, sheet};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const M: &str = "2026-12";

fn at<'a>(rows: &'a Value, name: &str) -> &'a Value {
    rows.as_array().unwrap().iter().find(|r| r["name"] == name).unwrap_or(&Value::Null)
}

fn four(app: &App) {
    put(app, M, 1, "bonus", json!(500_000));
    put(app, M, 2, "holiday", json!(6));
    put(app, M, 3, "overtime", json!(8));
    put(app, M, 5, "other", json!(20_000));
}

fn close(app: &App) {
    call(app, "ledger.close", json!({ "month": M, "anyway": true }));
}

// ---------- payslips ----------

#[test]
fn a_payslip_says_how_each_amount_was_made() {
    let app = company("ko");
    four(&app);
    let v = call(&app, "slip", json!({ "month": M, "staff": 3 }));
    assert_eq!((&v["heading"], &v["company"], &v["closed"]), (&json!("2026년 12월 급여명세서"), &json!("예시 회사"), &json!(false)));
    assert_eq!(v["totals"], json!({ "pay": 3_700_964, "deduct": 480_570, "net": 3_220_394 }));
    assert_eq!(at(&v["pay"], "연장근로수당"), &json!({ "name": "연장근로수당", "value": "8시간", "amount": 200_964, "how": "통상시급 16,747원 × 1.5배 × 8시간" }));
    assert_eq!(at(&v["deduct"], "소득세")["how"], "간이세액표, 과세급여 3,500,964원, 가족 1명");
    assert!(at(&v["pay"], "직책수당").is_null() && at(&v["deduct"], "연말정산").is_null());
    call(&app, "amount.set", json!({ "month": M, "staff": 3, "item": item(&app, "base"), "amount": 3_000_000, "why": "무급 휴가" }));
    let v = call(&app, "slip", json!({ "month": M, "staff": 3 }));
    assert_eq!(at(&v["pay"], "기본급")["how"], "직접 넣은 금액");
}

#[test]
fn a_payslip_covers_the_days_employed() {
    let app = company("ko");
    let span = |id: i64| {
        let v = call(&app, "slip", json!({ "month": M, "staff": id }));
        (v["from"].as_str().unwrap().to_string(), v["to"].as_str().unwrap().to_string())
    };
    assert_eq!(span(6), ("2026-12-15".into(), "2026-12-31".into()));
    call(&app, "staff.save", json!({ "id": 3, "left": "2026-12-20" }));
    assert_eq!(span(3), ("2026-12-01".into(), "2026-12-20".into()));
}

#[test]
fn the_payslip_of_a_closed_ledger_stays() {
    let app = company("ko");
    call(&app, "ledger.save", json!({ "month": M, "word": "한 해 고생하셨어요" }));
    close(&app);
    let was = call(&app, "slip", json!({ "month": M, "staff": 3 }));
    call(&app, "settings.save", json!({ "company": "새 이름" }));
    call(&app, "staff.save", json!({ "id": 3, "title": "책임" }));
    call(&app, "item.save", json!({ "id": item(&app, "base"), "name": "월급" }));
    assert_eq!(call(&app, "slip", json!({ "month": M, "staff": 3 })), was);
    assert_eq!((&was["word"], &was["closed"], &was["title"]), (&json!("한 해 고생하셨어요"), &json!(true), &json!("선임")));
}

#[test]
fn a_payslip_as_a_message() {
    let app = company("ko");
    let text = |app: &App| call(app, "slip.text", json!({ "month": M, "staff": 6 }))["text"].as_str().unwrap().to_string();
    let draft = text(&app);
    assert!(draft.starts_with("2026년 12월 급여명세서\n[작성 중]"), "{draft}");
    assert!(draft.contains("대상 기간: 2026년 12월 15일 ~ 2026년 12월 31일") && draft.contains("- 기본급: 1,425,807원 (2,600,000원 × 17일 ÷ 31일)"), "{draft}");
    assert!(draft.contains("실지급액: 1,514,605원") && !draft.contains("국민연금"), "{draft}");
    close(&app);
    assert!(!text(&app).contains("작성 중"));
}

#[test]
fn no_payslip_without_terms() {
    let app = company("ko");
    call(&app, "staff.save", json!({ "name": "새 사람", "joined": "2026-12-01" }));
    assert_eq!(fails(&app, "slip", json!({ "month": M, "staff": 7 })), "error.slip_no_terms");
    assert_eq!(fails(&app, "slip", json!({ "month": M, "staff": 99 })), "error.not_in_ledger");
    assert_eq!(fails(&app, "export", json!({ "what": "slips", "month": M })), r#"error.slips_no_terms|{"names":"새 사람"}"#);
    assert_eq!(call(&app, "export", json!({ "what": "slips", "month": M, "staff": [1, 2] }))["n"], 2);
}

// ---------- files ----------

fn files(app: &App, args: Value) -> Vec<(String, String)> {
    let v = call(app, "export", args);
    let data = app.env().data;
    v["files"].as_array().unwrap().iter().map(|f| f.as_str().unwrap()).map(|f| (f.rsplit('/').next().unwrap().to_string(), std::fs::read_to_string(data.join(f)).unwrap())).collect()
}

fn table(text: &str) -> Vec<Vec<&str>> {
    text.trim_start_matches('\u{feff}').lines().map(|l| l.split(',').collect()).collect()
}

#[test]
fn the_ledger_as_a_sheet() {
    let app = company("ko");
    four(&app);
    put(&app, M, 4, "overtime", json!(1.25));
    let (name, text) = files(&app, json!({ "what": "ledger", "month": M })).remove(0);
    assert_eq!(name, "급여대장-2026-12.csv");
    assert!(text.starts_with("\u{feff}귀속연월,이름,사번,부서,직급,기본급,"));
    let t = table(&text);
    assert!(t.iter().all(|r| r.len() == t[0].len()) && t.len() == 8);
    let col = |head: &str| t[0].iter().position(|h| *h == head).unwrap();
    assert_eq!((t[3][col("연장근로수당")], t[3][col("연장근로수당 시간")], t[4][col("연장근로수당 시간")], t[3][col("실지급액")]), ("200964", "8", "1.25", "3220394"));
    let last = t.last().unwrap();
    let sums = sheet(&app, M).totals();
    assert_eq!((last[1], last[col("지급총액")], last[col("실지급액")]), ("합계", sums.pay.to_string().as_str(), sums.net.to_string().as_str()));
    assert_eq!(last[col("연장근로수당 시간")], "9.25");
}

#[test]
fn typed_words_are_no_formulas_in_a_sheet() {
    let app = company("ko");
    call(&app, "staff.save", json!({ "id": 3, "name": "=1+1", "dept": "@팀, \"둘\"" }));
    let text = files(&app, json!({ "what": "staff" })).remove(0).1;
    assert!(text.contains("\r\n'=1+1,E003,\"'@팀, \"\"둘\"\"\","), "{text}");
}

#[test]
fn the_staff_as_a_list_that_can_come_back() {
    let app = company("ko");
    let text = files(&app, json!({ "what": "staff" })).remove(0).1;
    let t = table(&text);
    let family = app.say().t("staff.family", &[]);
    assert_eq!(t[0][..7], ["이름", "사번", "부서", "직급", "입사일", "퇴사일", "기본급"]);
    assert!(t[0].contains(&"사우회비") && t[0].contains(&family.as_str()) && !t[0].contains(&"연장근로수당"));
    assert_eq!(t[1][..7], ["남지후", "E001", "관리팀", "팀장", "2021-12-01", "", "4200000"]);
    assert_eq!(t[1][t[1].len() - 3..], ["3", "0", "1"]);
    assert_eq!(files(&app, json!({ "what": "staff", "staff": [2] }))[0].1.lines().count(), 2);
}

#[test]
fn payslips_to_print() {
    let app = company("ko");
    call(&app, "ledger.save", json!({ "month": M, "word": "<img src=x onerror=alert(1)>" }));
    call(&app, "staff.save", json!({ "id": 3, "name": "<b>곽 & 민재", "dept": "\"개발\"" }));
    let (name, text) = files(&app, json!({ "what": "slips", "month": M })).remove(0);
    assert_eq!((name.as_str(), text.matches("<section>").count(), text.matches("class=\"draft\"").count()), ("급여명세서-2026-12.html", 6, 6));
    assert!(text.contains("@page{size:A4") && text.contains("break-after:page") && text.contains("작성 중"));
    assert!(!text.contains("<img") && !text.contains("<b>곽") && text.contains("&lt;b&gt;곽 &amp; 민재") && text.contains("&quot;개발&quot;"));
    assert!(!text.contains("http://") && !text.contains("https://") && !text.contains("url(") && !text.contains("<script"));
    close(&app);
    assert!(!files(&app, json!({ "what": "slips", "month": M }))[0].1.contains("작성 중"));
}

#[test]
fn a_file_for_each_person_even_with_the_same_name() {
    let app = company("ko");
    call(&app, "staff.save", json!({ "id": 2, "name": "남지후" }));
    call(&app, "staff.save", json!({ "id": 3, "name": "a/b" }));
    call(&app, "staff.save", json!({ "id": 4, "name": "A:B" }));
    let all = files(&app, json!({ "what": "slips", "month": M, "staff": [1, 2, 3, 4], "each": true }));
    assert_eq!(all.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["급여명세서-2026-12-남지후.html", "급여명세서-2026-12-남지후 (2).html", "급여명세서-2026-12-a-b.html", "급여명세서-2026-12-A-B (2).html"]);
    assert!(all.iter().all(|f| f.1.matches("<section>").count() == 1));
}

// ---------- before paying ----------

/// The text for `M`, once it is there. `said`: what the model answers, call by call; the last answer stays.
fn review(app: &Arc<App>, said: Vec<Result<Value, String>>) -> (Value, Vec<Value>) {
    let asked: Arc<Mutex<Vec<Value>>> = Arc::default();
    let seen = asked.clone();
    *app.host.stand_in.lock().unwrap() = Some(Arc::new(move |p| {
        let mut all = seen.lock().unwrap();
        all.push(p.clone());
        said[(all.len() - 1).min(said.len() - 1)].clone()
    }));
    assert_eq!(call(app, "review", json!({ "month": M })), json!({ "started": true }));
    for _ in 0..500 {
        let job = app.job("review", Some(M));
        if job.is_null() {
            let asked = asked.lock().unwrap().clone();
            return (call(app, "state", json!({ "month": M }))["ledger"]["review"].clone(), asked);
        }
        assert!(job["error"].is_null(), "{job}");
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("no review");
}

fn answer(over: Value) -> Result<Value, String> {
    let mut v = json!({ "summary": "", "why": [], "look": [], "title": "12월 급여 승인 요청", "body": "실지급은 18,638,467원입니다. 확인이 필요한 것 2건이 있습니다." });
    over.as_object().unwrap().iter().for_each(|(k, x)| v[k] = x.clone());
    Ok(json!({ "value": v }))
}

#[test]
fn the_model_gets_no_names() {
    let app = company("ko");
    four(&app);
    call(&app, "ledger.save", json!({ "month": M, "memo": "비밀 메모", "word": "한마디" }));
    let (_, asked) = review(&app, vec![answer(json!({}))]);
    let input = asked[0]["input"].as_str().unwrap();
    for hidden in ["남지후", "표건우", "여은설", "개발팀", "팀장", "E003", "비밀 메모", "한마디", "예시 회사", "family", "joined"] {
        assert!(!input.contains(hidden), "{hidden}: {input}");
    }
    let v: Value = serde_json::from_str(input).unwrap();
    assert_eq!((&v["totals"]["net"], &v["last_month"]["net"], &v["net_diff"], &v["to_check_count"]), (&json!(18_638_467), &json!(16_646_869), &json!(1_991_598), &json!(2)));
    // The largest difference first; who did not change is not there.
    assert_eq!(v["changed"].as_array().unwrap().iter().map(|p| p["who"].as_str().unwrap()).collect::<Vec<_>>(), ["직원1", "직원2", "직원3", "직원4", "직원5"]);
    assert_eq!((&v["changed"][0]["kind"], &v["changed"][0]["days_paid_this_month"]), (&json!("new"), &json!(17)));
    assert_eq!(asked[0]["timeout_s"], 90);
}

#[test]
fn a_reason_says_which_month_it_is_about() {
    let app = company("ko");
    four(&app);
    call(&app, "amount.set", json!({ "month": M, "staff": 3, "item": item(&app, "base"), "amount": 3_200_000 }));
    call(&app, "ledger.new", json!({ "month": "2027-01" }));
    let v = call(&app, "compare", json!({ "month": "2027-01" }));
    let why = |name: &str| at(&v["lines"], name)["why"].to_string();
    assert!(why("남지후").contains("once_last_month"), "{v}");
    assert!(why("곽민재").contains("set_last_month"), "{v}");
    assert!(why("여은설").contains("part_last_month") && why("여은설").contains("insurance_started"), "{v}");
    assert!(!v.to_string().contains("this_month"), "{v}");
}

#[test]
fn a_first_month_is_not_compared() {
    let app = company("ko");
    call(&app, "ledger.reopen", json!({ "month": "2026-11" }));
    call(&app, "ledger.delete", json!({ "month": "2026-11" }));
    let (v, asked) = review(&app, vec![answer(json!({ "why": [{ "who": "직원1", "text": "직원1 님은 그대로예요." }], "summary": "변동된 직원은 없어요.", "body": "변동된 직원은 없습니다." }))]);
    let input: Value = serde_json::from_str(asked[0]["input"].as_str().unwrap()).unwrap();
    assert_eq!((&input["last_month"], &input["changed"], &v["why"], &v["summary"]), (&Value::Null, &Value::Null, &json!([]), &json!("")));
    let body = v["body"].as_str().unwrap();
    assert!(body.contains("지난달 대장이 없어 비교하지 않았습니다.") && !body.contains("변동된"), "{body}");
}

#[test]
fn puts_the_names_back_and_drops_made_up_numbers() {
    let app = company("ko");
    four(&app);
    let (v, _) = review(&app, vec![answer(json!({
        "summary": "이번 달 실지급은 18,638,467원이에요. 지난달보다 12% 늘었어요. 직원1 님이 새로 들어왔어요. 직원9 님도 봐야 해요.",
        "why": [{ "who": "직원2", "text": "직원2는 상여·포상 500,000원이 들어갔어요. 실적이 좋아 700,000원을 더 받아요." }, { "who": "직원3", "text": "상여·포상 500,000원이 들어갔어요." }, { "who": "직원77", "text": "몰라요." }],
        "look": [{ "id": "c1", "why": "지난달 6시간이 이달에는 비어 있어요." }, { "id": "c9", "why": "없는 것" }],
        "body": "12월 급여는 6명, 실지급 18,638,467원입니다. 지난달보다 약 199만 원 늘었습니다. 직원6명 모두 지급합니다."
    }))]);
    assert_eq!(v["summary"], "이번 달 실지급은 18,638,467원이에요. 여은설 님이 새로 들어왔어요.");
    assert_eq!(v["why"], json!([{ "staff": 1, "name": "남지후", "text": "남지후 님은 상여·포상 500,000원이 들어갔어요." }]));
    assert_eq!((v["look"].as_array().unwrap().len(), &v["look"][0]["id"]), (1, &json!(format!("missing:5:{}", item(&app, "overtime")))));
    assert_eq!(v["look"][0]["why"], "지난달 6시간이 이달에는 비어 있어요.");
    assert_eq!(v["body"], "12월 급여는 6명, 실지급 18,638,467원입니다. 직원6명 모두 지급합니다. 확인이 필요한 것 2건이 있습니다.");
    assert_eq!((&v["by"], &v["stale"], &v["edited"]), (&json!("model"), &json!(false), &json!(false)));
}

#[test]
fn without_the_model_the_fixed_text_stands_there() {
    let app = company("ko");
    four(&app);
    let (v, asked) = review(&app, vec![Err("timed out".into())]);
    assert_eq!((asked.len(), &v["by"], &v["title"]), (2, &json!("plain"), &json!("2026년 12월 급여 승인 요청")));
    assert_eq!(v["body"], "2026년 12월 급여 6명, 지급총액 21,100,087원, 공제 2,461,620원, 실지급 18,638,467원입니다. 지난달보다 실지급이 1,991,598원 늘었습니다. 확인이 필요한 것 2건이 있습니다.");
    // Nothing of the text for the head of the company is left: the same.
    let (v, asked) = review(&app, vec![answer(json!({ "body": "실지급은 1원입니다." }))]);
    assert_eq!((asked.len(), &v["by"]), (2, &json!("plain")));
    let (v, asked) = review(&app, vec![Err("busy".into()), answer(json!({}))]);
    assert_eq!((asked.len(), &v["by"]), (2, &json!("model")));
}

#[test]
fn the_text_gets_old_when_an_amount_changes() {
    let app = company("ko");
    let (_, _) = review(&app, vec![Err("no".into())]);
    let stale = |app: &App| call(app, "state", json!({ "month": M }))["ledger"]["review"]["stale"].clone();
    call(&app, "issue.see", json!({ "month": M, "id": "midmonth:6:0" }));
    call(&app, "review.save", json!({ "month": M, "title": "제목", "body": "본문\n둘째 줄" }));
    assert_eq!(stale(&app), false);
    let v = call(&app, "state", json!({ "month": M }))["ledger"]["review"].clone();
    assert_eq!((&v["body"], &v["edited"]), (&json!("본문\n둘째 줄"), &json!(true)));
    put(&app, M, 3, "overtime", json!(8));
    assert_eq!(stale(&app), true);
}

#[test]
fn a_closed_ledger_and_the_first_one_get_a_text_too() {
    let app = company("ko");
    close(&app);
    let (v, _) = review(&app, vec![Err("no".into())]);
    assert_eq!(v["body"], "2026년 12월 급여 6명, 지급총액 20,235,485원, 공제 2,271,150원, 실지급 17,964,335원입니다. 지난달보다 실지급이 1,317,466원 늘었습니다.");
    call(&app, "review.save", json!({ "month": M, "title": "제목", "body": "본문" }));
    assert_eq!(fails(&app, "review.save", json!({ "month": "2026-11", "title": "제목" })), "error.no_review");
    call(&app, "review", json!({ "month": "2026-11" }));
    for _ in 0..500 {
        let v = call(&app, "state", json!({ "month": "2026-11" }))["ledger"]["review"].clone();
        if v.is_object() {
            return assert_eq!(v["body"], "2026년 11월 급여 5명, 지급총액 18,933,979원, 공제 2,287,110원, 실지급 16,646,869원입니다. 지난달 대장이 없어 비교하지 않았습니다.");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("no review");
}

// ---------- tools ----------

fn tool(app: &App, name: &str, args: Value) -> Value {
    stamped(app, name, args, None)
}

fn stamped(app: &App, name: &str, args: Value, stamp: Option<&Value>) -> Value {
    tools::call(app, name, &args, stamp, false).unwrap_or_else(|e| panic!("{name}: {e:?}"))["result"].clone()
}

fn refused(app: &App, name: &str, args: Value) -> String {
    tools::call(app, name, &args, None, false).unwrap_err().1
}

fn card(app: &App, name: &str, args: &Value) -> Value {
    tools::card(app, name, args, "ko").unwrap_or_else(|e| panic!("{name}: {e:?}"))
}

fn no_card(app: &App, name: &str, args: Value) -> String {
    tools::card(app, name, &args, "ko").unwrap_err().1
}

/// The card, then the call with the stamp of it. Gives the card as text and the result.
fn approved(app: &App, name: &str, args: Value) -> (String, Value) {
    let c = card(app, name, &args);
    let rows = c["rows"].as_array().unwrap();
    assert!((1..=12).contains(&rows.len()) && rows.iter().all(|r| r["value"].as_str().unwrap().chars().count() <= 1500), "{c}");
    let shown = rows.iter().map(|r| format!("[{}] {}\n", r["label"].as_str().unwrap(), r["value"].as_str().unwrap())).collect::<String>();
    assert!(!shown.contains("card.") && !c["title"].as_str().unwrap().contains("card."), "{c}");
    (shown, stamped(app, name, args, Some(&c["stamp"])))
}

fn net(app: &App) -> i64 {
    sheet(app, M).totals().net
}

#[test]
fn every_tool_is_fit_for_the_app() {
    let list = contract::list(false);
    let names: Vec<&str> = list.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["payroll_ledgers", "payroll_ledger", "payroll_basis", "payroll_compare", "payroll_issues", "payroll_slip", "payroll_staff", "payroll_from_hr", "payroll_from_attendance", "payroll_setup", "payroll_month_pay", "payroll_records", "payroll_edit_ledger", "payroll_edit_staff", "payroll_edit_item", "payroll_edit_rate", "payroll_edit_settings", "payroll_sample"]);
    for t in &list {
        let name = t["name"].as_str().unwrap();
        assert!(name.len() <= 64 && !name.contains("__") && name.chars().all(|c| c.is_ascii_lowercase() || c == '_'));
        assert_eq!(t["inputSchema"]["additionalProperties"], false);
        // Every action and every field it speaks of can be given.
        let props = t["inputSchema"]["properties"].as_object().unwrap();
        let actions = props.get("action").map(|a| a["enum"].as_array().unwrap().clone()).unwrap_or_default();
        for a in t["ask"].as_array().into_iter().flatten() {
            assert!(actions.contains(a), "{name} {a}");
        }
        for (k, p) in props {
            assert!(["action", "records"].contains(&k.as_str()) || p.get("description").is_some() || p.get("enum").is_some(), "{name} {k}");
        }
    }
}

#[test]
fn outside_the_app_nothing_that_needs_a_card() {
    let app = company("ko");
    let list = contract::list(true);
    assert!(list.iter().all(|t| t.get("ask").is_none() && t.get("covers").is_none() && !["payroll_records", "payroll_edit_rate", "payroll_edit_settings"].contains(&t["name"].as_str().unwrap())));
    let actions = |name: &str| list.iter().find(|t| t["name"] == name).unwrap()["inputSchema"]["properties"]["action"]["enum"].clone();
    assert_eq!(actions("payroll_edit_ledger"), json!(["new_ledger", "save_ledger", "pass_issue"]));
    assert_eq!((actions("payroll_edit_item"), actions("payroll_sample")), (json!(["order_items"]), json!(["load_sample"])));
    assert_eq!(actions("payroll_edit_staff"), json!(["add_staff", "fill_staff"]));
    let was = net(&app);
    // Not even with a stamp.
    let args = json!({ "records": [{ "staff": "곽민재", "item": "연장근로수당", "value": 8 }] });
    let stamp = card(&app, "payroll_records", &args)["stamp"].clone();
    let e = tools::call(&app, "payroll_records", &args, Some(&stamp), true).unwrap_err();
    assert!(e.1.contains("inside the app"), "{}", e.1);
    assert!(tools::call(&app, "payroll_edit_ledger", &json!({ "action": "delete_ledger" }), None, true).is_err());
    assert!(tools::call(&app, "payroll_ledger", &json!({}), None, true).is_ok());
    assert_eq!(net(&app), was);
}

#[test]
fn looks_at_the_latest_ledger() {
    let app = company("ko");
    four(&app);
    let v = tool(&app, "payroll_ledger", json!({}));
    assert_eq!((&v["month"], &v["closed"], &v["sample"], &v["totals"]["net"], &v["issues_to_check"]), (&json!(M), &json!(false), &json!(true), &json!(18_638_467), &json!(2)));
    let one = &tool(&app, "payroll_ledger", json!({ "staff": "곽민재 님" }))["people"][0];
    assert_eq!((&one["net"], &one["pay_items"]["연장근로수당"], &one["hours"]["연장근로수당"]), (&json!(3_220_394), &json!(200_964), &json!(8)));
    let dept = tool(&app, "payroll_ledger", json!({ "dept": "개발팀", "detail": "sums" }));
    let people = dept["people"].as_array().unwrap();
    assert!(people.len() < 6 && people.iter().all(|p| p["dept"] == "개발팀" && p.get("pay_items").is_none()));
    assert_eq!(dept["found_totals"]["net"], people.iter().map(|p| p["net"].as_i64().unwrap()).sum::<i64>());
    assert_eq!(tool(&app, "payroll_ledgers", json!({}))["ledgers"].as_array().unwrap().len(), 2);
    assert!(refused(&app, "payroll_ledger", json!({ "month": "2026-10" })).contains("There is no ledger of 2026-10"));
    assert!(refused(&app, "payroll_ledger", json!({ "department": "개발팀" })).contains("does not take `department`"));
    assert!(refused(&app, "payroll_ledger", json!({ "dept": "없는팀" })).contains("개발팀"));
}

#[test]
fn explains_an_amount_and_the_month() {
    let app = company("ko");
    four(&app);
    let v = tool(&app, "payroll_basis", json!({ "staff": 3, "item": "연장근로수당" }));
    assert_eq!((&v["amounts"][0]["amount"], &v["amounts"][0]["last_month"]), (&json!(200_964), &json!(100_482)));
    assert!(v["amounts"][0]["formula"].as_str().unwrap().contains("1.5배"), "{v}");
    assert!(tool(&app, "payroll_basis", json!({ "staff": 3 }))["amounts"].as_array().unwrap().iter().any(|a| a["amount"] == 3_220_394));
    let v = tool(&app, "payroll_compare", json!({}));
    assert_eq!((&v["diff"]["net"], &v["people"][0]["name"], &v["people"][0]["kind"]), (&json!(1_991_598), &json!("여은설"), &json!("new")));
    let v = tool(&app, "payroll_issues", json!({}));
    assert_eq!((&v["to_check"], v["issues"].as_array().unwrap().len()), (&json!(2), 2));
    let v = tool(&app, "payroll_slip", json!({ "staff": "E003" }));
    assert!(v["draft"] == true && v["text"].as_str().unwrap().contains("3,220,394원"));
    let v = tool(&app, "payroll_staff", json!({ "staff": "남지후" }));
    assert_eq!(v["people"][0]["terms_of_every_period"][0]["amounts"]["기본급"], 4_200_000);
    let v = tool(&app, "payroll_setup", json!({}));
    assert!(v["items"].as_array().unwrap().iter().any(|i| i["name"] == "연장근로수당" && i["times"] == 1.5));
}

#[test]
fn asks_who_is_meant_when_names_are_the_same() {
    let app = company("ko");
    call(&app, "staff.save", json!({ "id": 2, "name": "곽민재" }));
    let e = refused(&app, "payroll_slip", json!({ "staff": "곽민재" }));
    assert!(e.contains("id 2") && e.contains("id 3") && e.contains("no. E003") && e.contains("개발팀"), "{e}");
    assert_eq!(tool(&app, "payroll_slip", json!({ "staff": 3 }))["id"], 3);
    // Part of a name is only a hint.
    let e = refused(&app, "payroll_slip", json!({ "staff": "지후" }));
    assert!(e.contains("There is no employee") && e.contains("남지후"), "{e}");
    let e = no_card(&app, "payroll_records", json!({ "records": [{ "staff": 1, "item": "야근", "value": 1 }] }));
    assert!(e.contains("`records[0]`") && e.contains("연장근로수당"), "{e}");
}

#[test]
fn enters_records_after_the_card() {
    let app = company("ko");
    let records = json!([
        { "staff": "남지후", "item": "상여·포상", "value": 500_000, "quote": "지후님 상여 50만원" }, { "staff": "하윤슬", "item": "휴일근로수당", "value": 6 },
        { "staff": "곽민재", "item": "연장근로수당", "value": 5 }, { "staff": "곽민재", "item": "연장근로수당", "value": 3, "how": "add", "quote": "민재 3시간 더" }, { "staff": "표건우", "item": "other", "value": 20_000 },
    ]);
    let was = net(&app);
    let args = json!({ "records": records });
    assert!(refused(&app, "payroll_records", args.clone()).contains("needs the user's approval"));
    let (shown, v) = approved(&app, "payroll_records", args);
    assert!(shown.contains("남지후: 상여·포상 없음 → 500,000원 / 실지급 ") && shown.contains("곽민재: 연장근로수당 없음 → 8시간 / 실지급 "), "{shown}");
    assert!(shown.contains("합계 17,964,335원 → 18,638,467원"), "{shown}");
    assert_eq!((was, net(&app), &v["saved"], &v["ledgers_changed"][0]["net_after"]), (17_964_335, 18_638_467, &json!(4), &json!(18_638_467)));
    assert_eq!(tool(&app, "payroll_basis", json!({ "staff": 1, "item": "bonus" }))["amounts"][0]["quotes"], json!(["지후님 상여 50만원"]));
    // One more on top keeps what was quoted.
    let (shown, _) = approved(&app, "payroll_records", json!({ "records": [{ "staff": 3, "item": "연장근로수당", "value": 5, "how": "add", "quote": "5시간 추가" }] }));
    assert!(shown.contains("8시간 → 13시간"), "{shown}");
    assert_eq!(tool(&app, "payroll_basis", json!({ "staff": 3, "item": 6 }))["amounts"][0]["quotes"], json!(["민재 3시간 더", "5시간 추가"]));
    // The same as typed on the screen.
    let by_tool = net(&app);
    put(&app, M, 3, "overtime", json!(13));
    assert_eq!(net(&app), by_tool);
}

#[test]
fn a_record_that_does_not_fit_stops_them_all() {
    let app = company("ko");
    let was = net(&app);
    let row = |staff: Value, item: &str, value: Value| json!({ "staff": staff, "item": item, "value": value });
    let good = row(json!(1), "bonus", json!(1000));
    for (bad, why) in [
        (row(json!(2), "기본급", json!(1)), "is not entered by the month"), (row(json!("없는이"), "bonus", json!(1)), "There is no employee"), (row(json!(1), "bonus", json!(2)), "there twice"),
        (json!({ "staff": 2, "item": "bonus" }), "`value` is needed"), (row(json!(2), "overtime", json!(9999)), "records[1]"),
    ] {
        let e = no_card(&app, "payroll_records", json!({ "records": [good, bad] }));
        assert!(e.contains(why), "{why}: {e}");
    }
    let many: Vec<Value> = (0..201).map(|_| good.clone()).collect();
    assert!(no_card(&app, "payroll_records", json!({ "records": many })).contains("1 to 200"));
    close(&app);
    assert!(!no_card(&app, "payroll_records", json!({ "records": [good] })).is_empty());
    assert_eq!(net(&app), was);
}

#[test]
fn does_nothing_when_it_is_not_what_was_on_the_card() {
    let app = company("ko");
    let args = json!({ "records": [{ "staff": 3, "item": "overtime", "value": 8 }] });
    let stamp = card(&app, "payroll_records", &args)["stamp"].clone();
    // The same in another language: the same approval.
    assert_eq!(tools::card(&app, "payroll_records", &args, "en").unwrap()["stamp"], stamp);
    put(&app, M, 3, "overtime", json!(2));
    let was = net(&app);
    let with = |args: &Value| tools::call(&app, "payroll_records", args, Some(&stamp), false).unwrap_err().1;
    assert!(with(&args).contains("no longer what the user approved"));
    put(&app, M, 3, "overtime", Value::Null);
    let other = json!({ "records": [{ "staff": 3, "item": "overtime", "value": 9 }] });
    assert!(with(&other).contains("no longer what the user approved"));
    assert!(was != net(&app));
    stamped(&app, "payroll_records", args, Some(&stamp));
}

#[test]
fn a_card_keeps_nothing() {
    let app = company("ko");
    let rev = call(&app, "rev", json!({}));
    card(&app, "payroll_records", &json!({ "records": [{ "staff": 3, "item": "overtime", "value": 8 }] }));
    card(&app, "payroll_edit_ledger", &json!({ "action": "delete_ledger" }));
    card(&app, "payroll_edit_rate", &json!({ "action": "set_rate", "since": M, "pension": 5 }));
    assert_eq!((call(&app, "rev", json!({})), net(&app)), (rev, 17_964_335));
}

#[test]
fn makes_and_corrects_a_ledger() {
    let app = company("ko");
    let edit = |args: Value| tool(&app, "payroll_edit_ledger", args);
    edit(json!({ "action": "save_ledger", "memo": "메모", "word": "고생하셨어요" }));
    assert_eq!(tool(&app, "payroll_ledger", json!({}))["word_on_payslips"], "고생하셨어요");
    edit(json!({ "action": "pass_issue", "issue": "midmonth:6:0" }));
    let left = tool(&app, "payroll_issues", json!({}))["to_check"].clone();
    edit(json!({ "action": "pass_issue", "issue": "midmonth:6:0", "seen": false }));
    assert_eq!(tool(&app, "payroll_issues", json!({}))["to_check"], json!(left.as_i64().unwrap() + 1));
    let (shown, _) = approved(&app, "payroll_edit_ledger", json!({ "action": "leave_out", "people": ["표건우"] }));
    assert!(shown.contains("표건우"), "{shown}");
    assert_eq!((sheet(&app, M).lines.len(), &tool(&app, "payroll_ledger", json!({}))["left_out"]), (5, &json!(["표건우"])));
    edit(json!({ "action": "save_ledger", "put_back": ["표건우"] }));
    assert_eq!(sheet(&app, M).lines.len(), 6);
    let v = edit(json!({ "action": "new_ledger" }));
    assert_eq!((&v["month"], &v["totals"]["people"]), (&json!("2027-01"), &json!(6)));
    let (_, _) = approved(&app, "payroll_edit_ledger", json!({ "action": "delete_ledger" }));
    assert_eq!(tool(&app, "payroll_ledger", json!({}))["month"], M);
    assert!(refused(&app, "payroll_edit_ledger", json!({ "action": "save_ledger" })).contains("at least one"));
    assert!(refused(&app, "payroll_edit_ledger", json!({ "action": "erase" })).contains("must be one of"));
}

#[test]
fn an_amount_by_hand_and_back() {
    let app = company("ko");
    let args = |n: Value| json!({ "action": "set_amount", "staff": 3, "item": "소득세", "amount": n, "why": "세액 조정" });
    let was = net(&app);
    let (shown, _) = approved(&app, "payroll_edit_ledger", args(json!(10_000)));
    assert!(shown.contains("→ 10,000원 (직접 넣은 금액)") && shown.contains("[까닭] 세액 조정"), "{shown}");
    assert!(net(&app) != was && tool(&app, "payroll_ledger", json!({ "staff": 3 }))["people"][0]["by_hand"] == json!(["소득세"]));
    approved(&app, "payroll_edit_ledger", args(Value::Null));
    assert_eq!(net(&app), was);
}

#[test]
fn closes_with_what_is_left_on_the_card() {
    let app = company("ko");
    let (shown, _) = approved(&app, "payroll_edit_ledger", json!({ "action": "close_ledger" }));
    assert!(shown.contains("여은설 님이 2026년 12월 15일에 입사해") && shown.contains("17,964,335원"), "{shown}");
    assert_eq!(tool(&app, "payroll_ledger", json!({}))["closed"], true);
    let (_, _) = approved(&app, "payroll_edit_ledger", json!({ "action": "reopen_ledger" }));
    assert_eq!(tool(&app, "payroll_ledger", json!({}))["closed"], false);
    tool(&app, "payroll_edit_staff", json!({ "action": "add_staff", "staff_rows": [{ "name": "새 사람", "joined": "2026-12-01" }] }));
    assert!(!no_card(&app, "payroll_edit_ledger", json!({ "action": "close_ledger" })).is_empty());
}

#[test]
fn staff_need_a_card_only_when_something_there_changes() {
    let app = company("ko");
    let v = tool(&app, "payroll_edit_staff", json!({ "action": "add_staff", "staff_rows": [{ "name": "새 사람", "joined": "2026-12-01" }, { "name": "또 사람", "joined": "2026-12-01", "dept": "개발팀" }] }));
    assert_eq!(v["ids"], json!([7, 8]));
    let again = refused(&app, "payroll_edit_staff", json!({ "action": "add_staff", "staff_rows": [{ "name": "새 사람", "joined": "2026-12-01" }] }));
    assert!(again.contains("id 7"), "{again}");
    tool(&app, "payroll_edit_staff", json!({ "action": "fill_staff", "staff_rows": [{ "staff": 7, "dept": "관리팀", "number": "E007" }] }));
    let e = refused(&app, "payroll_edit_staff", json!({ "action": "fill_staff", "staff_rows": [{ "staff": 7, "title": "사원" }, { "staff": 3, "dept": "관리팀" }] }));
    assert!(e.contains("change_staff") && tool(&app, "payroll_staff", json!({ "staff": 7 }))["people"][0].get("title").is_none(), "{e}");
    let e = refused(&app, "payroll_edit_staff", json!({ "action": "fill_staff", "staff_rows": [{ "staff": 7, "left": "2026-12-20" }] }));
    assert!(e.contains("change_staff"), "{e}");
    let args = json!({ "action": "change_staff", "staff_rows": [{ "staff": 3, "dept": "관리팀", "title": null }] });
    assert!(refused(&app, "payroll_edit_staff", args.clone()).contains("approval"));
    let (shown, _) = approved(&app, "payroll_edit_staff", args);
    assert!(shown.contains("곽민재: 부서 개발팀 → 관리팀, 직급 선임 → 없음"), "{shown}");
    let (shown, _) = approved(&app, "payroll_edit_staff", json!({ "action": "delete_staff", "staff": 8 }));
    assert!(shown.contains("또 사람"), "{shown}");
    assert!(!no_card(&app, "payroll_edit_staff", json!({ "action": "delete_staff", "staff": 3 })).is_empty());
}

#[test]
fn pay_terms_show_what_changes_and_by_how_much() {
    let app = company("ko");
    let was = net(&app);
    let (shown, v) = approved(&app, "payroll_edit_staff", json!({ "action": "set_terms", "terms": [{ "staff": "곽민재", "amounts": { "기본급": 3_500_000 } }] }));
    assert!(shown.contains("곽민재, 2026년 12월부터: 기본급 3,300,000원 → 3,500,000원"), "{shown}");
    assert!(net(&app) > was && v["ledgers_changed"][0]["people"][0]["id"] == 3);
    let (_, _) = approved(&app, "payroll_edit_staff", json!({ "action": "delete_terms", "staff": 3, "since": M }));
    assert_eq!(net(&app), was);
    let e = no_card(&app, "payroll_edit_staff", json!({ "action": "set_terms", "terms": [{ "staff": 3, "amounts": { "연장근로수당": 1 } }] }));
    assert!(e.contains("payroll_records"), "{e}");
    // From a closed month on: that ledger stays.
    let (shown, _) = approved(&app, "payroll_edit_staff", json!({ "action": "set_terms", "terms": [{ "staff": 3, "since": "2026-11", "amounts": { "기본급": 3_400_000 } }] }));
    assert!(shown.contains("확정한 대장은 바뀌지 않아요"), "{shown}");
    let e = no_card(&app, "payroll_edit_staff", json!({ "action": "set_terms", "terms": [{ "staff": 3, "since": "2026-11", "amounts": { "기본급": 3_400_000 } }] }));
    assert!(e.contains("already so"), "{e}");
}

#[test]
fn setup_shows_how_open_ledgers_change() {
    let app = company("ko");
    let edit = |args: Value| approved(&app, "payroll_edit_item", args);
    let rate = |args: Value| approved(&app, "payroll_edit_rate", args);
    let (shown, _) = rate(json!({ "action": "set_rate", "since": M, "employ": 1 }));
    assert!(shown.contains("고용보험 0.9% → 1%") && shown.contains("[2026년 12월 실지급] 합계 17,964,335원 → "), "{shown}");
    rate(json!({ "action": "reset_rates" }));
    assert_eq!(net(&app), 17_964_335);
    let (_, v) = edit(json!({ "action": "add_item", "name": "야간 특근", "side": "pay", "kind": "hours", "times": 2 }));
    let (shown, _) = edit(json!({ "action": "change_item", "item": "야간 특근", "times": 2.5 }));
    assert!(shown.contains("야간 특근: 배율 2 → 2.5"), "{shown}");
    assert!(v["id"].is_i64());
    edit(json!({ "action": "delete_item", "item": v["id"] }));
    let (shown, _) = approved(&app, "payroll_edit_settings", json!({ "action": "set_settings", "company": "새 이름", "pay_on": 10 }));
    assert!(shown.contains("회사 이름 예시 회사 → 새 이름") && shown.contains("→ 10일"), "{shown}");
    assert!(!no_card(&app, "payroll_edit_item", json!({ "action": "change_item", "item": "소득세", "name": "세금" })).is_empty());
}

#[test]
fn the_sample_comes_and_goes() {
    let app = App::test("ko");
    assert!(refused(&app, "payroll_ledger", json!({})).contains("no ledger yet"));
    assert_eq!(tool(&app, "payroll_sample", json!({ "action": "load_sample" }))["month"], call(&app, "state", json!({}))["ledger"]["month"]);
    assert!(!refused(&app, "payroll_sample", json!({ "action": "load_sample" })).is_empty());
    let (shown, _) = approved(&app, "payroll_sample", json!({ "action": "clear_sample" }));
    assert!(shown.contains("[예시 직원] 6") && shown.contains("[예시 대장] 2"), "{shown}");
    assert_eq!(tool(&app, "payroll_ledgers", json!({}))["employees"], 0);
}

#[test]
fn three_hundred_people_fit() {
    let app = company("ko");
    for part in 0..2 {
        let rows: Vec<Value> = (0..150).map(|n| json!({ "name": format!("사람{}", part * 150 + n), "joined": "2026-12-01", "dept": "현장", "number": format!("N{}", part * 150 + n) })).collect();
        tool(&app, "payroll_edit_staff", json!({ "action": "add_staff", "staff_rows": rows }));
    }
    let many = |n: i64| -> Vec<Value> { (0..n).map(|k| json!({ "staff": 7 + k, "amounts": { "기본급": 3_000_000 } })).collect() };
    for from in [0, 1] {
        let rows: Vec<Value> = many(300).into_iter().skip(from * 150).take(150).collect();
        approved(&app, "payroll_edit_staff", json!({ "action": "set_terms", "terms": rows }));
    }
    let records: Vec<Value> = (0..200).map(|k| json!({ "staff": 7 + k, "item": "overtime", "value": 8, "quote": "연장 8시간" })).collect();
    let (shown, _) = approved(&app, "payroll_records", json!({ "records": records }));
    // Everyone who is approved stands there.
    assert!((0..200).all(|k| shown.contains(&format!("사람{k}: "))), "{shown}");
    let v = tool(&app, "payroll_ledger", json!({}));
    assert!((v["people"].as_array().unwrap().len(), &v["next_offset"]) == (50, &json!(50)) && v.to_string().len() < 60_000, "{}", v.to_string().len());
    let v = tool(&app, "payroll_ledger", json!({ "offset": 300 }));
    assert!(v["people"].as_array().unwrap().len() == 6 && v.get("next_offset").is_none());
    assert!(tool(&app, "payroll_compare", json!({})).to_string().len() < 60_000 && tool(&app, "payroll_staff", json!({})).to_string().len() < 60_000);
    let (shown, _) = approved(&app, "payroll_edit_rate", json!({ "action": "set_rate", "since": M, "employ": 1 }));
    assert!(shown.contains("그 밖에"), "{shown}");
}
