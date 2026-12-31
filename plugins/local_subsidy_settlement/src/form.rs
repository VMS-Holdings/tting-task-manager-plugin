//! The forms of one's own city: the shape of a table read from its file, and which of our data goes into each column.
use crate::store::{bad, clip, conflict, given, gone, int, list, name};
use crate::table::{self, Row, Sheet as Raw};
use crate::undo::{Keep, new_id};
use plugin_kit::Env;
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{self, Value, json};

const RAW: usize = 20;
const SHEETS: usize = 20;
const COLUMNS: usize = 100;
const TITLE: usize = 300;

pub const UNITS: [&str; 3] = ["spending", "category", "fund"];

/// The data that can go into a column, by what one row stands for.
pub fn maps(unit: &str) -> &'static [&'static str] {
    match unit {
        "spending" => &["no", "date", "category", "text", "party", "number", "pay", "fund", "total", "subsidy", "f1", "f2", "f3", "note"],
        "category" => &[
            "category", "budget.total", "budget.subsidy", "budget.f1", "budget.f2", "budget.f3", "spent.total", "spent.subsidy", "spent.f1", "spent.f2", "spent.f3",
            "left.total", "left.subsidy", "left.f1", "left.f2", "left.f3", "rate", "reason",
        ],
        "fund" => &["name", "grant", "ratio", "spent", "spent_ratio", "left", "interest", "back"],
        _ => &[],
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Head {
    pub t: String,
    pub cols: usize,
    pub rows: usize,
}

impl Head {
    pub fn json(&self) -> Value {
        json!({ "t": self.t, "cols": self.cols, "rows": self.rows })
    }
}

pub fn head_json(head: &[Vec<Head>]) -> Value {
    json!(head.iter().map(|r| r.iter().map(Head::json).collect::<Vec<_>>()).collect::<Vec<_>>())
}

#[derive(Debug, Clone)]
pub struct Sheet {
    pub name: String,
    pub titles: Vec<String>,
    pub head: Vec<Vec<Head>>,
    pub widths: Vec<f64>,
    /// Title and map.
    pub columns: Vec<(String, String)>,
    pub unit: String,
}

impl Sheet {
    pub fn json(&self) -> Value {
        let columns: Vec<Value> = self.columns.iter().map(|(t, m)| json!({ "title": t, "map": m })).collect();
        json!({ "name": self.name, "titles": self.titles, "head": head_json(&self.head), "widths": self.widths, "columns": columns, "unit": self.unit })
    }

    /// Checked, since a sheet comes from the screen or an assistant: spans that do not fit would spoil the file it becomes.
    pub fn from(v: &Value) -> Out<Sheet> {
        let unit = v["unit"].as_str().filter(|u| UNITS.contains(u)).ok_or_else(|| bad("unit"))?;
        let columns = list(v, "columns");
        if columns.is_empty() || columns.len() > COLUMNS {
            return Err(bad("columns"));
        }
        let map = |m: &str| maps(unit).iter().find(|x| **x == m).map_or(String::new(), |x| x.to_string());
        let columns: Vec<(String, String)> = columns.iter().map(|c| (clip(s(c, "title").trim(), TITLE), map(c["map"].as_str().unwrap_or_default()))).collect();
        let head: Vec<Vec<Head>> = list(v, "head")
            .iter()
            .take(10)
            .map(|r| {
                let span = |c: &Value, k: &str| c[k].as_u64().unwrap_or(1).clamp(1, COLUMNS as u64) as usize;
                r.as_array().map_or(vec![], |r| r.iter().take(COLUMNS).map(|c| Head { t: clip(&s(c, "t"), TITLE), cols: span(c, "cols"), rows: span(c, "rows") }).collect())
            })
            .collect();
        // One row of titles is always right.
        let head = if place(&head, columns.len()).is_some() { head } else { vec![columns.iter().map(|c| Head { t: c.0.clone(), cols: 1, rows: 1 }).collect()] };
        let mut widths: Vec<f64> = list(v, "widths").iter().map(|w| w.as_f64().unwrap_or(12.0).clamp(4.0, 80.0)).take(columns.len()).collect();
        widths.resize(columns.len(), 12.0);
        let titles = list(v, "titles").iter().take(20).filter_map(Value::as_str).map(|t| clip(t, TITLE)).collect();
        Ok(Sheet { name: clip(s(v, "name").trim(), 100), titles, head, widths, columns, unit: unit.into() })
    }
}

pub fn sheets(v: &Value) -> Out<Vec<Sheet>> {
    let all = list(v, "sheets");
    if all.is_empty() || all.len() > SHEETS { Err(bad("sheets")) } else { all.iter().map(Sheet::from).collect() }
}

/// Where each cell of a head stands: row, column and the cell. None when the cells do not fill it exactly.
pub fn place(head: &[Vec<Head>], width: usize) -> Option<Vec<(usize, usize, &Head)>> {
    let mut taken = vec![vec![false; width]; head.len()];
    let mut out = vec![];
    for (r, row) in head.iter().enumerate() {
        for h in row {
            let at = taken[r].iter().position(|t| !t)?;
            if at + h.cols > width || r + h.rows > head.len() || h.cols == 0 || h.rows == 0 {
                return None;
            }
            for line in &mut taken[r..r + h.rows] {
                for t in &mut line[at..at + h.cols] {
                    if std::mem::replace(t, true) {
                        return None;
                    }
                }
            }
            out.push((r, at, h));
        }
    }
    (!head.is_empty() && taken.iter().flatten().all(|t| *t)).then_some(out)
}

// ---------- what a column means ----------

fn has(t: &str, any: &[&str]) -> bool {
    any.iter().any(|x| t.contains(x))
}

fn fund_word(t: &str) -> &'static str {
    if has(t, &["자부담", "자기부담"]) {
        "f3"
    } else if has(t, &["시군구비", "시비", "군비", "구비"]) && !has(t, &["시도비"]) {
        "f2"
    } else if has(t, &["시도비", "도비"]) {
        "f1"
    } else if has(t, &["보조금"]) {
        "subsidy"
    } else {
        ""
    }
}

/// What a column of a form most likely holds, by its title.
pub fn meaning(unit: &str, title: &str) -> String {
    let t: String = title.to_lowercase().chars().filter(|c| c.is_alphanumeric() || *c == '%').collect();
    if t.is_empty() {
        return String::new();
    }
    let fund = fund_word(&t);
    let found = match unit {
        "spending" => match () {
            () if ["번호", "연번", "순번", "순서", "no"].contains(&t.as_str()) => "no",
            () if has(&t, &["번호"]) => "number",
            () if has(&t, &["일자", "지출일", "집행일", "사용일", "거래일", "날짜", "지급일"]) => "date",
            () if has(&t, &["방법", "결제", "지급수단"]) => "pay",
            () if has(&t, &["비목", "항목", "세목", "과목"]) => "category",
            () if t.ends_with("구분") || has(&t, &["재원"]) && fund.is_empty() => "fund",
            () if !fund.is_empty() => fund,
            () if has(&t, &["거래처", "지급처", "사용처", "업체", "상호", "수령인", "받는"]) => "party",
            () if has(&t, &["내역", "적요", "내용", "품명"]) => "text",
            () if has(&t, &["금액", "합계", "지출액", "집행액"]) || t == "계" => "total",
            () if has(&t, &["비고"]) => "note",
            () => "",
        },
        "category" => {
            let of = if has(&t, &["사유"]) {
                return "reason".into();
            } else if has(&t, &["집행률", "집행율"]) {
                return "rate".into();
            } else if has(&t, &["잔액", "잔여"]) {
                "left"
            } else if has(&t, &["집행", "지출", "사용"]) {
                "spent"
            } else if has(&t, &["예산", "교부", "계획"]) && !has(&t, &["비목", "항목"]) {
                "budget"
            } else {
                return if has(&t, &["비목", "항목", "세목", "과목"]) { "category".into() } else { String::new() };
            };
            return format!("{of}.{}", if fund.is_empty() { "total" } else { fund });
        }
        _ => match () {
            () if has(&t, &["재원", "구분"]) => "name",
            () if has(&t, &["집행비율", "집행률", "집행율"]) => "spent_ratio",
            () if has(&t, &["비율", "%"]) => "ratio",
            () if has(&t, &["이자"]) => "interest",
            () if has(&t, &["반납", "반환"]) => "back",
            () if has(&t, &["잔액"]) => "left",
            () if has(&t, &["집행", "지출"]) => "spent",
            () if has(&t, &["교부", "예산"]) => "grant",
            () => "",
        },
    };
    found.into()
}

/// Every map once: the first column that means it has it.
pub fn by_words(unit: &str, titles: &[String]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for t in titles {
        let m = meaning(unit, t);
        out.push(if out.contains(&m) { String::new() } else { m });
    }
    out
}

fn best_unit(titles: &[String]) -> &'static str {
    let n = |unit: &str| by_words(unit, titles).iter().filter(|m| !m.is_empty()).count();
    let means = |unit: &str, m: &str| titles.iter().any(|t| meaning(unit, t) == m);
    if means("spending", "date") || means("spending", "text") {
        "spending"
    } else if means("category", "category") && n("category") >= n("spending") {
        "category"
    } else if means("fund", "name") && n("fund") > 1 {
        "fund"
    } else {
        "spending"
    }
}

