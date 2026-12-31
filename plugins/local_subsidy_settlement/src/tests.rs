//! The rules with the examples and the edges of the plan, and each way from the screen to the storage and back.
use crate::app::This;
use crate::money::*;
use crate::store::{Book, day};
use crate::{ai, bank, sample, store, table};
use calamine::{Data, Reader, Xlsx, open_workbook};
use plugin_kit::rpc::Fault;
use plugin_kit::serde_json::{self, Value, json};
use plugin_kit::{App, db};
use std::fs;
use std::sync::Arc;
use std::time::Instant;

fn app() -> Arc<App> {
    App::test(This, env!("CARGO_MANIFEST_DIR"), "ko")
}

fn call(app: &App, method: &str, a: Value) -> Value {
    app.call(method, &a).unwrap_or_else(|f| panic!("{method}: {}", f.1))
}

/// A change that has to work.
fn ok(app: &App, method: &str, a: Value) -> Value {
    let v = call(app, method, a);
    assert_eq!(v["ok"], true, "{method}: {v}");
    v
}

fn refused(app: &App, method: &str, a: Value, key: &str) -> Value {
    let v = call(app, method, a);
    assert_eq!(v["refused"]["key"], key, "{method}: {v}");
    v["refused"].clone()
}

fn fault(app: &App, method: &str, a: Value) -> String {
    match app.call(method, &a) {
        Err(Fault(_, m)) => m,
        Ok(v) => panic!("{method}: {v}"),
    }
}

fn tool(app: &App, name: &str, a: Value) -> Value {
    app.tool(&format!("local_subsidy_settlement_{name}"), &a, None, false).unwrap_or_else(|f| panic!("{name}: {}", f.1))["result"].clone()
}

fn told(app: &App, name: &str, a: Value) -> String {
    match app.tool(&format!("local_subsidy_settlement_{name}"), &a, None, false) {
        Err(Fault(_, m)) => m,
        Ok(v) => panic!("{name}: {v}"),
    }
}

fn list(v: &Value) -> &Vec<Value> {
    v.as_array().unwrap_or_else(|| panic!("not a list: {v}"))
}

/// A project with one category, and the id of its account.
fn project(app: &App, grant: A, fields: Value) -> (i64, i64) {
    let mut f = json!({ "name": "골목 정원 가꾸기", "year": 2026, "start": "2026-04-01", "end": "2026-09-30", "grant": grant });
    for (k, v) in fields.as_object().into_iter().flatten() {
        f[k] = v.clone();
    }
    let id = ok(app, "project.save", json!({ "fields": f, "categories": [{ "name": "재료비", "budget": grant }] }))["id"].as_i64().unwrap();
    let p = call(app, "state", json!({ "project": id }))["project"].clone();
    (id, list(&p["accounts"]).iter().find(|a| a["kind"] == "own").unwrap()["id"].as_i64().unwrap())
}

fn category(app: &App, project: i64) -> i64 {
    call(app, "state", json!({ "project": project }))["project"]["categories"][0]["id"].as_i64().unwrap()
}

fn lines(app: &App, project: i64) -> Vec<Value> {
    list(&call(app, "lines", json!({ "project": project, "show": "all" }))["rows"]).clone()
}

fn find(app: &App, project: i64, memo: &str) -> Value {
    lines(app, project).into_iter().find(|r| r["memo"] == memo).unwrap_or_else(|| panic!("no line {memo}"))
}

fn group(review: &Value, key: &str) -> i64 {
    list(&review["bank"]["groups"]).iter().find(|g| g["key"] == key).unwrap()["amount"].as_i64().unwrap()
}

fn review(app: &App, project: i64) -> Value {
    let r = call(app, "review", json!({ "project": project }));
    if let Some(d) = r["bank"]["diff"].as_i64() {
        assert_eq!(list(&r["bank"]["groups"]).iter().map(|g| g["amount"].as_i64().unwrap()).sum::<i64>(), d, "the groups explain the whole difference");
    }
    r
}

/// The model answers with this.
fn model(app: &App, answer: Value) {
    app.host.stand_in(move |method, _| {
        assert_eq!(method, "host.model_json");
        Ok(json!({ "value": answer }))
    });
}

// ---------- the rules ----------

const G: A = [12_500_000, 7_500_000, 5_000_000];
const SMALL: A = [800_000, 0, 200_000];

#[test]
fn shares_are_rounded_to_whole_percents() {
    assert_eq!(percents(G), Some([50, 30, 20]));
    assert_eq!(percents([335, 335, 330]), Some([34, 34, 33]));
    assert_eq!(percents([0; 3]), None);
    assert_eq!(rounded(500, 600, 1000), Some(833));
    assert_eq!(rounded(100, 600, 1000), Some(167));
    assert_eq!(rounded(1, 0, 100), None);
    assert_eq!(percents([MOST; 3]), Some([33, 33, 33]));
}

#[test]
fn an_amount_is_divided_by_the_budget() {
    assert_eq!(by_weight(82_800, [3, 2, 1]), Some([41_400, 27_600, 13_800]));
    assert_eq!(by_weight(100, [1, 1, 1]), Some([34, 33, 33]));
    assert_eq!(by_weight(5, [0; 3]), None);
    assert_eq!(by_weight(MOST, [MOST, MOST, 0]).map(|a| sum(&a)), Some(MOST));
}

#[test]
fn interest_is_divided_by_whole_percents() {
    assert_eq!(by_percent(100_000, [100_000_000, 0, 10_000_000]), Some([91_000, 0, 9_000]));
    assert_eq!(by_percent(12_430, G), Some([6_215, 3_729, 2_486]));
    assert_eq!(by_percent(100, [335, 335, 330]), Some([33, 34, 33]));
    assert_eq!(by_percent(0, G), Some([0; 3]));
    assert_eq!(by_percent(5, [0; 3]), None);
    assert_eq!(by_subsidy(12_430, G), Some([7_707, 4_723, 0]));
    assert_eq!(by_subsidy(5, [0, 0, 100]), None);
    assert_eq!([6_215, 3_729].map(cut_to_ten), [6_210, 3_720]);
}

#[test]
fn the_own_share_has_to_be_met() {
    assert!(matches!(own_share(SMALL, [800_000, 0, 100_000]), Own::Short(80_000)));
    assert!(matches!(own_share(SMALL, [8_040, 0, 1_960]), Own::RoundedSame(_)));
    assert!(matches!(own_share(SMALL, [800_000, 0, 200_000]), Own::Ok));
    assert!(matches!(own_share(SMALL, [0; 3]), Own::None));
    assert!(matches!(own_share([1, 1, 0], [1, 1, 0]), Own::None));
}

#[test]
fn what_is_left_goes_back_fund_by_fund() {
    let spent = [11_517_200, 6_800_000, 4_630_000];
    assert_eq!(back_simple(G, spent, [0; 3]).rest, [982_800, 700_000]);
    let b = back_simple(G, spent, [100_000, 0, 0]);
    assert_eq!((b.total(), b.denied), (1_782_800, [100_000, 0]));
    let b = back_simple([100, 100, 0], [150, 50, 0], [0; 3]);
    assert_eq!(b.rest, [0, 50]);
    assert_eq!(back_simple([0; 3], [0; 3], [0; 3]).total(), 0);
}

#[test]
fn what_goes_back_by_the_planned_share() {
    let of = |g, e, d| back_ratio(g, e, d).total();
    assert_eq!(of(SMALL, [800_000, 0, 100_000], [0; 3]), 80_000);
    assert_eq!(of(SMALL, [800_000, 0, 100_000], [50_000, 0, 0]), 120_000);
    assert_eq!(back_ratio(SMALL, [800_000, 0, 100_000], [50_000, 0, 0]).denied, [40_000, 0]);
    assert_eq!(of(SMALL, [700_000, 0, 200_000], [0; 3]), 80_000);
    assert_eq!(back_simple(SMALL, [700_000, 0, 200_000], [0; 3]).total(), 100_000);
    assert_eq!(of(SMALL, [900_000, 0, 300_000], [0; 3]), 0);
    assert_eq!(of(G, [0; 3], [0; 3]), 20_000_000);
    assert_eq!(of([0; 3], [0; 3], [0; 3]), 0);
}

