//! What large managers hold in US stocks: their quarterly 13F reports at the SEC.
//! A 13F lists long positions at the end of a quarter and is due 45 days later; it has no short positions, cash or foreign stocks.
use crate::collect::{Http, body, encode, par_map};
use crate::store::Store;
use chrono::{DateTime, NaiveDate, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

const DATA: &str = "https://data.sec.gov";
const SITE: &str = "https://www.sec.gov";
const SEARCH: &str = "https://efts.sec.gov/LATEST/search-index";
const FIGI: &str = "https://api.openfigi.com/v3/mapping";
/// OpenFIGI without a key: 10 ids a request, 25 requests a minute.
const FIGI_IDS: usize = 10;
/// Holdings shown and matched to tickers, largest first.
pub const SHOWN: usize = 50;
const GONE_SHOWN: usize = 10;
const FRESH_HOURS: i64 = 12;
const SEC_GAP: Duration = Duration::from_millis(120);

/// id, CIK, firm. The names of the people are in the locale files under `investor.<id>`.
pub const KNOWN: [(&str, &str, &str); 14] = [
    ("berkshire", "1067983", "Berkshire Hathaway"),
    ("pershing", "2026053", "Pershing Square"),
    ("duquesne", "1536411", "Duquesne Family Office"),
    ("bridgewater", "1350694", "Bridgewater Associates"),
    ("ark", "1697748", "ARK Invest"),
    ("appaloosa", "1656456", "Appaloosa"),
    ("baupost", "1061768", "Baupost Group"),
    ("third_point", "1040273", "Third Point"),
    ("himalaya", "1709323", "Himalaya Capital"),
    ("icahn", "921669", "Carl C. Icahn"),
    ("soros", "1029160", "Soros Fund Management"),
    ("tiger", "1167483", "Tiger Global"),
    ("fundsmith", "1569205", "Fundsmith"),
    ("gates", "1166559", "Gates Foundation Trust"),
];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub cusip: String,
    pub name: String,
    pub class: String,
    pub shares: f64,
    pub value: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Quarter {
    pub period: String,
    pub filed: String,
    pub url: String,
    /// Accession numbers it was read from: the report and its amendments.
    pub from: Vec<String>,
    /// Option positions, which are not holdings and are left out.
    pub options: usize,
    pub rows: Vec<Row>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Manager {
    pub cik: String,
    pub name: String,
    pub checked_at: String,
    pub now: Quarter,
    pub before: Option<Quarter>,
}

/// What a CUSIP trades as.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listing {
    pub ticker: String,
    pub name: String,
    pub kind: String,
}

pub fn clean_email(s: &str) -> Option<String> {
    let s = s.trim();
    let (user, host) = s.split_once('@')?;
    let ok = !user.is_empty()
        && s.len() <= 200
        && host.contains('.')
        && !host.starts_with('.')
        && !host.ends_with('.')
        && !host.contains('@')
        && s.chars()
            .all(|c| c.is_ascii_graphic() && !matches!(c, '<' | '>' | ',' | ';' | '"' | '(' | ')'));
    ok.then(|| s.to_string())
}

/// A documentation address such as name@example.com reaches nobody, so it is no contact.
fn is_sample(email: &str) -> bool {
    let host = email
        .rsplit('@')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    ["example.com", "example.org", "example.net"].contains(&host.as_str())
        || [".example", ".test", ".invalid"]
            .iter()
            .any(|t| host.ends_with(t))
}

pub fn clean_cik(s: &str) -> Option<String> {
    let s = s.trim().trim_start_matches('0');
    (!s.is_empty() && s.len() <= 10 && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.to_string())
}

fn text<'a>(n: roxmltree::Node<'a, '_>, tag: &str) -> &'a str {
    n.descendants()
        .find(|d| d.tag_name().name() == tag)
        .and_then(|d| d.text())
        .unwrap_or_default()
        .trim()
}

/// The holdings of an information table, one row per security. Options and bonds are not share holdings.
fn parse_table(xml: &str) -> Result<(Vec<Row>, usize), String> {
    let doc = roxmltree::Document::parse(xml.trim_start_matches('\u{feff}'))
        .map_err(|e| e.to_string())?;
    let mut rows: BTreeMap<String, Row> = BTreeMap::new();
    let mut options = 0;
    for n in doc
        .descendants()
        .filter(|n| n.tag_name().name() == "infoTable")
    {
        if !text(n, "putCall").is_empty() {
            options += 1;
            continue;
        }
        if !text(n, "sshPrnamtType").eq_ignore_ascii_case("SH") {
            continue;
        }
        let number = |tag: &str| text(n, tag).replace(',', "").parse::<f64>().unwrap_or(0.0);
        let cusip = text(n, "cusip").to_ascii_uppercase();
        let row = rows.entry(cusip.clone()).or_insert_with(|| Row {
            cusip,
            name: text(n, "nameOfIssuer")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
            class: text(n, "titleOfClass").to_string(),
            ..Row::default()
        });
        row.shares += number("sshPrnamt");
        row.value += number("value");
    }
    let mut rows: Vec<Row> = rows.into_values().collect();
    rows.sort_by(|a, b| b.value.total_cmp(&a.value));
    Ok((rows, options))
}

struct Report {
    accession: String,
    period: String,
    filed: String,
    amends: bool,
}

/// The reports of the two newest quarters, in the order they were filed.
fn newest_reports(sub: &Value) -> Vec<Vec<Report>> {
    let r = &sub["filings"]["recent"];
    let at = |k: &str, i: usize| r[k][i].as_str().unwrap_or_default().to_string();
    let mut by: BTreeMap<String, Vec<Report>> = BTreeMap::new();
    for i in 0..r["form"].as_array().map_or(0, Vec::len) {
        let form = at("form", i);
        if form == "13F-HR" || form == "13F-HR/A" {
            by.entry(at("reportDate", i)).or_default().push(Report {
                accession: at("accessionNumber", i),
                period: at("reportDate", i),
                filed: at("filingDate", i),
                amends: form.ends_with("/A"),
            });
        }
    }
    by.into_values()
        .rev()
        .take(2)
        .map(|mut v| {
            v.sort_by(|a, b| (&a.filed, &a.accession).cmp(&(&b.filed, &b.accession)));
            v
        })
        .collect()
}

/// An amendment either replaces the report or adds the holdings that were kept out of it.
fn merge(into: &mut Quarter, rows: Vec<Row>, options: usize, adds: bool) {
    if !adds {
        into.rows = rows;
        into.options = options;
        return;
    }
    into.options += options;
    for r in rows {
        match into.rows.iter_mut().find(|x| x.cusip == r.cusip) {
            Some(x) => {
                x.shares += r.shares;
                x.value += r.value;
            }
            None => into.rows.push(r),
        }
    }
    into.rows.sort_by(|a, b| b.value.total_cmp(&a.value));
}

/// Shares before a split count as the shares they became, so a split does not read as buying.
fn split_factor(before: &Row, now: &Row) -> f64 {
    if before.shares <= 0.0 || now.shares <= 0.0 || before.value <= 0.0 || now.value <= 0.0 {
        return 1.0;
    }
    let ratio = now.shares / before.shares;
    let price = (now.value / now.shares) / (before.value / before.shares);
    let whole = if ratio >= 1.0 {
        ratio.round()
    } else {
        1.0 / (1.0 / ratio).round()
    };
    let is_split = (whole - 1.0).abs() > 0.4
        && (ratio / whole - 1.0).abs() < 0.02
        && (price * whole - 1.0).abs() < 0.35;
    if is_split { whole } else { 1.0 }
}

/// Holdings as the screen and the assistant see them: share classes of one company together, weights, and what changed.
pub fn view(m: &Manager, listings: &HashMap<String, Listing>, today: NaiveDate) -> Value {
    let total: f64 = m.now.rows.iter().map(|r| r.value).sum();
    let before: HashMap<&str, &Row> = m
        .before
        .iter()
        .flat_map(|q| q.rows.iter().map(|r| (r.cusip.as_str(), r)))
        .collect();
    struct Group<'a> {
        lead: &'a Row,
        value: f64,
        shares: f64,
        was: f64,
    }
    let common = |r: &Row| {
        listings
            .get(&r.cusip)
            .is_some_and(|l| l.kind == "Common Stock")
    };
    let mut groups: Vec<Group> = Vec::new();
    for r in &m.now.rows {
        let was = before
            .get(r.cusip.as_str())
            .map_or(0.0, |b| b.shares * split_factor(b, r));
        let same = groups
            .iter_mut()
            .find(|g| common(r) && common(g.lead) && r.cusip.get(..6) == g.lead.cusip.get(..6));
        match same {
            Some(g) => {
                g.value += r.value;
                g.shares += r.shares;
                g.was += was;
            }
            None => groups.push(Group {
                lead: r,
                value: r.value,
                shares: r.shares,
                was,
            }),
        }
    }
    groups.sort_by(|a, b| b.value.total_cmp(&a.value));
    let known = |r: &Row| listings.get(&r.cusip).filter(|l| !l.ticker.is_empty());
    let name = |r: &Row| known(r).map_or(r.name.clone(), |l| l.name.clone());
    let compared = m.before.is_some();
    let holdings: Vec<Value> = groups
        .iter()
        .take(SHOWN)
        .map(|g| {
            let pct = (g.was > 0.0).then(|| (g.shares / g.was - 1.0) * 100.0);
            let change = match pct {
                _ if !compared => Value::Null,
                None => json!("new"),
                Some(p) if p.abs() < 0.05 => json!("same"),
                Some(p) if p > 0.0 => json!("more"),
                Some(_) => json!("less"),
            };
            json!({
                "name": name(g.lead), "ticker": known(g.lead).map(|l| l.ticker.clone()),
                "value": g.value, "shares": g.shares, "weight": if total > 0.0 { g.value / total * 100.0 } else { 0.0 },
                "change": change, "change_pct": pct.filter(|p| p.abs() >= 0.05),
            })
        })
        .collect();
    let held: HashSet<&str> = m.now.rows.iter().map(|r| r.cusip.as_str()).collect();
    let gone: Vec<Value> = m
        .before
        .iter()
        .flat_map(|q| q.rows.iter())
        .filter(|r| !held.contains(r.cusip.as_str()))
        .take(GONE_SHOWN)
        .map(|r| json!({ "name": name(r), "ticker": known(r).map(|l| l.ticker.clone()), "value": r.value }))
        .collect();
    let age =
        NaiveDate::parse_from_str(&m.now.period, "%Y-%m-%d").map_or(0, |d| (today - d).num_days());
    json!({
        "cik": m.cik, "id": KNOWN.iter().find(|k| k.1 == m.cik).map(|k| k.0), "name": m.name,
        "period": m.now.period, "filed": m.now.filed, "before": m.before.as_ref().map(|b| b.period.clone()),
        "url": m.now.url, "total": total, "count": groups.len(), "options": m.now.options,
        // The next report is due 45 days after the next quarter ends, about 137 days after this one's period.
        "old": age > 140, "holdings": holdings, "gone": gone,
    })
}

