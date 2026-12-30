//! The one shape of a contract's words: the editor, the comparison, the clauses and Word files all use it.
use serde::{Deserialize, Serialize};
use serde_json::Value;

fn off(b: &bool) -> bool {
    !*b
}
fn zero(n: &u8) -> bool {
    *n == 0
}

/// Words with one look. `f` names the answer that was filled in here, `gap` marks a place still to fill in.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Span {
    pub x: String,
    #[serde(skip_serializing_if = "off")]
    pub b: bool,
    #[serde(skip_serializing_if = "off")]
    pub i: bool,
    #[serde(skip_serializing_if = "off")]
    pub u: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub f: String,
    #[serde(skip_serializing_if = "off")]
    pub gap: bool,
}

/// `t`: h1 (title), h2 (head of a clause), p, li, table, hr. `list`: num or dot. `align`: c, r, j.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Block {
    pub t: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub align: String,
    #[serde(skip_serializing_if = "zero")]
    pub indent: u8,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub list: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub s: Vec<Span>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<Vec<Vec<Span>>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Doc {
    pub b: Vec<Block>,
}

fn words(s: &[Span]) -> String {
    s.iter().map(|s| s.x.as_str()).collect()
}

impl Block {
    pub fn new(t: &str, text: &str) -> Self {
        Block { t: t.into(), s: vec![Span { x: text.into(), ..Span::default() }], ..Block::default() }
    }

    /// Cells of a row are parted by tabs, rows by line ends.
    pub fn text(&self) -> String {
        if self.t == "table" {
            return self.rows.iter().map(|r| r.iter().map(|c| words(c)).collect::<Vec<_>>().join("\t")).collect::<Vec<_>>().join("\n");
        }
        words(&self.s)
    }
}

impl Doc {
    pub fn read(text: &str) -> Self {
        serde_json::from_str(text).unwrap_or_default()
    }

    pub fn from(v: &Value) -> Self {
        serde_json::from_value(v.clone()).unwrap_or_default()
    }

    pub fn json(&self) -> Value {
        serde_json::to_value(self).unwrap_or_default()
    }

    /// Without the look, one block on each line.
    pub fn text(&self) -> String {
        self.b.iter().map(Block::text).collect::<Vec<_>>().join("\n")
    }
}

/// A stretch of one block, counted in UTF-16 units like the strings of the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct At {
    pub block: usize,
    pub from: usize,
    pub to: usize,
}

/// Blocks `from..to`. `place` is empty for what stands before the first clause.
#[derive(Clone, Debug, PartialEq)]
pub struct Clause {
    pub place: String,
    pub from: usize,
    pub to: usize,
}

pub fn units(s: &str) -> usize {
    s.encode_utf16().count()
}

fn byte_at(s: &str, unit: usize) -> usize {
    let mut n = 0;
    for (i, c) in s.char_indices() {
        if n >= unit {
            return i;
        }
        n += c.len_utf16();
    }
    s.len()
}

pub fn cut(s: &str, from: usize, to: usize) -> &str {
    &s[byte_at(s, from)..byte_at(s, to.max(from))]
}

/// At most `n` letters.
pub fn short(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

fn hangul(c: char) -> bool {
    ('가'..='힣').contains(&c)
}
pub fn kana(c: char) -> bool {
    ('ぁ'..='ヿ').contains(&c)
}
pub fn han(c: char) -> bool {
    ('一'..='鿿').contains(&c) || ('㐀'..='䶿').contains(&c)
}

/// The language a contract is written in.
pub fn lang_of(text: &str) -> &'static str {
    let (mut ko, mut ja, mut zh, mut all) = (0usize, 0usize, 0usize, 0usize);
    for c in text.chars().filter(|c| c.is_alphabetic()).take(20_000) {
        all += 1;
        ko += usize::from(hangul(c));
        ja += usize::from(kana(c));
        zh += usize::from(han(c));
    }
    if ko * 5 > all {
        return "ko";
    }
    if (ja + zh) * 3 > all {
        return if ja * 20 > ja + zh { "ja" } else { "zh-Hans" };
    }
    const COMMON: [(&str, &[&str]); 4] = [
        ("en", &["the", "of", "and", "shall", "this", "by", "or", "is", "any", "with"]),
        ("es", &["el", "los", "las", "del", "y", "una", "por", "con", "sin", "contrato"]),
        ("fr", &["le", "les", "des", "du", "et", "une", "par", "dans", "est", "contrat"]),
        ("pt-BR", &["o", "os", "das", "do", "e", "uma", "pelo", "não", "contrato", "ao"]),
    ];
    let mut score = [0usize; 4];
    for w in text.split(|c: char| !c.is_alphabetic()).take(5_000) {
        let w = w.to_lowercase();
        for (n, (_, list)) in COMMON.iter().enumerate() {
            score[n] += usize::from(list.contains(&w.as_str()));
        }
    }
    let best = (0..4).rev().max_by_key(|n| score[*n]).unwrap_or(0);
    if score[best] == 0 { "en" } else { COMMON[best].0 }
}

fn digit(c: char) -> Option<u32> {
    match c {
        '0'..='9' => Some(c as u32 - '0' as u32),
        '０'..='９' => Some(c as u32 - '０' as u32),
        _ => None,
    }
}

/// A number at `i` in digits or in Chinese numerals, and where it ends.
fn number(t: &[char], mut i: usize) -> Option<(u32, usize)> {
    let start = i;
    let mut n = 0u32;
    while let Some(d) = t.get(i).copied().and_then(digit) {
        n = n.checked_mul(10)?.checked_add(d)?;
        i += 1;
    }
    if i > start {
        return Some((n, i));
    }
    let (mut sum, mut last, mut any) = (0, None, false);
    while let Some(c) = t.get(i) {
        if let Some(d) = "〇一二三四五六七八九".chars().position(|k| k == *c) {
            last = Some(last.map_or(d as u32, |l: u32| l.saturating_mul(10).saturating_add(d as u32)));
        } else if let Some(unit) = [('十', 10), ('百', 100)].iter().find(|u| u.0 == *c).map(|u| u.1) {
            sum += last.take().unwrap_or(1u32).saturating_mul(unit);
        } else {
            break;
        }
        any = true;
        i += 1;
    }
    any.then(|| (sum + last.unwrap_or(0), i))
}

fn skip(t: &[char], mut i: usize) -> usize {
    while t.get(i).is_some_and(|c| c.is_whitespace()) {
        i += 1;
    }
    i
}

fn word(t: &[char], i: usize) -> (String, usize) {
    let n = t[i.min(t.len())..].iter().take_while(|c| c.is_alphabetic()).count();
    (t[i.min(t.len())..].iter().take(n).collect::<String>().to_lowercase(), i + n)
}

fn roman(w: &str) -> Option<u32> {
    let v = |c| match c {
        'i' => Some(1),
        'v' => Some(5),
        'x' => Some(10),
        'l' => Some(50),
        _ => None,
    };
    let n: Vec<u32> = w.chars().map(v).collect::<Option<_>>()?;
    let sum = (0..n.len()).fold(0i64, |s, i| if n.get(i + 1).is_some_and(|m| *m > n[i]) { s - i64::from(n[i]) } else { s + i64::from(n[i]) });
    u32::try_from(sum).ok().filter(|n| *n > 0)
}