#[test]
fn the_report_is_due_two_months_after_the_end() {
    for (end, due) in [("2026-09-30", "2026-11-30"), ("2026-12-31", "2027-02-28"), ("2027-12-31", "2028-02-29"), ("2026-02-28", "2026-04-30"), ("2026-12-30", "2027-02-28")] {
        assert_eq!(report_due(day(end).unwrap()), day(due), "{end}");
    }
    assert!(may_need_audit([200_000_000, 100_000_000, 0]) && !may_need_audit([200_000_000, 99_999_999, 5]));
}

#[test]
fn days_and_amounts_of_a_bank() {
    let on = |t: &str| bank::day_of(t).map(|(d, time)| (d.year, d.month, d.day, time));
    for t in ["2026-04-10", "2026.04.10", "2026/4/10", "20260410", "26.04.10"] {
        assert_eq!(on(t), Some((Some(2026), 4, 10, None)), "{t}");
    }
    assert_eq!(on("2026-04-10 09:30:00").and_then(|x| x.3).as_deref().map(|t| &t[..5]), Some("09:30"));
    assert_eq!(on("04.10").map(|x| (x.0, x.1, x.2)), Some((None, 4, 10)));
    assert!(on("2026-13-01").is_none() && on("").is_none() && on("합계").is_none());
    for (t, n) in [("1,234원", 1234), (" 5 000 ", 5000), ("-", 0), ("", 0), ("(300)", -300), ("△300", -300), ("-300", -300)] {
        assert_eq!(bank::amount_of(t), Ok(n), "{t}");
    }
    assert!(bank::amount_of("1.5").is_err() && bank::amount_of("abc").is_err() && bank::amount_of("99999999999999999999999").is_err());
}

#[test]
fn words_say_what_a_line_may_be() {
    let of = |w: &str, i, o| bank::guess(w, i, o, G).map(|g| g["kind"].as_str().unwrap().to_string()).unwrap_or_default();
    assert_eq!(of("부가가치세 환급", 5, 0), "vat");
    assert_eq!(of("보조금 입금", 5, 0), "grant");
    assert_eq!(of("보조금 이자", 5, 0), "interest");
    assert_eq!(of("자부담 통장 이자", 5, 0), "interest");
    assert_eq!(of("입금", 12_500_000, 0), "grant");
    assert_eq!(of("입금", 5_000_000, 0), "own");
    assert_eq!(of("결산이자", 5, 0), "interest");
    assert_eq!(of("이자소득세", 0, 5), "interest");
    assert_eq!(of("이자", 0, 5), "");
    assert_eq!(of("보조금 반납", 0, 5), "giveback");
    assert_eq!(of("목재상사 환불", 5, 0), "refund");
    assert_eq!(of("수강료", 5, 0), "income");
    assert_eq!(of("목재상사", 0, 5), "");
}

// ---------- the sample, from its start to its end ----------

fn loaded(app: &App) -> i64 {
    ok(app, "sample.load", json!({}))["project"].as_i64().unwrap()
}

/// What a person does with the two lines that are left.
fn solve(app: &App, p: i64) {
    let line = find(app, p, "목재상사 환불");
    let found = call(app, "matches", json!({ "project": p, "line": line["id"] }));
    let wood = list(&found["items"]).iter().map(|i| &i["spendings"][0]).find(|x| x["date"].as_str().unwrap().ends_with("07-03")).unwrap_or_else(|| panic!("{found}")).clone();
    ok(app, "refund.save", json!({ "line": line["id"], "line_rev": line["rev"], "parts": [{ "spending": wood["id"], "amount": [82_800, 0, 0] }] }));
    let banner = find(app, p, "현수막 추가");
    let kinds = call(app, "state", json!({ "project": p }))["project"]["categories"].clone();
    let promo = list(&kinds).iter().find(|k| k["name"] == "홍보비").unwrap()["id"].clone();
    ok(app, "spend.save", json!({ "project": p, "line": banner["id"], "line_rev": banner["rev"], "parts": [{ "text": "현수막", "party": "", "pay": "transfer", "number": "", "category": promo, "amount": [0, 0, 30_000] }] }));
}

#[test]
fn the_sample_starts_with_a_difference_and_ends_without() {
    let app = app();
    let p = loaded(&app);
    assert_eq!(loaded(&app), p, "a second one is not made");
    let r = review(&app, p);
    assert_eq!((r["bank"]["balance"].clone(), r["bank"]["settle"].clone(), r["bank"]["diff"].clone()), (json!(2_065_230), json!(2_000_000), json!(65_230)));
    assert_eq!(["interest", "refund", "unbooked", "other", "unexplained"].map(|k| group(&r, k)), [12_430, 82_800, -30_000, 0, 0]);
    assert_eq!(r["bank"]["solved"], Value::Null);

    solve(&app, p);
    let r = review(&app, p);
    assert_eq!(r["funds"].as_array().unwrap().iter().map(|f| f["spent"].as_i64().unwrap()).collect::<Vec<_>>(), [11_517_200, 6_800_000, 4_630_000]);
    assert_eq!((r["sum"]["spent"].clone(), r["bank"]["settle"].clone(), r["bank"]["diff"].clone()), (json!(22_947_200), json!(2_052_800), json!(12_430)));
    assert_eq!(r["bank"]["solved"], "interest");
    assert_eq!(r["back"]["sum"], 1_692_744);
    assert_eq!(r["back"]["total"], json!([982_800 + 6_215, 700_000 + 3_729]));
    assert_eq!(r["back"]["own_part"], 2_486);

    ok(&app, "review.set", json!({ "project": p, "rev": r["rev"], "floor10": true }));
    assert_eq!(review(&app, p)["back"]["rows"][2]["amount"], json!([6_210, 3_720]));
    let own = call(&app, "state", json!({ "project": p }))["project"]["accounts"][0].clone();
    ok(&app, "account.balance", json!({ "id": own["id"], "rev": own["rev"], "balance": 2_000_000 }));
    assert_eq!(group(&review(&app, p), "unexplained"), -65_230);
}

#[test]
fn money_given_back_and_not_paid_yet() {
    let app = app();
    let p = loaded(&app);
    let kind = category(&app, p);
    ok(&app, "spend.save", json!({ "project": p, "parts": [{ "date": "2026-09-29", "text": "늦은 값", "category": kind, "amount": [350_000, 0, 0] }] }));
    let r = review(&app, p);
    assert_eq!((r["bank"]["settle"].clone(), r["bank"]["diff"].clone(), group(&r, "unbooked")), (json!(1_650_000), json!(415_230), 320_000));
    let row = call(&app, "lines", json!({ "project": p, "show": "unpaid" }))["rows"][0].clone();
    ok(&app, "spend.delete", json!({ "id": row["id"], "rev": row["rev"] }));
    solve(&app, p);
    let account = lines(&app, p)[0]["account"].clone();
    let key = ok(&app, "line.add", json!({ "project": p, "account": account, "date": "2026-11-01", "memo": "보조금 반납", "party": "", "side": "out", "amount": 1_000_000 }))["key"].clone();
    let l = find(&app, p, "보조금 반납");
    assert_eq!((l["key"].clone(), l["guess"]["kind"].clone()), (key, json!("giveback")));
    ok(&app, "lines.kind", json!({ "rows": [{ "id": l["id"], "rev": l["rev"] }], "kind": "giveback" }));
    let r = review(&app, p);
    assert_eq!((r["back"]["returned"].clone(), r["back"]["left"].clone(), group(&r, "other")), (json!(1_000_000), json!(692_744), -1_000_000));
}

#[test]
fn clearing_the_sample_leaves_the_rest() {
    let app = app();
    let (mine, _) = project(&app, G, json!({}));
    let p = loaded(&app);
    let card = app.card("local_subsidy_settlement_sample", &json!({ "action": "clear" }), "ko").unwrap();
    assert!(list(&card["rows"]).iter().any(|r| r["value"].as_str().unwrap().contains("되돌릴 수 없어요")));
    solve(&app, p);
    let run = |stamp: &Value| app.tool("local_subsidy_settlement_sample", &json!({ "action": "clear" }), Some(stamp), false);
    assert!(run(&card["stamp"]).is_err(), "the card was for something else");
    let card = app.card("local_subsidy_settlement_sample", &json!({ "action": "clear" }), "ko").unwrap();
    run(&card["stamp"]).unwrap();
    let c = app.db().unwrap();
    for t in ["lines", "spendings", "cancels", "undo", "returns"] {
        assert_eq!(db::count(&c, &format!("SELECT count(*) FROM {t}"), []).unwrap(), 0, "{t}");
    }
    assert_eq!(list(&call(&app, "state", json!({}))["projects"])[0]["id"], mine);
    assert_eq!(sample::year(day("2026-09-30").unwrap()), 2025);
    assert_eq!(sample::year(day("2026-10-01").unwrap()), 2026);
}

