//! Card statements: bringing them in, tying cancellations to what they cancel, and turning lines into expenses. Tables of expenses
//! come in the same way.
use crate::app::{Act, App, Env, Log};
use crate::expenses::{self, clip};
use crate::model::{self, Data, Expense, Line, METHODS};
use crate::rpc::{Out, Rpc, user};
use crate::{ask, dates, money, rates, receipts, setup, state, table, words};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const ROWS_MAX: usize = 500;
/// Rates by currency and day.
type Rates = HashMap<(String, String), String>;

// ---------- reading a table ----------

/// Rows for the model: long numbers of cards are left out, and so is whatever is known to be a name of a person.
fn for_model(rows: &[Vec<String>], map: &[String]) -> Vec<Vec<String>> {
    let hide = |(i, t): (usize, &String)| {
        let digits = t.chars().filter(char::is_ascii_digit).count();
        let is_card = digits >= 12 || t.contains("**") || map.get(i).is_some_and(|m| m == "last4");
        if map.get(i).is_some_and(|m| m == "person") {
            "(name)".to_string()
        } else if is_card {
            t.chars().map(|c| if c.is_ascii_digit() { '*' } else { c }).take(40).collect()
        } else {
            clip(t, 80)
        }
    };
    rows.iter().take(5).map(|r| r.iter().enumerate().map(hide).collect()).collect()
}

fn asked(app: &App, titles: &[String], rows: &[Vec<String>], map: &[String]) -> Option<Vec<String>> {
    let titles_short: Vec<String> = titles.iter().map(|t| clip(t, 80)).collect();
    ask::columns(app, &titles_short, &for_model(rows, map)).filter(|m| m.len() == titles.len())
}

pub fn read(app: &App, args: &Value) -> Rpc {
    let sheet = match args["text"].as_str() {
        Some(text) => table::paste(text)?,
        None => {
            let (name, bytes) = receipts::take_file(&app.env(), args, receipts::FILE_MAX)?;
            table::read(&name, &bytes, args["sheet"].as_str())?
        }
    };
    if sheet.rows.len() > ROWS_MAX {
        return Err(user("error.rows_many"));
    }
    let by_rules = by_rules(app, &sheet.titles, &sheet.rows);
    let enough = ["shop", "date", "amount"].iter().all(|k| by_rules.iter().any(|m| m == k));
    let by_model = if enough { None } else { asked(app, &sheet.titles, &sheet.rows, &by_rules) };
    Ok(json!({ "sheets": sheet.sheets, "sheet": sheet.sheet, "titles": sheet.titles, "by": if by_model.is_some() { "model" } else { "rules" },
        "map": by_model.unwrap_or(by_rules), "rows": sheet.rows }))
}

const COLUMNS: [&str; 21] = [
    "shop", "date", "time", "currency", "amount", "vat", "method", "memo", "refund", "last4", "approval_no", "biz_no", "kind", "issuer", "supply", "service", "address", "deductible",
    "remark", "card_kind", "person",
];

/// The rules, and the plugin's own column names in any of its languages: a table it exported comes back whole.
fn by_rules(app: &App, titles: &[String], rows: &[Vec<String>]) -> Vec<String> {
    let texts = app.env().texts;
    let mut map = table::columns(titles, rows);
    for (n, title) in titles.iter().enumerate() {
        let title = title.trim().to_lowercase();
        let own = COLUMNS.iter().find(|c| crate::LANGS.iter().any(|l| texts.t(l, &format!("col.{c}"), &[]).to_lowercase() == title));
        if let (true, Some(own)) = (map[n].is_empty(), own)
            && !map.iter().any(|m| m == own)
        {
            map[n] = own.to_string();
        }
    }
    map
}