fn ordinal(w: &str) -> Option<u32> {
    const NTH: [&[&str]; 10] = [
        &["primera", "primeira", "primero", "primeiro", "premier", "première", "first"],
        &["segunda", "segundo", "deuxième", "second"],
        &["tercera", "terceira", "tercero", "terceiro", "troisième", "third"],
        &["cuarta", "quarta", "cuarto", "quarto", "quatrième", "fourth"],
        &["quinta", "quinto", "cinquième", "fifth"],
        &["sexta", "sexto", "sixième", "sixth"],
        &["séptima", "sétima", "séptimo", "sétimo", "septième", "seventh"],
        &["octava", "oitava", "octavo", "oitavo", "huitième", "eighth"],
        &["novena", "nona", "noveno", "nono", "neuvième", "ninth"],
        &["décima", "décimo", "dixième", "tenth"],
    ];
    NTH.iter().position(|l| l.contains(&w)).map(|n| n as u32 + 1)
}

/// The name of a clause wherever it stands: `key` is its number, `label` how it is called.
#[derive(Clone, Debug, PartialEq)]
struct Named {
    key: String,
    label: String,
    end: usize,
    latin: bool,
}

fn named(t: &[char], i: usize) -> Option<Named> {
    let c = *t.get(i)?;
    if c == '제' || c == '第' {
        let (n, mut end) = number(t, skip(t, i + 1))?;
        let written: String = t[i + 1..end].iter().filter(|c| !c.is_whitespace()).collect();
        end = skip(t, end);
        let unit = *t.get(end)?;
        if !(c == '제' && unit == '조' || c == '第' && matches!(unit, '条' | '條')) {
            return None;
        }
        end += 1;
        let (mut key, mut label) = (n.to_string(), format!("{c}{written}{unit}"));
        if let Some(of) = t.get(end).filter(|c| matches!(c, '의' | 'の' | '之'))
            && let Some((m, e)) = number(t, skip(t, end + 1))
        {
            key = format!("{key}-{m}");
            label = format!("{label}{of}{m}");
            end = e;
        }
        return Some(Named { key, label, end, latin: false });
    }
    if !c.is_alphabetic() || i > 0 && t[i - 1].is_alphanumeric() {
        return None;
    }
    let (w, mut end) = word(t, i);
    if !["article", "section", "clause", "artículo", "articulo", "cláusula", "clausula", "artigo", "sección", "seção"].contains(&w.as_str()) {
        return None;
    }
    let at = skip(t, end);
    if at == end {
        return None;
    }
    let name: String = t[i..end].iter().collect();
    let written = |a: usize, b: usize| t[a..b].iter().collect::<String>();
    let (n, written) = if let Some((n, e)) = t[at..].first().and_then(|c| digit(*c)).and_then(|_| number(t, at)) {
        end = e;
        let said = written(at, e);
        if t.get(end) == Some(&'.') && matches!(t.get(end + 1), Some('º' | 'ª' | '°')) {
            end += 2;
        } else if matches!(t.get(end), Some('º' | 'ª' | '°')) {
            end += 1;
        } else if word(t, end).0 == "er" {
            end += 2;
        }
        (n, said)
    } else {
        let (w, e) = word(t, at);
        end = e;
        let mut said = written(at, e);
        let n = match ordinal(&w) {
            Some(10) => {
                let next = skip(t, e);
                let (w, e) = word(t, next);
                match ordinal(&w) {
                    Some(k) => {
                        end = e;
                        said = written(at, e);
                        10 + k
                    }
                    None => 10,
                }
            }
            Some(n) => n,
            None if written(at, e).chars().all(char::is_uppercase) => roman(&w)?,
            None => return None,
        };
        (n, said)
    };
    Some(Named { key: n.to_string(), label: format!("{name} {written}"), end, latin: true })
}

/// The head of a clause at the start of a line, not a sentence that only begins with the name of one.
fn head(text: &str) -> Option<Named> {
    let t: Vec<char> = text.chars().collect();
    let at = skip(&t, 0);
    let bare: String = t[at..].iter().filter(|c| !c.is_whitespace()).collect();
    for name in ["부칙", "전문", "附則", "附则", "前文", "序言"] {
        if bare.strip_prefix(name).is_some_and(|r| r.is_empty() || r.starts_with(['(', '（'])) {
            return Some(Named { key: name.into(), label: name.into(), end: t.len(), latin: false });
        }
    }
    let n = named(&t, at)?;
    let next = skip(&t, n.end);
    let Some(c) = t.get(next).copied() else { return Some(n) };
    if "([（【［「《<:：-–—―".contains(c) || matches!(c, '.' | '．' | '、') && t.get(next + 1).is_none_or(|c| digit(*c).is_none()) {
        return Some(n);
    }
    if next == n.end {
        return None;
    }
    let rest: String = t[next..].iter().collect();
    let fits = if n.latin {
        c.is_uppercase()
    } else {
        c != '제' && c != '第' && !["및 ", "또는 ", "내지 ", "와 ", "과 ", "및", "又は", "及び", "から", "和", "或"].iter().any(|w| rest.starts_with(w))
    };
    fits.then_some(n)
}

/// `5. Payment`: a head only in a contract that has no other kind.
fn numbered(text: &str) -> Option<(u32, usize)> {
    let t: Vec<char> = text.chars().collect();
    let (n, e) = t.first().and_then(|c| digit(*c)).and_then(|_| number(&t, 0))?;
    (matches!(t.get(e), Some('.' | '．' | '、')) && n > 0 && n < 200 && t.get(e + 1).is_some_and(|c| digit(*c).is_none())).then_some((n, e + 1))
}

/// The number of a paragraph in its clause.
fn item(text: &str, clause: &str) -> Option<u32> {
    let t: Vec<char> = text.trim_start().chars().collect();
    let c = *t.first()?;
    if ('①'..='⑳').contains(&c) {
        return Some(c as u32 - '①' as u32 + 1);
    }
    let open = usize::from(matches!(c, '제' | '第' | '(' | '（'));
    let (n, e) = number(&t, open)?;
    let after = t.get(e).copied();
    let fits = match c {
        '제' => after == Some('항'),
        '第' => matches!(after, Some('項' | '项' | '款')),
        '(' | '（' => matches!(after, Some(')' | '）')),
        _ if digit(c).is_none() => false,
        '０'..='９' => after.is_some_and(char::is_whitespace),
        _ if after == Some('.') && n.to_string() == clause && t.get(e + 1).copied().and_then(digit).is_some() => {
            return number(&t, e + 1).map(|(m, _)| m);
        }
        _ => matches!(after, Some('.' | ')' | '．')) && t.get(e + 1).is_none_or(|c| digit(*c).is_none()),
    };
    (fits && (1..100).contains(&n)).then_some(n)
}

/// Where every clause begins: its block, number and label.
pub fn heads(doc: &Doc) -> Vec<(usize, String, String)> {
    let line = |b: &Block| matches!(b.t.as_str(), "p" | "h1" | "h2");
    let found: Vec<_> = doc.b.iter().enumerate().filter(|(_, b)| line(b)).filter_map(|(n, b)| head(&b.text()).map(|h| (n, h.key, h.label))).collect();
    if !found.is_empty() {
        return found;
    }
    let all: Vec<(usize, u32, bool)> = doc.b.iter().enumerate().filter(|(_, b)| line(b)).filter_map(|(n, b)| numbered(&b.text()).map(|h| (n, h.0, b.t == "h2"))).collect();
    let only = all.iter().filter(|h| h.2).count() > 1;
    let mut last = 0;
    let mut out = vec![];
    for (n, k, _) in all.into_iter().filter(|h| h.2 || !only) {
        if k > last && k <= last + 3 {
            last = k;
            out.push((n, k.to_string(), format!("{k}.")));
        }
    }
    if out.len() > 1 { out } else { vec![] }
}

