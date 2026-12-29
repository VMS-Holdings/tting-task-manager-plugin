//! Reads a table of records: pasted from a spreadsheet or a CSV file. No model is asked.
use crate::day::{self, DAY};
use crate::form::{self, Bad, bad, bad_with};
use crate::words;
use base64::Engine;
use chrono::NaiveDate;
use serde_json::{Value, json};

pub const LETTERS: usize = 10_000;
const LINES: usize = 2000;
const BYTES: usize = 2 * 1024 * 1024;

/// Which column holds what.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Columns {
    pub name: usize,
    pub day: usize,
    pub came: Option<usize>,
    pub went: Option<usize>,
    pub rest: Option<usize>,
    pub note: Option<usize>,
}

const NAME: &[&str] = &[
    "이름", "성명", "직원", "직원명", "직원이름", "사원", "사원명", "사원이름", "근무자", "name", "fullname", "employee", "employeename", "staff", "氏名", "名前", "社員", "社員名", "従業員", "従業員名", "姓名", "员工", "员工姓名", "nombre", "empleado",
    "nom", "employé", "salarié", "nome", "funcionário", "colaborador",
];
const DATE: &[&str] = &["날짜", "일자", "근무일", "근무일자", "근무날짜", "date", "day", "workdate", "日付", "日", "年月日", "勤務日", "日期", "fecha", "día", "jour", "data", "dia"];
const CAME: &[&str] = &[
    "출근", "출근시각", "출근시간", "in", "clockin", "timein", "checkin", "start", "starttime", "arrival", "出勤", "出勤時刻", "出勤時間", "出社", "始業", "上班", "上班时间", "签到", "entrada", "horadeentrada", "arrivée", "entrée",
];
const WENT: &[&str] = &[
    "퇴근", "퇴근시각", "퇴근시간", "out", "clockout", "timeout", "checkout", "end", "endtime", "departure", "退勤", "退勤時刻", "退勤時間", "退社", "終業", "下班", "下班时间", "签退", "salida", "horadesalida", "départ", "sortie", "saída", "horadesaída",
];
const REST: &[&str] = &["휴게", "휴게분", "휴게시간", "break", "breakminutes", "rest", "休憩", "休憩時間", "休息", "休息时间", "descanso", "pausa", "pause", "intervalo"];
const NOTE: &[&str] = &["메모", "비고", "note", "notes", "memo", "remark", "remarks", "comment", "備考", "メモ", "备注", "nota", "notas", "observaciones", "observações", "remarque"];

/// `own`: what this plugin calls the six columns in the app's language.
fn header(cells: &[String], own: &[String; 6]) -> Option<Columns> {
    let plain = |s: &str| s.split(['(', '（', '[']).next().unwrap_or_default().to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let cells: Vec<String> = cells.iter().map(|c| plain(c)).collect();
    let find = |i: usize, known: &[&str]| cells.iter().position(|c| !c.is_empty() && (known.contains(&c.as_str()) || *c == plain(&own[i])));
    let x = Columns { name: find(0, NAME)?, day: find(1, DATE)?, came: find(2, CAME), went: find(3, WENT), rest: find(4, REST), note: find(5, NOTE) };
    (x.came.is_some() || x.went.is_some()).then_some(x)
}

/// Rows of cells. Commas and line ends inside quotes are text.
pub fn split(text: &str, by: char) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell, mut quoted) = (vec![], vec![], String::new(), false);
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if cell.trim().is_empty() => {
                cell.clear();
                quoted = true;
            }
            _ if quoted => cell.push(c),
            _ if c == by => row.push(std::mem::take(&mut cell).trim().to_string()),
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' | '\r' => {
                row.push(std::mem::take(&mut cell).trim().to_string());
                rows.push(std::mem::take(&mut row));
            }
            _ => cell.push(c),
        }
    }
    row.push(cell.trim().to_string());
    rows.push(row);
    rows.retain(|r: &Vec<String>| r.iter().any(|c| !c.is_empty()));
    rows
}

pub enum Found {
    /// Rows for the table to check.
    Rows(Vec<Value>),
    /// A CSV whose columns a person has to tell.
    Columns(Vec<Vec<String>>),
}

pub struct Reader<'a> {
    pub base: NaiveDate,
    pub lang: &'a str,
    pub own: [String; 6],
}

