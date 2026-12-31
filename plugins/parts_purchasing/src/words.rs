//! Numbers, units, days and lead times in texts other people wrote. Every function takes what it needs, today included.
use chrono::{Datelike, Days, NaiveDate};

/// A decimal number without a rounding error: `v / 10^4`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Dec(pub i128);

const ONE: i128 = 10_000;

impl Dec {
    /// Of a plain text such as `-1234.5`. More than four decimals are none of ours.
    pub fn of(text: &str) -> Option<Dec> {
        let (minus, t) = text.strip_prefix('-').map_or((false, text), |t| (true, t));
        let (whole, part) = t.split_once('.').unwrap_or((t, ""));
        let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
        if whole.is_empty() || whole.len() > 18 || part.len() > 4 || !digits(whole) || !digits(part)
        {
            return None;
        }
        let v = whole.parse::<i128>().ok()? * ONE + format!("{part:0<4}").parse::<i128>().ok()?;
        Some(Dec(if minus { -v } else { v }))
    }

    pub fn text(self) -> String {
        let (n, sign) = (self.0.abs(), if self.0 < 0 { "-" } else { "" });
        let part = format!("{:04}", n % ONE);
        let part = part.trim_end_matches('0');
        format!(
            "{sign}{}{}{part}",
            n / ONE,
            if part.is_empty() { "" } else { "." }
        )
    }

    /// Rounded away from zero to `digits` decimals, as a whole number of the smallest unit.
    pub fn minor(self, digits: u32) -> i64 {
        let step = 10i128.pow(4 - digits.min(4));
        let n = (self.0.abs() + step / 2) / step;
        i64::try_from(if self.0 < 0 { -n } else { n }).unwrap_or(0)
    }

    pub fn times(self, other: Dec) -> Dec {
        let p = self.0 * other.0;
        let n = (p.abs() + ONE / 2) / ONE;
        Dec(if p < 0 { -n } else { n })
    }
}

/// The same characters for the full-width digits and marks of East Asian texts. Keeps the number of characters.
fn narrow(c: char) -> char {
    match c {
        '０'..='９' | 'Ａ'..='Ｚ' | 'ａ'..='ｚ' => {
            char::from_u32(c as u32 - 0xFEE0).unwrap_or(c)
        }
        '．' => '.',
        '，' => ',',
        '－' | '−' | '–' | '—' | '‐' | '‑' => '-',
        '～' | '〜' | '∼' => '~',
        '：' => ':',
        '／' => '/',
        '％' => '%',
        '（' => '(',
        '）' => ')',
        '\u{a0}' | '\u{202f}' | '\u{2009}' | '\u{3000}' => ' ',
        _ => c,
    }
}

/// A number as it stands in a text, with each way it can be meant: `1.234` is 1.234 or 1234.
#[derive(Debug, Clone, PartialEq)]
pub struct Num {
    pub at: usize,
    pub end: usize,
    raw: String,
    pub ways: Vec<String>,
}

/// Without leading zeros, and without zeros at the end of the decimals.
pub fn plain(whole: &str, part: &str) -> String {
    let (whole, part) = (whole.trim_start_matches('0'), part.trim_end_matches('0'));
    format!(
        "{}{}{part}",
        if whole.is_empty() { "0" } else { whole },
        if part.is_empty() { "" } else { "." }
    )
}

fn grouped(parts: &[&str]) -> bool {
    parts.len() > 1
        && !parts[0].is_empty()
        && parts[0].len() <= 3
        && parts[1..].iter().all(|p| p.len() == 3)
}

fn ways(raw: &str) -> Vec<String> {
    let mut out = vec![];
    let mut add = |s: String| {
        if !out.contains(&s) {
            out.push(s);
        }
    };
    let marks: Vec<char> = raw.chars().filter(|c| !c.is_ascii_digit()).collect();
    let mut kinds = marks.clone();
    kinds.dedup();
    match kinds.as_slice() {
        [] => add(plain(raw, "")),
        // One kind of mark, once: decimals, or thousands when three digits follow.
        [m] if marks.len() == 1 => {
            let (a, b) = raw.split_once(*m).unwrap_or((raw, ""));
            let thousands = grouped(&[a, b]) && !a.starts_with('0');
            if thousands && *m != '.' {
                add(plain(&format!("{a}{b}"), ""));
            }
            if matches!(m, '.' | ',') {
                add(plain(a, b));
            }
            if thousands {
                add(plain(&format!("{a}{b}"), ""));
            }
        }
        [m] => {
            if grouped(&raw.split(*m).collect::<Vec<_>>()) {
                add(plain(&raw.replace(*m, ""), ""));
            }
        }
        // Thousands first, decimals last.
        [m, d] if marks.iter().filter(|c| *c == d).count() == 1 && matches!(d, '.' | ',') => {
            let (a, b) = raw.rsplit_once(*d).unwrap_or((raw, ""));
            if grouped(&a.split(*m).collect::<Vec<_>>()) {
                add(plain(&a.replace(*m, ""), b));
            }
        }
        _ => {}
    }
    out
}