pub fn clauses(doc: &Doc) -> Vec<Clause> {
    let heads = heads(doc);
    let end = doc.b.len();
    if heads.is_empty() {
        let names = places(doc);
        return doc.b.iter().enumerate().filter(|(_, b)| !b.text().trim().is_empty()).map(|(n, _)| Clause { place: names[n].clone(), from: n, to: n + 1 }).collect();
    }
    let mut out = vec![];
    if heads[0].0 > 0 {
        out.push(Clause { place: String::new(), from: 0, to: heads[0].0 });
    }
    for (n, h) in heads.iter().enumerate() {
        out.push(Clause { place: h.2.clone(), from: h.0, to: heads.get(n + 1).map_or(end, |h| h.0) });
    }
    out
}

/// What each block is called: `제2조 2항`. Paragraphs of a paper without clauses are counted.
pub fn places(doc: &Doc) -> Vec<String> {
    let heads = heads(doc);
    let mut out = Vec::with_capacity(doc.b.len());
    if heads.is_empty() {
        let mut n = 0;
        for b in &doc.b {
            let counts = b.t != "h1" && b.t != "hr" && !b.text().trim().is_empty();
            n += usize::from(counts);
            out.push(if counts { format!("¶{n}") } else { String::new() });
        }
        return out;
    }
    let ja = doc.b.iter().any(|b| b.text().chars().any(kana));
    let (mut next, mut now, mut para) = (heads.iter().peekable(), None::<&(usize, String, String)>, None);
    for (n, b) in doc.b.iter().enumerate() {
        if next.peek().is_some_and(|h| h.0 == n) {
            now = next.next();
            para = None;
            out.push(now.map(|h| h.2.clone()).unwrap_or_default());
            continue;
        }
        let Some((_, key, label)) = now else {
            out.push(String::new());
            continue;
        };
        if b.t != "table" {
            para = item(&b.text(), key).or(para);
        }
        out.push(match (para, label.chars().next()) {
            (None, _) => label.clone(),
            (Some(p), Some('제')) => format!("{label} {p}항"),
            (Some(p), Some('第')) if ja => format!("{label} {p}項"),
            (Some(p), Some('第')) => format!("{label} 第{p}款"),
            (Some(p), Some('0'..='9')) => format!("{label}{p}"),
            (Some(p), _) => format!("{label}({p})"),
        });
    }
    out
}

pub fn place(doc: &Doc, block: usize) -> String {
    places(doc).get(block).cloned().unwrap_or_default()
}

/// Every place where the words name a clause: its number, where it is, and whether a law or another paper is meant.
pub fn refs(doc: &Doc) -> Vec<(String, At, bool)> {
    let heads: Vec<usize> = heads(doc).into_iter().map(|h| h.0).collect();
    let mut out = vec![];
    for (block, b) in doc.b.iter().enumerate().filter(|(_, b)| !b.s.is_empty()) {
        let text = b.text();
        let t: Vec<char> = text.chars().collect();
        let mut i = 0;
        let mut law = false;
        while i < t.len() {
            let Some(n) = named(&t, i) else {
                i += 1;
                continue;
            };
            if !(i == skip(&t, 0) && heads.contains(&block)) {
                let before: String = t[i.saturating_sub(8)..i].iter().collect();
                let before = before.trim_end();
                let after: String = t[n.end..].iter().take(24).collect::<String>().trim_start().to_lowercase();
                let same_law = law && before.ends_with([',', '및', '는', '와', '과', '、', '及', '和']);
                let of_law = before.ends_with(['법', '령', '」', '』', '》', '»', '칙', '法', '令', '则']) || before.to_lowercase().ends_with("act");
                let of_other = n.latin
                    && ["of the ", "of ", "del ", "de la ", "de ", "du ", "do ", "da "].iter().find_map(|p| after.strip_prefix(p)).is_some_and(|r| {
                        !["this", "agreement", "contract", "present", "presente", "contrat", "este", "esta", "acuerdo", "acordo"].iter().any(|w| r.starts_with(w))
                    });
                law = same_law || of_law || of_other;
                let from = units(&t[..i].iter().collect::<String>());
                let to = from + units(&t[i..n.end].iter().collect::<String>());
                out.push((n.key.clone(), At { block, from, to }, law));
            }
            i = n.end;
        }
    }
    out
}

const QUOTES: &str = "\"'“”‘’„‟«»‹›「」『』＂＇`´";

fn folded(c: char) -> Option<char> {
    if c.is_whitespace() || QUOTES.contains(c) || matches!(c, '\u{200b}' | '\u{feff}' | '\u{ad}') {
        return None;
    }
    let c = match c {
        '！'..='～' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
        '–' | '—' | '―' | '−' | '‐' | '‑' => '-',
        '…' => '.',
        '·' | '・' | 'ㆍ' => '·',
        _ => c,
    };
    c.to_lowercase().next()
}

/// Words without spaces, quotation marks and capitals.
pub fn fold(s: &str) -> String {
    s.chars().filter_map(folded).collect()
}

/// Where `quote` stands. Spaces and quotation marks may differ, and it may run over more than one block. Of several, the one at `place`.
pub fn find(doc: &Doc, quote: &str, place: &str) -> Vec<At> {
    let want: Vec<char> = quote.chars().filter_map(folded).collect();
    if want.is_empty() {
        return vec![];
    }
    let texts: Vec<Vec<char>> = doc.b.iter().map(|b| b.text().chars().collect()).collect();
    let mut hay: Vec<(char, usize, usize)> = vec![];
    for (b, t) in texts.iter().enumerate() {
        hay.extend(t.iter().enumerate().filter_map(|(i, c)| folded(*c).map(|f| (f, b, i))));
    }
    let hits: Vec<usize> = (0..(hay.len() + 1).saturating_sub(want.len())).filter(|i| want.iter().zip(&hay[*i..]).all(|(a, b)| *a == b.0)).collect();
    let part = |c: Option<&char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
    let whole = |i: usize| {
        let ((_, b, from), (_, e, to)) = (hay[i], hay[i + want.len() - 1]);
        !(from > 0 && part(texts[b].get(from)) && part(texts[b].get(from - 1)) || part(texts[e].get(to)) && part(texts[e].get(to + 1)))
    };
    let kept: Vec<usize> = hits.iter().copied().filter(|i| whole(*i)).collect();
    let hits = if kept.is_empty() { hits } else { kept };
    let names = if hits.len() > 1 && !place.is_empty() { places(doc) } else { vec![] };
    let at = |i: &&usize| names.get(hay[**i].1);
    let clause = place.split([' ', '(']).next().unwrap_or_default();
    let Some(&hit) = hits
        .iter()
        .find(|i| at(i).is_some_and(|p| p == place))
        .or_else(|| hits.iter().find(|i| at(i).is_some_and(|p| !clause.is_empty() && p.split([' ', '(']).next() == Some(clause))))
        .or(hits.first())
    else {
        return vec![];
    };
    let (mut first, mut last) = ((hay[hit].1, hay[hit].2), (hay[hit + want.len() - 1].1, hay[hit + want.len() - 1].2));
    let mark = |c: Option<&char>| c.is_some_and(|c| QUOTES.contains(*c));
    if quote.trim_start().starts_with(|c| QUOTES.contains(c)) && first.1 > 0 && mark(texts[first.0].get(first.1 - 1)) {
        first.1 -= 1;
    }
    if quote.trim_end().ends_with(|c| QUOTES.contains(c)) && mark(texts[last.0].get(last.1 + 1)) {
        last.1 += 1;
    }
    let upto = |b: usize, n: usize| texts[b][..n].iter().map(|c| c.len_utf16()).sum::<usize>();
    (first.0..=last.0)
        .map(|b| At { block: b, from: if b == first.0 { upto(b, first.1) } else { 0 }, to: upto(b, if b == last.0 { last.1 + 1 } else { texts[b].len() }) })
        .filter(|a| a.to > a.from)
        .collect()
}

pub fn words_at(doc: &Doc, at: &[At]) -> String {
    at.iter().filter_map(|a| doc.b.get(a.block).map(|b| cut(&b.text(), a.from, a.to).to_string())).collect::<Vec<_>>().join("\n")
}

