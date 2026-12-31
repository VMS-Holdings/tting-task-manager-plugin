//! A checklist from what the model read, or from plain lines.
use super::{cut, list};
use crate::store::TITLE_MAX;
use plugin_kit::serde_json::{Value, json};

pub const ITEMS: usize = 200;
const HELP: usize = 1000;

type Words<'a> = &'a dyn Fn(&str) -> String;

fn option(n: usize, text: &str, score: f64, flag: bool, na: bool) -> Value {
    let color = if na { "blue" } else if flag { "red" } else if score > 0.0 { "green" } else { "gray" };
    json!({ "id": format!("o{n}"), "text": text, "score": score, "color": color, "flag": flag, "na": na })
}

/// Yes, no and not applicable: a "no" is a problem.
fn yes_no(words: Words) -> Vec<Value> {
    vec![option(1, &words("common.yes"), 1.0, false, false), option(2, &words("common.no"), 0.0, true, false), option(3, &words("common.na"), 0.0, false, true)]
}

fn item(n: usize, ask: &str, kind: &str) -> Value {
    json!({ "id": format!("i{n}"), "ask": ask, "type": kind, "must": false, "help": "", "options": [], "score": 0, "scored": false, "range": null, "spec": null, "samples": 1, "stock": false, "rules": [] })
}

fn options(v: &Value, words: Words) -> Vec<Value> {
    let mut out: Vec<Value> = vec![];
    for o in list(v) {
        let text = cut(&o["text"], TITLE_MAX);
        if text.is_empty() || out.len() == 10 || out.iter().any(|x| x["text"] == text) {
            continue;
        }
        let score = o["score"].as_f64().filter(|n| n.abs() <= 100.0).map_or(0.0, |n| (n * 100.0).round() / 100.0);
        out.push(option(out.len() + 1, &text, if o["na"] == true { 0.0 } else { score }, o["bad"] == true, o["na"] == true));
    }
    if out.len() < 2 { yes_no(words) } else { out }
}

/// Limits only when they are in order; a wrong one would judge every value wrongly.
fn spec(v: &Value) -> Value {
    let [target, low, high, min, max] = ["target", "low", "high", "lowest", "highest"].map(|k| v[k].as_f64());
    let ordered = [min, low, target, high, max].into_iter().flatten().collect::<Vec<_>>().windows(2).all(|w| w[0] <= w[1]);
    let known = ordered && (min.is_none() || low.is_some()) && (max.is_none() || high.is_some());
    let keep = |n: Option<f64>| n.filter(|_| known);
    json!({ "unit": cut(&v["unit"], 40), "target": keep(target), "low": keep(low), "high": keep(high), "min": keep(min), "max": keep(max) })
}

fn read(v: &Value, n: &mut usize, words: Words) -> Option<Value> {
    let ask = cut(&v["ask"], TITLE_MAX);
    if ask.is_empty() || *n >= ITEMS {
        *n += usize::from(!ask.is_empty());
        return None;
    }
    *n += 1;
    let known = ["choice", "multi", "check", "text", "number", "date", "signature", "photo", "measure"];
    let kind = known.into_iter().find(|k| v["type"] == *k).unwrap_or("choice");
    let mut out = item(*n, &ask, kind);
    out["must"] = json!(v["must"] == true);
    out["help"] = json!(cut(&v["help"], HELP));
    match kind {
        "choice" | "multi" => out["options"] = json!(options(&v["options"], words)),
        "measure" => {
            out["spec"] = spec(v);
            out["samples"] = json!(v["samples"].as_i64().unwrap_or(1).clamp(1, 50));
        }
        _ => {}
    }
    Some(out)
}

/// The form and whether questions after the 200th were left out. None when there is not one question.
pub fn of_model(v: &Value, words: Words) -> Option<(Value, bool)> {
    let mut n = 0;
    let cover: Vec<Value> = list(&v["cover"]).filter_map(|i| read(i, &mut n, words)).collect();
    let (mut pages, mut sections) = (vec![], 0);
    for p in list(&v["pages"]) {
        let mut own = vec![];
        for x in list(&p["sections"]) {
            let items: Vec<Value> = list(&x["items"]).filter_map(|i| read(i, &mut n, words)).collect();
            if !items.is_empty() {
                sections += 1;
                own.push(json!({ "id": format!("s{sections}"), "title": cut(&x["title"], TITLE_MAX), "gate": false, "items": items }));
            }
        }
        if !own.is_empty() {
            pages.push(json!({ "id": format!("p{}", pages.len() + 1), "title": cut(&p["title"], TITLE_MAX), "sections": own }));
        }
    }
    (!pages.is_empty()).then(|| (json!({ "description": cut(&v["description"], HELP), "approval": false, "cover": cover, "pages": pages }), n > ITEMS))
}

