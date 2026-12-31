use super::shape::{Area, Shape, Spot};
use super::*;
use crate::model::*;

/// Words in a language, so that every layout can be tried with every kind of letters.
pub fn words(lang: &str) -> [&'static str; 8] {
    match lang {
        "ko" => ["왜 단골이 중요할까요", "돈이 적게 들어요", "새 손님을 부르는 것보다 한 번 온 손님이 다시 오는 편이 훨씬 싸요", "빈 시간을 채워요", "오후 두 시에서 다섯 시 사이에 자주 들러 줘요", "먼저 알려 줘요", "옆집과 친구에게 우리 가게 이야기를 해 줘요", "이름을 기억해요"],
        "ja" => ["常連さんが大切な理由", "費用が少ない", "新しいお客様を呼ぶより、もう一度来てもらうほうがずっと安く済みます。", "空いた時間を埋める", "午後二時から五時のあいだによく来てくれます。", "先に知らせてくれる", "近所の人や友だちに、お店の話をしてくれます。", "名前を覚える"],
        "zh-Hans" => ["为什么回头客很重要", "花费更少", "让来过一次的客人再来，比招揽新客人便宜得多。", "填满空闲时段", "他们常在下午两点到五点之间过来。", "主动告诉别人", "他们会向邻居和朋友介绍我们的店。", "记住名字"],
        "th" => ["ทำไมลูกค้าประจำจึงสำคัญ", "ใช้เงินน้อยกว่า", "การให้ลูกค้าเดิมกลับมาอีกครั้งถูกกว่าการหาลูกค้าใหม่มาก", "เติมช่วงเวลาว่าง", "พวกเขามักแวะมาระหว่างบ่ายสองถึงห้าโมงเย็น", "บอกต่อก่อนใคร", "พวกเขาเล่าเรื่องร้านของเราให้เพื่อนบ้านฟัง", "จำชื่อให้ได้"],
        "vi" => ["Vì sao khách quen quan trọng", "Tốn ít tiền hơn", "Mời khách cũ quay lại rẻ hơn nhiều so với tìm khách mới.", "Lấp đầy giờ trống", "Họ thường ghé từ hai giờ đến năm giờ chiều.", "Kể cho người khác", "Họ giới thiệu quán với hàng xóm và bạn bè.", "Nhớ tên khách"],
        "fr" => ["Pourquoi les habitués comptent", "Moins de dépenses", "Faire revenir un client coûte bien moins cher que d’en trouver un nouveau.", "Remplir les heures creuses", "Ils passent souvent entre quatorze et dix-sept heures.", "Ils en parlent", "Ils racontent notre café à leurs voisins et à leurs amis.", "Retenir les prénoms"],
        _ => ["Why regulars matter", "It costs less", "Bringing back someone who came once is far cheaper than finding someone new.", "They fill quiet hours", "They often stop by between two and five in the afternoon.", "They tell others", "They tell neighbors and friends about our place.", "Remember names"],
    }
}

fn item(title: &str, text: &str, value: &str, icon: &str, pic: i64) -> GroupItem {
    GroupItem { title: runs(title), text: runs(text), value: value.into(), icon: icon.into(), pic }
}

/// A slide of a layout with words that belong there.
pub fn sample(layout: &str, lang: &str) -> Slide {
    let w = words(lang);
    let mut s = Slide { id: 7, layout: layout.into(), title: runs(w[0]), ..Slide::default() };
    let text = |kind: &str, t: &str| Kind::Text { kind: kind.into(), runs: runs(t) };
    let list = |style: &str| Kind::List { style: style.into(), items: [(w[2], 0), (w[4], 0), (w[3], 1), (w[6], 0)].iter().map(|(t, lv)| ListItem { runs: runs(t), lv: *lv, done: *lv == 1 }).collect() };
    let picture = |id| Pic { pic: id, ..Pic::default() };
    match layout {
        "blank" => {}
        "cover" => _ = s.push(text("large", w[2])),
        "section" => {}
        "pic_text" | "text_pic" | "pic_top" => {
            s.accent = Accent { at: match layout { "pic_text" => "left", "text_pic" => "right", _ => "top" }.into(), pic: picture(if layout == "text_pic" { 2 } else { 1 }) };
            s.push(list("dot"));
        }
        "quote" => {
            s.title = vec![];
            s.push(Kind::Quote { runs: runs(w[2]), by: runs(w[7]) });
        }
        "table" => {
            let row = |a: &str, b: &str, c: &str| vec![a.to_string(), b.to_string(), c.to_string()];
            s.push(Kind::Table { head: true, rows: vec![row(w[7], "2026", "2027"), row(w[1], "1,200", "1,850"), row(w[3], "340", "720"), row(w[5], "95", "210")] });
        }
        "chart" => {
            let row = |a: &str, b: &str, c: &str| vec![a.to_string(), b.to_string(), c.to_string()];
            s.push(Kind::Chart { kind: "column".into(), rows: vec![row("", w[1], w[3]), row("1", "40", "55"), row("2", "25", "35"), row("3", "10", "48"), row("4", "62", "70")] });
        }
        "fold" => {
            for (i, open) in [(1, true), (3, false), (5, false)] {
                s.push(Kind::Fold { title: runs(w[i]), runs: runs(w[i + 1]), open });
            }
        }
        "free" => {
            s.push(text("h4", w[1]));
            s.push(text("body", w[2]));
            s.push(list("num"));
            s.push(text("small", w[6]));
        }
        form if FORMS.contains(&form) => {
            let n = match form { "cols2" | "pics2" => 2, "cols4" | "pics4" | "boxes" | "icons" | "arrows" | "steps" | "funnel" | "pyramid" => 4, "gallery" => 5, _ => 3 };
            let values = ["82%", "64%", "37%", "21%", "9%"];
            let icons = ["money", "clock", "chat", "people", "star"];
            let items = (0..n).map(|i| {
                let title = [w[1], w[3], w[5], w[7], w[1]][i];
                let text = if form == "gallery" { "" } else { [w[2], w[4], w[6], w[2], w[4]][i] };
                item(title, text, if ["numbers", "bars", "rings"].contains(&form) { values[i] } else { "" }, icons[i], if form.starts_with("pics") || form == "gallery" { 1 + i as i64 % 2 } else { 0 })
            }).collect();
            s.push(Kind::Group { form: form.into(), items });
        }
        _ => _ = s.push(list("dot")),
    }
    s
}

