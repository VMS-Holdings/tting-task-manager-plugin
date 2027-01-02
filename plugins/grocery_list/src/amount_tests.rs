use crate::amount::{Line, is_zero, plus, quick, scale, written};

const KO: [&str; 2] = ["꼭", "있으면"];

fn read(lang: &str, text: &str) -> Vec<(String, String)> {
    quick(lang, text, KO).into_iter().map(|l| (l.name, l.qty)).collect()
}

fn one(lang: &str, text: &str, name: &str, qty: &str) {
    assert_eq!(read(lang, text), [(name.to_string(), qty.to_string())], "{lang}: {text}");
}

#[test]
fn splits_a_name_and_a_quantity() {
    one("ko", "2 kg 감자", "감자", "2 kg");
    one("en", "milk 2l", "milk", "2l");
    one("en", "3x eggs", "eggs", "3");
    one("en", "eggs x3", "eggs", "3");
    one("en", "2 packs birthday candles", "birthday candles", "2 packs");
    one("ko", "-2 우유", "우유", "2");
    one("ko", "0 우유", "우유", "");
    one("ko", "우유 0개", "우유", "");
    one("ko", "2% 우유", "2% 우유", "");
    one("ko", "콜라 1.5L 2개", "콜라", "1.5L 2개");
    one("ko", "우유2개", "우유", "2개");
    one("ko", "감자2kg", "감자", "2kg");
    one("ko", "A4", "A4", "");
    one("ko", "A4 2장", "A4", "2장");
    one("ko", "달걀 한 판", "달걀", "1판");
    one("ko", "달걀 한판", "달걀", "1판");
    one("ko", "배추 반 포기", "배추", "0.5포기");
    one("ko", "우유 하나", "우유", "1개");
    one("ko", "사과 2~3개", "사과", "2~3개");
    one("ko", "참치김밥 2줄", "참치김밥", "2줄");
    one("ko", "7개월 이유식", "7개월 이유식", "");
    one("ko", "두부 1,5kg", "두부", "1,5kg");
    one("ko", "3", "3", "");
    one("ko", "2개", "2개", "");
}

#[test]
fn reads_other_languages() {
    one("en", "2 cups of flour", "flour", "2 cups");
    one("en", "2 garlic", "garlic", "2");
    one("en", "1 1/2 cups flour", "flour", "1 1/2 cups");
    one("en", "vitamin B12", "vitamin B12", "");
    one("en", "7up", "7up", "");
    one("fr", "500 g de farine", "farine", "500 g");
    one("fr", "2 douzaines d’œufs", "œufs", "2 douzaines");
    one("fr", "2 cuillères à soupe d'huile", "huile", "2 cuillères à soupe");
    one("es", "1,5 kg de patatas", "patatas", "1,5 kg");
    one("pt-BR", "2 caixas de leite", "leite", "2 caixas");
    one("ja", "牛乳2本", "牛乳", "2本");
    one("ja", "牛乳 ２本", "牛乳", "2本");
    one("ja", "醤油大さじ2", "醤油", "大さじ2");
    one("zh-Hans", "2瓶牛奶", "牛奶", "2瓶");
    one("zh-Hans", "牛奶2瓶", "牛奶", "2瓶");
    one("zh-Hans", "3 包子", "包子", "3");
    assert_eq!(read("ja", "牛乳、卵、パン").len(), 3);
}

#[test]
fn splits_lines_commas_and_bullets() {
    assert_eq!(read("ko", "우유, 빵, 버터\n\n[생활용품]\n1. 휴지\n2) 비누\n- [ ] 치약\n• 1.5L 콜라, ,").len(), 7);
    assert!(read("ko", "[과일, 채소]").is_empty());
    one("ja", "肉じゃが 2人分", "肉じゃが", "2人分");
    one("ko", "1. 휴지", "휴지", "");
    one("ko", "1.5L 콜라", "콜라", "1.5L");
    let line = |name: &str, qty: &str, note: &str, mark: &str| Line { name: name.into(), qty: qty.into(), note: note.into(), mark: mark.into() };
    let copied = "[채소·과일]\n- 딸기 (세일하면) · 있으면\n- 양파 2개\n- 우유 1.5L (저지방, 큰 것)\n[생활용품]\n- 휴지 · 꼭";
    assert_eq!(quick("ko", copied, KO), [line("딸기", "", "세일하면", "maybe"), line("양파", "2개", "", ""), line("우유", "1.5L", "저지방, 큰 것", ""), line("휴지", "", "", "must")]);
}

#[test]
fn moves_what_a_long_name_leaves_to_the_note() {
    let l = quick("ko", &format!("{}{}", "가".repeat(40), "나".repeat(90)), KO).remove(0);
    assert_eq!((l.name, l.note), ("가".repeat(40), "나".repeat(60)));
}

