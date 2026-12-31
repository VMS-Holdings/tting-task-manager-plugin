//! What a person sets once: who they are, how the paper looks, numbers, and what a new document starts with.
use crate::app::Cx;
use crate::calc::{self, problem};
use crate::db::{count, put_setting, setting};
use crate::rpc::{Out, Rpc, s, user};
use crate::save::{changed, conflict, keep_change, long, stops};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

const PREFS: &str = "prefs";
const LOGO_TOP: usize = 1024 * 1024;
/// Changing one of these is a change of the settings; the rest are habits of the screen.
const FIELDS: [&str; 7] = ["me", "look", "currency", "numbers", "defaults", "methods", "notify"];
const ME: [(&str, usize); 7] = [("company", 200), ("name", 200), ("address", 1000), ("email", 254), ("phone", 60), ("biz_no", 60), ("bank", 300)];
const NOTES: [&str; 4] = ["note_quote", "note_invoice", "conditions_quote", "conditions_invoice"];

/// Where a person lives, as far as money goes: the currency, and the taxes to begin with, named as they are on paper there.
type Place = (&'static str, &'static [(&'static str, &'static str)]);

fn place(country: &str) -> Place {
    match country {
        "KR" => ("KRW", &[("부가세", "10")]),
        "JP" => ("JPY", &[("消費税 10%", "10"), ("消費税 8%", "8")]),
        "FR" => ("EUR", &[("TVA 20%", "20")]),
        "ES" => ("EUR", &[("IVA 21%", "21")]),
        "BR" => ("BRL", &[]),
        "CN" => ("CNY", &[]),
        _ => ("USD", &[]),
    }
}

fn country_of(lang: &str) -> &'static str {
    match lang {
        "ko" => "KR",
        "ja" => "JP",
        "fr" => "FR",
        "es" => "ES",
        "pt-BR" => "BR",
        "zh-Hans" => "CN",
        _ => "US",
    }
}

fn first(currency: &str) -> Value {
    let number = |prefix: &str| json!({ "auto": true, "prefix": prefix, "next": "000001" });
    json!({
        "me": { "company": "", "name": "", "address": "", "email": "", "phone": "", "biz_no": "", "bank": "", "logo": "" },
        "look": { "style": "basic", "color": "black" }, "currency": currency, "numbers": { "quote": number("EST-"), "invoice": number("INV-") },
        "defaults": { "terms": "receipt", "note_quote": "", "note_invoice": "", "conditions_quote": "", "conditions_invoice": "", "disc_after_tax": false, "round_to": 0 },
        "methods": [], "notify": true, "mail": "gmail", "ask_draft_payment": true, "simple": false, "rev": 1,
    })
}

pub fn ready(x: &Cx) -> Out<bool> {
    Ok(count(x.c, "SELECT count(*) FROM settings WHERE key = ?1", [PREFS])? > 0)
}

/// The first settings, once. `country` is empty when the app does not know it.
pub fn begin(x: &Cx, country: &str) -> Out<()> {
    if ready(x)? {
        return Ok(());
    }
    let (currency, taxes) = place(if country.is_empty() { country_of(&x.env.lang) } else { country });
    put_setting(x.c, PREFS, &first(currency))?;
    for (name, rate) in taxes {
        x.c.execute("INSERT INTO taxes (name, rate, created) VALUES (?1, ?2, ?3)", (name, rate, crate::app::now()))?;
    }
    Ok(())
}

/// The settings with the logo as a reference, which is how documents keep it too.
pub fn load(x: &Cx) -> Out<Value> {
    let kept = setting(x.c, PREFS)?;
    Ok(if kept.is_object() { kept } else { first(place(country_of(&x.env.lang)).0) })
}

pub fn currency(x: &Cx) -> Out<String> {
    Ok(s(&load(x)?, "currency"))
}

pub fn is_currency(code: &str) -> bool {
    code.len() == 3 && code.bytes().all(|b| b.is_ascii_uppercase())
}

/// The logo itself for a reference to it.
pub fn logo(x: &Cx, reference: &str) -> Out<String> {
    if !reference.starts_with('@') {
        return Ok(String::new());
    }
    Ok(setting(x.c, &format!("logo:{reference}"))?.as_str().unwrap_or_default().to_string())
}