/// One change of the words, with what it takes to put it back.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Undo {
    at: usize,
    before: Vec<Block>,
    after: Vec<Block>,
    old: String,
    new: String,
    prev: String,
}

fn same_look(a: &Span, b: &Span) -> bool {
    (a.b, a.i, a.u, a.gap, &a.f) == (b.b, b.i, b.u, b.gap, &b.f)
}

fn tidy(s: &mut Vec<Span>) {
    s.retain(|s| !s.x.is_empty());
    s.dedup_by(|b, a| same_look(a, b) && !a.gap && a.f.is_empty() && {
        a.x.push_str(&b.x);
        true
    });
}

/// Puts `text` in place of `from..to`, with the look of the letters it replaces.
fn splice(s: &mut Vec<Span>, from: usize, to: usize, text: &str) {
    let mut out: Vec<Span> = vec![];
    let (mut at, mut put) = (0, false);
    let plain = |s: &Span| Span { x: text.into(), b: s.b, i: s.i, u: s.u, ..Span::default() };
    for one in s.drain(..) {
        let len = units(&one.x);
        let (a, z) = (from.saturating_sub(at).min(len), to.saturating_sub(at).min(len));
        let touched = at < to && at + len > from || from == to && at + len >= from && !put;
        if !touched {
            out.push(one);
        } else {
            let (left, right) = (cut(&one.x, 0, a).to_string(), cut(&one.x, z, len).to_string());
            let look = plain(&one);
            let cut_off = !left.is_empty() && !right.is_empty() || z > a;
            let rest = |x| Span { x, gap: one.gap && !cut_off, f: if cut_off { String::new() } else { one.f.clone() }, ..one.clone() };
            out.push(rest(left));
            if !put {
                out.push(look);
                put = true;
            }
            out.push(rest(right));
        }
        at += len;
    }
    if !put {
        out.push(Span { x: text.into(), ..Span::default() });
    }
    tidy(&mut out);
    *s = out;
}

impl Block {
    /// The words of a table are parted by one letter between cells, as `text` writes them.
    fn edit(&mut self, from: usize, to: usize, text: &str) -> bool {
        if self.t != "table" {
            splice(&mut self.s, from, to, text);
            return true;
        }
        let mut at = 0;
        for cell in self.rows.iter_mut().flatten() {
            let len = units(&words(cell));
            if from >= at && to <= at + len {
                splice(cell, from - at, to - at, &text.replace(['\n', '\t'], " "));
                return true;
            }
            at += len + 1;
        }
        false
    }

    /// Changes only the words that differ, so the look of the others stays.
    fn rewrite(&mut self, from: usize, to: usize, new: &str) -> bool {
        let old = cut(&self.text(), from, to).to_string();
        crate::diff::edits(&old, new).iter().rev().all(|e| self.edit(from + e.from, from + e.to, &e.text))
    }
}

fn lines(new: &str) -> Vec<&str> {
    new.lines().map(str::trim).filter(|l| !l.is_empty()).collect()
}

/// `None` when the words cannot be changed there.
pub fn replace(doc: &mut Doc, at: &[At], new: &str) -> Option<Undo> {
    let (first, last) = (at.first()?.block, at.last()?.block);
    let (new_lines, old) = (lines(new), words_at(doc, at));
    let before = doc.b.get(first..=last)?.to_vec();
    let mut blocks = before.clone();
    let like = Block { s: vec![], rows: vec![], t: if before[before.len() - 1].t == "h2" { "p".into() } else { before[before.len() - 1].t.clone() }, ..before[before.len() - 1].clone() };
    let mut tail = vec![];
    if blocks.len() == 1 && blocks[0].t == "table" {
        blocks[0].rewrite(at[0].from, at[0].to, &new_lines.join(" ")).then_some(())?;
    } else {
        for (n, a) in at.iter().enumerate() {
            let b = &mut blocks[a.block - first];
            b.rewrite(a.from, a.to, new_lines.get(n).copied().unwrap_or("")).then_some(())?;
        }
        for line in new_lines.iter().skip(at.len()) {
            tail.push(dressed(line, &like));
        }
        let emptied: Vec<bool> = blocks.iter().enumerate().map(|(n, b)| b.text().trim().is_empty() && !before[n].text().trim().is_empty()).collect();
        let mut n = 0;
        blocks.retain(|_| {
            n += 1;
            !emptied[n - 1]
        });
    }
    blocks.extend(tail);
    let prev = first.checked_sub(1).map(|p| doc.b[p].text()).unwrap_or_default();
    doc.b.splice(first..=last, blocks.clone());
    Some(Undo { at: first, before, after: blocks, old, new: new_lines.join("\n"), prev })
}

fn dressed(line: &str, like: &Block) -> Block {
    if head(line).is_some() { Block::new("h2", line) } else { Block { s: vec![Span { x: line.into(), ..Span::default() }], ..like.clone() } }
}

/// New paragraphs after `block`.
pub fn insert(doc: &mut Doc, block: usize, new: &str) -> Undo {
    let block = block.min(doc.b.len().saturating_sub(1));
    let like = doc.b.get(block).filter(|b| b.t == "p" || b.t == "li").map_or_else(|| Block { t: "p".into(), ..Block::default() }, |b| Block { s: vec![], rows: vec![], ..b.clone() });
    let after: Vec<Block> = lines(new).into_iter().map(|l| dressed(l, &like)).collect();
    let at = (block + 1).min(doc.b.len());
    let prev = at.checked_sub(1).map(|p| doc.b[p].text()).unwrap_or_default();
    doc.b.splice(at..at, after.clone());
    Undo { at, before: vec![], after, old: String::new(), new: lines(new).join("\n"), prev }
}

/// A line of the end of a contract: the day, who signs, where they live, or that both keep a copy.
fn closing(text: &str) -> bool {
    const SIGNERS: [&str; 15] = ["갑", "을", "병", "甲方", "乙方", "丙方", "甲", "乙", "丙", "party a", "party b", "parte a", "parte b", "partie a", "partie b"];
    const LABELS: [&str; 44] = [
        "주소", "상호", "성명", "이름", "대표자", "대표이사", "대표", "서명", "사업자등록번호", "주민등록번호", "생년월일", "연락처", "전화", "住所", "氏名", "会社名", "代表者", "代表", "日付", "地址", "法定代表人", "签字", "盖章", "日期", "联系电话", "by", "name", "title", "date",
        "signature", "signed", "address", "firma", "nombre", "fecha", "domicilio", "assinatura", "nome", "data", "nom", "adresse", "por", "pour", "endereço",
    ];
    const SEALS: [&str; 8] = ["(인)", "(서명)", "(印)", "(盖章)", "(签字)", "㊞", "____", "(signature)"];
    const COPIES: [&str; 17] = [
        "각1부", "각각1부", "1부씩", "1통씩", "各1通", "各自1通", "記名押印のうえ", "以下无正文", "inwitnesswhereof", "enpruebadeconformidad", "enfedelocual", "enteradasdelcontenido", "faiten", "endeuxexemplaires", "eporestarem", "emduasvias", "assinamopresente",
    ];
    let line: String = text.trim().to_lowercase().chars().map(|c| match c { '（' => '(', '）' => ')', '：' => ':', c => c }).collect();
    let sentence = line.ends_with(['.', '。', ';']) || line.ends_with("다");
    if line.is_empty() || line.chars().count() > 400 {
        return false;
    }
    if COPIES.iter().any(|w| fold(&line).contains(w)) {
        return true;
    }
    if dated(&line) {
        return true;
    }
    if sentence || line.chars().count() > 120 {
        return false;
    }
    let bare = line.trim_start_matches(|c: char| c.is_whitespace() || QUOTES.contains(c) || matches!(c, '(' | '[' | '<'));
    let after = |w: &str| bare.strip_prefix(w).map(|r| r.trim_start_matches(|c: char| QUOTES.contains(c) || matches!(c, ')' | ']' | '>')));
    SEALS.iter().any(|w| line.contains(w))
        || SIGNERS.iter().any(|w| after(w).is_some_and(|r| r.is_empty() || r.starts_with(|c: char| c == ':' || c.is_whitespace())))
        || LABELS.iter().any(|w| after(w).is_some_and(|r| r.trim_start().starts_with(':')))
}