// ---------- reading files ----------

const STATEMENT: &str = "거래내역\n거래일시\t적요\t출금액\t입금액\t잔액\n2026.04.03 10:00\t보조금\t\t1,000\t1,000\n2026.04.05 11:00\t재료\t300\t\t700\n2026.04.05 11:00\t재료\t300\t\t400\n2026-02-30\t없는 날\t1\t\t399\n2026.04.06\t둘 다\t1\t1\t399\n";

#[test]
fn a_statement_is_added_once() {
    let app = app();
    let (p, account) = project(&app, G, json!({}));
    let a = json!({ "project": p, "account": account, "file": { "text": STATEMENT } });
    let seen = call(&app, "bank.read", a.clone());
    assert_eq!((seen["new"].clone(), seen["same"].clone(), seen["bad_n"].clone(), seen["header"].clone()), (json!(3), json!(0), json!(2), json!(1)), "{seen}");
    assert_eq!(seen["roles"], json!(["date", "memo", "out", "in", "balance"]));
    assert_eq!((seen["bad"][0]["why"].clone(), seen["bad"][1]["why"].clone()), (json!("bad.date"), json!("bad.both")));
    let done = ok(&app, "bank.save", a.clone());
    assert_eq!(done["added"], 3);
    let again = ok(&app, "bank.save", a);
    assert_eq!((again["added"].clone(), again["same"].clone()), (json!(0), json!(3)));
    assert_eq!(lines(&app, p).len(), 3);
    assert!(lines(&app, p).iter().all(|l| l["gap"].is_null()));
    ok(&app, "undo", json!({ "token": done["undo"] }));
    assert!(lines(&app, p).is_empty());
}

#[test]
fn a_statement_from_the_latest_line_down_and_a_gap() {
    let app = app();
    let (p, account) = project(&app, G, json!({}));
    let text = "거래일,적요,입금,출금,잔액\n04.06,셋째,100,,700\n04.05,\"둘째, 출금\",,300,600\n04.05,첫째,1000,,1000\n";
    let a = json!({ "project": p, "account": account, "file": { "text": text } });
    let seen = call(&app, "bank.read", a.clone());
    assert_eq!(seen["year_set"], 2026);
    ok(&app, "bank.save", a);
    let l = lines(&app, p);
    assert_eq!((l[0]["memo"].clone(), l[1]["memo"].clone(), l[1]["gap"].clone(), l[1]["date"].clone()), (json!("첫째"), json!("둘째, 출금"), json!(-100), json!("2026-04-05")));
}

fn base64(raw: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(raw)
}

#[test]
fn files_of_other_kinds() {
    let app = app();
    let (p, account) = project(&app, G, json!({}));
    let read = |name: &str, raw: &[u8]| app.call("bank.read", &json!({ "project": p, "account": account, "file": { "name": name, "base64": base64(raw) } }));
    let csv = "거래일,적요,입금,출금\n2026-04-01,느티나무,1000,\n";
    let (old, _, _) = encoding_rs::EUC_KR.encode(csv);
    let bom = [b"\xef\xbb\xbf", csv.as_bytes()].concat();
    for raw in [csv.as_bytes(), &old, &bom] {
        let v = read("a.csv", raw).unwrap();
        assert_eq!((v["new"].clone(), v["head"][1][1].clone()), (json!(1), json!("느티나무")));
    }
    let mut book = rust_xlsxwriter::Workbook::new();
    let w = book.add_worksheet();
    for (c, t) in ["거래일", "적요", "입금", "출금"].iter().enumerate() {
        w.write_string(2, c as u16, *t).unwrap();
    }
    let format = rust_xlsxwriter::Format::new().set_num_format("yyyy-mm-dd");
    w.write_datetime_with_format(3, 0, rust_xlsxwriter::ExcelDateTime::from_ymd(2026, 4, 10).unwrap(), &format).unwrap();
    w.write_string(3, 1, "엑셀").unwrap();
    w.write_number(3, 2, 82_800.0).unwrap();
    let raw = book.save_to_buffer().unwrap();
    let v = read("a.xlsx", &raw).unwrap();
    assert_eq!((v["new"].clone(), v["bad_n"].clone()), (json!(1), json!(0)), "{v}");

    // Nothing may panic, whatever is in it.
    for name in ["a.xlsx", "a.xls", "a.csv", "a.hwp"] {
        for raw in [&raw[..raw.len() / 2], &[0u8; 64], b"PK\x03\x04", b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1", b"%PDF-1.7", b"\xff\xfe\x00", b""] {
            let _ = read(name, raw);
        }
    }
    let mut holey = raw.clone();
    for n in (0..holey.len()).step_by(97) {
        holey[n] ^= 0x5a;
    }
    let _ = read("a.xlsx", &holey);
    let e = |r: plugin_kit::rpc::Rpc| r.unwrap_err().1;
    assert_eq!(e(read("a.pdf", b"%PDF-1.7 x")), "error.unknown_file");
    assert_eq!(e(read("a.csv", &vec![b'a'; table::BYTES + 1])), "error.too_big");
    assert_eq!(e(read("a.csv", "a,b\n".repeat(table::LINES + 200).as_bytes())), "error.too_many");
}

#[test]
fn only_files_of_the_data_folder() {
    let app = app();
    let (p, account) = project(&app, G, json!({}));
    let data = app.env().data;
    let outside = data.with_extension("outside.csv");
    fs::write(&outside, "거래일,적요,입금,출금\n2026-04-01,밖,1000,\n").unwrap();
    fs::copy(&outside, data.join("in.csv")).unwrap();
    let read = |path: &str| app.call("bank.read", &json!({ "project": p, "account": account, "file": { "name": "a.csv", "path": path } }));
    assert_eq!(read("in.csv").unwrap()["new"], 1);
    assert_eq!(read(data.join("in.csv").to_str().unwrap()).unwrap()["new"], 1);
    let up = format!("../{}", outside.file_name().unwrap().to_str().unwrap());
    for path in [outside.to_str().unwrap(), &up, "none.csv", "."] {
        assert_eq!(read(path).unwrap_err().1, "error.unknown_file", "{path}");
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, data.join("link.csv")).unwrap();
        assert_eq!(read("link.csv").unwrap_err().1, "error.unknown_file");
    }
    fs::remove_file(outside).unwrap();
}

// ---------- two people at once, refusals and undo ----------

#[test]
fn a_change_made_on_old_ground_does_nothing() {
    let app = app();
    let p = loaded(&app);
    let l = find(&app, p, "현수막 추가");
    ok(&app, "line.save", json!({ "id": l["id"], "rev": l["rev"], "note": "확인함" }));
    let v = call(&app, "line.save", json!({ "id": l["id"], "rev": l["rev"], "note": "늦음" }));
    assert_eq!(v["conflict"]["now"]["note"], "확인함");
    let other = find(&app, p, "목재상사 환불");
    let v = call(&app, "lines.delete", json!({ "rows": [{ "id": other["id"], "rev": other["rev"] }, { "id": l["id"], "rev": l["rev"] }] }));
    assert_eq!(list(&v["conflict"]["now"]["rows"]).len(), 1);
    assert_eq!(lines(&app, p).len(), 15, "one stale line stops all");
    assert_eq!(call(&app, "line.save", json!({ "id": 999_999, "rev": 1 }))["gone"], true);
    assert_eq!(call(&app, "detail", json!({ "project": p, "key": "e999" }))["gone"], true);
    assert_eq!(fault(&app, "review", json!({ "project": 999 })), "error.no_project");
    let s = call(&app, "state", json!({ "project": p }))["project"].clone();
    ok(&app, "project.save", json!({ "id": p, "rev": s["rev"], "fields": { "memo": "", "region": "나루시" } }));
    assert_eq!(call(&app, "project.save", json!({ "id": p, "rev": s["rev"], "fields": { "region": "x" } }))["conflict"]["now"]["region"], "나루시");
    assert!(told(&app, "edit_bank_line", json!({ "action": "change", "line": l["id"], "rev": l["rev"], "note": "x" })).contains("rev"));
}