pub fn shown(x: &Cx) -> Rpc {
    let mut set = load(x)?;
    set["me"]["logo"] = json!(logo(x, &s(&set["me"], "logo"))?);
    Ok(set)
}

fn keep_logo(x: &Cx, data: &str) -> Out<String> {
    let refused = || user("error.logo_big");
    let body = ["data:image/png;base64,", "data:image/jpeg;base64,", "data:image/jpg;base64,"].iter().find_map(|p| data.strip_prefix(p)).ok_or_else(refused)?;
    let bytes = STANDARD.decode(body).map_err(|_| refused())?;
    if bytes.len() > LOGO_TOP || !(bytes.starts_with(b"\x89PNG") || bytes.starts_with(&[0xff, 0xd8])) {
        return Err(refused());
    }
    let mut h = DefaultHasher::new();
    bytes.hash(&mut h);
    let reference = format!("@{:x}", h.finish());
    put_setting(x.c, &format!("logo:{reference}"), &json!(data))?;
    Ok(reference)
}

pub fn save(x: &Cx, args: &Value) -> Rpc {
    let asked = &args["settings"];
    let old = load(x)?;
    if let Some(mut refusal) = conflict(x, "settings", asked, Some(&old), args["force"] == true, &FIELDS)? {
        // Only what is saved now can take back what was changed meanwhile.
        let both: Vec<Value> = refusal["conflict"]["fields"].as_array().into_iter().flatten().filter(|k| k.as_str().is_some_and(|k| !asked[k].is_null())).cloned().collect();
        if !both.is_empty() {
            refusal["conflict"]["fields"] = json!(both);
            refusal["conflict"]["current"] = shown(x)?;
            return Ok(refusal);
        }
    }
    let mut set = old.clone();
    let mut bad = vec![];
    for (k, most) in ME {
        if asked["me"][k].is_string() {
            set["me"][k] = json!(s(&asked["me"], k));
            if long(&s(&asked["me"], k), most) {
                bad.push(problem(format!("me.{k}"), "bad.too_long", json!({})));
            }
        }
    }
    if !s(&asked["me"], "email").is_empty() && !crate::people::is_email(&s(&asked["me"], "email")) {
        bad.push(problem("me.email", "bad.email", json!({})));
    }
    if let Some(data) = asked["me"]["logo"].as_str() {
        set["me"]["logo"] = json!(if data.is_empty() { String::new() } else { keep_logo(x, data)? });
    }
    let mut pick = |at: [&str; 2], from: &[&str]| {
        let given = if at[1].is_empty() { &asked[at[0]] } else { &asked[at[0]][at[1]] };
        let Some(v) = given.as_str() else { return };
        if !from.contains(&v) {
            bad.push(problem(at.join(".").trim_end_matches('.').to_string(), "bad.range", json!({})));
        } else if at[1].is_empty() {
            set[at[0]] = json!(v);
        } else {
            set[at[0]][at[1]] = json!(v);
        }
    };
    pick(["look", "style"], &["basic", "table", "compact"]);
    pick(["look", "color"], &["black", "orange", "blue", "green", "red"]);
    pick(["defaults", "terms"], &calc::TERMS[..7]);
    pick(["mail", ""], &["gmail", "outlook"]);
    if let Some(code) = asked["currency"].as_str().map(str::to_uppercase) {
        if !is_currency(&code) {
            bad.push(problem("currency", "bad.currency", json!({})));
        }
        set["currency"] = json!(code);
    }
    for kind in ["quote", "invoice"] {
        let given = &asked["numbers"][kind];
        if let Some(auto) = given["auto"].as_bool() {
            set["numbers"][kind]["auto"] = json!(auto);
        }
        if given["prefix"].is_string() {
            set["numbers"][kind]["prefix"] = json!(s(given, "prefix"));
            if long(&s(given, "prefix"), 10) {
                bad.push(problem(format!("numbers.{kind}.prefix"), "bad.prefix_long", json!({})));
            }
        }
        let next = s(given, "next");
        if given["next"].is_string() {
            if next.is_empty() || next.len() > 15 || !next.bytes().all(|b| b.is_ascii_digit()) {
                bad.push(problem(format!("numbers.{kind}.next"), "bad.number", json!({})));
            }
            set["numbers"][kind]["next"] = json!(next);
        }
        // Only a number the person chose is checked; what is taken by now is skipped when a document needs one.
        if set["numbers"][kind] != old["numbers"][kind] && set["numbers"][kind]["auto"] == true {
            let number = format!("{}{}", s(&set["numbers"][kind], "prefix"), s(&set["numbers"][kind], "next"));
            if count(x.c, "SELECT count(*) FROM docs WHERE kind = ?1 AND number = ?2", (kind, number))? > 0 {
                bad.push(problem(format!("numbers.{kind}.next"), "bad.number_taken", json!({})));
            }
        }
    }
    for k in NOTES {
        if asked["defaults"][k].is_string() {
            set["defaults"][k] = json!(s(&asked["defaults"], k));
            if long(&s(&asked["defaults"], k), 2000) {
                bad.push(problem(format!("defaults.{k}"), "bad.too_long", json!({})));
            }
        }
    }
    if let Some(on) = asked["defaults"]["disc_after_tax"].as_bool() {
        set["defaults"]["disc_after_tax"] = json!(on);
    }
    if let Some(n) = asked["defaults"]["round_to"].as_i64() {
        if ![0, 1, 10, 100, 1000].contains(&n) {
            bad.push(problem("defaults.round_to", "bad.range", json!({})));
        }
        set["defaults"]["round_to"] = json!(n);
    }
    if let Some(methods) = asked["methods"].as_array() {
        let mut kept: Vec<String> = vec![];
        for m in methods.iter().filter_map(Value::as_str).map(str::trim).filter(|m| !m.is_empty() && !long(m, 40)) {
            if !kept.iter().any(|k| k == m) && kept.len() < 30 {
                kept.push(m.to_string());
            }
        }
        set["methods"] = json!(kept);
    }
    for k in ["notify", "ask_draft_payment", "simple"] {
        if let Some(on) = asked[k].as_bool() {
            set[k] = json!(on);
        }
    }
    if !bad.is_empty() {
        return Ok(stops(bad));
    }
    let fields = changed(&old, &set, &FIELDS);
    if !fields.is_empty() {
        let rev = old["rev"].as_i64().unwrap_or(1) + 1;
        set["rev"] = json!(rev);
        keep_change(x, "settings", 0, rev, &fields)?;
    }
    put_setting(x.c, PREFS, &set)?;
    Ok(json!({ "ok": true, "settings": shown(x)? }))
}

