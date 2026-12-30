//! Looking for words in what contracts say.
use crate::app::Cx;
use crate::rpc::{Rpc, s, user};
use crate::{contracts, doc, files, filter};
use serde_json::{Value, json};

const PAGE: usize = 20;
/// Letters shown before and after the first hit.
const BEFORE: usize = 60;
const AFTER: usize = 120;

/// Letters without capitals, each with its place, a run of spaces as one.
fn folded(text: &str) -> Vec<(char, usize)> {
    let mut out: Vec<(char, usize)> = vec![];
    for (n, c) in text.chars().enumerate() {
        let c = if c.is_whitespace() { ' ' } else { c.to_lowercase().next().unwrap_or(c) };
        if c != ' ' || out.last().is_some_and(|l| l.0 != ' ') {
            out.push((c, n));
        }
    }
    out
}

/// Places of `want` in `text`, in letters.
fn hits(text: &str, want: &[char]) -> Vec<(usize, usize)> {
    let all = folded(text);
    let (mut out, mut at) = (vec![], 0);
    while at + want.len() <= all.len() {
        if all[at..at + want.len()].iter().zip(want).all(|(a, b)| a.0 == *b) {
            out.push((all[at].1, all[at + want.len() - 1].1 + 1));
            at += want.len();
        } else {
            at += 1;
        }
    }
    out
}

/// The words around the first hit, in pieces, and the same in one: that is what leads to the place.
fn around(text: &str, hits: &[(usize, usize)]) -> (Vec<Value>, String) {
    let all: Vec<char> = text.chars().collect();
    let first = hits[0];
    let mut from = first.0.saturating_sub(BEFORE);
    let to = all.len().min(first.1 + AFTER);
    // Begins with a whole word.
    if from > 0 {
        from = (from..first.0).find(|n| all[*n - 1].is_whitespace()).unwrap_or(from);
    }
    let piece = |a: usize, b: usize| all[a..b].iter().collect::<String>();
    let (mut bits, mut at) = (vec![], from);
    for (a, b) in hits.iter().filter(|h| h.1 <= to) {
        if *a > at {
            bits.push(json!({ "x": piece(at, *a), "hit": false }));
        }
        bits.push(json!({ "x": piece(*a, *b), "hit": true }));
        at = *b;
    }
    if to > at {
        bits.push(json!({ "x": piece(at, to), "hit": false }));
    }
    (bits, piece(from, to))
}

pub fn call(x: &Cx, a: &Value) -> Rpc {
    let want: Vec<char> = folded(&s(a, "q")).into_iter().map(|c| c.0).collect();
    if want.len() < 2 {
        return Err(user("error.find_short"));
    }
    let offset = a["offset"].as_u64().unwrap_or(0) as usize;
    let mut rows = vec![];
    let mut total = 0;
    let mut all = contracts::all(x)?;
    all.sort_by_key(|c| std::cmp::Reverse((c.created, c.id)));
    for c in all.iter().filter(|c| c.state == "ok" && filter::narrowed(x, a, c)) {
        for f in files::of(x, c.id)? {
            let clauses = doc::clauses(&f.doc);
            let mut last = None;
            for (n, b) in f.doc.b.iter().enumerate() {
                let text = b.text();
                let found = hits(&text, &want);
                if found.is_empty() {
                    continue;
                }
                // One card for a clause, however often the words are in it.
                let clause = clauses.iter().position(|c| (c.from..c.to).contains(&n));
                if clause.is_some() && clause == last {
                    continue;
                }
                last = clause;
                // The head of a clause alone says little: what it is about stands under it.
                let under = clause.map(|c| clauses[c].from == n).unwrap_or(false).then(|| f.doc.b.get(n + 1)).flatten().map(|b| b.text());
                let (n, text, found) = match under.map(|t| (hits(&t, &want), t)) {
                    Some((h, t)) if !h.is_empty() => (n + 1, t, h),
                    _ => (n, text, found),
                };
                total += 1;
                if total > offset && rows.len() < PAGE {
                    let (mut bits, quote) = around(&text, &found);
                    let head = clause.is_some_and(|c| clauses[c].from == n);
                    if let Some(next) = f.doc.b.get(n + 1).filter(|_| head) {
                        let more = next.text();
                        let cut = if more.chars().count() > AFTER { "…" } else { "" };
                        bits.push(json!({ "x": format!(" {}{cut}", doc::short(&more, AFTER)), "hit": false }));
                    }
                    let place = if head { String::new() } else { doc::place(&f.doc, n) };
                    rows.push(json!({ "contract": c.id, "name": c.name, "folder": c.folder, "created": c.created, "file": f.id, "place": place, "quote": quote, "bits": bits }));
                }
            }
        }
    }
    Ok(json!({ "total": total, "more": offset + rows.len() < total, "rows": rows }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contracts::tests::{app, bad, made};

    #[test]
    fn finds_clauses() {
        let a = app("ko");
        let body = |rate: u32| format!("계약서\n제1조 (목적)\n이 계약은 용역의 조건을 정한다.\n제2조 (위약금)\n① 을이 계약을 끝내면 남은 대금의 {rate}%를 위약금으로 지급한다. 위약금은 바로 지급한다.\n② Late Fee 는 없다.");
        let ids: Vec<i64> = [10, 15].iter().map(|r| {
            let id = made(&a, &format!("계약 {r}"), &[]);
            a.call("files.write", &json!({ "contract": id, "title": "본문", "label": "", "body": body(*r) })).unwrap();
            id
        }).collect();
        let find = |v: Value| a.call("search", &v).unwrap();
        let out = find(json!({ "q": "위약금" }));
        assert_eq!((&out["total"], &out["more"], &out["rows"][0]["contract"]), (&json!(2), &json!(false), &json!(ids[1])));
        let row = &out["rows"][0];
        assert!(row["place"].as_str().unwrap().starts_with("제2조"), "{row}");
        assert_eq!(row["bits"].as_array().unwrap().iter().filter(|b| b["hit"] == true).count(), 2);
        let whole: String = row["bits"].as_array().unwrap().iter().map(|b| b["x"].as_str().unwrap()).collect();
        assert_eq!(row["quote"], whole);
        let at = a.call("files.find", &json!({ "id": row["file"], "quote": row["quote"] })).unwrap();
        assert_eq!(at["at"][0]["block"], 4);
        assert_eq!(find(json!({ "q": "late  fee" }))["total"], 2);
        assert_eq!(find(json!({ "q": "없는말" })), json!({ "total": 0, "more": false, "rows": [] }));
        assert_eq!(find(json!({ "q": "위약금", "filter": { "all": true, "items": [{ "key": "name", "op": "has", "value": "10" }] } }))["total"], 1);
        assert_eq!(find(json!({ "q": "위약금", "offset": 1 }))["rows"].as_array().unwrap().len(), 1);
        assert_eq!(bad(&a, "search", json!({ "q": " 위 " })), "error.find_short");
        for n in 0..25 {
            a.call("files.write", &json!({ "contract": ids[0], "title": format!("글 {n}"), "label": "", "body": body(20) })).unwrap();
        }
        let out = find(json!({ "q": "위약금" }));
        assert_eq!((&out["total"], &out["more"], out["rows"].as_array().unwrap().len()), (&json!(27), &json!(true), 20));
    }
}
