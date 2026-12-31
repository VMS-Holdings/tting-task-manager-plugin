//! Reading the numbers people write, and what charts make of them.

/// A number and what is written around it.
#[derive(Debug, PartialEq)]
pub struct Read {
    pub value: f64,
    /// Before the number, without its sign: `₩`.
    pub before: String,
    /// After the number and the words that make it bigger: `원` of `3천만원`.
    pub after: String,
}

/// A number as a person writes it: `62%`, `1,200원`, `₩3.5억`, `1억 2천만`, `500K`, `-5`. None when it is not one number.
pub fn number(text: &str, lang: &str) -> Option<f64> {
    read(text, lang).map(|r| r.value)
}

/// A number that stands for itself, not one that counts names such as `항목 12` or `Room 3`.
pub fn amount(text: &str, lang: &str) -> bool {
    read(text, lang).is_some_and(|r| r.before.chars().filter(|c| c.is_alphabetic()).all(|c| c.is_ascii_uppercase()))
}

pub fn read(text: &str, lang: &str) -> Option<Read> {
    let text: String = text.trim().chars().map(|c| if c == '\u{2212}' { '-' } else { c }).filter(|c| !matches!(c, '\u{a0}' | '\u{202f}')).collect();
    let start = text.find(|c: char| c.is_ascii_digit())?;
    let before = &text[..start];
    if before.chars().filter(|c| c.is_alphabetic()).count() > 3 {
        return None;
    }
    let paid = before.contains(['$', '€', '£', '¥', '₩']);
    let (first, after) = plain(&text[start..], lang)?;
    let first = if before.ends_with('.') { format!("0.{first}").parse().ok()? } else { first };
    let (times, mut after) = times(after, lang, paid);
    let (mut value, mut last) = (first * times, times);
    // `1억 2천만` is one number: every further part counts something smaller.
    while last >= 1e3 && after.starts_with(|c: char| c.is_ascii_digit()) {
        let (more, rest) = plain(after, lang)?;
        let (times, rest) = self::times(rest, lang, paid);
        if times >= last || more * times >= last {
            return None;
        }
        value += more * times;
        (last, after) = (times, rest);
    }
    if after.contains(|c: char| c.is_ascii_digit()) || after.chars().count() > 12 {
        return None;
    }
    let minus = before.contains('-') || (before.contains('(') && after.contains(')'));
    let before = before.trim_end_matches('.').chars().filter(|c| *c != '-').collect::<String>().trim().to_string();
    Some(Read { value: if minus { -value } else { value }, before, after: after.to_string() })
}

/// The digits at the start of a text as a number, and what follows them.
fn plain<'a>(text: &'a str, lang: &str) -> Option<(f64, &'a str)> {
    let long = text.find(|c: char| !(c.is_ascii_digit() || c == ',' || c == '.')).unwrap_or(text.len());
    let (mut digits, mut after) = (text[..long].to_string(), text[long..].trim_start());
    while digits.ends_with([',', '.']) {
        digits.pop();
    }
    // `1 200` in French.
    while let Some(next) = after.get(..3).filter(|n| n.chars().all(|c| c.is_ascii_digit()) && !after[3..].starts_with(|c: char| c.is_ascii_digit())) {
        digits.push_str(next);
        after = after[3..].trim_start();
    }
    let comma_first = matches!(lang, "de" | "es" | "fr" | "it" | "pt-BR" | "id" | "vi" | "tr");
    let threes = |mark: char| digits.split(mark).skip(1).all(|g| g.len() == 3) && digits.split(mark).next().is_some_and(|g| (1..=3).contains(&g.len()));
    let plain = match (digits.contains(','), digits.contains('.')) {
        (true, true) if digits.rfind(',') > digits.rfind('.') => digits.replace('.', "").replace(',', "."),
        (true, true) => digits.replace(',', ""),
        (true, false) if threes(',') && !(comma_first && digits.matches(',').count() == 1) => digits.replace(',', ""),
        (true, false) if digits.matches(',').count() == 1 => digits.replace(',', "."),
        (true, false) => return None,
        (false, true) if threes('.') && (comma_first || digits.matches('.').count() > 1) => digits.replace('.', ""),
        _ => digits,
    };
    Some((plain.parse().ok()?, after))
}

/// Written right after the digits and right after each other: `3천만`, `2万亿`, `5พันล้าน`.
const SIGNS: [(&str, f64); 20] = [
    ("십", 1e1), ("백", 1e2), ("천", 1e3), ("만", 1e4), ("억", 1e8), ("조", 1e12), ("十", 1e1), ("百", 1e2), ("千", 1e3), ("万", 1e4), ("萬", 1e4), ("億", 1e8), ("亿", 1e8), ("兆", 1e12),
    ("สิบ", 1e1), ("ร้อย", 1e2), ("พัน", 1e3), ("หมื่น", 1e4), ("แสน", 1e5), ("ล้าน", 1e6),
];
/// Words that only begin like one of them: three pieces, a hundredth, a full mark.
const NOT_SIGNS: [&str; 11] = ["조각", "조합", "조항", "만족", "만점", "백분", "십분", "百分", "千葉", "พันธุ์", "ร้อยละ"];

