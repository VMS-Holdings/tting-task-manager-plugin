use super::*;
use crate::app::This;
use std::sync::{Arc, Mutex};

const OUTLINE: &str = "## 여는 말\n- 1분 차이\n\n## 실험 방법\n- 같은 냄비\n\n## 맺음\n- 오늘은 7분";
const SCRIPT: &str = "## 여는 말\n안녕하세요. 오늘은 달걀이에요.\n\n## 결과\n6분은 흘러요. 7분은 촉촉해요.\n\n## 맺음\n7분만 맞춰 보세요.";

fn app(answer: Value) -> Arc<App> {
    let app = App::test(This::default(), env!("CARGO_MANIFEST_DIR"), "ko");
    app.host.stand_in(move |_, _| Ok(json!({ "value": answer })));
    app
}

/// Keeps what was asked. The answer is one no function can use.
fn asked(run: impl FnOnce(&App)) -> Value {
    let app = App::test(This::default(), env!("CARGO_MANIFEST_DIR"), "ko");
    let seen = Arc::new(Mutex::new(Value::Null));
    let keep = seen.clone();
    app.host.stand_in(move |_, p| {
        *keep.lock().unwrap() = p.clone();
        Err("off".into())
    });
    run(&app);
    seen.lock().unwrap().clone()
}

fn input(asked: &Value) -> Value {
    plugin_kit::serde_json::from_str(asked["input"].as_str().unwrap()).unwrap()
}

fn channel() -> Channel {
    let voice = vec![("rhythm".to_string(), "짧게".to_string()), ("humor".to_string(), String::new())];
    Channel { about: "부엌 실험".into(), face: false, title_rules: "40자 아래".into(), audience: vec![("basics".into(), "자취생".into())], voice, writings: vec![], language: "ko".into() }
}

fn brief() -> Brief {
    Brief {
        channel: channel(),
        title: "반숙 달걀".into(),
        topic: "1분씩 다르게 삶는다".into(),
        angle: String::new(),
        template_name: "실험".into(),
        template_body: "- 물음\n- 결과".into(),
        short: false,
        language: "ko".into(),
        seconds: 480,
        extra: String::new(),
        questions: vec![],
        answers: "냉장고 달걀은 1분 더".into(),
        sources: vec![("공책".into(), "7분: 촉촉함".into())],
    }
}

fn taste(all: &[&str]) -> Taste {
    Taste { kept: vec![], away: vec![], all: all.iter().map(|t| t.to_string()).collect() }
}

fn templates() -> Vec<(String, String)> {
    vec![("free".into(), "자유".into()), ("own:3".into(), "내 틀".into())]
}

fn idea(title: &str, seconds: i64, template: &str) -> Value {
    json!({ "title": title, "topic": "주제", "angle": "각도", "emoji": "🥚", "seconds": seconds, "template": template, "video": 1 })
}

fn section(title: &str, share: i64) -> Value {
    json!({ "title": title, "points": ["요점"], "leads_on": "다음이 궁금하다", "share": share })
}

fn change(kind: &str, old: &str, from: usize, to: usize, new: &str) -> Value {
    json!({ "reply": "이렇게 달라져요.", "change": { "kind": kind, "old": old, "from": from, "to": to, "new": new } })
}

fn talked(answer: Value, text: &str, picked: &str) -> Option<(String, String)> {
    talk(&app(answer), &brief(), "script", text, &[], "고쳐 줘", picked).unwrap().1
}

#[test]
fn ideas_drop_what_is_empty_too_long_or_there_already() {
    let rows = json!({ "ideas": [idea(" ", 60, "free"), idea(&"가".repeat(256), 60, "free"), idea("냉동 밥의 순간!", 60, "free"), idea("새 제목", 480, "own:3"), idea("새  제목?", 480, "free"), idea("긴 것", 7201, "없는 틀"), idea("짧은 것", 14, "free")] });
    let made = ideas(&app(rows), &channel(), 10, "", &taste(&["냉동 밥의 순간"]), &templates()).unwrap();
    assert_eq!(made.iter().map(|i| i.title.as_str()).collect::<Vec<_>>(), ["새 제목", "긴 것", "짧은 것"]);
    assert_eq!((made[0].length, made[0].template.as_deref(), made[0].model), (Some(480), Some("own:3"), None));
    assert_eq!((made[1].length, made[1].template.clone()), (None, None));
    assert_eq!(made[2].length, None);
}

