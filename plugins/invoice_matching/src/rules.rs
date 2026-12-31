//! Reads a document without AI: values beside known labels, and rows where price × quantity gives the amount.
use crate::dates;
use crate::num::{self, Dec, Seen};
use crate::reader::{Doc, Raw};
use crate::tables;
use crate::words;
use std::collections::BTreeMap;

const LABELS: &[(&str, &[&str])] = &[
    ("number", &["invoice no", "invoice number", "invoice #", "invoice nr", "inv no", "no", "청구서 번호", "송장 번호", "인보이스 번호"]),
    ("order_no", &["purchase order no", "purchase order", "p.o. no", "p.o. number", "po number", "po no", "p.o.", "po", "order no", "order number", "your order", "order", "발주 번호", "발주번호", "주문 번호"]),
    ("supplier", &["supplier", "seller", "vendor", "from", "공급사", "공급자"]),
    ("bill_to", &["bill to", "billed to", "invoice to", "sold to", "customer", "받는 회사", "공급받는자"]),
    ("issued", &["invoice date", "date of issue", "issue date", "date", "청구일", "발행일", "작성일"]),
    ("due", &["due date", "payment due", "due", "기한", "지급 기한"]),
    ("terms", &["payment terms", "terms of payment", "terms", "지급 조건", "결제 조건"]),
    ("subtotal", &["subtotal", "sub total", "sub-total", "net amount", "net total", "소계", "공급가액"]),
    ("tax", &["vat", "tax", "gst", "sales tax", "세금", "부가세", "세액"]),
    ("total", &["grand total", "total amount due", "amount due", "total amount", "invoice total", "total due", "total", "합계", "총액", "청구 금액"]),
    ("ship", &["vessel name", "vessel", "ship", "m/v", "선박", "선명", "배"]),
    ("voyage", &["voyage no", "voyage", "voy", "항차"]),
    ("account", &["iban", "account no", "account number", "bank account", "account", "계좌 번호", "계좌번호", "계좌"]),
    ("deliver_to", &["deliver to", "delivery address", "ship to", "납품 주소", "배송지"]),
    ("currency", &["currency", "통화"]),
];
const ORDER_LABELS: &[(&str, &[&str])] = &[("number", &["purchase order no", "purchase order", "p.o. no", "p.o. number", "po number", "po no", "po", "order no", "order number", "order", "no", "발주 번호", "발주번호", "주문 번호"])];
const TITLES: &[&str] = &["invoice", "tax invoice", "commercial invoice", "order", "purchase order", "delivery note", "청구서", "세금계산서", "발주서", "납품서"];
const SIGNS: &[(&str, &str)] = &[("US$", "USD"), ("S$", "SGD"), ("€", "EUR"), ("£", "GBP"), ("₩", "KRW"), ("¥", "JPY"), ("￥", "JPY"), ("$", "USD")];
const CODES: &[&str] = &["USD", "EUR", "JPY", "KRW", "SGD", "GBP", "CNY", "NOK", "DKK", "SEK", "AED", "HKD", "AUD", "CAD", "CHF", "INR", "THB", "MYR", "PLN", "KWD", "BHD", "OMR", "TWD", "VND", "IDR", "PHP", "TRY", "BRL", "ZAR"];

/// Signs that several currencies share.
const SHARED: &[(&str, &[&str])] = &[("$", &["USD", "SGD", "AUD", "CAD", "HKD", "TWD", "BRL"]), ("¥", &["JPY", "CNY"]), ("￥", &["JPY", "CNY"])];

