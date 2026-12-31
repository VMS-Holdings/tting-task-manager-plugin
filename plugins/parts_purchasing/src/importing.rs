//! Tables and texts out of files, and parts or lines out of tables. The check and the import judge a row with the same function.
use crate::words::{self, Dec, bare};
use crate::{books, files};
use calamine::{Data, DataRef, DataType, Reader, Xls, Xlsx};
use encoding_rs::{EUC_KR, Encoding, GB18030, SHIFT_JIS, WINDOWS_1252};
use plugin_kit::rpc::{Out, Rpc, not_found, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, from_str, json};
use plugin_kit::{App, Env, LANGS, db, unique};
use std::collections::{HashMap, HashSet};
use std::io::Cursor;
use std::panic::{AssertUnwindSafe, catch_unwind};

const ROWS: usize = 5000;
const SHOWN: usize = 50;
const CHECKED: usize = 200;
const COLUMNS: usize = 60;
/// Characters of a cell. Longer ones are cut when they are read.
const CELL: usize = 2000;
const UNPACKED: u64 = 512 << 20;

/// The number of the row in its file, and its cells.
pub type Rows = Vec<(u64, Vec<String>)>;

// ---------- what is in a file ----------
/// Words of a file, and its rows when it is a table.
pub struct Opened {
    pub text: String,
    pub rows: Option<Rows>,
}

fn unreadable() -> plugin_kit::rpc::Fault {
    user("error.no_text")
}

/// What the file is, its bytes say. Its name only tells a mail from a plain text.
pub fn open(name: &str, bytes: &[u8], lang: &str) -> Out<Opened> {
    // The readers of both formats can panic on a broken file.
    let guarded = |f: &dyn Fn() -> Option<Opened>| catch_unwind(AssertUnwindSafe(f)).ok().flatten();
    let low = name.to_lowercase();
    let out = if bytes[..bytes.len().min(1024)]
        .windows(5)
        .any(|w| w == b"%PDF-")
    {
        guarded(&|| {
            Some(Opened {
                text: pdf_extract::extract_text_from_mem(bytes).ok()?,
                rows: None,
            })
        })
    } else if bytes.starts_with(b"PK\x03\x04") {
        guarded(&|| sheet(xlsx(bytes)?))
    } else if bytes.starts_with(b"\xD0\xCF\x11\xE0") {
        guarded(&|| sheet(xls(bytes)?))
    } else {
        let text = decode(bytes, lang).ok_or_else(unreadable)?;
        if low.ends_with(".eml") {
            Some(Opened {
                text: mail(bytes, lang),
                rows: None,
            })
        } else {
            let rows = (low.ends_with(".csv") || low.ends_with(".tsv"))
                .then(|| table(&text))
                .transpose()?;
            Some(Opened { text, rows })
        }
    };
    out.filter(|o| o.text.chars().any(char::is_alphanumeric))
        .ok_or_else(unreadable)
}

fn sheet(rows: Rows) -> Option<Opened> {
    let text = rows
        .iter()
        .map(|r| r.1.join("\t"))
        .collect::<Vec<_>>()
        .join("\n");
    Some(Opened {
        text,
        rows: Some(rows),
    })
}

fn cell(d: &Data) -> String {
    let text = match d {
        Data::DateTime(t) if t.is_datetime() => t
            .as_datetime()
            .map(|t| t.format("%Y-%m-%d").to_string())
            .unwrap_or_default(),
        Data::DateTimeIso(s) => s.split('T').next().unwrap_or_default().to_string(),
        Data::Empty | Data::Error(_) => String::new(),
        d => d.as_string().unwrap_or_else(|| d.to_string()),
    };
    tidy(&text)
}

fn tidy(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(CELL)
        .collect()
}

fn put(rows: &mut Rows, (row, col): (u32, u32), text: String) {
    if text.is_empty() || col as usize >= COLUMNS {
        return;
    }
    let no = u64::from(row) + 1;
    if rows.last().is_none_or(|r| r.0 != no) {
        rows.push((no, vec![]));
    }
    if let Some((_, cells)) = rows.last_mut() {
        cells.resize(cells.len().max(col as usize + 1), String::new());
        cells[col as usize] = text;
    }
}

/// What the files of a zip say they unpack to, from its directory.
fn unpacked(bytes: &[u8]) -> u64 {
    let size = |i: usize| {
        bytes.get(i + 24..i + 28).map_or(0, |b| {
            u64::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        })
    };
    bytes
        .windows(4)
        .enumerate()
        .filter(|(_, w)| *w == b"PK\x01\x02")
        .map(|(i, _)| size(i))
        .sum()
}

/// The first sheet that holds something.
fn xlsx(bytes: &[u8]) -> Option<Rows> {
    if unpacked(bytes) > UNPACKED {
        return None;
    }
    let mut book = Xlsx::new(Cursor::new(bytes)).ok()?;
    for name in book.sheet_names() {
        // Cell by cell: a sheet with one cell in the last corner would claim a table of billions.
        let Ok(mut cells) = book.worksheet_cells_reader(&name) else {
            continue;
        };
        let mut rows = vec![];
        while let Ok(Some(c)) = cells.next_cell() {
            let text = match c.get_value() {
                DataRef::SharedString(s) => tidy(s),
                v => cell(&Data::from(v.clone())),
            };
            put(&mut rows, c.get_position(), text);
            if rows.len() > ROWS + 20 {
                break;
            }
        }
        if !rows.is_empty() {
            return Some(rows);
        }
    }
    None
}

