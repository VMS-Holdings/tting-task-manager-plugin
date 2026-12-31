//! The settings of the company. Each part is one row of `prefs`; what was never set has the value below.
use super::{Before, exists, id_of, json_of, problem, shown_company, typed};
use crate::{money, sample};
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{Env, db};

pub const CURRENCIES: [&str; 28] = [
    "KRW", "USD", "JPY", "EUR", "CNY", "BRL", "GBP", "AUD", "CAD", "CHF", "HKD", "TWD", "SGD", "INR", "IDR", "MYR", "THB", "VND", "PHP", "MXN", "ARS", "CLP", "COP", "PEN", "NZD", "SEK", "PLN", "AED",
];
pub(super) const NUMBERS: [(&str, &str); 4] = [("quote", "EST-"), ("delivery", "DN-"), ("invoice", "INV-"), ("payment", "PAY-")];
const DELIVERY: [&str; 15] = ["title", "number", "date", "item", "detail", "qty", "ref", "bill_to", "ship_to", "sign", "left", "notes", "price", "supply", "tax"];
const PACKING: [&str; 10] = ["title", "number", "date", "item", "detail", "qty", "ref", "bill_to", "ship_to", "notes"];
const FIXED: [&str; 3] = ["number", "item", "qty"];
const FIELD_KINDS: [&str; 5] = ["quote", "delivery", "invoice", "customer", "item"];
const MOST_FIELDS: usize = 3;
const PARTS: [&str; 12] = ["company", "tax", "discount", "round", "columns_delivery", "columns_packing", "fields", "defaults", "mail", "mail_texts", "ui", "currency"];

pub fn pref(c: &Connection, key: &str) -> Out<Option<Value>> {
    Ok(db::one(c, "SELECT value FROM prefs WHERE key = ?1", [key], |r| r.get::<_, String>(0))?.map(|v| json_of(&v)))
}

pub fn put_pref(c: &Connection, key: &str, value: &Value) -> Out<()> {
    c.execute("INSERT INTO prefs (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value", (key, value.to_string()))?;
    Ok(())
}

fn currency_of(country: Option<&str>, lang: &str) -> &'static str {
    let known = match country.unwrap_or_default() {
        "KR" => "KRW",
        "JP" => "JPY",
        "CN" => "CNY",
        "US" | "PR" | "EC" | "SV" => "USD",
        "BR" => "BRL",
        "GB" => "GBP",
        "AU" => "AUD",
        "CA" => "CAD",
        "CH" | "LI" => "CHF",
        "HK" => "HKD",
        "TW" => "TWD",
        "SG" => "SGD",
        "IN" => "INR",
        "ID" => "IDR",
        "MY" => "MYR",
        "TH" => "THB",
        "VN" => "VND",
        "PH" => "PHP",
        "MX" => "MXN",
        "AR" => "ARS",
        "CL" => "CLP",
        "CO" => "COP",
        "PE" => "PEN",
        "NZ" => "NZD",
        "SE" => "SEK",
        "PL" => "PLN",
        "AE" => "AED",
        "AT" | "BE" | "HR" | "CY" | "EE" | "FI" | "FR" | "DE" | "GR" | "IE" | "IT" | "LV" | "LT" | "LU" | "MT" | "NL" | "PT" | "SK" | "SI" | "ES" => "EUR",
        _ => "",
    };
    match (known, lang) {
        ("", "ko") => "KRW",
        ("", "ja") => "JPY",
        ("", "zh-Hans") => "CNY",
        ("", "es" | "fr") => "EUR",
        ("", "pt-BR") => "BRL",
        ("", _) => "USD",
        (code, _) => code,
    }
}

fn columns(keys: &[&str]) -> Value {
    keys.iter().map(|k| json!({ "key": k, "name": "", "on": true, "fixed": FIXED.contains(k) })).collect()
}

