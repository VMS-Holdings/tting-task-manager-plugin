use super::line::split_name;
use super::*;
use crate::more::tests::{add, app, count, go, model};
use crate::cx::NOW;

fn table(text: &str) -> Value {
    csv::split(text).unwrap()
}

/// Maps by the words, as the screen does first.
fn args(app: &App, what: &str, mode: &str, text: &str) -> Value {
    let t = table(text);
    let map = go(app, "import.map", json!({ "what": what, "head": t["head"], "rows": t["rows"] }));
    json!({ "what": what, "mode": mode, "map": map["map"], "table": t })
}

fn counts(v: &Value) -> [i64; 4] {
    ["added", "edited", "linked", "skipped"].map(|k| v[k].as_i64().unwrap())
}

fn places(app: &App, what: &str, head: &[&str]) -> Vec<String> {
    let got = go(app, "import.map", json!({ "what": what, "head": head, "rows": [] }));
    got["map"].as_array().unwrap().iter().map(|m| if m.is_null() { "-".into() } else { format!("{}.{}", m["kind"].as_str().unwrap(), m["key"].as_str().unwrap()) }).collect()
}

#[test]
fn matches_titles_in_seven_languages() {
    let app = app();
    assert_eq!(places(&app, "contact", &["이름", "E-Mail 주소", "휴대폰 번호", "직책", "회사명", "비밀"]), ["contact.first", "-", "contact.mobile", "contact.job", "contact.company_text", "-"]);
    assert_eq!(places(&app, "contact", &["First Name", "Last Name", "Email Address", "Phone Number"]), ["contact.first", "contact.last", "contact.email", "contact.phone"]);
    assert_eq!(places(&app, "contact", &["姓", "名", "メールアドレス", "電話番号", "会社名"]), ["contact.last", "contact.first", "contact.email", "contact.phone", "contact.company_text"]);
    assert_eq!(places(&app, "contact", &["姓名", "邮箱", "手机", "公司"]), ["contact.first", "contact.email", "contact.mobile", "contact.company_text"]);
    assert_eq!(places(&app, "company", &["Entreprise", "Domaine", "Téléphone", "Chiffre d'affaires", "Ville"]), ["company.name", "company.domain", "company.phone", "company.revenue", "company.city"]);
    assert_eq!(places(&app, "deal", &["Negocio", "Etapa", "Importe (EUR)", "Fecha de cierre", "Empresa", "Correo"]), ["deal.name", "deal.stage", "deal.amount", "deal.close", "company.name", "contact.email"]);
    assert_eq!(places(&app, "deal", &["Nome do negócio", "Valor", "Prioridade"]), ["deal.name", "deal.amount", "deal.priority"]);
    assert_eq!(places(&app, "both", &["이름", "이메일", "회사명", "전화", "대표 전화", "도메인"]), ["contact.first", "contact.email", "company.name", "contact.phone", "company.phone", "company.domain"]);
    assert_eq!(places(&app, "contact", &["이메일", "이메일"]), ["contact.email", "-"], "one field for one column");
}

#[test]
fn every_word_leads_to_a_field_that_can_change() {
    for (kind, key, _) in COLUMNS {
        assert!(place(kind, key).is_some(), "{kind}.{key}");
    }
}

#[test]
fn the_model_fills_only_the_columns_that_are_left() {
    let app = app();
    let head = json!(["이름", "주소록 메일", "비고란"]);
    let map = json!([{ "kind": "contact", "key": "first", "keep": true }, null, null]);
    let ask = json!({ "what": "contact", "head": head, "rows": [["김하늘", "a@b.example", "x"]], "map": map });
    let said = json!({ "columns": [{ "column": 0, "field": "contact.job" }, { "column": 1, "field": "contact.email" }, { "column": 2, "field": "contact.email" }, { "column": 9, "field": "contact.city" }, { "column": 2, "field": "deal.name" }] });
    let heard = model(&app, said);
    let got = go(&app, "import.map_ai", ask.clone());
    assert_eq!(got, json!({ "by": "model", "map": [{ "kind": "contact", "key": "first", "keep": true }, { "kind": "contact", "key": "email", "keep": false }, null] }));
    assert_eq!(heard.lock().unwrap()["columns"][0], json!({ "column": 1, "title": "주소록 메일", "values": ["a@b.example"] }));
    model(&app, Value::Null);
    assert_eq!(go(&app, "import.map_ai", ask), json!({ "by": "rules", "map": map }));
}

#[test]
fn splits_a_name() {
    let rows = [("김하늘", "김", "하늘"), ("남궁민수", "남궁", "민수"), ("김 하늘", "김", "하늘"), ("Ann Mary Smith", "Smith", "Ann Mary"), ("Smith, Ann", "Smith", "Ann"), ("山田 太郎", "山田", "太郎"), ("李小龙", "李", "小龙"), ("欧阳娜娜", "欧阳", "娜娜")];
    for (name, last, first) in rows {
        assert_eq!(split_name(name), (Some(last.into()), Some(first.into())), "{name}");
    }
    assert_eq!(split_name("Ann"), (None, Some("Ann".into())));
    assert_eq!(split_name("さくら"), (None, Some("さくら".into())));
}