#[test]
fn ideas_are_never_more_than_asked_for() {
    let rows: Vec<Value> = ["하나", "둘", "셋", "넷"].iter().map(|t| idea(t, 60, "free")).collect();
    assert_eq!(ideas(&app(json!({ "ideas": rows })), &channel(), 2, "", &taste(&[]), &templates()).unwrap().len(), 2);
    assert_eq!(ideas(&app(json!({ "ideas": "셋" })), &channel(), 2, "", &taste(&[]), &[]), Err(no_ai()));
}

#[test]
fn a_modelled_idea_is_not_the_video_itself() {
    let mut far = idea("다른 것", 60, "free");
    far["video"] = json!(9);
    let rows = json!({ "ideas": [idea("완벽한 달걀.", 60, "free"), idea("완벽한 밥", 60, "free"), far] });
    let videos = [("완벽한 달걀".to_string(), "느린 식탁".to_string())];
    let made = modelled(&app(rows), &channel(), 3, &videos, "", &taste(&[]), &templates()).unwrap();
    assert_eq!(made.iter().map(|i| (i.title.as_str(), i.model)).collect::<Vec<_>>(), [("완벽한 밥", Some(0)), ("다른 것", None)]);
}

#[test]
fn an_emoji_is_one_sign_or_nothing() {
    assert_eq!(super::ideas::emoji(&json!("👩‍🍳🥚")), "👩‍🍳");
    assert_eq!(super::ideas::emoji(&json!("egg")), "");
    assert_eq!(super::ideas::emoji(&json!(":egg:")), "");
}

#[test]
fn titles_come_one_for_each_way() {
    let answer = json!({ "curiosity": "「첫 제목」", "mistake": "", "hidden": "반숙 달걀!", "contrast": "첫 제목", "gain": "## 얻는 것" });
    let made = titles(&app(answer), &channel(), "반숙 달걀", "", "").unwrap();
    assert_eq!(made, [("curiosity", "첫 제목".to_string()), ("gain", "얻는 것".to_string())]);
    assert_eq!(titles(&app(json!({})), &channel(), "반숙", "", ""), Err(no_ai()));
}

#[test]
fn a_new_topic_needs_a_title() {
    let made = retopic(&app(json!({ "title": "식초", "topic": "", "angle": "" })), &channel(), "소금", "소금", "의심", "식초 이야기").unwrap();
    assert_eq!(made, ("식초".to_string(), "식초 이야기".to_string(), "의심".to_string()));
    assert_eq!(retopic(&app(json!({ "title": "", "topic": "a", "angle": "b" })), &channel(), "소금", "", "", "식초"), Err(no_ai()));
}

#[test]
fn questions_are_four_different_ones() {
    assert_eq!(questions(&app(json!({ "questions": ["하나", "하나", "둘", "셋"] })), &brief()), Err(no_ai()));
    assert_eq!(questions(&app(json!({ "questions": ["1", "2", "3", "4", "5"] })), &brief()).unwrap().len(), 4);
}

#[test]
fn an_outline_is_put_together_by_code() {
    let answer = json!({ "sections": [section("## 여는 말", 0), section("결과", 50), section("맺음", -3)] });
    let (text, shares) = outline(&app(answer), &brief()).unwrap();
    assert_eq!(text, "## 여는 말\n- 요점\n- → 다음이 궁금하다\n\n## 결과\n- 요점\n- → 다음이 궁금하다\n\n## 맺음\n- 요점");
    assert_eq!(shares, [1, 50, 1]);
}

#[test]
fn an_outline_that_is_no_outline_is_refused() {
    let mut empty = section("결과", 5);
    empty["points"] = json!([" "]);
    empty["leads_on"] = json!("");
    for bad in [json!({}), json!({ "sections": [section("여는 말", 5), section("맺음", 5)] }), json!({ "sections": [section("여는 말", 5), empty, section("맺음", 5)] })] {
        assert_eq!(outline(&app(bad), &brief()), Err(no_ai()));
    }
}

#[test]
fn too_many_sections_lose_the_middle_and_keep_the_ending() {
    let mut rows: Vec<Value> = (0..12).map(|n| section(&format!("절 {n}"), 5)).collect();
    rows.push(section("맺음", 5));
    let (text, shares) = outline(&app(json!({ "sections": rows })), &brief()).unwrap();
    assert_eq!((shares.len(), count::sections(&text).last().unwrap().title.as_str()), (7, "맺음"));
}

