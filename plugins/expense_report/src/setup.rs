//! What a company sets once: categories and their rules, common rules, people, cards, extra fields, forms and accounts.
use crate::app::{Act, App};
use crate::expenses::{self, clip, conflict, long, same_shop};
use crate::files::{self, Book, Cell};
use crate::model::{self, Category, Data, Expense, POLICIES, policy_start};
use crate::rpc::{Fault, Out, Rpc, user};
use crate::state::{self, View};
use crate::{ask, dates, db, money, receipts, reports, words};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

const NAME_MAX: usize = 40;
const CODE_MAX: usize = 20;
const HINT_MAX: usize = 200;
const FORMS_MAX: i64 = 20;

/// Text key, code in Korea, and what is below it.
const CATEGORIES: [(&str, &str, &[&str]); 14] = [
    ("meal", "811", &["lunch", "overtime"]),
    ("meeting", "811", &[]),
    ("client", "813", &[]),
    ("transport", "812", &["transit", "taxi"]),
    ("trip", "812", &["stay", "trip_meal"]),
    ("supplies", "830", &[]),
    ("subscription", "831", &[]),
    ("phone", "814", &[]),
    ("fuel", "822", &[]),
    ("training", "825", &[]),
    ("ads", "833", &[]),
    ("delivery", "824", &[]),
    ("tax", "817", &[]),
    ("other", "", &[]),
];

pub const EXPENSE_COLUMNS: [&str; 23] = [
    "date",
    "shop",
    "category",
    "code",
    "memo",
    "amount",
    "supply",
    "vat",
    "tax_kind",
    "refund_amount",
    "method",
    "card_name",
    "last4",
    "approval_no",
    "attendees",
    "report",
    "submitter",
    "submitted_on",
    "state",
    "approved_on",
    "biz_no",
    "currency",
    "original_amount",
];
pub const REPORT_COLUMNS: [&str; 13] = ["title", "state", "submitter", "approver", "submitted_on", "approved_on", "count", "total", "refund", "over", "from", "to", "exported_on"];

/// The first start, in the language of the screen at that moment.
pub fn start(a: &Act<'_>, country: &str) -> Out<()> {
    let korea = country == "KR";
    a.c.execute("INSERT INTO people (name, me, created_at, updated_at) VALUES (?1, 1, ?2, ?2)", (a.env.t("default.me", &[]), a.now))?;
    let mut ids = Map::new();
    for (sort, (key, code, below)) in CATEGORIES.iter().enumerate() {
        let mut add = |key: &str, code: &str, parent: Option<i64>, sort: usize| -> Out<i64> {
            let mut c = Category {
                name: a.env.t(&format!("category.{key}"), &[]),
                code: if korea { code.into() } else { String::new() },
                parent,
                on: true,
                sort: sort as i64,
                limit_kind: "none".into(),
                receipt: "common".into(),
                no_deduct: key == "client",
                ..Category::default()
            };
            c.put(a.c, a.now, &[])?;
            ids.insert(key.into(), json!(c.id));
            Ok(c.id)
        };
        let top = add(key, code, None, sort)?;
        for (n, key) in below.iter().enumerate() {
            add(key, "", Some(top), n)?;
        }
    }
    db::put_setting(a.c, "first_categories", &Value::Object(ids))?;
    let account = |code: &str, key: &str| json!({ "code": if korea { code } else { "" }, "name": a.env.t(&format!("account.{key}"), &[]) });
    let payable = account("253", "payable");
    let accounts = json!({ "personal_corp": payable, "corp": payable, "personal_card": payable, "other_card": payable, "cash": account("101", "cash"), "vat": account("135", "vat") });
    let first = [
        ("base_currency", json!(money::currency_of(country))),
        ("country", json!(country)),
        ("vat_rate", json!(if korea { 10 } else { 0 })),
        ("title_form", json!(a.env.t("default.title_form", &[]))),
        ("accounts", accounts),
        ("policy", policy_start()),
        ("policy_rev", json!(1)),
    ];
    for (k, v) in &first {
        db::put_setting(a.c, k, v)?;
    }
    let forms: [(&str, &str, &[&str]); 3] = [
        ("expense", "expenses", &["date", "shop", "category", "amount", "vat", "method", "memo", "attendees", "report", "state"]),
        ("expense", "month_end", &["date", "submitter", "report", "category", "code", "shop", "amount", "supply", "vat", "refund_amount", "method", "last4", "memo", "approved_on"]),
        ("report", "reports", &["title", "state", "submitter", "approver", "submitted_on", "approved_on", "count", "total", "refund", "over"]),
    ];
    for (n, (unit, key, columns)) in forms.iter().enumerate() {
        let first = *key != "month_end";
        a.c.execute("INSERT INTO forms (unit, name, columns, first, sort) VALUES (?1, ?2, ?3, ?4, ?5)", (unit, a.env.t(&format!("sheet.{key}"), &[]), json!(columns).to_string(), first, n as i64))?;
    }
    Ok(())
}

// ---------- categories ----------

fn hours_ok(c: &Category) -> bool {
    (c.from.is_empty() && c.to.is_empty()) || (dates::minutes(&c.from).is_some() && dates::minutes(&c.to).is_some() && c.from != c.to)
}

