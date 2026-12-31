//! Which language an answer is written in, as far as its letters tell.
use plugin_kit::serde_json::Value;

/// Letters looked at before anything is said about the language.
const ENOUGH: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Script {
    Hangul,
    Kana,
    Han,
    Thai,
    Other,
}

/// The letters a text is mostly written in. Japanese is known by its kana, however many Chinese characters stand between them.
pub fn script(text: &str) -> Option<Script> {
    let (mut hangul, mut kana, mut han, mut thai, mut other) = (0, 0, 0, 0, 0);
    for c in text.chars().filter(|c| c.is_alphabetic()) {
        match c {
            '\u{1100}'..='\u{11ff}' | '\u{3130}'..='\u{318f}' | '\u{ac00}'..='\u{d7ff}' => hangul += 2,
            '\u{3040}'..='\u{30ff}' | '\u{ff66}'..='\u{ff9f}' => kana += 2,
            '\u{3400}'..='\u{9fff}' => han += 2,
            '\u{0e00}'..='\u{0e7f}' => thai += 1,
            _ => other += 1,
        }
    }
    if hangul + kana + han + thai + other < ENOUGH {
        return None;
    }
    let cjk = if kana * 8 > han { (Script::Kana, kana + han) } else { (Script::Han, han) };
    [(Script::Hangul, hangul), cjk, (Script::Thai, thai), (Script::Other, other)].into_iter().max_by_key(|(_, n)| *n).map(|(s, _)| s)
}

/// `language` is a name of `llm::language`.
pub fn written_in(language: &str, text: &str) -> bool {
    let want = match language {
        "Korean" => Script::Hangul,
        "Japanese" => Script::Kana,
        "Simplified Chinese" => Script::Han,
        "Thai" => Script::Thai,
        _ => Script::Other,
    };
    script(text).is_none_or(|s| s == want)
}

/// Every text for people in an answer. A drawing is none.
pub fn texts(v: &Value) -> String {
    match v {
        Value::String(s) => format!("{s}\n"),
        Value::Array(a) => a.iter().map(texts).collect(),
        Value::Object(o) => o.iter().filter(|(k, _)| !["layout", "icon", "chart", "picture", "svg"].contains(&k.as_str())).map(|(_, v)| texts(v)).collect(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_tell_the_language() {
        assert!(written_in("Korean", "단골이 가게를 살려요. PDF 로 저장해요"));
        assert!(!written_in("English", "단골이 가게를 살려요. 다시 와요"));
        assert!(!written_in("Korean", "Regulars keep the shop alive"));
        assert!(written_in("Japanese", "常連客が店を支えます。会議資料を作成する"));
        assert!(!written_in("Simplified Chinese", "常連客が店を支えます。また来てくれます"));
        assert!(written_in("Simplified Chinese", "老顾客让小店活下去，午后也不冷清"));
        assert!(written_in("Spanish", "Los clientes fieles sostienen la tienda"));
        assert!(written_in("English", "안녕"), "too short to say");
    }
}
