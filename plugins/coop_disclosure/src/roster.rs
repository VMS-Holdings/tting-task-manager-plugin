//! Counts the members on the last day of the fiscal year from a pasted list. Only numbers leave this file: no row and no name.
use crate::file::csv_rows;
use crate::parse::{self, LONGEST, norm, plain, tight};
use plugin_kit::rpc::{Rpc, user};
use plugin_kit::serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};

const KINDS: [&str; 5] = ["producer", "consumer", "staff", "volunteer", "backer"];
/// Titles of each column, the surest first.
const COLUMNS: [(&str, &[&str]); 5] = [
    ("kind", &["조합원유형", "조합원구분", "조합원종류", "회원유형", "유형", "구분", "종류", "자격"]),
    ("capital", &["출자금액", "출자금", "출자총액", "납입출자금", "출자금합계", "출자금총액", "출자액", "납입금액"]),
    ("joined", &["가입일", "가입일자", "가입연월일", "조합원가입일", "가입년월일"]),
    ("left", &["탈퇴일", "탈퇴일자", "탈퇴연월일", "탈퇴년월일"]),
    ("no", &["조합원번호", "회원번호", "가입번호", "조합원no", "번호"]),
];
const NAMES: &[&str] = &["성명", "이름", "조합원명", "성함", "조합원성명"];
const BLANK: &[&str] = &["", "-", "–", "없음", "해당없음", "해당 없음"];

fn table(text: &str) -> Vec<Vec<String>> {
    let own = |row: &str, split: &dyn Fn(&str) -> Vec<String>| split(row).iter().map(|c| c.trim().to_string()).collect::<Vec<_>>();
    if text.contains('\t') {
        return text.lines().map(|l| own(l, &|l| l.split('\t').map(String::from).collect())).collect();
    }
    if text.lines().take(15).any(|l| l.matches(',').count() >= 2 && titles(&l.split(',').map(String::from).collect::<Vec<_>>()) >= 2) {
        return csv_rows(text);
    }
    let wide = text.lines().any(|l| l.trim().contains("  "));
    text.lines()
        .map(|l| {
            own(l, &|l| {
                if wide {
                    l.split("  ").filter(|c| !c.trim().is_empty()).map(String::from).collect()
                } else {
                    l.split_whitespace().map(String::from).collect()
                }
            })
        })
        .collect()
}

fn find(row: &[String], names: &[&str]) -> Option<usize> {
    let cells: Vec<String> = row.iter().map(|c| norm(c).0.to_lowercase()).collect();
    names.iter().find_map(|name| cells.iter().position(|c| c == name))
}

/// How many columns the row names. The first row that names two is the header.
fn titles(row: &[String]) -> usize {
    COLUMNS.iter().filter(|c| find(row, c.1).is_some()).count() + usize::from(find(row, NAMES).is_some())
}

fn known(word: &str) -> Option<&'static str> {
    let (base, inner) = norm(word);
    let of = |w: &str| {
        let w = w.strip_suffix("조합원").or_else(|| w.strip_suffix("회원")).unwrap_or(w);
        match w {
            "생산자" | "사업자" | "공급자" => Some("producer"),
            "소비자" | "이용자" => Some("consumer"),
            "직원" | "근로자" | "노동자" => Some("staff"),
            "자원봉사자" | "자원봉사" | "봉사자" => Some("volunteer"),
            "후원자" | "후원" => Some("backer"),
            _ => None,
        }
    };
    of(&base).or_else(|| of(&inner))
}

