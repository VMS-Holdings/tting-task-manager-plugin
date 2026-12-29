//! Tables of text, and the numbers, times and days in them as people write them. No model reads a table.
use crate::rpc::{Out, s, user, user_with};
use crate::{day, item};
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const BYTES: usize = 2 * 1024 * 1024;
const LINES: usize = 1000;

/// Headers of a name, as `key` leaves them.
pub const NAME: &str = "이름 성명 직원 직원명 직원이름 사원 사원명 사원이름 근무자 근로자 성함 name fullname employee employeename staff staffname 氏名 名前 社員 社員名 従業員 従業員名 姓名 名字 员工 员工姓名 \
    nombre nombrecompleto empleado nombreyapellidos nom nomcomplet nometprenom employe salarie nome nomecompleto funcionario colaborador";
/// Never read: who has one of these in its header loses the column.
const PRIVATE: &str = "주민 외국인등록 여권 생년 생일 출생 계좌 은행 예금주 주소 거주 이메일 메일 전화 휴대폰 핸드폰 연락처 모바일 \
    マイナンバー 個人番号 生年 誕生 口座 銀行 住所 メール 電話 携帯 連絡先 身份证 护照 出生 生日 账户 账号 银行 住址 地址 邮箱 邮件 电话 手机 联系 \
    socialsecurity passport birth bankaccount accountnumber iban address email mail phone mobile telephone \
    nacimiento cumpleanos cuentabancaria domicilio direccion correo telefono movil seguridadsocial \
    naissance anniversaire comptebancaire domicile adresse courriel securitesociale nascimento aniversario contabancaria endereco celular telefone";
/// Too short to look for inside other words.
const PRIVATE_WHOLE: &str = "ssn rrn dob bank bankname account cell contact tel dni cpf nationalid residentid idcard portable";
const SUMS: &str = "합계 총계 총합계 소계 계 total totals sum subtotal grandtotal 合計 総計 小計 合计 总计 小计 suma somme soma totalgeneral";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Table {
    pub heads: Vec<String>,
    /// Emptied when it was read: a number, an account or an address of a person.
    pub private: Vec<bool>,
    pub rows: Vec<Vec<String>>,
}

impl Table {
    /// The first value under a header, to tell the columns apart.
    pub fn sample(&self, n: usize) -> String {
        self.rows.iter().filter_map(|r| r.get(n)).find(|c| !c.is_empty()).map(|c| c.chars().take(40).collect()).unwrap_or_default()
    }

    /// The columns a person can choose for, with what each is read as.
    pub fn columns(&self, uses: &[String]) -> Vec<Value> {
        let shown = (0..self.heads.len()).filter(|n| !self.private[*n]);
        shown.map(|n| json!({ "n": n, "head": self.heads[n], "as": uses.get(n).map_or("", String::as_str), "sample": self.sample(n) })).collect()
    }

    pub fn unread(&self, uses: &[String]) -> Vec<&str> {
        self.heads.iter().zip(uses).filter(|(h, u)| u.is_empty() && !h.is_empty()).map(|(h, _)| h.as_str()).collect()
    }

    /// Puts what a person chose (`{"0":"name"}`) over what was found. `many`: uses that several columns may share.
    pub fn choose(&self, uses: &mut [String], chosen: &Value, choices: &[String], many: impl Fn(&str) -> bool) {
        let given = |n: usize| chosen[n.to_string()].as_str().filter(|u| choices.iter().any(|c| c == u)).filter(|_| !self.private[n]);
        // All columns may be given, the one that had the use before too: the newly chosen one takes it.
        let takes = |u: &str| {
            let all: Vec<usize> = (0..uses.len()).filter(|n| given(*n) == Some(u)).collect();
            all.iter().copied().find(|n| uses[*n] != u).or(all.first().copied())
        };
        let now = |n: usize| {
            let u = given(n).unwrap_or(&uses[n]);
            let alone = u.is_empty() || (given(n).is_some() && many(u)) || takes(u).is_none_or(|x| x == n);
            if alone { u.to_string() } else { String::new() }
        };
        let now: Vec<String> = (0..uses.len()).map(now).collect();
        uses.clone_from_slice(&now);
    }
}