/// What East Asian texts put behind a number instead of zeros.
fn big(c: char) -> Option<i128> {
    match c {
        '천' | '千' => Some(1_000),
        '만' | '万' | '萬' => Some(10_000),
        '억' | '億' | '亿' => Some(100_000_000),
        _ => None,
    }
}

pub fn numbers(text: &str) -> Vec<Num> {
    let c: Vec<(usize, char)> = text.char_indices().map(|(i, c)| (i, narrow(c))).collect();
    let place = |i: usize| c.get(i).map_or(text.len(), |x| x.0);
    let digit = |i: usize| c.get(i).is_some_and(|x| x.1.is_ascii_digit());
    let mut out: Vec<Num> = vec![];
    let mut i = 0;
    while i < c.len() {
        if !digit(i) {
            i += 1;
            continue;
        }
        let from = i;
        while digit(i) || (matches!(c.get(i), Some((_, '.' | ',' | '\''))) && digit(i + 1)) {
            i += 1;
        }
        // `1 234,50`: a space parts thousands only where decimals end the number, else two numbers may stand side by side.
        if i - from <= 3 && c[from..i].iter().all(|x| x.1.is_ascii_digit()) {
            let mut j = i;
            while c.get(j).is_some_and(|x| x.1 == ' ')
                && digit(j + 1)
                && digit(j + 2)
                && digit(j + 3)
                && !digit(j + 4)
            {
                j += 4;
            }
            if j > i
                && matches!(c.get(j), Some((_, ',' | '.')))
                && digit(j + 1)
                && digit(j + 2)
                && !digit(j + 3)
            {
                i = j + 3;
            }
        }
        let raw: String = c[from..i].iter().map(|x| x.1).collect();
        let mut ways = ways(&raw);
        if let Some((_, m)) = c.get(i)
            && let (Some(times), Some(n)) = (big(*m), ways.first().and_then(|w| Dec::of(w)))
        {
            i += 1;
            ways = vec![Dec(n.0 * times).text()];
        }
        out.push(Num {
            at: place(from),
            end: place(i),
            raw,
            ways,
        });
    }
    // 3만 5천 is one number.
    let mut k = 1;
    while k < out.len() {
        let (a, b) = (&out[k - 1], &out[k]);
        let value = |n: &Num| Dec::of(n.ways.first()?).map(|d| d.0);
        let ends = |n: &Num| text[..n.end].chars().next_back().and_then(big);
        if let (Some(x), Some(y), Some(times)) = (value(a), value(b), ends(a))
            && text[a.end..b.at].chars().all(|c| narrow(c) == ' ')
            && y < times * ONE
        {
            out[k - 1] = Num {
                at: a.at,
                end: b.end,
                raw: String::new(),
                ways: vec![Dec(x + y).text()],
            };
            out.remove(k);
        } else {
            k += 1;
        }
    }
    out
}

/// Does this text write decimals with a comma?
pub fn comma_decimals(text: &str) -> bool {
    numbers(text).iter().any(|n| {
        let part = n.raw.rsplit_once(',').map(|x| x.1.len());
        part.is_some_and(|len| len < 3) && !n.raw.contains('\'')
    })
}

impl Num {
    /// The one way it is most likely meant.
    pub fn value(&self, comma: bool) -> String {
        let last = if comma && self.raw.matches('.').count() == 1 && !self.raw.contains(',') {
            self.ways.last()
        } else {
            self.ways.first()
        };
        last.cloned().unwrap_or_default()
    }
}

/// Is this number written somewhere in the text, whatever marks it is written with?
pub fn holds(numbers: &[Num], value: &str) -> bool {
    let v = value.trim_start_matches('-');
    numbers.iter().any(|n| n.ways.iter().any(|w| w == v))
}

/// A number a model or a cell gave, as plain text: `1,234.50` → `1234.5`.
pub fn number(text: &str, comma: bool) -> Option<String> {
    let t = text.trim();
    let minus = t.starts_with(['-', '−']) || (t.starts_with('(') && t.ends_with(')'));
    let found = numbers(t);
    let [one] = found.as_slice() else { return None };
    let v = one.value(comma);
    (!v.is_empty()).then(|| {
        if minus && v != "0" {
            format!("-{v}")
        } else {
            v
        }
    })
}

