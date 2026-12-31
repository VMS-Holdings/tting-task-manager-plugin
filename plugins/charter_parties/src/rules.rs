//! Reads the terms out of a recap without a model. The same functions take the values out of the lines a model points at, so that no
//! number or day ever comes from the model alone.
use crate::clock;
use crate::doc::{self, NAME, text, whole};
use crate::save::sends;
use crate::words::{self, Is, Tok, day, doubt, find_range, num_at, period, rates, tokens, window};
use chrono::NaiveDate;
use plugin_kit::serde_json::{Value, json};
use std::ops::Range as Span;

#[derive(Debug, Clone)]
pub struct Item {
    pub at: String,
    /// Key of the name of the field under `f`.
    pub label: &'static str,
    pub value: Value,
    pub quote: String,
    /// Bytes of the text.
    pub span: Option<Span<usize>>,
    pub check: Option<&'static str>,
    pub count: Option<Count>,
}

/// A day of an item that is told only as so long after the delivery or before the redelivery.
#[derive(Debug, Clone, PartialEq)]
pub struct Count {
    pub base: &'static str,
    pub n: i64,
    pub months: u32,
}

/// What the lines are read for.
pub struct Reader<'a> {
    pub kind: &'a str,
    pub side: &'a str,
    pub after: Option<NaiveDate>,
    pub today: NaiveDate,
    pub t: &'a dyn Fn(&str) -> String,
    pub out: Vec<Item>,
    /// A picture has no text to point into.
    pub loose: bool,
}

const OWNER: &[&str] = &["OWNERS", "OWNER", "OWS", "OWN", "DISPONENT", "선주"];
const CHARTERER: &[&str] = &["CHARTERERS", "CHARTERER", "CHTRS", "CHRTS", "CHRTRS", "CHTR", "용선자", "SHIPPER", "SHIPPERS", "화주"];
const FUELS: &[&str] = &["VLSFO", "LSFO", "HSFO", "ULSFO", "IFO", "HFO", "LSMGO", "MGO", "MDO", "LNG"];
const TONS: &[&str] = &["MT", "MTS", "TONS", "TONNES", "TON", "톤", "CBM"];
const STOP: &[&str] = &["OR", "BUILT", "BLT", "DWT", "FLAG", "IN", "AT", "ATDNSHINC", "ANY", "ON", "PORT", "ETA", "WITH", "BASIS", "HIRE", "DELIVERY", "DELY", "REDELIVERY", "LAYCAN", "FREIGHT", "FRT", "PERIOD"];
const DELIVERY: &[&str] = &["DELIVERY", "DELY", "DEL", "인도", "인도항"];
const REDELIVERY: &[&str] = &["REDELIVERY", "REDELY", "REDEL", "반선", "반선항"];
/// What stands between the word delivery and the port.
const PLACE_WORDS: &[&str] = &["DLOSP", "APS", "AFSPS", "TAKING", "ARRIVAL", "DROPPING", "LAST", "OUTWARD", "SEA", "PILOT", "DOP", "PASSING", "PORT", "AT", "ON", "RANGE", "ONE", "SAFE", "SP", "SB", "INBOUND", "OUTBOUND"];

fn has(t: &[Tok], all: &[&str]) -> bool {
    t.iter().any(|x| x.word(all))
}

/// Two words with a sign between, such as `C/P`.
fn pair(t: &[Tok], a: &str, b: &str) -> Option<usize> {
    t.windows(3).position(|w| w[0].word(&[a]) && w[1].is == Is::Sign && w[2].word(&[b]))
}

fn sign(t: Option<&Tok>, all: &str) -> bool {
    t.is_some_and(|x| x.is == Is::Sign && all.contains(x.s))
}

const FREIGHT: &[&str] = &["FREIGHT", "FRT", "운임"];
const DEMURRAGE: &[&str] = &["DEMURRAGE", "DEM", "DEMM", "체선료"];
const HIRE: &[&str] = &["HIRE", "용선료"];
const TOLERANCE: &[&str] = &["MOLOO", "MOLCO", "MOL", "MOO", "MCO", "LOO", "LCO", "MORE", "CHOPT", "OWOPT"];
/// Words after which a rate takes the place of the one before it.
const LATER: &[&str] = &["THEREAFTER", "THEN", "AFTERWARDS", "SUBSEQUENTLY", "BALANCE", "REMAINING", "REMAINDER", "NEXT", "FOLLOWED"];
const EXTRAS: &[&str] = &["CVE", "ILOHC", "VICTUALLING", "ENTERTAINMENT", "COMMUNICATION", "COMMUNICATIONS", "BALLAST", "BONUS", "BB"];

/// The part of a line about one term: from its word to the word of another. Without a word of it: the whole line.
fn part(t: &[Tok], words: &[&str]) -> (usize, usize) {
    let Some(a) = t.iter().position(|x| x.word(words)) else { return (0, t.len()) };
    let other = |x: &Tok| [FREIGHT, DEMURRAGE, HIRE, &["COMM", "COMMISSION", "LAYCAN", "LAYDAYS"]].iter().any(|all| x.word(all)) && !x.word(words);
    (a, (a + 1..t.len()).find(|i| other(&t[*i])).unwrap_or(t.len()))
}

/// The amount of a term: the first after its word, or the last before it.
fn amount(t: &[Tok], words: &[&str]) -> Option<(words::Rate, usize, usize)> {
    let (a, b) = part(t, words);
    let all = rates(t);
    let after = all.iter().find(|r| r.1 >= a && r.1 < b).cloned();
    after.or_else(|| all.into_iter().rfind(|r| r.1 < a))
}

/// Tonnes a day, and not a quantity: `12,000 MT PWWD SHINC`.
fn by_day(t: &[Tok], i: usize) -> bool {
    let next = (i + 2..t.len().min(i + 5)).take_while(|k| t[*k].is != Is::Num);
    next.clone().any(|k| laytime(t, k).is_some() || t[k].word(&["PWWD", "WWD", "PWD", "DAY", "DAILY"])) || (i > 0 && t[i - 1].word(&["RATE"]))
}

/// A length that is not the time of a notice, such as `45 DAYS BEFORE REDELIVERY`.
fn span_of(t: &[Tok]) -> Option<(words::Period, usize, usize)> {
    let mut from = 0;
    while let Some((x, i, end)) = period(&t[from..]) {
        let (i, end) = (from + i, from + end);
        if !t[end..t.len().min(end + 3)].iter().any(|x| x.word(&["BEFORE", "PRIOR", "NOTICE", "ADVANCE", "AHEAD"]) || x.s.ends_with('전')) {
            return Some((x, i, end));
        }
        from = end;
    }
    None
}

