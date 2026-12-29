//! Reads JSON from Instagram. The address holds the access token, so it is never written to the log.
use serde_json::Value;
use std::io::Read;
use std::time::Duration;

const MAX_BODY: u64 = 8 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub enum Fail {
    Auth,
    Rate,
    Network,
    Said(i64),
}

impl Fail {
    pub fn key(&self) -> &'static str {
        match self {
            Fail::Auth => "error.token",
            Fail::Rate => "error.rate",
            Fail::Network => "error.network",
            Fail::Said(_) => "error.insta",
        }
    }
}

pub trait Http: Send + Sync {
    /// The status and the body. `Err` only when nothing came back.
    fn get(&self, url: &str) -> Result<(u16, Vec<u8>), Fail>;
}

/// The JSON of an answer, or why it is not one. Errors: developers.facebook.com/docs/graph-api/guides/error-handling
pub fn json(http: &dyn Http, url: &str) -> Result<Value, Fail> {
    let (status, body) = http.get(url)?;
    let v: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let error = &v["error"];
    if (200..300).contains(&status) && error.is_null() && v.is_object() {
        return Ok(v);
    }
    let code = error["code"].as_i64().unwrap_or(i64::from(status));
    eprintln!("instagram: status {status}, code {code}, subcode {}", error["error_subcode"]);
    Err(match code {
        102 | 190 | 401 => Fail::Auth,
        4 | 17 | 32 | 429 | 613 | 80002 => Fail::Rate,
        500..=599 => Fail::Network,
        _ => Fail::Said(code),
    })
}

pub struct Real;

/// Debug builds send every call to `MARKETING_MOCK` instead: `https://a.com/b` becomes `<mock>/a.com/b`.
fn target(url: &str) -> String {
    #[cfg(debug_assertions)]
    if let Ok(mock) = std::env::var("MARKETING_MOCK")
        && let Some((_, rest)) = url.split_once("://")
    {
        return format!("{mock}/{rest}");
    }
    url.to_string()
}

impl Http for Real {
    fn get(&self, url: &str) -> Result<(u16, Vec<u8>), Fail> {
        let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout(Duration::from_secs(30)).redirects(0).build();
        let r = match agent.get(&target(url)).call() {
            Ok(r) | Err(ureq::Error::Status(_, r)) => r,
            Err(ureq::Error::Transport(e)) => {
                eprintln!("instagram: {:?}", e.kind());
                return Err(Fail::Network);
            }
        };
        let (status, mut body) = (r.status(), vec![]);
        r.into_reader().take(MAX_BODY).read_to_end(&mut body).map_err(|_| Fail::Network)?;
        Ok((status, body))
    }
}
