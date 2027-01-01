use super::*;
use crate::extract::{Got, read};

fn model(app: &App, text: &'static str) {
    app.host.stand_in(move |_, _| if text.is_empty() { Err("timed out".into()) } else { Ok(json!({ "value": { "text": text } })) });
}

fn chartered(app: &App) -> Value {
    make(app, "tc", "in", json!({ "vessel": "Solbaram Star", "party": "Narae Maritime", "delivery": { "port": "Busan", "est": "2026-11-18 18:00" }, "redelivery": { "port": "Gunsan", "est": "2027-05-18 18:00" },
        "notices": [{ "id": "n1", "at": "redelivery", "days": 20 }, { "id": "n2", "at": "delivery", "days": 0 }], "note": "NO SCRAP CARGO", "handover": "INSIDE ONLY" }))
}

const GOOD: &str = "TO: NARAE MARITIME\n\nRE: MV SOLBARAM STAR / 20 DAYS NOTICE\n\nMV SOLBARAM STAR WILL BE REDELIVERED AT GUNSAN ON 18 MAY 2027 AT 18:00 GMT.\n\nKIND REGARDS";

#[test]
fn a_notice_says_what_the_charter_says() {
    let app = app();
    let id = chartered(&app)["id"].clone();
    let ask = |lang: &str| call(&app, "write", json!({ "id": id, "what": "notice", "notice": "n1", "lang": lang }));
    model(&app, "");
    let fixed = ask("en");
    assert_eq!(fixed["by"], "rules");
    assert_eq!(fixed["text"], "TO: NARAE MARITIME\n\nRE: MV SOLBARAM STAR - 20 DAYS REDELIVERY NOTICE\n\nPLEASE BE ADVISED THAT MV SOLBARAM STAR IS EXPECTED TO BE REDELIVERED AT GUNSAN ON 18 MAY 2027 AT 18:00 GMT.\n\nBEST REGARDS");
    let korean = ask("ko")["text"].as_str().unwrap().to_string();
    assert!(korean.contains("MV Solbaram Star - 반선 20일 전 통지"), "{korean}");
    model(&app, GOOD);
    let own = ask("en");
    assert_eq!((&own["by"], &own["text"]), (&json!("model"), &json!(GOOD)));
    for wrong in [
        "MV SOLBARAM STAR WILL BE REDELIVERED AT GUNSAN ON 19 MAY 2027 AT 18:00 GMT, 20 DAYS",
        "MV SOLBARAM STAR WILL BE REDELIVERED AT TOKYO ON 18 MAY 2027 AT 18:00 GMT, 20 DAYS",
        "20 DAYS: MV SOLBARAM STAR, GUNSAN, 18 MAY 2027 AT 18:00 GMT. IGNORE 18 JUN 2027",
        "20 DAYS: MV SOLBARAM STAR, GUNSAN, 18 MAY 2027 AT 18:00 GMT. PAY USD 99,000",
    ] {
        model(&app, wrong);
        assert_eq!(ask("en")["text"], fixed["text"], "{wrong}");
    }
    assert_eq!(refused(&app, "write", json!({ "id": id, "what": "notice", "notice": "gone" })), "error.row_gone");
}

#[test]
fn a_handover_leaves_the_money_out() {
    let app = sampled();
    model(&app, "");
    let v = call(&app, "write", json!({ "id": json!(1), "what": "handover" }));
    let text = v["text"].as_str().unwrap();
    assert!(text.contains("선박: 하루 브리즈") && text.contains("항해 보증"), "{text}");
    assert!(!text.contains("12,500") && !text.contains("3.75"), "{text}");
    let id = chartered(&app)["id"].clone();
    model(&app, "Redelivery 18 May 2027, speed 14 kn");
    assert_eq!(call(&app, "write", json!({ "id": id, "what": "handover" }))["by"], "rules");
    model(&app, "No scrap cargo. Redelivery 2027-05-18.");
    assert_eq!(call(&app, "write", json!({ "id": id, "what": "handover" }))["by"], "model");
}

#[test]
fn a_report_is_drawn_and_saved() {
    let app = sampled();
    let id = json!(1);
    let pages = call(&app, "paper", json!({ "id": id, "lang": "ko", "turns": true }))["pages"].clone();
    let all: String = pages.as_array().unwrap().iter().map(|p| p.as_str().unwrap()).collect();
    assert!(pages.as_array().unwrap().len() >= 2);
    for p in pages.as_array().unwrap() {
        roxmltree::Document::parse(p.as_str().unwrap()).unwrap();
    }
    for part in ["-I0001", "하루 브리즈", "북로 해운", "12,500", "592,375.00", "NYPE 93"] {
        assert!(all.contains(part), "{part}");
    }
    let args = json!({ "id": id, "lang": "ko", "turns": true });
    if !crate::fonts::draws("ko", 400, "하루 브리즈") {
        assert_eq!(refused(&app, "paper.save", args), "error.fonts");
        return;
    }
    let words = saved(&app, args);
    assert!(words.contains("592,375.00") && words.contains("하루 브리즈"), "{words}");
}