#[test]
fn what_does_not_fit_is_refused() {
    let app = app();
    let p = loaded(&app);
    let (banner, back, kind) = (find(&app, p, "현수막 추가"), find(&app, p, "목재상사 환불"), category(&app, p));
    let row = |l: &Value| json!([{ "id": l["id"], "rev": l["rev"] }]);
    refused(&app, "lines.kind", json!({ "rows": row(&banner), "kind": "grant" }), "error.wrong_side");
    let save = |amount: Value, category: Value| json!({ "project": p, "line": banner["id"], "line_rev": banner["rev"], "parts": [{ "text": "", "category": category, "amount": amount }] });
    assert_eq!(refused(&app, "spend.save", save(json!([0, 0, 20_000]), json!(kind)), "error.sum_line")["vars"]["amount"], 10_000);
    refused(&app, "spend.save", save(json!([0, 0, 30_000]), json!(999)), "error.no_category");
    refused(&app, "spend.save", save(json!([0, 0, 0]), json!(kind)), "error.no_amount");
    refused(&app, "spend.save", save(json!([0, 0, -1]), json!(kind)), "error.amount");
    let spent = call(&app, "spendings", json!({ "project": p }))["items"][0].clone();
    let refund = |amount: Value| json!({ "line": back["id"], "line_rev": back["rev"], "parts": [{ "spending": spent["id"], "amount": amount }] });
    assert_eq!(refused(&app, "refund.save", refund(json!([82_801, 0, 0])), "error.over_line")["vars"]["amount"], 1);
    let cancel = |amount: Value| json!({ "spending": spent["id"], "spending_rev": spent["rev"], "date": "2026-09-20", "amount": amount });
    refused(&app, "cancel.save", cancel(json!([9_000_000, 0, 0])), "error.over_spending");
    refused(&app, "deny.save", json!({ "spending": spent["id"], "rev": spent["rev"], "amount": [9_000_000, 0, 0], "opinion": "" }), "error.over_spending");
    let k = call(&app, "state", json!({ "project": p }))["project"]["categories"][0].clone();
    assert_eq!(refused(&app, "category.delete", json!({ "id": k["id"], "rev": k["rev"] }), "error.category_used")["vars"]["n"], 3);
    refused(&app, "project.save", json!({ "fields": { "name": " " } }), "error.name");
    refused(&app, "project.save", json!({ "fields": { "name": "x", "start": "2026-05-01", "end": "2026-04-30" } }), "error.period");
    refused(&app, "project.save", json!({ "fields": { "name": "x", "start": "2026-02-30" } }), "error.date");
    refused(&app, "project.save", json!({ "fields": { "name": "x" }, "categories": [{ "name": "가", "budget": [0, 0, 0] }, { "name": "가", "budget": [0, 0, 0] }] }), "error.same_name");
    refused(&app, "return.save", json!({ "project": p, "kind": "income", "amount": 10, "split": [5, 3, 2], "reason": "" }), "error.need_reason");
    assert_eq!(refused(&app, "return.save", json!({ "project": p, "kind": "vat", "amount": 10, "split": [5, 3, 1], "reason": "" }), "error.sum_split")["vars"]["amount"], 1);
    assert_eq!(review(&app, p)["bank"]["diff"], 65_230, "none of it changed anything");
    assert_eq!(list(&call(&app, "state", json!({}))["projects"]).len(), 1);
}

/// Every table but the marks of changes, to compare two moments.
fn all(app: &App) -> Vec<String> {
    let c = app.db().unwrap();
    let mut out = vec![];
    for (t, columns) in [("lines", "id, date, kind, guess, note"), ("spendings", "id, line, date, category, a1, a2, a3"), ("cancels", "id, spending, line, a1, a2, a3"), ("categories", "id, name, pos"), ("returns", "id, kind, amount"), ("reasons", "category, fund, text"), ("forms", "id, name")] {
        out.extend(db::all(&c, &format!("SELECT '{t} ' || json_array({columns}) FROM {t} ORDER BY 1"), [], |r| r.get::<_, String>(0)).unwrap());
    }
    out
}

#[test]
fn everything_that_is_deleted_comes_back() {
    let app = app();
    let p = loaded(&app);
    solve(&app, p);
    let k = call(&app, "state", json!({ "project": p }))["project"]["categories"].clone();
    ok(&app, "reason.save", json!({ "category": k[0]["id"], "fund": 1, "text": "강사 일정", "rev": 0 }));
    let before = all(&app);
    let wood = lines(&app, p).into_iter().find(|l| l["date"].as_str().unwrap().ends_with("07-03")).unwrap();
    let refund = find(&app, p, "목재상사 환불");
    let spent = call(&app, "detail", json!({ "project": p, "key": wood["key"] }))["spendings"][0].clone();
    let row = |l: &Value| json!([{ "id": l["id"], "rev": l["rev"] }]);
    let undo = |method: &str, a: Value| {
        let token = ok(&app, method, a)["undo"].clone();
        assert_ne!(all(&app), before, "{method}");
        ok(&app, "undo", json!({ "token": token }));
        assert_eq!(all(&app), before, "{method}");
    };
    undo("lines.delete", json!({ "rows": [{ "id": wood["id"], "rev": wood["rev"] }, { "id": refund["id"], "rev": refund["rev"] }] }));
    let now = |key: &Value| call(&app, "detail", json!({ "project": p, "key": key }));
    undo("lines.kind", json!({ "rows": row(&now(&wood["key"])["row"]), "kind": "unrelated" }));
    let x = now(&wood["key"])["spendings"][0].clone();
    assert_eq!(x["id"], spent["id"]);
    undo("spend.delete", json!({ "id": x["id"], "rev": x["rev"] }));
    let x = now(&wood["key"])["spendings"][0].clone();
    undo("spend.unlink", json!({ "id": x["id"], "rev": x["rev"] }));
    let x = now(&wood["key"])["spendings"][0].clone();
    undo("cancel.delete", json!({ "id": x["cancels"][0]["id"], "rev": x["cancels"][0]["rev"] }));
    let k = call(&app, "state", json!({ "project": p }))["project"]["categories"].clone();
    undo("category.delete", json!({ "id": k[0]["id"], "rev": k[0]["rev"], "move_to": k[1]["id"] }));
    let r = review(&app, p)["returns"][0].clone();
    undo("return.delete", json!({ "project": p, "kind": r["kind"], "rev": r["rev"] }));
    assert_eq!(review(&app, p)["back"]["sum"], 1_692_744);
}

#[test]
fn everything_that_is_added_can_be_taken_back() {
    let app = app();
    let p = loaded(&app);
    let before = all(&app);
    let k = category(&app, p);
    let undo = |method: &str, a: Value| {
        let token = ok(&app, method, a)["undo"].clone();
        assert_ne!(all(&app), before, "{method}");
        ok(&app, "undo", json!({ "token": token }));
        assert_eq!(all(&app), before, "{method}");
    };
    let line = |memo: &str| find(&app, p, memo);
    let row = |memo: &str| json!([{ "id": line(memo)["id"], "rev": line(memo)["rev"] }]);
    undo("line.add", json!({ "project": p, "account": line("현수막 추가")["account"], "date": "2026-05-01", "memo": "a", "side": "in", "amount": 1 }));
    undo("lines.category", json!({ "project": p, "rows": row("현수막 추가"), "category": k }));
    undo("lines.take", json!({ "project": p, "rows": row("목재상사 환불"), "spend": false }));
    undo("lines.drop", json!({ "rows": row("목재상사 환불") }));
    let banner = line("현수막 추가");
    undo("spend.save", json!({ "project": p, "line": banner["id"], "line_rev": banner["rev"], "parts": [{ "category": k, "amount": [10_000, 0, 0] }, { "category": k, "amount": [0, 20_000, 0] }] }));
    let spent = || call(&app, "spendings", json!({ "project": p }))["items"][0].clone();
    let back = line("목재상사 환불");
    undo("refund.save", json!({ "line": back["id"], "line_rev": back["rev"], "parts": [{ "spending": spent()["id"], "amount": [1_000, 0, 0] }] }));
    undo("cancel.save", json!({ "spending": spent()["id"], "spending_rev": spent()["rev"], "date": "2026-09-20", "amount": [1_000, 0, 0] }));
}