pub fn columns(app: &App, args: &Value) -> Rpc {
    let texts = |v: &Value| v.as_array().into_iter().flatten().take(80).map(|t| t.as_str().unwrap_or_default().to_string()).collect::<Vec<_>>();
    let titles = texts(&args["titles"]);
    let rows: Vec<Vec<String>> = args["rows"].as_array().into_iter().flatten().take(ROWS_MAX).map(texts).collect();
    let by_rules = by_rules(app, &titles, &rows);
    let by_model = asked(app, &titles, &rows, &by_rules);
    Ok(json!({ "by": if by_model.is_some() { "model" } else { "rules" }, "map": by_model.unwrap_or(by_rules) }))
}

// ---------- from texts to values ----------

/// One row of the table as values, and what is wrong with it.
#[derive(Default)]
struct Row {
    n: usize,
    errors: Vec<(&'static str, &'static str)>,
    line: Line,
    /// The fields of an expense, as `expense.save` has them.
    expense: Value,
    person: String,
    card_kind: Option<&'static str>,
}

fn currency_of(text: &str, base: &str) -> Option<String> {
    let t = text.trim().to_uppercase();
    let code = match t.as_str() {
        "" => base,
        "원" | "₩" | "￦" | "WON" => "KRW",
        "$" | "US$" | "달러" | "DOLLAR" => "USD",
        "€" | "유로" | "EURO" => "EUR",
        "¥" | "円" | "엔" => "JPY",
        "元" | "위안" | "人民币" | "RMB" => "CNY",
        "£" => "GBP",
        "R$" => "BRL",
        other => other,
    };
    money::digits(code).map(|_| code.to_string())
}

fn has_any(text: &str, all: &[&str]) -> bool {
    let t = words::fold(text);
    all.iter().any(|w| t.contains(&words::fold(w)))
}

const CANCELED: [&str; 11] = ["취소", "환불", "cancel", "refund", "取消", "キャンセル", "annul", "rembours", "anulad", "estorn", "reembols"];
const NO_TAX: [&str; 12] = ["간이", "면세", "불공제", "tax exempt", "tax-free", "not deduct", "免税", "免稅", "控除対象外", "exento", "exonere", "isento"];

/// Whether the tax can be taken back, when the statement says it.
fn deductible(text: &str, remark: &str) -> Option<bool> {
    let is_word = |all: &[&str]| all.iter().any(|w| words::fold(text.trim()) == words::fold(w));
    if has_any(text, &NO_TAX) || has_any(remark, &NO_TAX) || is_word(&["n", "no", "x", "아니요", "いいえ", "不可", "否", "non", "nao"]) {
        return Some(false);
    }
    (has_any(text, &["공제", "deduct", "控除", "抵扣"]) || is_word(&["y", "yes", "o", "예", "はい", "可", "是", "si", "oui", "sim"])).then_some(true)
}

fn card_kind(env: &Env, text: &str) -> Option<&'static str> {
    if text.trim().is_empty() {
        return None;
    }
    match method_of(env, text) {
        Some("personal_corp" | "personal_card") => Some("personal_corp"),
        Some("corp") => Some("corp"),
        _ if has_any(text, &["개인", "personal", "個人", "个人", "pessoal", "personnel"]) => Some("personal_corp"),
        _ => Some("corp"),
    }
}

fn method_of(env: &Env, text: &str) -> Option<&'static str> {
    let t = words::fold(text.trim());
    if t.is_empty() {
        return None;
    }
    let labels = METHODS.iter().find(|m| t == **m || crate::LANGS.iter().any(|l| words::fold(&env.texts.t(l, &format!("method.{m}"), &[])) == t));
    labels.copied().or_else(|| match () {
        _ if has_any(&t, &["현금", "cash", "現金", "现金", "efectivo", "especes", "dinheiro"]) => Some("cash"),
        _ if has_any(&t, &["개인형"]) => Some("personal_corp"),
        _ if has_any(&t, &["법인", "corporate", "company card", "法人", "公司卡"]) => Some("corp"),
        _ if has_any(&t, &["개인", "personal", "個人", "个人"]) => Some("personal_card"),
        _ => None,
    })
}

