//! Ports and which rules they fall under.
use serde_json::{Value, json};
use std::sync::LazyLock;

/// A line of `ports.txt`: `code|name|sub|Korean names`. Written by hand from UN/LOCODE; `sub` tells apart the parts of a country with rules of their own.
pub struct Entry {
    pub code: &'static str,
    pub name: &'static str,
    sub: &'static str,
    ko: &'static str,
}

impl Entry {
    /// Is `want` one of its names? `want` is `plain`. A Korean name may end in the word for port.
    fn called(&self, want: &str) -> bool {
        plain(self.name) == want || self.ko.split(',').any(|k| !k.is_empty() && (k == want || want.strip_suffix('항') == Some(k)))
    }
}

pub static PORTS: LazyLock<Vec<Entry>> = LazyLock::new(|| {
    include_str!("ports.txt")
        .lines()
        .filter_map(|l| {
            let mut p = l.split('|');
            Some(Entry { code: p.next()?, name: p.next()?, sub: p.next()?, ko: p.next()? })
        })
        .collect()
});

const EU: &str = "AT BE BG HR CY CZ DK EE FI FR DE GR HU IE IT LV LT LU MT NL PL PT RO SK SI ES SE";
const OUTERMOST_FR: &str = "GF GP MQ RE YT MF";
/// ISO 3166-1, with XK and the XZ of UN/LOCODE for places at sea.
const COUNTRIES: &str = "AD AE AF AG AI AL AM AO AQ AR AS AT AU AW AX AZ BA BB BD BE BF BG BH BI BJ BL BM BN BO BQ BR BS BT BV BW BY BZ CA CC CD CF CG CH CI CK CL CM CN CO CR CU CV CW CX CY CZ DE DJ DK DM DO DZ EC EE EG EH ER ES ET FI FJ FK FM FO FR GA GB GD GE GF GG GH GI GL GM GN GP GQ GR GS GT GU GW GY HK HM HN HR HT HU ID IE IL IM IN IO IQ IR IS IT JE JM JO JP KE KG KH KI KM KN KP KR KW KY KZ LA LB LC LI LK LR LS LT LU LV LY MA MC MD ME MF MG MH MK ML MM MN MO MP MQ MR MS MT MU MV MW MX MY MZ NA NC NE NF NG NI NL NO NP NR NU NZ OM PA PE PF PG PH PK PL PM PN PR PS PT PW PY QA RE RO RS RU RW SA SB SC SD SE SG SH SI SJ SK SL SM SN SO SR SS ST SV SX SY SZ TC TD TF TG TH TJ TK TL TM TN TO TR TT TV TW TZ UA UG UM US UY UZ VA VC VE VG VI VN VU WF WS XK XZ YE YT ZA ZM ZW";
/// Regions a person can choose when a port has no code.
pub const REGIONS: [&str; 8] = ["eu", "eea", "gb", "ni", "om_fr", "om_es", "om_pt", "other"];

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Port {
    pub code: String,
    pub name: String,
    /// One of `REGIONS`, or empty when it is not known.
    pub region: String,
}

fn has(list: &str, country: &str) -> bool {
    list.split(' ').any(|c| c == country)
}

/// None when the first two letters are not of a country we could place.
pub fn region_of(code: &str) -> Option<&'static str> {
    let country = code.get(..2)?;
    if !has(COUNTRIES, country) {
        return None;
    }
    let sub = PORTS.iter().find(|p| p.code == code).map_or("", |p| p.sub);
    Some(match (country, sub) {
        ("ES", "IC") => "om_es",
        ("PT", "20" | "30") => "om_pt",
        ("GB", "NIR") => "ni",
        ("GB", _) => "gb",
        ("NO" | "IS", _) => "eea",
        (c, _) if has(OUTERMOST_FR, c) => "om_fr",
        (c, _) if has(EU, c) => "eu",
        _ => "other",
    })
}