#[test]
fn undo_gives_up_when_something_changed_or_time_passed() {
    let app = app();
    let p = loaded(&app);
    let l = find(&app, p, "현수막 추가");
    let row = json!([{ "id": l["id"], "rev": l["rev"] }]);
    let token = ok(&app, "lines.kind", json!({ "rows": row, "kind": "unrelated" }))["undo"].clone();
    let l = find(&app, p, "현수막 추가");
    ok(&app, "line.save", json!({ "id": l["id"], "rev": l["rev"], "note": "그 뒤" }));
    refused(&app, "undo", json!({ "token": token }), "error.undo_changed");
    refused(&app, "undo", json!({ "token": "none" }), "error.undo_gone");
    let l = find(&app, p, "현수막 추가");
    let token = ok(&app, "lines.delete", json!({ "rows": [{ "id": l["id"], "rev": l["rev"] }] }))["undo"].as_str().unwrap().to_string();
    let c = app.db().unwrap();
    let late = plugin_kit::now_ms() + 11 * 60_000;
    let f = crate::undo::undo(&c, &token, late).unwrap_err();
    assert!(f.1.contains("error.undo_gone"), "{}", f.1);
}

#[test]
fn a_card_bill_pays_several_spendings() {
    let app = app();
    let (p, account) = project(&app, [500_000, 0, 100_000], json!({}));
    let kind = category(&app, p);
    for n in [10_000, 20_000, 70_000] {
        ok(&app, "spend.save", json!({ "project": p, "parts": [{ "date": "2026-05-01", "text": "카드", "pay": "card", "category": kind, "amount": [n, 0, 0] }] }));
    }
    ok(&app, "line.add", json!({ "project": p, "account": account, "date": "2026-06-10", "memo": "카드대금", "side": "out", "amount": 30_000 }));
    let l = find(&app, p, "카드대금");
    let m = call(&app, "matches", json!({ "project": p, "line": l["id"] }));
    let set = list(&m["items"][0]["spendings"]).iter().map(|x| json!({ "id": x["id"], "rev": x["rev"] })).collect::<Vec<_>>();
    assert_eq!((m["by"].clone(), set.len()), (json!("rule"), 2));
    ok(&app, "spend.link", json!({ "line": l["id"], "line_rev": l["rev"], "spendings": set }));
    let l = find(&app, p, "카드대금");
    assert_eq!((l["kind"].clone(), l["linked"].clone(), l["left"].clone()), (json!("spend"), json!(30_000), json!(0)));
    let days = tool(&app, "report", json!({ "project": p }))["tables"][1]["text"].as_str().unwrap().to_string();
    assert!(days.contains("2026-05-01\t10,000") && days.contains("(미지급)"), "{days}");
    // A single spending cannot grow over the line that paid it.
    let x = call(&app, "detail", json!({ "project": p, "key": l["key"] }))["spendings"][0].clone();
    refused(&app, "spend.save", json!({ "project": p, "parts": [{ "id": x["id"], "rev": x["rev"], "category": kind, "amount": [50_000, 0, 0] }] }), "error.over_line");
}

#[test]
fn lines_go_under_a_category_and_budgets_can_be_exceeded() {
    let app = app();
    let (p, account) = project(&app, [300, 200, 100], json!({}));
    ok(&app, "line.add", json!({ "project": p, "account": account, "date": "2026-06-10", "memo": "목재", "side": "out", "amount": 82_800 }));
    let l = find(&app, p, "목재");
    ok(&app, "lines.category", json!({ "project": p, "rows": [{ "id": l["id"], "rev": l["rev"] }], "category": category(&app, p) }));
    let l = find(&app, p, "목재");
    assert_eq!((l["spent"][0]["amount"].clone(), l["over"].clone()), (json!([41_400, 27_600, 13_800]), json!(true)));
    let r = review(&app, p);
    assert_eq!((r["over_funds"].clone(), r["categories"][0]["over"].clone()), (json!([1, 2, 3]), json!(true)));
    assert!(list(&r["checks"]).iter().any(|c| c["key"] == "check.over"));
}

#[test]
fn two_accounts_and_interest_changed_by_hand() {
    let app = app();
    let (p, own) = project(&app, G, json!({ "escrow": true }));
    let r = review(&app, p);
    assert_eq!(r["bank"]["missing"], "lines");
    assert_eq!(list(&r["returns"]).iter().map(|x| x["kind"].as_str().unwrap()).collect::<Vec<_>>(), ["interest_escrow", "interest_own", "income", "vat"]);
    ok(&app, "line.add", json!({ "project": p, "account": own, "date": "2026-06-10", "memo": "결산이자", "side": "in", "amount": 12_430 }));
    assert_eq!(review(&app, p)["bank"]["missing"], "escrow");
    let l = find(&app, p, "결산이자");
    ok(&app, "lines.take", json!({ "project": p, "spend": false }));
    assert_eq!(find(&app, p, "결산이자")["kind"], "interest");
    assert_eq!(review(&app, p)["back"]["sum"], Value::Null, "nobody divided it yet");
    ok(&app, "return.save", json!({ "project": p, "kind": "interest_own", "amount": null, "split": [6_000, 4_000, 2_430], "reason": "" }));
    assert_eq!(review(&app, p)["returns"][1]["by_hand"], true);
    ok(&app, "line.add", json!({ "project": p, "account": own, "date": "2026-07-10", "memo": "결산이자", "side": "in", "amount": 2_570 }));
    ok(&app, "lines.take", json!({ "project": p, "spend": false }));
    let r = review(&app, p);
    assert_eq!((r["returns"][1]["stale"].clone(), r["returns"][1]["split"].clone(), r["back"]["sum"].clone()), (json!({ "from": 12_430, "to": 15_000 }), Value::Null, Value::Null));
    refused(&app, "return.save", json!({ "project": p, "kind": "interest_escrow", "amount": 12_430, "split": [7_707, 4_722, 1], "reason": "" }), "error.escrow_own");
    ok(&app, "return.save", json!({ "project": p, "kind": "interest_escrow", "amount": 12_430, "split": [7_707, 4_723, 0], "reason": "" }));
    assert_eq!(review(&app, p)["returns"][0]["by_hand"], false);
    let _ = l;
    let state = call(&app, "state", json!({ "project": p }))["project"].clone();
    let escrow = list(&state["accounts"]).iter().find(|a| a["kind"] == "escrow").unwrap()["id"].clone();
    ok(&app, "line.add", json!({ "project": p, "account": escrow, "date": "2026-06-10", "memo": "x", "side": "in", "amount": 5 }));
    refused(&app, "project.save", json!({ "id": p, "rev": state["rev"], "fields": { "escrow": false } }), "error.escrow_lines");
}

#[test]
fn empty_projects_have_no_numbers_to_divide_by() {
    let app = app();
    let (p, _) = project(&app, [0; 3], json!({ "end": "" }));
    let r = review(&app, p);
    assert_eq!((r["funds"][0]["ratio"].clone(), r["sum"]["ratio"].clone(), r["own"]["state"].clone(), r["back"]["sum"].clone()), (Value::Null, Value::Null, json!("none"), json!(0)));
    for form in ["legal", "funds", "category"] {
        assert_eq!(call(&app, "report", json!({ "project": p, "form": form }))["empty"], true);
    }
    for (by, why) in [("budget", "error.no_rate"), ("grant", "return.no_grant"), ("escrow", "return.no_grant")] {
        assert_eq!(call(&app, "split", json!({ "project": p, "category": category(&app, p), "amount": 10, "by": by })), json!({ "amount": null, "why": why }));
    }
    assert_eq!(call(&app, "state", json!({ "project": p }))["project"]["due"], Value::Null);
    assert_eq!(call(&App::test(This, env!("CARGO_MANIFEST_DIR"), "ko"), "widget", json!({}))["project"], Value::Null);
}

// ---------- the report ----------

fn sheets_of(app: &App, file: &Value) -> Vec<(String, Vec<Vec<Data>>)> {
    let mut book: Xlsx<_> = open_workbook(app.env().data.join(file.as_str().unwrap())).unwrap();
    let names = book.sheet_names().to_vec();
    names.into_iter().map(|n| (n.clone(), book.worksheet_range(&n).unwrap().rows().map(<[Data]>::to_vec).collect())).collect()
}

fn has_row(rows: &[Vec<Data>], first: &str, numbers: &[i64]) -> bool {
    rows.iter().any(|r| r[0] == Data::String(first.into()) && numbers.iter().all(|n| r.contains(&Data::Float(*n as f64))))
}