/// `45 DAYS BEFORE REDELIVERY`: the days, and the place after them.
pub fn days_before_end(t: &[Tok]) -> Option<(i64, usize)> {
    (0..t.len()).find_map(|i| {
        let n = num_at(t, i)?.parse::<i64>().ok().filter(|n| (1..=365).contains(n))?;
        let rest = &t[i + 1..t.len().min(i + 10)];
        let before = rest.iter().take(3).position(|x| x.word(&["BEFORE", "PRIOR"]) || x.s.ends_with('전'))?;
        let base = |x: &Tok| x.word(REDELIVERY) || x.word(&["REDELIVERED", "EXPIRY", "EXPIRATION", "EXPIRE", "END"]);
        let stands = rest.first()?.word(&["DAYS", "DAY"]) || rest[0].s.starts_with('일');
        let end = rest.iter().skip(before + 1).position(base).map(|k| i + 1 + before + 1 + k + 1);
        let end = end.or_else(|| t[..i].iter().rev().take(4).any(base).then_some(i + 2 + before));
        end.filter(|_| stands).map(|end| (n, end))
    })
}

/// Whether one rate of hire takes the place of another in a line.
pub fn changes_later(p: &Piece) -> bool {
    has(&p.t, LATER) && rates(&p.t).len() > 1
}

/// Whether words are about an option to go on, and not about how exact a period is: `5/7 MONTHS 15 DAYS MOL IN CHOPT`.
fn extends(t: &[Tok]) -> bool {
    let sure = t.iter().any(|x| x.word(&["EXTENSION", "EXTENSIONS", "EXTEND", "EXTENDED", "FURTHER", "ADDITIONAL", "ANOTHER", "PROLONG", "PROLONGATION", "DECLARABLE", "DECLARE", "DECLARED"]) || x.s.starts_with("연장"));
    let margin = has(t, &["MIN", "MINIMUM", "MAX", "MAXIMUM", "ABT", "ABOUT", "MOL", "MOLOO", "MOLCO"]) || t.windows(3).any(|w| w[0].s == "+" && w[1].s == "/" && w[2].s == "-") || t.iter().any(|x| x.s == "±");
    sure || (has(t, &["OPTION", "OPTIONS", "OPTIONAL"]) && !margin)
}

/// What the model takes words for, held against the words. `line`: where they stand. None: they are about something else.
pub fn meant<'a>(field: &'a str, quote: &Piece, line: &Piece) -> Option<&'a str> {
    let (q, l) = (&quote.t, &line.t);
    let fuel = has(q, FUELS) && rates(q).iter().any(|r| r.0.per != Some("day") && r.0.per != Some("month"));
    match field {
        "purchase" | "extra" | "hire" if fuel => Some("fuel"),
        "purchase" => (has(l, &["PURCHASE", "PURCHASING", "BUY", "SALE"]) || l.iter().any(|x| x.s.starts_with("매수") || x.s.starts_with("구매"))).then_some(field),
        "extension" if extends(q) => Some(field),
        "extension" if has(q, &["MIN", "MINIMUM", "MAX", "MAXIMUM"]) => Some("period"),
        "extension" => (extends(l) && !has(q, TOLERANCE)).then_some(field),
        "cargo" => {
            let ton = |i: usize| num_at(q, i).is_some() && q.get(i + 1).is_some_and(|x| x.word(TONS));
            let rate = (0..q.len()).any(|i| ton(i) && by_day(q, i)) && !(0..q.len()).any(|i| ton(i) && !by_day(q, i));
            (!rate || has(q, &["CARGO", "화물"])).then_some(field)
        }
        "delivery" | "redelivery" => {
            let told = |t: &[Tok]| t.iter().any(|x| x.word(DELIVERY) || x.word(REDELIVERY) || x.word(&["DELIVERED", "REDELIVERED", "DLOSP", "APS", "AFSPS", "DOP"]));
            let other = |t: &[Tok]| has(t, HIRE) || has(t, FREIGHT) || rates(t).iter().any(|r| r.0.currency.is_some());
            (told(q) || told(l) || !(other(q) || other(l))).then_some(field)
        }
        _ => Some(field),
    }
}

/// A number followed by a percent sign or word.
fn percent(t: &[Tok], i: usize) -> Option<(String, usize)> {
    let n = num_at(t, i)?;
    if sign(t.get(i + 1), "%") || t.get(i + 1).is_some_and(|x| x.word(&["PCT", "PERCENT"])) {
        return Some((n, i + 2));
    }
    (t.get(i + 1)?.word(&["PER"]) && t.get(i + 2)?.word(&["CENT"])).then_some((n, i + 3))
}

/// Terms of loading and discharging time.
fn laytime(t: &[Tok], i: usize) -> Option<(String, usize)> {
    let x = t.get(i).filter(|x| x.word(&["SHINC", "SHEX", "FHEX", "FHINC", "SSHEX", "SSHINC"]))?;
    let uu = t.get(i + 1).filter(|y| y.word(&["UU", "EIU"]));
    Some((format!("{}{}", x.s.to_ascii_uppercase(), uu.map(|u| format!(" {}", u.s.to_ascii_uppercase())).unwrap_or_default()), i + 1 + usize::from(uu.is_some())))
}

/// A value as the terms keep it, or `None` when it does not fit there.
pub fn stored(kind: &str, at: &str, value: &Value) -> Option<Value> {
    let parts: Vec<&str> = at.split('/').collect();
    let (given, find): (Value, String) = match parts[..] {
        [top] => (json!({ top: value }), format!("/{top}")),
        [top, "+"] => (json!({ top: [value] }), format!("/{top}/0")),
        [top, part] => (json!({ top: { part: value } }), format!("/{top}/{part}")),
        _ => return None,
    };
    let mut bad = vec![];
    let doc = whole(kind, &given, &mut bad);
    bad.is_empty().then(|| doc.pointer(&find).cloned()).flatten().filter(|v| !v.is_null() && *v != "")
}