/// Fills a category from the fields given, and says what is wrong with it.
fn category_fill(d: &Data, c: &mut Category, args: &Value) -> Out<()> {
    let text = |k: &str| args[k].as_str().map(|t| t.trim().to_string());
    if let Some(parent) = args.get("parent").filter(|_| c.id == 0) {
        c.parent = parent.as_i64();
        if let Some(p) = c.parent {
            let above = d.category(p).ok_or_else(|| user("error.gone"))?;
            if above.parent.is_some() {
                return Err(user("error.deep"));
            }
            c.take_rules(above);
        }
    }
    if let Some(name) = text("name") {
        c.name = name;
    }
    if c.name.is_empty() {
        return Err(user("error.need_name"));
    }
    if let Some(code) = text("code") {
        c.code = code;
    }
    if let Some(hint) = text("memo_hint") {
        c.memo_hint = hint;
    }
    if long(&c.name, NAME_MAX) || long(&c.code, CODE_MAX) || long(&c.memo_hint, HINT_MAX) {
        return Err(user("error.too_long"));
    }
    if d.categories.iter().any(|o| o.id != c.id && o.parent == c.parent && o.name.to_lowercase() == c.name.to_lowercase()) {
        return Err(user("error.same_name"));
    }
    for (k, at) in [("on", &mut c.on), ("no_deduct", &mut c.no_deduct), ("need_others", &mut c.need_others), ("need_memo", &mut c.need_memo)] {
        if let Some(v) = args[k].as_bool() {
            *at = v;
        }
    }
    if let Some(kind) = text("limit_kind") {
        if !["none", "each", "day", "month"].contains(&kind.as_str()) {
            return Err(user("error.need_limit"));
        }
        c.limit_kind = kind;
    }
    if let Some(limit) = args.get("limit") {
        c.limit = limit.as_i64();
    }
    if c.limit_kind == "none" {
        c.limit = None;
    } else if !c.limit.is_some_and(|n| (0..=money::MOST).contains(&n)) {
        return Err(user("error.need_limit"));
    }
    if let Some(from) = text("from") {
        c.from = from;
    }
    if let Some(to) = text("to") {
        c.to = to;
    }
    if !hours_ok(c) {
        return Err(user("error.need_hours"));
    }
    if let Some(receipt) = text("receipt").filter(|r| ["common", "need", "none"].contains(&r.as_str())) {
        c.receipt = receipt;
    }
    Ok(())
}

fn category_changes(a: &Category, b: &Category) -> Vec<&'static str> {
    let mut out = vec![];
    let mut see = |k: &'static str, same: bool| {
        if !same {
            out.push(k);
        }
    };
    see("name", a.name == b.name);
    see("code", a.code == b.code);
    see("on", a.on == b.on);
    see("limit_kind", a.limit_kind == b.limit_kind);
    see("limit", a.limit == b.limit);
    see("from", a.from == b.from);
    see("to", a.to == b.to);
    see("no_deduct", a.no_deduct == b.no_deduct);
    see("need_others", a.need_others == b.need_others);
    see("need_memo", a.need_memo == b.need_memo);
    see("memo_hint", a.memo_hint == b.memo_hint);
    see("receipt", a.receipt == b.receipt);
    out
}

fn put_category(a: &Act<'_>, old: &Category, mut new: Category) -> Out<bool> {
    let changed = category_changes(old, &new);
    if changed.is_empty() {
        return Ok(false);
    }
    new.put(a.c, a.now, &changed)?;
    Ok(true)
}

pub fn category_save(a: &Act<'_>, args: &Value) -> Rpc {
    let d = a.data()?;
    let Some(id) = args["id"].as_i64() else {
        let mut c = Category { on: true, limit_kind: "none".into(), receipt: "common".into(), ..Category::default() };
        category_fill(&d, &mut c, args)?;
        c.sort = d.categories.iter().filter(|o| o.parent == c.parent).map(|o| o.sort + 1).max().unwrap_or(0);
        c.put(a.c, a.now, &[])?;
        return Ok(json!({ "id": c.id }));
    };
    let Some(old) = d.category(id) else { return Ok(conflict("purged", Value::Null, vec![])) };
    if args["rev"].as_i64() != Some(old.rev) && args["force"] != true {
        let fields = model::changed_since(a.c, "category", id, args["rev"].as_i64().unwrap_or(0))?;
        return Ok(conflict("", state::category(&d, old, 0), fields));
    }
    let mut c = old.clone();
    category_fill(&d, &mut c, args)?;
    if args["on"] == true && let Some(above) = c.parent.and_then(|p| d.category(p)).filter(|p| !p.on) {
        put_category(a, above, Category { on: true, ..above.clone() })?;
    }
    if args["children"] == true {
        for below in d.categories.iter().filter(|o| o.parent == Some(id)) {
            let mut b = below.clone();
            b.take_rules(&c);
            put_category(a, below, b)?;
        }
    }
    put_category(a, old, c)?;
    Ok(json!({ "id": id }))
}

pub fn category_order(a: &Act<'_>, args: &Value) -> Rpc {
    let d = a.data()?;
    let parent = args["parent"].as_i64();
    let ids = model::ids(args, "ids");
    let rest = d.categories.iter().filter(|c| c.parent == parent && !ids.contains(&c.id)).map(|c| c.id);
    for (sort, id) in ids.iter().copied().filter(|id| d.category(*id).is_some_and(|c| c.parent == parent)).chain(rest).enumerate() {
        a.c.execute("UPDATE categories SET sort = ?2 WHERE id = ?1", (id, sort as i64))?;
    }
    Ok(Value::Null)
}