/// Letters and digits only, in one case: what is left of a part number however it is written.
pub fn bare(text: &str) -> String {
    text.chars()
        .map(narrow)
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// How alike two names are, from 0 to 100, by their pairs of letters.
pub fn alike(a: &str, b: &str) -> u32 {
    let (a, b) = (bare(a), bare(b));
    if a.is_empty() || b.is_empty() {
        return 0;
    }
    if a == b {
        return 100;
    }
    let pairs = |s: &str| {
        let c: Vec<char> = s.chars().collect();
        c.windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>()
    };
    let (x, mut y) = (pairs(&a), pairs(&b));
    let all = x.len() + y.len();
    let same = x
        .iter()
        .filter(|p| {
            y.iter()
                .position(|q| q == *p)
                .map(|i| y.swap_remove(i))
                .is_some()
        })
        .count();
    (200 * same).checked_div(all).unwrap_or(0) as u32
}

// ---------- units ----------
const UNITS: &[(&str, &str)] = &[
    (
        "PCE",
        "pce pcs pc piece pieces pièce pièces pza pzas pieza piezas pç pçs peça peças",
    ),
    (
        "EA",
        "ea each eas 개 개입 個 个 件 只 点 unidad unidades unidade unidades unité unités ud uds und unid",
    ),
    (
        "SET",
        "set sets 세트 셋트 셋 セット 套 组 juego juegos jeu jeux jogo jogos",
    ),
    (
        "BX",
        "bx box boxes 박스 상자 箱 盒 caja cajas boîte boîtes caixa caixas",
    ),
    ("KGM", "kg kgs kgm 킬로 キロ 公斤 千克"),
    (
        "LTR",
        "l ltr ltrs lt liter liters litre litres 리터 リットル 升 litro litros",
    ),
    (
        "MTR",
        "m mtr mtrs meter meters metre metres 미터 メートル 米 metro metros mètre mètres",
    ),
    (
        "PR",
        "pr prs pair pairs 켤레 쌍 双 对 par pares paire paires",
    ),
    (
        "DZN",
        "dzn dz dozen 다스 ダース 打 docena docenas douzaine douzaines dúzia dúzias",
    ),
    ("CA", "can cans 캔 통 缶 罐 lata latas bidon bidons"),
    (
        "DR",
        "dr drum drums 드럼 ドラム 桶 tambor tambores fût fûts",
    ),
    (
        "BG",
        "bg bag bags 봉 봉지 포 포대 袋 bolsa bolsas sac sacs saco sacos",
    ),
    (
        "BO",
        "bo btl bottle bottles 병 瓶 botella botellas bouteille bouteilles garrafa garrafas",
    ),
    ("CT", "ct ctn carton cartons 카톤 カートン cartón cartones"),
    (
        "PA",
        "pk pack packs packet packets 팩 パック 包 paquete paquetes paquet paquets pacote pacotes",
    ),
    ("SA", "sack sacks 자루"),
    (
        "ST",
        "sheet sheets 장 枚 张 hoja hojas feuille feuilles folha folhas",
    ),
    ("CL", "coil coils 코일 コイル"),
    (
        "NRL",
        "nrl roll rolls reel reels 롤 릴 ロール 卷 rollo rollos rouleau rouleaux rolo rolos",
    ),
    ("TNE", "tne ton tons tonne tonnes 톤 トン 吨"),
    ("LOT", "lot lots 로트 식 式"),
];
pub const UNIT_TOP: usize = 10;

/// The code of a unit written in any of the seven languages.
pub fn unit(word: &str) -> Option<&'static str> {
    let w: String = word
        .trim()
        .trim_end_matches('.')
        .chars()
        .map(narrow)
        .flat_map(char::to_lowercase)
        .collect();
    UNITS
        .iter()
        .find(|(code, words)| code.eq_ignore_ascii_case(&w) || words.split(' ').any(|x| x == w))
        .map(|x| x.0)
}

/// The code when it is a known unit, else the word itself.
pub fn unit_or(word: &str) -> String {
    unit(word).map_or_else(
        || word.trim().chars().take(UNIT_TOP).collect(),
        String::from,
    )
}

/// Pieces are pieces, by whichever of the two codes.
pub fn same_unit(a: &str, b: &str) -> bool {
    let one = |u: &str| {
        if u.eq_ignore_ascii_case("PCE") {
            "EA".to_string()
        } else {
            u.trim().to_uppercase()
        }
    };
    one(a) == one(b)
}

