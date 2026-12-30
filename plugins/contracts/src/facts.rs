//! Days, amounts and names read out of a contract by rule. Used when the model does not answer, and to check what it says.
use crate::dates;
use crate::doc::{Doc, fold, lang_of, places};
use crate::forms::month;
use chrono::NaiveDate;

/// A day as it is written: `from..to` are letters of the text.
#[derive(Clone, Debug, PartialEq)]
pub struct Day {
    pub day: NaiveDate,
    /// `03/04/2026` can be read two ways.
    pub doubt: bool,
    pub from: usize,
    pub to: usize,
}

fn numeral(c: char) -> Option<i64> {
    match c {
        '0'..='9' => Some(c as i64 - '0' as i64),
        '０'..='９' => Some(c as i64 - '０' as i64),
        _ => None,
    }
}

fn digits(t: &[char], i: usize) -> Option<(i64, usize)> {
    let n = t[i.min(t.len())..].iter().take_while(|c| numeral(**c).is_some()).count();
    (1..=8).contains(&n).then(|| (t[i..i + n].iter().fold(0, |s, c| s * 10 + numeral(*c).unwrap_or(0)), i + n))
}

/// Chinese numerals: `二〇二六` as well as `二十三`.
fn kanji(t: &[char], i: usize) -> Option<(i64, usize)> {
    let run: Vec<char> = t[i.min(t.len())..].iter().copied().take_while(|c| "〇零一二三四五六七八九十元".contains(*c)).collect();
    if run.is_empty() || run.len() > 5 {
        return None;
    }
    let d = |c: char| if c == '零' { Some(0) } else if c == '元' { Some(1) } else { "〇一二三四五六七八九".chars().position(|k| k == c).map(|n| n as i64) };
    let n = match run.iter().position(|c| *c == '十') {
        Some(p) => run[..p].last().map_or(Some(1), |c| d(*c))? * 10 + run[p + 1..].first().map_or(Some(0), |c| d(*c))?,
        None => run.iter().try_fold(0, |s, c| Some(s * 10 + d(*c)?))?,
    };
    Some((n, i + run.len()))
}

fn any(t: &[char], i: usize) -> Option<(i64, usize)> {
    digits(t, i).or_else(|| kanji(t, i))
}

fn gap(t: &[char], mut i: usize) -> usize {
    while t.get(i).is_some_and(|c| c.is_whitespace()) {
        i += 1;
    }
    i
}

fn unit(t: &[char], i: usize, units: &str) -> Option<usize> {
    let i = gap(t, i);
    t.get(i).filter(|c| units.contains(**c)).map(|_| i + 1)
}

fn letters(t: &[char], i: usize) -> (String, usize) {
    let n = t[i.min(t.len())..].iter().take_while(|c| c.is_alphabetic()).count();
    (t[i.min(t.len())..].iter().take(n).collect(), i + n)
}

/// Skips `de`, `of`, a comma, `th` and the like between the parts of a day.
fn between(t: &[char], i: usize) -> usize {
    let mut i = i;
    loop {
        let start = i;
        i = gap(t, i);
        if t.get(i).is_some_and(|c| matches!(c, ',' | '.' | 'º' | '°')) {
            i += 1;
        }
        let (w, e) = letters(t, i);
        if ["de", "del", "of", "day", "the", "st", "nd", "rd", "th", "er", "do"].contains(&w.to_lowercase().as_str()) {
            i = e;
        }
        if i == start {
            return i;
        }
    }
}