fn yes(text: &str) -> Option<bool> {
    let t = words::fold(text.trim());
    let is = |all: &[&str]| all.iter().any(|w| words::fold(w) == t);
    if is(&["y", "yes", "o", "true", "1", "예", "네", "환급", "on", "はい", "○", "是", "si", "oui", "sim", "v", "✓"]) {
        return Some(true);
    }
    is(&["n", "no", "x", "false", "0", "아니요", "아니오", "off", "いいえ", "×", "否", "non", "nao"]).then_some(false)
}

fn row_of(env: &Env, d: &Data, n: usize, v: &Value, cards: bool) -> Row {
    let text = |k: &str| match &v[k] {
        Value::String(t) => t.trim().to_string(),
        Value::Null => String::new(),
        other => other.to_string(),
    };
    let mut r = Row { n, person: clip(&text("person"), 40), card_kind: card_kind(env, &text("card_kind")), ..Row::default() };
    let mut wrong: Vec<(&'static str, &'static str)> = vec![];
    let l = &mut r.line;
    l.shop = clip(&text("shop"), expenses::SHOP_MAX);
    if l.shop.is_empty() {
        wrong.push(("shop", "error.need_shop"));
    }
    let date = text("date");
    match table::date(&date, &env.lang, &d.today) {
        Some(day) => l.date = day,
        None => wrong.push(("date", if date.is_empty() { "error.need_date" } else { "error.bad_date" })),
    }
    let time = text("time");
    if !time.is_empty() {
        match table::time(&time) {
            Some(t) => l.time = t,
            None => wrong.push(("time", "error.bad_time")),
        }
    } else if date.contains(':') {
        l.time = table::time(&date).unwrap_or_default();
    }
    let signs = currencies_of_sign(&text("amount"));
    match currency_of(&text("currency"), &d.base) {
        Some(c) if signs.is_empty() || signs.contains(&c.as_str()) => l.currency = c,
        Some(_) if text("currency").is_empty() => l.currency = signs[0].into(),
        Some(c) => {
            wrong.push(("currency", "error.currency_sign"));
            l.currency = c;
        }
        None => {
            wrong.push(("currency", "error.bad_currency"));
            l.currency = d.base.clone();
        }
    }
    let digits = money::digits(&l.currency).unwrap_or(2);
    let mut amount = |k: &'static str| {
        let t = text(k);
        let n = table::money(&t, digits).filter(|n| n.unsigned_abs() <= money::MOST.unsigned_abs());
        if n.is_none() && !t.is_empty() {
            wrong.push((k, "error.bad_amount"));
        }
        n
    };
    let (total, supply, vat, service) = (amount("amount"), amount("supply"), amount("vat"), amount("service"));
    let total = total.or_else(|| text("amount").is_empty().then(|| Some(supply? + vat.unwrap_or(0) + service.unwrap_or(0))).flatten());
    match total {
        Some(0) => wrong.push(("amount", "error.bad_amount")),
        Some(n) if n < 0 && !cards => wrong.push(("amount", "error.negative")),
        Some(n) => l.total = n,
        None if text("amount").is_empty() => wrong.push(("amount", "error.need_amount")),
        None => {}
    }
    if vat.is_some_and(|v| v.unsigned_abs() > l.total.unsigned_abs()) && l.total != 0 {
        wrong.push(("vat", "error.vat_over"));
    }
    l.vat = vat.unwrap_or(0);
    l.supply = supply;
    l.service = service.unwrap_or(0);
    l.last4 = table::last4(&text("last4")).unwrap_or_default();
    l.approval_no = clip(&text("approval_no"), 40);
    l.biz_no = clip(&text("biz_no"), 40);
    l.kind = clip(&text("kind"), 100);
    l.address = clip(&text("address"), 200);
    l.issuer = clip(&text("issuer"), 40);
    l.remark = clip(&text("remark"), 200);
    if cards {
        l.deductible = deductible(&text("deductible"), &l.remark);
        if has_any(&l.remark, &CANCELED) || l.total < 0 {
            l.total = -l.total.abs();
            l.vat = -l.vat.abs();
            l.supply = l.supply.map(|s| -s.abs());
            l.service = -l.service.abs();
        }
        r.errors = wrong;
        return r;
    }
    let method = text("method");
    let known = method_of(env, &method);
    if known.is_none() {
        wrong.push(("method", if method.is_empty() { "error.need_method" } else { "error.bad_method" }));
    }
    let memo = text("memo");
    if expenses::long(&memo, expenses::MEMO_MAX) {
        wrong.push(("memo", "error.long_memo"));
    }
    if l.vat < 0 {
        wrong.push(("vat", "error.negative"));
    }
    let mut e = json!({ "shop": l.shop, "date": l.date, "time": l.time, "currency": l.currency, "amount": l.total, "method": known.unwrap_or("cash"), "memo": memo,
        "last4": l.last4, "biz_no": l.biz_no, "kind": l.kind, "address": l.address });
    if let Some(v) = vat {
        e["vat"] = json!(v);
        e["vat_manual"] = json!(true);
    }
    if let Some(v) = yes(&text("refund")) {
        e["refund"] = json!(v);
    }
    r.expense = e;
    r.errors = wrong;
    r
}

