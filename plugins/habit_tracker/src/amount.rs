//! Numbers, amounts with units and times of day, in the seven languages. A text comes as `words::plain` makes it.
use crate::model::{AMOUNT_MAX, Set, UNIT_MAX, clip};
use crate::words::{joins, longest, plain, skip_spaces, starts, word_at};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Times,
    Cups,
    Pages,
    /// Minutes.
    Time,
    /// Meters.
    Length,
    /// Milliliters.
    Volume,
    /// The own word of a habit.
    Custom,
    /// A unit that no habit has.
    Other,
}

const UNITS: [(Kind, f64, &[&str]); 11] = [
    (Kind::Times, 1.0, &["회", "번", "개", "回", "個", "コ", "次", "遍", "个", "time", "times", "rep", "reps", "vez", "veces", "vezes", "fois"]),
    (Kind::Cups, 1.0, &["잔", "컵", "杯", "カップ", "cup", "cups", "glass", "glasses", "mug", "mugs", "vaso", "vasos", "taza", "tazas", "verre", "verres", "tasse", "tasses", "copo", "copos", "xícara", "xícaras"]),
    (Kind::Pages, 1.0, &["쪽", "페이지", "页", "頁", "ページ", "p", "pp", "pg", "pgs", "page", "pages", "página", "páginas", "pagina", "paginas"]),
    (Kind::Time, 60.0, &["시간", "時間", "小时", "小時", "个小时", "個小時", "个钟头", "h", "hr", "hrs", "hour", "hours", "hora", "horas", "heure", "heures"]),
    (Kind::Time, 15.0, &["刻钟"]),
    (Kind::Time, 1.0, &["분", "分", "分間", "分钟", "分鐘", "min", "mins", "minute", "minutes", "minuto", "minutos"]),
    (Kind::Length, 1000.0, &["km", "킬로미터", "킬로", "키로", "公里", "千米", "キロ", "キロメートル", "k", "kilometer", "kilometers", "kilometre", "kilometres", "kilómetro", "kilómetros", "kilomètre", "kilomètres", "quilômetro", "quilômetros"]),
    (Kind::Length, 1.0, &["m", "미터", "米", "メートル", "meter", "meters", "metre", "metres", "metro", "metros", "mètre", "mètres"]),
    (Kind::Volume, 1000.0, &["l", "리터", "升", "リットル", "liter", "liters", "litre", "litres", "litro", "litros"]),
    (Kind::Volume, 1.0, &["ml", "cc", "밀리리터", "밀리", "毫升", "ミリリットル", "ミリ", "milliliter", "milliliters", "millilitre", "millilitres", "mililitro", "mililitros"]),
    (Kind::Other, 1.0, &[
        "병", "캔", "통", "권", "장", "챕터", "세트", "보", "걸음", "층", "곡", "킬로그램", "칼로리", "초", "일", "주", "瓶", "罐", "本", "冊", "章", "组", "步", "歩", "秒", "日", "天", "セット", "kg", "kcal", "%",
        "bottle", "bottles", "cans", "chapter", "chapters", "book", "books", "set", "sets", "step", "steps", "mile", "miles", "oz", "sec", "seconds", "day", "days", "week", "weeks",
        "botella", "botellas", "capítulo", "capítulos", "libros", "serie", "series", "pasos", "días", "semanas", "bouteille", "bouteilles", "chapitre", "chapitres", "livres", "séries", "jours", "semaines", "garrafa", "garrafas", "livros", "passos", "dias",
    ]),
];
/// Words that only begin like a unit.
const NOT_UNITS: [&str; 14] = ["번째", "회차", "분리", "분위기", "분할", "분석", "시간대", "시간표", "개월", "回目", "個月", "个月", "个人", "分の"];

struct Unit {
    kind: Kind,
    size: f64,
    len: usize,
}

/// The longest unit at `at`. A Latin one ends where its word ends, but digits may follow: `1h30`.
fn unit_at(text: &[char], at: usize, own: &[String]) -> Option<Unit> {
    if NOT_UNITS.iter().any(|w| starts(text, at, w)) {
        return None;
    }
    let fits = |word: &str| {
        let n = word.chars().count();
        let ends = |end: usize| !(joins(text[end - 1]) && text.get(end).is_some_and(|c| joins(*c) && !c.is_ascii_digit()));
        (n > 0 && starts(text, at, word)).then_some(n).and_then(|n| if ends(at + n) { Some(n) } else { (text.get(at + n) == Some(&'s') && ends(at + n + 1)).then_some(n + 1) })
    };
    if let Some(len) = own.iter().filter_map(|w| fits(w)).max() {
        return Some(Unit { kind: Kind::Custom, size: 1.0, len });
    }
    let all = UNITS.iter().flat_map(|(kind, size, words)| words.iter().map(move |w| (*kind, *size, *w)));
    all.filter_map(|(kind, size, w)| Some(Unit { kind, size, len: fits(w).filter(|n| *n == w.chars().count())? })).max_by_key(|u| u.len)
}

pub fn has_unit(text: &[char], at: usize) -> bool {
    unit_at(text, skip_spaces(text, at), &[]).is_some()
}

pub struct Number {
    /// None: about so many, or below zero.
    pub value: Option<f64>,
    pub end: usize,
    pub digits: bool,
    /// "A" and "un" count only with a unit that a habit can have.
    article: bool,
}