/// Nothing but a day, written out or left open.
fn dated(line: &str) -> bool {
    const WORDS: [&str; 62] = [
        "년", "월", "일", "年", "月", "日", "令和", "平成", "january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december", "enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre",
        "octubre", "noviembre", "diciembre", "janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre", "janeiro", "fevereiro", "março", "maio", "junho", "julho", "setembro", "outubro", "novembro",
        "dezembro", "계약일", "체결일", "작성일", "date", "le", "de", "del", "of",
    ];
    let mut names = 0;
    let known = line.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()).all(|w| {
        let fits = WORDS.contains(&w);
        names += usize::from(fits && !["le", "de", "del", "of"].contains(&w));
        fits
    });
    let numbers = line.split(|c: char| !c.is_ascii_digit()).filter(|w| !w.is_empty()).count();
    known && line.chars().count() <= 60 && (names > 0 && (numbers > 0 || names > 2) || numbers == 3 && line.contains(['.', '-', '/']))
}

/// Up to where the clauses go from block `from` on, without the lines that are signed.
fn body_end(doc: &Doc, from: usize) -> usize {
    let texts: Vec<String> = doc.b.iter().map(Block::text).collect();
    let says = |t: &str| item(t, "").is_some() || t.trim().chars().count() >= 15 && (t.trim_end().ends_with(['.', '。']) || t.trim_end().ends_with("다"));
    let signed = (from..texts.len()).find(|n| closing(&texts[*n]) && !texts[*n + 1..].iter().any(|t| says(t) && !closing(t))).unwrap_or(texts.len());
    (from..signed).rev().find(|n| !texts[*n].trim().is_empty()).map_or(from, |n| n + 1)
}

/// The last clause that has a number: its head, and where its words end.
fn last_clause(doc: &Doc) -> Option<(usize, usize)> {
    let heads = heads(doc);
    let n = heads.iter().rposition(|h| h.1.starts_with(|c: char| c.is_ascii_digit()))?;
    Some((heads[n].0, heads.get(n + 1).map_or_else(|| body_end(doc, heads[n].0), |h| h.0)))
}

/// The block that a new clause goes after.
pub fn tail(doc: &Doc) -> Option<usize> {
    let end = last_clause(doc).map_or_else(|| body_end(doc, 0), |c| c.1);
    (0..end).rev().find(|n| !doc.b[*n].text().trim().is_empty())
}

fn hanzi(n: u32) -> String {
    let digit = |n: u32| "〇一二三四五六七八九".chars().nth(n as usize).unwrap_or('〇').to_string();
    match (n / 10, n % 10) {
        (0, k) => digit(k),
        (t, k) => format!("{}十{}", if t > 1 { digit(t) } else { String::new() }, if k > 0 { digit(k) } else { String::new() }),
    }
}