fn day_at(t: &[char], i: usize, lang: &str) -> Option<(i64, i64, i64, bool, usize)> {
    let eras = [("令和", 2018), ("平成", 1988)];
    let start: String = t[i..].iter().take(2).collect();
    if let Some((_, base)) = eras.iter().find(|e| e.0 == start) {
        let (y, e) = any(t, gap(t, i + 2))?;
        let (m, e) = any(t, gap(t, unit(t, e, "年")?))?;
        let (d, e) = any(t, gap(t, unit(t, e, "月")?))?;
        return Some((base + y, m, d, false, unit(t, e, "日")?));
    }
    if let Some((a, e)) = any(t, i) {
        if let Some(e2) = unit(t, e, "년年") {
            let (m, e) = any(t, gap(t, e2))?;
            let (d, e) = any(t, gap(t, unit(t, e, "월月")?))?;
            return Some((a, m, d, false, unit(t, e, "일日")?));
        }
        let sep = gap(t, e);
        if let Some(c) = t.get(sep).filter(|c| matches!(c, '-' | '.' | '/' | '．' | '–')) {
            let (b, e) = digits(t, gap(t, sep + 1))?;
            let second = gap(t, e);
            if t.get(second) != Some(c) {
                return None;
            }
            let (d, e) = digits(t, gap(t, second + 1))?;
            if (1900..=2200).contains(&a) {
                return Some((a, b, d, false, e));
            }
            if !(1900..=2200).contains(&d) {
                return None;
            }
            // Day first everywhere but in English, unless that cannot be.
            let american = lang == "en" && *c == '/';
            let (m, day) = if (american && a <= 12) || b > 12 { (a, b) } else { (b, a) };
            return Some((d, m, day, a <= 12 && b <= 12 && a != b, e));
        }
        if (1..=31).contains(&a) {
            let (w, e) = letters(t, between(t, e));
            let m = month(&w)?;
            let (y, e) = digits(t, between(t, e))?;
            return Some((y, i64::from(m), a, false, e));
        }
        return None;
    }
    let (w, e) = letters(t, i);
    let m = month(&w)?;
    let (d, e) = digits(t, between(t, e))?;
    let (y, e) = digits(t, between(t, e))?;
    Some((y, i64::from(m), d, false, e))
}

pub fn days(text: &str, lang: &str) -> Vec<Day> {
    let t: Vec<char> = text.chars().collect();
    let mut out = vec![];
    let mut i = 0;
    while i < t.len() {
        let begins = i == 0 || !(t[i - 1].is_alphabetic() && t[i].is_alphabetic() && t[i].is_ascii() || numeral(t[i - 1]).is_some() && numeral(t[i]).is_some());
        let found = if begins { day_at(&t, i, lang) } else { None };
        let day = found.and_then(|(y, m, d, doubt, e)| Some((dates::parse(&format!("{y:04}-{m:02}-{d:02}"))?, doubt, e)));
        match day {
            Some((day, doubt, to)) => {
                out.push(Day { day, doubt, from: i, to });
                i = to;
            }
            None => i += 1,
        }
    }
    out
}

/// An amount as it is written: a plain number and its currency when that is named.
#[derive(Clone, Debug, PartialEq)]
pub struct Sum {
    pub value: String,
    pub cur: Option<&'static str>,
    pub from: usize,
    pub to: usize,
}

/// `1.234,50` and `1,234.50` alike, in hundredths.
fn amount(t: &[char], i: usize) -> Option<(i128, usize)> {
    let len = t[i.min(t.len())..].iter().take_while(|c| numeral(**c).is_some() || matches!(c, ',' | '.' | '，' | '\u{a0}' | '\u{202f}')).count();
    let mut run: Vec<char> = t[i..i + len].to_vec();
    while run.last().is_some_and(|c| numeral(*c).is_none()) {
        run.pop();
    }
    if run.is_empty() || run.len() > 24 {
        return None;
    }
    let end = i + run.len();
    let last = run.iter().rposition(|c| numeral(*c).is_none());
    let part = last.filter(|p| {
        let tail = run.len() - p - 1;
        matches!(run[*p], ',' | '.') && tail <= 2 && run.iter().filter(|c| **c == run[*p]).count() == 1
    });
    let read = |c: &[char]| c.iter().filter_map(|c| numeral(*c)).fold(0i128, |s, d| s * 10 + i128::from(d));
    let whole = read(&run[..part.unwrap_or(run.len())]);
    let cents = part.map_or(0, |p| read(&run[p + 1..]) * if run.len() - p == 2 { 10 } else { 1 });
    Some((whole * 100 + cents, end))
}

