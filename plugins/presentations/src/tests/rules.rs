use crate::model::*;
use crate::words::{self, SlideWords};
use crate::{forms, outline, rules};

#[test]
fn steps_the_number_of_slides() {
    let up = |n| rules::count_step(n, 1, None);
    let down = |n| rules::count_step(n, -1, None);
    assert_eq!([8, 14, 15, 20, 98, 100].map(up), [9, 15, 20, 25, 99, 100]);
    assert_eq!([25, 20, 15, 1].map(down), [20, 15, 14, 1]);
    let typed = |t| rules::count_step(8, 0, Some(t));
    assert_eq!(["", "abc", "0", "-3", "101", "12"].map(typed), [8, 8, 1, 1, 100, 12]);
}

#[test]
fn cuts_at_the_marks() {
    assert_eq!(rules::split_marks("a\n---\nb\n --- \nc\n---\nd\n---\ne\n---\nf").len(), 6);
    assert_eq!(rules::split_marks("a\n---\n---\nb"), ["a", "b"]);
    assert_eq!(rules::split_marks("---\na\n---"), ["a"]);
    assert_eq!(rules::split_marks("a---b"), ["a---b"]);
    assert!(rules::split_marks(" \n").is_empty());
}

#[test]
fn takes_the_title_of_an_item() {
    assert_eq!(rules::title_of("# 소개\n본문"), ("소개".into(), "본문".into()));
    assert_eq!(rules::title_of("- 점\n- 둘"), (String::new(), "- 점\n- 둘".into()));
    let (long, sixty) = ("가".repeat(61), "가".repeat(60));
    assert_eq!(rules::title_of(&long), (String::new(), long.clone()));
    assert_eq!(rules::title_of(&sixty).0, sixty);
}

#[test]
fn counts_the_slides_of_a_text() {
    let text = "a\n---\nb\n---\nc\n---\nd\n---\ne\n---\nf";
    assert_eq!((rules::count_of(text, "auto", 9), rules::count_of(text, "mine", 9), rules::count_of("a", "mine", 9), rules::count_of("", "auto", 9)), (9, 6, 1, 0));
}

#[test]
fn divides_a_text_without_a_model() {
    let text = [100, 20, 30, 200, 50].map(|n| "가".repeat(n)).join("\n\n");
    let sizes: Vec<usize> = rules::split_plain(&text, Some(3)).iter().map(|p| p.chars().filter(|c| *c == '가').count()).collect();
    assert_eq!(sizes, [150, 200, 50]);
    assert_eq!(rules::split_plain("하나\n\n둘", Some(8)), ["하나", "둘"]);
    assert_eq!(rules::split_plain("# 하나\n글\n## 둘\n글", None), ["# 하나\n글", "## 둘\n글"]);
    assert_eq!(rules::split_plain("1. 하나\n- 점\n2. 둘", None), ["하나\n- 점", "둘"]);
    assert_eq!(rules::split_plain("a\n\nb\n---\nc", None), ["a\n\nb", "c"]);
    let long = outline::fit_items(vec!["한 문장이에요. ".repeat(1500)]);
    assert!(long.len() > 1 && long.iter().all(|p| p.chars().count() <= rules::ITEM_MAX));
    assert_eq!(long.concat().replace(' ', ""), "한문장이에요.".repeat(1500));
}

fn laid(text: &str, n: usize) -> String {
    outline::slide(text, n, "", "ko").layout
}

#[test]
fn chooses_a_layout_by_the_rules() {
    assert_eq!(laid("제목\n- 점", 0), "cover");
    assert_eq!(laid("제목", 1), "section");
    assert_eq!(laid("제목\n| 가 | 나 |\n|---|---|\n| 다 | 라 |", 1), "table");
    assert_eq!(laid("제목\n- 매출: 40\n- 비용: 25", 1), "chart");
    assert_eq!(laid("제목\n- 매출: 40원\n- 비용: 25명\n", 2), "cols2");
    assert_eq!(laid("제목\n- 가: 40%\n- 나: 25%", 1), "rings");
    assert_eq!(laid("제목\n- 가: 40%\n- 나: -25%", 1), "chart");
    assert_eq!(laid("제목\n- 가: 1%\n- 나: 2%\n- 다: 3%\n- 라: 4%\n- 마: 5%", 1), "chart");
    assert_eq!(laid("제목\n- 1월: 준비\n- 2월: 열기", 1), "timeline");
    assert_eq!(laid("제목\n1. 준비\n2. 열기", 1), "timeline");
    assert_eq!(laid("제목\n- 1단계 준비\n- 2단계 열기", 1), "timeline");
    assert_eq!(laid("제목\n- 가: 글\n- 나: 글\n- 다: 글", 1), "boxes");
    assert_eq!(laid("제목\n- 가: 글\n- 나: 글\n- 다: 글", 2), "cols3");
    assert_eq!(laid("제목\n“좋은 말이에요”", 1), "quote");
    assert_eq!(laid(&format!("제목\n“{}”", "가".repeat(121)), 1), "body");
    assert_eq!(laid("제목\n- 하나\n- 둘", 1), "body");
}