/// What makes two lines the same one. `nth` tells apart lines of one file that are alike in everything.
fn key_of(l: &Line, nth: i64) -> String {
    if l.approval_no.is_empty() {
        return format!("n|{}|{}|{}|{}|{}|{nth}", l.last4, l.date, l.time, words::tidy(&l.shop), l.total);
    }
    if l.total > 0 {
        return format!("a|{}|{}|+", l.last4, l.approval_no);
    }
    // One payment can be cancelled in several parts under one number.
    format!("a|{}|{}|-|{}|{}|{}|{nth}", l.last4, l.approval_no, l.date, l.time, l.total)
}

/// Marks the rows that are there already, and counts alike ones.
fn known_rows(d: &Data, rows: &mut [Row]) -> HashSet<usize> {
    let mut seen: HashSet<String> = d.lines.iter().map(|l| key_of(l, l.nth)).collect();
    let mut nths: HashMap<String, i64> = HashMap::new();
    let mut out = HashSet::new();
    for r in rows {
        let nth = nths.entry(key_of(&r.line, 0)).or_default();
        *nth += 1;
        r.line.nth = *nth;
        if !seen.insert(key_of(&r.line, *nth)) {
            out.insert(r.n);
        }
    }
    out
}

struct Table {
    rows: Vec<Row>,
    known: HashSet<usize>,
    rates: Rates,
    cards: bool,
}