/// Whether only a shared sign stands for `cur` in the text, and `other` goes by the same sign.
pub fn vague(text: &str, cur: &str, other: &str) -> bool {
    let named = text.to_uppercase().split(|c: char| !c.is_ascii_alphabetic()).any(|w| w == cur);
    let signs: Vec<&str> = SHARED.iter().filter(|(_, all)| all.contains(&cur) && all.contains(&other)).map(|(s, _)| *s).collect();
    let own = |(at, s): (usize, &str)| !text[..at].ends_with(|c: char| c.is_ascii_alphabetic()) && signs.contains(&s);
    let bare = signs.iter().any(|s| text.match_indices(s).any(own));
    !named && bare && !SIGNS.iter().any(|(s, c)| *c == cur && !signs.contains(s) && text.contains(s))
}

/// The currency a text names, by its code or its sign.
pub fn currency(text: &str) -> Option<String> {
    let up = text.to_uppercase();
    let code = up.split(|c: char| !c.is_ascii_alphabetic()).find(|w| CODES.contains(w));
    code.map(String::from).or_else(|| SIGNS.iter().find(|(s, _)| text.contains(s)).map(|(_, c)| (*c).to_string()))
}

struct Hit {
    at: usize,
    end: usize,
    field: &'static str,
    colon: bool,
    no: No,
}

/// What a `No` with no longer label around it numbers. One of something else only ends the value before it.
#[derive(PartialEq)]
enum No {
    Paper,
    Bare,
    Other,
}

fn no_of(name: &str, before: &str, doc: Doc) -> No {
    if name != "no" {
        return No::Paper;
    }
    let own: &[&str] = if doc == Doc::Invoice { &["invoice", "inv", "bill", "document", "doc"] } else { &["order", "po", "purchase", "document", "doc"] };
    let near = words::words(before.rsplit(['\t', ':', '：']).next().and_then(|t| t.rsplit("  ").next()).unwrap_or_default());
    match near.as_slice() {
        [] => No::Bare,
        all if all.iter().any(|w| own.contains(&w.as_str())) && all.iter().all(|w| own.contains(&w.as_str()) || ["tax", "commercial", "ref", "reference", "serial"].contains(&w.as_str())) => No::Paper,
        _ => No::Other,
    }
}

/// Where labels stand in one line. A label is at the start of the line or of a column, or has a colon after it.
fn hits(line: &str, doc: Doc) -> Vec<Hit> {
    let low = line.to_lowercase();
    // Lower case may have another length in a few scripts. Then the places would not fit the line.
    if low.len() != line.len() {
        return vec![];
    }
    let mut out: Vec<Hit> = vec![];
    let own = if doc == Doc::Invoice { &[][..] } else { ORDER_LABELS };
    let all = own.iter().chain(LABELS.iter().filter(|(f, _)| doc == Doc::Invoice || !["number", "order_no"].contains(f)));
    for (field, names) in all {
        for name in *names {
            for (at, _) in low.match_indices(name) {
                let (before, end) = (&low[..at], at + name.len());
                let after = &low[end..];
                let free = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
                let column = before.trim().is_empty() || before.ends_with("  ") || before.ends_with('\t');
                let colon = after.trim_start_matches([' ', '.', '#']).starts_with([':', '：']);
                if free(before.chars().last()) && free(after.chars().next()) && (column || colon) {
                    out.push(Hit { at, end, field, colon, no: no_of(name, before, doc) });
                }
            }
        }
    }
    // The longest label where several overlap.
    out.sort_by_key(|h| (h.at, std::cmp::Reverse(h.end)));
    let mut kept: Vec<Hit> = vec![];
    for h in out {
        if kept.last().is_none_or(|k| h.at >= k.end) {
            kept.push(h);
        }
    }
    kept
}

fn fits(field: &str, value: &str) -> bool {
    match field {
        "issued" | "due" => dates::read(value, None).is_some(),
        "subtotal" | "tax" | "total" => num::read(value).is_some(),
        "terms" => dates::terms(value).is_some(),
        "number" | "order_no" | "account" => value.chars().any(|c| c.is_ascii_digit()),
        "currency" => currency(value).is_some(),
        _ => value.chars().any(char::is_alphanumeric),
    }
}

