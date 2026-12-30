//! Finds quantities and days in a line people wrote. The same rules read a line without the model and check what the model read.
use crate::clock;
use crate::num::{self, QTY, half};
use chrono::{Datelike, NaiveDate};

const COUNT: &[&str] = &[
    "개", "점", "個", "个", "箇", "点", "件", "コ", "つ", "ea", "each", "pc", "pcs", "piece", "pieces", "unit", "units", "u", "ud", "uds", "un", "und", "unidad", "unidades", "unidade", "unite", "unites",
    "unité", "unités", "pieza", "piezas", "pza", "pzas", "pz", "pièce", "pièces", "pce", "pces", "peça", "peças",
];
const PACK: &[&str] = &[
    "박스", "상자", "묶음", "세트", "팩", "다스", "箱", "ケース", "セット", "ダース", "パック", "盒", "套", "包", "打", "box", "boxes", "case", "cases", "carton", "cartons", "ctn", "pack", "packs", "set",
    "sets", "dozen", "doz", "caja", "cajas", "paquete", "paquetes", "docena", "docenas", "juego", "juegos", "boîte", "boîtes", "boite", "boites", "paquet", "paquets", "lot", "lots", "douzaine", "douzaines",
    "caixa", "caixas", "cx", "pacote", "pacotes", "dúzia", "dúzias", "bundle", "bundles",
];
/// Units that are as often part of a name ("wipes, 100 sheets") as a count.
const OTHER: &[&str] = &[
    "매", "장", "롤", "병", "봉지", "봉", "켤레", "캔", "권", "자루", "통", "포", "벌", "대", "枚", "本", "袋", "双", "瓶", "张", "卷", "巻", "台", "足", "冊", "册", "缶", "罐", "kg", "roll", "rolls", "bottle",
    "bottles", "sheet", "sheets", "bag", "bags", "pair", "pairs", "can", "cans", "rollo", "rollos", "botella", "botellas", "par", "pares", "bolsa", "bolsas", "rouleau", "rouleaux", "bouteille", "bouteilles", "paire",
    "paires", "sac", "sacs", "rolo", "rolos", "garrafa", "garrafas", "saco", "sacos",
];
const SIZE: &[&str] = &["ml", "l", "cl", "g", "mg", "cm", "mm", "m", "oz", "lb", "cc", "inch", "in", "%", "리터", "그램", "인치", "호"];
const MONEY: &[&str] = &["원", "₩", "$", "€", "£", "¥", "円", "元", "won", "krw", "usd", "eur", "jpy", "cny", "brl", "mxn", "euro", "euros", "yen", "dollars"];
const MONEY_BEFORE: &[char] = &['₩', '$', '€', '£', '¥'];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Count,
    Times,
    Other,
    Pack,
    Loose,
    Size,
    Money,
}

#[derive(Debug)]
struct Number {
    kind: Kind,
    /// None: more digits than a quantity has.
    value: Option<i64>,
}

/// Letters as they are compared: wide ones plain, capitals small. One for one, so places stay the same.
pub fn plain(text: &str) -> Vec<char> {
    let low = |c: char| {
        let mut l = c.to_lowercase();
        match (l.next(), l.next()) {
            (Some(x), None) => x,
            _ => c,
        }
    };
    text.chars().map(|c| if c == '￥' { '¥' } else { low(half(c)) }).collect()
}

/// The unit that `rest` starts with: a whole word in letters, the longest beginning in other scripts.
fn unit(rest: &[char]) -> Option<Kind> {
    let rest: String = rest.iter().take(20).collect();
    let rest = rest.strip_prefix(' ').unwrap_or(&rest);
    let word: String = rest.chars().take_while(|c| c.is_alphabetic() && (*c as u32) < 0x250).collect();
    let sets = [(MONEY, Kind::Money), (COUNT, Kind::Count), (PACK, Kind::Pack), (OTHER, Kind::Other), (SIZE, Kind::Size)];
    if !word.is_empty() {
        return sets.iter().find(|(s, _)| s.contains(&word.as_str())).map(|(_, k)| *k);
    }
    let long = |s: &[&str]| s.iter().filter(|u| rest.starts_with(**u)).map(|u| u.len()).max();
    sets.iter().filter_map(|(s, k)| Some((long(s)?, *k))).reduce(|a, b| if b.0 > a.0 { b } else { a }).map(|(_, k)| k)
}

