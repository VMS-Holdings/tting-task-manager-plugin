//! A maintenance sheet with columns: opens a csv or xlsx file and guesses which column is which.
use crate::reader::rules::{has, plain};
use crate::rpc::{Out, user};
use calamine::{Data, Reader, open_workbook_auto_from_rs};
use encoding_rs::{BIG5, EUC_KR, Encoding, GB18030, SHIFT_JIS, UTF_8, WINDOWS_1252};
use serde_json::{Map, Value, json};
use std::io::Cursor;

pub struct Table {
    pub heads: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

/// What a file holds: columns, or plain text.
pub enum Sheet {
    Table(Table),
    Text(String),
}

/// The columns a sheet can have, the ones named most narrowly first: `작업 주기` is a cycle, not a job.
pub const FIELDS: [(&str, &[&str]); 8] = [
    ("interval", &["interval", "frequency", "cycle", "period", "periodicity", "every", "주기", "간격", "周期", "週期", "間隔", "间隔", "頻度", "频率", "intervalo", "frecuencia", "periodicidad", "ciclo", "frequencia", "periodicidade", "intervalle", "frequence", "periodicite"]),
    ("last_on", &["last", "previous", "last done", "지난", "최근", "마지막", "前回", "最終", "上次", "最近", "ultima", "ultimo", "dernier", "derniere"]),
    ("minutes", &["duration", "hours", "hrs", "minutes", "time", "man-hours", "시간", "소요", "공수", "所要", "時間", "工时", "耗时", "时间", "duracion", "tiempo", "horas", "duree", "temps", "heures", "duracao", "tempo"]),
    ("rank", &["rank", "responsible", "responsibility", "assigned", "in charge", "pic", "직급", "담당", "책임", "担当", "職位", "职务", "职级", "负责", "责任", "responsable", "cargo", "rango", "responsavel", "grade", "fonction"]),
    ("code", &["code", "no", "number", "id", "ref", "번호", "코드", "番号", "コード", "编号", "代码", "codigo", "numero", "n°", "nº"]),
    ("description", &["description", "remarks", "remark", "notes", "details", "procedure", "instructions", "설명", "비고", "절차", "備考", "説明", "备注", "说明", "descripcion", "observaciones", "notas", "descricao", "observacoes", "remarques", "consignes"]),
    ("path", &["component", "components", "equipment", "machinery", "machine", "part", "system", "부품", "장비", "기기", "설비", "機器", "部品", "装置", "設備", "部件", "设备", "componente", "equipo", "pieza", "maquina", "equipamento", "peca", "composant", "equipement", "piece", "appareil"]),
    ("job", &["job", "task", "work", "maintenance", "activity", "작업", "정비", "점검", "업무", "내용", "항목", "作業", "整備", "点検", "内容", "工作", "任务", "维修", "保养", "项目", "trabajo", "tarea", "mantenimiento", "trabalho", "tarefa", "manutencao", "travail", "tache", "entretien"]),
];

fn hits(heads: &[String]) -> usize {
    heads.iter().filter(|h| FIELDS.iter().any(|(_, words)| has(&plain(h), words))).count()
}

/// Column numbers by the names of the columns, `null` where nothing fits.
pub fn guess(heads: &[String]) -> Map<String, Value> {
    let mut map: Map<String, Value> = FIELDS.iter().map(|(k, _)| (k.to_string(), Value::Null)).collect();
    let mut open: Vec<usize> = (0..heads.len()).collect();
    for (field, words) in FIELDS {
        if let Some(at) = open.iter().position(|i| has(&plain(&heads[*i]), words)) {
            map[field] = json!(open.remove(at));
        }
    }
    if map["job"].is_null() {
        map["job"] = map["description"].take();
    }
    map
}

/// The first row that names columns becomes the heads. Without one the first row does, so a person can still say what is what.
fn with_heads(mut rows: Vec<Vec<String>>) -> Table {
    rows.retain(|r| r.iter().any(|c| !c.is_empty()));
    let at = (0..rows.len().min(10)).find(|i| hits(&rows[*i]) >= 2).unwrap_or(0);
    let mut rows = rows.split_off(at.min(rows.len()));
    let heads = if rows.is_empty() { vec![] } else { rows.remove(0) };
    Table { heads, rows }
}

fn separated(text: &str, by: u8) -> Table {
    let mut read = csv::ReaderBuilder::new().has_headers(false).flexible(true).delimiter(by).from_reader(text.as_bytes());
    with_heads(read.records().flatten().map(|r| r.iter().map(|c| c.trim().to_string()).collect()).collect())
}

/// Cells copied out of a spreadsheet keep their tabs.
pub fn pasted(text: &str) -> Option<Table> {
    let tabs = text.lines().filter(|l| l.matches('\t').count() >= 2).count();
    let table = (tabs >= 2).then(|| separated(text, b'\t'))?;
    (hits(&table.heads) >= 2).then_some(table)
}

/// Text in the encoding whose words make the most sense as names of columns. The language of the app settles a tie.
fn decode(data: &[u8], lang: &str) -> String {
    if let Some((encoding, _)) = Encoding::for_bom(data) {
        return encoding.decode(data).0.into_owned();
    }
    if let Some(text) = UTF_8.decode_without_bom_handling_and_without_replacement(data) {
        return text.into_owned();
    }
    let mut order = [EUC_KR, SHIFT_JIS, GB18030, BIG5, WINDOWS_1252];
    let own = match lang {
        "ko" => EUC_KR,
        "ja" => SHIFT_JIS,
        "zh-Hans" => GB18030,
        _ => WINDOWS_1252,
    };
    order.sort_by_key(|e| *e != own);
    let words = |text: &str| {
        let t = plain(text.lines().next().unwrap_or_default());
        FIELDS.iter().filter(|(_, words)| has(&t, words)).count()
    };
    let read = order.iter().filter_map(|e| e.decode_without_bom_handling_and_without_replacement(data));
    let best = read.rev().max_by_key(|text| words(text));
    best.map_or_else(|| String::from_utf8_lossy(data).into_owned(), |t| t.into_owned())
}

fn cell(c: &Data) -> String {
    match c {
        Data::DateTime(d) if d.is_datetime() => d.as_datetime().map(|d| d.date().to_string()).unwrap_or_default(),
        Data::DateTimeIso(s) => s.chars().take(10).collect(),
        Data::Error(_) => String::new(),
        c => c.to_string().trim().to_string(),
    }
}

fn workbook(data: Vec<u8>) -> Out<Table> {
    let mut book = open_workbook_auto_from_rs(Cursor::new(data)).map_err(|_| user("error.file"))?;
    let sheets = book.worksheets();
    let tables = sheets.iter().map(|(_, range)| with_heads(range.rows().map(|r| r.iter().map(cell).collect()).collect()));
    tables.max_by_key(|t| (hits(&t.heads).min(3), t.rows.len())).ok_or_else(|| user("error.nothing"))
}

pub fn open(name: &str, data: Vec<u8>, lang: &str) -> Out<Sheet> {
    let kind = name.rsplit('.').next().unwrap_or_default().to_lowercase();
    match kind.as_str() {
        "xlsx" | "xlsm" | "xls" | "xlsb" | "ods" => workbook(data).map(Sheet::Table),
        "csv" | "tsv" => {
            let text = decode(&data, lang);
            let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or_default();
            let by = [",", ";", "\t", "|"].into_iter().rev().max_by_key(|b| line.matches(b).count()).map_or(b',', |b| b.as_bytes()[0]);
            Ok(Sheet::Table(separated(&text, by)))
        }
        "txt" | "text" | "md" => Ok(Sheet::Text(decode(&data, lang))),
        "pdf" | "png" | "jpg" | "jpeg" | "heic" | "gif" | "webp" | "tif" | "tiff" | "bmp" => Err(user("error.file_read")),
        _ => Err(user("error.file")),
    }
}