const EN: [(f64, &[&str]); 33] = [
    (0.25, &["quarter of an", "a quarter of an"]), (0.5, &["half", "half a", "half an", "a half"]), (0.75, &["three quarters of an"]), (1.0, &["one"]), (2.0, &["two", "a couple of", "a couple", "couple of"]), (3.0, &["three"]), (4.0, &["four"]),
    (5.0, &["five"]), (6.0, &["six"]), (7.0, &["seven"]), (8.0, &["eight"]), (9.0, &["nine"]), (10.0, &["ten"]), (11.0, &["eleven"]), (12.0, &["twelve", "a dozen"]), (13.0, &["thirteen"]), (14.0, &["fourteen"]), (15.0, &["fifteen"]), (16.0, &["sixteen"]),
    (17.0, &["seventeen"]), (18.0, &["eighteen"]), (19.0, &["nineteen"]), (20.0, &["twenty"]), (30.0, &["thirty"]), (40.0, &["forty"]), (50.0, &["fifty"]), (60.0, &["sixty"]), (70.0, &["seventy"]), (80.0, &["eighty"]), (90.0, &["ninety"]),
    (100.0, &["hundred", "a hundred"]), (f64::NAN, &["a few", "few", "several", "some"]), (1000.0, &["thousand", "a thousand"]),
];
const ES: [(f64, &[&str]); 41] = [
    (0.25, &["un cuarto de"]), (0.5, &["medio", "media"]), (0.75, &["tres cuartos de"]), (1.0, &["uno"]), (2.0, &["dos", "un par de"]), (3.0, &["tres"]), (4.0, &["cuatro"]), (5.0, &["cinco"]), (6.0, &["seis"]), (7.0, &["siete"]), (8.0, &["ocho"]),
    (9.0, &["nueve"]), (10.0, &["diez"]), (11.0, &["once"]), (12.0, &["doce", "una docena de"]), (13.0, &["trece"]), (14.0, &["catorce"]), (15.0, &["quince"]), (16.0, &["dieciséis"]), (17.0, &["diecisiete"]), (18.0, &["dieciocho"]), (19.0, &["diecinueve"]),
    (20.0, &["veinte"]), (21.0, &["veintiuno", "veintiún", "veintiuna"]), (22.0, &["veintidós"]), (23.0, &["veintitrés"]), (24.0, &["veinticuatro"]), (25.0, &["veinticinco"]), (26.0, &["veintiséis"]), (27.0, &["veintisiete"]), (28.0, &["veintiocho"]),
    (29.0, &["veintinueve"]), (30.0, &["treinta"]), (40.0, &["cuarenta"]), (50.0, &["cincuenta"]), (60.0, &["sesenta"]), (70.0, &["setenta"]), (80.0, &["ochenta"]), (90.0, &["noventa"]), (100.0, &["cien", "ciento"]), (f64::NAN, &["unos", "unas", "varios", "varias", "algunos", "algunas"]),
];
const FR: [(f64, &[&str]); 30] = [
    (0.25, &["un quart d'", "quart d'"]), (0.5, &["demi", "demie", "un demi", "une demi"]), (0.75, &["trois quarts d'"]), (2.0, &["deux"]), (3.0, &["trois"]), (4.0, &["quatre"]), (5.0, &["cinq"]), (6.0, &["six"]), (7.0, &["sept"]), (8.0, &["huit"]), (9.0, &["neuf"]),
    (10.0, &["dix"]), (11.0, &["onze"]), (12.0, &["douze", "une douzaine de"]), (13.0, &["treize"]), (14.0, &["quatorze"]), (15.0, &["quinze"]), (16.0, &["seize"]), (17.0, &["dix-sept"]), (18.0, &["dix-huit"]), (19.0, &["dix-neuf"]), (20.0, &["vingt"]), (30.0, &["trente"]),
    (40.0, &["quarante"]), (50.0, &["cinquante"]), (60.0, &["soixante"]), (70.0, &["septante"]), (80.0, &["quatre-vingt", "quatre-vingts"]), (100.0, &["cent"]), (f64::NAN, &["quelques", "plusieurs"]),
];
const PT: [(f64, &[&str]); 31] = [
    (0.25, &["um quarto de"]), (0.5, &["meio", "meia"]), (0.75, &["três quartos de"]), (2.0, &["dois", "duas", "um par de"]), (3.0, &["três"]), (4.0, &["quatro"]), (5.0, &["cinco"]), (6.0, &["seis"]), (7.0, &["sete"]), (8.0, &["oito"]), (9.0, &["nove"]), (10.0, &["dez"]),
    (11.0, &["onze"]), (12.0, &["doze", "uma dúzia de"]), (13.0, &["treze"]), (14.0, &["quatorze", "catorze"]), (15.0, &["quinze"]), (16.0, &["dezesseis"]), (17.0, &["dezessete"]), (18.0, &["dezoito"]), (19.0, &["dezenove"]), (20.0, &["vinte"]), (30.0, &["trinta"]),
    (40.0, &["quarenta"]), (50.0, &["cinquenta"]), (60.0, &["sessenta"]), (70.0, &["setenta"]), (80.0, &["oitenta"]), (90.0, &["noventa"]), (100.0, &["cem", "cento"]), (f64::NAN, &["uns", "umas", "alguns", "algumas", "vários", "várias"]),
];
const ARTICLES: [&str; 6] = ["a", "an", "un", "una", "une", "um"];
/// "And a half" behind a number or a unit.
const HALVES: [&str; 8] = ["and a half", "and one half", "y media", "y medio", "et demie", "et demi", "e meia", "e meio"];

fn latin(text: &[char], at: usize, lang: &str) -> Option<Number> {
    let words: &[(f64, &[&str])] = match lang {
        "es" => &ES,
        "fr" => &FR,
        "pt-BR" => &PT,
        _ => &EN,
    };
    let article = longest(text, at, &[(1.0, &ARTICLES), (1.0, &["uma"])]);
    let Some((first, n)) = longest(text, at, words) else {
        let (value, n) = article?;
        return Some(Number { value: Some(value), end: at + n, digits: false, article: true });
    };
    let (mut sum, mut end) = (first, at + n);
    loop {
        let gap = text.get(end).filter(|c| **c == '-').map_or_else(|| skip_spaces(text, end), |_| end + 1);
        let and = longest(text, gap, &[((), &["and", "y", "e", "et"])]).map_or(gap, |(_, n)| skip_spaces(text, gap + n));
        if gap == end {
            break;
        }
        let Some((w, n)) = longest(text, and, words).filter(|(w, _)| *w >= 1.0) else { break };
        let twenties = lang == "fr" && matches!(sum as i64 % 100, 60 | 80) && (10.0..20.0).contains(&w);
        if and == gap && matches!(w as i64, 100 | 1000) && (1.0..w).contains(&sum) {
            sum *= w;
        } else if sum >= 20.0 && ((sum % 100.0 == 0.0 && w < 100.0) || (sum % 100.0 >= 20.0 && sum % 10.0 == 0.0 && w < 10.0) || twenties) {
            sum += w;
        } else {
            break;
        }
        end = and + n;
    }
    Some(Number { value: Some(sum).filter(|n| !n.is_nan()), end, digits: false, article: false })
}