/// `None` when the look-up itself failed; "not found" is an answer and is kept.
fn listing_of(found: &Value, cusip: &str) -> Option<(String, Listing)> {
    if found["data"].is_null() && found["warning"].is_null() {
        return None;
    }
    let d = &found["data"][0];
    let s = |k: &str| d[k].as_str().unwrap_or_default().to_string();
    let listing = Listing {
        ticker: s("ticker").replace(['/', '.'], "-"),
        name: s("name"),
        kind: s("securityType"),
    };
    Some((cusip.to_string(), listing))
}

/// CUSIPs of foreign issuers start with a letter and are looked up as CINS.
fn figi_job(cusip: &str) -> Value {
    let kind = if cusip.starts_with(|c: char| c.is_ascii_alphabetic()) {
        "ID_CINS"
    } else {
        "ID_CUSIP"
    };
    json!({ "idType": kind, "idValue": cusip, "exchCode": "US" })
}

/// The SEC allows ten requests a second, from all investors being read together.
fn wait_turn() {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(t) = *last {
        thread::sleep(SEC_GAP.saturating_sub(t.elapsed()));
    }
    *last = Some(Instant::now());
}

pub struct Sec<'a> {
    pub http: &'a Http,
    pub store: &'a Store,
    /// The SEC asks every automated reader to say who it is; it refuses requests without an address.
    pub email: String,
}