// ---------- numbers ----------
fn after(next: &str) -> String {
    let n: u64 = next.parse().unwrap_or(0);
    format!("{:0width$}", n + 1, width = next.len())
}

/// The first number not used yet. Nothing is taken until a document is saved with it.
pub fn next_number(x: &Cx, kind: &str) -> Out<String> {
    let set = load(x)?;
    let (prefix, mut next) = (s(&set["numbers"][kind], "prefix"), s(&set["numbers"][kind], "next"));
    loop {
        let number = format!("{prefix}{next}");
        if count(x.c, "SELECT count(*) FROM docs WHERE kind = ?1 AND number = ?2", (kind, &number))? == 0 {
            return Ok(number);
        }
        next = after(&next);
    }
}

/// After a number of our own kind is used, the next one is behind it, also when that document is deleted.
pub fn used_number(x: &Cx, kind: &str, number: &str) -> Out<()> {
    let mut set = load(x)?;
    let of = &set["numbers"][kind];
    let next = s(of, "next");
    let Some(used) = number.strip_prefix(&s(of, "prefix")).filter(|n| !n.is_empty() && n.len() <= 15 && n.bytes().all(|b| b.is_ascii_digit())) else { return Ok(()) };
    if used.parse::<u64>().unwrap_or(0) < next.parse::<u64>().unwrap_or(0) {
        return Ok(());
    }
    let wide = format!("{used:0>width$}", width = next.len());
    set["numbers"][kind]["next"] = json!(after(&wide));
    put_setting(x.c, PREFS, &set)?;
    Ok(())
}
