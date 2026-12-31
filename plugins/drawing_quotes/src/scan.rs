//! Reads the notation of a drawing by rules. Pure: from the pieces of text of a page to findings, and from one text to its value.
use crate::files::Text;
use crate::finding::{self, GDT};
use plugin_kit::serde_json::{Value, json};
use regex::{Captures, Regex};
use std::collections::HashMap;
use std::sync::LazyLock;

macro_rules! re {
    ($pattern:expr) => {{
        static RE: LazyLock<Regex> = LazyLock::new(|| Regex::new($pattern).expect("a pattern of this file"));
        &*RE
    }};
}

const THRU: &str = r"(?i)\b(?:THRU|THROUGH|PASANTES?|TRAVERSANTE?S?|D[ÉE]BOUCHANTE?S?|PASSANTES?)\b(?:\s+ALL\b)?|관통|通し|貫通|贯通|通孔";
const DEPTH: &str = r"(?i)(?:↧|\b(?:DEPTH|DEEP|DP|PROF(?:UNDIDAD|UNDIDADE|ONDEUR)?)\b\.?|깊이|深さ|深度|深)\s*:?\s*(\d+(?:\.\d+)?|\.\d+)";
const DEPTH_BEHIND: &str = r"(?i)(\d+(?:\.\d+)?|\.\d+)\s*(?:mm\s*)?(?:DEEP|DP|DEPTH|깊이)";
const THREAD: &str = r"(?i)\b(M\d+(?:\.\d+)?(?:\s*×\s*(?:\d+(?:\.\d+)?|\.\d+))?)(?:\s*-\s*\d[GH]\d?[GH]?)?(?:\W|$)|((?:#\d+|\d+\s*-\s*\d+/\d+|\d+/\d+|\d+|\.\d+)\s*-\s*\d+(?:\.\d+)?\s*-?\s*(?:UNC|UNF|UNEF|UNS|UNJF?|UN|NPTF?|NPS)(?:\s*-\s*\d[AB])?)|(\d+/\d+\s*NPTF?|(?:Rc|Rp|G|PT|PF)\s*\d+(?:/\d+)?)(?:\s|$)";
const FIT: &str = r"^\s*\(?((?:JS|js|[A-HKNPSTUa-hkmnprstu]|M(?:7|8|9))(?:[1-9]|1[0-8])?)(?:\s*/\s*((?:js|[a-hkmnprstu])(?:[1-9]|1[0-8])))?(?:\s|\)|$|\()";
const GENERAL: &str = r"(?i)(?:UNLESS|OTHERWISE)\s+(?:OTHERWISE\s+)?(?:SPECIFIED|NOTED|STATED)|GENERAL\s+TOL|일반\s*공차|보통\s*공차|普通公差|一般公差|未注公差|指示なき|TOLERANCIAS?\s+GENERAL|TOL[ÉE]RANCES?\s+G[ÉE]N[ÉE]RAL|TOLER[ÂA]NCIAS?\s+GERA|ISO\s*2768|JIS\s*B\s*0405";
const GENERAL_ROW: &str = r"(?i)^(?:X*\.X+|ANGLES?|ANGULAR|각도|角度|FRACTIONS?|DECIMALS?|[A-Z ]*\d*\s*(?:PL|PLACE|DEC)[A-Z ]*)\s*[:=]?\s*±|^\d+(?:\.\d+)?\s*(?:~|-|<)\s*\d+(?:\.\d+)?\s*:?\s*±";
pub const SPEC: &str = r"\b(?:ASTM|AMS|MIL|ISO|KS|JIS|DIN|EN)[ -]?[A-Z]*[ -]?\d+";

const FINISH_WORDS: [(&str, &str); 7] = [
    ("anodize", r"(?i)\bANODI[ZS]\w*|아노다이[징즈]|알루마이트|アルマイト|陽極酸化|阳极|\bANODIZAD\w*|\bANODISATION"),
    ("plating", r"(?i)\b(?:PLATING|ELECTROPLAT\w*|GALVANI[SZ]\w*|NIQUELAD\w*|CROMAD\w*|ZINCAD\w*|ZINGU\w*|NICKELAGE|CHROMAGE)|\b(?:ZINC|NICKEL|CHROME|GOLD|SILVER|TIN|CADMIUM|COPPER|ZN|NI|CR)[ -]PLATED?\b|도금|めっき|メッキ|[电電][镀鍍]|镀[锌镍铬]"),
    ("heat", r"(?i)\b(?:HEAT[ -]TREAT\w*|(?:CASE[ -])?HARDEN\w*|QUENCH\w*|CARBURI\w*|NITRID\w*|TEMPLAD[OA]|TREMPE|TEMPERAD[OA])|\bTRATAM[IE]+NTO T[ÉE]RMICO|\bTRAITEMENT THERMIQUE|열처리|담금질|침탄|질화|고주파|熱処理|焼き?入れ?|浸炭|窒化|热处理|淬火|渗碳|氮化|调质"),
    ("paint", r"(?i)\b(?:PAINT(?:ED|ING)?|POWDER[ -]COAT\w*|PINTAD[OA]|PINTURA|PEINTURE|PEINT|THERMOLAQU\w*)\b|도장|분체|塗装|涂装|喷[涂漆粉]"),
    ("passivate", r"(?i)\bPAS{1,2}IV[AÉ]\w*|부동태|不動態|パシベート|钝化"),
    ("deburr", r"(?i)\bDEBURR\w*|\bREMOVE\s+(?:ALL\s+)?BURRS?|버\s*제거|디버링|バリ(?:取|無|な)|去毛刺|\bDESBARB\w*|\bREBARB\w*|\b[ÉE]BAVUR\w*"),
    ("other", r"(?i)\bBLACK(?:[ -]OXIDE|ENED|ENING)|\b(?:SAND|BEAD)[ -]?BLAST\w*|흑착색|샌드\s*블라스트|黒染|发黑|喷砂|\bPAVONAD\w*|\bBRUNISSAGE"),
];

const LABELS: [(&str, &str); 6] = [
    ("number", r"(?i)^(?:(?:DWG|DRAWING|PART)\s*\.?\s*(?:NO|NUMBER|#)\.?|P/N|도면\s*번호|도번|품번|부품\s*번호|図番|図面番号|品番|图号|零件号|(?:N[º°O]\.?|N[ÚU]MERO)\s*(?:DE\s+|DO\s+|DU\s+)?(?:PLANO|DIBUJO|DESENHO|PLAN|PIEZA|PE[ÇC]A|PI[ÈE]CE))"),
    ("name", r"(?i)^(?:TITLE|PART\s+NAME|DRAWING\s+NAME|DESCRIPTION|품명|도명|명칭|부품명|品名|名称|図名|部品名|T[ÍI]TULO|TITRE|DENOMINACI[ÓO]N|D[ÉE]SIGNATION|DENOMINA[ÇC][ÃA]O)"),
    ("revision", r"(?i)^(?:REVISION|REV|개정|리비전|改訂|改定|版本|版次|REVISI[ÓO]N|R[ÉE]VISION|REVIS[ÃA]O|INDICE)\b\.?"),
    ("material", r"(?i)^(?:MATERIAL|MAT'?L|재질|소재|재료|材質|材料|材质|MAT[ÉE]RIAU|MATI[ÈE]RE)"),
    ("unit", r"(?i)^(?:UNITS?|단위|単位|单位|UNIDAD(?:ES?)?|UNIT[ÉE]S?)"),
    ("", r"(?i)^(?:SCALE|SHEET|PROJ|DRAWN|CHECKED|APPROVED|DESIGNED|DATE|WEIGHT|SIZE|척도|축척|각법|투상|작성|제도|검도|승인|날짜|일자|尺度|投影|製図|検図|承認|日付|比例|制图|审核|批准|日期|ESCALA|[ÉE]CHELLE|FECHA|FEUILLE|FOLHA|HOJA)"),
];

/// Words that stand in place of the letters of an area.
const AREAS: [(&str, &str); 4] = [
    ("notes", r"(?i)^(?:GENERAL\s+)?NOTE[S]?\s*:?$|^(?:주기|주석|주|비고|注記|注|技术要求|NOTAS?|REMARQUES?)\s*[:：]?$"),
    ("section", r"(?i)^(?:SECTION|SEC\.|단면도?|断面図?|剖面图?|SECCI[ÓO]N|COUPE|CORTE|SE[ÇC][ÃA]O)\b.*[A-Z]\s*[-–—]\s*[A-Z]|^[A-Z]\s*[-–—]\s*[A-Z]\s*(?:단면|断面|剖面)"),
    ("detail", r"(?i)^(?:DETAIL|상세도?|詳細図?|局部放大图?|DETALLE|D[ÉE]TAIL|DETALHE)\s*\(?[A-Z0-9]?\)?(?:\s|$)"),
    ("view", r"(?i)\b(?:(?:SIDE|FRONT|TOP|REAR|BOTTOM|LEFT|RIGHT|ISOMETRIC|PLAN)\s+VIEW|VISTA\s+\w+|VUE\s+DE\s+\w+)$|^(?:정면도|측면도|평면도|배면도|저면도|등각도|正面図|側面図|平面図|主视图|俯视图|左视图)$"),
];