#[test]
fn the_number_of_sections_follows_the_length() {
    let ask = |seconds| input(&asked(|app| drop(outline(app, &Brief { seconds, ..brief() }))))["sections_wanted"].clone();
    assert_eq!([ask(45), ask(60), ask(180), ask(480), ask(960), ask(7200)], ["3 to 4", "3 to 4", "3 to 5", "5 to 7", "7 to 9", "16 to 18"]);
}

#[test]
fn a_section_comes_without_its_heading() {
    let write = |text: &str| super::section(&app(json!({ "text": text })), &brief(), OUTLINE, 1, 300, "");
    assert_eq!(write("## 실험 방법\n\n냄비 하나예요.\n[화면: 냄비]\n불은 세게.\n\n\n### 덤\n끝이에요.").unwrap(), "냄비 하나예요.\n\n[화면: 냄비]\n\n불은 세게.\n\n끝이에요.");
    assert_eq!(write("**실험 방법**\n냄비예요.").unwrap(), "냄비예요.");
    assert_eq!(write("## 실험 방법\n"), Err(no_ai()));
    assert_eq!(super::section(&app(json!({ "text": "글" })), &brief(), OUTLINE, 3, 300, ""), Err(user("error.no_outline")));
}

#[test]
fn a_section_knows_its_place_and_its_length() {
    let seen = asked(|app| drop(super::section(app, &brief(), OUTLINE, 2, 350, "앞의 끝")));
    let told = input(&seen);
    assert_eq!((&told["section"]["place"], &told["section"]["title"], &told["goal"], &told["before"]), (&json!("ending"), &json!("맺음"), &json!(350), &json!("앞의 끝")));
    assert!(seen["system"].as_str().unwrap().contains("60 seconds of talking, or about 20 sentences"));
    assert_eq!(seen["timeout_s"], 180);
}

#[test]
fn an_edit_that_lost_or_swelled_the_section_is_dropped() {
    let old = "가".repeat(100);
    let edit = |n: usize| {
        let app = app(json!({ "text": "나".repeat(n) }));
        let (held, polished) = (hold(&app, &brief(), "결과", &old, "").unwrap(), polish(&app, &brief(), "결과", &old, "").unwrap());
        assert_eq!(held, polished);
        held != old
    };
    assert_eq!([0, 59, 60, 160, 161].map(edit), [false, false, true, true, false]);
    assert_eq!(hold(&app(json!({})), &brief(), "결과", &old, "").unwrap(), old);
}

#[test]
fn a_fitted_section_has_to_come_closer() {
    let old = "가".repeat(100);
    let made = |n: usize| fit(&app(json!({ "text": "나".repeat(n) })), &brief(), "결과", &old, 200).unwrap().chars().count();
    assert_eq!([150, 300, 90, 0].map(made), [150, 100, 100, 100]);
}

#[test]
fn hooks_come_without_heading_and_without_blanks() {
    let made = hooks(&app(json!({ "question": "## 여는 말\n몇 분이에요?", "story": "", "fact": "[화면: 달걀]" })), &brief(), OUTLINE).unwrap();
    assert_eq!(made, [("question", "몇 분이에요?".to_string())]);
    assert_eq!(hooks(&app(json!({ "question": " " })), &brief(), OUTLINE), Err(no_ai()));
}

#[test]
fn a_mended_passage_keeps_the_space_around_it() {
    let whole = "앞이에요. 오늘은 달걀이에요. 뒤예요.";
    let make = |picked: &str, text: &str| mend(&app(json!({ "text": text })), &brief(), whole, picked, "짧게");
    assert_eq!(make(" 오늘은 달걀이에요. ", "\"달걀이에요.\"\n").unwrap(), " 달걀이에요. ");
    assert_eq!(make("오늘은 달걀이에요.", "## 결과\n달걀이에요.").unwrap(), "달걀이에요.");
    assert_eq!(make("## 결과\n달걀", "## 결과\n밥").unwrap(), "## 결과\n밥");
    assert_eq!(make("「달걀」", "「밥」").unwrap(), "「밥」");
    assert_eq!(make("오늘은", "  "), Err(no_ai()));
}

#[test]
fn a_mended_passage_is_shown_with_what_stands_around_it() {
    let told = input(&asked(|app| drop(mend(app, &brief(), "앞 가운데 뒤", "가운데", "짧게"))));
    assert_eq!((&told["before"], &told["picked"], &told["after"]), (&json!("앞 "), &json!("가운데"), &json!(" 뒤")));
}

