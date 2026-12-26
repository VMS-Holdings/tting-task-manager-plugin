//! Hides who a person is before text goes to a model.
use crate::util::digits;

/// A digit as it is, and one typed in the full-width form.
fn digit(c: char) -> Option<char> {
    match c {
        '0'..='9' => Some(c),
        '０'..='９' => char::from_u32(c as u32 - '０' as u32 + '0' as u32),
        _ => None,
    }
}

fn joins(c: char) -> bool {
    matches!(c, '-' | ' ' | '(' | ')' | '.' | '\u{a0}' | '－' | '‐' | '‑' | '–' | '—' | '−' | '·' | '･')
}

/// Digits that stand together: where they are in the text, and what they are.
struct Group {
    from: usize,
    to: usize,
    digits: String,
}

/// How many of the groups make one phone number, from the first one on.
fn phone(g: &[Group], plus: bool) -> Option<usize> {
    let len: Vec<usize> = g.iter().take(6).map(|x| x.digits.len()).collect();
    let first = g[0].digits.as_str();
    let total = |n: usize| len[..n].iter().sum::<usize>();
    // The most groups that still are one number, each of a size people write.
    let most = |from: usize, to: usize| (1..=len.len()).rev().find(|n| (from..=to).contains(&total(*n)) && (*n == 1 || len[1..*n].iter().all(|l| (2..=4).contains(l))));
    if plus {
        return most(8, 15).or_else(|| (len.len() > 1 && len[0] <= 3 && (8..=15).contains(&total(2))).then_some(2));
    }
    if first == "82" && len.len() > 1 && g[1].digits.starts_with("10") {
        return (2..=len.len()).find(|n| total(*n) == 12);
    }
    if first.starts_with('0') && !first.starts_with("00") {
        if len.len() >= 3 && (2..=4).contains(&len[0]) && matches!(len[1], 3 | 4) && len[2] == 4 {
            return Some(3);
        }
        // 26 12 2026: a day.
        let day = len.len() >= 3 && len[0] == 2 && len[1] == 2 && len[2] == 4 && g[2].digits.starts_with("20");
        return if day { None } else { most(9, 12).filter(|_| len[0] <= 5 || len[0] >= 9) };
    }
    if first.starts_with("8210") && len[0] == 12 {
        return Some(1);
    }
    let mobile = first.starts_with('1') && first.len() >= 3 && first.as_bytes()[1] >= b'3';
    if mobile && (len[0] == 11 || (len.len() >= 3 && len[..3] == [3, 4, 4])) {
        return Some(if len[0] == 11 { 1 } else { 3 });
    }
    (len.len() >= 3 && len[..3] == [3, 3, 4]).then_some(3)
}

/// Phone numbers, also right next to other numbers: `3개 010-…`, `2 010-…`.
fn phones(text: &str) -> String {
    let c: Vec<char> = text.chars().collect();
    let mut runs: Vec<Vec<Group>> = vec![];
    let mut n = 0;
    while n < c.len() {
        if digit(c[n]).is_none() {
            n += 1;
            continue;
        }
        let from = n;
        while n < c.len() && digit(c[n]).is_some() {
            n += 1;
        }
        let group = Group { from, to: n, digits: c[from..n].iter().copied().filter_map(digit).collect() };
        match runs.last_mut().filter(|r| r.last().is_some_and(|l| from - l.to <= 3 && c[l.to..from].iter().all(|x| joins(*x)))) {
            Some(run) => run.push(group),
            None => runs.push(vec![group]),
        }
    }
    let mut out = String::new();
    let mut at = 0;
    for run in &runs {
        let mut i = 0;
        while i < run.len() {
            let g = &run[i];
            let plus = g.from > 0 && matches!(c[g.from - 1], '+' | '＋');
            // 0.12345678 is an amount.
            let part = g.digits == "0" && c.get(g.to) == Some(&'.');
            match phone(&run[i..], plus).filter(|_| !part) {
                Some(k) => {
                    out.extend(&c[at..g.from - usize::from(plus)]);
                    out.push_str("[phone]");
                    at = run[i + k - 1].to;
                    i += k;
                }
                None => i += 1,
            }
        }
    }
    out.extend(&c[at..]);
    out
}