/// A tolerance for all sizes that have none of their own.
pub fn is_general(text: &str) -> bool {
    let clean = norm(text);
    re!(GENERAL).is_match(&clean) || re!(GENERAL_ROW).is_match(&clean)
}

pub fn finish_word(text: &str) -> Option<&'static str> {
    static WORDS: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| compiled(&FINISH_WORDS));
    WORDS.iter().find(|w| w.1.is_match(text)).map(|w| w.0)
}

fn compiled(words: &[(&'static str, &str)]) -> Vec<(&'static str, Regex)> {
    words.iter().map(|w| (w.0, Regex::new(w.1).expect("a pattern of this file"))).collect()
}

fn label(text: &str) -> Option<(&'static str, usize)> {
    static WORDS: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| compiled(&LABELS));
    WORDS.iter().find_map(|w| Some((w.0, w.1.find(text)?.end())))
}

fn area(text: &str) -> Option<&'static str> {
    static WORDS: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| compiled(&AREAS));
    WORDS.iter().find(|w| w.1.is_match(text)).map(|w| w.0)
}

/// How a drawing writes `12,021`. A single number does not tell: it may be twelve or twelve thousand.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Commas {
    Decimal,
    Thousands,
    Unknown,
}

/// The numbers of a text with the signs inside of them, and where they begin.
fn written_numbers(text: &str) -> impl Iterator<Item = (usize, &str)> {
    re!(r"\d[\d.,]*\d").find_iter(text).map(|m| (m.start(), m.as_str()))
}

/// `12,021` and not `0,021`, `12,5` or `1,234,567`, which can be read in one way only.
fn is_open(number: &str) -> bool {
    number.split_once(',').is_some_and(|(whole, rest)| (1..=3).contains(&whole.len()) && !whole.starts_with('0') && rest.len() == 3 && !number.contains('.') && !rest.contains(','))
}

/// Decided by all the texts of a drawing together.
pub fn commas<'a>(texts: impl Iterator<Item = &'a str>) -> Commas {
    let (mut surely, mut short, mut point, mut odd, mut open) = (false, false, false, false, false);
    for text in texts {
        let text = fold(text);
        for (_, n) in written_numbers(&text) {
            let (points, signs) = (n.matches('.').count(), n.matches(',').count());
            let behind = n.rsplit(',').next().map_or(0, str::len);
            surely |= (signs == 1 && points == 0 && n.starts_with("0,")) || (signs == 1 && points > 0 && n.rfind(',') > n.rfind('.'));
            short |= signs == 1 && points == 0 && behind != 3;
            point |= points == 1 && signs == 0;
            if is_open(n) {
                open = true;
                odd |= !n.ends_with('0');
            }
        }
    }
    match (surely, short, point) {
        (true, ..) | (_, true, false) => Commas::Decimal,
        (_, false, true) => Commas::Thousands,
        (_, true, true) => Commas::Unknown,
        // Nothing but commas: `12,021` is no round size, `1,200` alone may well be a long one.
        _ if odd || !open => Commas::Decimal,
        _ => Commas::Unknown,
    }
}

/// The text with every `12,021` written so that it can be read in one way only, and whether that was possible.
pub fn plain(text: &str, commas: Commas) -> (String, bool) {
    if text.contains('\n') {
        let (lines, clear): (Vec<String>, Vec<bool>) = text.split('\n').map(|l| plain(l, commas)).unzip();
        return (lines.join("\n"), !clear.contains(&false));
    }
    let folded = fold(text);
    let mut out = String::new();
    let (mut end, mut clear) = (0, true);
    for (at, n) in written_numbers(&folded).filter(|n| is_open(n.1)) {
        out.push_str(&folded[end..at]);
        match commas {
            Commas::Decimal => out.push_str(&n.replace(',', ".")),
            Commas::Thousands => out.push_str(&n.replace(',', "")),
            Commas::Unknown => {
                out.push_str(n);
                clear = false;
            }
        }
        end = at + n.len();
    }
    out.push_str(&folded[end..]);
    (out, clear)
}

/// One sign for each meaning, half-width digits, a point in decimals and one space between words.
pub fn norm(text: &str) -> String {
    let folded = fold(text);
    let spaced = folded.split(' ').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    if !spaced.contains(',') {
        return spaced;
    }
    let thousands = re!(r"\b([1-9]\d{0,2}),(\d{3})\b").replace_all(&spaced, "$1$2");
    re!(r"(\d),(\d)").replace_all(&thousands, "$1.$2").into_owned()
}

fn fold(text: &str) -> String {
    let signs = text.replace("%%c", "Ø").replace("%%C", "Ø").replace("%%d", "°").replace("%%D", "°").replace("%%p", "±").replace("%%P", "±").replace("+/-", "±");
    let one = |c: char| match c {
        '⌀' | 'φ' | 'Φ' | 'ϕ' | '∅' | 'ø' => 'Ø',
        '！'..='～' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
        '✕' | '╳' | '⨯' => '×',
        '−' | '–' | '—' => '-',
        'º' | '˚' => '°',
        '\u{a0}' | '\u{3000}' | '\t' | '\n' | '\r' => ' ',
        c => c,
    };
    signs.chars().map(one).collect()
}

/// What two writings of the same text share.
pub fn squash(text: &str) -> String {
    norm(text).chars().filter(|c| !c.is_whitespace()).map(|c| if c == '×' || c == 'x' { 'X' } else { c }).collect::<String>().to_uppercase()
}

/// Every number of a text, in millionths.
pub fn numbers(text: &str) -> Vec<i64> {
    let text = norm(text);
    re!(r"\d+(?:\.\d+)?|\.\d+").find_iter(&text).filter_map(|n| num(n.as_str())).map(|n| (n * 1e6).round() as i64).collect()
}

fn num(text: &str) -> Option<f64> {
    text.parse::<f64>().ok().filter(|n| n.is_finite())
}

fn group(caps: &Captures, n: usize) -> Option<f64> {
    caps.get(n).and_then(|m| num(m.as_str()))
}

/// Takes `2X`, `4-` before a sign, or `(6 PLACES)` off the text.
fn times(text: &str) -> (Option<i64>, String) {
    if let Some(m) = re!(r"^(\d{1,3})\s*[xX×]\s*([^\d\s].*|\d.*)$").captures(text) {
        // `3 × 45°` and `10 x 20` are sizes and not a number of times.
        let size = re!(r"^\d+\s*[xX×]\s*\d+(?:\.\d+)?\s*°").is_match(text) || re!(r"^\d+\s+[xX×]\s*\d").is_match(text) || re!(r"^\d+[xX×]\d").is_match(text);
        if !size {
            return (m[1].parse().ok().filter(|n| *n > 0), m[2].to_string());
        }
    }
    if let Some(m) = re!(r"^(\d{1,3})\s*-\s*((?:Ø|M\d|R|C\d).*)$").captures(text) {
        return (m[1].parse().ok().filter(|n| *n > 0), m[2].to_string());
    }
    let places = re!(r"(?i)\s*\(?\b(\d{1,3})\s*(?:PLCS?|PLACES?|HOLES?|개소|箇所|处|[xX×])\)?\.?\s*$");
    if let Some(m) = places.captures(text).filter(|m| m.get(0).is_some_and(|m| m.start() > 0)) {
        return (m[1].parse().ok().filter(|n| *n > 0), places.replace(text, "").into_owned());
    }
    (None, text.to_string())
}

fn depth(text: &str) -> (Option<f64>, bool, String) {
    let through = re!(THRU).is_match(text);
    let text = re!(THRU).replace_all(text, " ").into_owned();
    let pattern = if re!(DEPTH).is_match(&text) { re!(DEPTH) } else { re!(DEPTH_BEHIND) };
    let found = pattern.captures(&text).and_then(|m| group(&m, 1));
    (found, through, pattern.replace(&text, " ").into_owned())
}

/// The tolerance of `value`, from what is written after it, and what is left of that.
fn tolerance(value: f64, rest: &str) -> (Value, String) {
    let tol = |kind: &str, up: Option<f64>, down: Option<f64>, fit: Option<String>| json!({ "type": kind, "up": up, "down": down, "fit": fit });
    let less = |m: &Captures| m.get(0).map_or(String::new(), |m| format!("{} {}", &rest[..m.start()], &rest[m.end()..]));
    if let Some(m) = re!(FIT).captures(rest) {
        let name = m.get(2).map_or(m[1].to_string(), |shaft| format!("{}/{}", &m[1], shaft.as_str()));
        if name.chars().any(|c| c.is_ascii_digit()) {
            let left = re!(r"^\s*\(?[+-].*?\)").replace(&less(&m), "").into_owned();
            return (tol("fit", None, None, Some(name)), left.trim_matches(['(', ')', ' ']).into());
        }
    }
    if let Some(m) = re!(r"±\s*(\d+(?:\.\d+)?|\.\d+)\s*(?:°|mm\b|in\b)?").captures(rest) {
        return (tol("pm", group(&m, 1), group(&m, 1), None), less(&m));
    }
    let two = re!(r"([+-]?)\s*(\d+(?:\.\d+)?|\.\d+)(\s*°?\s*/?\s*)([+-]?)\s*(\d+(?:\.\d+)?|\.\d+)\s*°?").captures(rest);
    if let Some((m, a, b)) = two.and_then(|m| Some((group(&m, 2)?, group(&m, 5)?)).map(|(a, b)| (m, a, b))) {
        let signed = |sign: &str, n: f64| if sign == "-" { -n } else { n };
        let given = |sign: &str, n: f64| !sign.is_empty() || n == 0.0;
        let apart = !m[3].is_empty() || !m[4].is_empty();
        if apart && given(&m[1], a) && given(&m[4], b) && !(m[1].is_empty() && m[4].is_empty()) {
            let (a, b) = (signed(&m[1], a), signed(&m[4], b));
            let (up, down) = (a.max(b), a.min(b));
            let tidy = |n: f64| (n * 1e6).round() / 1e6;
            // Both on one side of the value: that is a pair of limits.
            let found = if down > 0.0 || up < 0.0 { tol("limit", Some(tidy(value + up)), Some(tidy(value + down)), None) } else { tol("sep", Some(up.abs()), Some(down.abs()), None) };
            return (found, less(&m));
        }
    }
    for (kind, pattern) in [("max", re!(r"(?i)\bMAX\b\.?|최대|最大")), ("min", re!(r"(?i)\bMIN\b\.?|최소|最小"))] {
        if let Some(m) = pattern.captures(rest) {
            return (tol(kind, None, None, None), less(&m));
        }
    }
    (Value::Null, rest.to_string())
}