pub fn category_delete(a: &Act<'_>, args: &Value) -> Rpc {
    let d = a.data()?;
    let id = args["id"].as_i64().filter(|id| d.category(*id).is_some()).ok_or_else(|| user("error.gone"))?;
    let gone: Vec<i64> = d.categories.iter().filter(|c| c.id == id || c.parent == Some(id)).map(|c| c.id).collect();
    for old in d.expenses.iter().filter(|e| e.category.is_some_and(|c| gone.contains(&c))) {
        let e = Expense { category: None, category_by: String::new(), ..old.clone() };
        e.clone().put(a.c, a.now, &["category"])?;
    }
    a.c.execute("DELETE FROM categories WHERE id = ?1", [id])?;
    a.c.execute("DELETE FROM auto_rules WHERE category IS NULL AND memo = ''", [])?;
    for id in &gone {
        model::forget_changes(a.c, "category", *id)?;
    }
    Ok(json!({ "n": gone.len() }))
}

const CSV_HEADS: [&str; 14] = [
    "No.",
    "Status",
    "First category",
    "Second category",
    "Erp code",
    "Limit type",
    "Price limit",
    "Check start time",
    "Check end time",
    "Exclusion of input tax deduction",
    "Attendee required",
    "Memo rule",
    "Memo hint",
    "Receipt rule",
];
const LIMIT_WORDS: [(&str, &str); 4] = [("none", ""), ("each", "expense_by_case"), ("day", "daily_expense"), ("month", "monthly_expense")];

pub fn category_csv(app: &App) -> Rpc {
    let (d, sheet) = app.read(|a| Ok((a.data()?, a.env.t("sheet.categories", &[]))))?;
    let digits = money::digits(&d.base).unwrap_or(2);
    let flag = |v: bool| if v { "on" } else { "off" }.to_string();
    let rows = d.categories.iter().enumerate().map(|(n, c)| {
        let above = c.parent.and_then(|p| d.category(p));
        let texts = [
            (n + 1).to_string(),
            flag(c.on),
            above.map_or(&c.name, |p| &p.name).clone(),
            above.map_or(String::new(), |_| c.name.clone()),
            c.code.clone(),
            LIMIT_WORDS.iter().find(|w| w.0 == c.limit_kind).map_or("", |w| w.1).into(),
            c.limit.map(|l| money::plain_text(l, digits)).unwrap_or_default(),
            c.from.clone(),
            c.to.clone(),
            flag(c.no_deduct),
            flag(c.need_others),
            flag(c.need_memo),
            c.memo_hint.clone(),
            c.receipt.clone(),
        ];
        texts.map(Cell::Text).into_iter().collect()
    });
    let book = Book { sheet: sheet.clone(), heads: CSV_HEADS.map(String::from).to_vec(), rows: rows.collect() };
    receipts::give_out(&app.env(), &format!("{sheet}.csv"), &files::csv(&book))
}

/// Rows of a CSV text: quotes, and commas, tabs or semicolons, whichever the first line has most of.
fn csv_rows(text: &str) -> Vec<Vec<String>> {
    let first = text.lines().next().unwrap_or_default();
    let by = [',', '\t', ';'].into_iter().max_by_key(|c| (first.matches(*c).count(), *c == ',')).unwrap_or(',');
    let (mut rows, mut row, mut cell, mut quoted) = (vec![], vec![], String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            '"' if quoted || cell.is_empty() => quoted = !quoted,
            '\r' if !quoted => {}
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            c if c == by && !quoted => row.push(std::mem::take(&mut cell)),
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    let bare = |t: String| {
        let t = t.trim().to_string();
        match t.strip_prefix('\'') {
            Some(rest) if rest.starts_with(['=', '+', '-', '@']) => rest.to_string(),
            _ => t,
        }
    };
    rows.into_iter().map(|r: Vec<String>| r.into_iter().map(bare).collect()).collect()
}

fn csv_flag(text: &str) -> Option<bool> {
    match text.to_lowercase().as_str() {
        "" => None,
        "on" | "y" | "yes" | "true" | "1" | "o" | "required" => Some(true),
        "off" | "n" | "no" | "false" | "0" | "x" | "not_required" => Some(false),
        _ => None,
    }
}

/// `First category [Required]` and `First category*` are the head `first category`.
fn csv_head(text: &str) -> String {
    text.split(['[', '(', '*', '（', '［']).next().unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// `9:00` as `09:00`; what is no time comes back as it is and fails later.
fn csv_time(text: &str) -> String {
    let padded = if text.len() == 4 && text.contains(':') { format!("0{text}") } else { text.to_string() };
    padded.get(..5).filter(|t| padded.len() == 8 && dates::minutes(t).is_some()).map_or(padded.clone(), String::from)
}

fn find_category<'a>(d: &'a Data, first: &str, second: &str) -> Option<&'a Category> {
    let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
    let top = d.categories.iter().find(|c| c.parent.is_none() && same(&c.name, first))?;
    if second.is_empty() { Some(top) } else { d.categories.iter().find(|c| c.parent == Some(top.id) && same(&c.name, second)) }
}