// ---------- what was given ----------

/// The pasted text or the text of a chosen file, and whether it has to be a table.
pub fn given(v: &Value, lang: &str) -> Out<(String, bool)> {
    let too_big = |n: usize| user_with("bad.file_big", json!({ "n": (n - BYTES).div_ceil(1024) }));
    let Some(data) = v["data"].as_str().map(str::trim) else {
        let text = v["text"].as_str().unwrap_or_default();
        if text.trim().is_empty() {
            return Err(user("bad.text_empty"));
        }
        return if text.len() > BYTES { Err(too_big(text.len())) } else { Ok((text.into(), false)) };
    };
    let name = s(v, "name").to_lowercase();
    let table = [".csv", ".tsv"].iter().any(|e| name.ends_with(e));
    if !table && !name.ends_with(".txt") {
        return Err(user("bad.file_kind"));
    }
    let size = (data.len() / 4 * 3).saturating_sub(data.bytes().rev().take_while(|b| *b == b'=').count());
    if size > BYTES {
        return Err(too_big(size));
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(|_| user("bad.file_kind"))?;
    let text = decode(&bytes, lang);
    if text.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}').is_empty() { Err(user("bad.file_empty")) } else { Ok((text, table)) }
}

/// UTF-8, UTF-16 when it is marked, else what older programs of the language write.
pub fn decode(bytes: &[u8], lang: &str) -> String {
    if let Some((e, skip)) = encoding_rs::Encoding::for_bom(bytes) {
        return e.decode_without_bom_handling(&bytes[skip..]).0.into_owned();
    }
    let old = match lang {
        "ko" => encoding_rs::EUC_KR,
        "ja" => encoding_rs::SHIFT_JIS,
        "zh-Hans" => encoding_rs::GB18030,
        _ => encoding_rs::WINDOWS_1252,
    };
    std::str::from_utf8(bytes).map_or_else(|_| old.decode_without_bom_handling(bytes).0.into_owned(), String::from)
}

/// A cell in quotes keeps its commas and line breaks. A quote that never ends is just a letter.
fn cells(text: &str, by: char, most: usize) -> Vec<Vec<String>> {
    let mut out: Vec<Vec<String>> = vec![];
    let mut row: Vec<String> = vec![];
    let mut rest = text;
    while !rest.is_empty() && out.len() < most {
        let lead = rest.len() - rest.trim_start_matches(' ').len();
        let quoted = rest[lead..].strip_prefix('"').and_then(|inside| {
            let (mut cell, mut at) = (String::new(), 0);
            loop {
                let end = at + inside[at..].find('"')?;
                cell.push_str(&inside[at..end]);
                if !inside[end + 1..].starts_with('"') {
                    return Some((cell, &inside[end + 1..]));
                }
                cell.push('"');
                at = end + 2;
            }
        });
        let (mut cell, after) = quoted.unwrap_or((String::new(), rest));
        let end = after.find([by, '\n', '\r']).unwrap_or(after.len());
        cell.push_str(&after[..end]);
        row.push(open_cell(cell.trim()).trim().to_string());
        rest = &after[end..];
        if let Some(next) = rest.strip_prefix(by) {
            rest = next;
            if rest.is_empty() {
                row.push(String::new());
            }
            continue;
        }
        rest = rest.strip_prefix("\r\n").or_else(|| rest.strip_prefix(['\n', '\r'])).unwrap_or(rest);
        let done = std::mem::take(&mut row);
        if done.iter().any(|c| !c.is_empty()) {
            out.push(done);
        }
    }
    if row.iter().any(|c| !c.is_empty()) && out.len() < most {
        out.push(row);
    }
    out
}