fn head(lines: &[&str], doc: Doc, colon: bool) -> (BTreeMap<String, String>, bool) {
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    let mut numbers: Vec<String> = vec![];
    for (i, line) in lines.iter().enumerate() {
        let found = hits(line, doc);
        for (n, h) in found.iter().enumerate() {
            let cut = |t: &str| t.trim_matches([' ', '\t', ':', '：', '#', '.']).to_string();
            let mut value = cut(&line[h.end..found.get(n + 1).map_or(line.len(), |x| x.at)]);
            if value.is_empty() && found.len() == 1 {
                value = lines.get(i + 1).filter(|l| hits(l, doc).is_empty()).map(|l| cut(l)).unwrap_or_default();
            }
            // A second column on the same line belongs to something else.
            if let Some((first, _)) = value.split_once("  ").filter(|(a, _)| fits(h.field, a)) {
                value = first.trim().to_string();
            }
            if !fits(h.field, &value) || h.no == No::Other || (colon && (!h.colon || h.no == No::Bare)) {
                continue;
            }
            if h.field == "number" && !numbers.iter().any(|x| words::number_key(x) == words::number_key(&value)) {
                numbers.push(value.clone());
            }
            if h.field == "total" || !out.contains_key(h.field) {
                out.insert(h.field.into(), value);
            }
        }
    }
    (out, numbers.len() > 1)
}

struct Token<'a> {
    text: &'a str,
    seen: Option<Seen>,
}

fn is_part(t: &str) -> bool {
    t.len() >= 4 && t.chars().any(|c| c.is_ascii_digit()) && t.chars().any(|c| c.is_ascii_uppercase()) && t.chars().all(|c| c.is_ascii_alphanumeric() || "-/.".contains(c))
}

/// A row that ends in three numbers where one times another is the last.
fn row(line: &str, currency: &str) -> Option<BTreeMap<String, String>> {
    let number = |t: &str| t.starts_with(|c: char| c.is_ascii_digit() || "-(.$€£¥₩".contains(c)).then(|| num::read(t)).flatten();
    let all: Vec<Token> = line.split_whitespace().map(|text| Token { text, seen: number(text) }).collect();
    let at: Vec<usize> = (0..all.len()).filter(|i| all[*i].seen.is_some()).collect();
    let last = &at[at.len().saturating_sub(5)..];
    for (k, amount) in last.iter().enumerate().rev() {
        for (j, b) in last[..k].iter().enumerate().rev() {
            for a in last[..j].iter().rev() {
                let (x, y, z) = (all[*a].seen?, all[*b].seen?, all[*amount].seen?);
                if tables::trio(x, y, z, 0, currency).is_none() {
                    continue;
                }
                // The one with decimals is the price. Alike: the quantity comes first.
                let turned = x.value.scale() > 0 && y.value.scale() == 0;
                let (q, p) = if turned { (*b, *a) } else { (*a, *b) };
                let unit = [q + 1, q.wrapping_sub(1)].into_iter().filter_map(|i| all.get(i)).find(|t| words::is_unit(t.text)).map(|t| t.text).unwrap_or_default();
                let mut text: Vec<&str> = all[..*a].iter().map(|t| t.text).filter(|t| *t != unit).collect();
                // The number of the row itself.
                if text.len() > 1 && text[0].trim_end_matches('.').parse::<u16>().is_ok() {
                    text.remove(0);
                }
                let part = [text.len().saturating_sub(1), 0].into_iter().find(|i| text.len() > 1 && is_part(text[*i])).map(|i| text.remove(i)).unwrap_or_default();
                if !text.iter().any(|t| t.chars().any(char::is_alphabetic)) {
                    return None;
                }
                let pair = |k: &str, v: &str| (k.to_string(), v.to_string());
                return Some(BTreeMap::from([pair("text", &text.join(" ")), pair("part_no", part), pair("qty", all[q].text), pair("unit", unit), pair("price", all[p].text), pair("amount", all[*amount].text)]));
            }
        }
    }
    None
}

