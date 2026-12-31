//! Any text becomes a deck: long, wide and mixed ones, by every way a deck is made.
use super::*;
use crate::model::*;
use crate::words::{self, SlideWords};
use crate::{check, fit, forms, outline, rules};
use std::collections::HashMap;

fn table(rows: usize, cols: usize, mark: &str) -> String {
    let line = |f: &dyn Fn(usize) -> String| format!("| {} |", (0..cols).map(f).collect::<Vec<_>>().join(" | "));
    let mut out = vec![line(&|c| format!("{mark}머리{c}")), line(&|_| "---".into())];
    out.extend((0..rows).map(|r| line(&|c| format!("{mark}칸{r}x{c}"))));
    out.join("\n")
}

/// Every kind of text that is over one of the limits, one on each slide.
fn heavy() -> Vec<String> {
    let points = |n: usize| (0..n).map(|i| format!("- 점{i}")).collect::<Vec<_>>().join("\n");
    let mut all = vec![
        format!("표지\n{}", table(30, 3, "표")),
        format!("열두 줄\n{}", table(12, 2, "가")),
        format!("열네 줄\n{}", table(14, 2, "나")),
        format!("넓은 표\n{}", table(3, 9, "다")),
        format!("아주 넓은 표\n{}", table(14, 20, "라")),
        format!("긴 목록\n{}", points(101)),
        format!("더 긴 목록\n{}", points(450)),
        format!("제목 여럿\n{}", (0..21).map(|i| format!("## 소제목{i}\n글{i} 입니다")).collect::<Vec<_>>().join("\n")),
        format!("긴 문단\n{}", (0..700).map(|i| format!("낱말{i}")).collect::<Vec<_>>().join(" ")),
        format!("긴 칸\n| 가 | {} |\n| 나 | 다 |", (0..150).map(|i| format!("긴칸{i}")).collect::<Vec<_>>().join(" ")),
        format!("섞인 것\n앞 글\n{}\n{}\n### 가운데\n1. 하나\n2. 둘\n{}\n끝 글", table(13, 10, "마"), points(120), table(2, 2, "바")),
        format!("표 여럿\n{}", (0..60).map(|i| format!("글{i}\n| 표{i} | 값{i} |")).collect::<Vec<_>>().join("\n")),
        format!("이름과 값\n{}", (0..30).map(|i| format!("- 이름{i}: 1,{i:03}")).collect::<Vec<_>>().join("\n")),
        format!("긴 이름\n- {}: 글\n- {}", "가".repeat(40), "https://exa mple.com/[a] ".repeat(30).trim()),
    ];
    assert!(all.iter().all(|t| t.chars().count() <= rules::ITEM_MAX));
    all.push(format!("빈틈없는 표\n{}", vec!["|가|나|"; 800].join("\n")));
    all
}

/// The words of a text, without the marks of points, headings and tables.
fn spoken(text: &str) -> HashMap<String, usize> {
    let mut out = HashMap::new();
    for line in text.lines() {
        let line = rules::point(line).map_or(line.to_string(), |p| p.text);
        for w in line.split(|c: char| !(c.is_alphanumeric() || c == ',')).map(|w| w.trim_matches(',')).filter(|w| !w.is_empty()) {
            *out.entry(w.to_string()).or_default() += 1;
        }
    }
    out
}

fn lost(text: &str, s: &Slide) -> Vec<String> {
    let has = spoken(&words::of(s).shown());
    spoken(text).into_iter().filter(|(w, n)| has.get(w).unwrap_or(&0) < n).map(|(w, _)| w).collect()
}

#[test]
fn any_text_fits_on_a_slide_in_any_layout() {
    for (n, text) in heavy().iter().enumerate() {
        for layout in LAYOUTS.into_iter().chain([""]) {
            let mut s = outline::slide(text, n, layout, "ko");
            check::slide(&mut s).unwrap_or_else(|e| panic!("{} as {layout}: {}", text.lines().next().unwrap(), e.1));
            assert_eq!(lost(text, &s), Vec::<String>::new(), "{} as {layout}", text.lines().next().unwrap());
        }
    }
    let kinds = |text: &str| outline::slide(text, 1, "", "ko").blocks.iter().map(|b| match &b.kind { Kind::Table { rows, .. } => rows.len(), _ => 0 }).collect::<Vec<_>>();
    assert_eq!(kinds(&format!("표\n{}", table(11, 8, ""))), [12]);
    assert_eq!(kinds(&format!("표\n{}", table(12, 8, ""))), [12, 2]);
    assert_eq!(kinds(&format!("표\n{}", table(3, 9, ""))), [4, 4]);
}