/// Takes off the `'` that an export puts before what a sheet would run as a formula.
fn open_cell(s: &str) -> &str {
    s.strip_prefix('\'').filter(|_| s.trim_start_matches('\'').starts_with(['=', '+', '-', '@', '\t', '\r'])).unwrap_or(s)
}

/// Lower case without accents, spaces, marks and what is in brackets.
pub fn key(s: &str) -> String {
    let mut depth = 0;
    let mut out = String::new();
    for c in s.chars().flat_map(char::to_lowercase) {
        match c {
            '(' | '（' | '[' => depth += 1,
            ')' | '）' | ']' => depth = (depth - 1).max(0),
            _ if depth > 0 => {}
            'à' | 'á' | 'â' | 'ã' | 'ä' => out.push('a'),
            'è' | 'é' | 'ê' | 'ë' => out.push('e'),
            'ì' | 'í' | 'î' | 'ï' => out.push('i'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => out.push('o'),
            'ù' | 'ú' | 'û' | 'ü' => out.push('u'),
            'ç' => out.push('c'),
            'ñ' => out.push('n'),
            c if c.is_alphanumeric() => out.push(c),
            _ => {}
        }
    }
    out
}

pub fn has(list: &str, k: &str) -> bool {
    !k.is_empty() && list.split_whitespace().any(|w| w == k)
}

pub fn is_sum(name: &str) -> bool {
    has(SUMS, &key(name))
}

/// `900101-1234567`, an address of mail, or a phone number.
fn private_value(s: &str) -> bool {
    let b: Vec<u8> = s.bytes().filter(|b| *b != b' ').collect();
    let digits = |of: &[u8]| of.iter().all(u8::is_ascii_digit);
    let resident = b.len() == 14 && b[6] == b'-' && digits(&b[..6]) && (digits(&b[7..]) || b[7..].contains(&b'*'));
    let phone = b.starts_with(b"01") && (10..=13).contains(&b.len()) && b.iter().filter(|c| c.is_ascii_digit()).count() >= 10 && b.iter().all(|c| c.is_ascii_digit() || *c == b'-');
    let mail = s.split_once('@').is_some_and(|(a, b)| !a.is_empty() && b.contains('.') && !s.contains(' '));
    resident || phone || mail
}

/// `known` counts the headers it knows in a first line, 0 when that is no table. None: not a table. With `forced` it is one
/// even when no header is known, for a person to say what the columns are.
pub fn split(text: &str, forced: bool, known: impl Fn(&[String]) -> usize) -> Out<Option<Table>> {
    let text = text.trim_start_matches('\u{feff}');
    // Of equals the last one is taken: the tab.
    let heads = [';', ',', '\t'].map(|by| (by, cells(text, by, 1).pop().unwrap_or_default()));
    let best = heads.iter().map(|(by, h)| (known(h), *by)).filter(|(n, _)| *n > 0).max_by_key(|(n, _)| *n).map(|(_, by)| by);
    let widest = heads.iter().max_by_key(|(_, h)| h.len()).map(|(by, _)| *by).filter(|_| forced);
    let Some(by) = best.or(widest) else { return Ok(None) };
    let mut rows = cells(text, by, usize::MAX);
    if rows.is_empty() {
        return Ok(None);
    }
    let heads = rows.remove(0);
    if rows.len() > LINES {
        return Err(user_with("bad.rows_long", json!({ "n": rows.len() - LINES })));
    }
    rows.iter_mut().for_each(|r| r.resize(heads.len(), String::new()));
    let said = |h: &str| !has(NAME, &key(h)) && (has(PRIVATE_WHOLE, &key(h)) || PRIVATE.split_whitespace().any(|w| key(h).contains(w)));
    let mut t = Table { private: heads.iter().map(|h| said(h)).collect(), heads, rows };
    for n in 0..t.heads.len() {
        let in_head = private_value(&t.heads[n]);
        if in_head || t.rows.iter().any(|r| private_value(&r[n])) {
            t.private[n] = true;
        }
        if in_head {
            t.heads[n].clear();
        }
        if t.private[n] {
            t.rows.iter_mut().for_each(|r| r[n].clear());
        }
    }
    Ok(Some(t))
}

// ---------- numbers ----------

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Unit {
    None,
    Hour,
    Minute,
    /// A time of day.
    Clock,
    Day,
    Won,
    /// Of a date, or something else that is counted.
    Other,
}

/// A number in a text, in hundredths, and where it stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Num {
    pub n: i64,
    pub unit: Unit,
    from: usize,
    to: usize,
}

