//! Reads amounts, counts, dates, meetings and basic facts out of a text by the words of the statutory forms. No model and no storage.

/// The longest text taken at once, in characters.
pub const LONGEST: usize = 200_000;
const LARGEST: i128 = 1_000_000_000_000_000;
const MOST_PEOPLE: i64 = 10_000_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Table {
    None,
    Outline,
    Position,
    Income,
    Appropriation,
    Business,
    Meeting,
}
use Table::{Appropriation, Income, Outline, Position};

/// One amount of the disclosure: the labels it is printed under and the statement it belongs to.
pub struct Item {
    pub key: &'static str,
    pub names: &'static [&'static str],
    pub minus: bool,
    pub home: Table,
}

const fn item(key: &'static str, home: Table, minus: bool, names: &'static [&'static str]) -> Item {
    Item { key, names, minus, home }
}

/// The rules and the model both read only what is listed here.
pub const ITEMS: &[Item] = &[
    item("debt", Position, false, &["부채총계", "부채합계", "부채총액", "총부채", "부채계"]),
    item("equity", Position, true, &["자본총계", "자본합계", "자본총액", "총자본", "자본계", "순자산총계"]),
    item(
        "assets",
        Position,
        true,
        &["자산총계", "자산합계", "자산총액", "총자산", "자산계", "부채및자본총계", "부채와자본총계", "부채자본총계", "부채및자본합계"],
    ),
    item(
        "capital",
        Position,
        false,
        &["조합원출자금", "회원출자금", "조합원납입출자금", "출자금", "출자금총액", "출자금합계", "납입출자금"],
    ),
    item("reserve", Position, false, &["법정적립금", "누적법정적립금", "법정적립금누적액", "법정적립금누계액", "법정적립금잔액"]),
    item("sales", Income, true, &["매출액", "매출", "총매출액", "매출액합계", "매출합계"]),
    item("cogs", Income, false, &["매출원가"]),
    item("gross", Income, true, &["매출총손익", "매출총이익", "매출총손실"]),
    item("sga", Income, false, &["판매비와관리비", "판매비및관리비", "판매비관리비", "판매관리비", "판관비", "판매비와일반관리비"]),
    item("operating", Income, true, &["영업손익", "영업이익", "영업손실"]),
    item("nonop_income", Income, false, &["영업외수익"]),
    item("nonop_cost", Income, false, &["영업외비용"]),
    item(
        "pretax",
        Income,
        true,
        &[
            "법인세차감전손익",
            "법인세차감전순손익",
            "법인세차감전이익",
            "법인세차감전순이익",
            "법인세차감전손실",
            "법인세차감전순손실",
            "법인세비용차감전손익",
            "법인세비용차감전순손익",
            "법인세비용차감전이익",
            "법인세비용차감전순이익",
            "법인세비용차감전손실",
            "법인세비용차감전순손실",
            "세전손익",
            "세전이익",
            "세전손실",
        ],
    ),
    item("tax", Income, true, &["법인세등", "법인세비용", "법인세"]),
    item("net", Income, true, &["당기순손익", "당기순이익", "당기순손실"]),
    item(
        "carried",
        Appropriation,
        true,
        &[
            "전기이월미처분이익잉여금",
            "전기이월미처분잉여금",
            "전기이월이익잉여금",
            "전기이월잉여금",
            "전기이월금",
            "전기이월",
            "이월결손금",
            "전기이월결손금",
            "전기이월미처리결손금",
        ],
    ),
    item("retained", Appropriation, true, &["미처분이익잉여금", "미처분잉여금", "미처리결손금"]),
    item("reserve_put", Appropriation, false, &["법정적립금처분액", "법정적립금적립액", "법정적립금적립", "법정적립금전입액"]),
    item("dividend", Appropriation, false, &["배당금", "현금배당금", "배당금합계"]),
];

const MEMBERS: &[(&str, &str)] = &[
    ("자원봉사자", "members_volunteer"),
    ("생산자", "members_producer"),
    ("사업자", "members_producer"),
    ("소비자", "members_consumer"),
    ("후원자", "members_backer"),
    ("직원", "members_staff"),
    ("합계", "members_total"),
    ("총계", "members_total"),
    ("계", "members_total"),
];
const STAFF: &[(&str, &str)] = &[
    ("비취약계층", "staff_other"),
    ("비정규직", "staff_temp"),
    ("취약계층", "staff_vulnerable"),
    ("정규직", "staff_regular"),
    ("남성", "staff_male"),
    ("여성", "staff_female"),
    ("남자", "staff_male"),
    ("여자", "staff_female"),
    ("남", "staff_male"),
    ("여", "staff_female"),
    ("합계", "staff_total"),
    ("총계", "staff_total"),
    ("계", "staff_total"),
];
/// Counts printed under one label on a line of their own.
const COUNTS: &[(&str, &[&str])] = &[
    ("members_total", &["조합원수", "총조합원수", "조합원총수", "회원수", "회원조합수", "조합원합계"]),
    ("members_all", &["소속조합원총수", "소속조합원수", "전체소속조합원수", "회원조합의조합원총수"]),
    ("staff_total", &["직원수", "총직원수", "직원총수", "전체직원수"]),
];

/// `(key, labels)` of the basic facts. The label with the most letters is tried first.
const FACTS: &[(&str, &[&str])] = &[
    ("name", &["협동조합명", "조합명", "연합회명", "법인명", "상호", "명칭", "단체명"]),
    ("founded", &["설립연월일", "설립년월일", "설립일", "회사성립연월일", "회사성립의연월일", "법인성립연월일", "법인성립의연월일"]),
    ("trade_kind", &["업종", "종목"]),
    ("trade_type", &["업태"]),
    ("bizno", &["사업자등록번호", "등록번호"]),
    ("permit", &["인가번호", "신고번호", "설립인가번호", "설립신고번호"]),
    ("address", &["주사무소", "주소", "소재지", "사업장소재지", "본점소재지", "본점", "주사무소소재지"]),
    ("branch1", &["제1지사무소"]),
    ("branch2", &["제2지사무소"]),
    ("phone", &["연락처", "전화번호", "대표전화", "전화"]),
    ("web", &["홈페이지", "누리집"]),
    ("purpose", &["설립목적", "목적"]),
    ("organs", &["의사결정기구"]),
    ("targets", &["서비스고용대상", "서비스대상", "고용대상", "서비스및고용대상"]),
];
const TARGETS: &[(&str, &str)] = &[
    ("저소득", "low_income"),
    ("고령", "senior"),
    ("장애인", "disabled"),
    ("경력단절", "career_break"),
    ("청소년", "minor"),
    ("영유아", "minor"),
    ("아동", "minor"),
    ("청년", "youth"),
    ("북한이탈", "defector"),
    ("한부모", "single_parent"),
    ("장기실직", "long_jobless"),
    ("장기실업", "long_jobless"),
    ("노숙", "homeless"),
    ("여성가장", "breadwinner"),
    ("외국인근로자", "foreign_worker"),
    ("학교폭력", "bullied"),
    ("결혼이민", "marriage_migrant"),
];
const TYPES: &[(&str, &str)] = &[
    ("지역사업형", "local"),
    ("사회서비스제공형", "service"),
    ("취약계층고용형", "jobs"),
    ("위탁사업형", "entrusted"),
    ("공익증진형", "benefit"),
];
const MAIN: &[&str] = &["주사업", "지역사업", "위탁사업", "공익사업"];
const OTHER: &[&str] = &["기타사업", "자체사업"];
/// Lines of a business table that are not a business.
const SUMS: &[&str] = &["총계", "소계", "합계", "계", "총합계"];
/// The kinds of cost under one business in the spending statement.
const COSTS: &[&str] =
    &["매출원가", "판매비와관리비", "판관비", "인건비", "재료비", "운영비", "사업비", "임차료", "홍보비", "교육비", "기타경비", "경비"];

fn is_hangul(c: char) -> bool {
    ('가'..='힣').contains(&c)
}

fn is_dash(c: char) -> bool {
    matches!(c, '-' | '−' | '–')
}

/// Wide digits, brackets and spaces as their plain forms, one character for one.
pub fn plain(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '０'..='９' | '（' | '）' | '，' | '．' | '：' | '－' | '％' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            '\u{a0}' | '\u{3000}' | '\u{2003}' | '\u{2002}' | '\u{2009}' => ' ',
            _ => c,
        })
        .collect()
}