#[test]
fn adds() {
    for (lang, a, b, sum) in [
        ("ko", "2kg", "500g", "2.5kg"),
        ("ko", "500g", "500g", "1kg"),
        ("ko", "100g", "200g", "300g"),
        ("ko", "1.5L", "500ml", "2L"),
        ("ko", "1개", "2개", "3개"),
        ("ko", "2", "1개", "3개"),
        ("ko", "2단", "100g", "2단 + 100g"),
        ("ko", "", "2개", "2개"),
        ("ko", "2개", "", "2개"),
        ("ko", "한 판", "1판", "2판"),
        ("ko", "2~3개", "1개", "2~3개 + 1개"),
        ("ko", "0", "1개", "0 + 1개"),
        ("ko", "1/0", "1", "1/0 + 1"),
        ("ko", "1000000개", "1개", "1000000개 + 1개"),
        ("ko", "½", "1 1/2", "2"),
        ("ko", "1,500g", "1kg", "2.5kg"),
        ("ko", "0,500kg", "1kg", "1.5kg"),
        ("ko", "2 kg", "500g", "2.5 kg"),
        ("ko", "1.5L 2개", "1개", "1.5L 2개 + 1개"),
        ("en", "1 pack", "2 packs", "3 packs"),
        ("en", "2", "1 pack", "2 + 1 pack"),
        ("en", "2", "3", "5"),
        ("fr", "1,5 kg", "250 g", "1,75 kg"),
        ("ja", "大さじ1", "大さじ2", "大さじ3"),
        ("zh-Hans", "2", "1个", "3个"),
        ("pt-BR", "1 unidade", "1", "2 unidades"),
    ] {
        assert_eq!(plus(lang, a, b), sum, "{lang}: {a} + {b}");
    }
}

#[test]
fn scales() {
    for (lang, qty, from, to, want) in [
        ("ko", "200g", 2, 3, "300g"),
        ("ko", "1/2개", 2, 3, "1개"),
        ("ko", "1모", 2, 3, "2모"),
        ("ko", "2큰술", 2, 3, "3큰술"),
        ("ko", "400ml", 4, 6, "600ml"),
        ("ko", "100g", 3, 1, "33g"),
        ("ko", "1/2개", 2, 2, "1개"),
        ("ko", "1/2컵", 2, 2, "1/2컵"),
        ("ko", "한 줌", 2, 4, "한 줌"),
        ("ko", "한 모", 2, 4, "2모"),
        ("ko", "2~3개", 2, 4, "2~3개"),
        ("ko", "1g", 50, 1, "1g"),
        ("ko", "0.1컵", 50, 1, "0.01컵"),
        ("ko", "3개", 3, 1, "1개"),
        ("ko", "", 2, 3, ""),
        ("en", "1 cup", 2, 3, "1.5 cups"),
        ("fr", "1 kg", 2, 3, "1,5 kg"),
        ("en", "8 oz", 2, 1, "4 oz"),
        ("ja", "大さじ1", 2, 4, "大さじ2"),
    ] {
        assert_eq!(scale(lang, qty, from, to), want, "{lang}: {qty} {from} > {to}");
    }
}

#[test]
fn tells_zero_and_what_is_written() {
    assert!(["0", "0개", "-2", "-1.5kg", "0,0"].iter().all(|q| is_zero(q)));
    assert!(!["", "1/2", "0.5개", "조금", "10", "1/0"].iter().any(|q| is_zero(q)));
    assert!(written("ko", "1판", "달걀 한 판, 바나나"));
    assert!(written("ko", "2개", "우유 2개, 달걀 한 판"));
    assert!(!written("ko", "3개", "우유 2개"));
    assert!(written("ko", "조금", "소금 조금"));
    assert!(written("en", "2 packs", "two packs of gum"));
    assert!(written("zh-Hans", "2瓶", "两瓶牛奶"));
    assert!(written("ko", "1개", "우유 하나"));
}

#[test]
fn never_breaks() {
    let nasty = ["", " ", "(", ")", "()", "(((", "[", "[ ]", "-", "1/", "/2", "1,", ",,,", "½½", "1 1 1", "대", "한", "٣ x", "x", "×3×", "😀 2개", "1e9", "99999999999999999999999999999999999999", "1.2.3.4", "大さじ", "c. à s.", "2 c. à s.", "· 꼭", "(가) · 꼭", "）（", "İ 2 G"];
    for lang in ["ko", "ja", "zh-Hans", "en", "es", "fr", "pt-BR"] {
        for a in nasty {
            for b in nasty {
                quick(lang, &format!("{a}{b}\n{a} {b}"), KO);
                plus(lang, a, b);
                written(lang, a, b);
            }
            is_zero(a);
            scale(lang, a, 2, 50);
            scale(lang, a, 0, 0);
        }
    }
}