/// Minutes and seconds of an angle as a part of its degrees: `0°30'` and `30'` are `0.5°`.
fn degrees(text: &str) -> String {
    if !text.contains('°') {
        return text.into();
    }
    let parts = re!(r#"(?:(\d+(?:\.\d+)?)\s*°\s*)?(\d+(?:\.\d+)?)\s*['′’](?:\s*(\d+(?:\.\d+)?)\s*(?:["″”]|''))?"#);
    let whole = |m: &Captures| {
        let part = |n: usize| group(m, n).unwrap_or(0.0);
        format!("{}°", ((part(1) + part(2) / 60.0 + part(3) / 3600.0) * 1e6).round() / 1e6)
    };
    parts.replace_all(text, whole).into_owned()
}

/// A size and what is written around it, and what is left of the text.
fn dimension(text: &str) -> Option<(Value, String)> {
    if re!(r"^\d{2,4}[-./]\d{1,2}[-./]\d{1,4}$").is_match(text) {
        return None;
    }
    let (count, text) = times(&degrees(text));
    let mut text = text.trim().to_string();
    let mut role = None;
    if let Some(m) = re!(r"^\[(.+)\]$").captures(&text) {
        (role, text) = (Some("basic"), m[1].to_string());
    } else if let Some(m) = re!(r"^\(([^()]+)\)$").captures(&text) {
        (role, text) = (Some("reference"), m[1].to_string());
    }
    let mut mark = None;
    for (name, pattern) in [("typ", re!(r"(?i)\(?\bTYP\b\.?\)?")), ("stock", re!(r"(?i)\(?\bSTOCK\b\)?|소재\s*치수"))] {
        if pattern.is_match(&text) {
            (mark, text) = (Some(name), pattern.replace(&text, "").into_owned());
        }
    }
    for (name, pattern) in [("reference", re!(r"(?i)\(?\bREF\b\.?\)?")), ("basic", re!(r"(?i)\b(?:BASIC|BSC)\b")), ("critical", re!(r"(?i)\bCRITICAL\b|중요|★|◆"))] {
        if pattern.is_match(&text) {
            (role, text) = (Some(name), pattern.replace(&text, "").into_owned());
        }
    }
    let text = text.trim();
    let m = re!(r#"^(SØ|SR|Ø|R|(?i:DIA\.?))?\s*(?:(?:(\d+)[ -])?(\d+)/(2|4|8|16|32|64)\b|(\d+(?:\.\d+)?|\.\d+))\s*(°|(?i:mm|inch|in)\b|"|)(.*)$"#).captures(text)?;
    let sign = m.get(1).map_or("", |s| s.as_str());
    let value = match (group(&m, 3), group(&m, 4)) {
        (Some(over), Some(under)) => group(&m, 2).unwrap_or(0.0) + over / under,
        _ => group(&m, 5)?,
    };
    let rest = m[7].to_string();
    let form = if &m[6] == "°" { "angle" } else if sign.ends_with('R') { "radius" } else if !sign.is_empty() || re!(r"(?i)^\s*DIA\b").is_match(&rest) { "diameter" } else { "length" };
    let unit = match m[6].to_lowercase().as_str() { "mm" => Some("mm"), "in" | "inch" | "\"" => Some("in"), _ => None };
    let rest = re!(r"(?i)^\s*DIA\b\.?").replace(&rest, "").into_owned();
    let limits = re!(r"^\s*(?:/|-|~)\s*Ø?\s*(\d+(?:\.\d+)?|\.\d+)\s*$").captures(&rest).and_then(|m| group(&m, 1));
    let near = limits.filter(|other| *other > 0.0 && *other != value && (value - other).abs() / value.max(*other) < 0.1);
    let (tol, left) = match near {
        Some(other) => (json!({ "type": "limit", "up": value.max(other), "down": value.min(other), "fit": null }), String::new()),
        None => tolerance(value, &rest),
    };
    // Limits stand for themselves: the larger one is the size.
    let value = tol["up"].as_f64().filter(|_| tol["type"] == "limit").unwrap_or(value);
    Some((json!({ "form": form, "value": value, "unit": unit, "tol": tol, "count": count.unwrap_or(1), "role": role, "mark": mark }), left))
}

fn hole(text: &str) -> Option<(Value, String)> {
    let (count, text) = times(text);
    let (depth, through, text) = depth(&text);
    let drilled = re!(r"(?i)\b(?:DRILL(?:ED)?|REAM(?:ED)?|HOLES?)\b|드릴|리머|キリ|リーマ|钻|铰");
    let made = drilled.is_match(&text);
    let text = drilled.replace_all(&text, " ").into_owned();
    let (size, left) = dimension(text.trim())?;
    let hole = size["form"] == "diameter" || (made && size["form"] == "length");
    let count = count.unwrap_or_else(|| size["count"].as_i64().unwrap_or(1));
    hole.then(|| (json!({ "d": size["value"], "depth": depth, "through": through, "tol": size["tol"], "count": count }), left))
}

fn thread(text: &str) -> Option<(Value, String)> {
    let (count, text) = times(text);
    let m = re!(THREAD).captures(&text)?;
    let whole = (1..=3).find_map(|n| m.get(n))?;
    let left_hand = re!(r"(?i)\bLH\b|\bLEFT\b|왼나사|左ねじ|左旋");
    let grade: String = whole.as_str().to_uppercase().replace('X', "×");
    let grade = if m.get(1).is_some() { grade.replace(' ', "") } else { re!(r"\s*-\s*").replace_all(&grade, "-").into_owned() };
    let pitch = if m.get(1).is_some() { grade.split('×').nth(1).and_then(num) } else { None };
    let (depth, through, rest) = depth(&format!("{} {}", &text[..whole.start()], &text[whole.end()..]));
    let hand = if left_hand.is_match(&rest) { "left" } else { "right" };
    let rest = left_hand.replace(&rest, " ").into_owned();
    let rest = re!(r"(?i)^\s*-?\s*\d[GH](?:\d[GH])?\b|\bTAP(?:PED)?\b|탭|タップ").replace_all(&rest, " ").into_owned();
    Some((json!({ "grade": grade, "pitch": pitch, "depth": depth, "through": through, "hand": hand, "count": count.unwrap_or(1) }), rest))
}

/// The nominal diameter of a thread in nm.
pub fn thread_size(grade: &str) -> Option<i64> {
    let grade = norm(grade);
    let mm = |v: f64| Some((v * 1e6).round() as i64);
    if let Some(m) = re!(r"(?i)^M\s*(\d+(?:\.\d+)?)").captures(&grade) {
        return mm(group(&m, 1)?);
    }
    if let Some(m) = re!(r"^#(\d+)").captures(&grade) {
        return mm((0.06 + 0.013 * group(&m, 1)?) * 25.4);
    }
    // `10-32` is a numbered thread and `1-8` one inch wide: the numbered ones are the fine ones.
    if let Some(m) = re!(r"^(\d{1,2})\s*-\s*(\d+)\s*-?\s*UN").captures(&grade)
        && let Some((number, _)) = group(&m, 1).zip(group(&m, 2)).filter(|(number, pitch)| *number <= 12.0 && *pitch >= if *number == 1.0 { 64.0 } else { 24.0 })
    {
        return mm((0.06 + 0.013 * number) * 25.4);
    }
    let m = re!(r"(?i)^(?:Rc|Rp|G|PT|PF)?\s*(?:(?:(\d+)[ -])?(\d+)/(\d+)|(\d*\.?\d+))").captures(&grade)?;
    let inches = match (group(&m, 2), group(&m, 3)) {
        (Some(over), Some(under)) if under > 0.0 => group(&m, 1).unwrap_or(0.0) + over / under,
        _ => group(&m, 4)?,
    };
    mm(inches * 25.4)
}

fn countersink(text: &str) -> Option<(Value, String)> {
    let (count, text) = times(text);
    let text = re!(r"(?i)⌵|∨|\bCSK\b|\bC'?SINK\b|\bCOUNTERSINK\b|카운터\s*싱크|접시|皿|沉头|锥孔").replace(&text, " ").into_owned();
    let m = re!(r"Ø\s*(\d+(?:\.\d+)?|\.\d+)").captures(&text)?;
    let angle = re!(r"(\d+(?:\.\d+)?)\s*°").captures(&text).and_then(|a| group(&a, 1));
    let left = re!(r"Ø\s*(?:\d+(?:\.\d+)?|\.\d+)|[xX×]|\d+(?:\.\d+)?\s*°").replace_all(&text, " ").into_owned();
    Some((json!({ "d": group(&m, 1)?, "angle": angle, "count": count.unwrap_or(1) }), left))
}

fn counterbore(text: &str) -> Option<(Value, String)> {
    let (count, text) = times(text);
    let text = re!(r"(?i)⌴|\bC'?BORE\b|\bCOUNTERBORE\b|\bSPOT\s?FACE\b|\bSF\b|카운터\s*보어|자리파기|座ぐり|沈め|沉孔").replace(&text, " ").into_owned();
    let (depth, _, text) = depth(&text);
    let m = re!(r"Ø\s*(\d+(?:\.\d+)?|\.\d+)").captures(&text)?;
    let left = re!(r"Ø\s*(?:\d+(?:\.\d+)?|\.\d+)").replace(&text, " ").into_owned();
    Some((json!({ "d": group(&m, 1)?, "depth": depth, "count": count.unwrap_or(1) }), left))
}

fn chamfer(text: &str) -> Option<(Value, String)> {
    let (count, text) = times(text);
    let count = count.unwrap_or(1);
    let word = re!(r"(?i)\bCHAM(?:FER)?\b\.?|모따기|모떼기|面取り?|倒角|\bTYP\b\.?");
    let text = word.replace_all(&text, " ").trim().to_string();
    if let Some(m) = re!(r"^C\s*(\d+(?:\.\d+)?|\.\d+)(.*)$").captures(&text) {
        return Some((json!({ "a": group(&m, 1)?, "b": group(&m, 1)?, "angle": 45, "count": count }), m[2].to_string()));
    }
    if let Some(m) = re!(r"^(\d+(?:\.\d+)?|\.\d+)\s*(?:mm)?\s*[xX×]\s*(\d+(?:\.\d+)?)\s*°(.*)$").captures(&text) {
        let (a, angle) = (group(&m, 1)?, group(&m, 2)?);
        return Some((json!({ "a": a, "b": (angle == 45.0).then_some(a), "angle": angle, "count": count }), m[3].to_string()));
    }
    let m = re!(r"^(\d+(?:\.\d+)?|\.\d+)\s*[xX×]\s*(\d+(?:\.\d+)?|\.\d+)(.*)$").captures(&text)?;
    let (a, b) = (group(&m, 1)?, group(&m, 2)?);
    Some((json!({ "a": a, "b": b, "angle": (a == b).then_some(45), "count": count }), m[3].to_string()))
}

fn surface(text: &str) -> Option<(Value, String)> {
    let m = re!(r"(?i)\b(Ra|Rz|Ry|Rt|Rmax|Rq|RMS)\s*[:=]?\s*(\d+(?:\.\d+)?|\.\d+)\s*(?:µm|μm|um|µin|μin)?|▽+").captures(text)?;
    let whole = m.get(0)?;
    let left = format!("{} {}", &text[..whole.start()], &text[whole.end()..]);
    Some((json!({ "grade": whole.as_str(), "removal": true }), left.replace('√', " ")))
}

fn bend(text: &str) -> Option<(Value, String)> {
    let m = re!(r"(?i)^\s*(UP|DOWN|위로?|아래로?|상향|하향|上|下|ARRIBA|ABAJO|HAUT|BAS)\b\s*(?:(\d+(?:\.\d+)?)\s*°)?\s*(?:R\s*(\d+(?:\.\d+)?|\.\d+))?(.*)$").captures(text)?;
    let down = re!(r"(?i)^(?:DOWN|아래|하향|下|ABAJO|BAS)").is_match(&m[1]);
    let (angle, r) = (group(&m, 2), group(&m, 3));
    (angle.is_some() || r.is_some()).then(|| (json!({ "way": if down { "down" } else { "up" }, "angle": angle, "r": r }), m[4].to_string()))
}

fn gdt(text: &str) -> Option<Value> {
    let words = [
        ("total_runout", "TOTAL RUNOUT"), ("total_runout", "TOTAL_RUNOUT"), ("position", "TRUE POSITION"), ("profile_line", "PROFILE OF A LINE"), ("profile_surface", "PROFILE OF A SURFACE"),
        ("perpendicularity", "⊥"), ("parallelism", "//"), ("parallelism", "⫽"), ("circularity", "ROUNDNESS"),
    ];
    let row = |part: &str| -> Option<Value> {
        let part = part.trim();
        let upper = part.to_uppercase();
        let names = words.iter().map(|w| (w.0, w.1.to_string())).chain(GDT.iter().flat_map(|g| [(g.0, g.1.to_string()), (g.0, g.0.to_uppercase())]));
        let (symbol, len) = names.filter(|n| upper.starts_with(&n.1)).map(|n| (n.0, n.1.len())).max_by_key(|n| n.1)?;
        let rest = upper.get(len..)?.replace('|', " ");
        let m = re!(r"^\s*(S?Ø)?\s*(\d+(?:\.\d+)?|\.\d+)(.*)$").captures(&rest)?;
        let round = [("(M)", "Ⓜ"), ("(L)", "Ⓛ"), ("(P)", "Ⓟ"), ("(S)", "Ⓢ"), ("(F)", "Ⓕ"), ("(T)", "Ⓣ"), ("(U)", "Ⓤ")];
        let tail = round.iter().fold(m[3].to_string(), |t, r| t.replace(r.0, &format!(" {} ", r.1)));
        let tail = tail.replace(['-', '–'], "-");
        let (mods, datums): (Vec<&str>, Vec<&str>) = tail.split_whitespace().partition(|w| w.chars().all(|c| "ⓂⓁⓅⓈⒻⓉⓊ".contains(c)));
        let datums: Vec<&str> = datums.into_iter().filter(|d| re!(r"^[A-Z]{1,2}(?:-[A-Z]{1,2})?$").is_match(d)).take(8).collect();
        Some(json!({ "symbol": symbol, "tol": group(&m, 2), "dia": m.get(1).is_some(), "datums": datums, "mods": mods }))
    };
    let rows: Option<Vec<Value>> = text.split([';', '\n']).filter(|r| !r.trim().is_empty()).map(row).collect();
    rows.filter(|r| (1..=4).contains(&r.len())).map(|r| json!({ "rows": r }))
}

/// The value of a text that is known to be of `kind`, and whether all of its numbers are in it.
pub fn reading(kind: &str, text: &str) -> Option<(Value, bool)> {
    let lines = text;
    let text = norm(text);
    let all = |v: Value| Some((v, String::new()));
    let found = match kind {
        "dimension" => dimension(&text),
        "hole" => hole(&text),
        "thread" => thread(&text),
        "countersink" => countersink(&text),
        "counterbore" => counterbore(&text),
        "chamfer" => chamfer(&text),
        "surface" => surface(&text).map(|f| (f.0, String::new())).or_else(|| (!text.is_empty()).then(|| (json!({ "grade": text.chars().take(40).collect::<String>() }), String::new()))),
        "bend" => bend(&text),
        "gdt" => gdt(&lines.split('\n').map(norm).collect::<Vec<_>>().join("\n")).and_then(all),
        "datum" => re!(r"^-?\s*([A-Z]{1,2})\s*-?$").captures(&text).and_then(|m| all(json!({ "letter": &m[1] }))),
        "unit" => unit(&text).and_then(|u| all(json!({ "unit": u }))),
        "finish" => all(json!({ "word": finish_word(&text).unwrap_or("other") })),
        _ => all(json!({})),
    };
    found.and_then(|(v, left)| Some((finding::checked(kind, &v).ok()?, !left.contains(|c: char| c.is_ascii_digit()))))
}

/// The value alone. Words the rules do not know are passed over.
pub fn value(kind: &str, text: &str) -> Option<Value> {
    reading(kind, text).map(|r| r.0)
}

pub fn unit(text: &str) -> Option<&'static str> {
    if re!(r"(?i)\b(?:mm|MILLIM[EÈ]T\w*|MIL[IÍ]M\w*)\b|밀리미터|ミリ|毫米").is_match(text) {
        return Some("mm");
    }
    re!(r"(?i)\b(?:INCH(?:ES)?|PULGADAS?|POUCES?|POLEGADAS?)\b|인치|インチ|英寸|^\s*IN\.?\s*$").is_match(text).then_some("in")
}

/// What a piece of text says when nothing but the notation of one kind stands in it.
fn one_kind(text: &str) -> Option<(&'static str, Value)> {
    let done = |left: &str| !left.chars().any(char::is_alphanumeric);
    type Reader = fn(&str) -> Option<(Value, String)>;
    let marked = |sign: char| text.contains(sign);
    let signs: [(&'static str, Reader, bool); 7] = [
        ("counterbore", counterbore, marked('⌴') || re!(r"(?i)\bC'?BORE\b|\bCOUNTERBORE\b|카운터\s*보어|자리파기|座ぐり|沉孔").is_match(text)),
        ("countersink", countersink, marked('⌵') || re!(r"(?i)\bCSK\b|\bC'?SINK\b|\bCOUNTERSINK\b|카운터\s*싱크|皿|沉头").is_match(text)),
        ("thread", thread, true),
        ("chamfer", chamfer, true),
        ("surface", surface, true),
        ("bend", bend, true),
        ("hole", hole, true),
    ];
    for (kind, reader, may) in signs {
        let Some((value, left)) = reader(text).filter(|_| may) else { continue };
        // A bare diameter is the size of a round part. Depth, passing through or being there several times makes it a hole.
        let hole = kind != "hole" || value["through"] == true || value["depth"].is_number() || value["count"].as_i64() > Some(1) || re!(r"(?i)DRILL|REAM|드릴|리머|キリ|リーマ").is_match(text);
        if done(&left) && hole {
            return finding::checked(kind, &value).ok().map(|v| (kind, v));
        }
    }
    let (value, left) = dimension(text)?;
    done(&left).then(|| finding::checked("dimension", &value).ok().map(|v| ("dimension", v))).flatten()
}

/// What one line of a drawing says. A line may hold a hole and what is cut around it.
pub fn line(text: &str) -> Vec<(&'static str, String, Value)> {
    let clean = norm(text);
    if let Some(v) = gdt(&clean).and_then(|v| finding::checked("gdt", &v).ok()) {
        return vec![("gdt", finding::text("gdt", &v), v)];
    }
    let mut starts: Vec<usize> = re!(r"(?i)⌴|⌵|\bC'?BORE\b|\bCSK\b").find_iter(&clean).map(|m| m.start()).filter(|s| *s > 0).collect();
    starts.insert(0, 0);
    let ends = starts.iter().skip(1).copied().chain([clean.len()]);
    let parts: Vec<&str> = starts.iter().zip(ends).map(|(a, b)| clean[*a..b].trim().trim_end_matches([',', ';'])).filter(|p| !p.is_empty()).collect();
    // `4X ⌴ Ø15` is one thing: the count belongs to what follows it.
    if parts.len() == 2 && re!(r"^\d+\s*[xX×]$").is_match(parts[0]) {
        return one_kind(&clean).map(|(k, v)| (k, text.trim().to_string(), v)).into_iter().collect();
    }
    let read: Option<Vec<_>> = parts.iter().map(|p| one_kind(p).map(|(k, v)| (k, p.to_string(), v))).collect();
    let mut read = read.unwrap_or_default();
    if let [only] = read.as_mut_slice() {
        only.1 = text.trim().to_string();
    }
    let count = read.first().filter(|f| f.0 == "hole").and_then(|f| f.2["count"].as_i64()).unwrap_or(1);
    for around in read.iter_mut().skip(1).filter(|f| f.2["count"] == 1) {
        around.2["count"] = json!(count);
    }
    read
}

/// Pieces of text that are read as one, in the units of a page that is 1 wide and 1 high.
#[derive(Debug, Clone)]
pub struct Line {
    pub s: String,
    /// The same with its numbers written in one way, see [`plain`].
    pub plain: String,
    /// `false`: one of its numbers may be read in two ways.
    pub clear: bool,
    pub b: [f64; 4],
    /// The height of its letters, as a part of the height of the page.
    pub h: f64,
    pub general: bool,
}

impl Line {
    pub fn new(s: &str, b: [f64; 4], h: f64) -> Line {
        Line { s: s.into(), plain: s.into(), clear: true, b, h, general: false }
    }
}

/// Where a piece lies when its line runs to the right: along and across the line.
#[derive(Clone)]
struct Piece {
    s: String,
    b: [f64; 4],
    along: (f64, f64),
    across: (f64, f64),
}

impl Piece {
    fn h(&self) -> f64 {
        self.across.1 - self.across.0
    }

    fn middle(&self) -> f64 {
        (self.across.0 + self.across.1) / 2.0
    }

    fn join(&mut self, next: &Piece, between: &str) {
        self.s = format!("{}{between}{}", self.s.trim_end(), next.s.trim_start());
        self.b = around(self.b, next.b);
        self.along = (self.along.0.min(next.along.0), self.along.1.max(next.along.1));
        self.across = (self.across.0.min(next.across.0), self.across.1.max(next.across.1));
    }
}

pub fn around(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    let (x, y) = (a[0].min(b[0]), a[1].min(b[1]));
    [x, y, (a[0] + a[2]).max(b[0] + b[2]) - x, (a[1] + a[3]).max(b[1] + b[3]) - y]
}

/// `true` when the text runs up the page, `None` when its box does not tell.
fn runs_up(text: &str, w: f64, h: f64) -> Option<bool> {
    let long = 0.55 * text.trim().chars().count().max(1) as f64;
    let (flat, up) = ((w / (long * h)).ln().abs(), (h / (long * w)).ln().abs());
    ((flat - up).abs() > 0.35).then_some(up < flat)
}

/// Which pieces lie in a strip across the lines, so that each is held only against its neighbours.
#[derive(Default)]
struct Strips(HashMap<i64, Vec<usize>>);

impl Strips {
    /// About half the height of a letter on a large sheet.
    const WIDE: f64 = 0.005;

    fn range(from: f64, to: f64) -> impl Iterator<Item = i64> {
        let at = |v: f64| (v / Self::WIDE).floor() as i64;
        at(from)..=at(to)
    }

    fn of(pieces: &[Piece]) -> Strips {
        let mut out = Strips::default();
        for (i, p) in pieces.iter().enumerate() {
            out.put(i, p);
        }
        out
    }

    fn put(&mut self, i: usize, p: &Piece) {
        for strip in Self::range(p.across.0, p.across.1) {
            let there = self.0.entry(strip).or_default();
            if there.last() != Some(&i) {
                there.push(i);
            }
        }
    }

    /// In ascending order, each once.
    fn near(&self, from: f64, to: f64) -> Vec<usize> {
        let mut out: Vec<usize> = Self::range(from, to).filter_map(|s| self.0.get(&s)).flatten().copied().collect();
        out.sort_unstable();
        out.dedup();
        out
    }
}

fn chain(pieces: Vec<Piece>, up: bool) -> Vec<Piece> {
    let mut pieces = stack(pieces);
    pieces.sort_by(|a, b| a.along.0.total_cmp(&b.along.0));
    let bare = |s: &str| s.contains(|c: char| c.is_ascii_digit()) && s.trim().chars().all(|c| c.is_ascii_digit() || c == '.');
    let mut out: Vec<Piece> = Vec::new();
    let mut strips = Strips::default();
    for p in pieces {
        let next_to = |l: &Piece| {
            let (small, large) = (l.h().min(p.h()), l.h().max(p.h()));
            let gap = p.along.0 - l.along.1;
            // Two numbers side by side are two sizes unless they touch.
            let most = if gap >= 0.12 * large && bare(&l.s) && bare(&p.s) { 0.12 } else { 0.7 };
            (l.middle() - p.middle()).abs() < 0.35 * large && small > 0.6 * large && gap > -0.4 * large && gap < most * large
        };
        match strips.near(p.across.0, p.across.1).into_iter().rev().find(|i| next_to(&out[*i])) {
            Some(i) => {
                let l = &mut out[i];
                let gap = p.along.0 - l.along.1;
                let space = gap > 0.15 * l.h() || l.s.ends_with(' ') || p.s.starts_with(' ');
                l.join(&p, if space { " " } else { "" });
                strips.put(i, &out[i]);
            }
            None => {
                strips.put(out.len(), &p);
                out.push(p);
            }
        }
    }
    if up {
        // A line that runs down the page has its tolerance first when it is read upwards.
        for p in &mut out {
            if let Some(m) = re!(r"^\s*(±\s*[\d.,]+)\s+(\S.*)$").captures(&p.s) {
                p.s = format!("{} {}", &m[2], &m[1]);
            }
        }
    }
    stack(out)
}

/// An upper deviation above a lower one goes behind the size they belong to, and one limit above the other is a pair.
fn stack(lines: Vec<Piece>) -> Vec<Piece> {
    #[derive(PartialEq)]
    enum Part {
        Deviation(bool),
        Limit(f64),
    }
    let part = |l: &Piece| {
        if l.s.chars().count() > 16 {
            return None;
        }
        let clean = norm(&l.s);
        if re!(r"^(?:[+-]\s*(?:\d+(?:\.\d+)?|\.\d+)|0(?:\.0+)?)$").is_match(&clean) {
            return Some(Part::Deviation(clean.starts_with('0')));
        }
        re!(r"^Ø?\s*(\d+\.\d+)$").captures(&clean).and_then(|m| group(&m, 1)).map(Part::Limit)
    };
    let mut parts: Vec<Option<Part>> = lines.iter().map(part).collect();
    if parts.iter().flatten().count() < 2 {
        return lines;
    }
    let mut strips = Strips::of(&lines);
    let mut lines: Vec<Option<Piece>> = lines.into_iter().map(Some).collect();
    for n in 0..lines.len() {
        let (Some(top), Some(kind)) = (lines[n].clone(), &parts[n]) else { continue };
        let fits = |i: usize| {
            let Some(l) = &lines[i] else { return false };
            let gap = l.across.0 - top.across.1;
            let under = gap > -0.5 * top.h() && gap < 0.6 * top.h() && l.middle() > top.middle() + 0.4 * top.h() && l.along.0 < top.along.1 && top.along.0 < l.along.1;
            under && match (kind, &parts[i]) {
                (Part::Deviation(a), Some(Part::Deviation(b))) => !(*a && *b),
                (Part::Limit(a), Some(Part::Limit(b))) => a > b && (a - b) / a < 0.05,
                _ => false,
            }
        };
        let Some(below) = strips.near(top.across.0, top.across.1 + 0.6 * top.h()).into_iter().find(|i| fits(*i)) else { continue };
        let is_deviation = matches!(kind, Part::Deviation(_));
        let Some(low) = lines[below].take() else { continue };
        let mut pair = top;
        pair.join(&low, "/");
        (parts[n], parts[below]) = (None, None);
        lines[n] = None;
        let before = |i: usize| {
            lines[i].as_ref().is_some_and(|l| {
                let gap = pair.along.0 - l.along.1;
                gap > -0.3 * l.h() && gap < 0.9 * l.h() && l.middle() > pair.across.0 && l.middle() < pair.across.1 && l.s.contains(|c: char| c.is_ascii_digit())
            })
        };
        let base = strips.near(pair.across.0, pair.across.1).into_iter().find(|i| is_deviation && before(*i));
        let (at, whole) = match base.and_then(|i| lines[i].take().map(|l| (i, l))) {
            Some((i, mut whole)) => {
                whole.join(&pair, " ");
                (i, whole)
            }
            None => (n, pair),
        };
        parts[at] = None;
        strips.put(at, &whole);
        lines[at] = Some(whole);
    }
    lines.into_iter().flatten().collect()
}

/// The pieces of a page as lines. `wide` is the width of the page divided by its height.
pub fn lines(texts: &[Text], wide: f64) -> Vec<Line> {
    let real = texts.iter().filter(|t| !t.s.trim().is_empty() && t.b[2] > 0.0 && t.b[3] > 0.0);
    let turned: Vec<(&Text, Option<bool>)> = real.map(|t| (t, runs_up(&t.s, t.b[2] * wide, t.b[3]))).collect();
    let flat = |t: &Text| Piece { s: t.s.clone(), b: t.b, along: (t.b[0] * wide, (t.b[0] + t.b[2]) * wide), across: (t.b[1], t.b[1] + t.b[3]) };
    let up = |t: &Text| Piece { s: t.s.clone(), b: t.b, along: (-(t.b[1] + t.b[3]), -t.b[1]), across: (t.b[0] * wide, (t.b[0] + t.b[2]) * wide) };
    let mut upright: Vec<Piece> = turned.iter().filter(|t| t.1 == Some(true)).map(|t| up(t.0)).collect();
    let mut strips = Strips::of(&upright);
    let mut across: Vec<Piece> = Vec::new();
    for (t, side) in turned.iter().filter(|t| t.1 != Some(true)) {
        let p = up(t);
        let near = |u: &Piece| (u.middle() - p.middle()).abs() < 0.3 * u.h() && (0.6..1.6).contains(&(p.h() / u.h())) && p.along.0 - u.along.1 < 0.7 * u.h() && u.along.0 - p.along.1 < 0.7 * u.h();
        // A short piece whose box does not tell goes with an upright one that it touches.
        if side.is_none() && strips.near(p.across.0, p.across.1).into_iter().any(|i| near(&upright[i])) {
            strips.put(upright.len(), &p);
            upright.push(p);
        } else {
            across.push(flat(t));
        }
    }
    let all = chain(across, false).into_iter().chain(chain(upright, true));
    let mut out: Vec<Line> = all.map(|p| Line::new(p.s.trim(), p.b, p.h())).collect();
    out.sort_by(|a, b| (a.b[1] + a.b[3]).total_cmp(&(b.b[1] + b.b[3])).then(a.b[0].total_cmp(&b.b[0])));
    let mut last: Option<[f64; 4]> = None;
    for l in &mut out {
        let clean = norm(&l.s);
        let under = last.is_some_and(|b| l.b[1] - (b[1] + b[3]) < 2.0 * l.h && l.b[0] < b[0] + b[2] && b[0] < l.b[0] + l.b[2]);
        l.general = is_general(&clean) || (under && re!(r"^±\s*[\d.]+\s*°?$").is_match(&clean));
        if l.general {
            last = Some(l.b);
        }
    }
    out
}

/// Settles how the numbers of a whole drawing are read.
pub fn settle_commas(pages: &mut [&mut Vec<Line>]) -> Commas {
    let how = commas(pages.iter().flat_map(|p| p.iter()).map(|l| l.s.as_str()));
    for l in pages.iter_mut().flat_map(|p| p.iter_mut()) {
        (l.plain, l.clear) = plain(&l.s, how);
    }
    how
}

#[derive(Debug, Clone)]
pub struct Found {
    pub kind: &'static str,
    pub text: String,
    pub value: Value,
    pub b: Option<[f64; 4]>,
    /// `false`: the rules had to guess a part of it.
    pub sure: bool,
}

/// The box of the title block, when there are enough of its words.
fn title_block(lines: &[Line]) -> Option<[f64; 4]> {
    let labels: Vec<[f64; 4]> = lines.iter().filter(|l| label(&l.s).is_some()).map(|l| l.b).collect();
    let b = labels.iter().copied().reduce(around).filter(|_| labels.len() >= 3)?;
    let corner = b[0] + b[2] / 2.0 > 0.5 && b[1] + b[3] / 2.0 > 0.5;
    let (right, bottom) = if corner { (1.0, 1.0) } else { (b[0] + b[2] + 0.1, b[1] + b[3] + 0.05) };
    (b[2] < 0.7 && b[3] < 0.5).then_some([b[0] - 0.01, b[1] - 0.01, right - b[0] + 0.01, bottom - b[1] + 0.01])
}

fn inside(b: [f64; 4], of: [f64; 4]) -> bool {
    let (x, y) = (b[0] + b[2] / 2.0, b[1] + b[3] / 2.0);
    x >= of[0] && x <= of[0] + of[2] && y >= of[1] && y <= of[1] + of[3]
}

/// What stands behind a label, on its line or right below it.
fn labelled(lines: &[Line], taken: &mut [bool], block: bool) -> Vec<Found> {
    let colon = |l: &Line, end: usize| l.s[end..].contains([':', '：']);
    // Outside a title block a word is a label only with its colon.
    let labels: Vec<(usize, &str, usize)> = lines.iter().enumerate().filter_map(|(n, l)| label(&l.s).filter(|f| block || colon(l, f.1)).map(|(kind, end)| (n, kind, end))).collect();
    for l in &labels {
        taken[l.0] = !l.1.is_empty() || block;
    }
    let mut said: Vec<(&str, String, [f64; 4])> = Vec::new();
    let mut pairs: Vec<(f64, &str, usize, usize)> = Vec::new();
    for (n, kind, end) in &labels {
        let l = &lines[*n];
        let behind = l.s[*end..].trim_start_matches([':', '.', ' ', '：']).trim();
        if !behind.is_empty() && colon(l, *end) {
            said.push((kind, behind.to_string(), l.b));
            continue;
        }
        for (i, v) in lines.iter().enumerate().filter(|(i, _)| block && !taken[*i]) {
            let (dx, dy) = (v.b[0] - l.b[0], v.b[1] - l.b[1]);
            if dx > -0.02 && dx < 0.2 && dy > -0.01 && dy < 0.05 {
                pairs.push((dx.max(0.0) + 2.0 * dy.max(0.0), kind, *n, i));
            }
        }
    }
    // The closest pair first, so that no label takes what stands nearer to another.
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut served = Vec::new();
    for (_, kind, n, i) in pairs {
        if !taken[i] && !served.contains(&n) {
            served.push(n);
            taken[i] = true;
            said.push((kind, lines[i].s.clone(), lines[i].b));
        }
    }
    let mut out: Vec<Found> = Vec::new();
    for (kind, text, b) in said {
        if let Some(kind) = finding::kind(kind).filter(|k| !out.iter().any(|f| f.kind == *k))
            && let Some(value) = value(kind, &text)
        {
            out.push(Found { kind, text, value, b: Some(b), sure: true });
        }
    }
    out
}

/// What the rules find on a page.
pub fn read(lines: &[Line]) -> Vec<Found> {
    let mut taken = vec![false; lines.len()];
    let block = title_block(lines);
    let mut out = labelled(lines, &mut taken, block.is_some());
    let mut push = |kind: &'static str, text: String, value: Value, b: [f64; 4], sure: bool| out.push(Found { kind, text, value, b: Some(b), sure });
    let mut notes: Option<[f64; 4]> = None;
    let mut frames: Vec<String> = Vec::new();
    for l in lines.iter().zip(&taken).filter(|l| !l.1).map(|l| l.0) {
        let clean = norm(&l.plain);
        let numbered = re!(r"^\(?\d{1,2}\s*[.)]\s+(\D.*)$").captures(&clean).map(|m| m[1].to_string());
        let body = numbered.clone().unwrap_or_else(|| clean.clone());
        let in_notes = numbered.is_some() || notes.is_some_and(|b| l.b[1] > b[1] && l.b[1] - b[1] < 0.25 && (l.b[0] - b[0]).abs() < 0.03);
        for m in re!(SPEC).find_iter(&body) {
            let end = body[m.end()..].find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '.')).map_or(body.len(), |e| m.end() + e);
            push("spec", body[m.start()..end].trim_end_matches(['.', '-']).to_string(), json!({}), l.b, true);
        }
        if l.general {
            push("general_tolerance", l.s.clone(), json!({}), l.b, true);
        } else if let Some(kind) = area(&clean) {
            notes = if kind == "notes" { Some(l.b) } else { notes };
            push(kind, l.s.clone(), json!({}), l.b, true);
        } else if let Some(word) = finish_word(&body) {
            let text = re!(r"(?i)^(?:SURFACE\s+)?(?:FINISH|TREATMENT|표면\s*처리|후처리|表面処理|表面处理|ACABADO|FINITION|ACABAMENTO)\s*[:：-]?\s*").replace(&body, "").into_owned();
            push("finish", text, json!({ "word": word }), l.b, true);
        } else if in_notes && !body.chars().all(|c| c.is_ascii_digit()) {
            push("note", body, json!({}), l.b, true);
        } else if re!(r"(?i)\bWELD(?:ED|ING)?\b|용접|溶接|焊").is_match(&clean) {
            push("weld", l.s.clone(), json!({}), l.b, true);
        } else if let Some(m) = re!(r"^Ø\s*(\d*\.\d+)\s*((?:\s*(?:[ⓂⓁ]|\([ML]\)))?(?:\s+[A-Z]){1,3})$").captures(&clean) {
            // The sign of the frame is often drawn and not written. A round zone with datums is nearly always a position.
            if let Some(v) = value("gdt", &format!("⌖ Ø{}{}", &m[1], &m[2])) {
                frames.push(m[2].to_string());
                push("gdt", finding::text("gdt", &v), v, l.b, false);
            }
        } else if block.is_none_or(|b| !inside(l.b, b)) {
            let edge = l.b[0] < 0.02 || l.b[1] < 0.03 || l.b[0] + l.b[2] > 0.98 || l.b[1] + l.b[3] > 0.97;
            let said = line(&l.plain);
            // A size with more numbers behind it than the rules know is shown to be looked at.
            if said.is_empty()
                && let Some((value, _)) = dimension(&clean).filter(|d| re!(r"^\s*\+\s*\.?\d|^\s+-\s*(?:0?\.)\d").is_match(&d.1))
                && let Ok(value) = finding::checked("dimension", &value)
            {
                push("dimension", l.s.clone(), value, l.b, false);
            }
            let alone = said.len() == 1;
            for (kind, text, value) in said {
                let text = if alone && kind != "gdt" { l.s.clone() } else { text };
                let zone = edge && re!(r"^\d{1,2}$").is_match(&clean);
                if !zone {
                    if kind == "gdt" {
                        frames.push(text.clone());
                    }
                    push(kind, text, value, l.b, l.clear);
                }
            }
        }
    }
    // A lone letter is a datum when a frame refers to it. Otherwise it may be a view, a revision or the edge of the sheet.
    for (n, l) in lines.iter().enumerate() {
        let letter = norm(&l.s);
        let named = letter.len() == 1 && letter.chars().all(|c| c.is_ascii_uppercase()) && frames.iter().any(|f| f.split([' ', '-']).any(|w| w == letter));
        if !taken[n] && named && block.is_none_or(|b| !inside(l.b, b)) {
            push("datum", letter.clone(), json!({ "letter": letter }), l.b, true);
        }
    }
    around_holes(&mut out);
    out
}