const KO_ONES: [(f64, &[&str]); 10] = [
    (1.0, &["한", "하나"]), (2.0, &["두", "둘"]), (3.0, &["세", "셋", "석"]), (4.0, &["네", "넷", "넉"]), (5.0, &["다섯", "닷"]), (6.0, &["여섯", "엿"]), (7.0, &["일곱"]), (8.0, &["여덟"]), (9.0, &["아홉"]), (0.5, &["반"]),
];
const KO_TENS: [(f64, &[&str]); 9] =
    [(10.0, &["열"]), (20.0, &["스물", "스무"]), (30.0, &["서른"]), (40.0, &["마흔"]), (50.0, &["쉰"]), (60.0, &["예순"]), (70.0, &["일흔"]), (80.0, &["여든"]), (90.0, &["아흔"])];
const KO_ABOUT: [&str; 12] = ["한두", "두세", "두 세", "서너", "세네", "너댓", "네댓", "네다섯", "대여섯", "예닐곱", "몇", "여러"];

fn hangul(c: char) -> bool {
    ('가'..='힣').contains(&c)
}

fn korean(text: &[char], at: usize) -> Option<Number> {
    if at > 0 && hangul(text[at - 1]) {
        return None;
    }
    let number = |value: Option<f64>, end: usize| Some(Number { value, end, digits: false, article: false });
    if let Some((_, n)) = longest(text, at, &[((), &KO_ABOUT)]) {
        return number(None, at + n);
    }
    let tens = longest(text, at, &KO_TENS);
    let from = at + tens.map_or(0, |x| x.1);
    let ones = longest(text, from, &KO_ONES).filter(|(v, _)| tens.is_none() || *v >= 1.0);
    if tens.is_some() || ones.is_some() {
        return number(Some(tens.map_or(0.0, |x| x.0) + ones.map_or(0.0, |x| x.0)), from + ones.map_or(0, |x| x.1));
    }
    let (value, end) = places(text, at, |c| "영일이삼사오육칠팔구".chars().position(|x| x == c).map(|n| n as f64), |c| "십백천만".chars().position(|x| x == c))?;
    // A single one also begins other words: 이번, 사회, 구분.
    let single = end == at + 1 && value < 10.0;
    (!single || (value > 2.0 && text.get(end).is_some_and(|c| c.is_whitespace()))).then_some(())?;
    number(value.is_finite().then_some(value), end)
}

/// Digits with the marks for 10, 100, 1000 and 10,000 behind them. Two digits side by side mean "about".
fn places(text: &[char], at: usize, digit: impl Fn(char) -> Option<f64>, place: impl Fn(char) -> Option<usize>) -> Option<(f64, usize)> {
    let (mut all, mut section, mut last, mut to) = (0.0, 0.0, None, at);
    while let Some(c) = text.get(to) {
        if let Some(n) = digit(*c) {
            last = Some(if last.is_some() { f64::NAN } else { n });
        } else if let Some(p) = place(*c) {
            let n = last.take();
            if p == 3 {
                all = (section + n.unwrap_or(if section == 0.0 { 1.0 } else { 0.0 })) * 10_000.0;
                section = 0.0;
            } else {
                section += n.unwrap_or(1.0) * 10f64.powi(p as i32 + 1);
            }
        } else {
            break;
        }
        to += 1;
    }
    (to > at).then_some((all + section + last.unwrap_or(0.0), to))
}

fn han(text: &[char], at: usize) -> Option<Number> {
    if at > 0 && text[at - 1] == '第' {
        return None;
    }
    let number = |value: Option<f64>, end: usize| Some(Number { value, end, digits: false, article: false });
    match text.get(at)? {
        '半' => return number(Some(0.5), at + 1),
        '几' | '幾' | '数' | '何' => return number(None, at + 1),
        _ => {}
    }
    let digit = |c: char| if "两兩".contains(c) { Some(2.0) } else { "〇一二三四五六七八九".chars().position(|x| x == c).map(|n| n as f64) };
    let (value, end) = places(text, at, digit, |c| "十百千万".chars().position(|x| x == c))?;
    // "Enough" and "very", not ten minutes.
    let enough = starts(text, at, "十分") && !text.get(at + 2).is_some_and(|c| "钟鐘間".contains(*c));
    if enough { None } else { number(value.is_finite().then_some(value), end) }
}

fn run(text: &[char], at: usize) -> usize {
    text.get(at..).map_or(0, |t| t.iter().take_while(|c| c.is_ascii_digit()).count())
}

fn parse(letters: &[char]) -> Option<f64> {
    letters.iter().collect::<String>().parse().ok()
}