/// Runs of white space as one space.
pub fn squeeze(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn tight(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

fn letters(label: &str, digits: bool) -> (String, String) {
    let mut c: Vec<char> = label.trim_start_matches(|c: char| !c.is_alphanumeric() && c != '(').chars().collect();
    let lead = c.iter().take_while(|c| matches!(c, 'I' | 'V' | 'X')).count();
    if c.get(lead) == Some(&'.') && lead > 0 {
        c.drain(..=lead);
    } else if c.len() > 2 && is_hangul(c[0]) && matches!(c[1], '.' | ')') {
        c.drain(..2);
    }
    let (mut base, mut inner, mut deep) = (String::new(), String::new(), 0);
    for c in c {
        match c {
            '(' | '[' | '<' | '「' | '【' => deep += 1,
            ')' | ']' | '>' | '」' | '】' => deep = 0.max(deep - 1),
            c if is_hangul(c) || c.is_ascii_alphabetic() || (digits && c.is_ascii_digit()) => {
                if deep > 0 { &mut inner } else { &mut base }.push(c)
            }
            _ => {}
        }
    }
    if base.is_empty() { (std::mem::take(&mut inner), inner) } else { (base, inner) }
}

/// A label without spaces, numbering and punctuation, and what stood in its brackets.
pub fn norm(label: &str) -> (String, String) {
    letters(label, false)
}

// ---- dates ----

fn real_day(y: i64, m: i64, d: i64) -> bool {
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let last = match m {
        2 => 28 + i64::from(leap),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    (1900..=2100).contains(&y) && (1..=12).contains(&m) && (1..=last).contains(&d)
}

/// The digits from `i` on, at most `most`, and where they end.
fn digits(c: &[char], i: usize, most: usize) -> Option<(i64, usize)> {
    let n = c[i.min(c.len())..].iter().take_while(|c| c.is_ascii_digit()).count();
    (1..=most).contains(&n).then(|| (c[i..i + n].iter().collect::<String>().parse().unwrap_or(0), i + n))
}

fn skip_spaces(c: &[char], mut i: usize) -> usize {
    while c.get(i) == Some(&' ') {
        i += 1;
    }
    i
}

/// A written date that starts at `i`, and where it ends. A day that does not exist gives an empty text.
fn date_at(c: &[char], i: usize) -> Option<(String, usize)> {
    if i > 0 && c[i - 1].is_ascii_digit() {
        return None;
    }
    let (y, i) = digits(c, i, 4).filter(|(y, _)| *y >= 1000)?;
    let i = skip_spaces(c, i);
    let mark = *c.get(i).filter(|c| matches!(c, '-' | '.' | '/' | '년'))?;
    let (m, i) = digits(c, skip_spaces(c, i + 1), 2)?;
    let i = skip_spaces(c, i);
    c.get(i).filter(|c| **c == if mark == '년' { '월' } else { mark })?;
    let (d, i) = digits(c, skip_spaces(c, i + 1), 2)?;
    let after = skip_spaces(c, i);
    let end =
        if mark == '년' && c.get(after) == Some(&'일') { after + 1 } else { i + usize::from(mark == '.' && c.get(i) == Some(&'.')) };
    Some((if real_day(y, m, d) { format!("{y:04}-{m:02}-{d:02}") } else { String::new() }, end))
}

/// Every real date in the text, with where it starts and ends in characters.
pub fn dates(text: &str) -> Vec<(String, usize, usize)> {
    let c: Vec<char> = text.chars().collect();
    let (mut out, mut i) = (vec![], 0);
    while i < c.len() {
        match date_at(&c, i) {
            Some((day, end)) => {
                if !day.is_empty() {
                    out.push((day, i, end));
                }
                i = end;
            }
            None => i += 1,
        }
    }
    out
}

/// A cell that holds one date and nothing else, also as eight digits.
pub fn day(cell: &str) -> Option<String> {
    let cell = plain(cell.trim());
    let c: Vec<char> = cell.chars().collect();
    if c.len() == 8 && c.iter().all(char::is_ascii_digit) {
        let n: i64 = cell.parse().ok()?;
        let (y, m, d) = (n / 10_000, n / 100 % 100, n % 100);
        return real_day(y, m, d).then(|| format!("{y:04}-{m:02}-{d:02}"));
    }
    let (day, end) = date_at(&c, 0)?;
    let rest: String = c[end..].iter().collect();
    let clock = rest.trim().chars().all(|c| c.is_ascii_digit() || c == ':');
    (!day.is_empty() && clock).then_some(day)
}

/// The first time of day in the text, as `HH:MM`.
pub fn clock(text: &str) -> String {
    let c: Vec<char> = text.chars().collect();
    for i in 0..c.len() {
        if i > 0 && c[i - 1].is_ascii_digit() {
            continue;
        }
        let Some((h, end)) = digits(&c, i, 2) else { continue };
        let (minute, ok) = match c.get(end) {
            Some(':') => digits(&c, end + 1, 2).map_or((0, false), |(m, e)| (m, e - end == 3)),
            Some('시') if c.get(end + 1) != Some(&'간') => {
                (digits(&c, skip_spaces(&c, end + 1), 2).filter(|(_, e)| c.get(*e) == Some(&'분')).map_or(0, |(m, _)| m), true)
            }
            _ => (0, false),
        };
        let before: String = c[i.saturating_sub(4)..i].iter().collect();
        let h = if before.contains("오후") && h < 12 { h + 12 } else { h };
        if ok && h < 24 && minute < 60 {
            return format!("{h:02}:{minute:02}");
        }
    }
    String::new()
}

// ---- numbers ----

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tail {
    None,
    Money,
    /// People, times or hours.
    Count,
    Other,
}

#[derive(Clone, Debug)]
pub struct Num {
    all: i128,
    decimals: u32,
    pub minus: bool,
    /// A minus with a space on both sides, which may be only a separator.
    loose: bool,
    /// A dash that stands for an empty cell.
    blank: bool,
    pub tail: Tail,
    /// Value, unit and scale by the number's own words, such as 19.5백만원.
    own: Option<(i128, i64, i64)>,
    pub start: usize,
    pub end: usize,
    col: usize,
}

impl Num {
    /// Value, the finest unit it was written in, and the scale it was written with.
    pub fn money(&self, table_unit: i64) -> Option<(i64, i64, i64)> {
        let (value, unit, scale) = match (self.own, self.tail) {
            (Some(own), _) => own,
            (None, Tail::None) => scaled(self.all, self.decimals, table_unit),
            _ => return None,
        };
        (!self.blank && value <= LARGEST).then(|| (if self.minus { -(value as i64) } else { value as i64 }, unit, scale))
    }

    pub fn count(&self) -> Option<i64> {
        let n = i64::try_from(self.all).ok()?;
        (matches!(self.tail, Tail::None | Tail::Count) && self.decimals == 0 && !self.blank && self.own.is_none()).then_some(n)
    }

    /// The digits alone, to compare with how a number was copied.
    pub fn face(&self) -> (i128, u32) {
        (self.all, self.decimals)
    }

    fn cell(&self) -> bool {
        self.blank || matches!(self.tail, Tail::None | Tail::Money)
    }
}

fn scaled(all: i128, decimals: u32, scale: i64) -> (i128, i64, i64) {
    let ten = 10_i128.pow(decimals);
    let unit = if i128::from(scale) >= ten { (i128::from(scale) / ten) as i64 } else { 1 };
    ((all * i128::from(scale) + ten / 2) / ten, unit, scale)
}

const SCALES: &[(&str, i64)] = &[
    ("십억원", 1_000_000_000),
    ("백만원", 1_000_000),
    ("천만원", 10_000_000),
    ("억원", 100_000_000),
    ("만원", 10_000),
    ("천원", 1_000),
    ("백만", 1_000_000),
    ("천만", 10_000_000),
    ("억", 100_000_000),
    ("만", 10_000),
    ("원", 1),
];

fn starts(c: &[char], i: usize, word: &str) -> bool {
    word.chars().enumerate().all(|(k, w)| c.get(i + k) == Some(&w))
}

fn scale_at(c: &[char], i: usize) -> Option<(i64, usize)> {
    let at = skip_spaces(c, i);
    let (word, scale) = SCALES.iter().find(|(word, _)| (at == i || word.ends_with('원')) && starts(c, at, word))?;
    let end = at + word.chars().count();
    let next = c.get(end).copied().unwrap_or(' ');
    (at - i <= 2 && (!is_hangul(next) || "으은을이에의과와로".contains(next))).then_some((*scale, end))
}

/// Whether the cell is empty from its start up to `i`. Cells are parted by a tab or two spaces.
fn cell_start(c: &[char], i: usize) -> bool {
    let gap = c[..i].iter().rev().take_while(|c| **c == ' ').count();
    gap >= 2 || i == gap || c[i - gap - 1] == '\t'
}

/// Every number of a line but dates and numbering.
pub fn numbers(line: &str) -> Vec<Num> {
    let c: Vec<char> = line.chars().collect();
    let digit = |i: usize| c.get(i).is_some_and(char::is_ascii_digit);
    let (mut out, mut i, mut col): (Vec<Num>, usize, usize) = (vec![], 0, 0);
    while i < c.len() {
        if c[i] == '\t' {
            col += 1;
        } else if is_dash(c[i])
            && cell_start(&c, i)
            && (c.get(i + 1).is_none_or(|n| *n == '\t') || starts(&c, i + 1, "  "))
            && c[..i].iter().any(|c| *c == '\t' || is_hangul(*c))
        {
            out.push(Num {
                all: 0,
                decimals: 0,
                minus: false,
                loose: false,
                blank: true,
                tail: Tail::None,
                own: None,
                start: i,
                end: i + 1,
                col,
            });
        }
        if !digit(i) {
            i += 1;
            continue;
        }
        if let Some((_, end)) = date_at(&c, i) {
            i = end;
            continue;
        }
        let start = i;
        let mut text = String::new();
        let take = |i: &mut usize, text: &mut String| {
            while digit(*i) {
                text.push(c[*i]);
                *i += 1;
            }
        };
        take(&mut i, &mut text);
        let mut grouped = false;
        while text.len() <= 3 * (1 + usize::from(grouped) * 9)
            && c.get(i) == Some(&',')
            && digit(i + 1)
            && digit(i + 2)
            && digit(i + 3)
            && !digit(i + 4)
        {
            text.extend(&c[i + 1..i + 4]);
            i += 4;
            grouped = true;
        }
        let mut odd = false;
        let mut decimals = 0;
        if c.get(i) == Some(&'.') && digit(i + 1) {
            i += 1;
            let whole = text.len();
            take(&mut i, &mut text);
            decimals = (text.len() - whole) as u32;
        }
        while c.get(i).is_some_and(|c| matches!(c, ',' | '.' | '-' | '/' | ':' | '~')) && digit(i + 1) {
            odd = true;
            i += 1;
            take(&mut i, &mut text);
        }
        let glued = start > 0 && c[start - 1].is_alphanumeric();
        if odd || text.len() > 18 || decimals > 6 || (glued && !grouped && text.len() < 5) {
            out.push(Num {
                all: 0,
                decimals: 0,
                minus: false,
                loose: false,
                blank: false,
                tail: Tail::Other,
                own: None,
                start,
                end: i,
                col,
            });
            continue;
        }
        let all: i128 = text.parse().unwrap_or(0);

        let mut own: Option<(i128, i64, i64)> = None;
        let mut end = i;
        if let Some((scale, to)) = scale_at(&c, i) {
            let (value, unit, _) = scaled(all, decimals, scale);
            own = Some((value, unit, scale));
            end = to;
            // 1억 2,000만원 is one amount.
            while let Some((value, unit, first)) = own.filter(|o| o.2 >= 10_000 && c[end - 1] != '원') {
                let at = skip_spaces(&c, end);
                let more: String = c[at..].iter().take_while(|c| c.is_ascii_digit() || **c == ',').filter(|c| **c != ',').collect();
                let width = c[at..].iter().take_while(|c| c.is_ascii_digit() || **c == ',').count();
                let Some((scale, to)) = scale_at(&c, at + width).filter(|(scale, _)| *scale < unit) else { break };
                let Some(n) = more.parse::<i128>().ok().filter(|n| *n <= LARGEST) else { break };
                own = Some((value + n * i128::from(scale), scale, first));
                end = to;
            }
        }
        let next = c.get(end).copied().unwrap_or(' ');
        let spaced = c.get(skip_spaces(&c, end)).copied().unwrap_or(' ');
        let people =
            matches!(spaced, '명' | '인') && !c.get(skip_spaces(&c, end) + 1).is_some_and(|c| is_hangul(*c) && !"이은을의과".contains(*c));
        let tail = if own.is_some() {
            Tail::Money
        } else if people || next == '회' || next == '건' || starts(&c, end, "시간") {
            Tail::Count
        } else if next.is_alphabetic() || matches!(spaced, '%' | '년' | '월') || (!grouped && decimals == 0 && (1900..=2100).contains(&all))
        {
            Tail::Other
        } else {
            Tail::None
        };

        // What stands before the number: a sign, a bracket, or the start of a cell.
        let mut from = start;
        let (mut minus, mut loose) = (false, false);
        let back = |from: usize| (0..from).rev().find(|k| c[*k] != ' ').filter(|k| from - k <= 2);
        if let Some(k) = back(from).filter(|k| is_dash(c[*k]) || matches!(c[*k], '△' | '▲'))
            && (k == 0 || !c[k - 1].is_alphanumeric() || !is_dash(c[k]))
        {
            minus = true;
            loose = is_dash(c[k]) && k + 1 < from && k > 0 && c[k - 1] == ' ';
            from = k;
        }
        let mut to = end;
        if let Some(k) = back(from).filter(|k| c[*k] == '(') {
            let close = skip_spaces(&c, end);
            if c.get(close) == Some(&')') {
                let after = skip_spaces(&c, close + 1);
                let numbering =
                    all < 100 && !minus && cell_start(&c, k) && after - close <= 2 && c.get(after).is_some_and(|c| is_hangul(*c));
                if numbering && tail == Tail::None {
                    i = close + 1;
                    continue;
                }
                (minus, loose, from, to) = (true, false, k, close + 1);
                if back(from).is_some_and(|k| matches!(c[k], '△' | '▲')) {
                    from = back(from).unwrap_or(from);
                }
            }
        }
        i = to.max(i);
        let point = matches!(next, '.' | ')')
            && !minus
            && all < 100
            && decimals == 0
            && cell_start(&c, start)
            && c.get(skip_spaces(&c, end + 1)).is_some_and(|c| !c.is_ascii_digit());
        if point && tail == Tail::None {
            continue;
        }
        out.push(Num { all, decimals, minus, loose, blank: false, tail, own, start: from, end: to, col });
    }
    out
}

// ---- the document ----

#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    Line(usize),
    Page(usize, usize),
    Sheet(String, usize),
}

/// The columns of the current and the last fiscal year.
#[derive(Clone, Debug, PartialEq)]
struct Head {
    both: bool,
    current_first: bool,
    cols: Option<(usize, usize)>,
    note_col: bool,
}

pub struct Line {
    pub text: String,
    pub place: Place,
    pub table: Table,
    pub unit: i64,
    head: Option<Head>,
}

pub struct Doc {
    pub lines: Vec<Line>,
}

const TITLES: &[(&str, Table)] = &[
    ("재무상태표", Position),
    ("대차대조표", Position),
    ("손익계산서", Income),
    ("운영성과표", Income),
    ("처분계산서", Appropriation),
    ("처리계산서", Appropriation),
    ("조직개요", Outline),
    ("조합개요", Outline),
    ("일반현황", Outline),
    ("활동상황", Table::Meeting),
    ("사업비지출내역", Table::Business),
    ("지출명세", Table::Business),
    ("사업계획", Table::Business),
    ("사업예산", Table::Business),
    ("사업실적", Table::Business),
    ("사업결과", Table::Business),
    ("사업별", Table::Business),
];

fn title(text: &str) -> Option<Table> {
    let (base, inner) = norm(text);
    let base = if TITLES.iter().any(|(w, _)| base.contains(w)) { base } else { inner };
    if MAIN.contains(&base.as_str()) || OTHER.contains(&base.as_str()) || section_type(text).is_some() {
        return Some(Table::Business);
    }
    let (at, word, table) = TITLES.iter().filter_map(|(w, t)| Some((base.find(w)?, *w, *t))).min_by_key(|t| t.0)?;
    let rest = &base[at + word.len()..];
    let clean = !rest.starts_with(['을', '를', '은', '는', '이', '가', '의', '와', '과', '에', '로', '및']) && rest.chars().count() <= 10;
    let alone = !TITLES.iter().any(|(w, t)| *t != table && *t != Table::Business && rest.contains(w));
    (clean && alone && base[..at].chars().count() <= 14).then_some(table)
}

/// The kind of main business a heading opens. A line of tick boxes names all five and opens none.
fn section_type(text: &str) -> Option<&'static str> {
    let whole = tight(text);
    let mut hits = TYPES.iter().filter(|(w, _)| whole.contains(w));
    let hit = hits.next()?;
    let short = whole.chars().take_while(|c| *c != '(').count() <= 18;
    (hits.next().is_none() && short && !whole.contains("비율")).then_some(hit.1)
}

fn printed_unit(text: &str) -> Option<i64> {
    let t = tight(text);
    let rest = match t.find("단위") {
        Some(at) => t[at + "단위".len()..].trim_start_matches([':', '은', '는', '(']),
        None => &t[t.find("금액(").map(|at| at + "금액(".len()).or_else(|| t.find("사업비(").map(|at| at + "사업비(".len()))?..],
    };
    SCALES.iter().find(|(w, _)| w.ends_with('원') && rest.starts_with(w)).map(|s| s.1)
}

fn cells(text: &str) -> Vec<&str> {
    let cells: Vec<&str> = text.split('\t').flat_map(|c| c.split("  ")).map(str::trim).filter(|c| !c.is_empty()).collect();
    if cells.is_empty() { vec![""] } else { cells }
}

fn period(cell: &str) -> (Option<usize>, Option<usize>) {
    let t: String = tight(cell).chars().filter(|c| is_hangul(*c)).collect();
    let find = |words: &[&str], not: &[char]| words.iter().filter_map(|w| t.find(w).filter(|at| !t[at + w.len()..].starts_with(not))).min();
    let current =
        find(&["당기", "당해", "당년", "금년", "금기"], &['순']).or_else(|| (tight(cell).contains("(당)")).then(|| t.find('당')).flatten());
    let last =
        find(&["전기", "전년", "직전"], &['이', '말', '오']).or_else(|| (tight(cell).contains("(전)")).then(|| t.find('전')).flatten());
    (current, last)
}

fn head(text: &str) -> Option<Head> {
    if numbers(text).iter().any(|n| n.cell() && !n.blank) {
        return None;
    }
    let note_col = tight(text).contains("주석");
    let tabs: Vec<&str> = text.split('\t').collect();
    if tabs.len() > 1 {
        let (mut current, mut last) = (None, None);
        for (at, cell) in tabs.iter().enumerate() {
            let (c, l) = period(cell);
            current = current.or(c.map(|_| at));
            last = last.or(l.map(|_| at));
        }
        if let (Some(c), Some(l)) = (current, last).to_owned() {
            return Some(Head { both: true, current_first: c < l, cols: Some((c, l)), note_col });
        }
    }
    let (current, last) = period(text);
    if let (Some(c), Some(l)) = (current, last) {
        return Some(Head { both: true, current_first: c < l, cols: None, note_col });
    }
    let years = years(text);
    if let [a, b] = years[..] {
        let cols = tabs.iter().position(|c| c.contains(&a.to_string())).zip(tabs.iter().position(|c| c.contains(&b.to_string())));
        let cols = cols.filter(|_| tabs.len() > 1).map(|(x, y)| if a > b { (x, y) } else { (y, x) });
        return Some(Head { both: true, current_first: a > b, cols, note_col });
    }
    (current.is_some() || last.is_some()).then_some(Head { both: false, current_first: current.is_some(), cols: None, note_col })
}

/// Two different years side by side. A span from one day to another is not two columns.
fn years(text: &str) -> Vec<i64> {
    if text.contains('~') || text.contains("부터") {
        return vec![];
    }
    let c: Vec<char> = text.chars().collect();
    let mut out: Vec<i64> = vec![];
    for i in 0..c.len() {
        if (i == 0 || !c[i - 1].is_ascii_digit())
            && !c.get(i + 4).is_some_and(char::is_ascii_digit)
            && let Some((y, _)) = digits(&c, i, 4).filter(|(y, _)| (1990..=2100).contains(y))
            && !out.contains(&y)
        {
            out.push(y);
        }
    }
    out
}

/// The name in `[[p.3]]` or `[[sheet.…]]`.
fn mark<'a>(line: &'a str, kind: &str) -> Option<&'a str> {
    line.trim().strip_prefix("[[")?.strip_prefix(kind)?.strip_suffix("]]")
}