impl Port {
    pub fn by_code(code: &str) -> Option<Port> {
        let code = code.trim().to_uppercase().replace(' ', "");
        if code.len() != 5 || !code.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return None;
        }
        let region = region_of(&code)?;
        let name = PORTS.iter().find(|p| p.code == code).map_or(code.clone(), |p| p.name.into());
        Some(Port { code, name, region: region.into() })
    }

    /// The one port with exactly this name.
    pub fn by_name(name: &str) -> Option<Port> {
        let want = plain(name);
        let mut found = PORTS.iter().filter(|p| p.called(&want));
        let first = found.next()?;
        found.next().is_none().then(|| Port::by_code(first.code)).flatten()
    }

    pub fn load(kept: &str) -> Option<Port> {
        let mut p = kept.splitn(3, '|');
        let (code, name, region) = (p.next()?, p.next()?, p.next()?);
        Some(Port { code: code.into(), name: name.into(), region: region.into() })
    }

    pub fn kept(&self) -> String {
        format!("{}|{}|{}", self.code, self.name.replace('|', "/"), self.region)
    }

    pub fn json(&self) -> Value {
        json!({ "code": self.code, "name": self.name, "region": self.region })
    }

    pub fn shown(&self) -> &str {
        if self.name.is_empty() { &self.code } else { &self.name }
    }

    /// EU and EEA ports with the outermost regions, as EU MRV and the EU ETS count them.
    pub fn in_eu(&self) -> bool {
        ets(&self.region)
    }

    /// For a file: the code of a listed port, else `name [code or region]`.
    pub fn text(&self) -> String {
        if PORTS.iter().any(|p| p.code == self.code && p.name == self.name) {
            self.code.clone()
        } else {
            format!("{} [{}]", self.name, if self.code.is_empty() { &self.region } else { &self.code })
        }
    }

    /// From a file or a message. A place that is not in the list has no region.
    pub fn read(text: &str) -> Option<Port> {
        // These three have a meaning where ports are kept and exported.
        let tidy = |t: &str| t.replace(['|', '[', ']'], "/").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect::<String>();
        let text = text.trim();
        if let Some((name, tail)) = text.strip_suffix(']').and_then(|t| t.rsplit_once('[')) {
            let (name, tail) = (tidy(name), tail.trim());
            if tail.is_empty() || REGIONS.contains(&tail) {
                return Some(Port { code: String::new(), name, region: tail.into() });
            }
            if let Some(p) = Port::by_code(tail) {
                return Some(Port { name: if name.is_empty() { p.name } else { name }, ..p });
            }
        }
        let listed = |t: &str| PORTS.iter().find(|p| p.code.eq_ignore_ascii_case(&t.replace(' ', ""))).and_then(|p| Port::by_code(p.code));
        let first = text.split([',', '(', '/']).next().unwrap_or_default().trim();
        let bare = first.to_uppercase().replace("PORT OF ", "").trim_end_matches(" PORT").to_string();
        let inside = text.split(['(', ')', ',', '/']).skip(1).find_map(listed);
        let named = || [text, first, &bare].iter().find_map(|t| Port::by_name(t));
        let found = listed(text).or_else(named).or_else(|| listed(first)).or(inside);
        found.or_else(|| (!plain(text).is_empty()).then(|| Port { name: tidy(text), ..Port::default() }))
    }

    /// The same place, by code when both have one.
    pub fn same(&self, other: &Port) -> bool {
        if self.code.is_empty() || other.code.is_empty() { plain(&self.name) == plain(&other.name) } else { self.code == other.code }
    }
}

pub fn korean(code: &str) -> impl Iterator<Item = &'static str> {
    PORTS.iter().filter(move |p| !p.code.is_empty() && p.code == code).flat_map(|p| p.ko.split(',')).filter(|k| !k.is_empty())
}

