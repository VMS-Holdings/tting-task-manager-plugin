//! The two public addresses: rates of a day and public holidays. Only currencies, dates and a country go out.
use crate::dates;
use serde_json::Value;
use std::time::Duration;

fn get(url: &str) -> Option<Value> {
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(8)).build();
    serde_json::from_str(&agent.get(url).call().ok()?.into_string().ok()?).ok()
}

fn letters(code: &str, n: usize) -> bool {
    code.len() == n && code.bytes().all(|b| b.is_ascii_uppercase())
}

/// How much one `currency` was in `base` on `date`, as decimals in text, and the day the rate is of.
pub fn rate(currency: &str, base: &str, date: &str) -> Option<(String, String)> {
    if !letters(currency, 3) || !letters(base, 3) || dates::parse(date).is_none() {
        return None;
    }
    if currency == base {
        return Some(("1".into(), date.into()));
    }
    let ask = |day: &str| read_rate(&get(&format!("https://api.frankfurter.dev/v1/{day}?base={currency}&symbols={base}"))?, base);
    // Days still to come are not found there.
    ask(date).or_else(|| ask("latest").filter(|(_, of)| of.as_str() < date))
}

fn read_rate(reply: &Value, base: &str) -> Option<(String, String)> {
    let rate = reply["rates"][base].as_f64().filter(|r| r.is_finite() && *r > 0.0)?;
    let day = reply["date"].as_str().filter(|d| dates::parse(d).is_some())?;
    // `f64` is written without an exponent, unlike a JSON number.
    Some((rate.to_string(), day.to_string()))
}

/// Dates of the public holidays of the whole country.
pub fn holidays(country: &str, year: i64) -> Option<Vec<String>> {
    if !letters(country, 2) || !(1975..=2100).contains(&year) {
        return None;
    }
    read_holidays(&get(&format!("https://date.nager.at/api/v3/PublicHolidays/{year}/{country}"))?)
}

fn read_holidays(reply: &Value) -> Option<Vec<String>> {
    let public = |h: &&Value| h["global"] == true && h["types"].as_array().is_none_or(|t| t.iter().any(|t| t == "Public"));
    let mut days: Vec<String> = reply.as_array()?.iter().filter(public).filter_map(|h| h["date"].as_str()).filter(|d| dates::parse(d).is_some()).map(String::from).collect();
    days.sort();
    days.dedup();
    Some(days)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_rate_is_decimals_in_text() {
        let reply = |r: Value| json!({ "date": "2026-12-24", "rates": { "KRW": r } });
        assert_eq!(read_rate(&reply(json!(1450.3)), "KRW"), Some(("1450.3".into(), "2026-12-24".into())));
        assert_eq!(read_rate(&reply(json!(0.000054262)), "KRW").unwrap().0, "0.000054262");
        assert_eq!(read_rate(&reply(json!(18429)), "KRW").unwrap().0, "18429");
        for bad in [reply(json!(0)), reply(json!(-1)), reply(json!("x")), json!({ "message": "not found" }), json!({ "date": "x", "rates": { "KRW": 1 } }), json!([])] {
            assert_eq!(read_rate(&bad, "KRW"), None);
        }
    }

    #[test]
    fn odd_questions_are_not_sent() {
        assert_eq!(rate("USD", "USD", "2026-12-24"), Some(("1".into(), "2026-12-24".into())));
        for (c, b, d) in [("usd", "KRW", "2026-12-24"), ("USD", "KRW&x=1", "2026-12-24"), ("USD", "KRW", "2026-02-30"), ("", "", "")] {
            assert_eq!(rate(c, b, d), None);
        }
        assert_eq!(holidays("K/", 2026), None);
        assert_eq!(holidays("KR", 1), None);
    }

    #[test]
    fn holidays_of_the_whole_country_only() {
        let day = |d: &str, global: bool, kind: &str| json!({ "date": d, "global": global, "types": [kind] });
        let all = json!([day("2027-02-08", true, "Public"), day("2027-01-01", true, "Public"), day("2027-01-01", true, "Public"), day("2027-03-26", false, "Public"), day("2027-10-11", true, "Bank"), day("x", true, "Public")]);
        assert_eq!(read_holidays(&all), Some(vec!["2027-01-01".into(), "2027-02-08".into()]));
        assert_eq!(read_holidays(&json!({ "status": 404 })), None);
    }

    #[test]
    #[ignore = "asks the real addresses"]
    fn live() {
        println!("{:?}", rate("USD", "KRW", "2026-12-26"));
        println!("{:?}", rate("USD", "KRW", "2027-06-01"));
        assert_eq!(rate("USD", "KRW", "2026-12-26").unwrap().1, "2026-12-24");
        assert_eq!(rate("XXX", "KRW", "2026-12-24"), None);
        assert!(holidays("KR", 2027).unwrap().contains(&"2027-01-01".to_string()));
        assert_eq!(holidays("ZZ", 2027), None);
    }
}