impl Reader<'_> {
    fn push(&mut self, at: &str, label: &'static str, value: Value, piece: &str, span: Span<usize>, check: Option<&'static str>) -> bool {
        if !at.ends_with('+') && self.out.iter().any(|x| x.at == at && x.label == label) {
            return true;
        }
        let Some(value) = stored(self.kind, at, &value) else { return false };
        self.out.push(Item { at: at.into(), label, value, quote: piece.to_string(), span: (!self.loose).then_some(span), check, count: None });
        true
    }

    /// `t[a..b]` of the piece, as the words that prove the value.
    fn add(&mut self, at: &str, label: &'static str, value: Value, p: &Piece, (a, b): (usize, usize), check: Option<&'static str>) -> bool {
        let Some(quote) = p.quote(a, b) else { return false };
        self.push(at, label, value, quote.0, quote.1, check)
    }

    /// Fills the row of a list that `same` finds, or adds one.
    fn merge(&mut self, list: &'static str, label: &'static str, same: impl Fn(&Value) -> bool, cells: Value, p: &Piece, at: (usize, usize)) {
        let place = format!("{list}/+");
        if let Some(old) = self.out.iter_mut().find(|x| x.at == place && same(&x.value)) {
            for (k, v) in cells.as_object().into_iter().flatten() {
                if old.value[k].is_null() || old.value[k] == "" {
                    old.value[k] = v.clone();
                }
            }
            return;
        }
        let mut row = cells;
        row["id"] = json!(format!("nr{}", self.out.len() + 1));
        self.add(&place, label, row, p, at, None);
    }

    /// Everything the rules find in one line.
    pub fn line(&mut self, piece: &str, from: usize) {
        let p = Piece::new(piece, from);
        let t = &p.t;
        // A number of the clause or a bullet.
        let i = if t.len() > 2 && t[0].is == Is::Num && sign(t.get(1), ".)") { 2 } else { t.iter().position(|x| x.is != Is::Sign).unwrap_or(0) };
        let Some(first) = t.get(i) else { return };
        let colon = t[i..].iter().take(5).any(|x| x.s == ":");
        if first.word(&["MV", "VESSEL", "VSL", "선박"]) || (first.word(&["MT", "MS"]) && t.get(i + 1).is_some_and(|x| x.is == Is::Word)) || pair(&t[i..], "M", "V") == Some(0) {
            self.field("vessel", &p);
        }
        if first.word(OWNER) && colon {
            self.field("party_owner", &p);
        }
        if first.word(CHARTERER) && colon {
            self.field("party_charterer", &p);
        }
        for f in ["form", "area"] {
            self.field(f, &p);
        }
        let laycan = has(t, &["LAYCAN", "LAYDAYS", "레이캔"]) || pair(t, "LAY", "CAN").is_some() || pair(t, "L", "C") == Some(i);
        if !laycan && (has(t, &["RECAP", "DATED", "계약일"]) || pair(t, "C", "P").is_some() || (has(t, &["CP"]) && has(t, &["DATE"]))) {
            self.field("cp_date", &p);
        }
        if has(t, &["NOTICE", "NOTICES", "통지"]) {
            self.field("notice", &p);
            return;
        }
        if has(t, &["PURCHASE"]) && has(t, &["OPTION", "OPTIONS"]) {
            self.field("purchase", &p);
            return;
        }
        if has(t, &["OPTION", "OPTIONAL", "OPTIONS", "EXTENSION", "EXTEND", "FURTHER", "연장"]) && !has(t, &["PERIOD", "HIRE", "LAYCAN"]) && (extends(t) || !has(t, &["MIN", "MINIMUM", "ABT", "ABOUT"])) {
            self.field("extension", &p);
            return;
        }
        if laycan {
            self.field("laycan", &p);
        }
        if first.word(DELIVERY) {
            self.field("delivery", &p);
        }
        if first.word(REDELIVERY) {
            self.field("redelivery", &p);
        }
        if has(t, &["PERIOD", "DURATION", "기간"]) || (self.kind == "tc" && !laycan && first.word(&["ABT", "ABOUT", "MIN", "MINIMUM"])) {
            self.field(if self.kind == "coa" { "coa_period" } else { "period" }, &p);
        }
        if has(t, &["HIRE", "용선료"]) {
            self.field("hire", &p);
        }
        if t.iter().any(|x| x.is == Is::Word && (x.s.to_ascii_uppercase().starts_with("COMM") || x.word(&["BROKERAGE", "ADCOM", "ADDCOM", "ADCOMM", "BKGE", "수수료"]))) && !has(t, &["COMMUNICATION", "COMMUNICATIONS", "COMMENCE"]) {
            self.field("commission", &p);
        }
        if has(t, &["CVE", "ILOHC", "VICTUALLING", "ENTERTAINMENT", "COMMUNICATION", "COMMUNICATIONS"]) || pair(t, "C", "V").is_some() || pair(t, "C", "E").is_some() {
            self.field("extra", &p);
        } else if has(t, FUELS) && !has(t, &["KN", "KNOTS", "KTS"]) {
            self.field("fuel", &p);
        }
        if has(t, &["KN", "KNOTS", "KTS"]) {
            self.field("speed", &p);
        }
        if self.kind == "tc" {
            return;
        }
        let tol = has(t, &["MOLOO", "MOLCO", "MOL", "MOO", "MCO", "LOO", "LCO"]);
        let weight = first.is == Is::Num && t.get(i + 1).is_some_and(|x| x.word(&["MT", "MTS", "TONS", "TONNES"])) && t.get(i + 2).is_none_or(|x| x.is == Is::Word) && !has(t, FUELS);
        if tol || (weight && !(0..t.len()).any(|i| laytime(t, i).is_some())) || has(t, &["CARGO", "QUANTITY", "QTY", "화물", "수량"]) {
            self.field("cargo", &p);
        }
        if has(t, &["LOADPORT", "POL", "DISPORT", "DISCHPORT", "POD", "적하항", "양하항"]) || (has(t, &["LOAD", "LOADING", "DISCHARGE", "DISCHARGING", "DISCH"]) && has(t, &["PORT", "PORTS"])) || pair(t, "L", "P") == Some(i) || pair(t, "D", "P") == Some(i) {
            self.field("port", &p);
        } else if (0..t.len()).any(|i| laytime(t, i).is_some()) {
            self.field("load_rate", &p);
        }
        if has(t, &["FREIGHT", "FRT", "운임"]) {
            self.field("freight", &p);
        }
        if has(t, &["DEMURRAGE", "DEM", "DEMM", "체선료"]) {
            self.field("demurrage", &p);
        }
        if self.kind == "coa" && has(t, &["LIFTINGS", "SHIPMENTS", "LIFTING"]) {
            self.field("liftings", &p);
        }
    }

    /// Takes one field out of a piece, whatever words stand in it. False: nothing was found there.
    pub fn field(&mut self, name: &str, p: &Piece) -> bool {
        let before = self.out.len();
        let t = &p.t;
        let all = (0, t.len());
        match name {
            "vessel" => {
                let i = pair(t, "M", "V").map(|i| i + 3).or_else(|| t.iter().position(|x| x.word(&["MV", "MT", "MS", "VESSEL", "VSL", "선박"])).map(|i| i + 1)).unwrap_or(0);
                if let Some((v, end)) = p.name(i) {
                    self.add("vessel", "vessel", json!(v), p, (0, end), None);
                }
            }
            "party_owner" | "party_charterer" => {
                let i = t.iter().position(|x| x.s == ":").map_or(0, |i| i + 1);
                if let Some((v, end)) = p.name(i) {
                    self.add("party", if name == "party_owner" { "party_owner" } else { "party_charterer" }, json!(v), p, (0, end), None);
                }
            }
            "form" => {
                const FORMS: &[&str] = &["NYPE", "BALTIME", "GENCON", "ASBATANKVOY", "SHELLTIME", "SHELLVOY", "AMWELSH", "NORGRAIN", "SYNACOMEX"];
                if let Some(i) = t.iter().position(|x| x.word(FORMS)) {
                    let year = t.get(i + 1).filter(|x| x.is == Is::Num && x.s.len() <= 4);
                    self.add("form", "form", json!(format!("{}{}", t[i].s.to_ascii_uppercase(), year.map(|y| format!(" {}", y.s)).unwrap_or_default())), p, (i, i + 1 + usize::from(year.is_some())), None);
                }
            }
            "area" => {
                if let Some(i) = t.iter().position(|x| x.word(&["TRADING", "TRADE"])).filter(|i| t[*i..].iter().take(3).any(|x| x.s == ":")) {
                    let i = i + t[i..].iter().position(|x| x.s == ":").unwrap_or(0) + 1;
                    if let Some((v, end)) = p.name(i) {
                        self.add("area", "area", json!(v), p, (0, end), None);
                    }
                }
            }
            "cp_date" => {
                if let Some((d, i, end)) = (0..t.len()).find_map(|i| day(t, i).map(|(d, end)| (d, i, end))) && let Some(date) = words::settle(d, None, self.today) {
                    self.after = self.after.or((!d.odd).then_some(date));
                    self.add("cp_date", "cp_date", json!(clock::show_day(date)), p, (i, end), d.odd.then_some("day_order"));
                }
            }
            "laycan" => {
                if let Some((r, i, end)) = find_range(t, 0) && let Some((a, b)) = window(r, self.after, self.today) {
                    let begin = if i <= 4 { 0 } else { i };
                    self.add("laycan", "laycan", json!({ "from": clock::show(a), "to": clock::show(b) }), p, (begin, end), doubt(&r));
                }
            }
            "period" => {
                if let Some((x, i, end)) = period(t) {
                    let margin = x.margin.unwrap_or_else(|| "0".into());
                    self.add("period", "period", json!({ "min": x.min, "min_unit": x.unit, "max": x.max, "max_unit": x.unit, "less": margin, "more": margin, "basis": "max" }), p, (i, end), None);
                }
            }
            "coa_period" => {
                if let Some((r, i, end)) = find_range(t, 0).filter(|x| x.0.a != x.0.b) && let Some((a, b)) = window(r, self.after, self.today) {
                    self.add("start", "start", json!(clock::show_day(clock::day_of(a))), p, (i, end), doubt(&r));
                    self.add("end", "end", json!(clock::show_day(clock::day_of(b))), p, (i, end), doubt(&r));
                }
            }
            "delivery" | "redelivery" => self.handing(name, p),
            "hire" => self.hire(p),
            "commission" => self.commission(p),
            "extra" => {
                if let Some((r, i, end)) = rates(t).into_iter().next() {
                    let unit = match r.per {
                        Some("month") => "month",
                        Some("per30") => "per30",
                        _ => "lump",
                    };
                    let cut = t.iter().position(|x| x.is == Is::Word && !x.word(&["USD", "US", "PER", "DAYS", "MONTH", "PMPR", "LUMPSUM"])).unwrap_or(0);
                    let label = if has(t, &["ILOHC"]) { "ILOHC".to_string() } else if pair(t, "C", "V").is_some() || pair(t, "C", "E").is_some() || has(t, &["CVE"]) { "C/V/E".to_string() } else { p.name(if cut < i { cut } else { end }).map(|n| n.0).filter(|n| n.len() < 40).unwrap_or_default() };
                    let on = if label == "ILOHC" { "last" } else { "first" };
                    self.merge("extras", "extras", |_| false, json!({ "name": label, "unit": unit, "amount": r.n, "on": on }), p, all);
                }
            }
            "fuel" | "fuel_delivery" | "fuel_redelivery" => self.fuel(name, p),
            "speed" => {
                for i in (1..t.len()).filter(|i| t[*i].word(&["KN", "KNOTS", "KTS"])) {
                    let Some(speed) = num_at(t, i - 1) else { continue };
                    let end = (i + 1..t.len()).find(|k| t[*k].word(&["KN", "KNOTS", "KTS"])).map_or(t.len(), |k| k - 1);
                    let part = &t[i..end];
                    let fuels: Vec<Value> = (0..part.len()).filter(|k| part[*k].word(FUELS)).filter_map(|k| Some(json!({ "name": part[k].s.to_ascii_uppercase(), "qty": quantity(part, k)? }))).collect();
                    let state = if has(part, &["LADEN"]) { "laden" } else { "ballast" };
                    self.merge("sea", "sea", |_| false, json!({ "speed": speed, "state": state, "fuels": fuels }), p, (i - 1, end));
                }
            }
            "notice" => {
                let at = if has(t, REDELIVERY) || !has(t, DELIVERY) { "redelivery" } else { "delivery" };
                for (n, i, end) in p.day_list() {
                    let row = json!({ "at": at, "days": n, "send": sends(self.side, at) });
                    self.merge("notices", "notices", |x| x["at"] == at && x["days"] == n, row, p, (i, end));
                }
            }
            "extension" => {
                if let Some((x, i, end)) = span_of(t) {
                    let rate = rates(t).into_iter().next();
                    let back = days_before_end(t);
                    let deadline = has(t, &["DECLARABLE", "DECLARED", "DECLARE", "LATEST"]).then(|| find_range(t, end)).flatten().and_then(|(r, ..)| words::settle(r.a, self.after, self.today));
                    let row = json!({ "n": x.max, "unit": x.unit, "rate": rate.as_ref().map(|r| &r.0.n), "rate_unit": if rate.as_ref().is_some_and(|r| r.0.per == Some("month")) { "month" } else { "day" },
                        "deadline": deadline.map(clock::show_day) });
                    let told = if deadline.is_some() { t.len() } else { back.map_or(0, |b| b.1) };
                    let there = self.out.len();
                    self.merge("extensions", "extensions", |_| false, row, p, (i.min(rate.as_ref().map_or(i, |r| r.1)), t.len().min(rate.map_or(end, |r| r.2.max(end)).max(told))));
                    if let Some((n, _)) = back.filter(|_| deadline.is_none())
                        && let Some(new) = self.out.get_mut(there)
                    {
                        new.count = Some(Count { base: "redelivery", n, months: 0 });
                    }
                }
            }
            "purchase" => {
                let price = rates(t).into_iter().find(|r| r.0.currency.is_some());
                let deadline = find_range(t, 0).and_then(|(r, ..)| words::settle(r.a, self.after, self.today));
                if price.is_some() || deadline.is_some() {
                    let row = json!({ "what": "right", "price": price.as_ref().map(|r| &r.0.n), "currency": price.as_ref().and_then(|r| r.0.currency.clone()), "deadline": deadline.map(clock::show_day) });
                    self.merge("purchases", "purchases", |_| false, row, p, all);
                }
            }
            "cargo" => self.cargo(p),
            "port" | "load_port" | "discharge_port" => self.port(name, p),
            "load_rate" => {
                let found: Vec<(String, String, usize, usize)> = (0..t.len()).filter_map(|i| laytime(t, i).map(|(terms, end)| (i, terms, end))).filter_map(|(i, terms, end)| {
                    let k = (0..i).rev().find(|k| num_at(t, *k).is_some())?;
                    Some((num_at(t, k)?, terms, k, end))
                }).collect();
                for (n, (rate, terms, i, end)) in found.iter().enumerate().take(2) {
                    let words = &t[if n == 0 { 0 } else { found[0].3 }..*end];
                    let dis = has(words, &["DISCHARGE", "DISCHARGING", "DISCH", "DIS"]) || (n == 1 && !has(words, &["LOAD", "LOADING"]));
                    self.call(if dis { "dis" } else { "load" }, json!({ "rate": rate, "terms": terms }), p, (*i, *end));
                }
            }
            "freight" => {
                if let Some((r, i, end)) = amount(t, FREIGHT) {
                    let unit = match r.per {
                        Some("lump") => "lump",
                        Some("day") => "day",
                        _ if has(t, &["LUMPSUM", "LUMP"]) => "lump",
                        _ => "ton",
                    };
                    self.money(&r.currency, p, (i, end));
                    self.merge("freight", "freight", |x| x["unit"] == unit && x["rate"] == r.n, json!({ "unit": unit, "rate": r.n }), p, (i, end));
                }
            }
            "demurrage" => {
                let (from, end) = part(t, DEMURRAGE);
                let first = amount(t, DEMURRAGE).map(|r| (r.0.n, r.1)).or_else(|| (from..end).find_map(|i| num_at(t, i).map(|n| (n, i))));
                let Some((dem, i)) = first else { return false };
                let (i, dem) = (&i, &dem);
                let half = has(&t[from..end], &["DHD", "HALF"]);
                let second = || {
                    let priced: Vec<_> = rates(t).into_iter().filter(|r| r.1 > *i && r.1 < end).collect();
                    let plain = (*i + 1..end).find_map(|k| num_at(t, k).filter(|_| t[*i + 1..k].iter().any(|x| x.s == "/" || x.word(&["DESPATCH", "DES", "DESP", "DISPATCH", "조출료"]))));
                    priced.into_iter().next().map(|r| r.0.n).or(plain.filter(|_| !rates(t).iter().any(|r| r.1 == *i)))
                };
                let des = if half { crate::num::dec(dem).map(|n| n.over(2).text(4)) } else { second() };
                for (k, label) in [("load_dem", "dem_load_dem"), ("dis_dem", "dem_dis_dem")] {
                    self.add(&format!("dem/{k}"), label, json!(dem), p, (*i, end), None);
                }
                if let Some(des) = des {
                    for (k, label) in [("load_des", "dem_load_des"), ("dis_des", "dem_dis_des")] {
                        self.add(&format!("dem/{k}"), label, json!(des), p, (*i, end), None);
                    }
                }
            }
            "liftings" => {
                if let Some(i) = (0..t.len()).find(|i| t[*i].is == Is::Num && t.get(i + 1).is_some_and(|x| !x.word(&["MT", "MTS", "PCT"]))) && let Some(n) = num_at(t, i) {
                    self.add("firm", "firm", json!(n), p, (i, t.len().min(i + 3)), None);
                }
            }
            _ => {}
        }
        self.out.len() > before
    }

    /// Only told when it is not the one everybody writes.
    fn money(&mut self, currency: &Option<String>, p: &Piece, at: (usize, usize)) {
        if let Some(c) = currency.as_ref().filter(|c| *c != "USD") {
            self.add("currency", "currency", json!(c), p, at, None);
        }
    }

    fn handing(&mut self, name: &str, p: &Piece) {
        let t = &p.t;
        let (port, est): (&'static str, &'static str) = if name == "delivery" { ("delivery_port", "delivery_est") } else { ("redelivery_port", "redelivery_est") };
        let start = t.iter().position(|x| x.word(if name == "delivery" { DELIVERY } else { REDELIVERY })).map_or(0, |i| i + 1);
        let when = find_range(t, start);
        let mut i = start;
        while t.get(i).is_some_and(|x| x.word(PLACE_WORDS) || x.is == Is::Sign) {
            i += 1;
        }
        if when.is_none_or(|w| w.1 != i) && let Some((v, end)) = p.name(i) {
            let begin = if start < i && t[i - 1].is == Is::Word { i - 1 } else { i };
            self.add(&format!("{name}/port"), port, json!(v), p, (begin, end), None);
        }
        if let Some((r, i, end)) = when && let Some((a, _)) = window(r, self.after, self.today) {
            // The hours are kept in GMT, and a port's own hour cannot be told apart from it here.
            let check = doubt(&r).or_else(|| r.from.is_none_or(|h| !h.gmt).then_some("noon"));
            self.add(&format!("{name}/est"), est, json!(clock::show(a)), p, (i, end), check);
        }
    }

    fn hire(&mut self, p: &Piece) {
        let t = &p.t;
        let (from, to) = part(t, HIRE);
        let all: Vec<_> = rates(t).into_iter().filter(|r| r.0.currency.is_some() || matches!(r.0.per, Some("day" | "month"))).collect();
        let first = all.iter().position(|r| r.1 >= from && r.1 < to).or(all.len().checked_sub(1));
        // `FIRST 60 DAYS`: how long each rate counts, in their order.
        let spans: Vec<(i64, u32)> = (0..t.len()).filter(|i| t[*i].word(&["FIRST", "NEXT", "INITIAL"])).filter_map(|i| {
            let n = num_at(t, i + 1)?.parse::<i64>().ok()?;
            let unit = t.get(i + 2)?;
            if unit.word(&["DAYS", "DAY"]) { Some((n, 0)) } else if unit.word(&["MONTHS", "MONTH"]) { Some((0, u32::try_from(n).ok()?)) } else { None }
        }).collect();
        let mut last_end = 0;
        for (k, (r, i, end)) in all.iter().enumerate().skip(first.unwrap_or(0)).filter(|(_, r)| r.1 < to).enumerate().map(|(k, x)| (k, x.1)) {
            let next = all.iter().map(|x| x.1).find(|n| n >= end).unwrap_or(to);
            let around = &t[last_end.min(*i)..next];
            if k > 0 && (!has(around, LATER) || has(around, EXTRAS) || !matches!(r.per, None | Some("day" | "month"))) {
                break;
            }
            self.money(&r.currency, p, (*i, *end));
            let unit = if r.per == Some("month") { "month" } else { "day" };
            let mut row = json!({ "rate": r.n, "unit": unit });
            let mut last = *end;
            if let Some((day, to)) = since(t, *i, *end).and_then(|(d, to)| Some((crate::words::settle(d, self.after, self.today)?, to))) {
                row["from"] = json!(clock::show(clock::start_of(day)));
                row["own_from"] = json!(true);
                last = last.max(to);
            }
            let open = k > 0 && row["from"].is_null();
            let there = self.out.len();
            self.merge("hire", "hire", |x| x["rate"] == r.n, row, p, (if open { last_end } else { *i }, last));
            if open && let Some(new) = self.out.get_mut(there) {
                let known = spans.get(..k).unwrap_or_default();
                new.count = (!known.is_empty()).then(|| Count { base: "delivery", n: known.iter().map(|x| x.0).sum(), months: known.iter().map(|x| x.1).sum() });
                new.check = Some("later");
            }
            last_end = *end;
        }
        if let Some(k) = t.iter().position(|x| x.word(&["ADVANCE", "ARREARS"])) {
            let days = (0..k).rev().take(4).find(|i| num_at(t, *i).is_some() && t.get(i + 1).is_some_and(|x| x.word(&["DAYS", "DAY"])));
            let monthly = t[k.saturating_sub(3)..k].iter().position(|x| x.word(&["MONTHLY", "MONTH"])).map(|i| i + k.saturating_sub(3));
            if let Some((i, cycle)) = days.and_then(|i| Some((i, num_at(t, i)?))).or_else(|| monthly.map(|i| (i, "month".into()))) {
                self.add("cycle", "cycle", json!(cycle), p, (i, k + 1), None);
            }
            self.add("advance", "advance", json!(t[k].word(&["ADVANCE"])), p, (k, k + 1), None);
        }
    }

    fn commission(&mut self, p: &Piece) {
        let t = &p.t;
        let all: Vec<(String, usize, usize)> = (0..t.len()).filter_map(|i| percent(t, i).map(|(n, end)| (n, i, end))).filter(|x| !t.get(x.2).is_some_and(|x| x.word(TOLERANCE)) && !t[x.2..].iter().take(3).any(|x| x.word(FREIGHT))).collect();
        for (k, (rate, i, end)) in all.iter().enumerate() {
            let next = all.get(k + 1).map_or(t.len(), |x| x.1);
            let words = &t[*end..next];
            let word = |x: &Tok| x.word(&["ADDRESS", "ADD", "ADCOM", "ADDCOM", "ADCOMM"]);
            let known = |x: &Tok| x.is == Is::Word && (word(x) || x.s.to_ascii_uppercase().starts_with("COMM") || x.s.to_ascii_uppercase().starts_with("BROKER"));
            let address = words.iter().any(word) || (all.len() == 1 && t[..*i].iter().any(word));
            let last = words.iter().rposition(known).map_or(*end, |n| end + n + 1);
            let name = (self.t)(if address { "sample.address" } else { "sample.brokerage" });
            self.merge("comms", "comms", |_| false, json!({ "name": name, "address": address, "rate": rate, "unit": "pct" }), p, (*i, last));
        }
    }

    fn fuel(&mut self, name: &str, p: &Piece) {
        let t = &p.t;
        let bor = name == "fuel_redelivery" || has(t, &["BOR", "REDELIVERY"]);
        let bod = name == "fuel_delivery" || has(t, &["BOD"]) || (has(t, DELIVERY) && !bor);
        // Prices alone, without a word of when, are those at delivery.
        let prices = (0..t.len()).all(|i| num_at(t, i).is_none() || !t.get(i + 1).is_some_and(|x| x.word(&["MT", "MTS", "T", "TONS"]))) && !has(t, &["BOTH", "ENDS"]);
        let both = bod == bor && !(prices && !bod);
        let bod = bod || (prices && !bor);
        let at: Vec<usize> = (0..t.len()).filter(|i| t[*i].word(FUELS)).collect();
        let priced: Vec<usize> = rates(t).into_iter().filter(|r| r.0.currency.is_some()).map(|r| r.1).collect();
        let price_first = at.first().is_some_and(|i| priced.iter().any(|r| r < i));
        for (k, &i) in at.iter().enumerate() {
            // Where one fuel ends and the next begins: at a sign between them, or else at the word itself.
            let edge = |x: usize, y: usize| (x + 1..y).rev().find(|n| sign(t.get(*n), "/+,;")).unwrap_or(y);
            let (a, b) = (if k == 0 { 0 } else { edge(at[k - 1], i) }, at.get(k + 1).map_or(t.len(), |next| edge(i, *next)));
            let qty = quantity(&t[a..b], i - a);
            let before = if k == 0 { 0 } else { at[k - 1] + 1 };
            let near = if price_first { rates(&t[before..i]).into_iter().rev().collect() } else { rates(&t[i..b]) };
            let price = near.into_iter().find(|r| r.0.currency.is_some()).map(|r| r.0.n);
            if qty.is_none() && price.is_none() {
                continue;
            }
            let fuel = t[i].s.to_ascii_uppercase();
            let mut row = json!({ "name": fuel });
            for (on, q, m) in [(bod || both, "del_est", "del_price"), (bor || both, "red_est", "red_price")] {
                if on {
                    row[q] = json!(qty);
                    row[m] = json!(price);
                }
            }
            self.merge("fuels", "fuels", |x| x["name"] == fuel, row, p, (a + usize::from(k > 0 && a < i), b));
        }
    }

    fn cargo(&mut self, p: &Piece) {
        let t = &p.t;
        let ton = |i: usize| t.get(i).is_some_and(|x| x.word(TONS));
        let qty = (0..t.len()).find(|i| t[*i].is == Is::Num && ton(i + 1) && !by_day(t, *i)).and_then(|i| Some((num_at(t, i)?, i)));
        let mut end = 0;
        if let Some((n, i)) = &qty {
            self.add("qty", if self.kind == "coa" { "total_qty" } else { "qty" }, json!(n), p, (*i, i + 2), None);
            end = i + 2;
        }
        if let Some((n, i, after)) = (0..t.len()).find_map(|i| percent(t, i).map(|(n, e)| (n, i, e))) && let Some(x) = t.get(after) {
            let code = x.s.to_ascii_uppercase();
            let tol = if doc::TOLS.contains(&code.as_str()) { code } else { "MOLOO".into() };
            if x.word(doc::TOLS) || x.word(&["MOL", "MORE"]) {
                self.add("tol_pct", "tol_pct", json!(n), p, (i, after + 1), None);
                self.add("tol", "tol", json!(tol), p, (i, after + 1), None);
                end = after + 1;
            }
        }
        let start = t.iter().position(|x| x.word(&["CARGO", "화물"])).filter(|i| sign(t.get(i + 1), ":")).map(|i| i + 2).filter(|i| t.get(*i).is_some_and(|x| x.is == Is::Word)).unwrap_or(end);
        let start = start + usize::from(t.get(start).is_some_and(|x| x.word(&["OF"])));
        if start > 0 && let Some((v, end)) = p.name(start) {
            self.add("cargo", "cargo", json!(v), p, (start, end), None);
        }
    }

    fn port(&mut self, name: &str, p: &Piece) {
        let t = &p.t;
        const WORDS: &[&str] = &["LOAD", "LOADING", "PORT", "PORTS", "LOADPORT", "POL", "DISCHARGE", "DISCHARGING", "DISCH", "DISPORT", "DISCHPORT", "POD", "L", "D", "P", "SAFE", "ONE", "SP", "SB", "SBP", "AT", "적하항", "양하항", "AAA", "SPSB"];
        let dis = name == "discharge_port" || has(t, &["DISCHARGE", "DISCHARGING", "DISCH", "DISPORT", "DISCHPORT", "POD", "양하항"]) || pair(t, "D", "P").is_some();
        let mut i = 0;
        while t.get(i).is_some_and(|x| x.word(WORDS) || x.is != Is::Word) {
            i += 1;
        }
        let Some((v, end)) = p.name(i) else { return };
        self.call(if dis { "dis" } else { "load" }, port_row(&v, t, end), p, (0, t.len()));
    }

    /// A port or its rate: they often stand on two lines.
    fn call(&mut self, way: &str, cells: Value, p: &Piece, at: (usize, usize)) {
        let mut row = cells;
        row["way"] = json!(way);
        let label = if way == "load" { "load_port" } else { "dis_port" };
        let port = text(&row, "port").to_string();
        self.merge("ports", label, |x| x["way"] == way && (port.is_empty() || text(x, "port").is_empty() || text(x, "port") == port), row, p, at);
    }

    /// What the model names itself, when the rules find nothing in the line it points at. The name has to stand there.
    pub fn named(&mut self, field: &str, name: &str, p: &Piece) -> bool {
        let (at, label) = match field {
            "vessel" => ("vessel", "vessel"),
            "party_owner" => ("party", "party_owner"),
            "party_charterer" => ("party", "party_charterer"),
            "delivery" => ("delivery/port", "delivery_port"),
            "redelivery" => ("redelivery/port", "redelivery_port"),
            "cargo" => ("cargo", "cargo"),
            "form" => ("form", "form"),
            "area" => ("area", "area"),
            "place" => ("place", "place"),
            "pay_terms" => ("pay_terms", "pay_terms"),
            "vessel_type" => ("vessel_type", "vessel_type"),
            "supplier" => ("supplier", "supplier"),
            "receiver" => ("receiver", "receiver"),
            "load_port" | "discharge_port" => {
                let way = if field == "load_port" { "load" } else { "dis" };
                if !p.holds(name) {
                    return false;
                }
                self.call(way, port_row(name.trim(), &p.t, 0), p, (0, p.t.len()));
                return true;
            }
            _ => return false,
        };
        // "DLOSP BUSAN": where in the port is not its name.
        let name = if at.ends_with("/port") { bare_port(name) } else if at == "cargo" { bare_cargo(name) } else { name };
        let name: String = crate::store::plain_ship(name.trim()).chars().take(if label == "pay_terms" { doc::NOTE } else { NAME }).collect();
        !name.is_empty() && p.holds(&name) && self.push(at, label, json!(name), p.s.trim(), p.from..p.from + p.s.trim_end().len(), None)
    }
}