/// What Korean puts right behind a unit. `3 개스킷` is no `3 개`.
const BEHIND: &str = "씩부를을로만입이가와과도정요은는주필";
/// Chinese words that begin like a unit.
const NO_UNIT: [&str; 6] = ["包装", "包裝", "套管", "组合", "式样", "米制"];

/// The unit that begins here, and where it ends. Korean and Chinese put more words right behind it.
fn unit_at(text: &str, at: usize) -> Option<(&'static str, usize)> {
    let rest = &text[at..];
    let start = at + rest.len() - rest.trim_start_matches(|c| narrow(c) == ' ').len();
    let word: String = text[start..]
        .chars()
        .take_while(|c| c.is_alphabetic())
        .collect();
    if let Some(code) = unit(&word) {
        return Some((code, start + word.len()));
    }
    if NO_UNIT.iter().any(|w| word.starts_with(w)) {
        return None;
    }
    let latin = word.starts_with(|c: char| c < '\u{1100}');
    let n = if latin {
        word.chars().take_while(|c| *c < '\u{1100}').count()
    } else {
        word.chars().count().min(4)
    };
    let from = if latin { n } else { 1 };
    (from.max(1)..=n).rev().find_map(|k| {
        let head: String = word.chars().take(k).collect();
        let next = word.chars().nth(k);
        let ends = next.is_none_or(|c| !('가'..='힣').contains(&c) || BEHIND.contains(c));
        unit(&head)
            .filter(|_| ends)
            .map(|code| (code, start + head.len()))
    })
}

/// A quantity with its unit.
#[derive(Debug, Clone, PartialEq)]
pub struct Amount {
    pub at: usize,
    pub end: usize,
    pub qty: String,
    pub unit: String,
}

/// Is the number on its own, and not a piece of `FN-2208` or `M12x30`?
fn alone(text: &str, n: &Num) -> bool {
    let before = text[..n.at].chars().next_back();
    let joined = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '/' | '.' | '#' | '_');
    let times = || {
        let mut back = text[..n.at].chars().rev();
        matches!(back.next(), Some('x' | 'X')) && back.next().is_none_or(char::is_whitespace)
    };
    before.is_none_or(|c| !joined(c)) || times()
}

/// Every quantity with a unit, in order.
pub fn amounts(text: &str, comma: bool) -> Vec<Amount> {
    let all = numbers(text);
    let one = |n: &Num| {
        let (unit, end) = unit_at(text, n.end)?;
        alone(text, n).then(|| Amount {
            at: n.at,
            end,
            qty: n.value(comma),
            unit: unit.into(),
        })
    };
    all.iter().filter_map(one).collect()
}

/// A number that ends the text without a unit.
pub fn last_number(text: &str, comma: bool) -> Option<Amount> {
    let n = numbers(text).pop()?;
    let rest = text[n.end..].trim();
    (alone(text, &n) && rest.chars().all(|c| !c.is_alphanumeric())).then(|| Amount {
        at: n.at,
        end: text.len(),
        qty: n.value(comma),
        unit: String::new(),
    })
}

// ---------- days ----------
const MONTHS: [&str; 12] = [
    "jan january ene enero janv janvier janeiro",
    "feb february febrero fév févr février fev fevereiro",
    "mar march marzo mars março",
    "apr april abr abril avr avril",
    "may mayo mai maio",
    "jun june junio juin junho",
    "jul july julio juil juillet julho",
    "aug august ago agosto août aout",
    // Not the Portuguese `set`: `6 SET` is a quantity.
    "sep sept september septiembre septembre setembro",
    "oct october octubre octobre out outubro",
    "nov november noviembre novembre novembro",
    "dec december dic diciembre déc décembre dez dezembro",
];

fn month(word: &str) -> Option<u32> {
    let w = word.to_lowercase();
    MONTHS
        .iter()
        .position(|m| m.split(' ').any(|x| x == w))
        .map(|i| i as u32 + 1)
}

/// More days ago than this, a day without a year is one that comes.
const PAST: i64 = 30;