fn emails(text: &str) -> String {
    let part = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+' | '%');
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut n = 0;
    while n < chars.len() {
        if matches!(chars[n], '@' | '＠') && n + 1 < chars.len() && part(chars[n + 1]) && out.chars().last().is_some_and(part) {
            while out.chars().last().is_some_and(part) {
                out.pop();
            }
            n += 1;
            while n < chars.len() && part(chars[n]) {
                n += 1;
            }
            out.push_str("[email]");
        } else {
            out.push(chars[n]);
            n += 1;
        }
    }
    out
}

/// `12`, `12-3`, `12번지`, `12,`: a house number, not an amount like `2개`.
fn is_house(w: &str) -> bool {
    let rest = w.trim_start_matches(|c: char| c.is_ascii_digit() || c == '-');
    w.starts_with(|c: char| c.is_ascii_digit()) && ["", ",", ".", "번지", "번지,", "길", "번길", "가길", "에", "으로", "로"].contains(&rest)
}

/// `101동`, `1203호로`, `3층`: how many digits, and which of them.
fn unit(w: &str) -> Option<(usize, char)> {
    let n = w.chars().take_while(char::is_ascii_digit).count();
    let c = w.chars().nth(n)?;
    (n > 0 && matches!(c, '동' | '호' | '층')).then_some((n, c))
}

/// `월드컵로12`, `테헤란로1길`: a road with its number in one word.
fn is_road_and_house(w: &str) -> bool {
    let w = w.trim_end_matches([',', '.']);
    let w = w.strip_suffix("번길").or_else(|| w.strip_suffix('길')).unwrap_or(w);
    let road = w.trim_end_matches(|c: char| c.is_ascii_digit() || c == '-');
    road.len() < w.len() && road.chars().count() >= 3 && road.ends_with(['로', '길']) && road.chars().all(|c| ('가'..='힣').contains(&c))
}

/// Street addresses as Korea writes them: `월드컵로 12 101동 1203호`, `마포구 서교동 123-4`.
fn streets(text: &str) -> String {
    let words: Vec<&str> = text.split_inclusive(char::is_whitespace).collect();
    let at = |n: usize| words.get(n).map(|x| x.trim()).unwrap_or_default();
    let ends = |w: &str, of: &[char]| w.chars().count() >= 2 && w.ends_with(of) && !w.starts_with(|c: char| c.is_ascii_digit());
    let mut out = String::new();
    let mut n = 0;
    while n < words.len() {
        let w = at(n);
        let road = w.chars().count() >= 3 && w.ends_with(['로', '길']) && is_house(at(n + 1));
        let lot = ends(w, &['동', '리', '가', '읍', '면']) && is_house(at(n + 1)) && (at(n + 1).contains(['-', '번']) || (n > 0 && ends(at(n - 1), &['구', '시', '군', '읍', '면'])));
        let flat = unit(w).is_some_and(|(d, c)| d >= 3 && c == '동');
        let whole = is_road_and_house(w);
        if !road && !lot && !flat && !whole {
            out.push_str(words[n]);
            n += 1;
            continue;
        }
        n += if road || lot { 2 } else { 1 };
        if (road || whole) && at(n - 1).trim_end_matches(',').ends_with('길') && is_house(at(n)) {
            n += 1;
        }
        while unit(at(n)).is_some() || (at(n).contains('-') && is_house(at(n))) {
            n += 1;
        }
        out.push_str("[address] ");
    }
    out
}

const ROADS: [&str; 26] = [
    "street", "st", "avenue", "ave", "road", "rd", "boulevard", "blvd", "drive", "dr", "lane", "ln", "way", "court", "ct", "place", "pl", "terrace", "square", "highway", "hwy", "parkway", "pkwy", "circle",
    "close", "crescent",
];
/// Kinds of road that come before the name.
const ROADS_FIRST: [&str; 16] = ["calle", "avenida", "avda", "av", "paseo", "plaza", "carrer", "rue", "avenue", "boulevard", "place", "chemin", "rua", "travessa", "alameda", "rodovia"];