pub fn read(end: &str, text: &str, columns: &Value, kinds: &Value) -> Rpc {
    if text.trim().is_empty() {
        return Err(user("error.nothing"));
    }
    if text.chars().count() > LONGEST {
        return Err(user("error.too_long"));
    }
    let text = plain(text);
    let all = table(&text);
    let top = all.iter().take(15).position(|r| titles(r) >= 2);
    let header: Vec<String> = match top {
        Some(at) => all[at].clone(),
        None => (1..=all.iter().map(Vec::len).max().unwrap_or(0)).map(|n| n.to_string()).collect(),
    };
    let pick = |(key, names): &(&str, &[&str])| match columns.get(key) {
        Some(own) => own.as_u64().map(|n| n as usize).filter(|n| *n < header.len()),
        None => top.and_then(|_| find(&header, names)),
    };
    let picked: BTreeMap<&str, Option<usize>> = COLUMNS.iter().map(|c| (c.0, pick(c))).collect();
    let name_at = top.and_then(|_| find(&header, NAMES));
    let above: String = all[..top.map_or(0, |t| t + 1)].iter().flatten().map(|c| tight(c)).collect();
    let unit = [("백만원", 1_000_000), ("천원", 1_000)].iter().find(|(w, _)| above.contains(w)).map_or(1, |u| u.1);

    struct Person {
        word: String,
        name: String,
    }
    let mut people: Vec<Person> = vec![];
    let mut by_no: HashMap<String, usize> = HashMap::new();
    let (mut no_join, mut bad_date, mut out, mut merged) = (0, 0, 0, 0);
    let mut capital: Option<i64> = picked["capital"].map(|_| 0);
    let mut new_sheet = false;
    for row in &all[top.map_or(0, |t| t + 1)..] {
        if row.iter().all(|c| c.is_empty()) {
            continue;
        }
        if row[0].starts_with("[[") {
            new_sheet = row[0].starts_with("[[sheet.") && top.is_some();
            continue;
        }
        if top.is_some() && *row == header {
            new_sheet = false;
            continue;
        }
        if new_sheet {
            // Another sheet with columns of its own is not this list.
            break;
        }
        let mut row = row.clone();
        if let Some(left) = picked["left"].filter(|l| !text.contains('\t') && row.len() + 1 == header.len() && *l < row.len()) {
            // Without tabs an empty last day leaves no trace, and the cells after it move up.
            row.insert(left, String::new());
        }
        let cell = |key: &str| picked[key].and_then(|at| row.get(at)).map(|c| c.trim()).unwrap_or_default();
        if row.iter().filter(|c| !c.is_empty()).take(2).any(|c| matches!(tight(c).as_str(), "합계" | "총계" | "소계" | "계")) {
            continue;
        }
        let (joined, left) = (cell("joined"), cell("left"));
        let (joined_on, left_on) = (parse::day(joined), parse::day(left));
        let unread = |cell: &str, day: &Option<String>| !BLANK.contains(&cell) && day.is_none();
        if unread(joined, &joined_on) || unread(left, &left_on) {
            bad_date += 1;
            continue;
        }
        if joined_on.as_deref().is_some_and(|d| d > end) || left_on.as_deref().is_some_and(|d| d <= end) {
            out += 1;
            continue;
        }
        no_join += usize::from(joined_on.is_none());
        let paid = cell("capital");
        if !BLANK.contains(&paid) {
            // One amount that cannot be read makes the sum wrong, so there is none.
            capital = capital.zip(parse::amount(paid, unit)).and_then(|(a, b)| a.checked_add(b));
        }
        let no = tight(cell("no"));
        if !no.is_empty() {
            if by_no.contains_key(&no) {
                merged += 1;
                continue;
            }
            by_no.insert(no, people.len());
        }
        people
            .push(Person { word: cell("kind").to_string(), name: name_at.and_then(|n| row.get(n)).map(|n| tight(n)).unwrap_or_default() });
    }

    let kind_of = |word: &str| match kinds.get(word).and_then(Value::as_str) {
        Some(own) => KINDS.iter().find(|k| **k == own).copied(),
        None => known(word),
    };
    let mut words: Vec<(String, usize)> = vec![];
    let mut counts: Map<String, Value> = KINDS.iter().map(|k| (k.to_string(), json!(0))).collect();
    let mut names: HashMap<&str, usize> = HashMap::new();
    for p in &people {
        match words.iter_mut().find(|w| w.0 == p.word) {
            Some(word) => word.1 += 1,
            None => words.push((p.word.clone(), 1)),
        }
        if let Some(kind) = kind_of(&p.word) {
            counts[kind] = json!(counts[kind].as_i64().unwrap_or(0) + 1);
        }
        if !p.name.is_empty() {
            *names.entry(&p.name).or_default() += 1;
        }
    }
    let ready = picked["kind"].is_some() && !people.is_empty() && words.iter().all(|w| kind_of(&w.0).is_some());
    if picked["kind"].is_none() {
        words.clear();
    }
    Ok(json!({
        "header": header,
        "picked": picked,
        "words": words.iter().map(|(word, n)| json!({ "word": word, "n": n, "as": kind_of(word) })).collect::<Vec<_>>(),
        "counts": counts,
        "total": people.len(),
        "capital": capital.filter(|c| *c >= 0),
        "notes": { "no_join": no_join, "bad_date": bad_date, "same_name": names.values().filter(|n| **n > 1).sum::<usize>(), "out": out, "merged": merged },
        "ready": ready,
        "day": end,
    }))
}