#[test]
fn what_a_model_writes_too_long_stays_whole() {
    let many = |n: usize| (0..n).map(|i| format!("낱말{i}")).collect::<Vec<_>>();
    let mut w = SlideWords { layout: "bars".into(), title: many(200).join(" "), points: many(130), by: many(150).join(" "), quote: "말".into(), rows: (0..20).map(|r| (0..11).map(|c| format!("칸{r}x{c}")).collect()).collect(), chart: "column".into(), ..SlideWords::default() };
    w.items = many(45).iter().map(|t| crate::words::ItemWords { title: t.repeat(100), text: t.clone(), value: "9".repeat(70), icon: String::new() }).collect();
    let mut s = w.slide("ko");
    check::slide(&mut s).unwrap();
    assert_eq!(lost(&w.shown(), &s), Vec::<String>::new());
        let mut old = Slide::default();
    for _ in 0..BLOCKS_MAX {
        old.push(Kind::Picture { pic: Pic { pic: 7, ..Pic::default() }, width: 100 });
    }
    let mut new = words::rewrite(&old, &SlideWords { text: "글".into(), ..SlideWords::default() }, "ko");
    check::slide(&mut new).unwrap();
    assert!(new.spare.contains(&7));
    let broken = Slide { title: runs(&"가".repeat(600)), layout: "none".into(), ..Slide::default() };
    let mut sure = fit::sure(broken);
    check::slide(&mut sure).unwrap();
    assert_eq!(words::of(&sure).shown().matches('가').count(), 600);
}

fn text_draft(app: &App, handling: &str) -> Value {
    let set = json!({ "way": "text", "input": heavy().join("\n---\n"), "split": "mine", "handling": handling, "pictures": "none" });
    let d = call(app, "draft.save", json!({ "id": 0, "set": set }));
    call(app, "draft.outline", json!({ "id": d["id"], "ai": false }));
    d["id"].clone()
}

fn all_there(app: &App, deck: &Value) {
    let ids = order(app, deck);
    let views = call(app, "slides.view", json!({ "deck": deck, "ids": ids }));
    assert_eq!(ids.len(), heavy().len());
    for (text, v) in heavy().iter().zip(views["slides"].as_array().unwrap()) {
        let s: Slide = plugin_kit::serde_json::from_value(v["slide"].clone()).unwrap();
        assert_ne!(s.state, "wait");
        assert_eq!(lost(text, &s), Vec::<String>::new(), "{}", text.lines().next().unwrap());
    }
}

#[test]
fn heavy_texts_become_a_deck_on_every_way() {
    let app = open("ko");
    // By rules.
    all_there(&app, &call(&app, "make", json!({ "draft": text_draft(&app, "keep"), "ai": false }))["deck"]);
    // Word for word, with a model that lays everything out as a table, a chart or a pyramid.
    app.host.stand_in(|_, p| {
        let i: Value = plugin_kit::serde_json::from_str(p["input"].as_str().unwrap()).unwrap();
        let all: Vec<Value> = i["slides"].as_array().unwrap().iter().map(|s| json!({ "n": s["n"], "layout": (["table", "chart", "icons", "timeline"][s["n"].as_u64().unwrap() as usize % 4]), "picture": "" })).collect();
        Ok(json!({ "value": { "slides": all } }))
    });
    let made = call(&app, "make", json!({ "draft": text_draft(&app, "keep") }));
    let job = wait(&app, &made["job"]);
    assert_eq!(job["state"], "done", "{job}");
    all_there(&app, &made["deck"]);
    // The model does not answer.
    app.host.stand_in(|_, _| Err("no model".into()));
    let made = call(&app, "make", json!({ "draft": text_draft(&app, "rewrite") }));
    assert_eq!(wait(&app, &made["job"])["state"], "done");
    all_there(&app, &made["deck"]);
    // Stopped before anything came.
    app.host.stand_in(|_, _| { std::thread::sleep(Duration::from_millis(400)); Err("late".into()) });
    let draft = text_draft(&app, "rewrite");
    let made = call(&app, "make", json!({ "draft": draft }));
    assert_eq!(call(&app, "draft.get", json!({ "id": draft }))["making"], made["deck"]);
    call(&app, "job.stop", json!({ "key": made["job"]["key"] }));
    assert_eq!(call(&app, "draft.get", json!({ "id": draft }))["making"], 0);
    all_there(&app, &made["deck"]);
}