/// Addresses in Latin letters: `123 Main Street`, `12 rue de la Paix`, `Calle Mayor 12`, `Rua Augusta, 1500`.
fn latin_streets(text: &str) -> String {
    let words: Vec<&str> = text.split_inclusive(char::is_whitespace).collect();
    let bare = |n: usize| words.get(n).map(|w| w.trim().trim_matches([',', '.', ';', ':']).to_lowercase()).unwrap_or_default();
    let number = |n: usize| {
        let w = bare(n);
        w.starts_with(|c: char| c.is_ascii_digit()) && w.len() <= 7 && w.chars().filter(|c| c.is_alphabetic()).count() <= 1
    };
    let mut out = String::new();
    let mut n = 0;
    while n < words.len() {
        let named = words[n].starts_with(char::is_uppercase) || !words[n].is_ascii();
        // How far the name goes: every word of it but `de`, `of` and the like begins with a capital.
        let name = |from: usize| (from..words.len().min(from + 6)).take_while(|i| words[*i].starts_with(char::is_uppercase) || matches!(bare(*i).as_str(), "de" | "la" | "del" | "du" | "des" | "da" | "do" | "dos" | "st" | "of" | "the" | "le" | "les"));
        let last = if number(n) {
            let after = name(n + 1).skip(1).find(|i| ROADS.contains(&bare(*i).as_str()));
            after.or_else(|| ROADS_FIRST.contains(&bare(n + 1).as_str()).then(|| name(n + 2).last()).flatten())
        } else if ROADS_FIRST.contains(&bare(n).as_str()) && named {
            name(n + 1).last().map(|i| i + 1).filter(|i| number(*i))
        } else {
            None
        };
        let Some(last) = last else {
            out.push_str(words[n]);
            n += 1;
            continue;
        };
        n = last + 1;
        if matches!(bare(n).as_str(), "apt" | "unit" | "suite" | "ste" | "flat" | "piso" | "apto" | "apartment" | "#") {
            n += 2;
        }
        out.push_str("[address] ");
    }
    out
}

/// `神南1-2-3`, `西湖路123号5栋402室`: the numbers after a place in Japanese and Chinese addresses.
fn east_streets(text: &str) -> String {
    let c: Vec<char> = text.chars().collect();
    let han = |x: char| ('\u{4e00}'..='\u{9fff}').contains(&x) || ('\u{3040}'..='\u{30ff}').contains(&x);
    let num = |x: char| digit(x).is_some();
    let mut out = String::new();
    let mut n = 0;
    while n < c.len() {
        let start = num(c[n]) && n > 0 && han(c[n - 1]) && !num(c[n - 1]);
        let mut to = n;
        let (mut groups, mut marks) = (0, 0);
        while start && to < c.len() {
            let from = to;
            while to < c.len() && num(c[to]) {
                to += 1;
            }
            if to == from {
                break;
            }
            groups += 1;
            let rest: String = c[to..c.len().min(to + 2)].iter().collect();
            let mark = ["丁目", "番地", "号楼", "单元"].iter().find(|m| rest.starts_with(**m)).map(|m| m.chars().count());
            let one = rest.chars().next().filter(|x| matches!(x, '番' | '号' | '號' | '栋' | '室' | '楼' | '弄' | '幢'));
            marks += usize::from(mark.is_some() || one.is_some());
            to += mark.or(one.map(|_| 1)).unwrap_or(0);
            if c.get(to).is_some_and(|x| matches!(x, '-' | '－' | '−' | 'の')) && c.get(to + 1).is_some_and(|x| num(*x)) {
                to += 1;
            }
        }
        let road = n > 0 && matches!(c[n - 1], '路' | '街' | '巷' | '道') && marks > 0;
        if start && (groups >= 3 || (groups == 2 && marks == 2) || road) {
            out.push_str("[address]");
            n = to;
        } else {
            out.push(c[n]);
            n += 1;
        }
    }
    out
}