/// `이천사백만` and `二千四百万` in hundredths.
fn spoken(t: &[char], i: usize) -> Option<(i128, usize)> {
    let digit = |c: char| "일이삼사오육칠팔구".chars().position(|k| k == c).or_else(|| "一二三四五六七八九".chars().position(|k| k == c)).map(|n| n as i128 + 1);
    let small = |c: char| match c {
        '십' | '十' => Some(10),
        '백' | '百' => Some(100),
        '천' | '千' => Some(1000),
        _ => None,
    };
    let (mut all, mut part, mut last, mut e, mut units) = (0i128, 0i128, None, i, 0);
    while let Some(c) = t.get(e).copied() {
        if let Some(d) = digit(c) {
            last = Some(d);
        } else if let Some(u) = small(c) {
            part += last.take().unwrap_or(1) * u;
            units += 1;
        } else if let Some(b) = big(c) {
            all += (part + last.take().unwrap_or(0)).max(1) * b;
            part = 0;
            units += 1;
        } else {
            break;
        }
        e += 1;
    }
    (units > 0 && e - i > 1).then(|| ((all + part + last.unwrap_or(0)) * 100, e))
}

fn big(c: char) -> Option<i128> {
    match c {
        '만' | '万' | '萬' => Some(10_000),
        '억' | '億' | '亿' => Some(100_000_000),
        _ => None,
    }
}

const BEFORE: [(&str, &str); 22] = [
    ("US$", "USD"), ("CA$", "CAD"), ("A$", "AUD"), ("S$", "SGD"), ("R$", "BRL"), ("$", "USD"), ("€", "EUR"), ("£", "GBP"), ("₩", "KRW"), ("￦", "KRW"), ("¥", "?"), ("￥", "?"), ("KRW", "KRW"), ("USD", "USD"),
    ("EUR", "EUR"), ("JPY", "JPY"), ("CNY", "CNY"), ("RMB", "CNY"), ("GBP", "GBP"), ("BRL", "BRL"), ("CAD", "CAD"), ("AUD", "AUD"),
];
const AFTER: [(&str, &str); 24] = [
    ("원", "KRW"), ("円", "JPY"), ("엔", "JPY"), ("元", "CNY"), ("위안", "CNY"), ("달러", "USD"), ("유로", "EUR"), ("€", "EUR"), ("$", "USD"), ("krw", "KRW"), ("usd", "USD"), ("eur", "EUR"), ("jpy", "JPY"), ("cny", "CNY"),
    ("gbp", "GBP"), ("brl", "BRL"), ("cad", "CAD"), ("aud", "AUD"), ("sgd", "SGD"), ("dollar", "USD"), ("euro", "EUR"), ("reais", "BRL"), ("pound", "GBP"), ("yen", "JPY"),
];

pub fn sums(text: &str, lang: &str) -> Vec<Sum> {
    let t: Vec<char> = text.chars().collect();
    let yen = if lang == "zh-Hans" { "CNY" } else { "JPY" };
    let mut out: Vec<Sum> = vec![];
    let mut i = 0;
    while i < t.len() {
        if i > 0 && (numeral(t[i - 1]).is_some() || t[i - 1].is_ascii_alphabetic()) {
            i += 1;
            continue;
        }
        let Some((mut n, mut e)) = amount(&t, i).or_else(|| spoken(&t, i)) else {
            i += 1;
            continue;
        };
        // 2억 4,000만, 2.5 million
        let mut all = 0i128;
        let mut scaled = false;
        loop {
            let mut u = gap(&t, e);
            let mut scale = 1i128;
            if let Some(k) = t.get(u).and_then(|c| [('천', 1000), ('千', 1000), ('백', 100), ('百', 100)].iter().find(|k| k.0 == *c)).map(|k| k.1)
                && t.get(u + 1).copied().and_then(big).is_some()
            {
                scale = k;
                u += 1;
            }
            if let Some(b) = t.get(u).copied().and_then(big) {
                all += n * scale * b;
                (n, e, scaled) = (0, u + 1, true);
                if let Some((more, end)) = amount(&t, gap(&t, e)) {
                    (n, e) = (more, end);
                    continue;
                }
            } else if letters(&t, u).0.to_lowercase().starts_with("million") {
                (n, e, scaled) = (n * 1_000_000, letters(&t, u).1, true);
            }
            break;
        }
        all += n;
        let before: String = t[i.saturating_sub(5)..i].iter().collect::<String>().trim_end().to_uppercase();
        let after: String = t[e..].iter().take(8).collect::<String>().trim_start().to_lowercase();
        let cur = BEFORE
            .iter()
            .find(|b| before.ends_with(b.0))
            .map(|b| if b.1 == "?" { yen } else { b.1 })
            .or_else(|| AFTER.iter().find(|a| after.starts_with(a.0) && !after.starts_with("원칙") && !after.starts_with("원본")).map(|a| a.1));
        if all > 0 && (cur.is_some() || scaled) {
            let part = if all % 100 == 0 { String::new() } else { format!(".{:02}", all % 100).trim_end_matches('0').to_string() };
            out.push(Sum { value: format!("{}{part}", all / 100), cur, from: i, to: e });
        }
        i = e.max(i + 1);
    }
    out
}