/// A port with the rate and the terms that stand in the same line.
fn port_row(port: &str, t: &[Tok], from: usize) -> Value {
    let found = (from..t.len()).find_map(|k| laytime(t, k).map(|x| (x.0, k)));
    let rate = found.as_ref().and_then(|(_, k)| (from..*k).rev().find_map(|k| num_at(t, k)));
    json!({ "port": port, "terms": found.map(|x| x.0).unwrap_or_default(), "rate": rate })
}

/// The tonnes that stand nearest to the word of a fuel.
fn quantity(t: &[Tok], i: usize) -> Option<String> {
    let ton = |k: &usize| t.get(k + 1).is_some_and(|x| x.word(&["MT", "MTS", "T", "TONS"])) && t[*k].is == Is::Num;
    let after = (i + 1..t.len()).find(ton);
    let before = (0..i).rev().find(ton);
    let k = match (before, after) {
        (Some(b), Some(a)) => if i - b <= a - i { b } else { a },
        (b, a) => b.or(a)?,
    };
    num_at(t, k)
}

/// A line or a part of one, with its place in the text.
pub struct Piece<'a> {
    pub s: &'a str,
    from: usize,
    pub t: Vec<Tok<'a>>,
}

impl<'a> Piece<'a> {
    pub fn new(s: &'a str, from: usize) -> Self {
        Piece { s, from, t: tokens(s, from) }
    }