pub const CUP: &str = r#"<svg viewBox="0 0 400 300"><circle cx="200" cy="140" r="118" fill="third" opacity=".16"/><rect x="110" y="262" width="180" height="12" rx="6" fill="second"/><path d="M124 122h140v70a62 62 0 0 1-62 62h-16a62 62 0 0 1-62-62z" fill="accent"/><path d="M264 140h22a30 30 0 0 1 0 60h-24" fill="none" stroke="accent" stroke-width="14"/><path d="M166 100c-14-18 14-26 0-46M200 100c-14-18 14-26 0-46" fill="none" stroke="third" stroke-width="9" stroke-linecap="round"/></svg>"#;

/// 1 is a photo, 2 a drawing.
pub fn pics() -> Pics {
    Pics::from([
        (1, PicInfo { w: 1280, h: 853, file: "1.jpg".into(), credit: "Someone / CC BY 4.0".into(), alt: "A cafe & a cup".into(), ..PicInfo::default() }),
        (2, PicInfo { w: 400, h: 300, svg: CUP.into(), alt: "A cup".into(), ..PicInfo::default() }),
    ])
}

pub const PLACE: Place = Place { no: 2, first: false, last: false };

pub fn look(theme: &str, lang: &str, ratio: &str) -> Look {
    Look { theme: theme.into(), lang: lang.into(), ratio: ratio.into(), ..Look::default() }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.001
}

fn body(paragraphs: &[String]) -> Slide {
    let mut s = Slide { id: 1, title: runs("제목"), ..Slide::default() };
    for p in paragraphs {
        s.push(Kind::Text { kind: "body".into(), runs: runs(p) });
    }
    s
}

fn spot<'a>(s: &'a Scene, part: &str) -> &'a Spot {
    s.spots.iter().find(|p| p.part == part).unwrap_or_else(|| panic!("no {part}"))
}

fn all_words(s: &Scene) -> Vec<&shape::Words> {
    s.shapes.iter().flat_map(|x| match x {
        Shape::Words(w) => vec![w],
        Shape::Table(t) => t.cells.iter().flatten().map(|(_, w)| w).collect(),
        _ => vec![],
    }).collect()
}

/// Nothing a slide shows may stand outside of it.
fn inside(s: &Scene, name: &str) {
    for w in all_words(s) {
        for line in w.paras.iter().flat_map(|p| &p.lines) {
            for p in &line.pieces {
                assert!(p.x >= -1.0 && p.x + p.w <= s.w + 1.0, "{name}: {:?} at {} wide {}", p.text, p.x, p.w);
            }
            assert!(line.y > 0.0 && line.y <= s.h, "{name}: a line at {}", line.y);
        }
    }
    for p in &s.spots {
        let a = p.area;
        assert!(a.x >= -1.0 && a.y >= -1.0 && a.x + a.w <= s.w + 2.5 && a.y + a.h <= s.h + 1.0, "{name}: {} {a:?}", p.part);
        assert!(a.w > 0.0 && a.h > 0.0, "{name}: {} {a:?}", p.part);
    }
    for shape in &s.shapes {
        if let Shape::Rect(a, ..) = shape {
            assert!(a.x >= -1.0 && a.y >= -1.0 && a.x + a.w <= s.w + 1.0 && a.y + a.h <= s.h + 1.0, "{name}: {a:?}");
        }
    }
    resvg::usvg::roxmltree::Document::parse(&s.svg()).unwrap_or_else(|e| panic!("{name}: {e}"));
}