impl Sec<'_> {
    fn read(&self, url: &str) -> Result<String, String> {
        if is_sample(&self.email) {
            return Err("error.bad_email".into());
        }
        wait_turn();
        let agent = format!(
            "stock_quant_investing/{} {}",
            env!("CARGO_PKG_VERSION"),
            self.email
        );
        let r = self
            .http
            .get(url, &[("User-Agent", &agent)])
            .map_err(|e| match e.as_str() {
                "HTTP 403" | "HTTP 429" => "error.sec_refused".to_string(),
                "HTTP 404" => "error.no_holdings".to_string(),
                _ => e,
            })?;
        String::from_utf8(body(r)?).map_err(|e| e.to_string())
    }

    fn json(&self, url: &str) -> Result<Value, String> {
        serde_json::from_str(&self.read(url)?).map_err(|e| format!("bad JSON: {e}"))
    }

    fn submissions(&self, cik: &str) -> Result<Value, String> {
        self.json(&format!("{DATA}/submissions/CIK{cik:0>10}.json"))
    }

    fn quarter(&self, cik: &str, reports: &[Report]) -> Result<Quarter, String> {
        let first = reports.first().ok_or("error.no_holdings")?;
        let mut q = Quarter {
            period: first.period.clone(),
            filed: reports
                .iter()
                .find(|r| !r.amends)
                .unwrap_or(first)
                .filed
                .clone(),
            ..Quarter::default()
        };
        for r in reports {
            let dir = format!(
                "{SITE}/Archives/edgar/data/{cik}/{}",
                r.accession.replace('-', "")
            );
            let list = self.json(&format!("{dir}/index.json"))?;
            let table = list["directory"]["item"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|i| i["name"].as_str())
                .find(|n| {
                    n.to_ascii_lowercase().ends_with(".xml")
                        && !n.eq_ignore_ascii_case("primary_doc.xml")
                })
                .ok_or("error.no_holdings")?;
            let (rows, options) = parse_table(&self.read(&format!("{dir}/{}", encode(table)))?)?;
            let adds = r.amends
                && self
                    .read(&format!("{dir}/primary_doc.xml"))?
                    .to_ascii_uppercase()
                    .contains("NEW HOLDINGS");
            merge(&mut q, rows, options, adds);
            q.from.push(r.accession.clone());
            q.url = format!("{dir}/");
        }
        Ok(q)
    }

    /// The manager's two newest quarters, read again only when it filed something since.
    pub fn manager(&self, cik: &str, now: DateTime<Utc>) -> Result<Manager, String> {
        let kept = self.store.investor(cik);
        let fresh = |m: &Manager| {
            DateTime::parse_from_rfc3339(&m.checked_at)
                .is_ok_and(|t| (now - t.with_timezone(&Utc)).num_hours() < FRESH_HOURS)
        };
        if let Some(m) = kept.as_ref().filter(|m| fresh(m)) {
            return Ok(m.clone());
        }
        let sub = self.submissions(cik)?;
        let reports = newest_reports(&sub);
        let had = |of: &[Report]| {
            let ids: Vec<&String> = of.iter().map(|r| &r.accession).collect();
            kept.iter()
                .flat_map(|m| std::iter::once(&m.now).chain(m.before.as_ref()))
                .find(|q| q.from.iter().collect::<Vec<_>>() == ids)
                .cloned()
        };
        let mut quarters = Vec::new();
        for r in &reports {
            quarters.push(match had(r) {
                Some(q) => q,
                None => self.quarter(cik, r)?,
            });
        }
        let mut quarters = quarters.into_iter();
        let m = Manager {
            cik: cik.to_string(),
            name: sub["name"].as_str().unwrap_or(cik).to_string(),
            checked_at: now.to_rfc3339_opts(SecondsFormat::Secs, true),
            now: quarters.next().ok_or("error.no_holdings")?,
            before: quarters.next(),
        };
        self.store.save_investor(&m)?;
        Ok(m)
    }

    /// Companies by name that file 13F reports.
    pub fn find(&self, name: &str) -> Result<Vec<Value>, String> {
        let found = self.json(&format!("{SEARCH}?keysTyped={}", encode(name)))?;
        let ids: Vec<String> = found["hits"]["hits"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|h| clean_cik(h["_id"].as_str()?))
            .take(8)
            .collect();
        let all = par_map(&ids, 2, |cik| {
            let sub = self.submissions(cik).ok()?;
            let newest = newest_reports(&sub);
            let last = newest.first()?.first()?;
            Some(json!({ "cik": cik, "name": sub["name"], "period": last.period }))
        });
        Ok(all.into_iter().flatten().collect())
    }
}