// ---------- the shape of a head ----------

fn cell(r: &Row, n: usize) -> &str {
    r.cells.get(n).map_or("", String::as_str)
}

fn words(r: &Row) -> usize {
    r.cells.iter().filter(|t| UNITS.iter().any(|u| !meaning(u, t).is_empty())).count()
}

fn wordy(r: &Row) -> bool {
    r.cells.iter().all(|t| !t.chars().any(|c| c.is_ascii_digit()))
}

/// The rows of the head: the one with the most words we know, and those it is merged with.
fn find_head(raw: &Raw) -> (usize, usize) {
    let rows = &raw.rows[..raw.rows.len().min(RAW)];
    let score = |n: usize| (words(&rows[n]), rows[n].cells.iter().filter(|c| !c.is_empty()).count());
    let best = (0..rows.len()).rev().max_by_key(|n| score(*n)).unwrap_or(0);
    let (mut from, mut to) = (best, best);
    for m in &raw.merged {
        let inside = |n: usize| (m[0]..=m[2]).contains(&rows[n].at);
        if m[2] > m[0] && inside(best) {
            from = (0..=best).find(|n| inside(*n)).unwrap_or(best).min(from);
            to = (best..rows.len()).rfind(|n| inside(*n)).unwrap_or(best).max(to);
        }
    }
    // Two rows without merged cells, as in pasted text: `예산액 | (empty) | …` over `보조금 | 자부담 | …`.
    if from == to {
        let gaps = |r: &Row| r.cells.windows(2).any(|w| !w[0].is_empty() && w[1].is_empty());
        let fits = |r: &Row| wordy(r) && r.cells.iter().filter(|t| !fund_word(t).is_empty() || matches!(t.as_str(), "계" | "합계" | "소계")).count() > 1;
        if rows.get(best + 1).is_some_and(|r| gaps(&rows[best]) && fits(r)) {
            to += 1;
        } else if best > 0 && fits(&rows[best]) && gaps(&rows[best - 1]) && words(&rows[best - 1]) > 1 {
            from -= 1;
        }
    }
    (from, to.min(from + 9))
}