#[test]
fn every_layout_stays_on_the_slide_in_every_theme() {
    let modes = [Mode::Edit, Mode::Show, Mode::File];
    for (i, theme) in crate::themes::THEMES.iter().enumerate() {
        for (n, layout) in LAYOUTS.iter().enumerate() {
            let lang = ["ko", "ja", "zh-Hans", "en", "fr", "vi", "th"][(i + n) % 7];
            for ratio in RATIOS {
                let s = lay(&sample(layout, lang), &look(theme.id, lang, ratio), PLACE, &pics(), modes[(i + n) % 3]);
                assert!(!s.over, "{} {layout} {lang} {ratio}", theme.id);
                inside(&s, &format!("{} {layout} {lang} {ratio}", theme.id));
            }
        }
    }
}

#[test]
fn empty_slides_and_empty_blocks_are_laid() {
    let nothing = || vec![GroupItem::default(), GroupItem::default(), GroupItem::default()];
    for form in FORMS {
        let mut s = Slide { layout: form.into(), ..Slide::default() };
        s.push(Kind::Group { form: form.into(), items: nothing() });
        let l = look("paper", "ko", "16:9");
        let edit = lay(&s, &l, PLACE, &Pics::default(), Mode::Edit);
        inside(&edit, form);
        for part in ["title", "b1.i0.title", "b1.i0.text"] {
            assert!(edit.spots.iter().any(|p| p.part == part && p.area.h > 10.0), "{form} {part}");
        }
        assert!(all_words(&lay(&s, &l, PLACE, &Pics::default(), Mode::Show)).is_empty(), "{form}");
        s.blocks[0].kind = Kind::Group { form: form.into(), items: vec![] };
        lay(&s, &l, PLACE, &Pics::default(), Mode::Edit);
    }
    let mut s = Slide::default();
    s.push(Kind::Text { kind: "body".into(), runs: vec![] });
    s.push(Kind::List { style: "dot".into(), items: vec![] });
    s.push(Kind::List { style: "todo".into(), items: vec![ListItem::default()] });
    s.push(Kind::Quote { runs: vec![], by: vec![] });
    s.push(Kind::Table { head: true, rows: vec![vec![String::new(), String::new()], vec![]] });
    s.push(Kind::Table { head: true, rows: vec![] });
    s.push(Kind::Fold { title: vec![], runs: vec![], open: true });
    s.push(Kind::Picture { pic: Pic::default(), width: 0 });
    for kind in CHARTS {
        s.push(Kind::Chart { kind: kind.into(), rows: vec![] });
        s.push(Kind::Chart { kind: kind.into(), rows: vec![vec![], vec!["a".into()]] });
    }
    for ratio in RATIOS {
        for mode in [Mode::Edit, Mode::Show, Mode::File] {
            let edit = lay(&s, &look("ember", "ja", ratio), PLACE, &Pics::default(), mode);
            if mode == Mode::Edit {
                for part in ["b1", "b2", "b3", "b3.l0.done", "b4", "b4.by", "b5.c1.1", "b7", "b7.title", "b7.toggle", "b8"] {
                    assert!(spot(&edit, part).area.h > 5.0, "{part}");
                }
            }
        }
    }
}

#[test]
fn very_long_and_odd_words_do_not_break_a_slide() {
    let odd = ["가".repeat(3000), "word ".repeat(400), "https://example.com/".repeat(60), "👨‍👩‍👧😀🇰🇷".repeat(80), "\u{202e}<svg onload=\"x\">&'\u{0}\u{1b}\u{ffff}".repeat(3), "\n\n\n".into(), " ".repeat(300)];
    for (n, text) in odd.iter().enumerate() {
        for (i, layout) in ["cover", "section", "body", "cols4", "arrows", "bars", "numbers", "quote", "table", "chart", "fold", "timeline"].into_iter().enumerate() {
            for ratio in [["4:3", "grow"][(n + i) % 2]] {
                let mut s = sample(layout, "ko");
                s.title = runs(&text.chars().take(TITLE_MAX).collect::<String>());
                for b in &mut s.blocks {
                    match &mut b.kind {
                        Kind::Text { runs: r, .. } | Kind::Quote { runs: r, .. } | Kind::Fold { runs: r, .. } => *r = runs(text),
                        Kind::List { items, .. } => items[0].runs = runs(text),
                        Kind::Group { items, .. } => (items[0].title, items[0].text, items[0].value) = (runs(text), runs(text), text.chars().take(200).collect()),
                        Kind::Table { rows, .. } | Kind::Chart { rows, .. } => (rows[0][1], rows[1][0], rows[1][1]) = (text.clone(), text.clone(), text.clone()),
                        Kind::Picture { .. } => {}
                    }
                }
                let s = lay(&s, &look("signal", "ko", ratio), PLACE, &pics(), Mode::Edit);
                resvg::usvg::roxmltree::Document::parse(&s.svg()).unwrap_or_else(|e| panic!("{layout}: {e}"));
                assert!(!s.svg().contains("<svg onload"), "{layout}");
                for w in all_words(&s) {
                    for p in w.paras.iter().flat_map(|p| &p.lines).flat_map(|l| &l.pieces) {
                        assert!(p.x > -2.0 && p.x + p.w < s.w + 40.0, "{layout} {ratio}: {} {}", p.x, p.w);
                    }
                }
            }
        }
    }
}