#[test]
fn no_word_of_an_outline_is_lost() {
    let items = ["표지\n- 부제\n- 둘째", "제목\n글 하나\n- 점\n  - 안쪽\n끝 글", "제목\n| 가 | 나 |\n| 다 |", "제목\n- 매출: 40\n- 비용: 25", "제목\n“말”\n— 사람", "- 제목 없는 점\n1. 번호", "제목\n[x] 한 일\n[ ] 할 일"];
    for (n, text) in items.iter().enumerate() {
        for layout in LAYOUTS {
            let s = outline::slide(text, n, layout, "ko");
            let shown = words::of(&s).shown();
            for word in ["표지", "부제", "둘째", "글 하나", "점", "안쪽", "끝 글", "가", "나", "다", "매출", "40", "비용", "25", "말", "사람", "제목 없는 점", "번호", "한 일", "할 일"] {
                assert!(!text.contains(word) || shown.contains(word), "{word} of {text:?} as {layout}: {shown}");
            }
        }
    }
}

#[test]
fn puts_pictures_on_both_sides_in_turn() {
    let texts: Vec<String> = ["표지", "하나\n- 가\n- 나", "둘\n- 가: 하나\n- 나: 두 개", "셋\n- 가\n- 나"].map(String::from).to_vec();
    let sides = |pictured| crate::make::by_rules(&texts, pictured, "ko").iter().map(|s| (s.layout.clone(), s.accent.at.clone())).collect::<Vec<_>>();
    let s = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(sides(true), [s("cover", "right"), s("pic_text", "left"), s("cols2", "none"), s("text_pic", "right")]);
    assert!(sides(false).iter().all(|p| p.1 == "none"));
}

#[test]
fn offers_to_divide_a_long_text_only() {
    let lines = |n: usize| vec!["글"; n].join("\n");
    assert_eq!(rules::ask_split(&lines(6), "mine", 8), 8);
    assert_eq!(rules::ask_split(&lines(5), "mine", 8), 0);
    assert_eq!(rules::ask_split(&format!("{}\n---\n\n{}", lines(3), lines(3)), "mine", 8), 8);
    assert_eq!(rules::ask_split(&format!("{0}\n---\n{0}\n---\n{0}", lines(2)), "mine", 8), 0);
    assert_eq!(rules::ask_split(&lines(6), "auto", 8), 0);
}

#[test]
fn counts_words_in_every_script() {
    assert_eq!(rules::words("와이어프레임은 화면의 뼈대를 먼저 그려요"), 5);
    assert_eq!(rules::words("会議資料を作成する"), 5);
    assert_eq!((rules::words(""), rules::words("- — ·"), rules::words("3 GB of 会議")), (0, 0, 4));
    assert_eq!(["least", "some", "much", "most"].map(|a| rules::amount(a).1), [40, 90, 150, 320]);
}

#[test]
fn numbers_only_the_slides_that_show() {
    let s = |hidden| Slide { hidden, ..Slide::default() };
    assert_eq!(rules::page_numbers(&[s(false), s(false), s(true), s(false)]), [1, 2, 0, 3]);
}

#[test]
fn reads_ranges_of_slides() {
    assert_eq!(rules::range("1-3, 5", 6).unwrap(), [0, 1, 2, 4]);
    assert_eq!(rules::range("5-3", 6).unwrap(), [2, 3, 4]);
    assert_eq!(rules::range("2, 2", 6).unwrap(), [1]);
    for (text, error) in [("7", "error.range_gone"), ("0", "error.range_gone"), ("a", "error.range_bad"), ("1-", "error.range_bad"), (" ", "error.range_empty")] {
        assert_eq!(rules::range(text, 6).unwrap_err().1, error, "{text}");
    }
}