/// `2`, `1.5`, `1,5`, `1,200`, `1/2`, `1 1/2`, `1½`.
fn digits(text: &[char], at: usize, lang: &str) -> Option<Number> {
    let small = |i: usize| match text.get(i) {
        Some('½') => Some((0.5, i + 1)),
        Some('¼') => Some((0.25, i + 1)),
        Some('¾') => Some((0.75, i + 1)),
        _ => {
            let (n, slash) = (run(text, i), i + run(text, i));
            let m = run(text, slash + 1);
            let (a, b) = (parse(&text[i..slash])?, parse(text.get(slash + 1..slash + 1 + m)?)?);
            (n == 1 && text.get(slash) == Some(&'/') && a > 0.0 && a < b && b <= 10.0).then_some((a / b, slash + 1 + m))
        }
    };
    let number = |value: f64, end: usize| Some(Number { value: Some(value), end, digits: true, article: false });
    if let Some((value, end)) = small(at) {
        return number(value, end);
    }
    let n = run(text, at);
    if n == 0 || n > 9 || at > 0 && text[at - 1] == '第' {
        return None;
    }
    let (mut whole, mut end) = (text[at..at + n].to_vec(), at + n);
    let dots = matches!(lang, "es" | "fr" | "pt-BR");
    while let Some(c) = text.get(end)
        && (*c == ',' || (dots && *c == '.') || (lang == "fr" && c.is_whitespace()))
        && run(text, end + 1) == 3
        && n <= 3
        && text[at] != '0'
    {
        whole.extend(&text[end + 1..end + 4]);
        end += 4;
    }
    let decimals = run(text, end + 1);
    if matches!(text.get(end), Some('.' | ',')) && decimals > 0 && (text[end] == '.' || decimals < 3) {
        whole.push('.');
        whole.extend(&text[end + 1..end + 1 + decimals]);
        end += 1 + decimals;
    }
    let value = parse(&whole)?;
    match small(skip_spaces(text, end)).filter(|_| text.get(end).is_some_and(|c| c.is_whitespace() || "½¼¾".contains(*c))) {
        Some((more, end)) => number(value + more, end),
        None => number(value, end),
    }
}

/// The number that starts at `at`, in digits or in words.
pub fn number(text: &[char], at: usize, lang: &str) -> Option<Number> {
    let before = at.checked_sub(1).map(|i| text[i]);
    let c = *text.get(at)?;
    if c.is_ascii_digit() || "½¼¾".contains(c) {
        let inside = |c: char| joins(c) || (".,:/".contains(c) && at >= 2 && text[at - 2].is_ascii_digit());
        return if before.is_some_and(inside) { None } else { digits(text, at, lang) };
    }
    if hangul(c) {
        return korean(text, at);
    }
    if joins(c) {
        return if before.is_some_and(joins) { None } else { latin(text, at, lang) };
    }
    han(text, at)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Measure {
    pub at: usize,
    pub end: usize,
    /// None: a number without a unit.
    pub kind: Option<Kind>,
    /// In minutes, meters, milliliters or as counted. None: it is said but not read.
    pub value: Option<f64>,
    /// The unit as it is written.
    pub word: String,
    /// From one time of day to another.
    pub span: bool,
}

/// How many letters "and a half" takes, spaces before it included.
fn half(text: &[char], at: usize) -> Option<usize> {
    let from = skip_spaces(text, at);
    if let Some((_, n)) = longest(text, from, &[((), &HALVES)]) {
        // "30 minutos y media hora" adds half an hour, not half a minute.
        return (!has_unit(text, from + n)).then_some(from + n - at);
    }
    const AFTER: [&str; 13] = ["부터", "동안", "정도", "쯤", "가량", "을", "은", "만", "씩", "이나", "이상", "넘", "까지"];
    let next = text.get(from + 1);
    let whole = match text.get(from)? {
        '반' => next.is_none_or(|c| !c.is_alphanumeric()) || AFTER.iter().any(|w| starts(text, from + 1, w)) || starts(text, from + 1, "에"),
        '半' => next.is_none_or(|c| !"导導径徑分角年月天".contains(*c)),
        _ => false,
    };
    whole.then_some(from + 1 - at)
}

fn measure(text: &[char], at: usize, lang: &str, own: &[String]) -> Option<Measure> {
    if let Some(n) = word_at(text, at, "twice").filter(|_| lang == "en") {
        return Some(Measure { at, end: at + n, kind: Some(Kind::Times), value: Some(2.0), word: "twice".into(), span: false });
    }
    let mut number = number(text, at, lang)?;
    let below_zero = number.digits && at > 0 && "-−".contains(text[at - 1]) && !(at > 1 && text[at - 2].is_alphanumeric());
    // "2~3잔" says no one number.
    let dash = skip_spaces(text, number.end);
    let link = text.get(dash).filter(|c| "-~～〜–—".contains(**c)).map(|_| 1).or_else(|| longest(text, dash, &[((), &["to", "a", "à"])]).map(|x| x.1));
    if let Some(link) = link.filter(|_| number.digits) {
        let next = skip_spaces(text, dash + link);
        if let Some(second) = digits(text, next, lang) {
            let unit = skip_spaces(text, second.end);
            let found = unit_at(text, unit, own);
            let (end, kind) = found.map_or((second.end, None), |u| (unit + u.len, Some(u.kind)));
            return Some(Measure { at, end, kind, value: None, word: text[unit.min(end)..end].iter().collect(), span: false });
        }
    }
    let mut to = number.end;
    for (word, more) in [("个半", 1), ("個半", 1)] {
        if starts(text, to, word) {
            // `一个半小时` keeps 半 in front of the unit.
            number.value = number.value.map(|n| n + 0.5);
            to += more + 1;
        }
    }
    if to == number.end
        && let Some(n) = longest(text, skip_spaces(text, to), &[((), &HALVES)]).map(|(_, n)| skip_spaces(text, to) + n).filter(|end| has_unit(text, *end))
    {
        number.value = number.value.map(|n| n + 0.5);
        to = n;
    }
    let mut from = if text.get(to) == Some(&'-') { to + 1 } else { skip_spaces(text, to) };
    if let Some((_, n)) = longest(text, from, &[((), &["more", "full", "big", "large", "small", "más", "mais", "grandes", "grands"])]) {
        from = skip_spaces(text, from + n);
    }
    if number.digits
        && let Some(times) = text.get(from).and_then(|c| [('천', 1000.0), ('만', 10_000.0), ('千', 1000.0), ('万', 10_000.0)].iter().find(|x| x.0 == *c))
        && unit_at(text, skip_spaces(text, from + 1), own).is_some()
    {
        number.value = number.value.map(|n| n * times.1);
        from = skip_spaces(text, from + 1);
    }
    let sign = |value: Option<f64>| value.filter(|_| !below_zero);
    let Some(unit) = unit_at(text, from, own).filter(|u| !(number.article && u.kind == Kind::Other)) else {
        const ENDINGS: [&str; 12] = ["을", "를", "은", "는", "이", "정도", "쯤", "했", "만", "씩", "ぐ", "く"];
        let beside = text.get(number.end).filter(|c| c.is_alphabetic() && !joins(**c) && !ENDINGS.iter().any(|w| starts(text, number.end, w)));
        let kind = beside.map(|_| Kind::Other);
        let word = beside.map(|c| own_word(&text[number.end..], *c)).unwrap_or_default();
        return number.digits.then(|| Measure { at, end: number.end + word.chars().count(), kind, value: sign(number.value), word, span: false });
    };
    let word: String = text[from..from + unit.len].iter().collect();
    let (mut end, mut size) = (from + unit.len, unit.size);
    let mut value = number.value.map(|n| n * size);
    loop {
        if let Some(n) = half(text, end) {
            value = value.map(|v| v + size / 2.0);
            end += n;
            break;
        }
        if !matches!(unit.kind, Kind::Time | Kind::Length | Kind::Volume) || size <= 1.0 {
            break;
        }
        let gap = skip_spaces(text, end);
        let next = longest(text, gap, &[((), &["and", "y", "e", "et"])]).map_or(gap, |(_, n)| skip_spaces(text, gap + n));
        let Some(more) = self::number(text, next, lang).or_else(|| digits(text, next, lang)) else { break };
        let place = skip_spaces(text, more.end);
        let smaller = unit_at(text, place, own).map(|u| if unit.kind == Kind::Time && text[place] == 'm' && u.len == 1 { Unit { kind: Kind::Time, size: 1.0, len: 1 } } else { u });
        match smaller {
            Some(u) if u.kind == unit.kind && u.size < size => {
                value = value.zip(more.value).map(|(v, n)| v + n * u.size);
                (end, size) = (place + u.len, u.size);
            }
            // `1h30`
            None if unit.kind == Kind::Time && size == 60.0 && more.digits && next == end && more.value.is_some_and(|n| n < 60.0) => {
                value = value.zip(more.value).map(|(v, n)| v + n);
                end = more.end;
                break;
            }
            _ => break,
        }
    }
    Some(Measure { at, end, kind: Some(unit.kind), value: sign(value), word, span: false })
}

/// A unit that is not known here. Korean writes it up to its ending, the others are cut after one letter.
fn own_word(text: &[char], first: char) -> String {
    let word: String = text.iter().take_while(|c| hangul(**c)).take(UNIT_MAX).collect();
    let bare = ["을", "를", "은", "는", "도", "씩"].iter().find_map(|e| word.strip_suffix(e)).filter(|w| !w.is_empty()).unwrap_or(&word);
    if hangul(first) { bare.into() } else { first.into() }
}

/// An amount in a unit of `UNITS`, with the own word of a `custom` one. The unit is empty when the text has none.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Told {
    pub amount: Option<i64>,
    pub unit: String,
    pub unit_name: String,
}