#[test]
fn the_three_forms_agree_with_the_review() {
    let app = app();
    let p = loaded(&app);
    solve(&app, p);
    let k = call(&app, "state", json!({ "project": p }))["project"]["categories"][0].clone();
    ok(&app, "reason.save", json!({ "category": k["id"], "fund": 1, "text": "=1+1", "rev": 0 }));
    let legal = call(&app, "report", json!({ "project": p, "form": "legal" }));
    assert_eq!(legal["tables"][0]["rows"][0]["cells"], json!(["계", 25_000_000, 100, 22_947_200, 100, 2_052_800, 12_430, ""]));
    assert_eq!(legal["tables"][0]["rows"][1]["cells"], json!(["보조금", 20_000_000, 80, 18_317_200, 80, 1_682_800, 9_944, "강사비: =1+1"]));
    assert_eq!((legal["mismatch"].clone(), legal["empty"].clone()), (json!(false), json!(false)));
    let days = list(&legal["tables"][1]["rows"]);
    let sum: i64 = days.iter().filter(|r| r["kind"] == "row").map(|r| r["cells"][3].as_i64().unwrap()).sum();
    assert_eq!(sum, 22_947_200);
    let at = days.iter().position(|r| r["cells"][3] == -82_800).unwrap();
    assert!(days[at]["cells"][4].as_str().unwrap().starts_with("취소: 목재와 공구 2차") && days[at]["cells"][2].as_str().unwrap().ends_with("07-10"));
    assert_eq!(days[at - 1]["cells"][3], 2_500_000);
    for form in ["legal", "funds", "category"] {
        let report = call(&app, "report", json!({ "project": p, "form": form }));
        for t in list(&report["tables"]) {
            let n = list(&t["align"]).len();
            assert!(list(&t["rows"]).iter().all(|r| list(&r["cells"]).len() == n) && list(&t["widths"]).len() == n, "{form} {}", t["title"]);
        }
        let file = ok(&app, "report.export", json!({ "project": p, "what": "report", "form": form }));
        assert!(file["name"].as_str().unwrap().starts_with("어르신 생활목공 교실_집행내역서_2"), "{file}");
        let made = sheets_of(&app, &file["file"]);
        assert_eq!(made.len(), list(&report["tables"]).len());
        assert_eq!(fs::read_dir(app.env().data.join("out")).unwrap().count(), 1, "the earlier file is gone");
        if form == "legal" {
            assert!(has_row(&made[0].1, "계", &[25_000_000, 22_947_200, 2_052_800, 12_430]));
            assert!(made[2].1.iter().flatten().any(|c| *c == Data::String("=1+1".into())), "a formula stays a text");
        }
        if form == "category" {
            assert!(has_row(&made[1].1, "계", &[25_000_000, 20_000_000, 22_947_200, 2_052_800]));
        }
    }
    let file = ok(&app, "report.export", json!({ "project": p, "what": "review" }));
    let made = sheets_of(&app, &file["file"]);
    assert_eq!(made.len(), 4);
    assert!(made[0].1.iter().flatten().any(|c| *c == Data::Float(2_065_230.0)));
    assert!(made[3].1.iter().flatten().any(|c| *c == Data::Float(1_692_744.0)));
    assert!(made.iter().flat_map(|s| s.1.iter().flatten()).all(|c| !matches!(c, Data::String(t) if t.starts_with("review.") || t.starts_with("word."))), "every text has a translation");
}

#[test]
fn names_that_a_file_or_a_sheet_cannot_have() {
    let app = app();
    let (p, _) = project(&app, G, json!({ "name": format!("../가/나:*?{}", "긴".repeat(100)) }));
    let long = "[시트]/이름이 아주 길어서 서른한 글자를 훌쩍 넘어가는 그런 이름입니다 정말로";
    let sheet = |name: &str| json!({ "name": name, "titles": ["제목"], "head": [[{ "t": "비목", "cols": 1, "rows": 1 }, { "t": "예산", "cols": 1, "rows": 1 }]], "widths": [20, 14], "columns": [{ "title": "비목", "map": "category" }, { "title": "예산", "map": "budget.total" }], "unit": "category" });
    let id = ok(&app, "form.save", json!({ "name": "가람시", "sheets": [sheet(long), sheet(long), sheet(""), sheet("'History'")] }))["id"].clone();
    let v = ok(&app, "report.export", json!({ "project": p, "what": "report", "form": format!("own:{id}") }));
    let name = v["name"].as_str().unwrap();
    assert!(!name.contains(['/', ':', '*', '?']) && name.len() < 255 && !name.starts_with('.'), "{name}");
    let made = sheets_of(&app, &v["file"]);
    assert_eq!(made.len(), 4);
    assert!(made.iter().all(|s| s.0.chars().count() <= 31 && !s.0.contains(['[', ']', '/'])));
    assert!(has_row(&made[0].1, "합계", &[25_000_000]));
}

const FORM: &str = "집행내역\n지출일자\t비목\t지출내역\t재원별 집행액\t\t\t비고\n\t\t\t도비\t시비\t자부담\t\n";

#[test]
fn a_form_of_ones_own_city() {
    let app = app();
    let p = loaded(&app);
    let v = ok(&app, "form.read", json!({ "file": { "text": FORM }, "ai": false }));
    assert_eq!((v["header"].clone(), v["sheet"]["titles"].clone(), v["sheet"]["unit"].clone()), (json!([1, 2]), json!(["집행내역"]), json!("spending")), "{v}");
    assert_eq!(list(&v["sheet"]["columns"]).iter().map(|c| c["map"].as_str().unwrap()).collect::<Vec<_>>(), ["date", "category", "text", "f1", "f2", "f3", "note"]);
    let report = call(&app, "form.preview", json!({ "project": p, "sheets": [v["sheet"]] }));
    let rows = list(&report["tables"][0]["rows"]);
    assert_eq!(rows.last().unwrap()["cells"], json!(["합계", "", "", 11_600_000, 6_800_000, 4_600_000, ""]));
    let id = ok(&app, "form.save", json!({ "name": "가람시 양식", "sheets": [v["sheet"]] }))["id"].clone();
    let form = call(&app, "form.get", json!({ "id": id }));
    let made = ok(&app, "report.export", json!({ "project": p, "what": "report", "form": format!("own:{id}") }));
    assert!(has_row(&sheets_of(&app, &made["file"])[0].1, "합계", &[11_600_000]));
    let token = ok(&app, "form.delete", json!({ "id": id, "rev": form["rev"] }))["undo"].clone();
    assert_eq!(call(&app, "form.get", json!({ "id": id }))["gone"], true);
    ok(&app, "undo", json!({ "token": token }));
    assert_eq!(call(&app, "form.get", json!({ "id": id }))["name"], "가람시 양식");
    // One row for each fund when the form asks which it is.
    let sheet = json!({ "name": "a", "titles": [], "head": [], "widths": [], "columns": [{ "title": "재원", "map": "fund" }, { "title": "금액", "map": "total" }], "unit": "spending" });
    assert_eq!(call(&app, "form.preview", json!({ "project": p, "sheets": [sheet] }))["tables"][0]["rows"].as_array().unwrap().len(), 8 * 3 + 1);
}

// ---------- the model ----------

#[test]
fn long_numbers_do_not_leave() {
    assert_eq!(ai::mask("계좌 110-234-567890 으로"), "계좌 ●●●-●●●-●●●●●● 으로");
    assert_eq!(ai::mask("123-45-67890"), "●●●-●●-●●●●●");
    assert_eq!(ai::mask("1234 5678 9012 3456"), "●●●● ●●●● ●●●● ●●●●");
    assert_eq!(ai::mask("2026-04-10 12345678 12,500,000원"), "2026-04-10 12345678 12,500,000원");
    assert_eq!(ai::mask("123456789"), "●●●●●●●●●");
    assert_eq!(ai::mask(""), "");
}

