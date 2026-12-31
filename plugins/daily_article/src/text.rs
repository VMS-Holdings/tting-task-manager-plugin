pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if (c as u32) < 0x20 && c != '\n' && c != '\t' => {}
            c => out.push(c),
        }
    }
    out
}

pub fn is_wide(c: char) -> bool {
    matches!(c as u32,
        0x1100..=0x11FF | 0x2E80..=0x303F | 0x3040..=0x30FF | 0x3130..=0x318F | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}

fn char_em(c: char) -> f64 {
    if is_wide(c) {
        1.0
    } else if c == ' ' {
        0.28
    } else if "il.,:;'|!`".contains(c) {
        0.3
    } else if c.is_ascii_uppercase() || c.is_ascii_digit() || "mwMW%@&".contains(c) {
        0.66
    } else {
        0.55
    }
}

pub fn width(s: &str, size: f64) -> f64 {
    s.chars().map(char_em).sum::<f64>() * size
}

pub fn breaks_anywhere(lang: &str) -> bool {
    matches!(lang, "ja" | "zh-Hans")
}

fn tokens(text: &str, lang: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut Vec<String>| {
        if !word.is_empty() {
            out.push(std::mem::take(word));
        }
    };
    for c in text.chars() {
        if c.is_whitespace() {
            flush(&mut word, &mut out);
            out.push(" ".into());
        } else if breaks_anywhere(lang) && is_wide(c) {
            flush(&mut word, &mut out);
            out.push(c.to_string());
        } else {
            word.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

/// Greedy line breaking by estimated glyph width; the last kept line ends with "…" when text is cut.
pub fn wrap(text: &str, max: f64, size: f64, lang: &str, max_lines: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for token in tokens(text.trim(), lang) {
        if token == " " {
            if !line.is_empty() {
                line.push(' ');
            }
            continue;
        }
        if width(&line, size) + width(&token, size) <= max {
            line.push_str(&token);
            continue;
        }
        if !line.trim().is_empty() {
            lines.push(line.trim_end().to_string());
        }
        line = String::new();
        for c in token.chars() {
            if width(&line, size) + char_em(c) * size > max && !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }
            line.push(c);
        }
    }
    if !line.trim().is_empty() {
        lines.push(line.trim_end().to_string());
    }
    if lines.len() > max_lines {
        lines.truncate(max_lines);
        if let Some(last) = lines.last_mut() {
            while !last.is_empty() && width(last, size) + size > max {
                last.pop();
            }
            last.push('…');
        }
    }
    lines
}

pub fn slug(title: &str) -> String {
    let mut out = String::new();
    for c in title.chars() {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
        if out.chars().count() >= 60 {
            break;
        }
    }
    out.trim_matches('-').to_string()
}

pub fn clip(s: &str, max_chars: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    s.chars()
        .take(max_chars)
        .collect::<String>()
        .trim_end()
        .to_string()
}

pub fn domain(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| {
            u.host_str()
                .map(|h| h.trim_start_matches("www.").to_string())
        })
        .unwrap_or_default()
}

/// Minutes to read a text, at least one.
pub fn minutes(text: &str) -> u32 {
    let wide = text.chars().filter(|c| is_wide(*c)).count() as f64;
    let words = text
        .split_whitespace()
        .filter(|w| !w.chars().any(is_wide) && w.chars().any(char::is_alphanumeric))
        .count() as f64;
    (wide / 500.0 + words / 220.0).round().max(1.0) as u32
}

/// Whether a text is already written in `lang`. Scripts tell Korean, Japanese and Chinese apart; the languages in
/// Latin letters are told apart by their most common words.
pub fn written_in(text: &str, lang: &str) -> bool {
    let sample: String = text.chars().take(6000).collect();
    let count = |f: &dyn Fn(char) -> bool| sample.chars().filter(|c| f(*c)).count() as f64;
    let letters = count(&char::is_alphabetic).max(1.0);
    let hangul = count(&|c| ('\u{AC00}'..='\u{D7A3}').contains(&c)) / letters;
    let kana = count(&|c| ('\u{3040}'..='\u{30FF}').contains(&c)) / letters;
    let han = count(&|c| ('\u{4E00}'..='\u{9FFF}').contains(&c)) / letters;
    let wide = hangul + kana + han;
    match lang {
        "ko" => hangul > 0.3,
        "ja" => kana > 0.1 && wide > 0.3,
        "zh-Hans" => han > 0.4 && kana < 0.02 && hangul < 0.02,
        _ if wide > 0.1 => false,
        _ => {
            const COMMON: [(&str, &[&str]); 4] = [
                (
                    "en",
                    &["the", "and", "of", "to", "is", "that", "with", "this"],
                ),
                ("es", &["el", "los", "las", "y", "del", "una", "con", "por"]),
                (
                    "fr",
                    &["le", "les", "des", "et", "est", "une", "dans", "pour"],
                ),
                ("pt-BR", &["o", "os", "não", "uma", "com", "em", "do", "da"]),
            ];
            let lower = sample.to_lowercase();
            let words: Vec<&str> = lower
                .split(|c: char| !c.is_alphabetic())
                .filter(|w| !w.is_empty())
                .collect();
            let hits = |list: &[&str]| words.iter().filter(|w| list.contains(w)).count();
            let best = COMMON.iter().max_by_key(|(_, list)| hits(list));
            best.is_some_and(|(l, list)| *l == lang && hits(list) * 20 >= words.len())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_latin_on_spaces_and_cjk_anywhere() {
        let lines = wrap(
            "The quick brown fox jumps over the lazy dog",
            400.0,
            40.0,
            "en",
            9,
        );
        assert!(lines.len() > 1 && lines.iter().all(|l| width(l, 40.0) <= 400.0));
        assert!(lines.iter().all(|l| !l.starts_with(' ')));
        let ja = wrap(
            "日本語の文章は単語の間に空白がありません",
            300.0,
            50.0,
            "ja",
            9,
        );
        assert!(ja.len() > 1 && ja.iter().all(|l| width(l, 50.0) <= 300.0));
        let ko = wrap(
            "한국어는 띄어쓰기 단위로 줄을 바꿉니다",
            300.0,
            50.0,
            "ko",
            9,
        );
        assert!(ko.iter().all(|l| !l.starts_with(' ') && !l.ends_with(' ')));
    }

    #[test]
    fn truncates_with_ellipsis() {
        let lines = wrap(
            "one two three four five six seven eight nine ten",
            200.0,
            40.0,
            "en",
            2,
        );
        assert_eq!(lines.len(), 2);
        assert!(lines[1].ends_with('…'));
    }

    #[test]
    fn tells_the_language_of_a_text() {
        let texts = [
            (
                "en",
                "The app reads the feed and keeps the posts that fit what you asked for, with a note on each.",
            ),
            (
                "ko",
                "앱이 RSS 를 읽고 관심사에 맞는 글만 남깁니다. Rust 와 SQLite 를 씁니다.",
            ),
            (
                "ja",
                "アプリはフィードを読み、関心に合う記事だけを残します。Rust を使います。",
            ),
            (
                "zh-Hans",
                "应用读取订阅源,只保留符合兴趣的文章,并附上说明。",
            ),
            (
                "es",
                "La aplicación lee los artículos del blog y guarda los que encajan con las cosas por las que preguntas.",
            ),
            (
                "fr",
                "Les articles sont lus dans le flux et une note est ajoutée pour chacun des sujets.",
            ),
            (
                "pt-BR",
                "O aplicativo lê os artigos do blog e guarda uma nota com cada um, mas não os que saem da lista.",
            ),
        ];
        for (lang, text) in texts {
            for (other, _) in texts {
                assert_eq!(
                    written_in(text, other),
                    lang == other,
                    "{lang} text as {other}"
                );
            }
        }
        assert!(!written_in("", "en") && !written_in("fn main() {}", "en"));
        assert_eq!(
            (
                minutes(""),
                minutes(&"word ".repeat(660)),
                minutes(&"가".repeat(2000))
            ),
            (1, 3, 4)
        );
    }

    #[test]
    fn escapes_and_slugs() {
        assert_eq!(
            esc("<a href=\"x\">&'"),
            "&lt;a href=&quot;x&quot;&gt;&amp;&apos;"
        );
        assert_eq!(slug("Safe, Fast: Rust 2026!"), "safe-fast-rust-2026");
        assert_eq!(slug("한국어 제목 / 테스트"), "한국어-제목-테스트");
        assert_eq!(domain("https://www.example.com/a"), "example.com");
    }
}