fn numbers(line: &[char], comma: bool) -> Vec<Number> {
    let mut out = vec![];
    let mut i = 0;
    let at = |i: usize| line.get(i).copied().unwrap_or(' ');
    while i < line.len() {
        if !line[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let from = i;
        while at(i).is_ascii_digit() || (matches!(at(i), '.' | ',') && at(i + 1).is_ascii_digit()) {
            i += 1;
        }
        let before = |n: usize| if from >= n { line[from - n] } else { ' ' };
        let cross = |c: char| matches!(c, 'x' | '×' | '*' | '✕');
        let times = (cross(before(1)) && !before(2).is_alphabetic()) || (before(1) == ' ' && cross(before(2)) && !before(3).is_alphabetic());
        let part_of_word = !times && (before(1).is_ascii_alphabetic() || (before(1) == '-' && before(2).is_alphanumeric()) || (at(i) == '-' && at(i + 1).is_ascii_digit()));
        if part_of_word {
            // A phone number or a code goes on after the dash.
            while at(i).is_ascii_alphanumeric() || at(i) == '-' {
                i += 1;
            }
            continue;
        }
        let digits: String = line[from..i].iter().collect();
        let value = num::typed(&digits, comma).or_else(|| num::typed(&digits, !comma)).and_then(|t| num::parse(&t, QTY)).filter(|n| *n <= num::TOP * 10_000);
        let value = if before(1) == '-' { value.map(|n| -n) } else { value };
        let paid = MONEY_BEFORE.contains(&before(1)) || (before(1) == ' ' && MONEY_BEFORE.contains(&before(2)));
        let after = cross(at(i)) && !at(i + 1).is_alphabetic();
        let kind = if paid { Kind::Money } else { unit(&line[i..]).unwrap_or(if times || after { Kind::Times } else { Kind::Loose }) };
        out.push(Number { kind, value });
    }
    out
}

/// What a line says about the quantity, once the name and the codes of its item are taken out.
pub struct Read {
    pub qty: Option<i64>,
    /// A person should look at it.
    pub check: bool,
}

pub fn quantity(rest: &str, lang: &str) -> Read {
    let all = numbers(&without_days(rest, lang), num::comma_decimal(lang));
    let of = |k: Kind| all.iter().filter(move |n| n.kind == k);
    let found = [Kind::Count, Kind::Times, Kind::Other, Kind::Pack, Kind::Loose, Kind::Size].into_iter().find_map(|k| of(k).next());
    let Some(n) = found else { return Read { qty: None, check: true } };
    let unsure = match n.kind {
        Kind::Count | Kind::Other => of(Kind::Times).next().is_some(),
        Kind::Loose => of(Kind::Loose).count() > 1,
        Kind::Times => false,
        _ => true,
    };
    let qty = n.value.filter(|v| *v > 0);
    Read { qty, check: unsure || qty.is_none() }
}

/// Is this quantity in the line as it is, and not as a number of boxes or a price?
pub fn holds(rest: &str, qty: i64, lang: &str) -> bool {
    let all = numbers(&without_days(rest, lang), num::comma_decimal(lang));
    let several = all.iter().any(|n| n.kind == Kind::Count) && all.iter().any(|n| n.kind == Kind::Times);
    !several && all.iter().any(|n| n.value == Some(qty) && !matches!(n.kind, Kind::Pack | Kind::Money))
}

// ---------- days ----------

/// A day in a line: where it is, and None when there is no such day.
struct Day {
    from: usize,
    to: usize,
    day: Option<NaiveDate>,
    word: bool,
}

const TODAY: &[&str] = &["오늘", "today", "今日", "今天", "hoy", "aujourd'hui", "hoje"];
const YESTERDAY: &[&str] = &["어제", "yesterday", "昨日", "昨天", "きのう", "ayer", "hier", "ontem"];

fn days(line: &[char], lang: &str, today: NaiveDate) -> Vec<Day> {
    let mut out = vec![];
    let at = |i: usize| line.get(i).copied().unwrap_or('\0');
    let digits = |i: usize| (i..).take_while(|n| at(*n).is_ascii_digit()).count();
    let number = |i: usize, n: usize| line[i..i + n].iter().collect::<String>().parse::<u32>().unwrap_or(0);
    let skip = |mut i: usize| {
        while at(i) == ' ' {
            i += 1;
        }
        i
    };
    // A number of one or two digits after one of `marks`, spaces allowed.
    let next = |i: usize, marks: &[char]| {
        let i = skip(i);
        let j = skip(i + 1);
        let n = digits(j);
        (marks.contains(&at(i)) && (1..=2).contains(&n)).then(|| (number(j, n), j + n))
    };
    let day_first = num::comma_decimal(lang);
    let mut i = 0;
    while i < line.len() {
        let n = digits(i);
        if n == 0 {
            i += 1;
            continue;
        }
        let first = number(i, n.min(9));
        let end = |j: usize, mark: &[char]| if mark.contains(&at(skip(j))) { skip(j) + 1 } else { j };
        let mut push = |to: usize, day: Option<NaiveDate>| out.push(Day { from: i, to, day, word: false });
        let apart = i == 0 || !matches!(at(i - 1), '-' | '/' | '.');
        if n == 4
            && let Some((m, j)) = next(i + n, &['-', '/', '.', '년', '年'])
            && let Some((d, k)) = next(j, &['-', '/', '.', '월', '月'])
        {
            let to = end(k, &['일', '日', '号']);
            push(to, NaiveDate::from_ymd_opt(first as i32, m, d));
            i = to;
            continue;
        }
        if n <= 2
            && let Some((d, j)) = next(i + n, &['월', '月'])
        {
            let to = end(j, &['일', '日', '号']);
            push(to, latest(first, d, today));
            i = to;
            continue;
        }
        if n <= 2
            && apart
            && at(i + n) == '/'
            && let Some((b, j)) = next(i + n, &['/'])
        {
            let (m, d) = if (day_first && b <= 12) || first > 12 { (b, first) } else { (first, b) };
            let year = digits(j + 1);
            if at(j) == '/' && year == 4 {
                push(j + 5, NaiveDate::from_ymd_opt(number(j + 1, 4) as i32, m, d));
                i = j + 5;
                continue;
            }
            if at(j) != '/' && (1..=12).contains(&m) && (1..=31).contains(&d) {
                push(j, latest(m, d, today));
                i = j;
                continue;
            }
        }
        i += n;
    }
    for (words, back) in [(TODAY, 0), (YESTERDAY, 1)] {
        for w in words {
            let w: Vec<char> = w.chars().collect();
            for i in 0..line.len().saturating_sub(w.len() - 1) {
                let latin = |c: char| c.is_alphabetic() && (c as u32) < 0x250;
                let whole = !latin(w[0]) || ((i == 0 || !latin(line[i - 1])) && !latin(at(i + w.len())));
                if whole && line[i..].starts_with(&w) {
                    out.push(Day { from: i, to: i + w.len(), day: Some(clock::before(today, back)), word: true });
                }
            }
        }
    }
    out
}

/// A day without a year is the last one that was: 12/28 read in January is last year's.
fn latest(month: u32, day: u32, today: NaiveDate) -> Option<NaiveDate> {
    let this = NaiveDate::from_ymd_opt(today.year(), month, day);
    match this {
        Some(d) if d <= today => Some(d),
        _ => NaiveDate::from_ymd_opt(today.year() - 1, month, day),
    }
}

fn without_days(text: &str, lang: &str) -> Vec<char> {
    let mut line = plain(text);
    for d in days(&line, lang, clock::day(clock::now())) {
        line[d.from..d.to].fill(' ');
    }
    line
}

/// Hour and minute in what follows a day. "3시" alone does not say morning or afternoon, so it counts as nothing.
fn time_in(line: &[char]) -> Option<(u32, u32)> {
    let text: String = line.iter().collect();
    let has = |words: &[&str]| words.iter().any(|w| text.contains(w));
    let at = |i: usize| line.get(i).copied().unwrap_or(' ');
    let from = line.iter().position(char::is_ascii_digit)?;
    let len = (from..).take_while(|n| at(*n).is_ascii_digit()).count();
    let num = |a: usize, b: usize| line[a..b].iter().collect::<String>().parse::<u32>().ok();
    let hour = num(from, from + len.min(4)).filter(|h| *h < 24)?;
    let i = from + len;
    let colon = at(i) == ':' && at(i + 1).is_ascii_digit() && at(i + 2).is_ascii_digit();
    let sign = matches!(at(i), '시' | '時' | '时' | '点' | 'h');
    let minute = if colon {
        num(i + 1, i + 3)?
    } else if sign {
        let j = (i + 1..line.len()).find(|n| at(*n) != ' ').unwrap_or(line.len());
        let n = (j..).take_while(|n| at(*n).is_ascii_digit()).count();
        if (1..=2).contains(&n) { num(j, j + n)? } else { 0 }
    } else {
        0
    };
    let half_past = sign && text.contains('반');
    let minute = if half_past { 30 } else { minute };
    let tail: String = line[from + len..].iter().take(6).collect::<String>().replace([' ', '.'], "");
    let (am, pm) = (has(&["오전", "午前", "上午"]) || tail.contains("am"), has(&["오후", "午後", "下午"]) || tail.contains("pm"));
    if minute > 59 || !(colon || sign || am || pm) {
        return None;
    }
    match hour {
        _ if am => Some((if hour == 12 { 0 } else { hour }, minute)),
        1..=11 if pm => Some((hour + 12, minute)),
        _ if pm || colon || hour > 12 || at(from + len) == 'h' => Some((hour, minute)),
        _ => None,
    }
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum When {
    /// No day is written.
    Nothing,
    /// One that does not exist or has not come yet.
    Bad,
    At(i64),
}

/// The moment a day stands for: noon, or now when the day is today.
pub fn moment_of(day: NaiveDate, time: Option<(u32, u32)>, now: i64) -> When {
    let today = clock::day(now);
    let at = match time {
        Some((h, m)) => clock::at(day, h, m),
        None if day == today => now,
        None => clock::at(day, 12, 0),
    };
    if day.year() < 1970 || at > now { When::Bad } else { When::At(at) }
}

/// The first day in the lines. One written in numbers wins over "today" and "yesterday".
pub fn when(lines: &[&str], lang: &str, now: i64) -> When {
    let today = clock::day(now);
    let (mut bad, mut word) = (false, When::Nothing);
    for l in lines {
        let line = plain(l);
        for d in days(&line, lang, today) {
            let rest = &line[d.to..];
            let at = d.day.map_or(When::Bad, |day| moment_of(day, time_in(rest), now));
            match at {
                When::At(_) if !d.word => return at,
                When::At(_) if word == When::Nothing => word = at,
                When::Bad => bad = true,
                _ => {}
            }
        }
    }
    if word != When::Nothing {
        word
    } else if bad {
        When::Bad
    } else {
        When::Nothing
    }
}

/// Is there anything but a day in the line?
pub fn only_day(line: &str, lang: &str) -> bool {
    let line = plain(line);
    let found = days(&line, lang, clock::day(clock::now()));
    !found.is_empty() && numbers(&without_days(&line.iter().collect::<String>(), lang), num::comma_decimal(lang)).iter().all(|n| n.kind != Kind::Count && n.kind != Kind::Pack)
}
