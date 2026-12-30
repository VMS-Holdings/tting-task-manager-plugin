//! HTTP for the marketplaces and suppliers. Callers take a `&dyn Http`, so tests answer from memory.
use serde_json::Value;
use std::io::Read;
use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
use std::time::Duration;

const MAX_BODY: u64 = 40 * 1024 * 1024;

pub enum Body {
    None,
    Form(Vec<(&'static str, String)>),
    Json(Value),
    /// Content type and bytes.
    Bytes(String, Vec<u8>),
}

pub struct Req {
    pub method: &'static str,
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: Body,
    /// The address came from a person or a page: refuse ones inside this computer's network.
    pub public_only: bool,
}

impl Req {
    pub fn new(method: &'static str, url: impl Into<String>, body: Body) -> Self {
        Req { method, url: url.into(), headers: vec![], body, public_only: false }
    }

    pub fn get(url: impl Into<String>) -> Self {
        Req::new("GET", url, Body::None)
    }

    pub fn header(mut self, k: &'static str, v: impl Into<String>) -> Self {
        self.headers.push((k, v.into()));
        self
    }

    pub fn public(mut self) -> Self {
        self.public_only = true;
        self
    }
}

#[derive(Debug, Clone, Default)]
pub struct Resp {
    pub status: u16,
    pub kind: String,
    pub body: Vec<u8>,
}

impl Resp {
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }
}

/// No answer came.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Silent {
    /// The request may have arrived, so what it asked for may be done.
    pub maybe: bool,
}

pub trait Http: Send + Sync {
    /// Any status is an `Ok`.
    fn send(&self, req: Req) -> Result<Resp, Silent>;
}

pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let o = v.octets();
            !(v.is_private()
                || v.is_loopback()
                || v.is_link_local()
                || v.is_broadcast()
                || v.is_documentation()
                || v.is_multicast()
                || o[0] == 0
                || o[0] >= 240
                || (o[0] == 198 && matches!(o[1], 18 | 19))
                || (o[0] == 192 && o[1] == 0 && o[2] == 0)
                || (o[0] == 100 && (64..128).contains(&o[1])))
        }
        // Only the global range, without the parts that carry an IPv4 address.
        IpAddr::V6(v) => {
            let s = v.segments();
            (s[0] & 0xe000) == 0x2000 && s[0] != 0x2002 && (s[0], s[1]) != (0x2001, 0) && (s[0], s[1]) != (0x2001, 0xdb8)
        }
    }
}

fn public_addresses(netloc: &str) -> std::io::Result<Vec<SocketAddr>> {
    let found: Vec<SocketAddr> = netloc.to_socket_addrs()?.filter(|a| is_public(a.ip())).collect();
    if found.is_empty() { Err(std::io::Error::other("not a public address")) } else { Ok(found) }
}

pub struct Real;

/// Debug builds send every call to `SELLER_MOCK` instead: `https://a.com/b` becomes `<mock>/a.com/b`.
fn target(url: &str) -> String {
    #[cfg(debug_assertions)]
    if let Ok(mock) = std::env::var("SELLER_MOCK")
        && let Some((_, rest)) = url.split_once("://")
    {
        return format!("{mock}/{rest}");
    }
    url.to_string()
}

impl Http for Real {
    fn send(&self, req: Req) -> Result<Resp, Silent> {
        use ureq::ErrorKind::{ConnectionFailed, Dns, InvalidUrl, UnknownScheme};
        let url = target(&req.url);
        // Keys go to one marketplace only, so only a supplier's page may send us elsewhere.
        let mut agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(8)).timeout(Duration::from_secs(45)).redirects(if req.public_only { 5 } else { 0 });
        if req.public_only && url == req.url {
            agent = agent.resolver(public_addresses);
        }
        let mut call = agent.build().request(req.method, &url);
        for (k, v) in &req.headers {
            call = call.set(k, v);
        }
        let sent = match req.body {
            Body::None => call.call(),
            Body::Form(f) => call.send_form(&f.iter().map(|(k, v)| (*k, v.as_str())).collect::<Vec<_>>()),
            Body::Json(v) => call.set("Content-Type", "application/json;charset=UTF-8").send_string(&v.to_string()),
            Body::Bytes(kind, b) => call.set("Content-Type", &kind).send_bytes(&b),
        };
        let r = match sent {
            Ok(r) | Err(ureq::Error::Status(_, r)) => r,
            Err(ureq::Error::Transport(e)) => {
                eprintln!("http {:?}", e.kind());
                return Err(Silent { maybe: !matches!(e.kind(), Dns | ConnectionFailed | InvalidUrl | UnknownScheme) });
            }
        };
        let (status, kind) = (r.status(), r.header("content-type").unwrap_or_default().to_string());
        let mut body = Vec::new();
        r.into_reader().take(MAX_BODY).read_to_end(&mut body).map_err(|_| Silent { maybe: true })?;
        Ok(Resp { status, kind, body })
    }
}

/// This computer's address as the marketplaces see it. The seller registers it with their keys.
pub fn my_ip(http: &dyn Http) -> Option<String> {
    let r = http.send(Req::get("https://checkip.amazonaws.com/")).ok().filter(|r| r.status == 200)?;
    let ip: IpAddr = std::str::from_utf8(&r.body).ok()?.trim().parse().ok()?;
    Some(ip.to_string())
}