/// Whether the digits of a number are in the words at all.
pub fn has_number(text: &str, value: &str) -> bool {
    let bare = |s: &str| s.chars().filter_map(numeral).map(|d| d.to_string()).collect::<String>();
    let want = bare(value.trim_end_matches('0').trim_end_matches('.'));
    !want.is_empty() && text.split(|c: char| !(numeral(c).is_some() || matches!(c, ',' | '.'))).any(|w| bare(w).trim_end_matches('0') == want.trim_end_matches('0') && !w.is_empty())
}

/// A value found by rule and the words it was found in.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub key: &'static str,
    pub value: String,
    pub cur: Option<&'static str>,
    pub quote: String,
    pub doubt: bool,
}

const SIGNED: [&str; 22] = [
    "체결일", "계약일", "작성일", "계약 체결", "締結日", "契約日", "契約締結", "签订日期", "签署日期", "签订日", "signed", "dated", "entered into", "date of this", "fecha de firma", "firmado", "date de signature", "fait à", "signé", "data de assinatura", "assinado", "일자",
];
const PERIOD: [&str; 16] = ["기간", "期間", "期限", "有効", "有效", "term", "period", "effective", "plazo", "vigencia", "duración", "durée", "prazo", "vigência", "duração", "존속"];
const START: [&str; 14] = ["시작일", "개시일", "착수일", "발효일", "開始日", "起始日", "生效日", "start date", "commence", "effective date", "fecha de inicio", "date de début", "data de início", "입사일"];
const END: [&str; 17] = ["종료일", "만료일", "까지", "만기", "갚는 날", "終了日", "満了日", "まで", "届满", "终止日期", "end date", "expire", "until", "fecha de fin", "date de fin", "data de término", "vence"];
const MONEY: [&str; 34] = [
    "금액", "대금", "이용료", "보증금", "총액", "합계", "용역비", "임금", "공급가", "수수료", "원금", "代金", "金額", "料金", "報酬", "金额", "价款", "费用", "价格", "报酬", "fee", "price", "amount", "total", "payment", "importe", "precio", "honorarios", "montant", "prix", "valor", "preço", "remuneração", "redevance",
];
const TOTAL: [&str; 11] = ["합계", "총액", "총 ", "계약금액", "合計", "総額", "总额", "合计", "total", "totale", "toutes taxes"];

fn has(text: &str, words: &[&str]) -> bool {
    words.iter().any(|w| text.contains(w))
}