#[test]
fn suggestions_are_checked_and_wait_for_the_person() {
    let app = app();
    let (p, account) = project(&app, G, json!({}));
    let text = "거래일\t적요\t입금\t출금\n2026-05-01\t목재상사 110-234-567890\t\t82,800\n2026-05-02\t알 수 없음\t\t100\n2026-05-03\t이체\t500\t\n2026-05-04\t무언가\t\t300\n";
    ok(&app, "bank.save", json!({ "project": p, "account": account, "file": { "text": text } }));
    app.host.stand_in(|_, params| {
        let sent = params["input"].as_str().unwrap();
        assert!(!sent.contains("567890") && sent.contains("●"));
        Ok(json!({ "value": { "items": [
            { "n": 1, "kind": "spend", "category": "재료비", "text": "목재 90000개", "why": "목재상사라서" },
            { "n": 2, "kind": "spend", "category": "없는 비목", "text": "", "why": "" },
            { "n": 3, "kind": "spend", "category": "재료비", "text": "", "why": "" },
            { "n": 4, "kind": "none", "category": "", "text": "", "why": "" },
            { "n": 9, "kind": "spend", "category": "재료비", "text": "", "why": "" }
        ] } }))
    });
    let before = review(&app, p)["bank"].clone();
    let v = call(&app, "suggest", json!({ "project": p }));
    assert_eq!((v["asked"].clone(), v["got"].clone(), v["failed"].clone(), v["next"].clone()), (json!(4), json!(1), json!(2), Value::Null), "{v}");
    let l = lines(&app, p)[0].clone();
    assert_eq!((l["guess"]["by"].clone(), l["guess"]["name"].clone(), l["guess"]["text"].clone(), l["kind"].clone()), (json!("ai"), json!("재료비"), json!(""), json!("none")));
    assert_eq!(review(&app, p)["bank"]["settle"], before["settle"]);
    let v = ok(&app, "lines.take", json!({ "project": p, "spend": true }));
    assert_eq!(v["n"], 1);
    assert_eq!(lines(&app, p)[0]["linked"], 82_800);
}

#[test]
fn a_line_somebody_changed_meanwhile_gets_no_suggestion() {
    let app = app();
    let p = loaded(&app);
    let l = find(&app, p, "현수막 추가");
    let path = app.env().db;
    let id = l["id"].as_i64().unwrap();
    app.host.stand_in(move |_, _| {
        // The storage is free while the model thinks.
        let c = plugin_kit::rusqlite::Connection::open(&path).unwrap();
        c.busy_timeout(std::time::Duration::from_millis(50)).unwrap();
        c.execute("UPDATE lines SET note = 'x', rev = rev + 1 WHERE id = ?1", [id]).unwrap();
        Ok(json!({ "value": { "items": [{ "n": 1, "kind": "unrelated", "category": "", "text": "", "why": "" }, { "n": 2, "kind": "unrelated", "category": "", "text": "", "why": "" }] } }))
    });
    assert_eq!(call(&app, "suggest", json!({ "project": p }))["got"], 1);
    assert_eq!(find(&app, p, "현수막 추가")["guess"], Value::Null);
}

#[test]
fn without_the_model_the_rules_answer() {
    let app = app();
    let p = loaded(&app);
    app.host.stand_in(|_, _| Err("no model".into()));
    let v = call(&app, "suggest", json!({ "project": p }));
    assert_eq!((v["got"].clone(), v["failed"].clone(), v["next"].clone()), (json!(0), json!(2), Value::Null));
    let l = find(&app, p, "목재상사 환불");
    let rule = call(&app, "matches", json!({ "project": p, "line": l["id"], "ai": false }));
    let v = call(&app, "matches", json!({ "project": p, "line": l["id"], "ai": true }));
    assert_eq!((v["failed"].clone(), v["by"].clone(), v["items"].clone()), (json!(true), json!("rule"), rule["items"].clone()));
    let v = call(&app, "grant.read", json!({ "file": { "text": "사업명: 마을 부엌" }, "ai": true }));
    assert_eq!((v["failed"].clone(), v["by"].clone(), v["fields"][0]["value"].clone()), (json!(true), json!("rule"), json!("마을 부엌")));
    let v = call(&app, "form.read", json!({ "file": { "text": FORM }, "ai": true }));
    assert_eq!((v["failed"].clone(), v["by"].clone()), (json!(true), json!("rule")));
    let k = category(&app, p);
    assert_eq!(call(&app, "reason.draft", json!({ "project": p, "category": k, "fund": 1 })), json!({ "ok": true, "text": "", "failed": true }));
}

#[test]
fn answers_of_the_model_that_do_not_add_up() {
    let app = app();
    let p = loaded(&app);
    let k = category(&app, p);
    model(&app, json!({ "text": "강사료 777,000원이 줄었음" }));
    assert_eq!(call(&app, "reason.draft", json!({ "project": p, "category": k, "fund": 1 }))["failed"], true);
    model(&app, json!({ "text": "[확인: 줄어든 까닭] 300,000원이 남음" }));
    assert_eq!(call(&app, "reason.draft", json!({ "project": p, "category": k, "fund": 1 }))["failed"], false);
    model(&app, json!({ "items": [{ "n": [1, 2], "why": "" }, { "n": [99], "why": "" }] }));
    let l = find(&app, p, "목재상사 환불");
    assert_eq!(call(&app, "matches", json!({ "project": p, "line": l["id"], "ai": true }))["by"], "rule");
    model(&app, json!({ "items": [{ "n": [1], "why": "가까움" }] }));
    assert_eq!(call(&app, "matches", json!({ "project": p, "line": l["id"], "ai": true }))["by"], "ai");
    model(&app, json!({ "unit": "spending", "columns": [{ "n": 1, "map": "date" }, { "n": 2, "map": "nonsense" }, { "n": 3, "map": "date" }] }));
    let v = call(&app, "form.read", json!({ "file": { "text": FORM }, "ai": true }));
    assert_eq!((v["by"].clone(), v["sheet"]["columns"][1]["map"].clone(), v["sheet"]["columns"][2]["map"].clone()), (json!("ai"), json!("category"), json!("text")));
    // Anything at all may come back.
    for odd in [json!(null), json!([]), json!({ "items": 5 }), json!({ "items": [null, 3] }), json!({ "text": 5 }), json!({ "unit": "fund", "columns": [5] })] {
        model(&app, odd);
        for (m, a) in [("suggest", json!({ "project": p })), ("matches", json!({ "project": p, "line": l["id"], "ai": true })), ("grant.read", json!({ "file": { "text": "a" }, "ai": true })), ("form.read", json!({ "file": { "text": FORM }, "ai": true })), ("reason.draft", json!({ "project": p, "category": k, "fund": 1 }))] {
            call(&app, m, a);
        }
    }
}

// ---------- the assistant ----------

#[test]
fn the_tools_are_declared_as_they_are() {
    let app = app();
    assert_eq!(app.problems(), Vec::<String>::new());
    assert_eq!(app.contract()["asks"], json!(["project.delete", "sample.clear"]));
}