/// A line in parts of a length that every rule can look through at once. Never parts a word or a number.
fn pieces(line: &str) -> Vec<&str> {
    const MOST: usize = 6_000;
    let (mut out, mut rest) = (vec![], line);
    while rest.len() > MOST {
        let top = rest.floor_char_boundary(MOST);
        let at = rest[..top].rfind(char::is_whitespace).or_else(|| rest[..top].rfind(is_hangul)).filter(|at| *at > 0).unwrap_or(top);
        out.push(&rest[..at]);
        rest = &rest[at..];
    }
    out.push(rest);
    out
}

impl Doc {
    pub fn new(text: &str) -> Doc {
        let mut lines: Vec<Line> = vec![];
        let mut place = Place::Line(0);
        let mut table = Table::None;
        let mut now: Option<Head> = None;
        let mut half: Option<(usize, bool)> = None;
        // Where each table starts, with the unit printed inside it.
        let mut parts: Vec<(usize, Option<i64>)> = vec![(0, None)];
        for raw in text.lines() {
            if let Some(page) = mark(raw, "p.") {
                place = Place::Page(page.parse().unwrap_or(1), 0);
                continue;
            }
            if let Some(sheet) = mark(raw, "sheet.") {
                place = Place::Sheet(sheet.to_string(), 0);
                (table, now, half) = (title(sheet).unwrap_or(Table::None), None, None);
                parts.push((lines.len(), None));
                continue;
            }
            match &mut place {
                Place::Line(n) | Place::Page(_, n) | Place::Sheet(_, n) => *n += 1,
            }
            for text in pieces(&plain(raw)) {
                let at = lines.len();
                if let Some(next) = title(text).filter(|_| !numbers(text).iter().any(|n| n.money(1).is_some())) {
                    let same = next == table;
                    table = next;
                    if !same {
                        (now, half) = (None, None);
                        parts.push((at, None));
                    }
                }
                if let Some(unit) = printed_unit(text)
                    && let Some(part) = parts.last_mut()
                {
                    part.1 = part.1.or(Some(unit));
                }
                if matches!(table, Table::None | Position | Income | Appropriation)
                    && let Some(head) = head(text)
                {
                    let pair = half.filter(|(line, current)| !head.both && at - line <= 3 && *current != head.current_first);
                    half = (!head.both).then_some((at, head.current_first));
                    now = Some(match pair {
                        Some((_, current_first)) => Head { both: true, current_first, ..head },
                        None if !head.both && now.as_ref().is_some_and(|n| n.both) => now.unwrap_or(head),
                        None => head,
                    });
                }
                lines.push(Line { text: text.to_string(), place: place.clone(), table, unit: 1, head: now.clone() });
            }
        }
        let first = parts[0].1;
        for (n, (from, unit)) in parts.iter().enumerate() {
            let to = parts.get(n + 1).map_or(lines.len(), |p| p.0);
            for line in &mut lines[*from..to] {
                line.unit = unit.or(first).unwrap_or(1);
            }
        }
        Doc { lines }
    }
}

