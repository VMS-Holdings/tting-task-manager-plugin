//! Numbers in a text as people write them: `35,000원`, `3만5천`, `1.234,56 €`, `8개`, `x 12`, `5%`. Values are ten-thousandths.
use std::ops::Range;

const ONE: i128 = crate::money::QTY as i128;

#[derive(Debug, Clone, PartialEq)]
pub struct Figure {
    /// With its currency, unit or percent sign.
    pub at: Range<usize>,
    pub value: i64,
    pub money: bool,
    pub percent: bool,
    /// As it is written, empty when there is none.
    pub unit: String,
    /// `x 12`, `12x`.
    pub times: bool,
}

/// Full-width signs as the usual ones, and one kind of line end. The text keeps its case.
pub fn tidy(text: &str) -> String {
    text.replace("\r\n", "\n")
        .chars()
        .map(|c| match c {
            '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
            '\u{3000}' | '\r' => ' ',
            '\u{202f}' | '\u{2009}' => '\u{a0}',
            '￦' => '₩',
            '￥' => '¥',
            '−' => '-',
            '〜' => '~',
            _ => c,
        })
        .collect()
}

const BEFORE: &[&str] = &["US$", "R$", "CN¥", "₩", "$", "€", "£", "¥", "\\", "KRW", "USD", "EUR", "JPY", "CNY", "BRL"];
const AFTER: &[&str] = &[
    "원", "円", "元", "圆", "块", "€", "$", "£", "₩", "KRW", "USD", "EUR", "JPY", "CNY", "RMB", "BRL", "won", "dollars", "euros", "euro", "reais", "yuan", "yen", "dólares", "GBP",
];
/// What only looks like a currency or a unit: `원단`, `4인용`, `3개월차`.
const NOT_AFTER: &[&str] = &["원단", "원형", "원목", "대표", "대리", "장비", "건물", "부분", "본사"];
const UNITS: &[&str] = &[
    "개월", "시간", "박스", "세트", "셋트", "묶음", "켤레", "봉지", "자루", "상자", "개", "대", "장", "권", "명", "회", "병", "캔", "봉", "통", "팩", "롤", "포", "벌", "식", "건", "부", "매", "본", "톤",
    "쌍", "족", "판", "잔", "ヶ月", "か月", "カ月", "セット", "ケース", "時間", "個", "台", "枚", "本", "箱", "冊", "式", "名", "脚", "袋", "缶", "足", "組", "点", "束", "件", "回", "着", "个月", "個月", "小时", "小時",
    "公斤", "个", "张", "張", "把", "套", "瓶", "盒", "只", "支", "条", "包", "卷", "次", "双", "对", "组", "份", "桶", "吨", "pieces", "piece", "pcs", "pc", "ea", "units", "unit", "boxes", "box", "sets",
    "set", "hours", "hour", "hrs", "hr", "h", "months", "month", "days", "packs", "pack", "pairs", "pair", "rolls", "roll", "kg", "lbs", "tons", "bottles", "licenses", "seats", "users", "cartons", "cases", "sheets", "copies", "sessions",
    "unidades", "unidad", "unidade", "uds", "ud", "und", "un", "piezas", "pieza", "cajas", "caja", "horas", "hora", "paquetes", "pares", "peças", "peça", "caixas", "caixa", "pacotes", "pièces", "pièce", "boîtes", "heures", "heure", "unités", "unité",
];
const COMMA_POINT: &[&str] = &["es", "fr", "pt-BR"];

/// `1,200.50` or `1.200,50` in ten-thousandths. None: not one number, such as a day or a version.
fn plain(run: &str, lang: &str) -> Option<i128> {
    let run: String = run.chars().filter(|c| !c.is_whitespace()).collect();
    let comma_point = COMMA_POINT.contains(&lang);
    let marks: Vec<char> = run.chars().filter(|c| !c.is_ascii_digit()).collect();
    let after_last = |c: char| run.rsplit(c).next().map_or(0, str::len);
    let point = match (marks.contains(&'.'), marks.contains(&',')) {
        (true, true) => marks.last().copied(),
        (false, false) => None,
        (dot, _) => {
            let mark = if dot { '.' } else { ',' };
            let groups = marks.len() > 1 || (after_last(mark) == 3 && dot == comma_point);
            (!groups).then_some(mark)
        }
    };
    let (whole, rest) = point.and_then(|p| run.rsplit_once(p)).unwrap_or((&run, ""));
    let groups: Vec<&str> = whole.split(['.', ',']).collect();
    if groups.len() > 1 && (groups[0].is_empty() || groups[0].len() > 3 || groups[1..].iter().any(|g| g.len() != 3)) {
        return None;
    }
    let rest = rest.trim_end_matches('0');
    let whole = groups.concat();
    if whole.is_empty() || whole.len() > 15 || rest.len() > 4 {
        return None;
    }
    format!("{whole}{rest:0<4}").parse().ok()
}