#[test]
fn a_look_changes_nothing_and_counts_what_the_run_does() {
    let app = app();
    let had = add(&app, "contact", json!({ "last": "오", "first": "유진", "email": "yj@dawn.example", "job": "과장", "phone": "010-0000-0001" }), json!([]));
    let text = "이름,이메일,직함,전화,관계 단계\n오유진,YJ@dawn.example,차장,,고객\n김하늘,sky@a.example,대리,010-0000-0002,lead\n김하늘,sky@a.example,팀장,,\n박하나,이메일아님,,,\n,,,,\n이름만,,,,없는 단계\n이서준,,,,\n";
    let ask = args(&app, "contact", "both", text);
    let was = count(&app, "SELECT count(*) FROM records");
    let look = go(&app, "import.check", ask.clone());
    assert_eq!(counts(&look), [2, 1, 0, 0], "{look}");
    assert_eq!(look["wrong"], json!([{ "line": 5, "error": "bad.email", "value": "이메일아님" }, { "line": 7, "error": "bad.choice", "value": "없는 단계" }]));
    assert_eq!((count(&app, "SELECT count(*) FROM records"), count(&app, "SELECT count(*) FROM undos WHERE batch LIKE 'import-%'")), (was, 0));
    let mut run = go(&app, "import.run", ask);
    let batch = run["batch"].take();
    run.as_object_mut().unwrap().remove("batch");
    assert_eq!(run, look);
    let rec = go(&app, "record", json!({ "id": had }))["rec"]["v"].clone();
    assert_eq!((&rec["job"], &rec["phone"], &rec["lifecycle"]), (&json!("차장"), &json!("010-0000-0001"), &json!("customer")), "an empty cell keeps the value");
    let found = go(&app, "find", json!({ "q": "김하늘", "limit": 5 }));
    assert_eq!((found["contact"].as_array().unwrap().len(), &found["contact"][0]["sub"]), (1, &json!("팀장")), "the later line corrects the earlier");
    assert_eq!(go(&app, "history", json!({ "id": had, "field": "job" }))["rows"][0]["how"], "import");
    go(&app, "undo", json!({ "batch": batch }));
    assert_eq!(count(&app, "SELECT count(*) FROM records"), was);
    assert_eq!(go(&app, "record", json!({ "id": had }))["rec"]["v"]["job"], "과장");
}

#[test]
fn undoing_an_import_keeps_what_a_person_went_on_with() {
    let app = app();
    let run = go(&app, "import.run", args(&app, "contact", "both", "이름,이메일\n김하늘,sky@a.example\n이서준,sj@a.example"));
    let id = go(&app, "find", json!({ "q": "김하늘" }))["contact"][0]["id"].clone();
    go(&app, "rec.edit", json!({ "id": id, "set": { "job": "팀장" } }));
    let back = go(&app, "undo", json!({ "batch": run["batch"] }));
    assert_eq!((&back["n"], &back["kept"]), (&json!(1), &json!(1)), "{back}");
}

#[test]
fn modes_make_or_change_only_what_they_say() {
    let app = app();
    add(&app, "contact", json!({ "last": "오", "first": "유진", "email": "yj@dawn.example" }), json!([]));
    let text = "이름,이메일,도시\n오유진,yj@dawn.example,부산\n김하늘,sky@a.example,서울\n김하늘,sky@a.example,대전\n";
    assert_eq!(counts(&go(&app, "import.check", args(&app, "contact", "new", text))), [1, 0, 0, 1]);
    assert_eq!(counts(&go(&app, "import.check", args(&app, "contact", "edit", text))), [0, 1, 0, 2]);
    let mut keep = args(&app, "contact", "both", "이메일,도시,직함\nyj@dawn.example,부산,과장");
    go(&app, "import.run", args(&app, "contact", "both", "이메일,도시\nyj@dawn.example,서울"));
    keep["map"][1]["keep"] = json!(true);
    go(&app, "import.run", keep);
    let v = go(&app, "find", json!({ "q": "오유진" }))["contact"][0]["id"].clone();
    let v = go(&app, "record", json!({ "id": v }))["rec"]["v"].clone();
    assert_eq!((&v["city"], &v["job"]), (&json!("서울"), &json!("과장")));
}

