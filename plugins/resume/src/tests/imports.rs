use super::{answers, call, make};
use crate::app::App;
use serde_json::{Value, json};

const OLD: &str = "이력서
김하늘
마케터를 꿈꾸는 사람
haneul@example.com | 010-0000-0000 | https://www.linkedin.com/in/haneul-kim/
www.example.com/haneul

요약
생활용품 브랜드에서 온라인 판매를
맡아 온 마케터.

경력 사항
들꽃상점 마케팅팀 (2020.06 ~ 현재)
마케팅 팀장
• 재구매 비율을 18%에서
31%로 개선
• 신규 회원 3만 명 확보
사원
모퉁이 잡화 2018.01 - 2020.05
- 상품 450개 등록

학력
한빛가람대학교 경영학과 2014.03 - 2018.02

기술
도구: 웹 분석, 스프레드시트

추천인
이름만 적은 사람";

fn section<'a>(import: &'a Value, kind: &str) -> &'a Value {
    let all = import["sections"].as_array().unwrap();
    &all.iter().find(|s| s["kind"] == kind).unwrap_or_else(|| panic!("no {kind}: {import}"))["entries"]
}

#[test]
fn reads_an_old_resume_by_rules() {
    let app = App::test("ko");
    let v = call(&app, "import.read", json!({ "text": OLD }));
    assert_eq!((&v["by"], &v["cut"], &v["name"], &v["lang"]), (&json!("rules"), &json!(false), &json!("김하늘 이력서"), &json!("ko")));
    assert_eq!(v["contact"], json!({ "name": "김하늘", "email": "haneul@example.com", "phone": "010-0000-0000", "linkedin": "haneul-kim", "website": "www.example.com/haneul" }));
    assert_eq!(v["summary"], "생활용품 브랜드에서 온라인 판매를 맡아 온 마케터.");
    assert_eq!(section(&v, "experience"), &json!([
        { "f": { "company": "들꽃상점 마케팅팀", "role": "마케팅 팀장", "start": "2020-06", "end": "now" }, "did": ["재구매 비율을 18%에서 31%로 개선", "신규 회원 3만 명 확보"], "check": [] },
        { "f": { "company": "모퉁이 잡화", "role": "사원", "start": "2018-01", "end": "2020-05" }, "did": ["상품 450개 등록"], "check": [] },
    ]));
    assert_eq!(section(&v, "education")[0]["f"], json!({ "degree": "한빛가람대학교 경영학과", "year": "2018-02" }));
    assert_eq!(v["left"], json!(["마케터를 꿈꾸는 사람", "이름만 적은 사람"]));

    let id = call(&app, "import.save", json!({ "import": v }))["id"].clone();
    let o = call(&app, "open", json!({ "id": id }));
    assert_eq!((&o["doc"]["about"]["name"], &o["doc"]["contact"]["name"], &o["undo"]), (&json!("김하늘 이력서"), &json!("김하늘"), &json!(0)));
    assert_eq!(super::jobs(&o), ["들꽃상점 마케팅팀", "모퉁이 잡화"]);
}

#[test]
fn marks_what_the_old_resume_does_not_say() {
    let app = App::test("ko");
    answers(&app, json!({ "contact": { "name": "김하늘", "email": "other@example.com" }, "profile": "I copied the resume into the form.", "sections": [
        { "kind": "experience", "entries": [{ "f": { "role": "마케팅 팀장", "company": "없는 회사", "start": "2020.06", "end": "현재" }, "did": ["재구매 비율을 18%에서 31%로 개선", "신규 회원 5만 명 확보"] }] },
        { "kind": "awards", "entries": [{ "f": { "name": "들꽃상점" } }] }
    ] }));
    let v = call(&app, "import.read", json!({ "text": OLD }));
    assert_eq!((&v["by"], &v["check"]), (&json!("model"), &json!(["contact.email"])));
    assert_eq!(v["summary"], "", "a remark of the model is no summary");
    let e = &section(&v, "experience")[0];
    assert_eq!((&e["check"], &e["f"]["start"], &e["f"]["end"]), (&json!(["company", "did.1"]), &json!("2020-06"), &json!("now")));
    assert_eq!(section(&v, "awards")[0]["check"], json!(["issuer"]));
    let left = v["left"].as_array().unwrap();
    assert!(left.contains(&json!("• 신규 회원 3만 명 확보")) && !left.contains(&json!("마케팅 팀장")) && !left.contains(&json!("31%로 개선")), "{left:?}");
    assert_eq!(call(&app, "import.save", json!({ "import": v }))["problem"], json!({ "kind": "required", "fields": ["issuer"], "part": "awards/0" }));
    assert_eq!(call(&app, "state", json!({}))["list"], json!([]));
}