/// One line of the CSV as the fields of a category.
fn csv_line(heads: &HashMap<String, usize>, row: &[String], digits: u32) -> Result<Value, &'static str> {
    let at = |head: &str| heads.get(&head.to_lowercase()).and_then(|i| row.get(*i)).map(|t| t.trim());
    let first = at("First category").unwrap_or_default();
    let second = at("Second category").unwrap_or_default();
    if first.is_empty() {
        return Err("error.need_name");
    }
    let mut out = json!({ "first": first, "second": second });
    for (head, key) in [("Status", "on"), ("Exclusion of input tax deduction", "no_deduct"), ("Attendee required", "need_others"), ("Memo rule", "need_memo")] {
        if let Some(v) = at(head).and_then(csv_flag) {
            out[key] = json!(v);
        }
    }
    for (head, key) in [("Erp code", "code"), ("Memo hint", "memo_hint")] {
        if let Some(v) = at(head) {
            out[key] = json!(v);
        }
    }
    if let Some(kind) = at("Limit type") {
        out["limit_kind"] = json!(LIMIT_WORDS.iter().find(|w| w.1 == kind.to_lowercase()).ok_or("error.need_limit")?.0);
        let amount = at("Price limit").unwrap_or_default().replace(',', "");
        out["limit"] = if kind.is_empty() { Value::Null } else { json!(money::plain(&amount, digits).ok_or("error.need_limit")?) };
    }
    if let (Some(from), Some(to)) = (at("Check start time"), at("Check end time")) {
        out["from"] = json!(csv_time(from));
        out["to"] = json!(csv_time(to));
    }
    if let Some(v) = at("Receipt rule").map(str::to_lowercase).filter(|v| !v.is_empty()) {
        out["receipt"] = json!(match v.as_str() {
            "common" | "under_policy" => "common",
            "need" | "required" => "need",
            "none" | "not_required" => "none",
            _ => return Err("error.receipt_rule"),
        });
    }
    Ok(out)
}

/// The category a line makes or changes. `new` lines may have a first category that an earlier line makes.
fn csv_target(d: &Data, row: &Value) -> Out<(Category, Option<Category>)> {
    let (first, second) = (row["first"].as_str().unwrap_or_default(), row["second"].as_str().unwrap_or_default());
    let old = find_category(d, first, second).cloned();
    let mut c = old.clone().unwrap_or_else(|| Category { on: true, limit_kind: "none".into(), receipt: "common".into(), ..Category::default() });
    let mut args = row.clone();
    args["name"] = json!(if second.is_empty() { first } else { second });
    if old.is_none() && !second.is_empty() {
        args["parent"] = json!(find_category(d, first, "").map(|p| p.id));
    }
    if first.is_empty() {
        return Err(user("error.need_name"));
    }
    category_fill(d, &mut c, &args)?;
    Ok((c, old))
}

pub fn category_csv_read(app: &App, args: &Value) -> Rpc {
    let env = app.env();
    let (name, bytes) = receipts::take_file(&env, args, receipts::FILE_MAX)?;
    if !name.to_lowercase().ends_with(".csv") && !name.to_lowercase().ends_with(".txt") {
        return Err(user("error.file_type"));
    }
    let text = match std::str::from_utf8(&bytes) {
        Ok(t) => t.trim_start_matches('\u{feff}').to_string(),
        Err(_) => encoding_rs::EUC_KR.decode(&bytes).0.into_owned(),
    };
    let rows = csv_rows(&text);
    let heads: HashMap<String, usize> = rows.first().into_iter().flatten().enumerate().map(|(i, t)| (csv_head(t), i)).collect();
    if rows.is_empty() {
        return Err(user("error.file_empty"));
    }
    if !heads.contains_key("first category") {
        return Err(user("error.csv_head"));
    }
    if rows.len() > 1001 {
        return Err(user("error.rows_many"));
    }
    app.read(|a| {
        let mut d = a.data()?;
        let digits = money::digits(&d.base).unwrap_or(2);
        let (mut out, mut errors) = (vec![], vec![]);
        for (i, row) in rows.iter().enumerate().skip(1).filter(|(_, r)| r.iter().any(|t| !t.is_empty())) {
            let line = i + 1;
            let read = csv_line(&heads, row, digits).map_err(user).and_then(|v| {
                let (c, old) = csv_target(&d, &v)?;
                Ok((v, c, old))
            });
            match read {
                Ok((mut v, c, old)) => {
                    let what = match &old {
                        None => "new",
                        Some(old) if category_changes(old, &c).is_empty() => "same",
                        _ => "change",
                    };
                    let (first, second) = (v["first"].as_str().unwrap_or_default(), v["second"].as_str().unwrap_or_default());
                    v["name"] = json!(if second.is_empty() { first.to_string() } else { format!("{first} - {second}") });
                    v["line"] = json!(line);
                    v["what"] = json!(what);
                    v["code"] = json!(c.code);
                    d.pretend_category(c);
                    out.push(v);
                }
                Err(Fault(_, key)) => errors.push(json!({ "line": line, "key": key })),
            }
        }
        Ok(json!({ "rows": out, "errors": errors }))
    })
}

pub fn category_csv_save(a: &Act<'_>, args: &Value) -> Rpc {
    let mut n = 0;
    for row in args["rows"].as_array().into_iter().flatten() {
        let d = a.data()?;
        let (first, second) = (row["first"].as_str().unwrap_or_default(), row["second"].as_str().unwrap_or_default());
        if !second.is_empty() && find_category(&d, first, "").is_none() {
            category_save(a, &json!({ "name": first }))?;
        }
        let d = a.data()?;
        let (mut c, old) = csv_target(&d, row)?;
        match old {
            Some(old) => n += i64::from(put_category(a, &old, c)?),
            None => {
                c.sort = d.categories.iter().filter(|o| o.parent == c.parent).map(|o| o.sort + 1).max().unwrap_or(0);
                c.put(a.c, a.now, &[])?;
                n += 1;
            }
        }
    }
    Ok(json!({ "n": n }))
}

// ---------- common rules ----------

