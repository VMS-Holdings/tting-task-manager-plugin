//! Old records from a table that is pasted: which column is what, a look at it, and putting it in as past work.
use crate::ask::{self, list_of, strict};
use crate::scan::norm;
use crate::{actuals, lines, parts};
use plugin_kit::App;
use plugin_kit::db::{self, all, one};
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

const ROWS: usize = 2000;
const COLUMNS: usize = 60;
const BYTES: usize = 4_000_000;
const PREVIEW: usize = 10;
const SECONDS: u64 = 60;
const QUANTITIES: usize = 8;
const NOTE_MAX: usize = 4000;

/// What a column can hold, with the longest text it takes and the words above such a column.
const FIELDS: [(&str, usize, &str); 16] = [
    ("number", 80, r"품번|도번|부품\s*번호|도면\s*번호|part\s*(?:no|number|#)|p/?n|drawing\s*(?:no|number)|dwg.*|item\s*(?:no|number)|品番|図番|零件号|图号|料号|referencia|n[º°o]\.?\s*(?:de\s*)?(?:pieza|pe[çc]a|pi[èe]ce|plano|plan|desenho)|r[ée]f[ée]rence|refer[êe]ncia|c[óo]digo"),
    ("revision", 20, r"리비전|개정|rev(?:ision)?\.?|改訂|版本|版次|revisi[óo]n|r[ée]vision|indice|revis[ãa]o"),
    ("name", 200, r"품명|부품명|제품명|이름|(?:part\s*)?name|description|title|品名|名称|部品名|零件名称|nombre|descripci[óo]n|denominaci[óo]n|nom|d[ée]signation|nome|descri[çc][ãa]o"),
    ("customer", 120, r"거래처|고객사?|업체|발주처|customer|client|company|顧客|取引先|得意先|客户|cliente|empresa"),
    ("quote_number", 60, r"견적\s*번호|quote\s*(?:no|number|#)?|quotation.*|rfq.*|見積(?:番号)?|报价(?:单)?号?|(?:n[º°o]\.?\s*)?(?:de\s*)?(?:cotizaci[óo]n|presupuesto|devis|cota[çc][ãa]o|or[çc]amento)"),
    ("date", 40, r"날짜|일자|견적일|작업일|date|日付|日期|fecha|data"),
    ("material", 200, r"소재|재질|재료|material|mat'?l|材質|材料|材质|mat[ée]riau|mati[èe]re"),
    ("x", 40, r"x|가로|길이|length|l|長さ|长|长度|largo|longueur|comprimento"),
    ("y", 40, r"y|세로|폭|너비|width|w|幅|宽|宽度|ancho|largeur|largura"),
    ("z", 40, r"z|높이|두께|height|thickness|h|t|高さ|厚さ|高|厚|高度|厚度|alto|altura|espesor|hauteur|[ée]paisseur|espessura"),
    ("process", 80, r"공정(?:명)?|작업(?:명)?|operation|process|工程|工序|operaci[óo]n|proceso|op[ée]ration|proc[ée]d[ée]|opera[çc][ãa]o|processo"),
    ("setup", 40, r"(?:실제\s*)?(?:준비|셋업|세팅)(?:\s*시간)?|set\s*-?\s*up(?:\s*time)?|段取り?(?:時間)?|准备(?:时间|工时)?|(?:tiempo\s*de\s*)?preparaci[óo]n|(?:temps\s*de\s*)?(?:r[ée]glage|pr[ée]paration)|(?:tempo\s*de\s*)?(?:prepara[çc][ãa]o|setup)"),
    ("run", 40, r"(?:실제\s*)?가공(?:\s*시간)?|개당\s*시간|run(?:\s*time)?|cycle(?:\s*time)?|加工(?:時間|时间|工时)?|(?:tiempo\s*de\s*)?(?:mecanizado|ciclo)|(?:temps\s*d[e'’]\s*)?(?:usinage|cycle)|(?:tempo\s*de\s*)?(?:usinagem|ciclo)"),
    ("quantity", 40, r"수량|q'?ty\.?|quantity|数量|個数|cantidad|quantit[ée]|qtd\.?|quantidade"),
    ("unit_price", 40, r"단가|개당\s*(?:단가|금액)|unit\s*price|price|単価|单价|precio(?:\s*unitario)?|prix(?:\s*unitaire)?|pre[çc]o(?:\s*unit[áa]rio)?"),
    ("note", NOTE_MAX, r"비고|메모|참고|notes?|remarks?|comments?|備考|备注|notas?|observaci[óo]n(?:es)?|remarques?|observa[çc](?:[ãa]o|[õo]es)"),
];

const SYSTEM: &str = "You match the columns of a table of old machining jobs to fields. The input is JSON: `head` holds the names of the columns and `rows` the first rows.
Give one entry for each column, in order: `field` is what the column holds, or null when it is none of the fields, and `unit` is `m` or `h` for a time and `mm` or `in` for a size when the table says it, else null.
Fields: number (part or drawing number), revision, name (what the part is called), customer, quote_number, date, material, x, y, z (the outside sizes: length, width, height or thickness),
process (the operation, such as milling), setup (time to set up once), run (time for one piece), quantity, unit_price, note. Use each field at most once. A total price or a total time is none of them.";