/// The points without the numbers in front of them.
fn said(s: &Slide) -> Vec<String> {
    words::of(s).points.iter().map(|p| rules::point(p).map_or(p.clone(), |p| p.text)).collect()
}

/// Words and numbers in their order, whatever stands between them.
fn order_of(s: &Slide) -> Vec<String> {
    let mut w = words::of(s);
    w.points = said(s);
    let all = w.shown().replace(": ", "\n").replace(", ", "\n");
    all.split(['\n', ' ']).filter(|w| !w.is_empty()).map(String::from).collect()
}

#[test]
fn a_number_with_commas_stays_whole() {
    let chart = outline::slide("매출\n- 7월: 1,240\n- 8월: 1,580\n- 9월: 2,010", 1, "", "ko");
    let rows = |s: &Slide| s.blocks.iter().find_map(|b| if let Kind::Chart { rows, .. } = &b.kind { Some(rows.iter().map(|r| r[1].clone()).collect::<Vec<_>>()) } else { None }).unwrap();
    assert_eq!((chart.blocks.len(), rows(&chart)), (1, vec!["".into(), "1,240".into(), "1,580".into(), "2,010".into()]));
    assert_eq!(rows(&outline::slide("셈\n- 매출: 1,200\n- 비용: 800", 1, "", "ko")), ["", "1,200", "800"]);
    let mut s = outline::slide("인구\n- 서울: 1,200명, 작년보다 늘음\n- 부산: 3,400명, 작년과 같음", 1, "body", "ko");
    forms::shift(&mut s, "numbers", "ko").unwrap();
    let Kind::Group { items, .. } = &s.blocks[0].kind else { panic!() };
    assert_eq!((items[0].value.as_str(), plain(&items[0].text).as_str()), ("1,200명", "작년보다 늘음"));
}

#[test]
fn the_text_is_the_same_after_there_and_back() {
    let texts = [
        "인구\n- 서울: 1,200명, 작년보다 늘음\n- 부산: 3,400명, 작년과 같음\n- 대구: 900명, 1,000명에서 줄음",
        "매출\n- 7월: 1,240\n- 8월: 1,580\n- 9월: 2,010",
        "값\n- 하나: ₩1,234,567원, 끝\n- 둘: 12,000\n- 셋: 5",
        "글\n- 1,200명이 왔어요, 정말로\n- 둘: 많음, 1,000\n- 셋: 2,000,3",
    ];
    let mut tried = 0;
    for text in texts {
        for from in LAYOUTS {
            let mut first = outline::slide(text, 1, "body", "ko");
            if forms::shift(&mut first, from, "ko").is_err() {
                continue;
            }
            for to in LAYOUTS.into_iter().filter(|l| *l != "quote" && from != "quote" && *l != "blank" && *l != "free") {
                let mut s = first.clone();
                if forms::shift(&mut s, to, "ko").is_err() {
                    continue;
                }
                assert_eq!(lost(text, &s), Vec::<String>::new(), "{text} {from} → {to}");
                // Back as points, the text is what it was to the letter.
                forms::shift(&mut s, "body", "ko").unwrap();
                if !["blank", "free", "fold", "cover", "section", "pic_text", "text_pic", "pic_top"].contains(&from) && to != "fold" {
                    assert_eq!(said(&s), text.lines().skip(1).map(|l| l[2..].to_string()).collect::<Vec<_>>(), "{from} → {to} → body");
                }
                if forms::shift(&mut s, from, "ko").is_ok() && !["fold", "blank", "free"].contains(&from) && to != "fold" {
                    assert_eq!(order_of(&s), order_of(&first), "{text} {from} → {to} → {from}");
                }
                tried += 1;
            }
        }
    }
    assert!(tried > 1500, "{tried}");
}

#[test]
fn marks_around_a_text_are_no_title() {
    let parts = |t: &str| rules::split_plain(t, Some(8));
    assert_eq!(parts("---\n첫 문단\n\n둘째 문단\n\n셋째"), ["첫 문단", "둘째 문단", "셋째"]);
    assert_eq!(parts("---\n# 하나\n글\n# 둘\n---"), ["# 하나\n글", "# 둘"]);
    assert!(parts("---\n---").is_empty());
}

#[test]
fn uploads_that_broke_off_leave_room() {
    let app = open("ko");
    let part = |n: usize, part: usize, last: bool| app.call("upload", &json!({ "id": format!("u{n}"), "part": part, "last": last, "data": "Z2E=" }));
    for n in 0..60 {
        part(n, 0, false).unwrap();
    }
    assert_eq!(part(0, 1, true).unwrap_err().1, "error.upload_broken");
    assert!(!app.env().data.join("tmp/u0").exists() && app.env().data.join("tmp/u59").exists());
    part(59, 1, true).unwrap();
}

