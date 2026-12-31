//! A table copied from a sheet or a mail: which column is what, and its lines.
use crate::model::{self, Line};
use crate::num::{self, Dec, Seen};
use crate::suppliers;
use crate::words;
use crate::world;
use plugin_kit::App;
use plugin_kit::db::all;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

const TEXT_MAX: usize = 400_000;

/// What columns are called, most telling first. A word only counts when no longer one of another meaning fits better.
const NAMES: &[(&str, &[&str])] = &[
    ("part_no", &["part no", "part number", "part", "item no", "item code", "code", "impa", "부품 번호", "부품번호", "품번", "코드"]),
    ("received", &["received", "qty received", "delivered", "받은 수량", "인수 수량", "납품 수량"]),
    ("qty", &["qty", "quantity", "ordered", "수량", "주문 수량"]),
    ("unit", &["unit", "uom", "단위"]),
    ("price", &["unit price", "price", "rate", "u price", "unit cost", "단가"]),
    ("discount", &["discount", "disc", "할인"]),
    ("amount", &["amount", "total", "line total", "value", "ext price", "net", "금액", "합계"]),
    ("text", &["description", "item", "text", "goods", "name", "article", "particulars", "품명", "내용", "설명", "글", "항목"]),
];
const COST_NAMES: &[(&str, &[&str])] = &[
    ("ship", &["ship", "vessel", "배", "선박"]),
    ("voyage", &["voyage", "voy", "항차"]),
    ("revised", &["revised", "forecast", "updated", "고친 예상"]),
    ("before", &["before", "processed", "actual", "paid", "먼저 처리된 금액", "먼저 처리"]),
    ("first", &["first", "estimate", "estimated", "expected", "budget", "amount", "처음 예상", "예상", "금액"]),
    ("kind", &["kind", "cost", "type", "category", "cost item", "비용 종류", "종류", "비용"]),
];

/// Rows of a table: by tabs when there are any, else by the mark that parts the rows most evenly.
pub fn rows(text: &str) -> Vec<Vec<String>> {
    let mark = if text.contains('\t') { b'\t' } else if text.matches(';').count() > text.matches(',').count() { b';' } else { b',' };
    let mut r = csv::ReaderBuilder::new().has_headers(false).flexible(true).delimiter(mark).from_reader(text.as_bytes());
    let cut = |f: &str| words::flat(f, 500);
    r.records().filter_map(Result::ok).map(|r| r.iter().map(cut).collect::<Vec<_>>()).filter(|r| r.iter().any(|f| !f.is_empty())).collect()
}