// --- the table ---

/// Rows of cells. Quotes hold separators and line ends, as in a CSV file or cells copied from a spreadsheet.
fn table(text: &str) -> Vec<Vec<String>> {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    let mark = separator(&text);
    let mut rows = Vec::new();
    let (mut row, mut cell) = (Vec::new(), String::new());
    let mut rest = text.as_str();
    let mut closes = true;
    while let Some(c) = rest.chars().next() {
        if c == '"' && cell.trim().is_empty() && closes {
            match quoted(&rest[1..], mark) {
                Some((inside, len)) => {
                    cell = inside;
                    rest = &rest[1 + len..];
                    continue;
                }
                None => closes = false,
            }
        }
        rest = &rest[c.len_utf8()..];
        if c == mark {
            row.push(std::mem::take(&mut cell));
        } else if c == '\n' {
            row.push(std::mem::take(&mut cell));
            rows.push(std::mem::take(&mut row));
        } else {
            cell.push(c);
        }
    }
    row.push(cell);
    rows.push(row);
    let clean = |r: Vec<String>| r.into_iter().map(|c| c.trim().to_string()).collect::<Vec<_>>();
    rows.into_iter().map(clean).filter(|r| r.iter().any(|c| !c.is_empty())).collect()
}

/// What stands up to the closing quote, and how long that is with it. `None` when no quote closes a cell: then it is an inch sign.
fn quoted(text: &str, mark: char) -> Option<(String, usize)> {
    let mut out = String::new();
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if c != '"' {
            out.push(c);
        } else if chars.peek().is_some_and(|n| n.1 == '"') {
            out.push('"');
            chars.next();
        } else {
            let behind = text[at + 1..].trim_start_matches([' ']).chars().next();
            return behind.is_none_or(|b| b == mark || b == '\n').then_some((out, at + 1));
        }
    }
    None
}

fn separator(text: &str) -> char {
    let first: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).take(5).collect();
    let least = |mark: char| first.iter().map(|l| l.matches(mark).count()).min().unwrap_or(0);
    let head = first.first().copied().unwrap_or_default();
    // A comma may stand inside of numbers, so it comes last.
    ['\t', ';', ','].into_iter().find(|m| least(*m) > 0).or_else(|| ['\t', ';', ','].into_iter().find(|m| head.contains(*m))).unwrap_or('\t')
}

struct Table {
    head: Vec<String>,
    rows: Vec<Vec<String>>,
}

fn opened(text: &str) -> Out<Table> {
    if text.trim().is_empty() {
        return Err(user("error.nothing"));
    }
    if text.len() > BYTES {
        return Err(user("error.too_long"));
    }
    let mut rows = table(text);
    let wide = rows.iter().map(Vec::len).max().unwrap_or(0);
    // A first row with a number in it and no known word is a record.
    let first = rows.first().cloned().unwrap_or_default();
    let is_head = first.iter().any(|c| known_field(c).is_some()) || !first.iter().any(|c| number(c, false).is_some());
    let head = if is_head { rows.remove(0) } else { vec![] };
    if rows.is_empty() {
        return Err(user("error.nothing"));
    }
    if rows.len() > ROWS || wide > COLUMNS {
        return Err(user("error.too_many"));
    }
    let fill = |mut r: Vec<String>| {
        r.resize(wide, String::new());
        r
    };
    Ok(Table { head: fill(head), rows: rows.into_iter().map(fill).collect() })
}

/// The name of a column without what stands in brackets behind it.
fn known_field(name: &str) -> Option<&'static str> {
    static WORDS: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| FIELDS.iter().map(|f| (f.0, Regex::new(&format!("(?i)^(?:{})$", f.2)).expect("a pattern of this file"))).collect());
    let name = norm(name);
    let bare = name.split(['(', '[']).next().unwrap_or_default().trim().trim_end_matches([':', '.']);
    WORDS.iter().find(|w| w.1.is_match(bare) || w.1.is_match(name.trim())).map(|w| w.0)
}