/// None: it counts days, not how much was done.
pub fn told(m: &Measure) -> Option<Told> {
    const DAYS: [&str; 15] = ["일", "주", "日", "天", "%", "day", "days", "week", "weeks", "días", "semanas", "jours", "semaines", "dias", "semana"];
    if DAYS.contains(&m.word.as_str()) {
        return None;
    }
    let hours = m.value.is_some_and(|v| (v / 0.6).fract() == 0.0) && unit_id(&m.word).is_some_and(|u| u.0 == "hours");
    let (unit, size) = match m.kind {
        None => ("", 1.0),
        Some(Kind::Times) if unit_id(&m.word).is_some() => ("times", 1.0),
        Some(Kind::Cups) => ("cups", 1.0),
        Some(Kind::Pages) => ("pages", 1.0),
        Some(Kind::Time) if hours => ("hours", 60.0),
        Some(Kind::Time) => ("min", 1.0),
        Some(Kind::Length) => ("km", 1000.0),
        Some(Kind::Volume) => ("ml", 1.0),
        Some(Kind::Times | Kind::Custom | Kind::Other) => ("custom", 1.0),
    };
    let amount = m.value.map(|v| (v / size * 100.0).round()).filter(|v| (1.0..=AMOUNT_MAX as f64).contains(v)).map(|v| v as i64);
    Some(Told { amount, unit: unit.into(), unit_name: if unit == "custom" { clip(&m.word, UNIT_MAX) } else { String::new() } })
}