#[test]
fn notes_of_somebody_else_are_not_covered() {
    let app = open("ko");
    let deck = call(&app, "deck.blank", json!({}))["deck"].clone();
    let slide = order(&app, &deck)[0];
    let set = |notes: &str, was: Value, force: bool| app.call("slide.set", &json!({ "deck": deck, "slides": [slide], "set": { "notes": notes }, "was": was, "force": force })).map(|_| ()).map_err(|e| e.1);
    set("첫 노트", json!(""), false).unwrap();
    assert_eq!(set("내 노트", json!(""), false), Err("error.changed_elsewhere".into()));
    set("첫 노트", json!(""), false).unwrap();
    set("고친 노트", json!("첫 노트"), false).unwrap();
    set("내 노트", json!(""), true).unwrap();
    set("또", Value::Null, false).unwrap();
}

#[test]
fn the_same_can_be_asked_again() {
    let app = open("ko");
    let deck = call(&app, "deck.blank", json!({ "lang": "ko" }))["deck"].clone();
    let slide = order(&app, &deck)[0];
    call(&app, "slide.part", json!({ "deck": deck, "slide": slide, "part": "title", "value": [{ "t": "제목" }] }));
    app.host.stand_in(|_, p| {
        let i: Value = plugin_kit::serde_json::from_str(p["input"].as_str().unwrap()).unwrap();
        let mut v = i["slides"][0].clone();
        v["of"] = if i["count"].is_null() { v["n"].clone() } else { json!(0) };
        v["title"] = json!(if i["language"] == "English" { "The title of the deck" } else { "새로 쓴 제목" });
        Ok(json!({ "value": { "slides": [v], "remove": [] } }))
    });
    for ask in [
        json!({ "ids": [slide], "words": "", "quick": "translate", "lang": "en", "add_after": null, "count": 1 }),
        json!({ "ids": [], "words": "하나 더", "quick": null, "lang": "", "add_after": slide, "count": 2 }),
    ] {
        let mut args = ask.clone();
        args["deck"] = deck.clone();
        let job = wait(&app, &call(&app, "ask", args)["job"]);
        assert_eq!(job["state"], "done", "{job}");
        assert_eq!(call(&app, "suggestion", json!({ "deck": deck }))["request"], ask);
    }
}

#[test]
fn a_hidden_slide_counts_for_an_office_file_only() {
    let app = open("ko");
    let deck = call(&app, "deck.blank", json!({}))["deck"].clone();
    let slides = order(&app, &deck);
    call(&app, "slide.set", json!({ "deck": deck, "slides": slides, "set": { "hidden": true } }));
    let check = |format: &str| { let v = call(&app, "export.check", json!({ "deck": deck, "slides": null, "format": format })); (v["count"].clone(), v["bad"].clone()) };
    assert_eq!(check("pptx"), (json!(1), Value::Null));
    assert_eq!(check("pdf"), (json!(0), json!("error.all_hidden")));
}

#[test]
fn links_are_whole_addresses() {
    assert_eq!(check::link("https://exa mple.com/[a]"), None);
    assert_eq!(check::link(" https://example.com/a b/[c]?q={d}|e ").as_deref(), Some("https://example.com/a%20b/%5Bc%5D?q=%7Bd%7D%7Ce"));
    assert_eq!(check::link("https://[::1]/x").as_deref(), Some("https://[::1]/x"));
    assert_eq!(check::link("mailto:a@example.com?subject=a b").as_deref(), Some("mailto:a@example.com?subject=a%20b"));
    for bad in ["https://", "mailto:", "mailto:nobody", "javascript:alert(1)", "ftp://a.com", "example.com", ""] {
        assert_eq!(check::link(bad), None, "{bad}");
    }
    let app = open("ko");
    let deck = call(&app, "deck.blank", json!({}))["deck"].clone();
    let slide = order(&app, &deck)[0];
    let title = |a: &str| app.call("slide.part", &json!({ "deck": deck, "slide": slide, "part": "title", "value": [{ "t": "글", "a": a }] })).map(|_| ()).map_err(|e| e.1);
    assert_eq!(title("https://exa mple.com/[a]"), Err("error.link_bad".into()));
    // Kept by an earlier version: the slide can still be changed, and the dead address goes.
    title("https://example.com").unwrap();
    app.db().unwrap().execute("UPDATE slides SET data = replace(data, 'https://example.com', 'https://exa mple.com/[a]')", []).unwrap();
    call(&app, "slide.set", json!({ "deck": deck, "slides": [slide], "set": { "hidden": true } }));
    let s = call(&app, "slides.view", json!({ "deck": deck, "ids": [slide] }))["slides"][0]["slide"].clone();
    assert_eq!(s["title"], json!([{ "t": "글" }]));
}