/// A counterbore on the line below its hole is there as often as the hole.
pub fn around_holes(found: &mut [Found]) {
    let holes: Vec<([f64; 4], Value)> = found.iter().filter(|f| f.kind == "hole").filter_map(|f| Some((f.b?, f.value["count"].clone()))).collect();
    for f in found.iter_mut().filter(|f| matches!(f.kind, "counterbore" | "countersink") && f.value["count"] == 1) {
        let Some(b) = f.b else { continue };
        let above = |h: &[f64; 4]| (b[0] - h[0]).abs() < 0.03 && b[1] >= h[1] && b[1] - (h[1] + h[3]) < 1.2 * b[3];
        if let Some((_, count)) = holes.iter().find(|(h, _)| above(h)) {
            f.value["count"] = count.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finding::fixture::BR_1042;
    use plugin_kit::serde_json::from_str;

    const WIDE: f64 = 2200.0 / 1527.0;

    fn pieces(sheet: &str) -> Vec<Text> {
        let sheet: Value = from_str(sheet).unwrap();
        let b = |t: &Value| [0, 1, 2, 3].map(|i| t["box"][i].as_f64().unwrap());
        sheet["texts"].as_array().unwrap().iter().map(|t| Text { s: t["s"].as_str().unwrap().into(), b: b(t) }).collect()
    }

    fn said(found: &[Found]) -> Vec<(String, String, Value)> {
        let mut out: Vec<_> = found.iter().map(|f| (f.kind.to_string(), f.text.clone(), f.value.clone())).collect();
        out.sort_by_key(|f| format!("{f:?}"));
        out
    }

    fn wanted(sheet: &str) -> Vec<(String, String, Value)> {
        let sheet: Value = from_str(sheet).unwrap();
        let one = |f: &Value| {
            let kind = f["kind"].as_str().unwrap();
            (kind.to_string(), f["text"].as_str().unwrap().to_string(), finding::checked(kind, &f["value"]).unwrap())
        };
        let mut out: Vec<_> = sheet["findings"].as_array().unwrap().iter().map(one).collect();
        out.sort_by_key(|f| format!("{f:?}"));
        out
    }

    fn text(s: &str, b: [f64; 4]) -> Text {
        Text { s: s.into(), b }
    }

    #[test]
    fn reads_the_example_drawings() {
        for sheet in [BR_1042, include_str!("../ui/sample/sh-2210.json"), include_str!("../ui/sample/pn-3308.json")] {
            let (got, want) = (said(&read(&lines(&pieces(sheet), WIDE))), wanted(sheet));
            let only = |a: &[(String, String, Value)], b: &[(String, String, Value)]| a.iter().filter(|f| !b.contains(f)).cloned().collect::<Vec<_>>();
            assert_eq!((only(&got, &want), only(&want, &got), got.len()), (vec![], vec![], want.len()));
        }
    }

    #[test]
    fn joins_the_pieces_of_one_size() {
        // Across the page, up the page, and an upper deviation above a lower one.
        let page = [
            text("Ø12", [0.10, 0.10, 0.030, 0.02]), text(" ±0.01", [0.131, 0.10, 0.04, 0.02]), text("THRU", [0.175, 0.10, 0.04, 0.02]),
            text("44", [0.90, 0.30, 0.0139, 0.022]), text("±0.05", [0.90, 0.235, 0.0139, 0.060]),
            text("20", [0.50, 0.50, 0.018, 0.02]), text("+0.02", [0.520, 0.4945, 0.025, 0.013]), text("-0.01", [0.520, 0.5085, 0.025, 0.013]),
            text("10.02", [0.50, 0.70, 0.04, 0.02]), text("9.98", [0.50, 0.722, 0.035, 0.02]),
            text("30", [0.30, 0.80, 0.018, 0.02]), text("40", [0.325, 0.80, 0.018, 0.02]),
        ];
        let mut got: Vec<String> = lines(&page, WIDE).into_iter().map(|l| l.s).collect();
        got.sort();
        assert_eq!(got, ["10.02/9.98", "20 +0.02/-0.01", "30", "40", "44 ±0.05", "Ø12 ±0.01 THRU"]);
    }

    #[test]
    fn reads_the_notation_of_each_kind() {
        let dim = |form: &str, value: f64, tol: Value| json!({ "form": form, "value": value, "unit": null, "tol": tol, "count": 1, "role": null, "mark": null });
        let tol = |kind: &str, up: f64, down: f64| json!({ "type": kind, "up": up, "down": down, "fit": null });
        let cases: [(&str, &str, Value); 30] = [
            ("dimension", "Ø28 ±0.02", dim("diameter", 28.0, tol("pm", 0.02, 0.02))),
            ("dimension", "φ20 +0.02/-0.01", dim("diameter", 20.0, tol("sep", 0.02, 0.01))),
            ("dimension", "20 +0.021 0", dim("length", 20.0, tol("sep", 0.021, 0.0))),
            ("dimension", "20 0/-0.013", dim("length", 20.0, tol("sep", 0.0, 0.013))),
            ("dimension", "20 +0.03/+0.01", dim("length", 20.03, tol("limit", 20.03, 20.01))),
            ("dimension", "20 -0.01/-0.03", dim("length", 19.99, tol("limit", 19.99, 19.97))),
            ("dimension", "10.02/9.98", dim("length", 10.02, tol("limit", 10.02, 9.98))),
            ("dimension", "⌀20 h6", dim("diameter", 20.0, json!({ "type": "fit", "up": null, "down": null, "fit": "h6" }))),
            ("dimension", "Ø25H7(+0.021/0)", dim("diameter", 25.0, json!({ "type": "fit", "up": null, "down": null, "fit": "H7" }))),
            ("dimension", "R0.5 MAX", dim("radius", 0.5, json!({ "type": "max", "up": null, "down": null, "fit": null }))),
            ("dimension", "45°±0.5°", dim("angle", 45.0, tol("pm", 0.5, 0.5))),
            ("dimension", "30°15'", dim("angle", 30.25, Value::Null)),
            ("dimension", "12,5", dim("length", 12.5, Value::Null)),
            ("dimension", "１２．５", dim("length", 12.5, Value::Null)),
            ("dimension", "1,200", dim("length", 1200.0, Value::Null)),
            ("dimension", "2X 1 1/4\" TYP", json!({ "form": "length", "value": 1.25, "unit": "in", "tol": null, "count": 2, "role": null, "mark": "typ" })),
            ("dimension", "(40)", json!({ "form": "length", "value": 40.0, "unit": null, "tol": null, "count": 1, "role": "reference", "mark": null })),
            ("dimension", "[25.4]", json!({ "form": "length", "value": 25.4, "unit": null, "tol": null, "count": 1, "role": "basic", "mark": null })),
            ("hole", "4-Ø9 관통", json!({ "d": 9.0, "depth": null, "through": true, "tol": null, "count": 4 })),
            ("hole", "Ø8 깊이 15", json!({ "d": 8.0, "depth": 15.0, "through": false, "tol": null, "count": 1 })),
            ("hole", "2x Ø6 ↧10", json!({ "d": 6.0, "depth": 10.0, "through": false, "tol": null, "count": 2 })),
            ("thread", "1/4-20 UNC THRU", json!({ "grade": "1/4-20 UNC", "pitch": null, "depth": null, "through": true, "hand": "right", "count": 1 })),
            ("thread", "4X M8 DEEP 16 LH", json!({ "grade": "M8", "pitch": null, "depth": 16.0, "through": false, "hand": "left", "count": 4 })),
            ("chamfer", "3 X 45°", json!({ "a": 3.0, "b": 3.0, "angle": 45, "count": 1 })),
            ("chamfer", "2 × 30°", json!({ "a": 2.0, "b": null, "angle": 30.0, "count": 1 })),
            ("surface", "Rz 6.3", json!({ "grade": "Rz 6.3", "removal": true })),
            ("bend", "DOWN 90° R1.5", json!({ "way": "down", "angle": 90.0, "r": 1.5 })),
            ("countersink", "⌵ Ø10 × 90°", json!({ "d": 10.0, "angle": 90.0, "count": 1 })),
            ("counterbore", "2X CBORE Ø15 ↧5", json!({ "d": 15.0, "depth": 5.0, "count": 2 })),
            ("gdt", "⟂ 0.02 Ⓜ A B-C", json!({ "rows": [{ "symbol": "perpendicularity", "tol": 0.02, "dia": false, "datums": ["A", "B-C"], "mods": ["Ⓜ"] }] })),
        ];
        for (kind, text, want) in cases {
            let want = finding::checked(kind, &want).unwrap();
            let got = line(text);
            assert_eq!(got.iter().map(|f| (f.0, &f.2)).collect::<Vec<_>>(), [(kind, &want)], "{text}");
            assert_eq!(value(kind, &finding::text(kind, &want)).as_ref(), Some(&want), "{text} written again");
        }
    }

    #[test]
    fn a_hole_and_what_is_cut_around_it_stand_on_one_line() {
        let got = line("4X Ø9 THRU ⌴ Ø15 ↧ 5");
        assert_eq!(got.iter().map(|f| (f.0, f.1.as_str(), f.2["count"].as_i64())).collect::<Vec<_>>(), [("hole", "4X Ø9 THRU", Some(4)), ("counterbore", "⌴ Ø15 ↧ 5", Some(4))]);
    }

    #[test]
    fn words_and_part_numbers_are_no_sizes() {
        for text in ["BR-1042", "1:1", "1 / 1", "SECTION A-A", "OPEN 5", "2026-12-31", "10 x 20", "MOUNT BRACKET", "6061-T6", "Rev 3", "A", "14 12", "M", "±0.1"] {
            assert_eq!(line(text).into_iter().filter(|f| f.0 != "chamfer").collect::<Vec<_>>(), [], "{text}");
        }
    }

    #[test]
    fn knows_finishes_in_every_language() {
        for (text, word) in [
            ("ANODIZE BLACK", "anodize"), ("흑색 아노다이징", "anodize"), ("白アルマイト処理", "anodize"), ("阳极氧化", "anodize"), ("ANODIZADO", "anodize"), ("ZINC PLATED", "plating"),
            ("무전해 니켈 도금", "plating"), ("三価クロメートめっき", "plating"), ("镀锌", "plating"), ("CROMADO", "plating"), ("HEAT TREAT HRC 40", "heat"), ("고주파 열처리", "heat"), ("焼入れ", "heat"),
            ("TRATAMIENTO TÉRMICO", "heat"), ("분체 도장", "paint"), ("PEINTURE NOIRE", "paint"), ("PASSIVATE", "passivate"), ("钝化", "passivate"), ("버 제거", "deburr"), ("バリ取りのこと", "deburr"), ("ÉBAVURER", "deburr"),
        ] {
            assert_eq!(finish_word(text), Some(word), "{text}");
        }
        for text in ["BASE PLATE", "BREAK SHARP EDGES C0.3", "TITANIUM", "PLATE t3"] {
            assert_eq!(finish_word(text), None, "{text}");
        }
    }

    #[test]
    fn a_general_tolerance_is_no_size() {
        let row = |s: &str, y: f64| text(s, [0.1, y, 0.0075 * s.chars().count() as f64, 0.02]);
        let page = [row("UNLESS OTHERWISE SPECIFIED:", 0.5), row(".X ±0.2", 0.53), row(".XX ±0.1", 0.56), row("6~30 ±0.2", 0.59), row("NOTES", 0.7), row("1. PER ASTM B221, TYPE 2", 0.73)];
        let found = read(&lines(&page, WIDE));
        let kinds: Vec<(&str, &str)> = found.iter().map(|f| (f.kind, f.text.as_str())).collect();
        assert_eq!(kinds.iter().filter(|k| k.0 == "general_tolerance").count(), 4);
        assert!(!kinds.iter().any(|k| k.0 == "dimension"));
        assert!(kinds.contains(&("spec", "ASTM B221")));
    }

    #[test]
    fn sizes_of_threads_in_nanometres() {
        assert_eq!(["M6×1", "1/4-20 UNC", "#10-32 UNF", "1-1/2-6 UNC"].map(thread_size), [Some(6_000_000), Some(6_350_000), Some(4_826_000), Some(38_100_000)]);
    }

    #[test]
    fn a_whole_drawing_tells_how_its_commas_are_read() {
        let how = |texts: &[&str]| commas(texts.iter().copied());
        assert_eq!(how(&["12,021", "10,500", "0,021"]), Commas::Decimal);
        assert_eq!(how(&["1,200", "12.5"]), Commas::Thousands);
        assert_eq!(how(&["12,021/12,000", "40"]), Commas::Decimal);
        assert_eq!(how(&["1,200", "10,500"]), Commas::Unknown);
        assert_eq!(how(&["1.250,5", "1,200", "M6×1.0"]), Commas::Decimal);
        assert_eq!(how(&["12,5", "1.5", "1,200"]), Commas::Unknown);
        assert_eq!(plain("Ø12,021/12,000 1,234,567", Commas::Decimal), ("Ø12.021/12.000 1,234,567".into(), true));
        assert_eq!(plain("1,200", Commas::Thousands), ("1200".into(), true));
        assert_eq!(plain("1,200", Commas::Unknown), ("1,200".into(), false));
    }

    #[test]
    fn minutes_are_parts_of_a_degree() {
        for (text, size, tol) in [("45° ±30'", 45.0, 0.5), ("30° ±0°30'", 30.0, 0.5), ("30°15' ±15'", 30.25, 0.25), ("45°±0.5°", 45.0, 0.5), ("10°0'36\" ±1°", 10.01, 1.0)] {
            let v = value("dimension", text).unwrap();
            assert_eq!((&v["form"], &v["value"], &v["tol"]["type"], &v["tol"]["up"]), (&json!("angle"), &json!(size), &json!("pm"), &json!(tol)), "{text}");
        }
    }

    #[test]
    fn numbered_threads_are_not_inches() {
        assert_eq!(["10-32 UNF", "#10-32 UNF", "4-40 UNC", "1-64 UNC", "1-8 UNC", "2-4.5 UNC"].map(thread_size), [Some(4_826_000), Some(4_826_000), Some(2_844_800), Some(1_854_200), Some(25_400_000), Some(50_800_000)]);
    }

    #[test]
    fn a_deviation_that_cannot_be_read_is_to_be_looked_at() {
        assert_eq!(reading("dimension", "40 +0.1").map(|r| r.1), Some(false));
        assert_eq!(reading("hole", "4X Ø9 THRU EQ SPACED").map(|r| r.1), Some(true));
        let found = read(&[Line::new("40 +0.1", [0.3, 0.3, 0.1, 0.02], 0.02)]);
        assert_eq!(found.iter().map(|f| (f.kind, f.text.as_str(), f.sure)).collect::<Vec<_>>(), [("dimension", "40 +0.1", false)]);
    }
}