/// Days and the amount. What is not sure is marked, what is not there is left out.
pub fn by_rule(doc: &Doc) -> Vec<Found> {
    let lang = lang_of(&doc.text());
    let names = places(doc);
    let texts: Vec<String> = doc.b.iter().map(|b| b.text()).collect();
    let mut out: Vec<Found> = vec![];
    let quote = |n: usize, from: usize, to: usize| -> String {
        let t: Vec<char> = texts[n].chars().collect();
        if t.len() <= 200 { texts[n].trim().to_string() } else { t[from.saturating_sub(40)..(to + 40).min(t.len())].iter().collect::<String>().trim().to_string() }
    };
    let mut put = |key: &'static str, d: &Day, q: String, doubt: bool| {
        if !out.iter().any(|f| f.key == key) {
            out.push(Found { key, value: dates::iso(d.day), cur: None, quote: q, doubt: d.doubt || doubt });
        }
    };
    let mut head = String::new();
    let mut lone: Option<(usize, Day)> = None;
    for (n, text) in texts.iter().enumerate() {
        let low = text.to_lowercase();
        if n > 0 && names[n] != names[n - 1] && !names[n].is_empty() && doc.b[n].t == "h2" {
            head = low.clone();
        }
        let found = days(text, lang);
        if found.is_empty() {
            continue;
        }
        if let [a, b, ..] = &found[..]
            && a.day < b.day
            && (has(&low, &PERIOD) || has(&head, &PERIOD) || text.contains(['~', '～', '∼']) || low.contains("부터"))
        {
            put("starts", a, quote(n, a.from, b.to), false);
            put("ends", b, quote(n, a.from, b.to), false);
            continue;
        }
        let d = &found[0];
        let q = quote(n, d.from, d.to);
        if has(&low, &START) {
            put("starts", d, q, false);
        } else if has(&low, &END) {
            put("ends", d, q, false);
        } else if has(&low, &SIGNED) {
            put("signed", d, q, false);
        } else if text.chars().count() <= d.to - d.from + 12 {
            lone = Some((n, d.clone()));
        }
    }
    if let Some((n, d)) = lone {
        put("signed", &d, quote(n, d.from, d.to), false);
    }
    let mut best: Option<(i32, usize, Sum)> = None;
    let mut seen = 0;
    for (n, text) in texts.iter().enumerate() {
        let low = text.to_lowercase();
        for m in sums(text, lang) {
            seen += 1;
            let rank = i32::from(has(&low, &MONEY)) + 2 * i32::from(has(&low, &TOTAL));
            let size = |v: &str| v.parse::<f64>().unwrap_or(0.0);
            if best.as_ref().is_none_or(|b| rank > b.0 || rank == b.0 && size(&m.value) > size(&b.2.value)) {
                best = Some((rank, n, m));
            }
        }
    }
    if let Some((rank, n, m)) = best {
        out.push(Found { key: "amount", quote: quote(n, m.from, m.to), value: m.value, cur: m.cur, doubt: rank == 0 || seen > 1 });
    }
    out
}

/// A length like `3개월` or `30 days`: number and `m` or `d`.
pub fn length(text: &str) -> Option<(i64, &'static str)> {
    let t: Vec<char> = text.trim().trim_start_matches('+').chars().collect();
    let (n, e) = any(&t, 0)?;
    let rest: String = t[gap(&t, e)..].iter().collect::<String>().to_lowercase();
    let is = |l: &[&str]| l.iter().any(|w| rest.starts_with(w));
    if is(&["개월", "달", "か月", "ヶ月", "ヵ月", "カ月", "个月", "個月", "month", "mes", "mois", "mês", "m"]) && !rest.starts_with("min") {
        Some((n, "m"))
    } else if is(&["년", "年", "year", "año", "an", "y"]) {
        Some((n * 12, "m"))
    } else if is(&["주", "週", "周", "week", "sem", "w"]) {
        Some((n * 7, "d"))
    } else if is(&["일", "日", "天", "day", "día", "dia", "jour", "d", "j"]) {
        Some((n, "d"))
    } else {
        None
    }
}

