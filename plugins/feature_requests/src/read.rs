//! What a person puts in: the pieces a long text is read in, and the rows of a CSV file.
use crate::calc::{clip, money, squeeze};
use crate::requests::{KINDS, PERSON};
use crate::text::Texts;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::ops::Range;

pub const PASTE: usize = 20_000;
pub const PIECE: usize = 6_000;
pub const ROWS: usize = 300;
const PIECE_ROWS: usize = 15;
const CELL: usize = 2_000;
/// 2 MB in the file; a text of another encoding grows once it is UTF-8.
const FILE: usize = 6 << 20;

/// Cuts at the last empty line that fits, else at the last line break, else at the limit.
pub fn pieces(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut rest = text.trim();
    loop {
        let Some((limit, _)) = rest.char_indices().nth(PIECE) else {
            if !rest.is_empty() {
                out.push(rest.to_string());
            }
            return out;
        };
        let head = &rest[..limit];
        let empty_line = head.match_indices('\n').rfind(|(i, _)| head[i + 1..].split_once('\n').is_some_and(|(line, _)| line.trim().is_empty()));
        let cut = empty_line.or_else(|| head.match_indices('\n').next_back()).map(|x| x.0).filter(|i| *i > 0).unwrap_or(limit);
        out.push(rest[..cut].trim().to_string());
        rest = rest[cut..].trim();
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CsvRow {
    /// The line of data it is, from 1.
    pub n: i64,
    pub body: String,
    pub person: String,
    pub company: String,
    pub kind: String,
    pub revenue: Option<i64>,
}

impl CsvRow {
    pub fn key(&self) -> (String, String, String) {
        (squeeze(&self.body), squeeze(&self.person), squeeze(&self.company))
    }
}

/// 15 rows or 6,000 letters, whichever comes first.
pub fn row_pieces(rows: &[CsvRow]) -> Vec<Range<usize>> {
    let mut out = vec![];
    let (mut from, mut size) = (0, 0);
    for (i, r) in rows.iter().enumerate() {
        let n = r.body.chars().count();
        if i > from && (i - from == PIECE_ROWS || size + n > PIECE) {
            out.push(from..i);
            (from, size) = (i, 0);
        }
        size += n;
    }
    if from < rows.len() {
        out.push(from..rows.len());
    }
    out
}

fn cells(text: &str, sep: char) -> Vec<Vec<String>> {
    let mut rows = vec![];
    let (mut row, mut cell, mut quoted) = (vec![], String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            '"' if quoted => quoted = false,
            '"' if cell.trim().is_empty() => {
                cell.clear();
                quoted = true;
            }
            _ if quoted => cell.push(c),
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' | '\r' => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            _ if c == sep => row.push(std::mem::take(&mut cell)),
            _ => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows.retain(|r| r.iter().any(|c| !c.trim().is_empty()));
    rows
}

/// The mark that parts the first line most, outside quotes.
fn separator(text: &str) -> char {
    let count = |sep: char| {
        let (mut quoted, mut n) = (false, 0);
        for c in text.trim_start().chars() {
            match c {
                '"' => quoted = !quoted,
                '\n' if !quoted => break,
                _ if c == sep && !quoted => n += 1,
                _ => {}
            }
        }
        n
    };
    [',', '\t', ';'].into_iter().rev().max_by_key(|s| count(*s)).unwrap_or(',')
}

/// In the order they are looked for: `고객사` is a company before it is a `고객`.
const NAMES: [(&str, &[&str]); 5] = [
    ("revenue", &["월 매출", "매출", "mrr", "revenue", "arr", "売上", "收入", "营收", "ingresos", "revenu", "chiffre", "receita", "faturamento"]),
    ("company", &["회사", "고객사", "업체", "기업", "company", "organization", "organisation", "account", "会社", "企業", "公司", "企业", "empresa", "société", "entreprise"]),
    ("body", &["본문", "내용", "문의", "의견", "메시지", "피드백", "body", "text", "message", "content", "comment", "feedback", "review", "本文", "内容", "メッセージ", "コメント", "正文", "反馈", "mensaje", "contenido", "comentario", "texto", "contenu", "commentaire", "texte", "mensagem", "conteúdo", "comentário"]),
    ("kind", &["종류", "채널", "유형", "kind", "type", "channel", "source", "種類", "チャネル", "类型", "渠道", "tipo", "canal"]),
    ("person", &["이름", "고객", "작성자", "사람", "성함", "담당", "person", "contact", "name", "customer", "user", "author", "from", "名前", "氏名", "担当", "顧客", "姓名", "客户", "用户", "联系人", "nombre", "cliente", "usuario", "nom", "client", "auteur", "nome", "usuário", "contato"]),
];

/// A short name such as `arr` counts only as a word of its own, or `carrier` would be revenue.
fn holds(head: &str, name: &str) -> bool {
    if name.is_ascii() && name.len() < 4 {
        head.split(|c: char| !c.is_alphanumeric()).any(|w| w == name)
    } else {
        head.contains(name)
    }
}

fn guess(heads: &[String], rows: &[Vec<String>]) -> Value {
    let heads: Vec<String> = heads.iter().map(|h| squeeze(h).to_lowercase()).collect();
    let mut taken: Vec<usize> = vec![];
    let mut map = json!({});
    for whole in [true, false] {
        for (k, names) in NAMES {
            if !map[k].is_null() {
                continue;
            }
            let hit = names.iter().find_map(|n| heads.iter().enumerate().position(|(i, h)| !taken.contains(&i) && if whole { h == n } else { holds(h, n) }));
            if let Some(i) = hit {
                taken.push(i);
                map[k] = json!(i);
            }
        }
    }
    if map["body"].is_null() {
        let long = |i: usize| rows.iter().filter_map(|r| r.get(i)).map(|c| c.chars().count()).sum::<usize>();
        map["body"] = json!((0..heads.len()).filter(|i| !taken.contains(i)).max_by_key(|i| long(*i)));
    }
    map
}

pub struct Csv {
    pub heads: Vec<String>,
    pub rows: Vec<Vec<String>>,
    /// More rows than are read.
    pub over: bool,
}

impl Csv {
    pub fn read(text: &str) -> Result<Self, &'static str> {
        if text.len() > FILE {
            return Err("error.file_big");
        }
        let text = text.trim_start_matches('\u{feff}');
        let mut rows = cells(text, separator(text));
        if rows.len() < 2 {
            return Err("error.file_empty");
        }
        let heads = rows.remove(0).iter().map(|h| squeeze(h)).collect();
        let over = rows.len() > ROWS;
        rows.truncate(ROWS);
        Ok(Csv { heads, rows, over })
    }

    pub fn guess(&self) -> Value {
        guess(&self.heads, &self.rows)
    }

    /// The rows with a body, how many had none, and how many amounts could not be read.
    pub fn picked(&self, map: &Value, kind: &str, texts: &Texts) -> (Vec<CsvRow>, usize, usize) {
        let (mut out, mut blank, mut bad) = (vec![], 0, 0);
        for (i, r) in self.rows.iter().enumerate() {
            let cell = |k: &str| map[k].as_u64().and_then(|n| r.get(n as usize)).map(|c| c.trim()).unwrap_or_default();
            if cell("body").is_empty() {
                blank += 1;
                continue;
            }
            let revenue = money(cell("revenue"));
            if revenue.is_none() && !cell("revenue").is_empty() {
                bad += 1;
            }
            let kind = if map["kind"].is_null() { kind.to_string() } else { texts.word("kind", &KINDS, cell("kind")).unwrap_or_else(|| "other".into()) };
            out.push(CsvRow { n: i as i64 + 1, body: clip(cell("body"), CELL), person: clip(&squeeze(cell("person")), PERSON), company: clip(&squeeze(cell("company")), 80), kind, revenue });
        }
        (out, blank, bad)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts() -> Texts {
        Texts::load(std::path::Path::new(env!("CARGO_MANIFEST_DIR")))
    }

    #[test]
    fn cuts_long_texts_where_people_pause() {
        let part = "가".repeat(3500);
        assert_eq!(pieces(&format!("{part}\n짧은 줄\n \n{part}")), [format!("{part}\n짧은 줄"), part.clone()]);
        assert_eq!(pieces(&format!("{part}\n{part}")), [part.clone(), part.clone()]);
        assert_eq!(pieces(&"나".repeat(PIECE + 1)).iter().map(|p| p.chars().count()).collect::<Vec<_>>(), [PIECE, 1]);
        assert_eq!(pieces(" \n "), Vec::<String>::new());
    }

    #[test]
    fn reads_csv_of_any_mark_with_quotes() {
        for sep in [",", "\t", ";"] {
            let text = format!("\u{feff}고객{sep}회사{sep}문의 내용{sep}월 매출{sep}채널\r\n유나{sep}고래물류{sep}\"엑셀{sep} \"\"표\"\"로\n받고 싶어요\"{sep}\"₩1,200,000\"{sep}메일\r\n이안{sep}{sep}{sep}{sep}\r\n태오{sep}종이배건설{sep}사진 첨부{sep}많음{sep}트위터\r\n");
            let csv = Csv::read(&text).unwrap();
            assert_eq!(csv.guess(), json!({ "person": 0, "company": 1, "body": 2, "revenue": 3, "kind": 4 }));
            let (rows, blank, bad) = csv.picked(&csv.guess(), "chat", &texts());
            assert_eq!((rows.len(), blank, bad, csv.over), (2, 1, 1, false));
            assert_eq!(rows[0], CsvRow { n: 1, body: format!("엑셀{sep} \"표\"로\n받고 싶어요"), person: "유나".into(), company: "고래물류".into(), kind: "mail".into(), revenue: Some(120_000_000) });
            assert_eq!((rows[1].n, rows[1].kind.as_str()), (3, "other"));
        }
    }

    #[test]
    fn guesses_columns_and_stops_at_300_rows() {
        let csv = Csv::read("고객사,고객,메모\n가,나,이 앱에서 표를 내려받고 싶어요").unwrap();
        assert_eq!(csv.guess(), json!({ "company": 0, "person": 1, "body": 2 }));
        let csv = Csv::read("Carrier,Contact,Message\nA,B,Please add dark mode").unwrap();
        assert_eq!(csv.guess(), json!({ "person": 1, "body": 2 }));
        let long = Csv::read(&format!("text\n{}", "하나\n".repeat(301))).unwrap();
        assert_eq!((long.rows.len(), long.over), (300, true));
        assert_eq!(long.picked(&long.guess(), "review", &texts()).0[0].kind, "review");
        assert!(Csv::read("text\n").is_err());
    }

    #[test]
    fn groups_rows() {
        let row = |n: usize| CsvRow { n: 1, body: "가".repeat(n), person: String::new(), company: String::new(), kind: String::new(), revenue: None };
        assert_eq!(row_pieces(&vec![row(1); 31]), [0..15, 15..30, 30..31]);
        assert_eq!(row_pieces(&vec![row(2000); 4]), [0..3, 3..4]);
    }
}