fn unit_in(name: &str, field: &str) -> Option<&'static str> {
    static HOURS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)[(\[]\s*(?:시간|h|hrs?|hours?|時間|小时)\s*[)\]]|\bhours?\b|\bhrs?\b").expect("a pattern of this file"));
    static MINUTES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)[(\[]\s*(?:분|m|min|mins|minutes?|分)\s*[)\]]|\bmin(?:ute)?s?\b").expect("a pattern of this file"));
    static INCHES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)[(\[]\s*(?:in|inch|inches|")\s*[)\]]|\binch(?:es)?\b|인치"#).expect("a pattern of this file"));
    match field {
        "setup" | "run" if HOURS.is_match(name) => Some("h"),
        "setup" | "run" if MINUTES.is_match(name) => Some("m"),
        "x" | "y" | "z" if INCHES.is_match(name) => Some("in"),
        "x" | "y" | "z" if name.to_lowercase().contains("mm") => Some("mm"),
        _ => None,
    }
}

fn usual_unit(field: Option<&str>) -> Option<&'static str> {
    match field {
        Some("setup" | "run") => Some("m"),
        Some("x" | "y" | "z") => Some("mm"),
        _ => None,
    }
}

// --- cells ---

/// `1.234,5`, `1,234.5`, `12,5` and full-width digits. `comma`: this column has decimals behind a comma.
fn number(text: &str, comma: bool) -> Option<f64> {
    let wide = |c: char| if ('０'..='９').contains(&c) || matches!(c, '．' | '，' | '－') { char::from_u32(c as u32 - 0xFEE0).unwrap_or(c) } else { c };
    let text: String = text.trim().chars().map(wide).filter(|c| !matches!(c, ' ' | '\u{a0}' | '\u{202f}' | '\'')).collect();
    if text.is_empty() || !text.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',') || !text.contains(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let (dot, last) = (text.rfind('.'), text.rfind(','));
    let grouped = |sign: char| {
        let parts: Vec<&str> = text.split(sign).collect();
        parts.len() > 1 && (1..=3).contains(&parts[0].len()) && !parts[0].starts_with('0') && parts[1..].iter().all(|p| p.len() == 3)
    };
    let plain = match (dot, last) {
        (Some(d), Some(c)) if c > d => text.replace('.', "").replace(',', "."),
        (Some(_), Some(_)) => text.replace(',', ""),
        (None, Some(_)) if grouped(',') && !comma => text.replace(',', ""),
        (None, Some(_)) => text.replace(',', "."),
        (Some(_), None) if (comma && grouped('.')) || text.matches('.').count() > 1 && grouped('.') => text.replace('.', ""),
        _ => text,
    };
    plain.parse::<f64>().ok().filter(|n| n.is_finite())
}

/// One cell with a comma that can only be a decimal one tells how the whole column is written.
fn decimals_by_comma<'a>(mut cells: impl Iterator<Item = &'a String>) -> bool {
    static ONLY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[^,]*\d*,(?:\d{1,2}|\d{4,})\D*$|^\D*0,\d+\D*$|\.\d{3},\d+").expect("a pattern of this file"));
    cells.any(|c| ONLY.is_match(&norm_digits(c)))
}

fn norm_digits(text: &str) -> String {
    text.chars().map(|c| if ('！'..='～').contains(&c) { char::from_u32(c as u32 - 0xFEE0).unwrap_or(c) } else { c }).collect()
}

/// A size in mm. A unit in the cell counts more than that of the column.
fn size(text: &str, unit: &str, comma: bool) -> Option<f64> {
    let text = norm_digits(text).trim().to_lowercase();
    let (bare, inch) = match (text.strip_suffix("mm"), ["inches", "inch", "in", "\"", "인치"].iter().find_map(|s| text.strip_suffix(s))) {
        (Some(t), _) => (t, false),
        (_, Some(t)) => (t, true),
        _ => (text.as_str(), unit == "in"),
    };
    let mm = number(bare, comma)? * if inch { 25.4 } else { 1.0 };
    let mm = (mm * 1e6).round() / 1e6;
    (mm > 0.0 && mm <= 100_000.0).then_some(mm)
}

fn price_e4(text: &str, comma: bool) -> Option<i64> {
    let text = norm_digits(text);
    let bare = text.trim().trim_matches(|c: char| c.is_alphabetic() || c.is_whitespace() || "$€£¥₩￥￦".contains(c));
    let e4 = (number(bare, comma)? * 10_000.0).round();
    (e4 <= 1e16).then_some(e4 as i64)
}

fn quantity(text: &str, comma: bool) -> Option<i64> {
    static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\s*(?:개|ea|pcs?|個|个|件|uds?\.?|un\.?|pzs?\.?)\.?$").expect("a pattern of this file"));
    let text = norm_digits(text.trim());
    number(&WORD.replace(&text, ""), comma).filter(|n| n.fract() == 0.0 && (1.0..=1_000_000.0).contains(n)).map(|n| n as i64)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Day {
    /// ms since 1970, noon of the computer's day.
    At(i64),
    /// Both orders make a day, or the year is missing.
    Either,
    /// No such day.
    Never,
}

fn date_parts(text: &str) -> Option<Vec<i64>> {
    static DATE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d{1,4})\s*[-./년年]\s*(\d{1,2})(?:\s*[-./월月]\s*(\d{1,4}))?\s*[일日.]?(?:[T\s]+\d{1,2}:\d{2}.*)?$").expect("a pattern of this file"));
    let text = norm_digits(text);
    let m = DATE.captures(text.trim())?;
    (1..=3).filter_map(|i| m.get(i)).map(|p| p.as_str().parse().ok()).collect()
}