    fn quote(&self, a: usize, b: usize) -> Option<(&'a str, Span<usize>)> {
        let mut last = b.min(self.t.len()).checked_sub(1).filter(|l| *l >= a)?;
        while last > a && (sign(self.t.get(last), "/,;:+-&") || self.t[last].word(&["ABT", "ABOUT"])) {
            last -= 1;
        }
        let (from, to) = (self.t.get(a)?.at, self.t[last].end);
        Some((&self.s[from - self.from..to - self.from], from..to))
    }

    /// A name that begins at a place, up to a comma, a bracket, a number or a word that starts something else.
    fn name(&self, i: usize) -> Option<(String, usize)> {
        let t = &self.t;
        let mut i = i;
        while sign(t.get(i), ":-=.'\"") {
            i += 1;
        }
        let first = t.get(i).filter(|x| x.is != Is::Sign)?;
        let mut end = i + 1;
        while let Some(x) = t.get(end) {
            let ends = x.word(STOP) || (x.is == Is::Sign && !"&.'-".contains(x.s)) || (x.s == "-" && x.at > t[end - 1].end) || (x.is == Is::Num && first.is == Is::Word && (x.s.len() > 3 || day(t, end).is_some()));
            if ends {
                break;
            }
            end += 1;
        }
        let name: String = self.s[first.at - self.from..t[end - 1].end - self.from].trim_end_matches(['.', '-']).chars().take(NAME).collect();
        name.chars().any(char::is_alphabetic).then_some((name, end))
    }