fn policy_check(key: &str, v: &Value) -> Out<()> {
    if v["on"] != true {
        return Ok(());
    }
    match key {
        "max" | "receipt_min" | "guest_year" if !v["amount"].as_i64().is_some_and(|n| (0..=money::MOST).contains(&n)) => Err(user("error.need_limit")),
        "expiry" | "expiry_returned" if !v["days"].as_i64().is_some_and(|n| (1..=365).contains(&n)) => Err(user("error.need_days")),
        _ => Ok(()),
    }
}

pub fn policy_save(a: &Act<'_>, args: &Value) -> Rpc {
    let d = a.data()?;
    if args["rev"].as_i64() != Some(d.policy_rev) && args["force"] != true {
        let fields = model::changed_since(a.c, "policy", 0, args["rev"].as_i64().unwrap_or(0))?;
        return Ok(conflict("", state::policy(&d), fields));
    }
    Ok(json!({ "rev": policy_change(a, &d, args)? }))
}

pub fn policy_change(a: &Act<'_>, d: &Data, args: &Value) -> Out<i64> {
    let start = policy_start();
    let mut policy = d.policy.clone();
    let mut changed = vec![];
    for key in POLICIES {
        let Some(given) = args[key].as_object() else { continue };
        for (k, v) in given.iter().filter(|(k, v)| start[key].get(k.as_str()).is_some() && (v.is_null() || v.is_boolean() || v.is_i64())) {
            if policy[key][k] != *v {
                policy[key][k] = v.clone();
                if !changed.contains(&key) {
                    changed.push(key);
                }
            }
        }
        policy_check(key, &policy[key])?;
    }
    if changed.is_empty() {
        return Ok(d.policy_rev);
    }
    let rev = d.policy_rev + 1;
    db::put_setting(a.c, "policy", &policy)?;
    db::put_setting(a.c, "policy_rev", &json!(rev))?;
    model::note_change(a.c, "policy", 0, rev, &changed)?;
    Ok(rev)
}

const CATEGORY_FIELDS: [&str; 9] = ["limit_kind", "limit", "from", "to", "no_deduct", "need_others", "need_memo", "memo_hint", "receipt"];

/// The value a change is about, as it is now.
fn policy_now(d: &Data, category: Option<i64>, field: &str) -> Option<Value> {
    match category {
        Some(id) => CATEGORY_FIELDS.contains(&field).then(|| d.category(id).map(|c| c.rules()[field].clone())).flatten(),
        None => POLICIES.contains(&field).then(|| d.policy[field].clone()),
    }
}

pub fn policy_read(app: &App, args: &Value) -> Rpc {
    let text = clip(args["text"].as_str().unwrap_or_default(), 20_000);
    if text.is_empty() {
        return Err(user("error.nothing"));
    }
    let d = app.read(|a| a.data())?;
    let categories: Vec<Value> = d.categories.iter().filter(|c| d.is_on(c)).map(|c| json!({ "id": c.id, "name": d.full_name(c.id) })).collect();
    let changes = ask::policy(app, &text, &categories, money::digits(&d.base).unwrap_or(2)).ok_or_else(|| user("error.policy_unread"))?;
    let mut out = vec![];
    for c in changes {
        let Some(now) = policy_now(&d, c.category, &c.field) else { continue };
        let mut next = c.next;
        if let (None, Some(given)) = (c.category, next.as_object()) {
            let mut whole = now.clone();
            for (k, v) in given.iter().filter(|(k, _)| now.get(k.as_str()).is_some()) {
                whole[k] = v.clone();
            }
            next = whole;
        }
        if next != now {
            out.push(json!({ "category": c.category, "name": c.category.map(|id| d.full_name(id)).unwrap_or_default(), "field": c.field, "now": now, "next": next, "quote": c.quote }));
        }
    }
    if out.is_empty() {
        return Err(user("error.policy_unread"));
    }
    Ok(json!({ "by": "model", "changes": out }))
}

/// Applies the changes whose value is still what the person saw.
pub fn policy_apply(a: &Act<'_>, args: &Value) -> Rpc {
    let d = a.data()?;
    let mut common = json!({});
    let mut by_category: Vec<(i64, Value, i64)> = vec![];
    let mut n = 0;
    for c in args["changes"].as_array().into_iter().flatten() {
        let (id, field) = (c["category"].as_i64(), c["field"].as_str().unwrap_or_default());
        let Some(now) = policy_now(&d, id, field) else { continue };
        if c.get("now").is_some_and(|seen| *seen != now) {
            continue;
        }
        let Some(id) = id else {
            common[field] = c["next"].clone();
            n += 1;
            continue;
        };
        match by_category.iter_mut().find(|b| b.0 == id) {
            Some(b) => {
                b.1[field] = c["next"].clone();
                b.2 += 1;
            }
            None => by_category.push((id, json!({ field: c["next"] }), 1)),
        }
    }
    policy_change(a, &d, &common)?;
    for (id, fields, count) in by_category {
        let Some(old) = d.category(id) else { continue };
        let mut c = old.clone();
        category_fill(&d, &mut c, &fields)?;
        put_category(a, old, c)?;
        n += count;
    }
    Ok(json!({ "n": n }))
}

// ---------- what fills itself in ----------