fn table_of(app: &App, args: &Value) -> Out<Table> {
    let cards = args["to"] != "expenses";
    let env = app.env();
    let d = app.read(|a| a.data())?;
    let given: Vec<(usize, &Value)> = args["rows"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter(|(_, r)| r.as_object().is_some_and(|o| o.values().any(|v| !v.is_null() && v.as_str().is_none_or(|t| !t.trim().is_empty()))))
        .collect();
    if given.len() > ROWS_MAX {
        return Err(user("error.rows_many"));
    }
    if given.is_empty() {
        return Err(user("error.nothing"));
    }
    let mut rows: Vec<Row> = given.iter().map(|(n, v)| row_of(&env, &d, *n, v, cards)).collect();
    let mut rates = Rates::new();
    if !cards {
        let abroad = rows.iter().filter(|r| r.errors.is_empty() && r.line.currency != d.base).map(|r| (r.line.currency.clone(), r.line.date.clone()));
        rates = rates::of_days(app, abroad.collect::<Vec<_>>())?;
        for r in rows.iter_mut().filter(|r| r.errors.is_empty() && r.line.currency != d.base) {
            match rates.get(&(r.line.currency.clone(), r.line.date.clone())) {
                Some(rate) => r.expense["rate"] = json!(rate),
                None => r.errors.push(("currency", "error.need_rate")),
            }
        }
    }
    let known = if cards { known_rows(&d, &mut rows) } else { HashSet::new() };
    Ok(Table { rows, known, rates, cards })
}

pub fn check(app: &App, args: &Value) -> Rpc {
    let t = table_of(app, args)?;
    let base = app.read(|a| Ok(a.data()?.base))?;
    let errors: Vec<Value> = t.rows.iter().flat_map(|r| r.errors.iter().map(|(field, key)| json!({ "row": r.n, "field": field, "key": key }))).collect();
    let in_books = |l: &Line| match t.rates.get(&(l.currency.clone(), l.date.clone())) {
        Some(rate) => money::exchange(l.total, &l.currency, rate, &base).unwrap_or(0),
        None if l.currency == base => l.total,
        None => 0,
    };
    let shown: Vec<Value> = t.rows.iter().map(|r| json!({ "row": r.n, "date": r.line.date, "time": r.line.time, "amount": r.line.total, "currency": r.line.currency, "known": t.known.contains(&r.n) })).collect();
    Ok(json!({ "errors": errors, "count": t.rows.len(), "known": t.known.len(), "shown": shown, "total": t.rows.iter().filter(|r| !t.known.contains(&r.n)).map(|r| in_books(&r.line)).sum::<i64>() }))
}

pub fn save(app: &App, who: &'static str, args: &Value) -> Rpc {
    let t = table_of(app, args)?;
    if t.rows.iter().any(|r| !r.errors.is_empty()) {
        return Err(user("error.table_wrong"));
    }
    app.act(who, move |a| if t.cards { save_lines(a, t.rows) } else { save_expenses(a, t.rows) })
}

fn person_named(a: &Act<'_>, d: &Data, name: &str, made: &mut HashMap<String, i64>) -> Out<Option<i64>> {
    if name.is_empty() {
        return Ok(None);
    }
    if let Some(p) = d.people.iter().find(|p| p.name == name && !p.hidden) {
        return Ok(Some(p.id));
    }
    if let Some(id) = made.get(name) {
        return Ok(Some(*id));
    }
    let id = setup::person_save(a, &json!({ "name": name }))?["id"].as_i64();
    made.extend(id.map(|id| (name.to_string(), id)));
    Ok(id)
}

fn save_lines(a: &Act<'_>, mut rows: Vec<Row>) -> Rpc {
    let d = a.data()?;
    // Counted again here: another window may have taken the same file in since.
    let known = known_rows(&d, &mut rows);
    let mut made = HashMap::new();
    let mut added = 0;
    for r in rows.iter_mut().filter(|r| !known.contains(&r.n)) {
        r.line.add(a.c, a.now)?;
        added += 1;
        let person = person_named(a, &d, &r.person, &mut made)?;
        if !r.line.last4.is_empty() && (d.card(&r.line.last4).is_none() || person.is_some() || r.card_kind.is_some()) {
            let mut card = json!({ "last4": r.line.last4 });
            if d.card(&r.line.last4).is_none_or(|c| c.name.is_empty()) && !r.line.issuer.is_empty() {
                card["name"] = json!(r.line.issuer);
            }
            if let Some(kind) = r.card_kind {
                card["kind"] = json!(kind);
            }
            if let Some(person) = person {
                card["person"] = json!(person);
            }
            setup::wallet_save(a, &card)?;
        }
    }
    let changed = tie_cancels(a)?;
    Ok(json!({ "added": added, "known": known.len(), "changed": changed.0, "trashed": changed.1 }))
}

fn save_expenses(a: &Act<'_>, rows: Vec<Row>) -> Rpc {
    let d = a.data()?;
    let mut made = HashMap::new();
    let mut ids = vec![];
    let people = rows.iter().map(|r| person_named(a, &d, &r.person, &mut made)).collect::<Out<Vec<_>>>()?;
    let d = a.data()?;
    for (r, person) in rows.iter().zip(people) {
        let mut args = r.expense.clone();
        args["person"] = json!(person);
        let mut e = expenses::fresh(&d, &args)?;
        e.source = if a.who == "ai" { "ai" } else { "table" }.into();
        e.approval_no = r.line.approval_no.clone();
        ids.push(expenses::add(a, &d, e)?);
    }
    Ok(json!({ "added": ids.len(), "known": 0, "ids": ids }))
}

// ---------- cancellations ----------

/// The payment a cancellation belongs to: the same approval number, else the nearest earlier one of the card at that shop with enough left.
fn canceled_by<'a>(d: &'a Data, left: &HashMap<i64, i64>, c: &Line) -> Option<&'a Line> {
    let fits = |l: &&Line| l.total > 0 && l.currency == c.currency && left.get(&l.id).copied().unwrap_or(0) >= -c.total;
    let by_number = d.lines.iter().filter(fits).find(|l| !c.approval_no.is_empty() && l.approval_no == c.approval_no && l.last4 == c.last4);
    by_number.or_else(|| {
        let earlier = |l: &&Line| (l.date.as_str() < c.date.as_str()) || (l.date == c.date && (l.time.is_empty() || c.time.is_empty() || l.time <= c.time));
        d.lines.iter().filter(fits).filter(|l| l.last4 == c.last4).filter(earlier).filter(|l| words::alike(&l.shop, &c.shop)).max_by_key(|l| (&l.date, &l.time, l.id))
    })
}