#[test]
fn an_assistant_does_a_whole_settlement() {
    let app = app();
    let p = tool(&app, "edit_project", json!({ "action": "add", "name": "마을 부엌", "end": "2026-09-30", "grant": [600_000, 0, 100_000], "categories": [{ "name": "재료비", "budget": [500_000, 0, 100_000] }] }))["id"].clone();
    tool(&app, "edit_category", json!({ "action": "add", "project": p, "name": "강사비", "budget": [100_000, 0, 0] }));
    let v = tool(&app, "projects", json!({ "project": p }));
    let (k, account) = (v["project"]["categories"].clone(), v["project"]["accounts"][0].clone());
    assert_eq!((k[0]["name"].clone(), k[1]["name"].clone()), (json!("재료비"), json!("강사비")));
    let text = "거래일\t적요\t입금\t출금\t잔액\n2026-05-01\t보조금\t600,000\t\t600,000\n2026-05-02\t채소가게\t\t60,000\t540,000";
    assert_eq!(tool(&app, "edit_bank_line", json!({ "action": "import", "project": p, "text": text, "preview": true }))["new"], 2);
    assert_eq!(tool(&app, "edit_bank_line", json!({ "action": "import", "project": p, "text": text }))["added"], 2);
    tool(&app, "edit_bank_line", json!({ "action": "take", "project": p }));
    let l = tool(&app, "bank_lines", json!({ "project": p, "show": "todo" }))["rows"][0].clone();
    let save = json!({ "action": "save", "project": p, "line": l["id"], "line_rev": l["rev"], "parts": [{ "text": "채소", "party": "채소가게", "category": k[0]["id"], "total": 60_000 }] });
    let token = tool(&app, "edit_spending", save.clone())["undo"].clone();
    assert!(told(&app, "edit_spending", save).contains("rev"));
    let x = tool(&app, "spendings", json!({ "project": p }))["spendings"][0].clone();
    assert_eq!(x["amount"], json!([50_000, 0, 10_000]));
    tool(&app, "edit_spending", json!({ "action": "undo", "token": token }));
    assert!(told(&app, "edit_spending", json!({ "action": "save", "project": p, "parts": [{ "date": "2026-05-02", "category": 999, "amount": [1, 0, 0] }] })).contains("projects tool"));
    tool(&app, "edit_bank_line", json!({ "action": "balance", "account": account["id"], "rev": account["rev"], "balance": 540_000 }));
    let form = tool(&app, "edit_form", json!({ "action": "add", "name": "우리 시", "text": FORM }));
    assert!(told(&app, "edit_form", json!({ "action": "map", "form": form["id"], "rev": 1, "maps": ["date"] })).contains("7 columns"));
    tool(&app, "edit_form", json!({ "action": "map", "form": form["id"], "rev": 1, "maps": ["date", "category", "text", "total", "", "", "note"] }));
    assert_eq!(tool(&app, "forms", json!({ "form": form["id"] }))["sheets"][0]["columns"][3]["map"], "total");
    let v = app.tool("local_subsidy_settlement_report", &json!({ "project": p, "export": "review" }), None, false).unwrap();
    assert!(app.env().data.join(v["files"][0].as_str().unwrap()).is_file());
    for name in ["review", "returns", "reasons", "report"] {
        tool(&app, name, json!({ "project": p }));
    }
    assert!(told(&app, "review", json!({ "project": 99 })).contains("not there"));

    let ask = json!({ "action": "delete", "project": p });
    let card = app.card("local_subsidy_settlement_edit_project", &ask, "ko").unwrap();
    assert_eq!((card["title"].clone(), card["rows"][0]["value"].clone(), card["rows"][1]["value"].clone()), (json!("보조사업 지우기"), json!("마을 부엌"), json!("2")));
    assert!(told(&app, "edit_project", ask.clone()).contains("approval"));
    app.tool("local_subsidy_settlement_edit_project", &ask, Some(&card["stamp"]), false).unwrap();
    assert!(list(&tool(&app, "projects", json!({}))["projects"]).is_empty());
}

/// `lines.take` books what the rules said, so a wrong word would move the balance.
#[test]
fn interest_of_the_grant_is_not_more_grant() {
    let app = app();
    let (p, account) = project(&app, [1_000_000, 0, 0], json!({}));
    ok(&app, "bank.save", json!({ "project": p, "account": account, "file": { "text": "거래일\t적요\t입금\t출금\n2026-04-01\t보조금 교부\t1,000,000\t\n2026-06-20\t보조금 이자\t300\t\n" } }));
    ok(&app, "lines.take", json!({ "project": p }));
    let r = review(&app, p);
    assert_eq!((r["bank"]["settle"].clone(), group(&r, "interest")), (json!(1_000_000), 300));
}

#[test]
fn other_plugins_get_the_deadlines_without_samples_and_amounts() {
    let app = app();
    loaded(&app);
    let (p, _) = project(&app, G, json!({}));
    let ask = |from: &str, to: &str| call(&app, "local_subsidy_settlement_dates", json!({ "from": from, "to": to }))["result"].clone();
    // The model reads `result` of the same answer.
    assert_eq!(tool(&app, "dates", json!({ "from": "2020-01-01", "to": "2030-01-01" })), ask("2020-01-01", "2030-01-01"));
    assert_eq!(call(&app, "local_subsidy_settlement_dates", json!({ "from": "2020-01-01", "to": "2030-01-01" }))["summary"], "1 report deadlines");
    assert_eq!(ask("2020-01-01", "2030-01-01"), json!({ "dates": [{ "id": format!("report_due:{p}"), "kind": "report_due", "date": "2026-11-30", "title": "골목 정원 가꾸기" }], "more": false }));
    assert_eq!(list(&ask("2026-11-30", "2026-11-30")["dates"]).len(), 1);
    assert!(list(&ask("2026-12-01", "2026-12-31")["dates"]).is_empty());
    assert!(app.call("local_subsidy_settlement_dates", &json!({ "from": "x" })).is_err());
}

#[test]
fn deleting_a_project_deletes_what_could_bring_it_back() {
    let app = app();
    let p = loaded(&app);
    let l = find(&app, p, "현수막 추가");
    let token = ok(&app, "lines.delete", json!({ "rows": [{ "id": l["id"], "rev": l["rev"] }] }))["undo"].clone();
    ok(&app, "project.delete", json!({ "id": p }));
    refused(&app, "undo", json!({ "token": token }), "error.undo_gone");
    // An id is not used again, so an open window of the old project cannot change a new one.
    assert!(project(&app, G, json!({})).0 > p);
}

/// A key the server uses and nobody wrote would be shown as it is.
#[test]
fn every_text_of_the_server_is_there() {
    let texts: Value = serde_json::from_str(include_str!("../locales/ko.json")).unwrap();
    let flat = |key: &str| key.split('.').try_fold(&texts, |v, k| v.get(k)).or_else(|| texts.get(key)).is_some_and(Value::is_string);
    for source in [include_str!("bank.rs"), include_str!("form.rs"), include_str!("grant.rs"), include_str!("lines.rs"), include_str!("project.rs"), include_str!("review.rs"), include_str!("spend.rs"), include_str!("store.rs"), include_str!("table.rs"), include_str!("tools.rs"), include_str!("undo.rs"), include_str!("xlsx.rs")] {
        for word in source.split('"').filter(|w| ["error.", "bad.", "why.", "card.", "return."].iter().any(|p| w.starts_with(p) && w.len() > p.len()) && !w.contains(['{', ' ']) && !w.ends_with(".save") && !w.ends_with(".delete")) {
            assert!(flat(word), "{word}");
        }
    }
}

#[test]
fn twenty_thousand_lines_stay_fast() {
    let app = app();
    let (p, account) = project(&app, [MOST / 2, 0, MOST / 4], json!({}));
    let mut text = String::from("거래일\t적요\t입금\t출금\t잔액\n");
    let mut left = 100_000_000;
    text += &format!("2026-04-01\t첫 입금\t{left}\t\t{left}\n");
    for n in 1..table::LINES - 1 {
        left -= 1_000;
        text += &format!("2026-{:02}-{:02}\t가게 {n}\t\t1000\t{left}\n", 4 + n / 4_000, 1 + n % 4_000 / 160);
    }
    ok(&app, "bank.save", json!({ "project": p, "account": account, "file": { "text": text } }));
    app.write(|c| {
        let k = db::count(c, "SELECT id FROM categories", [])?;
        c.execute("UPDATE lines SET kind = 'spend' WHERE money_out > 0", [])?;
        c.execute("INSERT INTO spendings (project, line, date, category, a1) SELECT ?1, id, date, ?2, money_out FROM lines WHERE money_out > 0 AND id % 10 > 0", [p, k])?;
        Ok(Value::Null)
    })
    .unwrap();
    assert!(Book::load(&app.db().unwrap(), p).unwrap().lines.len() == table::LINES - 1);
    for (method, a) in [("lines", json!({ "project": p, "q": "가게 19", "offset": 200 })), ("state", json!({ "project": p })), ("review", json!({ "project": p })), ("widget", json!({})), ("report", json!({ "project": p, "form": "legal", "offset": 10_000 })), ("detail", json!({ "project": p, "key": "9000" }))] {
        let from = Instant::now();
        call(&app, method, a);
        let took = from.elapsed();
        println!("{method}: {took:?}");
        // Unoptimized and on a busy machine: a query for each line would take minutes.
        assert!(took.as_secs() < 5, "{method}: {took:?}");
    }
    assert_eq!(store::today().to_string().len(), 10);
}

#[test]
fn the_first_start_date_fills_an_empty_year() {
    let app = app();
    let id = ok(&app, "project.save", json!({ "fields": { "name": "x", "start": "2025-04-01" } }))["id"].clone();
    let made = call(&app, "state", json!({ "project": id }))["project"].clone();
    assert_eq!(made["year"], 2025);
    ok(&app, "project.save", json!({ "id": id, "rev": made["rev"], "fields": { "year": null, "start": "2025-05-01" } }));
    assert_eq!(call(&app, "state", json!({ "project": id }))["project"]["year"], Value::Null);
}