/// The first line that is a name and nothing else: the head of a letter.
fn sender(lines: &[&str], doc: Doc, known: &BTreeMap<String, String>) -> Option<String> {
    let name = |l: &&str| {
        let key = words::text_key(l);
        !key.is_empty() && !TITLES.contains(&key.as_str()) && l.chars().count() <= 60 && !l.chars().any(|c| c.is_ascii_digit()) && hits(l, doc).is_empty() && known.get("bill_to").is_none_or(|b| b != l)
    };
    lines.iter().take(6).map(|l| l.trim()).find(name).map(String::from)
}

fn lines_of(text: &str) -> Vec<&str> {
    text.lines().map(str::trim_end).filter(|l| !l.trim().is_empty()).collect()
}

/// Only what stands beside a label. `colon`: only labels with a colon and no bare `No`, which are hardly ever anything else.
pub fn labelled(text: &str, doc: Doc, colon: bool) -> BTreeMap<String, String> {
    head(&lines_of(text), doc, colon).0
}

pub fn read(text: &str, doc: Doc) -> Raw {
    let lines = lines_of(text);
    let (mut head, several) = head(&lines, doc, false);
    if !head.contains_key("supplier")
        && let Some(name) = sender(&lines, doc, &head)
    {
        head.insert("supplier".into(), name);
    }
    let near = |f: &str| head.get(f).and_then(|t| currency(t));
    let cur = near("currency").or_else(|| near("total")).or_else(|| near("subtotal")).or_else(|| currency(text)).unwrap_or_default();
    head.insert("currency".into(), cur.clone());
    let table = tables::lines(&tables::rows(text), &cur).filter(|l| l.iter().any(|(l, _)| l.qty.is_some()));
    let rows = match table {
        Some(found) => found.into_iter().map(|(l, got)| tabled(l, got, &cur, doc)).collect(),
        None if doc == Doc::Note => lines.iter().filter_map(|l| row(l, &cur).or_else(|| counted(l))).collect(),
        None => lines.iter().filter(|l| hits(l, doc).is_empty()).filter_map(|l| row(l, &cur)).collect(),
    };
    Raw { head, lines: rows, several, by: "rules", lent: vec![] }
}

fn tabled(l: crate::model::Line, got: Option<Dec>, cur: &str, doc: Doc) -> BTreeMap<String, String> {
    let dec = |d: Option<Dec>| d.map(|d| d.to_string()).unwrap_or_default();
    let amount = l.net(cur).map(|n| num::money_text(n.into(), cur)).unwrap_or_default();
    // A delivery note may name what came apart from what was ordered.
    let qty = if doc == Doc::Note { got.or(l.qty) } else { l.qty };
    BTreeMap::from([("text", l.text), ("part_no", l.part_no), ("qty", dec(qty)), ("unit", l.unit), ("price", dec(l.price)), ("amount", amount)].map(|(k, v)| (k.to_string(), v)))
}

/// A row of a delivery note: a text, then how many came.
fn counted(line: &str) -> Option<BTreeMap<String, String>> {
    let all: Vec<&str> = line.split_whitespace().collect();
    let at = all.iter().rposition(|t| t.starts_with(|c: char| c.is_ascii_digit()) && num::read(t).is_some())?;
    let mut text = all[..at].to_vec();
    let part = text.iter().rposition(|t| is_part(t)).map(|i| text.remove(i)).unwrap_or_default();
    let unit = all.get(at + 1).filter(|t| words::is_unit(t)).copied().unwrap_or_default();
    text.iter().any(|t| t.chars().any(char::is_alphabetic)).then(|| BTreeMap::from([("text", text.join(" ")), ("part_no", part.into()), ("qty", all[at].into()), ("unit", unit.into())].map(|(k, v)| (k.to_string(), v))))
}