/// The nearest such day that is not more than 30 days over.
pub fn near(month: u32, day: u32, today: NaiveDate) -> Option<NaiveDate> {
    (-1..=8)
        .filter_map(|n| NaiveDate::from_ymd_opt(today.year() + n, month, day))
        .find(|d| (today - *d).num_days() <= PAST)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    pub at: usize,
    pub end: usize,
    /// None when it can be two days, or no calendar has it.
    pub day: Option<NaiveDate>,
    /// The hour written right behind it.
    hour: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
enum Bit {
    Num(u32, usize),
    Word(String),
    Mark(char),
}

struct Piece {
    bit: Bit,
    at: usize,
    end: usize,
    /// A space stands before it.
    gap: bool,
}

fn pieces(text: &str) -> Vec<Piece> {
    let mut out: Vec<Piece> = vec![];
    let mut gap = false;
    for (at, c) in text.char_indices() {
        let end = at + c.len_utf8();
        let c = narrow(c);
        let latin = c.is_alphabetic() && !('\u{1100}'..='\u{FFFF}').contains(&c);
        match out.last_mut().filter(|_| !gap) {
            Some(Piece {
                bit: Bit::Num(n, len),
                end: e,
                ..
            }) if c.is_ascii_digit() && *len < 8 => {
                (*n, *len, *e) = (*n * 10 + c as u32 - 48, *len + 1, end);
                continue;
            }
            Some(Piece {
                bit: Bit::Word(w),
                end: e,
                ..
            }) if latin => {
                w.push(c);
                *e = end;
                continue;
            }
            _ => {}
        }
        if c == ' ' || c == '\t' {
            gap = true;
            continue;
        }
        let bit = if c.is_ascii_digit() {
            Bit::Num(c as u32 - 48, 1)
        } else if latin {
            Bit::Word(c.into())
        } else {
            Bit::Mark(c)
        };
        out.push(Piece { bit, at, end, gap });
        gap = false;
    }
    out
}

struct Scan<'a> {
    p: &'a [Piece],
    today: NaiveDate,
}