fn meaning(head: &str, names: &[(&'static str, &[&str])]) -> &'static str {
    let key = words::text_key(head);
    if key.is_empty() {
        return "";
    }
    if let Some((as_, _)) = names.iter().find(|(_, all)| all.contains(&key.as_str())) {
        return as_;
    }
    let own: Vec<&str> = key.split(' ').collect();
    let has = |n: &str| { let n: Vec<&str> = n.split(' ').collect(); own.windows(n.len()).any(|w| w == n) };
    names.iter().flat_map(|(as_, all)| all.iter().filter(|n| has(n)).map(move |n| (n.len(), *as_))).max_by_key(|(len, _)| *len).map_or("", |(_, as_)| as_)
}

/// Whether the first row names the columns: no number in it, and at least one known name.
fn is_head(row: &[String], names: &[(&'static str, &[&str])]) -> bool {
    row.iter().all(|f| num::read(f).is_none()) && row.iter().any(|f| !meaning(f, names).is_empty())
}

/// The reading of `1,234` that makes price × quantity the amount.
pub fn trio(qty: Seen, price: Seen, amount: Seen, off: i64, currency: &str) -> Option<(Dec, Dec, i64)> {
    let ways = |s: Seen| std::iter::once(s.value).chain(s.other);
    for (q, p, a) in ways(qty).flat_map(|q| ways(price).flat_map(move |p| ways(amount).map(move |a| (q, p, a)))) {
        let Some(minor) = num::money(Seen { value: a, other: None }, currency) else { continue };
        let Some(product) = model::product(Some(p), Some(q), Some(off), currency) else { continue };
        if num::money_dec((i128::from(product) - i128::from(minor)).abs(), currency) <= num::slack(Some(p), Some(q)) {
            return Some((q, p, minor));
        }
    }
    None
}

/// As `trio` has it. When nothing fits, each number as it reads on its own.
pub fn fitting(qty: Option<Seen>, price: Option<Seen>, amount: Option<Seen>, discount: Option<Seen>, currency: &str) -> (Option<Dec>, Option<Dec>, Option<i64>) {
    let off = discount.and_then(|d| num::money(d, currency)).unwrap_or(0);
    if let (Some(q), Some(p), Some(a)) = (qty, price, amount)
        && let Some((q, p, a)) = trio(q, p, a, off, currency)
    {
        return (Some(q), Some(p), Some(a));
    }
    (qty.map(|s| s.value), price.map(|s| s.value), amount.and_then(|a| num::money(a, currency)))
}

fn line(row: &[String], columns: &[String], currency: &str) -> Option<(Line, Option<Dec>)> {
    let get = |as_: &str| columns.iter().zip(row).filter(|(c, _)| *c == as_).map(|(_, f)| f.as_str()).collect::<Vec<_>>().join(" ").trim().to_string();
    let n = |as_: &str| num::read(&get(as_));
    let (qty, price, amount) = fitting(n("qty"), n("price"), n("amount"), n("discount"), currency);
    let mut l = Line {
        text: get("text"), part_no: words::clip(&get("part_no"), 60), qty: qty.and_then(num::qty), unit: words::clip(&get("unit"), 20), price: price.and_then(num::price),
        discount: n("discount").and_then(|d| num::money(d, currency)), amount, ..Line::default()
    };
    l.amount = l.net(currency);
    (!l.text.is_empty() || !l.part_no.is_empty() || l.amount.is_some()).then_some((l, n("received").and_then(|d| num::qty(d.value))))
}

pub fn line_json(l: &Line, received: Option<Dec>, currency: &str) -> Value {
    let dec = |d: Option<Dec>| d.map(|d| d.to_string());
    let money = |n: Option<i64>| n.map(|n| num::money_text(n.into(), currency));
    json!({ "text": l.text, "part_no": l.part_no, "qty": dec(l.qty), "unit": l.unit, "price": dec(l.price), "discount": money(l.discount), "amount": money(l.net(currency)), "received": dec(received) })
}

/// The lines of a table whose first row names its columns.
pub fn lines(rows: &[Vec<String>], currency: &str) -> Option<Vec<(Line, Option<Dec>)>> {
    let at = rows.iter().take(40).position(|r| is_head(r, NAMES) && r.iter().filter(|f| !meaning(f, NAMES).is_empty()).count() >= 2)?;
    let columns: Vec<String> = rows[at].iter().map(|f| meaning(f, NAMES).to_string()).collect();
    let named = |r: &&Vec<String>| {
        let first = r.iter().find(|f| !f.is_empty()).map(|f| words::text_key(f)).unwrap_or_default();
        !["subtotal", "sub total", "total", "grand total", "vat", "tax", "소계", "세금", "합계", "부가세"].contains(&first.as_str())
    };
    Some(rows[at + 1..].iter().filter(named).filter_map(|r| line(r, &columns, currency)).take(model::LINES_MAX).collect())
}

pub fn read(app: &App, args: &Value) -> Rpc {
    let text = args["text"].as_str().unwrap_or_default();
    if text.trim().is_empty() {
        return Err(user("error.nothing"));
    }
    if text.len() > TEXT_MAX {
        return Err(user("error.too_long"));
    }
    let c = app.db()?;
    let cost = args["kind"] == "cost";
    let names = if cost { COST_NAMES } else { NAMES };
    let currency = if cost { world::limits(&c)?.base } else { suppliers::currency(&s(args, "currency"))? };
    let mut rows = rows(text);
    let width = rows.iter().map(Vec::len).max().unwrap_or(0).min(40);
    let head = rows.first().filter(|r| is_head(r, names)).cloned();
    if head.is_some() {
        rows.remove(0);
    }
    let named = |i: usize| head.as_ref().and_then(|h| h.get(i)).map_or("", |f| meaning(f, names));
    let chosen = args["columns"].as_array();
    let mut columns: Vec<String> = vec![];
    for i in 0..width {
        let as_ = match chosen {
            Some(all) => all.get(i).and_then(Value::as_str).filter(|a| names.iter().any(|(n, _)| n == a)).unwrap_or_default(),
            // A second column of the same name is left to the person.
            None => Some(named(i)).filter(|a| !columns.iter().any(|c| c == a)).unwrap_or_default(),
        };
        columns.push(as_.to_string());
    }
    let has = |a: &str| columns.iter().any(|c| c == a);
    let enough = if cost { has("ship") && has("kind") && (has("first") || has("revised")) } else { (has("text") || has("part_no")) && (has("amount") || has("price") || has("qty")) };
    let most = if cost { 1000 } else { model::LINES_MAX };
    if rows.len() > most {
        return Err(user("error.too_many_lines"));
    }
    let lines: Vec<Value> = if !enough {
        vec![]
    } else if cost {
        let kinds = kinds(app)?;
        rows.iter().map(|r| cost_line(r, &columns, &kinds, &currency)).collect()
    } else {
        rows.iter().filter_map(|r| line(r, &columns, &currency)).map(|(l, got)| line_json(&l, got, &currency)).collect()
    };
    let shown: Vec<Value> = columns.iter().enumerate().map(|(i, a)| json!({ "i": i, "head": head.as_ref().and_then(|h| h.get(i)).cloned().unwrap_or_default(), "as": a })).collect();
    let first: Vec<Vec<String>> = rows.iter().take(5).map(|r| (0..width).map(|i| r.get(i).cloned().unwrap_or_default()).collect()).collect();
    Ok(json!({ "columns": shown, "rows": first, "lines": lines, "ask": chosen.is_none() && !enough }))
}

/// Kinds of cost by what people call them: the key, the name in every language, and their own.
fn kinds(app: &App) -> Out<HashMap<String, String>> {
    let texts = app.env().texts;
    let mut out = HashMap::new();
    for k in model::KINDS {
        out.insert(k.to_string(), k.to_string());
        for lang in plugin_kit::LANGS {
            out.insert(words::text_key(&texts.t(lang, &format!("kind.{k}"), &[])), k.to_string());
        }
    }
    for (key, name) in all(&app.db()?, "SELECT key, name FROM kinds", [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        out.insert(words::text_key(&name), key.clone());
        out.insert(key.clone(), key);
    }
    Ok(out)
}

fn cost_line(row: &[String], columns: &[String], kinds: &HashMap<String, String>, base: &str) -> Value {
    let get = |as_: &str| columns.iter().zip(row).find(|(c, _)| *c == as_).map(|(_, f)| f.clone()).unwrap_or_default();
    let money = |as_: &str| num::read(&get(as_)).and_then(|s| num::money(s, base)).map(|n| num::money_text(n.into(), base));
    let kind = get("kind");
    let key = kinds.get(&words::text_key(&kind)).or_else(|| kinds.get(&kind.to_lowercase())).cloned().unwrap_or_default();
    json!({ "ship": get("ship"), "voyage": get("voyage"), "kind": key, "kind_text": kind, "first": money("first"), "revised": money("revised"), "before": money("before") })
}