#[test]
fn a_talk_changes_only_what_is_there_once() {
    let one = talked(change("sentence", "오늘은 달걀이에요.", 0, 0, "딱 1분이에요."), SCRIPT, "");
    assert_eq!(one, Some(("오늘은 달걀이에요.".into(), "딱 1분이에요.".into())));
    assert_eq!(talked(change("sentence", "없는 문장", 0, 0, "새 글"), SCRIPT, ""), None);
    assert_eq!(talked(change("sentence", "7분", 0, 0, "8분"), SCRIPT, ""), None);
    assert_eq!(talked(change("sentence", "안녕하세요.", 0, 0, "안녕하세요."), SCRIPT, ""), None);
    assert_eq!(talked(change("none", "안녕하세요.", 1, 1, "새 글"), SCRIPT, ""), None);
}

#[test]
fn a_talk_replaces_whole_sections_with_their_headings() {
    let (old, new) = talked(change("sections", "", 2, 2, "7분이 답이에요."), SCRIPT, "").unwrap();
    assert_eq!((old.as_str(), new.as_str()), ("## 결과\n6분은 흘러요. 7분은 촉촉해요.", "## 결과\n7분이 답이에요."));
    let (old, new) = talked(change("sections", "", 2, 3, "## 한 번에\n7분이에요."), SCRIPT, "").unwrap();
    assert!(old.starts_with("## 결과") && old.ends_with("맞춰 보세요."));
    assert_eq!(new, "## 한 번에\n7분이에요.");
    for (from, to) in [(0, 1), (3, 2), (2, 4)] {
        assert_eq!(talked(change("sections", "", from, to, "글"), SCRIPT, ""), None);
    }
    assert_eq!(talked(change("sections", "", 1, 1, ""), SCRIPT, ""), None);
}

#[test]
fn a_talk_about_a_picked_passage_changes_that_one() {
    assert_eq!(talked(change("picked", "", 0, 0, "6분은 주르륵."), SCRIPT, "6분은 흘러요. "), Some(("6분은 흘러요.".into(), "6분은 주르륵.".into())));
    assert_eq!(talked(change("picked", "", 0, 0, "새 글"), SCRIPT, ""), None);
    assert_eq!(talked(change("picked", "", 0, 0, "새 글"), SCRIPT, "그사이 바뀐 글"), None);
}

#[test]
fn a_section_that_was_not_shown_in_full_is_not_replaced() {
    let long = format!("## 하나\n{}\n\n## 둘\n짧아요.", "긴 글이에요. ".repeat(12_000));
    assert_eq!(talked(change("sections", "", 1, 1, "새 글"), &long, ""), None);
    assert!(talked(change("sections", "", 2, 2, "새 글"), &long, "").is_some());
}

#[test]
fn a_talk_sends_the_last_ten_and_needs_a_reply() {
    let past: Vec<(String, String)> = (0..14).map(|n| ("me".to_string(), n.to_string())).collect();
    let told = input(&asked(|app| drop(talk(app, &brief(), "script", SCRIPT, &past, "응", ""))));
    assert_eq!((told["past"].as_array().unwrap().len(), &told["past"][0]["text"]), (10, &json!("4")));
    assert_eq!(talk(&app(json!({ "reply": " " })), &brief(), "script", SCRIPT, &[], "응", ""), Err(no_ai()));
}

#[test]
fn facts_with_numbers_the_source_does_not_have_are_dropped() {
    let answer = json!({ "facts": ["- 물은 1,200ml", "물은 35% 줄었다", "물은 1,200ml", ""] });
    assert_eq!(sift(&app(answer), "공책", "물 1200ml 를 끓였다", "ko").unwrap(), "- 물은 1,200ml");
    assert_eq!(sift(&app(json!({ "facts": [] })), "공책", "글", "ko"), Err(no_ai()));
}

#[test]
fn words_to_look_up_are_three_different_ones() {
    assert_eq!(search_words(&app(json!({ "words": ["달걀", "달걀 ", "\"단백질\"", "a", "b"] })), &brief()).unwrap(), ["달걀", "단백질", "a"]);
    assert_eq!(search_words(&app(json!({ "words": [] })), &brief()), Err(no_ai()));
}

