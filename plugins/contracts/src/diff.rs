//! What differs between two texts and between two papers. Only words count, not their look.
use crate::doc::{Block, Clause, Doc, clauses, fold, han, heads, kana, places, units};
use serde_json::{Value, json};

/// More pairs of words than this are not compared one by one.
const MAX: usize = 6_000_000;

/// Letters `from..to` (UTF-16) of the old text give way to `text`.
#[derive(Clone, Debug, PartialEq)]
pub struct Edit {
    pub from: usize,
    pub to: usize,
    pub text: String,
}

fn tokens(s: &str, single: bool) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = vec![];
    let mut open = false;
    for (i, c) in s.char_indices() {
        let end = i + c.len_utf8();
        if c.is_whitespace() {
            open = false;
            continue;
        }
        let joins = !single || c.is_ascii_alphanumeric();
        match out.last_mut() {
            Some(last) if open && joins => last.1 = end,
            _ => out.push((i, end)),
        }
        open = joins;
    }
    out
}

/// Japanese and Chinese have no spaces between words.
fn single(s: &str) -> bool {
    let all = s.chars().filter(|c| c.is_alphabetic()).count();
    let cjk = s.chars().filter(|c| han(*c) || kana(*c)).count();
    cjk * 3 > all && !s.chars().any(|c| ('가'..='힣').contains(&c))
}