/// Words of their own after the number, by language. The first list holds in every language that does not say otherwise.
const WORDS: [(&str, &[(&str, f64)]); 10] = [
    ("", &[("K", 1e3), ("k", 1e3), ("M", 1e6), ("B", 1e9), ("T", 1e12), ("bn", 1e9), ("mn", 1e6), ("mln", 1e6), ("tn", 1e12), ("trn", 1e12), ("thousand", 1e3), ("million", 1e6), ("millions", 1e6), ("billion", 1e9), ("billions", 1e9), ("trillion", 1e12), ("trillions", 1e12)]),
    ("fr", &[("mille", 1e3), ("Md", 1e9), ("Mds", 1e9), ("Mrd", 1e9), ("milliard", 1e9), ("milliards", 1e9), ("billion", 1e12), ("billions", 1e12)]),
    ("de", &[("T", 1e3), ("Tsd", 1e3), ("Tausend", 1e3), ("Mio", 1e6), ("Million", 1e6), ("Millionen", 1e6), ("Mrd", 1e9), ("Milliarde", 1e9), ("Milliarden", 1e9), ("Bio", 1e12), ("Billion", 1e12), ("Billionen", 1e12)]),
    ("es", &[("mil", 1e3), ("millón", 1e6), ("millones", 1e6), ("billón", 1e12), ("billones", 1e12)]),
    ("pt-BR", &[("mil", 1e3), ("mi", 1e6), ("milhão", 1e6), ("milhões", 1e6), ("bi", 1e9), ("bilhão", 1e9), ("bilhões", 1e9), ("tri", 1e12), ("trilhão", 1e12), ("trilhões", 1e12)]),
    ("it", &[("mila", 1e3), ("milione", 1e6), ("milioni", 1e6), ("mld", 1e9), ("miliardo", 1e9), ("miliardi", 1e9), ("bilione", 1e12), ("bilioni", 1e12)]),
    ("id", &[("rb", 1e3), ("ribu", 1e3), ("jt", 1e6), ("juta", 1e6), ("M", 1e9), ("miliar", 1e9), ("triliun", 1e12)]),
    ("vi", &[("nghìn", 1e3), ("ngàn", 1e3), ("tr", 1e6), ("triệu", 1e6), ("tỷ", 1e9), ("tỉ", 1e9)]),
    ("tr", &[("bin", 1e3), ("B", 1e3), ("milyon", 1e6), ("Mn", 1e6), ("milyar", 1e9), ("Mr", 1e9), ("Mlr", 1e9), ("trilyon", 1e12), ("Tr", 1e12)]),
    ("$", &[("m", 1e6), ("b", 1e9), ("t", 1e12)]),
];

/// How many times bigger the words after a number make it, and what follows them.
fn times<'a>(text: &'a str, lang: &str, paid: bool) -> (f64, &'a str) {
    let (mut times, mut rest) = (1.0, text.trim_start());
    let list = |name: &str| WORDS.iter().find(|(l, _)| *l == name).map_or(&[][..], |(_, w)| *w);
    loop {
        if NOT_SIGNS.iter().any(|w| rest.starts_with(w)) {
            break;
        }
        if let Some((sign, n)) = SIGNS.iter().find(|(s, _)| rest.starts_with(s)) {
            times *= n;
            rest = &rest[sign.len()..];
            continue;
        }
        // A whole word: `M` is a million, the `M` of `Mbps` is not.
        let word = &rest[..rest.find(|c: char| !c.is_alphabetic() || ('\u{ac00}'..='\u{d7a3}').contains(&c) || ('\u{3040}'..='\u{9fff}').contains(&c)).unwrap_or(rest.len())];
        let own = if lang.is_empty() { &[][..] } else { list(lang) };
        let money = if paid { list("$") } else { &[] };
        let Some((_, n)) = own.iter().chain(list("")).chain(money).find(|(w, _)| *w == word) else { break };
        times *= n;
        rest = rest[word.len()..].trim_start_matches('.').trim_start();
    }
    (times, rest.trim_start())
}

/// How long the bars are, as a share of the room, and where 0 stands in it.
pub fn bars(values: &[Option<f64>]) -> (Vec<f64>, f64) {
    let seen = || values.iter().flatten().copied();
    let (low, high) = (seen().fold(0.0, f64::min), seen().fold(0.0, f64::max));
    let whole = high - low;
    if whole <= 0.0 || !whole.is_finite() {
        return (vec![0.0; values.len()], 0.0);
    }
    (values.iter().map(|v| v.unwrap_or(0.0) / whole).collect(), -low / whole)
}

/// The share of each value in a pie. All 0 when nothing is over 0.
pub fn shares(values: &[Option<f64>]) -> Vec<f64> {
    let over = |v: &Option<f64>| v.unwrap_or(0.0).max(0.0);
    let sum: f64 = values.iter().map(over).sum();
    values.iter().map(|v| if sum > 0.0 && sum.is_finite() { over(v) / sum } else { 0.0 }).collect()
}

/// How full a ring is.
pub fn filled(value: f64) -> f64 {
    (value / 100.0).clamp(0.0, 1.0)
}

/// A number in few letters: `1.2조`, `3.4M`.
pub fn short(v: f64, lang: &str) -> String {
    let units: &[(f64, &str)] = match lang {
        "ko" => &[(1e12, "조"), (1e8, "억"), (1e4, "만")],
        "ja" => &[(1e12, "兆"), (1e8, "億"), (1e4, "万")],
        "zh-Hans" => &[(1e12, "万亿"), (1e8, "亿"), (1e4, "万")],
        _ => &[(1e12, "T"), (1e9, "B"), (1e6, "M"), (1e3, "K")],
    };
    let one = |v: f64| {
        let digits = if v.abs() >= 100.0 { 0 } else { 1 };
        let text = format!("{v:.digits$}");
        if digits == 1 { text.trim_end_matches('0').trim_end_matches('.').to_string() } else { text }
    };
    match units.iter().find(|(n, _)| v.abs() >= *n) {
        Some((n, unit)) => format!("{}{unit}", one(v / n)),
        None => one(v),
    }
}

/// `33.3%`.
pub fn percent(share: f64) -> String {
    let text = format!("{:.1}", share * 100.0);
    format!("{}%", text.strip_suffix(".0").unwrap_or(&text))
}