pub fn rule_save(a: &Act<'_>, args: &Value) -> Rpc {
    let d = a.data()?;
    let shop = args["shop"].as_str().unwrap_or_default().trim();
    if shop.is_empty() {
        return Err(user("error.need_shop"));
    }
    let memo = args["memo"].as_str().unwrap_or_default().trim();
    if long(shop, expenses::SHOP_MAX) {
        return Err(user("error.too_long"));
    }
    if long(memo, expenses::MEMO_MAX) {
        return Err(user("error.long_memo"));
    }
    let category = args["category"].as_i64();
    if category.is_some_and(|id| d.category(id).is_none()) {
        return Err(user("error.gone"));
    }
    if category.is_none() && memo.is_empty() {
        return Err(user("error.rule_empty"));
    }
    let key = words::tidy(shop);
    if let Some(id) = args["id"].as_i64() {
        a.c.execute("DELETE FROM auto_rules WHERE shop_key = ?1 AND id <> ?2", (&key, id))?;
        a.c.execute("UPDATE auto_rules SET shop = ?2, shop_key = ?3 WHERE id = ?1", (id, shop, &key))?;
    }
    a.c.execute(
        "INSERT INTO auto_rules (shop, shop_key, category, memo, created_at) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (shop_key) DO UPDATE SET shop = excluded.shop, category = excluded.category, memo = excluded.memo",
        (shop, &key, category, memo, a.now),
    )?;
    let id = db::count(a.c, "SELECT id FROM auto_rules WHERE shop_key = ?1", [&key])?;
    let mut filled = 0;
    if args["existing"] == true {
        let by_rule = Act { who: "rule", today: a.today.clone(), gone: a.gone.clone(), ..*a };
        for old in same_shop(&d, shop) {
            let mut e = old.clone();
            if e.memo.is_empty() && !memo.is_empty() {
                e.memo = memo.into();
                e.memo_by = "rule".into();
            }
            let fits = category.and_then(|id| d.category(id)).is_some_and(|c| d.is_on(c) && !(c.need_memo && e.memo.is_empty()));
            if e.category.is_none() && fits {
                e.category = category;
                e.category_by = "rule".into();
                e.refund_manual = None;
            }
            filled += i64::from(expenses::update(&by_rule, &d, old, e, &[])?);
        }
    }
    Ok(json!({ "id": id, "filled": filled }))
}

pub fn rule_delete(a: &Act<'_>, args: &Value) -> Rpc {
    a.c.execute("DELETE FROM auto_rules WHERE id = ?1", [args["id"].as_i64()])?;
    Ok(Value::Null)
}

// ---------- people and cards ----------

pub fn person_save(a: &Act<'_>, args: &Value) -> Rpc {
    let d = a.data()?;
    let old = match args["id"].as_i64() {
        Some(id) => Some(d.person(id).ok_or_else(|| user("error.gone"))?),
        None => None,
    };
    let text = |k: &str, was: Option<&String>| args[k].as_str().map(|t| t.trim().to_string()).or_else(|| was.cloned()).unwrap_or_default();
    let (name, team) = (text("name", old.map(|p| &p.name)), text("team", old.map(|p| &p.team)));
    if name.is_empty() {
        return Err(user("error.need_name"));
    }
    if long(&name, NAME_MAX) || long(&team, NAME_MAX) {
        return Err(user("error.too_long"));
    }
    if d.people.iter().any(|p| !p.hidden && Some(p.id) != old.map(|o| o.id) && p.name == name && p.team == team) {
        return Err(user("error.same_name"));
    }
    let inside = args["inside"].as_bool().unwrap_or_else(|| old.is_none_or(|p| p.inside)) || old.is_some_and(|p| p.me);
    if let Some(p) = old {
        a.c.execute("UPDATE people SET name = ?2, team = ?3, inside = ?4, rev = rev + 1, updated_at = ?5 WHERE id = ?1", (p.id, &name, &team, inside, a.now))?;
        return Ok(json!({ "id": p.id }));
    }
    if let Some(p) = d.people.iter().find(|p| p.hidden && p.name == name && p.team == team) {
        a.c.execute("UPDATE people SET hidden = 0, inside = ?2, rev = rev + 1, updated_at = ?3 WHERE id = ?1", (p.id, inside, a.now))?;
        return Ok(json!({ "id": p.id }));
    }
    a.c.execute("INSERT INTO people (name, team, inside, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)", (&name, &team, inside, a.now))?;
    Ok(json!({ "id": a.c.last_insert_rowid() }))
}

/// Someone an expense names is only taken off the list.
pub fn person_remove(a: &Act<'_>, id: i64) -> Out<()> {
    a.c.execute("UPDATE wallet SET person = NULL WHERE person = ?1", [id])?;
    let used = db::count(a.c, "SELECT (SELECT COUNT(*) FROM attendees WHERE person = ?1) + (SELECT COUNT(*) FROM expenses WHERE person = ?1)", [id])?;
    if used > 0 {
        a.c.execute("UPDATE people SET hidden = 1, rev = rev + 1, updated_at = ?2 WHERE id = ?1", (id, a.now))?;
    } else {
        a.c.execute("DELETE FROM people WHERE id = ?1", [id])?;
    }
    Ok(())
}

pub fn person_delete(a: &Act<'_>, args: &Value) -> Rpc {
    let d = a.data()?;
    let p = args["id"].as_i64().and_then(|id| d.person(id)).ok_or_else(|| user("error.gone"))?;
    if p.me {
        return Err(user("error.me_stays"));
    }
    person_remove(a, p.id)?;
    Ok(Value::Null)
}