impl Scan<'_> {
    fn num(&self, i: usize) -> Option<(u32, usize)> {
        match self.p.get(i)?.bit {
            Bit::Num(n, len) => Some((n, len)),
            _ => None,
        }
    }

    fn mark(&self, i: usize, any: &str) -> bool {
        matches!(self.p.get(i), Some(Piece { bit: Bit::Mark(c), .. }) if any.contains(*c))
    }

    fn word(&self, i: usize) -> Option<&str> {
        match &self.p.get(i)?.bit {
            Bit::Word(w) => Some(w),
            _ => None,
        }
    }

    fn is_word(&self, i: usize, any: &[&str]) -> bool {
        self.word(i)
            .is_some_and(|w| any.contains(&w.to_lowercase().as_str()))
    }

    fn year(&self, i: usize) -> Option<i32> {
        self.num(i)
            .filter(|(n, len)| *len == 4 && (2000..2100).contains(n))
            .map(|x| x.0 as i32)
    }

    fn short(&self, i: usize) -> Option<u32> {
        self.num(i).filter(|x| x.1 <= 2).map(|x| x.0)
    }

    fn sane(&self, d: &NaiveDate) -> bool {
        (-400..=1500).contains(&(*d - self.today).num_days())
    }

    /// `1/2"`, `3/4 inch` or `PT 1/2`: a fraction of an inch and no day.
    fn is_size(&self, i: usize) -> bool {
        const INCH: &[&str] = &[
            "inch",
            "inches",
            "pulgada",
            "pulgadas",
            "pouce",
            "pouces",
            "polegada",
            "polegadas",
            "npt",
            "bsp",
            "bspt",
            "unc",
            "unf",
        ];
        const THREADS: &[&str] = &["pt", "pf", "npt", "bsp", "bspt", "rc"];
        let after = i + 3;
        let glued = self.p.get(after).is_some_and(|x| !x.gap);
        let quoted = i > 0 && self.mark(i - 1, "\"“'");
        (glued && !quoted && self.mark(after, "\"″”“'′"))
            || (glued && self.is_word(after, &["in", "b"]))
            || self.is_word(after, INCH)
            || (self.mark(after, "인") && self.mark(after + 1, "치"))
            || (self.mark(after, "英") && self.mark(after + 1, "寸"))
            || (self.mark(after, "イ") && self.mark(after + 1, "ン"))
            || (i > 0 && self.is_word(i - 1, THREADS))
    }

    /// The piece behind the day, and the day.
    fn at(&self, i: usize) -> Option<(usize, Option<NaiveDate>)> {
        let ymd = NaiveDate::from_ymd_opt;
        // 2027년 1월 14일, 1月14日
        let word_day = |i: usize, year: Option<i32>| {
            let (m, d) = (self.short(i)?, self.short(i + 2)?);
            (self.mark(i + 1, "월月") && self.mark(i + 3, "일日号")).then(|| {
                (
                    i + 4,
                    year.map_or_else(|| near(m, d, self.today), |y| ymd(y, m, d)),
                )
            })
        };
        if let Some(y) = self.year(i) {
            if self.mark(i + 1, "년年")
                && let Some(hit) = word_day(i + 2, Some(y))
            {
                return Some(hit);
            }
            if self.mark(i + 1, "-./")
                && let (Some(m), Some(d)) = (self.short(i + 2), self.short(i + 4))
                && self.mark(i + 3, "-./")
            {
                return Some((i + 5, ymd(y, m, d)));
            }
        }
        if let Some(hit) = word_day(i, None) {
            return Some(hit);
        }
        if let Some(d) = self.short(i) {
            // 20 Jan 2027, 20 de enero de 2027, 1er janvier
            let mut j = i + 1;
            if self.is_word(j, &["st", "nd", "rd", "th", "er", "º"]) && !self.p[j].gap {
                j += 1;
            }
            if self.is_word(j, &["de", "of"]) || self.mark(j, "-") {
                j += 1;
            }
            if let Some(m) = self.word(j).and_then(month) {
                j += 1;
                let k =
                    j + usize::from(self.is_word(j, &["de", "of", "del"]) || self.mark(j, ".,-"));
                return Some(match self.year(k) {
                    Some(y) => (k + 1, ymd(y, m, d)),
                    None => (j, near(m, d, self.today)),
                });
            }
        }
        if let Some(m) = self.word(i).and_then(month) {
            // Jan 20, 2027
            let j = i + 1 + usize::from(self.mark(i + 1, ".-"));
            let d = self.short(j)?;
            let mut k = j + 1;
            if self.is_word(k, &["st", "nd", "rd", "th"]) && !self.p[k].gap {
                k += 1;
            }
            let y = k + usize::from(self.mark(k, ",-"));
            return Some(match self.year(y) {
                Some(year) => (y + 1, ymd(year, m, d)),
                None => (k, near(m, d, self.today)),
            });
        }
        let (a, b) = (self.short(i)?, self.short(i + 2)?);
        let twice = self.mark(i + 1, "-./")
            && self
                .p
                .get(i + 3)
                .is_some_and(|x| x.bit == self.p[i + 1].bit);
        let third = twice.then_some(i + 4);
        if let Some(y) = third.and_then(|k| self.year(k)) {
            // 03/04/2027 can be two days.
            let day = match (a <= 12, b <= 12) {
                (true, true) if a != b => None,
                (true, _) => ymd(y, a, b),
                _ => ymd(y, b, a),
            };
            return Some((i + 5, day));
        }
        if let Some(c) = third.and_then(|k| self.short(k)) {
            let year = |y: u32| 2000 + y as i32;
            let mut all: Vec<NaiveDate> =
                [ymd(year(a), b, c), ymd(year(c), b, a), ymd(year(c), a, b)]
                    .into_iter()
                    .flatten()
                    .filter(|d| self.sane(d))
                    .collect();
            all.sort_unstable();
            all.dedup();
            return Some((
                i + 5,
                if let [one] = all.as_slice() {
                    Some(*one)
                } else {
                    None
                },
            ));
        }
        // 1/5 is the fifth of January, and 25/12 can be read one way only.
        if self.mark(i + 1, "/") && !self.p[i + 1].gap && !self.mark(i + 3, "/") && !self.is_size(i)
        {
            let hit = if a <= 12 {
                near(a, b, self.today)
            } else {
                near(b, a, self.today)
            };
            return Some((i + 3, hit));
        }
        None
    }
}

/// Every day in the text.
pub fn days(text: &str, today: NaiveDate) -> Vec<Day> {
    let p = pieces(text);
    let scan = Scan { p: &p, today };
    let (mut out, mut i) = (vec![], 0);
    while i < p.len() {
        // `FN-1/5` is no day.
        let glued = i > 0
            && !p[i].gap
            && matches!(p[i].bit, Bit::Num(..))
            && matches!(
                p[i - 1].bit,
                Bit::Word(_) | Bit::Mark('-' | '/' | '.' | '#')
            );
        let Some((next, day)) = scan.at(i).filter(|_| !glued) else {
            i += 1;
            continue;
        };
        let clock = |i: usize| {
            scan.short(i).filter(|h| {
                *h <= 24
                    && scan.mark(i + 1, ":시時")
                    && (scan.mark(i + 1, "시時") || scan.short(i + 2).is_some())
            })
        };
        let hour = clock(next).or_else(|| {
            clock(next + usize::from(scan.mark(next, ",T(") || scan.is_word(next, &["t", "at"])))
        });
        out.push(Day {
            at: p[i].at,
            end: p[next - 1].end,
            day,
            hour,
        });
        i = next;
    }
    out
}