fn romans(mut n: u32) -> String {
    let mut out = String::new();
    for (k, w) in [(50, "L"), (40, "XL"), (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")] {
        while n >= k {
            out.push_str(w);
            n -= k;
        }
    }
    out
}

/// The head of the clause after the last one, written the same way, and whether its words go on in the same line.
fn next_head(doc: &Doc, title: &str) -> Option<(String, bool)> {
    let text = doc.b[last_clause(doc)?.0].text();
    let t: Vec<char> = text.chars().collect();
    let at = skip(&t, 0);
    let part = |a: usize, b: usize| t[a..b].iter().collect::<String>();
    let (label, end) = if let Some(n) = named(&t, at) {
        let from = if n.latin { skip(&t, word(&t, at).1) } else { skip(&t, at + 1) };
        let next = n.key.split('-').next()?.parse::<u32>().ok()? + 1;
        let label = match number(&t, from).filter(|_| digit(t[from]).is_some()) {
            Some((_, to)) if n.latin => {
                let rest = part(to, n.end);
                format!("{}{next}{}", part(at, from), if rest == "er" { "" } else { &rest })
            }
            Some((_, to)) => format!("{}{next}{}", part(at, from), part(to, skip(&t, to) + 1)),
            None if n.latin => format!("{}{}", part(at, from), if roman(&word(&t, from).0).is_some() { romans(next) } else { next.to_string() }),
            None => {
                let (_, to) = number(&t, from)?;
                format!("{}{}{}", part(at, from), if next < 100 { hanzi(next) } else { next.to_string() }, part(to, skip(&t, to) + 1))
            }
        };
        (label, n.end)
    } else {
        let (n, end) = numbered(&text)?;
        (format!("{}{}", n + 1, t[end - 1]), end)
    };
    let first = (end..t.len()).find(|n| t[*n].is_alphanumeric()).unwrap_or(t.len());
    let lead = part(end, first);
    let title = if text.chars().any(char::is_lowercase) || !text.chars().any(char::is_uppercase) { title.trim().to_string() } else { title.trim().to_uppercase() };
    let pair = [('(', ')'), ('（', '）'), ('[', ']'), ('【', '】'), ('［', '］'), ('「', '」'), ('《', '》'), ('<', '>')].into_iter().find(|p| lead.contains(p.0));
    if let Some((_, close)) = pair {
        let to = (first..t.len()).find(|n| t[*n] == close);
        let more = to.is_some_and(|n| t[n + 1..].iter().any(|c| c.is_alphanumeric()));
        return Some((if title.is_empty() { label } else { format!("{label}{lead}{title}{close}") }, more));
    }
    let rest = part(first, t.len());
    let words = rest.chars().count() > 60 || rest.ends_with("다.") || rest.ends_with('。');
    Some(match (rest.is_empty(), words) {
        (true, _) => (format!("{label}{}", lead.trim_end()), false),
        (_, true) => (format!("{label}{}", lead.trim_end()), true),
        _ if title.is_empty() => (label, false),
        _ => (format!("{label}{lead}{title}"), false),
    })
}

/// How the head of a new clause will read. Empty in a paper without clauses.
pub fn new_head(doc: &Doc, title: &str) -> String {
    next_head(doc, title).map(|h| h.0).unwrap_or_default()
}

/// A new clause after the last one, before the lines that are signed.
pub fn add_clause(doc: &mut Doc, title: &str, new: &str) -> Option<Undo> {
    let block = tail(doc)?;
    let Some((head, same_line)) = next_head(doc, title) else { return Some(insert(doc, block, new)) };
    let old = last_clause(doc)?.0;
    let spaced = old > 0 && doc.b[old - 1].text().trim().is_empty();
    let look = |b: &Block, last: bool| if last { b.s.last() } else { b.s.iter().find(|s| !s.x.trim().is_empty()) }.map(|s| Span { x: String::new(), f: String::new(), gap: false, ..s.clone() }).unwrap_or_default();
    let like = doc.b[old].clone();
    let mut first = Block { s: vec![Span { x: head, ..look(&like, false) }], ..like.clone() };
    let mut words = lines(new);
    if same_line && !words.is_empty() {
        first.s.push(Span { x: format!(" {}", words.remove(0)), ..look(&like, true) });
    }
    let plain = Block { t: "p".into(), ..Block::default() };
    let like = doc.b[(old + 1).min(block)..=block].iter().find(|b| b.t == "p").map_or(plain, |b| Block { s: vec![], rows: vec![], ..b.clone() });
    let body = words.into_iter().map(|l| Block { s: vec![Span { x: l.into(), ..Span::default() }], ..like.clone() });
    let gap = spaced.then(|| doc.b[old - 1].clone());
    let after: Vec<Block> = gap.into_iter().chain([first]).chain(body).collect();
    let (at, prev) = (block + 1, doc.b[block].text());
    doc.b.splice(at..at, after.clone());
    Some(Undo { at, before: vec![], new: after.iter().map(Block::text).collect::<Vec<_>>().join("\n"), after, old: String::new(), prev })
}

/// Puts back what `replace` or `insert` changed. `false` when the words were changed again since.
pub fn undo(doc: &mut Doc, u: &Undo, place: &str) -> bool {
    let after: Vec<String> = u.after.iter().map(Block::text).collect();
    let same = |p: usize| {
        if after.is_empty() {
            return if p == 0 { u.prev.is_empty() } else { doc.b[p - 1].text() == u.prev };
        }
        p + after.len() <= doc.b.len() && after.iter().zip(&doc.b[p..]).all(|(a, b)| *a == b.text())
    };
    if let Some(p) = (0..=doc.b.len()).filter(|p| same(*p)).min_by_key(|p| p.abs_diff(u.at)) {
        doc.b.splice(p..p + after.len(), u.before.clone());
        return true;
    }
    if u.before.len() != 1 || u.after.len() != 1 || u.new.is_empty() || u.new.contains('\n') {
        return false;
    }
    let at = find(doc, &u.new, place);
    at.len() == 1 && replace(doc, &at, &u.old).is_some()
}

/// `[   ]` or `[ name ]` in plain words: from, to.
fn holes(text: &str) -> Vec<(usize, usize)> {
    let mut out = vec![];
    let (mut unit, mut open) = (0, None);
    for c in text.chars() {
        match c {
            '[' | '［' => open = Some((unit, String::new())),
            ']' | '］' => {
                if let Some((from, inside)) = open.take()
                    && inside.starts_with(char::is_whitespace)
                    && inside.ends_with(char::is_whitespace)
                    && units(&inside) <= 80
                {
                    out.push((from, unit + 1));
                }
            }
            _ => {
                if let Some((_, inside)) = &mut open {
                    inside.push(c);
                }
            }
        }
        unit += c.len_utf16();
    }
    out
}

/// Places still to fill in, each answer once.
pub fn gaps(doc: &Doc) -> Vec<(String, String, At)> {
    let mut out: Vec<(String, String, At)> = vec![];
    for (block, b) in doc.b.iter().enumerate() {
        let text = b.text();
        let cells: Vec<&Span> = b.s.iter().chain(b.rows.iter().flatten().flatten()).collect();
        for (from, to) in holes(&text) {
            let x = cut(&text, from, to).to_string();
            let f = cells.iter().find(|s| s.gap && s.x == x).map(|s| s.f.clone()).unwrap_or_default();
            if f.is_empty() || !out.iter().any(|g| g.0 == f) {
                out.push((f, x, At { block, from, to }));
            }
        }
    }
    out
}

/// Makes the holes of a paper written by the model look like those of a form.
pub fn mark_gaps(doc: &mut Doc) {
    for b in doc.b.iter_mut().filter(|b| b.t != "table") {
        for (from, to) in holes(&b.text()).into_iter().rev() {
            let x = cut(&b.text(), from, to).to_string();
            let mark = format!("\u{1}{x}\u{1}");
            splice(&mut b.s, from, to, &mark);
            b.s = std::mem::take(&mut b.s)
                .into_iter()
                .flat_map(|s| {
                    let parts: Vec<Span> = s.x.split('\u{1}').enumerate().map(|(n, x)| Span { x: x.into(), gap: s.gap || n % 2 == 1, ..s.clone() }).collect();
                    parts
                })
                .filter(|s| !s.x.is_empty())
                .collect();
        }
    }
}

fn bold(line: &str) -> Vec<Span> {
    let parts: Vec<&str> = line.split("**").collect();
    if parts.len().is_multiple_of(2) {
        return vec![Span { x: line.into(), ..Span::default() }];
    }
    parts.iter().enumerate().filter(|(_, x)| !x.is_empty()).map(|(n, x)| Span { x: (*x).into(), b: n % 2 == 1, ..Span::default() }).collect()
}

/// `제1조 (목적) 이 계약은…` on one line becomes a head and a paragraph.
fn part_head(line: &str) -> (String, String) {
    let t: Vec<char> = line.chars().collect();
    if let Some(n) = named(&t, 0) {
        let open = skip(&t, n.end);
        if matches!(t.get(open), Some('(' | '（' | '[' | '【' | '［'))
            && let Some(len) = t[open..].iter().take(60).position(|c| matches!(c, ')' | '）' | ']' | '】' | '］'))
        {
            let (h, rest) = t.split_at(open + len + 1);
            return (h.iter().collect(), rest.iter().collect::<String>().trim().to_string());
        }
    }
    (line.to_string(), String::new())
}

/// Finds the title and the heads of clauses among plain paragraphs.
pub fn dress(doc: &mut Doc) {
    let mut out: Vec<Block> = vec![];
    for b in doc.b.drain(..) {
        let text = b.text();
        if b.t == "p" && head(&text).is_some() {
            let (h, rest) = part_head(text.trim());
            out.push(Block { align: b.align.clone(), ..Block::new("h2", &h) });
            if !rest.is_empty() {
                out.push(Block::new("p", &rest));
            }
        } else {
            out.push(b);
        }
    }
    doc.b = out;
    if !doc.b.iter().any(|b| b.t == "h1")
        && let Some(b) = doc.b.iter_mut().find(|b| !b.text().trim().is_empty())
        && matches!(b.t.as_str(), "p" | "h2")
    {
        let text = b.text();
        let title = text.chars().count() <= 60 && !text.contains([':', '：', '\t']) && !text.trim_end().ends_with(['.', '。', ',', ';']);
        if title && head(&text).is_none() && item(&text, "").is_none() {
            b.t = "h1".into();
            b.align.clear();
        }
    }
    let plain: Vec<usize> = heads(doc).into_iter().filter(|h| h.2.ends_with('.')).map(|h| h.0).collect();
    for n in plain {
        let b = &mut doc.b[n];
        if b.t == "p" && b.text().chars().count() <= 80 && !b.text().trim_end().ends_with(['.', '。', ';']) {
            b.t = "h2".into();
        }
    }
}

/// A paper out of plain words: the first short line is its title, the heads of clauses are found, light marks (`#`, `-`, `**`) are read.
pub fn plain(text: &str) -> Doc {
    let mut doc = Doc::default();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line: String = line.trim().chars().filter(|c| *c == '\t' || !c.is_control()).collect();
        if line.is_empty() {
            continue;
        }
        let marked = [("# ", "h1"), ("## ", "h2"), ("### ", "h2"), ("#### ", "h2")].iter().find_map(|(m, t)| line.strip_prefix(m).map(|r| (*t, r)));
        let point = ["- ", "* ", "• ", "· "].iter().find_map(|m| line.strip_prefix(m));
        doc.b.push(if matches!(line.as_str(), "---" | "***" | "___") {
            Block { t: "hr".into(), ..Block::default() }
        } else if let Some((t, rest)) = marked {
            Block::new(if t == "h1" && doc.b.iter().any(|b| b.t == "h1") { "h2" } else { t }, &rest.replace("**", ""))
        } else if let Some(rest) = point {
            Block { t: "li".into(), list: "dot".into(), s: bold(rest), ..Block::default() }
        } else {
            Block { t: "p".into(), s: bold(&line), ..Block::default() }
        });
    }
    for b in &mut doc.b {
        if b.t == "p" && head(&b.text()).is_some() {
            b.s = vec![Span { x: b.text(), ..Span::default() }];
        }
    }
    dress(&mut doc);
    doc
}