/// Tickers of the holdings that are shown. What cannot be looked up now stays without a ticker and is tried again next time.
pub fn listings(http: &Http, store: &Store, m: &Manager) -> HashMap<String, Listing> {
    let gone = m.before.iter().flat_map(|q| {
        let held: HashSet<&str> = m.now.rows.iter().map(|r| r.cusip.as_str()).collect();
        q.rows
            .iter()
            .filter(move |r| !held.contains(r.cusip.as_str()))
            .take(GONE_SHOWN)
    });
    let wanted: Vec<String> = m
        .now
        .rows
        .iter()
        .take(SHOWN + 10)
        .chain(gone)
        .map(|r| r.cusip.clone())
        .collect();
    let mut known = store.listings(&wanted);
    let missing: Vec<&String> = wanted.iter().filter(|c| !known.contains_key(*c)).collect();
    let mut found: HashMap<String, Listing> = HashMap::new();
    for ids in missing.chunks(FIGI_IDS) {
        let jobs: Vec<Value> = ids.iter().map(|c| figi_job(c)).collect();
        match http.post_json(FIGI, &json!(jobs)) {
            Ok(r) => found.extend(
                ids.iter()
                    .enumerate()
                    .filter_map(|(i, c)| listing_of(&r[i], c)),
            ),
            Err(_) => break,
        }
    }
    let tickers: Vec<String> = found
        .values()
        .map(|l| l.ticker.clone())
        .filter(|t| !t.is_empty())
        .collect();
    let quotes = http.quotes(&tickers).unwrap_or_default();
    for l in found.values_mut() {
        if let Some(q) = quotes.get(&l.ticker) {
            l.name = q.name.clone();
        }
    }
    store.save_listings(&found);
    known.extend(found);
    known
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(rows: &[(&str, &str, &str, u64, u64, &str)]) -> String {
        let body: String = rows
            .iter()
            .map(|(name, class, cusip, value, shares, more)| {
                format!("<n1:infoTable><n1:nameOfIssuer>{name}</n1:nameOfIssuer><n1:titleOfClass>{class}</n1:titleOfClass><n1:cusip>{cusip}</n1:cusip><n1:value>{value}</n1:value><n1:shrsOrPrnAmt><n1:sshPrnamt>{shares}</n1:sshPrnamt><n1:sshPrnamtType>SH</n1:sshPrnamtType></n1:shrsOrPrnAmt>{more}</n1:infoTable>")
            })
            .collect();
        format!(
            "<n1:informationTable xmlns:n1=\"http://www.sec.gov/edgar/document/thirteenf/informationtable\">{body}</n1:informationTable>"
        )
    }

    fn listing(ticker: &str, kind: &str) -> Listing {
        Listing {
            ticker: ticker.into(),
            name: format!("{ticker} name"),
            kind: kind.into(),
        }
    }

    fn quarter(period: &str, xml: &str) -> Quarter {
        let (rows, options) = parse_table(xml).unwrap();
        Quarter {
            period: period.into(),
            rows,
            options,
            ..Quarter::default()
        }
    }

    #[test]
    fn a_sample_address_is_never_sent() {
        for email in ["name@example.com", "a@Example.org", "a@b.test"] {
            assert!(is_sample(email), "{email}");
        }
        assert!(!is_sample("me@myexample.com"));
        let store = Store::new(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")),
            std::path::Path::new(":memory:"),
        );
        let sec = Sec {
            http: &Http::new(),
            store: &store,
            email: "name@example.com".into(),
        };
        assert_eq!(
            sec.read("https://www.sec.gov/").unwrap_err(),
            "error.bad_email"
        );
    }

    #[test]
    fn holdings_are_summed_merged_and_compared() {
        let now = table(&[
            ("SAMPLE INC", "COM", "111111101", 300, 30, ""),
            ("SAMPLE INC", "COM", "111111101", 100, 10, ""),
            ("LETTER INC", "CL A", "222222201", 200, 20, ""),
            ("LETTER INC", "CL C", "222222202", 100, 10, ""),
            ("FUND TR", "CORE A", "333333301", 150, 15, ""),
            ("FUND TR", "CORE B", "333333302", 100, 10, ""),
            ("SPLIT CO", "COM", "444444401", 50, 100, ""),
            (
                "SAMPLE INC",
                "COM",
                "111111101",
                900,
                90,
                "<n1:putCall>Put</n1:putCall>",
            ),
        ]);
        let before = table(&[
            ("SAMPLE INC", "COM", "111111101", 200, 20, ""),
            ("LETTER INC", "CL A", "222222201", 400, 40, ""),
            ("SPLIT CO", "COM", "444444401", 50, 10, ""),
            ("GONE INC", "COM", "555555501", 70, 7, ""),
        ]);
        let m = Manager {
            cik: "1067983".into(),
            name: "X".into(),
            now: quarter("2026-09-30", &now),
            before: Some(quarter("2026-06-30", &before)),
            ..Manager::default()
        };
        let known: HashMap<String, Listing> = [
            ("111111101", listing("SMP", "Common Stock")),
            ("222222201", listing("LTRA", "Common Stock")),
            ("222222202", listing("LTR", "Common Stock")),
            ("333333301", listing("FNA", "ETP")),
            ("333333302", listing("FNB", "ETP")),
            ("555555501", listing("GON", "Common Stock")),
        ]
        .map(|(c, l)| (c.to_string(), l))
        .into();
        let v = view(&m, &known, NaiveDate::from_ymd_opt(2026, 12, 29).unwrap());
        let h = v["holdings"].as_array().unwrap();
        assert_eq!(v["id"], "berkshire");
        assert_eq!(
            (
                v["total"].as_f64(),
                v["count"].as_u64(),
                v["options"].as_u64()
            ),
            (Some(1000.0), Some(5), Some(1))
        );
        assert_eq!(
            (
                h[0]["ticker"].as_str(),
                h[0]["weight"].as_f64(),
                h[0]["change"].as_str(),
                h[0]["change_pct"].as_f64()
            ),
            (Some("SMP"), Some(40.0), Some("more"), Some(100.0))
        );
        assert_eq!(
            (
                h[1]["ticker"].as_str(),
                h[1]["value"].as_f64(),
                h[1]["change"].as_str()
            ),
            (Some("LTRA"), Some(300.0), Some("less"))
        );
        assert_eq!(
            (h[2]["ticker"].as_str(), h[2]["change"].as_str()),
            (Some("FNA"), Some("new"))
        );
        assert_eq!(
            (
                h[4]["name"].as_str(),
                h[4]["ticker"].is_null(),
                h[4]["change"].as_str()
            ),
            (Some("SPLIT CO"), true, Some("same"))
        );
        assert_eq!(v["gone"][0]["ticker"], "GON");
        assert_eq!(v["old"], false);
        assert_eq!(
            view(&m, &known, NaiveDate::from_ymd_opt(2027, 3, 1).unwrap())["old"],
            true
        );
    }

    #[test]
    fn amendments_replace_or_add() {
        let mut q = quarter(
            "2026-09-30",
            &table(&[("A", "COM", "111111101", 100, 10, "")]),
        );
        let (more, n) = parse_table(&table(&[
            ("B", "COM", "222222201", 300, 30, ""),
            ("A", "COM", "111111101", 50, 5, ""),
        ]))
        .unwrap();
        merge(&mut q, more.clone(), n, true);
        assert_eq!(
            q.rows.iter().map(|r| r.value).collect::<Vec<_>>(),
            [300.0, 150.0]
        );
        merge(&mut q, more, n, false);
        assert_eq!(
            q.rows.iter().map(|r| r.value).collect::<Vec<_>>(),
            [300.0, 50.0]
        );
    }

    #[test]
    fn newest_two_quarters_with_their_amendments() {
        let sub = json!({ "filings": { "recent": {
            "form": ["4", "13F-HR/A", "13F-NT", "13F-HR", "13F-HR", "13F-HR"],
            "accessionNumber": ["x", "a2", "nt", "a1", "b1", "c1"],
            "filingDate": ["2026-12-01", "2026-11-20", "2026-11-16", "2026-11-16", "2026-08-14", "2026-05-15"],
            "reportDate": ["", "2026-09-30", "2026-09-30", "2026-09-30", "2026-06-30", "2026-03-31"],
        } } });
        let r = newest_reports(&sub);
        let ids: Vec<Vec<&str>> = r
            .iter()
            .map(|q| q.iter().map(|x| x.accession.as_str()).collect())
            .collect();
        assert_eq!(ids, [vec!["a1", "a2"], vec!["b1"]]);
        assert!(newest_reports(&json!({})).is_empty());
    }

    #[test]
    fn contact_and_ids() {
        assert_eq!(
            clean_email(" me@example.com "),
            Some("me@example.com".into())
        );
        for bad in [
            "",
            "me",
            "me@x",
            "me@.com",
            "a b@example.com",
            "a@b@example.com",
            "x@example.com\r\nHost: y",
        ] {
            assert_eq!(clean_email(bad), None, "{bad}");
        }
        assert_eq!(clean_cik("0001067983"), Some("1067983".into()));
        assert_eq!(clean_cik("../x"), None);
        assert_eq!(figi_job("H1467J104")["idType"], "ID_CINS");
        let (_, l) = listing_of(
            &json!({ "data": [{ "ticker": "BRK/B", "name": "B", "securityType": "Common Stock" }] }),
            "084670702",
        )
        .unwrap();
        assert_eq!(l.ticker, "BRK-B");
        assert_eq!(
            listing_of(&json!({ "warning": "No identifier found." }), "x")
                .unwrap()
                .1,
            Listing::default()
        );
        assert_eq!(listing_of(&json!({ "error": "Internal" }), "x"), None);
        assert_eq!(listing_of(&Value::Null, "x"), None);
    }
}
