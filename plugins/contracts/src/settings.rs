//! What is there from the first day, and what the person sets once.
use crate::app::Cx;
use crate::db::{count, put_setting, setting};
use crate::rpc::{Out, Rpc, user};
use crate::{alerts, fields, rules};
use serde_json::{Value, json};

const TYPES: [&str; 8] = ["use", "work", "nda", "lease", "labor", "supply", "loan", "etc"];
const CURRENCIES: [&str; 16] = ["KRW", "USD", "EUR", "JPY", "CNY", "GBP", "BRL", "CAD", "AUD", "SGD", "HKD", "CHF", "MXN", "INR", "VND", "IDR"];
/// Countries whose holidays are to be had.
const COUNTRIES: [&str; 30] = [
    "KR", "US", "JP", "CN", "HK", "SG", "VN", "ID", "PH", "AU", "NZ", "CA", "GB", "IE", "FR", "DE", "ES", "PT", "IT", "NL", "BE", "CH", "AT", "SE", "PL", "BR", "MX", "AR", "CL", "CO",
];

fn currency_of(lang: &str) -> &'static str {
    match lang {
        "ko" => "KRW",
        "ja" => "JPY",
        "zh-Hans" => "CNY",
        "es" | "fr" => "EUR",
        "pt-BR" => "BRL",
        _ => "USD",
    }
}

fn country_of(lang: &str) -> &'static str {
    match lang {
        "ko" => "KR",
        "ja" => "JP",
        "zh-Hans" => "CN",
        "es" => "ES",
        "fr" => "FR",
        "pt-BR" => "BR",
        _ => "US",
    }
}

pub fn first(x: &Cx) -> Out<()> {
    // Read when the app was closed: that work does not come back by itself.
    let running = "(SELECT f.contract FROM import_files f JOIN jobs j ON j.kind = 'import' AND j.ref = f.import AND j.state = 'run' WHERE f.contract IS NOT NULL)";
    x.c.execute(&format!("UPDATE contracts SET state = 'fail', why = 'error.lost' WHERE state = 'busy' AND id NOT IN {running}"), [])?;
    if count(x.c, "SELECT count(*) FROM folders", [])? > 0 {
        return Ok(());
    }
    x.c.execute("INSERT INTO folders (name, basic) VALUES (?1, 1)", [x.t("base.folder", &[])])?;
    for key in TYPES {
        fields::add_type(x, key, &x.t(&format!("base.type.{key}"), &[]))?;
    }
    put_setting(x.c, "currency", &json!(currency_of(&x.env.lang)))?;
    alerts::first(x)?;
    rules::first(x)
}

pub fn currency(x: &Cx) -> Out<String> {
    Ok(setting(x.c, "currency")?.as_str().unwrap_or(currency_of(&x.env.lang)).into())
}

/// What the person chose, which is empty when no holidays are wanted; else what the app knows, else a guess by language.
pub fn country(x: &Cx) -> Out<String> {
    Ok(country_in(x.c, &x.env.lang)?)
}

pub fn country_in(c: &rusqlite::Connection, lang: &str) -> rusqlite::Result<String> {
    if let Some(chosen) = setting(c, "country")?.as_str() {
        return Ok(chosen.into());
    }
    let near = setting(c, "country_app")?;
    Ok(near.as_str().filter(|c| COUNTRIES.contains(c)).unwrap_or(country_of(lang)).into())
}

/// How many samples are left: contracts, or what else there still is.
pub fn samples(x: &Cx) -> Out<i64> {
    let n = count(x.c, "SELECT count(*) FROM contracts WHERE sample = 1", [])?;
    if n > 0 {
        return Ok(n);
    }
    let rest = "SELECT (SELECT count(*) FROM reviews WHERE sample = 1) + (SELECT count(*) FROM drafts WHERE sample = 1) + (SELECT count(*) FROM alerts WHERE sample = 1) + (SELECT count(*) FROM folders WHERE sample = 1) + (SELECT count(*) FROM fields WHERE sample = 1)";
    Ok(count(x.c, rest, [])?)
}

pub fn call(x: &Cx, name: &str, a: &Value) -> Rpc {
    if name == "settings.set" {
        for (key, known) in [("currency", CURRENCIES.as_slice()), ("country", COUNTRIES.as_slice())] {
            let Some(v) = a[key].as_str() else { continue };
            if !known.contains(&v) && !(key == "country" && v.is_empty()) {
                return Err(user("error.bad_value"));
            }
            put_setting(x.c, key, &json!(v))?;
        }
    }
    let mut countries: Vec<Value> = COUNTRIES.iter().map(|c| json!({ "code": c, "name": x.t(&format!("srv1.country.{}", c.to_lowercase()), &[]) })).collect();
    countries.sort_by_key(|c| c["name"].as_str().unwrap_or_default().to_string());
    Ok(json!({ "currency": currency(x)?, "currencies": CURRENCIES, "country": country(x)?, "countries": countries, "sample": samples(x)? }))
}