/// Hundredths of the habit's unit. None: the unit is another one. Some(None): it is not read.
pub fn in_unit(m: &Measure, set: &Set) -> Option<Option<i64>> {
    let kind = m.kind?;
    let of = |size: f64| Some(m.value.map(|v| (v / size * 100.0).round()).filter(|v| (1.0..=AMOUNT_MAX as f64).contains(v)).map(|v| v as i64));
    let minutes = kind == Kind::Time || (kind == Kind::Length && m.word == "m");
    match set.unit.as_str() {
        "times" | "cups" => matches!(kind, Kind::Times | Kind::Cups).then(|| of(1.0)).flatten(),
        "pages" => (kind == Kind::Pages).then(|| of(1.0)).flatten(),
        "min" => minutes.then(|| of(1.0)).flatten(),
        "hours" => minutes.then(|| of(60.0)).flatten(),
        "km" => (kind == Kind::Length).then(|| of(1000.0)).flatten(),
        "ml" => (kind == Kind::Volume).then(|| of(1.0)).flatten(),
        _ => {
            let own = plain(&set.unit_name);
            let named = unit_at(&own, 0, &[]).filter(|u| u.len == own.len() && u.kind != Kind::Other);
            let same = unit_at(&plain(&m.word), 0, &[own.iter().collect()]).is_some_and(|u| u.kind == Kind::Custom);
            if same { of(1.0) } else { named.filter(|u| u.kind == kind).and_then(|u| of(u.size)) }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Half {
    Am,
    Pm,
    Noon,
    Evening,
    Night,
}

const HALF_WORDS: [(Half, &[&str]); 5] = [
    (Half::Am, &["새벽", "아침", "오전", "未明", "明け方", "早朝", "朝", "今朝", "午前", "凌晨", "早上", "今早", "上午", "清晨", "morning", "dawn", "mañana", "madrugada", "matin", "manhã"]),
    (Half::Noon, &["점심", "낮", "昼", "お昼", "中午", "noon", "lunch", "mediodía", "midi", "meio-dia"]),
    (Half::Pm, &["오후", "午後", "下午", "afternoon", "tarde", "après-midi"]),
    (Half::Evening, &["저녁", "夕方", "傍晚", "evening", "soir", "soirée"]),
    (Half::Night, &["밤", "夜", "今夜", "昨夜", "深夜", "今晩", "昨晩", "晚上", "今晚", "昨晚", "night", "tonight", "noche", "anoche", "nuit", "noite"]),
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Clock {
    pub at: usize,
    hour: i64,
    minute: i64,
    half: Option<Half>,
}

impl Clock {
    /// Written on a clock of 24 hours.
    fn full(&self) -> bool {
        self.half.is_none() && !(1..=12).contains(&self.hour)
    }

    fn said(&self) -> i64 {
        self.hour * 60 + self.minute
    }

    /// Minutes since midnight, when the text tells which half of the day it is.
    pub fn sure(&self) -> Option<i64> {
        let pm = |yes: bool| if yes { self.hour + 12 } else { self.hour };
        let hour = match self.half {
            _ if !(1..=12).contains(&self.hour) => self.hour,
            None => return None,
            Some(Half::Am) => self.hour % 12,
            Some(Half::Pm) => self.hour % 12 + 12,
            Some(Half::Noon) => pm(self.hour < 6),
            Some(Half::Evening) => pm(self.hour < 12) % 24,
            Some(Half::Night) if self.hour == 12 => 0,
            Some(Half::Night) => pm(self.hour > 5),
        };
        Some(hour * 60 + self.minute)
    }

    /// The first moment of a day it can be.
    pub fn earliest(&self) -> i64 {
        self.sure().unwrap_or(self.hour % 12 * 60 + self.minute)
    }

    /// 5 to 11 is the morning, 12 is noon, 1 to 4 the afternoon.
    pub fn guess(&self) -> i64 {
        self.sure().unwrap_or(self.said() + if self.hour < 5 { 720 } else { 0 })
    }
}

/// Minutes from one time to another. A half of the day that is not said is the one that comes next.
fn length(from: &Clock, to: &Clock) -> i64 {
    match (from.sure(), to.sure()) {
        (Some(a), Some(b)) => (b - a).rem_euclid(1440),
        _ if from.full() || to.full() => (to.said() - from.said()).rem_euclid(1440),
        (a, b) => (b.unwrap_or(to.said()) - a.unwrap_or(from.said())).rem_euclid(720),
    }
}

/// How plainly a number is a time of day.
#[derive(Clone, Copy, PartialEq)]
enum Mark {
    Bare,
    /// `7h` is a time or a length.
    H,
    Clock,
}

fn half_at(text: &[char], at: usize) -> Option<(Half, usize)> {
    longest(text, at, &HALF_WORDS)
}

/// The part of the day right before `at`.
fn half_before(text: &[char], at: usize) -> Option<Half> {
    (at.saturating_sub(8)..at).find_map(|i| half_at(text, i).filter(|(_, n)| ["", "에"].contains(&text[(i + n).min(at)..at].iter().collect::<String>().trim()) && i + n <= at).map(|x| x.0))
}

/// A time of day at `at`, and where it ends.
fn clock(text: &[char], at: usize, lang: &str) -> Option<(Clock, usize, Mark)> {
    const TO_HOUR: [(i64, &[&str]); 3] = [(30, &["half past"]), (15, &["quarter past", "a quarter past"]), (-15, &["quarter to", "a quarter to"])];
    let (past, from) = longest(text, at, &TO_HOUR).map_or((None, at), |(m, n)| (Some(m), skip_spaces(text, at + n)));
    let said = number(text, from, lang).filter(|n| !n.article)?;
    let hour = said.value.filter(|h| h.fract() == 0.0 && (0.0..=24.0).contains(h))? as i64;
    if said.digits && said.end - from > 2 {
        return None;
    }
    let (mut minute, mut end, mut mark) = (0, said.end, Mark::Bare);
    let next = skip_spaces(text, end);
    let two = |at: usize| (run(text, at) == 2).then(|| parse(&text[at..at + 2])).flatten().filter(|m| *m < 60.0).map(|m| (m as i64, at + 2));
    if let Some(m) = past {
        (minute, mark) = (m, Mark::Clock);
    } else if let Some((m, to)) = two(end + 1).filter(|_| said.digits && text.get(end) == Some(&':')) {
        (minute, end, mark) = (m, to, Mark::Clock);
    } else if let Some(c) = text.get(next).filter(|c| "시時时点點".contains(**c)) {
        let after = text.get(next + 1);
        let little = "点點".contains(*c) && !said.digits && hour == 1 && !after.is_some_and(|c| "半钟鐘".contains(*c) || c.is_ascii_digit());
        if after.is_some_and(|c| "간間间候작".contains(*c)) || (*c == '点' && lang == "ja") || little {
            return None;
        }
        (end, mark) = (next + 1, Mark::Clock);
        if text.get(end).is_some_and(|c| "钟鐘整".contains(*c)) {
            end += 1;
        }
        let more = skip_spaces(text, end);
        if let Some(n) = half(text, end) {
            (minute, end) = (30, end + n);
        } else if starts(text, more, "一刻") {
            (minute, end) = (15, more + 2);
        } else if let Some(m) = number(text, more, lang)
            && let Some(value) = m.value.filter(|v| *v < 60.0 && v.fract() == 0.0)
        {
            let unit = skip_spaces(text, m.end);
            if text.get(unit).is_some_and(|c| "분分".contains(*c)) && !text.get(unit + 1).is_some_and(|c| "钟鐘間".contains(*c)) {
                (minute, end) = (value as i64, unit + 1);
            } else if m.digits && more == end && m.end - more == 2 {
                (minute, end) = (value as i64, m.end);
            }
        }
    } else if text.get(next) == Some(&'h') && !text.get(next + 1).is_some_and(|c| c.is_alphabetic()) {
        (end, mark) = (next + 1, Mark::H);
        if let Some((m, to)) = two(end) {
            (minute, end) = (m, to);
        }
    } else if let Some((_, n)) = longest(text, next, &[((), &["horas", "hora", "heures", "heure"])]) {
        (end, mark) = (next + n, Mark::H);
    }
    if mark != Mark::Clock
        && let Some((m, n)) = longest(text, skip_spaces(text, end), &[(30, &["y media", "e meia", "et demie"]), (15, &["y cuarto", "e quinze", "et quart"])])
    {
        (minute, end) = (m, skip_spaces(text, end) + n);
    }
    let mut half = half_before(text, at);
    let next = skip_spaces(text, end);
    if let Some((h, n)) = longest(text, next, &[(Half::Am, &["am", "a.m.", "a.m", "a. m."]), (Half::Pm, &["pm", "p.m.", "p.m", "p. m."])]).or_else(|| {
        // `7am` has no edge between the digit and the letters.
        [("am", Half::Am), ("pm", Half::Pm)].into_iter().find(|(w, _)| next == end && starts(text, end, w) && !text.get(end + 2).is_some_and(|c| joins(*c))).map(|(_, h)| (h, 2))
    }) {
        (half, end, mark) = (Some(h), next + n, Mark::Clock);
    } else if let Some(n) = word_at(text, next, "o'clock") {
        (end, mark) = (next + n, Mark::Clock);
    }
    let link = longest(text, skip_spaces(text, end), &[((), &["in the", "at", "de la", "del", "du", "de l'", "da"])]).map_or(skip_spaces(text, end), |(_, n)| skip_spaces(text, skip_spaces(text, end) + n));
    if half.is_none()
        && joins(*text.get(link).unwrap_or(&' '))
        && let Some((h, n)) = half_at(text, link)
    {
        (half, end) = (Some(h), link + n);
        mark = if mark == Mark::Bare { Mark::Clock } else { mark };
    }
    let total = hour % 24 * 60 + minute;
    let (hour, minute) = if minute < 0 { ((total.rem_euclid(1440)) / 60, total.rem_euclid(60)) } else { (hour % 24, minute) };
    Some((Clock { at, hour, minute, half }, end, mark))
}

/// Parts of the day that only tell when: "아침에", "in the evening", or beside a time of `taken`. "아침 산책" keeps its own.
pub fn parts_of_day(text: &[char], taken: &[(usize, usize)]) -> Vec<(usize, usize)> {
    const BEFORE: [&str; 10] = ["in the", "at", "por la", "de la", "à la", "le", "du", "da", "de", "à"];
    let one = |at: usize| {
        let end = at + half_at(text, at)?.1;
        let next = skip_spaces(text, end);
        let lead = BEFORE.iter().filter(|w| joins(text[at]) && ends_with(text, at, w)).map(|w| w.chars().count() + 1).max();
        let ending = text.get(end).is_some_and(|c| "에に".contains(*c)) || "上午晨".contains(text[end - 1]);
        (lead.is_some() || ending || taken.iter().any(|t| t.0 == next || t.1 == at)).then(|| (at.saturating_sub(lead.unwrap_or(0)), end))
    };
    (0..text.len()).filter_map(one).collect()
}

/// Whether the words tell a time or a part of the day and no more, such as "아침에".
pub fn only_time(text: &[char], lang: &str) -> bool {
    let end = clock(text, 0, lang).filter(|c| c.2 == Mark::Clock).map(|c| c.1).or_else(|| half_at(text, 0).map(|(_, n)| n));
    end.is_some_and(|end| text.len() <= end + 2)
}

const UNTIL: [&str; 25] =
    ["부터", "에서", "~", "～", "〜", "-", "–", "—", "から", "到", "至", "to", "until", "till", "through", "a las", "a la", "a", "hasta las", "hasta la", "à", "jusqu'à", "às", "até as", "até às"];

/// From one time to another at `at`.
fn span(text: &[char], at: usize, lang: &str) -> Option<(Clock, Clock, usize)> {
    let (from, end, a) = clock(text, at, lang)?;
    let gap = skip_spaces(text, end);
    let link = UNTIL.iter().filter(|w| if w.chars().all(joins) { word_at(text, gap, w).is_some() } else { starts(text, gap, w) }).map(|w| w.chars().count()).max()?;
    let mut next = skip_spaces(text, gap + link);
    if let Some((_, n)) = half_at(text, next) {
        next = skip_spaces(text, next + n);
    }
    let (to, end, b) = clock(text, next, lang)?;
    let opened = ["from", "de", "de las", "desde las", "das", "entre"].iter().any(|w| ends_with(text, at, w));
    let sure = a == Mark::Clock || b == Mark::Clock || (a == Mark::H && b == Mark::H) || opened;
    let counted = b == Mark::Bare && has_unit(text, end);
    (sure && !counted).then_some((from, to, end))
}

/// Whether `word` stands whole right before `at`.
fn ends_with(text: &[char], at: usize, word: &str) -> bool {
    let end = at - text[..at].iter().rev().take_while(|c| c.is_whitespace()).count();
    end.checked_sub(word.chars().count()).is_some_and(|from| word_at(text, from, word).is_some())
}

/// The amounts and the times of a text.
#[derive(Debug, Default)]
pub struct Scan {
    pub measures: Vec<Measure>,
    pub clocks: Vec<Clock>,
    /// `30분 전`, in minutes.
    pub ago: Option<i64>,
    /// All places that are read.
    pub taken: Vec<(usize, usize)>,
}

/// `skip` are places that are read as days already.
pub fn scan(text: &[char], skip: &[(usize, usize)], lang: &str, own: &[String]) -> Scan {
    let mut open = text.to_vec();
    for (at, end) in skip {
        open[*at..*end].fill(' ');
    }
    let mut out = Scan::default();
    let mut at = 0;
    while at < open.len() {
        if let Some((from, to, end)) = span(&open, at, lang) {
            let value = Some(length(&from, &to)).filter(|n| *n > 0).map(|n| n as f64);
            out.measures.push(Measure { at, end, kind: Some(Kind::Time), value, word: String::new(), span: true });
            out.clocks.push(from);
            out.taken.push((at, end));
            at = end;
            continue;
        }
        let alone = clock(&open, at, lang).filter(|(_, end, mark)| {
            let led = ["at", "a las", "a la", "sobre las", "à", "vers", "dès", "às", "as"].iter().any(|w| ends_with(&open, at, w));
            *mark == Mark::Clock || (led && !(*mark == Mark::Bare && has_unit(&open, *end)))
        });
        if let Some((clock, end, _)) = alone {
            out.clocks.push(clock);
            out.taken.push((at, end));
            at = end;
            continue;
        }
        let Some(m) = measure(&open, at, lang, own) else {
            at += 1;
            continue;
        };
        at = m.end;
        let next = skip_spaces(&open, m.end);
        out.taken.push((m.at, m.end));
        let back = ["전", "前", "之前", "以前", "ago", "atrás"].iter().any(|w| starts(&open, next, w)) || ["hace", "il y a", "há"].iter().any(|w| ends_with(&open, m.at, w));
        if back && m.kind == Some(Kind::Time) {
            out.ago = m.value.map(|v| v as i64);
        } else {
            out.measures.push(m);
        }
    }
    // A part of the day said elsewhere in the text holds for a time that has none: "아침에 스트레칭을 7시에".
    let mut halves: Vec<Half> = vec![];
    let mut i = 0;
    while i < text.len() {
        i += half_at(text, i).map_or(1, |(h, n)| {
            halves.push(h);
            n
        });
    }
    halves.dedup();
    if let ([half], Some(first)) = (&halves[..], out.clocks.first_mut())
        && first.half.is_none()
    {
        first.half = Some(*half);
    }
    out
}

/// What a text says of the amount of one habit.
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Said {
    Nothing,
    Is(i64),
    /// There is a number, but it is not one amount in the habit's unit.
    Unclear,
}

/// The habit's amount among the measures. `hint` is what the model took it for, in hundredths, and only picks between several.
pub fn said(measures: &[Measure], set: &Set, hint: Option<i64>) -> Said {
    let choose = |found: Vec<Option<i64>>| {
        let first = found[0];
        if found.iter().all(|v| *v == first) && (found.len() == 1 || measures.iter().any(|m| m.span)) {
            return first.map_or(Said::Unclear, Said::Is);
        }
        hint.filter(|h| found.contains(&Some(*h))).map_or(Said::Unclear, Said::Is)
    };
    let fits: Vec<_> = measures.iter().filter_map(|m| in_unit(m, set)).collect();
    if !fits.is_empty() {
        return choose(fits);
    }
    let bare = |m: &&Measure| m.kind.is_none();
    let bare: Vec<_> = measures.iter().filter(bare).map(|m| m.value.map(|v| (v * 100.0).round() as i64).filter(|v| (1..=AMOUNT_MAX).contains(v))).collect();
    if !bare.is_empty() {
        return choose(bare);
    }
    if measures.is_empty() { Said::Nothing } else { Said::Unclear }
}

/// `value` of the unit that the model names, in hundredths of the habit's unit. None: the habit is not counted in it.
pub fn named(value: f64, word: &str, set: &Set) -> Option<i64> {
    let (word, own) = (plain(word.trim()), plain(&set.unit_name));
    if word.is_empty() || word.iter().copied().eq(set.unit.chars()) {
        return Some((value * 100.0).round() as i64);
    }
    let unit = unit_at(&word, 0, &[own.iter().collect()]).filter(|u| u.len == word.len())?;
    in_unit(&Measure { at: 0, end: 0, kind: Some(unit.kind), value: Some(value * unit.size), word: word.iter().collect(), span: false }, set)?
}

/// The unit of a habit that this word stands for, and how many of it one is.
pub fn unit_id(word: &str) -> Option<(&'static str, f64)> {
    let word = plain(word.trim());
    // "개" counts things, which a person sees as a unit of its own.
    const THINGS: [&str; 6] = ["개", "個", "コ", "个", "rep", "reps"];
    let unit = unit_at(&word, 0, &[]).filter(|u| u.len == word.len() && !THINGS.iter().any(|t| t.chars().eq(word.iter().copied())))?;
    Some(match unit.kind {
        Kind::Times => ("times", 1.0),
        Kind::Cups => ("cups", 1.0),
        Kind::Pages => ("pages", 1.0),
        Kind::Time if unit.size == 60.0 => ("hours", 1.0),
        Kind::Time => ("min", unit.size),
        Kind::Length => ("km", unit.size / 1000.0),
        Kind::Volume => ("ml", unit.size),
        Kind::Custom | Kind::Other => return None,
    })
}
