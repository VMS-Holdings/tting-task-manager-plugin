//! Quantities as people write them: reading one off a line, adding two, and scaling one to other servings.

const NAME_MAX: usize = 40;
const NOTE_MAX: usize = 60;
const QTY_MAX: usize = 60;
/// From here on a number is a code or a slip, not a quantity.
const TOP: f64 = 1_000_000.0;
const NEAR: f64 = 1e-6;

/// One thing read off a text without the model.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Line {
    pub name: String,
    pub qty: String,
    pub note: String,
    /// `''`, `must` or `maybe`.
    pub mark: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    /// Grams in one.
    Weight(f64),
    /// Millilitres in one.
    Volume(f64),
    /// Weights and measures that are not added across units: pounds, cups, spoons.
    Measure,
    Count,
}

/// `names`: one, many, then other spellings.
struct Unit {
    kind: Kind,
    names: &'static [&'static str],
}

const fn unit(kind: Kind, names: &'static [&'static str]) -> Unit {
    Unit { kind, names }
}
use Kind::{Count, Measure, Volume, Weight};

const METRIC: &[Unit] = &[
    unit(Weight(0.001), &["mg"]),
    unit(Weight(1.0), &["g"]),
    unit(Weight(1000.0), &["kg"]),
    unit(Volume(1.0), &["ml"]),
    unit(Volume(10.0), &["cl"]),
    unit(Volume(100.0), &["dl"]),
    unit(Volume(1000.0), &["l"]),
];
const KO: &[Unit] = &[
    unit(Count, &["개"]),
    unit(Count, &["봉지"]),
    unit(Count, &["봉"]),
    unit(Count, &["팩"]),
    unit(Count, &["병"]),
    unit(Count, &["캔"]),
    unit(Count, &["통"]),
    unit(Count, &["단"]),
    unit(Count, &["포기"]),
    unit(Count, &["포대"]),
    unit(Count, &["모"]),
    unit(Count, &["마리"]),
    unit(Count, &["판"]),
    unit(Count, &["장"]),
    unit(Count, &["줄"]),
    unit(Count, &["박스"]),
    unit(Count, &["상자"]),
    unit(Count, &["묶음"]),
    unit(Count, &["인분"]),
    unit(Count, &["롤"]),
    unit(Count, &["송이"]),
    unit(Count, &["쪽"]),
    unit(Measure, &["컵"]),
    unit(Measure, &["큰술"]),
    unit(Measure, &["작은술"]),
];
const JA: &[Unit] = &[
    unit(Count, &["個"]),
    unit(Count, &["本"]),
    unit(Count, &["袋"]),
    unit(Count, &["パック"]),
    unit(Count, &["缶"]),
    unit(Count, &["瓶"]),
    unit(Count, &["箱"]),
    unit(Count, &["枚"]),
    unit(Count, &["束"]),
    unit(Count, &["丁"]),
    unit(Count, &["玉"]),
    unit(Count, &["匹"]),
    unit(Count, &["切れ"]),
    unit(Count, &["人前"]),
    unit(Count, &["人分"]),
    unit(Measure, &["杯"]),
    unit(Measure, &["大さじ"]),
    unit(Measure, &["小さじ"]),
];
const ZH: &[Unit] = &[
    unit(Count, &["个"]),
    unit(Count, &["瓶"]),
    unit(Count, &["盒"]),
    unit(Count, &["袋"]),
    unit(Count, &["包"]),
    unit(Count, &["罐"]),
    unit(Count, &["箱"]),
    unit(Measure, &["斤"]),
    unit(Count, &["块"]),
    unit(Count, &["把"]),
    unit(Count, &["条"]),
    unit(Count, &["只"]),
    unit(Count, &["颗"]),
    unit(Count, &["根"]),
    unit(Count, &["份"]),
    unit(Count, &["人份"]),
    unit(Measure, &["杯"]),
    unit(Measure, &["勺"]),
];
const EN: &[Unit] = &[
    unit(Count, &["pack", "packs"]),
    unit(Count, &["package", "packages"]),
    unit(Count, &["pkg", "pkgs"]),
    unit(Count, &["can", "cans"]),
    unit(Count, &["bottle", "bottles"]),
    unit(Count, &["bag", "bags"]),
    unit(Count, &["box", "boxes"]),
    unit(Count, &["bunch", "bunches"]),
    unit(Count, &["jar", "jars"]),
    unit(Count, &["carton", "cartons"]),
    unit(Count, &["loaf", "loaves"]),
    unit(Count, &["dozen", "dozen", "dozens"]),
    unit(Count, &["roll", "rolls"]),
    unit(Count, &["piece", "pieces"]),
    unit(Count, &["slice", "slices"]),
    unit(Count, &["clove", "cloves"]),
    unit(Measure, &["cup", "cups"]),
    unit(Measure, &["tbsp", "tbsp", "tbsps", "tablespoon", "tablespoons"]),
    unit(Measure, &["tsp", "tsp", "tsps", "teaspoon", "teaspoons"]),
    unit(Measure, &["lb", "lb", "lbs", "pound", "pounds"]),
    unit(Measure, &["oz", "oz", "ounce", "ounces"]),
    unit(Measure, &["gallon", "gallons"]),
];
const ES: &[Unit] = &[
    unit(Count, &["paquete", "paquetes"]),
    unit(Count, &["lata", "latas"]),
    unit(Count, &["botella", "botellas"]),
    unit(Count, &["bolsa", "bolsas"]),
    unit(Count, &["caja", "cajas"]),
    unit(Count, &["manojo", "manojos"]),
    unit(Count, &["frasco", "frascos"]),
    unit(Count, &["tarro", "tarros"]),
    unit(Count, &["cartón", "cartones", "carton"]),
    unit(Count, &["barra", "barras"]),
    unit(Count, &["docena", "docenas"]),
    unit(Count, &["rollo", "rollos"]),
    unit(Count, &["pieza", "piezas"]),
    unit(Count, &["unidad", "unidades"]),
    unit(Count, &["rebanada", "rebanadas"]),
    unit(Count, &["loncha", "lonchas"]),
    unit(Count, &["diente", "dientes"]),
    unit(Measure, &["taza", "tazas"]),
    unit(Measure, &["cucharada", "cucharadas"]),
    unit(Measure, &["cucharadita", "cucharaditas"]),
];
const FR: &[Unit] = &[
    unit(Count, &["paquet", "paquets"]),
    unit(Count, &["boîte", "boîtes", "boite", "boites"]),
    unit(Count, &["canette", "canettes"]),
    unit(Count, &["bouteille", "bouteilles"]),
    unit(Count, &["sac", "sacs"]),
    unit(Count, &["sachet", "sachets"]),
    unit(Count, &["botte", "bottes"]),
    unit(Count, &["bouquet", "bouquets"]),
    unit(Count, &["pot", "pots"]),
    unit(Count, &["brique", "briques"]),
    unit(Count, &["miche", "miches"]),
    unit(Count, &["douzaine", "douzaines"]),
    unit(Count, &["rouleau", "rouleaux"]),
    unit(Count, &["pièce", "pièces"]),
    unit(Count, &["tranche", "tranches"]),
    unit(Count, &["gousse", "gousses"]),
    unit(Measure, &["tasse", "tasses"]),
    unit(Measure, &["cuillère à soupe", "cuillères à soupe", "c. à soupe", "c. à s."]),
    unit(Measure, &["cuillère à café", "cuillères à café", "c. à café", "c. à c."]),
];
const PT: &[Unit] = &[
    unit(Count, &["pacote", "pacotes"]),
    unit(Count, &["lata", "latas"]),
    unit(Count, &["garrafa", "garrafas"]),
    unit(Count, &["saco", "sacos"]),
    unit(Count, &["caixa", "caixas"]),
    unit(Count, &["maço", "maços"]),
    unit(Count, &["pote", "potes"]),
    unit(Count, &["cartela", "cartelas"]),
    unit(Count, &["dúzia", "dúzias"]),
    unit(Count, &["rolo", "rolos"]),
    unit(Count, &["peça", "peças"]),
    unit(Count, &["unidade", "unidades"]),
    unit(Count, &["fatia", "fatias"]),
    unit(Count, &["dente", "dentes"]),
    unit(Measure, &["xícara", "xícaras"]),
    unit(Measure, &["colher de sopa", "colheres de sopa"]),
    unit(Measure, &["colher de chá", "colheres de chá"]),
];
/// The units that come before their number: 大さじ2.
const BEFORE: [&str; 2] = ["大さじ", "小さじ"];

