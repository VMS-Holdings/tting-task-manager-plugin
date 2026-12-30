//! The marketplaces. Each file knows one marketplace and turns its answers into the types here.
pub mod coupang;
pub mod naver;

use crate::net::{Http, Req, Resp, Silent};
use serde_json::{Value, json};

const WORDS_MAX: usize = 400;
/// Marketplaces take only so many calls a second. Waits before each new try.
const PAUSES: [u64; 3] = if cfg!(test) { [0, 0, 0] } else { [600, 1500, 3000] };

/// Courier names as sellers and files write them, and the code both marketplaces give them.
pub const COURIERS: [(&str, &str); 10] = [
    ("CJ대한통운", "CJGLS"),
    ("한진택배", "HANJIN"),
    ("롯데택배", "HYUNDAI"),
    ("우체국택배", "EPOST"),
    ("로젠택배", "KGB"),
    ("경동택배", "KDEXP"),
    ("대신택배", "DAESIN"),
    ("일양로지스", "ILYANG"),
    ("천일택배", "CHUNIL"),
    ("합동택배", "HDEXP"),
];

/// Where goods leave from or come back to, as registered at the marketplace.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub code: String,
    pub name: String,
    pub address: String,
}

/// What a marketplace says about the account behind the keys.
#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    /// The shop's own name, when the marketplace tells it.
    pub name: Option<String>,
    /// `None`: the marketplace did not let us read them.
    pub places: Option<Places>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Places {
    pub ship: Vec<Place>,
    pub back: Vec<Place>,
}

impl Places {
    pub fn json(&self) -> Value {
        let list = |v: &[Place]| v.iter().map(|p| json!({ "code": p.code, "name": p.name, "address": p.address })).collect::<Vec<_>>();
        json!({ "ship": list(&self.ship), "back": list(&self.back) })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Why {
    /// This computer's address is not registered with the keys.
    Ip,
    Key,
    Secret,
    Vendor,
    /// The keys are right, but lack a permission.
    Denied,
    /// This computer's clock is off, so the signature is too old or too new.
    Clock,
    Rate,
    Offline,
    /// The marketplace itself failed.
    Market,
    /// The marketplace read the request and did not take what was in it.
    Refused,
}

impl Why {
    pub fn code(self) -> &'static str {
        match self {
            Why::Ip => "ip",
            Why::Key => "key",
            Why::Secret => "secret",
            Why::Vendor => "vendor",
            Why::Denied => "denied",
            Why::Clock => "clock",
            Why::Rate => "rate",
            Why::Offline => "offline",
            Why::Market => "market",
            Why::Refused => "refused",
        }
    }

    /// The connection stays broken until the seller does something. The others pass by themselves or are not the store's.
    pub fn lasts(self) -> bool {
        matches!(self, Why::Ip | Why::Key | Why::Secret | Why::Vendor | Why::Denied)
    }
}

/// `words`: what the marketplace said, shown as it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Trouble {
    pub why: Why,
    pub words: String,
    /// What was asked for may have been done all the same.
    pub maybe: bool,
}

impl Trouble {
    pub fn new(why: Why, words: &str) -> Self {
        Trouble { why, words: words.trim().chars().take(WORDS_MAX).collect(), maybe: false }
    }

    pub fn json(&self) -> Value {
        json!({ "code": self.why.code(), "words": self.words })
    }
}

impl From<crate::net::Silent> for Trouble {
    fn from(s: crate::net::Silent) -> Self {
        Trouble { maybe: s.maybe, ..Trouble::new(Why::Offline, "") }
    }
}

/// What the seller typed, kept as one secret of the app.
#[derive(Clone, PartialEq)]
pub enum Keys {
    Naver { id: String, secret: String },
    Coupang { vendor: String, access: String, secret: String },
}

impl Keys {
    pub fn read(market: &str, v: &Value) -> Option<Keys> {
        let get = |k: &str| v[k].as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from);
        match market {
            "naver" => Some(Keys::Naver { id: get("id")?, secret: get("secret")? }),
            "coupang" => Some(Keys::Coupang { vendor: get("vendor")?.to_uppercase(), access: get("access")?, secret: get("secret")? }),
            _ => None,
        }
    }

    pub fn json(&self) -> Value {
        match self {
            Keys::Naver { id, secret } => json!({ "id": id, "secret": secret }),
            Keys::Coupang { vendor, access, secret } => json!({ "vendor": vendor, "access": access, "secret": secret }),
        }
    }

    pub fn market(&self) -> &'static str {
        match self {
            Keys::Naver { .. } => "naver",
            Keys::Coupang { .. } => "coupang",
        }
    }

    /// Tells two accounts of one marketplace apart. Not secret.
    pub fn account(&self) -> &str {
        match self {
            Keys::Naver { id, .. } => id,
            Keys::Coupang { vendor, .. } => vendor,
        }
    }

    pub fn open<'a>(&self, http: &'a dyn Http) -> Result<Shop<'a>, Trouble> {
        Ok(match self {
            Keys::Naver { id, secret } => Shop::Naver(naver::Naver::open(http, id, secret)?),
            Keys::Coupang { vendor, access, secret } => Shop::Coupang(coupang::Coupang::open(http, vendor, access, secret)?),
        })
    }

    /// Asks the marketplace who these keys belong to.
    pub fn look(&self, http: &dyn Http) -> Result<Seen, Trouble> {
        match self {
            Keys::Naver { id, secret } => naver::look(http, id, secret),
            Keys::Coupang { vendor, access, secret } => coupang::look(http, vendor, access, secret),
        }
    }
}

pub enum Shop<'a> {
    Naver(naver::Naver<'a>),
    Coupang(coupang::Coupang<'a>),
}

impl Shop<'_> {
    pub fn categories(&self) -> Result<Vec<(String, String)>, Trouble> {
        match self {
            Shop::Naver(n) => n.categories(),
            Shop::Coupang(c) => c.categories(),
        }
    }
}

/// Sends until the marketplace stops saying "too many".
fn patient(http: &dyn Http, req: impl Fn() -> Req) -> Result<Resp, Silent> {
    for pause in PAUSES {
        let r = http.send(req())?;
        if r.status != 429 {
            return Ok(r);
        }
        std::thread::sleep(std::time::Duration::from_millis(pause));
    }
    http.send(req())
}

/// Letters that mean something in an address, written as `%XX`.
pub fn escaped(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Reasons that read the same at every marketplace.
fn common(r: &Resp, words: &str) -> Option<Trouble> {
    match r.status {
        429 => Some(Trouble::new(Why::Rate, words)),
        500.. => Some(Trouble { maybe: true, ..Trouble::new(Why::Market, words) }),
        _ => None,
    }
}

/// A number or a string, as text.
pub fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn joined(parts: &[&Value]) -> String {
    parts.iter().map(|v| text(v)).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ")
}