#[test]
fn sizes_follow_the_width_of_1280() {
    let mut s = Slide { title: runs("제목"), ..Slide::default() };
    for kind in TEXT_KINDS {
        s.push(Kind::Text { kind: kind.into(), runs: runs(&"가나다라 ".repeat(12)) });
    }
    let l = look("paper", "ko", "grow");
    // Enough words that none of them are made bigger.
    s.push(Kind::Text { kind: "body".into(), runs: runs(&"가나다라 ".repeat(300)) });
    let laid = lay(&s, &l, PLACE, &pics(), Mode::Show);
    assert_eq!(["title", "b1", "b2", "b3", "b4", "b5"].map(|p| spot(&laid, p).size), [46.0, 18.0, 21.0, 26.0, 29.0, 34.0]);
    let much = lay(&s, &Look { amount: "much".into(), ..l.clone() }, PLACE, &pics(), Mode::Show);
    assert_eq!(spot(&much, "b2").size, 18.0);
    // The title of a cover: 115 when it fits in three lines, never under 46.
    let cover = |title: &str| {
        let s = lay(&Slide { layout: "cover".into(), title: runs(title), ..Slide::default() }, &look("paper", "ko", "16:9"), PLACE, &pics(), Mode::Show);
        let lines: usize = all_words(&s).iter().find(|w| w.part == "title").map_or(0, |w| w.paras.iter().map(|p| p.lines.len()).sum());
        (spot(&s, "title").size, lines)
    };
    assert_eq!(cover("단골 늘리기").0, 115.0);
    let long = cover("동네 카페가 한 번 온 손님을 다시 부르는 여덟 가지 방법과 그 까닭");
    assert!(long.0 < 115.0 && long.0 >= 46.0 && long.1 <= 3, "{long:?}");
}

#[test]
fn words_are_made_smaller_only_as_far_as_60_percent() {
    let l = look("paper", "ko", "16:9");
    let text = |letters: usize| "가".repeat(letters);
    let fits = lay(&body(&vec![text(100); 10]), &l, PLACE, &pics(), Mode::Show);
    assert!((0.65..=0.85).contains(&fits.scale) && !fits.over, "{}", fits.scale);
    inside(&fits, "10 paragraphs");
    let over = lay(&body(&vec![text(400); 10]), &l, PLACE, &pics(), Mode::Show);
    assert!(over.over && (over.scale - 0.6).abs() < 0.001);
    assert!((spot(&over, "b1").size - 12.6).abs() < 0.01);
    assert_eq!(lay(&body(&[]), &l, PLACE, &pics(), Mode::Show).scale, 1.0);
    let grown = lay(&body(&vec![text(400); 10]), &look("paper", "ko", "grow"), PLACE, &pics(), Mode::Show);
    assert!(!grown.over && grown.scale == 1.0 && grown.h > 720.0);
    inside(&grown, "grown");
    assert_eq!(lay(&body(&[]), &look("paper", "ko", "grow"), PLACE, &pics(), Mode::Show).h, 720.0);
}

#[test]
fn few_words_are_said_bigger() {
    let s = lay(&body(&["짧은 말".into()]), &look("paper", "ko", "16:9"), PLACE, &pics(), Mode::Show);
    assert!(s.scale == 1.0 && spot(&s, "b1").size > 25.0);
}

#[test]
fn the_number_of_a_slide() {
    let l = |header| Look { header, ..look("paper", "ko", "16:9") };
    let number = Header { br: Corner { kind: "number".into(), ..Corner::default() }, tl: Corner { kind: "text".into(), text: "머리글".into(), ..Corner::default() }, ..Header::default() };
    let shown = |header: &Header, place, slide: &Slide| all_words(&lay(slide, &l(header.clone()), place, &pics(), Mode::Show)).iter().map(|w| w.paras.iter().flat_map(|p| &p.lines).flat_map(|l| &l.pieces).map(|p| p.text.as_str()).collect::<String>()).collect::<Vec<_>>();
    let at = |no, first, last| Place { no, first, last };
    let blank = Slide::default();
    assert_eq!(shown(&number, at(3, false, false), &blank), ["머리글", "3"]);
    assert_eq!(shown(&Header { from: 0, ..number.clone() }, at(1, true, false), &blank), ["머리글", "0"]);
    assert_eq!(shown(&Header { from: 9999, ..number.clone() }, at(2, true, false), &blank), ["머리글", "10000"]);
    assert_eq!(shown(&number, at(0, false, false), &blank), ["머리글"]);
    assert!(shown(&Header { skip_first: true, ..number.clone() }, at(1, true, false), &blank).is_empty());
    assert!(shown(&Header { skip_last: true, ..number.clone() }, at(5, false, true), &blank).is_empty());
    assert!(shown(&number, at(5, false, true), &Slide { no_header: true, ..Slide::default() }).is_empty());
}