fn unset(lang: &str) -> Value {
    let mail = json!({ "subject": "", "body": "" });
    json!({
        "company": { "name": "", "tax_no": "", "owner": "", "address": "", "phone": "", "email": "", "bank": "", "color": "", "paper": "A4", "lang": lang, "closing": "" },
        "currency": { "code": currency_of(None, lang) },
        "tax": { "mode": "exclusive", "rounding": "half" }, "discount": { "place": "line", "when": "before" }, "round": { "to": 0 },
        "columns_delivery": columns(&DELIVERY), "columns_packing": columns(&PACKING),
        "fields": { "quote": [], "delivery": [], "invoice": [], "customer": [], "item": [] },
        "defaults": { "quote": { "notes": "", "terms": "" }, "delivery": { "notes": "" }, "invoice": { "notes": "", "terms": "" } },
        "mail": { "connected": false, "address": "", "name": "", "host": "", "port": 465 },
        "mail_texts": { "quote": mail, "delivery": mail, "invoice": mail, "statement": mail },
        "ui": { "slim": false, "simple": false, "skip_draft_ask": false, "ai_told": false, "lists": {} },
    })
}

/// `patch` over `on`. Objects are joined down to `deep` levels; everything else is replaced.
fn over(on: &mut Value, patch: &Value, deep: u8) {
    match (on, patch) {
        (Value::Object(on), Value::Object(patch)) if deep > 0 => {
            for (k, v) in patch {
                over(on.entry(k.clone()).or_insert(Value::Null), v, deep - 1);
            }
        }
        (on, patch) => *on = patch.clone(),
    }
}

fn kept_lang(c: &Connection) -> Out<String> {
    Ok(db::setting(c, "lang")?.as_str().unwrap_or("en").to_string())
}

pub fn currency(c: &Connection) -> Out<(String, u32)> {
    let code = match pref(c, "currency")?.and_then(|v| v["code"].as_str().map(String::from)) {
        Some(code) => code,
        None => currency_of(None, &kept_lang(c)?).into(),
    };
    let digits = money::digits(&code);
    Ok((code, digits))
}

/// The first values, by the country of the account or else the language. Does nothing the second time.
pub fn begin(c: &Connection, env: &Env, country: Option<&str>) -> Out<()> {
    if exists(c, "prefs WHERE key = 'currency'", &[])? {
        return Ok(());
    }
    let code = currency_of(country, &env.lang);
    let t = |key: &str| super::t(env, key, &[]);
    put_pref(c, "currency", &json!({ "code": code }))?;
    let letter = matches!(country, Some("US" | "CA" | "MX" | "PH" | "CO" | "CL")) || (country.is_none() && env.lang == "en");
    put_pref(c, "company", &json!({ "paper": if letter { "letter" } else { "A4" }, "lang": env.lang }))?;
    let texts: Map<String, Value> = ["quote", "delivery", "invoice", "statement"]
        .iter()
        .map(|k| (k.to_string(), json!({ "subject": t(&format!("mail_text.{k}.subject")), "body": t(&format!("mail_text.{k}.body")) })))
        .collect();
    put_pref(c, "mail_texts", &Value::Object(texts))?;
    put_pref(c, "columns_delivery", &columns(&DELIVERY))?;
    put_pref(c, "columns_packing", &columns(&PACKING))?;
    for (kind, prefix) in NUMBERS {
        c.execute("INSERT OR IGNORE INTO numbers (kind, prefix, next) VALUES (?1, ?2, 1)", (kind, prefix))?;
    }
    let taxes: &[(&str, i64)] = match (country, code) {
        (Some("KR"), _) | (None, "KRW") => &[("first.vat", 10_000)],
        (Some("JP"), _) | (None, "JPY") => &[("first.consumption_tax", 10_000), ("first.consumption_tax", 8_000)],
        _ => &[],
    };
    for (key, rate) in taxes {
        c.execute("INSERT INTO taxes (name, rate) VALUES (?1, ?2)", (t(key), rate))?;
    }
    for key in ["cash", "bank", "card", "cheque", "note"] {
        c.execute("INSERT INTO pay_methods (name) VALUES (?1)", [t(&format!("first.{key}"))])?;
        if key == "bank" {
            put_pref(c, "usual_method", &json!(c.last_insert_rowid()))?;
        }
    }
    Ok(())
}