/// `order` is `dmy` or `mdy` when it is known.
fn day(c: &Connection, text: &str, order: Option<&str>) -> Out<Day> {
    let Some(p) = date_parts(text) else { return Ok(Day::Never) };
    let century = |y: i64| if y < 100 { 2000 + y } else { y };
    let (year, month, date) = match (p.as_slice(), order) {
        ([y, m, d], _) if *y > 31 => (Some(*y), *m, *d),
        ([a, b, y], _) if *a > 12 && *b <= 12 => (Some(century(*y)), *b, *a),
        ([a, b, y], _) if *b > 12 && *a <= 12 => (Some(century(*y)), *a, *b),
        ([a, b, y], _) if a == b => (Some(century(*y)), *a, *b),
        ([a, b, y], Some(o)) => if o == "dmy" { (Some(century(*y)), *b, *a) } else { (Some(century(*y)), *a, *b) },
        ([a, b], _) if *a > 12 && *b <= 12 => (None, *b, *a),
        ([a, b], _) if *b > 12 && *a <= 12 => (None, *a, *b),
        ([a, b], Some(o)) => if o == "dmy" { (None, *b, *a) } else { (None, *a, *b) },
        _ => return Ok(Day::Either),
    };
    if !(1..=12).contains(&month) || !(1..=31).contains(&date) || year.is_some_and(|y| !(1970..=2200).contains(&y)) {
        return Ok(Day::Never);
    }
    // SQLite knows the calendar and the computer's time zone. A day without a year was the last time there was one.
    let sql = "WITH d (day) AS (SELECT printf('%04d-%02d-%02d', coalesce(?1, CAST(strftime('%Y', 'now', 'localtime') AS INTEGER) - (printf('%02d-%02d', ?2, ?3) > strftime('%m-%d', 'now', 'localtime'))), ?2, ?3))
        SELECT CAST(strftime('%s', day || ' 12:00', 'utc') AS INTEGER) * 1000 FROM d WHERE date(day, '+0 days') = day";
    Ok(one(c, sql, (year, month, date), |r| r.get(0))?.map_or(Day::Never, Day::At))
}

/// The order the dates of the table show by themselves, and whether it has to be asked for.
fn order(rows: &[Vec<String>], column: Option<usize>, given: Option<&str>) -> (Option<&'static str>, bool) {
    let given = match given { Some("dmy") => Some("dmy"), Some("mdy") => Some("mdy"), _ => None };
    let Some(column) = column else { return (given, false) };
    let parts: Vec<Vec<i64>> = rows.iter().filter_map(|r| date_parts(&r[column])).filter(|p| p[0] <= 31).collect();
    let (days_first, months_first) = (parts.iter().any(|p| p[0] > 12 && p[1] <= 12), parts.iter().any(|p| p[1] > 12 && p[0] <= 12));
    let shown = match (days_first, months_first) { (true, false) => Some("dmy"), (false, true) => Some("mdy"), _ => None };
    let known = given.or(shown);
    let open = parts.iter().any(|p| p[0] <= 12 && p[1] <= 12 && p[0] != p[1]);
    (known, open && known.is_none())
}

// --- the columns ---

struct Column {
    field: Option<&'static str>,
    unit: Option<&'static str>,
    comma: bool,
}

fn columns(args: &Value, table: &Table) -> Out<Vec<Column>> {
    let given = args["columns"].as_array().filter(|c| c.len() <= COLUMNS).ok_or_else(|| user("error.nothing"))?;
    let mut out: Vec<Column> = Vec::new();
    for i in 0..table.head.len() {
        let field = given.get(i).and_then(|c| c["field"].as_str()).and_then(|f| FIELDS.iter().find(|x| x.0 == f)).map(|f| f.0);
        if field.is_some() && out.iter().any(|c| c.field == field) {
            return Err(user("error.failed"));
        }
        let unit = given.get(i).and_then(|c| c["unit"].as_str()).and_then(|u| ["m", "h", "mm", "in"].into_iter().find(|k| *k == u));
        let comma = decimals_by_comma(table.rows.iter().map(|r| &r[i]));
        out.push(Column { field, unit: unit.or(usual_unit(field)), comma });
    }
    if out.iter().all(|c| c.field.is_none()) {
        return Err(user("error.nothing"));
    }
    Ok(out)
}

fn schema() -> Value {
    let names: Vec<&str> = FIELDS.iter().map(|f| f.0).collect();
    let one_of = |names: Vec<&str>| json!({ "anyOf": [{ "type": "string", "enum": names }, { "type": "null" }] });
    strict(json!({ "columns": list_of(json!({ "field": one_of(names), "unit": one_of(vec!["m", "h", "mm", "in"]) })) }))
}

pub fn read(app: &App, args: &Value) -> Rpc {
    let table = opened(args["text"].as_str().unwrap_or_default())?;
    let short = |t: &String| t.chars().take(80).collect::<String>();
    let sample: Vec<Vec<String>> = table.rows.iter().take(5).map(|r| r.iter().map(short).collect()).collect();
    let by_word: Vec<Option<&str>> = table.head.iter().map(|h| known_field(h)).collect();
    let input = json!({ "head": table.head.iter().map(short).collect::<Vec<_>>(), "rows": sample });
    let answer = ask::json(app, SYSTEM, &input, &schema(), SECONDS).filter(|a| a["columns"].as_array().is_some_and(|c| c.len() == table.head.len()));
    let mut used: HashSet<&str> = HashSet::new();
    let mut shown = Vec::new();
    for (i, name) in table.head.iter().enumerate() {
        let said = answer.as_ref().map(|a| &a["columns"][i]);
        let field = match said {
            Some(said) => FIELDS.iter().find(|f| said["field"] == f.0).map(|f| f.0),
            None => by_word[i],
        };
        let field = field.filter(|f| used.insert(f));
        let timed = |u: &str| matches!(field, Some("setup" | "run")) == matches!(u, "m" | "h");
        let said_unit = said.and_then(|s| ["m", "h", "mm", "in"].into_iter().find(|u| s["unit"] == *u)).filter(|u| timed(u));
        let unit = usual_unit(field).map(|usual| field.and_then(|f| unit_in(name, f)).or(said_unit).unwrap_or(usual));
        shown.push(json!({ "name": name, "sample": table.rows.iter().map(|r| &r[i]).find(|c| !c.is_empty()).map(short).unwrap_or_default(), "field": field, "unit": unit }));
    }
    let date = shown.iter().position(|c| c["field"] == "date");
    Ok(json!({ "by": if answer.is_some() { "ai" } else { "rules" }, "columns": shown, "rows": table.rows.len(), "ask_order": order(&table.rows, date, None).1 }))
}