#[test]
fn the_length_of_bars() {
    let of = |v: &[f64]| numbers::bars(&v.iter().map(|v| Some(*v)).collect::<Vec<_>>());
    let (long, zero) = of(&[40.0, 25.0, 10.0]);
    assert!(close(long[0], 1.0) && close(long[1], 0.625) && close(long[2], 0.25) && zero == 0.0);
    let (long, zero) = of(&[10.0, -5.0]);
    assert!(close(long[0], 0.6667) && close(long[1], -0.3333) && close(zero, 0.3333));
    assert_eq!(of(&[0.0, 0.0]).0, [0.0, 0.0]);
    assert_eq!(numbers::bars(&[Some(4.0), None]).0, [1.0, 0.0]);
    assert_eq!(numbers::short(1.234e12, "ko"), "1.2조");
    assert_eq!(numbers::short(-3_400_000.0, "en"), "-3.4M");
}

#[test]
fn the_shares_of_a_pie_and_the_filling_of_a_ring() {
    let of = |v: &[f64]| numbers::shares(&v.iter().map(|v| Some(*v)).collect::<Vec<_>>());
    assert!(of(&[50.0, 30.0, 20.0]).iter().zip([0.5, 0.3, 0.2]).all(|(a, b)| close(*a, b)));
    assert_eq!(numbers::percent(of(&[1.0, 1.0, 1.0])[0]), "33.3%");
    assert_eq!(of(&[50.0, -10.0, 50.0]), [0.5, 0.0, 0.5]);
    assert_eq!(of(&[0.0, -1.0]), [0.0, 0.0]);
    assert!(close(numbers::filled(62.0), 0.62) && numbers::filled(130.0) == 1.0 && numbers::filled(-5.0) == 0.0);
    let chart = |values: &[&str]| {
        let mut s = Slide::default();
        let rows = std::iter::once(vec![String::new(), "a".into()]).chain(values.iter().map(|v| vec!["x".into(), v.to_string()])).collect();
        s.push(Kind::Chart { kind: "pie".into(), rows });
        spot(&lay(&s, &look("paper", "ko", "16:9"), PLACE, &pics(), Mode::Edit), "b1").note
    };
    assert_eq!([chart(&["50", "-10", "50"]), chart(&["0", "0"]), chart(&["1"]), chart(&["글"])], ["minus", "empty", "", "empty"]);
}

#[test]
fn numbers_are_read_as_people_write_them() {
    for (text, lang, value) in [
        ("62%", "ko", 62.0), ("1,200원", "ko", 1200.0), ("₩3.5억", "ko", 3.5e8), ("-5", "ko", -5.0), ("−5", "ko", -5.0), ("1.200", "de", 1200.0), ("1,5", "fr", 1.5), ("1 200 €", "fr", 1200.0), ("1.234.567,8", "es", 1_234_567.8), ("$1,234.50", "en", 1234.5), (".5", "en", 0.5), ("(12)", "en", -12.0),
    ] {
        assert!(numbers::number(text, lang).is_some_and(|v| close(v, value)), "{text} {:?}", numbers::number(text, lang));
    }
    for text in ["", "글", "3~5", "1천 2천", "5만~6만", "2026-12-31", "약속한 사람 3", "1/2"] {
        assert_eq!(numbers::number(text, "ko"), None, "{text}");
    }
}

#[test]
fn a_photo_covers_its_place() {
    let info = PicInfo { w: 1280, h: 853, ..PicInfo::default() };
    let at = Area::new(806.0, 0.0, 474.0, 720.0);
    let (seen, whole) = page::photo_place(&info, at, &Pic::default());
    assert!(seen == at && (whole.w - 1080.4).abs() < 0.1 && (whole.h - 720.0).abs() < 0.01 && (whole.x - (806.0 - 303.2)).abs() < 0.1);
    let (_, left) = page::photo_place(&info, at, &Pic { cx: 0, ..Pic::default() });
    assert_eq!(left.x, 806.0);
    let (seen, whole) = page::photo_place(&info, at, &Pic { fit: "contain".into(), ..Pic::default() });
    assert!(seen == whole && (whole.w - 474.0).abs() < 0.01 && whole.h < 720.0);
}