const KO_WORDS: [(&str, f64); 11] =
    [("한", 1.0), ("두", 2.0), ("세", 3.0), ("네", 4.0), ("다섯", 5.0), ("여섯", 6.0), ("일곱", 7.0), ("여덟", 8.0), ("아홉", 9.0), ("열", 10.0), ("반", 0.5)];
const KO_ALONE: [(&str, f64); 4] = [("하나", 1.0), ("둘", 2.0), ("셋", 3.0), ("넷", 4.0)];

/// Number words, only to tell whether a quantity comes from the text or was made up.
fn number_words(lang: &str) -> &'static [(&'static str, f64)] {
    match lang {
        "ja" => &[("一", 1.0), ("二", 2.0), ("三", 3.0), ("四", 4.0), ("五", 5.0), ("六", 6.0), ("七", 7.0), ("八", 8.0), ("九", 9.0), ("十", 10.0), ("半", 0.5), ("ひとつ", 1.0), ("ふたつ", 2.0)],
        "zh-Hans" => &[("一", 1.0), ("两", 2.0), ("二", 2.0), ("三", 3.0), ("四", 4.0), ("五", 5.0), ("六", 6.0), ("七", 7.0), ("八", 8.0), ("九", 9.0), ("十", 10.0), ("半", 0.5)],
        "en" => &[("a", 1.0), ("an", 1.0), ("one", 1.0), ("two", 2.0), ("three", 3.0), ("four", 4.0), ("five", 5.0), ("six", 6.0), ("seven", 7.0), ("eight", 8.0), ("nine", 9.0), ("ten", 10.0), ("twelve", 12.0), ("dozen", 12.0), ("half", 0.5)],
        "es" => &[("un", 1.0), ("una", 1.0), ("uno", 1.0), ("dos", 2.0), ("tres", 3.0), ("cuatro", 4.0), ("cinco", 5.0), ("seis", 6.0), ("siete", 7.0), ("ocho", 8.0), ("nueve", 9.0), ("diez", 10.0), ("docena", 12.0), ("medio", 0.5), ("media", 0.5)],
        "fr" => &[("un", 1.0), ("une", 1.0), ("deux", 2.0), ("trois", 3.0), ("quatre", 4.0), ("cinq", 5.0), ("six", 6.0), ("sept", 7.0), ("huit", 8.0), ("neuf", 9.0), ("dix", 10.0), ("douzaine", 12.0), ("demi", 0.5), ("demie", 0.5)],
        "pt-BR" => &[("um", 1.0), ("uma", 1.0), ("dois", 2.0), ("duas", 2.0), ("três", 3.0), ("quatro", 4.0), ("cinco", 5.0), ("seis", 6.0), ("sete", 7.0), ("oito", 8.0), ("nove", 9.0), ("dez", 10.0), ("dúzia", 12.0), ("meio", 0.5), ("meia", 0.5)],
        _ => &[],
    }
}