#[test]
fn one_line_makes_a_person_and_their_company() {
    let app = app();
    let firm = add(&app, "company", json!({ "name": "새벽물류" }), json!([]));
    let text = "이름,이메일,회사명,도메인\n오유진,yj@dawn.example,새벽물류,\n김하늘,sky@a.example,한빛상사,hanbit.example\n이서준,sj@a.example,한빛 상사,hanbit.example\n박하나,나쁜메일,바람상회,\n,,온누리,\n";
    let got = go(&app, "import.run", args(&app, "both", "both", text));
    assert_eq!(counts(&got), [5, 0, 3, 1], "{got}");
    assert_eq!(got["wrong"].as_array().unwrap().len(), 1);
    assert_eq!(count(&app, "SELECT count(*) FROM records WHERE name = '바람상회'"), 0, "a wrong line leaves nothing");
    let ties = go(&app, "record", json!({ "id": firm }))["ties"].clone();
    assert_eq!(ties["contact"][0]["name"], "오유진");
}

#[test]
fn two_companies_of_one_name_are_no_match() {
    let app = app();
    for _ in 0..2 {
        add(&app, "company", json!({ "name": "새벽물류" }), json!([]));
    }
    assert_eq!(counts(&go(&app, "import.check", args(&app, "company", "both", "회사명,도시\n새벽물류,부산")))[0], 1);
    let tied = go(&app, "import.run", args(&app, "contact", "both", "이름,회사명\n오유진,새벽물류\n김하늘,바람상회"));
    assert_eq!(counts(&tied), [2, 0, 0, 0]);
}

#[test]
fn a_deal_is_always_new() {
    let app = app();
    let firm = add(&app, "company", json!({ "name": "새벽물류" }), json!([]));
    let text = "거래명,단계,금액,마감일,확률,거래처,이메일,실패 이유\n설치,제안,\"3,380만 원\",2027. 1. 8.,40%,새벽물류,yj@dawn.example,\n설치,제안,100,2027-02-30,,,,\n점검,모르는 단계,-5,,,,,\n교체,모르는 단계,500,,,,,\n해지,실패,,2026-12-01,,,,\n";
    let got = go(&app, "import.run", args(&app, "deal", "edit", text));
    assert_eq!((counts(&got), &got["new_stage"], &got["missing"]), ([4, 0, 3, 0], &json!(1), &json!(1)), "{got}");
    let errors: Vec<&Value> = got["wrong"].as_array().unwrap().iter().map(|w| &w["error"]).collect();
    assert_eq!(errors, ["bad.date", "bad.amount"]);
    let deal = go(&app, "record", json!({ "id": firm }))["ties"]["deal"][0]["id"].clone();
    let rec = go(&app, "record", json!({ "id": deal }));
    let v = &rec["rec"]["v"];
    assert_eq!((&v["amount"], &v["close"], &v["prob"]), (&json!(33_800_000), &json!("2027-01-08"), &json!(40)));
    assert_eq!(rec["ties"]["contact"].as_array().unwrap().len(), 1);
    let open = go(&app, "find", json!({ "q": "교체" }))["deal"][0]["id"].clone();
    assert_eq!(go(&app, "record", json!({ "id": open }))["rec"]["v"]["close"], Value::Null, "no day was given");
}

#[test]
fn names_a_line_that_is_in_the_trash() {
    let app = app();
    let id = add(&app, "contact", json!({ "first": "하늘", "email": "sky@a.example" }), json!([]));
    go(&app, "rec.trash", json!({ "ids": [id] }));
    let got = go(&app, "import.check", args(&app, "contact", "both", "이름,이메일\n김하늘,sky@a.example"));
    assert_eq!(got["wrong"][0]["error"], "bad.in_trash");
}

#[test]
fn refuses_what_it_cannot_read() {
    let app = app();
    assert_eq!(app.call("import.run", &json!({ "what": "contact", "map": [null], "table": { "head": ["x"], "rows": [] } })).unwrap_err().1, "error.import_map");
    assert_eq!(app.call("import.run", &json!({ "what": "공룡" })).unwrap_err().1, "error.import_what");
    NOW.set(None);
}

#[test]
fn reads_whole_numbers_or_says_they_are_wrong() {
    use crate::more::plain::{percent, whole};
    let read = ["1.200", "1,200", "1 200명", "1.234.567", "120.0", "35", "1.5", "1.20", "10~20", "많음"].map(whole);
    assert_eq!(read, [Some(1200), Some(1200), Some(1200), Some(1_234_567), Some(120), Some(35), None, None, None, None]);
    assert_eq!(["40%", "40", "0.4", "0,35", "40.0", "0", "7.5", "0.4%", "반"].map(percent), [Some(40), Some(40), Some(40), Some(35), Some(40), Some(0), None, None, None]);
    let app = app();
    let got = go(&app, "import.run", args(&app, "company", "both", "이름,직원 수\n가,1.200\n나,1.5"));
    assert_eq!((counts(&got), &got["wrong"][0]["error"]), ([1, 0, 0, 0], &json!("bad.whole")));
    assert_eq!(count(&app, "SELECT employees FROM records WHERE kind = 'company'"), 1200);
}