fn width(rows: &[Row]) -> usize {
    rows.iter().map(|r| r.cells.len()).max().unwrap_or(0).clamp(1, COLUMNS)
}

/// The head with its merged cells, and for each column its words from top to bottom.
fn shape(rows: &[Row], merged: &[[usize; 4]]) -> (Vec<Vec<Head>>, Vec<String>) {
    let wide = width(rows);
    let mut owner: Vec<Vec<Option<(usize, usize)>>> = vec![vec![None; wide]; rows.len()];
    let row_of = |at: usize| rows.iter().position(|r| r.at == at);
    let mut spans = vec![];
    for m in merged {
        let inside: Vec<usize> = (m[0]..=m[2].min(m[0] + 1000)).filter_map(row_of).collect();
        if let (Some(a), Some(b)) = (inside.first(), inside.last())
            && m[1] < wide
        {
            spans.push((*a, m[1], *b, m[3].min(wide - 1)));
        }
    }
    if spans.is_empty() && rows.len() > 1 {
        for (r, row) in rows.iter().enumerate() {
            for n in 0..wide {
                let below = |k: usize| rows.get(r + 1).is_some_and(|x| !cell(x, k).is_empty());
                if cell(row, n).is_empty() {
                    continue;
                }
                let end = (n + 1..wide).take_while(|k| cell(row, *k).is_empty() && below(*k)).last().unwrap_or(n);
                let deep = (r + 1..rows.len()).take_while(|k| end == n && cell(&rows[*k], n).is_empty()).last().unwrap_or(r);
                if end > n || deep > r {
                    spans.push((r, n, deep, end));
                }
            }
        }
    }
    for (a, b, c, d) in spans {
        let free = (a..=c).all(|r| (b..=d).all(|n| owner[r][n].is_none()));
        for line in owner.iter_mut().take(c + 1).skip(a).filter(|_| free) {
            line[b..=d].fill(Some((a, b)));
        }
    }
    let mut head = vec![vec![]; rows.len()];
    let mut titles = vec![vec![]; wide];
    for r in 0..rows.len() {
        for n in 0..wide {
            let (a, b) = owner[r][n].unwrap_or((r, n));
            let t = clip(cell(&rows[a], b), TITLE);
            if (a, b) == (r, n) {
                let same = |o: &Option<(usize, usize)>| *o == Some((a, b));
                let cols = owner[r][n..].iter().take_while(|o| same(o)).count().max(1);
                let deep = owner[r..].iter().take_while(|x| same(&x[n])).count().max(1);
                head[r].push(Head { t: t.clone(), cols, rows: deep });
            }
            if !t.is_empty() && titles[n].last() != Some(&t) {
                titles[n].push(t);
            }
        }
    }
    (head, titles.into_iter().map(|t| t.join(" ")).collect())
}