pub fn wallet_save(a: &Act<'_>, args: &Value) -> Rpc {
    let d = a.data()?;
    let last4 = expenses::last4(args["last4"].as_str().unwrap_or_default());
    if last4.is_empty() {
        return Err(user("error.need_last4"));
    }
    let old = d.card(&last4).cloned().unwrap_or_default();
    let name = args["name"].as_str().map_or(old.name, |n| clip(n, NAME_MAX));
    let kind = match args["kind"].as_str() {
        Some(k @ ("personal_corp" | "corp" | "personal_card" | "other_card")) => k.to_string(),
        Some(_) => return Err(user("error.bad_method")),
        None if old.kind.is_empty() => "personal_corp".into(),
        None => old.kind,
    };
    let person = args.get("person").map_or(old.person, Value::as_i64);
    if person.is_some_and(|p| d.person(p).is_none()) {
        return Err(user("error.gone"));
    }
    a.c.execute(
        "INSERT INTO wallet (last4, name, kind, person) VALUES (?1, ?2, ?3, ?4) ON CONFLICT (last4) DO UPDATE SET name = excluded.name, kind = excluded.kind, person = excluded.person",
        (&last4, name, kind, person),
    )?;
    Ok(Value::Null)
}

pub fn wallet_delete(a: &Act<'_>, args: &Value) -> Rpc {
    a.c.execute("DELETE FROM wallet WHERE last4 = ?1", [args["last4"].as_str().unwrap_or_default()])?;
    Ok(Value::Null)
}

// ---------- extra fields and forms ----------

pub fn fields(c: &rusqlite::Connection) -> Out<Vec<Value>> {
    let options = |t: String| serde_json::from_str::<Value>(&t).unwrap_or_else(|_| json!([]));
    Ok(db::all(c, "SELECT id, label, kind, required, hint, options, initial FROM report_fields ORDER BY kind = 'long', sort, id", [], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "label": r.get::<_, String>(1)?, "kind": r.get::<_, String>(2)?, "required": r.get::<_, bool>(3)?, "hint": r.get::<_, String>(4)?,
            "options": options(r.get(5)?), "initial": r.get::<_, String>(6)? }))
    })?)
}

pub fn field_save(a: &Act<'_>, args: &Value) -> Rpc {
    let all = fields(a.c)?;
    let id = args["id"].as_i64();
    let old = all.iter().find(|f| id.is_some() && f["id"].as_i64() == id);
    if id.is_some() && old.is_none() {
        return Err(user("error.gone"));
    }
    let pick = |k: &str| args.get(k).or_else(|| old.map(|o| &o[k])).cloned().unwrap_or(Value::Null);
    let text = |k: &str| pick(k).as_str().unwrap_or_default().trim().to_string();
    let (label, kind, hint, initial, required) = (text("label"), text("kind"), text("hint"), text("initial"), pick("required") == true);
    let mut options: Vec<String> = vec![];
    for o in pick("options").as_array().into_iter().flatten().filter_map(Value::as_str).map(|o| clip(o, 100)).filter(|o| !o.is_empty()) {
        if !options.contains(&o) {
            options.push(o);
        }
    }
    if label.is_empty() {
        return Err(user("error.need_name"));
    }
    if long(&label, NAME_MAX) || long(&hint, HINT_MAX) || long(&initial, 2000) || options.len() > 100 {
        return Err(user("error.too_long"));
    }
    if !["text", "choice", "date", "long"].contains(&kind.as_str()) {
        return Err(user("error.need_name"));
    }
    if required && !initial.is_empty() {
        return Err(user("error.required_initial"));
    }
    if kind == "long" && all.iter().any(|f| f["kind"] == "long" && f["id"].as_i64() != id) {
        return Err(user("error.one_long"));
    }
    if kind == "choice" && (options.is_empty() || (!initial.is_empty() && !options.contains(&initial))) {
        return Err(user("error.need_options"));
    }
    if kind == "date" && !initial.is_empty() && dates::parse(&initial).is_none() {
        return Err(user("error.bad_date"));
    }
    let options = if kind == "choice" { json!(options) } else { json!([]) }.to_string();
    if let Some(id) = id {
        a.c.execute("UPDATE report_fields SET label = ?2, kind = ?3, required = ?4, hint = ?5, options = ?6, initial = ?7 WHERE id = ?1", (id, label, kind, required, hint, options, initial))?;
        return Ok(json!({ "id": id }));
    }
    a.c.execute(
        "INSERT INTO report_fields (label, kind, required, hint, options, initial, sort) VALUES (?1, ?2, ?3, ?4, ?5, ?6, (SELECT COALESCE(MAX(sort), 0) + 1 FROM report_fields))",
        (label, kind, required, hint, options, initial),
    )?;
    Ok(json!({ "id": a.c.last_insert_rowid() }))
}

pub fn field_delete(a: &Act<'_>, args: &Value) -> Rpc {
    a.c.execute("DELETE FROM report_fields WHERE id = ?1", [args["id"].as_i64()])?;
    Ok(Value::Null)
}

pub fn field_order(a: &Act<'_>, args: &Value) -> Rpc {
    for (n, id) in model::ids(args, "ids").iter().enumerate() {
        a.c.execute("UPDATE report_fields SET sort = ?2 WHERE id = ?1", (id, n as i64))?;
    }
    Ok(Value::Null)
}

pub fn forms(c: &rusqlite::Connection) -> Out<Vec<Value>> {
    Ok(db::all(c, "SELECT id, unit, name, columns, first FROM forms ORDER BY unit, first DESC, sort, id", [], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "unit": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?,
            "columns": serde_json::from_str::<Value>(&r.get::<_, String>(3)?).unwrap_or_else(|_| json!([])), "first": r.get::<_, bool>(4)? }))
    })?)
}