/// What counts as a number is decided in one place: where a layout with values can be chosen, every value has a bar.
#[test]
fn values_are_numbers_where_the_charts_read_them() {
    let laid = |values: &[&str], lang: &str| outline::slide(&format!("셈\n{}", values.iter().enumerate().map(|(n, v)| format!("- 이름{n}: {v}")).collect::<Vec<_>>().join("\n")), 1, "", lang);
    for (values, lang) in [(&["1억 2천만원", "8천만원"][..], "ko"), (&["3천만", "500만", "5백만"], "ko"), (&["3 billion dollars", "1.5 billion dollars"], "en"), (&["3 millones de euros", "2 millones de euros"], "es"), (&["1 200 €", "800 €"], "fr")] {
        let s = laid(values, lang);
        assert_eq!(s.layout, "chart", "{values:?}");
        for form in ["bars", "numbers", "rings"] {
            let mut other = laid(values, lang);
            forms::shift(&mut other, form, lang).unwrap();
            let Kind::Group { items, .. } = &other.blocks[0].kind else { panic!() };
            assert_eq!(items.iter().map(|i| i.value.as_str()).collect::<Vec<_>>(), values);
            assert!(items.iter().all(|i| crate::scene::numbers::number(&i.value, lang).is_some()));
        }
    }
    assert_eq!(laid(&["3천만원", "500만명"], "ko").layout, "boxes");
    let mut s = laid(&["3천만", "많음"], "ko");
    assert_eq!(forms::shift(&mut s, "bars", "ko").unwrap_err().1, "error.layout_number");
    assert_eq!(forms::shift(&mut s, "chart", "ko").unwrap_err().1, "error.layout_number");
}

/// A layout that cannot hold the words is refused, and the slide stays as it was.
#[test]
fn a_layout_too_small_for_the_words_is_refused() {
    let first = outline::slide(&format!("글\n- {}\n- 둘", "긴 글 ".repeat(200)), 1, "body", "ko");
    let mut s = first.clone();
    assert_eq!(forms::shift(&mut s, "table", "ko").unwrap_err().1, "error.too_long");
    assert_eq!(s, first);
    assert_eq!(outline::slide(&format!("글\n- {}\n- 둘", "긴 글 ".repeat(200)), 1, "table", "ko"), first);
}

#[test]
fn an_office_file_holds_only_whole_addresses() {
    let app = open("ko");
    let deck = call(&app, "deck.blank", json!({}))["deck"].clone();
    let slide = order(&app, &deck)[0];
    call(&app, "slide.part", json!({ "deck": deck, "slide": slide, "part": "title", "value": [{ "t": "하나", "a": "https://example.com/a b" }, { "t": "둘", "a": "https://old.example" }] }));
    app.db().unwrap().execute("UPDATE slides SET data = replace(data, 'https://old.example', 'https://exa mple.com/[a]')", []).unwrap();
    let file = wait(&app, &call(&app, "export", json!({ "deck": deck, "format": "pptx" }))["job"])["result"]["file"].as_str().unwrap().to_string();
    let mut zip = zip::ZipArchive::new(std::fs::File::open(app.env().data.join(file)).unwrap()).unwrap();
    let mut rels = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("ppt/slides/_rels/slide1.xml.rels").unwrap(), &mut rels).unwrap();
    assert!(rels.contains("https://example.com/a%20b") && !rels.contains("mple.com/[a]"), "{rels}");
}

#[test]
fn a_table_without_a_line_under_its_head_still_has_one() {
    let head = |body: &str| match &outline::blocks(body)[0] {
        crate::model::Kind::Table { head, .. } => *head,
        k => panic!("{k:?}"),
    };
    assert!(head("| 이름 | 수 |\n| 항목1 | 1,000 |\n| 항목2 | 2,000 |"));
    assert!(!head("| 항목1 | 1,000 |\n| 항목2 | 2,000 |"));
    assert!(!head("| 월 | 자리 |\n| 화 | 점심 |"));
    let amount = crate::scene::numbers::amount;
    assert!(amount("1,200원", "ko") && amount("USD 100", "en") && amount("₩3.5억", "ko"));
    assert!(!amount("항목12", "ko") && !amount("Room 3", "en"));
}