fn xls(bytes: &[u8]) -> Option<Rows> {
    let mut book = Xls::new(Cursor::new(bytes)).ok()?;
    for name in book.sheet_names() {
        let Ok(range) = book.worksheet_range(&name) else {
            continue;
        };
        let (top, left) = range.start().unwrap_or_default();
        let mut rows = vec![];
        for (row, col, d) in range.used_cells().take_while(|c| c.0 <= ROWS + 20) {
            put(&mut rows, (top + row as u32, left + col as u32), cell(d));
        }
        if !rows.is_empty() {
            return Some(rows);
        }
    }
    None
}

/// UTF-8, UTF-16 with its mark, else what the language of the person was written in before.
fn decode(bytes: &[u8], lang: &str) -> Option<String> {
    let text = if let Some((mark, _)) = Encoding::for_bom(bytes) {
        mark.decode(bytes).0.into_owned()
    } else if let Ok(t) = std::str::from_utf8(bytes) {
        t.to_string()
    } else {
        let first = match lang {
            "ja" => SHIFT_JIS,
            "zh-Hans" => GB18030,
            "es" | "fr" | "pt-BR" => WINDOWS_1252,
            _ => EUC_KR,
        };
        let tries = [first, EUC_KR, SHIFT_JIS, GB18030, WINDOWS_1252];
        let read =
            |e: &'static Encoding| e.decode_without_bom_handling_and_without_replacement(bytes);
        tries.into_iter().find_map(read)?.into_owned()
    };
    let odd = text
        .chars()
        .filter(|c| {
            (c.is_control() && !matches!(c, '\n' | '\r' | '\t' | '\u{c}')) || *c == '\u{fffd}'
        })
        .count();
    (odd * 20 <= text.chars().count()).then_some(text)
}

// ---------- mails ----------
/// The words of a mail without what stands above them.
fn mail(bytes: &[u8], lang: &str) -> String {
    let mut parts = (String::new(), String::new());
    part(bytes, lang, 0, &mut parts);
    if parts.0.trim().is_empty() {
        unmark(&parts.1)
    } else {
        parts.0
    }
}

fn split(bytes: &[u8]) -> (String, &[u8]) {
    let two = |mark: &[u8]| {
        bytes
            .windows(mark.len())
            .position(|w| w == mark)
            .map(|i| (i, i + mark.len()))
    };
    let at = match (two(b"\r\n\r\n"), two(b"\n\n")) {
        (Some(a), Some(b)) => Some(if a.0 < b.0 { a } else { b }),
        (a, b) => a.or(b),
    };
    let (head, from) = at.unwrap_or((bytes.len(), bytes.len()));
    // A line that begins with a space goes on with the one above.
    let head = String::from_utf8_lossy(&bytes[..head])
        .replace("\r\n", "\n")
        .replace("\n ", " ")
        .replace("\n\t", " ");
    (head, &bytes[from..])
}

fn header(head: &str, name: &str) -> String {
    let line = head.lines().find(|l| {
        l.split_once(':')
            .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(name))
    });
    line.and_then(|l| l.split_once(':'))
        .map(|x| x.1.trim().to_string())
        .unwrap_or_default()
}

fn setting(header: &str, name: &str) -> Option<String> {
    header
        .split(';')
        .skip(1)
        .filter_map(|p| p.split_once('='))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case(name))
        .map(|(_, v)| v.trim().trim_matches('"').to_string())
}

fn part(bytes: &[u8], lang: &str, deep: usize, out: &mut (String, String)) {
    let (head, body) = split(bytes);
    let kind = header(&head, "content-type");
    let low = kind.to_lowercase();
    if low.starts_with("multipart/") {
        let Some(mark) = setting(&kind, "boundary").filter(|b| !b.is_empty() && deep < 5) else {
            return;
        };
        let mark = format!("--{mark}").into_bytes();
        let starts: Vec<usize> = body
            .windows(mark.len())
            .enumerate()
            .filter(|(i, w)| *w == mark.as_slice() && (*i == 0 || body[i - 1] == b'\n'))
            .map(|x| x.0)
            .collect();
        for pair in starts.windows(2) {
            let piece = &body[pair[0] + mark.len()..pair[1]];
            let from = piece
                .iter()
                .position(|b| *b == b'\n')
                .map_or(piece.len(), |i| i + 1);
            part(&piece[from..], lang, deep + 1, out);
        }
        return;
    }
    if !(low.is_empty() || low.starts_with("text/"))
        || header(&head, "content-disposition")
            .to_lowercase()
            .starts_with("attachment")
    {
        return;
    }
    let raw = match header(&head, "content-transfer-encoding")
        .to_lowercase()
        .as_str()
    {
        "base64" => {
            use base64::Engine;
            let kept: Vec<u8> = body
                .iter()
                .copied()
                .filter(|b| !b.is_ascii_whitespace())
                .collect();
            base64::engine::general_purpose::STANDARD
                .decode(kept)
                .unwrap_or_default()
        }
        "quoted-printable" => quoted(body),
        _ => body.to_vec(),
    };
    let named = setting(&kind, "charset").and_then(|c| Encoding::for_label(c.as_bytes()));
    let text = named
        .map(|e| e.decode(&raw).0.into_owned())
        .or_else(|| decode(&raw, lang))
        .unwrap_or_default()
        .replace("\r\n", "\n");
    let to = if low.starts_with("text/html") {
        &mut out.1
    } else {
        &mut out.0
    };
    to.push_str(&text);
    to.push('\n');
}