/// Words with the marks of lists, for a text file.
pub fn txt(doc: &Doc) -> String {
    let mut n = 0;
    let mut out = String::new();
    for b in &doc.b {
        let num = b.t == "li" && b.list == "num";
        n = if num { n + 1 } else { 0 };
        if b.t == "h2" && !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&"  ".repeat(b.indent as usize));
        match b.t.as_str() {
            "li" if num => out.push_str(&format!("{n}. ")),
            "li" => out.push_str("- "),
            "hr" => out.push_str("---"),
            _ => {}
        }
        out.push_str(&b.text());
        out.push('\n');
    }
    out
}

/// What the screen sends is kept only in the shapes of a paper.
pub fn clean(v: &Value) -> Doc {
    let mut doc = Doc::from(v);
    let tame = |s: &mut Vec<Span>| {
        for s in s.iter_mut() {
            s.x.retain(|c| c != '\u{0}');
            if s.x.contains(['\n', '\r']) {
                s.x = s.x.replace("\r\n", " ").replace(['\n', '\r'], " ");
            }
            s.f = short(&s.f, 60);
        }
        tidy(s);
    };
    for b in &mut doc.b {
        if !["h1", "h2", "p", "li", "table", "hr"].contains(&b.t.as_str()) {
            b.t = "p".into();
        }
        b.indent = b.indent.min(4);
        if !["c", "r", "j"].contains(&b.align.as_str()) {
            b.align.clear();
        }
        if b.t != "li" {
            b.list.clear();
        } else if b.list != "num" {
            b.list = "dot".into();
        }
        if b.t == "table" {
            b.s.clear();
            b.rows.iter_mut().flatten().for_each(tame);
        } else {
            b.rows.clear();
            tame(&mut b.s);
        }
    }
    doc.b.truncate(20_000);
    doc
}