pub fn form_save(a: &Act<'_>, args: &Value) -> Rpc {
    let all = forms(a.c)?;
    let id = args["id"].as_i64();
    let old = all.iter().find(|f| id.is_some() && f["id"].as_i64() == id);
    if id.is_some() && old.is_none() {
        return Err(user("error.gone"));
    }
    let unit = old.map_or(args["unit"].as_str(), |o| o["unit"].as_str()).unwrap_or("expense").to_string();
    let known: &[&str] = if unit == "report" { &REPORT_COLUMNS } else { &EXPENSE_COLUMNS };
    let name = args["name"].as_str().or(old.and_then(|o| o["name"].as_str())).unwrap_or_default().trim().to_string();
    if name.is_empty() {
        return Err(user("error.need_name"));
    }
    if long(&name, 30) {
        return Err(user("error.too_long"));
    }
    let mut columns: Vec<&str> = vec![];
    for c in args.get("columns").or(old.map(|o| &o["columns"])).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
        if known.contains(&c) && !columns.contains(&c) {
            columns.push(c);
        }
    }
    if columns.is_empty() {
        return Err(user("error.form_empty"));
    }
    if all.iter().any(|f| f["unit"] == unit.as_str() && f["name"] == name.as_str() && f["id"].as_i64() != id) {
        return Err(user("error.same_name"));
    }
    if let Some(id) = id {
        a.c.execute("UPDATE forms SET name = ?2, columns = ?3 WHERE id = ?1", (id, name, json!(columns).to_string()))?;
        return Ok(json!({ "id": id }));
    }
    if db::count(a.c, "SELECT COUNT(*) FROM forms WHERE unit = ?1", [&unit])? >= FORMS_MAX {
        return Err(user("error.form_many"));
    }
    a.c.execute("INSERT INTO forms (unit, name, columns, sort) VALUES (?1, ?2, ?3, (SELECT COALESCE(MAX(sort), 0) + 1 FROM forms))", (unit, name, json!(columns).to_string()))?;
    Ok(json!({ "id": a.c.last_insert_rowid() }))
}

pub fn form_delete(a: &Act<'_>, args: &Value) -> Rpc {
    let id = args["id"].as_i64();
    if db::count(a.c, "SELECT COUNT(*) FROM forms WHERE id = ?1 AND first", [id])? > 0 {
        return Err(user("error.form_first"));
    }
    a.c.execute("DELETE FROM forms WHERE id = ?1", [id])?;
    Ok(Value::Null)
}

// ---------- the rest ----------

pub fn settings_save(a: &Act<'_>, args: &Value) -> Rpc {
    let d = a.data()?;
    if let Some(v) = args["base_currency"].as_str().filter(|v| *v != d.base) {
        let digits = money::digits(v).ok_or_else(|| user("error.bad_currency"))?;
        if !d.expenses.is_empty() {
            return Err(user("error.base_locked"));
        }
        db::put_setting(a.c, "base_currency", &json!(v))?;
        rescale(a, &d, money::digits(&d.base).unwrap_or(2), digits)?;
    }
    if let Some(v) = args.get("vat_rate") {
        let rate = v.as_i64().filter(|n| (0..=50).contains(n)).ok_or_else(|| user("error.bad_vat_rate"))?;
        db::put_setting(a.c, "vat_rate", &json!(rate))?;
    }
    if let Some(v) = args["title_form"].as_str().map(str::trim) {
        if long(v, 100) {
            return Err(user("error.too_long"));
        }
        let form = if v.is_empty() { a.env.t("default.title_form", &[]) } else { v.to_string() };
        db::put_setting(a.c, "title_form", &json!(form))?;
        reports::retitle_all(a)?;
    }
    if let Some(given) = args["accounts"].as_object() {
        let mut accounts = d.accounts.clone();
        for (k, v) in given.iter().filter(|(k, _)| d.accounts.get(k.as_str()).is_some()) {
            for part in ["code", "name"] {
                if let Some(text) = v[part].as_str().map(str::trim) {
                    if long(text, if part == "code" { CODE_MAX } else { NAME_MAX }) {
                        return Err(user("error.too_long"));
                    }
                    accounts[k][part] = json!(text);
                }
            }
        }
        db::put_setting(a.c, "accounts", &accounts)?;
    }
    Ok(Value::Null)
}

/// Keeps the figures a person typed when the books move to a currency with other decimals.
fn rescale(a: &Act<'_>, d: &Data, from: u32, to: u32) -> Out<()> {
    if from == to {
        return Ok(());
    }
    let move_it = |n: i64| if to > from { n.saturating_mul(10i64.pow(to - from)).min(money::MOST) } else { n / 10i64.pow(from - to) };
    for c in d.categories.iter().filter(|c| c.limit.is_some()) {
        put_category(a, c, Category { limit: c.limit.map(move_it), ..c.clone() })?;
    }
    let amounts = ["max", "receipt_min", "guest_year"].iter().filter_map(|k| Some((k.to_string(), json!({ "amount": move_it(d.policy[*k]["amount"].as_i64()?) })))).collect();
    policy_change(a, d, &Value::Object(amounts))?;
    Ok(())
}

pub fn usage(a: &Act<'_>, args: &Value) -> Rpc {
    let v = View::load(a)?;
    let on = args["on"].as_str().filter(|d| dates::parse(d).is_some()).unwrap_or(&v.d.today).to_string();
    let category = args["category"].as_i64().filter(|id| v.d.category(*id).is_some()).ok_or_else(|| user("error.gone"))?;
    let person = args["person"].as_i64().unwrap_or_else(|| v.d.me());
    v.d.person(person).ok_or_else(|| user("error.gone"))?;
    Ok(v.usage(person, category, &on, None))
}