pub fn plain(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// `exact` is the one port that is called just so.
pub fn search(q: &str, most: usize) -> Vec<Value> {
    let want = plain(q);
    if want.is_empty() {
        return vec![];
    }
    let mut hits: Vec<(u8, &Entry)> = PORTS
        .iter()
        .filter_map(|p| {
            let (code, name) = (p.code.to_lowercase(), plain(p.name));
            let rank = if code == want || p.called(&want) { 0 } else if name.starts_with(&want) || p.ko.split(',').any(|k| k.starts_with(&want)) { 1 } else if code.starts_with(&want) || code[2..].starts_with(&want) { 2 } else if name.contains(&want) || p.ko.contains(&want) { 3 } else { return None };
            Some((rank, p))
        })
        .collect();
    hits.sort_by_key(|(rank, p)| (*rank, p.name));
    let one = hits.iter().filter(|h| h.0 == 0).count() == 1;
    let line = |(rank, p): (u8, &Entry)| {
        let mut v = Port::by_code(p.code)?.json();
        v["ko"] = json!(p.ko.split(',').next());
        v["exact"] = json!(one && rank == 0);
        Some(v)
    };
    hits.into_iter().take(most).filter_map(line).collect()
}

fn outermost(r: &str) -> bool {
    r.starts_with("om_")
}

fn state_of(r: &str) -> &str {
    r.trim_start_matches("om_")
}

fn ets(r: &str) -> bool {
    matches!(r, "eu" | "eea") || outermost(r)
}

fn fueleu(r: &str) -> bool {
    r == "eu" || outermost(r)
}

/// The share of a voyage each rule counts, and of the stay in port after it. `why` is a locale key under `why`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Scope {
    pub eu: f64,
    pub uk: f64,
    pub fueleu: f64,
    pub known: bool,
    pub why: &'static str,
}

/// An outermost region and its own country: the port itself has a code of France, Spain or Portugal, or is another of its outermost regions.
fn own_outermost(a: &Port, b: &Port) -> bool {
    let country = |p: &Port| match (state_of(&p.region), p.code.get(..2)) {
        ("fr", _) | (_, Some("FR")) => "FR",
        ("es", _) | (_, Some("ES")) => "ES",
        ("pt", _) | (_, Some("PT")) => "PT",
        _ => "",
    };
    (outermost(&a.region) || outermost(&b.region)) && !country(a).is_empty() && country(a) == country(b)
}

pub fn at_sea(from: Option<&Port>, to: Option<&Port>, year: i64) -> Scope {
    let known = |p: Option<&Port>| p.is_some_and(|p| !p.region.is_empty());
    let (Some(a), Some(b)) = (from.filter(|_| known(from)), to.filter(|_| known(to))) else {
        return Scope { why: "unknown", ..Scope::default() };
    };
    let (ra, rb) = (a.region.as_str(), b.region.as_str());
    let exempt = year <= 2030 && own_outermost(a, b);
    let (eu, why) = match (ets(ra), ets(rb)) {
        _ if exempt => (0.0, "outermost"),
        (true, true) => (1.0, "within"),
        (true, false) => (0.5, "outbound"),
        (false, true) => (0.5, "inbound"),
        _ => (0.0, "outside"),
    };
    let british = |r: &str| matches!(r, "gb" | "ni");
    let uk = if !british(ra) || !british(rb) { 0.0 } else if ra == rb { 1.0 } else { 0.5 };
    let why = match uk {
        1.0 => "uk_within",
        0.5 => "uk_ni",
        _ => why,
    };
    let fueleu = match (fueleu(ra), fueleu(rb)) {
        (true, true) if !outermost(ra) && !outermost(rb) => 1.0,
        (false, false) => 0.0,
        _ => 0.5,
    };
    Scope { eu, uk, fueleu, known: true, why }
}

/// In the port `port`, after a voyage counted as `voyage`.
pub fn in_port(port: Option<&Port>, voyage: Option<Scope>) -> Scope {
    let Some(p) = port.filter(|p| !p.region.is_empty()) else { return Scope { why: "unknown", ..Scope::default() } };
    let r = p.region.as_str();
    let exempt = voyage.is_some_and(|v| v.why == "outermost");
    let british = matches!(r, "gb" | "ni");
    let why = if exempt { "outermost" } else if ets(r) { "berth_eu" } else if british { "berth_uk" } else { "outside" };
    let share = |yes: bool| if yes { 1.0 } else { 0.0 };
    Scope { eu: share(ets(r) && !exempt), uk: share(british), fueleu: share(fueleu(r)), known: true, why }
}