fn quoted(body: &[u8]) -> Vec<u8> {
    let (mut out, mut i) = (vec![], 0);
    while i < body.len() {
        let hex = body
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (body[i], hex) {
            (b'=', Some(b)) => {
                out.push(b);
                i += 3;
            }
            (b'=', None) => {
                i += body[i..]
                    .iter()
                    .position(|b| *b == b'\n')
                    .map_or(1, |n| n + 1)
            }
            (b, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    out
}

/// The words of a page: a cell ends with a tab, a row and a paragraph with a line.
fn unmark(html: &str) -> String {
    let (mut out, mut rest, mut skip) = (String::new(), html, "");
    while let Some(i) = rest.find('<') {
        if skip.is_empty() {
            out.push_str(&rest[..i].split_whitespace().collect::<Vec<_>>().join(" "));
        }
        let Some(end) = rest[i..].find('>') else {
            break;
        };
        let tag = rest[i + 1..i + end].to_lowercase();
        let name = tag
            .split([' ', '\n'])
            .next()
            .unwrap_or_default()
            .trim_end_matches('/');
        match name {
            "style" | "script" | "head" => {
                skip = if name == "head" {
                    "/head"
                } else if name == "style" {
                    "/style"
                } else {
                    "/script"
                }
            }
            n if n == skip => skip = "",
            "/td" | "/th" => out.push('\t'),
            "br" | "/p" | "/div" | "/tr" | "/li" | "/h1" | "/h2" | "/h3" | "/table" => {
                out.push('\n')
            }
            _ => out.push(' '),
        }
        rest = &rest[i + end + 1..];
    }
    if skip.is_empty() {
        out.push_str(rest);
    }
    for (code, c) in [
        ("&nbsp;", " "),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&amp;", "&"),
    ] {
        out = out.replace(code, c);
    }
    out
}

// ---------- tables ----------
/// The rows of a text parted by tabs, semicolons or commas.
pub fn table(text: &str) -> Out<Rows> {
    let some = |mark: char| text.lines().take(20).filter(|l| l.contains(mark)).count();
    let mark = if some('\t') > 0 {
        b'\t'
    } else if some(';') > some(',') {
        b';'
    } else {
        b','
    };
    let text = text.trim_start_matches('\u{feff}');
    let mut read = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(mark)
        .from_reader(text.as_bytes());
    let mut rows = vec![];
    for r in read.records() {
        let r = r.map_err(|_| unreadable())?;
        let cells: Vec<String> = r.iter().take(COLUMNS).map(tidy).collect();
        if cells.iter().any(|c| !c.is_empty()) {
            rows.push((r.position().map_or(0, csv::Position::line), cells));
        }
        if rows.len() > ROWS + 20 {
            break;
        }
    }
    Ok(rows)
}

/// What a column can be, with the words people put above it. The language of the app adds its own `csv.*`.
const HEADS: &[(&str, &str)] = &[
    (
        "ship",
        "ship|vessel|vessel name|배|선박|선명|船名|船舶|船|buque|barco|navire|bateau|navio|embarcação",
    ),
    (
        "name",
        "name|item|item name|description|description of goods|part name|article|품명|품목|품목명|부품|부품명|이름|내역|品名|品目|名称|部品名|物品名称|nombre|artículo|descripción|désignation|nom|libellé|nome|descrição|item descrição",
    ),
    (
        "number",
        "number|part no|part number|part no.|p/n|pn|code|item code|item no.|impa|impa code|issa|maker part no|부품번호|품번|번호|코드|품목코드|部品番号|品番|型番|零件号|件号|编号|número de pieza|referencia|código|référence|réf|numéro|número da peça|referência",
    ),
    (
        "number_kind",
        "number kind|code type|번호 종류|番号種別|编号类型|tipo de número|type de numéro|tipo de número",
    ),
    (
        "spec",
        "spec|specification|size|dimension|규격|사양|치수|規格|仕様|规格|especificación|medida|spécification|dimension|especificação",
    ),
    (
        "maker",
        "maker|manufacturer|brand|제조사|메이커|제조원|メーカー|製造元|制造商|厂家|fabricante|marca|fabricant|marque",
    ),
    (
        "gear",
        "machinery|equipment|machine|설비|기기|장비|기기명|機器|設備|设备|equipo|máquina|équipement|machine|equipamento",
    ),
    (
        "model",
        "model|type|모델|형식|型式|モデル|型号|modelo|modèle",
    ),
    (
        "serial",
        "serial|serial no|serial no.|serial number|s/n|일련번호|제조번호|製造番号|シリアル|序列号|número de serie|numéro de série|número de série",
    ),
    ("unit", "unit|uom|단위|単位|单位|unidad|unité|unidade"),
    (
        "class",
        "class|category|분류|구분|分類|分类|categoría|clase|catégorie|categoria",
    ),
    (
        "memo",
        "memo|remark|remarks|note|notes|비고|메모|참고|備考|メモ|备注|observaciones|nota|notas|remarque|remarques|observações",
    ),
    (
        "min",
        "min|minimum|min stock|최소|최소 수량|최소재고|最小|最小在庫|最低库存|mínimo|minimo|mínimo",
    ),
    (
        "max",
        "max|maximum|max stock|최대|최대 수량|최대재고|最大|最大在庫|最高库存|máximo|maximo",
    ),
    (
        "lead_days",
        "lead days|lead time days|납기 일수|조달 일수|リードタイム|采购天数|días de entrega|délai (jours)|dias de entrega",
    ),
    (
        "weight",
        "criticality|critical|importance|중요도|중요|重要度|重要性|criticidad|importancia|criticité|criticidade",
    ),
    (
        "qty",
        "qty|quantity|q'ty|qnty|stock|rob|수량|현재|현재 수량|재고|현재고|재고 수량|요청 수량|견적 수량|발주 수량|数量|在庫|在庫数|库存|cantidad|cant.|existencias|quantité|qté|stock actuel|quantidade|qtd|qtde|estoque",
    ),
    (
        "place",
        "place|location|위치|보관 위치|보관장소|保管場所|置場|存放位置|库位|ubicación|emplacement|localização",
    ),
    (
        "price",
        "price|unit price|u/price|단가|単価|单价|precio|precio unitario|prix|prix unitaire|p.u.|preço|preço unitário",
    ),
    (
        "discount",
        "discount|할인|値引|割引|折扣|descuento|remise|desconto",
    ),
    (
        "days",
        "lead time|delivery|delivery time|납기|납기일|납기(일)|納期|交货期|交期|plazo|plazo de entrega|délai|délai de livraison|prazo|prazo de entrega",
    ),
    (
        "damaged",
        "damaged|파손|파손 수량|破損|损坏|dañado|endommagé|danificado",
    ),
    (
        "received",
        "received|delivered|납품 수량|받은 수량|인수 수량|납품|受領数|納品数|实收|到货数量|recibido|entregado|reçu|livré|recebido|entregue",
    ),
];
pub const ITEM: &[&str] = &[
    "name",
    "number",
    "number_kind",
    "spec",
    "maker",
    "gear",
    "model",
    "serial",
    "unit",
    "qty",
    "memo",
];
const PART: &[&str] = &[
    "name",
    "number",
    "number_kind",
    "spec",
    "maker",
    "gear",
    "model",
    "serial",
    "unit",
    "class",
    "memo",
    "min",
    "max",
    "lead_days",
    "weight",
    "qty",
    "place",
    "ship",
];

/// What a column with this word above it is, among `wanted`.
fn head(env: &Env, word: &str, wanted: &[&str]) -> Option<&'static str> {
    let short = word.split(['(', '（', '[']).next().unwrap_or_default();
    let (w, short) = (bare(word), bare(short));
    if w.is_empty() {
        return None;
    }
    let own = |key: &str| bare(&env.texts.t(&env.lang, &format!("csv.{key}"), &[])) == w;
    let all = || HEADS.iter().filter(|h| wanted.contains(&h.0));
    all()
        .find(|(key, _)| own(key))
        .or_else(|| {
            all().find(|(_, words)| words.split('|').map(bare).any(|x| x == w || x == short))
        })
        .map(|h| h.0)
}

/// What each column is. A field is taken once, by the first column that fits.
fn heads(env: &Env, cells: &[String], wanted: &[&str]) -> Vec<Option<&'static str>> {
    let mut seen = HashSet::new();
    cells
        .iter()
        .map(|c| head(env, c, wanted).filter(|h| seen.insert(*h)))
        .collect()
}

/// The row that names the columns, with what they are. Titles may stand above it.
pub fn head_row(
    env: &Env,
    rows: &Rows,
    wanted: &[&str],
) -> Option<(usize, Vec<Option<&'static str>>)> {
    let found = |i: usize| (i, heads(env, &rows[i].1, wanted));
    let count = |h: &[Option<&str>]| h.iter().flatten().count();
    let best = (0..rows.len().min(10))
        .map(found)
        .max_by_key(|(i, h)| (count(h), usize::MAX - i))?;
    (count(&best.1) >= if best.0 == 0 { 1 } else { 2 }).then_some(best)
}

// ---------- the import ----------
fn read(app: &App, args: &Value) -> Rpc {
    let env = app.env();
    let (rows, for_lines) = (given(&env, args)?, args["for"] == "lines");
    let wanted = if for_lines { ITEM } else { PART };
    let (names, first) = match head_row(&env, &rows, wanted) {
        Some((i, found)) => (
            rows[i].1.iter().cloned().zip(found).collect::<Vec<_>>(),
            i + 1,
        ),
        None => (vec![], 0),
    };
    let rows = &rows[first..];
    if rows.is_empty() {
        return Err(user("error.no_rows"));
    }
    if rows.len() > ROWS {
        return Err(user(format!(
            "error.too_many_rows|{}",
            json!({ "n": ROWS })
        )));
    }
    let wide = rows
        .iter()
        .map(|r| r.1.len())
        .max()
        .unwrap_or(0)
        .max(names.len());
    let columns: Vec<Value> = (0..wide).map(|i| json!({ "index": i, "head": names.get(i).map_or("", |n| &n.0), "as": names.get(i).and_then(|n| n.1) })).collect();
    let key = format!("i-{}", unique());
    let kept = json!({ "for": if for_lines { "lines" } else { "parts" }, "rows": rows });
    std::fs::write(files::piece(&env, &key)?, kept.to_string())
        .map_err(|_| user("error.storage"))?;
    let shown: Vec<&Vec<String>> = rows.iter().take(SHOWN).map(|r| &r.1).collect();
    Ok(json!({ "key": key, "n": rows.len(), "columns": columns, "rows": shown }))
}

fn given(env: &Env, args: &Value) -> Out<Rows> {
    if let Some(text) = args["text"].as_str() {
        if text.len() as u64 > files::TOP {
            return Err(user("error.too_big"));
        }
        return table(text);
    }
    let f = files::sent(env, &s(args, "token"))?;
    let o = open(&f.name, &f.bytes, &env.lang)?;
    o.rows.map_or_else(|| table(&o.text), Ok)
}

/// The rows of an import, each with its values by field.
pub struct Batch {
    lines: bool,
    rows: Vec<(u64, Map<String, Value>)>,
    ship: Option<i64>,
}

impl Batch {
    /// Rows a tool gave, already by field.
    pub fn of(rows: &[Value], ship: Option<i64>) -> Self {
        let text = |v: &Value| {
            v.as_str().map_or_else(
                || {
                    if v.is_null() {
                        String::new()
                    } else {
                        v.to_string()
                    }
                },
                String::from,
            )
        };
        let one = |v: &Value| {
            v.as_object()
                .into_iter()
                .flatten()
                .map(|(k, v)| (k.clone(), json!(text(v).trim())))
                .collect()
        };
        Batch {
            lines: false,
            rows: rows
                .iter()
                .enumerate()
                .map(|(i, v)| (i as u64 + 1, one(v)))
                .collect(),
            ship,
        }
    }

    fn kept(env: &Env, args: &Value) -> Out<Self> {
        let text = std::fs::read_to_string(files::piece(env, &s(args, "key"))?)
            .map_err(|_| user("error.file_gone"))?;
        let v: Value = from_str(&text).map_err(|_| user("error.file_gone"))?;
        let lines = v["for"] == "lines";
        let fields = if lines { ITEM } else { PART };
        let names: Vec<Option<&str>> = args["as"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|a| a.as_str().filter(|a| fields.contains(a)))
            .collect();
        let rows = v["rows"].as_array().into_iter().flatten().map(|r| {
            let mut out = Map::new();
            for (name, cell) in names.iter().zip(r[1].as_array().into_iter().flatten()) {
                if let Some(name) = name.filter(|n| !out.contains_key(*n)) {
                    out.insert(
                        name.into(),
                        json!(unguard(cell.as_str().unwrap_or_default())),
                    );
                }
            }
            (r[0].as_u64().unwrap_or(0), out)
        });
        Ok(Batch {
            lines,
            rows: rows.collect(),
            ship: args["ship"].as_i64(),
        })
    }
}

/// Takes away the mark an export puts before `=` and the like.
fn unguard(cell: &str) -> &str {
    cell.strip_prefix('\'')
        .filter(|c| c.starts_with(['=', '+', '-', '@']))
        .unwrap_or(cell)
}

struct Known {
    id: i64,
    unit: String,
    limits: Limits,
}

/// The least and the most, as numbers of the plugin.
type Limits = [Option<f64>; 2];

fn limits(values: &Map<String, Value>) -> Limits {
    ["min", "max"].map(|k| values.get(k).and_then(Value::as_f64))
}

/// Those given, and where none is given the others.
fn over(given: Limits, others: Limits) -> Limits {
    [given[0].or(others[0]), given[1].or(others[1])]
}

/// What rows are held against.
struct Shelf {
    parts: HashMap<(String, String, String), Known>,
    /// Limits of a part on one ship.
    on_ship: HashMap<(i64, i64), Limits>,
    ships: Vec<(i64, String)>,
    /// Decimals are written with a comma.
    comma: bool,
}

fn key(name: &str, number: &str, maker: &str) -> (String, String, String) {
    let one = |t: &str| {
        t.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    (one(name), one(number), one(maker))
}

impl Shelf {
    /// What a row that was taken leaves for the rows after it.
    fn keep(&mut self, v: &Verdict, part: i64) {
        let text = |k: &str| v.values.get(k).and_then(Value::as_str).unwrap_or_default();
        let at = key(text("name"), text("number"), text("maker"));
        let own = self.parts.get(&at).map(|p| p.limits);
        let given = limits(&v.values);
        if let (Some(ship), Some(_)) = (v.ship, own) {
            let there = self.on_ship.entry((part, ship)).or_default();
            *there = over(given, *there);
        }
        let limits = match own {
            // A known part keeps its own beside those of a ship.
            Some(own) if v.ship.is_some() => own,
            own => over(given, own.unwrap_or_default()),
        };
        let unit = text("unit").into();
        self.parts.insert(
            at,
            Known {
                id: part,
                unit,
                limits,
            },
        );
    }

    fn of(env: &Env, c: &Connection, batch: &Batch) -> Out<Self> {
        let row = |r: &plugin_kit::rusqlite::Row<'_>| {
            Ok((
                key(
                    &r.get::<_, String>(1)?,
                    &r.get::<_, String>(2)?,
                    &r.get::<_, String>(3)?,
                ),
                Known {
                    id: r.get(0)?,
                    unit: r.get(4)?,
                    limits: [thousandths(r.get(5)?), thousandths(r.get(6)?)],
                },
            ))
        };
        let parts = db::all(
            c,
            "SELECT id, name, number, maker, unit, min, max FROM parts ORDER BY id DESC",
            [],
            row,
        )?
        .into_iter()
        .collect();
        let frame = books::run(env, c, "frame", &json!({ "ship": null }))?;
        let ships = frame["ships"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| Some((x["id"].as_i64()?, bare(x["name"].as_str()?))))
            .collect();
        let text = |r: &Map<String, Value>| {
            ["qty", "min", "max"]
                .iter()
                .filter_map(|k| r.get(*k)?.as_str().map(String::from))
                .collect::<Vec<_>>()
                .join("\n")
        };
        let on_ship = db::all(
            c,
            "SELECT part_id, ship_id, min, max FROM stock WHERE min IS NOT NULL OR max IS NOT NULL",
            [],
            |r| {
                Ok((
                    (r.get(0)?, r.get(1)?),
                    [thousandths(r.get(2)?), thousandths(r.get(3)?)],
                ))
            },
        )?
        .into_iter()
        .collect();
        Ok(Shelf {
            parts,
            on_ship,
            ships,
            comma: batch
                .rows
                .iter()
                .any(|r| words::comma_decimals(&text(&r.1))),
        })
    }
}

fn thousandths(n: Option<i64>) -> Option<f64> {
    n.map(|n| n as f64 / 1000.0)
}

/// A number of the plugin's own size: up to 9,999,999 with three decimals.
pub fn quantity(text: &str, comma: bool) -> Option<Value> {
    let d = Dec::of(&words::number(text, comma)?)?;
    (d.0 >= 0 && d <= Dec(9_999_999 * 10_000) && d.0 % 10 == 0)
        .then(|| from_str(&d.text()).unwrap_or_default())
}

/// A code by itself or by its name in any of the languages.
fn code(env: &Env, group: &str, codes: &[&'static str], text: &str) -> Option<&'static str> {
    let w = bare(text);
    let fits = |c: &str| {
        bare(c) == w
            || LANGS
                .iter()
                .any(|l| bare(&env.texts.t(l, &format!("enum.{group}.{c}"), &[])) == w)
    };
    codes.iter().find(|c| fits(c)).copied()
}

struct Verdict {
    /// The key of the reason when the row cannot be taken.
    why: Option<&'static str>,
    part: Option<i64>,
    ship: Option<i64>,
    /// What is saved, by field. Empty cells are left out.
    values: Map<String, Value>,
}

/// What becomes of one row. `lines`: rows of a document instead of parts.
fn judge(env: &Env, shelf: &Shelf, batch: &Batch, row: &Map<String, Value>) -> Verdict {
    let text = |k: &str| {
        row.get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default()
    };
    let mut v = Verdict {
        why: None,
        part: None,
        ship: batch.ship,
        values: Map::new(),
    };
    let bad = |v: &mut Verdict, why: &'static str| v.why = v.why.or(Some(why));
    for (k, top, why) in [
        ("name", 512, "bad.row_name_long"),
        ("number", 80, "bad.row_number_long"),
        ("spec", 500, "bad.row_long"),
        ("maker", 120, "bad.row_long"),
        ("gear", 120, "bad.row_long"),
        ("model", 120, "bad.row_long"),
        ("serial", 120, "bad.row_long"),
        (
            "memo",
            if batch.lines { 1000 } else { 2000 },
            "bad.row_long",
        ),
        ("place", 60, "bad.row_long"),
    ] {
        if text(k).chars().count() > top {
            bad(&mut v, why);
        }
        if !text(k).is_empty() {
            v.values.insert(k.into(), json!(text(k)));
        }
    }
    if text("name").is_empty() {
        bad(&mut v, "bad.name");
    }
    let known = shelf
        .parts
        .get(&key(text("name"), text("number"), text("maker")));
    v.part = known.map(|p| p.id);
    if words::unit(text("unit")).is_none() && text("unit").chars().count() > words::UNIT_TOP {
        bad(&mut v, "bad.row_unit_long");
    } else if !text("unit").is_empty() {
        v.values
            .insert("unit".into(), json!(words::unit_or(text("unit"))));
    } else if let Some(p) = known {
        v.values.insert("unit".into(), json!(p.unit));
    } else {
        bad(&mut v, "bad.row_unit");
    }
    for (k, why) in [
        ("qty", "bad.row_qty"),
        ("min", "bad.row_min"),
        ("max", "bad.row_max"),
        ("lead_days", "bad.row_lead_days"),
    ] {
        if text(k).is_empty() {
            continue;
        }
        match quantity(text(k), shelf.comma)
            .filter(|n| k != "lead_days" || n.as_i64().is_some_and(|n| n <= 3650))
        {
            Some(n) => {
                v.values.insert(k.into(), n);
            }
            None => bad(&mut v, why),
        }
    }
    if let (Some(min), Some(max)) = (
        v.values.get("min").and_then(Value::as_f64),
        v.values.get("max").and_then(Value::as_f64),
    ) && min > max
    {
        bad(&mut v, "bad.row_min_max");
    }
    let codes: [(&str, &str, &[&'static str]); 3] = [
        (
            "weight",
            "bad.row_weight",
            &["normal", "essential", "critical"],
        ),
        (
            "class",
            "bad.row_class",
            &["equipment", "spare", "consumable", "service"],
        ),
        (
            "number_kind",
            "bad.row_number_kind",
            &["own", "vendor", "impa", "issa", "maker", "barcode"],
        ),
    ];
    for (k, why, codes) in codes {
        if !text(k).is_empty() {
            match code(env, k, codes, text(k)) {
                Some(c) => {
                    v.values.insert(k.into(), json!(c));
                }
                None => bad(&mut v, why),
            }
        }
    }
    if batch.lines {
        if v.values
            .get("qty")
            .and_then(Value::as_f64)
            .is_none_or(|q| q <= 0.0)
        {
            bad(&mut v, "bad.row_qty");
        }
        return v;
    }
    if !text("ship").is_empty() {
        let name = bare(text("ship"));
        v.ship = shelf.ships.iter().find(|x| x.1 == name).map(|x| x.0);
        if v.ship.is_none() {
            bad(&mut v, "bad.row_ship");
        }
        v.values.insert("ship".into(), json!(text("ship")));
    } else if v.ship.is_none() && (v.values.contains_key("qty") || v.values.contains_key("place")) {
        bad(&mut v, "bad.row_no_ship");
    }
    if let Some(p) = known {
        // On a ship the limits of the ship go before those of the part.
        let there = v.ship.and_then(|s| shelf.on_ship.get(&(p.id, s)));
        let all = over(
            limits(&v.values),
            over(there.copied().unwrap_or_default(), p.limits),
        );
        if let [Some(min), Some(max)] = all
            && min > max
        {
            bad(&mut v, "bad.row_min_max");
        }
    }
    v
}

pub fn check(env: &Env, c: &Connection, batch: &Batch) -> Rpc {
    let mut shelf = Shelf::of(env, c, batch)?;
    let (mut n, mut rows, mut seen) = ([0usize; 3], vec![], HashSet::new());
    let mut made = 0;
    for (no, row) in &batch.rows {
        let v = judge(env, &shelf, batch, row);
        let text = |k: &str| v.values.get(k).and_then(Value::as_str).unwrap_or_default();
        // The same part twice in one file is made once and then known.
        let twice = v.why.is_none()
            && !batch.lines
            && !seen.insert(key(text("name"), text("number"), text("maker")));
        if v.why.is_none() && !batch.lines {
            // Not saved yet: it is held against later rows under a number no part has.
            made -= 1;
            shelf.keep(&v, v.part.unwrap_or(made));
        }
        let at = if v.why.is_some() {
            2
        } else {
            usize::from(v.part.is_some() || twice)
        };
        n[at] += 1;
        let values = if v.why.is_some() { row } else { &v.values };
        let status = ["new", "known", "bad"][at];
        rows.push((
            at != 2,
            json!({ "row": no, "status": status, "why": v.why, "values": values }),
        ));
    }
    rows.sort_by_key(|r| r.0);
    Ok(
        json!({ "new": n[0], "known": n[1], "bad": n[2], "rows": rows.into_iter().take(CHECKED).map(|r| r.1).collect::<Vec<_>>() }),
    )
}

const FIELDS: [&str; 17] = [
    "name",
    "number",
    "number_kind",
    "spec",
    "maker",
    "gear",
    "model",
    "serial",
    "unit",
    "class",
    "memo",
    "min",
    "max",
    "lead_days",
    "weight",
    "hazard",
    "hidden",
];

/// Takes every row that is not bad, all in the one transaction it is called in.
pub fn take(env: &Env, c: &Connection, batch: &Batch) -> Rpc {
    let mut shelf = Shelf::of(env, c, batch)?;
    let (mut added, mut changed, mut bad, mut lines) = (0, 0, 0, vec![]);
    let today = crate::outside::today().to_string();
    for (_, row) in &batch.rows {
        let v = judge(env, &shelf, batch, row);
        if v.why.is_some() {
            bad += 1;
            continue;
        }
        if batch.lines {
            lines.push(item(env, c, &v, lines.len() + 1)?);
            continue;
        }
        let old = v
            .part
            .map(|id| books::run(env, c, "part.get", &json!({ "id": id, "ship": null })))
            .transpose()?;
        let mut fields = Map::new();
        // A known part keeps its own min and max: other ones in a row with a ship are that ship's.
        let own = |k: &str| {
            old.as_ref()
                .filter(|_| v.ship.is_some() && matches!(k, "min" | "max"))
                .map(|o| o[k].clone())
        };
        let differs = |k: &str, x: &Value| own(k).is_some_and(|o| o.as_f64() != x.as_f64());
        let on_ship: Map<String, Value> = v
            .values
            .iter()
            .filter(|(k, x)| matches!(k.as_str(), "qty" | "place") || differs(k, x))
            .map(|(k, x)| (k.clone(), x.clone()))
            .collect();
        for k in FIELDS {
            if let Some(kept) = own(k) {
                fields.insert(k.into(), kept);
                continue;
            }
            if let Some(value) = v.values.get(k).or_else(|| old.as_ref()?.get(k)) {
                fields.insert(k.into(), value.clone());
            }
        }
        let (id, ver) = old.as_ref().map_or((Value::Null, Value::Null), |o| {
            (o["id"].clone(), o["ver"].clone())
        });
        let saved = books::run(
            env,
            c,
            "part.save",
            &json!({ "id": id, "ver": ver, "fields": fields, "same_ok": true }),
        )?;
        let part = saved["id"].as_i64().ok_or_else(|| user("error.failed"))?;
        if old.is_some() {
            changed += 1
        } else {
            added += 1
        }
        shelf.keep(&v, part);
        if let Some(ship) = v.ship {
            shelve(env, c, part, ship, &on_ship, &today)?;
        }
    }
    Ok(if batch.lines {
        json!({ "lines": lines })
    } else {
        json!({ "added": added, "changed": changed, "bad": bad })
    })
}

/// The quantity on board and where it lies.
fn shelve(
    env: &Env,
    c: &Connection,
    part: i64,
    ship: i64,
    values: &Map<String, Value>,
    today: &str,
) -> Out<()> {
    let stock = |full: &Value| {
        full["stock"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|x| x["ship"]["id"] == ship)
            .cloned()
            .unwrap_or_default()
    };
    let mut now = stock(&books::run(
        env,
        c,
        "part.get",
        &json!({ "id": part, "ship": ship }),
    )?);
    if let Some(qty) = values.get("qty") {
        let seen = if now["qty"].is_null() {
            json!(0)
        } else {
            now["qty"].clone()
        };
        let full = books::run(
            env,
            c,
            "stock.count",
            &json!({ "part_id": part, "ship_id": ship, "qty": qty, "seen": seen, "date": today, "reason": "" }),
        )?;
        now = stock(&full);
    }
    let mut place_id = now["place_id"].clone();
    if let Some(place) = values.get("place").and_then(Value::as_str) {
        let frame = books::run(env, c, "frame", &json!({ "ship": null }))?;
        let of_ship = frame["ships"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|x| x["id"] == ship)
            .cloned()
            .unwrap_or_default();
        let had = of_ship["places"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|p| p["name"].as_str().is_some_and(|n| bare(n) == bare(place)))
            .map(|p| p["id"].clone());
        place_id = match had {
            Some(id) => id,
            None => books::run(
                env,
                c,
                "places.save",
                &json!({ "id": null, "ship_id": ship, "name": place }),
            )?["id"]
                .clone(),
        };
    }
    if ["place", "min", "max"]
        .iter()
        .any(|k| values.contains_key(*k))
    {
        let own = |k: &str| values.get(k).unwrap_or(&now[k]).clone();
        let args = json!({ "part_id": part, "ship_id": ship, "ver": now["ver"], "min": own("min"), "max": own("max"), "place_id": place_id, "memo": now["memo"].as_str().unwrap_or_default() });
        books::run(env, c, "stock.set", &args)?;
    }
    Ok(())
}

/// A line of a document. What the file leaves empty comes from the part it is.
fn item(env: &Env, c: &Connection, v: &Verdict, no: usize) -> Out<Value> {
    let part = v
        .part
        .map(|id| books::run(env, c, "part.get", &json!({ "id": id, "ship": null })))
        .transpose()?
        .unwrap_or_default();
    let mut out =
        json!({ "id": null, "no": no, "part_id": v.part, "hazard": part["hazard"] == true });
    for k in ITEM {
        let given = v.values.get(*k).cloned().unwrap_or_default();
        out[*k] = if !given.is_null() {
            given
        } else if part[*k].is_null() || *k == "memo" {
            json!(if *k == "number_kind" { "own" } else { "" })
        } else {
            part[*k].clone()
        };
    }
    Ok(out)
}

pub fn call(app: &App, method: &str, args: &Value) -> Rpc {
    let env = app.env();
    match method {
        "import.read" => read(app, args),
        "import.check" => check(&env, &app.db()?, &Batch::kept(&env, args)?),
        "import.run" => {
            let batch = Batch::kept(&env, args)?;
            app.write(|c| take(&env, c, &batch))
        }
        _ => Err(not_found(method)),
    }
}