#[test]
fn lines_break_as_each_language_does() {
    let lines = |lang: &str, text: &str, room: f32| {
        let r = runs(text);
        let looks = [text::Look { color: tone::BLACK, mark: None }];
        text::lines(&r, &text::Kind { face: crate::fonts::Face::Sans, lang, bold: false, size: 20.0, looks: &looks }, room)
    };
    let said = |lang: &str, text: &str, room: f32| lines(lang, text, room).iter().map(|l| l.pieces.iter().map(|p| p.text.as_str()).collect::<String>()).collect::<Vec<_>>();
    for line in said("ko", "한국어는 어절에서 줄을 바꿔요 그래야 읽기 쉬워요", 160.0) {
        assert!("한국어는 어절에서 줄을 바꿔요 그래야 읽기 쉬워요".split(' ').any(|w| line.ends_with(w)), "{line}");
    }
    let japanese = said("ja", "これは、とても長い文章です。「かぎ」も、あります。", 100.0);
    assert!(japanese.len() > 3 && japanese.iter().all(|l| !l.starts_with(['、', '。', '」']) && !l.ends_with('「')), "{japanese:?}");
    let cut = lines("en", &"w".repeat(100), 100.0);
    assert!(cut.len() > 5 && cut[0].cut && cut.iter().all(|l| l.w <= 100.0));
    let thai = said("th", "การให้ลูกค้าเดิมกลับมาอีกครั้งถูกกว่า", 90.0);
    assert!(thai.len() > 2 && thai.iter().all(|l| !l.starts_with(['\u{0e31}', '\u{0e48}', '\u{0e49}', '\u{0e34}'])), "{thai:?}");
    // No letter is lost or doubled.
    for (lang, text) in [("ko", "가나 다라  마바사\n아자"), ("ja", "日本語のテスト"), ("en", "one two  three-four")] {
        let whole: String = lines(lang, text, 60.0).iter().map(|l| l.pieces.iter().map(|p| p.text.as_str()).collect::<String>() + &l.tail + if l.hard { "\n" } else { "" }).collect();
        assert_eq!(whole, text);
    }
}

#[test]
fn an_empty_place_is_only_seen_in_the_editor() {
    let mut s = sample("text_pic", "ko");
    s.accent.pic.pic = 0;
    let l = look("paper", "ko", "16:9");
    let (edit, show) = (lay(&s, &l, PLACE, &pics(), Mode::Edit), lay(&s, &l, PLACE, &pics(), Mode::Show));
    assert!(edit.svg().contains("stroke-dasharray") && !show.svg().contains("stroke-dasharray"));
    assert!((spot(&edit, "accent").area.w - 474.0).abs() < 0.5 && !show.spots.iter().any(|p| p.part == "accent"));
    assert!(spot(&show, "b1").area.w > spot(&edit, "b1").area.w + 300.0);
    s.accent.pic.pic = 99;
    assert_eq!(lay(&s, &l, PLACE, &pics(), Mode::Show).missing, [99]);
}

#[test]
fn the_maker_of_a_photo_is_named_outside_of_the_editor() {
    let s = sample("pic_text", "ko");
    let l = look("paper", "ko", "16:9");
    let named = |mode| lay(&s, &l, PLACE, &pics(), mode).svg().contains("Someone / CC BY 4.0");
    assert_eq!([Mode::Edit, Mode::Show, Mode::File].map(named), [false, true, true]);
}

#[test]
fn a_drawing_takes_the_colors_of_the_theme() {
    let s = lay(&sample("text_pic", "ko"), &look("harbor", "ko", "16:9"), PLACE, &pics(), Mode::Show).svg();
    assert!(s.contains("#0F6A99") && !s.contains("\"accent\"/>") && !s.contains("fill=\"accent\""));
}

#[test]
fn a_fold_opens_by_itself_only_in_a_file() {
    let s = sample("fold", "ko");
    let l = look("paper", "ko", "16:9");
    let open = |mode| lay(&s, &l, PLACE, &pics(), mode).spots.iter().filter(|p| ["b1", "b2", "b3"].contains(&p.part.as_str())).count();
    assert_eq!([Mode::Edit, Mode::Show, Mode::File].map(open), [1, 1, 3]);
}

#[test]
fn letters_are_seen_on_any_background() {
    for theme in &crate::themes::THEMES {
        let own = tone::Tone::of(theme);
        for color in ["1", "2", "3", "4", "5", "#000000", "#ffffff", "#808080", "#ffee00", "no"] {
            let t = own.grounded(&Ground { color: color.into(), ..Ground::default() });
            assert!(tone::contrast(t.ink, t.paper) >= 4.5 && tone::contrast(t.pale, t.paper) >= 4.4, "{} {color} {}", theme.id, tone::contrast(t.ink, t.paper));
            assert!(tone::contrast(t.accent, t.paper) >= 3.0, "{} {color}", theme.id);
        }
    }
}