// --- the records ---

#[derive(Default)]
struct Record {
    /// The fields of a part that are texts.
    texts: HashMap<&'static str, String>,
    sizes: [Option<f64>; 3],
    setup: Option<i64>,
    run: Option<i64>,
    quantity: Option<i64>,
    price: Option<i64>,
    at: Option<i64>,
    bad: Vec<usize>,
    /// A cell that cannot be read keeps its row out. A day that never was does not.
    ok: bool,
    /// There already, here or in the storage.
    known: bool,
    usable: bool,
}

type Key = [String; 4];

impl Record {
    fn text(&self, field: &str) -> &str {
        self.texts.get(field).map_or("", String::as_str)
    }

    /// What makes two rows the same part. A row without a number or name is a part of its own.
    fn part(&self) -> Option<[String; 3]> {
        same_part(self.text("number"), self.text("name"), self.text("revision"), self.text("quote_number"))
    }

    fn key(&self) -> Option<Key> {
        self.part().map(|[a, b, c]| [a, b, c, fold(self.text("process"))])
    }
}

fn fold(text: &str) -> String {
    text.trim().to_lowercase()
}

fn same_part(number: &str, name: &str, revision: &str, quote: &str) -> Option<[String; 3]> {
    let who = if number.trim().is_empty() { format!("\u{1}{}", fold(name)) } else { fold(number) };
    (who.len() > 1 || !number.trim().is_empty()).then(|| [who, fold(revision), fold(quote)])
}

fn known(c: &Connection) -> Out<HashSet<Key>> {
    let sql = "SELECT p.number, p.name, p.revision, p.quote_number, coalesce(o.name, '') FROM parts p LEFT JOIN operations o ON o.part_id = p.id WHERE p.sample = 0";
    let rows = all(c, sql, [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?)))?;
    Ok(rows.into_iter().filter_map(|r| same_part(&r.0, &r.1, &r.2, &r.3).map(|[a, b, c]| [a, b, c, fold(&r.4)])).collect())
}

fn records(c: &Connection, table: &Table, columns: &[Column], order: Option<&str>) -> Out<Vec<Record>> {
    let mut seen = known(c)?;
    let mut out = Vec::new();
    for row in &table.rows {
        let mut r = Record { ok: true, ..Record::default() };
        for (i, (cell, column)) in row.iter().zip(columns).enumerate().filter(|(_, (cell, _))| !cell.is_empty()) {
            let Some(field) = column.field else { continue };
            let unit = column.unit.unwrap_or_default();
            let time = |text: &str| number(text, column.comma).map_or_else(|| actuals::whole_time(text, unit), |n| actuals::whole_time(&n.to_string(), unit));
            let read = match field {
                "x" | "y" | "z" => {
                    let size = size(cell, unit, column.comma);
                    r.sizes[usize::from(field == "y") + 2 * usize::from(field == "z")] = size;
                    size.is_some()
                }
                "setup" => { r.setup = time(cell); r.setup.is_some() }
                "run" => { r.run = time(cell); r.run.is_some() }
                "quantity" => { r.quantity = quantity(cell, column.comma); r.quantity.is_some() }
                "unit_price" => { r.price = price_e4(cell, column.comma); r.price.is_some() }
                "date" => {
                    match day(c, cell, order)? {
                        Day::At(at) => r.at = Some(at),
                        Day::Never => r.bad.push(i),
                        Day::Either => {}
                    }
                    true
                }
                _ => {
                    let most = FIELDS.iter().find(|f| f.0 == field).map_or(0, |f| f.1);
                    r.texts.insert(field, cell.clone());
                    cell.chars().count() <= most
                }
            };
            if !read {
                r.bad.push(i);
                r.ok = false;
            }
        }
        r.known = r.ok && r.key().is_some_and(|k| !seen.insert(k));
        out.push(r);
    }
    // Rows of one part share its sizes, and one of them with a time is enough.
    let mut whole: HashMap<[String; 3], (bool, bool)> = HashMap::new();
    let has = |r: &Record| (r.sizes.iter().all(Option::is_some), r.setup.is_some() || r.run.is_some());
    for r in out.iter().filter(|r| r.ok && !r.known) {
        if let Some(key) = r.part() {
            let both = whole.entry(key).or_default();
            *both = (both.0 || has(r).0, both.1 || has(r).1);
        }
    }
    for r in &mut out {
        let (sized, timed) = r.part().and_then(|k| whole.get(&k).copied()).unwrap_or_else(|| has(r));
        r.usable = r.ok && sized && timed;
    }
    Ok(out)
}