// ---- amounts ----

#[derive(Clone, Debug)]
pub struct Found {
    pub item: &'static str,
    pub value: i64,
    pub unit: i64,
    pub line: usize,
    /// Where the number starts in the line, in characters.
    pub at: usize,
    /// The line of its label, which a PDF may put on another line.
    pub named: usize,
    pub notes: Vec<&'static str>,
    away: bool,
}

impl Found {
    pub fn new(item: &'static str, (value, unit): (i64, i64), line: usize, at: usize, notes: Vec<&'static str>) -> Found {
        Found { item, value, unit, line, at, named: line, notes, away: false }
    }
}

pub struct Hit {
    pub item: &'static Item,
    /// The label says loss, so a plain number under it is below zero.
    loss: bool,
}

/// The amount a printed label names. In a line with two columns the label is the last cell before the number.
pub fn item_of(label: &str) -> Option<Hit> {
    let last = label.trim_end().rsplit('\t').next().unwrap_or(label);
    let piece = last.trim_end().rsplit("  ").next().unwrap_or(last);
    [label, last, piece].into_iter().find_map(|label| {
        let (base, inner) = norm(label);
        let cut = base.strip_suffix(['은', '는', '이', '가', '을', '를', '의']).unwrap_or(&base);
        let bare = ["당기", "당해", "금년"].iter().find_map(|w| base.strip_prefix(w)).unwrap_or(&base);
        let item = [&base, cut, bare].into_iter().find_map(|name| ITEMS.iter().find(|i| i.names.contains(&name)))?;
        Some(Hit { item, loss: says_loss(&base, &inner) })
    })
}

/// 당기순이익(손실) names both, so only its number tells the sign.
fn says_loss(base: &str, inner: &str) -> bool {
    (base.contains("손실") || base.contains("결손")) && !["이익", "잉여", "손익"].iter().any(|w| inner.contains(w))
}

/// The item under a label that someone else matched to it.
pub fn hit(item: &'static Item, label: &str) -> Hit {
    let (base, inner) = norm(label);
    Hit { item, loss: says_loss(&base, &inner) }
}

/// The label in front of a number, from the number before it on.
pub fn label_of(line: &str, num: &Num) -> String {
    let from = numbers(line).iter().filter(|n| n.cell() && n.end <= num.start).map(|n| n.end).max().unwrap_or(0);
    line.chars().skip(from).take(num.start - from).collect()
}

/// A cell that holds one amount and nothing else.
pub fn amount(cell: &str, unit: i64) -> Option<i64> {
    let cell = plain(cell.trim());
    if !cell.is_empty() && cell.chars().all(|c| c.is_ascii_digit()) {
        return cell.parse::<i64>().ok()?.checked_mul(unit).filter(|v| i128::from(*v) <= LARGEST);
    }
    let nums = numbers(&cell);
    let [num] = &nums[..] else { return None };
    let whole = num.start == 0 && num.end == cell.chars().count();
    num.money(unit).filter(|_| whole).map(|m| m.0)
}

/// The value, unit and notes of a number under a label. `None` when the item cannot hold it.
pub fn settle(hit: &Hit, num: &Num, table_unit: i64) -> Option<(i64, i64, Vec<&'static str>)> {
    let (mut value, unit, scale) = num.money(table_unit)?;
    let mut notes = vec![];
    if (value < 0 && (hit.loss || !hit.item.minus)) || (num.loose && value != 0) {
        notes.push("sign");
    }
    if !hit.item.minus {
        value = value.abs();
    } else if hit.loss {
        value = -value.abs();
    }
    match scale {
        1_000 => notes.push("thousand"),
        1_000_000 => notes.push("million"),
        _ => {}
    }
    Some((value, unit, notes))
}

struct Segment {
    label: String,
    nums: Vec<Num>,
}

/// A line as labels with the numbers after them. Forms with two halves hold two of these on a line.
fn segments(text: &str) -> Vec<Segment> {
    let c: Vec<char> = text.chars().collect();
    let mut out: Vec<Segment> = vec![];
    let mut from = 0;
    for num in numbers(text).into_iter().filter(Num::cell) {
        let label: String = c[from..num.start.max(from)].iter().collect();
        from = num.end;
        match out.last_mut() {
            Some(last) if norm(&label).0.is_empty() => last.nums.push(num),
            _ => out.push(Segment { label, nums: vec![num] }),
        }
    }
    let label: String = c[from.min(c.len())..].iter().collect();
    if !norm(&label).0.is_empty() {
        out.push(Segment { label, nums: vec![] });
    }
    out
}

/// The number of the current year, and whether a person should look at which year it is.
fn pick<'a>(nums: &'a [Num], head: Option<&Head>) -> Option<(&'a Num, bool)> {
    let small = |n: &Num| n.all < 100 && n.decimals == 0 && !n.blank && !n.minus && n.own.is_none();
    let nums = match head {
        Some(h) if h.note_col && nums.len() > 1 + usize::from(h.both) && small(&nums[0]) => &nums[1..],
        Some(Head { note_col: true, both: false, .. }) if nums.len() == 2 && small(&nums[0]) => &nums[1..],
        _ => nums,
    };
    let Some(head) = head.filter(|h| h.both) else {
        let first = nums.first()?;
        return (!first.blank).then_some((first, nums.len() > 1));
    };
    let tabbed = nums.last().is_some_and(|n| n.col > 0);
    if let Some((current, last)) = head.cols.filter(|_| tabbed) {
        let own = |n: &&Num| if current < last { n.col >= current && n.col < last } else { n.col >= current };
        return nums.iter().filter(own).find(|n| !n.blank).map(|n| (n, false));
    }
    let (num, sure) = match nums.len() {
        0 => return None,
        1 => (&nums[0], false),
        2 => (&nums[usize::from(!head.current_first)], true),
        n => (&nums[if head.current_first { 0 } else { n / 2 }], false),
    };
    (!num.blank).then_some((num, !sure))
}

fn keep(all: &mut Vec<Found>, new: Found) {
    let Some(old) = all.iter_mut().find(|f| f.item == new.item) else { return all.push(new) };
    if old.away && !new.away {
        *old = new;
    } else if old.away == new.away && (old.value - new.value).abs() >= old.unit.max(new.unit) && !old.notes.contains(&"current") {
        old.notes.push("current");
    }
}

/// The amounts of the statements.
pub fn amounts(doc: &Doc) -> Vec<Found> {
    let mut all: Vec<Found> = vec![];
    let mut unsure: Vec<Found> = vec![];
    let mut labels: Vec<(usize, String)> = vec![];
    let mut rows: Vec<(usize, Vec<Num>)> = vec![];
    let mut net_open: Option<usize> = None;
    let mut put = |at: usize, named: usize, label: &str, nums: &[Num], unsure_year: bool| {
        let line = &doc.lines[at];
        let table = doc.lines[named].table;
        let Some(mut hit) = item_of(label) else { return };
        if hit.item.key == "capital"
            && matches!(norm(label).0.as_str(), "출자금" | "출자금총액" | "출자금합계")
            && !matches!(table, Position | Outline)
        {
            return;
        }
        let Some((num, year)) = pick(nums, line.head.as_ref()) else { return };
        let reserve = hit.item.key == "reserve" && norm(label).0 == "법정적립금";
        if reserve && table == Appropriation {
            hit.item = ITEMS.iter().find(|i| i.key == "reserve_put").unwrap_or(hit.item);
        }
        let Some((value, unit, mut notes)) = settle(&hit, num, line.unit) else { return };
        if year || unsure_year {
            notes.push("current");
        }
        let found = Found { named, away: hit.item.home != table, ..Found::new(hit.item.key, (value, unit), at, num.start, notes) };
        if reserve && !matches!(table, Position | Appropriation) {
            unsure.push(found);
        } else {
            keep(&mut all, found);
        }
    };
    for at in 0..=doc.lines.len() {
        let line = doc.lines.get(at).filter(|l| !matches!(l.table, Table::Business | Table::Meeting));
        if line.is_some_and(|l| l.text.trim().is_empty()) {
            continue;
        }
        let parts = line.map(|l| segments(&l.text)).unwrap_or_default();
        let bare = !parts.is_empty() && parts.iter().all(|s| !s.nums.is_empty() && norm(&s.label).0.is_empty());
        if bare {
            rows.push((at, parts.into_iter().flat_map(|s| s.nums).collect()));
            continue;
        }
        if !rows.is_empty() {
            for (label, row, nums, unsure_year) in pair(doc, &labels, &rows) {
                put(row, label.0, &label.1, &nums, unsure_year);
            }
            rows.clear();
            labels.clear();
        }
        let Some(line) = line else {
            labels.clear();
            continue;
        };
        for part in &parts {
            let (base, inner) = norm(&part.label);
            if part.nums.is_empty() {
                if item_of(&part.label).is_some_and(|h| h.item.key == "net") {
                    net_open = Some(at);
                }
            } else if base == "당기" && (net_open.is_some_and(|n| at - n <= 3) || inner.contains("당기순")) {
                put(at, at, "당기순손익", &part.nums[..1], false);
            } else if base != "전기" {
                put(at, at, &part.label, &part.nums, false);
            }
        }
        if parts.iter().all(|s| s.nums.is_empty()) {
            let quiet = title(&line.text).is_some() || head(&line.text).is_some() || printed_unit(&line.text).is_some();
            let column =
                matches!(norm(&line.text).0.as_str(), "" | "과목" | "계정과목" | "구분" | "금액" | "구분금액" | "과목금액" | "주석");
            if !quiet && !column {
                labels.push((at, line.text.clone()));
            }
        } else {
            labels.clear();
        }
    }
    for found in unsure {
        let known: Vec<i64> =
            all.iter().filter(|f| matches!(f.item, "reserve" | "reserve_put") && !f.notes.contains(&"which")).map(|f| f.value).collect();
        if known.len() == 2 || known.contains(&found.value) {
            continue;
        }
        for key in ["reserve", "reserve_put"] {
            let mut found = Found { item: key, ..found.clone() };
            found.notes.push("which");
            keep(&mut all, found);
        }
    }
    all
}

