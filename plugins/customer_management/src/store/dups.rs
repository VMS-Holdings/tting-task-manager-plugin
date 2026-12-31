//! Records that may be the same person or the same company.
use super::check::is_open_mail;
use super::rows::{self, Row, lite_of, recs};
use super::stages::stages;
use super::text::{bare, digits, full_name};
use crate::cx::Cx;
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};

const PAIRS: usize = 200;
/// The end of a phone number that is the same with and without the country.
const TAIL: usize = 8;
const FORMS: &[&str] = &["주식회사", "유한회사", "㈜", "(주)", "（주）", "株式会社", "有限公司"];
const FORM_WORDS: &[&str] = &["inc", "ltd", "llc", "co", "corp", "gmbh"];

/// The name of a company without its legal form. Empty when nothing else is left.
pub fn bare_company(name: &str) -> String {
    let name = FORMS.iter().fold(name.to_lowercase(), |n, f| n.replace(f, " "));
    let words = name.split(|c: char| c.is_whitespace() || ".,()".contains(c)).filter(|w| !FORM_WORDS.contains(w));
    bare(&words.collect::<String>())
}

pub fn phone_tail(phone: &str) -> Option<String> {
    let d = digits(phone);
    (d.len() >= TAIL).then(|| d[d.len() - TAIL..].to_string())
}

fn tails(r: &Row) -> HashSet<String> {
    ["phone", "mobile"].iter().filter_map(|k| phone_tail(r.text(k)?)).collect()
}

fn name_key(r: &Row) -> String {
    match r.kind {
        "contact" if r.text("last").or(r.text("first")).is_none() => String::new(),
        "contact" => bare(&format!("{}{}", r.text("last").unwrap_or_default(), r.text("first").unwrap_or_default())),
        "company" => bare_company(&r.name),
        _ => bare(&r.name),
    }
}

fn work_domains(r: &Row) -> HashSet<&str> {
    r.addresses.iter().filter_map(|a| a.0.split_once('@')).map(|a| a.1).filter(|d| !is_open_mail(d)).collect()
}

/// Why two records may be the same. Empty when they are not.
fn why(a: &Row, b: &Row) -> Vec<&'static str> {
    let mut out = vec![];
    if !tails(a).is_disjoint(&tails(b)) {
        out.push("phone");
    }
    let name = name_key(a);
    if name.is_empty() || name != name_key(b) {
        return out;
    }
    if a.kind == "company" {
        out.push("name");
        return out;
    }
    let company = a.company.as_ref().is_some_and(|x| b.company.as_ref().is_some_and(|y| x.id == y.id));
    let domain = !work_domains(a).is_disjoint(&work_domains(b));
    let unknown = |r: &Row| r.addresses.is_empty() && r.company.is_none();
    if company || domain || unknown(a) || unknown(b) {
        out.push("name");
        out.extend(company.then_some("company"));
        out.extend(domain.then_some("domain"));
    }
    out
}

/// How many fields a record has a value in.
pub fn fullness(r: &Row) -> usize {
    r.v.values().filter(|v| !v.is_null()).count()
}

/// The one to keep comes first: the fuller one, else the one made first.
pub fn in_order(a: Row, b: Row) -> (Row, Row) {
    let rank = |r: &Row| (std::cmp::Reverse(fullness(r)), r.created_at, r.id);
    if rank(&a) <= rank(&b) { (a, b) } else { (b, a) }
}

pub fn dups(cx: &Cx, c: &Connection, a: &Value) -> Rpc {
    let kind = s(a, "kind");
    if !["contact", "company"].contains(&kind.as_str()) {
        return Err(user("error.merge_kind"));
    }
    let rows = rows::all(cx, c, &kind)?;
    let not: HashSet<(i64, i64)> = db::all(c, "SELECT a, b FROM not_same", [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
    // Only records that share a name or the end of a phone number are held against each other.
    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, r) in rows.iter().enumerate() {
        let name = Some(name_key(r)).filter(|n| !n.is_empty()).map(|n| format!("n{n}"));
        for key in tails(r).into_iter().map(|t| format!("t{t}")).chain(name) {
            groups.entry(key).or_default().push(i);
        }
    }
    let (mut seen, mut found) = (HashSet::new(), vec![]);
    'all: for group in groups.values() {
        for (n, i) in group.iter().enumerate() {
            for j in &group[n + 1..] {
                let (x, y) = (&rows[*i], &rows[*j]);
                if x.sample != y.sample || not.contains(&(x.id.min(y.id), x.id.max(y.id))) || !seen.insert((*i, *j)) {
                    continue;
                }
                let why = why(x, y);
                if !why.is_empty() {
                    found.push((in_order(x.clone(), y.clone()), why));
                }
                if found.len() >= PAIRS {
                    break 'all;
                }
            }
        }
    }
    let both: Vec<Row> = found.iter().flat_map(|((a, b), _)| [a.clone(), b.clone()]).collect();
    let recs = recs(cx, c, both)?;
    let pairs: Vec<Value> = recs.chunks(2).zip(&found).map(|(p, f)| json!({ "a": p[0], "b": p[1], "why": f.1 })).collect();
    Ok(json!({ "pairs": pairs }))
}

/// Living records that values such as `{ name, first, last, email, domain, phone, mobile }` may be about, the surest first, as `Lite`.
pub fn similar(cx: &Cx, c: &Connection, kind: &str, v: &Value) -> Out<Vec<Value>> {
    let text = |k: &str| v[k].as_str().unwrap_or_default().trim();
    let full = full_name(&cx.env.lang, Some(text("last")), Some(text("first"))).unwrap_or_else(|| text("name").to_string());
    let name = if kind == "company" { bare_company(&full) } else { bare(&full) };
    let turned = bare(&format!("{}{}", text("first"), text("last")));
    let address = if kind == "contact" { text("email") } else { text("domain") }.to_lowercase();
    let phones: HashSet<String> = [text("phone"), text("mobile")].iter().filter_map(|p| phone_tail(p)).collect();
    let score = |r: &Row| {
        let own = if r.kind == "company" { bare_company(&r.name) } else { bare(&r.name) };
        let near = |a: &str, b: &str| b.chars().count() >= 2 && a.contains(b);
        match () {
            () if !address.is_empty() && r.addresses.iter().any(|a| a.0 == address) => 4,
            () if !phones.is_disjoint(&tails(r)) => 3,
            () if !name.is_empty() && (own == name || own == turned) => 2,
            () if near(&own, &name) || near(&name, &own) => 1,
            () => 0,
        }
    };
    let mut found: Vec<(i32, Row)> = rows::all(cx, c, kind)?.into_iter().map(|r| (score(&r), r)).filter(|r| r.0 > 0).collect();
    found.sort_by_key(|(n, r)| (-n, r.id));
    let stages = stages(c)?;
    Ok(found.iter().take(10).map(|(_, r)| lite_of(cx, c, r, &stages)).collect())
}