pub struct Read {
    names: Vec<String>,
    raw: Vec<Vec<String>>,
    pub sheet: Sheet,
    header: (usize, usize),
}

impl Read {
    pub fn json(&self, by: &str, failed: bool) -> Value {
        json!({ "ok": true, "sheets": self.names, "raw": self.raw, "sheet": self.sheet.json(), "header": [self.header.0, self.header.1], "by": by, "failed": failed })
    }
}

/// Reads the shape of a form by its words alone.
pub fn read(env: &Env, a: &Value) -> Out<Read> {
    let (names, raw) = table::pick(table::open(&a["file"], &env.data)?, a["sheet"].as_str(), |s| words(&s.rows[..s.rows.len().min(RAW)].iter().max_by_key(|r| words(r)).cloned().unwrap_or(Row { at: 0, cells: vec![] })) > 1)?;
    let last = raw.rows.len().min(RAW) - 1;
    let asked = a["header"].as_array().and_then(|h| Some((h.first()?.as_u64()? as usize, h.get(1)?.as_u64()? as usize)));
    let header = asked.map_or_else(|| find_head(&raw), |(x, y)| (x.min(y).min(last), x.max(y).min(last)));
    let (head, titles) = shape(&raw.rows[header.0..=header.1], &raw.merged);
    if titles.iter().all(String::is_empty) {
        return Err(user("error.no_table"));
    }
    let unit = best_unit(&titles);
    let columns = titles.iter().cloned().zip(by_words(unit, &titles)).collect();
    let above = raw.rows[..header.0].iter().map(|r| r.cells.iter().filter(|c| !c.is_empty()).cloned().collect::<Vec<_>>().join(" ")).collect();
    // The library that reads a file does not tell how wide its columns are.
    let wide = |t: &String| t.split(' ').map(|w| w.chars().count() * 2 + 4).max().unwrap_or(0).clamp(10, 30) as f64;
    let sheet = Sheet { name: raw.name.clone(), titles: above, head, widths: titles.iter().map(wide).collect(), columns, unit: unit.into() };
    let across = raw.rows.iter().take(RAW).map(|r| r.cells.len()).max().unwrap_or(0);
    let shown = raw.rows.iter().take(RAW).map(|r| (0..across).map(|n| cell(r, n).to_string()).collect()).collect();
    Ok(Read { names, raw: shown, sheet: Sheet::from(&sheet.json())?, header })
}

// ---------- kept forms ----------

pub struct Form {
    pub id: i64,
    pub rev: i64,
    pub name: String,
    pub sheets: Vec<Sheet>,
}

impl Form {
    fn json(&self) -> Value {
        json!({ "id": self.id, "rev": self.rev, "name": self.name, "sheets": self.sheets.iter().map(Sheet::json).collect::<Vec<_>>() })
    }
}

pub fn load(c: &Connection, id: i64) -> Out<Form> {
    let read = |r: &plugin_kit::rusqlite::Row| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?));
    let (rev, name, kept) = db::one(c, "SELECT rev, name, sheets FROM forms WHERE id = ?1", [id], read)?.ok_or_else(gone)?;
    let sheets = sheets(&json!({ "sheets": serde_json::from_str::<Value>(&kept).unwrap_or_default() }))?;
    Ok(Form { id, rev, name, sheets })
}

pub fn get(c: &Connection, _: &Env, a: &Value) -> Rpc {
    Ok(load(c, int(a, "id")?)?.json())
}

pub fn save(c: &Connection, _: &Env, a: &Value) -> Rpc {
    let (title, sheets) = (name(a)?, sheets(a)?);
    let kept = json!(sheets.iter().map(Sheet::json).collect::<Vec<_>>()).to_string();
    let id = match given(a, "id") {
        None => {
            let id = new_id(c, "forms")?;
            c.execute("INSERT INTO forms (id, name, sheets) VALUES (?1, ?2, ?3)", (id, title, kept))?;
            id
        }
        Some(_) => {
            let old = load(c, int(a, "id")?)?;
            if a["rev"].as_i64() != Some(old.rev) {
                return Err(conflict(old.json()));
            }
            c.execute("UPDATE forms SET name = ?1, sheets = ?2, rev = rev + 1 WHERE id = ?3", (title, kept, old.id))?;
            old.id
        }
    };
    db::bump(c)?;
    Ok(json!({ "ok": true, "id": id }))
}

pub fn delete(c: &Connection, _: &Env, a: &Value) -> Rpc {
    let old = load(c, int(a, "id")?)?;
    if a["rev"].as_i64() != Some(old.rev) {
        return Err(conflict(old.json()));
    }
    let mut keep = Keep::new(c, None);
    keep.delete("forms", old.id)?;
    db::bump(c)?;
    Ok(json!({ "ok": true, "undo": keep.done()? }))
}