type Paired = ((usize, String), usize, Vec<Num>, bool);

/// Labels and numbers that a PDF put on lines of their own. Pairs them only when the counts leave one way to do it.
fn pair(doc: &Doc, labels: &[(usize, String)], rows: &[(usize, Vec<Num>)]) -> Vec<Paired> {
    let Some(last) = labels.last() else { return vec![] };
    let single = rows.iter().all(|r| r.1.len() == 1);
    let both = doc.lines[rows[0].0].head.as_ref().is_some_and(|h| h.both);
    if single && both {
        let joined: Vec<Num> = rows.iter().flat_map(|r| r.1.clone()).map(|n| Num { col: 0, ..n }).collect();
        return if labels.len() == 1 && rows.len() <= 2 {
            let first = doc.lines[rows[0].0].head.as_ref().is_some_and(|h| h.current_first);
            vec![(last.clone(), rows[if first { 0 } else { rows.len() - 1 }].0, joined, false)]
        } else {
            vec![]
        };
    }
    if labels.len() == rows.len() {
        return labels.iter().zip(rows).map(|(l, r)| (l.clone(), r.0, r.1.clone(), false)).collect();
    }
    if rows.len() == 1 || labels.len() == 1 {
        return vec![(last.clone(), rows[0].0, rows[0].1.clone(), rows.len() > 1)];
    }
    vec![]
}

// ---- people ----