impl Reader<'_> {
    /// None: not a table.
    pub fn table(&self, text: &str) -> Option<Result<Vec<Value>, Bad>> {
        let first = text.lines().find(|l| !l.trim().is_empty())?;
        let by = ['\t', ',', ';'].into_iter().find(|by| split(first, *by).first().is_some_and(|r| header(r, &self.own).is_some()))?;
        let rows = split(text, by);
        let columns = header(rows.first()?, &self.own)?;
        Some(limit(rows.len() - 1, "text").map(|()| self.rows(&rows[1..], &columns)))
    }

    /// `map`: the columns a person chose.
    pub fn csv(&self, text: &str, map: &Value) -> Result<Found, Bad> {
        if map.is_null() {
            if let Some(found) = self.table(text) {
                return found.map(Found::Rows).map_err(|b| b.into_iter().map(|(_, v)| ("file".into(), v)).collect());
            }
        }
        let widest = |by: &char| split(text, *by).iter().take(5).map(Vec::len).min().unwrap_or(0);
        // Of equals the last one is taken: the comma.
        let by = ['\t', ';', ','].into_iter().max_by_key(widest).unwrap_or(',');
        let rows = split(text, by);
        if rows.is_empty() {
            return Err(bad("file", "bad.file_empty"));
        }
        if map.is_null() {
            limit(rows.len() - 1, "file")?;
            return Ok(Found::Columns(rows));
        }
        let at = |k: &str| map[k].as_u64().map(|n| n as usize);
        let columns = at("name").zip(at("day")).map(|(name, day)| Columns { name, day, came: at("came"), went: at("went"), rest: at("rest"), note: at("note") });
        let columns = columns.filter(|x| x.came.is_some() || x.went.is_some()).ok_or_else(|| bad("file", "bad.columns"))?;
        let rows = &rows[usize::from(map["first"] != true)..];
        limit(rows.len(), "file")?;
        Ok(Found::Rows(self.rows(rows, &columns)))
    }

    fn rows(&self, rows: &[Vec<String>], x: &Columns) -> Vec<Value> {
        rows.iter().filter_map(|r| self.row(r, x)).collect()
    }

    /// What cannot be read stays as it was written, for the person to correct. A line with a name and a day but no time says nothing.
    fn row(&self, r: &[String], x: &Columns) -> Option<Value> {
        let at = |i: Option<usize>| i.and_then(|i| r.get(i)).map(String::as_str).filter(|s| !["", "-", "–", "—"].contains(s));
        let (who, written) = (at(Some(x.name)).unwrap_or_default(), at(Some(x.day)).unwrap_or_default());
        let on = words::date(written, self.base, self.lang);
        let (came, went) = (at(x.came), at(x.went));
        if !who.is_empty() && on.is_some() && came.or(went).is_none() {
            return None;
        }
        let read = |s: &str, late: bool| {
            // Some programs write the day in front of the time.
            let (shift, time) = match words::date_and_rest(s, self.base, self.lang) {
                Some((d, rest)) if !rest.trim_matches([' ', 'T', ',']).is_empty() => (on.map_or(0, |on| day::days(on, d)), rest.trim_matches([' ', 'T', ','])),
                _ => (0, s),
            };
            let t = words::time(time)? + shift * DAY;
            (0..if late { 2 * DAY } else { DAY }).contains(&t).then_some(t)
        };
        let (from, to) = (came.map(|s| read(s, false).ok_or(s)), went.map(|s| read(s, true).ok_or(s)));
        let rest = at(x.rest).map(|s| words::length(s).filter(|n| *n >= 0).ok_or(s));
        let unread = on.is_none() || [&from, &to, &rest].into_iter().any(|t| matches!(t, Some(Err(_))));
        let time = |t: &Option<Result<i64, &str>>| t.map(|t| t.map_or_else(String::from, day::write_time));
        Some(json!({
            "kind": "record", "who": form::clip(&form::line(who), 40), "day": on.map_or_else(|| written.to_string(), day::write), "came": time(&from), "went": time(&to),
            "next": matches!(to, Some(Ok(t)) if t >= DAY).then_some(true), "rest": rest.map(|n| n.map_or_else(|s| json!(s), |n| json!(n))), "note": form::clip(at(x.note).unwrap_or_default(), crate::record::NOTE),
            "quote": unread.then(|| form::clip(&r.join(" | "), 200)),
        }))
    }
}

fn limit(n: usize, field: &str) -> Result<(), Bad> {
    if n > LINES { Err(bad_with(field, "bad.rows_long", json!({ "n": n - LINES }))) } else { Ok(()) }
}

/// A text within what is read at once.
pub fn check_text(text: &str, field: &str) -> Result<(), Bad> {
    let n = text.chars().count();
    if text.trim().is_empty() {
        return Err(bad(field, if field == "file" { "bad.file_empty" } else { "bad.text_empty" }));
    }
    if n > LETTERS { Err(bad_with(field, "bad.text_long", json!({ "n": n - LETTERS }))) } else { Ok(()) }
}

/// UTF-8, UTF-16 with its mark, else what older programs of the language still write.
pub fn decode(bytes: &[u8], lang: &str) -> String {
    if let Some((enc, _)) = encoding_rs::Encoding::for_bom(bytes) {
        return enc.decode(bytes).0.into_owned();
    }
    let old = match lang {
        "ko" => encoding_rs::EUC_KR,
        "ja" => encoding_rs::SHIFT_JIS,
        "zh-Hans" => encoding_rs::GB18030,
        _ => encoding_rs::WINDOWS_1252,
    };
    std::str::from_utf8(bytes).map_or_else(|_| old.decode(bytes).0.into_owned(), String::from)
}

/// The text of a chosen file, and whether it is a CSV.
pub fn file(args: &Value, lang: &str) -> Result<(String, bool), Bad> {
    let name = args["name"].as_str().unwrap_or_default().to_lowercase();
    let csv = name.ends_with(".csv");
    if !csv && !name.ends_with(".txt") {
        return Err(bad("file", "bad.file_kind"));
    }
    let data = args["data"].as_str().unwrap_or_default().trim();
    let size = (data.len() / 4 * 3).saturating_sub(data.bytes().rev().take_while(|b| *b == b'=').count());
    if size > BYTES {
        return Err(bad_with("file", "bad.file_big", json!({ "n": (size - BYTES).div_ceil(1024) })));
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(|_| bad("file", "bad.file_kind"))?;
    let text = decode(&bytes, lang);
    if text.trim().is_empty() {
        return Err(bad("file", "bad.file_empty"));
    }
    Ok((text, csv))
}