/// Pairs of equal items, the longest common run of them.
fn common<T: PartialEq>(a: &[T], b: &[T]) -> Vec<(usize, usize)> {
    let head = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let tail = a[head..].iter().rev().zip(b[head..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (am, bm) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    let mut out: Vec<(usize, usize)> = (0..head).map(|i| (i, i)).collect();
    if am.len() * bm.len() <= MAX {
        let w = bm.len() + 1;
        let mut t = vec![0u32; (am.len() + 1) * w];
        for i in (0..am.len()).rev() {
            for j in (0..bm.len()).rev() {
                t[i * w + j] = if am[i] == bm[j] { t[(i + 1) * w + j + 1] + 1 } else { t[(i + 1) * w + j].max(t[i * w + j + 1]) };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < am.len() && j < bm.len() {
            if am[i] == bm[j] {
                out.push((head + i, head + j));
                i += 1;
                j += 1;
            } else if t[(i + 1) * w + j] >= t[i * w + j + 1] {
                i += 1;
            } else {
                j += 1;
            }
        }
    }
    out.extend((0..tail).rev().map(|k| (a.len() - 1 - k, b.len() - 1 - k)));
    out
}

pub fn edits(old: &str, new: &str) -> Vec<Edit> {
    let one = single(old) || single(new);
    let (a, b) = (tokens(old, one), tokens(new, one));
    let (aw, bw): (Vec<&str>, Vec<&str>) = (a.iter().map(|t| &old[t.0..t.1]).collect(), b.iter().map(|t| &new[t.0..t.1]).collect());
    let mut runs: Vec<(usize, usize, usize)> = vec![];
    for (i, j) in common(&aw, &bw) {
        match runs.last_mut() {
            Some(r) if r.0 + r.2 == i && r.1 + r.2 == j => r.2 += 1,
            _ => runs.push((i, j, 1)),
        }
    }
    let size = |r: &(usize, usize, usize)| if one { aw[r.0..r.0 + r.2].iter().map(|w| w.chars().count()).sum::<usize>().div_ceil(2) } else { r.2 };
    let changed = |r: &(usize, usize, usize), n: usize, runs: &[(usize, usize, usize)]| {
        let before = if n == 0 { r.0 + r.1 > 0 } else { true };
        let after = if n + 1 == runs.len() { r.0 + r.2 < a.len() || r.1 + r.2 < b.len() } else { true };
        before && after
    };
    let kept: Vec<(usize, usize, usize)> = runs.iter().enumerate().filter(|(n, r)| size(r) > 1 || !changed(r, *n, &runs)).map(|(_, r)| *r).collect();
    let mut out = vec![];
    let (mut i, mut j) = (0, 0);
    for (ni, nj, len) in kept.into_iter().chain([(a.len(), b.len(), 0)]) {
        let start = |t: &[(usize, usize)], k: usize, s: &str| t.get(k).map_or(s.len(), |t| t.0);
        let (from, to, text) = match (ni > i, nj > j) {
            (false, false) => {
                (i, j) = (ni + len, nj + len);
                continue;
            }
            (true, true) => (a[i].0, a[ni - 1].1, &new[b[j].0..b[nj - 1].1]),
            (true, false) if ni < a.len() || i == 0 => (a[i].0, start(&a, ni, old), ""),
            (true, false) => (a[i - 1].1, a[ni - 1].1, ""),
            (false, true) if i < a.len() => (a[i].0, a[i].0, &new[b[j].0..start(&b, nj, new)]),
            (false, true) => {
                let at = a.last().map_or(0, |t| t.1);
                (at, at, &new[if j == 0 { b[0].0 } else { b[j - 1].1 }..b[nj - 1].1])
            }
        };
        out.push(Edit { from: units(&old[..from]), to: units(&old[..to]), text: text.into() });
        (i, j) = (ni + len, nj + len);
    }
    out
}

/// `[{ op: same|del|add, x }]`
pub fn diff(old: &str, new: &str) -> Value {
    let mut out = vec![];
    let mut push = |op: &str, x: &str| {
        if !x.is_empty() {
            out.push(json!({ "op": op, "x": x }));
        }
    };
    let mut at = 0;
    for e in edits(old, new) {
        push("same", crate::doc::cut(old, at, e.from));
        push("del", crate::doc::cut(old, e.from, e.to));
        push("add", &e.text);
        at = e.to;
    }
    push("same", crate::doc::cut(old, at, units(old)));
    Value::Array(out)
}

/// How much of two texts is the same, 0 to 1.
fn alike(a: &str, b: &str) -> f64 {
    if fold(a) == fold(b) {
        return 1.0;
    }
    let bag = |s: &str| {
        let one = single(s);
        let mut w: Vec<String> = tokens(s, one).into_iter().map(|t| s[t.0..t.1].to_lowercase()).collect();
        w.sort();
        w
    };
    let (a, b) = (bag(a), bag(b));
    let (mut i, mut j, mut same) = (0, 0, 0);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Equal => {
                same += 1;
                i += 1;
                j += 1;
            }
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
        }
    }
    if a.len() + b.len() == 0 { 0.0 } else { 0.99 * 2.0 * f64::from(same) / (a.len() + b.len()) as f64 }
}

/// Pairs in order with the most in common. What is less than 0.4 alike is not a pair.
fn pair(n: usize, m: usize, like: impl Fn(usize, usize) -> f64) -> Vec<(Option<usize>, Option<usize>)> {
    let w = m + 1;
    let mut score = vec![0f64; n * m];
    let mut t = vec![0f64; (n + 1) * w];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            let s = like(i, j);
            score[i * m + j] = s;
            let with = if s >= 0.4 { s + t[(i + 1) * w + j + 1] } else { 0.0 };
            t[i * w + j] = with.max(t[(i + 1) * w + j]).max(t[i * w + j + 1]);
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut out = vec![];
    while i < n || j < m {
        if i < n && j < m && score[i * m + j] >= 0.4 && t[i * w + j] <= score[i * m + j] + t[(i + 1) * w + j + 1] + 1e-9 {
            out.push((Some(i), Some(j)));
            i += 1;
            j += 1;
        } else if i < n && (j == m || t[(i + 1) * w + j] >= t[i * w + j + 1]) {
            out.push((Some(i), None));
            i += 1;
        } else {
            out.push((None, Some(j)));
            j += 1;
        }
    }
    out
}

/// As many paragraphs gone as came in at one spot of a clause: they were rewritten and stand side by side.
fn facing(list: Vec<(Option<usize>, Option<usize>)>) -> Vec<(Option<usize>, Option<usize>)> {
    let mut out = vec![];
    for run in list.chunk_by(|a, b| (a.0.is_none() || a.1.is_none()) && (b.0.is_none() || b.1.is_none())) {
        let (gone, came): (Vec<usize>, Vec<usize>) = (run.iter().filter_map(|p| p.0).collect(), run.iter().filter_map(|p| p.1).collect());
        if gone.len() == came.len() && run.iter().any(|p| p.0.is_none() || p.1.is_none()) {
            out.extend(gone.into_iter().map(Some).zip(came.into_iter().map(Some)));
        } else {
            out.extend_from_slice(run);
        }
    }
    out
}

/// One line of the two papers side by side: blocks of each.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub left: Option<usize>,
    pub right: Option<usize>,
    pub changed: bool,
}

/// Clauses are paired first, then the blocks inside them.
pub fn rows(a: &Doc, b: &Doc) -> Vec<Row> {
    let (ta, tb): (Vec<String>, Vec<String>) = (a.b.iter().map(Block::text).collect(), b.b.iter().map(Block::text).collect());
    let (ca, cb) = (whole(a), whole(b));
    let title = |d: &Doc, c: &Clause| fold(&d.b[c.from].text()).trim_start_matches(&fold(&c.place)).to_string();
    let (na, nb): (Vec<String>, Vec<String>) = (ca.iter().map(|c| title(a, c)).collect(), cb.iter().map(|c| title(b, c)).collect());
    let body = |t: &[String], c: &Clause| t[c.from..c.to].join("\n");
    let clause = |i: usize, j: usize| {
        let named = !na[i].is_empty() && na[i] == nb[j] && !ca[i].place.is_empty() || ca[i].place.is_empty() && cb[j].place.is_empty();
        let same = alike(&body(&ta, &ca[i]), &body(&tb, &cb[j]));
        if named { 1.0 + same } else { same }
    };
    let mut out = vec![];
    for (i, j) in pair(ca.len(), cb.len(), clause) {
        let (left, right) = (i.map_or(0..0, |i| ca[i].from..ca[i].to), j.map_or(0..0, |j| cb[j].from..cb[j].to));
        let (l, r): (Vec<usize>, Vec<usize>) = (left.collect(), right.collect());
        let like = |i: usize, j: usize| {
            let (x, y) = (l[i], r[j]);
            if i == 0 && j == 0 && !ta[x].is_empty() && !tb[y].is_empty() { 1.0 + alike(&ta[x], &tb[y]) } else { alike(&ta[x], &tb[y]) }
        };
        for (i, j) in facing(pair(l.len(), r.len(), like)) {
            let (left, right) = (i.map(|i| l[i]), j.map(|j| r[j]));
            let changed = match (left, right) {
                (Some(x), Some(y)) => fold(&ta[x]) != fold(&tb[y]),
                (Some(x), None) => !ta[x].trim().is_empty(),
                (None, Some(y)) => !tb[y].trim().is_empty(),
                _ => false,
            };
            out.push(Row { left, right, changed });
        }
    }
    out
}

/// A paper without clauses is one piece: its paragraphs are paired as they are.
fn whole(d: &Doc) -> Vec<Clause> {
    if d.b.is_empty() {
        vec![]
    } else if heads(d).is_empty() {
        vec![Clause { place: String::new(), from: 0, to: d.b.len() }]
    } else {
        clauses(d)
    }
}

pub fn compare(a: &Doc, b: &Doc) -> Value {
    let (pa, pb) = (places(a), places(b));
    let mut n = 0;
    let side = |d: &Doc, i: usize, op: &str, other: Option<String>| {
        let (t, text) = (&d.b[i].t, d.b[i].text());
        let parts = match other {
            None => vec![json!({ "op": op, "x": text })],
            Some(o) => {
                let all = if op == "del" { diff(&text, &o) } else { diff(&o, &text) };
                let mut seen: Vec<Value> = all.as_array().cloned().unwrap_or_default();
                seen.retain(|p| p["op"] == "same" || p["op"] == op);
                seen
            }
        };
        json!({ "t": t, "diff": parts })
    };
    let rows: Vec<Value> = rows(a, b)
        .into_iter()
        .map(|r| {
            n += usize::from(r.changed);
            let both = r.left.is_some() && r.right.is_some();
            let quiet = |d: &Doc, i: usize| side(d, i, "same", None);
            let left = r.left.map(|i| if !r.changed { quiet(a, i) } else { side(a, i, "del", both.then(|| b.b[r.right.unwrap_or(0)].text())) });
            let right = r.right.map(|j| if !r.changed { quiet(b, j) } else { side(b, j, "add", both.then(|| a.b[r.left.unwrap_or(0)].text())) });
            let place = if r.changed { r.right.map(|j| pb[j].clone()).or(r.left.map(|i| pa[i].clone())).unwrap_or_default() } else { String::new() };
            json!({ "n": if r.changed { json!(n) } else { Value::Null }, "left": left, "right": right, "place": place })
        })
        .collect();
    json!({ "count": n, "rows": rows })
}

/// More than half of the words are not the same.
pub fn much(a: &Doc, b: &Doc) -> bool {
    let (mut same, mut all) = (0f64, 0f64);
    for r in rows(a, b) {
        let text = |d: &Doc, i: Option<usize>| i.map(|i| d.b[i].text()).unwrap_or_default();
        let (l, r) = (text(a, r.left), text(b, r.right));
        let size = (l.chars().count() + r.chars().count()) as f64;
        all += size;
        same += size * alike(&l, &r);
    }
    all > 0.0 && same * 2.0 < all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::plain;

    fn ops(a: &str, b: &str) -> Vec<(String, String)> {
        diff(a, b).as_array().unwrap().iter().map(|p| (p["op"].as_str().unwrap().into(), p["x"].as_str().unwrap().into())).collect()
    }
    fn o(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    #[test]
    fn compares_words() {
        assert_eq!(ops("종료 후 3년간 존속한다.", "종료 후 2년간 존속한다."), o(&[("same", "종료 후 "), ("del", "3년간"), ("add", "2년간"), ("same", " 존속한다.")]));
        assert_eq!(ops("구두 또는 회의 과정", "구두, 회의 또는 시연 과정"), o(&[("del", "구두 또는 회의"), ("add", "구두, 회의 또는 시연"), ("same", " 과정")]));
        assert_eq!(ops("", "새 글"), o(&[("add", "새 글")]));
        assert_eq!(ops("헌 글", ""), o(&[("del", "헌 글")]));
        assert_eq!(ops("같은  글", "같은 글"), o(&[("same", "같은  글")]));
        assert_eq!(ops("a b", "a x b"), o(&[("same", "a "), ("add", "x "), ("same", "b")]));
        assert_eq!(ops("a b c", "a b"), o(&[("same", "a b"), ("del", " c")]));
        assert_eq!(ops("契約終了後3年間存続する。", "契約終了後2年間存続する。"), o(&[("same", "契約終了後"), ("del", "3"), ("add", "2"), ("same", "年間存続する。")]));
    }

    #[test]
    fn the_new_text_comes_out_of_the_edits() {
        let pairs = [("a b c d e f", "x b y d e f z"), ("하나 둘 셋", "둘"), ("one two three", "zero one two four three"), ("甲は乙に支払う", "乙は甲に対して支払わない"), ("", ""), ("a", "b")];
        for (a, b) in pairs {
            let mut s = a.to_string();
            for e in edits(a, b).iter().rev() {
                let u: Vec<u16> = s.encode_utf16().collect();
                s = String::from_utf16(&[&u[..e.from], &e.text.encode_utf16().collect::<Vec<_>>(), &u[e.to..]].concat()).unwrap();
            }
            assert_eq!(s, b, "{a} -> {b}");
        }
    }

    #[test]
    fn a_rewritten_paragraph_is_one_change() {
        let v = compare(&plain("계약서\n제1조 (권리)\n모든 권리는 갑에게 넘어간다.\n끝."), &plain("계약서\n제1조 (권리)\n을이 저작물을 계속 가진다.\n끝."));
        assert_eq!((v["count"].clone(), v["rows"].as_array().unwrap().len()), (json!(1), 4));
    }

    #[test]
    fn pairs_clauses_before_words() {
        let a = plain("계약서\n제1조 (목적)\n이 계약은 목적을 정한다.\n제2조 (대금)\n① 대금은 100원으로 한다.\n② 대금은 말일에 준다.\n제3조 (해지)\n서면으로 해지한다.");
        let b = plain("계약서\n제1조 (목적)\n이 계약은 목적을 정한다.\n제2조 (비밀)\n서로 비밀을 지킨다.\n제3조 (대금)\n① 대금은 200원으로 한다.\n② 대금은 말일에 준다.");
        let v = compare(&a, &b);
        let rows = v["rows"].as_array().unwrap();
        let at = |t: &str| rows.iter().find(|r| r["right"]["diff"].to_string().contains(t) || r["left"]["diff"].to_string().contains(t)).unwrap();
        assert_eq!(at("200원")["place"], "제3조 1항");
        assert_eq!(at("200원")["left"]["diff"][1], json!({ "op": "del", "x": "100원으로" }));
        assert!(at("비밀을")["left"].is_null() && at("서면으로")["right"].is_null());
        assert_eq!(v["count"], 6);
        assert_eq!(compare(&a, &a)["count"], 0);
        assert!(!much(&a, &a) && much(&a, &plain("전혀 다른 문서\n무엇도 같지 아니함")));
    }
}