/// Every label on the line with the first number after it and before the next label.
fn spread(text: &str, labels: &[(&str, &'static str)]) -> Vec<(&'static str, Option<Num>)> {
    let c: Vec<char> = text.chars().collect();
    let nums = numbers(&text.replace('(', "[").replace(')', "]"));
    let mut seen: Vec<(&'static str, usize)> = vec![];
    let mut i = 0;
    while i < c.len() {
        let free = i == 0 || !is_hangul(c[i - 1]);
        let hit = labels.iter().find(|(w, _)| {
            let end = i + w.chars().count();
            starts(&c, i, w) && (w.chars().count() > 1 || c.get(end).is_none_or(|c| !is_hangul(*c))) && !starts(&c, end, "등록")
        });
        match hit.filter(|_| free) {
            Some((w, key)) => {
                i += w.chars().count();
                seen.push((key, i));
            }
            None => i += 1,
        }
    }
    let ends: Vec<usize> = seen.iter().skip(1).map(|s| s.1).chain([c.len() + 1]).collect();
    seen.iter()
        .zip(ends)
        .map(|((key, from), to)| (*key, nums.iter().find(|n| n.start >= *from && n.start < to && n.count().is_some()).cloned()))
        .collect()
}

fn people(all: &mut Vec<Found>, item: &'static str, num: &Num, line: usize) {
    if let Some(value) = num.count().filter(|n| *n <= MOST_PEOPLE) {
        keep(all, Found::new(item, (value, 1), line, num.start, vec![]));
    }
}

/// Members and staff by kind.
pub fn counts(doc: &Doc) -> Vec<Found> {
    let mut all = vec![];
    let mut members_until = 0;
    let mut header: Option<(usize, Vec<&'static str>)> = None;
    for (at, line) in doc.lines.iter().enumerate() {
        if matches!(line.table, Table::Business | Position | Income | Appropriation) {
            continue;
        }
        let text = &line.text;
        let whole = tight(text);
        if whole.contains("조합원") && ["수", "현황", "구성"].iter().any(|w| whole.contains(w)) {
            members_until = at + 8;
        } else if whole.contains("직원현황") || whole.contains("직원수") {
            members_until = 0;
        }
        let found = spread(text, MEMBERS);
        let kinds = found.iter().filter(|f| !matches!(f.0, "members_total" | "members_staff")).count();
        let filled = found.iter().filter(|f| f.1.is_some()).count();
        if kinds >= 2 && filled == 0 {
            header = Some((at, found.iter().map(|f| f.0).collect()));
        } else if filled > 0 && (kinds >= 2 || (at <= members_until && !whole.contains("정규직"))) {
            found.iter().for_each(|(key, num)| num.iter().for_each(|n| people(&mut all, key, n, at)));
        }
        if let Some((from, keys)) = header.take_if(|h| at > h.0) {
            let nums: Vec<Num> = numbers(text).into_iter().filter(|n| n.count().is_some()).collect();
            if nums.len() == keys.len() {
                keys.iter().zip(&nums).for_each(|(key, num)| people(&mut all, key, num, at));
            } else if at < from + 3 {
                header = Some((from, keys));
            }
        }
        let staff = spread(text, STAFF);
        let has = |key: &str| staff.iter().any(|f| f.0 == key);
        if (has("staff_male") && has("staff_female")) || has("staff_temp") || has("staff_other") {
            staff.iter().for_each(|(key, num)| num.iter().for_each(|n| people(&mut all, key, n, at)));
        }
        let c: Vec<char> = text.chars().collect();
        let mut from = 0;
        for num in numbers(text) {
            let label: String = c[from..num.start.max(from)].iter().collect();
            from = num.end;
            let base = norm(cells(&label).last().unwrap_or(&"")).0;
            if let Some((key, _)) =
                COUNTS.iter().find(|(_, names)| names.contains(&base.as_str()) || names.contains(&norm(&label).0.as_str()))
            {
                people(&mut all, key, &num, at);
            }
        }
    }
    all
}

// ---- businesses ----

#[derive(Clone, Debug)]
pub struct Business {
    pub name: String,
    pub main: Option<bool>,
    pub plan: Option<i64>,
    pub done: Option<i64>,
    pub unit: i64,
    pub kind: Option<&'static str>,
    pub line: usize,
    pub at: usize,
    /// Its amounts are the sum of the cost lines under it.
    pub summed: bool,
}

/// Which of the two columns the numbers of a business table are, in order.
fn plan_done(text: &str) -> Vec<bool> {
    let t = tight(text);
    let first = |words: &[&str]| words.iter().filter_map(|w| t.find(w)).min();
    let mut cols: Vec<(usize, bool)> = first(&["예산", "계획"])
        .map(|at| (at, false))
        .into_iter()
        .chain(first(&["결산", "실적", "집행", "지출"]).map(|at| (at, true)))
        .collect();
    cols.sort_unstable();
    cols.into_iter().map(|c| c.1).collect()
}

/// What the words right before a number call it: false for the plan, true for the results, and where that word begins.
fn called(before: &str) -> Option<(bool, usize)> {
    if before.ends_with("  ") || before.contains('\t') {
        return None;
    }
    let mut t = before.trim_end_matches([' ', ':', '=', '(']);
    for tail in ["은", "는", "금액", "액"] {
        t = t.strip_suffix(tail).unwrap_or(t);
    }
    let words = [("예산", false), ("계획", false), ("결산", true), ("실적", true), ("집행", true), ("지출", true)];
    let (word, done) = words.into_iter().find(|(w, _)| t.ends_with(w))?;
    let at = t.len() - word.len();
    t[..at].chars().last().is_none_or(|c| !c.is_alphanumeric()).then(|| (done, t[..at].chars().count()))
}

/// 「방과후 교실: 예산 100원, 결산 90원」: how much is the name, and which numbers are the plan and the results.
struct Told {
    name: usize,
    plan: Option<usize>,
    done: Option<usize>,
}
fn told(text: &str, nums: &[Num], cols: &[bool]) -> Option<Told> {
    let c: Vec<char> = text.chars().collect();
    let (mut from, mut out) = (0, Told { name: 0, plan: None, done: None });
    for (n, num) in nums.iter().enumerate() {
        let before: String = c[from..num.start.max(from)].iter().collect();
        if let Some((done, at)) = called(&before) {
            if out.plan.or(out.done).is_none() {
                out.name = from + at;
            }
            (if done { &mut out.done } else { &mut out.plan }).get_or_insert(n);
        }
        from = num.end;
    }
    let both = out.plan.is_some() && out.done.is_some();
    // A name may end in such a word too. Under one column it is taken for the name, unless the amount says 원 or the word fits.
    let one = nums.len() == 1
        && match (cols, out.plan.or(out.done)) {
            (_, None) => false,
            ([], _) => true,
            ([only], _) => *only == out.done.is_some() || nums[0].own.is_some() || c.get(nums[0].end) == Some(&'원'),
            _ => false,
        };
    (both || one).then_some(out)
}

/// Whether words stand between the numbers: a sentence, not the columns of a table.
fn worded(text: &str, nums: &[Num]) -> bool {
    let c: Vec<char> = text.chars().collect();
    nums.windows(2).any(|w| {
        let between = tight(&c[w[0].end..w[1].start.max(w[0].end)].iter().collect::<String>());
        let rest = ["천원", "백만원", "원", "명", "인", "회", "건", "시간"].iter().find_map(|u| between.strip_prefix(u)).unwrap_or(&between);
        rest.chars().any(is_hangul)
    })
}

/// Without a leading 가. 1) (2) or ①.
fn unnumbered(name: &str) -> &str {
    let t = name.trim_start_matches(|c: char| ('①'..='⑳').contains(&c)).trim_start();
    let inner = t.strip_prefix('(').unwrap_or(t);
    let mark = inner.find(['.', ')']).filter(|at| {
        let m = &inner[..*at];
        (m.chars().count() == 1 && m.chars().all(|c| "가나다라마바사아자차카타파하".contains(c))) || ((1..=2).contains(&m.len()) && m.bytes().all(|b| b.is_ascii_digit()))
    });
    mark.map(|at| inner[at + 1..].trim_start()).filter(|r| r.starts_with(|c: char| c.is_alphabetic())).unwrap_or(t)
}

/// `side` settles what a lone column without a heading is.
pub fn businesses(doc: &Doc, side: &str) -> Vec<Business> {
    let mut all: Vec<Business> = vec![];
    let (mut kind, mut main, mut cols): (Option<&'static str>, Option<bool>, Vec<bool>) = (None, None, vec![]);
    let mut rows = 0;
    let mut open = false;
    let mut above = String::new();
    for (at, line) in doc.lines.iter().enumerate() {
        if line.table != Table::Business {
            (kind, main, open, rows) = (None, None, false, 0);
            cols.clear();
            continue;
        }
        let nums: Vec<Num> = numbers(&line.text).into_iter().filter(|n| n.blank || n.tail != Tail::Other).collect();
        let whole = tight(&line.text);
        if whole.is_empty() {
            continue;
        }
        if nums.is_empty() {
            if let Some(k) = section_type(&line.text) {
                (kind, main, open, rows) = (Some(k), None, false, 0);
            }
            let base = norm(&line.text).0;
            let base = SUMS.iter().find_map(|w| base.strip_suffix(w)).unwrap_or(&base).to_string();
            // A narrow cell breaks 지역 사업 into two lines.
            let joined = format!("{above}{base}");
            above.clone_from(&base);
            if let Some(name) = [&base, &joined].into_iter().find(|b| MAIN.contains(&b.as_str()) || OTHER.contains(&b.as_str())) {
                (main, open, rows) = (Some(MAIN.contains(&name.as_str())), false, 0);
            } else if !plan_done(&line.text).is_empty() {
                cols = plan_done(&line.text);
            }
            continue;
        }
        above.clear();
        let told = told(&line.text, &nums, &cols);
        if told.is_none() && worded(&line.text, &nums) {
            continue;
        }
        let label: String = line.text.chars().take(told.as_ref().map_or(nums[0].start, |t| t.name)).collect();
        let mut parts: Vec<&str> = cells(&label);
        let run = MAIN
            .iter()
            .chain(OTHER)
            .find_map(|w| Some((*w, after_label(parts[0], w).filter(|r| parts.len() == 1 && !norm(r).0.is_empty())?)));
        if let Some((word, rest)) = &run {
            parts = vec![word, rest];
        }
        if parts.len() > 1 {
            let head = norm(parts[0]).0;
            if MAIN.contains(&head.as_str()) || OTHER.contains(&head.as_str()) {
                (main, rows) = (Some(MAIN.contains(&head.as_str())), 0);
                parts.remove(0);
            }
        }
        let mut kept = parts[0];
        while let Some((name, cost)) = kept.rsplit_once(' ').filter(|p| COSTS.contains(&norm(p.1).0.as_str())) {
            kept = name;
            parts.push(cost);
        }
        let name = kept.trim_matches(|c: char| c.is_whitespace() || matches!(c, '-' | '·' | '•' | ':' | '*' | '○' | 'ㅇ' | '□' | '▪'));
        let name = unnumbered(name);
        let name = if told.is_some() { name.trim_end_matches([' ', ':', '(', ',', '-']) } else { name };
        let base = norm(name).0;
        if SUMS.contains(&base.as_str()) || MAIN.contains(&base.as_str()) || OTHER.contains(&base.as_str()) || whole.contains("비율") {
            if rows > 0 && base == "소계" {
                // The next group starts here; its own heading may come later or not at all.
                main = None;
            }
            open = false;
            continue;
        }
        let fixed = matches!(kind, Some("service" | "jobs"));
        if fixed && !matches!(base.as_str(), "취약계층" | "기타") {
            continue;
        }
        if base.is_empty() || (!COSTS.contains(&base.as_str()) && (item_of(name).is_some() || name.chars().count() > 80)) {
            continue;
        }
        let value = |n: &Num| {
            if n.blank { None } else { n.money(line.unit).map(|m| (m.0, m.1)).or_else(|| Some((n.count()?, 1))).filter(|v| v.0 >= 0) }
        };
        let (mut plan, mut done) = (None, None);
        match cols[..] {
            _ if let Some(t) = &told => (plan, done) = (t.plan.and_then(|n| value(&nums[n])), t.done.and_then(|n| value(&nums[n]))),
            [first, _] if nums.len() >= 2 => {
                (plan, done) = (value(&nums[0]), value(&nums[1]));
                if first {
                    std::mem::swap(&mut plan, &mut done);
                }
            }
            [only] => *(if only { &mut done } else { &mut plan }) = value(&nums[0]),
            [] if nums.len() >= 2 && side == "result" => (plan, done) = (value(&nums[0]), value(&nums[1])),
            [] if side == "approved" => plan = value(&nums[0]),
            [] => done = value(&nums[0]),
            _ => {}
        }
        let unit = plan.map_or(1, |p| p.1).min(done.map_or(i64::MAX, |d| d.1));
        let (plan, done) = (plan.map(|p| p.0), done.map(|d| d.0));
        let detail = COSTS.contains(&base.as_str());
        if detail {
            if let Some(last) = all.last_mut().filter(|b| open && b.summed) {
                let add = |a: Option<i64>, b: Option<i64>| {
                    a.map(|a| a.saturating_add(b.unwrap_or(0))).or(b).filter(|n| i128::from(*n) <= LARGEST)
                };
                (last.plan, last.done) = (add(last.plan, plan), add(last.done, done));
            }
            continue;
        }
        let summed = parts.iter().skip(1).any(|p| COSTS.contains(&norm(p).0.as_str()));
        let main = if fixed { Some(base == "취약계층") } else { main };
        let name = if fixed { base.clone() } else { squeeze(name) };
        all.push(Business { name, main, plan, done, unit, kind, line: at, at: nums[0].start, summed });
        (open, rows) = (true, rows + 1);
    }
    all
}

// ---- meetings ----

#[derive(Clone, Debug, Default)]
pub struct Meeting {
    pub kind: String,
    pub day: String,
    pub time: String,
    pub place: String,
    pub total: Option<i64>,
    pub present: Option<i64>,
    pub decided: String,
    pub note: String,
    pub plan_ok: bool,
    pub closing_ok: bool,
    pub line: usize,
    pub at: usize,
}

fn meeting_kind(text: &str) -> Option<&'static str> {
    let t = tight(text);
    if t.contains("대의원총회") {
        return Some("delegates");
    }
    match (t.find("총회"), t.find("이사회")) {
        (Some(g), Some(b)) => Some(if g < b { "general" } else { "board" }),
        (Some(_), None) => Some("general"),
        (None, Some(_)) => Some("board"),
        _ => None,
    }
}

fn regular(kind: &str, text: &str) -> String {
    let word = if text.contains("임시") {
        "special"
    } else if text.contains("정기") {
        "regular"
    } else {
        ""
    };
    if matches!(kind, "general" | "delegates") { word.into() } else { String::new() }
}

/// Whether the lines approve the plan and the closing of the fiscal year from `start` to `end`.
fn approvals<'a>(lines: impl Iterator<Item = &'a str>, day: &str, start: &str, end: &str) -> (bool, bool) {
    let (mut plan, mut closing) = (false, false);
    let after = day > end;
    for line in lines {
        let t = tight(line);
        if !["승인", "의결", "가결", "통과", "원안"].iter().any(|w| t.contains(w)) || t.contains("부결") {
            continue;
        }
        let ours = |otherwise: bool| {
            let years = years(line);
            if years.is_empty() { otherwise } else { years.iter().any(|y| start.starts_with(&y.to_string())) }
        };
        plan |= (t.contains("사업계획") || t.contains("예산")) && ours(!after);
        closing |= t.contains("결산") && ours(after);
    }
    (plan, closing)
}

/// How many were called and how many came.
fn attendance<'a>(lines: impl Iterator<Item = &'a str>) -> (Option<i64>, Option<i64>) {
    let (mut total, mut present) = (None, None);
    for line in lines {
        let c: Vec<char> = line.chars().collect();
        let nums = numbers(line);
        let mut from = 0;
        for (k, num) in nums.iter().enumerate() {
            let before = tight(&c[from..num.start.max(from)].iter().collect::<String>());
            let after = tight(&c[num.end..nums.get(k + 1).map_or(c.len(), |n| n.start.max(num.end))].iter().collect::<String>());
            from = num.end;
            let labelled = c[..num.start].iter().rev().find(|c| **c != ' ').is_some_and(|c| *c == ':' || *c == '\t');
            let Some(n) = num.count().filter(|_| num.tail == Tail::Count || labelled) else { continue };
            let after = after.trim_start_matches(['명', '인']);
            let came = |t: &str| (t.contains("참석") || t.contains("출석")) && !t.contains("대상");
            if after.starts_with('중') {
                total = total.or(Some(n));
            } else if came(&before) || ["참석", "출석", "이참석", "이출석"].iter().any(|w| after.starts_with(w)) {
                present = present.or(Some(n));
            } else if ["재적", "총", "전체", "조합원", "대의원", "임원", "이사", "회원", "대상"].iter().any(|w| before.contains(w))
                && !before.contains("위임")
            {
                total = total.or(Some(n));
            }
        }
        if total.is_some() && present.is_some() {
            break;
        }
    }
    (total, present)
}

/// Meetings of a set of minutes. What was decided is left empty: a rule cannot sum it up.
pub fn minutes(doc: &Doc, start: &str, end: &str) -> Vec<Meeting> {
    let heads: Vec<usize> = (0..doc.lines.len())
        .filter(|i| {
            let base = norm(&doc.lines[*i].text).0;
            (base.ends_with("의사록") || base.ends_with("회의록")) && base.chars().count() <= 30
        })
        .collect();
    let from = if heads.is_empty() { vec![0] } else { heads };
    let mut out = vec![];
    for (k, first) in from.iter().enumerate() {
        let last = from.get(k + 1).copied().unwrap_or(doc.lines.len());
        let block = &doc.lines[*first..last];
        let texts = || block.iter().map(|l| l.text.as_str());
        let labelled = block.iter().position(|l| {
            fact(&l.text, &["일시", "개최일시", "회의일시", "개최일", "일자", "개최일자"]).is_some_and(|v| !dates(&v).is_empty())
        });
        let Some(at) = labelled.or_else(|| block.iter().position(|l| !dates(&l.text).is_empty())) else { continue };
        let line = &block[at].text;
        let (day, begins, ends) = dates(line).swap_remove(0);
        let kind = texts().take(6).find_map(meeting_kind).unwrap_or("other");
        let (total, present) = attendance(texts());
        let (plan_ok, closing_ok) = approvals(texts(), &day, start, end);
        let gathered = matches!(kind, "general" | "delegates");
        out.push(Meeting {
            kind: kind.into(),
            time: clock(&line.chars().skip(ends).collect::<String>()),
            day,
            place: texts().find_map(|t| fact(t, &["장소", "개최장소", "회의장소"])).unwrap_or_default(),
            total,
            present: present.filter(|p| total.is_none_or(|t| *p <= t)),
            decided: String::new(),
            note: regular(kind, &texts().take(3).collect::<String>()),
            plan_ok: gathered && plan_ok,
            closing_ok: gathered && closing_ok,
            line: first + at,
            at: begins,
        });
    }
    out
}

/// Rows of the activity report: a day, the place, how many were called, how many came, what was decided.
pub fn activity(doc: &Doc, start: &str, end: &str) -> Vec<Meeting> {
    let mut kind: Option<&'static str> = None;
    let mut out = vec![];
    for (at, line) in doc.lines.iter().enumerate() {
        let base = norm(&line.text).0;
        match base.as_str() {
            "총회" | "조합원총회" => kind = Some("general"),
            "대의원총회" => kind = Some("delegates"),
            "이사회" => kind = Some("board"),
            "기타" if kind.is_some() => kind = Some("other"),
            _ if !matches!(line.table, Table::Meeting | Table::None) => kind = None,
            _ => {}
        }
        let Some((day, begins, ends)) = dates(&line.text).into_iter().next().filter(|d| line.text.chars().take(d.1).all(|c| !is_hangul(c)))
        else {
            continue;
        };
        let Some(kind) = kind else { continue };
        let rest: String = line.text.chars().skip(ends).collect();
        let c: Vec<char> = rest.chars().collect();
        let alone = |n: &Num| n.count().is_some() && (n.start == 0 || c[n.start - 1].is_whitespace());
        let nums: Vec<Num> = numbers(&rest).into_iter().filter(alone).collect();
        let [total, present, ..] = &nums[..] else { continue };
        let after: String = c[present.end..].iter().collect::<String>().trim_start().trim_start_matches(['명', '인']).trim().into();
        let time = clock(&c[..total.start].iter().collect::<String>());
        let before = squeeze(&c[..total.start].iter().collect::<String>());
        // The place is what is left of the first cell once the time is gone.
        let place = before
            .split(' ')
            .filter(|w| !matches!(*w, "오전" | "오후") && (clock(w).is_empty()) && !w.trim_matches(['(', ')']).is_empty())
            .filter(|w| !(w.len() <= 5 && w.starts_with('(') && w.ends_with(')')) && !w.ends_with('분'))
            .collect::<Vec<_>>()
            .join(" ");
        let (plan_ok, closing_ok) = approvals([after.as_str()].into_iter(), &day, start, end);
        let gathered = matches!(kind, "general" | "delegates");
        let last = after.split_whitespace().last().unwrap_or_default().to_string();
        let noted = gathered && matches!(last.as_str(), "정기" | "임시" | "정기총회" | "임시총회");
        out.push(Meeting {
            kind: kind.into(),
            day,
            time,
            place,
            total: total.count(),
            present: present.count().filter(|p| total.count().is_none_or(|t| *p <= t)),
            note: if noted { regular(kind, &last) } else { String::new() },
            decided: squeeze(if noted { after.trim_end().trim_end_matches(last.as_str()) } else { &after }),
            plan_ok: gathered && plan_ok,
            closing_ok: gathered && closing_ok,
            line: at,
            at: begins,
        });
    }
    out
}

// ---- basic facts ----

pub struct Fact {
    pub key: &'static str,
    pub value: String,
    pub line: usize,
}

/// What stands after `label` when the cell starts with it.
fn after_label(cell: &str, label: &str) -> Option<String> {
    // Only a bullet or a number may come first.
    let mut rest = &cell[cell.char_indices().take(12).find(|c| is_hangul(c.1))?.0..];
    for want in label.chars() {
        rest = rest.trim_start_matches([' ', '·', 'ㆍ', '/']).strip_prefix(want)?;
    }
    while rest.starts_with('(') {
        rest = rest.find(')').map_or("", |at| &rest[at + 1..]);
    }
    (rest.is_empty() || rest.starts_with([' ', ':'])).then(|| squeeze(rest.trim_start_matches([' ', ':'])))
}

/// A row of a form that lost its columns: 조합명 … 업종 …. Parted again before each label it knows.
fn form_cells(cell: &str) -> Vec<&str> {
    let label = |text: &str| FACTS.iter().find(|f| f.1.iter().any(|l| after_label(text, l).is_some())).map(|f| f.0);
    if !matches!(label(cell), Some(key) if !matches!(key, "purpose" | "targets" | "organs")) {
        return vec![cell];
    }
    let mut out = vec![];
    let mut from = 0;
    // A row of a form holds a few labels, so a long line is not searched to its end.
    for (at, _) in cell.match_indices(' ').take(60) {
        if cell[at + 1..].starts_with(is_hangul) && label(&cell[at + 1..]).is_some() {
            out.push(&cell[from..at]);
            from = at + 1;
        }
    }
    out.push(&cell[from..]);
    out
}

/// The value beside one of the labels, in the same cell or the next.
fn fact(text: &str, labels: &[&str]) -> Option<String> {
    beside(&form(text), labels)
}

fn form(text: &str) -> Vec<&str> {
    cells(text).into_iter().take(60).flat_map(form_cells).collect()
}

fn beside(cells: &[&str], labels: &[&str]) -> Option<String> {
    let is_label = |cell: &str| FACTS.iter().flat_map(|f| f.1).any(|l| after_label(cell, l).is_some_and(|v| v.is_empty()));
    cells.iter().enumerate().find_map(|(i, cell)| {
        let value = labels.iter().filter_map(|l| after_label(cell, l)).min_by_key(|v| v.chars().count())?;
        let value =
            if value.is_empty() { squeeze(cells.get(i + 1).filter(|c| !is_label(c))?.trim_start_matches([':', ' '])) } else { value };
        Some(value).filter(|v| !v.is_empty())
    })
}

fn ticked(text: &str, word: &str) -> bool {
    let t = tight(text);
    t.find(word).is_some_and(|at| {
        let before = &t[..at];
        before.ends_with(['■', '☑', '✓', '✔', '√'])
            || ["[v]", "[V]", "[√]", "[O]", "[o]", "[○]", "[●]", "[✓]", "[✔]", "[x]", "[X]"].iter().any(|b| before.ends_with(b))
    })
}

/// The business number as ten digits.
pub fn bizno(value: &str) -> Option<String> {
    let c: Vec<char> = value.chars().collect();
    (0..c.len()).find_map(|i| {
        let run: String = c[i..].iter().take_while(|c| c.is_ascii_digit() || **c == '-').collect();
        let digits: String = run.chars().filter(char::is_ascii_digit).collect();
        (digits.len() == 10 && (i == 0 || !(c[i - 1].is_ascii_digit() || c[i - 1] == '-'))).then_some(digits)
    })
}

pub fn facts(doc: &Doc) -> Vec<Fact> {
    let mut out: Vec<Fact> = vec![];
    for (at, line) in doc.lines.iter().enumerate() {
        let text = line.text.as_str();
        let mut put = |key: &'static str, value: String| {
            if !value.is_empty() && !out.iter().any(|f| f.key == key) {
                out.push(Fact { key, value, line: at });
            }
        };
        let general = ["조합원총회", "조합원(회원)총회"].iter().any(|w| ticked(text, w));
        let boxes: Vec<&str> = [("general", general), ("delegates", ticked(text, "대의원총회")), ("board", ticked(text, "이사회"))]
            .iter()
            .filter(|b| b.1)
            .map(|b| b.0)
            .collect();
        put("organs", boxes.join(","));
        let row = form(text);
        let named = |labels: &[&str]| row.iter().any(|cell| labels.iter().any(|l| after_label(cell, l).is_some()));
        for (key, labels) in FACTS.iter().filter(|f| named(f.1)) {
            let Some(value) = beside(&row, labels) else { continue };
            let whole = tight(&value);
            let value = match *key {
                "founded" => dates(&value).into_iter().next().map(|d| d.0).unwrap_or_default(),
                "bizno" => bizno(&value).unwrap_or_default(),
                "phone" => value
                    .chars()
                    .take_while(|c| c.is_ascii_digit() || matches!(c, '-' | ' ' | ')' | '(' | '+' | '.'))
                    .collect::<String>()
                    .trim()
                    .to_string(),
                "organs" if !text.contains('[') => {
                    let all = [
                        ("general", whole.replace("대의원총회", "").contains("총회")),
                        ("delegates", whole.contains("대의원총회")),
                        ("board", whole.contains("이사회")),
                    ];
                    all.iter().filter(|o| o.1).map(|o| o.0).collect::<Vec<_>>().join(",")
                }
                "organs" => String::new(),
                "targets" => {
                    let mut all: Vec<&str> = vec![];
                    TARGETS
                        .iter()
                        .filter(|(w, k)| whole.contains(w) && !all.contains(k))
                        .map(|t| t.1)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .for_each(|k| {
                            if !all.contains(&k) {
                                all.push(k)
                            }
                        });
                    all.join(",")
                }
                // A label with only tick boxes or an empty form beside it.
                _ if !value.chars().any(is_word) => String::new(),
                "purpose" if value.chars().count() < 8 => String::new(),
                _ => value,
            };
            put(key, value);
        }
        // Articles of association say these in sentences.
        let whole = squeeze(text);
        if whole.starts_with('제') && whole.contains("조(목적)") {
            put("purpose", whole.split_once("(목적)").map(|p| p.1.trim().to_string()).unwrap_or_default());
        }
        if let Some((_, name)) = whole.split_once("명칭은 ") {
            let end = ["이라 한다", "라 한다", "이라고 한다", "로 한다", "으로 한다"].iter().filter_map(|w| name.find(w)).min();
            put("name", end.map(|e| name[..e].trim().trim_matches(['"', '“', '”', '‘', '’', '\'']).to_string()).unwrap_or_default());
        }
    }
    out
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric()
}

pub struct Officer {
    pub post: &'static str,
    pub name: String,
    pub career: String,
    pub employee: bool,
    pub line: usize,
}

/// People listed as officers. An address or a registration number on the line is never taken over.
pub fn officers(doc: &Doc) -> Vec<Officer> {
    let mut out: Vec<Officer> = vec![];
    let mut until = 0;
    for (at, line) in doc.lines.iter().enumerate() {
        let whole = tight(&line.text);
        if whole.contains("임원현황") || whole.contains("임원에관한사항") || (whole.contains("직위") && whole.contains("성명"))
        {
            until = at + 25;
        }
        let text = squeeze(&line.text.replace("임원 현황", " ").replace("임원현황", " "));
        let registered = crate::mask::has_rrn(&line.text);
        let first = text.trim_start_matches(|c: char| !is_hangul(c));
        const POSTS: &[(&str, &str)] = &[
            ("부이사장", "director"),
            ("이사장", "chair"),
            ("회장", "chair"),
            ("상임이사", "director"),
            ("전무이사", "director"),
            ("이사", "director"),
            ("감사", "auditor"),
        ];
        let Some((word, post)) = POSTS.iter().find(|(w, _)| first.starts_with(w)) else { continue };
        let rest = &first[word.len()..];
        if !rest.starts_with([' ', ':']) || !(at < until || registered || rest.trim_start().starts_with(':')) {
            continue;
        }
        let rest = rest.trim_start_matches([' ', ':']);
        let name: String = rest.chars().take_while(|c| is_hangul(*c)).collect();
        if !(2..=5).contains(&name.chars().count())
            || ["보고", "회의", "선출", "선임", "의견", "직무", "보고서"].contains(&name.as_str())
            || rest[name.len()..].starts_with(|c: char| c.is_ascii_digit())
        {
            continue;
        }
        let yes = |c: &str| matches!(tight(c).as_str(), "겸직" | "예" | "여" | "O" | "○" | "Y" | "해당" | "[√]" | "[v]");
        let no = |c: &str| {
            matches!(
                tight(c).as_str(),
                "비겸직" | "미겸직" | "겸직아님" | "아니오" | "아니요" | "부" | "X" | "×" | "N" | "-" | "없음" | "해당없음" | "[]"
            )
        };
        let parts = cells(&line.text);
        let run = rest[name.len()..].trim();
        let after: Vec<&str> = match parts.iter().position(|p| p.ends_with(name.as_str())) {
            Some(k) => parts[k + 1..].to_vec(),
            // One space between the columns: only a last word that answers the question about the job can be told apart.
            None => match run.rsplit_once(' ') {
                Some((career, last)) if yes(last) || no(last) => vec![career, last],
                _ => vec![run],
            },
        };
        let career =
            if registered { String::new() } else { after.iter().find(|c| !yes(c) && !no(c)).map(|c| squeeze(c)).unwrap_or_default() };
        let employee = after.last().is_some_and(|c| yes(c));
        if !out.iter().any(|o| o.name == name && o.post == *post) {
            out.push(Officer { post, name, career, employee, line: at });
        }
    }
    out
}

/// Days and what happened, from under the heading of the history.
pub fn history(doc: &Doc) -> Vec<(String, String, usize)> {
    let mut out = vec![];
    let mut misses = 9;
    for (at, line) in doc.lines.iter().enumerate() {
        let whole = tight(&line.text);
        if whole.contains("연혁") {
            misses = 0;
        }
        if misses > 2 || whole.is_empty() {
            continue;
        }
        match dates(&line.text).into_iter().next() {
            Some((day, _, end)) => {
                let body = squeeze(line.text.chars().skip(end).collect::<String>().trim_start_matches([' ', ':', '\t', '-']));
                if !body.is_empty() {
                    out.push((day, body.chars().take(200).collect(), at));
                }
                misses = 0;
            }
            None => misses += 1,
        }
    }
    out
}

// ---- samples ----

/// The closing report and the budget of a made-up cooperative, in the words of the statutory forms.
pub const SAMPLE: &str = "\
사업결산 보고서
[ √ ] 사회적협동조합

조직 개요
조합명(연합회명)  햇살마루 사회적협동조합
출자금  20,000,000 원
조합원(회원) 수
생산자( 4 ) 소비자( 12 ) 직원( 3 ) 자원봉사자( 5 ) 후원자( 2 ) 합계( 26 ) 명

① 재무상태표  (단위: 원)
구  분  금  액
자 산 총 계  75,000,000
부 채 총 계  30,000,000
Ⅰ. 자본금
  - 조합원출자금  20,000,000
Ⅴ. 이익잉여금 또는 결손금
  - 법정적립금  6,000,000
자 본 총 계  45,000,000

② 손익계산서  (단위: 원)
구  분  금  액
Ⅰ. 매출액  120,000,000
Ⅱ. 매출원가  70,000,000
Ⅲ. 매출총손익  50,000,000
Ⅳ. 판매비와관리비  56,000,000
Ⅴ. 영업손익  △6,000,000
Ⅵ. 영업외수익  12,000,000
Ⅶ. 영업외비용  1,000,000
Ⅷ. 법인세차감전손익  5,000,000
Ⅸ. 법인세등  500,000
Ⅹ. 당기순손익  4,500,000

③ 이익잉여금 처분계산서  (단위: 원)
Ⅰ. 미처분이익잉여금  4,000,000
  1. 전기이월 미처분이익잉여금  (500,000)
  2. 당기순이익  4,500,000
Ⅱ. 이익잉여금 처분액  1,000,000
  1. 법정적립금  1,000,000
Ⅲ. 차기이월 미처분이익잉여금  3,000,000

④ 사업계획·예산  (단위: 원)
구  분  해당 연도 예산
[주 사업]
동네 반찬 나눔  40,000,000
마을 부엌 운영  14,000,000
[기타 사업]
반찬 판매  70,000,000
교육과 홍보  4,000,000
총 계  128,000,000
";

const BOOK: &str = "\
재무상태표  (단위: 원)
과목  당기  전기
자산총계  75,000,000  68,200,000
부채총계  30,000,000  27,700,000
조합원출자금  20,000,000  20,000,000
법정적립금  6,000,000  6,000,000
자본총계  45,000,000  40,500,000

손익계산서  (단위: 원)
과목  당기  전기
Ⅰ. 매출액  120,000,000  111,000,000
Ⅱ. 매출원가  70,000,000  65,000,000
Ⅲ. 매출총이익  50,000,000  46,000,000
Ⅳ. 판매비와관리비  56,000,000  54,000,000
Ⅴ. 영업손실  6,000,000  8,000,000
Ⅵ. 영업외수익  12,000,000  8,500,000
Ⅶ. 영업외비용  1,000,000  1,000,000
Ⅷ. 법인세비용차감전순이익(손실)  5,000,000  (500,000)
Ⅸ. 법인세비용  650,000  -
Ⅹ. 당기순이익(손실)  4,350,000  (500,000)

이익잉여금 처분계산서  (단위: 원)
과목  당기  전기
Ⅰ. 미처분이익잉여금  3,850,000  (500,000)
  1. 전기이월 미처분이익잉여금  (500,000)  -
  2. 당기순이익(손실)  4,350,000  (500,000)
Ⅱ. 이익잉여금 처분액
  1. 법정적립금  1,000,000  -
";

const RESULT: &str = "\
주 사업 사업비 지출 내역
지역사업형
구분\t사업명\t해당 연도 예산\t해당 연도 결산
총계\t\t128,000,000\t126,000,000
주 사업\t동네 반찬 나눔\t40,000,000\t38,000,000
\t마을 부엌 운영\t14,000,000\t12,400,000
소계\t\t54,000,000\t50,400,000
기타 사업\t반찬 판매\t70,000,000\t71,600,000
\t교육과 홍보\t4,000,000\t4,000,000
소계\t\t74,000,000\t75,600,000
";

const MINUTES: &str = "\
제5차 정기총회 의사록

일시: 2026년 1월 25일 오후 2시
장소: 마을 부엌 2층
재적 조합원 26명 중 18명 참석

제1호 의안 2025년도 결산보고서 승인의 건
 의장이 결산보고서와 감사 의견을 설명하고 참석자 전원의 찬성으로 원안대로 승인하다.
제2호 의안 잉여금 처분의 건
 법정적립금 1,000,000원을 적립하고 나머지는 다음 해로 넘기기로 의결하다.
";

const ROSTER: &str = "\
조합원번호\t성명\t조합원 유형\t가입일\t탈퇴일\t출자금
1\t한가온\t생산자\t2021-03-05\t\t3,000,000
2\t서도담\t소비자\t2021-03-05\t\t1,000,000
3\t윤새론\t직원\t2021-06-14\t\t500,000
4\t문이든\t자원봉사자\t2022-01-10\t\t300,000
5\t노해밀\t후원자\t2022-04-02\t\t2,000,000
6\t구슬아\t소비자\t2022-09-19\t2024-08-31\t500,000
7\t임도울\t소비자\t2023-02-27\t\t700,000
8\t백나래\t생산자\t2023-11-08\t\t1,500,000
";

const PAPERS: &str = "\
협동조합명: 햇살마루 사회적협동조합
설립연월일: 2021년 3월 5일
업종: 음식점업
업태: 도시락, 반찬
사업자등록번호: 000-00-00000
인가번호: 제2099-0000호
주소: 가온시 햇살로 12
연락처: 000-0000-0000
설립목적: 이웃이 함께 만든 음식으로 마을의 돌봄 공백을 채운다.
의사결정기구: 조합원 총회, 이사회
서비스·고용 대상: 저소득자, 고령자

조직 연혁
2021-03-05  설립 인가를 받고 등기를 마침
2022-05-02  마을 부엌을 열고 반찬 나눔을 시작함

임원 현황
직위  성명  경력  직원 겸직
이사장  한가온  마을 부엌 운영 6년  겸직
이사  서도담  조리 경력 10년  비겸직
이사  윤새론  지역 돌봄 활동 5년  비겸직
이사  문이든  식자재 구매 8년  비겸직
감사  노해밀  회계 실무 7년  비겸직

직원 현황
성별  남성 1명  여성 3명  계 4명
고용형태  정규직 3명  비정규직 1명  계 4명
취약계층 고용  취약계층 2명  비취약계층 2명  계 4명
";

/// The example text for a source. Empty for a source that is not read.
pub fn sample(side: &str) -> &'static str {
    match side {
        "approved" => SAMPLE,
        "book" => BOOK,
        "result" => RESULT,
        "minutes" => MINUTES,
        "roster" => ROSTER,
        "papers" => PAPERS,
        _ => "",
    }
}