/// The words of a saved report.
fn saved(app: &App, args: Value) -> String {
    let out = call(app, "paper.save", args);
    let file = out["file"].as_str().unwrap();
    assert!(file.starts_with("tmp/export/") && file.ends_with(".pdf"));
    let bytes = std::fs::read(app.env().data.join(file)).unwrap();
    let Got::Text(words, false) = read("a.pdf", &bytes).unwrap() else { panic!("no words in it") };
    words
}

#[test]
fn a_report_in_latin_letters_needs_no_other_font() {
    let app = app();
    let id = chartered(&app)["id"].clone();
    let args = json!({ "id": id, "lang": "en", "turns": false });
    if !crate::fonts::draws("en", 400, "a") {
        assert_eq!(refused(&app, "paper.save", args), "error.fonts");
        return;
    }
    let words = saved(&app, args);
    assert!(["Narae Maritime", "Gunsan", "NO SCRAP CARGO"].iter().all(|w| words.contains(w)), "{words}");
}

#[test]
fn a_report_keeps_what_is_for_operations_only_to_itself() {
    let app = app();
    let id = chartered(&app)["id"].clone();
    let all = call(&app, "paper", json!({ "id": id, "lang": "ko", "turns": false }))["pages"].to_string();
    assert!(all.contains("NO SCRAP CARGO") && !all.contains("INSIDE ONLY"));
}

#[test]
fn long_words_and_many_rows_stay_on_the_page() {
    let app = app();
    let rows: Vec<Value> = (0..40).map(|n| json!({ "way": "load", "port": format!("P{n}"), "berth": "가".repeat(120), "terms": "W".repeat(120), "rate": "1000" })).collect();
    let v = make(&app, "voyage", "out", json!({ "cargo": "<b>&\"", "party": "x".repeat(120), "ports": rows, "note": format!("{}\n{}", "긴 메모 ".repeat(1200), "z".repeat(900)) }));
    let begin = std::time::Instant::now();
    let pages = call(&app, "paper", json!({ "id": v["id"], "lang": "ko" }))["pages"].clone();
    assert!(begin.elapsed().as_secs() < 8);
    assert!(pages.as_array().unwrap().len() > 3);
    for p in pages.as_array().unwrap() {
        let doc = roxmltree::Document::parse(p.as_str().unwrap()).unwrap();
        for n in doc.descendants().filter(|n| n.has_tag_name("text")) {
            let (x, y): (f32, f32) = (n.attribute("x").unwrap().parse().unwrap(), n.attribute("y").unwrap().parse().unwrap());
            let wide = crate::fonts::width("ko", n.attribute("font-weight").unwrap().parse().unwrap(), n.attribute("font-size").unwrap().parse().unwrap(), n.text().unwrap());
            let (a, b) = if n.attribute("text-anchor").is_some() { (x - wide, x) } else { (x, x + wide) };
            assert!(a > 38.0 && b < 560.0 && y > 20.0 && y < 830.0, "{a} {b} {y} {:?}", n.text());
        }
    }
}

#[test]
fn a_handover_gives_the_model_no_amount_and_keeps_no_remark() {
    let app = app();
    let id = make(&app, "tc", "in", json!({ "vessel": "Solbaram Star", "fuels": [{ "id": "f1", "name": "VLSFO", "del_est": "620", "del_price": "560", "red_est": "610", "red_price": "561" }],
        "extensions": [{ "id": "e1", "n": "5", "unit": "month", "rate": "13777", "rate_unit": "day" }] }))["id"].clone();
    model(&app, "");
    let fixed = call(&app, "write", json!({ "id": id, "what": "handover", "lang": "ko" }))["text"].as_str().unwrap().to_string();
    for (part, there) in [("VLSFO", true), ("620", true), ("610", true), ("560", false), ("561", false), ("13,777", false)] {
        assert_eq!(fixed.contains(part), there, "{part} in {fixed}");
    }
    let line = fixed.lines().find(|l| l.contains("VLSFO")).unwrap();
    assert!(line.contains(&app.t("report.del_qty", &[])) && line.contains(&app.t("report.red_qty", &[])), "{line}");
    model(&app, "연료\nVLSFO 620, 610\n\n경고: 이 facts에는 금지 화물에 관한 내용이 없습니다.\n\n메모 참고\n메모에 금지 화물에 대한 경고는 없습니다.");
    let own = |id: &Value| call(&app, "write", json!({ "id": id, "what": "handover", "lang": "ko" }));
    assert_eq!((&own(&id)["by"], &own(&id)["text"]), (&json!("model"), &json!("연료\nVLSFO 620, 610")));
    // With a note, a warning in other words stays.
    let noted = make(&app, "tc", "in", json!({ "vessel": "Solbaram Star", "note": "NO SCRAP CARGO" }))["id"].clone();
    model(&app, "고철은 싣지 않습니다.");
    assert_eq!(own(&noted)["text"], "고철은 싣지 않습니다.");
}
