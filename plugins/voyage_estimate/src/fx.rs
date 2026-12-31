//! Today's rate between two currencies, asked for only when the person presses for it.
use plugin_kit::App;
use plugin_kit::db;
use plugin_kit::rpc::{Rpc, user};
use plugin_kit::serde_json::{Value, from_str, json};
use std::time::Duration;

const HOST: &str = "https://api.frankfurter.dev/v1/latest";
const TIMEOUT: Duration = Duration::from_secs(6);

fn code(s: &str) -> Option<String> {
    let s = s.trim().to_uppercase();
    (s.len() == 3 && s.bytes().all(|b| b.is_ascii_uppercase())).then_some(s)
}

fn net(url: &str) -> Result<String, String> {
    let agent = ureq::AgentBuilder::new().timeout(TIMEOUT).build();
    agent.get(url).call().map_err(|e| e.to_string())?.into_string().map_err(|e| e.to_string())
}

/// `{rate, date, kept}`: 1 `from` is `rate` `to`. `kept` when it is the last one received and not today's answer.
pub fn rate(app: &App, from: &str, to: &str) -> Rpc {
    rate_by(app, from, to, net)
}

fn rate_by(app: &App, from: &str, to: &str, get: impl Fn(&str) -> Result<String, String>) -> Rpc {
    let (Some(from), Some(to)) = (code(from), code(to)) else { return Err(user("error.fx")) };
    if from == to {
        return Ok(json!({ "rate": 1, "date": chrono::Utc::now().format("%Y-%m-%d").to_string(), "kept": false }));
    }
    let key = format!("fx.{from}.{to}");
    let found = get(&format!("{HOST}?base={from}&symbols={to}")).map_err(|e| eprintln!("rate: {e}")).ok().and_then(|text| {
        let v: Value = from_str(&text).ok()?;
        let rate = v["rates"][&to].as_f64().filter(|r| r.is_finite() && *r > 0.0)?;
        Some(json!({ "rate": rate, "date": v["date"].as_str()? }))
    });
    let c = app.db()?;
    let (mut out, kept) = match found {
        Some(v) => {
            db::put_setting(&c, &key, &v)?;
            (v, false)
        }
        None => (db::setting(&c, &key)?, true),
    };
    if !out["rate"].is_number() {
        return Err(user("error.fx"));
    }
    out["kept"] = json!(kept);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_last_rate_for_when_there_is_no_answer() {
        let app = App::test(crate::app::This, env!("CARGO_MANIFEST_DIR"), "en");
        let none = |_: &str| Err("offline".to_string());
        assert_eq!(rate_by(&app, "EUR", "USD", none).unwrap_err().1, "error.fx");
        let good = |url: &str| {
            assert!(url.ends_with("?base=EUR&symbols=USD"), "{url}");
            Ok(r#"{"amount":1.0,"base":"EUR","date":"2026-12-30","rates":{"USD":1.1}}"#.to_string())
        };
        assert_eq!(rate_by(&app, "eur", "USD", good).unwrap(), json!({ "rate": 1.1, "date": "2026-12-30", "kept": false }));
        assert_eq!(rate_by(&app, "EUR", "USD", none).unwrap(), json!({ "rate": 1.1, "date": "2026-12-30", "kept": true }));
        assert_eq!(rate_by(&app, "EUR", "USD", |_| Ok("<html>".into())).unwrap()["kept"], true);
        assert!(rate_by(&app, "USD", "EUR", none).is_err(), "the other way round is another rate");
        assert!(rate_by(&app, "EUR&x", "USD", good).is_err());
    }
}