#[test]
fn names_inside_the_svg_belong_to_the_slide() {
    let mut s = sample("pics2", "ko");
    let l = look("paper", "ko", "16:9");
    let ids = |s: &Slide| lay(s, &l, PLACE, &pics(), Mode::Show).svg().split("id=\"").skip(1).map(|t| t.split('"').next().unwrap_or("").to_string()).collect::<Vec<_>>();
    let first = ids(&s);
    s.id = 8;
    assert!(!first.is_empty() && first.iter().all(|i| i.starts_with("s7-") && !ids(&s).contains(i)));
}

#[test]
fn rows_use_the_room_and_stay_in_it() {
    let group = |lang: &str, form: &str, n: usize, short: bool, at: &str| {
        let w = words(lang);
        let mut s = Slide { title: runs(w[0]), accent: Accent { at: at.into(), pic: Pic { pic: 2, ..Pic::default() } }, ..Slide::default() };
        let items = (0..n).map(|i| item(w[[1, 3, 5, 7][i % 4]], if short { w[7] } else { w[[2, 4, 6][i % 3]] }, if form == "bars" { "64%" } else { "" }, "", 0)).collect();
        s.push(Kind::Group { form: form.into(), items });
        s
    };
    for form in ["timeline", "points", "bars", "cols3", "boxes", "steps"] {
        for lang in ["ko", "ja", "zh-Hans", "en", "fr", "vi", "th"] {
            for (n, at) in [(3, "none"), (5, "none"), (5, "right"), (4, "left"), (4, "top")] {
                for ratio in ["16:9", "4:3"] {
                    let s = lay(&group(lang, form, n, false, at), &look("peach", lang, ratio), PLACE, &pics(), Mode::Edit);
                    let name = format!("{form} {lang} {n} {at} {ratio}");
                    assert!(!s.over, "{name}");
                    inside(&s, &name);
                }
            }
        }
        if ["timeline", "points"].contains(&form) {
            let s = lay(&group("ko", form, 5, true, "none"), &look("paper", "ko", "16:9"), PLACE, &pics(), Mode::Show);
            assert!(spot(&s, "b1.i0.text").size >= 28.0, "{form} {}", spot(&s, "b1.i0.text").size);
            let tops: Vec<f32> = (0..5).map(|i| spot(&s, &format!("b1.i{i}.title")).area.y).collect();
            assert!(tops.windows(3).all(|t| ((t[1] - t[0]) - (t[2] - t[1])).abs() < 1.0), "{form} {tops:?}");
        }
    }
}

/// A computer may have no font for a language. Marks above and below a letter still take no room of their own.
#[test]
fn letters_without_a_font_are_guessed() {
    let wide = |t: &str| t.chars().map(text::guess).sum::<f32>();
    assert_eq!(wide("가漢あ"), 3.0);
    assert_eq!((wide("ก"), wide("กี่"), wide("ชื่อ")), (0.55, 0.55, 1.1));
    assert!((wide("abc") - 1.65).abs() < 1e-6);
}

#[test]
fn the_words_after_a_number_make_it_bigger() {
    for (text, lang, value) in [
        ("3천만", "ko", 3e7), ("5백만", "ko", 5e6), ("500만", "ko", 5e6), ("3천", "ko", 3e3), ("2십만", "ko", 2e5), ("3천만원", "ko", 3e7), ("2,000억", "ko", 2e11), ("1.2조원", "ko", 1.2e12), ("1억 2천만원", "ko", 1.2e8), ("3만 5천", "ko", 35_000.0), ("3만 500원", "ko", 30_500.0), ("-3천만", "ko", -3e7),
        ("3조각", "ko", 3.0), ("5백분율", "ko", 5.0), ("100만점", "ko", 100.0), ("40명", "ko", 40.0),
        ("500K", "en", 5e5), ("1.2M", "en", 1.2e6), ("$3B", "en", 3e9), ("$5m", "en", 5e6), ("5 m", "en", 5.0), ("5 km", "en", 5.0), ("80 Mbps", "en", 80.0), ("2T", "en", 2e12), ("1.5 million", "en", 1.5e6), ("3 billion dollars", "en", 3e9), ("500K명", "ko", 5e5),
        ("3千万", "ja", 3e7), ("1億2,000万円", "ja", 1.2e8), ("5百万", "ja", 5e6), ("2万亿", "zh-Hans", 2e12), ("3千万元", "zh-Hans", 3e7), ("1.5亿", "zh-Hans", 1.5e8),
        ("3 millions", "fr", 3e6), ("2 milliards d’euros", "fr", 2e9), ("1,5 billion", "fr", 1.5e12), ("500 k€", "fr", 5e5), ("5 Mio. €", "de", 5e6), ("2 Mrd", "de", 2e9), ("500 Tsd.", "de", 5e5), ("3 mil", "es", 3e3), ("2 mil millones", "es", 2e9), ("5 milhões", "pt-BR", 5e6), ("1,2 bi", "pt-BR", 1.2e9), ("4 miliardi", "it", 4e9),
        ("5 juta", "id", 5e6), ("2 M", "id", 2e9), ("7 triệu", "vi", 7e6), ("3 tỷ", "vi", 3e9), ("5 milyon", "tr", 5e6), ("8 bin", "tr", 8e3), ("3ล้าน", "th", 3e6), ("5พันล้านบาท", "th", 5e9), ("2หมื่น", "th", 2e4),
    ] {
        let read = numbers::number(text, lang);
        assert!(read.is_some_and(|v| (v - value).abs() <= value.abs() * 1e-9), "{lang} {text} {read:?}");
    }
}