/// Why the currency cannot be changed, when there are amounts already.
fn locked(c: &Connection) -> Out<Option<&'static str>> {
    let mut own = exists(c, "price_list_items", &[])?;
    let mut sample = false;
    for table in ["docs", "payments", "items", "recurring"] {
        own = own || exists(c, &format!("{table} WHERE sample = 0"), &[])?;
        sample = sample || exists(c, &format!("{table} WHERE sample = 1"), &[])?;
    }
    Ok(if own { Some("prefs.currency_used") } else if sample { Some("prefs.currency_sample") } else { None })
}

pub fn settings(c: &Connection) -> Out<Value> {
    let mut out = unset(&kept_lang(c)?);
    let rows: Vec<(String, String)> = db::all(c, "SELECT key, value FROM prefs", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
    for (key, value) in rows.iter().filter(|(k, _)| PARTS.contains(&k.as_str())) {
        over(&mut out[key.as_str()], &json_of(value), 3);
    }
    for (kind, prefix) in NUMBERS {
        out["numbers"][kind] = json!({ "prefix": prefix, "next": 1 });
    }
    let numbers: Vec<(String, String, i64)> = db::all(c, "SELECT kind, prefix, next FROM numbers", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    for (kind, prefix, next) in numbers {
        out["numbers"][kind] = json!({ "prefix": prefix, "next": next });
    }
    let why = locked(c)?;
    let digits = money::digits(out["currency"]["code"].as_str().unwrap_or_default());
    over(&mut out["currency"], &json!({ "digits": digits, "locked": why.is_some(), "why": why }), 1);
    for which in ["logo", "sign"] {
        out["company"][which] = json!(exists(c, "files WHERE owner = ?1", &[which.to_string().into()])?);
    }
    shown_company(c, &mut out["company"])?;
    Ok(out)
}

/// Text that is not longer than it may be.
fn texts(problems: &mut Vec<Value>, at: &str, given: &Value, most: usize, keys: &[&str]) -> Map<String, Value> {
    let mut out = Map::new();
    for key in keys {
        let Some(text) = given[key].as_str() else { continue };
        if text.chars().count() > most {
            problems.push(problem(&format!("{at}.{key}"), None, "bad.long"));
        }
        out.insert(key.to_string(), json!(text.trim_end()));
    }
    out
}

fn one_of(problems: &mut Vec<Value>, at: &str, given: &Value, allowed: &[&str]) {
    if !given.is_null() && !given.as_str().is_some_and(|v| allowed.contains(&v)) {
        problems.push(problem(at, None, "bad.choice"));
    }
}

fn columns_of(problems: &mut Vec<Value>, at: &str, given: &Value, known: &[&str]) -> Value {
    let mut out: Vec<Value> = vec![];
    for column in given.as_array().into_iter().flatten() {
        let Some(key) = known.iter().find(|k| column["key"] == json!(k)) else { continue };
        if out.iter().any(|o| o["key"] == json!(key)) {
            continue;
        }
        let name = column["name"].as_str().unwrap_or_default().trim();
        if name.chars().count() > 40 {
            problems.push(problem(&format!("{at}.{key}"), None, "bad.long"));
        }
        let fixed = FIXED.contains(key);
        out.push(json!({ "key": key, "name": name, "on": fixed || column["on"].as_bool().unwrap_or(true), "fixed": fixed }));
    }
    for key in known.iter().filter(|k| !out.iter().any(|o| o["key"] == json!(k))).collect::<Vec<_>>() {
        out.push(json!({ "key": key, "name": "", "on": FIXED.contains(key), "fixed": FIXED.contains(key) }));
    }
    Value::Array(out)
}

fn fields_of(problems: &mut Vec<Value>, given: &Value) -> Value {
    let mut out = Map::new();
    for kind in FIELD_KINDS {
        let Some(list) = given[kind].as_array() else { continue };
        let at = format!("fields.{kind}");
        let mut names: Vec<String> = vec![];
        let mut made = vec![];
        for (n, f) in list.iter().enumerate() {
            let name = f["name"].as_str().unwrap_or_default().trim().to_string();
            let key = if name.is_empty() { Some("bad.need") } else if name.chars().count() > 40 { Some("bad.long") } else if names.contains(&name) { Some("bad.name_used") } else { None };
            problems.extend(key.map(|key| problem(&at, Some(n), key)));
            made.push(json!({ "name": name, "need": f["need"].as_bool().unwrap_or(false), "print": f["print"].as_bool().unwrap_or(true) }));
            names.push(name);
        }
        if made.len() > MOST_FIELDS {
            problems.push(problem(&at, None, "bad.fields_many"));
        }
        out.insert(kind.into(), json!(made));
    }
    Value::Object(out)
}

fn numbers_of(c: &Connection, problems: &mut Vec<Value>, given: &Value) -> Out<()> {
    for (kind, _) in NUMBERS {
        let g = &given[kind];
        if let Some(prefix) = g["prefix"].as_str() {
            if prefix.trim().chars().count() > 20 {
                problems.push(problem(&format!("numbers.{kind}.prefix"), None, "bad.long"));
            }
            c.execute("UPDATE numbers SET prefix = ?2 WHERE kind = ?1", (kind, prefix.trim()))?;
        }
        if !g["next"].is_null() {
            match typed(&g["next"]).parse::<i64>().ok().filter(|n| (1..=999_999_999_999).contains(n)) {
                Some(next) => {
                    if c.execute("UPDATE numbers SET next = ?2 WHERE kind = ?1 AND next <> ?2", (kind, next))? > 0 {
                        sample::keep_number(c, kind)?;
                    }
                }
                None => problems.push(problem(&format!("numbers.{kind}.next"), None, "bad.next")),
            }
        }
    }
    Ok(())
}

/// The part of `settings` as it is to be kept, from what was sent.
fn checked(problems: &mut Vec<Value>, part: &str, given: &Value) -> Value {
    match part {
        "company" => {
            let mut out = texts(problems, part, given, 300, &["name", "tax_no", "owner", "phone", "email", "color", "paper", "lang"]);
            out.extend(texts(problems, part, given, 1000, &["address", "bank", "closing"]));
            one_of(problems, "company.paper", &given["paper"], &["A4", "letter"]);
            one_of(problems, "company.lang", &given["lang"], &plugin_kit::LANGS);
            let color = given["color"].as_str().unwrap_or_default();
            if !color.is_empty() && !(color.len() == 7 && color.starts_with('#') && color[1..].bytes().all(|b| b.is_ascii_hexdigit())) {
                problems.push(problem("company.color", None, "bad.choice"));
            }
            Value::Object(out)
        }
        "tax" => {
            one_of(problems, "tax.mode", &given["mode"], &["exclusive", "inclusive"]);
            one_of(problems, "tax.rounding", &given["rounding"], &["half", "down", "up"]);
            Value::Object(texts(problems, part, given, 20, &["mode", "rounding"]))
        }
        "discount" => {
            one_of(problems, "discount.place", &given["place"], &["none", "line", "doc"]);
            one_of(problems, "discount.when", &given["when"], &["before", "after"]);
            Value::Object(texts(problems, part, given, 20, &["place", "when"]))
        }
        "round" => {
            let to = given["to"].as_i64().or_else(|| typed(&given["to"]).parse().ok()).filter(|n| (0..=money::TOP).contains(n));
            if to.is_none() {
                problems.push(problem("round.to", None, "bad.number"));
            }
            json!({ "to": to.unwrap_or(0) })
        }
        // The rest of the account is kept by `mail.connect`, once the server has answered.
        "mail" => Value::Object(texts(problems, part, given, 100, &["name"])),
        "columns_delivery" => columns_of(problems, part, given, &DELIVERY),
        "columns_packing" => columns_of(problems, part, given, &PACKING),
        "fields" => fields_of(problems, given),
        "defaults" => ["quote", "delivery", "invoice"].iter().filter(|k| given[**k].is_object()).map(|k| (k.to_string(), Value::Object(texts(problems, &format!("defaults.{k}"), &given[*k], 5000, &["notes", "terms"])))).collect::<Map<_, _>>().into(),
        "mail_texts" => ["quote", "delivery", "invoice", "statement"].iter().filter(|k| given[**k].is_object()).map(|k| (k.to_string(), Value::Object(texts(problems, &format!("mail_texts.{k}"), &given[*k], 5000, &["subject", "body"])))).collect::<Map<_, _>>().into(),
        _ => given.clone(),
    }
}

pub fn settings_in(c: &Connection, env: &Env, a: &Value) -> Rpc {
    begin(c, env, None)?;
    let patch = a["patch"].as_object().cloned().unwrap_or_default();
    let mut problems = vec![];
    let mut kept = Before::keep(c, &[])?;
    for part in patch.keys() {
        match part.as_str() {
            "numbers" => {
                kept.add(c, "numbers", "kind <> ?1", json!(""))?;
                kept.add(c, "prefs", "key = ?1", json!(sample::NUMBERS))?;
            }
            part => kept.add(c, "prefs", "key = ?1", json!(part))?,
        }
    }
    c.execute_batch("SAVEPOINT settings")?;
    for (part, given) in &patch {
        match part.as_str() {
            "numbers" => numbers_of(c, &mut problems, given)?,
            "currency" => {
                let code = given["code"].as_str().unwrap_or_default();
                if code != currency(c)?.0 {
                    if let Some(why) = locked(c)? {
                        problems.push(problem("currency", None, why));
                    }
                    one_of(&mut problems, "currency", &json!(code), &CURRENCIES);
                    put_pref(c, "currency", &json!({ "code": code }))?;
                }
            }
            part if PARTS.contains(&part) => {
                let mut now = pref(c, part)?.unwrap_or_else(|| json!({}));
                over(&mut now, &checked(&mut problems, part, given), 2);
                if now.to_string().len() > 200_000 {
                    return Err(user("bad.long"));
                }
                put_pref(c, part, &now)?;
            }
            _ => {}
        }
    }
    if !problems.is_empty() {
        c.execute_batch("ROLLBACK TO settings; RELEASE settings")?;
        return Ok(json!({ "ok": false, "problems": problems, "settings": settings(c)? }));
    }
    c.execute_batch("RELEASE settings")?;
    db::bump(c)?;
    // How a screen looks is kept without being asked for and has nothing to take back.
    let undo = if patch.keys().all(|k| k == "ui") { None } else { Some(kept.token(c)?) };
    Ok(json!({ "ok": true, "settings": settings(c)?, "undo": undo }))
}

/// The way of paying a new payment starts with.
pub fn usual_method(c: &Connection) -> Out<Option<i64>> {
    let usual = pref(c, "usual_method")?.as_ref().and_then(id_of);
    if let Some(id) = usual
        && exists(c, "pay_methods WHERE id = ?1 AND hidden = 0", &[id.into()])?
    {
        return Ok(Some(id));
    }
    Ok(db::one(c, "SELECT id FROM pay_methods WHERE hidden = 0 ORDER BY id LIMIT 1", [], |r| r.get(0))?)
}