#[test]
fn finds_figures_nobody_gave() {
    let made = |text: &str, source: &str, n| rules::made_up(text, source, n);
    assert_eq!(made("매출이 40% 늘었어요", "매출이 늘었어요", 2), ["40%"]);
    assert!(made("매출이 40% 늘었어요", "작년보다 40 퍼센트", 2).is_empty());
    assert!(made("1,200원", "1200", 0).is_empty());
    assert!(made("3가지 방법", "", 3).is_empty());
    assert_eq!(made("3가지 방법", "", 2), ["3"]);
    assert!(made("1주: 적기\n2주: 인사", "", 0).is_empty());
    assert_eq!(made("2024년", "", 3), ["2024"]);
}

#[test]
fn charts_hold_only_known_figures() {
    let rows = vec![vec!["".to_string(), "매출".into()], vec!["봄".into(), "40".into()], vec!["여름".into(), "55".into()]];
    let chart = |source: &str| {
        let mut w = SlideWords { layout: "chart".into(), title: "매출".into(), chart: "column".into(), rows: rows.clone(), ..SlideWords::default() };
        w.keep_known_numbers(source, "ko");
        w.slide("ko")
    };
    assert_eq!(chart("봄 40 여름 55").layout, "chart");
    let s = chart("봄 40");
    assert_eq!(s.layout, "body");
    assert!(words::of(&s).points.iter().any(|p| p.contains("여름") && p.contains("55")));
}

/// Slides of every kind, with every layout tried on each.
#[test]
fn no_layout_loses_a_word() {
    let item = |t: &str, x: &str, v: &str| GroupItem { title: runs(t), text: runs(x), value: v.into(), ..GroupItem::default() };
    let li = |t: &str, lv| ListItem { runs: runs(t), lv, done: false };
    let kinds = vec![
        Kind::List { style: "dot".into(), items: vec![li("알파: 베타 카파", 0), li("델타", 1), li("엡실론", 0), li("제타 - 에타", 0)] },
        Kind::Group { form: "cols3".into(), items: vec![item("알파", "베타, 카파", ""), item("델타", "엡실론\n제타", ""), item("", "에타", "")] },
        Kind::Group { form: "numbers".into(), items: vec![item("알파", "베타", "40%"), item("카파", "", "25%"), item("델타", "엡실론", "10%")] },
        Kind::Table { head: true, rows: vec![vec!["알파".into(), "베타".into(), "카파".into()], vec!["델타".into(), "40".into(), "엡실론".into()]] },
        Kind::Chart { kind: "column".into(), rows: vec![vec!["".into(), "알파".into(), "베타".into()], vec!["카파".into(), "40".into(), "25".into()], vec!["델타".into(), "10".into(), "5".into()]] },
        Kind::Quote { runs: runs("알파 베타"), by: runs("카파") },
        Kind::Text { kind: "body".into(), runs: runs("알파 베타\n카파: 델타") },
        Kind::Fold { title: runs("알파"), runs: runs("베타\n카파"), open: false },
    ];
    let mut tried = 0;
    for kind in kinds {
        let mut first = Slide { title: runs("제목"), ..Slide::default() };
        first.push(kind);
        first.layout = match &first.blocks[0].kind {
            Kind::Group { form, .. } => form.clone(),
            Kind::Table { .. } => "table".into(),
            Kind::Chart { .. } => "chart".into(),
            Kind::Quote { .. } => "quote".into(),
            Kind::Fold { .. } => "fold".into(),
            _ => "body".into(),
        };
        let had = rules::letters(&words::of(&first).shown());
        for a in LAYOUTS {
            let mut one = first.clone();
            if forms::shift(&mut one, a, "ko").is_err() {
                continue;
            }
            for b in LAYOUTS {
                let mut two = one.clone();
                if forms::shift(&mut two, b, "ko").is_err() {
                    continue;
                }
                let numbered = |k: &Kind| matches!(k, Kind::List { style, .. } if style == "num");
                if two.blocks.iter().any(|b| numbered(&b.kind)) {
                    two.blocks.iter_mut().for_each(|b| if let Kind::List { style, .. } = &mut b.kind { *style = "dot".into() });
                }
                let has = rules::letters(&words::of(&two).shown());
                let lost: Vec<char> = had.iter().filter(|(c, n)| has.get(c).unwrap_or(&0) < n).map(|(c, _)| *c).collect();
                assert!(lost.is_empty(), "{} → {a} → {b} loses {lost:?}: {:?}", first.layout, two.blocks);
                assert_eq!(two.layout, b);
                tried += 1;
            }
        }
    }
    assert!(tried > 4000, "{tried}");
}