/// Ties every cancellation that has no payment yet. Gives how many expenses followed, and how many went to the trash.
fn tie_cancels(a: &Act<'_>) -> Out<(usize, usize)> {
    let d = a.data()?;
    let mut left: HashMap<i64, i64> = d.lines.iter().filter(|l| l.total > 0).map(|l| (l.id, l.total)).collect();
    for l in &d.lines {
        if let Some(of) = l.cancels.and_then(|of| left.get_mut(&of)) {
            *of += l.total;
        }
    }
    let mut free: Vec<&Line> = d.lines.iter().filter(|l| l.total < 0 && l.cancels.is_none()).collect();
    free.sort_by_key(|l| (&l.date, &l.time, l.id));
    let mut touched = vec![];
    for c in free {
        let Some(of) = canceled_by(&d, &left, c) else { continue };
        let vat = if c.vat == 0 { -money::portion(of.vat, -c.total, of.total) } else { c.vat };
        a.c.execute("UPDATE card_lines SET cancels = ?2, vat = ?3, rev = rev + 1, updated_at = ?4 WHERE id = ?1", (c.id, of.id, vat, a.now))?;
        *left.entry(of.id).or_default() += c.total;
        if !touched.contains(&of.id) {
            touched.push(of.id);
        }
    }
    let (mut changed, mut trashed) = (0, 0);
    if touched.is_empty() {
        return Ok((0, 0));
    }
    let d = a.data()?;
    let by_rule = Act { who: "rule", today: a.today.clone(), gone: a.gone.clone(), ..*a };
    for id in touched {
        let all: Vec<&Expense> = d.expenses.iter().filter(|e| e.card_line == Some(id) && e.trashed_at.is_none()).collect();
        let Some(line) = d.line(id) else { continue };
        let undone: Vec<&Line> = d.lines.iter().filter(|l| l.cancels == Some(id)).collect();
        let (total, vat) = state::left(line, &undone);
        for old in &all {
            let mut e = (*old).clone();
            // Of a payment that was split nobody can tell which part was cancelled.
            if all.len() > 1 || !d.is_open(old) || (e.currency != d.base && total > 0 && e.rate.is_none()) {
                e.note("card_canceled");
                expenses::update(&by_rule, &d, old, e, &["notes"])?;
                continue;
            }
            if total == 0 {
                e.note("card_canceled");
                expenses::into_trash(&by_rule, &e)?;
                trashed += 1;
                continue;
            }
            e.amount = total;
            e.vat = if e.currency == d.base && line.deductible != Some(false) { vat } else { 0 };
            e.base = if e.currency == d.base { total } else { e.rate.as_ref().and_then(|r| money::exchange(total, &e.currency, r, &d.base)).unwrap_or(e.base).max(1) };
            e.refund_manual = None;
            e.share_equally();
            e.note("partial_cancel");
            expenses::update(&by_rule, &d, old, e, &["notes"])?;
            changed += 1;
        }
    }
    Ok((changed, trashed))
}