    /// Whether a name stands in the piece, whatever its case and spaces.
    fn holds(&self, name: &str) -> bool {
        let flat = |s: &str| s.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect::<String>();
        flat(self.s).contains(&flat(name))
    }

    /// The days of `20/15/10 DAYS`, with the place of the whole list.
    pub fn day_list(&self) -> Vec<(i64, usize, usize)> {
        let t = &self.t;
        let mut out: Vec<(i64, usize, usize)> = vec![];
        let mut i = 0;
        while i < t.len() {
            let begin = i;
            let mut all = vec![];
            while let Some(n) = num_at(t, i).and_then(|n| n.parse::<i64>().ok()).filter(|n| (0..=365).contains(n)) {
                all.push(n);
                i += 1;
                if !(sign(t.get(i), "/,&-+") || t.get(i).is_some_and(|x| x.word(&["AND"]))) || t.get(i + 1).is_none_or(|x| x.is != Is::Num) {
                    break;
                }
                i += 1;
            }
            if !all.is_empty() && t.get(i).is_some_and(|x| x.word(&["DAYS", "DAY"]) || x.s.starts_with('일')) {
                out.extend(all.into_iter().map(|n| (n, begin, i + 1)));
            }
            i = i.max(begin) + 1;
        }
        let mut seen = std::collections::HashSet::new();
        out.retain(|x| seen.insert(x.0));
        out
    }
}