/// Runs of whole clauses, each with no more than `max` letters where the clauses allow it.
pub fn parts(doc: &Doc, max: usize) -> Vec<Vec<(String, String)>> {
    let names = places(doc);
    let mut out: Vec<Vec<(String, String)>> = vec![];
    let mut size = 0;
    for c in clauses(doc) {
        let mut own: Vec<(String, String)> = vec![];
        let mut len = 0;
        for (b, name) in doc.b[c.from..c.to].iter().zip(&names[c.from..c.to]) {
            let mut text = b.text();
            while !text.trim().is_empty() {
                let bit = short(&text, max);
                text = text[bit.len()..].to_string();
                let now = bit.chars().count();
                if len + now > max && !own.is_empty() {
                    if size > 0 {
                        size = 0;
                    }
                    out.push(std::mem::take(&mut own));
                    len = 0;
                }
                len += now;
                own.push((name.clone(), bit));
            }
        }
        if own.is_empty() {
            continue;
        }
        if out.is_empty() || size == 0 || size + len > max {
            out.push(own);
            size = len;
        } else if let Some(last) = out.last_mut() {
            last.extend(own);
            size += len;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const NDA: &str = "비밀유지계약서\n갑과 을은 다음과 같이 계약한다.\n제1조 (목적)\n이 계약은 제2조에 따른 정보를 지킨다.\n제 2 조 (비밀정보의 정의)\n① “비밀정보”란 갑이 준 정보를 말한다.\n② 구두 또는 회의에서 공개한 정보는 7일 안에 알린다.\n제2조에 따라 을은 의무를 진다.\n제3조의2 (기간)\n이 계약은 1년으로 한다.";

    #[test]
    fn finds_clauses() {
        let d = plain(NDA);
        assert_eq!(d.b.iter().map(|b| b.t.as_str()).collect::<Vec<_>>(), ["h1", "p", "h2", "p", "h2", "p", "p", "p", "h2", "p"]);
        assert_eq!(clauses(&d).iter().map(|c| c.place.as_str()).collect::<Vec<_>>(), ["", "제1조", "제2조", "제3조의2"]);
        assert_eq!([1, 3, 5, 6, 9].map(|n| place(&d, n)), ["", "제1조", "제2조 1항", "제2조 2항", "제3조의2"]);
    }

    #[test]
    fn finds_clauses_in_seven_languages() {
        for (lang, text, want) in [
            ("en", "Service Agreement\nThis is the agreement of the parties.\nArticle 1. Purpose\nThe parties agree.\nArticle 2 (Term)\n2.1 One year.\n2.2 Section 5 of the Act applies and it is by law.\nSection 1 of this is not a head.", "Article 2(2)"),
            ("ja", "業務委託契約書\n甲と乙は契約する。\n第1条（目的）\n目的を定める。\n第2条（期間）\n1 期間は1年とする。\n２　更新する。\n第2条に従い行う。", "第2条 2項"),
            ("zh-Hans", "服务合同\n甲方和乙方签订本合同。\n第一条 目的\n双方同意。\n第十二条 期限\n1. 合同期限为一年。\n2. 可以续签。\n第一条规定的内容。", "第十二条 第2款"),
            ("es", "Contrato de servicios\nLas partes acuerdan el contrato y los pagos.\nCLÁUSULA PRIMERA.- Objeto\nEl objeto.\nCláusula 2. Plazo\n(1) Un año.\n(2) Se renueva por una vez con aviso.\nCláusula 2 del contrato.", "Cláusula 2(2)"),
            ("fr", "Contrat de prestation\nLes parties et le client.\nArticle 1er - Objet\nObjet du contrat dans les cas.\nArticle 2 : Durée\n2.1 Un an.\n2.2 Le contrat est reconduit par une lettre.\narticle 2 du code.", "Article 2(2)"),
            ("pt-BR", "Contrato de serviços\nAs partes e o cliente.\nCláusula 1ª - Objeto\nO objeto do contrato.\nArtigo 2º (Prazo)\n1. Um ano.\n2. O prazo não pode ser menor e uma parte avisa.\nartigo 2 do código.", "Artigo 2(2)"),
        ] {
            let d = plain(text);
            assert_eq!(lang_of(text), lang);
            assert_eq!(clauses(&d).len(), 3, "{lang}: {:?}", clauses(&d));
            assert_eq!(places(&d)[6], want);
            assert_eq!(places(&d).last().unwrap(), want);
        }
        let d = plain("Lease\nThe parties agree.\n1. Rent\nThe rent is due.\n1) monthly\n2) in advance\n2. Term\n2.1 One year.\n2.2 No renewal.\n4. End\nBy notice.");
        assert_eq!(heads(&d).iter().map(|h| h.1.as_str()).collect::<Vec<_>>(), ["1", "2", "4"]);
        assert_eq!(place(&d, 8), "2.2");
        let d = plain("각서\n빌린 돈을 갚는다.\n늦으면 이자를 낸다.");
        assert_eq!(places(&d), ["", "¶1", "¶2"]);
    }

    #[test]
    fn finds_words() {
        let d = plain(NDA);
        assert_eq!(find(&d, "\"비밀정보\"란  갑이", ""), [At { block: 5, from: 2, to: 12 }]);
        assert_eq!(words_at(&d, &find(&d, "“비밀정보”란", "")), "“비밀정보”란");
        assert_eq!(find(&d, "말한다. ② 구두 또는", "").len(), 2);
        assert_eq!((find(&d, "이 계약은", "")[0].block, find(&d, "이 계약은", "제3조의2")[0].block), (3, 9));
        assert!(find(&d, "없는 말", "").is_empty() && find(&d, "  “”", "").is_empty());
        let d = plain("각서\n총 11년\n그리고 1년");
        assert_eq!(find(&d, "1년", ""), [At { block: 2, from: 4, to: 6 }]);
    }

    #[test]
    fn changes_words_and_puts_them_back() {
        let mut d = plain(NDA);
        d.b[6].s = vec![Span { x: "② 구두 또는 ".into(), ..Span::default() }, Span { x: "회의에서".into(), b: true, ..Span::default() }, Span { x: " 공개한 정보는 7일 안에 알린다.".into(), ..Span::default() }];
        let first = d.clone();
        let at = find(&d, "② 구두 또는 회의에서 공개한 정보는 7일 안에 알린다.", "");
        let u = replace(&mut d, &at, "② 구두 또는 회의에서 공개한 정보는 30일 안에 알린다.").unwrap();
        assert_eq!(d.b[6].text(), "② 구두 또는 회의에서 공개한 정보는 30일 안에 알린다.");
        assert!(d.b[6].s[1].b);
        let at = find(&d, "공개한 정보는", "");
        let v = replace(&mut d, &at, "밝힌 정보는").unwrap();
        assert!(!undo(&mut d, &u, "제2조 2항") || d.b[6].text().contains("7일"));
        assert!(undo(&mut d, &v, ""));
        let _ = undo(&mut d, &u, "");
        assert_eq!(d.text(), first.text());

        for (paper, head, before) in [
            ("비밀유지계약서\n제1조 (목적)\n가나다.\n제6조 (계약기간)\n① 1년으로 한다.\n② 종료 후 3년간 존속한다.\n2026년 2월 1일\n갑: 주식회사 가나 대표이사 홍길동\n을: 주식회사 다라 대표이사 김가상", "제7조 (반환)", "2026년 2월 1일"),
            ("계약서\n제9조【관할】\n서울중앙지방법원으로 한다.\n이 계약의 성립을 증명하기 위하여 계약서 2부를 작성하여 서명한 뒤 각 1부씩 보관한다.\n20   년   월   일\n주식회사 가나 (인)", "제10조【반환】", "이 계약의 성립"),
            ("계약서\n제1조(목적) 이 계약은 갑과 을의 일을 정한다.\n제2조(기간) 기간은 1년으로 한다.\n갑 주식회사 가나\n주소 : 서울", "제3조(반환)", "갑 주식회사"),
            ("合同\n第九条 争议\n由法院管辖。\n甲方（盖章）：\n乙方（盖章）：\n日期：", "第十条 반환", "甲方"),
            ("AGREEMENT\nARTICLE V. TERM\nOne year.\nIN WITNESS WHEREOF, the parties have signed.\nBy: ________", "ARTICLE VI. 반환", "IN WITNESS"),
            ("Lease\n1. Rent\nThe rent is due monthly.\n2. Term\nThe term is one year.\nDate: May 1, 2027\nName:", "3. 반환", "Date:"),
            ("Contrat\nArticle 1er - Objet\nLe présent contrat.\nFait en deux exemplaires, le 1 mai 2027", "Article 2 - 반환", "Fait"),
        ] {
            let mut d = plain(paper);
            let first = d.clone();
            let u = add_clause(&mut d, "반환", "을은 자료를 돌려준다.").unwrap();
            let text = d.text();
            assert!(text.contains(&format!("{head}\n을은 자료를 돌려준다.\n{before}")) || text.contains(&format!("{head} 을은 자료를 돌려준다.\n{before}")), "{text}");
            assert_eq!(heads(&d).len(), heads(&first).len() + 1, "{text}");
            assert!(undo(&mut d, &u, "") && d == first);
        }
        let mut free = plain("각서\n빌린 돈을 갚는다.\n2026년 2월 1일\n홍길동 (인)");
        add_clause(&mut free, "이자", "이자는 없다.").unwrap();
        assert_eq!(free.text(), "각서\n빌린 돈을 갚는다.\n이자는 없다.\n2026년 2월 1일\n홍길동 (인)");

        let u = insert(&mut d, 3, "③ 새 문단이다.\n제9조 (새 조)\n내용");
        assert_eq!((d.b.len(), d.b[5].t.as_str(), d.b[6].t.as_str()), (13, "h2", "p"));
        assert!(undo(&mut d, &u, "") && d == first);

        let at = find(&d, "이 계약은 1년으로 한다.", "");
        let u = replace(&mut d, &at, "").unwrap();
        assert_eq!(d.b.len(), 9);
        assert!(undo(&mut d, &u, "") && d == first);

        let at = find(&d, "말한다. ② 구두 또는", "");
        let u = replace(&mut d, &at, "뜻한다.\n② 말로 또는\n③ 하나 더").unwrap();
        assert_eq!((d.b[5].text().ends_with("뜻한다."), d.b[6].text().starts_with("② 말로 또는 회의에서"), d.b[7].text()), (true, true, "③ 하나 더".into()));
        d.b[7].s[0].x.push('!');
        assert!(!undo(&mut d, &u, ""));
    }

    #[test]
    fn changes_one_cell() {
        let cell = |x: &str| vec![Span { x: x.into(), ..Span::default() }];
        let mut d = Doc { b: vec![Block { t: "table".into(), rows: vec![vec![cell("품목"), cell("값")], vec![cell("의자 둘"), cell("100")]], ..Block::default() }] };
        let at = find(&d, "의자 둘", "");
        replace(&mut d, &at, "책상 둘").unwrap();
        assert_eq!(d.b[0].text(), "품목\t값\n책상 둘\t100");
        let at = find(&d, "둘 100", "");
        assert!(replace(&mut d, &at, "셋 200").is_none());
    }

    #[test]
    fn finds_references_and_holes() {
        let d = plain("계약서\n제1조 (목적)\n제3조 및 민법 제390조와 「상법」 제5조에 따른다.\n제2조 (대금)\n대금은 [   ]원, 날짜는 [ 끝나는 날 ]로 하고 [1]을 본다.");
        assert_eq!(refs(&d).iter().map(|r| (r.0.as_str(), r.2)).collect::<Vec<_>>(), [("3", false), ("390", true), ("5", true)]);
        assert_eq!(gaps(&d).iter().map(|g| g.1.as_str()).collect::<Vec<_>>(), ["[   ]", "[ 끝나는 날 ]"]);
        let mut m = d.clone();
        mark_gaps(&mut m);
        assert_eq!((m.text(), m.b[4].s.iter().filter(|s| s.gap).count()), (d.text(), 2));
    }

    #[test]
    fn reads_plain_words() {
        let d = plain("# 각서\n\n제1조 (목적) 이 계약은 **중요**하다.\n- 하나\n---\n본문 **굵게** 끝");
        assert_eq!(d.b.iter().map(|b| b.t.as_str()).collect::<Vec<_>>(), ["h1", "h2", "p", "li", "hr", "p"]);
        assert!(d.b[5].s[1].b && !txt(&d).contains("**"));
        assert_eq!(clean(&json_bad()).b[0], Block { t: "p".into(), indent: 4, s: vec![Span { x: "a b".into(), ..Span::default() }], ..Block::default() });
    }
    fn json_bad() -> Value {
        serde_json::json!({ "b": [{ "t": "script", "indent": 9, "list": "num", "align": "x", "s": [{ "x": "a\nb", "onclick": 1 }] }] })
    }

    #[test]
    fn parts_long_papers_by_clause() {
        let text = (1..=9).map(|n| format!("제{n}조 (조)\n{}", "가".repeat(30))).collect::<Vec<_>>().join("\n");
        let p = parts(&plain(&text), 100);
        assert!(p.len() == 5 && p.iter().all(|c| c.iter().map(|b| b.1.chars().count()).sum::<usize>() <= 100), "{}", p.len());
        assert_eq!(parts(&plain(&"나".repeat(250)), 100).len(), 3);
    }
}