fn units(lang: &str) -> &'static [Unit] {
    match lang {
        "ko" => KO,
        "ja" => JA,
        "zh-Hans" => ZH,
        "es" => ES,
        "fr" => FR,
        "pt-BR" => PT,
        _ => EN,
    }
}

/// Languages that write a quantity onto the name without a space.
fn joined(lang: &str) -> bool {
    matches!(lang, "ko" | "ja" | "zh-Hans")
}

fn chars(s: &str) -> Vec<char> {
    s.chars()
        .map(|c| match c {
            '０'..='９' => char::from(b'0' + (c as u32 - '０' as u32) as u8),
            '．' => '.',
            '／' => '/',
            c if c.is_whitespace() => ' ',
            c => c,
        })
        .collect()
}

fn text(c: &[char]) -> String {
    c.iter().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn skip(c: &[char], mut i: usize) -> usize {
    while c.get(i) == Some(&' ') {
        i += 1;
    }
    i
}

fn low(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// Where `word` ends when it stands at `i`, in any case.
fn starts(c: &[char], i: usize, word: &str) -> Option<usize> {
    let mut at = i;
    for w in word.chars() {
        if low(*c.get(at)?) != w {
            return None;
        }
        at += 1;
    }
    Some(at)
}

fn vulgar(c: char) -> Option<f64> {
    Some(match c {
        '½' => 0.5,
        '⅓' => 1.0 / 3.0,
        '⅔' => 2.0 / 3.0,
        '¼' => 0.25,
        '¾' => 0.75,
        '⅛' => 0.125,
        _ => return None,
    })
}

fn digits(c: &[char], i: usize) -> usize {
    c[i.min(c.len())..].iter().take_while(|x| x.is_ascii_digit()).count()
}

fn whole(c: &[char], from: usize, to: usize) -> Option<f64> {
    c[from..to].iter().collect::<String>().parse().ok()
}

/// `1/2` at `i`. A zero below the line is no number.
fn fraction(c: &[char], i: usize) -> Option<(f64, usize)> {
    let up = i + digits(c, i);
    if up == i || c.get(up) != Some(&'/') {
        return None;
    }
    let end = up + 1 + digits(c, up + 1);
    let below = whole(c, up + 1, end)?;
    (below > 0.0).then_some((whole(c, i, up)? / below, end))
}

/// `2`, `0.5`, `1,5`, `1,500`, `1/2`, `½`, `1 1/2`: the value and where it ends.
fn number(c: &[char], i: usize) -> Option<(f64, usize)> {
    if let Some(v) = vulgar(*c.get(i)?) {
        return Some((v, i + 1));
    }
    let n = digits(c, i);
    if n == 0 {
        return None;
    }
    let mut end = i + n;
    let mut value = whole(c, i, end)?;
    let found = if c.get(end) == Some(&'/') {
        fraction(c, i)?
    } else if let Some(v) = c.get(end).and_then(|x| vulgar(*x)) {
        (value + v, end + 1)
    } else if let Some((v, e)) = (c.get(end) == Some(&' ')).then(|| fraction(c, skip(c, end))).flatten().filter(|(v, _)| *v < 1.0) {
        (value + v, e)
    } else {
        // Three digits after a comma are thousands, unless nothing but a zero stands before it.
        while value > 0.0 && c.get(end) == Some(&',') && digits(c, end + 1) == 3 {
            value = value * 1000.0 + whole(c, end + 1, end + 4)?;
            end += 4;
        }
        let after = digits(c, end + 1);
        if after > 0 && matches!(c.get(end), Some('.' | ',')) {
            let part = whole(c, end + 1, end + 1 + after)?;
            value += part / 10f64.powi(after as i32);
            end += 1 + after;
        }
        (value, end)
    };
    let next = c.get(found.1);
    let odd = matches!(next, Some('/' | ':')) || (matches!(next, Some('.' | ',')) && digits(c, found.1 + 1) > 0);
    (!odd && found.0.is_finite()).then_some(found)
}

fn wide(c: char) -> bool {
    c as u32 >= 0x2E80
}

/// The longest unit at `i`, in the words of `lang` or of any language.
fn unit_at(c: &[char], i: usize, tables: &[&'static [Unit]]) -> Option<(&'static Unit, usize)> {
    let mut best: Option<(&'static Unit, usize)> = None;
    for u in tables.iter().flat_map(|t| t.iter()) {
        for name in u.names {
            let Some(end) = starts(c, i, name) else { continue };
            // `g` is not a unit in `2 garlic`.
            let cut = c.get(end).is_some_and(|x| x.is_alphabetic() && !wide(*x)) && !wide(c[i]);
            if !cut && best.is_none_or(|(_, e)| end > e) {
                best = Some((u, end));
            }
        }
    }
    best
}

struct Found {
    /// None for a range such as `2~3개`.
    value: Option<f64>,
    unit: Option<&'static Unit>,
    text: String,
    end: usize,
}

fn blank(c: &[char], i: usize) -> bool {
    c.get(i).is_none_or(|x| *x == ' ')
}

/// One number with its unit at `i`. `words`: number words of Korean are read too.
fn measure(lang: &str, c: &[char], i: usize, words: bool) -> Option<Found> {
    let tables = [units(lang), METRIC];
    if lang == "ja" && let Some(end) = BEFORE.iter().find_map(|u| starts(c, i, u)) {
        let (value, stop) = number(c, skip(c, end))?;
        return Some(Found { value: Some(value), unit: unit_at(c, i, &tables).map(|(u, _)| u), text: text(&c[i..stop]), end: stop });
    }
    if words && lang == "ko" {
        let spelled = KO_WORDS.iter().find_map(|(w, v)| {
            let (u, end) = unit_at(c, skip(c, starts(c, i, w)?), &tables)?;
            blank(c, end).then(|| Found { value: Some(*v), unit: Some(u), text: format!("{}{}", write(lang, *v), u.names[0]), end })
        });
        let alone = || {
            KO_ALONE.iter().find_map(|(w, v)| {
                let end = starts(c, i, w).filter(|e| blank(c, *e))?;
                Some(Found { value: Some(*v), unit: Some(&KO[0]), text: format!("{}{}", write(lang, *v), KO[0].names[0]), end })
            })
        };
        if let Some(f) = spelled.or_else(alone) {
            return Some(f);
        }
    }
    let times = |i: usize| matches!(c.get(i), Some('x' | 'X' | '×'));
    if times(i) {
        let from = skip(c, i + 1);
        let (value, end) = number(c, from).filter(|(_, e)| blank(c, *e))?;
        return Some(Found { value: Some(value), unit: None, text: text(&c[from..end]), end });
    }
    let (first, mut end) = number(c, i)?;
    let mut value = Some(first);
    if matches!(c.get(end), Some('~' | '〜' | '～' | '-' | '–')) && let Some((_, e)) = number(c, end + 1) {
        (value, end) = (None, e);
    }
    if times(end) && blank(c, end + 1) {
        return Some(Found { value, unit: None, text: text(&c[i..end]), end: end + 1 });
    }
    let near = unit_at(c, end, &tables);
    let apart = || (c.get(end) == Some(&' ')).then(|| unit_at(c, skip(c, end), &tables)).flatten().filter(|(_, e)| blank(c, *e));
    if let Some((u, e)) = near.or_else(apart) {
        return Some(Found { value, unit: Some(u), text: text(&c[i..e]), end: e });
    }
    blank(c, end).then(|| Found { value, unit: None, text: text(&c[i..end]), end })
}

/// The quantity at the front, and where the name begins.
fn front(lang: &str, c: &[char]) -> Option<(String, usize)> {
    let f = measure(lang, c, 0, false)?;
    let open = blank(c, f.end) || (matches!(lang, "ja" | "zh-Hans") && f.unit.is_some() && c[f.end] != '子') || (f.unit.is_some_and(|u| !wide(u.names[0].chars().next().unwrap_or(' '))) && wide(c[f.end]));
    if !open {
        return None;
    }
    let mut at = skip(c, f.end);
    if f.unit.is_some() {
        let links: &[&str] = match lang {
            "en" => &["of "],
            "fr" => &["de ", "d'", "d’"],
            "es" | "pt-BR" => &["de "],
            _ => &[],
        };
        if let Some(end) = links.iter().find_map(|l| starts(c, at, l)) {
            at = skip(c, end);
        }
    }
    (at < c.len()).then(|| (if f.value == Some(0.0) { String::new() } else { f.text }, at))
}

/// The quantities at the back, and where the name ends.
fn back(lang: &str, c: &[char]) -> Option<(String, usize)> {
    'from: for i in 1..c.len() {
        let apart = c[i - 1] == ' ';
        if c[i] == ' ' || !(apart || (joined(lang) && c[i - 1].is_alphabetic())) {
            continue;
        }
        let (mut at, mut said) = (i, vec![]);
        while at < c.len() {
            let Some(f) = measure(lang, c, at, apart) else { continue 'from };
            if f.unit.is_none() && !apart {
                continue 'from;
            }
            if f.value != Some(0.0) {
                said.push(f.text);
            }
            at = skip(c, f.end);
        }
        return Some((said.join(" "), i));
    }
    None
}

fn bullet(c: &[char]) -> usize {
    let mut at = skip(c, 0);
    loop {
        let next = match c.get(at) {
            Some('-' | '*' | '•' | '☐' | '·' | '・' | '–' | '—') => at + 1,
            Some('[') if starts(c, at, "[ ]").is_some() => at + 3,
            _ => break,
        };
        at = skip(c, next);
    }
    let n = digits(c, at);
    if n > 0 && matches!(c.get(at + n), Some('.' | ')')) && !c.get(at + n + 1).is_some_and(char::is_ascii_digit) {
        at = skip(c, at + n + 1);
        if let Some(end) = starts(c, at, "[ ]") {
            at = skip(c, end);
        }
    }
    at
}

/// A closing bracket at the end, with what it holds.
fn aside(c: &[char]) -> Option<(usize, String)> {
    matches!(c.last(), Some(')' | '）')).then_some(())?;
    let mut depth = 0;
    let open = (0..c.len()).rev().find(|i| {
        depth += match c[*i] {
            ')' | '）' => 1,
            '(' | '（' => -1,
            _ => 0,
        };
        depth == 0
    })?;
    let inside = text(&c[open + 1..c.len() - 1]);
    (!text(&c[..open]).is_empty() && !inside.is_empty()).then_some((open, inside))
}

fn cut(s: &str, max: usize) -> String {
    s.chars().take(max).collect::<String>().trim().to_string()
}

fn piece(lang: &str, c: &[char], marks: [&str; 2]) -> Option<Line> {
    let c = &c[bullet(c)..];
    let written = text(c);
    if written.is_empty() || (written.starts_with('[') && written.ends_with(']')) {
        return None;
    }
    let mut c: Vec<char> = written.chars().collect();
    let mut line = Line::default();
    for (word, mark) in marks.iter().zip(["must", "maybe"]) {
        let s = text(&c);
        if let Some(rest) = s.strip_suffix(word).and_then(|r| r.trim_end().strip_suffix('·')).map(str::trim).filter(|r| !word.is_empty() && !r.is_empty()) {
            c = rest.chars().collect();
            line.mark = mark.into();
            break;
        }
    }
    if let Some((at, note)) = aside(&c) {
        c = text(&c[..at]).chars().collect();
        line.note = cut(&note, NOTE_MAX);
    }
    let split = front(lang, &c).map(|(qty, at)| (qty, text(&c[at..]))).or_else(|| back(lang, &c).map(|(qty, at)| (qty, text(&c[..at]))));
    (line.qty, line.name) = split.filter(|(qty, name)| !name.is_empty() && qty.chars().count() <= QTY_MAX).unwrap_or_else(|| (String::new(), text(&c)));
    if line.name.chars().count() > NAME_MAX {
        let rest: String = line.name.chars().skip(NAME_MAX).collect();
        line.name = cut(&line.name, NAME_MAX);
        line.note = cut(&[rest.trim(), line.note.as_str()].join(" "), NOTE_MAX);
    }
    Some(line)
}

/// Every thing in a text, split by lines and commas. `marks` are the words for must and maybe in the language of the screen.
pub fn quick(lang: &str, text: &str, marks: [&str; 2]) -> Vec<Line> {
    let mut out = vec![];
    for line in text.lines() {
        let c = chars(line);
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            continue;
        }
        let closed = |i: usize| c[i..].iter().any(|x| matches!(x, ')' | '）'));
        let (mut from, mut depth) = (0, 0);
        for i in 0..=c.len() {
            match c.get(i) {
                Some('(' | '（') if closed(i) => depth += 1,
                Some(')' | '）') => depth = 0,
                _ => {}
            }
            let digit = |x: Option<&char>| x.is_some_and(char::is_ascii_digit);
            let ends = match c.get(i) {
                None => true,
                Some(',') => depth == 0 && !(i > 0 && digit(c.get(i - 1)) && digit(c.get(i + 1))),
                Some('、' | '，') => depth == 0,
                _ => false,
            };
            if ends {
                out.extend(piece(lang, &c[from..i], marks));
                from = i + 1;
            }
        }
    }
    out
}

/// One number with at most one unit, which may be a word this file does not know.
struct Amount {
    value: f64,
    unit: Option<&'static Unit>,
    word: String,
    gap: &'static str,
    before: bool,
}

const ALL: [&[Unit]; 8] = [METRIC, KO, JA, ZH, EN, ES, FR, PT];

fn read(lang: &str, qty: &str) -> Option<Amount> {
    let c: Vec<char> = text(&chars(qty)).chars().collect();
    if let Some(end) = BEFORE.iter().find_map(|u| starts(&c, 0, u)) {
        let (value, stop) = number(&c, skip(&c, end))?;
        let gap = if c[end] == ' ' { " " } else { "" };
        return (stop == c.len()).then(|| Amount { value, unit: unit_at(&c, 0, &ALL).map(|(u, _)| u), word: text(&c[..end]), gap, before: true });
    }
    let (value, end) = match number(&c, 0) {
        Some(n) => n,
        None => {
            let f = measure("ko", &c, 0, true).filter(|f| lang == "ko" && f.end == c.len())?;
            return Some(Amount { value: f.value?, unit: f.unit, word: f.unit?.names[0].into(), gap: "", before: false });
        }
    };
    let gap = if c.get(end) == Some(&' ') { " " } else { "" };
    let rest = skip(&c, end);
    let word = text(&c[rest..]);
    let own = [units(lang), METRIC];
    let known = unit_at(&c, rest, &own).or_else(|| unit_at(&c, rest, &ALL)).filter(|(_, e)| *e == c.len()).map(|(u, _)| u);
    let plain = word.chars().all(char::is_alphabetic);
    (value < TOP && (known.is_some() || plain)).then_some(Amount { value, unit: known, word, gap, before: false })
}

fn write(lang: &str, value: f64) -> String {
    let s = format!("{value:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if matches!(lang, "es" | "fr" | "pt-BR") { s.replace('.', ",") } else { s.to_string() }
}

fn say(lang: &str, like: &Amount, value: f64, word: &str) -> String {
    let n = write(lang, value);
    if like.before {
        return format!("{word}{}{n}", like.gap);
    }
    if word.is_empty() {
        return n;
    }
    format!("{n}{}{word}", like.gap)
}

/// The unit's word for `value` of them: 1 pack, 2 packs.
fn word_for(lang: &str, a: &Amount, value: f64) -> String {
    let Some(u) = a.unit.filter(|u| u.names.len() > 1) else { return a.word.clone() };
    let low = a.word.to_lowercase();
    if !u.names[..2].contains(&low.as_str()) {
        return a.word.clone();
    }
    let single = if lang == "fr" { value < 2.0 } else { value <= 1.0 };
    u.names[usize::from(!single)].to_string()
}

fn same_unit(lang: &str, a: &Amount, b: &Amount) -> bool {
    let each = match lang {
        "ko" => "개",
        "ja" => "個",
        "zh-Hans" => "个",
        "es" => "unidad",
        "pt-BR" => "unidade",
        _ => "",
    };
    let name = |x: &Amount| match x.unit {
        Some(u) => u.names[0].to_string(),
        None if x.word.is_empty() => each.to_string(),
        None => x.word.to_lowercase(),
    };
    name(a) == name(b)
}

fn total(lang: &str, a: &Amount, b: &Amount) -> Option<String> {
    let kinds = (a.unit.map(|u| u.kind), b.unit.map(|u| u.kind));
    if let (Some(Weight(x)), Some(Weight(y))) | (Some(Volume(x)), Some(Volume(y))) = kinds {
        let base = a.value * x + b.value * y;
        let (small, big) = if matches!(kinds.0, Some(Weight(_))) { ("g", "kg") } else { ("ml", "L") };
        return Some(if base >= 1000.0 - NEAR {
            say(lang, a, base / 1000.0, big)
        } else if (x - y).abs() < NEAR {
            say(lang, a, base / x, &a.word)
        } else {
            say(lang, a, base, small)
        });
    }
    if !same_unit(lang, a, b) {
        return None;
    }
    let sum = a.value + b.value;
    let like = if a.word.is_empty() { b } else { a };
    Some(say(lang, like, sum, &word_for(lang, like, sum)))
}

/// Two quantities together. The caller checks the length.
pub fn plus(lang: &str, a: &str, b: &str) -> String {
    let (a, b) = (a.trim(), b.trim());
    if a.is_empty() || b.is_empty() {
        return format!("{a}{b}");
    }
    let sum = read(lang, a).zip(read(lang, b)).filter(|(x, y)| x.value > 0.0 && y.value > 0.0).and_then(|(x, y)| total(lang, &x, &y));
    sum.unwrap_or_else(|| format!("{a} + {b}"))
}

/// `qty` of `from` servings for `to` servings.
pub fn scale(lang: &str, qty: &str, from: u32, to: u32) -> String {
    let Some(a) = read(lang, qty).filter(|a| a.value > 0.0 && from > 0) else { return qty.to_string() };
    let raw = a.value * f64::from(to) / f64::from(from);
    let hundredth = ((raw * 100.0 + NEAR).round() / 100.0).max(0.01);
    let value = match a.unit.map(|u| u.kind) {
        Some(Weight(x) | Volume(x)) if x == 1.0 => (raw + NEAR).round().max(1.0),
        Some(Weight(_) | Volume(_) | Measure) => hundredth,
        _ => (raw - NEAR).ceil().max(1.0),
    };
    if from == to && (value - a.value).abs() < 0.01 {
        return qty.to_string();
    }
    say(lang, &a, value, &word_for(lang, &a, value))
}

/// A number that is zero or less.
pub fn is_zero(qty: &str) -> bool {
    let c: Vec<char> = text(&chars(qty)).chars().collect();
    if matches!(c.first(), Some('-' | '−')) && number(&c, skip(&c, 1)).is_some() {
        return true;
    }
    read("en", qty).is_some_and(|a| a.value <= 0.0)
}

fn numbers(lang: &str, s: &str) -> Vec<f64> {
    let c = chars(s);
    let mut out = vec![];
    let mut at = 0;
    while at < c.len() {
        if let Some((v, end)) = number(&c, at) {
            out.push(v);
            at = end;
            continue;
        }
        let fresh = at == 0 || !c[at - 1].is_alphabetic();
        if fresh && lang == "ko" {
            // `한 판이랑`: what follows the unit does not matter here.
            let counted = |(w, v): &(&str, f64)| starts(&c, at, w).and_then(|e| unit_at(&c, skip(&c, e), &[KO])).map(|_| *v);
            let alone = |(w, v): &(&str, f64)| starts(&c, at, w).map(|_| *v);
            out.extend(KO_WORDS.iter().find_map(counted).or_else(|| KO_ALONE.iter().find_map(alone)));
        }
        for (w, v) in number_words(lang) {
            if let Some(end) = starts(&c, at, w)
                && (wide(c[at]) || (fresh && !c.get(end).is_some_and(|x| x.is_alphabetic())))
            {
                out.push(*v);
            }
        }
        at += digits(&c, at).max(1);
    }
    out
}

/// Whether the numbers of `qty` are written in `text`, as digits or in words.
pub fn written(lang: &str, qty: &str, text: &str) -> bool {
    let there = numbers(lang, text);
    numbers(lang, qty).iter().all(|n| there.iter().any(|t| (t - n).abs() < NEAR))
}