/// Who the contract is between: the name, and what the contract calls them (`갑`, `Supplier`).
pub fn parties(doc: &Doc) -> Vec<(String, String)> {
    const MARKS: [&str; 15] = ["이하", "以下", "hereinafter", "hereafter", "the ", "referred", "\"", "“", "「", "『", "«", "‘", "'", "adelante", "doravante"];
    const PARTS: [&str; 24] = [
        "와 ", "과 ", "및 ", "은 ", "는 ", ", ", "、", "，", "。", "と", "和", "与", "及", " and ", " y ", " et ", " e ", "between ", "entre ", "BETWEEN ", "ENTRE ", ": ", "：", "\t",
    ];
    let mut out: Vec<(String, String)> = vec![];
    let mut add = |name: &str, role: &str| {
        let bare = |s: &str| s.trim().trim_matches(|c: char| "\"'“”‘’「」『』«»,.:;：，、·-".contains(c) || c.is_whitespace()).to_string();
        let (name, role) = (bare(name), bare(role));
        let fits = (2..=80).contains(&name.chars().count()) && !name.starts_with('[') && !name.contains('{');
        if fits && !role.is_empty() && role.chars().count() <= 24 && !out.iter().any(|p| fold(&p.0) == fold(&name) || p.1 == role) {
            out.push((name, role));
        }
    };
    let begin = crate::doc::heads(doc).first().map_or(doc.b.len(), |h| h.0).clamp(4, 14);
    for b in doc.b.iter().take(begin) {
        let text = b.text();
        let mut from = 0;
        while let Some(open) = text[from..].find(['(', '（']).map(|n| n + from) {
            let after = open + text[open..].chars().next().map_or(1, char::len_utf8);
            let Some(close) = text[after..].find([')', '）']).map(|n| n + after) else { break };
            let inside = &text[after..close];
            from = close + text[close..].chars().next().map_or(1, char::len_utf8);
            if !MARKS.iter().any(|m| inside.to_lowercase().starts_with(m) || inside.contains(['“', '"', '「', '«', '‘', '\''])) {
                continue;
            }
            let quoted: Vec<&str> = inside.split(['"', '“', '”', '「', '」', '『', '』', '«', '»', '‘', '’', '\'']).collect();
            let role = if quoted.len() >= 3 { quoted[1].trim().to_string() } else { inside.trim_start_matches("이하").trim_start_matches("以下").trim().to_string() };
            let role = ["the ", "le ", "la ", "el ", "o ", "a "].iter().find_map(|a| role.strip_prefix(a)).unwrap_or(&role).to_string();
            let before = text[..open].trim_end();
            let start = PARTS.iter().filter_map(|p| before.rfind(p).map(|n| n + p.len())).filter(|n| before[*n..].trim().chars().count() > 1).max().unwrap_or(0);
            let start = before[..start].rfind([')', '）']).map_or(start, |n| if start == 0 { n + 1 } else { start });
            add(&before[start..], &role);
        }
        for (label, rest) in [':', '：'].iter().filter_map(|c| text.split_once(*c)) {
            let label = label.trim();
            if ["갑", "을", "병", "甲", "乙", "甲方", "乙方", "Party A", "Party B", "임대인", "임차인", "사용자", "근로자", "채권자", "채무자"].contains(&label.trim_matches(['“', '”', '"', '(', ')', ' '])) {
                add(rest.split(['(', '（', ',', '，']).next().unwrap_or_default(), label);
            }
        }
        if out_full(&text) {
            break;
        }
    }
    out.truncate(4);
    out
}