const UNITS: [(Unit, &str); 6] = [
    (Unit::Hour, "시간 時間 小时 小時 个小时 個小時 h hr hrs hour hours hora horas heure heures"),
    (Unit::Minute, "분 分 分钟 分鐘 min mins minute minutes minuto minutos"),
    (Unit::Clock, "시 時 时 点 點 am pm a.m. p.m. o'clock"),
    (Unit::Day, "일 일치 일분 日 日分 天 day days día días dia dias jour jours"),
    (Unit::Won, "원 won wons krw 円 元 ウォン 韩元 韓元"),
    (Unit::Other, "월 月 년 年 号 월분 % 명 名 人 번 회 차 th st nd rd"),
];
/// Numbers in words. They count only right before a unit.
const WORDS: &str = "한 1 두 2 세 3 네 4 다섯 5 여섯 6 일곱 7 여덟 8 아홉 9 열 10 一 1 二 2 两 2 兩 2 三 3 四 4 五 5 六 6 七 7 八 8 九 9 十 10 \
    a 1 an 1 one 1 two 2 three 3 four 4 five 5 six 6 seven 7 eight 8 nine 9 ten 10 un 1 una 1 dos 2 tres 3 cuatro 4 cinco 5 seis 6 siete 7 ocho 8 nueve 9 diez 10 \
    une 1 deux 2 trois 3 quatre 4 cinq 5 sept 7 huit 8 neuf 9 dix 10 um 1 uma 1 dois 2 duas 2 três 3 quatro 4 sete 7 oito 8 nove 9 dez 10";
/// Days that are one word, in hundredths.
const DAYS: [(&str, i64); 14] = [
    ("하루", 100), ("이틀", 200), ("사흘", 300), ("나흘", 400), ("반차", 50), ("반일", 50), ("half day", 50), ("half a day", 50), ("半日", 50), ("半天", 50), ("medio día", 50), ("media jornada", 50),
    ("demi-journée", 50), ("meio dia", 50),
];
const HALF_HOURS: [&str; 7] = ["half an hour", "half hour", "media hora", "demi-heure", "meia hora", "半小时", "半時間"];
const TIMES: [(&str, i64); 21] = [
    ("십만", 100_000), ("백만", 1_000_000), ("천만", 10_000_000), ("만", 10_000), ("억", 100_000_000), ("천", 1_000), ("백", 100), ("十万", 100_000), ("百万", 1_000_000), ("万", 10_000), ("萬", 10_000), ("千", 1_000),
    ("k", 1_000), ("mil", 1_000), ("thousand", 1_000), ("million", 1_000_000), ("millions", 1_000_000), ("millón", 1_000_000), ("millones", 1_000_000), ("milhão", 1_000_000), ("milhões", 1_000_000),
];

fn starts(at: &[char], word: &str) -> Option<usize> {
    let n = word.chars().count();
    let fits = at.len() >= n && word.chars().zip(at).all(|(a, b)| a == *b);
    // A word of Latin letters does not go on.
    let whole = !word.ends_with(|c: char| c.is_alphabetic() && c < '\u{250}') || at.get(n).is_none_or(|c| !c.is_alphabetic() || *c >= '\u{250}');
    (fits && whole).then_some(n)
}