/// The currencies a sign in an amount can stand for, the likeliest first.
fn currencies_of_sign(amount: &str) -> &'static [&'static str] {
    match amount.chars().find(|c| "$€£¥￥₩￦₫฿₹₱₺₪".contains(*c)) {
        Some('$') => &["USD", "AUD", "BRL", "CAD", "CLP", "COP", "HKD", "MXN", "NZD", "SGD", "TWD"],
        Some('€') => &["EUR"],
        Some('£') => &["GBP"],
        Some('¥' | '￥') => &["JPY", "CNY"],
        Some('₩' | '￦') => &["KRW"],
        Some('₫') => &["VND"],
        Some('฿') => &["THB"],
        Some('₹') => &["INR"],
        Some('₱') => &["PHP"],
        Some('₺') => &["TRY"],
        Some('₪') => &["ILS"],
        _ => &[],
    }
}

// ---------- into expenses ----------

/// What is left of a line that is no expense yet.
pub fn open_left(d: &Data, l: &Line) -> Option<(i64, i64)> {
    if l.total <= 0 || l.cancels.is_some() || d.expenses.iter().any(|e| e.card_line == Some(l.id)) {
        return None;
    }
    let undone: Vec<&Line> = d.lines.iter().filter(|c| c.cancels == Some(l.id)).collect();
    Some(state::left(l, &undone)).filter(|(total, _)| *total > 0)
}

/// Makes the expense of a line. `None` when it cannot be one, or its rate is missing.
pub fn into_expense(a: &Act<'_>, d: &Data, l: &Line, category: Option<i64>, person: Option<i64>, rates: &Rates) -> Out<Option<i64>> {
    let Some((amount, vat)) = open_left(d, l) else { return Ok(None) };
    let card = d.card(&l.last4);
    let mut e = Expense {
        amount,
        base: amount,
        currency: l.currency.clone(),
        vat: if l.currency == d.base && l.deductible != Some(false) { vat } else { 0 },
        vat_manual: true,
        shop: l.shop.clone(),
        biz_no: l.biz_no.clone(),
        kind: l.kind.clone(),
        address: l.address.clone(),
        date: l.date.clone(),
        time: l.time.clone(),
        method: card.map_or("personal_corp", |c| c.kind.as_str()).into(),
        last4: l.last4.clone(),
        approval_no: l.approval_no.clone(),
        person: person.or(card.and_then(|c| c.person)).unwrap_or_else(|| d.me()),
        category,
        card_line: Some(l.id),
        source: "card".into(),
        sample: l.sample,
        ..expenses::blank(d)
    };
    e.refund = model::own_money(&e.method);
    e.attendees = vec![(e.person, amount)];
    if l.currency != d.base {
        let rate = rates.get(&(l.currency.clone(), l.date.clone())).cloned().or(rates::kept(a.c, &l.currency, &d.base, &l.date)?.map(|r| r.0));
        let Some((rate, base)) = rate.and_then(|r| Some((r.clone(), money::exchange(amount, &l.currency, &r, &d.base).filter(|n| *n > 0)?))) else { return Ok(None) };
        e.rate = Some(rate);
        e.base = base;
    }
    let id = expenses::add(a, d, e)?;
    if !l.receipt.is_empty() {
        expenses::attach(a, id, std::slice::from_ref(&l.receipt))?;
    }
    Ok(Some(id))
}

/// Rates for the lines that are in another currency.
pub fn rates_for(app: &App, ids: &[i64]) -> Out<Rates> {
    let d = app.read(|a| a.data())?;
    rates::of_days(app, ids.iter().filter_map(|id| d.line(*id)).filter(|l| l.currency != d.base).map(|l| (l.currency.clone(), l.date.clone())).collect::<Vec<_>>())
}