/// Which kind of charter a text is about.
pub fn kind(text: &str) -> &'static str {
    let t = tokens(text, 0);
    let count = |all: &[&str]| t.iter().filter(|x| x.word(all)).count();
    if count(&["COA", "AFFREIGHTMENT", "LIFTINGS"]) > 0 {
        return "coa";
    }
    let tc = count(&["HIRE", "REDELIVERY", "REDELY", "PERIOD", "BOD", "용선료", "반선"]);
    let voyage = count(&["FREIGHT", "DEMURRAGE", "LOADPORT", "DISPORT", "SHINC", "SHEX", "MOLOO", "MOLCO", "DISCHARGE", "운임", "체선료"]);
    if voyage > tc { "voyage" } else { "tc" }
}

/// Lines with the byte they begin at.
pub fn lines(text: &str) -> impl Iterator<Item = (&str, usize)> {
    text.split('\n').scan(0, |at, line| {
        let from = *at;
        *at += line.len() + 1;
        Some((line, from))
    })
}

/// The day a rate begins to count, before the next rate: "from 1 March", "3월 1일부터".
fn since(t: &[Tok], rate: usize, end: usize) -> Option<(crate::words::Day, usize)> {
    let next = rates(t).into_iter().map(|r| r.1).find(|i| *i >= end).unwrap_or(t.len());
    let after = (end + 1..next).filter(|i| t[i - 1].word(&["FROM", "EFFECTIVE", "WEF", "COMMENCING", "STARTING"])).find_map(|i| day(t, i));
    after.or_else(|| (0..rate).filter_map(|i| day(t, i)).find(|(_, to)| [to - 1, *to].iter().any(|k| t.get(*k).is_some_and(|x| x.s.ends_with("부터")))))
}

/// "MOLOO WHEAT IN BULK": neither the tolerance nor how it is loaded is the cargo.
fn bare_cargo(name: &str) -> &str {
    let t = tokens(name, 0);
    let skip = |x: &Tok| x.is != Is::Word || x.word(TOLERANCE) || x.word(TONS) || x.word(&["PCT", "PERCENT", "OR", "LESS", "IN", "OF"]);
    let from = t.iter().position(|x| !skip(x)).map_or(name.len(), |i| t[i].at);
    let end = t.windows(2).position(|w| w[0].word(&["IN"]) && w[1].word(&["BULK"])).map_or(name.len(), |i| t[i].at);
    name.get(from..end).unwrap_or_default().trim()
}

fn bare_port(name: &str) -> &str {
    let mut rest = name.trim();
    while let Some((_, more)) = rest.split_once(' ').filter(|(w, _)| PLACE_WORDS.contains(&w.to_ascii_uppercase().as_str()) && !w.eq_ignore_ascii_case("PORT")) {
        rest = more.trim_start();
    }
    rest
}