fn longest<T: Copy>(at: &[char], of: impl Iterator<Item = (T, &'static str)>) -> Option<(T, usize)> {
    of.filter_map(|(x, w)| Some((x, starts(at, w)?))).max_by_key(|(_, n)| *n)
}

fn blanks(at: &[char]) -> usize {
    at.iter().take_while(|c| c.is_whitespace()).count()
}

/// Digits with marks between thousands and up to two decimals: the number in hundredths and its length.
fn digits(at: &[char]) -> Option<(i64, usize)> {
    let run = |from: usize| at[from.min(at.len())..].iter().take_while(|c| c.is_ascii_digit()).count();
    let mut end = run(0);
    if end == 0 || end > 12 {
        return None;
    }
    let mut whole: String = at[..end].iter().collect();
    let mut marked = None;
    while end <= 3 || marked.is_some() {
        let Some(mark) = at.get(end).filter(|c| [',', '.', '\'', ' ', '\u{a0}', '\u{202f}'].contains(c) && marked.is_none_or(|m| m == **c)) else { break };
        if run(end + 1) != 3 || whole.len() > 9 || whole == "0" {
            break;
        }
        whole.extend(&at[end + 1..end + 4]);
        (marked, end) = (Some(*mark), end + 4);
    }
    let mut n = whole.parse::<i64>().ok()? * 100;
    let more = run(end + 1);
    if at.get(end).is_some_and(|c| [',', '.'].contains(c) && marked != Some(*c)) && more > 0 {
        let part: String = at[end + 1..end + 1 + more].iter().collect();
        if part.trim_end_matches('0').len() > 2 {
            return None;
        }
        n += format!("{part:0<2}")[..2].parse::<i64>().ok()?;
        end += 1 + more;
    }
    Some((n, end))
}

/// `오십만`, `삼만오천`: only what is money, so with a 만 or 천 in it.
fn money_words(at: &[char]) -> Option<(i64, usize)> {
    let one = |c: char| ["일一", "이二", "삼三", "사四", "오五", "육六", "칠七", "팔八", "구九"].iter().position(|w| w.contains(c)).map(|n| n as i64 + 1);
    let (mut all, mut part, mut last, mut n) = (0, 0, 0, 0);
    let mut big = false;
    for c in at {
        match c {
            '십' | '十' | '백' | '百' | '천' | '千' => {
                part += last.max(1) * match c { '십' | '十' => 10, '백' | '百' => 100, _ => 1_000 };
                big |= ['천', '千'].contains(c);
                last = 0;
            }
            '만' | '万' | '萬' => {
                all += (part + last).max(1) * 10_000;
                (part, last, big) = (0, 0, true);
            }
            _ => match one(*c) {
                Some(d) if last == 0 => last = d,
                _ => break,
            },
        }
        n += 1;
    }
    (big && n > 0).then_some(((all + part + last) * 100, n))
}

/// Every number of a text with its unit: `3시간 30분`, `7:30`, `50만 원`, `두 시간`, `1.5 days`.
pub fn numbers(text: &str) -> Vec<Num> {
    let plain = |c: char| match c {
        '０'..='９' => char::from_digit(c as u32 - '０' as u32, 10).unwrap_or(c),
        '：' => ':',
        '，' => ',',
        '．' => '.',
        c => c,
    };
    let all: Vec<char> = text.chars().flat_map(char::to_lowercase).map(plain).collect();
    let words: Vec<&'static str> = WORDS.split_whitespace().collect();
    let unit_at = |at: usize| longest(&all[at..], UNITS.iter().flat_map(|(u, w)| w.split_whitespace().map(move |w| (*u, w))));
    let mut out: Vec<Num> = vec![];
    let mut i = 0;
    while i < all.len() {
        let at = &all[i..];
        let after_letter = i > 0 && all[i - 1].is_alphabetic();
        let after_latin = after_letter && all[i - 1] < '\u{250}';
        if let Some((mut n, mut end)) = digits(at) {
            // `7:30`
            let minutes: String = at[end..].iter().skip(1).take_while(|c| c.is_ascii_digit()).collect();
            if at.get(end) == Some(&':') && minutes.len() == 2 && n % 100 == 0 {
                n += (minutes.parse::<i64>().unwrap_or(0) * 100 + 30) / 60;
                out.push(Num { n, unit: Unit::Clock, from: i, to: i + end + 3 });
                i += end + 3;
                continue;
            }
            // `1만 5천`, `3만 5000원`
            let mut most = i64::MAX;
            let mut sum = 0;
            loop {
                let gap = blanks(&at[end..]);
                let times = longest(&at[end + gap..], TIMES.iter().map(|(w, n)| (*n, *w))).filter(|(t, _)| *t < most);
                let Some((t, len)) = times else {
                    sum += n;
                    break;
                };
                sum = n.checked_mul(t).and_then(|n| n.checked_add(sum)).unwrap_or(0);
                (end, most) = (end + gap + len, t);
                let gap = blanks(&at[end..]);
                let Some((more, len)) = digits(&at[end + gap..]).filter(|(m, _)| *m < t * 100) else {
                    break;
                };
                let then = end + gap + len;
                let goes_on = longest(&at[then..], TIMES.iter().map(|(w, n)| (*n, *w))).is_some() || matches!(unit_at(i + then + blanks(&at[then..])), Some((Unit::Won, _)));
                if !goes_on {
                    break;
                }
                (n, end) = (more, then);
            }
            let money = most != i64::MAX;
            let gap = blanks(&at[end..]);
            let found = unit_at(i + end + gap);
            let before = &all[..i];
            let won = money || before.ends_with(&['₩']) || before.ends_with(&['k', 'r', 'w']) || before.ends_with(&['k', 'r', 'w', ' ']);
            let unit = if won { Unit::Won } else { found.map_or(Unit::None, |f| f.0) };
            end += found.map_or(0, |f| gap + f.1);
            // `두 시간 반`, `8시 반`
            let gap = blanks(&at[end..]);
            let half = [Unit::Hour, Unit::Clock].contains(&unit) && at.get(end + gap).is_some_and(|c| ['반', '半'].contains(c)) && at.get(end + gap + 1).is_none_or(|c| !['차', '일', '나', '天', '日'].contains(c));
            if half {
                end += gap + 1;
            }
            out.push(Num { n: sum + if half { 50 } else { 0 }, unit, from: i, to: i + end });
            i += end;
            continue;
        }
        if !after_latin && let Some((n, len)) = longest(at, DAYS.iter().map(|(w, n)| (*n, *w))) {
            out.push(Num { n, unit: Unit::Day, from: i, to: i + len });
            i += len;
            continue;
        }
        if !after_latin && let Some((_, len)) = longest(at, HALF_HOURS.iter().map(|w| ((), *w))) {
            out.push(Num { n: 50, unit: Unit::Hour, from: i, to: i + len });
            i += len;
            continue;
        }
        if let Some((n, len)) = money_words(at).filter(|_| !after_letter || !all[i - 1].is_numeric()) {
            let gap = blanks(&at[len..]);
            let won = unit_at(i + len + gap).filter(|(u, _)| *u == Unit::Won);
            if won.is_some() || len > 1 {
                let to = i + len + won.map_or(0, |(_, w)| gap + w);
                out.push(Num { n, unit: Unit::Won, from: i, to });
                i = to;
                continue;
            }
        }
        if !after_latin && let Some((n, len)) = longest(at, words.chunks(2).map(|w| (w[1].parse::<i64>().unwrap_or(0), w[0]))) {
            let gap = blanks(&at[len..]);
            if let Some((unit, more)) = unit_at(i + len + gap).filter(|(u, _)| ![Unit::Other, Unit::None].contains(u)) {
                let mut end = len + gap + more;
                let then = blanks(&at[end..]);
                let half = at.get(end + then).is_some_and(|c| ['반', '半'].contains(c));
                if half {
                    end += then + 1;
                }
                out.push(Num { n: n * 100 + if half { 50 } else { 0 }, unit, from: i, to: i + end });
                i += end;
                continue;
            }
        }
        // The rest of a long run of digits says nothing by itself.
        i += at.iter().take_while(|c| c.is_ascii_digit()).count().max(1);
    }
    out
}

/// How long something took: `3시간 30분` is one length. `7:30` may be a length too.
pub fn lengths(of: &[Num]) -> Vec<i64> {
    let mut out = vec![];
    let mut n = 0;
    while let Some(x) = of.get(n) {
        n += 1;
        match x.unit {
            Unit::Hour => {
                let more = of.get(n).filter(|y| y.n < 6_000 && y.from <= x.to + 1 && (y.unit == Unit::Minute || (y.unit == Unit::None && y.from == x.to)));
                out.push(x.n + more.map_or(0, |y| (y.n + 30) / 60));
                n += usize::from(more.is_some());
            }
            Unit::Minute => out.push((x.n + 30) / 60),
            Unit::Clock if x.n % 100 != 0 => out.push(x.n),
            _ => {}
        }
    }
    out
}

/// The whole text is one number of the kind, in hundredths.
pub fn read_value(text: &str, kind: item::Kind) -> Option<i64> {
    let text = text.trim();
    let (minus, text) = text.strip_prefix(['-', '−']).map_or((false, text), |t| (true, t.trim()));
    let text = text.trim_start_matches('₩').trim();
    let all = numbers(text);
    let (first, last) = (all.first()?, all.last()?);
    if first.from != 0 || last.to != text.chars().flat_map(char::to_lowercase).count() {
        return None;
    }
    let n = match (kind, &all[..]) {
        (item::Kind::Hours, [x]) if x.unit == Unit::None || (x.unit == Unit::Clock && text.contains([':', '：'])) => x.n,
        (item::Kind::Hours, _) => match lengths(&all)[..] {
            [n] if all.iter().all(|x| [Unit::Hour, Unit::Minute, Unit::None].contains(&x.unit)) => n,
            _ => return None,
        },
        (item::Kind::Days, [x]) if [Unit::None, Unit::Day].contains(&x.unit) => x.n,
        (item::Kind::Days, _) => return None,
        (_, [x]) if [Unit::None, Unit::Won].contains(&x.unit) => x.n,
        _ => return None,
    };
    Some(if minus { -n } else { n })
}

/// A full date only. `03/04/2026` is told apart by the language of the app, or not at all.
pub fn read_day(s: &str, lang: &str) -> Option<String> {
    let s = s.trim();
    // A sheet may add the time of day.
    let s = s.split_once(['T', ' ']).filter(|(d, t)| t.contains(':') && d.len() >= 8).map_or(s, |(d, _)| d);
    if s.chars().any(|c| !(c.is_ascii_digit() || " -./년월일年月日".contains(c))) {
        return None;
    }
    let n: Vec<&str> = s.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).collect();
    let of = |y: &str, m: &str, d: &str| day::read(&format!("{y}-{m:0>2}-{d:0>2}")).map(day::write);
    match n[..] {
        [x] if x.len() == 8 && x == s => of(&x[..4], &x[4..6], &x[6..]),
        [y, m, d] if y.len() == 4 => of(y, m, d),
        [a, b, y] if y.len() == 4 => {
            let (x, z) = (a.parse::<u32>().ok()?, b.parse::<u32>().ok()?);
            match lang {
                _ if x > 12 => of(y, b, a),
                _ if z > 12 || x == z => of(y, a, b),
                "en" => of(y, a, b),
                "es" | "fr" | "pt-BR" => of(y, b, a),
                _ => None,
            }
        }
        _ => None,
    }
}