fn small(c: char) -> Option<i128> {
    Some(match c {
        '천' | '千' => 1_000,
        '백' | '百' => 100,
        '십' | '十' => 10,
        _ => return None,
    })
}

fn big(c: char) -> Option<i128> {
    Some(match c {
        '만' | '万' | '萬' => 10_000,
        '억' | '億' | '亿' => 100_000_000,
        _ => return None,
    })
}

/// How many bytes the number at the start of `s` takes, without a sign.
fn run(s: &str, lang: &str) -> usize {
    let b = s.as_bytes();
    let mut n = 0;
    while n < b.len() {
        let digits = |from: usize| b[from.min(b.len())..].iter().take_while(|c| c.is_ascii_digit()).count();
        if b[n].is_ascii_digit() || (n > 0 && matches!(b[n], b'.' | b',') && digits(n + 1) > 0) {
            n += 1;
        } else if n > 0 && s[n..].starts_with('\u{a0}') && digits(n + 2) == 3 {
            n += 2;
        } else if n > 0 && n <= 7 && lang == "fr" && b[n] == b' ' && digits(n + 1) == 3 {
            let end = n + 4;
            let more = b.get(end) == Some(&b' ') && digits(end + 1) == 3;
            let money = (b.get(end) == Some(&b',') && digits(end + 1) == 2) || money_after(&s[end..]) > 0;
            if !more && !money {
                break;
            }
            n += 1;
        } else {
            break;
        }
    }
    n
}

fn starts(s: &str, word: &str) -> bool {
    s.get(..word.len()).is_some_and(|head| head.eq_ignore_ascii_case(word)) && !(word.is_ascii() && word.as_bytes()[word.len() - 1].is_ascii_alphabetic() && s[word.len()..].starts_with(|c: char| c.is_alphanumeric()))
}

fn space(s: &str) -> usize {
    s.chars().next().filter(|c| matches!(c, ' ' | '\u{a0}')).map_or(0, char::len_utf8)
}

/// The length of the currency after a number, with the space before it.
fn money_after(s: &str) -> usize {
    let gap = space(s);
    let rest = &s[gap..];
    if NOT_AFTER.iter().any(|w| rest.starts_with(w)) {
        return 0;
    }
    AFTER.iter().filter(|w| starts(rest, w)).map(|w| gap + w.len()).max().unwrap_or(0)
}

fn unit_after(s: &str) -> Option<(usize, &str)> {
    let gap = space(s);
    let rest = &s[gap..];
    if NOT_AFTER.iter().any(|w| rest.starts_with(w)) {
        return None;
    }
    let word = UNITS.iter().filter(|w| starts(rest, w)).max_by_key(|w| w.len())?;
    // "4인용", "3개들이", "2本立て": a part of the name.
    let after = &rest[word.len()..];
    (!["용", "들이", "짜리", "用", "掛", "立", "차", "급"].iter().any(|w| after.starts_with(w))).then(|| (gap + word.len(), &rest[..word.len()]))
}

fn percent_after(s: &str) -> usize {
    let gap = space(s);
    ["%", "퍼센트", "프로", "percent", "por ciento", "por cento", "pour cent"].iter().find(|w| starts(&s[gap..], w)).map_or(0, |w| gap + w.len())
}

/// The value at the start of `s` and how many bytes it takes: `3만5천`, `1억 2,000만`, `12.5k`, `3 mil`.
fn value(s: &str, lang: &str) -> Option<(i128, usize)> {
    let mut end = run(s, lang);
    let mut n = plain(&s[..end], lang)?;
    let (mut total, mut part, mut last_big) = (0i128, 0i128, i128::MAX);
    let mut scaled = false;
    loop {
        let mut rest = s[end..].chars();
        let sign = rest.next();
        if let Some(by) = sign.and_then(small) {
            part += n * by;
            n = 0;
            end += sign.map_or(0, char::len_utf8);
            scaled = true;
        } else if let Some(by) = sign.and_then(big).filter(|by| *by < last_big) {
            total += (part + n) * by;
            (part, n, last_big) = (0, 0, by);
            end += sign.map_or(0, char::len_utf8);
            scaled = true;
        } else {
            break;
        }
        // What follows belongs to it when it is written on, or is itself a number that can only be its lower part.
        let gap = space(&s[end..]);
        let next = &s[end + gap..];
        let len = run(next, lang);
        let Some(more) = plain(&next[..len], lang).filter(|_| len > 0) else { continue };
        let scale = next[len..].chars().next().is_some_and(|c| small(c).is_some() || big(c).is_some());
        if gap == 0 || scale || (more >= 1_000 * ONE && more < last_big * ONE && money_after(&next[len..]) > 0) {
            n = more;
            end += gap + len;
        }
    }
    if !scaled {
        let rest = &s[end..];
        if starts(rest, "k") {
            return Some((n * 1_000, end + 1));
        }
        let gap = space(rest);
        if COMMA_POINT.contains(&lang) && let Some(word) = ["mil", "mille"].iter().find(|w| starts(&rest[gap..], w)) {
            return Some((n * 1_000, end + gap + word.len()));
        }
    }
    Some((total + part + n, end))
}

