//! The rules every number comes from. The screens and the tools both use these.
use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// Runs of spaces and line breaks become one space.
pub fn squeeze(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn clip(s: &str, max: usize) -> String {
    s.trim().chars().take(max).collect::<String>().trim_end().to_string()
}

/// The first words of a quote, for a request that has no title yet.
pub fn title_of(quote: &str) -> String {
    clip(&squeeze(quote), 60)
}

pub fn person_key(s: &str) -> String {
    squeeze(s).to_lowercase()
}

/// How many people said it: a named person once per company, a company without names once, a voice without either each time.
pub fn votes(said: &[(String, Option<i64>)]) -> i64 {
    let named: HashSet<(String, Option<i64>)> = said.iter().filter(|(p, _)| !p.trim().is_empty()).map(|(p, c)| (person_key(p), *c)).collect();
    let known: HashSet<i64> = named.iter().filter_map(|x| x.1).collect();
    let nameless = || said.iter().filter(|(p, _)| p.trim().is_empty());
    let only: HashSet<i64> = nameless().filter_map(|x| x.1).filter(|c| !known.contains(c)).collect();
    (named.len() + only.len() + nameless().filter(|x| x.1.is_none()).count()) as i64
}

fn pairs(s: &str) -> HashSet<(char, char)> {
    let kept: Vec<char> = s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
    kept.windows(2).map(|w| (w[0], w[1])).collect()
}

/// How alike two titles are, 0 to 1: shared pairs of neighbouring letters.
pub fn alike(a: &str, b: &str) -> f64 {
    let (a, b) = (pairs(a), pairs(b));
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    2.0 * a.intersection(&b).count() as f64 / (a.len() + b.len()) as f64
}

/// How much of a title stands in a text, 0 to 1: a long text does not make a short title count less.
pub fn within(text: &str, title: &str) -> f64 {
    let (text, title) = (pairs(text), pairs(title));
    if title.is_empty() { 0.0 } else { title.intersection(&text).count() as f64 / title.len() as f64 }
}

/// Two names with one key are one company: `㈜고래물류` is `고래물류`.
pub fn company_key(name: &str) -> String {
    const FORMS: [&str; 4] = ["(주)", "（주）", "㈜", "주식회사"];
    const ENDS: [&str; 4] = ["inc", "ltd", "llc", "co"];
    let whole = squeeze(name).to_lowercase();
    let mut key = whole.clone();
    loop {
        let mut next = key.trim().to_string();
        for f in FORMS {
            next = next.strip_prefix(f).or(next.strip_suffix(f)).unwrap_or(&next).trim().to_string();
        }
        let bare = next.trim_end_matches(['.', ',', ' ']);
        if let Some(head) = ENDS.iter().find_map(|e| bare.strip_suffix(e)).filter(|h| h.ends_with([' ', ',', '.'])) {
            next = head.trim_end_matches(['.', ',', ' ']).to_string();
        }
        if next.is_empty() || next == key {
            return if key.is_empty() { whole } else { key };
        }
        key = next;
    }
}

/// An amount people wrote, in hundredths. `None` when it is not plainly a number: `-5`, `120만`.
pub fn money(s: &str) -> Option<i64> {
    let mut kept: String = s.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_uppercase();
    for sign in ["KRW", "JPY", "CNY", "USD", "EUR", "BRL", "RMB", "US$", "R$", "₩", "￦", "$", "€", "¥", "￥", "£", "원", "円", "元"] {
        kept = kept.strip_prefix(sign).or(kept.strip_suffix(sign)).unwrap_or(&kept).to_string();
    }
    let digit = |c: char| c.is_ascii_digit();
    if !kept.starts_with(digit) || !kept.ends_with(digit) || !kept.chars().all(|c| digit(c) || matches!(c, '.' | ',')) {
        return None;
    }
    let (dots, commas) = (kept.matches('.').count(), kept.matches(',').count());
    let last = kept.rfind(['.', ',']);
    let tail = last.map_or(0, |i| kept.len() - i - 1);
    let point = last.filter(|_| if dots > 0 && commas > 0 { true } else { dots + commas == 1 && tail <= 2 });
    let (whole, part) = point.map_or((kept.as_str(), ""), |i| (&kept[..i], &kept[i + 1..]));
    // `1,234.567`: more decimals than money has. `1.200.300,5,` never gets here.
    if part.len() > 2 || point.is_some_and(|i| whole.contains(&kept[i..=i])) {
        return None;
    }
    let whole: i64 = whole.chars().filter(|c| digit(*c)).collect::<String>().parse().ok().filter(|n| *n <= 1_000_000_000_000_000)?;
    Some(whole * 100 + format!("{part:0<2}").parse::<i64>().ok()?)
}

/// `1,200,000원`, `1,200.50 USD`: an amount the way the screens write it.
pub fn money_text(lang: &str, v: i64, cur: &str) -> String {
    let (group, point) = match lang {
        "es" | "pt-BR" => (".", ","),
        "fr" => ("\u{202f}", ","),
        _ => (",", "."),
    };
    let whole = (v / 100).to_string();
    let mut out = String::new();
    for (n, d) in whole.chars().enumerate() {
        if n > 0 && (whole.len() - n).is_multiple_of(3) {
            out.push_str(group);
        }
        out.push(d);
    }
    if v % 100 != 0 {
        out = format!("{out}{point}{:02}", v % 100);
    }
    if lang == "ko" && cur == "KRW" { format!("{out}원") } else { format!("{out} {cur}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_people_not_quotes() {
        let said = [("김", Some(1)), ("김 ", Some(1)), ("박", Some(1)), ("", Some(1)), ("", Some(2)), ("", Some(2)), ("", None), ("", None)];
        assert_eq!(votes(&said.map(|(p, c)| (p.to_string(), c))), 5);
        assert_eq!(votes(&[("김".into(), Some(1)), ("김".into(), Some(2)), ("김".into(), None)]), 3);
        assert_eq!(votes(&[]), 0);
    }

    #[test]
    fn measures_how_alike_titles_are() {
        assert!((alike("엑셀로 내보내기", "엑셀 내보내기") - 8.0 / 11.0).abs() < 1e-9);
        assert_eq!(alike("엑셀로 내보내기", "다크 모드"), 0.0);
        assert_eq!(alike("가", "가"), 0.0);
        assert_eq!(alike("Dark mode!", "dark-mode"), 1.0);
        assert_eq!(within("다크 모드 넣어 주세요", "다크 모드"), 1.0);
        assert_eq!(within("다크 모드 넣어 주세요", "모드 바꾸기"), 0.25);
        assert_eq!(within("가", "가"), 0.0);
    }

    #[test]
    fn knows_one_company_by_its_names() {
        for (a, b) in [("㈜고래물류", "고래물류"), ("주식회사  고래물류", "고래물류 (주)"), ("Acme Co., Ltd.", "ACME"), ("Acme,Inc", "acme"), ("  A   B ", "a b")] {
            assert_eq!(company_key(a), company_key(b), "{a} {b}");
        }
        for (name, key) in [("㈜", "㈜"), ("Costco", "costco"), ("Inc", "inc"), ("Co. Ltd", "co")] {
            assert_eq!(company_key(name), key);
        }
    }

    #[test]
    fn reads_money_people_write() {
        for (s, v) in [("₩1,200,000", 1200000.0), ("1.200,50", 1200.5), ("12,50", 12.5), ("1.200", 1200.0), ("1,200.5", 1200.5), ("1.299.000", 1299000.0), ("R$ 1.500,00", 1500.0), ("300 000 €", 300000.0), ("500,000원", 500000.0), ("0", 0.0)] {
            assert_eq!(money(s), Some((v * 100.0) as i64), "{s}");
        }
        for s in ["-5", "120만", "", "abc", "1,234.567", "1,2.3,4", "12.", "99999999999999999999"] {
            assert_eq!(money(s), None, "{s}");
        }
    }

    #[test]
    fn writes_money() {
        assert_eq!(money_text("ko", 120_000_000, "KRW"), "1,200,000원");
        assert_eq!(money_text("pt-BR", 150_050, "BRL"), "1.500,50 BRL");
    }
}