/// The one day of a text. Two different days, or one that can be two, are none.
pub fn day(text: &str, today: NaiveDate) -> Option<NaiveDate> {
    let mut all: Vec<Option<NaiveDate>> = days(text, today).into_iter().map(|d| d.day).collect();
    all.dedup();
    if let [one] = all.as_slice() {
        *one
    } else {
        None
    }
}

// ---------- lengths of time ----------
fn has(text: &str, words: &[&str]) -> bool {
    words.iter().any(|w| text.contains(w))
}

const NO_STOCK: &[&str] = &[
    "재고 없",
    "재고없",
    "재고가 없",
    "재고는 없",
    "품절",
    "out of stock",
    "no stock",
    "not in stock",
    "not available",
    "在庫なし",
    "在庫無",
    "欠品",
    "无库存",
    "無庫存",
    "无货",
    "缺货",
    "sin stock",
    "sin existencia",
    "agotado",
    "agotada",
    "rupture",
    "en rupture",
    "épuisé",
    "sem estoque",
    "esgotado",
    "esgotada",
];
const IN_STOCK: &[&str] = &[
    "재고 있",
    "재고있",
    "재고 보유",
    "재고보유",
    "즉시",
    "ex stock",
    "ex-stock",
    "in stock",
    "from stock",
    "在庫あり",
    "在庫有",
    "即納",
    "现货",
    "有库存",
    "有货",
    "en stock",
    "em estoque",
    "en existencia",
    "pronta entrega",
    "entrega inmediata",
    "immediate",
];
const WORKING: &[&str] = &[
    "영업일",
    "근무일",
    "working day",
    "business day",
    "work day",
    "営業日",
    "工作日",
    "días hábiles",
    "día hábil",
    "dias úteis",
    "dia útil",
    "jours ouvr",
    "jour ouvr",
];

fn spoken(text: &str) -> String {
    text.chars()
        .map(narrow)
        .flat_map(char::to_lowercase)
        .collect()
}

pub fn out_of_stock(text: &str) -> bool {
    has(&spoken(text), NO_STOCK)
}

/// Working days as days of the calendar.
pub fn working(n: i64) -> i64 {
    n + 2 * (n + 4).div_euclid(5)
}

const LONGEST: i64 = 3650;

/// How many days until it can be delivered: the longer end, 0 when it is in stock. Days of the calendar in the text do not count.
pub fn lead(text: &str, today: NaiveDate) -> Option<i64> {
    let mut t = text.to_string();
    for d in days(text, today).iter().rev() {
        t.replace_range(d.at..d.end, &" ".repeat(d.end - d.at));
    }
    let t = spoken(&t);
    let mut best: Option<i64> = None;
    for n in numbers(&t) {
        let rest = t[n.end..].trim_start_matches([' ', '-', '(', '+']);
        let before = t[..n.at].trim_end();
        let step = |words: &[&str]| words.iter().any(|w| rest.starts_with(w));
        let count = Dec::of(&n.value(false))
            .filter(|d| d.0 % ONE == 0)
            .map(|d| (d.0 / ONE) as i64)
            .filter(|d| *d <= LONGEST);
        let Some(count) = count.filter(|_| alone(&t, &n) || before.ends_with('-')) else {
            continue;
        };
        let named_before = before.ends_with("영업일")
            || before.ends_with("근무일")
            || before.ends_with("営業日")
            || before.ends_with("工作日");
        let days = if step(WORKING) || (named_before && step(&["일", "日", "天"])) {
            working(count)
        } else if step(&["주", "週", "周", "week", "wk", "semana", "semaine"]) {
            count * 7
        } else if step(&[
            "개월", "달", "か月", "ヶ月", "カ月", "ケ月", "个月", "個月", "month", "mes", "mois",
            "mês",
        ]) {
            count * 30
        } else if step(&["일", "日", "天", "day", "día", "dia", "jour"]) {
            count
        } else {
            continue;
        };
        best = Some(best.map_or(days, |b| b.max(days)));
    }
    let there = has(&t, IN_STOCK) || ["stock", "재고", "在庫", "库存"].contains(&t.trim());
    best.or_else(|| (there && !has(&t, NO_STOCK)).then_some(0))
}

const ARRIVES: &[&str] = &[
    "입항", "eta", "etb", "arriv", "入港", "抵港", "到港", "llegada", "chegada",
];
const LEAVES: &[&str] = &[
    "출항", "etd", "ets", "depart", "sail", "出港", "离港", "離港", "salida", "départ", "partida",
];