/// Every number of the text, except those inside a code such as `PO-1182` and the measures of a thing such as `1400x700`.
pub fn all(text: &str, lang: &str) -> Vec<Figure> {
    let mut out: Vec<Figure> = vec![];
    let mut at = 0;
    while let Some(found) = text[at..].find(|c: char| c.is_ascii_digit()) {
        let start = at + found;
        let skip = |from: usize| from + text[from..].bytes().take_while(|c| c.is_ascii_digit() || matches!(c, b'.' | b',')).count().max(1);
        let before = &text[..start];
        let code = before.ends_with(|c: char| c.is_ascii_alphanumeric()) && !before.ends_with(['x', 'X'])
            || before.strip_suffix(['-', '_', '#', '/', ':']).is_some_and(|b| b.ends_with(|c: char| c.is_ascii_alphanumeric()));
        let currency = BEFORE.iter().find(|w| before.trim_end_matches(' ').ends_with(**w));
        let Some((n, len)) = value(&text[start..], lang).filter(|_| !code || currency.is_some()) else {
            at = skip(start);
            continue;
        };
        let mut end = start + len;
        let mut from = currency.map_or(start, |w| before.trim_end_matches(' ').len() - w.len());
        let after = money_after(&text[end..]);
        let mut fig = Figure { at: 0..0, value: 0, money: currency.is_some() || after > 0, percent: false, unit: String::new(), times: false };
        end += after;
        if !fig.money {
            let rate = percent_after(&text[end..]);
            fig.percent = rate > 0;
            end += rate;
            if let Some((len, unit)) = unit_after(&text[end..]).filter(|_| !fig.percent) {
                fig.unit = unit.to_string();
                end += len;
            }
        }
        let negative = text[..from].strip_suffix('-').is_some_and(|b| b.is_empty() || b.ends_with([' ', '\n', '\t', '(', ',', ';', '|', '"']));
        if negative {
            from -= 1;
        }
        let lead = text[..from].trim_end_matches(' ');
        let marked = lead.strip_suffix(['x', 'X', '×', '*', '✕']).is_some_and(|b| b.is_empty() || !b.ends_with(|c: char| c.is_ascii_alphabetic()));
        let trail = &text[end..];
        let trail_mark = trail.trim_start_matches(' ').strip_prefix(['x', 'X', '×', '*', '✕']).filter(|r| !r.starts_with(|c: char| c.is_ascii_alphabetic()));
        fig.times = !fig.money && (marked || trail_mark.is_some());
        // Written together and bare on both sides of the sign, it is a size.
        let size = trail.starts_with(['x', 'X', '×', '*']) && trail_mark.is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()) && value(r, lang).is_some_and(|(_, n)| money_after(&r[n..]) == 0))
            || (marked && !fig.money && fig.unit.is_empty() && lead.len() == from && lead[..lead.len() - lead.chars().last().map_or(0, char::len_utf8)].ends_with(|c: char| c.is_ascii_digit()));
        // A number with letters behind it that are no unit is a name: "1400mm", "3D".
        let named = !fig.money && fig.unit.is_empty() && !fig.percent && !fig.times && trail.starts_with(|c: char| c.is_ascii_alphabetic());
        at = end.max(start + 1);
        let Ok(n) = i64::try_from(n) else { continue };
        if size || named {
            continue;
        }
        fig.value = if negative { -n } else { n };
        fig.at = from..end;
        out.push(fig);
    }
    out
}