pub fn convert(app: &App, who: &'static str, args: &Value) -> Rpc {
    let ids = model::ids(args, "ids");
    if ids.is_empty() {
        return Err(user("error.nothing"));
    }
    let rates = rates_for(app, &ids)?;
    app.act(who, |a| {
        let d = a.data()?;
        let category = args["category"].as_i64();
        let person = args["person"].as_i64();
        if person.is_some_and(|p| d.person(p).is_none()) {
            return Err(user("error.gone"));
        }
        if let Some(id) = category {
            let c = d.category(id).ok_or_else(|| user("error.gone"))?;
            if !d.is_on(c) {
                return Err(user("error.category_off"));
            }
            let no_memo = |l: &Line| d.rule_for(&l.shop).is_none_or(|r| r.memo.is_empty());
            if c.need_memo && ids.iter().filter_map(|id| d.line(*id)).any(no_memo) {
                return Err(user("error.need_memo"));
            }
        }
        let mut made = vec![];
        for l in ids.iter().filter_map(|id| d.line(*id)) {
            made.extend(into_expense(a, &d, l, category, person, &rates)?);
        }
        Ok(json!({ "skipped": ids.len() - made.len(), "ids": made }))
    })
}

pub fn delete(a: &Act<'_>, args: &Value) -> Rpc {
    let d = a.data()?;
    let ids = model::ids(args, "ids");
    let mut n = 0;
    for l in ids.iter().filter_map(|id| d.line(*id)).filter(|l| !d.expenses.iter().any(|e| e.card_line == Some(l.id))) {
        a.c.execute("DELETE FROM card_lines WHERE id = ?1", [l.id])?;
        if !l.receipt.is_empty() {
            receipts::drop_unused(a, std::slice::from_ref(&l.receipt))?;
        }
        n += 1;
    }
    Ok(json!({ "n": n, "skipped": ids.len() - n }))
}

// ---------- receipts and payments ----------

/// What a receipt may belong to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Target {
    Line(i64),
    Expense(i64),
}

#[derive(Debug, PartialEq)]
pub enum Match {
    Sure(Target),
    /// Same money about the same day; a person, or first the model, has to look at the shop.
    Maybe(Vec<Target>),
    None,
}

/// Payments without a receipt that could be the one of this receipt.
pub fn match_receipt(d: &Data, r: &ask::Receipt) -> Match {
    let Some(total) = r.total else { return Match::None };
    let currency = if r.currency.is_empty() { &d.base } else { &r.currency };
    let day = dates::parse(&r.date);
    let mut all: Vec<(Target, &str, &str, &str, i64)> = vec![];
    for l in d.lines.iter().filter(|l| l.receipt.is_empty() && l.currency == *currency) {
        if let Some((left, _)) = open_left(d, l) {
            all.push((Target::Line(l.id), &l.shop, &l.approval_no, &l.date, left));
        }
    }
    for e in d.expenses.iter().filter(|e| e.receipts.is_empty() && e.currency == *currency && !matches!(d.state(e), "approved" | "trash")) {
        all.push((Target::Expense(e.id), &e.shop, &e.approval_no, &e.date, e.amount));
    }
    all.retain(|x| x.4 == total);
    let numbered: Vec<_> = all.iter().filter(|x| !r.approval_no.is_empty() && x.2 == r.approval_no).collect();
    if let [one] = numbered[..] {
        return Match::Sure(one.0);
    }
    all.retain(|x| match (day, dates::parse(x.3)) {
        (Some(a), Some(b)) => (a - b).abs() <= 1,
        _ => true,
    });
    let same: Vec<_> = all.iter().filter(|x| words::alike(x.1, &r.shop)).collect();
    if let ([one], Some(_)) = (&same[..], day) {
        return Match::Sure(one.0);
    }
    if all.is_empty() {
        return Match::None;
    }
    let mut order: Vec<Target> = same.iter().map(|x| x.0).collect();
    order.extend(all.iter().map(|x| x.0).filter(|t| !same.iter().any(|s| s.0 == *t)));
    Match::Maybe(order)
}

/// Said in the history when a receipt found its payment.
pub fn log_attached(a: &Act<'_>, e: &Expense) -> Out<()> {
    a.log(Log { report: e.report, expense: Some(e.id), what: "attached", field: "receipt", shop: &e.shop, ..Log::default() })
}