struct Checked {
    table: Table,
    records: Vec<Record>,
    ask_order: bool,
}

fn checked(c: &Connection, args: &Value) -> Out<Checked> {
    let table = opened(args["text"].as_str().unwrap_or_default())?;
    let columns = columns(args, &table)?;
    let (order, ask_order) = order(&table.rows, columns.iter().position(|c| c.field == Some("date")), args["order"].as_str());
    let records = records(c, &table, &columns, order)?;
    Ok(Checked { table, records, ask_order })
}

pub fn check(app: &App, args: &Value) -> Rpc {
    let found = checked(&app.db()?, args)?;
    let row = |(cells, r): (&Vec<String>, &Record)| {
        let cells: Vec<Value> = cells.iter().enumerate().map(|(i, v)| json!({ "v": v, "bad": r.bad.contains(&i) })).collect();
        json!({ "cells": cells, "ok": r.ok, "usable": r.usable })
    };
    let count = |f: &dyn Fn(&Record) -> bool| found.records.iter().filter(|r| f(r)).count();
    Ok(json!({
        "rows": found.table.rows.iter().zip(&found.records).take(PREVIEW).map(row).collect::<Vec<_>>(),
        "add": count(&|r| r.ok && !r.known), "skip": count(&|r| r.known), "bad": count(&|r| !r.ok), "unusable": count(&|r| r.ok && !r.known && !r.usable), "ask_order": found.ask_order,
    }))
}

pub fn add(app: &App, args: &Value) -> Rpc {
    app.write(|c| {
        let found = checked(c, args)?;
        if found.ask_order {
            return Err(user("error.need_order"));
        }
        let rows: Vec<&Record> = found.records.iter().filter(|r| r.ok && !r.known).collect();
        if rows.is_empty() {
            return Err(user("error.nothing"));
        }
        let mut order: Vec<Vec<&Record>> = Vec::new();
        let mut at: HashMap<[String; 3], usize> = HashMap::new();
        for r in &rows {
            match r.part().map(|k| *at.entry(k).or_insert(order.len())) {
                Some(i) if i < order.len() => order[i].push(r),
                _ => order.push(vec![r]),
            }
        }
        // The number of rows goes with the name of the batch: several of them can be one part.
        let batch = format!("{}.{}", plugin_kit::unique(), rows.len());
        let processes: HashMap<String, i64> = all(c, "SELECT name, id FROM processes ORDER BY id DESC", [], |r| Ok((fold(&r.get::<_, String>(0)?), r.get(1)?)))?.into_iter().collect();
        for part in order {
            insert(c, &part, &batch, &processes)?;
        }
        db::bump(c)?;
        let (known, bad) = (found.records.iter().filter(|r| r.known).count(), found.records.iter().filter(|r| !r.ok).count());
        Ok(json!({ "batch": batch, "added": rows.len(), "skipped": known, "bad": bad }))
    })
}

fn insert(c: &Connection, rows: &[&Record], batch: &str, processes: &HashMap<String, i64>) -> Out<()> {
    let mut set = Map::new();
    for field in ["number", "revision", "name", "customer", "quote_number", "material"] {
        if let Some(text) = rows.iter().map(|r| r.text(field)).find(|t| !t.is_empty()) {
            set.insert(field.into(), json!(text));
        }
    }
    for (i, field) in ["x", "y", "z"].into_iter().enumerate() {
        if let Some(mm) = rows.iter().find_map(|r| r.sizes[i]) {
            set.insert(field.into(), json!(mm));
        }
    }
    let mut notes: Vec<&str> = Vec::new();
    for note in rows.iter().map(|r| r.text("note")).filter(|n| !n.is_empty()) {
        if !notes.contains(&note) {
            notes.push(note);
        }
    }
    if !notes.is_empty() {
        set.insert("note".into(), json!(notes.join("\n").chars().take(NOTE_MAX).collect::<String>()));
    }
    let mut quantities: Vec<i64> = rows.iter().filter_map(|r| r.quantity).collect();
    quantities.sort_unstable();
    quantities.dedup();
    quantities.truncate(QUANTITIES);
    let prices: Map<String, Value> = rows.iter().filter_map(|r| Some((r.quantity?, r.price?))).filter(|(q, _)| quantities.contains(q)).map(|(q, e4)| (q.to_string(), json!(e4))).collect();
    if !quantities.is_empty() {
        set.insert("quantities".into(), json!(quantities));
    }
    let part = parts::insert(c, &Value::Object(set), "import", batch)?;
    let mut made: Vec<&i64> = Vec::new();
    for r in rows.iter().filter(|r| !r.text("process").is_empty() || r.setup.is_some() || r.run.is_some()) {
        lines::add_past(c, part, r.text("process"), r.setup, r.run)?;
        made.extend(processes.get(&fold(r.text("process"))));
    }
    // The process of the part is what similar work is looked up by.
    if let Some(process) = made.first() {
        parts::set_process(c, part, **process, true)?;
    }
    let at = rows.iter().find_map(|r| r.at);
    c.prepare_cached("UPDATE parts SET created_at = coalesce(?2, created_at), unit_prices = ?3 WHERE id = ?1")?.execute((part, at, Value::Object(prices).to_string()))?;
    Ok(())
}