/// Parts of an address on file, whatever part of it the text quotes: two words of it in a row with a number among them.
fn quoted(text: &str, address: &str) -> String {
    let bare = |w: &str| w.trim_matches(|c: char| c.is_whitespace() || matches!(c, ',' | '.')).to_lowercase();
    let of: Vec<String> = address.split_whitespace().map(bare).filter(|w| !w.is_empty()).collect();
    let words: Vec<&str> = text.split_inclusive(char::is_whitespace).collect();
    let mut out = String::new();
    let mut n = 0;
    while n < words.len() {
        let same = |i: usize| of[i..].iter().zip(&words[n..]).take_while(|(a, b)| **a == bare(b)).count();
        let most = (0..of.len()).map(same).max().unwrap_or(0);
        if most >= 2 && words[n..n + most].iter().any(|w| w.chars().any(|c| digit(c).is_some())) {
            out.push_str("[address] ");
            n += most;
        } else {
            out.push_str(words[n]);
            n += 1;
        }
    }
    out
}

/// `known`: what is on file about the person, such as the name and the address.
pub fn hide(text: &str, known: &[(&str, &str)]) -> String {
    let mut t = text.to_string();
    for (what, v) in known {
        if v.chars().count() >= 2 {
            t = t.replace(v, &format!("[{what}]"));
        }
        if *what == "address" {
            t = quoted(&t, v);
        }
        if *what == "phone" && digits(v).len() >= 7 {
            t = t.replace(&digits(v), "[phone]");
        }
    }
    let t = east_streets(&phones(&emails(&t)));
    latin_streets(&streets(&t)).trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_people_and_keeps_the_question() {
        let t = "한지우입니다. 010-0000-1204 로 전화 주세요. jiwoo.han@example.com, 월드컵로 12 101동 1203호로 보내 주세요. 주문번호 2026122610071 언제 와요?";
        let h = hide(t, &[("name", "한지우")]);
        assert_eq!(h, "[name]입니다. [phone] 로 전화 주세요. [email], [address] 보내 주세요. 주문번호 2026122610071 언제 와요?");
        assert_eq!(hide("Call +82 10 0000 1204.", &[]), "Call [phone].");
        for t in [
            "3개 14,200원, 500ml",
            "택배로 2개 보내 주세요",
            "24호로 바꿔 주세요",
            "주문번호 20261226-0000123",
            "26.12.2026 10:41 에 주문",
            "무게 0.123456789",
            "운동 2번 했어요",
            "I ordered 2 Blue Shirts last week, order 1001",
            "2個注文しました",
            "订单 2026122610071 还没到",
        ] {
            assert_eq!(hide(t, &[]), t);
        }
    }

    #[test]
    fn finds_phones_next_to_other_numbers() {
        for (t, want) in [
            ("2 010-0000-1204", "2 [phone]"),
            ("주문 20261226-0000123 010-0000-1204", "주문 20261226-0000123 [phone]"),
            ("2026-12-26 010 0000 1204 10시", "2026-12-26 [phone] 10시"),
            ("０１０－００００－１２０４", "[phone]"),
            ("(02) 000-1204", "([phone]"),
            ("0507-0000-1204입니다", "[phone]입니다"),
            ("82-10-0000-1204", "[phone]"),
            ("555-000-1204", "[phone]"),
            ("13800001204", "[phone]"),
            ("06 00 00 12 04", "[phone]"),
            ("+1 (555) 000-1204", "[phone]"),
            ("090-0000-1204に電話", "[phone]に電話"),
        ] {
            assert_eq!(hide(t, &[]), want, "{t}");
        }
        assert_eq!(hide("전화는 5550001204", &[("phone", "555-000-1204")]), "전화는 [phone]");
    }

    #[test]
    fn finds_addresses_of_many_countries() {
        for (t, want) in [
            ("마포구 서교동 123-4 3층 으로", "마포구 [address] 으로"),
            ("월드컵로12 101동 1203호", "[address]"),
            ("테헤란로 12길 34 로", "[address] 로"),
            ("to 123 Main Street, Apt 4B please", "to [address] please"),
            ("au 12 rue de la Paix merci", "au [address] merci"),
            ("Calle Mayor 12 por favor", "[address] por favor"),
            ("渋谷区神南1-2-3です", "渋谷区神南[address]です"),
            ("西湖路123号5栋402室", "西湖路[address]"),
        ] {
            assert_eq!(hide(t, &[]), want, "{t}");
        }
        let on_file = [("address", "12 Elm Grove, Springfield")];
        assert_eq!(hide("Is 12 Elm Grove right?", &on_file), "Is [address] right?");
    }
}