#[test]
fn says_why_a_layout_cannot_be() {
    let list = |all: &[&str]| {
        let mut s = Slide::default();
        s.push(words::list(&all.iter().map(|t| t.to_string()).collect::<Vec<_>>()).unwrap());
        s
    };
    let why = |s: &Slide, to: &str| forms::shift(&mut s.clone(), to, "ko").err().map(|e| e.1).unwrap_or_default();
    assert_eq!(why(&list(&["가", "나"]), "bars"), "error.layout_number");
    assert_eq!(why(&list(&["가", "나"]), "chart"), "error.layout_number");
    assert_eq!(why(&list(&["가", "나"]), "numbers"), "");
    assert_eq!(why(&list(&["가", "나"]), "funnel"), "error.layout_few");
    assert_eq!(why(&list(&["가"; 6]), "pyramid"), "error.layout_many");
    assert_eq!(why(&list(&["가: 1"; 5]), "rings"), "error.layout_many");
    assert_eq!(why(&list(&["가"; 5]), "cols3"), "");
}

#[test]
fn points_become_items_and_formatting_stays() {
    let mut s = Slide::default();
    let bold = Run { t: "이름".into(), b: true, ..Run::default() };
    s.push(Kind::List { style: "dot".into(), items: vec![ListItem { runs: vec![bold.clone(), Run { t: "：글 하나".into(), ..Run::default() }], lv: 0, done: false }, ListItem { runs: runs(&format!("{}: 글", "가".repeat(31))), lv: 0, done: false }] });
    forms::shift(&mut s, "cols2", "ko").unwrap();
    let Kind::Group { items, .. } = &s.blocks[0].kind else { panic!() };
    assert_eq!((items[0].title.clone(), plain(&items[0].text)), (vec![bold.clone()], "글 하나".to_string()));
    assert!(items[1].title.is_empty());
    forms::shift(&mut s, "body", "ko").unwrap();
    let Kind::List { items, .. } = &s.blocks[0].kind else { panic!() };
    assert_eq!((items[0].runs[0].clone(), plain(&items[0].runs)), (bold, "이름: 글 하나".to_string()));
}

#[test]
fn pictures_without_a_place_come_back() {
    let mut s = Slide { layout: "pics2".into(), ..Slide::default() };
    s.push(Kind::Group { form: "pics2".into(), items: vec![GroupItem { pic: 7, text: runs("가"), ..GroupItem::default() }, GroupItem { pic: 8, text: runs("나"), ..GroupItem::default() }] });
    forms::shift(&mut s, "body", "ko").unwrap();
    assert_eq!(s.spare, [7, 8]);
    forms::shift(&mut s, "text_pic", "ko").unwrap();
    assert_eq!((s.accent.pic.pic, s.accent.at.as_str()), (7, "right"));
    forms::shift(&mut s, "body", "ko").unwrap();
    forms::shift(&mut s, "pics2", "ko").unwrap();
    let Kind::Group { items, .. } = &s.blocks[0].kind else { panic!() };
    assert!(s.spare.is_empty() && items.iter().all(|i| i.pic != 0));
}

#[test]
fn a_frame_is_there_without_a_model() {
    let app = super::open("ko");
    let texts = app.env().texts;
    let titles = |n| outline::frame(&texts, "ko", "카페", n).iter().map(|t| rules::title_of(t).0).collect::<Vec<_>>();
    assert_eq!(titles(1), ["카페"]);
    assert_eq!(titles(3), ["카페", "왜 중요한가", "정리와 다음 할 일"]);
    let long = titles(14);
    assert_eq!((long.len(), long[11].as_str(), long[12].as_str()), (14, "내용 11", "내용 12"));
    assert_eq!(outline::lang_of("de"), "en");
}