pub fn undo(app: &App, args: &Value) -> Rpc {
    let batch = args["batch"].as_str().unwrap_or_default().to_string();
    app.write(|c| {
        let parts = c.execute("DELETE FROM parts WHERE batch = ?1 AND batch <> '' AND source = 'import'", [&batch])?;
        let rows = batch.rsplit('.').next().and_then(|n| n.parse::<usize>().ok()).unwrap_or(parts);
        let n = if parts == 0 { 0 } else { rows };
        db::bump(c)?;
        Ok(json!({ "n": n }))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finding::fixture;
    use std::time::Instant;

    fn fields(list: &[&str]) -> Value {
        list.iter().map(|f| json!({ "field": if f.is_empty() { Value::Null } else { json!(f) } })).collect()
    }

    fn no_model() -> std::sync::Arc<App> {
        let app = fixture::app();
        app.host.stand_in(|_, _| Err("no model".into()));
        app
    }

    #[test]
    fn splits_tables_as_they_are_pasted() {
        let want = vec![vec!["a", "b, c\nd"], vec!["1\" pipe", "say \"x\""]];
        assert_eq!(table("a\t\"b, c\nd\"\r\n1\" pipe\t\"say \"\"x\"\"\"\r\n\r\n"), want);
        assert_eq!(table("\u{feff}a;1,5\nb;2,5"), [["a", "1,5"], ["b", "2,5"]]);
        assert_eq!(table("a,b\n\"1,5\",2"), [["a", "b"], ["1,5", "2"]]);
        assert_eq!(table("a\t\"5\nb\t6"), [["a", "\"5"], ["b", "6"]]);
    }

    #[test]
    fn reads_numbers_as_people_write_them() {
        for (text, comma, want) in [
            ("1,234.5", false, Some(1234.5)), ("1.234,5", false, Some(1234.5)), ("12,5", false, Some(12.5)), ("1,234", false, Some(1234.0)), ("1,234", true, Some(1.234)), ("1.234", false, Some(1.234)),
            ("1.234", true, Some(1234.0)), ("１１６", false, Some(116.0)), ("0,125", false, Some(0.125)), ("1 200", false, Some(1200.0)), ("18O", false, None), ("-5", false, None), ("", false, None), (".", false, None),
        ] {
            assert_eq!(number(text, comma), want, "{text}");
        }
        assert_eq!((size("116mm", "in", false), size("1", "in", false), size("1\"", "mm", false), size("0", "mm", false), size("100001", "mm", false)), (Some(116.0), Some(25.4), Some(25.4), None, None));
        assert_eq!((price_e4("₩34,400", false), price_e4("$59.36", false), quantity("50개", false), quantity("1.5", false)), (Some(344_000_000), Some(593_600), Some(50), None));
    }

    #[test]
    fn reads_dates_and_asks_when_they_can_be_two_days() {
        let app = no_model();
        let c = app.db().unwrap();
        let shown = |text: &str, order: Option<&str>| match day(&c, text, order).unwrap() {
            Day::At(at) => one(&c, "SELECT date(?1 / 1000, 'unixepoch', 'localtime')", [at], |r| r.get::<_, String>(0)).unwrap().unwrap(),
            other => format!("{other:?}"),
        };
        for text in ["2026-12-31", "2026.12.31", "2026. 12. 31.", "12/31/2026", "31/12/2026", "2026년 12월 31일", "2026-12-31 09:00"] {
            assert_eq!(shown(text, None), "2026-12-31", "{text}");
        }
        assert_eq!((shown("03/04/2026", None), shown("03/04/2026", Some("dmy")), shown("03/04/2026", Some("mdy"))), ("Either".into(), "2026-04-03".into(), "2026-03-04".into()));
        assert_eq!((shown("2026-02-30", None), shown("2024-02-29", None), shown("2025-02-29", None), shown("soon", None)), ("Never".into(), "2024-02-29".into(), "Never".into(), "Never".into()));
        assert_eq!(shown("3/4", None), "Either");
        let rows = |dates: &[&str]| dates.iter().map(|d| vec![d.to_string()]).collect::<Vec<_>>();
        assert_eq!(order(&rows(&["03/04/2026", "2026-01-01"]), Some(0), None), (None, true));
        assert_eq!(order(&rows(&["03/04/2026", "25/04/2026"]), Some(0), None), (Some("dmy"), false));
        assert_eq!(order(&rows(&["03/04/2026"]), Some(0), Some("mdy")), (Some("mdy"), false));
    }

    #[test]
    fn matches_columns_by_their_words_without_a_model() {
        let app = no_model();
        let got = read(&app, &json!({ "text": "품번\t가로\t세로\t높이(inch)\t준비 시간(시간)\t가공(분)\t합계\nBR-1\t116\t90\t70\t3\t14\t9" })).unwrap();
        let shown: Vec<(&Value, &Value)> = got["columns"].as_array().unwrap().iter().map(|c| (&c["field"], &c["unit"])).collect();
        let want = [(json!("number"), Value::Null), (json!("x"), json!("mm")), (json!("y"), json!("mm")), (json!("z"), json!("in")), (json!("setup"), json!("h")), (json!("run"), json!("m")), (Value::Null, Value::Null)];
        assert_eq!(shown, want.iter().map(|w| (&w.0, &w.1)).collect::<Vec<_>>());
        assert_eq!((&got["by"], &got["rows"], &got["columns"][0]["sample"]), (&json!("rules"), &json!(1), &json!("BR-1")));
    }

    #[test]
    fn a_model_uses_each_field_once() {
        let app = fixture::app();
        app.host.stand_in(|_, _| Ok(json!({ "value": { "columns": [{ "field": "number", "unit": null }, { "field": "number", "unit": null }, { "field": "setup", "unit": "in" }] } })));
        let got = read(&app, &json!({ "text": "a\tb\tc\nBR-1\tx\t3" })).unwrap();
        assert_eq!((&got["by"], &got["columns"][0]["field"], &got["columns"][1]["field"], &got["columns"][2]["unit"]), (&json!("ai"), &json!("number"), &Value::Null, &json!("m")));
    }

    const JOBS: &str = "품번,리비전,공정,X,Y,Z,준비,가공,날짜,수량,단가
BR-1,A,밀링,116,90,70,190,14,2026-02-30,10,\"34,400\"
BR-1,A,선반,,,,20,3,,50,30000
BR-2,,밀링,18O,90,70,1,1,,,
BR-3,,,,,,,,2026-03-01,,
BR-1,a,밀링,116,90,70,190,14,,,";

    fn args(text: &str) -> Value {
        json!({ "text": text, "columns": fields(&["number", "revision", "process", "x", "y", "z", "setup", "run", "date", "quantity", "unit_price"]) })
    }

    #[test]
    fn puts_old_work_in_and_takes_it_back() {
        let app = no_model();
        let seen = check(&app, &args(JOBS)).unwrap();
        assert_eq!((&seen["add"], &seen["skip"], &seen["bad"], &seen["unusable"]), (&json!(3), &json!(1), &json!(1), &json!(1)));
        let rows = seen["rows"].as_array().unwrap();
        // A day that never was is marked, and its row still goes in. A number that cannot be read keeps its row out.
        assert_eq!((&rows[0]["cells"][8]["bad"], &rows[0]["ok"], &rows[0]["usable"], &rows[1]["usable"]), (&json!(true), &json!(true), &json!(true), &json!(true)));
        assert_eq!((&rows[2]["cells"][3]["bad"], &rows[2]["ok"], &rows[3]["usable"]), (&json!(true), &json!(false), &json!(false)));
        let done = add(&app, &args(JOBS)).unwrap();
        assert_eq!((&done["added"], &done["skipped"], &done["bad"]), (&json!(3), &json!(1), &json!(1)));
        let c = app.db().unwrap();
        let part = |sql: &str| one(&c, sql, [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))).unwrap().unwrap();
        assert_eq!(part("SELECT dim_l, quantities, unit_prices FROM parts WHERE number = 'BR-1'"), (116_000_000, "[10,50]".into(), "{\"10\":344000000,\"50\":300000000}".into()));
        assert_eq!(part("SELECT count(*), group_concat(name), group_concat(actual_setup_cs) FROM operations"), (2, "밀링,선반".into(), "1140000,120000".into()));
        assert_eq!(part("SELECT count(*), date(max(created_at) / 1000, 'unixepoch', 'localtime'), '' FROM parts WHERE number = 'BR-3'").1, "2026-03-01");
        assert_eq!(add(&app, &args(JOBS)), Err(user("error.nothing")));
        assert_eq!(undo(&app, &json!({ "batch": done["batch"] })).unwrap()["n"], done["added"]);
        assert_eq!(undo(&app, &json!({ "batch": done["batch"] })).unwrap()["n"], 0);
        assert_eq!(undo(&app, &json!({ "batch": "" })).unwrap()["n"], 0);
        assert_eq!(db::count(&c, "SELECT count(*) FROM operations", []).unwrap(), 0);
    }

    #[test]
    fn does_not_guess_the_order_of_a_date() {
        let app = no_model();
        let table = json!({ "text": "a\tb\nBR-1\t03/04/2026", "columns": fields(&["number", "date"]) });
        assert_eq!(check(&app, &table).unwrap()["ask_order"], true);
        assert_eq!(add(&app, &table), Err(user("error.need_order")));
        let mut told = table.clone();
        told["order"] = json!("dmy");
        assert_eq!(add(&app, &told).unwrap()["added"], 1);
    }

    #[test]
    fn two_thousand_rows_and_not_one_more() {
        let app = no_model();
        let head = JOBS.lines().next().unwrap();
        let text = |n: usize| (0..n).map(|i| format!("\nP-{i},A,밀링,{}.5,90,70,190,14,2026-01-05,10,34400", i + 1)).fold(head.to_string(), |a, b| a + &b);
        let began = Instant::now();
        assert_eq!(add(&app, &args(&text(ROWS))).unwrap()["added"], 2000);
        assert!(began.elapsed().as_secs() < 20, "{:?}", began.elapsed());
        assert_eq!(check(&app, &args(&text(ROWS + 1))), Err(user("error.too_many")));
    }
}