const WORDS: &[(&str, i64)] = &[
    ("한", 1), ("하나", 1), ("두", 2), ("둘", 2), ("세", 3), ("셋", 3), ("네", 4), ("넷", 4), ("다섯", 5), ("여섯", 6), ("일곱", 7), ("여덟", 8), ("아홉", 9), ("열", 10), ("스무", 20),
    ("one", 1), ("two", 2), ("three", 3), ("four", 4), ("five", 5), ("six", 6), ("seven", 7), ("eight", 8), ("nine", 9), ("ten", 10), ("eleven", 11), ("twelve", 12), ("dozen", 12),
    ("一", 1), ("二", 2), ("两", 2), ("兩", 2), ("三", 3), ("四", 4), ("五", 5), ("六", 6), ("七", 7), ("八", 8), ("九", 9), ("十", 10), ("un", 1), ("una", 1), ("dos", 2), ("tres", 3), ("cuatro", 4), ("cinco", 5), ("seis", 6),
    ("siete", 7), ("ocho", 8), ("nueve", 9), ("diez", 10), ("une", 1), ("deux", 2), ("trois", 3), ("quatre", 4), ("cinq", 5), ("sept", 7), ("huit", 8), ("neuf", 9), ("dix", 10), ("douze", 12), ("um", 1), ("uma", 1),
    ("dois", 2), ("duas", 2), ("três", 3), ("quatro", 4), ("sete", 7), ("oito", 8), ("nove", 9), ("dez", 10), ("doze", 12),
];

/// A count in words, with its unit: `두 대`, `three`. Only for a piece that is known to be a quantity.
pub fn in_words(piece: &str) -> Option<(i64, String)> {
    let piece = piece.trim().to_lowercase();
    let (word, n) = WORDS.iter().filter(|(w, _)| piece.starts_with(w)).max_by_key(|(w, _)| w.len())?;
    let rest = &piece[word.len()..];
    if word.is_ascii() && rest.starts_with(|c: char| c.is_alphabetic()) {
        return None;
    }
    let unit = unit_after(rest).map(|(_, u)| u.to_string());
    (rest.trim().is_empty() || unit.is_some() || word.is_ascii()).then(|| (n * crate::money::QTY, unit.unwrap_or_default()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str, lang: &str) -> Vec<String> {
        all(&tidy(text), lang).iter().map(|f| format!("{}{}{}{}{}", crate::money::text(f.value, 4), if f.money { "$" } else { "" }, if f.percent { "%" } else { "" }, f.unit, if f.times { "x" } else { "" })).collect()
    }

    #[test]
    fn amounts_as_people_write_them() {
        for (text, want) in [
            ("3만5천", "35000"), ("35,000원", "35000$"), ("₩35000", "35000$"), ("３５，０００円", "35000$"), ("3만 5천원", "35000$"), ("3만5000원", "35000$"), ("3만 5,000원", "35000$"), ("1억 2,000만원", "120000000$"),
            ("3.5만원", "35000$"), ("2천만 원", "20000000$"), ("5백만원", "5000000$"), ("$1,200.50", "1200.5$"), ("12.5k", "12500"), ("1,2", "1.2"), ("3万5千円", "35000$"), ("-3개", "-3개"), ("US$ 40", "40$"),
        ] {
            assert_eq!(read(text, "ko"), [want], "{text}");
        }
        for (text, lang, want) in [("1.234,56 €", "es", "1234.56$"), ("R$ 1.200", "pt-BR", "1200$"), ("1 234,56 €", "fr", "1234.56$"), ("1\u{202f}200 €", "fr", "1200$"), ("12,5", "fr", "12.5"), ("3 mil", "es", "3000"), ("1.200", "en", "1.2")] {
            assert_eq!(read(text, lang), [want], "{text}");
        }
    }

    #[test]
    fn quantities_keep_their_unit() {
        assert_eq!(read("컨설팅 2시간, 의자 8개, 볼펜 3박스, 종이 10 EA, 단가 3만 5개", "ko"), ["2시간", "8개", "3박스", "10EA", "30000", "5개"]);
        assert_eq!(read("x 12, 12x, 8 × 450,000원, 5% 할인", "ko"), ["12x", "12x", "8x", "450000$", "5%"]);
        assert_eq!(read("6 chairs, 2 hours, 3 pcs", "en"), ["6", "2hours", "3pcs"]);
    }

    #[test]
    fn codes_and_sizes_are_no_numbers() {
        assert_eq!(read("PO-1182 HD-001 A4 1400x700 1400×700mm 1400mm 2026.12.30", "ko"), Vec::<String>::new());
        assert_eq!(read("4인용 식탁 2개", "ko"), ["4", "2개"]);
        assert_eq!(read("원단 3 원단", "ko"), ["3"]);
    }

    #[test]
    fn counts_in_words() {
        assert_eq!([in_words("두 대"), in_words("Three"), in_words("两台"), in_words("세로"), in_words("oneself")], [Some((20_000, "대".into())), Some((30_000, String::new())), Some((20_000, "台".into())), None, None]);
    }
}