#[test]
fn replaces_what_a_resume_says_and_can_go_back() {
    let app = App::test("ko");
    let id = make(&app, "내 이력서");
    super::job(&app, id, "", "옛 회사", "2010", &[]);
    let v = call(&app, "import.read", json!({ "text": OLD }));
    assert_eq!(call(&app, "import.save", json!({ "import": v, "into": id }))["id"], id);
    let o = call(&app, "open", json!({ "id": id }));
    assert_eq!((super::jobs(&o).len(), &o["doc"]["about"]["name"]), (2, &json!("내 이력서")));
    assert_eq!(call(&app, "versions", json!({ "id": id }))[0]["why"], "import");
    assert_eq!(super::jobs(&call(&app, "undo", json!({ "id": id }))["open"]), ["옛 회사"]);
}

#[test]
fn reads_only_files_in_its_own_folder_and_removes_them() {
    let app = App::test("ko");
    let data = app.env().data;
    let id = make(&app, "a");
    let pdf = call(&app, "sample.load", json!({}))["id"].clone();
    for kind in ["pdf", "docx"] {
        let file = call(&app, "export", json!({ "id": pdf, "kind": kind }))["file"].as_str().unwrap().to_string();
        let drop = data.join("drops/1");
        std::fs::create_dir_all(&drop).unwrap();
        let to = drop.join(format!("old.{kind}"));
        std::fs::copy(data.join(file), &to).unwrap();
        let v = call(&app, "import.read", json!({ "path": to }));
        assert!(!to.exists() && !drop.exists());
        assert_eq!((&v["contact"]["name"], &v["contact"]["email"], &v["lang"]), (&json!("한도윤"), &json!("doyun.han@example.com"), &json!("ko")), "{kind}: {}", v["text"]);
        assert_eq!(section(&v, "experience").as_array().unwrap().len(), 3, "{kind}: {}", v["text"]);
        assert_eq!(section(&v, "experience")[0]["did"].as_array().unwrap().len(), 4, "{kind}: {}", v["text"]);
        let whole = v["text"].as_str().unwrap().split_whitespace().collect::<String>();
        assert!(whole.contains("신규회원3만명을모은첫구매이벤트를기획하고6주만에출시"));
    }
    let outside = std::env::temp_dir().join(format!("outside-{}.pdf", std::process::id()));
    std::fs::write(&outside, b"%PDF-").unwrap();
    for path in [outside.to_str().unwrap(), "../", "test.sqlite", "nothing.pdf"] {
        assert!(app.call("import.read", &json!({ "path": path })).unwrap_err().1.starts_with("error.import_"));
    }
    assert!(outside.exists() && call(&app, "open", json!({ "id": id }))["id"] == id);
    std::fs::remove_file(outside).unwrap();
    assert_eq!(app.call("import.read", &json!({ "text": " \n" })).unwrap_err().1, "error.import_empty");
    let long = call(&app, "import.read", json!({ "text": "가나다라 ".repeat(9000) }));
    assert_eq!((long["cut"].clone(), long["text"].as_str().unwrap().chars().count()), (json!(true), 40_000));
}

#[test]
fn makes_files_and_keeps_a_version_of_each() {
    let app = App::test("ko");
    let id = make(&app, "a/b: 지원서.");
    call(&app, "contact.save", json!({ "id": id, "rev": 0, "contact": { "name": "김하늘" } }));
    let file = call(&app, "export", json!({ "id": id, "kind": "pdf" }))["file"].as_str().unwrap().to_string();
    assert!(file.starts_with("tmp/") && file.ends_with("/a_b_ 지원서.pdf"));
    assert!(std::fs::read(app.env().data.join(file)).unwrap().starts_with(b"%PDF"));
    call(&app, "export", json!({ "id": id, "kind": "docx" }));
    let whys: Vec<Value> = call(&app, "versions", json!({ "id": id })).as_array().unwrap().iter().map(|v| v["why"].clone()).collect();
    assert_eq!(whys, ["pdf"], "nothing changed between the two files");
}