#[test]
fn a_changed_voice_keeps_what_was_not_named() {
    let now = [("rhythm".to_string(), "짧게".to_string()), ("humor".to_string(), "농담".to_string()), ("level".to_string(), "talk".to_string())];
    let made = voice(&app(json!({ "humor": "", "energy": "높게", "level": "어렵게", "other": "x" })), &channel(), "활기차게", &[], &now).unwrap();
    let of = |key: &str| made.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
    assert_eq!((made.len(), of("rhythm"), of("humor"), of("energy"), of("level"), of("other")), (20, Some("짧게"), Some(""), Some("높게"), Some("talk"), None));
    assert_eq!(voice(&app(json!({})), &channel(), "활기차게", &[], &now), Err(no_ai()));
}

#[test]
fn a_sample_has_no_directions() {
    assert_eq!(sample_of(&app(json!({ "text": "하나예요.\n[화면: 손]\n둘이에요." })), &channel()).unwrap(), "하나예요.\n\n둘이에요.");
    assert_eq!(sample_of(&app(json!({ "text": "[화면: 손]" })), &channel()), Err(no_ai()));
}

#[test]
fn an_audience_keeps_what_the_person_wrote() {
    let now = [("mind".to_string(), "내가 쓴 것".to_string()), ("life".to_string(), " ".to_string())];
    let made = audience(&app(json!({ "mind": "AI", "life": "저녁" })), &channel(), &now).unwrap();
    assert_eq!(made.iter().map(|(_, v)| v.as_str()).collect::<Vec<_>>(), ["", "내가 쓴 것", "", "저녁", ""]);
    assert_eq!(audience(&app(json!({ "mind": "AI" })), &channel(), &now), Err(no_ai()));
}

#[test]
fn title_rules_and_templates_are_put_together_by_code() {
    assert_eq!(title_rules(&app(json!({ "rules": ["- 짧게 쓴다.", "", "숫자를 넣는다."] })), &channel(), &[]).unwrap(), "짧게 쓴다.\n숫자를 넣는다.");
    assert_eq!(title_rules(&app(json!({ "rules": [""] })), &channel(), &[]), Err(no_ai()));
    let long = "무엇을 하는지 말한다. ".repeat(8);
    let part = |how: &str| json!({ "part": "물음", "how": how });
    let (name, _, body) = template(&app(json!({ "name": "실험", "about": "", "parts": [part(&long), part("")] })), &[], "ko").unwrap();
    assert_eq!((name.as_str(), body.lines().count(), body.starts_with("- 물음: 무엇을")), ("실험", 1, true));
    assert_eq!(template(&app(json!({ "name": "실험", "about": "", "parts": [part("짧다")] })), &[], "ko"), Err(no_ai()));
}

#[test]
fn long_texts_share_the_room() {
    let texts = ["가".repeat(10), "나".repeat(500), "다".repeat(500)];
    let sizes: Vec<usize> = share(texts.iter().map(String::as_str), 210).iter().map(|t| t.chars().count()).collect();
    assert_eq!(sizes, [10, 100, 100]);
    let sources = (0..3).map(|n| (n.to_string(), "글".repeat(100_000))).collect();
    let told = input(&asked(|app| drop(outline(app, &Brief { sources, ..brief() }))));
    assert_eq!(told["sources"].as_array().unwrap().iter().map(|s| s["text"].as_str().unwrap().chars().count()).sum::<usize>(), SOURCES_MAX);
}

#[test]
fn a_model_that_fails_is_told_as_one_error() {
    let app = App::test(This::default(), env!("CARGO_MANIFEST_DIR"), "ko");
    app.host.stand_in(|_, _| Err("cut off".into()));
    assert_eq!(mend(&app, &brief(), SCRIPT, "결과", "짧게"), Err(no_ai()));
    assert_eq!(audience(&app, &channel(), &[]), Err(no_ai()));
}

#[test]
fn the_language_decides_how_directions_look() {
    let system = |lang: &str| asked(|app| drop(super::section(app, &Brief { language: lang.into(), ..brief() }, OUTLINE, 0, 100, "")))["system"].as_str().unwrap().to_string();
    assert!(system("ko").contains("[화면: …]") && system("ko").contains("해요체"));
    assert!(system("en").contains("[B-ROLL: …]") && system("en").contains("Write in English"));
    assert!(system("ja").contains("です・ます"));
}

#[test]
fn blanks_are_not_sent() {
    let told = input(&asked(|app| drop(outline(app, &brief()))));
    assert!(told.get("extra").is_none() && told["voice"].get("humor").is_none() && told.get("title_rules").is_none());
    assert_eq!(told["voice"]["rhythm"], "짧게");
}