/// A very long first paragraph is no list of names.
fn out_full(text: &str) -> bool {
    text.len() > 6_000
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::plain;

    #[test]
    fn reads_days() {
        for (text, lang, want) in [
            ("계약 기간은 2026년 1월 5일부터 2027. 1. 4.까지로 한다", "ko", "2026-01-05 2027-01-04"),
            ("2026-03-04 ~ 2026/12/31", "ko", "2026-03-04 2026-12-31"),
            ("2026年3月4日から令和8年12月31日まで", "ja", "2026-03-04 2026-12-31"),
            ("二〇二六年三月十四日", "zh-Hans", "2026-03-14"),
            ("from March 4, 2026 to 31st of December, 2026", "en", "2026-03-04 2026-12-31"),
            ("del 4 de marzo de 2026 al 1 de abril de 2027", "es", "2026-03-04 2027-04-01"),
            ("du 1er août 2026 au 31 décembre 2026", "fr", "2026-08-01 2026-12-31"),
            ("de 4 de março de 2026 a 31/12/2026", "pt-BR", "2026-03-04 2026-12-31"),
            ("3월 4일, 2026년 3월, 2026년 2월 30일, 제12조 3항, 1.2.3", "ko", ""),
        ] {
            assert_eq!(days(text, lang).iter().map(|d| dates::iso(d.day)).collect::<Vec<_>>().join(" "), want, "{text}");
        }
        let one = |t, l| days(t, l).first().map(|d| (dates::iso(d.day), d.doubt)).unwrap();
        assert_eq!(one("03/04/2026", "en"), ("2026-03-04".into(), true));
        assert_eq!(one("03/04/2026", "es"), ("2026-04-03".into(), true));
        assert_eq!(one("13/04/2026", "en"), ("2026-04-13".into(), false));
    }

    #[test]
    fn reads_amounts() {
        for (text, lang, want) in [
            ("금 24,000,000원정", "ko", "24000000 KRW"),
            ("연 2,400만 원", "ko", "24000000 KRW"),
            ("2억 4,000만 원", "ko", "240000000 KRW"),
            ("일금 이천사백만원", "ko", "24000000 KRW"),
            ("3천만원", "ko", "30000000 KRW"),
            ("￥1,200,000 or 90万円", "ja", "1200000 JPY 900000 JPY"),
            ("人民币 12,500.50 元", "zh-Hans", "12500.5 CNY"),
            ("a fee of US$ 24,000.00 and 2.5 million dollars", "en", "24000 USD 2500000 USD"),
            ("24.000,50 € y 1.200 euros", "es", "24000.5 EUR 1200 EUR"),
            ("R$ 1.500,00", "pt-BR", "1500 BRL"),
            ("30일 안에 제5조 100개를 원칙으로", "ko", ""),
        ] {
            let got = sums(text, lang).iter().map(|s| format!("{} {}", s.value, s.cur.unwrap_or("-"))).collect::<Vec<_>>().join(" ");
            assert_eq!(got, want, "{text}");
        }
        assert!(has_number("매월 2,000,000원", "2000000") && !has_number("매월 200원 3개", "23") && has_number("0.5%", "0.5"));
    }

    #[test]
    fn finds_values_by_rule() {
        let d = plain("용역계약서\n주식회사 누리상사(이하 “갑”)와 모아디자인(이하 “을”이라 한다)은 계약한다.\n제1조 (계약 기간)\n2026년 2월 1일부터 2027년 1월 31일까지로 한다.\n제2조 (대금)\n공급가는 9,000,000원, 부가세는 900,000원, 합계는 9,900,000원이다.\n위약금은 50,000,000원으로 한다.\n2026년 1월 20일");
        let f = by_rule(&d);
        let v = |k: &str| f.iter().find(|f| f.key == k).map(|f| f.value.as_str()).unwrap_or("");
        assert_eq!([v("signed"), v("starts"), v("ends"), v("amount")], ["2026-01-20", "2026-02-01", "2027-01-31", "9900000"]);
        assert!(f.iter().all(|f| !crate::doc::find(&d, &f.quote, "").is_empty()));
        assert!(by_rule(&plain("각서\n열심히 하겠다.")).is_empty());
    }

    #[test]
    fn finds_parties() {
        let of = |t: &str| parties(&plain(t));
        let p = |l: &[(&str, &str)]| l.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
        assert_eq!(of("계약서\n주식회사 누리상사(이하 “갑”)와 온빛바이오(이하 \"을\"이라 한다)는 다음과 같이 계약한다."), p(&[("주식회사 누리상사", "갑"), ("온빛바이오", "을")]));
        assert_eq!(of("契約書\n株式会社ヌリ（以下「甲」という。）と株式会社オン（以下「乙」という。）は、次のとおり契約する。"), p(&[("株式会社ヌリ", "甲"), ("株式会社オン", "乙")]));
        assert_eq!(of("Agreement\nThis agreement is between Nuri Trading Co. (\"Client\") and Moa Design LLC (the \"Supplier\")."), p(&[("Nuri Trading Co", "Client"), ("Moa Design LLC", "Supplier")]));
        assert_eq!(of("服务合同\n甲方：努里商贸有限公司\n乙方：晨光软件有限公司"), p(&[("努里商贸有限公司", "甲方"), ("晨光软件有限公司", "乙方")]));
        assert!(of("각서\n열심히(매우) 하겠다.").is_empty());
    }

    #[test]
    fn reads_lengths() {
        assert_eq!(["3m", "30d", "+12m", "3개월", "1 year", "60 days", "2 semanas", "abc"].map(length), [Some((3, "m")), Some((30, "d")), Some((12, "m")), Some((3, "m")), Some((12, "m")), Some((60, "d")), Some((14, "d")), None]);
    }
}