/// Without the number, bullet or box in front.
fn bare(line: &str) -> &str {
    let line = line.trim();
    let signs = |c: char| !c.is_alphanumeric() && !"\"'“‘「『".contains(c) || ('①'..='⓿').contains(&c) || ('❶'..='➓').contains(&c);
    let mut rest = line.trim_start_matches(signs);
    // `1.`, `2-3)`, `(4)`, `a)`: a number is only taken off when a sign closes it, so `3 bolts` stays.
    let head = rest.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).unwrap_or(rest.len());
    let next = rest[head..].chars().next();
    let closed = head > 0 && (rest[..head].ends_with(['.', '-']) && next.is_some_and(|c| c == ' ' || !c.is_ascii_digit()) || next.is_some_and(|c| ")]:．、）\t".contains(c)));
    if closed {
        rest = rest[head..].trim_start_matches(signs);
    } else if rest.len() > 2 && rest.as_bytes()[0].is_ascii_alphabetic() && rest.as_bytes()[1] == b')' {
        rest = rest[2..].trim_start_matches(signs);
    }
    rest.trim()
}

/// One line is one question.
pub fn of_lines(text: &str, words: Words) -> Option<(Value, bool)> {
    let asks: Vec<String> = text.lines().map(bare).filter(|l| l.chars().any(char::is_alphanumeric)).map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(TITLE_MAX).collect()).collect();
    let items: Vec<Value> = asks
        .iter()
        .take(ITEMS)
        .enumerate()
        .map(|(i, ask)| {
            let mut out = item(i + 1, ask, "choice");
            out["options"] = json!(yes_no(words));
            out
        })
        .collect();
    let page = json!({ "id": "p1", "title": "", "sections": [{ "id": "s1", "title": "", "gate": false, "items": items }] });
    (!items.is_empty()).then(|| (json!({ "description": "", "approval": false, "cover": [], "pages": [page] }), asks.len() > ITEMS))
}

#[cfg(test)]
mod tests {
    use super::*;
    use plugin_kit::rpc::s;

    #[test]
    fn numbers_and_bullets_come_off_a_line() {
        for (line, want) in [
            ("1. 통로가 비어 있나요?", "통로가 비어 있나요?"), ("2) 소화기", "소화기"), ("(3) 문", "문"), ("- 바닥", "바닥"), ("□ 조명", "조명"), ("① 표지", "표지"), ("1-2. 덮개", "덮개"), ("a) Doors", "Doors"),
            ("3 bolts are tight", "3 bolts are tight"), ("10.5 mm 이상", "10.5 mm 이상"), ("2번 통로", "2번 통로"), ("•\t전선", "전선"),
        ] {
            assert_eq!(bare(line), want);
        }
    }

    #[test]
    fn at_most_two_hundred_questions_and_it_says_so() {
        let words: Words = &|k| k.to_string();
        let lines = |n: usize| (0..n).map(|i| format!("질문 {i}")).collect::<Vec<_>>().join("\n");
        let count = |f: &Value| list(&f["pages"][0]["sections"][0]["items"]).count();
        let (form, cut) = of_lines(&lines(201), words).unwrap();
        assert_eq!((count(&form), cut), (200, true));
        assert!(!of_lines(&lines(200), words).unwrap().1);
        assert_eq!(s(&form["pages"][0]["sections"][0]["items"][0]["options"][1], "text"), "common.no");
        let items: Vec<Value> = (0..205).map(|i| json!({ "ask": format!("q{i}"), "type": "text" })).collect();
        let (form, cut) = of_model(&json!({ "pages": [{ "title": "", "sections": [{ "title": "", "items": items }] }] }), words).unwrap();
        assert_eq!((count(&form), cut), (200, true));
        assert!(of_model(&json!({ "pages": [] }), words).is_none() && of_lines(" \n--\n", words).is_none());
    }

    #[test]
    fn wrong_limits_and_answers_are_not_taken_over() {
        let words: Words = &|k| k.to_string();
        let one = |v: Value| of_model(&json!({ "pages": [{ "sections": [{ "items": [v] }] }] }), words).unwrap().0["pages"][0]["sections"][0]["items"][0].clone();
        let m = one(json!({ "ask": "a", "type": "measure", "unit": "mm", "target": 10, "low": 9.8, "high": 10.2, "lowest": 9.5, "highest": 10.5, "samples": 99 }));
        assert_eq!((&m["spec"]["min"], &m["samples"]), (&json!(9.5), &json!(50)));
        assert_eq!(one(json!({ "ask": "a", "type": "measure", "unit": "mm", "low": 11, "high": 10 }))["spec"], json!({ "unit": "mm", "target": null, "low": null, "high": null, "min": null, "max": null }));
        let c = one(json!({ "ask": "a", "type": "bogus", "options": [{ "text": "only" }] }));
        assert_eq!((c["type"].clone(), list(&c["options"]).count()), (json!("choice"), 3));
    }
}