const STAYS: &[&str] = &["정박", "停泊", "stay", "alongside", "in port"];

/// The days the ship comes in and leaves. When only the length of the stay is written, it leaves on the day that ends.
pub fn stay(text: &str, today: NaiveDate) -> (Option<NaiveDate>, Option<NaiveDate>) {
    let (mut eta, mut etd) = (None, None);
    for line in text.lines() {
        let low = spoken(line);
        let all = days(line, today);
        let after = |words: &[&str]| {
            let at = words.iter().filter_map(|w| low.find(w)).min()?;
            // Lower case can move the bytes: count characters.
            let n = low[..at].chars().count();
            let at = line.char_indices().nth(n).map_or(line.len(), |x| x.0);
            all.iter()
                .find(|d| d.at >= at)
                .or_else(|| all.last().filter(|_| all.len() == 1))
        };
        let (comes, goes) = (after(ARRIVES), after(LEAVES));
        let comes = comes.or_else(|| all.first().filter(|_| goes.is_none() && has(&low, STAYS)));
        if let Some(d) = comes.filter(|_| eta.is_none()) {
            eta = d.day;
            if goes.is_none()
                && let (Some(day), Some(hour), Some(hours)) = (d.day, d.hour, hours(&low))
            {
                etd = etd.or(day.checked_add_days(Days::new((u64::from(hour) + hours) / 24)));
            }
        }
        etd = etd.or(goes.and_then(|d| d.day));
    }
    (eta, etd)
}

const HOURS: &[&str] = &[
    "시간", "時間", "小时", "小時", "hour", "hrs", "hr", "hora", "heure",
];

fn in_hours(text: &str, n: &Num) -> bool {
    let rest = text[n.end..].trim_start().to_lowercase();
    HOURS.iter().any(|w| rest.starts_with(w))
}

/// The line without the days, hours and words of a call at a port. None when it tells of no such call.
pub fn without_call(line: &str, today: NaiveDate) -> Option<String> {
    let mut out = line.to_string();
    let mut blank = |at: usize, end: usize| out.replace_range(at..end, &" ".repeat(end - at));
    let all = days(line, today);
    if all.is_empty() {
        return None;
    }
    let mut found = false;
    for word in line.split(|c: char| !c.is_alphanumeric()) {
        let start = word.as_ptr() as usize - line.as_ptr() as usize;
        let low = word.to_lowercase();
        // `retainer` holds `eta`, and is none.
        let named = [ARRIVES, LEAVES, STAYS]
            .iter()
            .flat_map(|w| w.iter())
            .any(|w| {
                if w.is_ascii() && w.len() <= 3 {
                    low == *w
                } else {
                    low.starts_with(w)
                }
            });
        if named {
            found = true;
            blank(start, start + word.len());
        }
    }
    if !found {
        return None;
    }
    for d in &all {
        blank(d.at, d.end);
    }
    for n in numbers(line) {
        let clock = line[n.end..].starts_with(':') || line[..n.at].ends_with(':');
        if clock {
            blank(n.at, n.end);
        } else if in_hours(line, &n) {
            let rest = &line[n.end..];
            let word = n.end + (rest.len() - rest.trim_start().len());
            let len: usize = line[word..]
                .chars()
                .take_while(|c| c.is_alphanumeric())
                .map(char::len_utf8)
                .sum();
            blank(n.at, word + len);
        }
    }
    Some(out)
}

/// `6시간`, `6 hours`.
fn hours(low: &str) -> Option<u64> {
    numbers(low)
        .iter()
        .find(|n| in_hours(low, n))
        .and_then(|n| n.value(false).parse().ok())
        .filter(|h| *h <= 2400)
}

/// `1234740.5` as `1,234,740.5`, for papers and letters.
pub fn with_commas(amount: &str) -> String {
    let (sign, t) = amount.strip_prefix('-').map_or(("", amount), |t| ("-", t));
    let (whole, part) = t
        .split_once('.')
        .map_or((t, String::new()), |(w, p)| (w, format!(".{p}")));
    let first = whole.len() % 3;
    let groups = whole.as_bytes()[first..]
        .chunks(3)
        .map(|g| String::from_utf8_lossy(g).to_string());
    let all: Vec<String> = Some(whole[..first].to_string())
        .filter(|g| !g.is_empty())
        .into_iter()
        .chain(groups)
        .collect();
    format!("{sign}{}{part}", all.join(","))
}