/// The heights of the bars and the values written on a chart of one row of numbers.
fn drawn(kind: &str, lang: &str, values: &[&str]) -> (Vec<f32>, Vec<String>) {
    let mut s = Slide::default();
    let rows = std::iter::once(vec![String::new(), "a".into()]).chain(values.iter().map(|v| vec!["x".into(), v.to_string()])).collect();
    s.push(Kind::Chart { kind: kind.into(), rows });
    let s = lay(&s, &look("signal", lang, "16:9"), PLACE, &pics(), Mode::File);
    let mut long = vec![];
    for shape in &s.shapes {
        if let Shape::Path(path, _) = shape {
            let along: Vec<f32> = path.iter().filter_map(|p| match *p {
                shape::Seg::Move(x, y) | shape::Seg::Line(x, y) => Some(if kind == "bar" { x } else { y }),
                _ => None,
            }).collect();
            long.push(along.iter().copied().fold(f32::MIN, f32::max) - along.iter().copied().fold(f32::MAX, f32::min));
        }
    }
    let said = all_words(&s).iter().map(|w| w.paras.iter().flat_map(|p| &p.lines).flat_map(|l| &l.pieces).map(|p| p.text.as_str()).collect::<String>()).filter(|t| t != "x").collect();
    (long, said)
}

#[test]
fn bars_are_as_long_as_their_numbers_and_say_what_was_written() {
    for (lang, values, shares) in [
        ("ko", vec!["40", "25", "10"], vec![1.0, 0.625, 0.25]),
        ("ko", vec!["3천만", "5백만", "500만"], vec![1.0, 1.0 / 6.0, 1.0 / 6.0]),
        ("en", vec!["500K", "1.2M"], vec![0.5 / 1.2, 1.0]),
        ("ko", vec!["10", "-5"], vec![1.0, 0.5]),
        ("ko", vec!["1,234,567원", "617,283.5원"], vec![1.0, 0.5]),
        ("ko", vec!["1억 2천만원", "6천만원"], vec![1.0, 0.5]),
    ] {
        for kind in ["column", "bar"] {
            let (long, said) = drawn(kind, lang, &values);
            let most = long.iter().copied().fold(0.0, f32::max);
            assert_eq!(long.len(), values.len(), "{kind} {values:?}");
            for (l, s) in long.iter().zip(&shares) {
                assert!((l / most - s).abs() < 0.01, "{kind} {values:?} {long:?}");
            }
            assert_eq!(said, values, "{kind}");
        }
    }
    // Only over a trillion is a long number said shorter, and its unit stays.
    assert_eq!(drawn("column", "ko", &["₩1,234,567,890,000", "999,999,999,999원", "3조원"]).1, ["₩1.2조", "999,999,999,999원", "3조원"]);
    // Twelve long numbers beside each other are smaller, not others.
    let many = vec!["1,234,567원"; 12];
    for kind in ["column", "bar", "line", "donut"] {
        assert_eq!(drawn(kind, "ko", &many).1.iter().filter(|t| *t == "1,234,567원").count(), 12, "{kind}");
    }
}

#[test]
fn a_long_name_is_cut_before_the_license() {
    let mut p = pics();
    let name = "아주 긴 이름을 가진 사진가 ".repeat(8);
    if let Some(photo) = p.get_mut(&1) {
        photo.credit = format!("{name} · CC BY-SA 4.0");
    }
    for layout in ["pic_text", "pics4", "gallery"] {
        let s = lay(&sample(layout, "ko"), &look("paper", "ko", "4:3"), PLACE, &p, Mode::File);
        let lines: Vec<(String, f32)> = all_words(&s).iter().filter(|w| w.size == 11.0).map(|w| {
            let line = &w.paras[0].lines[0];
            (line.pieces.iter().map(|p| p.text.as_str()).collect(), line.w - w.area.w)
        }).collect();
        assert!(!lines.is_empty() && lines.iter().all(|(t, over)| t.starts_with("아주") && t.ends_with("… · CC BY-SA 4.0") && *over < 0.5), "{layout} {lines:?}");
    }
}
